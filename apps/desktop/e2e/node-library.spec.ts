// The node list as a board gives it, on the simulated board serving HeliOS's fixture (atlas-sim-node
// `board-pipeline.json`, 244 nodes, 24 of them copies the planner inserts): every card is titled as the canvas titles
// its node, from one source (the board's own `label`, else Atlas's words for the id, else the label the board's runs
// give it, else the id read as words, never the raw id, its acronyms in capitals); each kind is in one group for what
// it does (the board's catalog gives none: Atlas's words by the id's part), never a catch-all and never two groups of
// one meaning; a description's code marks are shown as code; a kind's optional inputs with a value of their own are
// its settings: a slider over exactly the `min`..`max` the board declares, else a number box, odd where it says
// `odd`, sent as typed constants; and a graph's card counts its nodes as its canvas draws them.
import type { Locator, Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";
import { editedDocument, fitSetting, paramsFromConfig, paramsFromEntry, refusalText, sliderCanSet } from "../src/lib/vision/boardPipeline";
import type { CatalogParam } from "../src/lib/vision/eidosCatalog";

/** Sets a node setting as a user types it: a slider's value typed in its value box, or a number box. */
async function setSetting(ws: Locator, key: string, value: string) {
  const row = ws.locator(`[data-param="${key}"]`);
  if ((await row.locator(".sc-val").count()) > 0) {
    await row.locator(".sc-val").click();
    await row.locator(".sc-edit").fill(value);
    await row.locator(".sc-edit").press("Enter");
    await expect(row.locator(".sc-val")).toHaveText(value);
  } else {
    await row.locator("input").fill(value);
    await row.locator("input").press("Enter");
    await expect(row.locator("input")).toHaveValue(value);
  }
}

/** A setting's value as shown: a slider's value box, a number box, or a value shown and not offered. */
async function settingShown(ws: Locator, key: string): Promise<string | undefined> {
  const row = ws.locator(`[data-param="${key}"]`);
  if ((await row.locator(".param-ro").count()) > 0) return (await row.locator(".param-ro").textContent())?.trim();
  if ((await row.locator(".sc-val").count()) > 0) return (await row.locator(".sc-val").textContent())?.trim();
  return row.locator("input").inputValue();
}

test("a slider is drawn only where it can set the value: a thousand positions at most, the default one of them", () => {
  expect(sliderCanSet(0, 1000, 1, 500), "0 to 1000 in steps of 1, 500 by default").toBe(true);
  expect(sliderCanSet(0, 255, 1, 16), "Contrast Low").toBe(true);
  expect(sliderCanSet(0, 255, 1, 235), "Contrast High").toBe(true);
  expect(sliderCanSet(0, 255, 1, 0), "a colour-mask bound at 0").toBe(true);
  expect(sliderCanSet(0, 255, 1, 255), "a colour-mask bound at 255").toBe(true);
  expect(sliderCanSet(0, 1, 0.001, 1), "a saturation bound at 1, in steps of 0.001").toBe(true);
  expect(sliderCanSet(0.000001, 1000, 0.0001, 0.1651), "Tag size").toBe(false);
  expect(sliderCanSet(0, 1000, 0.01, 2), "no step: the shown precision, 100,000 positions").toBe(false);
  expect(sliderCanSet(0.000001, 1e6, 1000, 1), "reprojection fx: its default 1 is no position").toBe(false);
  const [size] = paramsFromConfig([{ fields: [{ name: "tag_size_m", type: "f64", default: 0.1651, min: 0.000001, max: 1000, step: 0.0001 }] }]);
  expect(size).toMatchObject({ unranged: true, min: 0.000001, max: 1000 });
  expect(fitSetting(size!, 5000)).toBe(1000);
});

test("a refused deploy is shown in the board's words, whole", () => {
  const said = "node 3 (eidos:depth.stereo) port `num_disparities`: 999 is above its maximum 256";
  expect(refusalText([{ message: said, severity: "error" }])).toBe(said);
  expect(refusalText([{ message: said }, { message: "second" }])).toBe(`${said}\nsecond`);
  expect(refusalText(said)).toBe(said);
  expect(refusalText([])).toBe("The board did not store the graph, and did not say why.");
});

test("a setting's control is what the board declares: a slider over min..max, else a number box; odd kept odd", () => {
  const [both, low, none, odd] = paramsFromConfig([
    {
      fields: [
        { name: "both", type: "i64", default: 16, min: 0, max: 255, step: 1, odd: false },
        { name: "low", type: "f64", default: 0.5, min: 0, max: null, step: null, odd: false },
        { name: "none", type: "i64", default: 3, min: null, max: null, step: null, odd: false },
        { name: "odd", type: "u32", default: 3, min: 0, max: 30, step: null, odd: true },
      ],
    },
  ]);
  expect(both).toMatchObject({ min: 0, max: 255, step: 1 });
  expect(both!.unranged).toBeUndefined();
  // Only a lower limit: a number box, held at or above it.
  expect(low).toMatchObject({ unranged: true, min: 0, max: Number.POSITIVE_INFINITY });
  expect(fitSetting(low!, -2)).toBe(0);
  expect(none).toMatchObject({ unranged: true });
  // Odd only: the slider runs 1..29 in steps of 2; a typed even value is made odd.
  expect(odd).toMatchObject({ min: 1, max: 29, step: 2, odd: true });
  expect([fitSetting(odd!, 4), fitSetting(odd!, 30), fitSetting(odd!, -5)]).toEqual([5, 29, 1]);
});

/** Apply to a newly placed node, as the graph editor does. */
function constantsOf(catalogId: string, params: CatalogParam[]): Record<string, { type: string; value: unknown }> {
  const node = { uid: "added", catalogId, name: catalogId, params, inputs: [], outputs: [] };
  const built = editedDocument({ graph: { nodes: [], edges: [] } }, { nodes: [node], edges: [] });
  if ("refused" in built) throw new Error(built.refused);
  return built.document.graph.nodes[0].consts ?? {};
}

test("Eidos usize settings keep the saved catalog bounds and Apply writes typed integers", () => {
  type Entry = { id: string; config: { fields: { name: string; type: string; default: unknown; min: number | null; max: number | null }[] }[] };
  const fixture = new URL("../../../crates/testing/sim-node/src/board-pipeline.json", import.meta.url);
  const saved: { catalog_pages: { nodes: Entry[] }[] } = JSON.parse(readFileSync(fixture, "utf8"));
  const kinds = new Set<string>();
  let count = 0;
  for (const entry of saved.catalog_pages.flatMap((page) => page.nodes)) {
    const fields = entry.config.flatMap((group) => group.fields).filter((field) => field.type === "usize");
    if (!fields.length) continue;
    kinds.add(entry.id);
    const params = paramsFromEntry(entry);
    for (const field of fields) {
      const p = params.find((p) => p.key === field.name)!;
      expect(p, entry.id).toMatchObject({ boardType: "usize", value: field.default, min: field.min, max: field.max, step: 1 });
      expect(p.text).toBeUndefined();
      expect(constantsOf(entry.id, [p])).toEqual({});
      for (const bound of [p.min, p.max]) {
        const value = fitSetting(p, bound);
        expect(value).toBe(bound);
        expect(constantsOf(entry.id, [{ ...p, value }])).toEqual(value === field.default ? {} : { [p.key]: { type: "int", value } });
      }
      count++;
    }
  }
  expect([count, kinds.size]).toEqual([28, 11]);
});

test("usize and isize optional inputs accept zero and signed offsets", () => {
  const [count, offset] = paramsFromEntry({
    inputs: [
      { name: "count", type: "usize", default: 2, optional: true },
      { name: "offset", type: "isize", default: 0, optional: true },
    ],
  });
  expect(count).toMatchObject({ unranged: true, min: 0, step: 1 });
  expect(offset).toMatchObject({ unranged: true, min: Number.NEGATIVE_INFINITY, step: 1 });
  expect(fitSetting(count!, -1)).toBe(0);
  expect(fitSetting(offset!, -3.8)).toBe(-4);
  expect(constantsOf("test:window", [count!, offset!])).toEqual({});
  for (const [n, delta] of [[0, -4], [Number.MAX_SAFE_INTEGER, Number.MIN_SAFE_INTEGER]] as const) {
    expect(constantsOf("test:window", [{ ...count!, value: n }, { ...offset!, value: delta }])).toEqual({
      count: { type: "int", value: n },
      offset: { type: "int", value: delta },
    });
  }
});

test("isize bounds are inclusive and a missing numeric default never writes a placeholder zero", () => {
  const [offset, missing] = paramsFromConfig([{ fields: [
    { name: "offset", type: "isize", default: 0, min: -12, max: 12 },
    { name: "missing", type: "usize", default: null },
  ] }]);
  expect(offset!.unranged).toBeUndefined();
  for (const bound of [-12, 12]) {
    const value = fitSetting(offset!, bound);
    expect(constantsOf("test:window", [{ ...offset!, value }, missing!])).toEqual({ offset: { type: "int", value: bound } });
  }
});

async function openNodes(app: Page, bridge: { call: (m: string, a: object) => Promise<unknown> }, run: boolean) {
  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: true, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.deploy");
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="pipelines"]').click();
  const ws = app.locator('[data-workspace="pipelines"]');
  if (run) {
    const row = ws.locator(".pipe-list .pipe-wrap", { hasText: "apriltag-live" }).first();
    await expect(row).toBeVisible(SETTLE);
    await row.locator(".pipe-item").click();
    await row.getByRole("button", { name: "Activate" }).click();
    await expect(row.locator(".state-pill.running")).toBeVisible(SETTLE);
    await ws.locator('[data-pipe-mode="graph"]').click();
    await expect(ws.locator("[data-graph-node]")).toHaveCount(7, SETTLE);
  }
  await ws.getByRole("tab", { name: /^Nodes\b/ }).click();
  const library = ws.locator("[data-node-library]");
  await expect(ws.locator("[data-node-count]")).toHaveText("216", SETTLE);
  return { ws, library, id };
}

const search = async (library: Locator, text: string) => library.getByPlaceholder(/Search nodes/).fill(text);

test("a card is titled as the canvas titles its node, never by the raw id", async ({ app, bridge }) => {
  const { ws, library } = await openNodes(app, bridge, true);
  // Every id has a dot, so this lists every card, every group open (4 deprecated bespoke eidos:export.*_json hidden).
  await search(library, ".");
  const titles = await library.locator(".pal-card .pal-card-top b").allTextContents();
  expect(titles).toHaveLength(216);
  expect(titles.filter((t) => /^[a-z0-9_]+[:.][a-z0-9_.:]+$/.test(t.trim()))).toEqual([]);

  // The detector the canvas shows as "AprilTag Pose" is the card "AprilTag Pose", whole.
  await search(library, "eidos:detectors.apriltag_pose");
  const card = library.locator(".pal-card");
  await expect(card).toHaveCount(1);
  await expect(card.locator(".pal-card-top b")).toHaveText("AprilTag Pose");
  const head = (title: string) => ws.locator("[data-graph-node] .g-node-head").getByText(title, { exact: true });
  await expect(head("AprilTag Pose")).toHaveCount(1);
  const shown = (await card.locator(".pal-card-top b").evaluate((b) => b.scrollWidth <= b.clientWidth)) as boolean;
  expect(shown, "the card's title is cut off").toBe(true);

  // The board's own title for a kind, where it gives one, is its title.
  await search(library, "helios.orion_imu_source");
  await expect(card.locator(".pal-card-top b")).toHaveText("Board IMU over Orion");

  // A badge is the provider that declares the kind, in capitals: HeliOS's fusion sources are HELIOS, a camera
  // source STYX, a detector EIDOS; nothing here is Daedalus's own.
  await expect(card.locator("[data-badge]")).toHaveText("HELIOS", { useInnerText: true });
  for (const [id, badge] of [["helios.nt4_limelight_source", "HELIOS"], ["styx.source", "STYX"], ["lemnos.imu", "LEMNOS"], ["eidos:detectors.apriltag_pose", "EIDOS"]] as const) {
    await search(library, id);
    await expect(card.first().locator("[data-badge]")).toHaveText(badge, { useInnerText: true });
  }
  const canvasBadges = await ws.locator("[data-graph-node] [data-badge]").evaluateAll((b) => b.map((e) => (e as HTMLElement).innerText));
  expect(canvasBadges.length).toBeGreaterThan(0);
  expect(canvasBadges.filter((b) => !["EIDOS", "STYX", "LEMNOS", "HELIOS"].includes(b))).toEqual([]);

  // A kind Atlas has no words for: its id as words, the same on its card and on the node it adds.
  await search(library, "eidos:mask.triangle_threshold");
  await expect(card.locator(".pal-card-top b")).toHaveText("Triangle Threshold");
  await card.click();
  await expect(head("Triangle Threshold")).toHaveCount(1);

  // Acronyms in capitals, joining words in lower case; a one-word name with its family, read as a name.
  for (const [id, title] of [
    ["eidos:color.hls_to_rgb", "HLS to RGB"],
    ["eidos:features.orb", "ORB Features"],
    ["eidos:features.fast", "FAST Features"],
    ["eidos:pyramid.build", "Pyramid Build"],
    ["eidos:sampling.grid", "Sampling Grid"],
    ["eidos:io.decode_pgm", "Decode PGM"],
    ["eidos:draw.frame_overlay.additive", "Frame Overlay Additive"],
  ] as const) {
    await search(library, id);
    await expect(card.locator(".pal-card-top b")).toHaveText(title);
  }

  // A description's code marks are code, never backticks.
  await search(library, ".");
  expect((await library.locator(".pal-card .pal-desc").allTextContents()).filter((t) => t.includes("`"))).toEqual([]);
  await search(library, "contrast_stretch");
  await expect(card.locator(".pal-desc code")).toHaveText("low..=high");
});

test("each kind is in one group for what it does, one group for each meaning, no catch-all", async ({ app, bridge }) => {
  const { library } = await openNodes(app, bridge, false);
  const groups = library.locator(".cat-sec");
  await expect(groups.first()).toBeVisible(SETTLE);
  const titles = (await library.locator(".cat-title").allTextContents()).map((t) => t.trim());
  expect(titles).toEqual([
    "Camera & Input",
    "Sensors",
    "Filters & Preprocess",
    "Color & Threshold",
    "Contours & Morphology",
    "AprilTag & Fiducials",
    "AI & ML",
    "Pose & Geometry",
    "Features & Motion",
    "Drawing & Overlays",
  ]);
  const counts = (await library.locator(".cat-cnt").allTextContents()).map(Number);
  expect(counts.reduce((a, b) => a + b, 0)).toBe(216);

  // The keyframe depth node is where Atlas's words put it.
  await search(library, "eidos:dense.map");
  const sec = library.locator(".cat-sec").filter({ has: app.locator(".pal-card") });
  await expect(sec).toHaveCount(1);
  await expect(sec.locator(".cat-title")).toHaveText("Pose & Geometry");
  await expect(sec.locator(".pal-card-top b")).toHaveText("Dense Depth Map");
});

test("Mask Prep radius is a whole-number slider and Apply stores its upper bound", async ({ app, bridge }) => {
  const { ws, library, id } = await openNodes(app, bridge, true);
  await search(library, "eidos:aruco.mask_prep");
  await library.getByText("Mask Prep", { exact: true }).click();
  const slider = ws.locator('[data-param="radius"] .sc-range');
  await expect(slider).toHaveAttribute("min", "1");
  await expect(slider).toHaveAttribute("max", "15");
  await expect(slider).toHaveAttribute("step", "1");
  expect(await settingShown(ws, "radius")).toBe("3");
  await setSetting(ws, "radius", "15");
  await ws.locator("[data-plan-apply]").click();
  await expect(ws.locator("[data-plan-edited]")).toHaveCount(0, SETTLE);
  const kept = (await bridge.call("board.pipeline.graph", { id, name: "apriltag-live (edited)" })) as {
    document: { graph: { nodes: { id: string; consts?: Record<string, unknown> }[] } };
  };
  expect(kept.document.graph.nodes.find((n) => n.id === "eidos:aruco.mask_prep")?.consts).toEqual({ radius: { type: "int", value: 15 } });
});

// Contrast Stretch's Low and High are optional inputs with defaults (16, 235): the inspector offers them as settings,
// the node draws only its frame in and out, and a change is sent in the applied document as a typed int constant.
test("Contrast Stretch's Low and High are settings, sent as typed constants", async ({ app, bridge }) => {
  const { ws, library, id } = await openNodes(app, bridge, true);
  await search(library, "contrast_stretch");
  const card = library.locator(".pal-card");
  await expect(card.locator(".pal-card-top b")).toHaveText("Contrast Stretch");
  await expect(library.locator(".cat-sec").filter({ has: app.locator(".pal-card") }).locator(".cat-title")).toHaveText("Filters & Preprocess");
  await card.click();
  const node = ws.locator("[data-graph-node]").filter({ has: app.locator(".g-node-head").getByText("Contrast Stretch", { exact: true }) });
  await expect(node).toHaveCount(1);
  await expect(node.locator(".g-port-row.in")).toHaveText([/^\s*frame\s*$/]);
  await expect(node.locator(".g-port-row.out")).toHaveText([/^\s*frame\s*$/]);

  // The board declares Low and High 0..255: sliders over exactly that, at the defaults 16 and 235.
  for (const [key, value] of [["low", "16"], ["high", "235"]] as const) {
    const row = ws.locator(`[data-param="${key}"]`);
    await expect(row.locator(".sc-range")).toHaveAttribute("min", "0");
    await expect(row.locator(".sc-range")).toHaveAttribute("max", "255");
    await expect(row.locator(".sc-bounds")).toHaveText(/^\s*0\s*255\s*$/);
    expect(await settingShown(ws, key)).toBe(value);
  }
  await setSetting(ws, "low", "24");
  await setSetting(ws, "high", "200");

  await ws.locator("[data-plan-apply]").click();
  await expect
    .poll(async () => ((await bridge.call("board.pipeline.list", { id })) as { active: { graph: string } | null }).active?.graph, SETTLE)
    .toBe("apriltag-live (edited)");
  const kept = (await bridge.call("board.pipeline.graph", { id, name: "apriltag-live (edited)" })) as {
    document: { graph: { nodes: { id: string; label?: string; consts?: Record<string, unknown> }[] } };
  };
  const stretch = kept.document.graph.nodes.find((n) => n.id === "eidos:filter.contrast_stretch");
  expect(stretch, JSON.stringify(kept.document.graph.nodes.map((n) => [n.id, n.label]))).toEqual({
    id: "eidos:filter.contrast_stretch",
    label: "Contrast Stretch",
    consts: { low: { type: "int", value: 24 }, high: { type: "int", value: 200 } },
  });

  // The applied graph's card counts its nodes as its canvas draws them (the board counts its host bridge too). Until
  // the board's plan of the run arrives the canvas draws the plan as sent, without the host (7 on a slow CI runner,
  // d77fa0e9): the count is read once the run's plan is drawn.
  await expect(ws.locator("[data-graph-node]")).toHaveCount(8, SETTLE);
  const canvas = 8;
  await ws.getByRole("tab", { name: /^Graphs\b/ }).click();
  const graphCard = ws.locator(".pipe-list .pipe-wrap", { hasText: "apriltag-live (edited)" });
  await expect(graphCard.locator("[data-pipe-nodes]")).toHaveText(`${canvas} nodes`, SETTLE);
  expect(((await bridge.call("board.pipeline.list", { id })) as { pipelines: { name: string; nodes: number | null }[] }).pipelines.find((p) => p.name === "apriltag-live (edited)")?.nodes).toBe(canvas + 1);
});

// Apply runs the edited plan as its own pipeline; the page keeps what the user did to it: every node where the user put
// it (the one added and moved too), the node being edited still selected, and its settings as the board stored them
// (`board.pipeline.graph`), not the catalog's defaults.
test("Apply keeps each node where it was put, the node selected, and shows the settings the board stored", async ({ app, bridge }) => {
  const { ws, library, id } = await openNodes(app, bridge, true);
  await search(library, "contrast_stretch");
  await library.locator(".pal-card").click();
  const titled = (title: string) => ws.locator("[data-graph-node]").filter({ has: app.locator(".g-node-head").getByText(title, { exact: true }) });
  const stretch = titled("Contrast Stretch");
  await expect(stretch).toHaveCount(1);
  // Moved by its head, 90 px right and 60 down.
  const head = stretch.locator(".g-node-head");
  const box = (await head.boundingBox())!;
  await app.mouse.move(box.x + 30, box.y + box.height / 2);
  await app.mouse.down();
  await app.mouse.move(box.x + 120, box.y + box.height / 2 + 60, { steps: 12 });
  await app.mouse.up();
  await head.click();
  await expect(stretch).toHaveClass(/selected/);
  await setSetting(ws, "low", "32");
  await setSetting(ws, "high", "223");
  // Each node by its title, where it stands.
  const layout = async () =>
    (
      await ws.locator("[data-graph-node]").evaluateAll((nodes) =>
        nodes.map((n) => `${n.querySelector(".g-node-head b")?.textContent?.trim()}@${(n as HTMLElement).style.left},${(n as HTMLElement).style.top}`),
      )
    ).sort();
  const before = await layout();
  expect(before).toHaveLength(8);

  await ws.locator("[data-plan-apply]").click();
  await expect
    .poll(async () => ((await bridge.call("board.pipeline.list", { id })) as { active: { graph: string } | null }).active?.graph, SETTLE)
    .toBe("apriltag-live (edited)");
  await expect(ws.locator("[data-plan-edited]")).toHaveCount(0, SETTLE);
  await expect.poll(layout, SETTLE).toEqual(before);
  await expect(ws.locator(".g-node.selected .g-node-head")).toContainText("Contrast Stretch");
  // The inspector's values are the board's, read back.
  const kept = (await bridge.call("board.pipeline.graph", { id, name: "apriltag-live (edited)" })) as {
    document: { graph: { nodes: { id: string; consts?: Record<string, { value: number }> }[] } };
  };
  const stored = kept.document.graph.nodes.find((n) => n.id === "eidos:filter.contrast_stretch")!.consts!;
  expect([stored.low!.value, stored.high!.value]).toEqual([32, 223]);
  // A setting the running pipeline cannot take live is shown, not offered: its value as text.
  const shown = (key: string) => settingShown(ws, key);
  await expect.poll(() => shown("low"), SETTLE).toBe(String(stored.low!.value));
  await expect.poll(() => shown("high"), SETTLE).toBe(String(stored.high!.value));
  // Once the board's report of the run is drawn (its settings the run cannot take live are shown as text), all
  // still holds.
  await expect(ws.locator('[data-param="low"] .param-ro')).toHaveCount(1, SETTLE);
  // Shown, not offered, and the inspector says how to change it.
  await expect(ws.locator("[data-readonly-hint]")).toHaveText("Edit the graph and Apply to change.");
  expect(await layout()).toEqual(before);
  await expect(ws.locator(".g-node.selected .g-node-head b")).toHaveText("Contrast Stretch");
  expect([await shown("low"), await shown("high")]).toEqual(["32", "223"]);
});
