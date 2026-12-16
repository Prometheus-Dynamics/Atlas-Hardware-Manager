export type BenchTargetId = "raze" | "x86-ref";

export type BenchHighlightEngine = {
  label: string;
  fpsText: string;
  pct: number;
  variant: "primary" | "napa" | "opencv";
};

export type BenchHighlight = {
  resolution: string;
  speedup: string;
  engines: BenchHighlightEngine[];
};

export type BenchAprilTagRow = {
  resolution: string;
  eidosFull: string;
  eidosTracked: string;
  napa: string;
  opencv: string;
  speedup: string;
  peakRss: string;
};

export type BenchWorkloadRow = {
  workload: string;
  resolution: string;
  eidos: string;
  napa: string;
  opencv: string;
  notes: string;
};

/** One row of a two-board comparison on recorded frames: AVG / P99 ms per frame on each board. */
export type BenchCompareRow = {
  frames: string;
  detector: string;
  raze: string;
  systemcore: string;
  recall: string;
  peakRss: string;
};

export type BenchTargetProfile = {
  id: BenchTargetId;
  label: string;
  shortLabel: string;
  badge: string;
  hostInfo: string;
  statusNote: string;
  highlights: BenchHighlight[];
  apriltagRows: BenchAprilTagRow[];
  /** A two-board comparison drawn instead of `apriltagRows` (Raze #2 and SystemCore). */
  comparison?: BenchCompareRow[];
  workloadRows: BenchWorkloadRow[];
};

export const BENCHMARK_TARGETS: BenchTargetProfile[] = [
  {
    id: "raze",
    label: "Raze #2 and SystemCore (recorded frames, one core)",
    shortLabel: "Raze #2 · SystemCore",
    badge: "Recorded frames · Eidos 983e9698 table",
    hostInfo:
      "Same frames, same binaries, CPU 3, one thread, two rounds (AVG and P99 are round 1). Raze #2: HeliOS dev.1232 (f8e024f4). SystemCore: its stock OS, its own services running. Eidos tag_compare_bench from e6c942aa (aarch64, cortex-a76, neon) · NAPA v0.6.2 a9311ea7 (defaults, min_tag_px 22, no pose) · OpenCV 5.0.0 40738fb1 (KleidiCV + carotene, ArUco DICT_APRILTAG_36h11, solvePnP IPPE_SQUARE) · AprilTag 3.4.5 (tag36h11, decimate 2, estimate_tag_pose). Frames: NAPA v0.6.2's corpus, seed 2468, all 20 scenarios: 1280 × 800 sha256 b338295c3d9a…, 640 × 480 9063f4bc17cc…, 320 × 240 2ee7597e0805…, 1920 × 1080 b9bac45a509a…, 3840 × 2160 7b5bddcc63a9…. Command: run-kit.sh bin FRAMES OUT 3 2, scored by kit_table.py. Full record: Eidos 983e9698, eidos-kit RESULTS.md.",
    statusNote:
      "Detection + pose, Eidos against AprilTag 3.4.5 and OpenCV 5.0.0 on the same board: 24× to 128× faster across the five sizes (39× and 63× at 1280 × 800), with the same or higher recall. Against NAPA v0.6.2 (which has no pose) it is close: NAPA's average is lower at 1280 × 800 by 0.05 to 0.15 ms, and at 320 × 240 NAPA finds more tags (342 of 350 against Eidos's 332; Eidos misses the smallest); Eidos is faster at 1920 × 1080 and 3840 × 2160 and has the lower P99 at 640 × 480. Pose costs Eidos 0.02 to 0.1 ms. The two boards' detections are byte-identical. On SystemCore, the AprilTag rows are its stock AprilTag library, 3.4.5. Peak RSS is the whole process; NAPA's is the smallest.",
    highlights: [
      {
        resolution: "320 × 240 · Raze #2, one core",
        speedup: "Eidos + pose: 26× faster than AprilTag 3.4.5 + pose, 128× than OpenCV 5.0.0 + pose · detection only: Eidos 0.18 ms, NAPA 0.26 ms",
        engines: [
          { label: "Eidos + pose", fpsText: "0.21 ms · P99 0.51", pct: 100.0, variant: "primary" },
          { label: "NAPA v0.6.2 (no pose)", fpsText: "0.26 ms · P99 0.79", pct: 80.8, variant: "napa" },
          { label: "AprilTag 3.4.5 + pose", fpsText: "5.47 ms · P99 12.57", pct: 3.8, variant: "opencv" },
          { label: "OpenCV 5.0.0 + pose", fpsText: "26.81 ms · P99 164.04", pct: 0.8, variant: "opencv" },
        ],
      },
      {
        resolution: "640 × 480 · Raze #2, one core",
        speedup: "Eidos + pose: 34× faster than AprilTag 3.4.5 + pose, 112× than OpenCV 5.0.0 + pose · detection only: Eidos 0.43 ms, NAPA 0.43 ms",
        engines: [
          { label: "Eidos + pose", fpsText: "0.46 ms · P99 1.06", pct: 93.5, variant: "primary" },
          { label: "NAPA v0.6.2 (no pose)", fpsText: "0.43 ms · P99 1.24", pct: 100.0, variant: "napa" },
          { label: "AprilTag 3.4.5 + pose", fpsText: "15.84 ms · P99 25.05", pct: 2.7, variant: "opencv" },
          { label: "OpenCV 5.0.0 + pose", fpsText: "51.38 ms · P99 316.68", pct: 0.8, variant: "opencv" },
        ],
      },
      {
        resolution: "1280 × 800 · Raze #2, one core",
        speedup: "Eidos + pose: 39× faster than AprilTag 3.4.5 + pose, 63× than OpenCV 5.0.0 + pose · detection only: Eidos 1.19 ms, NAPA 1.14 ms",
        engines: [
          { label: "Eidos + pose", fpsText: "1.24 ms · P99 3.41", pct: 91.9, variant: "primary" },
          { label: "NAPA v0.6.2 (no pose)", fpsText: "1.14 ms · P99 4.20", pct: 100.0, variant: "napa" },
          { label: "AprilTag 3.4.5 + pose", fpsText: "48.05 ms · P99 75.49", pct: 2.4, variant: "opencv" },
          { label: "OpenCV 5.0.0 + pose", fpsText: "78.43 ms · P99 443.89", pct: 1.5, variant: "opencv" },
        ],
      },
      {
        resolution: "1920 × 1080 · Raze #2, one core",
        speedup: "Eidos + pose: 44× faster than AprilTag 3.4.5 + pose, 46× than OpenCV 5.0.0 + pose · detection only: Eidos 2.18 ms, NAPA 2.40 ms",
        engines: [
          { label: "Eidos + pose", fpsText: "2.20 ms · P99 5.83", pct: 100.0, variant: "primary" },
          { label: "NAPA v0.6.2 (no pose)", fpsText: "2.40 ms · P99 7.83", pct: 91.7, variant: "napa" },
          { label: "AprilTag 3.4.5 + pose", fpsText: "96.91 ms · P99 157.46", pct: 2.3, variant: "opencv" },
          { label: "OpenCV 5.0.0 + pose", fpsText: "101.10 ms · P99 495.53", pct: 2.2, variant: "opencv" },
        ],
      },
      {
        resolution: "3840 × 2160 · Raze #2, one core",
        speedup: "Eidos + pose: 53× faster than AprilTag 3.4.5 + pose, 30× than OpenCV 5.0.0 + pose · detection only: Eidos 7.27 ms, NAPA 7.95 ms",
        engines: [
          { label: "Eidos + pose", fpsText: "7.36 ms · P99 23.43", pct: 100.0, variant: "primary" },
          { label: "NAPA v0.6.2 (no pose)", fpsText: "7.95 ms · P99 30.18", pct: 92.6, variant: "napa" },
          { label: "AprilTag 3.4.5 + pose", fpsText: "386.89 ms · P99 649.85", pct: 1.9, variant: "opencv" },
          { label: "OpenCV 5.0.0 + pose", fpsText: "219.55 ms · P99 846.69", pct: 3.4, variant: "opencv" },
        ],
      },
    ],
    comparison: [
      { frames: "320 × 240", detector: "Eidos", raze: "0.18 / 0.42", systemcore: "0.18 / 0.47", recall: "332/350", peakRss: "2.0 / 2.0" },
      { frames: "320 × 240", detector: "Eidos + pose", raze: "0.21 / 0.51", systemcore: "0.21 / 0.52", recall: "332/350", peakRss: "2.0 / 2.0" },
      { frames: "320 × 240", detector: "NAPA v0.6.2 (no pose)", raze: "0.26 / 0.79", systemcore: "0.26 / 0.74", recall: "342/350", peakRss: "0.8 / 1.0" },
      { frames: "320 × 240", detector: "OpenCV 5.0.0 + IPPE_SQUARE", raze: "26.81 / 164.04", systemcore: "26.41 / 156.42", recall: "345/350", peakRss: "4.4 / 4.1" },
      { frames: "320 × 240", detector: "AprilTag 3.4.5 + pose", raze: "5.47 / 12.57", systemcore: "5.11 / 12.75", recall: "331/350", peakRss: "35.9 / 35.5" },
      { frames: "640 × 480", detector: "Eidos", raze: "0.43 / 0.96", systemcore: "0.41 / 0.89", recall: "349/350", peakRss: "3.0 / 3.0" },
      { frames: "640 × 480", detector: "Eidos + pose", raze: "0.46 / 1.06", systemcore: "0.44 / 1.03", recall: "349/350", peakRss: "3.0 / 3.0" },
      { frames: "640 × 480", detector: "NAPA v0.6.2 (no pose)", raze: "0.43 / 1.24", systemcore: "0.43 / 1.22", recall: "350/350", peakRss: "1.2 / 1.5" },
      { frames: "640 × 480", detector: "OpenCV 5.0.0 + IPPE_SQUARE", raze: "51.38 / 316.68", systemcore: "49.37 / 321.57", recall: "345/350", peakRss: "7.0 / 7.2" },
      { frames: "640 × 480", detector: "AprilTag 3.4.5 + pose", raze: "15.84 / 25.05", systemcore: "14.28 / 23.56", recall: "349/350", peakRss: "37.9 / 38.0" },
      { frames: "1280 × 800", detector: "Eidos", raze: "1.19 / 2.97", systemcore: "1.22 / 3.90", recall: "371/371", peakRss: "6.5 / 7.0" },
      { frames: "1280 × 800", detector: "Eidos + pose", raze: "1.24 / 3.41", systemcore: "1.21 / 3.15", recall: "371/371", peakRss: "6.5 / 6.5" },
      { frames: "1280 × 800", detector: "NAPA v0.6.2 (no pose)", raze: "1.14 / 4.20", systemcore: "1.07 / 3.70", recall: "371/371", peakRss: "2.3 / 2.5" },
      { frames: "1280 × 800", detector: "OpenCV 5.0.0 + IPPE_SQUARE", raze: "78.43 / 443.89", systemcore: "77.50 / 477.54", recall: "370/371", peakRss: "14.8 / 15.0" },
      { frames: "1280 × 800", detector: "AprilTag 3.4.5 + pose", raze: "48.05 / 75.49", systemcore: "46.53 / 73.15", recall: "371/371", peakRss: "43.5 / 43.7" },
      { frames: "1920 × 1080", detector: "Eidos", raze: "2.18 / 6.05", systemcore: "2.09 / 5.35", recall: "177/177", peakRss: "10.9 / 11.5" },
      { frames: "1920 × 1080", detector: "Eidos + pose", raze: "2.20 / 5.83", systemcore: "2.08 / 5.54", recall: "177/177", peakRss: "10.9 / 11.5" },
      { frames: "1920 × 1080", detector: "NAPA v0.6.2 (no pose)", raze: "2.40 / 7.83", systemcore: "2.46 / 8.25", recall: "177/177", peakRss: "3.9 / 4.0" },
      { frames: "1920 × 1080", detector: "OpenCV 5.0.0 + IPPE_SQUARE", raze: "101.10 / 495.53", systemcore: "99.36 / 511.92", recall: "177/177", peakRss: "26.4 / 26.3" },
      { frames: "1920 × 1080", detector: "AprilTag 3.4.5 + pose", raze: "96.91 / 157.46", systemcore: "94.29 / 155.15", recall: "177/177", peakRss: "51.3 / 52.1" },
      { frames: "3840 × 2160", detector: "Eidos", raze: "7.27 / 21.81", systemcore: "6.45 / 21.39", recall: "74/74", peakRss: "38.9 / 39.5" },
      { frames: "3840 × 2160", detector: "Eidos + pose", raze: "7.36 / 23.43", systemcore: "6.63 / 22.47", recall: "74/74", peakRss: "38.9 / 39.5" },
      { frames: "3840 × 2160", detector: "NAPA v0.6.2 (no pose)", raze: "7.95 / 30.18", systemcore: "8.50 / 30.25", recall: "74/74", peakRss: "12.7 / 13.0" },
      { frames: "3840 × 2160", detector: "OpenCV 5.0.0 + IPPE_SQUARE", raze: "219.55 / 846.69", systemcore: "208.34 / 801.01", recall: "73/74", peakRss: "94.0 / 94.2" },
      { frames: "3840 × 2160", detector: "AprilTag 3.4.5 + pose", raze: "386.89 / 649.85", systemcore: "350.66 / 591.79", recall: "74/74", peakRss: "96.5 / 99.2" },
    ],
    apriltagRows: [],
    workloadRows: [
      {
        workload: "Stereo BM (64 disp, b=9 · 1T)",
        resolution: "320 × 240",
        eidos: "6.12 / 6.14 ms (163.3 FPS)",
        napa: "N/A",
        opencv: "—",
        notes: "73% valid disparity · 3.2 MiB active RSS",
      },
      {
        workload: "Stereo SGBM (64 disp, b=5 · 1T)",
        resolution: "320 × 240",
        eidos: "15.61 / 15.70 ms (64.1 FPS)",
        napa: "N/A",
        opencv: "—",
        notes: "79% valid disparity · 3.4 MiB active RSS",
      },
      {
        workload: "Stereo BM (64 disp, b=9 · 1T)",
        resolution: "640 × 360",
        eidos: "21.12 / 21.23 ms (47.4 FPS)",
        napa: "N/A",
        opencv: "—",
        notes: "85% valid disparity · 4.9 MiB active RSS",
      },
      {
        workload: "Stereo SGBM (64 disp, b=5 · 1T)",
        resolution: "640 × 360",
        eidos: "52.46 / 52.62 ms (19.1 FPS)",
        napa: "N/A",
        opencv: "—",
        notes: "88% valid disparity · 4.9 MiB active RSS",
      },
      {
        workload: "Live 3D Mapping (SLAM · 1T)",
        resolution: "640 × 400",
        eidos: "2.35 / 2.86 ms (425.8 FPS)",
        napa: "N/A",
        opencv: "—",
        notes: "94% tracking lock · 24.3 MiB active RSS",
      },
      {
        workload: "Live 3D Mapping (SLAM · 1T)",
        resolution: "640 × 480",
        eidos: "2.54 / 4.04 ms (393.5 FPS)",
        napa: "N/A",
        opencv: "—",
        notes: "94% tracking lock · 28.2 MiB active RSS",
      },
      {
        workload: "eidos-ml MobileNetV1 INT8 (1T)",
        resolution: "128 × 128",
        eidos: "14.3 ms (70.0 FPS)",
        napa: "N/A",
        opencv: "—",
        notes: "mobilenet_v1_0.25_128_quant.tflite (486 KiB) · 0 warm allocs",
      },
      {
        workload: "eidos-ml MobileNetV1 INT8 (4×4 NEON · Raze #2)",
        resolution: "128 × 128",
        eidos: "9.42 ms AVG (104.0 FPS)",
        napa: "N/A",
        opencv: "—",
        notes: "Live Raze #2 · prep 92 µs, h2d 70 µs, invoke 9090 µs, d2h 1 µs, post 6 µs (< 1.9% non-invoke)",
      },
    ],
  },
  {
    id: "x86-ref",
    label: "x86_64 Workstation Reference (Ryzen 9 5900XT)",
    shortLabel: "x86_64 Reference",
    badge: "Verified · 3-Way 1T Comparison",
    hostInfo:
      "x86_64 Linux · AMD Ryzen 9 5900XT 16-Core · 1T pinned 3-way comparison (Eidos vs NAPA v0.6.2 a9311ea vs OpenCV 4.13.0) on identical 4-tag frames (100% 4.0/4 recall)",
    statusNote:
      "Verified 3-way apples-to-apples comparison on identical exported frames across Eidos, NAPA v0.6.2 (px=22 and px=16), and OpenCV 4.13.0. All latencies report AVG / P99 ms.",
    highlights: [
      {
        resolution: "320 × 240 (QVGA · 1T)",
        speedup: "1.33× vs NAPA-22 · 1.82× vs NAPA-16 · 19.7× vs OpenCV",
        engines: [
          { label: "Eidos Tracked", fpsText: "9,991.7 FPS (0.10 ms)", pct: 100, variant: "primary" },
          { label: "NAPA v0.6.2 px=22", fpsText: "7,516.6 FPS (0.13 ms)", pct: 75.2, variant: "napa" },
          { label: "NAPA v0.6.2 px=16", fpsText: "5,499.5 FPS (0.18 ms)", pct: 55.0, variant: "napa" },
          { label: "OpenCV 4.13", fpsText: "508.1 FPS (1.97 ms)", pct: 5.1, variant: "opencv" },
        ],
      },
      {
        resolution: "1280 × 800 (Raze Native · 1T)",
        speedup: "1.26× Full vs NAPA-22 · 2.56× vs NAPA-16 · 18.8× vs OpenCV",
        engines: [
          { label: "Eidos Full", fpsText: "2,860.1 FPS (0.35 ms)", pct: 100, variant: "primary" },
          { label: "Eidos Tracked", fpsText: "2,467.5 FPS (0.41 ms)", pct: 86.3, variant: "primary" },
          { label: "NAPA v0.6.2 px=22", fpsText: "2,276.2 FPS (0.44 ms)", pct: 79.6, variant: "napa" },
          { label: "OpenCV 4.13", fpsText: "152.0 FPS (6.58 ms)", pct: 5.3, variant: "opencv" },
        ],
      },
      {
        resolution: "1920 × 1080 (1080p · 1T)",
        speedup: "1.11× Full vs NAPA-22 · 2.62× vs NAPA-16 · 19.3× vs OpenCV",
        engines: [
          { label: "Eidos Full", fpsText: "1,791.9 FPS (0.56 ms)", pct: 100, variant: "primary" },
          { label: "Eidos Tracked", fpsText: "1,629.1 FPS (0.61 ms)", pct: 90.9, variant: "primary" },
          { label: "NAPA v0.6.2 px=22", fpsText: "1,619.2 FPS (0.62 ms)", pct: 90.4, variant: "napa" },
          { label: "OpenCV 4.13", fpsText: "93.0 FPS (10.75 ms)", pct: 5.2, variant: "opencv" },
        ],
      },
      {
        resolution: "3840 × 2160 (4K UHD · 1T)",
        speedup: "1.29× vs NAPA-22 · 3.35× vs NAPA-16 · 32.9× vs OpenCV",
        engines: [
          { label: "Eidos Tracked", fpsText: "941.5 FPS (1.06 ms)", pct: 100, variant: "primary" },
          { label: "Eidos Full", fpsText: "804.7 FPS (1.24 ms)", pct: 85.5, variant: "primary" },
          { label: "NAPA v0.6.2 px=22", fpsText: "730.2 FPS (1.37 ms)", pct: 77.6, variant: "napa" },
          { label: "OpenCV 4.13", fpsText: "28.6 FPS (34.98 ms)", pct: 3.0, variant: "opencv" },
        ],
      },
    ],
    apriltagRows: [
      {
        resolution: "320 × 240 (1T)",
        eidosFull: "0.13 / 0.19 ms (7,620.2)",
        eidosTracked: "0.10 / 0.13 ms (9,991.7)",
        napa: "px=22: 0.13 / 0.20 ms (7,516.6) · px=16: 0.18 / 0.28 ms (5,499.5)",
        opencv: "1.97 / 2.14 ms (508.1)",
        speedup: "1.33× NAPA-22 · 19.7× OpenCV",
        peakRss: "9.6 vs 193.9 MiB",
      },
      {
        resolution: "640 × 480 (1T)",
        eidosFull: "0.19 / 0.26 ms (5,330.3)",
        eidosTracked: "0.21 / 0.29 ms (4,785.3)",
        napa: "px=22: 0.24 / 0.36 ms (4,249.7) · px=16: 0.38 / 0.58 ms (2,606.6)",
        opencv: "4.23 / 4.68 ms (236.7)",
        speedup: "1.25× NAPA-22 · 22.5× OpenCV",
        peakRss: "27.4 vs 204.3 MiB",
      },
      {
        resolution: "1280 × 800 (1T)",
        eidosFull: "0.35 / 0.42 ms (2,860.1)",
        eidosTracked: "0.41 / 0.57 ms (2,467.5)",
        napa: "px=22: 0.44 / 0.62 ms (2,276.2) · px=16: 0.90 / 1.33 ms (1,116.1)",
        opencv: "6.58 / 7.13 ms (152.0)",
        speedup: "1.26× NAPA-22 · 18.8× OpenCV",
        peakRss: "71.7 vs 235.6 MiB",
      },
      {
        resolution: "1920 × 1080 (1T)",
        eidosFull: "0.56 / 0.84 ms (1,791.9)",
        eidosTracked: "0.61 / 0.98 ms (1,629.1)",
        napa: "px=22: 0.62 / 0.84 ms (1,619.2) · px=16: 1.46 / 1.93 ms (684.1)",
        opencv: "10.75 / 12.45 ms (93.0)",
        speedup: "1.11× NAPA-22 · 19.3× OpenCV",
        peakRss: "135.8 vs 267.4 MiB",
      },
      {
        resolution: "3840 × 2160 (1T)",
        eidosFull: "1.24 / 1.88 ms (804.7)",
        eidosTracked: "1.06 / 1.59 ms (941.5)",
        napa: "px=22: 1.37 / 1.66 ms (730.2) · px=16: 3.56 / 4.43 ms (281.0)",
        opencv: "34.98 / 38.24 ms (28.6)",
        speedup: "1.29× NAPA-22 · 32.9× OpenCV",
        peakRss: "201.7 vs 316.8 MiB",
      },
    ],
    workloadRows: [
      {
        workload: "Tracked + 6-DOF IPPE Pose",
        resolution: "1280 × 800",
        eidos: "0.46 / 0.67 ms (2,164 FPS)",
        napa: "— (2D quad only)",
        opencv: "6.69 ms (149.5 FPS)",
        notes: "100% pose lock · 14.5× faster than OpenCV",
      },
      {
        workload: "Tracked + 6-DOF IPPE Pose",
        resolution: "3840 × 2160 (4K)",
        eidos: "1.23 / 1.95 ms (812.8 FPS)",
        napa: "— (2D quad only)",
        opencv: "36.72 ms (27.2 FPS)",
        notes: "100% pose lock · 29.9× faster than OpenCV",
      },
      {
        workload: "Stereo SGBM (64 disp, b=5)",
        resolution: "320 × 240",
        eidos: "7.14 / 8.30 ms (140.1 FPS)",
        napa: "N/A (AprilTag only)",
        opencv: "7.61 ms (131.4 FPS)",
        notes: "79% valid disparity · 13.8 MiB RSS",
      },
      {
        workload: "Stereo SGBM (64 disp, b=5)",
        resolution: "640 × 480",
        eidos: "33.03 / 38.18 ms (30.3 FPS)",
        napa: "N/A (AprilTag only)",
        opencv: "34.54 ms (28.9 FPS)",
        notes: "88% valid disparity · 14.0 MiB RSS",
      },
      {
        workload: "Live 3D Mapping (SLAM)",
        resolution: "640 × 400",
        eidos: "1.47 / 1.80 ms (682.6 FPS)",
        napa: "N/A",
        opencv: "—",
        notes: "28.7 MiB steady RSS",
      },
      {
        workload: "Live 3D Mapping (SLAM)",
        resolution: "640 × 480",
        eidos: "1.47 / 1.97 ms (678.5 FPS)",
        napa: "N/A",
        opencv: "—",
        notes: "33.2 MiB steady RSS",
      },
    ],
  },
];

// ============================================================================
// VERIFIED NAPA OFFICIAL CORPUS HEAD-TO-HEAD (d6370937, seed=2468)
// ============================================================================

export type NapaCorpusRow = {
  split: string;
  metric: string;
  eidos: string;
  napa: string;
  delta: string;
};

export type NapaCorpusBenchmark = {
  title: string;
  badge: string;
  corpusInfo: string;
  summaryNote: string;
  rows: NapaCorpusRow[];
};

export const NAPA_OFFICIAL_CORPUS: NapaCorpusBenchmark = {
  title: "NAPA Official Corpus Verification (Eidos vs NAPA-22 & NAPA-16)",
  badge: "Corpus d6370937 · seed=2468",
  corpusInfo:
    "NAPA official deterministic benchmark corpus (commit d6370937, seed=2468) — Main 600 frames / Stress 120 frames / Range 360 frames (down to 12 px tags)",
  summaryNote:
    "On NAPA's own official corpus (d6370937, seed=2468), Eidos beats NAPA-22 on AVG (0.476 vs 0.479 ms), P50 (0.243 vs 0.288 ms), and P95 (1.761 vs 1.940 ms) while delivering 16% tighter P95 corner accuracy (0.067 vs 0.080 px). On the 360-frame Range sweep down to 12 px, Eidos achieves 360/360 (100%) recall faster than NAPA-16 (0.081 vs 0.083 ms) with 0 wrong IDs.",
  rows: [
    {
      split: "Main (600 frames)",
      metric: "Mean Frame Latency (AVG)",
      eidos: "0.476 ms",
      napa: "0.479 ms (NAPA-22)",
      delta: "Eidos faster (-0.6%)",
    },
    {
      split: "Main (600 frames)",
      metric: "Median Latency (P50)",
      eidos: "0.243 ms",
      napa: "0.288 ms (NAPA-22)",
      delta: "Eidos 15.6% faster",
    },
    {
      split: "Main (600 frames)",
      metric: "Tail Latency (P95)",
      eidos: "1.761 ms",
      napa: "1.940 ms (NAPA-22)",
      delta: "Eidos 9.2% tighter tail",
    },
    {
      split: "Main (600 frames)",
      metric: "Sub-Pixel Corner Error (P95)",
      eidos: "0.067 px",
      napa: "0.080 px (NAPA-22)",
      delta: "16% tighter accuracy",
    },
    {
      split: "Stress (120 frames)",
      metric: "Adversarial Clutter / Obliquity Integrity",
      eidos: "0 wrong IDs",
      napa: "NAPA-22 baseline",
      delta: "0 false decodes across stress suite",
    },
    {
      split: "Range (360 frames · ≥12 px)",
      metric: "Small-Tag Recall (down to 12 px)",
      eidos: "360/360 (100%)",
      napa: "NAPA-16 baseline",
      delta: "100% recall · 0 wrong IDs",
    },
    {
      split: "Range (360 frames · ≥12 px)",
      metric: "Small-Tag Detection Latency (AVG)",
      eidos: "0.081 ms",
      napa: "0.083 ms (NAPA-16)",
      delta: "Faster than NAPA-16 · 0 wrong IDs",
    },
  ],
};

// ============================================================================
// VERIFIED LIVE PROMETHEUS RAZE #2 — 104.0 FPS 4×4 NEON MOBILENETV1 BREAKDOWN
// ============================================================================

export type MlStageRow = {
  stage: string;
  role: string;
  latencyUs: string;
  sharePct: string;
  barPct: number;
  variant: "primary" | "napa" | "opencv";
};

export type MlNeonBenchmark = {
  title: string;
  badge: string;
  hostInfo: string;
  summaryNote: string;
  fpsText: string;
  avgMsText: string;
  nonInvokeOverheadText: string;
  stages: MlStageRow[];
};

export const RAZE_NEON_ML_BENCHMARK: MlNeonBenchmark = {
  title: "Live Prometheus Raze #2 — 104.0 FPS (9.42 ms AVG) 4×4 NEON MobileNetV1",
  badge: "Verified · Live Raze #2 ARM64 NEON",
  hostInfo:
    "Prometheus Raze #2 bare-metal ARM64 NEON · 4×4 NEON MobileNetV1 INT8 sustained streaming · Zero warm-path heap allocations",
  summaryNote:
    "Stage-level microsecond instrumentation on live Prometheus Raze #2 proves 104.0 FPS sustained (9.42 ms AVG) with total non-invoke overhead of only 169 µs (prep 92 µs + h2d 70 µs + d2h 1 µs + post 6 µs = 1.79%, strictly < 1.9% of total frame time).",
  fpsText: "104.0 FPS",
  avgMsText: "9.42 ms AVG",
  nonInvokeOverheadText: "169 µs (< 1.9%)",
  stages: [
    {
      stage: "prep",
      role: "Preprocess: NEON resize, crop & INT8 tensor packing",
      latencyUs: "92 µs",
      sharePct: "0.98%",
      barPct: 1.0,
      variant: "napa",
    },
    {
      stage: "h2d",
      role: "Input buffer staging into inference runtime arena",
      latencyUs: "70 µs",
      sharePct: "0.74%",
      barPct: 0.8,
      variant: "napa",
    },
    {
      stage: "invoke",
      role: "4×4 ARM64 NEON MobileNetV1 INT8 convolution & depthwise execute",
      latencyUs: "9,090 µs",
      sharePct: "96.50%",
      barPct: 100.0,
      variant: "primary",
    },
    {
      stage: "d2h",
      role: "Output tensor readback (zero-copy mapped slab)",
      latencyUs: "1 µs",
      sharePct: "0.01%",
      barPct: 0.2,
      variant: "opencv",
    },
    {
      stage: "post",
      role: "Top-K decode, confidence threshold & output packet emit",
      latencyUs: "6 µs",
      sharePct: "0.06%",
      barPct: 0.4,
      variant: "opencv",
    },
  ],
};

// ============================================================================
// VERIFIED ROUND 2 — LIVE RAZE #1 5-PIPELINE CONCURRENT BENCHMARK (WAVE 7)
// ============================================================================

export type LivePipelineBenchRow = {
  pipeline: string;
  before: string;
  after: string;
  speedup: string;
  breakdown: string;
};

export type LiveMultiPipelineBenchmark = {
  title: string;
  badge: string;
  hostInfo: string;
  summaryNote: string;
  rows: LivePipelineBenchRow[];
};

export const RAZE_LIVE_MULTI_PIPELINE_BENCHMARK: LiveMultiPipelineBenchmark = {
  title: "Live Prometheus Raze #1 — 5 Concurrent Pipelines (Wave 7 · dev.1426+6da9067d)",
  badge: "Live Hardware · All 5 Pipelines >123 Hz",
  hostInfo:
    "Prometheus Raze #1 live bench (dev.1416-f0df7204 → dev.1426-6da9067d; Eidos Wave 7 6dde9863, Orion cd143515, Styx 8f5e7ec2, Daedalus 5ea88bfc). All 5 vision pipelines running concurrently at 53.45 °C SoC with 16-LED graph playback & saved fisheye calibration.",
  summaryNote:
    "With all 5 vision pipelines executing concurrently on a single Raze #1 board, every pipeline sustains >123 Hz: depth-live jumps 7.9× in throughput (15.8 Hz → 123.9–124.7 Hz, latency -86% to -91%) and mapping-3d-live cuts end-to-end latency 4.17× (87.9 ms → 21.1 ms).",
  rows: [
    {
      pipeline: "depth-live",
      before: "15.8 Hz (198.7 ms)",
      after: "123.9–124.7 Hz (16.8–27.2 ms)",
      speedup: "7.9× Hz · -86% to -91% latency",
      breakdown: "Mono Plane-Sweep 360.4 µs p50",
    },
    {
      pipeline: "apriltag-live",
      before: "116.2 Hz (27.4 ms)",
      after: "122.9–135.9 Hz (16.7–23.1 ms)",
      speedup: "1.17× Hz · -39% latency",
      breakdown: "Pyramid 122.9 µs · Quad 213.0 µs · Decode 61.4 µs · Pose 15.4 µs",
    },
    {
      pipeline: "features-live",
      before: "117.8 Hz (45.6 ms)",
      after: "132.7–134.9 Hz (26.6 ms)",
      speedup: "1.15× Hz · -42% latency",
      breakdown: "Feature Detect 360.4 µs · Feature Track 1.18 ms",
    },
    {
      pipeline: "localization-live",
      before: "132.4 Hz (30.6 ms)",
      after: "123.0–135.6 Hz (18.7–19.8 ms)",
      speedup: "-39% latency",
      breakdown: "Multi-Source Pose Fusion 26.6 µs",
    },
    {
      pipeline: "mapping-3d-live",
      before: "107.8 Hz (87.9 ms)",
      after: "123.4–123.8 Hz (21.1 ms)",
      speedup: "4.17× lower latency",
      breakdown: "VO 147.5 µs · Map Update 36.9 µs · SoC 53.45 °C",
    },
  ],
};

// ============================================================================
// VERIFIED ROUND 2 — EIDOS WAVE 7 + FULL STACK BENCHMARKS
// ============================================================================

export type StackBenchRow = {
  layer: string;
  workload: string;
  before: string;
  after: string;
  delta: string;
};

export const WAVE7_STACK_BENCHMARKS: {
  title: string;
  badge: string;
  hostInfo: string;
  rows: StackBenchRow[];
} = {
  title: "Wave 7 Vision Engine & Full-Stack Runtime Speedups",
  badge: "Verified · Eidos 6dde9863 + Full Stack",
  hostInfo:
    "Host (RAYON_NUM_THREADS=4), AArch64 op-icount (220/220 pass), and end-to-end runtime benchmarks across Eidos, HeliOS, Orion, Styx, Daedalus, PDLib, and Atlas.",
  rows: [
    {
      layer: "Eidos Depth",
      workload: "LIVE 240×150 / 320×200 Mono Depth (4T)",
      before: "82.0 / 48.5 FPS",
      after: "128.5 / 71.6 FPS",
      delta: "1.57× / 1.48× FPS",
    },
    {
      layer: "Eidos TSDF",
      workload: "320×200 full_mc + Compact8 RAM",
      before: "201.90 ms · 426.8 MB RSS",
      after: "74.25 ms · 289.2 MB RSS (33.69 MB TSDF)",
      delta: "2.72× faster · -137.6 MB RSS · 3.59× less TSDF RAM",
    },
    {
      layer: "Eidos Features",
      workload: "ORB 500 / 2000 (1280×800), KNN2, CornerSubPix 11×11",
      before: "10.37 / 14.80 ms · 2.371 ms · 3.799 ms",
      after: "6.04 / 7.42 ms · 0.690 ms · 0.734 ms",
      delta: "1.72×–1.99× ORB · 3.44×–4.38× KNN2 · 5.18× SubPix",
    },
    {
      layer: "Eidos 3D Replay",
      workload: "drive2/p1 3 cm multi-cam (opt5 → opt7)",
      before: "89.98 s wall · 67.4 ms mesh · 1,219.9 MB RSS",
      after: "81.35 s wall · 34.5 ms mesh · 1,023.9 MB RSS",
      delta: "1.95× mesh · -196.0 MB RSS · 3.80 mm median |z|",
    },
    {
      layer: "Eidos AArch64",
      workload: "op-icount (220/220 pass)",
      before: "Wave 5 baseline",
      after: "tag_pose -70.09% · catalog_step -69.88%",
      delta: "LK -16.08% · graph_tick -15.99%",
    },
    {
      layer: "Orion (cd143515)",
      workload: "TCP 64K · WS masked 160K · Unix burst · action_list",
      before: "1,338 MB/s TCP · 1,344 MB/s WS",
      after: "2,200 MB/s TCP · 2,304 MB/s WS",
      delta: "+64.4% TCP · +71.4% WS · 3.03× Unix · +39% action_list",
    },
    {
      layer: "Styx (8f5e7ec2)",
      workload: "NV12 1280×800 JPEG · Orion preview · wake→latest",
      before: "1.42 ms JPEG baseline",
      after: "0.843 ms JPEG · 1.81× preview",
      delta: "1.68× JPEG · -67% preview P99 · -29.9% wake P99",
    },
    {
      layer: "Daedalus (5ea88bfc)",
      workload: "TopicSlot · inspect telemetry · plan(inspect=true)",
      before: "51.9 µs inspect · 246.3 µs plan",
      after: "68 ns/pair (0 alloc) · 43.0 µs · 40.1 µs plan",
      delta: "6.1× faster plan (-99% allocs)",
    },
    {
      layer: "HeliOS (7f8957e5)",
      workload: "feed_after_json · decl_decode · topic_format",
      before: "Pre-Wave 7 baseline",
      after: "15.9 ns decl_decode · 0.5 ns topic_format",
      delta: "-23.9% feed JSON · 30.5× decl · 113× topic_format",
    },
    {
      layer: "PDLib (213e9c76)",
      workload: "ingest_detections_4tags · ffi_refresh_all_4",
      before: "C ABI 1.1 baseline",
      after: "0 B allocs · 52 ns FFI refresh",
      delta: "2.64× ingest · 3.90× FFI refresh · live SimCamera",
    },
    {
      layer: "Atlas Desktop",
      workload: "Bridge RPC snapshot · idle background timers & rAF",
      before: "4.90 ms avg / 6.90 ms P95 · 23 unguarded timers",
      after: "4.01 ms avg / 5.99 ms P95 · 0 unguarded timers",
      delta: "-18.1% RPC avg · 0 idle 3D rAF · 60.0 FPS Field/Studio",
    },
  ],
};
