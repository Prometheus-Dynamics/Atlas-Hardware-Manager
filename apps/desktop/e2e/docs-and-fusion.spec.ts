// End-to-end tests for flagship Prometheus Docs (5-domain scalable IA, real 3D CAD renders &
// live Atlas UI screenshots, click-to-zoom lightbox, direct zero-iframe mount + standalone parity,
// real Prometheus flame icon, Atlas precision crimson theme, 15 animated LED rings, interactive
// CV visualizers, authoritative PDLib SDK API reference) and Pipelines fusion nodes.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, resolve } from "node:path";
import type { Locator } from "@playwright/test";
import { DEMO, demoSettled, expect, expectNoOverflow, test } from "./bridge";

const BINARY_EXT = /\.(png|webp|jpg|jpeg|gif|ico|woff2?|ttf|glb)$/i;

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

test("apps/docs, public/docs, and synced lib/docs/site contain zero forbidden mentions and zero CSP-breaking inline scripts", () => {
  const forbidden = new RegExp(["esp" + "32", "wave" + "share", "m" + "cu"].join("|"), "gi");
  const docsSrcDir = resolve(process.cwd(), "../docs");
  const bundledDocsDir = resolve(process.cwd(), "public/docs");
  const syncedSiteDir = resolve(process.cwd(), "src/lib/docs/site");
  const skipDirs = new Set(["node_modules", "dist", ".git"]);
  const skipFiles = new Set(["bun.lock", "package-lock.json"]);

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

test("Tools -> Docs mounts directly with 5 domains, nested Hardware tree, real 3D/UI media, lightbox, LED rings, CV labs & full PDLib SDK docs", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText("Docs", { exact: true }).click();

  const docs = app.locator('[data-panel="docs"]');
  await expect(docs).toBeVisible();
  await expect(docs.locator("iframe")).toHaveCount(0);
  await expect(app.locator("header.top")).toHaveCount(0);
  await expect(app.locator("body")).not.toContainText("Bundled Offline");

  // Exact Atlas precision crimson theme + 5 top-level domains
  const accent = await docs.evaluate((el) => getComputedStyle(el).getPropertyValue("--accent").trim().toLowerCase());
  expect(["#e5484d", "#dc2626"]).toContain(accent);
  await expect(docs.locator("[data-domain-tab]")).toHaveCount(5);

  // Start -> Overview showcase renders all 3 real WebP visuals (raze-hero, systemcore-hero, ui-devices)
  await expect(docs.locator(".pd-article h1")).toHaveText("Welcome & Prometheus Ecosystem");
  await expectAllImagesLoaded(docs.locator(".pd-article"));

  // Switch to Hardware domain -> verify nested collapsible subgroups & real 3D renders
  await docs.locator('[data-domain-tab="hardware"]').click();
  await expect(docs.locator(".pd-article h1")).toHaveText("Hardware Lineup & Comparison");
  await expectAllImagesLoaded(docs.locator(".pd-article"));
  await expect(docs.locator("[data-sub-hdr]")).toHaveCount(3);

  // Collapse & re-expand Raze subgroup
  const razeSub = docs.locator('[data-sub-hdr="hardware:Raze"]');
  await razeSub.click();
  await expect(razeSub).toHaveAttribute("aria-expanded", "false");
  await razeSub.click();
  await expect(razeSub).toHaveAttribute("aria-expanded", "true");

  // Open Raze Overview & test click-to-zoom lightbox on real 3D render
  await docs.locator('.pd-sidebar [data-nav-page="raze-overview"]').click();
  await expectAllImagesLoaded(docs.locator(".pd-article"));
  await docs.locator("[data-zoom-src]").first().click();
  const lb = docs.locator("[data-pd-lightbox]");
  await expect(lb).toBeVisible();
  await docs.locator("[data-lb-close]").click();
  await expect(lb).toBeHidden();

  // Verify SystemCore 3D render & 15 animated 16-LED rings
  await docs.locator('.pd-sidebar [data-nav-page="systemcore-overview"]').click();
  await expectAllImagesLoaded(docs.locator(".pd-article"));

  await docs.locator('.pd-sidebar [data-nav-page="raze-leds"]').click();
  await expect(docs.locator("[data-led-state]")).toHaveCount(15);
  await expect(docs.locator('[data-led-ring="writing"] .led-px')).toHaveCount(16);

  // Switch to Atlas domain -> verify real Atlas UI screenshots & 3D robot rig
  await docs.locator('[data-domain-tab="atlas"]').click();
  await expectAllImagesLoaded(docs.locator(".pd-article"));
  await docs.locator('.pd-sidebar [data-nav-page="atlas-calibration"]').click();
  await expectAllImagesLoaded(docs.locator(".pd-article"));
  await docs.locator('.pd-sidebar [data-nav-page="atlas-localization"]').click();
  await expectAllImagesLoaded(docs.locator(".pd-article"));

  // Switch to Node Library -> verify both interactive Canvas CV labs
  await docs.locator('[data-domain-tab="nodes"]').click();
  await docs.locator('.pd-sidebar [data-nav-page="nodes-filters"]').click();
  await docs.locator('[data-cv-op="canny"]').click();
  await expect(docs.locator("[data-cv-out-title]")).toContainText("Canny Edges");

  await docs.locator('.pd-sidebar [data-nav-page="nodes-color-morphology"]').click();
  await docs.locator('[data-cm-op="open"]').click();
  await expect(docs.locator("[data-cm-out-title]")).toContainText("Morph Open");

  // Switch to PDLib SDK domain -> verify authoritative Java/C++20/Python/Rust reference pages
  await docs.locator('[data-domain-tab="pdlib"]').click();
  await expect(docs.locator(".pd-sidebar .pd-nav-item")).toHaveCount(7);
  await docs.locator('.pd-sidebar [data-nav-page="pdlib-java"]').click();
  await expect(docs.locator(".pd-article")).toContainText("ca.pd.lib.wpilib.PDGeometry");
  await docs.locator('.pd-sidebar [data-nav-page="pdlib-cpp"]').click();
  await expect(docs.locator(".pd-article")).toContainText("pdlib::wpilib::to_pose2d");
  await docs.locator('.pd-sidebar [data-nav-page="pdlib-multi-camera"]').click();
  await docs.locator("[data-code-tab]").filter({ hasText: "Rust" }).first().click();
  await expect(docs.locator("[data-code-panel]:not([hidden])").first()).toContainText("use pdlib::");

  // Theme sync + rail search + clean remount
  const beforeTheme = await docs.getAttribute("data-docs-theme");
  await app.locator('[data-titlebar] button[aria-label="Toggle color theme"]').click();
  await expect(docs).toHaveAttribute("data-docs-theme", beforeTheme === "dark" ? "light" : "dark");

  const railSearch = docs.locator("#pd-rail-search-input");
  await railSearch.fill("Limelight");
  const hit = docs.locator("#pd-rail-search-results .pd-search-hit").first();
  await expect(hit).toBeVisible();
  await hit.click();
  await expect(docs.locator(".pd-article h1")).toContainText(/Limelight|PhotonVision|Sources|Fusion/i);

  await app.locator("aside.side").getByText("Settings").click();
  await expect(app.locator("header.top h1")).toHaveText("Settings");
  await app.locator("aside.side").getByText("Docs", { exact: true }).click();
  await expect(docs.locator(".pd-article h1")).toHaveText("Welcome & Prometheus Ecosystem");
  await expectNoOverflow(app);
});

test("Standalone Docs renders the real Prometheus flame icon and all hero WebP images cleanly", async ({ page, bridge }) => {
  await page.goto(`${bridge.url}/docs/index.html`);
  const flame = page.locator("header.pd-header img.pd-flame");
  await expect(flame).toBeVisible();
  const loadedWidth = await flame.evaluate((img: HTMLImageElement) => img.naturalWidth);
  expect(loadedWidth).toBeGreaterThan(0);
  await expect(page.locator("[data-domain-tab]")).toHaveCount(5);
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
  ];

  for (const label of expectedNodes) {
    await search.fill(label);
    await expect(lib.locator(".pal-card").filter({ hasText: label }).first()).toBeVisible();
  }
  await search.fill("");
});
