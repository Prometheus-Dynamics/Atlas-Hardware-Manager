(function(){let e=document.createElement(`link`).relList;if(e&&e.supports&&e.supports(`modulepreload`))return;for(let e of document.querySelectorAll(`link[rel="modulepreload"]`))n(e);new MutationObserver(e=>{for(let t of e)if(t.type===`childList`)for(let e of t.addedNodes)e.tagName===`LINK`&&e.rel===`modulepreload`&&n(e)}).observe(document,{childList:!0,subtree:!0});function t(e){let t={};return e.integrity&&(t.integrity=e.integrity),e.referrerPolicy&&(t.referrerPolicy=e.referrerPolicy),t.credentials=e.crossOrigin===`use-credentials`?`include`:e.crossOrigin===`anonymous`?`omit`:`same-origin`,t}function n(e){if(e.ep)return;e.ep=!0;let n=t(e);fetch(e.href,n)}})();var e=[{id:`overview`,num:`01`,group:`Platform`,title:`Prometheus Dynamics Overview`,lead:`One coherent robotics stack spanning Atlas, HeliOS, Raze, SystemCore, and PDLib — engineered for low-latency 6-DOF localization, stereo depth, and match-ready reliability.`,keywords:[`architecture`,`atlas`,`helios`,`raze`,`systemcore`,`pdlib`,`orion`,`nt4`,`getting started`],sections:[{id:`ecosystem-map`,heading:`Ecosystem Architecture`,html:`
<p>The Prometheus Dynamics platform splits responsibilities cleanly across five components so each layer stays deterministic, inspectable, and zero-setup in the pits:</p>
<div class="pd-grid">
  <div class="pd-card"><h4>Atlas</h4><p>Desktop and on-board web cockpit for finding, flashing, calibrating, tuning, and diagnosing every device on the robot.</p></div>
  <div class="pd-card"><h4>HeliOS</h4><p>Immutable A/B Linux OS for vision coprocessors with Styx camera capture, Eidos pipelines, and automatic Orion/NT4 publishing.</p></div>
  <div class="pd-card"><h4>Raze</h4><p>Dedicated robotics vision hardware running HeliOS with global-shutter cameras, IMU, status LED ring, and PoE/USB-C connectivity.</p></div>
  <div class="pd-card"><h4>SystemCore</h4><p>Next-generation WPILib robot controller with CAN-FD, native Orion transport, hardware vitals, and integrated NT4 broker.</p></div>
  <div class="pd-card"><h4>PDLib</h4><p>Ergonomic robot SDK for Java, C++20, Python, and Rust that turns Orion poses, telemetry, and LED animations into one-line calls.</p></div>
</div>`,diagram:{id:`architecture`,caption:`Figure 1 — End-to-end data plane connecting SystemCore, Raze (HeliOS), Orion/NT4, Atlas, and Elastic.`}},{id:`first-bringup`,heading:`5-Minute Bench Bring-Up`,html:`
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
</div>`}]},{id:`atlas`,num:`02`,group:`Platform`,title:`Atlas Hardware Manager`,lead:`Find, flash, update, watch, and recover every board on your bench or robot from one native desktop app or directly in any browser on port 5800.`,keywords:[`atlas`,`fleet`,`discovery`,`flashing`,`slots`,`web mode`,`command palette`,`telemetry grid`,`logs`],sections:[{id:`fleet-discovery`,heading:`Zero-Setup Fleet Discovery`,html:`
<p>Atlas continuously listens for Orion peers, USB link-local devices, removable SD/eMMC disks, and boot-ROM recovery targets in the background. Every command runs asynchronously so a stalled cable or rebooting coprocessor never freezes the UI.</p>
<ul>
  <li><strong>Unified Sidebar:</strong> Groups live hardware into <em>Controllers</em> (SystemCore), <em>Boards &amp; Sensors</em> (Raze / HeliOS nodes), <em>Bootloaders</em>, <em>Offline</em>, and <em>Disks</em>.</li>
  <li><strong>Command Palette (<code>Ctrl+K</code> / <code>⌘K</code>):</strong> Jump instantaneously to any board tab, tool, local NT4 toggle, or LED locate pulse from anywhere in the app.</li>
  <li><strong>Pop-Out Windows:</strong> Detach any board terminal, live camera stream, or Telemetry Grid onto a second monitor during match testing.</li>
</ul>`},{id:`flashing-slots`,heading:`A/B Slots, Updates & Recovery`,html:`
<p>HeliOS boards maintain dual root partitions (Slot A and Slot B). When you install an OS update through Atlas:</p>
<ol class="pd-steps">
  <li>Atlas verifies the image signature against your trusted keys in <em>Settings → Security</em>.</li>
  <li>The new image writes to the <strong>inactive slot</strong> while the active slot remains untouched.</li>
  <li>The board reboots into a <strong>trial boot</strong>. If Orion fails to report healthy before the watchdog expires, the bootloader automatically rolls back to the last known-good slot.</li>
</ol>
<div class="pd-callout info">
  <div class="pd-callout-title">On-Board Web Cockpit (:5800)</div>
  Every HeliOS board serves the full Atlas web bundle at <code>http://&lt;board-hostname&gt;.local:5800</code>. On a single standalone board it adapts into a focused single-device cockpit; on a multi-board robot network it exposes the full Fleet Hub automatically.
</div>`}]},{id:`helios-raze`,num:`03`,group:`Platform`,title:`HeliOS & Raze Vision`,lead:`Deterministic Linux imaging, Styx hardware-accelerated camera capture, and the Eidos node-graph vision engine.`,keywords:[`helios`,`raze`,`styx`,`eidos`,`pipelines`,`isp`,`exposure`,`apriltag`,`mjpeg`],sections:[{id:`styx-cameras`,heading:`Styx Camera & ISP Studio`,html:`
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
</div>`},{id:`eidos-pipelines`,heading:`Eidos Visual Pipeline Graph`,html:`
<p>The <strong>Pipelines</strong> tab lets you compose, inspect, and hot-deploy vision graphs without restarting the board. Each node reports per-stage frame timing directly on the canvas.</p>
<ul>
  <li><strong>Capture &amp; Ingestion:</strong> Native CSI/USB <code>styx.camera</code>, external HTTP <code>styx.mjpeg_source</code>, and stereo splitter <code>eidos:stereo.split_sbs</code>.</li>
  <li><strong>Detection &amp; Depth:</strong> <code>eidos:apriltag</code> (36h11 / 16h5), color blob/retroreflective pipelines, <code>eidos:depth.stereo_sgbm</code>, and 3D point-cloud builders.</li>
  <li><strong>Localization &amp; Fusion:</strong> Single-camera PnP, multi-tag field solvers, and <code>eidos:localization.multi_pose_fuse</code> for combining native cameras with PhotonVision, Limelight, Orion poses, and IMU data.</li>
</ul>`}]},{id:`systemcore`,num:`04`,group:`Platform`,title:`SystemCore & Orion Networking`,lead:`Manage your WPILib SystemCore controller, inspect real-time rail voltages and CAN-FD health, and route Orion + NT4 traffic seamlessly.`,keywords:[`systemcore`,`wpilib`,`orion`,`can-fd`,`nt4`,`networking`,`vitals`,`robot controller`],sections:[{id:`systemcore-workspace`,heading:`SystemCore Cockpit in Atlas`,html:`
<p>Selecting a SystemCore controller in Atlas opens a unified hardware cockpit with:</p>
<ul>
  <li><strong>Live 3D Hardware &amp; IMU Orientation:</strong> Real-time SystemCore CAD model synchronized to the onboard IMU quaternion with smooth interpolation.</li>
  <li><strong>Power &amp; Thermal Vitals:</strong> Input bus voltage, regulator rails, CPU/NPU load, core temperatures, and brownout history.</li>
  <li><strong>CAN-FD &amp; Bus Health:</strong> Live bus utilization, error-frame counters, and device discovery across every CAN-FD interface.</li>
  <li><strong>Package Deployment:</strong> Install or upgrade Prometheus services directly over Orion without reflashing the SystemCore OS image.</li>
</ul>`},{id:`orion-nt4-config`,heading:`Orion & NT4 Team Configuration`,html:`
<p>Every board exposes an <strong>Orion &amp; NT4</strong> tab where you assign the FRC team number (e.g. <code>1234</code> → <code>10.12.34.2</code>), hostname, and NT4 server endpoint. For bench work without a robot controller, toggle <strong>Local Atlas NT4 Server</strong> in <em>Settings</em> or via <code>Ctrl+K</code> to bind a full NT4 broker on <code>0.0.0.0:5810</code>.</p>`,code:{title:`Verify Orion & NT4 endpoints from the board terminal`,tabs:[{lang:`bash`,label:`Shell`,code:`# Inspect active Orion identity, hostname, and bound interfaces
orion-ctl status

# Confirm NT4 server reachability on port 5810
nc -zv 10.12.34.2 5810

# List published CameraPublisher streams
orion-ctl topics --prefix /CameraPublisher`}]}}]},{id:`pdlib`,num:`05`,group:`SDK & Vision`,title:`PDLib SDK (Java, C++20, Python, Rust)`,lead:`Zero-ceremony bindings for consuming fused 6-DOF vision poses, subscribing to Orion telemetry, and driving LED Studio patterns from robot code.`,keywords:[`pdlib`,`java`,`cpp`,`c++20`,`python`,`rust`,`sdk`,`pose estimator`,`swerve`,`code`],sections:[{id:`signal-lifecycle`,heading:`Signal & Pose Lifecycle`,html:`
<p>PDLib bridges Orion's low-latency binary streams and WPILib's NT4 struct topics into strongly typed objects with synchronized FPGA timestamps. You never write manual byte parsers or poll blocking sockets inside <code>robotPeriodic()</code>.</p>`,diagram:{id:`pdlibLifecycle`,caption:`Figure 2 — PDLib clock-synchronized signal lifecycle from Raze/Orion into robot code and dashboards.`}},{id:`vision-pose-fusion`,heading:`Consuming Fused 6-DOF Vision Poses`,html:`
<p>Feed timestamp-compensated vision measurements directly into your drivetrain's <code>SwerveDrivePoseEstimator</code> (or equivalent) with dynamic standard deviations based on tag count and distance:</p>`,code:{title:`Consume Raze / HeliOS fused Pose3d measurements`,tabs:[{lang:`java`,label:`Java`,code:`import ca.prometheusdynamics.pdlib.OrionClient;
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
}`},{lang:`cpp`,label:`C++20`,code:`#include <pdlib/orion_client.hpp>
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
};`},{lang:`python`,label:`Python`,code:`from pdlib import OrionClient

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
            )`},{lang:`rust`,label:`Rust`,code:`use pdlib::{OrionClient, VisionPoseSample};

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
}`}]}},{id:`led-triggering`,heading:`Triggering LED Studio Effects from Code`,html:`
<p>Design multi-zone animations visually in <strong>Tools → LED Studio</strong>, export the snippet, or trigger preset states over Orion when the robot acquires a game piece or locks onto an AprilTag:</p>`,code:{title:`Drive Raze LED ring states over PDLib`,tabs:[{lang:`java`,label:`Java`,code:`var leds = orion.ledController("raze-front");
leds.setEffect("comet", 0x00E5FF, 0.85);   // Cyan chase while searching
// When target is locked:
leds.setSolid(0x22C55E, 0.90);             // Crisp green lock confirmation`},{lang:`cpp`,label:`C++20`,code:`auto leds = orion_.LedController("raze-front");
leds.SetEffect("comet", 0x00E5FF, 0.85);
leds.SetSolid(0x22C55E, 0.90);`},{lang:`python`,label:`Python`,code:`leds = orion.led_controller("raze-front")
leds.set_effect("comet", 0x00E5FF, brightness=0.85)
leds.set_solid(0x22C55E, brightness=0.90)`},{lang:`rust`,label:`Rust`,code:`let leds = client.led_controller("raze-front");
leds.set_effect("comet", 0x00E5FF, 0.85).await?;
leds.set_solid(0x22C55E, 0.90).await?;`}]}}]},{id:`calibration-localization`,num:`06`,group:`SDK & Vision`,title:`Camera Calibration & 6-DOF Localization`,lead:`Achieve sub-centimeter AprilTag pose accuracy by calibrating camera intrinsics with ChArUco boards and verifying 6-DOF FLU mount extrinsics.`,keywords:[`calibration`,`charuco`,`aprilgrid`,`intrinsics`,`extrinsics`,`flu`,`localization`,`field space`,`robot space`,`tag space`],sections:[{id:`flu-coordinate-system`,heading:`WPILib FLU Coordinate Frame & Mount Extrinsics`,html:`
<p>All Atlas 3D workspaces, HeliOS solvers, and PDLib poses use the standard right-handed WPILib / FRC <strong>FLU (Forward-Left-Up)</strong> convention:</p>
<ul>
  <li><strong>+X Forward:</strong> Points toward the front bumper of the robot.</li>
  <li><strong>+Y Left:</strong> Points toward the left side of the robot when facing forward.</li>
  <li><strong>+Z Up:</strong> Points vertically upward from the carpet plane (<code>z = 0</code>).</li>
  <li><strong>Rotations (right-hand rule):</strong> Positive <strong>Roll</strong> tilts right side down; positive <strong>Pitch</strong> tilts nose down; positive <strong>Yaw</strong> rotates counter-clockwise (left).</li>
</ul>`,diagram:{id:`fluCoordinates`,caption:`Figure 3 — Robot FLU axes, camera extrinsic mount vector, and the Tag → Robot → Field transform chain.`}},{id:`intrinsic-calibration-steps`,heading:`Step-by-Step Intrinsic Calibration`,html:`
<ol class="pd-steps">
  <li><strong>Print a rigid target:</strong> Open <em>Calibration Studio</em> on your board and click <em>Print Target</em> to generate a 1:1 scale ChArUco or AprilGrid sheet. Mount it flat on foam core or aluminum plate.</li>
  <li><strong>Set sharp focus &amp; exposure:</strong> Lock manual focus and set exposure so squares are crisp without clipping highlights.</li>
  <li><strong>Capture 18–30 diverse frames:</strong> Tilt the target across all four image corners, near and far, and at ±35° roll/pitch/yaw angles. Watch the coverage heatmap turn green across every quadrant.</li>
  <li><strong>Solve &amp; check RMS error:</strong> Click <em>Solve Intrinsics</em>. Aim for a mean reprojection error below <strong>0.35 px</strong> (under 0.25 px for global-shutter lenses).</li>
  <li><strong>Commit to board:</strong> Click <em>Save Calibration</em>. HeliOS immediately binds the distortion model to that sensor resolution and persists it across reboots.</li>
</ol>`},{id:`three-3d-spaces`,heading:`Field Space, Robot Space & Tag Space`,html:`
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
</div>`}]},{id:`interop`,num:`07`,group:`SDK & Vision`,title:`PhotonVision & Limelight Interop`,lead:`Fuse existing PhotonVision coprocessors, Limelight cameras, external MJPEG streams, and Orion IMUs alongside native Raze cameras inside one unified Eidos graph.`,keywords:[`photonvision`,`limelight`,`megatag`,`mjpeg`,`interop`,`multi_pose_fuse`,`nt4`,`fusion`,`imu`,`orion`],sections:[{id:`fusion-topology`,heading:`Multi-Source Fusion Topology`,html:`
<p>Teams rarely replace every camera on a robot at once. HeliOS treats external vision nodes as first-class pipeline inputs so you can combine Raze global-shutter cameras with existing Limelight or PhotonVision units and SystemCore's IMU in a single deterministic fusion node.</p>`,diagram:{id:`multiSourceFusion`,caption:`Figure 4 — Combining native Styx cameras, external MJPEG streams, Limelight, PhotonVision, and Orion IMU into multi_pose_fuse.`}},{id:`interop-nodes-reference`,heading:`Interop & Fusion Pipeline Nodes`,html:`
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
</div>`},{id:`step-by-step-interop`,heading:`Step-by-Step: Adding a Limelight or PhotonVision Feed`,html:`
<ol class="pd-steps">
  <li><strong>Verify shared NT4 server:</strong> Confirm your Raze board, Limelight/PhotonVision node, and SystemCore all point to the same NT4 server IP (<code>10.TE.AM.2</code> on the robot, or Atlas Local NT4 on the bench).</li>
  <li><strong>Drop source nodes:</strong> In Atlas <em>Pipelines</em>, add <code>helios.nt4_limelight_source</code> (set <code>nt_table = "limelight"</code>) and/or <code>helios.nt4_photonvision_source</code> (set <code>camera_name</code>).</li>
  <li><strong>Add IMU heading guard:</strong> Drop <code>helios.orion_imu_source</code> pointing at your SystemCore or primary Raze IMU so heading stays rock-solid even during single-tag glances.</li>
  <li><strong>Wire into <code>eidos:localization.multi_pose_fuse</code>:</strong> Connect all pose outputs and the IMU output into the fusion node, then wire its output to the board's localization sink.</li>
  <li><strong>Deploy &amp; inspect in 3D:</strong> Click <em>Apply</em> and open <em>Localization → Field Space</em> to verify the fused pose tracks smoothly with low residual spread.</li>
</ol>`}]},{id:`stereo-3d`,num:`08`,group:`SDK & Vision`,title:`Stereo Depth & 3D Reconstruction`,lead:`Generate real-time dense disparity maps and live 3D point clouds using dual synchronized cameras or side-by-side stereo sensors, visualized in both Robot Space and Field Space.`,keywords:[`stereo`,`depth`,`sgbm`,`point cloud`,`3d reconstruction`,`split_sbs`,`mono-depth-live`,`mapping-3d-live`],sections:[{id:`stereo-presets`,heading:`Built-In Depth & 3D Mapping Presets`,html:`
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
</div>`},{id:`sbs-and-tuning`,heading:`Side-by-Side Stereo Splitting & Tuning`,html:`
<p>Many synchronized USB stereo cameras deliver left and right images packed horizontally in one frame (e.g. <code>2560×720</code>). Insert <code>eidos:stereo.split_sbs</code> right after <code>styx.camera</code> to split the frame cleanly into <code>left</code> and <code>right</code> outputs before feeding <code>eidos:depth.stereo_sgbm</code>.</p>
<ul>
  <li><strong>Inspecting Point Clouds:</strong> Switch between <em>Robot Space</em> (egocentric live depth cloud anchored to the chassis) and <em>Field Space</em> (world-anchored accumulated 3D map) in the <em>Localization</em> 3D viewport.</li>
  <li><strong>Live HUD Counter:</strong> The bottom-left 3D HUD displays exact rendered point counts (<code>Depth pts</code> and <code>Map pts</code>) so you can balance voxel decimation against frame rate.</li>
  <li><strong>Baseline &amp; Disparity Tips:</strong> Wider baselines (60–120 mm) improve far-range metric precision beyond 3 m; keep <code>num_disparities</code> a multiple of 16 and enable uniqueness ratio filtering to suppress carpet speckle.</li>
</ul>`}]},{id:`led-studio`,num:`09`,group:`Studios & Telemetry`,title:`LED Studio`,lead:`Design multi-zone addressable LED animations with live hardware preview, perceptual Gamma 2.2 correction, frame-by-frame Pixel Painter, Timeline baking, and PDLib code export.`,keywords:[`led`,`led studio`,`ws2812`,`sk6812`,`rgbw`,`gamma`,`timeline`,`pixel painter`,`segments`,`effects`],sections:[{id:`layouts-and-segments`,heading:`Layouts, Multi-Zone Segments & Color Science`,html:`
<p>Open <strong>Tools → LED Studio</strong> (or launch it directly from a board's Hardware tab) to drive Raze LED rings or custom robot strips:</p>
<ul>
  <li><strong>4 Geometry Presets:</strong> <em>Ring</em>, <em>Linear Strip</em>, <em>Dual Strip</em> (left/right mirrored chassis rails), and <em>2D Matrix</em>, with automatic pixel-count sync to connected boards.</li>
  <li><strong>Multi-Zone Segments:</strong> Partition a single physical strip into independent address ranges (for example, Pixels <code>0..15</code> = Intake Status, <code>16..47</code> = Elevator Height, <code>48..63</code> = Vision Lock), each running its own effect, palette, speed, and direction.</li>
  <li><strong>15 Procedural Effects:</strong> Solid, Breathe, Rainbow, Comet, Chase, Larson Scanner, Twinkle, Fire, Ocean, Alliance Pulse, Strobe, Progress Bar, VU Meter, Confetti, and Plasma.</li>
  <li><strong>Gamma 2.2 &amp; RGBW Support:</strong> Enable perceptual Gamma 2.2 curves so low-brightness gradients look smooth to the human eye, and toggle RGBW white-channel extraction for SK6812 strips.</li>
</ul>`},{id:`painter-timeline-export`,heading:`Pixel Painter, Timeline & Code Export`,html:`
<ol class="pd-steps">
  <li><strong>Paint custom frames:</strong> Switch to <em>Pixel Painter</em> to click-or-drag individual pixels using FRC alliance swatches, eyedropper, fill, mirror, and full Undo/Redo history.</li>
  <li><strong>Choreograph on the Timeline:</strong> Add keyframes with configurable hold durations and easing curves, scrub interactively, or use <em>Bake Steps (4–24)</em> to flatten procedural effects into editable frames.</li>
  <li><strong>Live Stream (5–30 Hz):</strong> Toggle live hardware output to preview directly on the physical board with real-time FPS telemetry.</li>
  <li><strong>Save or Export:</strong> Save reusable <code>.json</code> show files, or click <em>Export Code</em> to copy ready-to-paste PDLib code in <strong>Java, C++20, Python, or Rust</strong>.</li>
</ol>`}]},{id:`elastic-nt4`,num:`10`,group:`Studios & Telemetry`,title:`Elastic & NT4 /CameraPublisher Streaming`,lead:`Publish low-bandwidth annotated MJPEG streams over NT4 /CameraPublisher so Elastic Dashboard and Atlas Telemetry Grid discover every camera automatically.`,keywords:[`elastic`,`nt4`,`camerapublisher`,`mjpeg`,`streaming`,`dashboard`,`bandwidth`,`telemetry grid`,`5810`],sections:[{id:`camerapublisher-flow`,heading:`Automatic /CameraPublisher Discovery`,html:`
<p>Every enabled HeliOS camera or Eidos visualization sink automatically registers standard WPILib <code>/CameraPublisher/&lt;StreamName&gt;</code> entries on the active NT4 broker. Elastic Dashboard discovers these streams with zero manual URL typing.</p>`,diagram:{id:`elasticCameraPublisher`,caption:`Figure 5 — HeliOS MJPEG streamer publishing /CameraPublisher metadata to NT4 for Elastic Dashboard and Atlas Telemetry Grid.`}},{id:`elastic-setup-steps`,heading:`Connecting Elastic Dashboard in 4 Steps`,html:`
<ol class="pd-steps">
  <li><strong>Set your NT4 server:</strong> On each Raze board (<em>Orion &amp; NT4</em> tab), set your team number so HeliOS publishes to SystemCore's NT4 server (or enable <em>Local Atlas NT4 Server</em> on port <code>5810</code> when testing on a laptop).</li>
  <li><strong>Enable stream publishing:</strong> In <em>Cameras</em> or <em>Pipelines</em>, verify the output stream's <em>Publish to /CameraPublisher</em> toggle is active and pick a concise stream name (e.g. <code>FrontTags</code> or <code>DriverCam</code>).</li>
  <li><strong>Configure Elastic:</strong> In Elastic Dashboard, set the Team Number (or <code>127.0.0.1</code> for local bench testing) and wait for the green NT4 status pill.</li>
  <li><strong>Drag the widget:</strong> Open the NT4 tree in Elastic, expand <code>/CameraPublisher/FrontTags</code>, and drag it onto your driver layout.</li>
</ol>
<div class="pd-callout">
  <div class="pd-callout-title">FMS 4 Mbps Bandwidth Budget</div>
  Keep driver MJPEG streams at <code>640×480 @ 15–20 FPS</code> with JPEG quality <code>45–60</code> (~0.6–1.1 Mbps per stream). Vision AprilTag pipelines always run internally at full sensor resolution and frame rate on the Raze board regardless of the preview stream's downscale setting.
</div>`,code:{title:`Inspect /CameraPublisher topic layout`,tabs:[{lang:`json`,label:`NT4 Schema`,code:`{
  "/CameraPublisher/FrontTags/streams": [
    "mjpg:http://raze-front.local:5801/stream.mjpg",
    "mjpg:http://10.12.34.11:5801/stream.mjpg"
  ],
  "/CameraPublisher/FrontTags/description": "Raze Front AprilTag Overlay",
  "/CameraPublisher/FrontTags/mode": "640x480 MJPEG 20 fps",
  "/CameraPublisher/FrontTags/connected": true
}`}]}}]}],t={architecture:`
<svg class="pd-svg" viewBox="0 0 820 320" role="img" aria-label="Prometheus Dynamics Ecosystem Architecture">
  <defs>
    <marker id="arr-acc" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
    <marker id="arr-cyan" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--cyan)" />
    </marker>
    <marker id="arr-ok" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--ok)" />
    </marker>
  </defs>

  <!-- Background zone: Robot -->
  <rect x="16" y="16" width="510" height="288" rx="8" fill="var(--surface-2)" stroke="var(--border)" stroke-dasharray="5 4" />
  <text x="30" y="38" class="svg-zone">ROBOT NETWORK (10.TE.AM.xx · Ethernet + Orion)</text>

  <!-- SystemCore -->
  <rect x="34" y="56" width="210" height="104" rx="6" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.5" />
  <text x="48" y="80" class="svg-title" fill="var(--accent)">SystemCore</text>
  <text x="48" y="98" class="svg-sub">WPILib Robot Controller</text>
  <rect x="48" y="110" width="182" height="36" rx="4" fill="var(--accent-soft)" stroke="var(--accent)" stroke-opacity="0.45" />
  <text x="58" y="126" class="svg-mono">PDLib (Java / C++20 / Py / Rust)</text>
  <text x="58" y="140" class="svg-tiny">Pose Estimator · CAN-FD · LEDs</text>

  <!-- Raze Coprocessor -->
  <rect x="296" y="56" width="214" height="104" rx="6" fill="var(--surface-1)" stroke="var(--cyan)" stroke-width="1.5" />
  <text x="310" y="80" class="svg-title" fill="var(--cyan)">Raze + HeliOS</text>
  <text x="310" y="98" class="svg-sub">Vision &amp; Localization Coprocessor</text>
  <rect x="310" y="110" width="186" height="36" rx="4" fill="var(--cyan-soft)" stroke="var(--cyan)" stroke-opacity="0.45" />
  <text x="320" y="126" class="svg-mono">Styx Capture · Eidos Graph</text>
  <text x="320" y="140" class="svg-tiny">AprilTag · Stereo 3D · IMU · MJPEG</text>

  <!-- Orion Bus -->
  <rect x="34" y="198" width="476" height="86" rx="6" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.5" />
  <text x="50" y="222" class="svg-title" fill="var(--ok)">Orion Transport &amp; NT4 Bridge</text>
  <text x="50" y="242" class="svg-sub">Typed Actions · Low-Latency Topics · File Transfer · Hardware Vitals · A/B Slot Updates</text>
  <text x="50" y="264" class="svg-mono">Zero-config discovery · /CameraPublisher · NT4 :5810 · On-Board Web :5800</text>

  <!-- Arrows Robot <-> Orion -->
  <line x1="139" y1="160" x2="139" y2="196" stroke="var(--accent)" stroke-width="1.8" marker-start="url(#arr-acc)" marker-end="url(#arr-acc)" />
  <line x1="403" y1="160" x2="403" y2="196" stroke="var(--cyan)" stroke-width="1.8" marker-start="url(#arr-cyan)" marker-end="url(#arr-cyan)" />
  <line x1="246" y1="108" x2="294" y2="108" stroke="var(--ok)" stroke-width="1.8" marker-start="url(#arr-ok)" marker-end="url(#arr-ok)" />
  <text x="270" y="98" text-anchor="middle" class="svg-tiny">6-DOF Pose</text>

  <!-- Driver Station Zone -->
  <rect x="554" y="16" width="250" height="288" rx="8" fill="var(--surface-2)" stroke="var(--border)" stroke-dasharray="5 4" />
  <text x="568" y="38" class="svg-zone">OPERATOR / PIT LAPTOP</text>

  <!-- Atlas -->
  <rect x="572" y="56" width="214" height="110" rx="6" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.5" />
  <text x="586" y="80" class="svg-title" fill="var(--accent)">Atlas Desktop &amp; Web</text>
  <text x="586" y="98" class="svg-sub">Unified Hardware Cockpit</text>
  <text x="586" y="118" class="svg-tiny">• Fleet Discovery &amp; Flashing</text>
  <text x="586" y="134" class="svg-tiny">• Pipelines, 3D Field &amp; Calibration</text>
  <text x="586" y="150" class="svg-tiny">• LED Studio, Logs &amp; Offline Docs</text>

  <!-- Elastic -->
  <rect x="572" y="198" width="214" height="86" rx="6" fill="var(--surface-1)" stroke="var(--purple)" stroke-width="1.5" />
  <text x="586" y="222" class="svg-title" fill="var(--purple)">Elastic Dashboard</text>
  <text x="586" y="240" class="svg-sub">Match-Day Telemetry &amp; Video</text>
  <text x="586" y="262" class="svg-mono">/CameraPublisher + NT4 Topics</text>

  <!-- Cross-zone links -->
  <line x1="512" y1="112" x2="570" y2="112" stroke="var(--accent)" stroke-width="1.8" marker-start="url(#arr-acc)" marker-end="url(#arr-acc)" />
  <line x1="512" y1="242" x2="570" y2="242" stroke="var(--cyan)" stroke-width="1.8" marker-end="url(#arr-cyan)" />
</svg>`,fluCoordinates:`
<svg class="pd-svg" viewBox="0 0 820 300" role="img" aria-label="FLU Coordinate Frame and Camera Mount Extrinsics">
  <defs>
    <marker id="arr-x" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="#ef4444" />
    </marker>
    <marker id="arr-y" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="#22c55e" />
    </marker>
    <marker id="arr-z" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="#3b82f6" />
    </marker>
    <marker id="arr-m" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
  </defs>

  <!-- Left panel: Robot FLU Axes -->
  <rect x="16" y="16" width="420" height="268" rx="8" fill="var(--surface-2)" stroke="var(--border)" />
  <text x="32" y="40" class="svg-zone">ROBOT FRAME (WPILib / FRC Right-Handed FLU)</text>

  <!-- Isometric Chassis Base -->
  <polygon points="120,192 246,154 338,196 212,234" fill="var(--surface-1)" stroke="var(--border-strong)" stroke-width="1.5" />
  <polygon points="120,192 212,234 212,248 120,206" fill="var(--surface-3)" stroke="var(--border)" />
  <polygon points="212,234 338,196 338,210 212,248" fill="var(--surface-3)" stroke="var(--border)" />

  <!-- Robot Origin dot -->
  <circle cx="229" cy="194" r="5" fill="var(--fg)" />
  <text x="172" y="216" class="svg-tiny">Robot Center (0, 0, 0)</text>

  <!-- +X Forward (Red) -->
  <line x1="229" y1="194" x2="348" y2="158" stroke="#ef4444" stroke-width="2.4" marker-end="url(#arr-x)" />
  <text x="352" y="154" class="svg-axis" fill="#ef4444">+X Forward</text>

  <!-- +Y Left (Green) -->
  <line x1="229" y1="194" x2="118" y2="146" stroke="#22c55e" stroke-width="2.4" marker-end="url(#arr-y)" />
  <text x="48" y="142" class="svg-axis" fill="#22c55e">+Y Left</text>

  <!-- +Z Up (Blue) -->
  <line x1="229" y1="194" x2="229" y2="74" stroke="#3b82f6" stroke-width="2.4" marker-end="url(#arr-z)" />
  <text x="238" y="80" class="svg-axis" fill="#3b82f6">+Z Up</text>

  <!-- Camera Mount Block + Extrinsic Vector -->
  <rect x="278" y="102" width="38" height="24" rx="4" fill="var(--accent-soft)" stroke="var(--accent)" stroke-width="1.6" />
  <text x="297" y="118" text-anchor="middle" class="svg-tiny" fill="var(--accent)">CAM</text>
  <line x1="229" y1="194" x2="292" y2="128" stroke="var(--accent)" stroke-width="1.6" stroke-dasharray="4 3" marker-end="url(#arr-m)" />
  <text x="276" y="92" class="svg-mono" fill="var(--accent)">(tx, ty, tz, roll, pitch, yaw)</text>

  <!-- Right panel: Transform Chain -->
  <rect x="454" y="16" width="350" height="268" rx="8" fill="var(--surface-2)" stroke="var(--border)" />
  <text x="470" y="40" class="svg-zone">6-DOF LOCALIZATION TRANSFORM CHAIN</text>

  <rect x="476" y="60" width="306" height="44" rx="5" fill="var(--surface-1)" stroke="var(--cyan)" />
  <text x="490" y="79" class="svg-mono" fill="var(--cyan)">1. Tag Space  T_cam_to_tag</text>
  <text x="490" y="95" class="svg-tiny">SolvePnP SQPnP / IPPE from calibrated intrinsics</text>

  <line x1="629" y1="104" x2="629" y2="124" stroke="var(--fg-muted)" stroke-width="1.6" marker-end="url(#arr-m)" />

  <rect x="476" y="128" width="306" height="44" rx="5" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="490" y="147" class="svg-mono" fill="var(--accent)">2. Robot Space  T_robot_to_cam</text>
  <text x="490" y="163" class="svg-tiny">6-DOF mount extrinsics (FLU meters + degrees)</text>

  <line x1="629" y1="172" x2="629" y2="192" stroke="var(--fg-muted)" stroke-width="1.6" marker-end="url(#arr-m)" />

  <rect x="476" y="196" width="306" height="48" rx="5" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="490" y="216" class="svg-mono" fill="var(--ok)">3. Field Space  T_field_to_robot</text>
  <text x="490" y="233" class="svg-tiny">T_field_tag · (T_cam_tag)⁻¹ · (T_robot_cam)⁻¹</text>

  <text x="476" y="266" class="svg-tiny">Positive Pitch tilts camera nose DOWN · Positive Yaw turns LEFT (CCW)</text>
</svg>`,multiSourceFusion:`
<svg class="pd-svg" viewBox="0 0 820 326" role="img" aria-label="Multi-Camera, PhotonVision, Limelight and IMU Fusion Topology">
  <defs>
    <marker id="arr-f" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
    <marker id="arr-fc" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--cyan)" />
    </marker>
  </defs>

  <!-- Column 1: Sources -->
  <text x="20" y="26" class="svg-zone">INPUT SOURCES (NATIVE + EXTERNAL)</text>

  <rect x="20" y="40" width="234" height="44" rx="5" fill="var(--surface-1)" stroke="var(--cyan)" />
  <text x="32" y="59" class="svg-mono" fill="var(--cyan)">styx.camera / styx.mjpeg_source</text>
  <text x="32" y="75" class="svg-tiny">Raze CSI/USB or external HTTP MJPEG</text>

  <rect x="20" y="96" width="234" height="44" rx="5" fill="var(--surface-1)" stroke="var(--accent)" />
  <text x="32" y="115" class="svg-mono" fill="var(--accent)">helios.nt4_limelight_source</text>
  <text x="32" y="131" class="svg-tiny">Limelight botpose_wpiblue / MegaTag2</text>

  <rect x="20" y="152" width="234" height="44" rx="5" fill="var(--surface-1)" stroke="var(--purple)" />
  <text x="32" y="171" class="svg-mono" fill="var(--purple)">helios.nt4_photonvision_source</text>
  <text x="32" y="187" class="svg-tiny">PhotonVision NT4 camera pose &amp; tags</text>

  <rect x="20" y="208" width="234" height="44" rx="5" fill="var(--surface-1)" stroke="var(--ok)" />
  <text x="32" y="227" class="svg-mono" fill="var(--ok)">helios.orion_pose_source</text>
  <text x="32" y="243" class="svg-tiny">Peer Raze / SystemCore odometry pose</text>

  <rect x="20" y="264" width="234" height="44" rx="5" fill="var(--surface-1)" stroke="var(--border-strong)" />
  <text x="32" y="283" class="svg-mono">helios.orion_imu_source</text>
  <text x="32" y="299" class="svg-tiny">Yaw / Roll / Pitch &amp; angular velocity</text>

  <!-- Middle Processing / Fusion -->
  <rect x="308" y="40" width="170" height="44" rx="5" fill="var(--surface-2)" stroke="var(--cyan)" />
  <text x="320" y="59" class="svg-mono">eidos:apriltag</text>
  <text x="320" y="75" class="svg-tiny">36h11 detect + PnP</text>

  <rect x="308" y="122" width="218" height="148" rx="8" fill="var(--accent-soft)" stroke="var(--accent)" stroke-width="1.8" />
  <text x="322" y="148" class="svg-title" fill="var(--accent)">multi_pose_fuse</text>
  <text x="322" y="166" class="svg-mono">eidos:localization.multi_pose_fuse</text>
  <text x="322" y="190" class="svg-tiny">• Timestamp latency compensation</text>
  <text x="322" y="208" class="svg-tiny">• Ambiguity &amp; Mahalanobis gating</text>
  <text x="322" y="226" class="svg-tiny">• Inverse-variance covariance fusion</text>
  <text x="322" y="244" class="svg-tiny">• IMU heading &amp; tilt constraint</text>

  <!-- Outputs -->
  <rect x="584" y="90" width="216" height="68" rx="6" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.5" />
  <text x="598" y="113" class="svg-title" fill="var(--ok)">Fused Field Pose</text>
  <text x="598" y="131" class="svg-mono">Orion + NT4 Struct Pose3d</text>
  <text x="598" y="147" class="svg-tiny">Consumed by PDLib &amp; SwerveDrive</text>

  <rect x="584" y="188" width="216" height="68" rx="6" fill="var(--surface-1)" stroke="var(--cyan)" stroke-width="1.5" />
  <text x="598" y="211" class="svg-title" fill="var(--cyan)">Atlas 3D &amp; Elastic</text>
  <text x="598" y="229" class="svg-mono">Field Space + Robot Space</text>
  <text x="598" y="245" class="svg-tiny">Live pose, rays &amp; residual HUD</text>

  <!-- Connections -->
  <path d="M 254 62 L 306 62" stroke="var(--cyan)" stroke-width="1.6" marker-end="url(#arr-fc)" />
  <path d="M 393 84 L 393 120" stroke="var(--cyan)" stroke-width="1.6" marker-end="url(#arr-fc)" />
  <path d="M 254 118 C 280 118 282 152 306 152" fill="none" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#arr-f)" />
  <path d="M 254 174 L 306 174" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#arr-f)" />
  <path d="M 254 230 C 280 230 282 210 306 210" fill="none" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#arr-f)" />
  <path d="M 254 286 C 286 286 286 246 306 246" fill="none" stroke="var(--accent)" stroke-width="1.6" marker-end="url(#arr-f)" />

  <path d="M 526 172 C 554 172 554 124 582 124" fill="none" stroke="var(--accent)" stroke-width="1.8" marker-end="url(#arr-f)" />
  <path d="M 526 206 C 554 206 554 222 582 222" fill="none" stroke="var(--cyan)" stroke-width="1.8" marker-end="url(#arr-fc)" />
</svg>`,pdlibLifecycle:`
<svg class="pd-svg" viewBox="0 0 820 220" role="img" aria-label="PDLib Zero-Ceremony Signal Lifecycle">
  <defs>
    <marker id="arr-p" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
    </marker>
  </defs>

  <rect x="20" y="34" width="176" height="152" rx="6" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.5" />
  <text x="34" y="60" class="svg-title" fill="var(--accent)">Robot Code</text>
  <text x="34" y="82" class="svg-mono">Java · C++20</text>
  <text x="34" y="98" class="svg-mono">Python · Rust</text>
  <text x="34" y="128" class="svg-tiny">Declare typed Vision,</text>
  <text x="34" y="144" class="svg-tiny">Telemetry &amp; LED handles</text>
  <text x="34" y="160" class="svg-tiny">with zero boilerplate</text>

  <line x1="196" y1="110" x2="238" y2="110" stroke="var(--accent)" stroke-width="1.8" marker-end="url(#arr-p)" />

  <rect x="242" y="34" width="184" height="152" rx="6" fill="var(--surface-1)" stroke="var(--cyan)" stroke-width="1.5" />
  <text x="256" y="60" class="svg-title" fill="var(--cyan)">PDLib Client</text>
  <text x="256" y="84" class="svg-tiny">• Auto-discovers Orion peers</text>
  <text x="256" y="102" class="svg-tiny">• Clock-syncs timestamps</text>
  <text x="256" y="120" class="svg-tiny">• Converts FLU Pose3d</text>
  <text x="256" y="138" class="svg-tiny">• Lock-free ring buffers</text>
  <text x="256" y="156" class="svg-tiny">• Reconnects automatically</text>

  <line x1="426" y1="110" x2="468" y2="110" stroke="var(--accent)" stroke-width="1.8" marker-end="url(#arr-p)" />

  <rect x="472" y="34" width="152" height="152" rx="6" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.5" />
  <text x="486" y="60" class="svg-title" fill="var(--ok)">Orion / NT4</text>
  <text x="486" y="86" class="svg-mono">orion://raze-1</text>
  <text x="486" y="106" class="svg-mono">nt4://:5810</text>
  <text x="486" y="136" class="svg-tiny">Binary CBOR / Struct</text>
  <text x="486" y="152" class="svg-tiny">framing under 1 ms</text>

  <line x1="624" y1="110" x2="660" y2="110" stroke="var(--accent)" stroke-width="1.8" marker-end="url(#arr-p)" />

  <rect x="664" y="34" width="136" height="152" rx="6" fill="var(--surface-1)" stroke="var(--purple)" stroke-width="1.5" />
  <text x="678" y="60" class="svg-title" fill="var(--purple)">Consumers</text>
  <text x="678" y="88" class="svg-tiny">• Swerve Estimator</text>
  <text x="678" y="108" class="svg-tiny">• Atlas Telemetry</text>
  <text x="678" y="128" class="svg-tiny">• Elastic Widgets</text>
  <text x="678" y="148" class="svg-tiny">• Raze LED Ring</text>
</svg>`,elasticCameraPublisher:`
<svg class="pd-svg" viewBox="0 0 820 228" role="img" aria-label="NT4 CameraPublisher to Elastic Dashboard Flow">
  <defs>
    <marker id="arr-e" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--cyan)" />
    </marker>
  </defs>

  <rect x="20" y="28" width="224" height="172" rx="6" fill="var(--surface-1)" stroke="var(--cyan)" stroke-width="1.5" />
  <text x="34" y="54" class="svg-title" fill="var(--cyan)">Raze / HeliOS Streamer</text>
  <text x="34" y="76" class="svg-mono">http://raze.local:5801/stream</text>
  <text x="34" y="102" class="svg-tiny">• Hardware JPEG encoder</text>
  <text x="34" y="120" class="svg-tiny">• Configurable FPS &amp; quality</text>
  <text x="34" y="138" class="svg-tiny">• Optional AprilTag &amp; depth overlay</text>
  <text x="34" y="156" class="svg-tiny">• Auto-publishes NT4 metadata</text>

  <line x1="244" y1="114" x2="294" y2="114" stroke="var(--cyan)" stroke-width="1.8" marker-end="url(#arr-e)" />

  <rect x="298" y="28" width="248" height="172" rx="6" fill="var(--surface-1)" stroke="var(--accent)" stroke-width="1.5" />
  <text x="312" y="54" class="svg-title" fill="var(--accent)">NT4 Server (:5810)</text>
  <text x="312" y="78" class="svg-mono">/CameraPublisher/FrontCam/</text>
  <text x="322" y="98" class="svg-mono">streams = ["mjpg:http://..."]</text>
  <text x="322" y="116" class="svg-mono">source  = "helios:front"</text>
  <text x="322" y="134" class="svg-mono">mode    = "1280x800 MJPEG 30"</text>
  <text x="322" y="152" class="svg-mono">connected = true</text>
  <text x="312" y="180" class="svg-tiny">Hosted by SystemCore or Atlas Local NT4</text>

  <line x1="546" y1="84" x2="594" y2="84" stroke="var(--cyan)" stroke-width="1.8" marker-end="url(#arr-e)" />
  <line x1="546" y1="146" x2="594" y2="146" stroke="var(--cyan)" stroke-width="1.8" marker-end="url(#arr-e)" />

  <rect x="598" y="28" width="202" height="80" rx="6" fill="var(--surface-1)" stroke="var(--purple)" stroke-width="1.5" />
  <text x="612" y="54" class="svg-title" fill="var(--purple)">Elastic Dashboard</text>
  <text x="612" y="74" class="svg-tiny">Drag Camera Stream widget</text>
  <text x="612" y="90" class="svg-tiny">Auto-selects MJPEG URL</text>

  <rect x="598" y="120" width="202" height="80" rx="6" fill="var(--surface-1)" stroke="var(--ok)" stroke-width="1.5" />
  <text x="612" y="146" class="svg-title" fill="var(--ok)">Atlas Telemetry Grid</text>
  <text x="612" y="166" class="svg-tiny">Live multi-camera tiles +</text>
  <text x="612" y="182" class="svg-tiny">pop-out Stream windows</text>
</svg>`},n=[`Platform`,`SDK & Vision`,`Studios & Telemetry`],r=c(),i=l(),a=``,o=!1,s=0;function c(){let t=location.hash.replace(/^#\/?/,``).split(`/`)[0]||``,n=e.find(e=>e.id===t);return n?n.id:e[0].id}function l(){try{return localStorage.getItem(`pd-docs-lang`)||`Java`}catch{return`Java`}}function u(e,t=!0){if(document.documentElement.setAttribute(`data-theme`,e),t)try{localStorage.setItem(`pd-docs-theme`,e)}catch{}let n=document.getElementById(`pd-theme-toggle`);n&&(n.textContent=e===`dark`?`Light`:`Dark`)}function d(){return document.documentElement.getAttribute(`data-theme`)===`light`?`light`:`dark`}function f(e){return e.replace(/&/g,`&amp;`).replace(/</g,`&lt;`).replace(/>/g,`&gt;`).replace(/"/g,`&quot;`)}function p(e){return e.replace(/<[^>]+>/g,` `).replace(/\s+/g,` `).trim()}function m(t){let n=t.trim().toLowerCase();if(!n)return[];let r=n.split(/\s+/).filter(Boolean),i=[];for(let t of e){let e=t.title.toLowerCase(),n=t.keywords.join(` `).toLowerCase(),a=`${e} ${t.lead.toLowerCase()} ${n}`;for(let o of t.sections){let s=o.heading.toLowerCase(),c=p(o.html),l=(o.code?.tabs??[]).map(e=>`${e.label} ${e.code}`).join(` `),u=`${a} ${s} ${c.toLowerCase()} ${l.toLowerCase()}`;if(r.every(e=>u.includes(e))){let a=0;for(let t of r)e.includes(t)&&(a+=50),s.includes(t)&&(a+=40),n.includes(t)&&(a+=20),c.toLowerCase().includes(t)&&(a+=5);let l=c.toLowerCase().indexOf(r[0]),u=l>30?l-30:0,d=(u>0?`…`:``)+c.slice(u,u+115)+(c.length>u+115?`…`:``);i.push({pageId:t.id,sectionId:o.id,pageTitle:t.title,sectionHeading:o.heading,snippet:d||t.lead,score:a})}}}return i.sort((e,t)=>t.score-e.score),i.slice(0,12)}function h(){let e=document.getElementById(`docs-root`);e.innerHTML=`
    <header class="pd-header">
      <a class="pd-brand" href="#overview" data-nav-page="overview">
        <span class="pd-mark" aria-hidden="true">
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
            <polygon points="12 2 21 7 21 17 12 22 3 17 3 7 12 2"></polygon>
            <polyline points="12 22 12 12"></polyline>
            <polyline points="21 7 12 12 3 7"></polyline>
          </svg>
        </span>
        <span>Prometheus Dynamics</span>
        <span class="pd-badge">Docs</span>
      </a>
      <div class="pd-search-wrap">
        <svg class="pd-search-ico" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <circle cx="11" cy="11" r="7"></circle>
          <path d="M20 20l-4-4"></path>
        </svg>
        <input id="pd-search" class="pd-search-input" type="search" placeholder="Search Atlas, HeliOS, PDLib, Limelight, Stereo…" autocomplete="off" aria-label="Search documentation" />
        <span class="pd-search-kbd">/</span>
        <div id="pd-search-results" class="pd-search-results" hidden></div>
      </div>
      ${document.documentElement.getAttribute(`data-embed`)===`1`?``:`<button id="pd-theme-toggle" class="pd-theme-btn" type="button" title="Switch color theme">${d()===`dark`?`Light`:`Dark`}</button>`}
    </header>
    <div class="pd-shell">
      <nav class="pd-sidebar" id="pd-sidebar" aria-label="Documentation chapters"></nav>
      <main class="pd-main" id="pd-main" tabindex="-1"></main>
      <aside class="pd-toc" id="pd-toc" aria-label="On this page"></aside>
    </div>
  `,g(),_(),b()}function g(){let t=document.getElementById(`pd-sidebar`);if(!t)return;let i=``;for(let t of n){i+=`<div class="pd-nav-group">${f(t)}</div>`;for(let n of e.filter(e=>e.group===t)){let e=n.id===r?` active`:``;i+=`
        <a class="pd-nav-item${e}" href="#${n.id}" data-nav-page="${n.id}">
          <span class="pd-nav-num">${n.num}</span>
          <span>${f(n.title)}</span>
        </a>`}}t.innerHTML=i}function _(n){let a=document.getElementById(`pd-main`),o=document.getElementById(`pd-toc`);if(!a||!o)return;let s=e.findIndex(e=>e.id===r),c=e[s>=0?s:0],l=s>0?e[s-1]:null,u=s>=0&&s<e.length-1?e[s+1]:null,d=``;for(let e of c.sections){let n=``;e.diagram&&(n=`
        <figure class="pd-figure">
          ${t[e.diagram.id]}
          <figcaption>${f(e.diagram.caption)}</figcaption>
        </figure>`);let r=``;if(e.code&&e.code.tabs.length>0){let t=Math.max(0,e.code.tabs.findIndex(e=>e.label===i)),n=e.code.tabs[t];r=`
        <div class="pd-code-block" data-code-block>
          <div class="pd-code-head">
            ${e.code.tabs.length>1?`<div class="pd-code-tabs" role="tablist">
              ${e.code.tabs.map((e,n)=>`<button type="button" role="tab" class="pd-code-tab${n===t?` active`:``}" data-code-tab="${n}" data-tab-label="${f(e.label)}">${f(e.label)}</button>`).join(``)}
            </div>`:`<span class="pd-code-lang">${f(e.code.title||n.label)}</span>`}
            <button type="button" class="pd-copy-btn" data-copy-code>Copy</button>
          </div>
          ${e.code.tabs.map((e,n)=>`<pre data-code-panel="${n}"${n===t?``:` hidden`}><code>${f(e.code)}</code></pre>`).join(``)}
        </div>`}d+=`
      <section id="${e.id}">
        <h2>${f(e.heading)}</h2>
        ${e.html}
        ${n}
        ${r}
      </section>`}let p=`
    <div class="pd-pager">
      ${l?`<a class="pd-pager-btn prev" href="#${l.id}" data-nav-page="${l.id}">
              <span class="pd-pager-dir">← Previous</span>
              <span class="pd-pager-title">${f(l.title)}</span>
            </a>`:`<div></div>`}
      ${u?`<a class="pd-pager-btn next" href="#${u.id}" data-nav-page="${u.id}">
              <span class="pd-pager-dir">Next →</span>
              <span class="pd-pager-title">${f(u.title)}</span>
            </a>`:`<div></div>`}
    </div>`;if(a.innerHTML=`
    <article class="pd-article" data-doc-page="${c.id}">
      <div class="pd-eyebrow">${f(c.group)} · ${c.num}</div>
      <h1>${f(c.title)}</h1>
      <p class="pd-lead">${f(c.lead)}</p>
      ${d}
      ${p}
    </article>`,o.innerHTML=`
    <div class="pd-toc-title">On This Page</div>
    ${c.sections.map((e,t)=>`<a class="pd-toc-link${t===0?` active`:``}" href="#${c.id}/${e.id}" data-toc-id="${e.id}">${f(e.heading)}</a>`).join(``)}`,n){let e=document.getElementById(n);e?e.scrollIntoView({behavior:`smooth`,block:`start`}):a.scrollTop=0}else a.scrollTop=0;document.title=`${c.title} — Prometheus Dynamics Docs`}function v(t,n){if(!e.some(e=>e.id===t))return;let i=r!==t;r=t;let a=n?`#${t}/${n}`:`#${t}`;location.hash!==a&&history.replaceState(null,``,a),i?(g(),_(n)):n&&document.getElementById(n)?.scrollIntoView({behavior:`smooth`,block:`start`})}function y(){let e=document.getElementById(`pd-search-results`);if(!e)return;if(!o||!a.trim()){e.hidden=!0,e.innerHTML=``;return}let t=m(a);e.hidden=!1,t.length===0?e.innerHTML=`<div class="pd-search-empty">No docs matched "${f(a)}".</div>`:(s>=t.length&&(s=0),e.innerHTML=t.map((e,t)=>`
      <button type="button" class="pd-search-hit${t===s?` active`:``}" data-hit-page="${e.pageId}" data-hit-sec="${e.sectionId}">
        <span class="pd-search-hit-title">
          <span>${f(e.sectionHeading)}</span>
          <span class="pd-search-hit-cat">${f(e.pageTitle)}</span>
        </span>
        <span class="pd-search-hit-snip">${f(e.snippet)}</span>
      </button>`).join(``))}function b(){let t=document.getElementById(`docs-root`),n=document.getElementById(`pd-search`);t.addEventListener(`click`,async e=>{let n=e.target;if(!n)return;let r=n.closest(`[data-nav-page]`);if(r){e.preventDefault(),v(r.dataset.navPage);return}let a=n.closest(`[data-toc-id]`);if(a){e.preventDefault();let n=a.dataset.tocId;document.getElementById(n)?.scrollIntoView({behavior:`smooth`,block:`start`}),t.querySelectorAll(`.pd-toc-link`).forEach(e=>e.classList.toggle(`active`,e===a));return}let s=n.closest(`[data-hit-page]`);if(s){e.preventDefault(),o=!1,y(),v(s.dataset.hitPage,s.dataset.hitSec);return}let c=n.closest(`[data-code-tab]`);if(c){let e=c.dataset.codeTab,t=c.dataset.tabLabel||``,n=c.closest(`[data-code-block]`);if(n&&(n.querySelectorAll(`[data-code-tab]`).forEach(e=>{e.classList.toggle(`active`,e===c)}),n.querySelectorAll(`[data-code-panel]`).forEach(t=>{t.hidden=t.dataset.codePanel!==e})),t){i=t;try{localStorage.setItem(`pd-docs-lang`,t)}catch{}}return}let l=n.closest(`[data-copy-code]`);if(l){let e=l.closest(`[data-code-block]`)?.querySelector(`[data-code-panel]:not([hidden])`)?.textContent??``;try{await navigator.clipboard.writeText(e),l.textContent=`Copied`,setTimeout(()=>{l.textContent=`Copy`},1400)}catch{l.textContent=`Copy failed`,setTimeout(()=>{l.textContent=`Copy`},1400)}}else n.id===`pd-theme-toggle`&&u(d()===`dark`?`light`:`dark`,!0)}),n&&(n.addEventListener(`input`,()=>{a=n.value,o=!0,s=0,y()}),n.addEventListener(`focus`,()=>{a.trim()&&(o=!0,y())}),n.addEventListener(`keydown`,e=>{let t=m(a);if(e.key===`ArrowDown`&&t.length>0)e.preventDefault(),s=(s+1)%t.length,y();else if(e.key===`ArrowUp`&&t.length>0)e.preventDefault(),s=(s-1+t.length)%t.length,y();else if(e.key===`Enter`&&t[s]){e.preventDefault();let n=t[s];o=!1,y(),v(n.pageId,n.sectionId)}else e.key===`Escape`&&(o=!1,y(),n.blur())})),document.addEventListener(`click`,e=>{e.target?.closest(`.pd-search-wrap`)||(o=!1,y())}),window.addEventListener(`keydown`,e=>{e.key===`/`&&document.activeElement?.tagName!==`INPUT`&&document.activeElement?.tagName!==`TEXTAREA`&&(e.preventDefault(),n?.focus())}),window.addEventListener(`hashchange`,()=>{let[t,n]=location.hash.replace(/^#\/?/,``).split(`/`);t&&e.some(e=>e.id===t)&&v(t,n)}),window.addEventListener(`message`,e=>{let t=e.data;t&&t.type===`atlas-theme`&&(t.theme===`dark`||t.theme===`light`)&&u(t.theme,!1)})}h();