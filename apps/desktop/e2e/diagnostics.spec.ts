// The board's diagnostics capture (HeliOS docs/diagnostics.md) on the simulated board, whose capture is HeliOS's own
// code (helios-diagnostics) on the simulated board's folders: Capture Diagnostics stands first on the line that offers
// Restart Software and Reboot, and in the board's menu; a capture is fetched, every file checked against its manifest,
// and saved where the person picks; each part's outcome is shown from the manifest. Pointer clicks only.
import { existsSync, readFileSync, statSync } from "node:fs";
import type { Page } from "@playwright/test";
import {
  type Bridge,
  DEMO,
  SETTLE,
  demoSettled,
  expect,
  expectNoOverflow,
  test,
} from "./bridge";

const BOARD = DEMO.running;
const PARTS = [
  "system",
  "units",
  "journal",
  "threads",
  "threads-root",
  "styx",
  "collected",
  "helios",
];

async function openBoard(
  app: Page,
  bridge: Bridge,
  faults: Record<string, boolean | string> = {},
) {
  await demoSettled(app);
  await bridge.call("sim.node", { helios: true, ...faults });
  await app
    .locator("aside.side")
    .getByText(BOARD.name, { exact: true })
    .click();
  await expect(app.locator("[data-board-heading]")).toHaveText(BOARD.name);
  await expect(actions(app).locator("[data-capture-diagnostics]")).toBeVisible(
    SETTLE,
  );
}

const actions = (app: Page) => app.locator("[data-board-actions]");
const outcome = (app: Page) => app.locator("[data-capture-outcome]");
const part = (app: Page, name: string) =>
  outcome(app).locator(`[data-capture-part="${name}"]`);

async function saveTo(bridge: Bridge, name: string): Promise<string> {
  return ((await bridge.call("sim.save_to", { name })) as { path: string })
    .path;
}

test("a full capture is fetched, checked against its manifest and saved where the person picks; it stands first before every restart", async ({
  app,
  bridge,
}) => {
  await openBoard(app, bridge);
  // First on the line that offers a restart, and first in the board's menu.
  const labels = await actions(app).locator("button").allInnerTexts();
  const at = (word: string) => labels.findIndex((l) => l.includes(word));
  expect(at("Capture Diagnostics")).toBeGreaterThanOrEqual(0);
  expect(at("Capture Diagnostics")).toBeLessThan(at("Restart Software"));
  expect(at("Capture Diagnostics")).toBeLessThan(at("Reboot"));
  await app.locator('[data-ws="system"]').click();
  const menu = await app
    .locator("[data-system-menu] [role='menuitem']")
    .allInnerTexts();
  const inMenu = (word: string) => menu.findIndex((l) => l.includes(word));
  expect(inMenu("Capture Diagnostics")).toBeGreaterThanOrEqual(0);
  expect(inMenu("Capture Diagnostics")).toBeLessThan(
    inMenu("Restart Software"),
  );
  await app.locator('[data-ws="system"]').click();
  await expect(app.locator("[data-system-menu]")).toHaveCount(0);

  const path = await saveTo(bridge, "full-capture.tar");
  await actions(app).locator("[data-capture-diagnostics]").click();
  await expect(outcome(app)).toHaveAttribute("data-capture-phase", "saved", {
    timeout: 40_000,
  });
  await expect(outcome(app).locator("[data-capture-words]")).toContainText(
    path,
  );
  for (const name of PARTS)
    await expect(part(app, name)).toHaveAttribute(
      "data-capture-part-state",
      "ok",
    );
  await expect(outcome(app).locator("[data-capture-why]")).toHaveCount(0);
  // The file saved is the board's archive: a tar holding the manifest and the simulated board's journal.
  expect(statSync(path).size).toBeGreaterThan(1024);
  const saved = readFileSync(path).toString("latin1");
  // Reached directly, the app is an enrolled operator, as the manifest records.
  expect(saved).toMatch(/"caller": "operator:[0-9a-f]{64}"/);
  expect(saved).toContain("/manifest.json");
  expect(saved).toContain("helios-api: serving");
  await expectNoOverflow(app);

  await outcome(app).locator("[data-capture-close]").click();
  await expect(outcome(app)).toHaveCount(0);
});

test("a part that timed out is shown as timed out, with the board's words, beside the parts kept", async ({
  app,
  bridge,
}) => {
  await openBoard(app, bridge, { diagnostics_styx_silent: true });
  const path = await saveTo(bridge, "styx-timed-out.tar");
  await actions(app).locator("[data-capture-diagnostics]").click();
  await expect(outcome(app)).toHaveAttribute("data-capture-phase", "saved", {
    timeout: 40_000,
  });
  await expect(part(app, "styx")).toHaveAttribute(
    "data-capture-part-state",
    "timed-out",
  );
  await expect(part(app, "styx")).toContainText("timed out");
  await expect(outcome(app).locator('[data-capture-why="styx"]')).toContainText(
    "did not answer within",
  );
  for (const name of PARTS.filter((n) => n !== "styx"))
    await expect(part(app, name)).toHaveAttribute(
      "data-capture-part-state",
      "ok",
    );
  expect(existsSync(path)).toBe(true);
  await expectNoOverflow(app);
});

test("a capture that arrives changed is refused and nothing is saved", async ({
  app,
  bridge,
}) => {
  await openBoard(app, bridge, { diagnostics_corrupt: true });
  const path = await saveTo(bridge, "changed.tar");
  await actions(app).locator("[data-capture-diagnostics]").click();
  await expect(outcome(app)).toHaveAttribute("data-capture-phase", "refused", {
    timeout: 40_000,
  });
  await expect(outcome(app).locator("[data-capture-words]")).toContainText(
    "arrived changed",
  );
  await expect(outcome(app).locator("[data-capture-words]")).toContainText(
    "nothing was saved",
  );
  expect(existsSync(path)).toBe(false);
  // The action is offered again at once.
  await expect(
    actions(app).locator("[data-capture-diagnostics]"),
  ).toBeEnabled();
});

// A run another node forwarded is `peer:<node>` to the board (Orion): not an operator, so the switch refuses it. The
// simulated board is reached directly; the forwarded caller is set as the board sees it (atlas-sim-node diagnostics).
test("with the board's security switch on, a caller that is not an operator is refused in the board's words", async ({
  app,
  bridge,
}) => {
  await openBoard(app, bridge, {
    diagnostics_security: true,
    diagnostics_caller: "peer:gateway",
  });
  const path = await saveTo(bridge, "refused.tar");
  await actions(app).locator("[data-capture-diagnostics]").click();
  await expect(outcome(app)).toHaveAttribute(
    "data-capture-phase",
    "refused",
    SETTLE,
  );
  await expect(outcome(app).locator("[data-capture-words]")).toContainText(
    "the board's security switch is on: a diagnostics capture is for an operator (an enrolled key, through Orion) or root on the board, not peer:gateway",
  );
  await expect(outcome(app).locator("[data-capture-part]")).toHaveCount(0);
  expect(existsSync(path)).toBe(false);
});
