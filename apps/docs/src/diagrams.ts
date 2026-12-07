// Custom inline SVG technical diagrams for Prometheus Dynamics documentation.
// Uses CSS variables so every diagram adapts crisply to dark and light themes.

export const DIAGRAMS = {
  architecture: `
<svg class="pd-svg" viewBox="0 0 820 320" role="img" aria-label="Prometheus Dynamics Ecosystem Architecture">
  <defs>
    <marker id="arr-acc" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
    <marker id="arr-cyan" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--cyan)" />
    </marker>
    <marker id="arr-ok" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--ok)" />
    </marker>
  </defs>

  <!-- Background zone: Robot -->
  <rect x="16" y="16" width="510" height="288" rx="8" fill="var(--surface-2)" stroke="var(--border)" stroke-dasharray="5 4" />
  <text x="30" y="38" class="svg-zone">ROBOT NETWORK (10.TE.AM.xx · Ethernet + Orion)</text>

  <!-- SystemCore -->
  <rect x="34" y="56" width="210" height="104" rx="6" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.5" />
  <text x="48" y="80" class="svg-title" fill="var(--accent)">SystemCore</text>
  <text x="48" y="98" class="svg-sub">WPILib Robot Controller</text>
  <rect x="48" y="110" width="182" height="36" rx="4" fill="var(--accent-soft)" stroke="var(--accent)" stroke-opacity="0.45" />
  <text x="58" y="126" class="svg-mono">PDLib (Java / C++20 / Py / Rust)</text>
  <text x="58" y="140" class="svg-tiny">Pose Estimator · CAN-FD · LEDs</text>

  <!-- Raze Coprocessor -->
  <rect x="296" y="56" width="214" height="104" rx="6" fill="var(--surface-1)" stroke="var(--cyan)" stroke-width="1.5" />
  <text x="310" y="80" class="svg-title" fill="var(--cyan)">Raze + HeliOS</text>
  <text x="310" y="98" class="svg-sub">Vision &amp; Localization Coprocessor</text>
  <rect x="310" y="110" width="186" height="36" rx="4" fill="var(--cyan-soft)" stroke="var(--cyan)" stroke-opacity="0.45" />
  <text x="320" y="126" class="svg-mono">Styx Capture · Eidos Graph</text>
  <text x="320" y="140" class="svg-tiny">AprilTag · Stereo 3D · IMU · MJPEG</text>

  <!-- Orion Bus -->
  <rect x="34" y="198" width="476" height="86" rx="6" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.5" />
  <text x="50" y="222" class="svg-title" fill="var(--ok)">Orion Transport &amp; NT4 Bridge</text>
  <text x="50" y="242" class="svg-sub">Typed Actions · Low-Latency Topics · File Transfer · Hardware Vitals · A/B Slot Updates</text>
  <text x="50" y="264" class="svg-mono">Zero-config discovery · /CameraPublisher · NT4 :5810 · On-Board Web :5800</text>

  <!-- Arrows Robot <-> Orion -->
  <line x1="139" y1="160" x2="139" y2="196" stroke="var(--accent)" stroke-width="1.8" marker-start="url(#arr-acc)" marker-end="url(#arr-acc)" />
  <line x1="403" y1="160" x2="403" y2="196" stroke="var(--cyan)" stroke-width="1.8" marker-start="url(#arr-cyan)" marker-end="url(#arr-cyan)" />
  <line x1="246" y1="108" x2="294" y2="108" stroke="var(--ok)" stroke-width="1.8" marker-start="url(#arr-ok)" marker-end="url(#arr-ok)" />
  <text x="270" y="98" text-anchor="middle" class="svg-tiny">6-DOF Pose</text>

  <!-- Driver Station Zone -->
  <rect x="554" y="16" width="250" height="288" rx="8" fill="var(--surface-2)" stroke="var(--border)" stroke-dasharray="5 4" />
  <text x="568" y="38" class="svg-zone">OPERATOR / PIT LAPTOP</text>

  <!-- Atlas -->
  <rect x="572" y="56" width="214" height="110" rx="6" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.5" />
  <text x="586" y="80" class="svg-title" fill="var(--accent)">Atlas Desktop &amp; Web</text>
  <text x="586" y="98" class="svg-sub">Unified Hardware Cockpit</text>
  <text x="586" y="118" class="svg-tiny">• Fleet Discovery &amp; Flashing</text>
  <text x="586" y="134" class="svg-tiny">• Pipelines, 3D Field &amp; Calibration</text>
  <text x="586" y="150" class="svg-tiny">• LED Studio, Logs &amp; Offline Docs</text>

  <!-- Elastic -->
  <rect x="572" y="198" width="214" height="86" rx="6" fill="var(--surface-1)" stroke="var(--purple)" stroke-width="1.5" />
  <text x="586" y="222" class="svg-title" fill="var(--purple)">Elastic Dashboard</text>
  <text x="586" y="240" class="svg-sub">Match-Day Telemetry &amp; Video</text>
  <text x="586" y="262" class="svg-mono">/CameraPublisher + NT4 Topics</text>

  <!-- Cross-zone links -->
  <line x1="512" y1="112" x2="570" y2="112" stroke="var(--accent)" stroke-width="1.8" marker-start="url(#arr-acc)" marker-end="url(#arr-acc)" />
  <line x1="512" y1="242" x2="570" y2="242" stroke="var(--cyan)" stroke-width="1.8" marker-end="url(#arr-cyan)" />
</svg>`,

  fluCoordinates: `
<svg class="pd-svg" viewBox="0 0 820 300" role="img" aria-label="FLU Coordinate Frame and Camera Mount Extrinsics">
  <defs>
    <marker id="arr-x" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="#ef4444" />
    </marker>
    <marker id="arr-y" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="#22c55e" />
    </marker>
    <marker id="arr-z" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="#3b82f6" />
    </marker>
    <marker id="arr-m" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
  </defs>

  <!-- Left panel: Robot FLU Axes -->
  <rect x="16" y="16" width="420" height="268" rx="8" fill="var(--surface-2)" stroke="var(--border)" />
  <text x="32" y="40" class="svg-zone">ROBOT FRAME (WPILib / FRC Right-Handed FLU)</text>

  <!-- Isometric Chassis Base -->
  <polygon points="120,192 246,154 338,196 212,234" fill="var(--surface-1)" stroke="var(--border-strong)" stroke-width="1.5" />
  <polygon points="120,192 212,234 212,248 120,206" fill="var(--surface-3)" stroke="var(--border)" />
  <polygon points="212,234 338,196 338,210 212,248" fill="var(--surface-3)" stroke="var(--border)" />

  <!-- Robot Origin dot -->
  <circle cx="229" cy="194" r="5" fill="var(--fg)" />
  <text x="172" y="216" class="svg-tiny">Robot Center (0, 0, 0)</text>

  <!-- +X Forward (Red) -->
  <line x1="229" y1="194" x2="348" y2="158" stroke="#ef4444" stroke-width="2.4" marker-end="url(#arr-x)" />
  <text x="352" y="154" class="svg-axis" fill="#ef4444">+X Forward</text>

  <!-- +Y Left (Green) -->
  <line x1="229" y1="194" x2="118" y2="146" stroke="#22c55e" stroke-width="2.4" marker-end="url(#arr-y)" />
  <text x="48" y="142" class="svg-axis" fill="#22c55e">+Y Left</text>

  <!-- +Z Up (Blue) -->
  <line x1="229" y1="194" x2="229" y2="74" stroke="#3b82f6" stroke-width="2.4" marker-end="url(#arr-z)" />
  <text x="238" y="80" class="svg-axis" fill="#3b82f6">+Z Up</text>

  <!-- Camera Mount Block + Extrinsic Vector -->
  <rect x="278" y="102" width="38" height="24" rx="4" fill="var(--accent-soft)" stroke="var(--accent)" stroke-width="1.6" />
  <text x="297" y="118" text-anchor="middle" class="svg-tiny" fill="var(--accent)">CAM</text>
  <line x1="229" y1="194" x2="292" y2="128" stroke="var(--accent)" stroke-width="1.6" stroke-dasharray="4 3" marker-end="url(#arr-m)" />
  <text x="276" y="92" class="svg-mono" fill="var(--accent)">(tx, ty, tz, roll, pitch, yaw)</text>

  <!-- Right panel: Transform Chain -->
  <rect x="454" y="16" width="350" height="268" rx="8" fill="var(--surface-2)" stroke="var(--border)" />
  <text x="470" y="40" class="svg-zone">6-DOF LOCALIZATION TRANSFORM CHAIN</text>

  <rect x="476" y="60" width="306" height="44" rx="5" fill="var(--surface-1)" stroke="var(--cyan)" />
  <text x="490" y="79" class="svg-mono" fill="var(--cyan)">1. Tag Space  T_cam_to_tag</text>
  <text x="490" y="95" class="svg-tiny">SolvePnP SQPnP / IPPE from calibrated intrinsics</text>

  <line x1="629" y1="104" x2="629" y2="124" stroke="var(--fg-muted)" stroke-width="1.6" marker-end="url(#arr-m)" />

  <rect x="476" y="128" width="306" height="44" rx="5" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="490" y="147" class="svg-mono" fill="var(--accent)">2. Robot Space  T_robot_to_cam</text>
  <text x="490" y="163" class="svg-tiny">6-DOF mount extrinsics (FLU meters + degrees)</text>

  <line x1="629" y1="172" x2="629" y2="192" stroke="var(--fg-muted)" stroke-width="1.6" marker-end="url(#arr-m)" />

  <rect x="476" y="196" width="306" height="48" rx="5" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="490" y="216" class="svg-mono" fill="var(--ok)">3. Field Space  T_field_to_robot</text>
  <text x="490" y="233" class="svg-tiny">T_field_tag · (T_cam_tag)⁻¹ · (T_robot_cam)⁻¹</text>

  <text x="476" y="266" class="svg-tiny">Positive Pitch tilts camera nose DOWN · Positive Yaw turns LEFT (CCW)</text>
</svg>`,

  multiSourceFusion: `
<svg class="pd-svg" viewBox="0 0 820 326" role="img" aria-label="Multi-Camera, PhotonVision, Limelight and IMU Fusion Topology">
  <defs>
    <marker id="arr-f" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
    <marker id="arr-fc" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--cyan)" />
    </marker>
  </defs>

  <!-- Column 1: Sources -->
  <text x="20" y="26" class="svg-zone">INPUT SOURCES (NATIVE + EXTERNAL)</text>

  <rect x="20" y="40" width="234" height="44" rx="5" fill="var(--surface-1)" stroke="var(--cyan)" />
  <text x="32" y="59" class="svg-mono" fill="var(--cyan)">styx.camera / styx.mjpeg_source</text>
  <text x="32" y="75" class="svg-tiny">Raze CSI/USB or external HTTP MJPEG</text>

  <rect x="20" y="96" width="234" height="44" rx="5" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="32" y="115" class="svg-mono" fill="var(--accent)">helios.nt4_limelight_source</text>
  <text x="32" y="131" class="svg-tiny">Limelight botpose_wpiblue / MegaTag2</text>

  <rect x="20" y="152" width="234" height="44" rx="5" fill="var(--surface-1)" stroke="var(--purple)" />
  <text x="32" y="171" class="svg-mono" fill="var(--purple)">helios.nt4_photonvision_source</text>
  <text x="32" y="187" class="svg-tiny">PhotonVision NT4 camera pose &amp; tags</text>

  <rect x="20" y="208" width="234" height="44" rx="5" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="32" y="227" class="svg-mono" fill="var(--ok)">helios.orion_pose_source</text>
  <text x="32" y="243" class="svg-tiny">Peer Raze / SystemCore odometry pose</text>

  <rect x="20" y="264" width="234" height="44" rx="5" fill="var(--surface-1)" stroke="var(--border-strong)" />
  <text x="32" y="283" class="svg-mono">helios.orion_imu_source</text>
  <text x="32" y="299" class="svg-tiny">Yaw / Roll / Pitch &amp; angular velocity</text>

  <!-- Middle Processing / Fusion -->
  <rect x="308" y="40" width="170" height="44" rx="5" fill="var(--surface-2)" stroke="var(--cyan)" />
  <text x="320" y="59" class="svg-mono">eidos:apriltag</text>
  <text x="320" y="75" class="svg-tiny">36h11 detect + PnP</text>

  <rect x="308" y="122" width="218" height="148" rx="8" fill="var(--accent-soft)" stroke="var(--accent)" stroke-width="1.8" />
  <text x="322" y="148" class="svg-title" fill="var(--accent)">multi_pose_fuse</text>
  <text x="322" y="166" class="svg-mono">eidos:localization.multi_pose_fuse</text>
  <text x="322" y="190" class="svg-tiny">• Timestamp latency compensation</text>
  <text x="322" y="208" class="svg-tiny">• Ambiguity &amp; Mahalanobis gating</text>
  <text x="322" y="226" class="svg-tiny">• Inverse-variance covariance fusion</text>
  <text x="322" y="244" class="svg-tiny">• IMU heading &amp; tilt constraint</text>

  <!-- Outputs -->
  <rect x="584" y="90" width="216" height="68" rx="6" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.5" />
  <text x="598" y="113" class="svg-title" fill="var(--ok)">Fused Field Pose</text>
  <text x="598" y="131" class="svg-mono">Orion + NT4 Struct Pose3d</text>
  <text x="598" y="147" class="svg-tiny">Consumed by PDLib &amp; SwerveDrive</text>

  <rect x="584" y="188" width="216" height="68" rx="6" fill="var(--surface-1)" stroke="var(--cyan)" stroke-width="1.5" />
  <text x="598" y="211" class="svg-title" fill="var(--cyan)">Atlas 3D &amp; Elastic</text>
  <text x="598" y="229" class="svg-mono">Field Space + Robot Space</text>
  <text x="598" y="245" class="svg-tiny">Live pose, rays &amp; residual HUD</text>

  <!-- Connections -->
  <path d="M 254 62 L 306 62" stroke="var(--cyan)" stroke-width="1.6" marker-end="url(#arr-fc)" />
  <path d="M 393 84 L 393 120" stroke="var(--cyan)" stroke-width="1.6" marker-end="url(#arr-fc)" />
  <path d="M 254 118 C 280 118 282 152 306 152" fill="none" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#arr-f)" />
  <path d="M 254 174 L 306 174" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#arr-f)" />
  <path d="M 254 230 C 280 230 282 210 306 210" fill="none" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#arr-f)" />
  <path d="M 254 286 C 286 286 286 246 306 246" fill="none" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#arr-f)" />

  <path d="M 526 172 C 554 172 554 124 582 124" fill="none" stroke="var(--accent)" stroke-width="1.8" marker-end="url(#arr-f)" />
  <path d="M 526 206 C 554 206 554 222 582 222" fill="none" stroke="var(--cyan)" stroke-width="1.8" marker-end="url(#arr-fc)" />
</svg>`,

  pdlibLifecycle: `
<svg class="pd-svg" viewBox="0 0 820 220" role="img" aria-label="PDLib Zero-Ceremony Signal Lifecycle">
  <defs>
    <marker id="arr-p" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
  </defs>

  <rect x="20" y="34" width="176" height="152" rx="6" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.5" />
  <text x="34" y="60" class="svg-title" fill="var(--accent)">Robot Code</text>
  <text x="34" y="82" class="svg-mono">Java · C++20</text>
  <text x="34" y="98" class="svg-mono">Python · Rust</text>
  <text x="34" y="128" class="svg-tiny">Declare typed Vision,</text>
  <text x="34" y="144" class="svg-tiny">Telemetry &amp; LED handles</text>
  <text x="34" y="160" class="svg-tiny">with zero boilerplate</text>

  <line x1="196" y1="110" x2="238" y2="110" stroke="var(--accent)" stroke-width="1.8" marker-end="url(#arr-p)" />

  <rect x="242" y="34" width="184" height="152" rx="6" fill="var(--surface-1)" stroke="var(--cyan)" stroke-width="1.5" />
  <text x="256" y="60" class="svg-title" fill="var(--cyan)">PDLib Client</text>
  <text x="256" y="84" class="svg-tiny">• Auto-discovers Orion peers</text>
  <text x="256" y="102" class="svg-tiny">• Clock-syncs timestamps</text>
  <text x="256" y="120" class="svg-tiny">• Converts FLU Pose3d</text>
  <text x="256" y="138" class="svg-tiny">• Lock-free ring buffers</text>
  <text x="256" y="156" class="svg-tiny">• Reconnects automatically</text>

  <line x1="426" y1="110" x2="468" y2="110" stroke="var(--accent)" stroke-width="1.8" marker-end="url(#arr-p)" />

  <rect x="472" y="34" width="152" height="152" rx="6" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.5" />
  <text x="486" y="60" class="svg-title" fill="var(--ok)">Orion / NT4</text>
  <text x="486" y="86" class="svg-mono">orion://raze-1</text>
  <text x="486" y="106" class="svg-mono">nt4://:5810</text>
  <text x="486" y="136" class="svg-tiny">Binary CBOR / Struct</text>
  <text x="486" y="152" class="svg-tiny">framing under 1 ms</text>

  <line x1="624" y1="110" x2="660" y2="110" stroke="var(--accent)" stroke-width="1.8" marker-end="url(#arr-p)" />

  <rect x="664" y="34" width="136" height="152" rx="6" fill="var(--surface-1)" stroke="var(--purple)" stroke-width="1.5" />
  <text x="678" y="60" class="svg-title" fill="var(--purple)">Consumers</text>
  <text x="678" y="88" class="svg-tiny">• Swerve Estimator</text>
  <text x="678" y="108" class="svg-tiny">• Atlas Telemetry</text>
  <text x="678" y="128" class="svg-tiny">• Elastic Widgets</text>
  <text x="678" y="148" class="svg-tiny">• Raze LED Ring</text>
</svg>`,

  elasticCameraPublisher: `
<svg class="pd-svg" viewBox="0 0 820 228" role="img" aria-label="NT4 CameraPublisher to Elastic Dashboard Flow">
  <defs>
    <marker id="arr-e" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--cyan)" />
    </marker>
  </defs>

  <rect x="20" y="28" width="224" height="172" rx="6" fill="var(--surface-1)" stroke="var(--cyan)" stroke-width="1.5" />
  <text x="34" y="54" class="svg-title" fill="var(--cyan)">Raze / HeliOS Streamer</text>
  <text x="34" y="76" class="svg-mono">http://raze.local:5801/stream</text>
  <text x="34" y="102" class="svg-tiny">• Hardware JPEG encoder</text>
  <text x="34" y="120" class="svg-tiny">• Configurable FPS &amp; quality</text>
  <text x="34" y="138" class="svg-tiny">• Optional AprilTag &amp; depth overlay</text>
  <text x="34" y="156" class="svg-tiny">• Auto-publishes NT4 metadata</text>

  <line x1="244" y1="114" x2="294" y2="114" stroke="var(--cyan)" stroke-width="1.8" marker-end="url(#arr-e)" />

  <rect x="298" y="28" width="248" height="172" rx="6" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.5" />
  <text x="312" y="54" class="svg-title" fill="var(--accent)">NT4 Server (:5810)</text>
  <text x="312" y="78" class="svg-mono">/CameraPublisher/FrontCam/</text>
  <text x="322" y="98" class="svg-mono">streams = ["mjpg:http://..."]</text>
  <text x="322" y="116" class="svg-mono">source  = "helios:front"</text>
  <text x="322" y="134" class="svg-mono">mode    = "1280x800 MJPEG 30"</text>
  <text x="322" y="152" class="svg-mono">connected = true</text>
  <text x="312" y="180" class="svg-tiny">Hosted by SystemCore or Atlas Local NT4</text>

  <line x1="546" y1="84" x2="594" y2="84" stroke="var(--cyan)" stroke-width="1.8" marker-end="url(#arr-e)" />
  <line x1="546" y1="146" x2="594" y2="146" stroke="var(--cyan)" stroke-width="1.8" marker-end="url(#arr-e)" />

  <rect x="598" y="28" width="202" height="80" rx="6" fill="var(--surface-1)" stroke="var(--purple)" stroke-width="1.5" />
  <text x="612" y="54" class="svg-title" fill="var(--purple)">Elastic Dashboard</text>
  <text x="612" y="74" class="svg-tiny">Drag Camera Stream widget</text>
  <text x="612" y="90" class="svg-tiny">Auto-selects MJPEG URL</text>

  <rect x="598" y="120" width="202" height="80" rx="6" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.5" />
  <text x="612" y="146" class="svg-title" fill="var(--ok)">Atlas Telemetry Grid</text>
  <text x="612" y="166" class="svg-tiny">Live multi-camera tiles +</text>
  <text x="612" y="182" class="svg-tiny">pop-out Stream windows</text>
</svg>`,
} as const;

export type DiagramId = keyof typeof DIAGRAMS;
