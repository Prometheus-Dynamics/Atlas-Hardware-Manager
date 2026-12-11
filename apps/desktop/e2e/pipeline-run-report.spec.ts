// The pipeline page shows a running pipeline as the board reports it: the Simple view's settings are the run's own
// (patched through board.pipeline.patch and read back) and the Graph view is the run's plan (board.pipeline.heatmap's
// `run`), nothing drawn the board did not report. The simulated board serves HeliOS's fixture (atlas-sim-node
// `board-pipeline.json`): its whole catalog, and apriltag-live's run as daedalusd planned it, IMU fusion included.
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

type Active = { graph: string; pyramid_level: number; tracked: boolean; tag_size_m: number; family: string };

async function runApriltag(app: import("@playwright/test").Page, bridge: { call: (m: string, a: object) => Promise<unknown> }) {
  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: true, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.patch");
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="pipelines"]').click();
  const ws = app.locator('[data-workspace="pipelines"]');
  const row = ws.locator(".pipe-list .pipe-wrap", { hasText: "apriltag-live" });
  await expect(row).toBeVisible(SETTLE);
  await row.locator(".pipe-item").click();
  await row.getByRole("button", { name: "Activate" }).click();
  await expect(row.locator(".state-pill.running")).toBeVisible(SETTLE);
  const active = async () =>
    ((await bridge.call("board.pipeline.list", { id })) as { active: Active | null }).active;
  return { ws, active };
}

/** Drags a node by its header to a free place on the canvas: below the plan's top row, right of its first column. */
async function moveToFreeSpace(app: import("@playwright/test").Page, node: import("@playwright/test").Locator, ws: import("@playwright/test").Locator) {
  const head = (await node.locator(".g-node-head").boundingBox())!;
  const canvas = (await ws.locator(".graph-canvas").boundingBox())!;
  await app.mouse.move(head.x + 30, head.y + head.height / 2);
  await app.mouse.down();
  await app.mouse.move(canvas.x + canvas.width * 0.5, canvas.y + canvas.height * 0.45, { steps: 10 });
  await app.mouse.up();
}

// A declared range a slider cannot set a value over (Tag size: 0.000001 to 1000 m in steps of 0.0001, 0.1651 by
// default; at d77fa0e9 its slider's knob sat at the left end, three metres a pixel) is a number box with the limits
// beside it, held to them on entry.
test("Tag size is a number box with its declared limits, and a typed size is patched and read back", async ({ app, bridge }) => {
  const { ws, active } = await runApriltag(app, bridge);
  const view = ws.locator("[data-pipeline-simple-view]");
  const size = view.locator('[data-param="tag_size_m"]');
  await expect(size).toBeVisible(SETTLE);
  await expect(size).toHaveAttribute("data-param-number", "");
  await expect(size.locator(".sc-range")).toHaveCount(0);
  await expect(size.locator("[data-param-limits]")).toHaveText("0.000001 – 1000");
  await expect(size.locator("input")).toHaveValue("0.1651");
  await size.locator("input").fill("0.2");
  await size.locator("input").press("Enter");
  await expect.poll(async () => (await active())?.tag_size_m, SETTLE).toBe(0.2);
  await expect(size.locator("input")).toHaveValue("0.2");
});

test("a running preset's settings are the board's, and a change is patched and read back", async ({ app, bridge }) => {
  const { ws, active } = await runApriltag(app, bridge);
  const view = ws.locator("[data-pipeline-simple-view]");
  // The run's own settings, by the names the board's catalog gives them.
  const pyramid = view.locator('[data-param="pyramid_level"]');
  await expect(pyramid).toBeVisible(SETTLE);
  await expect(view.locator('[data-param="family"] select')).toHaveValue("apriltag_36h11");
  // A yes/no setting is a switch, as elsewhere in Atlas, never a list reading "true".
  const tracked = view.locator('[data-param="tracked"] [role="switch"]');
  await expect(tracked).toHaveAttribute("aria-checked", "true");
  await expect(view.locator('[data-param="tracked"] select')).toHaveCount(0);
  await expect(pyramid.locator(".sc-val")).toHaveText("1");

  // Typed by pointer and keyboard: the board holds it, and the page shows what the board answered.
  await pyramid.locator(".sc-val").click();
  await pyramid.locator("input.sc-edit").fill("2");
  await pyramid.locator("input.sc-edit").press("Enter");
  await expect.poll(async () => (await active())?.pyramid_level, SETTLE).toBe(2);
  await expect(pyramid.locator(".sc-val")).toHaveText("2");

  // Past the board's range it is held to the range (0 to 3), never sent as a value the board refuses.
  await pyramid.locator(".sc-val").click();
  await pyramid.locator("input.sc-edit").fill("7");
  await pyramid.locator("input.sc-edit").press("Enter");
  await expect.poll(async () => (await active())?.pyramid_level, SETTLE).toBe(3);

  await tracked.click();
  await expect.poll(async () => (await active())?.tracked, SETTLE).toBe(false);
  await expect(tracked).toHaveAttribute("aria-checked", "false");
  await view.locator('[data-param="family"] select').selectOption("apriltag_16h5");
  await expect.poll(async () => (await active())?.family, SETTLE).toBe("apriltag_16h5");

  // A node setting no call changes is shown, not offered.
  await view.locator(".adv-summary", { hasText: /params/ }).click();
  const threads = view.locator('[data-param="threads"]');
  await expect(threads).toHaveAttribute("data-param-readonly", "");
  await expect(threads.locator("input, select")).toHaveCount(0);
  await expect(ws.locator(".notice, [data-notice]").filter({ hasText: "Failed" })).toHaveCount(0);
});

test("the Graph view of a running preset is the run's plan as the board reports it", async ({ app, bridge }) => {
  const { ws } = await runApriltag(app, bridge);
  await ws.locator('[data-pipe-mode="graph"]').click();
  const nodes = ws.locator("[data-graph-node]");
  await expect(nodes).toHaveCount(7, SETTLE);
  for (const name of ["Camera Input", "AprilTag Pose", "Multi-Tag Localization", "IMU Sensor", "IMU Orientation", "IMU Pose Fusion", "AprilTag JSON"]) {
    await expect(nodes.filter({ has: app.locator(".g-node-head").getByText(name, { exact: true }) })).toHaveCount(1);
  }
  // The plan's wires between the pipeline's own nodes; the one to the host is the board's, not the pipeline's.
  const edges = ws.locator("[data-edge]");
  await expect(edges).toHaveCount(10);
  await expect(ws.locator('[data-edge="Camera Input → AprilTag Pose"]')).toHaveCount(1);
  await expect(ws.locator('[data-edge="AprilTag Pose → Multi-Tag Localization"]')).toHaveCount(2);
  await expect(ws.locator('[data-edge="AprilTag Pose → AprilTag JSON"]')).toHaveCount(2);
  await expect(ws.locator('[data-edge="Multi-Tag Localization → IMU Pose Fusion"]')).toHaveCount(1);
  await expect(ws.locator('[data-edge="IMU Sensor → IMU Pose Fusion"]')).toHaveCount(1);
  await expect(ws.locator('[data-edge="IMU Orientation → IMU Pose Fusion"]')).toHaveCount(1);
  await expect(ws.locator('[data-edge="IMU Pose Fusion → AprilTag JSON"]')).toHaveCount(2);
  await expect(ws.locator(".graph-canvas")).not.toContainText("host");
});

// A plan edited on the page is not the board's: data is drawn flowing only on the wires of the plan the board reports
// for the run, the page says the plan is edited and not applied, and Reset goes back to the board's plan.
test("an edited plan of a running preset shows no flow on what the board is not running, and Reset returns to the board's", async ({ app, bridge }) => {
  const { ws } = await runApriltag(app, bridge);
  await ws.locator('[data-pipe-mode="graph"]').click();
  const nodes = ws.locator("[data-graph-node]");
  await expect(nodes).toHaveCount(7, SETTLE);
  await expect(ws.locator("[data-edge] .wire-flow")).toHaveCount(10);
  await expect(ws.locator("[data-plan-edited]")).toHaveCount(0);

  // A node from the board's list, laid out apart, and a wire into it from the camera.
  await ws.getByRole("tab", { name: /^Nodes\b/ }).click();
  const library = ws.locator("[data-node-library]");
  await library.getByPlaceholder(/Search nodes/).fill("dense.map");
  await library.locator(".pal-card").first().click();
  await expect(nodes).toHaveCount(8);
  const added = nodes.nth(7);
  await moveToFreeSpace(app, added, ws);
  const from = nodes.filter({ hasText: "Camera Input" }).locator(".g-port-row.out").first();
  const to = added.locator(".g-port-row.in", { hasText: /^\s*frame\s*$/ });
  const a = (await from.boundingBox())!;
  const b = (await to.boundingBox())!;
  await app.mouse.move(a.x + a.width - 4, a.y + a.height / 2);
  await app.mouse.down();
  await app.mouse.move(b.x + 20, b.y + b.height / 2, { steps: 8 });
  await app.mouse.up();
  await expect(ws.locator("[data-edge]")).toHaveCount(11);

  // Nothing flows on it: the board is not running it. The board's own ten wires still do.
  await expect(ws.locator("[data-edge] .wire-flow")).toHaveCount(10);
  await expect(ws.locator('[data-edge="Camera Input → Dense Depth Map"]')).toHaveCount(1);
  await expect(ws.locator('[data-edge="Camera Input → Dense Depth Map"] .wire-flow')).toHaveCount(0);
  await expect(ws.locator("[data-plan-edited]")).toHaveText("edited · not applied");

  // Reset: the board's plan again.
  await ws.locator("[data-graph-reset]").click();
  await expect(nodes).toHaveCount(7);
  await expect(ws.locator("[data-edge]")).toHaveCount(10);
  await expect(ws.locator("[data-plan-edited]")).toHaveCount(0);
});

// A node count the page does not know is not printed: a stored pipeline's card shows the count of the document the
// board keeps (`board.pipeline.list` `pipelines[].nodes`) as its canvas draws it (less the host bridge), a preset the board makes its document for only when it
// runs shows none, a running one shows its run's plan, and the node list's tab shows the board's count.
test("a pipeline's card shows a node count only when the board gives it", async ({ app, bridge }) => {
  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: true, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.deploy");
  // A graph of the user's own: a host bridge, a camera and one detector, as daedalusd keeps one.
  const document = {
    format: "daedalus.graph",
    schema_version: 1,
    metadata: {},
    graph: {
      nodes: [
        { id: "host", kind: "host_bridge", port_types: { apriltag_json: "string" } },
        { id: "styx.source", label: "Camera Input", consts: { latest: { type: "bool", value: true } } },
        { id: "eidos:detectors.apriltag_pose", label: "AprilTag Pose" },
      ],
      edges: [{ from: { node: 1, port: "frame" }, to: { node: 2, port: "frame" }, policy: { kind: "latest_only" } }],
    },
  };
  await bridge.call("board.pipeline.deploy", { id, name: "my-tags", graph_json: JSON.stringify(document), activate: false });

  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="pipelines"]').click();
  const ws = app.locator('[data-workspace="pipelines"]');
  const card = (name: string) =>
    ws.locator(".pipe-list .pipe-wrap").filter({ has: app.locator(".pipe-name").getByText(name, { exact: true }) });
  // The board counts 3 (its host bridge too); the canvas draws the camera and the detector.
  await expect(card("my-tags").locator("[data-pipe-nodes]")).toHaveText("2 nodes", SETTLE);
  await expect(card("mapping-3d-live")).toBeVisible();
  await expect(card("mapping-3d-live").locator("[data-pipe-nodes]")).toHaveCount(0);
  await expect(ws.locator(".pipe-list")).not.toContainText("0 nodes");

  // Running, a preset shows the count of its run's plan.
  const row = card("apriltag-live");
  await row.locator(".pipe-item").click();
  await row.getByRole("button", { name: "Activate" }).click();
  await expect(row.locator("[data-pipe-nodes]")).toHaveText("7 nodes", SETTLE);
  await ws.locator('[data-pipe-mode="graph"]').click();
  await expect(ws.locator("[data-node-count]")).toHaveText("220");
});

// Two tags side by side: each label is clear of the other, so neither one's distance is hidden.
test("the labels of two tags side by side do not cover each other", async ({ app, bridge }) => {
  const { ws } = await runApriltag(app, bridge);
  await bridge.call("sim.node", {
    camera_tags: {
      camera: "lemnos:cam0",
      tags: [
        { id: 3, translation: [-0.06, 0, 2.87] },
        { id: 4, translation: [0.06, 0, 2.87] },
      ],
    },
  });
  const label = (tag: number) => ws.locator("svg.annot-svg text", { hasText: new RegExp(`^\\s*#${tag} ·`) }).first();
  await expect(label(3)).toBeVisible(SETTLE);
  await expect(label(4)).toBeVisible(SETTLE);
  const a = (await label(3).boundingBox())!;
  const b = (await label(4).boundingBox())!;
  const overlap = a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
  expect(overlap, `#3 at ${JSON.stringify(a)}, #4 at ${JSON.stringify(b)}`).toBe(false);
});

// Apply sends the edited plan the way a stored pipeline is sent and run: the board's own document for the pipeline
// (board.pipeline.graph), edited as the page shows it, deployed as "<name> (edited)" and run in its place. The page
// then shows that pipeline as the board reports its run. A refusal is the board's words, whole, and nothing changes.
test("Apply sends the edited plan as a graph of the user's own, and the page shows its run as the board reports it", async ({ app, bridge }) => {
  const { ws, active } = await runApriltag(app, bridge);
  const id = DEMO.running.id;
  await ws.locator('[data-pipe-mode="graph"]').click();
  const nodes = ws.locator("[data-graph-node]");
  await expect(nodes).toHaveCount(7, SETTLE);
  await ws.getByRole("tab", { name: /^Nodes\b/ }).click();
  const library = ws.locator("[data-node-library]");
  await library.getByPlaceholder(/Search nodes/).fill("dense.map");
  await library.locator(".pal-card").first().click();
  await moveToFreeSpace(app, nodes.nth(7), ws);
  const from = nodes.filter({ hasText: "Camera Input" }).locator(".g-port-row.out").first();
  const to = nodes.nth(7).locator(".g-port-row.in", { hasText: /^\s*frame\s*$/ });
  const a = (await from.boundingBox())!;
  const b = (await to.boundingBox())!;
  await app.mouse.move(a.x + a.width - 4, a.y + a.height / 2);
  await app.mouse.down();
  await app.mouse.move(b.x + 20, b.y + b.height / 2, { steps: 8 });
  await app.mouse.up();
  await expect(ws.locator("[data-plan-edited]")).toBeVisible();

  // Refused: the board's words, whole; the edit stays, and the preset still runs.
  await bridge.call("sim.node", { pipeline_fault: "refuse" });
  await ws.locator("[data-plan-apply]").click();
  await expect(ws.getByRole("alert").filter({ hasText: "the board refused the pipeline change (simulated)" })).toBeVisible(SETTLE);
  await expect(ws.locator("[data-plan-edited]")).toBeVisible();
  expect((await active())?.graph).toBe("apriltag-live");

  // Taken: the board keeps the edited document and runs it.
  await bridge.call("sim.node", { pipeline_fault: "none" });
  await ws.locator("[data-plan-apply]").click();
  await expect.poll(async () => (await active())?.graph, SETTLE).toBe("apriltag-live (edited)");
  const kept = (await bridge.call("board.pipeline.graph", { id, name: "apriltag-live (edited)" })) as {
    preset: string | null;
    document: { graph: { nodes: { id: string; consts?: Record<string, unknown> }[]; edges: { from: { node: number; port: string }; to: { node: number; port: string } }[] } };
  };
  expect(kept.preset).toBeNull();
  const kinds = kept.document.graph.nodes.map((n) => n.id);
  expect(kinds).toEqual([
    "host",
    "styx.source",
    "eidos:detectors.apriltag_pose",
    "eidos:aruco.multi_tag_pose",
    "lemnos.imu",
    "lemnos.orientation",
    "eidos:localization.imu_fuse",
    "eidos:export.apriltag_json",
    "eidos:dense.map",
  ]);
  // The board's own constants stay as its document had them.
  expect(kept.document.graph.nodes[1]!.consts?.socket).toEqual({ type: "str", value: "/run/styx/cameras/cam0.isp1.sock" });
  const wires = kept.document.graph.edges.map((e) => `${e.from.node}.${e.from.port}>${e.to.node}.${e.to.port}`);
  expect(wires).toContain("1.frame>8.frame");
  expect(wires).toContain("7.json>0.apriltag_json");
  expect(wires).toHaveLength(12);

  // The page: the new pipeline, as its run reports it; nothing edited, everything it shows runs.
  await ws.getByRole("tab", { name: /^Graphs\b/ }).click();
  await expect(ws.locator(".pipe-list .pipe-wrap.on .pipe-name")).toHaveText("apriltag-live (edited)", SETTLE);
  await expect(nodes).toHaveCount(8, SETTLE);
  await expect(ws.locator("[data-edge]")).toHaveCount(11);
  await expect(ws.locator("[data-edge] .wire-flow")).toHaveCount(11);
  await expect(ws.locator("[data-plan-edited]")).toHaveCount(0);
  await expect(ws.locator("[data-plan-differs]")).toHaveCount(0);
});

// What the board's planner put on a wire (its copies between workers, `eidos_copy:*`) is shown on that wire by the
// board's own ids, as the run's plan reports them; the copies are not drawn as the pipeline's nodes.
test("the copies the board's planner put on a wire are shown on it, as the board reports them", async ({ app, bridge }) => {
  await demoSettled(app);
  await bridge.call("sim.node", { helios_catalog: true, styx: true });
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="pipelines"]').click();
  const ws = app.locator('[data-workspace="pipelines"]');
  const row = ws.locator(".pipe-list .pipe-wrap").filter({ has: app.locator(".pipe-name").getByText("mapping-3d-live", { exact: true }) });
  await expect(row).toBeVisible(SETTLE);
  await row.locator(".pipe-item").click();
  await row.getByRole("button", { name: "Activate" }).click();
  await expect(row.locator(".state-pill.running")).toBeVisible(SETTLE);
  await ws.locator('[data-pipe-mode="graph"]').click();
  await expect(ws.locator("[data-graph-node]")).toHaveCount(11, SETTLE);
  await expect(ws.locator(".graph-canvas")).not.toContainText("Eidos_copy");
  const inserted = ws.locator("[data-edge-inserted]");
  await expect(inserted).toHaveCount(3);
  await expect(ws.locator('[data-edge="AprilTag Pose → Live 3D Mapper"] [data-edge-inserted]')).toHaveText(["eidos_copy:detections", "eidos_copy:refined_corners"]);
  await expect(ws.locator('[data-edge="Live 3D Mapper → Dense Depth Map"] [data-edge-inserted]')).toHaveText("eidos_copy:map_pose");
});
