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

// The CAN view counts the buses Lemnos says are CAN (`is_can`), not every interface that carries the `can_*`
// readings: the bench SystemCore showed "0/9 buses active" with its eth0, usb0, usb1 and wlan0 among the buses and
// usb0's traffic as CAN frames (2026-12-05). Lemnos's `can_state` is its own code: 1 error-active, 0 unknown, when the
// carrier says up or down.
test("the CAN view shows the five CAN buses by Lemnos's is_can, each bus's state in words", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
  await app.locator("[data-controller-install]").click();
  await expect(app.locator('[data-orion-state="installed"]')).toBeVisible();
  await expect(app.locator("[data-controller-vitals]")).toContainText("5/5 CAN", SETTLE);

  await app.locator('[data-sc-tab="can"]').click();
  const can = app.locator('[data-panel="controller-can"]');
  await expect(can.locator("[data-can-bus]")).toHaveCount(5, SETTLE);
  await expect(can.locator('[data-can-bus="net_usb0"], [data-can-bus="net_eth0"]')).toHaveCount(0);
  await expect(can.locator('[data-can-bus="can_s0"] .can-card-head')).toContainText("error-active");
  await expect(can.locator('[data-can-bus="can_s1"] .can-card-head')).toContainText("up");
  await expect(can.locator("[data-can-vitals]")).toContainText(/5\s*\/\s*5/);
});

// The controller's Overview shows its IMU (the coordinator's C5, 2026-12-05): the SystemCore's Lemnos reads
// `lemnos.imu` (accelerometer/1, gyroscope/1), and the viewer the Raze's Overview has turns with it. The simulated
// controller rests tilted about 22° about one axis, as the bench SystemCore does, and sways a few degrees.
for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });
    test(`the controller Overview shows its IMU live, turned by its tilt (${colorScheme})`, async ({ app }) => {
      await demoSettled(app);
      await app.locator("aside.side").getByText(DEMO.controller.name, { exact: true }).click();
      await app.locator("[data-controller-install]").click();
      await expect(app.locator('[data-orion-state="installed"]')).toBeVisible();
      const imu = app.locator('[data-panel="controller-imu"] [data-imu-viewer]');
      await expect(imu).toBeVisible();
      await expect(imu.locator("[data-imu-unavailable]")).toHaveCount(0);
      await expect(imu.locator(".imu-head .chip")).toContainText(/Hz/, SETTLE);
      // Its tilt shows as an angle well away from level on roll or pitch.
      await expect
        .poll(async () => {
          const [roll, pitch] = await imu.locator(".imu-readouts b").allTextContents();
          return Math.max(Math.abs(parseFloat(roll ?? "0")), Math.abs(parseFloat(pitch ?? "0")));
        }, SETTLE)
        .toBeGreaterThan(12);
      await expectNoOverflow(app);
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
