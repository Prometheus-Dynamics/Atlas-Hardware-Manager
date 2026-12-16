import type { DocPage } from "../types";

export const ATLAS_PAGES: DocPage[] = [
  {
    id: "atlas-cockpit",
    section: "atlas",
    title: "Atlas Cockpit & Fleet Discovery",
    lead: "One unified engineering interface across Desktop (Windows, macOS, Linux) and On-Board Web Mode (:5800) with zero host-side configuration, deterministic device identity, and live fleet telemetry.",
    keywords: [
      "atlas",
      "cockpit",
      "discovery",
      "sidebar",
      "collapsible",
      "command palette",
      "web mode",
      "5800",
      "mdns",
      "usb",
      "ncm",
      "orion",
      "fleet",
      "identity",
      "fingerprint",
    ],
    heroMedia: {
      file: "ui-devices.webp",
      alt: "Atlas Hardware Manager devices cockpit",
      badge: "Live Atlas UI",
      caption: "Atlas Devices Cockpit showing discovered fleet nodes, USB/Ethernet links, live health telemetry, and quick actions.",
    },
    sections: [
      {
        id: "desktop-vs-web",
        heading: "5-Tab Board Navigation, Desktop App & On-Board Web Mode (:5800)",
        html: `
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
</div>`,
      },
      {
        id: "discovery-and-identity",
        heading: "Zero-Config Discovery, Transports & Device Identity",
        html: `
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
</ul>`,
      },
      {
        id: "navigation-ergonomics",
        heading: "Collapsible Sidebar, Inline Locate & Command Palette",
        html: `
<p>Atlas is engineered for both 4K pit monitors and compact <code>960×700</code> / <code>1024×680</code> driver-station laptops — the single-tier 5-tab bar (<code>Overview | Cameras &amp; Pipelines | Results | Calibration | System ▾</code>) eliminates two-tier tab clutter so every panel adapts without horizontal overflow or clipped controls:</p>
<ul>
  <li><strong>Inline Locate &amp; Quick Actions:</strong> Every online board row in the left sidebar includes a direct <strong>Locate</strong> button (triggering Raze's 250 ms white LED ring blink without even opening the board). Inside a board, <strong>Overview</strong> surfaces <strong>Quick Actions</strong> (<em>Locate</em>, <em>Web UI</em>, <em>Restart Software</em>, <em>Reboot</em>, <em>Update</em>), mirrored under <strong>System ▾ → Maintenance</strong>.</li>
  <li><strong>Collapsible Left Rail (<code>72 px</code>):</strong> Click the sidebar toggle beside the top-left Prometheus flame (or <em>Collapse</em> / <em>Expand</em> at the bottom of the rail) to shrink the sidebar into a <code>72 px</code> stacked icon rail. Each collapsed board icon displays a disambiguated micro-label, live corner health indicator (green online, amber degraded/reconnecting, red fault/brownout), and a rich hover flyout card showing full hostname, active IP, transport badge, A/B slot, temperature, and supply voltage.</li>
  <li><strong>Command Palette (<code>Ctrl+K</code> / <code>⌘K</code>):</strong> Fuzzy-search across every discovered board, workspace tab, running pipeline, LED preset, and maintenance action (e.g., typing <code>cal front</code> jumps straight to <code>raze-front → Calibration</code>; typing <code>diag</code> opens the Diagnostics Bundle Export modal).</li>
  <li><strong>No Confirmation on Reversible Actions:</strong> Switching cameras, toggling pipeline overlays, changing colormaps, or adjusting exposure sliders executes immediately without modal nag dialogs. Destructive actions (such as wipe flashing or deleting a saved pipeline) remain explicitly guarded.</li>
  <li><strong>Persistent Failure Recovery:</strong> If a board loses power mid-session during pit wiring, Atlas never gives up or auto-disconnects permanently — it enters bounded exponential retry (capped at 5–10 s) and automatically restores live video, heatmap, and topic subscriptions the moment the board comes back online.</li>
</ul>`,
        media: [
          {
            file: "demo-device-overview.gif",
            alt: "Open Raze from the fleet sidebar, inspect live vitals sparklines, and orbit the 3D IMU",
            caption: "Walkthrough — Open Raze from the fleet sidebar, inspect live vitals, and orbit the 3D IMU pose.",
            badge: "Walkthrough · Board Overview",
          },
          {
            file: "demo-quick-jump.gif",
            alt: "Open Ctrl+K Quick Jump command palette, type led, and jump straight to LED Studio",
            caption: "Walkthrough — Press Ctrl+K from anywhere in Atlas to jump instantly to any device, workspace, or tool.",
            badge: "Walkthrough · Quick Jump",
          },
        ],
      },
    ],
  },
  {
    id: "atlas-cameras",
    section: "atlas",
    title: "Camera Control, Exposure & Styx Streams",
    lead: "Master global-shutter motion-blur physics, analog gain vs. SNR trade-offs, flicker immunity, Styx ISP modes, and synchronized MCAP recording for deterministic offline tuning.",
    keywords: [
      "cameras",
      "styx",
      "exposure",
      "gain",
      "global shutter",
      "rolling shutter",
      "motion blur",
      "snr",
      "flicker",
      "fps",
      "isp",
      "styx-record",
      "mcap",
      "replay",
      "modes",
      "spv1",
    ],
    heroMedia: {
      file: "ui-cameras.webp",
      alt: "Atlas Cameras & Pipelines live preview and merged Styx Camera Controls",
      badge: "Live Atlas UI",
      caption: "Atlas Cameras & Pipelines displaying an unobstructed live Styx video canvas, top-right FPS/resolution/latency pill, and merged Camera Controls.",
    },
    sections: [
      {
        id: "cameras-ui-walkthrough",
        heading: "Tuning Cameras & Recording in Cameras & Pipelines",
        html: `
<p>Open any board in Atlas, click the unified <strong>Cameras &amp; Pipelines</strong> tab, and scroll to the merged Styx <strong>Camera Controls</strong> section in the calm right-hand <strong>Simple</strong> panel to configure capture modes, lock manual exposure and analog gain, and record match video without leaving your live pipeline:</p>
<ol class="pd-steps">
  <li><strong>Select Your Sensor, ISP Stream &amp; 27 Styx Controls:</strong> Pick the connected CSI, USB, or offline <strong>Virtual Camera Studio</strong> source in <strong>Camera Controls</strong> and choose its operating mode (e.g., <code>ISP0 1280×800 @ 100–120 FPS</code> for long-range AprilTags, <code>ISP1 640×400 @ 120 FPS</code> for high-speed multi-pipeline work, or side-by-side stereo). Atlas exposes all <strong>27 live-verified Styx sensor controls</strong> — including manual/auto exposure, analog/digital gain, white balance, sharpness, saturation, and anti-flicker (<code>auto | off | 50 | 60</code> Hz) — identically across Cameras, Calibration, and Pipelines.</li>
  <li><strong>Lock Manual Exposure &amp; Dial Analog Gain:</strong> Toggle <strong>Exposure Mode → Manual</strong>, set exposure into the competition sweet spot (typically <code>0.8 ms – 1.5 ms</code>), and raise <strong>Analog Gain</strong> (<code>2 – 8 dB</code>) until white AprilTag squares read bright and clean without clipping. Every adjustment applies live with zero confirmation dialogs and persists automatically across boots.</li>
  <li><strong>Inspect Unobstructed Video &amp; Pop-Out Windows:</strong> Watch the unobstructed video canvas with its single top-right <strong>FPS / resolution / latency</strong> pill and optional active pipeline vector overlays, pause/snapshot a frame, or click <strong>Pop Out</strong> to float a resizable Stream Window while tuning another workspace.</li>
  <li><strong>Capture Synchronized MCAP Recordings:</strong> Start synchronized MCAP recording to save raw camera frames, calibration metadata, IMU samples, and Daedalus detections to <code>/data/recordings/</code>, then pull recordings from <strong>System ▾ → Files &amp; Models</strong> for deterministic offline replay.</li>
</ol>`,
        media: [
          {
            file: "demo-camera-exposure.gif",
            alt: "Tune exposure and gain controls live on the 2026 REBUILT Blue Hub camera feed",
            caption: "Walkthrough — Tune manual exposure & pipeline controls live on the FRC 2026 REBUILT™ Blue Hub camera feed.",
            badge: "Walkthrough · Exposure & Controls",
          },
        ],
      },
      {
        id: "blur-budget",
        heading: "Global-Shutter Exposure Math & Motion-Blur Budget",
        html: `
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
</div>`,
      },
      {
        id: "gain-shutter-flicker",
        heading: "Analog Gain vs. SNR, Global vs. Rolling Shutter & LED Flicker",
        html: `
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
</div>`,
      },
      {
        id: "styx-recording",
        heading: "Styx ISP Modes, Timestamp Pairing & Synchronized MCAP Recording",
        html: `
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
<p>Debugging an autonomous vision miss during a 5-minute pit turnaround is nearly impossible if you have to re-drive the robot every time you tweak a threshold. Start and stop recordings in <strong>Cameras &amp; Pipelines → Camera Controls</strong> (and download them via <strong>System ▾ → Files &amp; Models</strong>) to capture synchronized <strong>MCAP</strong> bags containing raw lossless or MJPEG frames, camera calibration metadata, 9-axis IMU samples, and Daedalus AprilTag/ML outputs — or use the CLI equivalent below for scripted capture and deterministic offline replay:</p>`,
        code: {
          title: "CLI Equivalent: Headless MCAP Capture & Deterministic Offline Replay",
          tabs: [
            {
              lang: "bash",
              label: "CLI: Record Match MCAP",
              code: `# 1. Capture lossless grayscale frames + IMU + detections for 30 seconds to /data/recordings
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
  --out /data/recordings/elim3-full.mcap`,
            },
            {
              lang: "bash",
              label: "CLI: Offline Replay",
              code: `# Pull MCAP recording to your pit laptop via System -> Files & Models or Orion CLI
atlas ls --json

# Replay the recorded frames through a candidate Daedalus pipeline graph at full speed
# without touching the robot — compare pose residuals and detection drop counts frame-for-frame
styx-record replay \\
  --in ./qual42-auto.mcap \\
  --graph ./apriltag-tuned.json \\
  --deterministic \\
  --report ./qual42-diff.json`,
            },
          ],
        },
      },
      {
        id: "virtual-camera-studio",
        heading: "Virtual Camera Studio (#/virtual), Built-In helios-sim & Waypoint Trajectories",
        html: `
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
</div>`,
      },
    ],
  },
  {
    id: "atlas-calibration",
    section: "atlas",
    title: "Camera Calibration Studio (ChArUco)",
    lead: "Guided auto-capture ChArUco calibration with ISP0/ISP1 stream selection, Auto | Pinhole | Fisheye held-out lens selection, explicit H/V/D FOV, live 8×8 coverage guidance, built-in Styx sensor dials, and offline Virtual Camera support.",
    keywords: [
      "calibration",
      "charuco",
      "intrinsics",
      "pinhole",
      "brown-conrady",
      "distortion",
      "rms",
      "reprojection",
      "fx",
      "fy",
      "cx",
      "cy",
      "k1",
      "k2",
      "p1",
      "p2",
      "k3",
      "hyperfocal",
    ],
    heroMedia: {
      file: "ui-calibration.webp",
      alt: "Atlas Calibration Studio with ChArUco coverage grid and RMS readout",
      badge: "Live Atlas UI",
      caption: "Atlas Calibration Studio tracking live ChArUco corner detections, spatial coverage quadrants, and reprojection RMS.",
    },
    sections: [
      {
        id: "coverage-rules",
        heading: "Calibrating a Camera in Atlas UI (ChArUco Workflow)",
        html: `
<p>Open any board in Atlas and click the <strong>Calibration</strong> tab (or select <strong>Virtual Camera Studio</strong> to practice offline with zero hardware). Atlas runs a streamlined 4-step workflow — <strong>1. Mount &amp; 3D Rig → 2. Board &amp; Resolution → 3. Capture → 4. Distortion &amp; Verify</strong> — with live corner overlays, an <code>8×8</code> spatial coverage grid, and automatic view capture. Why ChArUco instead of a plain chessboard? Each white square contains a unique AprilTag 36h11 marker ID, allowing Atlas to extract valid subpixel saddle corners even when the board is <strong>partially cropped at the extreme image corners</strong> — exactly where radial distortion is strongest.</p>
<ol class="pd-steps">
  <li><strong>Pick Stream (<code>ISP0</code> vs. <code>ISP1</code>), Lens Model &amp; Print 100%-Scale Target (Step 2):</strong> Choose the exact Styx stream you are calibrating — <strong><code>ISP0</code> (<code>1280×800</code> full sensor)</strong> or <strong><code>ISP1</code> (<code>640×400</code> fast pipeline)</strong> — and select the lens model: <strong><code>Auto</code></strong> (fits both Pinhole and Fisheye on 75% of views and selects whichever achieves lower held-out reprojection error on the remaining 25%), <strong><code>Pinhole</code></strong>, or <strong><code>Fisheye</code></strong>. Click <strong>Save PDF (100% Scale)</strong> or <strong>Print 100%</strong> to export an exact-millimeter landscape sheet (verify printed pitch across 5 squares with calipers and mount flat on rigid aluminum/polycarbonate).</li>
  <li><strong>Lock Focus First at Competition Distance:</strong> Focus your lens sharply on an AprilTag at <code>2.0 m – 2.5 m</code> (hyperfocal sweet spot so both <code>0.6 m</code> and <code>6.0 m</code> remain crisp), then secure the lens focus lock ring. <em>Any focus turn after calibration shifts <code>fx, fy</code> and invalidates the calibration.</em></li>
  <li><strong>Auto-Capture Across the <code>8×8</code> Coverage Grid + Live Camera Dials (Step 3):</strong> Switching to <strong>Capture</strong> starts the calibration session automatically in <strong>Auto-capture</strong> mode (with manual <strong>Capture Now</strong> always available). Smart on-board gating requires a <code>500 ms</code> inter-view cooldown, <code>&lt; 6 px</code> corner stability, and <code>≤ 72°</code> board tilt while capping kept views cleanly at <code>MAX_VIEWS</code> so you never flood memory. Move and tilt the board (<strong>±25°–40°</strong>) until green coverage fills the center, edges, and extreme corners — and tune all 27 live Styx sensor controls (exposure, gain, flicker <code>auto|off|50|60</code>, sharpness) directly inside Step 3 if lighting needs adjustment.</li>
  <li><strong>Verify H / V / D FOV, Persisted Reports &amp; Push to Board (Step 4):</strong> Click <strong>Solve Intrinsics</strong> to inspect the solved lens type (distinguished clearly from any uncalibrated nominal prior), explicit <strong>Horizontal / Vertical / Diagonal FOV</strong>, reprojection RMS (target <strong>&lt; 0.35 px</strong>), per-view 3D coverage, per-frame RMSE chart, and undistorted grid preview — then push straight to <code>/data/calibration/</code> to hot-reload every running Daedalus pipeline immediately. Full solve reports and available <code>saved_sizes</code> persist across reloads and OTA updates, with a 1-click <strong>Saved calibration</strong> resolution pill whenever a saved calibration exists on another stream size.</li>
</ol>`,
        media: [
          {
            file: "demo-charuco-print.gif",
            alt: "Open Board & Resolution in Calibration Studio to preview, export SVG, or print a 100%-scale ChArUco target",
            caption: "Walkthrough — Configure & print a 100%-scale PD-CH-9×6 ChArUco calibration target directly from Atlas.",
            badge: "Walkthrough · ChArUco Target",
          },
          {
            file: "demo-charuco-capture.gif",
            alt: "Tilt 3D ChArUco board with 40/40 emerald saddle corners and fill all 9 spatial coverage zones",
            caption: "Walkthrough — Sweep 3D-tilted ChArUco poses across all 9 spatial coverage zones for sub-0.25 px RMS intrinsics.",
            badge: "Walkthrough · 9-Zone Capture",
          },
        ],
        visual: {
          id: "calibrationCoverage",
          caption: "Figure 7 — Recommended ChArUco spatial coverage grid and target tilt angles across the sensor frame.",
        },
        code: {
          title: "Persisted Styx Camera Intrinsics Artifact (/data/calibration/cam0.json)",
          tabs: [
            {
              lang: "json",
              label: "cam0.json",
              code: `{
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
}`,
            },
          ],
        },
      },
      {
        id: "pinhole-brown-conrady",
        heading: "Pinhole Camera Model & Brown-Conrady Distortion Equations",
        html: `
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
</div>`,
      },
      {
        id: "rms-guide",
        heading: "Diagnosing Reprojection RMS, Distortion Anomalies & Corner Bias",
        html: `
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
</div>`,
      },
    ],
  },
  {
    id: "atlas-mounting-solve",
    section: "atlas",
    title: "3D Robot Rig & 1-Click Extrinsic Mount Solve",
    lead: "Lock in millimeter-accurate robot-to-camera extrinsics in WPILib FLU coordinates using CAD measurements, error-sensitivity budgeting, and 1-Click Optical Mount Solve.",
    keywords: [
      "mounting",
      "extrinsics",
      "mount solve",
      "robot rig",
      "3d",
      "flu",
      "transform",
      "cad",
      "pitch",
      "yaw",
      "roll",
      "se3",
    ],
    heroMedia: {
      file: "robot-rig-3d.webp",
      alt: "3D Robot Rig Studio showing swerve robot with SystemCore and mounted Raze cameras",
      badge: "3D Studio Render",
      caption: "Atlas 3D Robot Rig showing the swerve drivetrain, WPILib SystemCore, mounted Raze cameras, and live FLU coordinate triad.",
    },
    sections: [
      {
        id: "cad-vs-solve",
        heading: "Setting Mount Extrinsics in Atlas UI: CAD Seed & 1-Click Optical Mount Solve",
        html: `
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
</ul>`,
        media: [
          {
            file: "demo-robot-mount.gif",
            alt: "Adjust WPILib FLU camera pitch on the 3D swerve robot rig, watch the frustum tilt live, and save to Raze",
            caption: "Walkthrough — Tune WPILib FLU camera pitch on the 3D robot rig, verify the live frustum tilt, and save onto Raze.",
            badge: "Walkthrough · 3D Robot Rig",
          },
        ],
        code: {
          title: "Persisted Robot-to-Camera Extrinsic Transform (WPILib FLU)",
          tabs: [
            {
              lang: "json",
              label: "extrinsics.json",
              code: `{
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
}`,
            },
          ],
        },
      },
      {
        id: "verify-in-3d",
        heading: "60-Second Extrinsic Sanity Check in Robot Space & Camera POV",
        html: `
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
</ol>`,
      },
    ],
  },
  {
    id: "atlas-pipelines",
    section: "atlas",
    title: "Cameras & Pipelines Studio & Profiling",
    lead: "Unified vision studio with a single 40 px header bar (Simple | Graph, Start/Stop, + New, N live ▾), unobstructed video canvas with one top-right FPS/resolution/latency pill, a calm right-hand Simple panel (Live Output, Pipeline Controls with board model/labels dropdowns, and merged Styx Camera Controls), plus full Graph authoring and microsecond heatmaps.",
    keywords: [
      "cameras & pipelines",
      "pipelines",
      "simple view",
      "graph editor",
      "daedalus",
      "eidos",
      "graphdoc",
      "graph",
      "editor",
      "concurrent",
      "additive",
      "live switcher",
      "camera controls",
      "live output",
      "pipeline controls",
      "profiling",
      "heatmap",
      "p50",
      "p90",
      "p99",
      "plan_explain",
      "zero-copy",
      "hot deploy",
      "ports",
      "nodes",
      "ai",
      "tflite",
      "int8",
      "quantization",
      "neon",
      "coral",
      "edge tpu",
      "models",
    ],
    heroMedia: {
      file: "ui-pipelines.webp",
      alt: "Atlas Cameras & Pipelines studio with unobstructed video canvas, Simple right-hand panel, and Graph node editor",
      badge: "Live Atlas UI",
      caption: "Atlas Cameras & Pipelines studio featuring the 40 px header bar, unobstructed live video canvas with top-right FPS/resolution/latency pill, right-hand Simple panel, and Graph node editor.",
    },
    sections: [
      {
        id: "workflow",
        heading: "Unified Cameras & Pipelines Studio: Simple View, Graph Mode & Concurrent Runs",
        html: `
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
</ol>`,
        media: [
          {
            file: "demo-switch-pipeline.gif",
            alt: "Switch live from 2026 REBUILT Blue Hub AprilTag tracking to FUEL and Robot detection with 1 click",
            caption: "Walkthrough — Switch active vision pipelines live and watch the FRC 2026 REBUILT™ camera feed and Live Output update immediately.",
            badge: "Walkthrough · Switch Pipeline",
          },
        ],
      },
      {
        id: "graphdoc-anatomy",
        heading: "Daedalus GraphDoc JSON Anatomy & Custom Orion / NT4 Output Ports",
        html: `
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
</ul>`,
        code: {
          title: "Annotated Daedalus GraphDoc JSON & Concurrent Additive Activation RPC",
          tabs: [
            {
              lang: "json",
              label: "apriltag-custom-port.json",
              code: `{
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
}`,
            },
            {
              lang: "json",
              label: "Concurrent Activate RPC",
              code: `// Start Stereo Depth AND AI Object Detect alongside an already-running AprilTag pipeline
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
}`,
            },
          ],
        },
      },
      {
        id: "microsecond-heatmap",
        heading: "Per-Node Microsecond Heatmaps & plan_explain Zero-Copy Inspection",
        html: `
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
</ul>`,
        media: [
          {
            file: "demo-graph-editor.gif",
            alt: "Switch from Simple View to the visual DAG Graph Editor and inspect typed nodes and wires",
            caption: "Walkthrough — Switch from Simple View to the visual DAG Graph Editor and inspect typed nodes & parameters.",
            badge: "Walkthrough · Graph Editor",
          },
          {
            file: "demo-graph-heatmap.gif",
            alt: "Enable Microsecond Heatmap profiler inside Graph Editor to inspect per-node timing budgets",
            caption: "Walkthrough — Enable the Microsecond Heatmap profiler to inspect per-node avg/p50/p90/p99/max timing budgets.",
            badge: "Walkthrough · Heatmap Profiler",
          },
        ],
      },
      {
        id: "ai-models-manager",
        heading: "AI & Models Manager: Board Dropdowns, Stage Instrumentation & INT8 Quantization",
        html: `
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
</ul>`,
        media: [
          {
            file: "demo-ai-deploy-model.gif",
            alt: "Open /data/models AI Model Manager and deploy YOLOv8n INT8 for live yellow FUEL and robot detection",
            caption: "Walkthrough — Open /data/models Manager and deploy YOLOv8n INT8 with 1-click Run on Camera for live yellow FUEL & robot detection.",
            badge: "Walkthrough · AI Models",
          },
        ],
        code: {
          title: "CLI & Export Equivalent: Full-Integer INT8 TFLite Export & HTTP Model Upload",
          tabs: [
            {
              lang: "python",
              label: "export_int8_tflite.py",
              code: `import glob, cv2, numpy as np, tensorflow as tf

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
print(f"Exported {len(tflite_bytes) / 1024:.1f} KiB full-integer UINT8 TFLite model")`,
            },
            {
              lang: "bash",
              label: "CLI Equivalent: HTTP Upload",
              code: `# Upload quantized model and labels straight to Raze's /data/models/ store
curl -X PUT --data-binary @gamepiece_320_int8.tflite \\
  "http://raze-front.local:5800/api/models?name=gamepiece_320_int8.tflite"

curl -X PUT --data-binary @gamepiece_labels.txt \\
  "http://raze-front.local:5800/api/models?name=gamepiece_labels.txt"

# List installed models and sizes on the board
curl -s http://raze-front.local:5800/api/models | jq .`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "atlas-localization",
    section: "atlas",
    title: "Results: 3D Field, Depth & Detections Studio",
    lead: "One unified zero-teardown 3D workspace (Field ▾ | Robot | Tag | Camera POV) with FRC 2026 REBUILT, FTC 2027 BIOBUZZ, Empty FRC/FTC, Open World Infinite, live 3D Map & 2D/3D Depth layers, Live Detections drawer, and ASCII PLY export.",
    keywords: [
      "results",
      "localization",
      "3d field",
      "3d depth",
      "split",
      "detections",
      "grid_b64",
      "unprojection",
      "world_from_cam",
      "ring buffer",
      "keep-alive",
      "3d",
      "field space",
      "world space",
      "robot space",
      "tag space",
      "camera pov",
      "environment",
      "flu",
      "optical",
      "pnp",
      "ippe",
      "ambiguity",
      "imu",
      "megatag2",
      "stddev",
      "swervedriveposeestimator",
      "depth3d",
      "stereo",
      "epipolar",
      "disparity",
      "baseline",
      "sbs",
      "point cloud",
      "ply",
      "meshlab",
      "cloudcompare",
      "slam",
      "frustum",
      "pose",
    ],
    heroMedia: {
      file: "ui-localization-field.webp",
      alt: "Atlas unified Results workspace showing 3D Field & Localization with integrated Field dropdown, 3D Map, Depth, and live robot pose",
      badge: "Live Atlas UI",
      caption: "Unified Results workspace with integrated Field ▾ environment picker (FRC 2026 REBUILT, FTC 2027 BIOBUZZ, Empty FRC/FTC, Open World Infinite), Robot/Tag/Camera POV views, and live 3D Map & Depth layers.",
    },
    sections: [
      {
        id: "optional-environment",
        heading: "Unified Results Workspace: Field ▾ Environments, 3D Map, Depth & Camera POV",
        html: `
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
</div>`,
        media: [
          {
            file: "demo-field-orbit.gif",
            alt: "Orbit the official 3D FRC 2026 REBUILT field with 32 official AprilTags, Hubs, Bumps, Trenches, and yellow FUEL balls",
            badge: "Walkthrough · 2026 REBUILT Field",
            caption: "Walkthrough — Orbit the official 16.541 × 8.069 m FRC 2026 REBUILT™ 3D field with all 32 official AprilTags.",
          },
          {
            file: "demo-field-viewpoints.gif",
            alt: "Cycle between FRC 2026 REBUILT Field, Robot Space, Hub Tag #20 Space, and Camera POV",
            badge: "Walkthrough · Viewpoints",
            caption: "Walkthrough — Switch cleanly between 2026 REBUILT Field, Robot Space, Tag Space (Hub #20), and Camera POV.",
          },
          {
            file: "demo-3d-measure.gif",
            alt: "Interactive 3D Tape Measure tool on the official 2026 REBUILT field showing dual metric/imperial distance and ΔX/ΔY/ΔZ readout",
            badge: "Walkthrough · 3D Measure (M)",
            caption: "Walkthrough — Press M or click Measure to snap onto AprilTags, Robot, field CAD, or Floor for live 3D, 2D & ΔXYZ distances.",
          },
          {
            file: "ui-localization-robot.webp",
            alt: "Atlas 3D Localization Robot Space view showing camera frustums and local coordinate frame",
            badge: "Robot Space",
            caption: "Robot Space displaying mounted camera frustums, FLU coordinate axes, and live target sightlines.",
          },
        ],
      },
      {
        id: "coordinate-conventions",
        heading: "WPILib FLU vs. Optical Camera Coordinates",
        html: `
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
</div>`,
      },
      {
        id: "pnp-ambiguity-fusion",
        heading: "Multi-Tag PnP, Single-Tag IPPE Ambiguity, IMU Heading Fusion & Pose Estimator Tuning",
        html: `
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
</div>`,
        code: {
          title: "Dynamic Vision Std-Dev Fusion in WPILib SwerveDrivePoseEstimator",
          tabs: [
            {
              lang: "java",
              label: "VisionFusion.java",
              code: `import edu.wpi.first.math.Matrix;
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
}`,
            },
          ],
        },
      },
      {
        id: "depth-3d-studio",
        heading: "Results Depth & 3D Map Layer: Dense grid_b64 Unprojection, Stereo Physics & PLY Export",
        html: `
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
</ul>`,
        media: [
          {
            file: "demo-depth-split.gif",
            alt: "Inspect live 2D Turbo depth and 3D depth point cloud inside the unified Results workspace",
            badge: "Walkthrough · Live Depth",
            caption: "Walkthrough — Inspect the live 2D Turbo Depth Map and 3D Depth point cloud directly inside the unified Results scene.",
          },
          {
            file: "demo-results-split.gif",
            alt: "Switch Field environments in the unified Results Field dropdown (FRC 2026 REBUILT, FTC 2027 BIOBUZZ, Open World Infinite)",
            badge: "Walkthrough · Field Environments",
            caption: "Walkthrough — Use the integrated Field ▾ dropdown to switch cleanly between FRC 2026 REBUILT, FTC 2027 BIOBUZZ, Empty Fields, and Open World Infinite.",
          },
          {
            file: "ui-depth3d.webp",
            alt: "Atlas unified Results workspace showing live 3D Depth cloud and 2D Turbo depth preview",
            badge: "Results · 3D Depth",
            caption: "Unified Results workspace displaying live metric Depth point clouds and 2D Turbo depth preview alongside Field localization.",
          },
        ],
        code: {
          title: "Exported ASCII PLY Point Cloud Structure",
          tabs: [
            {
              lang: "bash",
              label: "raze-front-depth-3d-map.ply",
              code: `ply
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
-0.3910 0.1845 -1.6185 50 186 221`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "atlas-led-studio",
    section: "atlas",
    title: "LED Studio, Named Animation Library & Graph LED Control",
    lead: "Author named 16-LED animations in LED Studio, save them directly to Raze, and trigger or queue them cleanly from any Daedalus graph (`eidos:led.play`) or PDLib with strict single-winner arbitration.",
    keywords: [
      "led studio",
      "led",
      "eidos:led.play",
      "named animations",
      "queue",
      "arbitration",
      "pixel painter",
      "timeline",
      "zones",
      "effects",
      "ring",
      "strip",
      "matrix",
      "lemnos.lights",
      "priority",
      "rgbw",
    ],
    heroMedia: {
      file: "ui-led-studio.webp",
      alt: "Atlas Pro LED Studio with ring simulator, effect controls, named animations library, and timeline",
      badge: "Live Atlas UI",
      caption: "Atlas LED Studio showing live hardware preview, named animation library, global brightness scale, queue status strip, and timeline authoring.",
    },
    sections: [
      {
        id: "studio-features",
        heading: "Authoring Named Animations & Graph-Driven LED Control",
        html: `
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
</div>`,
        media: [
          {
            file: "demo-led-studio.gif",
            alt: "Animated walkthrough of Pro LED Studio 16-LED ring patterns, Alliance Split, Timeline, and live Apply",
            badge: "Walkthrough · LED Studio",
            caption: "Walkthrough — Preview Rainbow Wave, Comet, and Alliance Split shaders on the 16-LED ring, inspect Timeline sequencing, and Apply live to hardware.",
          },
        ],
        code: {
          title: "PDLib Robot Code & CLI Equivalent for LED Ring Control",
          tabs: [
            {
              lang: "java",
              label: "Java (PDLib LedRing)",
              code: `import ca.pd.lib.LedRing;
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
}`,
            },
            {
              lang: "bash",
              label: "CLI Equivalent: Dark Mode",
              code: `# Immediately blank the LED ring during optical calibration or pit inspection
atlas leds raze-front dark`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "atlas-dashboards",
    section: "atlas",
    title: "Elastic, Glass & NetworkTables 4 Streaming",
    lead: "Zero-config /CameraPublisher discovery, FMS 4 Mbps radio bandwidth budgeting, and AdvantageScope 3D Field struct streaming.",
    keywords: [
      "elastic",
      "glass",
      "nt4",
      "networktables",
      "camerapublisher",
      "mjpeg",
      "advantagescope",
      "stream",
      "fps",
      "bandwidth",
      "fms",
      "dashboard",
    ],
    sections: [
      {
        id: "camerapublisher",
        heading: "Zero-Config /CameraPublisher Discovery & FMS 4 Mbps Bandwidth Budget",
        html: `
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
</div>`,
        media: [
          {
            file: "demo-telemetry-grid.gif",
            alt: "Animated walkthrough of Telemetry Grid Drive and Vision dashboards, Topics drawer, and live hardware charts",
            badge: "Walkthrough · Telemetry Grid",
            caption: "Walkthrough — Monitor Drive & Vision dashboards in Telemetry Grid, add live topics/widgets, and inspect high-rate hardware charts with crosshair hover.",
          },
        ],
        visual: {
          id: "elasticCameraPublisher",
          caption: "Figure 8 — Automatic /CameraPublisher stream announcement and FMS-safe bandwidth throttling to Elastic, Glass, and AdvantageScope.",
        },
        code: {
          title: "NT4 /CameraPublisher Topics & AdvantageScope Struct Logging",
          tabs: [
            {
              lang: "json",
              label: "NT4 Published Keys",
              code: `{
  "/CameraPublisher/raze-front-cam0/streams": [
    "mjpg:http://raze-front.local:5800/stream/cam0?width=480&fps=15&quality=60"
  ],
  "/CameraPublisher/raze-front-cam0/mode": "480x300 MJPEG 15 fps",
  "/CameraPublisher/raze-front-cam0/connected": true,
  "/HeliOS/raze-front/apriltag-live/fps": 100.0,
  "/HeliOS/raze-front/apriltag-live/tag_count": 2,
  "/HeliOS/raze-front/apriltag-live/robot_pose3d": "<WPILib Pose3d struct>"
}`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "atlas-diagnostics",
    section: "atlas",
    title: "Diagnostics, Live Logs & Crash Telemetry",
    lead: "Inspect live systemd journals, supply rails, thermal throttling, dropped frames, and export selective local diagnostics bundles (.zip) for rapid offline pit triage and support.",
    keywords: [
      "diagnostics",
      "logs",
      "journal",
      "journalctl",
      "zip",
      "bundle",
      "export",
      "pstore",
      "watchdog",
      "telemetry",
      "health",
      "thermal",
      "power",
      "triage",
      "troubleshoot",
    ],
    heroMedia: {
      file: "ui-diagnostics.webp",
      alt: "Atlas Diagnostics workspace with live service logs, system vitals, and export bundle",
      badge: "Live Atlas UI",
      caption: "Atlas Diagnostics panel streaming live Lemnos, Styx, Daedalus, and Orion journals alongside board vitals and 1-click bundle export.",
    },
    sections: [
      {
        id: "one-click-bundle",
        heading: "Live Diagnostics in Atlas UI (System ▾ → Logs & Hardware) & Selective Bundle Export",
        html: `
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
</div>`,
        media: [
          {
            file: "demo-diagnostics-bundle.gif",
            alt: "Open System menu Logs to inspect live systemd unit logs and export a 1-click Diagnostics Bundle (.zip)",
            badge: "Walkthrough · Logs & Diagnostics",
            caption: "Walkthrough — Open System ▾ → Logs to inspect real-time systemd unit output and export a 1-click offline Diagnostics Bundle (.zip).",
          },
        ],
        visual: {
          id: "diagnosticsFlow",
          caption: "Figure 9 — Diagnostics collection flow across Lemnos, Styx, Daedalus, Orion, and kernel pstore.",
        },
      },
      {
        id: "offline-triage-and-sharing",
        heading: "Offline Pit Triage Checklist & Sharing Bundles for Support",
        html: `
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
</div>`,
        code: {
          title: "CLI Equivalent: Quick Offline Triage on an Exported Diagnostics Bundle",
          tabs: [
            {
              lang: "bash",
              label: "CLI: Inspect ZIP Offline",
              code: `# Unzip the local support archive into a working folder
unzip atlas-diagnostics-raze-front-1739218400000.zip -d ./triage-q42

# 1. Check board summary, active slot, and failed systemd units
jq '{id, slots, units: [.units[]? | select(.state != "active")]}' \\
  ./triage-q42/hardware/raze-front-hardware.json

# 2. Scan board journals for brownouts, watchdog events, or Styx/Daedalus errors
grep -Ei "brownout|undervolt|watchdog|rollback|error|panic|dropped" \\
  ./triage-q42/device-logs/raze-front-logs.txt | tail -n 40

# 3. Check Atlas Desktop failed RPCs or UI errors
grep -Ei "err|fail|timeout" ./triage-q42/atlas-logs/atlas.log | tail -n 30`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "atlas-cli",
    section: "atlas",
    title: "Atlas CLI Reference (`atlas`)",
    lead: "Scriptable command-line workflows for headless pit automation, fleet OTA updates, verified USB bootloader flashing, A/B slot control, Orion gateways, and continuous health monitoring.",
    keywords: [
      "cli",
      "atlas ls",
      "atlas flash",
      "atlas slots",
      "atlas doctor",
      "atlas controller",
      "atlas gateway",
      "atlas tunnel",
      "atlas rollback",
      "atlas console",
      "atlas usb-boot",
      "atlas image",
      "atlas leds",
    ],
    sections: [
      {
        id: "cli-commands",
        heading: "Complete Command Reference",
        html: `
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
</div>`,
        code: {
          title: "Common Pit Automation, Fleet OTA & Gateway Workflows",
          tabs: [
            {
              lang: "bash",
              label: "Fleet Inspection & OTA",
              code: `# 1. List every Raze and SystemCore on the robot network (JSON for scripts)
atlas ls --json | jq '.[] | {id, shown, version, reach}'

# 2. Verify an image manifest and SHA-256 digest before touching the fleet
atlas image helios-raze-2027.1.img.xz

# 3. Install into inactive slot, trial-boot, verify health, and confirm
atlas slots raze-front install helios-raze-2027.1.img.xz
atlas slots raze-front list
atlas last-boot raze-front --json

# 4. Run continuous pit network/USB health monitor for 60 seconds
atlas doctor --watch 60`,
            },
            {
              lang: "bash",
              label: "Recovery Flash & Backup",
              code: `# Back up /data (calibrations + pipelines + models) before a full wipe
atlas flash --backup-data ./pit-backup-raze-front --device raze-front

# Reboot a running Raze straight into USB bootloader mode remotely
atlas usb-boot raze-front

# Flash the board: a running one keeps /data; one in USB boot (or with --fresh) is replaced whole, /data included
atlas flash --image helios-raze-2027.1.img.xz --device raze-front`,
            },
            {
              lang: "bash",
              label: "Pit Gateway & Remote Tunnel",
              code: `# Share a USB-tethered board with a second pit laptop on the local LAN
atlas gateway --lan --port 9210

# From the second laptop, query and control boards through the pit gateway
atlas ls --gateway 192.168.1.42:9210

# Forward a single robot board across an isolated subnet to localhost:9210
atlas tunnel 10.42.19.11 --listen 127.0.0.1:9210`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "atlas-troubleshooting",
    section: "atlas",
    title: "Troubleshooting & Emergency Recovery",
    lead: "Fast symptom-to-root-cause decision matrices for pit emergencies: discovery, power brownouts, AprilTag jitter, stereo depth dropouts, AI latency, and A/B slot / USB bootloader recovery.",
    keywords: [
      "troubleshooting",
      "recovery",
      "brownout",
      "not found",
      "jitter",
      "no tags",
      "rollback",
      "usb",
      "bootloader",
      "dhcp",
      "fms",
      "stereo",
      "sbs",
      "tflite",
    ],
    sections: [
      {
        id: "symptom-matrix",
        heading: "Pit Symptom → Root Cause → Immediate Fix Matrix",
        html: `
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
</div>`,
      },
    ],
  },
];
