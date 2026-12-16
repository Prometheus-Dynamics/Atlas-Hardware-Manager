// The simulated served microcontroller (atlas-sim-node `mcu`) for the click tests and the pictures.
import type { Page } from "@playwright/test";
import { type Bridge, SETTLE, demoSettled, expect } from "./bridge";

export const MCU_NAME = "Simulated bench-c5";
export const MCU_FAULT = "panicked at src/main.rs:7:1:\nsimulated fault\n";

/** Plugs in the simulated board, opens its page, and makes it panic once. */
export async function hostedWithFault(page: Page, bridge: Bridge) {
  await demoSettled(page);
  await bridge.call("sim.mcu", { plug: "bench-c5" });
  const entry = page.locator("aside.side").getByText(MCU_NAME, { exact: true });
  await expect(entry).toBeVisible(SETTLE);
  await entry.click();
  await expect(page.locator("[data-board-heading]")).toHaveText(MCU_NAME);
  await expect(page.locator("[data-hosted-modules]")).toHaveText("core board", SETTLE);
  await bridge.call("sim.mcu", { panic: MCU_FAULT });
  await expect(page.locator("[data-last-fault]")).toHaveAttribute("data-last-fault", "previous", SETTLE);
}
