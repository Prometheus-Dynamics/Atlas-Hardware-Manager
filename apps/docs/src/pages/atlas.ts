import type { DocPage } from "../types";

export const ATLAS_PAGES: DocPage[] = [
  {
    id: "atlas-cockpit",
    section: "atlas",
    title: "Atlas Cockpit & Fleet Discovery",
    lead: "One unified interface across Desktop (Windows, macOS, Linux) and On-Board Web Mode (:5800) with zero host-side configuration.",
    keywords: ["atlas", "cockpit", "discovery", "sidebar", "collapsible", "command palette", "web mode", "5800", "mdns", "usb", "fleet"],
    heroMedia: {
      file: "ui-devices.webp",
      alt: "Atlas Hardware Manager devices cockpit",
      badge: "Live Atlas UI",
      caption: "Atlas Devices Cockpit showing discovered fleet nodes, USB/Ethernet links, live health telemetry, and quick actions.",
    },
    sections: [
      {
        id: "desktop-vs-web",
        heading: "Desktop App vs. On-Board Web Mode (:5800)",
        html: `
<p>Atlas Desktop and the on-board HeliOS web UI share the exact same Svelte 5 frontend bundle. Both discover fleet devices automatically without static IP tables or driver installers:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Capability</th><th>Atlas Desktop (Native)</th><th>On-Board Web UI (<code>:5800</code>)</th></tr></thead>
    <tbody>
      <tr><td><strong>Live Cameras, Calibration, Pipelines, 3D &amp; LED Studio</strong></td><td>Full access across every board on the network</td><td>Full access to the board serving <code>:5800</code> and its Orion peers</td></tr>
      <tr><td><strong>OTA A/B Slot Updates &amp; Rollback</strong></td><td>Yes — single board or fleet batch</td><td>Yes — upload <code>.img.xz</code> directly from any browser</td></tr>
      <tr><td><strong>USB Bootloader Recovery Flashing</strong></td><td>Yes — native USB bootloader driver + SHA-256 verification</td><td>Not applicable (requires USB host cable)</td></tr>
      <tr><td><strong>WPILib SystemCore Package Management</strong></td><td>Yes — install/upgrade/remove HeliOS services &amp; Prometheus PhotonVision</td><td>Read/configure services</td></tr>
      <tr><td><strong>Offline Embedded Documentation</strong></td><td>Bundled locally — zero internet needed at competitions</td><td>Bundled locally — accessible even on pit Wi-Fi / FMS</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "navigation-ergonomics",
        heading: "Collapsible Sidebar, Hover Flyouts & Command Palette",
        html: `
<ul>
  <li><strong>Collapsible Left Rail (<code>60 px</code>):</strong> Click the sidebar toggle beside the top-left Prometheus flame (or at the bottom of the sidebar) to collapse the rail into a compact <code>60 px</code> strip with distinct device-type icons, 2-character monogram badges (<code>R1</code>, <code>SC</code>, <code>BL</code>), corner status indicators, and rich hover flyout cards showing full board name, status, IP, and slot. The device list scrolls cleanly inside the rail even in compact windowed layouts (<code>1024×680</code>).</li>
  <li><strong>Command Palette (<code>Ctrl+K</code> / <code>⌘K</code>):</strong> Jump instantly to any board, workspace panel, action, or recovery command without touching the mouse.</li>
  <li><strong>Device Identity &amp; Status:</strong> Boards publishing family and serial identifiers key on <code>family:serial</code>; standard Orion nodes without Lemnos (such as a driver station PC or external controller) appear normally using their Orion key fingerprint.</li>
</ul>`,
      },
    ],
  },
  {
    id: "atlas-cameras",
    section: "atlas",
    title: "Camera Control, Exposure & Styx Streams",
    lead: "Tune Raze's global-shutter sensor and connected USB cameras for crisp, zero-blur AprilTag corners at 4+ m/s robot speeds.",
    keywords: ["cameras", "styx", "exposure", "gain", "global shutter", "motion blur", "fps", "isp", "styx-record", "mcap", "modes"],
    heroMedia: {
      file: "ui-cameras.webp",
      alt: "Atlas Cameras live preview and exposure controls",
      badge: "Live Atlas UI",
      caption: "Atlas Cameras workspace displaying live Styx video feeds, sensor mode switching, exposure/gain sliders, and stream diagnostics.",
    },
    sections: [
      {
        id: "blur-budget",
        heading: "Global-Shutter Exposure Math for High-Speed FRC",
        html: `
<p>Rolling-shutter cameras shear AprilTag squares during fast swerve rotation, causing PnP pose spikes. Raze's global shutter captures every pixel simultaneously, so motion blur depends purely on your <strong>exposure time</strong>:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Operating Condition</th><th>Recommended Exposure</th><th>Sensor Gain</th><th>Why</th></tr></thead>
    <tbody>
      <tr><td><strong>Competition Field (Bright LEDs)</strong></td><td><code>1.2 ms – 2.5 ms</code></td><td><code>2 – 6 dB</code></td><td>Freezes tags at 4.5 m/s linear / 360°/s spin with &lt;1.5 px smear</td></tr>
      <tr><td><strong>Dim Gym / Practice Field</strong></td><td><code>2.5 ms – 4.0 ms</code></td><td><code>6 – 12 dB</code></td><td>Prefer higher analog gain over &gt;5 ms exposure to preserve sharp corners</td></tr>
      <tr><td><strong>Close-Range Intake Game Piece</strong></td><td><code>1.5 ms – 3.0 ms</code></td><td><code>0 – 4 dB</code></td><td>Prevents blown-out specular highlights under ring light</td></tr>
      <tr><td><strong>ChArUco Intrinsic Calibration</strong></td><td><code>3.0 ms – 6.0 ms</code></td><td><code>0 – 2 dB</code></td><td>Board is held nearly still; prioritize clean low-noise subpixel corners</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout pd-callout-warn"><strong>Lock Manual Exposure for Matches:</strong> Disable auto-exposure before qualifying matches. Overhead arena spotlights or glossy polycarbonate reflections can cause auto-exposure to oscillate between frames, dropping detections mid-auto.</div>`,
      },
      {
        id: "styx-recording",
        heading: "Mode Switching & Synchronized MCAP Recording",
        html: `
<p>Styx exposes every supported resolution/framerate mode per sensor (e.g., <code>1280×800 @ 100 FPS</code> monochrome/color on Raze, or <code>2560×720 @ 60 FPS</code> on side-by-side stereo USB cameras). Use <code>styx-record</code> from the Camera panel or CLI to capture synchronized video + IMU + AprilTag pose MCAP logs for deterministic offline pipeline tuning in the pit.</p>`,
      },
    ],
  },
  {
    id: "atlas-calibration",
    section: "atlas",
    title: "Camera Calibration Studio (ChArUco)",
    lead: "Capture high-precision camera intrinsics and distortion coefficients with real-time spatial coverage guidance and RMS validation.",
    keywords: ["calibration", "charuco", "intrinsics", "distortion", "rms", "reprojection", "fx", "fy", "cx", "cy", "k1", "k2"],
    heroMedia: {
      file: "ui-calibration.webp",
      alt: "Atlas Calibration Studio with ChArUco coverage grid and RMS readout",
      badge: "Live Atlas UI",
      caption: "Atlas Calibration Studio tracking live ChArUco corner detections, spatial coverage quadrants, and reprojection RMS.",
    },
    sections: [
      {
        id: "coverage-rules",
        heading: "How to Capture a Sub-0.35 px Calibration",
        html: `
<p>PnP 3D pose accuracy depends directly on accurate focal length (<code>fx, fy</code>), principal point (<code>cx, cy</code>), and radial/tangential distortion (<code>k1, k2, p1, p2, k3</code>). Follow these steps in Atlas's Calibration Studio:</p>
<ol>
  <li><strong>Print a rigid flat ChArUco board:</strong> Mount a laser-printed ChArUco target onto aluminum, acrylic, or thick foamcore — never hold loose curling paper. Measure the printed square size with calipers (e.g., <code>0.0300 m</code>) and verify it matches Atlas's board spec.</li>
  <li><strong>Cover all 9 zones + corners:</strong> Capture 25–40 frames spanning the center, all 4 edges, and all 4 extreme corners so radial distortion coefficients converge cleanly.</li>
  <li><strong>Vary tilt &amp; depth:</strong> Include frames pitched ±30°, yawed ±30°, and at 0.5 m, 1.0 m, and 1.8 m distances. Purely fronto-parallel shots leave focal length weakly constrained.</li>
  <li><strong>Save &amp; verify:</strong> Click <strong>Solve &amp; Push to Board</strong>. Styx immediately persists the intrinsics to <code>/data</code> and reloads active pipelines.</li>
</ol>`,
        visual: {
          id: "calibrationCoverage",
          caption: "Figure 7 — Recommended ChArUco spatial coverage grid and target tilt angles across the sensor frame.",
        },
      },
      {
        id: "rms-guide",
        heading: "Interpreting Reprojection RMS Error",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Mean Reprojection RMS</th><th>Quality Rating</th><th>Action</th></tr></thead>
    <tbody>
      <tr><td><code>&lt; 0.25 px</code></td><td><strong>Competition Gold</strong></td><td>Ready for multi-tag field localization at 5+ m</td></tr>
      <tr><td><code>0.25 – 0.45 px</code></td><td><strong>Good</strong></td><td>Solid for standard FRC AprilTag ranges</td></tr>
      <tr><td><code>0.45 – 0.80 px</code></td><td><strong>Marginal</strong></td><td>Check focus ring tightness, motion blur, or bowed board; re-capture corners</td></tr>
      <tr><td><code>&gt; 0.80 px</code></td><td><strong>Invalid</strong></td><td>Do not deploy — usually caused by wrong square size, wrong dictionary, or out-of-focus lens</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "atlas-mounting-solve",
    section: "atlas",
    title: "3D Robot Rig & 1-Click Extrinsic Mount Solve",
    lead: "Configure camera robot-to-camera extrinsics in WPILib FLU coordinates or solve them automatically from a known calibration tag.",
    keywords: ["mounting", "extrinsics", "mount solve", "robot rig", "3d", "flu", "transform", "cad", "pitch", "yaw", "roll"],
    heroMedia: {
      file: "robot-rig-3d.webp",
      alt: "3D Robot Rig Studio showing swerve robot with SystemCore and mounted Raze cameras",
      badge: "3D Studio Render",
      caption: "Atlas 3D Robot Rig showing the swerve drivetrain, WPILib SystemCore, mounted Raze cameras, and live FLU coordinate triad.",
    },
    sections: [
      {
        id: "cad-vs-solve",
        heading: "CAD Entry vs. 1-Click Optical Mount Solve",
        html: `
<p>A 2° camera pitch error creates a <strong>14 cm position error at 4 m</strong>. Atlas provides two complementary ways to lock in millimeter-accurate camera extrinsics:</p>
<ul>
  <li><strong>CAD Extrinsics:</strong> Measure from the robot center on the carpet (<code>z = 0</code>) to the Raze optical center in meters (<code>tx, ty, tz</code>) and degrees (<code>roll, pitch, yaw</code>). Remember WPILib FLU sign convention: an upward-tilted camera has <strong>negative pitch</strong> (e.g., <code>-20°</code>).</li>
  <li><strong>1-Click Mount Solve:</strong> Place the robot at a measured position facing a known field AprilTag (or taped pit reference tag), enter the tag's known pose relative to the robot floor origin, and click <strong>Solve Camera Mount</strong>. Atlas averages 30 frames and computes the exact 6-DOF extrinsic transform — compensating for bracket flex, tilted bumpers, or bent polycarb mounts.</li>
</ul>`,
      },
      {
        id: "verify-in-3d",
        heading: "Sanity-Checking Extrinsics in Robot & Tag Space",
        html: `
<p>Open <strong>Localization → Robot Space</strong> and hold an AprilTag 1.0 m straight in front of your bumper at bumper height:</p>
<ul>
  <li>If the tag appears tilted toward the ceiling or floor → flip the sign of camera <code>pitch</code>.</li>
  <li>If moving the tag left makes it move right in 3D → check camera <code>roll</code> (180° inverted mount) or horizontal flip.</li>
  <li>If the tag floats above or sinks into the carpet plane → check <code>tz</code> height from carpet (<code>z = 0</code>).</li>
</ul>`,
      },
    ],
  },
  {
    id: "atlas-pipelines",
    section: "atlas",
    title: "Visual Pipeline Studio & Profiling",
    lead: "Build, wire, hot-deploy, and profile real-time Daedalus + Eidos computer-vision graphs with per-node microsecond heatmaps.",
    keywords: ["pipelines", "daedalus", "eidos", "graph", "editor", "profiling", "heatmap", "hot deploy", "ports", "nodes"],
    heroMedia: {
      file: "ui-pipelines.webp",
      alt: "Atlas Visual Pipeline Studio graph editor with live telemetry and node inspector",
      badge: "Live Atlas UI",
      caption: "Atlas Pipelines workspace with typed node ports, live parameter sliders, execution heatmap, and one-click hot deploy.",
    },
    sections: [
      {
        id: "workflow",
        heading: "Editing, Validating, Live AI Models & Hot-Deploying Graphs",
        html: `
<ol>
  <li><strong>Start from a Preset or Blank Canvas:</strong> Choose a turnkey preset (<code>apriltag-live</code>, <code>stereo-depth-live</code>, <code>stereo-mapping-3d-live</code>, <code>ml-detect-live</code>, or <code>ml-classify-live</code>) or drag nodes from the categorized Eidos / Styx / Lemnos / HeliOS palette.</li>
  <li><strong>One-Click AI / ML Models:</strong> Click <strong>Models</strong> in the Pipelines toolbar to upload <code>.tflite</code> / <code>.onnx</code> models and <code>labels.txt</code> directly to <code>/api/models</code>, then click <strong>Run on Camera</strong> next to any model to auto-build, wire, and hot-deploy a live detector or classifier with color-coded 2D bounding boxes and Top-K probability bars overlaid right on the camera feed.</li>
  <li><strong>Typed Port Wiring:</strong> Ports are color-coded by payload type (<code>Frame</code>, <code>Mask</code>, <code>Detections</code>, <code>Pose</code>, <code>Scalar</code>, <code>Bool</code>). Atlas rejects incompatible wires before deployment.</li>
  <li><strong>Live Parameter Tuning &amp; Hot Deploy:</strong> Adjust thresholds, morphology kernels, confidence cutoffs, or fusion weights in the right-hand inspector and click <strong>Deploy</strong> to swap the active Daedalus graph atomically without rebooting the board or dropping NetworkTables / Orion connections.</li>
</ol>`,
      },
      {
        id: "microsecond-heatmap",
        heading: "Per-Node Microsecond Profiling & Latency Troubleshooting",
        html: `
<p>Every node renders its rolling execution time in microseconds (<code>µs</code>) with a green/amber/red thermal badge. To hold a rock-solid <strong>100 FPS</strong> on Raze, keep total graph compute under <code>9,500 µs</code> (9.5 ms):</p>
<ul>
  <li>Convert to luma (<code>eidos:color.to_luma</code>) once at the start of the graph instead of inside multiple branches.</li>
  <li>Downscale (<code>eidos:geometry.resize</code>) or ROI-crop (<code>eidos:geometry.crop</code>) before expensive morphological or stereo operators.</li>
  <li>Use <code>eidos:detectors.aruco_tracked</code> to track confirmed tags across consecutive frames using local search windows.</li>
  <li><strong>If an AI node shows high ms on CPU:</strong> Switch to an <strong>INT8 quantized</strong> <code>.tflite</code> model (<code>320×320</code> or <code>640×640</code>) or plug an Edge TPU NPU and keep <code>accelerator = auto</code>.</li>
</ul>`,
      },
    ],
  },
  {
    id: "atlas-localization",
    section: "atlas",
    title: "3D Localization, Camera POV & Depth 3D Studio",
    lead: "Optional world environments (FRC Field, Open World Grid, Custom Tag Map), calibrated Per-Camera POV with live video overlay, and the dedicated Depth & 3D Map reconstruction studio.",
    keywords: ["localization", "3d", "field space", "world space", "robot space", "tag space", "camera pov", "environment", "depth3d", "point cloud", "ply", "slam", "stereo", "frustum", "pose"],
    heroMedia: {
      file: "ui-localization-field.webp",
      alt: "Atlas 3D Localization workspace with optional FRC field environment and live robot pose",
      badge: "Live Atlas UI",
      caption: "Localization workspace with selectable Environment layer (FRC Field / Open World Grid / Custom Tag Map) and 6-DOF robot pose.",
    },
    sections: [
      {
        id: "optional-environment",
        heading: "Optional Environment Layer & Four Viewing Modes",
        html: `
<p>The FRC field is an <strong>optional environment layer</strong> rather than a hardcoded assumption. Switch environments in one click from the Localization header:</p>
<ul>
  <li><strong>FRC Field (2026):</strong> Default for FRC teams — displays full arena geometry and official AprilTag layout.</li>
  <li><strong>Open World Grid:</strong> Clean infinite metric studio grid with origin axes and zero FRC field geometry — built for indoor SLAM, stereo odometry, and bench testing.</li>
  <li><strong>Custom Tag Map:</strong> Open metric grid displaying only your configured/detected AprilTags.</li>
</ul>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>View Mode</th><th>Origin / Perspective</th><th>Best Used For</th></tr></thead>
    <tbody>
      <tr><td><strong>Field / World Space</strong></td><td>World origin (Blue corner in FRC Field, <code>(0,0,0)</code> in Open Grid)</td><td>Verifying global 6-DOF pose, multi-camera agreement, autonomous paths, and trajectories</td></tr>
      <tr><td><strong>Robot Space</strong></td><td>Robot drivetrain center on carpet</td><td>Inspecting camera mount offsets, FOV blind spots, and robot-relative tag detections</td></tr>
      <tr><td><strong>Tag Space</strong></td><td>Observed AprilTag center on ground plane (<code>z = 0</code>)</td><td>Checking single-tag PnP stability and tilt/roll accuracy on a bench</td></tr>
      <tr><td><strong>Camera POV</strong></td><td>Locked to any mounted camera's 6-DOF pose &amp; calibrated VFOV</td><td>Visualizing the 3D scene from the lens's exact perspective — with <strong>3D Overlay over Live Video</strong> or <strong>Split View</strong> to verify extrinsic alignment in seconds</td></tr>
    </tbody>
  </table>
</div>`,
        media: [
          {
            file: "ui-localization-robot.webp",
            alt: "Atlas 3D Localization Robot Space view showing camera frustums and local coordinate frame",
            badge: "Robot Space",
            caption: "Robot Space displaying mounted camera frustums, FLU coordinate axes, and live target sightlines.",
          },
        ],
      },
      {
        id: "depth-3d-studio",
        heading: "Dedicated Depth & 3D Map Studio (Depth Overlay, Split View & 3D Cloud)",
        html: `
<p>Stereo depth, monocular depth, and 3D feature reconstruction live on their own dedicated <strong>Depth &amp; 3D Map</strong> board tab beside Localization with three instant viewing modes:</p>
<ul>
  <li><strong>Depth Overlay (Default):</strong> Meshes a live semi-transparent bilinear metric depth heatmap directly over the camera image (consuming dense <code>depth.grid_b64</code> or projected sparse points) with an <strong>Overlay Blend</strong> opacity slider (default <code>55%</code>), 4 scientific colormaps (<strong>Turbo / Inferno / Magma / Gray</strong>), a <strong>live cursor metric crosshair</strong> reading exact distance in meters as you hover any object, and a calibrated min/max gradient legend bar.</li>
  <li><strong>Split View:</strong> Displays the live 2D Depth Overlay side-by-side with the interactive 3D Point Cloud so you can correlate image pixels with 3D geometry in real time.</li>
  <li><strong>Calm 3D Point Cloud:</strong> Automatically converts Eidos optical-frame clouds (<code>+X right, +Y down, +Z forward</code>) and FLU rig maps into an upright Y-up studio frame with calm <code>2.0 px</code> points, soft 95th-percentile outlier clamping, metric floor distance rings (<code>0.5 m / 1.0 m / 2.0 m / 3.0 m</code>), <code>Live / 10f / 25f / 60f</code> accumulation, <strong>Near/Far Depth Clip</strong>, and standard ASCII <code>.ply</code> export for Blender, MeshLab, or CloudCompare.</li>
</ul>`,
        media: [
          {
            file: "ui-depth3d.webp",
            alt: "Atlas dedicated Depth & 3D Map Studio workspace showing Depth Overlay default mode, colormap selector, blend slider, and telemetry",
            badge: "Depth & 3D Map",
            caption: "Dedicated Depth & 3D Map Studio defaulting to live metric Depth Overlay with Turbo/Inferno/Magma/Gray colormaps, Split View, and 3D Point Cloud.",
          },
        ],
      },
    ],
  },
  {
    id: "atlas-led-studio",
    section: "atlas",
    title: "Pro LED Studio, Pixel Painter & Timeline",
    lead: "Design multi-zone lighting animations, custom pixel art, and multi-step timelines for Raze's 16-LED ring or auxiliary strips.",
    keywords: ["led studio", "led", "pixel painter", "timeline", "zones", "effects", "ring", "strip", "matrix", "lemnos.lights"],
    heroMedia: {
      file: "ui-led-studio.webp",
      alt: "Atlas Pro LED Studio with ring simulator, effect controls, zones, and timeline",
      badge: "Live Atlas UI",
      caption: "Atlas Pro LED Studio showing live preview, multi-zone segmentation, 15 built-in effects, and timeline step sequencing.",
    },
    sections: [
      {
        id: "studio-features",
        heading: "LED Studio Capabilities",
        html: `
<ul>
  <li><strong>Topology Templates:</strong> Preview and configure Raze's built-in <code>16-LED Ring</code>, or auxiliary <code>Linear Strip</code>, <code>Dual-Rail</code>, and <code>2D Matrix</code> fixtures.</li>
  <li><strong>Multi-Zone Layering:</strong> Partition pixels into independent logical zones (e.g., upper arc for AprilTag lock, lower arc for battery voltage or alliance color).</li>
  <li><strong>15 Hardware-Smooth Effects:</strong> Solid, Breathe, Chase, Comet, Rainbow, Larson Scanner, Sparkle, Fire, Ocean, Alliance Pulse, Target Lock, Strobe, Progress Bar, VU Meter, and Twinkle — with speed, intensity, direction, and brightness sliders.</li>
  <li><strong>Pixel Painter &amp; Timeline Sequencer:</strong> Paint individual LEDs with custom RGB values, assemble multi-step choreography timelines, and click <strong>Bake &amp; Push</strong> to persist your show directly to Lemnos or export code snippets for PDLib <code>LedRing</code>.</li>
</ul>`,
      },
    ],
  },
  {
    id: "atlas-dashboards",
    section: "atlas",
    title: "Elastic, Glass & NetworkTables 4 Streaming",
    lead: "View low-bandwidth MJPEG streams and typed telemetry in Elastic, Shuffleboard, Glass, and AdvantageScope with zero manual URLs.",
    keywords: ["elastic", "glass", "nt4", "networktables", "camerapublisher", "mjpeg", "advantagescope", "stream", "fps", "dashboard"],
    sections: [
      {
        id: "camerapublisher",
        heading: "Zero-Config /CameraPublisher Discovery",
        html: `
<p>When NT4 bridging is enabled in Atlas Settings (pointed at your team number or controller IP), HeliOS automatically publishes every active camera and pipeline preview under standard WPILib <code>/CameraPublisher/&lt;board-camera&gt;/streams</code>:</p>
<ul>
  <li><strong>Elastic &amp; Shuffleboard:</strong> Drag the camera widget directly from the NetworkTables tree — no manual IP entry required.</li>
  <li><strong>Bandwidth Cap for FMS (4 Mbps limit):</strong> Append <code>?fps=15&amp;quality=60</code> (or set the dashboard stream cap in Atlas Settings) so pit and driver-station previews stay well below the FRC 4 Mbps radio limit while the on-board pipeline continues running at full 100 FPS.</li>
  <li><strong>AdvantageScope 3D Field:</strong> Subscribe to <code>Pose3d</code> / <code>Pose2d</code> struct topics published by your robot code or HeliOS NT4 bridge to replay synchronized poses and vision targets alongside match logs.</li>
</ul>`,
        visual: {
          id: "elasticCameraPublisher",
          caption: "Figure 8 — Automatic /CameraPublisher stream announcement and FMS-safe bandwidth throttling to Elastic, Glass, and AdvantageScope.",
        },
      },
    ],
  },
  {
    id: "atlas-diagnostics",
    section: "atlas",
    title: "Diagnostics, Live Logs & Crash Telemetry",
    lead: "Inspect live systemd journals, supply rails, thermal throttling, dropped frames, and export a 1-click pit diagnostics bundle.",
    keywords: ["diagnostics", "logs", "journal", "zip", "export", "pstore", "watchdog", "telemetry", "health", "troubleshoot"],
    heroMedia: {
      file: "ui-diagnostics.webp",
      alt: "Atlas Diagnostics workspace with live service logs, system vitals, and export bundle",
      badge: "Live Atlas UI",
      caption: "Atlas Diagnostics panel streaming live Lemnos, Styx, Daedalus, and Orion journals alongside board vitals and 1-click bundle export.",
    },
    sections: [
      {
        id: "one-click-bundle",
        heading: "1-Click Diagnostics Bundle (.zip)",
        html: `
<p>Before filing a support question or swapping a board in the pits, click <strong>Export Diagnostics</strong> in Atlas. In under 3 seconds it gathers:</p>
<ul>
  <li>Active and inactive A/B slot versions, boot counter, and last-boot watchdog reason.</li>
  <li>Filtered <code>journalctl</code> logs for <code>lemnosd</code>, <code>styx</code>, <code>daedalusd</code>, and <code>oriond</code>.</li>
  <li>Kernel <code>pstore</code> / crash ring buffers (if an unexpected reset occurred).</li>
  <li>Current camera intrinsics, extrinsics, active pipeline JSON, and 10-second supply voltage/thermal history.</li>
</ul>`,
        visual: {
          id: "diagnosticsFlow",
          caption: "Figure 9 — Diagnostics collection flow across Lemnos, Styx, Daedalus, Orion, and kernel pstore.",
        },
      },
    ],
  },
  {
    id: "atlas-cli",
    section: "atlas",
    title: "Atlas CLI Reference (`atlas`)",
    lead: "Scriptable command-line workflows for headless pit automation, fleet updates, flashing, slots, gateways, and diagnostics.",
    keywords: ["cli", "atlas ls", "atlas flash", "atlas slots", "atlas doctor", "atlas controller", "atlas gateway", "atlas tunnel", "atlas rollback", "atlas console"],
    sections: [
      {
        id: "cli-commands",
        heading: "Complete Command Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Command</th><th>Purpose &amp; Key Flags</th></tr></thead>
    <tbody>
      <tr><td><code>atlas ls</code></td><td>Discover all Orion nodes, USB bootloader devices, and controllers. Flags: <code>--gateway &lt;addr&gt;</code>, <code>--json</code>.</td></tr>
      <tr><td><code>atlas flash</code></td><td>Flash a verified HeliOS image over USB bootloader or OTA. Flags: <code>--image &lt;file.img[.xz]&gt;</code>, <code>--device &lt;serial|path&gt;</code>, <code>--sha256 &lt;hex&gt;</code>, <code>--fresh</code>, <code>--wipe</code>, <code>--no-restart</code>, <code>--backup-data &lt;dir&gt;</code>, <code>--json</code>.</td></tr>
      <tr><td><code>atlas slots &lt;dev&gt;</code></td><td>Manage A/B OS slots: <code>list</code>, <code>install &lt;file&gt;</code>, <code>trial &lt;slot&gt;</code>, <code>confirm &lt;slot&gt;</code>, <code>remove &lt;slot&gt;</code>, <code>rollback</code>.</td></tr>
      <tr><td><code>atlas last-boot &lt;dev&gt;</code></td><td>Query the previous boot outcome, active slot, and any watchdog rollback cause (<code>--json</code>).</td></tr>
      <tr><td><code>atlas rollback &lt;dev&gt;</code></td><td>Immediately arm rollback to the alternate healthy slot and reboot (<code>--json</code>).</td></tr>
      <tr><td><code>atlas usb-boot &lt;dev&gt;</code></td><td>Reboot a running board into USB bootloader mode without pressing the physical BOOT pinhole.</td></tr>
      <tr><td><code>atlas doctor [usb]</code></td><td>Diagnose host USB permissions, network links, Orion reachability, and board health. Flags: <code>--gateway &lt;addr&gt;</code>, <code>--watch &lt;secs&gt;</code>.</td></tr>
      <tr><td><code>atlas controller</code></td><td>Manage WPILib SystemCore packages &amp; fleet flashing: <code>status</code>, <code>install</code>, <code>remove</code>, <code>products</code>, <code>boards</code>, <code>flash</code>.</td></tr>
      <tr><td><code>atlas gateway</code></td><td>Run a local Orion gateway bridge (<code>--port 9210</code>, <code>--lan</code>, <code>--bind &lt;ip:port&gt;</code>) or check <code>atlas gateway status</code>.</td></tr>
      <tr><td><code>atlas tunnel &lt;addr&gt;</code></td><td>Forward a remote Orion node to a local port (<code>--port 9210</code>, <code>--lan</code>, <code>--listen &lt;ip:port&gt;</code>).</td></tr>
      <tr><td><code>atlas image &lt;file&gt;</code></td><td>Inspect and validate a HeliOS <code>.img</code> / <code>.img.xz</code> artifact's manifest, target family, and <code>--sha256</code>.</td></tr>
      <tr><td><code>atlas leds &lt;addr&gt; dark</code></td><td>Immediately blank a board's LED ring (e.g., for match inspection or dark-field calibration).</td></tr>
      <tr><td><code>atlas console --board &lt;s&gt;</code></td><td>Inspect low-level board diagnostics: <code>slots</code>, <code>watchdog</code>, or <code>uptime</code>.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Common Pit Automation Workflows",
          tabs: [
            {
              lang: "bash",
              label: "Fleet Inspection & OTA",
              code: `# 1. List every Raze and SystemCore on the robot network (JSON for scripts)
atlas ls --json

# 2. Verify an image before updating the fleet
atlas image helios-raze-2027.1.img.xz

# 3. Install into inactive slot, trial-boot, and confirm after health checks pass
atlas slots raze-front install helios-raze-2027.1.img.xz
atlas slots raze-front list
atlas last-boot raze-front

# 4. Run continuous pit network/USB health monitor for 60 seconds
atlas doctor --watch 60`,
            },
            {
              lang: "bash",
              label: "Recovery Flash & Backup",
              code: `# Back up /data (calibrations + pipelines) before a full wipe
atlas flash --backup-data ./pit-backup-raze-front --board raze-front

# Reboot a running Raze straight into USB bootloader mode
atlas usb-boot raze-front

# Perform a verified USB bootloader flash (preserves /data unless --wipe is passed)
atlas flash --image helios-raze-2027.1.img.xz --device raze-front`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "atlas-troubleshooting",
    section: "atlas",
    title: "Troubleshooting & Emergency Recovery",
    lead: "Fast symptom-to-fix decision matrix for pit emergencies: discovery, brownouts, AprilTag jitter, and USB bootloader recovery.",
    keywords: ["troubleshooting", "recovery", "brownout", "not found", "jitter", "no tags", "rollback", "usb", "dhcp", "fms"],
    sections: [
      {
        id: "symptom-matrix",
        heading: "Pit Symptom → Cause → Fix Matrix",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Most Likely Cause</th><th>Immediate Fix</th></tr></thead>
    <tbody>
      <tr><td><strong>Board missing from <code>atlas ls</code></strong></td><td>Host firewall blocking UDP mDNS/Orion, or unpowered Ethernet without PoE</td><td>Check LED ring power state; connect directly over USB-C (<code>10.99.x.x</code>) or run <code>atlas doctor</code> to inspect host interfaces.</td></tr>
      <tr><td><strong>Random reboots under drive acceleration</strong></td><td>5–24 V DC feed dipping below 5.0 V on brownout, or loose terminal crimp</td><td>Inspect <code>lemnos.power</code> voltage graph in Diagnostics; wire Raze to a dedicated regulated 12 V / PoE port with ferrules.</td></tr>
      <tr><td><strong>AprilTags drop whenever robot rotates</strong></td><td>Exposure too high (&gt;4 ms) or auto-exposure enabled</td><td>Switch to manual exposure <code>1.5 – 2.5 ms</code> and raise gain to <code>4 – 8 dB</code> in Atlas Cameras.</td></tr>
      <tr><td><strong>3D pose shifts 10–25 cm as robot moves away from tag</strong></td><td>Uncalibrated lens or inaccurate camera pitch/yaw mount angle</td><td>Re-run ChArUco calibration (&lt;0.35 px RMS) and execute 1-Click Optical Mount Solve in Robot Space.</td></tr>
      <tr><td><strong>PDLib returns <code>STALE</code> or throws <code>SignalException</code></strong></td><td>Board rebooting, wrong hostname/device ID, or camera unplugged</td><td>Check <code>signal.getStatus()</code>; verify hostname matches Atlas (e.g., <code>raze-front</code>) and Ethernet link LED is solid.</td></tr>
      <tr><td><strong>OTA update won't boot after power loss</strong></td><td>Interrupted write or corrupted config</td><td>Power-cycle twice; HeliOS hardware watchdog automatically reverts to the last confirmed slot. If both slots are damaged, hold the rear BOOT pinhole and run <code>atlas flash</code> over USB-C.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
];
