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
];
