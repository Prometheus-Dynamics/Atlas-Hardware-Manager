import { CameraResults, tagCamera } from "../src/lib/vision/cameraResults";
import { mountTransform } from "../src/lib/vision/calibrationMath";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { type Bridge, DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

// Two cameras on one board, each with its own tag pipeline: a result names one camera, and the page shows them all.
const FRONT = "lemnos:cam0";
const REAR = "lemnos:cam1";
const ID = DEMO.running.id;
/** A tag of the field 2 m ahead of its camera, facing it. */
const tag = (id: number, across = 0) => ({ id, translation: [across, 0, 2] });

async function sees(bridge: Bridge, camera: string, tags: object[] | null) {
  await bridge.call("sim.node", { camera_tags: { camera, tags } });
}

/** The board's field page, a tag pipeline on each camera: the front one sees tag 1, the rear one nothing. */
async function twoCameras(app: Page, bridge: Bridge, styx: object = {}) {
  await demoSettled(app);
  await bridge.call("sim.node", { helios_catalog: 3, styx: true, ...styx });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id: ID })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  await sees(bridge, FRONT, [tag(1)]);
  await sees(bridge, REAR, []);
  for (const [camera, forward, turn] of [[FRONT, 0.3, 0], [REAR, -0.3, 180]] as const) {
    const transform = mountTransform({ forward, left: 0, up: 0.5, turn, tilt: 0, roll: 0 });
    await bridge.call("board.camera.mount.set", { id: ID, camera, transform });
  }
  await bridge.call("board.pipeline.activate", { id: ID, name: "apriltag-live" });
  await bridge.call("board.pipeline.activate", { id: ID, name: "rear-tags", socket: "/run/styx/cameras/lemnos_cam1-sim.isp1.sock", additive: true });
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  const field = app.locator('[data-workspace="field"]');
  await expect(field.locator('[data-loc-status="live"]')).toBeVisible(SETTLE);
  return field;
}

/** Every text the elements of `selector` have together over the next two seconds (30 results of each camera). */
function texts(app: Page, selector: string): Promise<string[]> {
  return app.evaluate(
    (selector) =>
      new Promise<string[]>((done) => {
        const seen = new Set<string>();
        const until = performance.now() + 2000;
        const look = () => {
          seen.add([...document.querySelectorAll(selector)].map((el) => el.textContent?.trim()).join(", "));
          if (performance.now() < until) requestAnimationFrame(look);
          else done([...seen]);
        };
        look();
      }),
    selector,
  );
}

const positions = (app: Page) => texts(app, '[data-workspace="field"] [data-loc-status]');

test("a camera that sees no tag, or sees one and loses it, neither hides nor moves the robot another one places", async ({ app, bridge }) => {
  const field = await twoCameras(app, bridge);
  const count = field.locator("[data-det-count]");
  const host = field.locator(".three-host");
  await expect(count).toHaveText("1", SETTLE);
  // Settled where the front camera puts it, and there it stays while the rear one's results find nothing.
  const before = await positions(app);
  expect(before).toHaveLength(1);
  expect(before[0]).toMatch(/^X \d+\.\d+m/);

  // The rear camera finds a tag: both cameras' tags and sight lines, each in its camera's colour, the robot unmoved.
  await sees(bridge, REAR, [tag(5, 0.4)]);
  await expect(count).toHaveText("2", SETTLE);
  await expect(host).toHaveAttribute("data-sightlines", "2");
  const colours = await field.locator("[data-detections-table] .cam-swatch").evaluateAll((all) => all.map((el) => (el as HTMLElement).style.background));
  expect(new Set(colours).size).toBe(2);
  expect(await positions(app)).toEqual(before);

  // And loses it again.
  await sees(bridge, REAR, []);
  await expect(count).toHaveText("1", SETTLE);
  expect(await positions(app)).toEqual(before);
});

// A board's replay camera, as Raze #2's Styx labels it (2026-12-11): recorded frames played back, not a sensor.
const REPLAY = "replay: simulated field drive, half speed";

test("a replay camera is named as Styx labels it, never by its topic, and its video is not called live", async ({ app, bridge }) => {
  const field = await twoCameras(app, bridge, { styx_label: { camera: REAR, label: REPLAY, replay_frames: 720 } });
  await sees(bridge, REAR, [tag(5, 0.4)]);
  await expect(field.locator("[data-det-count]")).toHaveText("2", SETTLE);
  // Each detection's camera by what it is: the replay by its label, the sensor by its name; neither by a topic.
  const cams = field.locator("[data-detections-table] .det-cam");
  await expect.poll(() => cams.allTextContents(), SETTLE).toEqual(expect.arrayContaining([REPLAY, FRONT]));
  for (const text of await cams.allTextContents()) expect(text).not.toContain("topic:");

  // Its video beside the 3D view says it is a replay; the sensor's says live.
  await field.locator('[data-space="pov"]').click();
  const pov = field.locator("[data-pov-panel]");
  const source = pov.locator("[data-pov-cam]");
  await expect(source.locator("option", { hasText: REPLAY })).toHaveCount(1, SETTLE);
  await source.selectOption((await source.locator("option", { hasText: REPLAY }).getAttribute("value"))!);
  await pov.locator('[data-pov-mode="split"]').click();
  await expect(field.locator("[data-pov-kind]")).toHaveText(`REPLAY 2D · ${REPLAY}`);
  await source.selectOption((await source.locator("option", { hasText: FRONT }).getAttribute("value"))!);
  await expect(field.locator("[data-pov-kind]")).toHaveText(`LIVE 2D · ${FRONT}`);
});

test("with a tag pipeline on each camera, the detections list both's and a pipeline's page its own", async ({ app, bridge }) => {
  await twoCameras(app, bridge);
  await sees(bridge, REAR, [tag(5, 0.4)]);
  await app.locator('[data-results-mode="detections"]').click();
  await expect(app.locator("[data-results-tag-count]")).toHaveText("2", SETTLE);
  expect(await texts(app, "[data-results-tag-table] tbody b")).toEqual(["#1, #5"]);

  // The front camera's pipeline, while the rear one's results come between: its one tag, never the rear camera's.
  await app.locator('[data-ws="pipelines"]').click();
  const ws = app.locator('[data-workspace="pipelines"]');
  await ws.locator(".pipe-wrap", { has: app.locator(".pipe-name", { hasText: /^apriltag-live$/ }) }).locator(".pipe-item").click();
  await expect.poll(() => texts(app, '[data-workspace="pipelines"] [data-out-row]'), SETTLE).toEqual([expect.stringMatching(/^#1 2\.00m/)]);
  await expect(ws.locator("[data-out-row]")).toHaveCount(1);
});

test("a camera that gives no more results leaves the field page, and the other one places the robot", async ({ app, bridge }) => {
  const field = await twoCameras(app, bridge);
  const count = field.locator("[data-det-count]");
  await expect(count).toHaveText("1", SETTLE);
  const [front] = await positions(app);
  await sees(bridge, REAR, [tag(5, 0.4)]);
  await expect(count).toHaveText("2", SETTLE);

  // The front camera dies: its tag goes, and the rear one places the robot from then on.
  await sees(bridge, FRONT, null);
  await expect(count).toHaveText("1", SETTLE);
  await expect(field.locator("[data-detections-table] .det-btn")).toContainText("#5");
  const after = await positions(app);
  expect(after).toHaveLength(1);
  expect(after[0]).toMatch(/^X \d+\.\d+m/);
  expect(after[0]).not.toBe(front);

  // With both dead nothing is shown.
  await sees(bridge, REAR, null);
  await expect(field.locator('[data-loc-status="standby"]')).toHaveText("Standby · No live pose", SETTLE);
});

test("each camera's newest result is kept, by the camera whose tags it carries", () => {
  const name = (camera: string) => camera.replace(/\.isp\d$/, "");
  const results = new CameraResults<string>();
  // Another camera's run made the board send it: the tags are still the front's.
  expect(tagCamera({ camera: "rear", apriltag_camera: "front" })).toBe("front");
  expect(tagCamera({ camera: "rear" })).toBe("rear");

  results.take({ camera: "front.isp1", timestamp_ns: 1 }, "front 1", 0, name);
  results.take({ camera: "rear.isp1", timestamp_ns: 1 }, "rear 1", 10, name);
  expect(results.lead(() => true)).toBe("front 1");
  // A second stream of one camera is that camera.
  results.take({ camera: "front.isp0", timestamp_ns: 2 }, "front 2", 20, name);
  expect(results.all(results.lead(() => true))).toEqual(["front 2", "rear 1"]);

  // The lead changes when it places no robot, and stays changed.
  results.take({ camera: "front.isp1", timestamp_ns: 3 }, "front none", 30, name);
  expect(results.lead((value) => !value.endsWith("none"))).toBe("rear 1");
  results.take({ camera: "front.isp1", timestamp_ns: 4 }, "front 4", 40, name);
  expect(results.lead((value) => !value.endsWith("none"))).toBe("rear 1");
  // A newer result of another camera does not take it over, however far behind the lead's is, while the lead's is
  // kept; once the lead's is too old and goes, the other leads.
  results.take({ camera: "front.isp1", timestamp_ns: 5 }, "front 5", 600, name);
  expect(results.lead(() => true)).toBe("rear 1");
  results.take({ camera: "front.isp1", timestamp_ns: 6 }, "front 6", 2400, name);
  expect(results.lead(() => true)).toBe("rear 1");
  expect(results.drop(2600, 2500)).toBe(true);
  expect(results.lead(() => true)).toBe("front 6");

  // The same frame's result sent again does not keep a dead camera.
  results.take({ camera: "front.isp1", timestamp_ns: 6 }, "front 6", 3000, name);
  expect(results.drop(4901, 2500)).toBe(true);
  // While the page stands still no result comes in, so none is older for it.
  results.take({ camera: "front.isp1", timestamp_ns: 5 }, "front 5", 3200, name);
  results.stoodStill(4000);
  expect(results.drop(9000, 2500)).toBe(false);
  expect(results.drop(9800, 2500)).toBe(true);
  expect(results.size).toBe(0);

  // A camera with no run any more goes at once, and all of them when no run finds tags.
  const runs = [{ camera: "rear.isp1" }, { camera: "front.isp1" }];
  results.take({ camera: "front.isp1", timestamp_ns: 6, runs }, "front 6", 4000, name);
  results.take({ camera: "rear.isp1", timestamp_ns: 6, runs }, "rear 6", 4000, name);
  results.take({ camera: "rear.isp1", timestamp_ns: 7, runs: runs.slice(0, 1) }, "rear 7", 4010, name);
  expect(results.all()).toEqual(["rear 7"]);
  results.take({ camera: "front.isp1", apriltag_camera: null, runs }, "no tags", 4020, name);
  expect(results.all()).toEqual(["no tags"]);
});

test("each camera's view cone is its lens's: the nominal 150° fisheye, said to be nominal, and none for a camera with no lens", async ({ app, bridge }) => {
  const field = await twoCameras(app, bridge);
  // The angles OpenCV gives the board's nominal lens (fixtures/lens): the middles of the sides, and two corners.
  const { per_side: q, lenses } = JSON.parse(readFileSync(join(import.meta.dirname, "fixtures/lens/lens-rays.json"), "utf8"));
  const rays: number[][] = lenses["fisheye-nominal"].rays.map((r: { ray: number[] }) => r.ray);
  const deg = (a: number[], b: number[]) => (Math.acos(a[0]! * b[0]! + a[1]! * b[1]! + a[2]! * b[2]!) * 180) / Math.PI;
  const want = [deg(rays[3 * q + q / 2]!, rays[q + q / 2]!), deg(rays[q / 2]!, rays[2 * q + q / 2]!), deg(rays[0]!, rays[2 * q]!)];
  expect(want[2]).toBeCloseTo(150, 0);

  const host = field.locator(".three-host");
  await expect(host).toHaveAttribute("data-cones", /=/, SETTLE);
  const cones = (await host.getAttribute("data-cones"))!.split(";");
  // The front camera (cam0) has the board's nominal lens; the rear one (cam1) has no lens, so no cone is guessed.
  expect(cones).toHaveLength(1);
  const [, angles, nominal] = /^[^=]+=([\d.x]+)(:nominal)?$/.exec(cones[0]!)!;
  expect(nominal).toBe(":nominal");
  angles!.split("x").map(Number).forEach((drawn, i) => expect(Math.abs(drawn - want[i]!)).toBeLessThan(0.1));

  // What it sees of the carpet is drawn on the carpet: from where its lowest ray (the middle of the picture's bottom
  // row, OpenCV's) meets the floor from 0.5 m up, out to where the board's default tag (0.1651 m) is 16 px across.
  const bottom = rays[2 * q + q / 2]!;
  const fx = lenses["fisheye-nominal"].calibration.fx as number;
  const [, near, far] = /^[^=]+=([\d.]+):([\d.]+)$/.exec((await host.getAttribute("data-cone-floors"))!)!;
  expect(Math.abs(Number(near) - (0.5 * bottom[2]!) / bottom[1]!)).toBeLessThan(0.001);
  expect(Math.abs(Number(far) - (fx * 0.1651) / 16)).toBeLessThan(0.001);

  // Seen from the front camera, the POV takes its lens's angle and says the lens is nominal.
  await field.locator('[data-space="pov"]').click();
  const source = field.locator("[data-pov-panel] [data-pov-cam]");
  await source.selectOption((await source.locator("option", { hasText: FRONT }).getAttribute("value"))!);
  await expect(field.locator("[data-pov-fov]")).toHaveText(`VFOV ${want[1]!.toFixed(0)}° · nominal`, SETTLE);
});

test("a pose the board refused as ambiguous places no robot on the field, and Results says it is not valid and why", async ({ app, bridge }) => {
  const field = await twoCameras(app, bridge);
  const status = field.locator("[data-loc-status]");
  await expect(status).toHaveText(/^X \d+\.\d+m/, SETTLE);

  // The tag graph solves a pose from one far tag that may be its mirror: HeliOS sends it not valid, with why.
  const pose = (ambiguity: number) => ({ valid: true, ambiguity, translation: [3.1, 2.4, 0], quat: [1, 0, 0, 0], inlier_tags: 1 });
  await bridge.call("sim.node", { robot_pose: pose(0.94) });
  await expect(status).toHaveAttribute("data-loc-status", "standby", SETTLE);
  await expect(status).toHaveText("1 tag · No field pose");
  await app.locator('[data-results-mode="detections"]').click();
  const kpi = app.locator(".det-kpi").filter({ hasText: "Robot Pose" });
  await expect(kpi.locator("b")).toHaveText("Not valid", SETTLE);
  await expect(kpi.locator("[data-results-pose-refused]")).toHaveText(
    "ambiguity 0.94 is 0.4 or more: its tags may be solved as their mirror",
  );
  // No live-pose chip for a pose that is not valid.
  await expect(app.locator("[data-results-status-pills]")).not.toContainText("m ·");

  // Below the floor it is the robot's place again.
  await bridge.call("sim.node", { robot_pose: pose(0.12) });
  await expect(kpi.locator("b")).toHaveText("X 3.10 · Y 2.40 m", SETTLE);
  await expect(kpi.locator("[data-results-pose-refused]")).toHaveCount(0);
  await app.locator('[data-results-mode="field"]').click();
  await expect(status).toHaveText(/^X 3\.10m · Y 2\.40m/, SETTLE);
});

test("Eidos's mirror verdict: an ambiguous pose places no robot and Results says ambiguous; a disambiguated one says so", async ({ app, bridge }) => {
  const field = await twoCameras(app, bridge);
  const status = field.locator("[data-loc-status]");
  await expect(status).toHaveText(/^X \d+\.\d+m/, SETTLE);
  // As Eidos 023c328e's AprilTag JSON gives it, through HeliOS: not valid, `status` "ambiguous", both solves' numbers.
  await bridge.call("sim.node", {
    robot_pose: {
      valid: false,
      status: "ambiguous",
      translation: [3.1, 2.4, 0],
      quat: [1, 0, 0, 0],
      inlier_tags: 1,
      alternative: { translation: [3.4, 1.9, 0], quat: [0.98, 0, 0, 0.2], rms_px: 0.4 },
      mirror_ratio: 1.1,
    },
  });
  await expect(status).toHaveAttribute("data-loc-status", "standby", SETTLE);
  // Two faint robots, at the chosen solve and at its mirror, and no solid one.
  const host = field.locator(".three-host");
  await expect(host).toHaveAttribute("data-ambiguous-robots", "3.10,2.40 3.40,1.90", SETTLE);
  await app.locator('[data-results-mode="detections"]').click();
  const kpi = app.locator(".det-kpi").filter({ hasText: "Robot Pose" });
  await expect(kpi.locator("b")).toHaveText("Not valid", SETTLE);
  await expect(kpi.locator("[data-results-pose-refused]")).toHaveText("ambiguous");

  // Its mirror ruled out: a valid pose, and the line says so.
  await bridge.call("sim.node", { robot_pose: { valid: true, mirror: "disambiguated", translation: [3.1, 2.4, 0], quat: [1, 0, 0, 0], inlier_tags: 1 } });
  await expect(kpi.locator("b")).toHaveText("X 3.10 · Y 2.40 m", SETTLE);
  await expect(kpi.locator("[data-results-pose-disambiguated]")).toHaveText("· disambiguated");
  // On the field: the chosen pose solid, and nothing else.
  await app.locator('[data-results-mode="field"]').click();
  await expect(status).toHaveText(/^X 3\.10m · Y 2\.40m/, SETTLE);
  await expect(host).toHaveAttribute("data-ambiguous-robots", "", SETTLE);
  await app.locator('[data-results-mode="detections"]').click();
  // A pose the board found with no mirror verdict says nothing of it.
  await bridge.call("sim.node", { robot_pose: { valid: true, translation: [3.1, 2.4, 0], quat: [1, 0, 0, 0], inlier_tags: 1 } });
  await expect(kpi.locator("[data-results-pose-disambiguated]")).toHaveCount(0, SETTLE);
});
