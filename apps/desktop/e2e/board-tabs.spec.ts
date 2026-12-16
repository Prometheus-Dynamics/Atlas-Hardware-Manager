// The board page's tabs against an address that names one (`?tab=`), as the command palette and the side bar's links set.
import type { Page } from "@playwright/test";
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

const BOARD = `#/board/${encodeURIComponent(DEMO.running.id)}`;

/** Every tab: [its id, whether it is in the System menu]. */
async function tabs(page: Page): Promise<[string, boolean][]> {
  const row = page.locator(".ws-tabs [data-ws]");
  const primary = (await row.evaluateAll((all) => all.map((el) => (el as HTMLElement).dataset.ws!))).filter((id) => id !== "system");
  await page.locator('.ws-tabs [data-ws="system"]').click();
  const menu = await page.locator("[data-system-menu] [data-ws]").evaluateAll((all) => all.map((el) => (el as HTMLElement).dataset.ws!));
  await page.keyboard.press("Escape");
  return [...primary.map((id): [string, boolean] => [id, false]), ...menu.map((id): [string, boolean] => [id, true])];
}

async function choose(page: Page, [id, inMenu]: [string, boolean]) {
  if (inMenu) await page.locator('.ws-tabs [data-ws="system"]').click();
  await page.locator(inMenu ? `[data-system-menu] [data-ws="${id}"]` : `.ws-tabs [data-ws="${id}"]`).click();
}

/** The tab is the one that is on, and the board saying more does not change it. */
async function shown(page: Page, bridge: { call: (name: string, args: Record<string, unknown>) => Promise<unknown> }, id: string) {
  const on = async () =>
    page.locator('.ws-tabs .ws-tab.on').evaluateAll((all) => all.map((el) => `${(el as HTMLElement).dataset.ws} ${el.textContent!.trim()}`));
  const want = /^(overview|cameras|pipelines|results|calibration|addons)$/.test(id) ? new RegExp(`^${id} `) : /^system System · /;
  await expect.poll(async () => (await on()).join("|"), SETTLE).toMatch(want);
  await bridge.call("sim.node", { log: `tab ${id}` });
  await page.waitForTimeout(300);
  expect((await on()).join("|")).toMatch(want);
  await expect(page).toHaveURL(new RegExp(`\\?tab=${id}$`), SETTLE);
}

test("every tab of the board page opens from an address that names another one", async ({ app, bridge }) => {
  await demoSettled(app);
  await app.goto(`${bridge.url}/${BOARD}?tab=overview`);
  await expect(app.locator('.ws-tabs [data-ws="pipelines"]')).toBeVisible(SETTLE);
  const all = await tabs(app);
  expect(all.map(([id]) => id)).toEqual(
    expect.arrayContaining(["overview", "pipelines", "results", "calibration", "hardware", "orion", "files", "logs", "slots", "terminal"]),
  );
  // The first again at the end: overview from another tab.
  for (const tab of [...all.slice(1), all[0]!]) {
    await choose(app, tab);
    await shown(app, bridge, tab[0]);
  }
  // From each tab's own address: the one before it.
  for (const [i, [id]] of all.entries()) {
    await app.goto(`${bridge.url}/${BOARD}?tab=${id}`);
    await shown(app, bridge, id);
    const other = all[(i + all.length - 1) % all.length]!;
    await choose(app, other);
    await shown(app, bridge, other[0]);
  }
});

test("a link to a tab that a click has left opens it again, and Back leaves the board", async ({ app, bridge }) => {
  await demoSettled(app);
  await app.goto(`${bridge.url}/#/devices`);
  await app.evaluate((hash) => (location.hash = hash), `${BOARD}?tab=results`);
  await shown(app, bridge, "results");
  await choose(app, ["calibration", false]);
  await shown(app, bridge, "calibration");
  await app.evaluate((hash) => (location.hash = hash), `${BOARD}?tab=results`);
  await shown(app, bridge, "results");
  await choose(app, ["overview", false]);
  await shown(app, bridge, "overview");
  await app.goBack();
  await shown(app, bridge, "calibration");
  await app.goBack();
  await expect(app.locator("header.top h1")).toHaveText("Devices");
});

test("the System menu stays open while the board says more", async ({ app, bridge }) => {
  await demoSettled(app);
  await app.goto(`${bridge.url}/${BOARD}?tab=overview`);
  await app.locator('.ws-tabs [data-ws="system"]').click();
  const menu = app.locator("[data-system-menu]");
  await expect(menu).toBeVisible();
  for (let i = 0; i < 5; i++) {
    await bridge.call("sim.node", { log: `line ${i}` });
    await app.waitForTimeout(400);
  }
  await expect(menu).toBeVisible();
});
