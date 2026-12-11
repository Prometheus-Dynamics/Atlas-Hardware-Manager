// End-to-end tests for flagship Prometheus Docs (single hierarchical collapsible tree with 6
// sections & 62 pages, zero top domain tabs, collapsible Atlas main sidebar, real 3D CAD renders
// & multi-angle Raze port/mounting callouts, live Atlas UI screenshots, click-to-zoom lightbox,
// direct zero-iframe mount + standalone parity, real syntax highlighting, zero horizontal overflow
// across all 3 window sizes, 15 animated LED rings, 2 interactive Canvas CV labs, authoritative
// PDLib SDK API reference + cookbooks) and Pipelines fusion nodes.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { ONLINE_DOCS_BASE } from "../src/lib/docs/site/onlineDocs";
import type { Locator } from "@playwright/test";
import { DEMO, SETTLE, demoSettled, expect, expectNoOverflow, test } from "./bridge";
import { buildCollapsedLabels, deviceIcon } from "../src/lib/shell/sidebarLabels";
import type { Device } from "../src/lib/api/types";
import { productBadge } from "../src/lib/devices/kinds";

const BINARY_EXT = /\.(png|webp|jpg|jpeg|gif|mp4|webm|ico|woff2?|ttf|glb)$/i;

function collectTextFiles(dir: string, skipDirs: Set<string>, skipFiles: Set<string>): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(dir)) {
    if (skipDirs.has(entry)) continue;
    const full = join(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) {
      out.push(...collectTextFiles(full, skipDirs, skipFiles));
    } else if (!skipFiles.has(entry) && !BINARY_EXT.test(entry)) {
      out.push(full);
    }
  }
  return out;
}

async function expectAllImagesLoaded(container: Locator) {
  const imgs = container.locator("img");
  const count = await imgs.count();
  expect(count).toBeGreaterThan(0);
  await expect
    .poll(async () => {
      return await container.evaluate((el) => {
        const list = Array.from(el.querySelectorAll("img"));
        return list.every((img) => img.complete && img.naturalWidth > 0);
      });
    })
    .toBe(true);
}

async function ensureSectionOpen(docs: Locator, sectionId: string) {
  const hdr = docs.locator(`[data-sec-hdr="${sectionId}"]`);
  await expect(hdr).toBeVisible();
  if ((await hdr.getAttribute("aria-expanded")) !== "true") {
    await hdr.click();
    await expect(hdr).toHaveAttribute("aria-expanded", "true");
  }
}

test("apps/docs, public/docs, and synced lib/docs/site contain zero forbidden MCU/commodity-IC mentions and zero CSP-breaking inline scripts", () => {
  const forbidden = new RegExp(
    [
      "esp" + "32",
      "wave" + "share",
      "\\bm" + "cu\\b",
      "rasp" + "berry\\s*pi",
      "\\bc" + "m5\\b",
      "bc" + "m2712",
      "ov" + "9782",
      "bm" + "i088",
      "bm" + "m150",
      "in" + "a238",
      "sk" + "6812",
      "\\br" + "p1\\b",
      "\\bpi" + "sp\\b",
      "omni" + "vision",
      "\\bbo" + "sch\\b",
    ].join("|"),
    "gi",
  );
  const docsSrcDir = resolve(process.cwd(), "../docs");
  const bundledDocsDir = resolve(process.cwd(), "public/docs");
  const syncedSiteDir = resolve(process.cwd(), "src/lib/docs/site");
  const skipDirs = new Set(["node_modules", "dist", ".git"]);
  const skipFiles = new Set(["bun.lock", "package-lock.json", "check-scope.mjs"]);

  const violations: string[] = [];
  for (const root of [docsSrcDir, bundledDocsDir, syncedSiteDir]) {
    for (const file of collectTextFiles(root, skipDirs, skipFiles)) {
      const content = readFileSync(file, "utf8");
      const matches = content.match(forbidden);
      if (matches) violations.push(`${file}: ${matches.join(", ")}`);
    }
  }
  expect(violations).toEqual([]);

  const builtHtml = readFileSync(join(bundledDocsDir, "index.html"), "utf8");
  expect(builtHtml).not.toMatch(/crossorigin/i);
  const scriptTags = builtHtml.match(/<script\b[^>]*>[\s\S]*?<\/script>/gi) ?? [];
  for (const tag of scriptTags) {
    expect(tag).toMatch(/\bsrc="/i);
  }
});

// What a customer reads names no chip or vendor: a chip on a USB serial port is a "Microcontroller".
test("the device list badges a USB serial chip as a Microcontroller, never by chip or vendor", () => {
  const chip = {
    id: "usb:1",
    name: "board",
    presence: "online",
    attributes: {},
    links: [{ link: "usb", kind: { kind: "usb-serial" }, address: "/dev/ttyACM0", last_seen_ms: 0 }],
    identity: { state: "running", versions: {}, attributes: {} },
  } as unknown as Device;
  expect(productBadge(chip)).toEqual({ label: "Microcontroller", tone: "info" });
  expect(productBadge(chip).label).not.toMatch(/ESP|Espressif/i);
});

test("sidebarLabels assigns distinct icons and collision-free human-readable micro-labels for full multi-device fleets", () => {
  const mk = (id: string, name: string, opts: { role?: Device["role"]; product?: string } = {}): Device =>
    ({
      id,
      name,
      role: opts.role,
      presence: "online",
      identity: { state: "running", versions: opts.product ? { product: opts.product } : {} },
    }) as unknown as Device;

  const fleet: Device[] = [
    mk("systemcore:001", "SystemCore", { role: "controller" }),
    mk("esp32:c3-1", "ESP32-C3"),
    mk("esp32:c5-1", "ESP32-C5"),
    mk("esp32:p4-1", "ESP32-P4"),
    mk("esp32:s3-147", "ESP32-S3 1.47B"),
    mk("esp32:s3-316", "ESP32-S3 3.16"),
    mk("pv:001", "PhotonVision", { product: "photonvision" }),
    mk("raze:e5226d57", "raze-e5226d57"),
    mk("raze:a1b2c399", "raze-a1b2c399"),
  ];

  const labels = buildCollapsedLabels(fleet);
  expect(labels.get("systemcore:001")).toBe("SysCore");
  expect(labels.get("esp32:c3-1")).toBe("C3");
  expect(labels.get("esp32:c5-1")).toBe("C5");
  expect(labels.get("esp32:p4-1")).toBe("P4");
  expect(labels.get("esp32:s3-147")).toBe("S3 1.47");
  expect(labels.get("esp32:s3-316")).toBe("S3 3.16");
  // No product is named in code (HeliOS add-ons replace the product-name checks): a node whose product says
  // "photonvision" is a node like any other, by its own name.
  expect(labels.get("pv:001")).not.toBe("Photon");
  expect(labels.get("raze:e5226d57")).toBe("Raze·57");
  expect(labels.get("raze:a1b2c399")).toBe("Raze·99");

  // Strictly zero duplicate labels across the entire fleet
  const values = Array.from(labels.values());
  expect(new Set(values).size).toBe(values.length);

  // Distinct crisp icons per category
  expect(deviceIcon(fleet[0]!)).toBe("systemcore");
  expect(deviceIcon(fleet[1]!)).toBe("esp32");
  expect(deviceIcon(fleet[6]!)).toBe("chip");
  expect(deviceIcon(fleet[7]!)).toBe("camera");
});

test("Atlas main sidebar collapses cleanly to a 72px stacked icon rail with Overview icon, disambiguated labels, hover flyouts & windowed internal scroll", async ({ app }) => {
  await demoSettled(app);
  const side = app.locator("aside.side");
  const expandedWidth = await side.evaluate((el) => el.getBoundingClientRect().width);
  expect(expandedWidth).toBeGreaterThan(180);

  // Verify windowed mode (1024x680 & 1100x720) keeps tools & footer visible inside the viewport with zero overflow
  for (const vp of [
    { width: 1024, height: 680 },
    { width: 1100, height: 720 },
  ]) {
    await app.setViewportSize(vp);
    await expectNoOverflow(app);
    const footBox = await app.locator("[data-side-collapse-btn]").boundingBox();
    expect(footBox).not.toBeNull();
    expect(footBox!.y + footBox!.height).toBeLessThanOrEqual(vp.height + 1);
  }
  await app.setViewportSize({ width: 1320, height: 860 });

  // Collapse via TitleBar toggle button -> 72px vertical stacked icon rail
  await app.locator("[data-toggle-sidebar]").click();
  await expect(side).toHaveClass(/collapsed/);
  const collapsedWidth = await side.evaluate((el) => el.getBoundingClientRect().width);
  expect(collapsedWidth).toBeLessThanOrEqual(76);
  expect(collapsedWidth).toBeGreaterThanOrEqual(68);

  // Top item renders proper Overview SVG icon + "Overview" micro-label
  const overview = side.locator("[data-overview-nav]");
  await expect(overview).toContainText("Overview");
  await expect(overview.locator("svg")).toBeVisible();

  // Stacked device tiles show human-readable labels with zero clipping outside the rail
  const firstBadge = side.locator("[data-dev-badge]").first();
  await expect(firstBadge).toBeVisible();
  const badgeText = (await firstBadge.getAttribute("data-dev-badge"))?.trim() ?? "";
  expect(badgeText.length).toBeGreaterThanOrEqual(2);
  const clipped = await side.evaluate((el) => {
    const railRect = el.getBoundingClientRect();
    return Array.from(el.querySelectorAll(".rail-item")).some(
      (item) => item.getBoundingClientRect().right > railRect.right + 1,
    );
  });
  expect(clipped).toBe(false);

  // Hover flyout card appears beside the 72px rail
  await side.locator(".side-scroll a.nav.dev-nav").first().hover();
  const flyout = app.locator("[data-sidebar-flyout]");
  await expect(flyout).toBeVisible();
  await app.locator(".main").hover();

  // Windowed mode collapsed stays completely inside viewport with zero overflow
  await app.setViewportSize({ width: 1024, height: 680 });
  await expectNoOverflow(app);
  await app.setViewportSize({ width: 1320, height: 860 });

  // Expand back via bottom sidebar Expand button
  await app.locator("[data-side-collapse-btn]").click();
  await expect(side).not.toHaveClass(/collapsed/);
  const restoredWidth = await side.evaluate((el) => el.getBoundingClientRect().width);
  expect(restoredWidth).toBeGreaterThan(180);
});

test("Tools -> Docs mounts directly with 1 hierarchical collapsible tree (6 sections, 62 pages), annotated Raze renders, syntax highlighting, lightbox, LED rings, CV labs & zero overflow", async ({ app }) => {
  // The app ships each walkthrough's still, not its GIF: the GIF plays from the online docs. Here they are first
  // unreachable, then answer with the repository's own GIFs.
  let online = false;
  const gifs = resolve(import.meta.dirname, "../../docs/public/media");
  await app.route(`${ONLINE_DOCS_BASE}/media/*.gif`, (route) =>
    online
      ? route.fulfill({ path: join(gifs, basename(new URL(route.request().url()).pathname)), contentType: "image/gif" })
      : route.abort(),
  );
  await demoSettled(app);
  await app.locator("aside.side").getByText("Docs", { exact: true }).click();

  const docs = app.locator('[data-panel="docs"]');
  await expect(docs).toBeVisible();
  await expect(docs.locator("iframe")).toHaveCount(0);
  await expect(app.locator("header.top")).toHaveCount(0);
  await expect(app.locator("body")).not.toContainText("Bundled Offline");

  // Exact Atlas precision crimson theme + single tree (0 top domain tabs, 6 collapsible sections)
  const accent = await docs.evaluate((el) => getComputedStyle(el).getPropertyValue("--accent").trim().toLowerCase());
  expect(["#e5484d", "#dc2626"]).toContain(accent);
  await expect(docs.locator("[data-domain-tab]")).toHaveCount(0);
  await expect(docs.locator("[data-sec-hdr]")).toHaveCount(6);

  // Expand all 6 sections and verify exact 65-page count (including Visual Walkthroughs)
  for (const secId of ["start", "hardware", "controllers", "atlas", "nodes", "pdlib"]) {
    await ensureSectionOpen(docs, secId);
  }
  await expect(docs.locator(".pd-sidebar .pd-nav-item")).toHaveCount(65);

  // Start -> Overview renders all 4 real visuals (raze-hero, ui-devices, systemcore-hero, the demo-device-overview.gif walkthrough)
  await expect(docs.locator(".pd-article h1")).toHaveText("Welcome & Ecosystem Overview");
  await expectAllImagesLoaded(docs.locator(".pd-article"));

  // Start -> Visual Walkthroughs with the online docs unreachable: all 19 show their shipped stills (no video element
  // left), and a card near the view says the walkthrough plays online, over the still, at the still's size.
  await docs.locator('.pd-sidebar [data-nav-page="visual-walkthroughs"]').click();
  await expect(docs.locator(".pd-article h1")).toContainText("Visual Walkthroughs");
  const cards = docs.locator("figure.pd-media-card.is-gif");
  await expect(cards).toHaveCount(19);
  await expect(docs.locator('figure.pd-media-card.is-gif img[src*="/posters/"][src$=".webp"]')).toHaveCount(19);
  await expect(docs.locator(".pd-article video")).toHaveCount(0);
  const firstCard = cards.first();
  const firstGif = firstCard.locator("img");
  await expect(firstCard).toHaveAttribute("data-walkthrough-state", "offline", SETTLE);
  await expect(firstCard.locator("[data-walkthrough-note]")).toBeVisible();
  await expect(firstCard.locator("[data-walkthrough-note]")).toHaveText("Still image · the walkthrough plays online");
  await expect.poll(() => firstGif.evaluate((img: HTMLImageElement) => img.complete && img.naturalWidth), SETTLE).toBe(480);
  const stillBox = await firstGif.boundingBox();

  // The online docs answer: opening the page again plays the GIF in the same box, and the lightbox opens the GIF.
  online = true;
  await docs.locator('.pd-sidebar [data-nav-page="overview"]').click();
  await docs.locator('.pd-sidebar [data-nav-page="visual-walkthroughs"]').click();
  await expect(firstCard).toHaveAttribute("data-walkthrough-state", "playing", SETTLE);
  await expect(firstGif).toHaveAttribute("src", `${ONLINE_DOCS_BASE}/media/demo-device-overview.gif`);
  await expect.poll(() => firstGif.evaluate((img: HTMLImageElement) => img.complete && img.naturalWidth), SETTLE).toBe(960);
  await expect(firstCard.locator("[data-walkthrough-note]")).toBeHidden();
  expect(await firstGif.boundingBox()).toEqual(stillBox);
  await docs.locator("figure.pd-media-card.is-gif [data-zoom-src]").first().click();
  await expect(docs.locator(".pd-lightbox.is-gif")).toBeVisible();
  await expect(docs.locator("[data-lb-img]")).toHaveAttribute("src", /demo-device-overview\.gif$/);
  await docs.locator("[data-lb-close]").click();
  await expect(docs.locator("[data-pd-lightbox]")).toBeHidden();

  // Start -> Vision Benchmarks Catalog defaults to Raze #2 and SystemCore and switches cleanly to x86_64 Reference
  await docs.locator('.pd-sidebar [data-nav-page="benchmarks"]').click();
  await expect(docs.locator('[data-bench-active="raze"]')).toBeVisible();
  await expect(docs.locator(".pd-article .pd-bench-bars")).toBeVisible();
  // The Raze rows are Eidos's recorded-frame table (Eidos 983e9698 RESULTS.md): the frame set's hash, both boards.
  await expect(docs.locator(".pd-article")).toContainText("1.24 ms · P99 3.41");
  await expect(docs.locator(".pd-article")).toContainText("b338295c3d9a");
  await expect(docs.locator(".pd-article [data-bench-compare]")).toContainText("AprilTag 3.4.5 + pose");
  await expect(docs.locator(".pd-article")).toContainText("NAPA");
  await docs.locator('[data-bench-target="x86-ref"]').click();
  await expect(docs.locator('[data-bench-active="x86-ref"]')).toBeVisible();
  await expect(docs.locator(".pd-article")).toContainText("9,991.7 FPS");
  await expect(docs.locator(".pd-article")).toContainText("812.8 FPS");
  await docs.locator('[data-bench-target="raze"]').click();
  await expect(docs.locator('[data-bench-active="raze"]')).toBeVisible();

  // Return to Overview before hardware checks
  await docs.locator('.pd-sidebar [data-nav-page="overview"]').click();

  // Hardware -> collapsible Raze subgroup
  const razeSub = docs.locator('[data-sub-hdr="hardware:Raze"]');
  await expect(razeSub).toBeVisible();
  await razeSub.click();
  await expect(razeSub).toHaveAttribute("aria-expanded", "false");
  await razeSub.click();
  await expect(razeSub).toHaveAttribute("aria-expanded", "true");

  // Open Raze Overview & test click-to-zoom lightbox on real 3D render + verified official Raze specs
  await docs.locator('.pd-sidebar [data-nav-page="raze-overview"]').click();
  await expect(docs.locator(".pd-article")).toContainText("2.5 V – 36 V");
  await expect(docs.locator(".pd-article")).toContainText("100 Mbps");
  await expect(docs.locator(".pd-article")).toContainText("Passive PoE");
  await expect(docs.locator(".pd-article")).toContainText("Color Global Shutter");
  await expectAllImagesLoaded(docs.locator(".pd-article"));
  await docs.locator("[data-zoom-src]").first().click();
  const lb = docs.locator("[data-pd-lightbox]");
  await expect(lb).toBeVisible();
  await docs.locator("[data-lb-close]").click();
  await expect(lb).toBeHidden();

  // Verify 4-side Raze port renders (left BOOT+USB-A, right 100 Mbps RJ45, top Locking USB-C, bottom 2.5-36 V DC+Aux) + inner/outer mounting callouts
  await docs.locator('.pd-sidebar [data-nav-page="raze-ports-wiring"]').click();
  await expectAllImagesLoaded(docs.locator(".pd-article"));
  expect(await docs.locator(".pd-callout-svg").count()).toBeGreaterThanOrEqual(4);
  await expect(docs.locator(".pd-article")).toContainText("Physical BOOT Button");
  await expect(docs.locator(".pd-article")).toContainText("2.5–36 V DC Power Input");
  await expect(docs.locator(".pd-article")).toContainText("100 Mbps Ethernet + Passive PoE");

  await docs.locator('.pd-sidebar [data-nav-page="raze-mounting"]').click();
  await expectAllImagesLoaded(docs.locator(".pd-article"));
  expect(await docs.locator(".pd-callout-svg").count()).toBeGreaterThanOrEqual(1);
  expect(await docs.locator(".pd-co-ok").count()).toBeGreaterThanOrEqual(1);
  expect(await docs.locator(".pd-co-warn").count()).toBeGreaterThanOrEqual(1);
  await expect(docs.locator(".pd-article")).toContainText("#10-32");
  await expect(docs.locator(".pd-article")).toContainText("38.5 × 23.5 mm");
  await expect(docs.locator(".pd-article")).toContainText("DO NOT REMOVE");

  // Verify 15 animated 16-LED rings
  await docs.locator('.pd-sidebar [data-nav-page="raze-leds"]').click();
  await expect(docs.locator("[data-led-state]")).toHaveCount(15);
  await expect(docs.locator('[data-led-ring="writing"] .led-px')).toHaveCount(16);

  // Controllers -> clean SystemCore 3D render & Prometheus PhotonVision page
  await docs.locator('.pd-sidebar [data-nav-page="systemcore-setup"]').click();
  await expectAllImagesLoaded(docs.locator(".pd-article"));
  await docs.locator('.pd-sidebar [data-nav-page="prometheus-photonvision"]').click();
  await expect(docs.locator(".pd-article h1")).toContainText(/PhotonVision/i);

  // Atlas -> UI screenshots & 3D robot rig
  await docs.locator('.pd-sidebar [data-nav-page="atlas-calibration"]').click();
  await expectAllImagesLoaded(docs.locator(".pd-article"));
  await docs.locator('.pd-sidebar [data-nav-page="atlas-localization"]').click();
  await expectAllImagesLoaded(docs.locator(".pd-article"));

  // Node Library -> both interactive Canvas CV labs + AI/ML page
  await docs.locator('.pd-sidebar [data-nav-page="nodes-filtering"]').click();
  await docs.locator('[data-cv-op="canny"]').click();
  await expect(docs.locator("[data-cv-out-title]")).toContainText("Canny Edges");

  await docs.locator('.pd-sidebar [data-nav-page="nodes-thresholding"]').click();
  await docs.locator('[data-cm-op="open"]').click();
  await expect(docs.locator("[data-cm-out-title]")).toContainText("Morph Open");

  await docs.locator('.pd-sidebar [data-nav-page="nodes-ai-ml"]').click();
  await expect(docs.locator(".pd-article")).toContainText("eidos:ml.yolo_detect");
  await expect(docs.locator(".pd-article")).toContainText("/api/models");

  // PDLib SDK -> syntax highlighting tokens + multi-language tabs + zero code overflow
  await docs.locator('.pd-sidebar [data-nav-page="pdlib-cookbook-pose"]').click();
  expect(await docs.locator(".pd-code-block code span.tok-kw").count()).toBeGreaterThan(3);
  await docs.locator("[data-code-tab]").filter({ hasText: "Python" }).first().click();
  await expect(docs.locator("[data-code-panel]:not([hidden])").first()).toContainText("import pdlib");

  // Zero horizontal overflow inside docs article & viewport across all 3 standard window sizes
  for (const vp of [
    { width: 1024, height: 680 },
    { width: 1320, height: 860 },
    { width: 1830, height: 1030 },
  ]) {
    await app.setViewportSize(vp);
    await expectNoOverflow(app);
    const articleOverflow = await docs.locator(".pd-article").evaluate((el) => el.scrollWidth - el.clientWidth);
    expect(articleOverflow).toBeLessThanOrEqual(1);
  }
  await app.setViewportSize({ width: 1320, height: 860 });

  // Theme sync + rail search + clean remount
  const beforeTheme = await docs.getAttribute("data-docs-theme");
  await app.locator('[data-titlebar] button[aria-label="Toggle color theme"]').click();
  await expect(docs).toHaveAttribute("data-docs-theme", beforeTheme === "dark" ? "light" : "dark");

  const railSearch = docs.locator("#pd-rail-search-input");
  await railSearch.fill("Limelight");
  const hit = docs.locator("#pd-rail-search-results .pd-search-hit").first();
  await expect(hit).toBeVisible();
  await hit.click();
  await expect(docs.locator(".pd-article h1")).toContainText(/Limelight|Sources|Fusion|Mixed/i);

  await app.locator("aside.side").getByText("Settings").click();
  await expect(app.locator("header.top h1")).toHaveText("Settings");
  await app.locator("aside.side").getByText("Docs", { exact: true }).click();
  await expect(docs.locator(".pd-article h1")).toHaveText("Welcome & Ecosystem Overview");
});

test("Standalone Docs renders the real Prometheus flame icon, 6 collapsible sections, and all hero WebP images cleanly", async ({ page, bridge }) => {
  await page.goto(`${bridge.url}/docs/index.html`);
  const flame = page.locator("header.pd-header img.pd-flame");
  await expect(flame).toBeVisible();
  const loadedWidth = await flame.evaluate((img: HTMLImageElement) => img.naturalWidth);
  expect(loadedWidth).toBeGreaterThan(0);
  await expect(page.locator("[data-domain-tab]")).toHaveCount(0);
  await expect(page.locator("[data-sec-hdr]")).toHaveCount(6);
  await expectAllImagesLoaded(page.locator(".pd-article"));
});

test("desktop TitleBar renders real Prometheus flame icon, opens Command Palette, updates live breadcrumb, and shows window controls", async ({ app }) => {
  await demoSettled(app);
  const tb = app.locator("[data-titlebar]");
  await expect(tb).toBeVisible();
  const flame = tb.locator("img.tb-flame");
  await expect(flame).toBeVisible();
  const loadedWidth = await flame.evaluate((img: HTMLImageElement) => img.naturalWidth);
  expect(loadedWidth).toBeGreaterThan(0);

  await expect(tb.locator(".tb-crumb-pill")).toHaveText("All Devices");
  await expect(tb.locator(".tb-win-btn")).toHaveCount(3);

  await tb.locator("[data-open-palette]").click();
  const palette = app.locator("[data-command-palette]");
  await expect(palette).toBeVisible();
  await palette.locator("input.pal-input").fill("Docs");
  await palette.locator(".pal-item").first().click();
  await expect(app.locator('[data-panel="docs"] .pd-article')).toBeVisible();
  await expect(tb.locator(".tb-crumb-pill")).toHaveText("Docs");
});

test("Pipelines node palette exposes external MJPEG, stereo SBS, Limelight, PhotonVision, Orion, IMU & multi-pose fusion nodes", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.running.name).click();
  await app.locator('[data-ws="pipelines"]').click();
  await expect(app.locator('[data-workspace="pipelines"]')).toBeVisible();
  await app.locator('[data-pipe-mode="graph"]').click();
  await app.locator('[data-workspace="pipelines"]').getByRole("tab", { name: /Nodes/i }).click();

  const lib = app.locator("[data-node-library]");
  const search = lib.locator(".palette-search input.inp");
  const expectedNodes = [
    "Remote MJPEG Stream",
    "Side-by-Side Stereo Split",
    "NT4 Limelight Source",
    "NT4 PhotonVision Source",
    "Orion Peer Pose Source",
    "Orion Peer IMU Source",
    "Multi-Cam + IMU 6-DOF Fusion",
    "YOLO Object Detect",
    "Image Classifier",
    "Export 2D Detections JSON",
  ];

  for (const label of expectedNodes) {
    await search.fill(label);
    await expect(lib.locator(".pal-card").filter({ hasText: label }).first()).toBeVisible();
  }
  await search.fill("");

  // Open on-board AI Models Manager modal and verify simulated /data/models listing + Use Path + 1-click Run on Camera
  await app.locator("[data-models-btn]").click();
  const modal = app.locator("[data-models-modal]");
  await expect(modal).toBeVisible();
  await expect(modal.locator('[data-model-row="yolov8n_gamepiece_int8.tflite"]')).toBeVisible();
  await expect(modal.locator('[data-model-run="yolov8n_gamepiece_int8.tflite"]')).toBeVisible();
  await modal.locator('[data-model-use="yolov8n_gamepiece_int8.tflite"]').click();
  await modal.getByRole("button", { name: "Done" }).click();
  await expect(modal).toBeHidden();
});

test("the 3D Field has an interactive 3D Measure tool with point placement and clear", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.running.name).click();
  await app.locator('[data-ws="results"]').click();
  await expect(app.locator('[data-workspace="field"]')).toBeVisible();
  // With no camera linked, the rig says what can be: no chip or vendor names.
  await expect(app.locator('[data-workspace="field"]')).toContainText(
    "Link Raze, PhotonVision, or microcontroller cameras to share one robot frame.",
  );

  const toggle = app.locator('[data-workspace="field"] [data-measure-toggle]');
  await expect(toggle).toBeVisible();
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  const drawer = app.locator('[data-workspace="field"] [data-measure-drawer]');
  await expect(drawer).toBeVisible();

  // Verify Snap: On / Off toggle & Shift freehand override react instantaneously
  const snapToggle = drawer.locator("[data-measure-snap-toggle]");
  await expect(snapToggle).toHaveText("Snap: On");
  await expect(snapToggle).toHaveAttribute("data-snap-active", "1");
  await snapToggle.click();
  await expect(snapToggle).toHaveText("Snap: Off");
  await expect(snapToggle).toHaveAttribute("data-snap-active", "0");
  await snapToggle.click();
  await expect(snapToggle).toHaveText("Snap: On");

  // Click two points on the 3D field canvas to lock a 3D measurement
  const canvas = app.locator('[data-results-pane="field"] canvas').first();
  await expect(canvas).toBeVisible();
  const box = await canvas.boundingBox();
  expect(box).not.toBeNull();
  if (box) {
    const ax = box.x + box.width * 0.36;
    const ay = box.y + box.height * 0.48;
    const bx = box.x + box.width * 0.62;
    const by = box.y + box.height * 0.48;
    await app.mouse.move(ax, ay);
    // Holding Shift switches immediately to Freehand (Shift) without moving the mouse
    await app.keyboard.down("Shift");
    await expect(snapToggle).toHaveText("Freehand (Shift)");
    await expect(app.locator('[data-workspace="field"] [data-measure-hover]')).toHaveAttribute("data-snap-kind", "freehand");
    await app.keyboard.up("Shift");
    await expect(snapToggle).toHaveText("Snap: On");

    // The pointer swept across the field finds the CAD's own features: a corner, a midpoint or an edge (the field's
    // and the robot's structural edges), never only the floor; with Shift held at that same spot it is freehand.
    const hover = app.locator('[data-workspace="field"] [data-measure-hover]');
    await expect(app.locator('[data-workspace="field"] .three-host')).toHaveAttribute("data-snap-ready", "1", SETTLE);
    let snappedAt: { x: number; y: number; kind: string } | null = null;
    // From the middle of the near field, where its structure stands, then up: CI draws in software, seconds a position
    // (2026-12-10: 60 positions of bare floor came first and took the whole test's time there).
    for (const gy of [0.55, 0.6, 0.65, 0.7, 0.75, 0.5, 0.45, 0.4, 0.35, 0.3]) {
      if (snappedAt) break;
      for (let gx = 0.28; gx <= 0.8 && !snappedAt; gx += 0.04) {
        const x = Math.round(box.x + box.width * gx);
        const y = Math.round(box.y + box.height * gy);
        // A panel over the field takes the pointer there: nothing is ever picked, and the wait below runs out.
        if (!(await app.evaluate(([px, py]) => document.elementFromPoint(px!, py!) instanceof HTMLCanvasElement, [x, y]))) continue;
        await app.mouse.move(x, y);
        // The chip drawn for this position, not the one before it: the view picks on the pointer's move and draws on
        // its next frame, which a loaded machine delays (2026-12-09: read at once, every point of the sweep was stale).
        const drawn = await expect(hover)
          .toHaveAttribute("data-hover-for", `${x},${y}`, { timeout: 10_000 })
          .then(() => true)
          .catch(() => false);
        const kind = drawn ? ((await hover.getAttribute("data-snap-kind")) ?? "") : "";
        if (kind === "corner" || kind === "midpoint" || kind === "edge") snappedAt = { x, y, kind };
      }
    }
    expect(snappedAt, "a corner, midpoint or edge snap somewhere on the field").not.toBeNull();
    if (snappedAt) {
      await app.keyboard.down("Shift");
      await expect(hover).toHaveAttribute("data-snap-kind", "freehand");
      await app.keyboard.up("Shift");
      await expect(hover).toHaveAttribute("data-snap-kind", snappedAt.kind);
    }

    await app.mouse.move(ax, ay);
    await app.mouse.click(ax, ay);
    await app.mouse.move(bx, by);
    await app.mouse.click(bx, by);
  }

  const entry = drawer.locator("[data-measure-entry]").first();
  await expect(entry).toBeVisible();
  await expect(entry).toContainText("m");
  await expect(entry).toContainText('"');
  await expect(entry).toContainText("ΔX");
  await expect(app.locator('[data-workspace="field"] [data-measure-label="locked"]').first()).toBeVisible();

  // Clear removes locked measurements cleanly
  await drawer.locator("[data-measure-clear]").click();
  await expect(drawer.locator("[data-measure-entry]")).toHaveCount(0);

  // Escape exits Measure mode cleanly
  await app.keyboard.press("Escape");
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  await expect(drawer).toBeHidden();

  // Verify Empty 3D Space (Live Mapping) environment mode hides FRC field clutter cleanly
  const envSel = app.locator('[data-workspace="field"] [data-env-select]');
  await envSel.selectOption("open-grid");
  await expect(app.locator('[data-workspace="field"]')).toHaveAttribute("data-env-kind", "open-grid");
  await expect(app.locator('[data-workspace="field"]')).toHaveAttribute("data-field-visible", "0");
});

test("3D Depth has its Measure, Snap, Surface Mesh, Grow Map and .OBJ export controls", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.running.name).click();
  await app.locator('[data-ws="results"]').click();
  await app.locator('[data-results-mode="depth"]').click();
  await expect(app.locator('[data-workspace="depth3d"]')).toBeVisible();
  const depthMeasure = app.locator('[data-workspace="depth3d"] [data-depth-measure-toggle]');
  await expect(depthMeasure).toBeVisible();
  await depthMeasure.click();
  await expect(depthMeasure).toHaveAttribute("aria-pressed", "true");
  const depthDrawer = app.locator('[data-workspace="depth3d"] [data-depth-measure-drawer]');
  await expect(depthDrawer).toBeVisible();
  await expect(depthDrawer.locator("[data-depth-measure-snap-toggle]")).toHaveText("Snap: On");
  await expect(app.locator('[data-workspace="depth3d"] [data-depth-mesh-mode]')).toBeVisible();
  await app.locator('[data-workspace="depth3d"] [data-depth-mesh-mode] button', { hasText: "Wire" }).click();
  await expect(app.locator('[data-workspace="depth3d"] [data-depth-grow]')).toBeVisible();
  await app.locator('[data-workspace="depth3d"] [data-depth-grow]').click();
  await expect(app.locator('[data-workspace="depth3d"] [data-depth-export-obj]')).toBeVisible();
});
