// End-to-end tests for Commit 2 features:
// 1. Standalone + Embedded Prometheus Docs (`Tools -> Docs`) with strict zero-forbidden-terms scope check
// 2. Frameless desktop TitleBar interactions (Command Palette trigger, quick Docs jump, window controls)
// 3. Pipelines external-stream & multi-source fusion nodes (styx.mjpeg_source, split_sbs, Limelight/PV/Orion/IMU, multi_pose_fuse)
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
  const skipFiles = new Set(["bun.lock", "package-lock.json"]);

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

test("Tools -> Docs renders embedded Prometheus Docs offline with diagrams, search, and PDLib code tabs", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText("Docs", { exact: true }).click();
  await expect(app.locator("header.top h1")).toHaveText("Docs");

  const frame = app.frameLocator("iframe.docs-frame");
  await expect(frame.locator("h1")).toHaveText("Prometheus Dynamics Overview");
  await expect(frame.locator("svg.pd-svg")).toHaveCount(1);

  // Navigate to PDLib chapter via real pointer click and switch Java -> Rust tab
  await frame.locator(".pd-sidebar").getByText("PDLib SDK").click();
  await expect(frame.locator("h1")).toContainText("PDLib SDK");
  await frame.locator('[data-code-tab]').filter({ hasText: "Rust" }).first().click();
  await expect(frame.locator('[data-code-panel]:not([hidden])').first()).toContainText("use pdlib::");

  // Search for Limelight and jump straight to PhotonVision & Limelight Interop
  const search = frame.locator("#pd-search");
  await search.fill("Limelight");
  const hit = frame.locator(".pd-search-hit").first();
  await expect(hit).toBeVisible();
  await hit.click();
  await expect(frame.locator("h1")).toContainText("PhotonVision & Limelight Interop");
  await expect(frame.locator("svg.pd-svg")).toHaveCount(1);

  await expectNoOverflow(app);
});

test("desktop TitleBar opens Command Palette, updates live breadcrumb, and shows window controls", async ({ app }) => {
  await demoSettled(app);
  const tb = app.locator("[data-titlebar]");
  await expect(tb).toBeVisible();
  await expect(tb.locator(".tb-crumb-pill")).toHaveText("All Devices");
  await expect(tb.locator(".tb-win-btn")).toHaveCount(3);

  // Open Command Palette via centered TitleBar button
  await tb.locator("[data-open-palette]").click();
  const palette = app.locator("[data-command-palette]");
  await expect(palette).toBeVisible();
  await palette.locator("input.pal-input").fill("Docs");
  await palette.locator(".pal-item").first().click();
  await expect(app.locator("header.top h1")).toHaveText("Docs");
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
