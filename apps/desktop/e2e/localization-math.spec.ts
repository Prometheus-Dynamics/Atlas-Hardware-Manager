import { expect, test } from "@playwright/test";
import {
  OPTICAL_TO_ROBOT_Q,
  normalizeTagFamily,
  rotateVecByQuat,
  solveDetectionSample,
  type MapTag,
  type SolverRigCam,
} from "../src/lib/vision/localizationMath";

const TAG_1: MapTag = {
  id: 1,
  family: "36h11",
  x: 16.0,
  y: 4.0,
  z: 1.0,
  roll: 0,
  pitch: 0,
  yaw: 180,
};

const RAZE_CAM: SolverRigCam = {
  id: "cam0",
  styxId: "lemnos_cam0-sensor-b46698758b984a67",
  label: "Front Cam",
  colorHex: "#06b6d4",
  colorInt: 0x06b6d4,
  x: 0.3,
  y: 0.0,
  z: 0.36,
  yawDeg: 0,
  pitchDeg: 0,
  rollDeg: 0,
  mountQuat: OPTICAL_TO_ROBOT_Q,
};

test("normalizes apriltag_36h11 and apriltag_16h5 families cleanly", () => {
  expect(normalizeTagFamily("apriltag_36h11")).toBe("36h11");
  expect(normalizeTagFamily("apriltag_16h5")).toBe("16h5");
  expect(normalizeTagFamily("tag25h9")).toBe("25h9");
});

test("verbatim Raze payload with robot_pose.valid=false and Eidos quat solves Field, Robot, and Tag spaces", () => {
  const verbatimRazePayload = {
    active: true,
    camera: "lemnos_cam0-sensor-b46698758b984a67.isp1",
    family: "apriltag_36h11",
    detections: [{ id: 1, decision_margin: 62.4 }],
    poses: [
      {
        id: 1,
        translation: [0.05, -0.02, 1.5],
        quat: [0.9659258, 0.0, 0.258819, 0.0], // +30 deg about optical +Y
        reprojection_error: 0.12,
        ambiguity: 0.04,
      },
    ],
    robot_pose: {
      valid: false,
      inlier_tags: 0,
      source: "standby",
      status: "calibrated",
    },
  };

  const res = solveDetectionSample(
    verbatimRazePayload,
    [RAZE_CAM],
    [TAG_1],
    { x: 0, y: 0, headingDeg: 0 },
    null,
  );

  // 1. Field Space: Tag Map fallback solves a real robot pose even when robot_pose.valid === false.
  expect(res.hasPose).toBe(true);
  expect(res.x).toBeGreaterThan(13.5);
  expect(res.x).toBeLessThan(15.8);
  expect(res.y).toBeGreaterThan(2.5);
  expect(res.y).toBeLessThan(5.5);

  // 2. Robot Space: `.isp1` suffix matches RAZE_CAM and robotQuat reflects the 30 deg tag rotation.
  expect(res.detections).toHaveLength(1);
  const det = res.detections[0]!;
  expect(det.camId).toBe("cam0");
  expect(det.tagKey).toBe("36h11:1");
  expect(det.robotX).toBeCloseTo(1.8, 2);
  expect(det.robotY).toBeCloseTo(-0.05, 2);
  expect(det.robotZ).toBeCloseTo(0.38, 2);
  expect(det.robotQuat).not.toBeNull();

  const normalRotated = rotateVecByQuat(det.robotQuat!, 1, 0, 0);
  expect(normalRotated[0]).toBeCloseTo(-Math.cos(Math.PI / 6), 2);
  expect(normalRotated[1]).toBeCloseTo(Math.sin(Math.PI / 6), 2);
  expect(normalRotated[2]).toBeCloseTo(0, 2);

  // 3. Tag Space: direct T_tag_robot places robot ~1.8 m in front of Tag #1.
  expect(det.tagToRobotPos).not.toBeNull();
  expect(det.tagToRobotQuat).not.toBeNull();
  expect(Math.hypot(...det.tagToRobotPos!)).toBeCloseTo(Math.hypot(det.robotX!, det.robotY!, det.robotZ!), 2);
});

test("straight-ahead tag (identity Eidos quat) faces back at robot upright and places robot directly in front", () => {
  const res = solveDetectionSample(
    {
      camera: "cam0",
      family: "apriltag_36h11",
      poses: [{ id: 1, translation: [0, 0, 1.5], quat: [1, 0, 0, 0] }],
      robot_pose: { valid: false, inlier_tags: 0 },
    },
    [RAZE_CAM],
    [TAG_1],
    { x: 0, y: 0, headingDeg: 0 },
    null,
  );

  expect(res.hasPose).toBe(true);
  expect(res.x).toBeCloseTo(14.2, 2);
  expect(res.y).toBeCloseTo(4.0, 2);
  expect(res.headingDeg).toBe(0);

  const det = res.detections[0]!;
  const normal = rotateVecByQuat(det.robotQuat!, 1, 0, 0);
  const up = rotateVecByQuat(det.robotQuat!, 0, 0, 1);
  expect(normal[0]).toBeCloseTo(-1, 4);
  expect(up[2]).toBeCloseTo(1, 4);
  expect(det.tagToRobotPos![0]).toBeCloseTo(1.8, 2);
  expect(det.tagToRobotPos![1]).toBeCloseTo(0, 2);
  expect(det.tagToRobotPos![2]).toBeCloseTo(-0.36, 2);
});
