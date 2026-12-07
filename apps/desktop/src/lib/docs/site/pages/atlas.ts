import type { DocPage } from "../types";

export const ATLAS_PAGES: DocPage[] = [
  {
    id: "atlas-cockpit",
    domain: "atlas",
    title: "Atlas Desktop & Web Cockpit",
    lead: "Find, watch, configure, and recover every board on your bench or robot from the native desktop app or directly in any browser on port 5800.",
    keywords: ["atlas", "cockpit", "devices", "discovery", "command palette", "networking", "mdns", "5800", "orion"],
    heroMedia: {
      file: "ui-devices.webp",
      alt: "Atlas Hardware Manager All Devices screen",
      caption: "Atlas All Devices cockpit — live discovery of SystemCore controllers, Raze boards, bootloaders, offline history, and removable disks.",
      badge: "Atlas UI",
    },
    sections: [
      {
        id: "navigation-and-networking",
        heading: "Fleet Discovery, Command Palette & Networking",
        html: `
<ul>
  <li><strong>Zero-Setup Discovery:</strong> Atlas automatically finds Orion peers (<code>:9200</code>), USB-NCM tethered boards, USB Boot ROM targets, and removable disks asynchronously without ever blocking the UI.</li>
  <li><strong>Command Palette (<code>Ctrl+K</code> / <code>⌘K</code>):</strong> Click the centered top bar search pill or press <code>Ctrl+K</code> to jump instantaneously to any board workspace, tool, Locate blink, or Local Atlas NT4 Server toggle.</li>
  <li><strong>On-Board Web Mode (<code>:5800</code>):</strong> Every HeliOS board serves the exact same Atlas UI at <code>http://&lt;hostname&gt;.local:5800</code> — adapting automatically into a focused Single-Board Cockpit on standalone units or full Fleet Hub on multi-board robots.</li>
</ul>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Port / Link</th><th>Service</th><th>Recommended FRC Static Plan (Team 1234)</th></tr></thead>
    <tbody>
      <tr><td><code>:9200</code> / SHM</td><td>Orion control, topics &amp; PDLib</td><td>SystemCore <code>10.12.34.2</code> · Raze <code>10.12.34.11–19</code></td></tr>
      <tr><td><code>:5800</code></td><td>On-Board Atlas Web UI</td><td><code>http://raze-front.local:5800</code></td></tr>
      <tr><td><code>:5810</code></td><td>WPILib NT4 Broker</td><td>SystemCore NT4 or Atlas Local NT4 Server</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "atlas-cameras",
    domain: "atlas",
    title: "Camera Controls & Recording",
    lead: "Tune OV9782 global-shutter exposure, analog gain, 3A/ISP controls, resolution/FPS modes, hot-plug USB cameras, and styx-record MCAP clips.",
    keywords: ["cameras", "exposure", "gain", "isp", "3a", "ov9782", "styx-record", "mcap", "motion blur"],
    heroMedia: {
      file: "ui-cameras.webp",
      alt: "Atlas Camera Controls workspace",
      caption: "Atlas Cameras studio — live stream preview, sensor mode selector, manual exposure/gain sliders, and ISP controls.",
      badge: "Atlas UI",
    },
    sections: [
      {
        id: "exposure-and-recording",
        heading: "Eliminating Motion Blur & Capturing MCAP Clips",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Control</th><th>AprilTag Localization</th><th>Driver / Game-Piece View</th></tr></thead>
    <tbody>
      <tr><td>Auto-Exposure (3A)</td><td><strong>OFF (Manual)</strong></td><td>ON (bounded)</td></tr>
      <tr><td>Exposure (µs)</td><td><code>600 – 2000 µs</code></td><td><code>4000 – 12000 µs</code></td></tr>
      <tr><td>Analog Gain</td><td><code>3.0 – 10.0 dB</code></td><td><code>1.0 – 4.0 dB</code></td></tr>
      <tr><td>Mode</td><td><code>1280×800 @ 60–120 FPS</code></td><td><code>640×480 @ 30 FPS</code></td></tr>
    </tbody>
  </table>
</div>
<p>Record synchronized camera frames, IMU samples, and detections with <code>styx-record</code> for offline algorithm tuning:</p>`,
        code: {
          title: "Capture a 30-second synchronized MCAP replay clip",
          tabs: [
            {
              lang: "bash",
              label: "Board Terminal",
              code: `styx-record --duration 30s --topics styx.source,lemnos.imu,detections \\
  --out /data/recordings/practice-match-04.mcap`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "atlas-calibration",
    domain: "atlas",
    title: "Intrinsic Calibration & Extrinsic Mounting",
    lead: "Calibrate lens intrinsics with ChArUco boards to < 0.35 px RMS, configure WPILib FLU camera mounts, and verify alignment with 1-click Mount Solve.",
    keywords: ["calibration", "charuco", "rms", "intrinsics", "extrinsics", "flu", "mount solve", "coordinate frame"],
    sections: [
      {
        id: "intrinsic-studio",
        heading: "Intrinsic Lens Calibration Studio",
        html: `
<p>Print a rigid 1:1 ChArUco sheet from Atlas, lock manual focus/exposure, capture 15–25 tilted views spanning all four image corners, and click <strong>Solve Intrinsics</strong>. Aim for mean reprojection RMS <strong>&lt; 0.35 px</strong> (re-capture if &gt; 1.0 px).</p>`,
        media: [
          {
            file: "ui-calibration.webp",
            alt: "Atlas Camera Calibration Studio",
            caption: "Atlas Calibration Studio — live ChArUco detection overlay, coverage tracking, and per-resolution intrinsic solve.",
            badge: "Atlas UI",
          },
        ],
        visual: {
          id: "calibrationCoverage",
          caption: "Figure 8 — Corner/tilt capture coverage and reprojection RMS quality thresholds.",
        },
      },
      {
        id: "extrinsic-mounting",
        heading: "Extrinsic Camera Mounting (WPILib FLU) & 1-Click Mount Solve",
        html: `
<p>Atlas, HeliOS, and PDLib follow WPILib's right-handed <strong>FLU</strong> convention: <strong>+X Forward</strong> (red), <strong>+Y Left</strong> (green), <strong>+Z Up</strong> (blue). Positive pitch tilts the camera nose <em>downward</em> (an upward-angled AprilTag camera has <em>negative</em> pitch); positive yaw turns counter-clockwise (left).</p>`,
        media: [
          {
            file: "robot-rig-3d.webp",
            alt: "3D robot rig showing SystemCore, mounted Raze cameras, and RGB FLU coordinate axes",
            caption: "Robot extrinsic coordinate rig — SystemCore deck, front/rear Raze mounts, and WPILib FLU axes (+X red, +Y green, +Z blue).",
            badge: "3D Rig Render",
          },
        ],
        visual: {
          id: "fluCoordinates",
          caption: "Figure 9 — WPILib FLU axes, camera extrinsic mount vector, and Tag → Robot → Field transform chain.",
        },
      },
    ],
  },
  {
    id: "atlas-pipelines",
    domain: "atlas",
    title: "Pipelines Studio & Heatmap",
    lead: "Build zero-allocation Daedalus / Eidos vision graphs, drag typed nodes from the categorized palette, deploy hot to daedalusd, and profile microsecond timings.",
    keywords: ["pipelines", "graph", "nodes", "heatmap", "daedalusd", "eidos", "timing", "deploy"],
    heroMedia: {
      file: "ui-pipelines.webp",
      alt: "Atlas Pipelines Visual Graph Editor and Nodes Palette",
      caption: "Atlas Pipelines Studio — Graph mode with categorized Nodes drawer, typed port wiring, parameter inspector, and live timing telemetry.",
      badge: "Atlas UI",
    },
    sections: [
      {
        id: "graph-editing-workflow",
        heading: "Composing, Profiling & Hot-Deploying Vision Graphs",
        html: `
<ol class="pd-steps">
  <li><strong>Pick a preset or start in Graph mode:</strong> Clone any built-in preset (<code>apriltag-live</code>, <code>stereo-mapping-3d-live</code>) or wire custom nodes from the left <em>Nodes</em> palette.</li>
  <li><strong>Edit sliders &amp; text params:</strong> Tune numeric thresholds, dropdown modes, or string targets (MJPEG URLs, NT4 table names, Orion peer IDs) in the inspector.</li>
  <li><strong>Click Apply:</strong> Hot-swaps the compiled graph inside <code>daedalusd</code> with zero board reboot and zero steady-state heap allocations.</li>
  <li><strong>Inspect the Heatmap:</strong> Watch per-node microsecond timings to keep full-frame pipeline latency well under 10 ms.</li>
</ol>`,
      },
    ],
  },
  {
    id: "atlas-localization",
    domain: "atlas",
    title: "3D Localization Studio",
    lead: "Inspect live 6-DOF robot poses, AprilTag sightlines, camera frustums, and stereo/mono 3D point clouds across Field Space, Robot Space, and Tag Space.",
    keywords: ["localization", "3d", "field space", "robot space", "tag space", "point cloud", "depth", "apriltag"],
    sections: [
      {
        id: "three-3d-modes",
        heading: "Field Space, Robot Space & Tag Space",
        html: `
<p>Switch seamlessly between three synchronized 3D reference frames to isolate optical PnP noise, mount extrinsics, and full-field multi-camera convergence independently:</p>`,
        media: [
          {
            file: "ui-localization-field.webp",
            alt: "Atlas 3D Localization Field Space",
            caption: "Field Space — WPILib blue-origin field map, 3D robot pose, AprilTag sightlines, and accumulated 3D map cloud.",
            badge: "Field Space",
          },
          {
            file: "ui-localization-robot.webp",
            alt: "Atlas 3D Localization Robot Space",
            caption: "Robot Space — robot chassis with SystemCore deck, camera frustum, live stereo depth cloud, and HUD point-count stats.",
            badge: "Robot Space",
          },
        ],
      },
    ],
  },
  {
    id: "atlas-led-studio",
    domain: "atlas",
    title: "LED Studio",
    lead: "Author multi-zone addressable LED animations with Ring/Strip/Dual-Rail/Matrix layouts, 15 procedural effects, Gamma 2.2 & RGBW, Pixel Painter, Timeline baking, and PDLib code export.",
    keywords: ["led studio", "ring", "strip", "matrix", "segments", "gamma", "rgbw", "pixel painter", "timeline", "export"],
    heroMedia: {
      file: "ui-led-studio.webp",
      alt: "Atlas Pro LED Studio workspace",
      caption: "Atlas LED Studio — interactive 16-LED Ring canvas, multi-zone segment stack, 15 procedural effects, Pixel Painter, scrubbable Timeline, and PDLib export.",
      badge: "Atlas UI",
    },
    sections: [
      {
        id: "led-studio-highlights",
        heading: "Studio Capabilities",
        html: `
<div class="pd-grid">
  <div class="pd-card"><h4>4 Geometry Layouts</h4><p>Ring (auto-syncs Raze pixel count), Linear Strip, Dual Chassis Rail, and 2D Matrix.</p></div>
  <div class="pd-card"><h4>Multi-Zone Segments</h4><p>Partition one strip into independent address ranges with separate effects, speeds, and palettes.</p></div>
  <div class="pd-card"><h4>Gamma 2.2 &amp; RGBW</h4><p>Smooth perceptual brightness fades and true white-channel extraction for SK6812 LEDs.</p></div>
  <div class="pd-card"><h4>Painter, Timeline &amp; Codegen</h4><p>Frame-by-frame Pixel Painter (Undo/Redo + FRC swatches), Bake Steps (4–24), live 5–30 Hz preview, and PDLib code export.</p></div>
</div>`,
      },
    ],
  },
  {
    id: "atlas-dashboards",
    domain: "atlas",
    title: "Elastic, Glass & NT4 /CameraPublisher",
    lead: "Auto-published /CameraPublisher/<hostname>/streams for Elastic and Glass, ?fps= FMS bandwidth pacing, Local Atlas NT4 Server, and Telemetry Grid.",
    keywords: ["elastic", "glass", "nt4", "camerapublisher", "fps", "fms", "bandwidth", "telemetry grid"],
    sections: [
      {
        id: "elastic-streaming",
        heading: "Automatic /CameraPublisher Discovery & ?fps= Pacing",
        html: `
<p>HeliOS automatically publishes WPILib <code>/CameraPublisher/&lt;hostname&gt;/streams</code> topics to the configured NT4 broker so Elastic and Glass display every camera with zero manual URLs. Append <code>?fps=15</code> to stay comfortably inside the 4 Mbps FMS radio budget while keeping internal vision processing at 60–120 FPS.</p>`,
        visual: {
          id: "elasticCameraPublisher",
          caption: "Figure 10 — HeliOS MJPEG streaming into NT4 /CameraPublisher, Elastic Dashboard, and Atlas Telemetry Grid.",
        },
      },
    ],
  },
  {
    id: "atlas-diagnostics",
    domain: "atlas",
    title: "Logs, Diagnostics Export (.zip) & Recovery",
    lead: "Capture complete 1-click support bundles (.zip) with app logs, board systemd journals, and pstore crash dumps, plus atlas doctor and emergency recovery.",
    keywords: ["diagnostics", "zip", "logs", "systemd", "pstore", "doctor", "last-boot", "recovery"],
    heroMedia: {
      file: "ui-diagnostics.webp",
      alt: "Atlas Logs and Export Diagnostics screen",
      caption: "Atlas Logs screen — live filtered app diagnostics, breadcrumbs, and 1-click Export Diagnostics (.zip).",
      badge: "Atlas UI",
    },
    sections: [
      {
        id: "diag-bundle-and-cli",
        heading: "1-Click Support Bundles & Pit-Crew CLI Triage",
        html: `
<p>Click <strong>Export Diagnostics (.zip)</strong> in <em>Tools → Atlas Logs</em>, <em>Settings</em>, or via <code>Ctrl+K</code> to archive Atlas session logs, board <code>systemd</code> journals (<code>lemnosd</code>, <code>styx</code>, <code>daedalusd</code>), kernel <code>pstore</code> crash dumps, INA238 power/brownout history, and trust/signature reports in one file.</p>`,
        visual: {
          id: "diagnosticsFlow",
          caption: "Figure 11 — Diagnostics .zip contents, CLI inspection tools, and four-tier board recovery.",
        },
        code: {
          title: "Essential pit-crew diagnostic & recovery commands",
          tabs: [
            {
              lang: "bash",
              label: "Atlas CLI",
              code: `atlas doctor                      # Check USB rules, ports & Orion discovery
atlas last-boot raze-front        # Inspect prior watchdog reset / kernel pstore
atlas logs raze-front --unit daedalusd --follow
atlas slot switch raze-front      # Instant rollback to previous A/B slot`,
            },
          ],
        },
      },
    ],
  },
];
