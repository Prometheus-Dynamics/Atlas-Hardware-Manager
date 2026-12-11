// The node list as a board gives it, on the simulated board serving HeliOS's fixture (atlas-sim-node
// `board-pipeline.json`, 244 nodes, 24 of them copies the planner inserts): every card is titled as the canvas titles
// its node, from one source (Atlas's words for the id, else the label the board's runs give it, else the id read as
// words, never the raw id, its acronyms in capitals); each kind is in one group for what it does (the board's catalog
// gives none: Atlas's words by the id's part), never a catch-all and never two groups of one meaning; a description's
// code marks are shown as code; a kind's optional inputs with a value of their own are its settings, a number the
// board gives no range for typed in a number box, sent as typed constants; and a graph's card counts its nodes as its
// canvas draws them.
import type { Locator, Page } from "@playwright/test";
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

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
  await expect(ws.locator("[data-node-count]")).toHaveText("220", SETTLE);
  return { ws, library, id };
}

const search = async (library: Locator, text: string) => library.getByPlaceholder(/Search nodes/).fill(text);

test("a card is titled as the canvas titles its node, never by the raw id", async ({ app, bridge }) => {
  const { ws, library } = await openNodes(app, bridge, true);
  // Every id has a dot, so this lists every card, every group open.
  await search(library, ".");
  const titles = await library.locator(".pal-card .pal-card-top b").allTextContents();
  expect(titles).toHaveLength(220);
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

  // A kind Atlas has no words for: its id as words, the same on its card and on the node it adds.
  await search(library, "eidos:mask.triangle_threshold");
  await expect(card.locator(".pal-card-top b")).toHaveText("Triangle Threshold");
  await card.click();
  await expect(head("Triangle Threshold")).toHaveCount(1);

  // Acronyms in capitals, joining words in lower case.
  for (const [id, title] of [
    ["eidos:color.hls_to_rgb", "HLS to RGB"],
    ["eidos:features.orb", "ORB"],
    ["eidos:features.fast", "FAST"],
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
    "Outputs & Publish",
    "Features & Motion",
    "Drawing & Overlays",
  ]);
  const counts = (await library.locator(".cat-cnt").allTextContents()).map(Number);
  expect(counts.reduce((a, b) => a + b, 0)).toBe(220);

  // The keyframe depth node is where Atlas's words put it.
  await search(library, "eidos:dense.map");
  const sec = library.locator(".cat-sec").filter({ has: app.locator(".pal-card") });
  await expect(sec).toHaveCount(1);
  await expect(sec.locator(".cat-title")).toHaveText("Pose & Geometry");
  await expect(sec.locator(".pal-card-top b")).toHaveText("Dense Depth Map");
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

  // The board gives Low and High no range: number boxes, any value typed, no slider over a made-up range.
  const low = ws.locator('[data-param="low"]');
  const high = ws.locator('[data-param="high"]');
  await expect(low).toHaveAttribute("data-param-number", "");
  await expect(high).toHaveAttribute("data-param-number", "");
  await expect(ws.locator('[data-param="low"] .sc-val, [data-param="high"] .sc-val')).toHaveCount(0);
  await expect(low.locator("input")).toHaveValue("16");
  await expect(high.locator("input")).toHaveValue("235");
  await low.locator("input").fill("24");
  await low.locator("input").press("Enter");
  await expect(low.locator("input")).toHaveValue("24");
  await high.locator("input").fill("200");
  await high.locator("input").press("Enter");
  await expect(high.locator("input")).toHaveValue("200");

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

  // The applied graph's card counts its nodes as its canvas draws them (the board counts its host bridge too).
  const canvas = await ws.locator("[data-graph-node]").count();
  expect(canvas).toBe(8);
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
  for (const [key, value] of [["low", "32"], ["high", "223"]] as const) {
    const input = ws.locator(`[data-param="${key}"] input`);
    await input.fill(value);
    await input.press("Enter");
    await expect(input).toHaveValue(value);
  }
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
  const shown = async (key: string) => {
    const row = ws.locator(`[data-param="${key}"]`);
    return (await row.locator(".param-ro").count()) > 0 ? (await row.locator(".param-ro").textContent())?.trim() : await row.locator("input").inputValue();
  };
  await expect.poll(() => shown("low"), SETTLE).toBe(String(stored.low!.value));
  await expect.poll(() => shown("high"), SETTLE).toBe(String(stored.high!.value));
  // Once the board's report of the run is drawn (its settings the run cannot take live are shown as text), all
  // still holds.
  await expect(ws.locator('[data-param="low"] .param-ro')).toHaveCount(1, SETTLE);
  expect(await layout()).toEqual(before);
  await expect(ws.locator(".g-node.selected .g-node-head b")).toHaveText("Contrast Stretch");
  expect([await shown("low"), await shown("high")]).toEqual(["32", "223"]);
});
