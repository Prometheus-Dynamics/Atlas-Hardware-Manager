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
    id: "x86-ref",
    label: "x86_64 Reference (Ryzen 9 5900XT)",
    shortLabel: "x86_64 Reference",
    badge: "Verified · 1T Reproducible",
    hostInfo: "x86_64 Linux · AMD Ryzen 9 5900XT 16-Core · 1T pinned comparison on identical dumped PNG frames (4× AprilTag 36h11, 100% 4.0/4.0 recall)",
    statusNote:
      "Eidos vs. OpenCV 4.13.0 verified apples-to-apples on identical exported frames (commit cf163915). NAPA (zwatx/NAPA) column is wired into this same multi-engine schema so side-by-side NAPA runs drop straight into the table without schema changes.",
    highlights: [
      {
        resolution: "320 × 240 (QVGA)",
        speedup: "14.6× Full · 18.2× Tracked vs OpenCV",
        engines: [
          { label: "Eidos Tracked", fpsText: "9,291 FPS", pct: 100, variant: "primary" },
          { label: "Eidos Full", fpsText: "7,385 FPS", pct: 79.5, variant: "primary" },
          { label: "OpenCV 4.13", fpsText: "508 FPS", pct: 5.5, variant: "opencv" },
        ],
      },
      {
        resolution: "1280 × 800 (Raze Native)",
        speedup: "17.9× Full · 17.0× Tracked vs OpenCV",
        engines: [
          { label: "Eidos Full", fpsText: "2,612 FPS", pct: 100, variant: "primary" },
          { label: "Eidos Tracked", fpsText: "2,491 FPS", pct: 95.4, variant: "primary" },
          { label: "OpenCV 4.13", fpsText: "146 FPS", pct: 5.6, variant: "opencv" },
        ],
      },
      {
        resolution: "1920 × 1080 (1080p)",
        speedup: "19.9× Full · 20.3× Tracked vs OpenCV",
        engines: [
          { label: "Eidos Tracked", fpsText: "1,937 FPS", pct: 100, variant: "primary" },
          { label: "Eidos Full", fpsText: "1,905 FPS", pct: 98.3, variant: "primary" },
          { label: "OpenCV 4.13", fpsText: "96 FPS", pct: 4.9, variant: "opencv" },
        ],
      },
      {
        resolution: "3840 × 2160 (4K UHD)",
        speedup: "29.5× Full · 30.3× Tracked vs OpenCV",
        engines: [
          { label: "Eidos Tracked", fpsText: "851 FPS", pct: 100, variant: "primary" },
          { label: "Eidos Full", fpsText: "829 FPS", pct: 97.4, variant: "primary" },
          { label: "OpenCV 4.13", fpsText: "28 FPS", pct: 3.3, variant: "opencv" },
        ],
      },
    ],
    apriltagRows: [
      {
        resolution: "320 × 240",
        eidosFull: "0.14 / 0.20 ms (7,385)",
        eidosTracked: "0.11 / 0.16 ms (9,291)",
        napa: "Queued (same PNG set)",
        opencv: "1.97 / 2.11 ms (508)",
        speedup: "14.6× – 18.2×",
        peakRss: "9.6 vs 193.9 MiB",
      },
      {
        resolution: "640 × 480",
        eidosFull: "0.20 / 0.31 ms (4,896)",
        eidosTracked: "0.22 / 0.31 ms (4,612)",
        napa: "Queued (same PNG set)",
        opencv: "4.24 / 5.53 ms (236)",
        speedup: "20.8× – 19.5×",
        peakRss: "27.4 vs 204.3 MiB",
      },
      {
        resolution: "1280 × 720",
        eidosFull: "0.34 / 0.44 ms (2,959)",
        eidosTracked: "0.38 / 0.53 ms (2,617)",
        napa: "Queued (same PNG set)",
        opencv: "6.33 / 7.30 ms (158)",
        speedup: "18.7× – 16.6×",
        peakRss: "65.7 vs 228.1 MiB",
      },
      {
        resolution: "1280 × 800",
        eidosFull: "0.38 / 0.60 ms (2,612)",
        eidosTracked: "0.40 / 0.70 ms (2,491)",
        napa: "Queued (same PNG set)",
        opencv: "6.83 / 8.59 ms (146)",
        speedup: "17.9× – 17.0×",
        peakRss: "71.7 vs 235.6 MiB",
      },
      {
        resolution: "1920 × 1080",
        eidosFull: "0.52 / 0.74 ms (1,905)",
        eidosTracked: "0.52 / 0.71 ms (1,937)",
        napa: "Queued (same PNG set)",
        opencv: "10.46 / 12.90 ms (96)",
        speedup: "19.9× – 20.3×",
        peakRss: "135.8 vs 267.4 MiB",
      },
      {
        resolution: "3840 × 2160",
        eidosFull: "1.21 / 1.57 ms (829)",
        eidosTracked: "1.18 / 1.73 ms (851)",
        napa: "Queued (same PNG set)",
        opencv: "35.65 / 40.63 ms (28)",
        speedup: "29.5× – 30.3×",
        peakRss: "201.7 vs 316.8 MiB",
      },
    ],
    workloadRows: [
      {
        workload: "Tracked + 6-DOF IPPE Pose",
        resolution: "1280 × 800",
        eidos: "0.46 / 0.67 ms (2,164 FPS)",
        napa: "Queued (same PNG set)",
        opencv: "6.69 ms (149.5 FPS)",
        notes: "100% pose lock · 14.5× faster than OpenCV",
      },
      {
        workload: "Tracked + 6-DOF IPPE Pose",
        resolution: "3840 × 2160 (4K)",
        eidos: "1.23 / 1.95 ms (812.8 FPS)",
        napa: "Queued (same PNG set)",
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
  {
    id: "raze",
    label: "Prometheus Raze (On-Board ARM64)",
    shortLabel: "Raze",
    badge: "On-Board Target · Live Bench Ready",
    hostInfo:
      "Prometheus Raze (quad-core 64-bit ARM vision processor, HeliOS release image) · Same dumped PNG corpus across Eidos, NAPA (zwatx/NAPA), and OpenCV 4.13",
    statusNote:
      "On-board Raze bench suite comparing Eidos vs. NAPA (zwatx/NAPA) vs. OpenCV 4.13.0 on identical frames (recording FPS, AVG/P50/P90/P99/MAX ms, Peak RSS, CPU %, and tag recall) is scheduled on the live bench rig. Future Prometheus hardware targets drop into this same Hardware Target Switcher.",
    highlights: [
      {
        resolution: "1280 × 800 (Raze Native Global Shutter)",
        speedup: "Sensor Ceiling: 120 FPS (8.33 ms frame budget)",
        engines: [
          { label: "Eidos (HeliOS)", fpsText: "Target: ≥ 120 FPS (bench capture queued)", pct: 100, variant: "primary" },
          { label: "NAPA (zwatx/NAPA)", fpsText: "Side-by-side bench capture queued", pct: 65, variant: "napa" },
          { label: "OpenCV 4.13", fpsText: "Baseline capture queued", pct: 22, variant: "opencv" },
        ],
      },
    ],
    apriltagRows: [
      {
        resolution: "320 × 240",
        eidosFull: "Pending Raze capture",
        eidosTracked: "Pending Raze capture",
        napa: "Pending Raze capture",
        opencv: "Pending Raze capture",
        speedup: "—",
        peakRss: "—",
      },
      {
        resolution: "640 × 480",
        eidosFull: "Pending Raze capture",
        eidosTracked: "Pending Raze capture",
        napa: "Pending Raze capture",
        opencv: "Pending Raze capture",
        speedup: "—",
        peakRss: "—",
      },
      {
        resolution: "1280 × 720",
        eidosFull: "Pending Raze capture",
        eidosTracked: "Pending Raze capture",
        napa: "Pending Raze capture",
        opencv: "Pending Raze capture",
        speedup: "—",
        peakRss: "—",
      },
      {
        resolution: "1280 × 800 (Native)",
        eidosFull: "Pending Raze capture",
        eidosTracked: "Pending Raze capture",
        napa: "Pending Raze capture",
        opencv: "Pending Raze capture",
        speedup: "—",
        peakRss: "—",
      },
      {
        resolution: "1920 × 1080",
        eidosFull: "Pending Raze capture",
        eidosTracked: "Pending Raze capture",
        napa: "Pending Raze capture",
        opencv: "Pending Raze capture",
        speedup: "—",
        peakRss: "—",
      },
    ],
    workloadRows: [
      {
        workload: "Tracked + 6-DOF IPPE Pose",
        resolution: "1280 × 800",
        eidos: "Pending Raze capture",
        napa: "Pending Raze capture",
        opencv: "Pending Raze capture",
        notes: "Measured under sustained 120 s thermal load with Vitals logging",
      },
      {
        workload: "Stereo SGBM (64 disp, b=5)",
        resolution: "640 × 480",
        eidos: "Pending Raze capture",
        napa: "N/A (AprilTag only)",
        opencv: "Pending Raze capture",
        notes: "Disparity + metric Depth Overlay streaming over Orion",
      },
      {
        workload: "YOLOv8n INT8 Object Detect",
        resolution: "640 × 640",
        eidos: "Pending Raze capture",
        napa: "N/A",
        opencv: "—",
        notes: "Measured on CPU (NEON) and Edge TPU NPU (/dev/apex_0)",
      },
      {
        workload: "Live 3D Mapping (SLAM)",
        resolution: "640 × 400",
        eidos: "Pending Raze capture",
        napa: "N/A",
        opencv: "—",
        notes: "Steady-state RSS & CPU % telemetry",
      },
    ],
  },
];
