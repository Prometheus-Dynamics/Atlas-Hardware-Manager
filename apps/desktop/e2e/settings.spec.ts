// Clean Settings screen E2E: Security toggle, keep-last-N, channel, theme persistence across
// restart, trusted key add/details/remove, support bundle, zero Robot section, and zero overflow.
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Page } from "@playwright/test";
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
      await app.locator('[data-ws="orion"]').click();
      await expect(app.locator('[data-workspace="orion"], main').first()).toBeVisible();
      await expect(app.locator("main, body")).not.toContainText(/6390|10\.63\.90/);
      await app.locator("aside.side").getByText("Settings").click();
      await app.getByLabel("NT4 FRC Team Number").fill("1234");
      await expect(app.getByLabel("NT4 Server Address")).toHaveValue("10.12.34.2");
      await app.getByLabel("Default FRC Team Number").fill("1234");
      await app.getByLabel("Default FRC Team Number").press("Tab");
      await app.reload();
      await open(app);
      await expect(app.getByLabel("Default FRC Team Number")).toHaveValue("1234");
    });
  });
}

// The board's NT4 and host name setters refuse what helios-api refuses, with its words, and the board keeps what it
// had. Before, a team out of range kept the old server and was applied, and a name with a dot was taken.
for (const colorScheme of ["light", "dark"] as const) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });
    test(`a board's NT4 team and host name are refused with the reason, and nothing changes (${colorScheme})`, async ({
      app,
      bridge,
    }) => {
      const id = DEMO.running.id;
      await open(app);
      const pick = app.getByLabel("Target board for Orion and NT4 settings");
      if (await pick.count()) await pick.selectOption(id);
      const team = app.getByLabel("NT4 FRC Team Number");
      await expect(team).toBeEnabled(SETTLE);

      await team.fill("1234");
      await app.locator("[data-nt4-apply]").click();
      await expect(app.locator(".main")).toContainText("Applied NT4 settings live", SETTLE);
      const before = (await bridge.call("board.nt4.get", { id })) as { server: string | null };
      expect(before.server).toBe("10.12.34.2");

      await team.fill("25600");
      await expect(app.getByLabel("NT4 Server Address")).toHaveValue("");
      await app.locator("[data-nt4-apply]").click();
      await expect(app.locator(".main")).toContainText("team 25600 is not a team number (1 to 25599)", SETTLE);
      expect(((await bridge.call("board.nt4.get", { id })) as { server: string | null }).server).toBe("10.12.34.2");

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
  });
}
