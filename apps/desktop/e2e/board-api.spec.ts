// The board API over Orion (the simulated helios-api, atlas-sim-node `helios`: the board's `helios-*`
// resource): Overview and the Logs page read the board's journal, by unit, and follow it; Restart Software asks the
// board, and the board's journal says so. A board without that resource shows neither.
import type { Page } from "@playwright/test";
import { type Bridge, DEMO, SETTLE, demoSettled, expect, expectNoOverflow, test } from "./bridge";

const BOARD = DEMO.running;

async function openBoard(page: Page, bridge: Bridge, helios: boolean) {
  await demoSettled(page);
  if (helios) await bridge.call("sim.node", { helios: true });
  await page.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  await expect(page.locator("[data-board-heading]")).toHaveText(BOARD.name);
}

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test(`Logs reads the board's journal by unit and follows it, and Restart Software asks the board (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      await openBoard(app, bridge, true);
      const restart = app.locator("[data-software-restart]");
      await expect(restart).toBeVisible(SETTLE);

      // Overview's Live Board Log reads it too, the newest line first, before the Logs page was ever opened.
      const dash = app.locator('[data-panel="overview-dash"]');
      await expect(dash).toContainText("helios-api: serving on :5800", SETTLE);
      await expect(dash.locator(".log-msg").first()).toHaveText(/helios-api: heartbeat \d+/, SETTLE);

      await app.locator('[data-ws="system"]').click();
      await app.locator('[data-ws="logs"]').click();
      const logs = app.locator('[data-panel="board-logs"]');
      await expect(logs).toContainText("helios-api: serving on :5800", SETTLE);
      await expect(logs).toContainText("Booting Linux on physical CPU 0x0");
      await expect(logs).not.toContainText("does not yet stream");

      // One unit: the board gives only its lines.
      const units = logs.getByRole("radiogroup", { name: "Service unit filter" });
      await units.getByRole("button", { name: "helios-api.service", exact: true }).click();
      await expect(logs).toContainText("helios-api: calibration: no session", SETTLE);
      await expect(logs).not.toContainText("Booting Linux");
      await expect(logs.locator(".log-ln").filter({ hasText: "no session" }).locator(".log-lvl")).toHaveText("err");

      // Following: a line the board writes later comes without a refresh.
      await expect(logs).toContainText(/helios-api: heartbeat \d+/, SETTLE);

      // Restart Software is available in System dropdown Maintenance actions from any tab (as well as Overview Quick Actions).
      await app.locator('[data-ws="system"]').click();
      await app.locator('[data-sys-action="restart-software"]').click();
      await expect(app.locator('[data-software-restart-said="ok"]')).toHaveText("Software restarting", SETTLE);
      await expect(logs).toContainText("helios-api: restart asked", SETTLE);
    });

    test(`a board without the board API over Orion shows no Restart Software and keeps the older logs (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      await openBoard(app, bridge, false);
      await app.locator('[data-ws="system"]').click();
      await app.locator('[data-ws="logs"]').click();
      await expect(app.locator('[data-panel="board-logs"]')).toBeVisible(SETTLE);
      await expect(app.locator("[data-journal-refresh]")).toHaveCount(0);
      await expect(app.locator("[data-software-restart]")).toHaveCount(0);
    });
  });
}

// The pipeline calls reach the board over Orion, as actions of its `helios-*` resource: the simulated helios-api
// answers with no daedalusd. A board without that resource refuses them in Orion's words; nothing goes over HTTP.
test("board.pipeline.* goes to the board's helios-api over Orion", async ({ app, bridge }) => {
  await demoSettled(app);
  const id = BOARD.id;
  await expect(bridge.call("board.pipeline.list", { id })).rejects.toThrow(
    "board.pipeline.list is not on this board: no helios-api answers it over Orion",
  );
  await bridge.call("sim.node", { helios: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.list");
  const list = (await bridge.call("board.pipeline.list", { id })) as { available: boolean; reason: string };
  expect(list).toMatchObject({ available: false, reason: "daedalusd is not running on the simulated board" });
  const catalog = (await bridge.call("board.pipeline.catalog", { id })) as { nodes: unknown[]; next: unknown };
  expect(catalog.nodes).toEqual([]);
  expect(catalog.next).toBeNull();
});

// helios-api pages the catalog (HeliOS 268f9226 `api/board.toml` `board.pipeline.catalog`): `after` a node id,
// `next` the id to ask after, null on the last page. The simulated one serves HeliOS's fixture page for page.
test("board.pipeline.catalog pages, and the Nodes list holds every page's nodes", async ({ app, bridge }) => {
  await demoSettled(app);
  const id = BOARD.id;
  await bridge.call("sim.node", { helios_catalog: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.catalog");
  type Page = { count: number; nodes: { id: string }[]; next: string | null };
  const ids: string[] = [];
  let after = "";
  for (let pages = 0; ; pages += 1) {
    expect(pages).toBeLessThan(12);
    const page = (await bridge.call("board.pipeline.catalog", { id, after })) as Page;
    expect(page.count).toBe(page.nodes.length);
    ids.push(...page.nodes.map((node) => node.id));
    if (page.next === null) break;
    after = page.next;
  }
  // HeliOS's fixture: 244 nodes on 10 pages (sim-node board-pipeline.json).
  expect(ids).toHaveLength(244);
  expect(ids).toContain("eidos:detectors.apriltag_pose");
  expect(ids.at(-1)).toBe("styx.stereo_source");

  await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  await app.locator('[data-ws="pipelines"]').click();
  await app.getByRole("tab", { name: /^Nodes\b/ }).click();
  const library = app.locator("[data-node-library]");
  await library.getByPlaceholder(/Search nodes/).fill("styx.stereo_source");
  // The last page's last node is there: the palette asked after every `next`. Its title is the board's own.
  await expect(library.locator(".pal-card", { hasText: "Stereo Camera Input" })).toHaveCount(1, SETTLE);
});

// With daedalusd running, the Pipelines page reads the board's answers by helios/api/board.toml's shapes: the
// stored pipelines (`graphs`), and once one is activated by a click, its step timings (`heatmap`, 1200 + 800 µs)
// and its tag, from the board's detections topic (`<resource>.detections`, one result per camera frame): drawn on the
// preview frame of the same capture time, at the results' own rate (15 a second, the simulated camera's).
test("Pipelines lists the board's stored pipelines, and an activated one shows its timings and tag", async ({ app, bridge }) => {
  await demoSettled(app);
  const id = BOARD.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  await app.locator('[data-ws="pipelines"]').click();
  const stored = app.locator(".pipe-wrap", { has: app.locator(".pipe-name", { hasText: /^apriltag-live$/ }) });
  await expect(stored).toBeVisible(SETTLE);
  await expect(app.locator(".pipe-wrap", { has: app.locator(".pipe-name", { hasText: /^mapping-3d-live$/ }) })).toBeVisible();
  await stored.locator(".pipe-item").click();
  await stored.getByRole("button", { name: "Activate" }).click();
  await expect(stored.locator(".state-pill.running")).toBeVisible(SETTLE);
  const workspace = app.locator('[data-workspace="pipelines"]');
  // The board's own step timings, summed: 1200 + 800 µs a frame. No rate is made up from it.
  await expect(workspace.locator("[data-pipeline-timing]")).toHaveText("processing 2.0 ms/frame", SETTLE);
  await expect(workspace).toContainText("1 tag", SETTLE);
  // The camera's true measured sensor capture rate (`styx.list` `measured_milli: 59_900` -> 60 fps) beside
  // the pipeline results' own rate (15/s in the simulation), never conflating sensor FPS with pipeline rate.
  await expect(workspace.locator("[data-stream-fps]")).toHaveText("camera 60 fps", SETTLE);
  await expect(workspace.locator("[data-result-rate]")).toHaveText("results 15/s", SETTLE);
  // The tag is drawn in the frame's own pixels (160 x 120), on the frame it was found on: while the preview names its
  // frames, a result is drawn only over its own frame, so the tag being there means it was paired.
  const overlay = workspace.locator("[data-pipeline-preview-pane] .annot-svg");
  await expect(overlay).toHaveAttribute("viewBox", "0 0 160 120", SETTLE);
  await expect(overlay.locator("polygon")).toHaveCount(1);
  // The board lists its pipelines by name only: that the result is a tag is the result's own word (its family).
  await expect(overlay.locator("[data-detection]")).toHaveAttribute("data-detection", "tag");
  await expect(overlay.locator("polygon")).toHaveAttribute("stroke", "#10b981");
  await expectNoOverflow(app);

  // Results of another kind, with no family, are not drawn as tags.
  await app.route("**/updates?*", async (route) => {
    const reply = await (await route.fetch()).json();
    for (const { data } of reply.updates ?? []) {
      if (!data?.detections?.length) continue;
      data.family = null;
      for (const d of data.detections) delete d.family;
    }
    await route.fulfill({ json: reply });
  });
  await expect(overlay.locator('[data-detection="other"] polygon')).toHaveAttribute("stroke", "#f59e0b", SETTLE);
  await app.unrouteAll({ behavior: "ignoreErrors" });
});

// While results go from none to many and back (the simulated pipeline's tags cycle 0..4, one step a second), nothing
// outside the live output moves: the controls under it, the picture and the rates strip keep their boxes, a tag keeps
// its row in id order once seen, and a frame without it leaves the row empty (2026-12-09 board-page order).
test("the board page holds still while results go from none to many", async ({ app, bridge }) => {
  await demoSettled(app);
  await bridge.call("sim.node", { helios_catalog: 3, styx: true, tags: "cycle:4" });
  await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  await app.locator('[data-ws="pipelines"]').click();
  const stored = app.locator(".pipe-wrap", { has: app.locator(".pipe-name", { hasText: /^apriltag-live$/ }) });
  await expect(stored).toBeVisible(SETTLE);
  await stored.locator(".pipe-item").click();
  const ws = app.locator('[data-workspace="pipelines"]');
  const stage = ws.locator("[data-pipeline-simple-view]");
  const stageBox = async () => {
    const b = await stage.boundingBox();
    return b && [Math.round(b.x), Math.round(b.y), Math.round(b.width), Math.round(b.height)];
  };
  await expect(stage).toBeVisible(SETTLE);
  const stageBefore = await stageBox();
  await stored.getByRole("button", { name: "Activate" }).click();
  await expect(stored.locator(".state-pill.running")).toBeVisible(SETTLE);
  // Starting it says so on its own card only: nothing comes above the stage.
  expect(await stageBox()).toEqual(stageBefore);
  const rows = ws.locator("[data-out-row]");
  await expect(rows).toHaveCount(4, SETTLE);
  // One switcher: the left list. The header names the pipeline and picks nothing.
  await expect(ws.getByRole("combobox", { name: "Active pipeline" })).toHaveCount(0);
  await expect(ws.locator("[data-runs-toggle]")).toHaveCount(0);
  await expect(ws.locator("[data-pipe-current]")).toHaveText("apriltag-live");
  const box = async (selector: string) => {
    const b = await ws.locator(selector).first().boundingBox();
    return b && [Math.round(b.x), Math.round(b.y), Math.round(b.width), Math.round(b.height)];
  };
  const watched = ["[data-pipeline-simple-io] .sec-card:nth-of-type(2)", "[data-live-output]", "[data-pipeline-preview-pane]", "[data-stage-rates]"];
  const first = await Promise.all(watched.map(box));
  const counts = new Set<string>();
  for (let i = 0; i < 25; i++) {
    expect(await Promise.all(watched.map(box))).toEqual(first);
    await expect(rows).toHaveCount(4);
    expect(await rows.evaluateAll((els) => els.map((e) => e.getAttribute("data-out-row")))).toEqual(["7", "8", "9", "10"]);
    counts.add(String(await rows.locator(":scope:not(.gone)").count()));
    await app.waitForTimeout(250);
  }
  // It saw both ends: no tag in view and all four.
  expect(counts.has("0") && counts.has("4"), `counts seen: ${[...counts]}`).toBe(true);
  // No figure is shown in two places: one camera rate, one results rate, one latency, one processing time.
  const text = await ws.innerText();
  // (A camera mode's own rate, "120 fps (RG10)" in its picker, is a setting, not one of these.)
  for (const figure of [/\b\d+ fps(?! \()/g, /\d+\/s\b/g, /(?<![\d.])\d+ ms\b/g, /processing [\d.]+ ms/g]) {
    expect(text.match(figure) ?? [], String(figure)).toHaveLength(1);
  }
  // Stopping it, too, changes its card and nothing above the stage.
  await stored.getByRole("button", { name: "Stop" }).click();
  await expect(stored.locator(".state-pill.stored")).toBeVisible(SETTLE);
  expect(await stageBox()).toEqual(stageBefore);
});

// A pipeline is shown running or stopped only on the board's word (coordinator, 2026-12-09): a start or stop shows as
// pending on its card until the board answers or the call fails; a refusal or no answer leaves the card as the board
// last said, with why on the card; a start the board takes shows ACTIVE from what the board then lists.
test("a pipeline is marked running or stopped only on the board's word", async ({ app, bridge }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  // A board with no pipeline runtime has listed no pipeline, so none is shown: not even a stored one.
  await app.locator('[data-ws="pipelines"]').click();
  await expect(app.locator(".pipe-list")).toBeVisible(SETTLE);
  await expect(app.locator(".pipe-list .pipe-wrap")).toHaveCount(0);

  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await app.locator('[data-ws="overview"]').click();
  await app.locator('[data-ws="pipelines"]').click();
  const card = app.locator(".pipe-wrap", { has: app.locator(".pipe-name", { hasText: /^apriltag-live$/ }) });
  await expect(card).toBeVisible(SETTLE);
  // Nothing runs before the board says so.
  await expect(app.locator(".pipe-list .state-pill.running")).toHaveCount(0);
  const fault = app.locator('[data-pipe-fault="apriltag-live"]');

  // Refused: the reason on the card, the card still Stored.
  await bridge.call("sim.node", { pipeline_fault: "refuse" });
  await card.getByRole("button", { name: "Activate" }).click();
  await expect(fault).toContainText("Activate failed", SETTLE);
  await expect(fault).toContainText("the board refused the pipeline change");
  await expect(card.locator(".state-pill.stored")).toBeVisible();
  await expect(card.locator(".state-pill.running")).toHaveCount(0);

  // Not answered: pending on the card for as long as the call waits, never ACTIVE; then why, and Stored again.
  await bridge.call("sim.node", { pipeline_fault: "silent" });
  await card.getByRole("button", { name: "Activate" }).click();
  await expect(fault).toHaveCount(0);
  const pending = card.locator('[data-pipe-pending="starting"]');
  await expect(pending).toBeVisible();
  await expect(card.getByRole("button", { name: "Activate" })).toBeDisabled();
  await app.waitForTimeout(3000);
  await expect(pending).toBeVisible();
  await expect(card.locator(".state-pill.running")).toHaveCount(0);
  await expect(fault).toContainText("Activate failed", { timeout: 60_000 });
  await expect(pending).toHaveCount(0);
  await expect(card.locator(".state-pill.stored")).toBeVisible();

  // Taken: ACTIVE from the board's own list, and the earlier failure is gone.
  await bridge.call("sim.node", { pipeline_fault: "none" });
  await card.getByRole("button", { name: "Activate" }).click();
  await expect(card.locator(".state-pill.running")).toBeVisible(SETTLE);
  await expect(fault).toHaveCount(0);
  // One place to start and stop it, and to see it runs: its card (no header Stop, no Live/Idle pill).
  await expect(app.getByRole("button", { name: "Stop", exact: true })).toHaveCount(1);
  await expect(app.locator("[data-pipeline-status]")).toHaveCount(0);

  // A refused stop leaves it running.
  await bridge.call("sim.node", { pipeline_fault: "refuse" });
  await card.getByRole("button", { name: "Stop" }).click();
  await expect(fault).toContainText("Stop failed", SETTLE);
  await expect(card.locator(".state-pill.running")).toBeVisible();
  await bridge.call("sim.node", { pipeline_fault: "none" });
});

// A graph with a constant outside its port's declared limits is refused as the call's error in daedalusd's words
// (HeliOS aa0ba5c9), and those words reach the page whole: Apply shows the error's text as it came.
test("a deploy outside a declared range fails with daedalusd's words, whole", async ({ app, bridge }) => {
  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.deploy");
  const held = (await bridge.call("board.pipeline.graph", { id, name: "stereo-depth-live" })) as {
    document: { graph: { nodes: { id: string; consts?: Record<string, { value: unknown }> }[] } };
  };
  const document = structuredClone(held.document);
  const index = document.graph.nodes.findIndex((n) => n.id === "eidos:depth.stereo");
  document.graph.nodes[index]!.consts!.num_disparities!.value = 999;
  const refused = await bridge
    .call("board.pipeline.deploy", { id, name: "too wide", graph_json: JSON.stringify(document), activate: true })
    .then(() => "", (e: Error) => e.message);
  expect(refused).toBe(
    `graph \`too wide\` was not stored: const \`eidos:depth.stereo#${index}.num_disparities\` was refused: node \`eidos:depth.stereo\` port \`num_disparities\`: 999 breaks max 256`,
  );
});
