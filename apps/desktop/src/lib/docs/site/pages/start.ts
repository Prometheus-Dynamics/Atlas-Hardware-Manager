import type { DocPage } from "../types";

export const START_PAGES: DocPage[] = [
  {
    id: "overview",
    domain: "start",
    title: "Welcome & Prometheus Ecosystem",
    lead: "One cohesive FRC robotics stack spanning Atlas, HeliOS, Raze, SystemCore, PDLib, and full PhotonVision / Limelight interoperability.",
    keywords: ["welcome", "ecosystem", "atlas", "helios", "raze", "systemcore", "pdlib", "orion", "nt4", "overview"],
    sections: [
      {
        id: "product-showcase",
        heading: "Hardware & Software Showcase",
        html: `
<p>Explore the Prometheus Dynamics platform — every hardware product, Atlas workspace, vision operator, and PDLib binding works together over Orion with zero host setup:</p>
<div class="pd-showcase-grid">
  <a class="pd-showcase-card" href="#raze-overview" data-nav-page="raze-overview">
    <img data-media="raze-hero.webp" alt="Raze vision coprocessor 3D render" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>Raze Coprocessor</span><span class="pd-tag">CM5 + OV9782</span></div>
      <div class="pd-showcase-sub">Global-shutter CSI camera, BMI088 IMU, INA238 power monitor, 16-LED SK6812 ring, and PoE.</div>
    </div>
  </a>
  <a class="pd-showcase-card" href="#systemcore-overview" data-nav-page="systemcore-overview">
    <img data-media="systemcore-hero.webp" alt="WPILib SystemCore controller 3D render" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>SystemCore</span><span class="pd-tag">WPILib 2027</span></div>
      <div class="pd-showcase-sub">Next-gen robot controller with local zero-copy Orion SHM, CAN-FD, and onboard NT4 broker.</div>
    </div>
  </a>
  <a class="pd-showcase-card" href="#atlas-cockpit" data-nav-page="atlas-cockpit">
    <img data-media="ui-devices.webp" alt="Atlas Hardware Manager devices cockpit" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>Atlas Cockpit</span><span class="pd-tag">Desktop + :5800</span></div>
      <div class="pd-showcase-sub">Discover, flash, calibrate, tune pipelines, inspect 3D localization, and export diagnostics.</div>
    </div>
  </a>
</div>`,
      },
      {
        id: "ecosystem-diagram",
        heading: "End-to-End Architecture",
        html: `
<p>Every board runs deterministic HeliOS services over <strong>Orion (:9200)</strong> while bridging automatically to <strong>WPILib NetworkTables 4 (:5810)</strong> and <strong>Elastic / Glass</strong>:</p>`,
        visual: {
          id: "architecture",
          caption: "Figure 1 — SystemCore, Raze (HeliOS), Orion/NT4 transport, Atlas, and Elastic Dashboard topology.",
        },
      },
    ],
  },
  {
    id: "quickstart",
    domain: "start",
    title: "10-Minute Robot Vision Quickstart",
    lead: "Go from unboxing a Raze coprocessor to feeding fused 6-DOF AprilTag poses into your WPILib SwerveDrivePoseEstimator in ten minutes.",
    keywords: ["quickstart", "getting started", "setup", "bringup", "checklist", "first flash", "apriltag"],
    sections: [
      {
        id: "quickstart-steps",
        heading: "Step-by-Step Bring-Up",
        html: `
<ol class="pd-steps">
  <li><strong>Power &amp; Connect:</strong> Supply clean <strong>≥ 5.0 V</strong> (PoE splitter or dedicated 5 V / 5 A VRM) and connect Ethernet to the robot switch or USB-C directly to your pit laptop. Atlas discovers the board automatically.</li>
  <li><strong>Flash or Verify HeliOS:</strong> If the board is blank or needs a release update, open <a href="#raze-flashing-ota" data-nav-page="raze-flashing-ota">Flashing &amp; A/B OTA Slots</a>. A/B slots protect every update with hardware watchdog rollback.</li>
  <li><strong>Assign Team Number &amp; Hostname:</strong> Open <em>Board → Orion &amp; NT4</em>, enter your team number (e.g. <code>254</code> → <code>10.2.54.2</code>), and set a role-based hostname like <code>raze-front</code>.</li>
  <li><strong>Lock Manual Shutter Exposure:</strong> In <a href="#atlas-cameras" data-nav-page="atlas-cameras">Camera Controls</a>, switch Auto-Exposure OFF and set exposure to <code>800–2000 µs</code> with <code>3–8 dB</code> gain so AprilTags stay crisp during fast swerve spins.</li>
  <li><strong>Calibrate Intrinsics &amp; Mount:</strong> Capture 15–25 ChArUco frames in <a href="#atlas-calibration" data-nav-page="atlas-calibration">Calibration</a> (target RMS &lt; 0.35 px) and enter your WPILib FLU camera mount offset.</li>
  <li><strong>Activate Preset &amp; Add PDLib:</strong> Select <code>apriltag-live</code> in <a href="#atlas-pipelines" data-nav-page="atlas-pipelines">Pipelines Studio</a>, verify the robot tracks smoothly in <a href="#atlas-localization" data-nav-page="atlas-localization">3D Localization</a>, and drop <a href="#pdlib-install" data-nav-page="pdlib-install">PDLib</a> into your robot code.</li>
</ol>`,
        media: [
          {
            file: "ui-localization-field.webp",
            alt: "Atlas 3D Localization Field Space view",
            caption: "Verify live 6-DOF robot pose, tag rays, and field alignment in Atlas 3D Localization.",
            badge: "Live 3D Field",
          },
        ],
      },
    ],
  },
  {
    id: "architecture",
    domain: "start",
    title: "Platform Architecture",
    lead: "How Atlas, HeliOS, Styx, Eidos, Daedalus, Lemnos, Orion, and PDLib divide responsibilities cleanly across robot and pit.",
    keywords: ["architecture", "styx", "eidos", "daedalus", "lemnos", "orion", "helios", "pdlib", "layers"],
    sections: [
      {
        id: "software-layers",
        heading: "Software Stack Breakdown",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Layer</th><th>Runs On</th><th>Responsibility</th></tr></thead>
    <tbody>
      <tr><td><strong>Lemnos (<code>lemnosd</code>)</strong></td><td>Raze / SystemCore</td><td>Board hardware kernel: BMI088 IMU, BMM150 mag, INA238 power monitor, 16-LED ring priority stack, A/B slot health &amp; watchdog.</td></tr>
      <tr><td><strong>Styx</strong></td><td>HeliOS</td><td>Low-latency camera capture &amp; ISP daemon supporting global-shutter CSI, hot-plug UVC/stereo USB, external MJPEG sources, and MCAP recording.</td></tr>
      <tr><td><strong>Daedalus (<code>daedalusd</code>)</strong></td><td>HeliOS</td><td>Zero-allocation steady-state vision graph executor with per-node microsecond profiling and hot graph swaps.</td></tr>
      <tr><td><strong>Eidos</strong></td><td>HeliOS</td><td>Built-in CV &amp; robotics node library: filters, HSV/morphology, AprilTag IPPE/SQPnP, SGBM stereo depth, dense 3D mapping, and multi-pose fusion.</td></tr>
      <tr><td><strong>Orion (<code>:9200</code> / SHM)</strong></td><td>All Nodes</td><td>Zero-config typed actions, low-latency pub/sub topics, file/image streaming, and local POSIX shared memory on SystemCore.</td></tr>
      <tr><td><strong>Atlas (Desktop &amp; <code>:5800</code>)</strong></td><td>Laptop &amp; Board</td><td>Unified fleet cockpit, flasher, visual pipeline studio, 3D calibration/localization, LED Studio, Telemetry Grid, and diagnostics exporter.</td></tr>
      <tr><td><strong>PDLib</strong></td><td>Robot Code</td><td>Pure Rust core + C11, C++20, Java, and Python bindings with zero <code>connect()</code> ceremony and deterministic <code>.refresh()</code> freshness guards.</td></tr>
    </tbody>
  </table>
</div>`,
        visual: {
          id: "pdlibLifecycle",
          caption: "Figure 2 — End-to-end zero-blocking signal path from HeliOS sensors into 50–250 Hz robot loops.",
        },
      },
    ],
  },
];
