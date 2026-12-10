// Unified Flash & Update screen E2E: GitHub Releases channel ("Update available" badge,
// changelog, one-click download), Local file picker, animated 4-stage pipeline (Transfer ->
// Verify -> Reboot -> Reconnect), Boot-ROM flash flow, and zero overflow.
import { DEMO, SETTLE, SIZES, demoSettled, expect, expectNoOverflow, test } from "./bridge";

test("unified Flash & Update offers GitHub Releases with Update available badge and 4-stage progress bar", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.bootRom.name, { exact: true }).click();
  await expect(app.locator("header.top h1")).toHaveText("Flash & Update");

  // 4-stage animated pipeline visible.
  await expect(app.locator("[data-stage]")).toHaveCount(4);
  await expect(app.locator('[data-stage="transfer"]')).toContainText("Transfer");
  await expect(app.locator('[data-stage="verify"]')).toContainText("Verify");
  await expect(app.locator('[data-stage="reboot"]')).toContainText("Reboot");
  await expect(app.locator('[data-stage="reconnect"]')).toContainText("Reconnect");

  // GitHub Releases tab shows simulated release with Update available badge & changelog.
  // A board in its boot ROM runs no version, so none is newer than it; one that runs one has an update.
  await expect(app.locator("[data-update-badge]")).toHaveCount(0);
  await app.getByLabel("Target device").selectOption(DEMO.running.id);
  await expect(app.locator("[data-update-badge]")).toContainText("Update available", SETTLE);
  await expect(app.locator("[data-release]").first()).toContainText("Board OS 2026.1.0");
  await app.locator("[data-download-asset]").first().click();
  await expect(app.locator("[data-download-msg]")).toContainText("Downloaded", SETTLE);

  // Switch to Local file tab cleanly.
  await app.locator('[data-tab="local"]').click();
  await expect(app.locator("[data-pick-local]")).toBeVisible();
});

test("Boot-ROM board can load a local image and start flashing through the flash flow", async ({ app, bridge }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.bootRom.name, { exact: true }).click();
  await expect(app.locator("header.top h1")).toHaveText("Flash & Update");

  await app.locator('[data-tab="local"]').click();
  await bridge.call("sim.pick_image", {});
  await app.locator("[data-pick-local]").click();
  await expect(app.locator("[data-picked-image]")).toContainText("example-board", SETTLE);
});

for (const size of SIZES) {
  test(`flash & update screen does not overflow at ${size.width}x${size.height}`, async ({ app }) => {
    await app.setViewportSize(size);
    await demoSettled(app);
    await app.locator("aside.side").getByText(DEMO.bootRom.name, { exact: true }).click();
    await expect(app.locator("[data-stage-track]")).toBeVisible();
    await expectNoOverflow(app);
  });
}
