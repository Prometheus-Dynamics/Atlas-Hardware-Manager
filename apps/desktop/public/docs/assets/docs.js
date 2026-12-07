(function(){let e=document.createElement(`link`).relList;if(e&&e.supports&&e.supports(`modulepreload`))return;for(let e of document.querySelectorAll(`link[rel="modulepreload"]`))n(e);new MutationObserver(e=>{for(let t of e)if(t.type===`childList`)for(let e of t.addedNodes)e.tagName===`LINK`&&e.rel===`modulepreload`&&n(e)}).observe(document,{childList:!0,subtree:!0});function t(e){let t={};return e.integrity&&(t.integrity=e.integrity),e.referrerPolicy&&(t.referrerPolicy=e.referrerPolicy),t.credentials=e.crossOrigin===`use-credentials`?`include`:e.crossOrigin===`anonymous`?`omit`:`same-origin`,t}function n(e){if(e.ep)return;e.ep=!0;let n=t(e);fetch(e.href,n)}})();var e=[{id:`overview`,domain:`start`,title:`Welcome & Prometheus Ecosystem`,lead:`One cohesive FRC robotics stack spanning Atlas, HeliOS, Raze, SystemCore, PDLib, and full PhotonVision / Limelight interoperability.`,keywords:[`welcome`,`ecosystem`,`atlas`,`helios`,`raze`,`systemcore`,`pdlib`,`orion`,`nt4`,`overview`],sections:[{id:`product-showcase`,heading:`Hardware & Software Showcase`,html:`
<p>Explore the Prometheus Dynamics platform — every hardware product, Atlas workspace, vision operator, and PDLib binding works together over Orion with zero host setup:</p>
<div class="pd-showcase-grid">
  <a class="pd-showcase-card" href="#raze-overview" data-nav-page="raze-overview">
    <img data-media="raze-hero.webp" alt="Raze vision coprocessor 3D render" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>Raze Coprocessor</span><span class="pd-tag">CM5 + OV9782</span></div>
      <div class="pd-showcase-sub">Global-shutter CSI camera, BMI088 IMU, INA238 power monitor, 16-LED SK6812 ring, and PoE.</div>
    </div>
  </a>
  <a class="pd-showcase-card" href="#systemcore-overview" data-nav-page="systemcore-overview">
    <img data-media="systemcore-hero.webp" alt="WPILib SystemCore controller 3D render" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>SystemCore</span><span class="pd-tag">WPILib 2027</span></div>
      <div class="pd-showcase-sub">Next-gen robot controller with local zero-copy Orion SHM, CAN-FD, and onboard NT4 broker.</div>
    </div>
  </a>
  <a class="pd-showcase-card" href="#atlas-cockpit" data-nav-page="atlas-cockpit">
    <img data-media="ui-devices.webp" alt="Atlas Hardware Manager devices cockpit" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>Atlas Cockpit</span><span class="pd-tag">Desktop + :5800</span></div>
      <div class="pd-showcase-sub">Discover, flash, calibrate, tune pipelines, inspect 3D localization, and export diagnostics.</div>
    </div>
  </a>
</div>`},{id:`ecosystem-diagram`,heading:`End-to-End Architecture`,html:`
<p>Every board runs deterministic HeliOS services over <strong>Orion (:9200)</strong> while bridging automatically to <strong>WPILib NetworkTables 4 (:5810)</strong> and <strong>Elastic / Glass</strong>:</p>`,visual:{id:`architecture`,caption:`Figure 1 — SystemCore, Raze (HeliOS), Orion/NT4 transport, Atlas, and Elastic Dashboard topology.`}}]},{id:`quickstart`,domain:`start`,title:`10-Minute Robot Vision Quickstart`,lead:`Go from unboxing a Raze coprocessor to feeding fused 6-DOF AprilTag poses into your WPILib SwerveDrivePoseEstimator in ten minutes.`,keywords:[`quickstart`,`getting started`,`setup`,`bringup`,`checklist`,`first flash`,`apriltag`],sections:[{id:`quickstart-steps`,heading:`Step-by-Step Bring-Up`,html:`
<ol class="pd-steps">
  <li><strong>Power &amp; Connect:</strong> Supply clean <strong>≥ 5.0 V</strong> (PoE splitter or dedicated 5 V / 5 A VRM) and connect Ethernet to the robot switch or USB-C directly to your pit laptop. Atlas discovers the board automatically.</li>
  <li><strong>Flash or Verify HeliOS:</strong> If the board is blank or needs a release update, open <a href="#raze-flashing-ota" data-nav-page="raze-flashing-ota">Flashing &amp; A/B OTA Slots</a>. A/B slots protect every update with hardware watchdog rollback.</li>
  <li><strong>Assign Team Number &amp; Hostname:</strong> Open <em>Board → Orion &amp; NT4</em>, enter your team number (e.g. <code>254</code> → <code>10.2.54.2</code>), and set a role-based hostname like <code>raze-front</code>.</li>
  <li><strong>Lock Manual Shutter Exposure:</strong> In <a href="#atlas-cameras" data-nav-page="atlas-cameras">Camera Controls</a>, switch Auto-Exposure OFF and set exposure to <code>800–2000 µs</code> with <code>3–8 dB</code> gain so AprilTags stay crisp during fast swerve spins.</li>
  <li><strong>Calibrate Intrinsics &amp; Mount:</strong> Capture 15–25 ChArUco frames in <a href="#atlas-calibration" data-nav-page="atlas-calibration">Calibration</a> (target RMS &lt; 0.35 px) and enter your WPILib FLU camera mount offset.</li>
  <li><strong>Activate Preset &amp; Add PDLib:</strong> Select <code>apriltag-live</code> in <a href="#atlas-pipelines" data-nav-page="atlas-pipelines">Pipelines Studio</a>, verify the robot tracks smoothly in <a href="#atlas-localization" data-nav-page="atlas-localization">3D Localization</a>, and drop <a href="#pdlib-install" data-nav-page="pdlib-install">PDLib</a> into your robot code.</li>
</ol>`,media:[{file:`ui-localization-field.webp`,alt:`Atlas 3D Localization Field Space view`,caption:`Verify live 6-DOF robot pose, tag rays, and field alignment in Atlas 3D Localization.`,badge:`Live 3D Field`}]}]},{id:`architecture`,domain:`start`,title:`Platform Architecture`,lead:`How Atlas, HeliOS, Styx, Eidos, Daedalus, Lemnos, Orion, and PDLib divide responsibilities cleanly across robot and pit.`,keywords:[`architecture`,`styx`,`eidos`,`daedalus`,`lemnos`,`orion`,`helios`,`pdlib`,`layers`],sections:[{id:`software-layers`,heading:`Software Stack Breakdown`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Layer</th><th>Runs On</th><th>Responsibility</th></tr></thead>
    <tbody>
      <tr><td><strong>Lemnos (<code>lemnosd</code>)</strong></td><td>Raze / SystemCore</td><td>Board hardware kernel: BMI088 IMU, BMM150 mag, INA238 power monitor, 16-LED ring priority stack, A/B slot health &amp; watchdog.</td></tr>
      <tr><td><strong>Styx</strong></td><td>HeliOS</td><td>Low-latency camera capture &amp; ISP daemon supporting global-shutter CSI, hot-plug UVC/stereo USB, external MJPEG sources, and MCAP recording.</td></tr>
      <tr><td><strong>Daedalus (<code>daedalusd</code>)</strong></td><td>HeliOS</td><td>Zero-allocation steady-state vision graph executor with per-node microsecond profiling and hot graph swaps.</td></tr>
      <tr><td><strong>Eidos</strong></td><td>HeliOS</td><td>Built-in CV &amp; robotics node library: filters, HSV/morphology, AprilTag IPPE/SQPnP, SGBM stereo depth, dense 3D mapping, and multi-pose fusion.</td></tr>
      <tr><td><strong>Orion (<code>:9200</code> / SHM)</strong></td><td>All Nodes</td><td>Zero-config typed actions, low-latency pub/sub topics, file/image streaming, and local POSIX shared memory on SystemCore.</td></tr>
      <tr><td><strong>Atlas (Desktop &amp; <code>:5800</code>)</strong></td><td>Laptop &amp; Board</td><td>Unified fleet cockpit, flasher, visual pipeline studio, 3D calibration/localization, LED Studio, Telemetry Grid, and diagnostics exporter.</td></tr>
      <tr><td><strong>PDLib</strong></td><td>Robot Code</td><td>Pure Rust core + C11, C++20, Java, and Python bindings with zero <code>connect()</code> ceremony and deterministic <code>.refresh()</code> freshness guards.</td></tr>
    </tbody>
  </table>
</div>`,visual:{id:`pdlibLifecycle`,caption:`Figure 2 — End-to-end zero-blocking signal path from HeliOS sensors into 50–250 Hz robot loops.`}}]}],t=[{id:`hardware-lineup`,domain:`hardware`,title:`Hardware Lineup & Comparison`,lead:`Supported Prometheus Dynamics coprocessors, WPILib controllers, USB stereo sensors, and third-party vision interop — structured to scale as new hardware joins the lineup.`,keywords:[`hardware`,`lineup`,`comparison`,`raze`,`systemcore`,`usb stereo`,`photonvision`,`limelight`,`matrix`],sections:[{id:`product-grid`,heading:`Product Family Overview`,html:`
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
</div>`},{id:`comparison-matrix`,heading:`Platform Capabilities Matrix`,html:`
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
</div>`}]},{id:`raze-overview`,domain:`hardware`,subgroup:`Raze`,title:`Raze Overview & Specifications`,lead:`CNC-machined robotics vision coprocessor combining Raspberry Pi CM5 compute, OV9782 global-shutter imaging, BMI088 IMU, INA238 power sensing, and a 16-LED SK6812 ring.`,keywords:[`raze`,`specs`,`cm5`,`ov9782`,`bmi088`,`bmm150`,`ina238`,`sk6812`,`power`,`5v`,`thermal`],heroMedia:{file:`raze-hero.webp`,alt:`Raze vision coprocessor 3/4 studio hero render`,caption:`Raze — anodized CNC thermal chassis, OV9782 global-shutter M12 optics, and 16-LED SK6812 status & illumination ring.`,badge:`3D CAD Render`},sections:[{id:`raze-block-diagram`,heading:`Internal Hardware Architecture`,html:`<p>Every sensor on Raze is managed directly by <code>lemnosd</code> and published over Orion so Atlas, Daedalus pipelines, and PDLib share one coherent hardware truth.</p>`,visual:{id:`razeHardware`,caption:`Figure 3 — Raze internal compute, imaging, inertial, power, and I/O subsystem architecture.`}},{id:`raze-specs-table`,heading:`Hardware Specifications`,html:`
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
</div>`}]},{id:`raze-ports-boot`,domain:`hardware`,subgroup:`Raze`,title:`Ports, Wiring & USB Boot Mode`,lead:`Rear connector layout, PoE & USB-C power wiring, USB stereo host port, and entering USB Boot Mode with or without the hardware BOOT button.`,keywords:[`ports`,`wiring`,`poe`,`ethernet`,`usb-c`,`usb-boot`,`boot button`,`mounting`],heroMedia:{file:`raze-rear-ports.webp`,alt:`Raze rear and side ports 3D studio render`,caption:`Raze rear & side I/O geometry — Gigabit Ethernet/PoE, USB-C (NCM + USB Boot), USB Host for stereo/UVC cameras, and rigid M3/M4 mounting faces.`,badge:`Rear / Side CAD`},sections:[{id:`connector-reference`,heading:`Connector & Wiring Reference`,html:`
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
</div>`},{id:`entering-usb-boot`,heading:`Entering USB Boot Mode (Buttonless vs Hardware Button)`,html:`
<div class="pd-grid">
  <div class="pd-card"><h4>Buttonless (Board Running) <span class="pd-tag">Recommended</span></h4><p>Connect USB-C and run <code>atlas usb-boot &lt;board-id&gt;</code> or click <em>Enter USB Boot</em> in Atlas. No tools or enclosure disassembly required.</p></div>
  <div class="pd-card"><h4>BOOT Button (Blank / Recovery) <span class="pd-tag">Always Works</span></h4><p>Disconnect power, hold <strong>BOOT</strong>, plug USB-C into your laptop for 2 seconds, then release. Atlas immediately displays the board under <em>Bootloaders</em>.</p></div>
</div>`,visual:{id:`bootFlashFlow`,caption:`Figure 4 — Four-stage USB Boot entry, signed flasher upload, eMMC write/verify, and auto-reboot.`}}]},{id:`raze-leds`,domain:`hardware`,subgroup:`Raze`,title:`LED Ring Status Codes`,lead:`Live animated reference for all 15 Lemnos indicator/1 states on the 16-LED SK6812 ring, plus the 5-layer priority stack and brightness ceiling.`,keywords:[`led`,`ring`,`status`,`codes`,`indicator`,`lemnos`,`locate`,`link_lost`,`writing`,`verifying`,`image_refused`],sections:[{id:`live-15-states`,heading:`All 15 Live Indicator States (indicator/1)`,html:`
<p>Every Raze board communicates boot, flashing, verification, link health, and fault states directly on its 16-LED SK6812 ring. Each live animated ring below matches <code>lemnosd</code>'s exact timing:</p>`,widget:`led-rings-showcase`},{id:`priority-ceiling`,heading:`Priority Rules & Brightness Ceiling`,html:`
<ul>
  <li><strong>5-Layer Arbitration:</strong> <code>idle &lt; app / LED Studio &lt; state &lt; lamp &lt; locate</code>. Clicking <em>Locate</em> in Atlas (or <code>Ctrl+K → Locate</code>) always wins so you can spot a specific camera immediately.</li>
  <li><strong>Fault Safety:</strong> Hardware faults (<code>link_lost</code>, <code>write_failed</code>, <code>verify_mismatch</code>, <code>image_refused</code>) override robot LED code so pit crew never overlook a faulted coprocessor.</li>
  <li><strong>Brightness Ceiling:</strong> Atlas enforces a safe peak brightness ceiling by default to control thermal load and 5 V rail current; adjust it in <em>Board → Hardware → LED Ring</em>.</li>
</ul>`}]},{id:`raze-flashing-ota`,domain:`hardware`,subgroup:`Raze`,title:`Flashing, A/B OTA Slots & Recovery`,lead:`Flash signed HeliOS images over USB or Ethernet OTA with automatic trial boots, hardware watchdog rollback, and /data preservation.`,keywords:[`flashing`,`ota`,`slots`,`a/b`,`fresh`,`wipe`,`backup`,`rollback`,`watchdog`,`trusted keys`],sections:[{id:`ota-slots-screen`,heading:`A/B Slots & Trial-Boot Rollback`,html:`
<p>HeliOS keeps two complete root OS partitions (<strong>Slot A</strong> and <strong>Slot B</strong>) alongside persistent <code>/data</code> (calibrations, camera mounts, pipelines, hostname). Installing an OTA update writes only to the <strong>inactive slot</strong> and reboots into a watchdog-guarded trial boot:</p>`,media:[{file:`ui-slots-flash.webp`,alt:`Atlas OS and A/B Slots workspace`,caption:`Atlas OS & Slots workspace showing active/standby partitions, signed update installation, and 1-click slot switching.`,badge:`Atlas UI`}],visual:{id:`otaRollback`,caption:`Figure 5 — Safe A/B OTA update lifecycle with automatic hardware watchdog rollback on boot fault.`}},{id:`flash-cli-flags`,heading:`First-Time Flash, --fresh, --wipe & /data Backup`,html:`
<ul>
  <li><strong>Default Slot Update:</strong> Preserves <code>/data</code> completely — your ChArUco calibrations and camera mounts survive every OS upgrade.</li>
  <li><strong><code>--fresh</code>:</strong> Rebuilds the GPT &amp; A/B partition layout cleanly on brand-new eMMC storage.</li>
  <li><strong><code>--wipe</code>:</strong> Resets <code>/data</code> to factory defaults (run <code>atlas data backup</code> first if you want a snapshot).</li>
  <li><strong>Signature Enforcement:</strong> Untrusted or corrupted <code>.flash</code> images are refused before writing (solid orange <code>image_refused</code> ring).</li>
</ul>`,code:{title:`Atlas CLI flashing, OTA & /data backup commands`,tabs:[{lang:`bash`,label:`Atlas CLI`,code:`# Buttonless USB Boot entry on a running board
atlas usb-boot raze-front

# Flash signed .flash preserving /data (calibrations & pipelines)
atlas flash raze-front helios-raze-2026.1.0.flash

# Clean factory repartition + reset /data
atlas flash --fresh --wipe raze-front helios-raze-2026.1.0.flash

# Export & restore /data archive
atlas data backup raze-front ./raze-front-data.tar.zst
atlas data restore raze-front ./raze-front-data.tar.zst`}]}}]},{id:`systemcore-overview`,domain:`hardware`,subgroup:`SystemCore`,title:`SystemCore & HeliOS Runtime`,lead:`WPILib 2027 SystemCore integration in Atlas: live 3D IMU & vitals cockpit, local zero-copy /run/orion/orion.sock SHM, package deployment, and multi-camera hub operation.`,keywords:[`systemcore`,`wpilib`,`2027`,`shm`,`orion.sock`,`can-fd`,`packages`,`controller`,`hub`],heroMedia:{file:`systemcore-hero.webp`,alt:`Official WPILib SystemCore 3D studio render`,caption:`WPILib SystemCore — CNC gunmetal enclosure, OLED status screen, CAN-FD interfaces, and native Orion local SHM transport.`,badge:`3D CAD Render`},sections:[{id:`systemcore-capabilities`,heading:`SystemCore + Atlas + PDLib Integration`,html:`
<ul>
  <li><strong>Local Zero-Copy Orion SHM:</strong> When robot code running on SystemCore (<code>linuxarm64</code>) constructs any PDLib handle (<code>Raze</code>, <code>Pipeline</code>, <code>Imu</code>, <code>Sensor</code>), PDLib automatically detects <code>/run/orion/orion.sock</code> and switches to zero-copy shared-memory rings with sub-millisecond latency.</li>
  <li><strong>Atlas Hardware Cockpit:</strong> Inspect real-time SystemCore IMU orientation, rail voltages, CPU/thermal load, and CAN-FD bus health directly from Atlas's <em>Controllers</em> section.</li>
  <li><strong>Non-Destructive Package Deployment:</strong> Never reflash the SystemCore OS image to add Prometheus services — install or upgrade HeliOS/Orion packages cleanly over Orion from Atlas.</li>
  <li><strong>Centralized Multi-Camera Hub:</strong> SystemCore can also run <code>daedalusd</code> locally to aggregate poses from multiple Raze units, PhotonVision cameras, and Limelights via <code>eidos:localization.multi_pose_fuse</code>.</li>
</ul>`}]},{id:`usb-stereo-cameras`,domain:`hardware`,subgroup:`External & Third-Party Cameras`,title:`USB UVC & Side-by-Side Stereo Cameras`,lead:`Hot-plug USB monocular and synchronized side-by-side stereo cameras for secondary AprilTag coverage, driver views, and live metric 3D stereo depth.`,keywords:[`usb`,`uvc`,`stereo`,`side-by-side`,`sbs`,`split_sbs`,`stereo-depth-live`,`stereo-mapping-3d-live`,`yuyv`,`mjpg`],sections:[{id:`usb-stereo-workflow`,heading:`Hot-Plug Setup & Side-by-Side Stereo Splitting`,html:`
<p>Plug any standard UVC monocular camera (e.g. OV9281 USB) or synchronized side-by-side stereo module (e.g. <code>2560×720</code> or <code>2560×800</code> YUYV/MJPG) into Raze's USB host port. Styx enumerates the camera live with no reboot required.</p>
<ol class="pd-steps">
  <li>Open <strong>Board → Cameras</strong> and confirm the USB device appears alongside the primary CSI sensor. Pick a high-FPS mode (e.g. <code>2560×720 @ 60 FPS MJPG</code> for SBS stereo).</li>
  <li>Open <strong>Board → Pipelines</strong> and select the built-in <code>stereo-depth-live</code> or <code>stereo-mapping-3d-live</code> preset — or wire <code>styx.second</code> → <code>eidos:stereo.split_sbs</code> → <code>eidos:depth.stereo</code> manually.</li>
  <li>Inspect live metric depth clouds immediately in <strong>Localization → Robot Space</strong> (egocentric depth) and <strong>Field Space</strong> (accumulated 3D map).</li>
</ol>`,visual:{id:`stereoSlam`,caption:`Figure 6 — Side-by-side stereo splitting through SGBM disparity into Robot Space & Field Space 3D clouds.`}}]},{id:`photonvision-limelight`,domain:`hardware`,subgroup:`External & Third-Party Cameras`,title:`PhotonVision & Limelight Guide`,lead:`Run PhotonVision on Raze or SystemCore slots, share OpenCV calibrations & FLU mounts, ingest remote MJPEG streams, and fuse Limelight/PhotonVision NT4 poses.`,keywords:[`photonvision`,`limelight`,`megatag`,`nt4`,`mjpeg`,`slots`,`interop`,`multi_pose_fuse`],sections:[{id:`mixed-fleet-interop`,heading:`Seamless Mixed-Fleet Operation`,html:`
<p>Teams transitioning to Raze or mixing hardware across mechanisms can combine native Raze cameras, PhotonVision coprocessors, and Limelight units in one unified localization pipeline:</p>
<ul>
  <li><strong>Running PhotonVision on Raze Slots:</strong> Install HeliOS in Slot A and PhotonVision in Slot B and switch cleanly from <em>OS &amp; Slots</em> while preserving <code>/data</code> calibrations.</li>
  <li><strong>Sharing Calibrations &amp; Mounts:</strong> Export OpenCV intrinsic JSON from Atlas Calibration Studio and reuse the exact WPILib FLU mount coordinates across both stacks.</li>
  <li><strong>Fusing Limelight &amp; PhotonVision Poses:</strong> Drop <code>helios.nt4_limelight_source</code> (reads <code>botpose_wpiblue</code> / MegaTag2) and <code>helios.nt4_photonvision_source</code> (reads NT4 <code>struct:Pose3d</code>) into <code>eidos:localization.multi_pose_fuse</code> alongside your Raze cameras and IMU.</li>
  <li><strong>Centralized MJPEG Ingestion:</strong> Pull raw PhotonVision (<code>:1182/stream.mjpg</code>) or Limelight streams via <code>styx.mjpeg_source</code> to run custom Eidos operators on a central HeliOS/SystemCore host.</li>
</ul>`,visual:{id:`multiSourceFusion`,caption:`Figure 7 — Mixed-fleet fusion combining Raze, Limelight, PhotonVision, Orion peers, and IMU.`}}]}],n=[{id:`atlas-cockpit`,domain:`atlas`,title:`Atlas Desktop & Web Cockpit`,lead:`Find, watch, configure, and recover every board on your bench or robot from the native desktop app or directly in any browser on port 5800.`,keywords:[`atlas`,`cockpit`,`devices`,`discovery`,`command palette`,`networking`,`mdns`,`5800`,`orion`],heroMedia:{file:`ui-devices.webp`,alt:`Atlas Hardware Manager All Devices screen`,caption:`Atlas All Devices cockpit — live discovery of SystemCore controllers, Raze boards, bootloaders, offline history, and removable disks.`,badge:`Atlas UI`},sections:[{id:`navigation-and-networking`,heading:`Fleet Discovery, Command Palette & Networking`,html:`
<ul>
  <li><strong>Zero-Setup Discovery:</strong> Atlas automatically finds Orion peers (<code>:9200</code>), USB-NCM tethered boards, USB Boot ROM targets, and removable disks asynchronously without ever blocking the UI.</li>
  <li><strong>Command Palette (<code>Ctrl+K</code> / <code>⌘K</code>):</strong> Click the centered top bar search pill or press <code>Ctrl+K</code> to jump instantaneously to any board workspace, tool, Locate blink, or Local Atlas NT4 Server toggle.</li>
  <li><strong>On-Board Web Mode (<code>:5800</code>):</strong> Every HeliOS board serves the exact same Atlas UI at <code>http://&lt;hostname&gt;.local:5800</code> — adapting automatically into a focused Single-Board Cockpit on standalone units or full Fleet Hub on multi-board robots.</li>
</ul>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Port / Link</th><th>Service</th><th>Recommended FRC Static Plan (Team 1234)</th></tr></thead>
    <tbody>
      <tr><td><code>:9200</code> / SHM</td><td>Orion control, topics &amp; PDLib</td><td>SystemCore <code>10.12.34.2</code> · Raze <code>10.12.34.11–19</code></td></tr>
      <tr><td><code>:5800</code></td><td>On-Board Atlas Web UI</td><td><code>http://raze-front.local:5800</code></td></tr>
      <tr><td><code>:5810</code></td><td>WPILib NT4 Broker</td><td>SystemCore NT4 or Atlas Local NT4 Server</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`atlas-cameras`,domain:`atlas`,title:`Camera Controls & Recording`,lead:`Tune OV9782 global-shutter exposure, analog gain, 3A/ISP controls, resolution/FPS modes, hot-plug USB cameras, and styx-record MCAP clips.`,keywords:[`cameras`,`exposure`,`gain`,`isp`,`3a`,`ov9782`,`styx-record`,`mcap`,`motion blur`],heroMedia:{file:`ui-cameras.webp`,alt:`Atlas Camera Controls workspace`,caption:`Atlas Cameras studio — live stream preview, sensor mode selector, manual exposure/gain sliders, and ISP controls.`,badge:`Atlas UI`},sections:[{id:`exposure-and-recording`,heading:`Eliminating Motion Blur & Capturing MCAP Clips`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Control</th><th>AprilTag Localization</th><th>Driver / Game-Piece View</th></tr></thead>
    <tbody>
      <tr><td>Auto-Exposure (3A)</td><td><strong>OFF (Manual)</strong></td><td>ON (bounded)</td></tr>
      <tr><td>Exposure (µs)</td><td><code>600 – 2000 µs</code></td><td><code>4000 – 12000 µs</code></td></tr>
      <tr><td>Analog Gain</td><td><code>3.0 – 10.0 dB</code></td><td><code>1.0 – 4.0 dB</code></td></tr>
      <tr><td>Mode</td><td><code>1280×800 @ 60–120 FPS</code></td><td><code>640×480 @ 30 FPS</code></td></tr>
    </tbody>
  </table>
</div>
<p>Record synchronized camera frames, IMU samples, and detections with <code>styx-record</code> for offline algorithm tuning:</p>`,code:{title:`Capture a 30-second synchronized MCAP replay clip`,tabs:[{lang:`bash`,label:`Board Terminal`,code:`styx-record --duration 30s --topics styx.source,lemnos.imu,detections \\
  --out /data/recordings/practice-match-04.mcap`}]}}]},{id:`atlas-calibration`,domain:`atlas`,title:`Intrinsic Calibration & Extrinsic Mounting`,lead:`Calibrate lens intrinsics with ChArUco boards to < 0.35 px RMS, configure WPILib FLU camera mounts, and verify alignment with 1-click Mount Solve.`,keywords:[`calibration`,`charuco`,`rms`,`intrinsics`,`extrinsics`,`flu`,`mount solve`,`coordinate frame`],sections:[{id:`intrinsic-studio`,heading:`Intrinsic Lens Calibration Studio`,html:`
<p>Print a rigid 1:1 ChArUco sheet from Atlas, lock manual focus/exposure, capture 15–25 tilted views spanning all four image corners, and click <strong>Solve Intrinsics</strong>. Aim for mean reprojection RMS <strong>&lt; 0.35 px</strong> (re-capture if &gt; 1.0 px).</p>`,media:[{file:`ui-calibration.webp`,alt:`Atlas Camera Calibration Studio`,caption:`Atlas Calibration Studio — live ChArUco detection overlay, coverage tracking, and per-resolution intrinsic solve.`,badge:`Atlas UI`}],visual:{id:`calibrationCoverage`,caption:`Figure 8 — Corner/tilt capture coverage and reprojection RMS quality thresholds.`}},{id:`extrinsic-mounting`,heading:`Extrinsic Camera Mounting (WPILib FLU) & 1-Click Mount Solve`,html:`
<p>Atlas, HeliOS, and PDLib follow WPILib's right-handed <strong>FLU</strong> convention: <strong>+X Forward</strong> (red), <strong>+Y Left</strong> (green), <strong>+Z Up</strong> (blue). Positive pitch tilts the camera nose <em>downward</em> (an upward-angled AprilTag camera has <em>negative</em> pitch); positive yaw turns counter-clockwise (left).</p>`,media:[{file:`robot-rig-3d.webp`,alt:`3D robot rig showing SystemCore, mounted Raze cameras, and RGB FLU coordinate axes`,caption:`Robot extrinsic coordinate rig — SystemCore deck, front/rear Raze mounts, and WPILib FLU axes (+X red, +Y green, +Z blue).`,badge:`3D Rig Render`}],visual:{id:`fluCoordinates`,caption:`Figure 9 — WPILib FLU axes, camera extrinsic mount vector, and Tag → Robot → Field transform chain.`}}]},{id:`atlas-pipelines`,domain:`atlas`,title:`Pipelines Studio & Heatmap`,lead:`Build zero-allocation Daedalus / Eidos vision graphs, drag typed nodes from the categorized palette, deploy hot to daedalusd, and profile microsecond timings.`,keywords:[`pipelines`,`graph`,`nodes`,`heatmap`,`daedalusd`,`eidos`,`timing`,`deploy`],heroMedia:{file:`ui-pipelines.webp`,alt:`Atlas Pipelines Visual Graph Editor and Nodes Palette`,caption:`Atlas Pipelines Studio — Graph mode with categorized Nodes drawer, typed port wiring, parameter inspector, and live timing telemetry.`,badge:`Atlas UI`},sections:[{id:`graph-editing-workflow`,heading:`Composing, Profiling & Hot-Deploying Vision Graphs`,html:`
<ol class="pd-steps">
  <li><strong>Pick a preset or start in Graph mode:</strong> Clone any built-in preset (<code>apriltag-live</code>, <code>stereo-mapping-3d-live</code>) or wire custom nodes from the left <em>Nodes</em> palette.</li>
  <li><strong>Edit sliders &amp; text params:</strong> Tune numeric thresholds, dropdown modes, or string targets (MJPEG URLs, NT4 table names, Orion peer IDs) in the inspector.</li>
  <li><strong>Click Apply:</strong> Hot-swaps the compiled graph inside <code>daedalusd</code> with zero board reboot and zero steady-state heap allocations.</li>
  <li><strong>Inspect the Heatmap:</strong> Watch per-node microsecond timings to keep full-frame pipeline latency well under 10 ms.</li>
</ol>`}]},{id:`atlas-localization`,domain:`atlas`,title:`3D Localization Studio`,lead:`Inspect live 6-DOF robot poses, AprilTag sightlines, camera frustums, and stereo/mono 3D point clouds across Field Space, Robot Space, and Tag Space.`,keywords:[`localization`,`3d`,`field space`,`robot space`,`tag space`,`point cloud`,`depth`,`apriltag`],sections:[{id:`three-3d-modes`,heading:`Field Space, Robot Space & Tag Space`,html:`
<p>Switch seamlessly between three synchronized 3D reference frames to isolate optical PnP noise, mount extrinsics, and full-field multi-camera convergence independently:</p>`,media:[{file:`ui-localization-field.webp`,alt:`Atlas 3D Localization Field Space`,caption:`Field Space — WPILib blue-origin field map, 3D robot pose, AprilTag sightlines, and accumulated 3D map cloud.`,badge:`Field Space`},{file:`ui-localization-robot.webp`,alt:`Atlas 3D Localization Robot Space`,caption:`Robot Space — robot chassis with SystemCore deck, camera frustum, live stereo depth cloud, and HUD point-count stats.`,badge:`Robot Space`}]}]},{id:`atlas-led-studio`,domain:`atlas`,title:`LED Studio`,lead:`Author multi-zone addressable LED animations with Ring/Strip/Dual-Rail/Matrix layouts, 15 procedural effects, Gamma 2.2 & RGBW, Pixel Painter, Timeline baking, and PDLib code export.`,keywords:[`led studio`,`ring`,`strip`,`matrix`,`segments`,`gamma`,`rgbw`,`pixel painter`,`timeline`,`export`],heroMedia:{file:`ui-led-studio.webp`,alt:`Atlas Pro LED Studio workspace`,caption:`Atlas LED Studio — interactive 16-LED Ring canvas, multi-zone segment stack, 15 procedural effects, Pixel Painter, scrubbable Timeline, and PDLib export.`,badge:`Atlas UI`},sections:[{id:`led-studio-highlights`,heading:`Studio Capabilities`,html:`
<div class="pd-grid">
  <div class="pd-card"><h4>4 Geometry Layouts</h4><p>Ring (auto-syncs Raze pixel count), Linear Strip, Dual Chassis Rail, and 2D Matrix.</p></div>
  <div class="pd-card"><h4>Multi-Zone Segments</h4><p>Partition one strip into independent address ranges with separate effects, speeds, and palettes.</p></div>
  <div class="pd-card"><h4>Gamma 2.2 &amp; RGBW</h4><p>Smooth perceptual brightness fades and true white-channel extraction for SK6812 LEDs.</p></div>
  <div class="pd-card"><h4>Painter, Timeline &amp; Codegen</h4><p>Frame-by-frame Pixel Painter (Undo/Redo + FRC swatches), Bake Steps (4–24), live 5–30 Hz preview, and PDLib code export.</p></div>
</div>`}]},{id:`atlas-dashboards`,domain:`atlas`,title:`Elastic, Glass & NT4 /CameraPublisher`,lead:`Auto-published /CameraPublisher/<hostname>/streams for Elastic and Glass, ?fps= FMS bandwidth pacing, Local Atlas NT4 Server, and Telemetry Grid.`,keywords:[`elastic`,`glass`,`nt4`,`camerapublisher`,`fps`,`fms`,`bandwidth`,`telemetry grid`],sections:[{id:`elastic-streaming`,heading:`Automatic /CameraPublisher Discovery & ?fps= Pacing`,html:`
<p>HeliOS automatically publishes WPILib <code>/CameraPublisher/&lt;hostname&gt;/streams</code> topics to the configured NT4 broker so Elastic and Glass display every camera with zero manual URLs. Append <code>?fps=15</code> to stay comfortably inside the 4 Mbps FMS radio budget while keeping internal vision processing at 60–120 FPS.</p>`,visual:{id:`elasticCameraPublisher`,caption:`Figure 10 — HeliOS MJPEG streaming into NT4 /CameraPublisher, Elastic Dashboard, and Atlas Telemetry Grid.`}}]},{id:`atlas-diagnostics`,domain:`atlas`,title:`Logs, Diagnostics Export (.zip) & Recovery`,lead:`Capture complete 1-click support bundles (.zip) with app logs, board systemd journals, and pstore crash dumps, plus atlas doctor and emergency recovery.`,keywords:[`diagnostics`,`zip`,`logs`,`systemd`,`pstore`,`doctor`,`last-boot`,`recovery`],heroMedia:{file:`ui-diagnostics.webp`,alt:`Atlas Logs and Export Diagnostics screen`,caption:`Atlas Logs screen — live filtered app diagnostics, breadcrumbs, and 1-click Export Diagnostics (.zip).`,badge:`Atlas UI`},sections:[{id:`diag-bundle-and-cli`,heading:`1-Click Support Bundles & Pit-Crew CLI Triage`,html:`
<p>Click <strong>Export Diagnostics (.zip)</strong> in <em>Tools → Atlas Logs</em>, <em>Settings</em>, or via <code>Ctrl+K</code> to archive Atlas session logs, board <code>systemd</code> journals (<code>lemnosd</code>, <code>styx</code>, <code>daedalusd</code>), kernel <code>pstore</code> crash dumps, INA238 power/brownout history, and trust/signature reports in one file.</p>`,visual:{id:`diagnosticsFlow`,caption:`Figure 11 — Diagnostics .zip contents, CLI inspection tools, and four-tier board recovery.`},code:{title:`Essential pit-crew diagnostic & recovery commands`,tabs:[{lang:`bash`,label:`Atlas CLI`,code:`atlas doctor                      # Check USB rules, ports & Orion discovery
atlas last-boot raze-front        # Inspect prior watchdog reset / kernel pstore
atlas logs raze-front --unit daedalusd --follow
atlas slot switch raze-front      # Instant rollback to previous A/B slot`}]}}]}],r=[{id:`presets`,domain:`nodes`,title:`Built-In Vision Presets`,lead:`Five production-ready HeliOS presets ready to run in one click or clone into Graph mode: apriltag-live, mapping-3d-live, mono-depth-live, stereo-depth-live, and stereo-mapping-3d-live.`,keywords:[`presets`,`apriltag-live`,`mapping-3d-live`,`mono-depth-live`,`stereo-depth-live`,`stereo-mapping-3d-live`],sections:[{id:`preset-blueprints`,heading:`Preset Graph Topologies`,html:`<p>Select any preset from <strong>Board → Pipelines</strong> to deploy immediately, or click <em>Graph</em> to inspect and customize individual stages:</p>`,visual:{id:`pipelinePresets`,caption:`Figure 12 — Node-graph topologies for apriltag-live (top) and stereo-mapping-3d-live (bottom).`}},{id:`preset-table`,heading:`All 5 Built-In Presets Compared`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Preset ID</th><th>Inputs Required</th><th>Core Nodes</th><th>Best Use Case</th></tr></thead>
    <tbody>
      <tr><td><code>apriltag-live</code></td><td>1× calibrated CSI/USB camera + onboard IMU</td><td><code>styx.source</code> → <code>eidos:apriltag</code> → <code>eidos:localization.imu_fuse</code></td><td>Primary competition FRC 6-DOF field localization at 60–120 FPS.</td></tr>
      <tr><td><code>mono-depth-live</code></td><td>1× calibrated camera</td><td><code>styx.source</code> → monocular depth estimator → <code>eidos:export.depth_json</code></td><td>Single-camera obstacle range visualization in Robot Space.</td></tr>
      <tr><td><code>stereo-depth-live</code></td><td>Dual sync cameras or SBS stereo USB</td><td><code>styx.stereo_source</code> / <code>split_sbs</code> → <code>eidos:depth.stereo</code> → <code>export.depth_json</code></td><td>Real-time metric disparity &amp; dense colored 3D depth cloud in Robot Space.</td></tr>
      <tr><td><code>mapping-3d-live</code></td><td>Depth cloud + 6-DOF pose</td><td><code>eidos:dense.map</code> + <code>eidos:mapping.live_map</code> → <code>export.map_json</code></td><td>Accumulating a world-aligned 3D field obstacle map from live poses.</td></tr>
      <tr><td><code>stereo-mapping-3d-live</code></td><td>Stereo pair + AprilTag / IMU pose</td><td><code>depth.stereo</code> + <code>apriltag</code> + <code>mapping.live_map</code> → <code>export.depth_json</code> &amp; <code>export.map_json</code></td><td>Simultaneous Robot Space live depth cloud AND Field Space 3D reconstruction.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-sources`,domain:`nodes`,title:`Sources & External Feeds`,lead:`Ingest native CSI/USB cameras, stereo pairs, remote HTTP MJPEG streams, Limelight NT4 tables, PhotonVision poses, and peer Orion nodes.`,keywords:[`sources`,`styx.source`,`styx.second`,`styx.stereo_source`,`styx.mjpeg_source`,`limelight`,`photonvision`,`orion_pose_source`,`orion_imu_source`],sections:[{id:`sources-reference`,heading:`Source Nodes Reference`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Outputs</th><th>Key Parameters</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>styx.source</code></td><td><code>frame: Frame</code></td><td><code>camera</code>, <code>mode</code>, <code>exposure_us</code></td><td>Primary CSI (OV9782) or default USB UVC camera capture.</td></tr>
      <tr><td><code>styx.second</code></td><td><code>frame: Frame</code></td><td><code>camera</code>, <code>mode</code></td><td>Secondary hot-plug USB UVC or second CSI camera on the same board.</td></tr>
      <tr><td><code>styx.stereo_source</code></td><td><code>left: Frame</code>, <code>right: Frame</code></td><td><code>left_cam</code>, <code>right_cam</code>, <code>sync_ms</code></td><td>Synchronized dual-camera stereo pair feeding disparity/depth nodes.</td></tr>
      <tr><td><code>styx.mjpeg_source</code></td><td><code>frame: Frame</code></td><td><code>url</code>, <code>max_fps</code>, <code>timeout_ms</code></td><td>Pulls any HTTP MJPEG feed (e.g. PhotonVision <code>:1182/stream.mjpg</code> or peer Raze <code>:5800</code>) for centralized processing.</td></tr>
      <tr><td><code>helios.nt4_limelight_source</code></td><td><code>pose: Pose</code>, <code>detections</code></td><td><code>table</code>, <code>min_tags</code>, <code>max_ambiguity</code></td><td>Reads Limelight <code>botpose_wpiblue</code> / MegaTag2 from NT4 with tag-count &amp; ambiguity filtering.</td></tr>
      <tr><td><code>helios.nt4_photonvision_source</code></td><td><code>pose: Pose</code>, <code>detections</code></td><td><code>camera_name</code>, <code>max_ambiguity</code>, <code>min_area</code></td><td>Subscribes to PhotonVision NT4 <code>struct:Pose3d</code> &amp; targets for multi-camera fusion.</td></tr>
      <tr><td><code>helios.orion_pose_source</code></td><td><code>pose: Pose</code></td><td><code>peer_id</code>, <code>topic</code></td><td>Imports a solved 6-DOF pose from a peer Raze board or SystemCore odometry over Orion.</td></tr>
      <tr><td><code>helios.orion_imu_source</code></td><td><code>orientation: Pose</code>, <code>gyro: Scalar</code></td><td><code>peer_id</code>, <code>topic</code></td><td>Streams high-rate IMU orientation and angular rate from SystemCore or another Raze board.</td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Example URL & topic values for external sources`,tabs:[{lang:`json`,label:`Node Params`,code:`{
  "styx.mjpeg_source": {
    "url": "http://photonvision.local:1182/stream.mjpg",
    "max_fps": 30,
    "timeout_ms": 2000
  },
  "helios.nt4_limelight_source": {
    "table": "limelight-front",
    "min_tags": 1,
    "max_ambiguity": 0.25
  },
  "helios.nt4_photonvision_source": {
    "camera_name": "rear_ov9281",
    "max_ambiguity": 0.20
  }
}`}]}}]},{id:`nodes-filters`,domain:`nodes`,title:`Filters & Preprocessing`,lead:`Interactive CV workbench and reference for Gaussian blur, median denoise, Sobel gradients, Canny edges, pyramid downscaling, and radial undistortion.`,keywords:[`filters`,`gaussian`,`median`,`sobel`,`canny`,`pyramid`,`undistort`,`preprocessing`,`cv`,`visualizer`],sections:[{id:`interactive-filters`,heading:`Interactive Before → After Filter Visualizer`,html:`<p>Click any operation below and drag the parameter slider to inspect live pixel-level transformations on a synthetic FRC AprilTag + game-piece frame:</p>`,widget:`cv-filters-demo`},{id:`filters-table`,heading:`Filter & Preprocessing Nodes Reference`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Key Parameters</th><th>When to Use</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:filter.gaussian</code></td><td><code>frame → frame</code></td><td><code>sigma</code>, <code>kernel_size</code></td><td>Smooth sensor grain before color masking or Canny edge detection.</td></tr>
      <tr><td><code>eidos:filter.median</code></td><td><code>frame → frame</code></td><td><code>ksize</code> (3 or 5)</td><td>Remove impulsive hot-pixel or salt-and-pepper noise without blurring tag edges.</td></tr>
      <tr><td><code>eidos:filter.sobel</code></td><td><code>frame → frame</code></td><td><code>ksize</code>, <code>scale</code></td><td>Extract directional intensity gradients for custom field-line or alignment detectors.</td></tr>
      <tr><td><code>eidos:filter.canny</code></td><td><code>frame → mask</code></td><td><code>low_thresh</code>, <code>high_thresh</code></td><td>Generate crisp 1-pixel binary edge maps for quad, circle, or polygon fitters.</td></tr>
      <tr><td><code>eidos:filter.pyramid_down</code></td><td><code>frame → frame</code></td><td><code>levels</code> (1–3)</td><td>Halve width &amp; height per level (4× fewer pixels) for ultra-low-latency blob tracking.</td></tr>
      <tr><td><code>eidos:calib.undistort</code></td><td><code>frame → frame</code></td><td><code>alpha</code> (crop vs full FOV)</td><td>Straighten wide-angle barrel distortion when downstream nodes assume a pinhole image.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-color-morphology`,domain:`nodes`,title:`Color, Thresholding & Morphology`,lead:`Interactive visualizer and reference for HSV color masking, Otsu/adaptive thresholding, erode, dilate, morphological open/close, and blob contour extraction.`,keywords:[`hsv`,`color`,`threshold`,`otsu`,`erode`,`dilate`,`morphology`,`open`,`close`,`contours`,`blobs`,`centroid`],sections:[{id:`interactive-color-morph`,heading:`Interactive Color & Morphology Pipeline Visualizer`,html:`<p>Step through every stage of an FRC game-piece detector below. Drag <strong>Target Hue</strong> from <code>24°</code> (orange) toward <code>220°</code> (blue) to watch the mask switch targets cleanly:</p>`,widget:`cv-color-morph-demo`},{id:`color-morph-table`,heading:`Color, Thresholding & Morphology Nodes Reference`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Key Parameters</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:color.hsv_threshold</code></td><td><code>frame → mask</code></td><td><code>h_min/max</code>, <code>s_min/max</code>, <code>v_min/max</code></td><td>Fast hue-selective game-piece masking (tune visually in <em>Tools → Color Calibration</em>).</td></tr>
      <tr><td><code>eidos:threshold.otsu</code></td><td><code>frame → mask</code></td><td><code>invert</code></td><td>Automatic bimodal luminance thresholding for high-contrast targets.</td></tr>
      <tr><td><code>eidos:threshold.adaptive</code></td><td><code>frame → mask</code></td><td><code>block_size</code>, <code>c_offset</code></td><td>Handles uneven arena spotlight gradients across the image.</td></tr>
      <tr><td><code>eidos:morph.erode</code></td><td><code>mask → mask</code></td><td><code>radius</code>, <code>iterations</code></td><td>Shrinks mask edges to delete isolated background speckles.</td></tr>
      <tr><td><code>eidos:morph.dilate</code></td><td><code>mask → mask</code></td><td><code>radius</code>, <code>iterations</code></td><td>Expands mask regions to bridge broken target silhouettes.</td></tr>
      <tr><td><code>eidos:morph.open</code></td><td><code>mask → mask</code></td><td><code>radius</code></td><td>Erode → Dilate: wipes speckle noise while preserving true target size.</td></tr>
      <tr><td><code>eidos:morph.close</code></td><td><code>mask → mask</code></td><td><code>radius</code></td><td>Dilate → Erode: fills internal glare pinholes inside game pieces.</td></tr>
      <tr><td><code>eidos:contours.extract</code></td><td><code>mask → detections</code></td><td><code>min_area</code>, <code>aspect_min/max</code>, <code>sort_by</code></td><td>Extracts filtered bounding boxes, centroids, target yaw/pitch, and area rankings.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-fiducials`,domain:`nodes`,title:`AprilTag & Fiducial Detectors`,lead:`Five-stage AprilTag 36h11 / 16h5 / ArUco detection, subpixel corner refinement, IPPE planar 6-DOF pose estimation, and multi-tag field solving.`,keywords:[`apriltag`,`36h11`,`16h5`,`aruco`,`fiducial`,`ippe`,`sqpnp`,`ambiguity`,`decimate`,`subpixel`],sections:[{id:`apriltag-stages`,heading:`5-Stage Fiducial Pipeline`,html:`<p><code>eidos:apriltag</code> executes quad detection, bit decoding, subpixel refinement, IPPE 6-DOF pose solve, and joint multi-tag field solving inside a single zero-allocation steady-state pass.</p>`,visual:{id:`apriltagPipeline`,caption:`Figure 13 — Quad detection, bit decoding, subpixel refinement, IPPE 6-DOF solve, and multi-tag field solve.`}},{id:`apriltag-tuning`,heading:`Key Parameters & Tuning Tradeoffs`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Guidance</th></tr></thead>
    <tbody>
      <tr><td><code>family</code></td><td><code>36h11</code></td><td>Standard FRC competition family (also supports <code>16h5</code> and <code>ArUco</code>).</td></tr>
      <tr><td><code>tag_size_m</code></td><td><code>0.1651</code> (6.5 in)</td><td>Verify each season's official FRC manual tag inner black-square dimension.</td></tr>
      <tr><td><code>quad_decimate</code></td><td><code>1.0</code> or <code>2.0</code></td><td><code>2.0</code> runs ~3× faster for near/mid tags; <code>1.0</code> maximizes detection range past 4.5 m.</td></tr>
      <tr><td><code>refine_edges</code></td><td><code>true</code></td><td>Always keep enabled — subpixel corner refinement cuts 6-DOF distance jitter by &gt; 5×.</td></tr>
      <tr><td><code>max_ambiguity</code></td><td><code>0.20</code></td><td>Rejects single-tag poses whose secondary IPPE solution is nearly as plausible as the primary.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-stereo-slam`,domain:`nodes`,title:`Stereo Depth & 3D Reconstruction`,lead:`Split side-by-side stereo feeds, compute metric SGBM disparity and inverse depth, build live Robot Space point clouds, and integrate Field Space 3D maps.`,keywords:[`stereo`,`depth`,`sgbm`,`split_sbs`,`point cloud`,`slam`,`live_map`,`dense.map`,`export.depth_json`,`export.map_json`],sections:[{id:`stereo-nodes-flow`,heading:`Stereo Depth & 3D Mapping Nodes Reference`,html:`<p>Stereo depth recovers metric distance <code>Z = (f · B) / d</code> directly from horizontal pixel disparity <code>d</code> between rectified left and right cameras.</p>`,visual:{id:`stereoSlam`,caption:`Figure 14 — Synchronized L|R stereo frames through SGBM disparity into Robot Space & Field Space 3D maps.`}},{id:`stereo-table`,heading:`Node Parameters & Outputs`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Key Parameters</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:stereo.split_sbs</code></td><td><code>frame → left, right</code></td><td><code>swap_lr</code>, <code>crop_px</code></td><td>Splits a horizontal side-by-side stereo USB stream into separate L &amp; R frames.</td></tr>
      <tr><td><code>eidos:depth.stereo</code></td><td><code>left, right → depth</code></td><td><code>num_disparities</code>, <code>block_size</code>, <code>uniqueness</code></td><td>SGBM disparity and calibrated metric depth map.</td></tr>
      <tr><td><code>eidos:dense.map</code></td><td><code>depth, frame → cloud</code></td><td><code>min_z_m</code>, <code>max_z_m</code>, <code>stride</code></td><td>Back-projects RGB + depth pixels into a metric 3D point cloud.</td></tr>
      <tr><td><code>eidos:mapping.live_map</code></td><td><code>cloud, pose → map</code></td><td><code>voxel_m</code>, <code>max_points</code>, <code>decay_s</code></td><td>Integrates posed clouds into a persistent Field Space voxelized 3D map.</td></tr>
      <tr><td><code>eidos:export.depth_json</code></td><td><code>cloud → topic</code></td><td><code>max_points</code>, <code>hz</code></td><td>Streams live Robot Space depth clouds to Atlas 3D (with HUD point count).</td></tr>
      <tr><td><code>eidos:export.map_json</code></td><td><code>map → topic</code></td><td><code>max_points</code>, <code>hz</code></td><td>Streams accumulated Field Space 3D reconstruction clouds to Atlas 3D.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-fusion-sensors`,domain:`nodes`,title:`Localization Fusion & Hardware Sensors`,lead:`Combine multiple cameras, PhotonVision, Limelight, and high-rate Lemnos IMU sensors with Mahalanobis outlier gating and IMU heading coasting.`,keywords:[`fusion`,`imu_fuse`,`multi_pose_fuse`,`lemnos.imu`,`lemnos.orientation`,`lemnos.magnetometer`,`lemnos.power`,`lemnos.thermal`,`lemnos.lights`],sections:[{id:`fusion-nodes-ref`,heading:`Fusion & Lemnos Hardware Sensor Nodes`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Outputs</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:localization.imu_fuse</code></td><td><code>robot_pose: Pose</code></td><td>Fuses single-board AprilTag poses with the onboard BMI088 IMU orientation.</td></tr>
      <tr><td><code>eidos:localization.multi_pose_fuse</code></td><td><code>robot_pose: Pose</code></td><td>Fuses N native + external poses (Limelight, PhotonVision, peer Orion) + IMU with Mahalanobis outlier gating.</td></tr>
      <tr><td><code>lemnos.imu</code></td><td><code>accel</code>, <code>gyro</code></td><td>Raw high-rate BMI088 accelerometer (m/s²) and gyroscope (rad/s).</td></tr>
      <tr><td><code>lemnos.orientation</code></td><td><code>quat</code>, <code>euler</code></td><td>Mahony-fused 3D orientation quaternion and roll/pitch/yaw angles.</td></tr>
      <tr><td><code>lemnos.magnetometer</code></td><td><code>mag</code></td><td>BMM150 3-axis magnetic field vector (µT).</td></tr>
      <tr><td><code>lemnos.power</code></td><td><code>volts</code>, <code>amps</code>, <code>watts</code></td><td>INA238 bus voltage, current draw, and power telemetry.</td></tr>
      <tr><td><code>lemnos.thermal</code></td><td><code>temp_c</code></td><td>CM5 SoC and enclosure thermal sensors.</td></tr>
      <tr><td><code>lemnos.lights</code></td><td><em>action sink</em></td><td>Drives the 16-LED SK6812 ring (Layer 2) directly from vision state.</td></tr>
      <tr><td><code>lemnos.catalog / read / write</code></td><td><em>generic I/O</em></td><td>Enumerates and reads/writes any Lemnos hardware attribute on the board.</td></tr>
    </tbody>
  </table>
</div>`,visual:{id:`multiSourceFusion`,caption:`Figure 15 — Multi-source pose + IMU fusion topology feeding SystemCore, PDLib, and Atlas 3D.`}}]},{id:`custom-outputs`,domain:`nodes`,title:`Custom Output Ports (<resource>.outputs)`,lead:`Wire any custom Daedalus node output to the Host Bridge so PDLib reads typed doubles, booleans, longs, and JSON directly via pipeline.output("port").`,keywords:[`custom outputs`,`outputs`,`host bridge`,`port`,`portsignal`,`daedalus`,`algae-detector`,`centroid_x`],sections:[{id:`publishing-custom-ports`,heading:`Exposing Custom Signals to Robot Code`,html:`
<ol class="pd-steps">
  <li>In <strong>Pipelines → Graph</strong>, wire any scalar, boolean, string, or structured output pin into the <strong>Host Output</strong> sink node and name the port (for example <code>algae_x</code>, <code>algae_seen</code>, or <code>centroid_x</code>).</li>
  <li>Click <strong>Apply</strong>. HeliOS publishes the port map automatically on Orion topic <code>&lt;resource&gt;.outputs</code>.</li>
  <li>Bind the named pipeline and port in PDLib using <code>pipeline.output("algae_x")</code> and read with chainable <code>.refresh()</code> freshness &amp; fail-loud guards:</li>
</ol>`,code:{title:`Reading custom Daedalus output ports via PDLib PortSignal`,tabs:[{lang:`java`,label:`Java`,code:`import ca.pd.lib.*;

Pipeline algae = new Pipeline("raze-front", "algae-detector");
PortSignal algaeX = algae.output("algae_x");
PortSignal algaeSeen = algae.output("algae_seen");

if (algaeX.refresh().hasUpdated() && algaeSeen.refresh().isFresh(0.15)) {
  if (algaeSeen.asBooleanOrThrow()) {
    double cx = algaeX.asDoubleOrThrow();
    double ageMs = algaeX.ageMs();
  }
}`},{lang:`cpp`,label:`C++20`,code:`#include <pdlib/pdlib.hpp>

pdlib::Pipeline algae{"raze-front", "algae-detector"};
auto algaeX = algae.Output("algae_x");
auto algaeSeen = algae.Output("algae_seen");

if (algaeX.Refresh().HasUpdated() && algaeSeen.Refresh().IsFresh(0.15)) {
  if (algaeSeen.AsBoolOrThrow()) {
    double cx = algaeX.AsDoubleOrThrow();
  }
}`},{lang:`python`,label:`Python`,code:`import pdlib

algae = pdlib.Pipeline("raze-front", "algae-detector")
algae_x = algae.output("algae_x")
algae_seen = algae.output("algae_seen")

if algae_x.refresh().has_updated() and algae_seen.refresh().is_fresh(0.15):
    if algae_seen.as_bool(strict=True):
        cx = algae_x.as_float(strict=True)`},{lang:`rust`,label:`Rust`,code:`use pdlib::Pipeline;

let algae = Pipeline::new("raze-front", "algae-detector");
let algae_x = algae.output("algae_x");
if let Ok(cx) = algae_x.refresh().require_f64() {
    println!("algae_x={cx:.1} age={:.3}s", algae_x.age_seconds());
}`}]}}]}],i=[{id:`pdlib-install`,domain:`pdlib`,title:`Installation & VendorDeps`,lead:`Install PDLib on WPILib 2027 SystemCore (linuxarm64), 2026 roboRIO (linuxathena), desktop simulation, Python RobotPy, or Rust Cargo.`,keywords:[`pdlib`,`install`,`vendordep`,`PDLib-2027.json`,`PDLib-2026.json`,`gradle`,`cmake`,`pip`,`cargo`,`systemcore`,`roborio`],sections:[{id:`vendordep-urls`,heading:`WPILib VendorDeps (Java & C++20)`,html:`
<p>In VS Code WPILib, run <em>Manage Vendor Libraries → Install new libraries (online)</em> using the official JSON URL for your controller target, or drop the file directly into <code>vendordeps/</code>:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Target</th><th>File</th><th>Platforms Included</th><th>Artifacts</th></tr></thead>
    <tbody>
      <tr><td><strong>2027 WPILib SystemCore</strong></td><td><code>vendordeps/PDLib-2027.json</code></td><td><code>linuxarm64</code>, <code>linuxx86-64</code>, <code>osxuniversal</code>, <code>windowsx86-64</code></td><td><code>ca.pd.lib:pdlib-core-java</code>, <code>ca.pd.lib:pdlib-wpilib-java</code>, <code>pdlib-cpp</code>, <code>pdlib-native</code></td></tr>
      <tr><td><strong>2026 roboRIO</strong></td><td><code>vendordeps/PDLib-2026.json</code></td><td><code>linuxathena</code>, <code>linuxx86-64</code>, <code>osxuniversal</code>, <code>windowsx86-64</code></td><td><code>ca.pd.lib:pdlib-core-java</code>, <code>ca.pd.lib:pdlib-wpilib-java</code>, <code>pdlib-cpp</code>, <code>pdlib-native</code></td></tr>
    </tbody>
  </table>
</div>`,code:{title:`VendorDep JSON, CMake, Python & Rust setup`,tabs:[{lang:`json`,label:`PDLib-2027.json (SystemCore)`,code:`{
  "fileName": "PDLib-2027.json",
  "name": "PDLib",
  "version": "2027.0.1.0",
  "frcYear": "2027",
  "uuid": "8b7e4c10-2d4f-4a8e-9b1c-70d11b002027",
  "mavenUrls": ["https://maven.prometheusdynamics.ca/releases"],
  "jsonUrl": "https://raw.githubusercontent.com/Prometheus-Dynamics/PDLib/refs/heads/next/vendordeps/PDLib-2027.json",
  "javaDependencies": [
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-core-java", "version": "2027.0.1.0" },
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-wpilib-java", "version": "2027.0.1.0" }
  ],
  "jniDependencies": [
    {
      "groupId": "ca.pd.lib",
      "artifactId": "pdlib-native",
      "version": "2027.0.1.0",
      "isJar": false,
      "skipInvalidPlatforms": true,
      "validPlatforms": ["linuxarm64", "linuxx86-64", "osxuniversal", "windowsx86-64"]
    }
  ],
  "cppDependencies": [
    {
      "groupId": "ca.pd.lib",
      "artifactId": "pdlib-cpp",
      "version": "2027.0.1.0",
      "libName": "pdlib",
      "headerClassifier": "headers",
      "sharedLibrary": true,
      "skipInvalidPlatforms": true,
      "binaryPlatforms": ["linuxarm64", "linuxx86-64", "osxuniversal", "windowsx86-64"]
    }
  ]
}`},{lang:`json`,label:`PDLib-2026.json (roboRIO)`,code:`{
  "fileName": "PDLib-2026.json",
  "name": "PDLib",
  "version": "2026.0.1.0",
  "frcYear": "2026",
  "uuid": "8b7e4c10-2d4f-4a8e-9b1c-70d11b002026",
  "mavenUrls": ["https://maven.prometheusdynamics.ca/releases"],
  "jsonUrl": "https://raw.githubusercontent.com/Prometheus-Dynamics/PDLib/refs/heads/next/vendordeps/PDLib-2026.json",
  "javaDependencies": [
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-core-java", "version": "2026.0.1.0" },
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-wpilib-java", "version": "2026.0.1.0" }
  ],
  "jniDependencies": [
    {
      "groupId": "ca.pd.lib",
      "artifactId": "pdlib-native",
      "version": "2026.0.1.0",
      "isJar": false,
      "skipInvalidPlatforms": true,
      "validPlatforms": ["linuxathena", "linuxx86-64", "osxuniversal", "windowsx86-64"]
    }
  ],
  "cppDependencies": [
    {
      "groupId": "ca.pd.lib",
      "artifactId": "pdlib-cpp",
      "version": "2026.0.1.0",
      "libName": "pdlib",
      "headerClassifier": "headers",
      "sharedLibrary": true,
      "skipInvalidPlatforms": true,
      "binaryPlatforms": ["linuxathena", "linuxx86-64", "osxuniversal", "windowsx86-64"]
    }
  ]
}`},{lang:`cmake`,label:`CMake (C++20)`,code:`cmake_minimum_required(VERSION 3.20)
set(CMAKE_CXX_STANDARD 20)

find_package(PDLib REQUIRED)
target_link_libraries(robot PRIVATE PDLib::pdlib)`},{lang:`bash`,label:`Python (RobotPy)`,code:`# Install core PDLib + optional RobotPy wpimath geometry converters
pip install pdlib pdlib-wpilib`},{lang:`toml`,label:`Rust (Cargo.toml)`,code:`[dependencies]
pdlib = "2027.0"`}]}}]},{id:`pdlib-concepts`,domain:`pdlib`,title:`Core Concepts & Signal Semantics`,lead:`Zero-ceremony target resolution, multiple named pipelines, chainable .refresh(), freshness & deduplication guards, fail-loud *OrThrow() reads, and pure SI + FLU geometry.`,keywords:[`concepts`,`refresh`,`hasUpdated`,`ageSeconds`,`isFresh`,`sequence`,`orThrow`,`flu`,`si`,`simulation`,`useSimulated`],sections:[{id:`design-pillars`,heading:`Five Core Design Principles`,html:`
<div class="pd-grid">
  <div class="pd-card"><h4>Zero <code>connect()</code> Ceremony</h4><p>A lazy process-global Orion runtime starts automatically on your first device handle. SystemCore auto-selects <code>/run/orion/orion.sock</code> zero-copy SHM; roboRIO/desktop uses <code>orion+tcp://</code>.</p></div>
  <div class="pd-card"><h4>Connect by Any Identifier</h4><p>Pass a friendly name (<code>"raze-front"</code>, <code>"systemcore"</code>), mDNS host (<code>"raze-front.local"</code>), IP (<code>"10.12.34.11"</code>), board ID, or Lemnos topic (<code>"lemnos.power"</code>). Sessions pool per endpoint.</p></div>
  <div class="pd-card"><h4>First-Class Named Pipelines</h4><p>Bind arbitrary simultaneous pipelines on one board: <code>front.pipeline("reef-loc")</code> and <code>new Pipeline("raze-front", "algae-detector")</code>.</p></div>
  <div class="pd-card"><h4>Chainable <code>.refresh()</code> &amp; Fail-Loud</h4><p>Snapshot any signal inline (<code>sig.refresh().getOrThrow()</code>), deduplicate frames via <code>hasUpdated()</code>, enforce <code>isFresh(0.20)</code>, and catch <code>SignalException</code> on stale/disconnected/mismatched data.</p></div>
  <div class="pd-card"><h4>Pure SI + FLU, Zero Lock-In</h4><p>Core uses meters, radians, seconds, and right-handed FLU with zero WPILib dependencies. Thin geometry helpers (<code>PDGeometry</code>, <code>pdlib::wpilib</code>, <code>pdlib_wpilib</code>) convert pure value types only.</p></div>
</div>`,visual:{id:`pdlibLifecycle`,caption:`Figure 16 — Lazy Orion runtime, background lock-free slots, and per-signal .refresh() lifecycle.`}},{id:`signal-status-table`,heading:`SignalStatus Values & Freshness Guards`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Status</th><th>Code</th><th>Meaning</th><th><code>*OrThrow()</code> / <code>require()</code> Behavior</th></tr></thead>
    <tbody>
      <tr><td><code>OK</code></td><td><code>0</code></td><td>Fresh sample within configured stale timeout</td><td>Returns typed value cleanly.</td></tr>
      <tr><td><code>STALE</code></td><td><code>1</code></td><td>Last sample exceeded <code>maxAgeSeconds</code></td><td>Throws <code>SignalException</code> / returns <code>Err(Stale)</code>.</td></tr>
      <tr><td><code>DISCONNECTED</code></td><td><code>2</code></td><td>Orion session to target board dropped</td><td>Throws <code>SignalException</code> / returns <code>Err(Disconnected)</code>.</td></tr>
      <tr><td><code>NOT_AVAILABLE</code></td><td><code>3</code></td><td>No frame received yet or port missing</td><td>Throws <code>SignalException</code> / returns <code>Err(Missing)</code>.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout info">
  <div class="pd-callout-title">Built-In Deterministic Simulation</div>
  Call <code>PDLib.useSimulated()</code> (Java), <code>pdlib::use_simulated()</code> (C++/Rust), or <code>pdlib.use_simulated()</code> (Python) in unit tests or WPILib desktop sim to inject poses, custom port JSON, IMU samples, and scalar readings deterministically with zero hardware attached.
</div>`}]},{id:`pdlib-java`,domain:`pdlib`,title:`Java API Reference & Examples`,lead:`Complete class & method reference for ca.pd.lib.* and ca.pd.lib.wpilib.PDGeometry, plus a full production FRC SwerveDrivePoseEstimator subsystem.`,keywords:[`java`,`ca.pd.lib`,`Raze`,`Pipeline`,`Imu`,`LedRing`,`Sensor`,`PoseSignal`,`PortSignal`,`ImuSignal`,`ScalarSignal`,`PDGeometry`,`PoseEstimate`],sections:[{id:`java-devices`,heading:`Device & Configuration Classes (ca.pd.lib)`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Class</th><th>Constructors &amp; Methods</th></tr></thead>
    <tbody>
      <tr><td><code>PDLib</code></td><td><code>configure(defaultAddress, keyPath, staleTimeoutMs)</code>, <code>useSimulated()</code>, <code>useLive()</code>, <code>simInjectPose(...)</code>, <code>simInjectPortJson(...)</code>, <code>simInjectImu(...)</code>, <code>simInjectScalar(...)</code></td></tr>
      <tr><td><code>Raze</code></td><td><code>new Raze(target)</code>, <code>pipeline(name) → Pipeline</code>, <code>robotPose() → PoseSignal</code>, <code>hasTag(id) → boolean</code>, <code>switchPipeline(name)</code>, <code>setMount(x,y,z,qw,qx,qy,qz)</code>, <code>isConnected()</code>, <code>close()</code></td></tr>
      <tr><td><code>Pipeline</code></td><td><code>new Pipeline(target, pipelineName)</code>, <code>pose() → PoseSignal</code>, <code>poseOn(port) → PoseSignal</code>, <code>output(port) → PortSignal</code>, <code>portsJson() → String</code>, <code>setParamJson(key, valueJson)</code>, <code>activate()</code>, <code>close()</code></td></tr>
      <tr><td><code>Imu</code></td><td><code>new Imu(target)</code>, <code>sample() → ImuSignal</code>, <code>zeroYaw()</code>, <code>close()</code></td></tr>
      <tr><td><code>LedRing</code></td><td><code>new LedRing(target)</code>, <code>setSolid(r, g, b)</code>, <code>setBreathe(r, g, b, periodSeconds)</code>, <code>setRainbow(speedHz)</code>, <code>off()</code>, <code>close()</code></td></tr>
      <tr><td><code>Sensor</code></td><td><code>new Sensor(target)</code>, <code>scalar(field) → ScalarSignal</code>, <code>close()</code></td></tr>
    </tbody>
  </table>
</div>`},{id:`java-signals-types`,heading:`Signals, Value Types & PDGeometry`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Class</th><th>Methods / Public Fields</th></tr></thead>
    <tbody>
      <tr><td><code>PoseSignal</code></td><td><code>refresh()</code>, <code>get()</code>, <code>getOrThrow()</code>, <code>getOrThrow(maxAgeSeconds)</code>, <code>ageSeconds()</code>, <code>ageMs()</code>, <code>isPresent()</code>, <code>isFresh()</code>, <code>isFresh(maxAgeSeconds)</code>, <code>isStale(maxAgeSeconds)</code>, <code>hasUpdated()</code>, <code>sequence()</code>, <code>timestampNs()</code>, <code>timestampSeconds()</code>, <code>status()</code></td></tr>
      <tr><td><code>PortSignal</code></td><td><code>refresh()</code>, <code>asDouble() → OptionalDouble</code>, <code>asDouble(fallback)</code>, <code>asDoubleOrThrow()</code>, <code>asDoubleOrThrow(maxAgeS)</code>, <code>asLongOrThrow()</code>, <code>asBooleanOrThrow()</code>, <code>asJson()</code>, plus all freshness/sequence/status methods</td></tr>
      <tr><td><code>ImuSignal</code></td><td><code>refresh()</code>, <code>get() → ImuSample</code>, <code>getOrThrow()</code>, <code>ageSeconds()</code>, <code>isPresent()</code>, <code>isFresh(maxAgeSeconds)</code>, <code>hasUpdated()</code>, <code>sequence()</code></td></tr>
      <tr><td><code>ScalarSignal</code></td><td><code>refresh()</code>, <code>get() → double</code>, <code>getOrThrow()</code>, <code>ageSeconds()</code>, <code>isPresent()</code>, <code>hasUpdated()</code>, <code>sequence()</code>, <code>timestampNs()</code>, <code>status()</code></td></tr>
      <tr><td><code>PoseEstimate</code></td><td>Fields: <code>pose</code> (<code>Pose3d</code>), <code>timestampNs</code>, <code>ageSeconds</code>, <code>sequence</code>, <code>latencyS</code>, <code>tagCount</code>, <code>avgTagDistM</code>, <code>avgTagArea</code>, <code>ambiguity</code>, <code>status</code> · Methods: <code>timestampSeconds()</code>, <code>isFresh()</code></td></tr>
      <tr><td><code>Pose3d</code></td><td>Fields: <code>x, y, z, qw, qx, qy, qz</code> · <code>Pose3d.fromXyzYaw(x,y,z,yawRad)</code>, <code>yawRad()</code></td></tr>
      <tr><td><code>ImuSample</code></td><td>Fields: <code>qw..qz</code>, <code>rollRad/pitchRad/yawRad</code>, <code>accelX..Z</code>, <code>gyroX..Z</code>, <code>magX..Z</code>, <code>temperatureC</code>, <code>rateHz</code>, <code>ageSeconds</code>, <code>timestampNs</code>, <code>sequence</code>, <code>status</code> · <code>isFresh()</code></td></tr>
      <tr><td><code>PDGeometry</code></td><td><code>ca.pd.lib.wpilib.PDGeometry</code>: <code>toRotation3d(Pose3d)</code>, <code>toPose3d(Pose3d)</code>, <code>toPose2d(Pose3d)</code></td></tr>
    </tbody>
  </table>
</div>`},{id:`java-frc-example`,heading:`Complete FRC Java VisionSubsystem Example`,html:`<p>Real working WPILib example combining AprilTag pose fusion into <code>SwerveDrivePoseEstimator</code>, custom <code>algae-detector</code> port signals, SystemCore IMU, and Raze LED ring feedback:</p>`,code:{title:`RobotVisionExample.java (ca.pd.lib + ca.pd.lib.wpilib.PDGeometry)`,tabs:[{lang:`java`,label:`Java`,code:`package frc.robot;

import ca.pd.lib.Imu;
import ca.pd.lib.ImuSignal;
import ca.pd.lib.LedRing;
import ca.pd.lib.Pipeline;
import ca.pd.lib.PortSignal;
import ca.pd.lib.PoseEstimate;
import ca.pd.lib.PoseSignal;
import ca.pd.lib.Raze;
import ca.pd.lib.SignalException;
import ca.pd.lib.wpilib.PDGeometry;
import edu.wpi.first.math.VecBuilder;
import edu.wpi.first.math.estimator.SwerveDrivePoseEstimator;

public final class RobotVisionExample implements AutoCloseable {
    private final Raze frontCam = new Raze("raze-front");
    private final Pipeline reefLoc = frontCam.pipeline("reef-loc");
    private final Pipeline algaeDetector = new Pipeline("raze-front", "algae-detector");
    private final Imu systemCoreImu = new Imu("systemcore");
    private final LedRing statusRing = new LedRing("raze-front");

    private final PoseSignal reefPose = reefLoc.pose();
    private final PortSignal algaeX = algaeDetector.output("algae_x");
    private final PortSignal algaeSeen = algaeDetector.output("algae_seen");
    private final ImuSignal imuSample = systemCoreImu.sample();

    /** Call from your drivetrain subsystem's periodic() loop (50-250 Hz). */
    public void updateVision(SwerveDrivePoseEstimator poseEstimator) {
        // 1. Localization pipeline -> feed WPILib SwerveDrivePoseEstimator directly:
        if (reefPose.refresh().hasUpdated() && reefPose.isFresh(0.20)) {
            PoseEstimate est = reefPose.getOrThrow();
            if (est.tagCount >= 1 && est.ambiguity < 0.15) {
                double xyStd = est.tagCount >= 2 ? 0.35 : 0.90;
                poseEstimator.addVisionMeasurement(
                    PDGeometry.toPose2d(est.pose),
                    est.timestampSeconds(),
                    VecBuilder.fill(xyStd, xyStd, Math.toRadians(15.0))
                );
                statusRing.setSolid(16, 185, 129);
            }
        }

        // 2. Custom Daedalus pipeline ("algae-detector") -> chainable .refresh() + fail-loud reads:
        if (algaeX.refresh().hasUpdated() && algaeSeen.refresh().isFresh(0.15)) {
            try {
                if (algaeSeen.asBooleanOrThrow()) {
                    double targetX = algaeX.asDoubleOrThrow();
                    double ageMs = algaeX.ageMs();
                    alignIntake(targetX, ageMs);
                }
            } catch (SignalException ex) {
                stopIntakeAlignment();
            }
        }
    }

    public double robotYawRad() {
        return imuSample.refresh().getOrThrow().yawRad;
    }

    private void alignIntake(double targetX, double ageMs) {}
    private void stopIntakeAlignment() {}

    @Override
    public void close() {
        statusRing.close();
        algaeDetector.close();
        reefLoc.close();
        frontCam.close();
        systemCoreImu.close();
    }
}`}]}}]},{id:`pdlib-cpp`,domain:`pdlib`,title:`C++20 API Reference & Examples`,lead:`Complete <pdlib/pdlib.hpp> and <pdlib/wpilib_geom.hpp> class & method reference plus C++20 SwerveDrivePoseEstimator integration.`,keywords:[`cpp`,`c++20`,`pdlib.hpp`,`wpilib_geom.hpp`,`pdlib::wpilib`,`Raze`,`Pipeline`,`PoseSignal`,`PortSignal`,`cmake`],sections:[{id:`cpp-api-table`,heading:`Headers, Classes & Methods (<pdlib/pdlib.hpp>)`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Type / Header</th><th>Key Methods &amp; Members</th></tr></thead>
    <tbody>
      <tr><td><code>pdlib::Raze</code></td><td><code>Raze(std::string_view target)</code>, <code>pipeline(name) → Pipeline</code>, <code>robot_pose() → PoseEstimate</code>, <code>april_tags()</code>, <code>has_tag(id)</code>, <code>switch_pipeline(name)</code>, <code>set_mount(Transform3d)</code>, <code>is_connected()</code>, <code>wait_connected(timeout_ms)</code></td></tr>
      <tr><td><code>pdlib::Pipeline</code></td><td><code>Pipeline(target, name)</code>, <code>Pose()</code> / <code>pose()</code>, <code>PoseOn(port)</code>, <code>Output(port)</code>, <code>april_tags()</code>, <code>output_f64_vec(port)</code>, <code>ports_json()</code>, <code>set_param_json(key, json)</code>, <code>activate()</code></td></tr>
      <tr><td><code>pdlib::PoseSignal</code></td><td><code>Refresh()</code> / <code>refresh()</code>, <code>Get()</code>, <code>GetOrThrow(max_age_s = -1)</code>, <code>AgeSeconds()</code>, <code>IsPresent()</code>, <code>IsFresh(max_age_s)</code>, <code>HasUpdated()</code>, <code>Sequence()</code></td></tr>
      <tr><td><code>pdlib::PortSignal</code></td><td><code>Refresh()</code>, <code>AsDoubleOrThrow()</code>, <code>AsBoolOrThrow()</code>, <code>AsLongOrThrow()</code>, <code>AsJson()</code>, <code>AgeSeconds()</code>, <code>IsFresh(max_age_s)</code>, <code>HasUpdated()</code></td></tr>
      <tr><td><code>pdlib::Imu</code> / <code>ImuSignal</code></td><td><code>Imu(target)</code>, <code>Sample() → ImuSignal</code>, <code>ZeroYaw()</code> · <code>Refresh()</code>, <code>GetOrThrow()</code>, <code>yaw_rad</code>, <code>roll_rad</code>, <code>pitch_rad</code>, <code>rate_hz</code></td></tr>
      <tr><td><code>pdlib::LedRing</code> / <code>Sensor</code></td><td><code>LedRing(target)</code> (<code>SetSolid</code>, <code>SetBreathe</code>, <code>SetRainbow</code>, <code>Off</code>) · <code>Sensor(target)</code> (<code>Scalar(field)</code>)</td></tr>
      <tr><td><code>&lt;pdlib/wpilib_geom.hpp&gt;</code></td><td><code>pdlib::wpilib::to_rotation3d(q)</code>, <code>to_pose3d(p)</code>, <code>to_pose2d(p)</code>, <code>to_transform3d(t)</code>, <code>to_timestamp(est)</code></td></tr>
    </tbody>
  </table>
</div>`},{id:`cpp-frc-example`,heading:`Complete FRC C++20 VisionSubsystem Example`,html:`<p>Include <code>&lt;pdlib/pdlib.hpp&gt;</code> and <code>&lt;pdlib/wpilib_geom.hpp&gt;</code> to pass converted poses directly to <code>frc::SwerveDrivePoseEstimator</code>:</p>`,code:{title:`RobotVisionExample.hpp (C++20 + WPILib)`,tabs:[{lang:`cpp`,label:`C++20`,code:`#include <pdlib/pdlib.hpp>
#include <pdlib/wpilib_geom.hpp>
#include <frc/estimator/SwerveDrivePoseEstimator.h>
#include <wpi/array.h>

class RobotVisionExample {
public:
    RobotVisionExample() = default;

    template <size_t NumModules>
    void UpdateVision(frc::SwerveDrivePoseEstimator<NumModules> &poseEstimator) {
        if (m_reefPose.Refresh().HasUpdated() && m_reefPose.IsFresh(0.20)) {
            pdlib::PoseEstimate est = m_reefPose.GetOrThrow();
            if (est.tag_count >= 1 && est.ambiguity < 0.15) {
                double xyStd = est.tag_count >= 2 ? 0.35 : 0.90;
                poseEstimator.AddVisionMeasurement(
                    pdlib::wpilib::to_pose2d(est.pose),
                    pdlib::wpilib::to_timestamp(est),
                    wpi::array<double, 3>{xyStd, xyStd, 0.26}
                );
            }
        }

        if (m_algaeX.Refresh().HasUpdated() && m_algaeSeen.Refresh().IsFresh(0.15)) {
            try {
                if (m_algaeSeen.AsBoolOrThrow()) {
                    double targetX = m_algaeX.AsDoubleOrThrow();
                    double ageS = m_algaeX.AgeSeconds();
                    AlignIntake(targetX, ageS);
                }
            } catch (const pdlib::SignalException &) {
                StopIntakeAlignment();
            }
        }
    }

    [[nodiscard]] double RobotYawRad() {
        return m_imuSample.Refresh().GetOrThrow().yaw_rad;
    }

private:
    void AlignIntake(double /*targetX*/, double /*ageS*/) {}
    void StopIntakeAlignment() {}

    pdlib::Raze m_frontCam{"raze-front"};
    pdlib::Pipeline m_reefLoc{m_frontCam.pipeline("reef-loc")};
    pdlib::Pipeline m_algaeDetector{"raze-front", "algae-detector"};
    pdlib::Imu m_imu{"systemcore"};

    pdlib::PoseSignal m_reefPose{m_reefLoc.Pose()};
    pdlib::PortSignal m_algaeX{m_algaeDetector.Output("algae_x")};
    pdlib::PortSignal m_algaeSeen{m_algaeDetector.Output("algae_seen")};
    pdlib::ImuSignal m_imuSample{m_imu.Sample()};
};`}]}}]},{id:`pdlib-python`,domain:`pdlib`,title:`Python (RobotPy) API Reference & Examples`,lead:`Complete pdlib and pdlib_wpilib Python bindings reference plus RobotPy SwerveDrive4PoseEstimator integration.`,keywords:[`python`,`robotpy`,`pdlib`,`pdlib_wpilib`,`to_pose2d`,`require`,`as_float`,`as_bool`],sections:[{id:`python-api-table`,heading:`Modules, Classes & Methods (pdlib & pdlib_wpilib)`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symbol</th><th>Methods &amp; Attributes</th></tr></thead>
    <tbody>
      <tr><td><code>pdlib.Raze(target)</code></td><td><code>pipeline(name) → Pipeline</code>, <code>robot_pose()</code>, <code>has_tag(id)</code>, <code>switch_pipeline(name)</code>, <code>is_connected()</code></td></tr>
      <tr><td><code>pdlib.Pipeline(target, name)</code></td><td><code>pose() → PoseSignal</code>, <code>pose_on(port)</code>, <code>output(port) → PortSignal</code>, <code>ports_json()</code>, <code>set_param_json(k, v)</code>, <code>activate()</code></td></tr>
      <tr><td><code>pdlib.PoseSignal</code></td><td><code>refresh()</code>, <code>require(max_age_s=None) → PoseEstimate</code>, <code>get()</code>, <code>has_updated()</code>, <code>is_fresh(max_age_s)</code>, <code>age_seconds()</code>, <code>age_ms()</code>, <code>sequence()</code></td></tr>
      <tr><td><code>pdlib.PortSignal</code></td><td><code>refresh()</code>, <code>as_float(strict=False)</code>, <code>as_bool(strict=False)</code>, <code>as_int(strict=False)</code>, <code>as_json()</code>, <code>has_updated()</code>, <code>is_fresh(max_age_s)</code>, <code>age_ms()</code></td></tr>
      <tr><td><code>pdlib.Imu</code> / <code>LedRing</code> / <code>Sensor</code></td><td><code>Imu(target).sample()</code> (<code>ImuSignal</code>), <code>LedRing(target)</code> (<code>set_solid</code>, <code>set_breathe</code>, <code>set_rainbow</code>, <code>off</code>), <code>Sensor(target).scalar(field)</code></td></tr>
      <tr><td><code>pdlib_wpilib</code></td><td><code>to_pose2d(p)</code>, <code>to_pose3d(p)</code>, <code>to_rotation3d(p)</code> (pure <code>wpimath.geometry</code> converters)</td></tr>
    </tbody>
  </table>
</div>`},{id:`python-frc-example`,heading:`Complete RobotPy Vision Example`,html:`<p>Drop directly into any RobotPy <code>TimedRobot</code> or drivetrain subsystem <code>periodic()</code>:</p>`,code:{title:`robot_vision_example.py (pdlib + pdlib_wpilib)`,tabs:[{lang:`python`,label:`Python`,code:`from __future__ import annotations
import math
from typing import Any
import pdlib
import pdlib_wpilib


class RobotVisionExample:
    def __init__(self) -> None:
        self.front_cam = pdlib.Raze("raze-front")
        self.reef_loc = self.front_cam.pipeline("reef-loc")
        self.algae_detector = pdlib.Pipeline("raze-front", "algae-detector")
        self.imu = pdlib.Imu("systemcore")

        self.reef_pose = self.reef_loc.pose()
        self.algae_x = self.algae_detector.output("algae_x")
        self.algae_seen = self.algae_detector.output("algae_seen")
        self.imu_sample = self.imu.sample()

    def update_vision(self, pose_estimator: Any) -> None:
        if self.reef_pose.refresh().has_updated() and self.reef_pose.is_fresh(0.20):
            est = self.reef_pose.require()
            if est.tag_count >= 1 and est.ambiguity < 0.15:
                xy_std = 0.35 if est.tag_count >= 2 else 0.90
                pose_estimator.addVisionMeasurement(
                    pdlib_wpilib.to_pose2d(est.pose),
                    est.timestamp_s,
                    (xy_std, xy_std, math.radians(15.0)),
                )

        if self.algae_x.refresh().has_updated() and self.algae_seen.refresh().is_fresh(0.15):
            try:
                if self.algae_seen.as_bool(strict=True):
                    target_x = self.algae_x.as_float(strict=True)
                    age_ms = self.algae_x.age_ms()
                    assert target_x is not None
                    self._align_intake(target_x, age_ms)
            except pdlib.SignalError:
                self._stop_intake_alignment()

    def robot_yaw_rad(self) -> float:
        return self.imu_sample.refresh().require().yaw_rad

    def _align_intake(self, target_x: float, age_ms: float) -> None:
        _ = (target_x, age_ms)

    def _stop_intake_alignment(self) -> None:
        pass`}]}}]},{id:`pdlib-rust-c`,domain:`pdlib`,title:`Rust & C11 API Reference`,lead:`Pure Rust pdlib crate (zero-dependency core powering all language bindings) and the flat, versioned C11 ABI in pdlib.h.`,keywords:[`rust`,`c11`,`pdlib.h`,`abi`,`Signal`,`refresh_all`,`Raze`,`Pipeline`,`LedPattern`,`use_simulated`],sections:[{id:`rust-and-c-overview`,heading:`Rust Crate Exports & C11 ABI`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Layer</th><th>Primary Exports</th></tr></thead>
    <tbody>
      <tr><td><strong>Rust <code>pdlib</code> Crate</strong></td><td><code>Raze</code>, <code>Pipeline</code>, <code>Imu</code>, <code>LedRing</code>, <code>Sensor</code>, <code>VisionCamera</code>, <code>Signal</code>, <code>Signal::refresh_all(&amp;[...])</code>, <code>Pose3d</code>, <code>PoseEstimate</code>, <code>ImuSample</code>, <code>LedPattern</code>, <code>Color</code>, <code>SignalError</code>, <code>use_simulated()</code></td></tr>
      <tr><td><strong>C11 <code>&lt;pdlib.h&gt;</code> ABI</strong></td><td>Flat versioned opaque handles (<code>PdRaze*</code>, <code>PdPipeline*</code>, <code>PdImu*</code>, <code>PdLedRing*</code>, <code>PdSensor*</code>) in <code>libpdlib.so</code> with zero-allocation struct fills (<code>pdlib_pipeline_pose</code>, <code>pdlib_pipeline_output_json</code>, <code>pdlib_imu_sample</code>, <code>pdlib_led_set</code>).</td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Rust quickstart & batched refresh_all() for 200+ Hz loops`,tabs:[{lang:`rust`,label:`Rust`,code:`use pdlib::{Color, Imu, LedPattern, LedRing, Pipeline, Raze, Sensor, Signal};
use std::time::Duration;

fn run_vision_tick() {
    let front = Raze::new("raze-front");
    let reef = front.pipeline("reef-loc");
    let algae = Pipeline::new("10.12.34.11", "algae-detector");
    let imu = Imu::new("systemcore");
    let led = LedRing::new("raze-front");
    let power = Sensor::new("lemnos.power");

    let reef_pose = reef.pose();
    let algae_x = algae.output("centroid_x");
    let imu_sig = imu.sample();
    let bus_v = power.scalar("bus_voltage");

    // Batch-refresh multiple signals in one call for 200+ Hz loops:
    Signal::refresh_all(&[&reef_pose, &algae_x, &imu_sig, &bus_v]);

    if let Ok(est) = reef_pose.require() {
        if reef_pose.has_updated() && reef_pose.is_fresh_within(Duration::from_millis(200)) {
            println!("reef=({:.2}, {:.2}) tags={}", est.pose.x(), est.pose.y(), est.tag_count);
            let _ = led.set(LedPattern::Solid(Color::GREEN));
        }
    }
    if let Ok(cx) = algae_x.require_f64() {
        println!("algae_x={cx:.1} age={:.3}s", algae_x.age_seconds());
    }
}`},{lang:`c`,label:`C11 (pdlib.h)`,code:`#include <pdlib.h>
#include <stdio.h>

void poll_raze(void) {
    PdRaze *front = pdlib_raze_new("raze-front");
    PdPipeline *reef = pdlib_raze_pipeline(front, "reef-loc");

    PdPoseEstimate est;
    if (pdlib_pipeline_pose(reef, &est) == 0 && est.status == PDLIB_STATUS_OK) {
        printf("pose=(%.2f, %.2f) tags=%d
", est.x, est.y, est.tag_count);
    }

    pdlib_pipeline_free(reef);
    pdlib_raze_free(front);
}`}]}}]},{id:`pdlib-multi-camera`,domain:`pdlib`,title:`Multi-Camera & Mixed-Fleet Localization Cookbook`,lead:`Fuse 2–4 Raze cameras, SystemCore IMU, PhotonVision, and Limelight with dynamic distance-scaled standard deviations, ambiguity gating, and off-field filtering.`,keywords:[`multi-camera`,`cookbook`,`swervedriveposeestimator`,`std devs`,`ambiguity`,`off-field`,`photonvision`,`limelight`],sections:[{id:`rejection-gates`,heading:`4-Gate Competition Pose Filter`,html:`
<ol class="pd-steps">
  <li><strong>Fresh &amp; Deduplicated:</strong> Require <code>sig.refresh().hasUpdated() &amp;&amp; sig.isFresh(0.20)</code> so duplicate frames never over-weight the Kalman filter.</li>
  <li><strong>Spin-Rate Guard:</strong> Skip vision updates while robot yaw rate exceeds <code>360 deg/s</code> to prevent timestamp-skew artifacts.</li>
  <li><strong>Ambiguity &amp; Bounds Gate:</strong> Reject single-tag poses with <code>ambiguity &gt; 0.20</code> or <code>avgTagDistM &gt; 4.0</code>, and drop any pose outside field bounds or floating (<code>|z| &gt; 0.6 m</code>).</li>
  <li><strong>Distance-Scaled Standard Deviations:</strong> Scale XY std dev quadratically with distance divided by <code>tagCount</code>; trust multi-tag heading (<code>~10–15°</code>) while letting your gyro own heading on single-tag frames (<code>9999.0</code>).</li>
</ol>`,code:{title:`Multi-camera loop fusing 2–4 Raze cameras into SwerveDrivePoseEstimator`,tabs:[{lang:`java`,label:`Java`,code:`import ca.pd.lib.*;
import ca.pd.lib.wpilib.PDGeometry;
import edu.wpi.first.math.VecBuilder;
import edu.wpi.first.math.estimator.SwerveDrivePoseEstimator;
import java.util.List;

public final class MultiCamLocalization {
    private final List<PoseSignal> cameras;

    public MultiCamLocalization(String... boardNames) {
        this.cameras = java.util.Arrays.stream(boardNames)
            .map(name -> new Raze(name).pipeline("reef-loc").pose())
            .toList();
    }

    public void update(SwerveDrivePoseEstimator estimator, double gyroRateDps) {
        if (Math.abs(gyroRateDps) > 360.0) return;

        for (PoseSignal sig : cameras) {
            if (!sig.refresh().hasUpdated() || !sig.isFresh(0.20)) continue;
            PoseEstimate est = sig.getOrThrow();
            if (est.tagCount == 0) continue;
            if (est.tagCount == 1 && (est.ambiguity > 0.20 || est.avgTagDistM > 4.0)) continue;

            Pose3d p = est.pose;
            if (p.x < -0.5 || p.x > 18.0 || p.y < -0.5 || p.y > 8.8 || Math.abs(p.z) > 0.6) continue;

            double d = est.avgTagDistM;
            double xyStd = (est.tagCount >= 2 ? 0.05 : 0.12) * (d * d) / est.tagCount;
            double thetaStd = est.tagCount >= 2 ? Math.toRadians(12.0) : 9999.0;

            estimator.addVisionMeasurement(
                PDGeometry.toPose2d(p),
                est.timestampSeconds(),
                VecBuilder.fill(xyStd, xyStd, thetaStd)
            );
        }
    }
}`},{lang:`cpp`,label:`C++20`,code:`#include <pdlib/pdlib.hpp>
#include <pdlib/wpilib_geom.hpp>
#include <frc/estimator/SwerveDrivePoseEstimator.h>
#include <cmath>
#include <vector>

void UpdateMultiCam(std::vector<pdlib::PoseSignal>& cams,
                    frc::SwerveDrivePoseEstimator<4>& est,
                    double gyroRateDps) {
    if (std::abs(gyroRateDps) > 360.0) return;
    for (auto& sig : cams) {
        if (!sig.Refresh().HasUpdated() || !sig.IsFresh(0.20)) continue;
        auto sample = sig.GetOrThrow();
        if (sample.tag_count == 0) continue;
        if (sample.tag_count == 1 && (sample.ambiguity > 0.20 || sample.avg_tag_dist_m > 4.0)) continue;
        const auto& p = sample.pose;
        if (p.x() < -0.5 || p.x() > 18.0 || std::abs(p.z()) > 0.6) continue;

        double d = sample.avg_tag_dist_m;
        double xyStd = (sample.tag_count >= 2 ? 0.05 : 0.12) * (d * d) / sample.tag_count;
        double thStd = sample.tag_count >= 2 ? 0.21 : 9999.0;
        est.AddVisionMeasurement(
            pdlib::wpilib::to_pose2d(p),
            pdlib::wpilib::to_timestamp(sample),
            {xyStd, xyStd, thStd}
        );
    }
}`},{lang:`python`,label:`Python`,code:`import math
import pdlib
import pdlib_wpilib

def update_multi_cam(signals: list[pdlib.PoseSignal], estimator, gyro_rate_dps: float) -> None:
    if abs(gyro_rate_dps) > 360.0:
        return
    for sig in signals:
        if not sig.refresh().has_updated() or not sig.is_fresh(0.20):
            continue
        est = sig.require()
        if est.tag_count == 0:
            continue
        if est.tag_count == 1 and (est.ambiguity > 0.20 or est.avg_tag_dist_m > 4.0):
            continue
        p = est.pose
        if not (-0.5 <= p.x <= 18.0 and -0.5 <= p.y <= 8.8 and abs(p.z) <= 0.6):
            continue
        d = est.avg_tag_dist_m
        xy_std = (0.05 if est.tag_count >= 2 else 0.12) * (d * d) / est.tag_count
        th_std = math.radians(12.0) if est.tag_count >= 2 else 9999.0
        estimator.addVisionMeasurement(pdlib_wpilib.to_pose2d(p), est.timestamp_s, (xy_std, xy_std, th_std))`},{lang:`rust`,label:`Rust`,code:`use pdlib::{Pose2d, PoseEstimate, Signal};
use std::time::Duration;

pub fn fuse_cameras(
    cams: &[Signal<PoseEstimate>],
    gyro_dps: f64,
    mut apply: impl FnMut(Pose2d, f64, [f64; 3]),
) {
    if gyro_dps.abs() > 360.0 { return; }
    for sig in cams {
        if !sig.refresh().has_updated() || !sig.is_fresh_within(Duration::from_millis(200)) {
            continue;
        }
        let Ok(est) = sig.require() else { continue };
        if est.tag_count == 0 || (est.tag_count == 1 && (est.ambiguity > 0.20 || est.avg_tag_dist_m > 4.0)) {
            continue;
        }
        let d = est.avg_tag_dist_m;
        let xy = if est.tag_count >= 2 { 0.05 } else { 0.12 } * (d * d) / f64::from(est.tag_count);
        let th = if est.tag_count >= 2 { 0.21 } else { 9999.0 };
        apply(est.pose.to_pose2d(), est.timestamp_ns as f64 * 1e-9, [xy, xy, th]);
    }
}`}]}}]}],a=[{id:`start`,label:`Start`,tagline:`Overview, quickstart & architecture`},{id:`hardware`,label:`Hardware`,tagline:`Raze, SystemCore & external cameras`},{id:`atlas`,label:`Atlas`,tagline:`Desktop & on-board web cockpit`},{id:`nodes`,label:`Node Library`,tagline:`Presets, CV labs & Eidos operators`},{id:`pdlib`,label:`PDLib SDK`,tagline:`Java, C++20, Python, Rust & C11 API`}],o=[...e,...t,...n,...r,...i],s={architecture:`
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
</svg>`,razeHardware:`
<svg class="pd-svg" viewBox="0 0 820 296" role="img" aria-label="Raze Hardware Block Diagram">
  <rect x="16" y="16" width="788" height="264" rx="3" fill="var(--inset)" stroke="var(--border)" />
  <text x="32" y="38" class="svg-zone">RAZE VISION COPROCESSOR — HARDWARE ARCHITECTURE</text>

  <!-- Central CM5 -->
  <rect x="296" y="64" width="228" height="122" rx="2" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.6" />
  <text x="314" y="90" class="svg-title" fill="var(--accent-text)">Raspberry Pi CM5 SoM</text>
  <text x="314" y="109" class="svg-sub">Quad-core Cortex-A76 · VideoCore VII</text>
  <text x="314" y="128" class="svg-mono">HeliOS A/B Immutable eMMC</text>
  <text x="314" y="146" class="svg-tiny">• Hardware ISP + JPEG / H.264 encode</text>
  <text x="314" y="163" class="svg-tiny">• lemnosd · styx · daedalusd · orion</text>

  <!-- Left: Vision & Sensors -->
  <rect x="34" y="54" width="218" height="58" rx="2" fill="var(--surface-1)" stroke="var(--info)" />
  <text x="46" y="75" class="svg-mono" fill="var(--info)">OV9782 Global-Shutter CSI</text>
  <text x="46" y="92" class="svg-tiny">1280×800 up to 120 FPS · Zero rolling</text>
  <text x="46" y="105" class="svg-tiny">shutter distortion on fast swerve spins</text>

  <rect x="34" y="122" width="218" height="58" rx="2" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="46" y="143" class="svg-mono" fill="var(--ok)">BMI088 6-Axis IMU + BMM150</text>
  <text x="46" y="160" class="svg-tiny">High-rate gyro/accel + 3-axis mag</text>
  <text x="46" y="173" class="svg-tiny">Mahony fusion → 6-DOF heading guard</text>

  <rect x="34" y="190" width="218" height="68" rx="2" fill="var(--surface-1)" stroke="var(--warn)" />
  <text x="46" y="211" class="svg-mono" fill="var(--warn)">INA238 Power Monitor (I²C)</text>
  <text x="46" y="228" class="svg-tiny">Live rail voltage, current &amp; watts</text>
  <text x="46" y="242" class="svg-tiny">Required: ≥ 5.0 V supply under load</text>

  <!-- Right: I/O & Ring -->
  <rect x="568" y="54" width="218" height="58" rx="2" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="580" y="75" class="svg-mono" fill="var(--accent-text)">16-LED SK6812 RGBW Ring</text>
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
  <text x="312" y="240" class="svg-tiny">Direct CM5 heatsink coupling · M3/M4</text>
  <text x="312" y="252" class="svg-tiny">rigid mount prevents extrinsic drift</text>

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
  <text x="32" y="73" class="svg-tiny">OV9782 1280×800</text>
  <line x1="170" y1="61" x2="206" y2="61" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-pp)" />

  <rect x="210" y="38" width="174" height="46" rx="2" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="222" y="58" class="svg-mono" fill="var(--accent-text)">eidos:apriltag</text>
  <text x="222" y="73" class="svg-tiny">36h11 + subpixel + IPPE</text>
  <line x1="384" y1="61" x2="420" y2="61" stroke="var(--accent)" stroke-width="1.5" marker-end="url(#ar-pp)" />

  <rect x="424" y="38" width="182" height="46" rx="2" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="436" y="58" class="svg-mono" fill="var(--ok)">eidos:localization.imu_fuse</text>
  <text x="436" y="73" class="svg-tiny">BMI088 heading + field map</text>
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
</svg>`};function c(e){return`<div class="pd-widget-host" data-widget="${e}"></div>`}function l(e){let t=[];return e.querySelectorAll(`[data-widget]`).forEach(e=>{let n=e.dataset.widget;n===`led-rings-showcase`?t.push(h(e)):n===`cv-filters-demo`?y(e):n===`cv-color-morph-demo`&&w(e)}),()=>{for(let e of t)e()}}var u=(e,t)=>[Math.round(Math.max(0,Math.min(255,e[0]*t))),Math.round(Math.max(0,Math.min(255,e[1]*t))),Math.round(Math.max(0,Math.min(255,e[2]*t)))],d=(e,t,n)=>[Math.round(e[0]+(t[0]-e[0])*n),Math.round(e[1]+(t[1]-e[1])*n),Math.round(e[2]+(t[2]-e[2])*n)],f=[255,224,178],p=[{id:`idle`,label:`idle`,desc:`Off — ready or yielded to app/LED Studio`,render:()=>[22,26,34]},{id:`waiting`,label:`waiting`,desc:`Warm white slow breath (awaiting host / flash)`,render:e=>u(f,.14+.72*(.5+.5*Math.sin(e*2.2)))},{id:`connected`,label:`connected`,desc:`Warm white smooth fade-up (host session active)`,render:e=>{let t=e*.45%1;return u(f,.25+.7*(t<.55?t/.55:1-(t-.55)*.35))}},{id:`receiving`,label:`receiving`,desc:`Blue blink (streaming image over USB/Orion)`,render:e=>Math.floor(e*3.5)%2==0?[59,130,246]:[18,36,72]},{id:`writing`,label:`writing`,desc:`Green progress bar filling over dim green`,render:(e,t,n)=>t<Math.floor(e*.35%1*(n+1))?[16,215,130]:[12,54,38]},{id:`verifying`,label:`verifying`,desc:`Yellow chase (SHA-256 block verification)`,render:(e,t,n)=>{let r=(Math.floor(e*14)%n-t+n)%n;return r===0?[250,204,21]:r<4?u([250,204,21],1-r*.24):[45,38,14]}},{id:`backing_up`,label:`backing_up`,desc:`Teal progress bar (/data backup snapshot)`,render:(e,t,n)=>t<Math.floor(e*.32%1*(n+1))?[20,184,166]:[14,48,48]},{id:`erasing`,label:`erasing`,desc:`Amber comet (clearing partition / slot)`,render:(e,t,n)=>{let r=(Math.floor(e*12)%n-t+n)%n;return r<5?u([245,158,11],(1-r/5)**1.4):[34,24,14]}},{id:`done`,label:`done`,desc:`Solid green (held 5 s on completion)`,render:()=>[16,195,125]},{id:`locate`,label:`locate`,desc:`Fast white 250 ms blink (physical board find)`,render:e=>Math.floor(e*4)%2==0?[255,255,255]:[26,30,38]},{id:`link_lost`,label:`link_lost`,desc:`Red slow breath (Orion/host link dropped)`,render:e=>u([229,72,77],.12+.85*(.5+.5*Math.sin(e*2.5)))},{id:`failed`,label:`failed`,desc:`Fast red 250 ms blink (general fault)`,render:e=>Math.floor(e*4)%2==0?[239,68,68]:[40,16,18]},{id:`write_failed`,label:`write_failed`,desc:`Red stuck bar (eMMC/storage write fault)`,render:(e,t,n)=>t<Math.floor(n*.62)?[229,57,53]:[48,16,18]},{id:`verify_mismatch`,label:`verify_mismatch`,desc:`Red / violet cross-fade (digest mismatch)`,render:e=>d([239,68,68],[168,85,247],.5+.5*Math.sin(e*3.8))},{id:`image_refused`,label:`image_refused`,desc:`Solid orange (untrusted signature or wrong board)`,render:()=>[249,115,22]}];function m(e){let t=``;for(let e=0;e<16;e++){let n=-Math.PI/2+e/16*Math.PI*2,r=(42+Math.cos(n)*31).toFixed(2),i=(42+Math.sin(n)*31).toFixed(2);t+=`<circle class="led-px" data-led-i="${e}" cx="${r}" cy="${i}" r="3.8" fill="#1e2430" />`}return`<svg class="led-ring-svg" viewBox="0 0 84 84" data-led-ring="${e}" aria-hidden="true">
    <circle cx="42" cy="42" r="37" fill="#0b0e13" stroke="var(--border)" stroke-width="1.2" />
    <circle cx="42" cy="42" r="22" fill="var(--inset)" stroke="var(--hairline)" stroke-width="1" />
    <circle cx="42" cy="42" r="9" fill="#0a0c10" stroke="var(--border)" stroke-width="1" />
    ${t}
  </svg>`}function h(e){e.innerHTML=`
    <div class="led-grid" data-led-showcase>
      ${p.map(e=>`
        <div class="led-card" data-led-state="${e.id}">
          ${m(e.id)}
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
    </div>`;let t=new Map;for(let n of p){let r=e.querySelector(`[data-led-ring="${n.id}"]`);r&&t.set(n.id,Array.from(r.querySelectorAll(`.led-px`)))}let n=0,r=0,i=performance.now(),a=e=>{if(n=requestAnimationFrame(a),e-r<40)return;r=e;let o=(e-i)/1e3;for(let e of p){let n=t.get(e.id);if(n)for(let t=0;t<n.length;t++){let[r,i,a]=e.render(o,t,n.length),s=`rgb(${r},${i},${a})`;n[t].setAttribute(`fill`,s)}}};return n=requestAnimationFrame(a),()=>cancelAnimationFrame(n)}var g=[{id:`raw`,label:`Raw Frame`,node:`styx.source`,us:0,paramLabel:`Sensor Noise`,min:0,max:32,def:14,explain:`Synthetic 1280×800 global-shutter preview featuring an AprilTag 36h11 fiducial, orange game piece, and slight barrel lens distortion + sensor noise.`},{id:`gaussian`,label:`Gaussian Blur`,node:`eidos:filter.gaussian`,us:180,paramLabel:`Kernel Radius`,min:1,max:4,def:2,explain:`Separable 2D Gaussian smoothing suppresses high-frequency sensor grain before edge or threshold stages without shifting tag centers.`},{id:`median`,label:`Median Denoise`,node:`eidos:filter.median`,us:340,paramLabel:`Window Size`,min:1,max:2,def:1,explain:`Non-linear rank filter eliminates salt-and-pepper hot pixels while keeping sharp fiducial edges crisp.`},{id:`sobel`,label:`Sobel Gradient`,node:`eidos:filter.sobel`,us:220,paramLabel:`Gain`,min:1,max:4,def:2,explain:`Computes directional X/Y intensity derivatives |∇I| to highlight high-contrast tag borders and field geometry.`},{id:`canny`,label:`Canny Edges`,node:`eidos:filter.canny`,us:390,paramLabel:`Threshold`,min:30,max:140,def:75,explain:`Non-maximum suppression + hysteresis extracts clean 1-pixel binary contours ready for quad or shape detection.`},{id:`pyramid`,label:`Pyramid Downscale`,node:`eidos:filter.pyramid_down`,us:95,paramLabel:`Decimation`,min:2,max:6,def:3,explain:`2×–4× area decimation slashes downstream CPU time by 4×–16× while preserving large fiducial quads.`},{id:`undistort`,label:`Undistort`,node:`eidos:calib.undistort`,us:410,paramLabel:`k1 Correction`,min:10,max:45,def:28,explain:`Applies intrinsic radial/tangential calibration (k1, k2, p1, p2) to straighten curved wide-angle barrel edges back into true straight lines.`}];function _(e,t,n,r){let i=document.createElement(`canvas`);i.width=e,i.height=t;let a=i.getContext(`2d`);a.fillStyle=`#1c222d`,a.fillRect(0,0,e,t),a.strokeStyle=`#334155`,a.lineWidth=2;for(let n=20;n<e;n+=40)a.beginPath(),a.moveTo(n,0),a.lineTo(n,t),a.stroke();a.strokeStyle=`#e5484d`,a.lineWidth=4,a.beginPath(),a.moveTo(0,t-22),a.lineTo(e,t-22),a.stroke(),a.fillStyle=`#f8fafc`,a.fillRect(28,26,112,112),a.fillStyle=`#090b0f`,a.fillRect(36,34,96,96);let o=[[1,0,1,1,0,1],[0,1,1,0,1,0],[1,1,0,1,1,0],[0,0,1,0,0,1],[1,0,1,1,0,1],[0,1,0,1,1,0]];a.fillStyle=`#f8fafc`;for(let e=0;e<6;e++)for(let t=0;t<6;t++)o[e][t]&&a.fillRect(36+(t+1)*12,34+(e+1)*12,12,12);a.beginPath(),a.arc(212,96,34,0,Math.PI*2),a.fillStyle=`#f97316`,a.fill(),a.beginPath(),a.arc(212,96,17,0,Math.PI*2),a.fillStyle=`#1c222d`,a.fill();let s=a.getImageData(0,0,e,t),c=new ImageData(e,t),l=e/2,u=t/2,d=l*l+u*u,f=1337,p=()=>(f=f*1664525+0x3c6ef35f>>>0,(f&65535)/65535);for(let i=0;i<t;i++)for(let a=0;a<e;a++){let o=a-l,f=i-u,m=1+r*((o*o+f*f)/d),h=Math.round(l+o*m),g=Math.round(u+f*m),_=(i*e+a)*4;if(h>=0&&h<e&&g>=0&&g<t){let t=(g*e+h)*4,r=(p()-.5)*2*n,i=p()>.994?140:p()<.005?-140:0;c.data[_]=Math.max(0,Math.min(255,s.data[t]+r+i)),c.data[_+1]=Math.max(0,Math.min(255,s.data[t+1]+r+i)),c.data[_+2]=Math.max(0,Math.min(255,s.data[t+2]+r+i)),c.data[_+3]=255}else c.data[_]=10,c.data[_+1]=13,c.data[_+2]=18,c.data[_+3]=255}return c}function v(e,t,n){let{width:r,height:i,data:a}=e,o=new ImageData(r,i),s=o.data;if(t===`raw`)return s.set(a),o;if(t===`gaussian`){let e=Math.max(1,Math.min(4,Math.round(n))),t=new Uint8ClampedArray(a.length);for(let n=0;n<i;n++)for(let i=0;i<r;i++){let o=0,s=0,c=0,l=0;for(let t=-e;t<=e;t++){let u=Math.max(0,Math.min(r-1,i+t)),d=e+1-Math.abs(t),f=(n*r+u)*4;o+=a[f]*d,s+=a[f+1]*d,c+=a[f+2]*d,l+=d}let u=(n*r+i)*4;t[u]=o/l,t[u+1]=s/l,t[u+2]=c/l,t[u+3]=255}for(let n=0;n<i;n++)for(let a=0;a<r;a++){let o=0,c=0,l=0,u=0;for(let s=-e;s<=e;s++){let d=Math.max(0,Math.min(i-1,n+s)),f=e+1-Math.abs(s),p=(d*r+a)*4;o+=t[p]*f,c+=t[p+1]*f,l+=t[p+2]*f,u+=f}let d=(n*r+a)*4;s[d]=o/u,s[d+1]=c/u,s[d+2]=l/u,s[d+3]=255}return o}if(t===`median`){let e=Math.max(1,Math.min(2,Math.round(n))),t=[],c=[],l=[];for(let n=0;n<i;n++)for(let o=0;o<r;o++){t.length=0,c.length=0,l.length=0;for(let s=-e;s<=e;s++){let u=Math.max(0,Math.min(i-1,n+s));for(let n=-e;n<=e;n++){let e=Math.max(0,Math.min(r-1,o+n)),i=(u*r+e)*4;t.push(a[i]),c.push(a[i+1]),l.push(a[i+2])}}t.sort((e,t)=>e-t),c.sort((e,t)=>e-t),l.sort((e,t)=>e-t);let u=t.length>>1,d=(n*r+o)*4;s[d]=t[u],s[d+1]=c[u],s[d+2]=l[u],s[d+3]=255}return o}if(t===`sobel`||t===`canny`){let e=new Float32Array(r*i);for(let t=0;t<r*i;t++)e[t]=.299*a[t*4]+.587*a[t*4+1]+.114*a[t*4+2];for(let a=1;a<i-1;a++)for(let i=1;i<r-1;i++){let o=-e[(a-1)*r+(i-1)]+e[(a-1)*r+(i+1)]-2*e[a*r+(i-1)]+2*e[a*r+(i+1)]-e[(a+1)*r+(i-1)]+e[(a+1)*r+(i+1)],c=-e[(a-1)*r+(i-1)]-2*e[(a-1)*r+i]-e[(a-1)*r+(i+1)]+e[(a+1)*r+(i-1)]+2*e[(a+1)*r+i]+e[(a+1)*r+(i+1)],l=Math.hypot(o,c),u=(a*r+i)*4;if(t===`sobel`){let e=Math.min(255,.45*n*l);s[u]=e,s[u+1]=e*.92,s[u+2]=e*.96,s[u+3]=255}else{let e=l>n*2.1;s[u]=e?229:11,s[u+1]=e?72:14,s[u+2]=e?77:19,s[u+3]=255}}return o}if(t===`pyramid`){let e=Math.max(2,Math.min(6,Math.round(n)));for(let t=0;t<i;t+=e)for(let n=0;n<r;n+=e){let o=0,c=0,l=0,u=0;for(let s=0;s<e&&t+s<i;s++)for(let i=0;i<e&&n+i<r;i++){let e=((t+s)*r+(n+i))*4;o+=a[e],c+=a[e+1],l+=a[e+2],u++}o/=u,c/=u,l/=u;for(let a=0;a<e&&t+a<i;a++)for(let i=0;i<e&&n+i<r;i++){let e=((t+a)*r+(n+i))*4;s[e]=o,s[e+1]=c,s[e+2]=l,s[e+3]=255}}return o}let c=-(n/100),l=r/2,u=i/2,d=l*l+u*u;for(let e=0;e<i;e++)for(let t=0;t<r;t++){let n=t-l,o=e-u,f=1+c*((n*n+o*o)/d),p=Math.round(l+n*f),m=Math.round(u+o*f),h=(e*r+t)*4;if(p>=0&&p<r&&m>=0&&m<i){let e=(m*r+p)*4;s[h]=a[e],s[h+1]=a[e+1],s[h+2]=a[e+2],s[h+3]=255}else s[h]=10,s[h+1]=13,s[h+2]=18,s[h+3]=255}return o}function y(e){let t=`gaussian`,n=2;e.innerHTML=`
    <div class="cv-lab" data-cv-lab="filters">
      <div class="cv-lab-bar">
        ${g.map(e=>`<button type="button" class="cv-op-btn${e.id===t?` active`:``}" data-cv-op="${e.id}">${e.label}</button>`).join(``)}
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
        <span class="cv-stat" data-cv-stat>~180 µs on CM5</span>
        <div class="cv-explain" data-cv-explain></div>
      </div>
    </div>`;let r=e.querySelector(`[data-cv-in]`),i=e.querySelector(`[data-cv-out]`),a=r.getContext(`2d`),o=i.getContext(`2d`),s=e.querySelector(`[data-cv-slider]`),c=e.querySelector(`[data-cv-param-lbl]`),l=e.querySelector(`[data-cv-param-val]`),u=e.querySelector(`[data-cv-out-title]`),d=e.querySelector(`[data-cv-node]`),f=e.querySelector(`[data-cv-stat]`),p=e.querySelector(`[data-cv-explain]`),m=_(280,180,14,.28),h=()=>{let e=g.find(e=>e.id===t),r=t===`raw`?_(280,180,n,.28):m;a.putImageData(r,0,0);let i=v(r,t,n);o.putImageData(i,0,0),u.textContent=`OUTPUT · ${e.label}`,d.textContent=e.node,c.textContent=e.paramLabel,l.textContent=String(n),f.textContent=e.us===0?`0 µs (passthrough)`:`~${e.us} µs on CM5`,p.textContent=e.explain};e.addEventListener(`click`,r=>{let i=r.target?.closest(`[data-cv-op]`);if(!i)return;t=i.dataset.cvOp;let a=g.find(e=>e.id===t);n=a.def,s.min=String(a.min),s.max=String(a.max),s.value=String(a.def),e.querySelectorAll(`[data-cv-op]`).forEach(e=>e.classList.toggle(`active`,e===i)),h()}),s.addEventListener(`input`,()=>{n=Number(s.value),h()}),h()}var b=[{id:`source`,label:`Source Frame`,node:`styx.source`,explain:`FRC field scene with two orange game pieces, reflective glare pinholes, blue alliance bumper clutter, and random bright speckles.`},{id:`hsv`,label:`HSV Color Mask`,node:`eidos:color.hsv_threshold`,explain:`Isolates pixels within the target Hue/Saturation/Value band — drops blue clutter immediately, leaving target shapes plus tiny speckles and glare holes.`},{id:`otsu`,label:`Otsu Threshold`,node:`eidos:threshold.otsu`,explain:`Automatic grayscale luminance thresholding separates bright foreground objects from dark carpet without manual lighting constants.`},{id:`erode`,label:`Erode`,node:`eidos:morph.erode`,explain:`Shrinks white foreground regions by the structuring radius — deletes isolated speckle noise, slightly thinning true targets.`},{id:`dilate`,label:`Dilate`,node:`eidos:morph.dilate`,explain:`Expands white foreground regions — closes tiny internal glare pinholes and bridges split target fragments.`},{id:`open`,label:`Morph Open`,node:`eidos:morph.open`,explain:`Erode → Dilate cleanly wipes away background salt noise while restoring the true game piece area.`},{id:`close`,label:`Morph Close`,node:`eidos:morph.close`,explain:`Dilate → Erode seals internal specular glare holes inside the game piece before contour fitting.`},{id:`contours`,label:`Contours & Centroids`,node:`eidos:contours.extract`,explain:`Connected-component extraction filters blobs by area, fits bounding boxes, and outputs target centroids (cx, cy) & yaw angles for robot aiming.`}];function x(e,t){let n=document.createElement(`canvas`);n.width=e,n.height=t;let r=n.getContext(`2d`);r.fillStyle=`#181d26`,r.fillRect(0,0,e,t),r.fillStyle=`#2563eb`,r.fillRect(14,18,86,30),r.fillStyle=`#64748b`,r.fillRect(184,14,78,22);let i=(e,t,n)=>{r.beginPath(),r.arc(e,t,n,0,Math.PI*2),r.fillStyle=`#f97316`,r.fill(),r.beginPath(),r.arc(e,t,n*.42,0,Math.PI*2),r.fillStyle=`#181d26`,r.fill(),r.fillStyle=`#1e293b`,r.fillRect(e-n*.68,t-3,3,3),r.fillRect(e+n*.55,t+4,3,3)};i(88,114,34),i(204,108,26),r.fillStyle=`#fb923c`;for(let[e,t]of[[28,82],[148,48],[156,152],[254,62],[42,162],[248,156],[132,92]])r.fillRect(e,t,2,2);return r.getImageData(0,0,e,t)}function S(e,t,n){let r=e/255,i=t/255,a=n/255,o=Math.max(r,i,a),s=o-Math.min(r,i,a),c=0;s>0&&(c=o===r?60*((i-a)/s%6):o===i?60*((a-r)/s+2):60*((r-i)/s+4),c<0&&(c+=360));let l=o===0?0:s/o;return[c,l,o]}function C(e,t,n,r,i){let a=new Uint8Array(t*n);for(let o=0;o<n;o++)for(let s=0;s<t;s++){let c=+!i;e:for(let a=-r;a<=r;a++){let l=o+a;if(!(l<0||l>=n))for(let n=-r;n<=r;n++){let r=s+n;if(r<0||r>=t)continue;let a=e[l*t+r];if(i&&a===1){c=1;break e}if(!i&&a===0){c=0;break e}}}a[o*t+s]=c}return a}function w(e){let t=`contours`,n=24,r=2;e.innerHTML=`
    <div class="cv-lab" data-cv-lab="color-morph">
      <div class="cv-lab-bar">
        ${b.map(e=>`<button type="button" class="cv-op-btn${e.id===t?` active`:``}" data-cm-op="${e.id}">${e.label}</button>`).join(``)}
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
    </div>`;let i=e.querySelector(`[data-cm-in]`),a=e.querySelector(`[data-cm-out]`),o=i.getContext(`2d`),s=a.getContext(`2d`),c=e.querySelector(`[data-cm-hue]`),l=e.querySelector(`[data-cm-rad]`),u=e.querySelector(`[data-cm-hue-val]`),d=e.querySelector(`[data-cm-rad-val]`),f=e.querySelector(`[data-cm-out-title]`),p=e.querySelector(`[data-cm-node]`),m=e.querySelector(`[data-cm-stat]`),h=e.querySelector(`[data-cm-explain]`),g=x(280,180);o.putImageData(g,0,0);let _=()=>{let e=b.find(e=>e.id===t);if(f.textContent=`OUTPUT · ${e.label}`,p.textContent=e.node,u.textContent=`${n}°`,d.textContent=`${r} px`,h.textContent=e.explain,t===`source`){s.putImageData(g,0,0),m.textContent=`RGB passthrough`;return}let i=new Uint8Array(50400);if(t===`otsu`)for(let e=0;e<50400;e++){let t=.299*g.data[e*4]+.587*g.data[e*4+1]+.114*g.data[e*4+2];i[e]=+(t>96)}else for(let e=0;e<50400;e++){let[t,r,a]=S(g.data[e*4],g.data[e*4+1],g.data[e*4+2]),o=Math.min(Math.abs(t-n),360-Math.abs(t-n));i[e]=+(o<=22&&r>=.45&&a>=.45)}if(t===`erode`?i=C(i,280,180,r,!1):t===`dilate`?i=C(i,280,180,r,!0):t===`open`?i=C(C(i,280,180,r,!1),280,180,r,!0):t===`close`?i=C(C(i,280,180,r,!0),280,180,r,!1):t===`contours`&&(i=C(C(i,280,180,r,!1),280,180,r,!0),i=C(C(i,280,180,r,!0),280,180,r,!1)),t===`contours`){s.putImageData(g,0,0);let e=new Uint8Array(50400),t=0,n=new Int32Array(50400);for(let r=0;r<180;r++)for(let a=0;a<280;a++){let o=r*280+a;if(!i[o]||e[o])continue;let c=0,l=0;n[l++]=o,e[o]=1;let u=a,d=a,f=r,p=r,m=0,h=0,g=0;for(;c<l;){let t=n[c++],r=t%280,a=(t-r)/280;g++,m+=r,h+=a,r<u&&(u=r),r>d&&(d=r),a<f&&(f=a),a>p&&(p=a),r>0&&i[t-1]&&!e[t-1]&&(e[t-1]=1,n[l++]=t-1),r<279&&i[t+1]&&!e[t+1]&&(e[t+1]=1,n[l++]=t+1),a>0&&i[t-280]&&!e[t-280]&&(e[t-280]=1,n[l++]=t-280),a<179&&i[t+280]&&!e[t+280]&&(e[t+280]=1,n[l++]=t+280)}if(g<90)continue;t++;let _=m/g,v=h/g;s.strokeStyle=`#10b981`,s.lineWidth=1.6,s.strokeRect(u-1,f-1,d-u+2,p-f+2),s.strokeStyle=`#e5484d`,s.beginPath(),s.moveTo(_-6,v),s.lineTo(_+6,v),s.moveTo(_,v-6),s.lineTo(_,v+6),s.stroke(),s.fillStyle=`#f1f5f9`,s.font=`10px monospace`,s.fillText(`#${t} (${Math.round(_)},${Math.round(v)})`,u,Math.max(11,f-4))}m.textContent=`${t} target${t===1?``:`s`} extracted`;return}let a=new ImageData(280,180),o=0;for(let e=0;e<50400;e++){let t=i[e]===1;t&&o++,a.data[e*4]=t?241:12,a.data[e*4+1]=t?245:15,a.data[e*4+2]=t?249:21,a.data[e*4+3]=255}s.putImageData(a,0,0),m.textContent=`${(o/50400*100).toFixed(1)}% foreground px`};e.addEventListener(`click`,n=>{let r=n.target?.closest(`[data-cm-op]`);r&&(t=r.dataset.cmOp,e.querySelectorAll(`[data-cm-op]`).forEach(e=>e.classList.toggle(`active`,e===r)),_())}),c.addEventListener(`input`,()=>{n=Number(c.value),_()}),l.addEventListener(`input`,()=>{r=Number(l.value),_()}),_()}function T(e){return e.replace(/&/g,`&amp;`).replace(/</g,`&lt;`).replace(/>/g,`&gt;`).replace(/"/g,`&quot;`)}function E(e){return e.replace(/<[^>]+>/g,` `).replace(/\s+/g,` `).trim()}function D(e){let t=e.trim().toLowerCase();if(!t)return[];let n=t.split(/\s+/).filter(Boolean),r=[];for(let e of o){let t=e.title.toLowerCase(),i=e.keywords.join(` `).toLowerCase(),a=`${t} ${e.lead.toLowerCase()} ${i} ${e.subgroup??``}`.toLowerCase();for(let o of e.sections){let s=o.heading.toLowerCase(),c=E(o.html),l=(o.code?.tabs??[]).map(e=>`${e.label} ${e.code}`).join(` `),u=`${a} ${s} ${c.toLowerCase()} ${l.toLowerCase()}`;if(n.every(e=>u.includes(e))){let a=0;for(let e of n)t.includes(e)&&(a+=50),s.includes(e)&&(a+=40),i.includes(e)&&(a+=20),c.toLowerCase().includes(e)&&(a+=5);let l=c.toLowerCase().indexOf(n[0]),u=l>30?l-30:0,d=(u>0?`…`:``)+c.slice(u,u+110)+(c.length>u+110?`…`:``);r.push({pageId:e.id,sectionId:o.id,pageTitle:e.title,sectionHeading:o.heading,snippet:d||e.lead,score:a})}}}return r.sort((e,t)=>t.score-e.score),r.slice(0,14)}function O(e,t,n){return`
    <svg class="pd-search-ico" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
      <circle cx="11" cy="11" r="7"></circle>
      <path d="M20 20l-4-4"></path>
    </svg>
    <input id="${e}" class="pd-search-input" data-docs-search type="search" placeholder="${n}" autocomplete="off" aria-label="Search documentation" />
    <span class="pd-search-kbd">/</span>
    <div id="${t}" class="pd-search-results" data-docs-results hidden></div>`}function k(e,t={}){let n=!!t.embed,r=t.flameSrc??`./prometheus-flame.png`,i=(t.mediaBase??`./media`).replace(/\/$/,``),u=t.theme??`dark`,d=b(),f=o.find(e=>e.id===d)?.domain??`start`,p=x(),m=``,h=!1,g=0,_=()=>{},v=new Set;e.classList.add(`pd-docs-app`),e.setAttribute(`data-docs-theme`,u),n?e.setAttribute(`data-embed`,`1`):e.removeAttribute(`data-embed`);function y(e){return`${i}/${e}`}function b(){if(t.initialPage&&o.some(e=>e.id===t.initialPage))return t.initialPage;if(!n){let e=location.hash.replace(/^#\/?/,``).split(`/`)[0]||``,t=o.find(t=>t.id===e);if(t)return t.id}return o[0].id}function x(){try{return localStorage.getItem(`pd-docs-lang`)||`Java`}catch{return`Java`}}function S(t,r=!1){if(u=t,e.setAttribute(`data-docs-theme`,u),n||(document.documentElement.setAttribute(`data-theme`,u),document.body&&(document.body.style.background=u===`light`?`#f3f5f8`:`#0f1217`)),r)try{localStorage.setItem(`pd-docs-theme`,u)}catch{}let i=e.querySelector(`[data-theme-toggle]`);i&&(i.textContent=u===`dark`?`Light`:`Dark`)}function C(e){return`<div class="pd-media-grid${e.length===1?` single`:``}">
      ${e.map(e=>{let t=T(y(e.file)),n=e.badge?`<span class="pd-media-badge">${T(e.badge)}</span>`:``;return`<figure class="pd-media-card">
            <button type="button" class="pd-media-btn" data-zoom-src="${t}" data-zoom-cap="${T(e.caption)}" aria-label="Zoom image: ${T(e.alt)}">
              ${n}
              <img class="pd-media-img" src="${t}" alt="${T(e.alt)}" loading="eager" />
              <span class="pd-media-zoom">Click to zoom</span>
            </button>
            <figcaption class="pd-media-cap">${T(e.caption)}</figcaption>
          </figure>`}).join(``)}
    </div>`}e.innerHTML=`
    <header class="pd-header">
      <a class="pd-brand" href="#overview" data-nav-page="overview">
        <img class="pd-flame" src="${T(r)}" alt="" aria-hidden="true" draggable="false" />
        <span>Prometheus Dynamics</span>
        <span class="pd-badge">Docs</span>
      </a>
      <div class="pd-search-wrap">
        ${O(`pd-search`,`pd-search-results`,`Search Raze, SystemCore, LED codes, PDLib, Limelight…`)}
      </div>
      <button class="pd-theme-btn" data-theme-toggle type="button" title="Switch color theme">${u===`dark`?`Light`:`Dark`}</button>
    </header>
    <nav class="pd-domains" data-pd-domains aria-label="Documentation domains"></nav>
    <div class="pd-shell">
      <div class="pd-rail-col">
        <div class="pd-rail-search">
          ${O(`pd-rail-search-input`,`pd-rail-search-results`,`Search all docs…`)}
        </div>
        <nav class="pd-sidebar" data-pd-sidebar aria-label="Documentation pages"></nav>
      </div>
      <main class="pd-main" data-pd-main tabindex="-1"></main>
      <aside class="pd-toc" data-pd-toc aria-label="On this page"></aside>
    </div>
    <div class="pd-lightbox" data-pd-lightbox role="dialog" aria-modal="true" aria-label="Zoomed documentation image" hidden>
      <div class="pd-lightbox-box">
        <div class="pd-lightbox-bar">
          <span data-lb-caption></span>
          <button type="button" class="pd-lightbox-close" data-lb-close>Esc · Close</button>
        </div>
        <img class="pd-lightbox-img" data-lb-img alt="" />
      </div>
    </div>
  `,S(u,!1);function w(){let t=e.querySelector(`[data-pd-domains]`);t&&(t.innerHTML=a.map(e=>{let t=o.filter(t=>t.domain===e.id).length;return`<button type="button" class="pd-domain-tab${e.id===f?` active`:``}" data-domain-tab="${e.id}" title="${T(e.tagline)}">
        <span>${T(e.label)}</span>
        <span class="pd-domain-cnt">${t}</span>
      </button>`}).join(``))}function E(){let t=e.querySelector(`[data-pd-sidebar]`);if(!t)return;let n=a.find(e=>e.id===f),r=o.filter(e=>e.domain===f),i=`<div class="pd-nav-group">${T(n.label)}</div>`,s=r.filter(e=>!e.subgroup);for(let e of s){let t=e.id===d?` active`:``;i+=`<a class="pd-nav-item${t}" href="#${e.id}" data-nav-page="${e.id}"><span>${T(e.title)}</span></a>`}let c=[];for(let e of r)e.subgroup&&!c.includes(e.subgroup)&&c.push(e.subgroup);for(let e of c){let t=`${f}:${e}`,n=!v.has(t),a=r.filter(t=>t.subgroup===e);if(i+=`<button type="button" class="pd-sub-hdr" data-sub-hdr="${T(t)}" aria-expanded="${n}">
        <span>${T(e)}</span>
        <span class="pd-sub-chev">▸</span>
      </button>`,n){i+=`<div class="pd-sub-list">`;for(let e of a){let t=e.id===d?` active`:``;i+=`<a class="pd-nav-item${t}" href="#${e.id}" data-nav-page="${e.id}"><span>${T(e.title)}</span></a>`}i+=`</div>`}}t.innerHTML=i}function k(t,n){let r=e.querySelector(`[data-pd-lightbox]`),i=e.querySelector(`[data-lb-img]`),a=e.querySelector(`[data-lb-caption]`);r&&i&&a&&(i.src=t,i.alt=n,a.textContent=n,r.hidden=!1)}function A(){let t=e.querySelector(`[data-pd-lightbox]`);t&&(t.hidden=!0)}function j(t){let r=e.querySelector(`[data-pd-main]`),i=e.querySelector(`[data-pd-toc]`);if(!r||!i)return;_(),_=()=>{};let u=o.findIndex(e=>e.id===d),f=o[u>=0?u:0],m=u>0?o[u-1]:null,h=u>=0&&u<o.length-1?o[u+1]:null,g=a.find(e=>e.id===f.domain)?.label??f.domain,v=f.subgroup?`${g} · ${f.subgroup}`:g,b=f.heroMedia?C([f.heroMedia]):``,x=``;for(let e of f.sections){let t=e.media&&e.media.length>0?C(e.media):``,n=e.visual?`<figure class="pd-figure">${s[e.visual.id]}<figcaption>${T(e.visual.caption)}</figcaption></figure>`:``,r=e.widget?c(e.widget):``,i=``;if(e.code&&e.code.tabs.length>0){let t=Math.max(0,e.code.tabs.findIndex(e=>e.label===p)),n=e.code.tabs[t];i=`
          <div class="pd-code-block" data-code-block>
            <div class="pd-code-head">
              ${e.code.tabs.length>1?`<div class="pd-code-tabs" role="tablist">
                ${e.code.tabs.map((e,n)=>`<button type="button" role="tab" class="pd-code-tab${n===t?` active`:``}" data-code-tab="${n}" data-tab-label="${T(e.label)}">${T(e.label)}</button>`).join(``)}
              </div>`:`<span class="pd-code-lang">${T(e.code.title||n.label)}</span>`}
              <button type="button" class="pd-copy-btn" data-copy-code>Copy</button>
            </div>
            ${e.code.tabs.map((e,n)=>`<pre data-code-panel="${n}"${n===t?``:` hidden`}><code>${T(e.code)}</code></pre>`).join(``)}
          </div>`}x+=`
        <section data-sec-id="${e.id}">
          <h2>${T(e.heading)}</h2>
          ${e.html}
          ${t}
          ${n}
          ${r}
          ${i}
        </section>`}let S=`
      <div class="pd-pager">
        ${m?`<a class="pd-pager-btn prev" href="#${m.id}" data-nav-page="${m.id}">
                <span class="pd-pager-dir">← Previous</span>
                <span class="pd-pager-title">${T(m.title)}</span>
              </a>`:`<div></div>`}
        ${h?`<a class="pd-pager-btn next" href="#${h.id}" data-nav-page="${h.id}">
                <span class="pd-pager-dir">Next →</span>
                <span class="pd-pager-title">${T(h.title)}</span>
              </a>`:`<div></div>`}
      </div>`;if(r.innerHTML=`
      <article class="pd-article" data-doc-page="${f.id}">
        <div class="pd-eyebrow">${T(v)}</div>
        <h1>${T(f.title)}</h1>
        <p class="pd-lead">${T(f.lead)}</p>
        ${b}
        ${x}
        ${S}
      </article>`,r.querySelectorAll(`img[data-media]`).forEach(e=>{e.src=y(e.dataset.media)}),i.innerHTML=`
      <div class="pd-toc-title">On This Page</div>
      ${f.sections.map((e,t)=>`<a class="pd-toc-link${t===0?` active`:``}" href="#${f.id}/${e.id}" data-toc-id="${e.id}">${T(e.heading)}</a>`).join(``)}`,_=l(r),t){let e=r.querySelector(`[data-sec-id="${t}"]`);e?e.scrollIntoView({behavior:`smooth`,block:`start`}):r.scrollTop=0}else r.scrollTop=0;n||(document.title=`${f.title} — Prometheus Dynamics Docs`)}function M(t,r){let i=o.find(e=>e.id===t);if(!i)return;let a=d!==t,s=f!==i.domain;if(d=t,f=i.domain,i.subgroup&&v.delete(`${i.domain}:${i.subgroup}`),!n){let e=r?`#${t}/${r}`:`#${t}`;location.hash!==e&&history.replaceState(null,``,e)}s&&w(),a||s?(E(),j(r)):r&&e.querySelector(`[data-pd-main]`)?.querySelector(`[data-sec-id="${r}"]`)?.scrollIntoView({behavior:`smooth`,block:`start`})}function N(){return{input:e.querySelector(n?`#pd-rail-search-input`:`#pd-search`),results:e.querySelector(n?`#pd-rail-search-results`:`#pd-search-results`)}}function P(){e.querySelectorAll(`[data-docs-results]`).forEach(e=>{e.hidden=!0,e.innerHTML=``});let{results:t}=N();if(!t||!h||!m.trim())return;let n=D(m);t.hidden=!1,n.length===0?t.innerHTML=`<div class="pd-search-empty">No docs matched "${T(m)}".</div>`:(g>=n.length&&(g=0),t.innerHTML=n.map((e,t)=>`
        <button type="button" class="pd-search-hit${t===g?` active`:``}" data-hit-page="${e.pageId}" data-hit-sec="${e.sectionId}">
          <span class="pd-search-hit-title">
            <span>${T(e.sectionHeading)}</span>
            <span class="pd-search-hit-cat">${T(e.pageTitle)}</span>
          </span>
          <span class="pd-search-hit-snip">${T(e.snippet)}</span>
        </button>`).join(``))}let F=async t=>{let n=t.target;if(!n)return;let r=n.closest(`[data-domain-tab]`);if(r){let e=r.dataset.domainTab,t=o.find(t=>t.domain===e);t&&M(t.id);return}let i=n.closest(`[data-sub-hdr]`);if(i){let e=i.dataset.subHdr;v.has(e)?v.delete(e):v.add(e),E();return}let a=n.closest(`[data-zoom-src]`);if(a){k(a.dataset.zoomSrc,a.dataset.zoomCap??``);return}if(n.closest(`[data-lb-close]`)||n.matches(`[data-pd-lightbox]`)){A();return}let s=n.closest(`[data-nav-page]`);if(s){t.preventDefault(),M(s.dataset.navPage);return}let c=n.closest(`[data-toc-id]`);if(c){t.preventDefault();let n=c.dataset.tocId;e.querySelector(`[data-pd-main]`)?.querySelector(`[data-sec-id="${n}"]`)?.scrollIntoView({behavior:`smooth`,block:`start`}),e.querySelectorAll(`.pd-toc-link`).forEach(e=>e.classList.toggle(`active`,e===c));return}let l=n.closest(`[data-hit-page]`);if(l){t.preventDefault(),h=!1,P(),M(l.dataset.hitPage,l.dataset.hitSec);return}let d=n.closest(`[data-code-tab]`);if(d){let e=d.dataset.codeTab,t=d.dataset.tabLabel||``,n=d.closest(`[data-code-block]`);if(n&&(n.querySelectorAll(`[data-code-tab]`).forEach(e=>{e.classList.toggle(`active`,e===d)}),n.querySelectorAll(`[data-code-panel]`).forEach(t=>{t.hidden=t.dataset.codePanel!==e})),t){p=t;try{localStorage.setItem(`pd-docs-lang`,t)}catch{}}return}let f=n.closest(`[data-copy-code]`);if(f){let e=f.closest(`[data-code-block]`)?.querySelector(`[data-code-panel]:not([hidden])`)?.textContent??``;try{await navigator.clipboard.writeText(e),f.textContent=`Copied`,setTimeout(()=>{f.textContent=`Copy`},1400)}catch{f.textContent=`Copy failed`,setTimeout(()=>{f.textContent=`Copy`},1400)}}else n.closest(`[data-theme-toggle]`)&&S(u===`dark`?`light`:`dark`,!0)};e.addEventListener(`click`,F),e.querySelectorAll(`[data-docs-search]`).forEach(e=>{e.addEventListener(`input`,()=>{m=e.value,h=!0,g=0,P()}),e.addEventListener(`focus`,()=>{m.trim()&&(h=!0,P())}),e.addEventListener(`keydown`,t=>{let n=D(m);if(t.key===`ArrowDown`&&n.length>0)t.preventDefault(),g=(g+1)%n.length,P();else if(t.key===`ArrowUp`&&n.length>0)t.preventDefault(),g=(g-1+n.length)%n.length,P();else if(t.key===`Enter`&&n[g]){t.preventDefault();let e=n[g];h=!1,P(),M(e.pageId,e.sectionId)}else t.key===`Escape`&&(h=!1,P(),e.blur())})});let I=e=>{let t=e.target;!t?.closest(`.pd-search-wrap`)&&!t?.closest(`.pd-rail-search`)&&(h=!1,P())},L=e=>{if(e.key===`Escape`)A();else if(e.key===`/`&&document.activeElement?.tagName!==`INPUT`&&document.activeElement?.tagName!==`TEXTAREA`){let t=N().input;t&&(e.preventDefault(),t.focus())}},R=()=>{if(n)return;let[e,t]=location.hash.replace(/^#\/?/,``).split(`/`);e&&o.some(t=>t.id===e)&&M(e,t)},z=e=>{let t=e.data;t&&t.type===`atlas-theme`&&(t.theme===`dark`||t.theme===`light`)&&S(t.theme,!1)};return document.addEventListener(`click`,I),window.addEventListener(`keydown`,L),n||(window.addEventListener(`hashchange`,R),window.addEventListener(`message`,z)),w(),E(),j(),{setTheme(e){S(e,!1)},navigateTo:M,destroy(){_(),e.removeEventListener(`click`,F),document.removeEventListener(`click`,I),window.removeEventListener(`keydown`,L),n||(window.removeEventListener(`hashchange`,R),window.removeEventListener(`message`,z)),e.innerHTML=``}}}var A=document.getElementById(`docs-root`);if(A){let e=new URLSearchParams(location.search),t=e.get(`theme`),n=null;try{n=localStorage.getItem(`pd-docs-theme`)}catch{}let r=typeof window<`u`&&window.matchMedia&&window.matchMedia(`(prefers-color-scheme: dark)`).matches,i=t===`light`||t===`dark`?t:n===`light`||n===`dark`?n:r?`dark`:`light`;k(A,{embed:e.get(`embed`)===`1`,theme:i,flameSrc:`./prometheus-flame.png`,mediaBase:`./media`})}