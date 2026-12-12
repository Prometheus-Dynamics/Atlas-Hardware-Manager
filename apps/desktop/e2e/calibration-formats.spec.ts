import { expect, test } from "@playwright/test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { exportCalibration, importCalibration, readCalibration, uncertaintyWords } from "../src/lib/vision/calibrationMath";

// The Raze's own PhotonVision calibration of its camera at 1280 x 800: the file the Raze image installs as
// default_calibrations/lemnos_cam0-sensor/1280x800.json (photonvision-image 67b19638, pv2027-styx raze-leds), its
// observations and optimisation poses cut to one each (Atlas reads neither). LENSMODEL_OPENCV_FISHEYE, k1..k4.
const RAZE_FISHEYE = readFileSync(join(import.meta.dirname, "fixtures/raze-cam0-1280x800.photonvision.json"), "utf8");
const raze = JSON.parse(RAZE_FISHEYE);

const pv = (over: Record<string, unknown>) =>
  JSON.stringify({
    resolution: { width: 1280, height: 800 },
    cameraIntrinsics: { rows: 3, cols: 3, type: 6, data: [600, 0, 640, 0, 600, 400, 0, 0, 1] },
    distCoeffs: { rows: 1, cols: 5, type: 6, data: [0.1, -0.2, 0.001, 0.002, 0.05] },
    ...over,
  });
const error = (r: ReturnType<typeof importCalibration>) => ("error" in r ? r.error : null);

test("a Raze fisheye PhotonVision calibration comes in as fisheye, k1..k4 by name", () => {
  const r = importCalibration(RAZE_FISHEYE);
  if ("error" in r) throw new Error(r.error);
  const [fx, skew, cx, , fy, cy] = raze.cameraIntrinsics.data;
  const [k1, k2, k3, k4] = raze.distCoeffs.data;
  expect(r).toEqual({
    format: "photonvision",
    width: 1280,
    height: 800,
    calibration: { lens: "fisheye", fx, fy, cx, cy, skew, k1, k2, k3, k4 },
  });
  // No pinhole tangential terms: k3 and k4 were read as p1 and p2 before.
  expect(r.calibration).not.toHaveProperty("p1");
});

test("a fisheye calibration goes out to PhotonVision as LENSMODEL_OPENCV_FISHEYE and comes back the same", () => {
  const r = importCalibration(RAZE_FISHEYE);
  if ("error" in r) throw new Error(r.error);
  const calib = readCalibration({ ...r.calibration, width: r.width, height: r.height })!;
  const out = exportCalibration("photonvision", calib, { camera: "lemnos_cam0-sensor" });
  if ("error" in out) throw new Error(out.error);
  const doc = JSON.parse(out.content);
  expect(doc.lensmodel).toBe("LENSMODEL_OPENCV_FISHEYE");
  expect(doc.distCoeffs).toEqual(raze.distCoeffs);
  expect(doc.cameraIntrinsics).toEqual(raze.cameraIntrinsics);
  expect(doc.resolution).toEqual({ width: 1280, height: 800 });
  expect(importCalibration(out.content)).toEqual(r);
});

test("a pinhole calibration still comes in as pinhole, and goes out named LENSMODEL_OPENCV", () => {
  for (const file of [pv({}), pv({ lensmodel: "LENSMODEL_OPENCV" })]) {
    const r = importCalibration(file);
    if ("error" in r) throw new Error(r.error);
    expect(r.calibration).toMatchObject({ lens: "pinhole", k1: 0.1, k2: -0.2, p1: 0.001, p2: 0.002, k3: 0.05 });
    const out = exportCalibration("photonvision", readCalibration({ ...r.calibration, width: 1280, height: 800 })!, { camera: "c" });
    if ("error" in out) throw new Error(out.error);
    expect(JSON.parse(out.content).lensmodel).toBe("LENSMODEL_OPENCV");
  }
});

test("what cannot be converted is refused with the reason", () => {
  expect(error(importCalibration(pv({ lensmodel: "LENSMODEL_STERIOGRAPHIC" })))).toContain("mrcal lens model");
  expect(error(importCalibration(pv({ lensmodel: "LENSMODEL_SPLINED_STERIOGRAPHIC" })))).toContain("mrcal lens model");
  expect(error(importCalibration(pv({ lensmodel: "LENSMODEL_SOMETHING" })))).toContain('"LENSMODEL_SOMETHING"');
  // A fisheye model takes k1..k4 only; a pinhole one 4, 5 or 8 terms (not OpenCV's 12 or 14).
  expect(error(importCalibration(pv({ lensmodel: "LENSMODEL_OPENCV_FISHEYE" })))).toContain("5 distortion coefficients, and the fisheye model takes 4");
  const fourteen = { rows: 1, cols: 14, type: 6, data: Array(14).fill(0) };
  expect(error(importCalibration(pv({ distCoeffs: fourteen })))).toContain("the pinhole model takes 4, 5 or 8");
  // OpenCV files: a model name Atlas does not know is refused rather than read as pinhole.
  const cv = (model: string) =>
    JSON.stringify({
      image_width: 1280,
      image_height: 800,
      distortion_model: model,
      camera_matrix: { rows: 3, cols: 3, data: [600, 0, 640, 0, 600, 400, 0, 0, 1] },
      distortion_coefficients: { rows: 1, cols: 4, data: [0.1, 0.2, 0.3, 0.4] },
    });
  expect(error(importCalibration(cv("equidistant")))).toContain('"equidistant"');
  expect(importCalibration(cv("fisheye"))).toMatchObject({ calibration: { lens: "fisheye", k3: 0.3, k4: 0.4 } });
});

test("where the board takes a calibration's uncertainty from reads in words, and nothing when it does not say", () => {
  const solved = { uncertainty: { kind: "solved", views: 40, rms_px: 0.3149 } };
  expect(uncertaintyWords("solved", solved)).toBe("From this solve (40 views, 0.31 px)");
  expect(uncertaintyWords("solved", {})).toBe("From this solve");
  expect(uncertaintyWords("default", {})).toBe("Default for an imported calibration");
  expect(uncertaintyWords("given", { uncertainty: { kind: "stated" } })).toBe("As given in the calibration file");
  expect(uncertaintyWords("none", null)).toBe("Wide: nominal lens, not calibrated");
  // A board from before the field, or a word Atlas does not know: no row.
  expect(uncertaintyWords(undefined, solved)).toBeNull();
  expect(uncertaintyWords("measured", solved)).toBeNull();
});
