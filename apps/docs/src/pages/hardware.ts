import type { DocPage } from "../types";

export const HARDWARE_PAGES: DocPage[] = [
  {
    id: "raze-overview",
    section: "hardware",
    subgroup: "Raze",
    title: "Raze Overview & Full Specifications",
    lead: "Prometheus Dynamics' flagship FRC vision camera — Color Global Shutter (120 FPS @ 1280×800), simultaneous 3-source diode-OR power (2.5–36 V DC [42 V max] + Passive PoE + USB-C), 100 Mbps Ethernet, 2× Locking USB-C + 1× USB-A, 9-axis IMU, 16 addressable LEDs, active-cooled CNC aluminum housing, and A/B HeliOS slots.",
    keywords: [
      "raze",
      "specs",
      "specifications",
      "power",
      "2.5-36v",
      "buck-boost",
      "passive poe",
      "poe",
      "diode or",
      "failover",
      "100 mbps",
      "color global shutter",
      "global shutter",
      "9-axis imu",
      "imu",
      "emmc",
      "led ring",
      "pwm fan",
      "active cooling",
      "thermal",
      "partitions",
      "hardware isp",
      "ftc 2027",
    ],
    heroMedia: {
      file: "raze-hero.webp",
      alt: "Prometheus Raze vision camera 3/4 studio render",
      caption: "Prometheus Raze — anodized CNC aluminum housing (60.0 × 45.0 × 30.7 mm) with active PWM blower cooling, Color Global Shutter optics, and 16 addressable LEDs.",
      badge: "Prometheus Raze",
    },
    sections: [
      {
        id: "raze-specs",
        heading: "Complete Hardware Specifications",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Subsystem</th><th>Specification</th><th>Competition Advantage</th></tr></thead>
    <tbody>
      <tr><td><strong>Vision Processor</strong></td><td>Quad-core 64-bit ARM vision processor with hardware ISP &amp; JPEG/video encoding</td><td>Runs simultaneous multi-pipeline execution on a single sensor (AprilTag localization, ML detection, or stereo depth) with custom Eidos CV pipelines.</td></tr>
      <tr><td><strong>Optical Sensor</strong></td><td><strong>Color Global Shutter</strong> sensor, <strong>120 FPS @ 1280×800</strong> native resolution, interchangeable lens</td><td>Zero rolling-shutter skew or jello distortion during aggressive swerve spins while preserving full color for game-piece HSV &amp; ML detection.</td></tr>
      <tr><td><strong>Inertial Sensing</strong></td><td>Integrated <strong>9-axis IMU</strong> (accelerometer, gyroscope, magnetometer)</td><td>Feeds time-aligned orientation and 6-DOF vision heading fusion directly inside HeliOS without external CAN wiring.</td></tr>
      <tr><td><strong>Internal Storage</strong></td><td>16 GB internal eMMC (immutable A/B OS slots + persistent <code>/data</code>)</td><td>Immune to SD-card vibration ejection and contact corrosion; supports automatic watchdog A/B rollback.</td></tr>
      <tr><td><strong>Power Input</strong></td><td><strong>2.5 V – 36 V Buck-Boost Converter (<code>42 V</code> absolute max)</strong> with simultaneous 3-source diode-OR failover: <strong>Direct DC + Passive PoE + USB-C</strong></td><td>Connect any combination of DC-in, Passive PoE, and USB-C simultaneously — if any source drops, remaining source(s) seamlessly hold the board up without rebooting.</td></tr>
      <tr><td><strong>Electrical Protections &amp; Telemetry</strong></td><td>Reverse polarity protection, ESD protection on all ports, back-feed protection, over-current protection, and dedicated on-board power monitoring</td><td>Protects against pit wiring mistakes and logs continuous bus voltage, current, and power in Atlas <strong>Overview</strong> &amp; <strong>System ▾ → Hardware</strong> via <code>lemnosd</code>.</td></tr>
      <tr><td><strong>Status &amp; Lamp Ring</strong></td><td><strong>16 Addressable LEDs</strong> (RGBW ring with optical diffuser)</td><td>Displays 15 instant diagnostic status codes, camera illumination lamp override, and custom PDLib / LED Studio effects.</td></tr>
      <tr><td><strong>Ethernet</strong></td><td><strong><code>100 Mbps</code> Ethernet</strong> with <strong>Passive PoE</strong> support (right-side RJ45)</td><td>Single-cable Passive PoE robot link to your FRC radio/switch (Passive PoE only).</td></tr>
      <tr><td><strong>USB Ports</strong></td><td><strong><code>2×</code> Locking USB-C</strong> (direct desktop access, multi-camera tethering, USB Boot, USB-C power) + <strong><code>1×</code> USB-A</strong> (external USB cameras &amp; peripherals)</td><td>Driverless direct laptop pit tether, multi-camera USB tethering &amp; orchestration, and hot-plug external USB camera expansion.</td></tr>
      <tr><td><strong>Enclosure, Dimensions &amp; Cooling</strong></td><td><strong>Anodized CNC aluminum enclosure</strong> (<code>60.0 × 45.0 × 30.7 mm</code>) with <strong>active cooling (PWM blower fan)</strong> &amp; side ventilation</td><td>Sustains continuous high-rate vision load cleanly; recessed connectors protect cables from bumper and game-piece impacts.</td></tr>
      <tr><td><strong>Robot Mounting Pattern</strong></td><td><strong>4 innermost <code>#10-32</code> robot mounting holes</strong> (<code>38.5 × 23.5 mm</code> rectangular pattern); 4 outermost countersunk holes (<code>48.0 × 33.0 mm</code>) are case assembly screws — <strong>do not remove</strong></td><td>Standard FRC <code>#10-32</code> hardware mounts directly to rigid robot brackets without opening the CNC housing.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout ok">
  <div class="pd-callout-title">Simultaneous 3-Source Power Input (2.5–36 V DC + Passive PoE + USB-C) &amp; Full Protection</div>
  Prometheus Raze features a <strong><code>2.5 V – 36 V</code> Buck-Boost Converter (<code>42 V</code> absolute max)</strong> with simultaneous 3-source diode-OR failover across <strong>Direct DC</strong>, <strong>Passive PoE</strong>, and <strong>USB-C</strong> — plus reverse-polarity, ESD (all ports), back-feed, and over-current protection. You can safely keep a laptop connected over USB-C in the pit while Raze is also powered via Passive PoE or DC-in. Note that the RJ45 port uses <strong>Passive PoE only</strong> (not active negotiated PoE).
</div>
<div class="pd-callout info">
  <div class="pd-callout-title">Dedicated HeliOS Platform &amp; Multi-Camera Capabilities</div>
  Raze runs <strong>HeliOS</strong> with the custom <strong>Eidos</strong> CV engine, supporting <strong>simultaneous multi-pipeline execution on a single sensor</strong>, custom pipelines via Atlas's unified <strong>Cameras &amp; Pipelines</strong> studio (<em>Simple</em> view by default with full <em>Graph</em> editor underneath), <strong>multi-camera tethering over USB</strong>, multi-camera orchestration, external USB cameras, and direct desktop access over USB-C. <strong>FTC support is slated for 2027.</strong>
</div>`,
      },
      {
        id: "raze-electrical-thermal-ratings",
        heading: "Power Failover & Verified Telemetry Checks",
        html: `
<p>Verify healthy power and thermal margins directly in Atlas UI under <strong>Board → Overview</strong> and <strong>Board → System ▾ → Hardware</strong>:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Subsystem</th><th>Verified Behavior / Check</th><th>Where to Verify in Atlas UI</th></tr></thead>
    <tbody>
      <tr><td><strong>3-Source Diode-OR Power</strong></td><td><code>2.5 V – 36 V</code> Buck-Boost DC input (<code>42 V</code> absolute max), <strong>Passive PoE</strong> (right RJ45), and <strong>USB-C</strong> may be connected simultaneously for automatic seamless failover with reverse-polarity, ESD, back-feed, and over-current protection.</td><td>Board → <em>Overview</em> &amp; <em>System ▾ → Hardware</em></td></tr>
      <tr><td><strong>Minimum Supply Rail Check</strong></td><td>Confirm the on-board power monitor stays <strong><code>≥ 5.0 V</code></strong> continuously under live vision and LED load (checked by competition board-check).</td><td>Board → <em>Overview</em> &amp; <em>System ▾ → Hardware</em></td></tr>
      <tr><td><strong>Active Cooling &amp; Thermal Monitoring</strong></td><td>Keep the PWM blower fan intake and side/bottom ventilation louvers unobstructed and monitor live processor temperature in Atlas.</td><td>Board → <em>System ▾ → Hardware</em></td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "raze-emmc-partitions",
        heading: "Internal 16 GB eMMC Partition Architecture",
        html: `
<p>Unlike SD-card coprocessors that corrupt filesystems when a robot loses main breaker power, Raze partitions its soldered 16 GB eMMC into immutable read-only OS slots and a dedicated persistent data volume:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Region</th><th>Mutability</th><th>Contents &amp; Survival Behavior</th></tr></thead>
    <tbody>
      <tr><td><strong>Boot ROM</strong></td><td>Immutable silicon</td><td>Hardware USB Boot recovery loader — cannot be overwritten or permanently bricked even if power fails mid-flash.</td></tr>
      <tr><td><strong>Slot A (<code>slot-a</code>)</strong></td><td>Immutable read-only OS</td><td>Complete HeliOS root image (kernel, <code>lemnosd</code>, <code>styx</code>, <code>daedalusd</code>, Orion, Atlas Web UI).</td></tr>
      <tr><td><strong>Slot B (<code>slot-b</code>)</strong></td><td>Immutable read-only OS</td><td>Standby A/B OS image written atomically during OTA updates; protected by hardware watchdog rollback.</td></tr>
      <tr><td><strong><code>/data</code> (<code>lemnos-data</code>)</strong></td><td>Persistent ext4</td><td>Camera intrinsics, mount extrinsics, Daedalus pipelines, AI models, static IP config, and Ed25519 Orion identity. Preserved across OTA updates; replaced only on <code>--fresh</code>.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "raze-optical-inertial",
        heading: "Color Global-Shutter Optical & 9-Axis Inertial Engineering",
        html: `
<p>Standard consumer webcams use rolling shutters that scan pixel rows sequentially, shearing vertical AprilTag edges during fast FRC swerve spins and injecting false PnP depth jitter. Raze's <strong>Color Global Shutter sensor (120 FPS @ 1280×800)</strong> exposes every pixel simultaneously, freezing AprilTags cleanly while preserving full RGB color for simultaneous game-piece detection pipelines on the same sensor:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Sensor / Peripheral</th><th>Key Engineering Behavior</th><th>Competition Benefit</th></tr></thead>
    <tbody>
      <tr><td><strong>Color Global Shutter 120 FPS Sensor</strong></td><td>Simultaneous full-frame 1280×800 integration at up to 120 FPS with full color capture</td><td>Zero motion shear during high-speed swerve rotation while enabling simultaneous AprilTag + color/ML game-piece pipelines on one camera.</td></tr>
      <tr><td><strong>Interchangeable Optics</strong></td><td>Threaded interchangeable lens assembly with focus lock</td><td>Lock sharp focus at your target working distance before running ChArUco intrinsic calibration in Atlas.</td></tr>
      <tr><td><strong>9-Axis IMU (Accel + Gyro + Mag)</strong></td><td>Onboard accelerometer, gyroscope, and magnetometer hardware-timestamped alongside camera frames; rendered live on Atlas <strong>Overview</strong> via the zero-jitter 3D <code>ImuViewer</code> (smooth adaptive glide &amp; demand-driven WebGL)</td><td>Enables gyro-assisted heading rejection during single-tag ambiguity flips without adding CAN bus traffic.</td></tr>
      <tr><td><strong>On-Board Power Monitor &amp; Protections</strong></td><td>Continuous bus voltage, current, and power telemetry via <code>lemnosd</code> alongside reverse-polarity, ESD, back-feed, and over-current protection</td><td>Catches failing crimps, sagging USB-C ports, and Passive PoE drops before an elimination match.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "raze-architecture",
        heading: "Subsystem Block Diagram",
        html: `<p>Every onboard sensor and peripheral is exposed cleanly through <code>lemnosd</code> over Orion:</p>`,
        visual: {
          id: "razeHardware",
          caption: "Figure 4 — Raze integrated compute, Color Global Shutter imaging, 9-axis IMU, 2.5–36 V DC + Passive PoE + USB-C power, and I/O.",
        },
      },
    ],
  },
  {
    id: "raze-ports-wiring",
    section: "hardware",
    subgroup: "Raze",
    title: "Ports, Power & Wiring",
    lead: "Complete 4-side annotated port & connector guide covering the left-side BOOT button & USB-A port, right-side 100 Mbps Ethernet / Passive PoE, 2× Locking USB-C ports, bottom 2.5–36 V DC input (42 V max), and simultaneous 3-source diode-OR power.",
    keywords: [
      "ports",
      "wiring",
      "ethernet",
      "100 mbps",
      "passive poe",
      "poe",
      "locking usb-c",
      "usb-c",
      "usb-a",
      "dc power",
      "2.5-36v",
      "diode or",
      "failover",
      "boot button",
      "side button",
      "vents",
    ],
    sections: [
      {
        id: "annotated-port-views",
        heading: "All Four Sides — Annotated Port & Connector Views",
        html: `<p>Every connector on Raze is recessed into the anodized CNC aluminum chassis for impact protection. Click any angle below to open the full-resolution zoom lightbox:</p>`,
        media: [
          {
            file: "raze-ports-left.webp",
            alt: "Close-up of Raze left side face showing recessed physical BOOT button, USB-A host port, and thermal louvers",
            caption: "Left I/O face — recessed physical BOOT button (for USB Boot ROM recovery), 1× USB-A port (external USB cameras & peripherals), and side ventilation louvers.",
            badge: "Left Side (BOOT + USB-A)",
            callouts: [
              { x: 43, y: 43, lx: 74, ly: 16, label: "Physical BOOT Button", tone: "warn" },
              { x: 51, y: 68, lx: 78, ly: 74, label: "USB-A Host Port" },
              { x: 31, y: 58, lx: 18, ly: 86, label: "Side Ventilation" },
            ],
          },
          {
            file: "raze-ports-side.webp",
            alt: "Close-up of Raze right side showing 100 Mbps Ethernet Passive PoE port and cooling louvers",
            caption: "Right I/O face — 100 Mbps Ethernet / Passive PoE jack (Passive PoE only) and right-side ventilation louvers.",
            badge: "Right Side (Passive PoE)",
            callouts: [
              { x: 52, y: 60, lx: 24, ly: 30, label: "100 Mbps Ethernet + Passive PoE" },
              { x: 69, y: 58, lx: 82, ly: 20, label: "Side Ventilation" },
              { x: 36, y: 50, lx: 22, ly: 86, label: "16-LED Ring + Lens" },
            ],
          },
          {
            file: "raze-ports-top.webp",
            alt: "Close-up of Raze top connector face showing recessed locking USB-C port and flanking screw holes",
            caption: "Top edge — recessed Locking USB-C port (direct desktop access, USB-NCM tether, multi-camera tethering, USB Boot flashing) with flanking locking screw holes.",
            badge: "Top Edge (Locking USB-C)",
            callouts: [
              { x: 68, y: 51, lx: 74, ly: 18, label: "Locking USB-C (Tether + Boot)" },
              { x: 57, y: 44, lx: 20, ly: 32, label: "Locking Screw Holes" },
            ],
          },
          {
            file: "raze-ports-bottom.webp",
            alt: "Close-up of Raze bottom edge showing 2.5-36 V DC power terminal, auxiliary locking USB-C port, and bottom airflow louvers",
            caption: "Bottom edge — 2.5–36 V DC (42 V max) robot power terminal block, second Locking USB-C port, and bottom active-cooling ventilation louvers.",
            badge: "Bottom Edge",
            callouts: [
              { x: 69, y: 24, lx: 76, ly: 12, label: "2.5–36 V DC Power Input", tone: "ok" },
              { x: 37, y: 15, lx: 18, ly: 36, label: "Aux Locking USB-C" },
              { x: 47, y: 44, lx: 20, ly: 76, label: "Active Cooling Louvers" },
            ],
          },
        ],
      },
      {
        id: "connector-electrical-spec",
        heading: "Connector & Port Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Face</th><th>Interface</th><th>Verified Hardware Spec</th><th>Primary Competition Function</th></tr></thead>
    <tbody>
      <tr><td><strong>Bottom</strong></td><td>2-Pin DC Power Terminal</td><td><strong><code>2.5 V – 36 V</code> Buck-Boost DC input (<code>42 V</code> absolute max)</strong>; reverse-polarity, back-feed, over-current &amp; ESD protected</td><td>Direct robot DC power feed diode-OR'd with Passive PoE and USB-C for seamless automatic failover.</td></tr>
      <tr><td><strong>Right</strong></td><td>RJ45 Ethernet + Passive PoE</td><td><strong><code>100 Mbps</code> Ethernet</strong> + <strong>Passive PoE ONLY</strong> (ESD protected)</td><td>Single-cable competition Ethernet + Passive PoE power from a Passive PoE switch or injector.</td></tr>
      <tr><td><strong>Top</strong></td><td>Locking USB-C (#1)</td><td>Recessed Locking USB-C (direct desktop access, USB-NCM tether, USB Boot ROM, USB-C power, ESD protected)</td><td>Driverless pit laptop access, USB Boot flashing, multi-camera USB tethering, and bench/failover power.</td></tr>
      <tr><td><strong>Left</strong></td><td>Recessed Physical BOOT Switch + USB-A</td><td>Tactile momentary recovery switch + <code>1×</code> USB-A host port (ESD protected)</td><td>Hardware USB Boot ROM recovery + hot-plug external USB cameras and peripherals.</td></tr>
      <tr><td><strong>Bottom</strong></td><td>Locking USB-C (#2)</td><td>Second recessed Locking USB-C port with flanking locking screw holes (ESD protected)</td><td>Alternate locking USB-C access or multi-camera USB tethering when top clearance is constrained.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "wiring-best-practices",
        heading: "Simultaneous 3-Source Diode-OR Power & Atlas Supply Check",
        html: `
<div class="pd-callout ok">
  <div class="pd-callout-title">3-Source Automatic Failover (2.5–36 V DC + Passive PoE + USB-C)</div>
  <strong>Prometheus Raze actively supports simultaneous 3-source power input (<code>2.5 V – 36 V</code> Buck-Boost DC-in [<code>42 V</code> absolute max] + Passive PoE + USB-C) with diode OR-ing for automatic seamless failover if any source drops.</strong> All inputs include reverse-polarity, back-feed, over-current, and ESD protection (all ports) plus dedicated on-board power monitoring. Connecting multiple power sources at the same time is a first-class hardware feature — not a fault!
</div>
<ol class="pd-steps">
  <li><strong>Choose Any Single or Redundant Power Combination:</strong>
    <ul>
      <li><strong>Passive PoE (Right RJ45):</strong> Run a single Ethernet cable from a <strong>Passive PoE</strong> switch or Passive PoE injector into the right-side RJ45 jack for both <code>100 Mbps</code> Ethernet and power. Raze uses <strong>Passive PoE only</strong> (it does not use active negotiated PoE).</li>
      <li><strong>Direct DC Input (Bottom Terminal):</strong> Wire robot DC power (<strong><code>2.5 V – 36 V</code></strong> operating, <code>42 V</code> absolute max) directly into the bottom 2-pin DC terminal block. Reverse-polarity protection guards against accidental lead swaps.</li>
      <li><strong>Locking USB-C (Top or Bottom):</strong> Plug a verified data-rated USB-C cable into either Locking USB-C port for bench bring-up, direct desktop access over USB-C, multi-camera tethering, or simultaneous pit diagnostics while DC-in and/or Passive PoE remain connected.</li>
      <li><strong>Redundant Failover on the Robot:</strong> Feeding both Passive PoE and <code>2.5–36 V</code> DC-in simultaneously gives instant diode-OR failover if an Ethernet cable or DC lead disconnects during a match.</li>
    </ul>
  </li>
  <li><strong>Secure Cable Strain Relief:</strong> Use the locking screw holes on the USB-C connectors and secure Ethernet and DC leads cleanly to the robot frame so vibration and impacts do not stress connectors.</li>
  <li><strong>Verify Live Rail Voltage in Atlas UI:</strong> Open <strong>Atlas Desktop</strong>, select your Raze under <strong>Boards &amp; Sensors</strong>, and open <strong>Overview</strong> (or <strong>System ▾ → Hardware</strong>) while running your active vision pipeline. Confirm the on-board power monitor stays cleanly <strong><code>≥ 5.0 V</code></strong> under full camera and LED load.</li>
</ol>`,
      },
      {
        id: "wiring-fault-tree",
        heading: "Pit Power & Wiring Fault-Isolation Table",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Check in Atlas UI / Hardware</th><th>Likely Cause</th><th>Immediate Pit Fix</th></tr></thead>
    <tbody>
      <tr><td><strong>LED ring stays completely dark on power-up</strong></td><td>Check power source status; if USB-C is attached, check <em>All Devices → Bootloaders</em> (or run <code>atlas ls</code>)</td><td>Reversed DC polarity (protected), unpowered Passive PoE injector, active-only PoE switch port, or board sitting in raw USB Boot ROM</td><td>Verify DC polarity (<code>2.5–36 V</code>) or Passive PoE injector power; remember raw Boot ROM keeps LEDs dark until Atlas starts flashing.</td></tr>
      <tr><td><strong>Board resets under heavy robot load</strong></td><td>Open Board → <em>Overview</em> &amp; <em>System ▾ → Hardware</em> voltage chart; check <em>System ▾ → Updates &amp; Slots</em> last-boot reason (CLI: <code>atlas last-boot</code>)</td><td>Supply rail dipping below <code>5.0 V</code> or loose terminal/cable connection</td><td>Inspect DC terminal seating, Passive PoE feed, or USB-C cable; confirm supply holds <code>≥ 5.0 V</code> under load.</td></tr>
      <tr><td><strong>USB-C powers on but Atlas never sees board</strong></td><td>Check <em>All Devices</em>; swap to another USB port/cable (CLI: <code>atlas doctor usb</code>)</td><td>Charge-only USB-C cable (no data lines), unpowered hub, or missing Linux udev rule</td><td>Switch to a verified data-rated USB-C cable plugged directly into the laptop; apply udev hint if on Linux.</td></tr>
      <tr><td><strong>Passive PoE does not power Raze</strong></td><td>Verify switch/injector type and Ethernet cable continuity</td><td>Switch port only supports active negotiated PoE (no Passive PoE output)</td><td>Use a Passive PoE injector/switch — or power Raze via the bottom <code>2.5–36 V</code> DC terminal alongside standard Ethernet.</td></tr>
      <tr><td><strong>LED ring breathes red (<code>link_lost</code>) on robot</strong></td><td>Check RJ45 link/activity LEDs on robot switch and open <em>System ▾ → Network &amp; NT4</em> over USB-C</td><td>Broken RJ45 latch, damaged Ethernet cable, or mismatched subnet mask</td><td>Replace patch cable, secure strain relief, and verify static IP matches <code>10.TE.AM.x / 255.255.255.0</code>.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "raze-mounting",
    section: "hardware",
    subgroup: "Raze",
    title: "Mechanical Mounting & Field of View",
    lead: "Exact CAD rear mounting hole dimensions (4 innermost #10-32 robot mounting holes on a 38.5 × 23.5 mm pattern vs. 4 outermost 48.0 × 33.0 mm countersunk case assembly screws), active PWM fan airflow clearance, and AprilTag FOV planning.",
    keywords: [
      "mounting",
      "#10-32",
      "10-32",
      "38.5",
      "23.5",
      "48.0",
      "33.0",
      "bolts",
      "inner holes",
      "outer screws",
      "case screws",
      "fov",
      "field of view",
      "active cooling",
      "pwm fan",
      "thermal",
      "rigidity",
    ],
    sections: [
      {
        id: "rear-bolt-pattern",
        heading: "CRITICAL: 4 Innermost #10-32 Mounting Holes (38.5 × 23.5 mm) vs. 4 Outermost Case Screws",
        html: `
<div class="pd-callout warn">
  <div class="pd-callout-title">DO NOT REMOVE the 4 Outermost Countersunk Case Assembly Screws (48.0 × 33.0 mm)!</div>
  The <strong>4 outermost countersunk perimeter screws</strong> (<code>48.0 × 33.0 mm</code> pattern) hold Raze's anodized CNC aluminum enclosure (<code>60.0 × 45.0 × 30.7 mm</code>), internal thermal assembly, and optical alignment together. <strong>Never unscrew or replace them to mount Raze!</strong> Always mount your robot bracket exclusively into the <strong>4 innermost <code>#10-32</code> robot mounting holes</strong> on the <strong><code>38.5 × 23.5 mm</code> rectangular pattern</strong> (highlighted in green below).
</div>
<p>Every Raze rear shell has two distinct 4-hole rectangular patterns:</p>
<ul>
  <li><strong>Robot Mounting Pattern (USE THESE — Green):</strong> <strong>4 innermost <code>#10-32</code></strong> blind threaded holes on a <strong><code>38.5 × 23.5 mm</code></strong> rectangular pattern (<code>Ø 3.90 mm</code> minor bore in CAD).</li>
  <li><strong>Case Assembly Screws (DO NOT REMOVE — Red):</strong> <strong>4 outermost countersunk screws</strong> on a <strong><code>48.0 × 33.0 mm</code></strong> pattern that seal the CNC aluminum enclosure.</li>
</ul>`,
        media: [
          {
            file: "raze-mounting.webp",
            alt: "Straight-on rear view of Raze clearly distinguishing the 4 innermost #10-32 robot mounting holes (38.5 x 23.5 mm) from the 4 outermost 48.0 x 33.0 mm countersunk case assembly screws",
            caption: "Straight-on rear face — mount using ONLY the 4 innermost #10-32 robot mounting holes (38.5 × 23.5 mm, green). DO NOT remove the 4 outermost 48.0 × 33.0 mm countersunk case assembly screws (red).",
            badge: "Rear Mounting Face (38.5 × 23.5 mm)",
            callouts: [
              { x: 28, y: 28, lx: 50, ly: 28, label: "INNER: 4× #10-32 Mount Holes", tone: "ok" },
              { x: 72, y: 70, lx: 50, ly: 70, label: "38.5 × 23.5 mm Robot Pattern", tone: "ok" },
              { x: 77, y: 19, lx: 76, ly: 10, label: "OUTER (48×33 mm): DO NOT REMOVE", tone: "warn" },
              { x: 23, y: 79, lx: 24, ly: 90, label: "OUTER: Case Screw — DO NOT REMOVE", tone: "warn" },
              { x: 77, y: 79, lx: 82, ly: 50, label: "Case Screw — DO NOT REMOVE", tone: "warn" },
            ],
          },
        ],
      },
      {
        id: "mounting-checklist",
        heading: "Mounting, Active Cooling Airflow & Extrinsic Calibration Checklist",
        html: `
<ul>
  <li><strong>Use All 4 Innermost <code>#10-32</code> Holes (<code>38.5 × 23.5 mm</code>):</strong> Bolt Raze solidly to a rigid robot bracket using all 4 innermost <code>#10-32</code> mounting holes, and never loosen or remove the 4 outermost <code>48.0 × 33.0 mm</code> countersunk case assembly screws.</li>
  <li><strong>Keep Active PWM Fan &amp; Side Ventilation Unobstructed:</strong> Raze's <code>60.0 × 45.0 × 30.7 mm</code> CNC aluminum housing uses active cooling with a PWM blower fan and side/bottom ventilation. Leave clear airflow around all louvers — avoid covering vents with tape, foam, wire bundles, or a sealed enclosure.</li>
  <li><strong>Lock Lens Focus Before Calibrating:</strong> Open Board → <em>Cameras &amp; Pipelines</em> in Atlas, aim at an AprilTag at typical field distance, dial sharp focus, and lock the lens so robot vibration cannot shift focus (a focus shift invalidates intrinsic calibration).</li>
  <li><strong>Measure &amp; Refine FLU Extrinsics in Atlas UI:</strong> Measure from robot center on the carpet (<code>z = 0</code>) to the lens center in meters (<code>tx, ty, tz</code>) and record your bracket pitch angle (upward tilt = <strong>negative pitch</strong> in WPILib FLU). Enter those values under Board → <em>Calibration</em> and refine them with <a href="#atlas-mounting-solve" data-nav-page="atlas-mounting-solve">Atlas 1-Click Mount Solve</a>.</li>
</ul>`,
      },
      {
        id: "fov-range-table",
        heading: "Optical FOV & AprilTag Range Planning",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Mount Pitch (FLU)</th><th>Typical FRC Use Case</th><th>Effective 36h11 Tag Range</th><th>Placement &amp; Pipeline Notes</th></tr></thead>
    <tbody>
      <tr><td><code>0° to -10°</code> (slightly up)</td><td>Mid-field Hub, Trench &amp; alliance-wall AprilTags (FRC 2026 REBUILT, 32 tags)</td><td><code>0.5 m – 5.5 m</code></td><td>Ideal all-around swerve localization orientation; keeps near tags inside vertical FOV.</td></tr>
      <tr><td><code>-15° to -25°</code> (tilted up)</td><td>High speaker / stage / elevated wall tags</td><td><code>0.8 m – 6.0 m</code></td><td>Remember WPILib FLU: upward tilt is <strong>negative pitch</strong>! Verify upper frame clears elevator/intake mechanisms.</td></tr>
      <tr><td><code>+15° to +30°</code> (tilted down)</td><td>Floor game-piece intake tracking</td><td><code>0.2 m – 2.5 m</code></td><td>Pair with HSV/morphology or <code>ml-detect-live</code> YOLO pipeline; mount high enough to see past front bumper.</td></tr>
      <tr><td><strong>Dual-Cam Opposite Corners</strong> (<code>yaw = 0° / 180°</code> or <code>±35°</code>)</td><td>360° continuous swerve pose lock</td><td><code>0.5 m – 6.0 m</code> full field</td><td>Eliminates blind spots behind mechanisms and doubles multi-tag cross-check observations.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "raze-leds",
    section: "hardware",
    subgroup: "Raze",
    title: "LED Ring Status Codes",
    lead: "Live animated reference for all 15 Lemnos indicator/1 status animations on Raze's 16-LED ring, plus the 5-layer priority stack, Atlas UI controls, and CLI dark-mode override.",
    keywords: [
      "led",
      "ring",
      "status",
      "codes",
      "indicator",
      "lemnos",
      "locate",
      "link_lost",
      "writing",
      "verifying",
      "image_refused",
      "atlas leds",
    ],
    sections: [
      {
        id: "live-15-rings",
        heading: "All 15 Live Indicator States (indicator/1)",
        html: `<p>Every Raze board communicates boot, flashing, verification, connectivity, and fault states instantaneously on its 16-LED addressable RGBW ring without plugging in a laptop:</p>`,
        widget: "led-rings-showcase",
      },
      {
        id: "pit-led-reference-table",
        heading: "Pit Crew Quick-Reference Action Table",
        html: `
<p>Bookmark this fault-to-action table for pit crew members checking the robot before queuing:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Visual Ring Pattern</th><th><code>indicator/1</code> State</th><th>What the Board Is Doing</th><th>Pit Action</th></tr></thead>
    <tbody>
      <tr><td><strong>Completely Dark (after holding BOOT)</strong></td><td>Raw Silicon Boot ROM</td><td>Waiting on USB-C for Atlas to stream the signed RAM flasher</td><td>Select the board under <em>Bootloaders</em> in Atlas and click <strong>Flash</strong> (or run <code>atlas ls</code>).</td></tr>
      <tr><td><strong>Warm-White Slow Breath</strong></td><td><code>waiting</code> / <code>idle</code></td><td>RAM flasher ready for image, or HeliOS booted &amp; waiting for session</td><td>Normal on startup; confirm board shows online under <em>Boards &amp; Sensors</em>.</td></tr>
      <tr><td><strong>Blue Blink / Green Filling Ring</strong></td><td><code>receiving</code> → <code>writing</code></td><td>Streaming &amp; writing signed HeliOS image to internal eMMC</td><td><strong>Do not unplug power or USB-C</strong> until verification completes.</td></tr>
      <tr><td><strong>Yellow Rotating Chase → Solid Green (5 s)</strong></td><td><code>verifying</code> → <code>done</code></td><td>Read-back SHA-256 verification passed; auto-rebooting into HeliOS</td><td>Wait 10–15 s for board to move from <em>Bootloaders</em> to <em>Boards &amp; Sensors</em>.</td></tr>
      <tr><td><strong>Red Breathing Pulse</strong></td><td><code>link_lost</code></td><td>HeliOS running normally, but Ethernet / Orion link dropped</td><td>Check RJ45 latch, switch / Passive PoE injector link LED, and <code>10.TE.AM.x</code> static IP.</td></tr>
      <tr><td><strong>Solid Orange</strong></td><td><code>image_refused</code></td><td>Target board family mismatch or invalid cryptographic image signature</td><td>Verify official Raze image in Atlas (or via <code>atlas image &lt;file&gt;</code>); re-download if corrupt.</td></tr>
      <tr><td><strong>Red / Violet Cross-Fade</strong></td><td><code>verify_mismatch</code></td><td>Read-back SHA-256 did not match written image</td><td>Bypass USB hubs, use a short data USB-C cable, and re-flash cleanly in Atlas.</td></tr>
      <tr><td><strong>Red Stuck Bar</strong></td><td><code>write_failed</code></td><td>eMMC write interrupted or voltage brownout mid-flash</td><td>Verify supply holds ≥ 5.0 V (via USB-C, Passive PoE, or DC-in), inspect <em>System ▾ → Logs</em>, and re-flash cleanly.</td></tr>
      <tr><td><strong>Fast 250 ms White Blink</strong></td><td><code>locate</code></td><td>Operator clicked <strong>Locate</strong> on the online sidebar row, <strong>Overview</strong> Quick Actions, or <strong>System ▾ → Maintenance</strong></td><td>Blinks automatically for a few seconds to identify the physical board.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "ring-arbitration",
        heading: "Single-Winner LED Arbitration, Named Animations & Graph Control",
        html: `
<p>HeliOS drives Raze's 16-LED ring through <strong>named animations</strong> authored in <strong>LED Studio</strong> and triggered from any vision graph (<code>eidos:led.play</code> → <code>orion.publish("led.&lt;graph&gt;")</code>) or PDLib, using strict single-winner class/priority arbitration so safety and diagnostics always win:</p>
<p><strong><code>Board &lt; Graph &lt; Alert &lt; Illuminate &lt; Api</code></strong></p>
<ul>
  <li><strong><code>Board</code>:</strong> Default idle/ready animation when no higher class holds the ring.</li>
  <li><strong><code>Graph</code> (<code>eidos:led.play</code>):</strong> Named animations triggered or queued (<code>replace</code>, <code>queue</code>, <code>interrupt</code>, <code>once</code>, <code>clear</code>, <code>release</code>) directly by Daedalus pipelines — including 12 shipped dimmer defaults (<code>idle</code>, <code>looking</code>, <code>target</code>, <code>tracking</code>, <code>mapping</code>, <code>ml_detect</code>, <code>calibrating</code>, <code>capture_ok</code>, <code>prometheus</code>, <code>fault</code>, <code>illuminate</code>, <code>off</code>) plus any custom animation saved in LED Studio.</li>
  <li><strong><code>Alert</code> (Safety Override):</strong> Link loss (<code>link_lost</code>), OTA/flashing progress, and storage/signature faults (<code>write_failed</code>, <code>verify_mismatch</code>, <code>image_refused</code>) automatically supersede graph animations.</li>
  <li><strong><code>Illuminate</code>:</strong> Camera illumination lamp or calibration dark override.</li>
  <li><strong><code>Api</code> (<code>Locate</code> &amp; Direct Overrides):</strong> Highest priority. Click the inline <strong>Locate</strong> button on any online sidebar row (or <strong>Overview</strong> Quick Actions) to blink white, or trigger named animations directly via PDLib <code>LedRing::play_animation</code> / <code>release</code>.</li>
</ul>
<p><strong>Atlas UI Controls:</strong> Open <strong>LED Studio</strong> to author patterns or multi-keyframe timelines, save them by name to the board, set the persistent global <strong>Board Brightness (%)</strong> scale (<code>5–100%</code>), and inspect live active/queued requests.</p>`,
        media: [
          {
            file: "demo-led-studio.gif",
            alt: "Animated walkthrough of LED Studio 16-LED ring authoring and live Apply",
            caption: "Walkthrough — Author 16-LED ring patterns (Rainbow Wave, Comet, Alliance Split, Timeline) in LED Studio and Apply live to Raze.",
            badge: "Walkthrough · LED Studio",
          },
        ],
        code: {
          title: "CLI Equivalent — temporarily hold the LED ring dark during calibration or bench tests",
          tabs: [
            {
              lang: "bash",
              label: "Atlas CLI (atlas leds)",
              code: `# Hold the 16-LED ring completely dark until Ctrl-C / stdin closes,
# then automatically restore whatever state or animation it showed before.
$ atlas leds orion+tcp://raze-front.local:9200 dark
holding LED ring dark on raze-front.local (press Ctrl-C to restore)`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "raze-bootloader",
    section: "hardware",
    subgroup: "Raze",
    title: "Entering Bootloader (USB Boot Mode)",
    lead: "UI-first hardware + software procedure for placing Raze into USB Boot Mode from Atlas UI or via the left-side physical BOOT button, verifying USB enumeration, and recovering boards.",
    keywords: [
      "bootloader",
      "usb-boot",
      "boot button",
      "left side button",
      "boot rom",
      "recovery",
      "atlas ls",
      "atlas doctor usb",
      "stuck",
      "flashable",
    ],
    sections: [
      {
        id: "two-ways-bootloader",
        heading: "Two Ways to Enter USB Boot Mode (Atlas UI First)",
        html: `
<div class="pd-grid">
  <div class="pd-card"><h4>Method 1 · Atlas UI Buttonless Entry <span class="pd-tag">Fastest</span></h4><p>No enclosure access needed! While Raze is reachable over USB-C or Ethernet, select it under <strong>Boards &amp; Sensors</strong> in Atlas Desktop → open <strong>System ▾ → Updates &amp; Slots</strong> → click <strong>Enter USB Boot</strong>. Raze sets a one-shot hardware flag and reboots straight into its USB Boot ROM for the next boot only.</p></div>
  <div class="pd-card"><h4>Method 2 · Left-Side Physical BOOT Button <span class="pd-tag">Always Works</span></h4><p>Works even on blank eMMC, corrupted filesystems, or power-loss recovery! Uses the recessed circular tactile <strong>BOOT</strong> microswitch on the <strong>left side face</strong> (directly above the USB-A port) to latch Raze's immutable silicon Boot ROM at power-on.</p></div>
</div>`,
        media: [
          {
            file: "raze-ports-left.webp",
            alt: "Raze left side showing the exact location of the recessed physical BOOT button above the USB-A port",
            caption: "Left I/O face — hold the recessed circular BOOT button (highlighted) while plugging in the top USB-C cable to enter USB Boot ROM.",
            badge: "BOOT Button Location",
            callouts: [
              { x: 43, y: 43, lx: 74, ly: 20, label: "Hold BOOT Button (2 sec)", tone: "warn" },
              { x: 51, y: 68, lx: 78, ly: 74, label: "USB-A Host Port" },
            ],
          },
        ],
        visual: {
          id: "bootFlashFlow",
          caption: "Figure 5 — Complete USB Boot ROM entry, signed flasher upload, eMMC write/verify, and auto-reboot flow.",
        },
      },
      {
        id: "exact-boot-button-sequence",
        heading: "Physical BOOT Button Recovery Sequence & Atlas Detection",
        html: `
<p>Follow this exact power-on order whenever you need hardware USB Boot entry. Because Raze supports simultaneous 3-source diode-OR power (<code>2.5–36 V</code> DC-in + Passive PoE + USB-C), leaving any secondary power source plugged in prevents a true cold power-off:</p>
<ol class="pd-steps">
  <li><strong>Remove ALL Power Sources (Full Cold Reset):</strong> Unplug ALL connected power inputs — the bottom <strong>DC terminal</strong>, the right-side <strong>Ethernet / Passive PoE</strong> cable, and both <strong>USB-C</strong> cables. Wait <strong>3 full seconds</strong> so the board powers completely down.</li>
  <li><strong>Depress &amp; Hold the Left-Side BOOT Button:</strong> Use a small non-conductive pin or slender tool to press the recessed circular BOOT switch on the left face (directly above the USB-A port) until you feel the crisp tactile click — keep holding continuously.</li>
  <li><strong>Plug In Top USB-C While Holding BOOT:</strong> With the BOOT switch still depressed, plug a verified <strong>data-rated USB-C cable</strong> straight from a host computer USB port (bypass unpowered hubs) into Raze's <strong>top USB-C port</strong>.</li>
  <li><strong>Hold for 2 Full Seconds, Then Release:</strong> Keep steady pressure on the BOOT button for <strong>2.0 full seconds</strong> after plugging in USB-C so the silicon Boot ROM finishes sampling the bootstrap pin, then release.</li>
  <li><strong>Confirm in Atlas UI (Within 2 Seconds):</strong>
    <ul>
      <li><strong>Raw Boot ROM LED state:</strong> The 16-LED ring stays <strong>completely dark</strong> while in raw silicon Boot ROM (normal — <code>lemnosd</code> is not running yet).</li>
      <li><strong>Atlas Desktop:</strong> Within 2 seconds, a red-dot entry appears under <strong>Bootloaders</strong> in the left sidebar (and in <strong>All Devices → Bootloader devices</strong> as <code>Boot ROM, waiting</code>) with a <strong>Flash</strong> button.</li>
      <li><strong>RAM Flasher LED transition:</strong> As soon as you click <strong>Flash</strong> in Atlas, the signed RAM flasher loads and the LED ring transitions from dark → <strong>warm-white slow breath (<code>waiting</code>)</strong> → <strong>blue blink (<code>receiving</code>)</strong> → <strong>green progress ring (<code>writing</code>)</strong>.</li>
    </ul>
  </li>
</ol>
<div class="pd-callout info">
  <div class="pd-callout-title">Cannot Be Permanently Bricked (+ Automatic Boot-Loop Recovery)</div>
  Raze's USB Boot ROM resides in immutable mask-programmed silicon. Even if power fails mid-flash or eMMC is blank, repeating Steps 1–5 always brings Raze into USB Boot mode. In addition, if an installed OS slot fails to reach a healthy boot repeatedly, HeliOS automatically returns to USB Boot mode so Atlas can recover the board without pressing any button.
</div>`,
      },
      {
        id: "verifying-and-recovering-bootloader",
        heading: "CLI Equivalent: atlas usb-boot, atlas ls & atlas doctor usb",
        html: `<p>Prefer the terminal or scripting recovery in the pit? Use <code>atlas usb-boot</code> to reboot a running board into USB Boot, <code>atlas ls</code> to confirm enumeration, and <code>atlas doctor usb</code> to inspect USB port state without <code>sudo</code>:</p>`,
        code: {
          title: "CLI Equivalent — USB Boot entry, listing & USB diagnostics",
          tabs: [
            {
              lang: "bash",
              label: "atlas usb-boot & atlas ls",
              code: `# 1. Reboot a running board straight into USB Boot (no physical button needed).
#    Expect a ~20-25 s restart; the Orion session drops immediately as the board resets.
$ atlas usb-boot orion+tcp://raze-front.local:9200
the board's answer went with the restart (session closed); it went away 0.4 s after the ask
restarting into USB boot (usb-boot): the board comes back in its boot ROM for the next boot only

# 2. Confirm the board enumerated on this host's USB bus:
$ atlas ls
boards on this computer:
  in USB boot (RAZE boot ROM): serial 0123456789abcdef, port 1-3
next: run \`atlas flash --image <file.img.xz>\` to flash this board

# 3. Example when two boards are attached simultaneously (one in Boot ROM, one in storage gadget):
$ atlas ls
boards on this computer:
  in USB boot (RAZE boot ROM): serial 0123456789abcdef, port 1-3
  running its storage gadget (disk sdb): serial 9876543210fedcba, port 1-4
next: pass --device <serial> to \`atlas flash\` to pick one`,
            },
            {
              lang: "bash",
              label: "atlas doctor usb (Healthy vs Fault)",
              code: `# Diagnose why a board in Boot ROM is not showing up (reads sysfs + kernel log, no root needed):
$ atlas doctor usb --watch 5
  controller 0000:02:00.0 (1022:43f7, xhci_hcd): buses usb1 usb2, 8 ports, 2 devices
kernel log: read from journalctl -k, 412 lines

Port 1-3 (state addressed, hotplug):
  - a device is on the port but has not finished connecting (port state "addressed")
  - while watched it went not attached -> powered -> default -> addressed -> not attached
  - kernel log: the kernel saw a device on it 3 time(s) and never read its descriptor, last at 14:22:09
  What to do:
  1. Plug the board into another port, straight into the computer, not through a hub.
  2. Use a cable known to carry data; a charge-only cable powers the board but nothing shows up.
  3. Power the board off and on with the cable already in, holding its boot button, so its boot ROM starts talking to a port that is ready.
  Port 1-3 is on controller 0000:02:00.0 (1022:43f7, driver xhci_hcd, buses usb1 usb2). It also carries: nothing else.`,
            },
          ],
        },
      },
      {
        id: "bootloader-fault-table",
        heading: "USB Bootloader Pit Fault-Isolation Table",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>If This Happens…</th><th>Root Cause</th><th>Fix Immediately</th></tr></thead>
    <tbody>
      <tr><td><strong>Nothing appears under <em>Bootloaders</em> after holding BOOT</strong></td><td>A secondary power source (Passive PoE or DC-in) stayed connected, or cable is charge-only</td><td>Unplug ALL power sources (DC-in, Passive PoE, USB-C), wait 3 s, plug a verified data USB-C cable straight into the laptop while holding BOOT for 2 s, and check <em>Bootloaders</em> (or run <code>atlas doctor usb</code>).</td></tr>
      <tr><td><strong>LED ring lights up warm-white instead of staying dark</strong></td><td>BOOT button was released too early or missed the tactile switch</td><td>Unplug all power, press gently into the recessed left-side hole until you feel the tactile click, and hold for 2 full seconds after plugging USB-C.</td></tr>
      <tr><td><strong>Linux reports USB permission denied</strong></td><td>Missing non-root udev rule for USB Boot vendor/product IDs</td><td>Install the Atlas udev rule printed by <code>atlas doctor usb</code>, run <code>udevadm control --reload-rules</code>, and replug USB-C.</td></tr>
      <tr><td><strong>Repeated USB disconnects during enumeration</strong></td><td>Weak laptop USB port, unpowered hub, or damaged cable</td><td>Plug directly into another host USB port with a short data-rated USB-C cable (or supply DC-in / Passive PoE alongside USB-C after Boot ROM latches).</td></tr>
      <tr><td><strong>Board boots straight into Boot ROM on every power cycle</strong></td><td>eMMC is blank, previous flash was interrupted, or automatic boot-loop recovery triggered</td><td>Normal recovery behavior — select the board under <em>Bootloaders</em> in Atlas and click <strong>Flash</strong> (CLI: <code>atlas flash --image &lt;file&gt; --fresh</code>).</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "raze-flashing",
    section: "hardware",
    subgroup: "Raze",
    title: "First-Time Flashing & Storage Backup",
    lead: "UI-first signed HeliOS flashing walkthrough: flashing from Atlas Bootloaders, backing up /data calibrations, LED ring progress timeline, and CLI equivalents.",
    keywords: [
      "flash",
      "atlas flash",
      "atlas image",
      "fresh",
      "wipe",
      "backup-data",
      "sha256",
      "signed",
      "emmc",
      "led timeline",
    ],
    sections: [
      {
        id: "flash-walkthrough",
        heading: "Flashing Raze in Atlas UI (Step-by-Step)",
        html: `
<p>Atlas flashes Raze through a deterministic two-stage pipeline: first it loads a verified RAM flasher over USB Boot ROM (touching zero eMMC sectors), then it streams the compressed <code>.img.xz</code> image to internal 16 GB eMMC and performs a complete block-by-block SHA-256 read-back before restarting into HeliOS.</p>
<ol class="pd-steps">
  <li><strong>Back Up <code>/data</code> First (Optional for Rebuilds):</strong> If you are doing a full fresh rebuild on a calibrated running board, select your Raze under <strong>Boards &amp; Sensors</strong> → open <strong>System ▾ → Files &amp; Models</strong> → click <strong>Backup</strong> to save calibrations, mounts, and pipelines before erasing <code>/data</code>.</li>
  <li><strong>Select Your Board in Atlas Desktop:</strong> For a board in USB Boot mode, click it under <strong>Bootloaders</strong> in the left sidebar (or click <strong>Flash</strong> on its row in <strong>All Devices</strong>). For a running board, click <strong>Update</strong> in <strong>Overview</strong> Quick Actions (or <strong>System ▾ → Updates &amp; Slots → Install update</strong> / <strong>System ▾ → Maintenance → Flash &amp; Update</strong>).</li>
  <li><strong>Pick the Signed HeliOS Image &amp; Start Flash:</strong> Select your official signed <code>helios-raze-*.img.xz</code> image. Atlas verifies the manifest, board family, and SHA-256 digest automatically before writing a single byte.</li>
  <li><strong>Watch the 16-LED Ring Progress Timeline:</strong>
    <ul>
      <li><strong>Dark (0–2 s):</strong> Silicon Boot ROM receiving Stage-1 RAM flasher over USB.</li>
      <li><strong>Warm-white slow breath (<code>waiting</code>):</strong> RAM flasher booted and ready for the HeliOS image stream.</li>
      <li><strong>Blue blink (<code>receiving</code>):</strong> Streaming compressed HeliOS image chunks over USB.</li>
      <li><strong>Green filling progress ring (<code>writing</code>):</strong> Decompressing and writing blocks directly to internal 16 GB eMMC.</li>
      <li><strong>Yellow rotating chase (<code>verifying</code>):</strong> Full read-back SHA-256 verification across every written eMMC sector.</li>
      <li><strong>Solid green (<code>done</code>, 5 s):</strong> Verified clean! Raze automatically reboots into HeliOS and moves from <strong>Bootloaders</strong> to <strong>Boards &amp; Sensors</strong>.</li>
    </ul>
  </li>
</ol>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>If LED Ring Shows…</th><th>Meaning</th><th>Recovery Action</th></tr></thead>
    <tbody>
      <tr><td><strong>Solid Orange (<code>image_refused</code>)</strong></td><td>Wrong board family or invalid cryptographic signature</td><td>Download the matching signed Raze release image (verify with <code>atlas image &lt;file&gt;</code> if needed) and retry in Atlas.</td></tr>
      <tr><td><strong>Red / Violet Cross-Fade (<code>verify_mismatch</code>)</strong></td><td>Read-back SHA-256 mismatch (usually flaky USB hub/cable or bus drop)</td><td>Plug directly into a laptop USB port (bypass hubs), swap to a short data USB-C cable, and re-flash cleanly.</td></tr>
      <tr><td><strong>Red Stuck Bar (<code>write_failed</code>)</strong></td><td>eMMC write interrupted or voltage brownout mid-flash</td><td>Confirm supply holds ≥ 5.0 V (via USB-C, Passive PoE, or DC-in), re-enter Boot ROM, and re-flash; inspect <em>System ▾ → Logs</em> if it repeats.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "flash-modes",
        heading: "CLI Equivalent: Flashing Modes, atlas image & atlas flash",
        html: `
<p>Every Atlas UI flash uses the exact same core engine exposed by the <code>atlas</code> CLI. Never pass raw block device paths like <code>/dev/sdX</code> — Atlas rejects them to protect host disks and targets boards by serial or <code>/dev/disk/by-id/</code>:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Flag / Mode</th><th>What It Writes</th><th>Effect on <code>/data</code> (Calibrations &amp; Config)</th></tr></thead>
    <tbody>
      <tr><td><strong>Default (no flags)</strong></td><td>Writes the image's OS slot on running boards, or full disk on blank Boot ROM boards</td><td><strong>Preserves <code>/data</code></strong> and Ed25519 Orion board identity on running boards.</td></tr>
      <tr><td><code>--fresh</code></td><td>Restarts running boards into Boot ROM and writes the entire eMMC partition table cleanly</td><td><strong>Replaces <code>/data</code></strong> and Orion identity (requires <code>repin --reflashed</code> if previously pinned).</td></tr>
      <tr><td><code>--wipe</code></td><td>Opt-in full-disk zeroing of residual eMMC sectors past the compact image footprint</td><td>Zeroes residual storage (off by default to keep pit flashing fast).</td></tr>
      <tr><td><code>--backup-data &lt;dir&gt;</code></td><td>Read-only copy of <code>/data</code> (or a subpath via <code>--path /data/calibration</code>) off the board</td><td>Non-destructive; run before <code>--fresh</code> to save calibrations, mounts, and pipelines.</td></tr>
      <tr><td><code>--sha256 &lt;hex&gt;</code></td><td>Asserts both input decoded image and post-write eMMC read-back match the exact SHA-256 digest</td><td>Guarantees bit-exact match for team release verification scripts.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "CLI Equivalent — inspect image, backup /data, and flash Raze",
          tabs: [
            {
              lang: "bash",
              label: "atlas image & atlas flash",
              code: `# 1. Inspect an image manifest, board family, slot & digest without touching hardware:
$ atlas image helios-raze-2026.2.0.img.xz
image:   helios-raze-2026.2.0.img.xz
board:   raze
slot:    helios-raze-2026.2.0
bytes:   2147483648 (decoded)
sha256:  4f9a7c2e1b8d30f4a6e21c90b7d14e5f3a8c6b2d10e9f7a4c3b2d1e0f9a8b7c6

# 2. Flash the single board currently in USB Boot with full SHA-256 read-back verification:
$ atlas flash --image helios-raze-2026.2.0.img.xz \\
  --sha256 4f9a7c2e1b8d30f4a6e21c90b7d14e5f3a8c6b2d10e9f7a4c3b2d1e0f9a8b7c6
picked board 0123456789abcdef on port 1-3 (RAZE boot ROM)
stage 1/4: starting the Lemnos flasher in the board's RAM... ok
stage 2/4: the flasher is for a raze, and so is the image... ok
stage 3/4: writing 2147483648 bytes to eMMC... 100%
stage 4/4: verifying eMMC read-back SHA-256... matched
restarting board into HeliOS... done (exit 0)`,
            },
            {
              lang: "bash",
              label: "Backup /data & Factory Rebuild (--fresh)",
              code: `# 1. Back up /data (calibrations, mounts, pipelines, AI models) before a clean rebuild:
$ atlas flash --backup-data ./raze-backup-2026-03-14 --board 0123456789abcdef
copied 42 files from /data (label lemnos-data) -> ./raze-backup-2026-03-14
manifest written: ./raze-backup-2026-03-14/backup-manifest.json

# 2. Full factory rebuild of one board, whatever it runs now:
$ atlas flash --image helios-raze-2026.2.0.img.xz \\
  --device 0123456789abcdef --fresh`,
            },
          ],
        },
      },
      {
        id: "flash-exit-codes",
        heading: "CLI Exit Status Codes & Fleet Provisioning",
        html: `
<p>When provisioning multiple competition cameras (e.g., primary boards + a pit spare), verify the release image once, flash each board in Atlas Desktop (or with <code>--device &lt;serial&gt;</code>), assign static IPs and role hostnames (<code>raze-front</code>, <code>raze-rear</code>, <code>raze-spare</code>), and back up each calibrated board's <code>/data</code> before competition. If power is ever lost mid-flash, Raze's silicon Boot ROM stays intact — re-enter USB Boot and re-flash cleanly.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Exit Code</th><th>Meaning (<code>atlas ls</code> / <code>flash</code> / <code>doctor</code>)</th><th>Meaning (<code>slots</code> / <code>last-boot</code> / <code>rollback</code> / <code>usb-boot</code>)</th></tr></thead>
    <tbody>
      <tr><td><code>0</code></td><td>Operation verified and completed cleanly</td><td>Command succeeded and board confirmed state</td></tr>
      <tr><td><code>1</code></td><td>Flash, verification, or bus listing failed</td><td>Board refused or action failed (e.g., busy, bad signature, trial failed)</td></tr>
      <tr><td><code>2</code></td><td>Invalid CLI arguments / usage error</td><td>Invalid CLI arguments / usage error</td></tr>
      <tr><td><code>3</code></td><td>No single board to flash (0 boards, &gt;1 without <code>--device</code>, or serial not found)</td><td>Key pin rule refused board (identity changed — run <code>repin --reflashed</code> only after a known reflash)</td></tr>
      <tr><td><code>4</code></td><td>—</td><td>Outcome unknown after reconnect bound (check <code>atlas slots ... list</code> before retrying)</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "raze-ota-slots",
    section: "hardware",
    subgroup: "Raze",
    title: "Over-the-Air (OTA) Updates & A/B Slots",
    lead: "UI-first over-the-air updates over robot Ethernet — atomic inactive-slot writes, boot-attempt watchdog confirmation, 1-click rollback in Atlas System ▾ → Updates & Slots, and CLI equivalents.",
    keywords: [
      "ota",
      "slots",
      "a/b",
      "trial",
      "rollback",
      "watchdog",
      "confirm",
      "last-boot",
      "trusted keys",
      "atlas slots",
      "atlas rollback",
    ],
    sections: [
      {
        id: "slots-overview",
        heading: "Updating & Switching Slots in Atlas UI (Step-by-Step)",
        html: `
<p>Every Raze board maintains two complete immutable OS root partitions (<code>slot-a</code> and <code>slot-b</code>) plus a shared persistent <code>/data</code> partition. Installing an OTA update writes strictly into the <strong>inactive</strong> slot while your active slot keeps running untouched:</p>
<ol class="pd-steps">
  <li><strong>Open Updates &amp; Slots:</strong> Select your Raze under <strong>Boards &amp; Sensors</strong> in Atlas Desktop and open <strong>System ▾ → Updates &amp; Slots</strong> (you can also click <strong>Update</strong> in <strong>Overview</strong> Quick Actions or <strong>System ▾ → Maintenance → Flash &amp; Update</strong>).</li>
  <li><strong>Install Into the Inactive Slot:</strong> Click <strong>Install update</strong> and select your signed <code>helios-raze-*.img.xz</code> image. Atlas streams it over Orion (<code>:9200</code>) into the standby slot while verifying signature and digest automatically.</li>
  <li><strong>Trial Boot &amp; Confirm:</strong> Reboot into the newly written slot under hardware watchdog trial protection. Once healthy, click <strong>Confirm</strong> (or let automatic health-check confirmation promote it to <code>default</code>). All calibrations, mounts, and pipelines in <code>/data</code> carry over automatically.</li>
  <li><strong>Instant 1-Click Rollback:</strong> If anything looks off during pit testing, click <strong>Roll back</strong> (or <strong>Set as default</strong> on the known-good slot) in <strong>System ▾ → Updates &amp; Slots</strong> to return immediately.</li>
</ol>`,
        media: [
          {
            file: "demo-ota-slots.gif",
            alt: "Open System menu Updates & Slots to inspect atomic A/B OS slots and open the OTA uploader",
            caption: "Walkthrough — Open System ▾ → Updates & Slots to inspect active/standby A/B OS slots and launch the atomic OTA uploader.",
            badge: "Walkthrough · A/B OTA Slots",
          },
          {
            file: "ui-slots-flash.webp",
            alt: "Atlas Updates and A/B Slots screen",
            caption: "Atlas System ▾ → Updates & Slots — active/standby slot health, OTA installation, trial confirmation, and 1-click rollback.",
            badge: "Atlas UI",
          },
        ],
        visual: {
          id: "otaRollback",
          caption: "Figure 6 — Safe A/B OTA update with automatic hardware watchdog rollback on fault.",
        },
      },
      {
        id: "ab-state-machine",
        heading: "How Atomic A/B Trial Boots & Watchdog Rollback Work",
        html: `
<p>Every OTA update progresses through five hardware-enforced states so the previous known-good slot always stays intact until the new slot is proven healthy:</p>
<ol class="pd-steps">
  <li><strong><code>Steady State (Slot A = running + default)</code>:</strong> Normal competition operation. Both <code>running</code> and <code>default</code> point to <code>slot-a</code> and <code>/data</code> is mounted read-write.</li>
  <li><strong><code>Atomic Inactive Write (Installing → Slot B)</code>:</strong> Atlas streams the signed <code>.img.xz</code> over Orion (<code>:9200</code>) into inactive <code>slot-b</code>. <code>lemnosd</code> verifies target board family, cryptographic signature, and SHA-256 digest. If Ethernet drops or power cuts mid-transfer, <code>slot-a</code> is untouched.</li>
  <li><strong><code>Trial Armed (Boot-Attempt Watchdog Primed)</code>:</strong> Starting a trial arms a one-shot boot flag pointing the <em>next</em> boot to <code>slot-b</code> while keeping <code>default = slot-a</code>.</li>
  <li><strong><code>Trial Booting &amp; Hardware Watchdog Gate</code>:</strong> Raze reboots into <code>slot-b</code> with the hardware watchdog timer running:
    <ul>
      <li><strong>Path A — Healthy Confirmation (<code>Held</code>):</strong> Once <code>lemnosd</code> and core services initialize cleanly and confirm, <code>slot-b</code> becomes <code>default</code>.</li>
      <li><strong>Path B — Crash, Hung Service, or Power Loss (<code>Automatic Rollback</code>):</strong> If the trial fails health checks before the hardware watchdog expires, the watchdog resets the board, marks <code>slot-b</code> as <code>failed</code>, and boots straight back into known-good <code>slot-a</code>.</li>
    </ul>
  </li>
  <li><strong><code>Manual Instant Rollback</code>:</strong> Even after a clean trial boot, clicking <strong>Roll back</strong> in <strong>System ▾ → Updates &amp; Slots</strong> (or running <code>atlas rollback</code>) returns immediately to the previous <code>default</code> slot.</li>
</ol>`,
      },
      {
        id: "slots-cli-verbatim",
        heading: "CLI Equivalent: atlas slots, atlas last-boot & atlas rollback",
        html: `<p>Every button in Atlas <strong>System ▾ → Updates &amp; Slots</strong> maps directly to these <code>atlas</code> CLI commands:</p>`,
        code: {
          title: "CLI Equivalent — list, install, trial, confirm, last-boot & rollback",
          tabs: [
            {
              lang: "bash",
              label: "Full OTA Update & Trial Confirm",
              code: `# 1. Inspect currently installed slots, active/default flags, and retention policy:
$ atlas slots orion+tcp://raze-front.local:9200 list
running slot-a, default slot-a, keep 2
slot-a         running default          helios-raze-2026.1.0
slot-b                                  helios-raze-2026.0.4

# 2. Stream a signed HeliOS image into the inactive slot over robot Ethernet:
$ atlas slots orion+tcp://raze-front.local:9200 install helios-raze-2026.2.0.img.xz
uploading helios-raze-2026.2.0.img.xz...
verifying signature and digest on board...
writing inactive slot...
installed as slot-b

# 3. Reboot into slot-b under hardware watchdog trial protection and follow the outcome:
$ atlas slots orion+tcp://raze-front.local:9200 trial slot-b
trial of slot-b started; following it to its outcome
came back in the trial slot slot-b: the trial held, confirmed by the board (health-check) at 2026-03-14T16:08:41Z.

# 4. Explicitly promote a pending trial slot to default (if manual confirmation mode is active):
$ atlas slots orion+tcp://raze-front.local:9200 confirm slot-b
confirmed slot-b as default`,
            },
            {
              lang: "bash",
              label: "atlas last-boot & atlas rollback",
              code: `# Inspect why the board's previous boot ended (crucial after an automatic rollback or mid-match reset):
$ atlas last-boot orion+tcp://raze-front.local:9200
last boot: boot 42 ran slot-b (recorded 2026-03-14T16:12:04Z); outcome: rolled-back; reset: watchdog
the restart was asked for by: trial-watchdog

# Check slot state after an automatic watchdog rollback (note "failed" marker on slot-b):
$ atlas slots orion+tcp://raze-front.local:9200 list
running slot-a, default slot-a, keep 2
slot-a         running default          helios-raze-2026.1.0
slot-b         failed                   helios-raze-2026.2.0

# Manually abort an unconfirmed running trial and immediately return to the default slot:
$ atlas rollback orion+tcp://raze-front.local:9200
restarting into default slot slot-a (trial aborted)`,
            },
          ],
        },
      },
      {
        id: "rollback-loop-troubleshooting",
        heading: "Pit Fault-Isolation: Failed Trial or Rollback Loop",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Last-Boot / Symptom</th><th>Likely Root Cause</th><th>Resolution</th></tr></thead>
    <tbody>
      <tr><td><code>outcome: rolled-back; reset: watchdog</code></td><td>Trial image failed health check or hung during hardware init</td><td>Board is already safely back on <code>default</code> slot. Export diagnostics from <em>Overview</em> or <em>System ▾ → Logs</em>, verify image digest, and stay on the known-good slot for matches.</td></tr>
      <tr><td><code>reset: brownout</code> during trial boot</td><td>Power supply sagged below <code>5.0 V</code> during boot</td><td>Verify supply holds ≥ 5.0 V (via <code>2.5–36 V</code> DC-in, Passive PoE, or powered USB-C) before retrying the trial in <em>System ▾ → Updates &amp; Slots</em>.</td></tr>
      <tr><td><strong>Board refuses install with <code>BUSY</code></strong></td><td>Another OTA install or flash job is already active on this board</td><td>Check Atlas <em>Tools → Jobs</em>; wait for the active job to finish before starting another update.</td></tr>
      <tr><td><strong>Repeated rollback even on a known-good release image</strong></td><td>Corrupt custom pipeline or config file inside <code>/data</code> crashing startup</td><td>Back up calibrations via <em>System ▾ → Files &amp; Models → Backup</em> (or <code>atlas flash --backup-data</code>), run a fresh flash, and restore only calibration files.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "raze-networking",
    section: "hardware",
    subgroup: "Raze",
    title: "Networking, Static IPs & mDNS",
    lead: "UI-first FRC competition static IP setup (10.TE.AM.x / 255.255.255.0), mDNS hostnames, FMS & robot firewall port tables, USB-NCM pit tethering, and master pit fault-isolation trees.",
    keywords: [
      "networking",
      "static ip",
      "subnet",
      "255.255.255.0",
      "dhcp",
      "mdns",
      "usb-ncm",
      "orion",
      "9200",
      "5800",
      "5810",
      "fms",
      "firewall",
      "ports",
      "hostname",
      "troubleshooting",
    ],
    sections: [
      {
        id: "frc-static-ip-scheme",
        heading: "Configure FRC Competition Static IPs in Atlas UI (10.TE.AM.x / 255.255.255.0)",
        html: `
<p>On an official FIRST FMS competition field, every robot runs on its own isolated <code>/24</code> VLAN derived from your FRC team number. Always assign every Raze camera a <strong>static IP</strong> with subnet mask <strong><code>255.255.255.0</code></strong> and gateway <strong><code>10.TE.AM.1</code></strong> so cameras never wait on DHCP timeouts after a power cycle:</p>
<ol class="pd-steps">
  <li><strong>Open Your Board in Atlas UI:</strong> Select your Raze under <strong>Boards &amp; Sensors</strong> in Atlas Desktop (or open <code>http://&lt;hostname&gt;.local:5800</code> in a browser).</li>
  <li><strong>Set Hostname &amp; Static IP:</strong> Open <strong>System ▾ → Network &amp; NT4</strong>, give the camera a clear role hostname (<code>raze-front</code>, <code>raze-rear</code>), and assign static IP <code>10.TE.AM.11</code> (<code>.12</code>, <code>.13</code> for additional cameras), subnet mask <code>255.255.255.0</code>, and gateway <code>10.TE.AM.1</code>.</li>
  <li><strong>Point NT4 to Your Controller:</strong> Enter your FRC team number (or set NT4 server explicitly to <code>10.TE.AM.2</code>) and save.</li>
</ol>
<ul>
  <li><strong>Team IP Formula:</strong> Split your team number into the two middle octets: <code>TE = floor(team / 100)</code>, <code>AM = team mod 100</code>.
    <ul>
      <li>Team <strong><code>254</code></strong> → <code>10.2.54.x</code> (gateway <code>10.2.54.1</code>, controller <code>10.2.54.2</code>, Raze #1 <code>10.2.54.11</code>)</li>
      <li>Team <strong><code>1678</code></strong> → <code>10.16.78.x</code> (gateway <code>10.16.78.1</code>, controller <code>10.16.78.2</code>, Raze #1 <code>10.16.78.11</code>)</li>
      <li>Team <strong><code>10234</code></strong> → <code>10.102.34.x</code> (gateway <code>10.102.34.1</code>, controller <code>10.102.34.2</code>, Raze #1 <code>10.102.34.11</code>)</li>
    </ul>
  </li>
  <li><strong>Subnet Mask:</strong> Always <strong><code>255.255.255.0</code></strong> (<code>/24</code>). A mismatched mask (such as <code>255.0.0.0</code>) breaks FMS routing between the robot radio and Driver Station.</li>
  <li><strong>mDNS Hostnames (<code>&lt;name&gt;.local</code>):</strong> mDNS provides zero-config discovery in the pit and over USB-NCM, while explicit static IPs guarantee instant match connection even when venue multicast traffic is heavy.</li>
</ul>`,
      },
      {
        id: "ports-and-ips",
        heading: "Complete FMS & Robot Firewall Port Reference",
        html: `
<p>FIRST FMS strictly filters traffic between the Driver Station and the robot radio, forwarding only designated FRC port bands (including <code>5800–5810</code> and <code>1181–1190</code>) across the arena Wi-Fi while allowing unrestricted Gigabit LAN traffic inside your robot's Ethernet switch:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Device / Service</th><th>Address / Port &amp; Protocol</th><th>FMS Field Access</th><th>Competition Role &amp; Notes</th></tr></thead>
    <tbody>
      <tr><td><strong>On-Board Atlas / HeliOS Web UI</strong></td><td><code>5800/TCP</code> (HTTP)</td><td><strong>FMS Allowed</strong> (5800–5810 band)</td><td>Full browser cockpit served directly by every HeliOS board (<code>http://10.TE.AM.11:5800</code> or <code>http://raze-front.local:5800</code>).</td></tr>
      <tr><td><strong>Live MJPEG / WebRTC Preview Streams</strong></td><td><code>5801–5809/TCP,UDP</code> &amp; <code>1181–1190/TCP</code></td><td><strong>FMS Allowed</strong> (4 Mbps total cap)</td><td>Elastic / Glass camera streams (<code>/CameraPublisher/&lt;name&gt;</code>). Cap matches to <code>?fps=15&amp;quality=60</code> to stay safely inside the 4 Mbps radio limit.</td></tr>
      <tr><td><strong>WPILib NetworkTables 4 (NT4)</strong></td><td><code>10.TE.AM.2</code> · <code>5810/TCP</code></td><td><strong>FMS Allowed</strong></td><td>Primary robot controller (SystemCore / roboRIO) NT4 broker for poses, target telemetry, and dashboard publishing.</td></tr>
      <tr><td><strong>Orion Control, PDLib &amp; OTA Transport</strong></td><td><code>9200/TCP &amp; UDP</code></td><td><strong>Robot LAN / USB-NCM</strong> (internal switch)</td><td>High-rate zero-blocking binary telemetry between Raze, SystemCore, roboRIO, and pit Atlas laptops. Never needs to cross the FMS radio during matches.</td></tr>
      <tr><td><strong>mDNS / DNS-SD Discovery</strong></td><td><code>5353/UDP</code> (<code>224.0.0.251</code>)</td><td><strong>Pit LAN &amp; USB-NCM</strong></td><td>Auto-discovers <code>&lt;hostname&gt;.local</code> boards and Orion peers with zero host configuration.</td></tr>
      <tr><td><strong>Atlas Local USB/Orion Gateway</strong></td><td><code>9210/TCP</code> (default <code>127.0.0.1</code>)</td><td><strong>Pit Host Only</strong></td><td>Used by <code>atlas gateway</code> / <code>atlas tunnel</code> for forwarding USB-attached devices across a pit network.</td></tr>
      <tr><td><strong>Raze Cameras (Recommended Static IPs)</strong></td><td><code>10.TE.AM.11 – 10.TE.AM.19</code> (<code>/24</code>)</td><td><strong>Robot LAN + FMS</strong></td><td>Keep <code>.1</code> for radio, <code>.2</code> for controller, <code>.5</code> for Driver Station, and <code>.11–.19</code> for Raze cameras.</td></tr>
      <tr><td><strong>USB-C Tether (USB-NCM)</strong></td><td>Dedicated USB link-local subnet</td><td><strong>Pit Bench Only</strong></td><td>Driverless direct laptop Ethernet over USB-C; always uses a bound <strong>never-default</strong> route profile so plugging in Raze never drops laptop Wi-Fi.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout info">
  <div class="pd-callout-title">Linux / NetworkManager Never-Default USB-NCM Rule</div>
  When connecting to a Raze over USB-C on Linux, always keep its USB Ethernet profile bound as <code>ipv4.never-default yes</code> (Atlas sets and respects dedicated bound profiles — never run generic <code>nmcli dev connect</code> that hijacks your laptop's default internet route).
</div>`,
      },
      {
        id: "fms-bandwidth-budget-and-check",
        heading: "FMS 4 Mbps Radio Bandwidth Budget & CLI Fleet Check",
        html: `
<p>On the competition field, the FMS radio enforces a hard <strong>4 Mbps</strong> bandwidth limit between your robot and Driver Station. Orion pose traffic stays strictly inside your robot's Gigabit Ethernet switch and consumes <strong>0 kbps</strong> of arena Wi-Fi, while live dashboard video streams cross the radio and must be throttled cleanly:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Traffic Stream</th><th>Crosses FMS Radio?</th><th>Typical Bitrate</th><th>Match Configuration Rule</th></tr></thead>
    <tbody>
      <tr><td><strong>Driver Station Control + WPILib Telemetry</strong></td><td>Yes</td><td><code>0.15 – 0.35 Mbps</code></td><td>Reserved priority baseline — never starve this band.</td></tr>
      <tr><td><strong>Orion 100 FPS Pose + IMU (<code>:9200</code>)</strong></td><td><strong>No</strong> (robot switch only)</td><td><code>0 Mbps</code> on radio (<code>~1.5 Mbps</code> on robot LAN)</td><td>Runs at full 100–120 Hz between Raze and SystemCore/roboRIO with zero Wi-Fi penalty.</td></tr>
      <tr><td><strong>1× Elastic MJPEG Stream (Throttled)</strong></td><td>Yes (<code>:5801</code> / <code>:1181</code>)</td><td><code>0.8 – 1.4 Mbps</code></td><td>Use <code>?fps=15&amp;quality=60</code> (or <code>640×400</code> preview); leaves huge headroom for dual cameras.</td></tr>
      <tr><td><strong>Unthrottled 1280×800 @ 60 FPS MJPEG</strong></td><td>Yes</td><td><strong><code>&gt; 8.0 Mbps</code> (OVER LIMIT)</strong></td><td><strong>Never use on FMS</strong> — saturates radio queue and induces Driver Station lag spikes.</td></tr>
    </tbody>
  </table>
</div>
<p>In Atlas UI, open <strong>All Devices</strong> to confirm every camera shows <strong>Online</strong> with its expected static IP and confirmed OS slot. For scripted pre-match checks, use the CLI equivalent below:</p>`,
        code: {
          title: "CLI Equivalent — pre-match fleet network & slot verification script",
          tabs: [
            {
              lang: "bash",
              label: "Pit Fleet Health Check",
              code: `# Verify static IP reachability, On-Board Web UI :5800, confirmed A/B slot, and clean last-boot
for cam in 10.2.54.11 10.2.54.12; do
  echo "=== Checking $cam ==="
  ping -c 1 -W 1 "$cam" >/dev/null && echo "  ICMP: OK" || echo "  ICMP: FAIL"
  curl -sfI "http://$cam:5800" >/dev/null && echo "  WebUI :5800: OK" || echo "  WebUI :5800: FAIL"
  atlas slots "orion+tcp://$cam:9200" list
  atlas last-boot "orion+tcp://$cam:9200"
done

# Example output on a healthy dual-Raze swerve robot:
# === Checking 10.2.54.11 ===
#   ICMP: OK
#   WebUI :5800: OK
# running slot-a, default slot-a, keep 2
# slot-a         running default          helios-raze-2026.2.0
# slot-b                                  helios-raze-2026.1.0
# last boot: boot 19 ran slot-a (recorded 2026-03-14T17:04:12Z); outcome: ok; reset: power-on`,
            },
          ],
        },
      },
      {
        id: "master-pit-fault-trees",
        heading: "Master Competition Pit Fault-Isolation Trees",
        html: `
<p>When something goes wrong in the pit before a match, follow these six deterministic isolation trees from top to bottom:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Fault Scenario</th><th>Step 1 — Observe</th><th>Step 2 — Isolate</th><th>Step 3 — Recover</th></tr></thead>
    <tbody>
      <tr>
        <td><strong>1. No Power / Brownout Reset Loop</strong></td>
        <td>Check 16-LED ring &amp; Atlas <em>Overview / System ▾ → Hardware</em> voltage chart; check <em>System ▾ → Updates &amp; Slots</em> last boot (CLI: <code>atlas last-boot</code>) for <code>reset: brownout</code>.</td>
        <td>Confirm supply rail holds <code>≥ 5.0 V</code> under load across whichever inputs are connected (<code>2.5–36 V</code> DC-in, Passive PoE, and/or USB-C).</td>
        <td>Reseat DC terminal leads, verify Passive PoE injector power (remember Raze uses Passive PoE only), or add a redundant diode-OR power source.</td>
      </tr>
      <tr>
        <td><strong>2. No USB Boot Device Enumerating</strong></td>
        <td>Check <em>Bootloaders</em> in Atlas sidebar (CLI: <code>atlas ls</code> and <code>atlas doctor usb --watch 5</code>).</td>
        <td>Verify ALL power sources (DC-in, Passive PoE, and USB-C) were unplugged before holding left-side BOOT for 2 full seconds; check for charge-only cable or unpowered hub.</td>
        <td>Cold-unplug all cables for 3 s, plug a verified data USB-C cable directly into the laptop while holding BOOT for 2 s, and apply any Linux udev hint from <code>atlas doctor usb</code>.</td>
      </tr>
      <tr>
        <td><strong>3. No Ethernet / mDNS Link (<code>link_lost</code>)</strong></td>
        <td>Ring breathes red; check RJ45 link/activity LEDs on robot switch; check board over USB-C in Atlas <em>System ▾ → Network &amp; NT4</em>.</td>
        <td>If static IP responds but <code>.local</code> fails, venue mDNS is congested. If neither responds, inspect Ethernet cable and switch port.</td>
        <td>Replace damaged patch cable, verify static IP <code>10.TE.AM.11 / 255.255.255.0</code> and gateway <code>10.TE.AM.1</code>, and point NT4 broker directly to <code>10.TE.AM.2</code>.</td>
      </tr>
      <tr>
        <td><strong>4. Board Stuck in A/B Rollback Loop</strong></td>
        <td>Open <em>System ▾ → Updates &amp; Slots</em> in Atlas (CLI: <code>atlas slots &lt;addr&gt; list</code> &amp; <code>atlas last-boot</code>).</td>
        <td>Distinguish bad OTA image (<code>failed</code> on standby slot, <code>outcome: rolled-back</code>) from power sag during boot (<code>reset: brownout</code>) or bad <code>/data</code> config.</td>
        <td>Stay on confirmed <code>default</code> slot for matches; verify image digest; if <code>/data</code> is corrupt, back up calibrations via <em>System ▾ → Files &amp; Models → Backup</em> and run a fresh flash.</td>
      </tr>
      <tr>
        <td><strong>5. Thermal Throttling</strong></td>
        <td>Check SoC temperature in Atlas <em>System ▾ → Hardware</em> and pipeline frame time in <em>Cameras &amp; Pipelines</em>.</td>
        <td>Inspect left, right, and bottom louvers for tape, shields, or wire bundles blocking airflow; verify the 4 outer case assembly screws were never loosened.</td>
        <td>Clear obstructions around all louvers, lower dashboard MJPEG preview rate, or trim redundant CV nodes to keep CPU headroom comfortable.</td>
      </tr>
      <tr>
        <td><strong>6. Black or Frozen Camera Stream</strong></td>
        <td>Open Atlas <em>Cameras &amp; Pipelines</em>; check exposure value, sensor mode, and the top-right FPS/resolution/latency pill.</td>
        <td>Check lens cap / debris; verify manual exposure isn't accidentally set to <code>50 µs</code> in a dim pit; check Styx status in <em>System ▾ → Logs</em>.</td>
        <td>Remove lens cap, set manual exposure to <code>1500 µs</code> + low gain in <em>Camera Controls</em>, re-select <code>1280×800</code> global-shutter mode, or redeploy <code>apriltag-live</code>.</td>
      </tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
];
