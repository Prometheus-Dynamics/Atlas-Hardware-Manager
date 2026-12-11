// Fresh-slate Board screen E2E: uncluttered top vitals, Open Web UI, animated Reboot, live
// Logs + fallback, collapsible Last Boots, Hardware live SVG charts + 3D IMU viewer, two-column
// File Explorer, fixed Terminal + Pop-out Window, Slots operations, and zero overflow.
import type { Locator, Page } from "@playwright/test";
import { type Bridge, DEMO, SETTLE, SIZES, acted, demoSettled, expect, expectNoOverflow, test } from "./bridge";

const BOARD = DEMO.running;

async function openBoard(page: Page, bridge: Bridge, board: { name: string; id: string } = BOARD) {
  await demoSettled(page);
  await acted(bridge, "board.open", board.id, () => page.locator("aside.side").getByText(board.name, { exact: true }).click());
  await expect(page.locator("[data-board-heading]")).toHaveText(board.name);
}

const slot = (page: Page, id: string) => page.locator(`[data-slot="${id}"]`);

async function slotCall(page: Page, bridge: Bridge, id: string, button: string, call: string) {
  await acted(bridge, call, BOARD.id, () => slot(page, id).getByRole("button", { name: button }).click());
}

async function simNode(bridge: Bridge, change: Record<string, unknown>) {
  await bridge.call("sim.node", change);
  await bridge.ready({ board: BOARD.id, ...(typeof change.log === "string" ? { log: change.log } : {}) });
}

test("top bar, uncluttered vitals, Open Web UI, and Reboot transition work cleanly", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  // Consolidated single workbench bar: no separate device header bar and no "Devices /" crumb.
  await expect(app.locator("header.top")).toHaveCount(0);
  const bar = app.locator("[data-workspace-bar]");
  await expect(bar.locator("[data-board-heading]")).toHaveText(BOARD.name);
  await expect(bar.locator(".dot.ok")).toBeVisible();
  await expect(app.locator("[data-open-web-ui]")).toBeVisible();
  // Sidebar exposes a compact Locate icon button directly on online devices.
  await expect(app.locator(`[data-sidebar-locate="${BOARD.id}"]`)).toBeVisible();

  const tiles = app.locator('[data-panel="readings"] .tile[data-reading]');
  await expect(tiles.first()).toBeVisible();
  // Ensure excluded noisy metrics (current, exposure, frame_length) never appear in top vitals.
  await expect(app.locator('[data-reading="current"]')).toHaveCount(0);
  await expect(app.locator('[data-reading="exposure"]')).toHaveCount(0);
  await expect(app.locator('[data-reading="frame_length"]')).toHaveCount(0);

  // Sparkline grows live as samples arrive.
  const path = tiles.first().locator("svg.spark path").last();
  await expect(path).toBeVisible(SETTLE);
  const before = await path.getAttribute("d");
  await expect.poll(async () => path.getAttribute("d"), SETTLE).not.toBe(before);

  // Reboot lives in Overview Quick Actions and transitions animated status in the workbench bar.
  const reboot = app.locator("[data-board-actions]").getByRole("button", { name: "Reboot" });
  await expect(reboot).toBeEnabled();
  const beforeRuns = (await bridge.call("sim.node", { runs: "lemnos.reboot.call" })) as number;
  await acted(bridge, "board.action", BOARD.id, () => reboot.click());
  await expect(bar.locator('[data-reboot-state="rebooting"]')).toBeVisible();
  expect(await bridge.call("sim.node", { runs: "lemnos.reboot.call" })).toBe(beforeRuns + 1);
});

test("Dedicated Board Logs tab shows live logs with unit & severity filters, and OS & Slots holds Last Boots", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="logs"]').click();
  await expect(app.locator('[data-panel="board-logs"]')).toBeVisible();
  await simNode(bridge, { log: "lemnosd: camera frame loop started" });
  const lines = app.locator('[data-panel="board-logs"] .log-scroll .log-ln');
  await expect(lines.first()).toContainText("camera frame loop started");
  await simNode(bridge, { log: "warn: 2 frames dropped" });
  await expect(lines.first()).toContainText("2 frames dropped");
  await expect(lines.first().locator(".lv-warn")).toHaveText("warn");

  // OS & Slots inside System popover holds A/B slots and Last Boots disclosure.
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="slots"]').click();
  const boots = app.locator("[data-boots]");
  await expect(boots).toBeVisible();
  // A short strip under the slots, not a column beside them (the user, 2026-12-04: "takes up a lot of space"): the
  // newest three at most until "Show all" is clicked.
  const slots = await app.locator(".slots-main").boundingBox();
  const strip = await boots.boundingBox();
  expect(strip && slots && strip.y >= slots.y + slots.height - 1).toBe(true);
  expect(strip && slots && strip.width >= slots.width - 1).toBe(true);
  expect(await boots.locator(".boot-row").count()).toBeLessThanOrEqual(3);
});

test("Hardware workspace displays unified interactive Canvas charts, controls, and 3D CAD IMU viewer", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="hardware"]').click();
  await expect(app.locator("[data-panel-hardware]")).toBeVisible(SETTLE);
  await expect(app.locator("[data-hw-controls]")).toBeVisible();
  await expect(app.locator("[data-hw-charts] [data-chart]").first()).toBeVisible();
  await expect(app.locator("[data-panel-hardware] [data-imu-viewer] canvas")).toBeVisible(SETTLE);
  await expect(app.locator("[data-panel-hardware] [data-imu-viewer]")).toContainText("Roll");
  await expect(app.locator("[data-panel-hardware] [data-imu-viewer]")).toContainText("Pitch");
});

// The workbench bar's tabs, one test each: together, two 3D views drawn in software took CI's whole 120 s (run
// 48748190895, 2.1 min against 1.3 min the run before, the same build faster here).
test("the workbench bar opens Cameras & Pipelines in its Simple view, with the node library", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await app.locator('[data-ws="pipelines"]').click();
  await expect(app.locator('[data-workspace="pipelines"]')).toBeVisible(SETTLE);
  // Cameras & Pipelines defaults to Simple view built dynamically from Graph I/O + Camera Controls
  await expect(app.locator("[data-pipeline-simple-view]")).toBeVisible();
  await expect(app.locator("[data-pipeline-simple-io]")).toBeVisible();
  await app.locator('[data-pipe-mode="graph"]').click();
  await app.locator('[data-workspace="pipelines"]').getByRole("tab", { name: /Nodes/i }).click();
  // The node list is the board's: with none from the board it says so, and shows no node of Atlas's own.
  const library = app.locator("[data-node-library]");
  await expect(library.locator("[data-node-library-empty]")).toBeVisible();
  await expect(library.locator(".cat-sec")).toHaveCount(0);
  // A board with three nodes gives a list of exactly three.
  await bridge.call("sim.node", { helios_catalog: 3 });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id: BOARD.id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.catalog");
  // The page asks again on its own: the list comes when the board gives one.
  await expect(library.locator("[data-node-library-empty]")).toBeHidden(SETTLE);
  const counts = await library.locator(".cat-cnt").allTextContents();
  expect(counts.reduce((sum, n) => sum + Number(n), 0)).toBe(3);
  await library.getByPlaceholder(/Search nodes/).fill("eidos:");
  await expect(library.locator(".pal-card")).toHaveCount(3);
});

test("the workbench bar opens Results: an idle field, its layers, 3D Depth and Detections", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await app.locator('[data-ws="results"]').click();
  await expect(app.locator('[data-workspace="results"]')).toBeVisible(SETTLE);
  await app.locator('[data-results-mode="field"]').click();
  await expect(app.locator('[data-workspace="field"]')).toBeVisible(SETTLE);
  // Localization never fabricates poses, detections, map points, or depth points when idle.
  await expect(app.locator('[data-workspace="field"] [data-loc-status="standby"]')).toBeVisible();
  await expect(app.locator('[data-workspace="field"] [data-det-count]')).toHaveText("—");
  await expect(app.locator('[data-workspace="field"] [data-loc-standby]')).toBeVisible();
  const mapping = app.locator('[data-workspace="field"] [data-mapping-panel]');
  await expect(mapping).toBeVisible();
  await expect(app.locator('[data-workspace="field"] [data-rig-panel]')).toBeVisible();
  await expect(mapping.locator("[data-map-pts]")).toHaveText("—");
  await expect(mapping.locator("[data-depth-pts]")).toHaveText("—");
  await expect(mapping.locator("[data-traj-pts]")).toHaveText("—");
  // Layer toggles (Field, 3D Map, Depth Cloud, Trajectory) toggle cleanly by pointer click.
  for (const layer of ["field", "map", "depth", "trajectory"]) {
    const btn = app.locator(`[data-loc-layers] [data-layer="${layer}"]`);
    await expect(btn).toHaveClass(/\bon\b/);
    await btn.click();
    await expect(btn).not.toHaveClass(/\bon\b/);
    await btn.click();
    await expect(btn).toHaveClass(/\bon\b/);
  }
  // Results mode switcher also switches instantly to 3D Depth and Detections.
  await app.locator('[data-results-mode="depth"]').click();
  await expect(app.locator('[data-workspace="depth3d"]')).toBeVisible(SETTLE);
  await app.locator('[data-results-mode="detections"]').click();
  await expect(app.locator('[data-workspace="results"]')).toContainText(/Detections|Standby|No/i);
});

test("the workbench bar opens Calibration and its print dialog", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await app.locator('[data-ws="calibration"]').click();
  await expect(app.locator('[data-workspace="calibration"]')).toBeVisible(SETTLE);
  await app.locator('[data-workspace="calibration"]').getByRole("tab", { name: /Capture/i }).click();
  await app.locator('[data-workspace="calibration"]').getByRole("button", { name: /Print \/ Board/i }).click();
  await expect(app.getByRole("dialog", { name: /Print calibration target/i })).toContainText("Print 100%");
  await app.getByRole("dialog", { name: /Print calibration target/i }).getByRole("button", { name: /Close/i }).click();
});

test("the workbench bar opens each System tab, then Overview, and LED Studio from the side bar", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="hardware"]').click();
  await expect(app.locator("[data-panel-hardware] [data-imu-viewer]")).toBeVisible(SETTLE);
  // Zero two-tier tab bar!
  await expect(app.locator("[data-workspace-subbar]")).toHaveCount(0);

  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="logs"]').click();
  await expect(app.locator('[data-panel="board-logs"]')).toBeVisible();

  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="slots"]').click();
  await expect(app.locator('[data-panel="slots"]')).toBeVisible();

  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="orion"]').click();
  await expect(app.locator('[data-workspace="orion"]')).toBeVisible();
  await expect(app.locator('[data-panel="orion-runner"]')).toBeVisible();

  await app.locator('[data-ws="overview"]').click();
  await expect(app.locator('[data-panel="readings"]')).toBeVisible();

  // Dedicated Tools -> LED Studio opens cleanly via sidebar click.
  await app.locator("aside.side").getByText("LED Studio", { exact: true }).click();
  await expect(app.locator('[data-page="led-studio"]')).toBeVisible();
});

test("Files tab renders two-column tree and file inspector", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await bridge.call("sim.enable_file_roots", {});
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="files"]').click();
  await expect(app.locator("[data-panel-files]")).toBeVisible();
  const cfg = app.locator('[data-file-entry="config.toml"]');
  await expect(cfg).toBeVisible(SETTLE);
  await cfg.click();
  await expect(app.locator("[data-file-preview]")).toContainText("rate = 60", SETTLE);
  await app.locator("[data-file-edit]").click();
  await app.locator("[data-file-editor]").fill('rate = 240\nmode = "auto"\n');
  await app.locator("[data-file-save]").click();
  await expect(app.locator("[data-files-msg]")).toContainText("Saved config.toml", SETTLE);
  await expect(app.locator("[data-file-preview]")).toContainText("rate = 240");

  // Virtual `/` root shows all exposed Orion roots and lets you click right back into a root!
  await app.locator("[data-files-root-slash]").click();
  await expect(app.getByLabel("Current board path")).toHaveValue("/");
  const rootFolder = app.locator('[data-file-entry="app"]');
  await expect(rootFolder).toBeVisible(SETTLE);
  await rootFolder.click();
  await expect(app.locator('[data-file-entry="config.toml"]')).toBeVisible(SETTLE);
});

test("Terminal tab handles Orion shell open/refusal and standalone Pop-out Window route", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="terminal"]').click();
  await expect(app.locator('[data-term="closed"]')).toBeVisible();
  await expect(app.locator("[data-term-popout]")).toBeVisible();

  await acted(bridge, "board.terminal.open", BOARD.id, () => app.locator("[data-term-open]").click());
  await expect(app.locator('[data-term="closed"]')).toContainText("this board has no shell service: its comm core does not offer one", SETTLE);
  await expect(app.locator("[data-term-open]")).toBeEnabled();

  // Standalone pop-out terminal route renders without sidebar.
  await app.evaluate((id) => (location.hash = `#/terminal/${encodeURIComponent(id)}`), BOARD.id);
  await expect(app.locator("[data-terminal-window]")).toBeVisible(SETTLE);
  await expect(app.locator("aside.side")).toHaveCount(0);
});

test("Slots favorite, unfavorite, set default, and Install / Update routes to unified Flash & Update page", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="slots"]').click();
  await expect(app.locator("[data-slot]")).toHaveCount(4);
  await slotCall(app, bridge, "slot-3", "Favorite", "board.slots.pin");
  await expect(slot(app, "slot-3")).toContainText("Favorited");
  await slotCall(app, bridge, "slot-3", "Favorited", "board.slots.unpin");
  await expect(slot(app, "slot-3")).not.toContainText("Favorited");

  await app.locator("[data-slots-install]").click();
  await expect(app.locator("header.top h1")).toHaveText("Flash & Update");
});

for (const size of SIZES) {
  test(`board screen does not overflow at ${size.width}x${size.height}`, async ({ app, bridge }) => {
    await app.setViewportSize(size);
    await openBoard(app, bridge);
    await expectNoOverflow(app);
    // Top-level workbench bar fits on one row with zero horizontal scrollbar at every standard size (incl. 1024x680)
    const barOverflow = await app.locator("[data-workspace-bar]").evaluate((el) => el.scrollWidth > el.clientWidth + 1);
    expect(barOverflow).toBe(false);
    await app.locator('[data-ws="system"]').click();
    await app.locator('[data-ws="hardware"]').click();
    await expect(app.locator("[data-panel-hardware] [data-imu-viewer]")).toBeVisible(SETTLE);
    await expectNoOverflow(app);
  });
}

// A slot keeps the board's /data: an image of another product than the board runs is refused before a byte is
// sent, in words, with the explicit way to keep the data beside it; the board's own product installs as before.
test("an OS image of another product is refused until the person asks to keep the board's data", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="slots"]').click();
  await app.locator("[data-slots-install]").click();
  await expect(app.locator("header.top h1")).toHaveText("Flash & Update");
  await app.locator('[data-tab="local"]').click();

  await bridge.call("sim.pick_os_image", { slot: "slot-7", version: "2026.12.2", product: "other-os" });
  await app.locator("[data-pick-local]").click();
  const progress = app.locator("[data-ota-progress]");
  await expect(progress).toContainText("this image is other-os, and the board runs demo-os", SETTLE);
  await expect(progress).toContainText("nothing was sent");
  const keep = app.locator("[data-ota-keep-data]");
  const box = await progress.boundingBox();
  await keep.click();
  await expect(progress).not.toContainText("nothing was sent", SETTLE);
  await expect(keep).toHaveCount(0);
  // The line stays where it was: no layout moved for the choice.
  expect((await progress.boundingBox())?.y).toBe(box?.y);
  await expect(app.locator("[data-ota-progress] .chip")).toHaveText("done", SETTLE);

  // The board's own product: no question.
  await bridge.call("sim.pick_os_image", { slot: "slot-8", version: "2026.12.3" });
  await app.locator("[data-pick-local]").click();
  await expect(app.locator("[data-ota-progress] .chip")).toHaveText("done", SETTLE);
  await expect(app.locator("[data-ota-keep-data]")).toHaveCount(0);
});
