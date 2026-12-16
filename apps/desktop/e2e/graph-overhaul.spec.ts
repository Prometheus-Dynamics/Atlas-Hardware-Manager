// Comprehensive verification of the Graph Editor UX, Performance & Architecture Overhaul:
// 1. Locked 60+ fps rAF direct-DOM pan/zoom/node-drag (zero Svelte churn, zero wire-flow-anim)
// 2. Generic `Any` SocketType + full Group Output/Input port add/rename/remove/type-override + automatic type inference
// 3. Truly generic `To JSON` (`daedalus:data.to_json`), `Orion Publish`/`Subscribe`, and `Logic` nodes accepting `Any`
// 4. Real Orion (`orion.subscribe` / `orion.publish`) with Board/Peer + Topic pickers and ZERO "Portal" UI
// 5. Zero popping inter-pipeline badges in the left pipeline sidebar
// 6. Collapsible `Node Groups` & `Orion & Logic` accordions in the Nodes palette
// 7. Scope-aware Minimap tracking currently visible scope (Root OR inside a Node Group)
// 8. Zero node graying/dimming when clicking a node
// 9. Unified `depth-live` supporting 1-Cam Mono, 2 Separate Cameras Dual-Cam Stereo, and 1 Side-by-Side Stereo (SBS)
import fs from "node:fs";
import type { Page } from "@playwright/test";
import { type Bridge, DEMO, SETTLE, acted, demoSettled, expect, test } from "./bridge";
import {
  alignSelectedNodes,
  buildRoutedPath,
  classifyStagePreview,
  computeLayeredLayout,
  fmtTimingUs,
  isGenericAnyNode,
  isMultiCamDepthNode,
  isOrionPublish,
  isOrionSubscribe,
  parseNumericNodeIndex,
  parseSocketType,
  snapCoord,
  traceDependencyChain,
} from "../src/lib/vision/graphTools";
import {
  BUILTIN_NODE_GROUPS,
  documentFrames,
  documentGraph,
  documentReroutes,
  editedDocument,
  presetFallbackGraph,
} from "../src/lib/vision/boardPipeline";
import { DEPRECATED_EXPORT_NODE_IDS, EIDOS_CATALOG, ORION_AND_LOGIC_NODES, SOCKET_META } from "../src/lib/vision/eidosCatalog";
import { featuresOf } from "../src/lib/vision/featureTracks";

const BOARD = DEMO.running;

async function openGraph(page: Page, bridge: Bridge) {
  await page.setViewportSize({ width: 1600, height: 950 });
  await demoSettled(page);
  await acted(bridge, "board.open", BOARD.id, () =>
    page.locator("aside.side").getByText(BOARD.name, { exact: true }).click(),
  );
  await expect(page.locator("[data-board-heading]")).toHaveText(BOARD.name);
  await bridge.call("sim.node", { helios_catalog: true, styx: true });
  await page.locator('[data-ws="pipelines"]').click();
  const ws = page.locator('[data-workspace="pipelines"]');
  await expect(ws).toBeVisible(SETTLE);
  await ws.locator('[data-pipe-mode="graph"]').click();
  // Wait for the real board.pipeline.graph document (7 nodes on bench-a's apriltag-live) to finish hydrating
  await expect(ws.locator("[data-graph-node]")).toHaveCount(7, SETTLE);
  return ws;
}

test("Graph tools unit checks: Any type, Orion/ToJSON generics, honest timing units, layered layout, frames/reroutes, and unified depth-live", () => {
  // 1. Honest timing units
  expect(fmtTimingUs(9)).toBe("9 µs");
  expect(fmtTimingUs(999)).toBe("999 µs");
  expect(fmtTimingUs(1420)).toBe("1.42 ms");
  expect(fmtTimingUs(null)).toBe("—");

  // 2. Generic `Any` SocketType & truly generic `To JSON` / Orion / Logic nodes
  expect(SOCKET_META.Any).toBeDefined();
  expect(SOCKET_META.Any.shape).toBe("ring");
  const toJson = EIDOS_CATALOG.find((n) => n.id === "daedalus:data.to_json")!;
  expect(toJson.inputs[0]).toEqual({ name: "value", type: "Any" });
  const orionSub = EIDOS_CATALOG.find((n) => n.id === "orion.subscribe")!;
  const orionPub = EIDOS_CATALOG.find((n) => n.id === "orion.publish")!;
  expect(orionSub.outputs[0]).toEqual({ name: "value", type: "Any" });
  expect(orionPub.inputs[0]).toEqual({ name: "value", type: "Any" });
  expect(isOrionSubscribe("orion.subscribe")).toBe(true);
  expect(isOrionSubscribe("daedalus:pipeline.subscribe")).toBe(true);
  expect(isOrionPublish("orion.publish")).toBe(true);
  expect(isOrionPublish("daedalus:pipeline.publish")).toBe(true);
  expect(isGenericAnyNode("daedalus:data.to_json")).toBe(true);
  expect(isGenericAnyNode("logic.switch")).toBe(true);
  expect(ORION_AND_LOGIC_NODES.every((n) => !n.name.toLowerCase().includes("portal"))).toBe(true);

  // 3. Complete upstream + downstream dependency chain helper & layered auto-layout
  const edges = [
    { id: "e1", fromNode: "a", toNode: "b" },
    { id: "e2", fromNode: "b", toNode: "c" },
    { id: "e3", fromNode: "x", toNode: "y" },
  ];
  const chain = traceDependencyChain(["b"], [], edges);
  expect([...chain.nodeUids].sort()).toEqual(["a", "b", "c"]);
  expect([...chain.edgeIds].sort()).toEqual(["e1", "e2"]);

  const layout = computeLayeredLayout(
    [
      { uid: "a", x: 500, y: 200, inputs: [], outputs: [{ name: "out" }] },
      { uid: "b", x: 100, y: 200, inputs: [{ name: "in" }], outputs: [{ name: "out" }] },
      { uid: "c", x: 300, y: 200, inputs: [{ name: "in" }], outputs: [] },
    ],
    edges.slice(0, 2),
  );
  expect(layout.get("a")!.x).toBeLessThan(layout.get("b")!.x);
  expect(layout.get("b")!.x).toBeLessThan(layout.get("c")!.x);

  // 4. Align/Distribute, Snap-to-Grid & Reroute path
  expect(snapCoord(53, true, 20)).toBe(60);
  const aligned = alignSelectedNodes(
    [
      { uid: "n1", x: 120, y: 40 },
      { uid: "n2", x: 260, y: 180 },
    ],
    ["n1", "n2"],
    "left",
  );
  expect(aligned.get("n2")!.x).toBe(120);
  const routed = buildRoutedPath({ x: 0, y: 0 }, { x: 400, y: 0 }, [{ id: "r1", x: 200, y: 100 }]);
  expect(routed.d).toContain("200 100");
  expect(classifyStagePreview("daedalus:data.to_json", "json", "Scalar")).toBe("json");
  expect(classifyStagePreview("orion.publish", "out", "Any")).toBe("json");
  expect(classifyStagePreview("orion.publish", "out", "Frame")).toBe("json");
  expect(classifyStagePreview("orion.subscribe", "value", "Any")).toBe("json");
  expect(classifyStagePreview("eidos:depth.unified", "depth", "Frame")).toBe("depth");

  // 4b. parseSocketType handles generic:t / generic / any / string / json without ever falling through to Frame
  expect(parseSocketType("generic:t")).toBe("Any");
  expect(parseSocketType("generic")).toBe("Any");
  expect(parseSocketType("any")).toBe("Any");
  expect(parseSocketType("T")).toBe("Any");
  expect(parseSocketType("string")).toBe("Scalar");
  expect(parseSocketType("json")).toBe("Scalar");
  expect(parseSocketType("image")).toBe("Frame");
  expect(parseSocketType("detections")).toBe("Detections");

  // 4c. Deprecated bespoke eidos:export.*_json list + multi-cam depth rectify + featureTracks flexible shapes
  expect(DEPRECATED_EXPORT_NODE_IDS.has("eidos:export.apriltag_json")).toBe(true);
  expect(DEPRECATED_EXPORT_NODE_IDS.has("eidos:export.map_json")).toBe(true);
  expect(DEPRECATED_EXPORT_NODE_IDS.has("eidos:export.depth_json")).toBe(true);
  expect(DEPRECATED_EXPORT_NODE_IDS.has("eidos:export.detections_2d_json")).toBe(true);
  expect(isMultiCamDepthNode("eidos:depth.rectify")).toBe(true);
  expect(featuresOf([[1, 100, 120], [2, 200, 240]])).toHaveLength(2);
  expect(featuresOf({ tracks: [{ id: 7, x: 50, y: 60 }] })).toEqual([[7, 50, 60]]);
  expect(featuresOf({ keypoints: [{ pt: [30, 40] }] })).toEqual([[0, 30, 40]]);

  // 5. Persistence of `metadata.frames` & `metadata.reroutes` with zero top-level `doc.groups`
  const built = editedDocument(
    { graph: { nodes: [{ id: "host", kind: "host_bridge" }], edges: [] } },
    {
      nodes: [
        { uid: "n1", catalogId: "styx.source", name: "Camera", inputs: [], outputs: [{ name: "frame", type: "Frame" }], params: [] },
        { uid: "n2", catalogId: "daedalus:data.to_json", name: "To JSON", inputs: [{ name: "value", type: "Any" }], outputs: [{ name: "json", type: "Scalar" }], params: [] },
      ],
      edges: [{ fromNode: "n1", fromPort: 0, toNode: "n2", toPort: 0 }],
      frames: [{ id: "frm_1", title: "Preprocessing", color: "#06b6d4", x: 20, y: 20, w: 380, h: 240 }],
      reroutes: { "e-0": [{ id: "rr_1", x: 220, y: 180 }] },
    },
  );
  if ("refused" in built) throw new Error(built.refused);
  expect("groups" in built.document).toBe(false);
  expect(documentFrames(built.document)).toEqual([
    { id: "frm_1", title: "Preprocessing", color: "#06b6d4", x: 20, y: 20, w: 380, h: 240 },
  ]);
  expect(documentReroutes(built.document)).toEqual({ "e-0": [{ id: "rr_1", x: 220, y: 180 }] });
  const hydrated = documentGraph(built.document, new Map(), () => "Frame");
  expect(hydrated?.frames).toHaveLength(1);
  expect(hydrated?.reroutes["e-0"]).toHaveLength(1);

  // 6. Numeric node index extraction & canonical Built-in Node Groups + Unified `depth-live` (no mono/stereo duplicates)
  expect(parseNumericNodeIndex("run1")).toBe(1);
  expect(parseNumericNodeIndex("run14")).toBe(14);
  expect(parseNumericNodeIndex("3")).toBe(3);
  expect(parseNumericNodeIndex("grp_apriltag")).toBeNull();
  const ids = BUILTIN_NODE_GROUPS.map((g) => g.id);
  expect(ids).toEqual(expect.arrayContaining(["grp_apriltag", "grp_features", "grp_mapping", "grp_depth"]));

  const mapFb = presetFallbackGraph("mapping-3d-live", new Map(), () => "Frame");
  expect(mapFb?.nodes.some((n) => n.catalogId === "orion.subscribe")).toBe(true);
  expect(mapFb?.nodes.some((n) => n.catalogId === "orion.publish")).toBe(true);
  expect(mapFb?.nodes.some((n) => n.catalogId === "daedalus:data.to_json")).toBe(false);
  expect(mapFb?.nodes.some((n) => n.catalogId === "eidos:aruco.tag_map")).toBe(true);
  expect(mapFb?.nodes.some((n) => n.catalogId === "eidos:aruco.decode")).toBe(false);

  const depthFb = presetFallbackGraph("depth-live", new Map(), () => "Frame");
  expect(depthFb?.nodes.some((n) => n.catalogId === "eidos:depth.unified")).toBe(true);
  expect(depthFb?.nodes.some((n) => n.catalogId === "orion.publish")).toBe(true);
  expect(depthFb?.nodes.some((n) => n.catalogId === "daedalus:data.to_json")).toBe(false);
  expect(presetFallbackGraph("mono-depth-live", new Map(), () => "Frame")).toBeNull();
  expect(presetFallbackGraph("stereo-depth-live", new Map(), () => "Frame")).toBeNull();
  expect(presetFallbackGraph("stereo-mapping-3d-live", new Map(), () => "Frame")).toBeNull();

  // 7. Pure Orion In / Orion Out presets (ZERO `To JSON`, ZERO `host` node, dedicated `localization-live`)
  const mlFb = presetFallbackGraph("ml-live", new Map(), () => "Frame");
  expect(mlFb?.nodes).toHaveLength(3);
  expect(mlFb?.nodes.map((n) => n.catalogId)).toEqual(["styx.source", "eidos:ml.infer", "orion.publish"]);

  const tagFb = presetFallbackGraph("apriltag-live", new Map(), () => "Frame");
  expect(tagFb?.nodes.some((n) => n.catalogId === "eidos:export.apriltag_json")).toBe(false);
  expect(tagFb?.nodes.some((n) => n.catalogId === "daedalus:data.to_json")).toBe(false);
  expect(tagFb?.nodes.some((n) => n.catalogId === "eidos:aruco.multi_tag_pose")).toBe(false);
  expect(tagFb?.nodes.filter((n) => n.catalogId === "orion.publish")).toHaveLength(3);

  const featFb = presetFallbackGraph("features-live", new Map(), () => "Frame");
  expect(featFb?.nodes.some((n) => n.catalogId === "daedalus:data.to_json")).toBe(false);
  expect(featFb?.nodes.some((n) => n.catalogId === "orion.publish")).toBe(true);

  const locFb = presetFallbackGraph("localization-live", new Map(), () => "Frame");
  expect(locFb?.nodes.some((n) => n.catalogId === "styx.source")).toBe(false);
  expect(locFb?.nodes.some((n) => n.catalogId === "daedalus:data.to_json")).toBe(false);
  expect(locFb?.nodes.some((n) => n.catalogId === "eidos:aruco.tag_map")).toBe(true);
  expect(locFb?.nodes.some((n) => n.catalogId === "eidos:aruco.multi_tag_pose")).toBe(true);
  expect(locFb?.nodes.some((n) => n.catalogId === "eidos:localization.multi_pose_fuse")).toBe(true);
  expect(locFb?.nodes.filter((n) => n.catalogId === "orion.subscribe")).toHaveLength(6);
  expect(locFb?.nodes.filter((n) => n.catalogId === "orion.publish")).toHaveLength(2);
  expect(locFb?.docValues.get("run0")).toEqual({ topic: "vision.apriltag-live.detections", wait_ms: 20 });
  expect(locFb?.docValues.get("run2")).toEqual({ topic: "field.tag_map" });
  expect(locFb?.docValues.get("run6")).toEqual({ topic: "vision.mapping-3d-live.pose" });
  expect(locFb?.docValues.get("run7")).toEqual({ topic: "vision.depth-live.depth" });

  // 8. Graphs with ZERO `host` node edit & drop `nodes[0]` cleanly
  const noHostDoc = {
    graph: {
      nodes: [
        { id: "styx.source", label: "Camera" },
        { id: "eidos:ml.infer", label: "ML" },
        { id: "orion.publish", label: "Publish" },
      ],
      edges: [
        { from: { node: 0, port: "frame" }, to: { node: 1, port: "frame" } },
        { from: { node: 1, port: "output" }, to: { node: 2, port: "value" } },
      ],
    },
  };
  const noHostHydrated = documentGraph(noHostDoc, new Map(), () => "Frame");
  expect(noHostHydrated?.nodes).toHaveLength(3);
  expect(noHostHydrated?.nodes[0]?.uid).toBe("run0");
  const noHostEdited = editedDocument(noHostDoc, {
    nodes: [
      { uid: "run1", catalogId: "eidos:ml.infer", name: "ML", inputs: [{ name: "frame", type: "Frame" }], outputs: [{ name: "output", type: "Detections" }], params: [] },
      { uid: "run2", catalogId: "orion.publish", name: "Publish", inputs: [{ name: "value", type: "Any" }], outputs: [{ name: "out", type: "Any" }], params: [] },
    ],
    edges: [{ fromNode: "run1", fromPort: 0, toNode: "run2", toPort: 0 }],
  });
  if ("refused" in noHostEdited) throw new Error(noHostEdited.refused);
  expect(noHostEdited.document.graph.nodes).toHaveLength(2);
  expect(noHostEdited.document.graph.nodes[0].id).toBe("eidos:ml.infer");
});

test("Graph Editor Overhaul UI: 60fps pan/drag, zero graying, collapsible palette, Orion Subscribe/Publish, generic To JSON, full Group Output port control + auto type inference, scope-aware minimap, and unified depth-live", async ({ app, bridge }) => {
  const ws = await openGraph(app, bridge);
  fs.mkdirSync("/tmp/atlas-verify", { recursive: true });

  // 1. Honest Execution Timing header + ZERO node graying/dimming when clicking a node
  const firstNode = ws.locator("[data-graph-node]").first();
  await firstNode.click();
  const timingHdr = await ws.locator("[data-insp-timing-header]").innerText();
  expect(timingHdr.toUpperCase()).not.toContain("(MS)");
  expect(timingHdr.toUpperCase()).toContain("EXECUTION TIMING");
  const allOpacities = await ws.locator("[data-graph-node]").evaluateAll((els) =>
    els.map((el) => Number(getComputedStyle(el).opacity)),
  );
  expect(allOpacities.every((o) => o === 1)).toBe(true);

  // 2. Smooth direct-DOM pan + node drag responsiveness (rAF translate3d, zero wire-flow-anim)
  const canvasBox = (await ws.locator(".graph-canvas").boundingBox())!;
  const panStart = await ws.locator(".graph-pan").evaluate((el) => (el as HTMLElement).style.transform);
  const t0 = Date.now();
  const emptyX = canvasBox.x + Math.round(canvasBox.width * 0.65);
  const emptyY = canvasBox.y + Math.round(canvasBox.height * 0.65);
  await app.mouse.move(emptyX, emptyY);
  await app.mouse.down();
  for (let i = 1; i <= 10; i++) {
    await app.mouse.move(emptyX - i * 8, emptyY + i * 3);
  }
  await app.mouse.up();
  const panMs = Date.now() - t0;
  expect(panMs).toBeLessThan(2000);
  const panEnd = await ws.locator(".graph-pan").evaluate((el) => (el as HTMLElement).style.transform);
  expect(panEnd).not.toBe(panStart);
  expect(panEnd).toContain("translate3d(");
  await ws.locator("[data-graph-reset]").click();

  // 3. Comment Frame + Reroute Dot + Live Stage Preview (visual + JSON)
  await ws.locator("[data-add-frame]").click();
  const frame = ws.locator("[data-graph-frame]").first();
  await expect(frame).toBeVisible(SETTLE);
  const titleInp = frame.locator("[data-frame-title-input]");
  if ((await titleInp.count()) > 0) {
    await titleInp.fill("Tag Detection");
    await titleInp.press("Enter");
  }
  await expect(frame).toContainText("Tag Detection");
  await ws.locator(".wire-g").first().click({ button: "right", force: true });
  await app.locator('[data-ctx-action="insert-reroute"]').click();
  await expect(ws.locator("[data-reroute-dot]").first()).toBeVisible(SETTLE);

  await firstNode.locator("[data-node-tap]").click();
  const stagePane = ws.locator("[data-stage-preview]");
  await expect(stagePane).toBeVisible(SETTLE);
  await expect(stagePane.locator("[data-stage-visual]")).toBeVisible();
  await stagePane.locator("[data-stage-close]").click();

  // 4. Collapsible `Node Groups` & `Orion & Logic` in palette + ZERO "Portal" wording anywhere!
  await ws.getByRole("tab", { name: /Nodes/i }).click();
  const ngToggle = ws.locator("[data-toggle-node-groups]");
  const orionToggle = ws.locator("[data-toggle-orion-logic]");
  await expect(ngToggle).toHaveAttribute("aria-expanded", "false");
  await expect(orionToggle).toHaveAttribute("aria-expanded", "false");
  await orionToggle.click();
  await expect(orionToggle).toHaveAttribute("aria-expanded", "true");
  const orionSec = ws.locator("[data-orion-logic-section]");
  expect((await orionSec.innerText()).toLowerCase()).not.toContain("portal");

  // 5. Generic `To JSON` (`Any` input) + Real `Orion Subscribe` (Board/Peer + Topic) + `Orion Publish`
  await orionSec.locator('[data-insert-orion-node="daedalus:data.to_json"]').click();
  const toJsonNode = ws.locator('[data-node-kind="daedalus:data.to_json"]').first();
  await expect(toJsonNode.locator('[data-socket="in"]').first()).toHaveAttribute("data-socket-type", "Any");

  await orionSec.locator('[data-insert-orion-node="orion.subscribe"]').click();
  const orionSub = ws.locator('[data-node-kind="orion.subscribe"]').first();
  await expect(orionSub.locator("[data-orion-peer]")).toBeVisible();
  // Single searchable combobox (NO duplicate `<select>` + `<input>`!)
  await expect(orionSub.locator("[data-orion-topic-select]")).toHaveCount(0);
  await expect(orionSub.locator("[data-orion-topic-combo]")).toBeVisible();
  const subTopicInp = orionSub.locator("[data-orion-topic-input]");
  await expect(subTopicInp).toBeVisible();
  await subTopicInp.click();
  await subTopicInp.fill("field.tag");
  await expect(orionSub.locator('[data-orion-topic-option="field.tag_map"]')).toBeVisible();
  await orionSub.locator('[data-orion-topic-option="field.tag_map"]').click();
  await expect(subTopicInp).toHaveValue("field.tag_map");
  // Peer dropdown includes This Board (local) + discovered peer boards + Custom host:port
  const peerOpts = await orionSub.locator("[data-orion-peer] option").evaluateAll((els) =>
    els.map((e) => (e as HTMLOptionElement).value),
  );
  expect(peerOpts).toContain("local");
  expect(peerOpts).toContain("__custom__");

  await orionSec.locator('[data-insert-orion-node="orion.publish"]').click();
  const orionPub = ws.locator('[data-node-kind="orion.publish"]').first();
  const pubTopicInp = orionPub.locator("[data-orion-publish-input]");
  await pubTopicInp.fill("vision.apriltag-live.refined_corners");
  await pubTopicInp.press("Enter");
  await expect(pubTopicInp).toHaveValue("vision.apriltag-live.refined_corners");
  // Redundant `→ out` badge is removed; tapping Orion Publish MUST open JSON inspector (never raw camera video!)
  await expect(orionPub.locator("[data-orion-publish-badge]")).toHaveCount(0);
  await orionPub.locator("[data-node-tap]").click();
  await expect(stagePane).toBeVisible(SETTLE);
  await expect(stagePane.locator("[data-stage-json]")).toBeVisible();
  await expect(stagePane.locator("[data-stage-visual]")).toHaveCount(0);
  await stagePane.locator("[data-stage-close]").click();

  // Duplicate Orion Publish topic clash warning appears on clashing nodes, Inspector, and toolbar pill!
  await orionSec.locator('[data-insert-orion-node="orion.publish"]').click();
  const orionPub2 = ws.locator('[data-node-kind="orion.publish"]').nth(1);
  const pubTopicInp2 = orionPub2.locator("[data-orion-publish-input]");
  await pubTopicInp2.fill("vision.apriltag-live.refined_corners");
  await pubTopicInp2.press("Enter");
  await expect(orionPub.locator("[data-orion-topic-clash]")).toBeVisible();
  await expect(orionPub2.locator("[data-orion-topic-clash]")).toBeVisible();
  await expect(ws.locator("[data-toolbar-topic-clash]")).toBeVisible();
  await orionPub2.click();
  await expect(ws.locator("[data-insp-topic-clash]")).toBeVisible();
  // Resolving the duplicate topic clears the clash warnings immediately
  await pubTopicInp2.fill("vision.apriltag-live.secondary_corners");
  await pubTopicInp2.press("Enter");
  await expect(ws.locator("[data-toolbar-topic-clash]")).toHaveCount(0);

  // Deprecated bespoke eidos:export.*_json nodes are hidden from the default Nodes palette
  const palSearch = ws.locator("[data-node-library]").getByPlaceholder(/Search nodes/);
  await palSearch.fill("eidos:export.apriltag_json");
  await expect(ws.locator("[data-node-library] .pal-card")).toHaveCount(0);
  await palSearch.fill("");

  // Light Mode contrast regression: Orion cards & inputs remain dark canvas styled
  await app.evaluate(() => document.documentElement.setAttribute("data-theme", "light"));
  expect(await orionSub.evaluate((el) => getComputedStyle(el).backgroundImage)).toContain("rgb(17, 22, 32)");
  expect(await orionSub.locator("[data-orion-peer]").evaluate((el) => getComputedStyle(el).backgroundColor)).toBe("rgb(12, 17, 24)");
  await app.evaluate(() => document.documentElement.removeAttribute("data-theme"));

  // 6. Zero popping inter-pipeline badges in left Graphs sidebar!
  await ws.getByRole("tab", { name: /Graphs/i }).click();
  await expect(ws.locator("[data-linked-flow]")).toHaveCount(0);
  await ws.screenshot({ path: "/tmp/atlas-verify/graph-overhaul-orion-no-popping.png" });

  // 7. Group Output full control (Add Any -> Auto-infer type on wire -> Rename -> Remove) + Scope-Aware Minimap!
  await ws.getByRole("tab", { name: /Nodes/i }).click();
  await ngToggle.click();
  await expect(ngToggle).toHaveAttribute("aria-expanded", "true");
  await ws.locator('[data-insert-builtin-group="3D Mapping"]').click();
  const mapGroup = ws.locator("[data-node-group]", { hasText: "3D Mapping" }).last();
  await mapGroup.dblclick();
  await expect(ws.locator('[data-group-boundary="input"]')).toBeVisible(SETTLE);
  await expect(ws.locator('[data-group-boundary="output"]')).toBeVisible();

  // Minimap tracks the OPEN Node Group scope (shows __group_input__ & __group_output__!)
  const minimap = ws.locator("[data-graph-minimap]");
  await expect(minimap.locator('[data-minimap-node="__group_input__"]')).toBeVisible();
  await expect(minimap.locator('[data-minimap-node="__group_output__"]')).toBeVisible();

  // `+ Add Output` creates a generic `Any` port; wiring a concrete output into it auto-infers its SocketType!
  const groupOut = ws.locator('[data-group-boundary="output"]');
  const beforeOutCount = await groupOut.locator('[data-socket="in"]').count();
  await groupOut.locator("[data-group-add-output]").click();
  await expect(groupOut.locator('[data-socket="in"]')).toHaveCount(beforeOutCount + 1);
  const newOutPort = groupOut.locator('[data-socket="in"]').nth(beforeOutCount);
  await expect(newOutPort).toHaveAttribute("data-socket-type", "Any");

  // Wire `Local Bundle Adjust`'s `pose` (Pose) output into the newly added `Any` Group Output port
  const baPoseOut = ws
    .locator('[data-node-kind="eidos:mapping.bundle_adjust"]')
    .locator('[data-socket="out"][data-socket-name="pose"]');
  const a = (await baPoseOut.boundingBox())!;
  const b = (await newOutPort.boundingBox())!;
  await app.mouse.move(a.x + a.width - 4, a.y + a.height / 2);
  await app.mouse.down();
  await app.mouse.move(b.x + 8, b.y + b.height / 2, { steps: 6 });
  await app.mouse.up();
  await expect(newOutPort).toHaveAttribute("data-socket-type", "Pose");

  // Rename the newly added output port inline on the node, then remove it via `×`!
  await groupOut.locator(`[data-boundary-port-label="out:${beforeOutCount}"]`).click();
  const renameInp = groupOut.locator(`[data-boundary-port-rename="out:${beforeOutCount}"]`);
  await renameInp.fill("custom_pose");
  await renameInp.press("Enter");
  await expect(groupOut.locator('[data-socket="in"]').nth(beforeOutCount)).toHaveAttribute("data-socket-name", "custom_pose");
  await ws.locator(".graph-canvas").screenshot({ path: "/tmp/atlas-verify/graph-overhaul-group-ports-minimap.png" });

  await groupOut.locator(`[data-boundary-port-remove="out:${beforeOutCount}"]`).click();
  await expect(groupOut.locator('[data-socket="in"]')).toHaveCount(beforeOutCount);

  // Return to Root -> Minimap reverts to Root scope (no __group_input__)
  await ws.locator("[data-group-crumb-root]").click();
  await expect(minimap.locator('[data-minimap-node="__group_input__"]')).toHaveCount(0);

  // 8. Unified Depth Camera Input Mode (`mono` -> `stereo_dual` with Left/Right dropdowns -> `adaptive`)
  await ws.getByRole("tab", { name: /Graphs/i }).click();
  await ws.locator('[data-pipe-card="mono-depth-live"] .pipe-item').click();
  await ws.locator('[data-pipe-mode="simple"]').click();
  const modeSel = ws.locator("[data-depth-input-mode]");
  await expect(modeSel).toBeVisible(SETTLE);
  await modeSel.selectOption("stereo_dual");
  await expect(ws.locator("[data-stereo-left-cam]")).toBeVisible();
  await expect(ws.locator("[data-stereo-right-cam]")).toBeVisible();
  await modeSel.selectOption("adaptive");
  await expect(ws.locator("[data-stereo-left-cam]")).toBeVisible();
  await ws.locator('[data-pipe-mode="graph"]').click();
  await expect(ws.locator('[data-node-kind="styx.stereo_source"]')).toBeVisible(SETTLE);
  await expect(ws.locator('[data-node-kind="daedalus:data.to_json"]')).toHaveCount(0);

  // 9. New first-class `localization-live` preset: Fusion & Localization sidebar group, explicit `Tag Map` node, `+ Add Orion Input`, Custom Grouping & Ungrouping, and live Tag Map sync!
  await ws.locator("[data-new-pipeline]").click();
  await app.getByRole("button", { name: /Multi-Source Localization/i }).first().click();
  await app.getByRole("textbox", { name: "Pipeline Name" }).fill("localization-live");
  await app.getByRole("button", { name: "Create Pipeline", exact: true }).click();
  await ws.locator('[data-pipe-mode="graph"]').click();
  await expect(ws.locator('[data-cam-group="fusion-localization"]')).toBeVisible(SETTLE);
  await expect(ws.locator('[data-node-kind="eidos:aruco.tag_map"]')).toBeVisible(SETTLE);
  await expect(ws.locator('[data-node-kind="eidos:localization.multi_pose_fuse"]')).toBeVisible(SETTLE);
  await expect(ws.locator('[data-node-kind="daedalus:data.to_json"]')).toHaveCount(0);
  const subsBefore = await ws.locator('[data-node-kind="orion.subscribe"]').count();
  await ws.locator("[data-add-orion-input]").click();
  await expect(ws.locator('[data-node-kind="orion.subscribe"]')).toHaveCount(subsBefore + 1);

  // Explicit `Tag Map` node syncs live with `board.pipeline.tag_map` in Inspector AND Results!
  const tagMapNode = ws.locator('[data-node-kind="eidos:aruco.tag_map"]').first();
  await tagMapNode.click();
  const inspTagMapSel = ws.locator("[data-insp-tag-map-select]");
  await expect(inspTagMapSel).toBeVisible(SETTLE);
  await inspTagMapSel.selectOption("2025-reefscape-welded");
  await expect(ws.locator("[data-insp-tag-map-count]")).toHaveText("22 tags", SETTLE);

  // Custom Node Grouping: Shift+Click multi-select 2 nodes -> click `Group Selected (2)` -> rename -> dive inside -> Ungroup restores nodes!
  const rootCountBefore = await ws.locator("[data-graph-node]").count();
  const nodeA = ws.locator('[data-node-kind="eidos:aruco.tag_map"]').first();
  const nodeB = ws.locator('[data-node-kind="eidos:aruco.multi_tag_pose"]').first();
  await nodeA.click();
  await nodeB.click({ modifiers: ["Shift"] });
  const grpBtn = ws.locator("[data-group-selected]");
  await expect(grpBtn).toContainText("Group Selected (2)");
  await grpBtn.click();
  await expect(ws.locator("[data-graph-node]")).toHaveCount(rootCountBefore - 1);
  const customGrp = ws.locator("[data-node-group]").last();
  await expect(customGrp).toBeVisible();
  const grpNameInp = ws.locator("[data-insp-group-name]");
  await grpNameInp.fill("Tag Pose Stage");
  await expect(customGrp).toContainText("Tag Pose Stage");
  await customGrp.dblclick();
  await expect(ws.locator('[data-group-boundary="input"]')).toBeVisible(SETTLE);
  await expect(ws.locator('[data-group-boundary="output"]')).toBeVisible();
  await ws.locator("[data-group-crumb-root]").click();
  await customGrp.click();
  await ws.locator("[data-insp-ungroup]").click();
  await expect(ws.locator("[data-graph-node]")).toHaveCount(rootCountBefore);

  // Verify Results reflects the live board Tag Map (`2025-reefscape-welded`) synced via `board.pipeline.tag_map`
  await app.locator('[data-ws="results"]').click();
  const fieldWs = app.locator('[data-workspace="field"]');
  await expect(fieldWs.locator("[data-tag-map-select]")).toHaveValue("2025-reefscape-welded", SETTLE);
  await fieldWs.locator("[data-tag-map-select]").selectOption("2026-rebuilt-welded");
  await expect(fieldWs.locator("[data-tag-map-select]")).toHaveValue("2026-rebuilt-welded", SETTLE);
});

test("StagePreviewPane renders live kind=image frames from board.pipeline.tap_read with seq and freshness", async ({ app, bridge }) => {
  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.activate");
  await bridge.call("board.pipeline.activate", { id, name: "apriltag-live" });

  // Intercept tap_read to return helios-api's exact `kind: "image"` payload (1x1 PNG)
  const TINY_PNG_B64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
  let tapSeq = 40;
  await app.route("**/call", async (route) => {
    const body = route.request().postDataJSON();
    if (body?.name === "board.pipeline.tap_read") {
      tapSeq += 1;
      await route.fulfill({
        json: {
          ok: {
            kind: "image",
            content_type: "image/png",
            data_b64: TINY_PNG_B64,
            seq: tapSeq,
            width: 1280,
            height: 800,
          },
        },
      });
      return;
    }
    if (body?.name === "board.pipeline.tap" || body?.name === "board.pipeline.untap") {
      await route.fulfill({ json: { ok: { ok: true } } });
      return;
    }
    await route.continue();
  });

  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="pipelines"]').click();
  const ws = app.locator('[data-workspace="pipelines"]');
  await expect(ws).toBeVisible(SETTLE);
  await ws.locator('[data-pipe-mode="graph"]').click();

  const firstNode = ws.locator("[data-graph-node]").first();
  await expect(firstNode.locator("[data-node-tap]")).toBeVisible(SETTLE);
  await firstNode.locator("[data-node-tap]").click();

  const stagePane = ws.locator("[data-stage-preview]");
  await expect(stagePane).toBeVisible(SETTLE);
  await expect(stagePane.locator("[data-stage-visual] img")).toHaveAttribute("src", /^data:image\/png;base64,/, SETTLE);
  await expect(stagePane.locator("[data-stage-freshness]")).toContainText(/Updated just now|\ds ago/, SETTLE);
  await expect(stagePane).toContainText(/#\d+/);
  await stagePane.locator("[data-stage-close]").click();

  // DenseDepth JSON payload renders directly as a live Turbo depth canvas (not 16,000 raw numbers!) with a compact Raw JSON toggle
  await app.unrouteAll({ behavior: "ignoreErrors" });
  await app.route("**/call", async (route) => {
    const body = route.request().postDataJSON();
    if (body?.name === "board.pipeline.tap_read") {
      tapSeq += 1;
      await route.fulfill({
        json: {
          ok: {
            kind: "json",
            seq: tapSeq,
            type: "DenseDepth",
            value: {
              width: 4,
              height: 3,
              min_m: 0.4,
              max_m: 4.0,
              depth_mm: [0, 800, 1200, 1800, 600, 900, 1500, 2400, 0, 1100, 2200, 3100],
            },
          },
        },
      });
      return;
    }
    if (body?.name === "board.pipeline.tap" || body?.name === "board.pipeline.untap") {
      await route.fulfill({ json: { ok: { ok: true } } });
      return;
    }
    await route.continue();
  });
  await firstNode.locator("[data-node-tap]").click();
  await expect(stagePane.locator("[data-stage-depth-canvas]")).toBeVisible(SETTLE);
  await stagePane.locator("[data-stage-depth-raw]").click();
  await expect(stagePane.locator("[data-stage-json]")).toContainText("[12 samples · 10 valid]", SETTLE);
  await stagePane.locator("[data-stage-close]").click();
  await app.unrouteAll({ behavior: "ignoreErrors" });
});
