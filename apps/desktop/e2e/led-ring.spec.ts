// The LED ring editor on a board with a ring (the simulated node's opt-in `ring`, `pixels/1`): setting
// the brightness sends the frame on show at that level, and the ring is drawn at that level. Before, it only
// scaled the next frame sent, and the drawing stayed at full.
import type { Page } from "@playwright/test";
import { type Bridge, DEMO, SETTLE, acted, demoSettled, expect, test } from "./bridge";

const BOARD = DEMO.running;

async function openRing(page: Page, bridge: Bridge) {
  await demoSettled(page);
  await bridge.call("sim.node", { enable_device: "ring" });
  await acted(bridge, "board.open", BOARD.id, () =>
    page.locator("aside.side").getByText(BOARD.name, { exact: true }).click(),
  );
  await page.locator('[data-ws="system"]').click();
  await page.locator('[data-ws="hardware"]').click();
  await expect(page.locator('[data-panel="led-ring"]')).toBeVisible(SETTLE);
}

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test(`the brightness slider sends the ring's frame at its level, and the ring is drawn so (${colorScheme})`, async ({ app, bridge }) => {
      await openRing(app, bridge);
      const panel = app.locator('[data-panel="led-ring"]');
      // One colour on every LED, so the frame sent is easy to check.
      await panel.getByRole("button", { name: "Fill All", exact: true }).click();
      const slider = panel.getByRole("slider", { name: "Brightness", exact: true });
      await expect(slider).toHaveValue("100");

      // A pointer click on the slider's track, a little left of its middle: the ring gets the frame at
      // that level, with nothing else pressed.
      const box = (await slider.boundingBox())!;
      await acted(bridge, "board.ring.set", BOARD.id, () =>
        app.mouse.click(box.x + box.width * 0.4, box.y + box.height / 2),
      );
      const level = Number(await slider.inputValue());
      expect(level).toBeGreaterThan(0);
      expect(level).toBeLessThan(100);
      await expect(app.getByText(`(${level}% brightness)`)).toBeVisible();
      const sent = (await bridge.call("board.ring.get", { id: BOARD.id })) as { pixels: number[][] };
      const k = level / 100;
      const brush = [229, 72, 77, 0].map((v) => Math.round(v * k));
      expect(sent.pixels).toHaveLength(16);
      for (const pixel of sent.pixels) expect(pixel).toEqual(brush);
      // The ring is drawn as it is lit: at the level sent, not at full.
      await expect(panel.locator('[data-led="0"]')).toHaveAttribute("data-rgbw", brush.join(","));
      await expect(panel.locator('[data-led="15"]')).toHaveAttribute("data-rgbw", brush.join(","));
    });
  });
}
