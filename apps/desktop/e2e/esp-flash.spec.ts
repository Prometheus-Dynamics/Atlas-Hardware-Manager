// An Espressif chip on a USB serial port is a row of the Flash page (src-tauri `esp`): a served HeliOS device by
// its name, opened by its page's Update, and a plain port by its path. Its firmware is chosen in the file dialog
// and written by espflash as a job; the local server lets the port go for it and serves the board again after.
import { SETTLE, demoSettled, expect, test } from "./bridge";
import { MCU_NAME } from "./hosted";

type Port = { path: string; state: string; device?: string };

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test(`a served chip's Update flashes it on the Flash page, and a plain port is a row of its own (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      await demoSettled(app);
      const plugged = (await bridge.call("sim.mcu", { plug: "bench-c5", plain: "ESP-ROM:esp32c5\r\n" })) as {
        path: string;
      }[];
      const plainPath = plugged[1]!.path;
      const entry = app.locator("aside.side").getByText(MCU_NAME, { exact: true });
      await expect(entry).toBeVisible(SETTLE);
      // A customer reads no chip vendor's name in the device list (a served chip carries its own product's
      // name; an unserved one is a "Microcontroller", docs-and-fusion's badge test).
      await app.locator("aside.side").getByText("All devices").click();
      const badges = app.locator("[data-product-badge]");
      await expect(badges.filter({ hasText: "esp32-sim" })).toHaveCount(1, SETTLE);
      await expect(badges.filter({ hasText: /ESP32|Espressif/ })).toHaveCount(0);
      await entry.click();

      // The device's Update opens the Flash page with its row chosen, named as the device.
      await app.locator("[data-open-update]").click();
      await expect(app.locator("header.top h1")).toHaveText("Flash & Update");
      const target = app.locator("[data-esp-target]");
      await expect(target).toContainText(`${MCU_NAME} · USB serial`, SETTLE);
      await expect(target).not.toContainText(/espflash|Espressif/i);
      await expect(app.getByLabel("Target device").locator('optgroup[label="USB serial (microcontroller)"]')).toHaveCount(1);
      await expect(app.locator('[data-panel="source"] h2')).toHaveText("Firmware");
      // Served on that port, it is listed once: by its port's row.
      await expect(app.getByLabel("Target device").locator("option", { hasText: MCU_NAME })).toHaveCount(1);

      await bridge.call("sim.pick_firmware", { name: "dropped-esp32c5.bin" });
      await bridge.call("sim.drop_files", {});
      await expect(app.locator("[data-esp-firmware]")).toContainText("dropped-esp32c5.bin");
      await expect(app.locator("[data-esp-op]")).toHaveCount(0);

      // The firmware chosen in the file dialog, then Flash: the job runs and is done.
      await bridge.call("sim.pick_firmware", { name: "bench-c5-esp32c5.bin" });
      await app.locator("[data-esp-pick]").click();
      await expect(app.locator("[data-esp-firmware]")).toContainText("bench-c5-esp32c5.bin · ");
      await expect(app.locator("[data-esp-firmware]")).toContainText("raw .bin · esp32c5");
      await app.locator("[data-esp-flash]").click();
      await expect(app.locator('[data-esp-op="done"]')).toBeVisible(SETTLE);
      await expect(app.locator("[data-esp-flashed]")).toHaveText("Flashed bench-c5-esp32c5.bin");
      await expect(app.locator('[data-stage="transfer"]')).toHaveAttribute("data-stage-state", "done");

      // The port was given back: the board is served again.
      const served = async () =>
        ((await bridge.call("device_ports.list", {})) as { ports: Port[] }).ports.find((p) => p.device)?.state;
      await expect.poll(served, SETTLE).toBe("serving");
      await expect(app.locator('[data-stage="reconnect"]')).toHaveAttribute("data-stage-state", "done", SETTLE);

      // The plain port: its own row, by its path; Read chip asks its ROM loader.
      await app.getByLabel("Target device").selectOption({ label: `simulated USB serial (${plainPath} · SIM-MCU-1)` });
      await expect(target).toContainText(`simulated USB serial · ${plainPath}`);
      await expect(app.locator("[data-esp-op]")).toHaveCount(0);
      await app.locator("[data-esp-probe]").click();
      await expect(app.locator('[data-esp-op="done"]')).toBeVisible(SETTLE);
      await expect(app.locator("[data-esp-board]")).toContainText("esp32c5 (v0.1)");
    });
  });
}
