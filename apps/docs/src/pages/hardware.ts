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
    lead: "Annotated multi-angle port guide covering Gigabit Ethernet/PoE, wide-range 5–24 V DC power, USB-C tether/bootloader port, cooling louvers, and USB host expansion.",
    keywords: ["ports", "wiring", "ethernet", "poe", "usb-c", "dc power", "5-24v", "boot button", "vents"],
    sections: [
      {
        id: "annotated-port-views",
        heading: "Annotated Port & Connector Views",
        html: `<p>Click either view below to open the full-resolution zoom lightbox:</p>`,
        media: [
          {
            file: "raze-ports-side.webp",
            alt: "Close-up of Raze right side showing Gigabit Ethernet PoE port and cooling louvers",
            caption: "Side I/O face — Gigabit Ethernet / PoE jack and machined aluminum cooling louvers.",
            badge: "Side Port Face",
            callouts: [
              { x: 54, y: 63, lx: 22, ly: 20, label: "Gigabit Ethernet + PoE" },
              { x: 75, y: 62, lx: 82, ly: 22, label: "Thermal Louvers" },
              { x: 35, y: 50, lx: 20, ly: 82, label: "16-LED Diffuser + Lens" },
            ],
          },
          {
            file: "raze-ports-top.webp",
            alt: "Close-up of Raze top connector face showing recessed USB-C port and flanking screw holes",
            caption: "Top/edge connector face — recessed USB-C port (direct laptop USB-NCM tether + USB Boot flashing) with flanking strain-relief holes.",
            badge: "USB-C & Top Face",
            callouts: [
              { x: 27, y: 23, lx: 64, ly: 16, label: "USB-C (NCM Tether + USB Boot)" },
              { x: 17, y: 27, lx: 20, ly: 56, label: "Strain-Relief Threads" },
              { x: 27, y: 76, lx: 74, ly: 80, label: "Rear Mounting Holes" },
            ],
          },
        ],
      },
      {
        id: "wiring-best-practices",
        heading: "FRC Competition Wiring Checklist",
        html: `
<ul>
  <li><strong>Option A — Single-Cable PoE (Cleanest):</strong> Connect a Gigabit PoE switch/injector to Raze's RJ45 jack for simultaneous power and 1 Gbps robot networking.</li>
  <li><strong>Option B — Direct 12 V Robot Power + Ethernet:</strong> Wire a dedicated 5 A or 10 A PDH/PDP channel (5–24 V DC) and standard Cat5e/6 patch cable.</li>
  <li><strong>Cable Strain Relief:</strong> Always zip-tie Ethernet and USB cables to the robot frame within 5 cm of the enclosure so defensive collisions never flex connector solder joints.</li>
  <li><strong>Bench USB-C Mode:</strong> Plugging USB-C into a laptop creates a driverless USB-NCM network link automatically — no Ethernet dongle or router needed in the pits.</li>
</ul>`,
      },
    ],
  },
  {
    id: "raze-mounting",
    section: "hardware",
    subgroup: "Raze",
    title: "Mechanical Mounting & Field of View",
    lead: "Rear bolt pattern, rigid aluminum mounting guidance, thermal clearance, and AprilTag working-distance / FOV planning table.",
    keywords: ["mounting", "bolts", "m3", "m4", "fov", "field of view", "thermal", "dimensions", "rigidity"],
    sections: [
      {
        id: "rear-bolt-pattern",
        heading: "Rear Mounting Face & Structural Rigidity",
        html: `<p>Bolt Raze directly to rigid aluminum box tubing or gusset plate using the countersunk rear mounting holes. Avoid thin 3D-printed arms: a mere <strong>1.0°</strong> bracket flex produces <strong>7 cm</strong> of field pose error at 4 meters!</p>`,
        media: [
          {
            file: "raze-mounting.webp",
            alt: "Raze rear mounting face showing countersunk bolt holes, side louvers, and recessed BOOT pinhole",
            caption: "Rear mounting face — countersunk structural bolt holes, recessed BOOT pinhole, thermal louvers, and rear/side I/O access.",
            badge: "Mounting Face",
            callouts: [
              { x: 54, y: 37, lx: 24, ly: 18, label: "Countersunk Mount Holes" },
              { x: 77, y: 47, lx: 84, ly: 20, label: "BOOT Button Pinhole" },
              { x: 65, y: 67, lx: 28, ly: 84, label: "Thermal Airflow Louvers" },
            ],
          },
        ],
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
      <tr><td><code>+15° to +30°</code> (tilted down)</td><td>Floor game-piece intake tracking</td><td><code>0.2 m – 2.5 m</code></td><td>Pair with HSV/morphology pipeline + custom output ports.</td></tr>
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
    lead: "Step-by-step guide to placing Raze into USB Boot Mode via the physical BOOT button or buttonless atlas usb-boot, verifying detection in Atlas & atlas ls, and recovering boards stuck in bootloader.",
    keywords: ["bootloader", "usb-boot", "boot button", "boot rom", "recovery", "atlas ls", "stuck", "flashable"],
    sections: [
      {
        id: "two-ways-bootloader",
        heading: "Two Ways to Enter USB Boot Mode",
        html: `
<div class="pd-grid">
  <div class="pd-card"><h4>Method 1 · Buttonless (Board Running) <span class="pd-tag">Fastest</span></h4><p>No enclosure access needed! While Raze is reachable over USB-C or Ethernet, run <code>atlas usb-boot &lt;orion-addr&gt;</code> or click <em>Enter USB Boot</em> in Atlas. Raze reboots straight into its USB Boot ROM.</p></div>
  <div class="pd-card"><h4>Method 2 · Physical BOOT Button <span class="pd-tag">Always Works</span></h4><p>Works even on blank eMMC or a broken OS! Unplug all power (DC, PoE, USB-C), press and hold the recessed <strong>BOOT</strong> button through the side pinhole, plug USB-C into your laptop, wait 2 seconds, then release.</p></div>
</div>`,
        visual: {
          id: "bootFlashFlow",
          caption: "Figure 5 — Complete USB Boot ROM entry, signed flasher upload, eMMC write/verify, and auto-reboot flow.",
        },
      },
      {
        id: "verifying-and-recovering-bootloader",
        heading: "Verifying Detection & Recovering a Board Stuck in Bootloader",
        html: `
<ol class="pd-steps">
  <li><strong>Confirm in Atlas UI:</strong> Within 2 seconds of entering USB Boot, a red/amber-dot entry appears under <strong>Bootloaders</strong> in Atlas's left sidebar (labeled <em>Boot ROM, waiting</em>) with a one-click <strong>Flash</strong> button.</li>
  <li><strong>Confirm in CLI:</strong> Run <code>atlas ls</code> to verify the USB Boot serial and port path, or run <code>atlas doctor usb</code> if Linux udev permissions or a charge-only USB cable is blocking detection.</li>
  <li><strong>Board Stuck in Bootloader?</strong> If a board powers up directly into Boot ROM every time (for example after an interrupted power loss mid-flash), simply select it under <em>Bootloaders</em> in Atlas and flash a signed HeliOS image with <code>--fresh</code>. Boards cannot be permanently bricked!</li>
</ol>`,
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
    lead: "Flash signed HeliOS images cleanly over USB, preserve or wipe /data calibrations, inspect image manifests, and create full /data backups.",
    keywords: ["flash", "atlas flash", "fresh", "wipe", "backup-data", "sha256", "signed", "emmc"],
    sections: [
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
