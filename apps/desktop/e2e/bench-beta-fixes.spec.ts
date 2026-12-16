// Comprehensive verification of the bench beta fixes (Sections A–D):
// A1: 1-Click Seamless OS Update & Auto-Boot + calm trial status + collapsible Advanced/Recovery drawer
// A2: Bootloader + offline board deduplication (serial, suffix, USB port, active flash run)
// A3: Calm padded sparklines with stable Y-axis range
// B4: Timestamp-synced frame ring + honest Cam FPS vs Pipeline FPS vs latency_ms
// B6: Replay-room camera filtering + toggle
// C7: Collapsible per-camera sidebar dropdowns
// D9–D13: Stopped-pipeline graph viewing, enum dropdowns + calibration/extrinsics sockets,
//         exposable node parameters, Node Groups + Custom Library + flattening, right-click context
//         menus, inline delete confirm, de-duplicated New Pipeline modal, and Simple Mode inline card.
import fs from "node:fs";
import type { Page } from "@playwright/test";
import { type Bridge, DEMO, SETTLE, acted, demoSettled, expect, test } from "./bridge";
import { filterLiveCameras, isReplayCamera } from "../src/lib/vision/cameraMatch";
import { SyncedFrameRing, sensorFpsFromStyxEntry } from "../src/lib/vision/cameraStream";
import { extractStreamMetrics } from "../src/lib/vision/cameraResults";
import {
  BUILTIN_NODE_GROUPS,
  NODE_GROUP_CATALOG_ID,
  editedDocument,
  ensureCalibrationExtrinsicsPorts,
  flattenNodeGroups,
  paramsFromEntry,
  presetFallbackGraph,
  recollapseNodeGroups,
  type NodeGroupDef,
} from "../src/lib/vision/boardPipeline";

const BOARD = DEMO.running;

async function openBoard(page: Page, bridge: Bridge) {
  await demoSettled(page);
  await acted(bridge, "board.open", BOARD.id, () =>
    page.locator("aside.side").getByText(BOARD.name, { exact: true }).click(),
  );
  await expect(page.locator("[data-board-heading]")).toHaveText(BOARD.name);
}

test("A2: Devices list merges duplicate offline sightings cleanly and never duplicates the online board", async ({ app, bridge }) => {
  await demoSettled(app);
  const { topics } = (await bridge.call("snapshot")) as { topics: { inventory: { devices: { id: string }[] } } };
  const ids = topics.inventory.devices.map((d) => d.id);
  expect(new Set(ids).size).toBe(ids.length);
  // Every rendered row in the unified Devices table corresponds to one distinct physical device.
  const rows = app.locator(".tr.dev");
  const count = await rows.count();
  const seen = new Set<string>();
  for (let i = 0; i < count; i++) {
    const devId = await rows.nth(i).getAttribute("data-device");
    expect(devId).toBeTruthy();
    expect(seen.has(devId!)).toBe(false);
    seen.add(devId!);
  }
});

test("B4 & B6: SyncedFrameRing matches capture timestamps, sensorFpsFromStyxEntry reads measured_milli, and replay-room cameras are hidden by default", () => {
  expect(sensorFpsFromStyxEntry({ measured_milli: 119965 })).toBeCloseTo(120.0, 1);
  expect(sensorFpsFromStyxEntry({ measured_fps: 60 })).toBe(60);
  expect(sensorFpsFromStyxEntry({ fps: 60 })).toBeNull();

  const metrics = extractStreamMetrics({
    camera_fps: 120.0,
    pipeline_fps: 48.5,
    latency_ms: 14.2,
    depth_status: "relative_inverse",
    map: { state: "tracking", feature_count: 142, keyframe_count: 18, point_count: 920 },
  });
  expect(metrics.cameraFps).toBe(120);
  expect(metrics.pipelineFps).toBe(48.5);
  expect(metrics.latencyMs).toBe(14.2);
  expect(metrics.depthStatus).toBe("relative_inverse");
  expect(metrics.slam?.trackedFeatures).toBe(142);
  expect(metrics.slam?.keyframes).toBe(18);
  expect(metrics.slam?.mapPoints).toBe(920);

  // SyncedFrameRing picks the exact frame whose capture_ns matches detection capture_ns.
  const ring = new SyncedFrameRing(4);
  const mkBitmap = (tag: number) => ({ width: 640, height: 480, close() {}, tag } as unknown as ImageBitmap);
  ring.push({ bitmap: mkBitmap(1), timestampNs: 1_000_000_000, captureNs: 1_000_000_000, seq: 1, width: 640, height: 480, bytes: 100, receivedAtMs: 100, fps: 30 });
  ring.push({ bitmap: mkBitmap(2), timestampNs: 1_033_000_000, captureNs: 1_033_000_000, seq: 2, width: 640, height: 480, bytes: 100, receivedAtMs: 133, fps: 30 });
  ring.push({ bitmap: mkBitmap(3), timestampNs: 1_066_000_000, captureNs: 1_066_000_000, seq: 3, width: 640, height: 480, bytes: 100, receivedAtMs: 166, fps: 30 });
  const matched = ring.match(1_034_000_000);
  expect((matched?.bitmap as unknown as { tag: number })?.tag).toBe(2);
  ring.clear();

  // Replay-room camera filtering
  expect(
    isReplayCamera({
      id: "styx.replay:room.preview",
      name: "Replay Room",
      kind: "topic",
      topic: "styx.replay:room.preview",
      field: "frame",
      live: true,
    }),
  ).toBe(true);
  expect(
    isReplayCamera({
      id: "styx.lemnos:cam0-sensor.preview",
      name: "cam0",
      kind: "topic",
      topic: "styx.lemnos:cam0-sensor.preview",
      field: "frame",
      live: true,
    }),
  ).toBe(false);
  const cams = [
    { id: "styx.replay-room.preview", name: "Replay Room", kind: "topic" as const, topic: "styx.replay-room.preview", field: "frame", live: true },
    { id: "styx.lemnos:cam0-sensor.preview", name: "cam0", kind: "topic" as const, topic: "styx.lemnos:cam0-sensor.preview", field: "frame", live: true },
  ];
  expect(filterLiveCameras(cams, false).map((c) => c.id)).toEqual(["styx.lemnos:cam0-sensor.preview"]);
  expect(filterLiveCameras(cams, true).map((c) => c.id)).toHaveLength(2);
});

test("D9–D12: enum dropdowns, calibration/extrinsics sockets, exposed params, and Node Group flattening", () => {
  // Stereo algorithm enum fallback dropdown (`sgbm`, `bm`)
  const stereoParams = paramsFromEntry({
    inputs: [{ name: "algorithm", type: "string", optional: true, default: "sgbm" }],
  });
  const alg = stereoParams.find((p) => p.key === "algorithm");
  expect(alg?.options).toEqual(["sgbm", "bm"]);

  // Explicit calibration & extrinsics sockets on stereo depth and dense mapping nodes
  // (while preserving legacy `camera` port when reported by older boards).
  const denseInputs = ensureCalibrationExtrinsicsPorts("eidos:dense.map", [
    { name: "depth", type: "Frame" },
  ]);
  expect(denseInputs.map((i) => i.name)).toContain("calibration");
  expect(denseInputs.map((i) => i.name)).toContain("extrinsics");

  const legacyStereoInputs = ensureCalibrationExtrinsicsPorts("eidos:depth.stereo", [
    { name: "left", type: "Frame" },
    { name: "right", type: "Frame" },
    { name: "camera", type: "Scalar" },
  ]);
  expect(legacyStereoInputs.map((i) => i.name)).toEqual(["left", "right", "camera", "calibration", "extrinsics"]);

  // Unified `depth-live` preset fallback graph guarantees non-empty nodes (duplicate mono/stereo templates removed)
  const fb = presetFallbackGraph("depth-live", new Map(), () => "Frame");
  expect(fb).not.toBeNull();
  expect(fb!.nodes.length).toBeGreaterThanOrEqual(3);
  expect(fb!.nodes.some((n) => n.catalogId === "eidos:depth.unified")).toBe(true);
  expect(presetFallbackGraph("mono-depth-live", new Map(), () => "Frame")).toBeNull();
  expect(presetFallbackGraph("stereo-depth-live", new Map(), () => "Frame")).toBeNull();

  // Node Group flattening + exposed_params persistence in editedDocument
  const group: NodeGroupDef = {
    id: "grp-1",
    name: "Preprocess Group",
    nodes: [
      { uid: "n1", catalogId: "eidos:image.grayscale", name: "Grayscale", x: 100, y: 100, inputs: [{ name: "frame", type: "Frame" }], outputs: [{ name: "gray", type: "Gray" }], params: [] },
      { uid: "n2", catalogId: "eidos:image.blur", name: "Blur", x: 340, y: 100, inputs: [{ name: "gray", type: "Gray" }], outputs: [{ name: "out", type: "Gray" }], params: [] },
    ],
    edges: [{ id: "ie1", fromNode: "n1", fromPortName: "gray", toNode: "n2", toPortName: "gray", type: "Gray" }],
    inputs: [{ name: "frame", type: "Frame", innerNodeUid: "n1", innerPortName: "frame" }],
    outputs: [{ name: "out", type: "Gray", innerNodeUid: "n2", innerPortName: "out" }],
  };
  const unflattenedNodes = [
    { uid: "src", catalogId: "eidos:source.camera", name: "Camera", inputs: [], outputs: [{ name: "frame", type: "Frame" as const }], params: [] },
    { uid: "grp-1", catalogId: NODE_GROUP_CATALOG_ID, name: "Preprocess Group", inputs: [{ name: "frame", type: "Frame" as const }], outputs: [{ name: "out", type: "Gray" as const }], params: [], groupDef: group },
    { uid: "det", catalogId: "eidos:detectors.apriltag_detect", name: "AprilTag", inputs: [{ name: "frame", type: "Gray" as const }], outputs: [{ name: "tags", type: "Detections" as const }], params: [] },
  ];
  const unflattenedEdges = [
    { fromNode: "src", fromPort: 0, toNode: "grp-1", toPort: 0 },
    { fromNode: "grp-1", fromPort: 0, toNode: "det", toPort: 0 },
  ];
  const flattened = flattenNodeGroups(unflattenedNodes, unflattenedEdges);
  expect(flattened.nodes.map((n) => n.catalogId)).toEqual([
    "eidos:source.camera",
    "eidos:image.grayscale",
    "eidos:image.blur",
    "eidos:detectors.apriltag_detect",
  ]);
  expect(flattened.edges).toHaveLength(3);
  const built = editedDocument(
    { graph: { nodes: [], edges: [] } },
    {
      nodes: unflattenedNodes,
      edges: unflattenedEdges,
      exposedParams: { det: ["quad_decimate"] },
    },
  );
  if ("refused" in built) throw new Error(built.refused);
  const ids = built.document.graph.nodes.map((n: { id: string }) => n.id);
  expect(ids).toEqual([
    "eidos:source.camera",
    "eidos:image.grayscale",
    "eidos:image.blur",
    "eidos:detectors.apriltag_detect",
  ]);
  expect(built.document.graph.edges).toHaveLength(3);
  expect(built.document.metadata.node_groups["grp-1"]).toBeDefined();
  expect(built.document.metadata.node_groups["grp-1"].memberIndices).toEqual([1, 2]);
  expect("groups" in built.document).toBe(false);
  expect(built.document.metadata.exposed_params.det).toEqual(["quad_decimate"]);

  // Built-in AprilTag Detector Node Group: 6 atomic stages, 1-to-many fan-out, and lossless recollapse round-trip
  const atBuiltin = BUILTIN_NODE_GROUPS.find((g) => g.name === "AprilTag Detector");
  expect(atBuiltin).toBeDefined();
  const atDef: NodeGroupDef = { ...structuredClone(atBuiltin!), id: "grp-at" };
  expect(atDef.nodes.map((n) => n.catalogId)).toEqual([
    "eidos:aruco.mask_prep_runs",
    "eidos:aruco.quads_from_runs",
    "eidos:aruco.decode",
    "eidos:aruco.validate",
    "eidos:aruco.refine",
    "eidos:aruco.pose",
  ]);
  const atNodes = [
    { uid: "src", catalogId: "eidos:source.camera", name: "Camera", x: 60, y: 120, inputs: [], outputs: [{ name: "frame", type: "Frame" as const }], params: [] },
    {
      uid: "grp-at",
      catalogId: NODE_GROUP_CATALOG_ID,
      name: atDef.name,
      x: 340,
      y: 120,
      inputs: atDef.inputs.map((i) => ({ name: i.name, type: i.type })),
      outputs: atDef.outputs.map((o) => ({ name: o.name, type: o.type })),
      params: [],
      groupDef: atDef,
    },
    { uid: "out", catalogId: "eidos:export.detections_json", name: "Export", x: 660, y: 120, inputs: [{ name: "detections", type: "Detections" as const }], outputs: [], params: [] },
  ];
  const atEdges = [
    { fromNode: "src", fromPort: 0, toNode: "grp-at", toPort: 0 },
    { fromNode: "grp-at", fromPort: 0, toNode: "out", toPort: 0 },
  ];
  const atDoc = editedDocument({ graph: { nodes: [], edges: [] } }, { nodes: atNodes, edges: atEdges });
  if ("refused" in atDoc) throw new Error(atDoc.refused);
  expect("groups" in atDoc.document).toBe(false);
  expect(atDoc.document.graph.nodes).toHaveLength(8);
  expect(atDoc.document.metadata.node_groups["grp-at"].memberIndices).toEqual([1, 2, 3, 4, 5, 6]);
  // 1-to-many fan-out: Camera.frame feeds 4 atomic stages (mask_prep_runs, decode, validate, refine)
  const frameFanOut = atDoc.document.graph.edges.filter((e: { from: { node: number; port: string } }) => e.from.node === 0 && e.from.port === "frame");
  expect(frameFanOut).toHaveLength(4);

  // Recollapse hydrated flat nodes back into a single collapsed Node Group with edges preserved
  const flatForHydrate = atDoc.document.graph.nodes.map((n: { id: string }, idx: number) => ({
    uid: `run${idx}`,
    catalogId: n.id,
    label: n.id,
    name: n.id,
    source: "Eidos" as const,
    category: "Detectors",
    x: 100 + idx * 120,
    y: 120,
    inputs: idx === 0 ? [] : [{ name: "frame", type: "Frame" as const }, { name: "detections", type: "Detections" as const }],
    outputs: idx === 7 ? [] : [{ name: "frame", type: "Frame" as const }, { name: "detections", type: "Detections" as const }, { name: "poses", type: "Pose" as const }],
    params: [],
  }));
  const flatEdgesForHydrate = atDoc.document.graph.edges.map(
    (e: { from: { node: number; port: string }; to: { node: number; port: string } }, i: number) => ({
      id: `re-${i}`,
      fromNode: `run${e.from.node}`,
      fromPort: Math.max(0, flatForHydrate[e.from.node].outputs.findIndex((p: { name: string }) => p.name === e.from.port)),
      toNode: `run${e.to.node}`,
      toPort: Math.max(0, flatForHydrate[e.to.node].inputs.findIndex((p: { name: string }) => p.name === e.to.port)),
      type: "Frame" as const,
    }),
  );
  const recollapsed = recollapseNodeGroups(flatForHydrate, flatEdgesForHydrate, atDoc.document.metadata.node_groups);
  expect(recollapsed.nodes).toHaveLength(3);
  const collapsedGrp = recollapsed.nodes.find((n) => n.catalogId === NODE_GROUP_CATALOG_ID);
  expect(collapsedGrp).toBeDefined();
  expect(collapsedGrp!.name).toBe("AprilTag Detector");
  expect(collapsedGrp!.groupDef?.nodes).toHaveLength(6);
  expect(recollapsed.edges.some((e) => e.fromNode === "run0" && e.toNode === collapsedGrp!.uid)).toBe(true);
  expect(recollapsed.edges.some((e) => e.fromNode === collapsedGrp!.uid && e.toNode === "run7")).toBe(true);
});

test("A1 & A3: 1-Click in-place OS Update auto-boots with calm trial status, collapsible recovery drawer, and stable sparklines", async ({ app, bridge }) => {
  await openBoard(app, bridge);

  // A3: Vitals sparklines render stable padded bounds (`data-spark-range`)
  const firstSpark = app.locator('[data-panel="readings"] svg.spark').first();
  await expect(firstSpark).toBeVisible(SETTLE);
  await expect.poll(async () => firstSpark.getAttribute("data-spark-range"), SETTLE).toMatch(/^-?\d/);

  // A1: Clicking Update OS on Overview stays on the Board page (opens in-place modal)
  await app.locator("[data-open-update]").click();
  await expect(app.locator("[data-ota-modal]")).toBeVisible(SETTLE);
  await expect(app.locator("[data-board-heading]")).toHaveText(BOARD.name);
  await app.locator('[data-ota-modal] [data-tab="local"]').click();

  await bridge.call("sim.pick_os_image", { slot: "slot-7", version: "2026.12.9" });
  await app.locator("[data-ota-modal] [data-pick-local]").click();

  // Auto-boots into verifying state
  await expect(app.locator("[data-ota-modal] [data-ota-progress]")).toContainText(
    "Verifying new OS (auto-confirming…)",
    SETTLE,
  );
  await app.locator("[data-ota-close]").click();

  // Persistent OTA banner shows calm verification + collapsed Advanced / Recovery drawer
  const banner = app.locator("[data-ota-banner]");
  await expect(banner).toBeVisible(SETTLE);
  await expect(banner.locator("[data-trial-status]")).toContainText("Verifying new OS (auto-confirming…)");
  const drawer = banner.locator("[data-trial-advanced]");
  await expect(drawer).toBeVisible();
  // Manual Confirm now / Roll back are tucked inside the collapsed drawer until opened
  await expect(drawer.locator("[data-trial-confirm-now]")).toBeHidden();
  await drawer.locator("summary").click();
  await expect(drawer.locator("[data-trial-confirm-now]")).toBeVisible();
  await expect(drawer.locator("[data-trial-rollback]")).toBeVisible();

  // Confirming clears trial into calm "Updated to <version>" banner
  await drawer.locator("[data-trial-confirm-now]").click();
  await expect(banner.locator("[data-ota-confirmed]")).toContainText("Updated to", SETTLE);
});

test("C7 & D9–D13: Pipelines studio full graph for stopped pipelines, Simple Mode inline card, exposed params, Node Groups, context menus, delete confirm, and de-duplicated New modal", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await bridge.call("sim.node", { helios_catalog: true, styx: true });
  await app.locator('[data-ws="pipelines"]').click();
  const ws = app.locator('[data-workspace="pipelines"]');
  await expect(ws).toBeVisible(SETTLE);

  // C7: Collapsible per-camera sidebar section collapses & re-expands
  const camToggle = ws.locator("[data-cam-group-toggle]").first();
  if ((await camToggle.count()) > 0) {
    await expect(camToggle).toHaveAttribute("aria-expanded", "true");
    await camToggle.click();
    await expect(camToggle).toHaveAttribute("aria-expanded", "false");
    await camToggle.click();
    await expect(camToggle).toHaveAttribute("aria-expanded", "true");
  }

  // D13: De-duplicated New Pipeline modal has exactly 3 tabs (Templates, Blank Graph, Clone)
  await ws.locator("[data-new-pipeline]").click();
  const tabs = app.locator("[data-new-pipeline-tabs] button");
  await expect(tabs).toHaveCount(3);
  await app.locator('[data-new-src="clone"]').click();
  await expect(app.locator("[data-unified-clone-picker]")).toBeVisible();
  await app.keyboard.press("Escape");

  // D13: Inline delete confirmation — clicking delete asks inline, Cancel keeps the card
  const firstDel = ws.locator("[data-delete-pipe]").first();
  if ((await firstDel.count()) > 0) {
    await firstDel.click();
    await expect(ws.locator("[data-confirm-delete-pipe]")).toBeVisible();
    await ws.locator("[data-cancel-delete-pipe]").click();
    await expect(ws.locator("[data-confirm-delete-pipe]")).toHaveCount(0);
  }

  // D13: Simple Mode node click stays in Simple Mode with inline card + Edit in Graph button
  await expect(ws.locator("[data-pipeline-simple-view]")).toBeVisible(SETTLE);
  const simpleNodeBtn = ws.locator("[data-pipe-nodes] button").first();
  if ((await simpleNodeBtn.count()) > 0) {
    await simpleNodeBtn.click();
    await expect(ws.locator("[data-pipeline-simple-view]")).toBeVisible();
    await expect(ws.locator("[data-simple-node-card]")).toBeVisible();
    await ws.locator("[data-edit-in-graph]").click();
  } else {
    await ws.locator('[data-pipe-mode="graph"]').click();
  }

  // D9: Graph mode ALWAYS renders full nodes (even for stopped pipelines — never "Graph not reported by the board")
  await expect(ws.locator("[data-graph-node]").first()).toBeVisible(SETTLE);
  await expect(ws).not.toContainText("Graph not reported by the board");

  // D11: Exposable node parameter adds an input socket to the selected canvas node
  const nodes = ws.locator("[data-graph-node]");
  const initialCount = await nodes.count();
  expect(initialCount).toBeGreaterThanOrEqual(2);
  let exposed = false;
  for (let i = 0; i < Math.min(initialCount, 5); i++) {
    await nodes.nth(i).click();
    const pinBtn = ws.locator("[data-expose-param]").first();
    if ((await pinBtn.count()) > 0) {
      await pinBtn.click();
      await expect(ws.locator("[data-exposed-socket]").first()).toBeVisible();
      exposed = true;
      break;
    }
  }
  expect(exposed).toBe(true);

  // D13: Right-click context menu on a Node -> Node Info modal & Duplicate
  await nodes.first().click({ button: "right" });
  const ctxMenu = app.locator("[data-graph-context-menu]");
  await expect(ctxMenu).toBeVisible();
  await expect(ctxMenu.locator('[data-ctx-action="info"]')).toBeVisible();
  await expect(ctxMenu.locator('[data-ctx-action="duplicate"]')).toBeVisible();
  await expect(ctxMenu.locator('[data-ctx-action="bypass"]')).toBeVisible();
  await expect(ctxMenu.locator('[data-ctx-action="delete"]')).toBeVisible();
  await ctxMenu.locator('[data-ctx-action="info"]').click();
  await expect(app.locator("[data-node-info-modal]")).toBeVisible();
  await app.locator("[data-node-info-modal] button").first().click();
  await expect(app.locator("[data-node-info-modal]")).toHaveCount(0);

  // D12: Multi-select two nodes (Shift+click) -> Group Selected -> double-click interior + breadcrumb -> Save to Library
  await nodes.nth(0).click();
  await nodes.nth(1).click({ modifiers: ["Shift"] });
  await expect(ws.locator("[data-group-selected]")).toBeVisible();
  await ws.locator("[data-group-selected]").click();
  const groupNode = ws.locator("[data-node-group]").first();
  await expect(groupNode).toBeVisible();
  await groupNode.click();
  await ws.locator("[data-insp-save-group]").click();
  await groupNode.dblclick();
  await expect(ws.locator("[data-group-breadcrumb]")).toBeVisible();
  await expect(ws.locator("[data-group-crumb-root]")).toBeVisible();
  await ws.locator("[data-group-crumb-root]").click();
  await expect(ws.locator("[data-group-breadcrumb]")).toHaveCount(0);

  // Saved Custom Group appears in Nodes library
  await ws.getByRole("tab", { name: /Nodes/i }).click();
  await expect(ws.locator("[data-custom-groups-section]")).toBeVisible();
});

test("B6: Unified Results workspace renders cleanly without phantom replay-room cameras or legacy depth3d tab", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await app.locator('[data-ws="results"]').click();
  await expect(app.locator('[data-workspace="field"]')).toBeVisible(SETTLE);
  await expect(app.locator('[data-workspace="depth3d"]')).toHaveCount(0);
  await app.locator('[data-space="pov"]').click();
  const camOptions = await app.locator("[data-pov-cam] option").allTextContents();
  expect(camOptions.some((o) => /replay[-:\s]?room/i.test(o))).toBe(false);
});

test("Graph zoom=1.5 crispness (no scale/will-change blur) + Built-in Node Groups + Group Input/Output boundary nodes", async ({ app, bridge }) => {
  await openBoard(app, bridge);
  await bridge.call("sim.node", { helios_catalog: true, styx: true });
  await app.locator('[data-ws="pipelines"]').click();
  const ws = app.locator('[data-workspace="pipelines"]');
  await expect(ws).toBeVisible(SETTLE);
  await ws.locator('[data-pipe-mode="graph"]').click();

  const canvas = ws.locator(".graph-canvas");
  await expect(canvas).toBeVisible(SETTLE);
  await expect(ws.locator("[data-graph-node]").first()).toBeVisible(SETTLE);

  // Zoom in via wheel until zoom >= 1.5
  const box = await canvas.boundingBox();
  expect(box).not.toBeNull();
  await app.mouse.move(box!.x + box!.width / 2, box!.y + box!.height / 2);
  for (let i = 0; i < 16; i++) {
    const z = Number(await canvas.getAttribute("data-graph-zoom"));
    if (z >= 1.5) break;
    await app.mouse.wheel(0, -120);
  }
  const zoomed = Number(await canvas.getAttribute("data-graph-zoom"));
  expect(zoomed).toBeGreaterThanOrEqual(1.48);

  // Verify `.graph-world` uses vector-crisp CSS `zoom` and no `transform: scale(...)`
  const worldStyles = await ws.locator(".graph-world").evaluate((el) => {
    const cs = getComputedStyle(el);
    return { zoom: cs.zoom, transform: cs.transform };
  });
  expect(Number(worldStyles.zoom)).toBeGreaterThanOrEqual(1.45);
  expect(worldStyles.transform).toBe("none");

  // Click empty canvas to clear selection, capture before-select screenshot
  await app.mouse.click(box!.x + 12, box!.y + 12);
  fs.mkdirSync("/tmp/atlas-verify", { recursive: true });
  await canvas.screenshot({ path: "/tmp/atlas-verify/graph-zoom-1.5-before.png" });

  // Click first node to select it; verify no transform/will-change raster blur & capture after-select screenshot
  const targetNode = ws.locator("[data-graph-node]").first();
  await targetNode.click();
  const selStyles = await targetNode.evaluate((el) => {
    const cs = getComputedStyle(el);
    return {
      transform: cs.transform,
      willChange: cs.willChange,
      left: (el as HTMLElement).style.left,
      top: (el as HTMLElement).style.top,
    };
  });
  expect(selStyles.transform).toBe("none");
  expect(selStyles.willChange).not.toBe("transform");
  await canvas.screenshot({ path: "/tmp/atlas-verify/graph-zoom-1.5-after.png" });

  // Drag the node at zoom=1.5 and verify its CSS left/top update smoothly
  const nodeBox = await targetNode.boundingBox();
  expect(nodeBox).not.toBeNull();
  const startLeft = parseFloat(selStyles.left);
  await app.mouse.move(nodeBox!.x + 30, nodeBox!.y + 14);
  await app.mouse.down();
  await app.mouse.move(nodeBox!.x + 105, nodeBox!.y + 44, { steps: 6 });
  await app.mouse.up();
  const afterLeft = await targetNode.evaluate((el) => parseFloat((el as HTMLElement).style.left));
  expect(afterLeft).toBeGreaterThan(startLeft + 25);

  // Reset zoom for built-in Node Groups palette test
  await ws.locator("[data-graph-reset]").click();

  // Open Nodes tab -> collapsible Node Groups section -> expand & insert AprilTag Detector
  await ws.getByRole("tab", { name: /Nodes/i }).click();
  const ngSection = ws.locator("[data-node-groups-section]");
  await expect(ngSection).toBeVisible(SETTLE);
  const ngToggle = ngSection.locator("[data-toggle-node-groups]");
  if ((await ngToggle.getAttribute("aria-expanded")) !== "true") {
    await ngToggle.click();
  }
  await expect(ngSection).toContainText("AprilTag Detector");
  await ngSection.locator('[data-insert-builtin-group="AprilTag Detector"]').click();

  const atGroup = ws.locator('[data-node-group]', { hasText: "AprilTag Detector" }).last();
  await expect(atGroup).toBeVisible(SETTLE);
  await atGroup.dblclick();

  // Inside the group: Blender-style Group Input & Group Output boundary nodes + all 6 atomic stages
  await expect(ws.locator("[data-group-breadcrumb]")).toBeVisible(SETTLE);
  await expect(ws.locator('[data-group-boundary="input"]')).toBeVisible();
  await expect(ws.locator('[data-group-boundary="output"]')).toBeVisible();
  // 2 boundary nodes + 6 atomic AprilTag stages = 8 nodes inside
  await expect(ws.locator("[data-graph-node]")).toHaveCount(8);
  await canvas.screenshot({ path: "/tmp/atlas-verify/node-group-apriltag-interior.png" });

  // Add a new boundary output port via `+ Add Output`, return to Root, verify exterior group outputs grew
  const beforeOutRows = await ws.locator('[data-group-boundary="output"] .g-port-row').count();
  await ws.locator("[data-group-add-output]").click();
  await expect(ws.locator('[data-group-boundary="output"] .g-port-row')).toHaveCount(beforeOutRows + 1);

  await ws.locator("[data-group-crumb-root]").click();
  await expect(ws.locator("[data-group-breadcrumb]")).toHaveCount(0);
  await expect(atGroup.locator(".g-port-row.out")).toHaveCount(beforeOutRows + 1);
});
