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

export type BenchTargetProfile = {
  id: BenchTargetId;
  label: string;
  shortLabel: string;
  badge: string;
  hostInfo: string;
  statusNote: string;
  highlights: BenchHighlight[];
  apriltagRows: BenchAprilTagRow[];
  workloadRows: BenchWorkloadRow[];
};

export const BENCHMARK_TARGETS: BenchTargetProfile[] = [
  {
    id: "raze",
    label: "Prometheus Raze (Bare-Metal ARM64 NEON)",
    shortLabel: "Raze",
    badge: "Verified · Bare-Metal Hardware",
    hostInfo:
      "Prometheus Raze (quad-core 64-bit ARM64 NEON, HeliOS) · Eidos e175f00a vs NAPA v0.6.2 (a9311ea) on identical 4-tag synthetic PGM frames · 100.0% (4.0/4) recall across all resolutions",
    statusNote:
      "100% verified bare-metal Prometheus Raze measurements reporting AVG & P99 frame latencies (never cherry-picked minimums), CPU %, and Peak RSS (VmHWM). Every resolution achieves 100.0% (4.00/4) tag recall on both Eidos and NAPA.",
    highlights: [
      {
        resolution: "320 × 240 (QVGA · 1T)",
        speedup: "1.68× vs NAPA-22 · 2.28× vs NAPA-16",
        engines: [
          { label: "Eidos Tracked", fpsText: "5,464.9 FPS (0.18 ms)", pct: 100, variant: "primary" },
          { label: "Eidos Full", fpsText: "3,922.2 FPS (0.25 ms)", pct: 71.8, variant: "primary" },
          { label: "NAPA v0.6.2 px=22", fpsText: "3,254.8 FPS (0.31 ms)", pct: 59.6, variant: "napa" },
          { label: "NAPA v0.6.2 px=16", fpsText: "2,392.3 FPS (0.42 ms)", pct: 43.8, variant: "opencv" },
        ],
      },
      {
        resolution: "1280 × 800 (Raze Native · 1T)",
        speedup: "1.19× vs NAPA-22 · 2.89× vs NAPA-16",
        engines: [
          { label: "Eidos Full", fpsText: "1,439.6 FPS (0.69 ms)", pct: 100, variant: "primary" },
          { label: "Eidos + 6-DOF Pose", fpsText: "1,201.5 FPS (0.83 ms)", pct: 83.5, variant: "primary" },
          { label: "NAPA v0.6.2 px=22", fpsText: "1,210.4 FPS (0.83 ms)", pct: 84.1, variant: "napa" },
          { label: "NAPA v0.6.2 px=16", fpsText: "497.4 FPS (2.01 ms)", pct: 34.6, variant: "opencv" },
        ],
      },
      {
        resolution: "1920 × 1080 (1080p · 1T)",
        speedup: "1.19× vs NAPA-22 · 3.14× vs NAPA-16",
        engines: [
          { label: "Eidos Full", fpsText: "962.3 FPS (1.04 ms)", pct: 100, variant: "primary" },
          { label: "Eidos + 6-DOF Pose", fpsText: "863.6 FPS (1.16 ms)", pct: 89.7, variant: "primary" },
          { label: "NAPA v0.6.2 px=22", fpsText: "811.2 FPS (1.23 ms)", pct: 84.3, variant: "napa" },
          { label: "NAPA v0.6.2 px=16", fpsText: "306.1 FPS (3.27 ms)", pct: 31.8, variant: "opencv" },
        ],
      },
      {
        resolution: "3840 × 2160 (4K UHD · 1T)",
        speedup: "1.21× vs NAPA-22 · 3.20× vs NAPA-16",
        engines: [
          { label: "Eidos Full (1T)", fpsText: "362.6 FPS (2.76 ms)", pct: 100, variant: "primary" },
          { label: "Eidos + Pose (1T)", fpsText: "317.4 FPS (3.15 ms)", pct: 87.5, variant: "primary" },
          { label: "NAPA v0.6.2 px=22", fpsText: "300.4 FPS (3.33 ms)", pct: 82.8, variant: "napa" },
          { label: "NAPA v0.6.2 px=16", fpsText: "113.3 FPS (8.82 ms)", pct: 31.2, variant: "opencv" },
        ],
      },
      {
        resolution: "3840 × 2160 (4K UHD · 4T)",
        speedup: "1.63× vs NAPA-22 · 3.07× vs NAPA-16",
        engines: [
          { label: "Eidos Full (4T)", fpsText: "525.1 FPS (1.90 ms)", pct: 100, variant: "primary" },
          { label: "NAPA v0.6.2 px=22", fpsText: "323.1 FPS (3.09 ms)", pct: 61.5, variant: "napa" },
          { label: "NAPA v0.6.2 px=16", fpsText: "171.1 FPS (5.84 ms)", pct: 32.6, variant: "opencv" },
        ],
      },
    ],
    apriltagRows: [
      {
        resolution: "320 × 240 (1T)",
        eidosFull: "0.25 / 0.28 ms (3,922.2)",
        eidosTracked: "0.18 / 0.20 ms (5,464.9)",
        napa: "px=22: 0.31 / 0.44 ms (3,254.8) · px=16: 0.42 / 0.53 ms (2,392.3)",
        opencv: "—",
        speedup: "1.68× / 2.28×",
        peakRss: "7.4 vs 3.1 MiB",
      },
      {
        resolution: "640 × 480 (1T)",
        eidosFull: "0.37 / 0.39 ms (2,734.9)",
        eidosTracked: "0.38 / 0.41 ms (2,649.6)",
        napa: "px=22: 0.50 / 0.61 ms (2,017.2) · px=16: 0.77 / 0.89 ms (1,299.9)",
        opencv: "—",
        speedup: "1.36× / 2.10×",
        peakRss: "21.9 vs 10.4 MiB",
      },
      {
        resolution: "1280 × 800 (1T)",
        eidosFull: "0.69 / 0.73 ms (1,439.6)",
        eidosTracked: "0.74 / 0.81 ms (1,360.3)",
        napa: "px=22: 0.83 / 1.00 ms (1,210.4) · px=16: 2.01 / 2.16 ms (497.4)",
        opencv: "—",
        speedup: "1.19× / 2.89×",
        peakRss: "65.6 vs 32.4 MiB",
      },
      {
        resolution: "1920 × 1080 (1T)",
        eidosFull: "1.04 / 1.08 ms (962.3)",
        eidosTracked: "1.06 / 1.21 ms (946.6)",
        napa: "px=22: 1.23 / 1.36 ms (811.2) · px=16: 3.27 / 3.39 ms (306.1)",
        opencv: "—",
        speedup: "1.19× / 3.14×",
        peakRss: "129.7 vs 64.8 MiB",
      },
      {
        resolution: "3840 × 2160 (1T)",
        eidosFull: "2.76 / 2.84 ms (362.6)",
        eidosTracked: "3.01 / 3.21 ms (332.7)",
        napa: "px=22: 3.33 / 3.50 ms (300.4) · px=16: 8.82 / 9.16 ms (113.3)",
        opencv: "—",
        speedup: "1.21× / 3.20×",
        peakRss: "256.6 vs 98.2 MiB",
      },
      {
        resolution: "3840 × 2160 (4T)",
        eidosFull: "1.90 / 2.46 ms (525.1 · 310% CPU)",
        eidosTracked: "3.03 / 3.49 ms (330.1)",
        napa: "px=22: 3.09 / 3.44 ms (323.1 · 239% CPU) · px=16: 5.84 / 6.16 ms (171.1)",
        opencv: "—",
        speedup: "1.63× / 3.07×",
        peakRss: "259.2 vs 98.9 MiB",
      },
    ],
    workloadRows: [
      {
        workload: "Tracked + 6-DOF IPPE Pose (1T)",
        resolution: "320 × 240",
        eidos: "0.29 / 0.31 ms (3,485.8 FPS)",
        napa: "— (2D quad only)",
        opencv: "—",
        notes: "100% pose lock · 7.5 MiB RSS",
      },
      {
        workload: "Tracked + 6-DOF IPPE Pose (1T)",
        resolution: "640 × 480",
        eidos: "0.48 / 0.52 ms (2,094.7 FPS)",
        napa: "— (2D quad only)",
        opencv: "—",
        notes: "100% pose lock · 22.1 MiB RSS",
      },
      {
        workload: "Tracked + 6-DOF IPPE Pose (1T)",
        resolution: "1280 × 800",
        eidos: "0.83 / 0.91 ms (1,201.5 FPS)",
        napa: "— (2D quad only)",
        opencv: "—",
        notes: "100% pose lock · 10× headroom over 120 FPS sensor",
      },
      {
        workload: "Tracked + 6-DOF IPPE Pose (1T)",
        resolution: "1920 × 1080",
        eidos: "1.16 / 1.30 ms (863.6 FPS)",
        napa: "— (2D quad only)",
        opencv: "—",
        notes: "100% pose lock · 130.4 MiB RSS",
      },
      {
        workload: "Tracked + 6-DOF IPPE Pose (1T)",
        resolution: "3840 × 2160 (4K)",
        eidos: "3.15 / 3.43 ms (317.4 FPS)",
        napa: "— (2D quad only)",
        opencv: "—",
        notes: "100% pose lock on 4K ARM64 NEON",
      },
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
