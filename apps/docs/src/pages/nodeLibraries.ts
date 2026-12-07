import type { DocPage } from "../types";

export const NODE_LIBRARY_PAGES: DocPage[] = [
  {
    id: "nodes-sources",
    group: "Built-In Node Libraries",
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
      <tr><td><code>helios.nt4_limelight_source</code></td><td><code>pose: Pose</code>, <code>detections</code></td><td><code>table</code> (e.g. <code>limelight</code>), <code>min_tags</code>, <code>max_ambiguity</code></td><td>Reads Limelight <code>botpose_wpiblue</code> / MegaTag2 from NT4 with tag-count &amp; ambiguity filtering.</td></tr>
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
    group: "Built-In Node Libraries",
    title: "Filters & Preprocessing",
    lead: "Interactive CV workbench and reference for Gaussian blur, median denoise, Sobel gradients, Canny edges, pyramid downscaling, and radial undistortion.",
    keywords: ["filters", "gaussian", "median", "sobel", "canny", "pyramid", "undistort", "preprocessing", "cv", "visualizer"],
    sections: [
      {
        id: "interactive-filters",
        heading: "Interactive Before → After Filter Visualizer",
        html: `
<p>Click any filter operation below and drag the parameter slider to see live pixel-by-pixel preprocessing on a synthetic FRC AprilTag + game-piece frame:</p>`,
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
    group: "Built-In Node Libraries",
    title: "Color, Thresholding & Morphology",
    lead: "Interactive visualizer and reference for HSV color masking, Otsu/adaptive thresholding, erode, dilate, morphological open/close, and blob contour extraction.",
    keywords: ["hsv", "color", "threshold", "otsu", "erode", "dilate", "morphology", "open", "close", "contours", "blobs", "centroid"],
    sections: [
      {
        id: "interactive-color-morph",
        heading: "Interactive Color & Morphology Pipeline Visualizer",
        html: `
<p>Step through every stage of an FRC game-piece detector below. Try dragging <strong>Target Hue</strong> away from <code>24°</code> (orange) toward <code>220°</code> (blue) to watch the mask switch from the game pieces to the blue alliance bumper:</p>`,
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
      <tr><td><code>eidos:threshold.otsu</code></td><td><code>frame → mask</code></td><td><code>invert</code></td><td>Automatic bimodal luminance thresholding for high-contrast reflective or backlit targets.</td></tr>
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
    group: "Built-In Node Libraries",
    title: "AprilTag & Fiducial Detectors",
    lead: "Five-stage AprilTag 36h11 / 16h5 / ArUco detection, subpixel corner refinement, IPPE planar 6-DOF pose estimation, and multi-tag field solving.",
    keywords: ["apriltag", "36h11", "16h5", "aruco", "fiducial", "ippe", "sqpnp", "ambiguity", "decimate", "subpixel"],
    sections: [
      {
        id: "apriltag-stages",
        heading: "5-Stage Fiducial Pipeline",
        html: `
<p><code>eidos:apriltag</code> executes all five stages inside a single zero-allocation pass, outputting both individual tag poses (with IPPE ambiguity ratios) and a joint multi-tag field pose when 2 or more known field tags are visible simultaneously.</p>`,
        visual: {
          id: "apriltagPipeline",
          caption: "Figure 8 — Quad detection, bit decoding, subpixel refinement, IPPE 6-DOF solve, and multi-tag field solve.",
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
      <tr><td><code>tag_size_m</code></td><td><code>0.1651</code> (6.5 in)</td><td>Verify each season's official FRC manual tag inner black-square dimension!</td></tr>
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
    group: "Built-In Node Libraries",
    title: "Stereo Depth & 3D Reconstruction",
    lead: "Split side-by-side stereo feeds, compute metric SGBM disparity and inverse depth, build live Robot Space point clouds, and integrate Field Space 3D maps.",
    keywords: ["stereo", "depth", "sgbm", "split_sbs", "point cloud", "slam", "live_map", "dense.map", "export.depth_json", "export.map_json"],
    sections: [
      {
        id: "stereo-pipeline-flow",
        heading: "Side-by-Side Stereo → Disparity → 3D Reconstruction",
        html: `
<p>Stereo depth recovers true metric distance <code>Z = (f · B) / d</code> directly from horizontal pixel disparity <code>d</code> between rectified left and right images — no AprilTag needed to detect field obstacles, bumpers, or game pieces in 3D.</p>`,
        visual: {
          id: "stereoSlam",
          caption: "Figure 9 — From synchronized L|R stereo frames through SGBM disparity to live Robot Space and Field Space 3D maps.",
        },
      },
      {
        id: "stereo-nodes-table",
        heading: "Stereo Depth & 3D Mapping Nodes Reference",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Inputs → Outputs</th><th>Key Parameters</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:stereo.split_sbs</code></td><td><code>frame → left, right</code></td><td><code>swap_lr</code>, <code>crop_px</code></td><td>Splits a horizontal side-by-side stereo USB stream (e.g. 2560×720) into separate L &amp; R frames.</td></tr>
      <tr><td><code>eidos:depth.stereo</code></td><td><code>left, right → depth</code></td><td><code>num_disparities</code>, <code>block_size</code>, <code>uniqueness</code></td><td>Semi-Global Block Matching (SGBM) disparity and calibrated metric depth map.</td></tr>
      <tr><td><code>eidos:dense.map</code></td><td><code>depth, frame → cloud</code></td><td><code>min_z_m</code>, <code>max_z_m</code>, <code>stride</code></td><td>Back-projects RGB + depth pixels into a metric 3D point cloud in camera/robot coordinates.</td></tr>
      <tr><td><code>eidos:mapping.live_map</code></td><td><code>cloud, pose → map</code></td><td><code>voxel_m</code>, <code>max_points</code>, <code>decay_s</code></td><td>Integrates posed clouds into a persistent Field Space voxelized 3D reconstruction.</td></tr>
      <tr><td><code>eidos:export.depth_json</code></td><td><code>cloud → topic</code></td><td><code>max_points</code>, <code>hz</code></td><td>Publishes live Robot Space depth point clouds to Atlas 3D (with live HUD point count).</td></tr>
      <tr><td><code>eidos:export.map_json</code></td><td><code>map → topic</code></td><td><code>max_points</code>, <code>hz</code></td><td>Publishes accumulated Field Space 3D reconstruction clouds to Atlas 3D.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
  {
    id: "nodes-fusion-sensors",
    group: "Built-In Node Libraries",
    title: "Localization Fusion & Hardware Sensors",
    lead: "Combine multiple cameras, PhotonVision, Limelight, and high-rate Lemnos IMU sensors with Mahalanobis outlier gating and IMU heading coasting.",
    keywords: ["fusion", "imu_fuse", "multi_pose_fuse", "lemnos.imu", "lemnos.orientation", "lemnos.magnetometer", "lemnos.power", "lemnos.thermal", "lemnos.lights"],
    sections: [
      {
        id: "fusion-topology-overview",
        heading: "Outlier-Gated Multi-Pose Fusion & IMU Coasting",
        html: `
<p><code>eidos:localization.multi_pose_fuse</code> accepts poses from any mix of local Raze cameras, peer Orion boards, Limelight NT4 tables, and PhotonVision nodes alongside a high-rate IMU stream. Each measurement is latency-compensated, gated against planar-flip ambiguity and Mahalanobis distance from the predicted state, and blended by inverse covariance — while the IMU provides smooth dead-reckoned heading coasting between tag sightings.</p>`,
        visual: {
          id: "multiSourceFusion",
          caption: "Figure 10 — Multi-source pose + IMU fusion topology feeding SystemCore, PDLib, and Atlas 3D.",
        },
      },
      {
        id: "fusion-and-lemnos-table",
        heading: "Fusion & Lemnos Hardware Sensor Nodes",
        html: `
<div class="pd-table-wrap">
  <table class="pd-table">
    <thead><tr><th>Node ID</th><th>Outputs</th><th>Purpose</th></tr></thead>
    <tbody>
      <tr><td><code>eidos:localization.imu_fuse</code></td><td><code>robot_pose: Pose</code></td><td>Fuses single-board AprilTag poses with the onboard BMI088 IMU orientation.</td></tr>
      <tr><td><code>eidos:localization.multi_pose_fuse</code></td><td><code>robot_pose: Pose</code></td><td>Fuses N native + external poses (Limelight, PhotonVision, peer Orion) + IMU with outlier rejection.</td></tr>
      <tr><td><code>lemnos.imu</code></td><td><code>accel</code>, <code>gyro</code></td><td>Raw high-rate BMI088 accelerometer (m/s²) and gyroscope (rad/s).</td></tr>
      <tr><td><code>lemnos.orientation</code></td><td><code>quat</code>, <code>euler</code></td><td>Mahony-fused 3D orientation quaternion and roll/pitch/yaw angles.</td></tr>
      <tr><td><code>lemnos.magnetometer</code></td><td><code>mag</code></td><td>BMM150 3-axis magnetic field vector (µT).</td></tr>
      <tr><td><code>lemnos.power</code></td><td><code>volts</code>, <code>amps</code>, <code>watts</code></td><td>INA238 bus voltage, current draw, and power telemetry for brownout monitoring.</td></tr>
      <tr><td><code>lemnos.thermal</code></td><td><code>temp_c</code></td><td>CM5 SoC and enclosure thermal sensors.</td></tr>
      <tr><td><code>lemnos.lights</code></td><td><em>action sink</em></td><td>Drives the 16-LED SK6812 ring (Layer 2) directly from vision state (e.g. green on tag lock).</td></tr>
      <tr><td><code>lemnos.catalog / read / write</code></td><td><em>generic I/O</em></td><td>Enumerates and reads/writes any Lemnos driver attribute declared on the board.</td></tr>
    </tbody>
  </table>
</div>`,
      },
    ],
  },
];
