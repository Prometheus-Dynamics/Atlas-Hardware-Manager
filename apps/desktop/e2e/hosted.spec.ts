// A microcontroller the app's local server serves on a USB serial port is a device of its own (atlas-board
// `hosted`, the simulated board of atlas-sim-node `mcu`): its page has the Overview and its journal, Locate asks
// the board, and the fault it printed as its last session ended is there to open, dimmer once the board is back.
// Its vitals are its `board_fast` numbers, its times are its uptime, its events are its own resource's, a restart it
// was asked for is no fault, and its journal is read a bounded page at a time (the coordinator's MCU fixes,
// 2026-12-05): the same page size as every board's, Older going back to its first line, and a page the board cut
// to fit its answer marked. The page offers no brightness slider (the coordinator, 2026-12-05: not needed).
import { SETTLE, demoSettled, expect, expectNoOverflow, test } from "./bridge";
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
      await expect(app.locator("[data-board-heading]")).toHaveText(MCU_NAME);

      // Only what the board's modules expose (`core board` -> Overview, Hardware, Logs; no files, shell or reboot).
      // Update is its row on the Flash page (esp-flash.spec.ts).
      await expect(app.locator("[data-workspace-bar] [data-ws]")).toHaveText(["Overview", "Hardware", "Logs"], SETTLE);
      await expect(app.getByRole("button", { name: "Reboot" })).toHaveCount(0);
      await expect(app.locator("[data-open-update]")).toHaveCount(1);
      await expect(app.locator("[data-hosted-chip]")).toHaveText("esp32-sim");
      await expect(app.locator("[data-hosted-modules]")).toHaveText("core board");
      await expect(app.locator("[data-hosted-port]")).toBeVisible();
      await expect(app.locator("[data-last-fault]")).toHaveCount(0);

      // Vitals: the numbers of its board_fast, one tile each, units from their names; its uptime beside the chip.
      const readings = app.locator('[data-panel="readings"] [data-reading]');
      await expect(readings).toHaveCount(5, SETTLE);
      expect(await readings.evaluateAll((tiles) => tiles.map((tile) => tile.getAttribute("data-reading")))).toEqual([
        "temp_c",
        "fps",
        "p99_ms",
        "heap_free_kb",
        "avg_ms",
      ]);
      await expect(app.locator('[data-reading="temp_c"]')).toContainText("°C");
      await expect(app.locator('[data-reading="p99_ms"]')).toContainText("ms");
      await expect(app.locator('[data-reading="fps"]')).toContainText("fps");
      await expect(app.locator("[data-hosted-uptime]")).toHaveText(/^\+\d+:\d\d:\d\d$/);

      // Hardware tab opens on hosted MCUs and renders live sensor/telemetry cards with no fake IMU or overflow.
      await app.locator('[data-ws="hardware"]').click();
      await expect(app.locator('[data-panel="hardware"]')).toBeVisible(SETTLE);
      await expect(app.locator('[data-panel="hardware"]')).toContainText(/temp_c|Temp/i, SETTLE);
      await expectNoOverflow(app);
      await app.locator('[data-ws="overview"]').click();

      // Locate asks the board; the event is the board's own resource's, not lemnosd's.
      const sim = async () =>
        ((await bridge.call("sim.mcu", {})) as { located: number; journal_lines: number }[])[0];

      // No brightness slider in the page's header (not needed, the coordinator 2026-12-05).
      await expect(app.locator("[data-brightness]")).toHaveCount(0);
      await expect(app.getByLabel("Board brightness")).toHaveCount(0);

      await app.getByRole("button", { name: "Locate", exact: true }).click();
      await expect(app.locator("[data-locate-active]")).toBeVisible();
      await expect.poll(async () => (await sim())?.located ?? 0, SETTLE).toBeGreaterThan(0);
      const dash = app.locator('[data-panel="overview-dash"]');
      await expect(dash.locator(".unit-tag").first()).toHaveText(/^helios-bench-c5-[0-9a-f]{12}$/, SETTLE);
      await expect(dash.locator(".unit-tag", { hasText: "lemnosd" })).toHaveCount(0);

      // A restart it was asked for: it starts again, and its software reset is no fault.
      await app.locator("[data-software-restart]").click();
      await app.locator('[data-ws="logs"]').click();
      const logs = app.locator('[data-panel="board-logs"]');
      await expect(logs).toContainText("restart asked", SETTLE);
      await expect(logs).toContainText(`boot 2: ${MCU_NAME} on esp32-sim`, SETTLE);
      // Its lines are stamped with its uptime, never a time of day; Logs offers no shell or bundle; every read is
      // a bounded page.
      const times = logs.locator(".log-time");
      expect(await times.allTextContents()).not.toHaveLength(0);
      for (const time of await times.allTextContents()) expect(time).toMatch(/^\+\d+:\d\d:\d\d\.\d{3}$|^\d\d:\d\d:\d\d$/);
      await expect(logs.locator(".log-time", { hasText: /^\+\d+:\d\d:\d\d\.\d{3}$/ }).first()).toBeVisible();
      await expect(logs.getByRole("button", { name: /Export Diagnostics/ })).toHaveCount(0);
      await expect(logs.getByRole("button", { name: "Open Terminal" })).toHaveCount(0);
      expect((await sim())?.journal_lines).toBe(300);

      // A board with less room for its answer sends fewer lines and says so: the page marks where it was cut, and
      // Older reads back to the first line the board has.
      await bridge.call("sim.mcu", { answer_max: 700 });
      await logs.locator("[data-journal-refresh]").click();
      await expect(logs.locator("[data-journal-cut]").first()).toBeVisible(SETTLE);
      const older = logs.locator("[data-journal-older]");
      await expect(older).toBeEnabled(SETTLE);
      for (let i = 0; i < 20 && (await older.getAttribute("data-journal-older")) === "more"; i++) {
        await expect(older).toBeEnabled(SETTLE);
        await older.click();
        await expect(logs.locator("[data-journal-refresh]")).toBeEnabled(SETTLE);
      }
      await expect(older).toHaveAttribute("data-journal-older", "first");
      await expect(older).toBeDisabled();
      await expect(logs).toContainText(`boot 1: ${MCU_NAME} on esp32-sim`);
      await bridge.call("sim.mcu", { answer_max: 0 });
      await app.locator('[data-ws="overview"]').click();
      // Its ROM's software-reset line is kept whole as the port's last words, of no kind: a plain line, not a fault
      // chip, closed until clicked.
      await expect
        .poll(async () => {
          const ports = (await bridge.call("device_ports.list", {})) as {
            ports: { state: string; device?: string; last_fault?: { text: string; kind: string | null } }[];
          };
          const port = ports.ports.find((p) => p.device?.startsWith("helios-bench-c5-"));
          const words = port?.last_fault;
          return port ? `${port.state} kind=${words?.kind} rom=${words?.text.includes("rst:0x3") ?? false}` : "gone";
        }, SETTLE)
        .toBe("serving kind=null rom=true");
      await expect(app.locator("[data-last-fault]")).toHaveCount(0);
      const words = app.locator("[data-last-words]");
      await expect(words).toContainText("Last words", SETTLE);
      await expect(app.locator("[data-fault-text]")).toHaveCount(0);
      await words.click();
      await expect(app.locator("[data-fault-text]")).toContainText("rst:0x3 (RTC_SW_SYS_RST)");
      await words.click();
      await expect(app.locator("[data-fault-text]")).toHaveCount(0);

      // A panic: the board starts again, so the fault is the previous one, closed until clicked; its text as text.
      await bridge.call("sim.mcu", { panic: MCU_FAULT });
      const fault = app.locator("[data-last-fault]");
      await expect(fault).toHaveAttribute("data-last-fault", "previous", SETTLE);
      await expect(fault).toContainText("Previous fault · panic");
      await expect(fault).toHaveAttribute("data-fault-kind", "panic");
      await expect(app.locator("[data-fault-text]")).toHaveCount(0);
      await fault.click();
      // Equals: since Orion 51b190b1 the restarted board's first hello is a frame of its own, not part of the fault.
      await expect(app.locator("[data-fault-text]")).toHaveText(MCU_FAULT.trimEnd());
      await fault.click();
      await expect(app.locator("[data-fault-text]")).toHaveCount(0);

      // The board's own record of the panic (HeliOS `last_panic`, in every `board` sample of the boot after it since
      // 3663b9e1), closed until clicked, its text as the board kept it.
      const panicked = app.locator("[data-last-panic]");
      await expect(panicked).toHaveText("Previous boot panicked", SETTLE);
      await expect(app.locator("[data-panic-text]")).toHaveCount(0);
      await panicked.click();
      await expect(app.locator("[data-panic-text]")).toHaveText(MCU_FAULT.trim());
      await panicked.click();
      await expect(app.locator("[data-panic-text]")).toHaveCount(0);

      // It holds for the whole boot: the page reloaded shows it again. A clean restart drops it.
      await app.reload();
      await expect(entry).toBeVisible(SETTLE);
      await entry.click();
      await expect(panicked).toHaveText("Previous boot panicked", SETTLE);
      await app.locator("[data-software-restart]").click();
      await expect(panicked).toHaveCount(0, SETTLE);

      // Logs reads the board's journal.
      await app.locator('[data-ws="logs"]').click();
      await expect(logs).toContainText(`boot 3: ${MCU_NAME} on esp32-sim`, SETTLE);
      await expect(logs).toContainText("panic: panicked at src/main.rs:7:1:");
      await expect(logs).toContainText("previous boot panicked: panicked at src/main.rs:7:1:");
    });
  });
}
