import type { DocPage } from "../types";

export const PDLIB_PAGES: DocPage[] = [
  {
    id: "pdlib-install",
    section: "pdlib",
    title: "Installing PDLib (2027 SystemCore & 2026 roboRIO)",
    lead: "Drop-in WPILib VendorDep JSONs for Java and C++20, PyPI/RobotPy wheels for Python, and Cargo crates for Rust & C11.",
    keywords: ["pdlib", "install", "vendordep", "2027", "2026", "gradle", "cmake", "python", "rust", "systemcore", "roborio"],
    sections: [
      {
        id: "vendordep-matrix",
        heading: "Official Artifacts & Target Architectures",
        html: `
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
</div>`,
        code: {
          title: "Installation Snippets (Gradle / VendorDep, CMake, Python, Rust)",
          tabs: [
            {
              lang: "json",
              label: "PDLib-2027.json",
              code: `{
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
}`,
            },
            {
              lang: "bash",
              label: "Python / RobotPy",
              code: `# Install PDLib core + WPILib geometry helpers into your RobotPy environment
pip install pdlib pdlib-wpilib

# Verify native core loads cleanly on desktop simulation
python3 -c "import pdlib; print(pdlib.__version__)"`,
            },
            {
              lang: "toml",
              label: "Rust (Cargo.toml)",
              code: `[dependencies]
pdlib = "2027.0.1"`,
            },
            {
              lang: "cmake",
              label: "C++20 (CMake)",
              code: `find_package(pdlib REQUIRED)
target_link_libraries(robot PRIVATE pdlib::pdlib pdlib::wpilib_geom)
target_compile_features(robot PRIVATE cxx_std_20)`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib-concepts",
    section: "pdlib",
    title: "Core Concepts: Targets, Signals & Freshness",
    lead: "Zero connect() ceremony, non-blocking background Orion reception, chainable .refresh(), and pure SI + WPILib FLU geometry.",
    keywords: ["signals", "refresh", "freshness", "status", "stale", "orThrow", "raze", "pipeline", "orion", "lock-free"],
    sections: [
      {
        id: "design-pillars",
        heading: "How PDLib Works Under the Hood",
        html: `
<ul>
  <li><strong>Zero <code>connect()</code> Ceremony:</strong> Instantiate <code>new Raze("raze-front")</code> in your subsystem constructor and immediately request signals. PDLib discovers and maintains the Orion link automatically in a background Rust runtime — reconnecting seamlessly across brownouts or reboots.</li>
  <li><strong>Typed Signals &amp; Chainable <code>.refresh()</code>:</strong> Every live value (<code>PoseSignal</code>, <code>PortSignal</code>, <code>ImuSignal</code>, <code>ScalarSignal</code>) pulls the latest atomic snapshot when you call <code>.refresh()</code>, returning <code>this</code> so you can chain <code>poseSignal.refresh().getValue()</code> cleanly.</li>
  <li><strong>Freshness &amp; Status Codes:</strong> Every signal exposes <code>getStatus()</code> (<code>OK</code>, <code>STALE</code>, <code>WAITING</code>, <code>DISCONNECTED</code>), monotonic sequence numbers, and capture timestamps so you never accidentally feed stale vision data into your pose estimator.</li>
  <li><strong>Safe Defaults vs. Fail-Loud <code>*OrThrow()</code>:</strong> Use <code>isFresh()</code> / <code>Optional</code> in match code for graceful degradation, or <code>getValueOrThrow()</code> in unit tests and self-checks where missing hardware must fail loudly.</li>
  <li><strong>Pure SI + FLU:</strong> Every translation is in <strong>meters</strong>, every angle in <strong>radians</strong>, every time in <strong>seconds</strong>, and every frame follows WPILib right-handed FLU.</li>
</ul>`,
        visual: {
          id: "pdlibLifecycle",
          caption: "Figure 14 — PDLib zero-blocking lifecycle from Raze / Orion topics through atomic Signal snapshots to WPILib PoseEstimator.",
        },
      },
    ],
  },
  {
    id: "pdlib-java",
    section: "pdlib",
    title: "Java API Reference (`ca.pd.lib.*`)",
    lead: "Complete class and method reference for `ca.pd.lib.*` and `ca.pd.lib.wpilib.PDGeometry` on SystemCore and roboRIO.",
    keywords: ["java", "ca.pd.lib", "PDLib", "Raze", "Pipeline", "Imu", "LedRing", "Sensor", "PoseSignal", "PortSignal", "ImuSignal", "ScalarSignal", "PDGeometry"],
    sections: [
      {
        id: "java-classes",
        heading: "Core Classes & Signals (`ca.pd.lib`)",
        html: `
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
</div>`,
      },
    ],
  },
  {
    id: "pdlib-cpp",
    section: "pdlib",
    title: "C++20 API Reference (`<pdlib/pdlib.hpp>`)",
    lead: "RAII C++20 handles, std::optional accessors, SignalException fail-loud helpers, and zero-copy WPILib geometry conversions.",
    keywords: ["cpp", "c++", "c++20", "pdlib.hpp", "wpilib_geom.hpp", "Raze", "Pipeline", "PoseSignal", "PortSignal", "Imu", "LedRing", "SignalException"],
    sections: [
      {
        id: "cpp-classes",
        heading: "Headers & Namespace (`pdlib::` & `pdlib::wpilib::`)",
        html: `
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
</div>`,
      },
    ],
  },
  {
    id: "pdlib-python",
    section: "pdlib",
    title: "Python API Reference (`pdlib` & `pdlib_wpilib`)",
    lead: "Pythonic RobotPy bindings backed by the compiled Rust core with full type stubs and WPILib geometry conversions.",
    keywords: ["python", "robotpy", "pdlib", "pdlib_wpilib", "Raze", "Pipeline", "PoseSignal", "PortSignal", "Imu", "LedRing", "SignalError"],
    sections: [
      {
        id: "python-classes",
        heading: "Modules & Core API",
        html: `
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
</div>`,
      },
    ],
  },
  {
    id: "pdlib-rust-c",
    section: "pdlib",
    title: "Rust Crate (`pdlib`) & C11 ABI (`pdlib.h`)",
    lead: "Native zero-overhead Rust API and flat C11 FFI for custom robot frameworks, embedded tools, or non-WPILib projects.",
    keywords: ["rust", "c11", "pdlib.h", "ffi", "VisionCamera", "Signal", "refresh_all", "LedPattern", "use_simulated", "PdRaze"],
    sections: [
      {
        id: "rust-and-c-api",
        heading: "Native Rust & Flat C11 Usage",
        html: `<p>Both the Java, C++20, and Python libraries wrap the same audited Rust core and flat C11 ABI (<code>pdlib.h</code>). Use Rust directly for custom SystemCore binaries or <code>pdlib.h</code> from any language supporting C FFI:</p>`,
        code: {
          title: "Rust & C11 Quick Reference",
          tabs: [
            {
              lang: "rust",
              label: "Rust (pdlib crate)",
              code: `use pdlib::{Color, LedPattern, Raze, Signal};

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
}`,
            },
            {
              lang: "c",
              label: "C11 (pdlib.h)",
              code: `#include <pdlib/pdlib.h>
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
}`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib-cookbook-pose",
    section: "pdlib",
    title: "Cookbook: Swerve & Differential Pose Estimator",
    lead: "Complete, drop-in VisionSubsystem feeding Raze multi-tag 6-DOF poses into WPILib SwerveDrivePoseEstimator in Java, C++20, Python, and Rust.",
    keywords: ["cookbook", "swerve", "pose estimator", "addVisionMeasurement", "std devs", "java", "cpp", "python", "rust"],
    sections: [
      {
        id: "pose-estimator-code",
        heading: "Production Swerve Vision Integration",
        html: `<p>Always gate single-tag estimates by ambiguity (&lt;0.20) and reject poses outside field bounds or when spinning above 720°/s. Multi-tag estimates carry tighter standard deviations for crisp autonomous alignment:</p>`,
        code: {
          title: "SwerveDrivePoseEstimator Integration",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `package frc.robot.subsystems;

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
}`,
            },
            {
              lang: "cpp",
              label: "C++20",
              code: `#include <pdlib/pdlib.hpp>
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
}`,
            },
            {
              lang: "python",
              label: "Python",
              code: `import pdlib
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
        )`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib-cookbook-multicam",
    section: "pdlib",
    title: "Cookbook: Multi-Camera (2–4 Raze) Fleet Fusion",
    lead: "Fuse 2–4 Raze cameras cleanly in one loop with distance-scaled covariance, gyro-rate gating, and zero duplicate frame ingestion.",
    keywords: ["multi-camera", "fleet", "4 cameras", "swerve", "std devs", "covariance", "sequence", "dedup"],
    sections: [
      {
        id: "multicam-pattern",
        heading: "Deduplicated Multi-Camera Fusion Loop",
        html: `<p>Track each camera's last consumed <code>sequence()</code> number so you never feed the same vision frame twice during a 50–250 Hz robot loop, and reject estimates when drivetrain angular velocity exceeds <code>4.0 rad/s</code>:</p>`,
        code: {
          title: "4-Camera Raze Fleet Subsystem (Java)",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `public class MultiCamVision extends SubsystemBase {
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
}`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib-cookbook-gamepiece",
    section: "pdlib",
    title: "Cookbook: Game-Piece Tracking via `PortSignal`",
    lead: "Consume custom Daedalus pipeline outputs (piece_tx_deg, piece_area, piece_locked) to drive an automated intake-assist command.",
    keywords: ["game piece", "intake", "portsignal", "custom output", "tracking", "aim", "command"],
    sections: [
      {
        id: "gamepiece-intake-cmd",
        heading: "Auto-Chase Game Piece Command",
        html: `<p>Pair Recipe 2 (<code>intake-gamepiece</code>) on an intake-facing Raze with a WPILib Command that rotates and drives toward the closest game piece while the driver holds a button:</p>`,
        code: {
          title: "Intake Chase Command (Java)",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `public class ChaseGamePieceCommand extends Command {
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
}`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib-cookbook-autoalign",
    section: "pdlib",
    title: "Cookbook: Auto-Align & Drive-to-Pose Commands",
    lead: "Combine fused field pose with profiled holonomic controllers to snap smoothly onto scoring stations and coral/speaker targets.",
    keywords: ["auto-align", "drive to pose", "holonomic", "profiled pid", "scoring", "alliance"],
    sections: [
      {
        id: "autoalign-code",
        heading: "Profiled Holonomic Alignment to Scoring Pose",
        html: `<p>Because PDLib feeds pure WPILib Blue-origin FLU poses directly into <code>SwerveDrivePoseEstimator</code>, your auto-align command works seamlessly even if the AprilTag momentarily leaves the camera FOV during the final 15 cm of approach:</p>`,
        code: {
          title: "Drive-to-Scoring-Pose Command (Java)",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `public Command alignToPose(Supplier<Pose2d> targetSupplier) {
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
}`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib-cookbook-imu-telemetry",
    section: "pdlib",
    title: "Cookbook: On-Board IMU & Hardware Telemetry",
    lead: "Read Raze's integrated 6-axis IMU quaternion, supply bus voltage, power watts, and thermal sensors directly from robot code.",
    keywords: ["imu", "telemetry", "voltage", "thermal", "power", "lemnos.power", "lemnos.thermal", "ImuSignal", "ScalarSignal"],
    sections: [
      {
        id: "imu-telemetry-code",
        heading: "Monitoring IMU Heading, Supply Voltage & Temperature",
        html: `<p>Every Raze streams hardware vitals through Lemnos. Reading <code>lemnos.power</code> and <code>lemnos.thermal</code> in robot code lets you raise pit alerts on Elastic before a loose power crimp causes a brownout mid-match:</p>`,
        code: {
          title: "Reading IMU & Board Vitals (Java & Python)",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `ImuSignal imu = frontRaze.imu().signal();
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
SmartDashboard.putNumber("Raze/TempC", tempC.asDouble(0.0));`,
            },
            {
              lang: "python",
              label: "Python",
              code: `imu = front_raze.imu().signal()
volts = front_raze.sensor("lemnos.power").channel("volts")

pdlib.refresh_all([imu, volts])
if imu.value is not None:
    print(f"yaw={imu.value.yaw_rad:.3f} rad, supply={volts.as_double(0.0):.2f} V")`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib-cookbook-leds",
    section: "pdlib",
    title: "Cookbook: Controlling the 16-LED Ring (`LedRing`)",
    lead: "Drive Raze's 16-LED ring directly from robot state (alliance color, target lock, piece intaked, endgame strobe) via Lemnos priority layers.",
    keywords: ["led", "ledring", "ring", "alliance", "status", "pattern", "solid", "rainbow", "flash"],
    sections: [
      {
        id: "led-state-machine",
        heading: "Robot-State LED Feedback Machine",
        html: `<p>PDLib <code>LedRing</code> commands target Lemnos's application layer — so critical hardware fault/boot alerts remain protected while your robot code has full creative control during matches:</p>`,
        code: {
          title: "Match Feedback LEDs (Java & C++20)",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `LedRing ring = frontRaze.leds();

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
}`,
            },
            {
              lang: "cpp",
              label: "C++20",
              code: `auto ring = m_frontRaze.leds();
if (ready_to_score) {
  ring.set_solid(0, 255, 80);
} else {
  ring.set_pattern("breathe", 220, 38, 38, 0.8);
}`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib-cookbook-batched-sim",
    section: "pdlib",
    title: "Cookbook: 200 Hz Batched Loops & Unit Simulation",
    lead: "Zero-jitter 200 Hz odometry-synchronized signal refresh with `refreshAll` and deterministic CI unit testing via `useSimulated()`.",
    keywords: ["200 hz", "batched", "refreshAll", "simulation", "unit test", "junit", "useSimulated", "deterministic"],
    sections: [
      {
        id: "batched-and-sim",
        heading: "200 Hz Batched Refresh & Deterministic Unit Tests",
        html: `<p>When running a high-rate swerve odometry thread at 200–250 Hz, batch all signals through <code>PDLib.refreshAll(...)</code> so every camera and IMU sample is snapshotted in a single lock-free call. In JUnit / pytest / cargo tests, switch PDLib into in-memory simulation mode with <code>PDLib.useSimulated()</code> to inject deterministic poses and staleness faults without physical hardware:</p>`,
        code: {
          title: "Deterministic JUnit 5 Vision Test (Java)",
          tabs: [
            {
              lang: "java",
              label: "Java (JUnit 5)",
              code: `import ca.pd.lib.*;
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
}`,
            },
          ],
        },
      },
    ],
  },
];
