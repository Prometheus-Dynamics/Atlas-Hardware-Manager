// Unified Devices screen E2E: clean Controllers/Boards/Disks/Offline groups, calm Watching
// indicator (never stuck spinning), Scan now button, Pause/Resume, and zero overflow.
import type { Locator, Page } from "@playwright/test";
import { DEMO, SIZES, demoSettled, expect, expectNoOverflow, test } from "./bridge";

const row = (page: Page, record: { id: string }): Locator => page.locator(`.tr.dev[data-device="${record.id}"]`);

test("every device is grouped cleanly without a Robot section and Watching status replaces stuck spinner", async ({ app }) => {
  await demoSettled(app);
  await expect(app.locator("header.top h1")).toHaveText("Devices");
  await expect(app.locator(".tr.dev")).toHaveCount(6);
  await expect(app.locator(".tr.g .g-title")).toHaveText([
    "Controllers",
    "Boards & sensors",
    "Bootloader devices",
    "Removable disks",
    "Offline",
  ]);
  // No redundant Watching chip; Scan now & Pause/Resume work cleanly.
  await expect(app.locator('[data-scan="on"]')).toHaveCount(0);
  await app.locator("[data-scan-now]").click();

  // Pause & Resume toggle works cleanly.
  await app.getByRole("button", { name: "Pause" }).click();
  await expect(app.locator('[data-scan="off"]')).toContainText("Scan paused");
  await app.getByRole("button", { name: "Resume" }).click();
  await expect(app.locator('[data-scan="off"]')).toHaveCount(0);

  // Running board, controller, boot-ROM, disk, and offline rows show inline state badges & product chips.
  await expect(row(app, DEMO.running).locator(".state-inline.ok")).toHaveText("Online");
  await expect(row(app, DEMO.controller).locator("[data-product-badge]")).toHaveText("SystemCore");
  await expect(row(app, DEMO.controller).locator(".state-inline.warn")).toHaveText("Needs Orion");
  await expect(row(app, DEMO.bootRom).locator("[data-product-badge]")).toHaveText("Bootloader");
  await expect(row(app, DEMO.bootRom).locator(".state-inline.acc")).toHaveText("Boot ROM, waiting");
  await expect(row(app, DEMO.bootRom).getByRole("button", { name: "Flash" })).toBeVisible();
  await expect(row(app, DEMO.disk).locator(".state-inline")).toHaveText("Removable disk");
  await expect(row(app, DEMO.offline).locator(".state-inline")).toHaveText("Offline");
});

test("clicking any device row opens its unified screen", async ({ app }) => {
  await demoSettled(app);
  const routes: [{ id: string }, RegExp][] = [
    [DEMO.running, /#\/board\//],
    [DEMO.controller, /#\/systemcore\//],
    [DEMO.bootRom, /#\/flash\//],
    [DEMO.disk, /#\/disk\//],
    [DEMO.offline, /#\/board\//],
  ];
  for (const [rec, pattern] of routes) {
    await app.locator("aside.side").getByText("All devices").click();
    await row(app, rec).click();
    await expect.poll(() => app.evaluate(() => location.hash)).toMatch(pattern);
  }
});

// A controller whose own Orion node answers reads "Orion ready", in the list and on its page; when the node goes, it
// reads "Needs Orion" again. Before, the controller's :9200 probe (not run yet, or timed out) replaced what the node
// showed, and it read "Needs Orion" while Orion was up.
const CONTROLLER_NODE = "sim-bench:SIM-SC-NODE";
for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });
    test(`a controller whose Orion answers reads Orion ready, not Needs Orion (${colorScheme})`, async ({ app, bridge }) => {
      await demoSettled(app);
      const state = row(app, DEMO.controller).locator(".state-inline");
      await expect(state).toHaveText("Needs Orion");
      await bridge.call("sim.set_online", { id: CONTROLLER_NODE, online: true });
      await expect(state).toHaveText("Orion ready");
      await expect(app.locator(`.tr.dev[data-device="${CONTROLLER_NODE}"]`)).toHaveCount(0);
      await row(app, DEMO.controller).click();
      await expect(app.locator('[data-orion-state="installed"]')).toHaveText("Orion live");
      await app.locator("aside.side").getByText("All devices").click();
      await bridge.call("sim.set_online", { id: CONTROLLER_NODE, online: false });
      await expect(state).toHaveText("Needs Orion");
    });
  });
}

// Forget all offline takes every offline record, the ones the list folds away included, and a scan does not bring
// them back while they stay away. The single Forget on an offline row is whole at the narrowest size.
type Snapshot = { topics: Record<string, unknown> };
const offlineRecords = async (bridge: { call(name: string, args?: unknown): Promise<unknown> }) => {
  const { topics } = (await bridge.call("snapshot")) as Snapshot;
  const inventory = topics["inventory"] as { devices: { id: string; presence: string; robot: string | null }[] };
  return inventory.devices.filter((device) => device.presence === "offline" && device.robot === null).map((d) => d.id);
};
for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });
    test(`Forget all offline forgets every offline record and a scan keeps them gone (${colorScheme})`, async ({ app, bridge }) => {
      await app.setViewportSize(SIZES[0]);
      await demoSettled(app);
      const forget = row(app, DEMO.offline).locator("[data-forget-device]");
      await expect(forget).toBeVisible();
      const [button, cell] = await Promise.all([forget.boundingBox(), row(app, DEMO.offline).locator(".dev-acts").boundingBox()]);
      expect(button!.x + button!.width).toBeLessThanOrEqual(cell!.x + cell!.width + 0.5);
      expect(button!.x).toBeGreaterThanOrEqual(cell!.x - 0.5);
      expect(await offlineRecords(bridge)).toContain(DEMO.offline.id);

      await app.locator("[data-forget-offline]").click();
      await expect(app.locator("[data-panel=\"devices\"] .notice-row")).toContainText("Forgot");
      await expect(row(app, DEMO.offline)).toHaveCount(0);
      await expect(app.locator(".tr.g .g-title", { hasText: "Offline" })).toHaveCount(0);
      expect(await offlineRecords(bridge)).toEqual([]);

      await app.locator("[data-scan-now]").click();
      await expect(app.locator("[data-scan-now]")).toHaveText("Scan now");
      await app.waitForTimeout(1500);
      await expect(row(app, DEMO.offline)).toHaveCount(0);
      expect(await offlineRecords(bridge)).toEqual([]);
    });
  });
}

// Every column boundary drags with a real pointer; the widths are saved, come back after a reload, and hold in a
// narrow window where they fit (a fixed grid used to replace them below 1120 px). Where they do not fit, a column
// gives way down to its floor and nothing spills (expectNoOverflow).
const GRIPS = [
  ["Resize OS/Product column", 1],
  ["Resize Version column", 2],
  ["Resize Actions column", 3],
] as const;
const headWidths = (page: Page) =>
  page.locator(".tr.h.dev-grid > .hc").evaluateAll((cells) => cells.map((cell) => Math.round(cell.getBoundingClientRect().width)));
for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });
    test(`every column drags, is saved, and holds in a narrow window (${colorScheme})`, async ({ app }) => {
      await app.setViewportSize(SIZES[1]);
      await demoSettled(app);
      const before = await headWidths(app);
      for (const [label] of GRIPS) {
        const grip = app.getByRole("separator", { name: label });
        const box = (await grip.boundingBox())!;
        const x = box.x + box.width / 2;
        const y = box.y + box.height / 2;
        await app.mouse.move(x, y);
        await app.mouse.down();
        await app.mouse.move(x - 8, y, { steps: 3 });
        await app.mouse.move(x - 16, y, { steps: 3 });
        await app.mouse.up();
      }
      const dragged = await headWidths(app);
      for (const [, column] of GRIPS) expect(dragged[column]).toBe(before[column]! + 16);
      // A row's cells line up with the header's.
      const cells = await row(app, DEMO.running)
        .locator(":scope > *")
        .evaluateAll((els) => els.map((el) => Math.round(el.getBoundingClientRect().width)));
      for (const [, column] of GRIPS) expect(cells[column]).toBe(dragged[column]);

      await app.reload();
      await demoSettled(app);
      expect(await headWidths(app)).toEqual(dragged);

      await app.setViewportSize(SIZES[0]);
      const narrow = await headWidths(app);
      for (const [, column] of GRIPS) expect(narrow[column]).toBe(dragged[column]);
      await expectNoOverflow(app);
    });
  });
}

for (const size of SIZES) {
  test(`devices screen does not overflow at ${size.width}x${size.height}`, async ({ app }) => {
    await app.setViewportSize(size);
    await demoSettled(app);
    await expectNoOverflow(app);
  });
}
