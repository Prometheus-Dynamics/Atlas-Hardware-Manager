import type { DocPage } from "../types";

export const NODE_PAGES: DocPage[] = [
  {
    id: "nodes-execution",
    section: "nodes",
    title: "Daedalus Graph Execution & Zero-Alloc Design",
    lead: "How Daedalus schedules directed acyclic vision graphs in steady-state zero-allocation memory with deterministic latency.",
    keywords: ["daedalus", "eidos", "graph", "dag", "zero alloc", "ports", "types", "latency", "hot deploy", "scheduler"],
    sections: [
      {
        id: "dag-runtime",
        heading: "Execution Model & Typed Port Contracts",
        html: `
<p>Every vision pipeline on HeliOS runs inside <code>daedalusd</code> as a compiled Directed Acyclic Graph (DAG) composed of built-in <strong>Eidos</strong>, <strong>Styx</strong>, <strong>Lemnos</strong>, and <strong>HeliOS</strong> nodes:</p>
<ul>
  <li><strong>Zero Steady-State Allocations:</strong> Frame buffers, binary masks, and scratch arenas are pre-allocated once on graph activation and recycled across frames, keeping tail latency tight at 60–120 FPS.</li>
  <li><strong>Strong Port Typing:</strong> Wires connect matching port types (<code>Frame</code>, <code>Mask</code>, <code>Detections</code>, <code>Pose</code>, <code>Scalar</code>, <code>Bool</code>, <code>Contours</code>, <code>Bytes</code>). Type mismatches are rejected before deployment.</li>
  <li><strong>Atomic Hot-Swap:</strong> Deploying an edited graph compiles the new DAG in the background and swaps frame ownership cleanly on the next shutter boundary with zero dropped Orion/NT4 sessions.</li>
  <li><strong>Timestamp Preservation:</strong> Every camera frame carries its hardware capture timestamp (<code>capture_ns</code>) through every downstream filter, detector, and pose solver so PDLib receives exact latency-compensated timestamps.</li>
</ul>`,
        media: [
          {
            file: "demo-graph-editor.gif",
            alt: "Switch from Simple View to the visual DAG Graph Editor and inspect typed nodes and wires",
            caption: "Walkthrough — Switch from Simple View to the visual DAG Graph Editor and inspect typed nodes & parameters.",
            badge: "Walkthrough · Graph Editor",
          },
        ],
      },
      {
        id: "naming-conventions",
        heading: "Node Namespace Conventions",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Namespace</th><th>Domain</th><th>Examples</th></tr></thead>
    <tbody>
      <tr><td><code>styx.*</code></td><td>Camera capture, stereo pairing, lens undistortion &amp; MJPEG ingestion</td><td><code>styx.camera_source</code>, <code>styx.stereo_source</code>, <code>styx.mjpeg_source</code></td></tr>
      <tr><td><code>eidos:*</code></td><td>Core computer vision, geometry, fiducials, stereo/mono depth, 3D mapping, multi-pose fusion &amp; graph LED control</td><td><code>eidos:detectors.aruco_tracked</code>, <code>eidos:depth.stereo_sgbm</code>, <code>eidos:localization.multi_pose_fuse</code>, <code>eidos:led.play</code></td></tr>
      <tr><td><code>lemnos.*</code></td><td>On-board hardware sensors &amp; actuators (IMU, orientation, power, thermal, LEDs)</td><td><code>lemnos.imu</code>, <code>lemnos.orientation</code>, <code>lemnos.lights</code></td></tr>
      <tr><td><code>helios.*</code></td><td>Cross-board Orion &amp; NetworkTables 4 ingestion sources</td><td><code>helios.nt4_limelight_source</code>, <code>helios.nt4_photonvision_source</code>, <code>helios.orion_pose_source</code></td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "execution-budgets",
        heading: "Expected Execution Budgets (µs) & Frame-Rate Headroom",
        html: `
<p>To sustain a steady <strong>100 FPS</strong> (<code>10,000 µs</code> frame period) or <strong>60 FPS</strong> (<code>16,667 µs</code> frame period) without dropping shutter frames, budget every active stage in your DAG with at least <strong>25% headroom</strong> for OS scheduling, HUD encoding, and Orion telemetry serialization:</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Pipeline Stage / Operator</th><th>Resolution</th><th>Expected Budget (µs)</th><th>Notes &amp; Scaling Factor</th></tr></thead>
    <tbody>
      <tr><td><code>styx.camera_source</code> (DMA capture)</td><td><code>1280×800</code></td><td><code>120 – 220 µs</code></td><td>Zero-copy buffer handoff; CPU cost is metadata + timestamping only.</td></tr>
      <tr><td><code>eidos:color.to_luma</code> / <code>geometry.crop</code></td><td><code>1280×800</code></td><td><code>180 – 340 µs</code></td><td>SIMD NEON pass; cropping before conversion cuts downstream cost linearly with area.</td></tr>
      <tr><td><code>eidos:color.convert</code> (HSV) + <code>color.mask</code></td><td><code>1280×520</code> (ROI)</td><td><code>480 – 780 µs</code></td><td>Scales linearly with ROI pixel count; keep ceiling cropped out for intake cameras.</td></tr>
      <tr><td><code>eidos:mask.morphology</code> (5×5 open/close)</td><td><code>1280×520</code> (ROI)</td><td><code>260 – 450 µs</code></td><td>Separable 1D passes; kernel size &gt;7×7 increases cost without improving game-piece accuracy.</td></tr>
      <tr><td><code>eidos:detectors.aruco_tracked</code> (tracked ROI)</td><td><code>1280×800</code></td><td><code>1,450 – 2,200 µs</code></td><td>Re-acquires 1–4 locked tags inside padded local windows; full-frame rescan runs every Nth frame (<code>2,900 – 4,100 µs</code>).</td></tr>
      <tr><td><code>eidos:aruco.multi_tag_pose</code> + <code>imu_fuse</code></td><td>1–6 tags</td><td><code>90 – 240 µs</code></td><td>Iterative LM refinement converges in 4–8 iterations; negligible compared to pixel stages.</td></tr>
      <tr><td><code>eidos:depth.stereo_sgbm</code> (64 disp)</td><td><code>640×360</code> / eye</td><td><code>3,800 – 5,400 µs</code></td><td>Scales with <code>width × height × num_disparities</code>; downscale stereo eyes before SGBM for 60 FPS.</td></tr>
      <tr><td><code>eidos:ml.classify</code> (INT8 MobileNet 128²)</td><td><code>128×128</code> patch</td><td><code>950 – 2,200 µs</code></td><td>~<code>950 µs</code> on Edge TPU NPU, ~<code>2,100 µs</code> on multi-threaded CPU NEON.</td></tr>
      <tr><td><code>eidos:ml.yolo_detect</code> (INT8 YOLOv8n 320²)</td><td><code>320×320</code></td><td><code>4,200 – 13,500 µs</code></td><td>~<code>4,200 µs</code> delegated to Edge TPU NPU; ~<code>12,000 – 13,500 µs</code> on CPU NEON.</td></tr>
      <tr><td><code>eidos:draw.*</code> (HUD overlay)</td><td><code>1280×800</code></td><td><code>180 – 420 µs</code></td><td>Skipped automatically when no Atlas/Elastic stream subscriber is attached.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout"><strong>Budgeting Rule of Thumb:</strong> If total steady-state graph time exceeds <code>8,000 µs</code> at 100 FPS, either narrow the vertical ROI with <code>eidos:geometry.crop</code>, raise <code>full_scan_interval</code> on <code>aruco_tracked</code>, or drop camera capture to <code>60 FPS</code> so queue latency never builds up.</div>`,
      },
    ],
  },
  {
    id: "presets",
    section: "nodes",
    title: "Built-In Turnkey Pipeline Presets",
    lead: "Six pure Orion In / Orion Out production graphs built directly into HeliOS and Atlas — deploy in one click, run concurrently on one sensor, or fork as your custom starting point.",
    keywords: ["presets", "apriltag-live", "localization-live", "features-live", "mapping-3d-live", "depth-live", "ml-live", "eidos:led.play"],
    sections: [
      {
        id: "preset-table",
        heading: "Preset Catalog (Pure Orion In / Orion Out)",
        html: `
<p>Every turnkey preset uses a clean <strong>Orion In / Orion Out</strong> topology — reading sensors or upstream Orion topics via <code>Orion Subscribe</code> and publishing typed results directly via <code>Orion Publish</code> (and optional <code>eidos:led.play</code> → <code>orion.publish("led.&lt;graph&gt;")</code> for graph-driven LED animations):</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Preset ID</th><th>Inputs &amp; Topology</th><th>Primary Orion Outputs</th><th>Typical Role</th></tr></thead>
    <tbody>
      <tr><td><code>apriltag-live</code></td><td>Single global-shutter camera (Raze or UVC) → AprilTag Detector group → Orion Publish</td><td><code>vision.apriltag-live.detections</code>, <code>refined_corners</code>, <code>poses</code></td><td>Pure 100–120 FPS Tag36h11 detection feeding Robot/Tag/Camera POV and downstream localization</td></tr>
      <tr><td><code>localization-live</code></td><td><code>Orion Subscribe</code> (local or peer Raze tags/poses) + <code>field.tag_map</code> → Tag Field Solver + <code>multi_pose_fuse</code></td><td><code>vision.localization-live.robot_pose</code>, <code>camera_pose</code></td><td>Multi-source 6-DOF pose fusion across cameras/boards (add extra cameras with <strong>+ Add Orion Input</strong>)</td></tr>
      <tr><td><code>features-live</code></td><td>Single camera → Feature Extraction &amp; Tracking group → Orion Publish</td><td><code>vision.features-live.tracks</code></td><td>High-rate optical flow / keypoint tracks feeding visual odometry &amp; 3D mapping</td></tr>
      <tr><td><code>mapping-3d-live</code></td><td>Camera + <code>Orion Subscribe</code> (tags, corners, feature tracks) → 3D Mapping</td><td><code>vision.mapping-3d-live.pose</code>, <code>map</code></td><td>Live 3D environment reconstruction cloud &amp; keyframe trajectory in unified Results</td></tr>
      <tr><td><code>depth-live</code></td><td>1× mono or 2×/SBS stereo camera + optional pose subscription → Adaptive Depth</td><td><code>vision.depth-live.depth</code></td><td>Live Mono or Stereo depth map (2D Turbo preview + 3D point cloud in unified Results)</td></tr>
      <tr><td><code>ml-live</code></td><td>Single camera → <code>eidos:ml.infer</code> → Orion Publish</td><td><code>vision.ml-live.output</code></td><td>On-device INT8 TFLite object detection &amp; classification (ARM64 NEON or Edge TPU)</td></tr>
    </tbody>
  </table>
</div>`,
        visual: {
          id: "pipelinePresets",
          caption: "Figure 10 — Architecture of the turnkey HeliOS Orion In / Orion Out presets from capture to unified 3D visualization and PDLib export.",
        },
      },
    ],
  },
  {
    id: "custom-outputs",
    section: "nodes",
    title: "Custom Output Ports (`<resource>.outputs`)",
    lead: "Expose any scalar, boolean, JSON struct, bounding box, or custom pose from your pipeline straight to PDLib PortSignal and NT4.",
    keywords: ["outputs", "custom outputs", "portsignal", "export", "telemetry", "game piece", "resource"],
    sections: [
      {
        id: "publishing-ports",
        heading: "Wiring Any Node Port to Robot Code",
        html: `
<p>In addition to the standard AprilTag <code>pose</code> and <code>detections</code> topics, any Daedalus graph can promote arbitrary node outputs onto the board's typed <code>&lt;resource&gt;.outputs</code> topic. PDLib subscribes to these ports directly by name with zero JSON glue code on the robot controller:</p>
<ol>
  <li>Right-click any output pin in Atlas <strong>Cameras &amp; Pipelines</strong> (<strong>Graph</strong> view) — for example, <code>largest_contour.centroid_x</code>, <code>largest_contour.area_pct</code>, or <code>has_target</code> — and choose <strong>Publish as Pipeline Output</strong>.</li>
  <li>Assign a stable lowercase port name (e.g., <code>piece_tx_deg</code>, <code>piece_area</code>, <code>piece_locked</code>).</li>
  <li>Deploy the graph. Read it immediately in Java, C++20, Python, or Rust using <code>pipeline.port("piece_tx_deg")</code>.</li>
</ol>`,
        code: {
          title: "Reading Custom Output Ports Across Languages",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `var pieceTx = intakePipeline.port("piece_tx_deg");
var pieceLocked = intakePipeline.port("piece_locked");

if (pieceLocked.refresh().asBool(false)) {
  double yawErrorDeg = pieceTx.refresh().asDouble(0.0);
  intakeAimController.setGoal(yawErrorDeg);
}`,
            },
            {
              lang: "cpp",
              label: "C++20",
              code: `auto piece_tx = intake_pipeline.port("piece_tx_deg");
auto piece_locked = intake_pipeline.port("piece_locked");

if (piece_locked.refresh().as_bool().value_or(false)) {
  double yaw_deg = piece_tx.refresh().as_double().value_or(0.0);
  aim_intake(yaw_deg);
}`,
            },
            {
              lang: "python",
              label: "Python",
              code: `piece_tx = intake_pipeline.port("piece_tx_deg")
piece_locked = intake_pipeline.port("piece_locked")

if piece_locked.refresh().as_bool(False):
    yaw_deg = piece_tx.refresh().as_double(0.0)
    aim_intake(yaw_deg)`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "nodes-sources",
    section: "nodes",
    title: "Camera, Stereo & Network Sources",
    lead: "Capture local global-shutter frames, synchronized stereo pairs, external HTTP MJPEG streams, and peer NT4/Orion poses.",
    keywords: ["styx.camera_source", "styx.source", "styx.second", "styx.stereo_source", "styx.mjpeg_source", "styx.undistort", "helios.nt4_limelight_source", "helios.nt4_photonvision_source", "helios.orion_pose_source", "helios.orion_imu_source"],
    sections: [
      {
        id: "source-nodes",
        heading: "Capture & Ingestion Node Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Outputs</th><th>Key Parameters &amp; Behavior</th></tr></thead>
    <tbody>
      <tr><td><code>styx.camera_source</code> / <code>styx.source</code></td><td><code>frame: Frame</code></td><td>Primary board camera capture with live <code>exposure_us</code> (100–30000 µs) and <code>gain_db</code> (0–24 dB).</td></tr>
      <tr><td><code>styx.second</code></td><td><code>frame: Frame</code></td><td>Secondary camera input (e.g., USB UVC camera plugged into Raze or second CSI/USB camera on SystemCore).</td></tr>
      <tr><td><code>styx.stereo_source</code></td><td><code>left: Frame</code>, <code>right: Frame</code></td><td>Hardware or timestamp-paired stereo capture with configurable <code>sync_tol_ms</code> (default <code>2 ms</code>).</td></tr>
      <tr><td><code>styx.mjpeg_source</code></td><td><code>frame: Frame</code></td><td>Ingests any external HTTP MJPEG stream (Limelight, PhotonVision, SystemCore, or peer Raze) with <code>url</code>, <code>max_fps</code>, and auto-reconnect <code>timeout_ms</code>.</td></tr>
      <tr><td><code>styx.undistort</code></td><td><code>frame: Frame</code></td><td>Rectifies wide-angle radial/tangential lens distortion using the camera's active ChArUco calibration matrix.</td></tr>
      <tr><td><code>helios.nt4_limelight_source</code></td><td><code>pose: Pose</code>, <code>detections: Detections</code></td><td>Ingests Limelight MegaTag2 / <code>botpose_wpiblue</code> poses from NT4 (<code>table</code>, <code>min_tags</code>, <code>max_ambiguity</code>).</td></tr>
      <tr><td><code>helios.nt4_photonvision_source</code></td><td><code>pose: Pose</code>, <code>detections: Detections</code></td><td>Ingests Prometheus PhotonVision or upstream PhotonVision poses and targets from NT4 (<code>camera_name</code>, <code>max_ambiguity</code>, <code>min_area</code>).</td></tr>
      <tr><td><code>helios.orion_pose_source</code></td><td><code>pose: Pose</code></td><td>Subscribes to 6-DOF pose telemetry from any peer Raze or SystemCore over Orion (<code>peer_id</code>, <code>topic</code>).</td></tr>
      <tr><td><code>helios.orion_imu_source</code></td><td><code>orientation: Pose</code>, <code>gyro: Scalar</code></td><td>Streams fused quaternion orientation and gyro rates from SystemCore or a peer Raze over Orion.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "source-tuning-failures",
        heading: "Source Parameter Tuning, Execution Budget & Failure Modes",
        html: `
<p><strong>Expected Execution Budget:</strong> Local DMA capture (<code>styx.camera_source</code>) uses <code>120–220 µs</code>; paired stereo (<code>styx.stereo_source</code>) uses <code>260–420 µs</code>; lens undistortion (<code>styx.undistort</code>) adds <code>550–850 µs</code> at <code>1280×800</code> (skip <code>styx.undistort</code> for AprilTags because <code>eidos:aruco.pose</code> and <code>multi_tag_pose</code> already apply exact Brown-Conrady distortion math to the 4 tag corners in &lt;10 µs).</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>exposure_us</code></td><td><code>2000 µs</code></td><td><code>1200 – 3500 µs</code></td><td>Controls motion-blur smear vs. brightness. Above <code>4000 µs</code>, fast swerve spin (&gt;240°/s) blurs tag corners and spikes PnP jitter.</td></tr>
      <tr><td><code>gain_db</code></td><td><code>4.0 dB</code></td><td><code>0.0 – 12.0 dB</code></td><td>Amplifies sensor signal without adding motion blur. Above <code>14 dB</code>, read noise degrades quad border contrast beyond 4.5 m.</td></tr>
      <tr><td><code>sync_tol_ms</code></td><td><code>2.0 ms</code></td><td><code>1.0 – 4.0 ms</code></td><td>Max capture timestamp delta allowed when pairing stereo left/right frames. Wider values cause depth shearing during rotation.</td></tr>
      <tr><td><code>max_age_ms</code> (NT4/Orion)</td><td><code>150 ms</code></td><td><code>80 – 250 ms</code></td><td>Drops stale peer poses from external sources before they enter <code>multi_pose_fuse</code>.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Root Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td>AprilTag detections vanish whenever robot spins fast</td><td><code>exposure_us</code> too high (&gt;5000 µs) or auto-exposure enabled</td><td>Lock manual exposure to <code>1500–2200 µs</code> and compensate brightness with <code>gain_db</code> (<code>4–8 dB</code>).</td></tr>
      <tr><td><code>styx.stereo_source</code> stalls at 0 FPS</td><td>Left/right cameras running unsynchronized frame rates exceeding <code>sync_tol_ms</code></td><td>Match both sensors to identical mode/FPS (e.g., <code>1280×720@60</code>) or use a single side-by-side stereo stream with <code>eidos:stereo.split_sbs</code>.</td></tr>
      <tr><td><code>styx.mjpeg_source</code> adds 120+ ms lag</td><td>Upstream encoder buffering multiple frames or oversized resolution</td><td>Lower upstream stream to <code>640×480</code> MJPEG and set <code>timeout_ms: 500</code> with <code>max_fps: 30</code>.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-frame-io",
    section: "nodes",
    title: "Frame, ROI, Sampling & I/O Operators",
    lead: "Zero-copy frame inspection, pixel-format conversion, coordinate grid sampling, and raw PGM/PPM test frame decoding.",
    keywords: ["frame", "io", "sampling", "decode_pgm", "decode_ppm", "raw_frame", "bytes", "sampling.grid", "sampling.patch", "sampling.remap", "frame_to_luma", "roi"],
    sections: [
      {
        id: "frame-io-table",
        heading: "Frame, Sampling & I/O Catalog",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:io.decode_pgm</code></td><td><code>bytes → frame</code></td><td>Decodes 8-bit/16-bit grayscale PGM buffers for deterministic unit tests and offline replay.</td></tr>
      <tr><td><code>eidos:io.decode_ppm</code></td><td><code>bytes → frame</code></td><td>Decodes RGB PPM image buffers into standard Eidos frames.</td></tr>
      <tr><td><code>eidos:io.raw_frame</code></td><td><code>bytes → frame</code></td><td>Wraps tightly packed raw pixel buffers with explicit width, height, stride, and pixel format metadata.</td></tr>
      <tr><td><code>eidos:bytes</code></td><td><code>frame → bytes</code></td><td>Serializes frame planes or binary payloads into raw byte buffers for custom exporters.</td></tr>
      <tr><td><code>eidos:frame.size</code></td><td><code>frame → width, height</code></td><td>Extracts active frame dimensions as scalar outputs for dynamic ROI math.</td></tr>
      <tr><td><code>eidos:frame.ensure_frame</code></td><td><code>frame → frame</code></td><td>Guarantees contiguous memory layout and validates non-empty dimensions before SIMD kernels.</td></tr>
      <tr><td><code>eidos:frame.copy_luma</code></td><td><code>frame → frame</code></td><td>Copies the Y/luma plane into an independent buffer when downstream nodes mutate pixels in place.</td></tr>
      <tr><td><code>eidos:frame.to_luma</code></td><td><code>frame → frame</code></td><td>Fast integer-weighted conversion to 8-bit single-channel grayscale.</td></tr>
      <tr><td><code>eidos:frame.to_format</code></td><td><code>frame → frame</code></td><td>Converts between Y8, RGB24, RGBA32, YUYV, and NV12 planar layouts.</td></tr>
      <tr><td><code>eidos:frame.to_mask</code></td><td><code>frame → mask</code></td><td>Reinterprets a binary 0/255 luma frame as a typed <code>Mask</code> without copying pixel data.</td></tr>
      <tr><td><code>eidos:sampling.grid</code></td><td><code>frame, points → samples</code></td><td>Bilinearly samples pixel intensities across a regular subpixel coordinate grid (used by fiducial bit decoders).</td></tr>
      <tr><td><code>eidos:sampling.patch</code></td><td><code>frame, center → patch</code></td><td>Extracts a rotated or axis-aligned local pixel patch around a keypoint or quad corner.</td></tr>
      <tr><td><code>eidos:sampling.remap</code></td><td><code>frame, map_x, map_y → frame</code></td><td>Applies a precomputed subpixel lookup table (lens rectification, stereo epipolar alignment, or fisheye unwarping).</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-color",
    section: "nodes",
    title: "Color Spaces & Channel Math (17 Nodes)",
    lead: "Complete catalog of Eidos color-space conversions, HSV/Lab range masking, Bayer demosaicing, histograms, and channel statistics.",
    keywords: ["color", "hsv", "rgb", "yuv", "bayer", "histogram", "color.mask", "color.convert", "color.to_luma", "color.percentiles", "color.stats"],
    sections: [
      {
        id: "color-catalog",
        heading: "All 17 `eidos:color.*` Operators",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Operation &amp; FRC Use Case</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:color.adjust</code></td><td>Adjusts brightness, contrast, saturation, and exposure gain on color frames.</td></tr>
      <tr><td><code>eidos:color.alpha_premultiply</code></td><td>Premultiplies RGB channels by alpha for fast translucent HUD compositing.</td></tr>
      <tr><td><code>eidos:color.alpha_unpremultiply</code></td><td>Recovers straight RGB values from premultiplied alpha overlays.</td></tr>
      <tr><td><code>eidos:color.bayer_demosaic</code></td><td>Debayers raw RGGB/BGGR/GRBG/GBRG sensor frames into full RGB24 images.</td></tr>
      <tr><td><code>eidos:color.bayer_to_luma</code></td><td>Extracts crisp single-channel grayscale directly from raw Bayer frames at minimum CPU cost.</td></tr>
      <tr><td><code>eidos:color.channel_swap</code></td><td>Permutes arbitrary channel orderings (RGB, BGR, GRB, etc.).</td></tr>
      <tr><td><code>eidos:color.convert</code></td><td>Converts between RGB, HSV, HSL, Lab, YCbCr, and Grayscale color spaces.</td></tr>
      <tr><td><code>eidos:color.histogram</code></td><td>Computes 256-bin per-channel intensity distributions for auto-exposure or scene diagnostics.</td></tr>
      <tr><td><code>eidos:color.joint_histogram</code></td><td>Computes 2D cross-channel histograms (e.g., Hue vs. Saturation) for robust game-piece color calibration.</td></tr>
      <tr><td><code>eidos:color.mask</code></td><td>Thresholds RGB/HSV/Lab frames against min/max bounds (with circular Hue wrap-around for red game pieces) to output a binary <code>Mask</code>.</td></tr>
      <tr><td><code>eidos:color.mask_apply</code></td><td>Zeroes out frame pixels outside a binary mask for clean debug overlays or ROI isolation.</td></tr>
      <tr><td><code>eidos:color.merge_masks</code></td><td>Combines multiple color range masks via union/intersection (e.g., detecting both red and blue alliance targets).</td></tr>
      <tr><td><code>eidos:color.percentiles</code></td><td>Computes exact pixel intensity percentiles (P5, P50, P95, P99) for dynamic lighting adaptation.</td></tr>
      <tr><td><code>eidos:color.stats</code></td><td>Outputs per-channel mean, standard deviation, min, and max intensity statistics.</td></tr>
      <tr><td><code>eidos:color.swap_red_blue</code></td><td>Zero-overhead SIMD R↔B channel swap between RGB and BGR layouts.</td></tr>
      <tr><td><code>eidos:color.to_luma</code></td><td>Converts RGB/RGBA/YUV frames into 8-bit grayscale optimized for AprilTag and feature pipelines.</td></tr>
      <tr><td><code>eidos:color.yuv_to_rgb</code></td><td>Fast YUV420 / NV12 / YUYV hardware stream conversion to RGB24.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-thresholding",
    section: "nodes",
    title: "Thresholding & Binary Masks (Interactive Lab)",
    lead: "Global, Otsu, Triangle, Sauvola, Niblack, Bradley-Roth, and hysteresis thresholding — plus an interactive real-time Canvas HSV + Morphology lab.",
    keywords: ["threshold", "mask", "otsu", "sauvola", "niblack", "bradley_roth", "adaptive", "hysteresis", "interactive", "hsv", "binary"],
    sections: [
      {
        id: "interactive-hsv-lab",
        heading: "Interactive Lab: HSV Color Masking & Morphology",
        html: `<p>Tune hue, saturation, value bounds, and morphological cleanup interactively below to see how <code>eidos:color.mask</code> + <code>eidos:mask.morphology</code> isolates brightly colored FRC game pieces while rejecting arena floor glare:</p>`,
        widget: "cv-color-morph-demo",
      },
      {
        id: "threshold-catalog",
        heading: "Thresholding & Mask Math Reference (`eidos:mask.*`)",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Algorithm &amp; Best Use Case</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:mask.threshold</code></td><td>Fixed global binary / inverted / truncated threshold; fastest option under controlled ring lighting.</td></tr>
      <tr><td><code>eidos:mask.otsu_threshold</code></td><td>Automatic bimodal variance-maximizing global threshold; great for high-contrast backlit targets.</td></tr>
      <tr><td><code>eidos:mask.triangle_threshold</code></td><td>Histogram-peak geometric threshold tailored for skewed images with small bright targets on dark backgrounds.</td></tr>
      <tr><td><code>eidos:mask.adaptive_mean_threshold</code></td><td>Local neighborhood mean threshold handling uneven stadium spotlights across the frame.</td></tr>
      <tr><td><code>eidos:mask.adaptive_gaussian_threshold</code></td><td>Gaussian-weighted local threshold giving smoother edges than box-mean adaptive thresholding.</td></tr>
      <tr><td><code>eidos:mask.bradley_roth_threshold</code></td><td>O(1) integral-image relative brightness threshold — extremely fast under rapid arena illumination shifts.</td></tr>
      <tr><td><code>eidos:mask.niblack_threshold</code> / <code>integral_niblack_threshold</code></td><td>Local mean + <code>k·stddev</code> threshold ideal for thin dark edges and fiducial borders.</td></tr>
      <tr><td><code>eidos:mask.sauvola_threshold</code> / <code>integral_sauvola_threshold</code></td><td>Dynamic-range-normalized local threshold resisting noise in flat uniform regions (preferred for AprilTag quad extraction).</td></tr>
      <tr><td><code>eidos:mask.mean_sauvola_cascade_threshold</code></td><td>Two-stage coarse-to-fine Sauvola cascade achieving high quad recall at sub-millisecond cost.</td></tr>
      <tr><td><code>eidos:mask.hysteresis_threshold</code></td><td>Dual low/high threshold linking weak edge pixels connected to strong seeds (core of Canny and clean contours).</td></tr>
      <tr><td><code>eidos:mask.gradient_gate</code></td><td>Suppresses threshold responses in low-gradient flat regions to eliminate false floor speckles.</td></tr>
      <tr><td><code>eidos:mask.combine</code> / <code>invert</code> / <code>copy</code> / <code>fill</code> / <code>downscale</code></td><td>Bitwise AND/OR/XOR/DIFF mask algebra, fast inversion, cloning, ROI fill, and 2×/4× pyramid downscaling.</td></tr>
      <tr><td><code>eidos:mask.majority</code> / <code>sparse_apply</code> / <code>sparse_prune</code></td><td>Local 3×3 majority vote smoothing and sparse active-tile mask pruning to accelerate downstream stages.</td></tr>
      <tr><td><code>eidos:mask.grayscale_arithmetic</code></td><td>Saturating pixel-wise add, subtract, abs-diff, min, max, and blend between two grayscale frames.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "threshold-tuning-failures",
        heading: "Thresholding Parameters, µs Budgets & Failure Modes",
        html: `
<p><strong>Expected Execution Budget (@ <code>1280×800</code>):</strong> Global <code>eidos:mask.threshold</code> runs in <code>140–210 µs</code>; integral <code>bradley_roth_threshold</code> runs in <code>380–540 µs</code>; <code>mean_sauvola_cascade_threshold</code> runs in <code>520–760 µs</code>; <code>eidos:color.mask</code> (HSV) runs in <code>310–480 µs</code>.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>sauvola.window_size</code></td><td><code>25 px</code></td><td><code>15 – 41 px</code> (odd)</td><td>Should be ~1.5× the black border width of the smallest target AprilTag. Too small fractures wide borders; too large misses spotlight shadows.</td></tr>
      <tr><td><code>sauvola.k</code></td><td><code>0.20</code></td><td><code>0.12 – 0.35</code></td><td>Sensitivity to local contrast. Lower <code>k</code> detects dimmer far tags; higher <code>k</code> suppresses carpet/wall speckle noise.</td></tr>
      <tr><td><code>bradley_roth.t_pct</code></td><td><code>15%</code></td><td><code>8% – 22%</code></td><td>Percentage below local integral mean required to classify a pixel as dark foreground.</td></tr>
      <tr><td><code>color.mask.s</code> (HSV Sat)</td><td><code>[120, 255]</code></td><td><code>[95, 255] – [155, 255]</code></td><td>Lower bound rejects gray carpet and white LED glare; raise in bright sunlit gyms.</td></tr>
      <tr><td><code>color.mask.v</code> (HSV Val)</td><td><code>[70, 255]</code></td><td><code>[55, 255] – [110, 255]</code></td><td>Lower bound rejects dark shadows under robot bumpers where hue noise spikes.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Root Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td>Red game pieces split into two disjoint hue bands</td><td>HSV hue wraps across <code>0°/180°</code></td><td>Use circular wrap bounds in <code>eidos:color.mask</code> (e.g., <code>h: [170, 12]</code>) or union two masks via <code>eidos:color.merge_masks</code>.</td></tr>
      <tr><td>Adaptive threshold produces dense floor salt-and-pepper noise</td><td>Flat low-contrast regions triggering local mean jitter</td><td>Switch to <code>eidos:mask.sauvola_threshold</code> or gate with <code>eidos:mask.gradient_gate</code> (<code>min_grad: 12</code>).</td></tr>
      <tr><td>Half of the AprilTag disappears under an overhead arena spotlight</td><td>Global threshold clips bright side while crushing shadowed side</td><td>Replace <code>mask.threshold</code> with <code>mean_sauvola_cascade_threshold</code> or pre-normalize with <code>filter.tile_mean_stddev_normalize</code>.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-filtering",
    section: "nodes",
    title: "Blurring, Filtering & Denoising (34 Nodes + Interactive Lab)",
    lead: "Complete catalog of all 34 Eidos spatial filters, CLAHE contrast enhancers, tile normalizers, and edge-preserving denoisers.",
    keywords: ["filter", "gaussian", "bilateral", "median", "clahe", "sobel", "canny", "unsharp", "denoise", "pyramid", "interactive"],
    sections: [
      {
        id: "interactive-filter-lab",
        heading: "Interactive Lab: Real-Time Convolution & Edge Filters",
        html: `<p>Compare Gaussian Blur, Unsharp Mask, Sobel Gradient, Canny Edges, CLAHE contrast boost, and Bilateral denoising live in your browser:</p>`,
        widget: "cv-filters-demo",
      },
      {
        id: "filter-catalog",
        heading: "Complete 34-Node `eidos:filter.*` Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Category</th><th>Node IDs &amp; Technical Role</th></tr></thead>
    <tbody>
      <tr><td><strong>Smoothing &amp; Denoising</strong></td><td><code>filter.box_blur</code>, <code>filter.gaussian_blur</code>, <code>filter.recursive_gaussian</code> (O(1) large-sigma IIR), <code>filter.median_blur</code> (salt-and-pepper removal), <code>filter.bilateral</code> &amp; <code>filter.fast_guided</code> (edge-preserving), <code>filter.speckle_denoise</code>.</td></tr>
      <tr><td><strong>Contrast &amp; Illumination Normalization</strong></td><td><code>filter.clahe</code>, <code>filter.clahe64</code> (SIMD 64-bin CLAHE), <code>filter.equalize_histogram</code>, <code>filter.contrast_stretch</code>, <code>filter.min_max_normalize</code>, <code>filter.gamma</code>, <code>filter.log_intensity</code>, <code>filter.apply_lut</code>.</td></tr>
      <tr><td><strong>Tile &amp; Ring Normalizers (Anti-Glare)</strong></td><td><code>filter.tile_gain_map</code>, <code>filter.tile_mean_stddev_normalize</code>, <code>filter.tile_mean_stddev_normalize_fixed</code>, <code>filter.tile_percentile_stretch</code>, <code>filter.integral_mean_stddev_normalize</code>, <code>filter.row_ring_mean_stddev_normalize</code> — equalize harsh stadium spotlights before AprilTag detection.</td></tr>
      <tr><td><strong>Sharpening &amp; Bandpass</strong></td><td><code>filter.unsharp_mask</code>, <code>filter.high_boost</code>, <code>filter.difference_of_gaussians</code> (DoG blob/edge bandpass), <code>filter.laplacian_of_gaussian</code> (LoG).</td></tr>
      <tr><td><strong>Custom Kernels &amp; Pyramids</strong></td><td><code>filter.convolve</code> (8-bit), <code>filter.convolve_f32</code> (floating-point separable/2D), <code>filter.local</code>, <code>filter.pyramid</code> (multi-scale Gaussian/Laplacian downsampling).</td></tr>
      <tr><td><strong>Edge &amp; Gradient Primitives</strong></td><td><code>filter.sobel</code>, <code>filter.gradient</code> (magnitude + angle), <code>filter.edges</code>, <code>filter.canny</code>, <code>filter.non_max_suppression</code>.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-edges-features",
    section: "nodes",
    title: "Edges, Gradients & Feature Detection",
    lead: "FAST, ORB, BRIEF, Shi-Tomasi corners, subpixel refinement, and Hamming/L2 descriptor matching for visual odometry and tracking.",
    keywords: ["features", "orb", "fast", "brief", "corner_subpix", "good_features", "match", "sobel", "canny", "keypoints"],
    sections: [
      {
        id: "feature-catalog",
        heading: "All 6 `eidos:features.*` Operators",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Description &amp; Use Case</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:features.fast</code></td><td><code>luma → keypoints</code></td><td>High-speed FAST-9/12 corner detector with non-maximum suppression for 100 FPS visual odometry.</td></tr>
      <tr><td><code>eidos:features.good_features</code></td><td><code>luma → keypoints</code></td><td>Shi-Tomasi minimum-eigenvalue corner detector producing well-spaced trackable points for sparse optical flow.</td></tr>
      <tr><td><code>eidos:features.corner_subpix</code></td><td><code>luma, keypoints → keypoints</code></td><td>Iteratively refines integer corner coordinates to sub-0.05 px accuracy using local image gradients.</td></tr>
      <tr><td><code>eidos:features.brief</code></td><td><code>luma, keypoints → descriptors</code></td><td>Computes compact binary BRIEF descriptors around detected corners for rapid frame-to-frame matching.</td></tr>
      <tr><td><code>eidos:features.orb</code></td><td><code>luma → keypoints, descriptors</code></td><td>Oriented FAST + rotated BRIEF extractor providing rotation- and scale-robust keypoints for SLAM &amp; relocalization.</td></tr>
      <tr><td><code>eidos:features.match</code></td><td><code>desc_a, desc_b → matches</code></td><td>Hamming / L2 brute-force matcher with Lowe's ratio test and optional cross-check filtering.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-morphology",
    section: "nodes",
    title: "Morphology, Flood Fill & Binary Cleanup",
    lead: "Clean noisy masks, close split game-piece silhouettes, extract connected components, and compute watershed distance transforms.",
    keywords: ["morphology", "erode", "dilate", "open", "close", "hole_fill", "connected_components", "skeletonize", "distance_transform", "watershed", "flood_fill"],
    sections: [
      {
        id: "morph-catalog",
        heading: "14 Binary & Grayscale Morphology Operators",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Role</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:mask.morphology</code></td><td>Configurable erode, dilate, open, close, morphological gradient, top-hat, and black-hat with box/cross/ellipse kernels.</td></tr>
      <tr><td><code>eidos:mask.grayscale_morphology</code></td><td>Grayscale min/max/open/close for background illumination estimation and specular highlight suppression.</td></tr>
      <tr><td><code>eidos:mask.hit_or_miss</code></td><td>Exact binary structural template matching for corner, endpoint, and junction detection.</td></tr>
      <tr><td><code>eidos:mask.remove_small_noise</code></td><td>Deletes isolated foreground speckles below a configurable pixel area threshold without shrinking valid targets.</td></tr>
      <tr><td><code>eidos:mask.remove_small_holes</code></td><td>Fills small interior dropouts caused by reflections or markings on a game piece.</td></tr>
      <tr><td><code>eidos:mask.hole_fill</code></td><td>Fills all enclosed interior voids inside foreground silhouettes regardless of size.</td></tr>
      <tr><td><code>eidos:mask.border_clear</code></td><td>Removes partial objects touching the image frame border to prevent biased centroid estimates.</td></tr>
      <tr><td><code>eidos:mask.connected_components</code></td><td>Labels every disjoint blob with area, bounding box, and centroid in a single linear pass.</td></tr>
      <tr><td><code>eidos:mask.distance_transform</code></td><td>Computes Euclidean/L1 distance from each foreground pixel to the nearest background boundary.</td></tr>
      <tr><td><code>eidos:mask.watershed_prep</code></td><td>Generates sure-foreground / sure-background markers to separate touching game pieces in a pile.</td></tr>
      <tr><td><code>eidos:mask.skeletonize</code></td><td>Morphological thinning reducing thick shapes to 1-pixel medial skeletons.</td></tr>
      <tr><td><code>eidos:mask.reconstruct</code></td><td>Geodesic dilation/erosion reconstruction preserving exact contour shapes after seed filtering.</td></tr>
      <tr><td><code>eidos:mask.seeded_flood_fill</code> / <code>luma_flood_fill</code></td><td>Region-growing flood fill from explicit seed coordinates or local intensity tolerances.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-contours-geometry",
    section: "nodes",
    title: "Contours, Blobs & 2D Geometry (18 Nodes)",
    lead: "Trace silhouettes, compute convex hulls and enclosing circles, rank candidate game pieces, and apply fast 2D warps and crops.",
    keywords: ["contour", "blob", "convex_hull", "enclosing_circle", "quads", "geometry", "crop", "resize", "rotate", "flip", "warp", "remap"],
    sections: [
      {
        id: "contour-catalog",
        heading: "All 12 `eidos:contour.*` Operators",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:contour.find</code></td><td>Extracts outer and nested contour point chains from a binary <code>Mask</code>.</td></tr>
      <tr><td><code>eidos:contour.component_boundaries</code></td><td>Extracts exact pixel boundaries directly from <code>mask.connected_components</code> label maps.</td></tr>
      <tr><td><code>eidos:contour.measure</code> / <code>contour.analyze</code></td><td>Computes area, perimeter, centroid, orientation angle, aspect ratio, circularity, and solidity.</td></tr>
      <tr><td><code>eidos:contour.filter</code></td><td>Filters contours by min/max area, aspect ratio, fullness, circularity, and vertical screen region.</td></tr>
      <tr><td><code>eidos:contour.rank</code> / <code>contour.largest</code></td><td>Sorts candidates by area, distance to crosshair, or lowest-Y (closest to intake) and selects top-N or single best target.</td></tr>
      <tr><td><code>eidos:contour.simplify</code></td><td>Ramer-Douglas-Peucker polygon approximation reducing dense contours to minimal vertex lists.</td></tr>
      <tr><td><code>eidos:contour.quads</code></td><td>Fits 4-corner perspective quadrilaterals for rectangular vision targets or custom tags.</td></tr>
      <tr><td><code>eidos:contour.convex_hull</code></td><td>Computes the minimal convex hull polygon around each contour.</td></tr>
      <tr><td><code>eidos:contour.convexity_defects</code></td><td>Measures indentation depth from the convex hull (useful for detecting ring/donut vs. solid game pieces).</td></tr>
      <tr><td><code>eidos:contour.enclosing_circle</code></td><td>Computes the minimal bounding circle (center + radius) for spherical or cylindrical game pieces.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "geometry-catalog",
        heading: "All 6 `eidos:geometry.*` Operators",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:geometry.crop</code></td><td>Extracts a rectangular Region of Interest (ROI) to skip irrelevant ceiling or bumper pixels.</td></tr>
      <tr><td><code>eidos:geometry.resize</code></td><td>Bilinear / nearest / area downscaling or upscaling for bandwidth- or compute-constrained stages.</td></tr>
      <tr><td><code>eidos:geometry.flip</code></td><td>Horizontal, vertical, or 180° flip (for inverted camera mounts before visualization).</td></tr>
      <tr><td><code>eidos:geometry.rotate</code></td><td>90°/180°/270° lossless rotation or arbitrary-angle bilinear rotation.</td></tr>
      <tr><td><code>eidos:geometry.warp</code></td><td>2D affine or 3×3 perspective homography warp (e.g., top-down bird's-eye floor projection).</td></tr>
      <tr><td><code>eidos:geometry.remap</code></td><td>General-purpose per-pixel coordinate warp map.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-fiducials",
    section: "nodes",
    title: "AprilTag, ArUco & Fiducial Detection",
    lead: "Both all-in-one high-speed detectors and modular quad-extraction, bit-sampling, and tracking stages for Tag36h11 / Tag16h5 / ArUco.",
    keywords: ["apriltag", "aruco", "36h11", "detectors.aruco", "detectors.aruco_tracked", "quads", "decode", "refine", "fiducial"],
    sections: [
      {
        id: "fiducial-overview",
        heading: "High-Level Detectors vs. Composable Stages",
        html: `
<p>Most FRC pipelines drop in <code>eidos:detectors.aruco_tracked</code> (recommended for 100 FPS tracking) or <code>eidos:detectors.aruco</code>. When customizing for extreme arena glare or tiny long-range tags, you can wire the individual stages directly:</p>`,
        visual: {
          id: "apriltagPipeline",
          caption: "Figure 11 — End-to-end AprilTag pipeline from global-shutter capture through quad detection, bit decoding, multi-tag PnP, and IMU fusion.",
        },
      },
      {
        id: "fiducial-catalog",
        heading: "Complete Fiducial Node Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Role &amp; Tuning Notes</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:detectors.aruco</code></td><td>Full single-frame AprilTag (<code>tag36h11</code>, <code>tag16h5</code>, <code>tag25h9</code>) &amp; ArUco detector outputting decoded tag IDs and refined corners.</td></tr>
      <tr><td><code>eidos:detectors.aruco_tracked</code></td><td>Temporal window-tracked detector re-acquiring confirmed tags in local ROIs before running full-frame scan; boosts throughput by 30–60%.</td></tr>
      <tr><td><code>eidos:aruco.mask_prep</code> / <code>mask_prep_runs</code></td><td>Prepares adaptive binary masks or run-length encoded (RLE) dark/light boundary runs.</td></tr>
      <tr><td><code>eidos:aruco.quads</code> / <code>quads_from_runs</code></td><td>Extracts candidate perspective quadrilaterals from masks or RLE runs with perimeter/aspect rejection.</td></tr>
      <tr><td><code>eidos:aruco.refine</code></td><td>Refines all 4 quad corners to subpixel precision along high-contrast border edges.</td></tr>
      <tr><td><code>eidos:aruco.sample_bit_grids</code></td><td>Projects perspective sampling grids across candidate quads to read internal payload cells.</td></tr>
      <tr><td><code>eidos:aruco.decode</code> / <code>decode_bit_grids</code></td><td>Matches sampled bit matrices against the configured dictionary with configurable Hamming error correction (typically 1–2 bits).</td></tr>
      <tr><td><code>eidos:aruco.validate</code></td><td>Rejects false-positive quads via border contrast ratio, decision margin, and minimum area checks.</td></tr>
      <tr><td><code>eidos:aruco.track_windows_config</code> / <code>tracked_group_config</code></td><td>Configures temporal ROI padding, coast frames, and multi-tag group association rules.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "fiducial-tuning-failures",
        heading: "AprilTag Tuning Table, µs Budget & Failure Modes",
        html: `
<p><strong>Expected Execution Budget (@ <code>1280×800</code>):</strong> <code>eidos:detectors.aruco_tracked</code> takes <code>1,450–2,200 µs</code> on tracked ROI frames and <code>2,900–4,100 µs</code> on periodic full-frame acquisition scans. Composable stages break down to: <code>mask_prep_runs</code> (<code>420–620 µs</code>), <code>quads_from_runs</code> (<code>550–900 µs</code>), <code>refine</code> (<code>180–320 µs</code>), and <code>sample_bit_grids</code> + <code>decode_bit_grids</code> (<code>120–240 µs</code>).</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>family</code></td><td><code>tag36h11</code></td><td><code>tag36h11</code> (FRC 2024+)</td><td>Selects bit dictionary and border width; mismatching dictionary yields zero detections.</td></tr>
      <tr><td><code>hamming_max</code></td><td><code>1</code></td><td><code>0 – 2</code></td><td>Max bit-flip errors corrected per tag. <code>1</code> balances long-range recall and zero false IDs; <code>2</code> risks occasional phantom tags on cluttered arena trusses.</td></tr>
      <tr><td><code>decimate</code></td><td><code>1.0</code></td><td><code>1.0 – 2.0</code></td><td>Quad-detection downscale factor (subpixel refinement still runs at full 1.0×). Setting <code>2.0</code> cuts scan cost ~55% but reduces max detection distance by ~30%.</td></tr>
      <tr><td><code>min_perimeter_px</code></td><td><code>48 px</code></td><td><code>36 – 72 px</code></td><td>Rejects tiny noisy quads. Lower to <code>36 px</code> for 6–7 m far-field tags; raise to <code>64 px</code> to stop distant spectators/trusses from burning CPU.</td></tr>
      <tr><td><code>decision_margin_min</code></td><td><code>28.0</code></td><td><code>20.0 – 45.0</code></td><td>Minimum black-vs-white bit contrast margin. Raise toward <code>35–45</code> if glossy bumpers trigger false tag IDs.</td></tr>
      <tr><td><code>track_pad_px</code></td><td><code>40 px</code></td><td><code>32 – 80 px</code></td><td>Pixel padding around previous frame's tag bbox during ROI tracking. Increase to <code>64–80 px</code> on fast swerve chassis (&gt;4.5 m/s or &gt;300°/s spin).</td></tr>
      <tr><td><code>full_scan_interval</code></td><td><code>6</code></td><td><code>4 – 10</code> frames</td><td>How often a full-frame scan runs to discover newly entering tags while locked onto existing tags.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Root Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td>Phantom tag IDs flash briefly on trussing or alliance signage</td><td><code>hamming_max: 2</code> and low <code>decision_margin_min</code></td><td>Set <code>hamming_max: 1</code>, raise <code>decision_margin_min: 35</code>, and whitelist only valid FRC field tag IDs in <code>multi_tag_pose</code>.</td></tr>
      <tr><td>Tags track reliably at rest but drop when strafing hard</td><td><code>track_pad_px</code> too tight for inter-frame displacement, or exposure blur</td><td>Increase <code>track_pad_px</code> to <code>64</code>, set <code>full_scan_interval: 4</code>, and keep <code>exposure_us &le; 2000</code>.</td></tr>
      <tr><td>Detections vanish beyond 3.5 m despite sharp focus</td><td><code>decimate: 2.0</code> or <code>min_perimeter_px</code> too large</td><td>Set <code>decimate: 1.0</code> and <code>min_perimeter_px: 40</code>; verify lens focus ring is locked securely.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-pose-calibration",
    section: "nodes",
    title: "Pose Estimation, PnP & Camera Calibration",
    lead: "Single-tag IPPE square PnP, multi-tag field bundle solving, RANSAC outlier rejection, and reprojection residual diagnostics.",
    keywords: ["pnp", "pose", "multi_tag_pose", "calibration.pnp", "pnp_ransac", "pnp_refine", "pnp_square", "reprojection_residuals", "ambiguity"],
    sections: [
      {
        id: "pose-catalog",
        heading: "Pose & Calibration Operator Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:aruco.pose</code></td><td><code>detections, intrinsics → poses</code></td><td>Solves per-tag camera-to-tag 6-DOF pose using planar square IPPE and outputs pose ambiguity ratio.</td></tr>
      <tr><td><code>eidos:aruco.multi_tag_pose</code></td><td><code>detections, field_layout, intrinsics, extrinsics → robot_pose</code></td><td>Jointly optimizes 6-DOF field-to-robot pose across all visible AprilTags simultaneously — eliminates single-tag flip ambiguity.</td></tr>
      <tr><td><code>eidos:calibration.pnp</code></td><td><code>obj_pts, img_pts, intrinsics → pose</code></td><td>General Perspective-n-Point 3D pose solver for arbitrary non-planar 3D landmark sets.</td></tr>
      <tr><td><code>eidos:calibration.pnp_square</code></td><td><code>corners, tag_size, intrinsics → pose_a, pose_b, ambiguity</code></td><td>Specialized analytical IPPE-Square solver returning both planar solutions and their reprojection error ratio.</td></tr>
      <tr><td><code>eidos:calibration.pnp_ransac</code></td><td><code>obj_pts, img_pts, intrinsics → pose, inliers</code></td><td>Outlier-resistant RANSAC PnP for noisy 3D-to-2D feature correspondences in visual SLAM.</td></tr>
      <tr><td><code>eidos:calibration.pnp_refine</code></td><td><code>pose, obj_pts, img_pts, intrinsics → pose</code></td><td>Non-linear Levenberg-Marquardt refinement minimizing squared pixel reprojection error.</td></tr>
      <tr><td><code>eidos:calibration.reprojection_residuals</code></td><td><code>pose, obj_pts, img_pts, intrinsics → rms_px</code></td><td>Computes exact per-point and mean pixel reprojection residuals for live quality gating.</td></tr>
      <tr><td><code>eidos:calibration.camera</code> / <code>calibration.config</code></td><td><code>charuco_frames → intrinsics</code></td><td>Solves Zhang pinhole intrinsics (<code>fx, fy, cx, cy</code>) and Brown-Conrady distortion (<code>k1, k2, p1, p2, k3</code>).</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "pose-tuning-failures",
        heading: "PnP Tuning, µs Execution Budget & Failure Modes",
        html: `
<p><strong>Expected Execution Budget:</strong> Single-tag IPPE-Square (<code>eidos:aruco.pose</code>) runs in <code>18–35 µs</code> per tag; <code>eidos:aruco.multi_tag_pose</code> (2–6 tags with Levenberg-Marquardt refinement) runs in <code>75–180 µs</code>; <code>eidos:calibration.reprojection_residuals</code> adds <code>8–15 µs</code>.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>max_ambiguity</code></td><td><code>0.20</code></td><td><code>0.15 – 0.25</code></td><td>Ratio of best-to-second IPPE reprojection error. Above <code>0.25</code>, single-tag solutions can mirror-flip ±40–180° in yaw.</td></tr>
      <tr><td><code>tag_size_m</code></td><td><code>0.1651 m</code> (6.5 in)</td><td>Match season manual</td><td>Exact black-square edge length in meters. A 5% error scales every distance reading by 5% linearly.</td></tr>
      <tr><td><code>max_reproj_rms_px</code></td><td><code>2.5 px</code></td><td><code>1.2 – 3.0 px</code></td><td>Rejects warped or partially occluded tag observations before multi-tag bundle optimization.</td></tr>
      <tr><td><code>ransac_reproj_px</code></td><td><code>3.0 px</code></td><td><code>2.0 – 4.5 px</code></td><td>Inlier pixel threshold for <code>pnp_ransac</code> in visual odometry and multi-landmark localization.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Root Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td>Robot pose snaps 2–4 m sideways when viewing only 1 tag head-on</td><td>Single-tag planar IPPE flip ambiguity near 0° incidence</td><td>Gate single tags in <code>multi_tag_pose</code> and PDLib with <code>ambiguity &le; 0.20</code>, or fuse with <code>eidos:localization.imu_fuse</code> to pick the yaw-consistent branch.</td></tr>
      <tr><td>Reported robot Z floats 15–30 cm above/below the carpet</td><td>Camera pitch/roll extrinsic mount angle off by 2–5°</td><td>Re-measure camera pitch relative to flat chassis floor in Atlas <em>Results → 3D Field &amp; Localization</em> (Robot Space) and verify Z reads <code>0.00 ± 0.04 m</code> at 2 m range.</td></tr>
      <tr><td>Distance reads 10% too far across all ranges</td><td>Wrong <code>tag_size_m</code> or uncalibrated focal length (<code>fx, fy</code>)</td><td>Confirm <code>0.1651 m</code> (6.5&quot;) tag width and complete a &lt;0.35 px ChArUco calibration in Atlas.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-stereo-depth",
    section: "nodes",
    title: "Stereo Vision & Depth Maps",
    lead: "Split side-by-side stereo feeds, compute metric disparity via Semi-Global Block Matching (SGBM), or estimate keyframe monocular depth.",
    keywords: ["stereo", "depth", "sgbm", "disparity", "split_sbs", "mono_keyframe", "point cloud", "baseline", "metric"],
    sections: [
      {
        id: "stereo-nodes",
        heading: "Stereo & Depth Operator Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Key Parameters &amp; Notes</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:stereo.split_sbs</code></td><td><code>frame → left, right</code></td><td>Splits a single side-by-side stereo camera frame (e.g., <code>2560×720</code>) into synchronized <code>1280×720</code> left and right frames with optional <code>swap_lr</code> and <code>crop_px</code> seam trim.</td></tr>
      <tr><td><code>eidos:depth.stereo</code></td><td><code>left, right → depth</code></td><td>Lightweight block-matching stereo disparity solver optimized for fast obstacle distance checks.</td></tr>
      <tr><td><code>eidos:depth.stereo_sgbm</code></td><td><code>left, right, orientation → depth, map</code></td><td>Semi-Global Block Matching (SGBM) producing clean metric depth maps and 3D obstacle point clouds (<code>num_disparities</code>: 16–160, <code>max_depth_m</code>: 1–15 m).</td></tr>
      <tr><td><code>eidos:depth.mono_keyframe</code></td><td><code>frame, orientation → depth, pose</code></td><td>Monocular multi-view keyframe depth estimator using robot motion parallax (<code>min_parallax_px</code>, <code>max_depth_m</code>).</td></tr>
    </tbody>
  </table>
</div>`,
        media: [
          {
            file: "demo-depth-split.gif",
            alt: "Inspect live 2D Turbo depth and 3D depth point cloud inside the unified Results workspace",
            caption: "Walkthrough — Inspect the live 2D Turbo Depth Map and 3D Depth point cloud directly inside the unified Results scene.",
            badge: "Walkthrough · Live Depth",
          },
        ],
        visual: {
          id: "stereoSlam",
          caption: "Figure 12 — Side-by-side stereo splitting and SGBM disparity on the picture as it comes (not rectified yet), and the 3D map.",
        },
      },
      {
        id: "stereo-tuning-failures",
        heading: "Stereo SGBM Parameter Tuning, µs Budget & Failure Modes",
        html: `
<p><strong>Expected Execution Budget:</strong> <code>eidos:stereo.split_sbs</code> uses <code>160–240 µs</code> (zero-copy stride split on aligned frames); <code>eidos:depth.stereo_sgbm</code> at <code>640×360</code> with <code>num_disparities: 64</code> uses <code>3,800–5,400 µs</code> (jumping to <code>11,000+ µs</code> at <code>1280×720</code> or <code>num_disparities: 128</code>).</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>num_disparities</code></td><td><code>64</code></td><td><code>48 – 128</code> (multiple of 16)</td><td>Sets minimum measurable range (<code>Z_min = f·B / num_disparities</code>). Higher values see closer obstacles but scale compute linearly.</td></tr>
      <tr><td><code>block_size</code></td><td><code>5</code></td><td><code>3 – 9</code> (odd)</td><td>Correlation window. <code>5</code> preserves sharp robot bumper edges; <code>7–9</code> smooths textureless field walls at the cost of fatter obstacle silhouettes.</td></tr>
      <tr><td><code>uniqueness_ratio</code></td><td><code>12</code></td><td><code>8 – 20</code></td><td>Minimum percent margin by which the winning disparity must beat the runner-up. Higher values eliminate false floating speckles on glossy polycarbonate.</td></tr>
      <tr><td><code>speckle_window_size</code></td><td><code>100 px</code></td><td><code>60 – 200 px</code></td><td>Discards tiny isolated disparity islands smaller than this pixel area.</td></tr>
      <tr><td><code>max_depth_m</code></td><td><code>6.0 m</code></td><td><code>3.5 – 8.0 m</code></td><td>Clips noisy far-field pixels where stereo depth variance grows as <code>Z²</code>.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Root Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td>Depth map is mostly black/invalid even on textured obstacles</td><td>Left and right eyes swapped (<code>swap_lr</code>) or missing stereo epipolar rectification</td><td>Toggle <code>swap_lr: 1</code> on <code>eidos:stereo.split_sbs</code> and verify stereo calibration baseline is positive in Atlas.</td></tr>
      <tr><td>Ghost obstacle points float in mid-air near shiny metal trusses</td><td><code>uniqueness_ratio</code> too low or specular reflections violating epipolar consistency</td><td>Raise <code>uniqueness_ratio</code> to <code>15–18</code> and enable <code>speckle_window_size: 120</code>.</td></tr>
      <tr><td>Stereo frame rate drops below 30 FPS</td><td>Running SGBM at full <code>1280×720</code> with <code>num_disparities: 128</code></td><td>Insert <code>eidos:geometry.resize</code> to <code>640×360</code> per eye and cap <code>num_disparities: 64</code>.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-3d-slam",
    section: "nodes",
    title: "3D Reconstruction, Dense Mapping & SLAM",
    lead: "Fuse keyframe depth clouds and IMU-anchored poses into persistent 3D occupancy maps streamed live to Atlas Field & Robot Space.",
    keywords: ["3d", "slam", "mapping", "dense.map", "mapping.live_map", "reconstruction", "voxel", "point cloud", "obstacle"],
    sections: [
      {
        id: "slam-nodes",
        heading: "3D Mapping & Reconstruction Operators",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:dense.map</code></td><td><code>depth, pose, intrinsics → cloud</code></td><td>Back-projects valid metric depth pixels into filtered 3D point clouds with ground-plane clipping and voxel downsampling.</td></tr>
      <tr><td><code>eidos:mapping.live_map</code></td><td><code>cloud, robot_pose → map</code></td><td>Accumulates robot-relative depth clouds into a rolling spatial voxel map anchored in Field Space or Robot Space for dynamic obstacle avoidance.</td></tr>
      <tr><td><code>eidos:reconstruction.tsdf_fuse</code></td><td><code>depth, pose → surface</code></td><td>Integrates sequential depth frames into a truncated signed distance field to smooth stereo sensor noise into clean obstacle surfaces.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-callout"><strong>Tip for FRC Obstacle Detection:</strong> Set a carpet floor clip at <code>z &gt; 0.08 m</code> and ceiling clip at <code>z &lt; 1.8 m</code> inside <code>eidos:dense.map</code> so arena trusses and field carpet never trigger false obstacle hits.</div>`,
      },
    ],
  },
  {
    id: "nodes-motion-tracking",
    section: "nodes",
    title: "Motion, Optical Flow & Object Tracking (12 Nodes)",
    lead: "Detect moving robots, airborne game pieces, and optical flow vectors using all 12 built-in Eidos motion operators.",
    keywords: ["motion", "optical flow", "block_flow", "sparse_flow", "background", "frame_difference", "scene_change", "trail", "heat_map"],
    sections: [
      {
        id: "motion-catalog",
        heading: "All 12 `eidos:motion.*` Operators",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Description &amp; Use Case</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:motion.frame_difference</code></td><td>Signed difference between consecutive frames for fast motion onset detection.</td></tr>
      <tr><td><code>eidos:motion.absolute_difference</code></td><td>Unsigned pixel-wise delta between current and reference frames.</td></tr>
      <tr><td><code>eidos:motion.threshold_difference</code></td><td>Binarizes frame deltas directly into a moving-object <code>Mask</code>.</td></tr>
      <tr><td><code>eidos:motion.running_average_background</code></td><td>Exponentially weighted adaptive background model separating static field walls from moving robots.</td></tr>
      <tr><td><code>eidos:motion.running_variance_background</code></td><td>Per-pixel statistical background variance model rejecting flickering arena LEDs or shadows.</td></tr>
      <tr><td><code>eidos:motion.regions</code></td><td>Extracts bounding boxes and centroids of active motion clusters.</td></tr>
      <tr><td><code>eidos:motion.scene_change</code></td><td>Emits a boolean trigger when global frame energy jumps (e.g., robot collision or camera occlusion).</td></tr>
      <tr><td><code>eidos:motion.sparse_flow</code></td><td>Lucas-Kanade pyramidal optical flow tracking Shi-Tomasi / FAST features between frames.</td></tr>
      <tr><td><code>eidos:motion.block_flow</code></td><td>Dense grid block-matching motion vectors ideal for estimating fast robot velocity over carpet texture.</td></tr>
      <tr><td><code>eidos:motion.heat_map_fade</code></td><td>Accumulates decaying motion density heatmaps for pit practice traffic analysis.</td></tr>
      <tr><td><code>eidos:motion.highlight</code> / <code>motion.trail</code></td><td>Renders highlighted moving silhouettes and fading motion-history trails onto debug video streams.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-fusion-sensors",
    section: "nodes",
    title: "Localization Fusion & Hardware Sensors",
    lead: "Fuse local AprilTag poses, external Limelight/PhotonVision/Orion poses, and live Lemnos IMU, power, thermal, and LED resources.",
    keywords: ["fusion", "imu_fuse", "multi_pose_fuse", "lemnos.imu", "lemnos.orientation", "lemnos.magnetometer", "lemnos.power", "lemnos.thermal", "lemnos.lights", "lemnos.read", "lemnos.write"],
    sections: [
      {
        id: "fusion-nodes",
        heading: "Localization Fusion Operators",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Behavior &amp; Parameters</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:localization.imu_fuse</code></td><td><code>pose, orientation → robot_pose</code></td><td>Fuses single-camera vision pose with high-rate Lemnos IMU orientation to eliminate yaw jitter and smoothly coast across 1–4 frame occlusions.</td></tr>
      <tr><td><code>eidos:localization.multi_pose_fuse</code></td><td><code>primary_pose, external_pose, imu → robot_pose</code></td><td>Inverse-variance 6-DOF pose fusion combining local AprilTags, peer Orion Raze boards, Limelight MegaTag2, and PhotonVision with <code>vision_weight</code>, <code>imu_weight</code>, and <code>max_age_ms</code> staleness rejection.</td></tr>
    </tbody>
  </table>
</div>`,
        visual: {
          id: "multiSourceFusion",
          caption: "Figure 13 — Multi-camera + external NT4/Orion + Lemnos IMU 6-DOF fusion architecture.",
        },
      },
      {
        id: "lemnos-nodes",
        heading: "All 9 `lemnos.*` Hardware Sensor & Actuator Nodes",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Outputs / Inputs</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>lemnos.imu</code></td><td>Out: <code>accel</code>, <code>gyro</code></td><td>Raw 3-axis linear acceleration (m/s²) and angular velocity (rad/s) in FLU.</td></tr>
      <tr><td><code>lemnos.orientation</code></td><td>Out: <code>orientation: Pose</code></td><td>Hardware-fused board quaternion and roll/pitch/yaw heading.</td></tr>
      <tr><td><code>lemnos.magnetometer</code></td><td>Out: <code>mag: Scalar</code></td><td>3-axis magnetic field vector for drift stabilization when far from motor magnets.</td></tr>
      <tr><td><code>lemnos.power</code></td><td>Out: <code>volts</code>, <code>watts</code></td><td>Live supply bus voltage and board power draw telemetry for brownout monitoring.</td></tr>
      <tr><td><code>lemnos.thermal</code></td><td>Out: <code>temp_c: Scalar</code></td><td>Real-time board temperature in °C.</td></tr>
      <tr><td><code>lemnos.lights</code></td><td>In: <code>trigger: Bool</code></td><td>Triggers Raze's 16-LED ring directly from pipeline detections (e.g., solid green on AprilTag lock).</td></tr>
      <tr><td><code>lemnos.read</code> / <code>lemnos.write</code> / <code>lemnos.catalog</code></td><td>Dynamic scalar/pose/bool</td><td>Generic typed access to any Lemnos sensor, actuator, or hardware inventory channel advertised by the board.</td></tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "fusion-tuning-failures",
        heading: "Fusion Parameters, µs Budget & Failure Modes",
        html: `
<p><strong>Expected Execution Budget:</strong> <code>lemnos.orientation</code> and <code>lemnos.imu</code> read lock-free shared-memory snapshots in <code>15–30 µs</code>; <code>eidos:localization.imu_fuse</code> executes in <code>35–60 µs</code>; <code>eidos:localization.multi_pose_fuse</code> across 3–4 sources runs in <code>65–130 µs</code>.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>vision_weight</code></td><td><code>0.75</code></td><td><code>0.60 – 0.90</code></td><td>Weight placed on multi-tag vision updates relative to prior fused state; lower values smooth jitter at the cost of ~15 ms extra settling lag.</td></tr>
      <tr><td><code>imu_weight</code></td><td><code>0.85</code></td><td><code>0.75 – 0.95</code></td><td>Controls how strongly Lemnos IMU orientation dominates heading during single-tag frames and high-speed turns.</td></tr>
      <tr><td><code>max_age_ms</code></td><td><code>200 ms</code></td><td><code>100 – 250 ms</code></td><td>Rejects stale external NT4/Orion poses so a disconnected peer camera never drags the fused pose backward.</td></tr>
      <tr><td><code>outlier_gate_m</code></td><td><code>1.5 m</code></td><td><code>0.8 – 2.5 m</code></td><td>Mahalanobis / Euclidean jump gate rejecting wild single-camera outlier poses when ≥1 other source agrees with IMU prediction.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Symptom</th><th>Root Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td>Fused pose drifts steadily sideways when no tags are visible</td><td><code>imu_fuse</code> coasting without wheel odometry</td><td>Always feed fused vision poses into WPILib <code>SwerveDrivePoseEstimator</code> on the robot controller rather than relying on vision-only dead reckoning.</td></tr>
      <tr><td>Yaw oscillates ±10° between local Raze and peer Limelight/PhotonVision</td><td>Extrinsic camera-to-robot yaw mount offsets disagree between boards</td><td>Verify every camera's mount transform uses the same WPILib FLU robot center origin (<code>+X</code> forward, <code>+Y</code> left, <code>+Z</code> up).</td></tr>
      <tr><td>External NT4 source stops updating mid-match</td><td><code>max_age_ms</code> exceeded due to Wi-Fi / switch congestion</td><td>Wire all vision boards over dedicated Ethernet switch on the robot and check link telemetry in Atlas <em>System ▾ → Logs</em> &amp; <em>Network &amp; NT4</em>.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-draw-export",
    section: "nodes",
    title: "Drawing Overlays & JSON Exporters (10 Nodes)",
    lead: "Annotate driver-station streams with detections, 3D pose axes, flow vectors, and heatmaps, or export compact JSON clouds.",
    keywords: ["draw", "overlay", "draw.detections", "draw.pose_axes", "draw.contours", "draw.flow_vectors", "draw.heat_map", "export.depth_json", "export.map_json"],
    sections: [
      {
        id: "draw-export-catalog",
        heading: "All 8 `eidos:draw.*` + 2 `eidos:export.*` Operators",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:draw.detections</code></td><td>Draws AprilTag IDs, corner boxes, confidence badges, and target crosshairs onto preview frames.</td></tr>
      <tr><td><code>eidos:draw.pose_axes</code></td><td>Projects RGB 3D FLU coordinate axes (<code>X=Red, Y=Green, Z=Blue</code>) directly onto detected tags or objects.</td></tr>
      <tr><td><code>eidos:draw.contours</code></td><td>Outlines filtered contours, convex hulls, and centroids for game-piece debugging.</td></tr>
      <tr><td><code>eidos:draw.component_bounds</code></td><td>Renders labeled bounding boxes around connected components.</td></tr>
      <tr><td><code>eidos:draw.flow_vectors</code></td><td>Overlays sparse or dense optical-flow velocity arrows onto the live stream.</td></tr>
      <tr><td><code>eidos:draw.heat_map</code> / <code>draw.label_map</code></td><td>Colorizes depth maps, motion density maps, or connected-component IDs with perceptually uniform colormaps.</td></tr>
      <tr><td><code>eidos:draw.primitives</code></td><td>Draws custom HUD reticles, intake alignment guide rails, and shooter range markers.</td></tr>
      <tr><td><code>eidos:export.depth_json</code></td><td>Serializes compact inverse-depth <code>grid_b64</code> grids (up to <code>200×150</code> = <code>30,000</code> points/frame) with camera intrinsics (<code>fx</code>, <code>fy</code>, <code>cx</code>, <code>cy</code>) and optional <code>world_from_cam</code> transform for zero-alloc unprojection into Atlas's unified <strong>Results</strong> 3D Depth layer and 2D Turbo Depth preview.</td></tr>
      <tr><td><code>eidos:export.map_json</code></td><td>Publishes incremental 3D reconstruction voxel/point maps for Atlas's unified <strong>Results</strong> 3D Map layer.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-recipes",
    section: "nodes",
    title: "Worked FRC Pipeline Recipes (4 Complete Graphs)",
    lead: "End-to-end production Daedalus/Eidos multi-node pipeline blueprints with µs execution budgets, field-tested parameter tuning tables, and failure diagnostics.",
    keywords: [
      "recipes",
      "examples",
      "apriltag",
      "game piece",
      "intake",
      "mixed fleet",
      "limelight",
      "photonvision",
      "stereo",
      "3d",
      "obstacle",
      "proximity",
      "turret",
      "aiming",
      "hsv",
      "classifier",
      "budget",
    ],
    sections: [
      {
        id: "recipe-1-apriltag",
        heading: "Recipe 1 — High-Speed Tracked AprilTag + Multi-Tag Field Pose (100 FPS)",
        html: `
<p>The standard competition localization graph for every primary Raze camera on a swerve or tank drivetrain. Combines global-shutter capture, temporal ROI tracking (<code>eidos:detectors.aruco_tracked</code>), multi-tag bundle optimization (<code>eidos:aruco.multi_tag_pose</code>), reprojection residual quality gating, Lemnos IMU heading fusion, and instant LED lock feedback.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Capture</td><td><code>styx.camera_source</code> (1280×800@100)</td><td><code>150 µs</code></td><td>DMA handoff with hardware shutter <code>capture_ns</code></td></tr>
      <tr><td>2. Grayscale</td><td><code>eidos:color.to_luma</code></td><td><code>220 µs</code></td><td>Skipped automatically if sensor streams native Y8 mono</td></tr>
      <tr><td>3. Detection</td><td><code>eidos:detectors.aruco_tracked</code></td><td><code>1,650 µs</code> (tracked) / <code>3,400 µs</code> (full)</td><td>ROI tracking runs 5 of every 6 frames; full scan every 6th</td></tr>
      <tr><td>4. Pose + Residuals</td><td><code>aruco.multi_tag_pose</code> + <code>reprojection_residuals</code></td><td><code>145 µs</code></td><td>Joint LM bundle solve across all visible tags</td></tr>
      <tr><td>5. IMU Fusion + LED</td><td><code>lemnos.orientation</code> + <code>imu_fuse</code> + <code>lemnos.lights</code></td><td><code>75 µs</code></td><td>Lock-free IMU read + inverse-variance yaw fusion</td></tr>
      <tr><td>6. HUD Overlay</td><td><code>eidos:draw.pose_axes</code></td><td><code>240 µs</code></td><td>Zero cost (<code>0 µs</code>) when no preview stream is open</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end (10,000 µs available @ 100 FPS)</strong></td><td><strong><code>~2,480 µs</code> (tracked) / <code>~4,230 µs</code> (full)</strong></td><td><strong>&gt;57% CPU headroom on worst-case scan frames</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>cam.exposure_us</code></td><td><code>2000 µs</code></td><td><code>1400 – 2600 µs</code></td><td>Freezes AprilTag edges at 4.5 m/s linear and 360°/s spin; raise <code>gain_db</code> instead of exposure in dim gyms.</td></tr>
      <tr><td><code>cam.gain_db</code></td><td><code>5.0 dB</code></td><td><code>2.0 – 10.0 dB</code></td><td>Compensates brightness without introducing shutter blur.</td></tr>
      <tr><td><code>tags.track_pad_px</code></td><td><code>48 px</code></td><td><code>40 – 72 px</code></td><td>Search margin around last-frame tag bbox; wider prevents losing lock during violent swerve defense bumps.</td></tr>
      <tr><td><code>tags.full_scan_interval</code></td><td><code>6</code></td><td><code>4 – 8</code> frames</td><td>Lower discovers newly visible tags faster when turning corners; higher maximizes steady-state FPS headroom.</td></tr>
      <tr><td><code>tags.hamming_max</code></td><td><code>1</code></td><td><code>0 – 1</code></td><td>Corrects 1-bit decode noise at 4–6 m range while keeping false-positive ID rate near zero.</td></tr>
      <tr><td><code>pnp.max_ambiguity</code></td><td><code>0.20</code></td><td><code>0.15 – 0.22</code></td><td>Drops ambiguous single-tag planar flips before they reach <code>imu_fuse</code> or WPILib.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td>Single-tag pose snaps 180° when crossing dead-center of a Hub/Trench tag</td><td>Elastic pose flickers symmetrically across tag normal</td><td>Ensure <code>pnp.max_ambiguity &le; 0.20</code>, wire <code>imu.orientation</code> into <code>imu_fuse</code>, and keep robot-side single-tag theta std-dev at <code>999.0</code>.</td></tr>
      <tr><td>Tag count drops to 0 during 4 m/s auto paths</td><td><code>reproj_rms_px</code> spikes &gt;3.5 px right before dropout</td><td>Verify manual exposure is locked (&le;2000 µs) and bump <code>tags.track_pad_px</code> to <code>64</code>.</td></tr>
      <tr><td>Multi-tag pose disagrees with tape-measured field position by 15–25 cm</td><td>Consistent offset in Robot X/Y regardless of which tag is seen</td><td>Re-check camera-to-robot FLU mount translation and pitch in Atlas <em>Results → 3D Field &amp; Localization</em> (Robot Space); verify active season field layout JSON.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Recipe 1 — Complete Tracked AprilTag + Multi-Tag Field Pose Blueprint",
          tabs: [
            {
              lang: "json",
              label: "Graph Blueprint",
              code: `{
  "name": "comp-apriltag-imu",
  "nodes": [
    { "id": "cam",    "op": "styx.camera_source",                  "params": { "mode": "1280x800@100", "exposure_us": 2000, "gain_db": 5.0 } },
    { "id": "luma",   "op": "eidos:color.to_luma" },
    { "id": "tags",   "op": "eidos:detectors.aruco_tracked",       "params": { "family": "tag36h11", "hamming_max": 1, "decimate": 1.0, "min_perimeter_px": 42, "decision_margin_min": 30.0, "track_pad_px": 48, "full_scan_interval": 6 } },
    { "id": "pnp",    "op": "eidos:aruco.multi_tag_pose",          "params": { "tag_size_m": 0.1651, "max_ambiguity": 0.20, "max_reproj_rms_px": 2.5 } },
    { "id": "resid",  "op": "eidos:calibration.reprojection_residuals" },
    { "id": "imu",    "op": "lemnos.orientation" },
    { "id": "fuse",   "op": "eidos:localization.imu_fuse",         "params": { "vision_weight": 0.80, "imu_weight": 0.88 } },
    { "id": "leds",   "op": "lemnos.lights" },
    { "id": "hud",    "op": "eidos:draw.pose_axes" }
  ],
  "edges": [
    ["cam.frame",        "luma.frame"],
    ["luma.frame",       "tags.frame"],
    ["tags.detections",  "pnp.detections"],
    ["pnp.robot_pose",   "resid.pose"],
    ["tags.detections",  "resid.img_pts"],
    ["pnp.robot_pose",   "fuse.pose"],
    ["imu.orientation",  "fuse.orientation"],
    ["tags.has_target",  "leds.trigger"],
    ["cam.frame",        "hud.frame"],
    ["fuse.robot_pose",  "hud.pose"]
  ],
  "published_outputs": {
    "tag_count":     "tags.count",
    "reproj_rms_px": "resid.rms_px",
    "has_target":    "tags.has_target"
  }
}`,
            },
          ],
        },
      },
      {
        id: "recipe-2-gamepiece",
        heading: "Recipe 2 — Intake Game-Piece Detector with Custom Outputs",
        html: `
<p>Tracks bright game pieces in the floor zone ahead of the intake and publishes <code>piece_tx_deg</code>, <code>piece_ty_deg</code>, <code>piece_area</code>, and <code>piece_locked</code> directly to PDLib <code>PortSignal</code> and NT4 at 100 FPS.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Capture + Floor ROI</td><td><code>styx.camera_source</code> + <code>eidos:geometry.crop</code></td><td><code>280 µs</code></td><td>Crops top 35% (arena stands/lights), cutting pixel count by 35%</td></tr>
      <tr><td>2. HSV Mask</td><td><code>eidos:color.convert</code> + <code>eidos:color.mask</code></td><td><code>620 µs</code></td><td>Vectorized RGB→HSV + circular hue threshold</td></tr>
      <tr><td>3. Binary Cleanup</td><td><code>mask.morphology</code> (open 5×5) + <code>remove_small_holes</code></td><td><code>410 µs</code></td><td>Removes carpet speckles and specular pinholes</td></tr>
      <tr><td>4. Contour Ranking</td><td><code>contour.find</code> + <code>contour.filter</code> + <code>contour.largest</code></td><td><code>340 µs</code></td><td>Filters by area, aspect ratio, and solidity</td></tr>
      <tr><td>5. Debug Overlay</td><td><code>eidos:draw.contours</code></td><td><code>190 µs</code></td><td>Skipped when no live stream is active</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end (10,000 µs @ 100 FPS)</strong></td><td><strong><code>~1,840 µs</code></strong></td><td><strong>Sustains full 100 FPS with &gt;80% headroom</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>crop.y_min_pct</code></td><td><code>35%</code></td><td><code>25% – 50%</code></td><td>Masks out alliance walls, driver stations, and overhead LEDs that share game-piece hues.</td></tr>
      <tr><td><code>mask.h / s / v</code></td><td><code>h:[6,26], s:[130,255], v:[80,255]</code></td><td>Calibrate on venue carpet</td><td>Lower <code>s</code> recovers shadowed pieces; raising <code>s</code> blocks tan wood or warm arena lighting.</td></tr>
      <tr><td><code>clean.kernel</code></td><td><code>5</code></td><td><code>3 – 7</code></td><td>5×5 open deletes thin floor tape reflections without erasing distant pieces at 3.5 m.</td></tr>
      <tr><td><code>filter.min_area</code></td><td><code>350 px²</code></td><td><code>200 – 900 px²</code></td><td>Controls max acquisition range vs. false-trigger immunity.</td></tr>
      <tr><td><code>filter.min_solidity</code></td><td><code>0.65</code></td><td><code>0.55 – 0.80</code></td><td>Rejects jagged reflections and partial bumper cutouts while passing solid/ring pieces.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td>Robot chases orange safety vests or alliance signage</td><td><code>piece_locked</code> stays true with high <code>ty_deg</code> near horizon</td><td>Increase <code>crop.y_min_pct</code> to clip above the field carpet horizon and add <code>aspect_ratio</code> bounds in <code>contour.filter</code>.</td></tr>
      <tr><td>Two adjacent game pieces merge into one huge centroid between them</td><td>Intake drives straight into the gap between two pieces</td><td>Insert <code>eidos:mask.distance_transform</code> + <code>eidos:mask.watershed_prep</code> before <code>contour.find</code> or rank by lowest-Y (closest) contour.</td></tr>
      <tr><td>Target flickers under overhead stadium glare</td><td>White specular hotspot splits the game-piece mask in half</td><td>Drop <code>cam.exposure_us</code> to <code>1600 µs</code> and increase <code>fill.max_area</code> to <code>400</code> on <code>remove_small_holes</code>.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Recipe 2 — HSV + Morphology + Contour Ranking Blueprint",
          tabs: [
            {
              lang: "json",
              label: "Graph Blueprint",
              code: `{
  "name": "intake-gamepiece",
  "nodes": [
    { "id": "cam",     "op": "styx.camera_source",            "params": { "mode": "1280x800@100", "exposure_us": 2000, "gain_db": 2.0 } },
    { "id": "crop",    "op": "eidos:geometry.crop",           "params": { "y_min_pct": 35, "y_max_pct": 100 } },
    { "id": "hsv",     "op": "eidos:color.convert",           "params": { "to": "hsv" } },
    { "id": "mask",    "op": "eidos:color.mask",              "params": { "h": [6, 26], "s": [130, 255], "v": [80, 255] } },
    { "id": "clean",   "op": "eidos:mask.morphology",         "params": { "op": "open", "kernel": 5 } },
    { "id": "fill",    "op": "eidos:mask.remove_small_holes", "params": { "max_area": 240 } },
    { "id": "blobs",   "op": "eidos:contour.find" },
    { "id": "filter",  "op": "eidos:contour.filter",          "params": { "min_area": 350, "max_area": 180000, "min_solidity": 0.65, "aspect_min": 0.5, "aspect_max": 2.2 } },
    { "id": "best",    "op": "eidos:contour.largest" },
    { "id": "overlay", "op": "eidos:draw.contours" }
  ],
  "edges": [
    ["cam.frame",      "crop.frame"],
    ["crop.frame",     "hsv.frame"],
    ["hsv.frame",      "mask.frame"],
    ["mask.mask",      "clean.mask"],
    ["clean.mask",     "fill.mask"],
    ["fill.mask",      "blobs.mask"],
    ["blobs.contours", "filter.contours"],
    ["filter.contours","best.contours"],
    ["crop.frame",     "overlay.frame"],
    ["filter.contours","overlay.contours"]
  ],
  "published_outputs": {
    "piece_tx_deg": "best.tx_deg",
    "piece_ty_deg": "best.ty_deg",
    "piece_area":   "best.area_pct",
    "piece_locked": "best.found"
  }
}`,
            },
          ],
        },
      },
      {
        id: "recipe-3-mixed-fleet",
        heading: "Recipe 3 — Mixed-Fleet Raze + Limelight + Prometheus PhotonVision Fusion",
        html: `
<p>Runs on your primary Raze or WPILib SystemCore to combine local AprilTags with a peer Raze over Orion plus an existing Limelight or Prometheus PhotonVision unit over NT4 into one unified, staleness-gated 6-DOF pose.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Local Vision</td><td><code>styx.camera_source</code> + <code>aruco_tracked</code> + <code>multi_tag_pose</code></td><td><code>2,100 µs</code></td><td>Primary local board AprilTag solve</td></tr>
      <tr><td>2. External Ingest</td><td><code>nt4_limelight_source</code> + <code>nt4_photonvision_source</code> + <code>orion_pose_source</code></td><td><code>110 µs</code></td><td>Non-blocking lock-free snapshot reads from background I/O threads</td></tr>
      <tr><td>3. Shared IMU</td><td><code>helios.orion_imu_source</code></td><td><code>30 µs</code></td><td>SystemCore or primary Raze fused quaternion</td></tr>
      <tr><td>4. Cascaded Fusion</td><td>2× <code>eidos:localization.multi_pose_fuse</code></td><td><code>150 µs</code></td><td>Inverse-variance 6-DOF fusion + outlier rejection</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end</strong></td><td><strong><code>~2,390 µs</code> (tracked) / <code>~4,150 µs</code> (full)</strong></td><td><strong>Zero blocking on offline peers</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>limelight.min_tags</code></td><td><code>1</code></td><td><code>1 – 2</code></td><td>Set to <code>2</code> when Limelight is mounted high/rear and only trusted for multi-tag corrections.</td></tr>
      <tr><td><code>fuse_*.vision_weight</code></td><td><code>0.75</code></td><td><code>0.65 – 0.85</code></td><td>Balances fast convergence against jitter smoothing across heterogeneous cameras.</td></tr>
      <tr><td><code>fuse_*.max_age_ms</code></td><td><code>200 ms</code></td><td><code>100 – 220 ms</code></td><td>Excludes stalled Ethernet/NT4 feeds so a rebooting camera never anchors the fused pose in the past.</td></tr>
      <tr><td><code>fuse_*.outlier_gate_m</code></td><td><code>1.5 m</code></td><td><code>0.9 – 2.0 m</code></td><td>Drops any single peer that disagrees with the consensus cluster by more than the gate radius.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td>Fused pose bounces 30–50 cm back and forth whenever two cameras see tags simultaneously</td><td>Sawtooth X/Y trace in AdvantageScope / Elastic</td><td>One camera's robot-to-camera extrinsic translation or yaw sign is inverted; verify each board independently in Atlas <em>Results → 3D Field &amp; Localization</em> first.</td></tr>
      <tr><td>External NT4 camera never contributes to fused pose</td><td>Peer tag count stays 0 in Daedalus metrics</td><td>Verify NT4 table name (<code>limelight</code> vs <code>limelight-front</code>) and confirm board is pointed at the roboRIO / SystemCore NT4 server IP.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Recipe 3 — Multi-Source 6-DOF Fusion Blueprint",
          tabs: [
            {
              lang: "json",
              label: "Graph Blueprint",
              code: `{
  "name": "mixed-fleet-fusion",
  "nodes": [
    { "id": "local_cam",  "op": "styx.camera_source",             "params": { "mode": "1280x800@100", "exposure_us": 2000, "gain_db": 5.0 } },
    { "id": "local_luma", "op": "eidos:color.to_luma" },
    { "id": "local_tags", "op": "eidos:detectors.aruco_tracked",  "params": { "family": "tag36h11", "hamming_max": 1 } },
    { "id": "local_pnp",  "op": "eidos:aruco.multi_tag_pose",     "params": { "max_ambiguity": 0.20 } },
    { "id": "limelight",  "op": "helios.nt4_limelight_source",    "params": { "table": "limelight", "min_tags": 1, "max_ambiguity": 0.22 } },
    { "id": "photon",     "op": "helios.nt4_photonvision_source", "params": { "camera_name": "rear_cam", "max_ambiguity": 0.20 } },
    { "id": "peer_raze",  "op": "helios.orion_pose_source",       "params": { "peer_id": "raze-left", "topic": "detections" } },
    { "id": "imu",        "op": "helios.orion_imu_source",        "params": { "peer_id": "systemcore" } },
    { "id": "fuse_ab",    "op": "eidos:localization.multi_pose_fuse", "params": { "vision_weight": 0.75, "imu_weight": 0.85, "max_age_ms": 180, "outlier_gate_m": 1.4 } },
    { "id": "fuse_cd",    "op": "eidos:localization.multi_pose_fuse", "params": { "vision_weight": 0.75, "imu_weight": 0.85, "max_age_ms": 180, "outlier_gate_m": 1.4 } },
    { "id": "fuse_all",   "op": "eidos:localization.multi_pose_fuse", "params": { "vision_weight": 0.80, "imu_weight": 0.88, "max_age_ms": 180, "outlier_gate_m": 1.4 } }
  ],
  "edges": [
    ["local_cam.frame",      "local_luma.frame"],
    ["local_luma.frame",     "local_tags.frame"],
    ["local_tags.detections","local_pnp.detections"],
    ["local_pnp.robot_pose", "fuse_ab.primary_pose"],
    ["peer_raze.pose",       "fuse_ab.external_pose"],
    ["imu.orientation",      "fuse_ab.imu"],
    ["limelight.pose",       "fuse_cd.primary_pose"],
    ["photon.pose",          "fuse_cd.external_pose"],
    ["imu.orientation",      "fuse_cd.imu"],
    ["fuse_ab.robot_pose",   "fuse_all.primary_pose"],
    ["fuse_cd.robot_pose",   "fuse_all.external_pose"],
    ["imu.orientation",      "fuse_all.imu"]
  ],
  "published_outputs": {
    "fused_valid":     "fuse_all.valid",
    "active_sources":  "fuse_all.source_count"
  }
}`,
            },
          ],
        },
      },
      {
        id: "recipe-4-stereo-3d",
        heading: "Recipe 4 — Side-by-Side USB Stereo 3D Obstacle Mapping",
        html: `
<p>Turns a single USB side-by-side stereo camera plugged into Raze or SystemCore into a real-time metric 3D obstacle map streamed directly to Atlas's unified <strong>Results</strong> workspace (<strong>Depth</strong> layer &amp; 2D Turbo Depth Map) at 60 FPS.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Capture + Split</td><td><code>styx.second</code> (2560×720@60) + <code>eidos:stereo.split_sbs</code></td><td><code>410 µs</code></td><td>Produces synchronized <code>1280×720</code> left/right views</td></tr>
      <tr><td>2. Downscale</td><td>2× <code>eidos:geometry.resize</code> (to <code>640×360</code>)</td><td><code>520 µs</code></td><td>Cuts SGBM work by 4× while keeping cm-level obstacle accuracy</td></tr>
      <tr><td>3. Disparity</td><td><code>eidos:depth.stereo_sgbm</code> (64 disp, block 5)</td><td><code>4,400 µs</code></td><td>Semi-Global Block Matching with uniqueness &amp; speckle filtering</td></tr>
      <tr><td>4. Point Cloud + Map</td><td><code>eidos:dense.map</code> + <code>eidos:mapping.live_map</code></td><td><code>1,350 µs</code></td><td>Carpet/truss Z-clip + voxel grid integration</td></tr>
      <tr><td>5. JSON Export</td><td><code>eidos:export.depth_json</code> + <code>eidos:export.map_json</code></td><td><code>480 µs</code></td><td>Streams throttled 3D preview to Atlas when connected</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end (16,667 µs @ 60 FPS)</strong></td><td><strong><code>~7,160 µs</code></strong></td><td><strong>Comfortably sustains 60 FPS with &gt;55% headroom</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>split.swap_lr</code></td><td><code>0</code></td><td><code>0</code> or <code>1</code></td><td>Must place physical left eye on <code>left</code> output; inverted eyes yield zero valid disparity.</td></tr>
      <tr><td><code>sgbm.num_disparities</code></td><td><code>64</code></td><td><code>48 – 96</code></td><td>64 disparities resolves obstacles down to ~0.45 m on a 60 mm baseline at <code>640×360</code>.</td></tr>
      <tr><td><code>cloud.z_min_m / z_max_m</code></td><td><code>0.08 / 1.80 m</code></td><td><code>0.06 – 0.14 / 1.4 – 2.2 m</code></td><td>Clips out field carpet and overhead stadium lighting trusses.</td></tr>
      <tr><td><code>cloud.voxel_m</code></td><td><code>0.05 m</code></td><td><code>0.04 – 0.10 m</code></td><td>Controls point-cloud density vs. Orion bandwidth and map memory footprint.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td>Carpet registers as a solid wall 1 m in front of the robot</td><td>False obstacle cloud sloping upward with range</td><td>Verify camera mount pitch in Atlas <em>Results → 3D Field &amp; Localization</em> (Robot Space) and raise <code>cloud.z_min_m</code> to <code>0.10 m</code>.</td></tr>
      <tr><td>Stereo cloud streaks or duplicates moving defense robots</td><td>Ghost trails persist in <code>live_map</code></td><td>Enable rolling voxel decay (<code>decay_sec: 1.5</code>) in <code>eidos:mapping.live_map</code> so dynamic robots clear promptly.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Recipe 4 — Side-by-Side Stereo SGBM + 3D Map Blueprint",
          tabs: [
            {
              lang: "json",
              label: "Graph Blueprint",
              code: `{
  "name": "sbs-stereo-obstacle-map",
  "nodes": [
    { "id": "sbs_cam", "op": "styx.second",             "params": { "mode": "2560x720@60", "exposure_us": 2500, "gain_db": 4.0 } },
    { "id": "split",   "op": "eidos:stereo.split_sbs",  "params": { "swap_lr": 0, "crop_px": 0 } },
    { "id": "res_l",   "op": "eidos:geometry.resize",   "params": { "width": 640, "height": 360 } },
    { "id": "res_r",   "op": "eidos:geometry.resize",   "params": { "width": 640, "height": 360 } },
    { "id": "imu",     "op": "lemnos.orientation" },
    { "id": "sgbm",    "op": "eidos:depth.stereo_sgbm", "params": { "num_disparities": 64, "block_size": 5, "uniqueness_ratio": 14, "speckle_window_size": 100, "max_depth_m": 6.0 } },
    { "id": "cloud",   "op": "eidos:dense.map",         "params": { "z_min_m": 0.08, "z_max_m": 1.80, "voxel_m": 0.05 } },
    { "id": "live3d",  "op": "eidos:mapping.live_map",  "params": { "decay_sec": 1.5 } },
    { "id": "exp_d",   "op": "eidos:export.depth_json" },
    { "id": "exp_m",   "op": "eidos:export.map_json" }
  ],
  "edges": [
    ["sbs_cam.frame",  "split.frame"],
    ["split.left",     "res_l.frame"],
    ["split.right",    "res_r.frame"],
    ["res_l.frame",    "sgbm.left"],
    ["res_r.frame",    "sgbm.right"],
    ["imu.orientation","sgbm.orientation"],
    ["sgbm.depth",     "cloud.depth"],
    ["imu.orientation","cloud.pose"],
    ["cloud.cloud",    "live3d.cloud"],
    ["sgbm.depth",     "exp_d.depth"],
    ["live3d.map",     "exp_m.map"]
  ]
}`,
            },
          ],
        },
      },
      {
        id: "recipe-5-stereo-proximity",
        heading: "Recipe 5 — Concurrent Stereo Depth + Obstacle Proximity Zone",
        html: `
<p>Extends stereo disparity with a concurrent robot-corridor proximity evaluator for autonomous collision avoidance and speed clamping. While one branch feeds Atlas 3D visualization, the parallel proximity branch slices the metric depth map into left, center, and right forward sectors (matching bumper width + margin) and publishes <code>obstacle_min_dist_m</code>, <code>obstacle_left_m</code>, <code>obstacle_right_m</code>, and <code>obstacle_stop_zone</code> directly to PDLib <code>PortSignal</code>.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Synced Stereo Capture</td><td><code>styx.stereo_source</code> (<code>640×360@60</code>)</td><td><code>340 µs</code></td><td>Hardware or timestamp-matched stereo pair</td></tr>
      <tr><td>2. SGBM Disparity</td><td><code>eidos:depth.stereo_sgbm</code> (64 disp)</td><td><code>4,300 µs</code></td><td>Produces metric 16-bit depth plane in millimeters</td></tr>
      <tr><td>3. Floor-Clipped Cloud</td><td><code>eidos:dense.map</code> (corridor XY/Z box)</td><td><code>890 µs</code></td><td>Filters strictly to robot width (<code>±0.48 m</code>) and height (<code>0.10–1.50 m</code>)</td></tr>
      <tr><td>4. Proximity Sector Stats</td><td><code>eidos:geometry.crop</code> + <code>eidos:color.percentiles</code></td><td><code>460 µs</code></td><td>Uses P5 depth percentile (not absolute min) to reject single-pixel outliers</td></tr>
      <tr><td>5. Concurrent 3D Export</td><td><code>eidos:mapping.live_map</code> + <code>eidos:draw.heat_map</code></td><td><code>920 µs</code></td><td>Runs concurrently on the shared zero-copy depth buffer</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end (16,667 µs @ 60 FPS)</strong></td><td><strong><code>~6,910 µs</code></strong></td><td><strong>~14 ms capture-to-robot-stop latency at 60 FPS</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>corridor.y_half_m</code></td><td><code>0.48 m</code></td><td><code>0.40 – 0.60 m</code></td><td>Half-width of robot bumper envelope plus turning clearance; wider triggers on robots passing beside you.</td></tr>
      <tr><td><code>zone_p5.percentile</code></td><td><code>5%</code></td><td><code>3% – 10%</code></td><td>Robust closest-obstacle estimator. <code>0%</code> (raw min) causes false emergency stops from single speckle pixels; <code>5%</code> requires a solid cluster.</td></tr>
      <tr><td><code>stop_thresh.min_m</code></td><td><code>0.85 m</code></td><td><code>0.60 – 1.40 m</code></td><td>Triggers <code>obstacle_stop_zone = true</code> so autonomous path follower slows or replans around stalled robots.</td></tr>
      <tr><td><code>sgbm.uniqueness_ratio</code></td><td><code>15</code></td><td><code>12 – 20</code></td><td>Critical for proximity zones: prevents shiny polycarbonate walls from injecting fake close-range depth hits.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td><code>obstacle_stop_zone</code> trips randomly on an open field</td><td>Single-frame dips in <code>obstacle_min_dist_m</code> down to 0.35 m</td><td>Switch depth aggregation from raw min to <code>P5</code> percentile (<code>eidos:color.percentiles</code>) and require 2 consecutive frames in robot code.</td></tr>
      <tr><td>Robot stops for its own intake or swerve bumper corners</td><td>Constant obstacle reading at <code>0.40–0.55 m</code> even in empty pit</td><td>Set <code>cloud.x_min_m: 0.55</code> (beyond forward bumper/intake overhang) or mask out static robot geometry via <code>eidos:geometry.crop</code>.</td></tr>
      <tr><td>Black anodized robot frames vanish at &gt;2.5 m</td><td>Low texture contrast causes invalid disparity holes</td><td>Enable moderate sensor gain (<code>6–8 dB</code>) and lower <code>sgbm.uniqueness_ratio</code> from <code>18</code> to <code>12</code>.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Recipe 5 — Concurrent Stereo Depth + Obstacle Proximity Zone Blueprint",
          tabs: [
            {
              lang: "json",
              label: "Graph Blueprint",
              code: `{
  "name": "stereo-obstacle-proximity",
  "nodes": [
    { "id": "stereo",   "op": "styx.stereo_source",       "params": { "mode": "640x360@60", "sync_tol_ms": 2.0, "exposure_us": 2200, "gain_db": 6.0 } },
    { "id": "imu",      "op": "lemnos.orientation" },
    { "id": "sgbm",     "op": "eidos:depth.stereo_sgbm",  "params": { "num_disparities": 64, "block_size": 5, "uniqueness_ratio": 15, "speckle_window_size": 120, "max_depth_m": 5.5 } },
    { "id": "corridor", "op": "eidos:dense.map",          "params": { "x_min_m": 0.50, "x_max_m": 4.50, "y_min_m": -0.48, "y_max_m": 0.48, "z_min_m": 0.10, "z_max_m": 1.50, "voxel_m": 0.05 } },
    { "id": "roi_l",    "op": "eidos:geometry.crop",      "params": { "x_min_pct": 10, "x_max_pct": 42, "y_min_pct": 30, "y_max_pct": 85 } },
    { "id": "roi_c",    "op": "eidos:geometry.crop",      "params": { "x_min_pct": 35, "x_max_pct": 65, "y_min_pct": 30, "y_max_pct": 85 } },
    { "id": "roi_r",    "op": "eidos:geometry.crop",      "params": { "x_min_pct": 58, "x_max_pct": 90, "y_min_pct": 30, "y_max_pct": 85 } },
    { "id": "stat_l",   "op": "eidos:color.percentiles",  "params": { "p": [5, 50], "ignore_zero": true } },
    { "id": "stat_c",   "op": "eidos:color.percentiles",  "params": { "p": [5, 50], "ignore_zero": true } },
    { "id": "stat_r",   "op": "eidos:color.percentiles",  "params": { "p": [5, 50], "ignore_zero": true } },
    { "id": "live3d",   "op": "eidos:mapping.live_map",   "params": { "decay_sec": 1.0 } },
    { "id": "heat",     "op": "eidos:draw.heat_map" },
    { "id": "exp_m",    "op": "eidos:export.map_json" }
  ],
  "edges": [
    ["stereo.left",    "sgbm.left"],
    ["stereo.right",   "sgbm.right"],
    ["imu.orientation","sgbm.orientation"],
    ["sgbm.depth",     "corridor.depth"],
    ["imu.orientation","corridor.pose"],
    ["corridor.cloud", "live3d.cloud"],
    ["live3d.map",     "exp_m.map"],
    ["sgbm.depth",     "roi_l.frame"],
    ["sgbm.depth",     "roi_c.frame"],
    ["sgbm.depth",     "roi_r.frame"],
    ["roi_l.frame",    "stat_l.frame"],
    ["roi_c.frame",    "stat_c.frame"],
    ["roi_r.frame",    "stat_r.frame"],
    ["sgbm.depth",     "heat.frame"]
  ],
  "published_outputs": {
    "obstacle_left_m":     "stat_l.p5_meters",
    "obstacle_min_dist_m": "stat_c.p5_meters",
    "obstacle_right_m":    "stat_r.p5_meters",
    "obstacle_stop_zone":  "corridor.has_points_within_0_85m"
  }
}`,
            },
          ],
        },
      },
      {
        id: "recipe-6-dual-hsv-ai",
        heading: "Recipe 6 — Dual-Mode Game-Piece HSV + AI Classifier Confirmation",
        html: `
<p>Solves the classic FRC color-thresholding dilemma: HSV masking gives sub-pixel 100 FPS centroids, but can get fooled by same-colored alliance bumpers, floor tape, or team shirts. This two-stage graph uses fast HSV + contour filtering to propose the best candidate blob, crops a tight <code>128×128</code> patch via <code>eidos:sampling.patch</code>, and runs a lightweight INT8 classifier (<code>eidos:ml.classify</code>) to confirm it is genuinely a game piece before setting <code>piece_confirmed</code>.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Capture + Crop</td><td><code>styx.camera_source</code> + <code>eidos:geometry.crop</code></td><td><code>280 µs</code></td><td>Bottom 65% floor ROI</td></tr>
      <tr><td>2. HSV Proposal</td><td><code>color.convert</code> + <code>color.mask</code> + <code>mask.morphology</code></td><td><code>980 µs</code></td><td>Generates clean candidate silhouettes</td></tr>
      <tr><td>3. Best Candidate</td><td><code>contour.find</code> + <code>contour.filter</code> + <code>contour.largest</code></td><td><code>320 µs</code></td><td>Computes exact centroid, <code>tx_deg</code>, and bounding box</td></tr>
      <tr><td>4. Patch Extraction</td><td><code>eidos:sampling.patch</code> (<code>128×128</code>)</td><td><code>110 µs</code></td><td>Extracts square crop padded 20% around candidate centroid</td></tr>
      <tr><td>5. AI Confirmation</td><td><code>eidos:ml.classify</code> (INT8 MobileNet <code>128²</code>)</td><td><code>950 µs</code> (NPU) / <code>2,100 µs</code> (CPU NEON)</td><td>Zero heap allocs; skipped automatically when HSV finds 0 candidates</td></tr>
      <tr><td>6. JSON + HUD</td><td><code>export.detections_2d_json</code> + <code>draw.contours</code></td><td><code>210 µs</code></td><td>Publishes top-K class + confidence alongside HSV angles</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end</strong></td><td><strong><code>~2,850 µs</code> (NPU) / <code>~4,000 µs</code> (CPU)</strong></td><td><strong>Full 100 FPS capable even without an external NPU</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>mask.s</code> (HSV Sat)</td><td><code>[110, 255]</code></td><td><code>[90, 255] – [135, 255]</code></td><td>Can be set slightly looser than standalone HSV because the ML classifier rejects false positives downstream.</td></tr>
      <tr><td><code>patch.pad_scale</code></td><td><code>1.25</code></td><td><code>1.15 – 1.45</code></td><td>Includes a narrow carpet border around the game piece so the classifier sees object context and shape.</td></tr>
      <tr><td><code>cls.min_confidence</code></td><td><code>0.72</code></td><td><code>0.60 – 0.85</code></td><td>Probability threshold for <code>piece_confirmed</code>. Raise to <code>0.80+</code> if alliance bumpers match game-piece color closely.</td></tr>
      <tr><td><code>cls.accelerator</code></td><td><code>auto</code></td><td><code>auto</code> | <code>npu</code> | <code>cpu</code></td><td>Uses Edge TPU if present, else multi-threaded NEON CPU with zero code changes.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td>Valid game pieces get rejected when close to the intake (&lt;0.5 m)</td><td>Classifier confidence drops below <code>0.50</code> on very large close blobs</td><td>Include close-up partial-view game-piece crops in your training dataset and cap <code>patch.pad_scale</code> at <code>1.20</code>.</td></tr>
      <tr><td>Classifier outputs <code>unknown</code> on every frame after model upload</td><td>Wrong RGB vs. BGR channel order or unnormalized input tensor</td><td>Insert <code>eidos:color.swap_red_blue</code> before <code>sampling.patch</code> if your TFLite model was trained on OpenCV BGR images.</td></tr>
      <tr><td>Latency spikes when 5+ reflections pass HSV</td><td>Only top-1 blob is sent to <code>ml.classify</code>, hiding the real game piece behind a larger reflection</td><td>Replace <code>contour.largest</code> with <code>contour.rank</code> sorted by lowest-Y + circularity so real floor pieces rank ahead of wall glare.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Recipe 6 — Dual-Mode HSV Proposal + INT8 AI Classifier Blueprint",
          tabs: [
            {
              lang: "json",
              label: "Graph Blueprint",
              code: `{
  "name": "dual-hsv-ai-gamepiece",
  "nodes": [
    { "id": "cam",     "op": "styx.camera_source",             "params": { "mode": "1280x800@100", "exposure_us": 1900, "gain_db": 3.0 } },
    { "id": "crop",    "op": "eidos:geometry.crop",            "params": { "y_min_pct": 32, "y_max_pct": 100 } },
    { "id": "hsv",     "op": "eidos:color.convert",            "params": { "to": "hsv" } },
    { "id": "mask",    "op": "eidos:color.mask",               "params": { "h": [6, 28], "s": [110, 255], "v": [70, 255] } },
    { "id": "clean",   "op": "eidos:mask.morphology",          "params": { "op": "open", "kernel": 5 } },
    { "id": "blobs",   "op": "eidos:contour.find" },
    { "id": "filter",  "op": "eidos:contour.filter",           "params": { "min_area": 300, "min_solidity": 0.60 } },
    { "id": "best",    "op": "eidos:contour.rank",             "params": { "sort_by": "lowest_y", "limit": 1 } },
    { "id": "patch",   "op": "eidos:sampling.patch",           "params": { "width": 128, "height": 128, "pad_scale": 1.25 } },
    { "id": "cls",     "op": "eidos:ml.classify",              "params": { "model_path": "/data/models/gamepiece_cls_int8.tflite", "labels_path": "/data/models/labels.txt", "top_k": 3, "accelerator": "auto" } },
    { "id": "exp_ml",  "op": "eidos:export.detections_2d_json" },
    { "id": "overlay", "op": "eidos:draw.contours" }
  ],
  "edges": [
    ["cam.frame",      "crop.frame"],
    ["crop.frame",     "hsv.frame"],
    ["hsv.frame",      "mask.frame"],
    ["mask.mask",      "clean.mask"],
    ["clean.mask",     "blobs.mask"],
    ["blobs.contours", "filter.contours"],
    ["filter.contours","best.contours"],
    ["crop.frame",     "patch.frame"],
    ["best.centroid",  "patch.center"],
    ["patch.patch",    "cls.frame"],
    ["cls.classes",    "exp_ml.classes"],
    ["crop.frame",     "overlay.frame"],
    ["best.contours",  "overlay.contours"]
  ],
  "published_outputs": {
    "piece_tx_deg":    "best.tx_deg",
    "piece_ty_deg":    "best.ty_deg",
    "piece_area":      "best.area_pct",
    "piece_class":     "cls.top1_label",
    "piece_conf":      "cls.top1_confidence",
    "piece_confirmed": "cls.top1_is_target",
    "detections_2d":   "exp_ml.json"
  }
}`,
            },
          ],
        },
      },
      {
        id: "recipe-7-turret-aim",
        heading: "Recipe 7 — Low-Latency Single-Tag Turret Aiming (Sub-2.5 ms)",
        html: `
<p>Purpose-built for shooter turrets and hood/flywheel elevation control where photon-to-actuator latency matters more than full-field SLAM. Crops to the vertical elevation band containing scoring AprilTags, runs tight-window tracked detection, solves single-tag IPPE distance &amp; horizontal bearing (<code>turret_tx_deg</code>, <code>turret_dist_m</code>), and exports synchronous Lemnos yaw gyro rate (<code>turret_gyro_z_rps</code>) for shoot-on-the-move lead compensation.</p>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Stage</th><th>Node</th><th>Expected Budget (µs)</th><th>Notes</th></tr></thead>
    <tbody>
      <tr><td>1. Fast Capture</td><td><code>styx.camera_source</code> (1280×800@100, 1.4 ms exp)</td><td><code>140 µs</code></td><td>Minimal shutter blur while turret slews at 400°/s</td></tr>
      <tr><td>2. Horizon Band Crop</td><td><code>eidos:geometry.crop</code> (<code>y: 12–72%</code>)</td><td><code>130 µs</code></td><td>Cuts 40% of floor/ceiling pixels before grayscale &amp; detection</td></tr>
      <tr><td>3. Luma + Tracked Tag</td><td><code>color.to_luma</code> + <code>detectors.aruco_tracked</code></td><td><code>1,180 µs</code> (tracked) / <code>2,250 µs</code> (full)</td><td>Single-tag tight ROI re-acquisition</td></tr>
      <tr><td>4. IPPE Pose + Residuals</td><td><code>aruco.pose</code> + <code>calibration.reprojection_residuals</code></td><td><code>45 µs</code></td><td>Outputs bearing, metric 3D distance, ambiguity, and RMS px error</td></tr>
      <tr><td>5. Live Gyro + HUD</td><td><code>lemnos.imu</code> + <code>draw.primitives</code> (reticle)</td><td><code>185 µs</code></td><td>Publishes synchronized angular velocity for turret feedforward</td></tr>
      <tr><td><strong>Total Budget</strong></td><td><strong>End-to-end processing (excl. 1.4 ms exposure)</strong></td><td><strong><code>~1,680 µs</code> (tracked) / <code>~2,750 µs</code> (full)</strong></td><td><strong>Total photon-to-Orion latency &lt;3.5 ms at 100 FPS</strong></td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Field-Tested Range</th><th>Exact Impact</th></tr></thead>
    <tbody>
      <tr><td><code>cam.exposure_us</code></td><td><code>1400 µs</code></td><td><code>1000 – 1800 µs</code></td><td>Short exposure is critical on a rotating turret; even 3 ms smears corners at 350°/s slew rates.</td></tr>
      <tr><td><code>crop.y_min_pct / y_max_pct</code></td><td><code>12% / 72%</code></td><td>Match min/max shooting range</td><td>Verify the target tag stays inside the crop band at both your closest (1.2 m) and farthest (6.5 m) shot distances.</td></tr>
      <tr><td><code>tags.whitelist_ids</code></td><td>Scoring IDs only</td><td>Alliance speaker/hub IDs</td><td>Prevents the turret from snapping onto human-player or barge tags during a slew.</td></tr>
      <tr><td><code>tags.track_pad_px</code></td><td><code>72 px</code></td><td><code>56 – 96 px</code></td><td>Larger padding keeps lock while the turret accelerates sharply across the field.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Common Failure Mode</th><th>Observable Symptom</th><th>Corrective Action</th></tr></thead>
    <tbody>
      <tr><td>Turret hunts ±1.5° continuously around the target center</td><td>PID over-reacting to 1-frame latency + chassis rotation</td><td>Feed <code>turret_gyro_z_rps</code> into a velocity feedforward term and enable <code>aruco.refine</code> subpixel corner refinement.</td></tr>
      <tr><td>Shots fall short at 5 m but hit cleanly at 2 m</td><td>Systematic range error in <code>turret_dist_m</code></td><td>Check camera pitch angle and <code>tag_size_m</code>; verify lens ChArUco calibration RMS is <code>&lt;0.35 px</code> across the cropped elevation band.</td></tr>
      <tr><td>Target drops out whenever robot drives up to the fender</td><td>Close-range tag rises above <code>crop.y_min_pct</code></td><td>Reduce <code>crop.y_min_pct</code> to <code>0%</code> at the top of the frame while keeping the bottom floor cropped at <code>y_max_pct: 70%</code>.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Recipe 7 — Low-Latency Single-Tag Turret Aiming Blueprint",
          tabs: [
            {
              lang: "json",
              label: "Graph Blueprint",
              code: `{
  "name": "turret-single-tag-aim",
  "nodes": [
    { "id": "cam",     "op": "styx.camera_source",                  "params": { "mode": "1280x800@100", "exposure_us": 1400, "gain_db": 7.0 } },
    { "id": "band",    "op": "eidos:geometry.crop",                 "params": { "y_min_pct": 12, "y_max_pct": 72 } },
    { "id": "luma",    "op": "eidos:color.to_luma" },
    { "id": "tags",    "op": "eidos:detectors.aruco_tracked",       "params": { "family": "tag36h11", "hamming_max": 1, "decimate": 1.0, "min_perimeter_px": 36, "track_pad_px": 72, "full_scan_interval": 5 } },
    { "id": "pose",    "op": "eidos:aruco.pose",                    "params": { "tag_size_m": 0.1651 } },
    { "id": "resid",   "op": "eidos:calibration.reprojection_residuals" },
    { "id": "imu",     "op": "lemnos.imu" },
    { "id": "reticle", "op": "eidos:draw.primitives" }
  ],
  "edges": [
    ["cam.frame",       "band.frame"],
    ["band.frame",      "luma.frame"],
    ["luma.frame",      "tags.frame"],
    ["tags.detections", "pose.detections"],
    ["pose.poses",      "resid.pose"],
    ["tags.detections", "resid.img_pts"],
    ["band.frame",      "reticle.frame"]
  ],
  "published_outputs": {
    "turret_tx_deg":     "pose.primary_tx_deg",
    "turret_ty_deg":     "pose.primary_ty_deg",
    "turret_dist_m":     "pose.primary_dist_m",
    "turret_tag_id":     "pose.primary_tag_id",
    "turret_ambiguity":  "pose.primary_ambiguity",
    "turret_reproj_px":  "resid.rms_px",
    "turret_gyro_z_rps": "imu.gyro_z",
    "turret_locked":     "tags.has_target"
  }
}`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "nodes-ai-ml",
    section: "nodes",
    title: "AI Object Detection & Classification (`eidos:ml.*`)",
    lead: "Deploy INT8/FP32 YOLO object detectors and image classifiers on CPU or Edge TPU NPU, manage /data/models from Atlas, and read 2D detections in PDLib.",
    keywords: ["ai", "ml", "yolo", "tflite", "onnx", "classify", "edgetpu", "npu", "apex_0", "models", "api/models", "detections_2d_json", "game piece"],
    sections: [
      {
        id: "ml-node-catalog",
        heading: "Eidos AI & ML Node Reference (`eidos:ml.*`)",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Parameters &amp; Behavior</th></tr></thead>
    <tbody>
      <tr>
        <td><code>eidos:ml.yolo_detect</code></td>
        <td>In: <code>frame</code><br/>Out: <code>detections</code>, <code>overlay</code></td>
        <td>Runs YOLOv5/v8/v11 TFLite object detection with NMS filtering and optional bounding-box drawing. Params: <code>model_path</code> (<code>/data/models/model.tflite</code>), <code>labels_path</code> (<code>/data/models/labels.txt</code>), <code>confidence</code> (0.05–0.95, default 0.25), <code>iou_threshold</code> (0.05–0.95, default 0.45), <code>accelerator</code> (<code>auto</code> | <code>cpu</code> | <code>npu</code>), <code>npu_device</code> (<code>/dev/apex_0</code>), <code>draw_overlay</code> (bool).</td>
      </tr>
      <tr>
        <td><code>eidos:ml.classify</code></td>
        <td>In: <code>frame</code><br/>Out: <code>classes</code></td>
        <td>Runs TFLite image classification (MobileNet, EfficientNet, custom game-state classifiers) returning ranked top-K labels. Params: <code>model_path</code>, <code>labels_path</code>, <code>top_k</code> (1–20, default 5), <code>accelerator</code> (<code>auto</code> | <code>cpu</code> | <code>npu</code>), <code>npu_device</code>.</td>
      </tr>
      <tr>
        <td><code>eidos:export.detections_2d_json</code></td>
        <td>In: <code>detections</code>, <code>classes</code><br/>Out: <code>json</code></td>
        <td>Serializes 2D bounding boxes (<code>class_id</code>, <code>label</code>, <code>confidence</code>, <code>cx</code>, <code>cy</code>, <code>w</code>, <code>h</code>) and top-K classes to compact JSON published over Orion &amp; PDLib <code>&lt;resource&gt;.outputs</code>.</td>
      </tr>
    </tbody>
  </table>
</div>`,
      },
      {
        id: "ml-models-upload",
        heading: "Managing On-Board Models (`/api/models` → `/data/models`)",
        html: `
<p>HeliOS exposes an atomic HTTP model store at <code>/api/models</code> (stored in <code>/data/models</code>, up to <strong>64 MiB</strong> per file, supporting <code>.tflite</code>, <code>.onnx</code>, <code>.txt</code> / <code>.labels</code>, and <code>.json</code>). Upload and manage files under <strong>System ▾ → Files &amp; Models</strong> (or the <strong>Models</strong> dialog in <strong>Cameras &amp; Pipelines</strong>); discovered board models and label files populate <code>&lt;select&gt;</code> dropdowns automatically inside <strong>Simple → Pipeline Controls</strong> — or automate uploads from CI with <code>curl</code>:</p>`,
        code: {
          title: "Uploading & Listing Models via HeliOS /api/models",
          tabs: [
            {
              lang: "bash",
              label: "HTTP / curl",
              code: `# Upload an INT8 YOLOv8n TFLite model and its class labels to Raze
curl -X PUT --data-binary @yolov8n_gamepiece_int8.tflite \\
  http://raze-front.local:5800/api/models/yolov8n_gamepiece_int8.tflite

curl -X PUT --data-binary @labels.txt \\
  http://raze-front.local:5800/api/models/labels.txt

# List all stored models on the board
curl http://raze-front.local:5800/api/models

# Remove an outdated model
curl -X DELETE http://raze-front.local:5800/api/models/old_model.tflite`,
            },
            {
              lang: "text",
              label: "labels.txt Format",
              code: `fuel
robot
bumper_red
bumper_blue`,
            },
          ],
        },
      },
      {
        id: "ml-accelerator",
        heading: "1-Click \"Run on Camera\", Unobstructed Video, Live Output & Accelerator Selection",
        html: `
<ol class="pd-steps">
  <li><strong>Upload in Atlas:</strong> Open <em>System ▾ → Files &amp; Models</em> (or the <em>Models</em> dialog in <em>Cameras &amp; Pipelines</em>) and upload your quantized <code>.tflite</code> (or <code>.onnx</code>) model alongside an optional <code>labels.txt</code> file.</li>
  <li><strong>Run or Swap via <em>Pipeline Controls</em> Dropdowns:</strong> Click <em>Run on Camera</em> to build and hot-deploy <code>ml-detect-live</code> (YOLOv8 object detection) or <code>ml-classify-live</code> (Top-K classification), or switch between discovered on-board models and label files directly from the <code>&lt;select&gt;</code> dropdowns in <strong>Simple → Pipeline Controls</strong>.</li>
  <li><strong>Inspect Unobstructed Video &amp; Live Output:</strong> Color-coded 2D bounding boxes (<code>label 92%</code>) draw cleanly on the unobstructed video canvas alongside the single top-right FPS/resolution/latency pill (no opaque floating classification overlay), while Top-K probability bars, accelerator badge (<code>NPU / NEON / CPU</code>), and 5-stage inference timing display calmly inside <strong>Simple → Live Output</strong> and <strong>Results → Detections</strong>.</li>
</ol>
<ul>
  <li><strong><code>auto</code> (Recommended):</strong> Probes for an attached Edge TPU accelerator at <code>npu_device</code> (default <code>/dev/apex_0</code>) and delegates INT8 quantized ops to the NPU automatically, falling back cleanly to multi-threaded NEON/SIMD CPU execution when no NPU is attached.</li>
  <li><strong><code>npu</code>:</strong> Requires Edge TPU execution; fails loudly during graph validation if the delegate or device node is unavailable so competition robots never silently degrade.</li>
  <li><strong><code>cpu</code>:</strong> Runs full TFLite inference on CPU cores (best for FP32 models or lightweight INT8 classifiers).</li>
</ul>
<div class="pd-callout ok">
  <div class="pd-callout-title">Verified <code>eidos-ml</code> Runtime Benchmarks (Zero Warm Allocations)</div>
  Measured on Eidos <code>e175f00a</code>: <code>mobilenet_v1_0.25_128_quant.tflite</code> (<code>486 KiB</code>) runs at <strong>70 FPS (1T)</strong>, and full <code>yolov8n.tflite</code> (<code>3.3 MiB</code>, 256 ops) delivers <strong>5/5 verified detections</strong> on standard COCO reference scenes with <strong>0 heap allocations</strong> in the warm inference loop.
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Model / Parameter</th><th>Default / Config</th><th>Field-Tested Range</th><th>Expected Budget (µs) &amp; Impact</th></tr></thead>
    <tbody>
      <tr><td><code>mobilenet_v1_0.25_128</code> (INT8)</td><td><code>128×128</code> crop</td><td>Patch classifier (Recipe 6)</td><td><code>~950 µs</code> (Edge TPU NPU) / <code>~2,100 µs</code> (CPU NEON); confirms HSV candidates at 100 FPS.</td></tr>
      <tr><td><code>yolov8n_int8</code> (<code>320×320</code>)</td><td><code>confidence: 0.35</code></td><td><code>0.25 – 0.65</code></td><td><code>~4,200 µs</code> (NPU) / <code>~12,500 µs</code> (CPU NEON); detects multi-class game pieces &amp; robots across full FOV.</td></tr>
      <tr><td><code>yolov8n_int8</code> (<code>640×640</code>)</td><td><code>confidence: 0.35</code></td><td><code>0.25 – 0.65</code></td><td><code>~11,500 µs</code> (NPU); doubles far-field small-object recall at ~2.7× compute cost vs. <code>320×320</code>.</td></tr>
      <tr><td><code>iou_threshold</code> (NMS)</td><td><code>0.45</code></td><td><code>0.35 – 0.60</code></td><td>Lower merges overlapping boxes on a single piece; higher preserves tightly packed game pieces in a stack.</td></tr>
    </tbody>
  </table>
</div>
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>If This Happens…</th><th>Likely Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td><strong>Boxes appear shifted or tiny</strong></td><td>Model input tensor size doesn't match resize node</td><td>Set <code>input_width</code> / <code>input_height</code> on the ML node to match your exported model (e.g., <code>320×320</code> or <code>640×640</code>).</td></tr>
      <tr><td><strong><code>accelerator=npu</code> fails graph validation</strong></td><td>Edge TPU not plugged in or <code>/dev/apex_0</code> absent</td><td>Verify USB-A host connection in Atlas <em>System ▾ → Hardware</em> or switch <code>accelerator</code> to <code>auto</code> for NEON CPU fallback.</td></tr>
      <tr><td><strong>Labels show <code>cls_0</code> instead of class names</strong></td><td><code>labels_path</code> not set or missing <code>labels.txt</code></td><td>Upload <code>labels.txt</code> (one class name per line) via <em>System ▾ → Files &amp; Models</em> and pick it from the labels dropdown in <em>Simple → Pipeline Controls</em>.</td></tr>
    </tbody>
  </table>
</div>`,
        media: [
          {
            file: "demo-ai-deploy-model.gif",
            alt: "Open /data/models AI Model Manager and deploy YOLOv8n INT8 for live yellow FUEL and robot detection",
            caption: "Walkthrough — Open /data/models Manager and deploy YOLOv8n INT8 with 1-click Run on Camera for live FUEL & robot detection.",
            badge: "Walkthrough · AI Models",
          },
        ],
      },
      {
        id: "ml-pdlib-consumption",
        heading: "Reading Live 2D Object Detections in PDLib",
        html: `<p>Publish the <code>json</code> output of <code>eidos:export.detections_2d_json</code> on your pipeline resource and consume it cleanly in Java, C++20, Python, or Rust via <code>PortSignal</code>:</p>`,
        code: {
          title: "Consuming YOLO 2D Detections via PDLib PortSignal",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `var detJson = intakeRaze.pipeline("yolo-gamepiece").port("detections_2d");

if (detJson.refresh().isFresh(0.15)) {
  var root = detJson.asJson(); // {"detections":[{"label":"fuel","confidence":0.97,"cx":0.54,"cy":0.68,"w":0.14,"h":0.14}]}
  var best = root.path("detections").path(0);
  if (!best.isMissingNode() && best.path("confidence").asDouble() > 0.5) {
    double offsetX = best.path("cx").asDouble() - 0.5; // -0.5 (left) .. +0.5 (right)
    drive.aimAtGamePiece(offsetX);
  }
}`,
            },
            {
              lang: "cpp",
              label: "C++20",
              code: `auto det_port = intake_raze.pipeline("yolo-gamepiece").port("detections_2d");
if (det_port.refresh().is_fresh(150_ms)) {
  if (auto raw = det_port.as_string()) {
    // Parse JSON detections array -> drive intake toward highest-confidence target
    handle_yolo_detections(*raw);
  }
}`,
            },
            {
              lang: "python",
              label: "Python",
              code: `import json
det_port = intake_raze.pipeline("yolo-gamepiece").port("detections_2d")

if det_port.refresh().is_fresh(0.15):
    payload = json.loads(det_port.as_string("{}"))
    dets = payload.get("detections", [])
    if dets and dets[0]["confidence"] > 0.5:
        offset_x = dets[0]["cx"] - 0.5
        drive.aim_at_game_piece(offset_x)`,
            },
            {
              lang: "rust",
              label: "Rust",
              code: `let mut det_port = intake_raze.pipeline("yolo-gamepiece").port("detections_2d");
det_port.refresh();
if let Some(json_str) = det_port.as_str() {
    println!("Live 2D detections: {json_str}");
}`,
            },
          ],
        },
      },
    ],
  },
];
