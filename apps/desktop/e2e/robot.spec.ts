// F6 Controller (SystemCore) management E2E: gated overlays before Orion install, one-click
// Install Orion unlocking live resources & products, product .ipk install/remove, flashing
// boards behind controller, inline-confirmed Orion removal, and zero overflow across all 3 sizes.
import { DEMO, SIZES, demoSettled, expect, expectNoOverflow, test } from "./bridge";

test("F6 controller screen shows clean Orion setup, installs Orion one-click, manages products & gateway boards, and removes Orion cleanly", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
  await expect(app.locator("header.top h1")).toHaveText(DEMO.controller.name);
  await expect(app.locator('[data-orion-state="absent"]')).toBeVisible();
  await expect(app.locator('[data-panel="controller-setup"]')).toBeVisible();
  await expect(app.locator('[data-panel="controller-products"]')).toHaveCount(0);

  // One-click Install Orion (zero file picker!) unlocks live resources, products, and gateway boards.
  await app.locator("[data-controller-install]").click();
  await expect(app.locator('[data-orion-state="installed"]')).toBeVisible();
  await expect(app.locator('[data-panel="controller-setup"]')).toHaveCount(0);
  await expect(app.locator('[data-panel="controller-products"]')).toContainText("gateway");
  await expect(app.locator('[data-behind-board="1-1"]')).toBeVisible();

  // Install and remove a product .ipk package.
  const prod = app.locator('[data-product="controller-vision-bridge"]');
  await prod.getByRole("button", { name: "Install" }).click();
  await expect(prod.getByRole("button", { name: "Remove" })).toBeVisible();
  await prod.getByRole("button", { name: "Remove" }).click();
  await expect(prod.getByRole("button", { name: "Install" })).toBeVisible();

  // Flash board behind the controller.
  await app.locator('[data-flash-behind="1-1"]').click();
  await expect(app.locator("[data-controller-notice]")).toContainText("port 1-1");

  // Remove Orion with inline confirmation (no layout shift).
  await app.locator("[data-controller-remove]").click();
  await expect(app.locator("[data-controller-remove-confirm]")).toBeVisible();
  await app.locator("[data-controller-remove-confirm]").click();
  await expect(app.locator('[data-orion-state="absent"]')).toBeVisible();
  await expect(app.locator('[data-panel="controller-setup"]')).toBeVisible();
});

test("unknown controller id shows clean empty state", async ({ app }) => {
  await demoSettled(app);
  await app.evaluate(() => (location.hash = "#/systemcore/systemcore%3A1"));
  await expect(app.locator(".empty-box")).toHaveText("Atlas has no record of this controller.");
});

for (const size of SIZES) {
  test(`controller screen does not overflow at ${size.width}x${size.height}`, async ({ app }) => {
    await app.setViewportSize(size);
    await demoSettled(app);
    await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
    await expect(app.locator('[data-panel="controller-summary"]')).toBeVisible();
    await expectNoOverflow(app);
  });
}
