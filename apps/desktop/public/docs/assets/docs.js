(function(){let e=document.createElement(`link`).relList;if(e&&e.supports&&e.supports(`modulepreload`))return;for(let e of document.querySelectorAll(`link[rel="modulepreload"]`))n(e);new MutationObserver(e=>{for(let t of e)if(t.type===`childList`)for(let e of t.addedNodes)e.tagName===`LINK`&&e.rel===`modulepreload`&&n(e)}).observe(document,{childList:!0,subtree:!0});function t(e){let t={};return e.integrity&&(t.integrity=e.integrity),e.referrerPolicy&&(t.referrerPolicy=e.referrerPolicy),t.credentials=e.crossOrigin===`use-credentials`?`include`:e.crossOrigin===`anonymous`?`omit`:`same-origin`,t}function n(e){if(e.ep)return;e.ep=!0;let n=t(e);fetch(e.href,n)}})();var e=[{id:`overview`,section:`start`,title:`Welcome & Ecosystem Overview`,lead:`Complete engineering documentation for Prometheus Dynamics hardware (Raze), Atlas, HeliOS, the Eidos vision node library, PDLib SDK, and first-class support for WPILib SystemCore, roboRIO, Prometheus PhotonVision, and Limelight.`,keywords:[`welcome`,`ecosystem`,`raze`,`atlas`,`helios`,`pdlib`,`systemcore`,`roborio`,`photonvision`,`limelight`,`frc`,`swerve`,`offline`],sections:[{id:`ecosystem-showcase`,heading:`Prometheus Platform & Supported FRC Ecosystem`,html:`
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
</div>`},{id:`ecosystem-topology`,heading:`How Everything Connects on an FRC Robot`,html:`<p>All Prometheus boards and services communicate over <strong>Orion</strong> (<code>:9200</code> over Ethernet/USB or local zero-copy shared memory on SystemCore) while bridging automatically to <strong>WPILib NetworkTables 4 (:5810)</strong> and <strong>Elastic / Glass</strong>. Robot code reads fused 6-DOF field poses and game-piece detections asynchronously with zero blocking on network sockets:</p>`,visual:{id:`architecture`,caption:`Figure 1 — Robot network topology connecting WPILib SystemCore, Raze (HeliOS), Orion/NT4, Atlas, and Elastic.`}},{id:`competition-topologies`,heading:`Standard FRC Competition Topologies`,html:`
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
</div>`},{id:`role-navigation`,heading:`Start by Sub-Team Role`,html:`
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
</div>`}]},{id:`quickstart`,section:`start`,title:`10-Minute FRC Quickstart`,lead:`Complete end-to-end Atlas UI Hardware + Software workflow — from mounting Raze on the inner rear holes, connecting 3-source diode-OR power, and flashing in Atlas, through shutter lock, ChArUco calibration, Cameras & Pipelines, Results Camera POV, and live PDLib swerve fusion.`,keywords:[`quickstart`,`setup`,`bringup`,`first time`,`apriltag`,`swerve`,`checklist`,`end to end`,`troubleshooting`,`unboxing`,`pit checklist`],sections:[{id:`pre-flight-bench-kit`,heading:`Before You Power On: Pit Bench Kit`,html:`
<p>Gather these essentials before unboxing Raze so bring-up flows smoothly in Atlas Desktop:</p>
<ul>
  <li><strong>Mounting Fasteners:</strong> 4× <strong><code>#10-32</code></strong> fasteners for Raze's <strong>4 innermost rear mounting holes</strong> (<code>38.5 × 23.5 mm</code> pattern — never remove the 4 outermost <code>48.0 × 33.0 mm</code> countersunk case assembly screws; see <a href="#raze-mounting" data-nav-page="raze-mounting">Mechanical Mounting</a>).</li>
  <li><strong>Power &amp; Network:</strong> Any combination of <strong><code>2.5 V – 36 V</code></strong> DC robot power (<code>42 V</code> absolute max, bottom terminal), <strong>Passive PoE</strong> on <code>100 Mbps</code> Ethernet (right-side RJ45 jack), and/or a verified <strong>data-rated USB-C cable</strong> (locking top USB-C port). Raze supports simultaneous 3-source power input (DC-in + Passive PoE + USB-C) with diode OR-ing for automatic seamless failover and full reverse-polarity, ESD, back-feed, and over-current protection.</li>
  <li><strong>Recovery Tool (Optional):</strong> A small non-conductive pin or slender tool to reach the recessed left-side BOOT button if manual USB Boot recovery is ever needed.</li>
  <li><strong>Calibration Target:</strong> Flat ChArUco target mounted on a rigid backing + calipers to measure printed square width accurately.</li>
</ul>`},{id:`bringup-checklist`,heading:`Atlas UI End-to-End Bring-Up Walkthrough`,html:`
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
</ol>`,media:[{file:`demo-device-overview.gif`,alt:`Open Raze from the Atlas fleet sidebar, inspect live vitals sparklines, and orbit the 3D IMU`,caption:`Walkthrough — Open Raze from the fleet sidebar, inspect live vitals, and orbit the 3D IMU pose.`,badge:`Walkthrough · Board Overview`},{file:`demo-field-orbit.gif`,alt:`Orbit the official 3D FRC 2026 REBUILT field with 32 official AprilTags, Hubs, Bumps, Trenches, and yellow FUEL balls`,caption:`Walkthrough — Orbit the official 3D FRC 2026 REBUILT™ field (16.541 × 8.069 m, 32 AprilTags) and verify robot localization.`,badge:`Walkthrough · 2026 REBUILT 3D Field`}]},{id:`quickstart-cli-verify`,heading:`CLI Equivalent: Quick Bring-Up Verification`,html:`<p>Everything above works directly in Atlas UI. If you prefer checking slot health, boot history, or USB Boot mode from a terminal or pit script, use these <code>atlas</code> CLI equivalents:</p>`,code:{title:`CLI Equivalent — verify a brought-up Raze or check USB Boot mode`,tabs:[{lang:`bash`,label:`Verify Commands & Verbatim Output`,code:`$ atlas slots orion+tcp://raze-front.local:9200 list
running slot-a, default slot-a, keep 2
slot-a         running default          helios-raze-2026.2.0
slot-b                                  helios-raze-2026.1.0

$ atlas last-boot orion+tcp://raze-front.local:9200
last boot: boot 14 ran slot-a (recorded 2026-03-14T15:42:08Z); outcome: ok; reset: power-on`},{lang:`bash`,label:`Check USB Boot Mode (If Blank)`,code:`$ atlas ls
boards on this computer:
  in USB boot (RAZE boot ROM): serial 0123456789abcdef, port 1-3
next: run \`atlas flash --image <file.img.xz>\` to flash this board`}]}},{id:`pre-match-signoff`,heading:`Pre-Match Pit Sign-Off Checklist`,html:`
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
</div>`},{id:`quickstart-decisions`,heading:`If X Happens → Do Y (Quickstart Decision Branches)`,html:`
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
</div>`}]},{id:`visual-walkthroughs`,section:`start`,title:`Visual Walkthroughs`,lead:`19 focused, single-purpose walkthroughs — one clear, visually obvious Atlas action per clip on the official FRC 2026 REBUILT™ field (32 AprilTags, Hubs, Bumps, Trenches, and yellow FUEL game pieces).`,keywords:[`walkthrough`,`gif`,`video`,`visual`,`demo`,`tutorial`,`how to`,`gallery`,`reference`,`atlas`,`rebuilt`,`2026`,`pipelines`,`calibration`,`localization`,`depth`,`models`,`led`,`ota`,`logs`],sections:[{id:`walkthrough-fleet-nav`,heading:`1. Getting Started & Fleet Navigation`,html:`<p>Click any walkthrough card to inspect it full-size, or jump straight to the matching engineering guide for complete CLI commands, parameters, and troubleshooting:</p>`,media:[{file:`demo-device-overview.gif`,alt:`Select bench-a from the fleet sidebar, view live vitals sparklines, and orbit the 3D Raze IMU`,caption:`01 · Open a Board & Orbit Live 3D IMU`,badge:`Walkthrough · 01`,guidePage:`atlas-cockpit`},{file:`demo-quick-jump.gif`,alt:`Open Ctrl+K Quick Jump command palette, type led, and jump directly to LED Studio`,caption:`02 · Instant Navigation with Ctrl+K Quick Jump`,badge:`Walkthrough · 02`,guidePage:`atlas-cockpit`}]},{id:`walkthrough-cameras-ai`,heading:`2. Cameras, Pipelines & On-Device AI (FRC 2026 REBUILT)`,html:`<p>Switch active vision pipelines live, tune manual camera exposure with real-time visual feedback, inspect typed DAG graphs and microsecond timing heatmaps, and deploy quantized TFLite models for yellow FUEL &amp; robot detection:</p>`,media:[{file:`demo-switch-pipeline.gif`,alt:`Switch live from 2026 REBUILT Blue Hub AprilTag tracking to FUEL and Robot detection with 1 click`,caption:`03 · Switch Active Vision Pipelines Live (AprilTag → FUEL & Robot)`,badge:`Walkthrough · 03`,guidePage:`atlas-pipelines`},{file:`demo-camera-exposure.gif`,alt:`Tune exposure and gain controls live on the 2026 REBUILT Blue Hub camera feed`,caption:`04 · Tune Live Camera Exposure & Pipeline Controls`,badge:`Walkthrough · 04`,guidePage:`atlas-cameras`},{file:`demo-graph-editor.gif`,alt:`Switch from Simple View to the visual DAG Graph Editor and inspect typed nodes and wires`,caption:`05 · Open the Visual DAG Graph Editor`,badge:`Walkthrough · 05`,guidePage:`atlas-pipelines`},{file:`demo-graph-heatmap.gif`,alt:`Enable Microsecond Heatmap profiler inside Graph Editor to inspect per-node timing budgets`,caption:`06 · Profile Per-Node Latency with Microsecond Heatmap`,badge:`Walkthrough · 06`,guidePage:`atlas-pipelines`},{file:`demo-ai-deploy-model.gif`,alt:`Open /data/models AI Model Manager and deploy YOLOv8n INT8 for live yellow FUEL and robot detection`,caption:`07 · Deploy an On-Device TFLite Model (FUEL & Robot)`,badge:`Walkthrough · 07`,guidePage:`nodes-ai-ml`}]},{id:`walkthrough-rebuilt-3d`,heading:`3. Results — Unified 3D Field, FTC 2027 BIOBUZZ & Live Depth`,html:`<p>Orbit the official 16.541 × 8.069 m FRC 2026 REBUILT™ field or 3.637 × 3.637 m FTC 2027 BIOBUZZ™ field right from the integrated <strong>Field ▾</strong> dropdown, switch localization viewpoints, and inspect live 2D/3D depth &amp; 3D maps in one unified scene:</p>`,media:[{file:`demo-field-orbit.gif`,alt:`Orbit the official 3D FRC 2026 REBUILT field with 32 tags, Hubs, Bumps, Trenches, Towers, Depots, and yellow FUEL balls`,caption:`08 · Live 3D Localization on the Official 2026 REBUILT Field`,badge:`Walkthrough · 08`,guidePage:`atlas-localization`},{file:`demo-field-viewpoints.gif`,alt:`Cycle between FRC 2026 REBUILT Field, Robot Space, Hub Tag #20 Space, and Camera POV`,caption:`09 · Switch Localization Viewpoints (Field → Robot → Tag #20 → POV)`,badge:`Walkthrough · 09`,guidePage:`atlas-localization`},{file:`demo-depth-split.gif`,alt:`Inspect live 2D Turbo depth and 3D depth point cloud inside the unified Results workspace`,caption:`10 · Live 2D Turbo Depth Map & 3D Depth Cloud in Results`,badge:`Walkthrough · 10`,guidePage:`atlas-localization`},{file:`demo-results-split.gif`,alt:`Switch Field environments in the integrated Field dropdown (FRC 2026 REBUILT, FTC 2027 BIOBUZZ, Open World Infinite)`,caption:`11 · Switch Environments via Field ▾ (FRC, FTC BIOBUZZ, Open World)`,badge:`Walkthrough · 11`,guidePage:`atlas-localization`},{file:`demo-3d-measure.gif`,alt:`Use the interactive 3D Tape Measure tool (M) on the 2026 REBUILT field for live 3D, 2D, and ΔXYZ distances`,caption:`12 · Measure 3D Distances on the 2026 REBUILT Field (M)`,badge:`Walkthrough · 12`,guidePage:`atlas-localization`}]},{id:`walkthrough-calibration-mount`,heading:`4. Calibration & 3D WPILib FLU Robot Mount`,html:`<p>Print a 100%-scale ChArUco target board, fill all 9 spatial coverage zones for sub-0.25 px RMS intrinsics, and tune WPILib FLU camera mount extrinsics interactively on the 3D robot rig:</p>`,media:[{file:`demo-charuco-print.gif`,alt:`Open Board & Resolution in Calibration Studio to preview, export SVG, or print 100%-scale ChArUco target`,caption:`13 · Configure & Print a 100%-Scale ChArUco Target`,badge:`Walkthrough · 13`,guidePage:`atlas-calibration`},{file:`demo-charuco-capture.gif`,alt:`Tilt 3D ChArUco board with 40/40 emerald saddle corners and fill all 9 spatial coverage zones`,caption:`14 · Capture Live ChArUco Poses & Fill 9-Zone Coverage`,badge:`Walkthrough · 14`,guidePage:`atlas-calibration`},{file:`demo-robot-mount.gif`,alt:`Adjust WPILib FLU camera pitch on the 3D swerve robot rig, watch the frustum tilt live, and save to Raze`,caption:`15 · Adjust 3D Camera Mount Extrinsics (WPILib FLU) & Save`,badge:`Walkthrough · 15`,guidePage:`atlas-mounting-solve`}]},{id:`walkthrough-telemetry-ops`,heading:`5. Telemetry Grid, LED Studio, A/B OTA Slots & Diagnostics`,html:`<p>Switch live Telemetry Grid dashboard pages, author 16-LED ring patterns, inspect atomic A/B OS slots and OTA updates, and export 1-click offline Diagnostics Bundles:</p>`,media:[{file:`demo-telemetry-grid.gif`,alt:`Switch Telemetry Grid cleanly from Drive dashboard to Vision dashboard live charts and gauges`,caption:`16 · Switch Telemetry Grid Dashboards & Inspect Live Charts`,badge:`Walkthrough · 16`,guidePage:`atlas-dashboards`},{file:`demo-led-studio.gif`,alt:`Preview Rainbow Wave and Alliance Split shaders on the 16-LED ring and Apply live to Raze`,caption:`17 · Author & Apply 16-LED Ring Shaders`,badge:`Walkthrough · 17`,guidePage:`atlas-led-studio`},{file:`demo-ota-slots.gif`,alt:`Open System menu Updates & Slots to inspect atomic A/B OS slots and open the OTA uploader`,caption:`18 · Inspect Atomic A/B OS Slots & Open OTA Uploader`,badge:`Walkthrough · 18`,guidePage:`raze-ota-slots`},{file:`demo-diagnostics-bundle.gif`,alt:`Open System menu Logs to inspect live systemd unit logs and export a 1-click Diagnostics Bundle (.zip)`,caption:`19 · Filter Live Board Logs & Export Diagnostics Bundle (.zip)`,badge:`Walkthrough · 19`,guidePage:`atlas-diagnostics`}]}]},{id:`architecture`,section:`start`,title:`Platform Architecture`,lead:`Clear separation of responsibilities across Lemnos, Styx, Daedalus, Eidos, Orion, HeliOS, Atlas, and PDLib.`,keywords:[`architecture`,`lemnos`,`styx`,`daedalus`,`eidos`,`orion`,`helios`,`atlas`,`pdlib`,`watchdog`,`latency`,`identity`,`fault domains`],sections:[{id:`component-matrix`,heading:`Core Software Components`,html:`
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
</div>`},{id:`data-plane`,heading:`Zero-Blocking Data Plane`,html:`<p>Every layer is architected so slow cables, unplugged cameras, or rebooting boards never block robot loops or freeze the Atlas interface. Signals update atomically on background threads and carry monotonic sequence numbers and FPGA-synchronized timestamps.</p>`,visual:{id:`pdlibLifecycle`,caption:`Figure 2 — Lock-free background Orion reception feeding deterministic 50–250 Hz robot loops.`}},{id:`fault-domains-and-leases`,heading:`Process Fault Domains, Derived Leases & Watchdog Guarantees`,html:`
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
</div>`},{id:`latency-budget`,heading:`End-to-End Capture-to-Swerve Latency Budget (100 FPS Target)`,html:`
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
</div>`},{id:`transport-security-and-namespaces`,heading:`Device Identity, Key Pinning & Service Namespace Map`,html:`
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
</div>`}]},{id:`coordinates-flu`,section:`start`,title:`Coordinate Systems & Conventions (WPILib FLU)`,lead:`Pure SI units (meters, radians, seconds) and WPILib right-handed FLU axes across CAD, Atlas 3D, HeliOS solvers, and PDLib.`,keywords:[`flu`,`coordinates`,`axes`,`roll`,`pitch`,`yaw`,`right hand rule`,`si units`,`quaternion`,`transform`,`extrinsics`,`rdf`],sections:[{id:`flu-rules`,heading:`Right-Handed FLU Axes & Rotation Signs`,html:`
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
</div>`,visual:{id:`fluCoordinates`,caption:`Figure 3 — Robot FLU axes, camera mount extrinsic vector, and Tag → Robot → Field transform chain.`}},{id:`transform-chain-and-rdf`,heading:`Transform Chain & Optical (RDF) → Robot (FLU) Mapping`,html:`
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
</div>`},{id:`worked-mount-examples`,heading:`Worked FRC Camera Mount Examples & Sign-Error Diagnostics`,html:`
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
</div>`,media:[{file:`demo-robot-mount.gif`,alt:`Animated walkthrough of 3D Robot Rig WPILib FLU mount extrinsics`,caption:`Walkthrough — Adjust WPILib FLU X/Y/Z and Roll/Pitch/Yaw in Calibration → Mount and watch the 3D camera frustum update in real time.`,badge:`Walkthrough · FLU Mount`}]},{id:`flu-wpilib-parity`,heading:`Exact Parity Between Atlas Extrinsics & WPILib Robot Code`,html:`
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
</div>`,code:{title:`1:1 FLU extrinsic parity between Atlas Mount Config and WPILib Transform3d`,tabs:[{lang:`java`,label:`WPILib Java`,code:`// Front-center Raze: 29 cm forward, centered, 42 cm off carpet, pitched 20 deg UP (-20 deg in FLU)
Transform3d robotToFrontRaze = new Transform3d(
    new Translation3d(0.29, 0.00, 0.42),
    new Rotation3d(0.0, Math.toRadians(-20.0), 0.0)
);

// Rear-right corner Raze: 28 cm back, 25 cm right (-Y), 34 cm up, pitched 15 deg UP, yawed -150 deg
Transform3d robotToRearRaze = new Transform3d(
    new Translation3d(-0.28, -0.25, 0.34),
    new Rotation3d(0.0, Math.toRadians(-15.0), Math.toRadians(-150.0))
);`},{lang:`cpp`,label:`WPILib C++`,code:`// Exact same FLU signs in WPILib C++20 (meters & radians)
constexpr frc::Transform3d kRobotToFrontRaze{
    frc::Translation3d{0.29_m, 0.00_m, 0.42_m},
    frc::Rotation3d{0.0_deg, -20.0_deg, 0.0_deg}
};`}]}}]},{id:`benchmarks`,section:`start`,title:`Vision Benchmarks Catalog (Eidos vs NAPA vs OpenCV vs AprilTag)`,lead:`Tag detection and pose timing on the same recorded frames, 320 × 240 to 4K: Eidos against NAPA v0.6.2, OpenCV 5.0.0 and AprilTag 3.4.5 on Raze #2 and SystemCore, with AVG and P99 per frame, recall and peak RSS.`,keywords:[`benchmarks`,`fps`,`latency`,`p99`,`napa`,`zwatx`,`opencv`,`4k`,`apriltag`,`stereo`,`sgbm`,`slam`,`rss`,`speedup`,`performance`,`hardware target`],sections:[{id:`bench-methodology`,heading:`Methodology & Apples-to-Apples Multi-Engine Protocol`,html:`
<p>The <strong>Raze #2 and SystemCore</strong> profile is one recorded run (Eidos <code>983e9698</code>, <code>RESULTS.md</code> of its comparison kit):</p>
<ul>
  <li><strong>Frames:</strong> NAPA v0.6.2's own corpus, seed 2468, all 20 scenarios, at five sizes, each set named by its SHA-256 (shown with the results). The same frames on both boards.</li>
  <li><strong>Detectors:</strong> Eidos (<code>tag_compare_bench</code> from <code>e6c942aa</code>), NAPA v0.6.2 (defaults; it has no pose), OpenCV 5.0.0 (ArUco <code>DICT_APRILTAG_36h11</code>, pose by <code>solvePnP</code> <code>SOLVEPNP_IPPE_SQUARE</code>) and AprilTag 3.4.5 (decimate 2, WPILib's default; pose by <code>estimate_tag_pose</code>). AprilTag 3.4.5 is SystemCore's stock AprilTag library.</li>
  <li><strong>How it was timed:</strong> CPU 3, one thread, one untimed warm-up, frame reads untimed, two rounds with the order reversed. AVG and P99 are per frame (round 1). Pose rows time detection plus pose with one pinhole camera for all. Recall is against the corpus's ground truth; peak RSS is the whole process. The two boards' detections are byte-identical.</li>
  <li><strong>The x86_64 reference</strong> profile is an earlier run on a 4-tag frame set with OpenCV 4.13.0, kept as its own profile.</li>
</ul>`},{id:`bench-interactive-switcher`,heading:`Interactive Hardware Target Results`,html:`<p>Select a profile below. The bars are Raze #2 at each size (longer is faster); the table gives both boards:</p>`,widget:`benchmarks-switcher`},{id:`bench-tail-latency-and-resolution`,heading:`Why P99 Tail Latency & Resolution Planning Win Matches`,html:`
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
</div>`},{id:`bench-reproduce`,heading:`Reproduce Locally, On-Board Raze, or Against Your Own MCAP Field Capture`,html:`<p>Run the exact deterministic benchmark harness on your workstation or directly on a Raze board, or record 15 seconds of real venue lighting with <code>styx-record</code> to profile your team's custom Daedalus pipeline offline in the pit:</p>`,code:{title:`Reproduce the Tag Detector Comparison & Capture Pit MCAP Logs`,tabs:[{lang:`bash`,label:`Run the Comparison Kit`,code:`# From an Eidos checkout (dev 983e9698): the kit is benches/napa-compare (binaries in bin/, hashed in each env.txt)
# On a Raze, one frame set per call (3 = CPU, 2 = rounds):
LOCK=/run/lock/raze-gpu.lock sh run-kit.sh $PWD/bin FRAMES_DIR OUT_DIR 3 2
# Anywhere else:
sh run-kit.sh $PWD/bin FRAMES_DIR OUT_DIR 3 2
# Score a board's results into the table:
python3 -I benches/napa-compare/kit_table.py OUT FRAMES --board NAME`},{lang:`bash`,label:`Capture Field MCAP for Pit Profiling`,code:`# Record 15 s of synchronized 100 FPS global-shutter frames + 9-axis IMU + pose telemetry
$ styx-record --device orion+tcp://raze-front.local:9200 \\
  --duration 15s \\
  --out ./match42-practice.mcap
connected to raze-front.local (1280x800 @ 100 FPS, imu 400 Hz)
wrote 1500 frames, 6000 imu samples -> ./match42-practice.mcap (184.2 MiB)`}]}}]}],t=[{id:`raze-overview`,section:`hardware`,subgroup:`Raze`,title:`Raze Overview & Full Specifications`,lead:`Prometheus Dynamics' flagship FRC vision camera — Color Global Shutter (120 FPS @ 1280×800), simultaneous 3-source diode-OR power (2.5–36 V DC [42 V max] + Passive PoE + USB-C), 100 Mbps Ethernet, 2× Locking USB-C + 1× USB-A, 9-axis IMU, 16 addressable LEDs, active-cooled CNC aluminum housing, and A/B HeliOS slots.`,keywords:[`raze`,`specs`,`specifications`,`power`,`2.5-36v`,`buck-boost`,`passive poe`,`poe`,`diode or`,`failover`,`100 mbps`,`color global shutter`,`global shutter`,`9-axis imu`,`imu`,`emmc`,`led ring`,`pwm fan`,`active cooling`,`thermal`,`partitions`,`hardware isp`,`ftc 2027`],heroMedia:{file:`raze-hero.webp`,alt:`Prometheus Raze vision camera 3/4 studio render`,caption:`Prometheus Raze — anodized CNC aluminum housing (60.0 × 45.0 × 30.7 mm) with active PWM blower cooling, Color Global Shutter optics, and 16 addressable LEDs.`,badge:`Prometheus Raze`},sections:[{id:`raze-specs`,heading:`Complete Hardware Specifications`,html:`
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
</div>`},{id:`raze-electrical-thermal-ratings`,heading:`Power Failover & Verified Telemetry Checks`,html:`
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
</div>`},{id:`raze-emmc-partitions`,heading:`Internal 16 GB eMMC Partition Architecture`,html:`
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
</div>`},{id:`raze-optical-inertial`,heading:`Color Global-Shutter Optical & 9-Axis Inertial Engineering`,html:`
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
</div>`},{id:`raze-architecture`,heading:`Subsystem Block Diagram`,html:`<p>Every onboard sensor and peripheral is exposed cleanly through <code>lemnosd</code> over Orion:</p>`,visual:{id:`razeHardware`,caption:`Figure 4 — Raze integrated compute, Color Global Shutter imaging, 9-axis IMU, 2.5–36 V DC + Passive PoE + USB-C power, and I/O.`}}]},{id:`raze-ports-wiring`,section:`hardware`,subgroup:`Raze`,title:`Ports, Power & Wiring`,lead:`Complete 4-side annotated port & connector guide covering the left-side BOOT button & USB-A port, right-side 100 Mbps Ethernet / Passive PoE, 2× Locking USB-C ports, bottom 2.5–36 V DC input (42 V max), and simultaneous 3-source diode-OR power.`,keywords:[`ports`,`wiring`,`ethernet`,`100 mbps`,`passive poe`,`poe`,`locking usb-c`,`usb-c`,`usb-a`,`dc power`,`2.5-36v`,`diode or`,`failover`,`boot button`,`side button`,`vents`],sections:[{id:`annotated-port-views`,heading:`All Four Sides — Annotated Port & Connector Views`,html:`<p>Every connector on Raze is recessed into the anodized CNC aluminum chassis for impact protection. Click any angle below to open the full-resolution zoom lightbox:</p>`,media:[{file:`raze-ports-left.webp`,alt:`Close-up of Raze left side face showing recessed physical BOOT button, USB-A host port, and thermal louvers`,caption:`Left I/O face — recessed physical BOOT button (for USB Boot ROM recovery), 1× USB-A port (external USB cameras & peripherals), and side ventilation louvers.`,badge:`Left Side (BOOT + USB-A)`,callouts:[{x:43,y:43,lx:74,ly:16,label:`Physical BOOT Button`,tone:`warn`},{x:51,y:68,lx:78,ly:74,label:`USB-A Host Port`},{x:31,y:58,lx:18,ly:86,label:`Side Ventilation`}]},{file:`raze-ports-side.webp`,alt:`Close-up of Raze right side showing 100 Mbps Ethernet Passive PoE port and cooling louvers`,caption:`Right I/O face — 100 Mbps Ethernet / Passive PoE jack (Passive PoE only) and right-side ventilation louvers.`,badge:`Right Side (Passive PoE)`,callouts:[{x:52,y:60,lx:24,ly:30,label:`100 Mbps Ethernet + Passive PoE`},{x:69,y:58,lx:82,ly:20,label:`Side Ventilation`},{x:36,y:50,lx:22,ly:86,label:`16-LED Ring + Lens`}]},{file:`raze-ports-top.webp`,alt:`Close-up of Raze top connector face showing recessed locking USB-C port and flanking screw holes`,caption:`Top edge — recessed Locking USB-C port (direct desktop access, USB-NCM tether, multi-camera tethering, USB Boot flashing) with flanking locking screw holes.`,badge:`Top Edge (Locking USB-C)`,callouts:[{x:68,y:51,lx:74,ly:18,label:`Locking USB-C (Tether + Boot)`},{x:57,y:44,lx:20,ly:32,label:`Locking Screw Holes`}]},{file:`raze-ports-bottom.webp`,alt:`Close-up of Raze bottom edge showing 2.5-36 V DC power terminal, auxiliary locking USB-C port, and bottom airflow louvers`,caption:`Bottom edge — 2.5–36 V DC (42 V max) robot power terminal block, second Locking USB-C port, and bottom active-cooling ventilation louvers.`,badge:`Bottom Edge`,callouts:[{x:69,y:24,lx:76,ly:12,label:`2.5–36 V DC Power Input`,tone:`ok`},{x:37,y:15,lx:18,ly:36,label:`Aux Locking USB-C`},{x:47,y:44,lx:20,ly:76,label:`Active Cooling Louvers`}]}]},{id:`connector-electrical-spec`,heading:`Connector & Port Reference`,html:`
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
</div>`},{id:`wiring-best-practices`,heading:`Simultaneous 3-Source Diode-OR Power & Atlas Supply Check`,html:`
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
</ol>`},{id:`wiring-fault-tree`,heading:`Pit Power & Wiring Fault-Isolation Table`,html:`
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
</div>`}]},{id:`raze-mounting`,section:`hardware`,subgroup:`Raze`,title:`Mechanical Mounting & Field of View`,lead:`Exact CAD rear mounting hole dimensions (4 innermost #10-32 robot mounting holes on a 38.5 × 23.5 mm pattern vs. 4 outermost 48.0 × 33.0 mm countersunk case assembly screws), active PWM fan airflow clearance, and AprilTag FOV planning.`,keywords:[`mounting`,`#10-32`,`10-32`,`38.5`,`23.5`,`48.0`,`33.0`,`bolts`,`inner holes`,`outer screws`,`case screws`,`fov`,`field of view`,`active cooling`,`pwm fan`,`thermal`,`rigidity`],sections:[{id:`rear-bolt-pattern`,heading:`CRITICAL: 4 Innermost #10-32 Mounting Holes (38.5 × 23.5 mm) vs. 4 Outermost Case Screws`,html:`
<div class="pd-callout warn">
  <div class="pd-callout-title">DO NOT REMOVE the 4 Outermost Countersunk Case Assembly Screws (48.0 × 33.0 mm)!</div>
  The <strong>4 outermost countersunk perimeter screws</strong> (<code>48.0 × 33.0 mm</code> pattern) hold Raze's anodized CNC aluminum enclosure (<code>60.0 × 45.0 × 30.7 mm</code>), internal thermal assembly, and optical alignment together. <strong>Never unscrew or replace them to mount Raze!</strong> Always mount your robot bracket exclusively into the <strong>4 innermost <code>#10-32</code> robot mounting holes</strong> on the <strong><code>38.5 × 23.5 mm</code> rectangular pattern</strong> (highlighted in green below).
</div>
<p>Every Raze rear shell has two distinct 4-hole rectangular patterns:</p>
<ul>
  <li><strong>Robot Mounting Pattern (USE THESE — Green):</strong> <strong>4 innermost <code>#10-32</code></strong> blind threaded holes on a <strong><code>38.5 × 23.5 mm</code></strong> rectangular pattern (<code>Ø 3.90 mm</code> minor bore in CAD).</li>
  <li><strong>Case Assembly Screws (DO NOT REMOVE — Red):</strong> <strong>4 outermost countersunk screws</strong> on a <strong><code>48.0 × 33.0 mm</code></strong> pattern that seal the CNC aluminum enclosure.</li>
</ul>`,media:[{file:`raze-mounting.webp`,alt:`Straight-on rear view of Raze clearly distinguishing the 4 innermost #10-32 robot mounting holes (38.5 x 23.5 mm) from the 4 outermost 48.0 x 33.0 mm countersunk case assembly screws`,caption:`Straight-on rear face — mount using ONLY the 4 innermost #10-32 robot mounting holes (38.5 × 23.5 mm, green). DO NOT remove the 4 outermost 48.0 × 33.0 mm countersunk case assembly screws (red).`,badge:`Rear Mounting Face (38.5 × 23.5 mm)`,callouts:[{x:28,y:28,lx:50,ly:28,label:`INNER: 4× #10-32 Mount Holes`,tone:`ok`},{x:72,y:70,lx:50,ly:70,label:`38.5 × 23.5 mm Robot Pattern`,tone:`ok`},{x:77,y:19,lx:76,ly:10,label:`OUTER (48×33 mm): DO NOT REMOVE`,tone:`warn`},{x:23,y:79,lx:24,ly:90,label:`OUTER: Case Screw — DO NOT REMOVE`,tone:`warn`},{x:77,y:79,lx:82,ly:50,label:`Case Screw — DO NOT REMOVE`,tone:`warn`}]}]},{id:`mounting-checklist`,heading:`Mounting, Active Cooling Airflow & Extrinsic Calibration Checklist`,html:`
<ul>
  <li><strong>Use All 4 Innermost <code>#10-32</code> Holes (<code>38.5 × 23.5 mm</code>):</strong> Bolt Raze solidly to a rigid robot bracket using all 4 innermost <code>#10-32</code> mounting holes, and never loosen or remove the 4 outermost <code>48.0 × 33.0 mm</code> countersunk case assembly screws.</li>
  <li><strong>Keep Active PWM Fan &amp; Side Ventilation Unobstructed:</strong> Raze's <code>60.0 × 45.0 × 30.7 mm</code> CNC aluminum housing uses active cooling with a PWM blower fan and side/bottom ventilation. Leave clear airflow around all louvers — avoid covering vents with tape, foam, wire bundles, or a sealed enclosure.</li>
  <li><strong>Lock Lens Focus Before Calibrating:</strong> Open Board → <em>Cameras &amp; Pipelines</em> in Atlas, aim at an AprilTag at typical field distance, dial sharp focus, and lock the lens so robot vibration cannot shift focus (a focus shift invalidates intrinsic calibration).</li>
  <li><strong>Measure &amp; Refine FLU Extrinsics in Atlas UI:</strong> Measure from robot center on the carpet (<code>z = 0</code>) to the lens center in meters (<code>tx, ty, tz</code>) and record your bracket pitch angle (upward tilt = <strong>negative pitch</strong> in WPILib FLU). Enter those values under Board → <em>Calibration</em> and refine them with <a href="#atlas-mounting-solve" data-nav-page="atlas-mounting-solve">Atlas 1-Click Mount Solve</a>.</li>
</ul>`},{id:`fov-range-table`,heading:`Optical FOV & AprilTag Range Planning`,html:`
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
</div>`}]},{id:`raze-leds`,section:`hardware`,subgroup:`Raze`,title:`LED Ring Status Codes`,lead:`Live animated reference for all 15 Lemnos indicator/1 status animations on Raze's 16-LED ring, plus the 5-layer priority stack, Atlas UI controls, and CLI dark-mode override.`,keywords:[`led`,`ring`,`status`,`codes`,`indicator`,`lemnos`,`locate`,`link_lost`,`writing`,`verifying`,`image_refused`,`atlas leds`],sections:[{id:`live-15-rings`,heading:`All 15 Live Indicator States (indicator/1)`,html:`<p>Every Raze board communicates boot, flashing, verification, connectivity, and fault states instantaneously on its 16-LED addressable RGBW ring without plugging in a laptop:</p>`,widget:`led-rings-showcase`},{id:`pit-led-reference-table`,heading:`Pit Crew Quick-Reference Action Table`,html:`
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
</div>`},{id:`ring-arbitration`,heading:`Single-Winner LED Arbitration, Named Animations & Graph Control`,html:`
<p>HeliOS drives Raze's 16-LED ring through <strong>named animations</strong> authored in <strong>LED Studio</strong> and triggered from any vision graph (<code>eidos:led.play</code> → <code>orion.publish("led.&lt;graph&gt;")</code>) or PDLib, using strict single-winner class/priority arbitration so safety and diagnostics always win:</p>
<p><strong><code>Board &lt; Graph &lt; Alert &lt; Illuminate &lt; Api</code></strong></p>
<ul>
  <li><strong><code>Board</code>:</strong> Default idle/ready animation when no higher class holds the ring.</li>
  <li><strong><code>Graph</code> (<code>eidos:led.play</code>):</strong> Named animations triggered or queued (<code>replace</code>, <code>queue</code>, <code>interrupt</code>, <code>once</code>, <code>clear</code>, <code>release</code>) directly by Daedalus pipelines — including 12 shipped dimmer defaults (<code>idle</code>, <code>looking</code>, <code>target</code>, <code>tracking</code>, <code>mapping</code>, <code>ml_detect</code>, <code>calibrating</code>, <code>capture_ok</code>, <code>prometheus</code>, <code>fault</code>, <code>illuminate</code>, <code>off</code>) plus any custom animation saved in LED Studio.</li>
  <li><strong><code>Alert</code> (Safety Override):</strong> Link loss (<code>link_lost</code>), OTA/flashing progress, and storage/signature faults (<code>write_failed</code>, <code>verify_mismatch</code>, <code>image_refused</code>) automatically supersede graph animations.</li>
  <li><strong><code>Illuminate</code>:</strong> Camera illumination lamp or calibration dark override.</li>
  <li><strong><code>Api</code> (<code>Locate</code> &amp; Direct Overrides):</strong> Highest priority. Click the inline <strong>Locate</strong> button on any online sidebar row (or <strong>Overview</strong> Quick Actions) to blink white, or trigger named animations directly via PDLib <code>LedRing::play_animation</code> / <code>release</code>.</li>
</ul>
<p><strong>Atlas UI Controls:</strong> Open <strong>LED Studio</strong> to author patterns or multi-keyframe timelines, save them by name to the board, set the persistent global <strong>Board Brightness (%)</strong> scale (<code>5–100%</code>), and inspect live active/queued requests.</p>`,media:[{file:`demo-led-studio.gif`,alt:`Animated walkthrough of LED Studio 16-LED ring authoring and live Apply`,caption:`Walkthrough — Author 16-LED ring patterns (Rainbow Wave, Comet, Alliance Split, Timeline) in LED Studio and Apply live to Raze.`,badge:`Walkthrough · LED Studio`}],code:{title:`CLI Equivalent — temporarily hold the LED ring dark during calibration or bench tests`,tabs:[{lang:`bash`,label:`Atlas CLI (atlas leds)`,code:`# Hold the 16-LED ring completely dark until Ctrl-C / stdin closes,
# then automatically restore whatever state or animation it showed before.
$ atlas leds orion+tcp://raze-front.local:9200 dark
holding LED ring dark on raze-front.local (press Ctrl-C to restore)`}]}}]},{id:`raze-bootloader`,section:`hardware`,subgroup:`Raze`,title:`Entering Bootloader (USB Boot Mode)`,lead:`UI-first hardware + software procedure for placing Raze into USB Boot Mode from Atlas UI or via the left-side physical BOOT button, verifying USB enumeration, and recovering boards.`,keywords:[`bootloader`,`usb-boot`,`boot button`,`left side button`,`boot rom`,`recovery`,`atlas ls`,`atlas doctor usb`,`stuck`,`flashable`],sections:[{id:`two-ways-bootloader`,heading:`Two Ways to Enter USB Boot Mode (Atlas UI First)`,html:`
<div class="pd-grid">
  <div class="pd-card"><h4>Method 1 · Atlas UI Buttonless Entry <span class="pd-tag">Fastest</span></h4><p>No enclosure access needed! While Raze is reachable over USB-C or Ethernet, select it under <strong>Boards &amp; Sensors</strong> in Atlas Desktop → open <strong>System ▾ → Updates &amp; Slots</strong> → click <strong>Enter USB Boot</strong>. Raze sets a one-shot hardware flag and reboots straight into its USB Boot ROM for the next boot only.</p></div>
  <div class="pd-card"><h4>Method 2 · Left-Side Physical BOOT Button <span class="pd-tag">Always Works</span></h4><p>Works even on blank eMMC, corrupted filesystems, or power-loss recovery! Uses the recessed circular tactile <strong>BOOT</strong> microswitch on the <strong>left side face</strong> (directly above the USB-A port) to latch Raze's immutable silicon Boot ROM at power-on.</p></div>
</div>`,media:[{file:`raze-ports-left.webp`,alt:`Raze left side showing the exact location of the recessed physical BOOT button above the USB-A port`,caption:`Left I/O face — hold the recessed circular BOOT button (highlighted) while plugging in the top USB-C cable to enter USB Boot ROM.`,badge:`BOOT Button Location`,callouts:[{x:43,y:43,lx:74,ly:20,label:`Hold BOOT Button (2 sec)`,tone:`warn`},{x:51,y:68,lx:78,ly:74,label:`USB-A Host Port`}]}],visual:{id:`bootFlashFlow`,caption:`Figure 5 — Complete USB Boot ROM entry, signed flasher upload, eMMC write/verify, and auto-reboot flow.`}},{id:`exact-boot-button-sequence`,heading:`Physical BOOT Button Recovery Sequence & Atlas Detection`,html:`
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
</div>`},{id:`verifying-and-recovering-bootloader`,heading:`CLI Equivalent: atlas usb-boot, atlas ls & atlas doctor usb`,html:`<p>Prefer the terminal or scripting recovery in the pit? Use <code>atlas usb-boot</code> to reboot a running board into USB Boot, <code>atlas ls</code> to confirm enumeration, and <code>atlas doctor usb</code> to inspect USB port state without <code>sudo</code>:</p>`,code:{title:`CLI Equivalent — USB Boot entry, listing & USB diagnostics`,tabs:[{lang:`bash`,label:`atlas usb-boot & atlas ls`,code:`# 1. Reboot a running board straight into USB Boot (no physical button needed).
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
next: pass --device <serial> to \`atlas flash\` to pick one`},{lang:`bash`,label:`atlas doctor usb (Healthy vs Fault)`,code:`# Diagnose why a board in Boot ROM is not showing up (reads sysfs + kernel log, no root needed):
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
  Port 1-3 is on controller 0000:02:00.0 (1022:43f7, driver xhci_hcd, buses usb1 usb2). It also carries: nothing else.`}]}},{id:`bootloader-fault-table`,heading:`USB Bootloader Pit Fault-Isolation Table`,html:`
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
</div>`}]},{id:`raze-flashing`,section:`hardware`,subgroup:`Raze`,title:`First-Time Flashing & Storage Backup`,lead:`UI-first signed HeliOS flashing walkthrough: flashing from Atlas Bootloaders, backing up /data calibrations, LED ring progress timeline, and CLI equivalents.`,keywords:[`flash`,`atlas flash`,`atlas image`,`fresh`,`wipe`,`backup-data`,`sha256`,`signed`,`emmc`,`led timeline`],sections:[{id:`flash-walkthrough`,heading:`Flashing Raze in Atlas UI (Step-by-Step)`,html:`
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
</div>`},{id:`flash-modes`,heading:`CLI Equivalent: Flashing Modes, atlas image & atlas flash`,html:`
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
</div>`,code:{title:`CLI Equivalent — inspect image, backup /data, and flash Raze`,tabs:[{lang:`bash`,label:`atlas image & atlas flash`,code:`# 1. Inspect an image manifest, board family, slot & digest without touching hardware:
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
restarting board into HeliOS... done (exit 0)`},{lang:`bash`,label:`Backup /data & Factory Rebuild (--fresh)`,code:`# 1. Back up /data (calibrations, mounts, pipelines, AI models) before a clean rebuild:
$ atlas flash --backup-data ./raze-backup-2026-03-14 --board 0123456789abcdef
copied 42 files from /data (label lemnos-data) -> ./raze-backup-2026-03-14
manifest written: ./raze-backup-2026-03-14/backup-manifest.json

# 2. Full factory rebuild of one board, whatever it runs now:
$ atlas flash --image helios-raze-2026.2.0.img.xz \\
  --device 0123456789abcdef --fresh`}]}},{id:`flash-exit-codes`,heading:`CLI Exit Status Codes & Fleet Provisioning`,html:`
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
</div>`}]},{id:`raze-ota-slots`,section:`hardware`,subgroup:`Raze`,title:`Over-the-Air (OTA) Updates & A/B Slots`,lead:`UI-first over-the-air updates over robot Ethernet — atomic inactive-slot writes, boot-attempt watchdog confirmation, 1-click rollback in Atlas System ▾ → Updates & Slots, and CLI equivalents.`,keywords:[`ota`,`slots`,`a/b`,`trial`,`rollback`,`watchdog`,`confirm`,`last-boot`,`trusted keys`,`atlas slots`,`atlas rollback`],sections:[{id:`slots-overview`,heading:`Updating & Switching Slots in Atlas UI (Step-by-Step)`,html:`
<p>Every Raze board maintains two complete immutable OS root partitions (<code>slot-a</code> and <code>slot-b</code>) plus a shared persistent <code>/data</code> partition. Installing an OTA update writes strictly into the <strong>inactive</strong> slot while your active slot keeps running untouched:</p>
<ol class="pd-steps">
  <li><strong>Open Updates &amp; Slots:</strong> Select your Raze under <strong>Boards &amp; Sensors</strong> in Atlas Desktop and open <strong>System ▾ → Updates &amp; Slots</strong> (you can also click <strong>Update</strong> in <strong>Overview</strong> Quick Actions or <strong>System ▾ → Maintenance → Flash &amp; Update</strong>).</li>
  <li><strong>Install Into the Inactive Slot:</strong> Click <strong>Install update</strong> and select your signed <code>helios-raze-*.img.xz</code> image. Atlas streams it over Orion (<code>:9200</code>) into the standby slot while verifying signature and digest automatically.</li>
  <li><strong>Trial Boot &amp; Confirm:</strong> Reboot into the newly written slot under hardware watchdog trial protection. Once healthy, click <strong>Confirm</strong> (or let automatic health-check confirmation promote it to <code>default</code>). All calibrations, mounts, and pipelines in <code>/data</code> carry over automatically.</li>
  <li><strong>Instant 1-Click Rollback:</strong> If anything looks off during pit testing, click <strong>Roll back</strong> (or <strong>Set as default</strong> on the known-good slot) in <strong>System ▾ → Updates &amp; Slots</strong> to return immediately.</li>
</ol>`,media:[{file:`demo-ota-slots.gif`,alt:`Open System menu Updates & Slots to inspect atomic A/B OS slots and open the OTA uploader`,caption:`Walkthrough — Open System ▾ → Updates & Slots to inspect active/standby A/B OS slots and launch the atomic OTA uploader.`,badge:`Walkthrough · A/B OTA Slots`},{file:`ui-slots-flash.webp`,alt:`Atlas Updates and A/B Slots screen`,caption:`Atlas System ▾ → Updates & Slots — active/standby slot health, OTA installation, trial confirmation, and 1-click rollback.`,badge:`Atlas UI`}],visual:{id:`otaRollback`,caption:`Figure 6 — Safe A/B OTA update with automatic hardware watchdog rollback on fault.`}},{id:`ab-state-machine`,heading:`How Atomic A/B Trial Boots & Watchdog Rollback Work`,html:`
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
</ol>`},{id:`slots-cli-verbatim`,heading:`CLI Equivalent: atlas slots, atlas last-boot & atlas rollback`,html:`<p>Every button in Atlas <strong>System ▾ → Updates &amp; Slots</strong> maps directly to these <code>atlas</code> CLI commands:</p>`,code:{title:`CLI Equivalent — list, install, trial, confirm, last-boot & rollback`,tabs:[{lang:`bash`,label:`Full OTA Update & Trial Confirm`,code:`# 1. Inspect currently installed slots, active/default flags, and retention policy:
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
confirmed slot-b as default`},{lang:`bash`,label:`atlas last-boot & atlas rollback`,code:`# Inspect why the board's previous boot ended (crucial after an automatic rollback or mid-match reset):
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
restarting into default slot slot-a (trial aborted)`}]}},{id:`rollback-loop-troubleshooting`,heading:`Pit Fault-Isolation: Failed Trial or Rollback Loop`,html:`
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
</div>`}]},{id:`raze-networking`,section:`hardware`,subgroup:`Raze`,title:`Networking, Static IPs & mDNS`,lead:`UI-first FRC competition static IP setup (10.TE.AM.x / 255.255.255.0), mDNS hostnames, FMS & robot firewall port tables, USB-NCM pit tethering, and master pit fault-isolation trees.`,keywords:[`networking`,`static ip`,`subnet`,`255.255.255.0`,`dhcp`,`mdns`,`usb-ncm`,`orion`,`9200`,`5800`,`5810`,`fms`,`firewall`,`ports`,`hostname`,`troubleshooting`],sections:[{id:`frc-static-ip-scheme`,heading:`Configure FRC Competition Static IPs in Atlas UI (10.TE.AM.x / 255.255.255.0)`,html:`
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
</ul>`},{id:`ports-and-ips`,heading:`Complete FMS & Robot Firewall Port Reference`,html:`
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
</div>`},{id:`fms-bandwidth-budget-and-check`,heading:`FMS 4 Mbps Radio Bandwidth Budget & CLI Fleet Check`,html:`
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
<p>In Atlas UI, open <strong>All Devices</strong> to confirm every camera shows <strong>Online</strong> with its expected static IP and confirmed OS slot. For scripted pre-match checks, use the CLI equivalent below:</p>`,code:{title:`CLI Equivalent — pre-match fleet network & slot verification script`,tabs:[{lang:`bash`,label:`Pit Fleet Health Check`,code:`# Verify static IP reachability, On-Board Web UI :5800, confirmed A/B slot, and clean last-boot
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
# last boot: boot 19 ran slot-a (recorded 2026-03-14T17:04:12Z); outcome: ok; reset: power-on`}]}},{id:`master-pit-fault-trees`,heading:`Master Competition Pit Fault-Isolation Trees`,html:`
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
</div>`}]}],n=[{id:`systemcore-setup`,section:`controllers`,title:`WPILib SystemCore Setup & HeliOS Installation`,lead:`FIRST / WPILib's 2027 robot controller — install Prometheus Orion/HeliOS services non-destructively via Atlas, use local /run/orion/orion.sock zero-copy SHM, verify package lifecycle, and monitor live vitals.`,keywords:[`systemcore`,`wpilib`,`2027`,`atlas controller`,`status`,`install`,`products`,`ipk`,`shm`,`orion.sock`,`zero-copy`,`can-fd`,`systemd`,`failover`],heroMedia:{file:`systemcore-hero.webp`,alt:`Official WPILib SystemCore robot controller 3D CAD render`,caption:`WPILib SystemCore (FIRST / WPILib's 2027 robot controller) — supported natively in Atlas with non-destructive .ipk package installation and zero-copy Orion SHM.`,badge:`WPILib Controller`},sections:[{id:`systemcore-install`,heading:`Install & Manage Prometheus Packages in Atlas UI (Non-Destructive)`,html:`
<div class="pd-callout info">
  <div class="pd-callout-title">Never Reflash SystemCore's Base OS</div>
  WPILib SystemCore is FIRST / WPILib's official 2027 robot controller — never overwrite its base OS image. Atlas installs, upgrades, and removes Prometheus Orion, Lemnos, and HeliOS services strictly as clean <code>.ipk</code> packages over SSH without touching WPILib's system partition or HAL.
</div>
<p>Atlas works cross-platform (Linux, Windows, macOS) using a built-in pure-Rust SSH bootstrapper (default user <code>systemcore</code>, default package <code>systemcore-config</code>). When installing a bundle, Atlas automatically sorts packages in strict dependency order (<code>orion</code> → <code>lemnos</code> → <code>lemnosd</code> → <code>lemnos-orion</code> → <code>systemcore-config</code> → <code>helios-ui</code> → <code>helios-api</code>), verifies SHA-256 digests, and activates services atomically:</p>
<ol class="pd-steps">
  <li><strong>Discover SystemCore in Atlas Desktop:</strong> Connect SystemCore to your robot Ethernet switch or laptop. Atlas automatically lists it under <strong>Controllers</strong> in the left sidebar and in <strong>All Devices</strong>.</li>
  <li><strong>Open the Controller Dashboard:</strong> Click your SystemCore under <strong>Controllers</strong> to inspect live reachability, installed Prometheus package version, Orion daemon readiness, and any Raze cameras currently attached behind SystemCore's gateway.</li>
  <li><strong>Install or Upgrade in One Click:</strong> Click <strong>Install Orion</strong> (or select your offline <code>.ipk</code> bundle folder) to install or upgrade cleanly. Existing calibrations, robot code, and NetworkTables settings remain untouched.</li>
  <li><strong>Manage Optional Add-On Products:</strong> Use the controller's package list to install, update, or click <strong>Remove</strong> / <strong>Remove Bundle</strong> cleanly without touching WPILib's base OS.</li>
  <li><strong>Bind Robot Code Automatically:</strong> Once installed, robot code built with <a href="#pdlib-install" data-nav-page="pdlib-install">PDLib (<code>PDLib-2027.json</code>)</a> automatically discovers <code>/run/orion/orion.sock</code> and upgrades to zero-copy local shared-memory rings with sub-millisecond latency.</li>
</ol>
<p>For scripted pit installs or headless SSH setups, use the <strong>CLI Equivalent</strong> commands below:</p>`,code:{title:`CLI Equivalent — atlas controller status, install, products & remove`,tabs:[{lang:`bash`,label:`CLI Transcript`,code:`# 1. Check SystemCore controller status before installation
$ atlas controller status 10.12.34.2
controller: 10.12.34.2
  package: not installed (or SSH unavailable)
  orion:   not reachable at orion+tcp://10.12.34.2:9200

# 2. Install full Prometheus Orion / HeliOS bundle directory (dependency-ordered)
$ atlas controller install 10.12.34.2 --package ./systemcore-pkgs/
installed orion 2027.1.0 on 10.12.34.2
installed lemnos 2027.1.0 on 10.12.34.2
installed lemnosd 2027.1.0 on 10.12.34.2
installed lemnos-orion 2027.1.0 on 10.12.34.2
installed systemcore-config 2027.1.0 on 10.12.34.2
installed helios-ui 2027.1.0 on 10.12.34.2
installed helios-api 2027.1.0 on 10.12.34.2

# 3. Verify live controller status, Orion node health, and attached boards
$ atlas controller status 10.12.34.2
controller: 10.12.34.2
  package: systemcore-config 2027.1.0
  orion:   node systemcore-1234 (running) gateway=ready
  resources: 6
  board: systemcore-1234/usb1-1.2 serial=0123456789abcdef
  board: systemcore-1234/usb1-1.4 serial=fedcba9876543210

# 4. Inspect optional signed product catalog offers & install one cleanly
$ atlas controller products 10.12.34.2 --catalog ./controller-catalog/
  systemcore-config (all, signed) — current 2027.1.0
  helios-stereo-bridge (aarch64, signed) — install 2027.1.0
  helios-diagnostics-kit (noarch, signed) — update 2027.0.4 -> 2027.1.0

$ atlas controller products 10.12.34.2 --catalog ./controller-catalog/ \\
    --install helios-stereo-bridge --require-signed
installed helios-stereo-bridge 2027.1.0 on 10.12.34.2

# 5. Clean removal (leaves WPILib OS & robot code completely untouched)
$ atlas controller remove 10.12.34.2 --package helios-stereo-bridge
removed helios-stereo-bridge from 10.12.34.2`},{lang:`json`,label:`Status --json Output`,code:`// $ atlas controller status 10.12.34.2 --json
{
  "host": "10.12.34.2",
  "orion": {
    "name": "systemcore-1234",
    "state": "running",
    "clock": "2027-03-14T15:42:11.084Z",
    "gateway": true,
    "boards": [
      {
        "port": "usb1-1.2",
        "serial": "0123456789abcdef",
        "models": ["raze"]
      }
    ],
    "resources": [
      { "name": "orion-gateway", "kind": "gateway", "state": "running" },
      { "name": "nt4-bridge", "kind": "bridge", "state": "running" },
      { "name": "system-vitals", "kind": "telemetry", "state": "running" }
    ]
  },
  "installed": {
    "name": "systemcore-config",
    "version": "2027.1.0"
  }
}`}]}},{id:`systemcore-lifecycle`,heading:`Package Lifecycle & Runtime Service Verification`,html:`
<p>Prometheus packages on SystemCore follow a strict separation between <strong>immutable vendor binaries</strong> and <strong>persistent user data</strong> (<code>/data/prometheus</code>). Upgrading or removing a package never wipes robot code, WPILib preferences, or camera mount files. You can confirm live service health directly on your SystemCore card under <strong>Controllers</strong> in Atlas Desktop:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>Service / Unit</th>
        <th>Endpoint / Socket</th>
        <th>Responsibility</th>
        <th>Expected Healthy State</th>
      </tr>
    </thead>
    <tbody>
      <tr>
        <td><code>oriond.service</code></td>
        <td><code>/run/orion/orion.sock</code> &amp; <code>:9200</code></td>
        <td>Local SHM broker, peer discovery, clock-offset tracking, and TCP routing</td>
        <td><code>active (running)</code>, socket mode <code>0660</code></td>
      </tr>
      <tr>
        <td><code>lemnosd.service</code></td>
        <td>Local Orion resource</td>
        <td>Controller thermal/voltage telemetry, CAN-FD bus vitals, and hardware watchdog hooks</td>
        <td><code>active (running)</code>, 0 bus faults</td>
      </tr>
      <tr>
        <td><code>orion-gateway.service</code></td>
        <td><code>:9210</code> (internal gateway)</td>
        <td>Exposes attached USB/Ethernet Raze boards &amp; Boot ROM flash ports to Atlas</td>
        <td><code>gateway=ready</code> in Atlas UI / CLI</td>
      </tr>
      <tr>
        <td><code>helios-api.service</code></td>
        <td><code>:5800</code> (Atlas Web UI / API)</td>
        <td>Serves on-controller diagnostics, fleet dashboard, and NT4 bridge health</td>
        <td>HTTP <code>200 OK</code> on <code>/api/health</code></td>
      </tr>
    </tbody>
  </table>
</div>
<ul>
  <li><strong>Robot Code Deploys (GradleRIO / RobotPy):</strong> Deploying new robot code restarts only the WPILib user program; <code>oriond</code> and <code>orion-gateway</code> stay running uninterrupted so Raze links and shared-memory buffers never drop.</li>
  <li><strong>WPILib SystemCore OS Updates:</strong> After a WPILib base image update clears third-party overlays, simply re-install the bundle in Atlas UI under <strong>Controllers → SystemCore</strong> (or re-run <code>atlas controller install</code>) — all configurations under <code>/data/prometheus</code> are picked up automatically.</li>
  <li><strong>Signature Enforcement:</strong> Pass <code>--require-signed</code> in CLI scripts to refuse any <code>.ipk</code> missing a valid detached <code>&lt;file&gt;.sig</code> sidecar before touching the controller.</li>
</ul>`,code:{title:`CLI Equivalent — verify live SystemCore services, sockets, and gateway health`,tabs:[{lang:`bash`,label:`Service Checks`,code:`# Verify all Prometheus units and local SHM socket on SystemCore
ssh systemcore@10.12.34.2 'systemctl is-active oriond lemnosd orion-gateway helios-api && ls -la /run/orion/orion.sock'
# active
# active
# active
# active
# srw-rw---- 1 root orion 0 Mar 14 15:40 /run/orion/orion.sock

# Check for zero failed background units (part of competition board-check)
ssh systemcore@10.12.34.2 'systemctl --failed --no-pager'

# Verify CLI health gate in CI / pit script (exit code 0 + gateway=true)
atlas controller status 10.12.34.2 --json | jq -e '.orion.gateway == true and .orion.state == "running"'`}]}},{id:`systemcore-shm-transport`,heading:`Zero-Copy Local Orion SHM vs Ethernet & USB Links`,html:`
<p>When your robot code runs directly on WPILib SystemCore alongside local Prometheus services (or USB cameras attached directly to SystemCore), <strong>Orion automatically selects POSIX shared-memory (SHM)</strong> via the Unix domain control socket <code>/run/orion/orion.sock</code> instead of serializing packets through the kernel TCP/IP stack.</p>
<h3>How Local SHM Ring Buffers Work</h3>
<ul>
  <li><strong>Control Plane + Data Plane Split:</strong> On startup, PDLib connects to <code>/run/orion/orion.sock</code> to negotiate topic descriptors and receive file descriptors (<code>SCM_RIGHTS</code> / <code>memfd</code>) for single-writer, multi-reader ring buffers.</li>
  <li><strong>Zero-Copy Frame &amp; Pose Sharing:</strong> Publishers write a <code>PoseEstimate</code>, IMU sample, or raw camera frame slab directly into the next ring slot and advance an atomic release sequence counter. Multiple subscribers (robot code, NT4 bridge, MCAP recorder) read the exact same physical memory pages simultaneously with zero kernel socket copies and zero heap allocations on the hot path.</li>
  <li><strong>Remote Camera Bridging:</strong> Remote Raze cameras on Ethernet arrive at SystemCore over <code>orion+tcp://</code> (port <code>:9200</code>), land once in SystemCore's local SHM ring, and fan out to robot code, Elastic/NT4, and Atlas logging without extra serialization hops.</li>
</ul>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>Transport Link</th>
        <th>Typical Endpoint</th>
        <th>Pose Latency (P50 / P99)</th>
        <th>Frame Copy Count</th>
        <th>Sustained Throughput</th>
        <th>Primary Role</th>
      </tr>
    </thead>
    <tbody>
      <tr>
        <td><strong>Local Orion SHM</strong></td>
        <td><code>/run/orion/orion.sock</code></td>
        <td><strong><code>0.04 / 0.12 ms</code></strong></td>
        <td><code>0</code> (shared pages)</td>
        <td>&gt; 4 GB/s (RAM speed)</td>
        <td>SystemCore robot code ↔ local Orion / USB Styx / NT4 bridge</td>
      </tr>
      <tr>
        <td><strong>Dedicated Robot Ethernet</strong></td>
        <td><code>orion+tcp://10.TE.AM.11:9200</code></td>
        <td><code>0.35 / 0.85 ms</code></td>
        <td><code>1</code> (NIC DMA → ring)</td>
        <td>100 Mbps (Raze) / Gigabit (SystemCore)</td>
        <td>Raze camera fleet ↔ SystemCore / roboRIO over robot switch</td>
      </tr>
      <tr>
        <td><strong>USB-C CDC/NCM Link</strong></td>
        <td><code>orion+tcp://172.31.x.x:9200</code></td>
        <td><code>0.65 / 1.80 ms</code></td>
        <td><code>1–2</code> (USB bulk URB)</td>
        <td>~320 Mbps (USB 2.0)</td>
        <td>Direct single-cable pit bench bring-up &amp; SystemCore USB camera tether</td>
      </tr>
      <tr>
        <td><strong>WPILib NetworkTables 4</strong></td>
        <td><code>10.TE.AM.2:5810</code></td>
        <td><code>1.50 / 4.50 ms</code></td>
        <td><code>2+</code> (MsgPack + TCP)</td>
        <td>Capped (&lt; 4 Mbps FMS)</td>
        <td>Limelight / PhotonVision interop &amp; Driver Station Elastic dashboard</td>
      </tr>
    </tbody>
  </table>
</div>
<h3>Failover &amp; Brownout Resilience</h3>
<div class="pd-callout ok">
  <div class="pd-callout-title">Deterministic Failover — Never Blocks the 20 ms Robot Loop</div>
  PDLib's background transport worker never gives up on a link and never stalls <code>robotPeriodic()</code>. If <code>/run/orion/orion.sock</code> restarts during a service upgrade, PDLib marks affected signals <code>STALE</code> → <code>DISCONNECTED</code>, retries with bounded exponential backoff (capped at 5–10 s), and can transparently fall back to <code>orion+tcp://127.0.0.1:9200</code> or a secondary Ethernet Raze peer. Because every slot carries a monotonic sequence number and hardware capture timestamp, robot pose estimation never consumes a duplicate or stale frame across reconnects.
</div>`}]},{id:`systemcore-fleet`,section:`controllers`,title:`Managing Camera Fleets Behind SystemCore`,lead:`Discover, monitor, update, and flash Raze cameras connected behind SystemCore's gateway using Atlas UI, atlas controller boards, atlas controller flash, and atlas tunnel.`,keywords:[`systemcore`,`fleet`,`gateway`,`tunnel`,`boards`,`flash`,`atlas controller`,`multi-camera`,`boot rom`,`poe`],sections:[{id:`gateway-and-tunnels`,heading:`Manage & Flash Attached Raze Boards Through SystemCore in Atlas UI`,html:`
<p>On competition robots where Raze cameras sit behind SystemCore on an internal Ethernet switch or USB hub, SystemCore runs an <strong>Orion Gateway</strong> so Atlas on your driver-station laptop can discover, calibrate, update, and recover Boot-ROM boards without pulling bellypans or rewiring cables:</p>
<ol class="pd-steps">
  <li><strong>Open SystemCore in Atlas UI:</strong> Select your SystemCore under <strong>Controllers</strong> in the left sidebar to see live CAN-FD bus health, input voltage rails, CPU thermals, and every Raze camera attached behind its gateway in one hierarchical tree.</li>
  <li><strong>Configure Running Cameras Directly:</strong> Click any attached Raze in the sidebar or controller list to open its full 5-tab Atlas workbench (<strong>Overview</strong>, <strong>Cameras &amp; Pipelines</strong>, <strong>Results</strong>, <strong>Calibration</strong>, and <strong>System ▾</strong> for <strong>Hardware</strong>, <strong>Network &amp; NT4</strong>, <strong>Files &amp; Models</strong>, <strong>Logs</strong>, <strong>Updates &amp; Slots</strong>, and <strong>Terminal</strong>).</li>
  <li><strong>Flash Boot-ROM Boards Remotely:</strong> Any Raze sitting in USB Boot mode behind SystemCore appears with a <strong>Flash</strong> button — select your signed <code>helios-raze-*.img.xz</code> image and Atlas streams and verifies it cleanly through SystemCore's gateway.</li>
</ol>
<p>For automated pit scripts or routed shop VLANs, use the <strong>CLI Equivalent</strong> commands below (<code>atlas controller flash</code> returns deterministic exit codes: <code>0</code> verified success, <code>1</code> transport/write failure, <code>2</code> invalid arguments, <code>3</code> zero or ambiguous boards requiring <code>--device &lt;port | serial&gt;</code>):</p>`,code:{title:`CLI Equivalent — list, flash, and tunnel boards behind SystemCore`,tabs:[{lang:`bash`,label:`Gateway CLI Transcript`,code:`# 1. List all boards in USB boot / recovery behind SystemCore's Orion gateway
$ atlas controller boards orion+tcp://10.12.34.2:9200
  systemcore-1234/usb1-1.2  serial=0123456789abcdef  models=raze
  systemcore-1234/usb1-1.4  serial=fedcba9876543210  models=raze

# 2. Flash a specific Raze board behind SystemCore by serial or USB port path
$ atlas controller flash orion+tcp://10.12.34.2:9200 \\
    --device 0123456789abcdef \\
    --image ./helios-raze-2027.1.0.img.xz \\
    --timeout 300
gateway: flashing systemcore-1234/usb1-1.2 via orion+tcp://10.12.34.2:9200 (./helios-raze-2027.1.0.img.xz)
push: 25% (118294528/473178112 B)
push: 50% (236589056/473178112 B)
push: 75% (354883584/473178112 B)
push: 100% (473178112/473178112 B)
flash: 20% writing image blocks
flash: 65% writing image blocks
flash: 95% verifying sha256 digest
flash: 100% verified
flash: succeeded (systemcore-1234/usb1-1.2)

# 3. Tunnel SystemCore's gateway to localhost for desktop tools & diagnostics
$ atlas tunnel orion+tcp://10.12.34.2:9210 --port 9210
$ atlas ls --gateway orion+tcp://127.0.0.1:9210
$ atlas doctor --gateway orion+tcp://127.0.0.1:9210`},{lang:`json`,label:`Boards --json Output`,code:`// $ atlas controller boards orion+tcp://10.12.34.2:9200 --json
{
  "boards": [
    {
      "gateway_addr": "orion+tcp://10.12.34.2:9200",
      "port": "usb1-1.2",
      "serial": "0123456789abcdef",
      "models": ["raze"]
    },
    {
      "gateway_addr": "orion+tcp://10.12.34.2:9200",
      "port": "usb1-1.4",
      "serial": "fedcba9876543210",
      "models": ["raze"]
    }
  ]
}`}]}},{id:`fleet-network-power`,heading:`Recommended Robot Switch, Static IP & Power Plan`,html:`
<p>For deterministic sub-5-second boot-to-tracking recovery on the FRC competition field, configure fixed static IPs in your team subnet (<code>10.TE.AM.x/24</code>, gateway <code>10.TE.AM.1</code>) under each board's <strong>System ▾ → Network &amp; NT4</strong> settings in Atlas UI:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>Device Role</th>
        <th>Static IP (Team <code>1234</code> Example)</th>
        <th>Hostname</th>
        <th>Power Feed</th>
        <th>Primary Data Transport</th>
      </tr>
    </thead>
    <tbody>
      <tr>
        <td><strong>FRC Radio</strong></td>
        <td><code>10.12.34.1</code></td>
        <td>—</td>
        <td>Robot radio power feed</td>
        <td>FMS VLAN uplink</td>
      </tr>
      <tr>
        <td><strong>WPILib SystemCore</strong></td>
        <td><code>10.12.34.2</code></td>
        <td><code>systemcore-1234</code></td>
        <td>Robot main power distribution</td>
        <td>Local SHM + Gigabit Ethernet + NT4 <code>:5810</code></td>
      </tr>
      <tr>
        <td><strong>Raze #1 (Front-Left)</strong></td>
        <td><code>10.12.34.11</code></td>
        <td><code>raze-fl</code></td>
        <td>Passive PoE and/or 2.5–36 V DC-in (diode-OR failover)</td>
        <td><code>orion+tcp://10.12.34.11:9200</code></td>
      </tr>
      <tr>
        <td><strong>Raze #2 (Front-Right)</strong></td>
        <td><code>10.12.34.12</code></td>
        <td><code>raze-fr</code></td>
        <td>Passive PoE and/or 2.5–36 V DC-in (diode-OR failover)</td>
        <td><code>orion+tcp://10.12.34.12:9200</code></td>
      </tr>
      <tr>
        <td><strong>Raze #3 (Rear / Scoring)</strong></td>
        <td><code>10.12.34.13</code></td>
        <td><code>raze-rear</code></td>
        <td>Passive PoE and/or 2.5–36 V DC-in (diode-OR failover)</td>
        <td><code>orion+tcp://10.12.34.13:9200</code></td>
      </tr>
      <tr>
        <td><strong>Limelight (Optional Mixed)</strong></td>
        <td><code>10.12.34.15</code></td>
        <td><code>limelight-front</code></td>
        <td>Robot DC power</td>
        <td>NT4 <code>:5810</code> + MJPEG <code>:5800</code></td>
      </tr>
    </tbody>
  </table>
</div>
<div class="pd-callout ok">
  <div class="pd-callout-title">3-Source Diode-OR Failover &amp; Multi-Camera Power</div>
  Prometheus Raze actively supports simultaneous 3-source power input (<strong>2.5 V – 36 V Buck-Boost DC-in [42 V absolute max] + Passive PoE + USB-C</strong>) with diode OR-ing for automatic seamless failover, plus reverse-polarity, ESD (all ports), back-feed, and over-current protection. Avoid bus-powering multiple Raze boards solely from a single unpowered USB hub behind SystemCore — feed competition cameras via <strong>Passive PoE</strong> and/or the bottom <code>2.5–36 V</code> DC terminal so every board holds <strong>≥ 5.0 V</strong> cleanly under load.
</div>`}]},{id:`roborio-integration`,section:`controllers`,title:`roboRIO Integration & Networking`,lead:`Connect Raze cameras to 2026 roboRIO 1 & 2 robots using PDLib-2026.json (linuxathena), orion+tcp://, NT4 bridging, FMS port compliance, and 4 Mbps radio bandwidth budgets.`,keywords:[`roborio`,`2026`,`linuxathena`,`PDLib-2026.json`,`nt4`,`fms`,`bandwidth`,`orion+tcp`,`firewall`,`ports`],sections:[{id:`roborio-setup`,heading:`Using Raze + PDLib on roboRIO (2026 Season)`,html:`
<p>On 2026 FRC robots running NI roboRIO 1 or roboRIO 2, Raze cameras connect directly to your robot Ethernet switch and stream binary 6-DOF pose and IMU topics to robot code over <code>orion+tcp://</code> (port <code>:9200</code>) while simultaneously publishing <code>/CameraPublisher</code> streams to NetworkTables 4 (<code>:5810</code>).</p>
<ol class="pd-steps">
  <li><strong>Install VendorDep:</strong> Drop <code>vendordeps/PDLib-2026.json</code> into your GradleRIO project. It bundles native <code>linuxathena</code> ARMv7 libraries for roboRIO alongside x86-64/ARM64 desktop simulation binaries.</li>
  <li><strong>Configure Team Number &amp; Static IP on Raze in Atlas UI:</strong> Select your Raze under <strong>Boards &amp; Sensors</strong> → open <strong>System ▾ → Network &amp; NT4</strong>, enter your FRC team number (e.g. <code>1234</code> → roboRIO NT4 server <code>10.12.34.2:5810</code>), and assign static IP <code>10.12.34.11</code>.</li>
  <li><strong>Construct Devices by Static IP or Hostname:</strong> In robot code, <code>new Raze("10.12.34.11")</code> (preferred for competition) or <code>new Raze("raze-front")</code> opens a non-blocking background Rust Orion client on port <code>:9200</code> with automatic reconnects across brownouts.</li>
  <li><strong>Feed Your Pose Estimator Deterministically:</strong> Call <code>poseSig.refresh()</code> inside <code>robotPeriodic()</code> (50 Hz) or your 250 Hz odometry notifier, guard with <code>isFresh(0.15)</code>, and pass the hardware capture timestamp directly to <code>SwerveDrivePoseEstimator.addVisionMeasurement()</code>.</li>
</ol>`,code:{title:`roboRIO 2026 non-blocking Raze pose fusion (Java & C++20)`,tabs:[{lang:`java`,label:`Java (GradleRIO)`,code:`import ca.pd.lib.PDLib;
import ca.pd.lib.PoseSignal;
import ca.pd.lib.Raze;
import ca.pd.lib.wpilib.PDGeometry;
import edu.wpi.first.math.VecBuilder;
import edu.wpi.first.math.estimator.SwerveDrivePoseEstimator;

public class VisionSubsystem {
  // Static IP avoids mDNS resolution delays after FMS field power cycles
  private final Raze frontRaze = new Raze("10.12.34.11");
  private final PoseSignal frontPose = frontRaze.pipeline("apriltag-live").pose();

  public void updateOdometry(SwerveDrivePoseEstimator estimator) {
    frontPose.refresh();
    if (!frontPose.isFresh(0.12)) {
      return; // Never feed stale frames into Kalman state
    }
    frontPose.getValue().ifPresent(est -> {
      if (est.tagCount() == 0 || est.ambiguity() > 0.25) return;
      double dist = est.avgTagDistanceMeters();
      double xyStd = 0.08 * dist * dist / Math.max(1, est.tagCount());
      double thetaStd = est.tagCount() >= 2 ? 0.12 : 999.0; // Trust gyro on single tag
      estimator.addVisionMeasurement(
          PDGeometry.toPose2d(est.robotPose()),
          est.timestampSeconds(),
          VecBuilder.fill(xyStd, xyStd, thetaStd));
    });
  }
}`},{lang:`cpp`,label:`C++20 (WPILib)`,code:`#include <pdlib/raze.hpp>
#include <pdlib/wpilib_geom.hpp>
#include <frc/estimator/SwerveDrivePoseEstimator.h>

class VisionSubsystem {
  pdlib::Raze m_front{"10.12.34.11"};
  pdlib::PoseSignal m_pose = m_front.pipeline("apriltag-live").pose();

 public:
  void UpdateOdometry(frc::SwerveDrivePoseEstimator<4>& estimator) {
    m_pose.Refresh();
    if (!m_pose.IsFresh(0.12_s)) return;
    if (auto est = m_pose.GetValue()) {
      if (est->tag_count == 0 || est->ambiguity > 0.25) return;
      double d = est->avg_tag_distance_m;
      double xy = 0.08 * d * d / std::max<int>(1, est->tag_count);
      double th = est->tag_count >= 2 ? 0.12 : 999.0;
      estimator.AddVisionMeasurement(
          pdlib::ToPose2d(est->robot_pose),
          units::second_t{est->timestamp_sec},
          {xy, xy, th});
    }
  }
};`}]}},{id:`roborio-network-ports`,heading:`FMS Port Compliance & 4 Mbps Radio Bandwidth Budget`,html:`
<p>The FRC Field Management System (FMS) firewall restricts traffic crossing the robot radio to ports <code>5800–5810</code> and enforces a hard <strong>4 Mbps</strong> radio bandwidth cap (upgraded to 7 Mbps on select 6 GHz fields, but always engineer for 4 Mbps worst-case). Prometheus separates internal robot-switch traffic from radio-facing streams cleanly:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>Port / Protocol</th>
        <th>Network Scope</th>
        <th>FMS Radio Legal?</th>
        <th>Typical Bandwidth</th>
        <th>Traffic Carried</th>
      </tr>
    </thead>
    <tbody>
      <tr>
        <td><code>TCP 9200</code> (Orion)</td>
        <td>Internal robot switch only (Raze ↔ roboRIO / SystemCore)</td>
        <td>Internal only (does not traverse radio)</td>
        <td><code>45–60 Kbps</code> / camera (poses + IMU)</td>
        <td>Binary 100 FPS poses, IMU telemetry, hot pipeline commands</td>
      </tr>
      <tr>
        <td><code>TCP 9210</code> (Gateway)</td>
        <td>Pit laptop / internal robot switch</td>
        <td>Pit / wired tether only</td>
        <td>Burst during flash / diagnostics</td>
        <td>Fleet discovery, remote Boot-ROM flashing, MCAP pull</td>
      </tr>
      <tr>
        <td><code>TCP 5810</code> (NT4)</td>
        <td>Robot ↔ Driver Station</td>
        <td><strong>Yes</strong> (WPILib standard)</td>
        <td><code>20–120 Kbps</code></td>
        <td>NetworkTables 4 telemetry, <code>/CameraPublisher</code> metadata, Limelight/PV interop</td>
      </tr>
      <tr>
        <td><code>TCP 5800</code> (Atlas Web / MJPEG)</td>
        <td>Robot ↔ Driver Station (Elastic / Glass)</td>
        <td><strong>Yes</strong> (FRC team-use 5800–5810)</td>
        <td><code>600–1,100 Kbps</code> (capped <code>640×480 @ 15 FPS</code>)</td>
        <td>Driver camera preview streams &amp; pit browser cockpit</td>
      </tr>
    </tbody>
  </table>
</div>
<div class="pd-callout warn">
  <div class="pd-callout-title">Protect Your FMS Radio Budget</div>
  Keep on-board Daedalus running at full <code>1280×800 @ 100–120 FPS</code> while capping driver dashboard MJPEG streams to <code>640×480 @ 15 FPS</code> (<code>?fps=15&amp;quality=60</code>). Two uncapped 720p MJPEG streams will saturate the FMS radio and trigger Driver Station packet loss — whereas four Raze cameras publishing Orion poses locally consume <strong>0 Kbps</strong> across the radio.
</div>`}]},{id:`usb-stereo-cameras`,section:`controllers`,title:`USB UVC & Side-by-Side Stereo Cameras`,lead:`Plug in hot-plug USB UVC monocular or hardware-synchronized side-by-side stereo cameras for secondary views, obstacle avoidance, and live metric 3D depth reconstruction.`,keywords:[`usb`,`uvc`,`stereo`,`side-by-side`,`sbs`,`yuyv`,`mjpg`,`baseline`,`rectification`,`sgbm`,`stereo-depth-live`,`stereo-mapping-3d-live`],sections:[{id:`usb-stereo-steps`,heading:`Hot-Plug Discovery, USB Bandwidth & Hardware Sync`,html:`
<p>Plug any UVC monocular camera or hardware-synchronized side-by-side (SBS) stereo camera (such as <code>2560×720</code> or <code>2560×800</code> double-width modules) into Raze's USB-A host port or a SystemCore USB port. Styx detects the V4L2 device automatically via udev with zero reboot and exposes every supported pixel format and frame rate in Atlas.</p>
<div class="pd-callout info">
  <div class="pd-callout-title">Why Hardware-Synchronized SBS Stereo Beats Two Loose USB Cameras</div>
  Two independent USB webcams expose frames on unsynchronized free-running clocks (up to ±8–16 ms skew). When an FRC swerve robot rotates at <code>360°/s</code>, even a <code>10 ms</code> inter-sensor skew shifts horizontal disparity by tens of pixels and destroys metric depth. A single hardware-synced side-by-side stereo module locks both shutters to the same microsecond pulse and packs Left+Right halves into one atomic USB frame.
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>Stereo Mode (Combined SBS)</th>
        <th>Per-Eye Resolution</th>
        <th>Pixel Format</th>
        <th>USB Wire Rate</th>
        <th>Minimum USB Bus</th>
        <th>Recommended FRC Use</th>
      </tr>
    </thead>
    <tbody>
      <tr>
        <td><code>640 × 240 @ 60 FPS</code></td>
        <td><code>320 × 240</code></td>
        <td><code>YUYV</code> or <code>Y8</code></td>
        <td><code>18.4 MB/s</code> (YUYV)</td>
        <td>USB 2.0 High-Speed</td>
        <td>163 FPS BM / 64 FPS SGBM fast intake &amp; obstacle depth on Raze</td>
      </tr>
      <tr>
        <td><code>1280 × 360 @ 60 FPS</code></td>
        <td><code>640 × 360</code></td>
        <td><code>MJPG</code> (or <code>Y8</code>)</td>
        <td><code>~12 MB/s</code> (MJPG)</td>
        <td>USB 2.0 High-Speed</td>
        <td>Dense mid-range 3D point cloud &amp; game-piece 3D centroiding</td>
      </tr>
      <tr>
        <td><code>2560 × 720 @ 60 FPS</code></td>
        <td><code>1280 × 720</code></td>
        <td><code>MJPG</code></td>
        <td><code>~26 MB/s</code> (MJPG)</td>
        <td>USB 2.0 (dedicated port)</td>
        <td>Long-range Hub/field structure mapping &amp; dual-eye AprilTags</td>
      </tr>
      <tr>
        <td><code>2560 × 800 @ 60 FPS</code></td>
        <td><code>1280 × 800</code></td>
        <td><code>YUYV</code> (uncompressed)</td>
        <td><code>245.8 MB/s</code></td>
        <td>USB 3.0 SuperSpeed</td>
        <td>Zero-compression calibration &amp; high-precision SystemCore stereo</td>
      </tr>
    </tbody>
  </table>
</div>
<ol class="pd-steps">
  <li>Open <strong>Board → Cameras &amp; Pipelines</strong>, select the discovered USB stereo camera, and pick the double-width SBS resolution, pixel format (<code>MJPG</code> on USB 2.0, <code>YUYV</code> on USB 3.0), and manual exposure (<code>≤ 3.0 ms</code>).</li>
  <li>Deploy <code>depth-live</code> (adaptive mono/stereo depth) or <code>mapping-3d-live</code> (3D feature map &amp; reconstruction). Depth is accurate near the centre on a wide lens; the picture is not rectified yet.</li>
  <li>Switch to <strong>Results</strong> and toggle the <strong>Depth</strong> and <strong>3D Map</strong> layers (or click <strong>Focus Map / Depth</strong>) to inspect live metric depth point clouds and the 2D Turbo depth preview in real time.</li>
</ol>`,visual:{id:`stereoSlam`,caption:`Figure 7 — Side-by-side stereo splitting and BM/SGBM disparity on the picture as it comes (not rectified yet) into 3D points.`}},{id:`usb-stereo-calibration`,heading:`Stereo Depth Accuracy & Pipeline Tuning`,html:`
<p>The board computes depth on the picture as it comes, so depth is accurate near the centre on a wide lens; the picture is not rectified yet.</p>
<p>Accurate metric stereo depth depends on calibrated stereo extrinsics (left-to-right rotation <code>R</code> and baseline translation <code>B</code>) so epipolar lines align within <strong>&lt; 0.5 px</strong> vertically. Depth error scales quadratically with range:</p>
<p><code>σ_Z = (Z² / (f · B)) · σ_d</code> — where <code>Z</code> is target distance (m), <code>f</code> is focal length (px), <code>B</code> is stereo baseline (m), and <code>σ_d</code> is sub-pixel disparity noise (~0.15–0.25 px).</p>
<ul>
  <li><strong>Choose Baseline for Your Range:</strong> A <code>60 mm</code> baseline excels from <code>0.35 m</code> to <code>3.5 m</code> (intake &amp; scoring alignment); a <code>120 mm</code> baseline halves depth error at <code>4–7 m</code> while raising minimum close-focus range.</li>
  <li><strong>Pick BM vs SGBM by Frame Budget:</strong> On bare-metal Raze (1T verified), <code>320×240</code> Stereo BM runs at <strong>163.3 FPS</strong> (<code>6.12 ms</code>) and SGBM at <strong>64.1 FPS</strong> (<code>15.61 ms</code>); <code>640×360</code> runs <strong>47.4 FPS</strong> (BM) and <strong>19.1 FPS</strong> (SGBM). Use BM for fast game-piece centroiding and SGBM when smooth obstacle surfaces matter.</li>
</ul>`,code:{title:`Side-by-side stereo split & SGBM metric depth pipeline parameters`,tabs:[{lang:`json`,label:`stereo-depth-live Params`,code:`{
  "styx.source": {
    "device": "/dev/v4l/by-id/usb-SyncStereo_2560x720-video-index0",
    "width": 1280,
    "height": 360,
    "fps": 60,
    "pixel_format": "MJPG",
    "auto_exposure": false,
    "exposure_us": 2500
  },
  "eidos:stereo.split_sbs": {
    "swap_eyes": false
  },
  "eidos:depth.stereo": {
    "algorithm": "sgbm",
    "num_disparities": 64,
    "block_size": 5,
    "uniqueness_ratio": 10,
    "speckle_window_size": 80,
    "min_depth_m": 0.30,
    "max_depth_m": 5.50
  }
}`}]}}]},{id:`prometheus-photonvision`,section:`controllers`,title:`Prometheus PhotonVision (Our Fork)`,lead:`Our maintained Prometheus Dynamics fork of PhotonVision — native Atlas/Orion management, A/B slot switching on Raze & SystemCore, hardware-accelerated Styx capture, shared calibrations & mounts, and full NT4 compatibility.`,keywords:[`prometheus photonvision`,`photonvision`,`fork`,`slots`,`styx`,`orion`,`atlas`,`nt4`,`migration`,`daedalus`,`calibration`,`led ring`,`elastic`],sections:[{id:`fork-differences`,heading:`How Prometheus PhotonVision Differs from Stock Upstream PhotonVision`,html:`
<p><strong>Prometheus PhotonVision</strong> (available as an official 1-click Add-on, <strong><code>PhotonVision 2027.0.0-alpha-2.15</code></strong>, via Atlas <strong>Add-ons → Install</strong> from remote GitHub release check or local <code>.addon</code> upload) is Prometheus Dynamics' maintained fork of PhotonVision engineered specifically to run natively on Raze and SystemCore with zero driver hacks, while remaining 100% wire-compatible with upstream WPILib <code>PhotonCamera</code> and <code>PhotonPoseEstimator</code> robot code:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Capability</th><th>Stock Upstream PhotonVision</th><th>Prometheus PhotonVision (Our Fork)</th></tr></thead>
    <tbody>
      <tr><td><strong>Atlas &amp; Orion Discovery</strong></td><td>Manual browser IP / mDNS (<code>:5800</code>) only</td><td>Native Orion agent — appears automatically in Atlas's fleet tree with live thermals, supply voltage, logs, and 1-click diagnostics.</td></tr>
      <tr><td><strong>Camera Capture Pipeline</strong></td><td>Generic V4L2 / libcamera wrappers with variable queue buffering</td><td><strong>Hardware-accelerated Styx capture</strong> — zero-copy global-shutter frames, deterministic hardware capture timestamps, and rock-solid manual exposure/gain lock.</td></tr>
      <tr><td><strong>A/B Slot Switching</strong></td><td>Full eMMC/SD reflash required to switch stacks</td><td>Install native <strong>HeliOS / Daedalus</strong> in Slot A and <strong>Prometheus PhotonVision</strong> in Slot B; switch slots in seconds with hardware watchdog auto-rollback.</td></tr>
      <tr><td><strong>Shared <code>/data</code> Calibrations</strong></td><td>Isolated SQLite / JSON config folder</td><td>Shares OpenCV intrinsic calibrations &amp; WPILib FLU camera mounts seamlessly across slot switches — calibrate once in Atlas, use in both stacks.</td></tr>
      <tr><td><strong>Raze 16-LED Ring</strong></td><td>No hardware ring integration</td><td>Full Lemnos 5-layer priority stack (status codes, Locate blink, and thermally safe illumination brightness ceiling).</td></tr>
      <tr><td><strong>Elastic &amp; HeliOS Fusion</strong></td><td>Standard NT4 publishing only</td><td>Publishes clean <code>/CameraPublisher</code> streams AND feeds directly into <code>helios.nt4_photonvision_source</code> for mixed-fleet fusion with native Raze nodes.</td></tr>
    </tbody>
  </table>
</div>
<h3>Hardware-Accelerated Styx Capture Under the Hood</h3>
<p>In stock PhotonVision, frames pass through generic user-space capture queues where software timestamps can drift by <code>4–12 ms</code> under CPU load. In Prometheus PhotonVision, Styx owns the physical sensor directly, timestamps every global-shutter frame at hardware start-of-exposure, performs hardware-accelerated format conversion, and hands frames to PhotonVision with sub-millisecond capture-to-pipeline handoff. Your existing <code>PhotonPoseEstimator</code> immediately benefits from tighter latency compensation without changing a line of robot code.</p>`},{id:`photonvision-nt4-compat`,heading:`NT4 Schema Compatibility & Step-by-Step Migration Checklist`,html:`
<p>Prometheus PhotonVision preserves the exact NetworkTables 4 topic schema expected by <code>photonlib</code> (Java, C++, and Python):</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>NT4 Topic Path</th>
        <th>Type</th>
        <th>Compatibility Guarantee</th>
      </tr>
    </thead>
    <tbody>
      <tr>
        <td><code>/photonvision/&lt;cam&gt;/rawBytes</code></td>
        <td><code>raw</code> (PhotonPipelineResult packet)</td>
        <td>Bit-identical serialization for <code>PhotonCamera.getAllUnreadResults()</code></td>
      </tr>
      <tr>
        <td><code>/photonvision/&lt;cam&gt;/latencyMillis</code></td>
        <td><code>double</code></td>
        <td>Hardware-anchored Styx capture + pipeline latency (ms)</td>
      </tr>
      <tr>
        <td><code>/photonvision/&lt;cam&gt;/hasTarget</code>, <code>targetYaw</code>, <code>targetPitch</code></td>
        <td><code>boolean</code> / <code>double</code></td>
        <td>Identical scalar topics for Elastic widgets &amp; legacy aiming commands</td>
      </tr>
      <tr>
        <td><code>/photonvision/&lt;cam&gt;/robotToCamera</code> &amp; <code>cameraIntrinsics</code></td>
        <td><code>double[]</code></td>
        <td>Synced automatically from shared <code>/data</code> FLU mounts &amp; ChArUco JSON</td>
      </tr>
      <tr>
        <td><code>/CameraPublisher/&lt;cam&gt;/streams</code></td>
        <td><code>string[]</code></td>
        <td>Instant drag-and-drop into Elastic &amp; Shuffleboard</td>
      </tr>
    </tbody>
  </table>
</div>
<h3>Migration Checklist: Stock PhotonVision → Prometheus PhotonVision Fork</h3>
<ol class="pd-steps">
  <li><strong>Export Existing Intrinsics (Optional):</strong> If moving from an older camera, you can archive your old calibration JSON, though calibrating Raze fresh in Atlas (target RMS <code>&lt; 0.35 px</code>) is strongly recommended for the new optics.</li>
  <li><strong>Flash Prometheus PhotonVision into Slot B in Atlas UI:</strong> Keep native HeliOS/Daedalus in Slot A, open your Raze under <strong>Boards &amp; Sensors</strong> → <strong>System ▾ → Updates &amp; Slots</strong> → click <strong>Install update</strong> to install the Prometheus PhotonVision image into Slot B (CLI equivalent: <code>atlas slots ... install</code> or <code>atlas flash</code>).</li>
  <li><strong>Match Camera Nickname &amp; Team Number:</strong> Open <strong>System ▾ → Network &amp; NT4</strong> in Atlas, set your exact FRC team number, and verify the camera nickname matches the string passed to <code>new PhotonCamera("front-cam")</code> in your robot code.</li>
  <li><strong>Verify Styx Exposure Lock:</strong> Confirm manual exposure is locked at <code>1200–2000 µs</code> with zero motion blur while spinning an AprilTag across the frame.</li>
  <li><strong>Validate in Robot Code:</strong> Deploy existing <code>PhotonLib</code> robot code with zero code edits; verify <code>getAllUnreadResults()</code> populates smoothly and <code>latencyMillis</code> drops tightly compared to legacy V4L2 setups.</li>
</ol>`},{id:`daedalus-vs-photonvision`,heading:`When to Use Native Daedalus / HeliOS vs Prometheus PhotonVision Fork`,html:`
<p>Because Raze supports instant A/B slot switching with shared <code>/data</code> calibrations and mounts, you do not have to gamble on one stack before a regional. Use this engineering decision matrix to pick the right runtime for your team:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>Requirement / Priority</th>
        <th>Choose Native HeliOS / Daedalus + PDLib</th>
        <th>Choose Prometheus PhotonVision Fork</th>
      </tr>
    </thead>
    <tbody>
      <tr>
        <td><strong>Maximum AprilTag Throughput &amp; Tail Latency</strong></td>
        <td><strong>Winner:</strong> Eidos finds the tags and their 6-DOF pose in <code>1.24 ms AVG</code> (<code>3.41 ms P99</code>) per <code>1280×800</code> frame on one Raze core, 39× faster than AprilTag 3.4.5 with pose on the same board (Vision Benchmarks).</td>
        <td>Great for standard 50–90 FPS FRC pipelines; higher JVM/GC tail jitter than zero-alloc Rust Daedalus.</td>
      </tr>
      <tr>
        <td><strong>Existing <code>PhotonPoseEstimator</code> Robot Code</strong></td>
        <td>Requires swapping to PDLib (<code>PoseSignal</code>) or ingesting over NT4.</td>
        <td><strong>Winner:</strong> Zero robot code edits — drop-in <code>PhotonCamera</code> compatibility on day one.</td>
      </tr>
      <tr>
        <td><strong>Custom CV Graphs, Stereo 3D &amp; 104 FPS NEON ML</strong></td>
        <td><strong>Winner:</strong> Full visual Eidos node graph (HSV, morphology, SGBM stereo, SLAM, <code>104.0 FPS</code> 4×4 NEON ML, multi-source pose fusion).</td>
        <td>Focused on standard AprilTag, reflective, and colored-shape pipelines.</td>
      </tr>
      <tr>
        <td><strong>Zero-Copy SystemCore Local SHM</strong></td>
        <td><strong>Winner:</strong> Sub-<code>0.12 ms</code> P99 local SHM rings via <code>/run/orion/orion.sock</code>.</td>
        <td>Publishes via NetworkTables 4 (<code>:5810</code>).</td>
      </tr>
      <tr>
        <td><strong>Recommended Hybrid Strategy</strong></td>
        <td colspan="2">Run <strong>Prometheus PhotonVision</strong> in Slot B during early-season drivetrain bring-up if your team already knows PhotonLib, then switch to <strong>HeliOS / Daedalus</strong> in Slot A once your PDLib subsystem is verified — with 1-click fallback to Slot B at any time.</td>
      </tr>
    </tbody>
  </table>
</div>`}]},{id:`limelight-interop`,section:`controllers`,title:`Connecting a Limelight to HeliOS`,lead:`Ingest Limelight NT4 MegaTag / MegaTag2 poses via helios.nt4_limelight_source, pull :5800 MJPEG video via styx.mjpeg_source, compensate NT4 latency, and fuse Limelight + Raze + IMU into one unified robot pose.`,keywords:[`limelight`,`megatag`,`megatag2`,`botpose_wpiblue`,`botpose_orb_wpiblue`,`robot_orientation_set`,`mjpeg_source`,`nt4_limelight_source`,`latency`,`fusion`],sections:[{id:`limelight-setup-steps`,heading:`NT4 MegaTag / MegaTag2 Schema Ingestion`,html:`
<p>Teams transitioning to Prometheus Raze do not need to throw away existing Limelight 3/3G/4 hardware — or can install the official <strong>Limelight Compatibility Add-on (<code>1.0.0</code>)</strong> directly from Atlas <strong>Add-ons → Install</strong> (1-click remote release check or local <code>.addon</code> file) to expose full Limelight-compatible NT4 tables directly from Raze. HeliOS also natively ingests external Limelight NetworkTables 4 MegaTag (<code>botpose_wpiblue</code>) and MegaTag2 (<code>botpose_orb_wpiblue</code>) arrays directly into <code>eidos:localization.multi_pose_fuse</code> alongside Raze cameras and Orion IMU streams.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>NT4 Array Index</th>
        <th>Field Name</th>
        <th>Units</th>
        <th>How <code>helios.nt4_limelight_source</code> Uses It</th>
      </tr>
    </thead>
    <tbody>
      <tr>
        <td><code>[0..2]</code></td>
        <td><code>x, y, z</code></td>
        <td>Meters (WPILib Blue origin)</td>
        <td>Converted directly into SI FLU field translation (no manual origin offset needed)</td>
      </tr>
      <tr>
        <td><code>[3..5]</code></td>
        <td><code>roll, pitch, yaw</code></td>
        <td>Degrees</td>
        <td>Converted to radians → unit quaternion in WPILib FLU frame</td>
      </tr>
      <tr>
        <td><code>[6]</code></td>
        <td><code>totalLatencyMs</code></td>
        <td>Milliseconds</td>
        <td>Subtracted from NT4 server timestamp: <code>t_cap = t_nt4 - totalLatencyMs / 1000.0</code></td>
      </tr>
      <tr>
        <td><code>[7]</code></td>
        <td><code>tagCount</code></td>
        <td>Integer</td>
        <td>Checked against <code>min_tags</code> and used to scale pose covariance</td>
      </tr>
      <tr>
        <td><code>[8..10]</code></td>
        <td><code>tagSpan</code>, <code>avgTagDist</code>, <code>avgTagArea</code></td>
        <td>Meters / % frame</td>
        <td>Feeds distance-squared uncertainty model and far single-tag rejection gate</td>
      </tr>
      <tr>
        <td><code>[11 + 7k ..]</code></td>
        <td>Per-tag fiducial stride (<code>id, txnc, tync, ta, distCam, distRobot, ambiguity</code>)</td>
        <td>Mixed SI / norm</td>
        <td>Enforces <code>max_ambiguity</code> per observed tag and exposes live sightlines in Atlas 3D</td>
      </tr>
    </tbody>
  </table>
</div>
<ol class="pd-steps">
  <li><strong>Point Every Device at One NT4 Broker:</strong> Confirm your Limelight and all Raze cameras point to your robot controller's NT4 server (<code>10.TE.AM.2:5810</code>).</li>
  <li><strong>Configure Limelight Camera Pose in Limelight UI:</strong> Enter the Limelight's physical mount offset in its web UI (<code>:5801</code>) and verify its AprilTag field map matches the current FRC season layout.</li>
  <li><strong>Add <code>helios.nt4_limelight_source</code> in Atlas Pipelines:</strong> Drop <code>helios.nt4_limelight_source</code> onto the Daedalus graph, set <code>table = "limelight-front"</code>, select <code>botpose_orb_wpiblue</code> (MegaTag2) or <code>botpose_wpiblue</code> (MegaTag1), and configure <code>min_tags</code> and <code>max_ambiguity</code>.</li>
  <li><strong>Optional — Pull Raw MJPEG Video into Eidos:</strong> Drop <code>styx.mjpeg_source</code> pointed at <code>http://limelight-front.local:5800</code> if you want Raze or SystemCore to run custom Eidos CV or ML operators on Limelight's stream.</li>
  <li><strong>Wire into Multi-Pose Fusion:</strong> Connect your native Raze pose, <code>helios.nt4_limelight_source</code>, and <code>helios.orion_imu_source</code> into <code>eidos:localization.multi_pose_fuse</code> for one unified, outlier-rejected robot pose.</li>
</ol>`},{id:`limelight-latency-megatag2`,heading:`MegaTag2 Gyro Feeding, Latency Compensation & Rejection Gates`,html:`
<div class="pd-callout warn">
  <div class="pd-callout-title">Mandatory for MegaTag2: Publish <code>robot_orientation_set</code> Every Loop</div>
  MegaTag2 (<code>botpose_orb_wpiblue</code>) constrains the PnP solver using your robot's fused gyro heading. You <strong>must</strong> publish <code>[yawDeg, yawRateDegPerSec, pitchDeg, pitchRate, rollDeg, rollRate]</code> to <code>/&lt;table&gt;/robot_orientation_set</code> at ≥ 50 Hz AND reject MegaTag2 poses whenever robot angular velocity exceeds <code>720 deg/s</code> (fast spin causes NT4 gyro-to-shutter skew).
</div>
<ul>
  <li><strong>Latency Compensation:</strong> HeliOS reads the NT4 atomic entry timestamp (synchronized to the robot controller's FPGA clock), subtracts <code>totalLatencyMs</code> (capture + pipeline + NT4 flush), and stamps the resulting <code>Pose</code> in the exact same timebase as Raze's Orion poses.</li>
  <li><strong>Dynamic Covariance Scaling:</strong> Never feed Limelight single-tag detections with fixed low standard deviations at 4.5 m. Scale <code>xyStdDev</code> quadratically with <code>avgTagDist</code> and set <code>thetaStdDev = 999.0 rad</code> on MegaTag2 (since MegaTag2 already depends on your gyro yaw — feeding its yaw back into your gyro creates a positive-feedback drift loop!).</li>
</ul>`,code:{title:`Limelight NT4 pipeline configuration & MegaTag2 gyro orientation feed`,tabs:[{lang:`json`,label:`Pipeline Params`,code:`{
  "helios.nt4_limelight_source": {
    "table": "limelight-front",
    "pose_key": "botpose_orb_wpiblue",
    "min_tags": 1,
    "max_ambiguity": 0.25,
    "max_avg_distance_m": 4.5,
    "max_angular_vel_deg_s": 720.0,
    "latency_offset_ms": 0.0
  },
  "styx.mjpeg_source": {
    "url": "http://10.12.34.15:5800",
    "max_fps": 30,
    "timeout_ms": 2000
  },
  "eidos:localization.multi_pose_fuse": {
    "mahalanobis_gate": 3.5,
    "max_pose_age_ms": 120,
    "trust_external_yaw_single_tag": false
  }
}`},{lang:`java`,label:`Java MegaTag2 Feed`,code:`import edu.wpi.first.networktables.DoubleArrayPublisher;
import edu.wpi.first.networktables.NetworkTableInstance;

// Publish robot yaw + yaw rate to Limelight every 20 ms cycle BEFORE reading MegaTag2
DoubleArrayPublisher orientPub = NetworkTableInstance.getDefault()
    .getTable("limelight-front")
    .getDoubleArrayTopic("robot_orientation_set")
    .publish();

public void publishOrientationForMegaTag2(double yawDeg, double yawRateDegPerSec) {
  orientPub.set(new double[] { yawDeg, yawRateDegPerSec, 0.0, 0.0, 0.0, 0.0 });
  // Flush immediately so Limelight locks the freshest gyro sample before next exposure
  NetworkTableInstance.getDefault().flush();
}`}]}}]},{id:`mixed-fleet-architecture`,section:`controllers`,title:`Multi-Camera & Mixed-Fleet Architecture`,lead:`Engineer 360° zero-blind-spot FRC localization rigs combining 2–4 Raze cameras, SystemCore, USB stereo depth, Prometheus PhotonVision, and Limelight with tight clock sync and multi-camera extrinsic verification.`,keywords:[`multi-camera`,`mixed fleet`,`fusion`,`multi_pose_fuse`,`360`,`rig`,`topology`,`clock sync`,`clock offset`,`extrinsic`,`pit checklist`],sections:[{id:`mixed-fleet-topology`,heading:`Distributed Pose Fusion & 2–4 Camera Rig Topologies`,html:`
<p>On a multi-camera competition robot, let every coprocessor run AprilTag or stereo processing locally at full sensor frame rate (100–120 FPS on Raze). Then choose one of two clean fusion patterns:</p>
<ul>
  <li><strong>Pattern A — Robot-Side PDLib Fusion (Recommended for 2–4 Raze):</strong> Each Raze streams timestamped <code>PoseSignal</code> updates over Orion (or local SHM on SystemCore) directly into your robot's WPILib <code>SwerveDrivePoseEstimator</code>. Every camera contributes independent Mahalanobis-gated measurements with zero single point of failure — if one camera cable is sheared during a match, the remaining cameras continue localizing seamlessly.</li>
  <li><strong>Pattern B — Centralized On-Board <code>multi_pose_fuse</code> (Recommended for Mixed Fleets):</strong> When combining Raze + Limelight + Prometheus PhotonVision + Orion IMU, run <code>eidos:localization.multi_pose_fuse</code> on SystemCore or your primary Raze to align all external NT4 sources, reject cross-camera outliers, and emit one clean fused <code>PoseSignal</code> to robot code and Atlas 3D Field Space.</li>
</ul>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>Rig Tier</th>
        <th>Camera Placement (WPILib FLU)</th>
        <th>Coverage Profile</th>
        <th>Best Fit</th>
      </tr>
    </thead>
    <tbody>
      <tr>
        <td><strong>2-Camera Standard</strong></td>
        <td>Front-Left (<code>yaw = +25°</code>, <code>pitch = -18°</code>) + Front-Right (<code>yaw = -25°</code>, <code>pitch = -18°</code>)</td>
        <td>~180° forward overlapping multi-tag stereo baseline</td>
        <td>Fast front-scoring / Hub alignment robots</td>
      </tr>
      <tr>
        <td><strong>3-Camera All-Around</strong></td>
        <td>Front-Left (<code>+30°</code>) + Front-Right (<code>-30°</code>) + Rear Center (<code>180°</code>, <code>pitch = -20°</code>)</td>
        <td>Near-360° AprilTag lock during both intake and scoring</td>
        <td>Most competitive 2026–2027 FRC swerve drivetrains</td>
      </tr>
      <tr>
        <td><strong>4-Camera Full Fleet + Stereo/ML</strong></td>
        <td>4× Raze corners (<code>±35°</code>, <code>±145°</code>) OR 3× AprilTag Raze + 1× USB SBS Stereo / ML intake cam</td>
        <td>Zero blind spots + live 3D game-piece / obstacle mapping</td>
        <td>Autonomous multi-piece cycles &amp; dynamic path replanning</td>
      </tr>
    </tbody>
  </table>
</div>`,visual:{id:`multiSourceFusion`,caption:`Figure 8 — Multi-camera Raze + USB Stereo + Limelight + Prometheus PhotonVision + Orion IMU time-synchronized fusion topology.`}},{id:`mixed-fleet-sync-calibration`,heading:`Clock Offset Estimation, NT4 Latency Alignment & Multi-Camera Extrinsics`,html:`
<p>At <code>4.5 m/s</code> swerve translation speed, a <code>20 ms</code> clock synchronization error introduces <strong><code>9.0 cm</code> of pose smear</strong> — larger than the tolerance required to score reliably on FRC targets. Accurate multi-camera fusion requires aligning both <strong>time</strong> and <strong>space</strong>:</p>
<h3>1. Clock Offset Estimation Across Heterogeneous Sources</h3>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>Source Type</th>
        <th>Time Synchronization Mechanism</th>
        <th>Residual Clock Uncertainty</th>
        <th>Timestamp Equation</th>
      </tr>
    </thead>
    <tbody>
      <tr>
        <td><strong>SystemCore Local SHM</strong></td>
        <td>Shared kernel <code>CLOCK_MONOTONIC</code></td>
        <td><code>&lt; 0.05 ms</code></td>
        <td><code>t_robot = t_shutter_mono</code></td>
      </tr>
      <tr>
        <td><strong>Raze over Orion Ethernet</strong></td>
        <td>Continuous Orion RTT/offset filter (sliding minimum half-RTT window)</td>
        <td><code>&lt; 0.4 ms</code></td>
        <td><code>t_robot = t_shutter + Δt_orion_offset</code></td>
      </tr>
      <tr>
        <td><strong>Limelight / PhotonVision over NT4</strong></td>
        <td>NT4 server-time ping/pong offset minus reported pipeline latency</td>
        <td><code>1.0–3.5 ms</code></td>
        <td><code>t_robot = t_nt4_rx - (totalLatencyMs / 1000.0)</code></td>
      </tr>
    </tbody>
  </table>
</div>
<h3>2. Multi-Camera Extrinsic Calibration &amp; Agreement Validation</h3>
<ol class="pd-steps">
  <li><strong>Start From CAD Nominals (WPILib FLU):</strong> Enter each camera's CAD <code>(tx, ty, tz, roll, pitch, yaw)</code> in meters and degrees under <em>Board → Calibration → Mount</em>. Double-check upward tilt is <strong>negative pitch</strong>.</li>
  <li><strong>Calibrate Every Lens Individually:</strong> Verify ChArUco reprojection RMS is <strong>&lt; 0.35 px</strong> on every camera before tuning mounts — bad intrinsics masquerade as extrinsic yaw drift at field range.</li>
  <li><strong>Run 1-Click Mount Solve per Camera:</strong> Place the robot at a measured reference pose facing known field AprilTags and refine each camera's 6-DOF extrinsic mount in Atlas.</li>
  <li><strong>Verify Inter-Camera Pose Residual:</strong> Position the robot where two cameras observe overlapping tags simultaneously (e.g., Front-Left and Front-Right) and open <strong>Localization → Field Space</strong>. Target <strong>&lt; 2.0 cm</strong> translation agreement and <strong>&lt; 0.8°</strong> yaw agreement between any pair of cameras while stationary and while driving slowly.</li>
</ol>`,code:{title:`Multi-camera PDLib + Limelight/PV unified WPILib pose estimator loop`,tabs:[{lang:`java`,label:`Java Multi-Cam Fusion`,code:`import ca.pd.lib.PDLib;
import ca.pd.lib.PoseSignal;
import ca.pd.lib.Raze;
import ca.pd.lib.wpilib.PDGeometry;
import edu.wpi.first.math.VecBuilder;
import edu.wpi.first.math.estimator.SwerveDrivePoseEstimator;
import java.util.List;

public class MultiCamLocalization {
  private final List<PoseSignal> signals = List.of(
      new Raze("10.12.34.11").pipeline("apriltag-live").pose(), // Front-Left
      new Raze("10.12.34.12").pipeline("apriltag-live").pose(), // Front-Right
      new Raze("10.12.34.13").pipeline("apriltag-live").pose()  // Rear-Center
  );

  public void periodic(SwerveDrivePoseEstimator estimator, double gyroRateDegPerSec) {
    // Refresh all signals atomically in one non-blocking sweep
    PDLib.refreshAll(signals.toArray(PoseSignal[]::new));

    for (PoseSignal sig : signals) {
      if (!sig.isFresh(0.12)) continue;
      sig.getValue().ifPresent(est -> {
        if (est.tagCount() == 0) return;
        if (est.tagCount() == 1 && (est.ambiguity() > 0.20 || est.avgTagDistanceMeters() > 3.8)) {
          return; // Reject ambiguous far single-tag snaps
        }
        // Inflate covariance when spinning rapidly to absorb residual clock skew
        double spinFactor = 1.0 + Math.abs(gyroRateDegPerSec) / 360.0;
        double d = est.avgTagDistanceMeters();
        double xyStd = (0.06 * d * d / est.tagCount()) * spinFactor;
        double thetaStd = est.tagCount() >= 2 ? (0.10 * spinFactor) : 999.0;

        estimator.addVisionMeasurement(
            PDGeometry.toPose2d(est.robotPose()),
            est.timestampSeconds(),
            VecBuilder.fill(xyStd, xyStd, thetaStd));
      });
    }
  }
}`}]}},{id:`mixed-fleet-pit-checklist`,heading:`Competition Pit & Pre-Match Multi-Controller Checklist`,html:`
<p>Run this 3-minute verification sequence in the pit before inspection and before playoffs — every item catches a real failure mode seen on FRC fields:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>Check</th>
        <th>Verification Command / Atlas View</th>
        <th>Pass Criteria</th>
      </tr>
    </thead>
    <tbody>
      <tr>
        <td><strong>1. SystemCore Packages &amp; Gateway</strong></td>
        <td>Atlas <em>Controllers → SystemCore</em> (CLI: <code>atlas controller status 10.TE.AM.2</code>)</td>
        <td><code>state=running</code>, <code>gateway=ready</code>, 0 failed systemd units</td>
      </tr>
      <tr>
        <td><strong>2. Static IP &amp; Power Rails</strong></td>
        <td>Atlas <em>All Devices</em> &amp; Board <em>Overview / Hardware</em></td>
        <td>All cameras on static <code>10.TE.AM.11–14</code>; supply <strong>≥ 5.0 V</strong> under load</td>
      </tr>
      <tr>
        <td><strong>3. Global-Shutter Exposure Lock</strong></td>
        <td>Atlas <em>Cameras</em> on every Raze / USB stereo</td>
        <td>Auto-Exposure <strong>OFF</strong>, exposure <code>1.2–2.0 ms</code>, crisp tag edges under fast motion</td>
      </tr>
      <tr>
        <td><strong>4. Intrinsics &amp; Cross-Cam Agreement</strong></td>
        <td>Atlas <em>Localization → Camera POV &amp; Field Space</em></td>
        <td>RMS <code>&lt; 0.35 px</code>; 3D tag overlay locks dead-on; inter-camera residual <code>&lt; 2.0 cm</code> / <code>&lt; 0.8°</code></td>
      </tr>
      <tr>
        <td><strong>5. External NT4 Sources (Limelight / PV)</strong></td>
        <td>Elastic + Atlas <em>Pipelines</em> live port watch</td>
        <td><code>robot_orientation_set</code> updating ≥ 50 Hz; latency compensation verified while spinning</td>
      </tr>
      <tr>
        <td><strong>6. FMS Radio Bandwidth Cap</strong></td>
        <td>Driver Station Network Diagnostics</td>
        <td>Dashboard MJPEG capped at <code>640×480 @ 15 FPS</code>; total radio traffic <code>&lt; 2.5 Mbps</code></td>
      </tr>
      <tr>
        <td><strong>7. A/B Slot Health &amp; Diagnostics</strong></td>
        <td>Atlas <em>System ▾ → Updates &amp; Slots</em> &amp; <em>Logs</em> (CLI: <code>atlas doctor</code>)</td>
        <td>Active slot marked healthy (watchdog disarmed); clean diagnostic bundle archived before queue</td>
      </tr>
    </tbody>
  </table>
</div>`}]}],r=[{id:`atlas-cockpit`,section:`atlas`,title:`Atlas Cockpit & Fleet Discovery`,lead:`One unified engineering interface across Desktop (Windows, macOS, Linux) and On-Board Web Mode (:5800) with zero host-side configuration, deterministic device identity, and live fleet telemetry.`,keywords:[`atlas`,`cockpit`,`discovery`,`sidebar`,`collapsible`,`command palette`,`web mode`,`5800`,`mdns`,`usb`,`ncm`,`orion`,`fleet`,`identity`,`fingerprint`],heroMedia:{file:`ui-devices.webp`,alt:`Atlas Hardware Manager devices cockpit`,badge:`Live Atlas UI`,caption:`Atlas Devices Cockpit showing discovered fleet nodes, USB/Ethernet links, live health telemetry, and quick actions.`},sections:[{id:`desktop-vs-web`,heading:`5-Tab Board Navigation, Desktop App & On-Board Web Mode (:5800)`,html:`
<p>Atlas Desktop and the on-board HeliOS Web UI are compiled from the exact same Svelte 5 frontend bundle (<code>apps/desktop/dist-web/</code>). Click any discovered board in the left rail (or open <code>http://&lt;board&gt;.local:5800</code> from a laptop or tablet browser) to move across five clean, single-tier workspaces — with zero two-tier tab bar:</p>
<p><strong><code>Overview &nbsp;|&nbsp; Cameras &amp; Pipelines &nbsp;|&nbsp; Results &nbsp;|&nbsp; Calibration &nbsp;|&nbsp; Add-ons &nbsp;|&nbsp; System ▾</code></strong></p>
<div class="pd-grid">
  <div class="pd-card">
    <h4>Overview <span class="pd-tag">Vitals &amp; IMU</span></h4>
    <p>Live board vitals (CPU, temperature, memory, supply voltage, FPS), <strong>Quick Actions</strong> (<em>Locate</em>, <em>Web UI</em>, <em>Restart Software</em>, <em>Reboot</em>, <em>Update</em>), and the low-latency 9-axis 3D IMU orientation viewer (<code>ImuViewer</code>) showing the physical board's live 16-LED ring state.</p>
  </div>
  <div class="pd-card">
    <h4>Cameras &amp; Pipelines <span class="pd-tag">Unified Studio</span></h4>
    <p>One consolidated studio with a single <code>40 px</code> header bar (<code>Simple | Graph</code>, Start/Stop, <code>+ New</code>, and a single-line <code>N live ▾</code> switcher), an unobstructed video canvas with canvas-rendered feature trails and one top-right FPS/resolution/latency pill, and pure <strong>Orion In / Orion Out</strong> pipelines (including <code>apriltag-live</code>, <code>localization-live</code>, <code>features-live</code>, <code>mapping-3d-live</code>, <code>depth-live</code>, and <code>ml-live</code>).</p>
  </div>
  <div class="pd-card">
    <h4>Results <span class="pd-tag">Unified 3D</span></h4>
    <p>One fast, zero-teardown 3D workspace with a stabilized <code>tabular-nums</code> pose bar and right-hand <strong>Feature &amp; VO Tracking</strong> card, combining <strong>Field ▾</strong> (<em>FRC 2026 REBUILT</em>, <em>FTC 2027 BIOBUZZ</em>, <em>Empty FRC Field</em>, <em>Empty FTC Field</em>, <em>Open World Infinite</em> with automatic <code>none</code> tag map and local VO), <strong>Robot</strong>, <strong>Tag</strong>, and <strong>Camera POV</strong> (<em>3D Overlay</em> / <em>3D Only</em>) plus live <strong>3D Map</strong>, <strong>Depth</strong>, <strong>Trail</strong>, 2D Turbo Depth preview, Live Detections, and multi-map AprilTag Editor.</p>
  </div>
  <div class="pd-card">
    <h4>Calibration <span class="pd-tag">ChArUco</span></h4>
    <p>Guided auto-capture ChArUco calibration with <code>ISP0</code> (<code>1280×800</code>) / <code>ISP1</code> (<code>640×400</code>) stream selection, <code>Auto | Pinhole | Fisheye</code> lens fitting, persistent full solve reports (<code>report</code> + <code>saved_sizes</code> with 1-click saved resolution switching), live <code>8×8</code> coverage grid, built-in Styx camera controls, exact-scale <strong>Save PDF</strong> / print, <strong>H / V / D FOV</strong> verification, and 3D WPILib FLU mount gizmo.</p>
  </div>
  <div class="pd-card">
    <h4>Virtual Camera Studio <span class="pd-tag">Built-In Sim</span></h4>
    <p>Built-in <code>helios-sim</code> virtual board manager + GPU-accelerated Three.js <code>1280×800 @ 60 FPS</code> camera studio (<code>#/virtual</code>) with unified FRC/FTC/Empty/Open World/ChArUco/ColorChecker scenes, <strong>Custom Waypoint Trajectories</strong>, zero-copy 60 FPS Virtual Calibration, Pinhole/Fisheye GLSL lens warp, and custom <code>.glb</code>/<code>.gltf</code> import.</p>
  </div>
  <div class="pd-card">
    <h4>Add-ons &amp; System ▾ <span class="pd-tag">Modular Apps</span></h4>
    <p><strong>Add-ons</strong> supports drag-and-drop <code>.addon</code> install with fast streaming HTTP binary upload (<code>PUT /api/addons/upload/&lt;sha256&gt;</code>), tabbed <strong>Page / App | Manage | Logs</strong> views, direct board-IP iframe routing for PhotonVision streams, and per-addon <strong>Navigation Placement</strong> (Top Bar tab, under <em>Cameras &amp; Pipelines ▾</em>, inside <em>System ▾</em>, or Add-ons only). <strong>System ▾</strong> holds <strong>Hardware</strong>, <strong>Network &amp; NT4</strong>, <strong>Files &amp; Models</strong>, <strong>Logs</strong>, <strong>Updates &amp; Slots</strong>, <strong>Terminal</strong>, and <strong>Capture Diagnostics</strong>.</p>
  </div>
</div>
<h3>Low-Latency 9-Axis 3D IMU &amp; Live 16-LED Ring Viewer (<code>ImuViewer</code>)</h3>
<p>On <strong>Overview</strong>, Atlas renders the board's live 3D orientation directly from Lemnos <code>orientation/1</code> fused quaternions (with automatic Euler and client-side Mahony fallback) plus all <strong>16 individual LED ring segments</strong> driven live from <code>board_fast.ring_pixels</code>. High-frequency IMU samples update mutable state outside Svelte DOM diffing with tight critically-damped SLERP tracking and <strong>demand-driven WebGL rendering</strong> inside a keep-alive container — consuming <code>0%</code> idle GPU when stationary or switched to another tab while switching back in <code>&lt; 5 ms</code>.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Capability</th><th>Atlas Desktop (Native)</th><th>On-Board Web UI (<code>:5800</code>)</th></tr></thead>
    <tbody>
      <tr><td><strong>Overview, Cameras &amp; Pipelines, Results, Calibration &amp; System ▾</strong></td><td>Full simultaneous access across every board on Ethernet, Wi-Fi, and USB-C</td><td>Full access to the board serving <code>:5800</code> and its Orion peers via HTTP/WebSocket bridge</td></tr>
      <tr><td><strong>OTA A/B Slot Updates &amp; Rollback (<code>System ▾ → Updates &amp; Slots</code>)</strong></td><td>Yes — single board or staged fleet rollout with local SHA-256 verification and resume</td><td>Yes — stream <code>.img.xz</code> directly from any browser over HTTP</td></tr>
      <tr><td><strong>USB Bootloader Recovery Flashing</strong></td><td>Yes — native USB bootloader protocol + SHA-256 verification + <code>/data</code> backup</td><td>Not applicable (requires USB host connection from PC)</td></tr>
      <tr><td><strong>WPILib SystemCore Package Management</strong></td><td>Yes — install, upgrade, pin, and remove HeliOS services &amp; Prometheus PhotonVision</td><td>Inspect status and edit service configuration</td></tr>
      <tr><td><strong>Diagnostic Bundle Export (<code>.zip</code>)</strong></td><td>Full multi-board fleet bundle including host Atlas logs, Orion state, and device journals</td><td>Single-board diagnostic archive directly from the board's HTTP endpoint</td></tr>
      <tr><td><strong>Offline Embedded Documentation</strong></td><td>Bundled locally inside the binary — zero internet needed at competitions</td><td>Bundled locally on the board — accessible over pit tether or FMS network</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout info">
  <div class="pd-callout-title">Non-Blocking Async Architecture</div>
  Atlas never blocks the UI thread on hardware I/O. Every transport scan, Orion RPC, pipeline deployment, and OTA upload runs asynchronously in the background and streams state updates over live topics. If one camera on a 4-camera robot is powered down, the other three remain 100% responsive with zero timeouts stalling the workspace.
</div>`},{id:`discovery-and-identity`,heading:`Zero-Config Discovery, Transports & Device Identity`,html:`
<p>Atlas discovers devices continuously across three simultaneous transport planes without requiring static IP tables, Bonjour/driver installers, or manual subnet editing:</p>
<div class="pd-grid">
  <div class="pd-card">
    <h4>Orion Peer Mesh <span class="pd-tag">Primary API</span></h4>
    <p>All board commands, telemetry streams, pipeline controls, and file transfers run over Orion. Nodes announce signed capabilities and stream typed topics with automatic reconnect backoff capped at 5–10 s.</p>
  </div>
  <div class="pd-card">
    <h4>mDNS &amp; Robot LAN <span class="pd-tag">100 Mbps / Passive PoE</span></h4>
    <p>Boards announce <code>&lt;hostname&gt;.local</code> and Orion service records on the robot switch (<code>10.TE.AM.x</code> or DHCP). Works identically over wired Ethernet, Passive PoE injectors/switches, and competition radio links.</p>
  </div>
  <div class="pd-card">
    <h4>USB-C NCM Tether <span class="pd-tag">Plug &amp; Play</span></h4>
    <p>Plugging a Raze into a laptop over USB-C enumerates a standard class-compliant USB-NCM Ethernet interface (<code>10.99.x.x</code>) on Linux, macOS, and Windows 11 with a dedicated bound, never-default link so your laptop Wi-Fi is never hijacked.</p>
  </div>
</div>
<h3>Deterministic Device Keying</h3>
<p>Because DHCP leases and USB port order change between pit and field, Atlas never keys persistent settings (like camera mount extrinsics, favorite pipelines, or UI layout) on IP addresses:</p>
<ul>
  <li><strong>HeliOS / Lemnos Boards:</strong> Keyed deterministically on <code>family:serial</code> (for example, <code>raze:0041a8c9</code>). Moving a Raze between USB-C, Passive PoE Ethernet, and DC power — or plugging USB-C in while robot power is live (Raze supports simultaneous USB-C + Passive PoE + DC-in with diode OR-ing) — preserves its identity, logs, and workspace state seamlessly.</li>
  <li><strong>Standard Orion Nodes without Lemnos:</strong> A driver station PC, coprocessor running a third-party OS, or controller prior to package installation is a first-class Orion peer. Atlas displays it normally keyed on its cryptographic <strong>Orion key fingerprint</strong> and exposes every action, topic, and file transfer that node advertises.</li>
  <li><strong>USB Bootloader Devices:</strong> Boards booted with the physical BOOT button held (or put into bootloader mode from <strong>System ▾ → Updates &amp; Slots</strong> / CLI <code>atlas usb-boot</code>) appear automatically in the Devices list with a <strong>Recovery / Bootloader</strong> badge ready for 1-click verified flashing.</li>
</ul>`},{id:`navigation-ergonomics`,heading:`Collapsible Sidebar, Inline Locate & Command Palette`,html:`
<p>Atlas is engineered for both 4K pit monitors and compact <code>960×700</code> / <code>1024×680</code> driver-station laptops — the single-tier 5-tab bar (<code>Overview | Cameras &amp; Pipelines | Results | Calibration | System ▾</code>) eliminates two-tier tab clutter so every panel adapts without horizontal overflow or clipped controls:</p>
<ul>
  <li><strong>Inline Locate &amp; Quick Actions:</strong> Every online board row in the left sidebar includes a direct <strong>Locate</strong> button (triggering Raze's 250 ms white LED ring blink without even opening the board). Inside a board, <strong>Overview</strong> surfaces <strong>Quick Actions</strong> (<em>Locate</em>, <em>Web UI</em>, <em>Restart Software</em>, <em>Reboot</em>, <em>Update</em>), mirrored under <strong>System ▾ → Maintenance</strong>.</li>
  <li><strong>Collapsible Left Rail (<code>72 px</code>):</strong> Click the sidebar toggle beside the top-left Prometheus flame (or <em>Collapse</em> / <em>Expand</em> at the bottom of the rail) to shrink the sidebar into a <code>72 px</code> stacked icon rail. Each collapsed board icon displays a disambiguated micro-label, live corner health indicator (green online, amber degraded/reconnecting, red fault/brownout), and a rich hover flyout card showing full hostname, active IP, transport badge, A/B slot, temperature, and supply voltage.</li>
  <li><strong>Command Palette (<code>Ctrl+K</code> / <code>⌘K</code>):</strong> Fuzzy-search across every discovered board, workspace tab, running pipeline, LED preset, and maintenance action (e.g., typing <code>cal front</code> jumps straight to <code>raze-front → Calibration</code>; typing <code>diag</code> opens the Diagnostics Bundle Export modal).</li>
  <li><strong>No Confirmation on Reversible Actions:</strong> Switching cameras, toggling pipeline overlays, changing colormaps, or adjusting exposure sliders executes immediately without modal nag dialogs. Destructive actions (such as wipe flashing or deleting a saved pipeline) remain explicitly guarded.</li>
  <li><strong>Persistent Failure Recovery:</strong> If a board loses power mid-session during pit wiring, Atlas never gives up or auto-disconnects permanently — it enters bounded exponential retry (capped at 5–10 s) and automatically restores live video, heatmap, and topic subscriptions the moment the board comes back online.</li>
</ul>`,media:[{file:`demo-device-overview.gif`,alt:`Open Raze from the fleet sidebar, inspect live vitals sparklines, and orbit the 3D IMU`,caption:`Walkthrough — Open Raze from the fleet sidebar, inspect live vitals, and orbit the 3D IMU pose.`,badge:`Walkthrough · Board Overview`},{file:`demo-quick-jump.gif`,alt:`Open Ctrl+K Quick Jump command palette, type led, and jump straight to LED Studio`,caption:`Walkthrough — Press Ctrl+K from anywhere in Atlas to jump instantly to any device, workspace, or tool.`,badge:`Walkthrough · Quick Jump`}]}]},{id:`atlas-cameras`,section:`atlas`,title:`Camera Control, Exposure & Styx Streams`,lead:`Master global-shutter motion-blur physics, analog gain vs. SNR trade-offs, flicker immunity, Styx ISP modes, and synchronized MCAP recording for deterministic offline tuning.`,keywords:[`cameras`,`styx`,`exposure`,`gain`,`global shutter`,`rolling shutter`,`motion blur`,`snr`,`flicker`,`fps`,`isp`,`styx-record`,`mcap`,`replay`,`modes`,`spv1`],heroMedia:{file:`ui-cameras.webp`,alt:`Atlas Cameras & Pipelines live preview and merged Styx Camera Controls`,badge:`Live Atlas UI`,caption:`Atlas Cameras & Pipelines displaying an unobstructed live Styx video canvas, top-right FPS/resolution/latency pill, and merged Camera Controls.`},sections:[{id:`cameras-ui-walkthrough`,heading:`Tuning Cameras & Recording in Cameras & Pipelines`,html:`
<p>Open any board in Atlas, click the unified <strong>Cameras &amp; Pipelines</strong> tab, and scroll to the merged Styx <strong>Camera Controls</strong> section in the calm right-hand <strong>Simple</strong> panel to configure capture modes, lock manual exposure and analog gain, and record match video without leaving your live pipeline:</p>
<ol class="pd-steps">
  <li><strong>Select Your Sensor, ISP Stream &amp; 27 Styx Controls:</strong> Pick the connected CSI, USB, or offline <strong>Virtual Camera Studio</strong> source in <strong>Camera Controls</strong> and choose its operating mode (e.g., <code>ISP0 1280×800 @ 100–120 FPS</code> for long-range AprilTags, <code>ISP1 640×400 @ 120 FPS</code> for high-speed multi-pipeline work, or side-by-side stereo). Atlas exposes all <strong>27 live-verified Styx sensor controls</strong> — including manual/auto exposure, analog/digital gain, white balance, sharpness, saturation, and anti-flicker (<code>auto | off | 50 | 60</code> Hz) — identically across Cameras, Calibration, and Pipelines.</li>
  <li><strong>Lock Manual Exposure &amp; Dial Analog Gain:</strong> Toggle <strong>Exposure Mode → Manual</strong>, set exposure into the competition sweet spot (typically <code>0.8 ms – 1.5 ms</code>), and raise <strong>Analog Gain</strong> (<code>2 – 8 dB</code>) until white AprilTag squares read bright and clean without clipping. Every adjustment applies live with zero confirmation dialogs and persists automatically across boots.</li>
  <li><strong>Inspect Unobstructed Video &amp; Pop-Out Windows:</strong> Watch the unobstructed video canvas with its single top-right <strong>FPS / resolution / latency</strong> pill and optional active pipeline vector overlays, pause/snapshot a frame, or click <strong>Pop Out</strong> to float a resizable Stream Window while tuning another workspace.</li>
  <li><strong>Capture Synchronized MCAP Recordings:</strong> Start synchronized MCAP recording to save raw camera frames, calibration metadata, IMU samples, and Daedalus detections to <code>/data/recordings/</code>, then pull recordings from <strong>System ▾ → Files &amp; Models</strong> for deterministic offline replay.</li>
</ol>`,media:[{file:`demo-camera-exposure.gif`,alt:`Tune exposure and gain controls live on the 2026 REBUILT Blue Hub camera feed`,caption:`Walkthrough — Tune manual exposure & pipeline controls live on the FRC 2026 REBUILT™ Blue Hub camera feed.`,badge:`Walkthrough · Exposure & Controls`}]},{id:`blur-budget`,heading:`Global-Shutter Exposure Math & Motion-Blur Budget`,html:`
<p>AprilTag detection fails in FRC matches far more often from <strong>motion blur</strong> than from image noise. A blurry tag edge collapses the adaptive threshold contrast needed for subpixel quad fitting, causing detections to drop right as your swerve robot strafes past the Hub or turns toward a scoring target.</p>
<p>With Raze's <strong>global shutter</strong>, every pixel integrates light over the exact same time window <code>t_exp</code>, so image smear is governed cleanly by pinhole kinematics:</p>
<div class="pd-callout info">
  <div class="pd-callout-title">Exact Motion-Blur Pixel Formulas</div>
  <p style="margin-bottom:6px"><strong>1. Translational (Lateral Strafe) Motion Blur:</strong><br/>
  <code>blur_trans_px = (v_perp × t_exp × f) / Z</code></p>
  <p style="margin-bottom:6px"><strong>2. Rotational (Swerve Spin) Motion Blur (distance-independent!):</strong><br/>
  <code>blur_rot_px = ω × t_exp × f</code></p>
  <p style="margin-bottom:0">Where <code>v_perp</code> is robot velocity perpendicular to the camera optical axis (m/s), <code>ω</code> is yaw angular rate (rad/s), <code>t_exp</code> is exposure duration (seconds), <code>f</code> is focal length in pixels (typically <code>~600 px</code> on Raze at <code>640×400</code> or <code>~900–1200 px</code> at <code>1280×800</code>), and <code>Z</code> is tag distance (meters).</p>
</div>
<h3>Worked FRC Swerve Drive Examples (<code>f = 600 px</code>, target <code>blur &lt; 1.5 px</code>)</h3>
<p>Consider a competition swerve robot strafing at <code>v = 4.5 m/s</code> (14.8 ft/s) past an AprilTag with <code>f = 600 px</code>:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>Scenario</th>
        <th>Motion &amp; Distance</th>
        <th>Exposure <code>t_exp</code></th>
        <th>Calculated Smear</th>
        <th>AprilTag Detection Impact</th>
      </tr>
    </thead>
    <tbody>
      <tr>
        <td><strong>Close Strafe (Too Long)</strong></td>
        <td><code>v = 4.5 m/s</code>, <code>Z = 1.5 m</code></td>
        <td><code>4.0 ms</code> (<code>0.0040 s</code>)</td>
        <td><code>(4.5 × 0.0040 × 600) / 1.5 = 7.20 px</code></td>
        <td><strong>Severe smear</strong> — 36h11 bit cells merge; quad detector drops out completely.</td>
      </tr>
      <tr>
        <td><strong>Close Strafe (Marginal)</strong></td>
        <td><code>v = 4.5 m/s</code>, <code>Z = 1.5 m</code></td>
        <td><code>1.2 ms</code> (<code>0.0012 s</code>)</td>
        <td><code>(4.5 × 0.0012 × 600) / 1.5 = 2.16 px</code></td>
        <td><strong>Usable</strong> — tags still decode, but subpixel corner jitter doubles.</td>
      </tr>
      <tr>
        <td><strong>Close Strafe (Optimal)</strong></td>
        <td><code>v = 4.5 m/s</code>, <code>Z = 1.5 m</code></td>
        <td><code>0.8 ms</code> (<code>0.0008 s</code>)</td>
        <td><code>(4.5 × 0.0008 × 600) / 1.5 = 1.44 px</code></td>
        <td><strong>Crisp (&lt;1.5 px)</strong> — sharp subpixel corners at full top-speed strafe.</td>
      </tr>
      <tr>
        <td><strong>Mid-Field Strafe (Optimal)</strong></td>
        <td><code>v = 4.5 m/s</code>, <code>Z = 4.0 m</code></td>
        <td><code>1.2 ms</code> (<code>0.0012 s</code>)</td>
        <td><code>(4.5 × 0.0012 × 600) / 4.0 = 0.81 px</code></td>
        <td><strong>Sub-pixel sharp</strong> — holds &lt;1.0 px smear even at full speed; up to <code>2.0 ms</code> yields <code>1.35 px</code>.</td>
      </tr>
      <tr>
        <td><strong>Fast Swerve Spin</strong></td>
        <td><code>ω = 180°/s</code> (<code>3.14 rad/s</code>), any <code>Z</code></td>
        <td><code>0.8 ms</code> (<code>0.0008 s</code>)</td>
        <td><code>3.14 × 0.0008 × 600 = 1.51 px</code></td>
        <td><strong>Locked during spin</strong> — notice rotation blur does NOT shrink with distance <code>Z</code>!</td>
      </tr>
      <tr>
        <td><strong>Aggressive Spin (Long Exp)</strong></td>
        <td><code>ω = 360°/s</code> (<code>6.28 rad/s</code>), any <code>Z</code></td>
        <td><code>3.0 ms</code> (<code>0.0030 s</code>)</td>
        <td><code>6.28 × 0.0030 × 600 = 11.31 px</code></td>
        <td><strong>Total blackout</strong> — every tag in the arena smears into an undecodable horizontal streak.</td>
      </tr>
    </tbody>
  </table>
</div>
<p><strong>Rule of thumb for competition swerve robots:</strong> Lock manual exposure to <code>0.8 ms – 1.2 ms</code> on brightly lit regional/championship fields so close-range tags at <code>1.5 m</code> stay sharp and mid-field tags at <code>4.0 m</code> stay sub-pixel crisp (<code>0.81 px</code>). Only increase toward <code>2.0 – 2.5 ms</code> in dim practice gyms where analog gain alone cannot keep white tag borders above 140/255 luma.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Operating Condition</th><th>Recommended Exposure</th><th>Analog Gain</th><th>Target White-Tile Luma &amp; Rationale</th></tr></thead>
    <tbody>
      <tr><td><strong>Competition Field (Bright LEDs)</strong></td><td><code>0.8 ms – 1.5 ms</code></td><td><code>2 – 6 dB</code></td><td>160–220/255 luma; holds blur &lt;1.5 px at 4.5 m/s linear &amp; 180°/s spin</td></tr>
      <tr><td><strong>Dim Gym / Practice Field</strong></td><td><code>1.8 ms – 3.0 ms</code></td><td><code>6 – 14 dB</code></td><td>Prefer higher analog gain over &gt;3.5 ms exposure to preserve edge gradients</td></tr>
      <tr><td><strong>Close-Range Game Piece Intake</strong></td><td><code>1.0 ms – 2.0 ms</code></td><td><code>0 – 4 dB</code></td><td>Prevents blown-out specular highlights under ring light or glossy bumpers</td></tr>
      <tr><td><strong>ChArUco Intrinsic Calibration</strong></td><td><code>3.0 ms – 6.0 ms</code></td><td><code>0 – 2 dB</code></td><td>Board is held stationary; maximize SNR for sub-0.25 px corner accuracy</td></tr>
    </tbody>
  </table>
</div>`},{id:`gain-shutter-flicker`,heading:`Analog Gain vs. SNR, Global vs. Rolling Shutter & LED Flicker`,html:`
<h3>Analog Gain vs. Exposure Time: Why Gain Wins for Vision</h3>
<p>Photographers minimize ISO/gain to avoid grain, but computer vision detectors (AprilTag quad fitting, SGBM stereo matching, and quantized CNNs) care about <strong>edge contrast and geometric fidelity</strong>, not cosmetic grain:</p>
<ul>
  <li><strong>Analog Gain Boosts Before the ADC:</strong> Raising sensor analog gain (<code>+6 dB = 2×</code>, <code>+12 dB = 4×</code>) amplifies the pixel charge voltage <em>before</em> analog-to-digital quantization, suppressing downstream ADC read-noise quantization error while keeping motion blur strictly locked at your chosen <code>t_exp</code>.</li>
  <li><strong>Shot Noise Averages Out Across Tag Edges:</strong> An AprilTag edge spans 20–120 pixels. The Eidos subpixel edge-refinement line fit averages perpendicular gradient samples along the entire quad perimeter, reducing random pixel noise by <code>1 / √N</code> (a 64-pixel edge cuts per-pixel noise by <code>8×</code>!). In contrast, motion blur is a <em>systematic low-pass filter</em> that cannot be averaged away.</li>
  <li><strong>Avoid Digital Gain &amp; Clipping:</strong> Keep sensor brightness in the linear sweet spot so white AprilTag squares read <code>170–225</code> (out of <code>255</code>) — never clipped flat at <code>255</code>, which blooms white pixels into adjacent black bits and shrinks measured tag width, biasing PnP distance estimates outward by 3–8%.</li>
</ul>
<h3>Global Shutter vs. Rolling Shutter Skew</h3>
<p>Cheap USB webcams use a rolling shutter that exposes and reads sensor rows sequentially over a frame readout period <code>t_readout</code> (typically <code>12 ms – 30 ms</code>). During a <code>180°/s</code> (<code>3.14 rad/s</code>) swerve spin with <code>f = 600 px</code> and a <code>15 ms</code> rolling readout, the bottom row of the image is captured 15 ms after the top row — shifting pixels horizontally by:</p>
<p><code>Δx_skew = ω × t_readout × f = 3.14 × 0.015 × 600 = 28.3 px</code></p>
<p>That 28-pixel shear warps a rigid square AprilTag into a skewed parallelogram. The PnP solver interprets that false perspective trapezoid as an abrupt <code>15°–25°</code> pitch/yaw rotation and injects <strong>15–40 cm pose spikes</strong> into your odometry estimator. Raze's global-shutter sensor latches all rows at the exact same microsecond (<code>t_readout_skew = 0 ms</code>), eliminating rolling-shutter pose corruption entirely.</p>
<div class="pd-callout warn">
  <div class="pd-callout-title">Disable Auto-Exposure Before Every Match (Arena LED Flicker &amp; Glare Traps)</div>
  <p style="margin-bottom:6px">Never run competition autonomous with auto-exposure enabled:</p>
  <ul style="margin-bottom:0">
    <li><strong>100/120 Hz Arena LED Flicker:</strong> High-bay gym LEDs driven by rectified AC mains pulse at 120 Hz (North America) or 100 Hz (50 Hz regions). When auto-exposure picks short non-integer multiples of <code>8.33 ms</code> (e.g., <code>1.4 ms</code>), frame brightness beats periodically, causing the AE controller to oscillate continuously between bright and dark frames.</li>
    <li><strong>Polycarbonate &amp; Spotlight Glare:</strong> Driving past arena glass or catching an overhead truss spotlight momentarily spikes mean frame luma; auto-exposure slams shutter time down to <code>0.1 ms</code>, blacking out every AprilTag in the frame for 300–600 ms while it recovers.</li>
    <li><strong>Deterministic Fix:</strong> Switch to <strong>Manual Exposure</strong> in <strong>Cameras &amp; Pipelines → Camera Controls</strong>, verify luma on actual field tags during field calibration, and save the profile so Styx restores exact exposure/gain on every boot.</li>
  </ul>
</div>`},{id:`styx-recording`,heading:`Styx ISP Modes, Timestamp Pairing & Synchronized MCAP Recording`,html:`
<p>Styx is HeliOS's zero-copy camera capture and ISP daemon. Every physical CSI or USB camera exposes its full set of hardware modes (resolution, pixel format, framerate) in <strong>Cameras &amp; Pipelines → Camera Controls</strong>, and every captured frame carries a hardware-latched <code>CLOCK_MONOTONIC</code> nanosecond timestamp (<code>timestamp_ns</code>) and sensor frame <code>sequence</code>:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Styx Mode</th><th>Resolution &amp; Rate</th><th>Typical Use Case</th><th>Compute &amp; Bandwidth Profile</th></tr></thead>
    <tbody>
      <tr><td><strong>Raze Full Global</strong></td><td><code>1280×800 @ 100–120 FPS</code> (Luma / Raw)</td><td>Long-range AprilTag localization (up to 6.5 m) and high-res ChArUco calibration</td><td>~2.5–4.5 ms AprilTag graph; zero-copy DMA-buf into Daedalus</td></tr>
      <tr><td><strong>Raze High-Speed Binned</strong></td><td><code>640×400 @ 120 FPS</code> (Luma)</td><td>Ultra-low-latency intake tracking, concurrent AprilTag + AI + Depth multi-pipeline</td><td>&lt;1.5 ms AprilTag graph; 4× lower pixel throughput</td></tr>
      <tr><td><strong>Side-by-Side (SBS) Stereo</strong></td><td><code>2560×720 @ 60 FPS</code> or <code>1280×480 @ 60 FPS</code></td><td>Synchronized dual-eye UVC stereo cameras fed into <code>eidos:stereo.split_sbs</code></td><td>Auto-detected by <strong>Results → 3D Depth</strong> (<code>w / h &gt; 2.1</code>)</td></tr>
      <tr><td><strong>SPV1 Dashboard Preview</strong></td><td>Hardware MJPEG stream (capped FPS/Q)</td><td>Atlas UI preview &amp; Elastic <code>/CameraPublisher</code> without slowing main CV graph</td><td>Carries exact <code>timestamp_ns</code> in SPV1 header (bytes 16..24) and <code>X-Timestamp-Ns</code> HTTP header for 0-frame-skew overlay alignment</td></tr>
    </tbody>
  </table>
</div>
<h3>Offline Deterministic MCAP Capture &amp; Replay Workflow</h3>
<p>Debugging an autonomous vision miss during a 5-minute pit turnaround is nearly impossible if you have to re-drive the robot every time you tweak a threshold. Start and stop recordings in <strong>Cameras &amp; Pipelines → Camera Controls</strong> (and download them via <strong>System ▾ → Files &amp; Models</strong>) to capture synchronized <strong>MCAP</strong> bags containing raw lossless or MJPEG frames, camera calibration metadata, 9-axis IMU samples, and Daedalus AprilTag/ML outputs — or use the CLI equivalent below for scripted capture and deterministic offline replay:</p>`,code:{title:`CLI Equivalent: Headless MCAP Capture & Deterministic Offline Replay`,tabs:[{lang:`bash`,label:`CLI: Record Match MCAP`,code:`# 1. Capture lossless grayscale frames + IMU + detections for 30 seconds to /data/recordings
styx-record \\
  --camera cam0 \\
  --format raw-luma \\
  --topics styx.cam0,lemnos.imu,daedalus.detections \\
  --duration 30s \\
  --out /data/recordings/qual42-auto.mcap

# 2. Bandwidth-lean MJPEG capture for full 2.5-minute matches (uses ~18 MB/min at 60 FPS)
styx-record \\
  --camera cam0 \\
  --format mjpeg --quality 88 --fps 60 \\
  --topics styx.cam0,lemnos.imu,daedalus.detections \\
  --duration 160s \\
  --out /data/recordings/elim3-full.mcap`},{lang:`bash`,label:`CLI: Offline Replay`,code:`# Pull MCAP recording to your pit laptop via System -> Files & Models or Orion CLI
atlas ls --json

# Replay the recorded frames through a candidate Daedalus pipeline graph at full speed
# without touching the robot — compare pose residuals and detection drop counts frame-for-frame
styx-record replay \\
  --in ./qual42-auto.mcap \\
  --graph ./apriltag-tuned.json \\
  --deterministic \\
  --report ./qual42-diff.json`}]}},{id:`virtual-camera-studio`,heading:`Virtual Camera Studio (#/virtual), Built-In helios-sim & Waypoint Trajectories`,html:`
<p>Open <strong>Virtual Camera</strong> from the Atlas sidebar (<code>#/virtual</code>) to test exposure, white balance, AprilTag detection, ChArUco calibration, waypoint trajectories, and full-stack HeliOS pipelines completely offline with <strong>zero hardware plugged in</strong>:</p>
<div class="pd-grid">
  <div class="pd-card">
    <h4>Built-In <code>helios-sim</code> Virtual Devices <span class="pd-tag">Full Stack</span></h4>
    <p>Desktop Atlas ships with <code>helios-sim</code> built in (with optional manual <code>.simbundle</code> override verified via Ed25519 <code>LMNSSIG1</code> and <code>SHA256SUMS</code>) to spawn real local virtual boards running the full <strong>Orion + Styx + Daedalus + Eidos + Web UI</strong> stack. Spawned and external CLI/WPILib instances auto-discover via <code>LocalVirtualDiscovery</code> and appear directly in <strong>BOARDS &amp; SENSORS</strong>.</p>
  </div>
  <div class="pd-card">
    <h4>Unified Field Scenes &amp; Custom Waypoints <span class="pd-tag">1280×800 @ 60 FPS</span></h4>
    <p>Switch instantly between <strong>FRC 2026 REBUILT</strong>, <strong>FTC 2027 BIOBUZZ</strong>, <strong>Empty FRC</strong>, <strong>Empty FTC</strong>, <strong>Open World</strong>, <strong>ChArUco Target</strong>, and <strong>ColorChecker</strong> — all sharing exact WPILib Blue-origin AprilTag coordinates with Results. Author <strong>Custom Path</strong> waypoint trajectories (<em>Reef Orbit</em>, <em>Field Diagonal</em>, <em>Tag Approach</em>, or <code>+ Add Current Pose</code> with per-waypoint speed and dwell) and sync them straight to running <code>helios-sim</code> instances.</p>
  </div>
  <div class="pd-card">
    <h4>Real Optical &amp; Sensor Simulation <span class="pd-tag">Zero-Copy Calib</span></h4>
    <p>Switch resolution (<code>640×400</code>, <code>1280×800</code>, <code>1920×1080</code>) right in the top bar, tune FOV, <strong>Pinhole vs. Fisheye</strong> GLSL distortion (<code>k1..k4</code>), synthetic exposure, gain, white balance / Kelvin tint, noise, and arena lighting. <strong>Test Calibration</strong> blits directly from the GPU canvas at 60 FPS with zero per-frame JPEG stalls.</p>
  </div>
  <div class="pd-card">
    <h4>Custom <code>.glb</code> Props &amp; Live GPU → Camera Push <span class="pd-tag">Zero Network</span></h4>
    <p>Import any local <code>.glb</code>/<code>.gltf</code> robot CAD or game-piece model with XYZ/rotation/scale controls, and toggle <strong>Stream 3D Studio GPU View → Camera</strong> to feed live rendered frames straight into a running <code>helios-sim</code> instance via <code>POST /v1/sim/frame</code> — dropping to <code>0%</code> GPU/CPU whenever hidden.</p>
  </div>
</div>`}]},{id:`atlas-calibration`,section:`atlas`,title:`Camera Calibration Studio (ChArUco)`,lead:`Guided auto-capture ChArUco calibration with ISP0/ISP1 stream selection, Auto | Pinhole | Fisheye held-out lens selection, explicit H/V/D FOV, live 8×8 coverage guidance, built-in Styx sensor dials, and offline Virtual Camera support.`,keywords:[`calibration`,`charuco`,`intrinsics`,`pinhole`,`brown-conrady`,`distortion`,`rms`,`reprojection`,`fx`,`fy`,`cx`,`cy`,`k1`,`k2`,`p1`,`p2`,`k3`,`hyperfocal`],heroMedia:{file:`ui-calibration.webp`,alt:`Atlas Calibration Studio with ChArUco coverage grid and RMS readout`,badge:`Live Atlas UI`,caption:`Atlas Calibration Studio tracking live ChArUco corner detections, spatial coverage quadrants, and reprojection RMS.`},sections:[{id:`coverage-rules`,heading:`Calibrating a Camera in Atlas UI (ChArUco Workflow)`,html:`
<p>Open any board in Atlas and click the <strong>Calibration</strong> tab (or select <strong>Virtual Camera Studio</strong> to practice offline with zero hardware). Atlas runs a streamlined 4-step workflow — <strong>1. Mount &amp; 3D Rig → 2. Board &amp; Resolution → 3. Capture → 4. Distortion &amp; Verify</strong> — with live corner overlays, an <code>8×8</code> spatial coverage grid, and automatic view capture. Why ChArUco instead of a plain chessboard? Each white square contains a unique AprilTag 36h11 marker ID, allowing Atlas to extract valid subpixel saddle corners even when the board is <strong>partially cropped at the extreme image corners</strong> — exactly where radial distortion is strongest.</p>
<ol class="pd-steps">
  <li><strong>Pick Stream (<code>ISP0</code> vs. <code>ISP1</code>), Lens Model &amp; Print 100%-Scale Target (Step 2):</strong> Choose the exact Styx stream you are calibrating — <strong><code>ISP0</code> (<code>1280×800</code> full sensor)</strong> or <strong><code>ISP1</code> (<code>640×400</code> fast pipeline)</strong> — and select the lens model: <strong><code>Auto</code></strong> (fits both Pinhole and Fisheye on 75% of views and selects whichever achieves lower held-out reprojection error on the remaining 25%), <strong><code>Pinhole</code></strong>, or <strong><code>Fisheye</code></strong>. Click <strong>Save PDF (100% Scale)</strong> or <strong>Print 100%</strong> to export an exact-millimeter landscape sheet (verify printed pitch across 5 squares with calipers and mount flat on rigid aluminum/polycarbonate).</li>
  <li><strong>Lock Focus First at Competition Distance:</strong> Focus your lens sharply on an AprilTag at <code>2.0 m – 2.5 m</code> (hyperfocal sweet spot so both <code>0.6 m</code> and <code>6.0 m</code> remain crisp), then secure the lens focus lock ring. <em>Any focus turn after calibration shifts <code>fx, fy</code> and invalidates the calibration.</em></li>
  <li><strong>Auto-Capture Across the <code>8×8</code> Coverage Grid + Live Camera Dials (Step 3):</strong> Switching to <strong>Capture</strong> starts the calibration session automatically in <strong>Auto-capture</strong> mode (with manual <strong>Capture Now</strong> always available). Smart on-board gating requires a <code>500 ms</code> inter-view cooldown, <code>&lt; 6 px</code> corner stability, and <code>≤ 72°</code> board tilt while capping kept views cleanly at <code>MAX_VIEWS</code> so you never flood memory. Move and tilt the board (<strong>±25°–40°</strong>) until green coverage fills the center, edges, and extreme corners — and tune all 27 live Styx sensor controls (exposure, gain, flicker <code>auto|off|50|60</code>, sharpness) directly inside Step 3 if lighting needs adjustment.</li>
  <li><strong>Verify H / V / D FOV, Persisted Reports &amp; Push to Board (Step 4):</strong> Click <strong>Solve Intrinsics</strong> to inspect the solved lens type (distinguished clearly from any uncalibrated nominal prior), explicit <strong>Horizontal / Vertical / Diagonal FOV</strong>, reprojection RMS (target <strong>&lt; 0.35 px</strong>), per-view 3D coverage, per-frame RMSE chart, and undistorted grid preview — then push straight to <code>/data/calibration/</code> to hot-reload every running Daedalus pipeline immediately. Full solve reports and available <code>saved_sizes</code> persist across reloads and OTA updates, with a 1-click <strong>Saved calibration</strong> resolution pill whenever a saved calibration exists on another stream size.</li>
</ol>`,media:[{file:`demo-charuco-print.gif`,alt:`Open Board & Resolution in Calibration Studio to preview, export SVG, or print a 100%-scale ChArUco target`,caption:`Walkthrough — Configure & print a 100%-scale PD-CH-9×6 ChArUco calibration target directly from Atlas.`,badge:`Walkthrough · ChArUco Target`},{file:`demo-charuco-capture.gif`,alt:`Tilt 3D ChArUco board with 40/40 emerald saddle corners and fill all 9 spatial coverage zones`,caption:`Walkthrough — Sweep 3D-tilted ChArUco poses across all 9 spatial coverage zones for sub-0.25 px RMS intrinsics.`,badge:`Walkthrough · 9-Zone Capture`}],visual:{id:`calibrationCoverage`,caption:`Figure 7 — Recommended ChArUco spatial coverage grid and target tilt angles across the sensor frame.`},code:{title:`Persisted Styx Camera Intrinsics Artifact (/data/calibration/cam0.json)`,tabs:[{lang:`json`,label:`cam0.json`,code:`{
  "camera_id": "cam0",
  "width": 1280,
  "height": 800,
  "model": "brown_conrady",
  "fx": 904.62,
  "fy": 904.18,
  "cx": 637.85,
  "cy": 402.14,
  "distortion": {
    "k1": -0.2418,
    "k2": 0.0814,
    "p1": -0.00042,
    "p2": 0.00031,
    "k3": -0.0149
  },
  "reprojection_rms_px": 0.21,
  "frames_used": 34,
  "board": {
    "type": "charuco",
    "dictionary": "DICT_5X5_100",
    "cols": 9,
    "rows": 6,
    "square_size_m": 0.0300,
    "marker_size_m": 0.0225
  }
}`}]}},{id:`pinhole-brown-conrady`,heading:`Pinhole Camera Model & Brown-Conrady Distortion Equations`,html:`
<p>Every 3D AprilTag PnP solve and stereo rectification map relies on inverting the optical projection from 3D camera coordinates <code>(X_c, Y_c, Z_c)</code> to 2D sensor pixels <code>(u, v)</code>. Atlas Calibration Studio solves the 9-parameter <strong>Pinhole + Brown-Conrady</strong> model via Zhang's homography initialization followed by non-linear Levenberg-Marquardt bundle adjustment:</p>
<div class="pd-callout info">
  <div class="pd-callout-title">Projection &amp; Distortion Equations</div>
  <p style="margin-bottom:6px"><strong>1. Normalized Camera Plane Coordinates:</strong><br/>
  <code>x_n = X_c / Z_c</code>,&nbsp;&nbsp;<code>y_n = Y_c / Z_c</code>,&nbsp;&nbsp;<code>r² = x_n² + y_n²</code></p>
  <p style="margin-bottom:6px"><strong>2. Brown-Conrady Radial (<code>k1, k2, k3</code>) &amp; Tangential (<code>p1, p2</code>) Distortion:</strong><br/>
  <code>radial = 1 + k1·r² + k2·r⁴ + k3·r⁶</code><br/>
  <code>x_d = x_n · radial + 2·p1·x_n·y_n + p2·(r² + 2·x_n²)</code><br/>
  <code>y_d = y_n · radial + p1·(r² + 2·y_n²) + 2·p2·x_n·y_n</code></p>
  <p style="margin-bottom:0"><strong>3. Intrinsic Camera Matrix <code>K</code> to Sensor Pixels:</strong><br/>
  <code>u = fx · x_d + cx</code>,&nbsp;&nbsp;<code>v = fy · y_d + cy</code></p>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Physical Meaning</th><th>Healthy Sanity Check (Raze <code>1280×800</code>, ~90° HFOV)</th></tr></thead>
    <tbody>
      <tr><td><code>fx, fy</code></td><td>Horizontal &amp; vertical focal length in pixels (<code>f_mm / pixel_pitch_mm</code>)</td><td><code>fx ≈ fy</code> within <strong>0.5%</strong> (square pixels). Divergence &gt;1.5% signals poor tilt diversity or wrong square size.</td></tr>
      <tr><td><code>cx, cy</code></td><td>Optical principal point (where the optical axis hits the sensor)</td><td>Within <code>±5%</code> of geometric image center (<code>640 ± 32 px</code>, <code>400 ± 20 px</code>). Larger offsets indicate a decentered lens mount.</td></tr>
      <tr><td><code>k1, k2, k3</code></td><td>Even-order radial barrel (<code>k1 &lt; 0</code>) or pincushion (<code>k1 &gt; 0</code>) distortion</td><td>Wide-angle M12 lenses typically show <code>k1 ∈ [-0.35, -0.08]</code>, <code>k2 ∈ [0.02, 0.25]</code>, and small <code>|k3| &lt; 0.1</code>.</td></tr>
      <tr><td><code>p1, p2</code></td><td>Tangential (decentering) distortion from lens elements not perfectly parallel to sensor</td><td>Typically tiny: <code>|p1|, |p2| &lt; 0.005</code>. Large values indicate a tilted lens barrel.</td></tr>
    </tbody>
  </table>
</div>`},{id:`rms-guide`,heading:`Diagnosing Reprojection RMS, Distortion Anomalies & Corner Bias`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Mean Reprojection RMS</th><th>Quality Rating</th><th>Recommended Action</th></tr></thead>
    <tbody>
      <tr><td><code>&lt; 0.25 px</code></td><td><strong>Competition Gold</strong></td><td>Deploy immediately — ready for 5–6 m multi-tag field localization and dense stereo rectification.</td></tr>
      <tr><td><code>0.25 – 0.35 px</code></td><td><strong>Target / Match-Ready</strong></td><td>Meets Prometheus competition threshold; solid across full FRC AprilTag ranges.</td></tr>
      <tr><td><code>0.35 – 0.65 px</code></td><td><strong>Marginal</strong></td><td>Prune top 3 outlier frames, verify target flatness, check for slight hand-shake blur or soft corners, and re-capture missing corner quadrants.</td></tr>
      <tr><td><code>&gt; 0.65 px</code></td><td><strong>Invalid — Do Not Deploy</strong></td><td>Indicates a structural defect: out-of-focus lens, wrong square/marker size, paper curl, or severe motion blur.</td></tr>
    </tbody>
  </table>
</div>
<h3>Failure Mode Triage Table</h3>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Diagnostic Signature</th><th>Root Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td><strong>Low RMS at center (0.18 px), high error at edges (&gt;0.9 px) or wild <code>|k3| &gt; 0.5</code></strong></td><td>Radial distortion overfitting — corners and extreme edges were under-sampled, letting the <code>r⁶</code> term curve backward outside the sampled radius.</td><td>Capture 8–10 additional tilted ChArUco frames pushed right up to all 4 image corners; verify the undistorted preview grid lines stay straight to the bezel.</td></tr>
      <tr><td><strong><code>fx</code> and <code>fy</code> differ by &gt;1.5%</strong></td><td>Insufficient pitch vs. yaw tilt diversity, or printer stretched one axis (common with scaled PDF prints).</td><td>Measure printed board along both X and Y with calipers (must match to &lt;0.2 mm over 200 mm) and capture balanced ±30° pitch and ±30° yaw views.</td></tr>
      <tr><td><strong>RMS looks low (0.20 px) yet real 3D distances are off by a constant % (e.g., 1.00 m reads 1.07 m)</strong></td><td>Entered <code>square_size_m</code> does not match the actual printed square size (e.g., "Fit to Page" scaled a 30 mm board down to 28.0 mm — a 7% scale error!).</td><td>Intrinsic reprojection error is scale-invariant, so a wrong square size hides inside <code>fx</code>/extrinsics. Always caliper-measure 5 squares and re-solve with the exact metric pitch.</td></tr>
      <tr><td><strong>Systematically elevated RMS (~0.5–0.8 px) uniformly across all frames</strong></td><td>Soft lens focus, specular glare blooming white squares, or subtle corner-detection bias from harsh uneven lighting.</td><td>Re-focus lens on a high-contrast target at 2 m, switch to matte cardstock under diffuse light, and verify exposure isn't clipping white tiles at 255.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`atlas-mounting-solve`,section:`atlas`,title:`3D Robot Rig & 1-Click Extrinsic Mount Solve`,lead:`Lock in millimeter-accurate robot-to-camera extrinsics in WPILib FLU coordinates using CAD measurements, error-sensitivity budgeting, and 1-Click Optical Mount Solve.`,keywords:[`mounting`,`extrinsics`,`mount solve`,`robot rig`,`3d`,`flu`,`transform`,`cad`,`pitch`,`yaw`,`roll`,`se3`],heroMedia:{file:`robot-rig-3d.webp`,alt:`3D Robot Rig Studio showing swerve robot with SystemCore and mounted Raze cameras`,badge:`3D Studio Render`,caption:`Atlas 3D Robot Rig showing the swerve drivetrain, WPILib SystemCore, mounted Raze cameras, and live FLU coordinate triad.`},sections:[{id:`cad-vs-solve`,heading:`Setting Mount Extrinsics in Atlas UI: CAD Seed & 1-Click Optical Mount Solve`,html:`
<p>Open <strong>Results → 3D Field &amp; Localization</strong> and switch to <strong>Robot Space</strong> to configure each camera's <code>T_robot_camera</code> transform in <strong>WPILib FLU</strong> coordinates (<code>+X forward, +Y left, +Z up</code>, origin at drivetrain center on the carpet plane <code>z = 0</code>). Even with a <code>0.20 px</code> lens calibration, a small unmodeled error in camera mount angle projects onto the arena floor via the lever arm <code>Z · tan(Δθ)</code>:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Mount Angle Error <code>Δθ</code></th><th>Field Pose Error @ 2.0 m</th><th>Field Pose Error @ 4.0 m</th><th>Field Pose Error @ 6.0 m</th></tr></thead>
    <tbody>
      <tr><td><code>0.5°</code> (Optical Mount Solve)</td><td><code>1.7 cm</code></td><td><code>3.5 cm</code></td><td><code>5.2 cm</code></td></tr>
      <tr><td><code>1.0°</code> (Precision Bracket)</td><td><code>3.5 cm</code></td><td><code>7.0 cm</code></td><td><code>10.5 cm</code></td></tr>
      <tr><td><code>2.0°</code> (Typical Unverified CAD)</td><td><code>7.0 cm</code></td><td><code>14.0 cm</code></td><td><code>21.0 cm</code></td></tr>
      <tr><td><code>5.0°</code> (Misaligned Mount)</td><td><code>17.5 cm</code></td><td><code>35.0 cm</code></td><td><code>52.5 cm</code></td></tr>
    </tbody>
  </table>
</div>
<p>Atlas provides two complementary workflows inside the Mount Extrinsics drawer:</p>
<ul>
  <li><strong>CAD Extrinsics (Initial Seed):</strong> Enter <code>tx, ty, tz</code> (meters from robot floor origin to optical center) and <code>roll, pitch, yaw</code> (degrees, intrinsic Z-Y-X / WPILib <code>Rotation3d</code> convention). Follow the right-hand rule around each FLU axis:
    <ul>
      <li><code>+Roll</code> = camera leans right (clockwise looking forward along <code>+X</code>). An upside-down mount is <code>180°</code> roll.</li>
      <li><code>+Pitch</code> = camera tilts <strong>downward</strong> toward the floor; an <strong>upward-tilted</strong> camera has <strong>negative pitch</strong> (e.g., <code>-20°</code>).</li>
      <li><code>+Yaw</code> = camera turns <strong>left</strong> (counter-clockwise viewed from above); a right-facing camera is <code>-90°</code>, rear-facing is <code>180°</code>.</li>
    </ul>
  </li>
  <li><strong>1-Click Optical Mount Solve (True As-Built Calibration):</strong> Place the robot squarely on a flat floor facing a known reference AprilTag whose exact 6-DOF pose relative to the robot floor origin (<code>T_robot_tag</code>) is measured with a tape measure/laser. Click <strong>Solve Camera Mount</strong>. Atlas captures 30 stationary frames, averages the SE(3) tag observations in camera space (<code>T_cam_tag</code>) using quaternion Markley averaging, and solves the exact rigid-body chain:
  <br/><code>T_robot_cam = T_robot_tag × (T_cam_tag)⁻¹</code>
  <br/>This automatically absorbs real-world bracket mounting tolerances and optical alignment offsets.</li>
</ul>`,media:[{file:`demo-robot-mount.gif`,alt:`Adjust WPILib FLU camera pitch on the 3D swerve robot rig, watch the frustum tilt live, and save to Raze`,caption:`Walkthrough — Tune WPILib FLU camera pitch on the 3D robot rig, verify the live frustum tilt, and save onto Raze.`,badge:`Walkthrough · 3D Robot Rig`}],code:{title:`Persisted Robot-to-Camera Extrinsic Transform (WPILib FLU)`,tabs:[{lang:`json`,label:`extrinsics.json`,code:`{
  "camera_id": "raze-front-left",
  "frame": "wpilib_flu",
  "translation_m": {
    "x": 0.285,
    "y": 0.210,
    "z": 0.542
  },
  "rotation_deg": {
    "roll": 0.0,
    "pitch": -22.5,
    "yaw": 15.0
  },
  "solve_method": "optical_mount_solve_30f",
  "residual_translation_mm": 1.8,
  "residual_rotation_deg": 0.14
}`}]}},{id:`verify-in-3d`,heading:`60-Second Extrinsic Sanity Check in Robot Space & Camera POV`,html:`
<p>Always run this physical sanity check right after saving extrinsics before driving onto the field:</p>
<ol class="pd-steps">
  <li><strong>Check in Robot Space:</strong> Open <strong>Results → 3D Field &amp; Localization → Robot Space</strong> and hold a calibration AprilTag vertically at <code>1.00 m</code> straight ahead of your front bumper at a known height (e.g., <code>0.50 m</code> off the carpet).</li>
  <li><strong>Verify Sign Conventions:</strong>
    <ul>
      <li>Tag appears pitched toward the ceiling or diving into the floor → flip the sign of camera <code>pitch</code> (remember upward camera tilt is <strong>negative</strong>!).</li>
      <li>Moving the physical tag left makes the 3D tag move right → camera is mounted upside down (set <code>roll = 180°</code>) or yaw is off by 180°.</li>
      <li>Tag floats above or sinks below the carpet grid by Δz → verify <code>tz</code> is measured from the <strong>carpet surface (<code>z = 0</code>)</strong>, not from the top of the chassis rail.</li>
    </ul>
  </li>
  <li><strong>Verify in Camera POV Overlay:</strong> Switch Localization to <strong>Camera POV</strong> with <strong>3D Overlay over Live Video</strong> enabled while looking at a known field wall. If your intrinsics and extrinsics are accurate, the rendered 3D field AprilTag frames will sit dead-center on top of the live video tag borders across the entire screen.</li>
</ol>`}]},{id:`atlas-pipelines`,section:`atlas`,title:`Cameras & Pipelines Studio & Profiling`,lead:`Unified vision studio with a single 40 px header bar (Simple | Graph, Start/Stop, + New, N live ▾), unobstructed video canvas with one top-right FPS/resolution/latency pill, a calm right-hand Simple panel (Live Output, Pipeline Controls with board model/labels dropdowns, and merged Styx Camera Controls), plus full Graph authoring and microsecond heatmaps.`,keywords:`cameras & pipelines.pipelines.simple view.graph editor.daedalus.eidos.graphdoc.graph.editor.concurrent.additive.live switcher.camera controls.live output.pipeline controls.profiling.heatmap.p50.p90.p99.plan_explain.zero-copy.hot deploy.ports.nodes.ai.tflite.int8.quantization.neon.coral.edge tpu.models`.split(`.`),heroMedia:{file:`ui-pipelines.webp`,alt:`Atlas Cameras & Pipelines studio with unobstructed video canvas, Simple right-hand panel, and Graph node editor`,badge:`Live Atlas UI`,caption:`Atlas Cameras & Pipelines studio featuring the 40 px header bar, unobstructed live video canvas with top-right FPS/resolution/latency pill, right-hand Simple panel, and Graph node editor.`},sections:[{id:`workflow`,heading:`Unified Cameras & Pipelines Studio: Simple View, Graph Mode & Concurrent Runs`,html:`
<p>Open any board in Atlas and click the <strong>Cameras &amp; Pipelines</strong> tab to tune sensors and run, edit, and profile <strong>Daedalus</strong> vision pipelines — HeliOS's deterministic, strongly-typed dataflow engine built around <strong>Eidos</strong> vision operators, <strong>Styx</strong> camera streams, and <strong>Lemnos</strong> hardware peripherals.</p>
<ol class="pd-steps">
  <li><strong>Single <code>40 px</code> Header Bar:</strong> One compact top bar holds the <code>Simple | Graph</code> view switcher, <strong>Start / Stop</strong> controls, <strong>+ New</strong> pipeline modal (presets, blank graph, or clone from any board in your fleet), and a single-line <code>N live ▾</code> switcher to inspect, focus, add (<code>additive: true</code> on the shared Styx zero-copy ring buffer), or stop concurrently running pipelines without stacking extra bars above the video.</li>
  <li><strong>Unobstructed Live Video Canvas:</strong> The main viewport keeps your camera feed completely clear of opaque floating classification panels — displaying live vector overlays (AprilTag quads, 3D pose axes, contours, or 2D detection boxes) with a single crisp top-right <strong>FPS / resolution / latency</strong> pill.</li>
  <li><strong>One Calm Right-Hand <code>Simple</code> Panel:</strong> Defaults to <strong>Simple</strong> view, organizing every pit-tuning control into three clean stacked sections beside the video:
    <ul>
      <li><strong>Live Output:</strong> Compact real-time readout of detections, tag metrics, ML Top-K class bars, and 5-stage inference timing.</li>
      <li><strong>Pipeline Controls:</strong> Dynamically generated from the active graph's exposed I/O parameters (such as Tag Family, <code>tag_size_m</code>, <code>pyramid_level</code>, HSV bounds, or ML confidence) — including auto-discovered on-board model and labels <code>&lt;select&gt;</code> dropdowns populated straight from <code>/data/models/</code>. Every adjustment hot-patches the running graph with zero dropped frames.</li>
      <li><strong>Camera Controls:</strong> Merged Styx ISP controls — sensor selection, resolution/framerate mode switching, manual exposure and analog gain, frame pause/snapshot, pop-out Stream Windows, and MCAP recording right beside your pipeline.</li>
    </ul>
  </li>
  <li><strong>1-Click Toggle to <code>Graph</code> View:</strong> Click <strong>Graph</strong> in the <code>40 px</code> header whenever you want full visual DAG authoring. All built-in presets follow a clean <strong>Orion In / Orion Out</strong> architecture (including dedicated <code>localization-live</code> multi-source pose fusion with <code>+ Add Orion Input</code> and explicit <code>Tag Map</code> nodes synced via <code>field.tag_map</code>). Drag operators from the live board catalog, pick live channels from the searchable <strong>Orion Subscribe</strong> combobox, multi-select nodes (<code>Shift+Click</code> or <code>Shift+Drag</code>) to create reusable custom <strong>Node Groups</strong> (<code>Ctrl+G</code>, double-click to dive inside, rename, or ungroup), inspect live frames/2D Turbo depth maps via each node's eye icon (<code>👁</code>) with recursive inner-group microsecond heatmaps, and click <strong>Apply</strong> to hot-swap the active plan without rebooting.</li>
</ol>`,media:[{file:`demo-switch-pipeline.gif`,alt:`Switch live from 2026 REBUILT Blue Hub AprilTag tracking to FUEL and Robot detection with 1 click`,caption:`Walkthrough — Switch active vision pipelines live and watch the FRC 2026 REBUILT™ camera feed and Live Output update immediately.`,badge:`Walkthrough · Switch Pipeline`}]},{id:`graphdoc-anatomy`,heading:`Daedalus GraphDoc JSON Anatomy & Custom Orion / NT4 Output Ports`,html:`
<p>Every pipeline saved on-board or exported from Atlas is a versioned <strong>Daedalus <code>GraphDoc</code></strong> JSON document. Understanding its schema lets you review graphs in Git diffs, template fleet configs, or expose custom computed telemetry straight to Orion and NetworkTables 4:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Top-Level / Element Key</th><th>Role in Daedalus Planner &amp; Runtime</th></tr></thead>
    <tbody>
      <tr><td><code>format</code> / <code>version</code></td><td>Schema tag identifying the versioned Daedalus graph document so forward-compatible migrations validate cleanly on deploy.</td></tr>
      <tr><td><code>camera</code> (Host Binding)</td><td>Binds the graph's <code>HostBridge</code> source port to a specific Styx stream (e.g., <code>cam0</code> or <code>usb-stereo-0</code>) and requests the desired pixel format and zero-copy buffer pool.</td></tr>
      <tr><td><code>nodes[]</code></td><td>Ordered operator array. Node <code>0</code> is conventionally the <code>HostBridge</code> (<code>kind: "HostBridge"</code>) carrying typed external inputs/outputs (<code>port_types</code>); subsequent nodes specify catalog IDs (e.g., <code>eidos:detectors.apriltag</code>) and literal parameter overrides (<code>params</code>).</td></tr>
      <tr><td><code>edges[]</code></td><td>Directed links connecting <code>from: { node, port }</code> to <code>to: { node, port }</code> with an explicit queue policy: <code>"Latest"</code> (drop stale frames to guarantee minimum latency for robotics control) or <code>"Fifo"</code> (ordered delivery for offline MCAP replay and calibration).</td></tr>
      <tr><td><code>groups[]</code></td><td>Optional visual/logical subgraph metadata used by the studio canvas and planner fusion hints.</td></tr>
    </tbody>
  </table>
</div>
<h3>Authoring Custom Output Ports to Orion &amp; NT4</h3>
<p>Any typed value wired back into the <code>HostBridge</code> node (node <code>0</code>) becomes an exported pipeline output port. HeliOS automatically bridges exported ports to two places:</p>
<ul>
  <li><strong>Orion Board Topics:</strong> Structured payloads (such as <code>detections</code>, <code>poses</code>, <code>ml</code>, or custom <code>Scalar</code>/<code>Bool</code> ports like <code>gamepiece_locked</code> or <code>intake_tx_deg</code>) are stamped with the exact source Styx frame's <code>timestamp_ns</code> and <code>sequence</code> and broadcast to Atlas, PDLib, and external Orion subscribers.</li>
  <li><strong>WPILib NetworkTables 4 (NT4):</strong> When NT4 bridging is enabled, primitive outputs (<code>f64</code>, <code>i64</code>, <code>bool</code>, <code>string</code>) and <code>Pose3d</code> / <code>Pose2d</code> structs publish directly under <code>/HeliOS/&lt;board&gt;/&lt;pipeline&gt;/&lt;port&gt;</code> for immediate consumption in robot code or AdvantageScope.</li>
</ul>`,code:{title:`Annotated Daedalus GraphDoc JSON & Concurrent Additive Activation RPC`,tabs:[{lang:`json`,label:`apriltag-custom-port.json`,code:`{
  "format": "daedalus.graph.v1",
  "name": "apriltag-live",
  "camera": "cam0",
  "nodes": [
    {
      "id": "host",
      "kind": "HostBridge",
      "port_types": {
        "frame": "styx.Frame",
        "detections": "eidos.TagDetections",
        "poses": "eidos.TagPoses3d",
        "has_hub_lock": "bool"
      }
    },
    {
      "id": "luma",
      "op": "eidos:color.to_luma",
      "params": {}
    },
    {
      "id": "apriltag",
      "op": "eidos:detectors.aruco_tracked",
      "params": {
        "family": "tag36h11",
        "pyramid_level": 0,
        "quad_decimate": 1.0,
        "refine_edges": true,
        "tracked": true
      }
    },
    {
      "id": "pnp",
      "op": "eidos:geometry.pnp_multitag",
      "params": {
        "tag_size_m": 0.1651,
        "max_ambiguity": 0.18
      }
    },
    {
      "id": "hub_gate",
      "op": "eidos:logic.tag_id_present",
      "params": {
        "ids": [2, 3, 4, 5, 8, 9, 10, 11, 18, 19, 20, 21, 24, 25, 26, 27]
      }
    }
  ],
  "edges": [
    { "from": { "node": 0, "port": "frame" },      "to": { "node": 1, "port": "in" },            "policy": "Latest" },
    { "from": { "node": 1, "port": "out" },        "to": { "node": 2, "port": "gray" },          "policy": "Latest" },
    { "from": { "node": 2, "port": "detections" }, "to": { "node": 3, "port": "detections" },    "policy": "Latest" },
    { "from": { "node": 2, "port": "detections" }, "to": { "node": 4, "port": "detections" },    "policy": "Latest" },
    { "from": { "node": 2, "port": "detections" }, "to": { "node": 0, "port": "detections" },    "policy": "Latest" },
    { "from": { "node": 3, "port": "poses" },      "to": { "node": 0, "port": "poses" },         "policy": "Latest" },
    { "from": { "node": 4, "port": "present" },    "to": { "node": 0, "port": "has_hub_lock" },  "policy": "Latest" }
  ],
  "groups": []
}`},{lang:`json`,label:`Concurrent Activate RPC`,code:`// Start Stereo Depth AND AI Object Detect alongside an already-running AprilTag pipeline
// without stopping AprilTag (additive: true):
{
  "call": "board.pipeline.activate",
  "args": {
    "id": "raze:0041a8c9",
    "name": "ml-detect-live",
    "additive": true
  }
}

// Response includes all concurrently executing runs shown in the header's \`N live ▾\` switcher:
{
  "active_runs": [
    { "graph": "apriltag-live",  "run_id": 14, "camera": "cam0", "rate_hz": 100.0 },
    { "graph": "ml-detect-live", "run_id": 15, "camera": "cam0", "rate_hz": 42.3, "accelerator": "neon" }
  ]
}`}]}},{id:`microsecond-heatmap`,heading:`Per-Node Microsecond Heatmaps & plan_explain Zero-Copy Inspection`,html:`
<p>Real-time robotics fails on <strong>tail latency</strong>, not averages. Switch <strong>Cameras &amp; Pipelines</strong> to <strong>Graph</strong> view and enable <strong>Heatmap</strong> in the canvas toolbar: Atlas polls <code>board.pipeline.heatmap</code> at 1 Hz and stamps every canvas node and inspector card with five rolling microsecond statistics — strictly <code>avg / p50 / p90 / p99 / max</code> (never <code>min</code>, which hides jitter spikes):</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Metric</th><th>What It Measures</th><th>How to Diagnose with It</th></tr></thead>
    <tbody>
      <tr><td><code>avg</code> / <code>p50</code></td><td>Mean and median per-frame compute time (<code>µs</code>)</td><td>Establishes steady-state frame rate ceiling. To sustain <strong>100 FPS</strong> on Raze, keep total graph sum <code>&lt; 9,500 µs</code> (9.5 ms); for <strong>60 FPS</strong>, keep sum <code>&lt; 16,000 µs</code>.</td></tr>
      <tr><td><code>p90</code> / <code>p99</code></td><td>90th and 99th percentile worst-case frame times</td><td>If <code>p99 &gt; 1.8 × p50</code>, look for scene-dependent bursts (e.g., 10+ false contours flooding a quad filter, or CPU contention with a concurrent pipeline).</td></tr>
      <tr><td><code>max</code></td><td>Absolute worst single-frame spike in the sampling window</td><td>Catches memory allocator stalls, thermal throttling steps, or synchronous I/O leaks. Zero-copy buffer reuse keeps <code>max</code> close to <code>p99</code>.</td></tr>
    </tbody>
  </table>
</div>
<h3>Reading <code>plan_explain</code> &amp; Eliminating Copy Round-Trips</h3>
<p>Enable <strong>Wire Transfers</strong> in the <strong>Graph</strong> canvas toolbar to overlay planner transfer annotations returned in <code>plan_explain</code>. The Daedalus planner compiles every edge into one of three transport modes:</p>
<ul>
  <li><strong>Zero-Copy Shared / Borrowed (<code>zero_copy</code> / <code>dma_buf</code>):</strong> Downstream readers borrow the immutable Styx DMA buffer or aligned arena slice in place — <code>0 µs</code> copy cost.</li>
  <li><strong>Format Adapter (<code>adapt</code>):</strong> Automatically inserted when an operator expects a different color layout (e.g., <code>YUYV → Luma</code> or <code>RGB → Planar Float</code>). If you see three identical <code>to_luma</code> adapters on parallel branches, insert one shared <code>eidos:color.to_luma</code> node upstream so the conversion runs once.</li>
  <li><strong>Memory-Space Transfer (<code>transfer</code> — Host ↔ Device / Accelerator):</strong> Signals an explicit memory upload or readback (e.g., CPU → GPU or CPU → Coral TPU). Always group same-device stages consecutively so <code>plan_explain</code> shows zero avoidable CPU → Device → CPU → Device ping-pong round trips.</li>
</ul>
<h3>Practical Latency Optimization Checklist</h3>
<ul>
  <li><strong>Hoist Luma &amp; Resize Upstream:</strong> Convert to luma (<code>eidos:color.to_luma</code>) once at node 1; downscale (<code>eidos:geometry.resize</code>) or ROI-crop (<code>eidos:geometry.crop</code>) before morphology or dense stereo block matching.</li>
  <li><strong>Enable Tracked Fiducials:</strong> Use <code>eidos:detectors.aruco_tracked</code> to track confirmed tags inside local predicted search windows instead of scanning all 1280×800 pixels every tick.</li>
  <li><strong>Decimate Cleanly for Long-Range vs. Speed:</strong> Setting <code>pyramid_level = 1</code> (2× decimation) slashes AprilTag compute by ~3.2× while still refining quad corners on the full-resolution gradient image.</li>
</ul>`,media:[{file:`demo-graph-editor.gif`,alt:`Switch from Simple View to the visual DAG Graph Editor and inspect typed nodes and wires`,caption:`Walkthrough — Switch from Simple View to the visual DAG Graph Editor and inspect typed nodes & parameters.`,badge:`Walkthrough · Graph Editor`},{file:`demo-graph-heatmap.gif`,alt:`Enable Microsecond Heatmap profiler inside Graph Editor to inspect per-node timing budgets`,caption:`Walkthrough — Enable the Microsecond Heatmap profiler to inspect per-node avg/p50/p90/p99/max timing budgets.`,badge:`Walkthrough · Heatmap Profiler`}]},{id:`ai-models-manager`,heading:`AI & Models Manager: Board Dropdowns, Stage Instrumentation & INT8 Quantization`,html:`
<p>Atlas includes a complete on-board neural inference workflow for FRC 2026 REBUILT game-piece detection (yellow FUEL balls), robot tracking, and obstacle segmentation without writing custom C++ inference boilerplate.</p>
<h3>1. Uploading Models &amp; Selecting Them in <code>Simple → Pipeline Controls</code></h3>
<p>Upload and manage on-board models stored under <code>/data/models/</code> (up to <code>64 MiB</code> per model) via <strong>System ▾ → Files &amp; Models</strong> (or the <strong>Models</strong> dialog in <strong>Cameras &amp; Pipelines</strong>):</p>
<ol class="pd-steps">
  <li><strong>Upload Model &amp; Labels:</strong> Click <strong>Upload</strong> and select your quantized <code>.tflite</code> (or <code>.onnx</code>) file along with a 0-indexed <code>labels.txt</code> file (one class name per line, e.g., <code>fuel</code>, <code>robot</code>). Atlas discovers installed model and label files automatically and surfaces them as clean <code>&lt;select&gt;</code> dropdowns inside <strong>Pipeline Controls</strong>.</li>
  <li><strong>Click <em>Run on Camera</em> or Pick in <code>Pipeline Controls</code>:</strong> Deploy a 2D object detection graph (<code>ml-detect-live</code>) or Top-K classifier graph (<code>ml-classify-live</code>) immediately — displaying color-coded 2D bounding boxes (<code>label 92%</code>) on the unobstructed video canvas while Top-K probability bars and class scores stream calmly inside the right-hand <strong>Live Output</strong> section (never an opaque card blocking the video) and inside <strong>Results → Detections</strong>.</li>
  <li><strong>Tune Confidence &amp; NMS Live:</strong> Swap models/labels from the dropdowns and adjust confidence cutoffs, NMS IoU, or target class filters directly in <strong>Simple → Pipeline Controls</strong> while watching live stage timing in <strong>Live Output</strong>.</li>
</ol>
<h3>2. Reading the Live ML Stage Instrumentation Strip</h3>
<p>Whenever an AI pipeline publishes <code>detections.ml.timing_us</code>, Atlas renders a live 5-stage microsecond breakdown inside <strong>Simple → Live Output</strong> (and <strong>Results → Detections</strong>): <strong><code>Prep | H2D | Infer | D2H | Post</code></strong> (displayed in milliseconds alongside total FPS and the active accelerator badge: <code>CORAL TPU</code>, <code>NEON</code>, or <code>CPU</code>):</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Operation</th><th>Bottleneck Signature &amp; Engineering Fix</th></tr></thead>
    <tbody>
      <tr><td><strong><code>Prep</code></strong></td><td>CPU color-space conversion, aspect-preserving letterbox resize, and INT8/FP32 normalization</td><td><strong>If &gt;3 ms:</strong> Camera stream resolution is much larger than model input (e.g., resizing 1280×800 into 224×224 on CPU). Switch Styx source to a lower-res stream or crop ROI first.</td></tr>
      <tr><td><strong><code>H2D</code></strong></td><td>Host-to-Device tensor copy (RAM → USB/PCIe Edge TPU or delegate buffer)</td><td><strong>If &gt;2 ms:</strong> Coral USB Accelerator fell back to USB 2.0 (480 Mbps) instead of USB 3.0 SuperSpeed, or input tensor is FP32 instead of UINT8 (4× larger payload).</td></tr>
      <tr><td><strong><code>Infer</code></strong></td><td>Core neural network execution inside XNNPACK NEON or Coral Edge TPU delegate</td><td><strong>If &gt;15 ms on CPU:</strong> Model is still FP32, input resolution is too high (drop <code>640×640 → 320×320</code>), or an unsupported op broke Edge TPU graph partitioning and fell back to scalar CPU.</td></tr>
      <tr><td><strong><code>D2H</code></strong></td><td>Device-to-Host output tensor readback</td><td><strong>If &gt;1.5 ms:</strong> Output tensor is huge (e.g., full-res semantic segmentation logits). Quantize output head to INT8 or reduce anchor/grid resolution.</td></tr>
      <tr><td><strong><code>Post</code></strong></td><td>Confidence thresholding, anchor decoding, and Non-Maximum Suppression (NMS)</td><td><strong>If &gt;2 ms:</strong> Confidence threshold is set too low (e.g., <code>0.05</code>), flooding CPU NMS with thousands of junk boxes. Raise threshold to <code>0.35 – 0.50</code>.</td></tr>
    </tbody>
  </table>
</div>
<h3>3. TFLite INT8 / UINT8 Full-Integer Quantization &amp; Accelerator Selection</h3>
<p>Floating-point FP32 models waste 4× memory bandwidth and cannot execute on integer-only Edge TPU delegates. Always export <strong>full-integer INT8 or UINT8</strong> <code>.tflite</code> graphs calibrated on 200–500 real frames captured from your robot camera (spanning bright overhead lights, shadows, motion blur, and empty-floor negatives) with matching <code>UINT8 [0, 255]</code> or <code>INT8 [-128, 127]</code> tensor metadata. With <code>accelerator = "auto"</code>, Daedalus automatically selects the fastest available backend:</p>
<ul>
  <li><strong>ARM NEON Multi-Threaded SIMD (Built-in on Raze):</strong> Uses XNNPACK INT8/FP16 NEON kernels across Raze's quad-core 64-bit ARM cores with zero external hardware — achieving <strong>104 FPS</strong> on quantized <code>MobileNetV1 INT8 (224×224)</code> (~9.6 ms end-to-end) and real-time <strong>25–45 FPS</strong> on <code>YOLOv8n INT8 (320×320)</code> while leaving cores free for concurrent AprilTag tracking.</li>
  <li><strong>Coral Edge TPU Accelerator (USB / M.2):</strong> Plugging in a Coral Edge TPU switches the HUD badge to <code>CORAL TPU</code> automatically for <code>*_edgetpu.tflite</code> compiled graphs. Always inspect <code>edgetpu_compiler</code> logs during export to ensure <strong>&gt;95% of ops map to the TPU</strong> — a single unsupported op early in the graph splits execution into multiple <code>H2D / D2H</code> round trips that run slower than pure NEON.</li>
</ul>`,media:[{file:`demo-ai-deploy-model.gif`,alt:`Open /data/models AI Model Manager and deploy YOLOv8n INT8 for live yellow FUEL and robot detection`,caption:`Walkthrough — Open /data/models Manager and deploy YOLOv8n INT8 with 1-click Run on Camera for live yellow FUEL & robot detection.`,badge:`Walkthrough · AI Models`}],code:{title:`CLI & Export Equivalent: Full-Integer INT8 TFLite Export & HTTP Model Upload`,tabs:[{lang:`python`,label:`export_int8_tflite.py`,code:`import glob, cv2, numpy as np, tensorflow as tf

# 1. Representative dataset from real robot camera captures (200-500 frames)
calib_paths = sorted(glob.glob("calib_frames/*.png"))[:300]

def representative_dataset():
    for path in calib_paths:
        img = cv2.imread(path)
        img = cv2.cvtColor(img, cv2.COLOR_BGR2RGB)
        img = cv2.resize(img, (320, 320), interpolation=cv2.INTER_AREA)
        # Normalize to [0.0, 1.0] float32; converter derives exact UINT8 scale/zero_point
        yield [np.expand_dims(img.astype(np.float32) / 255.0, axis=0)]

# 2. Full-integer quantization (compatible with both ARM NEON XNNPACK & Coral Edge TPU)
converter = tf.lite.TFLiteConverter.from_saved_model("./saved_model_gamepiece")
converter.optimizations = [tf.lite.Optimize.DEFAULT]
converter.representative_dataset = representative_dataset
converter.target_spec.supported_ops = [tf.lite.OpsSet.TFLITE_BUILTINS_INT8]
converter.inference_input_type = tf.uint8
converter.inference_output_type = tf.uint8

tflite_bytes = converter.convert()
with open("gamepiece_320_int8.tflite", "wb") as f:
    f.write(tflite_bytes)
print(f"Exported {len(tflite_bytes) / 1024:.1f} KiB full-integer UINT8 TFLite model")`},{lang:`bash`,label:`CLI Equivalent: HTTP Upload`,code:`# Upload quantized model and labels straight to Raze's /data/models/ store
curl -X PUT --data-binary @gamepiece_320_int8.tflite \\
  "http://raze-front.local:5800/api/models?name=gamepiece_320_int8.tflite"

curl -X PUT --data-binary @gamepiece_labels.txt \\
  "http://raze-front.local:5800/api/models?name=gamepiece_labels.txt"

# List installed models and sizes on the board
curl -s http://raze-front.local:5800/api/models | jq .`}]}}]},{id:`atlas-localization`,section:`atlas`,title:`Results: 3D Field, Depth & Detections Studio`,lead:`One unified zero-teardown 3D workspace (Field ▾ | Robot | Tag | Camera POV) with FRC 2026 REBUILT, FTC 2027 BIOBUZZ, Empty FRC/FTC, Open World Infinite, live 3D Map & 2D/3D Depth layers, Live Detections drawer, and ASCII PLY export.`,keywords:`results.localization.3d field.3d depth.split.detections.grid_b64.unprojection.world_from_cam.ring buffer.keep-alive.3d.field space.world space.robot space.tag space.camera pov.environment.flu.optical.pnp.ippe.ambiguity.imu.megatag2.stddev.swervedriveposeestimator.depth3d.stereo.epipolar.disparity.baseline.sbs.point cloud.ply.meshlab.cloudcompare.slam.frustum.pose`.split(`.`),heroMedia:{file:`ui-localization-field.webp`,alt:`Atlas unified Results workspace showing 3D Field & Localization with integrated Field dropdown, 3D Map, Depth, and live robot pose`,badge:`Live Atlas UI`,caption:`Unified Results workspace with integrated Field ▾ environment picker (FRC 2026 REBUILT, FTC 2027 BIOBUZZ, Empty FRC/FTC, Open World Infinite), Robot/Tag/Camera POV views, and live 3D Map & Depth layers.`},sections:[{id:`optional-environment`,heading:`Unified Results Workspace: Field ▾ Environments, 3D Map, Depth & Camera POV`,html:`
<p>Open any board in Atlas and click the unified <strong>Results</strong> tab to inspect every active vision feed in <strong>one continuous, zero-teardown Three.js scene</strong> — switching seamlessly between <strong><code>Field ▾ | Robot | Tag | Camera POV</code></strong> with instant 3D layer toggles (<strong>Field</strong>, <strong>3D Map</strong>, <strong>Depth</strong>, <strong>Trail</strong>) and a slide-out <strong>Live Detections</strong> drawer:</p>
<ul>
  <li><strong>Integrated <code>Field ▾</code> Environment Menu &amp; Open World VO:</strong> Click the <strong>Field ▾</strong> tab button to switch between <strong>FRC 2026 REBUILT</strong> (16.541 × 8.069 m official arena), <strong>FTC 2027 BIOBUZZ</strong> (3.637 × 3.637 m official FTC CAD), <strong>Empty FRC Field</strong> (clean perimeter &amp; alliance walls with zero obstacles), <strong>Empty FTC Field</strong> (6×6 tile floor &amp; perimeter walls), and <strong>Open World (Infinite)</strong> (bright endless fading CAD studio grid). Selecting <strong>Open World</strong> automatically sets the board tag map to <code>none</code> so live detections render relative to the robot's local VO + IMU pose without snapping to FRC field walls; switching back to FRC or FTC restores the matching field tag preset automatically.</li>
  <li><strong>Stabilized Pose Bar &amp; Feature / VO Tracking Card:</strong> The top bar holds a fixed-width <code>tabular-nums</code> XYZ/heading pill that never reshuffles during live runs, while the right-hand sidebar displays clean fusion source badges (<code>Tags + VO + IMU</code>, <code>VO + IMU</code>, <code>Local VO + IMU</code>), live tracked feature counts from <code>features-live</code>, VO tracking state (with 1-click <strong>Start mapping-3d-live</strong>), and rig mount summary.</li>
  <li><strong>Multi-Map AprilTag Editor:</strong> Open <strong>Map Editor</strong> to create named custom maps (<strong>+ New Map</strong>) with editable field length/width dimensions, drag/rotate tags with the 3D gizmo, and push changes directly to the board's live Orion <code>field.tag_map</code> topic via <code>board.pipeline.tag_map</code>.</li>
  <li><strong>3D Map, Depth &amp; Live Detections in One Scene:</strong> Coalesced per-rAF WebGL buffers render live 3D reconstruction clouds, keyframes, and monocular/stereo depth clouds as crisp antialiased circular points alongside a live <strong>2D Turbo Depth Map</strong> preview and <strong>Focus Map / Depth</strong> framing button — with zero tab-switch lag and <strong>0% idle GPU usage</strong> when hidden.</li>
</ul>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Results Viewpoint</th><th>Origin &amp; Perspective</th><th>Best Used For</th></tr></thead>
    <tbody>
      <tr><td><strong>Field ▾ (World Space)</strong></td><td>World origin (Blue corner in FRC/FTC Field, active map centroid in Open World)</td><td>Verifying global 6-DOF pose, multi-camera agreement, autonomous paths, fused odometry trajectories, and 3D map/depth overlays</td></tr>
      <tr><td><strong>Robot Space</strong></td><td>Robot drivetrain center on carpet (<code>z = 0</code>)</td><td>Inspecting camera mount offsets, live 16-LED rings on mounted Raze cameras, FOV frustum blind spots, and robot-relative tag sightlines (works even when only <code>apriltag-live</code> is running)</td></tr>
      <tr><td><strong>Tag Space</strong></td><td>Observed AprilTag center on ground plane</td><td>Checking single-tag PnP stability, tilt/roll noise, and planar ambiguity flips on a bench</td></tr>
      <tr><td><strong>Camera POV</strong></td><td>Locked to the active camera's real intrinsics (<code>fx, fy, cx, cy</code>) and 6-DOF mount pose</td><td>Toggling <strong>3D Overlay</strong> over live MJPEG video or <strong>3D Only</strong> to verify exact intrinsic + extrinsic 3D-to-2D alignment in seconds</td></tr>
    </tbody>
  </table>
</div>`,media:[{file:`demo-field-orbit.gif`,alt:`Orbit the official 3D FRC 2026 REBUILT field with 32 official AprilTags, Hubs, Bumps, Trenches, and yellow FUEL balls`,badge:`Walkthrough · 2026 REBUILT Field`,caption:`Walkthrough — Orbit the official 16.541 × 8.069 m FRC 2026 REBUILT™ 3D field with all 32 official AprilTags.`},{file:`demo-field-viewpoints.gif`,alt:`Cycle between FRC 2026 REBUILT Field, Robot Space, Hub Tag #20 Space, and Camera POV`,badge:`Walkthrough · Viewpoints`,caption:`Walkthrough — Switch cleanly between 2026 REBUILT Field, Robot Space, Tag Space (Hub #20), and Camera POV.`},{file:`demo-3d-measure.gif`,alt:`Interactive 3D Tape Measure tool on the official 2026 REBUILT field showing dual metric/imperial distance and ΔX/ΔY/ΔZ readout`,badge:`Walkthrough · 3D Measure (M)`,caption:`Walkthrough — Press M or click Measure to snap onto AprilTags, Robot, field CAD, or Floor for live 3D, 2D & ΔXYZ distances.`},{file:`ui-localization-robot.webp`,alt:`Atlas 3D Localization Robot Space view showing camera frustums and local coordinate frame`,badge:`Robot Space`,caption:`Robot Space displaying mounted camera frustums, FLU coordinate axes, and live target sightlines.`}]},{id:`coordinate-conventions`,heading:`WPILib FLU vs. Optical Camera Coordinates`,html:`
<p>Most 3D localization bugs come from mixing up right-handed axis conventions between computer vision libraries (OpenCV / Eidos optical frame), robotics frameworks (WPILib FLU), and 3D WebGL viewports. Atlas converts transparently between all three using exact orthogonal basis maps:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Coordinate Frame</th><th><code>+X</code> Axis</th><th><code>+Y</code> Axis</th><th><code>+Z</code> Axis</th><th>Where Used</th></tr></thead>
    <tbody>
      <tr><td><strong>WPILib / HeliOS FLU</strong></td><td>Forward (front bumper / field length)</td><td>Left (port side / field width)</td><td>Up (toward ceiling)</td><td>Robot extrinsics, <code>Pose3d</code>, NT4 / PDLib, Field &amp; Robot Space</td></tr>
      <tr><td><strong>Optical Camera Frame</strong></td><td>Right (along image columns <code>+u</code>)</td><td>Down (along image rows <code>+v</code>)</td><td>Forward (out of lens, depth <code>Z</code>)</td><td>Pinhole projection, PnP raw solves, Eidos <code>export.depth_json</code></td></tr>
      <tr><td><strong>3D Studio Viewport (Three.js)</strong></td><td>Right</td><td>Up</td><td>Backward (<code>-Z</code> forward into screen)</td><td>Internal WebGL rendering in Localization &amp; Depth 3D Studio</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout info">
  <div class="pd-callout-title">Exact Orthogonal Basis Conversions</div>
  <p style="margin-bottom:6px"><strong>Optical Camera → WPILib FLU:</strong> <code>(x_flu, y_flu, z_flu) = (z_opt, -x_opt, -y_opt)</code></p>
  <p style="margin-bottom:6px"><strong>WPILib FLU → Optical Camera:</strong> <code>(x_opt, y_opt, z_opt) = (-y_flu, -z_flu, x_flu)</code></p>
  <p style="margin-bottom:0"><strong>Optical → Depth3D Y-Up Viewport:</strong> <code>(x, -y, -z)</code> &nbsp;|&nbsp; <strong>FLU → Depth3D Y-Up Viewport:</strong> <code>(-y, z, -x)</code></p>
</div>`},{id:`pnp-ambiguity-fusion`,heading:`Multi-Tag PnP, Single-Tag IPPE Ambiguity, IMU Heading Fusion & Pose Estimator Tuning`,html:`
<h3>1. Multi-Tag PnP vs. Single-Tag IPPE Planar Ambiguity</h3>
<p>A single planar AprilTag viewed from afar produces <strong>two mathematically valid 3D poses</strong> (the classic Necker-cube mirror reflection across the camera ray) when solved with Infinitesimal Plane-Based Pose Estimation (IPPE). Eidos computes both candidate solutions with reprojection errors <code>e_1 ≤ e_2</code> and reports the <strong>ambiguity ratio</strong>:</p>
<p><code>ambiguity = e_1 / e_2 ∈ [0.0, 1.0]</code></p>
<ul>
  <li><strong>Single-Tag Rejection Policy:</strong>
    <ul>
      <li><code>ambiguity &lt; 0.15</code>: Unambiguous — safe to fuse (with distance-scaled standard deviation) up to <code>~3.5 m</code>.</li>
      <li><code>0.15 ≤ ambiguity ≤ 0.20</code>: Weak separation — inflate <code>xyStdDev</code> aggressively and distrust vision heading.</li>
      <li><code>ambiguity &gt; 0.20</code> or distance <code>&gt; 4.0 m</code>: <strong>Reject</strong> for unconstrained 6-DOF updates to prevent 1–2 meter pose teleports.</li>
    </ul>
  </li>
  <li><strong>Multi-Tag PnP (<code>eidos:geometry.pnp_multitag</code>):</strong> When two or more field tags are visible simultaneously, their corners form a non-coplanar (or wide-baseline) 3D constellation solved jointly via SQPnP + Levenberg-Marquardt. Planar flip ambiguity collapses to zero and translation noise drops roughly as <code>1 / √N_tags</code>, extending reliable range to <code>5.5–6.5 m</code>.</li>
</ul>
<h3>2. IMU Heading Fusion (Yaw-Constrained Solve)</h3>
<p>When only a single AprilTag is visible at <code>2.5 – 5.0 m</code>, supplying your robot's trusted gyro heading (from SystemCore / Pigeon / Raze's onboard 9-axis IMU) constrains the camera's world yaw before solving translation — the same geometric principle behind <strong>MegaTag2</strong>:</p>
<ul>
  <li>Locking world yaw (and roll/pitch ≈ 0° on flat carpet) eliminates the mirror-flip solution entirely, collapsing a fragile 6-DOF problem into a rock-solid 3-DOF translation solve <code>(x, y, z)</code>.</li>
  <li><strong>Timestamp Alignment Requirement:</strong> Always pair the vision measurement with the gyro heading sampled at the frame's exact capture timestamp (<code>timestamp_ns</code> minus network latency), not "now" — a <code>25 ms</code> mismatch during a <code>180°/s</code> spin injects <code>4.5°</code> of heading error (31 cm at 4 m!).</li>
  <li><strong>Never Feed Constrained Yaw Back into the Gyro:</strong> When fusing a yaw-constrained solve into WPILib's <code>SwerveDrivePoseEstimator</code>, pass a massive heading standard deviation (<code>thetaStdDev = 9_999_999.0</code> rad) so vision corrects <code>(X, Y)</code> cleanly without creating a positive feedback loop with the gyro.</li>
</ul>
<h3>3. Dynamic <code>SwerveDrivePoseEstimator</code> Standard-Deviation Tuning Formulas</h3>
<p>Static vision standard deviations (like a hardcoded <code>(0.1, 0.1, 0.1)</code>) either make the robot jitter violently on distant tags or ignore accurate close-range tags. Scale standard deviations dynamically with <strong>average tag distance squared (<code>d²</code>)</strong> (matching pinhole perspective sensitivity) and <strong>inverse tag count</strong>:</p>
<div class="pd-callout ok">
  <div class="pd-callout-title">Recommended FRC Vision Std-Dev Scaling Formulas</div>
  <p style="margin-bottom:6px"><strong>Multi-Tag Solve (<code>N ≥ 2</code>):</strong><br/>
  <code>xyStdDev = 0.025 × (d_avg²) / N</code> &nbsp;(meters, clamped to <code>≥ 0.03 m</code>)<br/>
  <code>thetaStdDev = 0.06 × (d_avg²) / N</code> &nbsp;(radians, or <code>9999999.0</code> when trusting gyro heading)</p>
  <p style="margin-bottom:0"><strong>Single-Tag Solve (<code>N = 1</code>, after rejecting <code>ambiguity &gt; 0.20</code>):</strong><br/>
  <code>xyStdDev = 0.065 × (d²) × (1 + 4 × ambiguity)</code> &nbsp;(meters)<br/>
  <code>thetaStdDev = 9999999.0</code> &nbsp;(never trust single-tag yaw during motion)</p>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Observation</th><th>Avg Distance <code>d</code></th><th>Calculated <code>xyStdDev</code></th><th>Calculated <code>thetaStdDev</code></th><th>Kalman Filter Behavior</th></tr></thead>
    <tbody>
      <tr><td><strong>3 Tags (Multi-Tag)</strong></td><td><code>1.5 m</code></td><td><code>0.03 m</code> (clamped)</td><td><code>0.045 rad</code> (2.6°)</td><td>Locks robot tightly to field walls within 2 frames</td></tr>
      <tr><td><strong>2 Tags (Multi-Tag)</strong></td><td><code>3.0 m</code></td><td><code>0.11 m</code></td><td><code>0.27 rad</code> (15.5°)</td><td>Smooth continuous drift correction with zero jitter</td></tr>
      <tr><td><strong>2 Tags (Multi-Tag)</strong></td><td><code>5.0 m</code></td><td><code>0.31 m</code></td><td><code>0.75 rad</code> (43°)</td><td>Gentle long-range pull; wheel odometry handles fast transients</td></tr>
      <tr><td><strong>1 Tag (<code>amb = 0.08</code>)</strong></td><td><code>2.0 m</code></td><td><code>0.34 m</code></td><td><code>∞</code> (gyro locked)</td><td>Safe translation correction; zero heading snap</td></tr>
      <tr><td><strong>1 Tag (<code>amb = 0.22</code>)</strong></td><td><code>3.5 m</code></td><td><em>Rejected</em></td><td><em>Rejected</em></td><td>Discarded before <code>addVisionMeasurement()</code></td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Dynamic Vision Std-Dev Fusion in WPILib SwerveDrivePoseEstimator`,tabs:[{lang:`java`,label:`VisionFusion.java`,code:`import edu.wpi.first.math.Matrix;
import edu.wpi.first.math.VecBuilder;
import edu.wpi.first.math.estimator.SwerveDrivePoseEstimator;
import edu.wpi.first.math.geometry.Pose2d;
import edu.wpi.first.math.numbers.N1;
import edu.wpi.first.math.numbers.N3;

public final class VisionFusion {
  private static final double MAX_SINGLE_TAG_AMBIGUITY = 0.20;
  private static final double MAX_SINGLE_TAG_DIST_M = 3.8;
  private static final double MAX_SPIN_RATE_RAD_S = Math.toRadians(360.0);

  public static void fuseMeasurement(
      SwerveDrivePoseEstimator estimator,
      Pose2d visionPose,
      double captureTimestampSec,
      int tagCount,
      double avgTagDistM,
      double singleTagAmbiguity,
      double robotOmegaRadPerSec,
      boolean yawConstrainedSolve) {

    // 1. Gate out bad geometry and extreme spin rates
    if (tagCount <= 0 || Math.abs(robotOmegaRadPerSec) > MAX_SPIN_RATE_RAD_S) return;
    if (tagCount == 1 && !yawConstrainedSolve) {
      if (singleTagAmbiguity > MAX_SINGLE_TAG_AMBIGUITY || avgTagDistM > MAX_SINGLE_TAG_DIST_M) {
        return;
      }
    }

    // 2. Compute distance-squared dynamic standard deviations
    double d2 = avgTagDistM * avgTagDistM;
    double xyStdDev;
    double thetaStdDev;

    if (tagCount >= 2) {
      xyStdDev = Math.max(0.03, 0.025 * d2 / tagCount);
      thetaStdDev = yawConstrainedSolve ? 9_999_999.0 : Math.max(0.04, 0.06 * d2 / tagCount);
    } else if (yawConstrainedSolve) {
      xyStdDev = Math.max(0.08, 0.045 * d2);
      thetaStdDev = 9_999_999.0; // Never feed yaw-constrained solve back into gyro heading
    } else {
      xyStdDev = Math.max(0.10, 0.065 * d2 * (1.0 + 4.0 * singleTagAmbiguity));
      thetaStdDev = 9_999_999.0;
    }

    Matrix<N3, N1> stdDevs = VecBuilder.fill(xyStdDev, xyStdDev, thetaStdDev);
    estimator.addVisionMeasurement(visionPose, captureTimestampSec, stdDevs);
  }
}`}]}},{id:`depth-3d-studio`,heading:`Results Depth & 3D Map Layer: Dense grid_b64 Unprojection, Stereo Physics & PLY Export`,html:`
<p>In the unified <strong>Results</strong> workspace, toggle the <strong>3D Map</strong> and <strong>Depth</strong> layers (while running <code>depth-live</code> or <code>mapping-3d-live</code>) to inspect monocular/stereo depth and 3D feature reconstruction right inside the main 3D viewport — paired with the live <strong>2D Turbo Depth Map</strong> card in the sidebar, <strong>Focus Map / Depth</strong> camera framing, and <strong>Export .PLY</strong> download.</p>
<h3>1. Dense <code>200×150</code> (<code>30,000</code>-Point) <code>grid_b64</code> Unprojection &amp; Reusable WebGL Ring Buffers</h3>
<p>Rather than transmitting verbose JSON XYZ arrays for dense scenes, Eidos streams compact inverse-depth <code>grid_b64</code> grids up to <strong><code>200×150</code> (<code>30,000</code> points/frame)</strong> alongside camera intrinsics (<code>fx</code>, <code>fy</code>, <code>cx</code>, <code>cy</code>) and an optional SE(3) <code>world_from_cam</code> pose transform:</p>
<ul>
  <li><strong>Zero-Alloc Client-Side Unprojection:</strong> <code>unprojectDepthGridInto()</code> decodes <code>grid_b64</code> directly into pre-allocated typed arrays, back-projects each valid pixel via pinhole intrinsics <code>(u - cx) · Z / fx</code>, <code>(v - cy) · Z / fy</code>, applies optional <code>world_from_cam</code> placement, and transforms into the Y-up WebGL viewport with zero per-frame heap allocations.</li>
  <li><strong>Reusable <code>150,000</code>-Point WebGL Ring Buffer:</strong> Unprojected frames stream straight into fixed-capacity GPU ring buffers holding up to <strong><code>150,000</code> accumulated points</strong> across <code>Live / 10f / 25f / 60f</code> temporal history without reallocating Three.js geometries. Combined with keep-alive demand-driven rendering, the 3D scene stays responsive at high depth rates while dropping to <code>0%</code> GPU usage when idle or hidden.</li>
</ul>
<h3>2. Stereo Epipolar Geometry &amp; Depth Error Sensitivity</h3>
<p>In a rectified horizontal stereo rig with focal length <code>f</code> (pixels) and optical baseline separation <code>B</code> (meters), a 3D point at depth <code>Z</code> shifts horizontally by disparity <code>d = u_left - u_right</code> pixels between the two eyes:</p>
<div class="pd-callout info">
  <div class="pd-callout-title">Stereo Depth &amp; Uncertainty Equations</div>
  <p style="margin-bottom:6px"><strong>Metric Depth from Disparity:</strong> &nbsp;<code>Z = (f × B) / d</code></p>
  <p style="margin-bottom:0"><strong>Depth Error Sensitivity (differentiating <code>dZ/dd</code>):</strong> &nbsp;<code>σ_Z = (Z² / (f × B)) × σ_d</code></p>
</div>
<p>Notice that stereo depth uncertainty grows <strong>quadratically with distance (<code>Z²</code>)</strong> and shrinks linearly with wider baseline <code>B</code> or higher focal length <code>f</code>. Assuming typical subpixel Semi-Global Block Matching (SGBM) disparity precision of <code>σ_d = 0.25 px</code> at <code>f = 450 px</code> (<code>640×480</code> per eye) and <code>d_max = 64 px</code>:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead>
      <tr>
        <th>Stereo Baseline <code>B</code></th>
        <th>Min Range <code>Z_min</code> (<code>d=64 px</code>)</th>
        <th>Error <code>σ_Z</code> @ 1.0 m</th>
        <th>Error <code>σ_Z</code> @ 2.0 m</th>
        <th>Error <code>σ_Z</code> @ 4.0 m</th>
        <th>Error <code>σ_Z</code> @ 6.0 m</th>
        <th>Best Application</th>
      </tr>
    </thead>
    <tbody>
      <tr><td><code>60 mm</code> (<code>0.06 m</code>)</td><td><code>0.42 m</code></td><td><code>±0.9 cm</code></td><td><code>±3.7 cm</code></td><td><code>±14.8 cm</code></td><td><code>±33.3 cm</code></td><td>Close-range intake &amp; manipulation (0.4–2.5 m)</td></tr>
      <tr><td><code>90 mm</code> (<code>0.09 m</code>)</td><td><code>0.63 m</code></td><td><code>±0.6 cm</code></td><td><code>±2.5 cm</code></td><td><code>±9.9 cm</code></td><td><code>±22.2 cm</code></td><td>General-purpose FRC 2026 REBUILT Hub, Bump &amp; obstacle mapping (0.7–4.0 m)</td></tr>
      <tr><td><code>120 mm</code> (<code>0.12 m</code>)</td><td><code>0.84 m</code></td><td><code>±0.5 cm</code></td><td><code>±1.9 cm</code></td><td><code>±7.4 cm</code></td><td><code>±16.7 cm</code></td><td>Mid-field defense avoidance &amp; 3D SLAM (1.0–6.0 m)</td></tr>
    </tbody>
  </table>
</div>
<h3>3. Side-by-Side (SBS) Stereo Auto-Detection &amp; Eye Alignment</h3>
<p>Dual-lens UVC stereo cameras stream both sensors concatenated horizontally into a single wide frame (for example, <code>2560×720</code> or <code>640×240</code>, aspect ratio <code>2.67:1</code> or <code>3.55:1</code>), whereas the computed stereo depth heatmap matches <strong>one rectified eye</strong> (<code>1280×720</code> or <code>320×240</code>). Atlas handles this automatically:</p>
<ul>
  <li><strong>Automatic SBS Detection:</strong> Whenever the live video feed's aspect ratio satisfies <code>naturalWidth / naturalHeight &gt; 2.1</code>, <code>computeStereoEyeCrop()</code> automatically crops the live background image to the <strong>Left Eye</strong> (<code>sx = 0, sw = w / 2</code>) so the depth heatmap aligns 1:1 pixel-for-pixel with the RGB/luma image, and shows an <strong>SBS Left</strong> pill in the HUD.</li>
  <li><strong>1-Click Left / Right Eye Swap:</strong> If your stereo module wires the right sensor into the left half of the USB frame (or your SGBM graph outputs right-eye-aligned disparity), click the HUD <strong>Swap Eye</strong> button to toggle between <code>Left</code> and <code>Right</code> (<code>sx = w / 2</code>) instantly without re-deploying the pipeline.</li>
</ul>
<h3>4. Live 2D Turbo Depth Map, 3D Cloud Alignment &amp; ASCII <code>.ply</code> Export</h3>
<ul>
  <li><strong>Live 2D Turbo Depth Map Card:</strong> Renders a live Turbo-colormapped 2D depth canvas with calibrated min/max meter bounds right inside the Results sidebar (with click-to-expand inspection) and clearly reports whether <code>depth-live</code> is running in <strong>Mono Depth</strong> or <strong>Stereo Depth</strong> mode.</li>
  <li><strong>Unified 3D Point Cloud &amp; Map Overlay:</strong> Transforms optical depth clouds (<code>+X right, +Y down, +Z forward</code>) and 3D feature maps directly into the robot's camera mount frame (or anchored Field Space) as crisp antialiased circular dots inside preallocated GPU buffers coalesced to 1 upload per animation frame. Click <strong>Focus Map / Depth</strong> to frame the live cloud instantly.</li>
  <li><strong>Standard ASCII <code>.ply</code> Export (MeshLab / CloudCompare / Blender):</strong> Click <strong>Export .PLY</strong> to download <code>&lt;board&gt;-depth-3d-map.ply</code> in standard <code>format ascii 1.0</code> with metric <code>float x y z</code> coordinates and per-vertex <code>uchar red green blue</code> colors:
    <ul>
      <li><strong>In CloudCompare:</strong> Drag-and-drop the <code>.ply</code> file → run <em>Tools → Clean → SOR filter</em> (<code>k = 12</code>, <code>nSigma = 1.5</code>) to strip floating edge speckles → use the <em>Point Picking</em> tool to verify real-world tape-measure distances directly in meters.</li>
      <li><strong>In MeshLab:</strong> Open <code>.ply</code> → <em>Filters → Normals, Curvatures and Orientation → Compute normals for point sets</em> (<code>k = 16</code>) → <em>Surface Reconstruction: Screened Poisson</em> to generate a watertight 3D mesh of your pit wall or field element.</li>
    </ul>
  </li>
</ul>`,media:[{file:`demo-depth-split.gif`,alt:`Inspect live 2D Turbo depth and 3D depth point cloud inside the unified Results workspace`,badge:`Walkthrough · Live Depth`,caption:`Walkthrough — Inspect the live 2D Turbo Depth Map and 3D Depth point cloud directly inside the unified Results scene.`},{file:`demo-results-split.gif`,alt:`Switch Field environments in the unified Results Field dropdown (FRC 2026 REBUILT, FTC 2027 BIOBUZZ, Open World Infinite)`,badge:`Walkthrough · Field Environments`,caption:`Walkthrough — Use the integrated Field ▾ dropdown to switch cleanly between FRC 2026 REBUILT, FTC 2027 BIOBUZZ, Empty Fields, and Open World Infinite.`},{file:`ui-depth3d.webp`,alt:`Atlas unified Results workspace showing live 3D Depth cloud and 2D Turbo depth preview`,badge:`Results · 3D Depth`,caption:`Unified Results workspace displaying live metric Depth point clouds and 2D Turbo depth preview alongside Field localization.`}],code:{title:`Exported ASCII PLY Point Cloud Structure`,tabs:[{lang:`bash`,label:`raze-front-depth-3d-map.ply`,code:`ply
format ascii 1.0
comment Generated by Atlas Depth & 3D Map Studio
element vertex 18432
property float x
property float y
property float z
property uchar red
property uchar green
property uchar blue
end_header
-0.4120 0.1850 -1.6240 48 182 224
-0.4015 0.1848 -1.6210 49 184 223
-0.3910 0.1845 -1.6185 50 186 221`}]}}]},{id:`atlas-led-studio`,section:`atlas`,title:`LED Studio, Named Animation Library & Graph LED Control`,lead:"Author named 16-LED animations in LED Studio, save them directly to Raze, and trigger or queue them cleanly from any Daedalus graph (`eidos:led.play`) or PDLib with strict single-winner arbitration.",keywords:[`led studio`,`led`,`eidos:led.play`,`named animations`,`queue`,`arbitration`,`pixel painter`,`timeline`,`zones`,`effects`,`ring`,`strip`,`matrix`,`lemnos.lights`,`priority`,`rgbw`],heroMedia:{file:`ui-led-studio.webp`,alt:`Atlas Pro LED Studio with ring simulator, effect controls, named animations library, and timeline`,badge:`Live Atlas UI`,caption:`Atlas LED Studio showing live hardware preview, named animation library, global brightness scale, queue status strip, and timeline authoring.`},sections:[{id:`studio-features`,heading:`Authoring Named Animations & Graph-Driven LED Control`,html:`
<p>On HeliOS, LED control is <strong>purely graph- and API-driven</strong>, with <strong>LED Studio</strong> serving as your interactive animation authoring library. Author a pattern or multi-keyframe timeline in LED Studio, save it by name straight to the board (<code>/data/helios/led-animations.json</code> via <code>led.animation.save</code>), and trigger or queue it by name from any vision graph using <strong><code>eidos:led.play</code> → <code>orion.publish("led.&lt;graph&gt;")</code></strong> or from robot code via PDLib:</p>
<ul>
  <li><strong>12 Shipped Dimmer Defaults + Unlimited Custom Animations:</strong> Every board ships with 12 camera-safe, promo-grade default animations (<code>idle</code>, <code>looking</code>, <code>target</code>, <code>tracking</code>, <code>mapping</code>, <code>ml_detect</code>, <code>calibrating</code>, <code>capture_ok</code>, <code>prometheus</code>, <code>fault</code>, <code>illuminate</code>, <code>off</code>). Save your own custom patterns or timelines by name directly from LED Studio's <strong>Save to Board by Name</strong> bar, preview with 1-click <strong>Play</strong> / <strong>Queue</strong>, or delete/restore shipped defaults anytime.</li>
  <li><strong>Queue Modes &amp; Global Board Brightness:</strong> Trigger animations with explicit queue modes — <code>replace</code>, <code>queue</code> (FIFO), <code>interrupt</code>, <code>once</code>, <code>clear</code>, or <code>release</code> — and set a persistent board-wide brightness scale (<code>5–100%</code> via <code>led.brightness.set</code>) right from LED Studio.</li>
  <li><strong>Live Active &amp; Queue Status Strip:</strong> Watch which graph/source currently owns the ring, its arbitration class and priority, waiting requests, and queued FIFO animations in real time (driven by <code>led.status</code>), while the <strong>Live on board</strong> 16-LED ring readback and Raze 3D diffuser mesh mirror physical hardware at 30–60 Hz.</li>
  <li><strong>Multi-Zone Layering, Pixel Painter &amp; Timelines:</strong> Partition the 16-LED RGBW ring (or auxiliary strips/matrices) into independent zones, paint individual pixels, sequence multi-step timelines with <em>Cut / Linear / Ease</em> transitions, and save them straight to the board for native on-device playback.</li>
</ul>
<h3>Single-Winner LED Arbitration Stack (<code>Board &lt; Graph &lt; Alert &lt; Illuminate &lt; Api</code>)</h3>
<p>HeliOS resolves concurrent LED requests with strict single-winner class/priority arbitration so high-priority alerts, camera illumination, and operator overrides never flicker or fight with vision graphs:</p>
<p><strong><code>Board (idle/default) &lt; Graph (eidos:led.play) &lt; Alert (faults/watchdog) &lt; Illuminate (lamp/dark) &lt; Api (Locate / direct PDLib)</code></strong></p>
<div class="pd-callout warn">
  <div class="pd-callout-title">Inspection &amp; Reflection Tip</div>
  Running Raze's 16-LED ring at 100% white brightness in front of glossy polycarbonate bumpers can cause internal glare back into wide-angle lenses. Keep board brightness at <code>20% – 40%</code> (plenty visible from the driver station) or hold <strong>Dark</strong> via LED Studio / CLI <code>atlas leds &lt;addr&gt; dark</code> during lens calibration.
</div>`,media:[{file:`demo-led-studio.gif`,alt:`Animated walkthrough of Pro LED Studio 16-LED ring patterns, Alliance Split, Timeline, and live Apply`,badge:`Walkthrough · LED Studio`,caption:`Walkthrough — Preview Rainbow Wave, Comet, and Alliance Split shaders on the 16-LED ring, inspect Timeline sequencing, and Apply live to hardware.`}],code:{title:`PDLib Robot Code & CLI Equivalent for LED Ring Control`,tabs:[{lang:`java`,label:`Java (PDLib LedRing)`,code:`import ca.pd.lib.LedRing;
import ca.pd.lib.Raze;

Raze frontRaze = new Raze("raze-front");
LedRing ring = frontRaze.leds();

// Switch LED ring patterns cleanly on vision lock transitions
if (tagCount >= 2) {
  ring.setSolid(0, 255, 80);                   // Emerald lock
} else if (tagCount == 1) {
  ring.setPattern("breathe", 245, 158, 11, 1.0); // Amber single-tag caution
} else {
  ring.setPattern("larson", 229, 72, 77, 1.0);   // Crimson searching scan
}`},{lang:`bash`,label:`CLI Equivalent: Dark Mode`,code:`# Immediately blank the LED ring during optical calibration or pit inspection
atlas leds raze-front dark`}]}}]},{id:`atlas-dashboards`,section:`atlas`,title:`Elastic, Glass & NetworkTables 4 Streaming`,lead:`Zero-config /CameraPublisher discovery, FMS 4 Mbps radio bandwidth budgeting, and AdvantageScope 3D Field struct streaming.`,keywords:[`elastic`,`glass`,`nt4`,`networktables`,`camerapublisher`,`mjpeg`,`advantagescope`,`stream`,`fps`,`bandwidth`,`fms`,`dashboard`],sections:[{id:`camerapublisher`,heading:`Zero-Config /CameraPublisher Discovery & FMS 4 Mbps Bandwidth Budget`,html:`
<p>Open <strong>System ▾ → Network &amp; NT4</strong> on any board in Atlas, enable NetworkTables 4 bridging, and enter your FRC team number (or controller IP). HeliOS immediately publishes every active camera and annotated pipeline preview under standard WPILib <code>/CameraPublisher/&lt;board-camera&gt;/streams</code>:</p>
<ul>
  <li><strong>Elastic &amp; Shuffleboard:</strong> Drag the camera widget straight from the NetworkTables tree — no manual IP addresses or port numbers required.</li>
  <li><strong>Decoupled Stream Rate vs. Pipeline Rate:</strong> Throttling the dashboard MJPEG preview has <strong>zero impact</strong> on your on-board AprilTag or AI frame rate. Styx runs the Daedalus CV graph at full <code>100–120 FPS</code> while downsampling/throttling the separate HTTP MJPEG preview encoder for the driver station.</li>
  <li><strong>AdvantageScope 3D Field:</strong> Subscribe to WPILib <code>Pose3d</code> / <code>Pose2d</code> struct topics published by your robot code or HeliOS NT4 bridge to replay synchronized robot poses, per-camera estimates, and target sightlines alongside WPILOG match telemetry.</li>
</ul>
<h3>FMS 4 Mbps Radio Bandwidth Budget Table</h3>
<p>The FRC Field Management System (FMS) enforces a strict <strong>4.0 Mbps</strong> total bandwidth cap per robot across driver station telemetry, NetworkTables, and all camera streams combined. Budget no more than <strong>1.5 – 2.0 Mbps total</strong> for video so control packets never queue:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Dashboard Stream Setting</th><th>Query Override</th><th>Approx. Bitrate</th><th>FMS Safety Verdict</th></tr></thead>
    <tbody>
      <tr><td><code>320×200 @ 15 FPS, Q=55</code></td><td><code>?width=320&amp;fps=15&amp;quality=55</code></td><td><code>~0.35 – 0.55 Mbps</code></td><td><strong>Ideal for 2–3 simultaneous driver cameras</strong></td></tr>
      <tr><td><code>480×300 @ 20 FPS, Q=60</code></td><td><code>?width=480&amp;fps=20&amp;quality=60</code></td><td><code>~0.90 – 1.30 Mbps</code></td><td><strong>Recommended single primary driver view</strong></td></tr>
      <tr><td><code>640×400 @ 30 FPS, Q=75</code></td><td><code>?width=640&amp;fps=30&amp;quality=75</code></td><td><code>~2.40 – 3.40 Mbps</code></td><td><strong>Pit / practice only</strong> — risks FMS throttling if paired with a second stream</td></tr>
      <tr><td><code>1280×800 @ 30 FPS, Q=85</code></td><td><em>Uncapped</em></td><td><code>~6.50 – 9.00 Mbps</code></td><td><strong>Exceeds 4 Mbps FMS limit</strong> — will cause NT4 lag &amp; dropped frames on field</td></tr>
    </tbody>
  </table>
</div>`,media:[{file:`demo-telemetry-grid.gif`,alt:`Animated walkthrough of Telemetry Grid Drive and Vision dashboards, Topics drawer, and live hardware charts`,badge:`Walkthrough · Telemetry Grid`,caption:`Walkthrough — Monitor Drive & Vision dashboards in Telemetry Grid, add live topics/widgets, and inspect high-rate hardware charts with crosshair hover.`}],visual:{id:`elasticCameraPublisher`,caption:`Figure 8 — Automatic /CameraPublisher stream announcement and FMS-safe bandwidth throttling to Elastic, Glass, and AdvantageScope.`},code:{title:`NT4 /CameraPublisher Topics & AdvantageScope Struct Logging`,tabs:[{lang:`json`,label:`NT4 Published Keys`,code:`{
  "/CameraPublisher/raze-front-cam0/streams": [
    "mjpg:http://raze-front.local:5800/stream/cam0?width=480&fps=15&quality=60"
  ],
  "/CameraPublisher/raze-front-cam0/mode": "480x300 MJPEG 15 fps",
  "/CameraPublisher/raze-front-cam0/connected": true,
  "/HeliOS/raze-front/apriltag-live/fps": 100.0,
  "/HeliOS/raze-front/apriltag-live/tag_count": 2,
  "/HeliOS/raze-front/apriltag-live/robot_pose3d": "<WPILib Pose3d struct>"
}`}]}}]},{id:`atlas-diagnostics`,section:`atlas`,title:`Diagnostics, Live Logs & Crash Telemetry`,lead:`Inspect live systemd journals, supply rails, thermal throttling, dropped frames, and export selective local diagnostics bundles (.zip) for rapid offline pit triage and support.`,keywords:[`diagnostics`,`logs`,`journal`,`journalctl`,`zip`,`bundle`,`export`,`pstore`,`watchdog`,`telemetry`,`health`,`thermal`,`power`,`triage`,`troubleshoot`],heroMedia:{file:`ui-diagnostics.webp`,alt:`Atlas Diagnostics workspace with live service logs, system vitals, and export bundle`,badge:`Live Atlas UI`,caption:`Atlas Diagnostics panel streaming live Lemnos, Styx, Daedalus, and Orion journals alongside board vitals and 1-click bundle export.`},sections:[{id:`one-click-bundle`,heading:`Live Diagnostics in Atlas UI (System ▾ → Logs & Hardware) & Selective Bundle Export`,html:`
<p>Before swapping a board or filing a support report in the pits, inspect live health right inside Atlas's <strong>System ▾</strong> dropdown:</p>
<ol class="pd-steps">
  <li><strong>Inspect Live Telemetry (<code>System ▾ → Hardware</code>):</strong> Check real-time supply rail voltage, board temperature, CPU load, memory headroom, and enumerated cameras.</li>
  <li><strong>Stream Service Journals (<code>System ▾ → Logs</code>):</strong> Filter live <code>journalctl</code> output by unit (<code>lemnosd</code>, <code>styx</code>, <code>daedalusd</code>, <code>oriond</code>) to spot frame drops, watchdog rollbacks, or network link resets immediately — or open <strong>System ▾ → Updates &amp; Slots</strong>, <strong>Network &amp; NT4</strong>, <strong>Files &amp; Models</strong>, or <strong>Terminal</strong> for deeper administration.</li>
  <li><strong>Export a Local Diagnostics Bundle (<code>.zip</code>):</strong> Click <strong>Export Diagnostics</strong> (from <strong>Overview</strong>, <strong>System ▾ → Logs</strong>, App Logs, or <code>Ctrl+K → Export Diagnostics</code>). Atlas opens the 6-section selective export modal where you can target either a <strong>single board</strong> or the <strong>Entire Fleet</strong>. Atlas builds the archive strictly locally — it <strong>never uploads diagnostics automatically</strong>.</li>
</ol>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Archive Path inside <code>atlas-diagnostics-&lt;scope&gt;-&lt;ts&gt;.zip</code></th><th>Modal Toggle</th><th>Exact Contents &amp; Diagnostic Value</th></tr></thead>
    <tbody>
      <tr><td><code>summary.json</code></td><td><em>Always included</em></td><td>Atlas app version, Desktop vs. Web mode, host OS/arch, UTC timestamp, target board scope, and manifest of included sections.</td></tr>
      <tr><td><code>device-logs/&lt;board&gt;-logs.txt</code></td><td><strong>Device Logs</strong></td><td>Filtered <code>journalctl</code> service journals for <code>lemnosd</code>, <code>styx</code>, <code>daedalusd</code>, and <code>oriond</code>, plus kernel <code>pstore</code> / crash ring buffers if an unexpected reset occurred.</td></tr>
      <tr><td><code>hardware/&lt;board&gt;-hardware.json</code></td><td><strong>Hardware Inventory</strong></td><td>Live board vitals snapshot: supply bus voltage/current/wattage history, CPU &amp; board thermals, A/B slot versions &amp; boot counters, watchdog last-boot reason, systemd unit health, enumerated cameras, and LED ring state.</td></tr>
      <tr><td><code>orion/settings.json</code>, <code>inventory.json</code>, <code>scan.json</code>, <code>jobs.json</code>, <code>&lt;board&gt;-actions.json</code></td><td><strong>Orion / Network State</strong></td><td>Complete Orion discovery state, transport reachability, advertised board actions, active background jobs, and gateway/tether bindings.</td></tr>
      <tr><td><code>pipelines/pipelines.json</code></td><td><strong>Pipelines</strong></td><td>Active and saved Daedalus <code>GraphDoc</code> JSON definitions, camera bindings, and operator parameter overrides.</td></tr>
      <tr><td><code>calibration/calibration.json</code></td><td><strong>Calibration</strong></td><td>Persisted camera intrinsic matrices (<code>fx, fy, cx, cy, k1..k3, p1..p2</code>), reprojection RMS, and WPILib FLU mounting extrinsics.</td></tr>
      <tr><td><code>atlas-logs/atlas.log</code></td><td><strong>Atlas Logs</strong></td><td>Desktop application log ring including every failed RPC call, UI error boundary trace, and user action breadcrumbs.</td></tr>
    </tbody>
  </table>
</div>`,media:[{file:`demo-diagnostics-bundle.gif`,alt:`Open System menu Logs to inspect live systemd unit logs and export a 1-click Diagnostics Bundle (.zip)`,badge:`Walkthrough · Logs & Diagnostics`,caption:`Walkthrough — Open System ▾ → Logs to inspect real-time systemd unit output and export a 1-click offline Diagnostics Bundle (.zip).`}],visual:{id:`diagnosticsFlow`,caption:`Figure 9 — Diagnostics collection flow across Lemnos, Styx, Daedalus, Orion, and kernel pstore.`}},{id:`offline-triage-and-sharing`,heading:`Offline Pit Triage Checklist & Sharing Bundles for Support`,html:`
<p>Every file inside the ZIP is plain UTF-8 text or pretty-printed JSON so your software lead can inspect it completely offline in the pits with any editor or the CLI equivalent below:</p>
<ol class="pd-steps">
  <li><strong>Check Power &amp; Brownouts First (<code>System ▾ → Hardware</code> / <code>hardware/&lt;board&gt;-hardware.json</code>):</strong> Look at the <code>health</code> and <code>hardware</code> supply voltage readings. Any supply dip below <strong><code>5.0 V</code></strong> during heavy drivetrain current draw or an intermittent power connection explains sudden reboots and camera drops immediately.</li>
  <li><strong>Check A/B Slot &amp; Watchdog Reason (<code>System ▾ → Updates &amp; Slots</code>):</strong> Inspect <code>slots</code> and <code>units</code>. If <code>last_boot</code> shows a watchdog rollback or a failed systemd unit (anything other than <code>active</code>), the board automatically reverted to protect your match — check <code>device-logs/&lt;board&gt;-logs.txt</code> around the prior boot boundary.</li>
  <li><strong>Check Thermals &amp; Frame Drops (<code>System ▾ → Logs</code>):</strong> Verify board temperature stays clear of thermal throttling and scan <code>device-logs</code> for <code>styx</code> frame-drop warnings or USB bandwidth resets.</li>
  <li><strong>Verify Calibration &amp; Pipeline Drift:</strong> Diff <code>calibration/calibration.json</code> and <code>pipelines/pipelines.json</code> against your known-good pit backup to catch accidental exposure changes, wrong <code>tag_size_m</code>, or swapped camera IDs.</li>
</ol>
<div class="pd-callout info">
  <div class="pd-callout-title">How to Share a Bundle for Fast Engineering Support</div>
  Attach the unmodified <code>atlas-diagnostics-&lt;scope&gt;-&lt;ts&gt;.zip</code> file along with four lines of context: <strong>(1)</strong> exact wall-clock time or match number of the incident, <strong>(2)</strong> which board(s) and transport (Passive PoE, DC-in + Ethernet, USB-C, or simultaneous multi-source) were in use, <strong>(3)</strong> what changed right before it happened (OTA update, lens swap, new pipeline), and <strong>(4)</strong> the observed LED ring color/pattern if the board stopped responding.
</div>`,code:{title:`CLI Equivalent: Quick Offline Triage on an Exported Diagnostics Bundle`,tabs:[{lang:`bash`,label:`CLI: Inspect ZIP Offline`,code:`# Unzip the local support archive into a working folder
unzip atlas-diagnostics-raze-front-1739218400000.zip -d ./triage-q42

# 1. Check board summary, active slot, and failed systemd units
jq '{id, slots, units: [.units[]? | select(.state != "active")]}' \\
  ./triage-q42/hardware/raze-front-hardware.json

# 2. Scan board journals for brownouts, watchdog events, or Styx/Daedalus errors
grep -Ei "brownout|undervolt|watchdog|rollback|error|panic|dropped" \\
  ./triage-q42/device-logs/raze-front-logs.txt | tail -n 40

# 3. Check Atlas Desktop failed RPCs or UI errors
grep -Ei "err|fail|timeout" ./triage-q42/atlas-logs/atlas.log | tail -n 30`}]}}]},{id:`atlas-cli`,section:`atlas`,title:"Atlas CLI Reference (`atlas`)",lead:`Scriptable command-line workflows for headless pit automation, fleet OTA updates, verified USB bootloader flashing, A/B slot control, Orion gateways, and continuous health monitoring.`,keywords:[`cli`,`atlas ls`,`atlas flash`,`atlas slots`,`atlas doctor`,`atlas controller`,`atlas gateway`,`atlas tunnel`,`atlas rollback`,`atlas console`,`atlas usb-boot`,`atlas image`,`atlas leds`],sections:[{id:`cli-commands`,heading:`Complete Command Reference`,html:`
<p>Every action available in Atlas Desktop is backed by the same Rust core exposed through the <code>atlas</code> CLI. Pass <code>--json</code> to any inspection or flashing command for machine-readable output in CI scripts or pre-match pit checklists:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Command</th><th>Purpose &amp; Key Flags</th></tr></thead>
    <tbody>
      <tr><td><code>atlas ls</code></td><td>Discover all Orion nodes, USB bootloader devices, and controllers. Flags: <code>--gateway &lt;addr&gt;</code>, <code>--json</code>.</td></tr>
      <tr><td><code>atlas flash</code></td><td>Flash a verified HeliOS image over USB bootloader or OTA. Flags: <code>--image &lt;file.img[.xz]&gt;</code>, <code>--device &lt;serial|path&gt;</code>, <code>--sha256 &lt;hex&gt;</code>, <code>--fresh</code>, <code>--lemnos-flasher &lt;folder&gt;</code>, <code>--no-restart</code>, <code>--backup-data &lt;dir&gt;</code>, <code>--json</code>.</td></tr>
      <tr><td><code>atlas slots &lt;dev&gt;</code></td><td>Manage A/B OS slots: <code>list</code>, <code>install &lt;file&gt;</code>, <code>trial &lt;slot&gt;</code>, <code>confirm &lt;slot&gt;</code>, <code>remove &lt;slot&gt;</code>, <code>rollback</code>.</td></tr>
      <tr><td><code>atlas last-boot &lt;dev&gt;</code></td><td>Query the previous boot outcome, active slot, and any watchdog rollback cause (<code>--json</code>).</td></tr>
      <tr><td><code>atlas rollback &lt;dev&gt;</code></td><td>Immediately arm rollback to the alternate healthy slot and reboot (<code>--json</code>).</td></tr>
      <tr><td><code>atlas usb-boot &lt;dev&gt;</code></td><td>Reboot a running board into USB bootloader mode without pressing the physical BOOT button.</td></tr>
      <tr><td><code>atlas doctor [usb]</code></td><td>Diagnose host USB permissions, network links, Orion reachability, and board health. Flags: <code>--gateway &lt;addr&gt;</code>, <code>--watch &lt;secs&gt;</code>.</td></tr>
      <tr><td><code>atlas controller</code></td><td>Manage WPILib SystemCore packages &amp; fleet flashing: <code>status</code>, <code>install</code>, <code>remove</code>, <code>products</code>, <code>boards</code>, <code>flash</code>.</td></tr>
      <tr><td><code>atlas gateway</code></td><td>Run a local Orion gateway bridge (<code>--port 9210</code>, <code>--lan</code>, <code>--bind &lt;ip:port&gt;</code>) or check <code>atlas gateway status</code>.</td></tr>
      <tr><td><code>atlas tunnel &lt;addr&gt;</code></td><td>Forward a remote Orion node to a local port (<code>--port 9210</code>, <code>--lan</code>, <code>--listen &lt;ip:port&gt;</code>).</td></tr>
      <tr><td><code>atlas image &lt;file&gt;</code></td><td>Inspect and validate a HeliOS <code>.img</code> / <code>.img.xz</code> artifact's manifest, target family, and <code>--sha256</code>.</td></tr>
      <tr><td><code>atlas leds &lt;addr&gt; dark</code></td><td>Immediately blank a board's LED ring (e.g., for match inspection or dark-field calibration).</td></tr>
      <tr><td><code>atlas console --board &lt;s&gt;</code></td><td>Inspect low-level board diagnostics: <code>slots</code>, <code>watchdog</code>, or <code>uptime</code>.</td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Common Pit Automation, Fleet OTA & Gateway Workflows`,tabs:[{lang:`bash`,label:`Fleet Inspection & OTA`,code:`# 1. List every Raze and SystemCore on the robot network (JSON for scripts)
atlas ls --json | jq '.[] | {id, shown, version, reach}'

# 2. Verify an image manifest and SHA-256 digest before touching the fleet
atlas image helios-raze-2027.1.img.xz

# 3. Install into inactive slot, trial-boot, verify health, and confirm
atlas slots raze-front install helios-raze-2027.1.img.xz
atlas slots raze-front list
atlas last-boot raze-front --json

# 4. Run continuous pit network/USB health monitor for 60 seconds
atlas doctor --watch 60`},{lang:`bash`,label:`Recovery Flash & Backup`,code:`# Back up /data (calibrations + pipelines + models) before a full wipe
atlas flash --backup-data ./pit-backup-raze-front --device raze-front

# Reboot a running Raze straight into USB bootloader mode remotely
atlas usb-boot raze-front

# Flash the board: a running one keeps /data; one in USB boot (or with --fresh) is replaced whole, /data included
atlas flash --image helios-raze-2027.1.img.xz --device raze-front`},{lang:`bash`,label:`Pit Gateway & Remote Tunnel`,code:`# Share a USB-tethered board with a second pit laptop on the local LAN
atlas gateway --lan --port 9210

# From the second laptop, query and control boards through the pit gateway
atlas ls --gateway 192.168.1.42:9210

# Forward a single robot board across an isolated subnet to localhost:9210
atlas tunnel 10.42.19.11 --listen 127.0.0.1:9210`}]}}]},{id:`atlas-troubleshooting`,section:`atlas`,title:`Troubleshooting & Emergency Recovery`,lead:`Fast symptom-to-root-cause decision matrices for pit emergencies: discovery, power brownouts, AprilTag jitter, stereo depth dropouts, AI latency, and A/B slot / USB bootloader recovery.`,keywords:[`troubleshooting`,`recovery`,`brownout`,`not found`,`jitter`,`no tags`,`rollback`,`usb`,`bootloader`,`dhcp`,`fms`,`stereo`,`sbs`,`tflite`],sections:[{id:`symptom-matrix`,heading:`Pit Symptom → Root Cause → Immediate Fix Matrix`,html:`
<h3>Networking, Power &amp; Boot Recovery</h3>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Most Likely Cause</th><th>Immediate Pit Fix</th></tr></thead>
    <tbody>
      <tr><td><strong>Board missing from Atlas Devices list</strong></td><td>Host firewall blocking UDP mDNS/Orion, wrong VLAN, or unpowered Ethernet without Passive PoE / DC / USB-C power</td><td>Check LED ring power state; plug in directly over USB-C (<code>10.99.x.x</code>) to inspect in Atlas immediately (Raze supports simultaneous USB-C + Passive PoE + DC-in via diode OR-ing), or run CLI <code>atlas doctor</code> to check host interfaces.</td></tr>
      <tr><td><strong>Random reboots under swerve acceleration</strong></td><td>Supply voltage dipping below <code>5.0 V</code> during heavy drivetrain current draw, or an intermittent power connection</td><td>Open <strong>System ▾ → Hardware</strong> (or check <code>hardware/&lt;board&gt;-hardware.json</code> in an exported Diagnostics bundle) to inspect the supply voltage history and confirm your DC-in, Passive PoE, or USB-C supply stays cleanly regulated at or above <code>5.0 V</code> under load.</td></tr>
      <tr><td><strong>OTA update won't boot after mid-flash power loss</strong></td><td>Interrupted write or corrupted trial rootfs</td><td>Power-cycle twice; HeliOS hardware watchdog automatically reverts to the last confirmed A/B slot (check status in <strong>System ▾ → Updates &amp; Slots</strong>). If both slots are damaged, hold the left-side <strong>BOOT</strong> button while connecting USB-C and flash from Atlas Desktop's <strong>Recovery / Bootloader</strong> card (or CLI <code>atlas flash</code>).</td></tr>
      <tr><td><strong>PDLib returns <code>STALE</code> or throws <code>SignalException</code></strong></td><td>Board rebooting, hostname mismatch, or pipeline stopped</td><td>Check <code>signal.getStatus()</code>; verify hostname matches Atlas (e.g., <code>raze-front</code>), confirm solid Ethernet link LED, and check the <code>N live ▾</code> switcher in <strong>Cameras &amp; Pipelines</strong> shows the expected graph running.</td></tr>
    </tbody>
  </table>
</div>
<h3>Vision, Calibration, Stereo &amp; AI Performance</h3>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Most Likely Cause</th><th>Immediate Pit Fix</th></tr></thead>
    <tbody>
      <tr><td><strong>AprilTags drop whenever robot strafes or rotates</strong></td><td>Exposure too long (&gt;2.5 ms) causing &gt;2 px motion blur, or auto-exposure oscillating under arena LEDs</td><td>Open <strong>Cameras &amp; Pipelines → Camera Controls</strong>, lock <strong>Manual Exposure</strong> to <code>0.8 – 1.5 ms</code>, and raise <strong>Analog Gain</strong> to <code>4 – 8 dB</code>; verify blur formula <code>v·t_exp·f/Z &lt; 1.5 px</code>.</td></tr>
      <tr><td><strong>3D pose drifts 10–25 cm as robot drives away from tag</strong></td><td>Scale error in ChArUco <code>square_size_m</code>, focus ring bumped after calibration, or 2°+ mount pitch/yaw error</td><td>Verify printed ChArUco size with calipers, re-calibrate in <strong>Calibration</strong> (&lt;0.35 px RMS), run <strong>1-Click Optical Mount Solve</strong> in <strong>Results → 3D Field &amp; Localization</strong>, and confirm in <strong>Camera POV</strong> video overlay.</td></tr>
      <tr><td><strong>Single-tag pose flips 180° or teleports 1 m on field</strong></td><td>Unfiltered single-tag IPPE planar ambiguity (<code>e1/e2 &gt; 0.20</code>)</td><td>Reject single-tag updates with <code>ambiguity &gt; 0.20</code> or distance <code>&gt; 3.8 m</code>, enable IMU yaw-constrained fusion, and use distance-squared <code>xyStdDev</code> scaling.</td></tr>
      <tr><td><strong>Depth Overlay looks stretched 2× or misaligned with objects</strong></td><td>Side-by-side (SBS) stereo camera swapped left/right eye or forced to Full mode</td><td>Verify the stereo camera uses a <code>&gt; 2.1:1</code> SBS mode in <strong>Cameras &amp; Pipelines → Camera Controls</strong> and inspect alignment in the unified <strong>Results</strong> workspace (<strong>Depth</strong> layer &amp; <strong>Camera POV → 3D Overlay</strong>).</td></tr>
      <tr><td><strong>AI detector runs &lt;10 FPS or <code>Infer</code> dominates ML timing bar</strong></td><td>FP32 model instead of INT8, oversized 640×640 input, or unsupported op breaking Coral Edge TPU delegation</td><td>Quantize to full-integer <code>UINT8/INT8</code> at <code>320×320</code>, upload via <strong>System ▾ → Files &amp; Models</strong> (select from the <strong>Pipeline Controls</strong> dropdown), and inspect the <strong>Prep / H2D / Infer / D2H / Post</strong> timing strip in <strong>Simple → Live Output</strong> to isolate CPU preprocessing vs. delegate inference.</td></tr>
      <tr><td><strong>Dashboard video lags or causes NT4 telemetry stalls on FMS</strong></td><td>Uncapped high-res MJPEG stream exceeding the 4.0 Mbps FMS radio limit</td><td>Open <strong>System ▾ → Network &amp; NT4</strong> and cap dashboard stream to <code>?width=480&amp;fps=15&amp;quality=60</code> (~1 Mbps); on-board CV continues at full 100 FPS unaffected.</td></tr>
    </tbody>
  </table>
</div>`}]}],i=[{id:`nodes-execution`,section:`nodes`,title:`Daedalus Graph Execution & Zero-Alloc Design`,lead:`How Daedalus schedules directed acyclic vision graphs in steady-state zero-allocation memory with deterministic latency.`,keywords:[`daedalus`,`eidos`,`graph`,`dag`,`zero alloc`,`ports`,`types`,`latency`,`hot deploy`,`scheduler`],sections:[{id:`dag-runtime`,heading:`Execution Model & Typed Port Contracts`,html:`
<p>Every vision pipeline on HeliOS runs inside <code>daedalusd</code> as a compiled Directed Acyclic Graph (DAG) composed of built-in <strong>Eidos</strong>, <strong>Styx</strong>, <strong>Lemnos</strong>, and <strong>HeliOS</strong> nodes:</p>
<ul>
  <li><strong>Zero Steady-State Allocations:</strong> Frame buffers, binary masks, and scratch arenas are pre-allocated once on graph activation and recycled across frames, keeping tail latency tight at 60–120 FPS.</li>
  <li><strong>Strong Port Typing:</strong> Wires connect matching port types (<code>Frame</code>, <code>Mask</code>, <code>Detections</code>, <code>Pose</code>, <code>Scalar</code>, <code>Bool</code>, <code>Contours</code>, <code>Bytes</code>). Type mismatches are rejected before deployment.</li>
  <li><strong>Atomic Hot-Swap:</strong> Deploying an edited graph compiles the new DAG in the background and swaps frame ownership cleanly on the next shutter boundary with zero dropped Orion/NT4 sessions.</li>
  <li><strong>Timestamp Preservation:</strong> Every camera frame carries its hardware capture timestamp (<code>capture_ns</code>) through every downstream filter, detector, and pose solver so PDLib receives exact latency-compensated timestamps.</li>
</ul>`,media:[{file:`demo-graph-editor.gif`,alt:`Switch from Simple View to the visual DAG Graph Editor and inspect typed nodes and wires`,caption:`Walkthrough — Switch from Simple View to the visual DAG Graph Editor and inspect typed nodes & parameters.`,badge:`Walkthrough · Graph Editor`}]},{id:`naming-conventions`,heading:`Node Namespace Conventions`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Namespace</th><th>Domain</th><th>Examples</th></tr></thead>
    <tbody>
      <tr><td><code>styx.*</code></td><td>Camera capture, stereo pairing, lens undistortion &amp; MJPEG ingestion</td><td><code>styx.camera_source</code>, <code>styx.stereo_source</code>, <code>styx.mjpeg_source</code></td></tr>
      <tr><td><code>eidos:*</code></td><td>Core computer vision, geometry, fiducials, stereo/mono depth, 3D mapping, multi-pose fusion &amp; graph LED control</td><td><code>eidos:detectors.aruco_tracked</code>, <code>eidos:depth.stereo_sgbm</code>, <code>eidos:localization.multi_pose_fuse</code>, <code>eidos:led.play</code></td></tr>
      <tr><td><code>lemnos.*</code></td><td>On-board hardware sensors &amp; actuators (IMU, orientation, power, thermal, LEDs)</td><td><code>lemnos.imu</code>, <code>lemnos.orientation</code>, <code>lemnos.lights</code></td></tr>
      <tr><td><code>helios.*</code></td><td>Cross-board Orion &amp; NetworkTables 4 ingestion sources</td><td><code>helios.nt4_limelight_source</code>, <code>helios.nt4_photonvision_source</code>, <code>helios.orion_pose_source</code></td></tr>
    </tbody>
  </table>
</div>`},{id:`execution-budgets`,heading:`Expected Execution Budgets (µs) & Frame-Rate Headroom`,html:`
<p>To sustain a steady <strong>100 FPS</strong> (<code>10,000 µs</code> frame period) or <strong>60 FPS</strong> (<code>16,667 µs</code> frame period) without dropping shutter frames, budget every active stage in your DAG with at least <strong>25% headroom</strong> for OS scheduling, HUD encoding, and Orion telemetry serialization:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Pipeline Stage / Operator</th><th>Resolution</th><th>Expected Budget (µs)</th><th>Notes &amp; Scaling Factor</th></tr></thead>
    <tbody>
      <tr><td><code>styx.camera_source</code> (DMA capture)</td><td><code>1280×800</code></td><td><code>120 – 220 µs</code></td><td>Zero-copy buffer handoff; CPU cost is metadata + timestamping only.</td></tr>
      <tr><td><code>eidos:color.to_luma</code> / <code>geometry.crop</code></td><td><code>1280×800</code></td><td><code>180 – 340 µs</code></td><td>SIMD NEON pass; cropping before conversion cuts downstream cost linearly with area.</td></tr>
      <tr><td><code>eidos:color.convert</code> (HSV) + <code>color.mask</code></td><td><code>1280×520</code> (ROI)</td><td><code>480 – 780 µs</code></td><td>Scales linearly with ROI pixel count; keep ceiling cropped out for intake cameras.</td></tr>
      <tr><td><code>eidos:mask.morphology</code> (5×5 open/close)</td><td><code>1280×520</code> (ROI)</td><td><code>260 – 450 µs</code></td><td>Separable 1D passes; kernel size &gt;7×7 increases cost without improving game-piece accuracy.</td></tr>
      <tr><td><code>eidos:detectors.aruco_tracked</code> (tracked ROI)</td><td><code>1280×800</code></td><td><code>1,450 – 2,200 µs</code></td><td>Re-acquires 1–4 locked tags inside padded local windows; full-frame rescan runs every Nth frame (<code>2,900 – 4,100 µs</code>).</td></tr>
      <tr><td><code>eidos:aruco.multi_tag_pose</code> + <code>imu_fuse</code></td><td>1–6 tags</td><td><code>90 – 240 µs</code></td><td>Iterative LM refinement converges in 4–8 iterations; negligible compared to pixel stages.</td></tr>
      <tr><td><code>eidos:depth.stereo_sgbm</code> (64 disp)</td><td><code>640×360</code> / eye</td><td><code>3,800 – 5,400 µs</code></td><td>Scales with <code>width × height × num_disparities</code>; downscale stereo eyes before SGBM for 60 FPS.</td></tr>
      <tr><td><code>eidos:ml.classify</code> (INT8 MobileNet 128²)</td><td><code>128×128</code> patch</td><td><code>950 – 2,200 µs</code></td><td>~<code>950 µs</code> on Edge TPU NPU, ~<code>2,100 µs</code> on multi-threaded CPU NEON.</td></tr>
      <tr><td><code>eidos:ml.yolo_detect</code> (INT8 YOLOv8n 320²)</td><td><code>320×320</code></td><td><code>4,200 – 13,500 µs</code></td><td>~<code>4,200 µs</code> delegated to Edge TPU NPU; ~<code>12,000 – 13,500 µs</code> on CPU NEON.</td></tr>
      <tr><td><code>eidos:draw.*</code> (HUD overlay)</td><td><code>1280×800</code></td><td><code>180 – 420 µs</code></td><td>Skipped automatically when no Atlas/Elastic stream subscriber is attached.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout"><strong>Budgeting Rule of Thumb:</strong> If total steady-state graph time exceeds <code>8,000 µs</code> at 100 FPS, either narrow the vertical ROI with <code>eidos:geometry.crop</code>, raise <code>full_scan_interval</code> on <code>aruco_tracked</code>, or drop camera capture to <code>60 FPS</code> so queue latency never builds up.</div>`}]},{id:`presets`,section:`nodes`,title:`Built-In Turnkey Pipeline Presets`,lead:`Six pure Orion In / Orion Out production graphs built directly into HeliOS and Atlas — deploy in one click, run concurrently on one sensor, or fork as your custom starting point.`,keywords:[`presets`,`apriltag-live`,`localization-live`,`features-live`,`mapping-3d-live`,`depth-live`,`ml-live`,`eidos:led.play`],sections:[{id:`preset-table`,heading:`Preset Catalog (Pure Orion In / Orion Out)`,html:`
<p>Every turnkey preset uses a clean <strong>Orion In / Orion Out</strong> topology — reading sensors or upstream Orion topics via <code>Orion Subscribe</code> and publishing typed results directly via <code>Orion Publish</code> (and optional <code>eidos:led.play</code> → <code>orion.publish("led.&lt;graph&gt;")</code> for graph-driven LED animations):</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Preset ID</th><th>Inputs &amp; Topology</th><th>Primary Orion Outputs</th><th>Typical Role</th></tr></thead>
    <tbody>
      <tr><td><code>apriltag-live</code></td><td>Single global-shutter camera (Raze or UVC) → AprilTag Detector group → Orion Publish</td><td><code>vision.apriltag-live.detections</code>, <code>refined_corners</code>, <code>poses</code></td><td>Pure 100–120 FPS Tag36h11 detection feeding Robot/Tag/Camera POV and downstream localization</td></tr>
      <tr><td><code>localization-live</code></td><td><code>Orion Subscribe</code> (local or peer Raze tags/poses) + <code>field.tag_map</code> → Tag Field Solver + <code>multi_pose_fuse</code></td><td><code>vision.localization-live.robot_pose</code>, <code>camera_pose</code></td><td>Multi-source 6-DOF pose fusion across cameras/boards (add extra cameras with <strong>+ Add Orion Input</strong>)</td></tr>
      <tr><td><code>features-live</code></td><td>Single camera → Feature Extraction &amp; Tracking group → Orion Publish</td><td><code>vision.features-live.tracks</code></td><td>High-rate optical flow / keypoint tracks feeding visual odometry &amp; 3D mapping</td></tr>
      <tr><td><code>mapping-3d-live</code></td><td>Camera + <code>Orion Subscribe</code> (tags, corners, feature tracks) → 3D Mapping</td><td><code>vision.mapping-3d-live.pose</code>, <code>map</code></td><td>Live 3D environment reconstruction cloud &amp; keyframe trajectory in unified Results</td></tr>
      <tr><td><code>depth-live</code></td><td>1× mono or 2×/SBS stereo camera + optional pose subscription → Adaptive Depth</td><td><code>vision.depth-live.depth</code></td><td>Live Mono or Stereo depth map (2D Turbo preview + 3D point cloud in unified Results)</td></tr>
      <tr><td><code>ml-live</code></td><td>Single camera → <code>eidos:ml.infer</code> → Orion Publish</td><td><code>vision.ml-live.output</code></td><td>On-device INT8 TFLite object detection &amp; classification (ARM64 NEON or Edge TPU)</td></tr>
    </tbody>
  </table>
</div>`,visual:{id:`pipelinePresets`,caption:`Figure 10 — Architecture of the turnkey HeliOS Orion In / Orion Out presets from capture to unified 3D visualization and PDLib export.`}}]},{id:`custom-outputs`,section:`nodes`,title:"Custom Output Ports (`<resource>.outputs`)",lead:`Expose any scalar, boolean, JSON struct, bounding box, or custom pose from your pipeline straight to PDLib PortSignal and NT4.`,keywords:[`outputs`,`custom outputs`,`portsignal`,`export`,`telemetry`,`game piece`,`resource`],sections:[{id:`publishing-ports`,heading:`Wiring Any Node Port to Robot Code`,html:`
<p>In addition to the standard AprilTag <code>pose</code> and <code>detections</code> topics, any Daedalus graph can promote arbitrary node outputs onto the board's typed <code>&lt;resource&gt;.outputs</code> topic. PDLib subscribes to these ports directly by name with zero JSON glue code on the robot controller:</p>
<ol>
  <li>Right-click any output pin in Atlas <strong>Cameras &amp; Pipelines</strong> (<strong>Graph</strong> view) — for example, <code>largest_contour.centroid_x</code>, <code>largest_contour.area_pct</code>, or <code>has_target</code> — and choose <strong>Publish as Pipeline Output</strong>.</li>
  <li>Assign a stable lowercase port name (e.g., <code>piece_tx_deg</code>, <code>piece_area</code>, <code>piece_locked</code>).</li>
  <li>Deploy the graph. Read it immediately in Java, C++20, Python, or Rust using <code>pipeline.port("piece_tx_deg")</code>.</li>
</ol>`,code:{title:`Reading Custom Output Ports Across Languages`,tabs:[{lang:`java`,label:`Java`,code:`var pieceTx = intakePipeline.port("piece_tx_deg");
var pieceLocked = intakePipeline.port("piece_locked");

if (pieceLocked.refresh().asBool(false)) {
  double yawErrorDeg = pieceTx.refresh().asDouble(0.0);
  intakeAimController.setGoal(yawErrorDeg);
}`},{lang:`cpp`,label:`C++20`,code:`auto piece_tx = intake_pipeline.port("piece_tx_deg");
auto piece_locked = intake_pipeline.port("piece_locked");

if (piece_locked.refresh().as_bool().value_or(false)) {
  double yaw_deg = piece_tx.refresh().as_double().value_or(0.0);
  aim_intake(yaw_deg);
}`},{lang:`python`,label:`Python`,code:`piece_tx = intake_pipeline.port("piece_tx_deg")
piece_locked = intake_pipeline.port("piece_locked")

if piece_locked.refresh().as_bool(False):
    yaw_deg = piece_tx.refresh().as_double(0.0)
    aim_intake(yaw_deg)`}]}}]},{id:`nodes-sources`,section:`nodes`,title:`Camera, Stereo & Network Sources`,lead:`Capture local global-shutter frames, synchronized stereo pairs, external HTTP MJPEG streams, and peer NT4/Orion poses.`,keywords:[`styx.camera_source`,`styx.source`,`styx.second`,`styx.stereo_source`,`styx.mjpeg_source`,`styx.undistort`,`helios.nt4_limelight_source`,`helios.nt4_photonvision_source`,`helios.orion_pose_source`,`helios.orion_imu_source`],sections:[{id:`source-nodes`,heading:`Capture & Ingestion Node Reference`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Outputs</th><th>Key Parameters &amp; Behavior</th></tr></thead>
    <tbody>
      <tr><td><code>styx.camera_source</code> / <code>styx.source</code></td><td><code>frame: Frame</code></td><td>Primary board camera capture with live <code>exposure_us</code> (100–30000 µs) and <code>gain_db</code> (0–24 dB).</td></tr>
      <tr><td><code>styx.second</code></td><td><code>frame: Frame</code></td><td>Secondary camera input (e.g., USB UVC camera plugged into Raze or second CSI/USB camera on SystemCore).</td></tr>
      <tr><td><code>styx.stereo_source</code></td><td><code>left: Frame</code>, <code>right: Frame</code></td><td>Hardware or timestamp-paired stereo capture with configurable <code>sync_tol_ms</code> (default <code>2 ms</code>).</td></tr>
      <tr><td><code>styx.mjpeg_source</code></td><td><code>frame: Frame</code></td><td>Ingests any external HTTP MJPEG stream (Limelight, PhotonVision, SystemCore, or peer Raze) with <code>url</code>, <code>max_fps</code>, and auto-reconnect <code>timeout_ms</code>.</td></tr>
      <tr><td><code>styx.undistort</code></td><td><code>frame: Frame</code></td><td>Rectifies wide-angle radial/tangential lens distortion using the camera's active ChArUco calibration matrix.</td></tr>
      <tr><td><code>helios.nt4_limelight_source</code></td><td><code>pose: Pose</code>, <code>detections: Detections</code></td><td>Ingests Limelight MegaTag2 / <code>botpose_wpiblue</code> poses from NT4 (<code>table</code>, <code>min_tags</code>, <code>max_ambiguity</code>).</td></tr>
      <tr><td><code>helios.nt4_photonvision_source</code></td><td><code>pose: Pose</code>, <code>detections: Detections</code></td><td>Ingests Prometheus PhotonVision or upstream PhotonVision poses and targets from NT4 (<code>camera_name</code>, <code>max_ambiguity</code>, <code>min_area</code>).</td></tr>
      <tr><td><code>helios.orion_pose_source</code></td><td><code>pose: Pose</code></td><td>Subscribes to 6-DOF pose telemetry from any peer Raze or SystemCore over Orion (<code>peer_id</code>, <code>topic</code>).</td></tr>
      <tr><td><code>helios.orion_imu_source</code></td><td><code>orientation: Pose</code>, <code>gyro: Scalar</code></td><td>Streams fused quaternion orientation and gyro rates from SystemCore or a peer Raze over Orion.</td></tr>
    </tbody>
  </table>
</div>`},{id:`source-tuning-failures`,heading:`Source Parameter Tuning, Execution Budget & Failure Modes`,html:`
<p><strong>Expected Execution Budget:</strong> Local DMA capture (<code>styx.camera_source</code>) uses <code>120–220 µs</code>; paired stereo (<code>styx.stereo_source</code>) uses <code>260–420 µs</code>; lens undistortion (<code>styx.undistort</code>) adds <code>550–850 µs</code> at <code>1280×800</code> (skip <code>styx.undistort</code> for AprilTags because <code>eidos:aruco.pose</code> and <code>multi_tag_pose</code> already apply exact Brown-Conrady distortion math to the 4 tag corners in &lt;10 µs).</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>exposure_us</code></td><td><code>2000 µs</code></td><td><code>1200 – 3500 µs</code></td><td>Controls motion-blur smear vs. brightness. Above <code>4000 µs</code>, fast swerve spin (&gt;240°/s) blurs tag corners and spikes PnP jitter.</td></tr>
      <tr><td><code>gain_db</code></td><td><code>4.0 dB</code></td><td><code>0.0 – 12.0 dB</code></td><td>Amplifies sensor signal without adding motion blur. Above <code>14 dB</code>, read noise degrades quad border contrast beyond 4.5 m.</td></tr>
      <tr><td><code>sync_tol_ms</code></td><td><code>2.0 ms</code></td><td><code>1.0 – 4.0 ms</code></td><td>Max capture timestamp delta allowed when pairing stereo left/right frames. Wider values cause depth shearing during rotation.</td></tr>
      <tr><td><code>max_age_ms</code> (NT4/Orion)</td><td><code>150 ms</code></td><td><code>80 – 250 ms</code></td><td>Drops stale peer poses from external sources before they enter <code>multi_pose_fuse</code>.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Root Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td>AprilTag detections vanish whenever robot spins fast</td><td><code>exposure_us</code> too high (&gt;5000 µs) or auto-exposure enabled</td><td>Lock manual exposure to <code>1500–2200 µs</code> and compensate brightness with <code>gain_db</code> (<code>4–8 dB</code>).</td></tr>
      <tr><td><code>styx.stereo_source</code> stalls at 0 FPS</td><td>Left/right cameras running unsynchronized frame rates exceeding <code>sync_tol_ms</code></td><td>Match both sensors to identical mode/FPS (e.g., <code>1280×720@60</code>) or use a single side-by-side stereo stream with <code>eidos:stereo.split_sbs</code>.</td></tr>
      <tr><td><code>styx.mjpeg_source</code> adds 120+ ms lag</td><td>Upstream encoder buffering multiple frames or oversized resolution</td><td>Lower upstream stream to <code>640×480</code> MJPEG and set <code>timeout_ms: 500</code> with <code>max_fps: 30</code>.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-frame-io`,section:`nodes`,title:`Frame, ROI, Sampling & I/O Operators`,lead:`Zero-copy frame inspection, pixel-format conversion, coordinate grid sampling, and raw PGM/PPM test frame decoding.`,keywords:[`frame`,`io`,`sampling`,`decode_pgm`,`decode_ppm`,`raw_frame`,`bytes`,`sampling.grid`,`sampling.patch`,`sampling.remap`,`frame_to_luma`,`roi`],sections:[{id:`frame-io-table`,heading:`Frame, Sampling & I/O Catalog`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:io.decode_pgm</code></td><td><code>bytes → frame</code></td><td>Decodes 8-bit/16-bit grayscale PGM buffers for deterministic unit tests and offline replay.</td></tr>
      <tr><td><code>eidos:io.decode_ppm</code></td><td><code>bytes → frame</code></td><td>Decodes RGB PPM image buffers into standard Eidos frames.</td></tr>
      <tr><td><code>eidos:io.raw_frame</code></td><td><code>bytes → frame</code></td><td>Wraps tightly packed raw pixel buffers with explicit width, height, stride, and pixel format metadata.</td></tr>
      <tr><td><code>eidos:bytes</code></td><td><code>frame → bytes</code></td><td>Serializes frame planes or binary payloads into raw byte buffers for custom exporters.</td></tr>
      <tr><td><code>eidos:frame.size</code></td><td><code>frame → width, height</code></td><td>Extracts active frame dimensions as scalar outputs for dynamic ROI math.</td></tr>
      <tr><td><code>eidos:frame.ensure_frame</code></td><td><code>frame → frame</code></td><td>Guarantees contiguous memory layout and validates non-empty dimensions before SIMD kernels.</td></tr>
      <tr><td><code>eidos:frame.copy_luma</code></td><td><code>frame → frame</code></td><td>Copies the Y/luma plane into an independent buffer when downstream nodes mutate pixels in place.</td></tr>
      <tr><td><code>eidos:frame.to_luma</code></td><td><code>frame → frame</code></td><td>Fast integer-weighted conversion to 8-bit single-channel grayscale.</td></tr>
      <tr><td><code>eidos:frame.to_format</code></td><td><code>frame → frame</code></td><td>Converts between Y8, RGB24, RGBA32, YUYV, and NV12 planar layouts.</td></tr>
      <tr><td><code>eidos:frame.to_mask</code></td><td><code>frame → mask</code></td><td>Reinterprets a binary 0/255 luma frame as a typed <code>Mask</code> without copying pixel data.</td></tr>
      <tr><td><code>eidos:sampling.grid</code></td><td><code>frame, points → samples</code></td><td>Bilinearly samples pixel intensities across a regular subpixel coordinate grid (used by fiducial bit decoders).</td></tr>
      <tr><td><code>eidos:sampling.patch</code></td><td><code>frame, center → patch</code></td><td>Extracts a rotated or axis-aligned local pixel patch around a keypoint or quad corner.</td></tr>
      <tr><td><code>eidos:sampling.remap</code></td><td><code>frame, map_x, map_y → frame</code></td><td>Applies a precomputed subpixel lookup table (lens rectification, stereo epipolar alignment, or fisheye unwarping).</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-color`,section:`nodes`,title:`Color Spaces & Channel Math (17 Nodes)`,lead:`Complete catalog of Eidos color-space conversions, HSV/Lab range masking, Bayer demosaicing, histograms, and channel statistics.`,keywords:[`color`,`hsv`,`rgb`,`yuv`,`bayer`,`histogram`,`color.mask`,`color.convert`,`color.to_luma`,`color.percentiles`,`color.stats`],sections:[{id:`color-catalog`,heading:"All 17 `eidos:color.*` Operators",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Operation &amp; FRC Use Case</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:color.adjust</code></td><td>Adjusts brightness, contrast, saturation, and exposure gain on color frames.</td></tr>
      <tr><td><code>eidos:color.alpha_premultiply</code></td><td>Premultiplies RGB channels by alpha for fast translucent HUD compositing.</td></tr>
      <tr><td><code>eidos:color.alpha_unpremultiply</code></td><td>Recovers straight RGB values from premultiplied alpha overlays.</td></tr>
      <tr><td><code>eidos:color.bayer_demosaic</code></td><td>Debayers raw RGGB/BGGR/GRBG/GBRG sensor frames into full RGB24 images.</td></tr>
      <tr><td><code>eidos:color.bayer_to_luma</code></td><td>Extracts crisp single-channel grayscale directly from raw Bayer frames at minimum CPU cost.</td></tr>
      <tr><td><code>eidos:color.channel_swap</code></td><td>Permutes arbitrary channel orderings (RGB, BGR, GRB, etc.).</td></tr>
      <tr><td><code>eidos:color.convert</code></td><td>Converts between RGB, HSV, HSL, Lab, YCbCr, and Grayscale color spaces.</td></tr>
      <tr><td><code>eidos:color.histogram</code></td><td>Computes 256-bin per-channel intensity distributions for auto-exposure or scene diagnostics.</td></tr>
      <tr><td><code>eidos:color.joint_histogram</code></td><td>Computes 2D cross-channel histograms (e.g., Hue vs. Saturation) for robust game-piece color calibration.</td></tr>
      <tr><td><code>eidos:color.mask</code></td><td>Thresholds RGB/HSV/Lab frames against min/max bounds (with circular Hue wrap-around for red game pieces) to output a binary <code>Mask</code>.</td></tr>
      <tr><td><code>eidos:color.mask_apply</code></td><td>Zeroes out frame pixels outside a binary mask for clean debug overlays or ROI isolation.</td></tr>
      <tr><td><code>eidos:color.merge_masks</code></td><td>Combines multiple color range masks via union/intersection (e.g., detecting both red and blue alliance targets).</td></tr>
      <tr><td><code>eidos:color.percentiles</code></td><td>Computes exact pixel intensity percentiles (P5, P50, P95, P99) for dynamic lighting adaptation.</td></tr>
      <tr><td><code>eidos:color.stats</code></td><td>Outputs per-channel mean, standard deviation, min, and max intensity statistics.</td></tr>
      <tr><td><code>eidos:color.swap_red_blue</code></td><td>Zero-overhead SIMD R↔B channel swap between RGB and BGR layouts.</td></tr>
      <tr><td><code>eidos:color.to_luma</code></td><td>Converts RGB/RGBA/YUV frames into 8-bit grayscale optimized for AprilTag and feature pipelines.</td></tr>
      <tr><td><code>eidos:color.yuv_to_rgb</code></td><td>Fast YUV420 / NV12 / YUYV hardware stream conversion to RGB24.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-thresholding`,section:`nodes`,title:`Thresholding & Binary Masks (Interactive Lab)`,lead:`Global, Otsu, Triangle, Sauvola, Niblack, Bradley-Roth, and hysteresis thresholding — plus an interactive real-time Canvas HSV + Morphology lab.`,keywords:[`threshold`,`mask`,`otsu`,`sauvola`,`niblack`,`bradley_roth`,`adaptive`,`hysteresis`,`interactive`,`hsv`,`binary`],sections:[{id:`interactive-hsv-lab`,heading:`Interactive Lab: HSV Color Masking & Morphology`,html:`<p>Tune hue, saturation, value bounds, and morphological cleanup interactively below to see how <code>eidos:color.mask</code> + <code>eidos:mask.morphology</code> isolates brightly colored FRC game pieces while rejecting arena floor glare:</p>`,widget:`cv-color-morph-demo`},{id:`threshold-catalog`,heading:"Thresholding & Mask Math Reference (`eidos:mask.*`)",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Algorithm &amp; Best Use Case</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:mask.threshold</code></td><td>Fixed global binary / inverted / truncated threshold; fastest option under controlled ring lighting.</td></tr>
      <tr><td><code>eidos:mask.otsu_threshold</code></td><td>Automatic bimodal variance-maximizing global threshold; great for high-contrast backlit targets.</td></tr>
      <tr><td><code>eidos:mask.triangle_threshold</code></td><td>Histogram-peak geometric threshold tailored for skewed images with small bright targets on dark backgrounds.</td></tr>
      <tr><td><code>eidos:mask.adaptive_mean_threshold</code></td><td>Local neighborhood mean threshold handling uneven stadium spotlights across the frame.</td></tr>
      <tr><td><code>eidos:mask.adaptive_gaussian_threshold</code></td><td>Gaussian-weighted local threshold giving smoother edges than box-mean adaptive thresholding.</td></tr>
      <tr><td><code>eidos:mask.bradley_roth_threshold</code></td><td>O(1) integral-image relative brightness threshold — extremely fast under rapid arena illumination shifts.</td></tr>
      <tr><td><code>eidos:mask.niblack_threshold</code> / <code>integral_niblack_threshold</code></td><td>Local mean + <code>k·stddev</code> threshold ideal for thin dark edges and fiducial borders.</td></tr>
      <tr><td><code>eidos:mask.sauvola_threshold</code> / <code>integral_sauvola_threshold</code></td><td>Dynamic-range-normalized local threshold resisting noise in flat uniform regions (preferred for AprilTag quad extraction).</td></tr>
      <tr><td><code>eidos:mask.mean_sauvola_cascade_threshold</code></td><td>Two-stage coarse-to-fine Sauvola cascade achieving high quad recall at sub-millisecond cost.</td></tr>
      <tr><td><code>eidos:mask.hysteresis_threshold</code></td><td>Dual low/high threshold linking weak edge pixels connected to strong seeds (core of Canny and clean contours).</td></tr>
      <tr><td><code>eidos:mask.gradient_gate</code></td><td>Suppresses threshold responses in low-gradient flat regions to eliminate false floor speckles.</td></tr>
      <tr><td><code>eidos:mask.combine</code> / <code>invert</code> / <code>copy</code> / <code>fill</code> / <code>downscale</code></td><td>Bitwise AND/OR/XOR/DIFF mask algebra, fast inversion, cloning, ROI fill, and 2×/4× pyramid downscaling.</td></tr>
      <tr><td><code>eidos:mask.majority</code> / <code>sparse_apply</code> / <code>sparse_prune</code></td><td>Local 3×3 majority vote smoothing and sparse active-tile mask pruning to accelerate downstream stages.</td></tr>
      <tr><td><code>eidos:mask.grayscale_arithmetic</code></td><td>Saturating pixel-wise add, subtract, abs-diff, min, max, and blend between two grayscale frames.</td></tr>
    </tbody>
  </table>
</div>`},{id:`threshold-tuning-failures`,heading:`Thresholding Parameters, µs Budgets & Failure Modes`,html:`
<p><strong>Expected Execution Budget (@ <code>1280×800</code>):</strong> Global <code>eidos:mask.threshold</code> runs in <code>140–210 µs</code>; integral <code>bradley_roth_threshold</code> runs in <code>380–540 µs</code>; <code>mean_sauvola_cascade_threshold</code> runs in <code>520–760 µs</code>; <code>eidos:color.mask</code> (HSV) runs in <code>310–480 µs</code>.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>sauvola.window_size</code></td><td><code>25 px</code></td><td><code>15 – 41 px</code> (odd)</td><td>Should be ~1.5× the black border width of the smallest target AprilTag. Too small fractures wide borders; too large misses spotlight shadows.</td></tr>
      <tr><td><code>sauvola.k</code></td><td><code>0.20</code></td><td><code>0.12 – 0.35</code></td><td>Sensitivity to local contrast. Lower <code>k</code> detects dimmer far tags; higher <code>k</code> suppresses carpet/wall speckle noise.</td></tr>
      <tr><td><code>bradley_roth.t_pct</code></td><td><code>15%</code></td><td><code>8% – 22%</code></td><td>Percentage below local integral mean required to classify a pixel as dark foreground.</td></tr>
      <tr><td><code>color.mask.s</code> (HSV Sat)</td><td><code>[120, 255]</code></td><td><code>[95, 255] – [155, 255]</code></td><td>Lower bound rejects gray carpet and white LED glare; raise in bright sunlit gyms.</td></tr>
      <tr><td><code>color.mask.v</code> (HSV Val)</td><td><code>[70, 255]</code></td><td><code>[55, 255] – [110, 255]</code></td><td>Lower bound rejects dark shadows under robot bumpers where hue noise spikes.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Root Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td>Red game pieces split into two disjoint hue bands</td><td>HSV hue wraps across <code>0°/180°</code></td><td>Use circular wrap bounds in <code>eidos:color.mask</code> (e.g., <code>h: [170, 12]</code>) or union two masks via <code>eidos:color.merge_masks</code>.</td></tr>
      <tr><td>Adaptive threshold produces dense floor salt-and-pepper noise</td><td>Flat low-contrast regions triggering local mean jitter</td><td>Switch to <code>eidos:mask.sauvola_threshold</code> or gate with <code>eidos:mask.gradient_gate</code> (<code>min_grad: 12</code>).</td></tr>
      <tr><td>Half of the AprilTag disappears under an overhead arena spotlight</td><td>Global threshold clips bright side while crushing shadowed side</td><td>Replace <code>mask.threshold</code> with <code>mean_sauvola_cascade_threshold</code> or pre-normalize with <code>filter.tile_mean_stddev_normalize</code>.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-filtering`,section:`nodes`,title:`Blurring, Filtering & Denoising (34 Nodes + Interactive Lab)`,lead:`Complete catalog of all 34 Eidos spatial filters, CLAHE contrast enhancers, tile normalizers, and edge-preserving denoisers.`,keywords:[`filter`,`gaussian`,`bilateral`,`median`,`clahe`,`sobel`,`canny`,`unsharp`,`denoise`,`pyramid`,`interactive`],sections:[{id:`interactive-filter-lab`,heading:`Interactive Lab: Real-Time Convolution & Edge Filters`,html:`<p>Compare Gaussian Blur, Unsharp Mask, Sobel Gradient, Canny Edges, CLAHE contrast boost, and Bilateral denoising live in your browser:</p>`,widget:`cv-filters-demo`},{id:`filter-catalog`,heading:"Complete 34-Node `eidos:filter.*` Reference",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Category</th><th>Node IDs &amp; Technical Role</th></tr></thead>
    <tbody>
      <tr><td><strong>Smoothing &amp; Denoising</strong></td><td><code>filter.box_blur</code>, <code>filter.gaussian_blur</code>, <code>filter.recursive_gaussian</code> (O(1) large-sigma IIR), <code>filter.median_blur</code> (salt-and-pepper removal), <code>filter.bilateral</code> &amp; <code>filter.fast_guided</code> (edge-preserving), <code>filter.speckle_denoise</code>.</td></tr>
      <tr><td><strong>Contrast &amp; Illumination Normalization</strong></td><td><code>filter.clahe</code>, <code>filter.clahe64</code> (SIMD 64-bin CLAHE), <code>filter.equalize_histogram</code>, <code>filter.contrast_stretch</code>, <code>filter.min_max_normalize</code>, <code>filter.gamma</code>, <code>filter.log_intensity</code>, <code>filter.apply_lut</code>.</td></tr>
      <tr><td><strong>Tile &amp; Ring Normalizers (Anti-Glare)</strong></td><td><code>filter.tile_gain_map</code>, <code>filter.tile_mean_stddev_normalize</code>, <code>filter.tile_mean_stddev_normalize_fixed</code>, <code>filter.tile_percentile_stretch</code>, <code>filter.integral_mean_stddev_normalize</code>, <code>filter.row_ring_mean_stddev_normalize</code> — equalize harsh stadium spotlights before AprilTag detection.</td></tr>
      <tr><td><strong>Sharpening &amp; Bandpass</strong></td><td><code>filter.unsharp_mask</code>, <code>filter.high_boost</code>, <code>filter.difference_of_gaussians</code> (DoG blob/edge bandpass), <code>filter.laplacian_of_gaussian</code> (LoG).</td></tr>
      <tr><td><strong>Custom Kernels &amp; Pyramids</strong></td><td><code>filter.convolve</code> (8-bit), <code>filter.convolve_f32</code> (floating-point separable/2D), <code>filter.local</code>, <code>filter.pyramid</code> (multi-scale Gaussian/Laplacian downsampling).</td></tr>
      <tr><td><strong>Edge &amp; Gradient Primitives</strong></td><td><code>filter.sobel</code>, <code>filter.gradient</code> (magnitude + angle), <code>filter.edges</code>, <code>filter.canny</code>, <code>filter.non_max_suppression</code>.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-edges-features`,section:`nodes`,title:`Edges, Gradients & Feature Detection`,lead:`FAST, ORB, BRIEF, Shi-Tomasi corners, subpixel refinement, and Hamming/L2 descriptor matching for visual odometry and tracking.`,keywords:[`features`,`orb`,`fast`,`brief`,`corner_subpix`,`good_features`,`match`,`sobel`,`canny`,`keypoints`],sections:[{id:`feature-catalog`,heading:"All 6 `eidos:features.*` Operators",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Description &amp; Use Case</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:features.fast</code></td><td><code>luma → keypoints</code></td><td>High-speed FAST-9/12 corner detector with non-maximum suppression for 100 FPS visual odometry.</td></tr>
      <tr><td><code>eidos:features.good_features</code></td><td><code>luma → keypoints</code></td><td>Shi-Tomasi minimum-eigenvalue corner detector producing well-spaced trackable points for sparse optical flow.</td></tr>
      <tr><td><code>eidos:features.corner_subpix</code></td><td><code>luma, keypoints → keypoints</code></td><td>Iteratively refines integer corner coordinates to sub-0.05 px accuracy using local image gradients.</td></tr>
      <tr><td><code>eidos:features.brief</code></td><td><code>luma, keypoints → descriptors</code></td><td>Computes compact binary BRIEF descriptors around detected corners for rapid frame-to-frame matching.</td></tr>
      <tr><td><code>eidos:features.orb</code></td><td><code>luma → keypoints, descriptors</code></td><td>Oriented FAST + rotated BRIEF extractor providing rotation- and scale-robust keypoints for SLAM &amp; relocalization.</td></tr>
      <tr><td><code>eidos:features.match</code></td><td><code>desc_a, desc_b → matches</code></td><td>Hamming / L2 brute-force matcher with Lowe's ratio test and optional cross-check filtering.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-morphology`,section:`nodes`,title:`Morphology, Flood Fill & Binary Cleanup`,lead:`Clean noisy masks, close split game-piece silhouettes, extract connected components, and compute watershed distance transforms.`,keywords:[`morphology`,`erode`,`dilate`,`open`,`close`,`hole_fill`,`connected_components`,`skeletonize`,`distance_transform`,`watershed`,`flood_fill`],sections:[{id:`morph-catalog`,heading:`14 Binary & Grayscale Morphology Operators`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Role</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:mask.morphology</code></td><td>Configurable erode, dilate, open, close, morphological gradient, top-hat, and black-hat with box/cross/ellipse kernels.</td></tr>
      <tr><td><code>eidos:mask.grayscale_morphology</code></td><td>Grayscale min/max/open/close for background illumination estimation and specular highlight suppression.</td></tr>
      <tr><td><code>eidos:mask.hit_or_miss</code></td><td>Exact binary structural template matching for corner, endpoint, and junction detection.</td></tr>
      <tr><td><code>eidos:mask.remove_small_noise</code></td><td>Deletes isolated foreground speckles below a configurable pixel area threshold without shrinking valid targets.</td></tr>
      <tr><td><code>eidos:mask.remove_small_holes</code></td><td>Fills small interior dropouts caused by reflections or markings on a game piece.</td></tr>
      <tr><td><code>eidos:mask.hole_fill</code></td><td>Fills all enclosed interior voids inside foreground silhouettes regardless of size.</td></tr>
      <tr><td><code>eidos:mask.border_clear</code></td><td>Removes partial objects touching the image frame border to prevent biased centroid estimates.</td></tr>
      <tr><td><code>eidos:mask.connected_components</code></td><td>Labels every disjoint blob with area, bounding box, and centroid in a single linear pass.</td></tr>
      <tr><td><code>eidos:mask.distance_transform</code></td><td>Computes Euclidean/L1 distance from each foreground pixel to the nearest background boundary.</td></tr>
      <tr><td><code>eidos:mask.watershed_prep</code></td><td>Generates sure-foreground / sure-background markers to separate touching game pieces in a pile.</td></tr>
      <tr><td><code>eidos:mask.skeletonize</code></td><td>Morphological thinning reducing thick shapes to 1-pixel medial skeletons.</td></tr>
      <tr><td><code>eidos:mask.reconstruct</code></td><td>Geodesic dilation/erosion reconstruction preserving exact contour shapes after seed filtering.</td></tr>
      <tr><td><code>eidos:mask.seeded_flood_fill</code> / <code>luma_flood_fill</code></td><td>Region-growing flood fill from explicit seed coordinates or local intensity tolerances.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-contours-geometry`,section:`nodes`,title:`Contours, Blobs & 2D Geometry (18 Nodes)`,lead:`Trace silhouettes, compute convex hulls and enclosing circles, rank candidate game pieces, and apply fast 2D warps and crops.`,keywords:[`contour`,`blob`,`convex_hull`,`enclosing_circle`,`quads`,`geometry`,`crop`,`resize`,`rotate`,`flip`,`warp`,`remap`],sections:[{id:`contour-catalog`,heading:"All 12 `eidos:contour.*` Operators",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:contour.find</code></td><td>Extracts outer and nested contour point chains from a binary <code>Mask</code>.</td></tr>
      <tr><td><code>eidos:contour.component_boundaries</code></td><td>Extracts exact pixel boundaries directly from <code>mask.connected_components</code> label maps.</td></tr>
      <tr><td><code>eidos:contour.measure</code> / <code>contour.analyze</code></td><td>Computes area, perimeter, centroid, orientation angle, aspect ratio, circularity, and solidity.</td></tr>
      <tr><td><code>eidos:contour.filter</code></td><td>Filters contours by min/max area, aspect ratio, fullness, circularity, and vertical screen region.</td></tr>
      <tr><td><code>eidos:contour.rank</code> / <code>contour.largest</code></td><td>Sorts candidates by area, distance to crosshair, or lowest-Y (closest to intake) and selects top-N or single best target.</td></tr>
      <tr><td><code>eidos:contour.simplify</code></td><td>Ramer-Douglas-Peucker polygon approximation reducing dense contours to minimal vertex lists.</td></tr>
      <tr><td><code>eidos:contour.quads</code></td><td>Fits 4-corner perspective quadrilaterals for rectangular vision targets or custom tags.</td></tr>
      <tr><td><code>eidos:contour.convex_hull</code></td><td>Computes the minimal convex hull polygon around each contour.</td></tr>
      <tr><td><code>eidos:contour.convexity_defects</code></td><td>Measures indentation depth from the convex hull (useful for detecting ring/donut vs. solid game pieces).</td></tr>
      <tr><td><code>eidos:contour.enclosing_circle</code></td><td>Computes the minimal bounding circle (center + radius) for spherical or cylindrical game pieces.</td></tr>
    </tbody>
  </table>
</div>`},{id:`geometry-catalog`,heading:"All 6 `eidos:geometry.*` Operators",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:geometry.crop</code></td><td>Extracts a rectangular Region of Interest (ROI) to skip irrelevant ceiling or bumper pixels.</td></tr>
      <tr><td><code>eidos:geometry.resize</code></td><td>Bilinear / nearest / area downscaling or upscaling for bandwidth- or compute-constrained stages.</td></tr>
      <tr><td><code>eidos:geometry.flip</code></td><td>Horizontal, vertical, or 180° flip (for inverted camera mounts before visualization).</td></tr>
      <tr><td><code>eidos:geometry.rotate</code></td><td>90°/180°/270° lossless rotation or arbitrary-angle bilinear rotation.</td></tr>
      <tr><td><code>eidos:geometry.warp</code></td><td>2D affine or 3×3 perspective homography warp (e.g., top-down bird's-eye floor projection).</td></tr>
      <tr><td><code>eidos:geometry.remap</code></td><td>General-purpose per-pixel coordinate warp map.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-fiducials`,section:`nodes`,title:`AprilTag, ArUco & Fiducial Detection`,lead:`Both all-in-one high-speed detectors and modular quad-extraction, bit-sampling, and tracking stages for Tag36h11 / Tag16h5 / ArUco.`,keywords:[`apriltag`,`aruco`,`36h11`,`detectors.aruco`,`detectors.aruco_tracked`,`quads`,`decode`,`refine`,`fiducial`],sections:[{id:`fiducial-overview`,heading:`High-Level Detectors vs. Composable Stages`,html:`
<p>Most FRC pipelines drop in <code>eidos:detectors.aruco_tracked</code> (recommended for 100 FPS tracking) or <code>eidos:detectors.aruco</code>. When customizing for extreme arena glare or tiny long-range tags, you can wire the individual stages directly:</p>`,visual:{id:`apriltagPipeline`,caption:`Figure 11 — End-to-end AprilTag pipeline from global-shutter capture through quad detection, bit decoding, multi-tag PnP, and IMU fusion.`}},{id:`fiducial-catalog`,heading:`Complete Fiducial Node Reference`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Role &amp; Tuning Notes</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:detectors.aruco</code></td><td>Full single-frame AprilTag (<code>tag36h11</code>, <code>tag16h5</code>, <code>tag25h9</code>) &amp; ArUco detector outputting decoded tag IDs and refined corners.</td></tr>
      <tr><td><code>eidos:detectors.aruco_tracked</code></td><td>Temporal window-tracked detector re-acquiring confirmed tags in local ROIs before running full-frame scan; boosts throughput by 30–60%.</td></tr>
      <tr><td><code>eidos:aruco.mask_prep</code> / <code>mask_prep_runs</code></td><td>Prepares adaptive binary masks or run-length encoded (RLE) dark/light boundary runs.</td></tr>
      <tr><td><code>eidos:aruco.quads</code> / <code>quads_from_runs</code></td><td>Extracts candidate perspective quadrilaterals from masks or RLE runs with perimeter/aspect rejection.</td></tr>
      <tr><td><code>eidos:aruco.refine</code></td><td>Refines all 4 quad corners to subpixel precision along high-contrast border edges.</td></tr>
      <tr><td><code>eidos:aruco.sample_bit_grids</code></td><td>Projects perspective sampling grids across candidate quads to read internal payload cells.</td></tr>
      <tr><td><code>eidos:aruco.decode</code> / <code>decode_bit_grids</code></td><td>Matches sampled bit matrices against the configured dictionary with configurable Hamming error correction (typically 1–2 bits).</td></tr>
      <tr><td><code>eidos:aruco.validate</code></td><td>Rejects false-positive quads via border contrast ratio, decision margin, and minimum area checks.</td></tr>
      <tr><td><code>eidos:aruco.track_windows_config</code> / <code>tracked_group_config</code></td><td>Configures temporal ROI padding, coast frames, and multi-tag group association rules.</td></tr>
    </tbody>
  </table>
</div>`},{id:`fiducial-tuning-failures`,heading:`AprilTag Tuning Table, µs Budget & Failure Modes`,html:`
<p><strong>Expected Execution Budget (@ <code>1280×800</code>):</strong> <code>eidos:detectors.aruco_tracked</code> takes <code>1,450–2,200 µs</code> on tracked ROI frames and <code>2,900–4,100 µs</code> on periodic full-frame acquisition scans. Composable stages break down to: <code>mask_prep_runs</code> (<code>420–620 µs</code>), <code>quads_from_runs</code> (<code>550–900 µs</code>), <code>refine</code> (<code>180–320 µs</code>), and <code>sample_bit_grids</code> + <code>decode_bit_grids</code> (<code>120–240 µs</code>).</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>family</code></td><td><code>tag36h11</code></td><td><code>tag36h11</code> (FRC 2024+)</td><td>Selects bit dictionary and border width; mismatching dictionary yields zero detections.</td></tr>
      <tr><td><code>hamming_max</code></td><td><code>1</code></td><td><code>0 – 2</code></td><td>Max bit-flip errors corrected per tag. <code>1</code> balances long-range recall and zero false IDs; <code>2</code> risks occasional phantom tags on cluttered arena trusses.</td></tr>
      <tr><td><code>decimate</code></td><td><code>1.0</code></td><td><code>1.0 – 2.0</code></td><td>Quad-detection downscale factor (subpixel refinement still runs at full 1.0×). Setting <code>2.0</code> cuts scan cost ~55% but reduces max detection distance by ~30%.</td></tr>
      <tr><td><code>min_perimeter_px</code></td><td><code>48 px</code></td><td><code>36 – 72 px</code></td><td>Rejects tiny noisy quads. Lower to <code>36 px</code> for 6–7 m far-field tags; raise to <code>64 px</code> to stop distant spectators/trusses from burning CPU.</td></tr>
      <tr><td><code>decision_margin_min</code></td><td><code>28.0</code></td><td><code>20.0 – 45.0</code></td><td>Minimum black-vs-white bit contrast margin. Raise toward <code>35–45</code> if glossy bumpers trigger false tag IDs.</td></tr>
      <tr><td><code>track_pad_px</code></td><td><code>40 px</code></td><td><code>32 – 80 px</code></td><td>Pixel padding around previous frame's tag bbox during ROI tracking. Increase to <code>64–80 px</code> on fast swerve chassis (&gt;4.5 m/s or &gt;300°/s spin).</td></tr>
      <tr><td><code>full_scan_interval</code></td><td><code>6</code></td><td><code>4 – 10</code> frames</td><td>How often a full-frame scan runs to discover newly entering tags while locked onto existing tags.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Root Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td>Phantom tag IDs flash briefly on trussing or alliance signage</td><td><code>hamming_max: 2</code> and low <code>decision_margin_min</code></td><td>Set <code>hamming_max: 1</code>, raise <code>decision_margin_min: 35</code>, and whitelist only valid FRC field tag IDs in <code>multi_tag_pose</code>.</td></tr>
      <tr><td>Tags track reliably at rest but drop when strafing hard</td><td><code>track_pad_px</code> too tight for inter-frame displacement, or exposure blur</td><td>Increase <code>track_pad_px</code> to <code>64</code>, set <code>full_scan_interval: 4</code>, and keep <code>exposure_us &le; 2000</code>.</td></tr>
      <tr><td>Detections vanish beyond 3.5 m despite sharp focus</td><td><code>decimate: 2.0</code> or <code>min_perimeter_px</code> too large</td><td>Set <code>decimate: 1.0</code> and <code>min_perimeter_px: 40</code>; verify lens focus ring is locked securely.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-pose-calibration`,section:`nodes`,title:`Pose Estimation, PnP & Camera Calibration`,lead:`Single-tag IPPE square PnP, multi-tag field bundle solving, RANSAC outlier rejection, and reprojection residual diagnostics.`,keywords:[`pnp`,`pose`,`multi_tag_pose`,`calibration.pnp`,`pnp_ransac`,`pnp_refine`,`pnp_square`,`reprojection_residuals`,`ambiguity`],sections:[{id:`pose-catalog`,heading:`Pose & Calibration Operator Reference`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:aruco.pose</code></td><td><code>detections, intrinsics → poses</code></td><td>Solves per-tag camera-to-tag 6-DOF pose using planar square IPPE and outputs pose ambiguity ratio.</td></tr>
      <tr><td><code>eidos:aruco.multi_tag_pose</code></td><td><code>detections, field_layout, intrinsics, extrinsics → robot_pose</code></td><td>Jointly optimizes 6-DOF field-to-robot pose across all visible AprilTags simultaneously — eliminates single-tag flip ambiguity.</td></tr>
      <tr><td><code>eidos:calibration.pnp</code></td><td><code>obj_pts, img_pts, intrinsics → pose</code></td><td>General Perspective-n-Point 3D pose solver for arbitrary non-planar 3D landmark sets.</td></tr>
      <tr><td><code>eidos:calibration.pnp_square</code></td><td><code>corners, tag_size, intrinsics → pose_a, pose_b, ambiguity</code></td><td>Specialized analytical IPPE-Square solver returning both planar solutions and their reprojection error ratio.</td></tr>
      <tr><td><code>eidos:calibration.pnp_ransac</code></td><td><code>obj_pts, img_pts, intrinsics → pose, inliers</code></td><td>Outlier-resistant RANSAC PnP for noisy 3D-to-2D feature correspondences in visual SLAM.</td></tr>
      <tr><td><code>eidos:calibration.pnp_refine</code></td><td><code>pose, obj_pts, img_pts, intrinsics → pose</code></td><td>Non-linear Levenberg-Marquardt refinement minimizing squared pixel reprojection error.</td></tr>
      <tr><td><code>eidos:calibration.reprojection_residuals</code></td><td><code>pose, obj_pts, img_pts, intrinsics → rms_px</code></td><td>Computes exact per-point and mean pixel reprojection residuals for live quality gating.</td></tr>
      <tr><td><code>eidos:calibration.camera</code> / <code>calibration.config</code></td><td><code>charuco_frames → intrinsics</code></td><td>Solves Zhang pinhole intrinsics (<code>fx, fy, cx, cy</code>) and Brown-Conrady distortion (<code>k1, k2, p1, p2, k3</code>).</td></tr>
    </tbody>
  </table>
</div>`},{id:`pose-tuning-failures`,heading:`PnP Tuning, µs Execution Budget & Failure Modes`,html:`
<p><strong>Expected Execution Budget:</strong> Single-tag IPPE-Square (<code>eidos:aruco.pose</code>) runs in <code>18–35 µs</code> per tag; <code>eidos:aruco.multi_tag_pose</code> (2–6 tags with Levenberg-Marquardt refinement) runs in <code>75–180 µs</code>; <code>eidos:calibration.reprojection_residuals</code> adds <code>8–15 µs</code>.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>max_ambiguity</code></td><td><code>0.20</code></td><td><code>0.15 – 0.25</code></td><td>Ratio of best-to-second IPPE reprojection error. Above <code>0.25</code>, single-tag solutions can mirror-flip ±40–180° in yaw.</td></tr>
      <tr><td><code>tag_size_m</code></td><td><code>0.1651 m</code> (6.5 in)</td><td>Match season manual</td><td>Exact black-square edge length in meters. A 5% error scales every distance reading by 5% linearly.</td></tr>
      <tr><td><code>max_reproj_rms_px</code></td><td><code>2.5 px</code></td><td><code>1.2 – 3.0 px</code></td><td>Rejects warped or partially occluded tag observations before multi-tag bundle optimization.</td></tr>
      <tr><td><code>ransac_reproj_px</code></td><td><code>3.0 px</code></td><td><code>2.0 – 4.5 px</code></td><td>Inlier pixel threshold for <code>pnp_ransac</code> in visual odometry and multi-landmark localization.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Root Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td>Robot pose snaps 2–4 m sideways when viewing only 1 tag head-on</td><td>Single-tag planar IPPE flip ambiguity near 0° incidence</td><td>Gate single tags in <code>multi_tag_pose</code> and PDLib with <code>ambiguity &le; 0.20</code>, or fuse with <code>eidos:localization.imu_fuse</code> to pick the yaw-consistent branch.</td></tr>
      <tr><td>Reported robot Z floats 15–30 cm above/below the carpet</td><td>Camera pitch/roll extrinsic mount angle off by 2–5°</td><td>Re-measure camera pitch relative to flat chassis floor in Atlas <em>Results → 3D Field &amp; Localization</em> (Robot Space) and verify Z reads <code>0.00 ± 0.04 m</code> at 2 m range.</td></tr>
      <tr><td>Distance reads 10% too far across all ranges</td><td>Wrong <code>tag_size_m</code> or uncalibrated focal length (<code>fx, fy</code>)</td><td>Confirm <code>0.1651 m</code> (6.5&quot;) tag width and complete a &lt;0.35 px ChArUco calibration in Atlas.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-stereo-depth`,section:`nodes`,title:`Stereo Vision & Depth Maps`,lead:`Split side-by-side stereo feeds, compute metric disparity via Semi-Global Block Matching (SGBM), or estimate keyframe monocular depth.`,keywords:[`stereo`,`depth`,`sgbm`,`disparity`,`split_sbs`,`mono_keyframe`,`point cloud`,`baseline`,`metric`],sections:[{id:`stereo-nodes`,heading:`Stereo & Depth Operator Reference`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Key Parameters &amp; Notes</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:stereo.split_sbs</code></td><td><code>frame → left, right</code></td><td>Splits a single side-by-side stereo camera frame (e.g., <code>2560×720</code>) into synchronized <code>1280×720</code> left and right frames with optional <code>swap_lr</code> and <code>crop_px</code> seam trim.</td></tr>
      <tr><td><code>eidos:depth.stereo</code></td><td><code>left, right → depth</code></td><td>Lightweight block-matching stereo disparity solver optimized for fast obstacle distance checks.</td></tr>
      <tr><td><code>eidos:depth.stereo_sgbm</code></td><td><code>left, right, orientation → depth, map</code></td><td>Semi-Global Block Matching (SGBM) producing clean metric depth maps and 3D obstacle point clouds (<code>num_disparities</code>: 16–160, <code>max_depth_m</code>: 1–15 m).</td></tr>
      <tr><td><code>eidos:depth.mono_keyframe</code></td><td><code>frame, orientation → depth, pose</code></td><td>Monocular multi-view keyframe depth estimator using robot motion parallax (<code>min_parallax_px</code>, <code>max_depth_m</code>).</td></tr>
    </tbody>
  </table>
</div>`,media:[{file:`demo-depth-split.gif`,alt:`Inspect live 2D Turbo depth and 3D depth point cloud inside the unified Results workspace`,caption:`Walkthrough — Inspect the live 2D Turbo Depth Map and 3D Depth point cloud directly inside the unified Results scene.`,badge:`Walkthrough · Live Depth`}],visual:{id:`stereoSlam`,caption:`Figure 12 — Side-by-side stereo splitting and SGBM disparity on the picture as it comes (not rectified yet), and the 3D map.`}},{id:`stereo-tuning-failures`,heading:`Stereo SGBM Parameter Tuning, µs Budget & Failure Modes`,html:`
<p><strong>Expected Execution Budget:</strong> <code>eidos:stereo.split_sbs</code> uses <code>160–240 µs</code> (zero-copy stride split on aligned frames); <code>eidos:depth.stereo_sgbm</code> at <code>640×360</code> with <code>num_disparities: 64</code> uses <code>3,800–5,400 µs</code> (jumping to <code>11,000+ µs</code> at <code>1280×720</code> or <code>num_disparities: 128</code>).</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>num_disparities</code></td><td><code>64</code></td><td><code>48 – 128</code> (multiple of 16)</td><td>Sets minimum measurable range (<code>Z_min = f·B / num_disparities</code>). Higher values see closer obstacles but scale compute linearly.</td></tr>
      <tr><td><code>block_size</code></td><td><code>5</code></td><td><code>3 – 9</code> (odd)</td><td>Correlation window. <code>5</code> preserves sharp robot bumper edges; <code>7–9</code> smooths textureless field walls at the cost of fatter obstacle silhouettes.</td></tr>
      <tr><td><code>uniqueness_ratio</code></td><td><code>12</code></td><td><code>8 – 20</code></td><td>Minimum percent margin by which the winning disparity must beat the runner-up. Higher values eliminate false floating speckles on glossy polycarbonate.</td></tr>
      <tr><td><code>speckle_window_size</code></td><td><code>100 px</code></td><td><code>60 – 200 px</code></td><td>Discards tiny isolated disparity islands smaller than this pixel area.</td></tr>
      <tr><td><code>max_depth_m</code></td><td><code>6.0 m</code></td><td><code>3.5 – 8.0 m</code></td><td>Clips noisy far-field pixels where stereo depth variance grows as <code>Z²</code>.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Root Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td>Depth map is mostly black/invalid even on textured obstacles</td><td>Left and right eyes swapped (<code>swap_lr</code>) or missing stereo epipolar rectification</td><td>Toggle <code>swap_lr: 1</code> on <code>eidos:stereo.split_sbs</code> and verify stereo calibration baseline is positive in Atlas.</td></tr>
      <tr><td>Ghost obstacle points float in mid-air near shiny metal trusses</td><td><code>uniqueness_ratio</code> too low or specular reflections violating epipolar consistency</td><td>Raise <code>uniqueness_ratio</code> to <code>15–18</code> and enable <code>speckle_window_size: 120</code>.</td></tr>
      <tr><td>Stereo frame rate drops below 30 FPS</td><td>Running SGBM at full <code>1280×720</code> with <code>num_disparities: 128</code></td><td>Insert <code>eidos:geometry.resize</code> to <code>640×360</code> per eye and cap <code>num_disparities: 64</code>.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-3d-slam`,section:`nodes`,title:`3D Reconstruction, Dense Mapping & SLAM`,lead:`Fuse keyframe depth clouds and IMU-anchored poses into persistent 3D occupancy maps streamed live to Atlas Field & Robot Space.`,keywords:[`3d`,`slam`,`mapping`,`dense.map`,`mapping.live_map`,`reconstruction`,`voxel`,`point cloud`,`obstacle`],sections:[{id:`slam-nodes`,heading:`3D Mapping & Reconstruction Operators`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:dense.map</code></td><td><code>depth, pose, intrinsics → cloud</code></td><td>Back-projects valid metric depth pixels into filtered 3D point clouds with ground-plane clipping and voxel downsampling.</td></tr>
      <tr><td><code>eidos:mapping.live_map</code></td><td><code>cloud, robot_pose → map</code></td><td>Accumulates robot-relative depth clouds into a rolling spatial voxel map anchored in Field Space or Robot Space for dynamic obstacle avoidance.</td></tr>
      <tr><td><code>eidos:reconstruction.tsdf_fuse</code></td><td><code>depth, pose → surface</code></td><td>Integrates sequential depth frames into a truncated signed distance field to smooth stereo sensor noise into clean obstacle surfaces.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout"><strong>Tip for FRC Obstacle Detection:</strong> Set a carpet floor clip at <code>z &gt; 0.08 m</code> and ceiling clip at <code>z &lt; 1.8 m</code> inside <code>eidos:dense.map</code> so arena trusses and field carpet never trigger false obstacle hits.</div>`}]},{id:`nodes-motion-tracking`,section:`nodes`,title:`Motion, Optical Flow & Object Tracking (12 Nodes)`,lead:`Detect moving robots, airborne game pieces, and optical flow vectors using all 12 built-in Eidos motion operators.`,keywords:[`motion`,`optical flow`,`block_flow`,`sparse_flow`,`background`,`frame_difference`,`scene_change`,`trail`,`heat_map`],sections:[{id:`motion-catalog`,heading:"All 12 `eidos:motion.*` Operators",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Description &amp; Use Case</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:motion.frame_difference</code></td><td>Signed difference between consecutive frames for fast motion onset detection.</td></tr>
      <tr><td><code>eidos:motion.absolute_difference</code></td><td>Unsigned pixel-wise delta between current and reference frames.</td></tr>
      <tr><td><code>eidos:motion.threshold_difference</code></td><td>Binarizes frame deltas directly into a moving-object <code>Mask</code>.</td></tr>
      <tr><td><code>eidos:motion.running_average_background</code></td><td>Exponentially weighted adaptive background model separating static field walls from moving robots.</td></tr>
      <tr><td><code>eidos:motion.running_variance_background</code></td><td>Per-pixel statistical background variance model rejecting flickering arena LEDs or shadows.</td></tr>
      <tr><td><code>eidos:motion.regions</code></td><td>Extracts bounding boxes and centroids of active motion clusters.</td></tr>
      <tr><td><code>eidos:motion.scene_change</code></td><td>Emits a boolean trigger when global frame energy jumps (e.g., robot collision or camera occlusion).</td></tr>
      <tr><td><code>eidos:motion.sparse_flow</code></td><td>Lucas-Kanade pyramidal optical flow tracking Shi-Tomasi / FAST features between frames.</td></tr>
      <tr><td><code>eidos:motion.block_flow</code></td><td>Dense grid block-matching motion vectors ideal for estimating fast robot velocity over carpet texture.</td></tr>
      <tr><td><code>eidos:motion.heat_map_fade</code></td><td>Accumulates decaying motion density heatmaps for pit practice traffic analysis.</td></tr>
      <tr><td><code>eidos:motion.highlight</code> / <code>motion.trail</code></td><td>Renders highlighted moving silhouettes and fading motion-history trails onto debug video streams.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-fusion-sensors`,section:`nodes`,title:`Localization Fusion & Hardware Sensors`,lead:`Fuse local AprilTag poses, external Limelight/PhotonVision/Orion poses, and live Lemnos IMU, power, thermal, and LED resources.`,keywords:[`fusion`,`imu_fuse`,`multi_pose_fuse`,`lemnos.imu`,`lemnos.orientation`,`lemnos.magnetometer`,`lemnos.power`,`lemnos.thermal`,`lemnos.lights`,`lemnos.read`,`lemnos.write`],sections:[{id:`fusion-nodes`,heading:`Localization Fusion Operators`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Behavior &amp; Parameters</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:localization.imu_fuse</code></td><td><code>pose, orientation → robot_pose</code></td><td>Fuses single-camera vision pose with high-rate Lemnos IMU orientation to eliminate yaw jitter and smoothly coast across 1–4 frame occlusions.</td></tr>
      <tr><td><code>eidos:localization.multi_pose_fuse</code></td><td><code>primary_pose, external_pose, imu → robot_pose</code></td><td>Inverse-variance 6-DOF pose fusion combining local AprilTags, peer Orion Raze boards, Limelight MegaTag2, and PhotonVision with <code>vision_weight</code>, <code>imu_weight</code>, and <code>max_age_ms</code> staleness rejection.</td></tr>
    </tbody>
  </table>
</div>`,visual:{id:`multiSourceFusion`,caption:`Figure 13 — Multi-camera + external NT4/Orion + Lemnos IMU 6-DOF fusion architecture.`}},{id:`lemnos-nodes`,heading:"All 9 `lemnos.*` Hardware Sensor & Actuator Nodes",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Outputs / Inputs</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>lemnos.imu</code></td><td>Out: <code>accel</code>, <code>gyro</code></td><td>Raw 3-axis linear acceleration (m/s²) and angular velocity (rad/s) in FLU.</td></tr>
      <tr><td><code>lemnos.orientation</code></td><td>Out: <code>orientation: Pose</code></td><td>Hardware-fused board quaternion and roll/pitch/yaw heading.</td></tr>
      <tr><td><code>lemnos.magnetometer</code></td><td>Out: <code>mag: Scalar</code></td><td>3-axis magnetic field vector for drift stabilization when far from motor magnets.</td></tr>
      <tr><td><code>lemnos.power</code></td><td>Out: <code>volts</code>, <code>watts</code></td><td>Live supply bus voltage and board power draw telemetry for brownout monitoring.</td></tr>
      <tr><td><code>lemnos.thermal</code></td><td>Out: <code>temp_c: Scalar</code></td><td>Real-time board temperature in °C.</td></tr>
      <tr><td><code>lemnos.lights</code></td><td>In: <code>trigger: Bool</code></td><td>Triggers Raze's 16-LED ring directly from pipeline detections (e.g., solid green on AprilTag lock).</td></tr>
      <tr><td><code>lemnos.read</code> / <code>lemnos.write</code> / <code>lemnos.catalog</code></td><td>Dynamic scalar/pose/bool</td><td>Generic typed access to any Lemnos sensor, actuator, or hardware inventory channel advertised by the board.</td></tr>
    </tbody>
  </table>
</div>`},{id:`fusion-tuning-failures`,heading:`Fusion Parameters, µs Budget & Failure Modes`,html:`
<p><strong>Expected Execution Budget:</strong> <code>lemnos.orientation</code> and <code>lemnos.imu</code> read lock-free shared-memory snapshots in <code>15–30 µs</code>; <code>eidos:localization.imu_fuse</code> executes in <code>35–60 µs</code>; <code>eidos:localization.multi_pose_fuse</code> across 3–4 sources runs in <code>65–130 µs</code>.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>vision_weight</code></td><td><code>0.75</code></td><td><code>0.60 – 0.90</code></td><td>Weight placed on multi-tag vision updates relative to prior fused state; lower values smooth jitter at the cost of ~15 ms extra settling lag.</td></tr>
      <tr><td><code>imu_weight</code></td><td><code>0.85</code></td><td><code>0.75 – 0.95</code></td><td>Controls how strongly Lemnos IMU orientation dominates heading during single-tag frames and high-speed turns.</td></tr>
      <tr><td><code>max_age_ms</code></td><td><code>200 ms</code></td><td><code>100 – 250 ms</code></td><td>Rejects stale external NT4/Orion poses so a disconnected peer camera never drags the fused pose backward.</td></tr>
      <tr><td><code>outlier_gate_m</code></td><td><code>1.5 m</code></td><td><code>0.8 – 2.5 m</code></td><td>Mahalanobis / Euclidean jump gate rejecting wild single-camera outlier poses when ≥1 other source agrees with IMU prediction.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Root Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td>Fused pose drifts steadily sideways when no tags are visible</td><td><code>imu_fuse</code> coasting without wheel odometry</td><td>Always feed fused vision poses into WPILib <code>SwerveDrivePoseEstimator</code> on the robot controller rather than relying on vision-only dead reckoning.</td></tr>
      <tr><td>Yaw oscillates ±10° between local Raze and peer Limelight/PhotonVision</td><td>Extrinsic camera-to-robot yaw mount offsets disagree between boards</td><td>Verify every camera's mount transform uses the same WPILib FLU robot center origin (<code>+X</code> forward, <code>+Y</code> left, <code>+Z</code> up).</td></tr>
      <tr><td>External NT4 source stops updating mid-match</td><td><code>max_age_ms</code> exceeded due to Wi-Fi / switch congestion</td><td>Wire all vision boards over dedicated Ethernet switch on the robot and check link telemetry in Atlas <em>System ▾ → Logs</em> &amp; <em>Network &amp; NT4</em>.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-draw-export`,section:`nodes`,title:`Drawing Overlays & JSON Exporters (10 Nodes)`,lead:`Annotate driver-station streams with detections, 3D pose axes, flow vectors, and heatmaps, or export compact JSON clouds.`,keywords:[`draw`,`overlay`,`draw.detections`,`draw.pose_axes`,`draw.contours`,`draw.flow_vectors`,`draw.heat_map`,`export.depth_json`,`export.map_json`],sections:[{id:`draw-export-catalog`,heading:"All 8 `eidos:draw.*` + 2 `eidos:export.*` Operators",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:draw.detections</code></td><td>Draws AprilTag IDs, corner boxes, confidence badges, and target crosshairs onto preview frames.</td></tr>
      <tr><td><code>eidos:draw.pose_axes</code></td><td>Projects RGB 3D FLU coordinate axes (<code>X=Red, Y=Green, Z=Blue</code>) directly onto detected tags or objects.</td></tr>
      <tr><td><code>eidos:draw.contours</code></td><td>Outlines filtered contours, convex hulls, and centroids for game-piece debugging.</td></tr>
      <tr><td><code>eidos:draw.component_bounds</code></td><td>Renders labeled bounding boxes around connected components.</td></tr>
      <tr><td><code>eidos:draw.flow_vectors</code></td><td>Overlays sparse or dense optical-flow velocity arrows onto the live stream.</td></tr>
      <tr><td><code>eidos:draw.heat_map</code> / <code>draw.label_map</code></td><td>Colorizes depth maps, motion density maps, or connected-component IDs with perceptually uniform colormaps.</td></tr>
      <tr><td><code>eidos:draw.primitives</code></td><td>Draws custom HUD reticles, intake alignment guide rails, and shooter range markers.</td></tr>
      <tr><td><code>eidos:export.depth_json</code></td><td>Serializes compact inverse-depth <code>grid_b64</code> grids (up to <code>200×150</code> = <code>30,000</code> points/frame) with camera intrinsics (<code>fx</code>, <code>fy</code>, <code>cx</code>, <code>cy</code>) and optional <code>world_from_cam</code> transform for zero-alloc unprojection into Atlas's unified <strong>Results</strong> 3D Depth layer and 2D Turbo Depth preview.</td></tr>
      <tr><td><code>eidos:export.map_json</code></td><td>Publishes incremental 3D reconstruction voxel/point maps for Atlas's unified <strong>Results</strong> 3D Map layer.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-recipes`,section:`nodes`,title:`Worked FRC Pipeline Recipes (4 Complete Graphs)`,lead:`End-to-end production Daedalus/Eidos multi-node pipeline blueprints with µs execution budgets, field-tested parameter tuning tables, and failure diagnostics.`,keywords:[`recipes`,`examples`,`apriltag`,`game piece`,`intake`,`mixed fleet`,`limelight`,`photonvision`,`stereo`,`3d`,`obstacle`,`proximity`,`turret`,`aiming`,`hsv`,`classifier`,`budget`],sections:[{id:`recipe-1-apriltag`,heading:`Recipe 1 — High-Speed Tracked AprilTag + Multi-Tag Field Pose (100 FPS)`,html:`
<p>The standard competition localization graph for every primary Raze camera on a swerve or tank drivetrain. Combines global-shutter capture, temporal ROI tracking (<code>eidos:detectors.aruco_tracked</code>), multi-tag bundle optimization (<code>eidos:aruco.multi_tag_pose</code>), reprojection residual quality gating, Lemnos IMU heading fusion, and instant LED lock feedback.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Capture</td><td><code>styx.camera_source</code> (1280×800@100)</td><td><code>150 µs</code></td><td>DMA handoff with hardware shutter <code>capture_ns</code></td></tr>
      <tr><td>2. Grayscale</td><td><code>eidos:color.to_luma</code></td><td><code>220 µs</code></td><td>Skipped automatically if sensor streams native Y8 mono</td></tr>
      <tr><td>3. Detection</td><td><code>eidos:detectors.aruco_tracked</code></td><td><code>1,650 µs</code> (tracked) / <code>3,400 µs</code> (full)</td><td>ROI tracking runs 5 of every 6 frames; full scan every 6th</td></tr>
      <tr><td>4. Pose + Residuals</td><td><code>aruco.multi_tag_pose</code> + <code>reprojection_residuals</code></td><td><code>145 µs</code></td><td>Joint LM bundle solve across all visible tags</td></tr>
      <tr><td>5. IMU Fusion + LED</td><td><code>lemnos.orientation</code> + <code>imu_fuse</code> + <code>lemnos.lights</code></td><td><code>75 µs</code></td><td>Lock-free IMU read + inverse-variance yaw fusion</td></tr>
      <tr><td>6. HUD Overlay</td><td><code>eidos:draw.pose_axes</code></td><td><code>240 µs</code></td><td>Zero cost (<code>0 µs</code>) when no preview stream is open</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end (10,000 µs available @ 100 FPS)</strong></td><td><strong><code>~2,480 µs</code> (tracked) / <code>~4,230 µs</code> (full)</strong></td><td><strong>&gt;57% CPU headroom on worst-case scan frames</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>cam.exposure_us</code></td><td><code>2000 µs</code></td><td><code>1400 – 2600 µs</code></td><td>Freezes AprilTag edges at 4.5 m/s linear and 360°/s spin; raise <code>gain_db</code> instead of exposure in dim gyms.</td></tr>
      <tr><td><code>cam.gain_db</code></td><td><code>5.0 dB</code></td><td><code>2.0 – 10.0 dB</code></td><td>Compensates brightness without introducing shutter blur.</td></tr>
      <tr><td><code>tags.track_pad_px</code></td><td><code>48 px</code></td><td><code>40 – 72 px</code></td><td>Search margin around last-frame tag bbox; wider prevents losing lock during violent swerve defense bumps.</td></tr>
      <tr><td><code>tags.full_scan_interval</code></td><td><code>6</code></td><td><code>4 – 8</code> frames</td><td>Lower discovers newly visible tags faster when turning corners; higher maximizes steady-state FPS headroom.</td></tr>
      <tr><td><code>tags.hamming_max</code></td><td><code>1</code></td><td><code>0 – 1</code></td><td>Corrects 1-bit decode noise at 4–6 m range while keeping false-positive ID rate near zero.</td></tr>
      <tr><td><code>pnp.max_ambiguity</code></td><td><code>0.20</code></td><td><code>0.15 – 0.22</code></td><td>Drops ambiguous single-tag planar flips before they reach <code>imu_fuse</code> or WPILib.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td>Single-tag pose snaps 180° when crossing dead-center of a Hub/Trench tag</td><td>Elastic pose flickers symmetrically across tag normal</td><td>Ensure <code>pnp.max_ambiguity &le; 0.20</code>, wire <code>imu.orientation</code> into <code>imu_fuse</code>, and keep robot-side single-tag theta std-dev at <code>999.0</code>.</td></tr>
      <tr><td>Tag count drops to 0 during 4 m/s auto paths</td><td><code>reproj_rms_px</code> spikes &gt;3.5 px right before dropout</td><td>Verify manual exposure is locked (&le;2000 µs) and bump <code>tags.track_pad_px</code> to <code>64</code>.</td></tr>
      <tr><td>Multi-tag pose disagrees with tape-measured field position by 15–25 cm</td><td>Consistent offset in Robot X/Y regardless of which tag is seen</td><td>Re-check camera-to-robot FLU mount translation and pitch in Atlas <em>Results → 3D Field &amp; Localization</em> (Robot Space); verify active season field layout JSON.</td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Recipe 1 — Complete Tracked AprilTag + Multi-Tag Field Pose Blueprint`,tabs:[{lang:`json`,label:`Graph Blueprint`,code:`{
  "name": "comp-apriltag-imu",
  "nodes": [
    { "id": "cam",    "op": "styx.camera_source",                  "params": { "mode": "1280x800@100", "exposure_us": 2000, "gain_db": 5.0 } },
    { "id": "luma",   "op": "eidos:color.to_luma" },
    { "id": "tags",   "op": "eidos:detectors.aruco_tracked",       "params": { "family": "tag36h11", "hamming_max": 1, "decimate": 1.0, "min_perimeter_px": 42, "decision_margin_min": 30.0, "track_pad_px": 48, "full_scan_interval": 6 } },
    { "id": "pnp",    "op": "eidos:aruco.multi_tag_pose",          "params": { "tag_size_m": 0.1651, "max_ambiguity": 0.20, "max_reproj_rms_px": 2.5 } },
    { "id": "resid",  "op": "eidos:calibration.reprojection_residuals" },
    { "id": "imu",    "op": "lemnos.orientation" },
    { "id": "fuse",   "op": "eidos:localization.imu_fuse",         "params": { "vision_weight": 0.80, "imu_weight": 0.88 } },
    { "id": "leds",   "op": "lemnos.lights" },
    { "id": "hud",    "op": "eidos:draw.pose_axes" }
  ],
  "edges": [
    ["cam.frame",        "luma.frame"],
    ["luma.frame",       "tags.frame"],
    ["tags.detections",  "pnp.detections"],
    ["pnp.robot_pose",   "resid.pose"],
    ["tags.detections",  "resid.img_pts"],
    ["pnp.robot_pose",   "fuse.pose"],
    ["imu.orientation",  "fuse.orientation"],
    ["tags.has_target",  "leds.trigger"],
    ["cam.frame",        "hud.frame"],
    ["fuse.robot_pose",  "hud.pose"]
  ],
  "published_outputs": {
    "tag_count":     "tags.count",
    "reproj_rms_px": "resid.rms_px",
    "has_target":    "tags.has_target"
  }
}`}]}},{id:`recipe-2-gamepiece`,heading:`Recipe 2 — Intake Game-Piece Detector with Custom Outputs`,html:`
<p>Tracks bright game pieces in the floor zone ahead of the intake and publishes <code>piece_tx_deg</code>, <code>piece_ty_deg</code>, <code>piece_area</code>, and <code>piece_locked</code> directly to PDLib <code>PortSignal</code> and NT4 at 100 FPS.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Capture + Floor ROI</td><td><code>styx.camera_source</code> + <code>eidos:geometry.crop</code></td><td><code>280 µs</code></td><td>Crops top 35% (arena stands/lights), cutting pixel count by 35%</td></tr>
      <tr><td>2. HSV Mask</td><td><code>eidos:color.convert</code> + <code>eidos:color.mask</code></td><td><code>620 µs</code></td><td>Vectorized RGB→HSV + circular hue threshold</td></tr>
      <tr><td>3. Binary Cleanup</td><td><code>mask.morphology</code> (open 5×5) + <code>remove_small_holes</code></td><td><code>410 µs</code></td><td>Removes carpet speckles and specular pinholes</td></tr>
      <tr><td>4. Contour Ranking</td><td><code>contour.find</code> + <code>contour.filter</code> + <code>contour.largest</code></td><td><code>340 µs</code></td><td>Filters by area, aspect ratio, and solidity</td></tr>
      <tr><td>5. Debug Overlay</td><td><code>eidos:draw.contours</code></td><td><code>190 µs</code></td><td>Skipped when no live stream is active</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end (10,000 µs @ 100 FPS)</strong></td><td><strong><code>~1,840 µs</code></strong></td><td><strong>Sustains full 100 FPS with &gt;80% headroom</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>crop.y_min_pct</code></td><td><code>35%</code></td><td><code>25% – 50%</code></td><td>Masks out alliance walls, driver stations, and overhead LEDs that share game-piece hues.</td></tr>
      <tr><td><code>mask.h / s / v</code></td><td><code>h:[6,26], s:[130,255], v:[80,255]</code></td><td>Calibrate on venue carpet</td><td>Lower <code>s</code> recovers shadowed pieces; raising <code>s</code> blocks tan wood or warm arena lighting.</td></tr>
      <tr><td><code>clean.kernel</code></td><td><code>5</code></td><td><code>3 – 7</code></td><td>5×5 open deletes thin floor tape reflections without erasing distant pieces at 3.5 m.</td></tr>
      <tr><td><code>filter.min_area</code></td><td><code>350 px²</code></td><td><code>200 – 900 px²</code></td><td>Controls max acquisition range vs. false-trigger immunity.</td></tr>
      <tr><td><code>filter.min_solidity</code></td><td><code>0.65</code></td><td><code>0.55 – 0.80</code></td><td>Rejects jagged reflections and partial bumper cutouts while passing solid/ring pieces.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td>Robot chases orange safety vests or alliance signage</td><td><code>piece_locked</code> stays true with high <code>ty_deg</code> near horizon</td><td>Increase <code>crop.y_min_pct</code> to clip above the field carpet horizon and add <code>aspect_ratio</code> bounds in <code>contour.filter</code>.</td></tr>
      <tr><td>Two adjacent game pieces merge into one huge centroid between them</td><td>Intake drives straight into the gap between two pieces</td><td>Insert <code>eidos:mask.distance_transform</code> + <code>eidos:mask.watershed_prep</code> before <code>contour.find</code> or rank by lowest-Y (closest) contour.</td></tr>
      <tr><td>Target flickers under overhead stadium glare</td><td>White specular hotspot splits the game-piece mask in half</td><td>Drop <code>cam.exposure_us</code> to <code>1600 µs</code> and increase <code>fill.max_area</code> to <code>400</code> on <code>remove_small_holes</code>.</td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Recipe 2 — HSV + Morphology + Contour Ranking Blueprint`,tabs:[{lang:`json`,label:`Graph Blueprint`,code:`{
  "name": "intake-gamepiece",
  "nodes": [
    { "id": "cam",     "op": "styx.camera_source",            "params": { "mode": "1280x800@100", "exposure_us": 2000, "gain_db": 2.0 } },
    { "id": "crop",    "op": "eidos:geometry.crop",           "params": { "y_min_pct": 35, "y_max_pct": 100 } },
    { "id": "hsv",     "op": "eidos:color.convert",           "params": { "to": "hsv" } },
    { "id": "mask",    "op": "eidos:color.mask",              "params": { "h": [6, 26], "s": [130, 255], "v": [80, 255] } },
    { "id": "clean",   "op": "eidos:mask.morphology",         "params": { "op": "open", "kernel": 5 } },
    { "id": "fill",    "op": "eidos:mask.remove_small_holes", "params": { "max_area": 240 } },
    { "id": "blobs",   "op": "eidos:contour.find" },
    { "id": "filter",  "op": "eidos:contour.filter",          "params": { "min_area": 350, "max_area": 180000, "min_solidity": 0.65, "aspect_min": 0.5, "aspect_max": 2.2 } },
    { "id": "best",    "op": "eidos:contour.largest" },
    { "id": "overlay", "op": "eidos:draw.contours" }
  ],
  "edges": [
    ["cam.frame",      "crop.frame"],
    ["crop.frame",     "hsv.frame"],
    ["hsv.frame",      "mask.frame"],
    ["mask.mask",      "clean.mask"],
    ["clean.mask",     "fill.mask"],
    ["fill.mask",      "blobs.mask"],
    ["blobs.contours", "filter.contours"],
    ["filter.contours","best.contours"],
    ["crop.frame",     "overlay.frame"],
    ["filter.contours","overlay.contours"]
  ],
  "published_outputs": {
    "piece_tx_deg": "best.tx_deg",
    "piece_ty_deg": "best.ty_deg",
    "piece_area":   "best.area_pct",
    "piece_locked": "best.found"
  }
}`}]}},{id:`recipe-3-mixed-fleet`,heading:`Recipe 3 — Mixed-Fleet Raze + Limelight + Prometheus PhotonVision Fusion`,html:`
<p>Runs on your primary Raze or WPILib SystemCore to combine local AprilTags with a peer Raze over Orion plus an existing Limelight or Prometheus PhotonVision unit over NT4 into one unified, staleness-gated 6-DOF pose.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Local Vision</td><td><code>styx.camera_source</code> + <code>aruco_tracked</code> + <code>multi_tag_pose</code></td><td><code>2,100 µs</code></td><td>Primary local board AprilTag solve</td></tr>
      <tr><td>2. External Ingest</td><td><code>nt4_limelight_source</code> + <code>nt4_photonvision_source</code> + <code>orion_pose_source</code></td><td><code>110 µs</code></td><td>Non-blocking lock-free snapshot reads from background I/O threads</td></tr>
      <tr><td>3. Shared IMU</td><td><code>helios.orion_imu_source</code></td><td><code>30 µs</code></td><td>SystemCore or primary Raze fused quaternion</td></tr>
      <tr><td>4. Cascaded Fusion</td><td>2× <code>eidos:localization.multi_pose_fuse</code></td><td><code>150 µs</code></td><td>Inverse-variance 6-DOF fusion + outlier rejection</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end</strong></td><td><strong><code>~2,390 µs</code> (tracked) / <code>~4,150 µs</code> (full)</strong></td><td><strong>Zero blocking on offline peers</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>limelight.min_tags</code></td><td><code>1</code></td><td><code>1 – 2</code></td><td>Set to <code>2</code> when Limelight is mounted high/rear and only trusted for multi-tag corrections.</td></tr>
      <tr><td><code>fuse_*.vision_weight</code></td><td><code>0.75</code></td><td><code>0.65 – 0.85</code></td><td>Balances fast convergence against jitter smoothing across heterogeneous cameras.</td></tr>
      <tr><td><code>fuse_*.max_age_ms</code></td><td><code>200 ms</code></td><td><code>100 – 220 ms</code></td><td>Excludes stalled Ethernet/NT4 feeds so a rebooting camera never anchors the fused pose in the past.</td></tr>
      <tr><td><code>fuse_*.outlier_gate_m</code></td><td><code>1.5 m</code></td><td><code>0.9 – 2.0 m</code></td><td>Drops any single peer that disagrees with the consensus cluster by more than the gate radius.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td>Fused pose bounces 30–50 cm back and forth whenever two cameras see tags simultaneously</td><td>Sawtooth X/Y trace in AdvantageScope / Elastic</td><td>One camera's robot-to-camera extrinsic translation or yaw sign is inverted; verify each board independently in Atlas <em>Results → 3D Field &amp; Localization</em> first.</td></tr>
      <tr><td>External NT4 camera never contributes to fused pose</td><td>Peer tag count stays 0 in Daedalus metrics</td><td>Verify NT4 table name (<code>limelight</code> vs <code>limelight-front</code>) and confirm board is pointed at the roboRIO / SystemCore NT4 server IP.</td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Recipe 3 — Multi-Source 6-DOF Fusion Blueprint`,tabs:[{lang:`json`,label:`Graph Blueprint`,code:`{
  "name": "mixed-fleet-fusion",
  "nodes": [
    { "id": "local_cam",  "op": "styx.camera_source",             "params": { "mode": "1280x800@100", "exposure_us": 2000, "gain_db": 5.0 } },
    { "id": "local_luma", "op": "eidos:color.to_luma" },
    { "id": "local_tags", "op": "eidos:detectors.aruco_tracked",  "params": { "family": "tag36h11", "hamming_max": 1 } },
    { "id": "local_pnp",  "op": "eidos:aruco.multi_tag_pose",     "params": { "max_ambiguity": 0.20 } },
    { "id": "limelight",  "op": "helios.nt4_limelight_source",    "params": { "table": "limelight", "min_tags": 1, "max_ambiguity": 0.22 } },
    { "id": "photon",     "op": "helios.nt4_photonvision_source", "params": { "camera_name": "rear_cam", "max_ambiguity": 0.20 } },
    { "id": "peer_raze",  "op": "helios.orion_pose_source",       "params": { "peer_id": "raze-left", "topic": "detections" } },
    { "id": "imu",        "op": "helios.orion_imu_source",        "params": { "peer_id": "systemcore" } },
    { "id": "fuse_ab",    "op": "eidos:localization.multi_pose_fuse", "params": { "vision_weight": 0.75, "imu_weight": 0.85, "max_age_ms": 180, "outlier_gate_m": 1.4 } },
    { "id": "fuse_cd",    "op": "eidos:localization.multi_pose_fuse", "params": { "vision_weight": 0.75, "imu_weight": 0.85, "max_age_ms": 180, "outlier_gate_m": 1.4 } },
    { "id": "fuse_all",   "op": "eidos:localization.multi_pose_fuse", "params": { "vision_weight": 0.80, "imu_weight": 0.88, "max_age_ms": 180, "outlier_gate_m": 1.4 } }
  ],
  "edges": [
    ["local_cam.frame",      "local_luma.frame"],
    ["local_luma.frame",     "local_tags.frame"],
    ["local_tags.detections","local_pnp.detections"],
    ["local_pnp.robot_pose", "fuse_ab.primary_pose"],
    ["peer_raze.pose",       "fuse_ab.external_pose"],
    ["imu.orientation",      "fuse_ab.imu"],
    ["limelight.pose",       "fuse_cd.primary_pose"],
    ["photon.pose",          "fuse_cd.external_pose"],
    ["imu.orientation",      "fuse_cd.imu"],
    ["fuse_ab.robot_pose",   "fuse_all.primary_pose"],
    ["fuse_cd.robot_pose",   "fuse_all.external_pose"],
    ["imu.orientation",      "fuse_all.imu"]
  ],
  "published_outputs": {
    "fused_valid":     "fuse_all.valid",
    "active_sources":  "fuse_all.source_count"
  }
}`}]}},{id:`recipe-4-stereo-3d`,heading:`Recipe 4 — Side-by-Side USB Stereo 3D Obstacle Mapping`,html:`
<p>Turns a single USB side-by-side stereo camera plugged into Raze or SystemCore into a real-time metric 3D obstacle map streamed directly to Atlas's unified <strong>Results</strong> workspace (<strong>Depth</strong> layer &amp; 2D Turbo Depth Map) at 60 FPS.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Capture + Split</td><td><code>styx.second</code> (2560×720@60) + <code>eidos:stereo.split_sbs</code></td><td><code>410 µs</code></td><td>Produces synchronized <code>1280×720</code> left/right views</td></tr>
      <tr><td>2. Downscale</td><td>2× <code>eidos:geometry.resize</code> (to <code>640×360</code>)</td><td><code>520 µs</code></td><td>Cuts SGBM work by 4× while keeping cm-level obstacle accuracy</td></tr>
      <tr><td>3. Disparity</td><td><code>eidos:depth.stereo_sgbm</code> (64 disp, block 5)</td><td><code>4,400 µs</code></td><td>Semi-Global Block Matching with uniqueness &amp; speckle filtering</td></tr>
      <tr><td>4. Point Cloud + Map</td><td><code>eidos:dense.map</code> + <code>eidos:mapping.live_map</code></td><td><code>1,350 µs</code></td><td>Carpet/truss Z-clip + voxel grid integration</td></tr>
      <tr><td>5. JSON Export</td><td><code>eidos:export.depth_json</code> + <code>eidos:export.map_json</code></td><td><code>480 µs</code></td><td>Streams throttled 3D preview to Atlas when connected</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end (16,667 µs @ 60 FPS)</strong></td><td><strong><code>~7,160 µs</code></strong></td><td><strong>Comfortably sustains 60 FPS with &gt;55% headroom</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>split.swap_lr</code></td><td><code>0</code></td><td><code>0</code> or <code>1</code></td><td>Must place physical left eye on <code>left</code> output; inverted eyes yield zero valid disparity.</td></tr>
      <tr><td><code>sgbm.num_disparities</code></td><td><code>64</code></td><td><code>48 – 96</code></td><td>64 disparities resolves obstacles down to ~0.45 m on a 60 mm baseline at <code>640×360</code>.</td></tr>
      <tr><td><code>cloud.z_min_m / z_max_m</code></td><td><code>0.08 / 1.80 m</code></td><td><code>0.06 – 0.14 / 1.4 – 2.2 m</code></td><td>Clips out field carpet and overhead stadium lighting trusses.</td></tr>
      <tr><td><code>cloud.voxel_m</code></td><td><code>0.05 m</code></td><td><code>0.04 – 0.10 m</code></td><td>Controls point-cloud density vs. Orion bandwidth and map memory footprint.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td>Carpet registers as a solid wall 1 m in front of the robot</td><td>False obstacle cloud sloping upward with range</td><td>Verify camera mount pitch in Atlas <em>Results → 3D Field &amp; Localization</em> (Robot Space) and raise <code>cloud.z_min_m</code> to <code>0.10 m</code>.</td></tr>
      <tr><td>Stereo cloud streaks or duplicates moving defense robots</td><td>Ghost trails persist in <code>live_map</code></td><td>Enable rolling voxel decay (<code>decay_sec: 1.5</code>) in <code>eidos:mapping.live_map</code> so dynamic robots clear promptly.</td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Recipe 4 — Side-by-Side Stereo SGBM + 3D Map Blueprint`,tabs:[{lang:`json`,label:`Graph Blueprint`,code:`{
  "name": "sbs-stereo-obstacle-map",
  "nodes": [
    { "id": "sbs_cam", "op": "styx.second",             "params": { "mode": "2560x720@60", "exposure_us": 2500, "gain_db": 4.0 } },
    { "id": "split",   "op": "eidos:stereo.split_sbs",  "params": { "swap_lr": 0, "crop_px": 0 } },
    { "id": "res_l",   "op": "eidos:geometry.resize",   "params": { "width": 640, "height": 360 } },
    { "id": "res_r",   "op": "eidos:geometry.resize",   "params": { "width": 640, "height": 360 } },
    { "id": "imu",     "op": "lemnos.orientation" },
    { "id": "sgbm",    "op": "eidos:depth.stereo_sgbm", "params": { "num_disparities": 64, "block_size": 5, "uniqueness_ratio": 14, "speckle_window_size": 100, "max_depth_m": 6.0 } },
    { "id": "cloud",   "op": "eidos:dense.map",         "params": { "z_min_m": 0.08, "z_max_m": 1.80, "voxel_m": 0.05 } },
    { "id": "live3d",  "op": "eidos:mapping.live_map",  "params": { "decay_sec": 1.5 } },
    { "id": "exp_d",   "op": "eidos:export.depth_json" },
    { "id": "exp_m",   "op": "eidos:export.map_json" }
  ],
  "edges": [
    ["sbs_cam.frame",  "split.frame"],
    ["split.left",     "res_l.frame"],
    ["split.right",    "res_r.frame"],
    ["res_l.frame",    "sgbm.left"],
    ["res_r.frame",    "sgbm.right"],
    ["imu.orientation","sgbm.orientation"],
    ["sgbm.depth",     "cloud.depth"],
    ["imu.orientation","cloud.pose"],
    ["cloud.cloud",    "live3d.cloud"],
    ["sgbm.depth",     "exp_d.depth"],
    ["live3d.map",     "exp_m.map"]
  ]
}`}]}},{id:`recipe-5-stereo-proximity`,heading:`Recipe 5 — Concurrent Stereo Depth + Obstacle Proximity Zone`,html:`
<p>Extends stereo disparity with a concurrent robot-corridor proximity evaluator for autonomous collision avoidance and speed clamping. While one branch feeds Atlas 3D visualization, the parallel proximity branch slices the metric depth map into left, center, and right forward sectors (matching bumper width + margin) and publishes <code>obstacle_min_dist_m</code>, <code>obstacle_left_m</code>, <code>obstacle_right_m</code>, and <code>obstacle_stop_zone</code> directly to PDLib <code>PortSignal</code>.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Synced Stereo Capture</td><td><code>styx.stereo_source</code> (<code>640×360@60</code>)</td><td><code>340 µs</code></td><td>Hardware or timestamp-matched stereo pair</td></tr>
      <tr><td>2. SGBM Disparity</td><td><code>eidos:depth.stereo_sgbm</code> (64 disp)</td><td><code>4,300 µs</code></td><td>Produces metric 16-bit depth plane in millimeters</td></tr>
      <tr><td>3. Floor-Clipped Cloud</td><td><code>eidos:dense.map</code> (corridor XY/Z box)</td><td><code>890 µs</code></td><td>Filters strictly to robot width (<code>±0.48 m</code>) and height (<code>0.10–1.50 m</code>)</td></tr>
      <tr><td>4. Proximity Sector Stats</td><td><code>eidos:geometry.crop</code> + <code>eidos:color.percentiles</code></td><td><code>460 µs</code></td><td>Uses P5 depth percentile (not absolute min) to reject single-pixel outliers</td></tr>
      <tr><td>5. Concurrent 3D Export</td><td><code>eidos:mapping.live_map</code> + <code>eidos:draw.heat_map</code></td><td><code>920 µs</code></td><td>Runs concurrently on the shared zero-copy depth buffer</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end (16,667 µs @ 60 FPS)</strong></td><td><strong><code>~6,910 µs</code></strong></td><td><strong>~14 ms capture-to-robot-stop latency at 60 FPS</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>corridor.y_half_m</code></td><td><code>0.48 m</code></td><td><code>0.40 – 0.60 m</code></td><td>Half-width of robot bumper envelope plus turning clearance; wider triggers on robots passing beside you.</td></tr>
      <tr><td><code>zone_p5.percentile</code></td><td><code>5%</code></td><td><code>3% – 10%</code></td><td>Robust closest-obstacle estimator. <code>0%</code> (raw min) causes false emergency stops from single speckle pixels; <code>5%</code> requires a solid cluster.</td></tr>
      <tr><td><code>stop_thresh.min_m</code></td><td><code>0.85 m</code></td><td><code>0.60 – 1.40 m</code></td><td>Triggers <code>obstacle_stop_zone = true</code> so autonomous path follower slows or replans around stalled robots.</td></tr>
      <tr><td><code>sgbm.uniqueness_ratio</code></td><td><code>15</code></td><td><code>12 – 20</code></td><td>Critical for proximity zones: prevents shiny polycarbonate walls from injecting fake close-range depth hits.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td><code>obstacle_stop_zone</code> trips randomly on an open field</td><td>Single-frame dips in <code>obstacle_min_dist_m</code> down to 0.35 m</td><td>Switch depth aggregation from raw min to <code>P5</code> percentile (<code>eidos:color.percentiles</code>) and require 2 consecutive frames in robot code.</td></tr>
      <tr><td>Robot stops for its own intake or swerve bumper corners</td><td>Constant obstacle reading at <code>0.40–0.55 m</code> even in empty pit</td><td>Set <code>cloud.x_min_m: 0.55</code> (beyond forward bumper/intake overhang) or mask out static robot geometry via <code>eidos:geometry.crop</code>.</td></tr>
      <tr><td>Black anodized robot frames vanish at &gt;2.5 m</td><td>Low texture contrast causes invalid disparity holes</td><td>Enable moderate sensor gain (<code>6–8 dB</code>) and lower <code>sgbm.uniqueness_ratio</code> from <code>18</code> to <code>12</code>.</td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Recipe 5 — Concurrent Stereo Depth + Obstacle Proximity Zone Blueprint`,tabs:[{lang:`json`,label:`Graph Blueprint`,code:`{
  "name": "stereo-obstacle-proximity",
  "nodes": [
    { "id": "stereo",   "op": "styx.stereo_source",       "params": { "mode": "640x360@60", "sync_tol_ms": 2.0, "exposure_us": 2200, "gain_db": 6.0 } },
    { "id": "imu",      "op": "lemnos.orientation" },
    { "id": "sgbm",     "op": "eidos:depth.stereo_sgbm",  "params": { "num_disparities": 64, "block_size": 5, "uniqueness_ratio": 15, "speckle_window_size": 120, "max_depth_m": 5.5 } },
    { "id": "corridor", "op": "eidos:dense.map",          "params": { "x_min_m": 0.50, "x_max_m": 4.50, "y_min_m": -0.48, "y_max_m": 0.48, "z_min_m": 0.10, "z_max_m": 1.50, "voxel_m": 0.05 } },
    { "id": "roi_l",    "op": "eidos:geometry.crop",      "params": { "x_min_pct": 10, "x_max_pct": 42, "y_min_pct": 30, "y_max_pct": 85 } },
    { "id": "roi_c",    "op": "eidos:geometry.crop",      "params": { "x_min_pct": 35, "x_max_pct": 65, "y_min_pct": 30, "y_max_pct": 85 } },
    { "id": "roi_r",    "op": "eidos:geometry.crop",      "params": { "x_min_pct": 58, "x_max_pct": 90, "y_min_pct": 30, "y_max_pct": 85 } },
    { "id": "stat_l",   "op": "eidos:color.percentiles",  "params": { "p": [5, 50], "ignore_zero": true } },
    { "id": "stat_c",   "op": "eidos:color.percentiles",  "params": { "p": [5, 50], "ignore_zero": true } },
    { "id": "stat_r",   "op": "eidos:color.percentiles",  "params": { "p": [5, 50], "ignore_zero": true } },
    { "id": "live3d",   "op": "eidos:mapping.live_map",   "params": { "decay_sec": 1.0 } },
    { "id": "heat",     "op": "eidos:draw.heat_map" },
    { "id": "exp_m",    "op": "eidos:export.map_json" }
  ],
  "edges": [
    ["stereo.left",    "sgbm.left"],
    ["stereo.right",   "sgbm.right"],
    ["imu.orientation","sgbm.orientation"],
    ["sgbm.depth",     "corridor.depth"],
    ["imu.orientation","corridor.pose"],
    ["corridor.cloud", "live3d.cloud"],
    ["live3d.map",     "exp_m.map"],
    ["sgbm.depth",     "roi_l.frame"],
    ["sgbm.depth",     "roi_c.frame"],
    ["sgbm.depth",     "roi_r.frame"],
    ["roi_l.frame",    "stat_l.frame"],
    ["roi_c.frame",    "stat_c.frame"],
    ["roi_r.frame",    "stat_r.frame"],
    ["sgbm.depth",     "heat.frame"]
  ],
  "published_outputs": {
    "obstacle_left_m":     "stat_l.p5_meters",
    "obstacle_min_dist_m": "stat_c.p5_meters",
    "obstacle_right_m":    "stat_r.p5_meters",
    "obstacle_stop_zone":  "corridor.has_points_within_0_85m"
  }
}`}]}},{id:`recipe-6-dual-hsv-ai`,heading:`Recipe 6 — Dual-Mode Game-Piece HSV + AI Classifier Confirmation`,html:`
<p>Solves the classic FRC color-thresholding dilemma: HSV masking gives sub-pixel 100 FPS centroids, but can get fooled by same-colored alliance bumpers, floor tape, or team shirts. This two-stage graph uses fast HSV + contour filtering to propose the best candidate blob, crops a tight <code>128×128</code> patch via <code>eidos:sampling.patch</code>, and runs a lightweight INT8 classifier (<code>eidos:ml.classify</code>) to confirm it is genuinely a game piece before setting <code>piece_confirmed</code>.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Capture + Crop</td><td><code>styx.camera_source</code> + <code>eidos:geometry.crop</code></td><td><code>280 µs</code></td><td>Bottom 65% floor ROI</td></tr>
      <tr><td>2. HSV Proposal</td><td><code>color.convert</code> + <code>color.mask</code> + <code>mask.morphology</code></td><td><code>980 µs</code></td><td>Generates clean candidate silhouettes</td></tr>
      <tr><td>3. Best Candidate</td><td><code>contour.find</code> + <code>contour.filter</code> + <code>contour.largest</code></td><td><code>320 µs</code></td><td>Computes exact centroid, <code>tx_deg</code>, and bounding box</td></tr>
      <tr><td>4. Patch Extraction</td><td><code>eidos:sampling.patch</code> (<code>128×128</code>)</td><td><code>110 µs</code></td><td>Extracts square crop padded 20% around candidate centroid</td></tr>
      <tr><td>5. AI Confirmation</td><td><code>eidos:ml.classify</code> (INT8 MobileNet <code>128²</code>)</td><td><code>950 µs</code> (NPU) / <code>2,100 µs</code> (CPU NEON)</td><td>Zero heap allocs; skipped automatically when HSV finds 0 candidates</td></tr>
      <tr><td>6. JSON + HUD</td><td><code>export.detections_2d_json</code> + <code>draw.contours</code></td><td><code>210 µs</code></td><td>Publishes top-K class + confidence alongside HSV angles</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end</strong></td><td><strong><code>~2,850 µs</code> (NPU) / <code>~4,000 µs</code> (CPU)</strong></td><td><strong>Full 100 FPS capable even without an external NPU</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>mask.s</code> (HSV Sat)</td><td><code>[110, 255]</code></td><td><code>[90, 255] – [135, 255]</code></td><td>Can be set slightly looser than standalone HSV because the ML classifier rejects false positives downstream.</td></tr>
      <tr><td><code>patch.pad_scale</code></td><td><code>1.25</code></td><td><code>1.15 – 1.45</code></td><td>Includes a narrow carpet border around the game piece so the classifier sees object context and shape.</td></tr>
      <tr><td><code>cls.min_confidence</code></td><td><code>0.72</code></td><td><code>0.60 – 0.85</code></td><td>Probability threshold for <code>piece_confirmed</code>. Raise to <code>0.80+</code> if alliance bumpers match game-piece color closely.</td></tr>
      <tr><td><code>cls.accelerator</code></td><td><code>auto</code></td><td><code>auto</code> | <code>npu</code> | <code>cpu</code></td><td>Uses Edge TPU if present, else multi-threaded NEON CPU with zero code changes.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td>Valid game pieces get rejected when close to the intake (&lt;0.5 m)</td><td>Classifier confidence drops below <code>0.50</code> on very large close blobs</td><td>Include close-up partial-view game-piece crops in your training dataset and cap <code>patch.pad_scale</code> at <code>1.20</code>.</td></tr>
      <tr><td>Classifier outputs <code>unknown</code> on every frame after model upload</td><td>Wrong RGB vs. BGR channel order or unnormalized input tensor</td><td>Insert <code>eidos:color.swap_red_blue</code> before <code>sampling.patch</code> if your TFLite model was trained on OpenCV BGR images.</td></tr>
      <tr><td>Latency spikes when 5+ reflections pass HSV</td><td>Only top-1 blob is sent to <code>ml.classify</code>, hiding the real game piece behind a larger reflection</td><td>Replace <code>contour.largest</code> with <code>contour.rank</code> sorted by lowest-Y + circularity so real floor pieces rank ahead of wall glare.</td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Recipe 6 — Dual-Mode HSV Proposal + INT8 AI Classifier Blueprint`,tabs:[{lang:`json`,label:`Graph Blueprint`,code:`{
  "name": "dual-hsv-ai-gamepiece",
  "nodes": [
    { "id": "cam",     "op": "styx.camera_source",             "params": { "mode": "1280x800@100", "exposure_us": 1900, "gain_db": 3.0 } },
    { "id": "crop",    "op": "eidos:geometry.crop",            "params": { "y_min_pct": 32, "y_max_pct": 100 } },
    { "id": "hsv",     "op": "eidos:color.convert",            "params": { "to": "hsv" } },
    { "id": "mask",    "op": "eidos:color.mask",               "params": { "h": [6, 28], "s": [110, 255], "v": [70, 255] } },
    { "id": "clean",   "op": "eidos:mask.morphology",          "params": { "op": "open", "kernel": 5 } },
    { "id": "blobs",   "op": "eidos:contour.find" },
    { "id": "filter",  "op": "eidos:contour.filter",           "params": { "min_area": 300, "min_solidity": 0.60 } },
    { "id": "best",    "op": "eidos:contour.rank",             "params": { "sort_by": "lowest_y", "limit": 1 } },
    { "id": "patch",   "op": "eidos:sampling.patch",           "params": { "width": 128, "height": 128, "pad_scale": 1.25 } },
    { "id": "cls",     "op": "eidos:ml.classify",              "params": { "model_path": "/data/models/gamepiece_cls_int8.tflite", "labels_path": "/data/models/labels.txt", "top_k": 3, "accelerator": "auto" } },
    { "id": "exp_ml",  "op": "eidos:export.detections_2d_json" },
    { "id": "overlay", "op": "eidos:draw.contours" }
  ],
  "edges": [
    ["cam.frame",      "crop.frame"],
    ["crop.frame",     "hsv.frame"],
    ["hsv.frame",      "mask.frame"],
    ["mask.mask",      "clean.mask"],
    ["clean.mask",     "blobs.mask"],
    ["blobs.contours", "filter.contours"],
    ["filter.contours","best.contours"],
    ["crop.frame",     "patch.frame"],
    ["best.centroid",  "patch.center"],
    ["patch.patch",    "cls.frame"],
    ["cls.classes",    "exp_ml.classes"],
    ["crop.frame",     "overlay.frame"],
    ["best.contours",  "overlay.contours"]
  ],
  "published_outputs": {
    "piece_tx_deg":    "best.tx_deg",
    "piece_ty_deg":    "best.ty_deg",
    "piece_area":      "best.area_pct",
    "piece_class":     "cls.top1_label",
    "piece_conf":      "cls.top1_confidence",
    "piece_confirmed": "cls.top1_is_target",
    "detections_2d":   "exp_ml.json"
  }
}`}]}},{id:`recipe-7-turret-aim`,heading:`Recipe 7 — Low-Latency Single-Tag Turret Aiming (Sub-2.5 ms)`,html:`
<p>Purpose-built for shooter turrets and hood/flywheel elevation control where photon-to-actuator latency matters more than full-field SLAM. Crops to the vertical elevation band containing scoring AprilTags, runs tight-window tracked detection, solves single-tag IPPE distance &amp; horizontal bearing (<code>turret_tx_deg</code>, <code>turret_dist_m</code>), and exports synchronous Lemnos yaw gyro rate (<code>turret_gyro_z_rps</code>) for shoot-on-the-move lead compensation.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Fast Capture</td><td><code>styx.camera_source</code> (1280×800@100, 1.4 ms exp)</td><td><code>140 µs</code></td><td>Minimal shutter blur while turret slews at 400°/s</td></tr>
      <tr><td>2. Horizon Band Crop</td><td><code>eidos:geometry.crop</code> (<code>y: 12–72%</code>)</td><td><code>130 µs</code></td><td>Cuts 40% of floor/ceiling pixels before grayscale &amp; detection</td></tr>
      <tr><td>3. Luma + Tracked Tag</td><td><code>color.to_luma</code> + <code>detectors.aruco_tracked</code></td><td><code>1,180 µs</code> (tracked) / <code>2,250 µs</code> (full)</td><td>Single-tag tight ROI re-acquisition</td></tr>
      <tr><td>4. IPPE Pose + Residuals</td><td><code>aruco.pose</code> + <code>calibration.reprojection_residuals</code></td><td><code>45 µs</code></td><td>Outputs bearing, metric 3D distance, ambiguity, and RMS px error</td></tr>
      <tr><td>5. Live Gyro + HUD</td><td><code>lemnos.imu</code> + <code>draw.primitives</code> (reticle)</td><td><code>185 µs</code></td><td>Publishes synchronized angular velocity for turret feedforward</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end processing (excl. 1.4 ms exposure)</strong></td><td><strong><code>~1,680 µs</code> (tracked) / <code>~2,750 µs</code> (full)</strong></td><td><strong>Total photon-to-Orion latency &lt;3.5 ms at 100 FPS</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>cam.exposure_us</code></td><td><code>1400 µs</code></td><td><code>1000 – 1800 µs</code></td><td>Short exposure is critical on a rotating turret; even 3 ms smears corners at 350°/s slew rates.</td></tr>
      <tr><td><code>crop.y_min_pct / y_max_pct</code></td><td><code>12% / 72%</code></td><td>Match min/max shooting range</td><td>Verify the target tag stays inside the crop band at both your closest (1.2 m) and farthest (6.5 m) shot distances.</td></tr>
      <tr><td><code>tags.whitelist_ids</code></td><td>Scoring IDs only</td><td>Alliance speaker/hub IDs</td><td>Prevents the turret from snapping onto human-player or barge tags during a slew.</td></tr>
      <tr><td><code>tags.track_pad_px</code></td><td><code>72 px</code></td><td><code>56 – 96 px</code></td><td>Larger padding keeps lock while the turret accelerates sharply across the field.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td>Turret hunts ±1.5° continuously around the target center</td><td>PID over-reacting to 1-frame latency + chassis rotation</td><td>Feed <code>turret_gyro_z_rps</code> into a velocity feedforward term and enable <code>aruco.refine</code> subpixel corner refinement.</td></tr>
      <tr><td>Shots fall short at 5 m but hit cleanly at 2 m</td><td>Systematic range error in <code>turret_dist_m</code></td><td>Check camera pitch angle and <code>tag_size_m</code>; verify lens ChArUco calibration RMS is <code>&lt;0.35 px</code> across the cropped elevation band.</td></tr>
      <tr><td>Target drops out whenever robot drives up to the fender</td><td>Close-range tag rises above <code>crop.y_min_pct</code></td><td>Reduce <code>crop.y_min_pct</code> to <code>0%</code> at the top of the frame while keeping the bottom floor cropped at <code>y_max_pct: 70%</code>.</td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Recipe 7 — Low-Latency Single-Tag Turret Aiming Blueprint`,tabs:[{lang:`json`,label:`Graph Blueprint`,code:`{
  "name": "turret-single-tag-aim",
  "nodes": [
    { "id": "cam",     "op": "styx.camera_source",                  "params": { "mode": "1280x800@100", "exposure_us": 1400, "gain_db": 7.0 } },
    { "id": "band",    "op": "eidos:geometry.crop",                 "params": { "y_min_pct": 12, "y_max_pct": 72 } },
    { "id": "luma",    "op": "eidos:color.to_luma" },
    { "id": "tags",    "op": "eidos:detectors.aruco_tracked",       "params": { "family": "tag36h11", "hamming_max": 1, "decimate": 1.0, "min_perimeter_px": 36, "track_pad_px": 72, "full_scan_interval": 5 } },
    { "id": "pose",    "op": "eidos:aruco.pose",                    "params": { "tag_size_m": 0.1651 } },
    { "id": "resid",   "op": "eidos:calibration.reprojection_residuals" },
    { "id": "imu",     "op": "lemnos.imu" },
    { "id": "reticle", "op": "eidos:draw.primitives" }
  ],
  "edges": [
    ["cam.frame",       "band.frame"],
    ["band.frame",      "luma.frame"],
    ["luma.frame",      "tags.frame"],
    ["tags.detections", "pose.detections"],
    ["pose.poses",      "resid.pose"],
    ["tags.detections", "resid.img_pts"],
    ["band.frame",      "reticle.frame"]
  ],
  "published_outputs": {
    "turret_tx_deg":     "pose.primary_tx_deg",
    "turret_ty_deg":     "pose.primary_ty_deg",
    "turret_dist_m":     "pose.primary_dist_m",
    "turret_tag_id":     "pose.primary_tag_id",
    "turret_ambiguity":  "pose.primary_ambiguity",
    "turret_reproj_px":  "resid.rms_px",
    "turret_gyro_z_rps": "imu.gyro_z",
    "turret_locked":     "tags.has_target"
  }
}`}]}}]},{id:`nodes-ai-ml`,section:`nodes`,title:"AI Object Detection & Classification (`eidos:ml.*`)",lead:`Deploy INT8/FP32 YOLO object detectors and image classifiers on CPU or Edge TPU NPU, manage /data/models from Atlas, and read 2D detections in PDLib.`,keywords:[`ai`,`ml`,`yolo`,`tflite`,`onnx`,`classify`,`edgetpu`,`npu`,`apex_0`,`models`,`api/models`,`detections_2d_json`,`game piece`],sections:[{id:`ml-node-catalog`,heading:"Eidos AI & ML Node Reference (`eidos:ml.*`)",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Parameters &amp; Behavior</th></tr></thead>
    <tbody>
      <tr>
        <td><code>eidos:ml.yolo_detect</code></td>
        <td>In: <code>frame</code><br/>Out: <code>detections</code>, <code>overlay</code></td>
        <td>Runs YOLOv5/v8/v11 TFLite object detection with NMS filtering and optional bounding-box drawing. Params: <code>model_path</code> (<code>/data/models/model.tflite</code>), <code>labels_path</code> (<code>/data/models/labels.txt</code>), <code>confidence</code> (0.05–0.95, default 0.25), <code>iou_threshold</code> (0.05–0.95, default 0.45), <code>accelerator</code> (<code>auto</code> | <code>cpu</code> | <code>npu</code>), <code>npu_device</code> (<code>/dev/apex_0</code>), <code>draw_overlay</code> (bool).</td>
      </tr>
      <tr>
        <td><code>eidos:ml.classify</code></td>
        <td>In: <code>frame</code><br/>Out: <code>classes</code></td>
        <td>Runs TFLite image classification (MobileNet, EfficientNet, custom game-state classifiers) returning ranked top-K labels. Params: <code>model_path</code>, <code>labels_path</code>, <code>top_k</code> (1–20, default 5), <code>accelerator</code> (<code>auto</code> | <code>cpu</code> | <code>npu</code>), <code>npu_device</code>.</td>
      </tr>
      <tr>
        <td><code>eidos:export.detections_2d_json</code></td>
        <td>In: <code>detections</code>, <code>classes</code><br/>Out: <code>json</code></td>
        <td>Serializes 2D bounding boxes (<code>class_id</code>, <code>label</code>, <code>confidence</code>, <code>cx</code>, <code>cy</code>, <code>w</code>, <code>h</code>) and top-K classes to compact JSON published over Orion &amp; PDLib <code>&lt;resource&gt;.outputs</code>.</td>
      </tr>
    </tbody>
  </table>
</div>`},{id:`ml-models-upload`,heading:"Managing On-Board Models (`/api/models` → `/data/models`)",html:`
<p>HeliOS exposes an atomic HTTP model store at <code>/api/models</code> (stored in <code>/data/models</code>, up to <strong>64 MiB</strong> per file, supporting <code>.tflite</code>, <code>.onnx</code>, <code>.txt</code> / <code>.labels</code>, and <code>.json</code>). Upload and manage files under <strong>System ▾ → Files &amp; Models</strong> (or the <strong>Models</strong> dialog in <strong>Cameras &amp; Pipelines</strong>); discovered board models and label files populate <code>&lt;select&gt;</code> dropdowns automatically inside <strong>Simple → Pipeline Controls</strong> — or automate uploads from CI with <code>curl</code>:</p>`,code:{title:`Uploading & Listing Models via HeliOS /api/models`,tabs:[{lang:`bash`,label:`HTTP / curl`,code:`# Upload an INT8 YOLOv8n TFLite model and its class labels to Raze
curl -X PUT --data-binary @yolov8n_gamepiece_int8.tflite \\
  http://raze-front.local:5800/api/models/yolov8n_gamepiece_int8.tflite

curl -X PUT --data-binary @labels.txt \\
  http://raze-front.local:5800/api/models/labels.txt

# List all stored models on the board
curl http://raze-front.local:5800/api/models

# Remove an outdated model
curl -X DELETE http://raze-front.local:5800/api/models/old_model.tflite`},{lang:`text`,label:`labels.txt Format`,code:`fuel
robot
bumper_red
bumper_blue`}]}},{id:`ml-accelerator`,heading:`1-Click "Run on Camera", Unobstructed Video, Live Output & Accelerator Selection`,html:`
<ol class="pd-steps">
  <li><strong>Upload in Atlas:</strong> Open <em>System ▾ → Files &amp; Models</em> (or the <em>Models</em> dialog in <em>Cameras &amp; Pipelines</em>) and upload your quantized <code>.tflite</code> (or <code>.onnx</code>) model alongside an optional <code>labels.txt</code> file.</li>
  <li><strong>Run or Swap via <em>Pipeline Controls</em> Dropdowns:</strong> Click <em>Run on Camera</em> to build and hot-deploy <code>ml-detect-live</code> (YOLOv8 object detection) or <code>ml-classify-live</code> (Top-K classification), or switch between discovered on-board models and label files directly from the <code>&lt;select&gt;</code> dropdowns in <strong>Simple → Pipeline Controls</strong>.</li>
  <li><strong>Inspect Unobstructed Video &amp; Live Output:</strong> Color-coded 2D bounding boxes (<code>label 92%</code>) draw cleanly on the unobstructed video canvas alongside the single top-right FPS/resolution/latency pill (no opaque floating classification overlay), while Top-K probability bars, accelerator badge (<code>NPU / NEON / CPU</code>), and 5-stage inference timing display calmly inside <strong>Simple → Live Output</strong> and <strong>Results → Detections</strong>.</li>
</ol>
<ul>
  <li><strong><code>auto</code> (Recommended):</strong> Probes for an attached Edge TPU accelerator at <code>npu_device</code> (default <code>/dev/apex_0</code>) and delegates INT8 quantized ops to the NPU automatically, falling back cleanly to multi-threaded NEON/SIMD CPU execution when no NPU is attached.</li>
  <li><strong><code>npu</code>:</strong> Requires Edge TPU execution; fails loudly during graph validation if the delegate or device node is unavailable so competition robots never silently degrade.</li>
  <li><strong><code>cpu</code>:</strong> Runs full TFLite inference on CPU cores (best for FP32 models or lightweight INT8 classifiers).</li>
</ul>
<div class="pd-callout ok">
  <div class="pd-callout-title">Verified <code>eidos-ml</code> Runtime Benchmarks (Zero Warm Allocations)</div>
  Measured on Eidos <code>e175f00a</code>: <code>mobilenet_v1_0.25_128_quant.tflite</code> (<code>486 KiB</code>) runs at <strong>70 FPS (1T)</strong>, and full <code>yolov8n.tflite</code> (<code>3.3 MiB</code>, 256 ops) delivers <strong>5/5 verified detections</strong> on standard COCO reference scenes with <strong>0 heap allocations</strong> in the warm inference loop.
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Model / Parameter</th><th>Default / Config</th><th>Field-Tested Range</th><th>Expected Budget (µs) &amp; Impact</th></tr></thead>
    <tbody>
      <tr><td><code>mobilenet_v1_0.25_128</code> (INT8)</td><td><code>128×128</code> crop</td><td>Patch classifier (Recipe 6)</td><td><code>~950 µs</code> (Edge TPU NPU) / <code>~2,100 µs</code> (CPU NEON); confirms HSV candidates at 100 FPS.</td></tr>
      <tr><td><code>yolov8n_int8</code> (<code>320×320</code>)</td><td><code>confidence: 0.35</code></td><td><code>0.25 – 0.65</code></td><td><code>~4,200 µs</code> (NPU) / <code>~12,500 µs</code> (CPU NEON); detects multi-class game pieces &amp; robots across full FOV.</td></tr>
      <tr><td><code>yolov8n_int8</code> (<code>640×640</code>)</td><td><code>confidence: 0.35</code></td><td><code>0.25 – 0.65</code></td><td><code>~11,500 µs</code> (NPU); doubles far-field small-object recall at ~2.7× compute cost vs. <code>320×320</code>.</td></tr>
      <tr><td><code>iou_threshold</code> (NMS)</td><td><code>0.45</code></td><td><code>0.35 – 0.60</code></td><td>Lower merges overlapping boxes on a single piece; higher preserves tightly packed game pieces in a stack.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>If This Happens…</th><th>Likely Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td><strong>Boxes appear shifted or tiny</strong></td><td>Model input tensor size doesn't match resize node</td><td>Set <code>input_width</code> / <code>input_height</code> on the ML node to match your exported model (e.g., <code>320×320</code> or <code>640×640</code>).</td></tr>
      <tr><td><strong><code>accelerator=npu</code> fails graph validation</strong></td><td>Edge TPU not plugged in or <code>/dev/apex_0</code> absent</td><td>Verify USB-A host connection in Atlas <em>System ▾ → Hardware</em> or switch <code>accelerator</code> to <code>auto</code> for NEON CPU fallback.</td></tr>
      <tr><td><strong>Labels show <code>cls_0</code> instead of class names</strong></td><td><code>labels_path</code> not set or missing <code>labels.txt</code></td><td>Upload <code>labels.txt</code> (one class name per line) via <em>System ▾ → Files &amp; Models</em> and pick it from the labels dropdown in <em>Simple → Pipeline Controls</em>.</td></tr>
    </tbody>
  </table>
</div>`,media:[{file:`demo-ai-deploy-model.gif`,alt:`Open /data/models AI Model Manager and deploy YOLOv8n INT8 for live yellow FUEL and robot detection`,caption:`Walkthrough — Open /data/models Manager and deploy YOLOv8n INT8 with 1-click Run on Camera for live FUEL & robot detection.`,badge:`Walkthrough · AI Models`}]},{id:`ml-pdlib-consumption`,heading:`Reading Live 2D Object Detections in PDLib`,html:`<p>Publish the <code>json</code> output of <code>eidos:export.detections_2d_json</code> on your pipeline resource and consume it cleanly in Java, C++20, Python, or Rust via <code>PortSignal</code>:</p>`,code:{title:`Consuming YOLO 2D Detections via PDLib PortSignal`,tabs:[{lang:`java`,label:`Java`,code:`var detJson = intakeRaze.pipeline("yolo-gamepiece").port("detections_2d");

if (detJson.refresh().isFresh(0.15)) {
  var root = detJson.asJson(); // {"detections":[{"label":"fuel","confidence":0.97,"cx":0.54,"cy":0.68,"w":0.14,"h":0.14}]}
  var best = root.path("detections").path(0);
  if (!best.isMissingNode() && best.path("confidence").asDouble() > 0.5) {
    double offsetX = best.path("cx").asDouble() - 0.5; // -0.5 (left) .. +0.5 (right)
    drive.aimAtGamePiece(offsetX);
  }
}`},{lang:`cpp`,label:`C++20`,code:`auto det_port = intake_raze.pipeline("yolo-gamepiece").port("detections_2d");
if (det_port.refresh().is_fresh(150_ms)) {
  if (auto raw = det_port.as_string()) {
    // Parse JSON detections array -> drive intake toward highest-confidence target
    handle_yolo_detections(*raw);
  }
}`},{lang:`python`,label:`Python`,code:`import json
det_port = intake_raze.pipeline("yolo-gamepiece").port("detections_2d")

if det_port.refresh().is_fresh(0.15):
    payload = json.loads(det_port.as_string("{}"))
    dets = payload.get("detections", [])
    if dets and dets[0]["confidence"] > 0.5:
        offset_x = dets[0]["cx"] - 0.5
        drive.aim_at_game_piece(offset_x)`},{lang:`rust`,label:`Rust`,code:`let mut det_port = intake_raze.pipeline("yolo-gamepiece").port("detections_2d");
det_port.refresh();
if let Some(json_str) = det_port.as_str() {
    println!("Live 2D detections: {json_str}");
}`}]}}]}],a=[{id:`pdlib-install`,section:`pdlib`,title:`Installing PDLib (2027 SystemCore)`,lead:`Drop-in WPILib VendorDep JSON for Java and C++20, PyPI/RobotPy wheels for Python, and Cargo crates for Rust & C11.`,keywords:[`pdlib`,`install`,`vendordep`,`2027`,`gradle`,`cmake`,`python`,`rust`,`systemcore`],sections:[{id:`vendordep-matrix`,heading:`Official Artifacts & Target Architectures`,html:`
<p><strong>WPILib VS Code (online install):</strong> Open the Command Palette (<code>Ctrl+Shift+P</code> / <code>Cmd+Shift+P</code>) &rarr; <strong>WPILib: Manage Vendor Libraries</strong> &rarr; <strong>Install new libraries (online)</strong> and paste:</p>
<pre><code>https://raw.githubusercontent.com/Prometheus-Dynamics/PDLib/refs/heads/main/vendordeps/PDLib-2027.json</code></pre>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Season / Target</th><th>VendorDep / Package</th><th>Native Binaries Included</th></tr></thead>
    <tbody>
      <tr><td><strong>2027 FRC (WPILib SystemCore)</strong></td><td><code>vendordeps/PDLib-2027.json</code> (<code>2027.0.0</code>)</td><td><code>linuxsystemcore</code>, <code>linuxarm64</code>, <code>linuxx86-64</code>, <code>osxuniversal</code>, <code>windowsx86-64</code></td></tr>
      <tr><td><strong>Python (RobotPy)</strong></td><td><code>pip install pdlib pdlib-wpilib</code></td><td>Prebuilt manylinux / arm64 / macOS / Windows wheels</td></tr>
      <tr><td><strong>Rust / C11</strong></td><td><code>pdlib</code> crate / <code>libpdlib.so</code> + <code>pdlib.h</code></td><td>Pure Rust core + flat C11 ABI header</td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Installation Snippets (Gradle / VendorDep, CMake, Python, Rust)`,tabs:[{lang:`json`,label:`PDLib-2027.json`,code:`{
  "fileName": "PDLib-2027.json",
  "name": "PDLib",
  "version": "2027.0.0",
  "frcYear": "2027",
  "wpilibYear": "2027_alpha7",
  "uuid": "8b7e4c10-2d4f-4a8e-9b1c-70d11b002027",
  "mavenUrls": ["https://maven.prometheus-dynamics.ca/Prometheus-Dynamics/PDLib"],
  "jsonUrl": "https://raw.githubusercontent.com/Prometheus-Dynamics/PDLib/refs/heads/main/vendordeps/PDLib-2027.json",
  "javaDependencies": [
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-core-java",   "version": "2027.0.0" },
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-wpilib-java", "version": "2027.0.0" }
  ],
  "jniDependencies": [
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-native", "version": "2027.0.0",
      "isJar": false, "skipInvalidPlatforms": true,
      "validPlatforms": ["linuxsystemcore", "linuxarm64", "linuxx86-64", "osxuniversal", "windowsx86-64"] }
  ],
  "cppDependencies": [
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-cpp", "version": "2027.0.0",
      "libName": "pdlib", "headerClassifier": "headers", "sharedLibrary": true,
      "skipInvalidPlatforms": true,
      "binaryPlatforms": ["linuxsystemcore", "linuxarm64", "linuxx86-64", "osxuniversal", "windowsx86-64"] }
  ]
}`},{lang:`bash`,label:`Python / RobotPy`,code:`# Install PDLib core + WPILib geometry helpers into your RobotPy environment
pip install pdlib pdlib-wpilib

# Verify native core loads cleanly on desktop simulation
python3 -c "import pdlib; print(pdlib.__version__)"`},{lang:`toml`,label:`Rust (Cargo.toml)`,code:`[dependencies]
pdlib = "2027.0.0"`},{lang:`cmake`,label:`C++20 (CMake)`,code:`find_package(pdlib REQUIRED)
target_link_libraries(robot PRIVATE pdlib::pdlib pdlib::wpilib_geom)
target_compile_features(robot PRIVATE cxx_std_20)`}]}}]},{id:`pdlib-concepts`,section:`pdlib`,title:`Core Concepts: Targets, Signals & Freshness`,lead:`Zero connect() ceremony, non-blocking background Orion reception, chainable .refresh(), and pure SI + WPILib FLU geometry.`,keywords:[`signals`,`refresh`,`freshness`,`status`,`stale`,`orThrow`,`raze`,`pipeline`,`orion`,`lock-free`],sections:[{id:`design-pillars`,heading:`How PDLib Works Under the Hood`,html:`
<ul>
  <li><strong>Zero <code>connect()</code> Ceremony &amp; SHM Doorbell Wakeup (C ABI 1.1):</strong> Instantiate <code>new Raze("raze-front")</code> in your subsystem constructor and immediately request signals. PDLib discovers and maintains the Orion link automatically in a background Rust runtime — using POSIX SHM doorbell wakeup (<code>~5–20 µs</code> delivery on local SystemCore SHM) and reconnecting seamlessly across brownouts or reboots.</li>
  <li><strong>Zero-Allocation Hot Paths (<code>213e9c76</code>, C ABI 1.1):</strong> On the hot robot loop, <code>Signal::with_require</code> borrows the latest typed sample in place in <strong><code>167.8 ns</code> with <code>0 B</code> heap allocations</strong>, <code>ingest_detections_4tags</code> runs <strong><code>2.64×</code> faster (<code>0 B</code> allocs)</strong>, and <code>ffi_refresh_all_4</code> executes in <strong><code>52 ns</code> (<code>3.90×</code> faster)</strong> — alongside chainable <code>.refresh()</code> snapshots for <code>PoseSignal</code>, <code>PortSignal</code>, <code>ImuSignal</code>, and <code>ScalarSignal</code>.</li>
  <li><strong>Live <code>SimCamera</code> Simulation Support:</strong> Drive a running Gaia <code>.simbundle</code> (<code>helios-sim</code>) virtual Raze board directly from Rust or Python tests via <code>SimCamera</code> to shift robot/camera poses in closed-loop WPILib simulations and observe live AprilTag pose updates through standard <code>Raze</code> signals.</li>
  <li><strong>Built-In Vision &amp; Actuator APIs:</strong> Every language binding (Rust, C11 ABI 1.1, C++20, Java, Python) exposes typed pipeline ports for <code>features</code>, <code>ml</code>, <code>depth</code>, and <code>vo</code> alongside <code>Pipeline::trigger</code> and named LED Studio playback via <code>LedRing::play_animation</code>, <code>release</code>, and <code>animations</code>.</li>
  <li><strong>Freshness &amp; Status Codes:</strong> Every signal exposes <code>getStatus()</code> (<code>OK</code>, <code>STALE</code>, <code>WAITING</code>, <code>DISCONNECTED</code>), monotonic sequence numbers, and capture timestamps so you never accidentally feed stale vision data into your pose estimator.</li>
  <li><strong>Safe Defaults vs. Fail-Loud <code>*OrThrow()</code>:</strong> Use <code>isFresh()</code> / <code>Optional</code> in match code for graceful degradation, or <code>getValueOrThrow()</code> in unit tests and self-checks where missing hardware must fail loudly.</li>
  <li><strong>Pure SI + FLU:</strong> Every translation is in <strong>meters</strong>, every angle in <strong>radians</strong>, every time in <strong>seconds</strong>, and every frame follows WPILib right-handed FLU.</li>
</ul>`,visual:{id:`pdlibLifecycle`,caption:`Figure 14 — PDLib zero-blocking lifecycle from Raze / Orion topics through atomic Signal snapshots to WPILib PoseEstimator.`}}]},{id:`pdlib-java`,section:`pdlib`,title:"Java API Reference (`ca.pd.lib.*`)",lead:"Complete class and method reference for `ca.pd.lib.*` and `ca.pd.lib.wpilib.PDGeometry` on SystemCore.",keywords:[`java`,`ca.pd.lib`,`PDLib`,`Raze`,`Pipeline`,`Imu`,`LedRing`,`Sensor`,`PoseSignal`,`PortSignal`,`ImuSignal`,`ScalarSignal`,`PDGeometry`],sections:[{id:`java-classes`,heading:"Core Classes & Signals (`ca.pd.lib`)",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Class</th><th>Key Methods</th></tr></thead>
    <tbody>
      <tr><td><code>PDLib</code></td><td><code>refreshAll(Signal...)</code>, <code>useSimulated()</code>, <code>version()</code></td></tr>
      <tr><td><code>Raze</code></td><td><code>new Raze(String nameOrAddr)</code>, <code>pipeline(String resource)</code>, <code>imu()</code>, <code>leds()</code>, <code>sensor(String name)</code>, <code>isConnected()</code>, <code>close()</code></td></tr>
      <tr><td><code>Pipeline</code></td><td><code>pose()</code> → <code>PoseSignal</code>, <code>port(String name)</code> → <code>PortSignal</code>, <code>features()</code> / <code>ml()</code> / <code>depth()</code> / <code>vo()</code> typed ports, <code>trigger(String name)</code>, <code>setPreset(String id)</code></td></tr>
      <tr><td><code>PoseSignal</code></td><td><code>refresh()</code>, <code>getStatus()</code>, <code>isFresh(double maxAgeSec)</code>, <code>getValue()</code> → <code>Optional&lt;PoseEstimate&gt;</code>, <code>getValueOrThrow()</code>, <code>getTimestampSec()</code></td></tr>
      <tr><td><code>PortSignal</code></td><td><code>refresh()</code>, <code>asDouble(double fallback)</code>, <code>asBool(boolean fallback)</code>, <code>asString(String fallback)</code>, <code>asJson()</code>, <code>getStatus()</code></td></tr>
      <tr><td><code>Imu</code> / <code>ImuSignal</code></td><td><code>imu.signal()</code> → <code>ImuSignal</code>; <code>ImuSample</code> fields: <code>accelX/Y/Z</code>, <code>gyroX/Y/Z</code>, <code>quatW/X/Y/Z</code>, <code>roll/pitch/yawRad</code></td></tr>
      <tr><td><code>LedRing</code></td><td><code>playAnimation(String name, ...)</code>, <code>release()</code>, <code>animations()</code>, <code>setSolid(int r, int g, int b)</code>, <code>setPattern(String name, int r, int g, int b, double speed)</code>, <code>off()</code></td></tr>
      <tr><td><code>Sensor</code> / <code>ScalarSignal</code></td><td><code>raze.sensor("lemnos.power").channel("volts")</code> → <code>ScalarSignal</code> (<code>refresh()</code>, <code>asDouble()</code>)</td></tr>
      <tr><td><code>PDGeometry</code></td><td><code>toPose2d(Pose3d)</code>, <code>toPose3d(Pose3d)</code>, <code>toRotation3d(Pose3d)</code>, <code>toTransform3d(Pose3d)</code>, <code>toFpgaTimestamp(PoseEstimate)</code></td></tr>
    </tbody>
  </table>
</div>`}]},{id:`pdlib-cpp`,section:`pdlib`,title:"C++20 API Reference (`<pdlib/pdlib.hpp>`)",lead:`RAII C++20 handles, std::optional accessors, SignalException fail-loud helpers, and zero-copy WPILib geometry conversions.`,keywords:[`cpp`,`c++`,`c++20`,`pdlib.hpp`,`wpilib_geom.hpp`,`Raze`,`Pipeline`,`PoseSignal`,`PortSignal`,`Imu`,`LedRing`,`SignalException`],sections:[{id:`cpp-classes`,heading:"Headers & Namespace (`pdlib::` & `pdlib::wpilib::`)",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Type / Function</th><th>Signature &amp; Notes</th></tr></thead>
    <tbody>
      <tr><td><code>pdlib::Raze</code></td><td>RAII movable handle: <code>Raze("raze-front")</code>, <code>.pipeline("apriltag")</code> (<code>.features()</code>, <code>.ml()</code>, <code>.depth()</code>, <code>.vo()</code>, <code>.trigger(...)</code>), <code>.imu()</code>, <code>.leds()</code>, <code>.sensor("lemnos.power")</code>.</td></tr>
      <tr><td><code>pdlib::PoseSignal</code></td><td><code>.refresh()</code>, <code>.value() → std::optional&lt;PoseEstimate&gt;</code>, <code>.value_or_throw()</code>, <code>.is_fresh(units::second_t)</code>.</td></tr>
      <tr><td><code>pdlib::PortSignal</code></td><td><code>.refresh()</code>, <code>.as_double()</code>, <code>.as_bool()</code>, <code>.as_string()</code> returning <code>std::optional&lt;T&gt;</code>.</td></tr>
      <tr><td><code>pdlib::Imu</code> / <code>ImuSignal</code></td><td><code>.signal().refresh().value() → std::optional&lt;ImuSample&gt;</code> with FLU accel, gyro, and quaternion.</td></tr>
      <tr><td><code>pdlib::LedRing</code></td><td><code>.play_animation(name, ...)</code>, <code>.release()</code>, <code>.animations()</code>, <code>.set_solid(r, g, b)</code>, <code>.set_pattern(pattern, r, g, b, speed)</code>, <code>.off()</code>.</td></tr>
      <tr><td><code>pdlib::refresh_all(...)</code></td><td>Variadic batched refresh pulling consistent snapshots across multiple signals in one call.</td></tr>
      <tr><td><code>pdlib::wpilib::*</code></td><td><code>to_pose2d(p)</code>, <code>to_pose3d(p)</code>, <code>to_rotation3d(p)</code>, <code>to_transform3d(p)</code>, <code>to_timestamp(est)</code> in <code>&lt;pdlib/wpilib_geom.hpp&gt;</code>.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`pdlib-python`,section:`pdlib`,title:"Python API Reference (`pdlib` & `pdlib_wpilib`)",lead:`Pythonic RobotPy bindings backed by the compiled Rust core with full type stubs and WPILib geometry conversions.`,keywords:[`python`,`robotpy`,`pdlib`,`pdlib_wpilib`,`Raze`,`Pipeline`,`PoseSignal`,`PortSignal`,`Imu`,`LedRing`,`SignalError`],sections:[{id:`python-classes`,heading:`Modules & Core API`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symbol</th><th>Usage</th></tr></thead>
    <tbody>
      <tr><td><code>pdlib.Raze(name)</code></td><td>Board handle supporting context manager (<code>with Raze("raze-front") as raze:</code>), <code>.pipeline(id)</code> (<code>.features()</code>, <code>.ml()</code>, <code>.depth()</code>, <code>.vo()</code>, <code>.trigger(...)</code>), <code>.imu()</code>, <code>.leds()</code> (<code>.play_animation(...)</code>, <code>.release()</code>, <code>.animations()</code>), <code>.sensor(name)</code>.</td></tr>
      <tr><td><code>PoseSignal</code> / <code>PortSignal</code></td><td><code>sig.refresh()</code>, <code>sig.value</code> (returns <code>PoseEstimate | None</code>), <code>sig.value_or_raise()</code> (raises <code>pdlib.SignalError</code>), <code>sig.as_double(default)</code>, <code>sig.as_bool(default)</code>.</td></tr>
      <tr><td><code>pdlib.refresh_all([...])</code></td><td>Atomically refreshes a list of heterogeneous signals in a single native FFI round-trip.</td></tr>
      <tr><td><code>pdlib_wpilib</code></td><td><code>to_pose2d(pose)</code>, <code>to_pose3d(pose)</code>, <code>to_rotation3d(pose)</code> returning native <code>wpimath.geometry</code> objects.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`pdlib-rust-c`,section:`pdlib`,title:"Rust Crate (`pdlib`) & C11 ABI (`pdlib.h`)",lead:`Native zero-overhead Rust API and flat C11 FFI for custom robot frameworks, embedded tools, or non-WPILib projects.`,keywords:[`rust`,`c11`,`pdlib.h`,`ffi`,`VisionCamera`,`Signal`,`refresh_all`,`LedPattern`,`use_simulated`,`PdRaze`],sections:[{id:`rust-and-c-api`,heading:`Native Rust & Flat C11 ABI 1.1 Usage (Zero-Alloc with_require & Named LEDs)`,html:`<p>Both the Java, C++20, and Python libraries wrap the same audited Rust core and flat <strong>C11 ABI 1.1</strong> (<code>pdlib.h</code>) with SHM doorbell wakeup (<code>~5–20 µs</code>), zero-allocation <code>Signal::with_require</code> borrows (<code>167.8 ns</code>, <code>0 B</code> allocs), <code>Pipeline::trigger</code>, typed <code>features</code> / <code>ml</code> / <code>depth</code> / <code>vo</code> ports, and named LED Studio animations (<code>LedRing::play_animation</code>, <code>release</code>, <code>animations</code>). Use Rust directly for custom SystemCore binaries or <code>pdlib.h</code> from any language supporting C FFI:</p>`,code:{title:`Rust & C11 Quick Reference`,tabs:[{lang:`rust`,label:`Rust (pdlib crate)`,code:`use pdlib::{Color, LedPattern, Raze, Signal};

fn main() -> Result<(), pdlib::Error> {
    let raze = Raze::new("raze-front");
    let mut pose = raze.pipeline("apriltag").pose();
    let mut imu  = raze.imu().signal();

    Signal::refresh_all(&mut [&mut pose, &mut imu]);

    if let Some(est) = pose.value() {
        println!(
            "x={:.3}m y={:.3}m yaw={:.1}deg tags={}",
            est.pose.x, est.pose.y, est.pose.yaw.to_degrees(), est.tag_count
        );
        raze.leds().set_pattern(LedPattern::Solid, Color::rgb(0, 255, 80), 1.0)?;
    }
    Ok(())
}`},{lang:`c`,label:`C11 (pdlib.h)`,code:`#include <pdlib/pdlib.h>
#include <stdio.h>

int main(void) {
    PdRaze *raze = pdlib_raze_new("raze-front");
    PdPipeline *pipe = pdlib_raze_pipeline(raze, "apriltag");
    PdPoseSignal *sig = pdlib_pipeline_pose(pipe);

    pdlib_pose_signal_refresh(sig);
    PdPoseEstimate est;
    if (pdlib_pose_signal_read(sig, &est) == PDLIB_OK) {
        printf("x=%.3f y=%.3f tags=%u\\n", est.pose.x, est.pose.y, est.tag_count);
    }

    pdlib_pose_signal_free(sig);
    pdlib_pipeline_free(pipe);
    pdlib_raze_free(raze);
    return 0;
}`}]}}]},{id:`pdlib-cookbook-pose`,section:`pdlib`,title:`Cookbook: Swerve & Differential Pose Estimator`,lead:`Complete, drop-in VisionSubsystem implementations for WPILib 2026 (Java, C++20, RobotPy Python) with dynamic std-devs, latency compensation, pose sanity gating, custom Daedalus outputs, LED ring feedback, and Elastic Dashboard telemetry.`,keywords:[`cookbook`,`swerve`,`pose estimator`,`addVisionMeasurement`,`std devs`,`VecBuilder`,`ntcore`,`elastic`,`led ring`,`gating`,`latency`,`java`,`cpp`,`python`,`robotpy`],sections:[{id:`pose-estimator-code`,heading:`Production Swerve Vision Integration (Java, C++20 & RobotPy 2026)`,html:`
<p>Copy any of the complete, production-ready subsystems below directly into your 2026 FRC robot project. Every implementation provides:</p>
<ul>
  <li><strong>Latency-Compensated Timestamps:</strong> Converts Raze hardware capture timestamps via <code>toFpgaTimestamp</code> / <code>to_timestamp</code> and clamps against clock skew so WPILib replays wheel odometry from the exact shutter instant.</li>
  <li><strong>Multi-Layer Pose Sanity Gating:</strong> Rejects out-of-field poses, non-planar Z / roll / pitch spikes, violent spin frames (&gt;4.0 rad/s), implausible single-frame velocity jumps, and ambiguous or distant single-tag solves.</li>
  <li><strong>Dynamic Distance &amp; Tag-Count Std-Devs:</strong> Scales XY and heading covariance dynamically with average tag distance and tag count (handing heading authority to the robot gyro on single-tag frames).</li>
  <li><strong>Custom Daedalus Outputs + LED Health + Elastic Telemetry:</strong> Reads custom pipeline outputs (e.g., <code>piece_tx_deg</code>, <code>piece_locked</code>, <code>obstacle_min_dist_m</code>) via Orion <code>PortSignal</code> with NT4 fallback, drives Raze's 16-LED ring with transition debouncing, and publishes WPILib Struct <code>Pose2d</code> + <code>Field2d</code> diagnostics to Elastic Dashboard.</li>
</ul>`,code:{title:`Complete WPILib 2026 VisionSubsystem (Java, C++20 .hpp/.cpp, RobotPy Python)`,tabs:[{lang:`java`,label:`Java (VisionSubsystem.java)`,code:`package frc.robot.subsystems;

import ca.pd.lib.LedRing;
import ca.pd.lib.PDLib;
import ca.pd.lib.Pipeline;
import ca.pd.lib.PortSignal;
import ca.pd.lib.PoseEstimate;
import ca.pd.lib.PoseSignal;
import ca.pd.lib.Raze;
import ca.pd.lib.ScalarSignal;
import ca.pd.lib.wpilib.PDGeometry;
import edu.wpi.first.math.Matrix;
import edu.wpi.first.math.VecBuilder;
import edu.wpi.first.math.estimator.SwerveDrivePoseEstimator;
import edu.wpi.first.math.geometry.Pose2d;
import edu.wpi.first.math.geometry.Pose3d;
import edu.wpi.first.math.numbers.N1;
import edu.wpi.first.math.numbers.N3;
import edu.wpi.first.networktables.BooleanPublisher;
import edu.wpi.first.networktables.BooleanSubscriber;
import edu.wpi.first.networktables.DoublePublisher;
import edu.wpi.first.networktables.DoubleSubscriber;
import edu.wpi.first.networktables.IntegerPublisher;
import edu.wpi.first.networktables.NetworkTable;
import edu.wpi.first.networktables.NetworkTableInstance;
import edu.wpi.first.networktables.StringPublisher;
import edu.wpi.first.networktables.StructPublisher;
import edu.wpi.first.wpilibj.DriverStation;
import edu.wpi.first.wpilibj.DriverStation.Alliance;
import edu.wpi.first.wpilibj.Timer;
import edu.wpi.first.wpilibj.smartdashboard.Field2d;
import edu.wpi.first.wpilibj.smartdashboard.SmartDashboard;
import edu.wpi.first.wpilibj2.command.SubsystemBase;
import java.util.Optional;
import java.util.function.DoubleSupplier;

/**
 * Production FRC 2026 VisionSubsystem integrating Prometheus Raze + PDLib with
 * WPILib SwerveDrivePoseEstimator, custom Daedalus outputs, LED ring feedback,
 * and Elastic Dashboard structured telemetry.
 */
public class VisionSubsystem extends SubsystemBase implements AutoCloseable {
  // 2026 FRC field envelope with small bumper margin (meters)
  private static final double FIELD_LENGTH_M = 16.541;
  private static final double FIELD_WIDTH_M = 8.069;
  private static final double FIELD_MARGIN_M = 0.25;

  // Pose sanity gating thresholds
  private static final double MAX_FRAME_AGE_SEC = 0.15;
  private static final double MAX_CLOCK_SKEW_SEC = 0.50;
  private static final double MAX_Z_ERROR_M = 0.25;
  private static final double MAX_TILT_RAD = Math.toRadians(15.0);
  private static final double MAX_SINGLE_TAG_AMBIGUITY = 0.20;
  private static final double MAX_SINGLE_TAG_DIST_M = 3.80;
  private static final double MAX_MULTI_TAG_DIST_M = 6.50;
  private static final double MAX_OMEGA_RAD_PER_SEC = 4.0;
  private static final double MAX_VELOCITY_JUMP_MPS = 9.0; // Max plausible speed + bump margin
  private static final double MIN_JUMP_SLACK_M = 0.65;     // Slack for tiny dt / first lock
  private static final double BROWNOUT_WARN_VOLTS = 5.05;

  private enum LedState {
    OFF,
    DISABLED_RED,
    DISABLED_BLUE,
    FAULT_DISCONNECTED,
    FAULT_BROWNOUT,
    LOCK_MULTI_TAG,
    LOCK_SINGLE_TAG,
    PIECE_LOCKED,
    SEARCHING
  }

  private final SwerveDrivePoseEstimator poseEstimator;
  private final DoubleSupplier gyroRateRadPerSecSupplier;

  // Primary localization + intake Daedalus pipelines on Raze
  private final Raze frontRaze;
  private final PoseSignal aprilTagPose;
  private final PortSignal pieceTxDeg;
  private final PortSignal pieceAreaPct;
  private final PortSignal pieceLocked;
  private final PortSignal obstacleMinDistM;
  private final ScalarSignal supplyVolts;
  private final ScalarSignal boardTempC;
  private final LedRing ledRing;

  // Optional NT4 mirror fallback for custom Daedalus outputs
  private final DoubleSubscriber ntPieceTxFallback;
  private final BooleanSubscriber ntPieceLockedFallback;

  // Structured Elastic Dashboard telemetry publishers
  private final StructPublisher<Pose2d> acceptedPosePub;
  private final StructPublisher<Pose2d> rejectedPosePub;
  private final IntegerPublisher tagCountPub;
  private final DoublePublisher avgDistPub;
  private final DoublePublisher ambiguityPub;
  private final DoublePublisher latencyMsPub;
  private final DoublePublisher xyStdDevPub;
  private final DoublePublisher supplyVoltsPub;
  private final DoublePublisher boardTempPub;
  private final BooleanPublisher boardConnectedPub;
  private final BooleanPublisher hasMultiTagPub;
  private final BooleanPublisher pieceLockedPub;
  private final DoublePublisher pieceTxPub;
  private final DoublePublisher obstacleDistPub;
  private final StringPublisher rejectReasonPub;
  private final Field2d elasticField = new Field2d();

  // Runtime state
  private long lastConsumedSeq = -1L;
  private double lastAcceptedTimestampSec = -1.0;
  private int latestTagCount = 0;
  private boolean latestHasPiece = false;
  private double latestPieceTxDeg = 0.0;
  private double latestPieceAreaPct = 0.0;
  private double latestObstacleMinDistM = Double.POSITIVE_INFINITY;
  private LedState lastLedState = LedState.OFF;

  public VisionSubsystem(
      SwerveDrivePoseEstimator poseEstimator,
      DoubleSupplier gyroRateRadPerSecSupplier,
      String razeHost) {
    this.poseEstimator = poseEstimator;
    this.gyroRateRadPerSecSupplier = gyroRateRadPerSecSupplier;

    this.frontRaze = new Raze(razeHost);
    Pipeline tagPipe = frontRaze.pipeline("apriltag");
    Pipeline intakePipe = frontRaze.pipeline("intake-gamepiece");
    Pipeline stereoPipe = frontRaze.pipeline("stereo-obstacle-proximity");

    this.aprilTagPose = tagPipe.pose();
    this.pieceTxDeg = intakePipe.port("piece_tx_deg");
    this.pieceAreaPct = intakePipe.port("piece_area");
    this.pieceLocked = intakePipe.port("piece_locked");
    this.obstacleMinDistM = stereoPipe.port("obstacle_min_dist_m");
    this.supplyVolts = frontRaze.sensor("lemnos.power").channel("volts");
    this.boardTempC = frontRaze.sensor("lemnos.thermal").channel("temp_c");
    this.ledRing = frontRaze.leds();

    NetworkTableInstance nt = NetworkTableInstance.getDefault();
    NetworkTable customNt = nt.getTable("Daedalus/intake-gamepiece");
    this.ntPieceTxFallback = customNt.getDoubleTopic("piece_tx_deg").subscribe(0.0);
    this.ntPieceLockedFallback = customNt.getBooleanTopic("piece_locked").subscribe(false);

    NetworkTable telemetry = nt.getTable("Vision/FrontRaze");
    this.acceptedPosePub = telemetry.getStructTopic("AcceptedPose", Pose2d.struct).publish();
    this.rejectedPosePub = telemetry.getStructTopic("RejectedPose", Pose2d.struct).publish();
    this.tagCountPub = telemetry.getIntegerTopic("TagCount").publish();
    this.avgDistPub = telemetry.getDoubleTopic("AvgTagDistM").publish();
    this.ambiguityPub = telemetry.getDoubleTopic("Ambiguity").publish();
    this.latencyMsPub = telemetry.getDoubleTopic("LatencyMs").publish();
    this.xyStdDevPub = telemetry.getDoubleTopic("XyStdDevM").publish();
    this.supplyVoltsPub = telemetry.getDoubleTopic("SupplyVolts").publish();
    this.boardTempPub = telemetry.getDoubleTopic("BoardTempC").publish();
    this.boardConnectedPub = telemetry.getBooleanTopic("BoardConnected").publish();
    this.hasMultiTagPub = telemetry.getBooleanTopic("HasMultiTagLock").publish();
    this.pieceLockedPub = telemetry.getBooleanTopic("PieceLocked").publish();
    this.pieceTxPub = telemetry.getDoubleTopic("PieceTxDeg").publish();
    this.obstacleDistPub = telemetry.getDoubleTopic("ObstacleMinDistM").publish();
    this.rejectReasonPub = telemetry.getStringTopic("RejectReason").publish();

    SmartDashboard.putData("Vision/Field", elasticField);
  }

  @Override
  public void periodic() {
    // Single batched native refresh across all Orion signals (lock-free)
    PDLib.refreshAll(
        aprilTagPose,
        pieceTxDeg,
        pieceAreaPct,
        pieceLocked,
        obstacleMinDistM,
        supplyVolts,
        boardTempC);

    boolean connected = frontRaze.isConnected();
    double railVolts = supplyVolts.asDouble(0.0);
    double tempC = boardTempC.asDouble(0.0);
    boardConnectedPub.set(connected);
    supplyVoltsPub.set(railVolts);
    boardTempPub.set(tempC);

    // 1. Ingest custom Daedalus outputs (prefer Orion PortSignal, fall back to NT4)
    updateCustomPipelineOutputs();

    // 2. Process AprilTag 6-DOF pose and fuse into SwerveDrivePoseEstimator
    if (connected && aprilTagPose.isFresh(MAX_FRAME_AGE_SEC)) {
      Optional<PoseEstimate> opt = aprilTagPose.getValue();
      if (opt.isPresent()) {
        processPoseEstimate(opt.get());
      }
    } else {
      latestTagCount = 0;
      hasMultiTagPub.set(false);
      rejectReasonPub.set(connected ? "stale_or_no_frame" : "board_disconnected");
    }

    // 3. Mirror fused robot pose to Elastic Field2d widget
    elasticField.setRobotPose(poseEstimator.getEstimatedPosition());

    // 4. Drive on-board 16-LED ring only when logical state transitions
    updateLedRing(connected, railVolts);
  }

  private void processPoseEstimate(PoseEstimate est) {
    // Deduplicate: 50-250 Hz robot loops must never double-count one camera frame
    if (est.sequence() == lastConsumedSeq) {
      return;
    }
    lastConsumedSeq = est.sequence();

    double nowSec = Timer.getFPGATimestamp();
    double captureSec = PDGeometry.toFpgaTimestamp(est);
    double latencySec = nowSec - captureSec;

    // Guard against clock skew or future timestamps corrupting estimator history
    if (latencySec < -0.02 || latencySec > MAX_CLOCK_SKEW_SEC) {
      rejectEstimate(PDGeometry.toPose2d(est.pose()), "invalid_timestamp");
      return;
    }
    double clampedTimestampSec = Math.min(captureSec, nowSec);

    int tagCount = est.tagCount();
    double avgDistM = est.avgTagDistMeters();
    double ambiguity = est.ambiguity();
    latestTagCount = tagCount;

    tagCountPub.set(tagCount);
    avgDistPub.set(avgDistM);
    ambiguityPub.set(ambiguity);
    latencyMsPub.set(Math.max(0.0, latencySec) * 1000.0);

    Pose3d pose3d = PDGeometry.toPose3d(est.pose());
    Pose2d pose2d = pose3d.toPose2d();

    // Sanity Gate A: Minimum tags & single-tag ambiguity / range
    if (tagCount <= 0) {
      rejectEstimate(pose2d, "zero_tags");
      return;
    }
    if (tagCount == 1 && ambiguity > MAX_SINGLE_TAG_AMBIGUITY) {
      rejectEstimate(pose2d, "high_single_tag_ambiguity");
      return;
    }
    if (tagCount == 1 && avgDistM > MAX_SINGLE_TAG_DIST_M) {
      rejectEstimate(pose2d, "single_tag_out_of_range");
      return;
    }
    if (tagCount >= 2 && avgDistM > MAX_MULTI_TAG_DIST_M) {
      rejectEstimate(pose2d, "multi_tag_out_of_range");
      return;
    }

    // Sanity Gate B: Field bounds & planar Z / roll / pitch plausibility
    boolean inField =
        pose2d.getX() >= -FIELD_MARGIN_M
            && pose2d.getX() <= FIELD_LENGTH_M + FIELD_MARGIN_M
            && pose2d.getY() >= -FIELD_MARGIN_M
            && pose2d.getY() <= FIELD_WIDTH_M + FIELD_MARGIN_M;
    if (!inField) {
      rejectEstimate(pose2d, "out_of_field_bounds");
      return;
    }
    if (Math.abs(pose3d.getZ()) > MAX_Z_ERROR_M
        || Math.abs(pose3d.getRotation().getX()) > MAX_TILT_RAD
        || Math.abs(pose3d.getRotation().getY()) > MAX_TILT_RAD) {
      rejectEstimate(pose2d, "non_planar_pose_spike");
      return;
    }

    // Sanity Gate C: Reject violent spin frames
    if (Math.abs(gyroRateRadPerSecSupplier.getAsDouble()) > MAX_OMEGA_RAD_PER_SEC) {
      rejectEstimate(pose2d, "excessive_angular_velocity");
      return;
    }

    // Sanity Gate D: Max velocity jump vs. current estimator while enabled
    if (DriverStation.isEnabled() && lastAcceptedTimestampSec > 0.0) {
      double dt = Math.max(0.02, clampedTimestampSec - lastAcceptedTimestampSec);
      double jumpMeters =
          pose2d.getTranslation().getDistance(poseEstimator.getEstimatedPosition().getTranslation());
      double maxPlausibleJump = MIN_JUMP_SLACK_M + (MAX_VELOCITY_JUMP_MPS * dt);
      if (tagCount == 1 && jumpMeters > maxPlausibleJump) {
        rejectEstimate(pose2d, "single_tag_velocity_jump");
        return;
      }
    }

    // Dynamic distance & tag-count-scaled standard deviations
    Matrix<N3, N1> stdDevs = computeDynamicStdDevs(tagCount, avgDistM, ambiguity);
    poseEstimator.addVisionMeasurement(pose2d, clampedTimestampSec, stdDevs);

    lastAcceptedTimestampSec = clampedTimestampSec;
    acceptedPosePub.set(pose2d);
    xyStdDevPub.set(stdDevs.get(0, 0));
    hasMultiTagPub.set(tagCount >= 2);
    rejectReasonPub.set("accepted");
  }

  private Matrix<N3, N1> computeDynamicStdDevs(int tagCount, double avgDistM, double ambiguity) {
    double dist = Math.max(0.5, avgDistM);
    if (tagCount >= 2) {
      // Tight multi-tag covariance scaled smoothly by distance^1.6 / tagCount
      double xyStd = Math.max(0.03, (0.07 * Math.pow(dist, 1.6)) / tagCount);
      double thetaStd = Math.max(0.08, (0.12 * dist) / tagCount);
      return VecBuilder.fill(xyStd, xyStd, thetaStd);
    }
    // Single-tag: scale aggressively with distance^2 and ambiguity; trust robot gyro for heading
    double ambiguityScale = 1.0 + (ambiguity * 3.0);
    double xyStd = Math.max(0.25, 0.40 * dist * dist * ambiguityScale);
    return VecBuilder.fill(xyStd, xyStd, 999.0);
  }

  private void rejectEstimate(Pose2d pose2d, String reason) {
    rejectedPosePub.set(pose2d);
    hasMultiTagPub.set(false);
    rejectReasonPub.set(reason);
  }

  private void updateCustomPipelineOutputs() {
    if (pieceLocked.isFresh(MAX_FRAME_AGE_SEC)) {
      latestHasPiece = pieceLocked.asBool(false);
      latestPieceTxDeg = pieceTxDeg.asDouble(0.0);
      latestPieceAreaPct = pieceAreaPct.asDouble(0.0);
    } else {
      // Fallback to NT4 mirror if Orion custom topic is routed through NT4
      latestHasPiece = ntPieceLockedFallback.get();
      latestPieceTxDeg = ntPieceTxFallback.get();
      latestPieceAreaPct = 0.0;
    }

    latestObstacleMinDistM =
        obstacleMinDistM.isFresh(MAX_FRAME_AGE_SEC)
            ? obstacleMinDistM.asDouble(Double.POSITIVE_INFINITY)
            : Double.POSITIVE_INFINITY;

    pieceLockedPub.set(latestHasPiece);
    pieceTxPub.set(latestPieceTxDeg);
    obstacleDistPub.set(Double.isFinite(latestObstacleMinDistM) ? latestObstacleMinDistM : -1.0);
  }

  private void updateLedRing(boolean connected, double railVolts) {
    LedState desired;
    if (!connected) {
      desired = LedState.FAULT_DISCONNECTED;
    } else if (railVolts > 0.1 && railVolts < BROWNOUT_WARN_VOLTS) {
      desired = LedState.FAULT_BROWNOUT;
    } else if (DriverStation.isDisabled()) {
      boolean isRed = DriverStation.getAlliance().orElse(Alliance.Blue) == Alliance.Red;
      desired = isRed ? LedState.DISABLED_RED : LedState.DISABLED_BLUE;
    } else if (latestTagCount >= 2) {
      desired = LedState.LOCK_MULTI_TAG;
    } else if (latestTagCount == 1) {
      desired = LedState.LOCK_SINGLE_TAG;
    } else if (latestHasPiece) {
      desired = LedState.PIECE_LOCKED;
    } else {
      desired = LedState.SEARCHING;
    }

    if (desired == lastLedState) {
      return; // Debounce: only send Orion LED update on state transitions
    }
    lastLedState = desired;

    switch (desired) {
      case DISABLED_RED -> ledRing.setPattern("breathe", 220, 30, 30, 0.7);
      case DISABLED_BLUE -> ledRing.setPattern("breathe", 25, 70, 235, 0.7);
      case FAULT_BROWNOUT -> ledRing.setPattern("flash", 255, 110, 0, 3.0);
      case LOCK_MULTI_TAG -> ledRing.setSolid(0, 255, 80);
      case LOCK_SINGLE_TAG -> ledRing.setSolid(0, 190, 255);
      case PIECE_LOCKED -> ledRing.setPattern("comet", 255, 165, 0, 1.5);
      case SEARCHING -> ledRing.setPattern("larson", 210, 30, 40, 1.0);
      case FAULT_DISCONNECTED, OFF -> ledRing.off();
    }
  }

  public boolean hasMultiTagLock() {
    return latestTagCount >= 2;
  }

  public boolean hasGamePiece() {
    return latestHasPiece;
  }

  public double getGamePieceTxDeg() {
    return latestPieceTxDeg;
  }

  public double getGamePieceAreaPct() {
    return latestPieceAreaPct;
  }

  public double getObstacleMinDistMeters() {
    return latestObstacleMinDistM;
  }

  @Override
  public void close() {
    frontRaze.close();
  }
}`},{lang:`cpp`,label:`C++20 (VisionSubsystem.hpp)`,code:`#pragma once

#include <frc/estimator/SwerveDrivePoseEstimator.h>
#include <frc/geometry/Pose2d.h>
#include <frc/smartdashboard/Field2d.h>
#include <frc2/command/SubsystemBase.h>
#include <networktables/BooleanTopic.h>
#include <networktables/DoubleTopic.h>
#include <networktables/IntegerTopic.h>
#include <networktables/NetworkTableInstance.h>
#include <networktables/StringTopic.h>
#include <networktables/StructTopic.h>
#include <pdlib/pdlib.hpp>
#include <pdlib/wpilib_geom.hpp>
#include <units/angle.h>
#include <units/angular_velocity.h>
#include <units/length.h>
#include <units/time.h>
#include <units/velocity.h>
#include <wpi/array.h>

#include <cstdint>
#include <functional>
#include <limits>
#include <string>

struct VisionConfig {
  units::meter_t field_length{16.541_m};
  units::meter_t field_width{8.069_m};
  units::meter_t field_margin{0.25_m};
  units::second_t max_frame_age{150_ms};
  units::second_t max_clock_skew{500_ms};
  units::meter_t max_z_error{0.25_m};
  units::radian_t max_tilt{15.0_deg};
  double max_single_tag_ambiguity{0.20};
  units::meter_t max_single_tag_dist{3.80_m};
  units::meter_t max_multi_tag_dist{6.50_m};
  units::radians_per_second_t max_omega{4.0_rad_per_s};
  units::meters_per_second_t max_velocity_jump{9.0_mps};
  units::meter_t min_jump_slack{0.65_m};
  double brownout_warn_volts{5.05};
};

struct GamePieceTarget {
  bool locked{false};
  double tx_deg{0.0};
  double area_pct{0.0};
};

class VisionSubsystem : public frc2::SubsystemBase {
 public:
  VisionSubsystem(
      frc::SwerveDrivePoseEstimator<4>& pose_estimator,
      std::function<units::radians_per_second_t()> gyro_rate_supplier,
      std::string raze_host = "raze-front",
      VisionConfig config = {});

  void Periodic() override;

  [[nodiscard]] bool HasMultiTagLock() const noexcept { return m_latestTagCount >= 2; }
  [[nodiscard]] GamePieceTarget GetGamePieceTarget() const noexcept { return m_pieceTarget; }
  [[nodiscard]] units::meter_t GetObstacleMinDist() const noexcept { return m_obstacleMinDist; }

 private:
  enum class LedState {
    kOff,
    kDisabledRed,
    kDisabledBlue,
    kFaultDisconnected,
    kFaultBrownout,
    kLockMultiTag,
    kLockSingleTag,
    kPieceLocked,
    kSearching
  };

  void ProcessPoseEstimate(const pdlib::PoseEstimate& est);
  [[nodiscard]] wpi::array<double, 3> ComputeDynamicStdDevs(
      int tag_count, units::meter_t avg_dist, double ambiguity) const;
  void RejectEstimate(const frc::Pose2d& pose, std::string_view reason);
  void UpdateCustomOutputs();
  void UpdateLedRing(bool connected, double rail_volts);

  frc::SwerveDrivePoseEstimator<4>& m_poseEstimator;
  std::function<units::radians_per_second_t()> m_gyroRateSupplier;
  VisionConfig m_cfg;

  // PDLib handles & signals
  pdlib::Raze m_frontRaze;
  pdlib::PoseSignal m_aprilTagPose;
  pdlib::PortSignal m_pieceTxDeg;
  pdlib::PortSignal m_pieceAreaPct;
  pdlib::PortSignal m_pieceLocked;
  pdlib::PortSignal m_obstacleMinDistSig;
  pdlib::ScalarSignal m_supplyVolts;
  pdlib::ScalarSignal m_boardTempC;
  pdlib::LedRing m_ledRing;

  // NT4 fallback subscribers for custom Daedalus outputs
  nt::DoubleSubscriber m_ntPieceTxFallback;
  nt::BooleanSubscriber m_ntPieceLockedFallback;

  // Elastic Dashboard structured publishers
  nt::StructPublisher<frc::Pose2d> m_acceptedPosePub;
  nt::StructPublisher<frc::Pose2d> m_rejectedPosePub;
  nt::IntegerPublisher m_tagCountPub;
  nt::DoublePublisher m_avgDistPub;
  nt::DoublePublisher m_ambiguityPub;
  nt::DoublePublisher m_latencyMsPub;
  nt::DoublePublisher m_xyStdDevPub;
  nt::DoublePublisher m_supplyVoltsPub;
  nt::DoublePublisher m_boardTempPub;
  nt::BooleanPublisher m_boardConnectedPub;
  nt::BooleanPublisher m_hasMultiTagPub;
  nt::BooleanPublisher m_pieceLockedPub;
  nt::DoublePublisher m_pieceTxPub;
  nt::DoublePublisher m_obstacleDistPub;
  nt::StringPublisher m_rejectReasonPub;
  frc::Field2d m_elasticField;

  // Runtime state
  std::int64_t m_lastConsumedSeq{-1};
  units::second_t m_lastAcceptedTimestamp{-1.0_s};
  int m_latestTagCount{0};
  GamePieceTarget m_pieceTarget{};
  units::meter_t m_obstacleMinDist{std::numeric_limits<double>::infinity()};
  LedState m_lastLedState{LedState::kOff};
};`},{lang:`cpp`,label:`C++20 (VisionSubsystem.cpp)`,code:`#include "subsystems/VisionSubsystem.hpp"

#include <frc/DriverStation.h>
#include <frc/Timer.h>
#include <frc/geometry/Pose3d.h>
#include <frc/smartdashboard/SmartDashboard.h>
#include <units/math.h>

#include <algorithm>
#include <cmath>
#include <utility>

using namespace units::literals;

VisionSubsystem::VisionSubsystem(
    frc::SwerveDrivePoseEstimator<4>& pose_estimator,
    std::function<units::radians_per_second_t()> gyro_rate_supplier,
    std::string raze_host,
    VisionConfig config)
    : m_poseEstimator{pose_estimator},
      m_gyroRateSupplier{std::move(gyro_rate_supplier)},
      m_cfg{config},
      m_frontRaze{std::move(raze_host)},
      m_aprilTagPose{m_frontRaze.pipeline("apriltag").pose()},
      m_pieceTxDeg{m_frontRaze.pipeline("intake-gamepiece").port("piece_tx_deg")},
      m_pieceAreaPct{m_frontRaze.pipeline("intake-gamepiece").port("piece_area")},
      m_pieceLocked{m_frontRaze.pipeline("intake-gamepiece").port("piece_locked")},
      m_obstacleMinDistSig{
          m_frontRaze.pipeline("stereo-obstacle-proximity").port("obstacle_min_dist_m")},
      m_supplyVolts{m_frontRaze.sensor("lemnos.power").channel("volts")},
      m_boardTempC{m_frontRaze.sensor("lemnos.thermal").channel("temp_c")},
      m_ledRing{m_frontRaze.leds()} {
  auto nt = nt::NetworkTableInstance::GetDefault();
  auto custom_nt = nt.GetTable("Daedalus/intake-gamepiece");
  m_ntPieceTxFallback = custom_nt->GetDoubleTopic("piece_tx_deg").Subscribe(0.0);
  m_ntPieceLockedFallback = custom_nt->GetBooleanTopic("piece_locked").Subscribe(false);

  auto telemetry = nt.GetTable("Vision/FrontRaze");
  m_acceptedPosePub = telemetry->GetStructTopic<frc::Pose2d>("AcceptedPose").Publish();
  m_rejectedPosePub = telemetry->GetStructTopic<frc::Pose2d>("RejectedPose").Publish();
  m_tagCountPub = telemetry->GetIntegerTopic("TagCount").Publish();
  m_avgDistPub = telemetry->GetDoubleTopic("AvgTagDistM").Publish();
  m_ambiguityPub = telemetry->GetDoubleTopic("Ambiguity").Publish();
  m_latencyMsPub = telemetry->GetDoubleTopic("LatencyMs").Publish();
  m_xyStdDevPub = telemetry->GetDoubleTopic("XyStdDevM").Publish();
  m_supplyVoltsPub = telemetry->GetDoubleTopic("SupplyVolts").Publish();
  m_boardTempPub = telemetry->GetDoubleTopic("BoardTempC").Publish();
  m_boardConnectedPub = telemetry->GetBooleanTopic("BoardConnected").Publish();
  m_hasMultiTagPub = telemetry->GetBooleanTopic("HasMultiTagLock").Publish();
  m_pieceLockedPub = telemetry->GetBooleanTopic("PieceLocked").Publish();
  m_pieceTxPub = telemetry->GetDoubleTopic("PieceTxDeg").Publish();
  m_obstacleDistPub = telemetry->GetDoubleTopic("ObstacleMinDistM").Publish();
  m_rejectReasonPub = telemetry->GetStringTopic("RejectReason").Publish();

  frc::SmartDashboard::PutData("Vision/Field", &m_elasticField);
}

void VisionSubsystem::Periodic() {
  // Single lock-free batched snapshot across all PDLib signals
  pdlib::refresh_all(
      m_aprilTagPose,
      m_pieceTxDeg,
      m_pieceAreaPct,
      m_pieceLocked,
      m_obstacleMinDistSig,
      m_supplyVolts,
      m_boardTempC);

  const bool connected = m_frontRaze.is_connected();
  const double rail_volts = m_supplyVolts.as_double().value_or(0.0);
  const double temp_c = m_boardTempC.as_double().value_or(0.0);
  m_boardConnectedPub.Set(connected);
  m_supplyVoltsPub.Set(rail_volts);
  m_boardTempPub.Set(temp_c);

  UpdateCustomOutputs();

  if (connected && m_aprilTagPose.is_fresh(m_cfg.max_frame_age)) {
    if (const auto est = m_aprilTagPose.value()) {
      ProcessPoseEstimate(*est);
    }
  } else {
    m_latestTagCount = 0;
    m_hasMultiTagPub.Set(false);
    m_rejectReasonPub.Set(connected ? "stale_or_no_frame" : "board_disconnected");
  }

  m_elasticField.SetRobotPose(m_poseEstimator.GetEstimatedPosition());
  UpdateLedRing(connected, rail_volts);
}

void VisionSubsystem::ProcessPoseEstimate(const pdlib::PoseEstimate& est) {
  if (static_cast<std::int64_t>(est.sequence) == m_lastConsumedSeq) {
    return; // Already fused this shutter frame
  }
  m_lastConsumedSeq = static_cast<std::int64_t>(est.sequence);

  const units::second_t now = frc::Timer::GetFPGATimestamp();
  const units::second_t capture = pdlib::wpilib::to_timestamp(est);
  const units::second_t latency = now - capture;

  if (latency < -20_ms || latency > m_cfg.max_clock_skew) {
    RejectEstimate(pdlib::wpilib::to_pose2d(est.pose), "invalid_timestamp");
    return;
  }
  const units::second_t clamped_ts = units::math::min(capture, now);

  const int tag_count = static_cast<int>(est.tag_count);
  const units::meter_t avg_dist{est.avg_tag_dist_m};
  const double ambiguity = est.ambiguity;
  m_latestTagCount = tag_count;

  m_tagCountPub.Set(tag_count);
  m_avgDistPub.Set(avg_dist.value());
  m_ambiguityPub.Set(ambiguity);
  m_latencyMsPub.Set(std::max(0.0, latency.value()) * 1000.0);

  const frc::Pose3d pose3d = pdlib::wpilib::to_pose3d(est.pose);
  const frc::Pose2d pose2d = pose3d.ToPose2d();

  // Gate A: Tag count, ambiguity & distance range
  if (tag_count <= 0) {
    RejectEstimate(pose2d, "zero_tags");
    return;
  }
  if (tag_count == 1 && ambiguity > m_cfg.max_single_tag_ambiguity) {
    RejectEstimate(pose2d, "high_single_tag_ambiguity");
    return;
  }
  if (tag_count == 1 && avg_dist > m_cfg.max_single_tag_dist) {
    RejectEstimate(pose2d, "single_tag_out_of_range");
    return;
  }
  if (tag_count >= 2 && avg_dist > m_cfg.max_multi_tag_dist) {
    RejectEstimate(pose2d, "multi_tag_out_of_range");
    return;
  }

  // Gate B: Field envelope & planar Z / roll / pitch sanity
  const bool in_field =
      pose2d.X() >= -m_cfg.field_margin &&
      pose2d.X() <= m_cfg.field_length + m_cfg.field_margin &&
      pose2d.Y() >= -m_cfg.field_margin &&
      pose2d.Y() <= m_cfg.field_width + m_cfg.field_margin;
  if (!in_field) {
    RejectEstimate(pose2d, "out_of_field_bounds");
    return;
  }
  if (units::math::abs(pose3d.Z()) > m_cfg.max_z_error ||
      units::math::abs(pose3d.Rotation().X()) > m_cfg.max_tilt ||
      units::math::abs(pose3d.Rotation().Y()) > m_cfg.max_tilt) {
    RejectEstimate(pose2d, "non_planar_pose_spike");
    return;
  }

  // Gate C: Drivetrain spin-rate rejection
  if (units::math::abs(m_gyroRateSupplier()) > m_cfg.max_omega) {
    RejectEstimate(pose2d, "excessive_angular_velocity");
    return;
  }

  // Gate D: Velocity jump check on single-tag frames while enabled
  if (frc::DriverStation::IsEnabled() && m_lastAcceptedTimestamp > 0_s) {
    const units::second_t dt = units::math::max(20_ms, clamped_ts - m_lastAcceptedTimestamp);
    const units::meter_t jump =
        pose2d.Translation().Distance(m_poseEstimator.GetEstimatedPosition().Translation());
    const units::meter_t max_jump = m_cfg.min_jump_slack + (m_cfg.max_velocity_jump * dt);
    if (tag_count == 1 && jump > max_jump) {
      RejectEstimate(pose2d, "single_tag_velocity_jump");
      return;
    }
  }

  const auto std_devs = ComputeDynamicStdDevs(tag_count, avg_dist, ambiguity);
  m_poseEstimator.AddVisionMeasurement(pose2d, clamped_ts, std_devs);

  m_lastAcceptedTimestamp = clamped_ts;
  m_acceptedPosePub.Set(pose2d);
  m_xyStdDevPub.Set(std_devs[0]);
  m_hasMultiTagPub.Set(tag_count >= 2);
  m_rejectReasonPub.Set("accepted");
}

wpi::array<double, 3> VisionSubsystem::ComputeDynamicStdDevs(
    int tag_count, units::meter_t avg_dist, double ambiguity) const {
  const double d = std::max(0.5, avg_dist.value());
  if (tag_count >= 2) {
    const double xy = std::max(0.03, (0.07 * std::pow(d, 1.6)) / tag_count);
    const double th = std::max(0.08, (0.12 * d) / tag_count);
    return {xy, xy, th};
  }
  const double amb_scale = 1.0 + (ambiguity * 3.0);
  const double xy = std::max(0.25, 0.40 * d * d * amb_scale);
  return {xy, xy, 999.0}; // Preserve robot gyro heading on single-tag frames
}

void VisionSubsystem::RejectEstimate(const frc::Pose2d& pose, std::string_view reason) {
  m_rejectedPosePub.Set(pose);
  m_hasMultiTagPub.Set(false);
  m_rejectReasonPub.Set(reason);
}

void VisionSubsystem::UpdateCustomOutputs() {
  if (m_pieceLocked.is_fresh(m_cfg.max_frame_age)) {
    m_pieceTarget.locked = m_pieceLocked.as_bool().value_or(false);
    m_pieceTarget.tx_deg = m_pieceTxDeg.as_double().value_or(0.0);
    m_pieceTarget.area_pct = m_pieceAreaPct.as_double().value_or(0.0);
  } else {
    m_pieceTarget.locked = m_ntPieceLockedFallback.Get();
    m_pieceTarget.tx_deg = m_ntPieceTxFallback.Get();
    m_pieceTarget.area_pct = 0.0;
  }

  if (m_obstacleMinDistSig.is_fresh(m_cfg.max_frame_age)) {
    m_obstacleMinDist = units::meter_t{
        m_obstacleMinDistSig.as_double().value_or(std::numeric_limits<double>::infinity())};
  } else {
    m_obstacleMinDist = units::meter_t{std::numeric_limits<double>::infinity()};
  }

  m_pieceLockedPub.Set(m_pieceTarget.locked);
  m_pieceTxPub.Set(m_pieceTarget.tx_deg);
  m_obstacleDistPub.Set(
      std::isfinite(m_obstacleMinDist.value()) ? m_obstacleMinDist.value() : -1.0);
}

void VisionSubsystem::UpdateLedRing(bool connected, double rail_volts) {
  LedState desired = LedState::kSearching;
  if (!connected) {
    desired = LedState::kFaultDisconnected;
  } else if (rail_volts > 0.1 && rail_volts < m_cfg.brownout_warn_volts) {
    desired = LedState::kFaultBrownout;
  } else if (frc::DriverStation::IsDisabled()) {
    const bool is_red =
        frc::DriverStation::GetAlliance().value_or(frc::DriverStation::Alliance::kBlue) ==
        frc::DriverStation::Alliance::kRed;
    desired = is_red ? LedState::kDisabledRed : LedState::kDisabledBlue;
  } else if (m_latestTagCount >= 2) {
    desired = LedState::kLockMultiTag;
  } else if (m_latestTagCount == 1) {
    desired = LedState::kLockSingleTag;
  } else if (m_pieceTarget.locked) {
    desired = LedState::kPieceLocked;
  }

  if (desired == m_lastLedState) {
    return;
  }
  m_lastLedState = desired;

  switch (desired) {
    case LedState::kDisabledRed:
      m_ledRing.set_pattern("breathe", 220, 30, 30, 0.7);
      break;
    case LedState::kDisabledBlue:
      m_ledRing.set_pattern("breathe", 25, 70, 235, 0.7);
      break;
    case LedState::kFaultBrownout:
      m_ledRing.set_pattern("flash", 255, 110, 0, 3.0);
      break;
    case LedState::kLockMultiTag:
      m_ledRing.set_solid(0, 255, 80);
      break;
    case LedState::kLockSingleTag:
      m_ledRing.set_solid(0, 190, 255);
      break;
    case LedState::kPieceLocked:
      m_ledRing.set_pattern("comet", 255, 165, 0, 1.5);
      break;
    case LedState::kSearching:
      m_ledRing.set_pattern("larson", 210, 30, 40, 1.0);
      break;
    case LedState::kFaultDisconnected:
    case LedState::kOff:
      m_ledRing.off();
      break;
  }
}`},{lang:`python`,label:`Python (vision_subsystem.py)`,code:`from __future__ import annotations

import math
from dataclasses import dataclass
from enum import Enum, auto
from typing import Callable

import commands2
import ntcore
import pdlib
import pdlib_wpilib
import wpilib
from wpimath.estimator import SwerveDrive4PoseEstimator
from wpimath.geometry import Pose2d, Pose3d


@dataclass(frozen=True)
class VisionConfig:
    field_length_m: float = 16.541
    field_width_m: float = 8.069
    field_margin_m: float = 0.25
    max_frame_age_sec: float = 0.15
    max_clock_skew_sec: float = 0.50
    max_z_error_m: float = 0.25
    max_tilt_rad: float = math.radians(15.0)
    max_single_tag_ambiguity: float = 0.20
    max_single_tag_dist_m: float = 3.80
    max_multi_tag_dist_m: float = 6.50
    max_omega_rad_per_sec: float = 4.0
    max_velocity_jump_mps: float = 9.0
    min_jump_slack_m: float = 0.65
    brownout_warn_volts: float = 5.05


@dataclass
class GamePieceTarget:
    locked: bool = False
    tx_deg: float = 0.0
    area_pct: float = 0.0


class _LedState(Enum):
    OFF = auto()
    DISABLED_RED = auto()
    DISABLED_BLUE = auto()
    FAULT_DISCONNECTED = auto()
    FAULT_BROWNOUT = auto()
    LOCK_MULTI_TAG = auto()
    LOCK_SINGLE_TAG = auto()
    PIECE_LOCKED = auto()
    SEARCHING = auto()


class VisionSubsystem(commands2.Subsystem):
    """Production RobotPy 2026 VisionSubsystem for Prometheus Raze + PDLib."""

    def __init__(
        self,
        pose_estimator: SwerveDrive4PoseEstimator,
        gyro_rate_rad_per_sec: Callable[[], float],
        raze_host: str = "raze-front",
        config: VisionConfig | None = None,
    ) -> None:
        super().__init__()
        self._estimator = pose_estimator
        self._gyro_rate_fn = gyro_rate_rad_per_sec
        self._cfg = config or VisionConfig()

        # Primary localization + custom Daedalus pipelines
        self._raze = pdlib.Raze(raze_host)
        self._tag_pose = self._raze.pipeline("apriltag").pose()

        intake_pipe = self._raze.pipeline("intake-gamepiece")
        self._piece_tx = intake_pipe.port("piece_tx_deg")
        self._piece_area = intake_pipe.port("piece_area")
        self._piece_locked = intake_pipe.port("piece_locked")

        stereo_pipe = self._raze.pipeline("stereo-obstacle-proximity")
        self._obstacle_dist = stereo_pipe.port("obstacle_min_dist_m")

        self._supply_volts = self._raze.sensor("lemnos.power").channel("volts")
        self._board_temp_c = self._raze.sensor("lemnos.thermal").channel("temp_c")
        self._leds = self._raze.leds()

        # Optional NT4 fallback for custom Daedalus outputs
        nt = ntcore.NetworkTableInstance.getDefault()
        custom_nt = nt.getTable("Daedalus/intake-gamepiece")
        self._nt_piece_tx_fallback = custom_nt.getDoubleTopic("piece_tx_deg").subscribe(0.0)
        self._nt_piece_locked_fallback = custom_nt.getBooleanTopic("piece_locked").subscribe(False)

        # Structured Elastic Dashboard publishers
        telemetry = nt.getTable("Vision/FrontRaze")
        self._accepted_pose_pub = telemetry.getStructTopic("AcceptedPose", Pose2d).publish()
        self._rejected_pose_pub = telemetry.getStructTopic("RejectedPose", Pose2d).publish()
        self._tag_count_pub = telemetry.getIntegerTopic("TagCount").publish()
        self._avg_dist_pub = telemetry.getDoubleTopic("AvgTagDistM").publish()
        self._ambiguity_pub = telemetry.getDoubleTopic("Ambiguity").publish()
        self._latency_ms_pub = telemetry.getDoubleTopic("LatencyMs").publish()
        self._xy_std_pub = telemetry.getDoubleTopic("XyStdDevM").publish()
        self._volts_pub = telemetry.getDoubleTopic("SupplyVolts").publish()
        self._temp_pub = telemetry.getDoubleTopic("BoardTempC").publish()
        self._connected_pub = telemetry.getBooleanTopic("BoardConnected").publish()
        self._multi_tag_pub = telemetry.getBooleanTopic("HasMultiTagLock").publish()
        self._piece_locked_pub = telemetry.getBooleanTopic("PieceLocked").publish()
        self._piece_tx_pub = telemetry.getDoubleTopic("PieceTxDeg").publish()
        self._obstacle_dist_pub = telemetry.getDoubleTopic("ObstacleMinDistM").publish()
        self._reject_reason_pub = telemetry.getStringTopic("RejectReason").publish()

        self._elastic_field = wpilib.Field2d()
        wpilib.SmartDashboard.putData("Vision/Field", self._elastic_field)

        # Runtime state
        self._last_seq: int = -1
        self._last_accepted_ts: float = -1.0
        self._latest_tag_count: int = 0
        self._piece_target = GamePieceTarget()
        self._obstacle_min_dist_m: float = math.inf
        self._last_led_state: _LedState = _LedState.OFF

    def periodic(self) -> None:
        # Single native FFI batch refresh for all Orion signals
        pdlib.refresh_all([
            self._tag_pose,
            self._piece_tx,
            self._piece_area,
            self._piece_locked,
            self._obstacle_dist,
            self._supply_volts,
            self._board_temp_c,
        ])

        connected = self._raze.is_connected()
        rail_volts = self._supply_volts.as_double(0.0)
        temp_c = self._board_temp_c.as_double(0.0)
        self._connected_pub.set(connected)
        self._volts_pub.set(rail_volts)
        self._temp_pub.set(temp_c)

        self._update_custom_outputs()

        if connected and self._tag_pose.is_fresh(self._cfg.max_frame_age_sec):
            est = self._tag_pose.value
            if est is not None:
                self._process_pose_estimate(est)
        else:
            self._latest_tag_count = 0
            self._multi_tag_pub.set(False)
            self._reject_reason_pub.set("stale_or_no_frame" if connected else "board_disconnected")

        self._elastic_field.setRobotPose(self._estimator.getEstimatedPosition())
        self._update_led_ring(connected, rail_volts)

    def _process_pose_estimate(self, est: pdlib.PoseEstimate) -> None:
        if est.sequence == self._last_seq:
            return
        self._last_seq = est.sequence

        now_sec = wpilib.Timer.getFPGATimestamp()
        capture_sec = est.fpga_timestamp_sec
        latency_sec = now_sec - capture_sec

        if latency_sec < -0.02 or latency_sec > self._cfg.max_clock_skew_sec:
            self._reject(pdlib_wpilib.to_pose2d(est.pose), "invalid_timestamp")
            return
        clamped_ts = min(capture_sec, now_sec)

        tag_count = int(est.tag_count)
        avg_dist_m = float(est.avg_tag_dist_m)
        ambiguity = float(est.ambiguity)
        self._latest_tag_count = tag_count

        self._tag_count_pub.set(tag_count)
        self._avg_dist_pub.set(avg_dist_m)
        self._ambiguity_pub.set(ambiguity)
        self._latency_ms_pub.set(max(0.0, latency_sec) * 1000.0)

        pose3d: Pose3d = pdlib_wpilib.to_pose3d(est.pose)
        pose2d: Pose2d = pose3d.toPose2d()

        # Gate A: Tag count, ambiguity, and range
        if tag_count <= 0:
            self._reject(pose2d, "zero_tags")
            return
        if tag_count == 1 and ambiguity > self._cfg.max_single_tag_ambiguity:
            self._reject(pose2d, "high_single_tag_ambiguity")
            return
        if tag_count == 1 and avg_dist_m > self._cfg.max_single_tag_dist_m:
            self._reject(pose2d, "single_tag_out_of_range")
            return
        if tag_count >= 2 and avg_dist_m > self._cfg.max_multi_tag_dist_m:
            self._reject(pose2d, "multi_tag_out_of_range")
            return

        # Gate B: Field envelope & planar Z / roll / pitch sanity
        m = self._cfg.field_margin_m
        in_field = (
            -m <= pose2d.X() <= self._cfg.field_length_m + m
            and -m <= pose2d.Y() <= self._cfg.field_width_m + m
        )
        if not in_field:
            self._reject(pose2d, "out_of_field_bounds")
            return
        if (
            abs(pose3d.Z()) > self._cfg.max_z_error_m
            or abs(pose3d.rotation().X()) > self._cfg.max_tilt_rad
            or abs(pose3d.rotation().Y()) > self._cfg.max_tilt_rad
        ):
            self._reject(pose2d, "non_planar_pose_spike")
            return

        # Gate C: Angular velocity gate
        if abs(self._gyro_rate_fn()) > self._cfg.max_omega_rad_per_sec:
            self._reject(pose2d, "excessive_angular_velocity")
            return

        # Gate D: Single-tag velocity jump gate while enabled
        if wpilib.DriverStation.isEnabled() and self._last_accepted_ts > 0.0:
            dt = max(0.02, clamped_ts - self._last_accepted_ts)
            est_pos = self._estimator.getEstimatedPosition().translation()
            jump_m = pose2d.translation().distance(est_pos)
            max_jump = self._cfg.min_jump_slack_m + (self._cfg.max_velocity_jump_mps * dt)
            if tag_count == 1 and jump_m > max_jump:
                self._reject(pose2d, "single_tag_velocity_jump")
                return

        xy_std, theta_std = self._compute_dynamic_std_devs(tag_count, avg_dist_m, ambiguity)
        self._estimator.addVisionMeasurement(pose2d, clamped_ts, (xy_std, xy_std, theta_std))

        self._last_accepted_ts = clamped_ts
        self._accepted_pose_pub.set(pose2d)
        self._xy_std_pub.set(xy_std)
        self._multi_tag_pub.set(tag_count >= 2)
        self._reject_reason_pub.set("accepted")

    @staticmethod
    def _compute_dynamic_std_devs(
        tag_count: int, avg_dist_m: float, ambiguity: float
    ) -> tuple[float, float]:
        dist = max(0.5, avg_dist_m)
        if tag_count >= 2:
            xy = max(0.03, (0.07 * (dist ** 1.6)) / tag_count)
            theta = max(0.08, (0.12 * dist) / tag_count)
            return xy, theta
        amb_scale = 1.0 + (ambiguity * 3.0)
        xy = max(0.25, 0.40 * (dist ** 2) * amb_scale)
        return xy, 999.0  # Let drivetrain gyro own heading on single-tag frames

    def _reject(self, pose2d: Pose2d, reason: str) -> None:
        self._rejected_pose_pub.set(pose2d)
        self._multi_tag_pub.set(False)
        self._reject_reason_pub.set(reason)

    def _update_custom_outputs(self) -> None:
        if self._piece_locked.is_fresh(self._cfg.max_frame_age_sec):
            self._piece_target.locked = self._piece_locked.as_bool(False)
            self._piece_target.tx_deg = self._piece_tx.as_double(0.0)
            self._piece_target.area_pct = self._piece_area.as_double(0.0)
        else:
            self._piece_target.locked = self._nt_piece_locked_fallback.get()
            self._piece_target.tx_deg = self._nt_piece_tx_fallback.get()
            self._piece_target.area_pct = 0.0

        if self._obstacle_dist.is_fresh(self._cfg.max_frame_age_sec):
            self._obstacle_min_dist_m = self._obstacle_dist.as_double(math.inf)
        else:
            self._obstacle_min_dist_m = math.inf

        self._piece_locked_pub.set(self._piece_target.locked)
        self._piece_tx_pub.set(self._piece_target.tx_deg)
        self._obstacle_dist_pub.set(
            self._obstacle_min_dist_m if math.isfinite(self._obstacle_min_dist_m) else -1.0
        )

    def _update_led_ring(self, connected: bool, rail_volts: float) -> None:
        if not connected:
            desired = _LedState.FAULT_DISCONNECTED
        elif 0.1 < rail_volts < self._cfg.brownout_warn_volts:
            desired = _LedState.FAULT_BROWNOUT
        elif wpilib.DriverStation.isDisabled():
            is_red = wpilib.DriverStation.getAlliance() == wpilib.DriverStation.Alliance.kRed
            desired = _LedState.DISABLED_RED if is_red else _LedState.DISABLED_BLUE
        elif self._latest_tag_count >= 2:
            desired = _LedState.LOCK_MULTI_TAG
        elif self._latest_tag_count == 1:
            desired = _LedState.LOCK_SINGLE_TAG
        elif self._piece_target.locked:
            desired = _LedState.PIECE_LOCKED
        else:
            desired = _LedState.SEARCHING

        if desired == self._last_led_state:
            return
        self._last_led_state = desired

        if desired == _LedState.DISABLED_RED:
            self._leds.set_pattern("breathe", 220, 30, 30, 0.7)
        elif desired == _LedState.DISABLED_BLUE:
            self._leds.set_pattern("breathe", 25, 70, 235, 0.7)
        elif desired == _LedState.FAULT_BROWNOUT:
            self._leds.set_pattern("flash", 255, 110, 0, 3.0)
        elif desired == _LedState.LOCK_MULTI_TAG:
            self._leds.set_solid(0, 255, 80)
        elif desired == _LedState.LOCK_SINGLE_TAG:
            self._leds.set_solid(0, 190, 255)
        elif desired == _LedState.PIECE_LOCKED:
            self._leds.set_pattern("comet", 255, 165, 0, 1.5)
        elif desired == _LedState.SEARCHING:
            self._leds.set_pattern("larson", 210, 30, 40, 1.0)
        else:
            self._leds.off()

    @property
    def has_multi_tag_lock(self) -> bool:
        return self._latest_tag_count >= 2

    @property
    def game_piece_target(self) -> GamePieceTarget:
        return self._piece_target

    @property
    def obstacle_min_dist_m(self) -> float:
        return self._obstacle_min_dist_m`}]}},{id:`pose-gating-tuning`,heading:`Gating & Covariance Tuning Guide`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Gate / Covariance Parameter</th><th>Default</th><th>Competition Range</th><th>Impact on Swerve Pose Estimator</th></tr></thead>
    <tbody>
      <tr><td><code>MAX_SINGLE_TAG_AMBIGUITY</code></td><td><code>0.20</code></td><td><code>0.15 – 0.22</code></td><td>Tightening eliminates single-tag mirror flips; above <code>0.25</code> risks 2+ meter lateral snaps during auto.</td></tr>
      <tr><td><code>MAX_SINGLE_TAG_DIST_M</code></td><td><code>3.80 m</code></td><td><code>3.0 – 4.5 m</code></td><td>Beyond 4 m, a single 6.5&quot; tag spans &lt;25 px and depth noise dominates X/Y error.</td></tr>
      <tr><td><code>MAX_OMEGA_RAD_PER_SEC</code></td><td><code>4.0 rad/s</code></td><td><code>3.0 – 6.0 rad/s</code></td><td>Skips vision updates during violent defense spins where small timestamp deltas amplify heading error.</td></tr>
      <tr><td><code>MAX_Z_ERROR_M</code> / <code>MAX_TILT_RAD</code></td><td><code>0.25 m</code> / <code>15°</code></td><td><code>0.18 – 0.35 m</code> / <code>12° – 20°</code></td><td>Instantly catches corrupted PnP solves that put the robot floating above the field or tilted into the carpet.</td></tr>
      <tr><td>Multi-tag XY std-dev formula</td><td><code>0.07·d^1.6 / tags</code></td><td>Base <code>0.05 – 0.12</code></td><td>Lower pulls the estimator faster onto vision (crisp auto-align); higher blends more smoothly with wheel odometry.</td></tr>
      <tr><td>Single-tag theta std-dev</td><td><code>999.0 rad</code></td><td>Always <code>999.0</code></td><td>Forces the Kalman filter to keep your drivetrain IMU/gyro heading while still correcting X/Y drift.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout"><strong>Elastic Dashboard Tip:</strong> Drag <code>Vision/FrontRaze/AcceptedPose</code> and <code>Vision/FrontRaze/RejectedPose</code> onto an Elastic <em>Field</em> widget alongside <code>Vision/Field</code> to visually inspect every rejected outlier in replay without guessing why a frame was dropped.</div>`}]},{id:`pdlib-cookbook-multicam`,section:`pdlib`,title:`Cookbook: Multi-Camera (2–4 Raze) Fleet Fusion`,lead:`Fuse 2–4 Raze cameras cleanly in one loop with distance-scaled covariance, gyro-rate gating, and zero duplicate frame ingestion.`,keywords:[`multi-camera`,`fleet`,`4 cameras`,`swerve`,`std devs`,`covariance`,`sequence`,`dedup`],sections:[{id:`multicam-pattern`,heading:`Deduplicated Multi-Camera Fusion Loop`,html:`<p>Track each camera's last consumed <code>sequence()</code> number so you never feed the same vision frame twice during a 50–250 Hz robot loop, and reject estimates when drivetrain angular velocity exceeds <code>4.0 rad/s</code>:</p>`,code:{title:`4-Camera Raze Fleet Subsystem (Java, C++20 & Python)`,tabs:[{lang:`java`,label:`Java`,code:`public class MultiCamVision extends SubsystemBase {
  private record CamSlot(Raze raze, PoseSignal signal, long[] lastSeq) {}

  private final List<CamSlot> cameras = List.of("raze-fl", "raze-fr", "raze-rl", "raze-rr")
      .stream()
      .map(name -> {
        Raze r = new Raze(name);
        return new CamSlot(r, r.pipeline("apriltag").pose(), new long[]{-1L});
      })
      .toList();

  public void updateEstimator(SwerveDrivePoseEstimator est, double gyroRateRadPerSec) {
    if (Math.abs(gyroRateRadPerSec) > 4.0) return; // Skip violent spin frames

    // Single batched native refresh across all 4 cameras
    PDLib.refreshAll(cameras.stream().map(CamSlot::signal).toArray(PoseSignal[]::new));

    for (CamSlot cam : cameras) {
      var opt = cam.signal().getValue();
      if (opt.isEmpty()) continue;
      PoseEstimate e = opt.get();
      if (e.sequence() == cam.lastSeq()[0]) continue; // Already consumed
      cam.lastSeq()[0] = e.sequence();

      if (e.tagCount() == 0) continue;
      if (e.tagCount() == 1 && e.ambiguity() > 0.18) continue;

      double d = Math.max(0.5, e.avgTagDistMeters());
      double xy = (e.tagCount() >= 2 ? 0.06 : 0.35) * d * d / e.tagCount();
      double th = e.tagCount() >= 2 ? 0.12 * d : 999.0;

      est.addVisionMeasurement(
          PDGeometry.toPose2d(e.pose()),
          PDGeometry.toFpgaTimestamp(e),
          VecBuilder.fill(xy, xy, th));
    }
  }
}`},{lang:`cpp`,label:`C++20`,code:`#include <frc/estimator/SwerveDrivePoseEstimator.h>
#include <pdlib/pdlib.hpp>
#include <pdlib/wpilib_geom.hpp>
#include <units/angular_velocity.h>
#include <units/math.h>

#include <algorithm>
#include <array>
#include <cstdint>

struct CamSlot {
  pdlib::Raze raze;
  pdlib::PoseSignal pose;
  std::int64_t last_seq{-1};

  explicit CamSlot(std::string_view name)
      : raze{std::string{name}}, pose{raze.pipeline("apriltag").pose()} {}
};

void UpdateFleetEstimator(
    std::array<CamSlot, 4>& cams,
    frc::SwerveDrivePoseEstimator<4>& estimator,
    units::radians_per_second_t gyro_rate) {
  if (units::math::abs(gyro_rate) > 4.0_rad_per_s) return;

  pdlib::refresh_all(cams[0].pose, cams[1].pose, cams[2].pose, cams[3].pose);

  for (auto& cam : cams) {
    if (!cam.pose.is_fresh(150_ms)) continue;
    const auto est = cam.pose.value();
    if (!est || static_cast<std::int64_t>(est->sequence) == cam.last_seq) continue;
    cam.last_seq = static_cast<std::int64_t>(est->sequence);

    if (est->tag_count == 0) continue;
    if (est->tag_count == 1 && est->ambiguity > 0.18) continue;

    const double d = std::max(0.5, est->avg_tag_dist_m);
    const double xy = ((est->tag_count >= 2 ? 0.06 : 0.35) * d * d) / est->tag_count;
    const double th = (est->tag_count >= 2) ? (0.12 * d) : 999.0;

    estimator.AddVisionMeasurement(
        pdlib::wpilib::to_pose2d(est->pose),
        pdlib::wpilib::to_timestamp(*est),
        {xy, xy, th});
  }
}`},{lang:`python`,label:`Python`,code:`from dataclasses import dataclass
import pdlib
import pdlib_wpilib
from wpimath.estimator import SwerveDrive4PoseEstimator


@dataclass
class _CamSlot:
    raze: pdlib.Raze
    pose: pdlib.PoseSignal
    last_seq: int = -1


class MultiCamVision:
    def __init__(self, names: tuple[str, ...] = ("raze-fl", "raze-fr", "raze-rl", "raze-rr")) -> None:
        self._cams: list[_CamSlot] = []
        for name in names:
            r = pdlib.Raze(name)
            self._cams.append(_CamSlot(raze=r, pose=r.pipeline("apriltag").pose()))

    def update_estimator(self, estimator: SwerveDrive4PoseEstimator, gyro_rate_rps: float) -> None:
        if abs(gyro_rate_rps) > 4.0:
            return

        pdlib.refresh_all([c.pose for c in self._cams])

        for cam in self._cams:
            if not cam.pose.is_fresh(0.15):
                continue
            est = cam.pose.value
            if est is None or est.sequence == cam.last_seq:
                continue
            cam.last_seq = est.sequence

            if est.tag_count == 0 or (est.tag_count == 1 and est.ambiguity > 0.18):
                continue

            d = max(0.5, est.avg_tag_dist_m)
            xy = ((0.06 if est.tag_count >= 2 else 0.35) * d * d) / est.tag_count
            th = (0.12 * d) if est.tag_count >= 2 else 999.0
            estimator.addVisionMeasurement(
                pdlib_wpilib.to_pose2d(est.pose),
                est.fpga_timestamp_sec,
                (xy, xy, th),
            )`}]}}]},{id:`pdlib-cookbook-gamepiece`,section:`pdlib`,title:"Cookbook: Game-Piece Tracking via `PortSignal`",lead:`Consume custom Daedalus pipeline outputs (piece_tx_deg, piece_area, piece_locked) to drive an automated intake-assist command.`,keywords:[`game piece`,`intake`,`portsignal`,`custom output`,`tracking`,`aim`,`command`],sections:[{id:`gamepiece-intake-cmd`,heading:`Auto-Chase Game Piece Command`,html:`<p>Pair Recipe 2 (<code>intake-gamepiece</code>) on an intake-facing Raze with a WPILib Command that rotates and drives toward the closest game piece while the driver holds a button:</p>`,code:{title:`Intake Chase Command (Java, C++20 & Python)`,tabs:[{lang:`java`,label:`Java`,code:`public class ChaseGamePieceCommand extends Command {
  private final Drivetrain drive;
  private final PortSignal txDeg;
  private final PortSignal locked;
  private final PIDController turnPid = new PIDController(0.06, 0.0, 0.004);

  public ChaseGamePieceCommand(Drivetrain drive, Raze intakeRaze) {
    this.drive = drive;
    var pipe = intakeRaze.pipeline("intake-gamepiece");
    this.txDeg = pipe.port("piece_tx_deg");
    this.locked = pipe.port("piece_locked");
    addRequirements(drive);
  }

  @Override
  public void execute() {
    PDLib.refreshAll(txDeg, locked);
    if (!locked.asBool(false)) {
      drive.driveRobotRelative(0.0, 0.0, 0.0);
      return;
    }
    double omega = MathUtil.clamp(turnPid.calculate(txDeg.asDouble(0.0), 0.0), -3.0, 3.0);
    drive.driveRobotRelative(1.6, 0.0, omega); // 1.6 m/s forward into intake
  }

  @Override
  public void end(boolean interrupted) {
    drive.driveRobotRelative(0.0, 0.0, 0.0);
  }
}`},{lang:`cpp`,label:`C++20`,code:`#include <frc/controller/PIDController.h>
#include <frc2/command/Command.h>
#include <frc2/command/CommandHelper.h>
#include <pdlib/pdlib.hpp>
#include <algorithm>

class ChaseGamePieceCommand
    : public frc2::CommandHelper<frc2::Command, ChaseGamePieceCommand> {
 public:
  ChaseGamePieceCommand(Drivetrain& drive, pdlib::Raze& intake_raze)
      : m_drive{drive},
        m_txDeg{intake_raze.pipeline("intake-gamepiece").port("piece_tx_deg")},
        m_locked{intake_raze.pipeline("intake-gamepiece").port("piece_locked")} {
    AddRequirements(&m_drive);
  }

  void Execute() override {
    pdlib::refresh_all(m_txDeg, m_locked);
    if (!m_locked.as_bool().value_or(false)) {
      m_drive.DriveRobotRelative(0.0_mps, 0.0_mps, 0.0_rad_per_s);
      return;
    }
    const double omega = std::clamp(
        m_turnPid.Calculate(m_txDeg.as_double().value_or(0.0), 0.0), -3.0, 3.0);
    m_drive.DriveRobotRelative(1.6_mps, 0.0_mps, units::radians_per_second_t{omega});
  }

  void End(bool) override {
    m_drive.DriveRobotRelative(0.0_mps, 0.0_mps, 0.0_rad_per_s);
  }

 private:
  Drivetrain& m_drive;
  pdlib::PortSignal m_txDeg;
  pdlib::PortSignal m_locked;
  frc::PIDController m_turnPid{0.06, 0.0, 0.004};
};`},{lang:`python`,label:`Python`,code:`import commands2
import pdlib
from wpimath.controller import PIDController


class ChaseGamePieceCommand(commands2.Command):
    def __init__(self, drive, intake_raze: pdlib.Raze) -> None:
        super().__init__()
        self._drive = drive
        pipe = intake_raze.pipeline("intake-gamepiece")
        self._tx_deg = pipe.port("piece_tx_deg")
        self._locked = pipe.port("piece_locked")
        self._turn_pid = PIDController(0.06, 0.0, 0.004)
        self.addRequirements(drive)

    def execute(self) -> None:
        pdlib.refresh_all([self._tx_deg, self._locked])
        if not self._locked.as_bool(False):
            self._drive.drive_robot_relative(0.0, 0.0, 0.0)
            return
        raw_omega = self._turn_pid.calculate(self._tx_deg.as_double(0.0), 0.0)
        omega = max(-3.0, min(3.0, raw_omega))
        self._drive.drive_robot_relative(1.6, 0.0, omega)

    def end(self, interrupted: bool) -> None:
        self._drive.drive_robot_relative(0.0, 0.0, 0.0)`}]}}]},{id:`pdlib-cookbook-autoalign`,section:`pdlib`,title:`Cookbook: Auto-Align & Drive-to-Pose Commands`,lead:`Combine fused field pose with profiled holonomic controllers to snap smoothly onto FRC 2026 REBUILT Hubs, Towers, and Outpost stations.`,keywords:[`auto-align`,`drive to pose`,`holonomic`,`profiled pid`,`scoring`,`alliance`],sections:[{id:`autoalign-code`,heading:`Profiled Holonomic Alignment to Scoring Pose`,html:`<p>Because PDLib feeds pure WPILib Blue-origin FLU poses directly into <code>SwerveDrivePoseEstimator</code>, your auto-align command works seamlessly even if the AprilTag momentarily leaves the camera FOV during the final 15 cm of approach:</p>`,code:{title:`Drive-to-Scoring-Pose Command (Java)`,tabs:[{lang:`java`,label:`Java`,code:`public Command alignToPose(Supplier<Pose2d> targetSupplier) {
  var xPid = new ProfiledPIDController(3.2, 0, 0.05, new TrapezoidProfile.Constraints(2.8, 3.5));
  var yPid = new ProfiledPIDController(3.2, 0, 0.05, new TrapezoidProfile.Constraints(2.8, 3.5));
  var tPid = new ProfiledPIDController(4.5, 0, 0.08, new TrapezoidProfile.Constraints(4.0, 6.0));
  tPid.enableContinuousInput(-Math.PI, Math.PI);

  return run(() -> {
    Pose2d current = drive.getPose();
    Pose2d target = targetSupplier.get();
    double vx = xPid.calculate(current.getX(), target.getX());
    double vy = yPid.calculate(current.getY(), target.getY());
    double vw = tPid.calculate(current.getRotation().getRadians(), target.getRotation().getRadians());
    drive.driveFieldRelative(vx, vy, vw);
  }).until(() ->
      current.getTranslation().getDistance(targetSupplier.get().getTranslation()) < 0.025
      && Math.abs(current.getRotation().minus(targetSupplier.get().getRotation()).getDegrees()) < 1.5
  ).finallyDo(() -> drive.stop());
}`}]}}]},{id:`pdlib-cookbook-imu-telemetry`,section:`pdlib`,title:`Cookbook: On-Board IMU & Hardware Telemetry`,lead:`Read Raze's integrated 9-axis IMU quaternion, supply bus voltage, power watts, and thermal sensors directly from robot code.`,keywords:[`imu`,`telemetry`,`voltage`,`thermal`,`power`,`lemnos.power`,`lemnos.thermal`,`ImuSignal`,`ScalarSignal`],sections:[{id:`imu-telemetry-code`,heading:`Monitoring IMU Heading, Supply Voltage & Temperature`,html:`<p>Every Raze streams hardware vitals through Lemnos. Reading <code>lemnos.power</code> and <code>lemnos.thermal</code> in robot code lets you raise pit alerts on Elastic before an intermittent power connection causes a brownout mid-match:</p>`,code:{title:`Reading IMU & Board Vitals (Java & Python)`,tabs:[{lang:`java`,label:`Java`,code:`ImuSignal imu = frontRaze.imu().signal();
ScalarSignal volts = frontRaze.sensor("lemnos.power").channel("volts");
ScalarSignal tempC = frontRaze.sensor("lemnos.thermal").channel("temp_c");

PDLib.refreshAll(imu, volts, tempC);

imu.getValue().ifPresent(sample -> {
  SmartDashboard.putNumber("Raze/PitchDeg", Math.toDegrees(sample.pitchRad()));
  SmartDashboard.putNumber("Raze/YawRateDps", Math.toDegrees(sample.gyroZRadPerSec()));
});

double railVolts = volts.asDouble(0.0);
SmartDashboard.putNumber("Raze/SupplyVolts", railVolts);
SmartDashboard.putBoolean("Raze/BrownoutRisk", railVolts > 0.1 && railVolts < 5.1);
SmartDashboard.putNumber("Raze/TempC", tempC.asDouble(0.0));`},{lang:`python`,label:`Python`,code:`imu = front_raze.imu().signal()
volts = front_raze.sensor("lemnos.power").channel("volts")

pdlib.refresh_all([imu, volts])
if imu.value is not None:
    print(f"yaw={imu.value.yaw_rad:.3f} rad, supply={volts.as_double(0.0):.2f} V")`}]}}]},{id:`pdlib-cookbook-leds`,section:`pdlib`,title:"Cookbook: Controlling the 16-LED Ring (`LedRing`)",lead:`Drive Raze's 16-LED ring directly from robot state (alliance color, target lock, piece intaked, endgame strobe) via Lemnos priority layers.`,keywords:[`led`,`ledring`,`ring`,`alliance`,`status`,`pattern`,`solid`,`rainbow`,`flash`],sections:[{id:`led-state-machine`,heading:`Robot-State LED Feedback Machine`,html:`<p>PDLib <code>LedRing</code> commands target Lemnos's application layer — so critical hardware fault/boot alerts remain protected while your robot code has full creative control during matches. Always cache the previous LED mode and only call <code>setSolid</code> / <code>setPattern</code> on state transitions so you do not send redundant 50 Hz Orion commands:</p>`,code:{title:`Match Feedback LEDs (Java, C++20 & Python)`,tabs:[{lang:`java`,label:`Java`,code:`LedRing ring = frontRaze.leds();

if (DriverStation.isDisabled()) {
  // Subtle alliance breathing pulse while waiting on the field
  boolean isRed = DriverStation.getAlliance().orElse(Alliance.Blue) == Alliance.Red;
  ring.setPattern("breathe", isRed ? 220 : 20, 40, isRed ? 30 : 230, 0.7);
} else if (intake.hasGamePiece() && vision.hasMultiTagLock()) {
  ring.setSolid(0, 255, 80); // Solid bright green — ready to score!
} else if (intake.hasGamePiece()) {
  ring.setPattern("comet", 255, 160, 0, 1.4); // Amber chase — piece onboard
} else {
  ring.setPattern("larson", 230, 35, 35, 1.0); // Crimson scan — searching
}`},{lang:`cpp`,label:`C++20`,code:`auto ring = m_frontRaze.leds();
if (ready_to_score) {
  ring.set_solid(0, 255, 80);
} else {
  ring.set_pattern("breathe", 220, 38, 38, 0.8);
}`},{lang:`python`,label:`Python`,code:`ring = front_raze.leds()
if wpilib.DriverStation.isDisabled():
    is_red = wpilib.DriverStation.getAlliance() == wpilib.DriverStation.Alliance.kRed
    ring.set_pattern("breathe", 220 if is_red else 20, 40, 30 if is_red else 230, 0.7)
elif intake.has_game_piece() and vision.has_multi_tag_lock:
    ring.set_solid(0, 255, 80)
elif intake.has_game_piece():
    ring.set_pattern("comet", 255, 160, 0, 1.4)
else:
    ring.set_pattern("larson", 230, 35, 35, 1.0)`}]}}]},{id:`pdlib-cookbook-batched-sim`,section:`pdlib`,title:`Cookbook: 200 Hz Batched Loops & Unit Simulation`,lead:"Zero-jitter 200 Hz odometry-synchronized signal refresh with `refreshAll` and deterministic CI unit testing via `useSimulated()`.",keywords:[`200 hz`,`batched`,`refreshAll`,`simulation`,`unit test`,`junit`,`useSimulated`,`deterministic`],sections:[{id:`batched-and-sim`,heading:`200 Hz Batched Refresh & Deterministic Unit Tests`,html:`<p>When running a high-rate swerve odometry thread at 200–250 Hz, batch all signals through <code>PDLib.refreshAll(...)</code> so every camera and IMU sample is snapshotted in a single lock-free call. In JUnit / pytest / cargo tests, switch PDLib into in-memory simulation mode with <code>PDLib.useSimulated()</code> to inject deterministic poses and staleness faults without physical hardware:</p>`,code:{title:`Deterministic JUnit 5 Vision Test (Java)`,tabs:[{lang:`java`,label:`Java (JUnit 5)`,code:`import ca.pd.lib.*;
import org.junit.jupiter.api.*;
import static org.junit.jupiter.api.Assertions.*;

class VisionSubsystemTest {
  @BeforeEach
  void setupSim() {
    PDLib.useSimulated(); // Zero network sockets — instant deterministic backend
  }

  @Test
  void rejectsHighAmbiguitySingleTag() {
    var simRaze = new Raze("raze-front");
    var poseSig = simRaze.pipeline("apriltag").pose();

    // Inject a noisy single-tag estimate with ambiguity = 0.42
    PDLib.simInjectPose("raze-front", "apriltag",
        new PoseEstimate(new Pose3d(2.0, 3.0, 0.0, 0, 0, 0), 1, 0.42, 4.1, 1.0, 1L));

    poseSig.refresh();
    PoseEstimate est = poseSig.getValueOrThrow();
    assertEquals(1, est.tagCount());
    assertTrue(est.ambiguity() > 0.20, "High-ambiguity single tag should be gated out");
  }
}`}]}}]}],o=[{id:`start`,label:`Start`},{id:`hardware`,label:`Prometheus Hardware`},{id:`controllers`,label:`Controllers & External Cameras`},{id:`atlas`,label:`Atlas Software & CLI`},{id:`nodes`,label:`Vision Pipelines & Node Library`},{id:`pdlib`,label:`PDLib SDK & FRC Code Cookbook`}],s=[...e,...t,...n,...r,...i,...a];function c(e){return e.replace(/&/g,`&amp;`).replace(/</g,`&lt;`).replace(/>/g,`&gt;`).replace(/"/g,`&quot;`)}var l={java:new Set(`package.import.public.private.protected.class.interface.enum.final.static.void.return.if.else.for.while.try.catch.throw.new.this.super.extends.implements.boolean.double.int.long.float.var.true.false.null.continue.break.record`.split(`.`)),cpp:new Set(`include.pragma.once.namespace.class.struct.enum.public.private.protected.template.typename.constexpr.const.auto.void.double.int.bool.size_t.uint32_t.uint64_t.int32_t.return.if.else.for.while.try.catch.throw.true.false.nullptr.explicit.noexcept.inline.override.default.continue.break.using.static`.split(`.`)),c:new Set(`include.define.struct.typedef.enum.const.void.double.int.long.char.bool.return.if.else.for.while.true.false.NULL.static.sizeof.uint32_t.uint64_t.int32_t.continue.break`.split(`.`)),python:new Set(`from.import.as.class.def.return.if.elif.else.for.in.while.try.except.raise.with.pass.continue.break.and.or.not.is.None.True.False.assert.self.lambda.async.await.yield`.split(`.`)),rust:new Set(`use.pub.fn.let.mut.struct.enum.impl.trait.for.in.if.else.match.while.loop.return.continue.break.const.static.type.where.as.ref.move.async.await.true.false.self.Self.mod.crate.f64.f32.i32.u32.u64.usize.bool.str`.split(`.`)),bash:new Set([`if`,`then`,`else`,`fi`,`for`,`do`,`done`,`while`,`case`,`esac`,`export`,`local`,`sudo`,`atlas`,`styx-record`,`orion-ctl`,`pip`,`cargo`,`cmake`,`git`]),cmake:new Set([`cmake_minimum_required`,`project`,`set`,`find_package`,`add_executable`,`add_library`,`target_link_libraries`,`target_include_directories`,`REQUIRED`,`PRIVATE`,`PUBLIC`,`VERSION`])};function u(e,t){let n=t.toLowerCase();if(n===`json`)return e.replace(/("(?:\\.|[^"\\])*")(\s*:)?|\b(true|false|null)\b|-?\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b|\/\/[^\n]*/g,(e,t,n,r)=>e.startsWith(`//`)?`<span class="tok-com">${c(e)}</span>`:t?`<span class="${n?`tok-key`:`tok-str`}">${c(t)}</span>${n??``}`:r?`<span class="tok-kw">${c(r)}</span>`:`<span class="tok-num">${c(e)}</span>`);if(n===`toml`)return e.split(`
`).map(e=>/^\s*#/.test(e)?`<span class="tok-com">${c(e)}</span>`:/^\s*\[.*\]\s*$/.test(e)?`<span class="tok-type">${c(e)}</span>`:e.replace(/^(\s*[A-Za-z0-9_.-]+)(\s*=\s*)(.*)$/,(e,t,n,r)=>{let i=r.replace(/("(?:\\.|[^"\\])*")|\b(true|false)\b|\b\d+(?:\.\d+)?\b|#.*$/g,(e,t,n)=>e.startsWith(`#`)?`<span class="tok-com">${c(e)}</span>`:t?`<span class="tok-str">${c(t)}</span>`:n?`<span class="tok-kw">${c(n)}</span>`:`<span class="tok-num">${c(e)}</span>`);return`<span class="tok-key">${c(t)}</span>${c(n)}${i}`})).join(`
`);let r=n===`sh`||n===`shell`?l.bash:l[n]??l.java,i=new RegExp([n!==`python`&&n!==`bash`&&n!==`sh`&&n!==`shell`&&n!==`cmake`?`(\\/\\/[^\\n]*|\\/\\*[\\s\\S]*?\\*\\/)`:`(#[^\\n]*)`,`("(?:\\\\.|[^"\\\\])*"|'(?:\\\\.|[^'\\\\])*')`,`(@[A-Za-z_][A-Za-z0-9_]*|#\\s*(?:include|pragma|define)\\b|<[a-zA-Z0-9_/.+-]+>)`,`\\b(0x[0-9a-fA-F_]+|\\d+(?:_\\d+)*(?:\\.\\d+)?(?:[eE][+-]?\\d+)?)\\b`,`\\b([A-Za-z_][A-Za-z0-9_]*)\\b(\\s*\\()?`].join(`|`),`g`),a=``,o=0,s;for(;(s=i.exec(e))!==null;){s.index>o&&(a+=c(e.slice(o,s.index)));let[t,n,i,l,u,d,f]=s;n?a+=`<span class="tok-com">${c(n)}</span>`:i?a+=`<span class="tok-str">${c(i)}</span>`:l?a+=`<span class="tok-ann">${c(l)}</span>`:u?a+=`<span class="tok-num">${c(u)}</span>`:d?r.has(d)?a+=`<span class="tok-kw">${c(d)}</span>${c(f??``)}`:/^[A-Z][A-Za-z0-9_]*$/.test(d)?a+=`<span class="tok-type">${c(d)}</span>${c(f??``)}`:a+=f?`<span class="tok-fn">${c(d)}</span>${c(f)}`:c(t):a+=c(t),o=s.index+t.length}return o<e.length&&(a+=c(e.slice(o))),a}var d={architecture:`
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
  <text x="584" y="91" class="svg-sub">Unified 5-Tab Hardware Cockpit</text>
  <text x="584" y="111" class="svg-tiny">• Overview (Vitals + 3D IMU)</text>
  <text x="584" y="127" class="svg-tiny">• Cameras &amp; Pipelines · Results 3D</text>
  <text x="584" y="143" class="svg-tiny">• Calibration · System ▾ · Docs</text>

  <rect x="570" y="194" width="220" height="86" rx="2" fill="var(--surface-1)" stroke="var(--border-strong)" stroke-width="1.3" />
  <text x="584" y="218" class="svg-title">Elastic / Glass Dashboard</text>
  <text x="584" y="236" class="svg-sub">Match-Day Video &amp; Telemetry</text>
  <text x="584" y="258" class="svg-mono">/CameraPublisher + NT4 Topics</text>

  <line x1="522" y1="104" x2="568" y2="104" stroke="var(--accent)" stroke-width="1.6" marker-start="url(#ar-acc)" marker-end="url(#ar-acc)" />
  <line x1="522" y1="238" x2="568" y2="238" stroke="var(--info)" stroke-width="1.6" marker-end="url(#ar-info)" />
</svg>`,razeHardware:`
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
  <text x="46" y="75" class="svg-mono" fill="var(--info)">Color Global-Shutter Sensor</text>
  <text x="46" y="92" class="svg-tiny">1280×800 @ 120 FPS · Zero rolling</text>
  <text x="46" y="105" class="svg-tiny">shutter distortion on fast swerve spins</text>

  <rect x="34" y="122" width="218" height="58" rx="2" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="46" y="143" class="svg-mono" fill="var(--ok)">Integrated 9-Axis IMU</text>
  <text x="46" y="160" class="svg-tiny">Accel + Gyro + Magnetometer</text>
  <text x="46" y="173" class="svg-tiny">On-board orientation → 6-DOF heading</text>

  <rect x="34" y="190" width="218" height="68" rx="2" fill="var(--surface-1)" stroke="var(--warn)" />
  <text x="46" y="211" class="svg-mono" fill="var(--warn)">3-Source Diode-OR Power</text>
  <text x="46" y="228" class="svg-tiny">2.5–36 V DC (42 V max) + Passive PoE</text>
  <text x="46" y="242" class="svg-tiny">+ USB-C failover + power monitor</text>

  <!-- Right: I/O & Ring -->
  <rect x="568" y="54" width="218" height="58" rx="2" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="580" y="75" class="svg-mono" fill="var(--accent-text)">16-LED Addressable RGBW Ring</text>
  <text x="580" y="92" class="svg-tiny">Hardware status + illumination lamp +</text>
  <text x="580" y="105" class="svg-tiny">LED Studio / PDLib custom animations</text>

  <rect x="568" y="122" width="218" height="58" rx="2" fill="var(--surface-1)" stroke="var(--border-strong)" />
  <text x="580" y="143" class="svg-mono">100 Mbps Ethernet + Passive PoE</text>
  <text x="580" y="160" class="svg-tiny">Single-cable FRC radio/switch link</text>
  <text x="580" y="173" class="svg-tiny">Orion :9200 · Web :5800 · MJPEG</text>

  <rect x="568" y="190" width="218" height="68" rx="2" fill="var(--surface-1)" stroke="var(--border-strong)" />
  <text x="580" y="211" class="svg-mono">2× Locking USB-C + 1× USB-A</text>
  <text x="580" y="228" class="svg-tiny">Direct desktop tether, USB Boot,</text>
  <text x="580" y="242" class="svg-tiny">&amp; multi-cam / external USB cameras</text>

  <!-- Bottom thermal strip -->
  <rect x="296" y="202" width="228" height="56" rx="2" fill="var(--surface-2)" stroke="var(--border)" />
  <text x="312" y="223" class="svg-mono">Anodized CNC Aluminum (PWM Fan)</text>
  <text x="312" y="240" class="svg-tiny">60.0×45.0×30.7 mm · Active cooling</text>
  <text x="312" y="252" class="svg-tiny">&amp; #10-32 (38.5×23.5 mm) mounting</text>

  <!-- Lines -->
  <line x1="252" y1="83" x2="296" y2="95" stroke="var(--info)" stroke-width="1.5" />
  <line x1="252" y1="151" x2="296" y2="140" stroke="var(--ok)" stroke-width="1.5" />
  <line x1="252" y1="224" x2="296" y2="175" stroke="var(--warn)" stroke-width="1.5" />
  <line x1="524" y1="95" x2="568" y2="83" stroke="var(--accent)" stroke-width="1.5" />
  <line x1="524" y1="140" x2="568" y2="151" stroke="var(--fg-muted)" stroke-width="1.5" />
  <line x1="524" y1="175" x2="568" y2="224" stroke="var(--fg-muted)" stroke-width="1.5" />
</svg>`,bootFlashFlow:`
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
</svg>`,otaRollback:`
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
</svg>`,calibrationCoverage:`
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
</svg>`,fluCoordinates:`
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
</svg>`,pipelinePresets:`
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
  <text x="658" y="176" class="svg-tiny">Results → 3D Field &amp; Depth</text>
</svg>`,apriltagPipeline:`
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
</svg>`,stereoSlam:`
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
  <text x="438" y="72" class="svg-tiny">Unproject 200×150 grid_b64</text>
  <text x="438" y="88" class="svg-tiny">via fx/fy/cx/cy into reusable</text>
  <text x="438" y="104" class="svg-tiny">150k-pt WebGL ring buffers.</text>
  <text x="438" y="130" class="svg-mono">eidos:export.depth_json</text>
  <text x="438" y="148" class="svg-tiny">Results → 3D Depth &amp; Split</text>

  <line x1="604" y1="99" x2="630" y2="99" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-st)" />

  <rect x="634" y="24" width="170" height="150" rx="2" fill="var(--surface-1)" stroke="var(--border-strong)" />
  <text x="646" y="46" class="svg-mono">4. Field SLAM Map</text>
  <text x="646" y="72" class="svg-tiny">Transform clouds by</text>
  <text x="646" y="88" class="svg-tiny">6-DOF field pose into</text>
  <text x="646" y="104" class="svg-tiny">voxelized 3D map.</text>
  <text x="646" y="130" class="svg-mono">eidos:mapping.live_map</text>
  <text x="646" y="148" class="svg-mono">eidos:export.map_json</text>
</svg>`,multiSourceFusion:`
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
  <text x="600" y="209" class="svg-title" fill="var(--info)">Atlas Results &amp; Elastic</text>
  <text x="600" y="227" class="svg-mono">3D Field · 3D Depth · Split</text>
  <text x="600" y="243" class="svg-tiny">Live pose, rays &amp; Detections</text>

  <path d="M 256 60 L 306 60" stroke="var(--info)" stroke-width="1.5" marker-end="url(#ar-mi)" />
  <path d="M 396 82 L 396 116" stroke="var(--info)" stroke-width="1.5" marker-end="url(#ar-mi)" />
  <path d="M 256 116 C 280 116 284 148 306 148" fill="none" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-mf)" />
  <path d="M 256 172 L 306 172" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-mf)" />
  <path d="M 256 228 C 282 228 284 208 306 208" fill="none" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-mf)" />
  <path d="M 256 284 C 288 284 288 244 306 244" fill="none" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-mf)" />
  <path d="M 532 168 C 558 168 558 122 584 122" fill="none" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#ar-mf)" />
  <path d="M 532 204 C 558 204 558 220 584 220" fill="none" stroke="var(--info)" stroke-width="1.6" marker-end="url(#ar-mi)" />
</svg>`,pdlibLifecycle:`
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
</svg>`,elasticCameraPublisher:`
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
</svg>`,diagnosticsFlow:`
<svg class="pd-svg" viewBox="0 0 820 212" role="img" aria-label="Diagnostics Export and Recovery Workflow">
  <defs>
    <marker id="ar-dg" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" /></marker>
  </defs>
  <rect x="16" y="24" width="222" height="164" rx="2" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.4" />
  <text x="30" y="48" class="svg-title" fill="var(--accent-text)">1-Click Export (.zip)</text>
  <text x="30" y="68" class="svg-sub">Overview or System ▾ → Logs</text>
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
  <text x="296" y="156" class="svg-mono">System ▾ → Logs</text>
  <text x="296" y="172" class="svg-tiny">Live filtered systemd journal</text>

  <line x1="516" y1="106" x2="556" y2="106" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-dg)" />

  <rect x="560" y="24" width="244" height="164" rx="2" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.4" />
  <text x="574" y="48" class="svg-title" fill="var(--ok)">Tiered Recovery</text>
  <text x="574" y="74" class="svg-mono">Tier 1:</text><text x="622" y="74" class="svg-tiny">Auto watchdog rollback</text>
  <text x="574" y="98" class="svg-mono">Tier 2:</text><text x="622" y="98" class="svg-tiny">Updates &amp; Slots → Switch</text>
  <text x="574" y="122" class="svg-mono">Tier 3:</text><text x="622" y="122" class="svg-tiny">atlas usb-boot reflash</text>
  <text x="574" y="146" class="svg-mono">Tier 4:</text><text x="622" y="146" class="svg-tiny">BOOT button + USB-C</text>
  <text x="574" y="172" class="svg-tiny">Boards cannot be permanently bricked.</text>
</svg>`},f=[{id:`raze`,label:`Raze #2 and SystemCore (recorded frames, one core)`,shortLabel:`Raze #2 · SystemCore`,badge:`Recorded frames · Eidos 983e9698 table`,hostInfo:`Same frames, same binaries, CPU 3, one thread, two rounds (AVG and P99 are round 1). Raze #2: HeliOS dev.1232 (f8e024f4). SystemCore: its stock OS, its own services running. Eidos tag_compare_bench from e6c942aa (aarch64, cortex-a76, neon) · NAPA v0.6.2 a9311ea7 (defaults, min_tag_px 22, no pose) · OpenCV 5.0.0 40738fb1 (KleidiCV + carotene, ArUco DICT_APRILTAG_36h11, solvePnP IPPE_SQUARE) · AprilTag 3.4.5 (tag36h11, decimate 2, estimate_tag_pose). Frames: NAPA v0.6.2's corpus, seed 2468, all 20 scenarios: 1280 × 800 sha256 b338295c3d9a…, 640 × 480 9063f4bc17cc…, 320 × 240 2ee7597e0805…, 1920 × 1080 b9bac45a509a…, 3840 × 2160 7b5bddcc63a9…. Command: run-kit.sh bin FRAMES OUT 3 2, scored by kit_table.py. Full record: Eidos 983e9698, eidos-kit RESULTS.md.`,statusNote:`Detection + pose, Eidos against AprilTag 3.4.5 and OpenCV 5.0.0 on the same board: 24× to 128× faster across the five sizes (39× and 63× at 1280 × 800), with the same or higher recall. Against NAPA v0.6.2 (which has no pose) it is close: NAPA's average is lower at 1280 × 800 by 0.05 to 0.15 ms, and at 320 × 240 NAPA finds more tags (342 of 350 against Eidos's 332; Eidos misses the smallest); Eidos is faster at 1920 × 1080 and 3840 × 2160 and has the lower P99 at 640 × 480. Pose costs Eidos 0.02 to 0.1 ms. The two boards' detections are byte-identical. On SystemCore, the AprilTag rows are its stock AprilTag library, 3.4.5. Peak RSS is the whole process; NAPA's is the smallest.`,highlights:[{resolution:`320 × 240 · Raze #2, one core`,speedup:`Eidos + pose: 26× faster than AprilTag 3.4.5 + pose, 128× than OpenCV 5.0.0 + pose · detection only: Eidos 0.18 ms, NAPA 0.26 ms`,engines:[{label:`Eidos + pose`,fpsText:`0.21 ms · P99 0.51`,pct:100,variant:`primary`},{label:`NAPA v0.6.2 (no pose)`,fpsText:`0.26 ms · P99 0.79`,pct:80.8,variant:`napa`},{label:`AprilTag 3.4.5 + pose`,fpsText:`5.47 ms · P99 12.57`,pct:3.8,variant:`opencv`},{label:`OpenCV 5.0.0 + pose`,fpsText:`26.81 ms · P99 164.04`,pct:.8,variant:`opencv`}]},{resolution:`640 × 480 · Raze #2, one core`,speedup:`Eidos + pose: 34× faster than AprilTag 3.4.5 + pose, 112× than OpenCV 5.0.0 + pose · detection only: Eidos 0.43 ms, NAPA 0.43 ms`,engines:[{label:`Eidos + pose`,fpsText:`0.46 ms · P99 1.06`,pct:93.5,variant:`primary`},{label:`NAPA v0.6.2 (no pose)`,fpsText:`0.43 ms · P99 1.24`,pct:100,variant:`napa`},{label:`AprilTag 3.4.5 + pose`,fpsText:`15.84 ms · P99 25.05`,pct:2.7,variant:`opencv`},{label:`OpenCV 5.0.0 + pose`,fpsText:`51.38 ms · P99 316.68`,pct:.8,variant:`opencv`}]},{resolution:`1280 × 800 · Raze #2, one core`,speedup:`Eidos + pose: 39× faster than AprilTag 3.4.5 + pose, 63× than OpenCV 5.0.0 + pose · detection only: Eidos 1.19 ms, NAPA 1.14 ms`,engines:[{label:`Eidos + pose`,fpsText:`1.24 ms · P99 3.41`,pct:91.9,variant:`primary`},{label:`NAPA v0.6.2 (no pose)`,fpsText:`1.14 ms · P99 4.20`,pct:100,variant:`napa`},{label:`AprilTag 3.4.5 + pose`,fpsText:`48.05 ms · P99 75.49`,pct:2.4,variant:`opencv`},{label:`OpenCV 5.0.0 + pose`,fpsText:`78.43 ms · P99 443.89`,pct:1.5,variant:`opencv`}]},{resolution:`1920 × 1080 · Raze #2, one core`,speedup:`Eidos + pose: 44× faster than AprilTag 3.4.5 + pose, 46× than OpenCV 5.0.0 + pose · detection only: Eidos 2.18 ms, NAPA 2.40 ms`,engines:[{label:`Eidos + pose`,fpsText:`2.20 ms · P99 5.83`,pct:100,variant:`primary`},{label:`NAPA v0.6.2 (no pose)`,fpsText:`2.40 ms · P99 7.83`,pct:91.7,variant:`napa`},{label:`AprilTag 3.4.5 + pose`,fpsText:`96.91 ms · P99 157.46`,pct:2.3,variant:`opencv`},{label:`OpenCV 5.0.0 + pose`,fpsText:`101.10 ms · P99 495.53`,pct:2.2,variant:`opencv`}]},{resolution:`3840 × 2160 · Raze #2, one core`,speedup:`Eidos + pose: 53× faster than AprilTag 3.4.5 + pose, 30× than OpenCV 5.0.0 + pose · detection only: Eidos 7.27 ms, NAPA 7.95 ms`,engines:[{label:`Eidos + pose`,fpsText:`7.36 ms · P99 23.43`,pct:100,variant:`primary`},{label:`NAPA v0.6.2 (no pose)`,fpsText:`7.95 ms · P99 30.18`,pct:92.6,variant:`napa`},{label:`AprilTag 3.4.5 + pose`,fpsText:`386.89 ms · P99 649.85`,pct:1.9,variant:`opencv`},{label:`OpenCV 5.0.0 + pose`,fpsText:`219.55 ms · P99 846.69`,pct:3.4,variant:`opencv`}]}],comparison:[{frames:`320 × 240`,detector:`Eidos`,raze:`0.18 / 0.42`,systemcore:`0.18 / 0.47`,recall:`332/350`,peakRss:`2.0 / 2.0`},{frames:`320 × 240`,detector:`Eidos + pose`,raze:`0.21 / 0.51`,systemcore:`0.21 / 0.52`,recall:`332/350`,peakRss:`2.0 / 2.0`},{frames:`320 × 240`,detector:`NAPA v0.6.2 (no pose)`,raze:`0.26 / 0.79`,systemcore:`0.26 / 0.74`,recall:`342/350`,peakRss:`0.8 / 1.0`},{frames:`320 × 240`,detector:`OpenCV 5.0.0 + IPPE_SQUARE`,raze:`26.81 / 164.04`,systemcore:`26.41 / 156.42`,recall:`345/350`,peakRss:`4.4 / 4.1`},{frames:`320 × 240`,detector:`AprilTag 3.4.5 + pose`,raze:`5.47 / 12.57`,systemcore:`5.11 / 12.75`,recall:`331/350`,peakRss:`35.9 / 35.5`},{frames:`640 × 480`,detector:`Eidos`,raze:`0.43 / 0.96`,systemcore:`0.41 / 0.89`,recall:`349/350`,peakRss:`3.0 / 3.0`},{frames:`640 × 480`,detector:`Eidos + pose`,raze:`0.46 / 1.06`,systemcore:`0.44 / 1.03`,recall:`349/350`,peakRss:`3.0 / 3.0`},{frames:`640 × 480`,detector:`NAPA v0.6.2 (no pose)`,raze:`0.43 / 1.24`,systemcore:`0.43 / 1.22`,recall:`350/350`,peakRss:`1.2 / 1.5`},{frames:`640 × 480`,detector:`OpenCV 5.0.0 + IPPE_SQUARE`,raze:`51.38 / 316.68`,systemcore:`49.37 / 321.57`,recall:`345/350`,peakRss:`7.0 / 7.2`},{frames:`640 × 480`,detector:`AprilTag 3.4.5 + pose`,raze:`15.84 / 25.05`,systemcore:`14.28 / 23.56`,recall:`349/350`,peakRss:`37.9 / 38.0`},{frames:`1280 × 800`,detector:`Eidos`,raze:`1.19 / 2.97`,systemcore:`1.22 / 3.90`,recall:`371/371`,peakRss:`6.5 / 7.0`},{frames:`1280 × 800`,detector:`Eidos + pose`,raze:`1.24 / 3.41`,systemcore:`1.21 / 3.15`,recall:`371/371`,peakRss:`6.5 / 6.5`},{frames:`1280 × 800`,detector:`NAPA v0.6.2 (no pose)`,raze:`1.14 / 4.20`,systemcore:`1.07 / 3.70`,recall:`371/371`,peakRss:`2.3 / 2.5`},{frames:`1280 × 800`,detector:`OpenCV 5.0.0 + IPPE_SQUARE`,raze:`78.43 / 443.89`,systemcore:`77.50 / 477.54`,recall:`370/371`,peakRss:`14.8 / 15.0`},{frames:`1280 × 800`,detector:`AprilTag 3.4.5 + pose`,raze:`48.05 / 75.49`,systemcore:`46.53 / 73.15`,recall:`371/371`,peakRss:`43.5 / 43.7`},{frames:`1920 × 1080`,detector:`Eidos`,raze:`2.18 / 6.05`,systemcore:`2.09 / 5.35`,recall:`177/177`,peakRss:`10.9 / 11.5`},{frames:`1920 × 1080`,detector:`Eidos + pose`,raze:`2.20 / 5.83`,systemcore:`2.08 / 5.54`,recall:`177/177`,peakRss:`10.9 / 11.5`},{frames:`1920 × 1080`,detector:`NAPA v0.6.2 (no pose)`,raze:`2.40 / 7.83`,systemcore:`2.46 / 8.25`,recall:`177/177`,peakRss:`3.9 / 4.0`},{frames:`1920 × 1080`,detector:`OpenCV 5.0.0 + IPPE_SQUARE`,raze:`101.10 / 495.53`,systemcore:`99.36 / 511.92`,recall:`177/177`,peakRss:`26.4 / 26.3`},{frames:`1920 × 1080`,detector:`AprilTag 3.4.5 + pose`,raze:`96.91 / 157.46`,systemcore:`94.29 / 155.15`,recall:`177/177`,peakRss:`51.3 / 52.1`},{frames:`3840 × 2160`,detector:`Eidos`,raze:`7.27 / 21.81`,systemcore:`6.45 / 21.39`,recall:`74/74`,peakRss:`38.9 / 39.5`},{frames:`3840 × 2160`,detector:`Eidos + pose`,raze:`7.36 / 23.43`,systemcore:`6.63 / 22.47`,recall:`74/74`,peakRss:`38.9 / 39.5`},{frames:`3840 × 2160`,detector:`NAPA v0.6.2 (no pose)`,raze:`7.95 / 30.18`,systemcore:`8.50 / 30.25`,recall:`74/74`,peakRss:`12.7 / 13.0`},{frames:`3840 × 2160`,detector:`OpenCV 5.0.0 + IPPE_SQUARE`,raze:`219.55 / 846.69`,systemcore:`208.34 / 801.01`,recall:`73/74`,peakRss:`94.0 / 94.2`},{frames:`3840 × 2160`,detector:`AprilTag 3.4.5 + pose`,raze:`386.89 / 649.85`,systemcore:`350.66 / 591.79`,recall:`74/74`,peakRss:`96.5 / 99.2`}],apriltagRows:[],workloadRows:[{workload:`Stereo BM (64 disp, b=9 · 1T)`,resolution:`320 × 240`,eidos:`6.12 / 6.14 ms (163.3 FPS)`,napa:`N/A`,opencv:`—`,notes:`73% valid disparity · 3.2 MiB active RSS`},{workload:`Stereo SGBM (64 disp, b=5 · 1T)`,resolution:`320 × 240`,eidos:`15.61 / 15.70 ms (64.1 FPS)`,napa:`N/A`,opencv:`—`,notes:`79% valid disparity · 3.4 MiB active RSS`},{workload:`Stereo BM (64 disp, b=9 · 1T)`,resolution:`640 × 360`,eidos:`21.12 / 21.23 ms (47.4 FPS)`,napa:`N/A`,opencv:`—`,notes:`85% valid disparity · 4.9 MiB active RSS`},{workload:`Stereo SGBM (64 disp, b=5 · 1T)`,resolution:`640 × 360`,eidos:`52.46 / 52.62 ms (19.1 FPS)`,napa:`N/A`,opencv:`—`,notes:`88% valid disparity · 4.9 MiB active RSS`},{workload:`Live 3D Mapping (SLAM · 1T)`,resolution:`640 × 400`,eidos:`2.35 / 2.86 ms (425.8 FPS)`,napa:`N/A`,opencv:`—`,notes:`94% tracking lock · 24.3 MiB active RSS`},{workload:`Live 3D Mapping (SLAM · 1T)`,resolution:`640 × 480`,eidos:`2.54 / 4.04 ms (393.5 FPS)`,napa:`N/A`,opencv:`—`,notes:`94% tracking lock · 28.2 MiB active RSS`},{workload:`eidos-ml MobileNetV1 INT8 (1T)`,resolution:`128 × 128`,eidos:`14.3 ms (70.0 FPS)`,napa:`N/A`,opencv:`—`,notes:`mobilenet_v1_0.25_128_quant.tflite (486 KiB) · 0 warm allocs`},{workload:`eidos-ml MobileNetV1 INT8 (4×4 NEON · Raze #2)`,resolution:`128 × 128`,eidos:`9.42 ms AVG (104.0 FPS)`,napa:`N/A`,opencv:`—`,notes:`Live Raze #2 · prep 92 µs, h2d 70 µs, invoke 9090 µs, d2h 1 µs, post 6 µs (< 1.9% non-invoke)`}]},{id:`x86-ref`,label:`x86_64 Workstation Reference (Ryzen 9 5900XT)`,shortLabel:`x86_64 Reference`,badge:`Verified · 3-Way 1T Comparison`,hostInfo:`x86_64 Linux · AMD Ryzen 9 5900XT 16-Core · 1T pinned 3-way comparison (Eidos vs NAPA v0.6.2 a9311ea vs OpenCV 4.13.0) on identical 4-tag frames (100% 4.0/4 recall)`,statusNote:`Verified 3-way apples-to-apples comparison on identical exported frames across Eidos, NAPA v0.6.2 (px=22 and px=16), and OpenCV 4.13.0. All latencies report AVG / P99 ms.`,highlights:[{resolution:`320 × 240 (QVGA · 1T)`,speedup:`1.33× vs NAPA-22 · 1.82× vs NAPA-16 · 19.7× vs OpenCV`,engines:[{label:`Eidos Tracked`,fpsText:`9,991.7 FPS (0.10 ms)`,pct:100,variant:`primary`},{label:`NAPA v0.6.2 px=22`,fpsText:`7,516.6 FPS (0.13 ms)`,pct:75.2,variant:`napa`},{label:`NAPA v0.6.2 px=16`,fpsText:`5,499.5 FPS (0.18 ms)`,pct:55,variant:`napa`},{label:`OpenCV 4.13`,fpsText:`508.1 FPS (1.97 ms)`,pct:5.1,variant:`opencv`}]},{resolution:`1280 × 800 (Raze Native · 1T)`,speedup:`1.26× Full vs NAPA-22 · 2.56× vs NAPA-16 · 18.8× vs OpenCV`,engines:[{label:`Eidos Full`,fpsText:`2,860.1 FPS (0.35 ms)`,pct:100,variant:`primary`},{label:`Eidos Tracked`,fpsText:`2,467.5 FPS (0.41 ms)`,pct:86.3,variant:`primary`},{label:`NAPA v0.6.2 px=22`,fpsText:`2,276.2 FPS (0.44 ms)`,pct:79.6,variant:`napa`},{label:`OpenCV 4.13`,fpsText:`152.0 FPS (6.58 ms)`,pct:5.3,variant:`opencv`}]},{resolution:`1920 × 1080 (1080p · 1T)`,speedup:`1.11× Full vs NAPA-22 · 2.62× vs NAPA-16 · 19.3× vs OpenCV`,engines:[{label:`Eidos Full`,fpsText:`1,791.9 FPS (0.56 ms)`,pct:100,variant:`primary`},{label:`Eidos Tracked`,fpsText:`1,629.1 FPS (0.61 ms)`,pct:90.9,variant:`primary`},{label:`NAPA v0.6.2 px=22`,fpsText:`1,619.2 FPS (0.62 ms)`,pct:90.4,variant:`napa`},{label:`OpenCV 4.13`,fpsText:`93.0 FPS (10.75 ms)`,pct:5.2,variant:`opencv`}]},{resolution:`3840 × 2160 (4K UHD · 1T)`,speedup:`1.29× vs NAPA-22 · 3.35× vs NAPA-16 · 32.9× vs OpenCV`,engines:[{label:`Eidos Tracked`,fpsText:`941.5 FPS (1.06 ms)`,pct:100,variant:`primary`},{label:`Eidos Full`,fpsText:`804.7 FPS (1.24 ms)`,pct:85.5,variant:`primary`},{label:`NAPA v0.6.2 px=22`,fpsText:`730.2 FPS (1.37 ms)`,pct:77.6,variant:`napa`},{label:`OpenCV 4.13`,fpsText:`28.6 FPS (34.98 ms)`,pct:3,variant:`opencv`}]}],apriltagRows:[{resolution:`320 × 240 (1T)`,eidosFull:`0.13 / 0.19 ms (7,620.2)`,eidosTracked:`0.10 / 0.13 ms (9,991.7)`,napa:`px=22: 0.13 / 0.20 ms (7,516.6) · px=16: 0.18 / 0.28 ms (5,499.5)`,opencv:`1.97 / 2.14 ms (508.1)`,speedup:`1.33× NAPA-22 · 19.7× OpenCV`,peakRss:`9.6 vs 193.9 MiB`},{resolution:`640 × 480 (1T)`,eidosFull:`0.19 / 0.26 ms (5,330.3)`,eidosTracked:`0.21 / 0.29 ms (4,785.3)`,napa:`px=22: 0.24 / 0.36 ms (4,249.7) · px=16: 0.38 / 0.58 ms (2,606.6)`,opencv:`4.23 / 4.68 ms (236.7)`,speedup:`1.25× NAPA-22 · 22.5× OpenCV`,peakRss:`27.4 vs 204.3 MiB`},{resolution:`1280 × 800 (1T)`,eidosFull:`0.35 / 0.42 ms (2,860.1)`,eidosTracked:`0.41 / 0.57 ms (2,467.5)`,napa:`px=22: 0.44 / 0.62 ms (2,276.2) · px=16: 0.90 / 1.33 ms (1,116.1)`,opencv:`6.58 / 7.13 ms (152.0)`,speedup:`1.26× NAPA-22 · 18.8× OpenCV`,peakRss:`71.7 vs 235.6 MiB`},{resolution:`1920 × 1080 (1T)`,eidosFull:`0.56 / 0.84 ms (1,791.9)`,eidosTracked:`0.61 / 0.98 ms (1,629.1)`,napa:`px=22: 0.62 / 0.84 ms (1,619.2) · px=16: 1.46 / 1.93 ms (684.1)`,opencv:`10.75 / 12.45 ms (93.0)`,speedup:`1.11× NAPA-22 · 19.3× OpenCV`,peakRss:`135.8 vs 267.4 MiB`},{resolution:`3840 × 2160 (1T)`,eidosFull:`1.24 / 1.88 ms (804.7)`,eidosTracked:`1.06 / 1.59 ms (941.5)`,napa:`px=22: 1.37 / 1.66 ms (730.2) · px=16: 3.56 / 4.43 ms (281.0)`,opencv:`34.98 / 38.24 ms (28.6)`,speedup:`1.29× NAPA-22 · 32.9× OpenCV`,peakRss:`201.7 vs 316.8 MiB`}],workloadRows:[{workload:`Tracked + 6-DOF IPPE Pose`,resolution:`1280 × 800`,eidos:`0.46 / 0.67 ms (2,164 FPS)`,napa:`— (2D quad only)`,opencv:`6.69 ms (149.5 FPS)`,notes:`100% pose lock · 14.5× faster than OpenCV`},{workload:`Tracked + 6-DOF IPPE Pose`,resolution:`3840 × 2160 (4K)`,eidos:`1.23 / 1.95 ms (812.8 FPS)`,napa:`— (2D quad only)`,opencv:`36.72 ms (27.2 FPS)`,notes:`100% pose lock · 29.9× faster than OpenCV`},{workload:`Stereo SGBM (64 disp, b=5)`,resolution:`320 × 240`,eidos:`7.14 / 8.30 ms (140.1 FPS)`,napa:`N/A (AprilTag only)`,opencv:`7.61 ms (131.4 FPS)`,notes:`79% valid disparity · 13.8 MiB RSS`},{workload:`Stereo SGBM (64 disp, b=5)`,resolution:`640 × 480`,eidos:`33.03 / 38.18 ms (30.3 FPS)`,napa:`N/A (AprilTag only)`,opencv:`34.54 ms (28.9 FPS)`,notes:`88% valid disparity · 14.0 MiB RSS`},{workload:`Live 3D Mapping (SLAM)`,resolution:`640 × 400`,eidos:`1.47 / 1.80 ms (682.6 FPS)`,napa:`N/A`,opencv:`—`,notes:`28.7 MiB steady RSS`},{workload:`Live 3D Mapping (SLAM)`,resolution:`640 × 480`,eidos:`1.47 / 1.97 ms (678.5 FPS)`,napa:`N/A`,opencv:`—`,notes:`33.2 MiB steady RSS`}]}],p={title:`NAPA Official Corpus Verification (Eidos vs NAPA-22 & NAPA-16)`,badge:`Corpus d6370937 · seed=2468`,corpusInfo:`NAPA official deterministic benchmark corpus (commit d6370937, seed=2468) — Main 600 frames / Stress 120 frames / Range 360 frames (down to 12 px tags)`,summaryNote:`On NAPA's own official corpus (d6370937, seed=2468), Eidos beats NAPA-22 on AVG (0.476 vs 0.479 ms), P50 (0.243 vs 0.288 ms), and P95 (1.761 vs 1.940 ms) while delivering 16% tighter P95 corner accuracy (0.067 vs 0.080 px). On the 360-frame Range sweep down to 12 px, Eidos achieves 360/360 (100%) recall faster than NAPA-16 (0.081 vs 0.083 ms) with 0 wrong IDs.`,rows:[{split:`Main (600 frames)`,metric:`Mean Frame Latency (AVG)`,eidos:`0.476 ms`,napa:`0.479 ms (NAPA-22)`,delta:`Eidos faster (-0.6%)`},{split:`Main (600 frames)`,metric:`Median Latency (P50)`,eidos:`0.243 ms`,napa:`0.288 ms (NAPA-22)`,delta:`Eidos 15.6% faster`},{split:`Main (600 frames)`,metric:`Tail Latency (P95)`,eidos:`1.761 ms`,napa:`1.940 ms (NAPA-22)`,delta:`Eidos 9.2% tighter tail`},{split:`Main (600 frames)`,metric:`Sub-Pixel Corner Error (P95)`,eidos:`0.067 px`,napa:`0.080 px (NAPA-22)`,delta:`16% tighter accuracy`},{split:`Stress (120 frames)`,metric:`Adversarial Clutter / Obliquity Integrity`,eidos:`0 wrong IDs`,napa:`NAPA-22 baseline`,delta:`0 false decodes across stress suite`},{split:`Range (360 frames · ≥12 px)`,metric:`Small-Tag Recall (down to 12 px)`,eidos:`360/360 (100%)`,napa:`NAPA-16 baseline`,delta:`100% recall · 0 wrong IDs`},{split:`Range (360 frames · ≥12 px)`,metric:`Small-Tag Detection Latency (AVG)`,eidos:`0.081 ms`,napa:`0.083 ms (NAPA-16)`,delta:`Faster than NAPA-16 · 0 wrong IDs`}]},m={title:`Live Prometheus Raze #2 — 104.0 FPS (9.42 ms AVG) 4×4 NEON MobileNetV1`,badge:`Verified · Live Raze #2 ARM64 NEON`,hostInfo:`Prometheus Raze #2 bare-metal ARM64 NEON · 4×4 NEON MobileNetV1 INT8 sustained streaming · Zero warm-path heap allocations`,summaryNote:`Stage-level microsecond instrumentation on live Prometheus Raze #2 proves 104.0 FPS sustained (9.42 ms AVG) with total non-invoke overhead of only 169 µs (prep 92 µs + h2d 70 µs + d2h 1 µs + post 6 µs = 1.79%, strictly < 1.9% of total frame time).`,fpsText:`104.0 FPS`,avgMsText:`9.42 ms AVG`,nonInvokeOverheadText:`169 µs (< 1.9%)`,stages:[{stage:`prep`,role:`Preprocess: NEON resize, crop & INT8 tensor packing`,latencyUs:`92 µs`,sharePct:`0.98%`,barPct:1,variant:`napa`},{stage:`h2d`,role:`Input buffer staging into inference runtime arena`,latencyUs:`70 µs`,sharePct:`0.74%`,barPct:.8,variant:`napa`},{stage:`invoke`,role:`4×4 ARM64 NEON MobileNetV1 INT8 convolution & depthwise execute`,latencyUs:`9,090 µs`,sharePct:`96.50%`,barPct:100,variant:`primary`},{stage:`d2h`,role:`Output tensor readback (zero-copy mapped slab)`,latencyUs:`1 µs`,sharePct:`0.01%`,barPct:.2,variant:`opencv`},{stage:`post`,role:`Top-K decode, confidence threshold & output packet emit`,latencyUs:`6 µs`,sharePct:`0.06%`,barPct:.4,variant:`opencv`}]},h={title:`Live Prometheus Raze #1 — 5 Concurrent Pipelines (Wave 7 · dev.1426+6da9067d)`,badge:`Live Hardware · All 5 Pipelines >123 Hz`,hostInfo:`Prometheus Raze #1 live bench (dev.1416-f0df7204 → dev.1426-6da9067d; Eidos Wave 7 6dde9863, Orion cd143515, Styx 8f5e7ec2, Daedalus 5ea88bfc). All 5 vision pipelines running concurrently at 53.45 °C SoC with 16-LED graph playback & saved fisheye calibration.`,summaryNote:`With all 5 vision pipelines executing concurrently on a single Raze #1 board, every pipeline sustains >123 Hz: depth-live jumps 7.9× in throughput (15.8 Hz → 123.9–124.7 Hz, latency -86% to -91%) and mapping-3d-live cuts end-to-end latency 4.17× (87.9 ms → 21.1 ms).`,rows:[{pipeline:`depth-live`,before:`15.8 Hz (198.7 ms)`,after:`123.9–124.7 Hz (16.8–27.2 ms)`,speedup:`7.9× Hz · -86% to -91% latency`,breakdown:`Mono Plane-Sweep 360.4 µs p50`},{pipeline:`apriltag-live`,before:`116.2 Hz (27.4 ms)`,after:`122.9–135.9 Hz (16.7–23.1 ms)`,speedup:`1.17× Hz · -39% latency`,breakdown:`Pyramid 122.9 µs · Quad 213.0 µs · Decode 61.4 µs · Pose 15.4 µs`},{pipeline:`features-live`,before:`117.8 Hz (45.6 ms)`,after:`132.7–134.9 Hz (26.6 ms)`,speedup:`1.15× Hz · -42% latency`,breakdown:`Feature Detect 360.4 µs · Feature Track 1.18 ms`},{pipeline:`localization-live`,before:`132.4 Hz (30.6 ms)`,after:`123.0–135.6 Hz (18.7–19.8 ms)`,speedup:`-39% latency`,breakdown:`Multi-Source Pose Fusion 26.6 µs`},{pipeline:`mapping-3d-live`,before:`107.8 Hz (87.9 ms)`,after:`123.4–123.8 Hz (21.1 ms)`,speedup:`4.17× lower latency`,breakdown:`VO 147.5 µs · Map Update 36.9 µs · SoC 53.45 °C`}]},g={title:`Wave 7 Vision Engine & Full-Stack Runtime Speedups`,badge:`Verified · Eidos 6dde9863 + Full Stack`,hostInfo:`Host (RAYON_NUM_THREADS=4), AArch64 op-icount (220/220 pass), and end-to-end runtime benchmarks across Eidos, HeliOS, Orion, Styx, Daedalus, PDLib, and Atlas.`,rows:[{layer:`Eidos Depth`,workload:`LIVE 240×150 / 320×200 Mono Depth (4T)`,before:`82.0 / 48.5 FPS`,after:`128.5 / 71.6 FPS`,delta:`1.57× / 1.48× FPS`},{layer:`Eidos TSDF`,workload:`320×200 full_mc + Compact8 RAM`,before:`201.90 ms · 426.8 MB RSS`,after:`74.25 ms · 289.2 MB RSS (33.69 MB TSDF)`,delta:`2.72× faster · -137.6 MB RSS · 3.59× less TSDF RAM`},{layer:`Eidos Features`,workload:`ORB 500 / 2000 (1280×800), KNN2, CornerSubPix 11×11`,before:`10.37 / 14.80 ms · 2.371 ms · 3.799 ms`,after:`6.04 / 7.42 ms · 0.690 ms · 0.734 ms`,delta:`1.72×–1.99× ORB · 3.44×–4.38× KNN2 · 5.18× SubPix`},{layer:`Eidos 3D Replay`,workload:`drive2/p1 3 cm multi-cam (opt5 → opt7)`,before:`89.98 s wall · 67.4 ms mesh · 1,219.9 MB RSS`,after:`81.35 s wall · 34.5 ms mesh · 1,023.9 MB RSS`,delta:`1.95× mesh · -196.0 MB RSS · 3.80 mm median |z|`},{layer:`Eidos AArch64`,workload:`op-icount (220/220 pass)`,before:`Wave 5 baseline`,after:`tag_pose -70.09% · catalog_step -69.88%`,delta:`LK -16.08% · graph_tick -15.99%`},{layer:`Orion (cd143515)`,workload:`TCP 64K · WS masked 160K · Unix burst · action_list`,before:`1,338 MB/s TCP · 1,344 MB/s WS`,after:`2,200 MB/s TCP · 2,304 MB/s WS`,delta:`+64.4% TCP · +71.4% WS · 3.03× Unix · +39% action_list`},{layer:`Styx (8f5e7ec2)`,workload:`NV12 1280×800 JPEG · Orion preview · wake→latest`,before:`1.42 ms JPEG baseline`,after:`0.843 ms JPEG · 1.81× preview`,delta:`1.68× JPEG · -67% preview P99 · -29.9% wake P99`},{layer:`Daedalus (5ea88bfc)`,workload:`TopicSlot · inspect telemetry · plan(inspect=true)`,before:`51.9 µs inspect · 246.3 µs plan`,after:`68 ns/pair (0 alloc) · 43.0 µs · 40.1 µs plan`,delta:`6.1× faster plan (-99% allocs)`},{layer:`HeliOS (7f8957e5)`,workload:`feed_after_json · decl_decode · topic_format`,before:`Pre-Wave 7 baseline`,after:`15.9 ns decl_decode · 0.5 ns topic_format`,delta:`-23.9% feed JSON · 30.5× decl · 113× topic_format`},{layer:`PDLib (213e9c76)`,workload:`ingest_detections_4tags · ffi_refresh_all_4`,before:`C ABI 1.1 baseline`,after:`0 B allocs · 52 ns FFI refresh`,delta:`2.64× ingest · 3.90× FFI refresh · live SimCamera`},{layer:`Atlas Desktop`,workload:`Bridge RPC snapshot · idle background timers & rAF`,before:`4.90 ms avg / 6.90 ms P95 · 23 unguarded timers`,after:`4.01 ms avg / 5.99 ms P95 · 0 unguarded timers`,delta:`-18.1% RPC avg · 0 idle 3D rAF · 60.0 FPS Field/Studio`}]};function _(e){return`<div class="pd-widget-host" data-widget="${e}"></div>`}function v(e){let t=[];return e.querySelectorAll(`[data-widget]`).forEach(e=>{let n=e.dataset.widget;n===`led-rings-showcase`?t.push(w(e)):n===`cv-filters-demo`?O(e):n===`cv-color-morph-demo`?N(e):n===`benchmarks-switcher`&&F(e)}),()=>{for(let e of t)e()}}var y=(e,t)=>[Math.round(Math.max(0,Math.min(255,e[0]*t))),Math.round(Math.max(0,Math.min(255,e[1]*t))),Math.round(Math.max(0,Math.min(255,e[2]*t)))],b=(e,t,n)=>[Math.round(e[0]+(t[0]-e[0])*n),Math.round(e[1]+(t[1]-e[1])*n),Math.round(e[2]+(t[2]-e[2])*n)],x=[255,224,178],S=[{id:`idle`,label:`idle`,desc:`Off — ready or yielded to app/LED Studio`,render:()=>[22,26,34]},{id:`waiting`,label:`waiting`,desc:`Warm white slow breath (awaiting host / flash)`,render:e=>y(x,.14+.72*(.5+.5*Math.sin(e*2.2)))},{id:`connected`,label:`connected`,desc:`Warm white smooth fade-up (host session active)`,render:e=>{let t=e*.45%1;return y(x,.25+.7*(t<.55?t/.55:1-(t-.55)*.35))}},{id:`receiving`,label:`receiving`,desc:`Blue blink (streaming image over USB/Orion)`,render:e=>Math.floor(e*3.5)%2==0?[59,130,246]:[18,36,72]},{id:`writing`,label:`writing`,desc:`Green progress bar filling over dim green`,render:(e,t,n)=>t<Math.floor(e*.35%1*(n+1))?[16,215,130]:[12,54,38]},{id:`verifying`,label:`verifying`,desc:`Yellow chase (SHA-256 block verification)`,render:(e,t,n)=>{let r=(Math.floor(e*14)%n-t+n)%n;return r===0?[250,204,21]:r<4?y([250,204,21],1-r*.24):[45,38,14]}},{id:`backing_up`,label:`backing_up`,desc:`Teal progress bar (/data backup snapshot)`,render:(e,t,n)=>t<Math.floor(e*.32%1*(n+1))?[20,184,166]:[14,48,48]},{id:`erasing`,label:`erasing`,desc:`Amber comet (clearing partition / slot)`,render:(e,t,n)=>{let r=(Math.floor(e*12)%n-t+n)%n;return r<5?y([245,158,11],(1-r/5)**1.4):[34,24,14]}},{id:`done`,label:`done`,desc:`Solid green (held 5 s on completion)`,render:()=>[16,195,125]},{id:`locate`,label:`locate`,desc:`Fast white 250 ms blink (physical board find)`,render:e=>Math.floor(e*4)%2==0?[255,255,255]:[26,30,38]},{id:`link_lost`,label:`link_lost`,desc:`Red slow breath (Orion/host link dropped)`,render:e=>y([229,72,77],.12+.85*(.5+.5*Math.sin(e*2.5)))},{id:`failed`,label:`failed`,desc:`Fast red 250 ms blink (general fault)`,render:e=>Math.floor(e*4)%2==0?[239,68,68]:[40,16,18]},{id:`write_failed`,label:`write_failed`,desc:`Red stuck bar (eMMC/storage write fault)`,render:(e,t,n)=>t<Math.floor(n*.62)?[229,57,53]:[48,16,18]},{id:`verify_mismatch`,label:`verify_mismatch`,desc:`Red / violet cross-fade (digest mismatch)`,render:e=>b([239,68,68],[168,85,247],.5+.5*Math.sin(e*3.8))},{id:`image_refused`,label:`image_refused`,desc:`Solid orange (untrusted signature or wrong board)`,render:()=>[249,115,22]}];function C(e){let t=``;for(let e=0;e<16;e++){let n=-Math.PI/2+e/16*Math.PI*2,r=(42+Math.cos(n)*31).toFixed(2),i=(42+Math.sin(n)*31).toFixed(2);t+=`<circle class="led-px" data-led-i="${e}" cx="${r}" cy="${i}" r="3.8" fill="#1e2430" />`}return`<svg class="led-ring-svg" viewBox="0 0 84 84" data-led-ring="${e}" aria-hidden="true">
    <circle cx="42" cy="42" r="37" fill="#0b0e13" stroke="var(--border)" stroke-width="1.2" />
    <circle cx="42" cy="42" r="22" fill="var(--inset)" stroke="var(--hairline)" stroke-width="1" />
    <circle cx="42" cy="42" r="9" fill="#0a0c10" stroke="var(--border)" stroke-width="1" />
    ${t}
  </svg>`}function w(e){e.innerHTML=`
    <div class="led-grid" data-led-showcase>
      ${S.map(e=>`
        <div class="led-card" data-led-state="${e.id}">
          ${C(e.id)}
          <div class="led-name">${e.label}</div>
          <div class="led-desc">${e.desc}</div>
        </div>`).join(``)}
    </div>
    <div class="led-priority-stack" aria-label="5-layer LED ring priority stack">
      <div class="led-prio-item"><div class="led-prio-rank">LAYER 1 (LOWEST)</div><div class="led-prio-name">idle</div><div class="led-prio-note">Ring off when nothing claims it</div></div>
      <div class="led-prio-item"><div class="led-prio-rank">LAYER 2</div><div class="led-prio-name">app / Studio</div><div class="led-prio-note">LED Studio &amp; PDLib robot animations</div></div>
      <div class="led-prio-item"><div class="led-prio-rank">LAYER 3</div><div class="led-prio-name">state</div><div class="led-prio-note">Flashing, verify, link_lost &amp; faults</div></div>
      <div class="led-prio-item"><div class="led-prio-rank">LAYER 4</div><div class="led-prio-name">lamp</div><div class="led-prio-note">Camera illumination override</div></div>
      <div class="led-prio-item top"><div class="led-prio-rank">LAYER 5 (TOP)</div><div class="led-prio-name">locate</div><div class="led-prio-note">Always wins for physical board find</div></div>
    </div>`;let t=new Map;for(let n of S){let r=e.querySelector(`[data-led-ring="${n.id}"]`);r&&t.set(n.id,Array.from(r.querySelectorAll(`.led-px`)))}let n=0,r=0,i=performance.now(),a=e=>{if(n=requestAnimationFrame(a),e-r<40)return;r=e;let o=(e-i)/1e3;for(let e of S){let n=t.get(e.id);if(n)for(let t=0;t<n.length;t++){let[r,i,a]=e.render(o,t,n.length),s=`rgb(${r},${i},${a})`;n[t].setAttribute(`fill`,s)}}};return n=requestAnimationFrame(a),()=>cancelAnimationFrame(n)}var T=[{id:`raw`,label:`Raw Frame`,node:`styx.source`,us:0,paramLabel:`Sensor Noise`,min:0,max:32,def:14,explain:`Synthetic 1280×800 global-shutter preview featuring an AprilTag 36h11 fiducial, orange game piece, and slight barrel lens distortion + sensor noise.`},{id:`gaussian`,label:`Gaussian Blur`,node:`eidos:filter.gaussian`,us:180,paramLabel:`Kernel Radius`,min:1,max:4,def:2,explain:`Separable 2D Gaussian smoothing suppresses high-frequency sensor grain before edge or threshold stages without shifting tag centers.`},{id:`median`,label:`Median Denoise`,node:`eidos:filter.median`,us:340,paramLabel:`Window Size`,min:1,max:2,def:1,explain:`Non-linear rank filter eliminates salt-and-pepper hot pixels while keeping sharp fiducial edges crisp.`},{id:`sobel`,label:`Sobel Gradient`,node:`eidos:filter.sobel`,us:220,paramLabel:`Gain`,min:1,max:4,def:2,explain:`Computes directional X/Y intensity derivatives |∇I| to highlight high-contrast tag borders and field geometry.`},{id:`canny`,label:`Canny Edges`,node:`eidos:filter.canny`,us:390,paramLabel:`Threshold`,min:30,max:140,def:75,explain:`Non-maximum suppression + hysteresis extracts clean 1-pixel binary contours ready for quad or shape detection.`},{id:`pyramid`,label:`Pyramid Downscale`,node:`eidos:filter.pyramid_down`,us:95,paramLabel:`Decimation`,min:2,max:6,def:3,explain:`2×–4× area decimation slashes downstream CPU time by 4×–16× while preserving large fiducial quads.`},{id:`undistort`,label:`Undistort`,node:`eidos:calib.undistort`,us:410,paramLabel:`k1 Correction`,min:10,max:45,def:28,explain:`Applies intrinsic radial/tangential calibration (k1, k2, p1, p2) to straighten curved wide-angle barrel edges back into true straight lines.`}];function E(e,t,n,r){let i=document.createElement(`canvas`);i.width=e,i.height=t;let a=i.getContext(`2d`);a.fillStyle=`#1c222d`,a.fillRect(0,0,e,t),a.strokeStyle=`#334155`,a.lineWidth=2;for(let n=20;n<e;n+=40)a.beginPath(),a.moveTo(n,0),a.lineTo(n,t),a.stroke();a.strokeStyle=`#e5484d`,a.lineWidth=4,a.beginPath(),a.moveTo(0,t-22),a.lineTo(e,t-22),a.stroke(),a.fillStyle=`#f8fafc`,a.fillRect(28,26,112,112),a.fillStyle=`#090b0f`,a.fillRect(36,34,96,96);let o=[[1,0,1,1,0,1],[0,1,1,0,1,0],[1,1,0,1,1,0],[0,0,1,0,0,1],[1,0,1,1,0,1],[0,1,0,1,1,0]];a.fillStyle=`#f8fafc`;for(let e=0;e<6;e++)for(let t=0;t<6;t++)o[e][t]&&a.fillRect(36+(t+1)*12,34+(e+1)*12,12,12);a.beginPath(),a.arc(212,96,34,0,Math.PI*2),a.fillStyle=`#f97316`,a.fill(),a.beginPath(),a.arc(212,96,17,0,Math.PI*2),a.fillStyle=`#1c222d`,a.fill();let s=a.getImageData(0,0,e,t),c=new ImageData(e,t),l=e/2,u=t/2,d=l*l+u*u,f=1337,p=()=>(f=f*1664525+0x3c6ef35f>>>0,(f&65535)/65535);for(let i=0;i<t;i++)for(let a=0;a<e;a++){let o=a-l,f=i-u,m=1+r*((o*o+f*f)/d),h=Math.round(l+o*m),g=Math.round(u+f*m),_=(i*e+a)*4;if(h>=0&&h<e&&g>=0&&g<t){let t=(g*e+h)*4,r=(p()-.5)*2*n,i=p()>.994?140:p()<.005?-140:0;c.data[_]=Math.max(0,Math.min(255,s.data[t]+r+i)),c.data[_+1]=Math.max(0,Math.min(255,s.data[t+1]+r+i)),c.data[_+2]=Math.max(0,Math.min(255,s.data[t+2]+r+i)),c.data[_+3]=255}else c.data[_]=10,c.data[_+1]=13,c.data[_+2]=18,c.data[_+3]=255}return c}function D(e,t,n){let{width:r,height:i,data:a}=e,o=new ImageData(r,i),s=o.data;if(t===`raw`)return s.set(a),o;if(t===`gaussian`){let e=Math.max(1,Math.min(4,Math.round(n))),t=new Uint8ClampedArray(a.length);for(let n=0;n<i;n++)for(let i=0;i<r;i++){let o=0,s=0,c=0,l=0;for(let t=-e;t<=e;t++){let u=Math.max(0,Math.min(r-1,i+t)),d=e+1-Math.abs(t),f=(n*r+u)*4;o+=a[f]*d,s+=a[f+1]*d,c+=a[f+2]*d,l+=d}let u=(n*r+i)*4;t[u]=o/l,t[u+1]=s/l,t[u+2]=c/l,t[u+3]=255}for(let n=0;n<i;n++)for(let a=0;a<r;a++){let o=0,c=0,l=0,u=0;for(let s=-e;s<=e;s++){let d=Math.max(0,Math.min(i-1,n+s)),f=e+1-Math.abs(s),p=(d*r+a)*4;o+=t[p]*f,c+=t[p+1]*f,l+=t[p+2]*f,u+=f}let d=(n*r+a)*4;s[d]=o/u,s[d+1]=c/u,s[d+2]=l/u,s[d+3]=255}return o}if(t===`median`){let e=Math.max(1,Math.min(2,Math.round(n))),t=[],c=[],l=[];for(let n=0;n<i;n++)for(let o=0;o<r;o++){t.length=0,c.length=0,l.length=0;for(let s=-e;s<=e;s++){let u=Math.max(0,Math.min(i-1,n+s));for(let n=-e;n<=e;n++){let e=Math.max(0,Math.min(r-1,o+n)),i=(u*r+e)*4;t.push(a[i]),c.push(a[i+1]),l.push(a[i+2])}}t.sort((e,t)=>e-t),c.sort((e,t)=>e-t),l.sort((e,t)=>e-t);let u=t.length>>1,d=(n*r+o)*4;s[d]=t[u],s[d+1]=c[u],s[d+2]=l[u],s[d+3]=255}return o}if(t===`sobel`||t===`canny`){let e=new Float32Array(r*i);for(let t=0;t<r*i;t++)e[t]=.299*a[t*4]+.587*a[t*4+1]+.114*a[t*4+2];for(let a=1;a<i-1;a++)for(let i=1;i<r-1;i++){let o=-e[(a-1)*r+(i-1)]+e[(a-1)*r+(i+1)]-2*e[a*r+(i-1)]+2*e[a*r+(i+1)]-e[(a+1)*r+(i-1)]+e[(a+1)*r+(i+1)],c=-e[(a-1)*r+(i-1)]-2*e[(a-1)*r+i]-e[(a-1)*r+(i+1)]+e[(a+1)*r+(i-1)]+2*e[(a+1)*r+i]+e[(a+1)*r+(i+1)],l=Math.hypot(o,c),u=(a*r+i)*4;if(t===`sobel`){let e=Math.min(255,.45*n*l);s[u]=e,s[u+1]=e*.92,s[u+2]=e*.96,s[u+3]=255}else{let e=l>n*2.1;s[u]=e?229:11,s[u+1]=e?72:14,s[u+2]=e?77:19,s[u+3]=255}}return o}if(t===`pyramid`){let e=Math.max(2,Math.min(6,Math.round(n)));for(let t=0;t<i;t+=e)for(let n=0;n<r;n+=e){let o=0,c=0,l=0,u=0;for(let s=0;s<e&&t+s<i;s++)for(let i=0;i<e&&n+i<r;i++){let e=((t+s)*r+(n+i))*4;o+=a[e],c+=a[e+1],l+=a[e+2],u++}o/=u,c/=u,l/=u;for(let a=0;a<e&&t+a<i;a++)for(let i=0;i<e&&n+i<r;i++){let e=((t+a)*r+(n+i))*4;s[e]=o,s[e+1]=c,s[e+2]=l,s[e+3]=255}}return o}let c=-(n/100),l=r/2,u=i/2,d=l*l+u*u;for(let e=0;e<i;e++)for(let t=0;t<r;t++){let n=t-l,o=e-u,f=1+c*((n*n+o*o)/d),p=Math.round(l+n*f),m=Math.round(u+o*f),h=(e*r+t)*4;if(p>=0&&p<r&&m>=0&&m<i){let e=(m*r+p)*4;s[h]=a[e],s[h+1]=a[e+1],s[h+2]=a[e+2],s[h+3]=255}else s[h]=10,s[h+1]=13,s[h+2]=18,s[h+3]=255}return o}function O(e){let t=`gaussian`,n=2;e.innerHTML=`
    <div class="cv-lab" data-cv-lab="filters">
      <div class="cv-lab-bar">
        ${T.map(e=>`<button type="button" class="cv-op-btn${e.id===t?` active`:``}" data-cv-op="${e.id}">${e.label}</button>`).join(``)}
      </div>
      <div class="cv-lab-body">
        <div class="cv-pane">
          <div class="cv-pane-head"><span>INPUT · Raw Global-Shutter Frame</span><span>280×180</span></div>
          <canvas class="cv-canvas" data-cv-in width="280" height="180"></canvas>
        </div>
        <div class="cv-pane">
          <div class="cv-pane-head"><span data-cv-out-title>OUTPUT · Gaussian Blur</span><span data-cv-node>eidos:filter.gaussian</span></div>
          <canvas class="cv-canvas" data-cv-out width="280" height="180"></canvas>
        </div>
      </div>
      <div class="cv-lab-controls">
        <label class="cv-slider-grp">
          <span data-cv-param-lbl>Kernel Radius</span>
          <input type="range" data-cv-slider min="1" max="4" step="1" value="2" />
          <strong data-cv-param-val>2</strong>
        </label>
        <span class="cv-stat" data-cv-stat>~180 µs on Raze</span>
        <div class="cv-explain" data-cv-explain></div>
      </div>
    </div>`;let r=e.querySelector(`[data-cv-in]`),i=e.querySelector(`[data-cv-out]`),a=r.getContext(`2d`),o=i.getContext(`2d`),s=e.querySelector(`[data-cv-slider]`),c=e.querySelector(`[data-cv-param-lbl]`),l=e.querySelector(`[data-cv-param-val]`),u=e.querySelector(`[data-cv-out-title]`),d=e.querySelector(`[data-cv-node]`),f=e.querySelector(`[data-cv-stat]`),p=e.querySelector(`[data-cv-explain]`),m=E(280,180,14,.28),h=()=>{let e=T.find(e=>e.id===t),r=t===`raw`?E(280,180,n,.28):m;a.putImageData(r,0,0);let i=D(r,t,n);o.putImageData(i,0,0),u.textContent=`OUTPUT · ${e.label}`,d.textContent=e.node,c.textContent=e.paramLabel,l.textContent=String(n),f.textContent=e.us===0?`0 µs (passthrough)`:`~${e.us} µs on Raze`,p.textContent=e.explain};e.addEventListener(`click`,r=>{let i=r.target?.closest(`[data-cv-op]`);if(!i)return;t=i.dataset.cvOp;let a=T.find(e=>e.id===t);n=a.def,s.min=String(a.min),s.max=String(a.max),s.value=String(a.def),e.querySelectorAll(`[data-cv-op]`).forEach(e=>e.classList.toggle(`active`,e===i)),h()}),s.addEventListener(`input`,()=>{n=Number(s.value),h()}),h()}var k=[{id:`source`,label:`Source Frame`,node:`styx.source`,explain:`FRC field scene with two orange game pieces, reflective glare pinholes, blue alliance bumper clutter, and random bright speckles.`},{id:`hsv`,label:`HSV Color Mask`,node:`eidos:color.hsv_threshold`,explain:`Isolates pixels within the target Hue/Saturation/Value band — drops blue clutter immediately, leaving target shapes plus tiny speckles and glare holes.`},{id:`otsu`,label:`Otsu Threshold`,node:`eidos:threshold.otsu`,explain:`Automatic grayscale luminance thresholding separates bright foreground objects from dark carpet without manual lighting constants.`},{id:`erode`,label:`Erode`,node:`eidos:morph.erode`,explain:`Shrinks white foreground regions by the structuring radius — deletes isolated speckle noise, slightly thinning true targets.`},{id:`dilate`,label:`Dilate`,node:`eidos:morph.dilate`,explain:`Expands white foreground regions — closes tiny internal glare pinholes and bridges split target fragments.`},{id:`open`,label:`Morph Open`,node:`eidos:morph.open`,explain:`Erode → Dilate cleanly wipes away background salt noise while restoring the true game piece area.`},{id:`close`,label:`Morph Close`,node:`eidos:morph.close`,explain:`Dilate → Erode seals internal specular glare holes inside the game piece before contour fitting.`},{id:`contours`,label:`Contours & Centroids`,node:`eidos:contours.extract`,explain:`Connected-component extraction filters blobs by area, fits bounding boxes, and outputs target centroids (cx, cy) & yaw angles for robot aiming.`}];function A(e,t){let n=document.createElement(`canvas`);n.width=e,n.height=t;let r=n.getContext(`2d`);r.fillStyle=`#181d26`,r.fillRect(0,0,e,t),r.fillStyle=`#2563eb`,r.fillRect(14,18,86,30),r.fillStyle=`#64748b`,r.fillRect(184,14,78,22);let i=(e,t,n)=>{r.beginPath(),r.arc(e,t,n,0,Math.PI*2),r.fillStyle=`#f97316`,r.fill(),r.beginPath(),r.arc(e,t,n*.42,0,Math.PI*2),r.fillStyle=`#181d26`,r.fill(),r.fillStyle=`#1e293b`,r.fillRect(e-n*.68,t-3,3,3),r.fillRect(e+n*.55,t+4,3,3)};i(88,114,34),i(204,108,26),r.fillStyle=`#fb923c`;for(let[e,t]of[[28,82],[148,48],[156,152],[254,62],[42,162],[248,156],[132,92]])r.fillRect(e,t,2,2);return r.getImageData(0,0,e,t)}function j(e,t,n){let r=e/255,i=t/255,a=n/255,o=Math.max(r,i,a),s=o-Math.min(r,i,a),c=0;s>0&&(c=o===r?60*((i-a)/s%6):o===i?60*((a-r)/s+2):60*((r-i)/s+4),c<0&&(c+=360));let l=o===0?0:s/o;return[c,l,o]}function M(e,t,n,r,i){let a=new Uint8Array(t*n);for(let o=0;o<n;o++)for(let s=0;s<t;s++){let c=+!i;e:for(let a=-r;a<=r;a++){let l=o+a;if(!(l<0||l>=n))for(let n=-r;n<=r;n++){let r=s+n;if(r<0||r>=t)continue;let a=e[l*t+r];if(i&&a===1){c=1;break e}if(!i&&a===0){c=0;break e}}}a[o*t+s]=c}return a}function N(e){let t=`contours`,n=24,r=2;e.innerHTML=`
    <div class="cv-lab" data-cv-lab="color-morph">
      <div class="cv-lab-bar">
        ${k.map(e=>`<button type="button" class="cv-op-btn${e.id===t?` active`:``}" data-cm-op="${e.id}">${e.label}</button>`).join(``)}
      </div>
      <div class="cv-lab-body">
        <div class="cv-pane">
          <div class="cv-pane-head"><span>INPUT · FRC Field Scene</span><span>280×180</span></div>
          <canvas class="cv-canvas" data-cm-in width="280" height="180"></canvas>
        </div>
        <div class="cv-pane">
          <div class="cv-pane-head"><span data-cm-out-title>OUTPUT · Contours &amp; Centroids</span><span data-cm-node>eidos:contours.extract</span></div>
          <canvas class="cv-canvas" data-cm-out width="280" height="180"></canvas>
        </div>
      </div>
      <div class="cv-lab-controls">
        <label class="cv-slider-grp">
          <span>Target Hue (°)</span>
          <input type="range" data-cm-hue min="0" max="240" step="2" value="${n}" />
          <strong data-cm-hue-val>${n}°</strong>
        </label>
        <label class="cv-slider-grp">
          <span>Morph Radius</span>
          <input type="range" data-cm-rad min="1" max="3" step="1" value="${r}" />
          <strong data-cm-rad-val>${r} px</strong>
        </label>
        <span class="cv-stat" data-cm-stat>2 blobs detected</span>
        <div class="cv-explain" data-cm-explain></div>
      </div>
    </div>`;let i=e.querySelector(`[data-cm-in]`),a=e.querySelector(`[data-cm-out]`),o=i.getContext(`2d`),s=a.getContext(`2d`),c=e.querySelector(`[data-cm-hue]`),l=e.querySelector(`[data-cm-rad]`),u=e.querySelector(`[data-cm-hue-val]`),d=e.querySelector(`[data-cm-rad-val]`),f=e.querySelector(`[data-cm-out-title]`),p=e.querySelector(`[data-cm-node]`),m=e.querySelector(`[data-cm-stat]`),h=e.querySelector(`[data-cm-explain]`),g=A(280,180);o.putImageData(g,0,0);let _=()=>{let e=k.find(e=>e.id===t);if(f.textContent=`OUTPUT · ${e.label}`,p.textContent=e.node,u.textContent=`${n}°`,d.textContent=`${r} px`,h.textContent=e.explain,t===`source`){s.putImageData(g,0,0),m.textContent=`RGB passthrough`;return}let i=new Uint8Array(50400);if(t===`otsu`)for(let e=0;e<50400;e++){let t=.299*g.data[e*4]+.587*g.data[e*4+1]+.114*g.data[e*4+2];i[e]=+(t>96)}else for(let e=0;e<50400;e++){let[t,r,a]=j(g.data[e*4],g.data[e*4+1],g.data[e*4+2]),o=Math.min(Math.abs(t-n),360-Math.abs(t-n));i[e]=+(o<=22&&r>=.45&&a>=.45)}if(t===`erode`?i=M(i,280,180,r,!1):t===`dilate`?i=M(i,280,180,r,!0):t===`open`?i=M(M(i,280,180,r,!1),280,180,r,!0):t===`close`?i=M(M(i,280,180,r,!0),280,180,r,!1):t===`contours`&&(i=M(M(i,280,180,r,!1),280,180,r,!0),i=M(M(i,280,180,r,!0),280,180,r,!1)),t===`contours`){s.putImageData(g,0,0);let e=new Uint8Array(50400),t=0,n=new Int32Array(50400);for(let r=0;r<180;r++)for(let a=0;a<280;a++){let o=r*280+a;if(!i[o]||e[o])continue;let c=0,l=0;n[l++]=o,e[o]=1;let u=a,d=a,f=r,p=r,m=0,h=0,g=0;for(;c<l;){let t=n[c++],r=t%280,a=(t-r)/280;g++,m+=r,h+=a,r<u&&(u=r),r>d&&(d=r),a<f&&(f=a),a>p&&(p=a),r>0&&i[t-1]&&!e[t-1]&&(e[t-1]=1,n[l++]=t-1),r<279&&i[t+1]&&!e[t+1]&&(e[t+1]=1,n[l++]=t+1),a>0&&i[t-280]&&!e[t-280]&&(e[t-280]=1,n[l++]=t-280),a<179&&i[t+280]&&!e[t+280]&&(e[t+280]=1,n[l++]=t+280)}if(g<90)continue;t++;let _=m/g,v=h/g;s.strokeStyle=`#10b981`,s.lineWidth=1.6,s.strokeRect(u-1,f-1,d-u+2,p-f+2),s.strokeStyle=`#e5484d`,s.beginPath(),s.moveTo(_-6,v),s.lineTo(_+6,v),s.moveTo(_,v-6),s.lineTo(_,v+6),s.stroke(),s.fillStyle=`#f1f5f9`,s.font=`10px monospace`,s.fillText(`#${t} (${Math.round(_)},${Math.round(v)})`,u,Math.max(11,f-4))}m.textContent=`${t} target${t===1?``:`s`} extracted`;return}let a=new ImageData(280,180),o=0;for(let e=0;e<50400;e++){let t=i[e]===1;t&&o++,a.data[e*4]=t?241:12,a.data[e*4+1]=t?245:15,a.data[e*4+2]=t?249:21,a.data[e*4+3]=255}s.putImageData(a,0,0),m.textContent=`${(o/50400*100).toFixed(1)}% foreground px`};e.addEventListener(`click`,n=>{let r=n.target?.closest(`[data-cm-op]`);r&&(t=r.dataset.cmOp,e.querySelectorAll(`[data-cm-op]`).forEach(e=>e.classList.toggle(`active`,e===r)),_())}),c.addEventListener(`input`,()=>{n=Number(c.value),_()}),l.addEventListener(`input`,()=>{r=Number(l.value),_()}),_()}function P(e){return e.replace(/&/g,`&amp;`).replace(/</g,`&lt;`).replace(/>/g,`&gt;`).replace(/"/g,`&quot;`)}function F(e){let t=`raze`,n=()=>{let n=f.find(e=>e.id===t)??f[0],r=f.map(e=>`<button type="button" class="pd-bench-tab${e.id===n.id?` active`:``}" data-bench-target="${e.id}" aria-pressed="${e.id===n.id}">
          <span>${P(e.label)}</span>
          <span class="pd-tag">${P(e.shortLabel)}</span>
        </button>`).join(``),i=n.highlights.map(e=>`
      <div class="pd-bench-row">
        <div class="pd-bench-hdr">
          <span>${P(e.resolution)}</span>
          <span class="pd-bench-speedup">${P(e.speedup)}</span>
        </div>
        ${e.engines.map(e=>{let t=e.variant===`opencv`?` alt`:e.variant===`napa`?` napa`:``;return`<div class="pd-bench-track">
              <span>${P(e.label)}</span>
              <div class="pd-bench-bar-bg"><div class="pd-bench-bar${t}" style="width:${e.pct}%"></div></div>
              <span class="pd-bench-val">${P(e.fpsText)}</span>
            </div>`}).join(``)}
      </div>`).join(``),a=n.apriltagRows.map(e=>`<tr>
          <td><code>${P(e.resolution)}</code></td>
          <td><code>${P(e.eidosFull)}</code></td>
          <td><code>${P(e.eidosTracked)}</code></td>
          <td><code>${P(e.napa)}</code></td>
          <td><code>${P(e.opencv)}</code></td>
          <td><strong>${P(e.speedup)}</strong></td>
          <td><code>${P(e.peakRss)}</code></td>
        </tr>`).join(``),o=(n.comparison??[]).map(e=>`<tr>
          <td><code>${P(e.frames)}</code></td>
          <td>${e.detector.startsWith(`Eidos`)?`<strong>${P(e.detector)}</strong>`:P(e.detector)}</td>
          <td><code>${P(e.raze)}</code></td>
          <td><code>${P(e.systemcore)}</code></td>
          <td><code>${P(e.recall)}</code></td>
          <td><code>${P(e.peakRss)}</code></td>
        </tr>`).join(``),s=n.workloadRows.map(e=>`<tr>
          <td><strong>${P(e.workload)}</strong></td>
          <td><code>${P(e.resolution)}</code></td>
          <td><code>${P(e.eidos)}</code></td>
          <td><code>${P(e.napa)}</code></td>
          <td><code>${P(e.opencv)}</code></td>
          <td>${P(e.notes)}</td>
        </tr>`).join(``),c=p.rows.map(e=>`<tr>
          <td><code>${P(e.split)}</code></td>
          <td><strong>${P(e.metric)}</strong></td>
          <td><code>${P(e.eidos)}</code></td>
          <td><code>${P(e.napa)}</code></td>
          <td><strong>${P(e.delta)}</strong></td>
        </tr>`).join(``),l=m.stages.map(e=>{let t=e.variant===`opencv`?` alt`:e.variant===`napa`?` napa`:``,n=Math.max(1.5,e.barPct);return`<div class="pd-bench-track">
          <span>${P(e.stage)}</span>
          <div class="pd-bench-bar-bg"><div class="pd-bench-bar${t}" style="width:${n}%"></div></div>
          <span class="pd-bench-val">${P(`${e.latencyUs} (${e.sharePct})`)}</span>
        </div>`}).join(``),u=h.rows.map(e=>`
          <tr>
            <td><strong><code>${P(e.pipeline)}</code></strong></td>
            <td><code>${P(e.before)}</code></td>
            <td><strong><code>${P(e.after)}</code></strong></td>
            <td><strong>${P(e.speedup)}</strong></td>
            <td>${P(e.breakdown)}</td>
          </tr>`).join(``),d=g.rows.map(e=>`
          <tr>
            <td><strong>${P(e.layer)}</strong></td>
            <td>${P(e.workload)}</td>
            <td><code>${P(e.before)}</code></td>
            <td><strong><code>${P(e.after)}</code></strong></td>
            <td><strong>${P(e.delta)}</strong></td>
          </tr>`).join(``),_=m.stages.map(e=>`<tr>
          <td><code>${P(e.stage)}</code></td>
          <td>${P(e.role)}</td>
          <td><code>${P(e.latencyUs)}</code></td>
          <td><code>${P(e.sharePct)}</code></td>
        </tr>`).join(``);e.innerHTML=`
      <div class="pd-bench-switcher" data-bench-active="${n.id}">
        <div class="pd-bench-tabs" role="tablist" aria-label="Benchmark hardware target">
          ${r}
        </div>
        <div class="pd-bench-meta">
          <div><strong>${P(n.label)}</strong> — ${P(n.hostInfo)}</div>
          <span class="pd-tag">${P(n.badge)}</span>
        </div>
        <div class="pd-callout">${P(n.statusNote)}</div>
        <div class="pd-bench-bars">${i}</div>
        ${o?`<div class="pd-table-wrap" data-bench-compare>
          <table class="pd-table">
            <thead>
              <tr>
                <th>Frames</th>
                <th>Detector</th>
                <th>Raze #2 AVG / P99 ms</th>
                <th>SystemCore AVG / P99 ms</th>
                <th>Recall</th>
                <th>Peak RSS MiB (Raze / SystemCore)</th>
              </tr>
            </thead>
            <tbody>${o}</tbody>
          </table>
        </div>`:``}
        ${a?`<div class="pd-table-wrap">
          <table class="pd-table">
            <thead>
              <tr>
                <th>Resolution</th>
                <th>Eidos Full AVG / P99 (FPS)</th>
                <th>Eidos Tracked AVG / P99 (FPS)</th>
                <th>NAPA (zwatx/NAPA)</th>
                <th>OpenCV 4.13 AVG / P99 (FPS)</th>
                <th>Speedup</th>
                <th>Peak RSS</th>
              </tr>
            </thead>
            <tbody>${a}</tbody>
          </table>
        </div>`:``}
        <div class="pd-table-wrap">
          <table class="pd-table">
            <thead>
              <tr>
                <th>Workload</th>
                <th>Resolution</th>
                <th>Eidos AVG / P99 (FPS)</th>
                <th>NAPA (zwatx/NAPA)</th>
                <th>OpenCV 4.13 (FPS)</th>
                <th>Notes</th>
              </tr>
            </thead>
            <tbody>${s}</tbody>
          </table>
        </div>

        <div data-bench-corpus="napa-official">
          <div class="pd-bench-meta">
            <div><strong>${P(p.title)}</strong> — ${P(p.corpusInfo)}</div>
            <span class="pd-tag">${P(p.badge)}</span>
          </div>
          <div class="pd-callout ok">${P(p.summaryNote)}</div>
          <div class="pd-table-wrap">
            <table class="pd-table">
              <thead>
                <tr>
                  <th>Corpus Split</th>
                  <th>Metric</th>
                  <th>Eidos</th>
                  <th>NAPA Reference</th>
                  <th>Verified Result</th>
                </tr>
              </thead>
              <tbody>${c}</tbody>
            </table>
          </div>
        </div>

        <div data-bench-neon-ml="raze-2">
          <div class="pd-bench-meta">
            <div><strong>${P(m.title)}</strong> — ${P(m.hostInfo)}</div>
            <span class="pd-tag">${P(m.badge)}</span>
          </div>
          <div class="pd-callout ok">${P(m.summaryNote)}</div>
          <div class="pd-bench-row">
            <div class="pd-bench-hdr">
              <span>Stage Instrumentation · ${P(m.fpsText)} (${P(m.avgMsText)})</span>
              <span class="pd-bench-speedup">Non-invoke: ${P(m.nonInvokeOverheadText)}</span>
            </div>
            ${l}
          </div>
          <div class="pd-table-wrap">
            <table class="pd-table">
              <thead>
                <tr>
                  <th>Stage</th>
                  <th>Operation</th>
                  <th>Measured Latency</th>
                  <th>Share of 9.42 ms Frame</th>
                </tr>
              </thead>
              <tbody>
                ${_}
                <tr>
                  <td><strong>Non-invoke sum</strong></td>
                  <td><code>prep + h2d + d2h + post</code> overhead outside NEON execute</td>
                  <td><strong><code>169 µs</code></strong></td>
                  <td><strong><code>1.79% (&lt; 1.9%)</code></strong></td>
                </tr>
                <tr>
                  <td><strong>End-to-end AVG</strong></td>
                  <td>Sustained live MobileNetV1 4×4 NEON streaming on Raze #2</td>
                  <td><strong><code>9.42 ms AVG</code></strong></td>
                  <td><strong><code>104.0 FPS</code></strong></td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>

        <div data-bench-live-multi="raze-1-wave7">
          <div class="pd-bench-meta">
            <div><strong>${P(h.title)}</strong> — ${P(h.hostInfo)}</div>
            <span class="pd-tag">${P(h.badge)}</span>
          </div>
          <div class="pd-callout ok">${P(h.summaryNote)}</div>
          <div class="pd-table-wrap">
            <table class="pd-table">
              <thead>
                <tr>
                  <th>Pipeline</th>
                  <th>Before (dev.1416)</th>
                  <th>After (Wave 7 · dev.1426)</th>
                  <th>Verified Gain</th>
                  <th>Stage Breakdown</th>
                </tr>
              </thead>
              <tbody>${u}</tbody>
            </table>
          </div>
        </div>

        <div data-bench-stack="wave7-stack">
          <div class="pd-bench-meta">
            <div><strong>${P(g.title)}</strong> — ${P(g.hostInfo)}</div>
            <span class="pd-tag">${P(g.badge)}</span>
          </div>
          <div class="pd-table-wrap">
            <table class="pd-table">
              <thead>
                <tr>
                  <th>Layer</th>
                  <th>Workload</th>
                  <th>Before</th>
                  <th>After</th>
                  <th>Verified Delta</th>
                </tr>
              </thead>
              <tbody>${d}</tbody>
            </table>
          </div>
        </div>
      </div>`};e.addEventListener(`click`,e=>{let r=e.target?.closest(`[data-bench-target]`);if(!r)return;let i=r.dataset.benchTarget;i&&i!==t&&(t=i,n())}),n()}function I(e){return e.replace(/&/g,`&amp;`).replace(/</g,`&lt;`).replace(/>/g,`&gt;`).replace(/"/g,`&quot;`)}function L(e){return e.replace(/<[^>]+>/g,` `).replace(/\s+/g,` `).trim()}function R(e){let t=e.trim().toLowerCase();if(!t)return[];let n=t.split(/\s+/).filter(Boolean),r=[];for(let e of s){let t=e.title.toLowerCase(),i=e.keywords.join(` `).toLowerCase(),a=`${t} ${e.lead.toLowerCase()} ${i} ${e.subgroup??``}`.toLowerCase();for(let o of e.sections){let s=o.heading.toLowerCase(),c=L(o.html),l=(o.code?.tabs??[]).map(e=>`${e.label} ${e.code}`).join(` `),u=`${a} ${s} ${c.toLowerCase()} ${l.toLowerCase()}`;if(n.every(e=>u.includes(e))){let a=0;for(let e of n)t.includes(e)&&(a+=50),s.includes(e)&&(a+=40),i.includes(e)&&(a+=20),c.toLowerCase().includes(e)&&(a+=5);let l=c.toLowerCase().indexOf(n[0]),u=l>30?l-30:0,d=(u>0?`…`:``)+c.slice(u,u+110)+(c.length>u+110?`…`:``);r.push({pageId:e.id,sectionId:o.id,pageTitle:e.title,sectionHeading:o.heading,snippet:d||e.lead,score:a})}}}return r.sort((e,t)=>t.score-e.score),r.slice(0,16)}function z(e,t,n){return`
    <svg class="pd-search-ico" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
      <circle cx="11" cy="11" r="7"></circle>
      <path d="M20 20l-4-4"></path>
    </svg>
    <input id="${e}" class="pd-search-input" data-docs-search type="search" placeholder="${n}" autocomplete="off" aria-label="Search documentation" />
    <span class="pd-search-kbd">/</span>
    <div id="${t}" class="pd-search-results" data-docs-results hidden></div>`}function B(e,t={}){let n=!!t.embed,r=t.flameSrc??`./prometheus-flame.png`,i=(t.mediaBase??`./media`).replace(/\/$/,``),a=(t.onlineBase??``).trim().replace(/\/$/,``),c=t.gifsShipped??!0,l=t.theme??`dark`,f=E(),p=D(),m=``,h=!1,g=0,y=()=>{},b=s.find(e=>e.id===f)?.section??`start`,x=new Set([`start`,`hardware`,b]),S=new Set;e.classList.add(`pd-docs-app`),e.setAttribute(`data-docs-theme`,l),n?e.setAttribute(`data-embed`,`1`):e.removeAttribute(`data-embed`);function C(e){return`${i}/${e}`}function w(e){return`${i}/posters/${e.replace(/\.gif$/i,`.webp`)}`}function T(e,t,n){let r=e.closest(`figure.pd-media-card`),i=r?.querySelector(`[data-zoom-src]`)??null;e.src=w(t),r?.setAttribute(`data-walkthrough-state`,`still`);let o=c?[C(t)]:[];a&&o.push(`${a}/media/${t}`);let s=()=>{let t=n=>{if(n>=o.length){r?.setAttribute(`data-walkthrough-state`,`offline`);return}let a=new Image;a.onload=()=>{e.isConnected&&(e.src=o[n],i&&(i.dataset.zoomSrc=o[n]),r?.setAttribute(`data-walkthrough-state`,`playing`))},a.onerror=()=>t(n+1),a.src=o[n]};t(0)};n?(e._pdLoad=s,n.observe(e)):s()}function E(){if(t.initialPage&&s.some(e=>e.id===t.initialPage))return t.initialPage;if(!n){let e=location.hash.replace(/^#\/?/,``).split(`/`)[0]||``,t=s.find(t=>t.id===e);if(t)return t.id}return s[0].id}function D(){try{return localStorage.getItem(`pd-docs-lang`)||`Java`}catch{return`Java`}}function O(t,r=!1){if(l=t,e.setAttribute(`data-docs-theme`,l),n||(document.documentElement.setAttribute(`data-theme`,l),document.body&&(document.body.style.background=l===`light`?`#f3f5f8`:`#0f1217`)),r)try{localStorage.setItem(`pd-docs-theme`,l)}catch{}let i=e.querySelector(`[data-theme-toggle]`);i&&(i.textContent=l===`dark`?`Light`:`Dark`)}function k(e){return!e.callouts||e.callouts.length===0?``:`<svg class="pd-callout-svg" viewBox="0 0 1000 625" preserveAspectRatio="none" aria-hidden="true">${e.callouts.map(e=>{let t=e.x*10,n=e.y*6.25,r=e.lx*10,i=e.ly*6.25,a=Math.max(88,e.label.length*7.2+20),o=Math.max(8,Math.min(1e3-a-8,r-a/2)),s=Math.max(8,Math.min(599,i-13));return`
          <g class="pd-co-item${e.tone===`ok`?` pd-co-ok`:e.tone===`warn`?` pd-co-warn`:``}">
            <line class="pd-co-line" x1="${t}" y1="${n}" x2="${o+a/2}" y2="${s+13}" />
            <circle class="pd-co-dot" cx="${t}" cy="${n}" r="5.5" />
            <rect class="pd-co-pill" x="${o}" y="${s}" width="${a}" height="24" rx="2" />
            <text class="pd-co-txt" x="${o+a/2}" y="${s+15.5}" text-anchor="middle">${I(e.label)}</text>
          </g>`}).join(``)}</svg>`}function A(e){return`<div class="pd-media-grid${e.length===1?` single`:``}${e.length>2&&e.every(e=>/\.(mp4|webm|gif)$/i.test(e.file))?` walkthrough-grid`:``}">
      ${e.map(e=>{let t=/\.(mp4|webm)$/i.test(e.file),n=/\.gif$/i.test(e.file),r=t||n,i=I(n?w(e.file):C(e.file)),a=e.badge??(t?`Walkthrough · 30 FPS`:n?`Walkthrough · GIF`:``),o=!r&&a?`<span class="pd-media-badge">${I(a)}</span>`:``,s=r&&a?`<span class="pd-gif-cap-badge"><span class="pd-gif-dot" aria-hidden="true"></span>${I(a)}</span>`:``,c=k(e),l=r?`Expand walkthrough`:`Click to zoom`,u=e.guidePage?`<a class="pd-media-guide-link" href="#${I(e.guidePage)}" data-nav-page="${I(e.guidePage)}">Open guide →</a>`:``,d=t?`<video class="pd-media-video" src="${i}" autoplay loop muted playsinline preload="metadata" aria-label="${I(e.alt)}" data-walkthrough-video></video>`:n?`<img class="pd-media-img" data-walkthrough="${I(e.file)}" alt="${I(e.alt)}" />`:`<img class="pd-media-img" src="${i}" alt="${I(e.alt)}" loading="eager" />`,f=n?`<span class="pd-walkthrough-note" data-walkthrough-note>Still image · the walkthrough plays online</span>`:``,p=t?` is-video`:n?` is-gif`:``,m=t?`video`:n?`gif`:`img`;return`<figure class="pd-media-card${p}">
            <button type="button" class="pd-media-btn" data-zoom-src="${i}" data-zoom-cap="${I(e.caption)}" data-zoom-kind="${m}" aria-label="${l}: ${I(e.alt)}">
              ${o}
              ${d}
              ${f}
              ${c}
              <span class="pd-media-zoom">${l}</span>
            </button>
            <figcaption class="pd-media-cap${u||s?` has-guide`:``}"><span class="pd-media-cap-main">${s}<span>${I(e.caption)}</span></span>${u}</figcaption>
          </figure>`}).join(``)}
    </div>`}e.innerHTML=`
    <header class="pd-header">
      <a class="pd-brand" href="#overview" data-nav-page="overview">
        <img class="pd-flame" src="${I(r)}" alt="" aria-hidden="true" draggable="false" />
        <span>Prometheus Dynamics</span>
        <span class="pd-badge">Docs</span>
      </a>
      <div class="pd-search-wrap">
        ${z(`pd-search`,`pd-search-results`,`Search Raze, Bootloader, SystemCore, Eidos nodes, PDLib…`)}
      </div>
      <button class="pd-theme-btn" data-theme-toggle type="button" title="Switch color theme">${l===`dark`?`Light`:`Dark`}</button>
    </header>
    <div class="pd-shell">
      <div class="pd-rail-col">
        <div class="pd-rail-search">
          ${z(`pd-rail-search-input`,`pd-rail-search-results`,`Search ${s.length} docs pages…`)}
        </div>
        <nav class="pd-sidebar" data-pd-sidebar aria-label="Documentation tree"></nav>
      </div>
      <main class="pd-main" data-pd-main tabindex="-1"></main>
      <aside class="pd-toc" data-pd-toc aria-label="On this page"></aside>
    </div>
    <div class="pd-lightbox" data-pd-lightbox role="dialog" aria-modal="true" aria-label="Zoomed documentation media" hidden>
      <div class="pd-lightbox-box">
        <div class="pd-lightbox-bar">
          <span data-lb-caption></span>
          <button type="button" class="pd-lightbox-close" data-lb-close>Esc · Close</button>
        </div>
        <img class="pd-lightbox-img" data-lb-img alt="" />
        <video class="pd-lightbox-video" data-lb-video autoplay loop muted playsinline controls hidden></video>
      </div>
    </div>
  `,O(l,!1);function j(){let t=e.querySelector(`[data-pd-sidebar]`);if(!t)return;let n=``;for(let e of o){let t=s.filter(t=>t.section===e.id),r=x.has(e.id),i=t.some(e=>e.id===f);if(n+=`<button type="button" class="pd-sec-hdr${i?` has-active`:``}" data-sec-hdr="${e.id}" aria-expanded="${r}">
        <span>${I(e.label)}</span>
        <span class="pd-sec-meta"><span class="pd-sec-cnt">${t.length}</span><span class="pd-sub-chev">▸</span></span>
      </button>`,r){n+=`<div class="pd-sec-list">`;let r=t.filter(e=>!e.subgroup);for(let e of r){let t=e.id===f?` active`:``;n+=`<a class="pd-nav-item${t}" href="#${e.id}" data-nav-page="${e.id}"><span>${I(e.title)}</span></a>`}let i=[];for(let e of t)e.subgroup&&!i.includes(e.subgroup)&&i.push(e.subgroup);for(let r of i){let i=`${e.id}:${r}`,a=!S.has(i),o=t.filter(e=>e.subgroup===r);if(n+=`<button type="button" class="pd-sub-hdr" data-sub-hdr="${I(i)}" aria-expanded="${a}">
            <span>${I(r)}</span>
            <span class="pd-sub-chev">▸</span>
          </button>`,a){n+=`<div class="pd-sub-list">`;for(let e of o){let t=e.id===f?` active`:``;n+=`<a class="pd-nav-item${t}" href="#${e.id}" data-nav-page="${e.id}"><span>${I(e.title)}</span></a>`}n+=`</div>`}}n+=`</div>`}}t.innerHTML=n}function M(t,n,r=`img`){let i=e.querySelector(`[data-pd-lightbox]`),a=e.querySelector(`[data-lb-img]`),o=e.querySelector(`[data-lb-video]`),s=e.querySelector(`[data-lb-caption]`);if(!i||!a||!o||!s)return;let c=r===`video`,l=r===`gif`;i.classList.toggle(`is-video`,c),i.classList.toggle(`is-gif`,l),c?(a.hidden=!0,a.removeAttribute(`src`),o.hidden=!1,o.src=t,o.muted=!0,o.currentTime=0,o.play().catch(()=>{})):(o.pause(),o.hidden=!0,o.removeAttribute(`src`),a.hidden=!1,a.src=t,a.alt=n),s.textContent=n,i.hidden=!1}function N(){let t=e.querySelector(`[data-pd-lightbox]`),n=e.querySelector(`[data-lb-video]`);n&&(n.pause(),n.removeAttribute(`src`),n.load()),t&&(t.hidden=!0)}function P(t){let r=e.querySelector(`[data-pd-main]`),i=e.querySelector(`[data-pd-toc]`);if(!r||!i)return;y(),y=()=>{};let a=s.findIndex(e=>e.id===f),c=s[a>=0?a:0],l=a>0?s[a-1]:null,m=a>=0&&a<s.length-1?s[a+1]:null,h=o.find(e=>e.id===c.section)?.label??c.section,g=c.subgroup?`${h} · ${c.subgroup}`:h,b=c.heroMedia?A([c.heroMedia]):``,x=``;for(let e of c.sections){let t=e.media&&e.media.length>0?A(e.media):``,n=e.visual?`<figure class="pd-figure">${d[e.visual.id]}<figcaption>${I(e.visual.caption)}</figcaption></figure>`:``,r=e.widget?_(e.widget):``,i=``;if(e.code&&e.code.tabs.length>0){let t=Math.max(0,e.code.tabs.findIndex(e=>e.label===p)),n=e.code.tabs[t];i=`
          <div class="pd-code-block" data-code-block>
            <div class="pd-code-head">
              ${e.code.tabs.length>1?`<div class="pd-code-tabs" role="tablist">
                ${e.code.tabs.map((e,n)=>`<button type="button" role="tab" class="pd-code-tab${n===t?` active`:``}" data-code-tab="${n}" data-tab-label="${I(e.label)}">${I(e.label)}</button>`).join(``)}
              </div>`:`<span class="pd-code-lang">${I(e.code.title||n.label)}</span>`}
              <button type="button" class="pd-copy-btn" data-copy-code>Copy</button>
            </div>
            ${e.code.tabs.map((e,n)=>`<pre data-code-panel="${n}"${n===t?``:` hidden`}><code data-lang="${I(e.lang)}">${u(e.code,e.lang)}</code></pre>`).join(``)}
          </div>`}x+=`
        <section data-sec-id="${e.id}">
          <h2>${I(e.heading)}</h2>
          ${e.html}
          ${t}
          ${n}
          ${r}
          ${i}
        </section>`}let S=`
      <div class="pd-pager">
        ${l?`<a class="pd-pager-btn prev" href="#${l.id}" data-nav-page="${l.id}">
                <span class="pd-pager-dir">← Previous</span>
                <span class="pd-pager-title">${I(l.title)}</span>
              </a>`:`<div></div>`}
        ${m?`<a class="pd-pager-btn next" href="#${m.id}" data-nav-page="${m.id}">
                <span class="pd-pager-dir">Next →</span>
                <span class="pd-pager-title">${I(m.title)}</span>
              </a>`:`<div></div>`}
      </div>`;r.innerHTML=`
      <article class="pd-article" data-doc-page="${c.id}">
        <div class="pd-eyebrow">${I(g)}</div>
        <h1>${I(c.title)}</h1>
        <p class="pd-lead">${I(c.lead)}</p>
        ${b}
        ${x}
        ${S}
      </article>`;let w=typeof IntersectionObserver<`u`?new IntersectionObserver((e,t)=>{for(let n of e)n.isIntersecting&&(t.unobserve(n.target),n.target._pdLoad?.())},{root:r,rootMargin:`240px 0px`}):null;r.querySelectorAll(`img[data-media], video[data-media]`).forEach(e=>{let t=e.dataset.media;e instanceof HTMLImageElement&&/\.gif$/i.test(t)?T(e,t,w):e.src=C(t)}),r.querySelectorAll(`img[data-walkthrough]`).forEach(e=>{T(e,e.dataset.walkthrough,w)}),i.innerHTML=`
      <div class="pd-toc-title">On This Page</div>
      ${c.sections.map((e,t)=>`<a class="pd-toc-link${t===0?` active`:``}" href="#${c.id}/${e.id}" data-toc-id="${e.id}">${I(e.heading)}</a>`).join(``)}`;let E=v(r),D=Array.from(r.querySelectorAll(`video[data-walkthrough-video]`)),O=null;if(D.length>0&&typeof IntersectionObserver<`u`){O=new IntersectionObserver(e=>{for(let t of e){let e=t.target;t.isIntersecting?e.play().catch(()=>{}):e.pause()}},{root:r,rootMargin:`120px 0px`,threshold:.08});for(let e of D)O.observe(e)}if(y=()=>{w?.disconnect(),E(),O&&=(O.disconnect(),null);for(let e of D)e.pause()},t){let e=r.querySelector(`[data-sec-id="${t}"]`);e?e.scrollIntoView({behavior:`smooth`,block:`start`}):r.scrollTop=0}else r.scrollTop=0;n||(document.title=`${c.title} — Prometheus Dynamics Docs`)}function F(t,r){let i=s.find(e=>e.id===t);if(!i)return;let a=f!==t;if(f=t,x.add(i.section),i.subgroup&&S.delete(`${i.section}:${i.subgroup}`),!n){let e=r?`#${t}/${r}`:`#${t}`;location.hash!==e&&history.replaceState(null,``,e)}a?(j(),P(r)):r&&e.querySelector(`[data-pd-main]`)?.querySelector(`[data-sec-id="${r}"]`)?.scrollIntoView({behavior:`smooth`,block:`start`})}function L(){return{input:e.querySelector(n?`#pd-rail-search-input`:`#pd-search`),results:e.querySelector(n?`#pd-rail-search-results`:`#pd-search-results`)}}function B(){e.querySelectorAll(`[data-docs-results]`).forEach(e=>{e.hidden=!0,e.innerHTML=``});let{results:t}=L();if(!t||!h||!m.trim())return;let n=R(m);t.hidden=!1,n.length===0?t.innerHTML=`<div class="pd-search-empty">No docs matched "${I(m)}".</div>`:(g>=n.length&&(g=0),t.innerHTML=n.map((e,t)=>`
        <button type="button" class="pd-search-hit${t===g?` active`:``}" data-hit-page="${e.pageId}" data-hit-sec="${e.sectionId}">
          <span class="pd-search-hit-title">
            <span>${I(e.sectionHeading)}</span>
            <span class="pd-search-hit-cat">${I(e.pageTitle)}</span>
          </span>
          <span class="pd-search-hit-snip">${I(e.snippet)}</span>
        </button>`).join(``))}let V=async t=>{let n=t.target;if(!n)return;let r=n.closest(`[data-sec-hdr]`);if(r){let e=r.dataset.secHdr;x.has(e)?x.delete(e):x.add(e),j();return}let i=n.closest(`[data-sub-hdr]`);if(i){let e=i.dataset.subHdr;S.has(e)?S.delete(e):S.add(e),j();return}let a=n.closest(`[data-zoom-src]`);if(a){let e=a.dataset.zoomKind??`img`;M(a.dataset.zoomSrc,a.dataset.zoomCap??``,e);return}if(n.closest(`[data-lb-close]`)||n.matches(`[data-pd-lightbox]`)){N();return}let o=n.closest(`[data-nav-page]`);if(o){t.preventDefault(),F(o.dataset.navPage);return}let s=n.closest(`[data-toc-id]`);if(s){t.preventDefault();let n=s.dataset.tocId;e.querySelector(`[data-pd-main]`)?.querySelector(`[data-sec-id="${n}"]`)?.scrollIntoView({behavior:`smooth`,block:`start`}),e.querySelectorAll(`.pd-toc-link`).forEach(e=>e.classList.toggle(`active`,e===s));return}let c=n.closest(`[data-hit-page]`);if(c){t.preventDefault(),h=!1,B(),F(c.dataset.hitPage,c.dataset.hitSec);return}let u=n.closest(`[data-code-tab]`);if(u){let e=u.dataset.codeTab,t=u.dataset.tabLabel||``,n=u.closest(`[data-code-block]`);if(n&&(n.querySelectorAll(`[data-code-tab]`).forEach(e=>{e.classList.toggle(`active`,e===u)}),n.querySelectorAll(`[data-code-panel]`).forEach(t=>{t.hidden=t.dataset.codePanel!==e})),t){p=t;try{localStorage.setItem(`pd-docs-lang`,t)}catch{}}return}let d=n.closest(`[data-copy-code]`);if(d){let e=d.closest(`[data-code-block]`)?.querySelector(`[data-code-panel]:not([hidden])`)?.textContent??``;try{await navigator.clipboard.writeText(e),d.textContent=`Copied`,setTimeout(()=>{d.textContent=`Copy`},1400)}catch{d.textContent=`Copy failed`,setTimeout(()=>{d.textContent=`Copy`},1400)}}else n.closest(`[data-theme-toggle]`)&&O(l===`dark`?`light`:`dark`,!0)};e.addEventListener(`click`,V),e.querySelectorAll(`[data-docs-search]`).forEach(e=>{e.addEventListener(`input`,()=>{m=e.value,h=!0,g=0,B()}),e.addEventListener(`focus`,()=>{m.trim()&&(h=!0,B())}),e.addEventListener(`keydown`,t=>{let n=R(m);if(t.key===`ArrowDown`&&n.length>0)t.preventDefault(),g=(g+1)%n.length,B();else if(t.key===`ArrowUp`&&n.length>0)t.preventDefault(),g=(g-1+n.length)%n.length,B();else if(t.key===`Enter`&&n[g]){t.preventDefault();let e=n[g];h=!1,B(),F(e.pageId,e.sectionId)}else t.key===`Escape`&&(h=!1,B(),e.blur())})});let H=e=>{let t=e.target;!t?.closest(`.pd-search-wrap`)&&!t?.closest(`.pd-rail-search`)&&(h=!1,B())},U=e=>{if(e.key===`Escape`)N();else if(e.key===`/`&&document.activeElement?.tagName!==`INPUT`&&document.activeElement?.tagName!==`TEXTAREA`){let t=L().input;t&&(e.preventDefault(),t.focus())}},W=()=>{if(n)return;let[e,t]=location.hash.replace(/^#\/?/,``).split(`/`);e&&s.some(t=>t.id===e)&&F(e,t)},G=e=>{let t=e.data;t&&t.type===`atlas-theme`&&(t.theme===`dark`||t.theme===`light`)&&O(t.theme,!1)};return document.addEventListener(`click`,H),window.addEventListener(`keydown`,U),n||(window.addEventListener(`hashchange`,W),window.addEventListener(`message`,G)),j(),P(),{setTheme(e){O(e,!1)},navigateTo:F,destroy(){y(),e.removeEventListener(`click`,V),document.removeEventListener(`click`,H),window.removeEventListener(`keydown`,U),n||(window.removeEventListener(`hashchange`,W),window.removeEventListener(`message`,G)),e.innerHTML=``}}}var V=`https://raw.githubusercontent.com/Prometheus-Dynamics/Atlas-Hardware-Manager/main/apps/docs/public`,H=document.getElementById(`docs-root`);if(H){let e=new URLSearchParams(location.search),t=e.get(`theme`),n=null;try{n=localStorage.getItem(`pd-docs-theme`)}catch{}let r=typeof window<`u`&&window.matchMedia&&window.matchMedia(`(prefers-color-scheme: dark)`).matches,i=t===`light`||t===`dark`?t:n===`light`||n===`dark`?n:r?`dark`:`light`;B(H,{embed:e.get(`embed`)===`1`,theme:i,flameSrc:`./prometheus-flame.png`,mediaBase:`./media`,onlineBase:V})}