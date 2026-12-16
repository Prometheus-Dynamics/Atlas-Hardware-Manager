import type { DocPage } from "../types";

export const PDLIB_PAGES: DocPage[] = [
  {
    id: "pdlib-install",
    section: "pdlib",
    title: "Installing PDLib (2027 SystemCore)",
    lead: "Drop-in WPILib VendorDep JSON for Java and C++20, PyPI/RobotPy wheels for Python, and Cargo crates for Rust & C11.",
    keywords: ["pdlib", "install", "vendordep", "2027", "gradle", "cmake", "python", "rust", "systemcore"],
    sections: [
      {
        id: "vendordep-matrix",
        heading: "Official Artifacts & Target Architectures",
        html: `
<p><strong>WPILib VS Code (online install):</strong> Open the Command Palette (<code>Ctrl+Shift+P</code> / <code>Cmd+Shift+P</code>) &rarr; <strong>WPILib: Manage Vendor Libraries</strong> &rarr; <strong>Install new libraries (online)</strong> and paste:</p>
<pre><code>https://raw.githubusercontent.com/Prometheus-Dynamics/PDLib/refs/heads/main/vendordeps/PDLib-2027.json</code></pre>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Season / Target</th><th>VendorDep / Package</th><th>Native Binaries Included</th></tr></thead>
    <tbody>
      <tr><td><strong>2027 FRC (WPILib SystemCore)</strong></td><td><code>vendordeps/PDLib-2027.json</code> (<code>2027.0.0</code>)</td><td><code>linuxsystemcore</code>, <code>linuxarm64</code>, <code>linuxx86-64</code>, <code>osxuniversal</code>, <code>windowsx86-64</code></td></tr>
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
  "version": "2027.0.0",
  "frcYear": "2027",
  "wpilibYear": "2027_alpha7",
  "uuid": "8b7e4c10-2d4f-4a8e-9b1c-70d11b002027",
  "mavenUrls": ["https://maven.prometheus-dynamics.ca/Prometheus-Dynamics/PDLib"],
  "jsonUrl": "https://raw.githubusercontent.com/Prometheus-Dynamics/PDLib/refs/heads/main/vendordeps/PDLib-2027.json",
  "javaDependencies": [
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-core-java",   "version": "2027.0.0" },
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-wpilib-java", "version": "2027.0.0" }
  ],
  "jniDependencies": [
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-native", "version": "2027.0.0",
      "isJar": false, "skipInvalidPlatforms": true,
      "validPlatforms": ["linuxsystemcore", "linuxarm64", "linuxx86-64", "osxuniversal", "windowsx86-64"] }
  ],
  "cppDependencies": [
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-cpp", "version": "2027.0.0",
      "libName": "pdlib", "headerClassifier": "headers", "sharedLibrary": true,
      "skipInvalidPlatforms": true,
      "binaryPlatforms": ["linuxsystemcore", "linuxarm64", "linuxx86-64", "osxuniversal", "windowsx86-64"] }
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
pdlib = "2027.0.0"`,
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
  <li><strong>Zero <code>connect()</code> Ceremony &amp; SHM Doorbell Wakeup (C ABI 1.1):</strong> Instantiate <code>new Raze("raze-front")</code> in your subsystem constructor and immediately request signals. PDLib discovers and maintains the Orion link automatically in a background Rust runtime — using POSIX SHM doorbell wakeup (<code>~5–20 µs</code> delivery on local SystemCore SHM) and reconnecting seamlessly across brownouts or reboots.</li>
  <li><strong>Zero-Allocation Hot Paths (<code>213e9c76</code>, C ABI 1.1):</strong> On the hot robot loop, <code>Signal::with_require</code> borrows the latest typed sample in place in <strong><code>167.8 ns</code> with <code>0 B</code> heap allocations</strong>, <code>ingest_detections_4tags</code> runs <strong><code>2.64×</code> faster (<code>0 B</code> allocs)</strong>, and <code>ffi_refresh_all_4</code> executes in <strong><code>52 ns</code> (<code>3.90×</code> faster)</strong> — alongside chainable <code>.refresh()</code> snapshots for <code>PoseSignal</code>, <code>PortSignal</code>, <code>ImuSignal</code>, and <code>ScalarSignal</code>.</li>
  <li><strong>Live <code>SimCamera</code> Simulation Support:</strong> Drive a running Gaia <code>.simbundle</code> (<code>helios-sim</code>) virtual Raze board directly from Rust or Python tests via <code>SimCamera</code> to shift robot/camera poses in closed-loop WPILib simulations and observe live AprilTag pose updates through standard <code>Raze</code> signals.</li>
  <li><strong>Built-In Vision &amp; Actuator APIs:</strong> Every language binding (Rust, C11 ABI 1.1, C++20, Java, Python) exposes typed pipeline ports for <code>features</code>, <code>ml</code>, <code>depth</code>, and <code>vo</code> alongside <code>Pipeline::trigger</code> and named LED Studio playback via <code>LedRing::play_animation</code>, <code>release</code>, and <code>animations</code>.</li>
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
    lead: "Complete class and method reference for `ca.pd.lib.*` and `ca.pd.lib.wpilib.PDGeometry` on SystemCore.",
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
      <tr><td><code>Pipeline</code></td><td><code>pose()</code> → <code>PoseSignal</code>, <code>port(String name)</code> → <code>PortSignal</code>, <code>features()</code> / <code>ml()</code> / <code>depth()</code> / <code>vo()</code> typed ports, <code>trigger(String name)</code>, <code>setPreset(String id)</code></td></tr>
      <tr><td><code>PoseSignal</code></td><td><code>refresh()</code>, <code>getStatus()</code>, <code>isFresh(double maxAgeSec)</code>, <code>getValue()</code> → <code>Optional&lt;PoseEstimate&gt;</code>, <code>getValueOrThrow()</code>, <code>getTimestampSec()</code></td></tr>
      <tr><td><code>PortSignal</code></td><td><code>refresh()</code>, <code>asDouble(double fallback)</code>, <code>asBool(boolean fallback)</code>, <code>asString(String fallback)</code>, <code>asJson()</code>, <code>getStatus()</code></td></tr>
      <tr><td><code>Imu</code> / <code>ImuSignal</code></td><td><code>imu.signal()</code> → <code>ImuSignal</code>; <code>ImuSample</code> fields: <code>accelX/Y/Z</code>, <code>gyroX/Y/Z</code>, <code>quatW/X/Y/Z</code>, <code>roll/pitch/yawRad</code></td></tr>
      <tr><td><code>LedRing</code></td><td><code>playAnimation(String name, ...)</code>, <code>release()</code>, <code>animations()</code>, <code>setSolid(int r, int g, int b)</code>, <code>setPattern(String name, int r, int g, int b, double speed)</code>, <code>off()</code></td></tr>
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
      <tr><td><code>pdlib::Raze</code></td><td>RAII movable handle: <code>Raze("raze-front")</code>, <code>.pipeline("apriltag")</code> (<code>.features()</code>, <code>.ml()</code>, <code>.depth()</code>, <code>.vo()</code>, <code>.trigger(...)</code>), <code>.imu()</code>, <code>.leds()</code>, <code>.sensor("lemnos.power")</code>.</td></tr>
      <tr><td><code>pdlib::PoseSignal</code></td><td><code>.refresh()</code>, <code>.value() → std::optional&lt;PoseEstimate&gt;</code>, <code>.value_or_throw()</code>, <code>.is_fresh(units::second_t)</code>.</td></tr>
      <tr><td><code>pdlib::PortSignal</code></td><td><code>.refresh()</code>, <code>.as_double()</code>, <code>.as_bool()</code>, <code>.as_string()</code> returning <code>std::optional&lt;T&gt;</code>.</td></tr>
      <tr><td><code>pdlib::Imu</code> / <code>ImuSignal</code></td><td><code>.signal().refresh().value() → std::optional&lt;ImuSample&gt;</code> with FLU accel, gyro, and quaternion.</td></tr>
      <tr><td><code>pdlib::LedRing</code></td><td><code>.play_animation(name, ...)</code>, <code>.release()</code>, <code>.animations()</code>, <code>.set_solid(r, g, b)</code>, <code>.set_pattern(pattern, r, g, b, speed)</code>, <code>.off()</code>.</td></tr>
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
      <tr><td><code>pdlib.Raze(name)</code></td><td>Board handle supporting context manager (<code>with Raze("raze-front") as raze:</code>), <code>.pipeline(id)</code> (<code>.features()</code>, <code>.ml()</code>, <code>.depth()</code>, <code>.vo()</code>, <code>.trigger(...)</code>), <code>.imu()</code>, <code>.leds()</code> (<code>.play_animation(...)</code>, <code>.release()</code>, <code>.animations()</code>), <code>.sensor(name)</code>.</td></tr>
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
        heading: "Native Rust & Flat C11 ABI 1.1 Usage (Zero-Alloc with_require & Named LEDs)",
        html: `<p>Both the Java, C++20, and Python libraries wrap the same audited Rust core and flat <strong>C11 ABI 1.1</strong> (<code>pdlib.h</code>) with SHM doorbell wakeup (<code>~5–20 µs</code>), zero-allocation <code>Signal::with_require</code> borrows (<code>167.8 ns</code>, <code>0 B</code> allocs), <code>Pipeline::trigger</code>, typed <code>features</code> / <code>ml</code> / <code>depth</code> / <code>vo</code> ports, and named LED Studio animations (<code>LedRing::play_animation</code>, <code>release</code>, <code>animations</code>). Use Rust directly for custom SystemCore binaries or <code>pdlib.h</code> from any language supporting C FFI:</p>`,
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
    lead: "Complete, drop-in VisionSubsystem implementations for WPILib 2026 (Java, C++20, RobotPy Python) with dynamic std-devs, latency compensation, pose sanity gating, custom Daedalus outputs, LED ring feedback, and Elastic Dashboard telemetry.",
    keywords: [
      "cookbook",
      "swerve",
      "pose estimator",
      "addVisionMeasurement",
      "std devs",
      "VecBuilder",
      "ntcore",
      "elastic",
      "led ring",
      "gating",
      "latency",
      "java",
      "cpp",
      "python",
      "robotpy",
    ],
    sections: [
      {
        id: "pose-estimator-code",
        heading: "Production Swerve Vision Integration (Java, C++20 & RobotPy 2026)",
        html: `
<p>Copy any of the complete, production-ready subsystems below directly into your 2026 FRC robot project. Every implementation provides:</p>
<ul>
  <li><strong>Latency-Compensated Timestamps:</strong> Converts Raze hardware capture timestamps via <code>toFpgaTimestamp</code> / <code>to_timestamp</code> and clamps against clock skew so WPILib replays wheel odometry from the exact shutter instant.</li>
  <li><strong>Multi-Layer Pose Sanity Gating:</strong> Rejects out-of-field poses, non-planar Z / roll / pitch spikes, violent spin frames (&gt;4.0 rad/s), implausible single-frame velocity jumps, and ambiguous or distant single-tag solves.</li>
  <li><strong>Dynamic Distance &amp; Tag-Count Std-Devs:</strong> Scales XY and heading covariance dynamically with average tag distance and tag count (handing heading authority to the robot gyro on single-tag frames).</li>
  <li><strong>Custom Daedalus Outputs + LED Health + Elastic Telemetry:</strong> Reads custom pipeline outputs (e.g., <code>piece_tx_deg</code>, <code>piece_locked</code>, <code>obstacle_min_dist_m</code>) via Orion <code>PortSignal</code> with NT4 fallback, drives Raze's 16-LED ring with transition debouncing, and publishes WPILib Struct <code>Pose2d</code> + <code>Field2d</code> diagnostics to Elastic Dashboard.</li>
</ul>`,
        code: {
          title: "Complete WPILib 2026 VisionSubsystem (Java, C++20 .hpp/.cpp, RobotPy Python)",
          tabs: [
            {
              lang: "java",
              label: "Java (VisionSubsystem.java)",
              code: `package frc.robot.subsystems;

import ca.pd.lib.LedRing;
import ca.pd.lib.PDLib;
import ca.pd.lib.Pipeline;
import ca.pd.lib.PortSignal;
import ca.pd.lib.PoseEstimate;
import ca.pd.lib.PoseSignal;
import ca.pd.lib.Raze;
import ca.pd.lib.ScalarSignal;
import ca.pd.lib.wpilib.PDGeometry;
import edu.wpi.first.math.Matrix;
import edu.wpi.first.math.VecBuilder;
import edu.wpi.first.math.estimator.SwerveDrivePoseEstimator;
import edu.wpi.first.math.geometry.Pose2d;
import edu.wpi.first.math.geometry.Pose3d;
import edu.wpi.first.math.numbers.N1;
import edu.wpi.first.math.numbers.N3;
import edu.wpi.first.networktables.BooleanPublisher;
import edu.wpi.first.networktables.BooleanSubscriber;
import edu.wpi.first.networktables.DoublePublisher;
import edu.wpi.first.networktables.DoubleSubscriber;
import edu.wpi.first.networktables.IntegerPublisher;
import edu.wpi.first.networktables.NetworkTable;
import edu.wpi.first.networktables.NetworkTableInstance;
import edu.wpi.first.networktables.StringPublisher;
import edu.wpi.first.networktables.StructPublisher;
import edu.wpi.first.wpilibj.DriverStation;
import edu.wpi.first.wpilibj.DriverStation.Alliance;
import edu.wpi.first.wpilibj.Timer;
import edu.wpi.first.wpilibj.smartdashboard.Field2d;
import edu.wpi.first.wpilibj.smartdashboard.SmartDashboard;
import edu.wpi.first.wpilibj2.command.SubsystemBase;
import java.util.Optional;
import java.util.function.DoubleSupplier;

/**
 * Production FRC 2026 VisionSubsystem integrating Prometheus Raze + PDLib with
 * WPILib SwerveDrivePoseEstimator, custom Daedalus outputs, LED ring feedback,
 * and Elastic Dashboard structured telemetry.
 */
public class VisionSubsystem extends SubsystemBase implements AutoCloseable {
  // 2026 FRC field envelope with small bumper margin (meters)
  private static final double FIELD_LENGTH_M = 16.541;
  private static final double FIELD_WIDTH_M = 8.069;
  private static final double FIELD_MARGIN_M = 0.25;

  // Pose sanity gating thresholds
  private static final double MAX_FRAME_AGE_SEC = 0.15;
  private static final double MAX_CLOCK_SKEW_SEC = 0.50;
  private static final double MAX_Z_ERROR_M = 0.25;
  private static final double MAX_TILT_RAD = Math.toRadians(15.0);
  private static final double MAX_SINGLE_TAG_AMBIGUITY = 0.20;
  private static final double MAX_SINGLE_TAG_DIST_M = 3.80;
  private static final double MAX_MULTI_TAG_DIST_M = 6.50;
  private static final double MAX_OMEGA_RAD_PER_SEC = 4.0;
  private static final double MAX_VELOCITY_JUMP_MPS = 9.0; // Max plausible speed + bump margin
  private static final double MIN_JUMP_SLACK_M = 0.65;     // Slack for tiny dt / first lock
  private static final double BROWNOUT_WARN_VOLTS = 5.05;

  private enum LedState {
    OFF,
    DISABLED_RED,
    DISABLED_BLUE,
    FAULT_DISCONNECTED,
    FAULT_BROWNOUT,
    LOCK_MULTI_TAG,
    LOCK_SINGLE_TAG,
    PIECE_LOCKED,
    SEARCHING
  }

  private final SwerveDrivePoseEstimator poseEstimator;
  private final DoubleSupplier gyroRateRadPerSecSupplier;

  // Primary localization + intake Daedalus pipelines on Raze
  private final Raze frontRaze;
  private final PoseSignal aprilTagPose;
  private final PortSignal pieceTxDeg;
  private final PortSignal pieceAreaPct;
  private final PortSignal pieceLocked;
  private final PortSignal obstacleMinDistM;
  private final ScalarSignal supplyVolts;
  private final ScalarSignal boardTempC;
  private final LedRing ledRing;

  // Optional NT4 mirror fallback for custom Daedalus outputs
  private final DoubleSubscriber ntPieceTxFallback;
  private final BooleanSubscriber ntPieceLockedFallback;

  // Structured Elastic Dashboard telemetry publishers
  private final StructPublisher<Pose2d> acceptedPosePub;
  private final StructPublisher<Pose2d> rejectedPosePub;
  private final IntegerPublisher tagCountPub;
  private final DoublePublisher avgDistPub;
  private final DoublePublisher ambiguityPub;
  private final DoublePublisher latencyMsPub;
  private final DoublePublisher xyStdDevPub;
  private final DoublePublisher supplyVoltsPub;
  private final DoublePublisher boardTempPub;
  private final BooleanPublisher boardConnectedPub;
  private final BooleanPublisher hasMultiTagPub;
  private final BooleanPublisher pieceLockedPub;
  private final DoublePublisher pieceTxPub;
  private final DoublePublisher obstacleDistPub;
  private final StringPublisher rejectReasonPub;
  private final Field2d elasticField = new Field2d();

  // Runtime state
  private long lastConsumedSeq = -1L;
  private double lastAcceptedTimestampSec = -1.0;
  private int latestTagCount = 0;
  private boolean latestHasPiece = false;
  private double latestPieceTxDeg = 0.0;
  private double latestPieceAreaPct = 0.0;
  private double latestObstacleMinDistM = Double.POSITIVE_INFINITY;
  private LedState lastLedState = LedState.OFF;

  public VisionSubsystem(
      SwerveDrivePoseEstimator poseEstimator,
      DoubleSupplier gyroRateRadPerSecSupplier,
      String razeHost) {
    this.poseEstimator = poseEstimator;
    this.gyroRateRadPerSecSupplier = gyroRateRadPerSecSupplier;

    this.frontRaze = new Raze(razeHost);
    Pipeline tagPipe = frontRaze.pipeline("apriltag");
    Pipeline intakePipe = frontRaze.pipeline("intake-gamepiece");
    Pipeline stereoPipe = frontRaze.pipeline("stereo-obstacle-proximity");

    this.aprilTagPose = tagPipe.pose();
    this.pieceTxDeg = intakePipe.port("piece_tx_deg");
    this.pieceAreaPct = intakePipe.port("piece_area");
    this.pieceLocked = intakePipe.port("piece_locked");
    this.obstacleMinDistM = stereoPipe.port("obstacle_min_dist_m");
    this.supplyVolts = frontRaze.sensor("lemnos.power").channel("volts");
    this.boardTempC = frontRaze.sensor("lemnos.thermal").channel("temp_c");
    this.ledRing = frontRaze.leds();

    NetworkTableInstance nt = NetworkTableInstance.getDefault();
    NetworkTable customNt = nt.getTable("Daedalus/intake-gamepiece");
    this.ntPieceTxFallback = customNt.getDoubleTopic("piece_tx_deg").subscribe(0.0);
    this.ntPieceLockedFallback = customNt.getBooleanTopic("piece_locked").subscribe(false);

    NetworkTable telemetry = nt.getTable("Vision/FrontRaze");
    this.acceptedPosePub = telemetry.getStructTopic("AcceptedPose", Pose2d.struct).publish();
    this.rejectedPosePub = telemetry.getStructTopic("RejectedPose", Pose2d.struct).publish();
    this.tagCountPub = telemetry.getIntegerTopic("TagCount").publish();
    this.avgDistPub = telemetry.getDoubleTopic("AvgTagDistM").publish();
    this.ambiguityPub = telemetry.getDoubleTopic("Ambiguity").publish();
    this.latencyMsPub = telemetry.getDoubleTopic("LatencyMs").publish();
    this.xyStdDevPub = telemetry.getDoubleTopic("XyStdDevM").publish();
    this.supplyVoltsPub = telemetry.getDoubleTopic("SupplyVolts").publish();
    this.boardTempPub = telemetry.getDoubleTopic("BoardTempC").publish();
    this.boardConnectedPub = telemetry.getBooleanTopic("BoardConnected").publish();
    this.hasMultiTagPub = telemetry.getBooleanTopic("HasMultiTagLock").publish();
    this.pieceLockedPub = telemetry.getBooleanTopic("PieceLocked").publish();
    this.pieceTxPub = telemetry.getDoubleTopic("PieceTxDeg").publish();
    this.obstacleDistPub = telemetry.getDoubleTopic("ObstacleMinDistM").publish();
    this.rejectReasonPub = telemetry.getStringTopic("RejectReason").publish();

    SmartDashboard.putData("Vision/Field", elasticField);
  }

  @Override
  public void periodic() {
    // Single batched native refresh across all Orion signals (lock-free)
    PDLib.refreshAll(
        aprilTagPose,
        pieceTxDeg,
        pieceAreaPct,
        pieceLocked,
        obstacleMinDistM,
        supplyVolts,
        boardTempC);

    boolean connected = frontRaze.isConnected();
    double railVolts = supplyVolts.asDouble(0.0);
    double tempC = boardTempC.asDouble(0.0);
    boardConnectedPub.set(connected);
    supplyVoltsPub.set(railVolts);
    boardTempPub.set(tempC);

    // 1. Ingest custom Daedalus outputs (prefer Orion PortSignal, fall back to NT4)
    updateCustomPipelineOutputs();

    // 2. Process AprilTag 6-DOF pose and fuse into SwerveDrivePoseEstimator
    if (connected && aprilTagPose.isFresh(MAX_FRAME_AGE_SEC)) {
      Optional<PoseEstimate> opt = aprilTagPose.getValue();
      if (opt.isPresent()) {
        processPoseEstimate(opt.get());
      }
    } else {
      latestTagCount = 0;
      hasMultiTagPub.set(false);
      rejectReasonPub.set(connected ? "stale_or_no_frame" : "board_disconnected");
    }

    // 3. Mirror fused robot pose to Elastic Field2d widget
    elasticField.setRobotPose(poseEstimator.getEstimatedPosition());

    // 4. Drive on-board 16-LED ring only when logical state transitions
    updateLedRing(connected, railVolts);
  }

  private void processPoseEstimate(PoseEstimate est) {
    // Deduplicate: 50-250 Hz robot loops must never double-count one camera frame
    if (est.sequence() == lastConsumedSeq) {
      return;
    }
    lastConsumedSeq = est.sequence();

    double nowSec = Timer.getFPGATimestamp();
    double captureSec = PDGeometry.toFpgaTimestamp(est);
    double latencySec = nowSec - captureSec;

    // Guard against clock skew or future timestamps corrupting estimator history
    if (latencySec < -0.02 || latencySec > MAX_CLOCK_SKEW_SEC) {
      rejectEstimate(PDGeometry.toPose2d(est.pose()), "invalid_timestamp");
      return;
    }
    double clampedTimestampSec = Math.min(captureSec, nowSec);

    int tagCount = est.tagCount();
    double avgDistM = est.avgTagDistMeters();
    double ambiguity = est.ambiguity();
    latestTagCount = tagCount;

    tagCountPub.set(tagCount);
    avgDistPub.set(avgDistM);
    ambiguityPub.set(ambiguity);
    latencyMsPub.set(Math.max(0.0, latencySec) * 1000.0);

    Pose3d pose3d = PDGeometry.toPose3d(est.pose());
    Pose2d pose2d = pose3d.toPose2d();

    // Sanity Gate A: Minimum tags & single-tag ambiguity / range
    if (tagCount <= 0) {
      rejectEstimate(pose2d, "zero_tags");
      return;
    }
    if (tagCount == 1 && ambiguity > MAX_SINGLE_TAG_AMBIGUITY) {
      rejectEstimate(pose2d, "high_single_tag_ambiguity");
      return;
    }
    if (tagCount == 1 && avgDistM > MAX_SINGLE_TAG_DIST_M) {
      rejectEstimate(pose2d, "single_tag_out_of_range");
      return;
    }
    if (tagCount >= 2 && avgDistM > MAX_MULTI_TAG_DIST_M) {
      rejectEstimate(pose2d, "multi_tag_out_of_range");
      return;
    }

    // Sanity Gate B: Field bounds & planar Z / roll / pitch plausibility
    boolean inField =
        pose2d.getX() >= -FIELD_MARGIN_M
            && pose2d.getX() <= FIELD_LENGTH_M + FIELD_MARGIN_M
            && pose2d.getY() >= -FIELD_MARGIN_M
            && pose2d.getY() <= FIELD_WIDTH_M + FIELD_MARGIN_M;
    if (!inField) {
      rejectEstimate(pose2d, "out_of_field_bounds");
      return;
    }
    if (Math.abs(pose3d.getZ()) > MAX_Z_ERROR_M
        || Math.abs(pose3d.getRotation().getX()) > MAX_TILT_RAD
        || Math.abs(pose3d.getRotation().getY()) > MAX_TILT_RAD) {
      rejectEstimate(pose2d, "non_planar_pose_spike");
      return;
    }

    // Sanity Gate C: Reject violent spin frames
    if (Math.abs(gyroRateRadPerSecSupplier.getAsDouble()) > MAX_OMEGA_RAD_PER_SEC) {
      rejectEstimate(pose2d, "excessive_angular_velocity");
      return;
    }

    // Sanity Gate D: Max velocity jump vs. current estimator while enabled
    if (DriverStation.isEnabled() && lastAcceptedTimestampSec > 0.0) {
      double dt = Math.max(0.02, clampedTimestampSec - lastAcceptedTimestampSec);
      double jumpMeters =
          pose2d.getTranslation().getDistance(poseEstimator.getEstimatedPosition().getTranslation());
      double maxPlausibleJump = MIN_JUMP_SLACK_M + (MAX_VELOCITY_JUMP_MPS * dt);
      if (tagCount == 1 && jumpMeters > maxPlausibleJump) {
        rejectEstimate(pose2d, "single_tag_velocity_jump");
        return;
      }
    }

    // Dynamic distance & tag-count-scaled standard deviations
    Matrix<N3, N1> stdDevs = computeDynamicStdDevs(tagCount, avgDistM, ambiguity);
    poseEstimator.addVisionMeasurement(pose2d, clampedTimestampSec, stdDevs);

    lastAcceptedTimestampSec = clampedTimestampSec;
    acceptedPosePub.set(pose2d);
    xyStdDevPub.set(stdDevs.get(0, 0));
    hasMultiTagPub.set(tagCount >= 2);
    rejectReasonPub.set("accepted");
  }

  private Matrix<N3, N1> computeDynamicStdDevs(int tagCount, double avgDistM, double ambiguity) {
    double dist = Math.max(0.5, avgDistM);
    if (tagCount >= 2) {
      // Tight multi-tag covariance scaled smoothly by distance^1.6 / tagCount
      double xyStd = Math.max(0.03, (0.07 * Math.pow(dist, 1.6)) / tagCount);
      double thetaStd = Math.max(0.08, (0.12 * dist) / tagCount);
      return VecBuilder.fill(xyStd, xyStd, thetaStd);
    }
    // Single-tag: scale aggressively with distance^2 and ambiguity; trust robot gyro for heading
    double ambiguityScale = 1.0 + (ambiguity * 3.0);
    double xyStd = Math.max(0.25, 0.40 * dist * dist * ambiguityScale);
    return VecBuilder.fill(xyStd, xyStd, 999.0);
  }

  private void rejectEstimate(Pose2d pose2d, String reason) {
    rejectedPosePub.set(pose2d);
    hasMultiTagPub.set(false);
    rejectReasonPub.set(reason);
  }

  private void updateCustomPipelineOutputs() {
    if (pieceLocked.isFresh(MAX_FRAME_AGE_SEC)) {
      latestHasPiece = pieceLocked.asBool(false);
      latestPieceTxDeg = pieceTxDeg.asDouble(0.0);
      latestPieceAreaPct = pieceAreaPct.asDouble(0.0);
    } else {
      // Fallback to NT4 mirror if Orion custom topic is routed through NT4
      latestHasPiece = ntPieceLockedFallback.get();
      latestPieceTxDeg = ntPieceTxFallback.get();
      latestPieceAreaPct = 0.0;
    }

    latestObstacleMinDistM =
        obstacleMinDistM.isFresh(MAX_FRAME_AGE_SEC)
            ? obstacleMinDistM.asDouble(Double.POSITIVE_INFINITY)
            : Double.POSITIVE_INFINITY;

    pieceLockedPub.set(latestHasPiece);
    pieceTxPub.set(latestPieceTxDeg);
    obstacleDistPub.set(Double.isFinite(latestObstacleMinDistM) ? latestObstacleMinDistM : -1.0);
  }

  private void updateLedRing(boolean connected, double railVolts) {
    LedState desired;
    if (!connected) {
      desired = LedState.FAULT_DISCONNECTED;
    } else if (railVolts > 0.1 && railVolts < BROWNOUT_WARN_VOLTS) {
      desired = LedState.FAULT_BROWNOUT;
    } else if (DriverStation.isDisabled()) {
      boolean isRed = DriverStation.getAlliance().orElse(Alliance.Blue) == Alliance.Red;
      desired = isRed ? LedState.DISABLED_RED : LedState.DISABLED_BLUE;
    } else if (latestTagCount >= 2) {
      desired = LedState.LOCK_MULTI_TAG;
    } else if (latestTagCount == 1) {
      desired = LedState.LOCK_SINGLE_TAG;
    } else if (latestHasPiece) {
      desired = LedState.PIECE_LOCKED;
    } else {
      desired = LedState.SEARCHING;
    }

    if (desired == lastLedState) {
      return; // Debounce: only send Orion LED update on state transitions
    }
    lastLedState = desired;

    switch (desired) {
      case DISABLED_RED -> ledRing.setPattern("breathe", 220, 30, 30, 0.7);
      case DISABLED_BLUE -> ledRing.setPattern("breathe", 25, 70, 235, 0.7);
      case FAULT_BROWNOUT -> ledRing.setPattern("flash", 255, 110, 0, 3.0);
      case LOCK_MULTI_TAG -> ledRing.setSolid(0, 255, 80);
      case LOCK_SINGLE_TAG -> ledRing.setSolid(0, 190, 255);
      case PIECE_LOCKED -> ledRing.setPattern("comet", 255, 165, 0, 1.5);
      case SEARCHING -> ledRing.setPattern("larson", 210, 30, 40, 1.0);
      case FAULT_DISCONNECTED, OFF -> ledRing.off();
    }
  }

  public boolean hasMultiTagLock() {
    return latestTagCount >= 2;
  }

  public boolean hasGamePiece() {
    return latestHasPiece;
  }

  public double getGamePieceTxDeg() {
    return latestPieceTxDeg;
  }

  public double getGamePieceAreaPct() {
    return latestPieceAreaPct;
  }

  public double getObstacleMinDistMeters() {
    return latestObstacleMinDistM;
  }

  @Override
  public void close() {
    frontRaze.close();
  }
}`,
            },
            {
              lang: "cpp",
              label: "C++20 (VisionSubsystem.hpp)",
              code: `#pragma once

#include <frc/estimator/SwerveDrivePoseEstimator.h>
#include <frc/geometry/Pose2d.h>
#include <frc/smartdashboard/Field2d.h>
#include <frc2/command/SubsystemBase.h>
#include <networktables/BooleanTopic.h>
#include <networktables/DoubleTopic.h>
#include <networktables/IntegerTopic.h>
#include <networktables/NetworkTableInstance.h>
#include <networktables/StringTopic.h>
#include <networktables/StructTopic.h>
#include <pdlib/pdlib.hpp>
#include <pdlib/wpilib_geom.hpp>
#include <units/angle.h>
#include <units/angular_velocity.h>
#include <units/length.h>
#include <units/time.h>
#include <units/velocity.h>
#include <wpi/array.h>

#include <cstdint>
#include <functional>
#include <limits>
#include <string>

struct VisionConfig {
  units::meter_t field_length{16.541_m};
  units::meter_t field_width{8.069_m};
  units::meter_t field_margin{0.25_m};
  units::second_t max_frame_age{150_ms};
  units::second_t max_clock_skew{500_ms};
  units::meter_t max_z_error{0.25_m};
  units::radian_t max_tilt{15.0_deg};
  double max_single_tag_ambiguity{0.20};
  units::meter_t max_single_tag_dist{3.80_m};
  units::meter_t max_multi_tag_dist{6.50_m};
  units::radians_per_second_t max_omega{4.0_rad_per_s};
  units::meters_per_second_t max_velocity_jump{9.0_mps};
  units::meter_t min_jump_slack{0.65_m};
  double brownout_warn_volts{5.05};
};

struct GamePieceTarget {
  bool locked{false};
  double tx_deg{0.0};
  double area_pct{0.0};
};

class VisionSubsystem : public frc2::SubsystemBase {
 public:
  VisionSubsystem(
      frc::SwerveDrivePoseEstimator<4>& pose_estimator,
      std::function<units::radians_per_second_t()> gyro_rate_supplier,
      std::string raze_host = "raze-front",
      VisionConfig config = {});

  void Periodic() override;

  [[nodiscard]] bool HasMultiTagLock() const noexcept { return m_latestTagCount >= 2; }
  [[nodiscard]] GamePieceTarget GetGamePieceTarget() const noexcept { return m_pieceTarget; }
  [[nodiscard]] units::meter_t GetObstacleMinDist() const noexcept { return m_obstacleMinDist; }

 private:
  enum class LedState {
    kOff,
    kDisabledRed,
    kDisabledBlue,
    kFaultDisconnected,
    kFaultBrownout,
    kLockMultiTag,
    kLockSingleTag,
    kPieceLocked,
    kSearching
  };

  void ProcessPoseEstimate(const pdlib::PoseEstimate& est);
  [[nodiscard]] wpi::array<double, 3> ComputeDynamicStdDevs(
      int tag_count, units::meter_t avg_dist, double ambiguity) const;
  void RejectEstimate(const frc::Pose2d& pose, std::string_view reason);
  void UpdateCustomOutputs();
  void UpdateLedRing(bool connected, double rail_volts);

  frc::SwerveDrivePoseEstimator<4>& m_poseEstimator;
  std::function<units::radians_per_second_t()> m_gyroRateSupplier;
  VisionConfig m_cfg;

  // PDLib handles & signals
  pdlib::Raze m_frontRaze;
  pdlib::PoseSignal m_aprilTagPose;
  pdlib::PortSignal m_pieceTxDeg;
  pdlib::PortSignal m_pieceAreaPct;
  pdlib::PortSignal m_pieceLocked;
  pdlib::PortSignal m_obstacleMinDistSig;
  pdlib::ScalarSignal m_supplyVolts;
  pdlib::ScalarSignal m_boardTempC;
  pdlib::LedRing m_ledRing;

  // NT4 fallback subscribers for custom Daedalus outputs
  nt::DoubleSubscriber m_ntPieceTxFallback;
  nt::BooleanSubscriber m_ntPieceLockedFallback;

  // Elastic Dashboard structured publishers
  nt::StructPublisher<frc::Pose2d> m_acceptedPosePub;
  nt::StructPublisher<frc::Pose2d> m_rejectedPosePub;
  nt::IntegerPublisher m_tagCountPub;
  nt::DoublePublisher m_avgDistPub;
  nt::DoublePublisher m_ambiguityPub;
  nt::DoublePublisher m_latencyMsPub;
  nt::DoublePublisher m_xyStdDevPub;
  nt::DoublePublisher m_supplyVoltsPub;
  nt::DoublePublisher m_boardTempPub;
  nt::BooleanPublisher m_boardConnectedPub;
  nt::BooleanPublisher m_hasMultiTagPub;
  nt::BooleanPublisher m_pieceLockedPub;
  nt::DoublePublisher m_pieceTxPub;
  nt::DoublePublisher m_obstacleDistPub;
  nt::StringPublisher m_rejectReasonPub;
  frc::Field2d m_elasticField;

  // Runtime state
  std::int64_t m_lastConsumedSeq{-1};
  units::second_t m_lastAcceptedTimestamp{-1.0_s};
  int m_latestTagCount{0};
  GamePieceTarget m_pieceTarget{};
  units::meter_t m_obstacleMinDist{std::numeric_limits<double>::infinity()};
  LedState m_lastLedState{LedState::kOff};
};`,
            },
            {
              lang: "cpp",
              label: "C++20 (VisionSubsystem.cpp)",
              code: `#include "subsystems/VisionSubsystem.hpp"

#include <frc/DriverStation.h>
#include <frc/Timer.h>
#include <frc/geometry/Pose3d.h>
#include <frc/smartdashboard/SmartDashboard.h>
#include <units/math.h>

#include <algorithm>
#include <cmath>
#include <utility>

using namespace units::literals;

VisionSubsystem::VisionSubsystem(
    frc::SwerveDrivePoseEstimator<4>& pose_estimator,
    std::function<units::radians_per_second_t()> gyro_rate_supplier,
    std::string raze_host,
    VisionConfig config)
    : m_poseEstimator{pose_estimator},
      m_gyroRateSupplier{std::move(gyro_rate_supplier)},
      m_cfg{config},
      m_frontRaze{std::move(raze_host)},
      m_aprilTagPose{m_frontRaze.pipeline("apriltag").pose()},
      m_pieceTxDeg{m_frontRaze.pipeline("intake-gamepiece").port("piece_tx_deg")},
      m_pieceAreaPct{m_frontRaze.pipeline("intake-gamepiece").port("piece_area")},
      m_pieceLocked{m_frontRaze.pipeline("intake-gamepiece").port("piece_locked")},
      m_obstacleMinDistSig{
          m_frontRaze.pipeline("stereo-obstacle-proximity").port("obstacle_min_dist_m")},
      m_supplyVolts{m_frontRaze.sensor("lemnos.power").channel("volts")},
      m_boardTempC{m_frontRaze.sensor("lemnos.thermal").channel("temp_c")},
      m_ledRing{m_frontRaze.leds()} {
  auto nt = nt::NetworkTableInstance::GetDefault();
  auto custom_nt = nt.GetTable("Daedalus/intake-gamepiece");
  m_ntPieceTxFallback = custom_nt->GetDoubleTopic("piece_tx_deg").Subscribe(0.0);
  m_ntPieceLockedFallback = custom_nt->GetBooleanTopic("piece_locked").Subscribe(false);

  auto telemetry = nt.GetTable("Vision/FrontRaze");
  m_acceptedPosePub = telemetry->GetStructTopic<frc::Pose2d>("AcceptedPose").Publish();
  m_rejectedPosePub = telemetry->GetStructTopic<frc::Pose2d>("RejectedPose").Publish();
  m_tagCountPub = telemetry->GetIntegerTopic("TagCount").Publish();
  m_avgDistPub = telemetry->GetDoubleTopic("AvgTagDistM").Publish();
  m_ambiguityPub = telemetry->GetDoubleTopic("Ambiguity").Publish();
  m_latencyMsPub = telemetry->GetDoubleTopic("LatencyMs").Publish();
  m_xyStdDevPub = telemetry->GetDoubleTopic("XyStdDevM").Publish();
  m_supplyVoltsPub = telemetry->GetDoubleTopic("SupplyVolts").Publish();
  m_boardTempPub = telemetry->GetDoubleTopic("BoardTempC").Publish();
  m_boardConnectedPub = telemetry->GetBooleanTopic("BoardConnected").Publish();
  m_hasMultiTagPub = telemetry->GetBooleanTopic("HasMultiTagLock").Publish();
  m_pieceLockedPub = telemetry->GetBooleanTopic("PieceLocked").Publish();
  m_pieceTxPub = telemetry->GetDoubleTopic("PieceTxDeg").Publish();
  m_obstacleDistPub = telemetry->GetDoubleTopic("ObstacleMinDistM").Publish();
  m_rejectReasonPub = telemetry->GetStringTopic("RejectReason").Publish();

  frc::SmartDashboard::PutData("Vision/Field", &m_elasticField);
}

void VisionSubsystem::Periodic() {
  // Single lock-free batched snapshot across all PDLib signals
  pdlib::refresh_all(
      m_aprilTagPose,
      m_pieceTxDeg,
      m_pieceAreaPct,
      m_pieceLocked,
      m_obstacleMinDistSig,
      m_supplyVolts,
      m_boardTempC);

  const bool connected = m_frontRaze.is_connected();
  const double rail_volts = m_supplyVolts.as_double().value_or(0.0);
  const double temp_c = m_boardTempC.as_double().value_or(0.0);
  m_boardConnectedPub.Set(connected);
  m_supplyVoltsPub.Set(rail_volts);
  m_boardTempPub.Set(temp_c);

  UpdateCustomOutputs();

  if (connected && m_aprilTagPose.is_fresh(m_cfg.max_frame_age)) {
    if (const auto est = m_aprilTagPose.value()) {
      ProcessPoseEstimate(*est);
    }
  } else {
    m_latestTagCount = 0;
    m_hasMultiTagPub.Set(false);
    m_rejectReasonPub.Set(connected ? "stale_or_no_frame" : "board_disconnected");
  }

  m_elasticField.SetRobotPose(m_poseEstimator.GetEstimatedPosition());
  UpdateLedRing(connected, rail_volts);
}

void VisionSubsystem::ProcessPoseEstimate(const pdlib::PoseEstimate& est) {
  if (static_cast<std::int64_t>(est.sequence) == m_lastConsumedSeq) {
    return; // Already fused this shutter frame
  }
  m_lastConsumedSeq = static_cast<std::int64_t>(est.sequence);

  const units::second_t now = frc::Timer::GetFPGATimestamp();
  const units::second_t capture = pdlib::wpilib::to_timestamp(est);
  const units::second_t latency = now - capture;

  if (latency < -20_ms || latency > m_cfg.max_clock_skew) {
    RejectEstimate(pdlib::wpilib::to_pose2d(est.pose), "invalid_timestamp");
    return;
  }
  const units::second_t clamped_ts = units::math::min(capture, now);

  const int tag_count = static_cast<int>(est.tag_count);
  const units::meter_t avg_dist{est.avg_tag_dist_m};
  const double ambiguity = est.ambiguity;
  m_latestTagCount = tag_count;

  m_tagCountPub.Set(tag_count);
  m_avgDistPub.Set(avg_dist.value());
  m_ambiguityPub.Set(ambiguity);
  m_latencyMsPub.Set(std::max(0.0, latency.value()) * 1000.0);

  const frc::Pose3d pose3d = pdlib::wpilib::to_pose3d(est.pose);
  const frc::Pose2d pose2d = pose3d.ToPose2d();

  // Gate A: Tag count, ambiguity & distance range
  if (tag_count <= 0) {
    RejectEstimate(pose2d, "zero_tags");
    return;
  }
  if (tag_count == 1 && ambiguity > m_cfg.max_single_tag_ambiguity) {
    RejectEstimate(pose2d, "high_single_tag_ambiguity");
    return;
  }
  if (tag_count == 1 && avg_dist > m_cfg.max_single_tag_dist) {
    RejectEstimate(pose2d, "single_tag_out_of_range");
    return;
  }
  if (tag_count >= 2 && avg_dist > m_cfg.max_multi_tag_dist) {
    RejectEstimate(pose2d, "multi_tag_out_of_range");
    return;
  }

  // Gate B: Field envelope & planar Z / roll / pitch sanity
  const bool in_field =
      pose2d.X() >= -m_cfg.field_margin &&
      pose2d.X() <= m_cfg.field_length + m_cfg.field_margin &&
      pose2d.Y() >= -m_cfg.field_margin &&
      pose2d.Y() <= m_cfg.field_width + m_cfg.field_margin;
  if (!in_field) {
    RejectEstimate(pose2d, "out_of_field_bounds");
    return;
  }
  if (units::math::abs(pose3d.Z()) > m_cfg.max_z_error ||
      units::math::abs(pose3d.Rotation().X()) > m_cfg.max_tilt ||
      units::math::abs(pose3d.Rotation().Y()) > m_cfg.max_tilt) {
    RejectEstimate(pose2d, "non_planar_pose_spike");
    return;
  }

  // Gate C: Drivetrain spin-rate rejection
  if (units::math::abs(m_gyroRateSupplier()) > m_cfg.max_omega) {
    RejectEstimate(pose2d, "excessive_angular_velocity");
    return;
  }

  // Gate D: Velocity jump check on single-tag frames while enabled
  if (frc::DriverStation::IsEnabled() && m_lastAcceptedTimestamp > 0_s) {
    const units::second_t dt = units::math::max(20_ms, clamped_ts - m_lastAcceptedTimestamp);
    const units::meter_t jump =
        pose2d.Translation().Distance(m_poseEstimator.GetEstimatedPosition().Translation());
    const units::meter_t max_jump = m_cfg.min_jump_slack + (m_cfg.max_velocity_jump * dt);
    if (tag_count == 1 && jump > max_jump) {
      RejectEstimate(pose2d, "single_tag_velocity_jump");
      return;
    }
  }

  const auto std_devs = ComputeDynamicStdDevs(tag_count, avg_dist, ambiguity);
  m_poseEstimator.AddVisionMeasurement(pose2d, clamped_ts, std_devs);

  m_lastAcceptedTimestamp = clamped_ts;
  m_acceptedPosePub.Set(pose2d);
  m_xyStdDevPub.Set(std_devs[0]);
  m_hasMultiTagPub.Set(tag_count >= 2);
  m_rejectReasonPub.Set("accepted");
}

wpi::array<double, 3> VisionSubsystem::ComputeDynamicStdDevs(
    int tag_count, units::meter_t avg_dist, double ambiguity) const {
  const double d = std::max(0.5, avg_dist.value());
  if (tag_count >= 2) {
    const double xy = std::max(0.03, (0.07 * std::pow(d, 1.6)) / tag_count);
    const double th = std::max(0.08, (0.12 * d) / tag_count);
    return {xy, xy, th};
  }
  const double amb_scale = 1.0 + (ambiguity * 3.0);
  const double xy = std::max(0.25, 0.40 * d * d * amb_scale);
  return {xy, xy, 999.0}; // Preserve robot gyro heading on single-tag frames
}

void VisionSubsystem::RejectEstimate(const frc::Pose2d& pose, std::string_view reason) {
  m_rejectedPosePub.Set(pose);
  m_hasMultiTagPub.Set(false);
  m_rejectReasonPub.Set(reason);
}

void VisionSubsystem::UpdateCustomOutputs() {
  if (m_pieceLocked.is_fresh(m_cfg.max_frame_age)) {
    m_pieceTarget.locked = m_pieceLocked.as_bool().value_or(false);
    m_pieceTarget.tx_deg = m_pieceTxDeg.as_double().value_or(0.0);
    m_pieceTarget.area_pct = m_pieceAreaPct.as_double().value_or(0.0);
  } else {
    m_pieceTarget.locked = m_ntPieceLockedFallback.Get();
    m_pieceTarget.tx_deg = m_ntPieceTxFallback.Get();
    m_pieceTarget.area_pct = 0.0;
  }

  if (m_obstacleMinDistSig.is_fresh(m_cfg.max_frame_age)) {
    m_obstacleMinDist = units::meter_t{
        m_obstacleMinDistSig.as_double().value_or(std::numeric_limits<double>::infinity())};
  } else {
    m_obstacleMinDist = units::meter_t{std::numeric_limits<double>::infinity()};
  }

  m_pieceLockedPub.Set(m_pieceTarget.locked);
  m_pieceTxPub.Set(m_pieceTarget.tx_deg);
  m_obstacleDistPub.Set(
      std::isfinite(m_obstacleMinDist.value()) ? m_obstacleMinDist.value() : -1.0);
}

void VisionSubsystem::UpdateLedRing(bool connected, double rail_volts) {
  LedState desired = LedState::kSearching;
  if (!connected) {
    desired = LedState::kFaultDisconnected;
  } else if (rail_volts > 0.1 && rail_volts < m_cfg.brownout_warn_volts) {
    desired = LedState::kFaultBrownout;
  } else if (frc::DriverStation::IsDisabled()) {
    const bool is_red =
        frc::DriverStation::GetAlliance().value_or(frc::DriverStation::Alliance::kBlue) ==
        frc::DriverStation::Alliance::kRed;
    desired = is_red ? LedState::kDisabledRed : LedState::kDisabledBlue;
  } else if (m_latestTagCount >= 2) {
    desired = LedState::kLockMultiTag;
  } else if (m_latestTagCount == 1) {
    desired = LedState::kLockSingleTag;
  } else if (m_pieceTarget.locked) {
    desired = LedState::kPieceLocked;
  }

  if (desired == m_lastLedState) {
    return;
  }
  m_lastLedState = desired;

  switch (desired) {
    case LedState::kDisabledRed:
      m_ledRing.set_pattern("breathe", 220, 30, 30, 0.7);
      break;
    case LedState::kDisabledBlue:
      m_ledRing.set_pattern("breathe", 25, 70, 235, 0.7);
      break;
    case LedState::kFaultBrownout:
      m_ledRing.set_pattern("flash", 255, 110, 0, 3.0);
      break;
    case LedState::kLockMultiTag:
      m_ledRing.set_solid(0, 255, 80);
      break;
    case LedState::kLockSingleTag:
      m_ledRing.set_solid(0, 190, 255);
      break;
    case LedState::kPieceLocked:
      m_ledRing.set_pattern("comet", 255, 165, 0, 1.5);
      break;
    case LedState::kSearching:
      m_ledRing.set_pattern("larson", 210, 30, 40, 1.0);
      break;
    case LedState::kFaultDisconnected:
    case LedState::kOff:
      m_ledRing.off();
      break;
  }
}`,
            },
            {
              lang: "python",
              label: "Python (vision_subsystem.py)",
              code: `from __future__ import annotations

import math
from dataclasses import dataclass
from enum import Enum, auto
from typing import Callable

import commands2
import ntcore
import pdlib
import pdlib_wpilib
import wpilib
from wpimath.estimator import SwerveDrive4PoseEstimator
from wpimath.geometry import Pose2d, Pose3d


@dataclass(frozen=True)
class VisionConfig:
    field_length_m: float = 16.541
    field_width_m: float = 8.069
    field_margin_m: float = 0.25
    max_frame_age_sec: float = 0.15
    max_clock_skew_sec: float = 0.50
    max_z_error_m: float = 0.25
    max_tilt_rad: float = math.radians(15.0)
    max_single_tag_ambiguity: float = 0.20
    max_single_tag_dist_m: float = 3.80
    max_multi_tag_dist_m: float = 6.50
    max_omega_rad_per_sec: float = 4.0
    max_velocity_jump_mps: float = 9.0
    min_jump_slack_m: float = 0.65
    brownout_warn_volts: float = 5.05


@dataclass
class GamePieceTarget:
    locked: bool = False
    tx_deg: float = 0.0
    area_pct: float = 0.0


class _LedState(Enum):
    OFF = auto()
    DISABLED_RED = auto()
    DISABLED_BLUE = auto()
    FAULT_DISCONNECTED = auto()
    FAULT_BROWNOUT = auto()
    LOCK_MULTI_TAG = auto()
    LOCK_SINGLE_TAG = auto()
    PIECE_LOCKED = auto()
    SEARCHING = auto()


class VisionSubsystem(commands2.Subsystem):
    """Production RobotPy 2026 VisionSubsystem for Prometheus Raze + PDLib."""

    def __init__(
        self,
        pose_estimator: SwerveDrive4PoseEstimator,
        gyro_rate_rad_per_sec: Callable[[], float],
        raze_host: str = "raze-front",
        config: VisionConfig | None = None,
    ) -> None:
        super().__init__()
        self._estimator = pose_estimator
        self._gyro_rate_fn = gyro_rate_rad_per_sec
        self._cfg = config or VisionConfig()

        # Primary localization + custom Daedalus pipelines
        self._raze = pdlib.Raze(raze_host)
        self._tag_pose = self._raze.pipeline("apriltag").pose()

        intake_pipe = self._raze.pipeline("intake-gamepiece")
        self._piece_tx = intake_pipe.port("piece_tx_deg")
        self._piece_area = intake_pipe.port("piece_area")
        self._piece_locked = intake_pipe.port("piece_locked")

        stereo_pipe = self._raze.pipeline("stereo-obstacle-proximity")
        self._obstacle_dist = stereo_pipe.port("obstacle_min_dist_m")

        self._supply_volts = self._raze.sensor("lemnos.power").channel("volts")
        self._board_temp_c = self._raze.sensor("lemnos.thermal").channel("temp_c")
        self._leds = self._raze.leds()

        # Optional NT4 fallback for custom Daedalus outputs
        nt = ntcore.NetworkTableInstance.getDefault()
        custom_nt = nt.getTable("Daedalus/intake-gamepiece")
        self._nt_piece_tx_fallback = custom_nt.getDoubleTopic("piece_tx_deg").subscribe(0.0)
        self._nt_piece_locked_fallback = custom_nt.getBooleanTopic("piece_locked").subscribe(False)

        # Structured Elastic Dashboard publishers
        telemetry = nt.getTable("Vision/FrontRaze")
        self._accepted_pose_pub = telemetry.getStructTopic("AcceptedPose", Pose2d).publish()
        self._rejected_pose_pub = telemetry.getStructTopic("RejectedPose", Pose2d).publish()
        self._tag_count_pub = telemetry.getIntegerTopic("TagCount").publish()
        self._avg_dist_pub = telemetry.getDoubleTopic("AvgTagDistM").publish()
        self._ambiguity_pub = telemetry.getDoubleTopic("Ambiguity").publish()
        self._latency_ms_pub = telemetry.getDoubleTopic("LatencyMs").publish()
        self._xy_std_pub = telemetry.getDoubleTopic("XyStdDevM").publish()
        self._volts_pub = telemetry.getDoubleTopic("SupplyVolts").publish()
        self._temp_pub = telemetry.getDoubleTopic("BoardTempC").publish()
        self._connected_pub = telemetry.getBooleanTopic("BoardConnected").publish()
        self._multi_tag_pub = telemetry.getBooleanTopic("HasMultiTagLock").publish()
        self._piece_locked_pub = telemetry.getBooleanTopic("PieceLocked").publish()
        self._piece_tx_pub = telemetry.getDoubleTopic("PieceTxDeg").publish()
        self._obstacle_dist_pub = telemetry.getDoubleTopic("ObstacleMinDistM").publish()
        self._reject_reason_pub = telemetry.getStringTopic("RejectReason").publish()

        self._elastic_field = wpilib.Field2d()
        wpilib.SmartDashboard.putData("Vision/Field", self._elastic_field)

        # Runtime state
        self._last_seq: int = -1
        self._last_accepted_ts: float = -1.0
        self._latest_tag_count: int = 0
        self._piece_target = GamePieceTarget()
        self._obstacle_min_dist_m: float = math.inf
        self._last_led_state: _LedState = _LedState.OFF

    def periodic(self) -> None:
        # Single native FFI batch refresh for all Orion signals
        pdlib.refresh_all([
            self._tag_pose,
            self._piece_tx,
            self._piece_area,
            self._piece_locked,
            self._obstacle_dist,
            self._supply_volts,
            self._board_temp_c,
        ])

        connected = self._raze.is_connected()
        rail_volts = self._supply_volts.as_double(0.0)
        temp_c = self._board_temp_c.as_double(0.0)
        self._connected_pub.set(connected)
        self._volts_pub.set(rail_volts)
        self._temp_pub.set(temp_c)

        self._update_custom_outputs()

        if connected and self._tag_pose.is_fresh(self._cfg.max_frame_age_sec):
            est = self._tag_pose.value
            if est is not None:
                self._process_pose_estimate(est)
        else:
            self._latest_tag_count = 0
            self._multi_tag_pub.set(False)
            self._reject_reason_pub.set("stale_or_no_frame" if connected else "board_disconnected")

        self._elastic_field.setRobotPose(self._estimator.getEstimatedPosition())
        self._update_led_ring(connected, rail_volts)

    def _process_pose_estimate(self, est: pdlib.PoseEstimate) -> None:
        if est.sequence == self._last_seq:
            return
        self._last_seq = est.sequence

        now_sec = wpilib.Timer.getFPGATimestamp()
        capture_sec = est.fpga_timestamp_sec
        latency_sec = now_sec - capture_sec

        if latency_sec < -0.02 or latency_sec > self._cfg.max_clock_skew_sec:
            self._reject(pdlib_wpilib.to_pose2d(est.pose), "invalid_timestamp")
            return
        clamped_ts = min(capture_sec, now_sec)

        tag_count = int(est.tag_count)
        avg_dist_m = float(est.avg_tag_dist_m)
        ambiguity = float(est.ambiguity)
        self._latest_tag_count = tag_count

        self._tag_count_pub.set(tag_count)
        self._avg_dist_pub.set(avg_dist_m)
        self._ambiguity_pub.set(ambiguity)
        self._latency_ms_pub.set(max(0.0, latency_sec) * 1000.0)

        pose3d: Pose3d = pdlib_wpilib.to_pose3d(est.pose)
        pose2d: Pose2d = pose3d.toPose2d()

        # Gate A: Tag count, ambiguity, and range
        if tag_count <= 0:
            self._reject(pose2d, "zero_tags")
            return
        if tag_count == 1 and ambiguity > self._cfg.max_single_tag_ambiguity:
            self._reject(pose2d, "high_single_tag_ambiguity")
            return
        if tag_count == 1 and avg_dist_m > self._cfg.max_single_tag_dist_m:
            self._reject(pose2d, "single_tag_out_of_range")
            return
        if tag_count >= 2 and avg_dist_m > self._cfg.max_multi_tag_dist_m:
            self._reject(pose2d, "multi_tag_out_of_range")
            return

        # Gate B: Field envelope & planar Z / roll / pitch sanity
        m = self._cfg.field_margin_m
        in_field = (
            -m <= pose2d.X() <= self._cfg.field_length_m + m
            and -m <= pose2d.Y() <= self._cfg.field_width_m + m
        )
        if not in_field:
            self._reject(pose2d, "out_of_field_bounds")
            return
        if (
            abs(pose3d.Z()) > self._cfg.max_z_error_m
            or abs(pose3d.rotation().X()) > self._cfg.max_tilt_rad
            or abs(pose3d.rotation().Y()) > self._cfg.max_tilt_rad
        ):
            self._reject(pose2d, "non_planar_pose_spike")
            return

        # Gate C: Angular velocity gate
        if abs(self._gyro_rate_fn()) > self._cfg.max_omega_rad_per_sec:
            self._reject(pose2d, "excessive_angular_velocity")
            return

        # Gate D: Single-tag velocity jump gate while enabled
        if wpilib.DriverStation.isEnabled() and self._last_accepted_ts > 0.0:
            dt = max(0.02, clamped_ts - self._last_accepted_ts)
            est_pos = self._estimator.getEstimatedPosition().translation()
            jump_m = pose2d.translation().distance(est_pos)
            max_jump = self._cfg.min_jump_slack_m + (self._cfg.max_velocity_jump_mps * dt)
            if tag_count == 1 and jump_m > max_jump:
                self._reject(pose2d, "single_tag_velocity_jump")
                return

        xy_std, theta_std = self._compute_dynamic_std_devs(tag_count, avg_dist_m, ambiguity)
        self._estimator.addVisionMeasurement(pose2d, clamped_ts, (xy_std, xy_std, theta_std))

        self._last_accepted_ts = clamped_ts
        self._accepted_pose_pub.set(pose2d)
        self._xy_std_pub.set(xy_std)
        self._multi_tag_pub.set(tag_count >= 2)
        self._reject_reason_pub.set("accepted")

    @staticmethod
    def _compute_dynamic_std_devs(
        tag_count: int, avg_dist_m: float, ambiguity: float
    ) -> tuple[float, float]:
        dist = max(0.5, avg_dist_m)
        if tag_count >= 2:
            xy = max(0.03, (0.07 * (dist ** 1.6)) / tag_count)
            theta = max(0.08, (0.12 * dist) / tag_count)
            return xy, theta
        amb_scale = 1.0 + (ambiguity * 3.0)
        xy = max(0.25, 0.40 * (dist ** 2) * amb_scale)
        return xy, 999.0  # Let drivetrain gyro own heading on single-tag frames

    def _reject(self, pose2d: Pose2d, reason: str) -> None:
        self._rejected_pose_pub.set(pose2d)
        self._multi_tag_pub.set(False)
        self._reject_reason_pub.set(reason)

    def _update_custom_outputs(self) -> None:
        if self._piece_locked.is_fresh(self._cfg.max_frame_age_sec):
            self._piece_target.locked = self._piece_locked.as_bool(False)
            self._piece_target.tx_deg = self._piece_tx.as_double(0.0)
            self._piece_target.area_pct = self._piece_area.as_double(0.0)
        else:
            self._piece_target.locked = self._nt_piece_locked_fallback.get()
            self._piece_target.tx_deg = self._nt_piece_tx_fallback.get()
            self._piece_target.area_pct = 0.0

        if self._obstacle_dist.is_fresh(self._cfg.max_frame_age_sec):
            self._obstacle_min_dist_m = self._obstacle_dist.as_double(math.inf)
        else:
            self._obstacle_min_dist_m = math.inf

        self._piece_locked_pub.set(self._piece_target.locked)
        self._piece_tx_pub.set(self._piece_target.tx_deg)
        self._obstacle_dist_pub.set(
            self._obstacle_min_dist_m if math.isfinite(self._obstacle_min_dist_m) else -1.0
        )

    def _update_led_ring(self, connected: bool, rail_volts: float) -> None:
        if not connected:
            desired = _LedState.FAULT_DISCONNECTED
        elif 0.1 < rail_volts < self._cfg.brownout_warn_volts:
            desired = _LedState.FAULT_BROWNOUT
        elif wpilib.DriverStation.isDisabled():
            is_red = wpilib.DriverStation.getAlliance() == wpilib.DriverStation.Alliance.kRed
            desired = _LedState.DISABLED_RED if is_red else _LedState.DISABLED_BLUE
        elif self._latest_tag_count >= 2:
            desired = _LedState.LOCK_MULTI_TAG
        elif self._latest_tag_count == 1:
            desired = _LedState.LOCK_SINGLE_TAG
        elif self._piece_target.locked:
            desired = _LedState.PIECE_LOCKED
        else:
            desired = _LedState.SEARCHING

        if desired == self._last_led_state:
            return
        self._last_led_state = desired

        if desired == _LedState.DISABLED_RED:
            self._leds.set_pattern("breathe", 220, 30, 30, 0.7)
        elif desired == _LedState.DISABLED_BLUE:
            self._leds.set_pattern("breathe", 25, 70, 235, 0.7)
        elif desired == _LedState.FAULT_BROWNOUT:
            self._leds.set_pattern("flash", 255, 110, 0, 3.0)
        elif desired == _LedState.LOCK_MULTI_TAG:
            self._leds.set_solid(0, 255, 80)
        elif desired == _LedState.LOCK_SINGLE_TAG:
            self._leds.set_solid(0, 190, 255)
        elif desired == _LedState.PIECE_LOCKED:
            self._leds.set_pattern("comet", 255, 165, 0, 1.5)
        elif desired == _LedState.SEARCHING:
            self._leds.set_pattern("larson", 210, 30, 40, 1.0)
        else:
            self._leds.off()

    @property
    def has_multi_tag_lock(self) -> bool:
        return self._latest_tag_count >= 2

    @property
    def game_piece_target(self) -> GamePieceTarget:
        return self._piece_target

    @property
    def obstacle_min_dist_m(self) -> float:
        return self._obstacle_min_dist_m`,
            },
          ],
        },
      },
      {
        id: "pose-gating-tuning",
        heading: "Gating & Covariance Tuning Guide",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Gate / Covariance Parameter</th><th>Default</th><th>Competition Range</th><th>Impact on Swerve Pose Estimator</th></tr></thead>
    <tbody>
      <tr><td><code>MAX_SINGLE_TAG_AMBIGUITY</code></td><td><code>0.20</code></td><td><code>0.15 – 0.22</code></td><td>Tightening eliminates single-tag mirror flips; above <code>0.25</code> risks 2+ meter lateral snaps during auto.</td></tr>
      <tr><td><code>MAX_SINGLE_TAG_DIST_M</code></td><td><code>3.80 m</code></td><td><code>3.0 – 4.5 m</code></td><td>Beyond 4 m, a single 6.5&quot; tag spans &lt;25 px and depth noise dominates X/Y error.</td></tr>
      <tr><td><code>MAX_OMEGA_RAD_PER_SEC</code></td><td><code>4.0 rad/s</code></td><td><code>3.0 – 6.0 rad/s</code></td><td>Skips vision updates during violent defense spins where small timestamp deltas amplify heading error.</td></tr>
      <tr><td><code>MAX_Z_ERROR_M</code> / <code>MAX_TILT_RAD</code></td><td><code>0.25 m</code> / <code>15°</code></td><td><code>0.18 – 0.35 m</code> / <code>12° – 20°</code></td><td>Instantly catches corrupted PnP solves that put the robot floating above the field or tilted into the carpet.</td></tr>
      <tr><td>Multi-tag XY std-dev formula</td><td><code>0.07·d^1.6 / tags</code></td><td>Base <code>0.05 – 0.12</code></td><td>Lower pulls the estimator faster onto vision (crisp auto-align); higher blends more smoothly with wheel odometry.</td></tr>
      <tr><td>Single-tag theta std-dev</td><td><code>999.0 rad</code></td><td>Always <code>999.0</code></td><td>Forces the Kalman filter to keep your drivetrain IMU/gyro heading while still correcting X/Y drift.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout"><strong>Elastic Dashboard Tip:</strong> Drag <code>Vision/FrontRaze/AcceptedPose</code> and <code>Vision/FrontRaze/RejectedPose</code> onto an Elastic <em>Field</em> widget alongside <code>Vision/Field</code> to visually inspect every rejected outlier in replay without guessing why a frame was dropped.</div>`,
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
          title: "4-Camera Raze Fleet Subsystem (Java, C++20 & Python)",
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
            {
              lang: "cpp",
              label: "C++20",
              code: `#include <frc/estimator/SwerveDrivePoseEstimator.h>
#include <pdlib/pdlib.hpp>
#include <pdlib/wpilib_geom.hpp>
#include <units/angular_velocity.h>
#include <units/math.h>

#include <algorithm>
#include <array>
#include <cstdint>

struct CamSlot {
  pdlib::Raze raze;
  pdlib::PoseSignal pose;
  std::int64_t last_seq{-1};

  explicit CamSlot(std::string_view name)
      : raze{std::string{name}}, pose{raze.pipeline("apriltag").pose()} {}
};

void UpdateFleetEstimator(
    std::array<CamSlot, 4>& cams,
    frc::SwerveDrivePoseEstimator<4>& estimator,
    units::radians_per_second_t gyro_rate) {
  if (units::math::abs(gyro_rate) > 4.0_rad_per_s) return;

  pdlib::refresh_all(cams[0].pose, cams[1].pose, cams[2].pose, cams[3].pose);

  for (auto& cam : cams) {
    if (!cam.pose.is_fresh(150_ms)) continue;
    const auto est = cam.pose.value();
    if (!est || static_cast<std::int64_t>(est->sequence) == cam.last_seq) continue;
    cam.last_seq = static_cast<std::int64_t>(est->sequence);

    if (est->tag_count == 0) continue;
    if (est->tag_count == 1 && est->ambiguity > 0.18) continue;

    const double d = std::max(0.5, est->avg_tag_dist_m);
    const double xy = ((est->tag_count >= 2 ? 0.06 : 0.35) * d * d) / est->tag_count;
    const double th = (est->tag_count >= 2) ? (0.12 * d) : 999.0;

    estimator.AddVisionMeasurement(
        pdlib::wpilib::to_pose2d(est->pose),
        pdlib::wpilib::to_timestamp(*est),
        {xy, xy, th});
  }
}`,
            },
            {
              lang: "python",
              label: "Python",
              code: `from dataclasses import dataclass
import pdlib
import pdlib_wpilib
from wpimath.estimator import SwerveDrive4PoseEstimator


@dataclass
class _CamSlot:
    raze: pdlib.Raze
    pose: pdlib.PoseSignal
    last_seq: int = -1


class MultiCamVision:
    def __init__(self, names: tuple[str, ...] = ("raze-fl", "raze-fr", "raze-rl", "raze-rr")) -> None:
        self._cams: list[_CamSlot] = []
        for name in names:
            r = pdlib.Raze(name)
            self._cams.append(_CamSlot(raze=r, pose=r.pipeline("apriltag").pose()))

    def update_estimator(self, estimator: SwerveDrive4PoseEstimator, gyro_rate_rps: float) -> None:
        if abs(gyro_rate_rps) > 4.0:
            return

        pdlib.refresh_all([c.pose for c in self._cams])

        for cam in self._cams:
            if not cam.pose.is_fresh(0.15):
                continue
            est = cam.pose.value
            if est is None or est.sequence == cam.last_seq:
                continue
            cam.last_seq = est.sequence

            if est.tag_count == 0 or (est.tag_count == 1 and est.ambiguity > 0.18):
                continue

            d = max(0.5, est.avg_tag_dist_m)
            xy = ((0.06 if est.tag_count >= 2 else 0.35) * d * d) / est.tag_count
            th = (0.12 * d) if est.tag_count >= 2 else 999.0
            estimator.addVisionMeasurement(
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
          title: "Intake Chase Command (Java, C++20 & Python)",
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
            {
              lang: "cpp",
              label: "C++20",
              code: `#include <frc/controller/PIDController.h>
#include <frc2/command/Command.h>
#include <frc2/command/CommandHelper.h>
#include <pdlib/pdlib.hpp>
#include <algorithm>

class ChaseGamePieceCommand
    : public frc2::CommandHelper<frc2::Command, ChaseGamePieceCommand> {
 public:
  ChaseGamePieceCommand(Drivetrain& drive, pdlib::Raze& intake_raze)
      : m_drive{drive},
        m_txDeg{intake_raze.pipeline("intake-gamepiece").port("piece_tx_deg")},
        m_locked{intake_raze.pipeline("intake-gamepiece").port("piece_locked")} {
    AddRequirements(&m_drive);
  }

  void Execute() override {
    pdlib::refresh_all(m_txDeg, m_locked);
    if (!m_locked.as_bool().value_or(false)) {
      m_drive.DriveRobotRelative(0.0_mps, 0.0_mps, 0.0_rad_per_s);
      return;
    }
    const double omega = std::clamp(
        m_turnPid.Calculate(m_txDeg.as_double().value_or(0.0), 0.0), -3.0, 3.0);
    m_drive.DriveRobotRelative(1.6_mps, 0.0_mps, units::radians_per_second_t{omega});
  }

  void End(bool) override {
    m_drive.DriveRobotRelative(0.0_mps, 0.0_mps, 0.0_rad_per_s);
  }

 private:
  Drivetrain& m_drive;
  pdlib::PortSignal m_txDeg;
  pdlib::PortSignal m_locked;
  frc::PIDController m_turnPid{0.06, 0.0, 0.004};
};`,
            },
            {
              lang: "python",
              label: "Python",
              code: `import commands2
import pdlib
from wpimath.controller import PIDController


class ChaseGamePieceCommand(commands2.Command):
    def __init__(self, drive, intake_raze: pdlib.Raze) -> None:
        super().__init__()
        self._drive = drive
        pipe = intake_raze.pipeline("intake-gamepiece")
        self._tx_deg = pipe.port("piece_tx_deg")
        self._locked = pipe.port("piece_locked")
        self._turn_pid = PIDController(0.06, 0.0, 0.004)
        self.addRequirements(drive)

    def execute(self) -> None:
        pdlib.refresh_all([self._tx_deg, self._locked])
        if not self._locked.as_bool(False):
            self._drive.drive_robot_relative(0.0, 0.0, 0.0)
            return
        raw_omega = self._turn_pid.calculate(self._tx_deg.as_double(0.0), 0.0)
        omega = max(-3.0, min(3.0, raw_omega))
        self._drive.drive_robot_relative(1.6, 0.0, omega)

    def end(self, interrupted: bool) -> None:
        self._drive.drive_robot_relative(0.0, 0.0, 0.0)`,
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
    lead: "Combine fused field pose with profiled holonomic controllers to snap smoothly onto FRC 2026 REBUILT Hubs, Towers, and Outpost stations.",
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
    lead: "Read Raze's integrated 9-axis IMU quaternion, supply bus voltage, power watts, and thermal sensors directly from robot code.",
    keywords: ["imu", "telemetry", "voltage", "thermal", "power", "lemnos.power", "lemnos.thermal", "ImuSignal", "ScalarSignal"],
    sections: [
      {
        id: "imu-telemetry-code",
        heading: "Monitoring IMU Heading, Supply Voltage & Temperature",
        html: `<p>Every Raze streams hardware vitals through Lemnos. Reading <code>lemnos.power</code> and <code>lemnos.thermal</code> in robot code lets you raise pit alerts on Elastic before an intermittent power connection causes a brownout mid-match:</p>`,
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
        html: `<p>PDLib <code>LedRing</code> commands target Lemnos's application layer — so critical hardware fault/boot alerts remain protected while your robot code has full creative control during matches. Always cache the previous LED mode and only call <code>setSolid</code> / <code>setPattern</code> on state transitions so you do not send redundant 50 Hz Orion commands:</p>`,
        code: {
          title: "Match Feedback LEDs (Java, C++20 & Python)",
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
            {
              lang: "python",
              label: "Python",
              code: `ring = front_raze.leds()
if wpilib.DriverStation.isDisabled():
    is_red = wpilib.DriverStation.getAlliance() == wpilib.DriverStation.Alliance.kRed
    ring.set_pattern("breathe", 220 if is_red else 20, 40, 30 if is_red else 230, 0.7)
elif intake.has_game_piece() and vision.has_multi_tag_lock:
    ring.set_solid(0, 255, 80)
elif intake.has_game_piece():
    ring.set_pattern("comet", 255, 160, 0, 1.4)
else:
    ring.set_pattern("larson", 230, 35, 35, 1.0)`,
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
