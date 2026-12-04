// F6 Controller (SystemCore) management E2E: live install Orion + gateway, live NodeFacts &
// resources, product .ipk install/remove + security gating, flashing boards behind controller,
// inline-confirmed Orion removal, and zero overflow across all 3 sizes.
import { DEMO, SIZES, demoSettled, expect, expectNoOverflow, test } from "./bridge";

test("F6 controller screen installs Orion, unlocks live resources & products, flashes board behind, and removes Orion cleanly", async ({ app, bridge }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
  await expect(app.locator("header.top h1")).toHaveText("SystemCore");
  await expect(app.locator('[data-orion-state="missing"]')).toHaveText("Orion not installed");

  // Open controller's own web UI.
  await app.getByRole("button", { name: "Open Web UI" }).click();
  await expect.poll(() => bridge.call("sim.opened")).toEqual(["http://10.99.99.2/"]);

  // Install Orion + Gateway package.
  await app.locator("[data-install-orion]").click();
  await expect(app.locator('[data-orion-state="installed"]')).toContainText("Orion 2026.1.0");
  await expect(app.locator('[data-panel="live"]')).toContainText("atlas.gateway");
  await expect(app.locator('[data-behind="1-1"]')).toBeVisible();

  // Install and remove a signed product .ipk package.
  await app.locator('[data-product-install="controller-vision-bridge"]').click();
  await expect(app.locator('[data-product-remove="controller-vision-bridge"]')).toBeVisible();
  await app.locator('[data-product-remove="controller-vision-bridge"]').click();
  await expect(app.locator('[data-product-install="controller-vision-bridge"]')).toBeVisible();

  // Flash board behind the controller.
  await app.locator('[data-flash-behind="1-1"]').click();
  await expect(app.locator("[data-controller-said]")).toContainText("Flashed board on controller USB port 1-1");

  // Remove Orion with inline confirmation (no layout shift).
  const installPanel = app.locator('[data-panel="install"]');
  const before = await installPanel.boundingBox();
  await app.locator("[data-remove-orion]").click();
  await expect(app.locator("[data-confirm-remove]")).toBeVisible();
  expect((await installPanel.boundingBox())?.height).toBeCloseTo(before!.height, 0);
  await app.locator("[data-confirm-remove]").click();
  await expect(app.locator('[data-orion-state="missing"]')).toHaveText("Orion not installed");
});

test("unknown controller id shows clean empty state", async ({ app }) => {
  await demoSettled(app);
  await app.evaluate(() => (location.hash = "#/systemcore/systemcore%3A1"));
  await expect(app.locator(".empty-box")).toHaveText("Atlas knows no controller under this name.");
});

for (const size of SIZES) {
  test(`controller screen does not overflow at ${size.width}x${size.height}`, async ({ app }) => {
    await app.setViewportSize(size);
    await demoSettled(app);
    await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
    await expect(app.locator('[data-panel="install"]')).toBeVisible();
    await expectNoOverflow(app);
  });
}
