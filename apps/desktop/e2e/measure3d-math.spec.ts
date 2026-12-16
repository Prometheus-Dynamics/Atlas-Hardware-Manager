import { expect, test } from "@playwright/test";
import * as THREE from "three";
import {
  StructuralSnapIndex,
  computeMeasurement,
  snapGlyph,
} from "../src/lib/3d/measure3d";

function projectScreen(
  pt: THREE.Vector3,
  camera: THREE.PerspectiveCamera,
  w: number,
  h: number,
): [number, number] {
  const p = pt.clone().project(camera);
  return [(p.x * 0.5 + 0.5) * w, (-p.y * 0.5 + 0.5) * h];
}

test("StructuralSnapIndex extracts 20 deg CAD edges, filters <3cm slivers, and snaps Corner > Midpoint > Edge", () => {
  const W = 1000;
  const H = 800;
  const cam = new THREE.PerspectiveCamera(48, W / H, 0.1, 40);
  cam.position.set(2.5, 2.2, 4.0);
  cam.lookAt(0, 0.5, 0);
  cam.updateMatrixWorld(true);
  cam.updateProjectionMatrix();

  // 1 m cube centered at (0, 0.5, 0) plus a tiny 1.5 cm micro-sliver box that must be ignored
  const root = new THREE.Group();
  const box = new THREE.Mesh(new THREE.BoxGeometry(1.0, 1.0, 1.0));
  box.position.set(0, 0.5, 0);
  const sliver = new THREE.Mesh(new THREE.BoxGeometry(0.015, 0.015, 0.015));
  sliver.position.set(3, 0.5, 0);
  root.add(box, sliver);
  root.updateMatrixWorld(true);

  const index = new StructuralSnapIndex({ cellSize: 0.25, minEdgeLen: 0.03 });
  index.indexObject(THREE as never, root);

  expect(index.cornerCount).toBe(8);
  expect(index.edgeCount).toBe(12);

  // 1. Corner snap near top-front-right corner (0.5, 1.0, 0.5)
  const cornerPt = new THREE.Vector3(0.5, 1.0, 0.5);
  const [csx, csy] = projectScreen(cornerPt, cam, W, H);
  const cornerSnap = index.query(THREE as never, cornerPt, cam, W, H, csx + 4, csy - 3);
  expect(cornerSnap).not.toBeNull();
  expect(cornerSnap!.kind).toBe("corner");
  expect(snapGlyph(cornerSnap!.kind)).toBe("◆");
  expect(cornerSnap!.x).toBeCloseTo(0.5, 3);
  expect(cornerSnap!.y).toBeCloseTo(1.0, 3);
  expect(cornerSnap!.z).toBeCloseTo(0.5, 3);

  // 2. Midpoint snap near midpoint of top-front edge (0.0, 1.0, 0.5)
  const midPt = new THREE.Vector3(0.0, 1.0, 0.5);
  const [msx, msy] = projectScreen(midPt, cam, W, H);
  const midSnap = index.query(THREE as never, midPt, cam, W, H, msx + 3, msy + 2);
  expect(midSnap).not.toBeNull();
  expect(midSnap!.kind).toBe("midpoint");
  expect(snapGlyph(midSnap!.kind)).toBe("▲");
  expect(midSnap!.x).toBeCloseTo(0.0, 3);
  expect(midSnap!.y).toBeCloseTo(1.0, 3);
  expect(midSnap!.z).toBeCloseTo(0.5, 3);
  expect(midSnap!.edgeSegment).toBeDefined();

  // 3. Edge snap along top-front edge at x = 0.25 (away from corner & midpoint)
  const edgePt = new THREE.Vector3(0.25, 1.0, 0.5);
  const [esx, esy] = projectScreen(edgePt, cam, W, H);
  const edgeSnap = index.query(THREE as never, edgePt, cam, W, H, esx, esy + 3);
  expect(edgeSnap).not.toBeNull();
  expect(edgeSnap!.kind).toBe("edge");
  expect(snapGlyph(edgeSnap!.kind)).toBe("━");
  expect(edgeSnap!.y).toBeCloseTo(1.0, 2);
  expect(edgeSnap!.z).toBeCloseTo(0.5, 2);
  expect(edgeSnap!.x).toBeGreaterThan(0.15);
  expect(edgeSnap!.x).toBeLessThan(0.35);
  expect(edgeSnap!.edgeSegment).toBeDefined();

  // 4. Far away cursor (> 16 px) returns null cleanly
  const miss = index.query(THREE as never, edgePt, cam, W, H, esx + 120, esy + 120);
  expect(miss).toBeNull();
});

test("computeMeasurement calculates exact 3D, 2D and WPILib/optical deltas", () => {
  const a = { x: 1, y: 0.5, z: 2, label: "Corner", kind: "corner" as const };
  const b = { x: 4, y: 1.5, z: -2, label: "Midpoint", kind: "midpoint" as const };
  const fieldM = computeMeasurement(1, a, b, "field");
  expect(fieldM.dist2d).toBeCloseTo(5.0, 5);
  expect(fieldM.dist3d).toBeCloseTo(Math.hypot(3, 1, -4), 5);
  expect(fieldM.dx).toBeCloseTo(3.0, 5);
  expect(fieldM.dy).toBeCloseTo(4.0, 5);
  expect(fieldM.dz).toBeCloseTo(1.0, 5);
});

// The index's edges are EdgesGeometry's own, walked in slices so a field-sized model never holds a frame: the same
// edges whole or a few triangles at a time, for indexed and non-indexed models, under a moved root.
test("StructuralSnapIndex's sliced edge walk takes exactly EdgesGeometry's edges, whole or stepped", () => {
  const root = new THREE.Group();
  const knot = new THREE.Mesh(new THREE.TorusKnotGeometry(0.6, 0.15, 64, 8), new THREE.MeshBasicMaterial());
  knot.position.set(0.4, 0.2, -0.3);
  const box = new THREE.Mesh(new THREE.BoxGeometry(0.5, 0.2, 0.3).toNonIndexed(), new THREE.MeshBasicMaterial());
  box.rotation.y = 0.6;
  box.position.set(-1, 0.1, 0.2);
  const cyl = new THREE.Mesh(new THREE.CylinderGeometry(0.2, 0.3, 0.4, 24, 1, true), new THREE.MeshBasicMaterial());
  cyl.position.set(0, 0.5, 1);
  root.add(knot, box, cyl);
  root.position.set(2, 0, -1);
  root.rotation.y = 0.3;
  root.updateMatrixWorld(true);

  const sortedEdges = (index: StructuralSnapIndex) => {
    const out: string[] = [];
    for (let i = 0; i < index.edges.length; i += 6) {
      const a = index.edges.slice(i, i + 3).map((v) => v.toFixed(4)).join(",");
      const b = index.edges.slice(i + 3, i + 6).map((v) => v.toFixed(4)).join(",");
      out.push(a < b ? `${a}|${b}` : `${b}|${a}`);
    }
    return out.sort();
  };

  // EdgesGeometry, per mesh, into its own index.
  const reference = new StructuralSnapIndex({ minEdgeLen: 0 });
  root.traverse((obj) => {
    const mesh = obj as THREE.Mesh;
    if (!mesh.isMesh) return;
    const eg = new THREE.EdgesGeometry(mesh.geometry, 20);
    const p = eg.attributes.position!;
    const a = new THREE.Vector3();
    const b = new THREE.Vector3();
    for (let i = 0; i + 1 < p.count; i += 2) {
      a.fromBufferAttribute(p, i).applyMatrix4(mesh.matrixWorld);
      b.fromBufferAttribute(p, i + 1).applyMatrix4(mesh.matrixWorld);
      reference.addEdge(a.x, a.y, a.z, b.x, b.y, b.z);
    }
  });

  const whole = new StructuralSnapIndex({ minEdgeLen: 0 });
  whole.indexObject(THREE as never, root, { creaseAngleDeg: 20 });

  const stepped = new StructuralSnapIndex({ minEdgeLen: 0 });
  const build = stepped.beginBuild(THREE as never, root, { creaseAngleDeg: 20 });
  let steps = 0;
  while (build.step(0)) steps++;

  expect(reference.edgeCount).toBeGreaterThan(50);
  expect(sortedEdges(whole)).toEqual(sortedEdges(reference));
  expect(sortedEdges(stepped)).toEqual(sortedEdges(reference));
  expect(steps, "a zero budget walks the model in many slices").toBeGreaterThan(3);
});
