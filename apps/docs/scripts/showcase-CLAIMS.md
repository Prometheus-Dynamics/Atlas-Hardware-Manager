# Showcase video: what it claims, and where each claim comes from

Every number and every statement of fact the video shows (captions, callouts, titles), with its source. A claim
with no source does not go in the video. `capture-showcase.mjs` copies this file next to the video.

Paths are in this repository at the commit the video was cut from. "Docs" means the docs site source, which the
app and the web docs both show.

## Numbers

**Provisional: the speed races.** The race rows are the docs benchmark page's as it stands. Eidos reported on
2026-12-09 that the page's Raze rows ("Eidos e175f00a vs NAPA v0.6.2 on identical 4-tag synthetic PGM frames") cannot
be rerun: their frames and generator were not recorded. Eidos is measuring replacement rows on named, recorded frames
(Raze and SystemCore; NAPA v0.6.2, OpenCV 5.0.0, AprilTag 3.4.5). Under the coordinator's ruling the races stay as
"from the docs page" until those rows arrive, and the video is not final until they replace these.

| On screen | Where | Source |
|---|---|---|
| 120 fps at 1280 × 800 (colour global-shutter camera) | Hardware, lens callout | Docs, Raze Overview spec table: `apps/docs/src/pages/hardware.ts:51` ("Color Global Shutter sensor, 120 FPS @ 1280×800") |
| 16 addressable LEDs | Hardware, ring callout | `apps/docs/src/pages/hardware.ts:56` ("16 Addressable LEDs (RGBW ring with optical diffuser)") |
| 100 Mbps Ethernet with passive PoE | Hardware, RJ45 callout | `apps/docs/src/pages/hardware.ts:57` |
| 2× locking USB-C · 1× USB-A | Hardware, USB callout | `apps/docs/src/pages/hardware.ts:58` |
| 9-axis IMU | Hardware, inside callout | `apps/docs/src/pages/hardware.ts:52` ("Integrated 9-axis IMU (accelerometer, gyroscope, magnetometer)") |
| AprilTags at 120 fps, every frame | Speed, first race headline | Raze #2 board round, HeliOS dev.1221: "apriltag 120.0/120.0" (`/mnt/nvme-wd/agy/lab/coord/log.md:782`, 2026-12-09). |
| Raze, one core, 1280 × 800: Eidos 1,440 fps (0.69 ms), NAPA v0.6.2 px 22 1,210 fps (0.83 ms), px 16 497 fps (2.01 ms); "2.9× NAPA px 16 · 1.19× px 22" | Speed, first race | Docs, Vision Benchmarks, Raze target, 1280 × 800 row: `apps/docs/src/benchmarks.ts:72-75` (Eidos Full 1,439.6 FPS 0.69 ms; NAPA px=22 1,210.4 FPS 0.83 ms; px=16 497.4 FPS 2.01 ms) and its speed-up line `:70` ("1.19× vs NAPA-22 · 2.89× vs NAPA-16"). |
| "The same detector on a desktop PC"; x86-64 workstation, one core, 1280 × 800: Eidos 2,860 fps (0.35 ms), NAPA px 22 2,276 fps (0.44 ms), OpenCV 4.13 152 fps (6.58 ms); "18.8× OpenCV" | Speed, second race | Docs, Vision Benchmarks, x86_64 reference target, 1280 × 800 row (`apps/docs/src/benchmarks.ts`, `:295-298`: Eidos Full 2,860.1 FPS 0.35 ms; NAPA px=22 2,276.2 FPS 0.44 ms; OpenCV 4.13 152.0 FPS 6.58 ms). 2,860.1 / 152.0 = 18.8. "Desktop PC" is the docs' x86_64 workstation reference. |
| AI on the plug-in accelerator: 120 fps; 1.87 ms a frame with it, 20.97 ms on the board's CPU | Boost | Raze #2, the same classifier (mobilenet_v1_0.5_160) in HeliOS's ml-classify-live pipeline: with the accelerator on USB-A, "120.0 fps (camera rate), 1.87 ms/frame" (`coord/log.md:840`); on the CPU, "classifier node avg 20.97" ms (`coord/log.md:832`). |
| Board CPU 37.9 % → 18.8 % | Boost | Board CPU with the classifier on the CPU, 37.9 % (`coord/log.md:832`); with it on the accelerator on USB-A, 18.8 % (`coord/log.md:840`). |
| Tag + 6-DOF pose in 0.83 ms per 1280 × 800 frame (version 1 only) | Hardware, headline (version 1) | Docs, Vision Benchmarks, Raze target: `apps/docs/src/benchmarks.ts:73` ("Eidos + 6-DOF Pose", "1,201.5 FPS (0.83 ms)" at 1280 × 800) and `:184-187` ("0.83 / 0.91 ms (1,201.5 FPS)", "10× headroom over 120 FPS sensor"). The docs give the corpus as NAPA commit d6370937, seed 2468 (`benchmarks.ts:446`). 0.83 ms is under the 8.33 ms a frame lasts at 120 fps, so every frame is processed. The bench log itself is not in this repository. |

## Statements

| On screen | Source |
|---|---|
| "Plug in a Raze: it shows up in Atlas by itself" | Shown in the capture: Atlas opens with the simulated board unplugged (`atlas-ui-bridge --scene arrive`, the showcase world before the board is plugged in); it is plugged in on camera (`sim.set_online`) and appears in the list with no step taken. Docs say the same of Orion nodes (`apps/docs/src/pages/controllers.ts:735`, "appears automatically in Atlas's fleet tree"). **Check:** the docs line is written for the controller; no docs line says it of the Raze. |
| "Live vitals, and the 3D model follows the board's IMU" | Shown in the capture (Board > Overview). Docs: `hardware.ts:52`. |
| "The live camera, every AprilTag found on the REBUILT field" | Shown in the capture: the simulated REBUILT camera (`apps/docs/scripts/sim-frc-camera.mjs`, official field CAD and 2026 tag map). |
| "Switch pipelines live: now game pieces and robots" | Shown in the capture (Activate on the second stored pipeline). |
| "Open the graph, turn on the heatmap: every step's time per frame" | Shown in the capture (Graph, Heat). |
| "The robot on the field, placed from the tags it sees" | Shown in the capture: a live AprilTag pipeline on the simulated board, Results > 3D Field. |
| "Step through viewpoints: robot, tag, camera" | Shown in the capture. |
| "Depth for every pixel, beside its live 3D point cloud" | Shown in the capture (3D Depth, Split view). |
| "Deploy an AI model to the camera, back to live detections" | Shown in the capture (Models > Run on camera). |
| "Calibrate once: the board capture fills in as you tilt it" | Shown in the capture (Calibration > Capture, simulated ChArUco board). |
| "Then place the camera on the robot, and save it to the board" | Shown in the capture (Calibration, robot mount, Save on board). |
| "LED Studio: author the ring, apply it live" | Shown in the capture; docs `apps/docs/src/pages/start.ts:432`. |
| "Updates land in the spare slot; a bad one rolls back" | Docs: `hardware.ts:53` ("immutable A/B OS slots ... automatic watchdog A/B rollback") and `hardware.ts:828` (`outcome: rolled-back`). |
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
not measurements of a Raze, and the video does not present them as measurements.

## Not shown

No chip or vendor names. The case is Atlas's case model (the CAD file as it was, blob `fed1494b`, which the app ships
packed without loss as `apps/desktop/public/models/raze-case.glb`); the lens on it is Atlas's drawn stand-in, as in
the app (the model has no camera module).
