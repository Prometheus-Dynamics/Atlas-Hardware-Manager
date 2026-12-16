import type { DocPage } from "../types";

export const CONTROLLER_PAGES: DocPage[] = [
  {
    id: "systemcore-setup",
    section: "controllers",
    title: "WPILib SystemCore Setup & HeliOS Installation",
    lead: "FIRST / WPILib's 2027 robot controller — install Prometheus Orion/HeliOS services non-destructively via Atlas, use local /run/orion/orion.sock zero-copy SHM, verify package lifecycle, and monitor live vitals.",
    keywords: [
      "systemcore",
      "wpilib",
      "2027",
      "atlas controller",
      "status",
      "install",
      "products",
      "ipk",
      "shm",
      "orion.sock",
      "zero-copy",
      "can-fd",
      "systemd",
      "failover",
    ],
    heroMedia: {
      file: "systemcore-hero.webp",
      alt: "Official WPILib SystemCore robot controller 3D CAD render",
      caption:
        "WPILib SystemCore (FIRST / WPILib's 2027 robot controller) — supported natively in Atlas with non-destructive .ipk package installation and zero-copy Orion SHM.",
      badge: "WPILib Controller",
    },
    sections: [
      {
        id: "systemcore-install",
        heading: "Install & Manage Prometheus Packages in Atlas UI (Non-Destructive)",
        html: `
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
<p>For scripted pit installs or headless SSH setups, use the <strong>CLI Equivalent</strong> commands below:</p>`,
        code: {
          title: "CLI Equivalent — atlas controller status, install, products & remove",
          tabs: [
            {
              lang: "bash",
              label: "CLI Transcript",
              code: `# 1. Check SystemCore controller status before installation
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
removed helios-stereo-bridge from 10.12.34.2`,
            },
            {
              lang: "json",
              label: "Status --json Output",
              code: `// $ atlas controller status 10.12.34.2 --json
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
}`,
            },
          ],
        },
      },
      {
        id: "systemcore-lifecycle",
        heading: "Package Lifecycle & Runtime Service Verification",
        html: `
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
</ul>`,
        code: {
          title: "CLI Equivalent — verify live SystemCore services, sockets, and gateway health",
          tabs: [
            {
              lang: "bash",
              label: "Service Checks",
              code: `# Verify all Prometheus units and local SHM socket on SystemCore
ssh systemcore@10.12.34.2 'systemctl is-active oriond lemnosd orion-gateway helios-api && ls -la /run/orion/orion.sock'
# active
# active
# active
# active
# srw-rw---- 1 root orion 0 Mar 14 15:40 /run/orion/orion.sock

# Check for zero failed background units (part of competition board-check)
ssh systemcore@10.12.34.2 'systemctl --failed --no-pager'

# Verify CLI health gate in CI / pit script (exit code 0 + gateway=true)
atlas controller status 10.12.34.2 --json | jq -e '.orion.gateway == true and .orion.state == "running"'`,
            },
          ],
        },
      },
      {
        id: "systemcore-shm-transport",
        heading: "Zero-Copy Local Orion SHM vs Ethernet & USB Links",
        html: `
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
</div>`,
      },
    ],
  },
  {
    id: "systemcore-fleet",
    section: "controllers",
    title: "Managing Camera Fleets Behind SystemCore",
    lead: "Discover, monitor, update, and flash Raze cameras connected behind SystemCore's gateway using Atlas UI, atlas controller boards, atlas controller flash, and atlas tunnel.",
    keywords: [
      "systemcore",
      "fleet",
      "gateway",
      "tunnel",
      "boards",
      "flash",
      "atlas controller",
      "multi-camera",
      "boot rom",
      "poe",
    ],
    sections: [
      {
        id: "gateway-and-tunnels",
        heading: "Manage & Flash Attached Raze Boards Through SystemCore in Atlas UI",
        html: `
<p>On competition robots where Raze cameras sit behind SystemCore on an internal Ethernet switch or USB hub, SystemCore runs an <strong>Orion Gateway</strong> so Atlas on your driver-station laptop can discover, calibrate, update, and recover Boot-ROM boards without pulling bellypans or rewiring cables:</p>
<ol class="pd-steps">
  <li><strong>Open SystemCore in Atlas UI:</strong> Select your SystemCore under <strong>Controllers</strong> in the left sidebar to see live CAN-FD bus health, input voltage rails, CPU thermals, and every Raze camera attached behind its gateway in one hierarchical tree.</li>
  <li><strong>Configure Running Cameras Directly:</strong> Click any attached Raze in the sidebar or controller list to open its full 5-tab Atlas workbench (<strong>Overview</strong>, <strong>Cameras &amp; Pipelines</strong>, <strong>Results</strong>, <strong>Calibration</strong>, and <strong>System ▾</strong> for <strong>Hardware</strong>, <strong>Network &amp; NT4</strong>, <strong>Files &amp; Models</strong>, <strong>Logs</strong>, <strong>Updates &amp; Slots</strong>, and <strong>Terminal</strong>).</li>
  <li><strong>Flash Boot-ROM Boards Remotely:</strong> Any Raze sitting in USB Boot mode behind SystemCore appears with a <strong>Flash</strong> button — select your signed <code>helios-raze-*.img.xz</code> image and Atlas streams and verifies it cleanly through SystemCore's gateway.</li>
</ol>
<p>For automated pit scripts or routed shop VLANs, use the <strong>CLI Equivalent</strong> commands below (<code>atlas controller flash</code> returns deterministic exit codes: <code>0</code> verified success, <code>1</code> transport/write failure, <code>2</code> invalid arguments, <code>3</code> zero or ambiguous boards requiring <code>--device &lt;port | serial&gt;</code>):</p>`,
        code: {
          title: "CLI Equivalent — list, flash, and tunnel boards behind SystemCore",
          tabs: [
            {
              lang: "bash",
              label: "Gateway CLI Transcript",
              code: `# 1. List all boards in USB boot / recovery behind SystemCore's Orion gateway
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
$ atlas doctor --gateway orion+tcp://127.0.0.1:9210`,
            },
            {
              lang: "json",
              label: "Boards --json Output",
              code: `// $ atlas controller boards orion+tcp://10.12.34.2:9200 --json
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
}`,
            },
          ],
        },
      },
      {
        id: "fleet-network-power",
        heading: "Recommended Robot Switch, Static IP & Power Plan",
        html: `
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
</div>`,
      },
    ],
  },
  {
    id: "roborio-integration",
    section: "controllers",
    title: "roboRIO Integration & Networking",
    lead: "Connect Raze cameras to 2026 roboRIO 1 & 2 robots using PDLib-2026.json (linuxathena), orion+tcp://, NT4 bridging, FMS port compliance, and 4 Mbps radio bandwidth budgets.",
    keywords: [
      "roborio",
      "2026",
      "linuxathena",
      "PDLib-2026.json",
      "nt4",
      "fms",
      "bandwidth",
      "orion+tcp",
      "firewall",
      "ports",
    ],
    sections: [
      {
        id: "roborio-setup",
        heading: "Using Raze + PDLib on roboRIO (2026 Season)",
        html: `
<p>On 2026 FRC robots running NI roboRIO 1 or roboRIO 2, Raze cameras connect directly to your robot Ethernet switch and stream binary 6-DOF pose and IMU topics to robot code over <code>orion+tcp://</code> (port <code>:9200</code>) while simultaneously publishing <code>/CameraPublisher</code> streams to NetworkTables 4 (<code>:5810</code>).</p>
<ol class="pd-steps">
  <li><strong>Install VendorDep:</strong> Drop <code>vendordeps/PDLib-2026.json</code> into your GradleRIO project. It bundles native <code>linuxathena</code> ARMv7 libraries for roboRIO alongside x86-64/ARM64 desktop simulation binaries.</li>
  <li><strong>Configure Team Number &amp; Static IP on Raze in Atlas UI:</strong> Select your Raze under <strong>Boards &amp; Sensors</strong> → open <strong>System ▾ → Network &amp; NT4</strong>, enter your FRC team number (e.g. <code>1234</code> → roboRIO NT4 server <code>10.12.34.2:5810</code>), and assign static IP <code>10.12.34.11</code>.</li>
  <li><strong>Construct Devices by Static IP or Hostname:</strong> In robot code, <code>new Raze("10.12.34.11")</code> (preferred for competition) or <code>new Raze("raze-front")</code> opens a non-blocking background Rust Orion client on port <code>:9200</code> with automatic reconnects across brownouts.</li>
  <li><strong>Feed Your Pose Estimator Deterministically:</strong> Call <code>poseSig.refresh()</code> inside <code>robotPeriodic()</code> (50 Hz) or your 250 Hz odometry notifier, guard with <code>isFresh(0.15)</code>, and pass the hardware capture timestamp directly to <code>SwerveDrivePoseEstimator.addVisionMeasurement()</code>.</li>
</ol>`,
        code: {
          title: "roboRIO 2026 non-blocking Raze pose fusion (Java & C++20)",
          tabs: [
            {
              lang: "java",
              label: "Java (GradleRIO)",
              code: `import ca.pd.lib.PDLib;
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
}`,
            },
            {
              lang: "cpp",
              label: "C++20 (WPILib)",
              code: `#include <pdlib/raze.hpp>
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
};`,
            },
          ],
        },
      },
      {
        id: "roborio-network-ports",
        heading: "FMS Port Compliance & 4 Mbps Radio Bandwidth Budget",
        html: `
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
</div>`,
      },
    ],
  },
  {
    id: "usb-stereo-cameras",
    section: "controllers",
    title: "USB UVC & Side-by-Side Stereo Cameras",
    lead: "Plug in hot-plug USB UVC monocular or hardware-synchronized side-by-side stereo cameras for secondary views, obstacle avoidance, and live metric 3D depth reconstruction.",
    keywords: [
      "usb",
      "uvc",
      "stereo",
      "side-by-side",
      "sbs",
      "yuyv",
      "mjpg",
      "baseline",
      "rectification",
      "sgbm",
      "stereo-depth-live",
      "stereo-mapping-3d-live",
    ],
    sections: [
      {
        id: "usb-stereo-steps",
        heading: "Hot-Plug Discovery, USB Bandwidth & Hardware Sync",
        html: `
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
</ol>`,
        visual: {
          id: "stereoSlam",
          caption: "Figure 7 — Side-by-side stereo splitting and BM/SGBM disparity on the picture as it comes (not rectified yet) into 3D points.",
        },
      },
      {
        id: "usb-stereo-calibration",
        heading: "Stereo Depth Accuracy & Pipeline Tuning",
        html: `
<p>The board computes depth on the picture as it comes, so depth is accurate near the centre on a wide lens; the picture is not rectified yet.</p>
<p>Accurate metric stereo depth depends on calibrated stereo extrinsics (left-to-right rotation <code>R</code> and baseline translation <code>B</code>) so epipolar lines align within <strong>&lt; 0.5 px</strong> vertically. Depth error scales quadratically with range:</p>
<p><code>σ_Z = (Z² / (f · B)) · σ_d</code> — where <code>Z</code> is target distance (m), <code>f</code> is focal length (px), <code>B</code> is stereo baseline (m), and <code>σ_d</code> is sub-pixel disparity noise (~0.15–0.25 px).</p>
<ul>
  <li><strong>Choose Baseline for Your Range:</strong> A <code>60 mm</code> baseline excels from <code>0.35 m</code> to <code>3.5 m</code> (intake &amp; scoring alignment); a <code>120 mm</code> baseline halves depth error at <code>4–7 m</code> while raising minimum close-focus range.</li>
  <li><strong>Pick BM vs SGBM by Frame Budget:</strong> On bare-metal Raze (1T verified), <code>320×240</code> Stereo BM runs at <strong>163.3 FPS</strong> (<code>6.12 ms</code>) and SGBM at <strong>64.1 FPS</strong> (<code>15.61 ms</code>); <code>640×360</code> runs <strong>47.4 FPS</strong> (BM) and <strong>19.1 FPS</strong> (SGBM). Use BM for fast game-piece centroiding and SGBM when smooth obstacle surfaces matter.</li>
</ul>`,
        code: {
          title: "Side-by-side stereo split & SGBM metric depth pipeline parameters",
          tabs: [
            {
              lang: "json",
              label: "stereo-depth-live Params",
              code: `{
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
}`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "prometheus-photonvision",
    section: "controllers",
    title: "Prometheus PhotonVision (Our Fork)",
    lead: "Our maintained Prometheus Dynamics fork of PhotonVision — native Atlas/Orion management, A/B slot switching on Raze & SystemCore, hardware-accelerated Styx capture, shared calibrations & mounts, and full NT4 compatibility.",
    keywords: [
      "prometheus photonvision",
      "photonvision",
      "fork",
      "slots",
      "styx",
      "orion",
      "atlas",
      "nt4",
      "migration",
      "daedalus",
      "calibration",
      "led ring",
      "elastic",
    ],
    sections: [
      {
        id: "fork-differences",
        heading: "How Prometheus PhotonVision Differs from Stock Upstream PhotonVision",
        html: `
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
<p>In stock PhotonVision, frames pass through generic user-space capture queues where software timestamps can drift by <code>4–12 ms</code> under CPU load. In Prometheus PhotonVision, Styx owns the physical sensor directly, timestamps every global-shutter frame at hardware start-of-exposure, performs hardware-accelerated format conversion, and hands frames to PhotonVision with sub-millisecond capture-to-pipeline handoff. Your existing <code>PhotonPoseEstimator</code> immediately benefits from tighter latency compensation without changing a line of robot code.</p>`,
      },
      {
        id: "photonvision-nt4-compat",
        heading: "NT4 Schema Compatibility & Step-by-Step Migration Checklist",
        html: `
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
</ol>`,
      },
      {
        id: "daedalus-vs-photonvision",
        heading: "When to Use Native Daedalus / HeliOS vs Prometheus PhotonVision Fork",
        html: `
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
</div>`,
      },
    ],
  },
  {
    id: "limelight-interop",
    section: "controllers",
    title: "Connecting a Limelight to HeliOS",
    lead: "Ingest Limelight NT4 MegaTag / MegaTag2 poses via helios.nt4_limelight_source, pull :5800 MJPEG video via styx.mjpeg_source, compensate NT4 latency, and fuse Limelight + Raze + IMU into one unified robot pose.",
    keywords: [
      "limelight",
      "megatag",
      "megatag2",
      "botpose_wpiblue",
      "botpose_orb_wpiblue",
      "robot_orientation_set",
      "mjpeg_source",
      "nt4_limelight_source",
      "latency",
      "fusion",
    ],
    sections: [
      {
        id: "limelight-setup-steps",
        heading: "NT4 MegaTag / MegaTag2 Schema Ingestion",
        html: `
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
</ol>`,
      },
      {
        id: "limelight-latency-megatag2",
        heading: "MegaTag2 Gyro Feeding, Latency Compensation & Rejection Gates",
        html: `
<div class="pd-callout warn">
  <div class="pd-callout-title">Mandatory for MegaTag2: Publish <code>robot_orientation_set</code> Every Loop</div>
  MegaTag2 (<code>botpose_orb_wpiblue</code>) constrains the PnP solver using your robot's fused gyro heading. You <strong>must</strong> publish <code>[yawDeg, yawRateDegPerSec, pitchDeg, pitchRate, rollDeg, rollRate]</code> to <code>/&lt;table&gt;/robot_orientation_set</code> at ≥ 50 Hz AND reject MegaTag2 poses whenever robot angular velocity exceeds <code>720 deg/s</code> (fast spin causes NT4 gyro-to-shutter skew).
</div>
<ul>
  <li><strong>Latency Compensation:</strong> HeliOS reads the NT4 atomic entry timestamp (synchronized to the robot controller's FPGA clock), subtracts <code>totalLatencyMs</code> (capture + pipeline + NT4 flush), and stamps the resulting <code>Pose</code> in the exact same timebase as Raze's Orion poses.</li>
  <li><strong>Dynamic Covariance Scaling:</strong> Never feed Limelight single-tag detections with fixed low standard deviations at 4.5 m. Scale <code>xyStdDev</code> quadratically with <code>avgTagDist</code> and set <code>thetaStdDev = 999.0 rad</code> on MegaTag2 (since MegaTag2 already depends on your gyro yaw — feeding its yaw back into your gyro creates a positive-feedback drift loop!).</li>
</ul>`,
        code: {
          title: "Limelight NT4 pipeline configuration & MegaTag2 gyro orientation feed",
          tabs: [
            {
              lang: "json",
              label: "Pipeline Params",
              code: `{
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
}`,
            },
            {
              lang: "java",
              label: "Java MegaTag2 Feed",
              code: `import edu.wpi.first.networktables.DoubleArrayPublisher;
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
    lead: "Engineer 360° zero-blind-spot FRC localization rigs combining 2–4 Raze cameras, SystemCore, USB stereo depth, Prometheus PhotonVision, and Limelight with tight clock sync and multi-camera extrinsic verification.",
    keywords: [
      "multi-camera",
      "mixed fleet",
      "fusion",
      "multi_pose_fuse",
      "360",
      "rig",
      "topology",
      "clock sync",
      "clock offset",
      "extrinsic",
      "pit checklist",
    ],
    sections: [
      {
        id: "mixed-fleet-topology",
        heading: "Distributed Pose Fusion & 2–4 Camera Rig Topologies",
        html: `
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
</div>`,
        visual: {
          id: "multiSourceFusion",
          caption: "Figure 8 — Multi-camera Raze + USB Stereo + Limelight + Prometheus PhotonVision + Orion IMU time-synchronized fusion topology.",
        },
      },
      {
        id: "mixed-fleet-sync-calibration",
        heading: "Clock Offset Estimation, NT4 Latency Alignment & Multi-Camera Extrinsics",
        html: `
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
</ol>`,
        code: {
          title: "Multi-camera PDLib + Limelight/PV unified WPILib pose estimator loop",
          tabs: [
            {
              lang: "java",
              label: "Java Multi-Cam Fusion",
              code: `import ca.pd.lib.PDLib;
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
}`,
            },
          ],
        },
      },
      {
        id: "mixed-fleet-pit-checklist",
        heading: "Competition Pit & Pre-Match Multi-Controller Checklist",
        html: `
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
</div>`,
      },
    ],
  },
];
