// End-to-end tests for Prometheus Docs (full-bleed embedded + standalone), real flame icon,
// Atlas precision crimson theme, live animated 16-LED rings, interactive CV canvas visualizers,
// frameless desktop TitleBar, and external-stream / multi-source fusion pipeline nodes.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, resolve } from "node:path";
import { DEMO, demoSettled, expect, expectNoOverflow, test } from "./bridge";

function collectFiles(dir: string, skipDirs: Set<string>, skipFiles: Set<string>): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(dir)) {
    if (skipDirs.has(entry)) continue;
    const full = join(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) {
      out.push(...collectFiles(full, skipDirs, skipFiles));
    } else if (!skipFiles.has(entry)) {
      out.push(full);
    }
  }
  return out;
}

test("apps/docs and bundled public/docs contain zero out-of-scope hardware mentions", () => {
  const forbidden = new RegExp(["esp" + "32", "wave" + "share", "m" + "cu"].join("|"), "gi");
  const docsSrcDir = resolve(process.cwd(), "../docs");
  const bundledDocsDir = resolve(process.cwd(), "public/docs");
  const skipDirs = new Set(["node_modules", "dist", ".git"]);
  const skipFiles = new Set(["bun.lock", "package-lock.json", "prometheus-flame.png"]);

  const violations: string[] = [];
  for (const root of [docsSrcDir, bundledDocsDir]) {
    for (const file of collectFiles(root, skipDirs, skipFiles)) {
      const content = readFileSync(file, "utf8");
      const matches = content.match(forbidden);
      if (matches) violations.push(`${file}: ${matches.join(", ")}`);
    }
  }
  expect(violations).toEqual([]);
});

test("Tools -> Docs is full-bleed with zero Bundled Offline chrome, Atlas crimson theme, 25 pages, animated LED rings & interactive CV visualizers", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText("Docs", { exact: true }).click();

  // No redundant outer <header class="top"> and zero "Bundled Offline" text
  await expect(app.locator("header.top")).toHaveCount(0);
  await expect(app.locator("body")).not.toContainText("Bundled Offline");

  const frame = app.frameLocator("iframe.docs-frame");
  await expect(frame.locator("h1")).toHaveText("Welcome & Prometheus Ecosystem");
  await expect(frame.locator(".pd-header")).toBeHidden();
  await expect(frame.locator("#pd-rail-search-input")).toBeVisible();

  // Verify Atlas precision crimson tokens & all 25 pages across 7 groups
  const accent = await frame.locator(":root").evaluate((el) => getComputedStyle(el).getPropertyValue("--accent").trim().toLowerCase());
  expect(["#e5484d", "#dc2626"]).toContain(accent);
  await expect(frame.locator(".pd-sidebar .pd-nav-group")).toHaveCount(7);
  await expect(frame.locator(".pd-sidebar .pd-nav-item")).toHaveCount(25);

  // Navigate to Raze LED Status Codes -> verify all 15 animated 16-LED ring visualizers
  await frame.locator('.pd-sidebar [data-nav-page="led-status-codes"]').click();
  await expect(frame.locator("h1")).toHaveText("Raze LED Status Codes & Ring Behavior");
  await expect(frame.locator("[data-led-state]")).toHaveCount(15);
  await expect(frame.locator('[data-led-ring="writing"] .led-px')).toHaveCount(16);

  // Navigate to Filters & Preprocessing -> verify interactive CV canvas visualizer
  await frame.locator('.pd-sidebar [data-nav-page="nodes-filters"]').click();
  await expect(frame.locator('[data-cv-lab="filters"]')).toBeVisible();
  await frame.locator('[data-cv-op="canny"]').click();
  await expect(frame.locator("[data-cv-out-title]")).toContainText("Canny Edges");

  // Navigate to Color, Thresholding & Morphology -> verify interactive color/morph visualizer
  await frame.locator('.pd-sidebar [data-nav-page="nodes-color-morphology"]').click();
  await expect(frame.locator('[data-cv-lab="color-morph"]')).toBeVisible();
  await frame.locator('[data-cm-op="open"]').click();
  await expect(frame.locator("[data-cm-out-title]")).toContainText("Morph Open");

  // Navigate to Robot Localization code page -> verify Java -> Rust tab switch
  await frame.locator('.pd-sidebar [data-nav-page="localization-code"]').click();
  await frame.locator("[data-code-tab]").filter({ hasText: "Rust" }).first().click();
  await expect(frame.locator("[data-code-panel]:not([hidden])").first()).toContainText("use pdlib::");

  // Use compact embedded rail search to jump to PhotonVision & Limelight interop
  const railSearch = frame.locator("#pd-rail-search-input");
  await railSearch.fill("Limelight");
  const hit = frame.locator("#pd-rail-search-results .pd-search-hit").first();
  await expect(hit).toBeVisible();
  await hit.click();
  await expect(frame.locator("h1")).toContainText(/Limelight|Mixed Fleet|Sources|Fusion/i);

  await expectNoOverflow(app);
});

test("Standalone Docs renders the real Prometheus flame icon in its top bar", async ({ page, bridge }) => {
  await page.goto(`${bridge.url}/docs/index.html`);
  const flame = page.locator("header.pd-header img.pd-flame");
  await expect(flame).toBeVisible();
  const loadedWidth = await flame.evaluate((img: HTMLImageElement) => img.naturalWidth);
  expect(loadedWidth).toBeGreaterThan(0);
  await expect(page.locator(".pd-sidebar .pd-nav-item")).toHaveCount(25);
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

  // Open Command Palette via centered TitleBar button
  await tb.locator("[data-open-palette]").click();
  const palette = app.locator("[data-command-palette]");
  await expect(palette).toBeVisible();
  await palette.locator("input.pal-input").fill("Docs");
  await palette.locator(".pal-item").first().click();
  await expect(app.locator("iframe.docs-frame")).toBeVisible();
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
  ];

  for (const label of expectedNodes) {
    await search.fill(label);
    await expect(lib.locator(".pal-card").filter({ hasText: label }).first()).toBeVisible();
  }
  await search.fill("");
});
