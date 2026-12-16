// The Cameras page on a board running Styx (the simulated Styx, atlas-sim-node `styx`): the camera list is Styx's own
// listing (`styx.cameras`), the page opens on its first camera, a control is set in Styx's one shape and read back,
// a camera without a processed stream refuses rotation in Styx's words, and Pause stops every moving figure. What
// the camera holds shows on each control; a set that fails says why on that control and the control returns to
// what the camera last confirmed (Raze #2, 2026-12-09: five exposure sets went unanswered while the slider stayed on
// the value sent).
import type { Page } from "@playwright/test";
import { DEMO, SETTLE, acted, demoSettled, expect, test } from "./bridge";

const BOARD = DEMO.running;

async function openCameras(page: Page, bridge: { call(name: string, args?: unknown): Promise<unknown> }) {
  await demoSettled(page);
  await bridge.call("sim.node", { styx: true });
  await acted(bridge as never, "board.open", BOARD.id, () =>
    page.locator("aside.side").getByText(BOARD.name, { exact: true }).click(),
  );
  await expect(page.locator("[data-board-heading]")).toHaveText(BOARD.name);
  await page.locator('[data-ws="pipelines"]').click();
  await expect(page.locator('[data-workspace="pipelines"]')).toBeVisible(SETTLE);
}

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test(`the camera list is Styx's, and a control is set and read back (${colorScheme})`, async ({ app, bridge }) => {
      await openCameras(app, bridge);
      const ws = app.locator('[data-workspace="pipelines"]');
      const picker = ws.locator("[data-camera-select]");
      // Styx's cameras, in its listing's order, named by their Styx ids; the workspace opens on the first.
      await expect(picker.locator("option")).toHaveText([/^lemnos:cam0/, /^lemnos:cam1/], SETTLE);
      await expect(picker).toHaveValue("topic:styx.lemnos:cam0.preview:preview");
      const img = ws.locator(".simple-video img.simple-img");
      await expect(img).toHaveAttribute("src", /^(?:http:\/\/127\.0\.0\.1:\d+\/mjpeg|data:image\/jpeg;base64,)/, SETTLE);
      await expect(picker.locator("option").first()).toHaveText("lemnos:cam0 · 160×120", SETTLE);
      // Latency from the preview's capture time (SPV1 v2).
      await expect(ws.locator("[data-stream-latency]")).toHaveText(/^latency \d+ ms$/, SETTLE);

      // A quarter turn, in Styx's shape; the workspace shows what Styx reads back, and the picture turns.
      const rotation = ws.getByLabel("Rotation", { exact: true });
      await expect(rotation).toBeVisible(SETTLE);
      await rotation.selectOption("90");
      await expect(picker.locator("option").first()).toHaveText("lemnos:cam0 · 120×160", SETTLE);
      await expect(rotation).toHaveValue("90");
      await ws.getByLabel("Colour Mode", { exact: true }).selectOption("mono");
      await expect(ws.getByLabel("Colour Mode", { exact: true })).toHaveValue("mono");
      await expect(ws.locator("[data-cam-fault]")).toHaveCount(0);

      // The second camera has no processed stream: rotation stays on the page and Styx's refusal is shown.
      await picker.selectOption("topic:styx.lemnos:cam1.preview:preview");
      await expect(ws.locator("[data-pipeline-simple-io]")).toContainText("lemnos:cam1");
      await ws.getByLabel("Rotation", { exact: true }).selectOption("90");
      await expect(ws.locator('[data-cam-fault="rotation"]')).toContainText(
        "camera lemnos:cam1 has no processed stream (isp is not set)",
        SETTLE,
      );
      // The camera never said a rotation, so the control is back on none ("—").
      await expect(ws.getByLabel("Rotation", { exact: true })).toHaveValue("");
    });

    // White balance and brightness as Raze #2's Styx gives them (2026-12-05): a temperature set from its slider
    // turns AWB off and the page shows that from the board's read; the Auto beside it gives AWB back. Brightness is a
    // number with no Auto (Styx marks it `auto: true`, and never answers an auto set on it), and "0.40" holds 0.4.
    test(`the WB slider turns AWB off, its Auto gives it back, and brightness has no Auto (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      await openCameras(app, bridge);
      const ws = app.locator('[data-workspace="pipelines"]');
      const side = ws.locator("[data-pipeline-simple-io]");
      const slider = (name: string) => side.getByRole("slider", { name, exact: true });
      const card = (name: string) => side.locator(".cam-ctl-range", { has: app.getByRole("slider", { name, exact: true }) });
      const awb = side.locator("label.cam-chk-lbl", { hasText: /Auto White Balance \(AWB\)/ }).locator("input");
      await expect(awb).toBeChecked(SETTLE);
      const temp = card("Colour Temperature");
      await expect(temp.locator(".cam-auto-pill")).toHaveText("Auto");

      const box = (await slider("Colour Temperature").boundingBox())!;
      await slider("Colour Temperature").click({ position: { x: Math.round(box.width * 0.3), y: Math.round(box.height / 2) } });
      await expect(temp.locator(".cam-auto-pill")).toHaveText("Manual", SETTLE);
      await expect(awb).not.toBeChecked(SETTLE);
      await expect(temp.locator(".sc-val")).toHaveText(/^\d+ K$/);

      await temp.locator(".cam-auto-pill").click();
      await expect(awb).toBeChecked(SETTLE);
      await expect(temp.locator(".cam-auto-pill")).toHaveText("Auto");

      const bright = card("Brightness");
      await expect(bright.locator(".cam-auto-pill")).toHaveCount(0);
      const bbox = (await slider("Brightness").boundingBox())!;
      await slider("Brightness").click({ position: { x: Math.round(bbox.width * 0.7), y: Math.round(bbox.height / 2) } });
      await expect(bright.locator(".sc-val")).toHaveText(/^0\.\d\d$/, SETTLE);
      await expect(ws.locator("[data-cam-fault]")).toHaveCount(0);
    });

    // Raze #2, 2026-12-09: exposure offered the sensor's whole 9..476067 us while 120 fps allows 9..8099; a set past
    // that hung the camera, and the next five sets each failed "the camera did not answer" while the slider stayed on
    // the value sent. Flicker was sent as "false". Here: the slider spans what the mode allows; a set the camera does
    // not answer says so on the control, which returns to what the camera last confirmed; flicker is one of its words.
    test(`exposure spans the mode, an unanswered set shows on the control and returns, flicker sends its words (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      await openCameras(app, bridge);
      const ws = app.locator('[data-workspace="pipelines"]');
      const side = ws.locator("[data-pipeline-simple-io]");
      const exposure = side.getByRole("slider", { name: "Exposure", exact: true });
      const card = side.locator(".cam-ctl-range", { has: app.getByRole("slider", { name: "Exposure", exact: true }) });
      await expect(exposure).toHaveAttribute("max", "8099", SETTLE);
      await expect(exposure).toHaveAttribute("min", "9");
      await expect(card.locator(".sc-val")).toHaveText("7500 us");

      const type = async (value: string) => {
        await card.locator(".sc-val").click();
        await card.locator(".sc-edit").fill(value);
        await card.locator(".sc-edit").press("Enter");
      };
      // Typed past the span, it is held to it before it is sent.
      await type("157709");
      await expect(side).toHaveAttribute("data-cam-sets-pending", "0", SETTLE);
      await expect(card.locator(".sc-val")).toHaveText("8099 us");
      await expect(ws.locator("[data-cam-fault]")).toHaveCount(0);

      await bridge.call("sim.node", { styx_fault: "silent" });
      await type("5000");
      const fault = ws.locator('[data-cam-fault="exposure"]');
      await expect(fault).toContainText("the camera did not answer", SETTLE);
      await expect(fault).toContainText("showing 8099, what the camera last confirmed");
      await expect(card.locator(".sc-val")).toHaveText("8099 us");

      await bridge.call("sim.node", { styx_fault: "refuse" });
      await type("4000");
      await expect(fault).toContainText("the camera refused the value", SETTLE);
      await expect(card.locator(".sc-val")).toHaveText("8099 us");

      // Answered again: the failure goes, and the control holds the new value (on the slider's 50 us steps from 9).
      await bridge.call("sim.node", { styx_fault: "none" });
      await type("5009");
      await expect(side).toHaveAttribute("data-cam-sets-pending", "0", SETTLE);
      await expect(fault).toHaveCount(0);
      await expect(card.locator(".sc-val")).toHaveText("5009 us");

      // Anti-Flicker: 4-way segmented selector (Auto | Off | 50 Hz | 60 Hz) sending Styx's words.
      await side.locator("summary", { hasText: "More camera settings" }).click();
      const flickerGroup = side.getByRole("radiogroup", { name: "Anti-Flicker" });
      await expect(flickerGroup.getByRole("button", { name: "Off", exact: true })).toHaveClass(/\bon\b/, SETTLE);
      const answered = () => expect(side).toHaveAttribute("data-cam-sets-pending", "0", SETTLE);
      await flickerGroup.getByRole("button", { name: "50 Hz", exact: true }).click();
      await answered();
      await expect(flickerGroup.getByRole("button", { name: "50 Hz", exact: true })).toHaveClass(/\bon\b/);
      await expect(ws.locator('[data-cam-fault="flicker"]')).toHaveCount(0);
      // Its reset sends the default, the flag false, as `off` (Atlas sent "false" on 2026-12-09, refused).
      await side.getByRole("button", { name: "Reset Anti-Flicker to default" }).click();
      await answered();
      await expect(flickerGroup.getByRole("button", { name: "Off", exact: true })).toHaveClass(/\bon\b/);
      await expect(ws.locator('[data-cam-fault="flicker"]')).toHaveCount(0);
    });

    test(`Pause stops the picture and every moving figure (${colorScheme})`, async ({ app, bridge }) => {
      await openCameras(app, bridge);
      const ws = app.locator('[data-workspace="pipelines"]');
      await expect(ws.locator("[data-stream-latency]")).toHaveText(/^latency \d+ ms$/, SETTLE);
      await ws.locator("[data-stream-pause]").click();
      await expect(ws.locator("[data-stream-fps]")).toHaveText("Paused");
      await expect(ws.locator("[data-stream-latency]")).toHaveText("latency — ms");
      await ws.locator("[data-stream-pause]").click();
      await expect(ws.locator("[data-stream-latency]")).toHaveText(/^latency \d+ ms$/, SETTLE);
    });
  });
}

// 2026-12-09, Raze #2: the 3D field page asked `board.camera.calibration.get` (no such call) and
// `board.camera.mount.get` with a preview topic for a camera, each about once a second, each failing. Each camera's
// calibration (`board.calibration.get`) and mount are read once per set of cameras, with its Styx id.
test("the 3D field reads each camera's calibration and mount once, by its Styx id", async ({ app, bridge }) => {
  const asked: { name: string; camera: string }[] = [];
  app.on("request", (request) => {
    if (request.method() !== "POST" || !request.url().endsWith("/call")) return;
    const body = request.postDataJSON() as { name?: string; args?: { camera?: string } | null } | null;
    const name = body?.name ?? "";
    if (name.startsWith("board.camera.") || name === "board.calibration.get") {
      asked.push({ name, camera: String(body?.args?.camera ?? "") });
    }
  });
  await openCameras(app, bridge);
  await app.locator('[data-ws="results"]').click();
  await expect(app.locator('[data-workspace="results"]')).toBeVisible(SETTLE);
  await expect(app.locator('[data-workspace="field"]')).toBeVisible(SETTLE);
  // Both of the simulated board's cameras read (a snapshot after the first left the second's read to come inside
  // the hold below on a loaded runner: ddff70cc, CI).
  await expect
    .poll(() => new Set(asked.filter((a) => a.name === "board.calibration.get").map((a) => a.camera)).size, SETTLE)
    .toBe(2);
  await expect
    .poll(() => new Set(asked.filter((a) => a.name === "board.camera.mount.get").map((a) => a.camera)).size, SETTLE)
    .toBe(2);
  // The board's camera listing is read again every second; six of those pass, and nothing is asked again. Judged by
  // repeats, not by the page's count of calls: another page's first read of a camera, late on a slow runner, is not
  // the 3D field asking again.
  const seen = asked.length;
  await app.waitForTimeout(6_000);
  const again = asked.filter((a, i) => i >= seen && asked.slice(0, i).some((b) => b.name === a.name && b.camera === a.camera));
  expect(again, JSON.stringify(asked)).toEqual([]);
  expect(asked.filter((a) => a.name === "board.camera.calibration.get")).toEqual([]);
  expect(asked.filter((a) => a.camera.startsWith("topic:"))).toEqual([]);
});

// Styx declares gain in "milli", thousandths of unity gain (styx native-controls: 1000 is 1.0×). The control shows
// the gain a user means, 1.00× to 16.00×, never the word "milli", and sends it in the camera's own unit.
test("gain is shown as a multiple, 1.00× to 16.00×, and sent in thousandths", async ({ app, bridge }) => {
  await openCameras(app, bridge);
  const ws = app.locator('[data-workspace="pipelines"]');
  const side = ws.locator("[data-pipeline-simple-io]");
  const gain = side.locator('[data-cam-control="gain"]');
  await expect(gain.locator(".sc-val")).toHaveText("1.00×", SETTLE);
  await expect(gain.locator(".sc-bounds")).toHaveText(/^\s*1\.00×\s*16\.00×\s*$/);
  await expect(side).not.toContainText("milli");
  await gain.locator(".sc-val").click();
  await gain.locator(".sc-edit").fill("1.5");
  await gain.locator(".sc-edit").press("Enter");
  // What the camera holds, read back: 1500 thousandths, shown as 1.50×.
  await expect(gain.locator(".sc-val")).toHaveText("1.50×", SETTLE);
  await expect(ws.locator("[data-cam-fault]")).toHaveCount(0);
});
