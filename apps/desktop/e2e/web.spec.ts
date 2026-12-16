// A board's own page (its helios-api serves this UI on :5800): the same Add-ons page as in the app, asked for by the
// board API's names (HeliOS api/board.toml). The simulated core takes the app's names, so what stands between here
// answers as helios-api does: the board API's calls only, its topics, and one board.
import fs from "node:fs";
import type { Page } from "@playwright/test";
import { createHash } from "node:crypto";
import { DEMO, SETTLE, demoSettled, expect, expectNoOverflow, test, type Bridge } from "./bridge";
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
  await page.locator('[data-addon-subtab="manage"]').click();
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
  await page.locator("[data-addon-install]").click();
  const modal = page.locator("[data-addon-install-modal]");
  await expect(modal).toBeVisible(SETTLE);
  await modal.locator('[data-addon-tab="local"]').click();
  const [chooser] = await Promise.all([page.waitForEvent("filechooser"), modal.locator("[data-addon-upload-local]").click()]);
  await chooser.setFiles({ name: "made-up.addon", mimeType: "application/octet-stream", buffer: file });
  await expect(page.locator("[data-addon-install-said]")).toContainText("this file is not a signed add-on", SETTLE);
  expect(await page.evaluate(() => (window as any).installed)).toEqual({
    sha256: createHash("sha256").update(file).digest("hex"),
    length: file.length,
    pieces: 3,
  });
});

const WEB_VIEWPORTS = [
  { width: 1600, height: 950 },
  { width: 1280, height: 720 },
  { width: 1920, height: 1080 },
  { width: 1024, height: 700 },
];

async function assertFullViewportFill(page: Page, selector: string, label: string, minRatio = 0.9) {
  const el = page.locator(selector).first();
  await expect(el, `${label} visible`).toBeVisible(SETTLE);
  const metrics = await el.evaluate((node) => {
    const r = node.getBoundingClientRect();
    const body = document.querySelector(".main .body");
    const bodyRows = body ? getComputedStyle(body).gridTemplateRows : "";
    return {
      width: r.width,
      height: r.height,
      vw: window.innerWidth,
      vh: window.innerHeight,
      bodyRows,
    };
  });
  expect(
    metrics.height,
    `${label} collapsed: height=${Math.round(metrics.height)}px of ${metrics.vh}px (bodyRows="${metrics.bodyRows}")`,
  ).toBeGreaterThanOrEqual(metrics.vh * minRatio);
  expect(metrics.width, `${label} width`).toBeGreaterThan(metrics.vw * 0.55);
  await expectNoOverflow(page);
}

test("standalone On-Board Web Mode fills the full viewport on every workspace and tool without collapse or clipping", async ({ page, bridge }) => {
  await page.setViewportSize({ width: 1600, height: 950 });
  await openBoardPage(page, bridge);
  await bridge.call("sim.node", { helios_catalog: true, styx: true });

  // Standalone Web Mode omits the duplicate workbench bar and uses a single `minmax(0,1fr)` body row.
  await expect(page.locator("[data-workspace-bar]")).toHaveCount(0);
  await assertFullViewportFill(page, '[data-keepalive="overview"]', "Web Overview (1600x950)");
  fs.mkdirSync("/tmp/atlas-verify", { recursive: true });
  await page.screenshot({ path: "/tmp/atlas-verify/web-overview.png" });

  // Cameras & Pipelines: Simple Mode and Graph Mode (+ built-in AprilTag Detector Node Group)
  await page.locator('[data-solo-nav="pipelines"]').click();
  await assertFullViewportFill(page, '[data-workspace="pipelines"]', "Web Pipelines Simple (1600x950)");
  await page.screenshot({ path: "/tmp/atlas-verify/web-pipelines-simple.png" });
  await page.locator('[data-pipe-mode="graph"]').click();
  await expect(page.locator("[data-graph-node]").first()).toBeVisible(SETTLE);
  await assertFullViewportFill(page, '[data-workspace="pipelines"]', "Web Pipelines Graph (1600x950)");
  await page.screenshot({ path: "/tmp/atlas-verify/web-pipelines-graph.png" });

  // Unified Results: single fast 3D workspace (no Split / separate 3D Depth / Detections sub-tabs; canvas must NEVER collapse!)
  await page.locator('[data-solo-nav="results"]').click();
  await assertFullViewportFill(page, '[data-keepalive="results"]', "Web Results 3D (1600x950)");
  await expect(page.locator("[data-results-switcher]")).toHaveCount(0);
  await expect(page.locator('[data-results-pane="field"] .three-host canvas')).toBeVisible(SETTLE);
  const resBox = await page.locator('[data-results-pane="field"] .three-host canvas').evaluate((c: HTMLCanvasElement) => {
    const r = c.getBoundingClientRect();
    return { cssW: r.width, cssH: r.height, bufW: c.width, bufH: c.height };
  });
  expect(resBox.cssW).toBeGreaterThan(200);
  expect(resBox.cssH).toBeGreaterThan(700);
  expect(resBox.bufW).toBeGreaterThan(200);
  expect(resBox.bufH).toBeGreaterThan(700);
  await page.screenshot({ path: "/tmp/atlas-verify/web-results.png" });

  // Calibration
  await page.locator('[data-solo-nav="calibration"]').click();
  await assertFullViewportFill(page, '[data-keepalive="calibration"]', "Web Calibration (1600x950)");
  await page.screenshot({ path: "/tmp/atlas-verify/web-calibration.png" });

  // Add-ons
  await page.locator('[data-solo-nav="addons"]').click();
  await assertFullViewportFill(page, '[data-panel="addons"]', "Web Add-ons (1600x950)");

  // System popover sub-tabs (Hardware, Network & NT4, Files, Logs, Updates & Slots, Terminal)
  const sysTabs: [string, string][] = [
    ["hardware", '[data-panel="hardware"]'],
    ["files", '[data-panel-files]'],
    ["logs", '[data-panel="board-logs"]'],
    ["slots", '[data-panel="slots"]'],
    ["terminal", '[data-panel="terminal"]'],
  ];
  for (const [tabId, sel] of sysTabs) {
    await page.locator('[data-solo-nav="system"]').click();
    await page.locator(`[data-solo-sys-menu] [data-solo-nav="${tabId}"]`).click();
    await assertFullViewportFill(page, sel, `Web System/${tabId} (1600x950)`);
  }

  // Standalone Web Tools (Telemetry Grid, Color Calibration, LED Studio, Docs, Atlas Logs, Settings, Network Devices)
  const webTools: { label: string; ready: string; heading?: string; sel: string }[] = [
    { label: "Telemetry Grid", ready: "header.top h1", heading: "Telemetry Grid", sel: ".main" },
    { label: "Color Calibration", ready: "header.top h1", heading: "Color Calibration", sel: ".main" },
    { label: "LED Studio", ready: '[data-page="led-studio"]', sel: '[data-page="led-studio"]' },
    { label: "Docs", ready: '[data-panel="docs"]', sel: '[data-panel="docs"]' },
    { label: "Atlas Logs", ready: "header.top h1", heading: "Atlas Logs", sel: ".main" },
    { label: "Settings", ready: "header.top h1", heading: "Settings", sel: ".main" },
    { label: "Network Devices", ready: "header.top h1", heading: "Devices", sel: ".main" },
  ];
  for (const tool of webTools) {
    const link = page.locator("aside.side a.tool-nav", { hasText: tool.label }).first();
    if ((await link.count()) > 0) {
      await link.click();
      if (tool.heading) {
        await expect(page.locator(tool.ready)).toHaveText(tool.heading, SETTLE);
      } else {
        await expect(page.locator(tool.ready)).toBeVisible(SETTLE);
      }
      await assertFullViewportFill(page, tool.sel, `Web Tool/${tool.label} (1600x950)`, 0.95);
      if (tool.label === "Settings") {
        await page.screenshot({ path: "/tmp/atlas-verify/web-settings.png" });
      }
    }
  }

  // Return to Board and verify Overview, Pipelines, Results, Calibration across all 4 browser viewports
  await page.locator(".solo-card").click();
  for (const vp of WEB_VIEWPORTS) {
    await page.setViewportSize(vp);
    const tag = `${vp.width}x${vp.height}`;
    await page.locator('[data-solo-nav="overview"]').click();
    await assertFullViewportFill(page, '[data-keepalive="overview"]', `Web Overview (${tag})`);
    await page.locator('[data-solo-nav="pipelines"]').click();
    await assertFullViewportFill(page, '[data-workspace="pipelines"]', `Web Pipelines (${tag})`);
    await page.locator('[data-solo-nav="results"]').click();
    await assertFullViewportFill(page, '[data-keepalive="results"]', `Web Results (${tag})`);
    await page.locator('[data-solo-nav="calibration"]').click();
    await assertFullViewportFill(page, '[data-keepalive="calibration"]', `Web Calibration (${tag})`);
  }
});
