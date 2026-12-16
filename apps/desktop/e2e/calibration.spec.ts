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
  // Step 2 (Board & Resolution) owns the camera's real Styx modes and target pattern.
  await flow.getByRole("button", { name: /Board & Resolution/i }).click();
  const boardDlg = app.getByRole("dialog", { name: /Print calibration target/i });
  await expect(boardDlg).toBeVisible(SETTLE);
  await expect(boardDlg.locator("[data-calib-mode] option")).not.toHaveCount(0, SETTLE);
  await expect(boardDlg.locator("[data-calib-mode]")).not.toContainText("Asking", SETTLE);

  // A chessboard of the page's 9 x 6 squares, so 8 x 5 = 40 inner corners (the simulated board finds the grid it is given).
  await boardDlg.getByLabel("Target pattern").selectOption("checkerboard");
  await boardDlg.getByRole("button", { name: /Close/i }).click();
  await expect(boardDlg).toBeHidden(SETTLE);
  // Closing Board & Resolution switches to Capture and auto-starts a session. Stop it first so we can switch to
  // Manual mode cleanly for deterministic per-view capture & drop assertions.
  await expect(tab.locator("[data-calib-session]")).toHaveText(/^session cal-\d+/, SETTLE);
  await tab.locator("[data-calib-stop]").click();
  await expect(tab.locator("[data-calib-session]")).toHaveText("no session", SETTLE);
  await tab.locator("[data-calib-capture-mode]").getByRole("button", { name: /^Manual$/i }).click();
  await tab.locator("[data-calib-start]").click();
  await expect(tab.locator("[data-calib-session]")).toHaveText(/^session cal-\d+/, SETTLE);
  // The board's corners, on the preview frame they were found on.
  await expect(tab.locator("[data-calib-corners] circle").first()).toBeVisible(SETTLE);
  await expect(tab.locator("[data-calib-state]")).not.toHaveText("Waiting for the board's first frame", SETTLE);

  const capture = tab.locator("[data-calib-capture]");
  const fill = async (want: number) => {
    const gallery = tab.locator("[data-calib-view]");
    const answer = tab.locator(".notice-body");
    // An accepted capture can reach the notice before its view reaches the live gallery.
    // Wait for both before clicking again. A repeated pose keeps the count unchanged.
    let kept = await gallery.count();
    for (let i = 0; i < 200 && kept < want; i++) {
      if (await tab.getByRole("button", { name: "Dismiss message" }).isVisible()) {
        await tab.getByRole("button", { name: "Dismiss message" }).click();
      }
      await expect(tab.locator("[data-calib-state]")).toHaveText(/^(Target found|Same pose as a kept view)/, SETTLE);
      await capture.click();
      await expect(answer).toHaveText(/^(View \d+ kept|Same pose as a kept view)/, SETTLE);
      if ((await answer.innerText()).startsWith("View ")) {
        kept++;
        await expect(answer).toContainText("(" + kept + " kept)");
        await expect(gallery).toHaveCount(kept, SETTLE);
      }
    }
    await expect(tab.locator("[data-calib-views]")).toHaveText(new RegExp(`^${want} views kept`), SETTLE);
  };
  await fill(12);
  // Kept views stay lightweight during live capture (on-demand view JPEG fetch, never eager-spamming all kept views).
  await expect(tab.locator("[data-calib-view]")).toHaveCount(12, SETTLE);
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
  await expect(tab.locator(".notice-body")).toHaveText(/^Session cal-\d+ stopped\.$/, SETTLE);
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
  await expect(tab.locator("[data-calib-source]")).toContainText("Kept on");
  await expect(tab.locator("[data-calib-intrinsics]")).toContainText("905.2 / 904.8");
  // A file carries no uncertainty of its own: the board's pipeline takes its stated default, and the page says so.
  const from = tab.locator("[data-calib-uncertainty-from]");
  await expect(from).toHaveAttribute("data-calib-uncertainty-from", "default", SETTLE);
  await expect(from).toHaveText(/^\s*Uncertainty\s*Default for an imported calibration\s*$/);
  await expectNoOverflow(app);
  await shotBoth(app, "9-verify-imported");
});

test("calibration target prints in exact landscape orientation and exports a 100%-scale vector PDF", async ({ app, bridge }) => {
  await demoSettled(app);
  await bridge.call("sim.node", { helios: true, styx: true });
  const tab = await open(app);
  await tab.locator("[data-calib-flow]").getByRole("button", { name: /Board & Resolution/i }).click();

  const dialog = app.getByRole("dialog", { name: /Print calibration target/i });
  await expect(dialog).toBeVisible(SETTLE);
  await expect(dialog.locator("[data-calib-save-pdf]")).toBeVisible();
  await expect(dialog.locator("[data-calib-print]")).toBeVisible();

  // Direct-body #atlas-print-root and dynamic @page rule are mounted with exact US Letter landscape mm dimensions.
  const pageRule = await app.evaluate(() => document.getElementById("atlas-print-page")?.textContent ?? "");
  expect(pageRule).toContain("@page { size: 279.4mm 215.9mm; margin: 0; }");

  // Emulate print media: #atlas-print-root svg renders visibly in landscape (never blank!) while app chrome hides.
  await app.emulateMedia({ media: "print" });
  try {
    const printSvg = app.locator("#atlas-print-root svg");
    await expect(printSvg).toBeVisible();
    const box = await printSvg.boundingBox();
    expect(box).not.toBeNull();
    expect(box!.width).toBeGreaterThan(box!.height);
    expect(box!.width).toBeGreaterThan(500);
    const rectCount = await printSvg.locator("rect").count();
    expect(rectCount).toBeGreaterThan(30);
  } finally {
    await app.emulateMedia({ media: "screen" });
  }

  // 1-click Save PDF (100% Scale) downloads a valid exact-millimeter PDF 1.4 with US Letter Landscape MediaBox.
  const [download] = await Promise.all([
    app.waitForEvent("download"),
    dialog.locator("[data-calib-save-pdf]").click(),
  ]);
  expect(download.suggestedFilename()).toMatch(/-100pct\.pdf$/);
  const pdfPath = await download.path();
  expect(pdfPath).not.toBeNull();
  const fs = await import("node:fs/promises");
  const pdfText = await fs.readFile(pdfPath!, "utf8");
  expect(pdfText.startsWith("%PDF-1.4\n")).toBe(true);
  expect(pdfText).toContain("/MediaBox [0 0 792.00 612.00]");
  expect(pdfText).toContain("PROMETHEUS DYNAMICS \\267 CALIBRATION TARGET");
  expect(pdfText).toContain("VERIFY SCALE BAR");
  expect(pdfText).toContain("%%EOF");

  await dialog.getByRole("button", { name: /Close/i }).click();
});

test("calibration mount defaults to Combined gizmo with camera clearly visible above the floor", async ({ app, bridge }) => {
  await demoSettled(app);
  await bridge.call("sim.node", { helios: true, styx: true });
  const tab = await open(app);
  await tab.locator("[data-calib-flow]").getByRole("tab", { name: /Mount/ }).click();

  const host = tab.locator(".three-host");
  await expect(host).toHaveAttribute("data-gizmo-mode", "combined", SETTLE);
  await expect(host).toHaveAttribute("data-marked-at", /\d/, SETTLE);
  const mountZ = Number(await host.getAttribute("data-mount-z"));
  expect(mountZ, "camera starts clearly above the floor/chassis").toBeGreaterThan(0.15);

  await tab.locator('[data-gizmo-btn="translate"]').click();
  await expect(host).toHaveAttribute("data-gizmo-mode", "translate");
  await tab.locator('[data-gizmo-btn="rotate"]').click();
  await expect(host).toHaveAttribute("data-gizmo-mode", "rotate");
  await tab.locator('[data-gizmo-btn="combined"]').click();
  await expect(host).toHaveAttribute("data-gizmo-mode", "combined");
});
