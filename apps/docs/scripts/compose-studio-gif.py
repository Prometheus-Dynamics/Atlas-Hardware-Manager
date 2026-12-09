#!/usr/bin/env python3
"""Screen-Studio-style 20 FPS virtual camera compositor & 2-pass ffmpeg GIF encoder.

Decodes a 3-block (3x 8x8 px) top-left corner pixel beacon embedded in every frame:
  - Block 0 (0..8, 0..8):   sync state (green=preload, magenta=active, cyan=done)
  - Block 1 (8..16, 0..8):  exact virtual camera target (R=zoom, G=fx, B=fy)
  - Block 2 (16..24, 0..8): exact active beat index (R=beat*70 -> 1, 2, 3)

Because camera targets and beat pills are read directly from each decoded video frame,
dynamic zoom, mouse follow, pre-click target spotlights, click ripples, and floating
step pills are 100% frame-locked with ZERO wall-clock or variable-framerate drift.
"""

from __future__ import annotations

import json
import math
import os
import shutil
import subprocess
import sys
from pathlib import Path

import cv2
import numpy as np

STUDIO_W = 864
STUDIO_H = 518
CARD_X = 20
CARD_Y = 20
CARD_W = 824
CARD_H = 478
HDR_H = 28
VP_X = CARD_X
VP_Y = CARD_Y + HDR_H  # 48
VP_W = CARD_W  # 824
VP_H = CARD_H - HDR_H  # 450
FPS = 20
MAX_SOFT_BYTES = 3100 * 1024  # allow up to ~3.1 MB while strictly holding 20 FPS


def load_rgba(path: str) -> tuple[np.ndarray, np.ndarray]:
    img = cv2.imread(path, cv2.IMREAD_UNCHANGED)
    if img is None:
        raise RuntimeError(f"Failed to read PNG: {path}")
    if img.shape[2] == 3:
        rgb = cv2.cvtColor(img, cv2.COLOR_BGR2RGB).astype(np.float32)
        alpha = np.ones((img.shape[0], img.shape[1], 1), dtype=np.float32)
    else:
        rgb = cv2.cvtColor(img[:, :, :3], cv2.COLOR_BGR2RGB).astype(np.float32)
        alpha = (img[:, :, 3:4].astype(np.float32)) / 255.0
    return rgb, alpha


def alpha_blend(dst_rgb: np.ndarray, src_rgb: np.ndarray, src_a: np.ndarray, opacity: float = 1.0) -> np.ndarray:
    if opacity <= 0.0:
        return dst_rgb
    a = src_a * opacity if opacity < 1.0 else src_a
    return dst_rgb * (1.0 - a) + src_rgb * a


def ease_in_out_cubic(t: float) -> float:
    t = max(0.0, min(1.0, t))
    return 4.0 * t * t * t if t < 0.5 else 1.0 - ((-2.0 * t + 2.0) ** 3) / 2.0


def is_magenta(px: np.ndarray) -> bool:
    r, g, b = int(px[0]), int(px[1]), int(px[2])
    return r > 170 and g < 95 and b > 170


def is_cyan(px: np.ndarray) -> bool:
    r, g, b = int(px[0]), int(px[1]), int(px[2])
    return r < 95 and g > 170 and b > 170


def decode_cam_beacon(px: np.ndarray, src_w: float, src_h: float) -> tuple[float, float, float]:
    r, g, b = float(px[0]), float(px[1]), float(px[2])
    zoom = 1.0 + (r / 320.0)
    if zoom < 1.03:
        return 1.0, src_w * 0.5, src_h * 0.5
    fx = (g / 255.0) * src_w
    fy = (b / 255.0) * src_h
    return max(1.0, min(1.62, zoom)), fx, fy


def decode_beat_beacon(px: np.ndarray, n_pills: int) -> int:
    r = float(px[0])
    idx = int(round(r / 70.0)) - 1
    return max(0, min(max(0, n_pills - 1), idx))


def smooth_camera_from_targets(
    targets: list[tuple[float, float, float]],
) -> list[tuple[float, float, float]]:
    dt = 1.0 / FPS
    omega_z = 13.5  # crisp ~0.42s Screen-Studio zoom transition
    omega_p = 14.0

    z, vz = targets[0][0], 0.0
    cx, vx = targets[0][1], 0.0
    cy, vy = targets[0][2], 0.0

    out: list[tuple[float, float, float]] = []
    for tz, tx, ty in targets:
        sub = 4
        h = dt / sub
        for _ in range(sub):
            az = omega_z * omega_z * (tz - z) - 2.0 * omega_z * vz
            vz += az * h
            z += vz * h

            ax = omega_p * omega_p * (tx - cx) - 2.0 * omega_p * vx
            vx += ax * h
            cx += vx * h

            ay = omega_p * omega_p * (ty - cy) - 2.0 * omega_p * vy
            vy += ay * h
            cy += vy * h

        if abs(z - tz) < 0.005 and abs(vz) < 0.025:
            z, vz = tz, 0.0
        if abs(cx - tx) < 0.8 and abs(vx) < 3.0:
            cx, vx = tx, 0.0
        if abs(cy - ty) < 0.8 and abs(vy) < 3.0:
            cy, vy = ty, 0.0

        out.append((max(1.0, min(1.62, z)), cx, cy))
    return out


def warp_viewport(frame_rgb: np.ndarray, zoom: float, fx: float, fy: float) -> np.ndarray:
    src_h, src_w = frame_rgb.shape[:2]
    crop_w = src_w / zoom
    crop_h = src_h / zoom
    x0 = max(0.0, min(src_w - crop_w, fx - crop_w * 0.5))
    y0 = max(0.0, min(src_h - crop_h, fy - crop_h * 0.5))
    sx = VP_W / crop_w
    sy = VP_H / crop_h
    M = np.array([[sx, 0.0, -x0 * sx], [0.0, sy, -y0 * sy]], dtype=np.float32)
    interp = cv2.INTER_AREA if sx < 0.92 else cv2.INTER_LANCZOS4
    return cv2.warpAffine(frame_rgb, M, (VP_W, VP_H), flags=interp, borderMode=cv2.BORDER_REPLICATE)


def main() -> None:
    if len(sys.argv) != 2:
        print("Usage: compose-studio-gif.py <spec.json>", file=sys.stderr)
        sys.exit(2)

    spec = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    raw_webm = spec["rawWebm"]
    bg_png = spec["bgPng"]
    rim_png = spec["rimPng"]
    pills_meta = spec["pills"]
    src_w = int(spec["srcW"])
    src_h = int(spec["srcH"])
    out_path = spec["outPath"]
    sheet_path = spec.get("sheetPath")
    work_dir = spec["workDir"]

    # Decode raw WebM cleanly at STRICT 20 FPS
    decode_cmd = [
        "ffmpeg",
        "-v",
        "error",
        "-i",
        raw_webm,
        "-vf",
        f"fps={FPS},scale={src_w}:{src_h}:flags=lanczos",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "pipe:1",
    ]
    proc = subprocess.Popen(decode_cmd, stdout=subprocess.PIPE)
    assert proc.stdout is not None
    frame_bytes = src_w * src_h * 3
    all_frames: list[np.ndarray] = []
    while True:
        buf = proc.stdout.read(frame_bytes)
        if len(buf) < frame_bytes:
            break
        all_frames.append(np.frombuffer(buf, dtype=np.uint8).reshape((src_h, src_w, 3)).copy())
    proc.wait()
    if len(all_frames) < 20:
        raise RuntimeError(f"Too few decoded frames ({len(all_frames)}) from {raw_webm}")

    # Locate exact magenta->cyan active span via Block 0 (center at row=4, col=4)
    i_start = None
    i_end = None
    for idx, fr in enumerate(all_frames):
        px0 = fr[4, 4]
        if i_start is None and is_magenta(px0):
            i_start = idx
        elif i_start is not None and is_cyan(px0):
            i_end = idx
            break

    if i_start is None:
        i_start = min(len(all_frames) - 40, max(0, int(round(len(all_frames) * 0.20))))
    if i_end is None or i_end <= i_start + 20:
        i_end = len(all_frames)

    sliced = all_frames[i_start:i_end]

    # Decode exact per-frame camera target & beat index BEFORE erasing the 26x12 corner beacon!
    n_pills = len(pills_meta)
    raw_targets: list[tuple[float, float, float]] = []
    raw_beats: list[int] = []
    for fr in sliced:
        cam_px = fr[2:6, 10:14].mean(axis=(0, 1))
        beat_px = fr[2:6, 18:22].mean(axis=(0, 1))
        raw_targets.append(decode_cam_beacon(cam_px, float(src_w), float(src_h)))
        raw_beats.append(decode_beat_beacon(beat_px, n_pills))
        # Paint over beacon cleanly with Atlas's exact top-left chrome pixel
        fr[0:12, 0:28] = fr[14, 30]

    # Calm duration guard [7.4, 8.4]s at STRICT 20 FPS
    target_min = float(spec.get("targetMinSec", 7.4))
    target_max = float(spec.get("targetMaxSec", 8.4))
    raw_n = len(sliced)
    raw_dur = raw_n / FPS
    if raw_dur > target_max:
        out_n = int(round(target_max * FPS))
    elif raw_dur < target_min:
        out_n = int(round(target_min * FPS))
    else:
        out_n = raw_n

    if out_n != raw_n:
        idxs = [min(raw_n - 1, int(round(k * (raw_n - 1) / max(1, out_n - 1)))) for k in range(out_n)]
        raw_frames = [sliced[k] for k in idxs]
        targets = [raw_targets[k] for k in idxs]
        beats = [raw_beats[k] for k in idxs]
    else:
        raw_frames = sliced
        targets = raw_targets
        beats = raw_beats

    n_frames = len(raw_frames)
    cam_track = smooth_camera_from_targets(targets)

    bg_rgb, _ = load_rgba(bg_png)
    rim_rgb, rim_a = load_rgba(rim_png)
    pills = [load_rgba(pm["path"]) for pm in pills_meta]

    comp_mkv = os.path.join(work_dir, "composited.mkv")
    enc_proc = subprocess.Popen(
        [
            "ffmpeg",
            "-y",
            "-v",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-s",
            f"{STUDIO_W}x{STUDIO_H}",
            "-r",
            str(FPS),
            "-i",
            "pipe:0",
            "-c:v",
            "ffv1",
            comp_mkv,
        ],
        stdin=subprocess.PIPE,
    )
    assert enc_proc.stdin is not None

    prog_y = CARD_Y + CARD_H - 4
    grad_x = np.linspace(0.0, 1.0, CARD_W, dtype=np.float32)
    bar_r = (159.0 + (251.0 - 159.0) * grad_x).astype(np.float32)
    bar_g = (18.0 + (113.0 - 18.0) * (grad_x ** 2)).astype(np.float32)
    bar_b = (57.0 + (133.0 - 57.0) * (grad_x ** 2)).astype(np.float32)
    bar_strip = np.stack([bar_r, bar_g, bar_b], axis=-1)[None, :, :]

    prev_vp_u8: np.ndarray | None = None
    prev_cam: tuple[float, float, float] | None = None

    # Smooth pill cross-fade state driven directly by frame-locked beats[i]
    cur_pill = beats[0] if beats else 0
    prev_pill = cur_pill
    fade_age = 10

    for i, frame in enumerate(raw_frames):
        z, fx, fy = cam_track[i]
        vp_u8 = warp_viewport(frame, z, fx, fy)

        cam_moving = prev_cam is not None and (
            abs(z - prev_cam[0]) > 0.0005 or abs(fx - prev_cam[1]) > 0.25 or abs(fy - prev_cam[2]) > 0.25
        )
        if prev_vp_u8 is not None and not cam_moving:
            diff = np.abs(vp_u8.astype(np.int16) - prev_vp_u8.astype(np.int16)).max(axis=2)
            vp_u8 = np.where((diff <= 10)[:, :, None], prev_vp_u8, vp_u8)
        prev_vp_u8 = vp_u8
        prev_cam = (z, fx, fy)

        canvas = bg_rgb.copy()
        canvas[VP_Y : VP_Y + VP_H, VP_X : VP_X + VP_W, :] = vp_u8.astype(np.float32)

        # Progress track + clean 28-step crimson bar along bottom edge
        canvas[prog_y : prog_y + 3, CARD_X : CARD_X + CARD_W, :] = (
            canvas[prog_y : prog_y + 3, CARD_X : CARD_X + CARD_W, :] * 0.72 + 24.0
        )
        pct = min(1.0, max(0.0, i / max(1, n_frames - 1)))
        quant_pct = min(1.0, math.floor(pct * 28.0 + 0.5) / 28.0) if pct < 0.99 else 1.0
        fill_w = max(2, int(round(CARD_W * quant_pct)))
        canvas[prog_y : prog_y + 3, CARD_X : CARD_X + fill_w, :] = bar_strip[:, :fill_w, :]

        # Rounded 14px corners + crisp rim + crimson top glow
        canvas = alpha_blend(canvas, rim_rgb, rim_a)

        # Frame-locked floating glassmorphic beat pill with 5-frame smooth cross-fade
        b_idx = beats[i]
        if b_idx != cur_pill:
            prev_pill = cur_pill
            cur_pill = b_idx
            fade_age = 0
        if fade_age < 5:
            u = ease_in_out_cubic((fade_age + 1) / 5.0)
            if prev_pill != cur_pill and prev_pill < len(pills):
                canvas = alpha_blend(canvas, pills[prev_pill][0], pills[prev_pill][1], 1.0 - u)
            if cur_pill < len(pills):
                canvas = alpha_blend(canvas, pills[cur_pill][0], pills[cur_pill][1], u)
            fade_age += 1
        elif cur_pill < len(pills):
            canvas = alpha_blend(canvas, pills[cur_pill][0], pills[cur_pill][1], 1.0)

        enc_proc.stdin.write(np.clip(canvas, 0, 255).astype(np.uint8).tobytes())

    enc_proc.stdin.close()
    rc = enc_proc.wait()
    if rc != 0:
        raise RuntimeError(f"Intermediate ffv1 encode failed with code {rc}")

    # 2-pass ffmpeg GIF encode STRICTLY at 20 FPS (NEVER drops below 20 FPS!)
    palette_path = os.path.join(work_dir, "palette.png")
    tiers = [
        (192, "dither=bayer:bayer_scale=2"),
        (160, "dither=bayer:bayer_scale=3"),
        (128, "dither=none"),
        (96, "dither=none"),
    ]
    final_size = 0
    for colors, dither_opt in tiers:
        subprocess.check_call(
            [
                "ffmpeg",
                "-y",
                "-v",
                "error",
                "-i",
                comp_mkv,
                "-vf",
                f"fps={FPS},palettegen=max_colors={colors}:stats_mode=diff",
                palette_path,
            ]
        )
        subprocess.check_call(
            [
                "ffmpeg",
                "-y",
                "-v",
                "error",
                "-i",
                comp_mkv,
                "-i",
                palette_path,
                "-lavfi",
                f"fps={FPS}[v];[v][1:v]paletteuse={dither_opt}:diff_mode=rectangle",
                "-loop",
                "0",
                out_path,
            ]
        )
        final_size = os.path.getsize(out_path)
        if final_size <= MAX_SOFT_BYTES:
            break

    # If still above ~3.1 MB (heavy full-motion 3D scenes), apply clean ImageMagick transparency optimization
    if final_size > MAX_SOFT_BYTES:
        for fuzz in ("2.5%", "4%", "5%"):
            opt_path = os.path.join(work_dir, "opt.gif")
            subprocess.check_call(
                ["magick", out_path, "-fuzz", fuzz, "-layers", "OptimizeTransparency", opt_path]
            )
            opt_sz = os.path.getsize(opt_path)
            if opt_sz < final_size:
                shutil.copyfile(opt_path, out_path)
                os.remove(opt_path)
                final_size = opt_sz
            if final_size <= MAX_SOFT_BYTES:
                break

    # Extract 8-frame (4x2) dense contact sheet from the ACTUAL encoded GIF
    if sheet_path:
        idxs = [min(n_frames - 1, int(round(k * (n_frames - 1) / 7.0))) for k in range(8)]
        sel_expr = "+".join(f"eq(n\\,{idx})" for idx in idxs)
        subprocess.check_call(
            [
                "ffmpeg",
                "-y",
                "-v",
                "error",
                "-i",
                out_path,
                "-vf",
                f"select='{sel_expr}',scale=432:259:flags=lanczos,tile=4x2",
                "-frames:v",
                "1",
                sheet_path,
            ]
        )

    print(
        json.dumps(
            {
                "width": STUDIO_W,
                "height": STUDIO_H,
                "frames": n_frames,
                "fps": FPS,
                "durationSec": round(n_frames / FPS, 2),
                "bytes": final_size,
                "allFrames": len(all_frames),
                "beaconSpan": [i_start, i_end],
                "beatsSeen": sorted(set(raw_beats)),
            }
        )
    )


if __name__ == "__main__":
    main()
