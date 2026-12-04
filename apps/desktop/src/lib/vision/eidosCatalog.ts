// Complete Vision Operator Catalog (auto-extracted from Eidos Daedalus registry + Styx sources + Daedalus runtime nodes).
// Display names are clean human titles (no "Eidos "/"eidos:" prefix); source tags (`Eidos` | `Styx` | `Daedalus`) keep origin crisp.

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
  Scalar:     { type: "Scalar",     shape: "square",  color: "#ec4899", label: "Scalar / Matrix" },
  Bool:       { type: "Bool",       shape: "diamond", color: "#eab308", label: "Boolean" },
  Mesh:       { type: "Mesh",       shape: "hex",     color: "#14b8a6", label: "3D Map / Mesh" },
};

export type NodeSource = "Eidos" | "Styx" | "Daedalus";

export type CatalogPort = { name: string; type: SocketType };

export type CatalogParam = {
  key: string;
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
};

export type CatalogNode = {
  id: string;
  name: string;
  source: NodeSource;
  category: string;
  desc: string;
  inputs: CatalogPort[];
  outputs: CatalogPort[];
  params: CatalogParam[];
};

export const EIDOS_CATALOG: CatalogNode[] = [
  {
    "id": "detectors.aruco",
    "name": "ArUco detector",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "ArUco detector (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "count",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "detectors.apriltag",
    "name": "AprilTag detector",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "AprilTag detector (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "count",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "detectors.aruco_tracked",
    "name": "ArUco detector (tracked)",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "ArUco detector (tracked) (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "count",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "detectors.apriltag_tracked",
    "name": "AprilTag detector (tracked)",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "AprilTag detector (tracked) (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "count",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "aruco.mask_prep",
    "name": "Mask prep",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Mask prep (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "aruco.mask_prep_runs",
    "name": "Mask prep (runs)",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Mask prep (runs) (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "aruco.quads",
    "name": "Candidate quads",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Candidate quads (Fiducials vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "quads",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "aruco.quads_from_runs",
    "name": "Candidate quads (runs)",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Candidate quads (runs) (Fiducials vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "quads",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "aruco.sample_bit_grids",
    "name": "Sample bit grids",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Sample bit grids (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "count",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "aruco.decode_bit_grids",
    "name": "Decode bit grids",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Decode bit grids (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      },
      {
        "name": "quads",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "aruco.decode",
    "name": "Decode markers",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Decode markers (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      },
      {
        "name": "quads",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "aruco.validate",
    "name": "Validate markers",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Validate markers (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      },
      {
        "name": "quads",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "aruco.refine",
    "name": "Refine corners",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Refine corners (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      },
      {
        "name": "quads",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "aruco.pose",
    "name": "Tag pose",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Tag pose (Fiducials vision operator)",
    "inputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "calib",
        "type": "Scalar"
      }
    ],
    "outputs": [
      {
        "name": "pose",
        "type": "Pose"
      },
      {
        "name": "reproj",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "aruco.multi_tag_pose",
    "name": "Multi-tag pose",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Multi-tag pose (Fiducials vision operator)",
    "inputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "calib",
        "type": "Scalar"
      }
    ],
    "outputs": [
      {
        "name": "pose",
        "type": "Pose"
      },
      {
        "name": "reproj",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "decimate",
        "label": "Decimate",
        "value": 2,
        "min": 1,
        "max": 4,
        "step": 1
      },
      {
        "key": "min_margin",
        "label": "Min Margin",
        "value": 35,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "detectors.track_plan",
    "name": "Track plan",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Track plan (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      },
      {
        "name": "state",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "active",
        "type": "Bool"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "detectors.track_windows",
    "name": "Track windows",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Track windows (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      },
      {
        "name": "state",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "active",
        "type": "Bool"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "detectors.track_loss",
    "name": "Track loss",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Track loss (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      },
      {
        "name": "state",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "active",
        "type": "Bool"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "detectors.track_probation",
    "name": "Probation windows",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Probation windows (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      },
      {
        "name": "state",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "active",
        "type": "Bool"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "detectors.track_coarse",
    "name": "Coarse pass",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Coarse pass (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      },
      {
        "name": "state",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "active",
        "type": "Bool"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "detectors.track_fine_windows",
    "name": "Full-resolution windows",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Full-resolution windows (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      },
      {
        "name": "state",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "active",
        "type": "Bool"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "detectors.track_fine_band",
    "name": "Full-resolution band",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Full-resolution band (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      },
      {
        "name": "state",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "active",
        "type": "Bool"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "detectors.track_update",
    "name": "Track update",
    "source": "Eidos",
    "category": "Fiducials",
    "desc": "Track update (Fiducials vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      },
      {
        "name": "state",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "active",
        "type": "Bool"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "calibration.reprojection_residuals",
    "name": "Reprojection residuals",
    "source": "Eidos",
    "category": "Calibration",
    "desc": "Reprojection residuals (Calibration vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "calib",
        "type": "Scalar"
      },
      {
        "name": "rms",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "calibration.pnp_square",
    "name": "Square pose",
    "source": "Eidos",
    "category": "Calibration",
    "desc": "Square pose (Calibration vision operator)",
    "inputs": [
      {
        "name": "points",
        "type": "Detections"
      },
      {
        "name": "calib",
        "type": "Scalar"
      }
    ],
    "outputs": [
      {
        "name": "pose",
        "type": "Pose"
      },
      {
        "name": "error",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "tag_size_m",
        "label": "Tag Size (m)",
        "value": 0.165,
        "min": 0.05,
        "max": 0.4,
        "step": 0.005
      }
    ]
  },
  {
    "id": "calibration.pnp",
    "name": "Pose from points",
    "source": "Eidos",
    "category": "Calibration",
    "desc": "Pose from points (Calibration vision operator)",
    "inputs": [
      {
        "name": "points",
        "type": "Detections"
      },
      {
        "name": "calib",
        "type": "Scalar"
      }
    ],
    "outputs": [
      {
        "name": "pose",
        "type": "Pose"
      },
      {
        "name": "error",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "tag_size_m",
        "label": "Tag Size (m)",
        "value": 0.165,
        "min": 0.05,
        "max": 0.4,
        "step": 0.005
      }
    ]
  },
  {
    "id": "calibration.pnp_ransac",
    "name": "Pose from points (RANSAC)",
    "source": "Eidos",
    "category": "Calibration",
    "desc": "Pose from points (RANSAC) (Calibration vision operator)",
    "inputs": [
      {
        "name": "points",
        "type": "Detections"
      },
      {
        "name": "calib",
        "type": "Scalar"
      }
    ],
    "outputs": [
      {
        "name": "pose",
        "type": "Pose"
      },
      {
        "name": "error",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "tag_size_m",
        "label": "Tag Size (m)",
        "value": 0.165,
        "min": 0.05,
        "max": 0.4,
        "step": 0.005
      }
    ]
  },
  {
    "id": "calibration.pnp_refine",
    "name": "Refine pose",
    "source": "Eidos",
    "category": "Calibration",
    "desc": "Refine pose (Calibration vision operator)",
    "inputs": [
      {
        "name": "points",
        "type": "Detections"
      },
      {
        "name": "calib",
        "type": "Scalar"
      }
    ],
    "outputs": [
      {
        "name": "pose",
        "type": "Pose"
      },
      {
        "name": "error",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "tag_size_m",
        "label": "Tag Size (m)",
        "value": 0.165,
        "min": 0.05,
        "max": 0.4,
        "step": 0.005
      }
    ]
  },
  {
    "id": "calibration.camera",
    "name": "Camera from target",
    "source": "Eidos",
    "category": "Calibration",
    "desc": "Camera from target (Calibration vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "calib",
        "type": "Scalar"
      },
      {
        "name": "rms",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "estimation.sim3_pose_graph",
    "name": "Sim(3) pose graph",
    "source": "Eidos",
    "category": "Estimation",
    "desc": "Sim(3) pose graph (Estimation vision operator)",
    "inputs": [
      {
        "name": "poses",
        "type": "Pose"
      },
      {
        "name": "edges",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "pose",
        "type": "Pose"
      },
      {
        "name": "converged",
        "type": "Bool"
      }
    ],
    "params": [
      {
        "key": "tag_size_m",
        "label": "Tag Size (m)",
        "value": 0.165,
        "min": 0.05,
        "max": 0.4,
        "step": 0.005
      }
    ]
  },
  {
    "id": "color.adjust",
    "name": "Colour adjust",
    "source": "Eidos",
    "category": "Color",
    "desc": "Colour adjust (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.alpha_premultiply",
    "name": "Alpha premultiply",
    "source": "Eidos",
    "category": "Color",
    "desc": "Alpha premultiply (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.alpha_unpremultiply",
    "name": "Alpha unpremultiply",
    "source": "Eidos",
    "category": "Color",
    "desc": "Alpha unpremultiply (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.bayer_demosaic",
    "name": "Bayer demosaic",
    "source": "Eidos",
    "category": "Color",
    "desc": "Bayer demosaic (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.bayer_to_luma",
    "name": "Bayer to luma",
    "source": "Eidos",
    "category": "Color",
    "desc": "Bayer to luma (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.channel_swap",
    "name": "Channel swap",
    "source": "Eidos",
    "category": "Color",
    "desc": "Channel swap (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.convert",
    "name": "Colour convert",
    "source": "Eidos",
    "category": "Color",
    "desc": "Colour convert (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.histogram",
    "name": "Histogram",
    "source": "Eidos",
    "category": "Color",
    "desc": "Histogram (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.hls_to_rgb",
    "name": "HLS to RGB",
    "source": "Eidos",
    "category": "Color",
    "desc": "HLS to RGB (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.hsv_to_rgb",
    "name": "HSV to RGB",
    "source": "Eidos",
    "category": "Color",
    "desc": "HSV to RGB (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.joint_histogram",
    "name": "Joint histogram",
    "source": "Eidos",
    "category": "Color",
    "desc": "Joint histogram (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.lab_to_rgb",
    "name": "Lab to RGB",
    "source": "Eidos",
    "category": "Color",
    "desc": "Lab to RGB (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.luv_to_rgb",
    "name": "Luv to RGB",
    "source": "Eidos",
    "category": "Color",
    "desc": "Luv to RGB (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.mask",
    "name": "Colour mask",
    "source": "Eidos",
    "category": "Color",
    "desc": "Colour mask (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.mask_apply",
    "name": "Apply mask",
    "source": "Eidos",
    "category": "Color",
    "desc": "Apply mask (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.merge_masks",
    "name": "Merge masks",
    "source": "Eidos",
    "category": "Color",
    "desc": "Merge masks (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.percentiles",
    "name": "Percentiles",
    "source": "Eidos",
    "category": "Color",
    "desc": "Percentiles (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.rgb_to_hls",
    "name": "RGB to HLS",
    "source": "Eidos",
    "category": "Color",
    "desc": "RGB to HLS (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.rgb_to_hsv",
    "name": "RGB to HSV",
    "source": "Eidos",
    "category": "Color",
    "desc": "RGB to HSV (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.rgb_to_lab",
    "name": "RGB to Lab",
    "source": "Eidos",
    "category": "Color",
    "desc": "RGB to Lab (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.rgb_to_luv",
    "name": "RGB to Luv",
    "source": "Eidos",
    "category": "Color",
    "desc": "RGB to Luv (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.rgb_to_xyz",
    "name": "RGB to XYZ",
    "source": "Eidos",
    "category": "Color",
    "desc": "RGB to XYZ (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.rgb_to_ycbcr",
    "name": "RGB to YCbCr",
    "source": "Eidos",
    "category": "Color",
    "desc": "RGB to YCbCr (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.stats",
    "name": "Colour statistics",
    "source": "Eidos",
    "category": "Color",
    "desc": "Colour statistics (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.swap_red_blue",
    "name": "Swap red and blue",
    "source": "Eidos",
    "category": "Color",
    "desc": "Swap red and blue (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.to_luma",
    "name": "To luma",
    "source": "Eidos",
    "category": "Color",
    "desc": "To luma (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.xyz_to_rgb",
    "name": "XYZ to RGB",
    "source": "Eidos",
    "category": "Color",
    "desc": "XYZ to RGB (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.ycbcr_to_rgb",
    "name": "YCbCr to RGB",
    "source": "Eidos",
    "category": "Color",
    "desc": "YCbCr to RGB (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "color.yuv_to_rgb",
    "name": "YUV to RGB",
    "source": "Eidos",
    "category": "Color",
    "desc": "YUV to RGB (Color vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "hue_center",
        "label": "Hue Center",
        "value": 22,
        "min": 0,
        "max": 180,
        "step": 1
      },
      {
        "key": "sat_min",
        "label": "Min Sat",
        "value": 90,
        "min": 0,
        "max": 255,
        "step": 5
      }
    ]
  },
  {
    "id": "contour.analyze",
    "name": "Analyze contours",
    "source": "Eidos",
    "category": "Contour",
    "desc": "Analyze contours (Contour vision operator)",
    "inputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "min_area",
        "label": "Min Area (px)",
        "value": 150,
        "min": 10,
        "max": 20000,
        "step": 10
      }
    ]
  },
  {
    "id": "contour.component_boundaries",
    "name": "Component boundaries",
    "source": "Eidos",
    "category": "Contour",
    "desc": "Component boundaries (Contour vision operator)",
    "inputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "min_area",
        "label": "Min Area (px)",
        "value": 150,
        "min": 10,
        "max": 20000,
        "step": 10
      }
    ]
  },
  {
    "id": "contour.convex_hull",
    "name": "Convex hull",
    "source": "Eidos",
    "category": "Contour",
    "desc": "Convex hull (Contour vision operator)",
    "inputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "min_area",
        "label": "Min Area (px)",
        "value": 150,
        "min": 10,
        "max": 20000,
        "step": 10
      }
    ]
  },
  {
    "id": "contour.convexity_defects",
    "name": "Convexity defects",
    "source": "Eidos",
    "category": "Contour",
    "desc": "Convexity defects (Contour vision operator)",
    "inputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "min_area",
        "label": "Min Area (px)",
        "value": 150,
        "min": 10,
        "max": 20000,
        "step": 10
      }
    ]
  },
  {
    "id": "contour.enclosing_circle",
    "name": "Enclosing circle",
    "source": "Eidos",
    "category": "Contour",
    "desc": "Enclosing circle (Contour vision operator)",
    "inputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "min_area",
        "label": "Min Area (px)",
        "value": 150,
        "min": 10,
        "max": 20000,
        "step": 10
      }
    ]
  },
  {
    "id": "contour.filter",
    "name": "Filter contours",
    "source": "Eidos",
    "category": "Contour",
    "desc": "Filter contours (Contour vision operator)",
    "inputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "min_area",
        "label": "Min Area (px)",
        "value": 150,
        "min": 10,
        "max": 20000,
        "step": 10
      }
    ]
  },
  {
    "id": "contour.find",
    "name": "Find contours",
    "source": "Eidos",
    "category": "Contour",
    "desc": "Find contours (Contour vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "min_area",
        "label": "Min Area (px)",
        "value": 150,
        "min": 10,
        "max": 20000,
        "step": 10
      }
    ]
  },
  {
    "id": "contour.largest",
    "name": "Largest contour",
    "source": "Eidos",
    "category": "Contour",
    "desc": "Largest contour (Contour vision operator)",
    "inputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "min_area",
        "label": "Min Area (px)",
        "value": 150,
        "min": 10,
        "max": 20000,
        "step": 10
      }
    ]
  },
  {
    "id": "contour.measure",
    "name": "Measure contours",
    "source": "Eidos",
    "category": "Contour",
    "desc": "Measure contours (Contour vision operator)",
    "inputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "min_area",
        "label": "Min Area (px)",
        "value": 150,
        "min": 10,
        "max": 20000,
        "step": 10
      }
    ]
  },
  {
    "id": "contour.quads",
    "name": "Contour quads",
    "source": "Eidos",
    "category": "Contour",
    "desc": "Contour quads (Contour vision operator)",
    "inputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "min_area",
        "label": "Min Area (px)",
        "value": 150,
        "min": 10,
        "max": 20000,
        "step": 10
      }
    ]
  },
  {
    "id": "contour.rank",
    "name": "Rank contours",
    "source": "Eidos",
    "category": "Contour",
    "desc": "Rank contours (Contour vision operator)",
    "inputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "min_area",
        "label": "Min Area (px)",
        "value": 150,
        "min": 10,
        "max": 20000,
        "step": 10
      }
    ]
  },
  {
    "id": "contour.simplify",
    "name": "Simplify contours",
    "source": "Eidos",
    "category": "Contour",
    "desc": "Simplify contours (Contour vision operator)",
    "inputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "contours",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "min_area",
        "label": "Min Area (px)",
        "value": 150,
        "min": 10,
        "max": 20000,
        "step": 10
      }
    ]
  },
  {
    "id": "draw.component_bounds",
    "name": "Draw component bounds",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Draw component bounds (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "draw.contours",
    "name": "Draw contours",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Draw contours (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "draw.detections",
    "name": "Draw detections",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Draw detections (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "draw.flow_vectors",
    "name": "Draw flow vectors",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Draw flow vectors (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "draw.frame_overlay.additive",
    "name": "Frame overlay (additive)",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Frame overlay (additive) (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "draw.frame_overlay.replace",
    "name": "Frame overlay (replace)",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Frame overlay (replace) (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "draw.frame_overlay.source_over",
    "name": "Frame overlay (source over)",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Frame overlay (source over) (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "draw.heat_map",
    "name": "Draw heat map",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Draw heat map (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "draw.label_map",
    "name": "Draw label map",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Draw label map (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "draw.mask_overlay.additive",
    "name": "Mask overlay (additive)",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Mask overlay (additive) (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "draw.mask_overlay.replace",
    "name": "Mask overlay (replace)",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Mask overlay (replace) (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "draw.mask_overlay.source_over",
    "name": "Mask overlay (source over)",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Mask overlay (source over) (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "draw.pose_axes",
    "name": "Draw pose axes",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Draw pose axes (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "tag_size_m",
        "label": "Tag Size (m)",
        "value": 0.165,
        "min": 0.05,
        "max": 0.4,
        "step": 0.005
      }
    ]
  },
  {
    "id": "draw.primitives",
    "name": "Draw primitives",
    "source": "Eidos",
    "category": "Draw",
    "desc": "Draw primitives (Draw vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "overlay",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "features.fast",
    "name": "FAST corners",
    "source": "Eidos",
    "category": "Features",
    "desc": "FAST corners (Features vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "keypoints",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "features.good_features",
    "name": "Good features to track",
    "source": "Eidos",
    "category": "Features",
    "desc": "Good features to track (Features vision operator)",
    "inputs": [
      {
        "name": "prev",
        "type": "Gray"
      },
      {
        "name": "curr",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "tracks",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "features.corner_subpix",
    "name": "Sub-pixel corners",
    "source": "Eidos",
    "category": "Features",
    "desc": "Sub-pixel corners (Features vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "keypoints",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "features.orb",
    "name": "ORB features",
    "source": "Eidos",
    "category": "Features",
    "desc": "ORB features (Features vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "keypoints",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "features.brief",
    "name": "BRIEF descriptors",
    "source": "Eidos",
    "category": "Features",
    "desc": "BRIEF descriptors (Features vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "keypoints",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "features.match",
    "name": "Descriptor matching",
    "source": "Eidos",
    "category": "Features",
    "desc": "Descriptor matching (Features vision operator)",
    "inputs": [
      {
        "name": "prev",
        "type": "Gray"
      },
      {
        "name": "curr",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "tracks",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "features.detect_points",
    "name": "Detect points",
    "source": "Eidos",
    "category": "Features",
    "desc": "Detect points (Features vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "keypoints",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "features.track",
    "name": "Feature tracks",
    "source": "Eidos",
    "category": "Features",
    "desc": "Feature tracks (Features vision operator)",
    "inputs": [
      {
        "name": "prev",
        "type": "Gray"
      },
      {
        "name": "curr",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "tracks",
        "type": "Detections"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mapping.live_map",
    "name": "Live mapper",
    "source": "Eidos",
    "category": "Mapping",
    "desc": "Live mapper (Mapping vision operator)",
    "inputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "pose",
        "type": "Pose"
      }
    ],
    "outputs": [
      {
        "name": "map",
        "type": "Mesh"
      },
      {
        "name": "pose",
        "type": "Pose"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "dense.map",
    "name": "Dense map",
    "source": "Eidos",
    "category": "Mapping",
    "desc": "Dense map (Mapping vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "pose",
        "type": "Pose"
      }
    ],
    "outputs": [
      {
        "name": "mesh",
        "type": "Mesh"
      },
      {
        "name": "voxels",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.apply_lut",
    "name": "Apply LUT",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Apply LUT (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.bilateral",
    "name": "Bilateral filter",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Bilateral filter (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "kernel",
        "label": "Kernel Size",
        "value": 5,
        "min": 1,
        "max": 21,
        "step": 2
      },
      {
        "key": "sigma",
        "label": "Sigma",
        "value": 1.2,
        "min": 0.1,
        "max": 8.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.box_blur",
    "name": "Box blur",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Box blur (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "kernel",
        "label": "Kernel Size",
        "value": 5,
        "min": 1,
        "max": 21,
        "step": 2
      },
      {
        "key": "sigma",
        "label": "Sigma",
        "value": 1.2,
        "min": 0.1,
        "max": 8.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.canny",
    "name": "Canny edges",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Canny edges (Filter vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "params": [
      {
        "key": "low",
        "label": "Low Thresh",
        "value": 60,
        "min": 0,
        "max": 255,
        "step": 1
      },
      {
        "key": "high",
        "label": "High Thresh",
        "value": 180,
        "min": 0,
        "max": 255,
        "step": 1
      }
    ]
  },
  {
    "id": "filter.clahe",
    "name": "CLAHE",
    "source": "Eidos",
    "category": "Filter",
    "desc": "CLAHE (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.clahe64",
    "name": "CLAHE (64 bins)",
    "source": "Eidos",
    "category": "Filter",
    "desc": "CLAHE (64 bins) (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.contrast_stretch",
    "name": "Contrast stretch",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Contrast stretch (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.convolve",
    "name": "Convolve",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Convolve (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.convolve_f32",
    "name": "Convolve (float kernel)",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Convolve (float kernel) (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.difference_of_gaussians",
    "name": "Difference of Gaussians",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Difference of Gaussians (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "kernel",
        "label": "Kernel Size",
        "value": 5,
        "min": 1,
        "max": 21,
        "step": 2
      },
      {
        "key": "sigma",
        "label": "Sigma",
        "value": 1.2,
        "min": 0.1,
        "max": 8.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.edges",
    "name": "Edges",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Edges (Filter vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.equalize_histogram",
    "name": "Equalize histogram",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Equalize histogram (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.fast_guided",
    "name": "Fast guided filter",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Fast guided filter (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.gamma",
    "name": "Gamma",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Gamma (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.gaussian_blur",
    "name": "Gaussian blur",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Gaussian blur (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "kernel",
        "label": "Kernel Size",
        "value": 5,
        "min": 1,
        "max": 21,
        "step": 2
      },
      {
        "key": "sigma",
        "label": "Sigma",
        "value": 1.2,
        "min": 0.1,
        "max": 8.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.gradient",
    "name": "Gradient",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Gradient (Filter vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.high_boost",
    "name": "High boost",
    "source": "Eidos",
    "category": "Filter",
    "desc": "High boost (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.integral_mean_stddev_normalize",
    "name": "Mean/stddev normalize (integral)",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Mean/stddev normalize (integral) (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.laplacian_of_gaussian",
    "name": "Laplacian of Gaussian",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Laplacian of Gaussian (Filter vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "params": [
      {
        "key": "kernel",
        "label": "Kernel Size",
        "value": 5,
        "min": 1,
        "max": 21,
        "step": 2
      },
      {
        "key": "sigma",
        "label": "Sigma",
        "value": 1.2,
        "min": 0.1,
        "max": 8.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.local",
    "name": "Local statistic",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Local statistic (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.log_intensity",
    "name": "Log intensity",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Log intensity (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.median_blur",
    "name": "Median blur",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Median blur (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "kernel",
        "label": "Kernel Size",
        "value": 5,
        "min": 1,
        "max": 21,
        "step": 2
      },
      {
        "key": "sigma",
        "label": "Sigma",
        "value": 1.2,
        "min": 0.1,
        "max": 8.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.min_max_normalize",
    "name": "Min-max normalize",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Min-max normalize (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.non_max_suppression",
    "name": "Non-maximum suppression",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Non-maximum suppression (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.pyramid",
    "name": "Gaussian pyramid",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Gaussian pyramid (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "pyramid.build",
    "name": "Frame pyramid",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Frame pyramid (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "pyramid.from_hardware",
    "name": "Hardware pyramid",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Hardware pyramid (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.recursive_gaussian",
    "name": "Recursive Gaussian",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Recursive Gaussian (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "kernel",
        "label": "Kernel Size",
        "value": 5,
        "min": 1,
        "max": 21,
        "step": 2
      },
      {
        "key": "sigma",
        "label": "Sigma",
        "value": 1.2,
        "min": 0.1,
        "max": 8.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.row_ring_mean_stddev_normalize",
    "name": "Mean/stddev normalize (row ring)",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Mean/stddev normalize (row ring) (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.sobel",
    "name": "Sobel",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Sobel (Filter vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.speckle_denoise",
    "name": "Speckle denoise",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Speckle denoise (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.tile_gain_map",
    "name": "Tile gain map",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Tile gain map (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.tile_mean_stddev_normalize",
    "name": "Mean/stddev normalize (tiles)",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Mean/stddev normalize (tiles) (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.tile_mean_stddev_normalize_fixed",
    "name": "Mean/stddev normalize (tiles, fixed point)",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Mean/stddev normalize (tiles, fixed point) (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.tile_percentile_stretch",
    "name": "Percentile stretch (tiles)",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Percentile stretch (tiles) (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "filter.unsharp_mask",
    "name": "Unsharp mask",
    "source": "Eidos",
    "category": "Filter",
    "desc": "Unsharp mask (Filter vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "geometry.crop",
    "name": "Crop",
    "source": "Eidos",
    "category": "Geometry",
    "desc": "Crop (Geometry vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "geometry.flip",
    "name": "Flip",
    "source": "Eidos",
    "category": "Geometry",
    "desc": "Flip (Geometry vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "geometry.remap",
    "name": "Remap",
    "source": "Eidos",
    "category": "Geometry",
    "desc": "Remap (Geometry vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "geometry.resize",
    "name": "Resize",
    "source": "Eidos",
    "category": "Geometry",
    "desc": "Resize (Geometry vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "geometry.rotate",
    "name": "Rotate",
    "source": "Eidos",
    "category": "Geometry",
    "desc": "Rotate (Geometry vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "geometry.warp",
    "name": "Warp",
    "source": "Eidos",
    "category": "Geometry",
    "desc": "Warp (Geometry vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "io.decode_pgm",
    "name": "Decode PGM",
    "source": "Eidos",
    "category": "IO",
    "desc": "Decode PGM (IO vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "ok",
        "type": "Bool"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "io.decode_ppm",
    "name": "Decode PPM",
    "source": "Eidos",
    "category": "IO",
    "desc": "Decode PPM (IO vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "ok",
        "type": "Bool"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "io.raw_frame",
    "name": "Raw frame",
    "source": "Eidos",
    "category": "IO",
    "desc": "Raw frame (IO vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "ok",
        "type": "Bool"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.adaptive_gaussian_threshold",
    "name": "Adaptive Gaussian threshold",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Adaptive Gaussian threshold (Mask vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "kernel",
        "label": "Kernel Size",
        "value": 5,
        "min": 1,
        "max": 21,
        "step": 2
      },
      {
        "key": "sigma",
        "label": "Sigma",
        "value": 1.2,
        "min": 0.1,
        "max": 8.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.adaptive_mean_threshold",
    "name": "Adaptive mean threshold",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Adaptive mean threshold (Mask vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "low",
        "label": "Low Thresh",
        "value": 60,
        "min": 0,
        "max": 255,
        "step": 1
      },
      {
        "key": "high",
        "label": "High Thresh",
        "value": 180,
        "min": 0,
        "max": 255,
        "step": 1
      }
    ]
  },
  {
    "id": "mask.border_clear",
    "name": "Clear border",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Clear border (Mask vision operator)",
    "inputs": [
      {
        "name": "a",
        "type": "Mask"
      },
      {
        "name": "b",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.bradley_roth_threshold",
    "name": "Bradley-Roth threshold",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Bradley-Roth threshold (Mask vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "low",
        "label": "Low Thresh",
        "value": 60,
        "min": 0,
        "max": 255,
        "step": 1
      },
      {
        "key": "high",
        "label": "High Thresh",
        "value": 180,
        "min": 0,
        "max": 255,
        "step": 1
      }
    ]
  },
  {
    "id": "mask.combine",
    "name": "Combine masks",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Combine masks (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.connected_components",
    "name": "Connected components",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Connected components (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.copy",
    "name": "Copy mask",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Copy mask (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.distance_transform",
    "name": "Distance transform",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Distance transform (Mask vision operator)",
    "inputs": [
      {
        "name": "a",
        "type": "Mask"
      },
      {
        "name": "b",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.downscale",
    "name": "Downscale mask",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Downscale mask (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.fill",
    "name": "Fill mask",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Fill mask (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.gradient_gate",
    "name": "Gradient gate",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Gradient gate (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.grayscale_arithmetic",
    "name": "Grayscale arithmetic",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Grayscale arithmetic (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.grayscale_morphology",
    "name": "Grayscale morphology",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Grayscale morphology (Mask vision operator)",
    "inputs": [
      {
        "name": "a",
        "type": "Mask"
      },
      {
        "name": "b",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "radius",
        "label": "Radius",
        "value": 2,
        "min": 1,
        "max": 12,
        "step": 1
      },
      {
        "key": "iterations",
        "label": "Iterations",
        "value": 1,
        "min": 1,
        "max": 8,
        "step": 1
      }
    ]
  },
  {
    "id": "mask.hit_or_miss",
    "name": "Hit-or-miss",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Hit-or-miss (Mask vision operator)",
    "inputs": [
      {
        "name": "a",
        "type": "Mask"
      },
      {
        "name": "b",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.hole_fill",
    "name": "Fill holes",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Fill holes (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.hysteresis_threshold",
    "name": "Hysteresis threshold",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Hysteresis threshold (Mask vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "low",
        "label": "Low Thresh",
        "value": 60,
        "min": 0,
        "max": 255,
        "step": 1
      },
      {
        "key": "high",
        "label": "High Thresh",
        "value": 180,
        "min": 0,
        "max": 255,
        "step": 1
      }
    ]
  },
  {
    "id": "mask.integral_niblack_threshold",
    "name": "Niblack threshold (integral)",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Niblack threshold (integral) (Mask vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "low",
        "label": "Low Thresh",
        "value": 60,
        "min": 0,
        "max": 255,
        "step": 1
      },
      {
        "key": "high",
        "label": "High Thresh",
        "value": 180,
        "min": 0,
        "max": 255,
        "step": 1
      }
    ]
  },
  {
    "id": "mask.integral_sauvola_threshold",
    "name": "Sauvola threshold (integral)",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Sauvola threshold (integral) (Mask vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "low",
        "label": "Low Thresh",
        "value": 60,
        "min": 0,
        "max": 255,
        "step": 1
      },
      {
        "key": "high",
        "label": "High Thresh",
        "value": 180,
        "min": 0,
        "max": 255,
        "step": 1
      }
    ]
  },
  {
    "id": "mask.invert",
    "name": "Invert mask",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Invert mask (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.luma_flood_fill",
    "name": "Luma flood fill",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Luma flood fill (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.majority",
    "name": "Majority filter",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Majority filter (Mask vision operator)",
    "inputs": [
      {
        "name": "a",
        "type": "Mask"
      },
      {
        "name": "b",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.mean_sauvola_cascade_threshold",
    "name": "Mean-Sauvola cascade threshold",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Mean-Sauvola cascade threshold (Mask vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "low",
        "label": "Low Thresh",
        "value": 60,
        "min": 0,
        "max": 255,
        "step": 1
      },
      {
        "key": "high",
        "label": "High Thresh",
        "value": 180,
        "min": 0,
        "max": 255,
        "step": 1
      }
    ]
  },
  {
    "id": "mask.morphology",
    "name": "Morphology",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Morphology (Mask vision operator)",
    "inputs": [
      {
        "name": "a",
        "type": "Mask"
      },
      {
        "name": "b",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "radius",
        "label": "Radius",
        "value": 2,
        "min": 1,
        "max": 12,
        "step": 1
      },
      {
        "key": "iterations",
        "label": "Iterations",
        "value": 1,
        "min": 1,
        "max": 8,
        "step": 1
      }
    ]
  },
  {
    "id": "mask.niblack_threshold",
    "name": "Niblack threshold",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Niblack threshold (Mask vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "low",
        "label": "Low Thresh",
        "value": 60,
        "min": 0,
        "max": 255,
        "step": 1
      },
      {
        "key": "high",
        "label": "High Thresh",
        "value": 180,
        "min": 0,
        "max": 255,
        "step": 1
      }
    ]
  },
  {
    "id": "mask.otsu_threshold",
    "name": "Otsu threshold",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Otsu threshold (Mask vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "low",
        "label": "Low Thresh",
        "value": 60,
        "min": 0,
        "max": 255,
        "step": 1
      },
      {
        "key": "high",
        "label": "High Thresh",
        "value": 180,
        "min": 0,
        "max": 255,
        "step": 1
      }
    ]
  },
  {
    "id": "mask.reconstruct",
    "name": "Reconstruct",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Reconstruct (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.remove_small_holes",
    "name": "Remove small holes",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Remove small holes (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.remove_small_noise",
    "name": "Remove small noise",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Remove small noise (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.sauvola_threshold",
    "name": "Sauvola threshold",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Sauvola threshold (Mask vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "low",
        "label": "Low Thresh",
        "value": 60,
        "min": 0,
        "max": 255,
        "step": 1
      },
      {
        "key": "high",
        "label": "High Thresh",
        "value": 180,
        "min": 0,
        "max": 255,
        "step": 1
      }
    ]
  },
  {
    "id": "mask.seeded_flood_fill",
    "name": "Seeded flood fill",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Seeded flood fill (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.skeletonize",
    "name": "Skeletonize",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Skeletonize (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.sparse_apply",
    "name": "Sparse apply",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Sparse apply (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.sparse_prune",
    "name": "Sparse prune",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Sparse prune (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "mask.threshold",
    "name": "Threshold",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Threshold (Mask vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "low",
        "label": "Low Thresh",
        "value": 60,
        "min": 0,
        "max": 255,
        "step": 1
      },
      {
        "key": "high",
        "label": "High Thresh",
        "value": 180,
        "min": 0,
        "max": 255,
        "step": 1
      }
    ]
  },
  {
    "id": "mask.triangle_threshold",
    "name": "Triangle threshold",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Triangle threshold (Mask vision operator)",
    "inputs": [
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "low",
        "label": "Low Thresh",
        "value": 60,
        "min": 0,
        "max": 255,
        "step": 1
      },
      {
        "key": "high",
        "label": "High Thresh",
        "value": 180,
        "min": 0,
        "max": 255,
        "step": 1
      }
    ]
  },
  {
    "id": "mask.watershed_prep",
    "name": "Watershed seeds",
    "source": "Eidos",
    "category": "Mask",
    "desc": "Watershed seeds (Mask vision operator)",
    "inputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "motion.absolute_difference",
    "name": "Absolute difference",
    "source": "Eidos",
    "category": "Motion",
    "desc": "Absolute difference (Motion vision operator)",
    "inputs": [
      {
        "name": "curr",
        "type": "Gray"
      },
      {
        "name": "prev",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      },
      {
        "name": "energy",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "motion.block_flow",
    "name": "Block-matching flow",
    "source": "Eidos",
    "category": "Motion",
    "desc": "Block-matching flow (Motion vision operator)",
    "inputs": [
      {
        "name": "curr",
        "type": "Gray"
      },
      {
        "name": "prev",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      },
      {
        "name": "energy",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "motion.frame_difference",
    "name": "Frame difference",
    "source": "Eidos",
    "category": "Motion",
    "desc": "Frame difference (Motion vision operator)",
    "inputs": [
      {
        "name": "curr",
        "type": "Gray"
      },
      {
        "name": "prev",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      },
      {
        "name": "energy",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "motion.heat_map_fade",
    "name": "Heat map fade",
    "source": "Eidos",
    "category": "Motion",
    "desc": "Heat map fade (Motion vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "motion.highlight",
    "name": "Motion highlight",
    "source": "Eidos",
    "category": "Motion",
    "desc": "Motion highlight (Motion vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "motion.regions",
    "name": "Motion regions",
    "source": "Eidos",
    "category": "Motion",
    "desc": "Motion regions (Motion vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "motion.running_average_background",
    "name": "Running average background",
    "source": "Eidos",
    "category": "Motion",
    "desc": "Running average background (Motion vision operator)",
    "inputs": [
      {
        "name": "curr",
        "type": "Gray"
      },
      {
        "name": "prev",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      },
      {
        "name": "energy",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "motion.running_variance_background",
    "name": "Running variance background",
    "source": "Eidos",
    "category": "Motion",
    "desc": "Running variance background (Motion vision operator)",
    "inputs": [
      {
        "name": "curr",
        "type": "Gray"
      },
      {
        "name": "prev",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      },
      {
        "name": "energy",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "motion.scene_change",
    "name": "Scene change",
    "source": "Eidos",
    "category": "Motion",
    "desc": "Scene change (Motion vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "motion.sparse_flow",
    "name": "Sparse optical flow (LK)",
    "source": "Eidos",
    "category": "Motion",
    "desc": "Sparse optical flow (LK) (Motion vision operator)",
    "inputs": [
      {
        "name": "curr",
        "type": "Gray"
      },
      {
        "name": "prev",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      },
      {
        "name": "energy",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "motion.threshold_difference",
    "name": "Threshold difference",
    "source": "Eidos",
    "category": "Motion",
    "desc": "Threshold difference (Motion vision operator)",
    "inputs": [
      {
        "name": "curr",
        "type": "Gray"
      },
      {
        "name": "prev",
        "type": "Gray"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      },
      {
        "name": "energy",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "low",
        "label": "Low Thresh",
        "value": 60,
        "min": 0,
        "max": 255,
        "step": 1
      },
      {
        "key": "high",
        "label": "High Thresh",
        "value": 180,
        "min": 0,
        "max": 255,
        "step": 1
      }
    ]
  },
  {
    "id": "motion.trail",
    "name": "Motion trail",
    "source": "Eidos",
    "category": "Motion",
    "desc": "Motion trail (Motion vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "mask",
        "type": "Mask"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "sampling.grid",
    "name": "Sample grid",
    "source": "Eidos",
    "category": "Sampling",
    "desc": "Sample grid (Sampling vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "sampling.patch",
    "name": "Sample patch",
    "source": "Eidos",
    "category": "Sampling",
    "desc": "Sample patch (Sampling vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "sampling.remap",
    "name": "Sample remap",
    "source": "Eidos",
    "category": "Sampling",
    "desc": "Sample remap (Sampling vision operator)",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "strength",
        "label": "Strength",
        "value": 1.0,
        "min": 0.0,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "styx.camera_source",
    "name": "Camera Stream Source",
    "source": "Styx",
    "category": "Sources",
    "desc": "Live hardware sensor frame capture via Styx ISP",
    "inputs": [],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "params": [
      {
        "key": "fps_target",
        "label": "Target FPS",
        "value": 60,
        "min": 5,
        "max": 120,
        "step": 5
      }
    ]
  },
  {
    "id": "styx.stereo_source",
    "name": "Stereo Pair Source",
    "source": "Styx",
    "category": "Sources",
    "desc": "Synchronized dual-camera frame pair",
    "inputs": [],
    "outputs": [
      {
        "name": "left",
        "type": "Frame"
      },
      {
        "name": "right",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "sync_ms",
        "label": "Sync Window (ms)",
        "value": 2,
        "min": 1,
        "max": 16,
        "step": 1
      }
    ]
  },
  {
    "id": "styx.rectify_source",
    "name": "Undistorted Camera",
    "source": "Styx",
    "category": "Sources",
    "desc": "Hardware-rectified frame using active camera intrinsics",
    "inputs": [],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "params": [
      {
        "key": "alpha",
        "label": "Free Scaling",
        "value": 0.0,
        "min": 0.0,
        "max": 1.0,
        "step": 0.05
      }
    ]
  },
  {
    "id": "styx.replay_source",
    "name": "Recording Replay",
    "source": "Styx",
    "category": "Sources",
    "desc": "Deterministic playback from recorded board capture",
    "inputs": [],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "speed",
        "label": "Playback Speed",
        "value": 1.0,
        "min": 0.1,
        "max": 4.0,
        "step": 0.1
      }
    ]
  },
  {
    "id": "styx.test_pattern",
    "name": "Synthetic Test Source",
    "source": "Styx",
    "category": "Sources",
    "desc": "Deterministic AprilTag / color bar test generator",
    "inputs": [],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "gray",
        "type": "Gray"
      }
    ],
    "params": [
      {
        "key": "pattern",
        "label": "Pattern ID",
        "value": 1,
        "min": 0,
        "max": 4,
        "step": 1
      }
    ]
  },
  {
    "id": "styx.preview_sink",
    "name": "Live Preview Output",
    "source": "Styx",
    "category": "Outputs",
    "desc": "Publishes annotated JPEG preview to Orion styx.*.preview",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [],
    "params": [
      {
        "key": "quality",
        "label": "JPEG Quality",
        "value": 75,
        "min": 10,
        "max": 100,
        "step": 5
      }
    ]
  },
  {
    "id": "daedalus.orion_publish",
    "name": "Orion Topic Publisher",
    "source": "Daedalus",
    "category": "Outputs",
    "desc": "Publishes detections or robot pose onto Orion topics",
    "inputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "pose",
        "type": "Pose"
      }
    ],
    "outputs": [],
    "params": [
      {
        "key": "rate_hz",
        "label": "Publish Hz",
        "value": 60,
        "min": 1,
        "max": 120,
        "step": 1
      }
    ]
  },
  {
    "id": "daedalus.nt4_sink",
    "name": "NT4 Telemetry Sink",
    "source": "Daedalus",
    "category": "Outputs",
    "desc": "Publishes vision results to WPILib NetworkTables 4",
    "inputs": [
      {
        "name": "pose",
        "type": "Pose"
      },
      {
        "name": "detections",
        "type": "Detections"
      }
    ],
    "outputs": [],
    "params": [
      {
        "key": "latency_comp",
        "label": "Latency Comp (ms)",
        "value": 12,
        "min": 0,
        "max": 80,
        "step": 1
      }
    ]
  },
  {
    "id": "daedalus.pose_fuse",
    "name": "Multi-Cam Pose Fusion",
    "source": "Daedalus",
    "category": "Estimation",
    "desc": "Fuses pose estimates from multiple camera pipelines",
    "inputs": [
      {
        "name": "pose_a",
        "type": "Pose"
      },
      {
        "name": "pose_b",
        "type": "Pose"
      }
    ],
    "outputs": [
      {
        "name": "pose",
        "type": "Pose"
      },
      {
        "name": "std_dev",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "max_ambig",
        "label": "Max Ambiguity",
        "value": 0.2,
        "min": 0.02,
        "max": 0.8,
        "step": 0.02
      }
    ]
  },
  {
    "id": "daedalus.roi_crop",
    "name": "Dynamic ROI Crop",
    "source": "Daedalus",
    "category": "Geometry",
    "desc": "Crops incoming frame to normalized region of interest",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "width_pct",
        "label": "Width %",
        "value": 100,
        "min": 10,
        "max": 100,
        "step": 5
      }
    ]
  },
  {
    "id": "daedalus.det_filter",
    "name": "Detection Filter",
    "source": "Daedalus",
    "category": "Fiducials",
    "desc": "Filters detections by tag ID allowlist, area, or margin",
    "inputs": [
      {
        "name": "detections",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "detections",
        "type": "Detections"
      },
      {
        "name": "has_target",
        "type": "Bool"
      }
    ],
    "params": [
      {
        "key": "min_area",
        "label": "Min Area %",
        "value": 0.15,
        "min": 0.01,
        "max": 20,
        "step": 0.05
      }
    ]
  },
  {
    "id": "daedalus.det_merge",
    "name": "Detections Merger",
    "source": "Daedalus",
    "category": "Fiducials",
    "desc": "Combines detections from parallel pipeline branches",
    "inputs": [
      {
        "name": "a",
        "type": "Detections"
      },
      {
        "name": "b",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "merged",
        "type": "Detections"
      }
    ],
    "params": []
  },
  {
    "id": "daedalus.bool_gate",
    "name": "Boolean Gate",
    "source": "Daedalus",
    "category": "IO",
    "desc": "Enables or gates downstream evaluation from a boolean condition",
    "inputs": [
      {
        "name": "in",
        "type": "Bool"
      }
    ],
    "outputs": [
      {
        "name": "out",
        "type": "Bool"
      }
    ],
    "params": []
  },
  {
    "id": "daedalus.scalar_clamp",
    "name": "Scalar Clamp & Smooth",
    "source": "Daedalus",
    "category": "IO",
    "desc": "Clamps and EMA-smooths scalar telemetry signals",
    "inputs": [
      {
        "name": "value",
        "type": "Scalar"
      }
    ],
    "outputs": [
      {
        "name": "value",
        "type": "Scalar"
      }
    ],
    "params": [
      {
        "key": "alpha",
        "label": "EMA Alpha",
        "value": 0.35,
        "min": 0.05,
        "max": 1.0,
        "step": 0.05
      }
    ]
  },
  {
    "id": "daedalus.frame_annotate",
    "name": "HUD Overlay Annotator",
    "source": "Daedalus",
    "category": "Draw",
    "desc": "Draws tag outlines, axes, crosshairs, and FPS onto preview",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "detections",
        "type": "Detections"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "params": [
      {
        "key": "thickness",
        "label": "Stroke px",
        "value": 2,
        "min": 1,
        "max": 6,
        "step": 1
      }
    ]
  },
  {
    "id": "daedalus.latency_probe",
    "name": "Pipeline Timing Probe",
    "source": "Daedalus",
    "category": "IO",
    "desc": "Measures exact frame-to-node latency in milliseconds",
    "inputs": [
      {
        "name": "frame",
        "type": "Frame"
      }
    ],
    "outputs": [
      {
        "name": "frame",
        "type": "Frame"
      },
      {
        "name": "ms",
        "type": "Scalar"
      }
    ],
    "params": []
  }
];
