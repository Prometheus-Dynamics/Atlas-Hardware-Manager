// A board's own page (its helios-api serves this UI on :5800): the same Add-ons page as in the app, asked for by the
// board API's names (HeliOS api/board.toml). The simulated core takes the app's names, so what stands between here
// answers as helios-api does: the board API's calls only, its topics, and one board.
import type { Page } from "@playwright/test";
import { createHash } from "node:crypto";
import { DEMO, SETTLE, demoSettled, expect, test, type Bridge } from "./bridge";
import { sha256hex } from "../src/lib/api/web";

test("the page's own SHA-256 is SHA-256", () => {
  for (const length of [0, 1, 55, 56, 63, 64, 65, 119, 120, 1000, 40_001]) {
    const bytes = Uint8Array.from({ length }, (_, i) => (i * 31 + length) & 255);
    expect(sha256hex(bytes), `${length} bytes`).toBe(createHash("sha256").update(bytes).digest("hex"));
  }
});

async function openBoardPage(page: Page, bridge: Bridge) {
  await page.goto(bridge.url);
  await demoSettled(page);
  await bridge.call("sim.node", { helios: true, styx: true });
  await page.addInitScript((id) => {
    (window as any).__ATLAS_WEB__ = true;
    (window as any).asked = [];
    const real = window.fetch.bind(window);
    const alone = (name: string, data: any) => (name === "inventory" ? { ...data, devices: data.devices.filter((d: any) => d.id === id) } : data);
    const topicOf = (name: string) => (name === `addons:${id}` ? "addons" : name);
    let pieces: string[] = [];
    window.fetch = async (what, init) => {
      const path = String(what);
      if (path === "/v1/info") return Response.json({ modules: ["core", "board", "addons"] });
      if (path.startsWith("/updates")) {
        const got = await (await real(what, init)).json();
        got.updates = got.updates?.map((u: any) => ({ topic: topicOf(u.topic), data: alone(u.topic, u.data) }));
        return Response.json(got);
      }
      if (path !== "/call") return real(what, init);
      const { name, args } = JSON.parse(String(init?.body));
      (window as any).asked.push(name);
      if (name.startsWith("board.addon.") || name === "board.helios.offers" || name === "board.open_url")
        return Response.json({ error: `\`${name}\` is not a call of the board API` });
      if (name === "addon.upload") {
        pieces.push(atob(args.data_base64));
        const next = args.offset + pieces.at(-1)!.length;
        return Response.json({ ok: { next, total: args.total, done: next === args.total } });
      }
      if (name === "addon.install") {
        (window as any).installed = { sha256: args.sha256, length: pieces.join("").length, pieces: pieces.length };
        return Response.json({ error: "this file is not a signed add-on" });
      }
      let said: any = { name, args };
      if (name === "addon.icon" || name === "addon.call") said = { name: `board.${name}`, args: { ...args, addon: args.name } };
      else if (name.startsWith("addon.")) said = { name: `board.${name}`, args };
      const reply = await (await real("/call", { ...init, body: JSON.stringify(said) })).json();
      if (name === "snapshot")
        reply.ok.topics = Object.fromEntries(Object.entries(reply.ok.topics).map(([topic, data]) => [topicOf(topic), alone(topic, data)]));
      return Response.json(reply);
    };
  }, DEMO.running.id);
  await page.goto("about:blank");
  await page.goto(bridge.url);
}

test("a board's own page has its add-ons, and works them", async ({ page, bridge }) => {
  await openBoardPage(page, bridge);
  await page.locator('[data-solo-nav="addons"]').click(SETTLE);
  await expect(page.locator('[data-panel="addons"] [data-addon]')).toHaveCount(6, SETTLE);
  const state = (name: string) => page.locator(`[data-addon="${name}"] [data-addon-state]`);

  await page.locator('[data-addon="every-part"]').click();
  await expect(page.locator('[data-addon-section="Slots"] [data-addon-row="9"]')).toBeVisible(SETTLE);
  await page.locator("[data-addon-disable]").click();
  await expect(state("every-part")).toHaveAttribute("data-addon-state", "stopped", SETTLE);
  await page.locator("[data-addon-enable]").click();
  await expect(state("every-part")).toHaveAttribute("data-addon-state", "running", SETTLE);

  // A camera given to it and taken back.
  const camera = page.locator('[data-addon-camera="lemnos:cam0"]');
  const holder = camera.locator("[data-addon-camera-holder]");
  await camera.getByRole("button", { name: "Give to Every part" }).click(SETTLE);
  await expect(holder).toHaveText("Every part", SETTLE);
  await camera.getByRole("button", { name: "Take back" }).click();
  await expect(holder).toHaveText("No one", SETTLE);

  // An add-on's whole name is on its button, however long.
  const give = camera.locator("button");
  await give.evaluate((b) => (b.firstChild!.textContent = "Give to an add-on that has quite a long name of its own"));
  await page.setViewportSize({ width: 1100, height: 800 });
  const inside = await give.evaluate((b) => {
    const [own, column] = [b.getBoundingClientRect(), b.parentElement!.getBoundingClientRect()];
    return { whole: b.scrollWidth <= b.clientWidth, across: own.right <= column.right + 0.5, down: own.bottom <= b.closest(".tr")!.getBoundingClientRect().bottom + 0.5 };
  });
  expect(inside).toEqual({ whole: true, across: true, down: true });

  // An add-on's own page is at the address this page came from: this computer may not resolve the board's .local name.
  await page.locator('[data-addon="own-ui"]').click();
  await expect(page.locator("[data-addon-web] iframe")).toHaveAttribute("src", "http://127.0.0.1:5801/", SETTLE);

  // A change nobody here asked for.
  await bridge.call("board.addon.disable", { id: DEMO.running.id, name: "keys-only" });
  await expect(state("keys-only")).toHaveAttribute("data-addon-state", "stopped", SETTLE);

  // An install: the file goes in pieces, whole and by its hash, and the board's refusal is shown.
  const file = Buffer.from(Uint8Array.from({ length: 100_000 }, (_, i) => (i * 7) & 255));
  const [chooser] = await Promise.all([page.waitForEvent("filechooser"), page.locator("[data-addon-install]").click()]);
  await chooser.setFiles({ name: "made-up.addon", mimeType: "application/octet-stream", buffer: file });
  await expect(page.locator("[data-addon-install-said]")).toContainText("this file is not a signed add-on", SETTLE);
  expect(await page.evaluate(() => (window as any).installed)).toEqual({
    sha256: createHash("sha256").update(file).digest("hex"),
    length: file.length,
    pieces: 3,
  });
});
