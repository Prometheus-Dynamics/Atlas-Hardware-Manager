// The Color Calibration tool on a board running Styx (the simulated Styx, atlas-sim-node `styx`): every control sets the
// board's own control at once and shows what the board reads back, and the picture is the camera's own (the user,
// 2026-12-03: the brightness and white-balance sliders "do nothing"; they moved only a filter drawn over the preview).
// Styx has no gamma or colour-matrix control, so neither is on the page.
import { DEMO, SETTLE, acted, demoSettled, expect, test } from "./bridge";

const BOARD = DEMO.running;

test("the chart box is drawn only once a box is started: an opened page shows the picture clean", async ({ app, bridge }) => {
  await demoSettled(app);
  await bridge.call("sim.node", { styx: true });
  await acted(bridge, "board.open", BOARD.id, () => app.locator("aside.side").getByText(BOARD.name, { exact: true }).click());
  const open = async () => {
    await app.locator("aside.side").getByText("Color Calibration").click();
    await expect(app.locator("header.top h1")).toHaveText("Color Calibration");
    await expect(app.locator(".cc-img")).toHaveAttribute("src", /^data:image\/jpeg;base64,/, SETTLE);
  };
  await open();
  const box = app.locator("[data-roi-box]");
  await expect(app.getByRole("button", { name: "Box ROI", exact: true })).toHaveClass(/on/);
  await expect(box).toHaveCount(0);
  await expect(app.locator("[data-roi-corner]")).toHaveCount(0);

  // Box ROI chosen and a box dragged on the picture: the box and its grid.
  await app.getByRole("button", { name: "Box ROI", exact: true }).click();
  await expect(box).toHaveCount(0);
  const stage = (await app.locator(".cc-stage").boundingBox())!;
  await app.mouse.move(stage.x + stage.width * 0.3, stage.y + stage.height * 0.3);
  await app.mouse.down();
  await app.mouse.move(stage.x + stage.width * 0.5, stage.y + stage.height * 0.5, { steps: 5 });
  await app.mouse.move(stage.x + stage.width * 0.7, stage.y + stage.height * 0.7, { steps: 5 });
  await app.mouse.up();
  await expect(box).toHaveCount(1);
  // The chart's grid inside it (a vertical line has no width, so it is counted, not asked whether it shows).
  await expect.poll(() => box.locator("line").count(), SETTLE).toBeGreaterThan(0);
  await expect(box.locator("polygon")).toBeVisible();
  await expect(app.locator("[data-roi-corner]")).toHaveCount(4);

  // Away and back: the page opens clean again.
  await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  await expect(app.locator(".cc-stage")).toHaveCount(0);
  await open();
  await expect(box).toHaveCount(0);

  // Solve ROI with no box: a box to drag onto the chart, and nothing solved.
  await app.getByRole("button", { name: "Solve ROI", exact: true }).click();
  await expect(box).toHaveCount(1);
  await expect(app.getByText("Drag the box over your color chart, then press Solve ROI.")).toBeVisible();
});

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test(`white balance and tone are set on the board and read back (${colorScheme})`, async ({ app, bridge }) => {
      await demoSettled(app);
      await bridge.call("sim.node", { styx: true });
      // The board's page first, so its cameras are known; then the tool.
      await acted(bridge, "board.open", BOARD.id, () => app.locator("aside.side").getByText(BOARD.name, { exact: true }).click());
      await app.locator("aside.side").getByText("Color Calibration").click();
      await expect(app.locator("header.top h1")).toHaveText("Color Calibration");

      const panel = app.locator("[data-wb-panel]");
      const board = panel.locator("[data-wb-board]");
      const awb = panel.locator("[data-wb-awb]");
      // The simulated AWB's reading: 4600 K, red 1.65×, blue 2.01×.
      await expect(board).toHaveText("Board reports 4600 K · red 1.65× · blue 2.01×", SETTLE);
      await expect(awb).toBeChecked();
      await expect(app.locator(".cc-img")).toHaveAttribute("src", /^data:image\/jpeg;base64,/, SETTLE);
      await expect(app.locator(".cc-img")).not.toHaveAttribute("style", /filter/);
      await expect(app.getByText("Gamma", { exact: true })).toHaveCount(0);
      await expect(app.locator(".ccm-inp")).toHaveCount(0);
      await expect(app.getByRole("button", { name: /Apply/ })).toHaveCount(0);

      const click = async (name: string, at: number) => {
        const slider = panel.getByRole("slider", { name, exact: true });
        await expect(slider).toBeEnabled(SETTLE);
        const box = (await slider.boundingBox())!;
        await slider.click({ position: { x: Math.round(box.width * at), y: Math.round(box.height / 2) } });
      };

      // A temperature: AWB goes off, and the gains in force follow it.
      await click("Color Temp", 0.5);
      await expect(awb).not.toBeChecked(SETTLE);
      await expect(board).not.toContainText("4600 K");
      await expect(panel).toContainText(/Color temperature: board reports \d+ K, AWB off/);

      // A red gain, in milli on the board: 0.25..8× at 0.25 of the track is about 2.2×.
      await click("Red Gain", 0.25);
      await expect(board).toContainText(/red 2\.\d\d×/, SETTLE);
      await expect(panel).toContainText(/Red gain: board holds 2\.\d\d×/);

      // Tone: saturation reads back as the board holds it.
      await click("Saturation", 0.5);
      await expect(panel).toContainText("Saturation: board holds 2.00", SETTLE);

      // AWB back: the board's own reading again.
      await awb.click();
      await expect(awb).toBeChecked(SETTLE);
      await expect(board).toHaveText("Board reports 4600 K · red 1.65× · blue 2.01×", SETTLE);

      // The page keeps the board open past the app's 12 s lease on an open (`KEEP_FOR`): the board and its reading are
      // still there (asked once, the lease ran out and the camera was gone, Raze #2 2026-12-05).
      await app.waitForTimeout(13_000);
      await expect(app.locator("[data-workspace=color-calibration] select").first().locator("option:checked")).toHaveText(/\(\d+ cams?\)$/);
      await expect(board).toHaveText("Board reports 4600 K · red 1.65× · blue 2.01×");

      // Reset hands white balance to AWB and saturation and contrast to 1.00.
      await app.getByRole("button", { name: "Reset", exact: true }).click();
      await expect(panel).toContainText("AWB on; saturation 1.00, contrast 1.00.", SETTLE);
    });
  });
}
