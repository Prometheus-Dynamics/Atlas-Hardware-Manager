// End-to-end tests for direct-mounted (zero-iframe) Prometheus Docs + standalone /docs/index.html,
// real Prometheus flame icon, Atlas precision crimson theme, live animated 16-LED rings,
// interactive CV canvas visualizers, frameless desktop TitleBar, and external-stream / fusion nodes.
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

test("apps/docs, public/docs, and synced lib/docs/site contain zero out-of-scope hardware mentions and zero CSP-breaking inline scripts", () => {
  const forbidden = new RegExp(["esp" + "32", "wave" + "share", "m" + "cu"].join("|"), "gi");
  const docsSrcDir = resolve(process.cwd(), "../docs");
  const bundledDocsDir = resolve(process.cwd(), "public/docs");
  const syncedSiteDir = resolve(process.cwd(), "src/lib/docs/site");
  const skipDirs = new Set(["node_modules", "dist", ".git"]);
  const skipFiles = new Set(["bun.lock", "package-lock.json", "prometheus-flame.png"]);

  const violations: string[] = [];
  for (const root of [docsSrcDir, bundledDocsDir, syncedSiteDir]) {
    for (const file of collectFiles(root, skipDirs, skipFiles)) {
      const content = readFileSync(file, "utf8");
      const matches = content.match(forbidden);
      if (matches) violations.push(`${file}: ${matches.join(", ")}`);
    }
  }
  expect(violations).toEqual([]);

  // Built standalone HTML must have zero inline <script> blocks and zero crossorigin attributes (WebKitGTK/Tauri CSP safe)
  const builtHtml = readFileSync(join(bundledDocsDir, "index.html"), "utf8");
  expect(builtHtml).not.toMatch(/crossorigin/i);
  const scriptTags = builtHtml.match(/<script\b[^>]*>[\s\S]*?<\/script>/gi) ?? [];
  for (const tag of scriptTags) {
    expect(tag).toMatch(/\bsrc="/i);
  }
});

test("Tools -> Docs mounts directly (zero iframe), matches Atlas crimson theme, renders 25 pages, LED rings, CV visualizers, theme sync, and remounts cleanly", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText("Docs", { exact: true }).click();

  const docs = app.locator('[data-panel="docs"]');
  await expect(docs).toBeVisible();
  await expect(docs.locator("iframe")).toHaveCount(0);
  await expect(app.locator("header.top")).toHaveCount(0);
  await expect(app.locator("body")).not.toContainText("Bundled Offline");

  await expect(docs.locator(".pd-article h1")).toHaveText("Welcome & Prometheus Ecosystem");
  await expect(docs.locator(".pd-header")).toBeHidden();
  await expect(docs.locator("#pd-rail-search-input")).toBeVisible();

  // Verify Atlas precision crimson tokens & all 25 pages across 7 groups
  const accent = await docs.evaluate((el) => getComputedStyle(el).getPropertyValue("--accent").trim().toLowerCase());
  expect(["#e5484d", "#dc2626"]).toContain(accent);
  await expect(docs.locator(".pd-sidebar .pd-nav-group")).toHaveCount(7);
  await expect(docs.locator(".pd-sidebar .pd-nav-item")).toHaveCount(25);

  // Navigate to Raze LED Status Codes -> verify all 15 animated 16-LED ring visualizers
  await docs.locator('.pd-sidebar [data-nav-page="led-status-codes"]').click();
  await expect(docs.locator(".pd-article h1")).toHaveText("Raze LED Status Codes & Ring Behavior");
  await expect(docs.locator("[data-led-state]")).toHaveCount(15);
  await expect(docs.locator('[data-led-ring="writing"] .led-px')).toHaveCount(16);

  // Navigate to Filters & Preprocessing -> verify interactive CV canvas visualizer
  await docs.locator('.pd-sidebar [data-nav-page="nodes-filters"]').click();
  await expect(docs.locator('[data-cv-lab="filters"]')).toBeVisible();
  await docs.locator('[data-cv-op="canny"]').click();
  await expect(docs.locator("[data-cv-out-title]")).toContainText("Canny Edges");

  // Navigate to Color, Thresholding & Morphology -> verify interactive color/morph visualizer
  await docs.locator('.pd-sidebar [data-nav-page="nodes-color-morphology"]').click();
  await expect(docs.locator('[data-cv-lab="color-morph"]')).toBeVisible();
  await docs.locator('[data-cm-op="open"]').click();
  await expect(docs.locator("[data-cm-out-title]")).toContainText("Morph Open");

  // Navigate to Robot Localization code page -> verify Java -> Rust tab switch
  await docs.locator('.pd-sidebar [data-nav-page="localization-code"]').click();
  await docs.locator("[data-code-tab]").filter({ hasText: "Rust" }).first().click();
  await expect(docs.locator("[data-code-panel]:not([hidden])").first()).toContainText("use pdlib::");

  // Live theme toggle in TitleBar syncs Docs theme attribute cleanly
  const beforeTheme = await docs.getAttribute("data-docs-theme");
  await app.locator('[data-titlebar] button[aria-label="Toggle color theme"]').click();
  await expect(docs).toHaveAttribute("data-docs-theme", beforeTheme === "dark" ? "light" : "dark");

  // Use compact embedded rail search to jump to Limelight / Mixed Fleet docs
  const railSearch = docs.locator("#pd-rail-search-input");
  await railSearch.fill("Limelight");
  const hit = docs.locator("#pd-rail-search-results .pd-search-hit").first();
  await expect(hit).toBeVisible();
  await hit.click();
  await expect(docs.locator(".pd-article h1")).toContainText(/Limelight|Mixed Fleet|Sources|Fusion/i);

  // Navigate away to Settings and back to Docs -> confirm clean destroy & remount
  await app.locator("aside.side").getByText("Settings").click();
  await expect(app.locator("header.top h1")).toHaveText("Settings");
  await app.locator("aside.side").getByText("Docs", { exact: true }).click();
  await expect(docs.locator(".pd-article h1")).toHaveText("Welcome & Prometheus Ecosystem");
  await docs.locator('.pd-sidebar [data-nav-page="nodes-filters"]').click();
  await docs.locator('[data-cv-op="sobel"]').click();
  await expect(docs.locator("[data-cv-out-title]")).toContainText("Sobel Gradient");

  await expectNoOverflow(app);
});

test("Standalone Docs renders the real Prometheus flame icon in its top bar with zero console errors", async ({ page, bridge }) => {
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
  ];

  for (const label of expectedNodes) {
    await search.fill(label);
    await expect(lib.locator(".pal-card").filter({ hasText: label }).first()).toBeVisible();
  }
  await search.fill("");
});
