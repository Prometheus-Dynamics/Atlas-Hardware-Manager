#!/usr/bin/env python3
"""Rays through picture edges for known lenses, computed by OpenCV: the outside reference the lens model is tested
against (e2e/lens-model.spec.ts). OpenCV's own undistortion, not Atlas's: cv2.undistortPointsIter for the pinhole
(rational distortion, iterated to convergence) and cv2.fisheye.undistortPoints for Kannala-Brandt.

  python3 make-lens-rays.py > lens-rays.json   (OpenCV 4.13.0 wrote the lens-rays.json kept beside it)
"""
import json
import cv2
import numpy as np

LENSES = {
    # A pinhole with strong barrel distortion, a little tangential and the rational terms.
    "pinhole-distorted": {"width": 1280, "height": 800, "calibration": {
        "lens": "pinhole", "fx": 905.3, "fy": 903.9, "cx": 646.2, "cy": 397.8,
        "k1": -0.31, "k2": 0.11, "p1": 0.0012, "p2": -0.0007, "k3": -0.018, "k4": 0.02, "k5": 0.004, "k6": 0.001}},
    # A Kannala-Brandt fisheye with distortion, about 150° across its diagonal.
    "fisheye-distorted": {"width": 1280, "height": 800, "calibration": {
        "lens": "fisheye", "fx": 560.0, "fy": 558.5, "cx": 641.0, "cy": 401.5,
        "k1": 0.042, "k2": -0.011, "k3": 0.0021, "k4": -0.0003}},
    # The board's nominal lens for a 150° diagonal at 1280x800: equal-angle, no distortion (HeliOS 2026-12-11).
    "fisheye-nominal": {"width": 1280, "height": 800, "calibration": {
        "lens": "fisheye", "fx": 576.6, "fy": 576.6, "cx": 639.5, "cy": 399.5,
        "k1": 0.0, "k2": 0.0, "k3": 0.0, "k4": 0.0}},
}
PER_SIDE = 4
CRITERIA = (cv2.TERM_CRITERIA_COUNT | cv2.TERM_CRITERIA_EPS, 200, 1e-15)


def edge_pixels(w, h):
    corners = [(0, 0), (w - 1, 0), (w - 1, h - 1), (0, h - 1)]
    out = []
    for side in range(4):
        (u0, v0), (u1, v1) = corners[side], corners[(side + 1) % 4]
        for i in range(PER_SIDE):
            t = i / PER_SIDE
            out.append((u0 + (u1 - u0) * t, v0 + (v1 - v0) * t))
    return out


def rays(lens):
    c, w, h = lens["calibration"], lens["width"], lens["height"]
    K = np.array([[c["fx"], 0, c["cx"]], [0, c["fy"], c["cy"]], [0, 0, 1]], dtype=np.float64)
    px = np.array(edge_pixels(w, h), dtype=np.float64).reshape(-1, 1, 2)
    if c["lens"] == "fisheye":
        D = np.array([c["k1"], c["k2"], c["k3"], c["k4"]], dtype=np.float64)
        xy = cv2.fisheye.undistortPoints(px, K, D, criteria=CRITERIA)
    else:
        D = np.array([c["k1"], c["k2"], c["p1"], c["p2"], c["k3"], c["k4"], c["k5"], c["k6"]], dtype=np.float64)
        xy = cv2.undistortPointsIter(px, K, D, None, None, CRITERIA)
    out = []
    for (x, y), (u, v) in zip(xy.reshape(-1, 2), px.reshape(-1, 2)):
        r = np.array([x, y, 1.0])
        r /= np.linalg.norm(r)
        out.append({"pixel": [float(u), float(v)], "ray": [float(a) for a in r]})
    return out


print(json.dumps({"opencv": cv2.__version__, "per_side": PER_SIDE,
                  "lenses": {name: dict(lens, rays=rays(lens)) for name, lens in LENSES.items()}}, indent=1))
