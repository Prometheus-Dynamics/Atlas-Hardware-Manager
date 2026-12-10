// Lemnos's `held` health (HeliOS b641e837 board.toml `board_health.held`): a stream whose consumer holds every buffer.
// It is its own state with Lemnos's reason, never a fault; the board is `held` only when nothing else is wrong.
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

const BOARD = DEMO.running;

test("a held stream shows as held with its reason, beside a real fault and alone, never as a fault", async ({ app, bridge }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  const health = app.locator("[data-board-health]");
  // The simulated board has one drifting sensor: degraded.
  await expect(health).toHaveAttribute("data-board-health", "degraded", SETTLE);
  await expect(app.locator("[data-board-held]")).toHaveCount(0);

  await bridge.call("sim.node", { device_health: { device: "unit3", health: "held", reason: "every buffer is held by its reader" } });
  // Beside the fault it is said on its own, and the fault stays the board's status.
  await expect(app.locator("[data-board-held]")).toHaveText("Held: Motion unit (every buffer is held by its reader)", SETTLE);
  await expect(health).toHaveAttribute("data-board-health", "degraded");
  await expect(health).not.toContainText("Motion unit");

  // With the fault gone, held is the board's status: not faulted, not degraded.
  await bridge.call("sim.node", { device_health: { device: "gauge1", health: "ok", reason: "" } });
  await expect(health).toHaveAttribute("data-board-health", "held", SETTLE);
  await expect(health).toHaveText("Held: Motion unit (every buffer is held by its reader)");
  await expect(health).toHaveClass(/info/);
  await expect(app.locator("[data-board-held]")).toHaveCount(0);

  // Given back: the board is ok again.
  await bridge.call("sim.node", { device_health: { device: "unit3", health: "ok", reason: "" } });
  await expect(health).toHaveAttribute("data-board-health", "ok", SETTLE);
});
