#!/usr/bin/env python3
"""The UI gate's check that a .glb the web UI ships is in its packed form.

  slim-glb.py --check <file.glb>     exit 1 when the file is not packed (below)

The web build is also stored in a board's flash, so a model ships compressed: scripts/slim-glb.mjs packs it from
its source without changing a bit of what it holds (every mesh, vertex, triangle, position, normal and material
kept; each vertex and index buffer compressed with EXT_meshopt_compression, whose codecs are lossless), and proves it
from the bytes it writes. studioScene.ts loads it with three's meshopt decoder. The case model's source is
raze-case.glb as the board files' tool wrote it (git blob fed1494b, 567,500 bytes; in the tree at 8bfc9b83):

  git show fed1494b > raze-case.source.glb
  node scripts/slim-glb.mjs raze-case.source.glb apps/desktop/public/models/raze-case.glb

and scripts/glb-render-compare.mjs shows the two render the same. This check refuses a model that is not packed:
plain, the case was 567,500 bytes; packed, 352,864. It also refuses any quantized or other extension, so a lossy step
cannot come back unseen (a quantized form shaded the USB-A opening differently: see scripts/slim-glb.mjs).
"""

import json
import struct
import sys

MESHOPT = "EXT_meshopt_compression"
TRIANGLES = 4


def read_json(path):
    data = open(path, "rb").read()
    if data[:4] != b"glTF" or len(data) < 20:
        raise ValueError("not a .glb")
    json_len, kind = struct.unpack("<I4s", data[12:20])
    if kind != b"JSON":
        raise ValueError("the first chunk is not JSON")
    return json.loads(data[20:20 + json_len])


def is_packed(doc):
    """None when the model is in the packed form slim-glb.mjs writes, else why not."""
    if set(doc.get("extensionsRequired", [])) != {MESHOPT} or set(doc.get("extensionsUsed", [])) != {MESHOPT}:
        return f"it does not use {MESHOPT} alone"
    views = doc["bufferViews"]

    def mode(accessor):
        ext = views[doc["accessors"][accessor]["bufferView"]].get("extensions", {}).get(MESHOPT)
        return ext and ext.get("mode")

    for m, mesh in enumerate(doc.get("meshes", [])):
        for p, prim in enumerate(mesh["primitives"]):
            where = f"mesh {m} primitive {p}"
            if prim.get("mode", TRIANGLES) != TRIANGLES or "indices" not in prim:
                return f"{where} is not indexed triangles"
            if mode(prim["indices"]) != "TRIANGLES":
                return f"{where}: its indices are not meshopt-compressed"
            for name, accessor in prim["attributes"].items():
                if mode(accessor) != "ATTRIBUTES":
                    return f"{where}: its {name} is not meshopt-compressed"
    return None


def main(argv):
    if len(argv) != 2 or argv[0] != "--check":
        print(__doc__, file=sys.stderr)
        return 2
    try:
        why = is_packed(read_json(argv[1]))
    except (OSError, ValueError, KeyError, IndexError) as error:
        why = str(error)
    if why:
        print(f"slim-glb: {argv[1]} is not in the form the UI ships: {why}. Pack it with scripts/slim-glb.mjs "
              f"(see scripts/slim-glb.py's help)", file=sys.stderr)
        return 1
    print(f"slim-glb: {argv[1]} is packed (meshopt-compressed, lossless)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
