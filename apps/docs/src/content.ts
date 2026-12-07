import { DIAGRAMS, type DiagramId } from "./diagrams";

export type CodeTab = {
  lang: string;
  label: string;
  code: string;
};

export type DocSection = {
  id: string;
  heading: string;
  html: string;
  diagram?: { id: DiagramId; caption: string };
  code?: { title?: string; tabs: CodeTab[] };
};

export type DocPage = {
  id: string;
  num: string;
  group: "Platform" | "SDK & Vision" | "Studios & Telemetry";
  title: string;
  lead: string;
  keywords: string[];
  sections: DocSection[];
};

export const DOC_PAGES: DocPage[] = [
  {
    id: "overview",
    num: "01",
    group: "Platform",
    title: "Prometheus Dynamics Overview",
    lead: "One coherent robotics stack spanning Atlas, HeliOS, Raze, SystemCore, and PDLib — engineered for low-latency 6-DOF localization, stereo depth, and match-ready reliability.",
    keywords: ["architecture", "atlas", "helios", "raze", "systemcore", "pdlib", "orion", "nt4", "getting started"],
    sections: [
      {
        id: "ecosystem-map",
        heading: "Ecosystem Architecture",
        html: `
<p>The Prometheus Dynamics platform splits responsibilities cleanly across five components so each layer stays deterministic, inspectable, and zero-setup in the pits:</p>
<div class="pd-grid">
  <div class="pd-card"><h4>Atlas</h4><p>Desktop and on-board web cockpit for finding, flashing, calibrating, tuning, and diagnosing every device on the robot.</p></div>
  <div class="pd-card"><h4>HeliOS</h4><p>Immutable A/B Linux OS for vision coprocessors with Styx camera capture, Eidos pipelines, and automatic Orion/NT4 publishing.</p></div>
  <div class="pd-card"><h4>Raze</h4><p>Dedicated robotics vision hardware running HeliOS with global-shutter cameras, IMU, status LED ring, and PoE/USB-C connectivity.</p></div>
  <div class="pd-card"><h4>SystemCore</h4><p>Next-generation WPILib robot controller with CAN-FD, native Orion transport, hardware vitals, and integrated NT4 broker.</p></div>
  <div class="pd-card"><h4>PDLib</h4><p>Ergonomic robot SDK for Java, C++20, Python, and Rust that turns Orion poses, telemetry, and LED animations into one-line calls.</p></div>
</div>`,
        diagram: {
          id: "architecture",
          caption: "Figure 1 — End-to-end data plane connecting SystemCore, Raze (HeliOS), Orion/NT4, Atlas, and Elastic.",
        },
      },
      {
        id: "first-bringup",
        heading: "5-Minute Bench Bring-Up",
        html: `
<ol class="pd-steps">
  <li><strong>Power &amp; connect:</strong> Plug your Raze board or SystemCore controller into Ethernet or USB. Atlas discovers devices automatically via Orion and mDNS with no host drivers required.</li>
  <li><strong>Flash or verify slot:</strong> If a board boots into recovery or needs a release update, open the device in Atlas and flash a signed HeliOS image into the inactive A/B slot.</li>
  <li><strong>Calibrate cameras &amp; mount:</strong> Open <em>Calibration</em> to capture ChArUco intrinsics, then enter your FLU camera mount offset in <em>Localization</em>.</li>
  <li><strong>Activate a pipeline:</strong> Pick an AprilTag, stereo depth, or multi-source fusion preset in <em>Pipelines</em> and confirm live detections in the 3D Field view.</li>
  <li><strong>Consume in robot code:</strong> Add PDLib to your SystemCore project and feed fused <code>Pose3d</code> measurements straight into your drivetrain pose estimator.</li>
</ol>
<div class="pd-callout ok">
  <div class="pd-callout-title">Offline-First Guarantee</div>
  This exact documentation site is bundled inside Atlas (Desktop and On-Board Web on port <code>:5800</code>) so every diagram, API snippet, and calibration procedure stays available at competition venues with zero internet access.
</div>`,
      },
    ],
  },
  {
    id: "atlas",
    num: "02",
    group: "Platform",
    title: "Atlas Hardware Manager",
    lead: "Find, flash, update, watch, and recover every board on your bench or robot from one native desktop app or directly in any browser on port 5800.",
    keywords: ["atlas", "fleet", "discovery", "flashing", "slots", "web mode", "command palette", "telemetry grid", "logs"],
    sections: [
      {
        id: "fleet-discovery",
        heading: "Zero-Setup Fleet Discovery",
        html: `
<p>Atlas continuously listens for Orion peers, USB link-local devices, removable SD/eMMC disks, and boot-ROM recovery targets in the background. Every command runs asynchronously so a stalled cable or rebooting coprocessor never freezes the UI.</p>
<ul>
  <li><strong>Unified Sidebar:</strong> Groups live hardware into <em>Controllers</em> (SystemCore), <em>Boards &amp; Sensors</em> (Raze / HeliOS nodes), <em>Bootloaders</em>, <em>Offline</em>, and <em>Disks</em>.</li>
  <li><strong>Command Palette (<code>Ctrl+K</code> / <code>⌘K</code>):</strong> Jump instantaneously to any board tab, tool, local NT4 toggle, or LED locate pulse from anywhere in the app.</li>
  <li><strong>Pop-Out Windows:</strong> Detach any board terminal, live camera stream, or Telemetry Grid onto a second monitor during match testing.</li>
</ul>`,
      },
      {
        id: "flashing-slots",
        heading: "A/B Slots, Updates & Recovery",
        html: `
<p>HeliOS boards maintain dual root partitions (Slot A and Slot B). When you install an OS update through Atlas:</p>
<ol class="pd-steps">
  <li>Atlas verifies the image signature against your trusted keys in <em>Settings → Security</em>.</li>
  <li>The new image writes to the <strong>inactive slot</strong> while the active slot remains untouched.</li>
  <li>The board reboots into a <strong>trial boot</strong>. If Orion fails to report healthy before the watchdog expires, the bootloader automatically rolls back to the last known-good slot.</li>
</ol>
<div class="pd-callout info">
  <div class="pd-callout-title">On-Board Web Cockpit (:5800)</div>
  Every HeliOS board serves the full Atlas web bundle at <code>http://&lt;board-hostname&gt;.local:5800</code>. On a single standalone board it adapts into a focused single-device cockpit; on a multi-board robot network it exposes the full Fleet Hub automatically.
</div>`,
      },
    ],
  },
  {
    id: "helios-raze",
    num: "03",
    group: "Platform",
    title: "HeliOS & Raze Vision",
    lead: "Deterministic Linux imaging, Styx hardware-accelerated camera capture, and the Eidos node-graph vision engine.",
    keywords: ["helios", "raze", "styx", "eidos", "pipelines", "isp", "exposure", "apriltag", "mjpeg"],
    sections: [
      {
        id: "styx-cameras",
        heading: "Styx Camera & ISP Studio",
        html: `
<p>Open a Raze board's <strong>Cameras</strong> workspace to configure sensor resolution, frame rate, exposure, gain, white balance, and hardware rotation in real time.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Recommended Competition Value</th><th>Why It Matters</th></tr></thead>
    <tbody>
      <tr><td><code>exposure_us</code></td><td><code>800 – 2500 µs</code> (manual)</td><td>Eliminates motion blur on AprilTags while spinning at high angular rates.</td></tr>
      <tr><td><code>gain</code></td><td><code>2.0 – 8.0 dB</code></td><td>Compensates for short manual exposure without introducing shutter drag.</td></tr>
      <tr><td><code>fps</code></td><td><code>60 – 120 Hz</code></td><td>Lowers end-to-end latency and feeds denser poses into the drivetrain filter.</td></tr>
      <tr><td><code>ae_mode</code></td><td><code>Manual</code> for tags · <code>Auto</code> for driver view</td><td>Prevents arena spotlights from blowing out fiducial contrast mid-match.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "eidos-pipelines",
        heading: "Eidos Visual Pipeline Graph",
        html: `
<p>The <strong>Pipelines</strong> tab lets you compose, inspect, and hot-deploy vision graphs without restarting the board. Each node reports per-stage frame timing directly on the canvas.</p>
<ul>
  <li><strong>Capture &amp; Ingestion:</strong> Native CSI/USB <code>styx.camera</code>, external HTTP <code>styx.mjpeg_source</code>, and stereo splitter <code>eidos:stereo.split_sbs</code>.</li>
  <li><strong>Detection &amp; Depth:</strong> <code>eidos:apriltag</code> (36h11 / 16h5), color blob/retroreflective pipelines, <code>eidos:depth.stereo_sgbm</code>, and 3D point-cloud builders.</li>
  <li><strong>Localization &amp; Fusion:</strong> Single-camera PnP, multi-tag field solvers, and <code>eidos:localization.multi_pose_fuse</code> for combining native cameras with PhotonVision, Limelight, Orion poses, and IMU data.</li>
</ul>`,
      },
    ],
  },
  {
    id: "systemcore",
    num: "04",
    group: "Platform",
    title: "SystemCore & Orion Networking",
    lead: "Manage your WPILib SystemCore controller, inspect real-time rail voltages and CAN-FD health, and route Orion + NT4 traffic seamlessly.",
    keywords: ["systemcore", "wpilib", "orion", "can-fd", "nt4", "networking", "vitals", "robot controller"],
    sections: [
      {
        id: "systemcore-workspace",
        heading: "SystemCore Cockpit in Atlas",
        html: `
<p>Selecting a SystemCore controller in Atlas opens a unified hardware cockpit with:</p>
<ul>
  <li><strong>Live 3D Hardware &amp; IMU Orientation:</strong> Real-time SystemCore CAD model synchronized to the onboard IMU quaternion with smooth interpolation.</li>
  <li><strong>Power &amp; Thermal Vitals:</strong> Input bus voltage, regulator rails, CPU/NPU load, core temperatures, and brownout history.</li>
  <li><strong>CAN-FD &amp; Bus Health:</strong> Live bus utilization, error-frame counters, and device discovery across every CAN-FD interface.</li>
  <li><strong>Package Deployment:</strong> Install or upgrade Prometheus services directly over Orion without reflashing the SystemCore OS image.</li>
</ul>`,
      },
      {
        id: "orion-nt4-config",
        heading: "Orion & NT4 Team Configuration",
        html: `
<p>Every board exposes an <strong>Orion &amp; NT4</strong> tab where you assign the FRC team number (e.g. <code>1234</code> → <code>10.12.34.2</code>), hostname, and NT4 server endpoint. For bench work without a robot controller, toggle <strong>Local Atlas NT4 Server</strong> in <em>Settings</em> or via <code>Ctrl+K</code> to bind a full NT4 broker on <code>0.0.0.0:5810</code>.</p>`,
        code: {
          title: "Verify Orion & NT4 endpoints from the board terminal",
          tabs: [
            {
              lang: "bash",
              label: "Shell",
              code: `# Inspect active Orion identity, hostname, and bound interfaces
orion-ctl status

# Confirm NT4 server reachability on port 5810
nc -zv 10.12.34.2 5810

# List published CameraPublisher streams
orion-ctl topics --prefix /CameraPublisher`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib",
    num: "05",
    group: "SDK & Vision",
    title: "PDLib SDK (Java, C++20, Python, Rust)",
    lead: "Zero-ceremony bindings for consuming fused 6-DOF vision poses, subscribing to Orion telemetry, and driving LED Studio patterns from robot code.",
    keywords: ["pdlib", "java", "cpp", "c++20", "python", "rust", "sdk", "pose estimator", "swerve", "code"],
    sections: [
      {
        id: "signal-lifecycle",
        heading: "Signal & Pose Lifecycle",
        html: `
<p>PDLib bridges Orion's low-latency binary streams and WPILib's NT4 struct topics into strongly typed objects with synchronized FPGA timestamps. You never write manual byte parsers or poll blocking sockets inside <code>robotPeriodic()</code>.</p>`,
        diagram: {
          id: "pdlibLifecycle",
          caption: "Figure 2 — PDLib clock-synchronized signal lifecycle from Raze/Orion into robot code and dashboards.",
        },
      },
      {
        id: "vision-pose-fusion",
        heading: "Consuming Fused 6-DOF Vision Poses",
        html: `
<p>Feed timestamp-compensated vision measurements directly into your drivetrain's <code>SwerveDrivePoseEstimator</code> (or equivalent) with dynamic standard deviations based on tag count and distance:</p>`,
        code: {
          title: "Consume Raze / HeliOS fused Pose3d measurements",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `import ca.prometheusdynamics.pdlib.OrionClient;
import ca.prometheusdynamics.pdlib.VisionPoseSubscriber;
import edu.wpi.first.math.VecBuilder;
import edu.wpi.first.math.estimator.SwerveDrivePoseEstimator;

public class VisionSubsystem {
  private final OrionClient orion = OrionClient.connectDefault();
  private final VisionPoseSubscriber fusedPose =
      orion.subscribeVisionPose("raze-front", "localization/fused_pose");

  public void updateEstimator(SwerveDrivePoseEstimator estimator) {
    for (var sample : fusedPose.drainSamples()) {
      if (sample.tagCount() == 0 || sample.ambiguity() > 0.25) continue;

      double xyStd = 0.08 * Math.pow(sample.avgTagDistanceMeters(), 2) / sample.tagCount();
      double thetaStd = sample.tagCount() >= 2 ? 0.12 : Math.toRadians(35.0);

      estimator.addVisionMeasurement(
          sample.pose3d().toPose2d(),
          sample.fpgaTimestampSeconds(),
          VecBuilder.fill(xyStd, xyStd, thetaStd));
    }
  }
}`,
            },
            {
              lang: "cpp",
              label: "C++20",
              code: `#include <pdlib/orion_client.hpp>
#include <frc/estimator/SwerveDrivePoseEstimator.h>

class VisionSubsystem {
  pdlib::OrionClient orion_{pdlib::OrionClient::ConnectDefault()};
  pdlib::VisionPoseSubscriber fused_{
      orion_.SubscribeVisionPose("raze-front", "localization/fused_pose")};

 public:
  void UpdateEstimator(frc::SwerveDrivePoseEstimator<4>& estimator) {
    for (const auto& sample : fused_.DrainSamples()) {
      if (sample.tag_count == 0 || sample.ambiguity > 0.25) continue;

      const double d = sample.avg_tag_distance_m;
      const double xy_std = 0.08 * (d * d) / static_cast<double>(sample.tag_count);
      const double th_std = sample.tag_count >= 2 ? 0.12 : 0.61;

      estimator.AddVisionMeasurement(
          sample.pose3d.ToPose2d(),
          units::second_t{sample.fpga_timestamp_s},
          {xy_std, xy_std, th_std});
    }
  }
};`,
            },
            {
              lang: "python",
              label: "Python",
              code: `from pdlib import OrionClient

class VisionSubsystem:
    def __init__(self) -> None:
        self.orion = OrionClient.connect_default()
        self.fused = self.orion.subscribe_vision_pose("raze-front", "localization/fused_pose")

    def update_estimator(self, estimator) -> None:
        for sample in self.fused.drain_samples():
            if sample.tag_count == 0 or sample.ambiguity > 0.25:
                continue
            xy_std = 0.08 * (sample.avg_tag_distance_m ** 2) / sample.tag_count
            theta_std = 0.12 if sample.tag_count >= 2 else 0.61
            estimator.addVisionMeasurement(
                sample.pose3d.toPose2d(),
                sample.fpga_timestamp_s,
                (xy_std, xy_std, theta_std),
            )`,
            },
            {
              lang: "rust",
              label: "Rust",
              code: `use pdlib::{OrionClient, VisionPoseSample};

pub fn drain_vision_updates(client: &OrionClient, mut on_pose: impl FnMut(&VisionPoseSample, [f64; 3])) {
    let sub = client.vision_pose("raze-front", "localization/fused_pose");
    for sample in sub.drain_samples() {
        if sample.tag_count == 0 || sample.ambiguity > 0.25 {
            continue;
        }
        let d = sample.avg_tag_distance_m;
        let xy_std = 0.08 * (d * d) / f64::from(sample.tag_count);
        let theta_std = if sample.tag_count >= 2 { 0.12 } else { 0.61 };
        on_pose(&sample, [xy_std, xy_std, theta_std]);
    }
}`,
            },
          ],
        },
      },
      {
        id: "led-triggering",
        heading: "Triggering LED Studio Effects from Code",
        html: `
<p>Design multi-zone animations visually in <strong>Tools → LED Studio</strong>, export the snippet, or trigger preset states over Orion when the robot acquires a game piece or locks onto an AprilTag:</p>`,
        code: {
          title: "Drive Raze LED ring states over PDLib",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `var leds = orion.ledController("raze-front");
leds.setEffect("comet", 0x00E5FF, 0.85);   // Cyan chase while searching
// When target is locked:
leds.setSolid(0x22C55E, 0.90);             // Crisp green lock confirmation`,
            },
            {
              lang: "cpp",
              label: "C++20",
              code: `auto leds = orion_.LedController("raze-front");
leds.SetEffect("comet", 0x00E5FF, 0.85);
leds.SetSolid(0x22C55E, 0.90);`,
            },
            {
              lang: "python",
              label: "Python",
              code: `leds = orion.led_controller("raze-front")
leds.set_effect("comet", 0x00E5FF, brightness=0.85)
leds.set_solid(0x22C55E, brightness=0.90)`,
            },
            {
              lang: "rust",
              label: "Rust",
              code: `let leds = client.led_controller("raze-front");
leds.set_effect("comet", 0x00E5FF, 0.85).await?;
leds.set_solid(0x22C55E, 0.90).await?;`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "calibration-localization",
    num: "06",
    group: "SDK & Vision",
    title: "Camera Calibration & 6-DOF Localization",
    lead: "Achieve sub-centimeter AprilTag pose accuracy by calibrating camera intrinsics with ChArUco boards and verifying 6-DOF FLU mount extrinsics.",
    keywords: ["calibration", "charuco", "aprilgrid", "intrinsics", "extrinsics", "flu", "localization", "field space", "robot space", "tag space"],
    sections: [
      {
        id: "flu-coordinate-system",
        heading: "WPILib FLU Coordinate Frame & Mount Extrinsics",
        html: `
<p>All Atlas 3D workspaces, HeliOS solvers, and PDLib poses use the standard right-handed WPILib / FRC <strong>FLU (Forward-Left-Up)</strong> convention:</p>
<ul>
  <li><strong>+X Forward:</strong> Points toward the front bumper of the robot.</li>
  <li><strong>+Y Left:</strong> Points toward the left side of the robot when facing forward.</li>
  <li><strong>+Z Up:</strong> Points vertically upward from the carpet plane (<code>z = 0</code>).</li>
  <li><strong>Rotations (right-hand rule):</strong> Positive <strong>Roll</strong> tilts right side down; positive <strong>Pitch</strong> tilts nose down; positive <strong>Yaw</strong> rotates counter-clockwise (left).</li>
</ul>`,
        diagram: {
          id: "fluCoordinates",
          caption: "Figure 3 — Robot FLU axes, camera extrinsic mount vector, and the Tag → Robot → Field transform chain.",
        },
      },
      {
        id: "intrinsic-calibration-steps",
        heading: "Step-by-Step Intrinsic Calibration",
        html: `
<ol class="pd-steps">
  <li><strong>Print a rigid target:</strong> Open <em>Calibration Studio</em> on your board and click <em>Print Target</em> to generate a 1:1 scale ChArUco or AprilGrid sheet. Mount it flat on foam core or aluminum plate.</li>
  <li><strong>Set sharp focus &amp; exposure:</strong> Lock manual focus and set exposure so squares are crisp without clipping highlights.</li>
  <li><strong>Capture 18–30 diverse frames:</strong> Tilt the target across all four image corners, near and far, and at ±35° roll/pitch/yaw angles. Watch the coverage heatmap turn green across every quadrant.</li>
  <li><strong>Solve &amp; check RMS error:</strong> Click <em>Solve Intrinsics</em>. Aim for a mean reprojection error below <strong>0.35 px</strong> (under 0.25 px for global-shutter lenses).</li>
  <li><strong>Commit to board:</strong> Click <em>Save Calibration</em>. HeliOS immediately binds the distortion model to that sensor resolution and persists it across reboots.</li>
</ol>`,
      },
      {
        id: "three-3d-spaces",
        heading: "Field Space, Robot Space & Tag Space",
        html: `
<p>Atlas's <strong>Localization</strong> tab gives you three synchronized 3D reference views so you can isolate optical, mount, and field-map errors independently:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>View Mode</th><th>Anchor Origin</th><th>Best Used For</th></tr></thead>
    <tbody>
      <tr><td><strong>Field Space</strong></td><td>Blue alliance right corner (WPILib field origin)</td><td>Verifying full-field robot pose, multi-tag convergence, and 3D environment mapping.</td></tr>
      <tr><td><strong>Robot Space</strong></td><td>Robot center on carpet (<code>0, 0, 0</code>)</td><td>Checking camera mount extrinsics, live stereo depth clouds, and tag rays relative to your chassis.</td></tr>
      <tr><td><strong>Tag Space</strong></td><td>Selected AprilTag plane</td><td>Auditing single-tag PnP stability, tilt/distance residuals, and intrinsic lens distortion without chassis motion.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "interop",
    num: "07",
    group: "SDK & Vision",
    title: "PhotonVision & Limelight Interop",
    lead: "Fuse existing PhotonVision coprocessors, Limelight cameras, external MJPEG streams, and Orion IMUs alongside native Raze cameras inside one unified Eidos graph.",
    keywords: ["photonvision", "limelight", "megatag", "mjpeg", "interop", "multi_pose_fuse", "nt4", "fusion", "imu", "orion"],
    sections: [
      {
        id: "fusion-topology",
        heading: "Multi-Source Fusion Topology",
        html: `
<p>Teams rarely replace every camera on a robot at once. HeliOS treats external vision nodes as first-class pipeline inputs so you can combine Raze global-shutter cameras with existing Limelight or PhotonVision units and SystemCore's IMU in a single deterministic fusion node.</p>`,
        diagram: {
          id: "multiSourceFusion",
          caption: "Figure 4 — Combining native Styx cameras, external MJPEG streams, Limelight, PhotonVision, and Orion IMU into multi_pose_fuse.",
        },
      },
      {
        id: "interop-nodes-reference",
        heading: "Interop & Fusion Pipeline Nodes",
        html: `
<p>Open <strong>Pipelines → Nodes Palette</strong> on any HeliOS board to drag these nodes directly onto the graph canvas:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Category</th><th>Key Parameters</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>styx.mjpeg_source</code></td><td>Capture</td><td><code>url</code>, <code>timeout_ms</code>, <code>reconnect_ms</code></td><td>Ingests any HTTP MJPEG camera stream (e.g. PhotonVision <code>:1182</code> or Limelight <code>:5800</code>) as raw frames for Eidos operators.</td></tr>
      <tr><td><code>helios.nt4_limelight_source</code></td><td>External Pose</td><td><code>nt_table</code> (e.g. <code>limelight</code>), <code>pose_key</code> (<code>botpose_wpiblue</code> / <code>botpose_orb_wpiblue</code>), <code>max_latency_ms</code></td><td>Subscribes to a Limelight NT4 table, validates tag count &amp; latency, and outputs a timestamped <code>Pose3d</code> measurement.</td></tr>
      <tr><td><code>helios.nt4_photonvision_source</code></td><td>External Pose</td><td><code>nt_table</code>, <code>camera_name</code>, <code>max_ambiguity</code></td><td>Ingests PhotonVision NT4 multi-tag / single-tag estimates and filters high-ambiguity flips before fusion.</td></tr>
      <tr><td><code>helios.orion_pose_source</code></td><td>External Pose</td><td><code>peer_id</code>, <code>topic</code>, <code>weight</code></td><td>Pulls a solved pose from a peer Raze board or SystemCore wheel odometry over Orion.</td></tr>
      <tr><td><code>helios.orion_imu_source</code></td><td>Sensor</td><td><code>peer_id</code>, <code>topic</code>, <code>yaw_offset_deg</code></td><td>Streams high-rate IMU heading, pitch, roll, and angular velocity to constrain MegaTag-style heading and reject spinning outliers.</td></tr>
      <tr><td><code>eidos:localization.multi_pose_fuse</code></td><td>Fusion</td><td><code>max_mahalanobis</code>, <code>imu_yaw_weight</code>, <code>latency_comp</code></td><td>Combines N pose sources + optional IMU via inverse-variance weighting and outlier rejection into one clean fused robot pose.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "step-by-step-interop",
        heading: "Step-by-Step: Adding a Limelight or PhotonVision Feed",
        html: `
<ol class="pd-steps">
  <li><strong>Verify shared NT4 server:</strong> Confirm your Raze board, Limelight/PhotonVision node, and SystemCore all point to the same NT4 server IP (<code>10.TE.AM.2</code> on the robot, or Atlas Local NT4 on the bench).</li>
  <li><strong>Drop source nodes:</strong> In Atlas <em>Pipelines</em>, add <code>helios.nt4_limelight_source</code> (set <code>nt_table = "limelight"</code>) and/or <code>helios.nt4_photonvision_source</code> (set <code>camera_name</code>).</li>
  <li><strong>Add IMU heading guard:</strong> Drop <code>helios.orion_imu_source</code> pointing at your SystemCore or primary Raze IMU so heading stays rock-solid even during single-tag glances.</li>
  <li><strong>Wire into <code>eidos:localization.multi_pose_fuse</code>:</strong> Connect all pose outputs and the IMU output into the fusion node, then wire its output to the board's localization sink.</li>
  <li><strong>Deploy &amp; inspect in 3D:</strong> Click <em>Apply</em> and open <em>Localization → Field Space</em> to verify the fused pose tracks smoothly with low residual spread.</li>
</ol>`,
      },
    ],
  },
  {
    id: "stereo-3d",
    num: "08",
    group: "SDK & Vision",
    title: "Stereo Depth & 3D Reconstruction",
    lead: "Generate real-time dense disparity maps and live 3D point clouds using dual synchronized cameras or side-by-side stereo sensors, visualized in both Robot Space and Field Space.",
    keywords: ["stereo", "depth", "sgbm", "point cloud", "3d reconstruction", "split_sbs", "mono-depth-live", "mapping-3d-live"],
    sections: [
      {
        id: "stereo-presets",
        heading: "Built-In Depth & 3D Mapping Presets",
        html: `
<p>Atlas ships four ready-to-run pipeline presets under <strong>Pipelines → Presets</strong>:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Preset</th><th>Primary Operators</th><th>Output Topics &amp; 3D View</th></tr></thead>
    <tbody>
      <tr><td><code>stereo-depth-live</code></td><td><code>styx.camera</code> (or <code>eidos:stereo.split_sbs</code>) → <code>eidos:depth.stereo_sgbm</code></td><td>Live disparity/depth map + Robot Space colored point cloud.</td></tr>
      <tr><td><code>stereo-mapping-3d-live</code></td><td><code>eidos:depth.stereo_sgbm</code> + 6-DOF pose → voxel 3D integrator</td><td>Dense point cloud in Robot Space AND accumulated 3D map in Field Space.</td></tr>
      <tr><td><code>mono-depth-live</code></td><td>Single calibrated camera → monocular depth estimator</td><td>Lightweight single-camera obstacle depth cloud in Robot Space.</td></tr>
      <tr><td><code>mapping-3d-live</code></td><td>Depth cloud + AprilTag/IMU pose fusion → persistent 3D map</td><td>Field-aligned 3D reconstruction for obstacle avoidance and autonomous paths.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "sbs-and-tuning",
        heading: "Side-by-Side Stereo Splitting & Tuning",
        html: `
<p>Many synchronized USB stereo cameras deliver left and right images packed horizontally in one frame (e.g. <code>2560×720</code>). Insert <code>eidos:stereo.split_sbs</code> right after <code>styx.camera</code> to split the frame cleanly into <code>left</code> and <code>right</code> outputs before feeding <code>eidos:depth.stereo_sgbm</code>.</p>
<ul>
  <li><strong>Inspecting Point Clouds:</strong> Switch between <em>Robot Space</em> (egocentric live depth cloud anchored to the chassis) and <em>Field Space</em> (world-anchored accumulated 3D map) in the <em>Localization</em> 3D viewport.</li>
  <li><strong>Live HUD Counter:</strong> The bottom-left 3D HUD displays exact rendered point counts (<code>Depth pts</code> and <code>Map pts</code>) so you can balance voxel decimation against frame rate.</li>
  <li><strong>Baseline &amp; Disparity Tips:</strong> Wider baselines (60–120 mm) improve far-range metric precision beyond 3 m; keep <code>num_disparities</code> a multiple of 16 and enable uniqueness ratio filtering to suppress carpet speckle.</li>
</ul>`,
      },
    ],
  },
  {
    id: "led-studio",
    num: "09",
    group: "Studios & Telemetry",
    title: "LED Studio",
    lead: "Design multi-zone addressable LED animations with live hardware preview, perceptual Gamma 2.2 correction, frame-by-frame Pixel Painter, Timeline baking, and PDLib code export.",
    keywords: ["led", "led studio", "ws2812", "sk6812", "rgbw", "gamma", "timeline", "pixel painter", "segments", "effects"],
    sections: [
      {
        id: "layouts-and-segments",
        heading: "Layouts, Multi-Zone Segments & Color Science",
        html: `
<p>Open <strong>Tools → LED Studio</strong> (or launch it directly from a board's Hardware tab) to drive Raze LED rings or custom robot strips:</p>
<ul>
  <li><strong>4 Geometry Presets:</strong> <em>Ring</em>, <em>Linear Strip</em>, <em>Dual Strip</em> (left/right mirrored chassis rails), and <em>2D Matrix</em>, with automatic pixel-count sync to connected boards.</li>
  <li><strong>Multi-Zone Segments:</strong> Partition a single physical strip into independent address ranges (for example, Pixels <code>0..15</code> = Intake Status, <code>16..47</code> = Elevator Height, <code>48..63</code> = Vision Lock), each running its own effect, palette, speed, and direction.</li>
  <li><strong>15 Procedural Effects:</strong> Solid, Breathe, Rainbow, Comet, Chase, Larson Scanner, Twinkle, Fire, Ocean, Alliance Pulse, Strobe, Progress Bar, VU Meter, Confetti, and Plasma.</li>
  <li><strong>Gamma 2.2 &amp; RGBW Support:</strong> Enable perceptual Gamma 2.2 curves so low-brightness gradients look smooth to the human eye, and toggle RGBW white-channel extraction for SK6812 strips.</li>
</ul>`,
      },
      {
        id: "painter-timeline-export",
        heading: "Pixel Painter, Timeline & Code Export",
        html: `
<ol class="pd-steps">
  <li><strong>Paint custom frames:</strong> Switch to <em>Pixel Painter</em> to click-or-drag individual pixels using FRC alliance swatches, eyedropper, fill, mirror, and full Undo/Redo history.</li>
  <li><strong>Choreograph on the Timeline:</strong> Add keyframes with configurable hold durations and easing curves, scrub interactively, or use <em>Bake Steps (4–24)</em> to flatten procedural effects into editable frames.</li>
  <li><strong>Live Stream (5–30 Hz):</strong> Toggle live hardware output to preview directly on the physical board with real-time FPS telemetry.</li>
  <li><strong>Save or Export:</strong> Save reusable <code>.json</code> show files, or click <em>Export Code</em> to copy ready-to-paste PDLib code in <strong>Java, C++20, Python, or Rust</strong>.</li>
</ol>`,
      },
    ],
  },
  {
    id: "elastic-nt4",
    num: "10",
    group: "Studios & Telemetry",
    title: "Elastic & NT4 /CameraPublisher Streaming",
    lead: "Publish low-bandwidth annotated MJPEG streams over NT4 /CameraPublisher so Elastic Dashboard and Atlas Telemetry Grid discover every camera automatically.",
    keywords: ["elastic", "nt4", "camerapublisher", "mjpeg", "streaming", "dashboard", "bandwidth", "telemetry grid", "5810"],
    sections: [
      {
        id: "camerapublisher-flow",
        heading: "Automatic /CameraPublisher Discovery",
        html: `
<p>Every enabled HeliOS camera or Eidos visualization sink automatically registers standard WPILib <code>/CameraPublisher/&lt;StreamName&gt;</code> entries on the active NT4 broker. Elastic Dashboard discovers these streams with zero manual URL typing.</p>`,
        diagram: {
          id: "elasticCameraPublisher",
          caption: "Figure 5 — HeliOS MJPEG streamer publishing /CameraPublisher metadata to NT4 for Elastic Dashboard and Atlas Telemetry Grid.",
        },
      },
      {
        id: "elastic-setup-steps",
        heading: "Connecting Elastic Dashboard in 4 Steps",
        html: `
<ol class="pd-steps">
  <li><strong>Set your NT4 server:</strong> On each Raze board (<em>Orion &amp; NT4</em> tab), set your team number so HeliOS publishes to SystemCore's NT4 server (or enable <em>Local Atlas NT4 Server</em> on port <code>5810</code> when testing on a laptop).</li>
  <li><strong>Enable stream publishing:</strong> In <em>Cameras</em> or <em>Pipelines</em>, verify the output stream's <em>Publish to /CameraPublisher</em> toggle is active and pick a concise stream name (e.g. <code>FrontTags</code> or <code>DriverCam</code>).</li>
  <li><strong>Configure Elastic:</strong> In Elastic Dashboard, set the Team Number (or <code>127.0.0.1</code> for local bench testing) and wait for the green NT4 status pill.</li>
  <li><strong>Drag the widget:</strong> Open the NT4 tree in Elastic, expand <code>/CameraPublisher/FrontTags</code>, and drag it onto your driver layout.</li>
</ol>
<div class="pd-callout">
  <div class="pd-callout-title">FMS 4 Mbps Bandwidth Budget</div>
  Keep driver MJPEG streams at <code>640×480 @ 15–20 FPS</code> with JPEG quality <code>45–60</code> (~0.6–1.1 Mbps per stream). Vision AprilTag pipelines always run internally at full sensor resolution and frame rate on the Raze board regardless of the preview stream's downscale setting.
</div>`,
        code: {
          title: "Inspect /CameraPublisher topic layout",
          tabs: [
            {
              lang: "json",
              label: "NT4 Schema",
              code: `{
  "/CameraPublisher/FrontTags/streams": [
    "mjpg:http://raze-front.local:5801/stream.mjpg",
    "mjpg:http://10.12.34.11:5801/stream.mjpg"
  ],
  "/CameraPublisher/FrontTags/description": "Raze Front AprilTag Overlay",
  "/CameraPublisher/FrontTags/mode": "640x480 MJPEG 20 fps",
  "/CameraPublisher/FrontTags/connected": true
}`,
            },
          ],
        },
      },
    ],
  },
];
