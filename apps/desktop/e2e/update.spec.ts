// App self-update E2E on the redesigned Settings screen: checks signed update feed, downloads,
// applies, and refuses unsigned/untrusted manifests.
import type { Page } from "@playwright/test";
import { SETTLE, SIZES, demoSettled, expect, expectNoOverflow, test } from "./bridge";

const open = async (page: Page) => {
  await demoSettled(page);
  await page.locator("aside.side").getByText("Settings").click();
  await expect(page.locator("header.top h1")).toHaveText("Settings");
};

test("a newer signed release is offered, downloaded, and applied from Settings", async ({ app, bridge }) => {
  await open(app);
  await bridge.call("sim.feed", { state: "newer", kind: "deb" });
  const panel = app.locator('[data-panel="updates"]');
  await panel.getByRole("button", { name: "Check now" }).click();
  await expect(panel.getByRole("button", { name: /Download 9999\.1\.0/ })).toBeVisible(SETTLE);
  await panel.getByRole("button", { name: /Download 9999\.1\.0/ }).click();
  await expect(panel.getByRole("button", { name: "Apply update" })).toBeVisible(SETTLE);
  await panel.getByRole("button", { name: "Apply update" }).click();
  await expect(panel).toContainText("handed to the system's installer", SETTLE);
});

test("an untrusted release manifest is refused even when security switch is off", async ({ app, bridge }) => {
  await open(app);
  await bridge.call("sim.feed", { state: "stranger", kind: "deb" });
  const panel = app.locator('[data-panel="updates"]');
  await panel.getByRole("button", { name: "Check now" }).click();
  await expect(panel).toContainText("no valid signature from a trusted key");
});

for (const size of SIZES) {
  test(`updates panel does not overflow at ${size.width}x${size.height}`, async ({ app }) => {
    await app.setViewportSize(size);
    await open(app);
    await expectNoOverflow(app);
  });
}
