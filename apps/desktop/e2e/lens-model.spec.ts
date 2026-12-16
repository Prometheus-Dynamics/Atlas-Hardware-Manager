// The lens model (src/lib/vision/lensModel.ts) against an outside reference: rays through the picture's edges that
// OpenCV computed for three lenses (fixtures/lens/make-lens-rays.py, OpenCV's own undistortion), a distorted pinhole,
// a distorted Kannala-Brandt fisheye and the board's nominal 150° fisheye. Every view cone and field of view Atlas
// draws comes from these rays.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { fieldOfView, lensFromAnswer, pixelRay, viewCone, viewOutline, type Ray } from "../src/lib/vision/lensModel";

type Fixture = {
  opencv: string;
  per_side: number;
  lenses: Record<string, { width: number; height: number; calibration: object; rays: { pixel: [number, number]; ray: Ray }[] }>;
};
const FIXTURE = JSON.parse(readFileSync(join(import.meta.dirname, "fixtures/lens/lens-rays.json"), "utf8")) as Fixture;
const deg = (a: Ray, b: Ray) =>
  (Math.acos(Math.max(-1, Math.min(1, (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) / (Math.hypot(...a) * Math.hypot(...b))))) * 180) / Math.PI;

for (const [name, fixture] of Object.entries(FIXTURE.lenses)) {
  test(`${name}: each edge pixel's ray is OpenCV's, and the outline is the picture's border`, () => {
    const lens = lensFromAnswer(fixture)!;
    expect(lens).not.toBeNull();
    for (const { pixel, ray } of fixture.rays) {
      expect(deg(pixelRay(lens.calibration, pixel[0], pixel[1]), ray), `${pixel}`).toBeLessThan(1e-4);
    }
    // The outline is the same edge pixels in the same order (clockwise from the top-left corner).
    const outline = viewOutline(lens, FIXTURE.per_side);
    expect(outline).toHaveLength(fixture.rays.length);
    outline.forEach((ray, i) => expect(deg(ray, fixture.rays[i]!.ray)).toBeLessThan(1e-4));
    // The angles across, up and down, and corner to corner are OpenCV's rays' (the middles of the sides, two corners).
    const q = FIXTURE.per_side;
    const r = (i: number) => fixture.rays[i]!.ray;
    const fov = fieldOfView(lens);
    expect(Math.abs(fov.h - deg(r(3 * q + q / 2), r(q + q / 2)))).toBeLessThan(1e-3);
    expect(Math.abs(fov.v - deg(r(q / 2), r(2 * q + q / 2)))).toBeLessThan(1e-3);
    expect(Math.abs(fov.d - deg(r(0), r(2 * q)))).toBeLessThan(1e-3);
  });
}

test("the board's nominal lens spans the stated 150° corner to corner, which a four-sided pyramid does not draw", () => {
  const lens = lensFromAnswer({ ...FIXTURE.lenses["fisheye-nominal"]!, nominal: true, nominal_from: "stated 150°" })!;
  expect(lens.nominal).toBe(true);
  const fov = fieldOfView(lens);
  expect(fov.d).toBeGreaterThan(149.5);
  expect(fov.d).toBeLessThan(150.5);
  // A pinhole of the same focal length (what 2·atan(size / 2f) assumes) is far narrower: 96° across, not 127°.
  const pinhole = (2 * Math.atan(1279 / 2 / 576.6) * 180) / Math.PI;
  expect(fov.h - pinhole).toBeGreaterThan(25);
  // The drawn cone's far edge follows the picture's border, not the pyramid through its corners: at the middle of
  // the top edge the pyramid's face (the plane through the lens and the two top corners) is over 20° above the ray.
  const cone = viewCone(lens, 1, 12);
  const corner = (i: number) => cone.lines.slice(24 + 6 * i, 24 + 6 * i + 3);
  const [a, b] = [corner(0), corner(12)];
  const face = (Math.atan2((a[1]! + b[1]!) / 2, (a[2]! + b[2]!) / 2) * 180) / Math.PI;
  const ray = (Math.atan2(cone.top[1], cone.top[2]) * 180) / Math.PI;
  expect(face - ray).toBeGreaterThan(20);
});
