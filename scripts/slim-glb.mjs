#!/usr/bin/env node
// Packs a .glb the web UI ships into its small form without changing a bit of what it holds, and proves it.
//
//   node scripts/slim-glb.mjs <in.glb> <out.glb>
//
// The input is the model as the board files' tool writes it (raze-case.glb: one buffer, triangle primitives with
// float32 POSITION, float32 NORMAL and integer indices, no skins, morph targets or textures). Nothing is simplified,
// welded, quantized or dropped: every mesh, primitive, vertex, triangle, position, normal, material, name and node
// stays, each value bit for bit. Only the storage changes: every vertex and index buffer is compressed with
// EXT_meshopt_compression (the vertex and index codecs at version 0, no filter: the codecs are lossless), with the
// fallback buffer the extension asks for, which has no bytes in the file. The vertex and triangle order is reordered
// for the codecs (meshoptimizer's reorderMesh: a permutation, refused if it would drop a vertex).
//
// Why no quantization, though int16 positions in 1 um steps would move nothing by 0.5 um or more: the UI makes its
// normals with three's toCreasedNormals, which merges the vertices that share a cell of a 0.01-unit grid of the
// positions (a 1 cm grid in metres). A vertex half a micron off its CAD value near a cell's edge lands in the next
// cell and is smoothed with other faces: packed that way, the USB-A opening shaded visibly differently (2026-12-06,
// scripts/glb-render-compare.mjs, 2.3 % of one view's pixels against 0.7 % for the 0.01 mm control). Bit-exact
// positions shade exactly as the source does.
//
// The proof is the tool's own: it decodes the bytes it is about to write and, per primitive, maps each vertex back to
// the one it came from. The vertex count must be the same; each position and normal bit for bit; and the triangles,
// each written from its smallest original vertex (the index codec may start a triangle at another corner; the winding
// is kept), the same list once sorted. Anything else and nothing is written. The table it prints is the evidence;
// scripts/glb-render-compare.mjs is the visual one.
//
// meshoptimizer is the one the UI already locks (apps/desktop/bun.lock, through @types/three): no new package.

import { readFileSync, writeFileSync } from "node:fs";
import { gzipSync } from "node:zlib";

const mo = await import(new URL("../apps/desktop/node_modules/meshoptimizer/index.js", import.meta.url));
const { MeshoptEncoder: encoder, MeshoptDecoder: decoder } = mo;
await Promise.all([encoder.ready, decoder.ready]);

const FLOAT = 5126, U8 = 5121, U16 = 5123, U32 = 5125, TRIANGLES = 4;
const ARRAY_BUFFER = 34962, ELEMENT_ARRAY_BUFFER = 34963;
const MESHOPT = "EXT_meshopt_compression";
const ATTRIBUTES = ["NORMAL", "POSITION"];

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
  let json = Buffer.from(JSON.stringify(doc));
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

// A float32 VEC3 accessor's values, or an index accessor's as Uint32Array; refused when not plainly packed.
function plainAccessor(doc, bin, index, vec3) {
  const acc = doc.accessors[index];
  const view = doc.bufferViews[acc.bufferView];
  if (view.extensions || acc.sparse || (view.byteStride && view.byteStride !== (vec3 ? 12 : undefined)))
    throw new Refused(`accessor ${index}: not a plain tightly packed view`);
  const at = (view.byteOffset || 0) + (acc.byteOffset || 0);
  const copy = Uint8Array.from(bin.subarray(at, at + view.byteLength - (acc.byteOffset || 0)));
  if (vec3) {
    if (acc.componentType !== FLOAT || acc.type !== "VEC3") throw new Refused(`accessor ${index}: not float32 VEC3`);
    return new Float32Array(copy.buffer, 0, acc.count * 3);
  }
  const Kind = { [U8]: Uint8Array, [U16]: Uint16Array, [U32]: Uint32Array }[acc.componentType];
  if (!Kind || acc.type !== "SCALAR") throw new Refused(`accessor ${index}: indices are not unsigned integers`);
  return Uint32Array.from(new Kind(copy.buffer, 0, acc.count));
}

function align4(parts) {
  const pad = (4 - (parts.reduce((s, p) => s + p.length, 0) % 4)) % 4;
  if (pad) parts.push(new Uint8Array(pad));
}

// The triangles as sorted rows of original vertex numbers, each row starting at its smallest (winding kept).
function triangleRows(indices, toOriginal = (v) => v) {
  const rows = [];
  for (let t = 0; t < indices.length; t += 3) {
    const v = [toOriginal(indices[t]), toOriginal(indices[t + 1]), toOriginal(indices[t + 2])];
    const r = v.indexOf(Math.min(...v));
    rows.push(`${v[r]},${v[(r + 1) % 3]},${v[(r + 2) % 3]}`);
  }
  return rows.sort().join(";");
}

function main(argv) {
  const args = argv.slice(2);
  if (args.length !== 2) {
    console.error("usage: node scripts/slim-glb.mjs <in.glb> <out.glb>");
    return 2;
  }
  const [inPath, outPath] = args;
  const { doc, bin, bytes: inBytes } = readGlb(inPath);
  if (doc.extensionsUsed?.length || doc.buffers.length !== 1 || doc.skins || doc.animations || doc.textures)
    throw new Refused(`${inPath}: not a plain model (extensions, buffers, skins, animations or textures)`);

  const parts = []; // the compressed bytes (buffer 0)
  let fallback = 0; // the fallback buffer's length (buffer 1)
  const views = [];
  const accessors = [];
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
  // A float32 VEC3 attribute in the new vertex order, compressed; its accessor keeps the source's min and max.
  const attribute = (values, remap, source) => {
    const count = values.length / 3;
    const out = new Float32Array(count * 3);
    for (let i = 0; i < count; i++) for (let k = 0; k < 3; k++) out[remap[i] * 3 + k] = values[i * 3 + k];
    const v = view(new Uint8Array(out.buffer), count, 12, "ATTRIBUTES", ARRAY_BUFFER);
    const acc = { bufferView: v, componentType: FLOAT, count, type: "VEC3" };
    if (source.min) Object.assign(acc, { min: source.min, max: source.max });
    accessors.push(acc);
    return accessors.length - 1;
  };

  const rows = [];
  for (const mesh of doc.meshes) {
    const row = { name: mesh.name, tris: 0, verts: 0, bytesBefore: 0, bytesAfter: 0, proofs: [] };
    for (const p of mesh.primitives) {
      const names = Object.keys(p.attributes).sort();
      if ((p.mode ?? TRIANGLES) !== TRIANGLES || p.indices === undefined || p.targets || names.join() !== ATTRIBUTES.join())
        throw new Refused(`mesh ${mesh.name}: a primitive is not indexed triangles with POSITION and NORMAL`);
      const pos = plainAccessor(doc, bin, p.attributes.POSITION, true);
      const nrm = plainAccessor(doc, bin, p.attributes.NORMAL, true);
      const idx = plainAccessor(doc, bin, p.indices, false);
      const idxBytes = idx.length * { [U8]: 1, [U16]: 2, [U32]: 4 }[doc.accessors[p.indices].componentType];
      const count = pos.length / 3;
      // reorderMesh rewrites the index array it is given in place (the new triangle order, the new vertex numbers).
      const reordered = Uint32Array.from(idx);
      const [remap, unique] = encoder.reorderMesh(reordered, true, false);
      if (unique !== count) throw new Refused(`mesh ${mesh.name}: ${count - unique} vertices no triangle uses; reordering would drop them`);
      const posAcc = attribute(pos, remap, doc.accessors[p.attributes.POSITION]);
      const nrmAcc = attribute(nrm, remap, doc.accessors[p.attributes.NORMAL]);
      const wide = count > 65535;
      const index = wide ? reordered : Uint16Array.from(reordered);
      const idxView = view(new Uint8Array(index.buffer), index.length, wide ? 4 : 2, "TRIANGLES", ELEMENT_ARRAY_BUFFER);
      accessors.push({ bufferView: idxView, componentType: wide ? U32 : U16, count: index.length, type: "SCALAR" });
      p.attributes = { POSITION: posAcc, NORMAL: nrmAcc };
      p.indices = accessors.length - 1;
      row.tris += idx.length / 3;
      row.verts += count;
      row.bytesBefore += pos.byteLength + nrm.byteLength + idxBytes;
      row.proofs.push({ pos, nrm, idx, remap, count, posView: accessors[posAcc].bufferView, nrmView: accessors[nrmAcc].bufferView, idxView, wide });
    }
    rows.push(row);
  }

  // The new file's buffer, then the proof from its encoded bytes.
  const blob = Buffer.concat(parts.map((p) => Buffer.from(p.buffer, p.byteOffset, p.length)));
  const decode = (v, count, stride, mode) => {
    const ext = views[v].extensions[MESHOPT];
    const out = new Uint8Array(count * stride);
    decoder.decodeGltfBuffer(out, count, stride, blob.subarray(ext.byteOffset, ext.byteOffset + ext.byteLength), mode);
    return { out, bytes: ext.byteLength };
  };
  // Bit for bit: the float32 words compared as integers (so -0 and NaN payloads count too).
  const sameBits = (a, b, map) => {
    const x = new Uint32Array(a.buffer, a.byteOffset, a.length), y = new Uint32Array(b.buffer, b.byteOffset, b.length);
    for (let j = 0; j < x.length / 3; j++) for (let k = 0; k < 3; k++) if (x[j * 3 + k] !== y[map[j] * 3 + k]) return false;
    return true;
  };
  const failed = [];
  let tris = 0, verts = 0;
  for (const row of rows) {
    for (const p of row.proofs) {
      const q = decode(p.posView, p.count, 12, "ATTRIBUTES");
      const n = decode(p.nrmView, p.count, 12, "ATTRIBUTES");
      const ix = decode(p.idxView, p.idx.length, p.wide ? 4 : 2, "TRIANGLES");
      row.bytesAfter += q.bytes + n.bytes + ix.bytes;
      const back = new Uint32Array(p.count); // new vertex -> original
      for (let i = 0; i < p.count; i++) back[p.remap[i]] = i;
      if (!sameBits(new Float32Array(q.out.buffer), p.pos, back)) failed.push(`${row.name}: a position changed`);
      if (!sameBits(new Float32Array(n.out.buffer), p.nrm, back)) failed.push(`${row.name}: a normal changed`);
      const index = p.wide ? new Uint32Array(ix.out.buffer) : new Uint16Array(ix.out.buffer);
      if (triangleRows(index, (v) => back[v]) !== triangleRows(p.idx)) failed.push(`${row.name}: the triangles changed`);
    }
    tris += row.tris;
    verts += row.verts;
  }

  doc.accessors = accessors;
  doc.bufferViews = views;
  doc.buffers = [{ byteLength: blob.length }, { byteLength: fallback, extensions: { [MESHOPT]: { fallback: true } } }];
  doc.extensionsUsed = [MESHOPT];
  doc.extensionsRequired = [MESHOPT];
  const out = writeGlb(doc, blob);

  console.log("mesh        triangles   vertices   bytes before -> after");
  for (const r of rows)
    console.log(`${r.name.padEnd(10)} ${String(r.tris).padStart(10)} ${String(r.verts).padStart(10)}   ${String(r.bytesBefore).padStart(10)} -> ${r.bytesAfter}`);
  console.log(`total      ${String(tris).padStart(10)} ${String(verts).padStart(10)}   (the same in and out, proved from the written bytes)`);
  console.log(`meshes ${doc.meshes.length}, nodes ${doc.nodes.length}, materials ${(doc.materials || []).length}; every position and normal bit for bit`);
  console.log(`file ${inBytes.length} B (gzip ${gzipSync(inBytes, { level: 9 }).length}) -> ${out.length} B (gzip ${gzipSync(out, { level: 9 }).length})`);
  if (failed.length) {
    for (const f of failed.slice(0, 20)) console.error(`slim-glb: ${f}`);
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
