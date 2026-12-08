// The Cameras page on a board running Styx (the simulated Styx, atlas-sim-node `styx`): the camera list is Styx's own
// listing (`styx.cameras`), the page opens on its first camera, a control is set in Styx's one shape and read back,
// a camera without a processed stream refuses rotation in Styx's words, and Pause stops every moving figure.
import type { Page } from "@playwright/test";
import { DEMO, SETTLE, acted, demoSettled, expect, test } from "./bridge";

const BOARD = DEMO.running;

async function openCameras(page: Page, bridge: { call(name: string, args?: unknown): Promise<unknown> }) {
  await demoSettled(page);
  await bridge.call("sim.node", { styx: true });
  await acted(bridge as never, "board.open", BOARD.id, () =>
    page.locator("aside.side").getByText(BOARD.name, { exact: true }).click(),
  );
  await expect(page.locator("header.top h1")).toHaveText(BOARD.name);
  await page.locator('[data-ws="cameras"]').click();
  await expect(page.locator('[data-workspace="cameras"]')).toBeVisible();
}

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test(`the camera list is Styx's, and a control is set and read back (${colorScheme})`, async ({ app, bridge }) => {
      await openCameras(app, bridge);
      const picker = app.locator("[data-camera-select]");
      // Styx's cameras, in its listing's order, named by their Styx ids; the page opens on the first.
      await expect(picker.locator("option")).toHaveText([/^lemnos:cam0/, /^lemnos:cam1/], SETTLE);
      await expect(picker).toHaveValue("topic:styx.lemnos:cam0.preview:preview");
      const img = app.locator(".cam-stage img.cam-img");
      await expect(img).toHaveAttribute("src", /^(?:http:\/\/127\.0\.0\.1:\d+\/mjpeg|data:image\/jpeg;base64,)/, SETTLE);
      await expect(picker.locator("option").first()).toHaveText("lemnos:cam0 · 160×120", SETTLE);
      // Latency from the preview's capture time (SPV1 v2).
      await expect(app.locator("[data-stream-latency]")).toHaveText(/^\d+ ms$/, SETTLE);

      // A quarter turn, in Styx's shape; the page shows what Styx reads back, and the picture turns.
      const rotation = app.getByLabel("Rotation", { exact: true });
      await expect(rotation).toBeVisible();
      await rotation.selectOption("90");
      await expect(app.locator(".cam-side")).toContainText("Rotation = 90 deg");
      await expect(rotation).toHaveValue("90");
      await expect(picker.locator("option").first()).toHaveText("lemnos:cam0 · 120×160", SETTLE);
      await app.getByLabel("Colour", { exact: true }).selectOption("mono");
      await expect(app.locator(".cam-side")).toContainText("Colour = mono");

      // The second camera has no processed stream: rotation stays on the page and Styx's refusal is shown.
      await picker.selectOption("topic:styx.lemnos:cam1.preview:preview");
      await expect(app.locator(".cam-side .chip.neu.mono", { hasText: "lemnos:cam1" })).toBeVisible();
      await app.getByLabel("Rotation", { exact: true }).selectOption("90");
      await expect(app.locator(".cam-side")).toContainText(
        "camera lemnos:cam1 has no processed stream (isp is not set)",
      );
    });

    // White balance and brightness as Raze #2's Styx gives them (2026-12-05): a temperature set from its slider
    // turns AWB off and the page shows that from the board's read; the Auto beside it gives AWB back. Brightness is a
    // number with no Auto (Styx marks it `auto: true`, and never answers an auto set on it), and "0.40" holds 0.4.
    test(`the WB slider turns AWB off, its Auto gives it back, and brightness has no Auto (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      await openCameras(app, bridge);
      const side = app.locator(".cam-side");
      const slider = (name: string) => side.getByRole("slider", { name, exact: true });
      const card = (name: string) => side.locator(".ctl-card", { has: app.getByRole("slider", { name, exact: true }) });
      const awb = side.locator("label.chk", { hasText: /^\s*Awb\s*$/ }).locator("input");
      await expect(awb).toBeChecked(SETTLE);
      const temp = card("Colour Temperature");
      await expect(temp.locator(".auto-pill")).toHaveText("Auto");

      const box = (await slider("Colour Temperature").boundingBox())!;
      await slider("Colour Temperature").click({ position: { x: Math.round(box.width * 0.3), y: Math.round(box.height / 2) } });
      await expect(side).toContainText(/Colour Temperature = \d+ K/, SETTLE);
      await expect(temp.locator(".auto-pill")).toHaveText("Manual");
      await expect(awb).not.toBeChecked();

      await temp.locator(".auto-pill").click();
      await expect(side).toContainText("Colour Temperature = Auto", SETTLE);
      await expect(temp.locator(".auto-pill")).toHaveText("Auto");
      await expect(awb).toBeChecked();

      const bright = card("Brightness");
      await expect(bright.locator(".auto-pill")).toHaveCount(0);
      const bbox = (await slider("Brightness").boundingBox())!;
      await slider("Brightness").click({ position: { x: Math.round(bbox.width * 0.7), y: Math.round(bbox.height / 2) } });
      await expect(side).toContainText(/Brightness = 0\.\d\d/, SETTLE);
      await expect(side).not.toContainText("the camera holds");
    });

    test(`Pause stops the picture and every moving figure (${colorScheme})`, async ({ app, bridge }) => {
      await openCameras(app, bridge);
      await expect(app.locator("[data-stream-latency]")).toBeVisible(SETTLE);
      await expect(app.locator("[data-foot-fps]")).toBeVisible(SETTLE);
      await app.locator("[data-stream-pause]").click();
      await expect(app.locator("[data-stream-fps]")).toHaveText("Paused");
      await expect(app.locator("[data-stream-latency]")).toHaveCount(0);
      await expect(app.locator("[data-foot-fps]")).toHaveCount(0);
      await expect(app.locator(".cam-foot")).toContainText("Paused");
      await expect(app.locator(".cam-foot")).not.toContainText("MB/s");
      await app.locator("[data-stream-pause]").click();
      await expect(app.locator("[data-foot-fps]")).toBeVisible(SETTLE);
    });
  });
}
