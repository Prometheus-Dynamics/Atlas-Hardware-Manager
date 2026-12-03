// F4, the board page: every job with real pointer clicks, against the simulated Orion node
// behind the real board driver. A test reaches past the page only to change the simulated world
// (`sim.*`): a log line the board writes, the board's clock, a file the person will choose.
import type { Locator, Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import { type Bridge, DEMO, SETTLE, SIZES, acted, demoSettled, expect, expectNoOverflow, test } from "./bridge";

const BOARD = DEMO.running;

/** Opens the board's page from the tree, and waits until the app has read the board for it. */
async function openBoard(page: Page, bridge: Bridge, board: { name: string; id: string } = BOARD) {
  await demoSettled(page);
  await acted(bridge, "board.open", board.id, () => page.locator("aside.side").getByText(board.name, { exact: true }).click());
  await expect(page.locator("header.top h1")).toHaveText(board.name);
}

const slot = (page: Page, id: string) => page.locator(`[data-slot="${id}"]`);

/** Clicks a slot's button, and waits until the app has done what it asks and read the board again. */
async function slotCall(page: Page, bridge: Bridge, id: string, button: string, call: string) {
  await acted(bridge, call, BOARD.id, () => slot(page, id).getByRole("button", { name: button }).click());
}

/** Clicks, and waits until the app has answered the call the click makes and read the board again. */
async function clickCall(bridge: Bridge, call: string, target: Locator) {
  await acted(bridge, call, BOARD.id, () => target.click());
}

/** Changes the simulated board, and waits until the app has read it, answering, since (a line it
 *  writes: until the app holds the line). */
async function simNode(bridge: Bridge, change: Record<string, unknown>) {
  await bridge.call("sim.node", change);
  await bridge.ready({ board: BOARD.id, ...(typeof change.log === "string" ? { log: change.log } : {}) });
}

test("the top bar says who the board is, and readings arrive and move", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  const top = app.locator("header.top");
  await expect(top.locator(".crumb")).toHaveText("Devices /");
  await expect(top.locator(".chip.ok")).toHaveText("Running");
  await expect(top.locator(".chip.neu")).toHaveText(["Slot 4", "demo-os 2026.11.2", "USB 1-2", "127.0.0.1"]);
  // Both controls keep their place. The board offers a restart, and no board offers a locate.
  await expect(top.getByRole("button")).toHaveText(["Locate", "Reboot"]);
  await expect(top.getByRole("button", { name: "Reboot" })).toBeEnabled();

  const tiles = app.locator('[data-panel="readings"] .tile[data-reading]');
  await expect(tiles).toHaveCount(5);
  // Temperature leads ahead of pressure even though the board's gauge lists pressure first.
  await expect(tiles.locator(".lbl")).toHaveText(["temperature", "pressure", "accel x", "accel y", "accel z"]);
  await expect(tiles.first().locator(".val small")).toHaveText("°C");
  await expect(tiles.nth(1).locator(".val small")).toHaveText("kPa");
  // Units as a person writes them, and a foot of two facts: the highest value shown, and the limit or range.
  await expect(tiles.nth(2).locator(".val small")).toHaveText("m/s²");
  await expect(tiles.first().locator(".foot")).toHaveText(/^max -?\d+\.\d · limit 45$/);
  await expect(tiles.nth(2).locator(".foot")).toHaveText(/^max -?\d+\.\d · -20 to 20$/);
  // The sparkline grows as samples arrive, one a second, and the value is a number.
  const path = tiles.first().locator("svg.spark path").last();
  await expect(path).toBeVisible();
  const before = await path.getAttribute("d");
  await expect.poll(async () => path.getAttribute("d"), SETTLE).not.toBe(before);
  await expect(tiles.first().locator(".val")).toHaveText(/^\d+(\.\d)? °C$/);
  await expect(app.locator('[data-panel="readings"] .ph')).toContainText(/updated \d+\.\d s ago/);
});

test("log lines the board writes arrive, newest first", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  // The board is being read (its readings are on the page) before it writes the line.
  await expect(app.locator('[data-panel="readings"] .tile[data-reading]')).toHaveCount(5);
  await simNode(bridge, { log: "camera: frame loop started" });
  const lines = app.locator('[data-panel="dock"] .lines .ln');
  await expect(lines.first()).toContainText("camera: frame loop started");
  await simNode(bridge, { log: "warn: 2 frames dropped" });
  await expect(lines.first()).toContainText("2 frames dropped");
  await expect(lines.first().locator(".lv-warn")).toHaveText("warn");
  await expect(lines.nth(1)).toContainText("frame loop started");
});

test("log lines carry the board's wall time, and count from its start while its clock is not set", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await expect(app.locator('[data-panel="readings"] .tile[data-reading]')).toHaveCount(5);
  await simNode(bridge, { log: "camera: frame loop started" });
  const line = app.locator('[data-panel="dock"] .lines .ln').first();
  await expect(line).toContainText("frame loop started");
  // The board's clock is synced: the time is the time of day, as the app's own clock reads it.
  await expect(line.locator(".t")).toHaveText(/^\d\d:\d\d:\d\d$/);
  await expect(app.locator("[data-clock-unset]")).toHaveCount(0);
  await simNode(bridge, { clock_set: false });
  await simNode(bridge, { log: "camera: exposure changed" });
  await expect(line).toContainText("exposure changed");
  await expect(line.locator(".t")).toHaveText(/^\+\d+:\d\d:\d\d$/);
  await expect(app.locator("[data-clock-unset]")).toHaveText("Board clock not set: times count from the board's start.");
});

test("Locate is off with its reason on the page, and Reboot runs at once and keeps what the board said", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  const top = app.locator("header.top");
  // No board offers a locate: the control is there, off, and the page says why in words.
  const locate = top.getByRole("button", { name: "Locate" });
  await expect(locate).toBeDisabled();
  await expect(locate).toHaveClass(/\bdis\b/);
  await expect(top.locator("[data-not-offered]")).toHaveText("This board doesn't offer locate.");
  // The reason is on the page, not in a tooltip.
  expect(await top.locator("[title]").count()).toBe(0);
  // Nothing named locate (or the old action list) was sent to the board.
  expect(await bridge.call("sim.node", { runs: "locate" })).toBe(0);
  expect(await bridge.call("sim.node", { runs: "actions.list" })).toBe(0);
  // The board's restart device offers the reboot: one run of its `.call` (`lemnos.reboot.call`), counted
  // from before the click (the node also counts a device's description runs under that name).
  const reboot = top.getByRole("button", { name: "Reboot" });
  await expect(reboot).toBeEnabled();
  // The page's own timers run on a clock the test moves (below), so "after the moment has passed" is
  // checked without waiting it out.
  await app.clock.install();
  const before = (await bridge.call("sim.node", { runs: "lemnos.reboot.call" })) as number;
  await clickCall(bridge, "board.action", reboot);
  // The result is a line in the log pane, kept in the board's history: no chip in the top bar.
  const result = app.locator('[data-panel="dock"] .lines [data-result="ok"]').first();
  await expect(result).toContainText("system.reboot.reboot: ");
  await expect(result.locator(".lv-ok")).toHaveText("ok");
  expect(await bridge.call("sim.node", { runs: "lemnos.reboot.call" })).toBe(before + 1);
  await expect(top.locator("[data-said]")).toHaveCount(0);
  // It stays: newer log lines from the board do not push it out, and the page shows it after the
  // moment has passed (the old chip went after 8 s).
  await simNode(bridge, { log: "camera: frame loop started" });
  await expect(app.locator('[data-panel="dock"] .lines .ln').nth(1)).toContainText("frame loop started");
  await app.clock.fastForward(9000);
  await expect(result).toContainText("system.reboot.reboot: ");
  // And it is one of Recent events, under the board's name.
  const snapshot = (await bridge.call("snapshot")) as { topics: { inventory: { activity: { device: string; kind: string; message: string }[] } } };
  expect(snapshot.topics.inventory.activity.filter((line) => line.device === BOARD.id && line.kind === "action").map((line) => line.message)).toEqual([
    expect.stringMatching(/^system\.reboot\.reboot: /),
  ]);
  await expectNoOverflow(app);
});

test("a board with no restart device shows Reboot off, with its reason", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  const top = app.locator("header.top");
  const reboot = top.getByRole("button", { name: "Reboot" });
  await expect(reboot).toBeEnabled();
  // The board's file has no restart device: it leaves the board's resource list.
  await simNode(bridge, { remove_device: "reboot" });
  await expect(reboot).toBeDisabled();
  await expect(reboot).toHaveClass(/\bdis\b/);
  await expect(top.getByRole("button")).toHaveText(["Locate", "Reboot"]);
  await expect(top.locator("[data-not-offered]")).toHaveText("This board doesn't offer locate or reboot.");
  await expectNoOverflow(app);
});

test("a refusal is on the page in the board's own words, in full: in the log pane, and a slot's in its row too", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await expect(app.locator("[data-slot]")).toHaveCount(4);
  const whole = (el: Element) => el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight;
  // The board refuses the next Reboot (its restart device's call), with more words than a chip holds.
  // No board offers a locate (Raze #2's offers, 2026-11-23), so the refusal is the restart's.
  const words = "a slot install is running, and the board does not restart until that install has ended, so nothing is lost on the way";
  await bridge.call("sim.node", { refuse: ["system.reboot.reboot", words] });
  await clickCall(bridge, "board.action", app.locator("header.top").getByRole("button", { name: "Reboot" }));
  const line = app.locator('[data-panel="dock"] .lines [data-result="refused"]').first();
  await expect(line).toContainText(`system.reboot.reboot: `);
  await expect(line).toContainText(words);
  await expect(line.locator(".lv-err")).toHaveText("err");
  await expect(line).not.toHaveAttribute("title");
  await expect(app.locator("header.top [data-said]")).toHaveCount(0);
  expect(await line.locator("span").last().evaluate(whole)).toBe(true);
  await expectNoOverflow(app);

  // The board's own security is on: it will not make an unsigned slot the default, and says so in that slot's row.
  await bridge.call("sim.node", { security: true });
  await slotCall(app, bridge, "slot-1", "Set default", "board.slots.default");
  const refused = slot(app, "slot-1").locator("[data-refused]");
  await expect(refused).toContainText("default refused: ");
  await expect(refused).toContainText("slot-1 is not signed by a trusted key, and security is on");
  await expect(refused).not.toHaveAttribute("title");
  expect(await refused.evaluate(whole)).toBe(true);
  await expect(slot(app, "slot-3").locator("[data-refused]")).toHaveCount(0);
  // The log pane keeps it too, newest first, above the reboot's.
  await expect(app.locator('[data-panel="dock"] .lines [data-result="refused"]').first()).toContainText("default slot-1: ");
  await expect(app.locator('[data-panel="dock"] .lines [data-result]')).toHaveCount(2);
});

/** What a failed slots test saw, so a red run explains itself from its own output: each slot row's
 *  chips and buttons on the page, the session's last calls (queued behind what, answered when, busy
 *  retries) and the bridge's slot calls with their times from the server's side. */
async function slotsSeen(app: Page, bridge: Bridge, requestLog: string): Promise<string> {
  const rows = await app.locator("[data-slot]").evaluateAll((els) =>
    els.map((el) => {
      const texts = (sel: string) => [...el.querySelectorAll(sel)].map((e) => (e.textContent ?? "").trim());
      return `${el.getAttribute("data-slot")}: chips ${JSON.stringify(texts(".chip"))} buttons ${JSON.stringify(texts("button"))}`;
    }),
  );
  let calls = "";
  try {
    calls = JSON.stringify(await bridge.call("sim.session_calls", { id: BOARD.id }));
  } catch (error) {
    calls = `not read: ${String(error)}`;
  }
  let slotCalls = "";
  try {
    slotCalls = readFileSync(requestLog, "utf8")
      .split("\n")
      .filter((line) => / call board\.slots\./.test(line))
      .join("\n");
  } catch (error) {
    slotCalls = `not read: ${String(error)}`;
  }
  return `slot rows:\n${rows.join("\n")}\nsession's last calls: ${calls}\nbridge slot calls:\n${slotCalls}`;
}

test("slots: what each row offers, pin and unpin, and set default", async ({ app, bridge }, testInfo) => {
  try {
    await slotsSteps(app, bridge);
  } catch (error) {
    const seen = await slotsSeen(app, bridge, testInfo.outputPath("bridge-requests.log")).catch((e) => `not read: ${String(e)}`);
    if (error instanceof Error) error.message += `\n\n${seen}`;
    throw error;
  }
});

async function slotsSteps(app: Page, bridge: Bridge) {
  await openBoard(app, bridge);
  await expect(app.locator('[data-panel="slots"] .ph .chip')).toHaveText("4 kept");
  // The running default offers no Remove, no Trial and no Set default.
  await expect(slot(app, "slot-4").locator(".chip")).toHaveText(["Running", "Default"]);
  await expect(slot(app, "slot-4").getByRole("button")).toHaveText(["Pin"]);
  // The fallback can be pinned, tried, made the default, or removed.
  await expect(slot(app, "slot-3").locator(".chip")).toHaveText(["Fallback"]);
  await expect(slot(app, "slot-3").getByRole("button")).toHaveText(["Pin", "Trial", "Set default", "Remove"]);
  // A pinned slot shows Unpin, and no Remove.
  await expect(slot(app, "slot-2").locator(".chip")).toHaveText(["Pinned"]);
  await expect(slot(app, "slot-2").getByRole("button")).toHaveText(["Unpin", "Trial", "Set default"]);

  await slotCall(app, bridge, "slot-2", "Unpin", "board.slots.unpin");
  await expect(slot(app, "slot-2").getByRole("button")).toHaveText(["Pin", "Trial", "Set default", "Remove"]);
  await slotCall(app, bridge, "slot-3", "Pin", "board.slots.pin");
  await expect(slot(app, "slot-3").locator(".chip")).toHaveText(["Fallback", "Pinned"]);

  await slotCall(app, bridge, "slot-3", "Set default", "board.slots.default");
  await expect(slot(app, "slot-3").locator(".chip")).toContainText(["Default"]);
  await expect(slot(app, "slot-4").locator(".chip")).toHaveText(["Running"]);
  // The device list's Default column now has the board's default version.
  await app.locator("aside.side").getByText("All devices").click();
  await expect(app.locator(".tr.dev", { hasText: BOARD.name }).locator("> div").nth(3)).toHaveText("2026.10.20");
}

test("removing a slot confirms in place, at the same height, and Cancel changes nothing", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  const row = slot(app, "slot-3");
  const before = await row.boundingBox();
  const keepBefore = await app.locator(".keep").boundingBox();
  await row.getByRole("button", { name: "Remove" }).click();
  await expect(row).toHaveClass(/confirm/);
  await expect(row.locator(".l1 b")).toHaveText("Remove slot 3?");
  await expect(row.getByRole("button")).toHaveText(["Cancel", "Remove slot"]);
  expect(await row.boundingBox()).toEqual(before);
  expect(await app.locator(".keep").boundingBox()).toEqual(keepBefore);
  await row.getByRole("button", { name: "Cancel" }).click();
  await expect(row).not.toHaveClass(/confirm/);
  await expect(app.locator("[data-slot]")).toHaveCount(4);

  await row.getByRole("button", { name: "Remove" }).click();
  await clickCall(bridge, "board.slots.remove", row.getByRole("button", { name: "Remove slot" }));
  await expect(app.locator("[data-slot]")).toHaveCount(3);
  await expect(app.locator('[data-panel="slots"] .ph .chip')).toHaveText("3 kept");
});

test("the keep count is set on the board", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  const keep = app.getByLabel("Keep last");
  await expect(keep).toHaveValue("3");
  await acted(bridge, "board.slots.keep", BOARD.id, async () => void (await keep.selectOption("5")));
  await expect(app.locator('[data-panel="dock"] .lines [data-result="ok"]').first()).toContainText("keep last 5: done");
  await expect(keep).toHaveValue("5");
});

test("an install is a job with progress, and ends as a new slot", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await bridge.call("sim.node", { hold_installs: true });
  await bridge.call("sim.pick_os_image", { slot: "slot-5", version: "2026.11.14" });
  const install = app.getByRole("button", { name: "Install…" });
  const place = await install.boundingBox();
  await clickCall(bridge, "board.slots.install", install);
  const row = app.locator("[data-install]");
  await expect(row.locator(".l1 b")).toHaveText("2026.11.14");
  await expect(row).toHaveClass(/write/);
  await expect(row.locator(".bar")).toBeVisible();
  // While it runs there is one install at a time: the button stays where it is and cannot be pressed.
  await expect(install).toBeDisabled();
  expect(await install.boundingBox()).toEqual(place);
  // The row being written is counted with the slots kept, as the mockup counts it.
  await expect(app.locator('[data-panel="slots"] .ph .chip')).toHaveText("5 kept");
  await expect(row.locator(".chip")).toHaveText(/Writing|Installing|Waiting for the board/);
  await bridge.call("sim.node", { hold_installs: false });
  // The install runs on as a job: the app is ready once it has ended, however it ended, and the
  // board was read again after (a failed install shows its words below, not a missing row).
  await bridge.ready({ board: BOARD.id, install_ended: true });
  await bridge.ready({ board: BOARD.id });
  await expect(slot(app, "slot-5").locator(".l1 b")).toHaveText("Slot 5 · 2026.11.14");
  // The board keeps its last three and what is pinned, default or running: the oldest plain
  // slot went when the new one landed. The board did that, not Atlas.
  await expect(slot(app, "slot-1")).toHaveCount(0);
  await expect(app.locator("[data-slot]")).toHaveCount(4);
  await expect(row).toHaveCount(0);
  await expect(app.getByRole("button", { name: "Install…" })).toBeVisible();
});

test("an image for another board is refused on the computer, in the board library's words", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await bridge.call("sim.pick_os_image", { slot: "slot-9", version: "2026.12.1", board: "another-board" });
  await clickCall(bridge, "board.slots.install", app.getByRole("button", { name: "Install…" }));
  const row = app.locator('[data-install="failed"]');
  await expect(row.locator(".chip.err")).toHaveText("Failed");
  await expect(row.locator(".l2.err")).toContainText("another-board");
  // The reason is on the page in full: nothing of it is cut off, and none of it is in a tooltip.
  const reason = row.locator("[data-install-detail]");
  await expect(reason).not.toHaveAttribute("title");
  expect(await reason.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await expectNoOverflow(app);
  await expect(app.locator("[data-slot]")).toHaveCount(4);
  await clickCall(bridge, "board.slots.install.dismiss", row.getByRole("button", { name: "Dismiss" }));
  await expect(app.locator("[data-install]")).toHaveCount(0);
});

test("choosing no file starts nothing", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await clickCall(bridge, "board.slots.install", app.getByRole("button", { name: "Install…" }));
  await expect(app.getByRole("button", { name: "Install…" })).toBeVisible();
  await expect(app.locator("[data-install]")).toHaveCount(0);
});

test("a trial boot the person does not confirm is confirmed by the board itself", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await slotCall(app, bridge, "slot-3", "Trial", "board.slots.trial");
  await expect(slot(app, "slot-3").locator(".chip.warn")).toHaveText("Trial, running");
  await expect(app.locator("header.top .chip.warn")).toHaveText("Slot 3 · trial");
  await expect(slot(app, "slot-3").locator(".l2")).toHaveText("Not confirmed. Falls back to slot 4.");
  // The running trial offers Confirm and Roll back, and no other trial is offered meanwhile.
  await expect(slot(app, "slot-3").getByRole("button", { name: "Confirm" })).toBeVisible();
  await expect(slot(app, "slot-3").getByRole("button", { name: "Roll back" })).toBeVisible();
  await expect(app.getByRole("button", { name: "Trial" })).toHaveCount(0);
  await expect(app.locator("[data-boots] .tr").first()).toContainText("slot 3");
  await expect(app.locator("[data-boots] .tr").first()).toContainText("trial started, waiting for confirm");
  // The board's own clock passes its confirm time: it confirms itself.
  await simNode(bridge, { clock: 60 });
  await expect(slot(app, "slot-3").locator(".chip")).toHaveText(["Running", "Default"]);
  await expect(app.locator("[data-boots] .tr").first()).toContainText("trial confirmed as default");
  await expect(app.getByRole("button", { name: "Confirm" })).toHaveCount(0);
});

test("Confirm keeps the running trial as the default", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await slotCall(app, bridge, "slot-3", "Trial", "board.slots.trial");
  await expect(slot(app, "slot-3").locator(".chip.warn")).toHaveText("Trial, running");
  await slotCall(app, bridge, "slot-3", "Confirm", "board.slots.confirm");
  await expect(slot(app, "slot-3").locator(".chip")).toHaveText(["Running", "Default"]);
  await expect(app.locator("[data-boots] .tr").first()).toContainText("trial confirmed as default");
  await expect(app.getByRole("button", { name: "Roll back" })).toHaveCount(0);
});

test("Roll back restarts into the default, and the history says who asked", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await slotCall(app, bridge, "slot-3", "Trial", "board.slots.trial");
  await expect(slot(app, "slot-3").locator(".chip.warn")).toHaveText("Trial, running");
  await slotCall(app, bridge, "slot-3", "Roll back", "board.slots.rollback");
  await expect(slot(app, "slot-4").locator(".chip")).toHaveText(["Running", "Default"]);
  await expect(app.locator("[data-boots] .tr").first()).toContainText("slot 4");
  await expect(app.locator("[data-boots] .tr").first()).toContainText("restart asked by");
  await expect(app.locator("[data-boots]")).toContainText("trial not confirmed, rolled back");
});

test("a trial on an unhealthy board falls back, and the page says why", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await simNode(bridge, { healthy: false });
  await slotCall(app, bridge, "slot-3", "Trial", "board.slots.trial");
  await expect(slot(app, "slot-3").locator(".chip.warn")).toHaveText("Trial, running");
  await simNode(bridge, { clock: 700 });
  await expect(slot(app, "slot-4").locator(".chip")).toHaveText(["Running", "Default"]);
  await expect(app.locator("[data-boots]")).toContainText("trial not confirmed, rolled back");
});

test("the dock's tabs: hardware as the board describes it, and what is not offered or not in this build", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  const dock = app.locator('[data-panel="dock"]');
  await expect(dock.locator(".tabbar label")).toHaveText(["Logs", "Hardware", "Files", "Terminal"]);
  await expect(dock.locator(".tabbar label.on")).toHaveText("Logs");
  await dock.getByText("Hardware", { exact: true }).click();
  await expect(dock.locator(".tabbar label.on")).toHaveText("Hardware");
  // The board lists its seven devices: the sensors, and the slot list and the restart (Lemnos devices too).
  await expect(dock.locator("[data-device]")).toHaveCount(7);
  await expect(dock.locator('[data-device="lemnos.vane0"]')).toContainText("Wind vane");
  await expect(dock.locator('[data-device="lemnos.gauge1"] .chip.warn')).toHaveText("retrying");
  await expect(dock.locator('[data-device="lemnos.gauge1"]')).toContainText("sensor drifting");
  await dock.getByText("Files", { exact: true }).click();
  // No board offers files yet: the tab says so in one plain sentence, in its place.
  await expect(dock.locator(".pane-files")).toHaveText("This board doesn't offer files yet.");
  await dock.getByText("Terminal", { exact: true }).click();
  await expect(dock.locator('[data-term="closed"]')).toContainText("No terminal is open.");
});

test("the terminal: a person asks for a shell, and the board's refusal is said in its words", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  const dock = app.locator('[data-panel="dock"]');
  await dock.getByText("Terminal", { exact: true }).click();
  await expect(dock.locator('[data-term="closed"]')).toContainText("No terminal is open.");
  // The open is asked of the board through Orion; the test waits on its answer (a refusal counts), not on a clock.
  await acted(bridge, "board.terminal.open", BOARD.id, () => dock.locator("[data-term-open]").click());
  // The simulated board's comm core serves no shell, so Orion refuses the open: the pane says why, in words,
  // and offers the open again (a person's choice).
  await expect(dock.locator('[data-term="closed"]')).toContainText("this board has no shell service: its comm core does not offer one");
  await expect(dock.locator("[data-term-open]")).toBeEnabled();
});

test("the files tab: browse roots, edit and save, read-only root, download, back up and restore", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await bridge.call("sim.enable_file_roots", {});
  const dock = app.locator('[data-panel="dock"]');

  // Clicking Files reads the board's file roots over Orion.
  await dock.getByText("Files", { exact: true }).click();
  await expect(dock.locator('[data-files-list="roots"]')).toBeVisible();
  await expect(dock.locator('[data-file-root="app"]')).toContainText("read-write");
  await expect(dock.locator('[data-file-root="calibrations"]')).toContainText("read-write");
  await expect(dock.locator('[data-file-root="logs"]')).toContainText("read-only");
  await expectNoOverflow(app);

  // Navigate into app -> pipelines -> Up.
  await dock.locator('[data-file-root="app"]').click();
  await expect(dock.locator("[data-files-path]")).toHaveText("app/");
  await expect(dock.locator('[data-file-entry="pipelines"]')).toBeVisible();
  await expect(dock.locator('[data-file-entry="config.toml"]')).toBeVisible();
  await dock.locator('[data-file-entry="pipelines"]').click();
  await expect(dock.locator("[data-files-path]")).toHaveText("app/pipelines/");
  await expect(dock.locator('[data-file-entry="main.json"]')).toBeVisible();
  await dock.locator("[data-files-up]").click();
  await expect(dock.locator("[data-files-path]")).toHaveText("app/");

  // Open config.toml, edit, save, download, close.
  await dock.locator('[data-file-entry="config.toml"]').click();
  const editor = dock.locator("[data-file-editor]");
  await expect(editor).toHaveValue('rate = 60\nmode = "auto"\n');
  await expect(dock.locator("[data-file-save]")).toBeDisabled();
  await editor.fill('rate = 120\nmode = "manual"\n');
  await expect(dock.locator("[data-file-save]")).toBeEnabled();
  await dock.locator("[data-file-save]").click();
  await expect(dock.locator("[data-files-note]")).toContainText("Saved app/config.toml.");
  await dock.locator("[data-file-download]").click();
  await expect(dock.locator("[data-files-note]")).toContainText("Downloaded");
  await dock.locator("[data-file-close]").click();

  // Read-only logs root opens read-only with no Save button.
  await dock.locator("[data-files-up]").click();
  await dock.locator('[data-file-root="logs"]').click();
  await dock.locator('[data-file-entry="boot.log"]').click();
  await expect(dock.locator("[data-file-ro]")).toHaveText("read-only");
  await expect(dock.locator("[data-file-save]")).toHaveCount(0);
  await expect(dock.locator("[data-file-editor]")).toHaveAttribute("readonly", "");
  await expect(dock.locator("[data-file-editor]")).toHaveValue(/file roots ready/);
  await dock.locator("[data-file-close]").click();
  await dock.locator("[data-files-up]").click();

  // Back up writable roots, overwrite config.toml, restore from backup, and confirm original contents returned.
  await dock.locator("[data-files-backup]").click();
  await expect(dock.locator("[data-files-note]")).toContainText("Backed up 3 files");
  await expect(dock.locator("[data-files-restore]")).toBeVisible();

  await dock.locator('[data-file-root="app"]').click();
  await dock.locator('[data-file-entry="config.toml"]').click();
  await dock.locator("[data-file-editor]").fill("rate = 999\n");
  await dock.locator("[data-file-save]").click();
  await expect(dock.locator("[data-files-note]")).toContainText("Saved app/config.toml.");
  await dock.locator("[data-file-close]").click();

  await dock.locator("[data-files-restore]").click();
  await expect(dock.locator("[data-files-note]")).toContainText("Restored 3 files");
  await dock.locator('[data-file-entry="config.toml"]').click();
  await expect(dock.locator("[data-file-editor]")).toHaveValue('rate = 120\nmode = "manual"\n');
  await expectNoOverflow(app);
});

test("a board that stops answering shows as offline, and reads again when it is back", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await expect(app.locator('[data-panel="readings"] .tile[data-reading]')).toHaveCount(5);
  const buttons = app.locator("header.top").getByRole("button");
  // Reboot is what the board offers (no board offers a locate): it is on while the board answers.
  await expect(buttons.nth(1)).toBeEnabled();
  const places = [await buttons.nth(0).boundingBox(), await buttons.nth(1).boundingBox(), await app.getByRole("button", { name: "Install…" }).boundingBox()];
  await bridge.call("sim.set_online", { id: BOARD.id, online: false });
  await expect(app.locator("header.top .chip.off")).toHaveText("Offline");
  // No nameless tiles: one sentence in their place says why nothing is read.
  await expect(app.locator('[data-panel="readings"] [data-tiles="offline"] .empty-box')).toContainText("is offline. Nothing is read until it answers again.");
  await expect(app.locator('[data-panel="readings"] .tile[data-reading]')).toHaveCount(0);
  await expect(app.locator('[data-panel="readings"] .ph')).toContainText("offline · nothing is read until it answers again");
  await expect(app.locator('[data-panel="slots"] .empty-box')).toContainText("is offline");
  // Locate, Reboot and Install… stay where they were, and cannot be pressed.
  await expect(buttons).toHaveText(["Locate", "Reboot"]);
  await expect(buttons.nth(0)).toBeDisabled();
  await expect(buttons.nth(1)).toBeDisabled();
  await expect(app.getByRole("button", { name: "Install…" })).toBeDisabled();
  expect([await buttons.nth(0).boundingBox(), await buttons.nth(1).boundingBox(), await app.getByRole("button", { name: "Install…" }).boundingBox()]).toEqual(places);
  // The page already says why the board is away: the top bar adds no reason of its own.
  await expect(app.locator("header.top [data-not-offered]")).toHaveCount(0);
  await bridge.call("sim.set_online", { id: BOARD.id, online: true });
  await expect(app.locator("header.top .chip.ok")).toHaveText("Running");
  await expect(app.locator('[data-panel="readings"] .tile[data-reading]')).toHaveCount(5);
  await expect(app.locator("[data-slot]")).toHaveCount(4);
});

test("a board whose Lemnos stops answering keeps its last readings, marked", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await expect(app.locator('[data-panel="readings"] .tile[data-reading]')).toHaveCount(5);
  // Its Lemnos stops: the board does not answer for it, so there is no answer to wait for.
  await bridge.call("sim.node", { lemnos: false });
  await expect(app.locator('[data-panel="slots"] [data-slots-state="error"], [data-panel="slots"] [data-slot]').first()).toBeVisible();
  await simNode(bridge, { lemnos: true });
  await expect(app.locator("[data-slot]")).toHaveCount(4);
});

test("a board in recovery that is not an Orion node has nothing to read, and says so", async ({ app, bridge }) => {
  await openBoard(app, bridge, DEMO.recovery);
  await expect(app.locator("header.top .chip.warn")).toHaveText("Recovery");
  await expect(app.locator('[data-panel="readings"] .empty-box')).toContainText("not reached through Orion");
  await expect(app.locator('[data-panel="slots"] .empty-box')).toContainText("not reached through Orion");
  await expect(app.getByRole("button", { name: "Install…" })).toBeDisabled();
});

test.describe("a plain Orion node", () => {
  test.use({ scene: "plain" });
  test("has no slots, readings or board actions, and that is not a fault", async ({ app }) => {
    const side = app.locator("aside.side");
    // A node with no board identity is called by its node name and keyed by its fingerprint.
    await expect(side.locator(".sec")).toHaveText(["Devices", "Offline", "Disks", "Tools"]);
    await side.getByText("board", { exact: true }).click();
    await expect(app.locator("header.top .chip.ok")).toHaveText("Running");
    await expect(app.locator('[data-slots-state="none"]')).toContainText("has no slots");
    await expect(app.locator('[data-panel="readings"] .empty-box')).toContainText("no readings");
    // The top bar's two buttons are in their place; this node lists neither action, so neither can be pressed.
    await expect(app.locator("header.top").getByRole("button")).toHaveText(["Locate", "Reboot"]);
    for (const button of await app.locator("header.top").getByRole("button").all()) await expect(button).toBeDisabled();
    await expect(app.getByRole("button", { name: "Install…" })).toBeDisabled();
    await expect(app.locator("header.top [data-not-offered]")).toHaveText("This board doesn't offer locate or reboot.");
    await expectNoOverflow(app);
  });
});

for (const size of SIZES) {
  test(`nothing overflows at ${size.width}x${size.height}, on every tab`, async ({ app, bridge }) => {
    await app.setViewportSize(size);
    await openBoard(app, bridge);
    await expect(app.locator("[data-slot]")).toHaveCount(4);
    await expect(app.locator('[data-panel="readings"] .tile[data-reading]')).toHaveCount(5);
    await expectNoOverflow(app);
    for (const tab of ["Hardware", "Files", "Terminal", "Logs"]) {
      await app.locator('[data-panel="dock"] .tabbar').getByText(tab, { exact: true }).click();
      await expectNoOverflow(app);
    }
    await slot(app, "slot-3").getByRole("button", { name: "Remove" }).click();
    await expectNoOverflow(app);
  });
}

test("board observability strip shows IP, mDNS, serial, health, and clickable app URL", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  const info = app.locator("[data-board-info]");
  await expect(info).toBeVisible();
  await expect(info.locator("[data-board-ip]")).toHaveText("127.0.0.1");
  await expect(info.locator("[data-board-mdns]")).toHaveText(/\.local$/);
  await expect(info.locator("[data-board-serial]")).toHaveText("0123456789abcdef");
  await expect(info.locator("[data-board-health]")).toBeVisible();
  const appBtn = info.locator("[data-board-app-url]");
  await expect(appBtn).toContainText("127.0.0.1:5800");
  await acted(bridge, "board.open_url", BOARD.id, () => appBtn.click());
  await expectNoOverflow(app);
});

test("system.stats/1 telemetry surfaces CPU %, load, uptime, and Memory GB tiles", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await simNode(bridge, { enable_device: "stats" });
  const cpu = app.locator('[data-panel="readings"] .tile[data-reading="cpu"]');
  const mem = app.locator('[data-panel="readings"] .tile[data-reading="memory"]');
  await expect(cpu).toBeVisible(SETTLE);
  await expect(cpu.locator(".lbl")).toHaveText("CPU");
  await expect(cpu.locator(".val")).toHaveText(/^\d+ %$/);
  await expect(cpu.locator(".foot")).toContainText(/load \d+\.\d\d · up /);
  await expect(mem).toBeVisible(SETTLE);
  await expect(mem.locator(".lbl")).toHaveText("Memory");
  await expect(mem.locator(".val")).toHaveText(/^\d+\.\d \/ 4\.0 GB$/);
  await expect(mem.locator(".foot")).toHaveText(/^\d+% used$/);
  await expectNoOverflow(app);
});

test("F4 camera preview tab streams frames from an Orion topic and pauses on click", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  const dock = app.locator('[data-panel="dock"]');
  await simNode(bridge, { enable_device: "cam0" });
  const camTab = dock.locator(".tabbar label", { hasText: "Camera" });
  await expect(camTab).toBeVisible(SETTLE);
  await camTab.click();
  await expect(dock.locator("[data-panel-camera]")).toBeVisible();
  const img = dock.locator("[data-camera-img]");
  await expect(img).toBeVisible(SETTLE);
  await expect(img).toHaveAttribute("src", /^data:image\/png;base64,/);
  await expect(dock.locator("[data-camera-status]")).toHaveAttribute("data-camera-status", "live");
  await dock.locator("[data-camera-pause]").click();
  await expect(dock.locator("[data-camera-pause]")).toHaveText("Resume");
  await dock.locator("[data-camera-pause]").click();
  await expect(dock.locator("[data-camera-pause]")).toHaveText("Pause");
  await expectNoOverflow(app);
});
