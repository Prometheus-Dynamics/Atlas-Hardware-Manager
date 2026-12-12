// The Calibration tab: the Calibration & Robot Mount Studio page (the page as it was at 5d4cd338^, restored on the user's
// order, its views now on the board's own calls). On the simulated board:
// - Each view opens by pointer clicks, in light and dark, with nothing overflowing, and with no board session every
//   view that would show a calibration waits in place (no example numbers). With CALIB_SHOTS=<dir> each view is
//   saved there as <view>-<scheme>.png.
// - With the simulated helios-api, Styx and a target in view: a session starts, the board's corners are drawn on the
//   preview, 12 views are kept (each with its own frame's picture), one is dropped and one more kept, the solve's
//   numbers show in Distortion & Verify (its uncertainty, each view's error, the poses), a kept view opens there with
//   its own corners, the calibration is saved on the board, exported, and the session stops.
// - The camera's mount is kept on the board and read back; a calibration file is imported onto the board.
import type { Page } from "@playwright/test";
import { DEMO, SETTLE, demoSettled, expect, expectNoOverflow, test } from "./bridge";

const shots = process.env.CALIB_SHOTS;
const BOARD = DEMO.running;

async function shot(app: Page, name: string, scheme: string) {
  if (shots) await app.screenshot({ path: `${shots}/${name}-${scheme}.png` });
}

// Both schemes of the view as it stands (the board's data stays as it is between them).
async function shotBoth(app: Page, name: string) {
  if (!shots) return;
  for (const colorScheme of ["light", "dark"] as const) {
    await app.emulateMedia({ colorScheme });
    await app.waitForTimeout(150);
    await shot(app, name, colorScheme);
  }
  await app.emulateMedia({ colorScheme: "light" });
}

async function open(app: Page) {
  await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  await app.locator('[data-ws="calibration"]').click();
  const tab = app.locator('[data-workspace="calibration"]');
  await expect(tab.locator("[data-calib-flow]")).toBeVisible();
  return tab;
}

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test(`each view opens, and waits in place with no calibration (${colorScheme})`, async ({ app }) => {
      await demoSettled(app);
      const tab = await open(app);
      const flow = tab.locator("[data-calib-flow]");

      await flow.getByRole("tab", { name: /Mount/ }).click();
      await expect(flow.getByRole("tab", { name: /Mount/ })).toHaveAttribute("aria-selected", "true");
      await expectNoOverflow(app);
      await shot(app, "1-mount", colorScheme);

      await flow.getByRole("button", { name: /Board & Resolution/ }).click();
      const print = app.getByRole("dialog", { name: /Print calibration target/i });
      await expect(print).toContainText("Print 100%");
      await shot(app, "2-board-resolution", colorScheme);
      await print.getByRole("button", { name: /Close/i }).click();
      await expect(print).toBeHidden();

      await flow.getByRole("tab", { name: /Capture/ }).click();
      await expect(flow.getByRole("tab", { name: /Capture/ })).toHaveAttribute("aria-selected", "true");
      await expect(tab.locator("[data-calib-kept-empty]")).toBeVisible();
      await expect(tab.locator("[data-calib-views]")).toHaveText("0 views kept · a solve needs 12");
      await expectNoOverflow(app);
      await shot(app, "3-capture", colorScheme);

      await flow.getByRole("tab", { name: /Distortion & Verify/ }).click();
      await expect(tab.locator("[data-calib-source]")).toHaveText("Waiting for a calibration");
      await expect(tab.locator("[data-calib-waiting]")).toHaveCount(5);
      await expect(tab.locator("[data-calib-intrinsics]")).toContainText("Waiting for a calibration");
      await expect(tab).not.toContainText("0.245");
      await expectNoOverflow(app);
      await shot(app, "4-distortion-verify", colorScheme);

      await tab.locator("[data-calib-export]").click();
      const exp = app.getByRole("dialog", { name: /Export calibration JSON/i });
      await expect(exp).toContainText("There is no calibration to export yet");
      await expect(exp.locator("[data-calib-save-as]")).toBeDisabled();
      await shot(app, "5-export", colorScheme);
      await exp.getByRole("button", { name: /Close export modal/i }).click();
      await expect(exp).toBeHidden();
    });
  });
}

test("a session on the board: corners on the preview, 12 kept views, a solve, its verify, save, export, stop", async ({ app, bridge }) => {
  await demoSettled(app);
  await bridge.call("sim.node", { helios: true, styx: true, calibration_target: true });
  const tab = await open(app);
  const flow = tab.locator("[data-calib-flow]");
  await flow.getByRole("tab", { name: /Capture/ }).click();
  // The camera's real modes from Styx (no list of the page's own).
  await expect(tab.locator("[data-calib-mode] option")).not.toHaveCount(0, SETTLE);
  await expect(tab.locator("[data-calib-mode]")).not.toContainText("Asking", SETTLE);

  // A chessboard of the page's 9 x 6 squares, so 8 x 5 = 40 inner corners (the simulated board finds the grid it is given).
  await tab.getByLabel("Target pattern").selectOption("checkerboard");
  await tab.locator("[data-calib-start]").click();
  await expect(tab.locator(".notice-body")).toContainText("Session cal-1 started on", SETTLE);
  await expect(tab.locator("[data-calib-session]")).toHaveText("session cal-1 · 160×120");
  // The board's corners, on the preview frame they were found on.
  await expect(tab.locator("[data-calib-corners] circle").first()).toBeVisible(SETTLE);
  await expect(tab.locator("[data-calib-state]")).not.toHaveText("Waiting for the board's first frame", SETTLE);

  const capture = tab.locator("[data-calib-capture]");
  const fill = async (want: number) => {
    for (let i = 0; i < 200 && (await tab.locator("[data-calib-view]").count()) < want; i++) {
      await capture.click();
      await expect(capture).toBeEnabled(SETTLE);
      await app.waitForTimeout(100);
    }
    await expect(tab.locator("[data-calib-views]")).toHaveText(new RegExp(`^${want} views kept`), SETTLE);
  };
  await fill(12);
  // Each kept view shows the frame it was kept from (`calibration.view`'s image).
  await expect(tab.locator("[data-calib-view] img")).toHaveCount(12, SETTLE);
  await tab.getByRole("button", { name: "Drop view 0" }).click();
  await expect(tab.locator(".notice-body")).toHaveText("View 0 dropped.", SETTLE);
  await expect(tab.locator('[data-calib-view="0"]')).toHaveCount(0);
  await fill(12);
  await expectNoOverflow(app);
  await shotBoth(app, "6-capture-session");

  await tab.locator("[data-calib-solve]").click();
  await expect(tab.locator(".notice-body")).toHaveText("Solved: 0.183 px over 12 views.", SETTLE);
  await expect(flow.getByRole("tab", { name: /Distortion & Verify/ })).toHaveAttribute("aria-selected", "true");
  await expect(tab.locator("[data-calib-source]")).toContainText("Solved");
  await expect(tab.locator("[data-calib-intrinsics]")).toContainText("141.2 / 140.9");
  await expect(tab.locator("[data-calib-intrinsics]")).toContainText("k1 -0.2140");
  await expect(tab.locator("[data-calib-uncertainty]")).toContainText("0.40 %");
  await expect(tab.locator("[data-calib-uncertainty]")).toContainText("0.61, 0.52 px");
  await expect(tab.locator("[data-calib-intrinsics]")).toContainText("0.204 px / 0.171 px");
  await expect(tab.locator("[data-calib-waiting]")).toHaveCount(0, SETTLE);
  await expect(tab.locator(".rb-row")).toHaveCount(12);
  await expectNoOverflow(app);
  await shotBoth(app, "7-verify-solved");

  // A kept view opened from Capture: its own corners against the solve, in Distortion & Verify.
  await flow.getByRole("tab", { name: /Capture/ }).click();
  await tab.locator('[data-calib-inspect="1"]').click();
  await expect(flow.getByRole("tab", { name: /Distortion & Verify/ })).toHaveAttribute("aria-selected", "true");
  await expect(tab.locator('[data-verify-card="vectors"]')).toContainText("Frame #1");
  await expect(tab.locator('[data-verify-card="vectors"] .vec-legend')).toContainText("40 corners", SETTLE);
  await shotBoth(app, "8-verify-view");

  await tab.locator("[data-calib-save]").click();
  await expect(tab.locator(".notice-body")).toContainText("Saved on the board: /data/calibrations/lemnos_cam0-sim.isp1/160x120.json.", SETTLE);
  // Saved, the solve shown is what the board keeps, and its pipeline takes the solve's own uncertainty
  // (`calibration.get`'s `uncertainty_from`), with its views and RMS.
  const from = tab.locator("[data-calib-uncertainty-from]");
  await expect(from).toHaveAttribute("data-calib-uncertainty-from", "solved", SETTLE);
  await expect(from).toHaveText(/^\s*Uncertainty\s*From this solve \(12 views, 0\.18 px\)\s*$/);

  await tab.locator("[data-calib-export]").click();
  const exp = app.getByRole("dialog", { name: /Export calibration JSON/i });
  await expect(exp.locator(".export-filename")).toHaveText(/160x120\.eidos\.json$/);
  await exp.getByLabel("Calibration JSON export format").selectOption("opencv");
  await expect(exp.locator(".export-filename")).toHaveText(/160x120\.opencv\.json$/);
  await exp.getByRole("button", { name: /Close export modal/i }).click();

  await flow.getByRole("tab", { name: /Capture/ }).click();
  await tab.locator("[data-calib-stop]").click();
  await expect(tab.locator(".notice-body")).toHaveText("Session cal-1 stopped.", SETTLE);
  await expect(tab.locator("[data-calib-start]")).toBeVisible();
  await expect(tab.locator("[data-calib-session]")).toHaveText("no session");
});

test("the camera's mount is kept on the board and read back; a calibration file is imported onto it", async ({ app, bridge }) => {
  await demoSettled(app);
  await bridge.call("sim.node", { helios: true, styx: true });
  const tab = await open(app);
  const flow = tab.locator("[data-calib-flow]");
  await flow.getByRole("tab", { name: /Mount/ }).click();
  const chip = tab.locator("[data-calib-mount]");
  await expect(chip).toHaveAttribute("data-calib-mount", "none", SETTLE);
  const field = (label: string) => tab.locator(".mount-form label.nf", { hasText: label }).locator("input");
  // Nothing is filled in for the person, and a mount is kept once all of it is given.
  await expect(field("X (Fwd)")).toHaveValue("");
  await field("X (Fwd)").fill("0.3");
  await field("Y (Left)").fill("0");
  await field("Z (Up)").fill("0.4");
  await field("Roll").fill("0");
  await expect(tab.locator("[data-calib-mount-save]")).toBeDisabled();
  await field("Yaw").fill("15");
  await field("Pitch").fill("-20");
  await expect(chip).toHaveAttribute("data-calib-mount", "changed");
  await tab.locator("[data-calib-mount-save]").click();
  await expect(tab.locator(".notice-body")).toContainText("Mount kept on", SETTLE);
  await expect(chip).toHaveAttribute("data-calib-mount", "kept");
  await shotBoth(app, "10-mount-kept");
  // Read back from the board after leaving: the same numbers, through the quaternion it keeps.
  await app.locator('[data-ws="overview"]').click();
  await app.locator('[data-ws="calibration"]').click();
  await flow.getByRole("tab", { name: /Mount/ }).click();
  await expect(chip).toHaveAttribute("data-calib-mount", "kept", SETTLE);
  await expect(field("Yaw")).toHaveValue("15");
  await expect(field("Pitch")).toHaveValue("-20");

  // A PhotonVision file put on the board, read back, and shown in Distortion & Verify.
  await bridge.call("sim.pick_calibration", { format: "photonvision" });
  await tab.locator("[data-calib-import]").click();
  await expect(tab.locator(".notice-body")).toContainText("is kept on the board", SETTLE);
  await expect(flow.getByRole("tab", { name: /Distortion & Verify/ })).toHaveAttribute("aria-selected", "true");
  await expect(tab.locator("[data-calib-source]")).toHaveText("Kept on the board");
  await expect(tab.locator("[data-calib-intrinsics]")).toContainText("905.2 / 904.8");
  // A file carries no uncertainty of its own: the board's pipeline takes its stated default, and the page says so.
  const from = tab.locator("[data-calib-uncertainty-from]");
  await expect(from).toHaveAttribute("data-calib-uncertainty-from", "default", SETTLE);
  await expect(from).toHaveText(/^\s*Uncertainty\s*Default for an imported calibration\s*$/);
  await expectNoOverflow(app);
  await shotBoth(app, "9-verify-imported");
});
