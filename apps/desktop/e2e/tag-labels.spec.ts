import { expect, test } from "@playwright/test";
import { placeTagLabels, type LabelSpot } from "../src/lib/vision/tagOverlay";

// Tag labels on a camera picture hold still while the tags' corners jitter (coordinator 2026-12-11: in the Telemetry
// Grid two labels traded rows every frame for 1.6 s, as a live camera's corners move by fractions of a pixel).

const VW = 640;
const VH = 400;
const K = 1;
type Tag = { id: number; box: { x: number; y: number; w: number; h: number }; text: string };
const side = (bx: number): Tag[] => [
  { id: 3, box: { x: 200, y: 180, w: 60, h: 60 }, text: "#3 · 1.42m" },
  { id: 7, box: { x: bx, y: 182, w: 60, h: 60 }, text: "#7 · 1.48m" },
];
// The same jitter on every run: ±0.5 px on each tag's box, every frame.
function jitter(tags: Tag[], frame: number): Tag[] {
  const step = (n: number) => (((Math.sin(frame * 12.9898 + n * 78.233) * 43758.5453) % 1) + 1) % 1 - 0.5;
  return tags.map((t) => ({ ...t, box: { ...t.box, x: t.box.x + step(t.id), y: t.box.y + step(t.id + 100) } }));
}
const rows = (m: Map<number, LabelSpot>) => [...m].map(([id, s]) => `${id}:${s.dy}`).join(" ");

test("labels of two tags side by side keep their rows over 100 frames of ±0.5 px jitter", () => {
  const tags = side(200.2);
  let last = placeTagLabels(jitter(tags, 0), VW, VH, K);
  const first = last;
  expect(new Set([...first.values()].map((s) => s.dy)).size, "one label gave way to the other").toBe(2);
  let freshSwaps = 0;
  let freshLast = rows(first);
  for (let f = 1; f <= 100; f += 1) {
    const now = jitter(tags, f);
    last = placeTagLabels(now, VW, VH, K, last);
    expect(rows(last), `frame ${f}`).toBe(rows(first));
    for (const [id, s] of last) {
      expect(Math.abs(s.y - first.get(id)!.y), `label ${id} at frame ${f}`).toBeLessThanOrEqual(1);
      expect(Math.abs(s.x - first.get(id)!.x), `label ${id} at frame ${f}`).toBeLessThanOrEqual(1);
    }
    // The fault this holds off: laid out afresh each frame, the two labels trade rows.
    const fresh = rows(placeTagLabels(now, VW, VH, K));
    if (fresh !== freshLast) freshSwaps += 1;
    freshLast = fresh;
  }
  expect(freshSwaps, "the jitter makes a fresh layout trade rows").toBeGreaterThan(10);
});

test("a tag that really moves away takes its own spot again; one that moves into a label is placed clear of it", () => {
  let last = placeTagLabels(side(200.2), VW, VH, K);
  const stacked = [...last].find(([, s]) => s.dy !== 0)![0];
  // The stacked tag's box goes 300 px right: its label is back above its own box at once.
  const away = side(200.2).map((t) => (t.id === stacked ? { ...t, box: { ...t.box, x: t.box.x + 300 } } : t));
  last = placeTagLabels(away, VW, VH, K, last);
  expect([...last.values()].map((s) => s.dy)).toEqual([0, 0]);
  // Then it comes back onto the other: the labels stand clear again.
  last = placeTagLabels(side(200.2), VW, VH, K, last);
  const [a, b] = [...last.values()] as [LabelSpot, LabelSpot];
  expect(a.y + a.h <= b.y || b.y + b.h <= a.y, `${rows(last)}`).toBe(true);
});

test("a new tag or a new scale lays the labels out afresh", () => {
  const before = placeTagLabels(side(200.2), VW, VH, K);
  const added = [...side(200.2), { id: 9, box: { x: 400, y: 100, w: 50, h: 50 }, text: "#9" }];
  expect(placeTagLabels(added, VW, VH, K, before)).toEqual(placeTagLabels(added, VW, VH, K));
  expect(placeTagLabels(side(200.2), VW * 2, VH * 2, 2, before)).toEqual(placeTagLabels(side(200.2), VW * 2, VH * 2, 2));
});
