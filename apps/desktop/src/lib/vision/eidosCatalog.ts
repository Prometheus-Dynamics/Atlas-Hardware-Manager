// Curated Vision Operator Catalog for Atlas Pipelines (Scratch-style color-coded categories).
// Plain-English node names and 1-line descriptions across 8 intuitive vision categories,
// plus the compact MCU-compatible node catalog (`cam`, `blur`, `threshold`, `sobel`, `otsu`, `ccl`, `fast`, `apriltag`, `out`).

export type SocketType =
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
  shape: "circle" | "diamond" | "square" | "hex";
  color: string;
  label: string;
};

export const SOCKET_META: Record<SocketType, SocketMeta> = {
  Frame:      { type: "Frame",      shape: "circle",  color: "#38bdf8", label: "Color Frame" },
  Gray:       { type: "Gray",       shape: "circle",  color: "#94a3b8", label: "Grayscale" },
  Mask:       { type: "Mask",       shape: "square",  color: "#f59e0b", label: "Binary Mask" },
  Detections: { type: "Detections", shape: "diamond", color: "#10b981", label: "Detections" },
  Pose:       { type: "Pose",       shape: "hex",     color: "#a855f7", label: "3D Pose" },
  Scalar:     { type: "Scalar",     shape: "square",  color: "#ec4899", label: "Scalar / Value" },
  Bool:       { type: "Bool",       shape: "diamond", color: "#eab308", label: "Boolean" },
  Mesh:       { type: "Mesh",       shape: "hex",     color: "#14b8a6", label: "3D Map / Mesh" },
};

export type NodeSource = "Eidos" | "Styx" | "Daedalus" | "Lemnos";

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
  { id: "Math & Logic",          label: "Math & Logic",          color: "#ec4899", shortDesc: "Gates, debouncing, boolean logic & smoothing" },
];

export const CATEGORY_COLOR: Record<string, string> = Object.fromEntries(
  PALETTE_CATEGORIES.map((c) => [c.id, c.color]),
);

export function inferPaletteCategory(rawCat: string, rawId = ""): PaletteCategory {
  const idLo = rawId.trim().toLowerCase();
  const catLo = rawCat.trim().toLowerCase();
  const hay = `${catLo} ${idLo}`;
  if (idLo.startsWith("lemnos.") || catLo === "sensors" || catLo === "sensor") {
    return "Sensors";
  }
  if (hay.includes("imu_fuse") || hay.includes("multi_tag_pose") || hay.includes("localization")) {
    return "Pose & Geometry";
  }
  if (hay.includes("imu") || hay.includes("magnetometer") || hay.includes("thermal") || hay.includes("power_monitor") || hay.includes("orientation")) {
    return "Sensors";
  }
  if (hay.includes("cam") || hay.includes("styx.source") || hay.includes("stereo") || hay.includes("undistort") || hay.includes("crop") || hay.includes("resize") || hay.includes("flip") || hay.includes("input")) {
    return "Camera & Input";
  }
  if (idLo.startsWith("eidos:ml.") || idLo === "eidos:export.detections_2d_json" || catLo === "ml" || catLo === "ai & ml") {
    return "AI & ML";
  }
  if (hay.includes("apriltag") || hay.includes("aruco") || hay.includes("fiducial") || hay.includes("tag_")) {
    return "AprilTag & Fiducials";
  }
  if (hay.includes("hsv") || hay.includes("lab") || hay.includes("rgb") || hay.includes("color") || hay.includes("thresh") || hay.includes("otsu") || hay.includes("gray") || hay.includes("wb")) {
    return "Color & Threshold";
  }
  if (hay.includes("contour") || hay.includes("morph") || hay.includes("erode") || hay.includes("dilate") || hay.includes("ccl") || hay.includes("blob") || hay.includes("hull")) {
    return "Contours & Morphology";
  }
  if (hay.includes("blur") || hay.includes("sobel") || hay.includes("canny") || hay.includes("clahe") || hay.includes("sharpen") || hay.includes("filter") || hay.includes("fast") || hay.includes("preprocess") || hay.includes("bilateral")) {
    return "Filters & Preprocess";
  }
  if (hay.includes("pose") || hay.includes("geom") || hay.includes("pnp") || hay.includes("kalman") || hay.includes("triangul") || hay.includes("transform")) {
    return "Pose & Geometry";
  }
  if (hay.includes("export") || hay.includes("publish") || hay.includes("sink") || hay.includes("preview") || hay.includes("annotate") || hay.includes("nt4") || hay.includes("orion") || hay.includes("record") || hay.includes("led") || hay.includes("out")) {
    return "Outputs & Publish";
  }
  return "Math & Logic";
}

export const TAG_FAMILIES: string[] = [
  "tag36h11",
  "tag16h5",
  "tag25h9",
  "tag36h10",
  "ArUco 4x4",
  "ArUco 5x5",
  "ArUco 6x6",
];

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
  /** Optional free-text string value (e.g. MJPEG URL, NT4 table, Orion peer ID). */
  text?: string;
  placeholder?: string;
};

export type CatalogNode = {
  id: string;
  name: string;
  source: NodeSource;
  category: PaletteCategory;
  desc: string;
  inputs: CatalogPort[];
  outputs: CatalogPort[];
  params: CatalogParam[];
  /** Typical average execution time in microseconds (µs). */
  baseUs?: number;
};

export const EIDOS_CATALOG: CatalogNode[] = [
  // ── Sensors (#f97316 — Lemnos Daedalus sources) ─────────────────────────────
  {
    id: "lemnos.imu",
    name: "Lemnos IMU",
    source: "Lemnos",
    category: "Sensors",
    desc: "Streams live board accelerometer and gyroscope readings from Lemnos.",
    inputs: [],
    outputs: [
      { name: "accel", type: "Scalar" },
      { name: "gyro", type: "Scalar" },
    ],
    params: [],
    baseUs: 40,
  },
  {
    id: "lemnos.orientation",
    name: "Lemnos Orientation",
    source: "Lemnos",
    category: "Sensors",
    desc: "Streams hardware-fused board quaternion and roll/pitch/yaw heading.",
    inputs: [],
    outputs: [{ name: "orientation", type: "Pose" }],
    params: [],
    baseUs: 35,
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
    baseUs: 40,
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
    baseUs: 30,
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
    baseUs: 25,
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
    baseUs: 30,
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
    baseUs: 35,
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
    baseUs: 35,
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
    baseUs: 20,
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
    baseUs: 120,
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
    ],
    outputs: [
      { name: "depth", type: "Frame" },
      { name: "pose", type: "Pose" },
    ],
    params: [
      { key: "min_parallax_px", label: "Min Parallax (px)", value: 14, min: 4, max: 48, step: 2 },
      { key: "max_depth_m", label: "Max Depth (m)", value: 6, min: 1, max: 15, step: 0.5 },
    ],
    baseUs: 3400,
  },
  {
    id: "eidos:depth.stereo_sgbm",
    name: "Stereo Depth & 3D Map",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Computes dense metric stereo disparity depth clouds & 3D reconstruction maps (`stereo-depth-live` / `stereo-mapping-3d-live`).",
    inputs: [
      { name: "left", type: "Frame" },
      { name: "right", type: "Frame" },
      { name: "orientation", type: "Pose" },
    ],
    outputs: [
      { name: "depth", type: "Frame" },
      { name: "map", type: "Pose" },
    ],
    params: [
      { key: "num_disparities", label: "Disparities", value: 64, min: 16, max: 160, step: 16 },
      { key: "max_depth_m", label: "Max Depth (m)", value: 6, min: 1, max: 15, step: 0.5 },
    ],
    baseUs: 4100,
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
    baseUs: 920,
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
    baseUs: 1380,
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
    baseUs: 1150,
  },
  {
    id: "eidos:stereo.split_sbs",
    name: "Side-by-Side Stereo Split",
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
    baseUs: 190,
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
    baseUs: 110,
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
    baseUs: 120,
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
    baseUs: 85,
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
    baseUs: 60,
  },
  {
    id: "eidos:localization.multi_pose_fuse",
    name: "Multi-Cam + IMU 6-DOF Fusion",
    source: "Eidos",
    category: "Pose & Geometry",
    desc: "Fuses local AprilTag poses, external Limelight/PhotonVision/Orion poses, and live IMU into one 6-DOF field pose.",
    inputs: [
      { name: "primary_pose", type: "Pose" },
      { name: "external_pose", type: "Pose" },
      { name: "imu", type: "Pose" },
    ],
    outputs: [{ name: "robot_pose", type: "Pose" }],
    params: [
      { key: "vision_weight", label: "Vision Weight", value: 0.75, min: 0.05, max: 1.0, step: 0.05 },
      { key: "imu_weight", label: "IMU Weight", value: 0.85, min: 0.05, max: 1.0, step: 0.05 },
      { key: "max_age_ms", label: "Max Stale (ms)", value: 250, min: 50, max: 1500, step: 25 },
    ],
    baseUs: 320,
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
    baseUs: 1150,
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
    baseUs: 240,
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
    baseUs: 510,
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
    baseUs: 210,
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
    baseUs: 190,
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
    baseUs: 980,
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
    baseUs: 420,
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
    baseUs: 860,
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
    baseUs: 1640,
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
    baseUs: 690,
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
    baseUs: 1240,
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
    baseUs: 1410,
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
    baseUs: 720,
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
    baseUs: 580,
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
    baseUs: 1460,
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
    baseUs: 1620,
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
    baseUs: 740,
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
    baseUs: 380,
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
    baseUs: 290,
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
    baseUs: 460,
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
    baseUs: 1090,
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
    baseUs: 640,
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
    baseUs: 760,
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
    baseUs: 380,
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
    baseUs: 380,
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
    baseUs: 840,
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
    baseUs: 1580,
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
    baseUs: 290,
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
    baseUs: 210,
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
    baseUs: 3850,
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
    baseUs: 2940,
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
    baseUs: 2680,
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
    baseUs: 620,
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
    baseUs: 180,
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
    baseUs: 960,
  },
  {
    id: "aruco.multi_tag_pose",
    name: "Multi-Tag Field Pose",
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
    baseUs: 1320,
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
    baseUs: 540,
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
    baseUs: 160,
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
    baseUs: 290,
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
    baseUs: 780,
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
    baseUs: 640,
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
    baseUs: 140,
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
    baseUs: 840,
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
    baseUs: 680,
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
    baseUs: 240,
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
    baseUs: 270,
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
    baseUs: 95,
  },
  {
    id: "eidos:export.map_json",
    name: "3D Map Export",
    source: "Eidos",
    category: "Outputs & Publish",
    desc: "Publishes live sparse 3D map points & keyframe trajectory (`mapping-3d-live`) to Atlas Localization.",
    inputs: [{ name: "pose", type: "Pose" }],
    outputs: [],
    params: [],
    baseUs: 140,
  },
  {
    id: "eidos:export.depth_json",
    name: "Depth Cloud Export",
    source: "Eidos",
    category: "Outputs & Publish",
    desc: "Publishes live stereo or monocular depth point clouds (`mono-depth-live`) to Atlas Localization.",
    inputs: [{ name: "depth", type: "Frame" }],
    outputs: [],
    params: [],
    baseUs: 180,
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
    baseUs: 540,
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
    baseUs: 65,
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
    baseUs: 55,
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
    baseUs: 45,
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
    baseUs: 70,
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
    baseUs: 60,
  },
  // ── AI & ML (#8b5cf6 — Eidos `eidos-ml` TFLite / Edge TPU nodes) ────────────
  {
    id: "eidos:ml.yolo_detect",
    name: "YOLO Object Detect",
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
    baseUs: 6800,
  },
  {
    id: "eidos:ml.classify",
    name: "Image Classifier",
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
    baseUs: 4200,
  },
  {
    id: "eidos:export.detections_2d_json",
    name: "Export 2D Detections JSON",
    source: "Eidos",
    category: "AI & ML",
    desc: "Publishes 2D YOLO bounding boxes and top-K classifications as structured JSON over Orion / PDLib.",
    inputs: [
      { name: "detections", type: "Detections" },
      { name: "classes", type: "Detections" },
    ],
    outputs: [{ name: "json", type: "Scalar" }],
    params: [],
    baseUs: 140,
  },
];
