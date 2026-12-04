// Clean Settings screen E2E: Security toggle, keep-last-N, channel, theme persistence across
// restart, trusted key add/details/remove, support bundle, zero Robot section, and zero overflow.
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { SETTLE, SIZES, demoSettled, expect, expectNoOverflow, startBridge, test } from "./bridge";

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
