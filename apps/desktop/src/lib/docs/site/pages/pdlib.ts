import type { DocPage } from "../types";

export const PDLIB_PAGES: DocPage[] = [
  {
    id: "pdlib-install",
    domain: "pdlib",
    title: "Installation & VendorDeps",
    lead: "Install PDLib on WPILib 2027 SystemCore (linuxarm64), 2026 roboRIO (linuxathena), desktop simulation, Python RobotPy, or Rust Cargo.",
    keywords: ["pdlib", "install", "vendordep", "PDLib-2027.json", "PDLib-2026.json", "gradle", "cmake", "pip", "cargo", "systemcore", "roborio"],
    sections: [
      {
        id: "vendordep-urls",
        heading: "WPILib VendorDeps (Java & C++20)",
        html: `
<p>In VS Code WPILib, run <em>Manage Vendor Libraries → Install new libraries (online)</em> using the official JSON URL for your controller target, or drop the file directly into <code>vendordeps/</code>:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Target</th><th>File</th><th>Platforms Included</th><th>Artifacts</th></tr></thead>
    <tbody>
      <tr><td><strong>2027 WPILib SystemCore</strong></td><td><code>vendordeps/PDLib-2027.json</code></td><td><code>linuxarm64</code>, <code>linuxx86-64</code>, <code>osxuniversal</code>, <code>windowsx86-64</code></td><td><code>ca.pd.lib:pdlib-core-java</code>, <code>ca.pd.lib:pdlib-wpilib-java</code>, <code>pdlib-cpp</code>, <code>pdlib-native</code></td></tr>
      <tr><td><strong>2026 roboRIO</strong></td><td><code>vendordeps/PDLib-2026.json</code></td><td><code>linuxathena</code>, <code>linuxx86-64</code>, <code>osxuniversal</code>, <code>windowsx86-64</code></td><td><code>ca.pd.lib:pdlib-core-java</code>, <code>ca.pd.lib:pdlib-wpilib-java</code>, <code>pdlib-cpp</code>, <code>pdlib-native</code></td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "VendorDep JSON, CMake, Python & Rust setup",
          tabs: [
            {
              lang: "json",
              label: "PDLib-2027.json (SystemCore)",
              code: `{
  "fileName": "PDLib-2027.json",
  "name": "PDLib",
  "version": "2027.0.1.0",
  "frcYear": "2027",
  "uuid": "8b7e4c10-2d4f-4a8e-9b1c-70d11b002027",
  "mavenUrls": ["https://maven.prometheusdynamics.ca/releases"],
  "jsonUrl": "https://raw.githubusercontent.com/Prometheus-Dynamics/PDLib/refs/heads/next/vendordeps/PDLib-2027.json",
  "javaDependencies": [
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-core-java", "version": "2027.0.1.0" },
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-wpilib-java", "version": "2027.0.1.0" }
  ],
  "jniDependencies": [
    {
      "groupId": "ca.pd.lib",
      "artifactId": "pdlib-native",
      "version": "2027.0.1.0",
      "isJar": false,
      "skipInvalidPlatforms": true,
      "validPlatforms": ["linuxarm64", "linuxx86-64", "osxuniversal", "windowsx86-64"]
    }
  ],
  "cppDependencies": [
    {
      "groupId": "ca.pd.lib",
      "artifactId": "pdlib-cpp",
      "version": "2027.0.1.0",
      "libName": "pdlib",
      "headerClassifier": "headers",
      "sharedLibrary": true,
      "skipInvalidPlatforms": true,
      "binaryPlatforms": ["linuxarm64", "linuxx86-64", "osxuniversal", "windowsx86-64"]
    }
  ]
}`,
            },
            {
              lang: "json",
              label: "PDLib-2026.json (roboRIO)",
              code: `{
  "fileName": "PDLib-2026.json",
  "name": "PDLib",
  "version": "2026.0.1.0",
  "frcYear": "2026",
  "uuid": "8b7e4c10-2d4f-4a8e-9b1c-70d11b002026",
  "mavenUrls": ["https://maven.prometheusdynamics.ca/releases"],
  "jsonUrl": "https://raw.githubusercontent.com/Prometheus-Dynamics/PDLib/refs/heads/next/vendordeps/PDLib-2026.json",
  "javaDependencies": [
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-core-java", "version": "2026.0.1.0" },
    { "groupId": "ca.pd.lib", "artifactId": "pdlib-wpilib-java", "version": "2026.0.1.0" }
  ],
  "jniDependencies": [
    {
      "groupId": "ca.pd.lib",
      "artifactId": "pdlib-native",
      "version": "2026.0.1.0",
      "isJar": false,
      "skipInvalidPlatforms": true,
      "validPlatforms": ["linuxathena", "linuxx86-64", "osxuniversal", "windowsx86-64"]
    }
  ],
  "cppDependencies": [
    {
      "groupId": "ca.pd.lib",
      "artifactId": "pdlib-cpp",
      "version": "2026.0.1.0",
      "libName": "pdlib",
      "headerClassifier": "headers",
      "sharedLibrary": true,
      "skipInvalidPlatforms": true,
      "binaryPlatforms": ["linuxathena", "linuxx86-64", "osxuniversal", "windowsx86-64"]
    }
  ]
}`,
            },
            {
              lang: "cmake",
              label: "CMake (C++20)",
              code: `cmake_minimum_required(VERSION 3.20)
set(CMAKE_CXX_STANDARD 20)

find_package(PDLib REQUIRED)
target_link_libraries(robot PRIVATE PDLib::pdlib)`,
            },
            {
              lang: "bash",
              label: "Python (RobotPy)",
              code: `# Install core PDLib + optional RobotPy wpimath geometry converters
pip install pdlib pdlib-wpilib`,
            },
            {
              lang: "toml",
              label: "Rust (Cargo.toml)",
              code: `[dependencies]
pdlib = "2027.0"`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib-concepts",
    domain: "pdlib",
    title: "Core Concepts & Signal Semantics",
    lead: "Zero-ceremony target resolution, multiple named pipelines, chainable .refresh(), freshness & deduplication guards, fail-loud *OrThrow() reads, and pure SI + FLU geometry.",
    keywords: ["concepts", "refresh", "hasUpdated", "ageSeconds", "isFresh", "sequence", "orThrow", "flu", "si", "simulation", "useSimulated"],
    sections: [
      {
        id: "design-pillars",
        heading: "Five Core Design Principles",
        html: `
<div class="pd-grid">
  <div class="pd-card"><h4>Zero <code>connect()</code> Ceremony</h4><p>A lazy process-global Orion runtime starts automatically on your first device handle. SystemCore auto-selects <code>/run/orion/orion.sock</code> zero-copy SHM; roboRIO/desktop uses <code>orion+tcp://</code>.</p></div>
  <div class="pd-card"><h4>Connect by Any Identifier</h4><p>Pass a friendly name (<code>"raze-front"</code>, <code>"systemcore"</code>), mDNS host (<code>"raze-front.local"</code>), IP (<code>"10.12.34.11"</code>), board ID, or Lemnos topic (<code>"lemnos.power"</code>). Sessions pool per endpoint.</p></div>
  <div class="pd-card"><h4>First-Class Named Pipelines</h4><p>Bind arbitrary simultaneous pipelines on one board: <code>front.pipeline("reef-loc")</code> and <code>new Pipeline("raze-front", "algae-detector")</code>.</p></div>
  <div class="pd-card"><h4>Chainable <code>.refresh()</code> &amp; Fail-Loud</h4><p>Snapshot any signal inline (<code>sig.refresh().getOrThrow()</code>), deduplicate frames via <code>hasUpdated()</code>, enforce <code>isFresh(0.20)</code>, and catch <code>SignalException</code> on stale/disconnected/mismatched data.</p></div>
  <div class="pd-card"><h4>Pure SI + FLU, Zero Lock-In</h4><p>Core uses meters, radians, seconds, and right-handed FLU with zero WPILib dependencies. Thin geometry helpers (<code>PDGeometry</code>, <code>pdlib::wpilib</code>, <code>pdlib_wpilib</code>) convert pure value types only.</p></div>
</div>`,
        visual: {
          id: "pdlibLifecycle",
          caption: "Figure 16 — Lazy Orion runtime, background lock-free slots, and per-signal .refresh() lifecycle.",
        },
      },
      {
        id: "signal-status-table",
        heading: "SignalStatus Values & Freshness Guards",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Status</th><th>Code</th><th>Meaning</th><th><code>*OrThrow()</code> / <code>require()</code> Behavior</th></tr></thead>
    <tbody>
      <tr><td><code>OK</code></td><td><code>0</code></td><td>Fresh sample within configured stale timeout</td><td>Returns typed value cleanly.</td></tr>
      <tr><td><code>STALE</code></td><td><code>1</code></td><td>Last sample exceeded <code>maxAgeSeconds</code></td><td>Throws <code>SignalException</code> / returns <code>Err(Stale)</code>.</td></tr>
      <tr><td><code>DISCONNECTED</code></td><td><code>2</code></td><td>Orion session to target board dropped</td><td>Throws <code>SignalException</code> / returns <code>Err(Disconnected)</code>.</td></tr>
      <tr><td><code>NOT_AVAILABLE</code></td><td><code>3</code></td><td>No frame received yet or port missing</td><td>Throws <code>SignalException</code> / returns <code>Err(Missing)</code>.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout info">
  <div class="pd-callout-title">Built-In Deterministic Simulation</div>
  Call <code>PDLib.useSimulated()</code> (Java), <code>pdlib::use_simulated()</code> (C++/Rust), or <code>pdlib.use_simulated()</code> (Python) in unit tests or WPILib desktop sim to inject poses, custom port JSON, IMU samples, and scalar readings deterministically with zero hardware attached.
</div>`,
      },
    ],
  },
  {
    id: "pdlib-java",
    domain: "pdlib",
    title: "Java API Reference & Examples",
    lead: "Complete class & method reference for ca.pd.lib.* and ca.pd.lib.wpilib.PDGeometry, plus a full production FRC SwerveDrivePoseEstimator subsystem.",
    keywords: ["java", "ca.pd.lib", "Raze", "Pipeline", "Imu", "LedRing", "Sensor", "PoseSignal", "PortSignal", "ImuSignal", "ScalarSignal", "PDGeometry", "PoseEstimate"],
    sections: [
      {
        id: "java-devices",
        heading: "Device & Configuration Classes (ca.pd.lib)",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Class</th><th>Constructors &amp; Methods</th></tr></thead>
    <tbody>
      <tr><td><code>PDLib</code></td><td><code>configure(defaultAddress, keyPath, staleTimeoutMs)</code>, <code>useSimulated()</code>, <code>useLive()</code>, <code>simInjectPose(...)</code>, <code>simInjectPortJson(...)</code>, <code>simInjectImu(...)</code>, <code>simInjectScalar(...)</code></td></tr>
      <tr><td><code>Raze</code></td><td><code>new Raze(target)</code>, <code>pipeline(name) → Pipeline</code>, <code>robotPose() → PoseSignal</code>, <code>hasTag(id) → boolean</code>, <code>switchPipeline(name)</code>, <code>setMount(x,y,z,qw,qx,qy,qz)</code>, <code>isConnected()</code>, <code>close()</code></td></tr>
      <tr><td><code>Pipeline</code></td><td><code>new Pipeline(target, pipelineName)</code>, <code>pose() → PoseSignal</code>, <code>poseOn(port) → PoseSignal</code>, <code>output(port) → PortSignal</code>, <code>portsJson() → String</code>, <code>setParamJson(key, valueJson)</code>, <code>activate()</code>, <code>close()</code></td></tr>
      <tr><td><code>Imu</code></td><td><code>new Imu(target)</code>, <code>sample() → ImuSignal</code>, <code>zeroYaw()</code>, <code>close()</code></td></tr>
      <tr><td><code>LedRing</code></td><td><code>new LedRing(target)</code>, <code>setSolid(r, g, b)</code>, <code>setBreathe(r, g, b, periodSeconds)</code>, <code>setRainbow(speedHz)</code>, <code>off()</code>, <code>close()</code></td></tr>
      <tr><td><code>Sensor</code></td><td><code>new Sensor(target)</code>, <code>scalar(field) → ScalarSignal</code>, <code>close()</code></td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "java-signals-types",
        heading: "Signals, Value Types & PDGeometry",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Class</th><th>Methods / Public Fields</th></tr></thead>
    <tbody>
      <tr><td><code>PoseSignal</code></td><td><code>refresh()</code>, <code>get()</code>, <code>getOrThrow()</code>, <code>getOrThrow(maxAgeSeconds)</code>, <code>ageSeconds()</code>, <code>ageMs()</code>, <code>isPresent()</code>, <code>isFresh()</code>, <code>isFresh(maxAgeSeconds)</code>, <code>isStale(maxAgeSeconds)</code>, <code>hasUpdated()</code>, <code>sequence()</code>, <code>timestampNs()</code>, <code>timestampSeconds()</code>, <code>status()</code></td></tr>
      <tr><td><code>PortSignal</code></td><td><code>refresh()</code>, <code>asDouble() → OptionalDouble</code>, <code>asDouble(fallback)</code>, <code>asDoubleOrThrow()</code>, <code>asDoubleOrThrow(maxAgeS)</code>, <code>asLongOrThrow()</code>, <code>asBooleanOrThrow()</code>, <code>asJson()</code>, plus all freshness/sequence/status methods</td></tr>
      <tr><td><code>ImuSignal</code></td><td><code>refresh()</code>, <code>get() → ImuSample</code>, <code>getOrThrow()</code>, <code>ageSeconds()</code>, <code>isPresent()</code>, <code>isFresh(maxAgeSeconds)</code>, <code>hasUpdated()</code>, <code>sequence()</code></td></tr>
      <tr><td><code>ScalarSignal</code></td><td><code>refresh()</code>, <code>get() → double</code>, <code>getOrThrow()</code>, <code>ageSeconds()</code>, <code>isPresent()</code>, <code>hasUpdated()</code>, <code>sequence()</code>, <code>timestampNs()</code>, <code>status()</code></td></tr>
      <tr><td><code>PoseEstimate</code></td><td>Fields: <code>pose</code> (<code>Pose3d</code>), <code>timestampNs</code>, <code>ageSeconds</code>, <code>sequence</code>, <code>latencyS</code>, <code>tagCount</code>, <code>avgTagDistM</code>, <code>avgTagArea</code>, <code>ambiguity</code>, <code>status</code> · Methods: <code>timestampSeconds()</code>, <code>isFresh()</code></td></tr>
      <tr><td><code>Pose3d</code></td><td>Fields: <code>x, y, z, qw, qx, qy, qz</code> · <code>Pose3d.fromXyzYaw(x,y,z,yawRad)</code>, <code>yawRad()</code></td></tr>
      <tr><td><code>ImuSample</code></td><td>Fields: <code>qw..qz</code>, <code>rollRad/pitchRad/yawRad</code>, <code>accelX..Z</code>, <code>gyroX..Z</code>, <code>magX..Z</code>, <code>temperatureC</code>, <code>rateHz</code>, <code>ageSeconds</code>, <code>timestampNs</code>, <code>sequence</code>, <code>status</code> · <code>isFresh()</code></td></tr>
      <tr><td><code>PDGeometry</code></td><td><code>ca.pd.lib.wpilib.PDGeometry</code>: <code>toRotation3d(Pose3d)</code>, <code>toPose3d(Pose3d)</code>, <code>toPose2d(Pose3d)</code></td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "java-frc-example",
        heading: "Complete FRC Java VisionSubsystem Example",
        html: `<p>Real working WPILib example combining AprilTag pose fusion into <code>SwerveDrivePoseEstimator</code>, custom <code>algae-detector</code> port signals, SystemCore IMU, and Raze LED ring feedback:</p>`,
        code: {
          title: "RobotVisionExample.java (ca.pd.lib + ca.pd.lib.wpilib.PDGeometry)",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `package frc.robot;

import ca.pd.lib.Imu;
import ca.pd.lib.ImuSignal;
import ca.pd.lib.LedRing;
import ca.pd.lib.Pipeline;
import ca.pd.lib.PortSignal;
import ca.pd.lib.PoseEstimate;
import ca.pd.lib.PoseSignal;
import ca.pd.lib.Raze;
import ca.pd.lib.SignalException;
import ca.pd.lib.wpilib.PDGeometry;
import edu.wpi.first.math.VecBuilder;
import edu.wpi.first.math.estimator.SwerveDrivePoseEstimator;

public final class RobotVisionExample implements AutoCloseable {
    private final Raze frontCam = new Raze("raze-front");
    private final Pipeline reefLoc = frontCam.pipeline("reef-loc");
    private final Pipeline algaeDetector = new Pipeline("raze-front", "algae-detector");
    private final Imu systemCoreImu = new Imu("systemcore");
    private final LedRing statusRing = new LedRing("raze-front");

    private final PoseSignal reefPose = reefLoc.pose();
    private final PortSignal algaeX = algaeDetector.output("algae_x");
    private final PortSignal algaeSeen = algaeDetector.output("algae_seen");
    private final ImuSignal imuSample = systemCoreImu.sample();

    /** Call from your drivetrain subsystem's periodic() loop (50-250 Hz). */
    public void updateVision(SwerveDrivePoseEstimator poseEstimator) {
        // 1. Localization pipeline -> feed WPILib SwerveDrivePoseEstimator directly:
        if (reefPose.refresh().hasUpdated() && reefPose.isFresh(0.20)) {
            PoseEstimate est = reefPose.getOrThrow();
            if (est.tagCount >= 1 && est.ambiguity < 0.15) {
                double xyStd = est.tagCount >= 2 ? 0.35 : 0.90;
                poseEstimator.addVisionMeasurement(
                    PDGeometry.toPose2d(est.pose),
                    est.timestampSeconds(),
                    VecBuilder.fill(xyStd, xyStd, Math.toRadians(15.0))
                );
                statusRing.setSolid(16, 185, 129);
            }
        }

        // 2. Custom Daedalus pipeline ("algae-detector") -> chainable .refresh() + fail-loud reads:
        if (algaeX.refresh().hasUpdated() && algaeSeen.refresh().isFresh(0.15)) {
            try {
                if (algaeSeen.asBooleanOrThrow()) {
                    double targetX = algaeX.asDoubleOrThrow();
                    double ageMs = algaeX.ageMs();
                    alignIntake(targetX, ageMs);
                }
            } catch (SignalException ex) {
                stopIntakeAlignment();
            }
        }
    }

    public double robotYawRad() {
        return imuSample.refresh().getOrThrow().yawRad;
    }

    private void alignIntake(double targetX, double ageMs) {}
    private void stopIntakeAlignment() {}

    @Override
    public void close() {
        statusRing.close();
        algaeDetector.close();
        reefLoc.close();
        frontCam.close();
        systemCoreImu.close();
    }
}`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib-cpp",
    domain: "pdlib",
    title: "C++20 API Reference & Examples",
    lead: "Complete <pdlib/pdlib.hpp> and <pdlib/wpilib_geom.hpp> class & method reference plus C++20 SwerveDrivePoseEstimator integration.",
    keywords: ["cpp", "c++20", "pdlib.hpp", "wpilib_geom.hpp", "pdlib::wpilib", "Raze", "Pipeline", "PoseSignal", "PortSignal", "cmake"],
    sections: [
      {
        id: "cpp-api-table",
        heading: "Headers, Classes & Methods (<pdlib/pdlib.hpp>)",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Type / Header</th><th>Key Methods &amp; Members</th></tr></thead>
    <tbody>
      <tr><td><code>pdlib::Raze</code></td><td><code>Raze(std::string_view target)</code>, <code>pipeline(name) → Pipeline</code>, <code>robot_pose() → PoseEstimate</code>, <code>april_tags()</code>, <code>has_tag(id)</code>, <code>switch_pipeline(name)</code>, <code>set_mount(Transform3d)</code>, <code>is_connected()</code>, <code>wait_connected(timeout_ms)</code></td></tr>
      <tr><td><code>pdlib::Pipeline</code></td><td><code>Pipeline(target, name)</code>, <code>Pose()</code> / <code>pose()</code>, <code>PoseOn(port)</code>, <code>Output(port)</code>, <code>april_tags()</code>, <code>output_f64_vec(port)</code>, <code>ports_json()</code>, <code>set_param_json(key, json)</code>, <code>activate()</code></td></tr>
      <tr><td><code>pdlib::PoseSignal</code></td><td><code>Refresh()</code> / <code>refresh()</code>, <code>Get()</code>, <code>GetOrThrow(max_age_s = -1)</code>, <code>AgeSeconds()</code>, <code>IsPresent()</code>, <code>IsFresh(max_age_s)</code>, <code>HasUpdated()</code>, <code>Sequence()</code></td></tr>
      <tr><td><code>pdlib::PortSignal</code></td><td><code>Refresh()</code>, <code>AsDoubleOrThrow()</code>, <code>AsBoolOrThrow()</code>, <code>AsLongOrThrow()</code>, <code>AsJson()</code>, <code>AgeSeconds()</code>, <code>IsFresh(max_age_s)</code>, <code>HasUpdated()</code></td></tr>
      <tr><td><code>pdlib::Imu</code> / <code>ImuSignal</code></td><td><code>Imu(target)</code>, <code>Sample() → ImuSignal</code>, <code>ZeroYaw()</code> · <code>Refresh()</code>, <code>GetOrThrow()</code>, <code>yaw_rad</code>, <code>roll_rad</code>, <code>pitch_rad</code>, <code>rate_hz</code></td></tr>
      <tr><td><code>pdlib::LedRing</code> / <code>Sensor</code></td><td><code>LedRing(target)</code> (<code>SetSolid</code>, <code>SetBreathe</code>, <code>SetRainbow</code>, <code>Off</code>) · <code>Sensor(target)</code> (<code>Scalar(field)</code>)</td></tr>
      <tr><td><code>&lt;pdlib/wpilib_geom.hpp&gt;</code></td><td><code>pdlib::wpilib::to_rotation3d(q)</code>, <code>to_pose3d(p)</code>, <code>to_pose2d(p)</code>, <code>to_transform3d(t)</code>, <code>to_timestamp(est)</code></td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "cpp-frc-example",
        heading: "Complete FRC C++20 VisionSubsystem Example",
        html: `<p>Include <code>&lt;pdlib/pdlib.hpp&gt;</code> and <code>&lt;pdlib/wpilib_geom.hpp&gt;</code> to pass converted poses directly to <code>frc::SwerveDrivePoseEstimator</code>:</p>`,
        code: {
          title: "RobotVisionExample.hpp (C++20 + WPILib)",
          tabs: [
            {
              lang: "cpp",
              label: "C++20",
              code: `#include <pdlib/pdlib.hpp>
#include <pdlib/wpilib_geom.hpp>
#include <frc/estimator/SwerveDrivePoseEstimator.h>
#include <wpi/array.h>

class RobotVisionExample {
public:
    RobotVisionExample() = default;

    template <size_t NumModules>
    void UpdateVision(frc::SwerveDrivePoseEstimator<NumModules> &poseEstimator) {
        if (m_reefPose.Refresh().HasUpdated() && m_reefPose.IsFresh(0.20)) {
            pdlib::PoseEstimate est = m_reefPose.GetOrThrow();
            if (est.tag_count >= 1 && est.ambiguity < 0.15) {
                double xyStd = est.tag_count >= 2 ? 0.35 : 0.90;
                poseEstimator.AddVisionMeasurement(
                    pdlib::wpilib::to_pose2d(est.pose),
                    pdlib::wpilib::to_timestamp(est),
                    wpi::array<double, 3>{xyStd, xyStd, 0.26}
                );
            }
        }

        if (m_algaeX.Refresh().HasUpdated() && m_algaeSeen.Refresh().IsFresh(0.15)) {
            try {
                if (m_algaeSeen.AsBoolOrThrow()) {
                    double targetX = m_algaeX.AsDoubleOrThrow();
                    double ageS = m_algaeX.AgeSeconds();
                    AlignIntake(targetX, ageS);
                }
            } catch (const pdlib::SignalException &) {
                StopIntakeAlignment();
            }
        }
    }

    [[nodiscard]] double RobotYawRad() {
        return m_imuSample.Refresh().GetOrThrow().yaw_rad;
    }

private:
    void AlignIntake(double /*targetX*/, double /*ageS*/) {}
    void StopIntakeAlignment() {}

    pdlib::Raze m_frontCam{"raze-front"};
    pdlib::Pipeline m_reefLoc{m_frontCam.pipeline("reef-loc")};
    pdlib::Pipeline m_algaeDetector{"raze-front", "algae-detector"};
    pdlib::Imu m_imu{"systemcore"};

    pdlib::PoseSignal m_reefPose{m_reefLoc.Pose()};
    pdlib::PortSignal m_algaeX{m_algaeDetector.Output("algae_x")};
    pdlib::PortSignal m_algaeSeen{m_algaeDetector.Output("algae_seen")};
    pdlib::ImuSignal m_imuSample{m_imu.Sample()};
};`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib-python",
    domain: "pdlib",
    title: "Python (RobotPy) API Reference & Examples",
    lead: "Complete pdlib and pdlib_wpilib Python bindings reference plus RobotPy SwerveDrive4PoseEstimator integration.",
    keywords: ["python", "robotpy", "pdlib", "pdlib_wpilib", "to_pose2d", "require", "as_float", "as_bool"],
    sections: [
      {
        id: "python-api-table",
        heading: "Modules, Classes & Methods (pdlib & pdlib_wpilib)",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symbol</th><th>Methods &amp; Attributes</th></tr></thead>
    <tbody>
      <tr><td><code>pdlib.Raze(target)</code></td><td><code>pipeline(name) → Pipeline</code>, <code>robot_pose()</code>, <code>has_tag(id)</code>, <code>switch_pipeline(name)</code>, <code>is_connected()</code></td></tr>
      <tr><td><code>pdlib.Pipeline(target, name)</code></td><td><code>pose() → PoseSignal</code>, <code>pose_on(port)</code>, <code>output(port) → PortSignal</code>, <code>ports_json()</code>, <code>set_param_json(k, v)</code>, <code>activate()</code></td></tr>
      <tr><td><code>pdlib.PoseSignal</code></td><td><code>refresh()</code>, <code>require(max_age_s=None) → PoseEstimate</code>, <code>get()</code>, <code>has_updated()</code>, <code>is_fresh(max_age_s)</code>, <code>age_seconds()</code>, <code>age_ms()</code>, <code>sequence()</code></td></tr>
      <tr><td><code>pdlib.PortSignal</code></td><td><code>refresh()</code>, <code>as_float(strict=False)</code>, <code>as_bool(strict=False)</code>, <code>as_int(strict=False)</code>, <code>as_json()</code>, <code>has_updated()</code>, <code>is_fresh(max_age_s)</code>, <code>age_ms()</code></td></tr>
      <tr><td><code>pdlib.Imu</code> / <code>LedRing</code> / <code>Sensor</code></td><td><code>Imu(target).sample()</code> (<code>ImuSignal</code>), <code>LedRing(target)</code> (<code>set_solid</code>, <code>set_breathe</code>, <code>set_rainbow</code>, <code>off</code>), <code>Sensor(target).scalar(field)</code></td></tr>
      <tr><td><code>pdlib_wpilib</code></td><td><code>to_pose2d(p)</code>, <code>to_pose3d(p)</code>, <code>to_rotation3d(p)</code> (pure <code>wpimath.geometry</code> converters)</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "python-frc-example",
        heading: "Complete RobotPy Vision Example",
        html: `<p>Drop directly into any RobotPy <code>TimedRobot</code> or drivetrain subsystem <code>periodic()</code>:</p>`,
        code: {
          title: "robot_vision_example.py (pdlib + pdlib_wpilib)",
          tabs: [
            {
              lang: "python",
              label: "Python",
              code: `from __future__ import annotations
import math
from typing import Any
import pdlib
import pdlib_wpilib


class RobotVisionExample:
    def __init__(self) -> None:
        self.front_cam = pdlib.Raze("raze-front")
        self.reef_loc = self.front_cam.pipeline("reef-loc")
        self.algae_detector = pdlib.Pipeline("raze-front", "algae-detector")
        self.imu = pdlib.Imu("systemcore")

        self.reef_pose = self.reef_loc.pose()
        self.algae_x = self.algae_detector.output("algae_x")
        self.algae_seen = self.algae_detector.output("algae_seen")
        self.imu_sample = self.imu.sample()

    def update_vision(self, pose_estimator: Any) -> None:
        if self.reef_pose.refresh().has_updated() and self.reef_pose.is_fresh(0.20):
            est = self.reef_pose.require()
            if est.tag_count >= 1 and est.ambiguity < 0.15:
                xy_std = 0.35 if est.tag_count >= 2 else 0.90
                pose_estimator.addVisionMeasurement(
                    pdlib_wpilib.to_pose2d(est.pose),
                    est.timestamp_s,
                    (xy_std, xy_std, math.radians(15.0)),
                )

        if self.algae_x.refresh().has_updated() and self.algae_seen.refresh().is_fresh(0.15):
            try:
                if self.algae_seen.as_bool(strict=True):
                    target_x = self.algae_x.as_float(strict=True)
                    age_ms = self.algae_x.age_ms()
                    assert target_x is not None
                    self._align_intake(target_x, age_ms)
            except pdlib.SignalError:
                self._stop_intake_alignment()

    def robot_yaw_rad(self) -> float:
        return self.imu_sample.refresh().require().yaw_rad

    def _align_intake(self, target_x: float, age_ms: float) -> None:
        _ = (target_x, age_ms)

    def _stop_intake_alignment(self) -> None:
        pass`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib-rust-c",
    domain: "pdlib",
    title: "Rust & C11 API Reference",
    lead: "Pure Rust pdlib crate (zero-dependency core powering all language bindings) and the flat, versioned C11 ABI in pdlib.h.",
    keywords: ["rust", "c11", "pdlib.h", "abi", "Signal", "refresh_all", "Raze", "Pipeline", "LedPattern", "use_simulated"],
    sections: [
      {
        id: "rust-and-c-overview",
        heading: "Rust Crate Exports & C11 ABI",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Layer</th><th>Primary Exports</th></tr></thead>
    <tbody>
      <tr><td><strong>Rust <code>pdlib</code> Crate</strong></td><td><code>Raze</code>, <code>Pipeline</code>, <code>Imu</code>, <code>LedRing</code>, <code>Sensor</code>, <code>VisionCamera</code>, <code>Signal</code>, <code>Signal::refresh_all(&amp;[...])</code>, <code>Pose3d</code>, <code>PoseEstimate</code>, <code>ImuSample</code>, <code>LedPattern</code>, <code>Color</code>, <code>SignalError</code>, <code>use_simulated()</code></td></tr>
      <tr><td><strong>C11 <code>&lt;pdlib.h&gt;</code> ABI</strong></td><td>Flat versioned opaque handles (<code>PdRaze*</code>, <code>PdPipeline*</code>, <code>PdImu*</code>, <code>PdLedRing*</code>, <code>PdSensor*</code>) in <code>libpdlib.so</code> with zero-allocation struct fills (<code>pdlib_pipeline_pose</code>, <code>pdlib_pipeline_output_json</code>, <code>pdlib_imu_sample</code>, <code>pdlib_led_set</code>).</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Rust quickstart & batched refresh_all() for 200+ Hz loops",
          tabs: [
            {
              lang: "rust",
              label: "Rust",
              code: `use pdlib::{Color, Imu, LedPattern, LedRing, Pipeline, Raze, Sensor, Signal};
use std::time::Duration;

fn run_vision_tick() {
    let front = Raze::new("raze-front");
    let reef = front.pipeline("reef-loc");
    let algae = Pipeline::new("10.12.34.11", "algae-detector");
    let imu = Imu::new("systemcore");
    let led = LedRing::new("raze-front");
    let power = Sensor::new("lemnos.power");

    let reef_pose = reef.pose();
    let algae_x = algae.output("centroid_x");
    let imu_sig = imu.sample();
    let bus_v = power.scalar("bus_voltage");

    // Batch-refresh multiple signals in one call for 200+ Hz loops:
    Signal::refresh_all(&[&reef_pose, &algae_x, &imu_sig, &bus_v]);

    if let Ok(est) = reef_pose.require() {
        if reef_pose.has_updated() && reef_pose.is_fresh_within(Duration::from_millis(200)) {
            println!("reef=({:.2}, {:.2}) tags={}", est.pose.x(), est.pose.y(), est.tag_count);
            let _ = led.set(LedPattern::Solid(Color::GREEN));
        }
    }
    if let Ok(cx) = algae_x.require_f64() {
        println!("algae_x={cx:.1} age={:.3}s", algae_x.age_seconds());
    }
}`,
            },
            {
              lang: "c",
              label: "C11 (pdlib.h)",
              code: `#include <pdlib.h>
#include <stdio.h>

void poll_raze(void) {
    PdRaze *front = pdlib_raze_new("raze-front");
    PdPipeline *reef = pdlib_raze_pipeline(front, "reef-loc");

    PdPoseEstimate est;
    if (pdlib_pipeline_pose(reef, &est) == 0 && est.status == PDLIB_STATUS_OK) {
        printf("pose=(%.2f, %.2f) tags=%d\n", est.x, est.y, est.tag_count);
    }

    pdlib_pipeline_free(reef);
    pdlib_raze_free(front);
}`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "pdlib-multi-camera",
    domain: "pdlib",
    title: "Multi-Camera & Mixed-Fleet Localization Cookbook",
    lead: "Fuse 2–4 Raze cameras, SystemCore IMU, PhotonVision, and Limelight with dynamic distance-scaled standard deviations, ambiguity gating, and off-field filtering.",
    keywords: ["multi-camera", "cookbook", "swervedriveposeestimator", "std devs", "ambiguity", "off-field", "photonvision", "limelight"],
    sections: [
      {
        id: "rejection-gates",
        heading: "4-Gate Competition Pose Filter",
        html: `
<ol class="pd-steps">
  <li><strong>Fresh &amp; Deduplicated:</strong> Require <code>sig.refresh().hasUpdated() &amp;&amp; sig.isFresh(0.20)</code> so duplicate frames never over-weight the Kalman filter.</li>
  <li><strong>Spin-Rate Guard:</strong> Skip vision updates while robot yaw rate exceeds <code>360 deg/s</code> to prevent timestamp-skew artifacts.</li>
  <li><strong>Ambiguity &amp; Bounds Gate:</strong> Reject single-tag poses with <code>ambiguity &gt; 0.20</code> or <code>avgTagDistM &gt; 4.0</code>, and drop any pose outside field bounds or floating (<code>|z| &gt; 0.6 m</code>).</li>
  <li><strong>Distance-Scaled Standard Deviations:</strong> Scale XY std dev quadratically with distance divided by <code>tagCount</code>; trust multi-tag heading (<code>~10–15°</code>) while letting your gyro own heading on single-tag frames (<code>9999.0</code>).</li>
</ol>`,
        code: {
          title: "Multi-camera loop fusing 2–4 Raze cameras into SwerveDrivePoseEstimator",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `import ca.pd.lib.*;
import ca.pd.lib.wpilib.PDGeometry;
import edu.wpi.first.math.VecBuilder;
import edu.wpi.first.math.estimator.SwerveDrivePoseEstimator;
import java.util.List;

public final class MultiCamLocalization {
    private final List<PoseSignal> cameras;

    public MultiCamLocalization(String... boardNames) {
        this.cameras = java.util.Arrays.stream(boardNames)
            .map(name -> new Raze(name).pipeline("reef-loc").pose())
            .toList();
    }

    public void update(SwerveDrivePoseEstimator estimator, double gyroRateDps) {
        if (Math.abs(gyroRateDps) > 360.0) return;

        for (PoseSignal sig : cameras) {
            if (!sig.refresh().hasUpdated() || !sig.isFresh(0.20)) continue;
            PoseEstimate est = sig.getOrThrow();
            if (est.tagCount == 0) continue;
            if (est.tagCount == 1 && (est.ambiguity > 0.20 || est.avgTagDistM > 4.0)) continue;

            Pose3d p = est.pose;
            if (p.x < -0.5 || p.x > 18.0 || p.y < -0.5 || p.y > 8.8 || Math.abs(p.z) > 0.6) continue;

            double d = est.avgTagDistM;
            double xyStd = (est.tagCount >= 2 ? 0.05 : 0.12) * (d * d) / est.tagCount;
            double thetaStd = est.tagCount >= 2 ? Math.toRadians(12.0) : 9999.0;

            estimator.addVisionMeasurement(
                PDGeometry.toPose2d(p),
                est.timestampSeconds(),
                VecBuilder.fill(xyStd, xyStd, thetaStd)
            );
        }
    }
}`,
            },
            {
              lang: "cpp",
              label: "C++20",
              code: `#include <pdlib/pdlib.hpp>
#include <pdlib/wpilib_geom.hpp>
#include <frc/estimator/SwerveDrivePoseEstimator.h>
#include <cmath>
#include <vector>

void UpdateMultiCam(std::vector<pdlib::PoseSignal>& cams,
                    frc::SwerveDrivePoseEstimator<4>& est,
                    double gyroRateDps) {
    if (std::abs(gyroRateDps) > 360.0) return;
    for (auto& sig : cams) {
        if (!sig.Refresh().HasUpdated() || !sig.IsFresh(0.20)) continue;
        auto sample = sig.GetOrThrow();
        if (sample.tag_count == 0) continue;
        if (sample.tag_count == 1 && (sample.ambiguity > 0.20 || sample.avg_tag_dist_m > 4.0)) continue;
        const auto& p = sample.pose;
        if (p.x() < -0.5 || p.x() > 18.0 || std::abs(p.z()) > 0.6) continue;

        double d = sample.avg_tag_dist_m;
        double xyStd = (sample.tag_count >= 2 ? 0.05 : 0.12) * (d * d) / sample.tag_count;
        double thStd = sample.tag_count >= 2 ? 0.21 : 9999.0;
        est.AddVisionMeasurement(
            pdlib::wpilib::to_pose2d(p),
            pdlib::wpilib::to_timestamp(sample),
            {xyStd, xyStd, thStd}
        );
    }
}`,
            },
            {
              lang: "python",
              label: "Python",
              code: `import math
import pdlib
import pdlib_wpilib

def update_multi_cam(signals: list[pdlib.PoseSignal], estimator, gyro_rate_dps: float) -> None:
    if abs(gyro_rate_dps) > 360.0:
        return
    for sig in signals:
        if not sig.refresh().has_updated() or not sig.is_fresh(0.20):
            continue
        est = sig.require()
        if est.tag_count == 0:
            continue
        if est.tag_count == 1 and (est.ambiguity > 0.20 or est.avg_tag_dist_m > 4.0):
            continue
        p = est.pose
        if not (-0.5 <= p.x <= 18.0 and -0.5 <= p.y <= 8.8 and abs(p.z) <= 0.6):
            continue
        d = est.avg_tag_dist_m
        xy_std = (0.05 if est.tag_count >= 2 else 0.12) * (d * d) / est.tag_count
        th_std = math.radians(12.0) if est.tag_count >= 2 else 9999.0
        estimator.addVisionMeasurement(pdlib_wpilib.to_pose2d(p), est.timestamp_s, (xy_std, xy_std, th_std))`,
            },
            {
              lang: "rust",
              label: "Rust",
              code: `use pdlib::{Pose2d, PoseEstimate, Signal};
use std::time::Duration;

pub fn fuse_cameras(
    cams: &[Signal<PoseEstimate>],
    gyro_dps: f64,
    mut apply: impl FnMut(Pose2d, f64, [f64; 3]),
) {
    if gyro_dps.abs() > 360.0 { return; }
    for sig in cams {
        if !sig.refresh().has_updated() || !sig.is_fresh_within(Duration::from_millis(200)) {
            continue;
        }
        let Ok(est) = sig.require() else { continue };
        if est.tag_count == 0 || (est.tag_count == 1 && (est.ambiguity > 0.20 || est.avg_tag_dist_m > 4.0)) {
            continue;
        }
        let d = est.avg_tag_dist_m;
        let xy = if est.tag_count >= 2 { 0.05 } else { 0.12 } * (d * d) / f64::from(est.tag_count);
        let th = if est.tag_count >= 2 { 0.21 } else { 9999.0 };
        apply(est.pose.to_pose2d(), est.timestamp_ns as f64 * 1e-9, [xy, xy, th]);
    }
}`,
            },
          ],
        },
      },
    ],
  },
];
