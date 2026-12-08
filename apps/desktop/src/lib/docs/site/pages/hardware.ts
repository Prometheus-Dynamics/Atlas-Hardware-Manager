import type { DocPage } from "../types";

export const HARDWARE_PAGES: DocPage[] = [
  {
    id: "raze-overview",
    section: "hardware",
    subgroup: "Raze",
    title: "Raze Overview & Full Specifications",
    lead: "Prometheus Dynamics' flagship FRC vision camera — engineered for 120 FPS global-shutter AprilTag localization, 5–24 V DC robot power + PoE, integrated 6-axis IMU, and rugged CNC thermal housing.",
    keywords: [
      "raze",
      "specs",
      "specifications",
      "power",
      "5-24v",
      "poe",
      "global shutter",
      "imu",
      "emmc",
      "led ring",
      "thermal",
      "partitions",
      "hardware isp",
    ],
    heroMedia: {
      file: "raze-hero.webp",
      alt: "Prometheus Raze vision camera 3/4 studio render",
      caption: "Prometheus Raze — anodized CNC aluminum thermal housing, global-shutter optical assembly, and 16-LED addressable ring.",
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
      <tr><td><strong>Vision Processor</strong></td><td>Quad-core 64-bit ARM vision processor with hardware ISP &amp; JPEG/video encoding</td><td>Runs 60–120 FPS AprilTag localization or real-time stereo depth with zero thermal throttling.</td></tr>
      <tr><td><strong>Optical Sensor</strong></td><td>Global-shutter 120 FPS monochrome optical sensor, 1280×800 native resolution, M12×0.5 interchangeable lens with lock ring</td><td>Zero rolling-shutter skew or jello distortion during aggressive swerve spins (720°/s) and defensive impacts.</td></tr>
      <tr><td><strong>Inertial Sensing</strong></td><td>Integrated 6-DOF IMU (high-rate gyroscope + accelerometer) &amp; 3-axis magnetometer</td><td>Feeds time-aligned orientation and 6-DOF vision heading fusion directly inside HeliOS without external CAN wiring.</td></tr>
      <tr><td><strong>Internal Storage</strong></td><td>16 GB high-endurance internal eMMC (immutable A/B OS slots + persistent <code>/data</code>)</td><td>Immune to SD-card vibration ejection and contact corrosion; supports automatic watchdog A/B rollback.</td></tr>
      <tr><td><strong>Power Input</strong></td><td><strong>Wide DC Robot Power Input (5 V – 24 V DC, 12 V nominal FRC battery) + Gigabit PoE (IEEE 802.3af/at)</strong></td><td>Wire straight from a PDH / PDP breaker or PoE switch — no fragile external 5 V buck converter required.</td></tr>
      <tr><td><strong>Power Telemetry</strong></td><td>On-board power monitor (live bus voltage, input current, and instantaneous wattage)</td><td>Logs continuous voltage-sag waveforms in Atlas Vitals and diagnostic bundles to expose wiring issues early.</td></tr>
      <tr><td><strong>Status &amp; Lamp Ring</strong></td><td>16-LED addressable RGBW LED ring with machined optical diffuser</td><td>Displays 15 instant diagnostic status codes, camera illumination lamp override, and custom PDLib / LED Studio effects.</td></tr>
      <tr><td><strong>Connectivity</strong></td><td>Gigabit Ethernet (with IEEE PoE), Top USB-C (direct USB-NCM pit tether + USB Boot), Left USB-A Host port, Bottom Aux USB-C</td><td>Single-cable PoE robot link, driverless USB-C pit tether, and hot-plug USB UVC / stereo expansion.</td></tr>
      <tr><td><strong>Enclosure &amp; Cooling</strong></td><td>Two-piece anodized CNC 6061 aluminum thermal housing with left, right, and bottom airflow louvers</td><td>Conducts SoC heat evenly into the chassis shell; recessed connectors survive direct bumper and game-piece impacts.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout ok">
  <div class="pd-callout-title">Robot Power vs. Bench USB-C Power</div>
  On the robot, Raze accepts <strong>5 V – 24 V DC</strong> directly (12 V nominal FRC battery power or IEEE 802.3af/at PoE) with full onboard regulation across battery sags down to 6 V. When running strictly on a bench over <strong>USB-C alone</strong> with no DC or PoE power attached, use a solid <strong>≥ 5.0 V / 3 A</strong> USB port or powered hub so rail voltage stays cleanly above the brownout floor under full vision + LED ring load.
</div>`,
      },
      {
        id: "raze-electrical-thermal-ratings",
        heading: "Electrical, Thermal & Storage Ratings",
        html: `
<p>Size your robot PDH breakers, PoE switch wattage budget, and chassis airflow envelope against these verified operating limits:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Nominal / Typical</th><th>Limit / Threshold</th><th>Engineering Notes</th></tr></thead>
    <tbody>
      <tr><td><strong>Robot DC Input Range</strong></td><td><code>12.0 – 13.2 V DC</code></td><td><code>5.0 V min – 24.0 V max</code></td><td>Survives deep FRC battery sag during 4-module swerve acceleration without rebooting.</td></tr>
      <tr><td><strong>Bench USB-C Supply Rail</strong></td><td><code>5.05 – 5.20 V DC</code></td><td><code>≥ 5.00 V under load</code></td><td>Measured by on-board power monitor; unpowered hubs or thin 28 AWG cables sag below 4.75 V.</td></tr>
      <tr><td><strong>Power Draw — Idle / Discovery</strong></td><td><code>3.5 – 4.2 W</code></td><td><code>~0.35 A @ 12 V</code></td><td>HeliOS + <code>lemnosd</code> + Orion + On-Board Web UI <code>:5800</code> idle.</td></tr>
      <tr><td><strong>Power Draw — 100 FPS AprilTag</strong></td><td><code>5.5 – 7.2 W</code></td><td><code>~0.60 A @ 12 V</code></td><td>Continuous <code>apriltag-live</code> + hardware ISP + Gigabit Ethernet + NT4 telemetry.</td></tr>
      <tr><td><strong>Peak Draw (Full White LEDs + USB-A)</strong></td><td><code>10.5 – 12.5 W</code></td><td><code>15.4 W (802.3af Class 3)</code></td><td>Includes 16-LED RGBW ring at 100% brightness + 500 mA USB-A UVC peripheral.</td></tr>
      <tr><td><strong>Thermal Envelope</strong></td><td><code>48 – 64 °C</code> SoC</td><td><code>&lt; 75 °C</code> target / <code>80 °C</code> throttle</td><td>Requires ≥ 10 mm unobstructed airflow beside left, right, and bottom louvers.</td></tr>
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
        heading: "Global-Shutter Optical & 6-DOF Inertial Engineering Deep Dive",
        html: `
<p>Standard consumer webcams use rolling shutters that scan pixel rows sequentially over 8–16 ms. During a <code>540°/s</code> FRC swerve spin, a rolling shutter shears a vertical AprilTag edge by 6–12 pixels between top and bottom rows, injecting up to 15 cm of false PnP depth jitter. Raze's <strong>global-shutter 120 FPS sensor</strong> exposes every pixel in the 1280×800 array simultaneously, freezing tags cleanly whenever exposure is locked ≤ <code>2.0 ms</code>:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Sensor / Peripheral</th><th>Key Engineering Behavior</th><th>Competition Benefit</th></tr></thead>
    <tbody>
      <tr><td><strong>Global-Shutter 120 FPS Sensor</strong></td><td>Simultaneous full-frame integration; monochrome sensitivity avoids Bayer color interpolation loss on black/white AprilTags</td><td>Higher contrast in dim gym lighting and sharper sub-pixel quad corners at 5+ meters.</td></tr>
      <tr><td><strong>M12×0.5 Interchangeable Optics</strong></td><td>Standard M12 threaded barrel with knurled lock ring; supports wide-angle (~90°–110° DFOV) or narrow long-range lenses</td><td>Swap FOV per role (wide for close reef/intake, narrower for long-range field tags) and lock focus permanently.</td></tr>
      <tr><td><strong>6-DOF IMU + 3-Axis Magnetometer</strong></td><td>High-rate onboard gyroscope &amp; accelerometer hardware-timestamped against camera frame mid-exposure</td><td>Enables gyro-assisted heading rejection during single-tag ambiguity flips without adding CAN bus traffic.</td></tr>
      <tr><td><strong>On-Board Power Monitor</strong></td><td>Continuous bus voltage, current, and wattage telemetry logged by <code>lemnosd</code></td><td>Catches failing PDH crimps, sagging USB-C ports, and PoE brownouts before an elimination match.</td></tr>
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
          caption: "Figure 4 — Raze integrated compute, global-shutter imaging, inertial sensing, wide-range DC power, and I/O.",
        },
      },
    ],
  },
  {
    id: "raze-ports-wiring",
    section: "hardware",
    subgroup: "Raze",
    title: "Ports, Power & Wiring",
    lead: "Complete 4-side annotated port & connector guide covering the left-side BOOT button & USB-A host port, right-side Gigabit Ethernet/PoE, top USB-C tether/bootloader port, bottom 5–24 V DC power input & Aux USB-C, and competition wiring.",
    keywords: [
      "ports",
      "wiring",
      "ethernet",
      "poe",
      "usb-c",
      "usb-a",
      "dc power",
      "5-24v",
      "boot button",
      "side button",
      "vents",
      "ferrule",
      "awg",
      "pdh",
      "breaker",
      "voltage drop",
    ],
    sections: [
      {
        id: "annotated-port-views",
        heading: "All Four Sides — Annotated Port & Connector Views",
        html: `<p>Every connector on Raze is recessed into the CNC aluminum chassis for impact protection. Click any angle below to open the full-resolution zoom lightbox:</p>`,
        media: [
          {
            file: "raze-ports-left.webp",
            alt: "Close-up of Raze left side face showing recessed physical BOOT button, USB-A host port, and thermal louvers",
            caption: "Left I/O face — recessed physical BOOT button (for USB Boot ROM recovery), USB-A host expansion port, and left airflow louvers.",
            badge: "Left Side (BOOT + USB-A)",
            callouts: [
              { x: 43, y: 43, lx: 74, ly: 16, label: "Physical BOOT Button", tone: "warn" },
              { x: 51, y: 68, lx: 78, ly: 78, label: "USB-A Host Port" },
              { x: 31, y: 58, lx: 18, ly: 86, label: "Thermal Louvers" },
            ],
          },
          {
            file: "raze-ports-side.webp",
            alt: "Close-up of Raze right side showing Gigabit Ethernet PoE port and cooling louvers",
            caption: "Right I/O face — Gigabit Ethernet / PoE jack (1 Gbps + IEEE PoE power) and right machined cooling louvers.",
            badge: "Right Side (Ethernet + PoE)",
            callouts: [
              { x: 52, y: 60, lx: 24, ly: 18, label: "Gigabit Ethernet + PoE" },
              { x: 69, y: 58, lx: 82, ly: 20, label: "Thermal Louvers" },
              { x: 36, y: 50, lx: 22, ly: 86, label: "16-LED Ring + Lens" },
            ],
          },
          {
            file: "raze-ports-top.webp",
            alt: "Close-up of Raze top connector face showing recessed USB-C port and flanking screw holes",
            caption: "Top edge — recessed USB-C port (driverless USB-NCM pit tether + USB Boot flashing) with flanking strain-relief threads.",
            badge: "Top Edge (USB-C Boot/Tether)",
            callouts: [
              { x: 68, y: 51, lx: 74, ly: 18, label: "USB-C (NCM Tether + USB Boot)" },
              { x: 57, y: 44, lx: 24, ly: 18, label: "Strain-Relief Threads" },
            ],
          },
          {
            file: "raze-ports-bottom.webp",
            alt: "Close-up of Raze bottom edge showing 5-24 V DC power terminal, auxiliary USB-C port, and bottom airflow louvers",
            caption: "Bottom edge — wide-range 5–24 V DC robot power terminal block, auxiliary USB-C port, and 7 bottom thermal exhaust louvers.",
            badge: "Bottom Edge (5–24 V DC + Aux)",
            callouts: [
              { x: 69, y: 24, lx: 78, ly: 10, label: "5–24 V DC Power Input", tone: "ok" },
              { x: 37, y: 15, lx: 20, ly: 10, label: "Aux USB-C + Strain Relief" },
              { x: 47, y: 44, lx: 20, ly: 72, label: "Bottom Thermal Louvers" },
            ],
          },
        ],
      },
      {
        id: "connector-electrical-spec",
        heading: "Connector Electrical & Mechanical Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Face</th><th>Interface</th><th>Electrical / Mechanical Spec</th><th>Primary Competition Function</th></tr></thead>
    <tbody>
      <tr><td><strong>Bottom</strong></td><td>2-Pin Push-Lock DC Terminal (Weidmuller-style)</td><td><code>5–24 V DC</code>, accepts <code>16–18 AWG</code> ferruled wire (strip 8–9 mm)</td><td>Primary 12 V FRC robot battery power from dedicated 5 A–10 A PDH/PDP breaker channel.</td></tr>
      <tr><td><strong>Right</strong></td><td>Gigabit RJ45 + IEEE PoE</td><td>1000BASE-T + IEEE 802.3af (15.4 W) / 802.3at (30 W) PD</td><td>Single-cable competition Ethernet + PoE power from robot PoE switch or active injector.</td></tr>
      <tr><td><strong>Top</strong></td><td>Recessed USB-C + M2.5 flanking threads</td><td>USB High-Speed Device (USB-NCM Ethernet + USB Boot ROM) + 5 V bench input</td><td>Pit laptop tether, USB Bootloader flashing, and bench-only testing (≥ 5.0 V source).</td></tr>
      <tr><td><strong>Left</strong></td><td>Recessed Physical BOOT Switch + USB-A Host</td><td>Tactile momentary microswitch; USB-A 5 V host (up to 900 mA peripheral load)</td><td>Hardware Boot ROM recovery + hot-plug USB UVC / stereo intake cameras.</td></tr>
      <tr><td><strong>Bottom</strong></td><td>Auxiliary USB-C</td><td>Accessory / service USB-C with flanking retention holes</td><td>Secondary service access when top clearance is constrained by superstructure.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "wiring-best-practices",
        heading: "FRC Competition Wiring, Ferrules, Breakers & Voltage-Drop Verification",
        html: `
<ol class="pd-steps">
  <li><strong>Select One Clean Robot Power Path (802.3af/at PoE vs. Bottom DC Terminal):</strong>
    <ul>
      <li><strong>Option A — Single-Cable IEEE 802.3af/at PoE (Cleanest Multi-Cam Build):</strong> Run one shielded Cat5e/Cat6 stranded patch cable (with snagless boot) from an active IEEE 802.3af/at PoE switch or FRC-rated PoE injector into Raze's right-side RJ45 jack. Budget <strong>13 W per Raze</strong> when sizing your PoE switch (e.g., ≥ 30 W total for two cameras, ≥ 55 W for four cameras).</li>
      <li><strong>Option B — Direct 12 V Robot Power + Ethernet (Zero PoE Switch Needed):</strong> Run <strong>16–18 AWG stranded copper wire</strong> (red/black twisted pair) from a dedicated <strong>5 A or 10 A</strong> mini-breaker channel on the REV PDH or CTRE PDP directly into Raze's bottom <strong>5–24 V DC</strong> push-lock terminal block. Never power Raze from a VRM 5 V / 500 mA output — it cannot supply peak camera + LED current and will brown out immediately.</li>
      <li><strong>Option C — Pit Bench USB-C Only:</strong> Plug a short, thick data-rated USB-C cable (≤ 1 m, 3 A rated) from a laptop or powered USB hub into the top USB-C port. Raze boots and enumerates a driverless USB-NCM link automatically.</li>
    </ul>
  </li>
  <li><strong>Terminate DC Leads Properly With Bootlace Ferrules:</strong> Strip <strong>8–9 mm</strong> of insulation on <strong>16–18 AWG</strong> stranded wire and crimp insulated bootlace ferrules using a square/hex ferrule crimper. Never solder-tin stranded wire ends for spring/push-lock terminals — solder cold-flows under spring tension and loosens during competition impacts. Verify polarity (<code>+</code> red / <code>-</code> black) with a multimeter before inserting and perform a firm 2 lb tug test on both leads.</li>
  <li><strong>Avoid Dual-Supply Ground Loops:</strong> Power each Raze cleanly from <em>either</em> the bottom 5–24 V DC terminal block <em>or</em> IEEE 802.3af/at PoE during matches. Do not splice loose chassis grounds across separate voltage regulators, and avoid back-feeding unisolated passive PoE injectors simultaneously with direct 12 V DC terminals. (Connecting a laptop's top USB-C cable temporarily in the pit while Raze is powered on 12 V DC is safe for diagnostics, provided the laptop is on battery or shares a clean ground.)</li>
  <li><strong>Add Positive Mechanical Strain Relief:</strong> Zip-tie the Ethernet and DC power cables to rigid robot framing within <strong>5 cm</strong> of the Raze chassis (or bolt a cable retainer into the M2.5 strain-relief threads flanking the top USB-C port). Unrestrained cables fatigue RJ45 latches and shear USB-C receptacles during defense.</li>
  <li><strong>Run a Loaded Voltage-Drop Check:</strong> Open <em>Board → Overview / Vitals</em> in Atlas while running <code>apriltag-live</code> at 100 FPS with the LED ring active. Confirm the on-board power monitor reads:
    <ul>
      <li><strong>Robot 12 V DC Battery:</strong> <code>≥ 11.5 V</code> idle, and stays cleanly above <code>7.5 V</code> during peak swerve acceleration (compare PDH battery voltage against Raze bus voltage — a drop exceeding <code>0.4 V</code> at 0.8 A indicates a bad crimp or corroded breaker blade).</li>
      <li><strong>Bench USB-C Power:</strong> <strong><code>≥ 5.00 V</code></strong> continuously under full vision load. If bench USB voltage dips below <code>4.85 V</code>, swap cables or move to a powered hub / 12 V bench supply.</li>
    </ul>
  </li>
</ol>
<div class="pd-callout warn">
  <div class="pd-callout-title">Never Share a 40 A Drive Motor Breaker or VRM 500 mA Rail</div>
  Always give Raze its own <strong>5 A or 10 A</strong> PDH/PDP breaker slot (or an isolated IEEE 802.3af/at PoE switch powered from a dedicated 10 A–20 A breaker). High-inductance drive transients and undersized 5 V rails are the #1 cause of unexplained mid-match camera reboots.
</div>`,
      },
      {
        id: "wiring-fault-tree",
        heading: "Pit Power & Wiring Fault-Isolation Tree",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Diagnostic Check</th><th>Root Cause</th><th>Immediate Pit Fix</th></tr></thead>
    <tbody>
      <tr><td><strong>LED ring stays completely dark on power-up</strong></td><td>Measure bottom DC terminal with multimeter; check PoE switch port LED</td><td>Reversed polarity, tripped 5 A/10 A breaker, unseated ferrule, or board sitting in raw USB Boot ROM</td><td>Confirm 12 V at terminal block, reseat ferruled leads, or run <code>atlas ls</code> if USB-C is attached (raw Boot ROM keeps LEDs dark).</td></tr>
      <tr><td><strong>Board resets during heavy swerve acceleration</strong></td><td>Open Atlas <em>Logs → Vitals</em> and inspect min bus voltage spike; inspect <code>atlas last-boot</code> reset cause</td><td>Battery/rail sag below 5.0 V, loose ferrule crimp, or thin 22+ AWG long wire run</td><td>Move Raze to a dedicated 5 A/10 A PDH channel with 16–18 AWG ferruled wire (or active 802.3af/at PoE injector).</td></tr>
      <tr><td><strong>USB-C powers on but Atlas never sees board</strong></td><td>Run <code>atlas doctor usb</code> and swap cable</td><td>Charge-only USB-C cable (no D+/D− lines), unpowered hub, or missing Linux udev rule</td><td>Switch to a verified data-rated USB-C cable plugged directly into the laptop; apply udev hint if on Linux.</td></tr>
      <tr><td><strong>PoE switch port cycles power on/off every few seconds</strong></td><td>Check switch total wattage budget &amp; cable continuity</td><td>Oversubscribed PoE switch budget (too many cameras/radio on one 15 W injector) or damaged RJ45 pair</td><td>Use an 802.3at (30 W+) PoE switch/injector with ≥ 13 W headroom per Raze and replace the patch cable.</td></tr>
      <tr><td><strong>LED ring breathes red (<code>link_lost</code>) on robot</strong></td><td>Check RJ45 link/activity LEDs on robot switch; ping <code>10.TE.AM.x</code></td><td>Broken RJ45 clip, swapped crossover/bad crimp, or wrong subnet mask</td><td>Replace patch cable, add 5 cm strain relief, and verify static IP matches <code>10.TE.AM.x / 255.255.255.0</code>.</td></tr>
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
    lead: "Critical rear mounting hole identification (inner robot mount holes vs. outer case assembly screws), exact M3 thread engagement limits, cantilever stiffness math, thermal clearance, and AprilTag FOV planning.",
    keywords: [
      "mounting",
      "bolts",
      "inner holes",
      "outer screws",
      "case screws",
      "m3",
      "thread depth",
      "stiffness",
      "cantilever",
      "vibration",
      "fov",
      "field of view",
      "thermal",
      "rigidity",
    ],
    sections: [
      {
        id: "rear-bolt-pattern",
        heading: "CRITICAL: Inner 4× M3 Blind Holes vs. Outer 4× Case Assembly Screws",
        html: `
<div class="pd-callout warn">
  <div class="pd-callout-title">DO NOT REMOVE the 4 Outermost Corner Screws!</div>
  The <strong>4 outermost countersunk corner screws</strong> clamp Raze's two-piece CNC aluminum thermal enclosure, internal thermal interface pads, and optical sensor alignment together. <strong>Never unscrew or replace them to mount Raze!</strong> Removing outer perimeter screws voids thermal contact pressure and shifts lens-to-chassis alignment. Always bolt your robot bracket exclusively into the <strong>4 innermost M3 blind threaded mounting holes</strong> (highlighted in green below).
</div>
<p>Every Raze rear shell features two distinct fastener rings: an <strong>inner 4-hole M3 blind-tapped robot mounting pattern</strong> machined specifically for rigid chassis brackets, and an <strong>outer 4-screw countersunk case assembly perimeter</strong> sealed at the factory. Confirm your CAD hole pattern matches the inner pattern before CNC-routing or waterjetting brackets.</p>`,
        media: [
          {
            file: "raze-mounting.webp",
            alt: "Straight-on rear view of Raze clearly distinguishing the 4 innermost robot mounting holes from the 4 outermost case assembly screws",
            caption: "Straight-on rear face — use ONLY the 4 INNERMOST M3 threaded blind holes (green) for robot mounting. Leave the 4 OUTERMOST case assembly screws (red) untouched.",
            badge: "Rear Mounting Face",
            callouts: [
              { x: 28, y: 28, lx: 50, ly: 28, label: "INNER: Robot Mount Holes (Use These)", tone: "ok" },
              { x: 72, y: 70, lx: 50, ly: 74, label: "4× Inner Threaded Mount Pattern", tone: "ok" },
              { x: 23, y: 19, lx: 22, ly: 8, label: "OUTER: Case Screw — DO NOT REMOVE", tone: "warn" },
              { x: 77, y: 19, lx: 78, ly: 8, label: "Case Screw — DO NOT REMOVE", tone: "warn" },
              { x: 77, y: 79, lx: 78, ly: 92, label: "Case Screw — DO NOT REMOVE", tone: "warn" },
            ],
          },
        ],
      },
      {
        id: "thread-engagement-limits",
        heading: "Exact M3 Thread Engagement Depth & Bolt Length Formula",
        html: `
<p>The 4 inner robot mounting holes are <strong>M3×0.5 blind holes</strong> tapped directly into the anodized 6061 aluminum rear shell. Respecting both the minimum and maximum thread engagement limits prevents stripped threads and internal PCB damage:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Specification</th><th>Why It Matters</th></tr></thead>
    <tbody>
      <tr><td><strong>Fastener Thread</strong></td><td><strong>M3 × 0.5 mm</strong> (4× socket-head or button-head alloy/stainless steel)</td><td>All 4 inner holes must be populated; never mount on 2 diagonal screws.</td></tr>
      <tr><td><strong>Minimum Thread Engagement</strong></td><td><code>≥ 3.0 mm</code> (6 full turns) inside rear shell</td><td>Prevents pull-out or thread stripping in aluminum under 5 g defensive hits.</td></tr>
      <tr><td><strong>Maximum Thread Engagement</strong></td><td><strong><code>≤ 5.0 mm</code> hard limit</strong> inside rear shell</td><td>Bottoming a longer screw into the blind hole jacks the bracket away, strips aluminum threads, or stresses internal board clearances.</td></tr>
      <tr><td><strong>Recommended Bolt Length Formula</strong></td><td><code>L_bolt = t_bracket + t_washer + 4.0 mm</code> (round down to nearest standard M3 length)</td><td>Example: 1/8&quot; (<code>3.18 mm</code>) aluminum plate + <code>0.5 mm</code> washer + <code>4.0 mm</code> = <strong><code>M3 × 8 mm</code></strong> (gives <code>4.3 mm</code> engagement — ideal!). For 1/16&quot; plate + washer, use <strong><code>M3 × 6 mm</code></strong>.</td></tr>
      <tr><td><strong>Threadlocker &amp; Torque</strong></td><td>Blue removable threadlocker (<strong>Loctite 243</strong>), tighten to <code>0.7 – 0.9 N·m</code></td><td>Resists swerve drivetrain vibration without galling aluminum threads.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "bracket-stiffness-math",
        heading: "Bracket Stiffness & Cantilever Vibration Physics",
        html: `
<p>AprilTag 6-DOF localization acts as a rigid optical lever arm. Any angular deflection <code>Δθ</code> of the camera bracket relative to the robot chassis magnifies linearly with target distance <code>d</code> according to <code>Δx = d · tan(Δθ) ≈ d · Δθ_rad</code>:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Bracket Angular Deflection (<code>Δθ</code>)</th><th>Pose Error at <code>3.0 m</code></th><th>Pose Error at <code>5.0 m</code></th><th>Pose Error at <code>6.0 m</code></th><th>Competition Impact</th></tr></thead>
    <tbody>
      <tr><td><strong><code>0.05°</code></strong> (<code>0.00087 rad</code>)</td><td><code>0.26 cm</code></td><td><code>0.44 cm</code></td><td><code>0.52 cm</code></td><td><strong>Ideal</strong> — invisible below camera noise floor; tight auto-align.</td></tr>
      <tr><td><strong><code>0.25°</code></strong> (<code>0.00436 rad</code>)</td><td><code>1.31 cm</code></td><td><strong><code>2.18 cm</code></strong></td><td><code>2.62 cm</code></td><td><strong>Threshold</strong> — already injects 2–3 cm pose shift at 5 m; noticeable on precision reef/scoring pegs.</td></tr>
      <tr><td><strong><code>0.35°</code></strong> (<code>0.00611 rad</code>)</td><td><code>1.83 cm</code></td><td><strong><code>3.05 cm</code></strong></td><td><code>3.67 cm</code></td><td><strong>Degraded</strong> — exceeds typical scoring tolerance; causes Kalman filter innovation spikes.</td></tr>
      <tr><td><strong><code>1.00°</code></strong> (<code>0.01745 rad</code>)</td><td><code>5.24 cm</code></td><td><strong><code>8.73 cm</code></strong></td><td><code>10.47 cm</code></td><td><strong>Fail</strong> — 7.0 cm error at 4.0 m; auto-scoring misses targets after every bumper bump.</td></tr>
    </tbody>
  </table>
</div>
<p>Even worse than static sag is <strong>dynamic cantilever resonance</strong>: when a thin bracket vibrates at 25–60 Hz while crossing the cable protector or spinning, the chassis gyro reads one angular rate while the flexing camera sees another, poisoning pose fusion. Build brackets that keep angular deflection strictly <strong>&lt; 0.1°</strong>:</p>
<div class="pd-grid">
  <div class="pd-card">
    <h4>PASS · Gusseted 1/8&quot; 6061-T6 or Box Tubing <span class="pd-tag">Recommended</span></h4>
    <p>Bolt Raze directly to 1×1&quot; or 2×1&quot; aluminum box tubing, or to a triangulated 1/8&quot; (3.18 mm) 6061-T6 aluminum plate with side gussets/standoffs. Achieves &lt; 0.05° deflection under 5 g impacts and holds extrinsic calibration all season.</p>
  </div>
  <div class="pd-card">
    <h4>FAIL · Thin 3D-Printed Cantilever Arms <span class="pd-tag">Avoid</span></h4>
    <p>PLA creeps permanently above 45 °C (hot venue pits + warm aluminum chassis), and thin PETG/polycarbonate tabs bend 0.5°–2.0° on the first defensive collision. If using 3D-printed spacers, trap them in pure compression between rigid aluminum plates.</p>
  </div>
</div>`,
      },
      {
        id: "mounting-checklist",
        heading: "Thermal Clearance, Lens Focus Lock & Extrinsic Measurement",
        html: `
<ul>
  <li><strong>Keep Louvers Clear (≥ 10 mm):</strong> Maintain at least <strong>10 mm</strong> of open airflow clearance beside the left, right, and bottom louvers. Never wrap Raze in foam tape, enclose it inside a sealed polycarbonate box, or block exhaust vents against a bellypan.</li>
  <li><strong>Lock M12 Focus Before Calibrating:</strong> Open Atlas <em>Cameras</em>, aim at an AprilTag <code>2.5 m</code> away, rotate the M12 lens until edge sharpness peaks, then tighten the M12 knurled lock ring snugly and add a tiny drop of witness nail polish / removable thread paint so vibration never shifts focus (a shifted focus invalidates your intrinsic calibration!).</li>
  <li><strong>Measure FLU Extrinsics Right After Bolting:</strong> Measure from robot center on the carpet (<code>z = 0</code>) to the center of the lens glass in meters (<code>tx, ty, tz</code>) and record your bracket pitch angle (upward tilt = <strong>negative pitch</strong> in WPILib FLU), then verify and sub-degree refine it with <a href="#atlas-mounting-solve" data-nav-page="atlas-mounting-solve">Atlas 1-Click Mount Solve</a>.</li>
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
      <tr><td><code>0° to -10°</code> (slightly up)</td><td>Mid-field, reef &amp; low perimeter AprilTags</td><td><code>0.5 m – 5.5 m</code></td><td>Ideal all-around swerve localization orientation; keeps near tags inside vertical FOV.</td></tr>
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
    lead: "Live animated reference for all 15 Lemnos indicator/1 status animations on Raze's 16-LED ring, plus the 5-layer priority stack, CLI dark-mode control, and brightness ceiling.",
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
<p>Print or bookmark this fault-to-action table for pit crew members checking the robot on the cart before queuing:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Visual Ring Pattern</th><th><code>indicator/1</code> State</th><th>What the Board Is Doing</th><th>Pit Action</th></tr></thead>
    <tbody>
      <tr><td><strong>Completely Dark (after holding BOOT)</strong></td><td>Raw Silicon Boot ROM</td><td>Waiting on USB-C for Atlas to stream the signed RAM flasher</td><td>Run <code>atlas ls</code> or click <strong>Flash</strong> under <em>Bootloaders</em> in Atlas.</td></tr>
      <tr><td><strong>Warm-White Slow Breath</strong></td><td><code>waiting</code> / <code>idle</code></td><td>RAM flasher ready for image, or HeliOS booted &amp; waiting for session</td><td>Normal on startup; confirm board shows online in Atlas.</td></tr>
      <tr><td><strong>Blue Blink / Green Filling Ring</strong></td><td><code>receiving</code> → <code>writing</code></td><td>Streaming &amp; writing signed HeliOS image to internal eMMC</td><td><strong>Do not unplug power or USB-C</strong> until verification completes.</td></tr>
      <tr><td><strong>Yellow Rotating Chase → Solid Green (5 s)</strong></td><td><code>verifying</code> → <code>done</code></td><td>Read-back SHA-256 verification passed; auto-rebooting into HeliOS</td><td>Wait 10–15 s for board to move to <em>Boards &amp; Sensors</em>.</td></tr>
      <tr><td><strong>Red Breathing Pulse</strong></td><td><code>link_lost</code></td><td>HeliOS running normally, but Ethernet / Orion link dropped</td><td>Check RJ45 latch, PoE switch link LED, and <code>10.TE.AM.x</code> static IP.</td></tr>
      <tr><td><strong>Solid Orange</strong></td><td><code>image_refused</code></td><td>Target board family mismatch or invalid cryptographic image signature</td><td>Verify official Raze image via <code>atlas image &lt;file&gt;</code>; re-download if corrupt.</td></tr>
      <tr><td><strong>Red / Violet Cross-Fade</strong></td><td><code>verify_mismatch</code></td><td>Read-back SHA-256 did not match written image</td><td>Bypass USB hub, use a short data USB-C cable, and re-flash with <code>--fresh</code>.</td></tr>
      <tr><td><strong>Red Stuck Bar</strong></td><td><code>write_failed</code></td><td>eMMC write interrupted or voltage brownout mid-flash</td><td>Verify ≥ 5.0 V USB rail (or 12 V DC), inspect Atlas Logs, and re-flash cleanly.</td></tr>
      <tr><td><strong>Fast 250 ms White Blink</strong></td><td><code>locate</code></td><td>Operator clicked <em>Locate</em> in Atlas to identify this physical board</td><td>Click <em>Locate</em> again to dismiss once identified.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "ring-arbitration",
        heading: "5-Layer Priority Stack, Brightness Ceiling & CLI Control",
        html: `
<p><code>lemnosd</code> arbitrates the 16-LED ring using a strict 5-layer priority stack (<code>Layer 0 &lt; Layer 1 &lt; Layer 2 &lt; Layer 3 &lt; Layer 4</code>) so safety and diagnostics always win over cosmetic robot patterns:</p>
<ul>
  <li><strong>Layer 0 — <code>idle</code>:</strong> Low-power warm-white ready indication when no higher layer is active.</li>
  <li><strong>Layer 1 — <code>app / LED Studio / PDLib</code>:</strong> Team-defined status colors (e.g., solid green when locked onto ≥ 2 AprilTags, purple for game-piece acquired, alliance colors).</li>
  <li><strong>Layer 2 — <code>state</code> (Safety Override):</strong> Link loss (<code>link_lost</code>), OTA/flashing progress, and storage/signature faults (<code>write_failed</code>, <code>verify_mismatch</code>, <code>image_refused</code>) automatically supersede robot code animations.</li>
  <li><strong>Layer 3 — <code>lamp</code>:</strong> Camera illumination override for retroreflective targets or close-range low-light game pieces.</li>
  <li><strong>Layer 4 — <code>locate</code>:</strong> Highest priority. Clicking <em>Locate</em> in Atlas overrides every active animation or fault with an unmistakable 250 ms white blink so you can identify which Raze is <code>raze-front</code> vs <code>raze-rear</code> instantly.</li>
  <li><strong>Brightness Ceiling &amp; Power Cap:</strong> Tune the board's peak LED brightness cap under <em>Board → Hardware → LED Ring</em>. On bench USB-C power without 12 V DC, keeping peak lamp brightness ≤ 40% prevents LED white spikes from pulling the 5 V USB rail down.</li>
</ul>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>LED Ring Brightness (All 16 RGBW White)</th><th>Added Power Draw</th><th>Added Current @ 12 V DC</th><th>Added Current @ 5 V USB-C</th><th>Recommended Use</th></tr></thead>
    <tbody>
      <tr><td><strong><code>20%</code></strong> (default status ceiling)</td><td><code>~0.7 W</code></td><td><code>~60 mA</code></td><td><code>~140 mA</code></td><td>Crisp pit/field status codes with negligible thermal or power impact.</td></tr>
      <tr><td><strong><code>40%</code></strong> (bench USB-C safe cap)</td><td><code>~1.4 W</code></td><td><code>~120 mA</code></td><td><code>~280 mA</code></td><td>Maximum recommended continuous white ring on USB-C-only bench power.</td></tr>
      <tr><td><strong><code>75% – 100%</code></strong> (camera lamp mode)</td><td><code>~2.8 – 3.8 W</code></td><td><code>~250 – 320 mA</code></td><td><code>~600 – 760 mA</code></td><td>Use on 12 V DC / PoE robot power for dark-field close-range illumination.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Temporarily hold the LED ring dark during optical calibration or bench tests",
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
    lead: "Complete hardware + software procedure for placing Raze into USB Boot Mode via the left-side physical BOOT button or buttonless atlas usb-boot, verifying USB enumeration, and recovering boards stuck in bootloader.",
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
        heading: "Two Ways to Enter USB Boot Mode",
        html: `
<div class="pd-grid">
  <div class="pd-card"><h4>Method 1 · Buttonless (Board Running) <span class="pd-tag">Fastest</span></h4><p>No enclosure access needed! While Raze is reachable over USB-C or Ethernet, open the board in Atlas and click <em>OS &amp; Slots → Enter USB Boot</em> (or run <code>atlas usb-boot &lt;orion-addr&gt;</code>). Raze sets a one-shot hardware flag and reboots straight into its USB Boot ROM for the next boot only.</p></div>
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
              { x: 51, y: 68, lx: 78, ly: 76, label: "USB-A Host Port" },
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
        heading: "Exact Side BOOT Button Recovery Sequence (Timing & LED Transitions)",
        html: `
<p>Follow this exact power-on order whenever you need hardware USB Boot entry. Skipping Step 1 (leaving PoE or 12 V DC attached) is the #1 reason the Boot ROM fails to latch:</p>
<ol class="pd-steps">
  <li><strong>Remove ALL Power Sources (Full Cold Reset):</strong> Unplug the bottom <strong>5–24 V DC</strong> terminal block, the right-side <strong>Ethernet/PoE</strong> cable, and the top <strong>USB-C</strong> cable. Wait <strong>3 full seconds</strong> so internal bulk capacitors fully discharge and the board powers completely down.</li>
  <li><strong>Depress &amp; Hold the Left-Side BOOT Microswitch:</strong> Insert a <strong>1.5 mm hex key</strong> or SIM ejector pin straight into the recessed circular BOOT hole on the left face (above the USB-A port). Push gently until you feel the crisp tactile microswitch click — keep holding continuously.</li>
  <li><strong>Apply USB-C Power + Data While Holding BOOT:</strong> With the BOOT switch still depressed, plug a verified <strong>data-rated USB-C cable</strong> straight from a host computer USB port (bypass unpowered hubs) into Raze's <strong>top USB-C port</strong>.</li>
  <li><strong>Hold for 2 Full Seconds, Then Release:</strong> Keep steady pressure on the BOOT button for <strong>2.0 full seconds</strong> after plugging in USB-C so the silicon Boot ROM finishes sampling the bootstrap pin and enters USB Boot mode, then release the button.</li>
  <li><strong>Verify LED State &amp; USB Enumeration (Within 2 Seconds):</strong>
    <ul>
      <li><strong>Raw Boot ROM LED state:</strong> The 16-LED ring stays <strong>completely dark</strong> while in raw silicon Boot ROM (this is normal — <code>lemnosd</code> is not running yet).</li>
      <li><strong>Atlas Desktop:</strong> Within 2 seconds of release, a red-dot entry appears under <strong>BOOTLOADERS</strong> in the left sidebar (and in <em>All Devices → Bootloader devices</em> as <code>Boot ROM, waiting</code>) with a red <strong>Flash</strong> button.</li>
      <li><strong>RAM Flasher LED transition:</strong> As soon as you start a flash, Atlas uploads the signed RAM flasher over USB and the LED ring transitions from dark → <strong>warm-white slow breath (<code>waiting</code>)</strong> → <strong>blue blink (<code>receiving</code>)</strong> → <strong>green progress ring (<code>writing</code>)</strong>.</li>
    </ul>
  </li>
</ol>
<div class="pd-callout info">
  <div class="pd-callout-title">Cannot Be Permanently Bricked</div>
  Raze's USB Boot ROM resides in immutable mask-programmed silicon. Even if power is pulled mid-flash or eMMC is completely blank, repeating Steps 1–5 always brings Raze right back into USB Boot mode.
</div>`,
      },
      {
        id: "verifying-and-recovering-bootloader",
        heading: "Verifying Detection via CLI (atlas usb-boot, atlas ls & atlas doctor usb)",
        html: `
<p>Use <code>atlas usb-boot</code> to transition a running board without touching hardware, <code>atlas ls</code> to confirm USB Boot ROM or storage gadget enumeration, and <code>atlas doctor usb</code> to inspect kernel/sysfs USB port states without needing <code>sudo</code>:</p>`,
        code: {
          title: "Verbatim CLI workflows for USB Boot entry, listing & USB diagnostics",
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
      <tr><td><strong>Nothing appears under <em>Bootloaders</em> after holding BOOT</strong></td><td>Power was still connected via PoE/DC, or cable is charge-only</td><td>Unplug PoE and 12 V DC completely, wait 3 s, swap to a known data USB-C cable plugged straight into the laptop, hold BOOT for 2 s while plugging USB-C, and run <code>atlas doctor usb</code>.</td></tr>
      <tr><td><strong><code>atlas ls</code> prints nothing, but LED ring lights up warm-white</strong></td><td>BOOT button was released too early or missed the tactile microswitch</td><td>Unplug USB-C, feel carefully for the tactile click inside the left-side hole with a 1.5 mm hex key, and hold for a full 2 seconds after plugging USB-C.</td></tr>
      <tr><td><strong>Linux reports USB permission denied</strong></td><td>Missing non-root udev rule for USB Boot vendor/product IDs</td><td>Install the Atlas udev rule printed by <code>atlas doctor usb</code>, run <code>udevadm control --reload-rules</code>, and replug USB-C.</td></tr>
      <tr><td><strong><code>atlas doctor usb</code> reports over-current or repeated <code>default → not attached</code></strong></td><td>Weak laptop USB port, unpowered hub, or damaged cable</td><td>Move to a different USB controller port directly on the laptop (or power Raze cleanly from 12 V DC while keeping USB-C data connected after cold reset).</td></tr>
      <tr><td><strong>Board boots straight into Boot ROM on every power cycle</strong></td><td>eMMC is blank or previous flash was interrupted by power loss</td><td>This is normal recovery behavior — click <strong>Flash</strong> in Atlas or run <code>atlas flash --image &lt;file&gt; --fresh</code>.</td></tr>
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
    lead: "End-to-end signed HeliOS flashing walkthrough: two-stage RAM flasher architecture, Atlas UI & CLI verbatim workflows, LED ring progress timeline, preserving or wiping /data calibrations, and fault recovery.",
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
        heading: "End-to-End Flashing Walkthrough & LED Ring Timeline",
        html: `
<p>Atlas flashes Raze through a deterministic two-stage pipeline: first it loads a pinned, verified RAM flasher over USB Boot ROM (touching zero eMMC sectors), then it streams the compressed <code>.img.xz</code> image directly to internal 16 GB eMMC and performs a complete block-by-block SHA-256 read-back before restarting into HeliOS.</p>
<ol class="pd-steps">
  <li><strong>Inspect &amp; Pick Your Signed HeliOS Image:</strong> Download the single official signed <code>helios-raze-*.img.xz</code> release image. In Atlas Desktop, select the board under <strong>BOOTLOADERS</strong> (or click <strong>Flash</strong> on its row in <em>All Devices</em>). Atlas checks the manifest, target board family, and SHA-256 checksum automatically before writing a single byte.</li>
  <li><strong>Back Up <code>/data</code> First (If Rebuilding a Calibrated Board):</strong> If the board already has ChArUco intrinsics, mount extrinsics, or tuned Daedalus pipelines you want to preserve before a <code>--fresh</code> rebuild, run <code>atlas flash --backup-data ./raze-backup --board &lt;serial&gt;</code> first.</li>
  <li><strong>Watch the 16-LED Ring Progress Timeline:</strong>
    <ul>
      <li><strong>Dark (0–2 s):</strong> Silicon Boot ROM receiving Stage-1 RAM flasher over USB.</li>
      <li><strong>Warm-white slow breath (<code>waiting</code>):</strong> RAM flasher booted and ready for the HeliOS image stream.</li>
      <li><strong>Blue blink (<code>receiving</code>):</strong> Streaming compressed HeliOS image chunks over USB.</li>
      <li><strong>Green filling progress ring (<code>writing</code>):</strong> Decompressing and writing blocks directly to internal 16 GB eMMC (each lit LED represents ~6% progress).</li>
      <li><strong>Yellow rotating chase (<code>verifying</code>):</strong> Full read-back SHA-256 verification across every written eMMC sector.</li>
      <li><strong>Solid green (<code>done</code>, 5 s):</strong> Verified clean! Raze automatically reboots into HeliOS and moves from <em>Bootloaders</em> to <em>Boards &amp; Sensors</em>.</li>
    </ul>
  </li>
</ol>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>If LED Ring Shows…</th><th>Meaning</th><th>Recovery Action</th></tr></thead>
    <tbody>
      <tr><td><strong>Solid Orange (<code>image_refused</code>)</strong></td><td>Wrong board family or invalid cryptographic signature</td><td>Download the matching signed Raze release image and verify with <code>atlas image &lt;file&gt;</code> before retrying.</td></tr>
      <tr><td><strong>Red / Violet Cross-Fade (<code>verify_mismatch</code>)</strong></td><td>Read-back SHA-256 mismatch (usually flaky USB hub/cable or bus drop)</td><td>Plug directly into a laptop USB port (bypass hubs), swap to a short data USB-C cable, and re-run with <code>--fresh</code>.</td></tr>
      <tr><td><strong>Red Stuck Bar (<code>write_failed</code>)</strong></td><td>eMMC write interrupted or voltage brownout mid-flash</td><td>Ensure USB port holds ≥ 5.0 V under load (or supply 12 V DC), re-enter Boot ROM, and re-flash cleanly; export Atlas Logs if it repeats.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "flash-modes",
        heading: "Flashing Modes: Slot Update vs --fresh vs --wipe vs --backup-data",
        html: `
<p><code>atlas flash</code> intelligently selects the safest write path based on the board's live state unless overridden by flags. Never pass raw block device paths like <code>/dev/sdX</code> — Atlas explicitly rejects them to protect host disks and requires either the board serial or its <code>/dev/disk/by-id/</code> path.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Flag / Mode</th><th>What It Writes</th><th>Effect on <code>/data</code> (Calibrations &amp; Config)</th></tr></thead>
    <tbody>
      <tr><td><strong>Default (no flags)</strong></td><td>Writes the image's OS slot on running boards, or full disk on blank Boot ROM boards</td><td><strong>Preserves <code>/data</code></strong> and Ed25519 Orion board identity on running boards.</td></tr>
      <tr><td><code>--fresh</code></td><td>Restarts running boards into Boot ROM and writes the entire eMMC partition table cleanly</td><td><strong>Replaces <code>/data</code></strong> and Orion identity (requires <code>repin --reflashed</code> if previously pinned).</td></tr>
      <tr><td><code>--wipe</code></td><td>Opt-in full-disk zeroing of all residual eMMC sectors past the compact image footprint</td><td>Zeroes residual storage (off by default to keep pit flashing fast).</td></tr>
      <tr><td><code>--backup-data &lt;dir&gt;</code></td><td>Read-only copy of <code>/data</code> (or a subpath via <code>--path /data/calibration</code>) off the board</td><td>Non-destructive; run before <code>--fresh</code> to save calibrations, mounts, and pipelines.</td></tr>
      <tr><td><code>--sha256 &lt;hex&gt;</code></td><td>Asserts both input decoded image and post-write eMMC read-back match the exact SHA-256 digest</td><td>Guarantees bit-exact match for team release verification scripts.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Verbatim CLI workflows: inspect image, backup /data, and flash Raze",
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
stage 1/4: uploading signed RAM flasher... ok (1.8 s)
stage 2/4: waiting for storage gadget... ready (disk sdb, serial 0123456789abcdef)
stage 3/4: writing 2147483648 bytes to eMMC... 100%
stage 4/4: verifying eMMC read-back SHA-256... matched
restarting board into HeliOS... done (exit 0)`,
            },
            {
              lang: "bash",
              label: "Backup /data & Factory Rebuild (--fresh --wipe)",
              code: `# 1. Back up /data (calibrations, mounts, pipelines, AI models) before a clean rebuild:
$ atlas flash --backup-data ./raze-backup-2026-03-14 --board 0123456789abcdef
copied 42 files from /data (label lemnos-data) -> ./raze-backup-2026-03-14
manifest written: ./raze-backup-2026-03-14/backup-manifest.json

# 2. Full factory rebuild targeting a specific board serial + zeroing residual sectors:
$ atlas flash --image helios-raze-2026.2.0.img.xz \\
  --device 0123456789abcdef --fresh --wipe --json
{"ok":true,"error":null,"disk":"sdb","port":"1-3","gadget_serial":"0123456789abcdef","bytes":2147483648,"wiped_bytes":13421772800,"sha256":"4f9a7c2e...","read_back_sha256":"4f9a7c2e...","restarted":true}`,
            },
          ],
        },
      },
      {
        id: "flash-exit-codes",
        heading: "CLI Exit Status Codes & Fleet Provisioning Workflow",
        html: `
<p>When provisioning a full competition set (e.g., 2 primary cameras + 1 spare on the pit cart), follow a repeatable four-step rhythm: (1) verify the release digest once with <code>atlas image</code>, (2) flash each board sequentially or by explicit <code>--device &lt;serial&gt;</code>, (3) assign each board's static IP and role hostname (<code>raze-front</code>, <code>raze-rear</code>, <code>raze-spare</code>), and (4) archive every calibrated board's <code>/data</code> backup to your team repository before leaving for competition. If power is ever lost mid-flash, Raze's immutable silicon Boot ROM remains intact — simply re-enter USB Boot via the left-side BOOT button and rerun <code>atlas flash --image &lt;file&gt; --fresh</code>.</p>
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
    lead: "Update every Raze camera over robot Ethernet without unplugging a wire — protected by atomic inactive-slot writes, boot-attempt watchdog confirmation, automatic rollback, and cryptographic signing.",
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
        heading: "How A/B Trial Boots & Watchdog Rollback Protect Your Robot",
        html: `
<p>Every Raze board maintains two complete immutable OS root partitions (<code>slot-a</code> and <code>slot-b</code>) plus a shared persistent <code>/data</code> partition. Installing an OTA update writes strictly into the <strong>inactive</strong> slot while your active slot continues running camera pipelines untouched — and never puts your robot at risk of an unbootable update in the pits.</p>`,
        media: [
          {
            file: "ui-slots-flash.webp",
            alt: "Atlas OS and A/B Slots screen",
            caption: "Atlas OS & Slots workspace — active/standby slot health, OTA installation, trial confirmation, and 1-click slot switching.",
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
        heading: "Atomic A/B State-Transition Walkthrough & Watchdog Architecture",
        html: `
<p>Every OTA update progresses through five deterministic hardware-enforced states. At every point prior to final confirmation, the previous known-good slot remains intact and ready for instant fallback:</p>
<ol class="pd-steps">
  <li><strong><code>Steady State (Slot A = running + default)</code>:</strong> Normal competition operation. Both <code>running</code> and <code>default</code> point to <code>slot-a</code>; the boot-attempt counter is clear and <code>/data</code> is mounted read-write.</li>
  <li><strong><code>Atomic Inactive Write (Installing → Slot B)</code>:</strong> Atlas streams the signed <code>.img.xz</code> over Orion (<code>:9200</code>) into inactive <code>slot-b</code>. <code>lemnosd</code> verifies the image's target board family, cryptographic signature against trusted keys, and SHA-256 block digest. If Ethernet drops or power cuts mid-transfer, <code>slot-a</code> is 100% untouched.</li>
  <li><strong><code>Trial Armed (Boot-Attempt Watchdog Primed)</code>:</strong> Running <code>trial slot-b</code> arms a one-shot boot-attempt flag in bootloader metadata pointing the <em>next</em> boot to <code>slot-b</code> while keeping <code>default = slot-a</code>.</li>
  <li><strong><code>Trial Booting &amp; Hardware Watchdog Gate</code>:</strong> Raze reboots into <code>slot-b</code> with the hardware watchdog timer running. Inside the boot window, the new kernel, <code>lemnosd</code>, hardware drivers, and Orion transport must all initialize cleanly and pass self-checks.
    <ul>
      <li><strong>Path A — Healthy Confirmation (<code>Held</code>):</strong> Once <code>lemnosd</code> reports healthy (and/or the operator confirms), <code>slot-b</code> is promoted to <code>default</code> and the boot-attempt counter clears. Your calibrations, static IP, and pipelines in <code>/data</code> carry over automatically.</li>
      <li><strong>Path B — Crash, Kernel Panic, Hung Service, or Power Loss (<code>Automatic Rollback</code>):</strong> If the trial fails to pass health checks before the hardware watchdog expires — or if power is cut during trial boot — the watchdog resets the board, the bootloader sees the unconfirmed trial counter expired, marks <code>slot-b</code> as <code>failed</code>, and boots straight back into known-good <code>slot-a</code> automatically.</li>
    </ul>
  </li>
  <li><strong><code>Manual Instant Rollback (atlas rollback)</code>:</strong> Even if a trial boots cleanly into Orion, if you notice a regression during pit testing before confirming, running <code>atlas rollback</code> (or clicking <em>Rollback</em> in Atlas) immediately reboots back into the previous <code>default</code> slot.</li>
</ol>`,
      },
      {
        id: "slots-cli-verbatim",
        heading: "Complete CLI OTA, Trial, Confirm, Last-Boot & Rollback Workflows",
        html: `<p>Every A/B slot operation exposed in the Atlas UI runs through the exact same core commands available in the <code>atlas</code> CLI:</p>`,
        code: {
          title: "Verbatim CLI session: list, install, trial, confirm, last-boot & rollback",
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
        heading: "Pit Fault-Isolation: Board Stuck in Rollback Loop or Failed Trial",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th><code>atlas last-boot</code> / Symptom</th><th>Likely Root Cause</th><th>Resolution</th></tr></thead>
    <tbody>
      <tr><td><code>outcome: rolled-back; reset: watchdog</code></td><td>Trial image failed health check or hung during hardware init</td><td>Board is already safely back on <code>default</code> slot. Export diagnostics bundle in Atlas, verify image digest with <code>atlas image</code>, and stay on known-good slot for matches.</td></tr>
      <tr><td><code>reset: brownout</code> during trial boot</td><td>Bench USB-C or weak battery sagged &lt; 5.0 V during boot current peak</td><td>Move to 12 V DC / PoE or a ≥ 5.0 V / 3 A supply before retrying <code>atlas slots ... trial</code>.</td></tr>
      <tr><td><strong>Board refuses install with <code>BUSY</code></strong></td><td>Another OTA install or flash job is already active on this board</td><td>Check Atlas <em>Jobs</em> queue; never launch parallel OTA pushes to the same board.</td></tr>
      <tr><td><strong>Repeated rollback even on a known-good release image</strong></td><td>Corrupt custom pipeline or config file inside <code>/data</code> crashing startup</td><td>Back up calibrations via <code>atlas flash --backup-data</code>, then run a clean <code>atlas flash --image &lt;file&gt; --fresh</code> and restore only <code>/data/calibration</code>.</td></tr>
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
    lead: "Configure deterministic FRC competition static IPs (10.TE.AM.x / 255.255.255.0), mDNS hostnames, complete FMS & robot firewall port tables, USB-NCM never-default pit tethering, and master pit fault-isolation trees.",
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
        heading: "FRC Competition Static Team IP Plan (10.TE.AM.x / 255.255.255.0)",
        html: `
<p>On an official FIRST FMS competition field, every robot runs on its own isolated <code>/24</code> VLAN derived directly from your FRC team number. Always assign every Raze camera a <strong>static IP</strong> with subnet mask <strong><code>255.255.255.0</code></strong> and gateway <strong><code>10.TE.AM.1</code></strong> so cameras never wait 15–30 seconds on DHCP timeouts after a power cycle:</p>
<ul>
  <li><strong>Team IP Formula:</strong> Pad your team number to 4–5 digits and split into the two middle octets: <code>TE = floor(team / 100)</code>, <code>AM = team mod 100</code>.
    <ul>
      <li>Team <strong><code>254</code></strong> → <code>10.2.54.x</code> (gateway <code>10.2.54.1</code>, controller <code>10.2.54.2</code>, Raze #1 <code>10.2.54.11</code>)</li>
      <li>Team <strong><code>1678</code></strong> → <code>10.16.78.x</code> (gateway <code>10.16.78.1</code>, controller <code>10.16.78.2</code>, Raze #1 <code>10.16.78.11</code>)</li>
      <li>Team <strong><code>10234</code></strong> → <code>10.102.34.x</code> (gateway <code>10.102.34.1</code>, controller <code>10.102.34.2</code>, Raze #1 <code>10.102.34.11</code>)</li>
    </ul>
  </li>
  <li><strong>Subnet Mask:</strong> Always <strong><code>255.255.255.0</code></strong> (<code>/24</code>). A mismatched mask (such as <code>255.0.0.0</code>) breaks FMS routing between the robot radio and Driver Station.</li>
  <li><strong>mDNS Hostnames (<code>&lt;name&gt;.local</code>):</strong> Name each board by its physical robot role (e.g., <code>raze-front.local</code>, <code>raze-rear.local</code>, <code>raze-intake.local</code>). mDNS provides zero-config discovery in the pit and over USB-NCM, while configuring your NT4 broker target explicitly to static <code>10.TE.AM.2</code> guarantees instant match connection even if venue multicast traffic is heavy.</li>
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
        heading: "FMS 4 Mbps Radio Bandwidth Budget & Fleet Network Check",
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
</div>`,
        code: {
          title: "Pre-match fleet network & slot verification script (2-camera robot)",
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
<p>When something goes wrong with 4 minutes left before a match, follow these six deterministic isolation trees from top to bottom instead of guessing:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Fault Scenario</th><th>Step 1 — Observe</th><th>Step 2 — Isolate</th><th>Step 3 — Recover</th></tr></thead>
    <tbody>
      <tr>
        <td><strong>1. No Power / Brownout Reset Loop</strong></td>
        <td>Check 16-LED ring &amp; Atlas <em>Vitals</em> voltage curve; run <code>atlas last-boot</code> for <code>reset: brownout</code>.</td>
        <td>Measure voltage right at bottom 5–24 V DC terminal block under load (must hold <code>≥ 11.5 V</code> on battery or <code>≥ 5.00 V</code> on USB-C).</td>
        <td>Reseat ferruled 16–18 AWG leads, move off shared high-current or VRM 500 mA rails onto a dedicated 5 A–10 A PDH breaker or active 802.3af/at PoE port.</td>
      </tr>
      <tr>
        <td><strong>2. No USB Boot Device Enumerating</strong></td>
        <td>Run <code>atlas ls</code> and <code>atlas doctor usb --watch 5</code>.</td>
        <td>Verify ALL other power (PoE + 12 V DC) was unplugged before holding left-side BOOT for 2 full seconds; check for charge-only cable or unpowered hub.</td>
        <td>Cold-unplug all cables for 3 s, plug a verified data USB-C cable directly into the laptop while holding BOOT for 2 s, and fix any Linux udev permissions printed by <code>atlas doctor usb</code>.</td>
      </tr>
      <tr>
        <td><strong>3. No Ethernet / mDNS Link (<code>link_lost</code>)</strong></td>
        <td>Ring breathes red; check RJ45 link/activity LEDs on robot switch; ping <code>10.TE.AM.11</code> vs <code>raze-front.local</code>.</td>
        <td>If IP pings work but <code>.local</code> fails, venue mDNS is blocked/congested. If neither responds, plug top USB-C to inspect network config in Atlas.</td>
        <td>Replace damaged patch cable, verify static IP <code>10.TE.AM.11 / 255.255.255.0</code> and gateway <code>10.TE.AM.1</code>, and point NT4 broker directly to <code>10.TE.AM.2</code>.</td>
      </tr>
      <tr>
        <td><strong>4. Board Stuck in A/B Rollback Loop</strong></td>
        <td>Run <code>atlas slots &lt;addr&gt; list</code> and <code>atlas last-boot &lt;addr&gt;</code>.</td>
        <td>Distinguish bad OTA image (<code>failed</code> on standby slot, <code>outcome: rolled-back</code>) from power sag during boot (<code>reset: brownout</code>) or bad <code>/data</code> config.</td>
        <td>Stay on confirmed <code>default</code> slot for matches; verify image via <code>atlas image</code>; if <code>/data</code> is corrupt, run <code>atlas flash --backup-data</code> followed by <code>--fresh</code>.</td>
      </tr>
      <tr>
        <td><strong>5. Thermal Throttling (&gt; 80 °C)</strong></td>
        <td>Check SoC temperature in Atlas <em>Vitals</em> and pipeline frame time rising above <code>10,000 µs</code>.</td>
        <td>Inspect left, right, and bottom louvers for foam tape, polycarbonate shields, wire bundles, or blocked airflow; verify outer 4 case screws were never loosened.</td>
        <td>Restore ≥ 10 mm open airflow clearance around all louvers, lower dashboard MJPEG stream FPS/resolution, or drop heavy redundant CV nodes so CPU stays &lt; 75%.</td>
      </tr>
      <tr>
        <td><strong>6. Black or Frozen Camera Stream</strong></td>
        <td>Open Atlas <em>Cameras</em>; check exposure value, sensor mode, and frame counter ticking.</td>
        <td>Check lens cap / debris; verify manual exposure isn't accidentally set to <code>50 µs</code> in a dim pit; check Styx service status in <em>Diagnostics</em>.</td>
        <td>Remove lens cap, set manual exposure to <code>1500 µs</code> + gain <code>4 dB</code>, re-select <code>1280×800 @ 100 FPS</code> sensor mode, or redeploy <code>apriltag-live</code>.</td>
      </tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
];
