// Metric and relative depth (agreed with HeliOS 2026-12-11): stereo and the mapper send metric depth (millimetres);
// an AI depth model sends relative depth (Eidos `kind` "relative_inverse", source "ml"), which has no metric scale.
// Metric depth shows a metre scale; relative depth shows a near/far colour bar, "Relative depth", and never a metre
// figure, though the board's payload still carries min_m/max_m. Each view says the depth's source and its rate.
import type { Page } from "@playwright/test";
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

const BOARD = DEMO.running;
// A metre figure: a number followed by "m" (as "0.50 m", "9m", "2.4 m").
const METRES = /\d\s?m\b/;

async function startMonoDepth(app: Page, bridge: { call: (m: string, a: unknown) => Promise<unknown> }) {
  await demoSettled(app);
  const id = BOARD.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  await bridge.call("board.pipeline.activate", { id, name: "mono-depth-live" });
  await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
}

test("the Depth view: a metre scale for metric depth; Near/Far, 'Relative depth' and no metres for AI depth", async ({ app, bridge }) => {
  await startMonoDepth(app, bridge);
  await app.locator('[data-results-mode="depth"]').click();
  const ws = app.locator('[data-workspace="depth3d"]');
  const legend = ws.locator("[data-depth-legend]");

  // The mapper's metric depth: metres on the scale, its source and rate, the metre clips.
  await expect(legend).toHaveAttribute("data-depth-legend", "metric", SETTLE);
  await expect(legend).toContainText(/\d\.\d\d m/);
  await expect(ws.locator("[data-depth-source]")).toHaveText(/^Mapping · \d+\.\d fps$/, SETTLE);
  await expect(ws.locator("[data-depth-stat-source]")).toHaveText("Mapping");
  await expect(ws.locator("[data-depth-near]")).toHaveCount(1);

  // An AI depth model's relative depth.
  await bridge.call("sim.node", { ml_depth: true });
  await expect(legend).toHaveAttribute("data-depth-legend", "relative", SETTLE);
  await expect(legend).toHaveText(/^\s*Near\s*Far\s*$/);
  await expect(ws.locator("[data-depth-hud-kind]")).toHaveText("Relative depth");
  await expect(ws.locator("[data-depth-source]")).toHaveText(/^AI depth · \d+\.\d fps$/);
  await expect(ws.locator("[data-depth-stat-source]")).toHaveText("AI depth");
  await expect(ws.locator("[data-depth-stat-span]")).toHaveText("Relative");
  // The metric frames' cloud and mesh go: nothing of them shows beside depth without metres.
  await expect(ws.locator("[data-depth-stat-pts]")).toHaveText("0", SETTLE);
  await expect(ws.locator("[data-depth-stat-mesh]")).toHaveText("0 tris");
  await expect(ws.locator("[data-depth-near]")).toHaveCount(0);
  await expect(ws.locator("[data-depth-far]")).toHaveCount(0);
  // Hovering the picture probes no distance.
  const canvas = ws.locator("[data-depth-overlay-canvas]");
  const box = (await canvas.boundingBox())!;
  await app.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await app.mouse.move(box.x + box.width / 2 + 4, box.y + box.height / 2 + 4);
  await expect(ws.locator("[data-depth-cursor-readout]")).toHaveCount(0);
  // Nowhere in the view: no metre figure.
  await expect.poll(async () => METRES.test(await ws.innerText())).toBe(false);

  // The mapper's again: metres come back.
  await bridge.call("sim.node", { ml_depth: false });
  await expect(legend).toHaveAttribute("data-depth-legend", "metric", SETTLE);
  await expect(legend).toContainText(/\d\.\d\d m/);
});

test("the 3D field: AI depth is shown Near/Far, never placed or labelled in metres; metric depth is", async ({ app, bridge }) => {
  await startMonoDepth(app, bridge);
  await app.locator('[data-results-mode="field"]').click();
  const field = app.locator('[data-workspace="field"]');
  const state = field.locator("[data-map-state]");
  const scale = field.locator("[data-depth-scale]");

  await expect(state).toHaveText(/^Mapping live · \d+\.\d fps$/, SETTLE);
  await expect(scale).toHaveAttribute("data-depth-scale", "metric");
  await expect(scale).toContainText(/\dm/);
  await expect.poll(async () => Number(await field.locator("[data-depth-pts]").textContent()), SETTLE).toBeGreaterThan(0);

  await bridge.call("sim.node", { ml_depth: true });
  await expect(state).toHaveText(/^AI depth live · \d+\.\d fps$/, SETTLE);
  await expect(scale).toHaveAttribute("data-depth-scale", "relative");
  await expect(scale).toHaveText(/^\s*Near\s*Far\s*$/);
  await expect(field.locator("[data-depth-range]")).toHaveText("Relative depth");
  // No metres to place a point at: no depth cloud on the field.
  await expect(field.locator("[data-depth-pts]")).toHaveText("0", SETTLE);
  await expect.poll(async () => METRES.test(await field.locator(".map-kv").innerText() + (await scale.innerText()))).toBe(false);
});
