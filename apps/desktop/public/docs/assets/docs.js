(function(){let e=document.createElement(`link`).relList;if(e&&e.supports&&e.supports(`modulepreload`))return;for(let e of document.querySelectorAll(`link[rel="modulepreload"]`))n(e);new MutationObserver(e=>{for(let t of e)if(t.type===`childList`)for(let e of t.addedNodes)e.tagName===`LINK`&&e.rel===`modulepreload`&&n(e)}).observe(document,{childList:!0,subtree:!0});function t(e){let t={};return e.integrity&&(t.integrity=e.integrity),e.referrerPolicy&&(t.referrerPolicy=e.referrerPolicy),t.credentials=e.crossOrigin===`use-credentials`?`include`:e.crossOrigin===`anonymous`?`omit`:`same-origin`,t}function n(e){if(e.ep)return;e.ep=!0;let n=t(e);fetch(e.href,n)}})();var e=[{id:`overview`,section:`start`,title:`Welcome & Ecosystem Overview`,lead:`Complete engineering documentation for Prometheus Dynamics hardware (Raze), Atlas, HeliOS, the Eidos vision node library, PDLib SDK, and first-class support for WPILib SystemCore, roboRIO, Prometheus PhotonVision, and Limelight.`,keywords:[`welcome`,`ecosystem`,`raze`,`atlas`,`helios`,`pdlib`,`systemcore`,`roborio`,`photonvision`,`limelight`],sections:[{id:`ecosystem-showcase`,heading:`Prometheus Platform & Supported FRC Ecosystem`,html:`
<p>Prometheus Dynamics builds <strong>Raze</strong>, <strong>HeliOS</strong>, <strong>Atlas</strong>, <strong>Eidos / Daedalus</strong>, and <strong>PDLib</strong> — engineered to integrate cleanly with FIRST's <strong>WPILib SystemCore</strong> (2027), <strong>roboRIO</strong> (2026), USB stereo/UVC cameras, our <strong>Prometheus PhotonVision</strong> fork, and existing <strong>Limelight</strong> units:</p>
<div class="pd-showcase-grid">
  <a class="pd-showcase-card" href="#raze-overview" data-nav-page="raze-overview">
    <img data-media="raze-hero.webp" alt="Prometheus Raze vision camera 3D studio render" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>Prometheus Raze</span><span class="pd-tag">Prometheus Hardware</span></div>
      <div class="pd-showcase-sub">Flagship global-shutter FRC vision camera (5–24 V DC + PoE), 6-axis IMU, 16-LED ring, and A/B HeliOS slots.</div>
    </div>
  </a>
  <a class="pd-showcase-card" href="#atlas-cockpit" data-nav-page="atlas-cockpit">
    <img data-media="ui-devices.webp" alt="Atlas Hardware Manager devices cockpit" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>Atlas Software</span><span class="pd-tag">Desktop + :5800</span></div>
      <div class="pd-showcase-sub">Zero-setup fleet discovery, flashing, calibration, visual pipeline studio, 3D localization, LED Studio &amp; diagnostics.</div>
    </div>
  </a>
  <a class="pd-showcase-card" href="#systemcore-setup" data-nav-page="systemcore-setup">
    <img data-media="systemcore-hero.webp" alt="WPILib SystemCore robot controller 3D render" />
    <div class="pd-showcase-body">
      <div class="pd-showcase-title"><span>WPILib SystemCore</span><span class="pd-tag">Supported Controller</span></div>
      <div class="pd-showcase-sub">FIRST / WPILib's 2027 controller — first-class Atlas management, local Orion SHM zero-copy transport, and PDLib.</div>
    </div>
  </a>
</div>`},{id:`ecosystem-topology`,heading:`How Everything Connects on an FRC Robot`,html:`<p>All Prometheus boards and services communicate over <strong>Orion</strong> (<code>:9200</code> over Ethernet/USB or local zero-copy shared memory on SystemCore) while bridging automatically to <strong>WPILib NetworkTables 4 (:5810)</strong> and <strong>Elastic / Glass</strong>:</p>`,visual:{id:`architecture`,caption:`Figure 1 — Robot network topology connecting WPILib SystemCore, Raze (HeliOS), Orion/NT4, Atlas, and Elastic.`}}]},{id:`quickstart`,section:`start`,title:`10-Minute FRC Quickstart`,lead:`Complete end-to-end Hardware + Software workflow — from unboxing Raze, inner mounting holes, power & flashing, through shutter lock, ChArUco calibration, Pipelines, Camera POV, Depth Overlay, and live PDLib swerve fusion.`,keywords:[`quickstart`,`setup`,`bringup`,`first time`,`apriltag`,`swerve`,`checklist`,`end to end`,`troubleshooting`],sections:[{id:`bringup-checklist`,heading:`End-to-End Hardware → Software Bring-Up Workflow`,html:`
<ol class="pd-steps">
  <li><strong>Mount Using ONLY the 4 Innermost Holes:</strong> Bolt Raze to rigid aluminum structure using exclusively the <strong>4 innermost rear threaded holes</strong> (never touch the 4 outermost case assembly screws — see <a href="#raze-mounting" data-nav-page="raze-mounting">Mechanical Mounting</a>). Keep 10 mm clear around the left, right, and bottom louvers.</li>
  <li><strong>Power &amp; Connect:</strong> Wire <strong>5–24 V DC</strong> into the bottom terminal block (or single-cable IEEE PoE into the right-side RJ45 jack) — or plug a data USB-C cable into the top USB-C port for pit bench bring-up. Check the 16-LED ring: steady warm-white breath or green means ready; see <a href="#raze-leds" data-nav-page="raze-leds">LED Ring Status Codes</a>.</li>
  <li><strong>Discover (or Flash if Blank):</strong> Open Atlas Desktop (or browse to <code>http://&lt;hostname&gt;.local:5800</code>). Your Raze appears automatically under <strong>Boards &amp; Sensors</strong>. If it is blank or stuck in Boot ROM, it appears under <strong>Bootloaders</strong> (or hold the <a href="#raze-bootloader" data-nav-page="raze-bootloader">left-side BOOT button</a> for 2 s while plugging USB-C) — click <strong>Flash</strong> and wait for solid green.</li>
  <li><strong>Name, Team # &amp; Static IP:</strong> Select the board → open <em>Settings / Network</em>, set your FRC team number (e.g. <code>254</code> → NT4 broker <code>10.2.54.2</code>), assign a role hostname like <code>raze-front</code>, and assign a static IP (<code>10.TE.AM.11</code>) so it never waits on DHCP after power cycles.</li>
  <li><strong>Lock Global-Shutter Exposure:</strong> Open the <strong>Cameras</strong> tab, turn Auto-Exposure <strong>OFF</strong>, and set manual exposure to <code>1200–2000 µs</code> with analog gain <code>3–6 dB</code>. Wave an AprilTag quickly in front of the lens and confirm crisp corners with zero motion smear.</li>
  <li><strong>Calibrate Intrinsics &amp; Extrinsic Mount:</strong> Open <strong>Calibration</strong>, capture 20–30 ChArUco frames covering all 9 zones + corners, and click <strong>Solve &amp; Push</strong> (target RMS <strong>&lt; 0.35 px</strong>). Then enter your measured FLU offset (<code>tx, ty, tz, roll, pitch, yaw</code> — remember upward tilt is <strong>negative pitch</strong>!) and verify or refine it in <a href="#atlas-mounting-solve" data-nav-page="atlas-mounting-solve">1-Click Mount Solve</a>.</li>
  <li><strong>Deploy <code>apriltag-live</code> &amp; Inspect Microsecond Heatmap:</strong> Open <strong>Pipelines</strong>, pick the <code>apriltag-live</code> preset, click <strong>Deploy</strong>, and verify total node latency stays under <code>9,500 µs</code> for locked 100 FPS operation. (For stereo cameras, switch to the <strong>Depth &amp; 3D Map</strong> tab to inspect live metric <em>Depth Overlay</em>; for custom AI models, open <strong>Models</strong> and click <strong>Run on Camera</strong>.)</li>
  <li><strong>Verify 3D Agreement, PDLib &amp; Elastic:</strong> Open <strong>Localization</strong> → switch to <strong>Camera POV</strong> with <strong>3D Overlay</strong> to confirm rendered tags line up dead-on with the live video, drop <a href="#pdlib-install" data-nav-page="pdlib-install">PDLib</a> into your robot code, and drag <code>/CameraPublisher/raze-front</code> straight into Elastic.</li>
</ol>`,media:[{file:`ui-localization-field.webp`,alt:`Atlas 3D Localization Field Space`,caption:`Confirm smooth 6-DOF robot tracking and AprilTag sightlines in Atlas 3D Localization before driving.`,badge:`3D Localization`}]},{id:`quickstart-decisions`,heading:`If X Happens → Do Y (Quickstart Decision Branches)`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Likely Cause</th><th>Fix Right Now</th></tr></thead>
    <tbody>
      <tr><td><strong>Board doesn't appear in Atlas over USB-C</strong></td><td>Charge-only cable or missing Linux udev permissions</td><td>Try a known data USB-C cable and run <code>atlas doctor usb</code>.</td></tr>
      <tr><td><strong>Calibration RMS stays &gt; 0.60 px</strong></td><td>Wrong printed square size, curling paper, or loose focus ring</td><td>Measure printed square with calipers, mount chart on rigid flat plate, tighten M12 lock ring, and recapture corners.</td></tr>
      <tr><td><strong>3D tag floats above carpet or tilts backward in Camera POV</strong></td><td>Inverted camera pitch sign or wrong <code>tz</code> height</td><td>Flip the sign of <code>pitch</code> (upward tilt = negative in FLU) or run 1-Click Mount Solve.</td></tr>
      <tr><td><strong>AprilTag drops whenever robot spins fast</strong></td><td>Auto-exposure crept above 5 ms</td><td>Switch Auto-Exposure OFF in <em>Cameras</em>, lock exposure ≤ <code>2.0 ms</code>, and raise analog gain instead.</td></tr>
      <tr><td><strong>Elastic stream lags on FMS field</strong></td><td>Unthrottled dashboard MJPEG exceeding 4 Mbps radio budget</td><td>Cap dashboard stream to <code>?fps=15&amp;quality=60</code> (keeps on-board Daedalus running at full 100 FPS).</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`architecture`,section:`start`,title:`Platform Architecture`,lead:`Clear separation of responsibilities across Lemnos, Styx, Daedalus, Eidos, Orion, HeliOS, Atlas, and PDLib.`,keywords:[`architecture`,`lemnos`,`styx`,`daedalus`,`eidos`,`orion`,`helios`,`atlas`,`pdlib`],sections:[{id:`component-matrix`,heading:`Core Software Components`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Component</th><th>Role &amp; Architectural Responsibility</th></tr></thead>
    <tbody>
      <tr><td><strong>Lemnos (<code>lemnosd</code>)</strong></td><td>Board hardware kernel: manages the integrated 6-axis IMU, 3-axis magnetometer, voltage/current monitor, 16-LED ring 5-layer priority stack, thermal sensors, and A/B slot watchdog health.</td></tr>
      <tr><td><strong>Styx</strong></td><td>Low-latency camera capture &amp; ISP daemon driving Raze's global-shutter sensor, hot-plug USB UVC/stereo cameras, external HTTP MJPEG ingestion, and synchronized MCAP recording (<code>styx-record</code>).</td></tr>
      <tr><td><strong>Daedalus (<code>daedalusd</code>)</strong></td><td>Zero-allocation steady-state vision graph runtime supporting hot pipeline swaps, typed port validation, per-node microsecond timing heatmaps, and custom <code>&lt;resource&gt;.outputs</code> publishing.</td></tr>
      <tr><td><strong>Eidos</strong></td><td>Comprehensive built-in CV &amp; robotics node library: color/pixel ops, thresholding, blurring/denoising, edges/features, morphology, contours, AprilTag/ArUco, PnP/calibration, stereo depth, dense 3D mapping, optical flow, and multi-pose fusion.</td></tr>
      <tr><td><strong>Orion</strong></td><td>Zero-config typed transport (<code>:9200</code> over Ethernet/USB and local POSIX SHM <code>/run/orion/orion.sock</code> on SystemCore) carrying actions, low-latency telemetry topics, OTA images, and NT4 bridging.</td></tr>
      <tr><td><strong>HeliOS</strong></td><td>Immutable dual-slot (A/B) Linux robotics OS packaging Lemnos, Styx, Daedalus, Eidos, Orion, and the On-Board Atlas Web UI (<code>:5800</code>) with hardware watchdog auto-rollback.</td></tr>
      <tr><td><strong>Atlas</strong></td><td>Cross-platform desktop app, CLI (<code>atlas</code>), and on-board web cockpit for fleet discovery, USB/OTA flashing, calibration, pipeline editing, 3D localization, LED Studio, and 1-click diagnostics export.</td></tr>
      <tr><td><strong>PDLib</strong></td><td>Pure Rust core feeding flat C11, C++20, Java, and Python bindings with zero <code>connect()</code> ceremony, chainable per-signal <code>.refresh()</code>, freshness guards, and pure SI + FLU geometry.</td></tr>
    </tbody>
  </table>
</div>`},{id:`data-plane`,heading:`Zero-Blocking Data Plane`,html:`<p>Every layer is architected so slow cables, unplugged cameras, or rebooting boards never block robot loops or freeze the Atlas interface. Signals update atomically on background threads and carry monotonic sequence numbers and FPGA-synchronized timestamps.</p>`,visual:{id:`pdlibLifecycle`,caption:`Figure 2 — Lock-free background Orion reception feeding deterministic 50–250 Hz robot loops.`}}]},{id:`coordinates-flu`,section:`start`,title:`Coordinate Systems & Conventions (WPILib FLU)`,lead:`Pure SI units (meters, radians, seconds) and WPILib right-handed FLU axes across CAD, Atlas 3D, HeliOS solvers, and PDLib.`,keywords:[`flu`,`coordinates`,`axes`,`roll`,`pitch`,`yaw`,`right hand rule`,`si units`,`quaternion`,`transform`],sections:[{id:`flu-rules`,heading:`Right-Handed FLU Axes & Rotation Signs`,html:`
<p>Every Prometheus tool and API uses standard WPILib / FRC <strong>FLU (Forward-Left-Up)</strong> coordinates and pure SI units:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Axis / Angle</th><th>Direction / Sign</th><th>Common FRC Example</th></tr></thead>
    <tbody>
      <tr><td><strong>+X (Forward)</strong></td><td>Toward front bumper / intake</td><td>Front camera at <code>tx = +0.28 m</code>; rear camera at <code>tx = -0.26 m</code></td></tr>
      <tr><td><strong>+Y (Left)</strong></td><td>Toward robot's left side facing forward</td><td>Left swerve module corner at <code>ty = +0.30 m</code>; right side is negative</td></tr>
      <tr><td><strong>+Z (Up)</strong></td><td>Vertically upward from carpet (<code>z = 0</code>)</td><td>Camera mounted 36 cm off carpet: <code>tz = +0.36 m</code></td></tr>
      <tr><td><strong>+Roll (about +X)</strong></td><td>Right side tilts down</td><td>Upside-down inverted mount: <code>roll = 180°</code> (<code>π rad</code>)</td></tr>
      <tr><td><strong>+Pitch (about +Y)</strong></td><td>Camera nose tilts <strong>downward</strong></td><td>Upward-tilted 20° AprilTag camera has <strong><code>pitch = -20°</code></strong></td></tr>
      <tr><td><strong>+Yaw (about +Z)</strong></td><td>Rotates counter-clockwise (left)</td><td>Rear-facing camera: <code>yaw = 180°</code>; left-facing: <code>yaw = +90°</code></td></tr>
    </tbody>
  </table>
</div>`,visual:{id:`fluCoordinates`,caption:`Figure 3 — Robot FLU axes, camera mount extrinsic vector, and Tag → Robot → Field transform chain.`}}]},{id:`benchmarks`,section:`start`,title:`Vision Benchmarks Catalog (Eidos vs NAPA vs OpenCV)`,lead:`Reproducible multi-target 320p–4K throughput, tail latency (AVG/P99), and Peak RSS benchmarks comparing Eidos, NAPA (zwatx/NAPA), and OpenCV 4.13.0 on identical dumped PNG frames.`,keywords:[`benchmarks`,`fps`,`latency`,`p99`,`napa`,`zwatx`,`opencv`,`4k`,`apriltag`,`stereo`,`sgbm`,`slam`,`rss`,`speedup`,`performance`,`hardware target`],sections:[{id:`bench-methodology`,heading:`Methodology & Apples-to-Apples Multi-Engine Protocol`,html:`
<p>Every benchmark profile below executes on the <strong>exact same exported PNG corpus</strong> (4 AprilTag <code>36h11</code> targets per frame, verifying <strong>100% 4.0/4.0 tag recall</strong> across engines):</p>
<ul>
  <li><strong>Engines Compared:</strong> <strong>Eidos</strong> (release build, zero-alloc steady-state pipeline), <strong>NAPA</strong> (<code>zwatx/NAPA</code> FRC AprilTag detector), and <strong>OpenCV 4.13.0</strong> (<code>cv2.aruco.ArucoDetector</code> <code>DICT_APRILTAG_36h11</code>, IPPE-Square pose, and <code>cv2.StereoSGBM</code>).</li>
  <li><strong>Honest Tail Metrics:</strong> Reports Mean FPS, AVG &amp; P99 latency in milliseconds (never cherry-picked minimums), Peak RSS (<code>VmHWM</code> MiB), CPU utilization, and tag recall.</li>
  <li><strong>Hardware Target Switcher:</strong> Switch below between the verified <code>x86_64</code> reference host and the on-board <strong>Prometheus Raze</strong> target (architected to add future Prometheus hardware models cleanly).</li>
</ul>`},{id:`bench-interactive-switcher`,heading:`Interactive Hardware Target Results`,html:`<p>Select a hardware target below to inspect its AprilTag 36h11 speedup bars, 320p → 4K resolution ladder, and 6-DOF Pose / Stereo / SLAM / AI workloads:</p>`,widget:`benchmarks-switcher`},{id:`bench-reproduce`,heading:`Reproduce Locally or On-Board Raze`,html:`<p>Run the exact deterministic benchmark harness on your workstation or directly on a Raze board:</p>`,code:{title:`Reproduce Eidos vs NAPA vs OpenCV Benchmarks`,tabs:[{lang:`bash`,label:`Run Catalog + OpenCV Compare`,code:`# 1. Build and run Eidos benchmark catalog, dumping exact test frames
cargo run --release -p eidos-benches --bin vision_benchmark_catalog -- \\
  --dump-frames ./bench-frames \\
  --json ./bench-frames/eidos.json

# 2. Run OpenCV 4.13.0 on the exact same frames from the Eidos repo checkout
(cd scripts && python3 bench-vision-opencv-compare.py \\
  --frames-dir ../bench-frames \\
  --eidos-json ../bench-frames/eidos.json \\
  --markdown ../bench-frames/compare.md)`}]}}]}],t=[{id:`raze-overview`,section:`hardware`,subgroup:`Raze`,title:`Raze Overview & Full Specifications`,lead:`Prometheus Dynamics' flagship FRC vision camera — engineered for 120 FPS global-shutter AprilTag localization, 5–24 V DC robot power + PoE, integrated 6-axis IMU, and rugged CNC thermal housing.`,keywords:[`raze`,`specs`,`specifications`,`power`,`5-24v`,`poe`,`global shutter`,`imu`,`emmc`,`led ring`],heroMedia:{file:`raze-hero.webp`,alt:`Prometheus Raze vision camera 3/4 studio render`,caption:`Prometheus Raze — anodized CNC aluminum thermal housing, global-shutter optical assembly, and 16-LED addressable ring.`,badge:`Prometheus Raze`},sections:[{id:`raze-specs`,heading:`Complete Hardware Specifications`,html:`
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
</div>`},{id:`raze-architecture`,heading:`Subsystem Block Diagram`,html:`<p>Every onboard sensor and peripheral is exposed cleanly through <code>lemnosd</code> over Orion:</p>`,visual:{id:`razeHardware`,caption:`Figure 4 — Raze integrated compute, global-shutter imaging, inertial sensing, wide-range DC power, and I/O.`}}]},{id:`raze-ports-wiring`,section:`hardware`,subgroup:`Raze`,title:`Ports, Power & Wiring`,lead:`Complete 4-side annotated port & connector guide covering the left-side BOOT button & USB-A host port, right-side Gigabit Ethernet/PoE, top USB-C tether/bootloader port, bottom 5–24 V DC power input & Aux USB-C, and competition wiring.`,keywords:[`ports`,`wiring`,`ethernet`,`poe`,`usb-c`,`usb-a`,`dc power`,`5-24v`,`boot button`,`side button`,`vents`],sections:[{id:`annotated-port-views`,heading:`All Four Sides — Annotated Port & Connector Views`,html:`<p>Every connector on Raze is recessed into the CNC aluminum chassis for impact protection. Click any angle below to open the full-resolution zoom lightbox:</p>`,media:[{file:`raze-ports-left.webp`,alt:`Close-up of Raze left side face showing recessed physical BOOT button, USB-A host port, and thermal louvers`,caption:`Left I/O face — recessed physical BOOT button (for USB Boot ROM recovery), USB-A host expansion port, and left airflow louvers.`,badge:`Left Side (BOOT + USB-A)`,callouts:[{x:43,y:43,lx:74,ly:16,label:`Physical BOOT Button`,tone:`warn`},{x:51,y:68,lx:78,ly:78,label:`USB-A Host Port`},{x:31,y:58,lx:18,ly:86,label:`Thermal Louvers`}]},{file:`raze-ports-side.webp`,alt:`Close-up of Raze right side showing Gigabit Ethernet PoE port and cooling louvers`,caption:`Right I/O face — Gigabit Ethernet / PoE jack (1 Gbps + IEEE PoE power) and right machined cooling louvers.`,badge:`Right Side (Ethernet + PoE)`,callouts:[{x:52,y:60,lx:24,ly:18,label:`Gigabit Ethernet + PoE`},{x:69,y:58,lx:82,ly:20,label:`Thermal Louvers`},{x:36,y:50,lx:22,ly:86,label:`16-LED Ring + Lens`}]},{file:`raze-ports-top.webp`,alt:`Close-up of Raze top connector face showing recessed USB-C port and flanking screw holes`,caption:`Top edge — recessed USB-C port (driverless USB-NCM pit tether + USB Boot flashing) with flanking strain-relief threads.`,badge:`Top Edge (USB-C Boot/Tether)`,callouts:[{x:68,y:51,lx:74,ly:18,label:`USB-C (NCM Tether + USB Boot)`},{x:57,y:44,lx:24,ly:18,label:`Strain-Relief Threads`}]},{file:`raze-ports-bottom.webp`,alt:`Close-up of Raze bottom edge showing 5-24 V DC power terminal, auxiliary USB-C port, and bottom airflow louvers`,caption:`Bottom edge — wide-range 5–24 V DC robot power terminal block, auxiliary USB-C port, and 7 bottom thermal exhaust louvers.`,badge:`Bottom Edge (5–24 V DC + Aux)`,callouts:[{x:69,y:24,lx:78,ly:10,label:`5–24 V DC Power Input`,tone:`ok`},{x:37,y:15,lx:20,ly:10,label:`Aux USB-C + Strain Relief`},{x:47,y:44,lx:20,ly:72,label:`Bottom Thermal Louvers`}]}]},{id:`wiring-best-practices`,heading:`FRC Competition Wiring & Power Verification`,html:`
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
</div>`}]},{id:`raze-mounting`,section:`hardware`,subgroup:`Raze`,title:`Mechanical Mounting & Field of View`,lead:`Critical rear mounting hole identification (inner robot mount holes vs. outer case assembly screws), rigid aluminum bracket rules, thermal clearance, and AprilTag FOV planning.`,keywords:[`mounting`,`bolts`,`inner holes`,`outer screws`,`case screws`,`m3`,`m4`,`fov`,`field of view`,`thermal`,`rigidity`],sections:[{id:`rear-bolt-pattern`,heading:`CRITICAL: Inner Robot Mounting Holes vs. Outer Case Screws`,html:`
<div class="pd-callout warn">
  <div class="pd-callout-title">DO NOT REMOVE the 4 Outermost Corner Screws!</div>
  The <strong>4 outermost countersunk corner screws</strong> clamp Raze's two-piece CNC aluminum thermal enclosure and optical assembly together. <strong>Never unscrew them to mount Raze!</strong> Always bolt your robot bracket exclusively into the <strong>4 innermost threaded mounting holes</strong> (highlighted in green below).
</div>
<p>Bolt Raze directly to rigid 1/8&quot; aluminum plate or 1×1&quot; / 2×1&quot; aluminum box tubing. Avoid cantilevered thin 3D-printed brackets: a mere <strong>1.0°</strong> bracket flex produces <strong>7.0 cm</strong> of field pose error at 4.0 meters!</p>`,media:[{file:`raze-mounting.webp`,alt:`Straight-on rear view of Raze clearly distinguishing the 4 innermost robot mounting holes from the 4 outermost case assembly screws`,caption:`Straight-on rear face — use ONLY the 4 INNERMOST threaded holes (green) for robot mounting. Leave the 4 OUTERMOST case assembly screws (red) untouched.`,badge:`Rear Mounting Face`,callouts:[{x:28,y:28,lx:50,ly:28,label:`INNER: Robot Mount Holes (Use These)`,tone:`ok`},{x:72,y:70,lx:50,ly:74,label:`4× Inner Threaded Mount Pattern`,tone:`ok`},{x:23,y:19,lx:22,ly:8,label:`OUTER: Case Screw — DO NOT REMOVE`,tone:`warn`},{x:77,y:19,lx:78,ly:8,label:`Case Screw — DO NOT REMOVE`,tone:`warn`},{x:77,y:79,lx:78,ly:92,label:`Case Screw — DO NOT REMOVE`,tone:`warn`}]}]},{id:`mounting-checklist`,heading:`Mechanical & Thermal Clearance Rules`,html:`
<ul>
  <li><strong>Thread Engagement &amp; Fasteners:</strong> Use blue threadlocker (Loctite 243) on all 4 inner mounting screws and verify thread engagement does not exceed <strong>5 mm</strong> inside the rear shell.</li>
  <li><strong>Keep Louvers Clear:</strong> Maintain at least <strong>10 mm</strong> of open airflow clearance beside the left, right, and bottom louvers (never wrap Raze in foam tape or solid polycarbonate boxes).</li>
  <li><strong>Measure FLU Extrinsics Right After Bolting:</strong> Measure from robot center on the carpet (<code>z = 0</code>) to the center of the lens glass in meters (<code>tx, ty, tz</code>) and record your bracket pitch angle (upward tilt = <strong>negative pitch</strong> in WPILib FLU), then refine with <a href="#atlas-mounting-solve" data-nav-page="atlas-mounting-solve">Atlas 1-Click Mount Solve</a>.</li>
</ul>`},{id:`fov-range-table`,heading:`Optical FOV & AprilTag Range Planning`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Mount Pitch</th><th>Typical Use Case</th><th>Effective 36h11 Tag Range</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td><code>0° to -10°</code> (slightly up)</td><td>Mid-field &amp; reef AprilTags</td><td><code>0.5 m – 5.5 m</code></td><td>Ideal all-around swerve localization orientation.</td></tr>
      <tr><td><code>-15° to -25°</code> (tilted up)</td><td>High speaker / stage tags</td><td><code>0.8 m – 6.0 m</code></td><td>Remember WPILib FLU: upward tilt is <strong>negative pitch</strong>!</td></tr>
      <tr><td><code>+15° to +30°</code> (tilted down)</td><td>Floor game-piece intake tracking</td><td><code>0.2 m – 2.5 m</code></td><td>Pair with HSV/morphology or <code>ml-detect-live</code> YOLO pipeline.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`raze-leds`,section:`hardware`,subgroup:`Raze`,title:`LED Ring Status Codes`,lead:`Live animated reference for all 15 Lemnos indicator/1 status animations on Raze's 16-LED ring, plus the 5-layer priority stack and brightness ceiling.`,keywords:[`led`,`ring`,`status`,`codes`,`indicator`,`lemnos`,`locate`,`link_lost`,`writing`,`verifying`,`image_refused`],sections:[{id:`live-15-rings`,heading:`All 15 Live Indicator States (indicator/1)`,html:`<p>Every Raze board communicates boot, flashing, verification, connectivity, and fault states instantaneously on its 16-LED ring without plugging in a laptop:</p>`,widget:`led-rings-showcase`},{id:`ring-arbitration`,heading:`5-Layer Priority Stack & Brightness Ceiling`,html:`
<ul>
  <li><strong>Strict Arbitration:</strong> <code>idle &lt; app / LED Studio &lt; state &lt; lamp &lt; locate</code>. Clicking <em>Locate</em> in Atlas always overrides active animations or faults with a 250 ms white blink so you can identify a physical board instantly.</li>
  <li><strong>Safety Override:</strong> Link loss (<code>link_lost</code>) and storage/signature faults (<code>write_failed</code>, <code>verify_mismatch</code>, <code>image_refused</code>) supersede Layer 2 robot code automatically.</li>
  <li><strong>Brightness Ceiling:</strong> Tune the board's peak LED brightness cap under <em>Board → Hardware → LED Ring</em> to balance visibility against glare and power draw.</li>
</ul>`}]},{id:`raze-bootloader`,section:`hardware`,subgroup:`Raze`,title:`Entering Bootloader (USB Boot Mode)`,lead:`Complete hardware + software procedure for placing Raze into USB Boot Mode via the left-side physical BOOT button or buttonless atlas usb-boot, verifying detection, and recovering boards stuck in bootloader.`,keywords:[`bootloader`,`usb-boot`,`boot button`,`left side button`,`boot rom`,`recovery`,`atlas ls`,`stuck`,`flashable`],sections:[{id:`two-ways-bootloader`,heading:`Two Ways to Enter USB Boot Mode`,html:`
<div class="pd-grid">
  <div class="pd-card"><h4>Method 1 · Buttonless (Board Running) <span class="pd-tag">Fastest</span></h4><p>No enclosure access needed! While Raze is reachable over USB-C or Ethernet, open the board in Atlas and click <em>OS &amp; Slots → Enter USB Boot</em> (or run <code>atlas usb-boot &lt;orion-addr&gt;</code>). Raze reboots straight into its USB Boot ROM.</p></div>
  <div class="pd-card"><h4>Method 2 · Left-Side Physical BOOT Button <span class="pd-tag">Always Works</span></h4><p>Works even on blank eMMC or a broken OS! Unplug all power (5–24 V DC, PoE, and USB-C). Press and hold the recessed circular <strong>BOOT</strong> button on the <strong>left side face</strong> (just above the USB-A port — see image below) using a 1.5 mm hex key or SIM ejector pin, plug a data USB-C cable into the top USB-C port, hold for <strong>2 full seconds</strong>, then release.</p></div>
</div>`,media:[{file:`raze-ports-left.webp`,alt:`Raze left side showing the exact location of the recessed physical BOOT button above the USB-A port`,caption:`Left I/O face — hold the recessed circular BOOT button (highlighted) while plugging in the top USB-C cable to enter USB Boot ROM.`,badge:`BOOT Button Location`,callouts:[{x:43,y:43,lx:74,ly:20,label:`Hold BOOT Button (2 sec)`,tone:`warn`},{x:51,y:68,lx:78,ly:76,label:`USB-A Host Port`}]}],visual:{id:`bootFlashFlow`,caption:`Figure 5 — Complete USB Boot ROM entry, signed flasher upload, eMMC write/verify, and auto-reboot flow.`}},{id:`verifying-and-recovering-bootloader`,heading:`Verifying Detection & "If X Happens → Do Y" Recovery`,html:`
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
</div>`,code:{title:`Verify bootloader detection & buttonless reboot via CLI`,tabs:[{lang:`bash`,label:`Atlas CLI`,code:`# 1. Reboot a running board straight into USB Boot (no button needed)
atlas usb-boot orion+tcp://raze-front.local:9200

# 2. List every board currently in USB Boot or storage gadget mode
atlas ls

# 3. Diagnose missing USB devices (checks cables, ports & Linux udev rules)
atlas doctor usb`}]}}]},{id:`raze-flashing`,section:`hardware`,subgroup:`Raze`,title:`First-Time Flashing & Storage Backup`,lead:`End-to-end signed HeliOS flashing walkthrough: Atlas UI & CLI steps, LED ring progress timeline, preserving or wiping /data calibrations, and fault recovery.`,keywords:[`flash`,`atlas flash`,`fresh`,`wipe`,`backup-data`,`sha256`,`signed`,`emmc`,`led timeline`],sections:[{id:`flash-walkthrough`,heading:`End-to-End Flashing Walkthrough & LED Ring Timeline`,html:`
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
</div>`},{id:`flash-modes`,heading:`Flashing Modes: Slot Update vs --fresh vs --wipe`,html:`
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
</div>`,code:{title:`Inspect, back up /data, and flash signed HeliOS images`,tabs:[{lang:`bash`,label:`Atlas CLI`,code:`# Inspect an image manifest, target board, slot & digest without touching hardware
atlas image helios-raze-2026.1.0.img.xz

# Back up /data (calibrations, mounts, pipelines) before a fresh flash
atlas flash --backup-data ./raze-backup --board 0123456789abcdef

# Flash the single board currently in USB Boot with SHA-256 verification
atlas flash --image helios-raze-2026.1.0.img.xz --sha256 <expected-hex>

# Full factory rebuild + zero residual eMMC sectors
atlas flash --image helios-raze-2026.1.0.img.xz --device 0123456789abcdef --fresh --wipe`}]}}]},{id:`raze-ota-slots`,section:`hardware`,subgroup:`Raze`,title:`Over-the-Air (OTA) Updates & A/B Slots`,lead:`Update every Raze camera over robot Ethernet without unplugging a wire — protected by trial boots, hardware watchdog auto-rollback, and cryptographic signing.`,keywords:[`ota`,`slots`,`a/b`,`trial`,`rollback`,`watchdog`,`confirm`,`trusted keys`],sections:[{id:`slots-overview`,heading:`How A/B Trial Boots & Watchdog Rollback Protect Your Robot`,html:`<p>Every Raze board maintains two complete OS root partitions (Slot A and Slot B) plus a shared persistent <code>/data</code> partition. Installing an OTA update writes strictly to the inactive slot while your active slot keeps running:</p>`,media:[{file:`ui-slots-flash.webp`,alt:`Atlas OS and A/B Slots screen`,caption:`Atlas OS & Slots workspace — active/standby slot health, OTA installation, trial confirmation, and 1-click slot switching.`,badge:`Atlas UI`}],visual:{id:`otaRollback`,caption:`Figure 6 — Safe A/B OTA update with automatic hardware watchdog rollback on fault.`},code:{title:`Manage A/B slots over Orion from the CLI`,tabs:[{lang:`bash`,label:`Atlas CLI`,code:`# List installed OS slots & active/default flags
atlas slots orion+tcp://raze-front.local:9200 list

# Stream a signed image into the inactive slot over Ethernet
atlas slots orion+tcp://raze-front.local:9200 install helios-raze-2026.2.0.img.xz

# Reboot into trial mode, then confirm once verified (or roll back instantly)
atlas slots orion+tcp://raze-front.local:9200 trial slot-b
atlas slots orion+tcp://raze-front.local:9200 confirm slot-b
atlas rollback orion+tcp://raze-front.local:9200`}]}}]},{id:`raze-networking`,section:`hardware`,subgroup:`Raze`,title:`Networking, Static IPs & mDNS`,lead:`Configure FRC competition static IPs (10.TE.AM.x), USB-NCM direct tethering, mDNS hostnames, Orion :9200, and On-Board Web UI :5800.`,keywords:[`networking`,`static ip`,`dhcp`,`mdns`,`usb-ncm`,`orion`,`9200`,`5800`,`hostname`],sections:[{id:`ports-and-ips`,heading:`Port Reference & Recommended FRC Static IP Plan`,html:`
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
</div>`}]}],n=[{id:`systemcore-setup`,section:`controllers`,title:`WPILib SystemCore Setup & HeliOS Installation`,lead:`FIRST / WPILib's 2027 robot controller — install Prometheus Orion/HeliOS services non-destructively via Atlas, use local /run/orion/orion.sock zero-copy SHM, and monitor live vitals.`,keywords:[`systemcore`,`wpilib`,`2027`,`atlas controller`,`shm`,`orion.sock`,`can-fd`,`install`],heroMedia:{file:`systemcore-hero.webp`,alt:`Official WPILib SystemCore robot controller 3D CAD render`,caption:`WPILib SystemCore (FIRST / WPILib's 2027 robot controller) — supported natively in Atlas with non-destructive package installation and zero-copy Orion SHM.`,badge:`WPILib Controller`},sections:[{id:`systemcore-install`,heading:`Installing Prometheus Packages on SystemCore`,html:`
<div class="pd-callout info">
  <div class="pd-callout-title">Never Reflash SystemCore's OS</div>
  WPILib SystemCore is FIRST / WPILib's official 2027 robot controller — never overwrite its base OS image! Atlas installs and upgrades Prometheus Orion/HeliOS services as clean, removable packages directly over the network.
</div>
<ol class="pd-steps">
  <li>Connect SystemCore to your robot switch or laptop; Atlas discovers it automatically under <em>Controllers</em>.</li>
  <li>Click <strong>Install Prometheus Package</strong> in the SystemCore workspace (or run <code>atlas controller install</code> from the CLI).</li>
  <li>Once installed, robot code using <a href="#pdlib-install" data-nav-page="pdlib-install">PDLib (<code>PDLib-2027.json</code>)</a> automatically binds to <code>/run/orion/orion.sock</code> for zero-copy shared-memory rings with sub-millisecond latency.</li>
</ol>`,code:{title:`Manage SystemCore packages and attached boards from Atlas CLI`,tabs:[{lang:`bash`,label:`Atlas CLI`,code:`# Check SystemCore controller status & installed Prometheus services
atlas controller status

# Install or upgrade Prometheus Orion/HeliOS runtime packages cleanly
atlas controller install

# List available product packages or remove cleanly
atlas controller products
atlas controller remove`}]}}]},{id:`systemcore-fleet`,section:`controllers`,title:`Managing Camera Fleets Behind SystemCore`,lead:`Discover, monitor, update, and flash Raze cameras connected behind SystemCore's gateway using Atlas UI, atlas controller boards, atlas gateway, and atlas tunnel.`,keywords:[`systemcore`,`fleet`,`gateway`,`tunnel`,`boards`,`atlas controller`,`multi-camera`],sections:[{id:`gateway-and-tunnels`,heading:`Seamless Fleet Access Through SystemCore`,html:`
<p>On competition robots where Raze cameras sit on SystemCore's internal Ethernet or USB bus, SystemCore acts as an <strong>Orion Gateway</strong> so Atlas on your driver-station laptop can discover, inspect, stream, and flash every board behind it without rewiring:</p>
<ul>
  <li><strong>In Atlas UI:</strong> Open your SystemCore controller card to view live CAN-FD health, voltage rails, and every camera attached behind its gateway in one unified tree.</li>
  <li><strong>In Atlas CLI:</strong> Pass <code>--gateway orion+tcp://10.TE.AM.2:9210</code> to <code>atlas ls</code>, <code>atlas flash</code>, or <code>atlas doctor</code> — or use <code>atlas tunnel</code> to forward a remote gateway onto a local port.</li>
</ul>`,code:{title:`List, flash, and tunnel boards behind a SystemCore gateway`,tabs:[{lang:`bash`,label:`Atlas CLI`,code:`# List all boards visible behind SystemCore
atlas controller boards

# Flash a specific Raze board behind SystemCore's gateway
atlas controller flash --device 0123456789abcdef --image helios-raze-2026.1.0.img.xz

# Or tunnel SystemCore's Orion gateway to your laptop's localhost:9210
atlas tunnel orion+tcp://10.12.34.2:9210 --port 9210
atlas ls --gateway orion+tcp://127.0.0.1:9210`}]}}]},{id:`roborio-integration`,section:`controllers`,title:`roboRIO Integration & Networking`,lead:`Connect Raze cameras to 2026 roboRIO robots using PDLib-2026.json (linuxathena), orion+tcp://, NT4 bridging, and FMS bandwidth budgets.`,keywords:[`roborio`,`2026`,`linuxathena`,`PDLib-2026.json`,`nt4`,`bandwidth`,`orion+tcp`],sections:[{id:`roborio-setup`,heading:`Using Raze + PDLib on roboRIO (2026)`,html:`
<ol class="pd-steps">
  <li><strong>Install VendorDep:</strong> Add <code>vendordeps/PDLib-2026.json</code> (which bundles <code>linuxathena</code> native JNI/C++ libraries plus desktop simulation binaries).</li>
  <li><strong>Configure Team Number on Raze:</strong> Open <em>Board → Orion &amp; NT4</em> in Atlas and enter your team number so Raze publishes <code>/CameraPublisher</code> to your roboRIO at <code>10.TE.AM.2:5810</code>.</li>
  <li><strong>Construct Devices by Name or Static IP:</strong> In robot code, <code>new Raze("raze-front")</code> or <code>new Raze("10.12.34.11")</code> automatically connects over <code>orion+tcp://</code> on port <code>:9200</code> with background reconnects.</li>
  <li><strong>Keep FMS Radio Clean:</strong> Orion binary pose topics consume &lt; 60 Kbps per camera; cap driver MJPEG preview streams to <code>640×480 @ 15 FPS</code> (<code>?fps=15</code>) to stay comfortably under the 4 Mbps FMS radio limit.</li>
</ol>`}]},{id:`usb-stereo-cameras`,section:`controllers`,title:`USB UVC & Side-by-Side Stereo Cameras`,lead:`Plug in hot-plug USB UVC monocular or synchronized side-by-side stereo cameras for secondary views and live metric 3D stereo depth reconstruction.`,keywords:[`usb`,`uvc`,`stereo`,`side-by-side`,`sbs`,`yuyv`,`mjpg`,`stereo-depth-live`,`stereo-mapping-3d-live`],sections:[{id:`usb-stereo-steps`,heading:`Hot-Plug Discovery & Side-by-Side Stereo Setup`,html:`
<p>Plug any UVC monocular camera or synchronized side-by-side stereo camera (e.g. <code>2560×720</code> or <code>2560×800</code> MJPG/YUYV) into Raze's USB host port or a SystemCore USB port. Styx enumerates it automatically with zero reboot.</p>
<ol class="pd-steps">
  <li>Open <strong>Board → Cameras</strong> and pick the double-width stereo resolution/FPS mode.</li>
  <li>Open <strong>Board → Pipelines</strong> and select the <code>stereo-depth-live</code> or <code>stereo-mapping-3d-live</code> preset — which runs <code>eidos:stereo.split_sbs</code> → <code>eidos:depth.stereo</code> → live Robot &amp; Field Space point clouds.</li>
  <li>Switch to <strong>Localization → Robot Space</strong> to inspect live metric depth point clouds and point counts in real time.</li>
</ol>`,visual:{id:`stereoSlam`,caption:`Figure 7 — Side-by-side stereo splitting through SGBM disparity into Robot & Field Space 3D maps.`}}]},{id:`prometheus-photonvision`,section:`controllers`,title:`Prometheus PhotonVision (Our Fork)`,lead:`Our maintained Prometheus Dynamics fork of PhotonVision — native Atlas/Orion management, A/B slot switching on Raze & SystemCore, shared calibrations & mounts, and full LED ring support.`,keywords:[`prometheus photonvision`,`photonvision`,`fork`,`slots`,`orion`,`atlas`,`calibration`,`led ring`,`elastic`],sections:[{id:`fork-differences`,heading:`How Prometheus PhotonVision Differs from Upstream PhotonVision`,html:`
<p><strong>Prometheus PhotonVision</strong> is Prometheus Dynamics' dedicated fork of PhotonVision engineered specifically to run cleanly on Raze and SystemCore alongside Atlas and HeliOS:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Capability</th><th>Upstream PhotonVision</th><th>Prometheus PhotonVision (Our Fork)</th></tr></thead>
    <tbody>
      <tr><td><strong>Atlas &amp; Orion Discovery</strong></td><td>Manual browser IP / mDNS only</td><td>Native Orion agent — appears right in Atlas's fleet tree with vitals, logs, and 1-click diagnostics.</td></tr>
      <tr><td><strong>A/B Slot Switching</strong></td><td>Full SD reflash required</td><td>Install HeliOS in Slot A and Prometheus PhotonVision in Slot B; switch slots in seconds with watchdog rollback.</td></tr>
      <tr><td><strong>Shared <code>/data</code> Calibrations</strong></td><td>Isolated config folder</td><td>Shares OpenCV intrinsic JSON &amp; WPILib FLU camera mounts seamlessly across slot switches.</td></tr>
      <tr><td><strong>Raze 16-LED Ring</strong></td><td>No hardware ring integration</td><td>Full Lemnos 5-layer priority stack (status codes, Locate blink, and safe illumination brightness ceiling).</td></tr>
      <tr><td><strong>Elastic &amp; HeliOS Fusion</strong></td><td>Standard NT4 only</td><td>Publishes clean <code>/CameraPublisher</code> streams AND feeds directly into <code>helios.nt4_photonvision_source</code> for mixed-fleet fusion.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`limelight-interop`,section:`controllers`,title:`Connecting a Limelight to HeliOS`,lead:`Pull Limelight's :5800 MJPEG stream via styx.mjpeg_source, ingest NT4 botpose_wpiblue / botpose_orb_wpiblue via helios.nt4_limelight_source, and fuse Limelight + Raze + IMU.`,keywords:[`limelight`,`megatag`,`botpose_wpiblue`,`botpose_orb_wpiblue`,`mjpeg_source`,`nt4_limelight_source`,`fusion`],sections:[{id:`limelight-setup-steps`,heading:`Step-by-Step Limelight Integration`,html:`
<ol class="pd-steps">
  <li><strong>Share one NT4 broker:</strong> Confirm your Limelight and Raze boards all point to your robot controller's NT4 server (<code>10.TE.AM.2:5810</code>).</li>
  <li><strong>Ingest Limelight 6-DOF poses into HeliOS:</strong> In Atlas <em>Pipelines → Graph</em>, drop <code>helios.nt4_limelight_source</code> and set <code>table = "limelight"</code> (or your custom Limelight name like <code>limelight-front</code>). HeliOS reads <code>botpose_wpiblue</code> / MegaTag2 (<code>botpose_orb_wpiblue</code>), checks <code>min_tags</code> &amp; <code>max_ambiguity</code>, and outputs a timestamped <code>Pose</code>.</li>
  <li><strong>Optional — Pull Raw MJPEG Video:</strong> Drop <code>styx.mjpeg_source</code> with <code>url = "http://limelight.local:5800"</code> if you want to run custom Eidos CV operators centrally on Limelight's video feed.</li>
  <li><strong>Fuse with Raze &amp; IMU:</strong> Wire your native Raze pose, <code>helios.nt4_limelight_source</code>, and <code>helios.orion_imu_source</code> into <code>eidos:localization.multi_pose_fuse</code> for one unified, glitch-free robot pose.</li>
</ol>`,code:{title:`Node parameters for Limelight NT4 Pose & MJPEG ingestion`,tabs:[{lang:`json`,label:`Pipeline Params`,code:`{
  "helios.nt4_limelight_source": {
    "table": "limelight-front",
    "pose_key": "botpose_orb_wpiblue",
    "min_tags": 1,
    "max_ambiguity": 0.25
  },
  "styx.mjpeg_source": {
    "url": "http://limelight-front.local:5800",
    "max_fps": 30,
    "timeout_ms": 2000
  }
}`}]}}]},{id:`mixed-fleet-architecture`,section:`controllers`,title:`Multi-Camera & Mixed-Fleet Architecture`,lead:`Design 360° zero-blind-spot localization rigs combining 2–4 Raze cameras, SystemCore, Prometheus PhotonVision, and Limelight.`,keywords:[`multi-camera`,`mixed fleet`,`fusion`,`multi_pose_fuse`,`360`,`rig`,`topology`],sections:[{id:`mixed-fleet-topology`,heading:`Distributed Pose Fusion Topology`,html:`<p>On a multi-camera robot, let each coprocessor run AprilTag detection locally at full frame rate, then either fuse all poses on-board in <code>eidos:localization.multi_pose_fuse</code> OR drain every camera's <code>PoseSignal</code> directly in your robot's PDLib pose-estimator loop:</p>`,visual:{id:`multiSourceFusion`,caption:`Figure 8 — Multi-camera + Limelight + Prometheus PhotonVision + Orion IMU fusion topology.`}}]}],r=[{id:`atlas-cockpit`,section:`atlas`,title:`Atlas Cockpit & Fleet Discovery`,lead:`One unified interface across Desktop (Windows, macOS, Linux) and On-Board Web Mode (:5800) with zero host-side configuration.`,keywords:[`atlas`,`cockpit`,`discovery`,`sidebar`,`collapsible`,`command palette`,`web mode`,`5800`,`mdns`,`usb`,`fleet`],heroMedia:{file:`ui-devices.webp`,alt:`Atlas Hardware Manager devices cockpit`,badge:`Live Atlas UI`,caption:`Atlas Devices Cockpit showing discovered fleet nodes, USB/Ethernet links, live health telemetry, and quick actions.`},sections:[{id:`desktop-vs-web`,heading:`Desktop App vs. On-Board Web Mode (:5800)`,html:`
<p>Atlas Desktop and the on-board HeliOS web UI share the exact same Svelte 5 frontend bundle. Both discover fleet devices automatically without static IP tables or driver installers:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Capability</th><th>Atlas Desktop (Native)</th><th>On-Board Web UI (<code>:5800</code>)</th></tr></thead>
    <tbody>
      <tr><td><strong>Live Cameras, Calibration, Pipelines, 3D &amp; LED Studio</strong></td><td>Full access across every board on the network</td><td>Full access to the board serving <code>:5800</code> and its Orion peers</td></tr>
      <tr><td><strong>OTA A/B Slot Updates &amp; Rollback</strong></td><td>Yes — single board or fleet batch</td><td>Yes — upload <code>.img.xz</code> directly from any browser</td></tr>
      <tr><td><strong>USB Bootloader Recovery Flashing</strong></td><td>Yes — native USB bootloader driver + SHA-256 verification</td><td>Not applicable (requires USB host cable)</td></tr>
      <tr><td><strong>WPILib SystemCore Package Management</strong></td><td>Yes — install/upgrade/remove HeliOS services &amp; Prometheus PhotonVision</td><td>Read/configure services</td></tr>
      <tr><td><strong>Offline Embedded Documentation</strong></td><td>Bundled locally — zero internet needed at competitions</td><td>Bundled locally — accessible even on pit Wi-Fi / FMS</td></tr>
    </tbody>
  </table>
</div>`},{id:`navigation-ergonomics`,heading:`Collapsible Sidebar, Hover Flyouts & Command Palette`,html:`
<ul>
  <li><strong>Collapsible Left Rail (<code>60 px</code>):</strong> Click the sidebar toggle beside the top-left Prometheus flame (or at the bottom of the sidebar) to collapse the rail into a compact <code>60 px</code> strip with distinct device-type icons, 2-character monogram badges (<code>R1</code>, <code>SC</code>, <code>BL</code>), corner status indicators, and rich hover flyout cards showing full board name, status, IP, and slot. The device list scrolls cleanly inside the rail even in compact windowed layouts (<code>1024×680</code>).</li>
  <li><strong>Command Palette (<code>Ctrl+K</code> / <code>⌘K</code>):</strong> Jump instantly to any board, workspace panel, action, or recovery command without touching the mouse.</li>
  <li><strong>Device Identity &amp; Status:</strong> Boards publishing family and serial identifiers key on <code>family:serial</code>; standard Orion nodes without Lemnos (such as a driver station PC or external controller) appear normally using their Orion key fingerprint.</li>
</ul>`}]},{id:`atlas-cameras`,section:`atlas`,title:`Camera Control, Exposure & Styx Streams`,lead:`Tune Raze's global-shutter sensor and connected USB cameras for crisp, zero-blur AprilTag corners at 4+ m/s robot speeds.`,keywords:[`cameras`,`styx`,`exposure`,`gain`,`global shutter`,`motion blur`,`fps`,`isp`,`styx-record`,`mcap`,`modes`],heroMedia:{file:`ui-cameras.webp`,alt:`Atlas Cameras live preview and exposure controls`,badge:`Live Atlas UI`,caption:`Atlas Cameras workspace displaying live Styx video feeds, sensor mode switching, exposure/gain sliders, and stream diagnostics.`},sections:[{id:`blur-budget`,heading:`Global-Shutter Exposure Math for High-Speed FRC`,html:`
<p>Rolling-shutter cameras shear AprilTag squares during fast swerve rotation, causing PnP pose spikes. Raze's global shutter captures every pixel simultaneously, so motion blur depends purely on your <strong>exposure time</strong>:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Operating Condition</th><th>Recommended Exposure</th><th>Sensor Gain</th><th>Why</th></tr></thead>
    <tbody>
      <tr><td><strong>Competition Field (Bright LEDs)</strong></td><td><code>1.2 ms – 2.5 ms</code></td><td><code>2 – 6 dB</code></td><td>Freezes tags at 4.5 m/s linear / 360°/s spin with &lt;1.5 px smear</td></tr>
      <tr><td><strong>Dim Gym / Practice Field</strong></td><td><code>2.5 ms – 4.0 ms</code></td><td><code>6 – 12 dB</code></td><td>Prefer higher analog gain over &gt;5 ms exposure to preserve sharp corners</td></tr>
      <tr><td><strong>Close-Range Intake Game Piece</strong></td><td><code>1.5 ms – 3.0 ms</code></td><td><code>0 – 4 dB</code></td><td>Prevents blown-out specular highlights under ring light</td></tr>
      <tr><td><strong>ChArUco Intrinsic Calibration</strong></td><td><code>3.0 ms – 6.0 ms</code></td><td><code>0 – 2 dB</code></td><td>Board is held nearly still; prioritize clean low-noise subpixel corners</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout pd-callout-warn"><strong>Lock Manual Exposure for Matches:</strong> Disable auto-exposure before qualifying matches. Overhead arena spotlights or glossy polycarbonate reflections can cause auto-exposure to oscillate between frames, dropping detections mid-auto.</div>`},{id:`styx-recording`,heading:`Mode Switching & Synchronized MCAP Recording`,html:`
<p>Styx exposes every supported resolution/framerate mode per sensor (e.g., <code>1280×800 @ 100 FPS</code> monochrome/color on Raze, or <code>2560×720 @ 60 FPS</code> on side-by-side stereo USB cameras). Use <code>styx-record</code> from the Camera panel or CLI to capture synchronized video + IMU + AprilTag pose MCAP logs for deterministic offline pipeline tuning in the pit.</p>`}]},{id:`atlas-calibration`,section:`atlas`,title:`Camera Calibration Studio (ChArUco)`,lead:`Capture high-precision camera intrinsics and distortion coefficients with real-time spatial coverage guidance and RMS validation.`,keywords:[`calibration`,`charuco`,`intrinsics`,`distortion`,`rms`,`reprojection`,`fx`,`fy`,`cx`,`cy`,`k1`,`k2`],heroMedia:{file:`ui-calibration.webp`,alt:`Atlas Calibration Studio with ChArUco coverage grid and RMS readout`,badge:`Live Atlas UI`,caption:`Atlas Calibration Studio tracking live ChArUco corner detections, spatial coverage quadrants, and reprojection RMS.`},sections:[{id:`coverage-rules`,heading:`How to Capture a Sub-0.35 px Calibration`,html:`
<p>PnP 3D pose accuracy depends directly on accurate focal length (<code>fx, fy</code>), principal point (<code>cx, cy</code>), and radial/tangential distortion (<code>k1, k2, p1, p2, k3</code>). Follow these steps in Atlas's Calibration Studio:</p>
<ol>
  <li><strong>Print a rigid flat ChArUco board:</strong> Mount a laser-printed ChArUco target onto aluminum, acrylic, or thick foamcore — never hold loose curling paper. Measure the printed square size with calipers (e.g., <code>0.0300 m</code>) and verify it matches Atlas's board spec.</li>
  <li><strong>Cover all 9 zones + corners:</strong> Capture 25–40 frames spanning the center, all 4 edges, and all 4 extreme corners so radial distortion coefficients converge cleanly.</li>
  <li><strong>Vary tilt &amp; depth:</strong> Include frames pitched ±30°, yawed ±30°, and at 0.5 m, 1.0 m, and 1.8 m distances. Purely fronto-parallel shots leave focal length weakly constrained.</li>
  <li><strong>Save &amp; verify:</strong> Click <strong>Solve &amp; Push to Board</strong>. Styx immediately persists the intrinsics to <code>/data</code> and reloads active pipelines.</li>
</ol>`,visual:{id:`calibrationCoverage`,caption:`Figure 7 — Recommended ChArUco spatial coverage grid and target tilt angles across the sensor frame.`}},{id:`rms-guide`,heading:`Interpreting Reprojection RMS Error`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Mean Reprojection RMS</th><th>Quality Rating</th><th>Action</th></tr></thead>
    <tbody>
      <tr><td><code>&lt; 0.25 px</code></td><td><strong>Competition Gold</strong></td><td>Ready for multi-tag field localization at 5+ m</td></tr>
      <tr><td><code>0.25 – 0.45 px</code></td><td><strong>Good</strong></td><td>Solid for standard FRC AprilTag ranges</td></tr>
      <tr><td><code>0.45 – 0.80 px</code></td><td><strong>Marginal</strong></td><td>Check focus ring tightness, motion blur, or bowed board; re-capture corners</td></tr>
      <tr><td><code>&gt; 0.80 px</code></td><td><strong>Invalid</strong></td><td>Do not deploy — usually caused by wrong square size, wrong dictionary, or out-of-focus lens</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`atlas-mounting-solve`,section:`atlas`,title:`3D Robot Rig & 1-Click Extrinsic Mount Solve`,lead:`Configure camera robot-to-camera extrinsics in WPILib FLU coordinates or solve them automatically from a known calibration tag.`,keywords:[`mounting`,`extrinsics`,`mount solve`,`robot rig`,`3d`,`flu`,`transform`,`cad`,`pitch`,`yaw`,`roll`],heroMedia:{file:`robot-rig-3d.webp`,alt:`3D Robot Rig Studio showing swerve robot with SystemCore and mounted Raze cameras`,badge:`3D Studio Render`,caption:`Atlas 3D Robot Rig showing the swerve drivetrain, WPILib SystemCore, mounted Raze cameras, and live FLU coordinate triad.`},sections:[{id:`cad-vs-solve`,heading:`CAD Entry vs. 1-Click Optical Mount Solve`,html:`
<p>A 2° camera pitch error creates a <strong>14 cm position error at 4 m</strong>. Atlas provides two complementary ways to lock in millimeter-accurate camera extrinsics:</p>
<ul>
  <li><strong>CAD Extrinsics:</strong> Measure from the robot center on the carpet (<code>z = 0</code>) to the Raze optical center in meters (<code>tx, ty, tz</code>) and degrees (<code>roll, pitch, yaw</code>). Remember WPILib FLU sign convention: an upward-tilted camera has <strong>negative pitch</strong> (e.g., <code>-20°</code>).</li>
  <li><strong>1-Click Mount Solve:</strong> Place the robot at a measured position facing a known field AprilTag (or taped pit reference tag), enter the tag's known pose relative to the robot floor origin, and click <strong>Solve Camera Mount</strong>. Atlas averages 30 frames and computes the exact 6-DOF extrinsic transform — compensating for bracket flex, tilted bumpers, or bent polycarb mounts.</li>
</ul>`},{id:`verify-in-3d`,heading:`Sanity-Checking Extrinsics in Robot & Tag Space`,html:`
<p>Open <strong>Localization → Robot Space</strong> and hold an AprilTag 1.0 m straight in front of your bumper at bumper height:</p>
<ul>
  <li>If the tag appears tilted toward the ceiling or floor → flip the sign of camera <code>pitch</code>.</li>
  <li>If moving the tag left makes it move right in 3D → check camera <code>roll</code> (180° inverted mount) or horizontal flip.</li>
  <li>If the tag floats above or sinks into the carpet plane → check <code>tz</code> height from carpet (<code>z = 0</code>).</li>
</ul>`}]},{id:`atlas-pipelines`,section:`atlas`,title:`Visual Pipeline Studio & Profiling`,lead:`Build, wire, hot-deploy, and profile real-time Daedalus + Eidos computer-vision graphs with per-node microsecond heatmaps.`,keywords:[`pipelines`,`daedalus`,`eidos`,`graph`,`editor`,`profiling`,`heatmap`,`hot deploy`,`ports`,`nodes`],heroMedia:{file:`ui-pipelines.webp`,alt:`Atlas Visual Pipeline Studio graph editor with live telemetry and node inspector`,badge:`Live Atlas UI`,caption:`Atlas Pipelines workspace with typed node ports, live parameter sliders, execution heatmap, and one-click hot deploy.`},sections:[{id:`workflow`,heading:`Editing, Validating, Live AI Models & Hot-Deploying Graphs`,html:`
<ol>
  <li><strong>Start from a Preset or Blank Canvas:</strong> Choose a turnkey preset (<code>apriltag-live</code>, <code>stereo-depth-live</code>, <code>stereo-mapping-3d-live</code>, <code>ml-detect-live</code>, or <code>ml-classify-live</code>) or drag nodes from the categorized Eidos / Styx / Lemnos / HeliOS palette.</li>
  <li><strong>One-Click AI / ML Models:</strong> Click <strong>Models</strong> in the Pipelines toolbar to upload <code>.tflite</code> / <code>.onnx</code> models and <code>labels.txt</code> directly to <code>/api/models</code>, then click <strong>Run on Camera</strong> next to any model to auto-build, wire, and hot-deploy a live detector or classifier with color-coded 2D bounding boxes and Top-K probability bars overlaid right on the camera feed.</li>
  <li><strong>Typed Port Wiring:</strong> Ports are color-coded by payload type (<code>Frame</code>, <code>Mask</code>, <code>Detections</code>, <code>Pose</code>, <code>Scalar</code>, <code>Bool</code>). Atlas rejects incompatible wires before deployment.</li>
  <li><strong>Live Parameter Tuning &amp; Hot Deploy:</strong> Adjust thresholds, morphology kernels, confidence cutoffs, or fusion weights in the right-hand inspector and click <strong>Deploy</strong> to swap the active Daedalus graph atomically without rebooting the board or dropping NetworkTables / Orion connections.</li>
</ol>`},{id:`microsecond-heatmap`,heading:`Per-Node Microsecond Profiling & Latency Troubleshooting`,html:`
<p>Every node renders its rolling execution time in microseconds (<code>µs</code>) with a green/amber/red thermal badge. To hold a rock-solid <strong>100 FPS</strong> on Raze, keep total graph compute under <code>9,500 µs</code> (9.5 ms):</p>
<ul>
  <li>Convert to luma (<code>eidos:color.to_luma</code>) once at the start of the graph instead of inside multiple branches.</li>
  <li>Downscale (<code>eidos:geometry.resize</code>) or ROI-crop (<code>eidos:geometry.crop</code>) before expensive morphological or stereo operators.</li>
  <li>Use <code>eidos:detectors.aruco_tracked</code> to track confirmed tags across consecutive frames using local search windows.</li>
  <li><strong>If an AI node shows high ms on CPU:</strong> Switch to an <strong>INT8 quantized</strong> <code>.tflite</code> model (<code>320×320</code> or <code>640×640</code>) or plug an Edge TPU NPU and keep <code>accelerator = auto</code>.</li>
</ul>`}]},{id:`atlas-localization`,section:`atlas`,title:`3D Localization, Camera POV & Depth 3D Studio`,lead:`Optional world environments (FRC Field, Open World Grid, Custom Tag Map), calibrated Per-Camera POV with live video overlay, and the dedicated Depth & 3D Map reconstruction studio.`,keywords:[`localization`,`3d`,`field space`,`world space`,`robot space`,`tag space`,`camera pov`,`environment`,`depth3d`,`point cloud`,`ply`,`slam`,`stereo`,`frustum`,`pose`],heroMedia:{file:`ui-localization-field.webp`,alt:`Atlas 3D Localization workspace with optional FRC field environment and live robot pose`,badge:`Live Atlas UI`,caption:`Localization workspace with selectable Environment layer (FRC Field / Open World Grid / Custom Tag Map) and 6-DOF robot pose.`},sections:[{id:`optional-environment`,heading:`Optional Environment Layer & Four Viewing Modes`,html:`
<p>The FRC field is an <strong>optional environment layer</strong> rather than a hardcoded assumption. Switch environments in one click from the Localization header:</p>
<ul>
  <li><strong>FRC Field (2026):</strong> Default for FRC teams — displays full arena geometry and official AprilTag layout.</li>
  <li><strong>Open World Grid:</strong> Clean infinite metric studio grid with origin axes and zero FRC field geometry — built for indoor SLAM, stereo odometry, and bench testing.</li>
  <li><strong>Custom Tag Map:</strong> Open metric grid displaying only your configured/detected AprilTags.</li>
</ul>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>View Mode</th><th>Origin / Perspective</th><th>Best Used For</th></tr></thead>
    <tbody>
      <tr><td><strong>Field / World Space</strong></td><td>World origin (Blue corner in FRC Field, <code>(0,0,0)</code> in Open Grid)</td><td>Verifying global 6-DOF pose, multi-camera agreement, autonomous paths, and trajectories</td></tr>
      <tr><td><strong>Robot Space</strong></td><td>Robot drivetrain center on carpet</td><td>Inspecting camera mount offsets, FOV blind spots, and robot-relative tag detections</td></tr>
      <tr><td><strong>Tag Space</strong></td><td>Observed AprilTag center on ground plane (<code>z = 0</code>)</td><td>Checking single-tag PnP stability and tilt/roll accuracy on a bench</td></tr>
      <tr><td><strong>Camera POV</strong></td><td>Locked to any mounted camera's 6-DOF pose &amp; calibrated VFOV</td><td>Visualizing the 3D scene from the lens's exact perspective — with <strong>3D Overlay over Live Video</strong> or <strong>Split View</strong> to verify extrinsic alignment in seconds</td></tr>
    </tbody>
  </table>
</div>`,media:[{file:`ui-localization-robot.webp`,alt:`Atlas 3D Localization Robot Space view showing camera frustums and local coordinate frame`,badge:`Robot Space`,caption:`Robot Space displaying mounted camera frustums, FLU coordinate axes, and live target sightlines.`}]},{id:`depth-3d-studio`,heading:`Dedicated Depth & 3D Map Studio (Depth Overlay, Split View & 3D Cloud)`,html:`
<p>Stereo depth, monocular depth, and 3D feature reconstruction live on their own dedicated <strong>Depth &amp; 3D Map</strong> board tab beside Localization with three instant viewing modes:</p>
<ul>
  <li><strong>Depth Overlay (Default):</strong> Meshes a live semi-transparent bilinear metric depth heatmap directly over the camera image (consuming dense <code>depth.grid_b64</code> or projected sparse points) with an <strong>Overlay Blend</strong> opacity slider (default <code>55%</code>), 4 scientific colormaps (<strong>Turbo / Inferno / Magma / Gray</strong>), a <strong>live cursor metric crosshair</strong> reading exact distance in meters as you hover any object, and a calibrated min/max gradient legend bar.</li>
  <li><strong>Split View:</strong> Displays the live 2D Depth Overlay side-by-side with the interactive 3D Point Cloud so you can correlate image pixels with 3D geometry in real time.</li>
  <li><strong>Calm 3D Point Cloud:</strong> Automatically converts Eidos optical-frame clouds (<code>+X right, +Y down, +Z forward</code>) and FLU rig maps into an upright Y-up studio frame with calm <code>2.0 px</code> points, soft 95th-percentile outlier clamping, metric floor distance rings (<code>0.5 m / 1.0 m / 2.0 m / 3.0 m</code>), <code>Live / 10f / 25f / 60f</code> accumulation, <strong>Near/Far Depth Clip</strong>, and standard ASCII <code>.ply</code> export for Blender, MeshLab, or CloudCompare.</li>
</ul>`,media:[{file:`ui-depth3d.webp`,alt:`Atlas dedicated Depth & 3D Map Studio workspace showing Depth Overlay default mode, colormap selector, blend slider, and telemetry`,badge:`Depth & 3D Map`,caption:`Dedicated Depth & 3D Map Studio defaulting to live metric Depth Overlay with Turbo/Inferno/Magma/Gray colormaps, Split View, and 3D Point Cloud.`}]}]},{id:`atlas-led-studio`,section:`atlas`,title:`Pro LED Studio, Pixel Painter & Timeline`,lead:`Design multi-zone lighting animations, custom pixel art, and multi-step timelines for Raze's 16-LED ring or auxiliary strips.`,keywords:[`led studio`,`led`,`pixel painter`,`timeline`,`zones`,`effects`,`ring`,`strip`,`matrix`,`lemnos.lights`],heroMedia:{file:`ui-led-studio.webp`,alt:`Atlas Pro LED Studio with ring simulator, effect controls, zones, and timeline`,badge:`Live Atlas UI`,caption:`Atlas Pro LED Studio showing live preview, multi-zone segmentation, 15 built-in effects, and timeline step sequencing.`},sections:[{id:`studio-features`,heading:`LED Studio Capabilities`,html:`
<ul>
  <li><strong>Topology Templates:</strong> Preview and configure Raze's built-in <code>16-LED Ring</code>, or auxiliary <code>Linear Strip</code>, <code>Dual-Rail</code>, and <code>2D Matrix</code> fixtures.</li>
  <li><strong>Multi-Zone Layering:</strong> Partition pixels into independent logical zones (e.g., upper arc for AprilTag lock, lower arc for battery voltage or alliance color).</li>
  <li><strong>15 Hardware-Smooth Effects:</strong> Solid, Breathe, Chase, Comet, Rainbow, Larson Scanner, Sparkle, Fire, Ocean, Alliance Pulse, Target Lock, Strobe, Progress Bar, VU Meter, and Twinkle — with speed, intensity, direction, and brightness sliders.</li>
  <li><strong>Pixel Painter &amp; Timeline Sequencer:</strong> Paint individual LEDs with custom RGB values, assemble multi-step choreography timelines, and click <strong>Bake &amp; Push</strong> to persist your show directly to Lemnos or export code snippets for PDLib <code>LedRing</code>.</li>
</ul>`}]},{id:`atlas-dashboards`,section:`atlas`,title:`Elastic, Glass & NetworkTables 4 Streaming`,lead:`View low-bandwidth MJPEG streams and typed telemetry in Elastic, Shuffleboard, Glass, and AdvantageScope with zero manual URLs.`,keywords:[`elastic`,`glass`,`nt4`,`networktables`,`camerapublisher`,`mjpeg`,`advantagescope`,`stream`,`fps`,`dashboard`],sections:[{id:`camerapublisher`,heading:`Zero-Config /CameraPublisher Discovery`,html:`
<p>When NT4 bridging is enabled in Atlas Settings (pointed at your team number or controller IP), HeliOS automatically publishes every active camera and pipeline preview under standard WPILib <code>/CameraPublisher/&lt;board-camera&gt;/streams</code>:</p>
<ul>
  <li><strong>Elastic &amp; Shuffleboard:</strong> Drag the camera widget directly from the NetworkTables tree — no manual IP entry required.</li>
  <li><strong>Bandwidth Cap for FMS (4 Mbps limit):</strong> Append <code>?fps=15&amp;quality=60</code> (or set the dashboard stream cap in Atlas Settings) so pit and driver-station previews stay well below the FRC 4 Mbps radio limit while the on-board pipeline continues running at full 100 FPS.</li>
  <li><strong>AdvantageScope 3D Field:</strong> Subscribe to <code>Pose3d</code> / <code>Pose2d</code> struct topics published by your robot code or HeliOS NT4 bridge to replay synchronized poses and vision targets alongside match logs.</li>
</ul>`,visual:{id:`elasticCameraPublisher`,caption:`Figure 8 — Automatic /CameraPublisher stream announcement and FMS-safe bandwidth throttling to Elastic, Glass, and AdvantageScope.`}}]},{id:`atlas-diagnostics`,section:`atlas`,title:`Diagnostics, Live Logs & Crash Telemetry`,lead:`Inspect live systemd journals, supply rails, thermal throttling, dropped frames, and export a 1-click pit diagnostics bundle.`,keywords:[`diagnostics`,`logs`,`journal`,`zip`,`export`,`pstore`,`watchdog`,`telemetry`,`health`,`troubleshoot`],heroMedia:{file:`ui-diagnostics.webp`,alt:`Atlas Diagnostics workspace with live service logs, system vitals, and export bundle`,badge:`Live Atlas UI`,caption:`Atlas Diagnostics panel streaming live Lemnos, Styx, Daedalus, and Orion journals alongside board vitals and 1-click bundle export.`},sections:[{id:`one-click-bundle`,heading:`1-Click Diagnostics Bundle (.zip)`,html:`
<p>Before filing a support question or swapping a board in the pits, click <strong>Export Diagnostics</strong> in Atlas. In under 3 seconds it gathers:</p>
<ul>
  <li>Active and inactive A/B slot versions, boot counter, and last-boot watchdog reason.</li>
  <li>Filtered <code>journalctl</code> logs for <code>lemnosd</code>, <code>styx</code>, <code>daedalusd</code>, and <code>oriond</code>.</li>
  <li>Kernel <code>pstore</code> / crash ring buffers (if an unexpected reset occurred).</li>
  <li>Current camera intrinsics, extrinsics, active pipeline JSON, and 10-second supply voltage/thermal history.</li>
</ul>`,visual:{id:`diagnosticsFlow`,caption:`Figure 9 — Diagnostics collection flow across Lemnos, Styx, Daedalus, Orion, and kernel pstore.`}}]},{id:`atlas-cli`,section:`atlas`,title:"Atlas CLI Reference (`atlas`)",lead:`Scriptable command-line workflows for headless pit automation, fleet updates, flashing, slots, gateways, and diagnostics.`,keywords:[`cli`,`atlas ls`,`atlas flash`,`atlas slots`,`atlas doctor`,`atlas controller`,`atlas gateway`,`atlas tunnel`,`atlas rollback`,`atlas console`],sections:[{id:`cli-commands`,heading:`Complete Command Reference`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Command</th><th>Purpose &amp; Key Flags</th></tr></thead>
    <tbody>
      <tr><td><code>atlas ls</code></td><td>Discover all Orion nodes, USB bootloader devices, and controllers. Flags: <code>--gateway &lt;addr&gt;</code>, <code>--json</code>.</td></tr>
      <tr><td><code>atlas flash</code></td><td>Flash a verified HeliOS image over USB bootloader or OTA. Flags: <code>--image &lt;file.img[.xz]&gt;</code>, <code>--device &lt;serial|path&gt;</code>, <code>--sha256 &lt;hex&gt;</code>, <code>--fresh</code>, <code>--wipe</code>, <code>--no-restart</code>, <code>--backup-data &lt;dir&gt;</code>, <code>--json</code>.</td></tr>
      <tr><td><code>atlas slots &lt;dev&gt;</code></td><td>Manage A/B OS slots: <code>list</code>, <code>install &lt;file&gt;</code>, <code>trial &lt;slot&gt;</code>, <code>confirm &lt;slot&gt;</code>, <code>remove &lt;slot&gt;</code>, <code>rollback</code>.</td></tr>
      <tr><td><code>atlas last-boot &lt;dev&gt;</code></td><td>Query the previous boot outcome, active slot, and any watchdog rollback cause (<code>--json</code>).</td></tr>
      <tr><td><code>atlas rollback &lt;dev&gt;</code></td><td>Immediately arm rollback to the alternate healthy slot and reboot (<code>--json</code>).</td></tr>
      <tr><td><code>atlas usb-boot &lt;dev&gt;</code></td><td>Reboot a running board into USB bootloader mode without pressing the physical BOOT pinhole.</td></tr>
      <tr><td><code>atlas doctor [usb]</code></td><td>Diagnose host USB permissions, network links, Orion reachability, and board health. Flags: <code>--gateway &lt;addr&gt;</code>, <code>--watch &lt;secs&gt;</code>.</td></tr>
      <tr><td><code>atlas controller</code></td><td>Manage WPILib SystemCore packages &amp; fleet flashing: <code>status</code>, <code>install</code>, <code>remove</code>, <code>products</code>, <code>boards</code>, <code>flash</code>.</td></tr>
      <tr><td><code>atlas gateway</code></td><td>Run a local Orion gateway bridge (<code>--port 9210</code>, <code>--lan</code>, <code>--bind &lt;ip:port&gt;</code>) or check <code>atlas gateway status</code>.</td></tr>
      <tr><td><code>atlas tunnel &lt;addr&gt;</code></td><td>Forward a remote Orion node to a local port (<code>--port 9210</code>, <code>--lan</code>, <code>--listen &lt;ip:port&gt;</code>).</td></tr>
      <tr><td><code>atlas image &lt;file&gt;</code></td><td>Inspect and validate a HeliOS <code>.img</code> / <code>.img.xz</code> artifact's manifest, target family, and <code>--sha256</code>.</td></tr>
      <tr><td><code>atlas leds &lt;addr&gt; dark</code></td><td>Immediately blank a board's LED ring (e.g., for match inspection or dark-field calibration).</td></tr>
      <tr><td><code>atlas console --board &lt;s&gt;</code></td><td>Inspect low-level board diagnostics: <code>slots</code>, <code>watchdog</code>, or <code>uptime</code>.</td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Common Pit Automation Workflows`,tabs:[{lang:`bash`,label:`Fleet Inspection & OTA`,code:`# 1. List every Raze and SystemCore on the robot network (JSON for scripts)
atlas ls --json

# 2. Verify an image before updating the fleet
atlas image helios-raze-2027.1.img.xz

# 3. Install into inactive slot, trial-boot, and confirm after health checks pass
atlas slots raze-front install helios-raze-2027.1.img.xz
atlas slots raze-front list
atlas last-boot raze-front

# 4. Run continuous pit network/USB health monitor for 60 seconds
atlas doctor --watch 60`},{lang:`bash`,label:`Recovery Flash & Backup`,code:`# Back up /data (calibrations + pipelines) before a full wipe
atlas flash --backup-data ./pit-backup-raze-front --board raze-front

# Reboot a running Raze straight into USB bootloader mode
atlas usb-boot raze-front

# Perform a verified USB bootloader flash (preserves /data unless --wipe is passed)
atlas flash --image helios-raze-2027.1.img.xz --device raze-front`}]}}]},{id:`atlas-troubleshooting`,section:`atlas`,title:`Troubleshooting & Emergency Recovery`,lead:`Fast symptom-to-fix decision matrix for pit emergencies: discovery, brownouts, AprilTag jitter, and USB bootloader recovery.`,keywords:[`troubleshooting`,`recovery`,`brownout`,`not found`,`jitter`,`no tags`,`rollback`,`usb`,`dhcp`,`fms`],sections:[{id:`symptom-matrix`,heading:`Pit Symptom → Cause → Fix Matrix`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Most Likely Cause</th><th>Immediate Fix</th></tr></thead>
    <tbody>
      <tr><td><strong>Board missing from <code>atlas ls</code></strong></td><td>Host firewall blocking UDP mDNS/Orion, or unpowered Ethernet without PoE</td><td>Check LED ring power state; connect directly over USB-C (<code>10.99.x.x</code>) or run <code>atlas doctor</code> to inspect host interfaces.</td></tr>
      <tr><td><strong>Random reboots under drive acceleration</strong></td><td>5–24 V DC feed dipping below 5.0 V on brownout, or loose terminal crimp</td><td>Inspect <code>lemnos.power</code> voltage graph in Diagnostics; wire Raze to a dedicated regulated 12 V / PoE port with ferrules.</td></tr>
      <tr><td><strong>AprilTags drop whenever robot rotates</strong></td><td>Exposure too high (&gt;4 ms) or auto-exposure enabled</td><td>Switch to manual exposure <code>1.5 – 2.5 ms</code> and raise gain to <code>4 – 8 dB</code> in Atlas Cameras.</td></tr>
      <tr><td><strong>3D pose shifts 10–25 cm as robot moves away from tag</strong></td><td>Uncalibrated lens or inaccurate camera pitch/yaw mount angle</td><td>Re-run ChArUco calibration (&lt;0.35 px RMS) and execute 1-Click Optical Mount Solve in Robot Space.</td></tr>
      <tr><td><strong>PDLib returns <code>STALE</code> or throws <code>SignalException</code></strong></td><td>Board rebooting, wrong hostname/device ID, or camera unplugged</td><td>Check <code>signal.getStatus()</code>; verify hostname matches Atlas (e.g., <code>raze-front</code>) and Ethernet link LED is solid.</td></tr>
      <tr><td><strong>OTA update won't boot after power loss</strong></td><td>Interrupted write or corrupted config</td><td>Power-cycle twice; HeliOS hardware watchdog automatically reverts to the last confirmed slot. If both slots are damaged, hold the rear BOOT pinhole and run <code>atlas flash</code> over USB-C.</td></tr>
    </tbody>
  </table>
</div>`}]}],i=[{id:`nodes-execution`,section:`nodes`,title:`Daedalus Graph Execution & Zero-Alloc Design`,lead:`How Daedalus schedules directed acyclic vision graphs in steady-state zero-allocation memory with deterministic latency.`,keywords:[`daedalus`,`eidos`,`graph`,`dag`,`zero alloc`,`ports`,`types`,`latency`,`hot deploy`,`scheduler`],sections:[{id:`dag-runtime`,heading:`Execution Model & Typed Port Contracts`,html:`
<p>Every vision pipeline on HeliOS runs inside <code>daedalusd</code> as a compiled Directed Acyclic Graph (DAG) composed of built-in <strong>Eidos</strong>, <strong>Styx</strong>, <strong>Lemnos</strong>, and <strong>HeliOS</strong> nodes:</p>
<ul>
  <li><strong>Zero Steady-State Allocations:</strong> Frame buffers, binary masks, and scratch arenas are pre-allocated once on graph activation and recycled across frames, keeping tail latency tight at 60–120 FPS.</li>
  <li><strong>Strong Port Typing:</strong> Wires connect matching port types (<code>Frame</code>, <code>Mask</code>, <code>Detections</code>, <code>Pose</code>, <code>Scalar</code>, <code>Bool</code>, <code>Contours</code>, <code>Bytes</code>). Type mismatches are rejected before deployment.</li>
  <li><strong>Atomic Hot-Swap:</strong> Deploying an edited graph compiles the new DAG in the background and swaps frame ownership cleanly on the next shutter boundary with zero dropped Orion/NT4 sessions.</li>
  <li><strong>Timestamp Preservation:</strong> Every camera frame carries its hardware capture timestamp (<code>capture_ns</code>) through every downstream filter, detector, and pose solver so PDLib receives exact latency-compensated timestamps.</li>
</ul>`},{id:`naming-conventions`,heading:`Node Namespace Conventions`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Namespace</th><th>Domain</th><th>Examples</th></tr></thead>
    <tbody>
      <tr><td><code>styx.*</code></td><td>Camera capture, stereo pairing, lens undistortion &amp; MJPEG ingestion</td><td><code>styx.camera_source</code>, <code>styx.stereo_source</code>, <code>styx.mjpeg_source</code></td></tr>
      <tr><td><code>eidos:*</code></td><td>Core computer vision, geometry, fiducials, stereo depth, 3D mapping &amp; fusion</td><td><code>eidos:detectors.aruco_tracked</code>, <code>eidos:depth.stereo_sgbm</code>, <code>eidos:localization.multi_pose_fuse</code></td></tr>
      <tr><td><code>lemnos.*</code></td><td>On-board hardware sensors &amp; actuators (IMU, orientation, power, thermal, LEDs)</td><td><code>lemnos.imu</code>, <code>lemnos.orientation</code>, <code>lemnos.lights</code></td></tr>
      <tr><td><code>helios.*</code></td><td>Cross-board Orion &amp; NetworkTables 4 ingestion sources</td><td><code>helios.nt4_limelight_source</code>, <code>helios.nt4_photonvision_source</code>, <code>helios.orion_pose_source</code></td></tr>
    </tbody>
  </table>
</div>`}]},{id:`presets`,section:`nodes`,title:`Built-In Turnkey Pipeline Presets`,lead:`Five production-validated graphs built directly into HeliOS and Atlas — deploy in one click or fork as your custom starting point.`,keywords:[`presets`,`apriltag-live`,`mapping-3d-live`,`mono-depth-live`,`stereo-depth-live`,`stereo-mapping-3d-live`],sections:[{id:`preset-table`,heading:`Preset Catalog`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Preset ID</th><th>Camera Setup</th><th>Primary Outputs</th><th>Typical Frame Budget</th></tr></thead>
    <tbody>
      <tr><td><code>apriltag-live</code></td><td>Single global-shutter camera (Raze or UVC)</td><td>Multi-tag 6-DOF robot pose + IMU fusion + tag overlays</td><td><code>~2.8 – 4.5 ms</code> (100 FPS capable)</td></tr>
      <tr><td><code>mono-depth-live</code></td><td>Single moving camera + Lemnos IMU</td><td>Keyframe dense monocular depth map + 3D point cloud</td><td><code>~6.0 – 9.5 ms</code></td></tr>
      <tr><td><code>mapping-3d-live</code></td><td>Single camera + IMU / AprilTag anchors</td><td>Live sparse + dense 3D environment reconstruction map</td><td><code>~8.0 – 12.0 ms</code></td></tr>
      <tr><td><code>stereo-depth-live</code></td><td>Dual or side-by-side stereo camera pair</td><td>Metric SGBM disparity depth map + obstacle point cloud</td><td><code>~5.5 – 8.5 ms</code></td></tr>
      <tr><td><code>stereo-mapping-3d-live</code></td><td>Stereo camera pair + Lemnos IMU</td><td>Real-time metric 3D voxel/point map in Field &amp; Robot Space</td><td><code>~9.0 – 14.0 ms</code></td></tr>
    </tbody>
  </table>
</div>`,visual:{id:`pipelinePresets`,caption:`Figure 10 — Architecture of the five turnkey HeliOS presets from capture to 3D visualization and PDLib export.`}}]},{id:`custom-outputs`,section:`nodes`,title:"Custom Output Ports (`<resource>.outputs`)",lead:`Expose any scalar, boolean, JSON struct, bounding box, or custom pose from your pipeline straight to PDLib PortSignal and NT4.`,keywords:[`outputs`,`custom outputs`,`portsignal`,`export`,`telemetry`,`game piece`,`resource`],sections:[{id:`publishing-ports`,heading:`Wiring Any Node Port to Robot Code`,html:`
<p>In addition to the standard AprilTag <code>pose</code> and <code>detections</code> topics, any Daedalus graph can promote arbitrary node outputs onto the board's typed <code>&lt;resource&gt;.outputs</code> topic. PDLib subscribes to these ports directly by name with zero JSON glue code on the robot controller:</p>
<ol>
  <li>Right-click any output pin in Atlas Pipeline Studio (for example, <code>largest_contour.centroid_x</code>, <code>largest_contour.area_pct</code>, or <code>has_target</code>) and choose <strong>Publish as Pipeline Output</strong>.</li>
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
</div>`,visual:{id:`stereoSlam`,caption:`Figure 12 — Side-by-side stereo splitting, epipolar rectification, SGBM metric disparity, and 3D map fusion.`}}]},{id:`nodes-3d-slam`,section:`nodes`,title:`3D Reconstruction, Dense Mapping & SLAM`,lead:`Fuse keyframe depth clouds and IMU-anchored poses into persistent 3D occupancy maps streamed live to Atlas Field & Robot Space.`,keywords:[`3d`,`slam`,`mapping`,`dense.map`,`mapping.live_map`,`reconstruction`,`voxel`,`point cloud`,`obstacle`],sections:[{id:`slam-nodes`,heading:`3D Mapping & Reconstruction Operators`,html:`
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
      <tr><td><code>lemnos.power</code></td><td>Out: <code>volts</code>, <code>watts</code></td><td>Live 5–24 V supply bus voltage and board power draw for brownout gating.</td></tr>
      <tr><td><code>lemnos.thermal</code></td><td>Out: <code>temp_c: Scalar</code></td><td>Real-time board temperature in °C.</td></tr>
      <tr><td><code>lemnos.lights</code></td><td>In: <code>trigger: Bool</code></td><td>Triggers Raze's 16-LED ring directly from pipeline detections (e.g., solid green on AprilTag lock).</td></tr>
      <tr><td><code>lemnos.read</code> / <code>lemnos.write</code> / <code>lemnos.catalog</code></td><td>Dynamic scalar/pose/bool</td><td>Generic typed access to any Lemnos sensor, actuator, or hardware inventory channel advertised by the board.</td></tr>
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
      <tr><td><code>eidos:export.depth_json</code></td><td>Serializes downsampled 3D depth point clouds to Orion for Atlas Robot Space visualization.</td></tr>
      <tr><td><code>eidos:export.map_json</code></td><td>Publishes incremental 3D reconstruction voxel/point maps for Atlas Field Space rendering and telemetry logs.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`nodes-recipes`,section:`nodes`,title:`Worked FRC Pipeline Recipes (4 Complete Graphs)`,lead:`Four copy-ready Daedalus/Eidos pipeline blueprints covering competition AprilTags, intake game pieces, mixed-fleet fusion, and stereo 3D mapping.`,keywords:[`recipes`,`examples`,`apriltag`,`game piece`,`intake`,`mixed fleet`,`limelight`,`photonvision`,`stereo`,`3d`],sections:[{id:`recipe-1-apriltag`,heading:`Recipe 1 — Competition 100 FPS AprilTag + IMU Pose`,html:`<p>Ideal for every primary Raze camera on a swerve drivetrain. Runs in ~3.2 ms per frame and automatically illuminates the LED ring when locked onto ≥1 tag:</p>`,code:{title:`Graph Topology & Recommended Parameters`,tabs:[{lang:`json`,label:`Graph Blueprint`,code:`{
  "name": "comp-apriltag-imu",
  "nodes": [
    { "id": "cam",    "op": "styx.camera_source",          "params": { "exposure_us": 2000, "gain_db": 5 } },
    { "id": "luma",   "op": "eidos:color.to_luma" },
    { "id": "tags",   "op": "eidos:detectors.aruco_tracked", "params": { "family": "tag36h11", "hamming_max": 1 } },
    { "id": "pnp",    "op": "eidos:aruco.multi_tag_pose",  "params": { "max_ambiguity": 0.20 } },
    { "id": "imu",    "op": "lemnos.orientation" },
    { "id": "fuse",   "op": "eidos:localization.imu_fuse" },
    { "id": "leds",   "op": "lemnos.lights" },
    { "id": "hud",    "op": "eidos:draw.pose_axes" }
  ],
  "edges": [
    ["cam.frame",        "luma.frame"],
    ["luma.frame",       "tags.frame"],
    ["tags.detections",  "pnp.detections"],
    ["pnp.robot_pose",   "fuse.pose"],
    ["imu.orientation",  "fuse.orientation"],
    ["tags.has_target",  "leds.trigger"],
    ["cam.frame",        "hud.frame"],
    ["pnp.robot_pose",   "hud.pose"]
  ]
}`}]}},{id:`recipe-2-gamepiece`,heading:`Recipe 2 — Intake Game-Piece Detector with Custom Outputs`,html:`<p>Tracks bright orange/yellow/purple game pieces in front of the intake and publishes <code>piece_tx_deg</code>, <code>piece_area</code>, and <code>piece_locked</code> directly to PDLib <code>PortSignal</code>:</p>`,code:{title:`HSV + Morphology + Contour Ranking Blueprint`,tabs:[{lang:`json`,label:`Graph Blueprint`,code:`{
  "name": "intake-gamepiece",
  "nodes": [
    { "id": "cam",     "op": "styx.camera_source",          "params": { "exposure_us": 2200, "gain_db": 2 } },
    { "id": "crop",    "op": "eidos:geometry.crop",         "params": { "y_min_pct": 35, "y_max_pct": 100 } },
    { "id": "hsv",     "op": "eidos:color.convert",         "params": { "to": "hsv" } },
    { "id": "mask",    "op": "eidos:color.mask",            "params": { "h": [6, 26], "s": [130, 255], "v": [80, 255] } },
    { "id": "clean",   "op": "eidos:mask.morphology",       "params": { "op": "open", "kernel": 5 } },
    { "id": "fill",    "op": "eidos:mask.remove_small_holes", "params": { "max_area": 180 } },
    { "id": "blobs",   "op": "eidos:contour.find" },
    { "id": "filter",  "op": "eidos:contour.filter",        "params": { "min_area": 350, "min_solidity": 0.65 } },
    { "id": "best",    "op": "eidos:contour.largest" },
    { "id": "overlay", "op": "eidos:draw.contours" }
  ],
  "published_outputs": {
    "piece_tx_deg": "best.tx_deg",
    "piece_ty_deg": "best.ty_deg",
    "piece_area":   "best.area_pct",
    "piece_locked": "best.found"
  }
}`}]}},{id:`recipe-3-mixed-fleet`,heading:`Recipe 3 — Mixed-Fleet Raze + Limelight + Prometheus PhotonVision Fusion`,html:`<p>Runs on your primary Raze or WPILib SystemCore to combine local AprilTags with an existing Limelight or Prometheus PhotonVision unit into one smooth 6-DOF pose:</p>`,code:{title:`Multi-Source 6-DOF Fusion Blueprint`,tabs:[{lang:`json`,label:`Graph Blueprint`,code:`{
  "name": "mixed-fleet-fusion",
  "nodes": [
    { "id": "local_cam",  "op": "styx.camera_source" },
    { "id": "local_tags", "op": "eidos:detectors.aruco_tracked" },
    { "id": "local_pnp",  "op": "eidos:aruco.multi_tag_pose" },
    { "id": "limelight",  "op": "helios.nt4_limelight_source",    "params": { "table": "limelight", "min_tags": 1, "max_ambiguity": 0.25 } },
    { "id": "photon",     "op": "helios.nt4_photonvision_source", "params": { "camera_name": "rear_cam", "max_ambiguity": 0.20 } },
    { "id": "peer_raze",  "op": "helios.orion_pose_source",       "params": { "peer_id": "raze-left", "topic": "detections" } },
    { "id": "imu",        "op": "helios.orion_imu_source",        "params": { "peer_id": "systemcore" } },
    { "id": "fuse_ab",    "op": "eidos:localization.multi_pose_fuse", "params": { "vision_weight": 0.75, "imu_weight": 0.85, "max_age_ms": 200 } },
    { "id": "fuse_all",   "op": "eidos:localization.multi_pose_fuse", "params": { "vision_weight": 0.80, "imu_weight": 0.85, "max_age_ms": 200 } }
  ]
}`}]}},{id:`recipe-4-stereo-3d`,heading:`Recipe 4 — Side-by-Side USB Stereo 3D Obstacle Mapping`,html:`<p>Turns a single USB side-by-side stereo camera plugged into Raze or SystemCore into a real-time metric 3D obstacle map streamed directly to Atlas Depth &amp; 3D Map Studio:</p>`,code:{title:`Side-by-Side Stereo SGBM + 3D Map Blueprint`,tabs:[{lang:`json`,label:`Graph Blueprint`,code:`{
  "name": "sbs-stereo-obstacle-map",
  "nodes": [
    { "id": "sbs_cam", "op": "styx.second",             "params": { "mode": "2560x720@60" } },
    { "id": "split",   "op": "eidos:stereo.split_sbs",  "params": { "swap_lr": 0, "crop_px": 0 } },
    { "id": "imu",     "op": "lemnos.orientation" },
    { "id": "sgbm",    "op": "eidos:depth.stereo_sgbm", "params": { "num_disparities": 64, "max_depth_m": 6.0 } },
    { "id": "cloud",   "op": "eidos:dense.map",         "params": { "z_min_m": 0.08, "z_max_m": 1.80 } },
    { "id": "live3d",  "op": "eidos:mapping.live_map" },
    { "id": "exp_d",   "op": "eidos:export.depth_json" },
    { "id": "exp_m",   "op": "eidos:export.map_json" }
  ]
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
<p>HeliOS exposes an atomic HTTP model store at <code>/api/models</code> (stored in <code>/data/models</code>, up to <strong>64 MiB</strong> per file, supporting <code>.tflite</code>, <code>.onnx</code>, <code>.txt</code> / <code>.labels</code>, and <code>.json</code>). Open the <strong>Models</strong> button inside Atlas <strong>Pipelines</strong> to upload, delete, and 1-click fill paths into your <code>eidos:ml.*</code> nodes — or automate uploads from CI with <code>curl</code>:</p>`,code:{title:`Uploading & Listing Models via HeliOS /api/models`,tabs:[{lang:`bash`,label:`HTTP / curl`,code:`# Upload an INT8 YOLOv8n TFLite model and its class labels to Raze
curl -X PUT --data-binary @yolov8n_gamepiece_int8.tflite \\
  http://raze-front.local:5800/api/models/yolov8n_gamepiece_int8.tflite

curl -X PUT --data-binary @labels.txt \\
  http://raze-front.local:5800/api/models/labels.txt

# List all stored models on the board
curl http://raze-front.local:5800/api/models

# Remove an outdated model
curl -X DELETE http://raze-front.local:5800/api/models/old_model.tflite`},{lang:`text`,label:`labels.txt Format`,code:`coral
algae
robot
bumper_red
bumper_blue`}]}},{id:`ml-accelerator`,heading:`1-Click "Run on Camera", Live Overlay HUD & Accelerator Selection`,html:`
<ol class="pd-steps">
  <li><strong>Upload in Atlas:</strong> Open <em>Board → Pipelines → Models</em> and upload your quantized <code>.tflite</code> (or <code>.onnx</code>) model alongside an optional <code>labels.txt</code> file.</li>
  <li><strong>Click <em>Run on Camera</em>:</strong> Atlas automatically builds and hot-deploys a complete <code>ml-detect-live</code> (YOLOv8 object detection) or <code>ml-classify-live</code> (Top-K classification) graph wired to the active camera stream.</li>
  <li><strong>Verify Live Overlay HUD:</strong> Color-coded 2D bounding boxes (<code>label 92%</code>) and a live Top-K probability HUD (showing top-5 class bars, accelerator badge <code>NPU / NEON / CPU</code>, and inference FPS) render directly over the camera feed in <strong>Pipelines</strong>, <strong>Cameras</strong>, and pop-out <strong>Stream Windows</strong>.</li>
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
    <thead><tr><th>If This Happens…</th><th>Likely Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td><strong>Boxes appear shifted or tiny</strong></td><td>Model input tensor size doesn't match resize node</td><td>Set <code>input_width</code> / <code>input_height</code> on the ML node to match your exported model (e.g., <code>320×320</code> or <code>640×640</code>).</td></tr>
      <tr><td><strong><code>accelerator=npu</code> fails graph validation</strong></td><td>Edge TPU not plugged in or <code>/dev/apex_0</code> absent</td><td>Verify USB-A host connection in Atlas <em>Hardware</em> or switch <code>accelerator</code> to <code>auto</code> for NEON CPU fallback.</td></tr>
      <tr><td><strong>Labels show <code>cls_0</code> instead of class names</strong></td><td><code>labels_path</code> not set or missing <code>labels.txt</code></td><td>Upload <code>labels.txt</code> (one class name per line) via <em>Models</em> and bind <code>labels_path</code> to it.</td></tr>
    </tbody>
  </table>
</div>`},{id:`ml-pdlib-consumption`,heading:`Reading Live 2D Object Detections in PDLib`,html:`<p>Publish the <code>json</code> output of <code>eidos:export.detections_2d_json</code> on your pipeline resource and consume it cleanly in Java, C++20, Python, or Rust via <code>PortSignal</code>:</p>`,code:{title:`Consuming YOLO 2D Detections via PDLib PortSignal`,tabs:[{lang:`java`,label:`Java`,code:`var detJson = intakeRaze.pipeline("yolo-gamepiece").port("detections_2d");

if (detJson.refresh().isFresh(0.15)) {
  var root = detJson.asJson(); // {"detections":[{"label":"algae","confidence":0.91,"cx":0.54,"cy":0.68,"w":0.18,"h":0.16}]}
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
}`}]}}]}],a=[{id:`pdlib-install`,section:`pdlib`,title:`Installing PDLib (2027 SystemCore & 2026 roboRIO)`,lead:`Drop-in WPILib VendorDep JSONs for Java and C++20, PyPI/RobotPy wheels for Python, and Cargo crates for Rust & C11.`,keywords:[`pdlib`,`install`,`vendordep`,`2027`,`2026`,`gradle`,`cmake`,`python`,`rust`,`systemcore`,`roborio`],sections:[{id:`vendordep-matrix`,heading:`Official Artifacts & Target Architectures`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Season / Target</th><th>VendorDep / Package</th><th>Native Binaries Included</th></tr></thead>
    <tbody>
      <tr><td><strong>2027 FRC (WPILib SystemCore)</strong></td><td><code>vendordeps/PDLib-2027.json</code> (<code>2027.0.1.0</code>)</td><td><code>linuxarm64</code> (SystemCore), <code>linuxx86-64</code>, <code>osxuniversal</code>, <code>windowsx86-64</code></td></tr>
      <tr><td><strong>2026 FRC (roboRIO 1 &amp; 2)</strong></td><td><code>vendordeps/PDLib-2026.json</code> (<code>2026.0.1.0</code>)</td><td><code>linuxathena</code> (roboRIO), <code>linuxx86-64</code>, <code>osxuniversal</code>, <code>windowsx86-64</code></td></tr>
      <tr><td><strong>Python (RobotPy)</strong></td><td><code>pip install pdlib pdlib-wpilib</code></td><td>Prebuilt manylinux / arm64 / macOS / Windows wheels</td></tr>
      <tr><td><strong>Rust / C11</strong></td><td><code>pdlib</code> crate / <code>libpdlib.so</code> + <code>pdlib.h</code></td><td>Pure Rust core + flat C11 ABI header</td></tr>
    </tbody>
  </table>
</div>`,code:{title:`Installation Snippets (Gradle / VendorDep, CMake, Python, Rust)`,tabs:[{lang:`json`,label:`PDLib-2027.json`,code:`{
  "fileName": "PDLib-2027.json",
  "name": "PDLib",
  "version": "2027.0.1.0",
  "frcYear": "2027",
  "uuid": "7b2f8d10-91a4-4f63-9c2d-002700000001",
  "mavenUrls": ["https://maven.prometheusdynamics.ca/releases"],
  "javaDependencies": [
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-core-java",   "version": "2027.0.1.0" },
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-wpilib-java", "version": "2027.0.1.0" }
  ],
  "cppDependencies": [
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-cpp", "version": "2027.0.1.0",
      "libName": "pdlib", "headerClassifier": "headers", "sharedLibrary": true,
      "binaryPlatforms": ["linuxarm64", "linuxx86-64", "osxuniversal", "windowsx86-64"] }
  ]
}`},{lang:`bash`,label:`Python / RobotPy`,code:`# Install PDLib core + WPILib geometry helpers into your RobotPy environment
pip install pdlib pdlib-wpilib

# Verify native core loads cleanly on desktop simulation
python3 -c "import pdlib; print(pdlib.__version__)"`},{lang:`toml`,label:`Rust (Cargo.toml)`,code:`[dependencies]
pdlib = "2027.0.1"`},{lang:`cmake`,label:`C++20 (CMake)`,code:`find_package(pdlib REQUIRED)
target_link_libraries(robot PRIVATE pdlib::pdlib pdlib::wpilib_geom)
target_compile_features(robot PRIVATE cxx_std_20)`}]}}]},{id:`pdlib-concepts`,section:`pdlib`,title:`Core Concepts: Targets, Signals & Freshness`,lead:`Zero connect() ceremony, non-blocking background Orion reception, chainable .refresh(), and pure SI + WPILib FLU geometry.`,keywords:[`signals`,`refresh`,`freshness`,`status`,`stale`,`orThrow`,`raze`,`pipeline`,`orion`,`lock-free`],sections:[{id:`design-pillars`,heading:`How PDLib Works Under the Hood`,html:`
<ul>
  <li><strong>Zero <code>connect()</code> Ceremony:</strong> Instantiate <code>new Raze("raze-front")</code> in your subsystem constructor and immediately request signals. PDLib discovers and maintains the Orion link automatically in a background Rust runtime — reconnecting seamlessly across brownouts or reboots.</li>
  <li><strong>Typed Signals &amp; Chainable <code>.refresh()</code>:</strong> Every live value (<code>PoseSignal</code>, <code>PortSignal</code>, <code>ImuSignal</code>, <code>ScalarSignal</code>) pulls the latest atomic snapshot when you call <code>.refresh()</code>, returning <code>this</code> so you can chain <code>poseSignal.refresh().getValue()</code> cleanly.</li>
  <li><strong>Freshness &amp; Status Codes:</strong> Every signal exposes <code>getStatus()</code> (<code>OK</code>, <code>STALE</code>, <code>WAITING</code>, <code>DISCONNECTED</code>), monotonic sequence numbers, and capture timestamps so you never accidentally feed stale vision data into your pose estimator.</li>
  <li><strong>Safe Defaults vs. Fail-Loud <code>*OrThrow()</code>:</strong> Use <code>isFresh()</code> / <code>Optional</code> in match code for graceful degradation, or <code>getValueOrThrow()</code> in unit tests and self-checks where missing hardware must fail loudly.</li>
  <li><strong>Pure SI + FLU:</strong> Every translation is in <strong>meters</strong>, every angle in <strong>radians</strong>, every time in <strong>seconds</strong>, and every frame follows WPILib right-handed FLU.</li>
</ul>`,visual:{id:`pdlibLifecycle`,caption:`Figure 14 — PDLib zero-blocking lifecycle from Raze / Orion topics through atomic Signal snapshots to WPILib PoseEstimator.`}}]},{id:`pdlib-java`,section:`pdlib`,title:"Java API Reference (`ca.pd.lib.*`)",lead:"Complete class and method reference for `ca.pd.lib.*` and `ca.pd.lib.wpilib.PDGeometry` on SystemCore and roboRIO.",keywords:[`java`,`ca.pd.lib`,`PDLib`,`Raze`,`Pipeline`,`Imu`,`LedRing`,`Sensor`,`PoseSignal`,`PortSignal`,`ImuSignal`,`ScalarSignal`,`PDGeometry`],sections:[{id:`java-classes`,heading:"Core Classes & Signals (`ca.pd.lib`)",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Class</th><th>Key Methods</th></tr></thead>
    <tbody>
      <tr><td><code>PDLib</code></td><td><code>refreshAll(Signal...)</code>, <code>useSimulated()</code>, <code>version()</code></td></tr>
      <tr><td><code>Raze</code></td><td><code>new Raze(String nameOrAddr)</code>, <code>pipeline(String resource)</code>, <code>imu()</code>, <code>leds()</code>, <code>sensor(String name)</code>, <code>isConnected()</code>, <code>close()</code></td></tr>
      <tr><td><code>Pipeline</code></td><td><code>pose()</code> → <code>PoseSignal</code>, <code>port(String name)</code> → <code>PortSignal</code>, <code>setPreset(String id)</code></td></tr>
      <tr><td><code>PoseSignal</code></td><td><code>refresh()</code>, <code>getStatus()</code>, <code>isFresh(double maxAgeSec)</code>, <code>getValue()</code> → <code>Optional&lt;PoseEstimate&gt;</code>, <code>getValueOrThrow()</code>, <code>getTimestampSec()</code></td></tr>
      <tr><td><code>PortSignal</code></td><td><code>refresh()</code>, <code>asDouble(double fallback)</code>, <code>asBool(boolean fallback)</code>, <code>asString(String fallback)</code>, <code>asJson()</code>, <code>getStatus()</code></td></tr>
      <tr><td><code>Imu</code> / <code>ImuSignal</code></td><td><code>imu.signal()</code> → <code>ImuSignal</code>; <code>ImuSample</code> fields: <code>accelX/Y/Z</code>, <code>gyroX/Y/Z</code>, <code>quatW/X/Y/Z</code>, <code>roll/pitch/yawRad</code></td></tr>
      <tr><td><code>LedRing</code></td><td><code>setSolid(int r, int g, int b)</code>, <code>setPattern(String name, int r, int g, int b, double speed)</code>, <code>off()</code></td></tr>
      <tr><td><code>Sensor</code> / <code>ScalarSignal</code></td><td><code>raze.sensor("lemnos.power").channel("volts")</code> → <code>ScalarSignal</code> (<code>refresh()</code>, <code>asDouble()</code>)</td></tr>
      <tr><td><code>PDGeometry</code></td><td><code>toPose2d(Pose3d)</code>, <code>toPose3d(Pose3d)</code>, <code>toRotation3d(Pose3d)</code>, <code>toTransform3d(Pose3d)</code>, <code>toFpgaTimestamp(PoseEstimate)</code></td></tr>
    </tbody>
  </table>
</div>`}]},{id:`pdlib-cpp`,section:`pdlib`,title:"C++20 API Reference (`<pdlib/pdlib.hpp>`)",lead:`RAII C++20 handles, std::optional accessors, SignalException fail-loud helpers, and zero-copy WPILib geometry conversions.`,keywords:[`cpp`,`c++`,`c++20`,`pdlib.hpp`,`wpilib_geom.hpp`,`Raze`,`Pipeline`,`PoseSignal`,`PortSignal`,`Imu`,`LedRing`,`SignalException`],sections:[{id:`cpp-classes`,heading:"Headers & Namespace (`pdlib::` & `pdlib::wpilib::`)",html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Type / Function</th><th>Signature &amp; Notes</th></tr></thead>
    <tbody>
      <tr><td><code>pdlib::Raze</code></td><td>RAII movable handle: <code>Raze("raze-front")</code>, <code>.pipeline("apriltag")</code>, <code>.imu()</code>, <code>.leds()</code>, <code>.sensor("lemnos.power")</code>.</td></tr>
      <tr><td><code>pdlib::PoseSignal</code></td><td><code>.refresh()</code>, <code>.value() → std::optional&lt;PoseEstimate&gt;</code>, <code>.value_or_throw()</code>, <code>.is_fresh(units::second_t)</code>.</td></tr>
      <tr><td><code>pdlib::PortSignal</code></td><td><code>.refresh()</code>, <code>.as_double()</code>, <code>.as_bool()</code>, <code>.as_string()</code> returning <code>std::optional&lt;T&gt;</code>.</td></tr>
      <tr><td><code>pdlib::Imu</code> / <code>ImuSignal</code></td><td><code>.signal().refresh().value() → std::optional&lt;ImuSample&gt;</code> with FLU accel, gyro, and quaternion.</td></tr>
      <tr><td><code>pdlib::LedRing</code></td><td><code>.set_solid(r, g, b)</code>, <code>.set_pattern(pattern, r, g, b, speed)</code>, <code>.off()</code>.</td></tr>
      <tr><td><code>pdlib::refresh_all(...)</code></td><td>Variadic batched refresh pulling consistent snapshots across multiple signals in one call.</td></tr>
      <tr><td><code>pdlib::wpilib::*</code></td><td><code>to_pose2d(p)</code>, <code>to_pose3d(p)</code>, <code>to_rotation3d(p)</code>, <code>to_transform3d(p)</code>, <code>to_timestamp(est)</code> in <code>&lt;pdlib/wpilib_geom.hpp&gt;</code>.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`pdlib-python`,section:`pdlib`,title:"Python API Reference (`pdlib` & `pdlib_wpilib`)",lead:`Pythonic RobotPy bindings backed by the compiled Rust core with full type stubs and WPILib geometry conversions.`,keywords:[`python`,`robotpy`,`pdlib`,`pdlib_wpilib`,`Raze`,`Pipeline`,`PoseSignal`,`PortSignal`,`Imu`,`LedRing`,`SignalError`],sections:[{id:`python-classes`,heading:`Modules & Core API`,html:`
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symbol</th><th>Usage</th></tr></thead>
    <tbody>
      <tr><td><code>pdlib.Raze(name)</code></td><td>Board handle supporting context manager (<code>with Raze("raze-front") as raze:</code>), <code>.pipeline(id)</code>, <code>.imu()</code>, <code>.leds()</code>, <code>.sensor(name)</code>.</td></tr>
      <tr><td><code>PoseSignal</code> / <code>PortSignal</code></td><td><code>sig.refresh()</code>, <code>sig.value</code> (returns <code>PoseEstimate | None</code>), <code>sig.value_or_raise()</code> (raises <code>pdlib.SignalError</code>), <code>sig.as_double(default)</code>, <code>sig.as_bool(default)</code>.</td></tr>
      <tr><td><code>pdlib.refresh_all([...])</code></td><td>Atomically refreshes a list of heterogeneous signals in a single native FFI round-trip.</td></tr>
      <tr><td><code>pdlib_wpilib</code></td><td><code>to_pose2d(pose)</code>, <code>to_pose3d(pose)</code>, <code>to_rotation3d(pose)</code> returning native <code>wpimath.geometry</code> objects.</td></tr>
    </tbody>
  </table>
</div>`}]},{id:`pdlib-rust-c`,section:`pdlib`,title:"Rust Crate (`pdlib`) & C11 ABI (`pdlib.h`)",lead:`Native zero-overhead Rust API and flat C11 FFI for custom robot frameworks, embedded tools, or non-WPILib projects.`,keywords:[`rust`,`c11`,`pdlib.h`,`ffi`,`VisionCamera`,`Signal`,`refresh_all`,`LedPattern`,`use_simulated`,`PdRaze`],sections:[{id:`rust-and-c-api`,heading:`Native Rust & Flat C11 Usage`,html:`<p>Both the Java, C++20, and Python libraries wrap the same audited Rust core and flat C11 ABI (<code>pdlib.h</code>). Use Rust directly for custom SystemCore binaries or <code>pdlib.h</code> from any language supporting C FFI:</p>`,code:{title:`Rust & C11 Quick Reference`,tabs:[{lang:`rust`,label:`Rust (pdlib crate)`,code:`use pdlib::{Color, LedPattern, Raze, Signal};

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
}`}]}}]},{id:`pdlib-cookbook-pose`,section:`pdlib`,title:`Cookbook: Swerve & Differential Pose Estimator`,lead:`Complete, drop-in VisionSubsystem feeding Raze multi-tag 6-DOF poses into WPILib SwerveDrivePoseEstimator in Java, C++20, Python, and Rust.`,keywords:[`cookbook`,`swerve`,`pose estimator`,`addVisionMeasurement`,`std devs`,`java`,`cpp`,`python`,`rust`],sections:[{id:`pose-estimator-code`,heading:`Production Swerve Vision Integration`,html:`<p>Always gate single-tag estimates by ambiguity (&lt;0.20) and reject poses outside field bounds or when spinning above 720°/s. Multi-tag estimates carry tighter standard deviations for crisp autonomous alignment:</p>`,code:{title:`SwerveDrivePoseEstimator Integration`,tabs:[{lang:`java`,label:`Java`,code:`package frc.robot.subsystems;

import ca.pd.lib.PoseEstimate;
import ca.pd.lib.PoseSignal;
import ca.pd.lib.Raze;
import ca.pd.lib.wpilib.PDGeometry;
import edu.wpi.first.math.Matrix;
import edu.wpi.first.math.VecBuilder;
import edu.wpi.first.math.estimator.SwerveDrivePoseEstimator;
import edu.wpi.first.math.numbers.N1;
import edu.wpi.first.math.numbers.N3;
import edu.wpi.first.wpilibj2.command.SubsystemBase;

public class VisionSubsystem extends SubsystemBase {
  private final Raze frontRaze = new Raze("raze-front");
  private final PoseSignal frontPose = frontRaze.pipeline("apriltag").pose();
  private final SwerveDrivePoseEstimator estimator;

  public VisionSubsystem(SwerveDrivePoseEstimator estimator) {
    this.estimator = estimator;
  }

  @Override
  public void periodic() {
    if (!frontPose.refresh().isFresh(0.15)) return;
    frontPose.getValue().ifPresent(this::fuseEstimate);
  }

  private void fuseEstimate(PoseEstimate est) {
    if (est.tagCount() == 0) return;
    if (est.tagCount() == 1 && (est.ambiguity() > 0.20 || est.avgTagDistMeters() > 3.5)) return;

    double xyStd = est.tagCount() >= 2
        ? 0.08 * Math.pow(est.avgTagDistMeters(), 1.5)
        : 0.45 * Math.pow(est.avgTagDistMeters(), 2.0);
    double thetaStd = est.tagCount() >= 2 ? 0.15 : 999.0; // Trust gyro on single tag

    Matrix<N3, N1> stdDevs = VecBuilder.fill(xyStd, xyStd, thetaStd);
    estimator.addVisionMeasurement(
        PDGeometry.toPose2d(est.pose()),
        PDGeometry.toFpgaTimestamp(est),
        stdDevs);
  }
}`},{lang:`cpp`,label:`C++20`,code:`#include <pdlib/pdlib.hpp>
#include <pdlib/wpilib_geom.hpp>
#include <frc/estimator/SwerveDrivePoseEstimator.h>

void VisionSubsystem::Periodic() {
  if (!m_frontPose.refresh().is_fresh(150_ms)) return;
  auto est = m_frontPose.value();
  if (!est || est->tag_count == 0) return;
  if (est->tag_count == 1 && (est->ambiguity > 0.20 || est->avg_tag_dist_m > 3.5)) return;

  double d = est->avg_tag_dist_m;
  double xy = (est->tag_count >= 2) ? 0.08 * std::pow(d, 1.5) : 0.45 * d * d;
  double th = (est->tag_count >= 2) ? 0.15 : 999.0;

  m_estimator.AddVisionMeasurement(
      pdlib::wpilib::to_pose2d(est->pose),
      pdlib::wpilib::to_timestamp(*est),
      {xy, xy, th});
}`},{lang:`python`,label:`Python`,code:`import pdlib
import pdlib_wpilib

class VisionSubsystem:
    def __init__(self, estimator):
        self.raze = pdlib.Raze("raze-front")
        self.pose_sig = self.raze.pipeline("apriltag").pose()
        self.estimator = estimator

    def periodic(self):
        if not self.pose_sig.refresh().is_fresh(0.15):
            return
        est = self.pose_sig.value
        if est is None or est.tag_count == 0:
            return
        if est.tag_count == 1 and (est.ambiguity > 0.20 or est.avg_tag_dist_m > 3.5):
            return

        d = est.avg_tag_dist_m
        xy = 0.08 * (d ** 1.5) if est.tag_count >= 2 else 0.45 * (d ** 2)
        th = 0.15 if est.tag_count >= 2 else 999.0
        self.estimator.addVisionMeasurement(
            pdlib_wpilib.to_pose2d(est.pose),
            est.fpga_timestamp_sec,
            (xy, xy, th),
        )`}]}}]},{id:`pdlib-cookbook-multicam`,section:`pdlib`,title:`Cookbook: Multi-Camera (2–4 Raze) Fleet Fusion`,lead:`Fuse 2–4 Raze cameras cleanly in one loop with distance-scaled covariance, gyro-rate gating, and zero duplicate frame ingestion.`,keywords:[`multi-camera`,`fleet`,`4 cameras`,`swerve`,`std devs`,`covariance`,`sequence`,`dedup`],sections:[{id:`multicam-pattern`,heading:`Deduplicated Multi-Camera Fusion Loop`,html:`<p>Track each camera's last consumed <code>sequence()</code> number so you never feed the same vision frame twice during a 50–250 Hz robot loop, and reject estimates when drivetrain angular velocity exceeds <code>4.0 rad/s</code>:</p>`,code:{title:`4-Camera Raze Fleet Subsystem (Java)`,tabs:[{lang:`java`,label:`Java`,code:`public class MultiCamVision extends SubsystemBase {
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
}`}]}}]},{id:`pdlib-cookbook-gamepiece`,section:`pdlib`,title:"Cookbook: Game-Piece Tracking via `PortSignal`",lead:`Consume custom Daedalus pipeline outputs (piece_tx_deg, piece_area, piece_locked) to drive an automated intake-assist command.`,keywords:[`game piece`,`intake`,`portsignal`,`custom output`,`tracking`,`aim`,`command`],sections:[{id:`gamepiece-intake-cmd`,heading:`Auto-Chase Game Piece Command`,html:`<p>Pair Recipe 2 (<code>intake-gamepiece</code>) on an intake-facing Raze with a WPILib Command that rotates and drives toward the closest game piece while the driver holds a button:</p>`,code:{title:`Intake Chase Command (Java)`,tabs:[{lang:`java`,label:`Java`,code:`public class ChaseGamePieceCommand extends Command {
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
}`}]}}]},{id:`pdlib-cookbook-autoalign`,section:`pdlib`,title:`Cookbook: Auto-Align & Drive-to-Pose Commands`,lead:`Combine fused field pose with profiled holonomic controllers to snap smoothly onto scoring stations and coral/speaker targets.`,keywords:[`auto-align`,`drive to pose`,`holonomic`,`profiled pid`,`scoring`,`alliance`],sections:[{id:`autoalign-code`,heading:`Profiled Holonomic Alignment to Scoring Pose`,html:`<p>Because PDLib feeds pure WPILib Blue-origin FLU poses directly into <code>SwerveDrivePoseEstimator</code>, your auto-align command works seamlessly even if the AprilTag momentarily leaves the camera FOV during the final 15 cm of approach:</p>`,code:{title:`Drive-to-Scoring-Pose Command (Java)`,tabs:[{lang:`java`,label:`Java`,code:`public Command alignToPose(Supplier<Pose2d> targetSupplier) {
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
}`}]}}]},{id:`pdlib-cookbook-imu-telemetry`,section:`pdlib`,title:`Cookbook: On-Board IMU & Hardware Telemetry`,lead:`Read Raze's integrated 6-axis IMU quaternion, supply bus voltage, power watts, and thermal sensors directly from robot code.`,keywords:[`imu`,`telemetry`,`voltage`,`thermal`,`power`,`lemnos.power`,`lemnos.thermal`,`ImuSignal`,`ScalarSignal`],sections:[{id:`imu-telemetry-code`,heading:`Monitoring IMU Heading, Supply Voltage & Temperature`,html:`<p>Every Raze streams hardware vitals through Lemnos. Reading <code>lemnos.power</code> and <code>lemnos.thermal</code> in robot code lets you raise pit alerts on Elastic before a loose power crimp causes a brownout mid-match:</p>`,code:{title:`Reading IMU & Board Vitals (Java & Python)`,tabs:[{lang:`java`,label:`Java`,code:`ImuSignal imu = frontRaze.imu().signal();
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
    print(f"yaw={imu.value.yaw_rad:.3f} rad, supply={volts.as_double(0.0):.2f} V")`}]}}]},{id:`pdlib-cookbook-leds`,section:`pdlib`,title:"Cookbook: Controlling the 16-LED Ring (`LedRing`)",lead:`Drive Raze's 16-LED ring directly from robot state (alliance color, target lock, piece intaked, endgame strobe) via Lemnos priority layers.`,keywords:[`led`,`ledring`,`ring`,`alliance`,`status`,`pattern`,`solid`,`rainbow`,`flash`],sections:[{id:`led-state-machine`,heading:`Robot-State LED Feedback Machine`,html:`<p>PDLib <code>LedRing</code> commands target Lemnos's application layer — so critical hardware fault/boot alerts remain protected while your robot code has full creative control during matches:</p>`,code:{title:`Match Feedback LEDs (Java & C++20)`,tabs:[{lang:`java`,label:`Java`,code:`LedRing ring = frontRaze.leds();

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
}`}]}}]},{id:`pdlib-cookbook-batched-sim`,section:`pdlib`,title:`Cookbook: 200 Hz Batched Loops & Unit Simulation`,lead:"Zero-jitter 200 Hz odometry-synchronized signal refresh with `refreshAll` and deterministic CI unit testing via `useSimulated()`.",keywords:[`200 hz`,`batched`,`refreshAll`,`simulation`,`unit test`,`junit`,`useSimulated`,`deterministic`],sections:[{id:`batched-and-sim`,heading:`200 Hz Batched Refresh & Deterministic Unit Tests`,html:`<p>When running a high-rate swerve odometry thread at 200–250 Hz, batch all signals through <code>PDLib.refreshAll(...)</code> so every camera and IMU sample is snapshotted in a single lock-free call. In JUnit / pytest / cargo tests, switch PDLib into in-memory simulation mode with <code>PDLib.useSimulated()</code> to inject deterministic poses and staleness faults without physical hardware:</p>`,code:{title:`Deterministic JUnit 5 Vision Test (Java)`,tabs:[{lang:`java`,label:`Java (JUnit 5)`,code:`import ca.pd.lib.*;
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
  <text x="46" y="75" class="svg-mono" fill="var(--info)">Global-Shutter Optical Sensor</text>
  <text x="46" y="92" class="svg-tiny">1280×800 up to 120 FPS · Zero rolling</text>
  <text x="46" y="105" class="svg-tiny">shutter distortion on fast swerve spins</text>

  <rect x="34" y="122" width="218" height="58" rx="2" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="46" y="143" class="svg-mono" fill="var(--ok)">Integrated 6-Axis IMU + 3-Axis Mag</text>
  <text x="46" y="160" class="svg-tiny">High-rate gyro/accel + magnetometer</text>
  <text x="46" y="173" class="svg-tiny">On-board orientation → 6-DOF heading</text>

  <rect x="34" y="190" width="218" height="68" rx="2" fill="var(--surface-1)" stroke="var(--warn)" />
  <text x="46" y="211" class="svg-mono" fill="var(--warn)">Wide DC Power + Telemetry</text>
  <text x="46" y="228" class="svg-tiny">5 V – 24 V DC robot input (12 V nom.)</text>
  <text x="46" y="242" class="svg-tiny">Built-in voltage, current &amp; watt sensing</text>

  <!-- Right: I/O & Ring -->
  <rect x="568" y="54" width="218" height="58" rx="2" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="580" y="75" class="svg-mono" fill="var(--accent-text)">16-LED Addressable RGBW Ring</text>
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
  <text x="312" y="240" class="svg-tiny">Direct chassis heat coupling · rigid</text>
  <text x="312" y="252" class="svg-tiny">mounting prevents extrinsic drift</text>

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
</svg>`},f=[{id:`raze`,label:`Prometheus Raze (Bare-Metal ARM64 NEON)`,shortLabel:`Raze`,badge:`Verified · Bare-Metal Hardware`,hostInfo:`Prometheus Raze (quad-core 64-bit ARM64 NEON, HeliOS) · Eidos e175f00a vs NAPA v0.6.2 (a9311ea) on identical 4-tag synthetic PGM frames · 100.0% (4.0/4) recall across all resolutions`,statusNote:`100% verified bare-metal Prometheus Raze measurements reporting AVG & P99 frame latencies (never cherry-picked minimums), CPU %, and Peak RSS (VmHWM). Every resolution achieves 100.0% (4.00/4) tag recall on both Eidos and NAPA.`,highlights:[{resolution:`320 × 240 (QVGA · 1T)`,speedup:`1.68× vs NAPA-22 · 2.28× vs NAPA-16`,engines:[{label:`Eidos Tracked`,fpsText:`5,464.9 FPS (0.18 ms)`,pct:100,variant:`primary`},{label:`Eidos Full`,fpsText:`3,922.2 FPS (0.25 ms)`,pct:71.8,variant:`primary`},{label:`NAPA v0.6.2 px=22`,fpsText:`3,254.8 FPS (0.31 ms)`,pct:59.6,variant:`napa`},{label:`NAPA v0.6.2 px=16`,fpsText:`2,392.3 FPS (0.42 ms)`,pct:43.8,variant:`opencv`}]},{resolution:`1280 × 800 (Raze Native · 1T)`,speedup:`1.19× vs NAPA-22 · 2.89× vs NAPA-16`,engines:[{label:`Eidos Full`,fpsText:`1,439.6 FPS (0.69 ms)`,pct:100,variant:`primary`},{label:`Eidos + 6-DOF Pose`,fpsText:`1,201.5 FPS (0.83 ms)`,pct:83.5,variant:`primary`},{label:`NAPA v0.6.2 px=22`,fpsText:`1,210.4 FPS (0.83 ms)`,pct:84.1,variant:`napa`},{label:`NAPA v0.6.2 px=16`,fpsText:`497.4 FPS (2.01 ms)`,pct:34.6,variant:`opencv`}]},{resolution:`1920 × 1080 (1080p · 1T)`,speedup:`1.19× vs NAPA-22 · 3.14× vs NAPA-16`,engines:[{label:`Eidos Full`,fpsText:`962.3 FPS (1.04 ms)`,pct:100,variant:`primary`},{label:`Eidos + 6-DOF Pose`,fpsText:`863.6 FPS (1.16 ms)`,pct:89.7,variant:`primary`},{label:`NAPA v0.6.2 px=22`,fpsText:`811.2 FPS (1.23 ms)`,pct:84.3,variant:`napa`},{label:`NAPA v0.6.2 px=16`,fpsText:`306.1 FPS (3.27 ms)`,pct:31.8,variant:`opencv`}]},{resolution:`3840 × 2160 (4K UHD · 1T)`,speedup:`1.21× vs NAPA-22 · 3.20× vs NAPA-16`,engines:[{label:`Eidos Full (1T)`,fpsText:`362.6 FPS (2.76 ms)`,pct:100,variant:`primary`},{label:`Eidos + Pose (1T)`,fpsText:`317.4 FPS (3.15 ms)`,pct:87.5,variant:`primary`},{label:`NAPA v0.6.2 px=22`,fpsText:`300.4 FPS (3.33 ms)`,pct:82.8,variant:`napa`},{label:`NAPA v0.6.2 px=16`,fpsText:`113.3 FPS (8.82 ms)`,pct:31.2,variant:`opencv`}]},{resolution:`3840 × 2160 (4K UHD · 4T)`,speedup:`1.63× vs NAPA-22 · 3.07× vs NAPA-16`,engines:[{label:`Eidos Full (4T)`,fpsText:`525.1 FPS (1.90 ms)`,pct:100,variant:`primary`},{label:`NAPA v0.6.2 px=22`,fpsText:`323.1 FPS (3.09 ms)`,pct:61.5,variant:`napa`},{label:`NAPA v0.6.2 px=16`,fpsText:`171.1 FPS (5.84 ms)`,pct:32.6,variant:`opencv`}]}],apriltagRows:[{resolution:`320 × 240 (1T)`,eidosFull:`0.25 / 0.28 ms (3,922.2)`,eidosTracked:`0.18 / 0.20 ms (5,464.9)`,napa:`px=22: 0.31 / 0.44 ms (3,254.8) · px=16: 0.42 / 0.53 ms (2,392.3)`,opencv:`—`,speedup:`1.68× / 2.28×`,peakRss:`7.4 vs 3.1 MiB`},{resolution:`640 × 480 (1T)`,eidosFull:`0.37 / 0.39 ms (2,734.9)`,eidosTracked:`0.38 / 0.41 ms (2,649.6)`,napa:`px=22: 0.50 / 0.61 ms (2,017.2) · px=16: 0.77 / 0.89 ms (1,299.9)`,opencv:`—`,speedup:`1.36× / 2.10×`,peakRss:`21.9 vs 10.4 MiB`},{resolution:`1280 × 800 (1T)`,eidosFull:`0.69 / 0.73 ms (1,439.6)`,eidosTracked:`0.74 / 0.81 ms (1,360.3)`,napa:`px=22: 0.83 / 1.00 ms (1,210.4) · px=16: 2.01 / 2.16 ms (497.4)`,opencv:`—`,speedup:`1.19× / 2.89×`,peakRss:`65.6 vs 32.4 MiB`},{resolution:`1920 × 1080 (1T)`,eidosFull:`1.04 / 1.08 ms (962.3)`,eidosTracked:`1.06 / 1.21 ms (946.6)`,napa:`px=22: 1.23 / 1.36 ms (811.2) · px=16: 3.27 / 3.39 ms (306.1)`,opencv:`—`,speedup:`1.19× / 3.14×`,peakRss:`129.7 vs 64.8 MiB`},{resolution:`3840 × 2160 (1T)`,eidosFull:`2.76 / 2.84 ms (362.6)`,eidosTracked:`3.01 / 3.21 ms (332.7)`,napa:`px=22: 3.33 / 3.50 ms (300.4) · px=16: 8.82 / 9.16 ms (113.3)`,opencv:`—`,speedup:`1.21× / 3.20×`,peakRss:`256.6 vs 98.2 MiB`},{resolution:`3840 × 2160 (4T)`,eidosFull:`1.90 / 2.46 ms (525.1 · 310% CPU)`,eidosTracked:`3.03 / 3.49 ms (330.1)`,napa:`px=22: 3.09 / 3.44 ms (323.1 · 239% CPU) · px=16: 5.84 / 6.16 ms (171.1)`,opencv:`—`,speedup:`1.63× / 3.07×`,peakRss:`259.2 vs 98.9 MiB`}],workloadRows:[{workload:`Tracked + 6-DOF IPPE Pose (1T)`,resolution:`320 × 240`,eidos:`0.29 / 0.31 ms (3,485.8 FPS)`,napa:`— (2D quad only)`,opencv:`—`,notes:`100% pose lock · 7.5 MiB RSS`},{workload:`Tracked + 6-DOF IPPE Pose (1T)`,resolution:`640 × 480`,eidos:`0.48 / 0.52 ms (2,094.7 FPS)`,napa:`— (2D quad only)`,opencv:`—`,notes:`100% pose lock · 22.1 MiB RSS`},{workload:`Tracked + 6-DOF IPPE Pose (1T)`,resolution:`1280 × 800`,eidos:`0.83 / 0.91 ms (1,201.5 FPS)`,napa:`— (2D quad only)`,opencv:`—`,notes:`100% pose lock · 10× headroom over 120 FPS sensor`},{workload:`Tracked + 6-DOF IPPE Pose (1T)`,resolution:`1920 × 1080`,eidos:`1.16 / 1.30 ms (863.6 FPS)`,napa:`— (2D quad only)`,opencv:`—`,notes:`100% pose lock · 130.4 MiB RSS`},{workload:`Tracked + 6-DOF IPPE Pose (1T)`,resolution:`3840 × 2160 (4K)`,eidos:`3.15 / 3.43 ms (317.4 FPS)`,napa:`— (2D quad only)`,opencv:`—`,notes:`100% pose lock on 4K ARM64 NEON`},{workload:`Stereo BM (64 disp, b=9 · 1T)`,resolution:`320 × 240`,eidos:`6.12 / 6.14 ms (163.3 FPS)`,napa:`N/A`,opencv:`—`,notes:`73% valid disparity · 3.2 MiB active RSS`},{workload:`Stereo SGBM (64 disp, b=5 · 1T)`,resolution:`320 × 240`,eidos:`15.61 / 15.70 ms (64.1 FPS)`,napa:`N/A`,opencv:`—`,notes:`79% valid disparity · 3.4 MiB active RSS`},{workload:`Stereo BM (64 disp, b=9 · 1T)`,resolution:`640 × 360`,eidos:`21.12 / 21.23 ms (47.4 FPS)`,napa:`N/A`,opencv:`—`,notes:`85% valid disparity · 4.9 MiB active RSS`},{workload:`Stereo SGBM (64 disp, b=5 · 1T)`,resolution:`640 × 360`,eidos:`52.46 / 52.62 ms (19.1 FPS)`,napa:`N/A`,opencv:`—`,notes:`88% valid disparity · 4.9 MiB active RSS`},{workload:`Live 3D Mapping (SLAM · 1T)`,resolution:`640 × 400`,eidos:`2.35 / 2.86 ms (425.8 FPS)`,napa:`N/A`,opencv:`—`,notes:`94% tracking lock · 24.3 MiB active RSS`},{workload:`Live 3D Mapping (SLAM · 1T)`,resolution:`640 × 480`,eidos:`2.54 / 4.04 ms (393.5 FPS)`,napa:`N/A`,opencv:`—`,notes:`94% tracking lock · 28.2 MiB active RSS`},{workload:`eidos-ml MobileNetV1 INT8 (1T)`,resolution:`128 × 128`,eidos:`14.3 ms (70.0 FPS)`,napa:`N/A`,opencv:`—`,notes:`mobilenet_v1_0.25_128_quant.tflite (486 KiB) · 0 warm allocs`}]},{id:`x86-ref`,label:`x86_64 Workstation Reference (Ryzen 9 5900XT)`,shortLabel:`x86_64 Reference`,badge:`Verified · 3-Way 1T Comparison`,hostInfo:`x86_64 Linux · AMD Ryzen 9 5900XT 16-Core · 1T pinned 3-way comparison (Eidos vs NAPA v0.6.2 a9311ea vs OpenCV 4.13.0) on identical 4-tag frames (100% 4.0/4 recall)`,statusNote:`Verified 3-way apples-to-apples comparison on identical exported frames across Eidos, NAPA v0.6.2 (px=22 and px=16), and OpenCV 4.13.0. All latencies report AVG / P99 ms.`,highlights:[{resolution:`320 × 240 (QVGA · 1T)`,speedup:`1.33× vs NAPA-22 · 1.82× vs NAPA-16 · 19.7× vs OpenCV`,engines:[{label:`Eidos Tracked`,fpsText:`9,991.7 FPS (0.10 ms)`,pct:100,variant:`primary`},{label:`NAPA v0.6.2 px=22`,fpsText:`7,516.6 FPS (0.13 ms)`,pct:75.2,variant:`napa`},{label:`NAPA v0.6.2 px=16`,fpsText:`5,499.5 FPS (0.18 ms)`,pct:55,variant:`napa`},{label:`OpenCV 4.13`,fpsText:`508.1 FPS (1.97 ms)`,pct:5.1,variant:`opencv`}]},{resolution:`1280 × 800 (Raze Native · 1T)`,speedup:`1.26× Full vs NAPA-22 · 2.56× vs NAPA-16 · 18.8× vs OpenCV`,engines:[{label:`Eidos Full`,fpsText:`2,860.1 FPS (0.35 ms)`,pct:100,variant:`primary`},{label:`Eidos Tracked`,fpsText:`2,467.5 FPS (0.41 ms)`,pct:86.3,variant:`primary`},{label:`NAPA v0.6.2 px=22`,fpsText:`2,276.2 FPS (0.44 ms)`,pct:79.6,variant:`napa`},{label:`OpenCV 4.13`,fpsText:`152.0 FPS (6.58 ms)`,pct:5.3,variant:`opencv`}]},{resolution:`1920 × 1080 (1080p · 1T)`,speedup:`1.11× Full vs NAPA-22 · 2.62× vs NAPA-16 · 19.3× vs OpenCV`,engines:[{label:`Eidos Full`,fpsText:`1,791.9 FPS (0.56 ms)`,pct:100,variant:`primary`},{label:`Eidos Tracked`,fpsText:`1,629.1 FPS (0.61 ms)`,pct:90.9,variant:`primary`},{label:`NAPA v0.6.2 px=22`,fpsText:`1,619.2 FPS (0.62 ms)`,pct:90.4,variant:`napa`},{label:`OpenCV 4.13`,fpsText:`93.0 FPS (10.75 ms)`,pct:5.2,variant:`opencv`}]},{resolution:`3840 × 2160 (4K UHD · 1T)`,speedup:`1.29× vs NAPA-22 · 3.35× vs NAPA-16 · 32.9× vs OpenCV`,engines:[{label:`Eidos Tracked`,fpsText:`941.5 FPS (1.06 ms)`,pct:100,variant:`primary`},{label:`Eidos Full`,fpsText:`804.7 FPS (1.24 ms)`,pct:85.5,variant:`primary`},{label:`NAPA v0.6.2 px=22`,fpsText:`730.2 FPS (1.37 ms)`,pct:77.6,variant:`napa`},{label:`OpenCV 4.13`,fpsText:`28.6 FPS (34.98 ms)`,pct:3,variant:`opencv`}]}],apriltagRows:[{resolution:`320 × 240 (1T)`,eidosFull:`0.13 / 0.19 ms (7,620.2)`,eidosTracked:`0.10 / 0.13 ms (9,991.7)`,napa:`px=22: 0.13 / 0.20 ms (7,516.6) · px=16: 0.18 / 0.28 ms (5,499.5)`,opencv:`1.97 / 2.14 ms (508.1)`,speedup:`1.33× NAPA-22 · 19.7× OpenCV`,peakRss:`9.6 vs 193.9 MiB`},{resolution:`640 × 480 (1T)`,eidosFull:`0.19 / 0.26 ms (5,330.3)`,eidosTracked:`0.21 / 0.29 ms (4,785.3)`,napa:`px=22: 0.24 / 0.36 ms (4,249.7) · px=16: 0.38 / 0.58 ms (2,606.6)`,opencv:`4.23 / 4.68 ms (236.7)`,speedup:`1.25× NAPA-22 · 22.5× OpenCV`,peakRss:`27.4 vs 204.3 MiB`},{resolution:`1280 × 800 (1T)`,eidosFull:`0.35 / 0.42 ms (2,860.1)`,eidosTracked:`0.41 / 0.57 ms (2,467.5)`,napa:`px=22: 0.44 / 0.62 ms (2,276.2) · px=16: 0.90 / 1.33 ms (1,116.1)`,opencv:`6.58 / 7.13 ms (152.0)`,speedup:`1.26× NAPA-22 · 18.8× OpenCV`,peakRss:`71.7 vs 235.6 MiB`},{resolution:`1920 × 1080 (1T)`,eidosFull:`0.56 / 0.84 ms (1,791.9)`,eidosTracked:`0.61 / 0.98 ms (1,629.1)`,napa:`px=22: 0.62 / 0.84 ms (1,619.2) · px=16: 1.46 / 1.93 ms (684.1)`,opencv:`10.75 / 12.45 ms (93.0)`,speedup:`1.11× NAPA-22 · 19.3× OpenCV`,peakRss:`135.8 vs 267.4 MiB`},{resolution:`3840 × 2160 (1T)`,eidosFull:`1.24 / 1.88 ms (804.7)`,eidosTracked:`1.06 / 1.59 ms (941.5)`,napa:`px=22: 1.37 / 1.66 ms (730.2) · px=16: 3.56 / 4.43 ms (281.0)`,opencv:`34.98 / 38.24 ms (28.6)`,speedup:`1.29× NAPA-22 · 32.9× OpenCV`,peakRss:`201.7 vs 316.8 MiB`}],workloadRows:[{workload:`Tracked + 6-DOF IPPE Pose`,resolution:`1280 × 800`,eidos:`0.46 / 0.67 ms (2,164 FPS)`,napa:`— (2D quad only)`,opencv:`6.69 ms (149.5 FPS)`,notes:`100% pose lock · 14.5× faster than OpenCV`},{workload:`Tracked + 6-DOF IPPE Pose`,resolution:`3840 × 2160 (4K)`,eidos:`1.23 / 1.95 ms (812.8 FPS)`,napa:`— (2D quad only)`,opencv:`36.72 ms (27.2 FPS)`,notes:`100% pose lock · 29.9× faster than OpenCV`},{workload:`Stereo SGBM (64 disp, b=5)`,resolution:`320 × 240`,eidos:`7.14 / 8.30 ms (140.1 FPS)`,napa:`N/A (AprilTag only)`,opencv:`7.61 ms (131.4 FPS)`,notes:`79% valid disparity · 13.8 MiB RSS`},{workload:`Stereo SGBM (64 disp, b=5)`,resolution:`640 × 480`,eidos:`33.03 / 38.18 ms (30.3 FPS)`,napa:`N/A (AprilTag only)`,opencv:`34.54 ms (28.9 FPS)`,notes:`88% valid disparity · 14.0 MiB RSS`},{workload:`Live 3D Mapping (SLAM)`,resolution:`640 × 400`,eidos:`1.47 / 1.80 ms (682.6 FPS)`,napa:`N/A`,opencv:`—`,notes:`28.7 MiB steady RSS`},{workload:`Live 3D Mapping (SLAM)`,resolution:`640 × 480`,eidos:`1.47 / 1.97 ms (678.5 FPS)`,napa:`N/A`,opencv:`—`,notes:`33.2 MiB steady RSS`}]}];function p(e){return`<div class="pd-widget-host" data-widget="${e}"></div>`}function m(e){let t=[];return e.querySelectorAll(`[data-widget]`).forEach(e=>{let n=e.dataset.widget;n===`led-rings-showcase`?t.push(b(e)):n===`cv-filters-demo`?w(e):n===`cv-color-morph-demo`?k(e):n===`benchmarks-switcher`&&j(e)}),()=>{for(let e of t)e()}}var h=(e,t)=>[Math.round(Math.max(0,Math.min(255,e[0]*t))),Math.round(Math.max(0,Math.min(255,e[1]*t))),Math.round(Math.max(0,Math.min(255,e[2]*t)))],g=(e,t,n)=>[Math.round(e[0]+(t[0]-e[0])*n),Math.round(e[1]+(t[1]-e[1])*n),Math.round(e[2]+(t[2]-e[2])*n)],_=[255,224,178],v=[{id:`idle`,label:`idle`,desc:`Off — ready or yielded to app/LED Studio`,render:()=>[22,26,34]},{id:`waiting`,label:`waiting`,desc:`Warm white slow breath (awaiting host / flash)`,render:e=>h(_,.14+.72*(.5+.5*Math.sin(e*2.2)))},{id:`connected`,label:`connected`,desc:`Warm white smooth fade-up (host session active)`,render:e=>{let t=e*.45%1;return h(_,.25+.7*(t<.55?t/.55:1-(t-.55)*.35))}},{id:`receiving`,label:`receiving`,desc:`Blue blink (streaming image over USB/Orion)`,render:e=>Math.floor(e*3.5)%2==0?[59,130,246]:[18,36,72]},{id:`writing`,label:`writing`,desc:`Green progress bar filling over dim green`,render:(e,t,n)=>t<Math.floor(e*.35%1*(n+1))?[16,215,130]:[12,54,38]},{id:`verifying`,label:`verifying`,desc:`Yellow chase (SHA-256 block verification)`,render:(e,t,n)=>{let r=(Math.floor(e*14)%n-t+n)%n;return r===0?[250,204,21]:r<4?h([250,204,21],1-r*.24):[45,38,14]}},{id:`backing_up`,label:`backing_up`,desc:`Teal progress bar (/data backup snapshot)`,render:(e,t,n)=>t<Math.floor(e*.32%1*(n+1))?[20,184,166]:[14,48,48]},{id:`erasing`,label:`erasing`,desc:`Amber comet (clearing partition / slot)`,render:(e,t,n)=>{let r=(Math.floor(e*12)%n-t+n)%n;return r<5?h([245,158,11],(1-r/5)**1.4):[34,24,14]}},{id:`done`,label:`done`,desc:`Solid green (held 5 s on completion)`,render:()=>[16,195,125]},{id:`locate`,label:`locate`,desc:`Fast white 250 ms blink (physical board find)`,render:e=>Math.floor(e*4)%2==0?[255,255,255]:[26,30,38]},{id:`link_lost`,label:`link_lost`,desc:`Red slow breath (Orion/host link dropped)`,render:e=>h([229,72,77],.12+.85*(.5+.5*Math.sin(e*2.5)))},{id:`failed`,label:`failed`,desc:`Fast red 250 ms blink (general fault)`,render:e=>Math.floor(e*4)%2==0?[239,68,68]:[40,16,18]},{id:`write_failed`,label:`write_failed`,desc:`Red stuck bar (eMMC/storage write fault)`,render:(e,t,n)=>t<Math.floor(n*.62)?[229,57,53]:[48,16,18]},{id:`verify_mismatch`,label:`verify_mismatch`,desc:`Red / violet cross-fade (digest mismatch)`,render:e=>g([239,68,68],[168,85,247],.5+.5*Math.sin(e*3.8))},{id:`image_refused`,label:`image_refused`,desc:`Solid orange (untrusted signature or wrong board)`,render:()=>[249,115,22]}];function y(e){let t=``;for(let e=0;e<16;e++){let n=-Math.PI/2+e/16*Math.PI*2,r=(42+Math.cos(n)*31).toFixed(2),i=(42+Math.sin(n)*31).toFixed(2);t+=`<circle class="led-px" data-led-i="${e}" cx="${r}" cy="${i}" r="3.8" fill="#1e2430" />`}return`<svg class="led-ring-svg" viewBox="0 0 84 84" data-led-ring="${e}" aria-hidden="true">
    <circle cx="42" cy="42" r="37" fill="#0b0e13" stroke="var(--border)" stroke-width="1.2" />
    <circle cx="42" cy="42" r="22" fill="var(--inset)" stroke="var(--hairline)" stroke-width="1" />
    <circle cx="42" cy="42" r="9" fill="#0a0c10" stroke="var(--border)" stroke-width="1" />
    ${t}
  </svg>`}function b(e){e.innerHTML=`
    <div class="led-grid" data-led-showcase>
      ${v.map(e=>`
        <div class="led-card" data-led-state="${e.id}">
          ${y(e.id)}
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
    </div>`;let t=new Map;for(let n of v){let r=e.querySelector(`[data-led-ring="${n.id}"]`);r&&t.set(n.id,Array.from(r.querySelectorAll(`.led-px`)))}let n=0,r=0,i=performance.now(),a=e=>{if(n=requestAnimationFrame(a),e-r<40)return;r=e;let o=(e-i)/1e3;for(let e of v){let n=t.get(e.id);if(n)for(let t=0;t<n.length;t++){let[r,i,a]=e.render(o,t,n.length),s=`rgb(${r},${i},${a})`;n[t].setAttribute(`fill`,s)}}};return n=requestAnimationFrame(a),()=>cancelAnimationFrame(n)}var x=[{id:`raw`,label:`Raw Frame`,node:`styx.source`,us:0,paramLabel:`Sensor Noise`,min:0,max:32,def:14,explain:`Synthetic 1280×800 global-shutter preview featuring an AprilTag 36h11 fiducial, orange game piece, and slight barrel lens distortion + sensor noise.`},{id:`gaussian`,label:`Gaussian Blur`,node:`eidos:filter.gaussian`,us:180,paramLabel:`Kernel Radius`,min:1,max:4,def:2,explain:`Separable 2D Gaussian smoothing suppresses high-frequency sensor grain before edge or threshold stages without shifting tag centers.`},{id:`median`,label:`Median Denoise`,node:`eidos:filter.median`,us:340,paramLabel:`Window Size`,min:1,max:2,def:1,explain:`Non-linear rank filter eliminates salt-and-pepper hot pixels while keeping sharp fiducial edges crisp.`},{id:`sobel`,label:`Sobel Gradient`,node:`eidos:filter.sobel`,us:220,paramLabel:`Gain`,min:1,max:4,def:2,explain:`Computes directional X/Y intensity derivatives |∇I| to highlight high-contrast tag borders and field geometry.`},{id:`canny`,label:`Canny Edges`,node:`eidos:filter.canny`,us:390,paramLabel:`Threshold`,min:30,max:140,def:75,explain:`Non-maximum suppression + hysteresis extracts clean 1-pixel binary contours ready for quad or shape detection.`},{id:`pyramid`,label:`Pyramid Downscale`,node:`eidos:filter.pyramid_down`,us:95,paramLabel:`Decimation`,min:2,max:6,def:3,explain:`2×–4× area decimation slashes downstream CPU time by 4×–16× while preserving large fiducial quads.`},{id:`undistort`,label:`Undistort`,node:`eidos:calib.undistort`,us:410,paramLabel:`k1 Correction`,min:10,max:45,def:28,explain:`Applies intrinsic radial/tangential calibration (k1, k2, p1, p2) to straighten curved wide-angle barrel edges back into true straight lines.`}];function S(e,t,n,r){let i=document.createElement(`canvas`);i.width=e,i.height=t;let a=i.getContext(`2d`);a.fillStyle=`#1c222d`,a.fillRect(0,0,e,t),a.strokeStyle=`#334155`,a.lineWidth=2;for(let n=20;n<e;n+=40)a.beginPath(),a.moveTo(n,0),a.lineTo(n,t),a.stroke();a.strokeStyle=`#e5484d`,a.lineWidth=4,a.beginPath(),a.moveTo(0,t-22),a.lineTo(e,t-22),a.stroke(),a.fillStyle=`#f8fafc`,a.fillRect(28,26,112,112),a.fillStyle=`#090b0f`,a.fillRect(36,34,96,96);let o=[[1,0,1,1,0,1],[0,1,1,0,1,0],[1,1,0,1,1,0],[0,0,1,0,0,1],[1,0,1,1,0,1],[0,1,0,1,1,0]];a.fillStyle=`#f8fafc`;for(let e=0;e<6;e++)for(let t=0;t<6;t++)o[e][t]&&a.fillRect(36+(t+1)*12,34+(e+1)*12,12,12);a.beginPath(),a.arc(212,96,34,0,Math.PI*2),a.fillStyle=`#f97316`,a.fill(),a.beginPath(),a.arc(212,96,17,0,Math.PI*2),a.fillStyle=`#1c222d`,a.fill();let s=a.getImageData(0,0,e,t),c=new ImageData(e,t),l=e/2,u=t/2,d=l*l+u*u,f=1337,p=()=>(f=f*1664525+0x3c6ef35f>>>0,(f&65535)/65535);for(let i=0;i<t;i++)for(let a=0;a<e;a++){let o=a-l,f=i-u,m=1+r*((o*o+f*f)/d),h=Math.round(l+o*m),g=Math.round(u+f*m),_=(i*e+a)*4;if(h>=0&&h<e&&g>=0&&g<t){let t=(g*e+h)*4,r=(p()-.5)*2*n,i=p()>.994?140:p()<.005?-140:0;c.data[_]=Math.max(0,Math.min(255,s.data[t]+r+i)),c.data[_+1]=Math.max(0,Math.min(255,s.data[t+1]+r+i)),c.data[_+2]=Math.max(0,Math.min(255,s.data[t+2]+r+i)),c.data[_+3]=255}else c.data[_]=10,c.data[_+1]=13,c.data[_+2]=18,c.data[_+3]=255}return c}function C(e,t,n){let{width:r,height:i,data:a}=e,o=new ImageData(r,i),s=o.data;if(t===`raw`)return s.set(a),o;if(t===`gaussian`){let e=Math.max(1,Math.min(4,Math.round(n))),t=new Uint8ClampedArray(a.length);for(let n=0;n<i;n++)for(let i=0;i<r;i++){let o=0,s=0,c=0,l=0;for(let t=-e;t<=e;t++){let u=Math.max(0,Math.min(r-1,i+t)),d=e+1-Math.abs(t),f=(n*r+u)*4;o+=a[f]*d,s+=a[f+1]*d,c+=a[f+2]*d,l+=d}let u=(n*r+i)*4;t[u]=o/l,t[u+1]=s/l,t[u+2]=c/l,t[u+3]=255}for(let n=0;n<i;n++)for(let a=0;a<r;a++){let o=0,c=0,l=0,u=0;for(let s=-e;s<=e;s++){let d=Math.max(0,Math.min(i-1,n+s)),f=e+1-Math.abs(s),p=(d*r+a)*4;o+=t[p]*f,c+=t[p+1]*f,l+=t[p+2]*f,u+=f}let d=(n*r+a)*4;s[d]=o/u,s[d+1]=c/u,s[d+2]=l/u,s[d+3]=255}return o}if(t===`median`){let e=Math.max(1,Math.min(2,Math.round(n))),t=[],c=[],l=[];for(let n=0;n<i;n++)for(let o=0;o<r;o++){t.length=0,c.length=0,l.length=0;for(let s=-e;s<=e;s++){let u=Math.max(0,Math.min(i-1,n+s));for(let n=-e;n<=e;n++){let e=Math.max(0,Math.min(r-1,o+n)),i=(u*r+e)*4;t.push(a[i]),c.push(a[i+1]),l.push(a[i+2])}}t.sort((e,t)=>e-t),c.sort((e,t)=>e-t),l.sort((e,t)=>e-t);let u=t.length>>1,d=(n*r+o)*4;s[d]=t[u],s[d+1]=c[u],s[d+2]=l[u],s[d+3]=255}return o}if(t===`sobel`||t===`canny`){let e=new Float32Array(r*i);for(let t=0;t<r*i;t++)e[t]=.299*a[t*4]+.587*a[t*4+1]+.114*a[t*4+2];for(let a=1;a<i-1;a++)for(let i=1;i<r-1;i++){let o=-e[(a-1)*r+(i-1)]+e[(a-1)*r+(i+1)]-2*e[a*r+(i-1)]+2*e[a*r+(i+1)]-e[(a+1)*r+(i-1)]+e[(a+1)*r+(i+1)],c=-e[(a-1)*r+(i-1)]-2*e[(a-1)*r+i]-e[(a-1)*r+(i+1)]+e[(a+1)*r+(i-1)]+2*e[(a+1)*r+i]+e[(a+1)*r+(i+1)],l=Math.hypot(o,c),u=(a*r+i)*4;if(t===`sobel`){let e=Math.min(255,.45*n*l);s[u]=e,s[u+1]=e*.92,s[u+2]=e*.96,s[u+3]=255}else{let e=l>n*2.1;s[u]=e?229:11,s[u+1]=e?72:14,s[u+2]=e?77:19,s[u+3]=255}}return o}if(t===`pyramid`){let e=Math.max(2,Math.min(6,Math.round(n)));for(let t=0;t<i;t+=e)for(let n=0;n<r;n+=e){let o=0,c=0,l=0,u=0;for(let s=0;s<e&&t+s<i;s++)for(let i=0;i<e&&n+i<r;i++){let e=((t+s)*r+(n+i))*4;o+=a[e],c+=a[e+1],l+=a[e+2],u++}o/=u,c/=u,l/=u;for(let a=0;a<e&&t+a<i;a++)for(let i=0;i<e&&n+i<r;i++){let e=((t+a)*r+(n+i))*4;s[e]=o,s[e+1]=c,s[e+2]=l,s[e+3]=255}}return o}let c=-(n/100),l=r/2,u=i/2,d=l*l+u*u;for(let e=0;e<i;e++)for(let t=0;t<r;t++){let n=t-l,o=e-u,f=1+c*((n*n+o*o)/d),p=Math.round(l+n*f),m=Math.round(u+o*f),h=(e*r+t)*4;if(p>=0&&p<r&&m>=0&&m<i){let e=(m*r+p)*4;s[h]=a[e],s[h+1]=a[e+1],s[h+2]=a[e+2],s[h+3]=255}else s[h]=10,s[h+1]=13,s[h+2]=18,s[h+3]=255}return o}function w(e){let t=`gaussian`,n=2;e.innerHTML=`
    <div class="cv-lab" data-cv-lab="filters">
      <div class="cv-lab-bar">
        ${x.map(e=>`<button type="button" class="cv-op-btn${e.id===t?` active`:``}" data-cv-op="${e.id}">${e.label}</button>`).join(``)}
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
    </div>`;let r=e.querySelector(`[data-cv-in]`),i=e.querySelector(`[data-cv-out]`),a=r.getContext(`2d`),o=i.getContext(`2d`),s=e.querySelector(`[data-cv-slider]`),c=e.querySelector(`[data-cv-param-lbl]`),l=e.querySelector(`[data-cv-param-val]`),u=e.querySelector(`[data-cv-out-title]`),d=e.querySelector(`[data-cv-node]`),f=e.querySelector(`[data-cv-stat]`),p=e.querySelector(`[data-cv-explain]`),m=S(280,180,14,.28),h=()=>{let e=x.find(e=>e.id===t),r=t===`raw`?S(280,180,n,.28):m;a.putImageData(r,0,0);let i=C(r,t,n);o.putImageData(i,0,0),u.textContent=`OUTPUT · ${e.label}`,d.textContent=e.node,c.textContent=e.paramLabel,l.textContent=String(n),f.textContent=e.us===0?`0 µs (passthrough)`:`~${e.us} µs on Raze`,p.textContent=e.explain};e.addEventListener(`click`,r=>{let i=r.target?.closest(`[data-cv-op]`);if(!i)return;t=i.dataset.cvOp;let a=x.find(e=>e.id===t);n=a.def,s.min=String(a.min),s.max=String(a.max),s.value=String(a.def),e.querySelectorAll(`[data-cv-op]`).forEach(e=>e.classList.toggle(`active`,e===i)),h()}),s.addEventListener(`input`,()=>{n=Number(s.value),h()}),h()}var T=[{id:`source`,label:`Source Frame`,node:`styx.source`,explain:`FRC field scene with two orange game pieces, reflective glare pinholes, blue alliance bumper clutter, and random bright speckles.`},{id:`hsv`,label:`HSV Color Mask`,node:`eidos:color.hsv_threshold`,explain:`Isolates pixels within the target Hue/Saturation/Value band — drops blue clutter immediately, leaving target shapes plus tiny speckles and glare holes.`},{id:`otsu`,label:`Otsu Threshold`,node:`eidos:threshold.otsu`,explain:`Automatic grayscale luminance thresholding separates bright foreground objects from dark carpet without manual lighting constants.`},{id:`erode`,label:`Erode`,node:`eidos:morph.erode`,explain:`Shrinks white foreground regions by the structuring radius — deletes isolated speckle noise, slightly thinning true targets.`},{id:`dilate`,label:`Dilate`,node:`eidos:morph.dilate`,explain:`Expands white foreground regions — closes tiny internal glare pinholes and bridges split target fragments.`},{id:`open`,label:`Morph Open`,node:`eidos:morph.open`,explain:`Erode → Dilate cleanly wipes away background salt noise while restoring the true game piece area.`},{id:`close`,label:`Morph Close`,node:`eidos:morph.close`,explain:`Dilate → Erode seals internal specular glare holes inside the game piece before contour fitting.`},{id:`contours`,label:`Contours & Centroids`,node:`eidos:contours.extract`,explain:`Connected-component extraction filters blobs by area, fits bounding boxes, and outputs target centroids (cx, cy) & yaw angles for robot aiming.`}];function E(e,t){let n=document.createElement(`canvas`);n.width=e,n.height=t;let r=n.getContext(`2d`);r.fillStyle=`#181d26`,r.fillRect(0,0,e,t),r.fillStyle=`#2563eb`,r.fillRect(14,18,86,30),r.fillStyle=`#64748b`,r.fillRect(184,14,78,22);let i=(e,t,n)=>{r.beginPath(),r.arc(e,t,n,0,Math.PI*2),r.fillStyle=`#f97316`,r.fill(),r.beginPath(),r.arc(e,t,n*.42,0,Math.PI*2),r.fillStyle=`#181d26`,r.fill(),r.fillStyle=`#1e293b`,r.fillRect(e-n*.68,t-3,3,3),r.fillRect(e+n*.55,t+4,3,3)};i(88,114,34),i(204,108,26),r.fillStyle=`#fb923c`;for(let[e,t]of[[28,82],[148,48],[156,152],[254,62],[42,162],[248,156],[132,92]])r.fillRect(e,t,2,2);return r.getImageData(0,0,e,t)}function D(e,t,n){let r=e/255,i=t/255,a=n/255,o=Math.max(r,i,a),s=o-Math.min(r,i,a),c=0;s>0&&(c=o===r?60*((i-a)/s%6):o===i?60*((a-r)/s+2):60*((r-i)/s+4),c<0&&(c+=360));let l=o===0?0:s/o;return[c,l,o]}function O(e,t,n,r,i){let a=new Uint8Array(t*n);for(let o=0;o<n;o++)for(let s=0;s<t;s++){let c=+!i;e:for(let a=-r;a<=r;a++){let l=o+a;if(!(l<0||l>=n))for(let n=-r;n<=r;n++){let r=s+n;if(r<0||r>=t)continue;let a=e[l*t+r];if(i&&a===1){c=1;break e}if(!i&&a===0){c=0;break e}}}a[o*t+s]=c}return a}function k(e){let t=`contours`,n=24,r=2;e.innerHTML=`
    <div class="cv-lab" data-cv-lab="color-morph">
      <div class="cv-lab-bar">
        ${T.map(e=>`<button type="button" class="cv-op-btn${e.id===t?` active`:``}" data-cm-op="${e.id}">${e.label}</button>`).join(``)}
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
    </div>`;let i=e.querySelector(`[data-cm-in]`),a=e.querySelector(`[data-cm-out]`),o=i.getContext(`2d`),s=a.getContext(`2d`),c=e.querySelector(`[data-cm-hue]`),l=e.querySelector(`[data-cm-rad]`),u=e.querySelector(`[data-cm-hue-val]`),d=e.querySelector(`[data-cm-rad-val]`),f=e.querySelector(`[data-cm-out-title]`),p=e.querySelector(`[data-cm-node]`),m=e.querySelector(`[data-cm-stat]`),h=e.querySelector(`[data-cm-explain]`),g=E(280,180);o.putImageData(g,0,0);let _=()=>{let e=T.find(e=>e.id===t);if(f.textContent=`OUTPUT · ${e.label}`,p.textContent=e.node,u.textContent=`${n}°`,d.textContent=`${r} px`,h.textContent=e.explain,t===`source`){s.putImageData(g,0,0),m.textContent=`RGB passthrough`;return}let i=new Uint8Array(50400);if(t===`otsu`)for(let e=0;e<50400;e++){let t=.299*g.data[e*4]+.587*g.data[e*4+1]+.114*g.data[e*4+2];i[e]=+(t>96)}else for(let e=0;e<50400;e++){let[t,r,a]=D(g.data[e*4],g.data[e*4+1],g.data[e*4+2]),o=Math.min(Math.abs(t-n),360-Math.abs(t-n));i[e]=+(o<=22&&r>=.45&&a>=.45)}if(t===`erode`?i=O(i,280,180,r,!1):t===`dilate`?i=O(i,280,180,r,!0):t===`open`?i=O(O(i,280,180,r,!1),280,180,r,!0):t===`close`?i=O(O(i,280,180,r,!0),280,180,r,!1):t===`contours`&&(i=O(O(i,280,180,r,!1),280,180,r,!0),i=O(O(i,280,180,r,!0),280,180,r,!1)),t===`contours`){s.putImageData(g,0,0);let e=new Uint8Array(50400),t=0,n=new Int32Array(50400);for(let r=0;r<180;r++)for(let a=0;a<280;a++){let o=r*280+a;if(!i[o]||e[o])continue;let c=0,l=0;n[l++]=o,e[o]=1;let u=a,d=a,f=r,p=r,m=0,h=0,g=0;for(;c<l;){let t=n[c++],r=t%280,a=(t-r)/280;g++,m+=r,h+=a,r<u&&(u=r),r>d&&(d=r),a<f&&(f=a),a>p&&(p=a),r>0&&i[t-1]&&!e[t-1]&&(e[t-1]=1,n[l++]=t-1),r<279&&i[t+1]&&!e[t+1]&&(e[t+1]=1,n[l++]=t+1),a>0&&i[t-280]&&!e[t-280]&&(e[t-280]=1,n[l++]=t-280),a<179&&i[t+280]&&!e[t+280]&&(e[t+280]=1,n[l++]=t+280)}if(g<90)continue;t++;let _=m/g,v=h/g;s.strokeStyle=`#10b981`,s.lineWidth=1.6,s.strokeRect(u-1,f-1,d-u+2,p-f+2),s.strokeStyle=`#e5484d`,s.beginPath(),s.moveTo(_-6,v),s.lineTo(_+6,v),s.moveTo(_,v-6),s.lineTo(_,v+6),s.stroke(),s.fillStyle=`#f1f5f9`,s.font=`10px monospace`,s.fillText(`#${t} (${Math.round(_)},${Math.round(v)})`,u,Math.max(11,f-4))}m.textContent=`${t} target${t===1?``:`s`} extracted`;return}let a=new ImageData(280,180),o=0;for(let e=0;e<50400;e++){let t=i[e]===1;t&&o++,a.data[e*4]=t?241:12,a.data[e*4+1]=t?245:15,a.data[e*4+2]=t?249:21,a.data[e*4+3]=255}s.putImageData(a,0,0),m.textContent=`${(o/50400*100).toFixed(1)}% foreground px`};e.addEventListener(`click`,n=>{let r=n.target?.closest(`[data-cm-op]`);r&&(t=r.dataset.cmOp,e.querySelectorAll(`[data-cm-op]`).forEach(e=>e.classList.toggle(`active`,e===r)),_())}),c.addEventListener(`input`,()=>{n=Number(c.value),_()}),l.addEventListener(`input`,()=>{r=Number(l.value),_()}),_()}function A(e){return e.replace(/&/g,`&amp;`).replace(/</g,`&lt;`).replace(/>/g,`&gt;`).replace(/"/g,`&quot;`)}function j(e){let t=`raze`,n=()=>{let n=f.find(e=>e.id===t)??f[0],r=f.map(e=>`<button type="button" class="pd-bench-tab${e.id===n.id?` active`:``}" data-bench-target="${e.id}" aria-pressed="${e.id===n.id}">
          <span>${A(e.label)}</span>
          <span class="pd-tag">${A(e.shortLabel)}</span>
        </button>`).join(``),i=n.highlights.map(e=>`
      <div class="pd-bench-row">
        <div class="pd-bench-hdr">
          <span>${A(e.resolution)}</span>
          <span class="pd-bench-speedup">${A(e.speedup)}</span>
        </div>
        ${e.engines.map(e=>{let t=e.variant===`opencv`?` alt`:e.variant===`napa`?` napa`:``;return`<div class="pd-bench-track">
              <span>${A(e.label)}</span>
              <div class="pd-bench-bar-bg"><div class="pd-bench-bar${t}" style="width:${e.pct}%"></div></div>
              <span class="pd-bench-val">${A(e.fpsText)}</span>
            </div>`}).join(``)}
      </div>`).join(``),a=n.apriltagRows.map(e=>`<tr>
          <td><code>${A(e.resolution)}</code></td>
          <td><code>${A(e.eidosFull)}</code></td>
          <td><code>${A(e.eidosTracked)}</code></td>
          <td><code>${A(e.napa)}</code></td>
          <td><code>${A(e.opencv)}</code></td>
          <td><strong>${A(e.speedup)}</strong></td>
          <td><code>${A(e.peakRss)}</code></td>
        </tr>`).join(``),o=n.workloadRows.map(e=>`<tr>
          <td><strong>${A(e.workload)}</strong></td>
          <td><code>${A(e.resolution)}</code></td>
          <td><code>${A(e.eidos)}</code></td>
          <td><code>${A(e.napa)}</code></td>
          <td><code>${A(e.opencv)}</code></td>
          <td>${A(e.notes)}</td>
        </tr>`).join(``);e.innerHTML=`
      <div class="pd-bench-switcher" data-bench-active="${n.id}">
        <div class="pd-bench-tabs" role="tablist" aria-label="Benchmark hardware target">
          ${r}
        </div>
        <div class="pd-bench-meta">
          <div><strong>${A(n.label)}</strong> — ${A(n.hostInfo)}</div>
          <span class="pd-tag">${A(n.badge)}</span>
        </div>
        <div class="pd-callout">${A(n.statusNote)}</div>
        <div class="pd-bench-bars">${i}</div>
        <div class="pd-table-wrap">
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
        </div>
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
            <tbody>${o}</tbody>
          </table>
        </div>
      </div>`};e.addEventListener(`click`,e=>{let r=e.target?.closest(`[data-bench-target]`);if(!r)return;let i=r.dataset.benchTarget;i&&i!==t&&(t=i,n())}),n()}function M(e){return e.replace(/&/g,`&amp;`).replace(/</g,`&lt;`).replace(/>/g,`&gt;`).replace(/"/g,`&quot;`)}function N(e){return e.replace(/<[^>]+>/g,` `).replace(/\s+/g,` `).trim()}function P(e){let t=e.trim().toLowerCase();if(!t)return[];let n=t.split(/\s+/).filter(Boolean),r=[];for(let e of s){let t=e.title.toLowerCase(),i=e.keywords.join(` `).toLowerCase(),a=`${t} ${e.lead.toLowerCase()} ${i} ${e.subgroup??``}`.toLowerCase();for(let o of e.sections){let s=o.heading.toLowerCase(),c=N(o.html),l=(o.code?.tabs??[]).map(e=>`${e.label} ${e.code}`).join(` `),u=`${a} ${s} ${c.toLowerCase()} ${l.toLowerCase()}`;if(n.every(e=>u.includes(e))){let a=0;for(let e of n)t.includes(e)&&(a+=50),s.includes(e)&&(a+=40),i.includes(e)&&(a+=20),c.toLowerCase().includes(e)&&(a+=5);let l=c.toLowerCase().indexOf(n[0]),u=l>30?l-30:0,d=(u>0?`…`:``)+c.slice(u,u+110)+(c.length>u+110?`…`:``);r.push({pageId:e.id,sectionId:o.id,pageTitle:e.title,sectionHeading:o.heading,snippet:d||e.lead,score:a})}}}return r.sort((e,t)=>t.score-e.score),r.slice(0,16)}function F(e,t,n){return`
    <svg class="pd-search-ico" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
      <circle cx="11" cy="11" r="7"></circle>
      <path d="M20 20l-4-4"></path>
    </svg>
    <input id="${e}" class="pd-search-input" data-docs-search type="search" placeholder="${n}" autocomplete="off" aria-label="Search documentation" />
    <span class="pd-search-kbd">/</span>
    <div id="${t}" class="pd-search-results" data-docs-results hidden></div>`}function I(e,t={}){let n=!!t.embed,r=t.flameSrc??`./prometheus-flame.png`,i=(t.mediaBase??`./media`).replace(/\/$/,``),a=t.theme??`dark`,c=S(),l=C(),f=``,h=!1,g=0,_=()=>{},v=s.find(e=>e.id===c)?.section??`start`,y=new Set([`start`,`hardware`,v]),b=new Set;e.classList.add(`pd-docs-app`),e.setAttribute(`data-docs-theme`,a),n?e.setAttribute(`data-embed`,`1`):e.removeAttribute(`data-embed`);function x(e){return`${i}/${e}`}function S(){if(t.initialPage&&s.some(e=>e.id===t.initialPage))return t.initialPage;if(!n){let e=location.hash.replace(/^#\/?/,``).split(`/`)[0]||``,t=s.find(t=>t.id===e);if(t)return t.id}return s[0].id}function C(){try{return localStorage.getItem(`pd-docs-lang`)||`Java`}catch{return`Java`}}function w(t,r=!1){if(a=t,e.setAttribute(`data-docs-theme`,a),n||(document.documentElement.setAttribute(`data-theme`,a),document.body&&(document.body.style.background=a===`light`?`#f3f5f8`:`#0f1217`)),r)try{localStorage.setItem(`pd-docs-theme`,a)}catch{}let i=e.querySelector(`[data-theme-toggle]`);i&&(i.textContent=a===`dark`?`Light`:`Dark`)}function T(e){return!e.callouts||e.callouts.length===0?``:`<svg class="pd-callout-svg" viewBox="0 0 1000 625" preserveAspectRatio="none" aria-hidden="true">${e.callouts.map(e=>{let t=e.x*10,n=e.y*6.25,r=e.lx*10,i=e.ly*6.25,a=Math.max(88,e.label.length*7.2+20),o=Math.max(8,Math.min(1e3-a-8,r-a/2)),s=Math.max(8,Math.min(599,i-13));return`
          <g class="pd-co-item${e.tone===`ok`?` pd-co-ok`:e.tone===`warn`?` pd-co-warn`:``}">
            <line class="pd-co-line" x1="${t}" y1="${n}" x2="${o+a/2}" y2="${s+13}" />
            <circle class="pd-co-dot" cx="${t}" cy="${n}" r="5.5" />
            <rect class="pd-co-pill" x="${o}" y="${s}" width="${a}" height="24" rx="2" />
            <text class="pd-co-txt" x="${o+a/2}" y="${s+15.5}" text-anchor="middle">${M(e.label)}</text>
          </g>`}).join(``)}</svg>`}function E(e){return`<div class="pd-media-grid${e.length===1?` single`:``}">
      ${e.map(e=>{let t=M(x(e.file)),n=e.badge?`<span class="pd-media-badge">${M(e.badge)}</span>`:``,r=T(e);return`<figure class="pd-media-card">
            <button type="button" class="pd-media-btn" data-zoom-src="${t}" data-zoom-cap="${M(e.caption)}" aria-label="Zoom image: ${M(e.alt)}">
              ${n}
              <img class="pd-media-img" src="${t}" alt="${M(e.alt)}" loading="eager" />
              ${r}
              <span class="pd-media-zoom">Click to zoom</span>
            </button>
            <figcaption class="pd-media-cap">${M(e.caption)}</figcaption>
          </figure>`}).join(``)}
    </div>`}e.innerHTML=`
    <header class="pd-header">
      <a class="pd-brand" href="#overview" data-nav-page="overview">
        <img class="pd-flame" src="${M(r)}" alt="" aria-hidden="true" draggable="false" />
        <span>Prometheus Dynamics</span>
        <span class="pd-badge">Docs</span>
      </a>
      <div class="pd-search-wrap">
        ${F(`pd-search`,`pd-search-results`,`Search Raze, Bootloader, SystemCore, Eidos nodes, PDLib…`)}
      </div>
      <button class="pd-theme-btn" data-theme-toggle type="button" title="Switch color theme">${a===`dark`?`Light`:`Dark`}</button>
    </header>
    <div class="pd-shell">
      <div class="pd-rail-col">
        <div class="pd-rail-search">
          ${F(`pd-rail-search-input`,`pd-rail-search-results`,`Search 64 docs pages…`)}
        </div>
        <nav class="pd-sidebar" data-pd-sidebar aria-label="Documentation tree"></nav>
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
  `,w(a,!1);function D(){let t=e.querySelector(`[data-pd-sidebar]`);if(!t)return;let n=``;for(let e of o){let t=s.filter(t=>t.section===e.id),r=y.has(e.id),i=t.some(e=>e.id===c);if(n+=`<button type="button" class="pd-sec-hdr${i?` has-active`:``}" data-sec-hdr="${e.id}" aria-expanded="${r}">
        <span>${M(e.label)}</span>
        <span class="pd-sec-meta"><span class="pd-sec-cnt">${t.length}</span><span class="pd-sub-chev">▸</span></span>
      </button>`,r){n+=`<div class="pd-sec-list">`;let r=t.filter(e=>!e.subgroup);for(let e of r){let t=e.id===c?` active`:``;n+=`<a class="pd-nav-item${t}" href="#${e.id}" data-nav-page="${e.id}"><span>${M(e.title)}</span></a>`}let i=[];for(let e of t)e.subgroup&&!i.includes(e.subgroup)&&i.push(e.subgroup);for(let r of i){let i=`${e.id}:${r}`,a=!b.has(i),o=t.filter(e=>e.subgroup===r);if(n+=`<button type="button" class="pd-sub-hdr" data-sub-hdr="${M(i)}" aria-expanded="${a}">
            <span>${M(r)}</span>
            <span class="pd-sub-chev">▸</span>
          </button>`,a){n+=`<div class="pd-sub-list">`;for(let e of o){let t=e.id===c?` active`:``;n+=`<a class="pd-nav-item${t}" href="#${e.id}" data-nav-page="${e.id}"><span>${M(e.title)}</span></a>`}n+=`</div>`}}n+=`</div>`}}t.innerHTML=n}function O(t,n){let r=e.querySelector(`[data-pd-lightbox]`),i=e.querySelector(`[data-lb-img]`),a=e.querySelector(`[data-lb-caption]`);r&&i&&a&&(i.src=t,i.alt=n,a.textContent=n,r.hidden=!1)}function k(){let t=e.querySelector(`[data-pd-lightbox]`);t&&(t.hidden=!0)}function A(t){let r=e.querySelector(`[data-pd-main]`),i=e.querySelector(`[data-pd-toc]`);if(!r||!i)return;_(),_=()=>{};let a=s.findIndex(e=>e.id===c),f=s[a>=0?a:0],h=a>0?s[a-1]:null,g=a>=0&&a<s.length-1?s[a+1]:null,v=o.find(e=>e.id===f.section)?.label??f.section,y=f.subgroup?`${v} · ${f.subgroup}`:v,b=f.heroMedia?E([f.heroMedia]):``,S=``;for(let e of f.sections){let t=e.media&&e.media.length>0?E(e.media):``,n=e.visual?`<figure class="pd-figure">${d[e.visual.id]}<figcaption>${M(e.visual.caption)}</figcaption></figure>`:``,r=e.widget?p(e.widget):``,i=``;if(e.code&&e.code.tabs.length>0){let t=Math.max(0,e.code.tabs.findIndex(e=>e.label===l)),n=e.code.tabs[t];i=`
          <div class="pd-code-block" data-code-block>
            <div class="pd-code-head">
              ${e.code.tabs.length>1?`<div class="pd-code-tabs" role="tablist">
                ${e.code.tabs.map((e,n)=>`<button type="button" role="tab" class="pd-code-tab${n===t?` active`:``}" data-code-tab="${n}" data-tab-label="${M(e.label)}">${M(e.label)}</button>`).join(``)}
              </div>`:`<span class="pd-code-lang">${M(e.code.title||n.label)}</span>`}
              <button type="button" class="pd-copy-btn" data-copy-code>Copy</button>
            </div>
            ${e.code.tabs.map((e,n)=>`<pre data-code-panel="${n}"${n===t?``:` hidden`}><code data-lang="${M(e.lang)}">${u(e.code,e.lang)}</code></pre>`).join(``)}
          </div>`}S+=`
        <section data-sec-id="${e.id}">
          <h2>${M(e.heading)}</h2>
          ${e.html}
          ${t}
          ${n}
          ${r}
          ${i}
        </section>`}let C=`
      <div class="pd-pager">
        ${h?`<a class="pd-pager-btn prev" href="#${h.id}" data-nav-page="${h.id}">
                <span class="pd-pager-dir">← Previous</span>
                <span class="pd-pager-title">${M(h.title)}</span>
              </a>`:`<div></div>`}
        ${g?`<a class="pd-pager-btn next" href="#${g.id}" data-nav-page="${g.id}">
                <span class="pd-pager-dir">Next →</span>
                <span class="pd-pager-title">${M(g.title)}</span>
              </a>`:`<div></div>`}
      </div>`;if(r.innerHTML=`
      <article class="pd-article" data-doc-page="${f.id}">
        <div class="pd-eyebrow">${M(y)}</div>
        <h1>${M(f.title)}</h1>
        <p class="pd-lead">${M(f.lead)}</p>
        ${b}
        ${S}
        ${C}
      </article>`,r.querySelectorAll(`img[data-media]`).forEach(e=>{e.src=x(e.dataset.media)}),i.innerHTML=`
      <div class="pd-toc-title">On This Page</div>
      ${f.sections.map((e,t)=>`<a class="pd-toc-link${t===0?` active`:``}" href="#${f.id}/${e.id}" data-toc-id="${e.id}">${M(e.heading)}</a>`).join(``)}`,_=m(r),t){let e=r.querySelector(`[data-sec-id="${t}"]`);e?e.scrollIntoView({behavior:`smooth`,block:`start`}):r.scrollTop=0}else r.scrollTop=0;n||(document.title=`${f.title} — Prometheus Dynamics Docs`)}function j(t,r){let i=s.find(e=>e.id===t);if(!i)return;let a=c!==t;if(c=t,y.add(i.section),i.subgroup&&b.delete(`${i.section}:${i.subgroup}`),!n){let e=r?`#${t}/${r}`:`#${t}`;location.hash!==e&&history.replaceState(null,``,e)}a?(D(),A(r)):r&&e.querySelector(`[data-pd-main]`)?.querySelector(`[data-sec-id="${r}"]`)?.scrollIntoView({behavior:`smooth`,block:`start`})}function N(){return{input:e.querySelector(n?`#pd-rail-search-input`:`#pd-search`),results:e.querySelector(n?`#pd-rail-search-results`:`#pd-search-results`)}}function I(){e.querySelectorAll(`[data-docs-results]`).forEach(e=>{e.hidden=!0,e.innerHTML=``});let{results:t}=N();if(!t||!h||!f.trim())return;let n=P(f);t.hidden=!1,n.length===0?t.innerHTML=`<div class="pd-search-empty">No docs matched "${M(f)}".</div>`:(g>=n.length&&(g=0),t.innerHTML=n.map((e,t)=>`
        <button type="button" class="pd-search-hit${t===g?` active`:``}" data-hit-page="${e.pageId}" data-hit-sec="${e.sectionId}">
          <span class="pd-search-hit-title">
            <span>${M(e.sectionHeading)}</span>
            <span class="pd-search-hit-cat">${M(e.pageTitle)}</span>
          </span>
          <span class="pd-search-hit-snip">${M(e.snippet)}</span>
        </button>`).join(``))}let L=async t=>{let n=t.target;if(!n)return;let r=n.closest(`[data-sec-hdr]`);if(r){let e=r.dataset.secHdr;y.has(e)?y.delete(e):y.add(e),D();return}let i=n.closest(`[data-sub-hdr]`);if(i){let e=i.dataset.subHdr;b.has(e)?b.delete(e):b.add(e),D();return}let o=n.closest(`[data-zoom-src]`);if(o){O(o.dataset.zoomSrc,o.dataset.zoomCap??``);return}if(n.closest(`[data-lb-close]`)||n.matches(`[data-pd-lightbox]`)){k();return}let s=n.closest(`[data-nav-page]`);if(s){t.preventDefault(),j(s.dataset.navPage);return}let c=n.closest(`[data-toc-id]`);if(c){t.preventDefault();let n=c.dataset.tocId;e.querySelector(`[data-pd-main]`)?.querySelector(`[data-sec-id="${n}"]`)?.scrollIntoView({behavior:`smooth`,block:`start`}),e.querySelectorAll(`.pd-toc-link`).forEach(e=>e.classList.toggle(`active`,e===c));return}let u=n.closest(`[data-hit-page]`);if(u){t.preventDefault(),h=!1,I(),j(u.dataset.hitPage,u.dataset.hitSec);return}let d=n.closest(`[data-code-tab]`);if(d){let e=d.dataset.codeTab,t=d.dataset.tabLabel||``,n=d.closest(`[data-code-block]`);if(n&&(n.querySelectorAll(`[data-code-tab]`).forEach(e=>{e.classList.toggle(`active`,e===d)}),n.querySelectorAll(`[data-code-panel]`).forEach(t=>{t.hidden=t.dataset.codePanel!==e})),t){l=t;try{localStorage.setItem(`pd-docs-lang`,t)}catch{}}return}let f=n.closest(`[data-copy-code]`);if(f){let e=f.closest(`[data-code-block]`)?.querySelector(`[data-code-panel]:not([hidden])`)?.textContent??``;try{await navigator.clipboard.writeText(e),f.textContent=`Copied`,setTimeout(()=>{f.textContent=`Copy`},1400)}catch{f.textContent=`Copy failed`,setTimeout(()=>{f.textContent=`Copy`},1400)}}else n.closest(`[data-theme-toggle]`)&&w(a===`dark`?`light`:`dark`,!0)};e.addEventListener(`click`,L),e.querySelectorAll(`[data-docs-search]`).forEach(e=>{e.addEventListener(`input`,()=>{f=e.value,h=!0,g=0,I()}),e.addEventListener(`focus`,()=>{f.trim()&&(h=!0,I())}),e.addEventListener(`keydown`,t=>{let n=P(f);if(t.key===`ArrowDown`&&n.length>0)t.preventDefault(),g=(g+1)%n.length,I();else if(t.key===`ArrowUp`&&n.length>0)t.preventDefault(),g=(g-1+n.length)%n.length,I();else if(t.key===`Enter`&&n[g]){t.preventDefault();let e=n[g];h=!1,I(),j(e.pageId,e.sectionId)}else t.key===`Escape`&&(h=!1,I(),e.blur())})});let R=e=>{let t=e.target;!t?.closest(`.pd-search-wrap`)&&!t?.closest(`.pd-rail-search`)&&(h=!1,I())},z=e=>{if(e.key===`Escape`)k();else if(e.key===`/`&&document.activeElement?.tagName!==`INPUT`&&document.activeElement?.tagName!==`TEXTAREA`){let t=N().input;t&&(e.preventDefault(),t.focus())}},B=()=>{if(n)return;let[e,t]=location.hash.replace(/^#\/?/,``).split(`/`);e&&s.some(t=>t.id===e)&&j(e,t)},V=e=>{let t=e.data;t&&t.type===`atlas-theme`&&(t.theme===`dark`||t.theme===`light`)&&w(t.theme,!1)};return document.addEventListener(`click`,R),window.addEventListener(`keydown`,z),n||(window.addEventListener(`hashchange`,B),window.addEventListener(`message`,V)),D(),A(),{setTheme(e){w(e,!1)},navigateTo:j,destroy(){_(),e.removeEventListener(`click`,L),document.removeEventListener(`click`,R),window.removeEventListener(`keydown`,z),n||(window.removeEventListener(`hashchange`,B),window.removeEventListener(`message`,V)),e.innerHTML=``}}}var L=document.getElementById(`docs-root`);if(L){let e=new URLSearchParams(location.search),t=e.get(`theme`),n=null;try{n=localStorage.getItem(`pd-docs-theme`)}catch{}let r=typeof window<`u`&&window.matchMedia&&window.matchMedia(`(prefers-color-scheme: dark)`).matches,i=t===`light`||t===`dark`?t:n===`light`||n===`dark`?n:r?`dark`:`light`;I(L,{embed:e.get(`embed`)===`1`,theme:i,flameSrc:`./prometheus-flame.png`,mediaBase:`./media`})}