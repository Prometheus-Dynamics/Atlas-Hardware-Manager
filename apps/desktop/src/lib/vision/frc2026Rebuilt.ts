// Official WPILib FRC 2026 REBUILT™ AprilTag Field Layouts (Blue-origin, v2026.2.1).
// Source: wpilibsuite/allwpilib (`2026-rebuilt-welded.json` & `2026-rebuilt-andymark.json`).
// 32 `tag36h11` markers (IDs 1..32, 0.1651 m / 6.5 in square).
import type { MapTag } from "./localizationMath";

export const FRC2026_WELDED_LENGTH = 16.541;
export const FRC2026_WELDED_WIDTH = 8.069;

export const FRC2026_ANDYMARK_LENGTH = 16.518;
export const FRC2026_ANDYMARK_WIDTH = 8.043;

// Official FIRST Tech Challenge (FTC) 12 ft × 12 ft perimeter (143.182 in = 3.6368 m).
export const FTC_FIELD_LENGTH = 3.6368;
export const FTC_FIELD_WIDTH = 3.6368;

// Official FTC 2025–2026 DECODE™ AprilTag 36h11 markers (IDs 20–24, 4.0 in / 0.1016 m square).
// Coordinates expressed in corner-origin [0..3.6368, 0..3.6368] m matching Atlas Map Editor.
export const FTC2025_DECODE_TAGS: readonly MapTag[] = [
  { id: 20, family: "36h11", x: 0.015, y: 2.7276, z: 0.7493, roll: 0, pitch: 0, yaw: 0 },
  { id: 21, family: "36h11", x: 1.8184, y: 3.6218, z: 0.2794, roll: 0, pitch: 0, yaw: -90 },
  { id: 22, family: "36h11", x: 1.8184, y: 0.015, z: 0.2794, roll: 0, pitch: 0, yaw: 90 },
  { id: 23, family: "36h11", x: 3.6218, y: 2.7276, z: 0.7493, roll: 0, pitch: 0, yaw: 180 },
  { id: 24, family: "36h11", x: 3.6218, y: 0.9092, z: 0.7493, roll: 0, pitch: 0, yaw: 180 },
];

export const FRC2026_REBUILT_WELDED_TAGS: readonly MapTag[] = [
  { id: 1, family: "36h11", x: 11.8780, y: 7.4248, z: 0.8890, roll: 0, pitch: 0, yaw: 180 },
  { id: 2, family: "36h11", x: 11.9154, y: 4.6380, z: 1.1240, roll: 0, pitch: 0, yaw: 90 },
  { id: 3, family: "36h11", x: 11.3119, y: 4.3902, z: 1.1240, roll: 0, pitch: 0, yaw: 180 },
  { id: 4, family: "36h11", x: 11.3119, y: 4.0346, z: 1.1240, roll: 0, pitch: 0, yaw: 180 },
  { id: 5, family: "36h11", x: 11.9154, y: 3.4312, z: 1.1240, roll: 0, pitch: 0, yaw: -90 },
  { id: 6, family: "36h11", x: 11.8780, y: 0.6445, z: 0.8890, roll: 0, pitch: 0, yaw: 180 },
  { id: 7, family: "36h11", x: 11.9529, y: 0.6445, z: 0.8890, roll: 0, pitch: 0, yaw: 0 },
  { id: 8, family: "36h11", x: 12.2710, y: 3.4312, z: 1.1240, roll: 0, pitch: 0, yaw: -90 },
  { id: 9, family: "36h11", x: 12.5192, y: 3.6790, z: 1.1240, roll: 0, pitch: 0, yaw: 0 },
  { id: 10, family: "36h11", x: 12.5192, y: 4.0346, z: 1.1240, roll: 0, pitch: 0, yaw: 0 },
  { id: 11, family: "36h11", x: 12.2710, y: 4.6380, z: 1.1240, roll: 0, pitch: 0, yaw: 90 },
  { id: 12, family: "36h11", x: 11.9529, y: 7.4248, z: 0.8890, roll: 0, pitch: 0, yaw: 0 },
  { id: 13, family: "36h11", x: 16.5333, y: 7.4033, z: 0.5524, roll: 0, pitch: 0, yaw: 180 },
  { id: 14, family: "36h11", x: 16.5333, y: 6.9715, z: 0.5524, roll: 0, pitch: 0, yaw: 180 },
  { id: 15, family: "36h11", x: 16.5330, y: 4.3236, z: 0.5524, roll: 0, pitch: 0, yaw: 180 },
  { id: 16, family: "36h11", x: 16.5330, y: 3.8918, z: 0.5524, roll: 0, pitch: 0, yaw: 180 },
  { id: 17, family: "36h11", x: 4.6631, y: 0.6445, z: 0.8890, roll: 0, pitch: 0, yaw: 0 },
  { id: 18, family: "36h11", x: 4.6256, y: 3.4312, z: 1.1240, roll: 0, pitch: 0, yaw: -90 },
  { id: 19, family: "36h11", x: 5.2292, y: 3.6790, z: 1.1240, roll: 0, pitch: 0, yaw: 0 },
  { id: 20, family: "36h11", x: 5.2292, y: 4.0346, z: 1.1240, roll: 0, pitch: 0, yaw: 0 },
  { id: 21, family: "36h11", x: 4.6256, y: 4.6380, z: 1.1240, roll: 0, pitch: 0, yaw: 90 },
  { id: 22, family: "36h11", x: 4.6631, y: 7.4248, z: 0.8890, roll: 0, pitch: 0, yaw: 0 },
  { id: 23, family: "36h11", x: 4.5882, y: 7.4248, z: 0.8890, roll: 0, pitch: 0, yaw: 180 },
  { id: 24, family: "36h11", x: 4.2700, y: 4.6380, z: 1.1240, roll: 0, pitch: 0, yaw: 90 },
  { id: 25, family: "36h11", x: 4.0219, y: 4.3902, z: 1.1240, roll: 0, pitch: 0, yaw: 180 },
  { id: 26, family: "36h11", x: 4.0219, y: 4.0346, z: 1.1240, roll: 0, pitch: 0, yaw: 180 },
  { id: 27, family: "36h11", x: 4.2700, y: 3.4312, z: 1.1240, roll: 0, pitch: 0, yaw: -90 },
  { id: 28, family: "36h11", x: 4.5882, y: 0.6445, z: 0.8890, roll: 0, pitch: 0, yaw: 180 },
  { id: 29, family: "36h11", x: 0.0077, y: 0.6660, z: 0.5524, roll: 0, pitch: 0, yaw: 0 },
  { id: 30, family: "36h11", x: 0.0077, y: 1.0978, z: 0.5524, roll: 0, pitch: 0, yaw: 0 },
  { id: 31, family: "36h11", x: 0.0081, y: 3.7457, z: 0.5524, roll: 0, pitch: 0, yaw: 0 },
  { id: 32, family: "36h11", x: 0.0081, y: 4.1775, z: 0.5524, roll: 0, pitch: 0, yaw: 0 },
];

export const FRC2026_REBUILT_ANDYMARK_TAGS: readonly MapTag[] = [
  { id: 1, family: "36h11", x: 11.8640, y: 7.4115, z: 0.8890, roll: 0, pitch: 0, yaw: 180 },
  { id: 2, family: "36h11", x: 11.9014, y: 4.6248, z: 1.1240, roll: 0, pitch: 0, yaw: 90 },
  { id: 3, family: "36h11", x: 11.2978, y: 4.3770, z: 1.1240, roll: 0, pitch: 0, yaw: 180 },
  { id: 4, family: "36h11", x: 11.2978, y: 4.0214, z: 1.1240, roll: 0, pitch: 0, yaw: 180 },
  { id: 5, family: "36h11", x: 11.9014, y: 3.4180, z: 1.1240, roll: 0, pitch: 0, yaw: -90 },
  { id: 6, family: "36h11", x: 11.8640, y: 0.6312, z: 0.8890, roll: 0, pitch: 0, yaw: 180 },
  { id: 7, family: "36h11", x: 11.9389, y: 0.6312, z: 0.8890, roll: 0, pitch: 0, yaw: 0 },
  { id: 8, family: "36h11", x: 12.2570, y: 3.4180, z: 1.1240, roll: 0, pitch: 0, yaw: -90 },
  { id: 9, family: "36h11", x: 12.5052, y: 3.6658, z: 1.1240, roll: 0, pitch: 0, yaw: 0 },
  { id: 10, family: "36h11", x: 12.5052, y: 4.0214, z: 1.1240, roll: 0, pitch: 0, yaw: 0 },
  { id: 11, family: "36h11", x: 12.2570, y: 4.6248, z: 1.1240, roll: 0, pitch: 0, yaw: 90 },
  { id: 12, family: "36h11", x: 11.9389, y: 7.4115, z: 0.8890, roll: 0, pitch: 0, yaw: 0 },
  { id: 13, family: "36h11", x: 16.4993, y: 7.3919, z: 0.5524, roll: 0, pitch: 0, yaw: 180 },
  { id: 14, family: "36h11", x: 16.4993, y: 6.9601, z: 0.5524, roll: 0, pitch: 0, yaw: 180 },
  { id: 15, family: "36h11", x: 16.4990, y: 4.3125, z: 0.5524, roll: 0, pitch: 0, yaw: 180 },
  { id: 16, family: "36h11", x: 16.4990, y: 3.8807, z: 0.5524, roll: 0, pitch: 0, yaw: 180 },
  { id: 17, family: "36h11", x: 4.6491, y: 0.6312, z: 0.8890, roll: 0, pitch: 0, yaw: 0 },
  { id: 18, family: "36h11", x: 4.6116, y: 3.4180, z: 1.1240, roll: 0, pitch: 0, yaw: -90 },
  { id: 19, family: "36h11", x: 5.2152, y: 3.6658, z: 1.1240, roll: 0, pitch: 0, yaw: 0 },
  { id: 20, family: "36h11", x: 5.2152, y: 4.0214, z: 1.1240, roll: 0, pitch: 0, yaw: 0 },
  { id: 21, family: "36h11", x: 4.6116, y: 4.6248, z: 1.1240, roll: 0, pitch: 0, yaw: 90 },
  { id: 22, family: "36h11", x: 4.6491, y: 7.4115, z: 0.8890, roll: 0, pitch: 0, yaw: 0 },
  { id: 23, family: "36h11", x: 4.5742, y: 7.4115, z: 0.8890, roll: 0, pitch: 0, yaw: 180 },
  { id: 24, family: "36h11", x: 4.2560, y: 4.6248, z: 1.1240, roll: 0, pitch: 0, yaw: 90 },
  { id: 25, family: "36h11", x: 4.0079, y: 4.3770, z: 1.1240, roll: 0, pitch: 0, yaw: 180 },
  { id: 26, family: "36h11", x: 4.0079, y: 4.0214, z: 1.1240, roll: 0, pitch: 0, yaw: 180 },
  { id: 27, family: "36h11", x: 4.2560, y: 3.4180, z: 1.1240, roll: 0, pitch: 0, yaw: -90 },
  { id: 28, family: "36h11", x: 4.5742, y: 0.6312, z: 0.8890, roll: 0, pitch: 0, yaw: 180 },
  { id: 29, family: "36h11", x: 0.0137, y: 0.6508, z: 0.5524, roll: 0, pitch: 0, yaw: 0 },
  { id: 30, family: "36h11", x: 0.0137, y: 1.0826, z: 0.5524, roll: 0, pitch: 0, yaw: 0 },
  { id: 31, family: "36h11", x: 0.0140, y: 3.7302, z: 0.5524, roll: 0, pitch: 0, yaw: 0 },
  { id: 32, family: "36h11", x: 0.0140, y: 4.1620, z: 0.5524, roll: 0, pitch: 0, yaw: 0 },
];

export type FieldLayoutPreset = {
  id: string;
  label: string;
  length: number;
  width: number;
  tagSizeM?: number;
  tags: readonly MapTag[];
};

export const FRC2026_LAYOUT_PRESETS: readonly FieldLayoutPreset[] = [
  {
    id: "2026-rebuilt-welded",
    label: "FRC 2026 REBUILT (Welded)",
    length: FRC2026_WELDED_LENGTH,
    width: FRC2026_WELDED_WIDTH,
    tagSizeM: 0.1651,
    tags: FRC2026_REBUILT_WELDED_TAGS,
  },
  {
    id: "2026-rebuilt-andymark",
    label: "FRC 2026 REBUILT (AndyMark)",
    length: FRC2026_ANDYMARK_LENGTH,
    width: FRC2026_ANDYMARK_WIDTH,
    tagSizeM: 0.1651,
    tags: FRC2026_REBUILT_ANDYMARK_TAGS,
  },
  {
    id: "2025-2026-ftc-decode",
    label: "FTC 2025–2026 DECODE",
    length: FTC_FIELD_LENGTH,
    width: FTC_FIELD_WIDTH,
    tagSizeM: 0.1016,
    tags: FTC2025_DECODE_TAGS,
  },
  {
    id: "2026-2027-ftc-biobuzz",
    label: "FTC 2026–2027 BIOBUZZ",
    length: FTC_FIELD_LENGTH,
    width: FTC_FIELD_WIDTH,
    tagSizeM: 0.1016,
    tags: [],
  },
];
