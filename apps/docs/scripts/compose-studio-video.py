#!/usr/bin/env python3
"""Studio compositor and GIF encoder for the docs walkthroughs.

Takes the lossless PNG frames capture-gifs.mjs captured (one per GIF frame, at the spec's fps) with each
frame's virtual camera target (zoom, fx, fy), step index and motion flag, and composes each into the studio
frame:
  - Studio canvas 1120 x 672; the Atlas card 1080 x 608 at (20, 16), 28 px header + 1080 x 580 viewport
  - A 38 px footer below the card naming the current step, cross-faded between steps
  - A smoothed virtual camera (critically damped) that follows the cursor's zoom target
Then encodes them with gifski (palette per frame, dithered) at exactly the capture rate, loops forever, and
reads the GIF back to check every frame delay is the same and to cut inspection sheets from what it holds.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

import cv2
import numpy as np

STUDIO_W = 1120
STUDIO_H = 672
CARD_X = 20
CARD_Y = 16
CARD_W = 1080
CARD_H = 608
HDR_H = 28
VP_X = CARD_X
VP_Y = CARD_Y + HDR_H  # 44
VP_W = CARD_W  # 1080
VP_H = CARD_H - HDR_H  # 580
FPS = 25  # replaced by the spec's fps
GIF_QUALITY = int(os.environ.get("GIF_QUALITY", "60"))
# gifski's lossy LZW and motion smoothing (1-100, lower = smaller; empty turns them off).
GIF_LOSSY = os.environ.get("GIF_LOSSY", "30") or None
# The GIF is scaled from the 1120 px studio frame to this width. Measured on demo-field-viewpoints (595 frames):
# 1120 q70/50 9.68 MB, 1120 q65/35 8.49 MB, 960 q60/30 6.28 MB; at 960 the UI text still reads in the docs card,
# which shows it at about that width anyway.
GIF_WIDTH = int(os.environ.get("GIF_WIDTH", "960"))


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


def smooth_camera(targets: list[tuple[float, float, float]]) -> list[tuple[float, float, float]]:
    dt = 1.0 / FPS
    omega_z = 7.5  # soft, cinematic ~0.75s Screen-Studio zoom ease
    omega_p = 8.5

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

        if abs(z - tz) < 0.002 and abs(vz) < 0.015:
            z, vz = tz, 0.0
        if abs(cx - tx) < 0.4 and abs(vx) < 2.0:
            cx, vx = tx, 0.0
        if abs(cy - ty) < 0.4 and abs(vy) < 2.0:
            cy, vy = ty, 0.0

        out.append((max(1.0, min(1.56, z)), cx, cy))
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
    interp = cv2.INTER_AREA if sx < 0.96 else cv2.INTER_LANCZOS4
    return cv2.warpAffine(frame_rgb, M, (VP_W, VP_H), flags=interp, borderMode=cv2.BORDER_REPLICATE)


def main() -> None:
    if len(sys.argv) != 2:
        print("Usage: compose-studio-video.py <spec.json>", file=sys.stderr)
        sys.exit(2)

    spec = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    global FPS
    FPS = int(spec.get("fps", FPS))
    frames_dir = Path(spec["framesDir"])
    frame_meta = spec["frameMeta"]
    bg_png = spec["bgPng"]
    rim_png = spec["rimPng"]
    pills_meta = spec["pills"]
    out_gif = spec["outGif"]
    gifski = spec.get("gifski") or "gifski"
    inspect_dir = spec.get("inspectDir")
    name = spec["name"]

    n_frames = len(frame_meta)
    if n_frames < 30:
        raise RuntimeError(f"Too few captured frames ({n_frames}) for {name}")

    targets = [(float(m["zoom"]), float(m["fx"]), float(m["fy"])) for m in frame_meta]
    beats = [int(m["beatIdx"]) for m in frame_meta]
    motion_flags = [bool(m.get("motion", False)) for m in frame_meta]
    cam_track = smooth_camera(targets)

    bg_rgb, _ = load_rgba(bg_png)
    rim_rgb, rim_a = load_rgba(rim_png)
    pills = [load_rgba(pm["path"]) for pm in pills_meta]

    gif_frames = frames_dir.parent / "composed"
    gif_frames.mkdir(parents=True, exist_ok=True)

    prog_y = CARD_Y + CARD_H - 3
    grad_x = np.linspace(0.0, 1.0, CARD_W, dtype=np.float32)
    bar_r = (159.0 + (251.0 - 159.0) * grad_x).astype(np.float32)
    bar_g = (18.0 + (113.0 - 18.0) * (grad_x ** 2)).astype(np.float32)
    bar_b = (57.0 + (133.0 - 57.0) * (grad_x ** 2)).astype(np.float32)
    bar_strip = np.stack([bar_r, bar_g, bar_b], axis=-1)[None, :, :]

    cur_pill = beats[0] if beats else 0
    prev_pill = cur_pill
    fade_age = 12

    # Frame-continuity verification metrics
    prev_vp: np.ndarray | None = None
    motion_total = 0
    motion_dups = 0
    consec_dup = 0
    max_consec_dup_motion = 0

    for i in range(n_frames):
        fpath = frames_dir / f"frame_{i:04d}.png"
        bgr = cv2.imread(str(fpath), cv2.IMREAD_COLOR)
        if bgr is None:
            raise RuntimeError(f"Missing captured frame: {fpath}")
        rgb = cv2.cvtColor(bgr, cv2.COLOR_BGR2RGB)

        z, fx, fy = cam_track[i]
        vp_u8 = warp_viewport(rgb, z, fx, fy)

        # Measure true motion continuity (ZERO pixel-freeze hacks!)
        if prev_vp is not None and motion_flags[i]:
            motion_total += 1
            mad = float(np.mean(np.abs(vp_u8.astype(np.int16) - prev_vp.astype(np.int16))))
            if mad < 0.015:
                motion_dups += 1
                consec_dup += 1
                if consec_dup > max_consec_dup_motion:
                    max_consec_dup_motion = consec_dup
            else:
                consec_dup = 0
        else:
            consec_dup = 0
        prev_vp = vp_u8

        canvas = bg_rgb.copy()
        canvas[VP_Y : VP_Y + VP_H, VP_X : VP_X + VP_W, :] = vp_u8.astype(np.float32)

        # Smooth 30 FPS crimson progress bar along bottom edge of Atlas card
        canvas[prog_y : prog_y + 3, CARD_X : CARD_X + CARD_W, :] = (
            canvas[prog_y : prog_y + 3, CARD_X : CARD_X + CARD_W, :] * 0.72 + 22.0
        )
        pct = min(1.0, max(0.0, i / max(1, n_frames - 1)))
        fill_w = max(2, int(round(CARD_W * pct)))
        canvas[prog_y : prog_y + 3, CARD_X : CARD_X + fill_w, :] = bar_strip[:, :fill_w, :]

        # Rounded 14px card corners + crisp rim + crimson top accent glow
        canvas = alpha_blend(canvas, rim_rgb, rim_a)

        # Dedicated bottom studio footer pill (y=628..666) with smooth 7-frame cross-fade
        b_idx = beats[i]
        if b_idx != cur_pill:
            prev_pill = cur_pill
            cur_pill = b_idx
            fade_age = 0
        if fade_age < 7:
            u = ease_in_out_cubic((fade_age + 1) / 7.0)
            if prev_pill != cur_pill and prev_pill < len(pills):
                canvas = alpha_blend(canvas, pills[prev_pill][0], pills[prev_pill][1], 1.0 - u)
            if cur_pill < len(pills):
                canvas = alpha_blend(canvas, pills[cur_pill][0], pills[cur_pill][1], u)
            fade_age += 1
        elif cur_pill < len(pills):
            canvas = alpha_blend(canvas, pills[cur_pill][0], pills[cur_pill][1], 1.0)

        out_u8 = np.clip(canvas, 0, 255).astype(np.uint8)
        cv2.imwrite(str(gif_frames / f"c_{i:05d}.png"), cv2.cvtColor(out_u8, cv2.COLOR_RGB2BGR), [cv2.IMWRITE_PNG_COMPRESSION, 1])

    os.makedirs(os.path.dirname(out_gif), exist_ok=True)
    pngs = sorted(str(p) for p in gif_frames.glob("c_*.png"))
    subprocess.check_call(
        [gifski, "--quiet", "--fps", str(FPS), "--quality", str(GIF_QUALITY), "--repeat", "0",
         "--width", str(GIF_WIDTH),
         *(["--lossy-quality", GIF_LOSSY, "--motion-quality", GIF_LOSSY] if GIF_LOSSY else []),
         "-o", out_gif, *pngs]
    )
    gif_bytes = os.path.getsize(out_gif)

    # Read the GIF back: gifski merges identical neighbouring frames into one longer frame, so every delay must
    # be a whole number of frame times and the delays must add up to the captured length (nothing dropped).
    from PIL import Image

    with Image.open(out_gif) as im:
        delays = []
        for k in range(im.n_frames):
            im.seek(k)
            delays.append(im.info.get("duration"))
        gif_size = im.size
    want_ms = round(1000 / FPS)
    uneven = sorted({d for d in delays if not d or d % want_ms})
    if sum(delays) != n_frames * want_ms or uneven or gif_size != (GIF_WIDTH, round(STUDIO_H * GIF_WIDTH / STUDIO_W)):
        raise RuntimeError(
            f"{name}.gif: plays {sum(delays)} ms of {n_frames * want_ms}, delays not a multiple of {want_ms} ms: "
            f"{uneven}, size {gif_size}"
        )

    # Inspection sheets cut from the GIF itself: every 6th frame (0.24 s at 25 fps), 4 x 4 tiles per sheet.
    if inspect_dir:
        os.makedirs(inspect_dir, exist_ok=True)
        subprocess.check_call(
            ["ffmpeg", "-y", "-v", "error", "-i", out_gif, "-vf",
             "select='not(mod(n\\,6))',scale=560:336:flags=lanczos,tile=4x4",
             "-fps_mode", "passthrough", os.path.join(inspect_dir, f"{name}-sheet-%02d.png")]
        )

    eff_motion_fps = round(FPS * (1.0 - (motion_dups / motion_total)), 2) if motion_total > 0 else float(FPS)

    print(
        json.dumps(
            {
                "width": gif_size[0],
                "height": gif_size[1],
                "frames": n_frames,
                "fps": FPS,
                "durationSec": round(n_frames / FPS, 2),
                "gifBytes": gif_bytes,
                "motionFrames": motion_total,
                "motionDups": motion_dups,
                "maxConsecDupMotion": max_consec_dup_motion,
                "effMotionFps": eff_motion_fps,
                "beatsSeen": sorted(set(beats)),
            }
        )
    )


if __name__ == "__main__":
    main()
