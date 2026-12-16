import { DEMO, SETTLE, SIZES, demoSettled, expect, expectNoOverflow, test } from "./bridge";

test("bootloader shows the six engine steps and no fabricated progress", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.bootRom.name, { exact: true }).click();
  await expect(app.locator("header.top h1")).toHaveText("Flash & Update");

  await expect(app.locator("[data-stage]")).toHaveText([
    /Check file/, /USB device/, /Startup/, /Connect/, /Write & verify/, /First boot/,
  ]);
  await expect(app.locator("[data-stage-track] .spin, [data-stage-track] .pulse, [role=progressbar]")).toHaveCount(0);
  // GitHub Releases tab shows simulated release with Update available badge & changelog.
  // A board in its boot ROM runs no version, so none is newer than it; one that runs one has an update.
  await expect(app.locator("[data-update-badge]")).toHaveCount(0);
  await app.getByLabel("Target device").selectOption(DEMO.running.id);
  await expect(app.locator("[data-update-badge]")).toContainText("Update available", SETTLE);
  await expect(app.locator("[data-release]").first()).toContainText("Board OS 2026.1.0");
  await app.locator("[data-download-asset]").first().click();
  await expect(app.locator("[data-download-msg]")).toContainText("Downloaded", SETTLE);

  // Switch to Local file tab cleanly.
  await app.locator('[data-tab="local"]').click();
  await expect(app.locator("[data-pick-local]")).toBeVisible();
});

test("Boot-ROM board can load a local image and start flashing through the flash flow", async ({ app, bridge }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.bootRom.name, { exact: true }).click();
  await expect(app.locator("header.top h1")).toHaveText("Flash & Update");

  await app.locator('[data-tab="local"]').click();
  await bridge.call("sim.pick_image", {});
  await app.locator("[data-pick-local]").click();
  await expect(app.locator("[data-picked-image]")).toContainText("example-board", SETTLE);
});

test("dropping an image opens Local file and waits for Flash", async ({ app, bridge }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.bootRom.name, { exact: true }).click();
  await expect(app.locator("[data-download-asset]").first()).toBeVisible(SETTLE);
  await bridge.call("sim.pick_image", { name: "first.flash" });
  await bridge.call("sim.pick_image", { name: "second.flash" });
  await bridge.call("sim.drop_files", {});
  await expect(app.locator("[data-drop-error]")).toContainText("one file");
  await bridge.call("sim.pick_image", { name: "other.txt" });
  await bridge.call("sim.drop_files", {});
  await expect(app.locator("[data-drop-error]")).toContainText(".flash");
  await bridge.call("sim.pick_image", { name: "Local camera 1.flash" });
  await bridge.call("sim.drop_files", {});
  await expect(app.locator("[data-picked-image]")).toContainText("example-board", SETTLE);
  await expect(app.locator("[data-picked-image]")).toContainText("Local camera 1.flash");
  await expect(app.locator("[data-flash-start]")).toBeEnabled();
  await expect(app.locator("[data-drop-error]")).toHaveCount(0);
  await bridge.call("sim.pick_image", { name: "bad.img", broken: true });
  await bridge.call("sim.drop_files", {});
  await expect(app.locator("[data-picked-image]")).toContainText("Refused", SETTLE);
  await expect(app.locator("[data-flash-start]")).toHaveCount(0);
});

for (const size of SIZES) {
  test(`flash & update screen does not overflow at ${size.width}x${size.height}`, async ({ app, bridge }) => {
    await app.setViewportSize(size);
    await demoSettled(app);
    await app.locator("aside.side").getByText(DEMO.bootRom.name, { exact: true }).click();
    await expect(app.locator("[data-stage-track]")).toBeVisible();
    await expectNoOverflow(app);
    await bridge.call("sim.pick_image", { name: "camera-2026.1.0-dev.2193-current.img" });
    await bridge.call("sim.drop_files", {});
    await expect(app.locator("[data-flash-start]")).toBeEnabled(SETTLE);
    await expectNoOverflow(app);
  });
}

test("a stalled loader explains why, pauses and resumes without an animated bar", async ({ app, bridge }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.bootRom.name, { exact: true }).click();
  await expect(app.locator("[data-stage-track]")).toBeVisible();
  await bridge.call("sim.rom", { silent: 400 });
  await bridge.call("sim.pick_image", {});
  await bridge.call("sim.drop_files", {});
  await app.locator("[data-flash-start]").click();
  const loader = app.locator('[data-stage="loader"]');
  await expect(loader).toHaveAttribute("data-stage-state", "retrying", SETTLE);
  await expect(app.locator("[data-flash-error]")).not.toBeEmpty();
  await expect(app.locator("[data-flash-log]")).toContainText("try ");
  await expect(app.getByRole("progressbar")).toHaveCount(0);
  await app.getByRole("button", { name: "Pause retries" }).click();
  await expect(loader).toHaveAttribute("data-stage-state", "stopped", SETTLE);
  await expect(app.locator("[data-flash-title]")).toContainText("paused");
  await bridge.call("sim.rom", { fresh: true });
  await app.getByRole("button", { name: "Resume" }).click();
  await expect(app.locator('[data-stage="flasher"]')).toHaveAttribute("data-stage-state", "refused", SETTLE);
  await expect(app.locator("[data-flash-title]")).toContainText("action needed");
  await app.getByRole("button", { name: "Cancel flash" }).click();
  await expect(app.locator("[data-flash-title]")).toHaveText("Flash cancelled", SETTLE);
  await app.getByRole("button", { name: "Clear", exact: true }).click();
  await expect(app.locator("[data-flash-status]")).toHaveCount(0);
});

for (const size of SIZES) {
  test(`verified write waits for its own board to boot at ${size.width}x${size.height}`, async ({ app, bridge }) => {
    await app.setViewportSize(size);
    await demoSettled(app);
    await app.locator("aside.side").getByText(DEMO.bootRom.name, { exact: true }).click();
    const board = "rpi:SIMRPI2712A1";
    await bridge.call("sim.gadget", { plug: true, mode: "lemnos", hold_phase: "writing", stays_down: true });
    const target = app.getByLabel("Target device", { exact: true });
    await target.selectOption(board, SETTLE);
    await bridge.call("sim.pick_image", {});
    await bridge.call("sim.drop_files", {});
    await app.locator("[data-flash-start]").click();
    const progress = app.getByRole("progressbar");
    await expect(progress).toHaveAttribute("data-phase", "writing", SETTLE);
    await expect(progress).toHaveCSS("animation-name", "none");
    const writeBox = await progress.boundingBox();
    await expect(app.locator('[data-stage][aria-current="step"]')).toHaveCount(1);
    await expect(app.locator("[data-flash-title]")).toHaveText("Writing image");
    await expectNoOverflow(app);
    await bridge.call("sim.gadget", { hold_phase: "verifying" });
    await expect(progress).toHaveAttribute("data-phase", "verifying", SETTLE);
    await expect(progress).toHaveAttribute("aria-valuenow", "50");
    expect((await progress.boundingBox())!.y).toBeGreaterThan(writeBox!.y);
    await expect(app.locator("[data-flash-status]")).toContainText("Complete");
    await expect(app.locator("[data-flash-title]")).toHaveText("Verifying stored data");
    await bridge.call("sim.gadget", { hold_phase: "" });
    await expect(app.locator("[data-boot-wait]")).toContainText("slot", SETTLE);
    await expect(app.locator("[data-boot-wait]")).not.toContainText("bootloader mode");
    await expect(target).toHaveValue(board);
    await expect(target).toBeDisabled();
    await expect(progress).toHaveCount(0);
    await expect(app.locator("[data-verified]")).toContainText("read back and checked");
    await expect(app.locator("[data-flash-log]")).toContainText("reading the image back");
    await expect(app.getByRole("button", { name: "Stop waiting" })).toBeVisible();
    await expectNoOverflow(app);
    await bridge.call("sim.gadget", { stays_down: false });
    await expect(app.locator("[data-flash-title]")).toHaveText("Flash complete", SETTLE);
    await expect(app.locator('[data-stage-state="done"]')).toHaveCount(6);
    await expect(app.locator("[data-flash-log]")).toContainText("boot complete");
    await expectNoOverflow(app);
  });
}

test("a board that returns to the bootloader keeps the verified write and can stop waiting", async ({ app, bridge }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.bootRom.name, { exact: true }).click();
  await bridge.call("sim.gadget", { plug: true, mode: "lemnos", stays_down: true });
  const target = app.getByLabel("Target device", { exact: true });
  await target.selectOption("rpi:SIMRPI2712A1", SETTLE);
  await bridge.call("sim.pick_image", {});
  await bridge.call("sim.drop_files", {});
  await app.locator("[data-flash-start]").click();
  await expect(app.locator("[data-boot-wait]")).toContainText("report slot", SETTLE);
  await bridge.call("sim.gadget", { plug: true });
  await expect(app.locator("[data-boot-wait]")).toContainText("bootloader mode", SETTLE);
  await expect(app.locator("[data-verified]")).toBeVisible();
  await app.getByRole("button", { name: "Stop waiting" }).click();
  await expect(app.locator("[data-flash-title]")).toHaveText("Boot check cancelled", SETTLE);
  await expect(app.locator("[data-verified]")).toBeVisible();
  await expect(app.locator("[data-flash-log]").getByText(/streaming .* to /)).toHaveCount(1);
});

test("two matching bootloaders stay distinct through startup, a missing link and a restart", async ({ app, bridge }) => {
  await app.setViewportSize({ width: 1024, height: 680 });
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.bootRom.name, { exact: true }).click();
  await bridge.call("sim.gadget", { plug: true, sibling: true, mode: "lemnos", hold_phase: "startup" });
  const board = "rpi:SIMRPI2712A1";
  const other = "rpi:SIMRPI2712B2";
  const target = app.getByLabel("Target device", { exact: true });
  await expect(target.locator(`option[value="${board}"]`)).toContainText("SIMRPI2712A1 · USB 1-4", SETTLE);
  await expect(target.locator(`option[value="${other}"]`)).toContainText("SIMRPI2712B2 · USB 1-5", SETTLE);
  await expect(app.locator(`[data-dev-nav="${other}"]`)).toContainText("SIMRPI2712B2", SETTLE);
  await target.selectOption(board);
  await expect(app.locator(`[data-dev-nav="${board}"]`)).toHaveClass(/\bon\b/, SETTLE);
  await app.locator(`[data-dev-nav="${other}"]`).click();
  await expect(target).toHaveValue(other, SETTLE);
  await target.selectOption(board);
  await expect(target).toHaveValue(board, SETTLE);
  await bridge.call("sim.pick_image", {});
  await bridge.call("sim.drop_files", {});
  await app.locator("[data-flash-start]").click();
  const title = app.locator("[data-flash-title]");
  const pending = app.locator("[data-image-pending]");
  const progress = app.getByRole("progressbar");
  await expect(title).toHaveText("Starting the temporary flasher", SETTLE);
  await expect(app.locator("[data-flash-log]")).toContainText("file check complete");
  await expect(app.locator("[data-flash-log]")).not.toContainText("image complete");
  await expect(pending).toBeVisible();
  await expect(progress).toHaveCount(0);
  await expect(app.locator('[data-stage="write"]')).toHaveAttribute("data-stage-state", "pending");
  await app.clock.setFixedTime(new Date(Date.now() + 60_000));
  await expect(app.locator("[data-usb-recovery]")).toContainText("DC disconnected", SETTLE);
  await expectNoOverflow(app);

  await bridge.call("sim.gadget", { hold_phase: "connect" });
  await expect(app.locator("[data-flash-error]")).toContainText("USB 1-4 has no network interface", SETTLE);
  await app.getByRole("button", { name: "Pause retries" }).click();
  await expect(title).toContainText("paused", SETTLE);
  await expect(pending).toBeVisible();
  await expect(target).toHaveValue(board);
  await expect(target).toBeDisabled();
  await expect(progress).toHaveCount(0);
  await expect(app.getByRole("button", { name: "Restart flasher" })).toHaveCount(0);
  await bridge.call("sim.gadget", { plug: true, hold_phase: "writing" });
  await expect(title).toHaveText("USB bootloader detected again", SETTLE);
  await app.getByRole("button", { name: "Restart flasher" }).click();
  await expect(progress).toHaveAttribute("data-phase", "writing", SETTLE);
  await expect(pending).toHaveCount(0);
  await expect(target).toHaveValue(board);
  await expect(app.locator("[data-flash-log]").getByText(/streaming .* to /)).toHaveCount(1);
  await expectNoOverflow(app);
  await bridge.call("sim.gadget", { hold_phase: "" });
  await expect(title).toHaveText("Flash complete", SETTLE);
  await expect(target.locator(`option[value="${other}"]`)).toHaveCount(1);
});

test("a power cycle during connect resumes the selected board once without a restart click", async ({ app, bridge }) => {
  await app.setViewportSize({ width: 1024, height: 680 });
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.bootRom.name, { exact: true }).click();
  await bridge.call("sim.gadget", { plug: true, sibling: true, mode: "lemnos", hold_phase: "connect" });
  const target = app.getByLabel("Target device", { exact: true });
  await target.selectOption("rpi:SIMRPI2712A1", SETTLE);
  await bridge.call("sim.pick_image", {});
  await bridge.call("sim.drop_files", {});
  await app.locator("[data-flash-start]").click();
  await expect(app.locator('[data-stage="flasher"]')).toHaveAttribute("data-stage-state", "retrying", SETTLE);
  const help = app.locator("[data-usb-recovery]");
  await expect(help).toHaveCount(0);
  await app.clock.setFixedTime(new Date(Date.now() + 60_000));
  await expect(help).toContainText("external power from rpi:SIMRPI2712A1 only", SETTLE);
  await expect(help).toContainText("USB 1-4");
  await expect(app.getByRole("progressbar")).toHaveCount(0);
  await expectNoOverflow(app);
  await bridge.call("sim.gadget", { plug: true, hold_phase: "writing" });
  await expect(app.getByRole("progressbar")).toHaveAttribute("data-phase", "writing", SETTLE);
  await expect(help).toHaveCount(0);
  await expect(target).toHaveValue("rpi:SIMRPI2712A1");
  const log = app.locator("[data-flash-log]");
  await expect(log.getByText(/Restarting the temporary flasher/)).toHaveCount(1);
  await expect(log.getByText(/streaming .* to /)).toHaveCount(1);
  await bridge.call("sim.gadget", { hold_phase: "" });
  await expect(app.locator("[data-flash-title]")).toHaveText("Flash complete", SETTLE);
  await expect(target.locator('option[value="rpi:SIMRPI2712B2"]')).toHaveCount(1);
});

test("Flash & Update requires a selection and is searchable from Quick Jump", async ({ app }) => {
  await demoSettled(app);
  await app.locator(".side-tools").getByRole("link", { name: "Flash & Update" }).click();
  await expect(app.getByLabel("Target device", { exact: true })).toHaveValue("");
  await expect(app.locator("[data-stage-track]")).toHaveCount(0);
  await expect(app.locator("[data-flash-start]")).toHaveCount(0);
  await app.locator("[data-overview-nav]").click();
  await app.keyboard.press("Control+k");
  const palette = app.locator("[data-command-palette]");
  await palette.locator("input").fill("flasher");
  await palette.getByText("Flash & Update", { exact: true }).click();
  await expect(app.locator("header.top h1")).toHaveText("Flash & Update");
});

test("return to the same flash while the target is absent and another camera reconnects", async ({ app, bridge }) => {
  await app.setViewportSize(SIZES[0]);
  await demoSettled(app);
  const tool = app.locator('.side-tools a[href="#/flash"]');
  await tool.click();
  await bridge.call("sim.gadget", { plug: true, sibling: true, mode: "lemnos", hold_phase: "writing" });
  const target = app.getByLabel("Target device", { exact: true });
  const board = "rpi:SIMRPI2712A1";
  const sibling = "rpi:SIMRPI2712B2";
  await target.selectOption(board, SETTLE);
  await bridge.call("sim.pick_image", {});
  await bridge.call("sim.drop_files", {});
  await app.locator("[data-flash-start]").click();
  const progress = app.getByRole("progressbar");
  await expect(progress).toHaveAttribute("data-phase", "writing", SETTLE);
  await app.locator("[data-overview-nav]").click();
  await expect(app.locator(`[data-dev-nav="${board}"]`)).toHaveCount(0, SETTLE);
  await expect(app.locator(`[data-dev-nav="${sibling}"]`)).toBeVisible();
  await expect(tool).toContainText("Active");
  await expect(tool).toHaveAccessibleName("Flash & Update · Active");
  await bridge.call("sim.set_online", { id: DEMO.recovery.id, online: false });
  await app.getByRole("button", { name: "Toggle sidebar" }).click();
  await tool.click();
  await expect(progress).toHaveAttribute("data-phase", "writing", SETTLE);
  await expect(target).toHaveValue(board);
  await expect(target).toBeDisabled();
  await expect(app.locator("[data-flash-peer]")).toContainText(DEMO.recovery.name, SETTLE);
  await expectNoOverflow(app);
  await bridge.call("sim.set_online", { id: DEMO.recovery.id, online: true });
  await expect(app.locator("[data-flash-peer]")).toHaveCount(0, SETTLE);
  await app.locator("[data-overview-nav]").click();
  await bridge.call("sim.gadget", { hold_phase: "" });
  await tool.click();
  await expect(app.locator("[data-flash-title]")).toHaveText("Flash complete", SETTLE);
  await expect(app.locator("[data-flash-log]").getByText(/streaming .* to /)).toHaveCount(1);
  await expect(target).toHaveValue(board);
  await expect(target.locator(`option[value="${sibling}"]`)).toHaveCount(1);
});

test.describe("unplugged", () => {
  test.use({ scene: "empty" });
  test("the flasher can be opened before plugging anything in", async ({ app }) => {
    await app.locator('.side-tools a[href="#/flash"]').click();
    await expect(app.getByLabel("Target device", { exact: true })).toContainText("No board connected", SETTLE);
    await expect(app.locator("[data-stage-track]")).toHaveCount(0);
    await expect(app.locator("[data-flash-start]")).toHaveCount(0);
  });
});

test("a release download cannot follow the selector to a different camera", async ({ app }) => {
  await demoSettled(app);
  await app.locator('.side-tools a[href="#/flash"]').click();
  const target = app.getByLabel("Target device", { exact: true });
  await target.selectOption(DEMO.running.id, SETTLE);
  let release!: () => void;
  const hold = new Promise<void>((resolve) => { release = resolve; });
  let pending = false;
  const installs: string[] = [];
  await app.route("**/call", async (route) => {
    const { name, args } = route.request().postDataJSON();
    if (name === "board.slots.install") installs.push(args.id);
    if (name === "flash.download_release") {
      pending = true;
      await hold;
    }
    await route.continue();
  });
  try {
    await app.locator("[data-download-asset]").first().click();
    await expect.poll(() => pending).toBe(true);
    await target.selectOption(DEMO.recovery.id);
    await expect(target).toHaveValue(DEMO.recovery.id);
  } finally {
    release();
  }
  await expect(app.getByText(/Target changed while downloading/)).toBeVisible(SETTLE);
  expect(installs).toEqual([]);
});
