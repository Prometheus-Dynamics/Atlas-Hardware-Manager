// The Telemetry Grid shows what a board reports, and a dash for what none does: never a figure of its own.
import { DEMO, demoSettled, expect, SETTLE, test } from "./bridge";

test("a widget whose reading no board reports shows a dash, and saved made-up widgets are gone", async ({ app }) => {
  await demoSettled(app);
  await app.evaluate(() => {
    const at = (i: number) => ({ col: 1 + (i % 4) * 3, row: 1 + Math.floor(i / 4) * 3, w: 3, h: 3 });
    const unread = ["gauge", "bar", "chart", "sparkline", "compass", "led", "kpi", "text"].map((kind, i) => ({
      id: `u-${kind}`,
      kind,
      title: `unread ${kind}`,
      boardId: "raze:none",
      // Names the made-up figures used to be chosen by.
      sourceKey: ["no-temp:temp", "no-voltage:voltage", "no-power:watts", "no-power:watts", "no-yaw:yaw", "no-flag:flag", "no-temp:temp", "no-status:status"][i],
      localNum: 50,
      localBool: true,
      ...at(i),
    }));
    const madeUp = [
      { id: "w-banner", kind: "banner", title: "Robot Telemetry", boardId: "", sourceKey: "local:status", bannerText: "AUTO READY · ORION TELEMETRY NOMINAL", col: 1, row: 8, w: 4, h: 1 },
      { id: "w-led", kind: "led", title: "Target Lock", boardId: "", sourceKey: "local:lock", localBool: true, col: 5, row: 8, w: 2, h: 1 },
      { id: "v-kpi", kind: "kpi", title: "Pipeline Latency", boardId: "", sourceKey: "local:lat", unit: "ms", localNum: 8.1, col: 7, row: 8, w: 2, h: 1 },
    ];
    localStorage.setItem("atlas.elastic.pages.v3", JSON.stringify([{ id: "p", name: "P", cols: 12, rows: 8, widgets: [...unread, ...madeUp] }]));
    location.hash = "#/dashboard";
  });
  const grid = app.locator(".main");
  await expect(grid.getByText("unread gauge")).toBeVisible(SETTLE);
  // Each of the eight says a dash.
  await expect(grid.getByText("—", { exact: true })).toHaveCount(8, SETTLE);
  await expect(grid).not.toContainText(/47\.2|12\.4|24\.5|4\.8|NOMINAL|AUTO READY|Target Lock|Pipeline Latency|TRUE|ACTIVE/);
});

test("the first page holds only what a board reports", async ({ app }) => {
  await demoSettled(app);
  await app.evaluate(() => {
    localStorage.removeItem("atlas.elastic.pages.v3");
    location.hash = "#/dashboard";
  });
  const grid = app.locator(".main");
  await expect(grid.getByText("Supply Rail")).toBeVisible(SETTLE);
  await expect(grid).not.toContainText(/NOMINAL|AUTO READY|Target Lock/);
});

test("a widget shows its reading when it arrives, and keeps up with it", async ({ app }) => {
  await demoSettled(app);
  await app.evaluate(() => {
    const at = (i: number) => ({ col: 1 + (i % 4) * 3, row: 1 + Math.floor(i / 4) * 4, w: 3, h: 4 });
    const read = (
      [
        ["kpi", "lemnos.gauge1:pressure"],
        ["bar", "lemnos.gauge1:pressure"],
        ["gauge", "lemnos.gauge1:temperature"],
        ["compass", "lemnos.vane0:angle"],
        ["sparkline", "lemnos.unit3:accel_x"],
        ["chart", "lemnos.unit3:accel_x"],
      ] as const
    ).map(([kind, sourceKey], i) => ({ id: `r-${kind}`, kind, title: `read ${kind}`, boardId: "simulated:0123456789abcdef", sourceKey, ...at(i) }));
    localStorage.setItem("atlas.elastic.pages.v3", JSON.stringify([{ id: "p", name: "P", cols: 12, rows: 8, widgets: read }]));
    location.hash = "#/dashboard";
  });
  const grid = app.locator(".main");
  await expect(grid.getByText("read kpi")).toBeVisible(SETTLE);
  await expect(grid.locator(".kpi-num")).toHaveText(/^1\d\d\.\d$/, SETTLE);
  await expect(grid.getByText("—", { exact: true })).toHaveCount(0, SETTLE);
  // It moves: the simulated motion unit never stands still.
  const spark = grid.locator(".w-spark-hdr b").first();
  const first = await spark.innerText();
  await expect(spark).not.toHaveText(first, SETTLE);
  // It keeps coming: past the 12 s the app holds a board open for one ask, the grid has asked again.
  await app.waitForTimeout(16_000);
  const later = await spark.innerText();
  await expect(spark).not.toHaveText(later, SETTLE);
});

test("the orientation view on a second page is live as well", async ({ app }) => {
  await demoSettled(app);
  await app.evaluate(() => {
    const imu = (id: string) => ({ id, kind: "imu", title: id, boardId: "simulated:0123456789abcdef", sourceKey: "imu:3d", col: 1, row: 1, w: 6, h: 6 });
    const pages = ["One", "Two"].map((name) => ({ id: name, name, cols: 12, rows: 8, widgets: [imu(`imu ${name}`)] }));
    localStorage.setItem("atlas.elastic.pages.v3", JSON.stringify(pages));
    location.hash = "#/dashboard";
  });
  const chip = app.locator(".main [data-imu-viewer] .chip");
  await expect(chip).toContainText("Tilt", SETTLE);
  await app.getByRole("button", { name: "Two", exact: true }).click();
  await expect(app.locator(".main").getByText("imu Two")).toBeVisible(SETTLE);
  await expect(chip).toContainText("Tilt", SETTLE);
});

// A camera tile shows its camera's tags as the Pipelines preview boxes them, and its toggle hides and shows them.
test("a camera tile boxes its camera's tags, and its toggle hides them and shows them again", async ({ app, bridge }) => {
  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  await bridge.call("board.pipeline.activate", { id, name: "apriltag-live" });
  await app.evaluate((boardId) => {
    const tile = { id: "cam-tile", kind: "camera", title: "Front Camera", boardId, sourceKey: "camera", cameraId: "topic:styx.lemnos:cam0.preview:preview", col: 1, row: 1, w: 6, h: 5 };
    localStorage.setItem("atlas.elastic.pages.v3", JSON.stringify([{ id: "p", name: "P", cols: 12, rows: 8, widgets: [tile] }]));
    location.hash = "#/dashboard";
  }, id);
  const grid = app.locator(".main");
  const tags = grid.locator('.w-cam [data-detection="tag"]');
  await expect(grid.locator(".w-cam img")).toBeVisible(SETTLE);
  await expect.poll(() => tags.count(), SETTLE).toBeGreaterThan(0);

  const toggle = grid.locator("[data-tile-overlay-toggle]");
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "false", SETTLE);
  await expect(tags).toHaveCount(0, SETTLE);

  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "true", SETTLE);
  await expect.poll(() => tags.count(), SETTLE).toBeGreaterThan(0);
});

test("default Vision page auto-binds Front Camera to the real connected board's first camera", async ({ app, bridge }) => {
  await demoSettled(app);
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await app.evaluate(() => {
    localStorage.removeItem("atlas.elastic.pages.v3");
    location.hash = "#/dashboard";
  });
  const grid = app.locator(".main");
  await expect(grid.getByText("Supply Rail")).toBeVisible(SETTLE);
  await grid.getByRole("button", { name: "Vision", exact: true }).click();
  await expect(grid.getByText("Front Camera")).toBeVisible(SETTLE);
  await expect(grid.locator(".w-cam img")).toBeVisible(SETTLE);
});
