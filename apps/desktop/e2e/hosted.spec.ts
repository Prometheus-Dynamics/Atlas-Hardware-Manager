// A microcontroller the app's local server serves on a USB serial port is a device of its own (atlas-board
// `hosted`, the simulated board of atlas-sim-node `mcu`): its page has the Overview and its journal, Locate asks
// the board, and the fault it printed as its last session ended is there to open, dimmer once the board is back.
import { SETTLE, demoSettled, expect, test } from "./bridge";
import { MCU_FAULT, MCU_NAME } from "./hosted";

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test(`a served microcontroller's page: Overview and Logs, Locate, and its last fault to open (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      await demoSettled(app);
      await bridge.call("sim.mcu", { plug: "bench-c5" });
      const entry = app.locator("aside.side").getByText(MCU_NAME, { exact: true });
      await expect(entry).toBeVisible(SETTLE);
      await entry.click();
      await expect(app.locator("header.top h1")).toHaveText(MCU_NAME);

      // Only what the board has: no OS, slots, files, shell, reboot or update.
      await expect(app.locator("[data-workspace-bar] [data-ws]")).toHaveText(["Overview", "Logs"], SETTLE);
      await expect(app.getByRole("button", { name: "Reboot" })).toHaveCount(0);
      await expect(app.locator("[data-open-update]")).toHaveCount(0);
      await expect(app.locator("[data-hosted-chip]")).toHaveText("esp32-sim");
      await expect(app.locator("[data-hosted-modules]")).toHaveText("core board");
      await expect(app.locator("[data-hosted-port]")).toBeVisible();
      await expect(app.locator("[data-last-fault]")).toHaveCount(0);

      // Locate asks the board.
      const located = async () => ((await bridge.call("sim.mcu", {})) as { located: number }[])[0]?.located ?? 0;
      await app.getByRole("button", { name: "Locate", exact: true }).click();
      await expect(app.locator("[data-locate-active]")).toBeVisible();
      await expect.poll(located, SETTLE).toBeGreaterThan(0);

      // A panic: the board starts again, so the fault is the previous one, closed until clicked; its text as text.
      await bridge.call("sim.mcu", { panic: MCU_FAULT });
      const fault = app.locator("[data-last-fault]");
      await expect(fault).toHaveAttribute("data-last-fault", "previous", SETTLE);
      await expect(fault).toContainText("Previous fault");
      await expect(app.locator("[data-fault-text]")).toHaveCount(0);
      await fault.click();
      // Contains, not equals: Orion 6f008639 keeps the restarted board's first hello in the fault too (its first frame
      // has no leading delimiter, so it shares a packet with what was printed before it), reported to Orion.
      await expect(app.locator("[data-fault-text]")).toContainText(MCU_FAULT.trimEnd());
      await fault.click();
      await expect(app.locator("[data-fault-text]")).toHaveCount(0);

      // Logs reads the board's journal.
      await app.locator('[data-ws="logs"]').click();
      const logs = app.locator('[data-panel="board-logs"]');
      await expect(logs).toContainText(`${MCU_NAME} on esp32-sim`, SETTLE);
      await expect(logs).toContainText("panic: panicked at src/main.rs:7:1:");
    });
  });
}
