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
    lead: "Complete end-to-end Hardware + Software workflow — from unboxing Raze, inner mounting holes, power & flashing, through shutter lock, ChArUco calibration, Pipelines, Camera POV, Depth Overlay, and live PDLib swerve fusion.",
    keywords: ["quickstart", "setup", "bringup", "first time", "apriltag", "swerve", "checklist", "end to end", "troubleshooting"],
    sections: [
      {
        id: "bringup-checklist",
        heading: "End-to-End Hardware → Software Bring-Up Workflow",
        html: `
<ol class="pd-steps">
  <li><strong>Mount Using ONLY the 4 Innermost Holes:</strong> Bolt Raze to rigid aluminum structure using exclusively the <strong>4 innermost rear threaded holes</strong> (never touch the 4 outermost case assembly screws — see <a href="#raze-mounting" data-nav-page="raze-mounting">Mechanical Mounting</a>). Keep 10 mm clear around the left, right, and bottom louvers.</li>
  <li><strong>Power &amp; Connect:</strong> Wire <strong>5–24 V DC</strong> into the bottom terminal block (or single-cable IEEE PoE into the right-side RJ45 jack) — or plug a data USB-C cable into the top USB-C port for pit bench bring-up. Check the 16-LED ring: steady warm-white breath or green means ready; see <a href="#raze-leds" data-nav-page="raze-leds">LED Ring Status Codes</a>.</li>
  <li><strong>Discover (or Flash if Blank):</strong> Open Atlas Desktop (or browse to <code>http://&lt;hostname&gt;.local:5800</code>). Your Raze appears automatically under <strong>Boards &amp; Sensors</strong>. If it is blank or stuck in Boot ROM, it appears under <strong>Bootloaders</strong> (or hold the <a href="#raze-bootloader" data-nav-page="raze-bootloader">left-side BOOT button</a> for 2 s while plugging USB-C) — click <strong>Flash</strong> and wait for solid green.</li>
  <li><strong>Name, Team # &amp; Static IP:</strong> Select the board → open <em>Settings / Network</em>, set your FRC team number (e.g. <code>254</code> → NT4 broker <code>10.2.54.2</code>), assign a role hostname like <code>raze-front</code>, and assign a static IP (<code>10.TE.AM.11</code>) so it never waits on DHCP after power cycles.</li>
  <li><strong>Lock Global-Shutter Exposure:</strong> Open the <strong>Cameras</strong> tab, turn Auto-Exposure <strong>OFF</strong>, and set manual exposure to <code>1200–2000 µs</code> with analog gain <code>3–6 dB</code>. Wave an AprilTag quickly in front of the lens and confirm crisp corners with zero motion smear.</li>
  <li><strong>Calibrate Intrinsics &amp; Extrinsic Mount:</strong> Open <strong>Calibration</strong>, capture 20–30 ChArUco frames covering all 9 zones + corners, and click <strong>Solve &amp; Push</strong> (target RMS <strong>&lt; 0.35 px</strong>). Then enter your measured FLU offset (<code>tx, ty, tz, roll, pitch, yaw</code> — remember upward tilt is <strong>negative pitch</strong>!) and verify or refine it in <a href="#atlas-mounting-solve" data-nav-page="atlas-mounting-solve">1-Click Mount Solve</a>.</li>
  <li><strong>Deploy <code>apriltag-live</code> &amp; Inspect Microsecond Heatmap:</strong> Open <strong>Pipelines</strong>, pick the <code>apriltag-live</code> preset, click <strong>Deploy</strong>, and verify total node latency stays under <code>9,500 µs</code> for locked 100 FPS operation. (For stereo cameras, switch to the <strong>Depth &amp; 3D Map</strong> tab to inspect live metric <em>Depth Overlay</em>; for custom AI models, open <strong>Models</strong> and click <strong>Run on Camera</strong>.)</li>
  <li><strong>Verify 3D Agreement, PDLib &amp; Elastic:</strong> Open <strong>Localization</strong> → switch to <strong>Camera POV</strong> with <strong>3D Overlay</strong> to confirm rendered tags line up dead-on with the live video, drop <a href="#pdlib-install" data-nav-page="pdlib-install">PDLib</a> into your robot code, and drag <code>/CameraPublisher/raze-front</code> straight into Elastic.</li>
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
      {
        id: "quickstart-decisions",
        heading: "If X Happens → Do Y (Quickstart Decision Branches)",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Likely Cause</th><th>Fix Right Now</th></tr></thead>
    <tbody>
      <tr><td><strong>Board doesn't appear in Atlas over USB-C</strong></td><td>Charge-only cable or missing Linux udev permissions</td><td>Try a known data USB-C cable and run <code>atlas doctor usb</code>.</td></tr>
      <tr><td><strong>Calibration RMS stays &gt; 0.60 px</strong></td><td>Wrong printed square size, curling paper, or loose focus ring</td><td>Measure printed square with calipers, mount chart on rigid flat plate, tighten M12 lock ring, and recapture corners.</td></tr>
      <tr><td><strong>3D tag floats above carpet or tilts backward in Camera POV</strong></td><td>Inverted camera pitch sign or wrong <code>tz</code> height</td><td>Flip the sign of <code>pitch</code> (upward tilt = negative in FLU) or run 1-Click Mount Solve.</td></tr>
      <tr><td><strong>AprilTag drops whenever robot spins fast</strong></td><td>Auto-exposure crept above 5 ms</td><td>Switch Auto-Exposure OFF in <em>Cameras</em>, lock exposure ≤ <code>2.0 ms</code>, and raise analog gain instead.</td></tr>
      <tr><td><strong>Elastic stream lags on FMS field</strong></td><td>Unthrottled dashboard MJPEG exceeding 4 Mbps radio budget</td><td>Cap dashboard stream to <code>?fps=15&amp;quality=60</code> (keeps on-board Daedalus running at full 100 FPS).</td></tr>
    </tbody>
  </table>
</div>`,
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
    title: "Vision Benchmarks Catalog (Eidos vs NAPA vs OpenCV)",
    lead: "Reproducible multi-target 320p–4K throughput, tail latency (AVG/P99), and Peak RSS benchmarks comparing Eidos, NAPA (zwatx/NAPA), and OpenCV 4.13.0 on identical dumped PNG frames.",
    keywords: ["benchmarks", "fps", "latency", "p99", "napa", "zwatx", "opencv", "4k", "apriltag", "stereo", "sgbm", "slam", "rss", "speedup", "performance", "hardware target"],
    sections: [
      {
        id: "bench-methodology",
        heading: "Methodology & Apples-to-Apples Multi-Engine Protocol",
        html: `
<p>Every benchmark profile below executes on the <strong>exact same exported PNG corpus</strong> (4 AprilTag <code>36h11</code> targets per frame, verifying <strong>100% 4.0/4.0 tag recall</strong> across engines):</p>
<ul>
  <li><strong>Engines Compared:</strong> <strong>Eidos</strong> (release build, zero-alloc steady-state pipeline), <strong>NAPA</strong> (<code>zwatx/NAPA</code> FRC AprilTag detector), and <strong>OpenCV 4.13.0</strong> (<code>cv2.aruco.ArucoDetector</code> <code>DICT_APRILTAG_36h11</code>, IPPE-Square pose, and <code>cv2.StereoSGBM</code>).</li>
  <li><strong>Honest Tail Metrics:</strong> Reports Mean FPS, AVG &amp; P99 latency in milliseconds (never cherry-picked minimums), Peak RSS (<code>VmHWM</code> MiB), CPU utilization, and tag recall.</li>
  <li><strong>Hardware Target Switcher:</strong> Switch below between the verified <code>x86_64</code> reference host and the on-board <strong>Prometheus Raze</strong> target (architected to add future Prometheus hardware models cleanly).</li>
</ul>`,
      },
      {
        id: "bench-interactive-switcher",
        heading: "Interactive Hardware Target Results",
        html: `<p>Select a hardware target below to inspect its AprilTag 36h11 speedup bars, 320p → 4K resolution ladder, and 6-DOF Pose / Stereo / SLAM / AI workloads:</p>`,
        widget: "benchmarks-switcher",
      },
      {
        id: "bench-reproduce",
        heading: "Reproduce Locally or On-Board Raze",
        html: `<p>Run the exact deterministic benchmark harness on your workstation or directly on a Raze board:</p>`,
        code: {
          title: "Reproduce Eidos vs NAPA vs OpenCV Benchmarks",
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
