# Showcase video: what it claims, and where each claim comes from

Every number and every statement of fact the video shows (captions, callouts, titles), with its source. A claim
with no source does not go in the video. `capture-showcase.mjs` copies this file next to the video.

Paths are in this repository at the commit the video was cut from. "Docs" means the docs site source, which the
app and the web docs both show.

## Numbers

**The speed races** come from one recorded run: Eidos's comparison table, Eidos dev `983e9698`,
`/mnt/nvme-wd/agy/lab/eidos-kit/RESULTS.md` (2026-12-10 UTC), the same rows as the docs Vision Benchmarks page's
"Raze #2 · SystemCore" profile. Frames 1280 × 800: NAPA v0.6.2's corpus, seed 2468, all 20 scenarios, 200 frames, 371
tags, `frames.raw` sha256 `b338295c3d9a62d0d614d33753e1d252d144711f725ddac4c9d3985586f277ad`. CPU 3, one thread; AVG is
round 1; fps is RESULTS.md's "fps @AVG". Command: `run-kit.sh $PWD/bin FRAMES OUT 3 2` (with `LOCK=/run/lock/raze-gpu.lock`
on the Raze), scored by `kit_table.py`. Every bar is detection + pose; NAPA has no pose, so it is not raced, and its
detection-only figure is shown beside Eidos's as a near tie. The earlier rows ("Eidos e175f00a … 4-tag synthetic PGM
frames", and the desktop race) could not be rerun and are gone from the video and the page.

| On screen | Where | Source |
|---|---|---|
| 120 fps at 1280 × 800 (colour global-shutter camera) | Hardware, lens callout | Docs, Raze Overview spec table: `apps/docs/src/pages/hardware.ts:51` ("Color Global Shutter sensor, 120 FPS @ 1280×800") |
| 16 addressable LEDs | Hardware, ring callout | `apps/docs/src/pages/hardware.ts:56` ("16 Addressable LEDs (RGBW ring with optical diffuser)") |
| 100 Mbps Ethernet with passive PoE | Hardware, RJ45 callout | `apps/docs/src/pages/hardware.ts:57` |
| 2× locking USB-C · 1× USB-A | Hardware, USB callout | `apps/docs/src/pages/hardware.ts:58` |
| 9-axis IMU | Hardware, inside callout | `apps/docs/src/pages/hardware.ts:52` ("Integrated 9-axis IMU (accelerometer, gyroscope, magnetometer)") |
| "Tags and their pose in 1.24 ms" | Speed, first race headline | RESULTS.md, raze2, corpus-1280x800, "Eidos + pose": AVG 1.241 ms. Still so for the newer Eidos (Eidos, 2026-12-10): tags + pose on the board's aarch64 build over all 200 frames is 4,246,898 instructions a frame at `983e9698` and 4,247,535 at the revision the board image pins (`5a8c06e2`, HeliOS `devices/products/helios-raze/gaia.lock`), 0.015 % more, with the same 371 tags and poses. |
| Raze, one core, 1280 × 800, same frames: Eidos + pose 805 fps (1.24 ms), AprilTag 3.4.5 + pose 21 fps (48.05 ms), OpenCV 5.0.0 + pose 13 fps (78.43 ms); "39× AprilTag 3.4.5 · 63× OpenCV 5.0.0" | Speed, first race | RESULTS.md, raze2, corpus-1280x800: "Eidos + pose" 1.241 ms, 805 fps; "AprilTag 3.4.5 + estimate_tag_pose" 48.051 ms, 21 fps; "OpenCV 5.0.0 ArUco + solvePnP IPPE_SQUARE" 78.430 ms, 13 fps. 48.051 / 1.241 = 38.7; 78.430 / 1.241 = 63.2. |
| "Detection alone, no pose: NAPA v0.6.2 1.14 ms · Eidos 1.19 ms" | Speed, first race, under the badge | RESULTS.md headline, 1280x800, Raze #2: NAPA v0.6.2 (no pose) 1.14; Eidos 1.19. |
| "The same detectors on SystemCore"; SystemCore, one core, 1280 × 800, same frames: Eidos + pose 829 fps (1.21 ms), AprilTag 3.4.5 + pose · its stock library 21 fps (46.53 ms), OpenCV 5.0.0 + pose 13 fps (77.50 ms); "39× AprilTag 3.4.5 · 64× OpenCV 5.0.0" | Speed, second race | RESULTS.md, systemcore, corpus-1280x800: "Eidos + pose" 1.207 ms, 829 fps; "AprilTag 3.4.5 + estimate_tag_pose" 46.528 ms, 21 fps; "OpenCV 5.0.0 ArUco + solvePnP IPPE_SQUARE" 77.503 ms, 13 fps. 46.528 / 1.207 = 38.5; 77.503 / 1.207 = 64.2. "Its stock library": RESULTS.md Checks, "SystemCore's stock AprilTag library is 3.4.5". The Raze case model is veiled during this race, so it is never shown as SystemCore. |
| AI on the plug-in accelerator: 120 fps; 1.87 ms a frame with it, 20.97 ms on the board's CPU | Boost | Raze #2, the same classifier (mobilenet_v1_0.5_160) in HeliOS's ml-classify-live pipeline: with the accelerator on USB-A, "120.0 fps (camera rate), 1.87 ms/frame" (`coord/log.md:840`); on the CPU, "classifier node avg 20.97" ms (`coord/log.md:832`). |
| Board CPU 37.9 % → 18.8 % | Boost | Board CPU with the classifier on the CPU, 37.9 % (`coord/log.md:832`); with it on the accelerator on USB-A, 18.8 % (`coord/log.md:840`). |

## Statements

| On screen | Source |
|---|---|
| "Plug in a Raze: it shows up in Atlas by itself" | Shown in the capture: Atlas opens with the simulated board unplugged (`atlas-ui-bridge --scene arrive`, the showcase world before the board is plugged in); it is plugged in on camera (`sim.set_online`) and appears in the list with no step taken. Docs say the same of Orion nodes (`apps/docs/src/pages/controllers.ts:735`, "appears automatically in Atlas's fleet tree"). **Check:** the docs line is written for the controller; no docs line says it of the Raze. |
| "Live vitals, and the 3D model follows the board's IMU" | Shown in the capture (Board > Overview). Docs: `hardware.ts:52`. |
| "The live camera, every AprilTag found on the REBUILT field" | Shown in the capture: the simulated REBUILT camera (`apps/docs/scripts/sim-frc-camera.mjs`, official field CAD and 2026 tag map). |
| "Switch pipelines live: now game pieces and robots" | Shown in the capture (Activate on the second stored pipeline). |
| "The robot on the field, placed from the tags it sees" | Shown in the capture: a live AprilTag pipeline on the simulated board, Results > 3D Field. |
| "Step through viewpoints: robot, tag, camera" | Shown in the capture. |
| "The same field from the camera's own place" | Shown in the capture: Results > 3D Field, Camera POV. |
| "Depth for every pixel, beside its live 3D point cloud" | Shown in the capture (Results > 3D Field, live 2D Turbo depth map beside its 3D depth & map point cloud). |
| "Deploy an AI model to the camera, back to live detections" | Shown in the capture (Models > Run on camera). |
| "Calibrate once: the board capture fills in as you tilt it" | Shown in the capture (Calibration > Capture, simulated ChArUco board). |
| "Then place the camera on the robot, and save it to the board" | Shown in the capture (Calibration, robot mount, Save on board). |
| "LED Studio: author the ring, apply it live" | Shown in the capture; docs `apps/docs/src/pages/start.ts:432`. |
| "Updates land in the spare slot; a bad one rolls back" | Docs: `hardware.ts:53` ("immutable A/B OS slots ... automatic watchdog A/B rollback") and `hardware.ts:828` (`outcome: rolled-back`). |
| "Add-ons on the board: each with its state and its own page" | Shown in the capture: the simulated board's add-on store (HeliOS's own store, `atlas-sim-node` `addons`, six test add-ons), Board > Add-ons; each listed with its state; HeliOS `docs/addons.md`. |
| "Its page, drawn from what it declares: here, its slots" | Shown in the capture: the `every-part` test add-on's described page and its Slots table (`apps/desktop/e2e/addons.spec.ts`, "draws a described page with every part"). |
| "Capture Diagnostics: the board's state, checked and saved" | Shown in the capture: HeliOS's own capture code (`helios-diagnostics`, HeliOS `086efca4`) on the simulated board; the app checks the archive's size, SHA-256 and every file against its manifest before it saves (`apps/desktop/src-tauri/src/diagnostics.rs`, test `a_capture_is_kept_only_when_it_is_the_one_described_and_every_file_is_its_manifests`; `apps/desktop/e2e/diagnostics.spec.ts`). Atlas `f20df954`. |
| "Live logs, and one diagnostics bundle for the pit" | Shown in the capture (System > Logs, Export Diagnostics); docs `start.ts:432`. |
| "Vision that just works." | Tagline from the brief, not a factual claim. |
| prometheus-dynamics.ca | The brief. |

## Music

Song "Into the Night" by Creo, https://youtu.be/pTaMImXesvA (211.5 s; on Creo's Bandcamp, creo-music.com, released
2025-06-01). The user chose it (coordinator, 2026-12-09). The terms, as the coordinator read them from the song's
video: it may be used in monetized YouTube videos alongside your own original content if this attribution is
included: Song "Into the Night" by Creo, https://youtu.be/pTaMImXesvA. The audio or visuals may not be re-uploaded
by themselves.

- The closing card carries that line, small (`CREDIT` in `capture-showcase.mjs`). **Whoever uploads the video puts
  the same line in its description:** Song "Into the Night" by Creo, https://youtu.be/pTaMImXesvA
- The file is the audio of that YouTube video (format 251, Opus 48 kHz stereo, ~132 kbit/s, sha256
  061c5115…13aebe), fetched by the coordinator with yt-dlp on the user's instruction ("it's free to use. Just yoink
  it."); source and hash in coord/downloads.md. It is decoded to PCM once, so the only lossy step after it is the
  video's own AAC (320 kbit/s).
- The excerpt used: 39.61 s to 117.86 s of the song (41 bars at 126.05 BPM). It opens in the breakdown, builds over
  the hardware shots, and its drop (52.87 s in the song) is the first frame of the Raze race, 13.26 s into the video.
- `showcase-silent.mp4` is the same cut with no audio, for uses the terms do not cover.

## Timing

The cut is laid on the song's bars. `showcase-music.py` finds the beats (librosa), puts the grid on the kicks
(onsets below 150 Hz) and the downbeats on the strongest of the four phases, measures each bar's loudness, and picks
the 41-bar excerpt whose bar 8 (the first bar of the Raze race) has the biggest rise over the four bars before it:
the build lands on the race. Every section is a whole number of bars and every cut lands on one of the song's own
downbeats (frame-rounded); the Atlas sections are played 0.8 to 1.8 times as fast to fit them, the Raze shots are
drawn at the song's bar. The audio fades in over 0.3 s and out over the last bar, with one gain to -14 LUFS (less if
the true peak would pass -1 dBTP), so the build stays quieter than the drop. Tested on a synthetic 126 BPM track with
a drop at a known time: the drop landed on the race's first frame (0 ms), the downbeats within -17 to +5 ms of the
true beats, the build-to-drop rise kept (9.9 dB out, 9.8 dB in). Without a song the grid is 120 BPM, a bar every 2 s.

## What the app screens show

Every Atlas screen in the video is the real app on its simulated board (`atlas-ui-bridge --scene showcase`: the demo with only healthy devices on the board, the controller running Orion, and none of the demo's boards in recovery, boot ROM, offline or on a card) with the
simulated REBUILT camera. The values on those screens (vitals, pose, timings, detections) are the simulation's,
not measurements of a Raze: the frame around every one says SIMULATED BOARD, and the camera picture says
"simulated camera". It draws no frame rate, time, count or score; the distance beside a tag is the drawn scene's own geometry, not a measurement.

## Not shown

No chip or vendor names. The case is Atlas's case model (the CAD file as it was, blob `fed1494b`, which the app ships
packed without loss as `apps/desktop/public/models/raze-case.glb`); the lens on it is Atlas's drawn stand-in, as in
the app (the model has no camera module).
