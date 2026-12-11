// A team's robot from its CAD (robot_model.import, RobotImport.svelte): the file chosen in the system's dialog is
// made light by the converter in its own process, the person confirms which way is up and forward, picks the
// camera parts (each given a first mount from its box), moves, flips or snaps them to a face, sets one on the
// board's camera, and keeps the robot. The robot is the made-up one (fixtures/test-robot/make-step.py), as a GLB in
// its CAD's own axes (Y up, X forward, millimetres made metres): test-robot-cad.glb is the converter's light model
// of test-robot.step, so this runs where the converter reads no STEP. Every number below follows from its boxes:
// the robot x -400..400, y 0..245, z -350..350 mm; the front case x 369..400, y 200..245, z -30..30; the left case
// x -30..30, y 80..125, z -350..-319.
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";
import { transformMount, type Transform } from "../src/lib/vision/calibrationMath";
import {
  AXES,
  cameraParts,
  flipped,
  frameMatrix,
  mountFromPart,
  perpendicular,
  toRobot,
  type CadPart,
  type Frame,
} from "../src/lib/vision/robotFrame";

const CAD = join(import.meta.dirname, "fixtures/test-robot/test-robot-cad.glb");
const BOX = { min: [-0.4, 0, -0.35], max: [0.4, 0.245, 0.35] } as Frame["box"];
const FRONT = { min: [0.369, 0.2, -0.03], max: [0.4, 0.245, 0.03] } as Frame["box"];
const LEFT = { min: [-0.03, 0.08, -0.35], max: [0.03, 0.125, -0.319] } as Frame["box"];
const near = (a: number, b: number) => Math.abs(a - b) < 1e-9;

test("the robot frame from up and forward, and a camera part's first mount", () => {
  const guess: Frame = { up: "+y", forward: "+x", box: BOX };
  // Robot: x forward, y left, z up. With Y up and X forward, the CAD's -Z is left.
  expect(toRobot([0.4, 0.245, -0.35], guess).map((v) => Math.round(v * 1e6) / 1e6)).toEqual([0.4, 0.35, 0.245]);
  // As glTF stores the robot (x forward, y up, -z left): CAD (x, y, z) -> (x, y, z) here, the floor already at 0.
  const m = frameMatrix(guess);
  expect(m.map((v) => Math.round(v * 1e6) / 1e6 + 0)).toEqual([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
  // Z up and Y forward: the floor is the box's least z, and the footprint centred.
  const zUp: Frame = { up: "+z", forward: "+y", box: BOX };
  expect(toRobot([0, 0.245, -0.35], zUp).map((v) => Math.round(v * 1e6) / 1e6 + 0)).toEqual([0.1225, 0, 0]);
  expect(perpendicular("+y")).toEqual(["+x", "-x", "+z", "-z"]);
  expect(AXES).toHaveLength(6);

  const front = mountFromPart(FRONT, guess);
  expect(front).toEqual({ forward: 0.3845, left: 0, up: 0.2225, turn: 0, tilt: 0, roll: 0 });
  const left = mountFromPart(LEFT, guess);
  expect(left).toEqual({ forward: 0, left: 0.3345, up: 0.1025, turn: 90, tilt: 0, roll: 0 });
  expect(flipped(left)).toEqual({ ...left, turn: -90 });
  expect(flipped(flipped(left))).toEqual(left);
  expect(near(flipped({ ...front, tilt: 20 }).tilt, -20)).toBe(true);

  // Camera cases first (the highest of a case's branch), then other parts named for a camera (the highest of a
  // named branch); camera-sized parts only when nothing is named (then the highest of a sized branch). Rods and
  // plates are not offered.
  const part = (node: number, name: string, parent: number | null, box: Frame["box"], camera = false): CadPart => ({
    node,
    name,
    parent,
    camera,
    ...box,
  });
  const offered = cameraParts([
    part(0, "Test Robot", null, BOX),
    part(1, "Chassis", 0, { min: [-0.4, 0, -0.35], max: [0.4, 0.2, 0.35] }),
    part(2, "Helios Case", 0, FRONT, true),
    part(3, "Case Shell", 2, FRONT, true),
    part(4, "Sensor box", 0, { min: [0, 0, 0], max: [0.05, 0.04, 0.03] }),
    part(5, "Rod", 0, { min: [0, 0, 0], max: [0.1, 0.016, 0.016] }),
    // Named for a camera but 0.62 m long: what holds a camera.
    part(6, "Camera Rods", 0, { min: [-0.49, 0.41, 0.15], max: [0.13, 0.43, 0.16] }, true),
    // An assembly named for a camera that holds a case (Jack's "Front Camera Assembly").
    part(7, "Front Camera Assembly", 0, { min: [0.3, 0.2, -0.05], max: [0.42, 0.26, 0.05] }, true),
    part(8, "FrontHelios Case", 7, { min: [0.36, 0.2, -0.03], max: [0.4, 0.245, 0.03] }, true),
    part(9, "Revision block", 0, { min: [0, 0, 0], max: [0.2, 0.2, 0.2] }),
  ]);
  expect(offered.map((o) => [o.part.name, o.why])).toEqual([
    ["Helios Case", "case"],
    ["FrontHelios Case", "case"],
    ["Front Camera Assembly", "name"],
  ]);
  const unnamed = cameraParts([
    part(0, "Test Robot", null, BOX),
    part(4, "Sensor box", 0, { min: [0, 0, 0], max: [0.05, 0.04, 0.03] }),
    part(5, "Sensor lid", 4, { min: [0, 0.03, 0], max: [0.05, 0.04, 0.03] }),
    part(10, "Rod", 0, { min: [0, 0, 0], max: [0.1, 0.016, 0.016] }),
  ]);
  expect(unnamed.map((o) => [o.part.name, o.why])).toEqual([["Sensor box", "size"]]);
});

test("a robot's CAD is chosen, framed, given its cameras (one set on the board) and kept", async ({ app, bridge }) => {
  test.setTimeout(240_000);
  const errors: string[] = [];
  app.on("pageerror", (e) => errors.push(e.message));
  await demoSettled(app);
  await bridge.call("sim.node", { helios: true, styx: true });
  await bridge.call("robot_model.clear", {});
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  const field = app.locator('[data-workspace="field"]');

  // The person chooses the file in the system's dialog (here the simulated one).
  await bridge.call("sim.pick_file", { path: CAD });
  await field.getByRole("button", { name: "Assets" }).click();
  await app.locator("[data-robot-import]").click();
  const dialog = app.locator("[data-robot-import-dialog]");
  await expect(dialog).toHaveAttribute("data-robot-import-dialog", "ready", SETTLE);
  const view = dialog.locator(".ri-view");
  await expect(view).not.toHaveAttribute("data-import-drawn", "", SETTLE);

  // Up and forward: the guess first, then every choice clicked, and back to the guess.
  await expect(view).toHaveAttribute("data-frame", "+y,+x");
  await expect(dialog.locator("[data-robot-size]")).toHaveText("800 × 700 × 245 mm");
  for (const up of AXES) {
    await dialog.locator(`[data-up="${up}"]`).click();
    for (const forward of perpendicular(up)) {
      await dialog.locator(`[data-forward="${forward}"]`).click();
      await expect(view).toHaveAttribute("data-frame", `${up},${forward}`);
    }
  }
  await dialog.locator('[data-up="+z"]').click();
  await dialog.locator('[data-forward="+x"]').click();
  await expect(dialog.locator("[data-robot-size]")).toHaveText("800 × 245 × 700 mm");
  await dialog.locator('[data-up="+y"]').click();
  await dialog.locator('[data-forward="+x"]').click();
  await expect(view).toHaveAttribute("data-frame", "+y,+x");
  await dialog.locator("[data-frame-ok]").click();

  // The camera cases are offered first and used at once, each at its first mount from its box.
  const offered = dialog.locator("[data-camera-part]");
  await expect(offered).toHaveCount(2);
  await expect(offered.nth(0)).toHaveAttribute("data-why", "case");
  await expect(offered.nth(0)).toHaveAttribute("data-used", "1");
  await expect(offered.nth(1)).toHaveAttribute("data-used", "1");
  const fields = (cam: number) => dialog.locator("[data-chosen-camera]").nth(cam).locator("[data-mount-field]");
  const values = async (cam: number) => Promise.all((await fields(cam).all()).map((f) => f.inputValue()));
  await expect(dialog.locator("[data-chosen-camera]")).toHaveCount(2);
  await expect.poll(() => values(0)).toEqual(["384.5", "0", "222.5", "0", "0", "0"]);
  await expect.poll(() => values(1)).toEqual(["0", "334.5", "102.5", "90", "0", "0"]);
  // A part already a camera is picked, not used twice.
  await offered.nth(0).click();
  await expect(view).toHaveAttribute("data-selected-part", "Helios Case");
  await expect(dialog.locator("[data-use-camera]")).toBeDisabled();

  // Flip turns it round and back; a number typed moves it; remove and use again gives the first mount back.
  const second = dialog.locator("[data-chosen-camera]").nth(1);
  await second.locator("[data-flip]").click();
  await expect.poll(() => values(1)).toEqual(["0", "334.5", "102.5", "-90", "0", "0"]);
  await second.locator("[data-flip]").click();
  await expect.poll(() => values(1)).toEqual(["0", "334.5", "102.5", "90", "0", "0"]);
  await second.locator('[data-mount-field="up"]').fill("110");
  await second.locator('[data-mount-field="up"]').press("Enter");
  await expect.poll(() => values(1)).toEqual(["0", "334.5", "110", "90", "0", "0"]);
  await second.locator("[data-remove-camera]").click();
  await expect(dialog.locator("[data-chosen-camera]")).toHaveCount(1);
  await offered.nth(1).click();
  await dialog.locator("[data-use-camera]").click();
  await expect.poll(() => values(1)).toEqual(["0", "334.5", "102.5", "90", "0", "0"]);

  // Snap to a face: the view looks at the middle of the chassis top, so a click there puts the camera on the top
  // (200 mm up) looking straight up; then the part is used again for its box mount.
  const box = (await view.boundingBox())!;
  await dialog.locator("[data-chosen-camera]").nth(0).locator("[data-pick-face]").click();
  await app.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect.poll(async () => (await values(0)).slice(2, 5)).toEqual(["200", "0", "90"]);
  // A click with no camera waiting picks the part under it.
  await app.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect(view).toHaveAttribute("data-selected-part", "Chassis");
  await dialog.locator("[data-chosen-camera]").nth(0).locator("[data-remove-camera]").click();
  await offered.nth(0).click();
  await dialog.locator("[data-use-camera]").click();
  const front = dialog.locator("[data-chosen-camera]", { hasText: "Helios Case" }).last();
  await expect.poll(() => values(1)).toEqual(["384.5", "0", "222.5", "0", "0", "0"]);

  // One camera's mount set on the board's camera, through the board's own call, and read back from the board.
  const pickCamera = front.locator("[data-board-camera]");
  const option = await pickCamera.locator("option").nth(1).getAttribute("value");
  expect(option).toBeTruthy();
  await pickCamera.selectOption(option!);
  await front.locator("[data-set-on-board]").click();
  await expect(front.locator("[data-set-result]")).toHaveText("set", SETTLE);
  const kept = (await bridge.call("board.camera.mount.get", { id: DEMO.running.id, camera: option })) as { transform: Transform };
  const back = transformMount(kept.transform);
  expect([back.forward, back.left, back.up].map((v) => Math.round(v * 10000) / 10)).toEqual([384.5, 0, 222.5]);
  expect([back.turn, back.tilt, back.roll].map((v) => Math.round(v * 10) / 10 + 0)).toEqual([0, 0, 0]);

  // Kept: the 3D Field draws it in place of Atlas's robot, with its two cameras.
  await dialog.locator("[data-import-keep]").click();
  await expect(dialog).toHaveCount(0, SETTLE);
  const host = field.locator(".three-host");
  await expect(host).toHaveAttribute("data-robot-model", /^test-robot-cad#\d+$/, SETTLE);
  await expect(host).toHaveAttribute("data-cad-cameras", "2");
  const model = (await bridge.call("robot_model.get", {})) as { cameras: { cameras: { name: string; mount: object }[] } };
  expect(model.cameras.cameras.map((c) => c.name)).toEqual(["Helios Case", "Helios Case"]);
  expect(model.cameras.cameras[1]!.mount).toEqual({ forward: 0.3845, left: 0, up: 0.2225, turn: 0, tilt: 0, roll: 0 });
  expect(errors).toEqual([]);
});

test("a conversion shows how far it is and stops when cancelled", async ({ app, bridge }, info) => {
  test.setTimeout(240_000);
  await demoSettled(app);
  // A model far over the budget (a fine grid, millions of triangles), so the converter works for a while.
  const n = 1400;
  const verts = (n + 1) * (n + 1);
  const pos = new Float32Array(verts * 3);
  for (let i = 0; i <= n; i++) for (let j = 0; j <= n; j++) pos.set([i / n, Math.sin(i * 0.37) * Math.cos(j * 0.21) * 0.01, j / n], (i * (n + 1) + j) * 3);
  const idx = new Uint32Array(n * n * 6);
  for (let i = 0, k = 0; i < n; i++)
    for (let j = 0; j < n; j++, k += 6) {
      const a = i * (n + 1) + j;
      idx.set([a, a + 1, a + n + 1, a + 1, a + n + 2, a + n + 1], k);
    }
  const doc = {
    asset: { version: "2.0" },
    scene: 0,
    scenes: [{ nodes: [0] }],
    nodes: [{ name: "Plate", mesh: 0 }],
    meshes: [{ primitives: [{ attributes: { POSITION: 0 }, indices: 1 }] }],
    accessors: [
      { bufferView: 0, componentType: 5126, count: verts, type: "VEC3", min: [0, -0.01, 0], max: [1, 0.01, 1] },
      { bufferView: 1, componentType: 5125, count: idx.length, type: "SCALAR" },
    ],
    bufferViews: [
      { buffer: 0, byteOffset: 0, byteLength: pos.byteLength },
      { buffer: 0, byteOffset: pos.byteLength, byteLength: idx.byteLength },
    ],
    buffers: [{ byteLength: pos.byteLength + idx.byteLength }],
  };
  let text = Buffer.from(JSON.stringify(doc));
  text = Buffer.concat([text, Buffer.alloc((4 - (text.length % 4)) % 4, 0x20)]);
  const bin = Buffer.concat([Buffer.from(pos.buffer), Buffer.from(idx.buffer)]);
  const head = Buffer.alloc(12);
  head.write("glTF", 0);
  head.writeUInt32LE(2, 4);
  head.writeUInt32LE(12 + 8 + text.length + 8 + bin.length, 8);
  const chunk = (len: number, kind: string) => {
    const b = Buffer.alloc(8);
    b.writeUInt32LE(len, 0);
    b.write(kind, 4, "latin1");
    return b;
  };
  const big = info.outputPath("big-plate.glb");
  writeFileSync(big, Buffer.concat([head, chunk(text.length, "JSON"), text, chunk(bin.length, "BIN\0"), bin]));

  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  await bridge.call("sim.pick_file", { path: big });
  await app.locator('[data-workspace="field"]').getByRole("button", { name: "Assets" }).click();
  await app.locator("[data-robot-import]").click();
  const dialog = app.locator("[data-robot-import-dialog]");
  await expect(dialog).toHaveAttribute("data-robot-import-dialog", "running", SETTLE);
  await expect(dialog.locator("[data-import-progress]")).toBeVisible();
  await dialog.locator("[data-import-cancel]").click();
  await expect(dialog).toHaveCount(0, SETTLE);
  // Nothing was kept: Atlas's robot is still drawn.
  expect(await bridge.call("robot_model.get", {})).toBeNull();
});
