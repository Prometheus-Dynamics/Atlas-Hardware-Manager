// F6 Controller (SystemCore) management E2E: gated overlays before Orion install, one-click
// Install Orion unlocking live resources & products, product .ipk install/remove, flashing
// boards behind controller, inline-confirmed Orion removal, and zero overflow across all 3 sizes.
import { DEMO, SETTLE, SIZES, demoSettled, expect, expectNoOverflow, test } from "./bridge";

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

// A controller whose hardware cannot be read says why where the hardware would be, on the overview and the Hardware
// tab, instead of a spinner or a blank list (Lemnos read the SystemCore healthy while Atlas showed nothing,
// 2026-12-05). Once the read gets through, the readings show.
const REASON = "orion+tcp://10.99.99.2:9200 was not read: no session: the node does not answer";
for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });
    test(`a hardware read that fails says why on the controller page (${colorScheme})`, async ({ app, bridge }) => {
      await bridge.call("sim.controller_hardware_problem", { id: DEMO.controller.id, reason: REASON });
      await demoSettled(app);
      await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
      await app.locator("[data-controller-install]").click();
      await expect(app.locator('[data-orion-state="installed"]')).toBeVisible();
      const vitals = app.locator('[data-panel="controller-hardware"]');
      await expect(vitals.locator("[data-hardware-error]")).toHaveText(REASON);
      await expect(vitals.locator(".chip.warn")).toHaveText("Hardware not read");
      await vitals.getByRole("button", { name: "Hardware" }).click();
      await expect(app.locator('[data-panel="controller-hardware-tab"]')).toContainText(`Hardware not read: ${REASON}`);

      await bridge.call("sim.controller_hardware_problem", { id: DEMO.controller.id, reason: null });
      await expect(app.locator('[data-panel="controller-hardware-tab"]')).not.toContainText("Hardware not read", SETTLE);
    });
  });
}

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
