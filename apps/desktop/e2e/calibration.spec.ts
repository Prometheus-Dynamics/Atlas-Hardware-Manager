// The Calibration tab on a board whose helios-api offers the calibration session (the simulated helios-api, atlas-sim-node
// `helios`: no target is ever in view of its camera). The tab starts a session for the target it is given, shows what the
// board's newest frame says, and Capture, Reset and Stop are the board's calls; a refusal is shown as the board words it.
// The page it replaced made up six views, their errors and lens values, and called nothing on the board.
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

const BOARD = DEMO.running;

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test(`a calibration session runs on the board up to "no target in view", and stops (${colorScheme})`, async ({ app, bridge }) => {
      await demoSettled(app);
      await bridge.call("sim.node", { helios: true });
      await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
      await app.locator('[data-ws="calibration"]').click();
      const tab = app.locator('[data-workspace="calibration"]');
      await expect(tab.locator('[data-calibration="idle"]')).toBeVisible(SETTLE);
      await expect(tab).not.toContainText(/reprojection|px error|fx|Export/i);

      // A ChArUco target, its sizes in millimetres.
      await tab.getByLabel("Target").selectOption("charuco");
      await tab.getByLabel("Squares across").fill("8");
      await tab.getByLabel("Marker (mm)").fill("15");
      await tab.getByLabel("Dictionary").selectOption("aruco_4x4_50");
      await tab.locator("[data-cal-start]").click();

      await expect(tab.locator('[data-calibration="running"]')).toBeVisible(SETTLE);
      await expect(tab.locator("[data-cal-session]")).toHaveText("cal-1 · 160×120");
      await expect(tab.locator("[data-cal-note]")).toContainText("Session cal-1 started on", SETTLE);
      await expect(tab.locator("[data-cal-state]")).toHaveText("No target in view", SETTLE);
      await expect(tab.locator("[data-cal-views]")).toHaveText("0 views kept · a solve needs 12");
      await expect(tab.locator("[data-cal-solve]")).toBeDisabled();
      await expect(tab.locator("[data-cal-save]")).toBeDisabled();

      // Capture with no target: the board's refusal, in its words.
      await tab.locator("[data-cal-capture]").click();
      await expect(tab.locator("[data-cal-note]")).toContainText("no calibration target in view", SETTLE);
      await expect(tab.locator("[data-cal-note]")).toHaveClass(/err/);

      await tab.locator("[data-cal-reset]").click();
      await expect(tab.locator("[data-cal-note]")).toHaveText("Every kept view dropped.", SETTLE);

      // Leaving the tab and coming back picks the running session up again.
      await app.locator('[data-ws="overview"]').click();
      await app.locator('[data-ws="calibration"]').click();
      await expect(tab.locator('[data-calibration="running"]')).toBeVisible(SETTLE);
      await expect(tab.locator("[data-cal-session]")).toContainText("cal-1");
      await expect(tab.locator("[data-cal-state]")).toHaveText("No target in view", SETTLE);

      await tab.locator("[data-cal-stop]").click();
      await expect(tab.locator('[data-calibration="idle"]')).toBeVisible(SETTLE);
      await expect(tab.locator("[data-cal-note]")).toHaveText("Session cal-1 stopped.");
    });
  });
}
