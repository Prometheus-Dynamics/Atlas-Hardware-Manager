#!/usr/bin/env python3
"""Composes one Atlas section of the showcase video (capture-showcase.mjs) and encodes it.

Each captured frame (the Atlas viewport at 1.5x) goes through the cursor-following zoom (the same critically
damped camera as the walkthroughs, compose-studio-video.py), into the 1600x900 viewport of the studio card on the
1920x1080 frame, under the card's rim, with the current caption cross-faded in below it. Frames are piped to ffmpeg
as raw RGB: nothing composed is written to disk.

    compose-showcase.py <spec.json>    -> prints one JSON line: frames, motion check
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

import cv2
import numpy as np


def load_rgba(path: str) -> tuple[np.ndarray, np.ndarray]:
    img = cv2.imread(path, cv2.IMREAD_UNCHANGED)
    if img is None:
        raise RuntimeError(f"cannot read {path}")
    if img.shape[2] == 3:
        return cv2.cvtColor(img, cv2.COLOR_BGR2RGB).astype(np.float32), np.ones(img.shape[:2] + (1,), np.float32)
    return cv2.cvtColor(img[:, :, :3], cv2.COLOR_BGR2RGB).astype(np.float32), img[:, :, 3:4].astype(np.float32) / 255.0


def blend(dst: np.ndarray, rgb: np.ndarray, a: np.ndarray, o: float = 1.0) -> np.ndarray:
    if o <= 0.0:
        return dst
    a = a * o if o < 1.0 else a
    return dst * (1.0 - a) + rgb * a


def ease(t: float) -> float:
    t = max(0.0, min(1.0, t))
    return 4 * t * t * t if t < 0.5 else 1 - ((-2 * t + 2) ** 3) / 2


def smooth_camera(targets: list[tuple[float, float, float]], fps: int) -> list[tuple[float, float, float]]:
    # As compose-studio-video.py: zoom and focus follow their targets as critically damped springs.
    dt = 1.0 / fps
    wz, wp = 7.5, 8.5
    z, vz = targets[0][0], 0.0
    x, vx = targets[0][1], 0.0
    y, vy = targets[0][2], 0.0
    out = []
    for tz, tx, ty in targets:
        h = dt / 4
        for _ in range(4):
            vz += (wz * wz * (tz - z) - 2 * wz * vz) * h
            z += vz * h
            vx += (wp * wp * (tx - x) - 2 * wp * vx) * h
            x += vx * h
            vy += (wp * wp * (ty - y) - 2 * wp * vy) * h
            y += vy * h
        out.append((max(1.0, min(1.56, z)), x, y))
    return out


def main() -> None:
    spec = json.loads(Path(sys.argv[1]).read_text())
    fps = int(spec["fps"])
    lay = spec["layout"]
    W, H = int(spec["width"]), int(spec["height"])
    vp_x, vp_y = lay["cardX"], lay["cardY"] + lay["hdrH"]
    vp_w, vp_h = lay["vpW"], lay["vpH"]
    meta = spec["frameMeta"]
    frames = sorted(Path(spec["framesDir"]).glob("frame_*.jpg"))
    if len(frames) != len(meta) or len(frames) < 30:
        raise RuntimeError(f"{len(frames)} frames for {len(meta)} records")

    bg, _ = load_rgba(spec["bgPng"])
    rim, rim_a = load_rgba(spec["rimPng"])
    caps = [load_rgba(p) for p in spec["captions"]]
    first = cv2.imread(str(frames[0]))
    src_h, src_w = first.shape[:2]
    k = src_w / float(spec["cssW"])  # frame px per CSS px
    track = smooth_camera([(float(m["zoom"]), float(m["fx"]) * k, float(m["fy"]) * k) for m in meta], fps)
    beats = [int(m["beatIdx"]) for m in meta]

    enc = subprocess.Popen(
        ["ffmpeg", "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(fps), "-i", "-",
         "-c:v", "libx264", "-preset", "medium", "-crf", "12", "-pix_fmt", "yuv420p", spec["outMp4"]],
        stdin=subprocess.PIPE,
    )
    fade_n = max(1, round(fps * 0.3))
    cur, prev, age = beats[0], beats[0], fade_n
    dups = motion = 0
    last = None
    for i, path in enumerate(frames):
        rgb = cv2.cvtColor(cv2.imread(str(path)), cv2.COLOR_BGR2RGB)
        z, fx, fy = track[i]
        cw, ch = src_w / z, src_h / z
        x0 = max(0.0, min(src_w - cw, fx - cw / 2))
        y0 = max(0.0, min(src_h - ch, fy - ch / 2))
        sx, sy = vp_w / cw, vp_h / ch
        M = np.array([[sx, 0, -x0 * sx], [0, sy, -y0 * sy]], np.float32)
        vp = cv2.warpAffine(rgb, M, (vp_w, vp_h), flags=cv2.INTER_AREA if sx < 0.96 else cv2.INTER_LANCZOS4, borderMode=cv2.BORDER_REPLICATE)
        if meta[i].get("motion") and last is not None:
            motion += 1
            if float(np.mean(np.abs(vp.astype(np.int16) - last.astype(np.int16)))) < 0.015:
                dups += 1
        last = vp
        canvas = bg.copy()
        canvas[vp_y : vp_y + vp_h, vp_x : vp_x + vp_w] = vp
        canvas = blend(canvas, rim, rim_a)
        if beats[i] != cur:
            prev, cur, age = cur, beats[i], 0
        if age < fade_n:
            u = ease((age + 1) / fade_n)
            if prev != cur and prev < len(caps):
                canvas = blend(canvas, *caps[prev], 1 - u)
            if cur < len(caps):
                canvas = blend(canvas, *caps[cur], u)
            age += 1
        elif cur < len(caps):
            canvas = blend(canvas, *caps[cur])
        enc.stdin.write(np.clip(canvas, 0, 255).astype(np.uint8).tobytes())
    enc.stdin.close()
    if enc.wait() != 0:
        raise RuntimeError("ffmpeg failed")
    print(json.dumps({"frames": len(frames), "motionFrames": motion, "motionDups": dups}))


if __name__ == "__main__":
    main()
