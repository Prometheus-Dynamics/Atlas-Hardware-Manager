// Metric and relative depth (agreed with HeliOS 2026-12-11): stereo and the mapper send metric depth (millimetres);
// an AI depth model sends relative depth (Eidos `kind` "relative_inverse", source "ml"), which has no metric scale.
// Metric depth shows a metre scale; relative depth shows a near/far colour bar, "Relative depth", and never a metre
// figure, though the board's payload still carries min_m/max_m. Each view says the depth's source and its rate.
import type { Page } from "@playwright/test";
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

const BOARD = DEMO.running;
// A metre figure: a number followed by "m" (as "0.50 m", "9m", "2.4 m").
const METRES = /\d\s?m\b/;

async function startDepthRun(app: Page, bridge: { call: (m: string, a: unknown) => Promise<unknown> }) {
  await demoSettled(app);
  const id = BOARD.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  await bridge.call("board.pipeline.activate", { id, name: "mapping-3d-live" });
  await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
}

test("unified Results: AI depth is shown Near/Far, never placed or labelled in metres; metric depth is", async ({ app, bridge }) => {
  await startDepthRun(app, bridge);
  const field = app.locator('[data-workspace="field"]');
  const state = field.locator("[data-map-state]");
  const scale = field.locator("[data-depth-scale]");

  await expect(scale).toHaveAttribute("data-depth-scale", "metric", SETTLE);
  await expect(scale).toContainText(/\dm/);
  await expect.poll(async () => Number(await field.locator("[data-depth-pts]").textContent()), SETTLE).toBeGreaterThan(0);

  await bridge.call("sim.node", { ml_depth: true });
  await expect(scale).toHaveAttribute("data-depth-scale", "relative", SETTLE);
  await expect(scale).toHaveText(/^\s*Near\s*Far\s*$/);
  await expect(field.locator("[data-depth-range]")).toHaveText("Relative depth");
  // No metres to place a point at: no depth cloud on the field.
  await expect(field.locator("[data-depth-pts]")).toHaveText("0", SETTLE);
  await expect.poll(async () => METRES.test(await field.locator(".map-kv").innerText() + (await scale.innerText()))).toBe(false);

  // Switch back to metric depth: metres and points return.
  await bridge.call("sim.node", { ml_depth: false });
  await expect(scale).toHaveAttribute("data-depth-scale", "metric", SETTLE);
  await expect(scale).toContainText(/\dm/);
  await expect.poll(async () => Number(await field.locator("[data-depth-pts]").textContent()), SETTLE).toBeGreaterThan(0);
  await expect(state).toBeVisible();
});
