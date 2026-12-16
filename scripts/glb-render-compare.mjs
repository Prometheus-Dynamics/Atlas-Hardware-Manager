#!/usr/bin/env node
// Renders two .glb files the way the UI's 3D scene takes the case model, from the same cameras, and compares them.
//
//   node scripts/glb-render-compare.mjs <old.glb> <new.glb> <out dir> [--control <metres>]
//
// The page runs in Playwright's headless Chromium with WebGL from SwiftShader (no GPU needed; the UI gate's
// browser, PLAYWRIGHT_BROWSERS_PATH). Each model is loaded with three's GLTFLoader and the meshopt decoder, and every
// mesh's normals are made as studioScene.ts makes them (toCreasedNormals, 30 degrees), with the file's own materials.
// Eight cameras look at the model's bounding box: six faces and two corners, aimed a little off its centre so the
// CAD's round coordinates do not fall on pixel centres. For each view it counts:
//   - silhouette: pixels covered in one render and not the other;
//   - changed: pixels whose colour differs by more than 2 of 255 in any channel, and the largest difference;
// and the same for a control: the old model moved by --control (default 0.01 mm, the tolerance a packed model is held to;
// about 0.08 px here) along the diagonal. A pixel whose centre sits on an edge flips for any shift at all (0.1 um of
// the unchanged model flipped 22 pixels of one view), so "the same" means: no more change than moving the original by
// the bound. Exit 1 when a view's silhouette or changed share is above the control's
// by more than the slack below. The renders and the difference of the worst view, amplified 16 times, are written to
// <out dir> as PNG.

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const app = new URL("../apps/desktop/", import.meta.url).pathname;
const { chromium } = await import(join(app, "node_modules/playwright-core/index.mjs"));

const argv = process.argv.slice(2);
let control = 0.00001;
if (argv.includes("--control")) control = Number(argv.splice(argv.indexOf("--control"), 2)[1]);
const [oldPath, newPath, outDir] = argv;
if (!outDir || !(control >= 0)) {
  console.error("usage: node scripts/glb-render-compare.mjs <old.glb> <new.glb> <out dir> [--control <metres>]");
  process.exit(2);
}
mkdirSync(outDir, { recursive: true });

const SIZE = 640;
// A view differs when its silhouette changes by more than SILHOUETTE_SLACK pixels beyond the control's, or more than
// CHANGED_SLACK % of its covered pixels change colour beyond the control's share.
const SILHOUETTE_SLACK = 2, CHANGED_SLACK = 0.05;
const page_html = `<!doctype html><html><body style="margin:0">
<script type="importmap">{"imports":{"three":"/three/build/three.module.js","three/examples/jsm/":"/three/examples/jsm/"}}</script>
<script type="module">
import * as THREE from "three";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { MeshoptDecoder } from "three/examples/jsm/libs/meshopt_decoder.module.js";
import { toCreasedNormals } from "three/examples/jsm/utils/BufferGeometryUtils.js";
const size = ${SIZE};
const renderer = new THREE.WebGLRenderer({ antialias: false, preserveDrawingBuffer: true });
renderer.setSize(size, size);
renderer.setPixelRatio(1);
document.body.appendChild(renderer.domElement);
async function load(url) {
  const gltf = await new GLTFLoader().setMeshoptDecoder(MeshoptDecoder).loadAsync(url);
  const meshes = [];
  gltf.scene.traverse((node) => {
    if (node.isMesh) { node.geometry = toCreasedNormals(node.geometry, Math.PI / 6); meshes.push(node.name); }
  });
  return { scene: gltf.scene, meshes };
}
window.renderBoth = async () => {
  const [a, b] = await Promise.all([load("/old.glb"), load("/new.glb")]);
  const box = new THREE.Box3().setFromObject(a.scene);
  const boxB = new THREE.Box3().setFromObject(b.scene);
  const centre = box.getCenter(new THREE.Vector3());
  const radius = box.getSize(new THREE.Vector3()).length() / 2;
  const dirs = [[0,0,1],[0,0,-1],[1,0,0],[-1,0,0],[0,1,0],[0,-1,0],[1,1,1],[-1,-0.6,0.8]];
  const views = [];
  // The cameras aim a little off the box's centre, by amounts that are no round number of microns: aimed at the
  // centre, the CAD's axis-aligned edges (round coordinates) fall exactly on pixel centres, and a shift of 0.1 um of
  // the unchanged model flipped 299 pixels of one view (2026-12-05).
  const aim = centre.clone().add(new THREE.Vector3(0.00137, 0.00291, 0.00213).multiplyScalar(radius));
  // The control: the old model moved by ${"$"}{control} m along the diagonal, rendered the same way.
  const nudge = ${control} / Math.sqrt(3);
  const compare = (pa, pb, diff) => {
    let covered = 0, silhouette = 0, changed = 0, largest = 0;
    for (let p = 0; p < pa.length; p += 4) {
      const inA = pa[p] | pa[p + 1] | pa[p + 2], inB = pb[p] | pb[p + 1] | pb[p + 2];
      if (inA || inB) covered++;
      if (!!inA !== !!inB) silhouette++;
      const dd = Math.max(Math.abs(pa[p] - pb[p]), Math.abs(pa[p + 1] - pb[p + 1]), Math.abs(pa[p + 2] - pb[p + 2]));
      if (dd > 2) changed++;
      largest = Math.max(largest, dd);
      if (diff) {
        const row = size - 1 - Math.floor(p / 4 / size), col = (p / 4) % size, o = (row * size + col) * 4;
        for (let k = 0; k < 3; k++) diff.data[o + k] = Math.min(255, Math.abs(pa[p + k] - pb[p + k]) * 16);
        diff.data[o + 3] = 255;
      }
    }
    return { covered, silhouette, changed, largest };
  };
  for (const d of dirs) {
    const dir = new THREE.Vector3(...d).normalize();
    const shots = [];
    for (const [model, moved] of [[a, false], [b, false], [a, true]]) {
      const scene = new THREE.Scene();
      scene.background = new THREE.Color(0x000000);
      scene.add(new THREE.HemisphereLight(0xffffff, 0x404040, 1.2));
      const key = new THREE.DirectionalLight(0xffffff, 2.2);
      key.position.copy(dir).add(new THREE.Vector3(0.4, 0.7, 0.2)).multiplyScalar(radius * 4);
      scene.add(key);
      model.scene.position.setScalar(moved ? nudge : 0);
      scene.add(model.scene);
      const camera = new THREE.PerspectiveCamera(30, 1, radius / 20, radius * 20);
      camera.position.copy(aim).addScaledVector(dir, radius / Math.sin(THREE.MathUtils.degToRad(15)) * 1.05);
      const vertical = Math.abs(d[1]) > 0.9 && d[0] === 0 && d[2] === 0;
      camera.up.set(0, vertical ? 0 : 1, vertical ? 1 : 0);
      camera.lookAt(aim);
      renderer.render(scene, camera);
      const pixels = new Uint8Array(size * size * 4);
      const gl = renderer.getContext();
      gl.readPixels(0, 0, size, size, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
      shots.push({ pixels, png: renderer.domElement.toDataURL("image/png") });
      scene.remove(model.scene);
      model.scene.position.setScalar(0);
    }
    // The comparison, here: only the counts and the pictures leave the page.
    const diff = new ImageData(size, size);
    const vs = compare(shots[0].pixels, shots[1].pixels, diff);
    const floor = compare(shots[0].pixels, shots[2].pixels, null);
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = size;
    canvas.getContext("2d").putImageData(diff, 0, 0);
    views.push({ dir: d, ...vs, floor, pngs: shots.slice(0, 2).map((s) => s.png), diff: canvas.toDataURL("image/png") });
  }
  return { views, meshesA: a.meshes, meshesB: b.meshes, boxA: [box.min.toArray(), box.max.toArray()], boxB: [boxB.min.toArray(), boxB.max.toArray()],
           gl: renderer.getContext().getParameter(renderer.getContext().VERSION), renderer: (() => { const g = renderer.getContext(); const e = g.getExtension("WEBGL_debug_renderer_info"); return e ? g.getParameter(e.UNMASKED_RENDERER_WEBGL) : "?"; })() };
};
window.ready = true;
</script></body></html>`;

const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
const page = await browser.newPage();
await page.route("http://glb.test/**", async (route) => {
  const path = new URL(route.request().url()).pathname;
  if (path === "/") return route.fulfill({ body: page_html, contentType: "text/html" });
  if (path === "/old.glb") return route.fulfill({ body: readFileSync(oldPath), contentType: "model/gltf-binary" });
  if (path === "/new.glb") return route.fulfill({ body: readFileSync(newPath), contentType: "model/gltf-binary" });
  if (path.startsWith("/three/")) return route.fulfill({ body: readFileSync(join(app, "node_modules", path)), contentType: "text/javascript" });
  return route.fulfill({ status: 404 });
});
page.on("pageerror", (e) => console.error("page:", e.message));
await page.goto("http://glb.test/");
await page.waitForFunction(() => window.ready === true);
const got = await page.evaluate(() => window.renderBoth());
await browser.close();

console.log(`WebGL: ${got.gl}; renderer: ${got.renderer}`);
console.log(`meshes: old ${got.meshesA.join(",")}`);
console.log(`        new ${got.meshesB.join(",")}${got.meshesA.join() === got.meshesB.join() ? " (same)" : " (DIFFERENT)"}`);
const mm = (v) => v.map((x) => (x * 1000).toFixed(4)).join(",");
console.log(`box mm: old ${mm(got.boxA[0])} .. ${mm(got.boxA[1])}; new ${mm(got.boxB[0])} .. ${mm(got.boxB[1])}`);
let failed = got.meshesA.join() !== got.meshesB.join();
let worst = null;
got.views.forEach((view, i) => {
  const { covered, silhouette, changed, largest } = view;
  const share = covered ? (100 * changed) / covered : 0;
  const f = view.floor, floorShare = f.covered ? (100 * f.changed) / f.covered : 0;
  const bad = silhouette > f.silhouette + SILHOUETTE_SLACK || share > floorShare + CHANGED_SLACK;
  failed ||= bad;
  console.log(`view ${i} from [${view.dir}]: covered ${covered} px, silhouette ${silhouette} px, changed ${changed} px (${share.toFixed(3)} %), largest ${largest}/255` +
    `; control (old moved ${control * 1000} mm): silhouette ${f.silhouette} px, changed ${f.changed} px (${floorShare.toFixed(3)} %)${bad ? "  DIFFERS" : ""}`);
  view.pngs.forEach((png, k) => writeFileSync(join(outDir, `view${i}-${k ? "new" : "old"}.png`), Buffer.from(png.split(",")[1], "base64")));
  if (!worst || changed > worst.changed) worst = { i, changed, diff: view.diff };
});
// The difference of the view that changed most, amplified 16 times.
if (worst) writeFileSync(join(outDir, `view${worst.i}-diff-x16.png`), Buffer.from(worst.diff.split(",")[1], "base64"));
console.log(failed ? "glb-render-compare: the renders DIFFER" : "glb-render-compare: the renders are the same within the limits");
process.exit(failed ? 1 : 0);
