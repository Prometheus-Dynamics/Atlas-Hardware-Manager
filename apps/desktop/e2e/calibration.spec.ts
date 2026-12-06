// The Calibration tab on a board whose helios-api offers the calibration session (the simulated helios-api, atlas-sim-node
// `helios`: no target is ever in view of its camera). The tab starts a session for the target it is given, shows what the
// board's newest frame says, and Capture, Reset and Stop are the board's calls; a refusal is shown as the board words it.
// The page it replaced made up six views, their errors and lens values, and called nothing on the board.
//
// With a target in view (`calibration_target`), the simulated board finds a 9 x 6 chessboard moving through its camera's
// view: its corners are drawn on the preview frame they were found on (paired by the frame's capture time), views are
// kept, dropped, solved from 12 and saved, and the solve's results, uncertainty, per-view errors and distortion show
// on the verify step. Every number there is the simulated board's.
import { DEMO, SETTLE, demoSettled, expect, expectNoOverflow, test } from "./bridge";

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

    test(`with a target in view: corners on their own frame, views kept and dropped, a solve, its verify (${colorScheme})`, async ({ app, bridge }) => {
      await demoSettled(app);
      await bridge.call("sim.node", { helios: true, styx: true, calibration_target: true });
      await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
      await app.locator('[data-ws="calibration"]').click();
      const tab = app.locator('[data-workspace="calibration"]');
      await expect(tab.locator('[data-calibration="idle"]')).toBeVisible(SETTLE);

      // The camera's modes from Styx, none calibrated yet; the warning is on the page, beside the switch.
      const mode = tab.locator('[data-cal-mode="1280x800"]');
      await expect(mode).toBeVisible(SETTLE);
      await expect(mode).toContainText("in use");
      await expect(mode.locator("[data-cal-saved]")).toHaveText("not calibrated", SETTLE);
      await expect(tab.locator("[data-cal-resolution]")).toContainText("changes the camera for every pipeline");
      await expect(tab.locator("[data-cal-switch]")).toBeDisabled();
      // The target to print, drawn from the form.
      await expect(tab.locator("[data-cal-print] svg")).toBeVisible();
      await expect(tab.locator("[data-cal-print] svg")).toContainText("Chessboard 9×6 inner corners · square 25 mm");

      await tab.locator("[data-cal-start]").click();
      await expect(tab.locator('[data-calibration="running"]')).toBeVisible(SETTLE);
      await expect(tab.locator('[data-cal-step="capture"]')).toHaveAttribute("aria-selected", "true");

      // The corners, on the frame they were found on: 9 x 6 of them.
      await expect(tab.locator("[data-cal-overlay-state]")).toHaveText(/Corners drawn on the frame they were found on|No target found/, SETTLE);
      await expect(tab.locator("[data-cal-overlay] circle")).toHaveCount(54, SETTLE);
      await expectNoOverflow(app);
      // The preview's rate is the camera's (15 fps in the simulation), not how often the frame is read: a read that
      // gives the same frame again (same capture time) is no new frame. It read 40 to 50 fps when repeats counted.
      const rate = async () => Number((await tab.locator("[data-cal-preview-fps]").textContent())?.match(/(\d+)/)?.[1] ?? 0);
      await expect.poll(rate, SETTLE).toBeGreaterThan(5);
      expect(await rate()).toBeLessThanOrEqual(20);

      // Capture until 12 views are kept (a repeated pose is refused, in the board's words).
      const views = tab.locator("[data-cal-views]");
      const capture = tab.locator("[data-cal-capture]");
      // The kept list follows each capture's answer (the views count follows the next frame), so it says when to stop.
      const fill = async (want: number) => {
        for (let i = 0; i < 200 && (await tab.locator("[data-cal-view]").count()) < want; i++) {
          await capture.click();
          await expect(capture).toBeEnabled(SETTLE);
          await app.waitForTimeout(100);
        }
        await expect(views).toHaveText(new RegExp(`^${want} views kept`), SETTLE);
      };
      await fill(12);
      await expect(tab.locator("[data-cal-view]")).toHaveCount(12);
      await expect(tab.locator("[data-cal-kept-count]")).toHaveText("12");
      // Every kept view is in sight, none cut off by the list's height.
      for (const view of await tab.locator("[data-cal-view]").all()) await expect(view).toBeInViewport({ ratio: 1 });
      await expect(tab.locator("[data-cal-cells]")).toContainText("of 64 cells hold kept corners");

      // Drop the first view: the board drops it, the list loses it; one more capture brings 12 back.
      await tab.locator('[data-cal-drop="0"]').click();
      await expect(tab.locator("[data-cal-note]")).toHaveText("View 0 dropped.", SETTLE);
      await expect(tab.locator('[data-cal-view="0"]')).toHaveCount(0);
      await expect(views).toHaveText(/^11 views kept/, SETTLE);
      await fill(12);

      await tab.locator("[data-cal-solve]").click();
      await expect(tab.locator("[data-cal-note]")).toHaveText("Solved: 0.183 px over 12 views.", SETTLE);
      await expect(tab.locator("[data-cal-report]")).toContainText("held out 0.204 px");
      // Each kept view now carries its error from the solve.
      await expect(tab.locator('[data-cal-view="1"]')).toContainText(" px");
      await tab.locator("[data-cal-save]").click();
      await expect(tab.locator("[data-cal-note]")).toHaveText("Saved on the board: /data/calibrations/lemnos_cam0-sim.isp1/160x120.json.", SETTLE);

      await tab.locator('[data-cal-step="verify"]').click();
      await expect(tab.locator("[data-cal-results]")).toContainText("141.20, 140.90 px");
      await expect(tab.locator("[data-cal-results]")).toContainText("k1");
      await expect(tab.locator("[data-cal-results]")).toContainText("-0.21400");
      await expect(tab.locator("[data-cal-uncertainty]")).toContainText("0.40 %");
      await expect(tab.locator("[data-cal-uncertainty]")).toContainText("0.56, 0.55 px");
      await expect(tab.locator("[data-cal-bars] .cal-bar")).toHaveCount(12);
      await expect(tab.locator("[data-cal-heatmap] canvas")).toBeVisible();
      await expect(tab.locator("[data-cal-warp] canvas")).toBeVisible();
      // Every card of the step fits the window: nothing scrolls.
      await expectNoOverflow(app);
      await expect(tab.locator("[data-cal-radial-curve]")).toHaveAttribute("d", /^M34\.0,60\.0 L/);
      // The saved calibration is offered too, read back from the board.
      await expect(tab.locator("[data-cal-source] option")).toHaveText(["Last solve (160×120)", "Saved on the board at 160×120"]);
      await tab.getByLabel("Calibration to verify").selectOption("160x120");
      await expect(tab.locator("[data-cal-errors]")).toContainText("keeps no per-view errors");
      await expect(tab.locator("[data-cal-results]")).toContainText("141.20, 140.90 px");

      // Export: the file each format writes.
      const exp = tab.locator("[data-cal-export]");
      await expect(exp).toContainText("lemnos_cam0-160x120.eidos.json");
      await tab.getByLabel("Export format").selectOption("opencv");
      await expect(exp).toContainText("160x120.opencv.json");
      await tab.getByLabel("Export format").selectOption("photonvision");
      await expect(exp).toContainText("160x120.photonvision.json");

      await tab.locator('[data-cal-step="capture"]').click();
      await tab.locator("[data-cal-stop]").click();
      await expect(tab.locator('[data-calibration="idle"]')).toBeVisible(SETTLE);
      // With the session stopped, the last solve stays (until a session starts) and the saved one is read back.
      await tab.locator('[data-cal-step="verify"]').click();
      await expect(tab.locator("[data-cal-source] option")).toHaveText(["Last solve (160×120)", "Saved on the board at 160×120"]);
      await expect(tab.locator("[data-cal-results]")).toContainText("141.20, 140.90 px");
    });
  });
}
