import type { DocPage } from "../types";

export const CONTROLLER_PAGES: DocPage[] = [
  {
    id: "systemcore-setup",
    section: "controllers",
    title: "WPILib SystemCore Setup & HeliOS Installation",
    lead: "FIRST / WPILib's 2027 robot controller — install Prometheus Orion/HeliOS services non-destructively via Atlas, use local /run/orion/orion.sock zero-copy SHM, and monitor live vitals.",
    keywords: ["systemcore", "wpilib", "2027", "atlas controller", "shm", "orion.sock", "can-fd", "install"],
    heroMedia: {
      file: "systemcore-hero.webp",
      alt: "Official WPILib SystemCore robot controller 3D CAD render",
      caption: "WPILib SystemCore (FIRST / WPILib's 2027 robot controller) — supported natively in Atlas with non-destructive package installation and zero-copy Orion SHM.",
      badge: "WPILib Controller",
    },
    sections: [
      {
        id: "systemcore-install",
        heading: "Installing Prometheus Packages on SystemCore",
        html: `
<div class="pd-callout info">
  <div class="pd-callout-title">Never Reflash SystemCore's OS</div>
  WPILib SystemCore is FIRST / WPILib's official 2027 robot controller — never overwrite its base OS image! Atlas installs and upgrades Prometheus Orion/HeliOS services as clean, removable packages directly over the network.
</div>
<ol class="pd-steps">
  <li>Connect SystemCore to your robot switch or laptop; Atlas discovers it automatically under <em>Controllers</em>.</li>
  <li>Click <strong>Install Prometheus Package</strong> in the SystemCore workspace (or run <code>atlas controller install</code> from the CLI).</li>
  <li>Once installed, robot code using <a href="#pdlib-install" data-nav-page="pdlib-install">PDLib (<code>PDLib-2027.json</code>)</a> automatically binds to <code>/run/orion/orion.sock</code> for zero-copy shared-memory rings with sub-millisecond latency.</li>
</ol>`,
        code: {
          title: "Manage SystemCore packages and attached boards from Atlas CLI",
          tabs: [
            {
              lang: "bash",
              label: "Atlas CLI",
              code: `# Check SystemCore controller status & installed Prometheus services
atlas controller status

# Install or upgrade Prometheus Orion/HeliOS runtime packages cleanly
atlas controller install

# List available product packages or remove cleanly
atlas controller products
atlas controller remove`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "systemcore-fleet",
    section: "controllers",
    title: "Managing Camera Fleets Behind SystemCore",
    lead: "Discover, monitor, update, and flash Raze cameras connected behind SystemCore's gateway using Atlas UI, atlas controller boards, atlas gateway, and atlas tunnel.",
    keywords: ["systemcore", "fleet", "gateway", "tunnel", "boards", "atlas controller", "multi-camera"],
    sections: [
      {
        id: "gateway-and-tunnels",
        heading: "Seamless Fleet Access Through SystemCore",
        html: `
<p>On competition robots where Raze cameras sit on SystemCore's internal Ethernet or USB bus, SystemCore acts as an <strong>Orion Gateway</strong> so Atlas on your driver-station laptop can discover, inspect, stream, and flash every board behind it without rewiring:</p>
<ul>
  <li><strong>In Atlas UI:</strong> Open your SystemCore controller card to view live CAN-FD health, voltage rails, and every camera attached behind its gateway in one unified tree.</li>
  <li><strong>In Atlas CLI:</strong> Pass <code>--gateway orion+tcp://10.TE.AM.2:9210</code> to <code>atlas ls</code>, <code>atlas flash</code>, or <code>atlas doctor</code> — or use <code>atlas tunnel</code> to forward a remote gateway onto a local port.</li>
</ul>`,
        code: {
          title: "List, flash, and tunnel boards behind a SystemCore gateway",
          tabs: [
            {
              lang: "bash",
              label: "Atlas CLI",
              code: `# List all boards visible behind SystemCore
atlas controller boards

# Flash a specific Raze board behind SystemCore's gateway
atlas controller flash --device 0123456789abcdef --image helios-raze-2026.1.0.img.xz

# Or tunnel SystemCore's Orion gateway to your laptop's localhost:9210
atlas tunnel orion+tcp://10.12.34.2:9210 --port 9210
atlas ls --gateway orion+tcp://127.0.0.1:9210`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "roborio-integration",
    section: "controllers",
    title: "roboRIO Integration & Networking",
    lead: "Connect Raze cameras to 2026 roboRIO robots using PDLib-2026.json (linuxathena), orion+tcp://, NT4 bridging, and FMS bandwidth budgets.",
    keywords: ["roborio", "2026", "linuxathena", "PDLib-2026.json", "nt4", "bandwidth", "orion+tcp"],
    sections: [
      {
        id: "roborio-setup",
        heading: "Using Raze + PDLib on roboRIO (2026)",
        html: `
<ol class="pd-steps">
  <li><strong>Install VendorDep:</strong> Add <code>vendordeps/PDLib-2026.json</code> (which bundles <code>linuxathena</code> native JNI/C++ libraries plus desktop simulation binaries).</li>
  <li><strong>Configure Team Number on Raze:</strong> Open <em>Board → Orion &amp; NT4</em> in Atlas and enter your team number so Raze publishes <code>/CameraPublisher</code> to your roboRIO at <code>10.TE.AM.2:5810</code>.</li>
  <li><strong>Construct Devices by Name or Static IP:</strong> In robot code, <code>new Raze("raze-front")</code> or <code>new Raze("10.12.34.11")</code> automatically connects over <code>orion+tcp://</code> on port <code>:9200</code> with background reconnects.</li>
  <li><strong>Keep FMS Radio Clean:</strong> Orion binary pose topics consume &lt; 60 Kbps per camera; cap driver MJPEG preview streams to <code>640×480 @ 15 FPS</code> (<code>?fps=15</code>) to stay comfortably under the 4 Mbps FMS radio limit.</li>
</ol>`,
      },
    ],
  },
  {
    id: "usb-stereo-cameras",
    section: "controllers",
    title: "USB UVC & Side-by-Side Stereo Cameras",
    lead: "Plug in hot-plug USB UVC monocular or synchronized side-by-side stereo cameras for secondary views and live metric 3D stereo depth reconstruction.",
    keywords: ["usb", "uvc", "stereo", "side-by-side", "sbs", "yuyv", "mjpg", "stereo-depth-live", "stereo-mapping-3d-live"],
    sections: [
      {
        id: "usb-stereo-steps",
        heading: "Hot-Plug Discovery & Side-by-Side Stereo Setup",
        html: `
<p>Plug any UVC monocular camera or synchronized side-by-side stereo camera (e.g. <code>2560×720</code> or <code>2560×800</code> MJPG/YUYV) into Raze's USB host port or a SystemCore USB port. Styx enumerates it automatically with zero reboot.</p>
<ol class="pd-steps">
  <li>Open <strong>Board → Cameras</strong> and pick the double-width stereo resolution/FPS mode.</li>
  <li>Open <strong>Board → Pipelines</strong> and select the <code>stereo-depth-live</code> or <code>stereo-mapping-3d-live</code> preset — which runs <code>eidos:stereo.split_sbs</code> → <code>eidos:depth.stereo</code> → live Robot &amp; Field Space point clouds.</li>
  <li>Switch to <strong>Localization → Robot Space</strong> to inspect live metric depth point clouds and point counts in real time.</li>
</ol>`,
        visual: {
          id: "stereoSlam",
          caption: "Figure 7 — Side-by-side stereo splitting through SGBM disparity into Robot & Field Space 3D maps.",
        },
      },
    ],
  },
  {
    id: "prometheus-photonvision",
    section: "controllers",
    title: "Prometheus PhotonVision (Our Fork)",
    lead: "Our maintained Prometheus Dynamics fork of PhotonVision — native Atlas/Orion management, A/B slot switching on Raze & SystemCore, shared calibrations & mounts, and full LED ring support.",
    keywords: ["prometheus photonvision", "photonvision", "fork", "slots", "orion", "atlas", "calibration", "led ring", "elastic"],
    sections: [
      {
        id: "fork-differences",
        heading: "How Prometheus PhotonVision Differs from Upstream PhotonVision",
        html: `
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
</div>`,
      },
    ],
  },
  {
    id: "limelight-interop",
    section: "controllers",
    title: "Connecting a Limelight to HeliOS",
    lead: "Pull Limelight's :5800 MJPEG stream via styx.mjpeg_source, ingest NT4 botpose_wpiblue / botpose_orb_wpiblue via helios.nt4_limelight_source, and fuse Limelight + Raze + IMU.",
    keywords: ["limelight", "megatag", "botpose_wpiblue", "botpose_orb_wpiblue", "mjpeg_source", "nt4_limelight_source", "fusion"],
    sections: [
      {
        id: "limelight-setup-steps",
        heading: "Step-by-Step Limelight Integration",
        html: `
<ol class="pd-steps">
  <li><strong>Share one NT4 broker:</strong> Confirm your Limelight and Raze boards all point to your robot controller's NT4 server (<code>10.TE.AM.2:5810</code>).</li>
  <li><strong>Ingest Limelight 6-DOF poses into HeliOS:</strong> In Atlas <em>Pipelines → Graph</em>, drop <code>helios.nt4_limelight_source</code> and set <code>table = "limelight"</code> (or your custom Limelight name like <code>limelight-front</code>). HeliOS reads <code>botpose_wpiblue</code> / MegaTag2 (<code>botpose_orb_wpiblue</code>), checks <code>min_tags</code> &amp; <code>max_ambiguity</code>, and outputs a timestamped <code>Pose</code>.</li>
  <li><strong>Optional — Pull Raw MJPEG Video:</strong> Drop <code>styx.mjpeg_source</code> with <code>url = "http://limelight.local:5800"</code> if you want to run custom Eidos CV operators centrally on Limelight's video feed.</li>
  <li><strong>Fuse with Raze &amp; IMU:</strong> Wire your native Raze pose, <code>helios.nt4_limelight_source</code>, and <code>helios.orion_imu_source</code> into <code>eidos:localization.multi_pose_fuse</code> for one unified, glitch-free robot pose.</li>
</ol>`,
        code: {
          title: "Node parameters for Limelight NT4 Pose & MJPEG ingestion",
          tabs: [
            {
              lang: "json",
              label: "Pipeline Params",
              code: `{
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
}`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "mixed-fleet-architecture",
    section: "controllers",
    title: "Multi-Camera & Mixed-Fleet Architecture",
    lead: "Design 360° zero-blind-spot localization rigs combining 2–4 Raze cameras, SystemCore, Prometheus PhotonVision, and Limelight.",
    keywords: ["multi-camera", "mixed fleet", "fusion", "multi_pose_fuse", "360", "rig", "topology"],
    sections: [
      {
        id: "mixed-fleet-topology",
        heading: "Distributed Pose Fusion Topology",
        html: `<p>On a multi-camera robot, let each coprocessor run AprilTag detection locally at full frame rate, then either fuse all poses on-board in <code>eidos:localization.multi_pose_fuse</code> OR drain every camera's <code>PoseSignal</code> directly in your robot's PDLib pose-estimator loop:</p>`,
        visual: {
          id: "multiSourceFusion",
          caption: "Figure 8 — Multi-camera + Limelight + Prometheus PhotonVision + Orion IMU fusion topology.",
        },
      },
    ],
  },
];
