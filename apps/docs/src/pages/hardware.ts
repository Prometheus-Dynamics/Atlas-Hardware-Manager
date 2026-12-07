import type { DocPage } from "../types";

export const HARDWARE_PAGES: DocPage[] = [
  {
    id: "hardware-lineup",
    domain: "hardware",
    title: "Hardware Lineup & Comparison",
    lead: "Supported Prometheus Dynamics coprocessors, WPILib controllers, USB stereo sensors, and third-party vision interop — structured to scale as new hardware joins the lineup.",
    keywords: ["hardware", "lineup", "comparison", "raze", "systemcore", "usb stereo", "photonvision", "limelight", "matrix"],
    sections: [
      {
        id: "product-grid",
        heading: "Product Family Overview",
        html: `
<div class="pd-showcase-grid">
  <a class="pd-showcase-card" href="#raze-overview" data-nav-page="raze-overview">
    <img data-media="raze-hero.webp" alt="Raze vision coprocessor" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>Raze</span><span class="pd-tag">Vision Coprocessor</span></div>
      <div class="pd-showcase-sub">CM5 SoM, OV9782 120 FPS global-shutter CSI, BMI088 IMU, 16-LED ring, Gigabit PoE, USB stereo host.</div>
    </div>
  </a>
  <a class="pd-showcase-card" href="#systemcore-overview" data-nav-page="systemcore-overview">
    <img data-media="systemcore-hero.webp" alt="WPILib SystemCore robot controller" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>SystemCore</span><span class="pd-tag">Robot Controller</span></div>
      <div class="pd-showcase-sub">2027 WPILib controller running robot code + optional local HeliOS / Orion SHM zero-copy hub.</div>
    </div>
  </a>
  <a class="pd-showcase-card" href="#usb-stereo-cameras" data-nav-page="usb-stereo-cameras">
    <img data-media="robot-rig-3d.webp" alt="Multi-camera robot rig with SystemCore and Raze" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>Multi-Cam &amp; Stereo Rigs</span><span class="pd-tag">USB + Mixed Fleet</span></div>
      <div class="pd-showcase-sub">Hot-plug UVC &amp; side-by-side stereo cameras plus PhotonVision &amp; Limelight NT4 fusion.</div>
    </div>
  </a>
</div>`,
      },
      {
        id: "comparison-matrix",
        heading: "Platform Capabilities Matrix",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Platform</th><th>Primary Role</th><th>Transport</th><th>A/B OTA</th><th>PDLib Support</th></tr></thead>
    <tbody>
      <tr><td><strong>Raze (HeliOS)</strong></td><td>Dedicated 6-DOF AprilTag, Stereo 3D &amp; CV</td><td>Orion <code>:9200</code> + NT4 + Web <code>:5800</code></td><td>Yes (Watchdog rollback)</td><td>Full (<code>Raze</code>, <code>Pipeline</code>, <code>Imu</code>, <code>LedRing</code>, <code>Sensor</code>)</td></tr>
      <tr><td><strong>SystemCore</strong></td><td>WPILib Robot Controller + Optional Vision Hub</td><td>Local <code>/run/orion/orion.sock</code> SHM + Ethernet</td><td>Package updates via Atlas</td><td>Native <code>linuxarm64</code> VendorDep (<code>PDLib-2027.json</code>)</td></tr>
      <tr><td><strong>USB UVC / Stereo</strong></td><td>Secondary cameras &amp; dense depth sensing</td><td>USB Host → Raze / SystemCore Styx</td><td>N/A (Peripheral)</td><td>Exposed via host board pipelines</td></tr>
      <tr><td><strong>PhotonVision / Limelight</strong></td><td>Third-party vision interop</td><td>NT4 <code>:5810</code> &amp; HTTP MJPEG</td><td>Slot-switchable on Raze</td><td>Fused via <code>eidos:localization.multi_pose_fuse</code></td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "raze-overview",
    domain: "hardware",
    subgroup: "Raze",
    title: "Raze Overview & Specifications",
    lead: "CNC-machined robotics vision coprocessor combining Raspberry Pi CM5 compute, OV9782 global-shutter imaging, BMI088 IMU, INA238 power sensing, and a 16-LED SK6812 ring.",
    keywords: ["raze", "specs", "cm5", "ov9782", "bmi088", "bmm150", "ina238", "sk6812", "power", "5v", "thermal"],
    heroMedia: {
      file: "raze-hero.webp",
      alt: "Raze vision coprocessor 3/4 studio hero render",
      caption: "Raze — anodized CNC thermal chassis, OV9782 global-shutter M12 optics, and 16-LED SK6812 status & illumination ring.",
      badge: "3D CAD Render",
    },
    sections: [
      {
        id: "raze-block-diagram",
        heading: "Internal Hardware Architecture",
        html: `<p>Every sensor on Raze is managed directly by <code>lemnosd</code> and published over Orion so Atlas, Daedalus pipelines, and PDLib share one coherent hardware truth.</p>`,
        visual: {
          id: "razeHardware",
          caption: "Figure 3 — Raze internal compute, imaging, inertial, power, and I/O subsystem architecture.",
        },
      },
      {
        id: "raze-specs-table",
        heading: "Hardware Specifications",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Subsystem</th><th>Component / Spec</th><th>Operational Guidance</th></tr></thead>
    <tbody>
      <tr><td>Compute</td><td>Raspberry Pi CM5 (Quad Cortex-A76, eMMC)</td><td>Immutable A/B HeliOS OS slots + persistent <code>/data</code> calibration storage.</td></tr>
      <tr><td>Primary Camera</td><td>OmniVision OV9782 Global-Shutter CSI</td><td>1280×800 up to 120 FPS; eliminates rolling-shutter skew during high-rate spins.</td></tr>
      <tr><td>6-Axis IMU</td><td>Bosch BMI088 (Gyro + Accel)</td><td>Vibration-tolerant MEMS IMU feeding Mahony orientation &amp; 6-DOF vision heading fusion.</td></tr>
      <tr><td>Magnetometer</td><td>Bosch BMM150 (3-Axis Mag)</td><td>Accessible via <code>lemnos.magnetometer</code> for bench heading checks.</td></tr>
      <tr><td>Power Monitor</td><td>TI INA238 (I²C Bus Monitor)</td><td>Live rail voltage, current, and wattage logged continuously to Atlas Vitals.</td></tr>
      <tr><td>LED Ring</td><td>16× SK6812 RGBW Ring</td><td>15 hardware status codes, camera lamp override, and LED Studio / PDLib animations.</td></tr>
      <tr><td>Networking</td><td>Gigabit Ethernet (PoE) + USB-C NCM</td><td>Single-cable FRC switch PoE or direct pit laptop USB-C tether.</td></tr>
      <tr><td>USB Expansion</td><td>High-Speed USB Host</td><td>Plug-and-play external UVC monocular and side-by-side stereo cameras.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout warn">
  <div class="pd-callout-title">Power Supply Requirement: ≥ 5.0 V Under Load</div>
  Always supply Raze at <strong>5.0–5.25 V</strong> (5 A capability) from an FRC PoE injector or dedicated buck regulator. Brownouts below 4.75 V during peak drive current cause thermal/clock throttling or resets — verify your voltage floor under load in Atlas's <em>Hardware → Power</em> chart.
</div>`,
      },
    ],
  },
  {
    id: "raze-ports-boot",
    domain: "hardware",
    subgroup: "Raze",
    title: "Ports, Wiring & USB Boot Mode",
    lead: "Rear connector layout, PoE & USB-C power wiring, USB stereo host port, and entering USB Boot Mode with or without the hardware BOOT button.",
    keywords: ["ports", "wiring", "poe", "ethernet", "usb-c", "usb-boot", "boot button", "mounting"],
    heroMedia: {
      file: "raze-rear-ports.webp",
      alt: "Raze rear and side ports 3D studio render",
      caption: "Raze rear & side I/O geometry — Gigabit Ethernet/PoE, USB-C (NCM + USB Boot), USB Host for stereo/UVC cameras, and rigid M3/M4 mounting faces.",
      badge: "Rear / Side CAD",
    },
    sections: [
      {
        id: "connector-reference",
        heading: "Connector & Wiring Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Port</th><th>Function</th><th>Competition Best Practice</th></tr></thead>
    <tbody>
      <tr><td><strong>RJ45 Gigabit Ethernet (PoE)</strong></td><td>Robot network data + IEEE PoE power</td><td>Use a locking snagless Cat5e/6 patch cable with zip-tie strain relief 5 cm from the chassis.</td></tr>
      <tr><td><strong>USB-C Port</strong></td><td>Direct USB-NCM tether + USB Boot flashing</td><td>Connect directly to a pit laptop for zero-router discovery, logs, and recovery flashing.</td></tr>
      <tr><td><strong>USB-A Host Port</strong></td><td>Secondary UVC or side-by-side stereo camera</td><td>Supports hot-plug cameras enumerated automatically by Styx without rebooting.</td></tr>
      <tr><td><strong>Recessed BOOT Button</strong></td><td>Hardware Boot-ROM entry</td><td>Hold while applying USB-C power to force clean <code>rpiboot</code> recovery on any blank/faulted board.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "entering-usb-boot",
        heading: "Entering USB Boot Mode (Buttonless vs Hardware Button)",
        html: `
<div class="pd-grid">
  <div class="pd-card"><h4>Buttonless (Board Running) <span class="pd-tag">Recommended</span></h4><p>Connect USB-C and run <code>atlas usb-boot &lt;board-id&gt;</code> or click <em>Enter USB Boot</em> in Atlas. No tools or enclosure disassembly required.</p></div>
  <div class="pd-card"><h4>BOOT Button (Blank / Recovery) <span class="pd-tag">Always Works</span></h4><p>Disconnect power, hold <strong>BOOT</strong>, plug USB-C into your laptop for 2 seconds, then release. Atlas immediately displays the board under <em>Bootloaders</em>.</p></div>
</div>`,
        visual: {
          id: "bootFlashFlow",
          caption: "Figure 4 — Four-stage USB Boot entry, signed flasher upload, eMMC write/verify, and auto-reboot.",
        },
      },
    ],
  },
  {
    id: "raze-leds",
    domain: "hardware",
    subgroup: "Raze",
    title: "LED Ring Status Codes",
    lead: "Live animated reference for all 15 Lemnos indicator/1 states on the 16-LED SK6812 ring, plus the 5-layer priority stack and brightness ceiling.",
    keywords: ["led", "ring", "status", "codes", "indicator", "lemnos", "locate", "link_lost", "writing", "verifying", "image_refused"],
    sections: [
      {
        id: "live-15-states",
        heading: "All 15 Live Indicator States (indicator/1)",
        html: `
<p>Every Raze board communicates boot, flashing, verification, link health, and fault states directly on its 16-LED SK6812 ring. Each live animated ring below matches <code>lemnosd</code>'s exact timing:</p>`,
        widget: "led-rings-showcase",
      },
      {
        id: "priority-ceiling",
        heading: "Priority Rules & Brightness Ceiling",
        html: `
<ul>
  <li><strong>5-Layer Arbitration:</strong> <code>idle &lt; app / LED Studio &lt; state &lt; lamp &lt; locate</code>. Clicking <em>Locate</em> in Atlas (or <code>Ctrl+K → Locate</code>) always wins so you can spot a specific camera immediately.</li>
  <li><strong>Fault Safety:</strong> Hardware faults (<code>link_lost</code>, <code>write_failed</code>, <code>verify_mismatch</code>, <code>image_refused</code>) override robot LED code so pit crew never overlook a faulted coprocessor.</li>
  <li><strong>Brightness Ceiling:</strong> Atlas enforces a safe peak brightness ceiling by default to control thermal load and 5 V rail current; adjust it in <em>Board → Hardware → LED Ring</em>.</li>
</ul>`,
      },
    ],
  },
  {
    id: "raze-flashing-ota",
    domain: "hardware",
    subgroup: "Raze",
    title: "Flashing, A/B OTA Slots & Recovery",
    lead: "Flash signed HeliOS images over USB or Ethernet OTA with automatic trial boots, hardware watchdog rollback, and /data preservation.",
    keywords: ["flashing", "ota", "slots", "a/b", "fresh", "wipe", "backup", "rollback", "watchdog", "trusted keys"],
    sections: [
      {
        id: "ota-slots-screen",
        heading: "A/B Slots & Trial-Boot Rollback",
        html: `
<p>HeliOS keeps two complete root OS partitions (<strong>Slot A</strong> and <strong>Slot B</strong>) alongside persistent <code>/data</code> (calibrations, camera mounts, pipelines, hostname). Installing an OTA update writes only to the <strong>inactive slot</strong> and reboots into a watchdog-guarded trial boot:</p>`,
        media: [
          {
            file: "ui-slots-flash.webp",
            alt: "Atlas OS and A/B Slots workspace",
            caption: "Atlas OS & Slots workspace showing active/standby partitions, signed update installation, and 1-click slot switching.",
            badge: "Atlas UI",
          },
        ],
        visual: {
          id: "otaRollback",
          caption: "Figure 5 — Safe A/B OTA update lifecycle with automatic hardware watchdog rollback on boot fault.",
        },
      },
      {
        id: "flash-cli-flags",
        heading: "First-Time Flash, --fresh, --wipe & /data Backup",
        html: `
<ul>
  <li><strong>Default Slot Update:</strong> Preserves <code>/data</code> completely — your ChArUco calibrations and camera mounts survive every OS upgrade.</li>
  <li><strong><code>--fresh</code>:</strong> Rebuilds the GPT &amp; A/B partition layout cleanly on brand-new eMMC storage.</li>
  <li><strong><code>--wipe</code>:</strong> Resets <code>/data</code> to factory defaults (run <code>atlas data backup</code> first if you want a snapshot).</li>
  <li><strong>Signature Enforcement:</strong> Untrusted or corrupted <code>.flash</code> images are refused before writing (solid orange <code>image_refused</code> ring).</li>
</ul>`,
        code: {
          title: "Atlas CLI flashing, OTA & /data backup commands",
          tabs: [
            {
              lang: "bash",
              label: "Atlas CLI",
              code: `# Buttonless USB Boot entry on a running board
atlas usb-boot raze-front

# Flash signed .flash preserving /data (calibrations & pipelines)
atlas flash raze-front helios-raze-2026.1.0.flash

# Clean factory repartition + reset /data
atlas flash --fresh --wipe raze-front helios-raze-2026.1.0.flash

# Export & restore /data archive
atlas data backup raze-front ./raze-front-data.tar.zst
atlas data restore raze-front ./raze-front-data.tar.zst`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "systemcore-overview",
    domain: "hardware",
    subgroup: "SystemCore",
    title: "SystemCore & HeliOS Runtime",
    lead: "WPILib 2027 SystemCore integration in Atlas: live 3D IMU & vitals cockpit, local zero-copy /run/orion/orion.sock SHM, package deployment, and multi-camera hub operation.",
    keywords: ["systemcore", "wpilib", "2027", "shm", "orion.sock", "can-fd", "packages", "controller", "hub"],
    heroMedia: {
      file: "systemcore-hero.webp",
      alt: "Official WPILib SystemCore 3D studio render",
      caption: "WPILib SystemCore — CNC gunmetal enclosure, OLED status screen, CAN-FD interfaces, and native Orion local SHM transport.",
      badge: "3D CAD Render",
    },
    sections: [
      {
        id: "systemcore-capabilities",
        heading: "SystemCore + Atlas + PDLib Integration",
        html: `
<ul>
  <li><strong>Local Zero-Copy Orion SHM:</strong> When robot code running on SystemCore (<code>linuxarm64</code>) constructs any PDLib handle (<code>Raze</code>, <code>Pipeline</code>, <code>Imu</code>, <code>Sensor</code>), PDLib automatically detects <code>/run/orion/orion.sock</code> and switches to zero-copy shared-memory rings with sub-millisecond latency.</li>
  <li><strong>Atlas Hardware Cockpit:</strong> Inspect real-time SystemCore IMU orientation, rail voltages, CPU/thermal load, and CAN-FD bus health directly from Atlas's <em>Controllers</em> section.</li>
  <li><strong>Non-Destructive Package Deployment:</strong> Never reflash the SystemCore OS image to add Prometheus services — install or upgrade HeliOS/Orion packages cleanly over Orion from Atlas.</li>
  <li><strong>Centralized Multi-Camera Hub:</strong> SystemCore can also run <code>daedalusd</code> locally to aggregate poses from multiple Raze units, PhotonVision cameras, and Limelights via <code>eidos:localization.multi_pose_fuse</code>.</li>
</ul>`,
      },
    ],
  },
  {
    id: "usb-stereo-cameras",
    domain: "hardware",
    subgroup: "External & Third-Party Cameras",
    title: "USB UVC & Side-by-Side Stereo Cameras",
    lead: "Hot-plug USB monocular and synchronized side-by-side stereo cameras for secondary AprilTag coverage, driver views, and live metric 3D stereo depth.",
    keywords: ["usb", "uvc", "stereo", "side-by-side", "sbs", "split_sbs", "stereo-depth-live", "stereo-mapping-3d-live", "yuyv", "mjpg"],
    sections: [
      {
        id: "usb-stereo-workflow",
        heading: "Hot-Plug Setup & Side-by-Side Stereo Splitting",
        html: `
<p>Plug any standard UVC monocular camera (e.g. OV9281 USB) or synchronized side-by-side stereo module (e.g. <code>2560×720</code> or <code>2560×800</code> YUYV/MJPG) into Raze's USB host port. Styx enumerates the camera live with no reboot required.</p>
<ol class="pd-steps">
  <li>Open <strong>Board → Cameras</strong> and confirm the USB device appears alongside the primary CSI sensor. Pick a high-FPS mode (e.g. <code>2560×720 @ 60 FPS MJPG</code> for SBS stereo).</li>
  <li>Open <strong>Board → Pipelines</strong> and select the built-in <code>stereo-depth-live</code> or <code>stereo-mapping-3d-live</code> preset — or wire <code>styx.second</code> → <code>eidos:stereo.split_sbs</code> → <code>eidos:depth.stereo</code> manually.</li>
  <li>Inspect live metric depth clouds immediately in <strong>Localization → Robot Space</strong> (egocentric depth) and <strong>Field Space</strong> (accumulated 3D map).</li>
</ol>`,
        visual: {
          id: "stereoSlam",
          caption: "Figure 6 — Side-by-side stereo splitting through SGBM disparity into Robot Space & Field Space 3D clouds.",
        },
      },
    ],
  },
  {
    id: "photonvision-limelight",
    domain: "hardware",
    subgroup: "External & Third-Party Cameras",
    title: "PhotonVision & Limelight Guide",
    lead: "Run PhotonVision on Raze or SystemCore slots, share OpenCV calibrations & FLU mounts, ingest remote MJPEG streams, and fuse Limelight/PhotonVision NT4 poses.",
    keywords: ["photonvision", "limelight", "megatag", "nt4", "mjpeg", "slots", "interop", "multi_pose_fuse"],
    sections: [
      {
        id: "mixed-fleet-interop",
        heading: "Seamless Mixed-Fleet Operation",
        html: `
<p>Teams transitioning to Raze or mixing hardware across mechanisms can combine native Raze cameras, PhotonVision coprocessors, and Limelight units in one unified localization pipeline:</p>
<ul>
  <li><strong>Running PhotonVision on Raze Slots:</strong> Install HeliOS in Slot A and PhotonVision in Slot B and switch cleanly from <em>OS &amp; Slots</em> while preserving <code>/data</code> calibrations.</li>
  <li><strong>Sharing Calibrations &amp; Mounts:</strong> Export OpenCV intrinsic JSON from Atlas Calibration Studio and reuse the exact WPILib FLU mount coordinates across both stacks.</li>
  <li><strong>Fusing Limelight &amp; PhotonVision Poses:</strong> Drop <code>helios.nt4_limelight_source</code> (reads <code>botpose_wpiblue</code> / MegaTag2) and <code>helios.nt4_photonvision_source</code> (reads NT4 <code>struct:Pose3d</code>) into <code>eidos:localization.multi_pose_fuse</code> alongside your Raze cameras and IMU.</li>
  <li><strong>Centralized MJPEG Ingestion:</strong> Pull raw PhotonVision (<code>:1182/stream.mjpg</code>) or Limelight streams via <code>styx.mjpeg_source</code> to run custom Eidos operators on a central HeliOS/SystemCore host.</li>
</ul>`,
        visual: {
          id: "multiSourceFusion",
          caption: "Figure 7 — Mixed-fleet fusion combining Raze, Limelight, PhotonVision, Orion peers, and IMU.",
        },
      },
    ],
  },
];
