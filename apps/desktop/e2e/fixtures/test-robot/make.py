#!/usr/bin/env python3
"""Writes the synthetic test robot (robot-view.glb, cameras.json) the robot-model tests load.

A made-up robot, nobody's design: a 0.8 x 0.7 x 0.2 m chassis on the floor and two camera cases, one at the front top
looking forward and one on the left side looking left. The GLB is in the robot's frame as glTF holds it (+x forward,
+y up, -z left, metres, the floor at y = 0); cameras.json is in the converter's words (robot frame: x forward, y left,
z up). Run it from this folder: python3 make.py
"""
import json
import struct


def box(sx, sy, sz):
    """A box's 24 vertices (4 a face, so each face is flat) and 36 indices, centred on the origin."""
    hx, hy, hz = sx / 2, sy / 2, sz / 2
    faces = [
        ((1, 0, 0), [(hx, -hy, -hz), (hx, hy, -hz), (hx, hy, hz), (hx, -hy, hz)]),
        ((-1, 0, 0), [(-hx, -hy, hz), (-hx, hy, hz), (-hx, hy, -hz), (-hx, -hy, -hz)]),
        ((0, 1, 0), [(-hx, hy, -hz), (-hx, hy, hz), (hx, hy, hz), (hx, hy, -hz)]),
        ((0, -1, 0), [(-hx, -hy, hz), (-hx, -hy, -hz), (hx, -hy, -hz), (hx, -hy, hz)]),
        ((0, 0, 1), [(-hx, -hy, hz), (hx, -hy, hz), (hx, hy, hz), (-hx, hy, hz)]),
        ((0, 0, -1), [(hx, -hy, -hz), (-hx, -hy, -hz), (-hx, hy, -hz), (hx, hy, -hz)]),
    ]
    pos, nor, idx = [], [], []
    for n, quad in faces:
        base = len(pos)
        pos += quad
        nor += [n] * 4
        idx += [base, base + 1, base + 2, base, base + 2, base + 3]
    return pos, nor, idx


def glb(path):
    meshes = {"chassis": box(0.8, 0.2, 0.7), "case": box(0.03, 0.045, 0.06)}
    binary = b""
    views, accessors, gl_meshes = [], [], []
    for name, (pos, nor, idx) in meshes.items():
        first = len(accessors)
        for data, kind, comp in ((pos, "VEC3", "f"), (nor, "VEC3", "f"), (idx, "SCALAR", "H")):
            flat = [c for v in data for c in (v if isinstance(v, tuple) else (v,))]
            blob = struct.pack(f"<{len(flat)}{comp}", *flat)
            while len(blob) % 4:
                blob += b"\0"
            views.append({"buffer": 0, "byteOffset": len(binary), "byteLength": len(blob)})
            acc = {"bufferView": len(views) - 1, "componentType": 5126 if comp == "f" else 5123, "count": len(data), "type": kind}
            if kind == "VEC3" and data is pos:
                acc["min"] = [min(v[i] for v in pos) for i in range(3)]
                acc["max"] = [max(v[i] for v in pos) for i in range(3)]
            accessors.append(acc)
            binary += blob
        gl_meshes.append({"name": name, "primitives": [{"attributes": {"POSITION": first, "NORMAL": first + 1}, "indices": first + 2, "material": 0 if name == "chassis" else 1}]})
    doc = {
        "asset": {"version": "2.0", "generator": "atlas e2e test-robot make.py"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [
            {"name": "Test Robot", "children": [1, 2, 3]},
            {"name": "Chassis", "mesh": 0, "translation": [0, 0.1, 0]},
            # Front case: robot (0.38, 0, 0.3) -> glTF (0.38, 0.3, -0); left case: robot (0.1, 0.33, 0.15) -> glTF (0.1, 0.15, -0.33)
            {"name": "Camera Case Front", "mesh": 1, "translation": [0.38, 0.3, 0.0]},
            {"name": "Camera Case Left", "mesh": 1, "translation": [0.1, 0.15, -0.33], "rotation": [0, 0.7071068, 0, 0.7071068]},
        ],
        "meshes": gl_meshes,
        "materials": [
            {"name": "frame", "pbrMetallicRoughness": {"baseColorFactor": [0.55, 0.57, 0.6, 1], "metallicFactor": 0.6, "roughnessFactor": 0.4}},
            {"name": "case", "pbrMetallicRoughness": {"baseColorFactor": [0.1, 0.1, 0.12, 1], "metallicFactor": 0.1, "roughnessFactor": 0.6}},
        ],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": len(binary)}],
    }
    text = json.dumps(doc, separators=(",", ":")).encode()
    while len(text) % 4:
        text += b" "
    total = 12 + 8 + len(text) + 8 + len(binary)
    with open(path, "wb") as f:
        f.write(struct.pack("<4sII", b"glTF", 2, total))
        f.write(struct.pack("<I4s", len(text), b"JSON") + text)
        f.write(struct.pack("<I4s", len(binary), b"BIN\0") + binary)


def cameras(path):
    doc = {
        "robot": "Test Robot",
        "frame": {"units": "metres", "x": "forward", "y": "left", "z": "up"},
        "cameras": [
            {"name": "Camera Case Front", "position_robot_m": [0.38, 0.0, 0.3], "facing_robot": "+x (forward)"},
            {"name": "Camera Case Left", "position_robot_m": [0.1, 0.33, 0.15], "facing_robot": "+y (left, outward)"},
        ],
    }
    with open(path, "w") as f:
        json.dump(doc, f, indent=2)
        f.write("\n")


glb("robot-view.glb")
cameras("cameras.json")
