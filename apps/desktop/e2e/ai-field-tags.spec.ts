import { mountTransform } from "../src/lib/vision/calibrationMath";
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
  await app.getByRole("button", { name: /AI \/ ML Inference/i }).first().click();
  await app.getByRole("textbox", { name: "Pipeline Name" }).fill("ml-classify-2");
  await app.getByRole("button", { name: "Create Pipeline", exact: true }).click();
  await expect(ws.locator(".pipe-list .pipe-wrap", { hasText: "ml-classify-2" }).first().locator(".state-pill.running")).toBeVisible(SETTLE);

  await app.locator('[data-ws="results"]').click();
  await expect(app.locator('[data-workspace="field"]')).toBeVisible(SETTLE);
  await expect(app.locator('[data-workspace="field"] [data-vision-feed="ml-classify-2"]')).toBeVisible(SETTLE);
  await expect(host).toHaveAttribute("data-tags-shown", before!);
});

test("the 3D field places the robot from the board's own tags, through the camera's mount", async ({ app, bridge }) => {
  await demoSettled(app);
  const id = DEMO.running.id;
  // Tag 1 of the field, 2 m ahead of the camera.
  await bridge.call("sim.node", { helios_catalog: 3, styx: true, tag_at: [1, 2] });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  const transform = mountTransform({ forward: 0.3, left: 0, up: 0.5, turn: 0, tilt: 0, roll: 0 });
  await bridge.call("board.camera.mount.set", { id, camera: "lemnos:cam0", transform });
  await bridge.call("board.pipeline.activate", { id, name: "apriltag-live" });
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  await expect(app.locator('[data-workspace="field"] [data-loc-status="live"]')).toContainText(/X \d+\.\d+m · Y \d+\.\d+m/, SETTLE);
});
