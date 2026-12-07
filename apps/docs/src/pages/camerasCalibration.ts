import type { DocPage } from "../types";

export const CAMERAS_CALIBRATION_PAGES: DocPage[] = [
  {
    id: "cameras",
    group: "Camera Setup & Calibration",
    title: "Camera Controls, Exposure, Gain & USB Stereo",
    lead: "Tune the OV9782 global-shutter CSI sensor for zero motion blur, hot-plug USB UVC and side-by-side stereo cameras, and capture MCAP recordings.",
    keywords: ["cameras", "ov9782", "exposure", "gain", "isp", "global shutter", "uvc", "usb stereo", "styx-record", "mcap"],
    sections: [
      {
        id: "global-shutter-tuning",
        heading: "Tuning OV9782 Exposure & Gain for Moving Robots",
        html: `
<p>Open <strong>Board → Cameras</strong> to tune Styx capture parameters live. The single most common cause of AprilTag dropouts during matches is <strong>auto-exposure</strong> choosing long shutter times (10–25 ms) under gym lighting, smearing tag corners whenever the robot rotates.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Control</th><th>AprilTag / Localization</th><th>Driver / Game-Piece View</th></tr></thead>
    <tbody>
      <tr><td><strong>Auto-Exposure (3A)</strong></td><td><strong>OFF (Manual)</strong></td><td>ON (or bounded auto)</td></tr>
      <tr><td><strong>Exposure (µs)</strong></td><td><code>600 – 2000 µs</code> (keep dark enough to freeze spin!)</td><td><code>4000 – 12000 µs</code></td></tr>
      <tr><td><strong>Analog Gain</strong></td><td><code>3.0 – 10.0 dB</code> (lift brightness without motion blur)</td><td><code>1.0 – 4.0 dB</code></td></tr>
      <tr><td><strong>Resolution / FPS</strong></td><td><code>1280×800 @ 60–120 FPS</code></td><td><code>640×480 @ 30 FPS</code></td></tr>
      <tr><td><strong>White Balance</strong></td><td>Manual / Fixed (irrelevant for luma tags)</td><td>Auto or Venue Preset</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout ok">
  <div class="pd-callout-title">Pit Lighting Rule of Thumb</div>
  Spin the robot chassis by hand in front of an AprilTag while watching the raw feed. If black tag edges stay razor-sharp with zero gray smearing, your shutter exposure is fast enough for competition teleop.
</div>`,
      },
      {
        id: "usb-cameras-and-mcap",
        heading: "Hot-Plug USB UVC, Side-by-Side Stereo & MCAP Capture",
        html: `
<ul>
  <li><strong>Hot-Plug USB Cameras:</strong> Plug any UVC monocular camera (e.g. OV9281 / Arducam USB) or synchronized side-by-side stereo camera (e.g. <code>2560×720</code> / <code>2560×800</code>) into Raze's USB host port. Styx enumerates it automatically with no reboot.</li>
  <li><strong>Side-by-Side Stereo Mode:</strong> Select the full double-width mode in <em>Cameras</em>, then split it in Pipelines via <code>eidos:stereo.split_sbs</code> (see <a href="#nodes-stereo-slam" data-nav-page="nodes-stereo-slam">Stereo Depth &amp; 3D Reconstruction</a>).</li>
  <li><strong>Recording Match Clips (<code>styx-record</code> / MCAP):</strong> Record synchronized camera frames, IMU quaternions, and detections to <code>.mcap</code> files so programmers can replay real match footage offline to tune thresholds and fusion weights.</li>
</ul>`,
        code: {
          title: "Capture a 30-second synchronized MCAP replay clip on Raze",
          tabs: [
            {
              lang: "bash",
              label: "Board Terminal",
              code: `# Record primary CSI camera + IMU + AprilTag outputs to /data/recordings/
styx-record --duration 30s --topics styx.source,lemnos.imu,detections \\
  --out /data/recordings/practice-match-04.mcap`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "calibration",
    group: "Camera Setup & Calibration",
    title: "Intrinsic Camera Calibration",
    lead: "Measure focal length, principal point, and radial/tangential lens distortion in Atlas Calibration Studio for sub-centimeter 6-DOF AprilTag accuracy.",
    keywords: ["calibration", "intrinsics", "charuco", "checkerboard", "reprojection", "rms", "distortion", "json"],
    sections: [
      {
        id: "coverage-strategy",
        heading: "Coverage, Angles & RMS Error Targets",
        html: `
<p>Every wide-angle robotics lens exhibits radial barrel distortion that bends straight lines near the image edges. Without an accurate intrinsic calibration for the <strong>exact resolution</strong> your pipeline runs, distant AprilTags will report skewed ranges and noisy angles.</p>`,
        visual: {
          id: "calibrationCoverage",
          caption: "Figure 5 — Target corner/angle coverage map and reprojection RMS error quality thresholds.",
        },
      },
      {
        id: "calibration-procedure",
        heading: "Step-by-Step Calibration in Atlas",
        html: `
<ol class="pd-steps">
  <li><strong>Print a flat target:</strong> Open <strong>Board → Calibration</strong>, select <em>ChArUco</em> (recommended — tolerates partial occlusion at frame edges) or <em>Checkerboard</em>, click <strong>Print Target</strong> at 100% scale (no "Fit to Page"!), and glue it flat onto rigid aluminum or foam board.</li>
  <li><strong>Verify square size:</strong> Measure a printed square with calipers and enter the exact millimeter dimension in Atlas.</li>
  <li><strong>Lock lens focus &amp; exposure:</strong> Tighten the M12 lens locking ring and set crisp manual exposure before capturing frame 1.</li>
  <li><strong>Capture 15–25 diverse views:</strong>
    <ul>
      <li>Fill all 4 corners and edges of the frame (this is what constrains <code>k1</code> / <code>k2</code> barrel distortion).</li>
      <li>Tilt the board ±20° to ±40° in pitch, yaw, and roll — never hold it strictly parallel to the lens on every shot.</li>
      <li>Include both close (0.4 m) and mid-range (1.5 m) captures.</li>
    </ul>
  </li>
  <li><strong>Solve &amp; inspect RMS:</strong> Click <strong>Solve Intrinsics</strong>. Confirm reprojection RMS is <strong>&lt; 0.5 px</strong> (ideally &lt; 0.35 px). If &gt; 1.0 px, drop blurry outlier shots and recapture.</li>
  <li><strong>Save &amp; back up:</strong> Click <strong>Save to Board</strong> (stored per camera + resolution under <code>/data</code>) and optionally click <strong>Export JSON</strong> to archive in your robot Git repo.</li>
</ol>`,
      },
    ],
  },
  {
    id: "mounting-extrinsics",
    group: "Camera Setup & Calibration",
    title: "Extrinsic Mounting & 3D Coordinate Frames",
    lead: "Master the WPILib FLU coordinate frame, configure camera-to-robot transforms in Atlas, and validate alignment across Field, Robot, and Tag Space.",
    keywords: ["extrinsics", "mount", "flu", "coordinate", "roll", "pitch", "yaw", "field space", "robot space", "tag space", "mount solve"],
    sections: [
      {
        id: "flu-convention",
        heading: "WPILib FLU Axes & Right-Hand Rotation Rule",
        html: `
<p>Prometheus Dynamics uses the exact WPILib / FRC <strong>FLU (Forward-Left-Up)</strong> right-handed coordinate frame everywhere — CAD, Atlas 3D, HeliOS, and PDLib:</p>
<ul>
  <li><strong>+X Forward:</strong> Toward the robot's front intake/bumper.</li>
  <li><strong>+Y Left:</strong> Toward the robot's left side when looking forward.</li>
  <li><strong>+Z Up:</strong> Vertically upward from the carpet plane (<code>z = 0</code>).</li>
  <li><strong>+Roll:</strong> Right side tilts down (right-hand thumb along +X).</li>
  <li><strong>+Pitch:</strong> Camera nose tilts <strong>downward</strong> (right-hand thumb along +Y). A camera pitched 20° <em>upward</em> toward high field tags has <code>pitch = -20°</code>!</li>
  <li><strong>+Yaw:</strong> Rotates counter-clockwise / to the <strong>left</strong> (right-hand thumb along +Z). A rear-facing camera has <code>yaw = 180°</code>.</li>
</ul>`,
        visual: {
          id: "fluCoordinates",
          caption: "Figure 6 — WPILib FLU chassis frame, camera mount extrinsic vector, and Tag → Robot → Field transform chain.",
        },
      },
      {
        id: "verifying-in-3d-spaces",
        heading: "Validating Mounts with 1-Click Mount Solve & 3D Spaces",
        html: `
<ol class="pd-steps">
  <li><strong>Enter CAD values first:</strong> Open <strong>Board → Localization</strong> (or <em>Calibration → Mount</em>) and type your CAD <code>(tx, ty, tz, roll, pitch, yaw)</code> from robot center on the floor to the camera optical center.</li>
  <li><strong>Check Robot Space:</strong> Hold an AprilTag 1.0 m directly in front of the robot bumper. In <em>Robot Space</em>, the tag should render 1.0 m straight ahead at the true floor height with its face parallel to the bumper.</li>
  <li><strong>Use 1-Click Mount Solve:</strong> Place your robot at a known measured spot facing a known field tag and click <strong>Sync Mount</strong> — Atlas computes the exact 6-DOF extrinsic residual to eliminate bracket bend or lens tilt error.</li>
  <li><strong>Audit in Tag Space &amp; Field Space:</strong> Use <em>Tag Space</em> to verify single-tag PnP stability with the ground locked cleanly at <code>y = 0</code>, then switch to <em>Field Space</em> and drive your robot around multiple tags to verify seamless multi-camera overlap.</li>
</ol>`,
      },
    ],
  },
];
