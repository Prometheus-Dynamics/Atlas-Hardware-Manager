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
      <tr><td><code>eidos:*</code></td><td>Core computer vision, geometry, fiducials, stereo depth, 3D mapping &amp; fusion</td><td><code>eidos:detectors.aruco_tracked</code>, <code>eidos:depth.stereo_sgbm</code>, <code>eidos:localization.multi_pose_fuse</code></td></tr>
      <tr><td><code>lemnos.*</code></td><td>On-board hardware sensors &amp; actuators (IMU, orientation, power, thermal, LEDs)</td><td><code>lemnos.imu</code>, <code>lemnos.orientation</code>, <code>lemnos.lights</code></td></tr>
      <tr><td><code>helios.*</code></td><td>Cross-board Orion &amp; NetworkTables 4 ingestion sources</td><td><code>helios.nt4_limelight_source</code>, <code>helios.nt4_photonvision_source</code>, <code>helios.orion_pose_source</code></td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "presets",
    section: "nodes",
    title: "Built-In Turnkey Pipeline Presets",
    lead: "Five production-validated graphs built directly into HeliOS and Atlas — deploy in one click or fork as your custom starting point.",
    keywords: ["presets", "apriltag-live", "mapping-3d-live", "mono-depth-live", "stereo-depth-live", "stereo-mapping-3d-live"],
    sections: [
      {
        id: "preset-table",
        heading: "Preset Catalog",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Preset ID</th><th>Camera Setup</th><th>Primary Outputs</th><th>Typical Frame Budget</th></tr></thead>
    <tbody>
      <tr><td><code>apriltag-live</code></td><td>Single global-shutter camera (Raze or UVC)</td><td>Multi-tag 6-DOF robot pose + IMU fusion + tag overlays</td><td><code>~2.8 – 4.5 ms</code> (100 FPS capable)</td></tr>
      <tr><td><code>mono-depth-live</code></td><td>Single moving camera + Lemnos IMU</td><td>Keyframe dense monocular depth map + 3D point cloud</td><td><code>~6.0 – 9.5 ms</code></td></tr>
      <tr><td><code>mapping-3d-live</code></td><td>Single camera + IMU / AprilTag anchors</td><td>Live sparse + dense 3D environment reconstruction map</td><td><code>~8.0 – 12.0 ms</code></td></tr>
      <tr><td><code>stereo-depth-live</code></td><td>Dual or side-by-side stereo camera pair</td><td>Metric SGBM disparity depth map + obstacle point cloud</td><td><code>~5.5 – 8.5 ms</code></td></tr>
      <tr><td><code>stereo-mapping-3d-live</code></td><td>Stereo camera pair + Lemnos IMU</td><td>Real-time metric 3D voxel/point map in Field &amp; Robot Space</td><td><code>~9.0 – 14.0 ms</code></td></tr>
    </tbody>
  </table>
</div>`,
        visual: {
          id: "pipelinePresets",
          caption: "Figure 10 — Architecture of the five turnkey HeliOS presets from capture to 3D visualization and PDLib export.",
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
  <li>Right-click any output pin in Atlas Pipeline Studio (for example, <code>largest_contour.centroid_x</code>, <code>largest_contour.area_pct</code>, or <code>has_target</code>) and choose <strong>Publish as Pipeline Output</strong>.</li>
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
        visual: {
          id: "stereoSlam",
          caption: "Figure 12 — Side-by-side stereo splitting, epipolar rectification, SGBM metric disparity, and 3D map fusion.",
        },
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
      <tr><td><code>lemnos.power</code></td><td>Out: <code>volts</code>, <code>watts</code></td><td>Live 5–24 V supply bus voltage and board power draw for brownout gating.</td></tr>
      <tr><td><code>lemnos.thermal</code></td><td>Out: <code>temp_c: Scalar</code></td><td>Real-time board temperature in °C.</td></tr>
      <tr><td><code>lemnos.lights</code></td><td>In: <code>trigger: Bool</code></td><td>Triggers Raze's 16-LED ring directly from pipeline detections (e.g., solid green on AprilTag lock).</td></tr>
      <tr><td><code>lemnos.read</code> / <code>lemnos.write</code> / <code>lemnos.catalog</code></td><td>Dynamic scalar/pose/bool</td><td>Generic typed access to any Lemnos sensor, actuator, or hardware inventory channel advertised by the board.</td></tr>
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
      <tr><td><code>eidos:export.depth_json</code></td><td>Serializes downsampled 3D depth point clouds to Orion for Atlas Robot Space visualization.</td></tr>
      <tr><td><code>eidos:export.map_json</code></td><td>Publishes incremental 3D reconstruction voxel/point maps for Atlas Field Space rendering and telemetry logs.</td></tr>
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
    lead: "Four copy-ready Daedalus/Eidos pipeline blueprints covering competition AprilTags, intake game pieces, mixed-fleet fusion, and stereo 3D mapping.",
    keywords: ["recipes", "examples", "apriltag", "game piece", "intake", "mixed fleet", "limelight", "photonvision", "stereo", "3d"],
    sections: [
      {
        id: "recipe-1-apriltag",
        heading: "Recipe 1 — Competition 100 FPS AprilTag + IMU Pose",
        html: `<p>Ideal for every primary Raze camera on a swerve drivetrain. Runs in ~3.2 ms per frame and automatically illuminates the LED ring when locked onto ≥1 tag:</p>`,
        code: {
          title: "Graph Topology & Recommended Parameters",
          tabs: [
            {
              lang: "json",
              label: "Graph Blueprint",
              code: `{
  "name": "comp-apriltag-imu",
  "nodes": [
    { "id": "cam",    "op": "styx.camera_source",          "params": { "exposure_us": 2000, "gain_db": 5 } },
    { "id": "luma",   "op": "eidos:color.to_luma" },
    { "id": "tags",   "op": "eidos:detectors.aruco_tracked", "params": { "family": "tag36h11", "hamming_max": 1 } },
    { "id": "pnp",    "op": "eidos:aruco.multi_tag_pose",  "params": { "max_ambiguity": 0.20 } },
    { "id": "imu",    "op": "lemnos.orientation" },
    { "id": "fuse",   "op": "eidos:localization.imu_fuse" },
    { "id": "leds",   "op": "lemnos.lights" },
    { "id": "hud",    "op": "eidos:draw.pose_axes" }
  ],
  "edges": [
    ["cam.frame",        "luma.frame"],
    ["luma.frame",       "tags.frame"],
    ["tags.detections",  "pnp.detections"],
    ["pnp.robot_pose",   "fuse.pose"],
    ["imu.orientation",  "fuse.orientation"],
    ["tags.has_target",  "leds.trigger"],
    ["cam.frame",        "hud.frame"],
    ["pnp.robot_pose",   "hud.pose"]
  ]
}`,
            },
          ],
        },
      },
      {
        id: "recipe-2-gamepiece",
        heading: "Recipe 2 — Intake Game-Piece Detector with Custom Outputs",
        html: `<p>Tracks bright orange/yellow/purple game pieces in front of the intake and publishes <code>piece_tx_deg</code>, <code>piece_area</code>, and <code>piece_locked</code> directly to PDLib <code>PortSignal</code>:</p>`,
        code: {
          title: "HSV + Morphology + Contour Ranking Blueprint",
          tabs: [
            {
              lang: "json",
              label: "Graph Blueprint",
              code: `{
  "name": "intake-gamepiece",
  "nodes": [
    { "id": "cam",     "op": "styx.camera_source",          "params": { "exposure_us": 2200, "gain_db": 2 } },
    { "id": "crop",    "op": "eidos:geometry.crop",         "params": { "y_min_pct": 35, "y_max_pct": 100 } },
    { "id": "hsv",     "op": "eidos:color.convert",         "params": { "to": "hsv" } },
    { "id": "mask",    "op": "eidos:color.mask",            "params": { "h": [6, 26], "s": [130, 255], "v": [80, 255] } },
    { "id": "clean",   "op": "eidos:mask.morphology",       "params": { "op": "open", "kernel": 5 } },
    { "id": "fill",    "op": "eidos:mask.remove_small_holes", "params": { "max_area": 180 } },
    { "id": "blobs",   "op": "eidos:contour.find" },
    { "id": "filter",  "op": "eidos:contour.filter",        "params": { "min_area": 350, "min_solidity": 0.65 } },
    { "id": "best",    "op": "eidos:contour.largest" },
    { "id": "overlay", "op": "eidos:draw.contours" }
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
        html: `<p>Runs on your primary Raze or WPILib SystemCore to combine local AprilTags with an existing Limelight or Prometheus PhotonVision unit into one smooth 6-DOF pose:</p>`,
        code: {
          title: "Multi-Source 6-DOF Fusion Blueprint",
          tabs: [
            {
              lang: "json",
              label: "Graph Blueprint",
              code: `{
  "name": "mixed-fleet-fusion",
  "nodes": [
    { "id": "local_cam",  "op": "styx.camera_source" },
    { "id": "local_tags", "op": "eidos:detectors.aruco_tracked" },
    { "id": "local_pnp",  "op": "eidos:aruco.multi_tag_pose" },
    { "id": "limelight",  "op": "helios.nt4_limelight_source",    "params": { "table": "limelight", "min_tags": 1, "max_ambiguity": 0.25 } },
    { "id": "photon",     "op": "helios.nt4_photonvision_source", "params": { "camera_name": "rear_cam", "max_ambiguity": 0.20 } },
    { "id": "peer_raze",  "op": "helios.orion_pose_source",       "params": { "peer_id": "raze-left", "topic": "detections" } },
    { "id": "imu",        "op": "helios.orion_imu_source",        "params": { "peer_id": "systemcore" } },
    { "id": "fuse_ab",    "op": "eidos:localization.multi_pose_fuse", "params": { "vision_weight": 0.75, "imu_weight": 0.85, "max_age_ms": 200 } },
    { "id": "fuse_all",   "op": "eidos:localization.multi_pose_fuse", "params": { "vision_weight": 0.80, "imu_weight": 0.85, "max_age_ms": 200 } }
  ]
}`,
            },
          ],
        },
      },
      {
        id: "recipe-4-stereo-3d",
        heading: "Recipe 4 — Side-by-Side USB Stereo 3D Obstacle Mapping",
        html: `<p>Turns a single USB side-by-side stereo camera plugged into Raze or SystemCore into a real-time metric 3D obstacle map streamed directly to Atlas Depth &amp; 3D Map Studio:</p>`,
        code: {
          title: "Side-by-Side Stereo SGBM + 3D Map Blueprint",
          tabs: [
            {
              lang: "json",
              label: "Graph Blueprint",
              code: `{
  "name": "sbs-stereo-obstacle-map",
  "nodes": [
    { "id": "sbs_cam", "op": "styx.second",             "params": { "mode": "2560x720@60" } },
    { "id": "split",   "op": "eidos:stereo.split_sbs",  "params": { "swap_lr": 0, "crop_px": 0 } },
    { "id": "imu",     "op": "lemnos.orientation" },
    { "id": "sgbm",    "op": "eidos:depth.stereo_sgbm", "params": { "num_disparities": 64, "max_depth_m": 6.0 } },
    { "id": "cloud",   "op": "eidos:dense.map",         "params": { "z_min_m": 0.08, "z_max_m": 1.80 } },
    { "id": "live3d",  "op": "eidos:mapping.live_map" },
    { "id": "exp_d",   "op": "eidos:export.depth_json" },
    { "id": "exp_m",   "op": "eidos:export.map_json" }
  ]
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
<p>HeliOS exposes an atomic HTTP model store at <code>/api/models</code> (stored in <code>/data/models</code>, up to <strong>64 MiB</strong> per file, supporting <code>.tflite</code>, <code>.onnx</code>, <code>.txt</code> / <code>.labels</code>, and <code>.json</code>). Open the <strong>Models</strong> button inside Atlas <strong>Pipelines</strong> to upload, delete, and 1-click fill paths into your <code>eidos:ml.*</code> nodes — or automate uploads from CI with <code>curl</code>:</p>`,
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
              code: `coral
algae
robot
bumper_red
bumper_blue`,
            },
          ],
        },
      },
      {
        id: "ml-accelerator",
        heading: "1-Click \"Run on Camera\", Live Overlay HUD & Accelerator Selection",
        html: `
<ol class="pd-steps">
  <li><strong>Upload in Atlas:</strong> Open <em>Board → Pipelines → Models</em> and upload your quantized <code>.tflite</code> (or <code>.onnx</code>) model alongside an optional <code>labels.txt</code> file.</li>
  <li><strong>Click <em>Run on Camera</em>:</strong> Atlas automatically builds and hot-deploys a complete <code>ml-detect-live</code> (YOLOv8 object detection) or <code>ml-classify-live</code> (Top-K classification) graph wired to the active camera stream.</li>
  <li><strong>Verify Live Overlay HUD:</strong> Color-coded 2D bounding boxes (<code>label 92%</code>) and a live Top-K probability HUD (showing top-5 class bars, accelerator badge <code>NPU / NEON / CPU</code>, and inference FPS) render directly over the camera feed in <strong>Pipelines</strong>, <strong>Cameras</strong>, and pop-out <strong>Stream Windows</strong>.</li>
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
    <thead><tr><th>If This Happens…</th><th>Likely Cause</th><th>Fix</th></tr></thead>
    <tbody>
      <tr><td><strong>Boxes appear shifted or tiny</strong></td><td>Model input tensor size doesn't match resize node</td><td>Set <code>input_width</code> / <code>input_height</code> on the ML node to match your exported model (e.g., <code>320×320</code> or <code>640×640</code>).</td></tr>
      <tr><td><strong><code>accelerator=npu</code> fails graph validation</strong></td><td>Edge TPU not plugged in or <code>/dev/apex_0</code> absent</td><td>Verify USB-A host connection in Atlas <em>Hardware</em> or switch <code>accelerator</code> to <code>auto</code> for NEON CPU fallback.</td></tr>
      <tr><td><strong>Labels show <code>cls_0</code> instead of class names</strong></td><td><code>labels_path</code> not set or missing <code>labels.txt</code></td><td>Upload <code>labels.txt</code> (one class name per line) via <em>Models</em> and bind <code>labels_path</code> to it.</td></tr>
    </tbody>
  </table>
</div>`,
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
  var root = detJson.asJson(); // {"detections":[{"label":"algae","confidence":0.91,"cx":0.54,"cy":0.68,"w":0.18,"h":0.16}]}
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
