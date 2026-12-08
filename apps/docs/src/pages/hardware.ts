import type { DocPage } from "../types";

export const HARDWARE_PAGES: DocPage[] = [
  {
    id: "raze-overview",
    section: "hardware",
    subgroup: "Raze",
    title: "Raze Overview & Full Specifications",
    lead: "Prometheus Dynamics' flagship FRC vision camera — engineered for 120 FPS global-shutter AprilTag localization, 5–24 V DC robot power + PoE, integrated 6-axis IMU, and rugged CNC thermal housing.",
    keywords: ["raze", "specs", "specifications", "power", "5-24v", "poe", "global shutter", "imu", "emmc", "led ring"],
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
      <tr><td><strong>Optical Sensor</strong></td><td>Global-shutter monochrome optical sensor, 1280×800 up to 120 FPS, M12 interchangeable lens</td><td>Zero rolling-shutter skew or jello distortion during aggressive swerve spins and impacts.</td></tr>
      <tr><td><strong>Inertial Sensing</strong></td><td>Integrated 6-axis IMU (high-rate gyro + accel) &amp; 3-axis magnetometer</td><td>Feeds onboard orientation and 6-DOF vision heading fusion directly inside HeliOS.</td></tr>
      <tr><td><strong>Internal Storage</strong></td><td>16 GB high-endurance internal eMMC (immutable A/B OS slots + persistent <code>/data</code>)</td><td>Immune to SD-card vibration ejection; supports automatic watchdog A/B rollback.</td></tr>
      <tr><td><strong>Power Input</strong></td><td><strong>Wide DC Robot Power Input (5 V – 24 V DC, 12 V nominal FRC battery) + Gigabit PoE</strong></td><td>Wire straight from a PDH / PDP breaker or PoE switch — no fragile external 5 V buck converter required.</td></tr>
      <tr><td><strong>Power Telemetry</strong></td><td>Built-in bus voltage, current, and power monitor</td><td>Logs live input voltage and wattage continuously in Atlas Vitals and diagnostic bundles.</td></tr>
      <tr><td><strong>Status &amp; Lamp Ring</strong></td><td>16-LED addressable RGBW ring with hardware diffuser</td><td>Displays 15 instant diagnostic status codes, camera lamp override, and custom PDLib / LED Studio effects.</td></tr>
      <tr><td><strong>Connectivity</strong></td><td>Gigabit Ethernet (with PoE), USB-C (direct tether + USB Boot), USB Host port</td><td>Single-cable PoE robot link, driverless USB-C pit tether, and hot-plug USB UVC / stereo expansion.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout ok">
  <div class="pd-callout-title">Robot Power vs. Bench USB-C Power</div>
  On the robot, Raze accepts <strong>5 V – 24 V DC</strong> directly (12 V nominal FRC battery power or PoE) with full onboard regulation. When running strictly on a bench over <strong>USB-C alone</strong> with no DC or PoE power attached, use a solid <strong>≥ 5.0 V</strong> USB port or powered hub so voltage stays above the brownout floor under full vision load.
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
    keywords: ["ports", "wiring", "ethernet", "poe", "usb-c", "usb-a", "dc power", "5-24v", "boot button", "side button", "vents"],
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
        id: "wiring-best-practices",
        heading: "FRC Competition Wiring & Power Verification",
        html: `
<ol class="pd-steps">
  <li><strong>Choose Your Power Path (Never Double-Backfeed Loose Grounds):</strong>
    <ul>
      <li><strong>Option A — Single-Cable PoE (Cleanest):</strong> Run one shielded Cat5e/Cat6 patch cable from an IEEE 802.3af/at PoE switch or injector into Raze's right-side RJ45 jack for both 1 Gbps networking and full power.</li>
      <li><strong>Option B — Direct 12 V Robot Power + Ethernet:</strong> Wire the bottom <strong>5–24 V DC</strong> push-lock terminal to a dedicated <strong>5 A or 10 A</strong> PDH / PDP breaker channel (18–20 AWG ferrule-crimped wire) and run standard Ethernet to the robot radio/switch. No external 5 V buck converter needed.</li>
      <li><strong>Option C — Pit Bench USB-C Only:</strong> Plug a high-current data USB-C cable from your laptop into the top USB-C port. Raze boots and brings up a driverless USB-NCM network link automatically.</li>
    </ul>
  </li>
  <li><strong>Add Positive Cable Strain Relief:</strong> Zip-tie the Ethernet and DC power cables to the robot frame within <strong>5 cm</strong> of the chassis (or use the M2.5 strain-relief threads flanking the USB-C port) so defensive impacts never yank connectors.</li>
  <li><strong>Verify Supply Rail in Atlas Vitals:</strong> Open <em>Board → Overview</em> or <em>Hardware</em> in Atlas and confirm bus voltage reads <strong>≥ 11.5 V</strong> on robot battery (or <strong>≥ 5.00 V</strong> on bench USB-C) while running <code>apriltag-live</code> at 100 FPS.</li>
</ol>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>If This Happens…</th><th>Root Cause</th><th>Do This Immediately</th></tr></thead>
    <tbody>
      <tr><td><strong>Board resets during heavy swerve acceleration</strong></td><td>Robot rail sags below 5 V or loose ferrule in power block</td><td>Move Raze to a dedicated PDH channel or PoE injector; check Atlas <em>Logs → Vitals</em> for voltage dip spikes.</td></tr>
      <tr><td><strong>USB-C powers on but Atlas never sees board</strong></td><td>Charge-only USB cable or missing Linux udev rules</td><td>Swap to a known data-rated USB-C cable and run <code>atlas doctor usb</code>.</td></tr>
      <tr><td><strong>LED ring breathes red (<code>link_lost</code>) on robot</strong></td><td>Ethernet link dropped or wrong subnet mask</td><td>Inspect RJ45 latch and switch link LED; verify static IP matches <code>10.TE.AM.x / 255.255.255.0</code>.</td></tr>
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
    lead: "Critical rear mounting hole identification (inner robot mount holes vs. outer case assembly screws), rigid aluminum bracket rules, thermal clearance, and AprilTag FOV planning.",
    keywords: ["mounting", "bolts", "inner holes", "outer screws", "case screws", "m3", "m4", "fov", "field of view", "thermal", "rigidity"],
    sections: [
      {
        id: "rear-bolt-pattern",
        heading: "CRITICAL: Inner Robot Mounting Holes vs. Outer Case Screws",
        html: `
<div class="pd-callout warn">
  <div class="pd-callout-title">DO NOT REMOVE the 4 Outermost Corner Screws!</div>
  The <strong>4 outermost countersunk corner screws</strong> clamp Raze's two-piece CNC aluminum thermal enclosure and optical assembly together. <strong>Never unscrew them to mount Raze!</strong> Always bolt your robot bracket exclusively into the <strong>4 innermost threaded mounting holes</strong> (highlighted in green below).
</div>
<p>Bolt Raze directly to rigid 1/8&quot; aluminum plate or 1×1&quot; / 2×1&quot; aluminum box tubing. Avoid cantilevered thin 3D-printed brackets: a mere <strong>1.0°</strong> bracket flex produces <strong>7.0 cm</strong> of field pose error at 4.0 meters!</p>`,
        media: [
          {
            file: "raze-mounting.webp",
            alt: "Straight-on rear view of Raze clearly distinguishing the 4 innermost robot mounting holes from the 4 outermost case assembly screws",
            caption: "Straight-on rear face — use ONLY the 4 INNERMOST threaded holes (green) for robot mounting. Leave the 4 OUTERMOST case assembly screws (red) untouched.",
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
        id: "mounting-checklist",
        heading: "Mechanical & Thermal Clearance Rules",
        html: `
<ul>
  <li><strong>Thread Engagement &amp; Fasteners:</strong> Use blue threadlocker (Loctite 243) on all 4 inner mounting screws and verify thread engagement does not exceed <strong>5 mm</strong> inside the rear shell.</li>
  <li><strong>Keep Louvers Clear:</strong> Maintain at least <strong>10 mm</strong> of open airflow clearance beside the left, right, and bottom louvers (never wrap Raze in foam tape or solid polycarbonate boxes).</li>
  <li><strong>Measure FLU Extrinsics Right After Bolting:</strong> Measure from robot center on the carpet (<code>z = 0</code>) to the center of the lens glass in meters (<code>tx, ty, tz</code>) and record your bracket pitch angle (upward tilt = <strong>negative pitch</strong> in WPILib FLU), then refine with <a href="#atlas-mounting-solve" data-nav-page="atlas-mounting-solve">Atlas 1-Click Mount Solve</a>.</li>
</ul>`,
      },
      {
        id: "fov-range-table",
        heading: "Optical FOV & AprilTag Range Planning",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Mount Pitch</th><th>Typical Use Case</th><th>Effective 36h11 Tag Range</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td><code>0° to -10°</code> (slightly up)</td><td>Mid-field &amp; reef AprilTags</td><td><code>0.5 m – 5.5 m</code></td><td>Ideal all-around swerve localization orientation.</td></tr>
      <tr><td><code>-15° to -25°</code> (tilted up)</td><td>High speaker / stage tags</td><td><code>0.8 m – 6.0 m</code></td><td>Remember WPILib FLU: upward tilt is <strong>negative pitch</strong>!</td></tr>
      <tr><td><code>+15° to +30°</code> (tilted down)</td><td>Floor game-piece intake tracking</td><td><code>0.2 m – 2.5 m</code></td><td>Pair with HSV/morphology or <code>ml-detect-live</code> YOLO pipeline.</td></tr>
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
    lead: "Live animated reference for all 15 Lemnos indicator/1 status animations on Raze's 16-LED ring, plus the 5-layer priority stack and brightness ceiling.",
    keywords: ["led", "ring", "status", "codes", "indicator", "lemnos", "locate", "link_lost", "writing", "verifying", "image_refused"],
    sections: [
      {
        id: "live-15-rings",
        heading: "All 15 Live Indicator States (indicator/1)",
        html: `<p>Every Raze board communicates boot, flashing, verification, connectivity, and fault states instantaneously on its 16-LED ring without plugging in a laptop:</p>`,
        widget: "led-rings-showcase",
      },
      {
        id: "ring-arbitration",
        heading: "5-Layer Priority Stack & Brightness Ceiling",
        html: `
<ul>
  <li><strong>Strict Arbitration:</strong> <code>idle &lt; app / LED Studio &lt; state &lt; lamp &lt; locate</code>. Clicking <em>Locate</em> in Atlas always overrides active animations or faults with a 250 ms white blink so you can identify a physical board instantly.</li>
  <li><strong>Safety Override:</strong> Link loss (<code>link_lost</code>) and storage/signature faults (<code>write_failed</code>, <code>verify_mismatch</code>, <code>image_refused</code>) supersede Layer 2 robot code automatically.</li>
  <li><strong>Brightness Ceiling:</strong> Tune the board's peak LED brightness cap under <em>Board → Hardware → LED Ring</em> to balance visibility against glare and power draw.</li>
</ul>`,
      },
    ],
  },
  {
    id: "raze-bootloader",
    section: "hardware",
    subgroup: "Raze",
    title: "Entering Bootloader (USB Boot Mode)",
    lead: "Complete hardware + software procedure for placing Raze into USB Boot Mode via the left-side physical BOOT button or buttonless atlas usb-boot, verifying detection, and recovering boards stuck in bootloader.",
    keywords: ["bootloader", "usb-boot", "boot button", "left side button", "boot rom", "recovery", "atlas ls", "stuck", "flashable"],
    sections: [
      {
        id: "two-ways-bootloader",
        heading: "Two Ways to Enter USB Boot Mode",
        html: `
<div class="pd-grid">
  <div class="pd-card"><h4>Method 1 · Buttonless (Board Running) <span class="pd-tag">Fastest</span></h4><p>No enclosure access needed! While Raze is reachable over USB-C or Ethernet, open the board in Atlas and click <em>OS &amp; Slots → Enter USB Boot</em> (or run <code>atlas usb-boot &lt;orion-addr&gt;</code>). Raze reboots straight into its USB Boot ROM.</p></div>
  <div class="pd-card"><h4>Method 2 · Left-Side Physical BOOT Button <span class="pd-tag">Always Works</span></h4><p>Works even on blank eMMC or a broken OS! Unplug all power (5–24 V DC, PoE, and USB-C). Press and hold the recessed circular <strong>BOOT</strong> button on the <strong>left side face</strong> (just above the USB-A port — see image below) using a 1.5 mm hex key or SIM ejector pin, plug a data USB-C cable into the top USB-C port, hold for <strong>2 full seconds</strong>, then release.</p></div>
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
        id: "verifying-and-recovering-bootloader",
        heading: "Verifying Detection & \"If X Happens → Do Y\" Recovery",
        html: `
<ol class="pd-steps">
  <li><strong>Confirm in Atlas Desktop:</strong> Within 2 seconds of releasing BOOT, a red-dot device appears under <strong>BOOTLOADERS</strong> in the left sidebar (and in <em>All Devices → Bootloader devices</em> as <code>Boot ROM, waiting</code>) with a red <strong>Flash</strong> button.</li>
  <li><strong>Confirm in CLI:</strong> Run <code>atlas ls</code> to inspect the Boot ROM serial and USB port path (e.g., <code>USB 1-3 · boot ROM</code>).</li>
  <li><strong>Board Stuck in Bootloader?</strong> If a board powers straight into Boot ROM every boot (e.g., after power was pulled mid-flash), simply click <strong>Flash</strong> in Atlas or run <code>atlas flash --image &lt;file&gt; --fresh</code>. Raze's Boot ROM lives in immutable silicon — boards cannot be permanently bricked.</li>
</ol>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>If This Happens…</th><th>Why</th><th>Do This</th></tr></thead>
    <tbody>
      <tr><td><strong>Nothing appears under <em>Bootloaders</em> after holding BOOT</strong></td><td>Power was still connected via PoE/DC, or cable is charge-only</td><td>Unplug PoE and DC completely, swap to a known data USB-C cable, hold the left-side BOOT button before plugging USB-C, and run <code>atlas doctor usb</code>.</td></tr>
      <tr><td><strong>Linux reports USB permission denied</strong></td><td>Missing non-root udev rule for USB Boot vendor/product IDs</td><td>Run <code>atlas doctor usb</code> and follow its printed udev rule install command, then replug USB-C.</td></tr>
      <tr><td><strong>Board boots normally into HeliOS instead of Boot ROM</strong></td><td>Button was released too early or missed the tactile microswitch</td><td>Listen/feel for the subtle click inside the left-side hole and hold for a full 2 seconds after plugging USB-C.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Verify bootloader detection & buttonless reboot via CLI",
          tabs: [
            {
              lang: "bash",
              label: "Atlas CLI",
              code: `# 1. Reboot a running board straight into USB Boot (no button needed)
atlas usb-boot orion+tcp://raze-front.local:9200

# 2. List every board currently in USB Boot or storage gadget mode
atlas ls

# 3. Diagnose missing USB devices (checks cables, ports & Linux udev rules)
atlas doctor usb`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "raze-flashing",
    section: "hardware",
    subgroup: "Raze",
    title: "First-Time Flashing & Storage Backup",
    lead: "End-to-end signed HeliOS flashing walkthrough: Atlas UI & CLI steps, LED ring progress timeline, preserving or wiping /data calibrations, and fault recovery.",
    keywords: ["flash", "atlas flash", "fresh", "wipe", "backup-data", "sha256", "signed", "emmc", "led timeline"],
    sections: [
      {
        id: "flash-walkthrough",
        heading: "End-to-End Flashing Walkthrough & LED Ring Timeline",
        html: `
<ol class="pd-steps">
  <li><strong>Open Flash Workspace:</strong> In Atlas Desktop, select the board under <strong>BOOTLOADERS</strong> (or click <strong>Flash</strong> on its row in <em>All Devices</em>).</li>
  <li><strong>Pick Your Verified HeliOS Image:</strong> Select the official signed <code>helios-raze-*.img.xz</code> file. Atlas verifies its manifest, target family, and SHA-256 checksum automatically before touching eMMC.</li>
  <li><strong>Watch the 16-LED Ring Progress Timeline:</strong>
    <ul>
      <li><strong>Warm-white slow breath (<code>waiting</code>):</strong> Flasher booted in RAM, awaiting image stream.</li>
      <li><strong>Blue blink (<code>receiving</code>):</strong> Streaming compressed HeliOS image over USB.</li>
      <li><strong>Green filling progress ring (<code>writing</code>):</strong> Writing image blocks directly to internal 16 GB eMMC.</li>
      <li><strong>Yellow rotating chase (<code>verifying</code>):</strong> Read-back SHA-256 block verification across every written sector.</li>
      <li><strong>Solid green (<code>done</code>, 5 s):</strong> Verified clean! Raze automatically reboots into HeliOS and moves from <em>Bootloaders</em> to <em>Boards &amp; Sensors</em>.</li>
    </ul>
  </li>
</ol>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>If LED Ring Shows…</th><th>Meaning</th><th>Recovery Action</th></tr></thead>
    <tbody>
      <tr><td><strong>Solid Orange (<code>image_refused</code>)</strong></td><td>Wrong board family or invalid cryptographic signature</td><td>Download the matching signed Raze release image and re-check with <code>atlas image &lt;file&gt;</code>.</td></tr>
      <tr><td><strong>Red / Violet Cross-Fade (<code>verify_mismatch</code>)</strong></td><td>Read-back SHA-256 mismatch (usually flaky USB hub/cable)</td><td>Plug directly into a laptop USB port (bypass unpowered hubs) and re-run with <code>--fresh</code>.</td></tr>
      <tr><td><strong>Red Stuck Bar (<code>write_failed</code>)</strong></td><td>eMMC write interrupted or voltage brownout mid-flash</td><td>Supply ≥ 5.0 V USB power (or 12 V DC) and re-flash cleanly; inspect Atlas Logs if it repeats.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "flash-modes",
        heading: "Flashing Modes: Slot Update vs --fresh vs --wipe",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Flag / Mode</th><th>What It Writes</th><th>Effect on <code>/data</code> (Calibrations &amp; Config)</th></tr></thead>
    <tbody>
      <tr><td><strong>Default (no flags)</strong></td><td>Writes the image's OS slot on running boards, or full disk on blank Boot ROM boards</td><td><strong>Preserves <code>/data</code></strong> and Orion board identity on running boards.</td></tr>
      <tr><td><code>--fresh</code></td><td>Restarts into Boot ROM and writes the entire eMMC partition table cleanly</td><td><strong>Replaces <code>/data</code></strong> and Orion identity (use for brand-new/factory rebuilds).</td></tr>
      <tr><td><code>--wipe</code></td><td>Opt-in full-disk zeroing past the compact image footprint</td><td>Zeroes all residual eMMC sectors (off by default for fast flashing).</td></tr>
      <tr><td><code>--backup-data &lt;dir&gt;</code></td><td>Copies <code>/data</code> (or a subpath via <code>--path</code>) off the board safely</td><td>Read-only backup before a <code>--fresh</code> rebuild.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Inspect, back up /data, and flash signed HeliOS images",
          tabs: [
            {
              lang: "bash",
              label: "Atlas CLI",
              code: `# Inspect an image manifest, target board, slot & digest without touching hardware
atlas image helios-raze-2026.1.0.img.xz

# Back up /data (calibrations, mounts, pipelines) before a fresh flash
atlas flash --backup-data ./raze-backup --board 0123456789abcdef

# Flash the single board currently in USB Boot with SHA-256 verification
atlas flash --image helios-raze-2026.1.0.img.xz --sha256 <expected-hex>

# Full factory rebuild + zero residual eMMC sectors
atlas flash --image helios-raze-2026.1.0.img.xz --device 0123456789abcdef --fresh --wipe`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "raze-ota-slots",
    section: "hardware",
    subgroup: "Raze",
    title: "Over-the-Air (OTA) Updates & A/B Slots",
    lead: "Update every Raze camera over robot Ethernet without unplugging a wire — protected by trial boots, hardware watchdog auto-rollback, and cryptographic signing.",
    keywords: ["ota", "slots", "a/b", "trial", "rollback", "watchdog", "confirm", "trusted keys"],
    sections: [
      {
        id: "slots-overview",
        heading: "How A/B Trial Boots & Watchdog Rollback Protect Your Robot",
        html: `<p>Every Raze board maintains two complete OS root partitions (Slot A and Slot B) plus a shared persistent <code>/data</code> partition. Installing an OTA update writes strictly to the inactive slot while your active slot keeps running:</p>`,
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
        code: {
          title: "Manage A/B slots over Orion from the CLI",
          tabs: [
            {
              lang: "bash",
              label: "Atlas CLI",
              code: `# List installed OS slots & active/default flags
atlas slots orion+tcp://raze-front.local:9200 list

# Stream a signed image into the inactive slot over Ethernet
atlas slots orion+tcp://raze-front.local:9200 install helios-raze-2026.2.0.img.xz

# Reboot into trial mode, then confirm once verified (or roll back instantly)
atlas slots orion+tcp://raze-front.local:9200 trial slot-b
atlas slots orion+tcp://raze-front.local:9200 confirm slot-b
atlas rollback orion+tcp://raze-front.local:9200`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "raze-networking",
    section: "hardware",
    subgroup: "Raze",
    title: "Networking, Static IPs & mDNS",
    lead: "Configure FRC competition static IPs (10.TE.AM.x), USB-NCM direct tethering, mDNS hostnames, Orion :9200, and On-Board Web UI :5800.",
    keywords: ["networking", "static ip", "dhcp", "mdns", "usb-ncm", "orion", "9200", "5800", "hostname"],
    sections: [
      {
        id: "ports-and-ips",
        heading: "Port Reference & Recommended FRC Static IP Plan",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Device / Service</th><th>Address / Port</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td><strong>WPILib SystemCore / roboRIO</strong></td><td><code>10.TE.AM.2</code> · NT4 <code>:5810</code></td><td>Primary robot controller &amp; NT4 broker.</td></tr>
      <tr><td><strong>Raze Cameras (Ethernet)</strong></td><td><code>10.TE.AM.11 – 10.TE.AM.19</code></td><td>Assign static IPs in <em>Board → Orion &amp; NT4</em> so boards never wait on DHCP after power cycles.</td></tr>
      <tr><td><strong>Orion Control &amp; PDLib</strong></td><td>TCP/UDP <code>:9200</code></td><td>Auto-discovered via mDNS (<code>&lt;hostname&gt;.local</code>) and reachable by IP or board ID.</td></tr>
      <tr><td><strong>On-Board Atlas Web UI</strong></td><td>HTTP <code>:5800</code></td><td>Full browser cockpit served directly by every HeliOS board.</td></tr>
      <tr><td><strong>USB-C Tether (USB-NCM)</strong></td><td>Dedicated USB link-local subnet</td><td>Zero-config direct laptop Ethernet over USB-C; always uses a never-default route profile.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
];
