// The Hardware tab's interfaces and ports, one card each (the coordinator's C4, 2026-12-05): a network interface
// (`system.netdev/1`, the simulated node's opt-in `net-eth0`, as a SystemCore's `lemnos.net-eth0`) shows its link,
// its receive and send rates counted from its byte counters, its totals, errors and drops; a USB port (`power-switch/1`,
// the opt-in `usb-a-power`, as a Raze's `lemnos.usb-a-power`) shows its power and switches it. Lemnos's netdev contract
// only reads, so an interface has no control; a port says it has no data counters. Before, both were one flat table of
// raw readings under a closed "Network & USB" fold, the byte counters were drawn as rising charts among the system
// charts, and the port switches sat in a "USB Port Power" card with the camera's power switch among them.
import type { Page } from "@playwright/test";
import { type Bridge, DEMO, SETTLE, acted, demoSettled, expect, test } from "./bridge";

const BOARD = DEMO.running;

async function openHardware(page: Page, bridge: Bridge) {
  await demoSettled(page);
  await bridge.call("sim.node", { enable_device: "net-eth0" });
  await bridge.call("sim.node", { enable_device: "usb-a-power" });
  await acted(bridge, "board.open", BOARD.id, () =>
    page.locator("aside.side").getByText(BOARD.name, { exact: true }).click(),
  );
  await page.locator('[data-ws="system"]').click();
  await page.locator('[data-ws="hardware"]').click();
  await expect(page.locator('[data-hw-group="net-usb"]')).toBeVisible(SETTLE);
}

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test(`an interface and a USB port are one card each; the port's power is switched by a click (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      await openHardware(app, bridge);
      const group = app.locator('[data-hw-group="net-usb"]');
      await expect(group).toHaveAttribute("open", "");

      // eth0: up, its rates counted from its counters (2 500 and 800 bytes every 20 ms tick in the simulation).
      const eth = group.locator('[data-port="eth0"]');
      await expect(eth.locator("[data-port-link]")).toHaveText("up", SETTLE);
      await expect(eth.locator("[data-port-rx]")).toHaveText(/^\d+(\.\d)? (KiB|MiB)\/s$/, SETTLE);
      await expect(eth.locator("[data-port-tx]")).toHaveText(/^\d+(\.\d)? (KiB|MiB)\/s$/, SETTLE);
      await expect(eth.locator("[data-port-errors]")).toHaveText("0 in · 0 out");
      await expect(eth).toContainText("1000 Mb/s · MTU 1500");
      await expect(eth).toContainText(/Received\s*\d+(\.\d+)? (MiB|GiB) · \d/);
      await expect(group).toContainText("Network interfaces have no controls here");
      // Its counters are the card's, not rising charts among the system charts.
      await expect(app.locator("[data-chart]", { hasText: /net-eth0/ })).toHaveCount(0);

      // The USB-A port: on, then off and on again by clicks; the board's reading follows each one.
      const port = group.locator('[data-port="USB-A port"]');
      await expect(port.locator("[data-port-power]")).toHaveText("power on", SETTLE);
      await expect(port).toContainText("No data counters");
      const sw = port.getByRole("switch", { name: "USB-A port power" });
      await sw.click();
      await expect(port.locator("[data-port-power]")).toHaveText("power off", SETTLE);
      await expect(sw).toHaveAttribute("aria-checked", "false");
      await sw.click();
      await expect(port.locator("[data-port-power]")).toHaveText("power on", SETTLE);
      // One card per port: the switch is nowhere else on the page.
      await expect(app.getByRole("switch", { name: /USB-A/ })).toHaveCount(1);
    });
  });
}
