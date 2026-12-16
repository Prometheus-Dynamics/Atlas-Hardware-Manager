// Clean Settings screen E2E: Security toggle, keep-last-N, channel, theme persistence across
// restart, trusted key add/details/remove, support bundle, zero Robot section, and zero overflow.
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Locator, Page, Route } from "@playwright/test";
import { DEMO, SETTLE, SIZES, demoSettled, expect, expectNoOverflow, startBridge, test } from "./bridge";

const open = async (page: Page) => {
  await demoSettled(page);
  await page.locator("aside.side").getByText("Settings").click();
  await expect(page.locator("header.top h1")).toHaveText("Settings");
};

test("Settings has no Robot section and persists security, keep-last, channel, and theme across restart", async ({ browser }) => {
  const dataDir = mkdtempSync(join(tmpdir(), "atlas-e2e-"));
  const first = await startBridge(dataDir);
  const page = await browser.newPage();
  await page.goto(first.url);
  await open(page);

  await expect(page.locator(".main")).not.toContainText("Practice field");
  const sw = page.locator('[data-panel="security"]').getByRole("switch");
  await expect(sw).toHaveAttribute("aria-checked", "false");
  await sw.click();
  await expect(sw).toHaveAttribute("aria-checked", "true");

  await page.getByLabel("Default keep-last slots").selectOption("5");
  await page.locator('[data-channel="beta"]').click();
  await page.locator('[data-theme-choice="light"]').click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");

  await expect
    .poll(async () => ((await first.call("snapshot")) as { topics: { settings: unknown } }).topics.settings, SETTLE)
    .toEqual({ keep_last: 5, security: true, channel: "beta", theme: "light" });
  await first.stop();

  const second = await startBridge(dataDir);
  await page.goto(second.url);
  await open(page);
  await expect(page.locator('[data-panel="security"]').getByRole("switch")).toHaveAttribute("aria-checked", "true");
  await expect(page.getByLabel("Default keep-last slots")).toHaveValue("5");
  await expect(page.locator('[data-channel="beta"]')).toHaveClass(/\bon\b/);
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await page.close();
  await second.stop();
  rmSync(dataDir, { recursive: true, force: true });
});

// The installed release and a dev build share these files (2026-12-09). A settings file a newer Atlas saved is never
// read as this build's own: it is moved aside whole, the defaults are used, and the app says so once.
test("settings a newer Atlas saved are set aside, not read, and the app says so once", async ({ browser }) => {
  const dataDir = mkdtempSync(join(tmpdir(), "atlas-e2e-"));
  mkdirSync(join(dataDir, "data"), { recursive: true });
  writeFileSync(join(dataDir, "data", "settings.json"), JSON.stringify({ format: 9, keep_last: 7, security: true }));
  const first = await startBridge(dataDir);
  const page = await browser.newPage();
  await page.goto(first.url);
  await demoSettled(page);
  const notice = page.locator("[data-app-notice]");
  await expect(notice).toHaveCount(1, SETTLE);
  await expect(notice).toContainText("a newer Atlas saved it, in settings format 9");
  await expect(notice).toContainText("settings.json.format-9");
  expect(existsSync(join(dataDir, "data", "settings.json.format-9"))).toBe(true);
  await open(page);
  await expect(page.locator('[data-panel="security"]').getByRole("switch")).toHaveAttribute("aria-checked", "false");
  await notice.getByRole("button", { name: "Dismiss message" }).click();
  await expect(notice).toHaveCount(0);
  await first.stop();

  // Said once: the next start has nothing to say.
  const second = await startBridge(dataDir);
  await page.goto(second.url);
  await demoSettled(page);
  await expect(page.locator("[data-app-notice]")).toHaveCount(0);
  await page.close();
  await second.stop();
  rmSync(dataDir, { recursive: true, force: true });
});

test("trusted key can be added, inspected, and removed, and support bundle writes cleanly", async ({ app, bridge }) => {
  await open(app);
  const sec = app.locator('[data-panel="security"]');
  await expect(sec.locator("[data-key]")).toHaveCount(1);

  await bridge.call("sim.pick_key", {});
  await sec.getByRole("button", { name: "Add key…" }).click();
  await expect(sec.locator("[data-key]")).toHaveCount(2);

  const mine = sec.locator('[data-key="0807060504030201"]');
  await mine.getByRole("button", { name: "Details" }).click();
  await sec.getByRole("button", { name: "Remove key" }).click();
  await sec.getByRole("button", { name: "Confirm remove" }).click();
  await expect(sec.locator("[data-key]")).toHaveCount(1);

  await app.getByRole("button", { name: "Text bundle" }).click();
  await expect(app.locator("[data-bundle]")).toContainText("Bundle written", SETTLE);
  await app.getByRole("button", { name: /Export Diagnostics \(\.zip\)/i }).click();
  await expect(app.locator("[data-diagnostics-modal]")).toBeVisible(SETTLE);
  await app.locator("[data-confirm-export-diag]").click();
  await expect(app.locator('[data-panel="diagnostics"]')).toContainText("Diagnostics archive", SETTLE);
});

for (const size of SIZES) {
  test(`settings screen does not overflow at ${size.width}x${size.height}`, async ({ app }) => {
    await app.setViewportSize(size);
    await open(app);
    await expectNoOverflow(app);
  });
}

// No team is built in: a fresh app shows no team number and no NT4 server until the person sets one (they were team
// 6390's, 10.63.90.2). Typing a team fills its server; that team is then the default.
for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });
    test(`a fresh app has no built-in team or NT4 server (${colorScheme})`, async ({ app }) => {
      await open(app);
      await expect(app.getByLabel("Default FRC Team Number")).toHaveValue("");
      await expect(app.getByLabel("NT4 FRC Team Number")).toHaveValue("");
      await expect(app.getByLabel("NT4 Server Address")).toHaveValue("");
      await expect(app.locator("main, body")).not.toContainText(/6390|10\.63\.90/);
      await app.locator("aside.side").getByText("All devices").click();
      await app.locator(`.tr.dev[data-device="${DEMO.running.id}"]`).click();
      await app.locator('[data-ws="system"]').click();
      await app.locator('[data-ws="orion"]').click();
      await expect(app.locator('[data-workspace="orion"], main').first()).toBeVisible();
      await expect(app.locator("main, body")).not.toContainText(/6390|10\.63\.90/);
      await app.locator("aside.side").getByText("Settings").click();
      // The outgoing Topics form has the same accessible labels until hash navigation completes.
      await expect(app.locator("header.top h1")).toHaveText("Settings");
      const settings = app.locator('[data-panel="orion-nt4"]');
      await settings.getByLabel("NT4 FRC Team Number").fill("1234");
      await expect(settings.getByLabel("NT4 FRC Team Number")).toHaveValue("1234");
      await expect(settings.getByLabel("NT4 Server Address")).toHaveValue("team/1234");
      await app.getByLabel("Default FRC Team Number").fill("1234");
      await app.getByLabel("Default FRC Team Number").press("Tab");
      await app.reload();
      await open(app);
      await expect(app.getByLabel("Default FRC Team Number")).toHaveValue("1234");
    });
  });
}

test("NT4 waits for the current board on Topics and the second Settings visit", async ({ app }) => {
  // Hold the real reply until the controls have been checked. No delay or mock configuration.
  async function pending(panel: Locator, call: "board.nt4.get" | "board.nt4.set", click: Locator) {
    let release!: () => void;
    let received!: () => void;
    const held = new Promise<void>((resolve) => (release = resolve));
    const arrived = new Promise<void>((resolve) => (received = resolve));
    const hold = async (route: Route) => {
      if (route.request().postDataJSON()?.name !== call) return route.fallback();
      const response = await route.fetch();
      received();
      await held;
      await route.fulfill({ response });
    };
    await app.route("**/call", hold);
    try {
      await click.click();
      await arrived;
      await expect(panel.getByLabel("NT4 FRC Team Number")).toBeDisabled();
      await expect(panel.getByLabel("NT4 Server Address")).toBeDisabled();
      await expect(panel.locator("[data-nt4-apply]")).toBeDisabled();
    } finally {
      release();
    }
    // Unrouting while the reply is held lets Playwright handle it before fulfill.
    await expect(panel.getByLabel("NT4 FRC Team Number")).toBeEnabled(SETTLE);
    await app.unroute("**/call", hold);
  }

  await open(app);
  const settings = app.locator('[data-panel="orion-nt4"]');
  const topics = app.locator('[data-workspace="orion"]');
  await expect(settings.getByLabel("NT4 FRC Team Number")).toBeEnabled(SETTLE);
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="system"]').click();
  await pending(topics, "board.nt4.get", app.locator('[data-ws="orion"]'));
  await topics.getByLabel("NT4 FRC Team Number").fill("4321");
  await expect(topics.getByLabel("NT4 Server Address")).toHaveValue("team/4321");
  await pending(settings, "board.nt4.get", app.locator("aside.side").getByText("Settings"));
  await expect(app.locator("header.top h1")).toHaveText("Settings");
  await expect(settings.getByLabel("NT4 FRC Team Number")).toHaveValue("");
  await settings.getByLabel("NT4 FRC Team Number").fill("1234");
  await expect(settings.getByLabel("NT4 Server Address")).toHaveValue("team/1234");
  await pending(settings, "board.nt4.set", settings.locator("[data-nt4-apply]"));
  await expect(settings.getByLabel("NT4 FRC Team Number")).toHaveValue("1234");
  await expect(settings.getByLabel("NT4 Server Address")).toHaveValue("team/1234");
});

// The board's NT4 and host name settings. On a board whose helios-api offers them over Orion (the simulated one), the
// board checks them: its words show and it keeps what it had. The NT4 client is switched off by its own control. A
// team out of range is caught by the form, in the board's words, before anything is sent. A node without helios-api
// is set through Orion's own features, the form's values being the whole configuration.
const nt4 = async (bridge: { call(name: string, args?: unknown): Promise<unknown> }, id: string) =>
  (await bridge.call("board.nt4.get", { id })) as { mode: string; server: string | null; connected_server: string | null; period_ms: number };

async function openBoardSettings(app: Page, id: string) {
  await open(app);
  const pick = app.getByLabel("Target board for Orion and NT4 settings");
  if (await pick.count()) await pick.selectOption(id);
  await expect(app.locator("[data-nt4-apply]")).toBeEnabled(SETTLE);
}

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });
    test(`a board's helios-api decides its NT4 and host name, and Off switches the client off (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      const id = DEMO.running.id;
      await demoSettled(app);
      await bridge.call("sim.node", { helios: true });
      await openBoardSettings(app, id);
      const team = app.getByLabel("NT4 FRC Team Number");
      const apply = app.locator("[data-nt4-apply]");

      await team.fill("1234");
      await apply.click();
      await expect(app.locator(".main")).toContainText("Applied NT4 settings live", SETTLE);
      expect(await nt4(bridge, id)).toMatchObject({ mode: "client", server: "team/1234" });

      await expect(app.locator("[data-nt4-peer]")).toContainText("192.0.2.42:5810");
      await bridge.call("board.nt4.set", { id, period_ms: 35 });
      expect(await nt4(bridge, id)).toMatchObject({ server: "team/1234", period_ms: 35 });

      // Caught by the form in the board's words; nothing is sent and the board keeps its server.
      await team.fill("25600");
      await apply.click();
      await expect(app.locator(".main")).toContainText("team 25600 is not a team number (1 to 25599)");
      expect((await nt4(bridge, id)).server).toBe("team/1234");

      const clientMode = app.getByRole("radiogroup", { name: "NT4 client mode" });
      await expect(clientMode.getByRole("radio", { name: "On", exact: true })).toHaveAttribute("aria-checked", "true");
      await clientMode.getByRole("radio", { name: "Off", exact: true }).click();
      await expect(clientMode.getByRole("radio", { name: "Off", exact: true })).toHaveAttribute("aria-checked", "true");
      await apply.click();
      await expect(app.locator(".main")).toContainText("Applied NT4 settings live", SETTLE);
      expect(await nt4(bridge, id)).toMatchObject({ mode: "off", server: null });

      // The board's own refusal, in its words; its name stays.
      const host = app.getByLabel("Board Hostname");
      const was = ((await bridge.call("board.hostname.get", { id })) as { hostname: string }).hostname;
      await host.fill("bench.local");
      await app.locator("[data-hostname-apply]").click();
      await expect(app.locator(".main")).toContainText(
        "`bench.local` is not a network name: up to 63 letters, digits and `-`, not starting or ending with `-`",
        SETTLE,
      );
      expect(((await bridge.call("board.hostname.get", { id })) as { hostname: string }).hostname).toBe(was);
    });

    test(`a node without helios-api is set by Orion's own NT4, the form as its whole configuration (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      const id = DEMO.running.id;
      await openBoardSettings(app, id);
      await app.getByLabel("NT4 FRC Team Number").fill("1234");
      await app.getByLabel("NT4 Publish Period ms").fill("40");
      await app.locator("[data-nt4-apply]").click();
      await expect(app.locator(".main")).toContainText("Applied NT4 settings live", SETTLE);
      expect(await nt4(bridge, id)).toMatchObject({ mode: "client", server: "team/1234", period_ms: 40 });
      await bridge.call("board.nt4.set", { id, period_ms: 50 });
      expect(await nt4(bridge, id)).toMatchObject({ server: "team/1234", period_ms: 50, connected_server: "192.0.2.42:5810" });
      await app.getByLabel("NT4 Server Address").fill("10.12.34.2:5810");
      await expect(app.getByLabel("NT4 FRC Team Number")).toHaveValue("");
      await app.locator("[data-nt4-apply]").click();
      await expect.poll(async () => (await nt4(bridge, id)).server, SETTLE).toBe("10.12.34.2:5810");
      await expect(app.getByLabel("NT4 FRC Team Number")).toHaveValue("");
      await expect(app.locator("[data-nt4-peer]")).toContainText("10.12.34.2:5810");
      await app.getByRole("radiogroup", { name: "NT4 client mode" }).getByRole("radio", { name: "Off", exact: true }).click();
      await app.locator("[data-nt4-apply]").click();
      await expect.poll(async () => (await nt4(bridge, id)).mode, SETTLE).toBe("off");
      expect((await nt4(bridge, id)).connected_server).toBeNull();
      await expect(app.locator("[data-nt4-peer]")).toHaveCount(0);
    });
  });
}

test("Built-in Orion/USB Gateway starts loopback-only and toggles LAN sharing live", async ({ app }) => {
  await open(app);
  const panel = app.locator('[data-panel="usb-gateway"]');
  await expect(panel).toBeVisible();
  await expect(panel.locator("[data-usb-gw-status]")).toContainText("Loopback", SETTLE);
  await expect(panel.locator("[data-usb-gw-url]")).toHaveText(/^orion\+tcp:\/\/127\.0\.0\.1:\d+$/);

  const lan = panel.locator("[data-usb-gw-lan]");
  await expect(lan).not.toBeChecked();
  await lan.click();
  await expect(panel.locator("[data-usb-gw-status]")).toContainText("LAN Shared · 0.0.0.0:", SETTLE);
  await expect(lan).toBeChecked();
  await expectNoOverflow(app);

  await lan.click();
  await expect(panel.locator("[data-usb-gw-status]")).toContainText("Loopback · 127.0.0.1:", SETTLE);
  await expect(lan).not.toBeChecked();
});

test("Settings' Online Docs address starts at the docs on dev, can be emptied to show stills only, and goes back with Default", async ({ app }) => {
  await open(app);
  const card = app.locator("[data-docs-online]");
  const field = card.getByLabel("Online docs address");
  await expect(field).toHaveValue(/^https:\/\/raw\.githubusercontent\.com\/.+\/dev\/apps\/docs\/public$/);
  await expect(card.getByRole("button", { name: "Default" })).toHaveCount(0);
  await field.click();
  await field.fill("");
  await field.press("Tab");
  await expect(field).toHaveValue("");
  const back = card.getByRole("button", { name: "Default" });
  await expect(back).toBeVisible();
  await back.click();
  await expect(field).toHaveValue(/\/dev\/apps\/docs\/public$/);
  await expect(back).toHaveCount(0);
  await expectNoOverflow(app);
});

test("NT4 topics preserve a team, a custom port and a literal server across edits", async ({ app, bridge }) => {
  const id = DEMO.running.id;
  await demoSettled(app);
  await bridge.call("board.nt4.set", { id, server: "team/6390:5900" });
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="system"]').click();
  await app.locator('[data-ws="orion"]').click();
  const team = app.getByLabel("NT4 FRC Team Number");
  const server = app.getByLabel("NT4 Server Address");
  const apply = app.locator("[data-nt4-apply]");
  await expect(team).toHaveValue("6390", SETTLE);
  await expect(server).toHaveValue("team/6390:5900");
  await apply.click();
  await expect(app.locator(".main")).toContainText("Applied NT4 live", SETTLE);
  expect((await nt4(bridge, id)).server).toBe("team/6390:5900");
  await server.fill("10.63.90.2:5810");
  await expect(team).toHaveValue("");
  await apply.click();
  await expect.poll(async () => (await nt4(bridge, id)).server, SETTLE).toBe("10.63.90.2:5810");
  await expect(team).toHaveValue("");
  await team.fill("6390");
  await apply.click();
  await expect.poll(async () => (await nt4(bridge, id)).server, SETTLE).toBe("team/6390");
  await expect(app.locator("[data-nt4-peer]")).toContainText("192.0.2.42:5810");
});
