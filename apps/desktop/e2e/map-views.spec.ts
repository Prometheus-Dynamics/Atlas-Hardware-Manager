// A mapping run's own views: the points it follows on the camera's picture, with their trails (`featureTracks.ts`),
// and the board's mesh as it grows, kept in pieces (`boardMesh.ts`).
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";
import { BoardMesh, meshSummaryOf } from "../src/lib/vision/boardMesh";
import { FeatureTracks, featuresOf } from "../src/lib/vision/featureTracks";

const piece = (submap: number, part: number, parts: number, revision = 1) => ({
  submap,
  revision,
  part,
  parts,
  vertices: [0, 0, 0, 1, 0, 0, 0, 1, 0],
  indices: [0, 1, 2],
});
const at = (submap: number, x: number) => ({ submap, revision: 1, translation: [x, 0, 0], quat: [1, 0, 0, 0] });

test("the board's mesh: pieces by submap and part, a newer one in the older's place, fewer parts, a new epoch", () => {
  const mesh = new BoardMesh();
  expect(meshSummaryOf({ epoch: "e1", seq: 2, pieces: 3 })).toEqual({ epoch: "e1", seq: 2 });
  expect(meshSummaryOf({ seq: 2 })).toBeNull();
  expect(mesh.wants({ epoch: "e1", seq: 2 })).toBe(0);

  // Two pages: the first says there is more.
  expect(mesh.take({ epoch: "e1", seq: 2, next: 1, more: true, pieces: [piece(0, 0, 2), piece(0, 1, 2)], submaps: [at(0, 0)] }, 0)).toBe("more");
  expect(mesh.take({ epoch: "e1", seq: 2, next: 2, more: false, pieces: [piece(1, 0, 1)], submaps: [at(0, 0), at(1, 5)] }, 1)).toBe("done");
  expect(mesh.pieces.size).toBe(3);
  expect(mesh.wants({ epoch: "e1", seq: 2 })).toBeNull();
  expect(mesh.wants({ epoch: "e1", seq: 3 })).toBe(2);

  // Each piece is placed by its submap's pose.
  const { vertices, indices } = mesh.merged();
  expect(indices).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8]);
  expect(vertices.slice(18, 21)).toEqual([5, 0, 0]);

  // Submap 0 is now one part: its part 1 goes. Turned half a turn about z, its vertex (1, 0, 0) lands at (-1, 0, 0).
  mesh.take({ epoch: "e1", seq: 3, next: 3, more: false, pieces: [piece(0, 0, 1, 2)], submaps: [{ ...at(0, 0), quat: [0, 0, 0, 1] }] }, 2);
  expect([...mesh.pieces.keys()].sort()).toEqual(["0:0", "1:0"]);
  expect(mesh.merged().vertices.slice(3, 6).map((v) => Math.round(v * 1e6) / 1e6)).toEqual([-1, 0, 0]);

  // A new epoch is a new mesh: asked from where the old one was, it is asked again from the start.
  expect(mesh.wants({ epoch: "e2", seq: 1 })).toBe(0);
  expect(mesh.take({ epoch: "e2", seq: 1, next: 1, more: false, pieces: [piece(4, 0, 1)], submaps: [at(4, 0)] }, 3)).toBe("again");
  expect(mesh.pieces.size).toBe(0);
  expect(mesh.take({ epoch: "e2", seq: 1, next: 1, more: false, pieces: [piece(4, 0, 1)], submaps: [at(4, 0)] }, 0)).toBe("done");
  expect([...mesh.pieces.keys()]).toEqual(["4:0"]);

  // A piece whose submap has no pose yet is not drawn anywhere.
  mesh.take({ epoch: "e2", seq: 2, next: 2, more: false, pieces: [piece(9, 0, 1)], submaps: [] }, 1);
  expect(mesh.merged().indices.length).toBe(3);
});

test("followed points keep a short trail of their own places, and one no longer followed goes", () => {
  expect(featuresOf([[1, 10, 20], ["x"], [2, 5, 5]])).toEqual([
    [1, 10, 20],
    [2, 5, 5],
  ]);
  expect(featuresOf(undefined)).toBeNull();
  const tracks = new FeatureTracks(3);
  tracks.take([[1, 0, 0], [2, 50, 50]]);
  tracks.take([[1, 1, 0]]);
  const now = tracks.take([[1, 2, 0], [1 + 2, 9, 9]]);
  expect(now.find((t) => t.id === 1)!.trail).toEqual([
    [0, 0],
    [1, 0],
    [2, 0],
  ]);
  expect(now.find((t) => t.id === 2)).toBeUndefined();
  expect(tracks.take([[1, 3, 0]])[0]!.trail).toEqual([
    [1, 0],
    [2, 0],
    [3, 0],
  ]);
});

test("a mapping run's followed points move over its camera's picture, each with its trail", async ({ app, bridge }) => {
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
  await depth.locator('[data-depth-preset="mapping-3d-live"]').click();

  await app.locator('[data-ws="pipelines"]').click();
  const ws = app.locator('[data-workspace="pipelines"]');
  const row = ws.locator(".pipe-list .pipe-wrap", { hasText: "mapping-3d-live" }).first();
  await row.locator(".pipe-item").click();
  const overlay = ws.locator("[data-feature-overlay]").first();
  await expect.poll(async () => Number((await overlay.getAttribute("data-feature-overlay")) ?? 0), SETTLE).toBeGreaterThan(10);
  // Trails grow as the same points are followed, and the points move.
  const trails = async () => overlay.locator("[data-trail]").evaluateAll((all) => all.map((g) => Number(g.getAttribute("data-trail"))));
  await expect.poll(async () => Math.max(...(await trails())), SETTLE).toBeGreaterThan(2);
  const place = async () => overlay.locator("[data-feature] circle").first().evaluate((c) => `${c.getAttribute("cx")},${c.getAttribute("cy")}`);
  const before = await place();
  await expect.poll(place, SETTLE).not.toBe(before);
  expect(errors).toEqual([]);
});

test("a mapping run's mesh grows in 3D Depth as the board sends its pieces", async ({ app, bridge }) => {
  const errors: string[] = [];
  app.on("pageerror", (e) => errors.push(e.message));
  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("board.pipeline.mesh");
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  await app.locator('[data-results-mode="depth"]').click();
  const depth = app.locator('[data-workspace="depth3d"]');
  // The view first, the run last: the simulated mesh is whole about 17 s into its run (six wall pieces, three
  // revisions each, an update a second), and on a slow runner the clicks between took longer than that (CI
  // 2026-12-11: the first read already had all 6 pieces, so nothing could grow).
  await depth.locator('[data-depth-view="cloud"]').click();
  await depth.locator("[data-depth-mesh-mode] button", { hasText: "Solid" }).click();
  await depth.locator('[data-depth-preset="mapping-3d-live"]').click();
  const pieces = async () => Number((await depth.getAttribute("data-board-mesh-pieces")) ?? 0);
  await expect.poll(pieces, { ...SETTLE, intervals: [100] }).toBeGreaterThan(0);
  const first = await pieces();
  const firstTris = Number((await depth.getAttribute("data-mesh-tris")) ?? 0);
  expect(firstTris).toBeGreaterThan(0);
  // The simulated board adds a wall piece a second or so, and refines each.
  await expect.poll(pieces, SETTLE).toBeGreaterThan(first);
  await expect.poll(async () => Number((await depth.getAttribute("data-mesh-tris")) ?? 0), SETTLE).toBeGreaterThan(firstTris);
  expect(errors).toEqual([]);
});
