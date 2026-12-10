# Showcase video: what it claims, and where each claim comes from

Every number and every statement of fact the video shows (captions, callouts, titles), with its source. A claim
with no source does not go in the video. `capture-showcase.mjs` copies this file next to the video.

Paths are in this repository at the commit the video was cut from. "Docs" means the docs site source, which the
app and the web docs both show.

## Numbers

| On screen | Where | Source |
|---|---|---|
| 120 fps at 1280 × 800 (colour global-shutter camera) | Hardware, lens callout | Docs, Raze Overview spec table: `apps/docs/src/pages/hardware.ts:51` ("Color Global Shutter sensor, 120 FPS @ 1280×800") |
| 16 addressable LEDs | Hardware, ring callout | `apps/docs/src/pages/hardware.ts:56` ("16 Addressable LEDs (RGBW ring with optical diffuser)") |
| 100 Mbps Ethernet with passive PoE | Hardware, RJ45 callout | `apps/docs/src/pages/hardware.ts:57` |
| 2× locking USB-C · 1× USB-A | Hardware, USB callout | `apps/docs/src/pages/hardware.ts:58` |
| 9-axis IMU | Hardware, inside callout | `apps/docs/src/pages/hardware.ts:52` ("Integrated 9-axis IMU (accelerometer, gyroscope, magnetometer)") |
| AprilTags at 120 fps, every frame; tag + 6-DOF pose in 0.83 ms per 1280 × 800 frame | Hardware, headline | Docs, Vision Benchmarks, Raze target: `apps/docs/src/benchmarks.ts:73` ("Eidos + 6-DOF Pose", "1,201.5 FPS (0.83 ms)" at 1280 × 800) and `:184-187` ("0.83 / 0.91 ms (1,201.5 FPS)", "10× headroom over 120 FPS sensor"). The docs give the corpus as NAPA commit d6370937, seed 2468 (`benchmarks.ts:446`). 0.83 ms is under the 8.33 ms a frame lasts at 120 fps, so every frame is processed. The bench log itself is not in this repository. |

## Statements

| On screen | Source |
|---|---|
| "Plug in a Raze: it shows up in Atlas by itself" | Shown in the capture: the simulated board appears in the fleet sidebar with no step taken. Docs say the same of Orion nodes (`apps/docs/src/pages/controllers.ts:735`, "appears automatically in Atlas's fleet tree"). **Check:** the docs line is written for the controller; no docs line says it of the Raze. |
| "Live vitals, and the 3D model follows the board's IMU" | Shown in the capture (Board > Overview). Docs: `hardware.ts:52`. |
| "The live camera, every AprilTag found on the REBUILT field" | Shown in the capture: the simulated REBUILT camera (`apps/docs/scripts/sim-frc-camera.mjs`, official field CAD and 2026 tag map). |
| "Switch pipelines live: now game pieces and robots" | Shown in the capture (Activate on the second stored pipeline). |
| "Open the graph, turn on the heatmap: every step's time per frame" | Shown in the capture (Graph, Heat). |
| "The robot on the field, placed from the tags it sees" | Shown in the capture: a live AprilTag pipeline on the simulated board, Results > 3D Field. |
| "Step through viewpoints: robot, tag, camera" | Shown in the capture. |
| "Measure anything: it snaps to corners and edges" | Shown in the capture (Measure, two snapped points). |
| "Depth for every pixel, beside its live 3D point cloud" | Shown in the capture (3D Depth, Split view). |
| "Deploy an AI model to the camera, back to live detections" | Shown in the capture (Models > Run on camera). |
| "Calibrate once: the board capture fills in as you tilt it" | Shown in the capture (Calibration > Capture, simulated ChArUco board). |
| "Then place the camera on the robot, and save it to the board" | Shown in the capture (Calibration, robot mount, Save on board). |
| "LED Studio: author the ring, apply it live" | Shown in the capture; docs `apps/docs/src/pages/start.ts:432`. |
| "Updates land in the spare slot; a bad one rolls back" | Docs: `hardware.ts:53` ("immutable A/B OS slots ... automatic watchdog A/B rollback") and `hardware.ts:828` (`outcome: rolled-back`). |
| "Live logs, and one diagnostics bundle for the pit" | Shown in the capture (System > Logs, Export Diagnostics); docs `start.ts:432`. |
| "Vision that just works." | Tagline from the brief, not a factual claim. |
| prometheus-dynamics.ca | The brief. |

## What the app screens show

Every Atlas screen in the video is the real app on its simulated board (`atlas-ui-bridge --scene demo`) with the
simulated REBUILT camera. The values on those screens (vitals, pose, timings, detections) are the simulation's,
not measurements of a Raze, and the video does not present them as measurements.

## Not shown

No chip or vendor names. The case is Atlas's case model (the CAD file as it was, blob `fed1494b`, which the app ships
packed without loss as `apps/desktop/public/models/raze-case.glb`); the lens on it is Atlas's drawn stand-in, as in
the app (the model has no camera module).
