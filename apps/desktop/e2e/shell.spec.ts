// Shell & navigation E2E: unified sidebar without Robot clutter, state arrival by events,
// persisted inventory on restart, loading skeletons, unreachable recovery, and viewport overflow.
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DEMO, SETTLE, SIZES, demoSettled, expect, expectNoOverflow, holdSnapshot, startBridge, test } from "./bridge";

test("the simulated devices arrive by events and fill the clean sidebar tree (no Robot section)", async ({ app }) => {
  const titlebar = app.locator("[data-titlebar]");
  const side = app.locator("aside.side");
  await expect(titlebar.locator(".tb-brand b")).toHaveText("Atlas");
  await expect(titlebar.locator(".tb-ver")).toHaveText(/^\d{4}\.\d+\.\d+-dev/);
  await demoSettled(app);
  await expect(side.locator("a.nav .dot.acc")).toHaveCount(1);
  await expect(side.locator("a.nav .t")).toHaveText([
    "All devices",
    "sc-practice",
    "bench-a",
    "bench-c",
    "bench-b",
    "old-bench",
    "SD card 64 GB",
    "Flash & Update",
    "Telemetry Grid",
    "Color Calibration",
    "LED Studio",
    "Docs",
    "Atlas Logs",
    "Settings",
  ]);
  await expect(side).toContainText("Bootloaders");
  await expect(side).not.toContainText("Practice field");
  await app.evaluate(() => {
    location.hash = "#/virtual";
  });
  await expect(app).toHaveURL(/#\/devices$/, SETTLE);
});

test("a board that goes away moves to Offline, and comes back", async ({ app, bridge }) => {
  const side = app.locator("aside.side");
  await demoSettled(app);
  await expect(side.locator("a.nav.off")).toHaveText(["old-bench"]);
  await bridge.call("sim.set_online", { id: DEMO.recovery.id, online: false });
  await expect(side.locator("a.nav.off")).toHaveText(["bench-c", "old-bench"]);
  await bridge.call("sim.set_online", { id: DEMO.recovery.id, online: true });
  await expect(side.locator("a.nav.off")).toHaveText(["old-bench"]);
});

test("the tree leads to each screen and back works", async ({ app }) => {
  const side = app.locator("aside.side");
  await expect(side.locator("a.nav.on")).toContainText("All devices");
  await side.getByText("Telemetry Grid").click();
  await expect(app.locator("header.top h1")).toHaveText("Telemetry Grid");
  await side.getByText("Color Calibration").click();
  await expect(app.locator("header.top h1")).toHaveText("Color Calibration");
  await side.getByText("Docs", { exact: true }).click();
  await expect(app.locator('[data-panel="docs"] .pd-article')).toBeVisible();
  await side.getByText("Settings").click();
  await expect(app.locator("header.top h1")).toHaveText("Settings");
  await side.getByText("Atlas Logs").click();
  await expect(app.locator("header.top h1")).toHaveText("Atlas Logs");
  await app.goBack();
  await expect(app.locator("header.top h1")).toHaveText("Settings");
  await side.getByText("All devices").click();
  await expect(app.locator("header.top h1")).toHaveText("Devices");
});

test("it opens with the last known inventory before any scan answers", async ({ browser }) => {
  const dataDir = mkdtempSync(join(tmpdir(), "atlas-e2e-"));
  const first = await startBridge(dataDir);
  const page = await browser.newPage();
  await page.goto(first.url);
  await demoSettled(page);
  await expect
    .poll(() => {
      try {
        return (JSON.parse(readFileSync(join(dataDir, "data", "inventory.json"), "utf8")) as { devices: unknown[] }).devices.length;
      } catch {
        return 0;
      }
    }, SETTLE)
    .toBe(6);
  await first.stop();

  const second = await startBridge(dataDir);
  const snapshot = (await second.call("snapshot")) as { topics: { inventory: { devices: { id: string; presence: string }[] } } };
  expect(snapshot.topics.inventory.devices.filter((d) => !d.id.startsWith("removable-disk:"))).toHaveLength(6);
  await page.goto(second.url);
  await demoSettled(page);
  await page.close();
  await second.stop();
  rmSync(dataDir, { recursive: true, force: true });
});

test("before the core's first answer every screen shows loading bars", async ({ page, bridge }) => {
  const release = await holdSnapshot(page);
  await page.goto(bridge.url);
  const side = page.locator("aside.side");
  await expect(side.locator("[data-loading] .ph-skel")).toHaveCount(2);
  const screens = [
    "#/devices",
    `#/board/${encodeURIComponent(DEMO.running.id)}`,
    `#/systemcore/${encodeURIComponent(DEMO.controller.id)}`,
    "#/flash",
    "#/settings",
  ];
  for (const hash of screens) {
    await page.evaluate((to) => (location.hash = to), hash);
    await expect.poll(() => page.evaluate(() => location.hash), { message: hash }).toBe(hash);
    await expect(page.locator(".main .ph-skel").first(), hash).toBeVisible();
  }
  const security = page.locator('[data-panel="security"]').getByRole("switch");
  await expect(security).toBeDisabled();
  release();
  await demoSettled(page);
  await expect(security).toBeEnabled();
});

test("an unreachable core reports clearly and recovers automatically", async ({ page, bridge }) => {
  await page.route("**/call", (route) => route.abort());
  await page.goto(bridge.url);
  const note = page.locator('[data-panel="unreachable"] .note.err');
  await expect(note).toContainText("Atlas cannot reach its own core");
  await page.unroute("**/call");
  await demoSettled(page);
  await expect(page.locator('[data-panel="unreachable"]')).toHaveCount(0);
  await expect(page.locator(".tr.dev")).toHaveCount(6);
});

// One lost file left the page blank until Atlas was started again.
for (const kind of ["js", "css"]) {
  test(`a page whose ${kind} file does not arrive is asked for again until it is there`, async ({ page, bridge }) => {
    let lost = 0;
    await page.route(new RegExp(`/assets/Board-.*\\.${kind}$`), (route) => (lost++ < 2 ? route.abort() : route.continue()));
    await page.goto(`${bridge.url}/#/board/${encodeURIComponent(DEMO.running.id)}`);
    await expect(page.locator(".main [data-board-heading]")).toBeVisible(SETTLE);
    // A sheet that did not arrive stays in the page for a moment and refuses to say its rules.
    const styled = () =>
      page.evaluate(() =>
        [...document.styleSheets].some((s) => {
          try {
            return /Board-/.test(s.href ?? "") && s.cssRules.length > 0;
          } catch {
            return false;
          }
        }),
      );
    await expect.poll(styled, SETTLE).toBe(true);
    expect(lost).toBeGreaterThan(2);
  });
}

for (const size of SIZES) {
  test(`nothing overflows at ${size.width}x${size.height}`, async ({ app }) => {
    await app.setViewportSize(size);
    await demoSettled(app);
    await expectNoOverflow(app);
  });
}

// The user's ruling (2026-12-05): no redesign, but sharp corners, very slightly rounded (2 px, less than the first 3 px), and panels close together.
// Measured on the running app: a panel's corners and the space between the body's panels.
for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });
    test(`panels have a small corner radius and sit close together (${colorScheme})`, async ({ app }) => {
      await demoSettled(app);
      const look = await app.evaluate(() => {
        const panel = getComputedStyle(document.querySelector(".body > .panel")!);
        const body = getComputedStyle(document.querySelector(".body")!);
        return { radius: panel.borderTopLeftRadius, gap: body.rowGap, padding: body.paddingTop };
      });
      expect(look).toEqual({ radius: "2px", gap: "6px", padding: "6px" });
    });
  });
}
