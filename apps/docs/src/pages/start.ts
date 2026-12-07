import type { DocPage } from "../types";

export const START_PAGES: DocPage[] = [
  {
    id: "overview",
    section: "start",
    title: "Welcome & Ecosystem Overview",
    lead: "Complete engineering documentation for Prometheus Dynamics hardware (Raze), Atlas, HeliOS, the Eidos vision node library, PDLib SDK, and first-class support for WPILib SystemCore, roboRIO, Prometheus PhotonVision, and Limelight.",
    keywords: ["welcome", "ecosystem", "raze", "atlas", "helios", "pdlib", "systemcore", "roborio", "photonvision", "limelight"],
    sections: [
      {
        id: "ecosystem-showcase",
        heading: "Prometheus Platform & Supported FRC Ecosystem",
        html: `
<p>Prometheus Dynamics builds <strong>Raze</strong>, <strong>HeliOS</strong>, <strong>Atlas</strong>, <strong>Eidos / Daedalus</strong>, and <strong>PDLib</strong> — engineered to integrate cleanly with FIRST's <strong>WPILib SystemCore</strong> (2027), <strong>roboRIO</strong> (2026), USB stereo/UVC cameras, our <strong>Prometheus PhotonVision</strong> fork, and existing <strong>Limelight</strong> units:</p>
<div class="pd-showcase-grid">
  <a class="pd-showcase-card" href="#raze-overview" data-nav-page="raze-overview">
    <img data-media="raze-hero.webp" alt="Prometheus Raze vision camera 3D studio render" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>Prometheus Raze</span><span class="pd-tag">Prometheus Hardware</span></div>
      <div class="pd-showcase-sub">Flagship global-shutter FRC vision camera (5–24 V DC + PoE), 6-axis IMU, 16-LED ring, and A/B HeliOS slots.</div>
    </div>
  </a>
  <a class="pd-showcase-card" href="#atlas-cockpit" data-nav-page="atlas-cockpit">
    <img data-media="ui-devices.webp" alt="Atlas Hardware Manager devices cockpit" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>Atlas Software</span><span class="pd-tag">Desktop + :5800</span></div>
      <div class="pd-showcase-sub">Zero-setup fleet discovery, flashing, calibration, visual pipeline studio, 3D localization, LED Studio &amp; diagnostics.</div>
    </div>
  </a>
  <a class="pd-showcase-card" href="#systemcore-setup" data-nav-page="systemcore-setup">
    <img data-media="systemcore-hero.webp" alt="WPILib SystemCore robot controller 3D render" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>WPILib SystemCore</span><span class="pd-tag">Supported Controller</span></div>
      <div class="pd-showcase-sub">FIRST / WPILib's 2027 controller — first-class Atlas management, local Orion SHM zero-copy transport, and PDLib.</div>
    </div>
  </a>
</div>`,
      },
      {
        id: "ecosystem-topology",
        heading: "How Everything Connects on an FRC Robot",
        html: `<p>All Prometheus boards and services communicate over <strong>Orion</strong> (<code>:9200</code> over Ethernet/USB or local zero-copy shared memory on SystemCore) while bridging automatically to <strong>WPILib NetworkTables 4 (:5810)</strong> and <strong>Elastic / Glass</strong>:</p>`,
        visual: {
          id: "architecture",
          caption: "Figure 1 — Robot network topology connecting WPILib SystemCore, Raze (HeliOS), Orion/NT4, Atlas, and Elastic.",
        },
      },
    ],
  } as DocPage,
  {
    id: "quickstart",
    section: "start",
    title: "10-Minute FRC Quickstart",
    lead: "Go from unboxing a Raze vision camera to feeding live 6-DOF AprilTag measurements into your WPILib SwerveDrivePoseEstimator in ten minutes.",
    keywords: ["quickstart", "setup", "bringup", "first time", "apriltag", "swerve", "checklist"],
    sections: [
      {
        id: "bringup-checklist",
        heading: "Step-by-Step Bring-Up Checklist",
        html: `
<ol class="pd-steps">
  <li><strong>Mount &amp; Power Raze:</strong> Bolt Raze rigidly to aluminum structure and connect <strong>5–24 V DC</strong> (12 V nominal robot battery via PDH/VRM or PoE Ethernet) — or plug USB-C straight into your laptop for bench bring-up.</li>
  <li><strong>Discover in Atlas:</strong> Launch Atlas Desktop (or browse to <code>http://&lt;hostname&gt;.local:5800</code>). Your board appears automatically under <em>Boards &amp; Sensors</em> (or <em>Bootloaders</em> if blank).</li>
  <li><strong>Verify OS &amp; Name the Camera:</strong> Open <em>Orion &amp; NT4</em>, set your FRC team number (e.g. <code>254</code> → <code>10.2.54.2</code>), and assign a role-based hostname like <code>raze-front</code>.</li>
  <li><strong>Lock Manual Shutter Exposure:</strong> In <a href="#atlas-cameras" data-nav-page="atlas-cameras">Camera Controls</a>, switch Auto-Exposure OFF and set exposure to <code>800–2000 µs</code> with analog gain <code>3–8 dB</code> so tags never blur while spinning.</li>
  <li><strong>Calibrate Intrinsics &amp; Extrinsic Mount:</strong> Capture 15–25 ChArUco views in <a href="#atlas-calibration" data-nav-page="atlas-calibration">Intrinsic Calibration</a> (RMS &lt; 0.35 px) and enter your FLU mount offset in <a href="#atlas-mounting-solve" data-nav-page="atlas-mounting-solve">Extrinsic Mounting</a>.</li>
  <li><strong>Deploy <code>apriltag-live</code> &amp; Add PDLib:</strong> Select the <code>apriltag-live</code> preset in <a href="#atlas-pipelines" data-nav-page="atlas-pipelines">Pipelines Studio</a>, confirm live 3D tracking in <a href="#atlas-localization" data-nav-page="atlas-localization">3D Localization</a>, and drop <a href="#pdlib-install" data-nav-page="pdlib-install">PDLib</a> into your robot project.</li>
</ol>`,
        media: [
          {
            file: "ui-localization-field.webp",
            alt: "Atlas 3D Localization Field Space",
            caption: "Confirm smooth 6-DOF robot tracking and AprilTag sightlines in Atlas 3D Localization before driving.",
            badge: "3D Localization",
          },
        ],
      },
    ],
  },
  {
    id: "architecture",
    section: "start",
    title: "Platform Architecture",
    lead: "Clear separation of responsibilities across Lemnos, Styx, Daedalus, Eidos, Orion, HeliOS, Atlas, and PDLib.",
    keywords: ["architecture", "lemnos", "styx", "daedalus", "eidos", "orion", "helios", "atlas", "pdlib"],
    sections: [
      {
        id: "component-matrix",
        heading: "Core Software Components",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Component</th><th>Role &amp; Architectural Responsibility</th></tr></thead>
    <tbody>
      <tr><td><strong>Lemnos (<code>lemnosd</code>)</strong></td><td>Board hardware kernel: manages the integrated 6-axis IMU, 3-axis magnetometer, voltage/current monitor, 16-LED ring 5-layer priority stack, thermal sensors, and A/B slot watchdog health.</td></tr>
      <tr><td><strong>Styx</strong></td><td>Low-latency camera capture &amp; ISP daemon driving Raze's global-shutter sensor, hot-plug USB UVC/stereo cameras, external HTTP MJPEG ingestion, and synchronized MCAP recording (<code>styx-record</code>).</td></tr>
      <tr><td><strong>Daedalus (<code>daedalusd</code>)</strong></td><td>Zero-allocation steady-state vision graph runtime supporting hot pipeline swaps, typed port validation, per-node microsecond timing heatmaps, and custom <code>&lt;resource&gt;.outputs</code> publishing.</td></tr>
      <tr><td><strong>Eidos</strong></td><td>Comprehensive built-in CV &amp; robotics node library: color/pixel ops, thresholding, blurring/denoising, edges/features, morphology, contours, AprilTag/ArUco, PnP/calibration, stereo depth, dense 3D mapping, optical flow, and multi-pose fusion.</td></tr>
      <tr><td><strong>Orion</strong></td><td>Zero-config typed transport (<code>:9200</code> over Ethernet/USB and local POSIX SHM <code>/run/orion/orion.sock</code> on SystemCore) carrying actions, low-latency telemetry topics, OTA images, and NT4 bridging.</td></tr>
      <tr><td><strong>HeliOS</strong></td><td>Immutable dual-slot (A/B) Linux robotics OS packaging Lemnos, Styx, Daedalus, Eidos, Orion, and the On-Board Atlas Web UI (<code>:5800</code>) with hardware watchdog auto-rollback.</td></tr>
      <tr><td><strong>Atlas</strong></td><td>Cross-platform desktop app, CLI (<code>atlas</code>), and on-board web cockpit for fleet discovery, USB/OTA flashing, calibration, pipeline editing, 3D localization, LED Studio, and 1-click diagnostics export.</td></tr>
      <tr><td><strong>PDLib</strong></td><td>Pure Rust core feeding flat C11, C++20, Java, and Python bindings with zero <code>connect()</code> ceremony, chainable per-signal <code>.refresh()</code>, freshness guards, and pure SI + FLU geometry.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "data-plane",
        heading: "Zero-Blocking Data Plane",
        html: `<p>Every layer is architected so slow cables, unplugged cameras, or rebooting boards never block robot loops or freeze the Atlas interface. Signals update atomically on background threads and carry monotonic sequence numbers and FPGA-synchronized timestamps.</p>`,
        visual: {
          id: "pdlibLifecycle",
          caption: "Figure 2 — Lock-free background Orion reception feeding deterministic 50–250 Hz robot loops.",
        },
      },
    ],
  },
  {
    id: "coordinates-flu",
    section: "start",
    title: "Coordinate Systems & Conventions (WPILib FLU)",
    lead: "Pure SI units (meters, radians, seconds) and WPILib right-handed FLU axes across CAD, Atlas 3D, HeliOS solvers, and PDLib.",
    keywords: ["flu", "coordinates", "axes", "roll", "pitch", "yaw", "right hand rule", "si units", "quaternion", "transform"],
    sections: [
      {
        id: "flu-rules",
        heading: "Right-Handed FLU Axes & Rotation Signs",
        html: `
<p>Every Prometheus tool and API uses standard WPILib / FRC <strong>FLU (Forward-Left-Up)</strong> coordinates and pure SI units:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Axis / Angle</th><th>Direction / Sign</th><th>Common FRC Example</th></tr></thead>
    <tbody>
      <tr><td><strong>+X (Forward)</strong></td><td>Toward front bumper / intake</td><td>Front camera at <code>tx = +0.28 m</code>; rear camera at <code>tx = -0.26 m</code></td></tr>
      <tr><td><strong>+Y (Left)</strong></td><td>Toward robot's left side facing forward</td><td>Left swerve module corner at <code>ty = +0.30 m</code>; right side is negative</td></tr>
      <tr><td><strong>+Z (Up)</strong></td><td>Vertically upward from carpet (<code>z = 0</code>)</td><td>Camera mounted 36 cm off carpet: <code>tz = +0.36 m</code></td></tr>
      <tr><td><strong>+Roll (about +X)</strong></td><td>Right side tilts down</td><td>Upside-down inverted mount: <code>roll = 180°</code> (<code>π rad</code>)</td></tr>
      <tr><td><strong>+Pitch (about +Y)</strong></td><td>Camera nose tilts <strong>downward</strong></td><td>Upward-tilted 20° AprilTag camera has <strong><code>pitch = -20°</code></strong></td></tr>
      <tr><td><strong>+Yaw (about +Z)</strong></td><td>Rotates counter-clockwise (left)</td><td>Rear-facing camera: <code>yaw = 180°</code>; left-facing: <code>yaw = +90°</code></td></tr>
    </tbody>
  </table>
</div>`,
        visual: {
          id: "fluCoordinates",
          caption: "Figure 3 — Robot FLU axes, camera mount extrinsic vector, and Tag → Robot → Field transform chain.",
        },
      },
    ],
  },
  {
    id: "benchmarks",
    section: "start",
    title: "Vision Benchmarks Catalog (Eidos vs OpenCV)",
    lead: "Verified, reproducible 320p–4K apples-to-apples throughput, tail latency (AVG/P99), and Peak RSS benchmarks running Eidos vs OpenCV 4.13.0 on identical dumped frames.",
    keywords: ["benchmarks", "fps", "latency", "p99", "opencv", "4k", "apriltag", "stereo", "sgbm", "slam", "rss", "speedup", "performance"],
    sections: [
      {
        id: "bench-methodology",
        heading: "Methodology & Test Environment",
        html: `
<p>Every number below is measured directly by Eidos's deterministic <code>vision_benchmark_catalog</code> binary and companion <code>bench-vision-opencv-compare.py</code> harness on the <strong>exact same exported PNG frames</strong> (4 AprilTag <code>36h11</code> targets per frame, <strong>100% 4.0/4.0 tag recall</strong> for both engines):</p>
<ul>
  <li><strong>Reference Host:</strong> <code>x86_64 Linux</code> · <code>AMD Ryzen 9 5900XT 16-Core</code> · single-thread (<code>1T</code>) comparison shown to isolate algorithmic efficiency without thread-pool variance.</li>
  <li><strong>Engines Compared:</strong> Eidos release build (<code>cf163915</code>, zero-alloc steady-state pipeline) vs. OpenCV <code>4.13.0</code> (<code>cv2.aruco.ArucoDetector</code> <code>DICT_APRILTAG_36h11</code>, IPPE-Square pose, and <code>cv2.StereoSGBM</code>).</li>
  <li><strong>Metrics Reported:</strong> Mean FPS, AVG &amp; P99 frame latency in milliseconds (never cherry-picked minimums), and process Peak RSS (<code>VmHWM</code> MiB).</li>
</ul>
<div class="pd-callout"><strong>On-Board Hardware Benchmarks:</strong> Verified Raze ARM64 on-hardware and Prometheus PhotonVision A/B comparison tables will populate alongside this x86_64 reference catalog in the upcoming live bench run.</div>`,
      },
      {
        id: "bench-apriltag-bars",
        heading: "AprilTag 36h11 Speedup Highlights (320p → 4K, 1T)",
        html: `
<div class="pd-bench-bars">
  <div class="pd-bench-row">
    <div class="pd-bench-hdr"><span>320 × 240 (QVGA)</span><span class="pd-bench-speedup">14.6× Full · 18.2× Tracked</span></div>
    <div class="pd-bench-track"><span>Eidos Tracked</span><div class="pd-bench-bar-bg"><div class="pd-bench-bar" style="width:100%"></div></div><span class="pd-bench-val">9,291 FPS</span></div>
    <div class="pd-bench-track"><span>OpenCV 4.13</span><div class="pd-bench-bar-bg"><div class="pd-bench-bar alt" style="width:5.5%"></div></div><span class="pd-bench-val">508 FPS</span></div>
  </div>
  <div class="pd-bench-row">
    <div class="pd-bench-hdr"><span>1280 × 800 (Raze Native)</span><span class="pd-bench-speedup">17.9× Full · 17.0× Tracked</span></div>
    <div class="pd-bench-track"><span>Eidos Full</span><div class="pd-bench-bar-bg"><div class="pd-bench-bar" style="width:100%"></div></div><span class="pd-bench-val">2,612 FPS</span></div>
    <div class="pd-bench-track"><span>OpenCV 4.13</span><div class="pd-bench-bar-bg"><div class="pd-bench-bar alt" style="width:5.6%"></div></div><span class="pd-bench-val">146 FPS</span></div>
  </div>
  <div class="pd-bench-row">
    <div class="pd-bench-hdr"><span>1920 × 1080 (1080p)</span><span class="pd-bench-speedup">19.9× Full · 20.3× Tracked</span></div>
    <div class="pd-bench-track"><span>Eidos Tracked</span><div class="pd-bench-bar-bg"><div class="pd-bench-bar" style="width:100%"></div></div><span class="pd-bench-val">1,937 FPS</span></div>
    <div class="pd-bench-track"><span>OpenCV 4.13</span><div class="pd-bench-bar-bg"><div class="pd-bench-bar alt" style="width:4.9%"></div></div><span class="pd-bench-val">96 FPS</span></div>
  </div>
  <div class="pd-bench-row">
    <div class="pd-bench-hdr"><span>3840 × 2160 (4K UHD)</span><span class="pd-bench-speedup">29.5× Full · 30.3× Tracked</span></div>
    <div class="pd-bench-track"><span>Eidos Tracked</span><div class="pd-bench-bar-bg"><div class="pd-bench-bar" style="width:100%"></div></div><span class="pd-bench-val">851 FPS</span></div>
    <div class="pd-bench-track"><span>OpenCV 4.13</span><div class="pd-bench-bar-bg"><div class="pd-bench-bar alt" style="width:3.3%"></div></div><span class="pd-bench-val">28 FPS</span></div>
  </div>
</div>`,
      },
      {
        id: "bench-resolution-table",
        heading: "Full 320p → 4K AprilTag 36h11 Resolution Ladder (1T)",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>Resolution</th>
        <th>Eidos Full AVG / P99 (FPS)</th>
        <th>Eidos Tracked AVG / P99 (FPS)</th>
        <th>OpenCV 4.13 AVG / P99 (FPS)</th>
        <th>Speedup</th>
        <th>Peak RSS (Eidos vs OpenCV)</th>
      </tr>
    </thead>
    <tbody>
      <tr><td><code>320 × 240</code></td><td><code>0.14 / 0.20 ms</code> (<strong>7,385</strong>)</td><td><code>0.11 / 0.16 ms</code> (<strong>9,291</strong>)</td><td><code>1.97 / 2.11 ms</code> (508)</td><td><strong>14.6× – 18.2×</strong></td><td><code>9.6</code> vs <code>193.9 MiB</code></td></tr>
      <tr><td><code>640 × 480</code></td><td><code>0.20 / 0.31 ms</code> (<strong>4,896</strong>)</td><td><code>0.22 / 0.31 ms</code> (<strong>4,612</strong>)</td><td><code>4.24 / 5.53 ms</code> (236)</td><td><strong>20.8× – 19.5×</strong></td><td><code>27.4</code> vs <code>204.3 MiB</code></td></tr>
      <tr><td><code>1280 × 720</code></td><td><code>0.34 / 0.44 ms</code> (<strong>2,959</strong>)</td><td><code>0.38 / 0.53 ms</code> (<strong>2,617</strong>)</td><td><code>6.33 / 7.30 ms</code> (158)</td><td><strong>18.7× – 16.6×</strong></td><td><code>65.7</code> vs <code>228.1 MiB</code></td></tr>
      <tr><td><code>1280 × 800</code></td><td><code>0.38 / 0.60 ms</code> (<strong>2,612</strong>)</td><td><code>0.40 / 0.70 ms</code> (<strong>2,491</strong>)</td><td><code>6.83 / 8.59 ms</code> (146)</td><td><strong>17.9× – 17.0×</strong></td><td><code>71.7</code> vs <code>235.6 MiB</code></td></tr>
      <tr><td><code>1920 × 1080</code></td><td><code>0.52 / 0.74 ms</code> (<strong>1,905</strong>)</td><td><code>0.52 / 0.71 ms</code> (<strong>1,937</strong>)</td><td><code>10.46 / 12.90 ms</code> (96)</td><td><strong>19.9× – 20.3×</strong></td><td><code>135.8</code> vs <code>267.4 MiB</code></td></tr>
      <tr><td><code>3840 × 2160</code></td><td><code>1.21 / 1.57 ms</code> (<strong>829</strong>)</td><td><code>1.18 / 1.73 ms</code> (<strong>851</strong>)</td><td><code>35.65 / 40.63 ms</code> (28)</td><td><strong>29.5× – 30.3×</strong></td><td><code>201.7</code> vs <code>316.8 MiB</code></td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "bench-pose-stereo-slam",
        heading: "6-DOF Pose, Stereo SGBM & Live 3D Mapping (1T)",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Workload</th><th>Resolution</th><th>Eidos AVG / P99 (FPS)</th><th>OpenCV 4.13 (FPS)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td><strong>Tracked + 6-DOF IPPE Pose</strong></td><td><code>1280 × 800</code></td><td><code>0.46 / 0.67 ms</code> (<strong>2,164 FPS</strong>)</td><td><code>6.69 ms</code> (149.5 FPS)</td><td>100% pose lock · <strong>14.5× faster</strong></td></tr>
      <tr><td><strong>Tracked + 6-DOF IPPE Pose</strong></td><td><code>3840 × 2160</code> (4K)</td><td><code>1.23 / 1.95 ms</code> (<strong>812.8 FPS</strong>)</td><td><code>36.72 ms</code> (27.2 FPS)</td><td>100% pose lock · <strong>29.9× faster</strong></td></tr>
      <tr><td><strong>Stereo SGBM (64 disp, b=5)</strong></td><td><code>320 × 240</code></td><td><code>7.14 / 8.30 ms</code> (<strong>140.1 FPS</strong>)</td><td><code>7.61 ms</code> (131.4 FPS)</td><td>79% valid disparity · <code>13.8 MiB</code> RSS</td></tr>
      <tr><td><strong>Stereo SGBM (64 disp, b=5)</strong></td><td><code>640 × 480</code></td><td><code>33.03 / 38.18 ms</code> (<strong>30.3 FPS</strong>)</td><td><code>34.54 ms</code> (28.9 FPS)</td><td>88% valid disparity · <code>14.0 MiB</code> RSS</td></tr>
      <tr><td><strong>Live 3D Mapping (SLAM)</strong></td><td><code>640 × 400</code></td><td><code>1.47 / 1.80 ms</code> (<strong>682.6 FPS</strong>)</td><td>—</td><td><code>28.7 MiB</code> steady RSS</td></tr>
      <tr><td><strong>Live 3D Mapping (SLAM)</strong></td><td><code>640 × 480</code></td><td><code>1.47 / 1.97 ms</code> (<strong>678.5 FPS</strong>)</td><td>—</td><td><code>33.2 MiB</code> steady RSS</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Reproduce Benchmarks Locally",
          tabs: [
            {
              lang: "bash",
              label: "Run Catalog + OpenCV Compare",
              code: `# 1. Build and run Eidos benchmark catalog, dumping exact test frames
cargo run --release -p eidos-benches --bin vision_benchmark_catalog -- \\
  --dump-frames ./bench-frames \\
  --json ./bench-frames/eidos.json

# 2. Run OpenCV 4.13.0 on the exact same frames from the Eidos repo checkout
(cd scripts && python3 bench-vision-opencv-compare.py \\
  --frames-dir ../bench-frames \\
  --eidos-json ../bench-frames/eidos.json \\
  --markdown ../bench-frames/compare.md)`,
            },
          ],
        },
      },
    ],
  },
];
