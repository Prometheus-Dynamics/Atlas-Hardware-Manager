#!/usr/bin/env python3
"""Rewrites a .glb the web UI ships so it carries only what the UI reads.

  slim-glb.py <in.glb> <out.glb>     write the slim model (in and out may be the same file)
  slim-glb.py --check <file.glb>     exit 1 when the file is not in the form the UI ships (packed, below)

The form the UI ships is this slim model packed by scripts/slim-glb.mjs: each mesh simplified within 0.01 mm (measured
two ways, not the simplifier's estimate), its positions quantized to int16 (KHR_mesh_quantization, whole-micron steps)
and compressed (EXT_meshopt_compression); studioScene.ts loads it with three's meshopt decoder. So a model is made in
two steps, from the plain model the board files' tool writes:

  python3 scripts/slim-glb.py <plain.glb> <slim.glb>
  node scripts/slim-glb.mjs <slim.glb> apps/desktop/public/models/<name>.glb

and --check (the UI gate) refuses a model that is not packed: a plain one was 381,208 bytes, the packed one 120,192.

The UI's 3D scene (apps/desktop/src/lib/3d/studioScene.ts) takes each mesh's triangles and computes its own
normals from their positions (three's toCreasedNormals). It never reads a normal the file stores, and it finds
neighbouring faces by position, not by index. So two things in a model are dead weight in the web build, which is
also stored in a board's flash:

- the NORMAL accessors: dropped;
- vertices repeated only to carry a different normal: merged when their positions are bit-for-bit equal.

The triangles, in order, with their exact positions, are unchanged: the script expands both files to their triangle
lists and refuses to write unless they are byte-for-byte equal. Everything else in the file's JSON (nodes,
materials, names, the scene) is kept as it is. Only models of this plain shape are taken (one buffer, triangle
primitives with float32 POSITION and integer indices, no skins, morph targets, textures or other attributes);
anything else is refused, not guessed at.
"""

import json
import struct
import sys

GLB_MAGIC = b"glTF"
JSON_CHUNK = b"JSON"
BIN_CHUNK = b"BIN\x00"
FLOAT, U8, U16, U32 = 5126, 5121, 5123, 5125
INDEX_FORMAT = {U8: ("B", 1), U16: ("H", 2), U32: ("I", 4)}
TRIANGLES = 4
ARRAY_BUFFER, ELEMENT_ARRAY_BUFFER = 34962, 34963


class Refused(Exception):
    pass


def read_glb(path):
    data = open(path, "rb").read()
    if data[:4] != GLB_MAGIC or len(data) < 20:
        raise Refused(f"{path}: not a .glb")
    _version, length = struct.unpack("<II", data[4:12])
    if length != len(data):
        raise Refused(f"{path}: the header says {length} bytes, the file has {len(data)}")
    json_len, kind = struct.unpack("<I4s", data[12:20])
    if kind != JSON_CHUNK:
        raise Refused(f"{path}: the first chunk is not JSON")
    doc = json.loads(data[20:20 + json_len])
    rest = 20 + json_len
    if rest == len(data):
        raise Refused(f"{path}: no binary chunk")
    bin_len, kind = struct.unpack("<I4s", data[rest:rest + 8])
    if kind != BIN_CHUNK or rest + 8 + bin_len != len(data):
        raise Refused(f"{path}: one binary chunk is expected, and nothing after it")
    return doc, data[rest + 8:rest + 8 + bin_len]


def accessor_bytes(doc, blob, index, component, kind):
    acc = doc["accessors"][index]
    if acc.get("sparse") or acc["componentType"] != component or acc["type"] != kind:
        raise Refused(f"accessor {index}: expected {kind} of component {component}, not sparse")
    view = doc["bufferViews"][acc["bufferView"]]
    width = {"SCALAR": 1, "VEC3": 3}[kind] * {FLOAT: 4, U8: 1, U16: 2, U32: 4}[component]
    if view.get("byteStride", width) != width or view.get("buffer", 0) != 0:
        raise Refused(f"accessor {index}: interleaved data, or not in the file's own buffer")
    start = view.get("byteOffset", 0) + acc.get("byteOffset", 0)
    return blob[start:start + width * acc["count"]], acc["count"]


def primitives(doc):
    if len(doc.get("buffers", [])) != 1 or doc.get("images") or doc.get("skins") or doc.get("animations"):
        raise Refused("one buffer and no images, skins or animations are expected")
    for m, mesh in enumerate(doc.get("meshes", [])):
        for p, prim in enumerate(mesh["primitives"]):
            where = f"mesh {m} primitive {p}"
            if prim.get("mode", TRIANGLES) != TRIANGLES or prim.get("targets") or "indices" not in prim:
                raise Refused(f"{where}: indexed triangles with no morph targets are expected")
            extra = set(prim["attributes"]) - {"POSITION", "NORMAL"}
            if extra:
                raise Refused(f"{where}: attributes {sorted(extra)} would be lost; only POSITION and NORMAL are known")
            yield where, prim


def triangle_list(doc, blob, prim):
    """The primitive's triangles as the UI reads them: each index replaced by its position's 12 bytes."""
    positions, _count = accessor_bytes(doc, blob, prim["attributes"]["POSITION"], FLOAT, "VEC3")
    component = doc["accessors"][prim["indices"]]["componentType"]
    if component not in INDEX_FORMAT:
        raise Refused(f"index component {component} is not an unsigned integer")
    raw, count = accessor_bytes(doc, blob, prim["indices"], component, "SCALAR")
    letter, _width = INDEX_FORMAT[component]
    indices = struct.unpack(f"<{count}{letter}", raw)
    return [positions[12 * i:12 * i + 12] for i in indices]


def slim(doc, blob):
    """(new doc, new blob): no NORMAL, positions merged when equal, the same triangles in the same order."""
    out = json.loads(json.dumps(doc))
    accessors, views, chunks = [], [], []
    offset = 0

    def add(data, accessor, target):
        nonlocal offset
        views.append({"buffer": 0, "byteOffset": offset, "byteLength": len(data), "target": target})
        accessor["bufferView"] = len(views) - 1
        accessors.append(accessor)
        padded = data + b"\x00" * (-len(data) % 4)
        chunks.append(padded)
        offset += len(padded)
        return len(accessors) - 1

    for _where, prim in primitives(out):
        seen, unique, indices = {}, [], []
        for corner in triangle_list(doc, blob, prim):
            at = seen.get(corner)
            if at is None:
                at = seen[corner] = len(unique)
                unique.append(corner)
            indices.append(at)
        floats = [struct.unpack("<3f", corner) for corner in unique]
        position = {"componentType": FLOAT, "count": len(unique), "type": "VEC3",
                    "min": [min(v[k] for v in floats) for k in range(3)],
                    "max": [max(v[k] for v in floats) for k in range(3)]}
        component = U16 if len(unique) <= 0xFFFF else U32
        letter, _width = INDEX_FORMAT[component]
        index = {"componentType": component, "count": len(indices), "type": "SCALAR"}
        prim["attributes"] = {"POSITION": add(b"".join(unique), position, ARRAY_BUFFER)}
        prim["indices"] = add(struct.pack(f"<{len(indices)}{letter}", *indices), index, ELEMENT_ARRAY_BUFFER)
    new_blob = b"".join(chunks)
    out["accessors"], out["bufferViews"] = accessors, views
    out["buffers"] = [{"byteLength": len(new_blob)}]
    return out, new_blob


def write_glb(path, doc, blob):
    text = json.dumps(doc, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    blob += b"\x00" * (-len(blob) % 4)
    body = struct.pack("<I4s", len(text), JSON_CHUNK) + text + struct.pack("<I4s", len(blob), BIN_CHUNK) + blob
    with open(path, "wb") as out:
        out.write(GLB_MAGIC + struct.pack("<II", 2, 12 + len(body)) + body)


QUANTIZATION, MESHOPT, SHORT = "KHR_mesh_quantization", "EXT_meshopt_compression", 5122


def is_packed(doc):
    """None when the model is in the packed form slim-glb.mjs writes, else why not."""
    if not {QUANTIZATION, MESHOPT} <= set(doc.get("extensionsRequired", [])):
        return f"it does not require {QUANTIZATION} and {MESHOPT}"
    views = doc["bufferViews"]

    def mode(accessor):
        ext = views[doc["accessors"][accessor]["bufferView"]].get("extensions", {}).get(MESHOPT)
        return ext and ext.get("mode")

    for m, mesh in enumerate(doc.get("meshes", [])):
        for p, prim in enumerate(mesh["primitives"]):
            where = f"mesh {m} primitive {p}"
            if prim.get("mode", TRIANGLES) != TRIANGLES or "indices" not in prim:
                return f"{where} is not indexed triangles"
            if set(prim["attributes"]) != {"POSITION"}:
                return f"{where} carries {sorted(prim['attributes'])}, not POSITION alone"
            position = doc["accessors"][prim["attributes"]["POSITION"]]
            if position["componentType"] != SHORT or position["type"] != "VEC3":
                return f"{where}: POSITION is not int16 VEC3"
            if mode(prim["attributes"]["POSITION"]) != "ATTRIBUTES" or mode(prim["indices"]) != "TRIANGLES":
                return f"{where}: its positions or indices are not meshopt-compressed"
    for node in doc["nodes"]:
        scale = node.get("scale")
        if "mesh" in node and (node.get("matrix") or not scale or len(set(scale)) != 1):
            return f"node {node.get('name')}: no uniform dequantization scale (the UI's normals need one)"
    return None


def main(argv):
    try:
        if len(argv) == 2 and argv[0] == "--check":
            doc, _blob = read_glb(argv[1])
            why = is_packed(doc)
            if why:
                print(f"slim-glb: {argv[1]} is not in the form the UI ships: {why}. Make it with "
                      f"scripts/slim-glb.py, then scripts/slim-glb.mjs (see scripts/slim-glb.py's help)", file=sys.stderr)
                return 1
            print(f"slim-glb: {argv[1]} is packed (quantized, meshopt-compressed)")
            return 0
        if len(argv) != 2:
            print(__doc__, file=sys.stderr)
            return 2
        source, dest = argv
        doc, blob = read_glb(source)
        new_doc, new_blob = slim(doc, blob)
        before = [triangle_list(doc, blob, prim) for _w, prim in primitives(doc)]
        after = [triangle_list(new_doc, new_blob, prim) for _w, prim in primitives(new_doc)]
        if before != after:
            raise Refused("the slim model's triangles differ from the source's: nothing written")
        size_before = len(open(source, "rb").read())
        write_glb(dest, new_doc, new_blob)
        check_doc, check_blob = read_glb(dest)
        if [triangle_list(check_doc, check_blob, prim) for _w, prim in primitives(check_doc)] != before:
            raise Refused(f"{dest} does not read back as the source's triangles")
        corners = sum(len(t) for t in before)
        print(f"slim-glb: {dest}: {size_before} -> {len(open(dest, 'rb').read())} bytes; "
              f"{corners // 3} triangles unchanged, in order")
        return 0
    except Refused as why:
        print(f"slim-glb: refused: {why}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
