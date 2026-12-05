#!/usr/bin/env node
// Packs a .glb the web UI ships into its small form, and proves the shape did not change.
//
//   node scripts/slim-glb.mjs <in.glb> <out.glb> [--bound <metres>] [--no-simplify]
//
// The input is the plain model scripts/slim-glb.py writes: one buffer, triangle primitives with float32 POSITION and
// integer indices, no normals, nodes with no transform and no children, each mesh used by one node. Each mesh is:
//
// 1. simplified with meshoptimizer's simplifier within a distance far below anything visible (--bound, default
//    0.01 mm; the model is in metres). The simplifier's own error is an estimate, so its target is searched per
//    mesh: the largest whose result measures within the bound (below). A mesh where none does keeps its triangles.
// 2. quantized (KHR_mesh_quantization): int16 positions, one step for all three axes (a whole number of microns,
//    the centre on that grid; 1 um for every part of the case). The node carries the way back (translation = the
//    centre, scale = the step), so the world positions are the same and the UI's normals, computed from the
//    positions (studioScene.ts, toCreasedNormals), see the same angles: the scale is uniform.
// 3. compressed (EXT_meshopt_compression, the vertex and index codecs at version 0), with the fallback buffer the
//    extension asks for, which has no bytes in the file.
//
// The materials, the names, the scene and the node tree are kept as they are. The proof is the tool's own: it decodes
// the file it is about to write, takes every mesh back to metres, and measures the two-sided distance between the old
// and the new surface (points sampled on every triangle, at most 0.5 mm apart, plus every vertex and edge midpoint,
// each measured to the nearest triangle of the other surface). Every mesh must be within --bound both ways and keep
// its bounding box to within one quantization step, or nothing is written. The table it prints is the evidence.
//
// meshoptimizer is the one the UI already locks (apps/desktop/bun.lock, through @types/three): no new package.

import { readFileSync, writeFileSync } from "node:fs";
import { gzipSync } from "node:zlib";

const mo = await import(new URL("../apps/desktop/node_modules/meshoptimizer/index.js", import.meta.url));
const { MeshoptSimplifier: simplifier, MeshoptEncoder: encoder, MeshoptDecoder: decoder } = mo;
await Promise.all([simplifier.ready, encoder.ready, decoder.ready]);

const FLOAT = 5126, SHORT = 5122, U8 = 5121, U16 = 5123, U32 = 5125, TRIANGLES = 4;
const ARRAY_BUFFER = 34962, ELEMENT_ARRAY_BUFFER = 34963;
const QUANT = "KHR_mesh_quantization", MESHOPT = "EXT_meshopt_compression";
// The int16 range the positions use: symmetric, so the centre is 0.
const QMAX = 32767;
// The quantization steps tried, in microns.
const STEPS = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000];
// The sample spacing on a triangle for the distance proof (metres), and the cell of the search grid.
const SPACING = 0.0005, CELL = 0.001;

class Refused extends Error {}

function readGlb(path) {
  const data = readFileSync(path);
  if (data.toString("latin1", 0, 4) !== "glTF") throw new Refused(`${path}: not a .glb`);
  const jsonLen = data.readUInt32LE(12);
  if (data.toString("latin1", 16, 20) !== "JSON") throw new Refused(`${path}: the first chunk is not JSON`);
  const doc = JSON.parse(data.toString("utf8", 20, 20 + jsonLen));
  const rest = 20 + jsonLen;
  const binLen = data.readUInt32LE(rest);
  if (data.toString("latin1", rest + 4, rest + 8) !== "BIN\0") throw new Refused(`${path}: no binary chunk`);
  return { doc, bin: data.subarray(rest + 8, rest + 8 + binLen), bytes: data };
}

function writeGlb(doc, bin) {
  let json = Buffer.from(JSON.stringify(doc), "utf8");
  json = Buffer.concat([json, Buffer.alloc((4 - (json.length % 4)) % 4, 0x20)]);
  const body = Buffer.concat([bin, Buffer.alloc((4 - (bin.length % 4)) % 4)]);
  const head = Buffer.alloc(12);
  head.write("glTF", 0, "latin1");
  head.writeUInt32LE(2, 4);
  head.writeUInt32LE(12 + 8 + json.length + 8 + body.length, 8);
  const chunk = (len, kind) => {
    const b = Buffer.alloc(8);
    b.writeUInt32LE(len, 0);
    b.write(kind, 4, "latin1");
    return b;
  };
  return Buffer.concat([head, chunk(json.length, "JSON"), json, chunk(body.length, "BIN\0"), body]);
}

function plainAccessor(doc, bin, index, wantFloat) {
  const acc = doc.accessors[index];
  const view = doc.bufferViews[acc.bufferView];
  if (view.extensions || (view.byteStride && view.byteStride !== (wantFloat ? 12 : undefined)))
    throw new Refused(`accessor ${index}: not a plain tightly packed view`);
  const at = (view.byteOffset || 0) + (acc.byteOffset || 0);
  const raw = bin.subarray(at, at + view.byteLength - (acc.byteOffset || 0));
  const copy = Uint8Array.from(raw);
  if (wantFloat) {
    if (acc.componentType !== FLOAT || acc.type !== "VEC3") throw new Refused(`accessor ${index}: POSITION is not float32 VEC3`);
    return new Float32Array(copy.buffer, 0, acc.count * 3);
  }
  const Kind = { [U8]: Uint8Array, [U16]: Uint16Array, [U32]: Uint32Array }[acc.componentType];
  if (!Kind || acc.type !== "SCALAR") throw new Refused(`accessor ${index}: indices are not unsigned integers`);
  return Uint32Array.from(new Kind(copy.buffer, 0, acc.count));
}

// The triangles of a primitive in metres: [x0,y0,z0, x1,..] per corner, three corners per triangle.
function triangles(positions, indices, transform = (v) => v) {
  const out = new Float64Array(indices.length * 3);
  for (let i = 0; i < indices.length; i++) {
    const v = transform([positions[indices[i] * 3], positions[indices[i] * 3 + 1], positions[indices[i] * 3 + 2]]);
    out.set(v, i * 3);
  }
  return out;
}

function bounds(tris) {
  const min = [Infinity, Infinity, Infinity], max = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < tris.length; i += 3)
    for (let k = 0; k < 3; k++) {
      min[k] = Math.min(min[k], tris[i + k]);
      max[k] = Math.max(max[k], tris[i + k]);
    }
  return { min, max };
}

// Ericson, Real-Time Collision Detection 5.1.5: the squared distance from p to triangle abc.
function distSq(px, py, pz, t, o) {
  const ax = t[o], ay = t[o + 1], az = t[o + 2];
  const abx = t[o + 3] - ax, aby = t[o + 4] - ay, abz = t[o + 5] - az;
  const acx = t[o + 6] - ax, acy = t[o + 7] - ay, acz = t[o + 8] - az;
  const apx = px - ax, apy = py - ay, apz = pz - az;
  const d1 = abx * apx + aby * apy + abz * apz, d2 = acx * apx + acy * apy + acz * apz;
  const sq = (x, y, z) => x * x + y * y + z * z;
  if (d1 <= 0 && d2 <= 0) return sq(apx, apy, apz);
  const bpx = px - t[o + 3], bpy = py - t[o + 4], bpz = pz - t[o + 5];
  const d3 = abx * bpx + aby * bpy + abz * bpz, d4 = acx * bpx + acy * bpy + acz * bpz;
  if (d3 >= 0 && d4 <= d3) return sq(bpx, bpy, bpz);
  const vc = d1 * d4 - d3 * d2;
  if (vc <= 0 && d1 >= 0 && d3 <= 0) {
    const v = d1 / (d1 - d3);
    return sq(apx - v * abx, apy - v * aby, apz - v * abz);
  }
  const cpx = px - t[o + 6], cpy = py - t[o + 7], cpz = pz - t[o + 8];
  const d5 = abx * cpx + aby * cpy + abz * cpz, d6 = acx * cpx + acy * cpy + acz * cpz;
  if (d6 >= 0 && d5 <= d6) return sq(cpx, cpy, cpz);
  const vb = d5 * d2 - d1 * d6;
  if (vb <= 0 && d2 >= 0 && d6 <= 0) {
    const w = d2 / (d2 - d6);
    return sq(apx - w * acx, apy - w * acy, apz - w * acz);
  }
  const va = d3 * d6 - d5 * d4;
  if (va <= 0 && d4 - d3 >= 0 && d5 - d6 >= 0) {
    const w = (d4 - d3) / (d4 - d3 + (d5 - d6));
    return sq(bpx + w * (t[o + 3] - t[o + 6]), bpy + w * (t[o + 4] - t[o + 7]), bpz + w * (t[o + 5] - t[o + 8]));
  }
  const denom = 1 / (va + vb + vc), v = vb * denom, w = vc * denom;
  return sq(apx - abx * v - acx * w, apy - aby * v - acy * w, apz - abz * v - acz * w);
}

// A grid over the triangles of `tris`, each registered in every cell its box, grown by `reach`, touches.
function grid(tris, reach) {
  const cells = new Map();
  const key = (x, y, z) => `${x},${y},${z}`;
  for (let o = 0; o < tris.length; o += 9) {
    const lo = [0, 1, 2].map((k) => Math.floor((Math.min(tris[o + k], tris[o + 3 + k], tris[o + 6 + k]) - reach) / CELL));
    const hi = [0, 1, 2].map((k) => Math.floor((Math.max(tris[o + k], tris[o + 3 + k], tris[o + 6 + k]) + reach) / CELL));
    for (let x = lo[0]; x <= hi[0]; x++)
      for (let y = lo[1]; y <= hi[1]; y++)
        for (let z = lo[2]; z <= hi[2]; z++) {
          const k = key(x, y, z);
          if (!cells.has(k)) cells.set(k, []);
          cells.get(k).push(o);
        }
  }
  return (px, py, pz) => cells.get(key(Math.floor(px / CELL), Math.floor(py / CELL), Math.floor(pz / CELL))) || [];
}

// The largest distance from a point of surface `a` to surface `b`: points on every triangle of `a` (its corners, its
// edge midpoints, and a barycentric lattice at most SPACING apart), each measured to the nearest triangle of `b`. A
// point with no triangle of `b` within `reach` in its cell is measured against all of `b`.
function oneSided(a, b, reach) {
  const near = grid(b, reach);
  let worst = 0;
  const measure = (px, py, pz) => {
    let best = Infinity;
    for (const o of near(px, py, pz)) best = Math.min(best, distSq(px, py, pz, b, o));
    if (best > reach * reach) for (let o = 0; o < b.length; o += 9) best = Math.min(best, distSq(px, py, pz, b, o));
    worst = Math.max(worst, best);
  };
  for (let o = 0; o < a.length; o += 9) {
    const edge = (i, j) => Math.hypot(a[o + i] - a[o + j], a[o + i + 1] - a[o + j + 1], a[o + i + 2] - a[o + j + 2]);
    const n = Math.min(64, Math.max(2, Math.ceil(Math.max(edge(0, 3), edge(3, 6), edge(0, 6)) / SPACING)));
    for (let i = 0; i <= n; i++)
      for (let j = 0; j <= n - i; j++) {
        const u = i / n, v = j / n, w = 1 - u - v;
        measure(
          w * a[o] + u * a[o + 3] + v * a[o + 6],
          w * a[o + 1] + u * a[o + 4] + v * a[o + 7],
          w * a[o + 2] + u * a[o + 5] + v * a[o + 8],
        );
      }
  }
  return Math.sqrt(worst);
}

// The mesh `indices` keep, reordered for the vertex cache and fetch, quantized: int16 per axis around `centre` in
// `step`s, 4 components (the 4th is padding: the meshopt codec takes a stride of 4n bytes). `metres()` takes it back.
function pack(positions, indices, centre, step) {
  const simple = Uint32Array.from(indices);
  const [remap, unique] = encoder.reorderMesh(simple, true, false);
  const quant = new Int16Array(unique * 4);
  for (let i = 0; i < positions.length / 3; i++) {
    const to = remap[i];
    if (to === 0xffffffff) continue;
    for (let k = 0; k < 3; k++) quant[to * 4 + k] = Math.max(-QMAX, Math.min(QMAX, Math.round((positions[i * 3 + k] - centre[k]) / step)));
  }
  const metres = () => {
    const at = new Float64Array(unique * 3);
    for (let i = 0; i < unique; i++) for (let k = 0; k < 3; k++) at[i * 3 + k] = quant[i * 4 + k] * step + centre[k];
    return triangles(at, simple);
  };
  return { simple, unique, quant, metres };
}

function align4(parts) {
  const pad = (4 - (parts.reduce((s, p) => s + p.length, 0) % 4)) % 4;
  if (pad) parts.push(new Uint8Array(pad));
}

function main(argv) {
  const args = argv.slice(2);
  let bound = 0.00001;
  // --no-simplify: quantize and compress only (a control for the proof: what the quantization alone does).
  const noSimplify = args.includes("--no-simplify");
  if (noSimplify) args.splice(args.indexOf("--no-simplify"), 1);
  const at = args.indexOf("--bound");
  if (at >= 0) {
    bound = Number(args[at + 1]);
    args.splice(at, 2);
  }
  if (args.length !== 2 || !(bound > 0)) {
    console.error("usage: node scripts/slim-glb.mjs <in.glb> <out.glb> [--bound <metres>] [--no-simplify]");
    return 2;
  }
  const [inPath, outPath] = args;
  const { doc, bin, bytes: inBytes } = readGlb(inPath);
  if (doc.extensionsUsed?.length || doc.buffers.length !== 1 || doc.skins || doc.animations || doc.textures)
    throw new Refused(`${inPath}: not the plain model slim-glb.py writes (extensions, buffers, skins, textures)`);
  const users = new Map();
  for (const node of doc.nodes) {
    if (node.matrix || node.translation || node.rotation || node.scale || node.children)
      throw new Refused(`${inPath}: node ${node.name}: has a transform or children; the dequantization would move them`);
    if (node.mesh !== undefined) users.set(node.mesh, (users.get(node.mesh) || []).concat([node]));
  }

  const parts = [];  // the compressed bytes (buffer 0)
  let fallback = 0;  // the fallback buffer's length (buffer 1)
  const views = [];
  const accessors = [];
  const rows = [];
  const view = (data, count, stride, mode, target) => {
    const packed = encoder.encodeGltfBuffer(data, count, stride, mode, 0);
    const offset = parts.reduce((s, p) => s + p.length, 0);
    parts.push(packed);
    align4(parts);
    const v = {
      buffer: 1,
      byteOffset: fallback,
      byteLength: data.length,
      target,
      extensions: { [MESHOPT]: { buffer: 0, byteOffset: offset, byteLength: packed.length, byteStride: stride, count, mode } },
    };
    if (mode === "ATTRIBUTES") v.byteStride = stride;
    fallback += data.length + ((4 - (data.length % 4)) % 4);
    views.push(v);
    return views.length - 1;
  };

  let worstAll = 0;
  doc.meshes.forEach((mesh, m) => {
    const nodes = users.get(m) || [];
    if (nodes.length !== 1) throw new Refused(`mesh ${mesh.name}: used by ${nodes.length} nodes; one is expected`);
    const prims = mesh.primitives.map((p) => {
      if ((p.mode ?? TRIANGLES) !== TRIANGLES || p.indices === undefined || Object.keys(p.attributes).join() !== "POSITION" || p.targets)
        throw new Refused(`mesh ${mesh.name}: a primitive is not indexed triangles with POSITION only`);
      const ia = doc.accessors[p.indices];
      const idxBytes = ia.count * { [U8]: 1, [U16]: 2, [U32]: 4 }[ia.componentType];
      return { prim: p, pos: plainAccessor(doc, bin, p.attributes.POSITION, true), idx: plainAccessor(doc, bin, p.indices, false), idxBytes };
    });
    // One step and centre for the mesh: its node carries them.
    const all = bounds(Float64Array.from(prims.flatMap(({ pos }) => Array.from(pos))));
    // The step is a whole number of microns (1, 2, 5, 10, 20, ...: the smallest whose int16 range holds the mesh)
    // and the centre sits on that grid, so a coordinate the CAD gave in whole microns (30 mm, 22.5 mm, 5.675 mm)
    // comes back exactly. With the step fitted to the bounds instead, every axis-aligned outline edge moved by up to
    // half a step (0.46 um) and flipped the pixels it sat on in a render (2026-12-05, scripts/glb-render-compare.mjs).
    let step = 0;
    let centre = [0, 0, 0];
    for (const microns of STEPS) {
      step = microns * 1e-6;
      centre = [0, 1, 2].map((k) => Math.round((all.min[k] + all.max[k]) / 2 / step) * step);
      if ([0, 1, 2].every((k) => Math.round((all.max[k] - centre[k]) / step) <= QMAX && Math.round((centre[k] - all.min[k]) / step) <= QMAX)) break;
      step = 0;
    }
    if (!step) throw new Refused(`mesh ${mesh.name}: larger than ${2 * QMAX * STEPS.at(-1)} um`);
    const row = { name: mesh.name, trisBefore: 0, trisAfter: 0, vertsBefore: 0, vertsAfter: 0, bytesBefore: 0, bytesAfter: 0, deviation: 0, box: 0, step };
    for (const { prim, pos, idx, idxBytes } of prims) {
      // The simplifier's error is its own estimate, not a distance: at 0.01 mm it moved USB_C's surface by 1.3 mm
      // (2026-12-05). So the target is searched: the largest that, quantized, measures within the bound both ways
      // and keeps the bounding box to one step. Halved from the bound down; none passing keeps the triangles as they are.
      const original = bounds(triangles(pos, idx));
      let chosen = null;
      for (let target = noSimplify ? 0 : bound - step; !chosen; target /= 2) {
        const tried = target > bound / 1024 ? pack(pos, simplifier.simplify(idx, pos, 3, 0, target, ["ErrorAbsolute"])[0], centre, step) : pack(pos, Uint32Array.from(idx), centre, step);
        const a = triangles(pos, idx), b = tried.metres();
        const nb = bounds(b);
        const box = Math.max(...[0, 1, 2].flatMap((k) => [Math.abs(original.min[k] - nb.min[k]), Math.abs(original.max[k] - nb.max[k])]));
        if ((box <= step && Math.max(oneSided(a, b, bound), oneSided(b, a, bound)) <= bound) || target <= bound / 1024) {
          chosen = tried;
          row.target = target > bound / 1024 ? target : 0;
        }
      }
      const { simple, unique, quant } = chosen;
      const wide = unique > 65535;
      const index = wide ? Uint32Array.from(simple) : Uint16Array.from(simple);
      const qmin = [0, 1, 2].map((k) => { let v = QMAX; for (let i = 0; i < unique; i++) v = Math.min(v, quant[i * 4 + k]); return v; });
      const qmax = [0, 1, 2].map((k) => { let v = -QMAX; for (let i = 0; i < unique; i++) v = Math.max(v, quant[i * 4 + k]); return v; });
      const posView = view(new Uint8Array(quant.buffer), unique, 8, "ATTRIBUTES", ARRAY_BUFFER);
      accessors.push({ bufferView: posView, componentType: SHORT, count: unique, type: "VEC3", min: qmin, max: qmax });
      prim.attributes = { POSITION: accessors.length - 1 };
      const idxView = view(new Uint8Array(index.buffer), index.length, wide ? 4 : 2, "TRIANGLES", ELEMENT_ARRAY_BUFFER);
      accessors.push({ bufferView: idxView, componentType: wide ? U32 : U16, count: index.length, type: "SCALAR" });
      prim.indices = accessors.length - 1;

      row.trisBefore += idx.length / 3;
      row.trisAfter += simple.length / 3;
      row.vertsBefore += pos.length / 3;
      row.vertsAfter += unique;
      row.bytesBefore += pos.byteLength + idxBytes;
      prim._proof = { pos, idx, posView, idxView, unique, count: index.length, wide };
    }
    row.bytesAfter = 0;
    rows.push({ row, prims, centre, step, node: nodes[0] });
  });

  // The new file's buffers, then the proof from its encoded bytes.
  const blob = Buffer.concat(parts.map((p) => Buffer.from(p.buffer, p.byteOffset, p.length)));
  for (const { row, prims, centre, step, node } of rows) {
    let before = [], after = [];
    for (const { prim } of prims) {
      const p = prim._proof;
      const vext = views[p.posView].extensions[MESHOPT], iext = views[p.idxView].extensions[MESHOPT];
      const verts = new Uint8Array(p.unique * 8);
      decoder.decodeGltfBuffer(verts, p.unique, 8, blob.subarray(vext.byteOffset, vext.byteOffset + vext.byteLength), "ATTRIBUTES");
      const ib = new Uint8Array(p.count * (p.wide ? 4 : 2));
      decoder.decodeGltfBuffer(ib, p.count, p.wide ? 4 : 2, blob.subarray(iext.byteOffset, iext.byteOffset + iext.byteLength), "TRIANGLES");
      const q = new Int16Array(verts.buffer);
      const idx = p.wide ? new Uint32Array(ib.buffer) : new Uint16Array(ib.buffer);
      const metres = new Float64Array(p.unique * 3);
      for (let i = 0; i < p.unique; i++) for (let k = 0; k < 3; k++) metres[i * 3 + k] = q[i * 4 + k] * step + centre[k];
      before.push(triangles(p.pos, p.idx));
      after.push(triangles(metres, idx));
      row.bytesAfter += vext.byteLength + iext.byteLength;
      delete prim._proof;
    }
    const join = (list) => { const out = new Float64Array(list.reduce((s, l) => s + l.length, 0)); let o = 0; for (const l of list) { out.set(l, o); o += l.length; } return out; };
    const a = join(before), b = join(after);
    row.deviation = Math.max(oneSided(a, b, bound), oneSided(b, a, bound));
    const ba = bounds(a), bb = bounds(b);
    row.box = Math.max(...[0, 1, 2].flatMap((k) => [Math.abs(ba.min[k] - bb.min[k]), Math.abs(ba.max[k] - bb.max[k])]));
    worstAll = Math.max(worstAll, row.deviation);
    node.translation = centre;
    node.scale = [step, step, step];
  }

  doc.accessors = accessors;
  doc.bufferViews = views;
  doc.buffers = [{ byteLength: blob.length }, { byteLength: fallback, extensions: { [MESHOPT]: { fallback: true } } }];
  doc.extensionsUsed = [QUANT, MESHOPT];
  doc.extensionsRequired = [QUANT, MESHOPT];
  const out = writeGlb(doc, blob);

  const mm = (m) => (m * 1000).toFixed(4);
  console.log(`bound ${mm(bound)} mm; the model is in metres`);
  console.log("mesh         tris before -> after   verts before -> after   bytes before -> after   step mm   deviation mm   box mm   simplifier target mm");
  let failed = [];
  for (const { row } of rows) {
    console.log(
      `${row.name.padEnd(10)} ${String(row.trisBefore).padStart(7)} -> ${String(row.trisAfter).padEnd(7)} ${String(row.vertsBefore).padStart(9)} -> ${String(row.vertsAfter).padEnd(7)} ` +
        `${String(row.bytesBefore).padStart(9)} -> ${String(row.bytesAfter).padEnd(7)} ${mm(row.step).padStart(8)} ${mm(row.deviation).padStart(12)} ${mm(row.box).padStart(9)}   ${row.target ? mm(row.target) : "none (kept)"}`,
    );
    if (row.deviation > bound) failed.push(`${row.name}: deviation ${mm(row.deviation)} mm over the bound`);
    if (row.box > row.step) failed.push(`${row.name}: bounding box moved ${mm(row.box)} mm, more than one step`);
  }
  const sum = (f) => rows.reduce((s, { row }) => s + row[f], 0);
  console.log(`total      ${String(sum("trisBefore")).padStart(7)} -> ${String(sum("trisAfter")).padEnd(7)} ${String(sum("vertsBefore")).padStart(9)} -> ${String(sum("vertsAfter")).padEnd(7)}`);
  console.log(`file ${inBytes.length} B (gzip ${gzipSync(inBytes, { level: 9 }).length}) -> ${out.length} B (gzip ${gzipSync(out, { level: 9 }).length}); largest deviation ${mm(worstAll)} mm`);
  if (failed.length) {
    for (const f of failed) console.error(`slim-glb: ${f}`);
    console.error("slim-glb: nothing written");
    return 1;
  }
  writeFileSync(outPath, out);
  return 0;
}

try {
  process.exitCode = main(process.argv);
} catch (error) {
  if (error instanceof Refused) {
    console.error(`slim-glb: ${error.message}`);
    process.exitCode = 1;
  } else throw error;
}
