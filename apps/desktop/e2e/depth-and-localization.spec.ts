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

test("Unified Results workspace supports FRC Field, Empty Field (actual walls), Open World Grid, Custom Tag Map, and Camera POV without Split View", async ({ app, bridge }) => {
  const errors: string[] = [];
  app.on("pageerror", (e) => errors.push(e.message));

  await demoSettled(app);
  // A board with cameras: the view from a camera is of one the board lists.
  await bridge.call("sim.node", { styx: true });
  await app.locator("aside.side").getByText(DEMO.running.name).click();
  await app.locator('[data-ws="results"]').click();
  await expect(app.locator('[data-workspace="results"]')).toBeVisible();
  // Zero legacy Split / Detections / 3D Depth sub-tabs!
  await expect(app.locator("[data-results-switcher]")).toHaveCount(0);
  await expect(app.locator('[data-workspace="depth3d"]')).toHaveCount(0);

  const ws = app.locator('[data-workspace="field"]');
  await expect(ws).toBeVisible();

  // Redundant sidebar/header env <select> is gone — Field environment picker is integrated into the `Field ▾` tab!
  await expect(ws.locator("[data-env-select]")).toHaveCount(0);
  const fieldTab = ws.locator('[data-space="field"]');
  await expect(fieldTab).toContainText("Field");
  await expect(ws).toHaveAttribute("data-env-kind", "frc2026");
  await expect(ws).toHaveAttribute("data-field-visible", "1");
  await expect(ws).toHaveAttribute("data-empty-field-walls", "0");

  const pickFieldEnv = async (id: string) => {
    await fieldTab.click();
    const menu = ws.locator("[data-field-menu]");
    await expect(menu).toBeVisible();
    await menu.locator(`[data-field-env="${id}"]`).click();
    await expect(menu).toHaveCount(0);
  };

  // Switch to FTC 2027 BIOBUZZ CAD field -> auto-switches away from FRC tag map so 16.54 m tags never float outside FTC walls!
  await pickFieldEnv("ftc2027");
  await expect(ws).toHaveAttribute("data-env-kind", "ftc2027");
  await expect(ws).toHaveAttribute("data-field-visible", "1");
  await expect(ws).toHaveAttribute("data-empty-field-walls", "0");
  await expect(ws.locator("[data-tag-map-select]")).toHaveValue("2026-2027-ftc-biobuzz", SETTLE);

  // Switch to Empty FRC Field -> renders perimeter walls & alliance accents and restores FRC 2026 tag map!
  await pickFieldEnv("empty-frc");
  await expect(ws).toHaveAttribute("data-env-kind", "empty-frc");
  await expect(ws).toHaveAttribute("data-field-visible", "1");
  await expect(ws).toHaveAttribute("data-empty-field-walls", "1");
  await expect(ws.locator("[data-tag-map-select]")).toHaveValue("2026-rebuilt-welded", SETTLE);

  // Switch to Empty FTC Field -> renders 3.64x3.64m foam tiles & polycarbonate perimeter walls
  await pickFieldEnv("empty-ftc");
  await expect(ws).toHaveAttribute("data-env-kind", "empty-ftc");
  await expect(ws).toHaveAttribute("data-field-visible", "1");
  await expect(ws).toHaveAttribute("data-empty-field-walls", "1");

  // Switch to Open World (Infinite) -> endless shader grid, no field walls
  await pickFieldEnv("open-grid");
  await expect(ws).toHaveAttribute("data-env-kind", "open-grid");
  await expect(ws).toHaveAttribute("data-field-visible", "0");
  await expect(ws).toHaveAttribute("data-empty-field-walls", "0");
  await expect(fieldTab).toContainText("Field");

  // Switch back to FRC Field (2026)
  await pickFieldEnv("frc2026");
  await expect(ws).toHaveAttribute("data-field-visible", "1");
  await expect(fieldTab).toContainText("Field");

  // Map Editor supports + New Map with custom field dimensions & multiple saved maps
  await ws.locator("[data-view-mode] button", { hasText: "Map Editor" }).click();
  await expect(ws.locator("[data-tag-editor]")).toBeVisible();
  await ws.locator("[data-new-map-btn]").click();
  const newMapModal = ws.locator("[data-new-map-modal]");
  await expect(newMapModal).toBeVisible();
  await newMapModal.locator("[data-new-map-name]").fill("Lab Test Field");
  await newMapModal.locator("[data-new-map-template] button", { hasText: "Custom" }).click();
  await newMapModal.locator("[data-new-map-length]").fill("5");
  await newMapModal.locator("[data-new-map-width]").fill("4");
  await newMapModal.locator("[data-new-map-create]").click();
  await expect(newMapModal).toHaveCount(0);
  await expect(ws.locator("[data-map-length-input]")).toHaveValue("5", SETTLE);
  await expect(ws.locator("[data-map-width-input]")).toHaveValue("4", SETTLE);
  await expect(ws.locator("[data-editor-map-select]")).toHaveValue("lab-test-field", SETTLE);
  // Switch back to FRC 2026 preset & Live mode
  await ws.locator("[data-editor-map-select]").selectOption("2026-rebuilt-welded");
  await expect(ws.locator("[data-editor-map-select]")).toHaveValue("2026-rebuilt-welded", SETTLE);
  await ws.locator("[data-view-mode] button", { hasText: "Live" }).click();

  // Localization Source indicator is visible in Live Results
  await expect(ws.locator("[data-loc-source]")).toBeVisible();
  await expect(ws.locator("[data-loc-source-map]")).toContainText("FRC 2026");

  // Switch into Per-Camera Perspective View (Camera POV) -> Field menu stays closed outside Field space
  await ws.locator('[data-space="pov"]').click();
  await expect(ws.locator("[data-field-menu]")).toHaveCount(0);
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

  // Camera POV has ONLY 3D Overlay and 3D Only (NO Split View sub-button!)
  await expect(povPanel.locator('[data-pov-mode="split"]')).toHaveCount(0);
  await expect(ws.locator("[data-pov-split-video]")).toHaveCount(0);
  await povPanel.locator('[data-pov-mode="off"]').click();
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

// A mapping run ingests 3D map, depth points, and trajectory cleanly into the unified Results 3D scene
// (both on the FRC field AND in Open World / Empty Field), keeping deltas intact between snapshots.
test("a mapping run ingests live 3D map, depth points, and path into unified Results and keeps deltas between snapshots", async ({ app, bridge }) => {
  const errors: string[] = [];
  app.on("pageerror", (e) => errors.push(e.message));

  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  await bridge.call("board.pipeline.activate", { id, name: "mapping-3d-live" });

  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  const field = app.locator('[data-workspace="field"]');
  await expect(field).toBeVisible(SETTLE);
  const host = field.locator(".three-host");
  const panel = field.locator("[data-mapping-panel]");

  // Map, depth, and trail all render directly in the unified Results scene!
  for (const layer of ["data-map-points", "data-depth-points", "data-traj-points"]) {
    await expect
      .poll(async () => Number((await host.getAttribute(layer)) ?? 0), { message: `${layer} in unified Results`, ...SETTLE })
      .toBeGreaterThan(0);
  }

  // The simulated map: 96 landmarks, one first seen each frame (15 fps), so the whole map once 96 frames have run.
  await expect(panel.locator("[data-map-pts]")).toHaveText("96", SETTLE);
  let trail = 0;
  for (let i = 0; i < 12; i++) {
    expect(await panel.locator("[data-map-pts]").textContent(), "the whole map between snapshots").toBe("96");
    const now = Number((await panel.locator("[data-traj-pts]").textContent()) ?? 0);
    expect(now, "the path never shrinks between snapshots").toBeGreaterThanOrEqual(trail);
    trail = now;
    await app.waitForTimeout(90);
  }
  await expect(panel).not.toContainText("No live 3D map");

  // Focus Cloud quick action is available once 3D map/depth points are live
  await expect(panel.locator("[data-focus-cloud]")).toBeVisible();
  await panel.locator("[data-focus-cloud]").click();

  // Also works cleanly in Empty FRC Field & Open World Infinite via integrated Field ▾ tab dropdown
  await field.locator('[data-space="field"]').click();
  await field.locator('[data-field-menu] [data-field-env="empty-frc"]').click();
  await expect(field).toHaveAttribute("data-empty-field-walls", "1");
  await field.locator('[data-space="field"]').click();
  await field.locator('[data-field-menu] [data-field-env="open-grid"]').click();
  await expect(field).toHaveAttribute("data-field-visible", "0");
  expect(errors).toEqual([]);
});

test("Concurrent multi-pipeline runs AprilTag + AI simultaneously in calm Simple view, jumps to unified Results, and clears stale ML immediately", async ({ app, bridge }) => {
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
  await expect(ws.locator("[data-pipeline-simple-view]")).toBeVisible(SETTLE);
  await expect(ws.locator("[data-active-pipelines-bar]")).toHaveCount(0);

  const pipeList = ws.locator(".pipe-list");
  const atRow = pipeList.locator(".pipe-wrap", { hasText: "apriltag-live" });
  await expect(atRow).toBeVisible(SETTLE);
  await atRow.locator(".pipe-item").click();
  await atRow.getByRole("button", { name: "Activate" }).click();
  await expect(atRow.locator(".state-pill.running")).toBeVisible(SETTLE);
  await expect(ws.locator("[data-ml-overlay]")).toHaveCount(0);
  await expect(ws.locator(".ml-cls-hud")).toHaveCount(0);

  await ws.locator("[data-new-pipeline]").click();
  await app.getByRole("button", { name: /AI \/ ML Inference/i }).first().click();
  await app.getByRole("textbox", { name: "Pipeline Name" }).fill("ml-classify-2");
  await app.getByRole("button", { name: "Create Pipeline", exact: true }).click();
  const mlRow = pipeList.locator(".pipe-wrap", { hasText: "ml-classify-2" }).first();
  await expect(mlRow.locator(".state-pill.running")).toBeVisible(SETTLE);
  await expect(pipeList.locator(".state-pill.running")).toHaveCount(2, SETTLE);

  await atRow.locator(".pipe-item").click();
  await expect(ws.locator("[data-ml-overlay]")).toHaveCount(0, SETTLE);

  await mlRow.locator(".pipe-item").click();
  await expect(ws.locator(".ml-cls-hud")).toHaveCount(0);
  await expect(ws.locator("[data-pipeline-simple-io]")).toContainText("Live Output");

  await ws.locator('[data-pipe-mode="graph"]').click();
  await expect(ws.locator(".graph-canvas")).not.toContainText("Tracked AprilTag Detector", SETTLE);
  const pipOvBtn = ws.locator("[data-pipeline-preview-pane] .float-ov-btn");
  if ((await pipOvBtn.count()) > 0) {
    const clipped = await pipOvBtn.evaluate((el) => el.scrollWidth > el.clientWidth + 2);
    expect(clipped).toBe(false);
  }
  await ws.locator('[data-pipe-mode="simple"]').click();

  await mlRow.getByRole("button", { name: "Stop" }).click();
  await expect(pipeList.locator(".state-pill.running")).toHaveCount(1, SETTLE);
  await expect(atRow.locator(".state-pill.running")).toBeVisible(SETTLE);
  await expect(ws.locator("[data-ml-overlay]")).toHaveCount(0, SETTLE);

  // Jump cleanly into unified Results workspace
  await app.locator('[data-ws="results"]').click();
  await expect(app.locator('[data-workspace="results"]')).toBeVisible(SETTLE);
  await expect(app.locator('[data-workspace="field"]')).toBeVisible(SETTLE);
  await expect(app.locator('[data-workspace="depth3d"]')).toHaveCount(0);

  expect(errors).toEqual([]);
});

// What a depth run can be trusted for is said where depth is offered: the board computes it on the picture as it
// comes, so depth is accurate near the centre on a wide lens and the picture is not rectified yet. No IMU is claimed
// for a depth preset whose plan has none.
test("depth is offered with what it can be trusted for: near the centre on a wide lens, the picture not rectified", async ({ app }) => {
  await demoSettled(app);
  await app.locator("aside.side").getByText(DEMO.running.name).click();
  await app.locator('[data-ws="pipelines"]').click();
  const pipes = app.locator('[data-workspace="pipelines"]');
  const said = "accurate near the centre on a wide lens; the picture is not rectified yet";
  await pipes.locator("[data-new-pipeline]").click();
  await expect(app.locator(".tpl-desc").first()).toBeVisible(SETTLE);
  for (const id of ["depth-live"]) {
    const text = await app.locator(".tpl-desc").filter({ hasText: id }).first().textContent();
    expect(text, id).toContain(said);
    expect(text, id).not.toMatch(/IMU/);
  }
});

test("Pipelines removes blue depth tint box, shows stopped callout & trigger actions, and Results sidebar supports layers, triggers & Open World auto-framing", async ({ app, bridge }) => {
  const errors: string[] = [];
  app.on("pageerror", (e) => errors.push(e.message));

  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.trigger");

  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="pipelines"]').click();
  const ws = app.locator('[data-workspace="pipelines"]');
  await expect(ws).toBeVisible(SETTLE);

  // Clicking a stopped pipeline shows a crisp inline stopped callout with 1-click Start.
  const pipeList = ws.locator(".pipe-list");
  const mapRow = pipeList.locator('[data-pipe-card="mapping-3d-live"]');
  await expect(mapRow).toBeVisible(SETTLE);
  await mapRow.locator(".pipe-item").click();
  await expect(ws.locator("[data-pipeline-stopped-callout]")).toBeVisible(SETTLE);
  await ws.locator("[data-pipeline-stopped-callout] button").click();
  await expect(mapRow.locator(".state-pill.running")).toBeVisible(SETTLE);
  await expect(ws.locator("[data-pipeline-stopped-callout]")).toHaveCount(0, SETTLE);

  // Zero weird blue .depth-tint-ov overlay box in Mapping or Depth!
  await expect(ws.locator(".depth-tint-ov")).toHaveCount(0);

  // Simple View exposes pipeline trigger buttons (Reset Map / Pause Map) powered by board.pipeline.trigger.
  await expect(ws.locator("[data-simple-triggers]")).toBeVisible(SETTLE);
  await ws.locator("[data-simple-triggers]").getByRole("button", { name: /Reset Map/i }).click();

  // Switch to Results: redesigned sidebar has Pose Summary, View Layers, Follow/Focus Robot, and Map Actions.
  await app.locator('[data-ws="results"]').click();
  const field = app.locator('[data-workspace="field"]');
  await expect(field).toBeVisible(SETTLE);
  await expect(field.locator("[data-pose-summary]")).toBeVisible();
  await expect(field.locator("[data-follow-robot]")).toBeVisible();
  await expect(field.locator("[data-focus-robot]")).toBeVisible();
  await expect(field.locator("[data-results-map-actions]")).toBeVisible();

  await field.locator("[data-trigger-reset-map]").click();
  await expect(field.locator("[data-trigger-note]")).toContainText("Reset Map sent", SETTLE);

  // Open World (Infinite) keeps the robot/camera visible & framed cleanly (never lost in a void!).
  await field.locator('[data-space="field"]').click();
  await field.locator('[data-field-menu] [data-field-env="open-grid"]').click();
  await expect(field.locator(".three-host")).toHaveAttribute("data-robot-visible", "1", SETTLE);

  expect(errors).toEqual([]);
});
