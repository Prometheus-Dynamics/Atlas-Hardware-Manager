import { expect, test } from "@playwright/test";
import {
  ProgressiveMeshAccumulator,
  VoxelMapAccumulator,
  exportMeshObj,
  srgbToLinear,
} from "../src/lib/vision/meshRecon";

function encodeInvDepthByte(distM: number, minM: number, maxM: number): number {
  const far = 1 / maxM;
  const near = 1 / minM;
  const inv = 1 / distM;
  const norm = Math.max(0, Math.min(1, (inv - far) / (near - far)));
  return Math.max(1, Math.min(255, Math.round(1 + norm * 254)));
}

test("VoxelMapAccumulator deduplicates points into 4cm voxels and averages smoothly", () => {
  const acc = new VoxelMapAccumulator(1000, 0.04);
  const pos = new Float32Array([
    0.0, 0.0, -1.5,
    0.005, 0.004, -1.502, // same 4cm voxel as point 0
    0.20, 0.0, -1.5,      // distinct voxel
  ]);
  const col = new Float32Array(9).fill(0.8);
  const dist = new Float32Array([1.5, 1.502, 1.51]);

  const total = acc.ingest(pos, col, dist, 3, 0.2, 6.0);
  expect(total).toBe(2);
  expect(acc.count).toBe(2);
  acc.clear();
  expect(acc.count).toBe(0);
});

test("ProgressiveMeshAccumulator triangulates smooth depth patches and skips >0.12m discontinuities", () => {
  const gw = 6;
  const gh = 4;
  const bytes = new Uint8Array(gw * gh);
  const nearB = encodeInvDepthByte(1.5, 0.2, 6.0);
  const farB = encodeInvDepthByte(3.2, 0.2, 6.0);
  // Left half at 1.5 m, right half at 3.2 m (1.7 m jump across column 2->3 must NOT bridge!)
  for (let y = 0; y < gh; y++) {
    for (let x = 0; x < gw; x++) {
      bytes[y * gw + x] = x < 3 ? nearB : farB;
    }
  }

  const mesh = new ProgressiveMeshAccumulator(4000);
  const tris = mesh.ingestDepthGrid(
    {
      gridBytes: bytes,
      gridW: gw,
      gridH: gh,
      width: 600,
      height: 400,
      fx: 420,
      fy: 420,
      cx: 300,
      cy: 200,
      minM: 0.2,
      maxM: 6.0,
      nearClipM: 0.2,
      farClipM: 6.0,
      coordFrame: "optical",
      colormap: "turbo",
      maxJumpM: 0.12,
      stride: 1,
    },
    true,
  );
  // Left half has 2x3 = 6 quads (12 tris), right half has 2x3 = 6 quads (12 tris), seam column skipped = 24 tris!
  expect(tris).toBe(24);
  const obj = exportMeshObj(mesh.pos, tris);
  expect(obj).toContain("# Triangles: 24");
  expect(obj).toContain("f 1 2 3");
});

test("srgbToLinear converts sRGB channels accurately", () => {
  expect(srgbToLinear(0)).toBe(0);
  expect(srgbToLinear(1)).toBeCloseTo(1, 5);
  expect(srgbToLinear(0.5)).toBeCloseTo(0.214, 3);
});
