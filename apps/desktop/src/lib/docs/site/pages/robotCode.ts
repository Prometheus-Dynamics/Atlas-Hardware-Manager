import type { DocPage } from "../types";

export const ROBOT_CODE_PAGES: DocPage[] = [
  {
    id: "pdlib-quickstart",
    group: "Robot Code & Localization",
    title: "PDLib SDK & Installation",
    lead: "Install PDLib via VendorDep, Gradle, CMake, pip, or Cargo — zero manual connect() boilerplate, automatic peer discovery, and deterministic per-signal .refresh() freshness guards.",
    keywords: ["pdlib", "vendordep", "gradle", "cmake", "python", "rust", "refresh", "ageseconds", "hasupdated", "sequence", "install"],
    sections: [
      {
        id: "pdlib-architecture",
        heading: "Zero-connect() Discovery & Signal Freshness",
        html: `
<p>PDLib is designed so robot code never stalls on sockets, never throws uncaught connection exceptions during boot, and never silently uses stale vision data after a camera cable unplugs. Construct a device handle by IP, mDNS hostname, friendly name, or Orion board ID — PDLib connects and reconnects automatically in the background.</p>`,
        visual: {
          id: "pdlibLifecycle",
          caption: "Figure 11 — PDLib background I/O, FPGA timestamp sync, and deterministic .refresh() signal guards.",
        },
      },
      {
        id: "pdlib-install",
        heading: "Installation (Java VendorDep, C++20, Python, Rust)",
        html: `
<p>Drop the official VendorDep JSON into your WPILib project's <code>vendordeps/</code> folder (for Java or C++20), or add the package directly in Python / Rust:</p>`,
        code: {
          title: "Install PDLib in your robot project",
          tabs: [
            {
              lang: "json",
              label: "Java / C++ VendorDep",
              code: `// vendordeps/PDLib-2026.json  (use PDLib-2027.json for WPILib 2027 / SystemCore)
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
}`,
            },
            {
              lang: "python",
              label: "Python",
              code: `# Install PDLib for RobotPy / SystemCore Python projects
pip install prometheus-pdlib>=2026.1`,
            },
            {
              lang: "toml",
              label: "Rust",
              code: `# Cargo.toml
[dependencies]
pdlib = "2026.1"`,
            },
          ],
        },
      },
      {
        id: "freshness-api",
        heading: "Freshness & Sequence Guards",
        html: `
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
</div>`,
      },
    ],
  },
  {
    id: "localization-code",
    group: "Robot Code & Localization",
    title: "Robot Localization & Pose Estimator Guide",
    lead: "Production-ready multi-camera WPILib SwerveDrivePoseEstimator integration in Java, C++20, Python, and Rust with distance-scaled standard deviations and outlier rejection.",
    keywords: ["swervedriveposeestimator", "pose estimator", "localization", "java", "cpp", "python", "rust", "std devs", "ambiguity", "multi-camera"],
    sections: [
      {
        id: "best-practices",
        heading: "Competition Pose-Rejection Rules",
        html: `
<p>Before calling <code>addVisionMeasurement()</code>, always run four cheap sanity checks on every camera sample:</p>
<ol class="pd-steps">
  <li><strong>Freshness &amp; new frame:</strong> Require <code>hasUpdated()</code> and <code>ageSeconds() &lt; 0.20</code> so you never feed duplicate or stale frames into the Kalman filter.</li>
  <li><strong>Bounds check:</strong> Reject poses outside the physical field perimeter (<code>x ∈ [-0.5, 18.0] m</code>, <code>y ∈ [-0.5, 8.8] m</code>, <code>|z| &lt; 0.6 m</code>).</li>
  <li><strong>Ambiguity gate:</strong> For single-tag observations (<code>tagCount == 1</code>), drop frames with <code>ambiguity &gt; 0.20</code> or average tag distance <code>&gt; 4.0 m</code>.</li>
  <li><strong>Distance-scaled standard deviations:</strong> Scale XY trust quadratically with distance and divide by <code>tagCount</code>. Trust multi-tag heading (<code>~0.12 rad</code>) while leaving single-tag heading loose so your drivetrain gyro stays authoritative.</li>
</ol>`,
      },
      {
        id: "full-subsystem-code",
        heading: "Multi-Camera VisionSubsystem (Java, C++20, Python, Rust)",
        html: `<p>Drop this complete subsystem into your robot project and pass all of your Raze hostnames in the constructor:</p>`,
        code: {
          title: "Production Multi-Camera SwerveDrivePoseEstimator Fusion",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `import ca.prometheusdynamics.pdlib.RazeCamera;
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
}`,
            },
            {
              lang: "cpp",
              label: "C++20",
              code: `#include <pdlib/raze_camera.hpp>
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
};`,
            },
            {
              lang: "python",
              label: "Python",
              code: `from pdlib import RazeCamera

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
            estimator.addVisionMeasurement(p.toPose2d(), est.fpga_timestamp_s, (xy_std, xy_std, theta_std))`,
            },
            {
              lang: "rust",
              label: "Rust",
              code: `use pdlib::{RazeCamera, VisionPoseSignal};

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
}`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "multi-camera-interop",
    group: "Robot Code & Localization",
    title: "Multi-Camera Rigs & Mixed Fleet Interop",
    lead: "Combine multiple Raze boards, SystemCore hosts, PhotonVision cameras, and Limelight units into one unified 360° 6-DOF localization solution.",
    keywords: ["multi-camera", "mixed fleet", "limelight", "photonvision", "mjpeg_source", "multi_pose_fuse", "systemcore", "orion"],
    sections: [
      {
        id: "mixed-fleet-patterns",
        heading: "Two Proven Multi-Camera Patterns",
        html: `
<div class="pd-grid">
  <div class="pd-card"><h4>Pattern A · Distributed Pose Fusion <span class="pd-tag">Recommended</span></h4><p>Each coprocessor (Raze, Limelight, PhotonVision) solves its own tags at full local frame rate, and one primary Raze/SystemCore fuses all poses + IMU via <code>eidos:localization.multi_pose_fuse</code>.</p></div>
  <div class="pd-card"><h4>Pattern B · Centralized MJPEG Ingestion <span class="pd-tag">Legacy Cameras</span></h4><p>Pull raw HTTP MJPEG streams (<code>:5800</code> or PhotonVision <code>:1182/stream.mjpg</code>) into a HeliOS/SystemCore host using <code>styx.mjpeg_source</code> to run unified Eidos pipelines centrally.</p></div>
</div>`,
        visual: {
          id: "multiSourceFusion",
          caption: "Figure 12 — Distributed pose & IMU fusion across native Raze, Limelight, PhotonVision, and Orion peers.",
        },
      },
      {
        id: "configuring-mixed-fleet",
        heading: "Step-by-Step Mixed Fleet Setup",
        html: `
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
</ol>`,
      },
    ],
  },
  {
    id: "photonvision-guide",
    group: "Robot Code & Localization",
    title: "PhotonVision Guide & Interop",
    lead: "Run PhotonVision alongside or directly on Raze & SystemCore, switch OS slots cleanly, share calibrations and mounts, and stream to Elastic.",
    keywords: ["photonvision", "slots", "interop", "calibration", "elastic", "led ring", "systemcore", "raze"],
    sections: [
      {
        id: "pv-slots-and-coexistence",
        heading: "Running PhotonVision on Raze Slots or Alongside HeliOS",
        html: `
<p>Atlas treats PhotonVision coprocessors as first-class fleet citizens — you can mix Raze boards running HeliOS and boards running PhotonVision on the same robot, or even keep HeliOS in Slot A and a PhotonVision image in Slot B for side-by-side comparison.</p>
<ul>
  <li><strong>Slot Switching:</strong> In <strong>Board → OS &amp; Slots</strong>, switch between installed slots without losing your <code>/data</code> calibrations or networking config.</li>
  <li><strong>Sharing Calibrations &amp; Mounts:</strong> Both HeliOS and PhotonVision use OpenCV intrinsic matrices (<code>fx, fy, cx, cy, k1..k3, p1..p2</code>) and WPILib FLU camera mounts — export JSON from Atlas Calibration Studio to reuse exact lens models across both stacks.</li>
  <li><strong>LED Ring Conventions:</strong> On Raze hardware, <code>lemnosd</code> preserves Layer 3–5 status/locate safety rings while exposing illumination brightness cleanly.</li>
  <li><strong>Unified Elastic &amp; PDLib Consumption:</strong> Either consume PhotonVision directly via PhotonLib, or pull PhotonVision's NT4 pose into HeliOS via <code>helios.nt4_photonvision_source</code> so your robot code reads one fused pose through PDLib and Elastic displays every camera under <code>/CameraPublisher</code>.</li>
</ul>`,
      },
    ],
  },
];
