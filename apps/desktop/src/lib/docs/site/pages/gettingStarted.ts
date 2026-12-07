import type { DocPage } from "../types";

export const GETTING_STARTED_PAGES: DocPage[] = [
  {
    id: "overview",
    group: "Getting Started",
    title: "Welcome & Prometheus Ecosystem",
    lead: "One integrated robotics vision and hardware stack spanning Atlas, HeliOS, Raze, SystemCore, PDLib, and full PhotonVision / Limelight interoperability.",
    keywords: ["welcome", "ecosystem", "atlas", "helios", "raze", "systemcore", "pdlib", "orion", "nt4", "architecture"],
    sections: [
      {
        id: "ecosystem-overview",
        heading: "How the Stack Fits Together",
        html: `
<p>Prometheus Dynamics builds an end-to-end robotics stack where every layer speaks a single typed protocol (<strong>Orion</strong>) while bridging natively to <strong>WPILib NetworkTables 4 (NT4)</strong>:</p>
<div class="pd-grid">
  <div class="pd-card"><h4>Atlas <span class="pd-tag">Desktop + :5800</span></h4><p>Unified cockpit for discovery, flashing, A/B updates, camera tuning, calibration, pipeline graphs, 3D localization, LED Studio, and diagnostics.</p></div>
  <div class="pd-card"><h4>HeliOS <span class="pd-tag">A/B Linux</span></h4><p>Immutable coprocessor OS running <code>lemnosd</code> (hardware), <code>styx</code> (capture), <code>daedalusd</code> / <code>eidos</code> (vision), and Orion/NT4 bridges.</p></div>
  <div class="pd-card"><h4>Raze <span class="pd-tag">CM5 + OV9782</span></h4><p>Purpose-built FRC vision coprocessor with global-shutter CSI camera, BMI088 6-axis IMU, BMM150 mag, INA238 power monitor, and 16-LED SK6812 ring.</p></div>
  <div class="pd-card"><h4>SystemCore <span class="pd-tag">WPILib</span></h4><p>Next-generation FRC robot controller with native CAN-FD, local zero-copy Orion SHM, hardware vitals, and onboard NT4 broker.</p></div>
  <div class="pd-card"><h4>PDLib <span class="pd-tag">4 Languages</span></h4><p>Zero-<code>connect()</code> SDK for Java, C++20, Python, and Rust delivering FPGA-timestamped <code>Pose3d</code>, custom signals, and LED control.</p></div>
  <div class="pd-card"><h4>Mixed Fleet <span class="pd-tag">PV + Limelight</span></h4><p>Ingest existing PhotonVision cameras, Limelight NT4 poses, and remote MJPEG streams directly into HeliOS multi-pose fusion.</p></div>
</div>`,
        visual: {
          id: "architecture",
          caption: "Figure 1 — SystemCore, Raze (HeliOS), Orion/NT4 transport, Atlas, and Elastic Dashboard topology.",
        },
      },
      {
        id: "competition-bringup",
        heading: "10-Minute Robot Bring-Up Checklist",
        html: `
<ol class="pd-steps">
  <li><strong>Connect &amp; power Raze:</strong> Supply clean <strong>≥ 5.0 V</strong> (via PoE splitter or dedicated 5V/5A VRM) and connect Ethernet to your robot switch or USB-C directly to your laptop.</li>
  <li><strong>Verify OS &amp; slot health:</strong> Open the board in Atlas. If it needs a fresh image or release update, see <a href="#flashing-boot-mode" data-nav-page="flashing-boot-mode">First-Time Flashing</a> or <a href="#ota-slots" data-nav-page="ota-slots">OTA Updates &amp; A/B Slots</a>.</li>
  <li><strong>Set team number &amp; hostname:</strong> Open <em>Orion &amp; NT4</em>, enter your FRC team number (e.g. <code>254</code> → <code>10.2.54.2</code>) and a descriptive hostname like <code>raze-front</code>.</li>
  <li><strong>Tune shutter &amp; calibrate:</strong> Lock short manual exposure in <a href="#cameras" data-nav-page="cameras">Cameras</a>, run 15–25 frame <a href="#calibration" data-nav-page="calibration">Intrinsic Calibration</a>, and enter your FLU mount offset in <a href="#mounting-extrinsics" data-nav-page="mounting-extrinsics">Extrinsic Mounting</a>.</li>
  <li><strong>Deploy a pipeline &amp; connect robot code:</strong> Activate <code>apriltag-live</code> (or <code>stereo-mapping-3d-live</code>) and wire <a href="#localization-code" data-nav-page="localization-code">PDLib into your SwerveDrivePoseEstimator</a>.</li>
</ol>`,
      },
    ],
  },
  {
    id: "raze-hardware",
    group: "Getting Started",
    title: "Raze Hardware Reference",
    lead: "Complete electrical, optical, sensor, I/O, mounting, and thermal specification for the Raze vision coprocessor.",
    keywords: ["raze", "hardware", "cm5", "ov9782", "bmi088", "bmm150", "ina238", "sk6812", "poe", "power", "brownout", "thermal"],
    sections: [
      {
        id: "block-architecture",
        heading: "Subsystem Block Diagram",
        html: `
<p>Raze integrates a Raspberry Pi Compute Module 5 (CM5) with robotics-grade global-shutter imaging, deterministic inertial sensing, high-accuracy power telemetry, and a machined thermal enclosure.</p>`,
        visual: {
          id: "razeHardware",
          caption: "Figure 2 — Raze hardware subsystems: CM5 compute, OV9782 CSI sensor, BMI088/BMM150 IMU, INA238 monitor, and 16-LED ring.",
        },
      },
      {
        id: "specs-table",
        heading: "Core Hardware Specifications",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Subsystem</th><th>Component / Spec</th><th>Operational Notes</th></tr></thead>
    <tbody>
      <tr><td>Compute</td><td>Raspberry Pi CM5 (Quad Cortex-A76, eMMC)</td><td>Immutable A/B HeliOS partitions + persistent <code>/data</code> partition.</td></tr>
      <tr><td>Primary Camera</td><td>OmniVision OV9782 Global-Shutter CSI</td><td>1280×800 up to 120 FPS; eliminates rolling-shutter skew during high-speed swerve spins.</td></tr>
      <tr><td>6-Axis IMU</td><td>Bosch BMI088 (Gyro + Accel)</td><td>Vibration-tolerant MEMS IMU feeding Mahony orientation &amp; vision heading fusion.</td></tr>
      <tr><td>Magnetometer</td><td>Bosch BMM150 (3-Axis Mag)</td><td>Available via <code>lemnos.magnetometer</code> for bench calibration and heading diagnostics.</td></tr>
      <tr><td>Power Monitor</td><td>TI INA238 (I²C Bus Monitor)</td><td>Reports real-time bus voltage, current, and power directly in Atlas Vitals and logs.</td></tr>
      <tr><td>LED Ring</td><td>16× SK6812 RGBW Addressable Ring</td><td>Hardware status indicators, camera lamp override, and LED Studio / PDLib effects.</td></tr>
      <tr><td>Networking</td><td>Gigabit Ethernet (with PoE) + USB-C NCM</td><td>Single-cable FRC switch power/data via PoE or direct driver-station USB-C tether.</td></tr>
      <tr><td>USB Expansion</td><td>High-Speed USB Host Ports</td><td>Plug-and-play external UVC monocular or side-by-side stereo USB cameras.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "power-brownout-thermal",
        heading: "Power Supply (≥ 5.0 V), Brownouts & Mounting",
        html: `
<div class="pd-callout warn">
  <div class="pd-callout-title">Supply Requirement: ≥ 5.0 V Under Load</div>
  Always power Raze at or above <strong>5.0 V</strong> (5.1 V nominal recommended) from a dedicated 5 A buck converter, FRC PoE injector, or clean PDH mini-power port. Voltage sagging below <strong>4.75 V</strong> during heavy drive current spikes can throttle CM5 clocks or trigger a brownout reboot — check Atlas's <em>Hardware → Power</em> chart after drive practice.
</div>
<ul>
  <li><strong>Rigid Mounting:</strong> Bolt the CNC enclosure directly to structural aluminum tubing using M3/M4 fasteners and threadlocker. Even a 1° flexible plastic bracket shift introduces ~7 cm of field pose error at 4 m range!</li>
  <li><strong>Thermal Clearance:</strong> The anodized aluminum shell acts as the CM5 heatsink. Leave ≥ 15 mm of airflow clearance around the rear fins and avoid wrapping the enclosure in foam or polycarbonate tape.</li>
  <li><strong>USB Strain Relief:</strong> Secure USB stereo or USB-C tether cables with zip-ties within 5 cm of the connector so match impacts never unseat a camera bus.</li>
</ul>`,
      },
    ],
  },
  {
    id: "led-status-codes",
    group: "Getting Started",
    title: "Raze LED Status Codes & Ring Behavior",
    lead: "Live animated reference for all 15 Lemnos indicator/1 ring states, plus the 5-layer priority stack and brightness ceiling.",
    keywords: ["led", "status", "ring", "codes", "indicator", "lemnos", "blink", "flash", "locate", "link_lost", "verify_mismatch", "image_refused"],
    sections: [
      {
        id: "live-ring-codes",
        heading: "All 15 Live Indicator States (indicator/1)",
        html: `
<p>Every Raze board communicates boot, flashing, verification, connectivity, and fault states instantaneously on its 16-LED SK6812 ring without needing a laptop plugged in. Each animation below matches the exact live timing driven by <code>lemnosd</code>:</p>`,
        widget: "led-rings-showcase",
      },
      {
        id: "priority-and-ceiling",
        heading: "5-Layer Priority Stack & Brightness Ceiling",
        html: `
<p>Multiple subsystems can request the LED ring simultaneously. Lemnos resolves ownership deterministically using a strict 5-layer priority stack (shown above): <code>idle &lt; app / LED Studio &lt; state &lt; lamp &lt; locate</code>.</p>
<ul>
  <li><strong>Locate Always Wins:</strong> Clicking <em>Locate</em> in Atlas (or running <code>Ctrl+K → Locate</code>) temporarily overrides every other layer with a crisp 250 ms white blink so you can identify a specific board on a multi-camera robot in seconds.</li>
  <li><strong>Faults Override Robot Code:</strong> If the Orion link drops (<code>link_lost</code>) or a write/verify error occurs, Layer 3 (<code>state</code>) supersedes Layer 2 (<code>app</code>) so pit crew never mistake a faulted board for a running animation.</li>
  <li><strong>Global Brightness Ceiling:</strong> Atlas caps peak ring power by default to keep thermal dissipation and 5 V rail current modest (and prevent blinding camera sensors or match referees). Adjust the board's ceiling in <em>Hardware → LED Ring</em> or <em>LED Studio</em>.</li>
</ul>`,
      },
    ],
  },
];
