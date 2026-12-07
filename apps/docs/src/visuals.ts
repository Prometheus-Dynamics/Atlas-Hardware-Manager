import type { VisualId } from "./types";

// Precision inline SVG technical diagrams styled with Atlas tokens (`--accent` Prometheus Crimson).
export const VISUALS: Record<VisualId, string> = {
  architecture: `
<svg class="pd-svg" viewBox="0 0 820 310" role="img" aria-label="Prometheus Dynamics Ecosystem Architecture">
  <defs>
    <marker id="ar-acc" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
    <marker id="ar-ok" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--ok)" />
    </marker>
    <marker id="ar-info" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--info)" />
    </marker>
  </defs>
  <rect x="14" y="14" width="522" height="282" rx="3" fill="var(--inset)" stroke="var(--border)" stroke-dasharray="4 3" />
  <text x="28" y="34" class="svg-zone">ROBOT NETWORK (10.TE.AM.xx · ETHERNET / USB-NCM / SHM)</text>

  <rect x="30" y="50" width="218" height="104" rx="2" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.4" />
  <text x="44" y="74" class="svg-title" fill="var(--accent-text)">SystemCore</text>
  <text x="44" y="91" class="svg-sub">WPILib Robot Controller</text>
  <rect x="44" y="103" width="190" height="38" rx="2" fill="var(--accent-soft)" stroke="var(--accent)" stroke-opacity="0.4" />
  <text x="53" y="119" class="svg-mono">PDLib (Java / C++20 / Py / Rust)</text>
  <text x="53" y="133" class="svg-tiny">Pose Estimator · CAN-FD · NT4 :5810</text>

  <rect x="300" y="50" width="220" height="104" rx="2" fill="var(--surface-1)" stroke="var(--info)" stroke-width="1.4" />
  <text x="314" y="74" class="svg-title" fill="var(--info)">Raze + HeliOS</text>
  <text x="314" y="91" class="svg-sub">Vision &amp; 6-DOF Localization</text>
  <rect x="314" y="103" width="192" height="38" rx="2" fill="var(--info-soft)" stroke="var(--info)" stroke-opacity="0.4" />
  <text x="323" y="119" class="svg-mono">Styx · Daedalus / Eidos · Lemnos</text>
  <text x="323" y="133" class="svg-tiny">AprilTag · Stereo 3D · IMU · MJPEG</text>

  <rect x="30" y="194" width="490" height="86" rx="2" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.4" />
  <text x="44" y="218" class="svg-title" fill="var(--ok)">Orion Transport (:9200) &amp; NT4 Bridge (:5810)</text>
  <text x="44" y="236" class="svg-sub">Zero-config discovery · Typed actions · Low-latency topics · A/B OTA updates</text>
  <text x="44" y="258" class="svg-mono">Also bridges PhotonVision (:1182 / NT4) &amp; Limelight (botpose_wpiblue)</text>

  <line x1="139" y1="154" x2="139" y2="192" stroke="var(--accent)" stroke-width="1.6" marker-start="url(#ar-acc)" marker-end="url(#ar-acc)" />
  <line x1="410" y1="154" x2="410" y2="192" stroke="var(--info)" stroke-width="1.6" marker-start="url(#ar-info)" marker-end="url(#ar-info)" />
  <line x1="250" y1="102" x2="298" y2="102" stroke="var(--ok)" stroke-width="1.6" marker-start="url(#ar-ok)" marker-end="url(#ar-ok)" />
  <text x="274" y="92" text-anchor="middle" class="svg-tiny">Pose3d</text>

  <rect x="554" y="14" width="252" height="282" rx="3" fill="var(--inset)" stroke="var(--border)" stroke-dasharray="4 3" />
  <text x="568" y="34" class="svg-zone">DRIVER STATION / PIT LAPTOP</text>

  <rect x="570" y="50" width="220" height="114" rx="2" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.4" />
  <text x="584" y="74" class="svg-title" fill="var(--accent-text)">Atlas Desktop &amp; Web (:5800)</text>
  <text x="584" y="91" class="svg-sub">Unified Hardware Cockpit</text>
  <text x="584" y="111" class="svg-tiny">• Discovery, Flashing &amp; A/B Slots</text>
  <text x="584" y="127" class="svg-tiny">• Pipelines, Calibration &amp; 3D Field</text>
  <text x="584" y="143" class="svg-tiny">• LED Studio, Telemetry &amp; Docs</text>

  <rect x="570" y="194" width="220" height="86" rx="2" fill="var(--surface-1)" stroke="var(--border-strong)" stroke-width="1.3" />
  <text x="584" y="218" class="svg-title">Elastic / Glass Dashboard</text>
  <text x="584" y="236" class="svg-sub">Match-Day Video &amp; Telemetry</text>
  <text x="584" y="258" class="svg-mono">/CameraPublisher + NT4 Topics</text>

  <line x1="522" y1="104" x2="568" y2="104" stroke="var(--accent)" stroke-width="1.6" marker-start="url(#ar-acc)" marker-end="url(#ar-acc)" />
  <line x1="522" y1="238" x2="568" y2="238" stroke="var(--info)" stroke-width="1.6" marker-end="url(#ar-info)" />
</svg>`,

  razeHardware: `
<svg class="pd-svg" viewBox="0 0 820 296" role="img" aria-label="Raze Hardware Block Diagram">
  <rect x="16" y="16" width="788" height="264" rx="3" fill="var(--inset)" stroke="var(--border)" />
  <text x="32" y="38" class="svg-zone">RAZE VISION CAMERA — INTEGRATED HARDWARE ARCHITECTURE</text>

  <!-- Central Vision Compute -->
  <rect x="296" y="64" width="228" height="122" rx="2" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.6" />
  <text x="314" y="90" class="svg-title" fill="var(--accent-text)">Quad-Core 64-bit ARM SoC</text>
  <text x="314" y="109" class="svg-sub">Dedicated Vision Compute + Hardware ISP</text>
  <text x="314" y="128" class="svg-mono">HeliOS A/B 16 GB Internal eMMC</text>
  <text x="314" y="146" class="svg-tiny">• Hardware JPEG / video stream encode</text>
  <text x="314" y="163" class="svg-tiny">• lemnosd · styx · daedalusd · orion</text>

  <!-- Left: Vision & Sensors -->
  <rect x="34" y="54" width="218" height="58" rx="2" fill="var(--surface-1)" stroke="var(--info)" />
  <text x="46" y="75" class="svg-mono" fill="var(--info)">Global-Shutter Optical Sensor</text>
  <text x="46" y="92" class="svg-tiny">1280×800 up to 120 FPS · Zero rolling</text>
  <text x="46" y="105" class="svg-tiny">shutter distortion on fast swerve spins</text>

  <rect x="34" y="122" width="218" height="58" rx="2" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="46" y="143" class="svg-mono" fill="var(--ok)">Integrated 6-Axis IMU + 3-Axis Mag</text>
  <text x="46" y="160" class="svg-tiny">High-rate gyro/accel + magnetometer</text>
  <text x="46" y="173" class="svg-tiny">On-board orientation → 6-DOF heading</text>

  <rect x="34" y="190" width="218" height="68" rx="2" fill="var(--surface-1)" stroke="var(--warn)" />
  <text x="46" y="211" class="svg-mono" fill="var(--warn)">Wide DC Power + Telemetry</text>
  <text x="46" y="228" class="svg-tiny">5 V – 24 V DC robot input (12 V nom.)</text>
  <text x="46" y="242" class="svg-tiny">Built-in voltage, current &amp; watt sensing</text>

  <!-- Right: I/O & Ring -->
  <rect x="568" y="54" width="218" height="58" rx="2" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="580" y="75" class="svg-mono" fill="var(--accent-text)">16-LED Addressable RGBW Ring</text>
  <text x="580" y="92" class="svg-tiny">Hardware status + illumination lamp +</text>
  <text x="580" y="105" class="svg-tiny">LED Studio / PDLib custom animations</text>

  <rect x="568" y="122" width="218" height="58" rx="2" fill="var(--surface-1)" stroke="var(--border-strong)" />
  <text x="580" y="143" class="svg-mono">Gigabit Ethernet + PoE</text>
  <text x="580" y="160" class="svg-tiny">Single-cable FRC radio/switch link</text>
  <text x="580" y="173" class="svg-tiny">Orion :9200 · Web :5800 · MJPEG</text>

  <rect x="568" y="190" width="218" height="68" rx="2" fill="var(--surface-1)" stroke="var(--border-strong)" />
  <text x="580" y="211" class="svg-mono">USB-C (Boot/NCM) + USB Host</text>
  <text x="580" y="228" class="svg-tiny">Direct laptop tether, USB Boot flash,</text>
  <text x="580" y="242" class="svg-tiny">&amp; hot-plug UVC / stereo cameras</text>

  <!-- Bottom thermal strip -->
  <rect x="296" y="202" width="228" height="56" rx="2" fill="var(--surface-2)" stroke="var(--border)" />
  <text x="312" y="223" class="svg-mono">CNC Anodized Thermal Chassis</text>
  <text x="312" y="240" class="svg-tiny">Direct chassis heat coupling · rigid</text>
  <text x="312" y="252" class="svg-tiny">mounting prevents extrinsic drift</text>

  <!-- Lines -->
  <line x1="252" y1="83" x2="296" y2="95" stroke="var(--info)" stroke-width="1.5" />
  <line x1="252" y1="151" x2="296" y2="140" stroke="var(--ok)" stroke-width="1.5" />
  <line x1="252" y1="224" x2="296" y2="175" stroke="var(--warn)" stroke-width="1.5" />
  <line x1="524" y1="95" x2="568" y2="83" stroke="var(--accent)" stroke-width="1.5" />
  <line x1="524" y1="140" x2="568" y2="151" stroke="var(--fg-muted)" stroke-width="1.5" />
  <line x1="524" y1="175" x2="568" y2="224" stroke="var(--fg-muted)" stroke-width="1.5" />
</svg>`,

  bootFlashFlow: `
<svg class="pd-svg" viewBox="0 0 820 220" role="img" aria-label="First-Time Flashing and USB Boot Mode Flow">
  <defs>
    <marker id="ar-bf" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
  </defs>
  <rect x="16" y="24" width="174" height="172" rx="2" fill="var(--surface-1)" stroke="var(--border-strong)" />
  <text x="28" y="48" class="svg-zone">STEP 1 · ENTER BOOT</text>
  <text x="28" y="72" class="svg-title">USB Boot Mode</text>
  <text x="28" y="96" class="svg-tiny">Option A (Hardware):</text>
  <text x="28" y="111" class="svg-tiny">Hold BOOT button while</text>
  <text x="28" y="125" class="svg-tiny">plugging in USB-C cable.</text>
  <text x="28" y="149" class="svg-tiny">Option B (Buttonless):</text>
  <text x="28" y="165" class="svg-mono" fill="var(--accent-text)">atlas usb-boot &lt;id&gt;</text>

  <line x1="190" y1="110" x2="218" y2="110" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#ar-bf)" />

  <rect x="222" y="24" width="182" height="172" rx="2" fill="var(--surface-1)" stroke="var(--info)" />
  <text x="234" y="48" class="svg-zone">STEP 2 · RPIBOOT</text>
  <text x="234" y="72" class="svg-title" fill="var(--info)">Atlas Flasher Stage</text>
  <text x="234" y="96" class="svg-tiny">• Atlas detects Boot ROM</text>
  <text x="234" y="114" class="svg-tiny">• Uploads signed flasher</text>
  <text x="234" y="132" class="svg-tiny">• Ring: warm white breath</text>
  <text x="234" y="150" class="svg-tiny">• Verifies .flash SHA-256</text>
  <text x="234" y="168" class="svg-tiny">  &amp; trusted key signature</text>

  <line x1="404" y1="110" x2="432" y2="110" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#ar-bf)" />

  <rect x="436" y="24" width="178" height="172" rx="2" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="448" y="48" class="svg-zone">STEP 3 · WRITE &amp; VERIFY</text>
  <text x="448" y="72" class="svg-title" fill="var(--ok)">eMMC Partitioning</text>
  <text x="448" y="96" class="svg-mono">Slot A  (Active OS)</text>
  <text x="448" y="114" class="svg-mono">Slot B  (Standby OS)</text>
  <text x="448" y="132" class="svg-mono">/data   (Calib + Config)</text>
  <text x="448" y="154" class="svg-tiny">Ring: green fill → yellow</text>
  <text x="448" y="169" class="svg-tiny">verify chase → solid green</text>

  <line x1="614" y1="110" x2="642" y2="110" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#ar-bf)" />

  <rect x="646" y="24" width="158" height="172" rx="2" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="658" y="48" class="svg-zone">STEP 4 · READY</text>
  <text x="658" y="72" class="svg-title" fill="var(--accent-text)">Auto Reboot</text>
  <text x="658" y="96" class="svg-tiny">• Boots HeliOS cleanly</text>
  <text x="658" y="114" class="svg-tiny">• Appears in Atlas via</text>
  <text x="658" y="129" class="svg-tiny">  USB-NCM &amp; Ethernet</text>
  <text x="658" y="150" class="svg-tiny">• Preserves /data unless</text>
  <text x="658" y="165" class="svg-mono">--wipe</text><text x="708" y="165" class="svg-tiny"> is checked</text>
</svg>`,

  otaRollback: `
<svg class="pd-svg" viewBox="0 0 820 218" role="img" aria-label="A/B Slot OTA Update and Hardware Watchdog Rollback">
  <defs>
    <marker id="ar-ot" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--ok)" />
    </marker>
    <marker id="ar-rb" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
  </defs>
  <rect x="20" y="34" width="176" height="114" rx="2" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.4" />
  <text x="34" y="58" class="svg-title" fill="var(--ok)">1. Active Slot A</text>
  <text x="34" y="78" class="svg-tiny">Board stays running.</text>
  <text x="34" y="96" class="svg-tiny">Signed .flash streams</text>
  <text x="34" y="112" class="svg-tiny">over Orion into</text>
  <text x="34" y="128" class="svg-mono">inactive Slot B</text>

  <line x1="196" y1="91" x2="244" y2="91" stroke="var(--ok)" stroke-width="1.6" marker-end="url(#ar-ot)" />

  <rect x="248" y="34" width="194" height="114" rx="2" fill="var(--surface-1)" stroke="var(--warn)" stroke-width="1.4" />
  <text x="262" y="58" class="svg-title" fill="var(--warn)">2. Trial Boot Slot B</text>
  <text x="262" y="78" class="svg-tiny">Bootloader arms one-shot</text>
  <text x="262" y="96" class="svg-tiny">trial flag + HW watchdog.</text>
  <text x="262" y="116" class="svg-mono">lemnosd + orion health</text>
  <text x="262" y="132" class="svg-tiny">must pass self-check.</text>

  <line x1="442" y1="68" x2="508" y2="68" stroke="var(--ok)" stroke-width="1.6" marker-end="url(#ar-ot)" />
  <text x="475" y="58" text-anchor="middle" class="svg-tiny" fill="var(--ok)">Healthy</text>

  <rect x="512" y="24" width="288" height="72" rx="2" fill="var(--ok-soft)" stroke="var(--ok)" />
  <text x="526" y="48" class="svg-title" fill="var(--ok)">3A. Commit Slot B Permanent</text>
  <text x="526" y="68" class="svg-tiny">Slot B becomes default; Slot A stays intact</text>
  <text x="526" y="83" class="svg-tiny">as instant fallback for 1-click revert in Atlas.</text>

  <line x1="442" y1="122" x2="508" y2="148" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#ar-rb)" />
  <text x="476" y="154" text-anchor="middle" class="svg-tiny" fill="var(--accent-text)">Fault / Timeout</text>

  <rect x="512" y="118" width="288" height="74" rx="2" fill="var(--accent-soft)" stroke="var(--accent)" />
  <text x="526" y="142" class="svg-title" fill="var(--accent-text)">3B. Automatic Rollback → Slot A</text>
  <text x="526" y="162" class="svg-tiny">Watchdog resets board cleanly back into</text>
  <text x="526" y="177" class="svg-tiny">known-good Slot A; crash dump saved to pstore.</text>
</svg>`,

  calibrationCoverage: `
<svg class="pd-svg" viewBox="0 0 820 260" role="img" aria-label="Intrinsic Camera Calibration Coverage Guide">
  <rect x="16" y="16" width="424" height="228" rx="2" fill="var(--inset)" stroke="var(--border)" />
  <text x="30" y="37" class="svg-zone">CAMERA SENSOR COVERAGE TARGET (15–25 FRAMES)</text>

  <!-- Sensor Frame -->
  <rect x="34" y="50" width="388" height="176" rx="2" fill="#0b0e13" stroke="var(--border-strong)" />
  <line x1="228" y1="50" x2="228" y2="226" stroke="var(--hairline)" stroke-dasharray="3 3" />
  <line x1="34" y1="138" x2="422" y2="138" stroke="var(--hairline)" stroke-dasharray="3 3" />

  <!-- Corner tilted ChArUco samples -->
  <g transform="translate(52,64) rotate(-14)">
    <rect width="62" height="44" fill="var(--ok-soft)" stroke="var(--ok)" stroke-width="1.2" />
    <text x="8" y="26" class="svg-mono" fill="var(--ok)">TL ±30°</text>
  </g>
  <g transform="translate(336,58) rotate(12)">
    <rect width="62" height="44" fill="var(--ok-soft)" stroke="var(--ok)" stroke-width="1.2" />
    <text x="8" y="26" class="svg-mono" fill="var(--ok)">TR ±30°</text>
  </g>
  <g transform="translate(56,162) rotate(10)">
    <rect width="62" height="44" fill="var(--ok-soft)" stroke="var(--ok)" stroke-width="1.2" />
    <text x="8" y="26" class="svg-mono" fill="var(--ok)">BL ±30°</text>
  </g>
  <g transform="translate(330,164) rotate(-12)">
    <rect width="62" height="44" fill="var(--ok-soft)" stroke="var(--ok)" stroke-width="1.2" />
    <text x="8" y="26" class="svg-mono" fill="var(--ok)">BR ±30°</text>
  </g>
  <g transform="translate(178,108)">
    <rect width="98" height="60" fill="var(--accent-soft)" stroke="var(--accent)" stroke-width="1.4" />
    <text x="12" y="34" class="svg-mono" fill="var(--accent-text)">CENTER NEAR/FAR</text>
  </g>

  <!-- Right guidelines -->
  <rect x="458" y="16" width="346" height="228" rx="2" fill="var(--surface-1)" stroke="var(--border)" />
  <text x="474" y="40" class="svg-zone">REPROJECTION RMS ERROR SCALE</text>

  <rect x="474" y="56" width="314" height="42" rx="2" fill="var(--ok-soft)" stroke="var(--ok)" />
  <text x="486" y="75" class="svg-mono" fill="var(--ok)">&lt; 0.35 px  —  EXCELLENT (Competition Ready)</text>
  <text x="486" y="90" class="svg-tiny">Sub-centimeter AprilTag accuracy at 3–5 meters.</text>

  <rect x="474" y="108" width="314" height="42" rx="2" fill="var(--warn-soft)" stroke="var(--warn)" />
  <text x="486" y="127" class="svg-mono" fill="var(--warn)">0.35 – 0.80 px  —  ACCEPTABLE</text>
  <text x="486" y="142" class="svg-tiny">Usable; add corner shots or tighten focus to improve.</text>

  <rect x="474" y="160" width="314" height="42" rx="2" fill="var(--accent-soft)" stroke="var(--accent)" />
  <text x="486" y="179" class="svg-mono" fill="var(--accent-text)">&gt; 1.00 px  —  RECAPTURE REQUIRED</text>
  <text x="486" y="194" class="svg-tiny">Check target flatness, square size (mm), or motion blur.</text>

  <text x="474" y="226" class="svg-tiny">Calibrations are stored per camera + resolution in /data.</text>
</svg>`,

  fluCoordinates: `
<svg class="pd-svg" viewBox="0 0 820 292" role="img" aria-label="WPILib FLU Coordinate Frame and Camera Mount Extrinsics">
  <defs>
    <marker id="ar-x" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M 0 1 L 10 5 L 0 9 z" fill="#ef4444" /></marker>
    <marker id="ar-y" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M 0 1 L 10 5 L 0 9 z" fill="#10b981" /></marker>
    <marker id="ar-z" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M 0 1 L 10 5 L 0 9 z" fill="#3b82f6" /></marker>
    <marker id="ar-mc" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" /></marker>
  </defs>

  <rect x="14" y="14" width="424" height="264" rx="2" fill="var(--inset)" stroke="var(--border)" />
  <text x="28" y="36" class="svg-zone">ROBOT FRAME (WPILib / FRC RIGHT-HANDED FLU)</text>

  <polygon points="118,188 244,150 338,192 212,230" fill="var(--surface-1)" stroke="var(--border-strong)" stroke-width="1.4" />
  <polygon points="118,188 212,230 212,244 118,202" fill="var(--surface-2)" stroke="var(--border)" />
  <polygon points="212,230 338,192 338,206 212,244" fill="var(--surface-2)" stroke="var(--border)" />

  <circle cx="228" cy="190" r="4.5" fill="var(--fg)" />
  <text x="166" y="213" class="svg-tiny">Robot Center (0, 0, 0)</text>

  <line x1="228" y1="190" x2="348" y2="154" stroke="#ef4444" stroke-width="2.2" marker-end="url(#ar-x)" />
  <text x="352" y="150" class="svg-axis" fill="#ef4444">+X Forward</text>

  <line x1="228" y1="190" x2="116" y2="142" stroke="#10b981" stroke-width="2.2" marker-end="url(#ar-y)" />
  <text x="48" y="138" class="svg-axis" fill="#10b981">+Y Left</text>

  <line x1="228" y1="190" x2="228" y2="70" stroke="#3b82f6" stroke-width="2.2" marker-end="url(#ar-z)" />
  <text x="236" y="76" class="svg-axis" fill="#3b82f6">+Z Up</text>

  <rect x="278" y="98" width="42" height="24" rx="2" fill="var(--accent-soft)" stroke="var(--accent)" stroke-width="1.4" />
  <text x="299" y="114" text-anchor="middle" class="svg-mono" fill="var(--accent-text)">CAM</text>
  <line x1="228" y1="190" x2="292" y2="124" stroke="var(--accent)" stroke-width="1.5" stroke-dasharray="4 3" marker-end="url(#ar-mc)" />
  <text x="268" y="88" class="svg-mono" fill="var(--accent-text)">(tx, ty, tz, r, p, y)</text>

  <rect x="454" y="14" width="352" height="264" rx="2" fill="var(--surface-1)" stroke="var(--border)" />
  <text x="470" y="36" class="svg-zone">6-DOF LOCALIZATION TRANSFORM CHAIN</text>

  <rect x="474" y="54" width="312" height="46" rx="2" fill="var(--inset)" stroke="var(--info)" />
  <text x="488" y="74" class="svg-mono" fill="var(--info)">1. Tag Space   T_cam_to_tag</text>
  <text x="488" y="90" class="svg-tiny">IPPE / SQPnP from calibrated intrinsics</text>

  <line x1="630" y1="100" x2="630" y2="120" stroke="var(--fg-muted)" stroke-width="1.5" marker-end="url(#ar-mc)" />

  <rect x="474" y="124" width="312" height="46" rx="2" fill="var(--inset)" stroke="var(--accent)" />
  <text x="488" y="144" class="svg-mono" fill="var(--accent-text)">2. Robot Space  T_robot_to_cam</text>
  <text x="488" y="160" class="svg-tiny">6-DOF mount extrinsics (meters + deg)</text>

  <line x1="630" y1="170" x2="630" y2="190" stroke="var(--fg-muted)" stroke-width="1.5" marker-end="url(#ar-mc)" />

  <rect x="474" y="194" width="312" height="48" rx="2" fill="var(--inset)" stroke="var(--ok)" />
  <text x="488" y="214" class="svg-mono" fill="var(--ok)">3. Field Space  T_field_to_robot</text>
  <text x="488" y="231" class="svg-tiny">T_field_tag · (T_cam_tag)⁻¹ · (T_robot_cam)⁻¹</text>

  <text x="474" y="264" class="svg-tiny">+Pitch tilts nose DOWN · +Yaw turns LEFT (CCW)</text>
</svg>`,

  pipelinePresets: `
<svg class="pd-svg" viewBox="0 0 820 230" role="img" aria-label="Built-In Vision Pipeline Presets">
  <defs>
    <marker id="ar-pp" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
  </defs>
  <!-- Row 1: apriltag-live -->
  <text x="20" y="26" class="svg-zone">PRESET: apriltag-live  (60–120 FPS COMPETITION LOCALIZATION)</text>
  <rect x="20" y="38" width="150" height="46" rx="2" fill="var(--surface-1)" stroke="var(--info)" />
  <text x="32" y="58" class="svg-mono" fill="var(--info)">styx.source</text>
  <text x="32" y="73" class="svg-tiny">Global-Shutter 1280×800</text>
  <line x1="170" y1="61" x2="206" y2="61" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-pp)" />

  <rect x="210" y="38" width="174" height="46" rx="2" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="222" y="58" class="svg-mono" fill="var(--accent-text)">eidos:detectors.aruco</text>
  <text x="222" y="73" class="svg-tiny">36h11 + subpixel + IPPE</text>
  <line x1="384" y1="61" x2="420" y2="61" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-pp)" />

  <rect x="424" y="38" width="182" height="46" rx="2" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="436" y="58" class="svg-mono" fill="var(--ok)">eidos:localization.imu_fuse</text>
  <text x="436" y="73" class="svg-tiny">On-board IMU + field map</text>
  <line x1="606" y1="61" x2="642" y2="61" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-pp)" />

  <rect x="646" y="38" width="154" height="46" rx="2" fill="var(--surface-2)" stroke="var(--border-strong)" />
  <text x="658" y="58" class="svg-mono">Host Bridge Out</text>
  <text x="658" y="73" class="svg-tiny">Orion + NT4 + MJPEG</text>

  <!-- Row 2: stereo-mapping-3d-live -->
  <text x="20" y="128" class="svg-zone">PRESET: stereo-mapping-3d-live  (DENSE STEREO DEPTH + LIVE 3D MAP)</text>
  <rect x="20" y="140" width="150" height="54" rx="2" fill="var(--surface-1)" stroke="var(--info)" />
  <text x="32" y="160" class="svg-mono" fill="var(--info)">styx.stereo_source</text>
  <text x="32" y="176" class="svg-tiny">or split_sbs (L | R)</text>
  <line x1="170" y1="167" x2="206" y2="167" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-pp)" />

  <rect x="210" y="140" width="174" height="54" rx="2" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="222" y="160" class="svg-mono" fill="var(--accent-text)">eidos:depth.stereo</text>
  <text x="222" y="176" class="svg-tiny">SGBM disparity → depth</text>
  <line x1="384" y1="167" x2="420" y2="167" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-pp)" />

  <rect x="424" y="140" width="182" height="54" rx="2" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="436" y="160" class="svg-mono" fill="var(--ok)">eidos:mapping.live_map</text>
  <text x="436" y="176" class="svg-tiny">Voxel 3D integrator + pose</text>
  <line x1="606" y1="167" x2="642" y2="167" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-pp)" />

  <rect x="646" y="140" width="154" height="54" rx="2" fill="var(--surface-2)" stroke="var(--border-strong)" />
  <text x="658" y="160" class="svg-mono">export.depth / map</text>
  <text x="658" y="176" class="svg-tiny">Robot &amp; Field Space 3D</text>
</svg>`,

  apriltagPipeline: `
<svg class="pd-svg" viewBox="0 0 820 162" role="img" aria-label="AprilTag Fiducial Detection and 6-DOF Solve Pipeline">
  <defs>
    <marker id="ar-at" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
  </defs>
  <rect x="14" y="28" width="140" height="106" rx="2" fill="var(--surface-1)" stroke="var(--border-strong)" />
  <text x="26" y="50" class="svg-zone">STAGE 1</text>
  <text x="26" y="72" class="svg-title">Quad Detect</text>
  <text x="26" y="92" class="svg-tiny">Adaptive threshold +</text>
  <text x="26" y="106" class="svg-tiny">line segments + 4-edge</text>
  <text x="26" y="120" class="svg-tiny">convex quad clustering</text>

  <line x1="154" y1="81" x2="176" y2="81" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-at)" />

  <rect x="180" y="28" width="140" height="106" rx="2" fill="var(--surface-1)" stroke="var(--info)" />
  <text x="192" y="50" class="svg-zone">STAGE 2</text>
  <text x="192" y="72" class="svg-title" fill="var(--info)">Bit Decode</text>
  <text x="192" y="92" class="svg-tiny">Homography warp into</text>
  <text x="192" y="106" class="svg-tiny">6×6 bit grid; Hamming</text>
  <text x="192" y="120" class="svg-tiny">decode (36h11 / 16h5)</text>

  <line x1="320" y1="81" x2="342" y2="81" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-at)" />

  <rect x="346" y="28" width="140" height="106" rx="2" fill="var(--surface-1)" stroke="var(--warn)" />
  <text x="358" y="50" class="svg-zone">STAGE 3</text>
  <text x="358" y="72" class="svg-title" fill="var(--warn)">Subpixel Refine</text>
  <text x="358" y="92" class="svg-tiny">Gradient saddle-point</text>
  <text x="358" y="106" class="svg-tiny">corner fit to &lt; 0.05 px</text>
  <text x="358" y="120" class="svg-tiny">precision before PnP</text>

  <line x1="486" y1="81" x2="508" y2="81" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-at)" />

  <rect x="512" y="28" width="140" height="106" rx="2" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="524" y="50" class="svg-zone">STAGE 4</text>
  <text x="524" y="72" class="svg-title" fill="var(--accent-text)">IPPE 6-DOF</text>
  <text x="524" y="92" class="svg-tiny">Planar PnP returns two</text>
  <text x="524" y="106" class="svg-tiny">solutions + ambiguity</text>
  <text x="524" y="120" class="svg-tiny">ratio (e₁ / e₂)</text>

  <line x1="652" y1="81" x2="674" y2="81" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-at)" />

  <rect x="678" y="28" width="128" height="106" rx="2" fill="var(--ok-soft)" stroke="var(--ok)" />
  <text x="690" y="50" class="svg-zone">STAGE 5</text>
  <text x="690" y="72" class="svg-title" fill="var(--ok)">Field Solver</text>
  <text x="690" y="92" class="svg-tiny">Joint multi-tag</text>
  <text x="690" y="106" class="svg-tiny">SQPnP eliminates</text>
  <text x="690" y="120" class="svg-tiny">planar flip errors</text>
</svg>`,

  stereoSlam: `
<svg class="pd-svg" viewBox="0 0 820 198" role="img" aria-label="Stereo Depth and Live 3D Reconstruction Flow">
  <defs>
    <linearGradient id="depth-grad" x1="0%" y1="0%" x2="100%" y2="0%">
      <stop offset="0%" stop-color="#e5484d" />
      <stop offset="45%" stop-color="#f59e0b" />
      <stop offset="75%" stop-color="#10b981" />
      <stop offset="100%" stop-color="#3b82f6" />
    </linearGradient>
    <marker id="ar-st" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
  </defs>
  <rect x="16" y="24" width="174" height="150" rx="2" fill="var(--surface-1)" stroke="var(--info)" />
  <text x="28" y="46" class="svg-mono" fill="var(--info)">1. Stereo L | R</text>
  <rect x="28" y="58" width="72" height="52" fill="var(--inset)" stroke="var(--border-strong)" />
  <rect x="104" y="58" width="72" height="52" fill="var(--inset)" stroke="var(--border-strong)" />
  <text x="58" y="88" class="svg-mono">L</text>
  <text x="134" y="88" class="svg-mono">R</text>
  <text x="28" y="130" class="svg-tiny">Dual CSI / UVC or</text>
  <text x="28" y="145" class="svg-mono">eidos:stereo.split_sbs</text>
  <text x="28" y="160" class="svg-tiny">Rectified epipolar rows</text>

  <line x1="190" y1="99" x2="216" y2="99" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-st)" />

  <rect x="220" y="24" width="176" height="150" rx="2" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="232" y="46" class="svg-mono" fill="var(--accent-text)">2. Disparity → Depth</text>
  <rect x="232" y="58" width="152" height="30" rx="2" fill="url(#depth-grad)" />
  <text x="232" y="104" class="svg-tiny">Near 0.4 m           Far 6.0 m</text>
  <text x="232" y="126" class="svg-mono">Z = (f · B) / d</text>
  <text x="232" y="144" class="svg-tiny">f = focal px · B = baseline m</text>
  <text x="232" y="159" class="svg-tiny">SGBM uniqueness filter</text>

  <line x1="396" y1="99" x2="422" y2="99" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-st)" />

  <rect x="426" y="24" width="178" height="150" rx="2" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="438" y="46" class="svg-mono" fill="var(--ok)">3. 3D Point Cloud</text>
  <text x="438" y="72" class="svg-tiny">Back-project depth into</text>
  <text x="438" y="88" class="svg-tiny">metric camera XYZ →</text>
  <text x="438" y="104" class="svg-tiny">Robot Space live cloud.</text>
  <text x="438" y="130" class="svg-mono">eidos:export.depth_json</text>
  <text x="438" y="148" class="svg-tiny">Live HUD point counter</text>

  <line x1="604" y1="99" x2="630" y2="99" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-st)" />

  <rect x="634" y="24" width="170" height="150" rx="2" fill="var(--surface-1)" stroke="var(--border-strong)" />
  <text x="646" y="46" class="svg-mono">4. Field SLAM Map</text>
  <text x="646" y="72" class="svg-tiny">Transform clouds by</text>
  <text x="646" y="88" class="svg-tiny">6-DOF field pose into</text>
  <text x="646" y="104" class="svg-tiny">voxelized 3D map.</text>
  <text x="646" y="130" class="svg-mono">eidos:mapping.live_map</text>
  <text x="646" y="148" class="svg-mono">eidos:export.map_json</text>
</svg>`,

  multiSourceFusion: `
<svg class="pd-svg" viewBox="0 0 820 322" role="img" aria-label="Multi-Camera, PhotonVision, Limelight and IMU Fusion Topology">
  <defs>
    <marker id="ar-mf" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" /></marker>
    <marker id="ar-mi" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M 0 1 L 10 5 L 0 9 z" fill="var(--info)" /></marker>
  </defs>
  <text x="18" y="24" class="svg-zone">NATIVE &amp; EXTERNAL POSE / SENSOR SOURCES</text>

  <rect x="18" y="38" width="238" height="44" rx="2" fill="var(--surface-1)" stroke="var(--info)" />
  <text x="30" y="57" class="svg-mono" fill="var(--info)">styx.source / styx.mjpeg_source</text>
  <text x="30" y="72" class="svg-tiny">Local CSI/USB or remote HTTP MJPEG</text>

  <rect x="18" y="94" width="238" height="44" rx="2" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="30" y="113" class="svg-mono" fill="var(--accent-text)">helios.nt4_limelight_source</text>
  <text x="30" y="128" class="svg-tiny">Limelight botpose_wpiblue / MegaTag2</text>

  <rect x="18" y="150" width="238" height="44" rx="2" fill="var(--surface-1)" stroke="var(--warn)" />
  <text x="30" y="169" class="svg-mono" fill="var(--warn)">helios.nt4_photonvision_source</text>
  <text x="30" y="184" class="svg-tiny">PhotonVision NT4 struct:Pose3d &amp; tags</text>

  <rect x="18" y="206" width="238" height="44" rx="2" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="30" y="225" class="svg-mono" fill="var(--ok)">helios.orion_pose_source</text>
  <text x="30" y="240" class="svg-tiny">Peer Raze cameras &amp; SystemCore odom</text>

  <rect x="18" y="262" width="238" height="44" rx="2" fill="var(--surface-1)" stroke="var(--border-strong)" />
  <text x="30" y="281" class="svg-mono">helios.orion_imu_source</text>
  <text x="30" y="296" class="svg-tiny">High-rate yaw/pitch/roll + gyro coasting</text>

  <rect x="308" y="38" width="176" height="44" rx="2" fill="var(--surface-2)" stroke="var(--info)" />
  <text x="320" y="57" class="svg-mono">eidos:apriltag</text>
  <text x="320" y="72" class="svg-tiny">36h11 detect + IPPE solve</text>

  <rect x="308" y="118" width="224" height="150" rx="2" fill="var(--accent-soft)" stroke="var(--accent)" stroke-width="1.6" />
  <text x="322" y="143" class="svg-title" fill="var(--accent-text)">multi_pose_fuse</text>
  <text x="322" y="161" class="svg-mono">eidos:localization.multi_pose_fuse</text>
  <text x="322" y="185" class="svg-tiny">• Timestamp latency alignment</text>
  <text x="322" y="203" class="svg-tiny">• Ambiguity &amp; Mahalanobis outlier gate</text>
  <text x="322" y="221" class="svg-tiny">• Inverse-variance covariance blend</text>
  <text x="322" y="239" class="svg-tiny">• IMU heading coasting between tags</text>

  <rect x="586" y="88" width="216" height="68" rx="2" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.4" />
  <text x="600" y="111" class="svg-title" fill="var(--ok)">Fused Robot Pose3d</text>
  <text x="600" y="129" class="svg-mono">Orion + NT4 Struct Topic</text>
  <text x="600" y="145" class="svg-tiny">Consumed by PDLib &amp; Swerve</text>

  <rect x="586" y="186" width="216" height="68" rx="2" fill="var(--surface-1)" stroke="var(--info)" stroke-width="1.4" />
  <text x="600" y="209" class="svg-title" fill="var(--info)">Atlas 3D &amp; Elastic</text>
  <text x="600" y="227" class="svg-mono">Field Space + Robot Space</text>
  <text x="600" y="243" class="svg-tiny">Live pose, rays &amp; residual HUD</text>

  <path d="M 256 60 L 306 60" stroke="var(--info)" stroke-width="1.5" marker-end="url(#ar-mi)" />
  <path d="M 396 82 L 396 116" stroke="var(--info)" stroke-width="1.5" marker-end="url(#ar-mi)" />
  <path d="M 256 116 C 280 116 284 148 306 148" fill="none" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-mf)" />
  <path d="M 256 172 L 306 172" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-mf)" />
  <path d="M 256 228 C 282 228 284 208 306 208" fill="none" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-mf)" />
  <path d="M 256 284 C 288 284 288 244 306 244" fill="none" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-mf)" />
  <path d="M 532 168 C 558 168 558 122 584 122" fill="none" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#ar-mf)" />
  <path d="M 532 204 C 558 204 558 220 584 220" fill="none" stroke="var(--info)" stroke-width="1.6" marker-end="url(#ar-mi)" />
</svg>`,

  pdlibLifecycle: `
<svg class="pd-svg" viewBox="0 0 820 206" role="img" aria-label="PDLib Signal Refresh and Freshness Lifecycle">
  <defs>
    <marker id="ar-pd" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" /></marker>
  </defs>
  <rect x="16" y="28" width="182" height="150" rx="2" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.4" />
  <text x="30" y="54" class="svg-title" fill="var(--accent-text)">1. Zero-connect() Init</text>
  <text x="30" y="76" class="svg-mono">new RazeCamera("front")</text>
  <text x="30" y="96" class="svg-tiny">Resolves by IP, mDNS</text>
  <text x="30" y="112" class="svg-tiny">hostname, friendly name,</text>
  <text x="30" y="128" class="svg-tiny">or Orion board ID.</text>
  <text x="30" y="152" class="svg-tiny">Reconnects silently on</text>
  <text x="30" y="166" class="svg-tiny">cable/power cycles.</text>

  <line x1="198" y1="103" x2="230" y2="103" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-pd)" />

  <rect x="234" y="28" width="184" height="150" rx="2" fill="var(--surface-1)" stroke="var(--info)" stroke-width="1.4" />
  <text x="248" y="54" class="svg-title" fill="var(--info)">2. Background Receive</text>
  <text x="248" y="76" class="svg-mono">Orion :9200 / Local SHM</text>
  <text x="248" y="98" class="svg-tiny">• Non-blocking I/O thread</text>
  <text x="248" y="116" class="svg-tiny">• FPGA timestamp sync</text>
  <text x="248" y="134" class="svg-tiny">• Lock-free latest slot</text>
  <text x="248" y="152" class="svg-tiny">• Sequence counter ++</text>

  <line x1="418" y1="103" x2="450" y2="103" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-pd)" />

  <rect x="454" y="28" width="174" height="150" rx="2" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.4" />
  <text x="468" y="54" class="svg-title" fill="var(--ok)">3. Signal .refresh()</text>
  <text x="468" y="78" class="svg-mono">sig.refresh()</text>
  <text x="468" y="98" class="svg-mono">sig.hasUpdated()</text>
  <text x="468" y="116" class="svg-mono">sig.ageSeconds()</text>
  <text x="468" y="134" class="svg-mono">sig.sequence()</text>
  <text x="468" y="152" class="svg-mono">sig.getValueOrThrow()</text>

  <line x1="628" y1="103" x2="660" y2="103" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-pd)" />

  <rect x="664" y="28" width="140" height="150" rx="2" fill="var(--surface-1)" stroke="var(--border-strong)" />
  <text x="676" y="54" class="svg-title">4. Robot Loop</text>
  <text x="676" y="80" class="svg-tiny">Deterministic 50 Hz</text>
  <text x="676" y="96" class="svg-tiny">reads with zero</text>
  <text x="676" y="112" class="svg-tiny">GC allocation or</text>
  <text x="676" y="128" class="svg-tiny">network stalls in</text>
  <text x="676" y="146" class="svg-mono">robotPeriodic()</text>
</svg>`,

  elasticCameraPublisher: `
<svg class="pd-svg" viewBox="0 0 820 218" role="img" aria-label="NT4 CameraPublisher to Elastic Dashboard Flow">
  <defs>
    <marker id="ar-el" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M 0 1 L 10 5 L 0 9 z" fill="var(--info)" /></marker>
  </defs>
  <rect x="16" y="24" width="228" height="170" rx="2" fill="var(--surface-1)" stroke="var(--info)" stroke-width="1.4" />
  <text x="30" y="50" class="svg-title" fill="var(--info)">Raze / HeliOS Streamer</text>
  <text x="30" y="72" class="svg-mono">http://raze.local:5801/stream</text>
  <text x="30" y="94" class="svg-mono">?fps=15  (client pacing)</text>
  <text x="30" y="118" class="svg-tiny">• Hardware JPEG encoder</text>
  <text x="30" y="136" class="svg-tiny">• Optional tag/depth overlay</text>
  <text x="30" y="154" class="svg-tiny">• Vision runs at full FPS</text>
  <text x="30" y="172" class="svg-tiny">  independent of MJPEG rate</text>

  <line x1="244" y1="109" x2="290" y2="109" stroke="var(--info)" stroke-width="1.6" marker-end="url(#ar-el)" />

  <rect x="294" y="24" width="256" height="170" rx="2" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.4" />
  <text x="308" y="50" class="svg-title" fill="var(--accent-text)">NT4 Broker (:5810)</text>
  <text x="308" y="74" class="svg-mono">/CameraPublisher/&lt;hostname&gt;/</text>
  <text x="318" y="95" class="svg-mono">streams = ["mjpg:http://..."]</text>
  <text x="318" y="113" class="svg-mono">source  = "helios:front"</text>
  <text x="318" y="131" class="svg-mono">mode    = "640x480 MJPEG 20"</text>
  <text x="318" y="149" class="svg-mono">connected = true</text>
  <text x="308" y="176" class="svg-tiny">SystemCore NT4 or Atlas Local NT4</text>

  <line x1="550" y1="78" x2="594" y2="78" stroke="var(--info)" stroke-width="1.6" marker-end="url(#ar-el)" />
  <line x1="550" y1="142" x2="594" y2="142" stroke="var(--info)" stroke-width="1.6" marker-end="url(#ar-el)" />

  <rect x="598" y="24" width="206" height="78" rx="2" fill="var(--surface-1)" stroke="var(--border-strong)" />
  <text x="612" y="48" class="svg-title">Elastic &amp; Glass</text>
  <text x="612" y="68" class="svg-tiny">Drag Camera Stream widget;</text>
  <text x="612" y="84" class="svg-tiny">auto-selects stream URL</text>

  <rect x="598" y="116" width="206" height="78" rx="2" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="612" y="140" class="svg-title" fill="var(--ok)">Atlas Telemetry Grid</text>
  <text x="612" y="160" class="svg-tiny">Multi-camera live tiles +</text>
  <text x="612" y="176" class="svg-tiny">pop-out Stream windows</text>
</svg>`,

  diagnosticsFlow: `
<svg class="pd-svg" viewBox="0 0 820 212" role="img" aria-label="Diagnostics Export and Recovery Workflow">
  <defs>
    <marker id="ar-dg" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" /></marker>
  </defs>
  <rect x="16" y="24" width="222" height="164" rx="2" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.4" />
  <text x="30" y="48" class="svg-title" fill="var(--accent-text)">1-Click Export (.zip)</text>
  <text x="30" y="68" class="svg-sub">Atlas Logs or Settings</text>
  <text x="30" y="92" class="svg-tiny">• Atlas UI &amp; Core logs</text>
  <text x="30" y="109" class="svg-tiny">• Board systemd journals</text>
  <text x="30" y="126" class="svg-tiny">• Kernel pstore crash dumps</text>
  <text x="30" y="143" class="svg-tiny">• Inventory &amp; signature trust</text>
  <text x="30" y="160" class="svg-tiny">• Power / brownout history</text>

  <line x1="238" y1="106" x2="278" y2="106" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-dg)" />

  <rect x="282" y="24" width="234" height="164" rx="2" fill="var(--surface-1)" stroke="var(--info)" stroke-width="1.4" />
  <text x="296" y="48" class="svg-title" fill="var(--info)">CLI &amp; Live Inspection</text>
  <text x="296" y="76" class="svg-mono">atlas doctor</text>
  <text x="296" y="92" class="svg-tiny">Checks USB perms, ports, Orion</text>
  <text x="296" y="116" class="svg-mono">atlas last-boot &lt;id&gt;</text>
  <text x="296" y="132" class="svg-tiny">Inspects previous crash/watchdog</text>
  <text x="296" y="156" class="svg-mono">Board → Logs tab</text>
  <text x="296" y="172" class="svg-tiny">Live filtered systemd journal</text>

  <line x1="516" y1="106" x2="556" y2="106" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-dg)" />

  <rect x="560" y="24" width="244" height="164" rx="2" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.4" />
  <text x="574" y="48" class="svg-title" fill="var(--ok)">Tiered Recovery</text>
  <text x="574" y="74" class="svg-mono">Tier 1:</text><text x="622" y="74" class="svg-tiny">Auto watchdog rollback</text>
  <text x="574" y="98" class="svg-mono">Tier 2:</text><text x="622" y="98" class="svg-tiny">OS &amp; Slots → Switch slot</text>
  <text x="574" y="122" class="svg-mono">Tier 3:</text><text x="622" y="122" class="svg-tiny">atlas usb-boot reflash</text>
  <text x="574" y="146" class="svg-mono">Tier 4:</text><text x="622" y="146" class="svg-tiny">BOOT button + USB-C</text>
  <text x="574" y="172" class="svg-tiny">Boards cannot be permanently bricked.</text>
</svg>`,
};
