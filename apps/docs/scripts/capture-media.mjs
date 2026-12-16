// Reproducible media capture script for Prometheus Dynamics Documentation.
// Generates 9 real Atlas UI screenshots (from live atlas-ui-bridge --scene demo) and
// 4 real 3D studio product renders (from Three.js + studioScene.ts + raze-case.glb & systemcore.glb)
// as crisp, compact WebP assets in apps/docs/public/media/.
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { requireOwnSession } from "./own-session.mjs";

const __dirname = dirname(fileURLToPath(import.meta.url));
const docsRoot = resolve(__dirname, "..");
const repoRoot = resolve(docsRoot, "../..");
const desktopRoot = join(repoRoot, "apps/desktop");
const outDir = join(docsRoot, "public/media");
mkdirSync(outDir, { recursive: true });

const targetRoot = process.env.CARGO_TARGET_DIR || "/mnt/nvme-wd/agy/target/atlas";
if (!process.env.PLAYWRIGHT_BROWSERS_PATH) {
  const candidates = [
    join(targetRoot, "ms-playwright"),
    join(targetRoot, "lane-ui/ms-playwright"),
  ];
  for (const c of candidates) {
    if (existsSync(c)) {
      process.env.PLAYWRIGHT_BROWSERS_PATH = c;
      break;
    }
  }
}

const require = createRequire(join(desktopRoot, "package.json"));
const { chromium } = require("@playwright/test");

function findBridgeBin() {
  const candidates = [
    join(targetRoot, "ui-bridge/atlas-ui-bridge"),
    join(targetRoot, "lane-ui/ui-bridge/atlas-ui-bridge"),
    join(targetRoot, "debug/atlas-ui-bridge"),
    join(targetRoot, "lane-ui/debug/atlas-ui-bridge"),
  ];
  for (const p of candidates) {
    if (existsSync(p)) return p;
  }
  throw new Error(`atlas-ui-bridge binary not found under ${targetRoot}. Run ./scripts/ui-gate.sh first.`);
}

function pngBufferToWebp(pngBuf, webpPath, quality = 86) {
  const tmpPng = webpPath.replace(/\.webp$/, ".tmp.png");
  writeFileSync(tmpPng, pngBuf);
  try {
    execFileSync("cwebp", ["-quiet", "-q", String(quality), "-m", "6", tmpPng, "-o", webpPath]);
  } finally {
    rmSync(tmpPng, { force: true });
  }
}

async function bridgeCall(baseUrl, name, args) {
  const reply = await (
    await fetch(`${baseUrl}/call`, {
      method: "POST",
      headers: { "Content-Type": "application/json", Origin: baseUrl },
      body: JSON.stringify({ name, args: args ?? null }),
    })
  ).json();
  if (reply.error !== undefined) throw new Error(`${name}: ${reply.error}`);
  return reply.ok;
}

/** Gives the demo board its vision catalog and starts its stored AprilTag pipeline. */
async function startLiveTags(page, baseUrl, boardId) {
  const id = decodeURIComponent(boardId);
  await bridgeCall(baseUrl, "sim.node", { helios_catalog: 3, styx: false });
  let offered = false;
  for (let i = 0; i < 100 && !offered; i++) {
    const offers = await bridgeCall(baseUrl, "board.helios.offers", { id }).catch(() => null);
    offered = Boolean(offers?.calls?.includes("board.pipeline.activate"));
    if (!offered) await new Promise((r) => setTimeout(r, 150));
  }
  if (!offered) throw new Error("the demo board never offered board.pipeline.activate");
  await page.goto(`${baseUrl}/#/board/${boardId}?tab=pipelines`);
  const row = page.locator('[data-workspace="pipelines"] .pipe-list .pipe-wrap', { hasText: /apriltag-live|sim-apriltag/ }).first();
  await row.locator(".pipe-item").click({ timeout: 15000 });
  await row.getByRole("button", { name: "Activate" }).click();
  await row.locator(".state-pill.running").waitFor({ state: "visible", timeout: 15000 });
  await bridgeCall(baseUrl, "sim.node", {
    tag_at: [20, 2.3],
    robot_pose: {
      valid: true,
      translation: [7.53, 4.03, 0.0],
      quat: [0.0, 0.0, 0.0, 1.0],
      inlier_tags: 2,
      reprojection_rmse_px: 0.35,
      source: "vision+imu",
      imu_fused: true,
    },
  });
}

async function startBridge(dataDir) {
  const bin = findBridgeBin();
  const distDir = join(desktopRoot, "dist");
  const child = spawn(bin, ["--dist", distDir, "--port", "0", "--data", dataDir, "--scene", "demo"], {
    stdio: ["ignore", "pipe", "pipe"],
  });
  const url = await new Promise((res, rej) => {
    let out = "";
    let err = "";
    const timer = setTimeout(() => rej(new Error(`atlas-ui-bridge timed out:\n${out}\n${err}`)), 20000);
    child.stdout.on("data", (d) => {
      out += d.toString();
      const m = out.match(/http:\/\/127\.0\.0\.1:\d+/);
      if (m) {
        clearTimeout(timer);
        res(m[0]);
      }
    });
    child.stderr.on("data", (d) => {
      err += d.toString();
    });
    child.on("exit", (code) => {
      clearTimeout(timer);
      rej(new Error(`atlas-ui-bridge exited ${code}:\n${out}\n${err}`));
    });
  });
  return {
    url,
    stop: () => {
      try {
        child.kill("SIGTERM");
      } catch {}
    },
  };
}

async function startDesktopVite() {
  const port = 15200 + Math.floor(Math.random() * 600);
  const child = spawn("bunx", ["vite", "--port", String(port), "--strictPort", "--host", "127.0.0.1"], {
    cwd: desktopRoot,
    stdio: ["ignore", "pipe", "pipe"],
  });
  const url = `http://127.0.0.1:${port}`;
  await new Promise((res, rej) => {
    let log = "";
    const timer = setTimeout(() => rej(new Error(`vite dev timed out:\n${log}`)), 25000);
    const onData = (d) => {
      log += d.toString();
      if (log.includes(`:${port}`)) {
        clearTimeout(timer);
        res();
      }
    };
    child.stdout.on("data", onData);
    child.stderr.on("data", onData);
    child.on("exit", (c) => {
      clearTimeout(timer);
      rej(new Error(`vite exited ${c}:\n${log}`));
    });
  });
  return {
    url,
    stop: () => {
      try {
        child.kill("SIGTERM");
      } catch {}
    },
  };
}

async function waitSettled(page) {
  await page.waitForSelector('aside.side a.nav .dot', { timeout: 15000 });
  await page.waitForFunction(() => document.querySelectorAll('aside.side a.nav .dot').length >= 5, { timeout: 15000 });
  await page.waitForTimeout(350);
}

async function captureAtlasScreenshots(browser) {
  const dataDir = mkdtempSync(join(tmpdir(), "atlas-docs-media-"));
  const bridge = await startBridge(dataDir);
  const context = await browser.newContext({
    viewport: { width: 1280, height: 800 },
    colorScheme: "dark",
    deviceScaleFactor: 1,
  });
  const page = await context.newPage();

  const boardId = encodeURIComponent("simulated:0123456789abcdef");

  try {
    console.log("Capturing 9 real Atlas UI screenshots...");
    // The board's stored AprilTag pipeline runs from the start, so Pipelines shows a live run and the field shots
    // show a seen tag and a localized robot rather than empty states.
    await startLiveTags(page, bridge.url, boardId);
    await page.goto(`${bridge.url}/#/devices`);
    await waitSettled(page);
    await page.waitForTimeout(350);
    pngBufferToWebp(await page.screenshot(), join(outDir, "ui-devices.webp"));

    // Cameras
    // Cameras live under Cameras & Pipelines now (its Cameras mode).
    await page.goto(`${bridge.url}/#/board/${boardId}?tab=cameras`);
    await page.waitForSelector('[data-workspace="cameras"], [data-workspace="pipelines"]', { timeout: 15000 });
    await page.waitForTimeout(600);
    pngBufferToWebp(await page.screenshot(), join(outDir, "ui-cameras.webp"));

    // Calibration
    await page.goto(`${bridge.url}/#/board/${boardId}?tab=calibration`);
    await page.waitForSelector('[data-workspace="calibration"]', { timeout: 15000 });
    await page.waitForTimeout(600);
    pngBufferToWebp(await page.screenshot(), join(outDir, "ui-calibration.webp"));

    // Pipelines (Graph mode + Nodes drawer open)
    await page.goto(`${bridge.url}/#/board/${boardId}?tab=pipelines`);
    await page.waitForSelector('[data-workspace="pipelines"]', { timeout: 15000 });
    const graphBtn = page.locator('[data-pipe-mode="graph"]');
    if ((await graphBtn.count()) > 0) await graphBtn.click();
    const nodesTab = page.locator('[data-workspace="pipelines"]').getByRole("tab", { name: /Nodes/i });
    if ((await nodesTab.count()) > 0) await nodesTab.click();
    await page.waitForTimeout(550);
    pngBufferToWebp(await page.screenshot(), join(outDir, "ui-pipelines.webp"));

    // Localization — Field Space: the official REBUILT field with the seen tag and the robot placed from it.
    await page.goto(`${bridge.url}/#/board/${boardId}?tab=results`);
    await page.waitForSelector('[data-workspace="field"] canvas', { timeout: 15000 });
    await page.locator('[data-workspace="field"]').getByText(/^X \d/).first().waitFor({ state: "visible", timeout: 15000 });
    await page.waitForTimeout(2500);
    pngBufferToWebp(await page.screenshot(), join(outDir, "ui-localization-field.webp"));

    // Localization — Robot Space
    const robotBtn = page.locator('[data-workspace="field"] button').filter({ hasText: /^Robot/i }).first();
    if ((await robotBtn.count()) > 0) await robotBtn.click();
    await page.waitForTimeout(900);
    pngBufferToWebp(await page.screenshot(), join(outDir, "ui-localization-robot.webp"));

    // Depth & 3D Map inside unified Results
    await bridgeCall(bridge.url, "board.pipeline.activate", { id: decodeURIComponent(boardId), name: "mapping-3d-live" });
    await page.goto(`${bridge.url}/#/board/${boardId}?tab=results`);
    await page.waitForSelector('[data-workspace="field"] [data-depth-preview]', { timeout: 15000 });
    await page.waitForFunction(
      () => {
        const host = document.querySelector('[data-workspace="field"] .three-host');
        return Number(host?.getAttribute("data-depth-points") ?? 0) > 0 && Number(host?.getAttribute("data-map-points") ?? 0) > 0;
      },
      null,
      { timeout: 15000 },
    );
    const focusBtn = page.locator('[data-workspace="field"] [data-focus-cloud]').first();
    if ((await focusBtn.count()) > 0) await focusBtn.click();
    await page.waitForTimeout(900);
    pngBufferToWebp(await page.screenshot(), join(outDir, "ui-depth3d.webp"));

    // LED Studio
    await page.goto(`${bridge.url}/#/leds`);
    await page.waitForSelector(".main", { timeout: 15000 });
    await page.waitForTimeout(600);
    pngBufferToWebp(await page.screenshot(), join(outDir, "ui-led-studio.webp"));

    // OS & Slots
    await page.goto(`${bridge.url}/#/board/${boardId}?tab=slots`);
    await page.waitForSelector('[data-workspace="slots"], .main', { timeout: 15000 });
    await page.waitForTimeout(500);
    pngBufferToWebp(await page.screenshot(), join(outDir, "ui-slots-flash.webp"));

    // Diagnostics / Atlas Logs
    await page.goto(`${bridge.url}/#/logs`);
    await page.waitForSelector("header.top", { timeout: 15000 });
    await page.waitForTimeout(500);
    pngBufferToWebp(await page.screenshot(), join(outDir, "ui-diagnostics.webp"));
  } finally {
    await context.close();
    bridge.stop();
    rmSync(dataDir, { recursive: true, force: true });
  }
}

async function captureStudio3DRenders(browser) {
  console.log("Capturing 4 real 3D studio product renders...");
  const vite = await startDesktopVite();
  const context = await browser.newContext({
    viewport: { width: 960, height: 600 },
    colorScheme: "dark",
    deviceScaleFactor: 2,
  });
  const page = await context.newPage();

  try {
    await page.goto(`${vite.url}/index.html`, { waitUntil: "domcontentloaded" });

    // Mount clean full-viewport Three.js studio renderer using Atlas's real studioScene.ts & GLB models
    const shots = [
      "raze-hero",
      "raze-ports-left",
      "raze-ports-side",
      "raze-ports-top",
      "raze-ports-bottom",
      "raze-mounting",
      "systemcore-hero",
      "robot-rig-3d",
    ];
    for (const shot of shots) {
      await page.evaluate(async (shotName) => {
        document.body.innerHTML = "";
        document.body.style.margin = "0";
        document.body.style.padding = "0";
        document.body.style.overflow = "hidden";
        document.body.style.background = "radial-gradient(ellipse at 50% 38%, #1e2431 0%, #11151d 65%, #0c0f15 100%)";

        const THREE = await import("/node_modules/three/build/three.module.js");
        const studio = await import("/src/lib/3d/studioScene.ts");

        const width = 960;
        const height = 600;
        const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
        renderer.setSize(width, height);
        renderer.setPixelRatio(2);
        renderer.toneMapping = THREE.ACESFilmicToneMapping;
        renderer.toneMappingExposure = 1.28;
        renderer.outputColorSpace = THREE.SRGBColorSpace;
        document.body.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        const camera = new THREE.PerspectiveCamera(34, width / height, 0.01, 100);

        studio.createStudioLighting(scene, renderer, {
          quality: "high",
          gridRadius: 3.0,
          gridDivisions: 30,
          showGrid: true,
          showGroundPlane: true,
        });

        // Crisp industrial studio key + cool rim + subtle fill lighting
        const keyLight = new THREE.DirectionalLight(0xffffff, 1.35);
        keyLight.position.set(2.4, 3.8, 3.0);
        scene.add(keyLight);
        const rimLight = new THREE.DirectionalLight(0x93c5fd, 0.8);
        rimLight.position.set(-2.6, 2.2, -2.5);
        scene.add(rimLight);
        const sideFill = new THREE.DirectionalLight(0xe2e8f0, 0.55);
        sideFill.position.set(0.0, 2.5, -3.0);
        scene.add(sideFill);

        const subject = new THREE.Group();
        scene.add(subject);

        if (shotName.startsWith("raze-")) {
          const raze = await studio.loadRazeCameraMesh({
            includeLensAssembly: true,
            edgeLines: true,
            scale: 1.0,
            diffuserColor: 0xe5484d,
            diffuserIntensity: 1.15,
          });
          const box = new THREE.Box3().setFromObject(raze);
          const center = box.getCenter(new THREE.Vector3());
          raze.position.set(-center.x, -box.min.y + 0.004, -center.z);
          if (shotName === "raze-ports-bottom") {
            // Flip Raze upside-down slightly tilted so the -Y bottom power & aux USB-C edge is cleanly lit & visible
            raze.rotation.x = Math.PI;
            raze.updateMatrixWorld(true);
            const b2 = new THREE.Box3().setFromObject(raze);
            const c2 = b2.getCenter(new THREE.Vector3());
            raze.position.set(-c2.x, -b2.min.y + 0.004, -c2.z);
          }
          subject.add(raze);

          const fitBox = new THREE.Box3().setFromObject(subject);
          const size = fitBox.getSize(new THREE.Vector3());
          const ctr = fitBox.getCenter(new THREE.Vector3());
          const radius = Math.max(size.x, size.y, size.z) * 0.5;
          const dist = radius * 3.1;

          if (shotName === "raze-hero") {
            // Front 3/4 view — lens, 16-LED diffuser ring, CNC shell
            camera.position.set(ctr.x + dist * 0.78, ctr.y + dist * 0.44, ctr.z + dist * 0.72);
          } else if (shotName === "raze-ports-left") {
            // Close-up on -X left side face: physical BOOT button + USB-A host port + louvers
            camera.position.set(ctr.x - dist * 1.14, ctr.y + dist * 0.24, ctr.z + dist * 0.32);
          } else if (shotName === "raze-ports-side") {
            // Close-up on +X right side face: Gigabit Ethernet/PoE RJ45 port & side cooling louvers
            camera.position.set(ctr.x + dist * 1.14, ctr.y + dist * 0.26, ctr.z + dist * 0.34);
          } else if (shotName === "raze-ports-top") {
            // Close-up on +Y top edge: recessed USB-C bootloader/bench port & strain relief
            camera.position.set(ctr.x + dist * 0.22, ctr.y + dist * 1.02, ctr.z + dist * 0.50);
          } else if (shotName === "raze-ports-bottom") {
            // Close-up on -Y bottom edge (flipped up): 5-24 V DC Power terminal & Aux USB-C
            camera.position.set(ctr.x + dist * 0.18, ctr.y + dist * 1.02, ctr.z + dist * 0.56);
          } else {
            // Straight-on orthographic-style rear (-Z) mounting face: inner Robot Mounting vs outer Case Assembly Screws
            camera.position.set(ctr.x, ctr.y + dist * 0.03, ctr.z - dist * 1.14);
          }
          camera.lookAt(ctr);
        } else if (shotName === "systemcore-hero") {
          const sc = await studio.loadSystemcoreMesh({ edgeLines: true, scale: 1.0 });
          sc.rotation.x = -Math.PI / 2;
          sc.updateMatrixWorld(true);
          const box = new THREE.Box3().setFromObject(sc);
          const center = box.getCenter(new THREE.Vector3());
          sc.position.set(-center.x, -box.min.y + 0.004, -center.z);
          subject.add(sc);

          const fitBox = new THREE.Box3().setFromObject(subject);
          const size = fitBox.getSize(new THREE.Vector3());
          const ctr = fitBox.getCenter(new THREE.Vector3());
          const radius = Math.max(size.x, size.y, size.z) * 0.5;
          const dist = radius * 3.05;
          camera.position.set(ctr.x + dist * 0.54, ctr.y + dist * 0.84, ctr.z + dist * 0.78);
          camera.lookAt(ctr);
        } else if (shotName === "robot-rig-3d") {
          const robot = studio.createStudioRobotMesh({
            showMast: false,
            bumperColor: "red",
            showTeamDecals: false,
            showForwardChevron: true,
          });
          subject.add(robot);

          const sc = await studio.loadSystemcoreMesh({ edgeLines: true, scale: 1.0 });
          sc.rotation.x = -Math.PI / 2;
          sc.updateMatrixWorld(true);
          const scBox = new THREE.Box3().setFromObject(sc);
          const scCtr = scBox.getCenter(new THREE.Vector3());
          sc.position.set(-scCtr.x, 0.145 - scBox.min.y, -scCtr.z);
          subject.add(sc);

          const postMat = new THREE.MeshStandardMaterial({ color: 0x94a3b8, metalness: 0.72, roughness: 0.3 });
          const postGeo = new THREE.BoxGeometry(0.025, 0.21, 0.025);
          const frontPost = new THREE.Mesh(postGeo, postMat);
          frontPost.position.set(0.24, 0.24, 0);
          subject.add(frontPost);
          const rearPost = new THREE.Mesh(postGeo, postMat);
          rearPost.position.set(-0.24, 0.24, 0);
          subject.add(rearPost);

          const frontRaze = await studio.loadRazeCameraMesh({
            includeLensAssembly: true,
            edgeLines: false,
            scale: 1.25,
            diffuserColor: 0xe5484d,
            diffuserIntensity: 1.0,
          });
          frontRaze.position.set(0.25, 0.36, 0.0);
          frontRaze.rotation.set(0, 0, 0.16);
          subject.add(frontRaze);

          const rearRaze = await studio.loadRazeCameraMesh({
            includeLensAssembly: true,
            edgeLines: false,
            scale: 1.25,
            diffuserColor: 0x3b82f6,
            diffuserIntensity: 0.9,
          });
          rearRaze.position.set(-0.25, 0.36, 0.0);
          rearRaze.rotation.set(0, Math.PI, 0.16);
          subject.add(rearRaze);

          const origin = new THREE.Vector3(0, 0.21, 0);
          subject.add(new THREE.ArrowHelper(new THREE.Vector3(1, 0, 0), origin, 0.62, 0xef4444, 0.09, 0.045));
          subject.add(new THREE.ArrowHelper(new THREE.Vector3(0, 0, -1), origin, 0.60, 0x10b981, 0.09, 0.045));
          subject.add(new THREE.ArrowHelper(new THREE.Vector3(0, 1, 0), origin, 0.56, 0x3b82f6, 0.09, 0.045));

          camera.position.set(1.16, 0.92, 1.08);
          camera.lookAt(0.02, 0.22, 0.0);
        }

        // Render multiple frames so PBR PMREM / textures settle completely
        for (let i = 0; i < 4; i++) {
          renderer.render(scene, camera);
          await new Promise((r) => requestAnimationFrame(r));
        }
      }, shot);

      await page.waitForTimeout(150);
      pngBufferToWebp(await page.screenshot(), join(outDir, `${shot}.webp`), 88);
    }
  } finally {
    await context.close();
    vite.stop();
  }
}

async function main() {
  requireOwnSession();
  const browser = await chromium.launch({
    headless: true,
    args: ["--use-gl=angle", "--use-angle=swiftshader", "--enable-webgl", "--ignore-gpu-blocklist"],
  });
  const only3d = process.argv.includes("--only-3d");
  try {
    if (!only3d) await captureAtlasScreenshots(browser);
    await captureStudio3DRenders(browser);
  } finally {
    await browser.close();
  }

  console.log("\n=== Captured Media Inventory ===");
  const expected = [
    "raze-hero.webp",
    "raze-ports-left.webp",
    "raze-ports-side.webp",
    "raze-ports-top.webp",
    "raze-ports-bottom.webp",
    "raze-mounting.webp",
    "systemcore-hero.webp",
    "robot-rig-3d.webp",
    "ui-devices.webp",
    "ui-cameras.webp",
    "ui-calibration.webp",
    "ui-pipelines.webp",
    "ui-localization-field.webp",
    "ui-localization-robot.webp",
    "ui-depth3d.webp",
    "ui-led-studio.webp",
    "ui-slots-flash.webp",
    "ui-diagnostics.webp",
  ];
  let totalBytes = 0;
  for (const name of expected) {
    const p = join(outDir, name);
    if (!existsSync(p)) throw new Error(`Missing captured image: ${name}`);
    const sz = statSync(p).size;
    if (sz < 2500) throw new Error(`Captured image suspiciously small (${sz} B): ${name}`);
    totalBytes += sz;
    console.log(`  ${name.padEnd(28)} ${(sz / 1024).toFixed(1)} KB`);
  }
  console.log(`Total media size: ${(totalBytes / 1024).toFixed(1)} KB (${expected.length} WebP files)`);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
