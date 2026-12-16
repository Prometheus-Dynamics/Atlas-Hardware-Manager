import type { DocPage } from "../types";

export const START_PAGES: DocPage[] = [
  {
    id: "overview",
    section: "start",
    title: "Welcome & Ecosystem Overview",
    lead: "Complete engineering documentation for Prometheus Dynamics hardware (Raze), Atlas, HeliOS, the Eidos vision node library, PDLib SDK, and first-class support for WPILib SystemCore, roboRIO, Prometheus PhotonVision, and Limelight.",
    keywords: [
      "welcome",
      "ecosystem",
      "raze",
      "atlas",
      "helios",
      "pdlib",
      "systemcore",
      "roborio",
      "photonvision",
      "limelight",
      "frc",
      "swerve",
      "offline",
    ],
    sections: [
      {
        id: "ecosystem-showcase",
        heading: "Prometheus Platform & Supported FRC Ecosystem",
        html: `
<p>Prometheus Dynamics builds <strong>Raze</strong>, <strong>HeliOS</strong>, <strong>Atlas</strong>, <strong>Eidos / Daedalus</strong>, and <strong>PDLib</strong> — engineered as one cohesive competition vision and localization stack that integrates cleanly with FIRST's <strong>WPILib SystemCore</strong> (2027), <strong>roboRIO</strong> (2026), USB stereo/UVC cameras, our <strong>Prometheus PhotonVision</strong> fork, and existing <strong>Limelight</strong> units:</p>
<div class="pd-showcase-grid">
  <a class="pd-showcase-card" href="#raze-overview" data-nav-page="raze-overview">
    <img data-media="raze-hero.webp" alt="Prometheus Raze vision camera 3D studio render" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>Prometheus Raze</span><span class="pd-tag">Prometheus Hardware</span></div>
      <div class="pd-showcase-sub">Flagship 120 FPS Color Global Shutter vision camera with 2.5–36 V DC (42 V max) + Passive PoE + USB-C diode-OR power, 100 Mbps Ethernet, 9-axis IMU, 16-LED ring, CNC aluminum active-cooled housing, and A/B HeliOS slots.</div>
    </div>
  </a>
  <a class="pd-showcase-card" href="#atlas-cockpit" data-nav-page="atlas-cockpit">
    <img data-media="ui-devices.webp" alt="Atlas Hardware Manager devices cockpit" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>Atlas Software</span><span class="pd-tag">Desktop + :5800</span></div>
      <div class="pd-showcase-sub">Zero-setup fleet discovery, flashing, unified Cameras &amp; Pipelines studio, Results 3D/Depth &amp; Detections, Calibration, and System ▾ admin tools.</div>
    </div>
  </a>
  <a class="pd-showcase-card" href="#systemcore-setup" data-nav-page="systemcore-setup">
    <img data-media="systemcore-hero.webp" alt="WPILib SystemCore robot controller 3D render" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>WPILib SystemCore</span><span class="pd-tag">Supported Controller</span></div>
      <div class="pd-showcase-sub">FIRST / WPILib's 2027 controller — first-class Atlas management, local Orion SHM zero-copy transport, and PDLib.</div>
    </div>
  </a>
  <a class="pd-showcase-card" href="#visual-walkthroughs" data-nav-page="visual-walkthroughs">
    <img data-media="demo-device-overview.gif" alt="Atlas walkthrough: open a board and orbit its live 3D IMU" loading="lazy" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>Visual Walkthroughs</span><span class="pd-tag">19 Walkthroughs</span></div>
      <div class="pd-showcase-sub">19 focused, single-purpose walkthroughs on the official FRC 2026 REBUILT™ field covering fleet bring-up, cameras, DAG pipelines, AI FUEL detection, 3D field &amp; depth, calibration, LEDs, OTA slots &amp; diagnostics.</div>
    </div>
  </a>
</div>
<div class="pd-callout info">
  <div class="pd-callout-title">Built for Zero-Internet Competition Pits</div>
  Every Prometheus board ships with a single verified OS image (HeliOS) that bundles the on-board Atlas Web UI (<code>:5800</code>) and this entire engineering manual locally. No internet access, no proprietary Windows driver installers, and no SSH configuration are required to discover, flash, calibrate, tune, or recover a camera at an FRC regional or Championship event.
</div>`,
      },
      {
        id: "ecosystem-topology",
        heading: "How Everything Connects on an FRC Robot",
        html: `<p>All Prometheus boards and services communicate over <strong>Orion</strong> (<code>:9200</code> over Ethernet/USB or local zero-copy shared memory on SystemCore) while bridging automatically to <strong>WPILib NetworkTables 4 (:5810)</strong> and <strong>Elastic / Glass</strong>. Robot code reads fused 6-DOF field poses and game-piece detections asynchronously with zero blocking on network sockets:</p>`,
        visual: {
          id: "architecture",
          caption: "Figure 1 — Robot network topology connecting WPILib SystemCore, Raze (HeliOS), Orion/NT4, Atlas, and Elastic.",
        },
      },
      {
        id: "competition-topologies",
        heading: "Standard FRC Competition Topologies",
        html: `
<p>Prometheus scales from a single front-mounted localization camera to a 4-camera 360° multi-pose swerve rig without rewriting robot code or changing your network layout:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Robot Architecture</th><th>Hardware Layout</th><th>Power &amp; Network Path</th><th>Recommended Pipeline &amp; Fusion</th></tr></thead>
    <tbody>
      <tr>
        <td><strong>Single-Camera Swerve</strong></td>
        <td>1× Raze mounted forward (<code>-15°</code> pitch) + roboRIO or SystemCore</td>
        <td>Robot DC power into the bottom <code>2.5–36 V</code> DC terminal (or Passive PoE) + <code>100 Mbps</code> Ethernet to robot radio/switch</td>
        <td><code>apriltag-live</code> @ 100 FPS → PDLib <code>Pose3d</code> into WPILib <code>SwerveDrivePoseEstimator</code> (plus optional concurrent pipelines on the same sensor)</td>
      </tr>
      <tr>
        <td><strong>Dual-Camera 360° Localization</strong></td>
        <td>2× Raze (<code>raze-front</code> + <code>raze-rear</code>) rigidly mounted to chassis</td>
        <td>Passive PoE switch/injector (single Ethernet cable per camera for power + <code>100 Mbps</code> link), with optional <code>2.5–36 V</code> DC-in or locking USB-C failover</td>
        <td>Dual <code>apriltag-live</code> instances publishing independent standard deviations fused by timestamp in PDLib / Daedalus</td>
      </tr>
      <tr>
        <td><strong>Localization + Floor Intake</strong></td>
        <td>2× Raze for AprilTags + 1× external USB camera plugged into Raze's USB-A port (or multi-camera USB-C tether)</td>
        <td><code>2.5–36 V</code> DC input and/or Passive PoE to Raze; USB-A host &amp; locking USB-C support external USB cameras and multi-camera tethering</td>
        <td>On-board Color Global Shutter runs <code>apriltag-live</code> while secondary Styx stream runs HSV/morphology or <code>ml-detect-live</code></td>
      </tr>
      <tr>
        <td><strong>Mixed Legacy + Prometheus Fleet</strong></td>
        <td>Raze + existing Limelight or Prometheus PhotonVision coprocessor on SystemCore / roboRIO</td>
        <td>All units on robot static subnet <code>10.TE.AM.x / 255.255.255.0</code></td>
        <td>Ingest external NT4 sources in Daedalus multi-pose fusion or combine directly in WPILib pose estimator</td>
      </tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "role-navigation",
        heading: "Start by Sub-Team Role",
        html: `
<p>Jump straight to the engineering procedures owned by your FRC sub-team:</p>
<div class="pd-grid">
  <div class="pd-card">
    <h4>Mechanical &amp; CAD Lead <span class="pd-tag">Hardware</span></h4>
    <p>Identify the 4 innermost <code>#10-32</code> robot mounting holes (<code>38.5 × 23.5 mm</code>) vs. the 4 outermost countersunk case assembly screws (<code>48.0 × 33.0 mm</code>), keep active-cooling louvers unobstructed, and plan AprilTag FOV in <a href="#raze-mounting" data-nav-page="raze-mounting">Mechanical Mounting &amp; FOV</a>.</p>
  </div>
  <div class="pd-card">
    <h4>Electrical &amp; Wiring Lead <span class="pd-tag">Power &amp; Net</span></h4>
    <p>Review Raze's 4-side port layout (<code>2×</code> Locking USB-C, <code>1×</code> USB-A, <code>100 Mbps</code> Ethernet + Passive PoE), simultaneous 3-source diode-OR power (<code>2.5–36 V</code> DC-in [<code>42 V</code> max] + Passive PoE + USB-C), and static team IPs in <a href="#raze-ports-wiring" data-nav-page="raze-ports-wiring">Ports, Power &amp; Wiring</a> and <a href="#raze-networking" data-nav-page="raze-networking">Networking &amp; Firewall Ports</a>.</p>
  </div>
  <div class="pd-card">
    <h4>Vision &amp; Calibration Lead <span class="pd-tag">Pipelines</span></h4>
    <p>Follow the <a href="#quickstart" data-nav-page="quickstart">10-Minute FRC Quickstart</a>, lock global-shutter exposure, hit sub-0.35 px ChArUco RMS, and verify WPILib <a href="#coordinates-flu" data-nav-page="coordinates-flu">FLU Coordinate Signs</a>.</p>
  </div>
  <div class="pd-card">
    <h4>Pit Crew &amp; Recovery Lead <span class="pd-tag">Field Support</span></h4>
    <p>Master the 15 <a href="#raze-leds" data-nav-page="raze-leds">LED Ring Status Codes</a>, <a href="#raze-bootloader" data-nav-page="raze-bootloader">USB Boot Recovery</a>, <a href="#raze-flashing" data-nav-page="raze-flashing">Signed Flashing</a>, and <a href="#raze-ota-slots" data-nav-page="raze-ota-slots">A/B Watchdog Rollback</a>.</p>
  </div>
</div>`,
      },
    ],
  } as DocPage,
  {
    id: "quickstart",
    section: "start",
    title: "10-Minute FRC Quickstart",
    lead: "Complete end-to-end Atlas UI Hardware + Software workflow — from mounting Raze on the inner rear holes, connecting 3-source diode-OR power, and flashing in Atlas, through shutter lock, ChArUco calibration, Cameras & Pipelines, Results Camera POV, and live PDLib swerve fusion.",
    keywords: [
      "quickstart",
      "setup",
      "bringup",
      "first time",
      "apriltag",
      "swerve",
      "checklist",
      "end to end",
      "troubleshooting",
      "unboxing",
      "pit checklist",
    ],
    sections: [
      {
        id: "pre-flight-bench-kit",
        heading: "Before You Power On: Pit Bench Kit",
        html: `
<p>Gather these essentials before unboxing Raze so bring-up flows smoothly in Atlas Desktop:</p>
<ul>
  <li><strong>Mounting Fasteners:</strong> 4× <strong><code>#10-32</code></strong> fasteners for Raze's <strong>4 innermost rear mounting holes</strong> (<code>38.5 × 23.5 mm</code> pattern — never remove the 4 outermost <code>48.0 × 33.0 mm</code> countersunk case assembly screws; see <a href="#raze-mounting" data-nav-page="raze-mounting">Mechanical Mounting</a>).</li>
  <li><strong>Power &amp; Network:</strong> Any combination of <strong><code>2.5 V – 36 V</code></strong> DC robot power (<code>42 V</code> absolute max, bottom terminal), <strong>Passive PoE</strong> on <code>100 Mbps</code> Ethernet (right-side RJ45 jack), and/or a verified <strong>data-rated USB-C cable</strong> (locking top USB-C port). Raze supports simultaneous 3-source power input (DC-in + Passive PoE + USB-C) with diode OR-ing for automatic seamless failover and full reverse-polarity, ESD, back-feed, and over-current protection.</li>
  <li><strong>Recovery Tool (Optional):</strong> A small non-conductive pin or slender tool to reach the recessed left-side BOOT button if manual USB Boot recovery is ever needed.</li>
  <li><strong>Calibration Target:</strong> Flat ChArUco target mounted on a rigid backing + calipers to measure printed square width accurately.</li>
</ul>`,
      },
      {
        id: "bringup-checklist",
        heading: "Atlas UI End-to-End Bring-Up Walkthrough",
        html: `
<ol class="pd-steps">
  <li><strong>Mount Using ONLY the 4 Innermost <code>#10-32</code> Holes:</strong> Attach Raze to a rigid robot mount using exclusively the <strong>4 innermost <code>#10-32</code> robot mounting holes</strong> (<code>38.5 × 23.5 mm</code> pattern — never remove the 4 outermost <code>48.0 × 33.0 mm</code> countersunk case assembly screws; see <a href="#raze-mounting" data-nav-page="raze-mounting">Mechanical Mounting</a>). Keep the active PWM blower fan and ventilation louvers unobstructed.</li>
  <li><strong>Connect Power &amp; Data:</strong> Power Raze from <code>2.5–36 V</code> DC input (bottom terminal), <strong>Passive PoE</strong> (right-side <code>100 Mbps</code> RJ45), and/or a data-rated USB-C cable (top locking USB-C port). Raze supports simultaneous 3-source power input (DC-in + Passive PoE + USB-C) with diode OR-ing for automatic seamless failover if any source drops. Watch the 16-LED ring for startup confirmation; see <a href="#raze-leds" data-nav-page="raze-leds">LED Ring Status Codes</a>.</li>
  <li><strong>Discover (or Flash) in Atlas UI:</strong> Open <strong>Atlas Desktop</strong> (or browse to <code>http://&lt;hostname&gt;.local:5800</code>). Your Raze appears automatically under <strong>Boards &amp; Sensors</strong> in the left sidebar and in <strong>All Devices</strong>. If eMMC is blank or the board is in Boot ROM, it appears under <strong>Bootloaders</strong> — click <strong>Flash</strong>, select your signed <code>helios-raze-*.img.xz</code> image, and wait for solid green (<code>done</code>).</li>
  <li><strong>Check Supply Voltage &amp; 3D IMU in Atlas UI:</strong> Click your Raze under <strong>Boards &amp; Sensors</strong> (or click the inline <strong>Locate</strong> button on its sidebar row to blink its LED ring) → open <strong>Overview</strong> (and <strong>System ▾ → Hardware</strong>) to confirm the supply rail holds <strong>≥ 5.0 V</strong> cleanly under load and verify the zero-jitter 9-axis <code>ImuViewer</code> responds smoothly.</li>
  <li><strong>Set Hostname, Team # &amp; Static IP in Atlas UI:</strong> Open <strong>System ▾ → Network &amp; NT4</strong>, enter your FRC team number (e.g. <code>254</code> → NT4 broker <code>10.2.54.2</code>), assign a role hostname such as <code>raze-front</code>, and configure a static IP (<code>10.TE.AM.11</code>, mask <code>255.255.255.0</code>, gateway <code>10.TE.AM.1</code>).</li>
  <li><strong>Lock Global-Shutter Exposure in Atlas UI:</strong> Open the unified <strong>Cameras &amp; Pipelines</strong> tab → in the right-hand <strong>Simple</strong> panel under <strong>Camera Controls</strong>, switch Auto-Exposure <strong>OFF</strong> and lock manual exposure to <code>1200–2000 µs</code> with low analog gain. Wave an AprilTag briskly across the unobstructed video canvas to verify sharp corners with zero motion blur.</li>
  <li><strong>Calibrate Intrinsics &amp; Extrinsic Mount in Atlas UI:</strong> Open the <strong>Calibration</strong> tab, capture 25–35 ChArUco frames covering all corners and tilts, and click <strong>Solve &amp; Push</strong> (target RMS <strong>&lt; 0.35 px</strong>). Enter your WPILib FLU mount offset from robot carpet center to lens center (<code>tx, ty, tz, roll, pitch, yaw</code> — remember upward tilt is <strong>negative pitch</strong>!) and refine it with <a href="#atlas-mounting-solve" data-nav-page="atlas-mounting-solve">1-Click Mount Solve</a>.</li>
  <li><strong>Deploy <code>apriltag-live</code> in Atlas UI:</strong> Stay in <strong>Cameras &amp; Pipelines</strong>, select the <code>apriltag-live</code> preset, click <strong>Start</strong> in the <code>40 px</code> header bar, and switch to <strong>Graph</strong> to inspect the per-node microsecond heatmap and confirm low-latency frame timing. (For localization fusion, start <code>localization-live</code>; for depth, start <code>depth-live</code> and toggle the <strong>Depth</strong> layer in <strong>Results</strong>; for custom AI models, upload via <strong>System ▾ → Files &amp; Models</strong> and pick your model/labels right from <strong>Pipeline Controls</strong>.)</li>
  <li><strong>Verify 3D Agreement, PDLib &amp; Elastic:</strong> Open <strong>Results → 3D Field &amp; Localization</strong> → switch to <strong>Camera POV</strong> with <strong>3D Overlay</strong> enabled to confirm rendered field tags sit dead-on over the live video corners, integrate <a href="#pdlib-install" data-nav-page="pdlib-install">PDLib</a> into robot code, and add <code>/CameraPublisher/raze-front</code> in Elastic (capped to <code>?fps=15&amp;quality=60</code> for FMS radio compliance).</li>
</ol>`,
        media: [
          {
            file: "demo-device-overview.gif",
            alt: "Open Raze from the Atlas fleet sidebar, inspect live vitals sparklines, and orbit the 3D IMU",
            caption: "Walkthrough — Open Raze from the fleet sidebar, inspect live vitals, and orbit the 3D IMU pose.",
            badge: "Walkthrough · Board Overview",
          },
          {
            file: "demo-field-orbit.gif",
            alt: "Orbit the official 3D FRC 2026 REBUILT field with 32 official AprilTags, Hubs, Bumps, Trenches, and yellow FUEL balls",
            caption: "Walkthrough — Orbit the official 3D FRC 2026 REBUILT™ field (16.541 × 8.069 m, 32 AprilTags) and verify robot localization.",
            badge: "Walkthrough · 2026 REBUILT 3D Field",
          },
        ],
      },
      {
        id: "quickstart-cli-verify",
        heading: "CLI Equivalent: Quick Bring-Up Verification",
        html: `<p>Everything above works directly in Atlas UI. If you prefer checking slot health, boot history, or USB Boot mode from a terminal or pit script, use these <code>atlas</code> CLI equivalents:</p>`,
        code: {
          title: "CLI Equivalent — verify a brought-up Raze or check USB Boot mode",
          tabs: [
            {
              lang: "bash",
              label: "Verify Commands & Verbatim Output",
              code: `$ atlas slots orion+tcp://raze-front.local:9200 list
running slot-a, default slot-a, keep 2
slot-a         running default          helios-raze-2026.2.0
slot-b                                  helios-raze-2026.1.0

$ atlas last-boot orion+tcp://raze-front.local:9200
last boot: boot 14 ran slot-a (recorded 2026-03-14T15:42:08Z); outcome: ok; reset: power-on`,
            },
            {
              lang: "bash",
              label: "Check USB Boot Mode (If Blank)",
              code: `$ atlas ls
boards on this computer:
  in USB boot (RAZE boot ROM): serial 0123456789abcdef, port 1-3
next: run \`atlas flash --image <file.img.xz>\` to flash this board`,
            },
          ],
        },
      },
      {
        id: "pre-match-signoff",
        heading: "Pre-Match Pit Sign-Off Checklist",
        html: `
<p>Before rolling onto the field for qualifications or eliminations, confirm every Raze on the robot passes these checks in Atlas UI:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Subsystem Check</th><th>Pass Criteria</th><th>Where to Verify in Atlas UI</th><th>Failure Risk if Ignored</th></tr></thead>
    <tbody>
      <tr><td><strong>Supply Rail Voltage</strong></td><td>Holds <strong><code>≥ 5.0 V</code></strong> cleanly under live vision + LED load</td><td>Board → <em>Overview</em> &amp; <em>System ▾ → Hardware</em></td><td>Brownout reboot mid-match during heavy robot load.</td></tr>
      <tr><td><strong>Airflow &amp; Thermals</strong></td><td>Left, right, and bottom louvers unobstructed; steady temperatures</td><td>Board → <em>System ▾ → Hardware</em></td><td>Thermal throttling increases frame latency.</td></tr>
      <tr><td><strong>Slot Confirmation</strong></td><td>Running slot is marked <code>default</code> (no pending unconfirmed <code>trial</code>)</td><td>Board → <em>System ▾ → Updates &amp; Slots</em></td><td>Unexpected rollback if power is cycled before confirmation.</td></tr>
      <tr><td><strong>Manual Shutter Lock</strong></td><td>Auto-Exposure <strong>OFF</strong>, exposure <code>1.2 – 2.5 ms</code></td><td>Board → <em>Cameras &amp; Pipelines</em> (<em>Camera Controls</em>)</td><td>Arena spotlights trigger exposure oscillation and dropped tags.</td></tr>
      <tr><td><strong>Calibration RMS</strong></td><td>Reprojection RMS <strong>&lt; 0.35 px</strong> and lens focus locked</td><td>Board → <em>Calibration</em></td><td>Systematic range drift at 4+ meters.</td></tr>
      <tr><td><strong>Static Competition IP</strong></td><td><code>10.TE.AM.11–19</code> / <code>255.255.255.0</code>, NT4 = <code>10.TE.AM.2</code></td><td>Board → <em>System ▾ → Network &amp; NT4</em></td><td>DHCP startup stall at match start; missing auto localization.</td></tr>
      <tr><td><strong>Dashboard Stream Budget</strong></td><td>Elastic MJPEG capped at <code>?fps=15&amp;quality=60</code></td><td>Elastic / <code>/CameraPublisher</code></td><td>Exceeding 4 Mbps FMS radio cap drops Driver Station telemetry.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "quickstart-decisions",
        heading: "If X Happens → Do Y (Quickstart Decision Branches)",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Likely Cause</th><th>Fix Right Now</th></tr></thead>
    <tbody>
      <tr><td><strong>Board doesn't appear in Atlas over USB-C</strong></td><td>Charge-only cable, unpowered USB hub, or missing Linux udev permissions</td><td>Plug a verified data USB-C cable directly into the laptop, check <em>All Devices → Bootloaders</em>, or run <code>atlas doctor usb</code>.</td></tr>
      <tr><td><strong>Calibration RMS stays &gt; 0.60 px</strong></td><td>Wrong printed square size, curling paper, or shifted lens focus</td><td>Measure printed square with calipers, mount chart on a flat rigid backing, lock lens focus, and recapture all corners in <em>Calibration</em>.</td></tr>
      <tr><td><strong>3D tag floats above carpet or tilts backward in Camera POV</strong></td><td>Inverted camera pitch sign or wrong <code>tz</code> height</td><td>Flip the sign of <code>pitch</code> (upward tilt = negative in FLU) in <em>Calibration</em> or run <a href="#atlas-mounting-solve" data-nav-page="atlas-mounting-solve">1-Click Mount Solve</a>.</td></tr>
      <tr><td><strong>AprilTag drops whenever robot spins fast</strong></td><td>Auto-exposure crept above 5 ms</td><td>Open <em>Cameras &amp; Pipelines → Camera Controls</em>, switch Auto-Exposure OFF, lock exposure ≤ <code>2.0 ms</code>, and raise analog gain instead.</td></tr>
      <tr><td><strong>Pose lags robot odometry during teleop turns</strong></td><td>Robot code ignoring vision frame timestamp or NT4 clock offset</td><td>Pass PDLib's capture timestamp directly to <code>addVisionMeasurement(pose, timestampSec, stdDevs)</code>; verify SystemCore/roboRIO time sync.</td></tr>
      <tr><td><strong>Elastic stream lags on FMS field</strong></td><td>Unthrottled dashboard MJPEG exceeding 4 Mbps radio budget</td><td>Cap dashboard stream to <code>?fps=15&amp;quality=60</code> (keeps on-board Daedalus running at full frame rate).</td></tr>
      <tr><td><strong>LED ring breathes red (<code>link_lost</code>) on robot</strong></td><td>Loose RJ45 latch, Passive PoE injector unpowered, or wrong subnet mask</td><td>Inspect switch link LED and Ethernet cable; verify static IP is <code>10.TE.AM.x / 255.255.255.0</code> in <em>System ▾ → Network &amp; NT4</em>.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "visual-walkthroughs",
    section: "start",
    title: "Visual Walkthroughs",
    lead: "19 focused, single-purpose walkthroughs — one clear, visually obvious Atlas action per clip on the official FRC 2026 REBUILT™ field (32 AprilTags, Hubs, Bumps, Trenches, and yellow FUEL game pieces).",
    keywords: [
      "walkthrough",
      "gif",
      "video",
      "visual",
      "demo",
      "tutorial",
      "how to",
      "gallery",
      "reference",
      "atlas",
      "rebuilt",
      "2026",
      "pipelines",
      "calibration",
      "localization",
      "depth",
      "models",
      "led",
      "ota",
      "logs",
    ],
    sections: [
      {
        id: "walkthrough-fleet-nav",
        heading: "1. Getting Started & Fleet Navigation",
        html: `<p>Click any walkthrough card to inspect it full-size, or jump straight to the matching engineering guide for complete CLI commands, parameters, and troubleshooting:</p>`,
        media: [
          {
            file: "demo-device-overview.gif",
            alt: "Select bench-a from the fleet sidebar, view live vitals sparklines, and orbit the 3D Raze IMU",
            caption: "01 · Open a Board & Orbit Live 3D IMU",
            badge: "Walkthrough · 01",
            guidePage: "atlas-cockpit",
          },
          {
            file: "demo-quick-jump.gif",
            alt: "Open Ctrl+K Quick Jump command palette, type led, and jump directly to LED Studio",
            caption: "02 · Instant Navigation with Ctrl+K Quick Jump",
            badge: "Walkthrough · 02",
            guidePage: "atlas-cockpit",
          },
        ],
      },
      {
        id: "walkthrough-cameras-ai",
        heading: "2. Cameras, Pipelines & On-Device AI (FRC 2026 REBUILT)",
        html: `<p>Switch active vision pipelines live, tune manual camera exposure with real-time visual feedback, inspect typed DAG graphs and microsecond timing heatmaps, and deploy quantized TFLite models for yellow FUEL &amp; robot detection:</p>`,
        media: [
          {
            file: "demo-switch-pipeline.gif",
            alt: "Switch live from 2026 REBUILT Blue Hub AprilTag tracking to FUEL and Robot detection with 1 click",
            caption: "03 · Switch Active Vision Pipelines Live (AprilTag → FUEL & Robot)",
            badge: "Walkthrough · 03",
            guidePage: "atlas-pipelines",
          },
          {
            file: "demo-camera-exposure.gif",
            alt: "Tune exposure and gain controls live on the 2026 REBUILT Blue Hub camera feed",
            caption: "04 · Tune Live Camera Exposure & Pipeline Controls",
            badge: "Walkthrough · 04",
            guidePage: "atlas-cameras",
          },
          {
            file: "demo-graph-editor.gif",
            alt: "Switch from Simple View to the visual DAG Graph Editor and inspect typed nodes and wires",
            caption: "05 · Open the Visual DAG Graph Editor",
            badge: "Walkthrough · 05",
            guidePage: "atlas-pipelines",
          },
          {
            file: "demo-graph-heatmap.gif",
            alt: "Enable Microsecond Heatmap profiler inside Graph Editor to inspect per-node timing budgets",
            caption: "06 · Profile Per-Node Latency with Microsecond Heatmap",
            badge: "Walkthrough · 06",
            guidePage: "atlas-pipelines",
          },
          {
            file: "demo-ai-deploy-model.gif",
            alt: "Open /data/models AI Model Manager and deploy YOLOv8n INT8 for live yellow FUEL and robot detection",
            caption: "07 · Deploy an On-Device TFLite Model (FUEL & Robot)",
            badge: "Walkthrough · 07",
            guidePage: "nodes-ai-ml",
          },
        ],
      },
      {
        id: "walkthrough-rebuilt-3d",
        heading: "3. Results — Unified 3D Field, FTC 2027 BIOBUZZ & Live Depth",
        html: `<p>Orbit the official 16.541 × 8.069 m FRC 2026 REBUILT™ field or 3.637 × 3.637 m FTC 2027 BIOBUZZ™ field right from the integrated <strong>Field ▾</strong> dropdown, switch localization viewpoints, and inspect live 2D/3D depth &amp; 3D maps in one unified scene:</p>`,
        media: [
          {
            file: "demo-field-orbit.gif",
            alt: "Orbit the official 3D FRC 2026 REBUILT field with 32 tags, Hubs, Bumps, Trenches, Towers, Depots, and yellow FUEL balls",
            caption: "08 · Live 3D Localization on the Official 2026 REBUILT Field",
            badge: "Walkthrough · 08",
            guidePage: "atlas-localization",
          },
          {
            file: "demo-field-viewpoints.gif",
            alt: "Cycle between FRC 2026 REBUILT Field, Robot Space, Hub Tag #20 Space, and Camera POV",
            caption: "09 · Switch Localization Viewpoints (Field → Robot → Tag #20 → POV)",
            badge: "Walkthrough · 09",
            guidePage: "atlas-localization",
          },
          {
            file: "demo-depth-split.gif",
            alt: "Inspect live 2D Turbo depth and 3D depth point cloud inside the unified Results workspace",
            caption: "10 · Live 2D Turbo Depth Map & 3D Depth Cloud in Results",
            badge: "Walkthrough · 10",
            guidePage: "atlas-localization",
          },
          {
            file: "demo-results-split.gif",
            alt: "Switch Field environments in the integrated Field dropdown (FRC 2026 REBUILT, FTC 2027 BIOBUZZ, Open World Infinite)",
            caption: "11 · Switch Environments via Field ▾ (FRC, FTC BIOBUZZ, Open World)",
            badge: "Walkthrough · 11",
            guidePage: "atlas-localization",
          },
          {
            file: "demo-3d-measure.gif",
            alt: "Use the interactive 3D Tape Measure tool (M) on the 2026 REBUILT field for live 3D, 2D, and ΔXYZ distances",
            caption: "12 · Measure 3D Distances on the 2026 REBUILT Field (M)",
            badge: "Walkthrough · 12",
            guidePage: "atlas-localization",
          },
        ],
      },
      {
        id: "walkthrough-calibration-mount",
        heading: "4. Calibration & 3D WPILib FLU Robot Mount",
        html: `<p>Print a 100%-scale ChArUco target board, fill all 9 spatial coverage zones for sub-0.25 px RMS intrinsics, and tune WPILib FLU camera mount extrinsics interactively on the 3D robot rig:</p>`,
        media: [
          {
            file: "demo-charuco-print.gif",
            alt: "Open Board & Resolution in Calibration Studio to preview, export SVG, or print 100%-scale ChArUco target",
            caption: "13 · Configure & Print a 100%-Scale ChArUco Target",
            badge: "Walkthrough · 13",
            guidePage: "atlas-calibration",
          },
          {
            file: "demo-charuco-capture.gif",
            alt: "Tilt 3D ChArUco board with 40/40 emerald saddle corners and fill all 9 spatial coverage zones",
            caption: "14 · Capture Live ChArUco Poses & Fill 9-Zone Coverage",
            badge: "Walkthrough · 14",
            guidePage: "atlas-calibration",
          },
          {
            file: "demo-robot-mount.gif",
            alt: "Adjust WPILib FLU camera pitch on the 3D swerve robot rig, watch the frustum tilt live, and save to Raze",
            caption: "15 · Adjust 3D Camera Mount Extrinsics (WPILib FLU) & Save",
            badge: "Walkthrough · 15",
            guidePage: "atlas-mounting-solve",
          },
        ],
      },
      {
        id: "walkthrough-telemetry-ops",
        heading: "5. Telemetry Grid, LED Studio, A/B OTA Slots & Diagnostics",
        html: `<p>Switch live Telemetry Grid dashboard pages, author 16-LED ring patterns, inspect atomic A/B OS slots and OTA updates, and export 1-click offline Diagnostics Bundles:</p>`,
        media: [
          {
            file: "demo-telemetry-grid.gif",
            alt: "Switch Telemetry Grid cleanly from Drive dashboard to Vision dashboard live charts and gauges",
            caption: "16 · Switch Telemetry Grid Dashboards & Inspect Live Charts",
            badge: "Walkthrough · 16",
            guidePage: "atlas-dashboards",
          },
          {
            file: "demo-led-studio.gif",
            alt: "Preview Rainbow Wave and Alliance Split shaders on the 16-LED ring and Apply live to Raze",
            caption: "17 · Author & Apply 16-LED Ring Shaders",
            badge: "Walkthrough · 17",
            guidePage: "atlas-led-studio",
          },
          {
            file: "demo-ota-slots.gif",
            alt: "Open System menu Updates & Slots to inspect atomic A/B OS slots and open the OTA uploader",
            caption: "18 · Inspect Atomic A/B OS Slots & Open OTA Uploader",
            badge: "Walkthrough · 18",
            guidePage: "raze-ota-slots",
          },
          {
            file: "demo-diagnostics-bundle.gif",
            alt: "Open System menu Logs to inspect live systemd unit logs and export a 1-click Diagnostics Bundle (.zip)",
            caption: "19 · Filter Live Board Logs & Export Diagnostics Bundle (.zip)",
            badge: "Walkthrough · 19",
            guidePage: "atlas-diagnostics",
          },
        ],
      },
    ],
  },
  {
    id: "architecture",
    section: "start",
    title: "Platform Architecture",
    lead: "Clear separation of responsibilities across Lemnos, Styx, Daedalus, Eidos, Orion, HeliOS, Atlas, and PDLib.",
    keywords: [
      "architecture",
      "lemnos",
      "styx",
      "daedalus",
      "eidos",
      "orion",
      "helios",
      "atlas",
      "pdlib",
      "watchdog",
      "latency",
      "identity",
      "fault domains",
    ],
    sections: [
      {
        id: "component-matrix",
        heading: "Core Software Components",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Component</th><th>Role &amp; Architectural Responsibility</th></tr></thead>
    <tbody>
      <tr><td><strong>Lemnos (<code>lemnosd</code>)</strong></td><td>Board hardware kernel: manages the integrated 9-axis IMU (accelerometer, gyroscope, magnetometer), voltage/current monitor, PWM blower fan, 16-LED ring 5-layer priority stack, thermal sensors, and A/B slot watchdog health.</td></tr>
      <tr><td><strong>Styx</strong></td><td>Low-latency camera capture &amp; hardware ISP daemon driving Raze's global-shutter sensor, hot-plug USB UVC/stereo cameras, external HTTP MJPEG ingestion, and synchronized MCAP recording (<code>styx-record</code>).</td></tr>
      <tr><td><strong>Daedalus (<code>daedalusd</code>)</strong></td><td>Zero-allocation steady-state vision graph runtime supporting hot pipeline swaps, typed port validation, per-node microsecond timing heatmaps, and custom <code>&lt;resource&gt;.outputs</code> publishing.</td></tr>
      <tr><td><strong>Eidos</strong></td><td>Comprehensive built-in CV &amp; robotics node library: color/pixel ops, thresholding, blurring/denoising, edges/features, morphology, contours, AprilTag/ArUco, PnP/calibration, stereo depth, dense 3D mapping, optical flow, and multi-pose fusion.</td></tr>
      <tr><td><strong>Orion</strong></td><td>Zero-config typed transport (<code>:9200</code> over Ethernet/USB and local POSIX SHM <code>/run/orion/orion.sock</code> on SystemCore) carrying actions, low-latency telemetry topics, OTA images, and NT4 bridging.</td></tr>
      <tr><td><strong>HeliOS</strong></td><td>Immutable dual-slot (A/B) Linux robotics OS packaging Lemnos, Styx, Daedalus, Eidos, Orion, and the On-Board Atlas Web UI (<code>:5800</code>) with hardware watchdog auto-rollback.</td></tr>
      <tr><td><strong>Atlas</strong></td><td>Cross-platform desktop app, CLI (<code>atlas</code>), and on-board web cockpit for fleet discovery, USB/OTA flashing, calibration, pipeline editing, 3D localization, LED Studio, and 1-click diagnostics export.</td></tr>
      <tr><td><strong>PDLib</strong></td><td>Pure Rust core feeding flat C11, C++20, Java, and Python bindings with zero <code>connect()</code> ceremony, chainable per-signal <code>.refresh()</code>, freshness guards, and pure SI + FLU geometry.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "data-plane",
        heading: "Zero-Blocking Data Plane",
        html: `<p>Every layer is architected so slow cables, unplugged cameras, or rebooting boards never block robot loops or freeze the Atlas interface. Signals update atomically on background threads and carry monotonic sequence numbers and FPGA-synchronized timestamps.</p>`,
        visual: {
          id: "pdlibLifecycle",
          caption: "Figure 2 — Lock-free background Orion reception feeding deterministic 50–250 Hz robot loops.",
        },
      },
      {
        id: "fault-domains-and-leases",
        heading: "Process Fault Domains, Derived Leases & Watchdog Guarantees",
        html: `
<p>Competition robots experience brownouts, Ethernet disconnects, and aggressive live pipeline edits in the pit. HeliOS isolates every subsystem into separate supervised fault domains so a misconfigured vision graph can never brick a board or drop management access:</p>
<div class="pd-grid">
  <div class="pd-card">
    <h4><code>lemnosd</code> Is the Board Kernel <span class="pd-tag">Always On</span></h4>
    <p><code>lemnosd</code> owns the hardware watchdog, A/B slot state, power monitor, IMU, and 16-LED ring. If <code>lemnosd</code> faults, the board is treated as faulted and automatically restarted by the watchdog — nothing runs in a degraded "half-alive" state.</p>
  </div>
  <div class="pd-card">
    <h4>Derived Call Bounds &amp; Leases <span class="pd-tag">Zero Magic Sleeps</span></h4>
    <p>Session timeouts and lease renewals are mathematically derived from base deadlines (never arbitrary hard-coded sleeps). Reconnect loops never give up and cap exponential backoff at 5–10 seconds so a briefly unplugged camera returns cleanly the moment Ethernet links up.</p>
  </div>
  <div class="pd-card">
    <h4>Pipeline Isolation <span class="pd-tag">Hot Swap</span></h4>
    <p><code>daedalusd</code> validates typed graph connections before deploying and isolates user pipelines from <code>styx</code>, <code>orion</code>, and <code>:5800</code>. Pushing an experimental node graph in the pit can never drop SSH-free OTA recovery or LED diagnostics.</p>
  </div>
  <div class="pd-card">
    <h4>Normal Non-Lemnos Orion Nodes <span class="pd-tag">Unified Fleet</span></h4>
    <p>Prometheus boards identify by <code>family:serial</code> (e.g., <code>raze:0123456789abcdef</code>). Standard Orion nodes without Lemnos — such as a Driver Station PC, a third-party coprocessor, or a controller prior to package install — appear cleanly using their Ed25519 Orion key fingerprint.</p>
  </div>
</div>`,
      },
      {
        id: "latency-budget",
        heading: "End-to-End Capture-to-Swerve Latency Budget (100 FPS Target)",
        html: `
<p>To keep closed-loop swerve auto-alignment tight at 4.5 m/s robot speed, every stage from photon integration to WPILib pose fusion is budgeted to complete well inside one 10 ms frame period:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Pipeline Stage</th><th>Typical Duration</th><th>Mechanism &amp; Optimization</th></tr></thead>
    <tbody>
      <tr><td><strong>1. Global-Shutter Exposure</strong></td><td><code>1.2 – 2.0 ms</code></td><td>Simultaneous full-array shutter; capture timestamp latched at mid-exposure for unbiased motion compensation.</td></tr>
      <tr><td><strong>2. Sensor Readout &amp; Hardware ISP DMA</strong></td><td><code>0.4 – 0.8 ms</code></td><td>Zero-copy DMA buffer directly from hardware ISP into Styx shared frame ring (no CPU copies).</td></tr>
      <tr><td><strong>3. Daedalus AprilTag 36h11 + IPPE-Square PnP</strong></td><td><code>1.8 – 4.5 ms</code></td><td>Zero-allocation steady-state Eidos detector (see <a href="#benchmarks" data-nav-page="benchmarks">Vision Benchmarks</a>); multi-tag bundle refinement.</td></tr>
      <tr><td><strong>4. Orion Serialization &amp; Robot Ethernet</strong></td><td><code>0.2 – 0.5 ms</code></td><td>Binary typed frame on <code>:9200</code> over <code>100 Mbps</code> Ethernet (or <code>&lt; 0.05 ms</code> zero-copy POSIX SHM locally on SystemCore).</td></tr>
      <tr><td><strong>5. PDLib Lock-Free Ring + WPILib Fusion</strong></td><td><code>&lt; 0.1 ms</code></td><td>Non-blocking <code>.refresh()</code> hands timestamped <code>Pose3d</code> + covariance to <code>SwerveDrivePoseEstimator</code>.</td></tr>
      <tr><td><strong>Total Capture-to-Control Latency</strong></td><td><strong><code>~4.0 – 8.0 ms</code></strong></td><td>Leaves ample headroom below the <code>10.0 ms</code> (100 Hz) frame deadline and <code>20.0 ms</code> WPILib loop period.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "transport-security-and-namespaces",
        heading: "Device Identity, Key Pinning & Service Namespace Map",
        html: `
<p>Every Prometheus board generates a persistent Ed25519 transport identity inside <code>/data</code> on first boot. Atlas pins each board's cryptographic key fingerprint so an accidental IP swap on a crowded pit network can never flash or mutate the wrong camera:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Interface / Endpoint</th><th>Protocol / Path</th><th>Producer → Consumer</th><th>Authentication &amp; Failure Behavior</th></tr></thead>
    <tbody>
      <tr><td><strong>Orion Control &amp; Telemetry</strong></td><td><code>orion+tcp://&lt;host&gt;:9200</code></td><td><code>lemnosd</code> / <code>daedalusd</code> ↔ Atlas &amp; PDLib</td><td>Ed25519 pinned transport keys; exponential backoff capped at 5–10 s, never gives up.</td></tr>
      <tr><td><strong>SystemCore Local SHM</strong></td><td><code>/run/orion/orion.sock</code></td><td>Local HeliOS services ↔ Robot Code</td><td>Zero-copy POSIX shared memory with sub-50 µs frame delivery on WPILib SystemCore.</td></tr>
      <tr><td><strong>WPILib NT4 Bridge</strong></td><td><code>10.TE.AM.2:5810</code></td><td>Daedalus → SystemCore / roboRIO &amp; Elastic</td><td>Automatic timestamp offset sync; publishes <code>/CameraPublisher/&lt;name&gt;</code> &amp; pose topics.</td></tr>
      <tr><td><strong>On-Board Atlas Web UI</strong></td><td><code>http://&lt;host&gt;:5800</code></td><td>HeliOS Web Server → Any Browser</td><td>Same Svelte 5 bundle as Atlas Desktop; works offline with zero host installation.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout info">
  <div class="pd-callout-title">When a Board's Key Fingerprint Changes</div>
  Normal A/B OTA updates preserve <code>/data</code> and keep the board's Ed25519 identity intact. Only a <code>--fresh</code> full-disk reflash generates a new identity — Atlas flags the mismatch with exit code <code>3</code> and refuses destructive slot operations until you explicitly acknowledge the reflash.
</div>`,
      },
    ],
  },
  {
    id: "coordinates-flu",
    section: "start",
    title: "Coordinate Systems & Conventions (WPILib FLU)",
    lead: "Pure SI units (meters, radians, seconds) and WPILib right-handed FLU axes across CAD, Atlas 3D, HeliOS solvers, and PDLib.",
    keywords: [
      "flu",
      "coordinates",
      "axes",
      "roll",
      "pitch",
      "yaw",
      "right hand rule",
      "si units",
      "quaternion",
      "transform",
      "extrinsics",
      "rdf",
    ],
    sections: [
      {
        id: "flu-rules",
        heading: "Right-Handed FLU Axes & Rotation Signs",
        html: `
<p>Every Prometheus tool and API uses standard WPILib / FRC <strong>FLU (Forward-Left-Up)</strong> coordinates and pure SI units (meters, radians, seconds — Atlas UI displays degrees for convenience while persisting exact radians internally):</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Axis / Angle</th><th>Direction / Sign (Right-Hand Rule)</th><th>Common FRC Example</th></tr></thead>
    <tbody>
      <tr><td><strong>+X (Forward)</strong></td><td>Toward front bumper / intake</td><td>Front camera at <code>tx = +0.28 m</code>; rear camera at <code>tx = -0.26 m</code></td></tr>
      <tr><td><strong>+Y (Left)</strong></td><td>Toward robot's left side facing forward</td><td>Left swerve module corner at <code>ty = +0.30 m</code>; right side is negative (<code>ty = -0.30 m</code>)</td></tr>
      <tr><td><strong>+Z (Up)</strong></td><td>Vertically upward from carpet (<code>z = 0</code>)</td><td>Camera mounted 36 cm off carpet: <code>tz = +0.36 m</code></td></tr>
      <tr><td><strong>+Roll (about +X)</strong></td><td>Thumb points forward (+X); fingers curl right side <strong>down</strong></td><td>Upside-down inverted mount: <code>roll = 180°</code> (<code>π rad</code>)</td></tr>
      <tr><td><strong>+Pitch (about +Y)</strong></td><td>Thumb points left (+Y); fingers curl camera nose <strong>downward</strong></td><td>Upward-tilted 20° AprilTag camera has <strong><code>pitch = -20°</code></strong></td></tr>
      <tr><td><strong>+Yaw (about +Z)</strong></td><td>Thumb points up (+Z); fingers curl counter-clockwise (<strong>left</strong>)</td><td>Rear-facing camera: <code>yaw = 180°</code>; left-facing: <code>yaw = +90°</code>; right-facing: <code>yaw = -90°</code></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout warn">
  <div class="pd-callout-title">The #1 FRC Sign Mistake: Upward Camera Pitch Is NEGATIVE</div>
  Because <code>+Y</code> points to the robot's left, applying the right-hand rule around <code>+Y</code> curls <code>+X</code> (forward) <strong>downward</strong> toward <code>-Z</code>. Therefore, tilting a camera lens <em>upward</em> to see high AprilTags is always a <strong>negative pitch</strong> (e.g., <code>-18°</code>), and tilting a floor intake camera <em>downward</em> is a <strong>positive pitch</strong> (e.g., <code>+25°</code>).
</div>`,
        visual: {
          id: "fluCoordinates",
          caption: "Figure 3 — Robot FLU axes, camera mount extrinsic vector, and Tag → Robot → Field transform chain.",
        },
      },
      {
        id: "transform-chain-and-rdf",
        heading: "Transform Chain & Optical (RDF) → Robot (FLU) Mapping",
        html: `
<p>Prometheus computes global field pose by chaining three rigid SE(3) transforms using intrinsic <strong>Z–Y–X (Yaw → Pitch → Roll)</strong> Euler order (equivalently unit quaternions <code>[w, x, y, z]</code>):</p>
<ul>
  <li><strong><code>T_robot_cam</code> (Extrinsic Mount):</strong> Rigid transform from robot origin (center of chassis projected onto carpet, <code>z = 0</code>) to the camera optical center, configured in Atlas <em>Calibration / Mount</em>.</li>
  <li><strong><code>T_cam_tag</code> (PnP Observation):</strong> 6-DOF pose of the detected AprilTag in the camera's FLU frame, solved per frame by Eidos IPPE-Square / multi-tag PnP.</li>
  <li><strong><code>T_field_tag</code> (WPILib Field Layout):</strong> Official FIRST game JSON AprilTag coordinates in the blue-alliance origin field frame.</li>
  <li><strong>Field Robot Pose:</strong> <code>T_field_robot = T_field_tag · (T_cam_tag)⁻¹ · (T_robot_cam)⁻¹</code>.</li>
</ul>
<p>When writing custom computer-vision nodes or comparing raw OpenCV PnP vectors (which use optical <strong>RDF: Right-Down-Forward</strong> axes) against Prometheus FLU axes, apply this exact axis permutation:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>WPILib / Prometheus FLU Axis</th><th>Equivalent Optical (OpenCV RDF) Axis</th><th>Physical Meaning</th></tr></thead>
    <tbody>
      <tr><td><code>X_flu</code> (Forward)</td><td><code>+Z_rdf</code> (Optical depth out of lens)</td><td>Distance straight ahead from sensor glass</td></tr>
      <tr><td><code>Y_flu</code> (Left)</td><td><code>-X_rdf</code> (Negative image column)</td><td>Objects on the left half of the image have <code>+Y_flu</code></td></tr>
      <tr><td><code>Z_flu</code> (Up)</td><td><code>-Y_rdf</code> (Negative image row)</td><td>Objects near the top of the image have <code>+Z_flu</code></td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "worked-mount-examples",
        heading: "Worked FRC Camera Mount Examples & Sign-Error Diagnostics",
        html: `
<p>Use these four verified CAD configurations as sanity checks when entering your robot's measured extrinsics:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Mount Configuration</th><th><code>tx, ty, tz</code> (m)</th><th><code>roll, pitch, yaw</code></th><th>Verification Cue in Camera POV</th></tr></thead>
    <tbody>
      <tr><td><strong>Front-Center High-Tag Raze</strong> (angled 20° up)</td><td><code>+0.29, 0.00, +0.42</code></td><td><code>0°, -20°, 0°</code></td><td>Field horizon sits slightly below image center; floor carpet stays level when driving forward.</td></tr>
      <tr><td><strong>Rear-Right Corner Raze</strong> (facing back-right 150°, 15° up)</td><td><code>-0.28, -0.25, +0.34</code></td><td><code>0°, -15°, -150°</code></td><td>Driving forward makes rendered tags move away along <code>+X_field</code>.</td></tr>
      <tr><td><strong>Inverted Under-Belly Mount</strong> (upside-down, 12° up)</td><td><code>+0.22, +0.10, +0.26</code></td><td><code>180°, -12°, 0°</code></td><td>Note: apply <code>roll = 180°</code> in extrinsics (or enable 180° sensor flip in Styx and set <code>roll = 0°</code> — never both!).</td></tr>
      <tr><td><strong>Front Floor Intake Camera</strong> (angled 28° down)</td><td><code>+0.31, 0.00, +0.58</code></td><td><code>0°, +28°, 0°</code></td><td>Bumper lip appears at bottom of frame; carpet plane aligns cleanly at <code>z = 0</code>.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom in Atlas 3D Localization / Camera POV</th><th>Exact Extrinsic Bug</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td><strong>Robot pose jumps up/down in Z as you drive toward a tag</strong></td><td>Pitch sign is inverted (<code>+20°</code> entered instead of <code>-20°</code>)</td><td>Negate <code>pitch</code> and verify robot stays glued to <code>z = 0</code> carpet.</td></tr>
      <tr><td><strong>Robot translates in a circle during pure in-place swerve spin</strong></td><td><code>tx</code> or <code>ty</code> sign swapped (e.g., camera is on right side <code>-0.28</code> but entered as <code>+0.28</code>)</td><td>Check right-hand rule (left = <code>+Y</code>, right = <code>-Y</code>) or run 1-Click Mount Solve.</td></tr>
      <tr><td><strong>Rendered 3D tags are upside-down or mirrored left-to-right</strong></td><td>Double-inverted <code>roll = 180°</code> + ISP image flip, or wrong <code>yaw</code> sign</td><td>Keep ISP flip at 0° and put physical rotation cleanly in <code>T_robot_cam</code>.</td></tr>
    </tbody>
  </table>
</div>`,
        media: [
          {
            file: "demo-robot-mount.gif",
            alt: "Animated walkthrough of 3D Robot Rig WPILib FLU mount extrinsics",
            caption: "Walkthrough — Adjust WPILib FLU X/Y/Z and Roll/Pitch/Yaw in Calibration → Mount and watch the 3D camera frustum update in real time.",
            badge: "Walkthrough · FLU Mount",
          },
        ],
      },
      {
        id: "flu-wpilib-parity",
        heading: "Exact Parity Between Atlas Extrinsics & WPILib Robot Code",
        html: `
<p>Because Prometheus and WPILib share identical right-handed FLU axes and intrinsic Z–Y–X rotation conventions, numbers measured in CAD and refined in Atlas 1-Click Mount Solve map 1:1 into WPILib <code>Transform3d</code> without sign conversions:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Error Source</th><th>Magnitude</th><th>Induced Field Pose Error (at 4.5 m/s &amp; 4.0 m tag range)</th></tr></thead>
    <tbody>
      <tr><td><strong>Translation Tape-Measure Offset</strong></td><td><code>±5 mm</code> in <code>tx, ty</code></td><td>Constant <code>0.5 cm</code> shift (does not grow with distance)</td></tr>
      <tr><td><strong>Mount Pitch / Yaw Angle Error</strong></td><td><code>±0.5°</code></td><td><strong><code>3.5 cm</code></strong> error at 4.0 m (grows linearly with distance!)</td></tr>
      <tr><td><strong>Uncompensated Timestamp Skew</strong></td><td><code>15 ms</code> latency ignored</td><td><strong><code>6.75 cm</code></strong> trailing lag during 4.5 m/s linear drive</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "1:1 FLU extrinsic parity between Atlas Mount Config and WPILib Transform3d",
          tabs: [
            {
              lang: "java",
              label: "WPILib Java",
              code: `// Front-center Raze: 29 cm forward, centered, 42 cm off carpet, pitched 20 deg UP (-20 deg in FLU)
Transform3d robotToFrontRaze = new Transform3d(
    new Translation3d(0.29, 0.00, 0.42),
    new Rotation3d(0.0, Math.toRadians(-20.0), 0.0)
);

// Rear-right corner Raze: 28 cm back, 25 cm right (-Y), 34 cm up, pitched 15 deg UP, yawed -150 deg
Transform3d robotToRearRaze = new Transform3d(
    new Translation3d(-0.28, -0.25, 0.34),
    new Rotation3d(0.0, Math.toRadians(-15.0), Math.toRadians(-150.0))
);`,
            },
            {
              lang: "cpp",
              label: "WPILib C++",
              code: `// Exact same FLU signs in WPILib C++20 (meters & radians)
constexpr frc::Transform3d kRobotToFrontRaze{
    frc::Translation3d{0.29_m, 0.00_m, 0.42_m},
    frc::Rotation3d{0.0_deg, -20.0_deg, 0.0_deg}
};`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "benchmarks",
    section: "start",
    title: "Vision Benchmarks Catalog (Eidos vs NAPA vs OpenCV vs AprilTag)",
    lead: "Tag detection and pose timing on the same recorded frames, 320 × 240 to 4K: Eidos against NAPA v0.6.2, OpenCV 5.0.0 and AprilTag 3.4.5 on Raze #2 and SystemCore, with AVG and P99 per frame, recall and peak RSS.",
    keywords: [
      "benchmarks",
      "fps",
      "latency",
      "p99",
      "napa",
      "zwatx",
      "opencv",
      "4k",
      "apriltag",
      "stereo",
      "sgbm",
      "slam",
      "rss",
      "speedup",
      "performance",
      "hardware target",
    ],
    sections: [
      {
        id: "bench-methodology",
        heading: "Methodology & Apples-to-Apples Multi-Engine Protocol",
        html: `
<p>The <strong>Raze #2 and SystemCore</strong> profile is one recorded run (Eidos <code>983e9698</code>, <code>RESULTS.md</code> of its comparison kit):</p>
<ul>
  <li><strong>Frames:</strong> NAPA v0.6.2's own corpus, seed 2468, all 20 scenarios, at five sizes, each set named by its SHA-256 (shown with the results). The same frames on both boards.</li>
  <li><strong>Detectors:</strong> Eidos (<code>tag_compare_bench</code> from <code>e6c942aa</code>), NAPA v0.6.2 (defaults; it has no pose), OpenCV 5.0.0 (ArUco <code>DICT_APRILTAG_36h11</code>, pose by <code>solvePnP</code> <code>SOLVEPNP_IPPE_SQUARE</code>) and AprilTag 3.4.5 (decimate 2, WPILib's default; pose by <code>estimate_tag_pose</code>). AprilTag 3.4.5 is SystemCore's stock AprilTag library.</li>
  <li><strong>How it was timed:</strong> CPU 3, one thread, one untimed warm-up, frame reads untimed, two rounds with the order reversed. AVG and P99 are per frame (round 1). Pose rows time detection plus pose with one pinhole camera for all. Recall is against the corpus's ground truth; peak RSS is the whole process. The two boards' detections are byte-identical.</li>
  <li><strong>The x86_64 reference</strong> profile is an earlier run on a 4-tag frame set with OpenCV 4.13.0, kept as its own profile.</li>
</ul>`,
      },
      {
        id: "bench-interactive-switcher",
        heading: "Interactive Hardware Target Results",
        html: `<p>Select a profile below. The bars are Raze #2 at each size (longer is faster); the table gives both boards:</p>`,
        widget: "benchmarks-switcher",
      },
      {
        id: "bench-tail-latency-and-resolution",
        heading: "Why P99 Tail Latency & Resolution Planning Win Matches",
        html: `
<p>Mean FPS hides the failure mode that actually breaks FRC autonomous routines: <strong>frame-time spikes</strong>. A detector averaging 80 FPS (12.5 ms) with a 45 ms P99 garbage-collection or heap-allocation spike introduces stale pose jumps right when a swerve drivetrain decelerates into a scoring target. Eidos pre-allocates scratch arenas once at pipeline deploy so P99 stays tightly coupled to AVG with flat Peak RSS.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Operating Mode on Raze</th><th>Resolution / Decimation</th><th>Max Reliable 36h11 Range</th><th>Recommended Competition Role</th></tr></thead>
    <tbody>
      <tr><td><strong>Native Full-Frame</strong></td><td><code>1280×800</code> (decimate 1.0)</td><td><code>5.5 – 6.5 m</code></td><td>Long-range field localization across half the FRC field (target ≥ 16 px tag edge).</td></tr>
      <tr><td><strong>High-Rate Swerve Lock</strong></td><td><code>1280×800</code> (decimate 2.0)</td><td><code>3.5 – 4.5 m</code></td><td>Locked 100–120 FPS low-latency mid-field Hub / Trench alignment with ample CPU headroom.</td></tr>
      <tr><td><strong>Dual-Stream (Raze + USB-A)</strong></td><td><code>1280×800</code> + <code>640×480</code> USB</td><td><code>4.5 m</code> tags + <code>2.5 m</code> pieces</td><td>Simultaneous AprilTag localization and floor game-piece detection on a single Raze board.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout ok">
  <div class="pd-callout-title">Thermal &amp; CPU Headroom Rule</div>
  Keep sustained Daedalus CPU utilization under <strong>75%</strong> so <code>lemnosd</code>, Orion telemetry, and hardware-encoded dashboard previews never contend for cycles during match play. Always inspect the per-node microsecond heatmap in Atlas <em>Pipelines</em> after adding morphology or ML nodes.
</div>`,
      },
      {
        id: "bench-reproduce",
        heading: "Reproduce Locally, On-Board Raze, or Against Your Own MCAP Field Capture",
        html: `<p>Run the exact deterministic benchmark harness on your workstation or directly on a Raze board, or record 15 seconds of real venue lighting with <code>styx-record</code> to profile your team's custom Daedalus pipeline offline in the pit:</p>`,
        code: {
          title: "Reproduce the Tag Detector Comparison & Capture Pit MCAP Logs",
          tabs: [
            {
              lang: "bash",
              label: "Run the Comparison Kit",
              code: `# From an Eidos checkout (dev 983e9698): the kit is benches/napa-compare (binaries in bin/, hashed in each env.txt)
# On a Raze, one frame set per call (3 = CPU, 2 = rounds):
LOCK=/run/lock/raze-gpu.lock sh run-kit.sh $PWD/bin FRAMES_DIR OUT_DIR 3 2
# Anywhere else:
sh run-kit.sh $PWD/bin FRAMES_DIR OUT_DIR 3 2
# Score a board's results into the table:
python3 -I benches/napa-compare/kit_table.py OUT FRAMES --board NAME`,
            },
            {
              lang: "bash",
              label: "Capture Field MCAP for Pit Profiling",
              code: `# Record 15 s of synchronized 100 FPS global-shutter frames + 9-axis IMU + pose telemetry
$ styx-record --device orion+tcp://raze-front.local:9200 \\
  --duration 15s \\
  --out ./match42-practice.mcap
connected to raze-front.local (1280x800 @ 100 FPS, imu 400 Hz)
wrote 1500 frames, 6000 imu samples -> ./match42-practice.mcap (184.2 MiB)`,
            },
          ],
        },
      },
    ],
  },
];
