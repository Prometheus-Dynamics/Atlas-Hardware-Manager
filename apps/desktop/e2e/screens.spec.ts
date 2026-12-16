// Pictures of each screen and of its mockup, for comparing the two side by side. Not a test of
// anything: it runs only when ATLAS_SCREENS_DIR names where the pictures go
// (scripts/ui-gate.sh --screens DIR). The mockups are drawn with the app's own IBM Plex files,
// which is the font the design language names; without them a mockup falls back to the system
// font and the two pictures would differ in every glyph.
import { mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import type { Page } from "@playwright/test";
import { DEMO, SETTLE, demoSettled, expect, test, type Bridge, type Scene } from "./bridge";
import { MCU_NAME, hostedWithFault } from "./hosted";

const OUT = process.env.ATLAS_SCREENS_DIR ?? "";
const MOCKUPS = resolve(import.meta.dirname, "../../../docs/mockups");
const FONTS = resolve(import.meta.dirname, "../node_modules/@fontsource");

const font = (family: string, pkg: string, weight: number) =>
  `@font-face{font-family:"${family}";font-weight:${weight};font-style:normal;src:url("${pathToFileURL(
    join(FONTS, pkg, "files", `${pkg}-latin-${weight}-normal.woff2`),
  )}") format("woff2");}`;
const PLEX = [400, 500, 600].map((w) => font("IBM Plex Sans", "ibm-plex-sans", w)).join("") + font("IBM Plex Mono", "ibm-plex-mono", 400);

/** One screen: its name, where it is in the app, what must be on it before the picture, and
 *  the mockup it is built from. Each item adds its screens here. */
export type Screen = { name: string; hash: string; ready: (page: Page, bridge: Bridge) => Promise<void>; mockup?: string; scene?: Scene };

const BOARD = `#/board/${encodeURIComponent(DEMO.running.id)}`;
async function boardRead(page: Page) {
  await demoSettled(page);
  await expect(page.locator('[data-panel="readings"] .tile[data-reading]')).toHaveCount(5);
  await expect(page.locator("[data-slot]")).toHaveCount(4);
}

const FLASH = `#/flash/${encodeURIComponent(DEMO.bootRom.id)}`;
const FLASH_GADGET = `#/flash/${encodeURIComponent("rpi:SIMRPI2712A1")}`;
const DISK = `#/disk/${encodeURIComponent(DEMO.disk.id)}`;

async function bootImage(page: Page, bridge: Bridge) {
  await page.locator('[data-tab="local"]').click();
  await bridge.call("sim.pick_image", {});
  await page.locator("[data-pick-local]").click();
  await expect(page.locator("[data-flash-start]")).toBeEnabled(SETTLE);
}

async function diskImage(page: Page, bridge: Bridge) {
  await demoSettled(page);
  await bridge.call("sim.pick_image", {});
  await page.getByRole("button", { name: "Choose image…" }).click();
  await expect(page.locator('[data-panel="image"]')).toHaveAttribute("data-image", "ready");
}

async function diskReady(page: Page, bridge: Bridge) {
  await diskImage(page, bridge);
  await expect(page.locator("[data-disk]")).toHaveCount(1);
}

const ROBOT = `#/robot/${encodeURIComponent("Practice field")}`;
const SYSTEMCORE = `#/systemcore/${encodeURIComponent(DEMO.controller.id)}`;

async function settingsOpen(page: Page) {
  await demoSettled(page);
  await expect(page.locator('[data-panel="keys"] [data-key]')).toHaveCount(1);
  await expect(page.locator('[data-panel="support"] dd').first()).toContainText("atlas.log");
}

export const SCREENS: Screen[] = [
  {
    // A served microcontroller with its previous fault open (hosted.spec.ts).
    name: "board-mcu",
    hash: "#/devices",
    ready: async (page, bridge) => {
      await hostedWithFault(page, bridge);
      await page.locator("[data-last-fault]").click();
      await expect(page.locator("[data-fault-text]")).toBeVisible();
    },
  },
  {
    // The served chip's Update: its row on the Flash page, a firmware chosen and written, the board served again.
    name: "flash-esp",
    hash: "#/devices",
    ready: async (page, bridge) => {
      await demoSettled(page);
      await bridge.call("sim.mcu", { plug: "bench-c5", plain: "ESP-ROM:esp32c5\r\n" });
      const entry = page.locator("aside.side").getByText(MCU_NAME, { exact: true });
      await expect(entry).toBeVisible(SETTLE);
      await entry.click();
      await page.locator("[data-open-update]").click();
      await expect(page.locator("[data-esp-target]")).toBeVisible(SETTLE);
      await bridge.call("sim.pick_firmware", { name: "bench-c5-esp32c5.bin" });
      await page.locator("[data-esp-pick]").click();
      await expect(page.locator("[data-esp-firmware]")).toBeVisible();
      await page.locator("[data-esp-flash]").click();
      await expect(page.locator('[data-esp-op="done"]')).toBeVisible(SETTLE);
      await expect(page.locator('[data-stage="reconnect"]')).toHaveAttribute("data-stage-state", "done", SETTLE);
      // The stage bars fill by a width transition: the picture waits for it to end.
      await page.waitForFunction(() => document.getAnimations().every((a) => !(a instanceof CSSTransition) || a.playState === "finished"));
    },
  },
  {
    name: "settings",
    hash: "#/settings",
    mockup: "settings.html",
    ready: async (page, bridge) => {
      await settingsOpen(page);
      // A key of the person's own, and one check on record, as the mockup shows a filled page.
      await bridge.call("sim.pick_key", {});
      await page.getByRole("button", { name: "Add key…" }).click();
      await expect(page.locator('[data-panel="keys"] [data-key]')).toHaveCount(2);
      await bridge.call("sim.pick_image", {});
      await page.evaluate(() => (location.hash = "#/flash"));
      await page.getByRole("button", { name: "Choose image…" }).click();
      await expect(page.locator('[data-panel="image"]')).toHaveAttribute("data-image", "ready");
      await page.evaluate(() => (location.hash = "#/settings"));
      await expect(page.locator('[data-panel="checks"] .tr')).toHaveCount(1);
      // A release feed that has nothing newer, checked: the mockup's "checked just now".
      await bridge.call("sim.feed", { state: "nothing", kind: "deb" });
      await page.getByRole("button", { name: "Check for updates" }).click();
      await expect(page.locator("[data-update]")).toHaveText("up to date");
    },
  },
  {
    name: "settings-no-source",
    hash: "#/settings",
    ready: async (page) => {
      await settingsOpen(page);
      await expect(page.locator("[data-update-controls]")).toHaveText("no update source configured");
    },
  },
  {
    name: "settings-update-downloading",
    hash: "#/settings",
    ready: async (page, bridge) => {
      await settingsOpen(page);
      await bridge.call("sim.feed", { state: "newer", kind: "deb", hold: true });
      await page.getByRole("button", { name: "Check for updates" }).click();
      await page.getByRole("button", { name: "Download" }).click();
      await expect(page.locator("[data-update] .bar")).toBeVisible();
      await expect(page.locator("[data-update]")).toContainText("25%");
    },
  },
  {
    name: "settings-update-ready",
    hash: "#/settings",
    ready: async (page, bridge) => {
      await settingsOpen(page);
      await bridge.call("sim.feed", { state: "newer", kind: "deb" });
      await page.getByRole("button", { name: "Check for updates" }).click();
      await page.getByRole("button", { name: "Download" }).click();
      await expect(page.getByRole("button", { name: "Open installer" })).toBeVisible();
    },
  },
  {
    name: "settings-update-refused",
    hash: "#/settings",
    ready: async (page, bridge) => {
      await settingsOpen(page);
      await bridge.call("sim.feed", { state: "stranger", kind: "deb" });
      await page.getByRole("button", { name: "Check for updates" }).click();
      await expect(page.locator("[data-update]")).toContainText("no valid signature");
    },
  },
  {
    name: "settings-update-retrying",
    hash: "#/settings",
    ready: async (page, bridge) => {
      await settingsOpen(page);
      await bridge.call("sim.feed", { state: "down", kind: "deb" });
      await page.getByRole("button", { name: "Check for updates" }).click();
      await expect(page.getByRole("button", { name: "Stop" })).toBeVisible();
    },
  },
  {
    name: "settings-key",
    hash: "#/settings",
    ready: async (page, bridge) => {
      await settingsOpen(page);
      await bridge.call("sim.pick_key", {});
      await page.getByRole("button", { name: "Add key…" }).click();
      await page.locator('[data-key="0807060504030201"]').getByRole("button", { name: "Details" }).click();
      await page.getByRole("button", { name: "Remove…" }).click();
      await page.locator('[data-panel="security"]').getByRole("switch").click();
      await page.getByRole("button", { name: "Make support bundle" }).click();
      await expect(page.locator("[data-bundle]")).toBeVisible();
    },
  },
  {
    name: "robot",
    hash: ROBOT,
    mockup: "robot.html",
    ready: async (page) => {
      await demoSettled(page);
      await expect(page.locator("[data-robot-device]")).toHaveCount(2);
    },
  },
  {
    name: "robot-quiet",
    hash: ROBOT,
    ready: async (page, bridge) => {
      await demoSettled(page);
      await bridge.call("sim.set_online", { id: DEMO.radio.id, online: false });
      // The simulated robot network keeps a connect's answer for one second (SIM_ROBOT_CACHE_FOR).
      await expect(page.locator(`[data-robot-device="${DEMO.radio.id}"] .chip.off`)).toBeVisible(SETTLE);
    },
  },
  {
    name: "systemcore",
    hash: SYSTEMCORE,
    mockup: "systemcore.html",
    ready: async (page) => {
      await demoSettled(page);
      await expect(page.locator('[data-panel="device"] dd').first()).toHaveText("SystemCore");
    },
  },
  {
    name: "devices",
    hash: "#/devices",
    mockup: "devices.html",
    ready: async (page) => {
      await demoSettled(page);
      await expect(page.locator(".tr.dev")).toHaveCount(6);
    },
  },
  {
    name: "devices-empty",
    hash: "#/devices",
    mockup: "devices-empty.html",
    scene: "empty",
    ready: async (page) => {
      await expect(page.locator(".empty-box")).toBeVisible();
    },
  },
  // States of the device list the mockups do not draw: scanning switched off (the dashed chip,
  // and the box's own sentence when nothing is there), and a link that is not answering.
  {
    name: "devices-scan-off",
    hash: "#/devices",
    ready: async (page) => {
      await demoSettled(page);
      await expect(page.locator(".tr.dev")).toHaveCount(7);
      await page.locator(".ph").getByRole("button", { name: "Pause" }).click();
      await expect(page.locator(".ph [data-scan]")).toHaveText("Scanning is off");
    },
  },
  {
    name: "devices-empty-scan-off",
    hash: "#/devices",
    scene: "empty",
    ready: async (page) => {
      await expect(page.locator(".empty-box")).toBeVisible();
      await page.locator(".ph").getByRole("button", { name: "Pause" }).click();
      await expect(page.locator(".empty-box")).toContainText("Scanning is off");
    },
  },
  {
    name: "devices-link-failing",
    hash: "#/devices",
    ready: async (page, bridge) => {
      await demoSettled(page);
      await expect(page.locator(".tr.dev")).toHaveCount(7);
      await bridge.call("sim.disk", { broken: true });
      await expect(page.locator(".tr[data-link]")).toHaveCount(1);
    },
  },
  // The board page as the mockup draws it: a slot being written, a trial running, a fallback, a
  // pinned slot and a removal being confirmed in place, with the board's log beside them.
  {
    name: "board",
    hash: BOARD,
    mockup: "board.html",
    ready: async (page, bridge) => {
      await boardRead(page);
      for (const line of ["boot: slot-4 confirmed as default", "system: reboot requested from Atlas", "warn: camera: 2 frames dropped in the last 60 s", "boot: trial boot of slot-3, waiting for confirm", "update: slot-5: writing started"])
        await bridge.call("sim.node", { log: line });
      await page.locator('[data-slot="slot-3"]').getByRole("button", { name: "Boot into" }).click();
      await expect(page.locator('[data-slot="slot-3"] .chip.warn')).toBeVisible();
      await bridge.call("sim.node", { hold_installs: true });
      await bridge.call("sim.pick_os_image", { slot: "slot-5", version: "2026.11.14" });
      await page.getByRole("button", { name: "Install…" }).click();
      await expect(page.locator("[data-install]")).toBeVisible();
      await page.locator('[data-slot="slot-1"]').getByRole("button", { name: "Remove" }).click();
      await expect(page.locator(".lines .ln").nth(4)).toBeVisible();
      // A line, not a dot: the first tile's sparkline holds nine samples (they arrive one a second).
      const spark = page.locator('[data-panel="readings"] .tile[data-reading]').first().locator("svg.spark path").last();
      await expect.poll(async () => ((await spark.getAttribute("d")) ?? "").split("L").length, SETTLE).toBeGreaterThanOrEqual(9);
    },
  },
  {
    name: "board-idle",
    hash: BOARD,
    ready: async (page) => {
      await boardRead(page);
      // Locate is off with its reason (no board offers one); Reboot is on (the board's restart device).
      await expect(page.locator("header.top [data-not-offered]")).toHaveText("This board doesn't offer locate.");
      await expect(page.locator("header.top").getByRole("button", { name: "Reboot" })).toBeEnabled();
    },
  },
  {
    name: "board-hardware",
    hash: BOARD,
    ready: async (page) => {
      await boardRead(page);
      await page.locator('[data-panel="dock"] .tabbar').getByText("Hardware", { exact: true }).click();
      await expect(page.locator("[data-device]")).toHaveCount(7);
    },
  },
  // No board offers files yet: the tab says so in one sentence.
  {
    name: "board-files",
    hash: BOARD,
    ready: async (page) => {
      await boardRead(page);
      await page.locator('[data-panel="dock"] .tabbar').getByText("Files", { exact: true }).click();
      await expect(page.locator('[data-panel="dock"] .pane-files')).toHaveText("This board doesn't offer files yet.");
    },
  },
  // A board whose file has no restart device: Reboot is off beside Locate, with the reason in words.
  {
    name: "board-no-reboot",
    hash: BOARD,
    ready: async (page, bridge) => {
      await boardRead(page);
      await bridge.call("sim.node", { remove_device: "reboot" });
      await expect(page.locator("header.top").getByRole("button", { name: "Reboot" })).toBeDisabled();
      await expect(page.locator("header.top [data-not-offered]")).toHaveText("This board doesn't offer locate or reboot.");
    },
  },
  {
    name: "board-offline",
    hash: BOARD,
    ready: async (page, bridge) => {
      await boardRead(page);
      await bridge.call("sim.set_online", { id: DEMO.running.id, online: false });
      await expect(page.locator("header.top .chip.off")).toBeVisible();
    },
  },
  {
    name: "board-failed-install",
    hash: BOARD,
    ready: async (page, bridge) => {
      await boardRead(page);
      await bridge.call("sim.pick_os_image", { slot: "slot-9", version: "2026.12.1", board: "another-board" });
      await page.getByRole("button", { name: "Install…" }).click();
      await expect(page.locator('[data-install="failed"]')).toBeVisible();
    },
  },
  {
    name: "board-plain",
    hash: "#/devices",
    scene: "plain",
    ready: async (page) => {
      await page.locator("aside.side").getByText("board", { exact: true }).click();
      await expect(page.locator('[data-slots-state="none"]')).toBeVisible();
    },
  },
  // The flash flow, on the simulated gadget board: drawn once its first boot runs the slot. The
  // mockup shows a write in progress.
  {
    name: "flash",
    hash: FLASH_GADGET,
    mockup: "flash.html",
    ready: async (page, bridge) => {
      await demoSettled(page);
      await bridge.call("sim.gadget", { plug: true, mode: "lemnos" });
      await bootImage(page, bridge);
      await page.locator("[data-flash-start]").click();
      await expect(page.locator('[data-flash-chip="booted"]')).toBeVisible(SETTLE);
    },
  },
  {
    name: "flash-failed",
    hash: FLASH,
    mockup: "flash-failed.html",
    ready: async (page, bridge) => {
      await bootImage(page, bridge);
      await bridge.call("sim.rom", { silent: 400 });
      await page.locator("[data-flash-start]").click();
      await bridge.ready({ flash: { step: "loader", attempt: 6 } });
      await expect(page.locator("[data-flash-error]")).toBeVisible(SETTLE);
      await expect(page.locator("[data-retry-time]")).toBeVisible(SETTLE);
    },
  },
  {
    name: "flash-stopped",
    hash: FLASH,
    ready: async (page, bridge) => {
      await bootImage(page, bridge);
      await bridge.call("sim.rom", { silent: 400 });
      await page.locator("[data-flash-start]").click();
      await page.getByRole("button", { name: "Pause retries" }).click();
      await expect(page.locator('[data-stage="loader"]')).toHaveAttribute("data-stage-state", "stopped", SETTLE);
    },
  },
  {
    name: "flash-idle",
    hash: FLASH,
    ready: async (page) => {
      await demoSettled(page);
      await expect(page.locator("[data-bootloader-notice]")).toBeVisible();
    },
  },
  {
    name: "flash-ready",
    hash: FLASH,
    ready: bootImage,
  },
  {
    name: "flash-refused",
    hash: FLASH,
    ready: async (page, bridge) => {
      await demoSettled(page);
      await page.locator('[data-tab="local"]').click();
      await bridge.call("sim.pick_image", { broken: true, name: "notes.img" });
      await page.getByRole("button", { name: "Choose image…" }).click();
      await expect(page.locator('[data-picked-image]')).toContainText("Refused", SETTLE);
    },
  },
  {
    name: "flash-none",
    hash: "#/flash",
    scene: "empty",
    ready: async (page) => {
      await expect(page.getByLabel("Target device", { exact: true })).toContainText("No board connected");
    },
  },
  {
    name: "flash-disk",
    hash: DISK,
    mockup: "flash-disk.html",
    ready: async (page, bridge) => {
      await diskImage(page, bridge);
      await bridge.call("sim.disk", { stick: true });
      await expect(page.locator("[data-disk]")).toHaveCount(2);
      await page.locator("[data-foot]").getByRole("button", { name: "Erase and write…" }).click();
      await expect(page.locator("[data-foot] .q")).toBeVisible();
    },
  },
  {
    name: "flash-disk-idle",
    hash: DISK,
    ready: async (page) => {
      await demoSettled(page);
      await expect(page.locator("[data-disk]")).toHaveCount(1);
    },
  },
  {
    name: "flash-disk-writing",
    hash: DISK,
    ready: async (page, bridge) => {
      await diskReady(page, bridge);
      await bridge.call("sim.disk", { hold: true });
      await page.locator("[data-foot]").getByRole("button", { name: "Erase and write…" }).click();
      await page.locator("[data-foot]").getByRole("button", { name: "Erase and write", exact: true }).click();
      await expect(page.locator("[data-foot]")).toHaveAttribute("data-foot", "writing");
    },
  },
  {
    name: "flash-disk-done",
    hash: DISK,
    ready: async (page, bridge) => {
      await diskReady(page, bridge);
      await page.locator("[data-foot]").getByRole("button", { name: "Erase and write…" }).click();
      await page.locator("[data-foot]").getByRole("button", { name: "Erase and write", exact: true }).click();
      await expect(page.locator("[data-foot]")).toHaveAttribute("data-foot", "done");
    },
  },
  {
    name: "flash-disk-none",
    hash: "#/disk",
    scene: "empty",
    ready: async (page) => {
      await expect(page.locator('[data-panel="disks"] .empty-box')).toBeVisible();
    },
  },
];

test.describe("pictures", () => {
  test.skip(OUT === "", "set ATLAS_SCREENS_DIR to take pictures");
  for (const scheme of ["dark", "light"] as const) {
    for (const screen of SCREENS) {
      test.describe(() => {
        test.use({ scene: screen.scene ?? "demo" });
        test(`${screen.name} (${scheme})`, async ({ app, bridge }) => {
        mkdirSync(OUT, { recursive: true });
        await app.emulateMedia({ colorScheme: scheme });
        await app.evaluate((hash) => (location.hash = hash), screen.hash);
        await screen.ready(app, bridge);
        await app.evaluate(() => document.fonts.ready);
        await app.screenshot({ path: join(OUT, `${screen.name}-${scheme}.png`) });
        });
      });
      if (screen.mockup) {
        test(`${screen.name} mockup (${scheme})`, async ({ page }) => {
          mkdirSync(OUT, { recursive: true });
          await page.emulateMedia({ colorScheme: scheme });
          await page.goto(pathToFileURL(join(MOCKUPS, screen.mockup!)).href);
          await page.addStyleTag({ content: PLEX });
          await page.evaluate(() => document.fonts.ready);
          await page.screenshot({ path: join(OUT, `${screen.name}-${scheme}-mockup.png`) });
        });
      }
    }
  }
});
