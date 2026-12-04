// Curated Vision Operator Catalog for Atlas Pipelines (Scratch-style color-coded categories).
// Plain-English node names and 1-line descriptions across 7 intuitive vision categories.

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

export type NodeSource = "Eidos" | "Styx" | "Daedalus";

export type PaletteCategory =
  | "Camera & Input"
  | "AprilTag & Fiducials"
  | "Color & Threshold"
  | "Filters & Morphology"
  | "Geometry & 3D Pose"
  | "Overlay & Output"
  | "Math & Logic";

export type CategoryMeta = {
  id: PaletteCategory;
  label: PaletteCategory;
  color: string;
  shortDesc: string;
};

export const PALETTE_CATEGORIES: CategoryMeta[] = [
  { id: "Camera & Input",       label: "Camera & Input",       color: "#38bdf8", shortDesc: "Camera feeds, undistort, crop & resize" },
  { id: "AprilTag & Fiducials", label: "AprilTag & Fiducials", color: "#10b981", shortDesc: "AprilTag / ArUco detection & tag pose" },
  { id: "Color & Threshold",    label: "Color & Threshold",    color: "#f59e0b", shortDesc: "HSV, LAB, grayscale & binary masks" },
  { id: "Filters & Morphology", label: "Filters & Morphology", color: "#06b6d4", shortDesc: "Blur, denoise, edges & contrast boost" },
  { id: "Geometry & 3D Pose",   label: "Geometry & 3D Pose",   color: "#a855f7", shortDesc: "Contours, target picking & 3D fusion" },
  { id: "Overlay & Output",     label: "Overlay & Output",     color: "#e5484d", shortDesc: "Annotated streams, Orion, NT4 & LEDs" },
  { id: "Math & Logic",         label: "Math & Logic",         color: "#ec4899", shortDesc: "Gates, debouncing, logic & smoothing" },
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
  // ── Camera & Input (#38bdf8) ────────────────────────────────────────────────
  {
    id: "styx.camera_source",
    name: "Camera Input",
    source: "Styx",
    category: "Camera & Input",
    desc: "Captures live color and grayscale frames from a board camera.",
    inputs: [],
    outputs: [
      { name: "frame", type: "Frame" },
      { name: "gray", type: "Gray" },
    ],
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
    desc: "Captures synchronized left and right frames for multi-camera pose.",
    inputs: [],
    outputs: [
      { name: "left", type: "Gray" },
      { name: "right", type: "Gray" },
      { name: "frame", type: "Frame" },
    ],
    params: [
      { key: "exposure_us", label: "Exposure (µs)", value: 3800, min: 100, max: 25000, step: 100 },
      { key: "sync_tol_ms", label: "Sync Tolerance (ms)", value: 2, min: 1, max: 15, step: 1 },
    ],
    baseUs: 1380,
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

  // ── Filters & Morphology (#06b6d4) ──────────────────────────────────────────
  {
    id: "filter.gaussian_blur",
    name: "Gaussian Blur",
    source: "Eidos",
    category: "Filters & Morphology",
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
    id: "filter.morph_open_close",
    name: "Morphology Clean",
    source: "Eidos",
    category: "Filters & Morphology",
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
    id: "filter.canny_edges",
    name: "Canny Edge Detector",
    source: "Eidos",
    category: "Filters & Morphology",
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
    category: "Filters & Morphology",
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
    category: "Filters & Morphology",
    desc: "Crisps fine edge detail on distant or slightly soft camera optics.",
    inputs: [{ name: "gray", type: "Gray" }],
    outputs: [{ name: "gray", type: "Gray" }],
    params: [
      { key: "amount", label: "Strength", value: 1.0, min: 0.0, max: 3.0, step: 0.1 },
      { key: "radius", label: "Radius (px)", value: 2, min: 1, max: 5, step: 1 },
    ],
    baseUs: 720,
  },

  // ── Geometry & 3D Pose (#a855f7) ────────────────────────────────────────────
  {
    id: "contour.find_contours",
    name: "Find Blobs & Contours",
    source: "Eidos",
    category: "Geometry & 3D Pose",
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
    id: "contour.sort_target",
    name: "Best Target Selector",
    source: "Eidos",
    category: "Geometry & 3D Pose",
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
  {
    id: "daedalus.pose_fuse",
    name: "Multi-Cam Pose Fusion",
    source: "Daedalus",
    category: "Geometry & 3D Pose",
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
    category: "Geometry & 3D Pose",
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
    category: "Geometry & 3D Pose",
    desc: "Reduces frame-to-frame 3D pose jitter while keeping steering response crisp.",
    inputs: [{ name: "pose", type: "Pose" }],
    outputs: [{ name: "pose", type: "Pose" }],
    params: [
      { key: "proc_noise", label: "Process Noise", value: 0.04, min: 0.01, max: 0.5, step: 0.01 },
      { key: "meas_noise", label: "Sensor Noise", value: 0.12, min: 0.01, max: 1.0, step: 0.01 },
    ],
    baseUs: 290,
  },

  // ── Overlay & Output (#e5484d) ──────────────────────────────────────────────
  {
    id: "daedalus.frame_annotate",
    name: "Annotated Stream Overlay",
    source: "Daedalus",
    category: "Overlay & Output",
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
    category: "Overlay & Output",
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
    category: "Overlay & Output",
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
    category: "Overlay & Output",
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
    category: "Overlay & Output",
    desc: "Lights the onboard LED ring green when the pipeline has a target lock.",
    inputs: [{ name: "locked", type: "Bool" }],
    outputs: [],
    params: [
      { key: "brightness", label: "Brightness (%)", value: 65, min: 5, max: 100, step: 5 },
    ],
    baseUs: 95,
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
];
