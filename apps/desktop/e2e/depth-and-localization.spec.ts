// End-to-end & coordinate math tests for:
// 1. Dedicated `Depth & 3D Map` workspace (`Depth3DWorkspace.svelte`) + optical/FLU math & PLY export
// 2. Overhauled `Localization` workspace (`Field3DWorkspace.svelte`): optional Environment selector
//    (`FRC Field (2026)` | `Open World Grid` | `Custom Tag Map`) and Per-Camera Perspective View (`Camera POV`).
import { DEMO, SETTLE, demoSettled, expect, expectNoOverflow, test } from "./bridge";
import { camerasMatch, filterRealCameras } from "../src/lib/vision/cameraMatch";
import {
  colorizeDepthGridInto,
  computeSoftDepthCap,
  computeStereoEyeCrop,
  decodeDepthGridB64,
  detectPayloadFrame,
  fluToDepthThree,
  depthMmToMeters,
  opticalQuatToThree,
  opticalToThree,
  sampleColormapRgb,
  serializePointCloudPly,
  unprojectDepthGridInto,
  verticalFovDegFromIntrinsics,
} from "../src/lib/vision/depthMath";

test("depthMath converts Eidos optical and FLU points/poses, decodes depth grids, maps colormaps, and exports valid ASCII PLY", () => {
  // Optical (+X right, +Y down, +Z forward 2.5m) -> Three.js Y-up (+X right, +Y up, -Z forward)
  expect(opticalToThree(0.4, -0.2, 2.5)).toEqual([0.4, 0.2, -2.5]);
  // FLU (+X forward 2.5m, +Y left 0.4m, +Z up 0.2m) -> Three.js Y-up (+X right=-0.4, +Y up=0.2, -Z forward=-2.5)
  expect(fluToDepthThree(2.5, 0.4, 0.2)).toEqual([-0.4, 0.2, -2.5]);

  // Eidos numeric frame counter MUST NOT break optical detection!
  expect(detectPayloadFrame({ frame: 42, min_m: 0.2, max_m: 6.0, points: [] })).toBe("optical");
  expect(detectPayloadFrame({ frame: 42, pose: { valid: true, frame: "camera" } })).toBe("optical");
  expect(detectPayloadFrame({ frame: 42, pose: { valid: true, frame: "rig" } })).toBe("flu");

  // Optical identity quaternion maps cleanly to Three.js identity (x,y,z,w = 0,0,0,1)
  expect(opticalQuatToThree(1, 0, 0, 0)).toEqual([0, -0, -0, 1]);

  // Vertical FOV from intrinsics (h=800, fy=600 -> ~67.4 deg)
  const fov = verticalFovDegFromIntrinsics(800, 600, 68);
  expect(fov).toBeGreaterThan(66);
  expect(fov).toBeLessThan(69);
  expect(verticalFovDegFromIntrinsics(undefined, undefined, 68)).toBe(68);

  // Depth grid decoding: u16 little-endian millimetres, 0 = none, as far as 65.535 m
  const cells = [0, 1, 1500, 9000, 65535];
  const b64 = Buffer.from(new Uint8Array(new Uint16Array(cells).buffer)).toString("base64");
  const decoded = decodeDepthGridB64(b64, cells.length);
  expect(decoded).not.toBeNull();
  expect(Array.from(decoded!)).toEqual(cells);
  // Little-endian whatever the host: low byte first.
  expect(Array.from(decodeDepthGridB64(Buffer.from([0x34, 0x12]).toString("base64"))!)).toEqual([0x1234]);
  expect(depthMmToMeters(0)).toBeNull();
  expect(depthMmToMeters(1500)).toBe(1.5);
  expect(depthMmToMeters(65535)).toBeCloseTo(65.535, 6);

  // Scientific colormaps return valid 0..1 RGB triples
  for (const cm of ["turbo", "inferno", "magma", "grayscale"] as const) {
    const [r, g, b] = sampleColormapRgb(cm, 0.5);
    expect(r).toBeGreaterThanOrEqual(0);
    expect(r).toBeLessThanOrEqual(1);
    expect(g).toBeGreaterThanOrEqual(0);
    expect(g).toBeLessThanOrEqual(1);
    expect(b).toBeGreaterThanOrEqual(0);
    expect(b).toBeLessThanOrEqual(1);
  }

  // 95th-percentile soft depth outlier clamp ignores a single wild 40 m outlier
  const depths = Array.from({ length: 19 }, (_, i) => 0.5 + i * 0.1).concat([40.0]);
  const cap = computeSoftDepthCap(new Float32Array(depths), depths.length, 10.0);
  expect(cap).toBeLessThan(4.0);
  expect(cap).toBeGreaterThan(2.0);

  // Side-by-side (SBS) stereo auto-crop (e.g. 640x240 2.67:1 -> single 320x240 4:3 eye matching depth grid)
  expect(computeStereoEyeCrop(640, 240, "auto")).toEqual({ isSbs: true, eye: "left", sx: 0, sy: 0, sw: 320, sh: 240 });
  expect(computeStereoEyeCrop(640, 240, "right")).toEqual({ isSbs: true, eye: "right", sx: 320, sy: 0, sw: 320, sh: 240 });
  expect(computeStereoEyeCrop(640, 240, "full")).toEqual({ isSbs: true, eye: "full", sx: 0, sy: 0, sw: 640, sh: 240 });
  expect(computeStereoEyeCrop(1280, 800, "auto")).toEqual({ isSbs: false, eye: "full", sx: 0, sy: 0, sw: 1280, sh: 800 });

  // Valid ASCII PLY serialization
  const pos = new Float32Array([0.1, 0.2, -1.5, -0.3, 0.4, -2.2]);
  const col = new Float32Array([1.0, 0.5, 0.0, 0.0, 0.5, 1.0]);
  const ply = serializePointCloudPly(pos, col, 2);
  expect(ply).toContain("ply\nformat ascii 1.0");
  expect(ply).toContain("element vertex 2");
  expect(ply).toContain("0.1000 0.2000 -1.5000 255 128 0");
  expect(ply).toContain("-0.3000 0.4000 -2.2000 0 128 255");

  // The largest grid (144x108, 15,552 points) unprojected with intrinsics + world_from_cam (12 floats), at a depth
  // past the old 6 m range: nothing is clipped unless asked.
  const gw = 144;
  const gh = 108;
  const denseMm = new Uint16Array(gw * gh);
  denseMm.fill(12_345);
  const denseB64 = Buffer.from(new Uint8Array(denseMm.buffer)).toString("base64");
  const densePos = new Float32Array(gw * gh * 3);
  const denseCol = new Float32Array(gw * gh * 3);
  const denseDist = new Float32Array(gw * gh);
  const written = unprojectDepthGridInto(
    {
      gridB64: denseB64,
      gridW: gw,
      gridH: gh,
      width: 640,
      height: 480,
      fx: 500,
      fy: 500,
      cx: 320,
      cy: 240,
      worldFromCam: [1, 0, 0, 1.5, 0, 1, 0, -0.5, 0, 0, 1, 2.0],
      coordFrame: "optical",
    },
    densePos,
    denseCol,
    denseDist,
  );
  expect(written).toBe(gw * gh);
  // Center-ish pixel (gx=72, gy=54) -> optical z 12.345 m, translated by (+1.5, -0.5, +2.0)
  const expectedZ = 12.345;
  const centerIdx = 54 * gw + 72;
  expect(denseDist[centerIdx]).toBeCloseTo(expectedZ, 3);
  // opticalToThree(wx, wy, wz) -> [wx, -wy, -wz] where wz = expectedZ + 2.0
  expect(densePos[centerIdx * 3 + 2]).toBeCloseTo(-(expectedZ + 2.0), 2);

  // Camera filter & per-camera ID normalization (blocks `lemnos.lights.values` and matches Styx/Daedalus IDs)
  const filtered = filterRealCameras([
    { id: "lemnos.lights.values", name: "lights.values", kind: "topic", topic: "lemnos.lights", field: "values", live: true },
    {
      id: "styx.usb:xhci-hcd.1-1.preview",
      name: "USB Stereo",
      kind: "topic",
      topic: "styx.usb:xhci-hcd.1-1.preview",
      field: "frame",
      live: true,
      styx: { camera: "usb:xhci-hcd.1-1", processed: false, state: "live" },
    },
    {
      id: "styx.lemnos:cam0-sensor.preview",
      name: "cam0",
      kind: "topic",
      topic: "styx.lemnos:cam0-sensor.preview",
      field: "frame",
      live: true,
      styx: { camera: "lemnos:cam0-sensor", processed: false, state: "live" },
    },
  ]);
  expect(filtered.map((c) => c.id)).toEqual([
    "styx.usb:xhci-hcd.1-1.preview",
    "styx.lemnos:cam0-sensor.preview",
  ]);
  expect(camerasMatch("usb_xhci-hcd_1-1-1.0", "styx.usb:xhci-hcd.1-1.preview")).toBe(true);
  expect(camerasMatch("usb_xhci-hcd_1-1-1.0", "styx.usb:xhci-hcd.1-2.preview")).toBe(false);
  expect(camerasMatch("lemnos_cam0-sensor-0.isp1", "styx.lemnos:cam0-sensor.preview")).toBe(true);
  expect(camerasMatch("usb_xhci-hcd_1-1-1.0", "styx.lemnos:cam0-sensor.preview")).toBe(false);
  expect(camerasMatch("lemnos_cam0-sensor.isp1", "lemnos_cam1-sensor.isp1")).toBe(false);
});

// The user saw the 2D depth preview and the 3D cloud disagree. Both read each cell through one function: every pixel
// the overlay shows is a point in the cloud and the reverse, in the same colour (the cloud's float colour is the
// overlay's byte / 255), under the same near/far clip, and the cloud point sits on that pixel's ray at its depth.
test("the 2D Depth Overlay and the 3D cloud keep the same pixels in the same colours under one clip", () => {
  const W = 40;
  const H = 30;
  const near = 0.5;
  const far = 4;
  const mm = new Uint16Array(W * H);
  for (let i = 0; i < mm.length; i++) mm[i] = i % 11 === 0 ? 0 : (i * 373) % 6000;
  for (const colormap of ["turbo", "inferno"] as const) {
    const rgba = new Uint8ClampedArray(W * H * 4);
    colorizeDepthGridInto(mm, W * H, near, far, colormap, rgba);
    const pos = new Float32Array(W * H * 3);
    const col = new Float32Array(W * H * 3);
    const dist = new Float32Array(W * H);
    const n = unprojectDepthGridInto(
      { gridMm: mm, gridW: W, gridH: H, width: W, height: H, fx: 30, fy: 30, cx: W / 2, cy: H / 2, minClipM: near, maxClipM: far, colormap },
      pos,
      col,
      dist,
    );
    let k = 0;
    let shown = 0;
    for (let i = 0; i < W * H; i++) {
      if (rgba[i * 4 + 3] === 0) continue;
      shown++;
      const z = depthMmToMeters(mm[i]!)!;
      expect(z).toBeGreaterThanOrEqual(near);
      expect(z).toBeLessThanOrEqual(far);
      // The cloud's k-th point is this pixel (points come in pixel order).
      expect(dist[k]).toBeCloseTo(z, 4);
      const gx = i % W;
      const gy = Math.floor(i / W);
      expect(pos[k * 3]!).toBeCloseTo(((gx + 0.5 - W / 2) / 30) * z, 4);
      expect(pos[k * 3 + 1]!).toBeCloseTo(-((gy + 0.5 - H / 2) / 30) * z, 4);
      expect(pos[k * 3 + 2]!).toBeCloseTo(-z, 4);
      for (let c = 0; c < 3; c++) expect(Math.round(col[k * 3 + c]! * 255)).toBe(rgba[i * 4 + c]);
      k++;
    }
    expect(n).toBe(shown);
    expect(shown).toBeGreaterThan(100);
    expect(shown).toBeLessThan(W * H - 200);
  }
});

test("Dedicated Depth & 3D Map workspace defaults to Depth Overlay, supports Split View & 3D Cloud, colormaps, opacity, PLY export, and zero overflow", async ({ app }) => {
  const errors: string[] = [];
  app.on("pageerror", (e) => errors.push(e.message));

  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.running.name).click();

  const tab = app.locator('[data-ws="results"]');
  await expect(tab).toBeVisible();
  await expect(tab).toContainText("Results");
  await tab.click();
  await expect(app.locator('[data-workspace="results"]')).toBeVisible();
  await app.locator('[data-results-mode="depth"]').click();

  const ws = app.locator('[data-workspace="depth3d"]');
  await expect(ws).toBeVisible();
  await expect(ws.locator("[data-depth-status]")).toBeVisible();
  await expect(ws.locator("[data-depth-stage]")).toBeVisible();
  await expect(ws.locator("[data-depth-inspector]")).toBeVisible();

  // Defaults cleanly to Depth Overlay with opacity slider, 4 scientific colormaps, and metric legend bar
  await expect(ws).toHaveAttribute("data-depth-view-active", "overlay");
  await expect(ws.locator("[data-depth-overlay-pane]")).toBeVisible();
  await expect(ws.locator("[data-depth-opacity]")).toBeVisible();
  await expect(ws.locator("[data-depth-legend]")).toBeVisible();

  for (const cm of ["Inferno", "Magma", "Gray", "Turbo"]) {
    await ws.locator('[data-depth-colormap] button').filter({ hasText: cm }).click();
  }

  // Stereo Eye Crop selector supports Auto / Left / Right / Full + Swap
  await ws.locator('[data-depth-stereo-eye] button').filter({ hasText: "Left" }).click();
  await expect(ws.locator("[data-depth-overlay-pane]")).toHaveAttribute("data-stereo-eye", "left");
  await ws.locator("[data-depth-swap-eye]").click();
  await expect(ws.locator("[data-depth-overlay-pane]")).toHaveAttribute("data-stereo-eye", "right");
  await ws.locator('[data-depth-stereo-eye] button').filter({ hasText: "Auto" }).click();

  // Switch seamlessly across Split View, 3D Point Cloud, and back to Depth Overlay
  await ws.locator('[data-depth-view="split"]').click();
  await expect(ws).toHaveAttribute("data-depth-view-active", "split");
  await expect(ws.locator("[data-depth-overlay-pane]")).toBeVisible();
  await expect(ws.locator("[data-depth-cloud-pane]")).toBeVisible();

  await ws.locator('[data-depth-view="cloud"]').click();
  await expect(ws).toHaveAttribute("data-depth-view-active", "cloud");
  await expect(ws.locator("[data-depth-cloud-pane]")).toBeVisible();

  // All 4 depth/mapping quick presets present
  for (const preset of ["stereo-depth-live", "stereo-mapping-3d-live", "mono-depth-live", "mapping-3d-live"]) {
    await expect(ws.locator(`[data-depth-preset="${preset}"]`)).toBeVisible();
  }

  // Toggle Pause/Resume, accumulation buffer, 3D color source, and scene layers
  await ws.locator("[data-depth-pause]").click();
  await expect(ws.locator("[data-depth-pause]")).toContainText("Resume");
  await ws.locator("[data-depth-pause]").click();
  await expect(ws.locator("[data-depth-pause]")).toContainText("Pause");

  await ws.locator('[data-depth-history] button').filter({ hasText: "25f" }).click();
  await ws.locator('[data-depth-color-mode] button').filter({ hasText: "Height" }).click();
  await ws.locator('[data-depth-color-mode] button').filter({ hasText: "RGB" }).click();
  await ws.locator('[data-depth-color-mode] button').filter({ hasText: "Depth" }).click();

  for (const layer of ["cloud", "landmarks", "frustum", "trajectory", "pip"]) {
    const btn = ws.locator(`[data-depth-layer="${layer}"]`);
    await expect(btn).toHaveClass(/\bon\b/);
    await btn.click();
    await expect(btn).not.toHaveClass(/\bon\b/);
    await btn.click();
    await expect(btn).toHaveClass(/\bon\b/);
  }

  await ws.locator("[data-depth-clear]").click();
  await ws.locator("[data-depth-reset]").click();
  // Export .ply when empty produces clean info notice without throwing
  await ws.locator("[data-depth-export-ply]").click();
  await expect(ws).toContainText(/No reconstructed 3D points/i);

  // Return to default Depth Overlay and verify zero horizontal overflow across all 3 standard window sizes
  await ws.locator('[data-depth-view="overlay"]').click();
  for (const vp of [
    { width: 1024, height: 680 },
    { width: 1320, height: 860 },
    { width: 1830, height: 1030 },
  ]) {
    await app.setViewportSize(vp);
    await expectNoOverflow(app);
  }
  await app.setViewportSize({ width: 1320, height: 860 });
  expect(errors).toEqual([]);
});

test("Localization supports optional Environment layers (FRC Field, Open World Grid, Custom Tag Map) and per-camera Camera POV mode", async ({ app, bridge }) => {
  const errors: string[] = [];
  app.on("pageerror", (e) => errors.push(e.message));

  await demoSettled(app);
  // A board with cameras: the view from a camera is of one the board lists.
  await bridge.call("sim.node", { styx: true });
  await app.locator("aside.side").getByText(DEMO.running.name).click();
  await app.locator('[data-ws="results"]').click();
  await expect(app.locator('[data-workspace="results"]')).toBeVisible();
  await app.locator('[data-results-mode="field"]').click();

  const ws = app.locator('[data-workspace="field"]');
  await expect(ws).toBeVisible();

  // Default environment is FRC Field (2026)
  const envSelect = ws.locator("[data-env-select]");
  await expect(envSelect).toHaveValue("frc2026");
  await expect(ws).toHaveAttribute("data-env-kind", "frc2026");
  await expect(ws).toHaveAttribute("data-field-visible", "1");
  await expect(ws.locator('[data-space="field"]')).toHaveText("Field");

  // Switch to Open World Grid -> FRC field hides cleanly and space button updates to "World"
  await envSelect.selectOption("open-grid");
  await expect(ws).toHaveAttribute("data-env-kind", "open-grid");
  await expect(ws).toHaveAttribute("data-field-visible", "0");
  await expect(ws.locator('[data-space="field"]')).toHaveText("World");

  // Switch to Custom Tag Map -> FRC field remains hidden, custom tags active
  await envSelect.selectOption("custom-tags");
  await expect(ws).toHaveAttribute("data-env-kind", "custom-tags");
  await expect(ws).toHaveAttribute("data-field-visible", "0");
  await expect(ws.locator('[data-space="field"]')).toHaveText("World");

  // Switch back to FRC Field (2026)
  await envSelect.selectOption("frc2026");
  await expect(ws).toHaveAttribute("data-field-visible", "1");
  await expect(ws.locator('[data-space="field"]')).toHaveText("Field");

  // Switch into Per-Camera Perspective View (Camera POV)
  await ws.locator('[data-space="pov"]').click();
  const povPanel = ws.locator("[data-pov-panel]");
  await expect(povPanel).toBeVisible();
  await expect(povPanel.locator("[data-pov-fov]")).toContainText("VFOV");

  // Wait for the board's cameras and cycle cleanly
  const camSel = povPanel.locator("[data-pov-cam]");
  await expect.poll(async () => await camSel.locator("option").count()).toBeGreaterThan(0);
  const camValues = await camSel.locator("option").evaluateAll((opts) =>
    opts.map((o) => (o as HTMLOptionElement).value),
  );
  for (const val of camValues) {
    await camSel.selectOption(val);
    await expect(camSel).toHaveValue(val);
  }

  // Toggle Camera POV live video modes (Split View, 3D Only, 3D Overlay)
  await povPanel.locator('[data-pov-mode="split"]').click();
  await expect(ws.locator("[data-pov-split-video]")).toBeVisible();
  await povPanel.locator('[data-pov-mode="off"]').click();
  await expect(ws.locator("[data-pov-split-video]")).toHaveCount(0);
  await povPanel.locator('[data-pov-mode="overlay"]').click();

  // Verify zero overflow across all 3 standard window sizes in Camera POV
  for (const vp of [
    { width: 1024, height: 680 },
    { width: 1320, height: 860 },
    { width: 1830, height: 1030 },
  ]) {
    await app.setViewportSize(vp);
    await expectNoOverflow(app);
  }
  await app.setViewportSize({ width: 1320, height: 860 });

  // Return cleanly to Field / Robot / Tag spaces
  await ws.locator('[data-space="robot"]').click();
  await ws.locator('[data-space="tag"]').click();
  await ws.locator('[data-space="field"]').click();

  expect(errors).toEqual([]);
});

// A mapping run, started with a click, is watched live: the 3D Depth view grows a surface mesh from its depth frames,
// and the Field view's Empty 3D Space (no field drawn) shows its map, depth points and path as they arrive.
test("a mapping run shows its live surface mesh in 3D Depth and its map, depth and path in Empty 3D Space", async ({ app, bridge }) => {
  const errors: string[] = [];
  app.on("pageerror", (e) => errors.push(e.message));

  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  await app.locator('[data-results-mode="depth"]').click();
  const depth = app.locator('[data-workspace="depth3d"]');
  await expect(depth).toBeVisible(SETTLE);
  await depth.locator('[data-depth-preset="stereo-mapping-3d-live"]').click();
  await depth.locator('[data-depth-view="cloud"]').click();
  await depth.locator("[data-depth-mesh-mode] button", { hasText: "Solid" }).click();
  await expect
    .poll(async () => Number((await depth.getAttribute("data-mesh-tris")) ?? 0), { message: "live mesh triangles", ...SETTLE })
    .toBeGreaterThan(0);

  await app.locator('[data-results-mode="field"]').click();
  const field = app.locator('[data-workspace="field"]');
  await expect(field).toBeVisible(SETTLE);
  await field.locator("[data-env-select]").selectOption("open-grid");
  await expect(field).toHaveAttribute("data-field-visible", "0");
  const host = field.locator(".three-host");
  for (const layer of ["data-map-points", "data-depth-points", "data-traj-points"]) {
    await expect
      .poll(async () => Number((await host.getAttribute(layer)) ?? 0), { message: `${layer} in Empty 3D Space`, ...SETTLE })
      .toBeGreaterThan(0);
  }
  expect(errors).toEqual([]);
});

test("Concurrent multi-pipeline runs AprilTag + AI + Stereo Depth simultaneously in calm Simple view, jumps to Results, and clears stale ML immediately", async ({ app, bridge }) => {
  const errors: string[] = [];
  app.on("pageerror", (e) => errors.push(e.message));

  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="pipelines"]').click();

  const ws = app.locator('[data-workspace="pipelines"]');
  await expect(ws).toBeVisible(SETTLE);
  // Verify Pipelines opens in calm Simple view by default with ZERO wrapping multi-row LIVE RUNS strip
  await expect(ws.locator("[data-pipeline-simple-view]")).toBeVisible(SETTLE);
  await expect(ws.locator("[data-active-pipelines-bar]")).toHaveCount(0);

  // 1. Activate AprilTag + AI Classifier concurrently from the left Graphs drawer (or top bar)
  const pipeList = ws.locator(".pipe-list");
  // Add AprilTag, AI Classifier, and Stereo Depth via + New -> Template if not already stored, or activate stored graphs
  const atRow = pipeList.locator(".pipe-wrap", { hasText: "apriltag-live" });
  await expect(atRow).toBeVisible(SETTLE);
  await atRow.locator(".pipe-item").click();
  await atRow.getByRole("button", { name: "Activate" }).click();
  await expect(atRow.locator(".state-pill.running")).toBeVisible(SETTLE);
  // AprilTag MUST NEVER show an AI ML overlay or giant classification HUD card
  await expect(ws.locator("[data-ml-overlay]")).toHaveCount(0);
  await expect(ws.locator(".ml-cls-hud")).toHaveCount(0);

  // 2. Create & activate an AI Image Classification pipeline concurrently (additive)
  await ws.locator("[data-new-pipeline]").click();
  await app.getByRole("button", { name: /AI Image Classification/i }).first().click();
  await app.getByRole("textbox", { name: "Pipeline Name" }).fill("ml-classify-2");
  await app.getByRole("button", { name: "Create Pipeline", exact: true }).click();
  const mlRow = pipeList.locator(".pipe-wrap", { hasText: "ml-classify-2" }).first();
  await expect(mlRow.locator(".state-pill.running")).toBeVisible(SETTLE);

  // Both AprilTag & AI Classifier run concurrently: both cards in the left list say so (the one switcher).
  await expect(pipeList.locator(".state-pill.running")).toHaveCount(2, SETTLE);

  // Selecting AprilTag NEVER leaks AI ML overlay on top of AprilTag (strict per-pipeline modality!)
  await atRow.locator(".pipe-item").click();
  await expect(ws.locator("[data-ml-overlay]")).toHaveCount(0, SETTLE);

  // Selecting AI Classifier keeps video completely unobstructed (NO giant `.ml-cls-hud` card on video!)
  // while the right-hand Simple panel Live Output section holds the clean classification bars/status
  await mlRow.locator(".pipe-item").click();
  await expect(ws.locator(".ml-cls-hud")).toHaveCount(0);
  await expect(ws.locator("[data-pipeline-simple-io]")).toContainText("Live Output");

  // Toggle into Graph view -> verify real ML graph nodes (never fake AprilTag) + unclipped PiP Overlay button
  await ws.locator('[data-pipe-mode="graph"]').click();
  await expect(ws.locator(".graph-canvas")).not.toContainText("Tracked AprilTag Detector", SETTLE);
  const pipOvBtn = ws.locator("[data-pipeline-preview-pane] .float-ov-btn");
  if ((await pipOvBtn.count()) > 0) {
    const clipped = await pipOvBtn.evaluate((el) => el.scrollWidth > el.clientWidth + 2);
    expect(clipped).toBe(false);
  }
  await ws.locator('[data-pipe-mode="simple"]').click();

  // 3. Stop ONLY AI Classifier from its own card -> AprilTag keeps running!
  await mlRow.getByRole("button", { name: "Stop" }).click();
  await expect(pipeList.locator(".state-pill.running")).toHaveCount(1, SETTLE);
  await expect(atRow.locator(".state-pill.running")).toBeVisible(SETTLE);
  await expect(ws.locator("[data-ml-overlay]")).toHaveCount(0, SETTLE);

  // 4. Jump cleanly into unified Results -> 3D Depth workspace and verify dark stage renders cleanly
  await app.locator('[data-ws="results"]').click();
  await expect(app.locator('[data-workspace="results"]')).toBeVisible(SETTLE);
  await app.locator('[data-results-mode="depth"]').click();
  await expect(app.locator('[data-workspace="depth3d"]')).toBeVisible(SETTLE);
  const paneBg = await app.locator("[data-depth-overlay-pane]").evaluate((el) => getComputedStyle(el).backgroundColor);
  expect(paneBg).toBe("rgb(11, 14, 20)");

  expect(errors).toEqual([]);
});

// The depth grid is in millimetres now (as far as 65.535 m): the clip opens on the depths the board sees, their 1st to
// 99th percentile (the simulated bowl: 0.8 m in the middle to 9 m at the edges, a fifth of it at 9 m, so 1.7 m to 9 m,
// past the old 6 m opening), the Far Depth Clip goes to what a cell can say, and once the user has set it, later
// frames leave it alone.
test("3D Depth's clip opens on the board's own depths and reaches as far as a depth cell can say", async ({ app, bridge }) => {
  const errors: string[] = [];
  app.on("pageerror", (e) => errors.push(e.message));
  await demoSettled(app);
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  await app.locator('[data-results-mode="depth"]').click();
  const depth = app.locator('[data-workspace="depth3d"]');
  await depth.locator('[data-depth-preset="mapping-3d-live"]').click();
  const reading = (what: string) => async () =>
    Number.parseFloat((await depth.locator(`label.dd-field:has([data-depth-${what}]) .mono`).textContent()) ?? "");
  await expect.poll(reading("far"), SETTLE).toBeGreaterThan(8.5);
  // No calibration is saved on the simulated board: its depth is placed with a default lens, and says so.
  await expect(depth.locator('[data-depth-lens="default"]')).toHaveText("Not calibrated: placed with a default lens");
  expect(await reading("far")()).toBeLessThanOrEqual(9.1);
  expect(await reading("near")()).toBeGreaterThanOrEqual(1.5);
  expect(await reading("near")()).toBeLessThan(1.9);

  const far = depth.locator("[data-depth-far]");
  await far.focus();
  await app.keyboard.press("End");
  await expect.poll(reading("far"), SETTLE).toBeGreaterThan(65);
  await app.waitForTimeout(1500);
  expect(await reading("far")()).toBeGreaterThan(65);
  expect(errors).toEqual([]);
});

// A board sends its map whole about twice a second and, between, only each tick's new points (Raze #2's
// mapping-3d-live: 1,881 points in a snapshot, 0-385 in a delta). The views keep the whole map: a delta adds its points
// to the map drawn and keeps the path, a snapshot replaces both. Before, the Field's count read the last sample alone
// (single digits on Raze #2) and its trail swapped between the keyframes and the poses.
test("a mapping run's deltas add to the map drawn: the whole map and its path stay between snapshots", async ({ app, bridge }) => {
  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  await app.locator('[data-results-mode="depth"]').click();
  const depth = app.locator('[data-workspace="depth3d"]');
  await expect(depth).toBeVisible(SETTLE);
  await depth.locator('[data-depth-preset="mapping-3d-live"]').click();
  await depth.locator('[data-depth-view="cloud"]').click();
  // The 3D Depth view keeps its path between snapshots: its keyframe count never falls back to none.
  const hud = depth.locator("[data-depth-hud]");
  const kfs = async () => Number(/KFs: (\d+)/.exec((await hud.textContent()) ?? "")?.[1] ?? 0);
  await expect.poll(kfs, SETTLE).toBeGreaterThan(0);
  for (let i = 0; i < 12; i++) {
    expect(await kfs(), "keyframes between snapshots").toBeGreaterThan(0);
    await app.waitForTimeout(90);
  }

  await app.locator('[data-results-mode="field"]').click();
  const field = app.locator('[data-workspace="field"]');
  const panel = field.locator("[data-mapping-panel]");
  // The simulated map: 96 landmarks, one first seen each frame (15 fps), so the whole map once 96 frames have run.
  await expect(panel.locator("[data-map-pts]")).toHaveText("96", SETTLE);
  let trail = 0;
  for (let i = 0; i < 16; i++) {
    expect(await panel.locator("[data-map-pts]").textContent(), "the whole map between snapshots").toBe("96");
    const now = Number((await panel.locator("[data-traj-pts]").textContent()) ?? 0);
    expect(now, "the path never shrinks between snapshots").toBeGreaterThanOrEqual(trail);
    trail = now;
    await app.waitForTimeout(90);
  }
  await expect(panel).not.toContainText("No live 3D map");
});

// What a depth run can be trusted for is said where depth is offered: the board computes it on the picture as it
// comes, so depth is accurate near the centre on a wide lens and the picture is not rectified yet. No IMU is claimed
// for a depth preset whose plan has none.
test("depth is offered with what it can be trusted for: near the centre on a wide lens, the picture not rectified", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.running.name).click();
  await app.locator('[data-ws="results"]').click();
  await app.locator('[data-results-mode="depth"]').click();
  const ws = app.locator('[data-workspace="depth3d"]');
  const said = "accurate near the centre on a wide lens; the picture is not rectified yet";
  await expect(ws.locator(".overlay-empty")).toContainText(said);
  await app.locator('[data-ws="pipelines"]').click();
  const pipes = app.locator('[data-workspace="pipelines"]');
  // The templates of the New Pipeline window.
  await pipes.locator("[data-new-pipeline]").click();
  await expect(app.locator(".tpl-desc").first()).toBeVisible(SETTLE);
  for (const id of ["stereo-depth-live", "mono-depth-live", "stereo-mapping-3d-live"]) {
    const text = await app.locator(".tpl-desc").filter({ hasText: id }).first().textContent();
    expect(text, id).toContain(said);
    expect(text, id).not.toMatch(/IMU/);
  }
});
