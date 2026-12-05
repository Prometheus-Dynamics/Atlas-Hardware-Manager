// The board API over Orion (the simulated helios-api, atlas-sim-node `helios`: the board's `helios-*`
// resource): the Logs page reads the board's journal, by unit, and follows it; Restart Software asks the
// board, and the board's journal says so. A board without that resource shows neither.
import type { Page } from "@playwright/test";
import { type Bridge, DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

const BOARD = DEMO.running;

async function openBoard(page: Page, bridge: Bridge, helios: boolean) {
  await demoSettled(page);
  if (helios) await bridge.call("sim.node", { helios: true });
  await page.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  await expect(page.locator("header.top h1")).toHaveText(BOARD.name);
}

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test(`Logs reads the board's journal by unit and follows it, and Restart Software asks the board (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      await openBoard(app, bridge, true);
      const restart = app.locator("[data-software-restart]");
      await expect(restart).toBeVisible(SETTLE);
      await app.locator('[data-ws="logs"]').click();
      const logs = app.locator('[data-panel="board-logs"]');
      await expect(logs).toContainText("helios-api: serving on :5800", SETTLE);
      await expect(logs).toContainText("Booting Linux on physical CPU 0x0");
      await expect(logs).not.toContainText("does not yet stream");

      // One unit: the board gives only its lines.
      const units = logs.getByRole("radiogroup", { name: "Service unit filter" });
      await units.getByRole("button", { name: "helios-api.service", exact: true }).click();
      await expect(logs).toContainText("helios-api: calibration: no session", SETTLE);
      await expect(logs).not.toContainText("Booting Linux");
      await expect(logs.locator(".log-ln").filter({ hasText: "no session" }).locator(".log-lvl")).toHaveText("err");

      // Following: a line the board writes later comes without a refresh.
      await expect(logs).toContainText(/helios-api: heartbeat \d+/, SETTLE);

      await restart.click();
      await expect(app.locator('[data-software-restart-said="ok"]')).toHaveText("Software restarting", SETTLE);
      await expect(logs).toContainText("helios-api: restart asked", SETTLE);
    });

    test(`a board without the board API over Orion shows no Restart Software and keeps the older logs (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      await openBoard(app, bridge, false);
      await app.locator('[data-ws="logs"]').click();
      await expect(app.locator('[data-panel="board-logs"]')).toBeVisible(SETTLE);
      await expect(app.locator("[data-journal-refresh]")).toHaveCount(0);
      await expect(app.locator("[data-software-restart]")).toHaveCount(0);
    });
  });
}

// The pipeline calls reach the board over Orion, as actions of its `helios-*` resource: the simulated helios-api
// answers with no daedalusd. A board without that resource refuses them in Orion's words; nothing goes over HTTP.
test("board.pipeline.* goes to the board's helios-api over Orion", async ({ app, bridge }) => {
  await demoSettled(app);
  const id = BOARD.id;
  await expect(bridge.call("board.pipeline.list", { id })).rejects.toThrow(
    "board.pipeline.list is not on this board: no helios-api answers it over Orion",
  );
  await bridge.call("sim.node", { helios: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.list");
  const list = (await bridge.call("board.pipeline.list", { id })) as { available: boolean; reason: string };
  expect(list).toMatchObject({ available: false, reason: "daedalusd is not running on the simulated board" });
  const catalog = (await bridge.call("board.pipeline.catalog", { id })) as { nodes: unknown[] };
  expect(catalog.nodes).toEqual([]);
});
