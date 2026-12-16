// A board's add-ons (HeliOS docs/addons.md section 9) on the simulated board, whose add-on manager is HeliOS's own
// store (atlas-sim-node `addons`) with six test add-ons: keys-only (claims and settings), every-part (a described page
// with every part), own-ui (its own web UI), port-a and port-b (one exact port), old-api (needs a newer board API).
// Everything is done with pointer clicks and keys, as a person does it; the board's answers are read back from the
// page after each change.
import type { Locator, Page } from "@playwright/test";
import { type Bridge, DEMO, SETTLE, demoSettled, expect, expectNoOverflow, test } from "./bridge";

const BOARD = DEMO.running;
const shots = process.env.ADDON_SHOTS;

async function shot(app: Page, name: string, scheme: string) {
  if (shots) await app.screenshot({ path: `${shots}/${name}-${scheme}.png` });
}

async function openAddons(app: Page, bridge: Bridge) {
  await demoSettled(app);
  await bridge.call("sim.node", { helios: true });
  await app.locator("aside.side").getByText(BOARD.name, { exact: true }).click();
  await expect(app.locator("[data-board-heading]")).toHaveText(BOARD.name);
  await app.locator('[data-ws="addons"]').click(SETTLE);
  await expect(app.locator('[data-panel="addons"] [data-addon]')).toHaveCount(6, SETTLE);
}

const entry = (app: Page) => app.locator("[data-addon-entry]");
const row = (app: Page, name: string) => app.locator(`[data-addon="${name}"]`);
const stateOf = (app: Page, name: string) => row(app, name).locator("[data-addon-state]");
async function choose(app: Page, name: string) {
  await row(app, name).click();
  await expect(entry(app)).toHaveAttribute("data-addon-entry", name);
}
const openSubTab = (app: Page, tab: "page" | "manage" | "logs") => entry(app).locator(`[data-addon-subtab="${tab}"]`).click();
const section = (app: Page, title: string) => app.locator(`[data-addon-section="${title}"]`);
const slot = (app: Page, n: number) => section(app, "Slots").locator(`[data-addon-row="${n}"]`);
/** Column `c` of a slot row: Slot, Name, Pipeline, Mark, JSON, Gain, State, Clear. */
const cell = (app: Page, n: number, c: number) => slot(app, n).locator(".ap-cell").nth(c);

/** Types `value` into a StudioControl, as a person clicks its value and types. */
async function typeNumber(control: Locator, value: string) {
  await control.locator(".sc-val").click();
  const input = control.locator(".sc-edit");
  await input.fill(value);
  await input.press("Enter");
}

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test(`the Add-ons view lists the board's add-ons, each its own entry, and draws a described page with every part (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      await openAddons(app, bridge);
      await expect(stateOf(app, "keys-only")).toHaveAttribute("data-addon-state", "running");
      await expect(stateOf(app, "port-b")).toHaveAttribute("data-addon-state", "stopped");
      await expect(stateOf(app, "old-api")).toHaveAttribute("data-addon-state", "needs_update");

      // After a slot update a board's add-on may need one too: it says so, and which interface.
      await choose(app, "old-api");
      await expect(entry(app).locator("[data-addon-entry-state]")).toHaveText("Needs an update for this HeliOS");
      await expect(entry(app).locator("[data-addon-why]")).toContainText("needs board-api >=2.0, <3; this board has");
      await expect(entry(app)).toContainText("This page is version 2; this Atlas draws version 1 and shows what it can.");
      await expect(entry(app)).toContainText("Old API is not running: its page is drawn with its controls off.");
      await openSubTab(app, "manage");
      await expect(entry(app).locator('[data-addon-interface="board-api"]')).toHaveAttribute("data-met", "false");
      await shot(app, "addons-needs-update", colorScheme);

      await choose(app, "every-part");
      const page = entry(app).locator('[data-addon-page="every-part"]');
      await expect(page).toBeVisible();
      await expect(slot(app, 9)).toBeVisible(SETTLE);
      // Every part drawn with Atlas's own pieces.
      for (const kind of ["select", "help", "number", "choice", "toggle", "text", "kv", "status", "button", "table"]) {
        await expect(page.locator(`[data-addon-part="${kind}"]`).first()).toBeAttached();
      }
      // The parts it cannot draw as written say why, in their place; the rest of the page stands.
      await expect(page.locator('[data-addon-problem="gauge"]')).toHaveText("This part needs a newer Atlas.");
      await expect(page.locator('[data-addon-problem="button"]').filter({ hasText: "not.declared" })).toHaveText(
        "This part names not.declared, which the page does not declare.",
      );
      await expect(page.locator('[data-addon-problem="button"]').filter({ hasText: "pin" })).toHaveText(
        "This part needs pin, which nothing on the page gives.",
      );
      await expect(cell(app, 0, 2).locator("select option:checked")).toHaveText("apriltag-live");
      await expect(cell(app, 0, 6)).toContainText("running");
      await expect(section(app, "Status").locator(".chip.ok")).toContainText("1 slots hold a pipeline", SETTLE);
      await expectNoOverflow(app);
      await shot(app, "addons-view", colorScheme);
      await section(app, "Slots").scrollIntoViewIfNeeded();
      await shot(app, "addons-slot-table", colorScheme);
    });
  });
}

test("a described page's parts send what they show, and the board's refusal stands at its part", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  await choose(app, "every-part");
  await expect(slot(app, 9)).toBeVisible(SETTLE);

  // A row's select sends the row's slot and the chosen pipeline; the board's answer is read back.
  await cell(app, 3, 2).locator("select").selectOption({ label: "color-live" });
  await expect(cell(app, 3, 6)).toContainText("running", SETTLE);
  await expect(section(app, "Status").locator(".chip.ok")).toContainText("2 slots hold a pipeline", SETTLE);
  // Back to empty: the select's `empty` sends null.
  await cell(app, 3, 2).locator("select").selectOption({ label: "Empty" });
  await expect(cell(app, 3, 6)).toContainText("empty", SETTLE);

  // A choice, a toggle, a text and a number in a row.
  await cell(app, 4, 3).getByRole("radio", { name: "kept_empty" }).click();
  await expect(cell(app, 4, 3).getByRole("radio", { name: "kept_empty" })).toHaveAttribute("aria-checked", "true", SETTLE);
  await cell(app, 2, 4).getByRole("radio", { name: "On" }).click();
  await expect(cell(app, 2, 4).getByRole("radio", { name: "On" })).toHaveAttribute("aria-checked", "true", SETTLE);
  const name = cell(app, 1, 1).locator("input");
  await name.fill("front left");
  await name.press("Enter");
  await expect(name).toHaveValue("front left", SETTLE);
  await typeNumber(cell(app, 5, 5), "3.5");
  await expect(cell(app, 5, 5).locator(".sc-val")).toHaveText("3.5", SETTLE);

  // The section's own parts: a value the board refuses shows its words at that part, and nothing else changes.
  const exposure = section(app, "Exposure");
  await typeNumber(exposure.locator('[data-addon-part="number"]'), "80");
  await expect(exposure.locator("[data-addon-failed]")).toHaveText("the camera refuses an exposure above 50 ms", SETTLE);
  await expect(exposure.locator(".kv dd").first()).toHaveText("10 ms");
  await typeNumber(exposure.locator('[data-addon-part="number"]'), "20");
  await expect(exposure.locator("[data-addon-failed]")).toHaveCount(0, SETTLE);
  await expect(exposure.locator(".kv dd").first()).toHaveText("20 ms", SETTLE);
  await exposure.getByRole("radio", { name: "Manual" }).click();
  await expect(exposure.locator(".kv dd").nth(1)).toHaveText("manual", SETTLE);
  await exposure.locator('[data-addon-kind="toggle"]').getByRole("radio", { name: "On" }).click();
  await expect(exposure.locator('[data-addon-kind="toggle"]').getByRole("radio", { name: "On" })).toHaveAttribute(
    "aria-checked",
    "true",
    SETTLE,
  );
  const label = exposure.locator('[data-addon-part="text"]');
  await label.fill("intake");
  await label.press("Enter");
  await expect(exposure.locator(".kv dd").nth(2)).toHaveText("intake", SETTLE);

  // A destructive call asks in place; Cancel sends nothing, the confirm sends it.
  await cell(app, 0, 7).getByRole("button", { name: "Clear" }).click();
  await expect(slot(app, 0)).toContainText("Free this slot? Other slots keep their numbers.");
  await slot(app, 0).locator("[data-addon-confirm-no]").click();
  await expect(cell(app, 0, 6)).toContainText("running");
  await cell(app, 0, 7).getByRole("button", { name: "Clear" }).click();
  await slot(app, 0).locator("[data-addon-confirm-yes]").click();
  await expect(cell(app, 0, 6)).toContainText("empty", SETTLE);

  // The page variable: another camera's slots and pipelines (graphs.list follows the Camera select).
  await section(app, "Camera").locator("select").selectOption({ label: "cam1" });
  await expect(cell(app, 0, 6)).toContainText("running", SETTLE);
  await expect(cell(app, 0, 2).locator("select option")).toHaveCount(3, SETTLE);
  await expect(exposure.locator(".kv dd").first()).toHaveText("10 ms", SETTLE);

  // A reset of the whole camera, confirmed.
  await section(app, "Status").getByRole("button", { name: "Reset camera" }).click();
  await section(app, "Status").locator("[data-addon-confirm-yes]").click();
  await expect(cell(app, 0, 6)).toContainText("running", SETTLE);
});

test("a call the add-on's page does not declare, or an argument it does not take, is not sent", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  const id = BOARD.id;
  const refused = async (args: Record<string, unknown>) =>
    bridge.call("board.addon.call", { id, addon: "every-part", ...args }).then(
      () => "",
      (e: unknown) => (e instanceof Error ? e.message : String(e)),
    );
  expect(await refused({ call: "not.declared", args: {} })).toContain("not.declared is not a call of add-on every-part on this board");
  expect(await refused({ call: "slot.set", args: { camera: "cam0", slot: 1, graph: null, extra: 1 } })).toContain(
    "slot.set: `extra` is not one of its arguments (add-on every-part's page)",
  );
  expect(await refused({ call: "slot.set", args: { camera: "cam0", slot: "1", graph: null } })).toContain("`slot` is a string, not u32");
  // A board call is not an add-on's.
  expect(await refused({ call: "addon.remove", args: { name: "keys-only" } })).toContain("is not a call of add-on every-part");
  // A declared call goes.
  expect(await refused({ call: "slots.get", args: { camera: "cam0" } })).toBe("");
});

test("enable, disable, rollback, logs and remove act on the board and show what it says", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  await choose(app, "every-part");
  await expect(slot(app, 9)).toBeVisible(SETTLE);

  await openSubTab(app, "manage");
  await entry(app).locator("[data-addon-disable]").click();
  await expect(stateOf(app, "every-part")).toHaveAttribute("data-addon-state", "stopped", SETTLE);
  await openSubTab(app, "page");
  await expect(entry(app)).toContainText("Every part is not running: its page is drawn with its controls off.");
  await expect(section(app, "Exposure").locator('[data-addon-part="number"] input[type="range"]')).toBeDisabled();
  await openSubTab(app, "manage");
  await entry(app).locator("[data-addon-enable]").click();
  await expect(stateOf(app, "every-part")).toHaveAttribute("data-addon-state", "running", SETTLE);
  await openSubTab(app, "page");
  await expect(section(app, "Exposure").locator('[data-addon-part="number"] input[type="range"]')).toBeEnabled(SETTLE);

  await openSubTab(app, "manage");
  await entry(app).locator("[data-addon-rollback]").click();
  await expect(row(app, "every-part")).toContainText("0.1.0", SETTLE);
  await expect(entry(app).locator("[data-addon-facts]")).toContainText("0.2.0");
  await entry(app).locator("[data-addon-rollback]").click();
  await expect(row(app, "every-part")).toContainText("0.2.0", SETTLE);

  await entry(app).locator("[data-addon-logs]").click();
  await expect(entry(app).locator("[data-addon-logs-text]")).toContainText("helios-addon@every-part_main.service", SETTLE);

  await choose(app, "keys-only");
  await entry(app).locator("[data-addon-remove]").click();
  await expect(entry(app).locator("[data-addon-remove-confirm]")).toContainText("Remove Keys only?");
  await entry(app).locator("[data-addon-remove-no]").click();
  await expect(row(app, "keys-only")).toHaveCount(1);
  await entry(app).locator("[data-addon-remove]").click();
  await entry(app).locator("[data-addon-remove-yes]").click();
  await expect(row(app, "keys-only")).toHaveCount(0, SETTLE);
  await expect(app.locator('[data-panel="addons"] [data-addon]')).toHaveCount(5);
});

test("an exact claim held by another add-on names its holder, and the person chooses who gets it", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  await choose(app, "port-b");
  const claim = entry(app).locator('[data-addon-claim="api"]');
  await expect(claim.locator("[data-addon-claim-value]")).toHaveText("unmet: held by port-a");
  await expect(entry(app).locator("[data-addon-why]")).toContainText("5830");
  await claim.locator("[data-addon-claim-take]").click();
  await expect(stateOf(app, "port-b")).toHaveAttribute("data-addon-state", "running", SETTLE);
  await expect(claim.locator("[data-addon-claim-value]")).toHaveText("5830", SETTLE);
  await expect(stateOf(app, "port-a")).toHaveAttribute("data-addon-state", "stopped", SETTLE);
  await choose(app, "port-a");
  await expect(entry(app).locator('[data-addon-claim="api"] [data-addon-claim-value]')).toHaveText("unmet: held by port-b");

  // A flexible claim takes a value the person types.
  await choose(app, "own-ui");
  await openSubTab(app, "manage");
  const web = entry(app).locator('[data-addon-claim="web"]');
  await expect(web.locator("[data-addon-claim-value]")).toHaveText("5801");
  await web.locator("input").fill("5850");
  await web.locator("input").press("Enter");
  await expect(web.locator("[data-addon-claim-value]")).toHaveText("5850", SETTLE);
  await openSubTab(app, "page");
  await expect(entry(app).locator("[data-addon-web-url]")).toContainText("http://sim-board.local:5850/", SETTLE);
});

test("an add-on's settings are drawn from their declarations and kept by the board", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  await choose(app, "keys-only");
  const setting = (key: string) => entry(app).locator(`[data-addon-setting="${key}"]`);
  await expect(setting("json_default")).toBeVisible(SETTLE);
  await setting("json_default").getByRole("radio", { name: "On" }).click();
  await setting("units").getByRole("radio", { name: "in" }).click();
  await setting("team").locator("input").fill("Raze");
  await setting("team").locator("input").press("Enter");
  await typeNumber(setting("boot_slot"), "12");
  await typeNumber(setting("rate"), "60");
  // Read back from the board: another add-on and back reads the settings again.
  await choose(app, "own-ui");
  await choose(app, "keys-only");
  await expect(setting("json_default").getByRole("radio", { name: "On" })).toHaveAttribute("aria-checked", "true", SETTLE);
  await expect(setting("units").getByRole("radio", { name: "in" })).toHaveAttribute("aria-checked", "true");
  await expect(setting("team").locator("input")).toHaveValue("Raze");
  await expect(setting("boot_slot").locator(".sc-val")).toHaveText("9");
  await expect(setting("rate").locator(".sc-val")).toHaveText("60.0");
  // Its per-camera claims, as the board assigned them.
  await expect(entry(app).locator('[data-addon-claim="table@cam0"] [data-addon-claim-value]')).toHaveText("keys-cam0");
});

test("an add-on with its own UI shows its address and opens it", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  await choose(app, "own-ui");
  const web = entry(app).locator("[data-addon-web]");
  await expect(entry(app).locator("[data-addon-web-url]")).toContainText("http://sim-board.local:5801/");
  await expect(web.locator("iframe")).toHaveAttribute("src", "http://sim-board.local:5801/");
  await entry(app).locator("[data-addon-open]").click();
  await expect.poll(() => bridge.call("sim.opened", {}), SETTLE).toContain("http://sim-board.local:5801/");
  await openSubTab(app, "manage");
  await expect(entry(app).locator('[data-addon-claim="ring"] [data-addon-claim-value]')).toHaveText("led-ring");
});

test("an add-on is installed and updated from a file, and a bad file is refused before it is sent", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  const said = app.locator("[data-addon-install-said]");
  const installFromLocal = async () => {
    await app.locator("[data-addon-install]").click();
    const modal = app.locator("[data-addon-install-modal]");
    await expect(modal).toBeVisible(SETTLE);
    await modal.locator('[data-addon-tab="local"]').click();
    await modal.locator("[data-addon-upload-local]").click();
  };

  for (const [kind, words] of [
    ["tampered", "does not match its hash"],
    ["untrusted", "which this board does not trust"],
    ["not-a-package", "not an add-on package"],
    // An icon past the rules is refused by HeliOS's own check, before a byte is sent (HeliOS 7a9bb05c).
    ["icon-refused", "the icon icon.png is refused: data after the PNG's end (IEND)"],
  ] as const) {
    await bridge.call("sim.pick_addon", { kind });
    await installFromLocal();
    await expect(said).toHaveAttribute("data-addon-install-said", "err", SETTLE);
    await expect(said).toContainText(words);
    await expect(app.locator('[data-panel="addons"] [data-addon]')).toHaveCount(6);
  }

  await bridge.call("sim.pick_addon", { kind: "new" });
  await installFromLocal();
  await expect(said).toContainText("Installed Tag logger 0.1.0", SETTLE);
  await expect(app.locator('[data-panel="addons"] [data-addon]')).toHaveCount(7);
  await expect(entry(app)).toHaveAttribute("data-addon-entry", "tag-logger");
  await expect(stateOf(app, "tag-logger")).toHaveAttribute("data-addon-state", "running");

  await choose(app, "every-part");
  await openSubTab(app, "manage");
  await bridge.call("sim.pick_addon", { kind: "older" });
  await entry(app).locator("[data-addon-update]").click();
  await expect(said).toContainText("0.1.0 is older than the installed 0.2.0; use rollback", SETTLE);
  await bridge.call("sim.pick_addon", { kind: "update" });
  await entry(app).locator("[data-addon-update]").click();
  await expect(row(app, "every-part")).toContainText("0.3.0", SETTLE);
  await expect(entry(app).locator("[data-addon-facts]")).toContainText("0.2.0");
  // Its page still answers after the update.
  await openSubTab(app, "page");
  await expect(slot(app, 9)).toBeVisible(SETTLE);
});

test("the LED ring says which add-on drives it, from that add-on's claim, and a person can take it back", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  await bridge.call("sim.node", { enable_device: "ring" });
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="hardware"]').click();
  const ring = app.locator('[data-panel="led-ring"]');
  await expect(ring).toBeVisible(SETTLE);
  await expect(ring.locator("[data-ring-holder]")).toHaveText("Managed by Own UI", SETTLE);
  // Disabled, its claim goes back: the ring is Atlas's again.
  await app.locator('[data-ws="addons"]').click();
  await choose(app, "own-ui");
  await openSubTab(app, "manage");
  await entry(app).locator("[data-addon-disable]").click();
  await expect(stateOf(app, "own-ui")).toHaveAttribute("data-addon-state", "stopped", SETTLE);
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="hardware"]').click();
  await expect(ring.locator("[data-ring-holder]")).toHaveCount(0, SETTLE);
});

test("an add-on that fails by itself shows as failed at once, from the board's addons topic, with nothing asked", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  await choose(app, "every-part");
  await expect(stateOf(app, "every-part")).toHaveAttribute("data-addon-state", "running");
  const before = await bridge.ready();
  await bridge.call("sim.node", { addon_fail: "every-part" });
  await expect(stateOf(app, "every-part")).toHaveAttribute("data-addon-state", "failed", SETTLE);
  await expect(entry(app).locator("[data-addon-why]")).toContainText("an instance keeps failing; see its logs");
  // Shown from the topic: the view read the list no more times than when it opened.
  const reads = `board.addon.list ${BOARD.id}`;
  const after = await bridge.ready();
  expect(before[reads]).toBeGreaterThan(0);
  expect(after[reads]).toBe(before[reads]);
  // Enabled again by the person, it runs.
  await openSubTab(app, "manage");
  await entry(app).locator("[data-addon-disable]").click();
  await expect(stateOf(app, "every-part")).toHaveAttribute("data-addon-state", "stopped", SETTLE);
  await entry(app).locator("[data-addon-enable]").click();
  await expect(stateOf(app, "every-part")).toHaveAttribute("data-addon-state", "running", SETTLE);
});

/** Counts the page's `board.addon.icon` calls and holds them back until `release` is called (when `hold`). */
async function iconCalls(app: Page, hold = false) {
  const seen: string[] = [];
  let release!: () => void;
  const held = new Promise<void>((done) => (release = done));
  if (!hold) release();
  await app.route("**/call", async (route) => {
    const body = route.request().postDataJSON() as { name?: string; args?: { addon?: string; variant?: string } } | null;
    if (body?.name === "board.addon.icon") {
      seen.push(`${body.args?.addon} ${body.args?.variant}`);
      await held;
    }
    await route.continue();
  });
  return { seen, release };
}

/** Whether the icon in `scope` is drawn: an image the browser decoded, or the app's default. */
const icon = (scope: Locator) => scope.locator("[data-addon-icon]").first();
async function decoded(scope: Locator) {
  return icon(scope)
    .locator("img")
    .evaluate((img: HTMLImageElement) => img.complete && img.naturalWidth > 0);
}

for (const colorScheme of ["light", "dark"] as const) {
  test(`each add-on shows its own icon in its list entry and header, the dark one in a dark theme, the default without one (${colorScheme})`, async ({
    app,
    bridge,
  }) => {
    await app.emulateMedia({ colorScheme });
    const calls = await iconCalls(app);
    await openAddons(app, bridge);
    // every-part has a light and a dark icon; own-ui only a light one, shown in both themes; keys-only none.
    await expect(icon(row(app, "every-part"))).toHaveAttribute("data-addon-icon", colorScheme, SETTLE);
    await expect(icon(row(app, "own-ui"))).toHaveAttribute("data-addon-icon", "light", SETTLE);
    await expect(icon(row(app, "keys-only"))).toHaveAttribute("data-addon-icon", "default");
    expect(await decoded(row(app, "every-part"))).toBe(true);
    expect(await decoded(row(app, "own-ui"))).toBe(true);
    await expect(icon(row(app, "keys-only")).locator("img")).toHaveCount(0);
    // Drawn as an image, never as the board's markup in the page.
    await expect(app.locator('[data-panel="addons"] [data-addon-icon] svg:not(.i)')).toHaveCount(0);

    // The header shows the same icon, fetched once per hash: choosing again and the board's lists ask nothing more.
    await choose(app, "every-part");
    await expect(icon(entry(app).locator(".ph"))).toHaveAttribute(
      "data-addon-icon-hash",
      (await icon(row(app, "every-part")).getAttribute("data-addon-icon-hash"))!,
    );
    await choose(app, "own-ui");
    await choose(app, "every-part");
    expect(calls.seen.sort()).toEqual([`every-part ${colorScheme}`, "own-ui light"]);
  });
}

test("an update or a rollback shows that version's icon, and an icon the board refuses leaves the default", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  await choose(app, "every-part");
  const hash = () => icon(row(app, "every-part")).getAttribute("data-addon-icon-hash");
  await expect(icon(row(app, "every-part"))).not.toHaveAttribute("data-addon-icon-hash", "", SETTLE);
  const at020 = await hash();
  await openSubTab(app, "manage");
  await entry(app).locator("[data-addon-rollback]").click();
  await expect(row(app, "every-part")).toContainText("0.1.0", SETTLE);
  await expect(icon(row(app, "every-part"))).not.toHaveAttribute("data-addon-icon-hash", at020!, SETTLE);
  expect(await decoded(row(app, "every-part"))).toBe(true);

  // Asked for an icon it does not have, the board says so in its words; the list never asks for one.
  const refused = await bridge.call("board.addon.icon", { id: BOARD.id, addon: "keys-only" }).then(
    () => "",
    (e: unknown) => String(e),
  );
  expect(refused).toContain("has no light icon");
});

test("an icon is as tall as its entry's two lines, its place kept empty until it fades in", async ({ app, bridge }) => {
  const calls = await iconCalls(app, true);
  await openAddons(app, bridge);
  const waiting = icon(row(app, "every-part"));
  await expect(waiting).toHaveAttribute("data-addon-icon", "waiting");
  expect(await waiting.locator("svg, img").count()).toBe(0);
  const box = (await waiting.boundingBox())!;
  const lines = (await row(app, "every-part").locator(".aw-name").boundingBox())!;
  expect(Math.abs(box.height - lines.height)).toBeLessThanOrEqual(4);
  // keys-only has none: the default, at once.
  await expect(icon(row(app, "keys-only")).locator("svg")).toHaveCount(1);
  calls.release();
  const img = icon(row(app, "every-part")).locator("img");
  await expect(img).toBeVisible(SETTLE);
  expect(await img.evaluate((el) => getComputedStyle(el).animationName)).not.toBe("none");
  expect((await img.boundingBox())!.height).toBe(box.height);
});

test("an entry says who signed the package and all of what it says of itself and its claims", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  await choose(app, "own-ui");
  await openSubTab(app, "manage");
  await expect(entry(app).locator("[data-addon-signer]")).toHaveText("atlas-sim", SETTLE);
  // This simulated board runs no Styx: the cameras say so in words.
  await expect(entry(app).locator("[data-addon-cameras]")).toContainText("Styx is not running on this board.", SETTLE);
  await choose(app, "keys-only");
  const claims = entry(app).locator("[data-addon-claim]");
  await expect.poll(() => claims.count(), SETTLE).toBeGreaterThan(0);
  const about = entry(app).locator(".aw-about");
  for (const cut of [about, claims.first().locator("> span").first(), claims.first().locator("[data-addon-claim-value]")]) {
    expect(await cut.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(false);
  }
  // A value is typed in a field that looks like one: a border of its own and what to type.
  const field = claims.first().locator("input");
  await expect(field).toHaveAttribute("placeholder", "New value");
  expect(await field.evaluate((el) => parseFloat(getComputedStyle(el).borderTopWidth))).toBeGreaterThan(0);
});

test("an add-on's own page is not drawn white before it loads", async ({ app, bridge }) => {
  let load!: () => void;
  const held = new Promise<void>((done) => (load = done));
  await app.route("http://sim-board.local:5801/", async (route) => {
    await held;
    await route.fulfill({ contentType: "text/html", body: "<body style='background:#123456'>Own UI</body>" });
  });
  await openAddons(app, bridge);
  await choose(app, "own-ui");
  const frame = entry(app).locator("[data-addon-web] iframe");
  await expect(frame).toHaveCSS("opacity", "0");
  load();
  await expect(frame).toHaveCSS("opacity", "1", SETTLE);
});

test("what an install says never goes blank between its steps, and names the add-on, not its file", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  const gone = await app.evaluate(() => {
    // Every frame from the first words to "Installed": what the notice said.
    const said: string[] = [];
    (window as unknown as { said: string[] }).said = said;
    const look = () => {
      said.push((document.querySelector("[data-addon-install-said]")?.textContent ?? "").trim());
      requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
    return said.length;
  });
  expect(gone).toBe(0);
  await bridge.call("sim.pick_addon", { kind: "new" });
  await app.locator("[data-addon-install]").click();
  await app.locator('[data-addon-install-modal] [data-addon-tab="local"]').click();
  await app.locator("[data-addon-install-modal] [data-addon-upload-local]").click();
  await expect(app.locator("[data-addon-install-said]")).toContainText("Installed Tag logger 0.1.0", SETTLE);
  const said = await app.evaluate(() => (window as unknown as { said: string[] }).said);
  const first = said.findIndex((s) => s !== "");
  expect(said.slice(first).filter((s) => s === "")).toEqual([]);
  expect(said.join(" ")).not.toContain(".addon");
});

test("a real package is taken from its file: its board's family, its key, and starting until it says it is ready", async ({
  app,
  bridge,
}) => {
  await openAddons(app, bridge);
  const said = app.locator("[data-addon-install-said]");
  const installLocal = async () => {
    await app.locator("[data-addon-install]").click();
    const modal = app.locator("[data-addon-install-modal]");
    await expect(modal).toBeVisible(SETTLE);
    await modal.locator('[data-addon-tab="local"]').click();
    await modal.locator("[data-addon-upload-local]").click();
  };
  const made = (await bridge.call("sim.pick_addon", { kind: "real" })) as { path: string };
  await installLocal();
  await expect(said).toContainText("which this board does not trust", SETTLE);

  await bridge.call("sim.node", { addons_accept: ["field-board", made.path.replace(/[^/]+$/, "field-board.keys")] });
  await bridge.call("sim.pick_addon", { path: made.path });
  await installLocal();
  await expect(said).toContainText("Installed Tag logger 0.4.0", SETTLE);
  await expect(stateOf(app, "tag-logger")).toHaveAttribute("data-addon-state", "starting", SETTLE);
  await expect(stateOf(app, "tag-logger")).toHaveAttribute("data-addon-state", "running", SETTLE);
  await expect(entry(app).locator("[data-addon-signer]")).toHaveText("Field keys");
});

test("a refusal in a table's row stands under it, moves no column, and goes when the add-on starts again", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  await choose(app, "every-part");
  await expect(slot(app, 9)).toBeVisible(SETTLE);
  const columns = async () => Promise.all([0, 1, 2, 7].map(async (c) => (await cell(app, 3, c).boundingBox())!.x));
  const before = await columns();
  await app.route("**/call", async (route) => {
    const body = route.request().postDataJSON() as { name?: string; args?: { call?: string } } | null;
    if (body?.name === "board.addon.call" && body.args?.call === "slot.set")
      return route.fulfill({
        contentType: "application/json",
        body: JSON.stringify({ error: "add-on every-part lets only local and operator make its write calls, slot.set among them" }),
      });
    await route.fallback();
  });
  const refused = section(app, "Slots").locator("[data-addon-failed]");
  const refuse = async () => {
    await cell(app, 3, 2).locator("select").selectOption({ label: "color-live" });
    await expect(refused).toContainText("lets only local and operator", SETTLE);
  };
  await refuse();
  expect(await columns()).toEqual(before);
  await expectNoOverflow(app);
  await refused.getByRole("button", { name: "Dismiss message" }).click();
  await expect(refused).toHaveCount(0);

  await refuse();
  await entry(app).locator("[data-addon-disable]").click();
  await expect(stateOf(app, "every-part")).toHaveAttribute("data-addon-state", "stopped", SETTLE);
  await expect(refused).toHaveCount(0, SETTLE);
  await entry(app).locator("[data-addon-enable]").click();
  await expect(stateOf(app, "every-part")).toHaveAttribute("data-addon-state", "running", SETTLE);
  await expect(refused).toHaveCount(0);

  await refuse();
  await app.locator('[data-ws="overview"]').click();
  await app.locator('[data-ws="addons"]').click();
  await choose(app, "every-part");
  await expect(slot(app, 9)).toBeVisible(SETTLE);
  await expect(refused).toHaveCount(0);
});

test("an icon that arrives late or never moves nothing in the list, the header or the LED ring", async ({ app, bridge }) => {
  const calls = await iconCalls(app, true);
  await openAddons(app, bridge);
  await choose(app, "own-ui");
  const name = row(app, "every-part").locator(".aw-name");
  const title = entry(app).locator(".ph h2");
  await expect(icon(row(app, "every-part"))).toHaveAttribute("data-addon-icon", "waiting");
  const before = { name: await name.boundingBox(), title: await title.boundingBox(), row: await row(app, "every-part").boundingBox() };
  calls.release();
  await expect(icon(row(app, "own-ui"))).toHaveAttribute("data-addon-icon", "light", SETTLE);
  await expect(icon(row(app, "every-part"))).not.toHaveAttribute("data-addon-icon", "waiting", SETTLE);
  expect({ name: await name.boundingBox(), title: await title.boundingBox(), row: await row(app, "every-part").boundingBox() }).toEqual(before);
  await expectNoOverflow(app);

  // The LED ring's holder is named with its icon.
  await bridge.call("sim.node", { enable_device: "ring" });
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="hardware"]').click();
  const holder = app.locator('[data-panel="led-ring"] [data-ring-holder]');
  await expect(holder).toHaveText("Managed by Own UI", SETTLE);
  await expect(icon(holder)).toHaveAttribute("data-addon-icon", "light", SETTLE);
});

test("an add-on the board starts late says so and why, and can be started now", async ({ app, bridge }) => {
  const why = "the board restarted 3 times within a minute of starting these";
  const late = async (ok: any) => ok.map((a: any) => (a.name === "keys-only" ? { ...a, state: "starting_late", why } : a));
  let asked = "";
  await app.route("**/call", async (route) => {
    const { name, args } = route.request().postDataJSON();
    if (name === "board.addon.enable") {
      asked = args.name;
      return route.fulfill({ json: { ok: null } });
    }
    if (name !== "board.addon.list") return route.continue();
    const reply = await (await route.fetch()).json();
    await route.fulfill({ json: { ...reply, ok: await late(reply.ok) } });
  });
  // The board's own list goes to the page beside it; here it is the late one.
  await app.route("**/updates?*", async (route) => {
    const reply = await (await route.fetch()).json();
    for (const u of reply.updates ?? []) if (u.topic.startsWith("addons:")) u.data = await late(u.data);
    await route.fulfill({ json: reply });
  });
  await openAddons(app, bridge);
  await choose(app, "keys-only");
  await expect(stateOf(app, "keys-only")).toHaveAttribute("data-addon-state", "starting_late", SETTLE);
  await expect(app.locator("[data-addon-entry-state]")).toHaveText("Starting late");
  await expect(app.locator("[data-addon-why]")).toContainText(why);
  await expect(app.locator("[data-addon-disable]")).toBeVisible();
  await app.locator("[data-addon-start]").click();
  await expect.poll(() => asked).toBe("keys-only");
  await app.unrouteAll({ behavior: "ignoreErrors" });
});

// ── Cameras: what an add-on is given, and who holds each. The simulated Styx claims a camera for the add-on that was
// given it, as a board's does.
const camera = (app: Page, id: string) => entry(app).locator(`[data-addon-camera="${id}"]`);
const holder = (app: Page, id: string) => camera(app, id).locator("[data-addon-camera-holder]");

test("a camera is given to an add-on, taken by another and taken back, as the board says", async ({ app, bridge }) => {
  await bridge.call("sim.node", { styx: true });
  await openAddons(app, bridge);
  await choose(app, "keys-only");
  await expect(entry(app).locator("[data-addon-camera]")).toHaveCount(2, SETTLE);
  await expect(holder(app, "lemnos:cam0")).toHaveText("No one");
  await camera(app, "lemnos:cam0").getByRole("button", { name: "Give to Keys only" }).click();
  await expect(holder(app, "lemnos:cam0")).toHaveText("Keys only", SETTLE);
  await expect(holder(app, "lemnos:cam1")).toHaveText("No one");
  // It is the add-on's now: nobody else changes it.
  const set = { id: BOARD.id, action: "styx.set_control", args: '{"camera":"lemnos:cam0","name":"exposure","value":6000}' };
  await expect(bridge.call("board.action", set)).rejects.toThrow(/claimed by keys-only/);

  // A second camera as well, then the first moves to another add-on: the first add-on keeps the second.
  await camera(app, "lemnos:cam1").locator("button").click();
  await expect(holder(app, "lemnos:cam1")).toHaveText("Keys only", SETTLE);
  await choose(app, "every-part");
  await openSubTab(app, "manage");
  await expect(holder(app, "lemnos:cam0")).toHaveText("Keys only");
  await camera(app, "lemnos:cam0").getByRole("button", { name: "Give to Every part" }).click();
  await expect(holder(app, "lemnos:cam0")).toHaveText("Every part", SETTLE);
  await expect(holder(app, "lemnos:cam1")).toHaveText("Keys only");

  // Stopped, an add-on holds nothing; what it was given stays its own.
  await app.locator("[data-addon-disable]").click();
  await expect(holder(app, "lemnos:cam0")).toHaveText("Given to Every part, not held", SETTLE);
  await camera(app, "lemnos:cam0").getByRole("button", { name: "Take back" }).click();
  await expect(holder(app, "lemnos:cam0")).toHaveText("No one", SETTLE);
  await bridge.call("board.action", set);
  await expectNoOverflow(app);
});

test("a camera the board does not give, or does not answer about, says so and changes nothing", async ({ app, bridge }) => {
  await bridge.call("sim.node", { styx: true });
  await openAddons(app, bridge);
  await choose(app, "keys-only");
  await expect(holder(app, "lemnos:cam0")).toHaveText("No one", SETTLE);
  let answer = () => {};
  let error = "";
  await app.route("**/call", async (route) => {
    const { name } = route.request().postDataJSON();
    if (name !== "board.addon.cameras.set") return route.continue();
    if (error === "") await new Promise<void>((done) => (answer = done));
    await route.fulfill({ json: { error: error || "the board did not answer" } });
  });
  const give = camera(app, "lemnos:cam0").getByRole("button", { name: "Give to Keys only" });
  const fault = entry(app).locator("[data-addon-camera-error]");

  // Asked and not answered yet: it waits, and shows nothing as given.
  await give.click();
  await expect(give).toBeDisabled();
  await expect(holder(app, "lemnos:cam0")).toHaveText("No one");
  answer();
  await expect(fault).toContainText("the board did not answer", SETTLE);
  await expect(give).toBeEnabled();

  error = "keys-only runs no program to hold a camera";
  await give.click();
  await expect(fault).toContainText(error, SETTLE);
  await expect(holder(app, "lemnos:cam0")).toHaveText("No one");
  await app.unrouteAll({ behavior: "ignoreErrors" });
  await give.click();
  await expect(holder(app, "lemnos:cam0")).toHaveText("Keys only", SETTLE);
  await expect(fault).toHaveCount(0);

  // Styx gone: who holds what is not said.
  await bridge.call("sim.node", { styx: false });
  await expect(entry(app).locator("[data-addon-cameras] .notice-body")).toBeVisible(SETTLE);
  await expect(entry(app).locator("[data-addon-camera]")).toHaveCount(0);
});

test("Unified Install modal checks remote GitHub repos, shows per-row update badges, and toggles to Local file", async ({ app, bridge }) => {
  await openAddons(app, bridge);
  // No separate inline Updates toggle button or inline catalog panel exists anymore
  await expect(app.locator("[data-addon-catalog-toggle]")).toHaveCount(0);
  await expect(app.locator("[data-addon-install-modal]")).toHaveCount(0);

  // Background check populates the small update badge directly on the installed row with a newer remote version
  const rowBadge = row(app, "every-part").locator('[data-addon-row-update="every-part"]');
  await expect(rowBadge).toBeVisible(SETTLE);
  await expect(rowBadge).toHaveAttribute("data-addon-row-update-ver", "0.4.0");

  // Single Install button opens the modal with Check remote & Local file tabs
  await app.locator("[data-addon-install]").click();
  const modal = app.locator("[data-addon-install-modal]");
  await expect(modal).toBeVisible(SETTLE);

  // Default saved repo is Prometheus-Dynamics/HeliOS and users can add another repo
  await expect(modal.locator('[data-addon-saved-repo="Prometheus-Dynamics/HeliOS"]')).toBeVisible();
  await modal.locator("[data-addon-repo-input]").fill("Team1234/frc-addons");
  await modal.locator("[data-addon-repo-add]").click();
  await expect(modal.locator('[data-addon-saved-repo="Team1234/frc-addons"]')).toBeVisible(SETTLE);

  // Remote catalog lists Sim releases: every-part (newer 0.4.0 vs installed 0.2.0 => Update available) and tag-logger (Available)
  const everyPart = modal.locator('[data-addon-repo-group="Prometheus-Dynamics/HeliOS"] [data-addon-remote="every-part"]');
  await expect(everyPart).toBeVisible(SETTLE);
  await expect(everyPart.locator('[data-addon-remote-status="update"]')).toContainText("Update available");
  await expect(everyPart.locator("[data-addon-install-remote]")).toContainText("Update");

  const tagLogger = modal.locator('[data-addon-repo-group="Prometheus-Dynamics/HeliOS"] [data-addon-remote="tag-logger"]');
  await expect(tagLogger).toBeVisible();
  await expect(tagLogger.locator('[data-addon-remote-status="available"]')).toContainText("Available");
  await expect(tagLogger.locator("[data-addon-install-remote]")).toContainText("Install");

  // Local file tab is cleanly accessible right beside Check remote
  await modal.locator('[data-addon-tab="local"]').click();
  await expect(modal.locator("[data-addon-upload-local]")).toBeVisible();
  await modal.locator('[data-addon-tab="remote"]').click();
  await expect(everyPart).toBeVisible();
  await modal.locator("[data-addon-modal-close]").click();
  await expect(modal).toHaveCount(0);
  await expectNoOverflow(app);
});
