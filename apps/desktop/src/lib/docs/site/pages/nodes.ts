import type { DocPage } from "../types";

export const NODE_PAGES: DocPage[] = [
  {
    id: "presets",
    domain: "nodes",
    title: "Built-In Vision Presets",
    lead: "Five production-ready HeliOS presets ready to run in one click or clone into Graph mode: apriltag-live, mapping-3d-live, mono-depth-live, stereo-depth-live, and stereo-mapping-3d-live.",
    keywords: ["presets", "apriltag-live", "mapping-3d-live", "mono-depth-live", "stereo-depth-live", "stereo-mapping-3d-live"],
    sections: [
      {
        id: "preset-blueprints",
        heading: "Preset Graph Topologies",
        html: `<p>Select any preset from <strong>Board → Pipelines</strong> to deploy immediately, or click <em>Graph</em> to inspect and customize individual stages:</p>`,
        visual: {
          id: "pipelinePresets",
          caption: "Figure 12 — Node-graph topologies for apriltag-live (top) and stereo-mapping-3d-live (bottom).",
        },
      },
      {
        id: "preset-table",
        heading: "All 5 Built-In Presets Compared",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Preset ID</th><th>Inputs Required</th><th>Core Nodes</th><th>Best Use Case</th></tr></thead>
    <tbody>
      <tr><td><code>apriltag-live</code></td><td>1× calibrated CSI/USB camera + onboard IMU</td><td><code>styx.source</code> → <code>eidos:apriltag</code> → <code>eidos:localization.imu_fuse</code></td><td>Primary competition FRC 6-DOF field localization at 60–120 FPS.</td></tr>
      <tr><td><code>mono-depth-live</code></td><td>1× calibrated camera</td><td><code>styx.source</code> → monocular depth estimator → <code>eidos:export.depth_json</code></td><td>Single-camera obstacle range visualization in Robot Space.</td></tr>
      <tr><td><code>stereo-depth-live</code></td><td>Dual sync cameras or SBS stereo USB</td><td><code>styx.stereo_source</code> / <code>split_sbs</code> → <code>eidos:depth.stereo</code> → <code>export.depth_json</code></td><td>Real-time metric disparity &amp; dense colored 3D depth cloud in Robot Space.</td></tr>
      <tr><td><code>mapping-3d-live</code></td><td>Depth cloud + 6-DOF pose</td><td><code>eidos:dense.map</code> + <code>eidos:mapping.live_map</code> → <code>export.map_json</code></td><td>Accumulating a world-aligned 3D field obstacle map from live poses.</td></tr>
      <tr><td><code>stereo-mapping-3d-live</code></td><td>Stereo pair + AprilTag / IMU pose</td><td><code>depth.stereo</code> + <code>apriltag</code> + <code>mapping.live_map</code> → <code>export.depth_json</code> &amp; <code>export.map_json</code></td><td>Simultaneous Robot Space live depth cloud AND Field Space 3D reconstruction.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-sources",
    domain: "nodes",
    title: "Sources & External Feeds",
    lead: "Ingest native CSI/USB cameras, stereo pairs, remote HTTP MJPEG streams, Limelight NT4 tables, PhotonVision poses, and peer Orion nodes.",
    keywords: ["sources", "styx.source", "styx.second", "styx.stereo_source", "styx.mjpeg_source", "limelight", "photonvision", "orion_pose_source", "orion_imu_source"],
    sections: [
      {
        id: "sources-reference",
        heading: "Source Nodes Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Outputs</th><th>Key Parameters</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>styx.source</code></td><td><code>frame: Frame</code></td><td><code>camera</code>, <code>mode</code>, <code>exposure_us</code></td><td>Primary CSI (OV9782) or default USB UVC camera capture.</td></tr>
      <tr><td><code>styx.second</code></td><td><code>frame: Frame</code></td><td><code>camera</code>, <code>mode</code></td><td>Secondary hot-plug USB UVC or second CSI camera on the same board.</td></tr>
      <tr><td><code>styx.stereo_source</code></td><td><code>left: Frame</code>, <code>right: Frame</code></td><td><code>left_cam</code>, <code>right_cam</code>, <code>sync_ms</code></td><td>Synchronized dual-camera stereo pair feeding disparity/depth nodes.</td></tr>
      <tr><td><code>styx.mjpeg_source</code></td><td><code>frame: Frame</code></td><td><code>url</code>, <code>max_fps</code>, <code>timeout_ms</code></td><td>Pulls any HTTP MJPEG feed (e.g. PhotonVision <code>:1182/stream.mjpg</code> or peer Raze <code>:5800</code>) for centralized processing.</td></tr>
      <tr><td><code>helios.nt4_limelight_source</code></td><td><code>pose: Pose</code>, <code>detections</code></td><td><code>table</code>, <code>min_tags</code>, <code>max_ambiguity</code></td><td>Reads Limelight <code>botpose_wpiblue</code> / MegaTag2 from NT4 with tag-count &amp; ambiguity filtering.</td></tr>
      <tr><td><code>helios.nt4_photonvision_source</code></td><td><code>pose: Pose</code>, <code>detections</code></td><td><code>camera_name</code>, <code>max_ambiguity</code>, <code>min_area</code></td><td>Subscribes to PhotonVision NT4 <code>struct:Pose3d</code> &amp; targets for multi-camera fusion.</td></tr>
      <tr><td><code>helios.orion_pose_source</code></td><td><code>pose: Pose</code></td><td><code>peer_id</code>, <code>topic</code></td><td>Imports a solved 6-DOF pose from a peer Raze board or SystemCore odometry over Orion.</td></tr>
      <tr><td><code>helios.orion_imu_source</code></td><td><code>orientation: Pose</code>, <code>gyro: Scalar</code></td><td><code>peer_id</code>, <code>topic</code></td><td>Streams high-rate IMU orientation and angular rate from SystemCore or another Raze board.</td></tr>
    </tbody>
  </table>
</div>`,
        code: {
          title: "Example URL & topic values for external sources",
          tabs: [
            {
              lang: "json",
              label: "Node Params",
              code: `{
  "styx.mjpeg_source": {
    "url": "http://photonvision.local:1182/stream.mjpg",
    "max_fps": 30,
    "timeout_ms": 2000
  },
  "helios.nt4_limelight_source": {
    "table": "limelight-front",
    "min_tags": 1,
    "max_ambiguity": 0.25
  },
  "helios.nt4_photonvision_source": {
    "camera_name": "rear_ov9281",
    "max_ambiguity": 0.20
  }
}`,
            },
          ],
        },
      },
    ],
  },
  {
    id: "nodes-filters",
    domain: "nodes",
    title: "Filters & Preprocessing",
    lead: "Interactive CV workbench and reference for Gaussian blur, median denoise, Sobel gradients, Canny edges, pyramid downscaling, and radial undistortion.",
    keywords: ["filters", "gaussian", "median", "sobel", "canny", "pyramid", "undistort", "preprocessing", "cv", "visualizer"],
    sections: [
      {
        id: "interactive-filters",
        heading: "Interactive Before → After Filter Visualizer",
        html: `<p>Click any operation below and drag the parameter slider to inspect live pixel-level transformations on a synthetic FRC AprilTag + game-piece frame:</p>`,
        widget: "cv-filters-demo",
      },
      {
        id: "filters-table",
        heading: "Filter & Preprocessing Nodes Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Key Parameters</th><th>When to Use</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:filter.gaussian</code></td><td><code>frame → frame</code></td><td><code>sigma</code>, <code>kernel_size</code></td><td>Smooth sensor grain before color masking or Canny edge detection.</td></tr>
      <tr><td><code>eidos:filter.median</code></td><td><code>frame → frame</code></td><td><code>ksize</code> (3 or 5)</td><td>Remove impulsive hot-pixel or salt-and-pepper noise without blurring tag edges.</td></tr>
      <tr><td><code>eidos:filter.sobel</code></td><td><code>frame → frame</code></td><td><code>ksize</code>, <code>scale</code></td><td>Extract directional intensity gradients for custom field-line or alignment detectors.</td></tr>
      <tr><td><code>eidos:filter.canny</code></td><td><code>frame → mask</code></td><td><code>low_thresh</code>, <code>high_thresh</code></td><td>Generate crisp 1-pixel binary edge maps for quad, circle, or polygon fitters.</td></tr>
      <tr><td><code>eidos:filter.pyramid_down</code></td><td><code>frame → frame</code></td><td><code>levels</code> (1–3)</td><td>Halve width &amp; height per level (4× fewer pixels) for ultra-low-latency blob tracking.</td></tr>
      <tr><td><code>eidos:calib.undistort</code></td><td><code>frame → frame</code></td><td><code>alpha</code> (crop vs full FOV)</td><td>Straighten wide-angle barrel distortion when downstream nodes assume a pinhole image.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-color-morphology",
    domain: "nodes",
    title: "Color, Thresholding & Morphology",
    lead: "Interactive visualizer and reference for HSV color masking, Otsu/adaptive thresholding, erode, dilate, morphological open/close, and blob contour extraction.",
    keywords: ["hsv", "color", "threshold", "otsu", "erode", "dilate", "morphology", "open", "close", "contours", "blobs", "centroid"],
    sections: [
      {
        id: "interactive-color-morph",
        heading: "Interactive Color & Morphology Pipeline Visualizer",
        html: `<p>Step through every stage of an FRC game-piece detector below. Drag <strong>Target Hue</strong> from <code>24°</code> (orange) toward <code>220°</code> (blue) to watch the mask switch targets cleanly:</p>`,
        widget: "cv-color-morph-demo",
      },
      {
        id: "color-morph-table",
        heading: "Color, Thresholding & Morphology Nodes Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Key Parameters</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:color.hsv_threshold</code></td><td><code>frame → mask</code></td><td><code>h_min/max</code>, <code>s_min/max</code>, <code>v_min/max</code></td><td>Fast hue-selective game-piece masking (tune visually in <em>Tools → Color Calibration</em>).</td></tr>
      <tr><td><code>eidos:threshold.otsu</code></td><td><code>frame → mask</code></td><td><code>invert</code></td><td>Automatic bimodal luminance thresholding for high-contrast targets.</td></tr>
      <tr><td><code>eidos:threshold.adaptive</code></td><td><code>frame → mask</code></td><td><code>block_size</code>, <code>c_offset</code></td><td>Handles uneven arena spotlight gradients across the image.</td></tr>
      <tr><td><code>eidos:morph.erode</code></td><td><code>mask → mask</code></td><td><code>radius</code>, <code>iterations</code></td><td>Shrinks mask edges to delete isolated background speckles.</td></tr>
      <tr><td><code>eidos:morph.dilate</code></td><td><code>mask → mask</code></td><td><code>radius</code>, <code>iterations</code></td><td>Expands mask regions to bridge broken target silhouettes.</td></tr>
      <tr><td><code>eidos:morph.open</code></td><td><code>mask → mask</code></td><td><code>radius</code></td><td>Erode → Dilate: wipes speckle noise while preserving true target size.</td></tr>
      <tr><td><code>eidos:morph.close</code></td><td><code>mask → mask</code></td><td><code>radius</code></td><td>Dilate → Erode: fills internal glare pinholes inside game pieces.</td></tr>
      <tr><td><code>eidos:contours.extract</code></td><td><code>mask → detections</code></td><td><code>min_area</code>, <code>aspect_min/max</code>, <code>sort_by</code></td><td>Extracts filtered bounding boxes, centroids, target yaw/pitch, and area rankings.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-fiducials",
    domain: "nodes",
    title: "AprilTag & Fiducial Detectors",
    lead: "Five-stage AprilTag 36h11 / 16h5 / ArUco detection, subpixel corner refinement, IPPE planar 6-DOF pose estimation, and multi-tag field solving.",
    keywords: ["apriltag", "36h11", "16h5", "aruco", "fiducial", "ippe", "sqpnp", "ambiguity", "decimate", "subpixel"],
    sections: [
      {
        id: "apriltag-stages",
        heading: "5-Stage Fiducial Pipeline",
        html: `<p><code>eidos:apriltag</code> executes quad detection, bit decoding, subpixel refinement, IPPE 6-DOF pose solve, and joint multi-tag field solving inside a single zero-allocation steady-state pass.</p>`,
        visual: {
          id: "apriltagPipeline",
          caption: "Figure 13 — Quad detection, bit decoding, subpixel refinement, IPPE 6-DOF solve, and multi-tag field solve.",
        },
      },
      {
        id: "apriltag-tuning",
        heading: "Key Parameters & Tuning Tradeoffs",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Parameter</th><th>Default</th><th>Guidance</th></tr></thead>
    <tbody>
      <tr><td><code>family</code></td><td><code>36h11</code></td><td>Standard FRC competition family (also supports <code>16h5</code> and <code>ArUco</code>).</td></tr>
      <tr><td><code>tag_size_m</code></td><td><code>0.1651</code> (6.5 in)</td><td>Verify each season's official FRC manual tag inner black-square dimension.</td></tr>
      <tr><td><code>quad_decimate</code></td><td><code>1.0</code> or <code>2.0</code></td><td><code>2.0</code> runs ~3× faster for near/mid tags; <code>1.0</code> maximizes detection range past 4.5 m.</td></tr>
      <tr><td><code>refine_edges</code></td><td><code>true</code></td><td>Always keep enabled — subpixel corner refinement cuts 6-DOF distance jitter by &gt; 5×.</td></tr>
      <tr><td><code>max_ambiguity</code></td><td><code>0.20</code></td><td>Rejects single-tag poses whose secondary IPPE solution is nearly as plausible as the primary.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-stereo-slam",
    domain: "nodes",
    title: "Stereo Depth & 3D Reconstruction",
    lead: "Split side-by-side stereo feeds, compute metric SGBM disparity and inverse depth, build live Robot Space point clouds, and integrate Field Space 3D maps.",
    keywords: ["stereo", "depth", "sgbm", "split_sbs", "point cloud", "slam", "live_map", "dense.map", "export.depth_json", "export.map_json"],
    sections: [
      {
        id: "stereo-nodes-flow",
        heading: "Stereo Depth & 3D Mapping Nodes Reference",
        html: `<p>Stereo depth recovers metric distance <code>Z = (f · B) / d</code> directly from horizontal pixel disparity <code>d</code> between rectified left and right cameras.</p>`,
        visual: {
          id: "stereoSlam",
          caption: "Figure 14 — Synchronized L|R stereo frames through SGBM disparity into Robot Space & Field Space 3D maps.",
        },
      },
      {
        id: "stereo-table",
        heading: "Node Parameters & Outputs",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Key Parameters</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:stereo.split_sbs</code></td><td><code>frame → left, right</code></td><td><code>swap_lr</code>, <code>crop_px</code></td><td>Splits a horizontal side-by-side stereo USB stream into separate L &amp; R frames.</td></tr>
      <tr><td><code>eidos:depth.stereo</code></td><td><code>left, right → depth</code></td><td><code>num_disparities</code>, <code>block_size</code>, <code>uniqueness</code></td><td>SGBM disparity and calibrated metric depth map.</td></tr>
      <tr><td><code>eidos:dense.map</code></td><td><code>depth, frame → cloud</code></td><td><code>min_z_m</code>, <code>max_z_m</code>, <code>stride</code></td><td>Back-projects RGB + depth pixels into a metric 3D point cloud.</td></tr>
      <tr><td><code>eidos:mapping.live_map</code></td><td><code>cloud, pose → map</code></td><td><code>voxel_m</code>, <code>max_points</code>, <code>decay_s</code></td><td>Integrates posed clouds into a persistent Field Space voxelized 3D map.</td></tr>
      <tr><td><code>eidos:export.depth_json</code></td><td><code>cloud → topic</code></td><td><code>max_points</code>, <code>hz</code></td><td>Streams live Robot Space depth clouds to Atlas 3D (with HUD point count).</td></tr>
      <tr><td><code>eidos:export.map_json</code></td><td><code>map → topic</code></td><td><code>max_points</code>, <code>hz</code></td><td>Streams accumulated Field Space 3D reconstruction clouds to Atlas 3D.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-fusion-sensors",
    domain: "nodes",
    title: "Localization Fusion & Hardware Sensors",
    lead: "Combine multiple cameras, PhotonVision, Limelight, and high-rate Lemnos IMU sensors with Mahalanobis outlier gating and IMU heading coasting.",
    keywords: ["fusion", "imu_fuse", "multi_pose_fuse", "lemnos.imu", "lemnos.orientation", "lemnos.magnetometer", "lemnos.power", "lemnos.thermal", "lemnos.lights"],
    sections: [
      {
        id: "fusion-nodes-ref",
        heading: "Fusion & Lemnos Hardware Sensor Nodes",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Outputs</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:localization.imu_fuse</code></td><td><code>robot_pose: Pose</code></td><td>Fuses single-board AprilTag poses with the onboard BMI088 IMU orientation.</td></tr>
      <tr><td><code>eidos:localization.multi_pose_fuse</code></td><td><code>robot_pose: Pose</code></td><td>Fuses N native + external poses (Limelight, PhotonVision, peer Orion) + IMU with Mahalanobis outlier gating.</td></tr>
      <tr><td><code>lemnos.imu</code></td><td><code>accel</code>, <code>gyro</code></td><td>Raw high-rate BMI088 accelerometer (m/s²) and gyroscope (rad/s).</td></tr>
      <tr><td><code>lemnos.orientation</code></td><td><code>quat</code>, <code>euler</code></td><td>Mahony-fused 3D orientation quaternion and roll/pitch/yaw angles.</td></tr>
      <tr><td><code>lemnos.magnetometer</code></td><td><code>mag</code></td><td>BMM150 3-axis magnetic field vector (µT).</td></tr>
      <tr><td><code>lemnos.power</code></td><td><code>volts</code>, <code>amps</code>, <code>watts</code></td><td>INA238 bus voltage, current draw, and power telemetry.</td></tr>
      <tr><td><code>lemnos.thermal</code></td><td><code>temp_c</code></td><td>CM5 SoC and enclosure thermal sensors.</td></tr>
      <tr><td><code>lemnos.lights</code></td><td><em>action sink</em></td><td>Drives the 16-LED SK6812 ring (Layer 2) directly from vision state.</td></tr>
      <tr><td><code>lemnos.catalog / read / write</code></td><td><em>generic I/O</em></td><td>Enumerates and reads/writes any Lemnos hardware attribute on the board.</td></tr>
    </tbody>
  </table>
</div>`,
        visual: {
          id: "multiSourceFusion",
          caption: "Figure 15 — Multi-source pose + IMU fusion topology feeding SystemCore, PDLib, and Atlas 3D.",
        },
      },
    ],
  },
  {
    id: "custom-outputs",
    domain: "nodes",
    title: "Custom Output Ports (<resource>.outputs)",
    lead: "Wire any custom Daedalus node output to the Host Bridge so PDLib reads typed doubles, booleans, longs, and JSON directly via pipeline.output(\"port\").",
    keywords: ["custom outputs", "outputs", "host bridge", "port", "portsignal", "daedalus", "algae-detector", "centroid_x"],
    sections: [
      {
        id: "publishing-custom-ports",
        heading: "Exposing Custom Signals to Robot Code",
        html: `
<ol class="pd-steps">
  <li>In <strong>Pipelines → Graph</strong>, wire any scalar, boolean, string, or structured output pin into the <strong>Host Output</strong> sink node and name the port (for example <code>algae_x</code>, <code>algae_seen</code>, or <code>centroid_x</code>).</li>
  <li>Click <strong>Apply</strong>. HeliOS publishes the port map automatically on Orion topic <code>&lt;resource&gt;.outputs</code>.</li>
  <li>Bind the named pipeline and port in PDLib using <code>pipeline.output("algae_x")</code> and read with chainable <code>.refresh()</code> freshness &amp; fail-loud guards:</li>
</ol>`,
        code: {
          title: "Reading custom Daedalus output ports via PDLib PortSignal",
          tabs: [
            {
              lang: "java",
              label: "Java",
              code: `import ca.pd.lib.*;

Pipeline algae = new Pipeline("raze-front", "algae-detector");
PortSignal algaeX = algae.output("algae_x");
PortSignal algaeSeen = algae.output("algae_seen");

if (algaeX.refresh().hasUpdated() && algaeSeen.refresh().isFresh(0.15)) {
  if (algaeSeen.asBooleanOrThrow()) {
    double cx = algaeX.asDoubleOrThrow();
    double ageMs = algaeX.ageMs();
  }
}`,
            },
            {
              lang: "cpp",
              label: "C++20",
              code: `#include <pdlib/pdlib.hpp>

pdlib::Pipeline algae{"raze-front", "algae-detector"};
auto algaeX = algae.Output("algae_x");
auto algaeSeen = algae.Output("algae_seen");

if (algaeX.Refresh().HasUpdated() && algaeSeen.Refresh().IsFresh(0.15)) {
  if (algaeSeen.AsBoolOrThrow()) {
    double cx = algaeX.AsDoubleOrThrow();
  }
}`,
            },
            {
              lang: "python",
              label: "Python",
              code: `import pdlib

algae = pdlib.Pipeline("raze-front", "algae-detector")
algae_x = algae.output("algae_x")
algae_seen = algae.output("algae_seen")

if algae_x.refresh().has_updated() and algae_seen.refresh().is_fresh(0.15):
    if algae_seen.as_bool(strict=True):
        cx = algae_x.as_float(strict=True)`,
            },
            {
              lang: "rust",
              label: "Rust",
              code: `use pdlib::Pipeline;

let algae = Pipeline::new("raze-front", "algae-detector");
let algae_x = algae.output("algae_x");
if let Ok(cx) = algae_x.refresh().require_f64() {
    println!("algae_x={cx:.1} age={:.3}s", algae_x.age_seconds());
}`,
            },
          ],
        },
      },
    ],
  },
];
