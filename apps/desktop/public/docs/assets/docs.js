(function(){let e=document.createElement(`link`).relList;if(e&&e.supports&&e.supports(`modulepreload`))return;for(let e of document.querySelectorAll(`link[rel="modulepreload"]`))n(e);new MutationObserver(e=>{for(let t of e)if(t.type===`childList`)for(let e of t.addedNodes)e.tagName===`LINK`&&e.rel===`modulepreload`&&n(e)}).observe(document,{childList:!0,subtree:!0});function t(e){let t={};return e.integrity&&(t.integrity=e.integrity),e.referrerPolicy&&(t.referrerPolicy=e.referrerPolicy),t.credentials=e.crossOrigin===`use-credentials`?`include`:e.crossOrigin===`anonymous`?`omit`:`same-origin`,t}function n(e){if(e.ep)return;e.ep=!0;let n=t(e);fetch(e.href,n)}})();var e=[{id:`overview`,group:`Getting Started`,title:`Welcome & Prometheus Ecosystem`,lead:`One integrated robotics vision and hardware stack spanning Atlas, HeliOS, Raze, SystemCore, PDLib, and full PhotonVision / Limelight interoperability.`,keywords:[`welcome`,`ecosystem`,`atlas`,`helios`,`raze`,`systemcore`,`pdlib`,`orion`,`nt4`,`architecture`],sections:[{id:`ecosystem-overview`,heading:`How the Stack Fits Together`,html:`
<p>Prometheus Dynamics builds an end-to-end robotics stack where every layer speaks a single typed protocol (<strong>Orion</strong>) while bridging natively to <strong>WPILib NetworkTables 4 (NT4)</strong>:</p>
<div class="pd-grid">
  <div class="pd-card"><h4>Atlas <span class="pd-tag">Desktop + :5800</span></h4><p>Unified cockpit for discovery, flashing, A/B updates, camera tuning, calibration, pipeline graphs, 3D localization, LED Studio, and diagnostics.</p></div>
  <div class="pd-card"><h4>HeliOS <span class="pd-tag">A/B Linux</span></h4><p>Immutable coprocessor OS running <code>lemnosd</code> (hardware), <code>styx</code> (capture), <code>daedalusd</code> / <code>eidos</code> (vision), and Orion/NT4 bridges.</p></div>
  <div class="pd-card"><h4>Raze <span class="pd-tag">CM5 + OV9782</span></h4><p>Purpose-built FRC vision coprocessor with global-shutter CSI camera, BMI088 6-axis IMU, BMM150 mag, INA238 power monitor, and 16-LED SK6812 ring.</p></div>
  <div class="pd-card"><h4>SystemCore <span class="pd-tag">WPILib</span></h4><p>Next-generation FRC robot controller with native CAN-FD, local zero-copy Orion SHM, hardware vitals, and onboard NT4 broker.</p></div>
  <div class="pd-card"><h4>PDLib <span class="pd-tag">4 Languages</span></h4><p>Zero-<code>connect()</code> SDK for Java, C++20, Python, and Rust delivering FPGA-timestamped <code>Pose3d</code>, custom signals, and LED control.</p></div>
  <div class="pd-card"><h4>Mixed Fleet <span class="pd-tag">PV + Limelight</span></h4><p>Ingest existing PhotonVision cameras, Limelight NT4 poses, and remote MJPEG streams directly into HeliOS multi-pose fusion.</p></div>
</div>`,visual:{id:`architecture`,caption:`Figure 1 — SystemCore, Raze (HeliOS), Orion/NT4 transport, Atlas, and Elastic Dashboard topology.`}},{id:`competition-bringup`,heading:`10-Minute Robot Bring-Up Checklist`,html:`
<ol class="pd-steps">
  <li><strong>Connect &amp; power Raze:</strong> Supply clean <strong>≥ 5.0 V</strong> (via PoE splitter or dedicated 5V/5A VRM) and connect Ethernet to your robot switch or USB-C directly to your laptop.</li>
  <li><strong>Verify OS &amp; slot health:</strong> Open the board in Atlas. If it needs a fresh image or release update, see <a href="#flashing-boot-mode" data-nav-page="flashing-boot-mode">First-Time Flashing</a> or <a href="#ota-slots" data-nav-page="ota-slots">OTA Updates &amp; A/B Slots</a>.</li>
  <li><strong>Set team number &amp; hostname:</strong> Open <em>Orion &amp; NT4</em>, enter your FRC team number (e.g. <code>254</code> → <code>10.2.54.2</code>) and a descriptive hostname like <code>raze-front</code>.</li>
  <li><strong>Tune shutter &amp; calibrate:</strong> Lock short manual exposure in <a href="#cameras" data-nav-page="cameras">Cameras</a>, run 15–25 frame <a href="#calibration" data-nav-page="calibration">Intrinsic Calibration</a>, and enter your FLU mount offset in <a href="#mounting-extrinsics" data-nav-page="mounting-extrinsics">Extrinsic Mounting</a>.</li>
  <li><strong>Deploy a pipeline &amp; connect robot code:</strong> Activate <code>apriltag-live</code> (or <code>stereo-mapping-3d-live</code>) and wire <a href="#localization-code" data-nav-page="localization-code">PDLib into your SwerveDrivePoseEstimator</a>.</li>
</ol>`}]},{id:`raze-hardware`,group:`Getting Started`,title:`Raze Hardware Reference`,lead:`Complete electrical, optical, sensor, I/O, mounting, and thermal specification for the Raze vision coprocessor.`,keywords:[`raze`,`hardware`,`cm5`,`ov9782`,`bmi088`,`bmm150`,`ina238`,`sk6812`,`poe`,`power`,`brownout`,`thermal`],sections:[{id:`block-architecture`,heading:`Subsystem Block Diagram`,html:`
<p>Raze integrates a Raspberry Pi Compute Module 5 (CM5) with robotics-grade global-shutter imaging, deterministic inertial sensing, high-accuracy power telemetry, and a machined thermal enclosure.</p>`,visual:{id:`razeHardware`,caption:`Figure 2 — Raze hardware subsystems: CM5 compute, OV9782 CSI sensor, BMI088/BMM150 IMU, INA238 monitor, and 16-LED ring.`}},{id:`specs-table`,heading:`Core Hardware Specifications`,html:`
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
</div>`},{id:`power-brownout-thermal`,heading:`Power Supply (≥ 5.0 V), Brownouts & Mounting`,html:`
<div class="pd-callout warn">
  <div class="pd-callout-title">Supply Requirement: ≥ 5.0 V Under Load</div>
  Always power Raze at or above <strong>5.0 V</strong> (5.1 V nominal recommended) from a dedicated 5 A buck converter, FRC PoE injector, or clean PDH mini-power port. Voltage sagging below <strong>4.75 V</strong> during heavy drive current spikes can throttle CM5 clocks or trigger a brownout reboot — check Atlas's <em>Hardware → Power</em> chart after drive practice.
</div>
<ul>
  <li><strong>Rigid Mounting:</strong> Bolt the CNC enclosure directly to structural aluminum tubing using M3/M4 fasteners and threadlocker. Even a 1° flexible plastic bracket shift introduces ~7 cm of field pose error at 4 m range!</li>
  <li><strong>Thermal Clearance:</strong> The anodized aluminum shell acts as the CM5 heatsink. Leave ≥ 15 mm of airflow clearance around the rear fins and avoid wrapping the enclosure in foam or polycarbonate tape.</li>
  <li><strong>USB Strain Relief:</strong> Secure USB stereo or USB-C tether cables with zip-ties within 5 cm of the connector so match impacts never unseat a camera bus.</li>
</ul>`}]},{id:`led-status-codes`,group:`Getting Started`,title:`Raze LED Status Codes & Ring Behavior`,lead:`Live animated reference for all 15 Lemnos indicator/1 ring states, plus the 5-layer priority stack and brightness ceiling.`,keywords:[`led`,`status`,`ring`,`codes`,`indicator`,`lemnos`,`blink`,`flash`,`locate`,`link_lost`,`verify_mismatch`,`image_refused`],sections:[{id:`live-ring-codes`,heading:`All 15 Live Indicator States (indicator/1)`,html:`
<p>Every Raze board communicates boot, flashing, verification, connectivity, and fault states instantaneously on its 16-LED SK6812 ring without needing a laptop plugged in. Each animation below matches the exact live timing driven by <code>lemnosd</code>:</p>`,widget:`led-rings-showcase`},{id:`priority-and-ceiling`,heading:`5-Layer Priority Stack & Brightness Ceiling`,html:`
<p>Multiple subsystems can request the LED ring simultaneously. Lemnos resolves ownership deterministically using a strict 5-layer priority stack (shown above): <code>idle &lt; app / LED Studio &lt; state &lt; lamp &lt; locate</code>.</p>
<ul>
  <li><strong>Locate Always Wins:</strong> Clicking <em>Locate</em> in Atlas (or running <code>Ctrl+K → Locate</code>) temporarily overrides every other layer with a crisp 250 ms white blink so you can identify a specific board on a multi-camera robot in seconds.</li>
  <li><strong>Faults Override Robot Code:</strong> If the Orion link drops (<code>link_lost</code>) or a write/verify error occurs, Layer 3 (<code>state</code>) supersedes Layer 2 (<code>app</code>) so pit crew never mistake a faulted board for a running animation.</li>
  <li><strong>Global Brightness Ceiling:</strong> Atlas caps peak ring power by default to keep thermal dissipation and 5 V rail current modest (and prevent blinding camera sensors or match referees). Adjust the board's ceiling in <em>Hardware → LED Ring</em> or <em>LED Studio</em>.</li>
</ul>`}]}],t=[{id:`flashing-boot-mode`,group:`Flashing, Boot Mode & Updates`,title:`First-Time Flashing & USB Boot Mode`,lead:`Enter USB Boot Mode (with or without the BOOT button), flash signed HeliOS images, preserve /data calibrations, and verify block digests.`,keywords:[`flash`,`usb-boot`,`boot mode`,`rpiboot`,`fresh`,`wipe`,`backup`,`data`,`signature`,`digest`],sections:[{id:`usb-boot-workflow`,heading:`USB Boot & Flashing Flow`,html:`
<p>Atlas handles the entire USB boot-ROM handshake (<code>rpiboot</code>), signature check, eMMC write, and SHA-256 readback verification with zero host drivers or third-party flashing tools required.</p>`,visual:{id:`bootFlashFlow`,caption:`Figure 3 — Four-stage USB Boot flashing sequence from boot-ROM entry through verified HeliOS boot.`}},{id:`entering-boot-mode`,heading:`Entering USB Boot Mode (Two Methods)`,html:`
<div class="pd-grid">
  <div class="pd-card"><h4>Buttonless (Board Already Running) <span class="pd-tag">Recommended</span></h4><p>Connect USB-C and run <code>atlas usb-boot &lt;board-id&gt;</code> (or click <em>Enter USB Boot</em> in Atlas). The board reboots straight into Boot ROM without opening the enclosure.</p></div>
  <div class="pd-card"><h4>Hardware BOOT Button (Blank / Recovery) <span class="pd-tag">Always Works</span></h4><p>Unplug power, hold the recessed <strong>BOOT</strong> button on the Raze PCB, plug USB-C into your laptop, wait 2 seconds, then release BOOT. Atlas immediately lists a <em>Bootloader</em> entry in the sidebar.</p></div>
</div>
<ol class="pd-steps">
  <li><strong>Select the Bootloader device:</strong> Click the amber-dot entry under <em>Bootloaders</em> in Atlas's sidebar.</li>
  <li><strong>Choose your signed <code>.flash</code> image:</strong> Pick the official HeliOS release from the channel list or browse to a local <code>.flash</code> file. Atlas validates the cryptographic signature and SHA-256 manifest before writing a single byte.</li>
  <li><strong>Choose Fresh vs Slot Update:</strong>
    <ul>
      <li><strong>Slot Update (default):</strong> Writes the OS image while preserving your <code>/data</code> partition (camera calibrations, mount extrinsics, pipelines, and hostname).</li>
      <li><strong><code>--fresh</code> / Fresh Install:</strong> Rebuilds the A/B partition table cleanly (recommended on brand-new blank eMMC).</li>
      <li><strong><code>--wipe</code>:</strong> Erases <code>/data</code> back to factory defaults (export a <code>/data</code> backup first if you want to keep calibrations!).</li>
    </ul>
  </li>
  <li><strong>Watch the LED ring confirm:</strong> Blue blink (<code>receiving</code>) → green fill (<code>writing</code>) → yellow chase (<code>verifying</code>) → solid green (<code>done</code>) → automatic reboot into HeliOS.</li>
</ol>`,code:{title:`CLI flashing, buttonless USB boot, and /data backup`,tabs:[{lang:`bash`,label:`Atlas CLI`,code:`# 1. Reboot a running board straight into USB Boot Mode (no button needed)
atlas usb-boot raze-front

# 2. Flash a signed image while preserving /data (calibrations & pipelines)
atlas flash raze-front helios-raze-2026.1.0.flash

# 3. Clean factory flash (repartition + wipe /data)
atlas flash --fresh --wipe raze-front helios-raze-2026.1.0.flash

# 4. Back up and restore /data before a major migration
atlas data backup raze-front ./raze-front-data.tar.zst
atlas data restore raze-front ./raze-front-data.tar.zst`}]}}]},{id:`ota-slots`,group:`Flashing, Boot Mode & Updates`,title:`Over-the-Air (OTA) Updates & A/B Slots`,lead:`Update every Raze board over robot Ethernet without unplugging a single wire — protected by trial boots and automatic hardware watchdog rollback.`,keywords:[`ota`,`slots`,`a/b`,`trial boot`,`rollback`,`watchdog`,`trusted keys`,`signature`,`update`],sections:[{id:`ab-slot-architecture`,heading:`How A/B Trial Boots & Automatic Rollback Work`,html:`
<p>Every HeliOS board maintains two complete root OS slots (<strong>Slot A</strong> and <strong>Slot B</strong>) alongside a shared persistent <code>/data</code> volume. OTA updates never touch the currently running slot.</p>`,visual:{id:`otaRollback`,caption:`Figure 4 — Safe A/B OTA update lifecycle with automatic watchdog rollback on boot failure.`}},{id:`ota-steps`,heading:`Performing an OTA Update in Atlas`,html:`
<ol class="pd-steps">
  <li>Open the board in Atlas and click the <strong>OS &amp; Slots</strong> tab.</li>
  <li>Select a signed release (or drop a local <code>.flash</code> file) and click <strong>Install to Inactive Slot</strong>.</li>
  <li>Atlas streams the image over Orion (<code>:9200</code>), verifies the signature against your trusted keys (<em>Settings → Security</em>), and writes the inactive slot in the background.</li>
  <li>Click <strong>Reboot into Trial Slot</strong>. The hardware watchdog monitors boot health; once <code>lemnosd</code> and Orion report healthy, the slot commits cleanly.</li>
  <li><strong>Instant Rollback:</strong> Need to revert to last week's image before a playoff match? Click <strong>Switch Slot</strong> in <em>OS &amp; Slots</em> — zero flashing required.</li>
</ol>
<div class="pd-callout info">
  <div class="pd-callout-title">Trusted Signing Keys</div>
  By default Atlas refuses unsigned or untrusted images (triggering the solid-orange <code>image_refused</code> ring state). Manage release channels and custom team signing keys under <em>Settings → Security &amp; Trusted Keys</em>.
</div>`}]},{id:`networking`,group:`Flashing, Boot Mode & Updates`,title:`Networking, Hostnames & Orion`,lead:`Configure FRC competition static IPs, USB-NCM pit tethering, mDNS hostnames, Orion port 9200, On-Board Web UI 5800, and SystemCore SHM.`,keywords:[`networking`,`ip`,`static`,`dhcp`,`mdns`,`usb-ncm`,`orion`,`9200`,`5800`,`shm`,`hostname`],sections:[{id:`ports-and-transports`,heading:`Transport & Port Reference`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Service / Link</th><th>Address / Port</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><strong>Orion Control &amp; Data</strong></td><td>TCP/UDP <code>:9200</code></td><td>Primary Atlas, PDLib, and multi-board peer transport (auto-discovered via mDNS).</td></tr>
      <tr><td><strong>On-Board Atlas Web UI</strong></td><td>HTTP <code>:5800</code></td><td>Full browser-accessible Atlas cockpit served directly by every HeliOS board.</td></tr>
      <tr><td><strong>MJPEG Camera Streams</strong></td><td>HTTP <code>:5801+</code> / <code>:5800</code></td><td>Hardware-encoded preview streams auto-registered into NT4 <code>/CameraPublisher</code>.</td></tr>
      <tr><td><strong>WPILib NT4 Broker</strong></td><td>TCP <code>:5810</code></td><td>SystemCore NT4 server (<code>10.TE.AM.2:5810</code>) or Atlas Local NT4 Server on your laptop.</td></tr>
      <tr><td><strong>USB-NCM Direct Link</strong></td><td>Link-local USB subnet</td><td>Zero-config direct laptop-to-Raze Ethernet over USB-C (no router needed in the pits).</td></tr>
      <tr><td><strong>SystemCore Local SHM</strong></td><td>POSIX Shared Memory</td><td>Sub-millisecond zero-copy transport when HeliOS services run locally on SystemCore.</td></tr>
    </tbody>
  </table>
</div>`},{id:`frc-ip-plan`,heading:`Recommended FRC Competition IP & Hostname Plan`,html:`
<p>Give every coprocessor a clear, role-based hostname in <strong>Board → Orion &amp; NT4</strong> (for example <code>raze-front</code>, <code>raze-rear</code>, <code>raze-intake</code>). On competition fields, assign static IPs in the FRC vision range (<code>10.TE.AM.11 – 10.TE.AM.19</code>) so boards never wait on DHCP leases after a field power cycle:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Device</th><th>Hostname</th><th>Static IP (Team 1234)</th><th>Subnet / Gateway</th></tr></thead>
    <tbody>
      <tr><td>SystemCore Controller</td><td><code>systemcore.local</code></td><td><code>10.12.34.2</code></td><td><code>255.255.255.0</code> / <code>10.12.34.1</code></td></tr>
      <tr><td>Front Raze (AprilTag)</td><td><code>raze-front.local</code></td><td><code>10.12.34.11</code></td><td><code>255.255.255.0</code> / <code>10.12.34.1</code></td></tr>
      <tr><td>Rear Raze (AprilTag)</td><td><code>raze-rear.local</code></td><td><code>10.12.34.12</code></td><td><code>255.255.255.0</code> / <code>10.12.34.1</code></td></tr>
      <tr><td>Intake / Stereo Raze</td><td><code>raze-stereo.local</code></td><td><code>10.12.34.13</code></td><td><code>255.255.255.0</code> / <code>10.12.34.1</code></td></tr>
    </tbody>
  </table>
</div>`}]}],n=[{id:`cameras`,group:`Camera Setup & Calibration`,title:`Camera Controls, Exposure, Gain & USB Stereo`,lead:`Tune the OV9782 global-shutter CSI sensor for zero motion blur, hot-plug USB UVC and side-by-side stereo cameras, and capture MCAP recordings.`,keywords:[`cameras`,`ov9782`,`exposure`,`gain`,`isp`,`global shutter`,`uvc`,`usb stereo`,`styx-record`,`mcap`],sections:[{id:`global-shutter-tuning`,heading:`Tuning OV9782 Exposure & Gain for Moving Robots`,html:`
<p>Open <strong>Board → Cameras</strong> to tune Styx capture parameters live. The single most common cause of AprilTag dropouts during matches is <strong>auto-exposure</strong> choosing long shutter times (10–25 ms) under gym lighting, smearing tag corners whenever the robot rotates.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Control</th><th>AprilTag / Localization</th><th>Driver / Game-Piece View</th></tr></thead>
    <tbody>
      <tr><td><strong>Auto-Exposure (3A)</strong></td><td><strong>OFF (Manual)</strong></td><td>ON (or bounded auto)</td></tr>
      <tr><td><strong>Exposure (µs)</strong></td><td><code>600 – 2000 µs</code> (keep dark enough to freeze spin!)</td><td><code>4000 – 12000 µs</code></td></tr>
      <tr><td><strong>Analog Gain</strong></td><td><code>3.0 – 10.0 dB</code> (lift brightness without motion blur)</td><td><code>1.0 – 4.0 dB</code></td></tr>
      <tr><td><strong>Resolution / FPS</strong></td><td><code>1280×800 @ 60–120 FPS</code></td><td><code>640×480 @ 30 FPS</code></td></tr>
      <tr><td><strong>White Balance</strong></td><td>Manual / Fixed (irrelevant for luma tags)</td><td>Auto or Venue Preset</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout ok">
  <div class="pd-callout-title">Pit Lighting Rule of Thumb</div>
  Spin the robot chassis by hand in front of an AprilTag while watching the raw feed. If black tag edges stay razor-sharp with zero gray smearing, your shutter exposure is fast enough for competition teleop.
</div>`},{id:`usb-cameras-and-mcap`,heading:`Hot-Plug USB UVC, Side-by-Side Stereo & MCAP Capture`,html:`
<ul>
  <li><strong>Hot-Plug USB Cameras:</strong> Plug any UVC monocular camera (e.g. OV9281 / Arducam USB) or synchronized side-by-side stereo camera (e.g. <code>2560×720</code> / <code>2560×800</code>) into Raze's USB host port. Styx enumerates it automatically with no reboot.</li>
  <li><strong>Side-by-Side Stereo Mode:</strong> Select the full double-width mode in <em>Cameras</em>, then split it in Pipelines via <code>eidos:stereo.split_sbs</code> (see <a href="#nodes-stereo-slam" data-nav-page="nodes-stereo-slam">Stereo Depth &amp; 3D Reconstruction</a>).</li>
  <li><strong>Recording Match Clips (<code>styx-record</code> / MCAP):</strong> Record synchronized camera frames, IMU quaternions, and detections to <code>.mcap</code> files so programmers can replay real match footage offline to tune thresholds and fusion weights.</li>
</ul>`,code:{title:`Capture a 30-second synchronized MCAP replay clip on Raze`,tabs:[{lang:`bash`,label:`Board Terminal`,code:`# Record primary CSI camera + IMU + AprilTag outputs to /data/recordings/
styx-record --duration 30s --topics styx.source,lemnos.imu,detections \\
  --out /data/recordings/practice-match-04.mcap`}]}}]},{id:`calibration`,group:`Camera Setup & Calibration`,title:`Intrinsic Camera Calibration`,lead:`Measure focal length, principal point, and radial/tangential lens distortion in Atlas Calibration Studio for sub-centimeter 6-DOF AprilTag accuracy.`,keywords:[`calibration`,`intrinsics`,`charuco`,`checkerboard`,`reprojection`,`rms`,`distortion`,`json`],sections:[{id:`coverage-strategy`,heading:`Coverage, Angles & RMS Error Targets`,html:`
<p>Every wide-angle robotics lens exhibits radial barrel distortion that bends straight lines near the image edges. Without an accurate intrinsic calibration for the <strong>exact resolution</strong> your pipeline runs, distant AprilTags will report skewed ranges and noisy angles.</p>`,visual:{id:`calibrationCoverage`,caption:`Figure 5 — Target corner/angle coverage map and reprojection RMS error quality thresholds.`}},{id:`calibration-procedure`,heading:`Step-by-Step Calibration in Atlas`,html:`
<ol class="pd-steps">
  <li><strong>Print a flat target:</strong> Open <strong>Board → Calibration</strong>, select <em>ChArUco</em> (recommended — tolerates partial occlusion at frame edges) or <em>Checkerboard</em>, click <strong>Print Target</strong> at 100% scale (no "Fit to Page"!), and glue it flat onto rigid aluminum or foam board.</li>
  <li><strong>Verify square size:</strong> Measure a printed square with calipers and enter the exact millimeter dimension in Atlas.</li>
  <li><strong>Lock lens focus &amp; exposure:</strong> Tighten the M12 lens locking ring and set crisp manual exposure before capturing frame 1.</li>
  <li><strong>Capture 15–25 diverse views:</strong>
    <ul>
      <li>Fill all 4 corners and edges of the frame (this is what constrains <code>k1</code> / <code>k2</code> barrel distortion).</li>
      <li>Tilt the board ±20° to ±40° in pitch, yaw, and roll — never hold it strictly parallel to the lens on every shot.</li>
      <li>Include both close (0.4 m) and mid-range (1.5 m) captures.</li>
    </ul>
  </li>
  <li><strong>Solve &amp; inspect RMS:</strong> Click <strong>Solve Intrinsics</strong>. Confirm reprojection RMS is <strong>&lt; 0.5 px</strong> (ideally &lt; 0.35 px). If &gt; 1.0 px, drop blurry outlier shots and recapture.</li>
  <li><strong>Save &amp; back up:</strong> Click <strong>Save to Board</strong> (stored per camera + resolution under <code>/data</code>) and optionally click <strong>Export JSON</strong> to archive in your robot Git repo.</li>
</ol>`}]},{id:`mounting-extrinsics`,group:`Camera Setup & Calibration`,title:`Extrinsic Mounting & 3D Coordinate Frames`,lead:`Master the WPILib FLU coordinate frame, configure camera-to-robot transforms in Atlas, and validate alignment across Field, Robot, and Tag Space.`,keywords:[`extrinsics`,`mount`,`flu`,`coordinate`,`roll`,`pitch`,`yaw`,`field space`,`robot space`,`tag space`,`mount solve`],sections:[{id:`flu-convention`,heading:`WPILib FLU Axes & Right-Hand Rotation Rule`,html:`
<p>Prometheus Dynamics uses the exact WPILib / FRC <strong>FLU (Forward-Left-Up)</strong> right-handed coordinate frame everywhere — CAD, Atlas 3D, HeliOS, and PDLib:</p>
<ul>
  <li><strong>+X Forward:</strong> Toward the robot's front intake/bumper.</li>
  <li><strong>+Y Left:</strong> Toward the robot's left side when looking forward.</li>
  <li><strong>+Z Up:</strong> Vertically upward from the carpet plane (<code>z = 0</code>).</li>
  <li><strong>+Roll:</strong> Right side tilts down (right-hand thumb along +X).</li>
  <li><strong>+Pitch:</strong> Camera nose tilts <strong>downward</strong> (right-hand thumb along +Y). A camera pitched 20° <em>upward</em> toward high field tags has <code>pitch = -20°</code>!</li>
  <li><strong>+Yaw:</strong> Rotates counter-clockwise / to the <strong>left</strong> (right-hand thumb along +Z). A rear-facing camera has <code>yaw = 180°</code>.</li>
</ul>`,visual:{id:`fluCoordinates`,caption:`Figure 6 — WPILib FLU chassis frame, camera mount extrinsic vector, and Tag → Robot → Field transform chain.`}},{id:`verifying-in-3d-spaces`,heading:`Validating Mounts with 1-Click Mount Solve & 3D Spaces`,html:`
<ol class="pd-steps">
  <li><strong>Enter CAD values first:</strong> Open <strong>Board → Localization</strong> (or <em>Calibration → Mount</em>) and type your CAD <code>(tx, ty, tz, roll, pitch, yaw)</code> from robot center on the floor to the camera optical center.</li>
  <li><strong>Check Robot Space:</strong> Hold an AprilTag 1.0 m directly in front of the robot bumper. In <em>Robot Space</em>, the tag should render 1.0 m straight ahead at the true floor height with its face parallel to the bumper.</li>
  <li><strong>Use 1-Click Mount Solve:</strong> Place your robot at a known measured spot facing a known field tag and click <strong>Sync Mount</strong> — Atlas computes the exact 6-DOF extrinsic residual to eliminate bracket bend or lens tilt error.</li>
  <li><strong>Audit in Tag Space &amp; Field Space:</strong> Use <em>Tag Space</em> to verify single-tag PnP stability with the ground locked cleanly at <code>y = 0</code>, then switch to <em>Field Space</em> and drive your robot around multiple tags to verify seamless multi-camera overlap.</li>
</ol>`}]}],r=[{id:`pipelines-guide`,group:`Pipelines & Vision Studio`,title:`Building Vision Pipelines in Atlas`,lead:`Compose zero-allocation Daedalus / Eidos vision graphs, tune live parameters, inspect per-node microsecond heatmaps, and deploy hot to daedalusd.`,keywords:[`pipelines`,`daedalus`,`daedalusd`,`eidos`,`graph`,`nodes`,`heatmap`,`timing`,`fps`,`deploy`],sections:[{id:`graph-workflow`,heading:`Visual Graph Editor Workflow`,html:`
<p>Every HeliOS board runs <code>daedalusd</code>, a zero-allocation steady-state vision runtime that executes typed node graphs deterministically. Open <strong>Board → Pipelines</strong> and switch to <strong>Graph</strong> mode to build or customize any pipeline:</p>
<ol class="pd-steps">
  <li><strong>Open the Nodes Drawer:</strong> Click the <em>Nodes</em> tab on the left drawer to browse color-coded categories (<em>Camera &amp; Input</em>, <em>Filters</em>, <em>Color &amp; Morph</em>, <em>Fiducials</em>, <em>Depth &amp; 3D</em>, <em>Pose &amp; Geometry</em>, <em>Sensors</em>).</li>
  <li><strong>Add &amp; Wire Typed Ports:</strong> Drag or click nodes onto the canvas and connect compatible output → input pins (<code>Frame</code>, <code>Mask</code>, <code>Detections</code>, <code>Pose</code>, <code>Depth</code>, <code>Scalar</code>). Type mismatches are prevented automatically.</li>
  <li><strong>Tune Parameters Live:</strong> Select any node to edit numeric sliders, dropdown enums, or string fields (such as MJPEG URLs, NT4 table names, or Orion peer topics) in the right-hand inspector.</li>
  <li><strong>Deploy to <code>daedalusd</code>:</strong> Click <strong>Apply</strong> to compile and hot-swap the running graph with zero board reboot.</li>
  <li><strong>Profile with the Timing Heatmap:</strong> Each node header glows green (&lt; 2 ms), amber (2–6 ms), or crimson (&gt; 8 ms) with exact microsecond execution times so bottlenecks jump out immediately.</li>
</ol>`},{id:`zero-alloc-tips`,heading:`Keeping Steady-State Latency Under 10 ms`,html:`
<ul>
  <li><strong>Downscale before expensive ops:</strong> Insert <code>eidos:filter.pyramid_down</code> before Canny or contour extraction if you don't need full 1280×800 pixel resolution.</li>
  <li><strong>Keep preview streams independent:</strong> Lowering the Elastic MJPEG stream to <code>640×480 @ 15 FPS</code> saves network bandwidth while <code>eidos:apriltag</code> continues running at full 1280×800 @ 60–120 FPS internally.</li>
  <li><strong>Avoid unnecessary copies:</strong> Daedalus reuses pre-allocated frame buffers in steady state; prefer single-pass fused operators (like <code>eidos:apriltag</code>) over chaining redundant grayscale/copy nodes.</li>
</ul>`}]},{id:`presets`,group:`Pipelines & Vision Studio`,title:`Built-In Vision Presets`,lead:`Complete architectural breakdown of all five production-ready HeliOS presets: apriltag-live, mapping-3d-live, mono-depth-live, stereo-depth-live, and stereo-mapping-3d-live.`,keywords:[`presets`,`apriltag-live`,`mapping-3d-live`,`mono-depth-live`,`stereo-depth-live`,`stereo-mapping-3d-live`],sections:[{id:`preset-diagrams`,heading:`Reference Preset Topologies`,html:`
<p>Switch between presets in one click from <strong>Pipelines → Simple / Presets</strong>. Each preset can be cloned into Graph mode as a starting point for custom competition extensions.</p>`,visual:{id:`pipelinePresets`,caption:`Figure 7 — Node-graph topologies for apriltag-live (top) and stereo-mapping-3d-live (bottom).`}},{id:`preset-comparison`,heading:`All 5 Built-In Presets Compared`,html:`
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
</div>`}]},{id:`custom-outputs`,group:`Pipelines & Vision Studio`,title:`Custom Pipeline Output Ports`,lead:`Expose any custom Daedalus node output over the Host Bridge (<resource>.outputs) so PDLib reads typed doubles, booleans, strings, and JSON directly in robot code.`,keywords:[`custom outputs`,`outputs`,`host bridge`,`daedalus`,`signals`,`pdlib`,`json`,`double`,`bool`],sections:[{id:`wiring-host-outputs`,heading:`Publishing Custom Signals Over <resource>.outputs`,html:`
<p>Beyond standard AprilTag poses, teams often want custom vision signals — such as <em>"is an orange game piece centered in the intake?"</em>, <em>"distance to closest obstacle in meters"</em>, or <em>"target yaw angle in degrees"</em>.</p>
<ol class="pd-steps">
  <li>In <strong>Pipelines → Graph</strong>, wire any scalar, boolean, string, or structured output pin into the <strong>Host Output</strong> sink node and name the port (e.g. <code>note_detected</code>, <code>note_yaw_deg</code>, <code>obstacle_dist_m</code>).</li>
  <li>Click <strong>Apply</strong>. HeliOS publishes the key-value map automatically on Orion topic <code>&lt;resource&gt;.outputs</code> (and mirrors scalars to NT4 when enabled).</li>
  <li>Read the signal in PDLib with full freshness tracking (<code>ageSeconds()</code>, <code>hasUpdated()</code>, <code>getOrDefault()</code>):</li>
</ol>`,code:{title:`Reading custom pipeline output ports in PDLib`,tabs:[{lang:`java`,label:`Java`,code:`var intakeCam = new RazeCamera("raze-intake");
var hasNote   = intakeCam.boolOutput("note_detected");
var noteYaw   = intakeCam.doubleOutput("note_yaw_deg");

// Inside robotPeriodic():
hasNote.refresh();
noteYaw.refresh();
if (hasNote.ageSeconds() < 0.15 && hasNote.getOrDefault(false)) {
  double steeringErrDeg = noteYaw.getOrDefault(0.0);
  intakeDrive.trackHeading(steeringErrDeg);
}`},{lang:`cpp`,label:`C++20`,code:`pdlib::RazeCamera intake_cam{"raze-intake"};
auto has_note = intake_cam.BoolOutput("note_detected");
auto note_yaw = intake_cam.DoubleOutput("note_yaw_deg");

has_note.Refresh();
note_yaw.Refresh();
if (has_note.AgeSeconds() < 0.15 && has_note.ValueOr(false)) {
  TrackHeading(note_yaw.ValueOr(0.0));
}`},{lang:`python`,label:`Python`,code:`intake_cam = RazeCamera("raze-intake")
has_note = intake_cam.bool_output("note_detected")
note_yaw = intake_cam.double_output("note_yaw_deg")

has_note.refresh()
note_yaw.refresh()
if has_note.age_seconds() < 0.15 and has_note.value_or(False):
    track_heading(note_yaw.value_or(0.0))`},{lang:`rust`,label:`Rust`,code:`let intake_cam = RazeCamera::new("raze-intake");
let mut has_note = intake_cam.bool_output("note_detected");
let mut note_yaw = intake_cam.double_output("note_yaw_deg");

has_note.refresh();
note_yaw.refresh();
if has_note.age_seconds() < 0.15 && has_note.value_or(false) {
    track_heading(note_yaw.value_or(0.0));
}`}]}}]}],i=[{id:`nodes-sources`,group:`Built-In Node Libraries`,title:`Sources & External Feeds`,lead:`Ingest native CSI/USB cameras, stereo pairs, remote HTTP MJPEG streams, Limelight NT4 tables, PhotonVision poses, and peer Orion nodes.`,keywords:[`sources`,`styx.source`,`styx.second`,`styx.stereo_source`,`styx.mjpeg_source`,`limelight`,`photonvision`,`orion_pose_source`,`orion_imu_source`],sections:[{id:`sources-reference`,heading:`Source Nodes Reference`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Outputs</th><th>Key Parameters</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>styx.source</code></td><td><code>frame: Frame</code></td><td><code>camera</code>, <code>mode</code>, <code>exposure_us</code></td><td>Primary CSI (OV9782) or default USB UVC camera capture.</td></tr>
      <tr><td><code>styx.second</code></td><td><code>frame: Frame</code></td><td><code>camera</code>, <code>mode</code></td><td>Secondary hot-plug USB UVC or second CSI camera on the same board.</td></tr>
      <tr><td><code>styx.stereo_source</code></td><td><code>left: Frame</code>, <code>right: Frame</code></td><td><code>left_cam</code>, <code>right_cam</code>, <code>sync_ms</code></td><td>Synchronized dual-camera stereo pair feeding disparity/depth nodes.</td></tr>
      <tr><td><code>styx.mjpeg_source</code></td><td><code>frame: Frame</code></td><td><code>url</code>, <code>max_fps</code>, <code>timeout_ms</code></td><td>Pulls any HTTP MJPEG feed (e.g. PhotonVision <code>:1182/stream.mjpg</code> or peer Raze <code>:5800</code>) for centralized processing.</td></tr>
      <tr><td><code>helios.nt4_limelight_source</code></td><td><code>pose: Pose</code>, <code>detections</code></td><td><code>table</code> (e.g. <code>limelight</code>), <code>min_tags</code>, <code>max_ambiguity</code></td><td>Reads Limelight <code>botpose_wpiblue</code> / MegaTag2 from NT4 with tag-count &amp; ambiguity filtering.</td></tr>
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
}`}]}}]},{id:`nodes-filters`,group:`Built-In Node Libraries`,title:`Filters & Preprocessing`,lead:`Interactive CV workbench and reference for Gaussian blur, median denoise, Sobel gradients, Canny edges, pyramid downscaling, and radial undistortion.`,keywords:[`filters`,`gaussian`,`median`,`sobel`,`canny`,`pyramid`,`undistort`,`preprocessing`,`cv`,`visualizer`],sections:[{id:`interactive-filters`,heading:`Interactive Before → After Filter Visualizer`,html:`
<p>Click any filter operation below and drag the parameter slider to see live pixel-by-pixel preprocessing on a synthetic FRC AprilTag + game-piece frame:</p>`,widget:`cv-filters-demo`},{id:`filters-table`,heading:`Filter & Preprocessing Nodes Reference`,html:`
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
</div>`}]},{id:`nodes-color-morphology`,group:`Built-In Node Libraries`,title:`Color, Thresholding & Morphology`,lead:`Interactive visualizer and reference for HSV color masking, Otsu/adaptive thresholding, erode, dilate, morphological open/close, and blob contour extraction.`,keywords:[`hsv`,`color`,`threshold`,`otsu`,`erode`,`dilate`,`morphology`,`open`,`close`,`contours`,`blobs`,`centroid`],sections:[{id:`interactive-color-morph`,heading:`Interactive Color & Morphology Pipeline Visualizer`,html:`
<p>Step through every stage of an FRC game-piece detector below. Try dragging <strong>Target Hue</strong> away from <code>24°</code> (orange) toward <code>220°</code> (blue) to watch the mask switch from the game pieces to the blue alliance bumper:</p>`,widget:`cv-color-morph-demo`},{id:`color-morph-table`,heading:`Color, Thresholding & Morphology Nodes Reference`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Key Parameters</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:color.hsv_threshold</code></td><td><code>frame → mask</code></td><td><code>h_min/max</code>, <code>s_min/max</code>, <code>v_min/max</code></td><td>Fast hue-selective game-piece masking (tune visually in <em>Tools → Color Calibration</em>).</td></tr>
      <tr><td><code>eidos:threshold.otsu</code></td><td><code>frame → mask</code></td><td><code>invert</code></td><td>Automatic bimodal luminance thresholding for high-contrast reflective or backlit targets.</td></tr>
      <tr><td><code>eidos:threshold.adaptive</code></td><td><code>frame → mask</code></td><td><code>block_size</code>, <code>c_offset</code></td><td>Handles uneven arena spotlight gradients across the image.</td></tr>
      <tr><td><code>eidos:morph.erode</code></td><td><code>mask → mask</code></td><td><code>radius</code>, <code>iterations</code></td><td>Shrinks mask edges to delete isolated background speckles.</td></tr>
      <tr><td><code>eidos:morph.dilate</code></td><td><code>mask → mask</code></td><td><code>radius</code>, <code>iterations</code></td><td>Expands mask regions to bridge broken target silhouettes.</td></tr>
      <tr><td><code>eidos:morph.open</code></td><td><code>mask → mask</code></td><td><code>radius</code></td><td>Erode → Dilate: wipes speckle noise while preserving true target size.</td></tr>
      <tr><td><code>eidos:morph.close</code></td><td><code>mask → mask</code></td><td><code>radius</code></td><td>Dilate → Erode: fills internal glare pinholes inside game pieces.</td></tr>
      <tr><td><code>eidos:contours.extract</code></td><td><code>mask → detections</code></td><td><code>min_area</code>, <code>aspect_min/max</code>, <code>sort_by</code></td><td>Extracts filtered bounding boxes, centroids, target yaw/pitch, and area rankings.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-fiducials`,group:`Built-In Node Libraries`,title:`AprilTag & Fiducial Detectors`,lead:`Five-stage AprilTag 36h11 / 16h5 / ArUco detection, subpixel corner refinement, IPPE planar 6-DOF pose estimation, and multi-tag field solving.`,keywords:[`apriltag`,`36h11`,`16h5`,`aruco`,`fiducial`,`ippe`,`sqpnp`,`ambiguity`,`decimate`,`subpixel`],sections:[{id:`apriltag-stages`,heading:`5-Stage Fiducial Pipeline`,html:`
<p><code>eidos:apriltag</code> executes all five stages inside a single zero-allocation pass, outputting both individual tag poses (with IPPE ambiguity ratios) and a joint multi-tag field pose when 2 or more known field tags are visible simultaneously.</p>`,visual:{id:`apriltagPipeline`,caption:`Figure 8 — Quad detection, bit decoding, subpixel refinement, IPPE 6-DOF solve, and multi-tag field solve.`}},{id:`apriltag-tuning`,heading:`Key Parameters & Tuning Tradeoffs`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Guidance</th></tr></thead>
    <tbody>
      <tr><td><code>family</code></td><td><code>36h11</code></td><td>Standard FRC competition family (also supports <code>16h5</code> and <code>ArUco</code>).</td></tr>
      <tr><td><code>tag_size_m</code></td><td><code>0.1651</code> (6.5 in)</td><td>Verify each season's official FRC manual tag inner black-square dimension!</td></tr>
      <tr><td><code>quad_decimate</code></td><td><code>1.0</code> or <code>2.0</code></td><td><code>2.0</code> runs ~3× faster for near/mid tags; <code>1.0</code> maximizes detection range past 4.5 m.</td></tr>
      <tr><td><code>refine_edges</code></td><td><code>true</code></td><td>Always keep enabled — subpixel corner refinement cuts 6-DOF distance jitter by &gt; 5×.</td></tr>
      <tr><td><code>max_ambiguity</code></td><td><code>0.20</code></td><td>Rejects single-tag poses whose secondary IPPE solution is nearly as plausible as the primary.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-stereo-slam`,group:`Built-In Node Libraries`,title:`Stereo Depth & 3D Reconstruction`,lead:`Split side-by-side stereo feeds, compute metric SGBM disparity and inverse depth, build live Robot Space point clouds, and integrate Field Space 3D maps.`,keywords:[`stereo`,`depth`,`sgbm`,`split_sbs`,`point cloud`,`slam`,`live_map`,`dense.map`,`export.depth_json`,`export.map_json`],sections:[{id:`stereo-pipeline-flow`,heading:`Side-by-Side Stereo → Disparity → 3D Reconstruction`,html:`
<p>Stereo depth recovers true metric distance <code>Z = (f · B) / d</code> directly from horizontal pixel disparity <code>d</code> between rectified left and right images — no AprilTag needed to detect field obstacles, bumpers, or game pieces in 3D.</p>`,visual:{id:`stereoSlam`,caption:`Figure 9 — From synchronized L|R stereo frames through SGBM disparity to live Robot Space and Field Space 3D maps.`}},{id:`stereo-nodes-table`,heading:`Stereo Depth & 3D Mapping Nodes Reference`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Key Parameters</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:stereo.split_sbs</code></td><td><code>frame → left, right</code></td><td><code>swap_lr</code>, <code>crop_px</code></td><td>Splits a horizontal side-by-side stereo USB stream (e.g. 2560×720) into separate L &amp; R frames.</td></tr>
      <tr><td><code>eidos:depth.stereo</code></td><td><code>left, right → depth</code></td><td><code>num_disparities</code>, <code>block_size</code>, <code>uniqueness</code></td><td>Semi-Global Block Matching (SGBM) disparity and calibrated metric depth map.</td></tr>
      <tr><td><code>eidos:dense.map</code></td><td><code>depth, frame → cloud</code></td><td><code>min_z_m</code>, <code>max_z_m</code>, <code>stride</code></td><td>Back-projects RGB + depth pixels into a metric 3D point cloud in camera/robot coordinates.</td></tr>
      <tr><td><code>eidos:mapping.live_map</code></td><td><code>cloud, pose → map</code></td><td><code>voxel_m</code>, <code>max_points</code>, <code>decay_s</code></td><td>Integrates posed clouds into a persistent Field Space voxelized 3D reconstruction.</td></tr>
      <tr><td><code>eidos:export.depth_json</code></td><td><code>cloud → topic</code></td><td><code>max_points</code>, <code>hz</code></td><td>Publishes live Robot Space depth point clouds to Atlas 3D (with live HUD point count).</td></tr>
      <tr><td><code>eidos:export.map_json</code></td><td><code>map → topic</code></td><td><code>max_points</code>, <code>hz</code></td><td>Publishes accumulated Field Space 3D reconstruction clouds to Atlas 3D.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-fusion-sensors`,group:`Built-In Node Libraries`,title:`Localization Fusion & Hardware Sensors`,lead:`Combine multiple cameras, PhotonVision, Limelight, and high-rate Lemnos IMU sensors with Mahalanobis outlier gating and IMU heading coasting.`,keywords:[`fusion`,`imu_fuse`,`multi_pose_fuse`,`lemnos.imu`,`lemnos.orientation`,`lemnos.magnetometer`,`lemnos.power`,`lemnos.thermal`,`lemnos.lights`],sections:[{id:`fusion-topology-overview`,heading:`Outlier-Gated Multi-Pose Fusion & IMU Coasting`,html:`
<p><code>eidos:localization.multi_pose_fuse</code> accepts poses from any mix of local Raze cameras, peer Orion boards, Limelight NT4 tables, and PhotonVision nodes alongside a high-rate IMU stream. Each measurement is latency-compensated, gated against planar-flip ambiguity and Mahalanobis distance from the predicted state, and blended by inverse covariance — while the IMU provides smooth dead-reckoned heading coasting between tag sightings.</p>`,visual:{id:`multiSourceFusion`,caption:`Figure 10 — Multi-source pose + IMU fusion topology feeding SystemCore, PDLib, and Atlas 3D.`}},{id:`fusion-and-lemnos-table`,heading:`Fusion & Lemnos Hardware Sensor Nodes`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Outputs</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:localization.imu_fuse</code></td><td><code>robot_pose: Pose</code></td><td>Fuses single-board AprilTag poses with the onboard BMI088 IMU orientation.</td></tr>
      <tr><td><code>eidos:localization.multi_pose_fuse</code></td><td><code>robot_pose: Pose</code></td><td>Fuses N native + external poses (Limelight, PhotonVision, peer Orion) + IMU with outlier rejection.</td></tr>
      <tr><td><code>lemnos.imu</code></td><td><code>accel</code>, <code>gyro</code></td><td>Raw high-rate BMI088 accelerometer (m/s²) and gyroscope (rad/s).</td></tr>
      <tr><td><code>lemnos.orientation</code></td><td><code>quat</code>, <code>euler</code></td><td>Mahony-fused 3D orientation quaternion and roll/pitch/yaw angles.</td></tr>
      <tr><td><code>lemnos.magnetometer</code></td><td><code>mag</code></td><td>BMM150 3-axis magnetic field vector (µT).</td></tr>
      <tr><td><code>lemnos.power</code></td><td><code>volts</code>, <code>amps</code>, <code>watts</code></td><td>INA238 bus voltage, current draw, and power telemetry for brownout monitoring.</td></tr>
      <tr><td><code>lemnos.thermal</code></td><td><code>temp_c</code></td><td>CM5 SoC and enclosure thermal sensors.</td></tr>
      <tr><td><code>lemnos.lights</code></td><td><em>action sink</em></td><td>Drives the 16-LED SK6812 ring (Layer 2) directly from vision state (e.g. green on tag lock).</td></tr>
      <tr><td><code>lemnos.catalog / read / write</code></td><td><em>generic I/O</em></td><td>Enumerates and reads/writes any Lemnos driver attribute declared on the board.</td></tr>
    </tbody>
  </table>
</div>`}]}],a=[{id:`pdlib-quickstart`,group:`Robot Code & Localization`,title:`PDLib SDK & Installation`,lead:`Install PDLib via VendorDep, Gradle, CMake, pip, or Cargo — zero manual connect() boilerplate, automatic peer discovery, and deterministic per-signal .refresh() freshness guards.`,keywords:[`pdlib`,`vendordep`,`gradle`,`cmake`,`python`,`rust`,`refresh`,`ageseconds`,`hasupdated`,`sequence`,`install`],sections:[{id:`pdlib-architecture`,heading:`Zero-connect() Discovery & Signal Freshness`,html:`
<p>PDLib is designed so robot code never stalls on sockets, never throws uncaught connection exceptions during boot, and never silently uses stale vision data after a camera cable unplugs. Construct a device handle by IP, mDNS hostname, friendly name, or Orion board ID — PDLib connects and reconnects automatically in the background.</p>`,visual:{id:`pdlibLifecycle`,caption:`Figure 11 — PDLib background I/O, FPGA timestamp sync, and deterministic .refresh() signal guards.`}},{id:`pdlib-install`,heading:`Installation (Java VendorDep, C++20, Python, Rust)`,html:`
<p>Drop the official VendorDep JSON into your WPILib project's <code>vendordeps/</code> folder (for Java or C++20), or add the package directly in Python / Rust:</p>`,code:{title:`Install PDLib in your robot project`,tabs:[{lang:`json`,label:`Java / C++ VendorDep`,code:`// vendordeps/PDLib-2026.json  (use PDLib-2027.json for WPILib 2027 / SystemCore)
{
  "fileName": "PDLib-2026.json",
  "name": "PDLib",
  "version": "2026.1.0",
  "frcYear": "2026",
  "uuid": "7c9e2b40-4a1f-4d8e-9b12-8a5c3f1d2e01",
  "mavenUrls": ["https://maven.prometheusdynamics.ca/releases"],
  "jsonUrl": "https://maven.prometheusdynamics.ca/PDLib-2026.json",
  "javaDependencies": [
    { "groupId": "ca.prometheusdynamics.pdlib", "artifactId": "pdlib-java", "version": "2026.1.0" }
  ],
  "cppDependencies": [
    { "groupId": "ca.prometheusdynamics.pdlib", "artifactId": "pdlib-cpp", "version": "2026.1.0", "headerClassifier": "headers", "sharedLibrary": false }
  ]
}`},{lang:`python`,label:`Python`,code:`# Install PDLib for RobotPy / SystemCore Python projects
pip install prometheus-pdlib>=2026.1`},{lang:`toml`,label:`Rust`,code:`# Cargo.toml
[dependencies]
pdlib = "2026.1"`}]}},{id:`freshness-api`,heading:`Freshness & Sequence Guards`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Method</th><th>Returns</th><th>Why You Should Use It</th></tr></thead>
    <tbody>
      <tr><td><code>signal.refresh()</code></td><td><code>this</code></td><td>Snapshots the latest atomic sample from the background thread once per loop tick.</td></tr>
      <tr><td><code>signal.hasUpdated()</code></td><td><code>boolean</code></td><td><code>true</code> only if a newer frame arrived since the previous <code>refresh()</code> — avoids double-adding identical vision frames!</td></tr>
      <tr><td><code>signal.ageSeconds()</code></td><td><code>double</code></td><td>Elapsed seconds since sensor capture (FPGA-synced). Reject samples older than <code>0.20 s</code>.</td></tr>
      <tr><td><code>signal.sequence()</code></td><td><code>long</code></td><td>Monotonic frame counter for dropped-frame telemetry and deterministic logging.</td></tr>
      <tr><td><code>signal.getValueOrThrow()</code></td><td><code>T</code></td><td>Strict read for autonomous assertions when a valid measurement is mandatory.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`localization-code`,group:`Robot Code & Localization`,title:`Robot Localization & Pose Estimator Guide`,lead:`Production-ready multi-camera WPILib SwerveDrivePoseEstimator integration in Java, C++20, Python, and Rust with distance-scaled standard deviations and outlier rejection.`,keywords:[`swervedriveposeestimator`,`pose estimator`,`localization`,`java`,`cpp`,`python`,`rust`,`std devs`,`ambiguity`,`multi-camera`],sections:[{id:`best-practices`,heading:`Competition Pose-Rejection Rules`,html:`
<p>Before calling <code>addVisionMeasurement()</code>, always run four cheap sanity checks on every camera sample:</p>
<ol class="pd-steps">
  <li><strong>Freshness &amp; new frame:</strong> Require <code>hasUpdated()</code> and <code>ageSeconds() &lt; 0.20</code> so you never feed duplicate or stale frames into the Kalman filter.</li>
  <li><strong>Bounds check:</strong> Reject poses outside the physical field perimeter (<code>x ∈ [-0.5, 18.0] m</code>, <code>y ∈ [-0.5, 8.8] m</code>, <code>|z| &lt; 0.6 m</code>).</li>
  <li><strong>Ambiguity gate:</strong> For single-tag observations (<code>tagCount == 1</code>), drop frames with <code>ambiguity &gt; 0.20</code> or average tag distance <code>&gt; 4.0 m</code>.</li>
  <li><strong>Distance-scaled standard deviations:</strong> Scale XY trust quadratically with distance and divide by <code>tagCount</code>. Trust multi-tag heading (<code>~0.12 rad</code>) while leaving single-tag heading loose so your drivetrain gyro stays authoritative.</li>
</ol>`},{id:`full-subsystem-code`,heading:`Multi-Camera VisionSubsystem (Java, C++20, Python, Rust)`,html:`<p>Drop this complete subsystem into your robot project and pass all of your Raze hostnames in the constructor:</p>`,code:{title:`Production Multi-Camera SwerveDrivePoseEstimator Fusion`,tabs:[{lang:`java`,label:`Java`,code:`import ca.prometheusdynamics.pdlib.RazeCamera;
import ca.prometheusdynamics.pdlib.VisionPoseSignal;
import edu.wpi.first.math.VecBuilder;
import edu.wpi.first.math.estimator.SwerveDrivePoseEstimator;
import java.util.List;

public class VisionSubsystem {
  private final List<VisionPoseSignal> poseSignals;

  public VisionSubsystem(String... boardNames) {
    this.poseSignals = java.util.Arrays.stream(boardNames)
        .map(name -> new RazeCamera(name).visionPose())
        .toList();
  }

  public void updatePoseEstimator(SwerveDrivePoseEstimator estimator, double gyroRateDegPerSec) {
    // Reject vision during extreme spin rates (> 360 deg/s)
    if (Math.abs(gyroRateDegPerSec) > 360.0) return;

    for (var sig : poseSignals) {
      sig.refresh();
      if (!sig.hasUpdated() || sig.ageSeconds() > 0.20) continue;

      var est = sig.getValueOrThrow();
      if (est.tagCount() == 0) continue;
      if (est.tagCount() == 1 && (est.ambiguity() > 0.20 || est.avgTagDistMeters() > 4.0)) continue;

      var p = est.pose3d();
      if (p.getX() < -0.5 || p.getX() > 18.0 || p.getY() < -0.5 || p.getY() > 8.8 || Math.abs(p.getZ()) > 0.6) {
        continue;
      }

      double d = est.avgTagDistMeters();
      double xyStd = (est.tagCount() >= 2 ? 0.04 : 0.10) * (d * d) / est.tagCount();
      double thetaStd = est.tagCount() >= 2 ? 0.12 : 9999.0; // Trust gyro on single-tag glances

      estimator.addVisionMeasurement(
          p.toPose2d(),
          est.fpgaTimestampSeconds(),
          VecBuilder.fill(xyStd, xyStd, thetaStd));
    }
  }
}`},{lang:`cpp`,label:`C++20`,code:`#include <pdlib/raze_camera.hpp>
#include <frc/estimator/SwerveDrivePoseEstimator.h>
#include <cmath>
#include <vector>

class VisionSubsystem {
  std::vector<pdlib::VisionPoseSignal> signals_;

 public:
  explicit VisionSubsystem(std::initializer_list<std::string_view> boards) {
    for (auto name : boards) {
      signals_.push_back(pdlib::RazeCamera{name}.VisionPose());
    }
  }

  void UpdatePoseEstimator(frc::SwerveDrivePoseEstimator<4>& est, double gyro_dps) {
    if (std::abs(gyro_dps) > 360.0) return;
    for (auto& sig : signals_) {
      sig.Refresh();
      if (!sig.HasUpdated() || sig.AgeSeconds() > 0.20) continue;

      const auto sample = sig.GetValueOrThrow();
      if (sample.tag_count == 0) continue;
      if (sample.tag_count == 1 && (sample.ambiguity > 0.20 || sample.avg_tag_dist_m > 4.0)) continue;

      const auto& p = sample.pose3d;
      if (p.X().value() < -0.5 || p.X().value() > 18.0 || std::abs(p.Z().value()) > 0.6) continue;

      const double d = sample.avg_tag_dist_m;
      const double xy_std = (sample.tag_count >= 2 ? 0.04 : 0.10) * (d * d) / sample.tag_count;
      const double th_std = sample.tag_count >= 2 ? 0.12 : 9999.0;

      est.AddVisionMeasurement(
          p.ToPose2d(),
          units::second_t{sample.fpga_timestamp_s},
          {xy_std, xy_std, th_std});
    }
  }
};`},{lang:`python`,label:`Python`,code:`from pdlib import RazeCamera

class VisionSubsystem:
    def __init__(self, *board_names: str) -> None:
        self.signals = [RazeCamera(name).vision_pose() for name in board_names]

    def update_pose_estimator(self, estimator, gyro_rate_dps: float) -> None:
        if abs(gyro_rate_dps) > 360.0:
            return
        for sig in self.signals:
            sig.refresh()
            if not sig.has_updated() or sig.age_seconds() > 0.20:
                continue
            est = sig.value_or_throw()
            if est.tag_count == 0:
                continue
            if est.tag_count == 1 and (est.ambiguity > 0.20 or est.avg_tag_dist_m > 4.0):
                continue
            p = est.pose3d
            if not (-0.5 <= p.x <= 18.0 and -0.5 <= p.y <= 8.8 and abs(p.z) <= 0.6):
                continue
            d = est.avg_tag_dist_m
            xy_std = (0.04 if est.tag_count >= 2 else 0.10) * (d * d) / est.tag_count
            theta_std = 0.12 if est.tag_count >= 2 else 9999.0
            estimator.addVisionMeasurement(p.toPose2d(), est.fpga_timestamp_s, (xy_std, xy_std, theta_std))`},{lang:`rust`,label:`Rust`,code:`use pdlib::{RazeCamera, VisionPoseSignal};

pub struct VisionSubsystem {
    signals: Vec<VisionPoseSignal>,
}

impl VisionSubsystem {
    pub fn new(boards: &[&str]) -> Self {
        let signals = boards.iter().map(|b| RazeCamera::new(b).vision_pose()).collect();
        Self { signals }
    }

    pub fn update(&mut self, gyro_dps: f64, mut apply: impl FnMut(pdlib::Pose2d, f64, [f64; 3])) {
        if gyro_dps.abs() > 360.0 {
            return;
        }
        for sig in &mut self.signals {
            sig.refresh();
            if !sig.has_updated() || sig.age_seconds() > 0.20 {
                continue;
            }
            let Ok(est) = sig.value_or_err() else { continue };
            if est.tag_count == 0 || (est.tag_count == 1 && (est.ambiguity > 0.20 || est.avg_tag_dist_m > 4.0)) {
                continue;
            }
            let d = est.avg_tag_dist_m;
            let xy_std = if est.tag_count >= 2 { 0.04 } else { 0.10 } * (d * d) / f64::from(est.tag_count);
            let th_std = if est.tag_count >= 2 { 0.12 } else { 9999.0 };
            apply(est.pose3d.to_pose2d(), est.fpga_timestamp_s, [xy_std, xy_std, th_std]);
        }
    }
}`}]}}]},{id:`multi-camera-interop`,group:`Robot Code & Localization`,title:`Multi-Camera Rigs & Mixed Fleet Interop`,lead:`Combine multiple Raze boards, SystemCore hosts, PhotonVision cameras, and Limelight units into one unified 360° 6-DOF localization solution.`,keywords:[`multi-camera`,`mixed fleet`,`limelight`,`photonvision`,`mjpeg_source`,`multi_pose_fuse`,`systemcore`,`orion`],sections:[{id:`mixed-fleet-patterns`,heading:`Two Proven Multi-Camera Patterns`,html:`
<div class="pd-grid">
  <div class="pd-card"><h4>Pattern A · Distributed Pose Fusion <span class="pd-tag">Recommended</span></h4><p>Each coprocessor (Raze, Limelight, PhotonVision) solves its own tags at full local frame rate, and one primary Raze/SystemCore fuses all poses + IMU via <code>eidos:localization.multi_pose_fuse</code>.</p></div>
  <div class="pd-card"><h4>Pattern B · Centralized MJPEG Ingestion <span class="pd-tag">Legacy Cameras</span></h4><p>Pull raw HTTP MJPEG streams (<code>:5800</code> or PhotonVision <code>:1182/stream.mjpg</code>) into a HeliOS/SystemCore host using <code>styx.mjpeg_source</code> to run unified Eidos pipelines centrally.</p></div>
</div>`,visual:{id:`multiSourceFusion`,caption:`Figure 12 — Distributed pose & IMU fusion across native Raze, Limelight, PhotonVision, and Orion peers.`}},{id:`configuring-mixed-fleet`,heading:`Step-by-Step Mixed Fleet Setup`,html:`
<ol class="pd-steps">
  <li><strong>Unify the NT4 broker:</strong> Confirm your Limelight, PhotonVision unit, and Raze boards all point to SystemCore's NT4 server (<code>10.TE.AM.2:5810</code>).</li>
  <li><strong>Wire source nodes on the aggregator board:</strong> In Atlas <em>Pipelines → Graph</em>, drop:
    <ul>
      <li><code>helios.nt4_limelight_source</code> → set <code>table = "limelight"</code> (reads <code>botpose_wpiblue</code>)</li>
      <li><code>helios.nt4_photonvision_source</code> → set <code>camera_name</code> (reads <code>struct:Pose3d</code>)</li>
      <li><code>helios.orion_pose_source</code> → point to peer Raze boards (e.g. <code>raze-rear</code>)</li>
      <li><code>helios.orion_imu_source</code> → point to <code>systemcore</code> or primary Raze IMU</li>
    </ul>
  </li>
  <li><strong>Connect to <code>eidos:localization.multi_pose_fuse</code>:</strong> Wire all pose outputs + IMU into the fusion node, deploy, and verify smooth 360° handoffs in Atlas <em>Localization → Field Space</em>.</li>
</ol>`}]},{id:`photonvision-guide`,group:`Robot Code & Localization`,title:`PhotonVision Guide & Interop`,lead:`Run PhotonVision alongside or directly on Raze & SystemCore, switch OS slots cleanly, share calibrations and mounts, and stream to Elastic.`,keywords:[`photonvision`,`slots`,`interop`,`calibration`,`elastic`,`led ring`,`systemcore`,`raze`],sections:[{id:`pv-slots-and-coexistence`,heading:`Running PhotonVision on Raze Slots or Alongside HeliOS`,html:`
<p>Atlas treats PhotonVision coprocessors as first-class fleet citizens — you can mix Raze boards running HeliOS and boards running PhotonVision on the same robot, or even keep HeliOS in Slot A and a PhotonVision image in Slot B for side-by-side comparison.</p>
<ul>
  <li><strong>Slot Switching:</strong> In <strong>Board → OS &amp; Slots</strong>, switch between installed slots without losing your <code>/data</code> calibrations or networking config.</li>
  <li><strong>Sharing Calibrations &amp; Mounts:</strong> Both HeliOS and PhotonVision use OpenCV intrinsic matrices (<code>fx, fy, cx, cy, k1..k3, p1..p2</code>) and WPILib FLU camera mounts — export JSON from Atlas Calibration Studio to reuse exact lens models across both stacks.</li>
  <li><strong>LED Ring Conventions:</strong> On Raze hardware, <code>lemnosd</code> preserves Layer 3–5 status/locate safety rings while exposing illumination brightness cleanly.</li>
  <li><strong>Unified Elastic &amp; PDLib Consumption:</strong> Either consume PhotonVision directly via PhotonLib, or pull PhotonVision's NT4 pose into HeliOS via <code>helios.nt4_photonvision_source</code> so your robot code reads one fused pose through PDLib and Elastic displays every camera under <code>/CameraPublisher</code>.</li>
</ul>`}]}],o=[{id:`elastic-nt4`,group:`Dashboards, LEDs & Diagnostics`,title:`Elastic, Glass & NT4 /CameraPublisher Streaming`,lead:`Zero-config video discovery in Elastic and Glass via /CameraPublisher/<hostname>/streams, ?fps= pacing for FMS bandwidth compliance, and Atlas Telemetry Grid.`,keywords:[`elastic`,`glass`,`nt4`,`camerapublisher`,`mjpeg`,`fps`,`bandwidth`,`fms`,`telemetry grid`],sections:[{id:`camerapublisher-architecture`,heading:`Automatic /CameraPublisher Publishing`,html:`
<p>Every HeliOS camera stream automatically registers standard WPILib <code>/CameraPublisher/&lt;hostname&gt;/streams</code> entries on the configured NT4 server. Elastic, Glass, and Shuffleboard discover them automatically with zero manual URLs.</p>`,visual:{id:`elasticCameraPublisher`,caption:`Figure 13 — HeliOS hardware MJPEG streamer publishing /CameraPublisher topics to Elastic and Atlas Telemetry Grid.`}},{id:`fms-bandwidth-and-pacing`,heading:`FMS Bandwidth Pacing (?fps=) & Atlas Telemetry Grid`,html:`
<ul>
  <li><strong>Client-Side FPS Pacing:</strong> Append <code>?fps=15</code> (e.g. <code>http://raze-front.local:5801/stream?fps=15</code>) to cap MJPEG stream rate for driver laptops while keeping internal AprilTag processing running at 60–120 FPS.</li>
  <li><strong>Stay Under FMS 4 Mbps Limit:</strong> Use <code>640×480 @ 15–20 FPS</code> (JPEG quality 50) for driver view (~0.8 Mbps per camera). Disable unused raw debug streams during elimination matches.</li>
  <li><strong>Configure Team Number in Atlas:</strong> Open <strong>Board → Orion &amp; NT4</strong> and enter your team number, or toggle <strong>Local Atlas NT4 Server</strong> (<code>Ctrl+K → Start Local Atlas NT4 Server</code>) to host port <code>:5810</code> directly on your pit laptop.</li>
  <li><strong>Atlas Telemetry Grid:</strong> Open <strong>Tools → Telemetry Grid</strong> (or pop it out onto a second monitor) for live camera tiles, pose plots, and custom NT4/Orion widgets right inside Atlas.</li>
</ul>`}]},{id:`led-studio`,group:`Dashboards, LEDs & Diagnostics`,title:`LED Studio & Custom Animations`,lead:`Design multi-zone addressable LED shows with 4 layouts, 15 procedural effects, Gamma 2.2 & RGBW support, Pixel Painter, Timeline baking, live streaming, and PDLib code export.`,keywords:[`led studio`,`ring`,`strip`,`matrix`,`segments`,`effects`,`gamma`,`rgbw`,`pixel painter`,`timeline`,`bake`,`export`],sections:[{id:`studio-features`,heading:`Layouts, Multi-Zone Segments & Color Science`,html:`
<p>Launch <strong>Tools → LED Studio</strong> to author robot and Raze LED ring animations visually and stream them live to connected hardware:</p>
<div class="pd-grid">
  <div class="pd-card"><h4>4 Geometry Layouts</h4><p><strong>Ring</strong> (16-LED Raze auto-sync), <strong>Linear Strip</strong>, <strong>Dual Rail</strong> (left/right chassis strips), and <strong>2D Matrix</strong>.</p></div>
  <div class="pd-card"><h4>Multi-Zone Segments</h4><p>Split one strip into independent address ranges (e.g. Intake, Elevator, Vision Lock) each running its own effect and palette.</p></div>
  <div class="pd-card"><h4>15 Procedural Effects</h4><p>Solid, Breathe, Rainbow, Comet, Chase, Larson Scanner, Twinkle, Fire, Ocean, Alliance Pulse, Strobe, Progress Bar, VU Meter, Confetti, Plasma.</p></div>
  <div class="pd-card"><h4>Gamma 2.2 &amp; RGBW</h4><p>Perceptual Gamma 2.2 correction keeps dim fades smooth; RGBW white-channel extraction produces crisp neutral whites on SK6812 LEDs.</p></div>
</div>`},{id:`painter-timeline-pdlib`,heading:`Pixel Painter, Timeline Baking & PDLib Code Export`,html:`
<ol class="pd-steps">
  <li><strong>Pixel Painter:</strong> Click or drag individual LEDs with FRC alliance color swatches, eyedropper, fill, mirror symmetry, and full Undo/Redo.</li>
  <li><strong>Scrubbable Timeline:</strong> Add keyframes with hold durations and easing curves, or click <strong>Bake Steps (4–24)</strong> to flatten procedural effects into tweakable frame sequences.</li>
  <li><strong>Live Hardware Preview (5–30 Hz):</strong> Enable live output to preview directly on the physical Raze ring with real-time FPS telemetry.</li>
  <li><strong>Save &amp; Export Code:</strong> Save/load portable <code>.json</code> show files, or click <strong>Export Code</strong> to generate ready-to-paste PDLib snippets in Java, C++20, Python, or Rust.</li>
</ol>`}]},{id:`diagnostics-recovery`,group:`Dashboards, LEDs & Diagnostics`,title:`Diagnostics Export, Logs & Recovery`,lead:`Capture complete 1-click support bundles (.zip), filter live systemd journals, run atlas doctor / atlas last-boot, and recover any board cleanly.`,keywords:[`diagnostics`,`zip`,`export`,`logs`,`systemd`,`journal`,`pstore`,`doctor`,`last-boot`,`recovery`,`watchdog`],sections:[{id:`diagnostics-workflow`,heading:`1-Click Diagnostics (.zip) & Tiered Recovery`,html:`
<p>When something misbehaves in the pits or after a hard match impact, Atlas collects every diagnostic artifact automatically so you never have to SSH around hunting for logs.</p>`,visual:{id:`diagnosticsFlow`,caption:`Figure 14 — Diagnostics .zip contents, CLI triage tools, and four-tier board recovery path.`}},{id:`what-is-in-zip`,heading:`What's Inside Export Diagnostics (.zip)`,html:`
<p>Click <strong>Export Diagnostics (.zip)</strong> inside <em>Tools → Atlas Logs</em>, <em>Tools → Settings</em>, or via <code>Ctrl+K → Export Diagnostics</code>. You can select which devices and logs to include:</p>
<ul>
  <li><strong>Atlas Desktop &amp; Core Logs:</strong> Full session breadcrumbs, UI error traces, Orion transport states, and discovery timings.</li>
  <li><strong>Board <code>systemd</code> Journals:</strong> Filtered logs from <code>lemnosd</code>, <code>styx</code>, <code>daedalusd</code>, and Orion bridges.</li>
  <li><strong>Kernel <code>pstore</code> Crash Dumps:</strong> Preserved kernel panics and hardware watchdog reset reasons from prior boots.</li>
  <li><strong>Inventory, Power &amp; Trust Reports:</strong> Connected fleet state, INA238 voltage/brownout history, and image signature audit records.</li>
</ul>`,code:{title:`Essential pit-crew CLI diagnostics & recovery commands`,tabs:[{lang:`bash`,label:`Atlas CLI`,code:`# Verify host USB permissions, udev rules, ports, and Orion reachability
atlas doctor

# Inspect why a board rebooted or rolled back on its previous boot
atlas last-boot raze-front

# Tail live systemd journal entries for daedalusd on a board
atlas logs raze-front --unit daedalusd --follow

# Emergency slot switch or buttonless USB-boot recovery
atlas slot switch raze-front
atlas usb-boot raze-front`}]}}]}],s=[`Getting Started`,`Flashing, Boot Mode & Updates`,`Camera Setup & Calibration`,`Pipelines & Vision Studio`,`Built-In Node Libraries`,`Robot Code & Localization`,`Dashboards, LEDs & Diagnostics`],c=[...e,...t,...n,...r,...i,...a,...o],l={architecture:`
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
</svg>`};function u(e){return`<div class="pd-widget-host" data-widget="${e}"></div>`}function d(e){let t=[];return e.querySelectorAll(`[data-widget]`).forEach(e=>{let n=e.dataset.widget;n===`led-rings-showcase`?t.push(_(e)):n===`cv-filters-demo`?x(e):n===`cv-color-morph-demo`&&E(e)}),()=>{for(let e of t)e()}}var f=(e,t)=>[Math.round(Math.max(0,Math.min(255,e[0]*t))),Math.round(Math.max(0,Math.min(255,e[1]*t))),Math.round(Math.max(0,Math.min(255,e[2]*t)))],p=(e,t,n)=>[Math.round(e[0]+(t[0]-e[0])*n),Math.round(e[1]+(t[1]-e[1])*n),Math.round(e[2]+(t[2]-e[2])*n)],m=[255,224,178],h=[{id:`idle`,label:`idle`,desc:`Off — ready or yielded to app/LED Studio`,render:()=>[22,26,34]},{id:`waiting`,label:`waiting`,desc:`Warm white slow breath (awaiting host / flash)`,render:e=>f(m,.14+.72*(.5+.5*Math.sin(e*2.2)))},{id:`connected`,label:`connected`,desc:`Warm white smooth fade-up (host session active)`,render:e=>{let t=e*.45%1;return f(m,.25+.7*(t<.55?t/.55:1-(t-.55)*.35))}},{id:`receiving`,label:`receiving`,desc:`Blue blink (streaming image over USB/Orion)`,render:e=>Math.floor(e*3.5)%2==0?[59,130,246]:[18,36,72]},{id:`writing`,label:`writing`,desc:`Green progress bar filling over dim green`,render:(e,t,n)=>t<Math.floor(e*.35%1*(n+1))?[16,215,130]:[12,54,38]},{id:`verifying`,label:`verifying`,desc:`Yellow chase (SHA-256 block verification)`,render:(e,t,n)=>{let r=(Math.floor(e*14)%n-t+n)%n;return r===0?[250,204,21]:r<4?f([250,204,21],1-r*.24):[45,38,14]}},{id:`backing_up`,label:`backing_up`,desc:`Teal progress bar (/data backup snapshot)`,render:(e,t,n)=>t<Math.floor(e*.32%1*(n+1))?[20,184,166]:[14,48,48]},{id:`erasing`,label:`erasing`,desc:`Amber comet (clearing partition / slot)`,render:(e,t,n)=>{let r=(Math.floor(e*12)%n-t+n)%n;return r<5?f([245,158,11],(1-r/5)**1.4):[34,24,14]}},{id:`done`,label:`done`,desc:`Solid green (held 5 s on completion)`,render:()=>[16,195,125]},{id:`locate`,label:`locate`,desc:`Fast white 250 ms blink (physical board find)`,render:e=>Math.floor(e*4)%2==0?[255,255,255]:[26,30,38]},{id:`link_lost`,label:`link_lost`,desc:`Red slow breath (Orion/host link dropped)`,render:e=>f([229,72,77],.12+.85*(.5+.5*Math.sin(e*2.5)))},{id:`failed`,label:`failed`,desc:`Fast red 250 ms blink (general fault)`,render:e=>Math.floor(e*4)%2==0?[239,68,68]:[40,16,18]},{id:`write_failed`,label:`write_failed`,desc:`Red stuck bar (eMMC/storage write fault)`,render:(e,t,n)=>t<Math.floor(n*.62)?[229,57,53]:[48,16,18]},{id:`verify_mismatch`,label:`verify_mismatch`,desc:`Red / violet cross-fade (digest mismatch)`,render:e=>p([239,68,68],[168,85,247],.5+.5*Math.sin(e*3.8))},{id:`image_refused`,label:`image_refused`,desc:`Solid orange (untrusted signature or wrong board)`,render:()=>[249,115,22]}];function g(e){let t=``;for(let e=0;e<16;e++){let n=-Math.PI/2+e/16*Math.PI*2,r=(42+Math.cos(n)*31).toFixed(2),i=(42+Math.sin(n)*31).toFixed(2);t+=`<circle class="led-px" data-led-i="${e}" cx="${r}" cy="${i}" r="3.8" fill="#1e2430" />`}return`<svg class="led-ring-svg" viewBox="0 0 84 84" data-led-ring="${e}" aria-hidden="true">
    <circle cx="42" cy="42" r="37" fill="#0b0e13" stroke="var(--border)" stroke-width="1.2" />
    <circle cx="42" cy="42" r="22" fill="var(--inset)" stroke="var(--hairline)" stroke-width="1" />
    <circle cx="42" cy="42" r="9" fill="#0a0c10" stroke="var(--border)" stroke-width="1" />
    ${t}
  </svg>`}function _(e){e.innerHTML=`
    <div class="led-grid" data-led-showcase>
      ${h.map(e=>`
        <div class="led-card" data-led-state="${e.id}">
          ${g(e.id)}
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
    </div>`;let t=new Map;for(let n of h){let r=e.querySelector(`[data-led-ring="${n.id}"]`);r&&t.set(n.id,Array.from(r.querySelectorAll(`.led-px`)))}let n=0,r=0,i=performance.now(),a=e=>{if(n=requestAnimationFrame(a),e-r<40)return;r=e;let o=(e-i)/1e3;for(let e of h){let n=t.get(e.id);if(n)for(let t=0;t<n.length;t++){let[r,i,a]=e.render(o,t,n.length),s=`rgb(${r},${i},${a})`;n[t].setAttribute(`fill`,s)}}};return n=requestAnimationFrame(a),()=>cancelAnimationFrame(n)}var v=[{id:`raw`,label:`Raw Frame`,node:`styx.source`,us:0,paramLabel:`Sensor Noise`,min:0,max:32,def:14,explain:`Synthetic 1280×800 global-shutter preview featuring an AprilTag 36h11 fiducial, orange game piece, and slight barrel lens distortion + sensor noise.`},{id:`gaussian`,label:`Gaussian Blur`,node:`eidos:filter.gaussian`,us:180,paramLabel:`Kernel Radius`,min:1,max:4,def:2,explain:`Separable 2D Gaussian smoothing suppresses high-frequency sensor grain before edge or threshold stages without shifting tag centers.`},{id:`median`,label:`Median Denoise`,node:`eidos:filter.median`,us:340,paramLabel:`Window Size`,min:1,max:2,def:1,explain:`Non-linear rank filter eliminates salt-and-pepper hot pixels while keeping sharp fiducial edges crisp.`},{id:`sobel`,label:`Sobel Gradient`,node:`eidos:filter.sobel`,us:220,paramLabel:`Gain`,min:1,max:4,def:2,explain:`Computes directional X/Y intensity derivatives |∇I| to highlight high-contrast tag borders and field geometry.`},{id:`canny`,label:`Canny Edges`,node:`eidos:filter.canny`,us:390,paramLabel:`Threshold`,min:30,max:140,def:75,explain:`Non-maximum suppression + hysteresis extracts clean 1-pixel binary contours ready for quad or shape detection.`},{id:`pyramid`,label:`Pyramid Downscale`,node:`eidos:filter.pyramid_down`,us:95,paramLabel:`Decimation`,min:2,max:6,def:3,explain:`2×–4× area decimation slashes downstream CPU time by 4×–16× while preserving large fiducial quads.`},{id:`undistort`,label:`Undistort`,node:`eidos:calib.undistort`,us:410,paramLabel:`k1 Correction`,min:10,max:45,def:28,explain:`Applies intrinsic radial/tangential calibration (k1, k2, p1, p2) to straighten curved wide-angle barrel edges back into true straight lines.`}];function y(e,t,n,r){let i=document.createElement(`canvas`);i.width=e,i.height=t;let a=i.getContext(`2d`);a.fillStyle=`#1c222d`,a.fillRect(0,0,e,t),a.strokeStyle=`#334155`,a.lineWidth=2;for(let n=20;n<e;n+=40)a.beginPath(),a.moveTo(n,0),a.lineTo(n,t),a.stroke();a.strokeStyle=`#e5484d`,a.lineWidth=4,a.beginPath(),a.moveTo(0,t-22),a.lineTo(e,t-22),a.stroke(),a.fillStyle=`#f8fafc`,a.fillRect(28,26,112,112),a.fillStyle=`#090b0f`,a.fillRect(36,34,96,96);let o=[[1,0,1,1,0,1],[0,1,1,0,1,0],[1,1,0,1,1,0],[0,0,1,0,0,1],[1,0,1,1,0,1],[0,1,0,1,1,0]];a.fillStyle=`#f8fafc`;for(let e=0;e<6;e++)for(let t=0;t<6;t++)o[e][t]&&a.fillRect(36+(t+1)*12,34+(e+1)*12,12,12);a.beginPath(),a.arc(212,96,34,0,Math.PI*2),a.fillStyle=`#f97316`,a.fill(),a.beginPath(),a.arc(212,96,17,0,Math.PI*2),a.fillStyle=`#1c222d`,a.fill();let s=a.getImageData(0,0,e,t),c=new ImageData(e,t),l=e/2,u=t/2,d=l*l+u*u,f=1337,p=()=>(f=f*1664525+0x3c6ef35f>>>0,(f&65535)/65535);for(let i=0;i<t;i++)for(let a=0;a<e;a++){let o=a-l,f=i-u,m=1+r*((o*o+f*f)/d),h=Math.round(l+o*m),g=Math.round(u+f*m),_=(i*e+a)*4;if(h>=0&&h<e&&g>=0&&g<t){let t=(g*e+h)*4,r=(p()-.5)*2*n,i=p()>.994?140:p()<.005?-140:0;c.data[_]=Math.max(0,Math.min(255,s.data[t]+r+i)),c.data[_+1]=Math.max(0,Math.min(255,s.data[t+1]+r+i)),c.data[_+2]=Math.max(0,Math.min(255,s.data[t+2]+r+i)),c.data[_+3]=255}else c.data[_]=10,c.data[_+1]=13,c.data[_+2]=18,c.data[_+3]=255}return c}function b(e,t,n){let{width:r,height:i,data:a}=e,o=new ImageData(r,i),s=o.data;if(t===`raw`)return s.set(a),o;if(t===`gaussian`){let e=Math.max(1,Math.min(4,Math.round(n))),t=new Uint8ClampedArray(a.length);for(let n=0;n<i;n++)for(let i=0;i<r;i++){let o=0,s=0,c=0,l=0;for(let t=-e;t<=e;t++){let u=Math.max(0,Math.min(r-1,i+t)),d=e+1-Math.abs(t),f=(n*r+u)*4;o+=a[f]*d,s+=a[f+1]*d,c+=a[f+2]*d,l+=d}let u=(n*r+i)*4;t[u]=o/l,t[u+1]=s/l,t[u+2]=c/l,t[u+3]=255}for(let n=0;n<i;n++)for(let a=0;a<r;a++){let o=0,c=0,l=0,u=0;for(let s=-e;s<=e;s++){let d=Math.max(0,Math.min(i-1,n+s)),f=e+1-Math.abs(s),p=(d*r+a)*4;o+=t[p]*f,c+=t[p+1]*f,l+=t[p+2]*f,u+=f}let d=(n*r+a)*4;s[d]=o/u,s[d+1]=c/u,s[d+2]=l/u,s[d+3]=255}return o}if(t===`median`){let e=Math.max(1,Math.min(2,Math.round(n))),t=[],c=[],l=[];for(let n=0;n<i;n++)for(let o=0;o<r;o++){t.length=0,c.length=0,l.length=0;for(let s=-e;s<=e;s++){let u=Math.max(0,Math.min(i-1,n+s));for(let n=-e;n<=e;n++){let e=Math.max(0,Math.min(r-1,o+n)),i=(u*r+e)*4;t.push(a[i]),c.push(a[i+1]),l.push(a[i+2])}}t.sort((e,t)=>e-t),c.sort((e,t)=>e-t),l.sort((e,t)=>e-t);let u=t.length>>1,d=(n*r+o)*4;s[d]=t[u],s[d+1]=c[u],s[d+2]=l[u],s[d+3]=255}return o}if(t===`sobel`||t===`canny`){let e=new Float32Array(r*i);for(let t=0;t<r*i;t++)e[t]=.299*a[t*4]+.587*a[t*4+1]+.114*a[t*4+2];for(let a=1;a<i-1;a++)for(let i=1;i<r-1;i++){let o=-e[(a-1)*r+(i-1)]+e[(a-1)*r+(i+1)]-2*e[a*r+(i-1)]+2*e[a*r+(i+1)]-e[(a+1)*r+(i-1)]+e[(a+1)*r+(i+1)],c=-e[(a-1)*r+(i-1)]-2*e[(a-1)*r+i]-e[(a-1)*r+(i+1)]+e[(a+1)*r+(i-1)]+2*e[(a+1)*r+i]+e[(a+1)*r+(i+1)],l=Math.hypot(o,c),u=(a*r+i)*4;if(t===`sobel`){let e=Math.min(255,.45*n*l);s[u]=e,s[u+1]=e*.92,s[u+2]=e*.96,s[u+3]=255}else{let e=l>n*2.1;s[u]=e?229:11,s[u+1]=e?72:14,s[u+2]=e?77:19,s[u+3]=255}}return o}if(t===`pyramid`){let e=Math.max(2,Math.min(6,Math.round(n)));for(let t=0;t<i;t+=e)for(let n=0;n<r;n+=e){let o=0,c=0,l=0,u=0;for(let s=0;s<e&&t+s<i;s++)for(let i=0;i<e&&n+i<r;i++){let e=((t+s)*r+(n+i))*4;o+=a[e],c+=a[e+1],l+=a[e+2],u++}o/=u,c/=u,l/=u;for(let a=0;a<e&&t+a<i;a++)for(let i=0;i<e&&n+i<r;i++){let e=((t+a)*r+(n+i))*4;s[e]=o,s[e+1]=c,s[e+2]=l,s[e+3]=255}}return o}let c=-(n/100),l=r/2,u=i/2,d=l*l+u*u;for(let e=0;e<i;e++)for(let t=0;t<r;t++){let n=t-l,o=e-u,f=1+c*((n*n+o*o)/d),p=Math.round(l+n*f),m=Math.round(u+o*f),h=(e*r+t)*4;if(p>=0&&p<r&&m>=0&&m<i){let e=(m*r+p)*4;s[h]=a[e],s[h+1]=a[e+1],s[h+2]=a[e+2],s[h+3]=255}else s[h]=10,s[h+1]=13,s[h+2]=18,s[h+3]=255}return o}function x(e){let t=`gaussian`,n=2;e.innerHTML=`
    <div class="cv-lab" data-cv-lab="filters">
      <div class="cv-lab-bar">
        ${v.map(e=>`<button type="button" class="cv-op-btn${e.id===t?` active`:``}" data-cv-op="${e.id}">${e.label}</button>`).join(``)}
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
    </div>`;let r=e.querySelector(`[data-cv-in]`),i=e.querySelector(`[data-cv-out]`),a=r.getContext(`2d`),o=i.getContext(`2d`),s=e.querySelector(`[data-cv-slider]`),c=e.querySelector(`[data-cv-param-lbl]`),l=e.querySelector(`[data-cv-param-val]`),u=e.querySelector(`[data-cv-out-title]`),d=e.querySelector(`[data-cv-node]`),f=e.querySelector(`[data-cv-stat]`),p=e.querySelector(`[data-cv-explain]`),m=y(280,180,14,.28),h=()=>{let e=v.find(e=>e.id===t),r=t===`raw`?y(280,180,n,.28):m;a.putImageData(r,0,0);let i=b(r,t,n);o.putImageData(i,0,0),u.textContent=`OUTPUT · ${e.label}`,d.textContent=e.node,c.textContent=e.paramLabel,l.textContent=String(n),f.textContent=e.us===0?`0 µs (passthrough)`:`~${e.us} µs on CM5`,p.textContent=e.explain};e.addEventListener(`click`,r=>{let i=r.target?.closest(`[data-cv-op]`);if(!i)return;t=i.dataset.cvOp;let a=v.find(e=>e.id===t);n=a.def,s.min=String(a.min),s.max=String(a.max),s.value=String(a.def),e.querySelectorAll(`[data-cv-op]`).forEach(e=>e.classList.toggle(`active`,e===i)),h()}),s.addEventListener(`input`,()=>{n=Number(s.value),h()}),h()}var S=[{id:`source`,label:`Source Frame`,node:`styx.source`,explain:`FRC field scene with two orange game pieces, reflective glare pinholes, blue alliance bumper clutter, and random bright speckles.`},{id:`hsv`,label:`HSV Color Mask`,node:`eidos:color.hsv_threshold`,explain:`Isolates pixels within the target Hue/Saturation/Value band — drops blue clutter immediately, leaving target shapes plus tiny speckles and glare holes.`},{id:`otsu`,label:`Otsu Threshold`,node:`eidos:threshold.otsu`,explain:`Automatic grayscale luminance thresholding separates bright foreground objects from dark carpet without manual lighting constants.`},{id:`erode`,label:`Erode`,node:`eidos:morph.erode`,explain:`Shrinks white foreground regions by the structuring radius — deletes isolated speckle noise, slightly thinning true targets.`},{id:`dilate`,label:`Dilate`,node:`eidos:morph.dilate`,explain:`Expands white foreground regions — closes tiny internal glare pinholes and bridges split target fragments.`},{id:`open`,label:`Morph Open`,node:`eidos:morph.open`,explain:`Erode → Dilate cleanly wipes away background salt noise while restoring the true game piece area.`},{id:`close`,label:`Morph Close`,node:`eidos:morph.close`,explain:`Dilate → Erode seals internal specular glare holes inside the game piece before contour fitting.`},{id:`contours`,label:`Contours & Centroids`,node:`eidos:contours.extract`,explain:`Connected-component extraction filters blobs by area, fits bounding boxes, and outputs target centroids (cx, cy) & yaw angles for robot aiming.`}];function C(e,t){let n=document.createElement(`canvas`);n.width=e,n.height=t;let r=n.getContext(`2d`);r.fillStyle=`#181d26`,r.fillRect(0,0,e,t),r.fillStyle=`#2563eb`,r.fillRect(14,18,86,30),r.fillStyle=`#64748b`,r.fillRect(184,14,78,22);let i=(e,t,n)=>{r.beginPath(),r.arc(e,t,n,0,Math.PI*2),r.fillStyle=`#f97316`,r.fill(),r.beginPath(),r.arc(e,t,n*.42,0,Math.PI*2),r.fillStyle=`#181d26`,r.fill(),r.fillStyle=`#1e293b`,r.fillRect(e-n*.68,t-3,3,3),r.fillRect(e+n*.55,t+4,3,3)};i(88,114,34),i(204,108,26),r.fillStyle=`#fb923c`;for(let[e,t]of[[28,82],[148,48],[156,152],[254,62],[42,162],[248,156],[132,92]])r.fillRect(e,t,2,2);return r.getImageData(0,0,e,t)}function w(e,t,n){let r=e/255,i=t/255,a=n/255,o=Math.max(r,i,a),s=o-Math.min(r,i,a),c=0;s>0&&(c=o===r?60*((i-a)/s%6):o===i?60*((a-r)/s+2):60*((r-i)/s+4),c<0&&(c+=360));let l=o===0?0:s/o;return[c,l,o]}function T(e,t,n,r,i){let a=new Uint8Array(t*n);for(let o=0;o<n;o++)for(let s=0;s<t;s++){let c=+!i;e:for(let a=-r;a<=r;a++){let l=o+a;if(!(l<0||l>=n))for(let n=-r;n<=r;n++){let r=s+n;if(r<0||r>=t)continue;let a=e[l*t+r];if(i&&a===1){c=1;break e}if(!i&&a===0){c=0;break e}}}a[o*t+s]=c}return a}function E(e){let t=`contours`,n=24,r=2;e.innerHTML=`
    <div class="cv-lab" data-cv-lab="color-morph">
      <div class="cv-lab-bar">
        ${S.map(e=>`<button type="button" class="cv-op-btn${e.id===t?` active`:``}" data-cm-op="${e.id}">${e.label}</button>`).join(``)}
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
    </div>`;let i=e.querySelector(`[data-cm-in]`),a=e.querySelector(`[data-cm-out]`),o=i.getContext(`2d`),s=a.getContext(`2d`),c=e.querySelector(`[data-cm-hue]`),l=e.querySelector(`[data-cm-rad]`),u=e.querySelector(`[data-cm-hue-val]`),d=e.querySelector(`[data-cm-rad-val]`),f=e.querySelector(`[data-cm-out-title]`),p=e.querySelector(`[data-cm-node]`),m=e.querySelector(`[data-cm-stat]`),h=e.querySelector(`[data-cm-explain]`),g=C(280,180);o.putImageData(g,0,0);let _=()=>{let e=S.find(e=>e.id===t);if(f.textContent=`OUTPUT · ${e.label}`,p.textContent=e.node,u.textContent=`${n}°`,d.textContent=`${r} px`,h.textContent=e.explain,t===`source`){s.putImageData(g,0,0),m.textContent=`RGB passthrough`;return}let i=new Uint8Array(50400);if(t===`otsu`)for(let e=0;e<50400;e++){let t=.299*g.data[e*4]+.587*g.data[e*4+1]+.114*g.data[e*4+2];i[e]=+(t>96)}else for(let e=0;e<50400;e++){let[t,r,a]=w(g.data[e*4],g.data[e*4+1],g.data[e*4+2]),o=Math.min(Math.abs(t-n),360-Math.abs(t-n));i[e]=+(o<=22&&r>=.45&&a>=.45)}if(t===`erode`?i=T(i,280,180,r,!1):t===`dilate`?i=T(i,280,180,r,!0):t===`open`?i=T(T(i,280,180,r,!1),280,180,r,!0):t===`close`?i=T(T(i,280,180,r,!0),280,180,r,!1):t===`contours`&&(i=T(T(i,280,180,r,!1),280,180,r,!0),i=T(T(i,280,180,r,!0),280,180,r,!1)),t===`contours`){s.putImageData(g,0,0);let e=new Uint8Array(50400),t=0,n=new Int32Array(50400);for(let r=0;r<180;r++)for(let a=0;a<280;a++){let o=r*280+a;if(!i[o]||e[o])continue;let c=0,l=0;n[l++]=o,e[o]=1;let u=a,d=a,f=r,p=r,m=0,h=0,g=0;for(;c<l;){let t=n[c++],r=t%280,a=(t-r)/280;g++,m+=r,h+=a,r<u&&(u=r),r>d&&(d=r),a<f&&(f=a),a>p&&(p=a),r>0&&i[t-1]&&!e[t-1]&&(e[t-1]=1,n[l++]=t-1),r<279&&i[t+1]&&!e[t+1]&&(e[t+1]=1,n[l++]=t+1),a>0&&i[t-280]&&!e[t-280]&&(e[t-280]=1,n[l++]=t-280),a<179&&i[t+280]&&!e[t+280]&&(e[t+280]=1,n[l++]=t+280)}if(g<90)continue;t++;let _=m/g,v=h/g;s.strokeStyle=`#10b981`,s.lineWidth=1.6,s.strokeRect(u-1,f-1,d-u+2,p-f+2),s.strokeStyle=`#e5484d`,s.beginPath(),s.moveTo(_-6,v),s.lineTo(_+6,v),s.moveTo(_,v-6),s.lineTo(_,v+6),s.stroke(),s.fillStyle=`#f1f5f9`,s.font=`10px monospace`,s.fillText(`#${t} (${Math.round(_)},${Math.round(v)})`,u,Math.max(11,f-4))}m.textContent=`${t} target${t===1?``:`s`} extracted`;return}let a=new ImageData(280,180),o=0;for(let e=0;e<50400;e++){let t=i[e]===1;t&&o++,a.data[e*4]=t?241:12,a.data[e*4+1]=t?245:15,a.data[e*4+2]=t?249:21,a.data[e*4+3]=255}s.putImageData(a,0,0),m.textContent=`${(o/50400*100).toFixed(1)}% foreground px`};e.addEventListener(`click`,n=>{let r=n.target?.closest(`[data-cm-op]`);r&&(t=r.dataset.cmOp,e.querySelectorAll(`[data-cm-op]`).forEach(e=>e.classList.toggle(`active`,e===r)),_())}),c.addEventListener(`input`,()=>{n=Number(c.value),_()}),l.addEventListener(`input`,()=>{r=Number(l.value),_()}),_()}function D(e){return e.replace(/&/g,`&amp;`).replace(/</g,`&lt;`).replace(/>/g,`&gt;`).replace(/"/g,`&quot;`)}function O(e){return e.replace(/<[^>]+>/g,` `).replace(/\s+/g,` `).trim()}function k(e){let t=e.trim().toLowerCase();if(!t)return[];let n=t.split(/\s+/).filter(Boolean),r=[];for(let e of c){let t=e.title.toLowerCase(),i=e.keywords.join(` `).toLowerCase(),a=`${t} ${e.lead.toLowerCase()} ${i}`;for(let o of e.sections){let s=o.heading.toLowerCase(),c=O(o.html),l=(o.code?.tabs??[]).map(e=>`${e.label} ${e.code}`).join(` `),u=`${a} ${s} ${c.toLowerCase()} ${l.toLowerCase()}`;if(n.every(e=>u.includes(e))){let a=0;for(let e of n)t.includes(e)&&(a+=50),s.includes(e)&&(a+=40),i.includes(e)&&(a+=20),c.toLowerCase().includes(e)&&(a+=5);let l=c.toLowerCase().indexOf(n[0]),u=l>30?l-30:0,d=(u>0?`…`:``)+c.slice(u,u+110)+(c.length>u+110?`…`:``);r.push({pageId:e.id,sectionId:o.id,pageTitle:e.title,sectionHeading:o.heading,snippet:d||e.lead,score:a})}}}return r.sort((e,t)=>t.score-e.score),r.slice(0,14)}function A(e,t,n){return`
    <svg class="pd-search-ico" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
      <circle cx="11" cy="11" r="7"></circle>
      <path d="M20 20l-4-4"></path>
    </svg>
    <input id="${e}" class="pd-search-input" data-docs-search type="search" placeholder="${n}" autocomplete="off" aria-label="Search documentation" />
    <span class="pd-search-kbd">/</span>
    <div id="${t}" class="pd-search-results" data-docs-results hidden></div>`}function j(e,t={}){let n=!!t.embed,r=t.flameSrc??`./prometheus-flame.png`,i=t.theme??`dark`,a=g(),o=_(),f=``,p=!1,m=0,h=()=>{};e.classList.add(`pd-docs-app`),e.setAttribute(`data-docs-theme`,i),n?e.setAttribute(`data-embed`,`1`):e.removeAttribute(`data-embed`);function g(){if(t.initialPage&&c.some(e=>e.id===t.initialPage))return t.initialPage;if(!n){let e=location.hash.replace(/^#\/?/,``).split(`/`)[0]||``,t=c.find(t=>t.id===e);if(t)return t.id}return c[0].id}function _(){try{return localStorage.getItem(`pd-docs-lang`)||`Java`}catch{return`Java`}}function v(t,r=!1){if(i=t,e.setAttribute(`data-docs-theme`,i),n||(document.documentElement.setAttribute(`data-theme`,i),document.body&&(document.body.style.background=i===`light`?`#f3f5f8`:`#0f1217`)),r)try{localStorage.setItem(`pd-docs-theme`,i)}catch{}let a=e.querySelector(`[data-theme-toggle]`);a&&(a.textContent=i===`dark`?`Light`:`Dark`)}e.innerHTML=`
    <header class="pd-header">
      <a class="pd-brand" href="#overview" data-nav-page="overview">
        <img class="pd-flame" src="${D(r)}" alt="" aria-hidden="true" draggable="false" />
        <span>Prometheus Dynamics</span>
        <span class="pd-badge">Docs</span>
      </a>
      <div class="pd-search-wrap">
        ${A(`pd-search`,`pd-search-results`,`Search Raze, LED codes, PDLib, Limelight, Stereo…`)}
      </div>
      <button class="pd-theme-btn" data-theme-toggle type="button" title="Switch color theme">${i===`dark`?`Light`:`Dark`}</button>
    </header>
    <div class="pd-shell">
      <div class="pd-rail-col">
        <div class="pd-rail-search">
          ${A(`pd-rail-search-input`,`pd-rail-search-results`,`Search docs…`)}
        </div>
        <nav class="pd-sidebar" data-pd-sidebar aria-label="Documentation chapters"></nav>
      </div>
      <main class="pd-main" data-pd-main tabindex="-1"></main>
      <aside class="pd-toc" data-pd-toc aria-label="On this page"></aside>
    </div>
  `,v(i,!1);function y(){let t=e.querySelector(`[data-pd-sidebar]`);if(!t)return;let n=``;for(let e of s){n+=`<div class="pd-nav-group">${D(e)}</div>`;for(let t of c.filter(t=>t.group===e)){let e=t.id===a?` active`:``;n+=`
          <a class="pd-nav-item${e}" href="#${t.id}" data-nav-page="${t.id}">
            <span>${D(t.title)}</span>
          </a>`}}t.innerHTML=n}function b(t){let r=e.querySelector(`[data-pd-main]`),i=e.querySelector(`[data-pd-toc]`);if(!r||!i)return;h(),h=()=>{};let s=c.findIndex(e=>e.id===a),f=c[s>=0?s:0],p=s>0?c[s-1]:null,m=s>=0&&s<c.length-1?c[s+1]:null,g=``;for(let e of f.sections){let t=e.visual?`<figure class="pd-figure">${l[e.visual.id]}<figcaption>${D(e.visual.caption)}</figcaption></figure>`:``,n=e.widget?u(e.widget):``,r=``;if(e.code&&e.code.tabs.length>0){let t=Math.max(0,e.code.tabs.findIndex(e=>e.label===o)),n=e.code.tabs[t];r=`
          <div class="pd-code-block" data-code-block>
            <div class="pd-code-head">
              ${e.code.tabs.length>1?`<div class="pd-code-tabs" role="tablist">
                ${e.code.tabs.map((e,n)=>`<button type="button" role="tab" class="pd-code-tab${n===t?` active`:``}" data-code-tab="${n}" data-tab-label="${D(e.label)}">${D(e.label)}</button>`).join(``)}
              </div>`:`<span class="pd-code-lang">${D(e.code.title||n.label)}</span>`}
              <button type="button" class="pd-copy-btn" data-copy-code>Copy</button>
            </div>
            ${e.code.tabs.map((e,n)=>`<pre data-code-panel="${n}"${n===t?``:` hidden`}><code>${D(e.code)}</code></pre>`).join(``)}
          </div>`}g+=`
        <section data-sec-id="${e.id}">
          <h2>${D(e.heading)}</h2>
          ${e.html}
          ${t}
          ${n}
          ${r}
        </section>`}let _=`
      <div class="pd-pager">
        ${p?`<a class="pd-pager-btn prev" href="#${p.id}" data-nav-page="${p.id}">
                <span class="pd-pager-dir">← Previous</span>
                <span class="pd-pager-title">${D(p.title)}</span>
              </a>`:`<div></div>`}
        ${m?`<a class="pd-pager-btn next" href="#${m.id}" data-nav-page="${m.id}">
                <span class="pd-pager-dir">Next →</span>
                <span class="pd-pager-title">${D(m.title)}</span>
              </a>`:`<div></div>`}
      </div>`;if(r.innerHTML=`
      <article class="pd-article" data-doc-page="${f.id}">
        <div class="pd-eyebrow">${D(f.group)}</div>
        <h1>${D(f.title)}</h1>
        <p class="pd-lead">${D(f.lead)}</p>
        ${g}
        ${_}
      </article>`,i.innerHTML=`
      <div class="pd-toc-title">On This Page</div>
      ${f.sections.map((e,t)=>`<a class="pd-toc-link${t===0?` active`:``}" href="#${f.id}/${e.id}" data-toc-id="${e.id}">${D(e.heading)}</a>`).join(``)}`,h=d(r),t){let e=r.querySelector(`[data-sec-id="${t}"]`);e?e.scrollIntoView({behavior:`smooth`,block:`start`}):r.scrollTop=0}else r.scrollTop=0;n||(document.title=`${f.title} — Prometheus Dynamics Docs`)}function x(t,r){if(!c.some(e=>e.id===t))return;let i=a!==t;if(a=t,!n){let e=r?`#${t}/${r}`:`#${t}`;location.hash!==e&&history.replaceState(null,``,e)}i?(y(),b(r)):r&&e.querySelector(`[data-pd-main]`)?.querySelector(`[data-sec-id="${r}"]`)?.scrollIntoView({behavior:`smooth`,block:`start`})}function S(){return{input:e.querySelector(n?`#pd-rail-search-input`:`#pd-search`),results:e.querySelector(n?`#pd-rail-search-results`:`#pd-search-results`)}}function C(){e.querySelectorAll(`[data-docs-results]`).forEach(e=>{e.hidden=!0,e.innerHTML=``});let{results:t}=S();if(!t||!p||!f.trim())return;let n=k(f);t.hidden=!1,n.length===0?t.innerHTML=`<div class="pd-search-empty">No docs matched "${D(f)}".</div>`:(m>=n.length&&(m=0),t.innerHTML=n.map((e,t)=>`
        <button type="button" class="pd-search-hit${t===m?` active`:``}" data-hit-page="${e.pageId}" data-hit-sec="${e.sectionId}">
          <span class="pd-search-hit-title">
            <span>${D(e.sectionHeading)}</span>
            <span class="pd-search-hit-cat">${D(e.pageTitle)}</span>
          </span>
          <span class="pd-search-hit-snip">${D(e.snippet)}</span>
        </button>`).join(``))}let w=async t=>{let n=t.target;if(!n)return;let r=n.closest(`[data-nav-page]`);if(r){t.preventDefault(),x(r.dataset.navPage);return}let a=n.closest(`[data-toc-id]`);if(a){t.preventDefault();let n=a.dataset.tocId;e.querySelector(`[data-pd-main]`)?.querySelector(`[data-sec-id="${n}"]`)?.scrollIntoView({behavior:`smooth`,block:`start`}),e.querySelectorAll(`.pd-toc-link`).forEach(e=>e.classList.toggle(`active`,e===a));return}let s=n.closest(`[data-hit-page]`);if(s){t.preventDefault(),p=!1,C(),x(s.dataset.hitPage,s.dataset.hitSec);return}let c=n.closest(`[data-code-tab]`);if(c){let e=c.dataset.codeTab,t=c.dataset.tabLabel||``,n=c.closest(`[data-code-block]`);if(n&&(n.querySelectorAll(`[data-code-tab]`).forEach(e=>{e.classList.toggle(`active`,e===c)}),n.querySelectorAll(`[data-code-panel]`).forEach(t=>{t.hidden=t.dataset.codePanel!==e})),t){o=t;try{localStorage.setItem(`pd-docs-lang`,t)}catch{}}return}let l=n.closest(`[data-copy-code]`);if(l){let e=l.closest(`[data-code-block]`)?.querySelector(`[data-code-panel]:not([hidden])`)?.textContent??``;try{await navigator.clipboard.writeText(e),l.textContent=`Copied`,setTimeout(()=>{l.textContent=`Copy`},1400)}catch{l.textContent=`Copy failed`,setTimeout(()=>{l.textContent=`Copy`},1400)}}else n.closest(`[data-theme-toggle]`)&&v(i===`dark`?`light`:`dark`,!0)};e.addEventListener(`click`,w),e.querySelectorAll(`[data-docs-search]`).forEach(e=>{e.addEventListener(`input`,()=>{f=e.value,p=!0,m=0,C()}),e.addEventListener(`focus`,()=>{f.trim()&&(p=!0,C())}),e.addEventListener(`keydown`,t=>{let n=k(f);if(t.key===`ArrowDown`&&n.length>0)t.preventDefault(),m=(m+1)%n.length,C();else if(t.key===`ArrowUp`&&n.length>0)t.preventDefault(),m=(m-1+n.length)%n.length,C();else if(t.key===`Enter`&&n[m]){t.preventDefault();let e=n[m];p=!1,C(),x(e.pageId,e.sectionId)}else t.key===`Escape`&&(p=!1,C(),e.blur())})});let T=e=>{let t=e.target;!t?.closest(`.pd-search-wrap`)&&!t?.closest(`.pd-rail-search`)&&(p=!1,C())},E=e=>{if(e.key===`/`&&document.activeElement?.tagName!==`INPUT`&&document.activeElement?.tagName!==`TEXTAREA`){let t=S().input;t&&(e.preventDefault(),t.focus())}},O=()=>{if(n)return;let[e,t]=location.hash.replace(/^#\/?/,``).split(`/`);e&&c.some(t=>t.id===e)&&x(e,t)},j=e=>{let t=e.data;t&&t.type===`atlas-theme`&&(t.theme===`dark`||t.theme===`light`)&&v(t.theme,!1)};return document.addEventListener(`click`,T),window.addEventListener(`keydown`,E),n||(window.addEventListener(`hashchange`,O),window.addEventListener(`message`,j)),y(),b(),{setTheme(e){v(e,!1)},navigateTo:x,destroy(){h(),e.removeEventListener(`click`,w),document.removeEventListener(`click`,T),window.removeEventListener(`keydown`,E),n||(window.removeEventListener(`hashchange`,O),window.removeEventListener(`message`,j)),e.innerHTML=``}}}var M=document.getElementById(`docs-root`);if(M){let e=new URLSearchParams(location.search),t=e.get(`theme`),n=null;try{n=localStorage.getItem(`pd-docs-theme`)}catch{}let r=typeof window<`u`&&window.matchMedia&&window.matchMedia(`(prefers-color-scheme: dark)`).matches,i=t===`light`||t===`dark`?t:n===`light`||n===`dark`?n:r?`dark`:`light`;j(M,{embed:e.get(`embed`)===`1`,theme:i,flameSrc:`./prometheus-flame.png`})}