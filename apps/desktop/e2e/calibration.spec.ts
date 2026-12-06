// The Calibration tab: the Calibration & Robot Mount Studio page (restored as it was at 5d4cd338^, the user's order of
// 2026-12-06), on the simulated board. Each of its views opens by pointer clicks, in light and dark, with nothing
// overflowing: 1 Mount, 2 Board & Resolution (the print dialog), 3 Capture, 4 Distortion & Verify, and Export.
// With CALIB_SHOTS=<dir> each view is also saved there as <view>-<scheme>.png.
import type { Page } from "@playwright/test";
import { DEMO, demoSettled, expect, expectNoOverflow, test } from "./bridge";

const shots = process.env.CALIB_SHOTS;

async function shot(app: Page, name: string, scheme: string) {
  if (shots) await app.screenshot({ path: `${shots}/${name}-${scheme}.png` });
}

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });
    test(`the Calibration & Robot Mount Studio opens each of its views (${colorScheme})`, async ({ app }) => {
      await demoSettled(app);
      await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
      await app.locator('[data-ws="calibration"]').click();
      const tab = app.locator('[data-workspace="calibration"]');
      await expect(tab.getByRole("heading", { name: /Calibration & Robot Mount Studio/ })).toBeVisible();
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
      await expect(tab.getByRole("button", { name: /Print \/ Board/i })).toBeVisible();
      await expectNoOverflow(app);
      await shot(app, "3-capture", colorScheme);

      await flow.getByRole("tab", { name: /Distortion & Verify/ }).click();
      await expect(flow.getByRole("tab", { name: /Distortion & Verify/ })).toHaveAttribute("aria-selected", "true");
      await expectNoOverflow(app);
      await shot(app, "4-distortion-verify", colorScheme);

      await tab.locator("[data-calib-export]").click();
      const exp = app.getByRole("dialog", { name: /Export calibration JSON/i });
      await expect(exp).toBeVisible();
      await shot(app, "5-export", colorScheme);
      await exp.getByRole("button", { name: /Close export modal/i }).click();
      await expect(exp).toBeHidden();
    });
  });
}
