// F5, the flash flow: real pointer clicks against the real core. A board in its boot ROM is flashed by the flash
// flow (crates/core/flash-flow), the engine `atlas flash` runs too. The Rockchip board is the simulated one behind
// the real boot ROM driver and the real loader (atlas-rockchip); this build has no storage gadget for it, so its
// flash is refused at step 4 in words. The gadget board is a simulated Raspberry Pi behind the real boot ROM driver
// (atlas-rpi), flashed through the real gadget seams (atlas-gadget-flash) and the real write and whole read-back
// (atlas-disk) on a simulated disk. The card is the simulated one behind the real disk driver and write pipeline.
// The harness calls the core only to change the simulated world: to queue the file the person will choose, to make
// a board silent, spoil a read-back or keep a board down, to hold or pull the card.
import type { Page } from "@playwright/test";
import { DEMO, SETTLE, SETTLE_MS, SIZES, capMs, demoSettled, expect, expectNoOverflow, test, type Bridge } from "./bridge";
import { LOAD_FACTOR } from "./load";

const step = (page: Page, key: string) => page.locator(`[data-step="${key}"]`);
const flashButton = (page: Page) => page.getByRole("button", { name: "Flash", exact: true });
/** The simulated gadget board, as the boot ROM driver names it. */
const GADGET = { name: "Raspberry Pi 5", id: "rpi:SIMRPI2712A1" };

async function openFlash(page: Page) {
  await demoSettled(page);
  await page.locator(".tr.dev", { hasText: DEMO.bootRom.name }).getByRole("button", { name: "Flash" }).click();
  await expect(page.locator("header.top h1")).toHaveText("Flash a board");
  await expect(page.locator('[data-panel="board"] .chip.acc')).toHaveText("found in boot ROM");
}

/** Plugs the Raspberry Pi boot ROM board in, and opens its flash page with an image chosen. */
async function openGadget(
  page: Page,
  bridge: Bridge,
  faults: { mode?: "gadget" | "lemnos"; spoil?: number; stays_down?: boolean; wrong_serial?: string } = {},
) {
  await demoSettled(page);
  await bridge.call("sim.gadget", { plug: true, mode: "gadget", ...faults });
  await page.locator(".tr.dev", { hasText: GADGET.name }).getByRole("button", { name: "Flash" }).click();
  await expect(page.locator("header.top h1")).toHaveText("Flash a board");
  await expect(page.locator('[data-panel="board"] .chip.acc')).toHaveText("found in boot ROM");
  await expect(page.locator("header.top .chip.neu")).toHaveText(GADGET.name);
  await chooseImage(page, bridge);
}

async function chooseImage(page: Page, bridge: Bridge) {
  await bridge.call("sim.pick_image", {});
  await page.getByRole("button", { name: "Choose image…" }).click();
  await expect(page.locator('[data-panel="image"]')).toHaveAttribute("data-image", "ready");
}

type Step = { key: string; state: string; attempt?: number; error?: string; retry_in_ms?: number; retry_at_ms?: number };
type FlashRun = {
  status: string;
  flow_started_ms: number;
  cut_short_ms: number | null;
  ended_ms: number | null;
  retried: boolean;
  flow: { steps: Step[]; log: { text: string }[] } | null;
  log: { text: string }[];
};
const flashRun = async (bridge: Bridge) => ((await bridge.call("snapshot")) as { topics: { flash: { run: FlashRun } } }).topics.flash.run;
/** A run's statuses once it has ended, however it ended. */
const ENDED = ["booted", "failed", "refused", "cancelled", "interrupted", "unknown"];
const flowStep = async (bridge: Bridge, key: string) => (await flashRun(bridge)).flow?.steps.find((s) => s.key === key);

test("a Rockchip board: the image is chosen, the loader runs, and the flash is refused at step 4 in words", async ({ app, bridge }) => {
  await openFlash(app);
  await expect(app.locator("header.top .chip.acc")).toHaveText("Rockchip maskrom");
  await expect(app.locator("header.top .chip.neu")).toHaveText(DEMO.bootRom.name);
  // Nothing can be sent before an image is chosen: the button is not there.
  await expect(step(app, "image")).toHaveAttribute("data-state", "cur");
  await expect(step(app, "board")).toHaveAttribute("data-state", "done");
  await expect(step(app, "loader")).toHaveAttribute("data-state", "pend");
  await expect(flashButton(app)).toHaveCount(0);
  // Before anything runs, the page says this build has nothing past the loader for this family.
  await expect(app.locator("[data-flasher]")).toHaveText("none in this build for this family");
  await expect(step(app, "flasher").locator(".sd")).toHaveText("none in this build for this family");

  await chooseImage(app, bridge);
  await expect(step(app, "image")).toHaveAttribute("data-state", "done");
  await expect(step(app, "image").locator(".sd")).toHaveText("demo-os-2026.11.2.img · 1.6 MB");
  const image = app.locator('[data-panel="image"] dl');
  await expect(image).toContainText("example-board");
  // The slot is read out of the image by the same reader an install uses.
  await expect(image.locator("[data-built-for]")).toHaveText("example-board · slots alpha, beta");
  await expect(image).toContainText("1.6 MB file, 1.6 MB written");
  await expect(image).toContainText("not checked (security is off)");
  await expect(step(app, "loader")).toHaveAttribute("data-state", "cur");
  await expect(step(app, "loader").locator(".sd")).toHaveText("ready to send");

  await flashButton(app).click();
  await bridge.ready({ flash: { step: "flasher" } });
  await expect(step(app, "loader")).toHaveAttribute("data-state", "done");
  await expect(step(app, "loader").locator(".sd")).toContainText("the board answers in loader mode");
  // Step 4 is refused in words and waits for the person; nothing after it is drawn as done.
  const failure = app.locator('[data-panel="failure"]');
  await expect(failure).toHaveAttribute("data-status", "refused");
  await expect(failure).toHaveAttribute("data-failed-step", "flasher");
  await expect(failure.locator(".ph h2")).toHaveText("Flasher refused");
  await expect(step(app, "flasher")).toHaveAttribute("data-state", "fail");
  await expect(failure.locator("[data-last-error]")).toHaveText(
    "this build has no storage gadget or flasher image for a Rockchip maskrom; the loader ran in RAM and nothing was written",
  );
  await expect(failure.locator('[data-note="failure"]')).toContainText("Nothing was written");
  await expect(failure.locator("dl")).toContainText("not until you press Retry");
  await expect(app.locator('[data-flash-chip="failed"]')).toHaveText("failed at flasher");
  for (const later of ["write", "boot"]) {
    await expect(step(app, later)).toHaveAttribute("data-state", "pend");
    await expect(step(app, later).locator(".sd")).toHaveText("not started");
  }
  await expect(app.locator('[data-panel="log"]')).toContainText("the usbplug answers");

  await app.getByRole("button", { name: "Cancel" }).click();
  await bridge.ready({ flash: { status: ["cancelled"] } });
  await expect(failure).toHaveCount(0);
  await expect(step(app, "flasher").locator(".sd")).toHaveText("cancelled here");
  await expect(app.locator('[data-panel="recent"] .tr').first()).toContainText(DEMO.bootRom.name);
  await expect(app.locator('[data-panel="recent"] .chip').first()).toHaveText("cancelled");
  await app.getByRole("button", { name: "Clear" }).click();
  await expect(app.locator('[data-panel="sent"]')).toContainText("Nothing has been sent yet.");
});

test("a gadget board: booted, written, read back whole, restarted, and its first boot runs the slot", async ({ app, bridge }) => {
  await openGadget(app, bridge);
  await expect(app.locator("[data-flasher]")).toContainText("the storage gadget");
  await flashButton(app).click();
  await bridge.ready({ flash: { step: "boot", status: ENDED } });
  await expect(step(app, "boot")).toHaveAttribute("data-state", "done");
  for (const key of ["image", "board", "loader", "flasher", "write", "boot"]) await expect(step(app, key)).toHaveAttribute("data-state", "done");
  await expect(step(app, "write").locator(".sd")).toContainText("read back and checked");
  await expect(step(app, "boot").locator(".sd")).toHaveText("the board answers running alpha");
  await expect(app.locator('[data-flash-chip="booted"]')).toHaveText("runs alpha");
  // The board left its boot ROM for the flash; the page still says which board it was.
  await expect(app.locator('[data-panel="board"] [data-board]')).toHaveAttribute("data-board", "away");
  await expect(app.locator('[data-note="limit"]')).toContainText("Flashed: the board answers running alpha");
  await expect(app.locator("[data-written]")).toContainText("read back whole");
  const sent = app.locator('[data-panel="sent"]');
  await expect(sent).toContainText("read back whole from the medium");
  await expect(sent).toContainText("restarts into its storage");
  await expect(app.locator('[data-panel="recent"] .chip').first()).toHaveText("flashed");
  await expect(app.locator('[data-panel="failure"]')).toHaveCount(0);
});

test("a read-back that does not match is shown on the write step, and Retry writes it all again", async ({ app, bridge }) => {
  await openGadget(app, bridge, { spoil: 1 });
  await flashButton(app).click();
  const failure = app.locator('[data-panel="failure"]');
  await bridge.ready({ flash: { step: "write" } });
  await expect(failure).toHaveAttribute("data-failed-step", "write");
  await expect(failure).toHaveAttribute("data-status", "refused");
  await expect(failure.locator(".ph h2")).toHaveText("Write refused");
  await expect(step(app, "write")).toHaveAttribute("data-state", "fail");
  await expect(step(app, "write").locator(".sd")).toContainText("READ-BACK MISMATCH");
  await expect(failure.locator("[data-last-error]")).toContainText("READ-BACK MISMATCH");
  await expect(failure.locator('[data-note="failure"]')).toContainText("Retry writes all of it again");
  await expect(app.locator('[data-flash-chip="failed"]')).toHaveText("failed at write");
  // Nothing after the write ran.
  await expect(step(app, "boot")).toHaveAttribute("data-state", "pend");
  const writes = (run: FlashRun) => (run.flow?.log ?? []).filter((line) => /^write: done, /.test(line.text)).length;
  expect(writes(await flashRun(bridge))).toBe(1);

  await failure.getByRole("button", { name: "Retry", exact: true }).click();
  await bridge.ready({ flash: { step: "boot", status: ENDED } });
  await expect(step(app, "boot")).toHaveAttribute("data-state", "done");
  await expect(step(app, "write")).toHaveAttribute("data-state", "done");
  // The retry wrote the whole image again, and its read-back matched.
  const run = await flashRun(bridge);
  expect(writes(run)).toBe(2);
  expect(run.retried).toBe(true);
  await expect(app.locator('[data-panel="recent"] .chip').first()).toHaveText("retried");
});

test("a Lemnos D6 flasher board: manifest and image streamed via system.flash/1, verified, restarted, and first boot runs the slot", async ({ app, bridge }) => {
  await openGadget(app, bridge, { mode: "lemnos" });
  await expect(app.locator("[data-loader]")).toContainText("Lemnos RAM flasher boot set");
  await expect(app.locator("[data-flasher]")).toContainText("Lemnos system.flash/1 over Orion");
  await expect(app.locator('[data-note="limit"]')).toContainText("Lemnos RAM flasher");
  await flashButton(app).click();
  await bridge.ready({ flash: { step: "boot", status: ENDED } });
  for (const key of ["image", "board", "loader", "flasher", "write", "boot"]) {
    await expect(step(app, key)).toHaveAttribute("data-state", "done");
  }
  await expect(step(app, "write").locator(".sd")).toContainText("read back and checked");
  await expect(step(app, "boot").locator(".sd")).toHaveText("the board answers running alpha");
  await expect(app.locator('[data-flash-chip="booted"]')).toHaveText("runs alpha");
  await expect(app.locator('[data-note="limit"]')).toContainText("Flashed: the board answers running alpha");
  const sent = app.locator('[data-panel="sent"]');
  await expect(sent).toContainText("sending the manifest to lemnos/flash/image.img.json");
  await expect(sent).toContainText("the board read back");
  await expect(app.locator('[data-panel="recent"] .chip').first()).toHaveText("flashed");
  await expect(app.locator('[data-panel="failure"]')).toHaveCount(0);
});

test("a Lemnos D6 verify mismatch is refused at write, and Retry writes and verifies again", async ({ app, bridge }) => {
  await openGadget(app, bridge, { mode: "lemnos", spoil: 1 });
  await flashButton(app).click();
  const failure = app.locator('[data-panel="failure"]');
  await bridge.ready({ flash: { step: "write" } });
  await expect(failure).toHaveAttribute("data-failed-step", "write");
  await expect(failure).toHaveAttribute("data-status", "refused");
  await expect(failure.locator(".ph h2")).toHaveText("Write refused");
  await expect(failure.locator("[data-last-error]")).toContainText("so the write does not match");
  await expect(step(app, "boot")).toHaveAttribute("data-state", "pend");

  await failure.getByRole("button", { name: "Retry", exact: true }).click();
  await bridge.ready({ flash: { step: "boot", status: ENDED } });
  await expect(step(app, "boot")).toHaveAttribute("data-state", "done");
  await expect(app.locator('[data-flash-chip="booted"]')).toHaveText("runs alpha");
  await expect(app.locator('[data-panel="recent"] .chip').first()).toHaveText("retried");
});

test("a Lemnos D6 flasher answering for another board is refused at step 4 before anything is written", async ({ app, bridge }) => {
  await openGadget(app, bridge, { mode: "lemnos", wrong_serial: "deadbeef12345678" });
  await flashButton(app).click();
  const failure = app.locator('[data-panel="failure"]');
  await bridge.ready({ flash: { step: "flasher" } });
  await expect(failure).toHaveAttribute("data-failed-step", "flasher");
  await expect(failure).toHaveAttribute("data-status", "refused");
  await expect(failure.locator(".ph h2")).toHaveText("Flasher refused");
  await expect(failure.locator("[data-last-error]")).toContainText("deadbeef12345678");
  for (const later of ["write", "boot"]) {
    await expect(step(app, later)).toHaveAttribute("data-state", "pend");
  }
  await app.getByRole("button", { name: "Cancel" }).click();
  await bridge.ready({ flash: { status: ["cancelled"] } });
  await expect(app.locator('[data-panel="recent"] .chip').first()).toHaveText("cancelled");
});

test("a board that never comes back after its restart: First boot keeps trying and says how long", async ({ app, bridge }) => {
  await openGadget(app, bridge, { stays_down: true });
  await flashButton(app).click();
  await bridge.ready({ flash: { step: "boot", states: ["retrying"] } });
  // The failure panel is on the page between tries only: each try waits the whole boot wait for the slot, and the
  // gap after it is short, so no state of the app holds the panel there. It is read whole in one look while it is
  // there (one gap is enough for every check), and that look waits on the clock, on purpose.
  const panel = () =>
    app.evaluate(() => {
      const failure = document.querySelector('[data-panel="failure"]');
      if (!failure) return null;
      const text = (selector: string) => failure.querySelector(selector)?.textContent?.trim() ?? null;
      const state = (key: string) => document.querySelector(`[data-step="${key}"]`)?.getAttribute("data-state") ?? null;
      return {
        step: failure.getAttribute("data-failed-step"),
        status: failure.getAttribute("data-status"),
        title: text(".ph h2"),
        error: text("[data-last-error]"),
        note: text('[data-note="failure"]'),
        dl: text("dl"),
        write: state("write"),
        boot: state("boot"),
      };
    });
  type Panel = Awaited<ReturnType<typeof panel>>;
  // The panel is on the page between tries only: polled every 50 ms so a wait between tries is seen.
  const look = async (until: (seen: NonNullable<Panel>) => boolean) => {
    let seen: Panel = null;
    await expect.poll(async () => ((seen = await panel()) !== null && until(seen)), { timeout: SETTLE_MS, intervals: [50] }).toBe(true);
    return seen as unknown as NonNullable<Panel>;
  };
  const seen = await look(() => true);
  expect(seen.step).toBe("boot");
  expect(seen.status).toBe("retrying");
  expect(seen.title).toBe("First boot failed");
  expect(seen.write).toBe("done");
  expect(seen.boot).toBe("fail");
  expect(seen.error).toMatch(/^the board has not come back running alpha: \d+ s since its restart$/);
  expect(seen.note).toContain("The image is written and was read back whole");
  expect(seen.dl).toContain("never gives up on its own");
  // It keeps trying, and the time it says grows: a later try's failure says more seconds since the restart than an
  // earlier one's. Both are read from the run's own state, each try's number with its error in one read, and the
  // later one is waited for as the next failed try, not on the clock: a loaded computer makes each try longer, never
  // this check wrong (the panel's look above may already be a later try's).
  type FailedTry = { attempt: number; secs: number };
  const failedTry = async (): Promise<FailedTry | null> => {
    const step = await flowStep(bridge, "boot");
    if (step?.state !== "retrying") return null;
    return { attempt: step.attempt ?? 0, secs: Number(/(\d+) s since/.exec(step.error ?? "")?.[1]) };
  };
  let earlier: FailedTry | null = null;
  await expect.poll(async () => (earlier = await failedTry()), SETTLE).not.toBeNull();
  const first = earlier!;
  let later: FailedTry | null = null;
  await expect.poll(async () => (later = await failedTry())?.attempt ?? 0, SETTLE).toBeGreaterThan(first.attempt);
  expect(later!.secs).toBeGreaterThan(first.secs);
  await look((seen) => /[2-9] so far|\d{2,} so far/.test(seen.dl ?? ""));

  // The board comes back: the next look sees it.
  await bridge.call("sim.gadget", { stays_down: false });
  await bridge.ready({ flash: { step: "boot", states: ["done"], status: ENDED } });
  await expect(step(app, "boot")).toHaveAttribute("data-state", "done");
  await expect(app.locator('[data-flash-chip="booted"]')).toHaveText("runs alpha");
});

test.describe("a silent board at the app's own waits", () => {
  // The page's "capped at" is the runs' cap, the one cap scaled as they are: at the app's own waits it
  // reads 5 s.
  test.use({ retryScale: 1 });

  test("a silent board: the loader is retried, stopped by hand, and runs when Retry is pressed", async ({ app, bridge }) => {
    await openFlash(app);
    await chooseImage(app, bridge);
    await bridge.call("sim.rom", { silent: 400 });
    await flashButton(app).click();
    await bridge.ready({ flash: { step: "loader" } });

    const failure = app.locator('[data-panel="failure"]');
    await expect(failure).toHaveAttribute("data-status", "retrying");
    await expect(failure.locator(".ph h2")).toHaveText("Loader failed");
    await expect(failure.locator(".ph .chip.err")).toHaveText("Retrying");
    await expect(app.locator('[data-flash-chip="failed"]')).toHaveText("failed at loader");
    await expect(step(app, "loader")).toHaveAttribute("data-state", "fail");
    await expect(failure.locator("dl")).toContainText("never gives up on its own");
    await expect(failure.locator("dl")).toContainText(`capped at ${capMs(1) / 1000} s between tries`);
    await expect(failure.locator('[data-note="failure"]')).toContainText("Nothing was written");
    // It tries again by itself.
    await bridge.ready({ flash: { step: "loader", attempt: 3 } });
    await expect(failure.locator("dl")).toContainText(/[3-9] so far/);
    await expect(app.locator('[data-panel="log"] .ln .lv-err').first()).toBeVisible();

    // The manual off, without moving the panel.
    // The panel is on the page between tries, not during one: its box is read while it is there.
    // The wait in progress is the longest a run still retrying would go without a try.
    // Read while a wait is in progress: between two waits the loader is trying (running, no wait).
    let waiting = 0;
    await expect
      .poll(async () => (waiting = (await flowStep(bridge, "loader"))?.retry_in_ms ?? 0), { message: "a wait between tries is in progress", ...SETTLE })
      .toBeGreaterThan(0);
    let before: Awaited<ReturnType<typeof failure.boundingBox>> = null;
    await expect.poll(async () => (before = await failure.boundingBox()), SETTLE).not.toBeNull();
    await failure.getByRole("button", { name: "Stop retrying" }).click();
    await bridge.ready({ flash: { step: "loader", states: ["stopped"] } });
    await expect(failure).toHaveAttribute("data-status", "stopped");
    await expect(failure.locator(".ph .chip")).toHaveText("Stopped");
    // Stopped is its own state: its title, its note and its hint say so, and nothing says "failed".
    await expect(failure.locator(".ph h2")).toHaveText("Loader stopped");
    await expect(failure.locator(".note")).toContainText("Stopped by hand.");
    await expect(failure.locator("[data-bundled]")).toHaveText("Nothing starts again until you press Retry.");
    await expect(app.locator('[data-flash-chip="failed"]')).toHaveText("stopped at loader");
    await expect(failure.locator("dl")).toContainText("not until you press Retry");
    expect(await failure.boundingBox()).toEqual(before);
    const attempts = await failure.locator("dl dd").first().textContent();
    // Nothing happening has no event to wait for: twice the wait that was in progress, in which a
    // run still retrying would have tried at least once; grown with the load, as the app's waits are.
    await app.waitForTimeout(2 * waiting * LOAD_FACTOR);
    expect(await failure.locator("dl dd").first().textContent(), "nothing is tried while stopped").toBe(attempts);

    // A board that answers is plugged in; Retry runs the loader at once, and the flash goes on to step 4.
    await bridge.call("sim.rom", { fresh: true });
    await failure.getByRole("button", { name: "Retry", exact: true }).click();
    await bridge.ready({ flash: { step: "flasher" } });
    await expect(step(app, "loader")).toHaveAttribute("data-state", "done");
    await expect(failure).toHaveAttribute("data-failed-step", "flasher");
    expect((await flashRun(bridge)).retried).toBe(true);
  });
});

test("a failing flash says its last error and where its support bundle is, in full", async ({ app, bridge }) => {
  await openFlash(app);
  await chooseImage(app, bridge);
  await bridge.call("sim.rom", { silent: 400 });
  await flashButton(app).click();
  await bridge.ready({ flash: { step: "loader" } });
  const failure = app.locator('[data-panel="failure"]');
  await expect(failure.locator(".ph .chip.err")).toHaveText("Retrying");
  const error = failure.locator("[data-last-error]");
  await expect(error).not.toBeEmpty();
  await expect(error).not.toHaveAttribute("title");
  expect(await error.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await failure.getByRole("button", { name: "Make support bundle" }).click();
  const bundle = failure.locator("[data-bundled]");
  await expect(bundle).toHaveText(/^Support bundle written to \/.+atlas-support-\d+\.txt$/);
  await expect(bundle).not.toHaveAttribute("title");
  expect(await bundle.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await expectNoOverflow(app);
  await app.getByRole("button", { name: "Cancel" }).click();
});

test.describe("with the app's own waits between tries", () => {
  // Retry now must be pressed well inside a wait: the app's own seconds, not the bridge's tenths.
  test.use({ retryScale: 1 });

  test("Retry now cuts the wait short", async ({ app, bridge }) => {
    await openFlash(app);
    await chooseImage(app, bridge);
    await bridge.call("sim.rom", { silent: 400 });
    await flashButton(app).click();
    const failure = app.locator('[data-panel="failure"]');
    // Far enough in for the wait between tries to be seconds long (the fourth try's is 2 s).
    await bridge.ready({ flash: { step: "loader", attempt: 4 } });
    await expect(failure.locator("dl")).toContainText(/([4-9]|\d{2,}) so far/);
    // The press lands inside a wait with more than 3 s of it left (the fifth try's is 4 s, the cap 5 s), so it cannot
    // reach the flow after a timer already started the try: the assertion below is on the cause, this only spares it.
    await expect
      .poll(async () => {
        const run = await flashRun(bridge);
        const loader = run.flow?.steps.find((s) => s.key === "loader");
        return loader?.state === "retrying" && run.flow_started_ms + (loader.retry_at_ms ?? 0) - Date.now() > 3000;
      }, SETTLE)
      .toBe(true);
    await bridge.call("sim.rom", { fresh: true });
    await failure.getByRole("button", { name: "Retry now" }).click();
    await bridge.ready({ flash: { step: "loader", states: ["done"] } });
    await expect(step(app, "loader")).toHaveAttribute("data-state", "done");
    // The press started the try, not the end of the wait: the flow took Retry now while the step waited (the
    // cause, recorded at the press), not a timer that ran out. No wall-clock end is compared.
    const ran = await flashRun(bridge);
    expect(ran.cut_short_ms, "Retry now did not cut the wait short").not.toBeNull();
    expect(ran.log.map((line) => line.text)).toContainEqual(
      expect.stringMatching(/^loader: Retry now: attempt \d+ starts now, \d+ ms before its wait was over$/),
    );
    // A flash that ended can be started again.
    await app.getByRole("button", { name: "Cancel" }).click();
    await bridge.ready({ flash: { status: ["cancelled"] } });
    await expect(app.getByRole("button", { name: "Flash again" })).toBeVisible();
  });
});

test("Cancel ends a flash that is failing", async ({ app, bridge }) => {
  await openFlash(app);
  await chooseImage(app, bridge);
  await bridge.call("sim.rom", { silent: 400 });
  await flashButton(app).click();
  await bridge.ready({ flash: { step: "loader" } });
  const failure = app.locator('[data-panel="failure"]');
  await expect(failure).toHaveAttribute("data-status", "retrying");
  await app.getByRole("button", { name: "Cancel" }).click();
  await bridge.ready({ flash: { status: ["cancelled"] } });
  await expect(failure).toHaveCount(0);
  await expect(step(app, "loader").locator(".sd")).toHaveText("cancelled here");
  await expect(step(app, "flasher").locator(".sd")).toHaveText("not started");
  await expect(app.locator('[data-panel="recent"] .chip').first()).toHaveText("cancelled");
});

test("a file that is not an image is refused in the reader's words, and choosing nothing changes nothing", async ({ app, bridge }) => {
  await openFlash(app);
  const image = app.locator('[data-panel="image"]');
  const panels = [await image.boundingBox(), await app.locator('[data-panel="board"]').boundingBox(), await app.locator('[data-panel="sent"]').boundingBox()];
  await bridge.call("sim.pick_image", { broken: true, name: "notes.img" });
  await app.getByRole("button", { name: "Choose image…" }).click();
  await expect(image).toHaveAttribute("data-image", "refused");
  await expect(image.locator(".note.err")).not.toBeEmpty();
  // The reason stands inside the panel's own rows, in full: no panel has moved or changed size.
  expect([await image.boundingBox(), await app.locator('[data-panel="board"]').boundingBox(), await app.locator('[data-panel="sent"]').boundingBox()]).toEqual(panels);
  const reason = image.locator("[data-refused]");
  await expect(reason).not.toHaveAttribute("title");
  expect(await reason.evaluate((el) => el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight)).toBe(true);
  // The file's name is on its row, with its folder on a faint second line and no tooltip.
  await expect(image.locator("[data-file-name]")).toHaveText("notes.img");
  await expect(image.locator("[data-file-folder]")).toHaveText(/^\/.+sim-files$/);
  await expect(image.locator("[data-file-folder]")).toHaveClass(/\bfaint\b/);
  const nameBox = await image.locator("[data-file-name]").boundingBox();
  const folderBox = await image.locator("[data-file-folder]").boundingBox();
  expect(nameBox && folderBox && folderBox.y >= nameBox.y + nameBox.height - 1).toBe(true);
  await expect(image.locator("[data-file]")).not.toHaveAttribute("title");
  expect(await image.locator("[data-file] [title]").count()).toBe(0);
  await expect(step(app, "image")).toHaveAttribute("data-state", "fail");
  await expect(app.getByRole("button", { name: "Flash", exact: true })).toHaveCount(0);
  // The dialog closed with nothing chosen.
  await image.getByRole("button", { name: "Choose another…" }).click();
  await expect(image).toHaveAttribute("data-image", "refused");
  // A real image replaces it.
  await bridge.call("sim.pick_image", {});
  await image.getByRole("button", { name: "Choose another…" }).click();
  await expect(image).toHaveAttribute("data-image", "ready");
  await expect(app.getByRole("button", { name: "Flash", exact: true })).toBeVisible();
});

test("the board is unplugged and comes back: the page follows it", async ({ app, bridge }) => {
  await openFlash(app);
  const panels = async () => [await app.locator('[data-panel="board"]').boundingBox(), await app.locator('[data-panel="sent"]').boundingBox()];
  const found = await panels();
  await bridge.call("sim.set_online", { id: DEMO.bootRom.id, online: false });
  await expect(app.locator('[data-board="none"]')).toBeVisible();
  // With no board the panel keeps its size, so the log below it does not move.
  expect(await panels()).toEqual(found);
  await expect(app.locator('[data-panel="board"] .chip.info')).toHaveText("Looking on USB");
  await expect(step(app, "board")).not.toHaveAttribute("data-state", "done");
  await bridge.call("sim.set_online", { id: DEMO.bootRom.id, online: true });
  await expect(app.locator('[data-panel="board"] .chip.acc')).toHaveText("found in boot ROM");
});

test.describe("with nothing plugged in", () => {
  test.use({ scene: "empty" });
  test("the flash screen waits for a board and the disk screen for a disk", async ({ app }) => {
    await app.locator("aside.side").getByText("Flash a board").click();
    await expect(app.locator('[data-board="none"]')).toContainText("No board is in its boot ROM");
    await expect(step(app, "image").locator(".sd")).toHaveText("no image chosen yet");
    await expect(app.getByRole("button", { name: "Flash", exact: true })).toHaveCount(0);
    await expectNoOverflow(app);
    await app.evaluate(() => (location.hash = "#/disk"));
    await expect(app.locator('[data-panel="disks"] .empty-box')).toContainText("No removable disk found");
    await expect(app.locator("[data-foot]")).toContainText("Choose a first-flash image to write.");
    await expectNoOverflow(app);
  });
});

async function openDisk(page: Page) {
  await demoSettled(page);
  await page.locator("aside.side").getByText(DEMO.disk.name, { exact: true }).click();
  await expect(page.locator("header.top h1")).toHaveText("Write a disk");
  await expect(page.locator(`[data-disk="${DEMO.disk.id}"]`)).toHaveClass(/sel/);
}

test("a card: the erase is confirmed in place, then written and read back", async ({ app, bridge }) => {
  await openDisk(app);
  await expect(app.locator("header.top .chip.info")).toHaveText("sdb selected");
  // The Bus column is the disk's own bus as the OS says it: a built-in reader, not the link's label.
  await expect(app.locator(`[data-disk="${DEMO.disk.id}"] > div`).nth(3)).toHaveText("card reader · removable");
  const foot = app.locator("[data-foot]");
  await expect(foot).toContainText("Choose a first-flash image to write.");
  await chooseImage(app, bridge);
  await expect(foot).toContainText("Everything on it is erased.");

  // The question takes the footer's place: nothing above it moves, and the footer keeps its size.
  const before = await foot.boundingBox();
  const table = await app.locator(`[data-disk="${DEMO.disk.id}"]`).boundingBox();
  await foot.getByRole("button", { name: "Erase and write…" }).click();
  await expect(foot).toHaveAttribute("data-foot", "confirm");
  await expect(foot.locator(".q")).toHaveText("Erase sdb (SD card 64 GB) and write demo-os-2026.11.2.img? This cannot be undone.");
  expect(await foot.boundingBox()).toEqual(before);
  expect(await app.locator(`[data-disk="${DEMO.disk.id}"]`).boundingBox()).toEqual(table);
  await foot.getByRole("button", { name: "Cancel" }).click();
  await expect(foot).toHaveAttribute("data-foot", "idle");

  await foot.getByRole("button", { name: "Erase and write…" }).click();
  await foot.getByRole("button", { name: "Erase and write", exact: true }).click();
  await bridge.ready({ flash: { disk: ["done", "failed", "cancelled"] } });
  await expect(foot).toHaveAttribute("data-foot", "done");
  await expect(foot.locator(".note.ok")).toContainText("1.6 MB written and read back");
  expect(await foot.boundingBox()).toEqual(before);
  await foot.getByRole("button", { name: "Done" }).click();
  await expect(foot).toHaveAttribute("data-foot", "idle");
});

test("with two disks the person chooses which, and the question names the chosen one", async ({ app, bridge }) => {
  await openDisk(app);
  await bridge.call("sim.disk", { stick: true });
  await expect(app.locator("[data-disk]")).toHaveCount(2);
  const stick = app.locator("[data-disk]", { hasText: "USB stick 16 GB" });
  await expect(stick).not.toHaveClass(/sel/);
  // A USB stick says the USB version its port runs at, not the link's label.
  await expect(stick.locator("> div").nth(3)).toHaveText("USB 3 · removable");
  await stick.click();
  await expect(stick).toHaveClass(/sel/);
  await expect(app.locator("header.top .chip.info")).toHaveText("sdc selected");
  await chooseImage(app, bridge);
  await app.locator("[data-foot]").getByRole("button", { name: "Erase and write…" }).click();
  await expect(app.locator("[data-foot] .q")).toContainText("Erase sdc (USB stick 16 GB)");
  // Choosing the other disk withdraws the question: it was about the first one.
  await app.locator(`[data-disk="${DEMO.disk.id}"]`).click();
  await expect(app.locator("[data-foot]")).toHaveAttribute("data-foot", "idle");
  await expect(app.locator("[data-foot]")).toContainText("SD card 64 GB");
});

test("a card pulled while it is written is waited for, and a write can be cancelled", async ({ app, bridge }) => {
  await openDisk(app);
  await chooseImage(app, bridge);
  const foot = app.locator("[data-foot]");
  const choose = app.getByRole("button", { name: "Choose another…" });
  const place = await choose.boundingBox();
  await bridge.call("sim.disk", { hold: true });
  await foot.getByRole("button", { name: "Erase and write…" }).click();
  await foot.getByRole("button", { name: "Erase and write", exact: true }).click();
  await expect(foot).toHaveAttribute("data-foot", "writing");
  // While it writes, the button stays where it is and cannot be pressed.
  await expect(choose).toBeDisabled();
  expect(await choose.boundingBox()).toEqual(place);

  await bridge.call("sim.disk", { wait_held: true }); // pulled mid-write, not before the card was opened
  await bridge.call("sim.set_online", { id: DEMO.disk.id, online: false });
  await bridge.ready({ flash: { disk: ["writing"], phase: ["dropped", "reattaching"] } });
  await expect(foot).toContainText("went away");
  await bridge.call("sim.disk", { hold: false });
  await bridge.call("sim.set_online", { id: DEMO.disk.id, online: true });
  await bridge.ready({ flash: { disk: ["done", "failed", "cancelled"] } });
  await expect(foot).toHaveAttribute("data-foot", "done");
  await foot.getByRole("button", { name: "Done" }).click();

  // Cancelled part way: the card is said to need a new write.
  await expect(app.locator(`[data-disk="${DEMO.disk.id}"]`)).toHaveClass(/sel/);
  await bridge.call("sim.disk", { hold: true });
  await foot.getByRole("button", { name: "Erase and write…" }).click();
  await foot.getByRole("button", { name: "Erase and write", exact: true }).click();
  await expect(foot).toHaveAttribute("data-foot", "writing");
  await foot.getByRole("button", { name: "Cancel" }).click();
  await bridge.call("sim.disk", { hold: false });
  await bridge.ready({ flash: { disk: ["done", "failed", "cancelled"] } });
  await expect(foot).toHaveAttribute("data-foot", "cancelled");
  await expect(foot.locator(".note.err")).toContainText("partly written and needs a new write");
});

for (const size of SIZES) {
  test(`the flash screens do not overflow at ${size.width}x${size.height}`, async ({ app, bridge }) => {
    await app.setViewportSize(size);
    await openFlash(app);
    await expectNoOverflow(app);
    await chooseImage(app, bridge);
    await bridge.call("sim.rom", { silent: 400 });
    await flashButton(app).click();
    await bridge.ready({ flash: { step: "loader" } });
    await expect(app.locator('[data-panel="failure"]')).toBeVisible();
    await expect(app.locator('[data-panel="log"] .ln').nth(2)).toBeVisible();
    await expectNoOverflow(app);
    // Stopped by hand before the board answers: while it is retrying, the next try (a quarter of a
    // second in, at first) sends the loader on its own once the board answers, and the panel with
    // its buttons goes away before a click can land. Stopped, nothing runs until Retry is pressed.
    const failure = app.locator('[data-panel="failure"]');
    await failure.getByRole("button", { name: "Stop retrying" }).click();
    await bridge.ready({ flash: { step: "loader", states: ["stopped"] } });
    await expect(failure).toHaveAttribute("data-status", "stopped");
    await expectNoOverflow(app);
    await bridge.call("sim.rom", { fresh: true });
    await failure.getByRole("button", { name: "Retry", exact: true }).click();
    await bridge.ready({ flash: { step: "flasher" } });
    await expect(app.locator('[data-panel="failure"]')).toHaveAttribute("data-failed-step", "flasher");
    await expectNoOverflow(app);
    await app.locator("aside.side").getByText(DEMO.disk.name, { exact: true }).click();
    await app.locator("[data-foot]").getByRole("button", { name: "Erase and write…" }).click();
    await expect(app.locator("[data-foot] .q")).toBeVisible();
    await expectNoOverflow(app);
  });
}
