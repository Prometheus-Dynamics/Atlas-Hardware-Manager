// The board's NPU as Lemnos reports it (agreed with Lemnos and HeliOS 2026-12-11): the device serving `npu/1`, its
// health and Lemnos's reason. On 12-10 a chip that failed every run read Ready. Since Lemnos 63891fc0 a chip whose runs
// fail stays degraded with how it failed until a run succeeds, and Atlas shows that everywhere it shows the NPU: a
// degraded NPU never reads Ready.
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

const BOARD = DEMO.running;
// coral-edgetpu's own words for a run whose transfer failed (Lemnos 63891fc0 `run_fault`).
const RUN_FAILED = "a run's transfer to or from the chip failed: no run has succeeded since";
const LEFT_BUS = "the device left the bus: binding it again when it is back";

test("a degraded NPU is a warning on the Overview and in the Hardware list with Lemnos's reason, never Ready", async ({ app, bridge }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  const warn = app.locator("[data-board-npu]");
  await expect(app.locator("[data-board-health]")).toBeVisible(SETTLE);
  // Ready: nothing to warn of.
  await expect(warn).toHaveCount(0);

  await bridge.call("sim.node", { device_health: { device: "npu", health: "degraded", reason: RUN_FAILED } });
  await expect(warn).toHaveAttribute("data-board-npu", "degraded", SETTLE);
  await expect(warn).toHaveText(`NPU Degraded · ${RUN_FAILED}`);
  await expect(warn).toHaveClass(/warn/);
  await expect(warn).not.toContainText("Ready");
  await expect(app.locator("[data-board-health]")).toContainText("npu");

  // The device page: its row says degraded, with the reason.
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="hardware"]').click();
  await app.getByText("Hardware Driver Diagnostics").click();
  const row = app.locator('.hw-row[data-device$="npu"]');
  await expect(row.locator(".chip")).toHaveText("degraded", SETTLE);
  await expect(row).toContainText(RUN_FAILED);
  await expect(row).not.toContainText(/ready|\bok\b/i);

  // Unplugged, Lemnos says failed until it rebinds: a fault, still not Ready.
  await bridge.call("sim.node", { device_health: { device: "npu", health: "failed", reason: LEFT_BUS } });
  await expect(row.locator(".chip")).toHaveText("failed", SETTLE);
  await app.locator('[data-ws="overview"]').click();
  await expect(warn).toHaveAttribute("data-board-npu", "failed", SETTLE);
  await expect(warn).toHaveText(`NPU Failed · ${LEFT_BUS}`);
  await expect(warn).toHaveClass(/err/);

  // A run succeeded: Ready, and the warning goes.
  await bridge.call("sim.node", { device_health: { device: "npu", health: "ok", reason: "" } });
  await expect(warn).toHaveCount(0, SETTLE);
  // No longer listed: not present, nothing to warn of.
  await bridge.call("sim.node", { remove_device: "npu" });
  await expect(warn).toHaveCount(0);
});

test("an AI pipeline shows its NPU: Ready, Degraded with Lemnos's reason, or Not present", async ({ app, bridge }) => {
  await demoSettled(app);
  const id = BOARD.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  await app.locator('[data-ws="pipelines"]').click();
  const ws = app.locator('[data-workspace="pipelines"]');
  await ws.locator("[data-new-pipeline]").click();
  await app.getByRole("button", { name: /AI Image Classification/i }).first().click();
  await app.getByRole("textbox", { name: "Pipeline Name" }).fill("ml-classify-2");
  await app.getByRole("button", { name: "Create Pipeline", exact: true }).click();
  await expect(ws.locator(".pipe-list .pipe-wrap", { hasText: "ml-classify-2" }).first().locator(".state-pill.running")).toBeVisible(SETTLE);

  const npu = ws.locator("[data-ml-npu]");
  await expect(npu).toHaveAttribute("data-ml-npu", "ready", SETTLE);
  await expect(npu.locator(".chip")).toHaveText("NPU Ready");
  await expect(npu.locator("[data-ml-npu-reason]")).toHaveCount(0);

  await bridge.call("sim.node", { device_health: { device: "npu", health: "degraded", reason: RUN_FAILED } });
  await expect(npu).toHaveAttribute("data-ml-npu", "degraded", SETTLE);
  await expect(npu.locator(".chip")).toHaveText("NPU Degraded");
  await expect(npu.locator("[data-ml-npu-reason]")).toHaveText(RUN_FAILED);
  await expect(npu).not.toContainText("Ready");

  await bridge.call("sim.node", { device_health: { device: "npu", health: "ok", reason: "" } });
  await expect(npu).toHaveAttribute("data-ml-npu", "ready", SETTLE);

  await bridge.call("sim.node", { remove_device: "npu" });
  await expect(npu).toHaveAttribute("data-ml-npu", "absent", SETTLE);
  await expect(npu.locator(".chip")).toHaveText("NPU Not present");
});

// 12-10 itself: the chip was healthy and the failure was the client's (lemnosd refused Eidos's hello), so no device
// state could show it. HeliOS f3849c86 gives each run its latest daedalusd fault; the pipeline shows it in the node's
// own words beside the NPU, until the run's next result clears it.
test("an AI pipeline whose runs fail says so in the node's words, beside an NPU that is itself Ready", async ({ app, bridge }) => {
  await demoSettled(app);
  const id = BOARD.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  await app.locator('[data-ws="pipelines"]').click();
  const ws = app.locator('[data-workspace="pipelines"]');
  await ws.locator("[data-new-pipeline]").click();
  await app.getByRole("button", { name: /AI Image Classification/i }).first().click();
  await app.getByRole("textbox", { name: "Pipeline Name" }).fill("ml-classify-2");
  await app.getByRole("button", { name: "Create Pipeline", exact: true }).click();
  await expect(ws.locator(".pipe-list .pipe-wrap", { hasText: "ml-classify-2" }).first().locator(".state-pill.running")).toBeVisible(SETTLE);
  const npu = ws.locator("[data-ml-npu]");
  await expect(npu).toHaveAttribute("data-ml-npu", "ready", SETTLE);
  await expect(npu.locator("[data-ml-fault]")).toHaveCount(0);

  const reason = "the NPU link to lemnosd failed; retrying after a backoff";
  await bridge.call("sim.node", { run_fault: { graph: "ml-classify-2", fault: { node: "AI Image Classifier", reason, consecutive: 25 } } });
  await expect(npu.locator("[data-ml-fault]")).toHaveText("Failing ×25", SETTLE);
  await expect(npu.locator("[data-ml-fault-reason]")).toHaveText(`AI Image Classifier: ${reason}`);
  await expect(npu.locator("[data-ml-fault]")).toHaveClass(/err/);

  // The run's next result clears it.
  await bridge.call("sim.node", { run_fault: { graph: "ml-classify-2", fault: null } });
  await expect(npu.locator("[data-ml-fault]")).toHaveCount(0, SETTLE);
});
