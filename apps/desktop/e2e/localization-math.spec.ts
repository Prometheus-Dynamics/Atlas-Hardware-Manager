import { expect, test } from "@playwright/test";
import { mountTransform, transformMount } from "../src/lib/vision/calibrationMath";
import {
  OPTICAL_TO_ROBOT_Q,
  normalizeTagFamily,
  quatMul,
  rotateVecByQuat,
  solveDetectionSample,
  tagSpaceGroundY,
  transformFromThreeMountQuat,
  type MapTag,
  type Quat,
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

function qAxis(axis: [number, number, number], deg: number): Quat {
  const half = ((deg * Math.PI) / 180) * 0.5;
  const s = Math.sin(half);
  return [Math.cos(half), axis[0] * s, axis[1] * s, axis[2] * s];
}

test("all 6 physical DOF motions map accurately in Robot, Tag, and Three.js frames", () => {
  const runOne = (translation: [number, number, number], quat: Quat) => {
    const res = solveDetectionSample(
      {
        camera: "cam0",
        family: "apriltag_36h11",
        poses: [{ id: 1, translation, quat }],
        robot_pose: { valid: false, inlier_tags: 0 },
      },
      [RAZE_CAM],
      [TAG_1],
      { x: 0, y: 0, headingDeg: 0 },
    );
    return res.detections[0]!;
  };

  // 1. Translations: right (+X_c -> -Y_rob), left (-X_c -> +Y_rob), up (-Y_c -> +Z_rob), down (+Y_c -> -Z_rob), fwd (+Z_c -> +X_rob).
  const rightDet = runOne([0.4, 0, 1.5], [1, 0, 0, 0]);
  expect(rightDet.robotY!).toBeCloseTo(-0.4, 3);
  const leftDet = runOne([-0.4, 0, 1.5], [1, 0, 0, 0]);
  expect(leftDet.robotY!).toBeCloseTo(0.4, 3);
  const upDet = runOne([0, -0.25, 1.5], [1, 0, 0, 0]);
  expect(upDet.robotZ!).toBeCloseTo(0.36 + 0.25, 3);
  const downDet = runOne([0, 0.25, 1.5], [1, 0, 0, 0]);
  expect(downDet.robotZ!).toBeCloseTo(0.36 - 0.25, 3);
  const fwdDet = runOne([0, 0, 2.5], [1, 0, 0, 0]);
  expect(fwdDet.robotX!).toBeCloseTo(0.3 + 2.5, 3);

  // 2. Yaw left / right (+30 / -30 deg about Eidos +Y down): front normal turns toward +Y_rob / -Y_rob.
  const yawLeft = runOne([0, 0, 1.5], qAxis([0, 1, 0], 30));
  const yawLeftNorm = rotateVecByQuat(yawLeft.robotQuat!, 1, 0, 0);
  expect(yawLeftNorm[1]).toBeCloseTo(0.5, 3);
  const yawRight = runOne([0, 0, 1.5], qAxis([0, 1, 0], -30));
  const yawRightNorm = rotateVecByQuat(yawRight.robotQuat!, 1, 0, 0);
  expect(yawRightNorm[1]).toBeCloseTo(-0.5, 3);

  // 3. Pitch top-toward (+30 deg about Eidos +X right -> normal tilts DOWN -Z_rob) & top-away (-30 deg -> normal tilts UP +Z_rob).
  const pitchDown = runOne([0, 0, 1.5], qAxis([1, 0, 0], 30));
  const pitchDownNorm = rotateVecByQuat(pitchDown.robotQuat!, 1, 0, 0);
  expect(pitchDownNorm[2]).toBeCloseTo(-0.5, 3);
  const pitchUp = runOne([0, 0, 1.5], qAxis([1, 0, 0], -30));
  const pitchUpNorm = rotateVecByQuat(pitchUp.robotQuat!, 1, 0, 0);
  expect(pitchUpNorm[2]).toBeCloseTo(0.5, 3);

  // 4. Roll CW (+30 deg about Eidos +Z into tag -> tag +Z_up tilts RIGHT -Y_rob) & CCW (-30 deg -> tag +Z_up tilts LEFT +Y_rob).
  const rollCw = runOne([0, 0, 1.5], qAxis([0, 0, 1], 30));
  const rollCwUp = rotateVecByQuat(rollCw.robotQuat!, 0, 0, 1);
  expect(rollCwUp[1]).toBeCloseTo(-0.5, 3);
  expect(rollCwUp[2]).toBeCloseTo(Math.cos(Math.PI / 6), 3);
  const rollCcw = runOne([0, 0, 1.5], qAxis([0, 0, 1], -30));
  const rollCcwUp = rotateVecByQuat(rollCcw.robotQuat!, 0, 0, 1);
  expect(rollCcwUp[1]).toBeCloseTo(0.5, 3);
  expect(rollCcwUp[2]).toBeCloseTo(Math.cos(Math.PI / 6), 3);

  // 5. Three.js coordinate conversion preserves dot product and right-handedness for Tag Space & Robot Space.
  const [qw, qx, qy, qz] = rollCw.robotQuat!;
  const qThree: Quat = [qw, qx, qz, -qy];
  const threeUp = rotateVecByQuat(qThree, 0, 1, 0); // WPILib +Z_up -> Three +Y
  expect(threeUp[0]).toBeCloseTo(rollCwUp[0], 4);
  expect(threeUp[1]).toBeCloseTo(rollCwUp[2], 4);
  expect(threeUp[2]).toBeCloseTo(-rollCwUp[1], 4);
});

test("a 180-deg rolled mount turns Robot and Tag space, and Field space is where the board says it is", () => {
  const rolledMount = mountTransform({ forward: 0.38, left: 0, up: 0.36, turn: 0, tilt: 0, roll: 180 });
  const rolledCam: SolverRigCam = {
    ...RAZE_CAM,
    x: 0.38,
    y: 0,
    z: 0.36,
    rollDeg: 180,
    mountQuat: [
      rolledMount.rotation.w,
      rolledMount.rotation.x,
      rolledMount.rotation.y,
      rolledMount.rotation.z,
    ],
  };

  // Camera is mounted upside-down (roll=180) looking straight at an upright Tag #1:
  // in the upside-down image, the tag appears upside-down (180 deg about optical +Z) and shifted slightly right (+X_c -> +Y_rob!).
  const upsideDownTagQuat = qAxis([0, 0, 1], 180);
  const payload = {
    camera: "lemnos_cam0-sensor-b46698758b984a67.isp1",
    family: "apriltag_36h11",
    poses: [{ id: 1, translation: [0.2, 0, 1.5], quat: upsideDownTagQuat }],
    // Board has no saved mount (defaults to roll=0), so board's robot_pose disagrees with rolledCam!
    robot_pose: {
      valid: true,
      translation: [14.5, 4.2, 0],
      quat: [1, 0, 0, 0],
      inlier_tags: 1,
    },
  };

  const consistent = solveDetectionSample(
    payload,
    [rolledCam],
    [TAG_1],
    { x: 0, y: 0, headingDeg: 0 },
  );

  // Robot Space: rolled mount flips camera +X (0.2) to robot +Y (+0.2) and cancels the upside-down tag rotation -> tag is upright!
  const det = consistent.detections[0]!;
  expect(det.robotX!).toBeCloseTo(1.88, 2);
  expect(det.robotY!).toBeCloseTo(0.2, 2);
  const tagUp = rotateVecByQuat(det.robotQuat!, 0, 0, 1);
  expect(tagUp[2]).toBeCloseTo(1, 3);

  // Field Space is the board's own pose, not one worked out from a mount only Atlas holds.
  expect(consistent.hasPose).toBe(true);
  expect(consistent.x).toBeCloseTo(14.5, 2);
  expect(consistent.y).toBeCloseTo(4.2, 2);
  expect(consistent.headingDeg).toBe(0);

  // Tag Space: Tag #1's +X faces robot at +1.88, Tag #1's +Y (left of tag = right of robot) sees robot at +0.2.
  expect(det.tagToRobotPos![0]).toBeCloseTo(1.88, 2);
  expect(det.tagToRobotPos![1]).toBeCloseTo(0.2, 2);
});

test("transformFromThreeMountQuat round-trips CalibrationWorkspace gizmo angles without 180-deg roll flips", () => {
  const cases: [number, number, number][] = [
    [0, 0, 0],
    [30, 0, 0],
    [0, 20, 0],
    [15, -10, 25],
    [-45, 12, 179.1],
    [120, -35, -60],
  ];
  for (const [yaw, pitchDown, roll] of cases) {
    // Replicate CalibrationWorkspace Three.js YXZ Euler: Ry(yaw+90) * Rx(pitchDown) * Rz(roll)
    const qt = quatMul(quatMul(qAxis([0, 1, 0], yaw + 90), qAxis([1, 0, 0], pitchDown)), qAxis([0, 0, 1], roll));
    const rotWpi = transformFromThreeMountQuat({ w: qt[0], x: qt[1], y: qt[2], z: qt[3] });
    const m = transformMount({ translation: { x: 0.3, y: 0, z: 0.36 }, rotation: rotWpi });
    expect(m.turn).toBeCloseTo(yaw, 2);
    expect(-m.tilt).toBeCloseTo(pitchDown, 2);
    expect(m.roll).toBeCloseTo(roll, 2);
  }
});

test("Tag Space ground reference Y stays strictly invariant at 0 across vertical robot motion", () => {
  // Simulate robot moving vertically relative to Tag #1 (tag mounted above or below camera).
  const cameraHeights = [-0.6, -0.36, 0.0, 0.45, 1.1];
  for (const ty of cameraHeights) {
    const res = solveDetectionSample(
      {
        camera: "cam0",
        family: "apriltag_36h11",
        poses: [{ id: 1, translation: [0, ty, 1.5], quat: [1, 0, 0, 0] }],
        robot_pose: { valid: false, inlier_tags: 0 },
      },
      [RAZE_CAM],
      [TAG_1],
      { x: 0, y: 0, headingDeg: 0 },
    );
    const det = res.detections[0]!;
    expect(det.tagToRobotPos).not.toBeNull();
    const robotThreeY = det.tagToRobotPos![2];
    // Tag stays locked at (0,0,0) and studio ground stays strictly at Y = 0 regardless of robotThreeY.
    expect(tagSpaceGroundY(robotThreeY)).toBe(0);
  }
});

// The names a real board gives them (2026-12-10): a result names its camera by the frame socket, Styx lists it by id.
test("a board's result is matched to the camera Styx lists, whichever of its names it uses", () => {
  const camera = (id: string): SolverRigCam => ({ ...RAZE_CAM, id, styxId: id });
  const from = (name: string, cams: SolverRigCam[]) =>
    solveDetectionSample(
      { camera: name, family: "apriltag_36h11", detections: [{ id: 1 }], poses: [{ id: 1, translation: [0, 0, 1.5], quat: [1, 0, 0, 0] }] },
      cams,
      [TAG_1],
      { x: 0, y: 0 },
    );
  const cams = [camera("usb:xhci-hcd.1-1"), camera("lemnos:cam0-sensor")];
  const csi = from("lemnos_cam0-sensor-b46698758b984a67.isp1", cams);
  expect(csi.hasPose).toBe(true);
  expect(csi.detections[0]!.camId).toBe("lemnos:cam0-sensor");
  expect(from("usb_xhci-hcd_1-1-a8ed50fef68b1d78", cams).detections[0]!.camId).toBe("usb:xhci-hcd.1-1");
  // A camera nobody listed places nothing, and neither does one linked from another board.
  expect(from("lemnos_cam1-sensor-0011223344556677.isp1", cams).hasPose).toBe(false);
  expect(from("lemnos_cam0-sensor-b46698758b984a67.isp1", [{ ...RAZE_CAM, id: "rig:b:cam0", styxId: "lemnos:cam0-sensor" }]).hasPose).toBe(false);
});

test("a pose the board refused (HeliOS's ambiguity floor) places no robot: not its numbers, not one solved from its tags", () => {
  const sample = {
    active: true,
    camera: "lemnos_cam0-sensor-b46698758b984a67.isp1",
    family: "apriltag_36h11",
    detections: [{ id: 1, decision_margin: 62.4 }],
    poses: [{ id: 1, translation: [0.05, -0.02, 1.5], quat: [0.9659258, 0.0, 0.258819, 0.0], ambiguity: 0.94 }],
    robot_pose: {
      valid: false,
      refused: "ambiguity",
      why: "ambiguity 0.94 is 0.4 or more: its tags may be solved as their mirror",
      ambiguity: 0.94,
      translation: [14.2, 4.1, 0.0],
      quat: [1, 0, 0, 0],
      inlier_tags: 1,
    },
  };
  const res = solveDetectionSample(sample, [RAZE_CAM], [TAG_1], { x: 1, y: 2, headingDeg: 0 });
  expect(res.hasPose).toBe(false);
  expect([res.x, res.y]).toEqual([1, 2]);
  // The tag itself is still listed, from the robot.
  expect(res.detections).toHaveLength(1);
  expect(res.detections[0]!.robotX).toBeCloseTo(1.8, 2);
});

test("Eidos's ambiguous verdict places no robot either; a pose the board simply did not find still falls back to the tags", () => {
  const base = {
    camera: "lemnos_cam0-sensor-b46698758b984a67.isp1",
    family: "apriltag_36h11",
    detections: [{ id: 1, decision_margin: 62.4 }],
    poses: [{ id: 1, translation: [0.05, -0.02, 1.5], quat: [0.9659258, 0.0, 0.258819, 0.0] }],
  };
  const ambiguous = {
    ...base,
    robot_pose: {
      valid: false,
      status: "ambiguous",
      translation: [14.2, 4.1, 0.0],
      quat: [1, 0, 0, 0],
      inlier_tags: 1,
      alternative: { translation: [14.6, 3.2, 0.0], quat: [0.98, 0, 0, 0.2], rms_px: 0.4 },
      mirror_ratio: 1.1,
    },
  };
  const res = solveDetectionSample(ambiguous, [RAZE_CAM], [TAG_1], { x: 1, y: 2, headingDeg: 0 });
  expect(res.hasPose).toBe(false);
  // Both solves, the chosen one and its mirror, each with its heading, for the field's two faint robots.
  expect(res.ambiguous.map((p) => [p.x, p.y, Math.round(p.headingDeg ?? NaN)])).toEqual([
    [14.2, 4.1, 0],
    [14.6, 3.2, 23],
  ]);
  // Without its alternative there is no pair to draw.
  const lone = { ...ambiguous, robot_pose: { ...ambiguous.robot_pose, alternative: undefined } };
  expect(solveDetectionSample(lone, [RAZE_CAM], [TAG_1], { x: 1, y: 2, headingDeg: 0 }).ambiguous).toEqual([]);
  const notFound = { ...base, robot_pose: { valid: false, status: "calibrated", inlier_tags: 0 } };
  expect(solveDetectionSample(notFound, [RAZE_CAM], [TAG_1], { x: 1, y: 2, headingDeg: 0 }).hasPose).toBe(true);
  expect(solveDetectionSample(notFound, [RAZE_CAM], [TAG_1], { x: 1, y: 2, headingDeg: 0 }).ambiguous).toEqual([]);
});
