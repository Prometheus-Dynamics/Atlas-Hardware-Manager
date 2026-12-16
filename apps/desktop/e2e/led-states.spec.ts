// The LED Studio's States (HeliOS docs/led-states.md): the states the board's LED manager keeps, what its ring shows,
// and the looks a person gives them, on the simulated helios-api.
import type { Page } from "@playwright/test";
import { type Bridge, DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

const BOARD = DEMO.running;

async function openStates(app: Page, bridge: Bridge) {
  await demoSettled(app);
  await bridge.call("sim.node", { helios: true });
  await app.locator("aside.side").getByText("LED Studio", { exact: true }).click();
  await app.locator("[data-led-board-select]").selectOption(BOARD.id);
  await app.locator("[data-led-states-tab]").click();
  await expect(app.locator("[data-led-state]")).toHaveCount(6, SETTLE);
}
const row = (app: Page, name: string) => app.locator(`[data-led-state="${name}"]`);

test("the LED Studio lists the board's states, says what shows, and changes and restores a look", async ({ app, bridge }) => {
  await openStates(app, bridge);
  const showing = app.locator("[data-led-showing]");
  await expect(showing).toHaveText("Idle", SETTLE);
  await expect(row(app, "idle")).toHaveAttribute("aria-selected", "true");
  await expect(row(app, "looking")).toContainText("Comet");

  // A changed look is kept by the board, and restored to the image's.
  await row(app, "target").click();
  const save = app.locator("[data-led-save]");
  await expect(save).toBeDisabled();
  await app.getByLabel("Shape").selectOption("halves");
  await app.getByLabel("Second colour").fill("#102030");
  await save.click();
  await expect(row(app, "target")).toContainText("Changed", SETTLE);
  const kept = async () =>
    ((await bridge.call("board.led.states", { id: BOARD.id })) as { name: string; look: string }[]).find((s) => s.name === "target")?.look;
  expect(await kept()).toBe("halves #00ff40 #102030 period=1000 brightness=38");
  await app.locator("[data-led-restore]").click();
  await expect(row(app, "target")).not.toContainText("Changed", SETTLE);
  expect(await kept()).toBe("solid #00ff40 brightness=38");

  // Shown on the ring when asked, and given back.
  await app.locator("[data-led-show]").click();
  await expect(showing).toHaveText("Target", SETTLE);
  await expect(app.locator("[data-led-status]")).toContainText("Idle (the board)");
  await app.locator("[data-led-release]").click();
  await expect(showing).toHaveText("Idle", SETTLE);
  await expect(app.locator("[data-led-show]")).toBeVisible();
});

test("a frame applied to a board with an LED manager is asked of it, and stays until released", async ({ app, bridge }) => {
  await openStates(app, bridge);
  await app.getByRole("button", { name: "Effects", exact: true }).click();
  await expect(app.locator("[data-led-live-board]")).toBeVisible(SETTLE);
  await app.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(app.getByText(/Applied \d+ RGBW pixels/)).toBeVisible(SETTLE);
  await app.locator("[data-led-states-tab]").click();
  await expect(app.locator("[data-led-showing]")).toHaveText("Custom", SETTLE);
  await app.locator("[data-led-release]").click();
  await expect(app.locator("[data-led-showing]")).toHaveText("Idle", SETTLE);

  // Timeline Apply sends the full multi-frame animation to the board
  await app.getByRole("button", { name: /^Timeline/ }).click();
  await app.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(app.getByText(/3-frame timeline/)).toBeVisible(SETTLE);
});

test("a board with no LED manager says so", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText("LED Studio", { exact: true }).click();
  await app.locator("[data-led-board-select]").selectOption(BOARD.id);
  await app.locator("[data-led-states-tab]").click();
  await expect(app.locator("[data-led-problem]")).toContainText("led.states is not on this board", SETTLE);
  await expect(app.locator("[data-led-showing]")).toHaveText("—");
});
