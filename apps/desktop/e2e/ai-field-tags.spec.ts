import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

// Reported: "with an AI pipeline enabled, the tags on the 3D field disappear". The field's host carries how many
// field tags the last frame drew (data-tags-shown); an AI pipeline's result arriving must not change it.
test("the 3D field keeps drawing every field tag while an AI pipeline runs", async ({ app, bridge }) => {
  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  const host = app.locator('[data-workspace="field"] .three-host');
  await expect.poll(async () => Number((await host.getAttribute("data-tags-shown")) ?? -1), SETTLE).toBeGreaterThan(0);
  const before = await host.getAttribute("data-tags-shown");

  await app.locator('[data-ws="pipelines"]').click();
  const ws = app.locator('[data-workspace="pipelines"]');
  await ws.locator("[data-new-pipeline]").click();
  await app.getByRole("button", { name: /AI Image Classification/i }).first().click();
  await app.getByRole("textbox", { name: "Pipeline Name" }).fill("ml-classify-live");
  await app.getByRole("button", { name: "Create Pipeline", exact: true }).click();
  await expect(ws.locator(".pipe-list .pipe-wrap", { hasText: "ml-classify-live" }).first().locator(".state-pill.running")).toBeVisible(SETTLE);

  await app.locator('[data-ws="results"]').click();
  await app.locator('[data-results-mode="field"]').click();
  await expect(app.getByText(/^AI \d+ cls$/).first()).toBeVisible(SETTLE);
  await expect(host).toHaveAttribute("data-tags-shown", before!);
});
