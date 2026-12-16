// Curated Vision Operator Catalog for Atlas Pipelines (Scratch-style color-coded categories).
// Plain-English node names and 1-line descriptions across 8 intuitive vision categories,
// plus the compact MCU-compatible node catalog (`cam`, `blur`, `threshold`, `sobel`, `otsu`, `ccl`, `fast`, `apriltag`, `out`).

export type SocketType =
  | "Any"
  | "Frame"
  | "Gray"
  | "Mask"
  | "Detections"
  | "Pose"
  | "Scalar"
  | "Bool"
  | "Mesh";

export type SocketMeta = {
  type: SocketType;
  shape: "circle" | "diamond" | "square" | "hex" | "ring";
  color: string;
  label: string;
};

export const SOCKET_META: Record<SocketType, SocketMeta> = {
  Any:        { type: "Any",        shape: "ring",    color: "#cbd5e1", label: "Any (Auto)" },
  Frame:      { type: "Frame",      shape: "circle",  color: "#38bdf8", label: "Color Frame" },
  Gray:       { type: "Gray",       shape: "circle",  color: "#94a3b8", label: "Grayscale" },
  Mask:       { type: "Mask",       shape: "square",  color: "#f59e0b", label: "Binary Mask" },
  Detections: { type: "Detections", shape: "diamond", color: "#10b981", label: "Detections" },
  Pose:       { type: "Pose",       shape: "hex",     color: "#a855f7", label: "3D Pose" },
  Scalar:     { type: "Scalar",     shape: "square",  color: "#ec4899", label: "Scalar / Value" },
  Bool:       { type: "Bool",       shape: "diamond", color: "#eab308", label: "Boolean" },
  Mesh:       { type: "Mesh",       shape: "hex",     color: "#14b8a6", label: "3D Map / Mesh" },
};

export type NodeSource = "Eidos" | "Styx" | "Daedalus" | "Lemnos" | "Helios";

export type PaletteCategory =
  | "Camera & Input"
  | "Sensors"
  | "Filters & Preprocess"
  | "Color & Threshold"
  | "Contours & Morphology"
  | "AprilTag & Fiducials"
  | "AI & ML"
  | "Pose & Geometry"
  | "Outputs & Publish"
  | "Features & Motion"
  | "Drawing & Overlays"
  | "Math & Logic";

export type CategoryMeta = {
  id: PaletteCategory;
  label: PaletteCategory;
  color: string;
  shortDesc: string;
};

export const PALETTE_CATEGORIES: CategoryMeta[] = [
  { id: "Camera & Input",        label: "Camera & Input",        color: "#38bdf8", shortDesc: "Camera feeds, undistort, crop, flip & resize" },
  { id: "Sensors",               label: "Sensors",               color: "#f97316", shortDesc: "Lemnos IMU, orientation, magnetometer, power, thermal & LEDs" },
  { id: "Filters & Preprocess",  label: "Filters & Preprocess",  color: "#06b6d4", shortDesc: "Blur, denoise, gradients, edges & corners" },
  { id: "Color & Threshold",     label: "Color & Threshold",     color: "#f59e0b", shortDesc: "HSV, LAB, RGB, grayscale & binary thresholds" },
  { id: "Contours & Morphology", label: "Contours & Morphology", color: "#14b8a6", shortDesc: "Erode, dilate, CCL, blobs & target ranking" },
  { id: "AprilTag & Fiducials",  label: "AprilTag & Fiducials",  color: "#10b981", shortDesc: "AprilTag / ArUco detection, refine & tag pose" },
  { id: "AI & ML",               label: "AI & ML",               color: "#8b5cf6", shortDesc: "YOLO object detection, image classification & 2D detection export" },
  { id: "Pose & Geometry",       label: "Pose & Geometry",       color: "#a855f7", shortDesc: "PnP, IMU fusion, multi-tag pose, transforms & Kalman" },
  { id: "Outputs & Publish",     label: "Outputs & Publish",     color: "#e5484d", shortDesc: "Annotated streams, Orion, NT4, map/depth export & record" },
  { id: "Features & Motion",     label: "Features & Motion",     color: "#84cc16", shortDesc: "Corners, keypoints, matching, optical flow & motion masks" },
  { id: "Drawing & Overlays",    label: "Drawing & Overlays",    color: "#f472b6", shortDesc: "Tag, pose, contour & detection overlays drawn on frames" },
  { id: "Math & Logic",          label: "Math & Logic",          color: "#ec4899", shortDesc: "Gates, debouncing, boolean logic & smoothing" },
];

export const CATEGORY_COLOR: Record<string, string> = Object.fromEntries(
  PALETTE_CATEGORIES.map((c) => [c.id, c.color]),
);

export const TAG_FAMILIES: string[] = [
  "tag36h11",
  "tag16h5",
  "tag25h9",
  "tag36h10",
  "ArUco 4x4",
  "ArUco 5x5",
  "ArUco 6x6",
];

/** Canonical dropdown choices for common enum parameters when a live board catalog omits explicit `options`/`choices`. */
export const PARAM_FALLBACK_OPTIONS: Record<string, readonly string[]> = {
  algorithm: ["sgbm", "bm"],
  stereo_algorithm: ["sgbm", "bm"],
  pnp_algorithm: ["sqpnp", "ippe_square", "iterative"],
  solver: ["sqpnp", "ippe_square", "iterative"],
  family: [
    "apriltag_36h11",
    "apriltag_16h5",
    "apriltag_25h9",
    "apriltag_36h10",
    "aruco_4x4_50",
    "aruco_5x5_50",
    "aruco_6x6_50",
  ],
  dictionary: [
    "apriltag_36h11",
    "apriltag_16h5",
    "apriltag_25h9",
    "apriltag_36h10",
    "aruco_4x4_50",
    "aruco_5x5_50",
    "aruco_6x6_50",
  ],
  accelerator: ["auto", "cpu", "npu"],
  lens_model: ["pinhole", "fisheye", "equidistant"],
  colormap: ["turbo", "inferno", "magma", "grayscale"],
  layout: ["field", "none"],
  border_mode: ["constant", "replicate", "reflect"],
  interpolation: ["nearest", "linear", "cubic"],
};

export type CatalogPort = { name: string; type: SocketType };

export type CatalogParam = {
  key: string;
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  /** Optional dropdown choices for enum parameters (e.g. Tag Family). */
  options?: string[];
  /** Currently selected string choice when `options` is provided. */
  choice?: string;
  /** A number the board declares no range for: a number box, not a slider (`paramsFromConfig`). */
  unranged?: boolean;
  /** The value must be odd (the board's `odd`): a kernel size, say. */
  odd?: boolean;
  /** Optional free-text string value (e.g. MJPEG URL, NT4 table, Orion peer ID). */
  text?: string;
  placeholder?: string;
  /** Shown, not offered: the board keeps it but would not apply a change (a preset's run setting it does not use,
   *  a node setting no call changes). */
  readonly?: boolean;
  /** The board's type for the setting (`config[].fields[].type`, e.g. `u8`, `f64`, `bool`, `string`) and its
   *  default: what a graph document's typed constant is written from. Absent for a setting no board gave. */
  boardType?: string;
  boardDefault?: unknown;
};

export type CatalogNode = {
  id: string;
  name: string;
  /** The board's own title for the kind (`label`), when it gives one: the title wherever the kind is shown. */
  label?: string;
  source: NodeSource;
  /** Atlas's group for it, or the board's own when Atlas has no words for it (`boardGroup`). */
  category: PaletteCategory | (string & {});
  desc: string;
  inputs: CatalogPort[];
  outputs: CatalogPort[];
  params: CatalogParam[];
};

export const EIDOS_CATALOG: CatalogNode[] = [
  // ── Sensors (#f97316 — Lemnos Daedalus sources) ─────────────────────────────
  {
    id: "lemnos.imu",
    name: "IMU Sensor",
    source: "Lemnos",
    category: "Sensors",
    desc: "Streams live board accelerometer and gyroscope readings from Lemnos.",
    inputs: [],
    outputs: [
      { name: "accel", type: "Scalar" },
      { name: "gyro", type: "Scalar" },
    ],
    params: [],
  },
  {
    id: "lemnos.orientation",
    name: "IMU Orientation",
    source: "Lemnos",
    category: "Sensors",
    desc: "Streams hardware-fused board quaternion and roll/pitch/yaw heading.",
    inputs: [],
    outputs: [{ name: "orientation", type: "Pose" }],
    params: [],
  },
  {
    id: "lemnos.magnetometer",
    name: "Lemnos Magnetometer",
    source: "Lemnos",
    category: "Sensors",
    desc: "Streams 3-axis magnetic field vector for heading stabilization.",
    inputs: [],
    outputs: [{ name: "mag", type: "Scalar" }],
    params: [],
  },
  {
    id: "lemnos.power",
    name: "Lemnos Power",
    source: "Lemnos",
    category: "Sensors",
    desc: "Streams live supply bus voltage, current, and power readings.",
    inputs: [],
    outputs: [
      { name: "volts", type: "Scalar" },
      { name: "watts", type: "Scalar" },
    ],
    params: [],
  },
  {
    id: "lemnos.thermal",
    name: "Lemnos Thermal",
    source: "Lemnos",
    category: "Sensors",
    desc: "Streams SoC and board temperature sensors from Lemnos.",
    inputs: [],
    outputs: [{ name: "temp_c", type: "Scalar" }],
    params: [],
  },
  {
    id: "lemnos.lights",
    name: "Lemnos Lights",
    source: "Lemnos",
    category: "Sensors",
    desc: "Drives the board LED ring / status indicator from pipeline state.",
    inputs: [{ name: "trigger", type: "Bool" }],
    outputs: [],
    params: [],
  },
  {
    id: "lemnos.read",
    name: "Lemnos Sensor Read",
    source: "Lemnos",
    category: "Sensors",
    desc: "Dynamically reads any live Lemnos sensor or telemetry channel advertised by the board.",
    inputs: [],
    outputs: [
      { name: "value", type: "Scalar" },
      { name: "pose", type: "Pose" },
    ],
    params: [],
  },
  {
    id: "lemnos.write",
    name: "Lemnos Device Write",
    source: "Lemnos",
    category: "Sensors",
    desc: "Writes a live control value or trigger to any Lemnos actuator, switch, or LED resource.",
    inputs: [
      { name: "value", type: "Scalar" },
      { name: "trigger", type: "Bool" },
    ],
    outputs: [],
    params: [],
  },
  {
    id: "lemnos.catalog",
    name: "Lemnos Device Catalog",
    source: "Lemnos",
    category: "Sensors",
    desc: "Discovers and enumerates all live Lemnos hardware sensors and actuators on the board.",
    inputs: [],
    outputs: [{ name: "devices", type: "Scalar" }],
    params: [],
  },
  {
    id: "eidos:localization.imu_fuse",
    name: "IMU Pose Fusion",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Fuses vision robot pose with live Lemnos IMU orientation and coasts smoothly during brief occlusions.",
    inputs: [
      { name: "pose", type: "Pose" },
      { name: "orientation", type: "Pose" },
    ],
    outputs: [{ name: "robot_pose", type: "Pose" }],
    params: [],
  },
  {
    id: "eidos:depth.mono_keyframe",
    name: "Mono Keyframe Depth",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Estimates dense 3D depth point clouds & sparse map keyframes from a single moving camera (mono-depth-live / mapping-3d-live).",
    inputs: [
      { name: "frame", type: "Frame" },
      { name: "orientation", type: "Pose" },
      { name: "calibration", type: "Scalar" },
      { name: "extrinsics", type: "Pose" },
    ],
    outputs: [
      { name: "depth", type: "Frame" },
      { name: "pose", type: "Pose" },
    ],
    params: [
      { key: "lens_model", label: "Lens Model", value: 0, min: 0, max: 2, step: 1, options: ["pinhole", "fisheye", "equidistant"], choice: "pinhole" },
      { key: "min_parallax_px", label: "Min Parallax (px)", value: 14, min: 4, max: 48, step: 2 },
      { key: "max_depth_m", label: "Max Depth (m)", value: 6, min: 1, max: 15, step: 0.5 },
    ],
  },
  {
    id: "eidos:depth.stereo_sgbm",
    name: "Stereo Depth & 3D Map",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Depth from a side-by-side stereo pair (`stereo-depth-live` / `stereo-mapping-3d-live`): accurate near the centre on a wide lens; the picture is not rectified yet.",
    inputs: [
      { name: "left", type: "Frame" },
      { name: "right", type: "Frame" },
      { name: "orientation", type: "Pose" },
      { name: "calibration", type: "Scalar" },
      { name: "extrinsics", type: "Pose" },
    ],
    outputs: [
      { name: "depth", type: "Frame" },
      { name: "map", type: "Pose" },
    ],
    params: [
      { key: "algorithm", label: "Algorithm", value: 0, min: 0, max: 1, step: 1, options: ["sgbm", "bm"], choice: "sgbm" },
      { key: "num_disparities", label: "Disparities", value: 64, min: 16, max: 160, step: 16 },
      { key: "max_depth_m", label: "Max Depth (m)", value: 6, min: 1, max: 15, step: 0.5 },
    ],
  },
  // ── Camera & Input (#38bdf8) ────────────────────────────────────────────────
  {
    id: "styx.camera_source",
    name: "Camera Input",
    source: "Styx",
    category: "Camera & Input",
    desc: "Captures live frames from the selected board camera.",
    inputs: [],
    outputs: [{ name: "frame", type: "Frame" }],
    params: [
      { key: "exposure_us", label: "Exposure (µs)", value: 4200, min: 100, max: 30000, step: 100 },
      { key: "gain_db", label: "Sensor Gain", value: 4, min: 0, max: 24, step: 1 },
    ],
  },
  {
    id: "styx.stereo_source",
    name: "Stereo Camera Pair",
    source: "Styx",
    category: "Camera & Input",
    desc: "Captures synchronized left and right frames for stereo depth or multi-camera pose.",
    inputs: [],
    outputs: [
      { name: "left", type: "Frame" },
      { name: "right", type: "Frame" },
    ],
    params: [
      { key: "exposure_us", label: "Exposure (µs)", value: 3800, min: 100, max: 25000, step: 100 },
      { key: "sync_tol_ms", label: "Sync Tolerance (ms)", value: 2, min: 1, max: 15, step: 1 },
    ],
  },
  {
    id: "styx.mjpeg_source",
    name: "Remote MJPEG Stream",
    source: "Styx",
    category: "Camera & Input",
    desc: "Ingests an external HTTP MJPEG stream from Limelight, PhotonVision, SystemCore, or a peer Raze.",
    inputs: [],
    outputs: [{ name: "frame", type: "Frame" }],
    params: [
      {
        key: "url",
        label: "Stream URL",
        value: 0,
        min: 0,
        max: 1,
        step: 1,
        text: "http://limelight.local:5800/stream.mjpg",
        placeholder: "http://host:port/stream.mjpg",
      },
      { key: "max_fps", label: "Max FPS", value: 30, min: 5, max: 120, step: 5 },
      { key: "timeout_ms", label: "Reconnect (ms)", value: 2000, min: 250, max: 10000, step: 250 },
    ],
  },
  {
    id: "eidos:stereo.split_sbs",
    name: "Split Side-by-Side",
    source: "Eidos",
    category: "Camera & Input",
    desc: "Splits a side-by-side stereo frame into synchronized left and right camera streams.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [
      { name: "left", type: "Frame" },
      { name: "right", type: "Frame" },
    ],
    params: [
      { key: "swap_lr", label: "Swap L / R", value: 0, min: 0, max: 1, step: 1, options: ["Normal (L | R)", "Swapped (R | L)"], choice: "Normal (L | R)" },
      { key: "crop_px", label: "Seam Crop (px)", value: 0, min: 0, max: 64, step: 2 },
    ],
  },
  {
    id: "helios.nt4_limelight_source",
    name: "NT4 Limelight Source",
    source: "Daedalus",
    category: "Pose & Geometry",
    desc: "Ingests MegaTag2 / botpose_wpiblue robot poses from a Limelight over NetworkTables 4.",
    inputs: [],
    outputs: [
      { name: "pose", type: "Pose" },
      { name: "detections", type: "Detections" },
    ],
    params: [
      { key: "table", label: "NT4 Table", value: 0, min: 0, max: 1, step: 1, text: "limelight", placeholder: "limelight" },
      { key: "min_tags", label: "Min Tags", value: 1, min: 1, max: 8, step: 1 },
      { key: "max_ambiguity", label: "Max Ambiguity", value: 0.25, min: 0.05, max: 0.9, step: 0.05 },
    ],
  },
  {
    id: "helios.nt4_photonvision_source",
    name: "NT4 PhotonVision Source",
    source: "Daedalus",
    category: "Pose & Geometry",
    desc: "Ingests PhotonVision multi-tag robot pose & fiducial detections over NetworkTables 4.",
    inputs: [],
    outputs: [
      { name: "pose", type: "Pose" },
      { name: "detections", type: "Detections" },
    ],
    params: [
      { key: "camera_name", label: "PV Camera Name", value: 0, min: 0, max: 1, step: 1, text: "front_cam", placeholder: "front_cam" },
      { key: "max_ambiguity", label: "Max Ambiguity", value: 0.2, min: 0.05, max: 0.9, step: 0.05 },
      { key: "min_area", label: "Min Target Area", value: 0.15, min: 0.01, max: 10, step: 0.05 },
    ],
  },
  {
    id: "helios.orion_pose_source",
    name: "Orion Peer Pose Source",
    source: "Daedalus",
    category: "Pose & Geometry",
    desc: "Subscribes to live 6-DOF robot pose telemetry from a peer Raze or SystemCore over Orion.",
    inputs: [],
    outputs: [{ name: "pose", type: "Pose" }],
    params: [
      { key: "peer_id", label: "Peer Board ID", value: 0, min: 0, max: 1, step: 1, text: "raze-front", placeholder: "raze-front" },
      { key: "topic", label: "Orion Topic", value: 0, min: 0, max: 1, step: 1, text: "detections", placeholder: "detections" },
    ],
  },
  {
    id: "helios.orion_imu_source",
    name: "Orion Peer IMU Source",
    source: "Lemnos",
    category: "Sensors",
    desc: "Streams live fused quaternion and gyro rates from SystemCore or a peer Raze over Orion.",
    inputs: [],
    outputs: [
      { name: "orientation", type: "Pose" },
      { name: "gyro", type: "Scalar" },
    ],
    params: [
      { key: "peer_id", label: "Peer Board ID", value: 0, min: 0, max: 1, step: 1, text: "systemcore", placeholder: "systemcore" },
      { key: "topic", label: "IMU Topic", value: 0, min: 0, max: 1, step: 1, text: "lemnos.orientation", placeholder: "lemnos.orientation" },
    ],
  },
  {
    id: "eidos:localization.multi_pose_fuse",
    name: "Multi-Source Pose Fusion",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Fuses poses from up to 4 local or peer-Raze Orion sources (AprilTag, peer cameras), 3D Mapping VO, Depth, and IMU into one 6-DOF field pose.",
    inputs: [
      { name: "pose_0", type: "Pose" },
      { name: "pose_1", type: "Pose" },
      { name: "pose_2", type: "Pose" },
      { name: "pose_3", type: "Pose" },
      { name: "map_pose", type: "Pose" },
      { name: "depth", type: "Frame" },
      { name: "imu", type: "Pose" },
    ],
    outputs: [
      { name: "robot_pose", type: "Pose" },
      { name: "camera_pose", type: "Pose" },
    ],
    params: [
      { key: "vision_weight", label: "Vision Weight", value: 0.75, min: 0.05, max: 1.0, step: 0.05 },
      { key: "imu_weight", label: "IMU Weight", value: 0.85, min: 0.05, max: 1.0, step: 0.05 },
      { key: "max_age_ms", label: "Max Stale (ms)", value: 250, min: 50, max: 1500, step: 25 },
    ],
  },
  {
    id: "eidos:aruco.tag_map",
    name: "Tag Map",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Decodes the live board AprilTag field layout from Orion (`field.tag_map`) into typed 3D tag constraints for localization and mapping.",
    inputs: [
      { name: "json", type: "Any" },
      { name: "fallback", type: "Any" },
    ],
    outputs: [
      { name: "known_tags", type: "Scalar" },
      { name: "tag_count", type: "Scalar" },
      { name: "map_name", type: "Scalar" },
    ],
    params: [
      { key: "preset", label: "Field Tag Map", value: 0, min: 0, max: 3, step: 1, options: ["2026-rebuilt-welded", "2025-reefscape-welded", "custom", "none"], choice: "2026-rebuilt-welded" },
    ],
  },
  {
    id: "styx.undistort",
    name: "Lens Undistort",
    source: "Styx",
    category: "Camera & Input",
    desc: "Removes wide-angle lens distortion using active calibration intrinsics.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [
      { name: "frame", type: "Frame" },
      { name: "gray", type: "Gray" },
    ],
    params: [
      { key: "alpha", label: "Crop Balance", value: 0.25, min: 0, max: 1, step: 0.05 },
    ],
  },
  {
    id: "styx.crop_roi",
    name: "Crop Region (ROI)",
    source: "Styx",
    category: "Camera & Input",
    desc: "Crops each frame to a target region to speed up downstream detectors.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "frame", type: "Frame" }],
    params: [
      { key: "x_pct", label: "Left X (%)", value: 10, min: 0, max: 80, step: 1 },
      { key: "y_pct", label: "Top Y (%)", value: 10, min: 0, max: 80, step: 1 },
      { key: "w_pct", label: "Width (%)", value: 80, min: 10, max: 100, step: 1 },
      { key: "h_pct", label: "Height (%)", value: 80, min: 10, max: 100, step: 1 },
    ],
  },
  {
    id: "styx.resize_scale",
    name: "Resize / Downscale",
    source: "Styx",
    category: "Camera & Input",
    desc: "Scales the input resolution down to boost pipeline frame rate.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [
      { name: "frame", type: "Frame" },
      { name: "gray", type: "Gray" },
    ],
    params: [
      { key: "scale", label: "Scale Factor", value: 0.5, min: 0.25, max: 1.0, step: 0.05 },
    ],
  },
  {
    id: "styx.flip_rotate",
    name: "Flip & Rotate",
    source: "Styx",
    category: "Camera & Input",
    desc: "Rotates or mirrors incoming frames to match inverted or angled camera mounts.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "frame", type: "Frame" }],
    params: [
      {
        key: "rotation",
        label: "Rotation",
        value: 0,
        min: 0,
        max: 3,
        step: 1,
        options: ["0°", "90° CW", "180°", "270° CW"],
        choice: "0°",
      },
    ],
  },
  {
    id: "styx.exposure_roi",
    name: "Auto-Exposure ROI",
    source: "Styx",
    category: "Camera & Input",
    desc: "Drives camera exposure feedback from detected target brightness.",
    inputs: [
      { name: "gray", type: "Gray" },
      { name: "detections", type: "Detections" },
    ],
    outputs: [{ name: "target_ev", type: "Scalar" }],
    params: [
      { key: "target_luma", label: "Target Luma", value: 128, min: 40, max: 220, step: 4 },
    ],
  },

  // ── Filters & Preprocess (#06b6d4) ──────────────────────────────────────────
  {
    id: "filter.gaussian_blur",
    name: "Gaussian Blur",
    source: "Eidos",
    category: "Filters & Preprocess",
    desc: "Softens sensor noise to stabilize masks and reduce false edge detections.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "frame", type: "Frame" }],
    params: [
      { key: "kernel", label: "Kernel Size", value: 5, min: 3, max: 15, step: 2 },
      { key: "sigma", label: "Blur Sigma", value: 1.2, min: 0.4, max: 5.0, step: 0.2 },
    ],
  },
  {
    id: "filter.box_blur",
    name: "Fast Box Blur",
    source: "Eidos",
    category: "Filters & Preprocess",
    desc: "Ultra-fast separable mean filter for low-latency smoothing on grayscale feeds.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [{ name: "gray", type: "Gray" }],
    params: [
      { key: "radius", label: "Radius (px)", value: 2, min: 1, max: 7, step: 1 },
    ],
  },
  {
    id: "filter.median_blur",
    name: "Median Denoise",
    source: "Eidos",
    category: "Filters & Preprocess",
    desc: "Eliminates salt-and-pepper hot pixels while keeping sharp tag edges intact.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [{ name: "gray", type: "Gray" }],
    params: [
      { key: "kernel", label: "Kernel Size", value: 3, min: 3, max: 9, step: 2 },
    ],
  },
  {
    id: "filter.bilateral",
    name: "Edge-Preserving Denoise",
    source: "Eidos",
    category: "Filters & Preprocess",
    desc: "Bilateral filter that smooths flat surfaces while preserving crisp silhouettes.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "frame", type: "Frame" }],
    params: [
      { key: "diameter", label: "Diameter (px)", value: 5, min: 3, max: 11, step: 2 },
      { key: "sigma_color", label: "Color Sigma", value: 45, min: 10, max: 150, step: 5 },
    ],
  },
  {
    id: "filter.sobel_grad",
    name: "Sobel Gradients",
    source: "Eidos",
    category: "Filters & Preprocess",
    desc: "Computes edge magnitude gradients for contour or quad boundary extraction.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [{ name: "gray", type: "Gray" }],
    params: [
      { key: "ksize", label: "Kernel Size", value: 3, min: 3, max: 7, step: 2 },
    ],
  },
  {
    id: "filter.canny_edges",
    name: "Canny Edge Detector",
    source: "Eidos",
    category: "Filters & Preprocess",
    desc: "Extracts sharp single-pixel object outlines from a grayscale image.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [{ name: "mask", type: "Mask" }],
    params: [
      { key: "low_thresh", label: "Low Threshold", value: 60, min: 10, max: 200, step: 5 },
      { key: "high_thresh", label: "High Threshold", value: 150, min: 50, max: 300, step: 5 },
    ],
  },
  {
    id: "filter.clahe",
    name: "Local Contrast (CLAHE)",
    source: "Eidos",
    category: "Filters & Preprocess",
    desc: "Boosts local contrast so dark or backlit fiducials decode reliably.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [{ name: "gray", type: "Gray" }],
    params: [
      { key: "clip_limit", label: "Clip Limit", value: 2.5, min: 1.0, max: 8.0, step: 0.5 },
      { key: "tile_grid", label: "Tile Grid", value: 8, min: 4, max: 16, step: 2 },
    ],
  },
  {
    id: "filter.sharpen",
    name: "Unsharp Mask",
    source: "Eidos",
    category: "Filters & Preprocess",
    desc: "Crisps fine edge detail on distant or slightly soft camera optics.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [{ name: "gray", type: "Gray" }],
    params: [
      { key: "amount", label: "Strength", value: 1.0, min: 0.0, max: 3.0, step: 0.1 },
      { key: "radius", label: "Radius (px)", value: 2, min: 1, max: 5, step: 1 },
    ],
  },
  {
    id: "filter.fast_corners",
    name: "FAST Corner Detector",
    source: "Eidos",
    category: "Filters & Preprocess",
    desc: "Detects high-speed interest corners for visual odometry and tracking.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [
      { name: "detections", type: "Detections" },
      { name: "count", type: "Scalar" },
    ],
    params: [
      { key: "threshold", label: "Corner Threshold", value: 24, min: 5, max: 90, step: 1 },
      { key: "max_points", label: "Max Keypoints", value: 200, min: 20, max: 1000, step: 20 },
    ],
  },

  // ── Color & Threshold (#f59e0b) ─────────────────────────────────────────────
  {
    id: "color.hsv_range",
    name: "HSV Color Threshold",
    source: "Eidos",
    category: "Color & Threshold",
    desc: "Extracts game pieces or retroreflective tape matching an HSV color range.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "mask", type: "Mask" }],
    params: [
      { key: "h_min", label: "Hue Min", value: 12, min: 0, max: 179, step: 1 },
      { key: "h_max", label: "Hue Max", value: 34, min: 0, max: 179, step: 1 },
      { key: "s_min", label: "Saturation Min", value: 110, min: 0, max: 255, step: 5 },
      { key: "v_min", label: "Value Min", value: 90, min: 0, max: 255, step: 5 },
    ],
  },
  {
    id: "color.lab_range",
    name: "LAB Color Threshold",
    source: "Eidos",
    category: "Color & Threshold",
    desc: "Segments colored targets in lighting-resilient CIE LAB color space.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "mask", type: "Mask" }],
    params: [
      { key: "l_min", label: "Lightness Min", value: 45, min: 0, max: 255, step: 5 },
      { key: "a_min", label: "Green-Red Min", value: 135, min: 0, max: 255, step: 5 },
      { key: "b_min", label: "Blue-Yellow Min", value: 140, min: 0, max: 255, step: 5 },
    ],
  },
  {
    id: "color.rgb_range",
    name: "RGB Channel Threshold",
    source: "Eidos",
    category: "Color & Threshold",
    desc: "Fast direct RGB min-max mask for high-contrast LED or game-piece targets.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "mask", type: "Mask" }],
    params: [
      { key: "r_min", label: "Red Min", value: 160, min: 0, max: 255, step: 5 },
      { key: "g_max", label: "Green Max", value: 110, min: 0, max: 255, step: 5 },
      { key: "b_max", label: "Blue Max", value: 90, min: 0, max: 255, step: 5 },
    ],
  },
  {
    id: "color.gray_convert",
    name: "Convert to Grayscale",
    source: "Eidos",
    category: "Color & Threshold",
    desc: "Converts a color frame into a fast single-channel luminance image.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "gray", type: "Gray" }],
    params: [],
  },
  {
    id: "color.binary_thresh",
    name: "Binary Threshold",
    source: "Eidos",
    category: "Color & Threshold",
    desc: "Splits grayscale pixels above a fixed brightness cutoff into a clean mask.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [{ name: "mask", type: "Mask" }],
    params: [
      { key: "threshold", label: "Cutoff", value: 128, min: 0, max: 255, step: 1 },
    ],
  },
  {
    id: "color.otsu_thresh",
    name: "Otsu Auto-Threshold",
    source: "Eidos",
    category: "Color & Threshold",
    desc: "Automatically picks the optimal bimodal foreground/background cutoff.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [
      { name: "mask", type: "Mask" },
      { name: "cutoff", type: "Scalar" },
    ],
    params: [
      { key: "bias", label: "Offset Bias", value: 0, min: -40, max: 40, step: 1 },
    ],
  },
  {
    id: "color.adaptive_thresh",
    name: "Adaptive Threshold",
    source: "Eidos",
    category: "Color & Threshold",
    desc: "Binarizes grayscale pixels using local brightness to tolerate uneven shadows.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [{ name: "mask", type: "Mask" }],
    params: [
      { key: "block_size", label: "Window Size (px)", value: 15, min: 3, max: 51, step: 2 },
      { key: "bias_c", label: "Threshold Bias", value: 4, min: -20, max: 20, step: 1 },
    ],
  },
  {
    id: "color.auto_wb",
    name: "White Balance & Gain",
    source: "Eidos",
    category: "Color & Threshold",
    desc: "Corrects warm or cool arena lighting tint before color detection.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "frame", type: "Frame" }],
    params: [
      { key: "red_gain", label: "Red Gain", value: 1.05, min: 0.5, max: 2.0, step: 0.05 },
      { key: "blue_gain", label: "Blue Gain", value: 0.95, min: 0.5, max: 2.0, step: 0.05 },
    ],
  },

  // ── Contours & Morphology (#14b8a6) ─────────────────────────────────────────
  {
    id: "filter.morph_open_close",
    name: "Morphology Clean",
    source: "Eidos",
    category: "Contours & Morphology",
    desc: "Removes isolated noise speckles and fills small holes in a binary mask.",
    inputs: [{ name: "mask", type: "Mask" }],
    outputs: [{ name: "mask", type: "Mask" }],
    params: [
      { key: "erode", label: "Erode Passes", value: 1, min: 0, max: 5, step: 1 },
      { key: "dilate", label: "Dilate Passes", value: 2, min: 0, max: 5, step: 1 },
      { key: "kernel", label: "Kernel Size", value: 3, min: 3, max: 9, step: 2 },
    ],
  },
  {
    id: "morph.erode",
    name: "Erode Mask",
    source: "Eidos",
    category: "Contours & Morphology",
    desc: "Shrinks white regions in a mask to break thin noise bridges between blobs.",
    inputs: [{ name: "mask", type: "Mask" }],
    outputs: [{ name: "mask", type: "Mask" }],
    params: [
      { key: "iters", label: "Iterations", value: 1, min: 1, max: 6, step: 1 },
      { key: "kernel", label: "Kernel Size", value: 3, min: 3, max: 9, step: 2 },
    ],
  },
  {
    id: "morph.dilate",
    name: "Dilate Mask",
    source: "Eidos",
    category: "Contours & Morphology",
    desc: "Expands white regions to bridge broken target fragments and close gaps.",
    inputs: [{ name: "mask", type: "Mask" }],
    outputs: [{ name: "mask", type: "Mask" }],
    params: [
      { key: "iters", label: "Iterations", value: 1, min: 1, max: 6, step: 1 },
      { key: "kernel", label: "Kernel Size", value: 3, min: 3, max: 9, step: 2 },
    ],
  },
  {
    id: "contour.ccl",
    name: "Connected Components (CCL)",
    source: "Eidos",
    category: "Contours & Morphology",
    desc: "Labels connected binary regions rapidly with bounding boxes and centroids.",
    inputs: [{ name: "mask", type: "Mask" }],
    outputs: [
      { name: "detections", type: "Detections" },
      { name: "count", type: "Scalar" },
    ],
    params: [
      { key: "min_pixels", label: "Min Pixels", value: 120, min: 10, max: 5000, step: 10 },
    ],
  },
  {
    id: "contour.find_contours",
    name: "Find Blobs & Contours",
    source: "Eidos",
    category: "Contours & Morphology",
    desc: "Turns white regions in a mask into target bounding boxes and centroids.",
    inputs: [{ name: "mask", type: "Mask" }],
    outputs: [
      { name: "detections", type: "Detections" },
      { name: "count", type: "Scalar" },
    ],
    params: [
      { key: "min_area", label: "Min Area (px²)", value: 300, min: 25, max: 10000, step: 25 },
      { key: "min_fill", label: "Min Fullness", value: 0.35, min: 0.05, max: 1.0, step: 0.05 },
    ],
  },
  {
    id: "contour.convex_hull",
    name: "Convex Hull & Aspect Filter",
    source: "Eidos",
    category: "Contours & Morphology",
    desc: "Filters blobs by solidity and width/height aspect ratio for crisp game pieces.",
    inputs: [{ name: "detections", type: "Detections" }],
    outputs: [{ name: "detections", type: "Detections" }],
    params: [
      { key: "min_solidity", label: "Min Solidity", value: 0.7, min: 0.2, max: 1.0, step: 0.05 },
      { key: "max_aspect", label: "Max Aspect", value: 2.5, min: 1.0, max: 6.0, step: 0.1 },
    ],
  },
  {
    id: "contour.sort_target",
    name: "Best Target Selector",
    source: "Eidos",
    category: "Contours & Morphology",
    desc: "Ranks detected targets by size or center alignment and picks the primary lock.",
    inputs: [{ name: "detections", type: "Detections" }],
    outputs: [
      { name: "detections", type: "Detections" },
      { name: "has_target", type: "Bool" },
    ],
    params: [
      {
        key: "sort_mode",
        label: "Sort Priority",
        value: 0,
        min: 0,
        max: 3,
        step: 1,
        options: ["Largest Area", "Closest to Center", "Highest on Screen", "Lowest on Screen"],
        choice: "Largest Area",
      },
      { key: "max_targets", label: "Max Targets", value: 3, min: 1, max: 12, step: 1 },
    ],
  },

  // ── AprilTag & Fiducials (#10b981) ──────────────────────────────────────────
  {
    id: "detectors.apriltag",
    name: "AprilTag Detector",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Finds AprilTag or ArUco fiducial markers and decodes tag IDs and corners.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [
      { name: "detections", type: "Detections" },
      { name: "count", type: "Scalar" },
    ],
    params: [
      { key: "family", label: "Tag Family", value: 0, min: 0, max: 6, step: 1, options: TAG_FAMILIES, choice: "tag36h11" },
      { key: "decimate", label: "Quad Decimate", value: 2, min: 1, max: 4, step: 1 },
      { key: "min_margin", label: "Min Decision Margin", value: 35, min: 5, max: 120, step: 5 },
      { key: "quad_sigma", label: "Quad Blur Sigma", value: 0.0, min: 0.0, max: 2.0, step: 0.1 },
    ],
  },
  {
    id: "detectors.apriltag_tracked",
    name: "Tracked AprilTag Detector",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Tracks visible fiducials across frames with windowed search for lower latency.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [
      { name: "detections", type: "Detections" },
      { name: "count", type: "Scalar" },
    ],
    params: [
      { key: "family", label: "Tag Family", value: 0, min: 0, max: 6, step: 1, options: TAG_FAMILIES, choice: "tag36h11" },
      { key: "decimate", label: "Quad Decimate", value: 2, min: 1, max: 4, step: 1 },
      { key: "min_margin", label: "Min Decision Margin", value: 35, min: 5, max: 120, step: 5 },
      { key: "track_pad_px", label: "Track Window (px)", value: 48, min: 16, max: 160, step: 8 },
    ],
  },
  {
    id: "detectors.aruco",
    name: "ArUco Marker Detector",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Detects dictionary-coded ArUco and ChArUco markers for calibration and bench rigs.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [
      { name: "detections", type: "Detections" },
      { name: "count", type: "Scalar" },
    ],
    params: [
      {
        key: "dict",
        label: "Dictionary",
        value: 0,
        min: 0,
        max: 2,
        step: 1,
        options: ["ArUco 4x4", "ArUco 5x5", "ArUco 6x6"],
        choice: "ArUco 4x4",
      },
      { key: "min_perim", label: "Min Perimeter (px)", value: 40, min: 12, max: 300, step: 4 },
    ],
  },
  {
    id: "aruco.refine",
    name: "Subpixel Corner Refiner",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Refines marker corners to sub-pixel precision for steadier 3D pose.",
    inputs: [
      { name: "gray", type: "Gray" },
      { name: "detections", type: "Detections" },
    ],
    outputs: [{ name: "detections", type: "Detections" }],
    params: [
      { key: "win_radius", label: "Search Radius (px)", value: 4, min: 2, max: 9, step: 1 },
      { key: "max_iters", label: "Max Iterations", value: 15, min: 5, max: 40, step: 5 },
    ],
  },
  {
    id: "detectors.tag_filter",
    name: "Tag ID & Quality Filter",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Rejects tiny, blurry, or ambiguous markers outside your allowed area range.",
    inputs: [{ name: "detections", type: "Detections" }],
    outputs: [
      { name: "detections", type: "Detections" },
      { name: "has_tag", type: "Bool" },
    ],
    params: [
      { key: "min_area", label: "Min Area (px²)", value: 400, min: 50, max: 10000, step: 50 },
      { key: "max_ambiguity", label: "Max Ambiguity", value: 0.2, min: 0.05, max: 0.5, step: 0.05 },
    ],
  },
  {
    id: "aruco.pose",
    name: "Single-Tag 3D Pose",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Solves 3D camera-to-tag distance and angle from each marker's physical size.",
    inputs: [{ name: "detections", type: "Detections" }],
    outputs: [
      { name: "pose", type: "Pose" },
      { name: "reproj_px", type: "Scalar" },
    ],
    params: [
      { key: "tag_size_m", label: "Tag Size (m)", value: 0.165, min: 0.05, max: 0.35, step: 0.005 },
    ],
  },
  {
    id: "aruco.multi_tag_pose",
    name: "Multi-Tag Localization",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Solves a single rock-solid 3D robot field pose jointly across all visible tags.",
    inputs: [{ name: "detections", type: "Detections" }],
    outputs: [
      { name: "pose", type: "Pose" },
      { name: "reproj_px", type: "Scalar" },
    ],
    params: [
      { key: "tag_size_m", label: "Tag Size (m)", value: 0.165, min: 0.05, max: 0.35, step: 0.005 },
      { key: "max_reproj", label: "Max Reproj Error (px)", value: 2.5, min: 0.5, max: 8.0, step: 0.25 },
    ],
  },

  // ── Pose & Geometry (#a855f7) ───────────────────────────────────────────────
  {
    id: "daedalus.pose_fuse",
    name: "Multi-Cam Pose Fusion",
    source: "Daedalus",
    category: "Pose & Geometry",
    desc: "Blends 3D robot poses from two cameras weighted by reprojection confidence.",
    inputs: [
      { name: "pose_a", type: "Pose" },
      { name: "pose_b", type: "Pose" },
    ],
    outputs: [
      { name: "pose", type: "Pose" },
      { name: "confidence", type: "Scalar" },
    ],
    params: [
      { key: "max_delta_m", label: "Outlier Reject (m)", value: 0.65, min: 0.1, max: 2.5, step: 0.05 },
      { key: "smooth", label: "Blend Alpha", value: 0.45, min: 0.05, max: 1.0, step: 0.05 },
    ],
  },
  {
    id: "geom.robot_transform",
    name: "Camera-to-Robot Offset",
    source: "Daedalus",
    category: "Pose & Geometry",
    desc: "Applies camera mount offsets so output poses sit at the robot center.",
    inputs: [{ name: "pose", type: "Pose" }],
    outputs: [{ name: "pose", type: "Pose" }],
    params: [
      { key: "tx_m", label: "Forward X (m)", value: 0.28, min: -1.0, max: 1.0, step: 0.01 },
      { key: "ty_m", label: "Left Y (m)", value: 0.0, min: -1.0, max: 1.0, step: 0.01 },
      { key: "tz_m", label: "Height Z (m)", value: 0.42, min: 0.0, max: 1.5, step: 0.01 },
      { key: "pitch_deg", label: "Mount Pitch (°)", value: 18, min: -60, max: 60, step: 1 },
    ],
  },
  {
    id: "geom.kalman_smooth",
    name: "Pose Kalman Filter",
    source: "Daedalus",
    category: "Pose & Geometry",
    desc: "Reduces frame-to-frame 3D pose jitter while keeping steering response crisp.",
    inputs: [{ name: "pose", type: "Pose" }],
    outputs: [{ name: "pose", type: "Pose" }],
    params: [
      { key: "proc_noise", label: "Process Noise", value: 0.04, min: 0.01, max: 0.5, step: 0.01 },
      { key: "meas_noise", label: "Sensor Noise", value: 0.12, min: 0.01, max: 1.0, step: 0.01 },
    ],
  },
  {
    id: "geom.pnp_solve",
    name: "SolvePnP 3D Pose",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Estimates 6-DoF object pose from known 3D model corners and camera intrinsics.",
    inputs: [{ name: "detections", type: "Detections" }],
    outputs: [
      { name: "pose", type: "Pose" },
      { name: "reproj_px", type: "Scalar" },
    ],
    params: [
      {
        key: "solver",
        label: "Solver",
        value: 0,
        min: 0,
        max: 2,
        step: 1,
        options: ["SQPnP", "IPPE Square", "Iterative LM"],
        choice: "SQPnP",
      },
    ],
  },
  {
    id: "geom.triangulate",
    name: "Stereo Triangulation",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Triangulates 3D depth points from matched left and right stereo detections.",
    inputs: [
      { name: "left_det", type: "Detections" },
      { name: "right_det", type: "Detections" },
    ],
    outputs: [
      { name: "pose", type: "Pose" },
      { name: "depth_m", type: "Scalar" },
    ],
    params: [
      { key: "baseline_m", label: "Baseline (m)", value: 0.12, min: 0.03, max: 0.6, step: 0.01 },
    ],
  },
  {
    id: "geom.distance_pitch",
    name: "Target Range & Angles",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Computes target yaw, pitch, and ground distance from known mounting height.",
    inputs: [{ name: "detections", type: "Detections" }],
    outputs: [
      { name: "dist_m", type: "Scalar" },
      { name: "yaw_deg", type: "Scalar" },
    ],
    params: [
      { key: "target_h_m", label: "Target Height (m)", value: 1.45, min: 0.0, max: 3.5, step: 0.05 },
      { key: "cam_h_m", label: "Camera Height (m)", value: 0.42, min: 0.0, max: 2.0, step: 0.02 },
    ],
  },

  // ── Outputs & Publish (#e5484d) ─────────────────────────────────────────────
  {
    id: "daedalus.frame_annotate",
    name: "Annotated Stream Overlay",
    source: "Daedalus",
    category: "Outputs & Publish",
    desc: "Draws bounding boxes, tag IDs, 3D axes, and crosshairs onto the video feed.",
    inputs: [
      { name: "frame", type: "Frame" },
      { name: "detections", type: "Detections" },
    ],
    outputs: [{ name: "frame", type: "Frame" }],
    params: [
      {
        key: "overlay_style",
        label: "Overlay Style",
        value: 0,
        min: 0,
        max: 2,
        step: 1,
        options: ["3D Axes + IDs", "Boxes + IDs", "Crosshair Only"],
        choice: "3D Axes + IDs",
      },
      { key: "stroke_px", label: "Line Width (px)", value: 2, min: 1, max: 5, step: 1 },
    ],
  },
  {
    id: "styx.preview_sink",
    name: "Live Preview Stream",
    source: "Styx",
    category: "Outputs & Publish",
    desc: "Encodes and streams processed video frames to Atlas and the web viewer.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [],
    params: [
      { key: "quality", label: "JPEG Quality (%)", value: 78, min: 35, max: 95, step: 5 },
      { key: "max_fps", label: "Max Stream FPS", value: 60, min: 10, max: 120, step: 5 },
    ],
  },
  {
    id: "daedalus.orion_publish",
    name: "Publish to Orion",
    source: "Daedalus",
    category: "Outputs & Publish",
    desc: "Publishes timestamped detections and 3D poses over the board's Orion bus.",
    inputs: [
      { name: "detections", type: "Detections" },
      { name: "pose", type: "Pose" },
    ],
    outputs: [],
    params: [
      { key: "rate_hz", label: "Publish Rate (Hz)", value: 90, min: 10, max: 120, step: 5 },
    ],
  },
  {
    id: "daedalus.nt4_sink",
    name: "NetworkTables 4 Output",
    source: "Daedalus",
    category: "Outputs & Publish",
    desc: "Streams target telemetry and robot field pose directly to WPILib NT4.",
    inputs: [
      { name: "pose", type: "Pose" },
      { name: "detections", type: "Detections" },
    ],
    outputs: [],
    params: [
      { key: "flush_hz", label: "Flush Rate (Hz)", value: 50, min: 10, max: 100, step: 5 },
    ],
  },
  {
    id: "daedalus.ring_indicator",
    name: "LED Ring Target Status",
    source: "Daedalus",
    category: "Outputs & Publish",
    desc: "Lights the onboard LED ring green when the pipeline has a target lock.",
    inputs: [{ name: "locked", type: "Bool" }],
    outputs: [],
    params: [
      { key: "brightness", label: "Brightness (%)", value: 65, min: 5, max: 100, step: 5 },
    ],
  },
  {
    id: "eidos:export.map_json",
    name: "3D Map JSON",
    source: "Eidos",
    category: "Outputs & Publish",
    desc: "Publishes live sparse 3D map points & keyframe trajectory (`mapping-3d-live`) to Atlas Localization.",
    inputs: [{ name: "pose", type: "Pose" }],
    outputs: [],
    params: [],
  },
  {
    id: "eidos:export.depth_json",
    name: "Depth Cloud JSON",
    source: "Eidos",
    category: "Outputs & Publish",
    desc: "Publishes live stereo or monocular depth point clouds (`mono-depth-live`) to Atlas Localization.",
    inputs: [{ name: "depth", type: "Frame" }],
    outputs: [],
    params: [],
  },
  {
    id: "styx.record_sink",
    name: "On-Board Video Recorder",
    source: "Styx",
    category: "Outputs & Publish",
    desc: "Writes compressed match footage directly to local storage when triggered.",
    inputs: [
      { name: "frame", type: "Frame" },
      { name: "enable", type: "Bool" },
    ],
    outputs: [],
    params: [
      { key: "bitrate_mbps", label: "Bitrate (Mbps)", value: 8, min: 2, max: 25, step: 1 },
    ],
  },

  // ── Math & Logic (#ec4899) ──────────────────────────────────────────────────
  {
    id: "logic.threshold_gate",
    name: "Threshold Gate",
    source: "Daedalus",
    category: "Math & Logic",
    desc: "Outputs true whenever a numeric measurement exceeds your set threshold.",
    inputs: [{ name: "value", type: "Scalar" }],
    outputs: [{ name: "active", type: "Bool" }],
    params: [
      { key: "threshold", label: "Trigger Above", value: 1, min: 0, max: 100, step: 1 },
    ],
  },
  {
    id: "logic.debounce",
    name: "Signal Debouncer",
    source: "Daedalus",
    category: "Math & Logic",
    desc: "Prevents flickering target locks by requiring N steady frames before toggling.",
    inputs: [{ name: "signal", type: "Bool" }],
    outputs: [{ name: "stable", type: "Bool" }],
    params: [
      { key: "rise_frames", label: "Lock Frames", value: 3, min: 1, max: 15, step: 1 },
      { key: "fall_frames", label: "Drop Frames", value: 5, min: 1, max: 15, step: 1 },
    ],
  },
  {
    id: "logic.bool_combine",
    name: "Boolean Logic",
    source: "Daedalus",
    category: "Math & Logic",
    desc: "Combines two boolean signals using AND, OR, or XOR logic.",
    inputs: [
      { name: "a", type: "Bool" },
      { name: "b", type: "Bool" },
    ],
    outputs: [{ name: "result", type: "Bool" }],
    params: [
      {
        key: "op",
        label: "Logic Gate",
        value: 0,
        min: 0,
        max: 2,
        step: 1,
        options: ["AND", "OR", "XOR"],
        choice: "AND",
      },
    ],
  },
  {
    id: "math.ema_smooth",
    name: "Exponential Smoothing",
    source: "Daedalus",
    category: "Math & Logic",
    desc: "Low-pass filters noisy scalar values like target yaw, pitch, or distance.",
    inputs: [{ name: "value", type: "Scalar" }],
    outputs: [{ name: "smoothed", type: "Scalar" }],
    params: [
      { key: "alpha", label: "Smoothing Alpha", value: 0.35, min: 0.05, max: 1.0, step: 0.05 },
    ],
  },
  {
    id: "math.range_clamp",
    name: "Clamp & Remap",
    source: "Daedalus",
    category: "Math & Logic",
    desc: "Clamps and scales a scalar metric into a clean normalized output range.",
    inputs: [{ name: "value", type: "Scalar" }],
    outputs: [{ name: "mapped", type: "Scalar" }],
    params: [
      { key: "in_min", label: "Input Min", value: 0, min: -100, max: 100, step: 1 },
      { key: "in_max", label: "Input Max", value: 100, min: -100, max: 200, step: 1 },
    ],
  },
  // ── AI & ML (#8b5cf6 — Eidos `eidos-ml` TFLite / Edge TPU nodes) ────────────
  {
    id: "eidos:ml.infer",
    name: "ML Inference",
    source: "Eidos",
    category: "AI & ML",
    desc: "Unified TFLite / ONNX inference (auto, object detection, image classification, or mono depth) on NPU, GPU, or CPU.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [
      { name: "output", type: "Detections" },
      { name: "classes", type: "Detections" },
      { name: "depth", type: "Frame" },
    ],
    params: [
      {
        key: "task",
        label: "Task",
        value: 0,
        min: 0,
        max: 3,
        step: 1,
        options: ["auto", "detect", "classify", "depth"],
        choice: "auto",
      },
      {
        key: "model_path",
        label: "Model Path",
        value: 0,
        min: 0,
        max: 1,
        step: 1,
        text: "/data/models/model.tflite",
        placeholder: "/data/models/model.tflite",
      },
      {
        key: "labels_path",
        label: "Labels Path",
        value: 0,
        min: 0,
        max: 1,
        step: 1,
        text: "/data/models/labels.txt",
        placeholder: "/data/models/labels.txt",
      },
      {
        key: "accelerator",
        label: "Accelerator",
        value: 0,
        min: 0,
        max: 3,
        step: 1,
        options: ["auto", "npu", "gpu", "cpu"],
        choice: "auto",
      },
      { key: "confidence", label: "Confidence", value: 0.45, min: 0.05, max: 0.99, step: 0.01 },
      { key: "top_k", label: "Top K", value: 5, min: 1, max: 20, step: 1 },
    ],
  },
  {
    id: "eidos:ml.yolo_detect",
    name: "YOLO Object Detector",
    source: "Eidos",
    category: "AI & ML",
    desc: "Runs YOLOv5/v8/v11 INT8/FP32 TFLite detection on CPU or Edge TPU NPU with live bounding-box overlay.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [
      { name: "detections", type: "Detections" },
      { name: "overlay", type: "Frame" },
    ],
    params: [
      {
        key: "model_path",
        label: "Model Path",
        value: 0,
        min: 0,
        max: 1,
        step: 1,
        text: "/data/models/model.tflite",
        placeholder: "/data/models/model.tflite",
      },
      {
        key: "labels_path",
        label: "Labels Path",
        value: 0,
        min: 0,
        max: 1,
        step: 1,
        text: "/data/models/labels.txt",
        placeholder: "/data/models/labels.txt",
      },
      { key: "confidence", label: "Confidence", value: 0.25, min: 0.05, max: 0.95, step: 0.05 },
      { key: "iou_threshold", label: "NMS IoU", value: 0.45, min: 0.05, max: 0.95, step: 0.05 },
      {
        key: "accelerator",
        label: "Accelerator",
        value: 0,
        min: 0,
        max: 2,
        step: 1,
        options: ["auto", "cpu", "npu"],
        choice: "auto",
      },
      {
        key: "npu_device",
        label: "NPU Device",
        value: 0,
        min: 0,
        max: 1,
        step: 1,
        text: "/dev/apex_0",
        placeholder: "/dev/apex_0",
      },
      {
        key: "draw_overlay",
        label: "Draw Overlay",
        value: 1,
        min: 0,
        max: 1,
        step: 1,
        options: ["false", "true"],
        choice: "true",
      },
    ],
  },
  {
    id: "eidos:ml.classify",
    name: "AI Image Classifier",
    source: "Eidos",
    category: "AI & ML",
    desc: "Runs TFLite image classification (MobileNet / EfficientNet) on CPU or Edge TPU NPU returning top-K classes.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "classes", type: "Detections" }],
    params: [
      {
        key: "model_path",
        label: "Model Path",
        value: 0,
        min: 0,
        max: 1,
        step: 1,
        text: "/data/models/classifier.tflite",
        placeholder: "/data/models/classifier.tflite",
      },
      {
        key: "labels_path",
        label: "Labels Path",
        value: 0,
        min: 0,
        max: 1,
        step: 1,
        text: "/data/models/labels.txt",
        placeholder: "/data/models/labels.txt",
      },
      { key: "top_k", label: "Top-K", value: 5, min: 1, max: 20, step: 1 },
      {
        key: "accelerator",
        label: "Accelerator",
        value: 0,
        min: 0,
        max: 2,
        step: 1,
        options: ["auto", "cpu", "npu"],
        choice: "auto",
      },
      {
        key: "npu_device",
        label: "NPU Device",
        value: 0,
        min: 0,
        max: 1,
        step: 1,
        text: "/dev/apex_0",
        placeholder: "/dev/apex_0",
      },
    ],
  },
  {
    id: "eidos:export.detections_2d_json",
    name: "2D Detections JSON",
    source: "Eidos",
    category: "AI & ML",
    desc: "Publishes 2D YOLO bounding boxes and top-K classifications as structured JSON over Orion / PDLib.",
    inputs: [
      { name: "detections", type: "Detections" },
      { name: "classes", type: "Detections" },
    ],
    outputs: [{ name: "json", type: "Scalar" }],
    params: [],
  },

  // ── Atlas's words and fallback ports/params for canonical board node kinds (overridden by live board catalog when present). ──
  {
    id: "styx.source",
    name: "Camera Input",
    source: "Styx",
    category: "Camera & Input",
    desc: "Frames from one of the board's cameras.",
    inputs: [],
    outputs: [{ name: "frame", type: "Frame" }],
    params: [],
  },
  {
    id: "eidos:filter.contrast_stretch",
    name: "Contrast Stretch",
    source: "Eidos",
    category: "Filters & Preprocess",
    desc: "Stretches the brightness between Low and High to the full range, so a dim or flat picture uses all of it.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "frame", type: "Frame" }],
    params: [
      { key: "low", label: "Low", value: 0, min: 0, max: 255, step: 1 },
      { key: "high", label: "High", value: 255, min: 0, max: 255, step: 1 },
    ],
  },
  {
    id: "eidos:detectors.apriltag_pose",
    name: "AprilTag Pose",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Finds AprilTags in a frame and solves each tag's 3D pose.",
    inputs: [
      { name: "frame", type: "Frame" },
      { name: "calibration", type: "Scalar" },
      { name: "extrinsics", type: "Pose" },
    ],
    outputs: [
      { name: "detections", type: "Detections" },
      { name: "pose", type: "Pose" },
    ],
    params: [
      {
        key: "family",
        label: "Tag Family",
        value: 0,
        min: 0,
        max: 6,
        step: 1,
        options: [...PARAM_FALLBACK_OPTIONS.family!],
        choice: "apriltag_36h11",
      },
      {
        key: "pnp_algorithm",
        label: "PnP Algorithm",
        value: 0,
        min: 0,
        max: 2,
        step: 1,
        options: [...PARAM_FALLBACK_OPTIONS.pnp_algorithm!],
        choice: "sqpnp",
      },
      { key: "tag_size_m", label: "Tag Size (m)", value: 0.1651, min: 0.01, max: 1.0, step: 0.005 },
      { key: "pyramid_level", label: "Pyramid Level", value: 1, min: 0, max: 3, step: 1 },
      { key: "tracked", label: "Tracked", value: 0, min: 0, max: 1, step: 1, options: ["true", "false"], choice: "true" },
    ],
  },
  {
    id: "eidos:export.apriltag_json",
    name: "AprilTag JSON",
    source: "Eidos",
    category: "Outputs & Publish",
    desc: "Writes the tags found, their poses and the fused camera pose as JSON for the board to publish.",
    inputs: [
      { name: "detections", type: "Detections" },
      { name: "pose", type: "Pose" },
    ],
    outputs: [],
    params: [],
  },
  {
    id: "eidos:mapping.live_map",
    name: "Live 3D Mapper",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Builds a 3D map of the field from the camera's poses and depth as the robot moves.",
    inputs: [
      { name: "frame", type: "Frame" },
      { name: "detections", type: "Detections" },
      { name: "depth", type: "Frame" },
      { name: "calibration", type: "Scalar" },
      { name: "extrinsics", type: "Pose" },
      { name: "imu", type: "Pose" },
    ],
    outputs: [
      { name: "map", type: "Mesh" },
      { name: "pose", type: "Pose" },
    ],
    params: [
      {
        key: "lens_model",
        label: "Lens Model",
        value: 0,
        min: 0,
        max: 2,
        step: 1,
        options: [...PARAM_FALLBACK_OPTIONS.lens_model!],
        choice: "pinhole",
      },
      { key: "voxel_size_m", label: "Voxel Size (m)", value: 0.05, min: 0.01, max: 0.25, step: 0.01 },
    ],
  },
  {
    id: "eidos:dense.map",
    name: "Dense Depth Map",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Estimates depth for the whole picture from one camera's keyframes.",
    inputs: [
      { name: "frame", type: "Frame" },
      { name: "pose", type: "Pose" },
      { name: "calibration", type: "Scalar" },
      { name: "extrinsics", type: "Pose" },
    ],
    outputs: [
      { name: "depth", type: "Frame" },
      { name: "mesh", type: "Mesh" },
    ],
    params: [
      {
        key: "lens_model",
        label: "Lens Model",
        value: 0,
        min: 0,
        max: 2,
        step: 1,
        options: [...PARAM_FALLBACK_OPTIONS.lens_model!],
        choice: "pinhole",
      },
      {
        key: "colormap",
        label: "Colormap",
        value: 0,
        min: 0,
        max: 3,
        step: 1,
        options: [...PARAM_FALLBACK_OPTIONS.colormap!],
        choice: "turbo",
      },
      { key: "max_depth_m", label: "Max Depth (m)", value: 6.0, min: 0.5, max: 20.0, step: 0.5 },
    ],
  },
  {
    id: "eidos:depth.stereo",
    name: "Stereo Depth",
    source: "Eidos",
    category: "Camera & Input",
    desc: "Depth from a left and right picture of the same scene.",
    inputs: [
      { name: "left", type: "Frame" },
      { name: "right", type: "Frame" },
      { name: "calibration", type: "Scalar" },
      { name: "extrinsics", type: "Pose" },
    ],
    outputs: [
      { name: "depth", type: "Frame" },
      { name: "disparity", type: "Gray" },
      { name: "points", type: "Mesh" },
    ],
    params: [
      {
        key: "algorithm",
        label: "Algorithm",
        value: 0,
        min: 0,
        max: 1,
        step: 1,
        options: ["sgbm", "bm"],
        choice: "sgbm",
      },
      { key: "num_disparities", label: "Disparities", value: 64, min: 16, max: 160, step: 16 },
      { key: "block_size", label: "Block Size", value: 5, min: 3, max: 15, step: 2, odd: true },
      { key: "max_depth_m", label: "Max Depth (m)", value: 6.0, min: 0.5, max: 20.0, step: 0.5 },
    ],
  },
  // ── Atomic AprilTag / ArUco & Localization Stages (for openable Eidos Node Groups) ──
  {
    id: "eidos:pyramid.build",
    name: "Pyramid Build",
    source: "Eidos",
    category: "Filters & Preprocess",
    desc: "Builds multi-scale downsampled image pyramid levels for fast quad search.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "pyramid", type: "Gray" }],
    params: [
      { key: "levels", label: "Levels", value: 2, min: 1, max: 4, step: 1 },
      { key: "scale", label: "Scale Factor", value: 0.5, min: 0.25, max: 0.9, step: 0.05 },
    ],
  },
  {
    id: "eidos:aruco.mask_prep_runs",
    name: "Adaptive Mask & Runs",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Computes adaptive binary threshold mask and horizontal run-length segments.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "runs", type: "Mask" }],
    params: [
      { key: "window_size", label: "Window Size", value: 15, min: 5, max: 45, step: 2, odd: true },
      { key: "threshold_offset", label: "Threshold Offset", value: 5, min: -25, max: 25, step: 1 },
    ],
  },
  {
    id: "eidos:aruco.quads_from_runs",
    name: "Quad Extraction",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Extracts candidate four-corner marker quads from run-length connected components.",
    inputs: [{ name: "runs", type: "Mask" }],
    outputs: [{ name: "quads", type: "Detections" }],
    params: [
      { key: "min_perimeter_px", label: "Min Perimeter (px)", value: 32, min: 12, max: 400, step: 4 },
      { key: "max_quads", label: "Max Quads", value: 64, min: 4, max: 256, step: 4 },
    ],
  },
  {
    id: "eidos:aruco.decode",
    name: "Tag Bit Decode",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Samples interior tag bit grids inside candidate quads against the selected dictionary.",
    inputs: [
      { name: "frame", type: "Frame" },
      { name: "quads", type: "Detections" },
    ],
    outputs: [{ name: "candidates", type: "Detections" }],
    params: [
      {
        key: "family",
        label: "Tag Family",
        value: 0,
        min: 0,
        max: PARAM_FALLBACK_OPTIONS.family!.length - 1,
        step: 1,
        options: [...PARAM_FALLBACK_OPTIONS.family!],
        choice: "apriltag_36h11",
      },
    ],
  },
  {
    id: "eidos:aruco.validate",
    name: "Tag Validation",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Rejects false positives using Hamming distance, border contrast, and decision margin.",
    inputs: [
      { name: "frame", type: "Frame" },
      { name: "candidates", type: "Detections" },
    ],
    outputs: [{ name: "detections", type: "Detections" }],
    params: [
      { key: "max_hamming", label: "Max Hamming", value: 1, min: 0, max: 3, step: 1 },
      { key: "min_margin", label: "Min Margin", value: 20, min: 0, max: 100, step: 2 },
    ],
  },
  {
    id: "eidos:aruco.refine",
    name: "Subpixel Corner Refine",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Refines validated tag corner coordinates to sub-pixel accuracy along image gradients.",
    inputs: [
      { name: "frame", type: "Frame" },
      { name: "detections", type: "Detections" },
    ],
    outputs: [{ name: "refined_corners", type: "Detections" }],
    params: [
      { key: "window_radius", label: "Window Radius", value: 3, min: 1, max: 9, step: 1 },
      { key: "iterations", label: "Iterations", value: 10, min: 1, max: 30, step: 1 },
    ],
  },
  {
    id: "eidos:aruco.pose",
    name: "Single-Tag PnP Pose",
    source: "Eidos",
    category: "AprilTag & Fiducials",
    desc: "Solves 6-DOF camera-to-tag pose for each refined tag using camera intrinsics.",
    inputs: [
      { name: "refined_corners", type: "Detections" },
      { name: "calibration", type: "Scalar" },
      { name: "extrinsics", type: "Pose" },
    ],
    outputs: [{ name: "poses", type: "Pose" }],
    params: [
      { key: "tag_size_m", label: "Tag Size (m)", value: 0.1651, min: 0.01, max: 1.0, step: 0.005 },
      {
        key: "pnp_algorithm",
        label: "PnP Algorithm",
        value: 0,
        min: 0,
        max: PARAM_FALLBACK_OPTIONS.pnp_algorithm!.length - 1,
        step: 1,
        options: [...PARAM_FALLBACK_OPTIONS.pnp_algorithm!],
        choice: "sqpnp",
      },
    ],
  },
  {
    id: "eidos:aruco.multi_tag_pose",
    name: "Multi-Tag Field Solve",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Jointly solves robot/camera pose in field coordinates across all visible fiducials.",
    inputs: [
      { name: "detections", type: "Detections" },
      { name: "refined_corners", type: "Detections" },
      { name: "known_tags", type: "Scalar" },
      { name: "calibration", type: "Scalar" },
      { name: "extrinsics", type: "Pose" },
    ],
    outputs: [{ name: "pose", type: "Pose" }],
    params: [
      { key: "tag_size_m", label: "Tag Size (m)", value: 0.1651, min: 0.01, max: 1.0, step: 0.005 },
      { key: "reproj_max_px", label: "Max Reproj (px)", value: 4.0, min: 0.5, max: 20.0, step: 0.5 },
    ],
  },
  {
    id: "eidos:localization.imu_fuse",
    name: "IMU + Vision Fuse",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Fuses high-rate board IMU orientation/gyro with visual multi-tag field poses.",
    inputs: [
      { name: "pose", type: "Pose" },
      { name: "imu", type: "Scalar" },
    ],
    outputs: [
      { name: "fused_pose", type: "Pose" },
      { name: "status", type: "Scalar" },
    ],
    params: [
      { key: "gyro_weight", label: "Gyro Weight", value: 0.85, min: 0.0, max: 1.0, step: 0.05 },
      { key: "vision_weight", label: "Vision Weight", value: 0.15, min: 0.0, max: 1.0, step: 0.05 },
    ],
  },
  {
    id: "eidos:export.depth_json",
    name: "Depth Cloud JSON",
    source: "Eidos",
    category: "Outputs & Publish",
    desc: "Publishes depth grid, confidence, and point cloud summary over Orion.",
    inputs: [{ name: "depth", type: "Frame" }],
    outputs: [],
    params: [],
  },
  {
    id: "eidos:export.map_json",
    name: "3D Map JSON",
    source: "Eidos",
    category: "Outputs & Publish",
    desc: "Publishes SLAM pose, tracked 2D features, keyframes, and sparse 3D map over Orion.",
    inputs: [
      { name: "pose", type: "Pose" },
      { name: "map", type: "Mesh" },
    ],
    outputs: [],
    params: [],
  },
  // ── Atomic Feature, Mapping & Unified Multi-Camera Depth Stages ───────────────────────────────
  {
    id: "eidos:features.detect",
    name: "Feature Detect",
    source: "Eidos",
    category: "Features & Motion",
    desc: "Extracts FAST/ORB keypoints and binary descriptors from the image pyramid.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [{ name: "features", type: "Detections" }],
    params: [
      { key: "max_features", label: "Max Features", value: 400, min: 50, max: 2000, step: 50 },
      { key: "fast_threshold", label: "FAST Threshold", value: 18, min: 5, max: 80, step: 1 },
    ],
  },
  {
    id: "eidos:features.match",
    name: "Feature Match",
    source: "Eidos",
    category: "Features & Motion",
    desc: "Matches keypoints across consecutive frames or stereo pairs with Lowe ratio rejection.",
    inputs: [
      { name: "features", type: "Detections" },
      { name: "frame", type: "Frame" },
    ],
    outputs: [{ name: "tracks", type: "Detections" }],
    params: [
      { key: "ratio_thresh", label: "Ratio Test", value: 0.75, min: 0.4, max: 0.98, step: 0.02 },
    ],
  },
  {
    id: "eidos:mapping.vo_track",
    name: "Visual Odometry Track",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Estimates frame-to-frame 6-DoF camera motion from tracked feature correspondences.",
    inputs: [
      { name: "tracks", type: "Detections" },
      { name: "calibration", type: "Scalar" },
      { name: "detections", type: "Detections" },
    ],
    outputs: [
      { name: "pose", type: "Pose" },
      { name: "keyframes", type: "Mesh" },
    ],
    params: [
      { key: "ransac_px", label: "RANSAC Error (px)", value: 2.0, min: 0.5, max: 10.0, step: 0.25 },
    ],
  },
  {
    id: "eidos:mapping.bundle_adjust",
    name: "Local Bundle Adjust",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Optimizes recent keyframes, 3D map landmarks, and AprilTag anchors jointly.",
    inputs: [
      { name: "pose", type: "Pose" },
      { name: "keyframes", type: "Mesh" },
      { name: "imu", type: "Scalar" },
    ],
    outputs: [
      { name: "pose", type: "Pose" },
      { name: "map", type: "Mesh" },
    ],
    params: [
      { key: "window_size", label: "Keyframe Window", value: 8, min: 3, max: 30, step: 1 },
    ],
  },
  {
    id: "eidos:depth.mono_infer",
    name: "Mono Depth Infer",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Runs monocular depth estimation on a single camera stream using CPU or NPU.",
    inputs: [
      { name: "cam_0", type: "Frame" },
      { name: "calibration", type: "Scalar" },
    ],
    outputs: [
      { name: "depth", type: "Frame" },
      { name: "confidence", type: "Mask" },
    ],
    params: [
      { key: "accelerator", label: "Accelerator", value: 0, min: 0, max: 2, step: 1, options: ["auto", "npu", "cpu"], choice: "auto" },
    ],
  },
  {
    id: "eidos:depth.stereo_match",
    name: "Stereo Match",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Computes rectified stereo disparity between calibrated camera pairs.",
    inputs: [
      { name: "cam_0", type: "Frame" },
      { name: "cam_1", type: "Frame" },
      { name: "calibration", type: "Scalar" },
      { name: "extrinsics", type: "Pose" },
    ],
    outputs: [
      { name: "disparity", type: "Frame" },
      { name: "confidence", type: "Mask" },
    ],
    params: [
      { key: "algorithm", label: "Algorithm", value: 0, min: 0, max: 1, step: 1, options: ["sgbm", "bm"], choice: "sgbm" },
      { key: "num_disparities", label: "Disparities", value: 64, min: 16, max: 256, step: 16 },
    ],
  },
  {
    id: "eidos:depth.fuse_multicam",
    name: "Multi-Cam Depth Fuse",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Fuses depth/disparity maps across 1..N cameras into one metric depth grid & cloud.",
    inputs: [
      { name: "depth_0", type: "Frame" },
      { name: "confidence", type: "Mask" },
      { name: "extrinsics", type: "Pose" },
    ],
    outputs: [
      { name: "depth", type: "Frame" },
      { name: "cloud", type: "Mesh" },
    ],
    params: [
      { key: "max_range_m", label: "Max Range (m)", value: 6.0, min: 1.0, max: 20.0, step: 0.5 },
    ],
  },
  {
    id: "eidos:depth.unified",
    name: "Unified Multi-Cam Depth",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Single unified depth stage: 1 camera runs mono depth, 2+ cameras run stereo/multi-view depth automatically.",
    inputs: [
      { name: "cam_0", type: "Frame" },
      { name: "calibration", type: "Scalar" },
      { name: "extrinsics", type: "Pose" },
    ],
    outputs: [
      { name: "depth", type: "Frame" },
      { name: "cloud", type: "Mesh" },
    ],
    params: [
      { key: "algorithm", label: "Stereo Algorithm", value: 0, min: 0, max: 1, step: 1, options: ["sgbm", "bm"], choice: "sgbm" },
      { key: "max_range_m", label: "Max Range (m)", value: 6.0, min: 1.0, max: 20.0, step: 0.5 },
    ],
  },
  // ── Orion Pub/Sub, Side-by-Side Stereo Split, Generic JSON & Conditional Logic ────────────────
  {
    id: "orion.subscribe",
    name: "Orion Subscribe",
    source: "Daedalus",
    category: "Camera & Input",
    desc: "Subscribes live to any Orion topic on this board or a peer Raze over the network.",
    inputs: [{ name: "fallback", type: "Any" }],
    outputs: [{ name: "value", type: "Any" }],
    params: [
      { key: "peer", label: "Board / Peer", value: 0, min: 0, max: 1, step: 1, text: "local", placeholder: "local or host:port" },
      { key: "topic", label: "Orion Topic", value: 0, min: 0, max: 1, step: 1, text: "vision.apriltag-live.detections", placeholder: "vision.apriltag-live.detections" },
      { key: "wait_ms", label: "Wait (ms)", value: 0, min: 0, max: 500, step: 5 },
    ],
  },
  {
    id: "orion.trigger",
    name: "Trigger Button",
    source: "Daedalus",
    category: "Camera & Input",
    desc: "Adds a clickable action button in Graph & Simple View that fires a live Orion trigger pulse (e.g. Reset Map, Pause Map).",
    inputs: [],
    outputs: [{ name: "value", type: "Bool" }],
    params: [
      { key: "peer", label: "Board / Peer", value: 0, min: 0, max: 1, step: 1, text: "local", placeholder: "local" },
      { key: "topic", label: "Trigger Topic", value: 0, min: 0, max: 1, step: 1, text: "trigger.mapping.reset", placeholder: "trigger.mapping.reset" },
      { key: "label", label: "Button Label", value: 0, min: 0, max: 1, step: 1, text: "Reset Map", placeholder: "Reset Map" },
    ],
  },
  {
    id: "orion.publish",
    name: "Orion Publish",
    source: "Daedalus",
    category: "Outputs & Publish",
    desc: "Publishes any typed output onto a named Orion topic for other pipelines or boards.",
    inputs: [{ name: "value", type: "Any" }],
    outputs: [{ name: "out", type: "Any" }],
    params: [
      { key: "topic", label: "Orion Topic", value: 0, min: 0, max: 1, step: 1, text: "vision.output", placeholder: "vision.apriltag-live.detections" },
    ],
  },
  {
    id: "eidos:led.play",
    name: "LED Play",
    source: "Eidos",
    category: "Outputs & Publish",
    desc: "Triggers or queues a named LED Studio animation on the board's LED ring whenever a detection, ML result, count, or condition is active.",
    inputs: [
      { name: "when", type: "Bool" },
      { name: "detections", type: "Detections" },
      { name: "ml", type: "Any" },
      { name: "count", type: "Scalar" },
    ],
    outputs: [{ name: "command", type: "Any" }],
    params: [
      { key: "animation", label: "Animation", value: 0, min: 0, max: 1, step: 1, text: "target", placeholder: "target" },
      { key: "else_animation", label: "Else Animation", value: 0, min: 0, max: 1, step: 1, text: "", placeholder: "looking (optional)" },
      {
        key: "queue_mode",
        label: "Queue Mode",
        value: 0,
        min: 0,
        max: 4,
        step: 1,
        options: ["replace", "queue", "interrupt", "once", "clear"],
        choice: "replace",
      },
      { key: "priority", label: "Priority", value: 50, min: 0, max: 100, step: 5 },
      { key: "ttl_ms", label: "TTL (ms)", value: 500, min: 0, max: 60000, step: 50 },
      { key: "duration_ms", label: "Duration (ms)", value: 0, min: 0, max: 60000, step: 100 },
      { key: "brightness", label: "Brightness % (0 = board)", value: 0, min: 0, max: 100, step: 5 },
      { key: "source", label: "Source Label", value: 0, min: 0, max: 1, step: 1, text: "", placeholder: "graph name (auto)" },
    ],
  },
  {
    id: "eidos:stereo.split_sbs",
    name: "Split Side-by-Side Stereo",
    source: "Eidos",
    category: "Camera & Input",
    desc: "Splits a single side-by-side stereo camera frame into synchronized Left and Right frames.",
    inputs: [{ name: "frame", type: "Frame" }],
    outputs: [
      { name: "left", type: "Frame" },
      { name: "right", type: "Frame" },
    ],
    params: [
      { key: "swap_lr", label: "Swap Left / Right", value: 0, min: 0, max: 1, step: 1, options: ["false", "true"], choice: "false" },
    ],
  },
  // Legacy stored graph compatibility aliases (rendered cleanly as Orion Subscribe / Orion Publish)
  {
    id: "daedalus:pipeline.subscribe",
    name: "Orion Subscribe",
    source: "Daedalus",
    category: "Camera & Input",
    desc: "Subscribes live to an Orion topic on this board or a peer board.",
    inputs: [{ name: "fallback", type: "Any" }],
    outputs: [{ name: "value", type: "Any" }],
    params: [
      { key: "peer", label: "Board / Peer", value: 0, min: 0, max: 1, step: 1, text: "local", placeholder: "local or host:port" },
      { key: "topic", label: "Orion Topic", value: 0, min: 0, max: 1, step: 1, text: "vision.apriltag-live.detections", placeholder: "vision.apriltag-live.detections" },
      { key: "source_pipeline", label: "Source Pipeline", value: 0, min: 0, max: 1, step: 1, text: "apriltag-live", placeholder: "apriltag-live" },
      { key: "channel", label: "Channel", value: 0, min: 0, max: 1, step: 1, text: "detections", placeholder: "detections" },
    ],
  },
  {
    id: "daedalus:pipeline.publish",
    name: "Orion Publish",
    source: "Daedalus",
    category: "Outputs & Publish",
    desc: "Publishes any value onto an Orion topic for downstream pipelines or peer boards.",
    inputs: [{ name: "value", type: "Any" }],
    outputs: [{ name: "out", type: "Any" }],
    params: [
      { key: "topic", label: "Orion Topic", value: 0, min: 0, max: 1, step: 1, text: "vision.output", placeholder: "vision.apriltag-live.detections" },
      { key: "channel", label: "Channel", value: 0, min: 0, max: 1, step: 1, text: "detections", placeholder: "detections" },
    ],
  },
  {
    id: "daedalus:data.to_json",
    name: "To JSON",
    source: "Daedalus",
    category: "Math & Logic",
    desc: "Optional formatter that serializes ANY value into a JSON string (default pipelines publish typed data directly via Orion Publish).",
    inputs: [{ name: "value", type: "Any" }],
    outputs: [{ name: "json", type: "Scalar" }],
    params: [
      { key: "pretty", label: "Pretty Print", value: 0, min: 0, max: 1, step: 1, options: ["false", "true"], choice: "false" },
      { key: "topic_suffix", label: "Topic Suffix", value: 0, min: 0, max: 1, step: 1, text: "output", placeholder: "output" },
    ],
  },
  {
    id: "logic.switch",
    name: "Branch Switch",
    source: "Daedalus",
    category: "Math & Logic",
    desc: "Routes either the True or False branch of ANY type based on a live boolean condition.",
    inputs: [
      { name: "cond", type: "Bool" },
      { name: "if_true", type: "Any" },
      { name: "if_false", type: "Any" },
    ],
    outputs: [{ name: "out", type: "Any" }],
    params: [
      { key: "active_branch", label: "Preview Branch", value: 0, min: 0, max: 1, step: 1, options: ["true", "false"], choice: "true" },
    ],
  },
  {
    id: "logic.gate",
    name: "Signal Gate",
    source: "Daedalus",
    category: "Math & Logic",
    desc: "Passes ANY typed value downstream only while the boolean gate condition is satisfied.",
    inputs: [
      { name: "cond", type: "Bool" },
      { name: "input", type: "Any" },
    ],
    outputs: [{ name: "out", type: "Any" }],
    params: [
      { key: "invert", label: "Invert Gate", value: 0, min: 0, max: 1, step: 1, options: ["false", "true"], choice: "false" },
    ],
  },
  {
    id: "logic.coalesce",
    name: "Coalesce",
    source: "Daedalus",
    category: "Math & Logic",
    desc: "Emits the primary signal of ANY type when present, otherwise falls back to the secondary input.",
    inputs: [
      { name: "primary", type: "Any" },
      { name: "fallback", type: "Any" },
    ],
    outputs: [{ name: "out", type: "Any" }],
    params: [],
  },
  {
    id: "logic.compare",
    name: "Compare",
    source: "Daedalus",
    category: "Math & Logic",
    desc: "Compares a numeric scalar against a threshold and outputs a boolean trigger.",
    inputs: [{ name: "value", type: "Scalar" }],
    outputs: [{ name: "result", type: "Bool" }],
    params: [
      { key: "op", label: "Operator", value: 0, min: 0, max: 4, step: 1, options: [">", ">=", "==", "<=", "<"], choice: ">" },
      { key: "threshold", label: "Threshold", value: 0.5, min: -100, max: 1000, step: 0.05 },
    ],
  },
];

/** Deprecated bespoke per-pipeline JSON exporters hidden from the default Nodes palette
 *  in favor of generic `daedalus:data.to_json` + `orion.publish` (still kept resolvable for legacy stored graphs). */
export const DEPRECATED_EXPORT_NODE_IDS: ReadonlySet<string> = new Set([
  "eidos:export.apriltag_json",
  "eidos:export.map_json",
  "eidos:export.depth_json",
  "eidos:export.detections_2d_json",
]);

/** Dedicated first-class Orion, Logic & Unified Depth nodes surfaced in the collapsible "Orion & Logic" palette section. */
export const ORION_AND_LOGIC_IDS = [
  "orion.subscribe",
  "orion.trigger",
  "orion.publish",
  "daedalus:data.to_json",
  "logic.switch",
  "logic.gate",
  "logic.coalesce",
  "logic.compare",
  "eidos:stereo.split_sbs",
  "eidos:depth.unified",
] as const;

export const ORION_AND_LOGIC_NODES: CatalogNode[] = ORION_AND_LOGIC_IDS.map((id) =>
  EIDOS_CATALOG.find((n) => n.id === id)!,
);
