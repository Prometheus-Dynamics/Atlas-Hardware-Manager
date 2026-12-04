// Unified Devices screen E2E: clean Controllers/Boards/Disks/Offline groups, calm Watching
// indicator (never stuck spinning), Scan now button, Pause/Resume, and zero overflow.
import type { Locator, Page } from "@playwright/test";
import { DEMO, SIZES, demoSettled, expect, expectNoOverflow, test } from "./bridge";

const row = (page: Page, record: { id: string }): Locator => page.locator(`.tr.dev[data-device="${record.id}"]`);

test("every device is grouped cleanly without a Robot section and Watching status replaces stuck spinner", async ({ app }) => {
  await demoSettled(app);
  await expect(app.locator("header.top h1")).toHaveText("Devices");
  await expect(app.locator(".tr.dev")).toHaveCount(6);
  await expect(app.locator(".tr.g")).toHaveText([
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

for (const size of SIZES) {
  test(`devices screen does not overflow at ${size.width}x${size.height}`, async ({ app }) => {
    await app.setViewportSize(size);
    await demoSettled(app);
    await expectNoOverflow(app);
  });
}
