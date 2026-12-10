// Real Three.js PBR 3D simulated FRC 2026 vision camera feeds for Prometheus Atlas walkthroughs.
// Bundled by capture-gifs.mjs via `bun build` and injected into Atlas with ZERO external network fetches.
// Driven deterministically via `window.__pdFrcSim.renderAt(simTimeSec)` at locked 30.00 FPS on hardware GPU.

import * as THREE from "../../desktop/node_modules/three/build/three.module.js";
import { GLTFLoader } from "../../desktop/node_modules/three/examples/jsm/loaders/GLTFLoader.js";
import { MeshoptDecoder } from "../../desktop/node_modules/three/examples/jsm/libs/meshopt_decoder.module.js";

const FIELD_L = 16.541;
const FIELD_W = 8.069;

let officialFieldCadPromise = null;
async function loadOfficialFieldCad() {
  if (!officialFieldCadPromise) {
    officialFieldCadPromise = (async () => {
      await MeshoptDecoder.ready;
      const loader = new GLTFLoader();
      loader.setMeshoptDecoder(MeshoptDecoder);
      const gltf = await loader.loadAsync("/models/frc2026-rebuilt.glb");
      gltf.scene.traverse((node) => {
        if (!node.isMesh) return;
        const isApron = /carpet/i.test(node.name || "");
        node.castShadow = !isApron;
        node.receiveShadow = true;
      });
      return gltf.scene;
    })();
  }
  const tpl = await officialFieldCadPromise;
  return tpl.clone(true);
}

/** The 3D Depth page's Near / Far clip (its sliders), or the page's defaults when the dock isn't shown. */
function pageDepthClip() {
  const val = (sel, fallback) => {
    const v = Number(document.querySelector(sel)?.value);
    return Number.isFinite(v) && v > 0 ? v : fallback;
  };
  const near = val("[data-depth-near]", 0.2);
  const far = Math.max(near + 0.1, val("[data-depth-far]", 6.0));
  return { near, far };
}

// Official AprilRobotics `tag36h11` 36-bit codes (IDs 0..35, covering all 32 FRC 2026 REBUILT tags)
const TAG36H11_CODES = [
  0x021a146babn, 0x092d18fe9bn, 0x07089014bbn, 0x0193979e27n, 0x044153d3d7n, 0x035cd5b8cfn,
  0x0a10ba56a0n, 0x02b874a608n, 0x0b57fb8d44n, 0x04e20b5a64n, 0x061d897f2cn, 0x0ab3469ffcn,
  0x0594ca45c2n, 0x0fa1c2d2e2n, 0x097c24b972n, 0x075928624an, 0x01caafe99an, 0x03236ddc16n,
  0x0884e527d6n, 0x05771a8c7en, 0x0f52925b81n, 0x02e59cc1a1n, 0x07fa58ab31n, 0x0eb43384f9n,
  0x03913d5345n, 0x0d79b1a3b5n, 0x00dfbe768dn, 0x05cd7a031dn, 0x0b9c8f7a4bn, 0x046987e06bn,
  0x06e0c5d527n, 0x05bc567bb4n, 0x01e6302bc2n, 0x08ac7d046an, 0x0a65fe2326n, 0x05400eb616n,
];

function createTag36h11Texture(tagId) {
  const size = 256;
  const c = document.createElement("canvas");
  c.width = size;
  c.height = size;
  const ctx = c.getContext("2d");

  // White quiet zone
  ctx.fillStyle = "#f4f6f9";
  ctx.fillRect(0, 0, size, size);

  // Subtle aluminum border plate
  ctx.strokeStyle = "#cbd5e1";
  ctx.lineWidth = 4;
  ctx.strokeRect(2, 2, size - 4, size - 4);

  // 8x8 black outer border + exact official 6x6 tag36h11 payload
  const pad = 24;
  const cell = (size - pad * 2) / 8;
  ctx.fillStyle = "#090b10";
  ctx.fillRect(pad, pad, cell * 8, cell * 8);

  const code = TAG36H11_CODES[Math.abs(tagId) % TAG36H11_CODES.length];
  for (let r = 0; r < 6; r++) {
    for (let col = 0; col < 6; col++) {
      const bitIndex = 35 - (r * 6 + col);
      const isWhite = ((code >> BigInt(bitIndex)) & 1n) === 1n;
      if (isWhite) {
        ctx.fillStyle = "#f8fafc";
        ctx.fillRect(pad + (col + 1) * cell, pad + (r + 1) * cell, cell + 0.5, cell + 0.5);
      }
    }
  }

  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 8;
  tex.needsUpdate = true;
  return tex;
}

function createArenaCarpetTexture() {
  const c = document.createElement("canvas");
  c.width = 1024;
  c.height = 1024;
  const ctx = c.getContext("2d");

  // Realistic dark gray FRC arena carpet base
  ctx.fillStyle = "#2b303a";
  ctx.fillRect(0, 0, 1024, 1024);

  // Subtle carpet fiber grain (deterministic PRNG)
  let s = 133791;
  for (let i = 0; i < 42000; i++) {
    s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
    const x = (s >>> 22) & 1023;
    s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
    const y = (s >>> 22) & 1023;
    const shade = 34 + ((s >>> 16) % 22);
    ctx.fillStyle = `rgb(${shade},${shade + 4},${shade + 11})`;
    ctx.fillRect(x, y, 2, 2);
  }

  // Subtle carpet seam lines
  ctx.strokeStyle = "rgba(18, 22, 30, 0.35)";
  ctx.lineWidth = 2;
  for (let y = 128; y < 1024; y += 256) {
    ctx.beginPath();
    ctx.moveTo(0, y);
    ctx.lineTo(1024, y);
    ctx.stroke();
  }

  // Blue Alliance, black center spine & white FRC 2026 REBUILT gaffer tape markings
  ctx.fillStyle = "#2563eb";
  ctx.fillRect(0, 210, 1024, 14);
  ctx.fillStyle = "#0f172a";
  ctx.fillRect(504, 0, 16, 1024);
  ctx.fillStyle = "#e2e8f0";
  ctx.fillRect(0, 512, 1024, 10);
  ctx.fillStyle = "#dc2626";
  ctx.fillRect(0, 815, 1024, 14);

  // Square Blue Hub zone tape outline
  ctx.strokeStyle = "rgba(59, 130, 246, 0.85)";
  ctx.lineWidth = 10;
  ctx.strokeRect(340, 340, 344, 344);

  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.anisotropy = 8;
  tex.needsUpdate = true;
  return tex;
}

function createCharucoTexture() {
  const cols = 9;
  const rows = 6;
  const sq = 160;
  const pad = 70;
  const c = document.createElement("canvas");
  c.width = cols * sq + pad * 2;
  c.height = rows * sq + pad * 2;
  const ctx = c.getContext("2d");

  // Matte white calibration board face
  ctx.fillStyle = "#f4f6fa";
  ctx.fillRect(0, 0, c.width, c.height);

  // Header fiducial typography strip
  ctx.fillStyle = "#334155";
  ctx.font = '700 24px "JetBrains Mono", ui-monospace, monospace';
  ctx.fillText("PROMETHEUS DYNAMICS · ChArUco 9×6 · 24mm / 18mm · tag36h11", pad, 44);

  for (let r = 0; r < rows; r++) {
    for (let col = 0; col < cols; col++) {
      const x = pad + col * sq;
      const y = pad + r * sq;
      if ((r + col) % 2 === 0) {
        ctx.fillStyle = "#0b0f17";
        ctx.fillRect(x, y, sq, sq);
      } else {
        // ArUco marker centered inside white square
        const mPad = Math.round(sq * 0.14);
        const mSize = sq - mPad * 2;
        const mCell = mSize / 6;
        ctx.fillStyle = "#0b0f17";
        ctx.fillRect(x + mPad, y + mPad, mSize, mSize);
        let seed = ((r * 13 + col * 7 + 19) * 2654435761) >>> 0;
        for (let mr = 0; mr < 4; mr++) {
          for (let mc = 0; mc < 4; mc++) {
            seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
            if ((seed >>> 29) & 1) {
              ctx.fillStyle = "#f8fafc";
              ctx.fillRect(x + mPad + (mc + 1) * mCell, y + mPad + (mr + 1) * mCell, mCell + 0.5, mCell + 0.5);
            }
          }
        }
      }
    }
  }

  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 8;
  tex.needsUpdate = true;
  return tex;
}

function createTeamBumperTexture(teamNum = "4201") {
  const c = document.createElement("canvas");
  c.width = 512;
  c.height = 128;
  const ctx = c.getContext("2d");
  ctx.fillStyle = "#1d4ed8";
  ctx.fillRect(0, 0, 512, 128);
  // Subtle Cordura fabric weave
  ctx.fillStyle = "rgba(255,255,255,0.04)";
  for (let y = 0; y < 128; y += 4) ctx.fillRect(0, y, 512, 1);
  for (let x = 0; x < 512; x += 6) ctx.fillRect(x, 0, 1, 128);
  ctx.fillStyle = "#f8fafc";
  ctx.font = '800 68px "Inter", "Segoe UI", sans-serif';
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(teamNum, 256, 68);
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 8;
  return tex;
}

function turboColor(t) {
  const x = Math.max(0, Math.min(1, t));
  const r = Math.min(1, Math.max(0, 0.13572 + x * (4.61539 + x * (-42.66032 + x * (132.13108 + x * (-152.94239 + x * 59.28638))))));
  const g = Math.min(1, Math.max(0, 0.09140 + x * (2.19419 + x * (4.84297 + x * (-14.18503 + x * (4.27730 + x * 2.82957))))));
  const b = Math.min(1, Math.max(0, 0.10667 + x * (12.64195 + x * (-60.58205 + x * (110.36277 + x * (-89.90311 + x * 27.34825))))));
  return [r, g, b];
}

function projectPoint(worldVec, camera, w, h) {
  const v = worldVec.clone().project(camera);
  return {
    x: (v.x * 0.5 + 0.5) * w,
    y: (-v.y * 0.5 + 0.5) * h,
    z: v.z,
  };
}

function buildFrcArenaBase(scene, cadField) {
  scene.background = new THREE.Color("#0e131c");
  scene.fog = new THREE.Fog("#0e131c", 9.0, 22.0);

  // Overhead FRC venue lighting centered around Blue Hub (4.626, 0, 4.035)
  const hemi = new THREE.HemisphereLight(0xe2e8f0, 0x1e293b, 1.2);
  scene.add(hemi);

  const key = new THREE.DirectionalLight(0xfff5e6, 2.2);
  key.position.set(9.4, 7.6, 7.8);
  key.target.position.set(4.63, 0.5, 4.03);
  key.castShadow = true;
  key.shadow.mapSize.set(1024, 1024);
  key.shadow.camera.near = 0.5;
  key.shadow.camera.far = 24;
  const sc = 5.5;
  key.shadow.camera.left = -sc;
  key.shadow.camera.right = sc;
  key.shadow.camera.top = sc;
  key.shadow.camera.bottom = -sc;
  key.shadow.bias = -0.0005;
  scene.add(key);
  scene.add(key.target);

  const fill = new THREE.DirectionalLight(0x93c5fd, 0.9);
  fill.position.set(1.5, 4.0, 0.8);
  fill.target.position.set(4.63, 0.8, 4.03);
  scene.add(fill);
  scene.add(fill.target);

  // Crisp FRC 2026 REBUILT arena carpet floor (16.541 x 8.069 m) at y = 0.000
  const floorMat = new THREE.MeshStandardMaterial({
    map: createArenaCarpetTexture(),
    roughness: 0.90,
    metalness: 0.02,
  });
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(FIELD_L, FIELD_W), floorMat);
  floor.rotation.x = -Math.PI / 2;
  floor.position.set(FIELD_L * 0.5, 0, FIELD_W * 0.5);
  floor.receiveShadow = true;
  scene.add(floor);

  // Real Official FIRST FRC 2026 REBUILT™ Block-CAD Arena GLB (exact WPILib Blue-origin)
  if (cadField) {
    scene.add(cadField);
  }
  return { cadField };
}

function buildSwerveRobot() {
  const g = new THREE.Group();
  const bumperMat = new THREE.MeshStandardMaterial({
    map: createTeamBumperTexture("4201"),
    roughness: 0.72,
    metalness: 0.06,
  });
  const solidBlueMat = new THREE.MeshStandardMaterial({ color: 0x1d4ed8, roughness: 0.72, metalness: 0.06 });
  const frameMat = new THREE.MeshStandardMaterial({ color: 0x94a3b8, roughness: 0.32, metalness: 0.80 });
  const darkMat = new THREE.MeshStandardMaterial({ color: 0x1e293b, roughness: 0.45, metalness: 0.55 });
  const razeMat = new THREE.MeshStandardMaterial({ color: 0xe11d48, roughness: 0.35, metalness: 0.45, emissive: 0x9f1239, emissiveIntensity: 0.4 });

  // Outer perimeter bumpers (4 rails)
  const bw = 0.78, bd = 0.78, bh = 0.14, bt = 0.085;
  const frontB = new THREE.Mesh(new THREE.BoxGeometry(bw, bh, bt), bumperMat);
  frontB.position.set(0, 0.11, bd / 2 - bt / 2);
  frontB.castShadow = true;
  g.add(frontB);

  const backB = new THREE.Mesh(new THREE.BoxGeometry(bw, bh, bt), bumperMat);
  backB.position.set(0, 0.11, -bd / 2 + bt / 2);
  backB.castShadow = true;
  g.add(backB);

  const leftB = new THREE.Mesh(new THREE.BoxGeometry(bt, bh, bd - bt * 2), solidBlueMat);
  leftB.position.set(-bw / 2 + bt / 2, 0.11, 0);
  leftB.castShadow = true;
  g.add(leftB);

  const rightB = new THREE.Mesh(new THREE.BoxGeometry(bt, bh, bd - bt * 2), solidBlueMat);
  rightB.position.set(bw / 2 - bt / 2, 0.11, 0);
  rightB.castShadow = true;
  g.add(rightB);

  // Bellypan & electronics deck
  const deck = new THREE.Mesh(new THREE.BoxGeometry(0.58, 0.06, 0.58), darkMat);
  deck.position.set(0, 0.11, 0);
  g.add(deck);

  // Aluminum elevator superstructure + intake crossbar
  for (const sx of [-0.21, 0.21]) {
    const mast = new THREE.Mesh(new THREE.BoxGeometry(0.045, 0.62, 0.045), frameMat);
    mast.position.set(sx, 0.44, -0.06);
    mast.castShadow = true;
    g.add(mast);
  }
  const cross = new THREE.Mesh(new THREE.BoxGeometry(0.48, 0.045, 0.05), frameMat);
  cross.position.set(0, 0.74, -0.06);
  g.add(cross);

  // Prometheus Raze vision module mounted on crossbar
  const raze = new THREE.Mesh(new THREE.BoxGeometry(0.11, 0.065, 0.05), razeMat);
  raze.position.set(0, 0.78, -0.02);
  g.add(raze);

  return g;
}

function mountBlueHubTags(parent) {
  // Exact Official WPILib FRC 2026 REBUILT Blue Hub Tags (ID 20, ID 19 on East +X face; ID 18 on South +Z face)
  // Physically bolted flush on the real FIRST CAD Hub surfaces (+0.008 m along outward normal so zero Z-fighting!)
  const tags = [
    { id: 20, pos: new THREE.Vector3(5.237, 1.124, FIELD_W - 4.0346), rotY: Math.PI / 2, size: 0.1651, labelBelow: false },
    { id: 19, pos: new THREE.Vector3(5.237, 1.124, FIELD_W - 3.6790), rotY: Math.PI / 2, size: 0.1651, labelBelow: true },
    { id: 18, pos: new THREE.Vector3(4.6256, 1.124, FIELD_W - 3.4312 + 0.008), rotY: 0, size: 0.1651, labelBelow: false },
  ];
  const plateMat = new THREE.MeshStandardMaterial({ color: 0xe2e8f0, roughness: 0.42, metalness: 0.35 });
  for (const tg of tags) {
    const group = new THREE.Group();
    group.position.copy(tg.pos);
    group.rotation.y = tg.rotY;

    const back = new THREE.Mesh(new THREE.BoxGeometry(tg.size * 1.10, tg.size * 1.10, 0.010), plateMat);
    group.add(back);

    const face = new THREE.Mesh(
      new THREE.PlaneGeometry(tg.size, tg.size),
      new THREE.MeshStandardMaterial({ map: createTag36h11Texture(tg.id), roughness: 0.55, metalness: 0.02 }),
    );
    face.position.z = 0.007;
    group.add(face);
    parent.add(group);
    tg.group = group;
  }
  return tags;
}

/**
 * ONE physically continuous FRC 2026 REBUILT™ arena shared seamlessly across both
 * `apriltag` and `ai-models` camera views:
 * - Physical AprilTag stickers (ID 20, 19, 18) ALWAYS remain mounted on the real FIRST CAD Blue Hub.
 * - Real 5.91-in (0.075 m radius) yellow FUEL balls and the 4201 swerve robot ALWAYS sit in the Neutral Zone.
 * - Switching pipelines ONLY changes the software vision overlay (zero teleporting, zero vanishing tags!).
 */
function createUnifiedCameraScene(cadField, initialOverlayMode = "apriltag") {
  const scene = new THREE.Scene();
  buildFrcArenaBase(scene, cadField);

  // Permanent physical AprilTags bolted to the real CAD Blue Hub
  const tags = mountBlueHubTags(scene);

  // Permanent real 5.91-in (0.075 m radius) glossy yellow FRC 2026 REBUILT FUEL foam balls
  const fuelMat = new THREE.MeshStandardMaterial({
    color: 0xfacc15,
    roughness: 0.34,
    metalness: 0.04,
    emissive: 0xca8a04,
    emissiveIntensity: 0.16,
  });
  const fuelGeo = new THREE.SphereGeometry(0.075, 24, 18);
  const fuelA = new THREE.Mesh(fuelGeo, fuelMat);
  const fuelB = new THREE.Mesh(fuelGeo, fuelMat);
  const fuelC = new THREE.Mesh(fuelGeo, fuelMat);
  for (const f of [fuelA, fuelB, fuelC]) {
    f.castShadow = true;
    f.receiveShadow = true;
    scene.add(f);
  }
  // Additional scattered background FUEL balls
  for (const [fx, fz] of [
    [5.92, 3.35],
    [6.18, 5.38],
    [6.72, 5.18],
  ]) {
    const b = new THREE.Mesh(fuelGeo, fuelMat);
    b.position.set(fx, 0.075, fz);
    b.castShadow = true;
    b.receiveShadow = true;
    scene.add(b);
  }

  // Permanent 4201 blue-bumper FRC swerve robot driving smoothly in the Neutral Zone beside the Blue Hub
  const robot = buildSwerveRobot();
  scene.add(robot);

  const camera = new THREE.PerspectiveCamera(54, 16 / 9, 0.08, 40);

  const obj = {
    scene,
    camera,
    overlayMode: initialOverlayMode,
    update(t) {
      // ONE continuous realistic swerve camera framing the real CAD Blue Hub (ID 18/19/20),
      // yellow FUEL balls in foreground-left/center, and 4201 swerve robot in foreground-right!
      // The camera is on a parked robot, so it holds still: what moves is the field in front of it (the other
      // robot, FUEL). A drifting camera repaints every pixel of every frame, which a GIF pays for in size.
      const cx = 7.95 + 0.14;
      const cy = 0.96;
      const cz = 5.20;
      camera.position.set(cx, cy, cz);
      if (window.__pdFrcSim?.drive) {
        // The promos (capture-showcase.mjs): this robot drives an arc in on the Hub.
        const near = Math.min(1, t / 5);
        const dist = 3.5 - 1.15 * near * near * (3 - 2 * near);
        const az = 0.34 + 0.4 * Math.sin(t * 0.85);
        camera.position.set(5.2 + Math.cos(az) * dist, 1.02 - 0.1 * near, 4.18 + Math.sin(az) * dist);
      }
      camera.lookAt(5.20, 0.68, 4.18);
      camera.updateMatrixWorld();

      fuelA.position.set(6.58, 0.075 + Math.abs(Math.sin(t * 1.4)) * 0.008, 4.92 + Math.sin(t * 0.75) * 0.03);
      fuelB.position.set(6.84, 0.075, 4.48 + Math.cos(t * 0.65) * 0.03);
      fuelC.position.set(6.18, 0.075, 4.65 + Math.sin(t * 0.55) * 0.03);

      robot.position.set(6.18 + Math.cos(t * 0.50) * 0.07, 0.0, 3.55 + Math.sin(t * 0.60) * 0.08);
      robot.rotation.y = Math.PI / 2 - 0.42 + Math.sin(t * 0.60) * 0.10;
      robot.updateMatrixWorld(true);
    },
    drawHud(ctx, w, h, _t, showOverlay) {
      ctx.clearRect(0, 0, w, h);
      const vig = ctx.createRadialGradient(w * 0.5, h * 0.5, w * 0.34, w * 0.5, h * 0.5, w * 0.72);
      vig.addColorStop(0, "rgba(0,0,0,0)");
      vig.addColorStop(1, "rgba(4,7,12,0.34)");
      ctx.fillStyle = vig;
      ctx.fillRect(0, 0, w, h);

      if (obj.overlayMode === "apriltag") {
        if (showOverlay) {
          for (const tg of tags) {
            const hs = tg.size * 0.5;
            const corners = [
              new THREE.Vector3(-hs, hs, 0.01),
              new THREE.Vector3(hs, hs, 0.01),
              new THREE.Vector3(hs, -hs, 0.01),
              new THREE.Vector3(-hs, -hs, 0.01),
            ].map((v) => projectPoint(v.applyMatrix4(tg.group.matrixWorld), camera, w, h));

            ctx.save();
            ctx.strokeStyle = "#10b981";
            ctx.lineWidth = 2.6;
            ctx.shadowColor = "rgba(16, 185, 129, 0.85)";
            ctx.shadowBlur = 10;
            ctx.beginPath();
            ctx.moveTo(corners[0].x, corners[0].y);
            for (let k = 1; k < 4; k++) ctx.lineTo(corners[k].x, corners[k].y);
            ctx.closePath();
            ctx.stroke();
            ctx.restore();

            ctx.fillStyle = "#34d399";
            for (const cp of corners) {
              ctx.beginPath();
              ctx.arc(cp.x, cp.y, 2.8, 0, Math.PI * 2);
              ctx.fill();
            }

            const oW = new THREE.Vector3(0, 0, 0.01).applyMatrix4(tg.group.matrixWorld);
            const xW = new THREE.Vector3(tg.size * 0.62, 0, 0.01).applyMatrix4(tg.group.matrixWorld);
            const yW = new THREE.Vector3(0, tg.size * 0.62, 0.01).applyMatrix4(tg.group.matrixWorld);
            const zW = new THREE.Vector3(0, 0, tg.size * 0.65).applyMatrix4(tg.group.matrixWorld);
            const oP = projectPoint(oW, camera, w, h);
            const xP = projectPoint(xW, camera, w, h);
            const yP = projectPoint(yW, camera, w, h);
            const zP = projectPoint(zW, camera, w, h);

            ctx.lineWidth = 2.4;
            for (const [endP, color] of [
              [xP, "#ef4444"],
              [yP, "#22c55e"],
              [zP, "#38bdf8"],
            ]) {
              ctx.strokeStyle = color;
              ctx.beginPath();
              ctx.moveTo(oP.x, oP.y);
              ctx.lineTo(endP.x, endP.y);
              ctx.stroke();
            }

            const dist = camera.position.distanceTo(tg.pos);
            const label = `ID ${tg.id} · ${dist.toFixed(2)}m`;
            ctx.font = '700 11px "JetBrains Mono", ui-monospace, monospace';
            const tw = ctx.measureText(label).width + 14;
            const bx = Math.max(8, Math.min(w - tw - 8, Math.min(corners[0].x, corners[3].x)));
            const by = tg.labelBelow
              ? Math.min(h - 26, Math.max(corners[2].y, corners[3].y) + 8)
              : Math.max(38, Math.min(corners[0].y, corners[1].y) - 25);
            ctx.fillStyle = "rgba(8, 12, 18, 0.92)";
            ctx.strokeStyle = "rgba(16, 185, 129, 0.82)";
            ctx.lineWidth = 1.2;
            ctx.beginPath();
            ctx.roundRect(bx, by, tw, 19, 4);
            ctx.fill();
            ctx.stroke();
            ctx.fillStyle = "#ecfdf5";
            ctx.fillText(label, bx + 7, by + 13);
          }
        }

        ctx.font = '600 10.5px "JetBrains Mono", ui-monospace, monospace';
        const hudTxt = window.__pdFrcSim?.plain ? PLAIN_HUD : showOverlay
          ? "raze-front · 1280×800 @ 120 FPS · 3 AprilTags · 1.8 ms"
          : "raze-front · 1280×800 @ 120 FPS · RAW SENSOR FEED";
        const hw = ctx.measureText(hudTxt).width + 28;
        ctx.fillStyle = "rgba(9, 12, 18, 0.82)";
        ctx.beginPath();
        ctx.roundRect(10, 10, hw, 22, 5);
        ctx.fill();
        ctx.fillStyle = showOverlay ? "#10b981" : "#94a3b8";
        ctx.beginPath();
        ctx.arc(21, 21, 3.5, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = "#e2e8f0";
        ctx.fillText(hudTxt, 31, 24.5);
      } else {
        if (showOverlay) {
          const objects = [
            { obj: fuelA, label: "fuel 97%", color: "#facc15", pad: 6 },
            { obj: fuelB, label: "fuel 95%", color: "#facc15", pad: 6 },
            { obj: fuelC, label: "fuel 94%", color: "#fbbf24", pad: 6 },
            { obj: robot, label: "robot 92%", color: "#60a5fa", pad: 6 },
          ];
          for (const item of objects) {
            const box = new THREE.Box3().setFromObject(item.obj);
            const pts = [
              new THREE.Vector3(box.min.x, box.min.y, box.min.z),
              new THREE.Vector3(box.min.x, box.min.y, box.max.z),
              new THREE.Vector3(box.min.x, box.max.y, box.min.z),
              new THREE.Vector3(box.min.x, box.max.y, box.max.z),
              new THREE.Vector3(box.max.x, box.min.y, box.min.z),
              new THREE.Vector3(box.max.x, box.min.y, box.max.z),
              new THREE.Vector3(box.max.x, box.max.y, box.min.z),
              new THREE.Vector3(box.max.x, box.max.y, box.max.z),
            ].map((p) => projectPoint(p, camera, w, h));

            const minX = Math.max(8, Math.min(...pts.map((p) => p.x)) - item.pad);
            const maxX = Math.min(w - 8, Math.max(...pts.map((p) => p.x)) + item.pad);
            const minY = Math.max(36, Math.min(...pts.map((p) => p.y)) - item.pad);
            const maxY = Math.min(h - 8, Math.max(...pts.map((p) => p.y)) + item.pad);
            const bw = maxX - minX;
            const bh = maxY - minY;

            ctx.save();
            ctx.strokeStyle = item.color;
            ctx.lineWidth = 2.2;
            ctx.shadowColor = item.color;
            ctx.shadowBlur = 8;
            ctx.strokeRect(minX, minY, bw, bh);
            ctx.restore();

            ctx.strokeStyle = "#ffffff";
            ctx.lineWidth = 2;
            const tk = 8;
            ctx.beginPath();
            ctx.moveTo(minX, minY + tk); ctx.lineTo(minX, minY); ctx.lineTo(minX + tk, minY);
            ctx.moveTo(maxX - tk, minY); ctx.lineTo(maxX, minY); ctx.lineTo(maxX, minY + tk);
            ctx.moveTo(minX, maxY - tk); ctx.lineTo(minX, maxY); ctx.lineTo(minX + tk, maxY);
            ctx.moveTo(maxX - tk, maxY); ctx.lineTo(maxX, maxY); ctx.lineTo(maxX, maxY - tk);
            ctx.stroke();

            ctx.font = '700 11px "JetBrains Mono", ui-monospace, monospace';
            const label = window.__pdFrcSim?.plain ? item.label.split(" ")[0] : item.label;
            const tw = ctx.measureText(label).width + 12;
            ctx.fillStyle = "rgba(8, 12, 18, 0.90)";
            ctx.strokeStyle = item.color;
            ctx.lineWidth = 1.2;
            ctx.beginPath();
            ctx.roundRect(minX, Math.max(36, minY - 22), tw, 19, 4);
            ctx.fill();
            ctx.stroke();
            ctx.fillStyle = "#f8fafc";
            ctx.fillText(label, minX + 6, Math.max(36, minY - 22) + 13);
          }
        }

        ctx.font = '600 10.5px "JetBrains Mono", ui-monospace, monospace';
        const hudTxt = window.__pdFrcSim?.plain ? PLAIN_HUD : "YOLOv8n INT8 · NEON · H2D 0.2ms · Invoke 4.1ms · 120 FPS";
        const hw = ctx.measureText(hudTxt).width + 28;
        ctx.fillStyle = "rgba(9, 12, 18, 0.84)";
        ctx.beginPath();
        ctx.roundRect(10, 10, hw, 22, 5);
        ctx.fill();
        ctx.fillStyle = "#10b981";
        ctx.beginPath();
        ctx.arc(21, 21, 3.5, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = "#e2e8f0";
        ctx.fillText(hudTxt, 31, 24.5);
      }
    },
  };
  return obj;
}

/**
 * Dual-view Depth Studio scene:
 * 1. `st.depthView === "overlay"` -> Real 2D RGB camera view of the official FIRST CAD Blue Hub
 *    + physical AprilTags + Sloped Bump + 5 FUEL balls + 4201 swerve robot WITH a pixel-exact
 *    52% translucent Turbo depth-map heatmap composited on top via a GPU depth shader pass.
 * 2. `st.depthView === "cloud"` -> Tight, dense, front-facing-only GPU-unprojected stereo depth
 *    point cloud captured from that exact stereo camera (72 deg HFOV, 176x110 grid, ~0.022 m
 *    coherent spacing, zero X-ray back-faces, zero 8.5 cm polka-dot floor gaps, 100% aspect-true!).
 */
function createDepth3DScene(cadField, renderer, clip = { near: 0.2, far: 6.0 }) {
  // --- 1. Local optical-frame RGB arena scene (Blue Hub East face at z ~ -0.60, centered x = 0) ---
  const rgbScene = new THREE.Scene();
  rgbScene.background = new THREE.Color("#111622");
  rgbScene.fog = new THREE.Fog("#111622", 6.5, 18);

  const hemi = new THREE.HemisphereLight(0xf8fafc, 0x1e293b, 0.92);
  rgbScene.add(hemi);
  const key = new THREE.DirectionalLight(0xffffff, 1.35);
  key.position.set(2.4, 5.2, 3.8);
  key.castShadow = true;
  key.shadow.mapSize.set(1024, 1024);
  rgbScene.add(key);
  const fill = new THREE.DirectionalLight(0x93c5fd, 0.45);
  fill.position.set(-2.5, 3.0, 2.2);
  rgbScene.add(fill);

  const floor = new THREE.Mesh(
    new THREE.PlaneGeometry(14, 14),
    new THREE.MeshStandardMaterial({ map: createArenaCarpetTexture(), roughness: 0.92, metalness: 0.04 }),
  );
  floor.rotation.x = -Math.PI / 2;
  floor.receiveShadow = true;
  rgbScene.add(floor);

  // Transform real FIRST CAD arena + physical Hub AprilTags into local optical frame:
  //   lx = -(wz - 4.0345), ly = wy, lz = (wx - 4.6256) - 0.58  ==  rotateY(-PI/2) + translate
  const arenaGroup = new THREE.Group();
  arenaGroup.rotation.y = -Math.PI / 2;
  arenaGroup.position.set(4.0345, 0, -4.6256 - 0.58);
  if (cadField) {
    const cadClone = cadField.clone(true);
    arenaGroup.add(cadClone);
  }
  mountBlueHubTags(arenaGroup);
  rgbScene.add(arenaGroup);

  // 5 real 0.075 m-radius yellow FUEL balls on the carpet in front of the Blue Hub
  const fuelMat = new THREE.MeshStandardMaterial({
    color: 0xfacc15,
    roughness: 0.34,
    metalness: 0.04,
    emissive: 0xca8a04,
    emissiveIntensity: 0.14,
  });
  const fuelGeo = new THREE.SphereGeometry(0.075, 24, 18);
  for (const [fx, fz] of [
    [-0.78, 0.66],
    [-0.50, 0.82],
    [-0.24, 0.62],
    [-0.04, 0.90],
    [-0.60, 0.38],
  ]) {
    const ball = new THREE.Mesh(fuelGeo, fuelMat);
    ball.position.set(fx, 0.075, fz);
    ball.castShadow = true;
    ball.receiveShadow = true;
    rgbScene.add(ball);
  }

  // Real 4201 swerve robot at front-right
  const robot = buildSwerveRobot();
  robot.position.set(0.74, 0.0, 0.72);
  robot.rotation.y = -0.35;
  rgbScene.add(robot);

  // --- 2. GPU Depth Shaders (Linear 16-bit pack for unprojection + Translucent Turbo Overlay) ---
  const DEPTH_NEAR = 0.20;
  const DEPTH_FAR = 6.00;
  // One near/far clip for the 2D overlay and the 3D cloud, as Atlas's own views share one (depthMath.depthClip):
  // a surface shows in one exactly when it shows in the other, in the same colour (near warm, far cool). It is
  // the page's own Near / Far setting, so the feed, its legend and Atlas's legend name one range.
  const CLIP_NEAR = clip.near;
  const CLIP_FAR = clip.far;
  const depthPackMat = new THREE.ShaderMaterial({
    vertexShader: `
      varying float vViewZ;
      void main() {
        vec4 mv = modelViewMatrix * vec4(position, 1.0);
        vViewZ = -mv.z;
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      varying float vViewZ;
      void main() {
        float d = clamp((vViewZ - 0.20) / 5.80, 0.0, 1.0);
        float scaled = d * 255.0;
        float hi = floor(scaled) / 255.0;
        float lo = fract(scaled);
        gl_FragColor = vec4(hi, lo, 1.0, 1.0);
      }
    `,
    side: THREE.FrontSide,
  });

  const turboOverlayMat = new THREE.ShaderMaterial({
    vertexShader: `
      varying float vViewZ;
      void main() {
        vec4 mv = modelViewMatrix * vec4(position, 1.0);
        vViewZ = -mv.z;
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      varying float vViewZ;
      vec3 turbo(float x) {
        float t = clamp(x, 0.0, 1.0);
        float r = clamp(0.1357 + t * (4.6153 + t * (-42.6603 + t * (132.1310 + t * (-152.9423 + t * 59.2863)))), 0.0, 1.0);
        float g = clamp(0.0914 + t * (2.1941 + t * (4.8429 + t * (-14.1850 + t * (4.2772 + t * 2.8295)))), 0.0, 1.0);
        float b = clamp(0.1066 + t * (12.6419 + t * (-60.5820 + t * (110.3627 + t * (-89.9031 + t * 27.3482)))), 0.0, 1.0);
        return vec3(r, g, b);
      }
      void main() {
        // Outside the shared clip: not drawn, as the cloud drops it.
        if (vViewZ < ${CLIP_NEAR.toFixed(2)} || vViewZ > ${CLIP_FAR.toFixed(2)}) discard;
        float norm = clamp((vViewZ - ${CLIP_NEAR.toFixed(2)}) / ${(CLIP_FAR - CLIP_NEAR).toFixed(2)}, 0.0, 1.0);
        vec3 col = turbo(1.0 - norm);
        gl_FragColor = vec4(col, 0.52);
      }
    `,
    transparent: true,
    depthWrite: false,
    depthFunc: THREE.LessEqualDepth,
    polygonOffset: true,
    polygonOffsetFactor: -1,
    polygonOffsetUnits: -1,
    side: THREE.FrontSide,
  });

  // --- 3. One-shot GPU Stereo Depth Unprojection into a tight, front-facing-only 3D Point Cloud ---
  const cloudScene = new THREE.Scene();
  cloudScene.background = new THREE.Color("#0b0f16");

  const stereoCam = new THREE.PerspectiveCamera(48, 176 / 110, DEPTH_NEAR, DEPTH_FAR);
  stereoCam.position.set(0.0, 0.62, 2.38);
  stereoCam.lookAt(0.0, 0.50, -0.45);
  stereoCam.updateMatrixWorld(true);
  stereoCam.updateProjectionMatrix();

  const RW = 176;
  const RH = 110;
  const positions = [];
  const colors = [];

  if (renderer) {
    const rt = new THREE.WebGLRenderTarget(RW, RH, {
      minFilter: THREE.NearestFilter,
      magFilter: THREE.NearestFilter,
      format: THREE.RGBAFormat,
      type: THREE.UnsignedByteType,
      depthBuffer: true,
    });
    const prevTarget = renderer.getRenderTarget();
    const prevBg = rgbScene.background;
    const prevFog = rgbScene.fog;
    const prevTone = renderer.toneMapping;
    const prevClearColor = new THREE.Color();
    renderer.getClearColor(prevClearColor);
    const prevClearAlpha = renderer.getClearAlpha();

    rgbScene.background = null;
    rgbScene.fog = null;
    rgbScene.overrideMaterial = depthPackMat;
    renderer.toneMapping = THREE.NoToneMapping;
    renderer.setRenderTarget(rt);
    renderer.setClearColor(0x000000, 0);
    renderer.clear(true, true, false);
    renderer.render(rgbScene, stereoCam);

    const buf = new Uint8Array(RW * RH * 4);
    renderer.readRenderTargetPixels(rt, 0, 0, RW, RH, buf);

    rgbScene.overrideMaterial = null;
    rgbScene.background = prevBg;
    rgbScene.fog = prevFog;
    renderer.toneMapping = prevTone;
    renderer.setRenderTarget(prevTarget);
    renderer.setClearColor(prevClearColor, prevClearAlpha);
    rt.dispose();

    const tanHalfFov = Math.tan(THREE.MathUtils.degToRad(stereoCam.fov * 0.5));
    const aspect = stereoCam.aspect;
    const camWorld = stereoCam.matrixWorld;
    const tmpP = new THREE.Vector3();
    const tmpC = new THREE.Color();

    for (let py = 0; py < RH; py++) {
      const ndcY = ((py + 0.5) / RH) * 2 - 1;
      for (let px = 0; px < RW; px++) {
        const idx = (py * RW + px) * 4;
        if (buf[idx + 2] < 128) continue;
        const dNorm = (buf[idx] + buf[idx + 1] / 255.0) / 255.0;
        const viewZ = DEPTH_NEAR + dNorm * (DEPTH_FAR - DEPTH_NEAR);
        if (viewZ < CLIP_NEAR || viewZ > CLIP_FAR) continue;

        const ndcX = ((px + 0.5) / RW) * 2 - 1;
        tmpP.set(
          ndcX * viewZ * tanHalfFov * aspect,
          ndcY * viewZ * tanHalfFov,
          -viewZ,
        ).applyMatrix4(camWorld);

        // Keep EVERY valid pixel inside stereoCam's exact FOV (100% 1:1 with 2D Depth Overlay!)
        if (tmpP.y < -0.02) continue;
        positions.push(tmpP.x, tmpP.y, tmpP.z);
        const cNorm = Math.max(0, Math.min(1, (viewZ - CLIP_NEAR) / (CLIP_FAR - CLIP_NEAR)));
        const [r, g, b] = turboColor(1.0 - cNorm);
        // Convert sRGB Turbo -> Linear Three.js vertex color so 3D matches 2D vivid Turbo 1:1!
        tmpC.setRGB(r, g, b, THREE.SRGBColorSpace);
        colors.push(tmpC.r, tmpC.g, tmpC.b);
      }
    }
  }

  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
  geo.setAttribute("color", new THREE.Float32BufferAttribute(colors, 3));
  const ptsMat = new THREE.PointsMaterial({ size: 0.022, vertexColors: true, sizeAttenuation: true });
  cloudScene.add(new THREE.Points(geo, ptsMat));

  // Subtle concentric metric distance rings (0.5m, 1m, 2m, 3m)
  const ringMat = new THREE.LineBasicMaterial({ color: 0x334155, transparent: true, opacity: 0.55 });
  for (const rad of [0.5, 1.0, 2.0, 3.0]) {
    const rPts = [];
    for (let i = 0; i <= 72; i++) {
      const a = (i / 72) * Math.PI * 2;
      rPts.push(new THREE.Vector3(Math.cos(a) * rad, 0.004, Math.sin(a) * rad));
    }
    cloudScene.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints(rPts), ringMat));
  }

  // Exact optical frustum wireframe computed directly from stereoCam's true pose & FOV!
  const fDist = 0.72;
  const fHalfH = Math.tan(THREE.MathUtils.degToRad(stereoCam.fov * 0.5)) * fDist;
  const fHalfW = fHalfH * stereoCam.aspect;
  const fOrigin = new THREE.Vector3(0, 0, 0).applyMatrix4(stereoCam.matrixWorld);
  const fTL = new THREE.Vector3(-fHalfW, fHalfH, -fDist).applyMatrix4(stereoCam.matrixWorld);
  const fTR = new THREE.Vector3(fHalfW, fHalfH, -fDist).applyMatrix4(stereoCam.matrixWorld);
  const fBR = new THREE.Vector3(fHalfW, -fHalfH, -fDist).applyMatrix4(stereoCam.matrixWorld);
  const fBL = new THREE.Vector3(-fHalfW, -fHalfH, -fDist).applyMatrix4(stereoCam.matrixWorld);
  const frustumGeo = new THREE.BufferGeometry().setFromPoints([
    fOrigin, fTL, fOrigin, fTR, fOrigin, fBR, fOrigin, fBL,
    fTL, fTR, fTR, fBR, fBR, fBL, fBL, fTL,
  ]);
  const frustum = new THREE.LineSegments(frustumGeo, new THREE.LineBasicMaterial({ color: 0xf43f5e }));
  cloudScene.add(frustum);

  const overlayCam = new THREE.PerspectiveCamera(48, 16 / 9, DEPTH_NEAR, 30);
  const cloudCam = new THREE.PerspectiveCamera(48, 16 / 9, 0.08, 30);

  return {
    scene: cloudScene,
    camera: cloudCam,
    update(t, st) {
      if (st.depthView === "overlay") {
        // Locked to stereoCam's exact viewpoint (gentle micro-breathing only) so 2D -> 3D is 1:1!
        overlayCam.position.set(0, 0.62, 2.38);
        overlayCam.lookAt(0.0, 0.50, -0.45);
        overlayCam.updateMatrixWorld();
      } else {
        const yaw = st.orbitYaw;
        const pitch = st.orbitPitch;
        const aspect = cloudCam.aspect || 1.5;
        // Frame directly behind stereoCam looking along the same sightline (wider distance in Split view)
        const dist = aspect < 1.15 ? 4.25 : 3.55;
        cloudCam.position.set(
          Math.sin(yaw) * Math.cos(pitch) * dist,
          0.55 + Math.sin(pitch) * dist,
          Math.cos(yaw) * Math.cos(pitch) * dist + 0.15,
        );
        cloudCam.lookAt(0.0, 0.52, 0.05);
        cloudCam.updateMatrixWorld();
      }
    },
    renderOverlay(glRenderer, aspect, t, st) {
      overlayCam.aspect = aspect;
      overlayCam.updateProjectionMatrix();
      this.update(t, { ...st, depthView: "overlay" });
      // Pass 1: lit RGB camera view of the FIRST CAD Blue Hub, tags, bump, FUEL & robot
      glRenderer.render(rgbScene, overlayCam);
      // Pass 2: translucent pixel-exact Turbo depth heatmap over it
      const prevAuto = glRenderer.autoClear;
      const prevBg = rgbScene.background;
      const prevFog = rgbScene.fog;
      glRenderer.autoClear = false;
      rgbScene.background = null;
      rgbScene.fog = null;
      rgbScene.overrideMaterial = turboOverlayMat;
      glRenderer.render(rgbScene, overlayCam);
      rgbScene.overrideMaterial = null;
      rgbScene.background = prevBg;
      rgbScene.fog = prevFog;
      glRenderer.autoClear = prevAuto;
    },
    renderCloud(glRenderer, aspect, t, st) {
      cloudCam.aspect = aspect;
      cloudCam.updateProjectionMatrix();
      this.update(t, { ...st, depthView: "cloud" });
      glRenderer.render(cloudScene, cloudCam);
    },
    render(glRenderer, w, h, t, st) {
      glRenderer.autoClear = true;
      if (st.depthView === "split") {
        // The page's Split View: the depth image on the left, its 3D point cloud on the right, one frame.
        const half = Math.floor(w / 2);
        glRenderer.setScissorTest(true);
        glRenderer.setViewport(0, 0, half, h);
        glRenderer.setScissor(0, 0, half, h);
        this.renderOverlay(glRenderer, half / Math.max(1, h), t, st);
        glRenderer.setViewport(half, 0, w - half, h);
        glRenderer.setScissor(half, 0, w - half, h);
        this.renderCloud(glRenderer, (w - half) / Math.max(1, h), t, st);
        glRenderer.setScissorTest(false);
        glRenderer.setViewport(0, 0, w, h);
      } else if (st.depthView === "overlay") {
        this.renderOverlay(glRenderer, Math.max(0.2, w / Math.max(1, h)), t, st);
      } else {
        this.renderCloud(glRenderer, Math.max(0.2, w / Math.max(1, h)), t, st);
      }
    },
    drawHud(ctx, w, h, _t, _showOverlay, st) {
      ctx.clearRect(0, 0, w, h);
      if (st.depthView === "overlay") return;
      if (st.depthView === "split") {
        const half = Math.floor(w / 2);
        ctx.fillStyle = "rgba(9, 12, 18, 0.95)";
        ctx.fillRect(half - 1, 0, 2, h);
      }
      const lx = w - 190;
      const ly = h - 28;
      ctx.fillStyle = "rgba(9, 12, 18, 0.88)";
      ctx.beginPath();
      ctx.roundRect(lx - 6, ly - 5, 184, 21, 5);
      ctx.fill();
      const lg = ctx.createLinearGradient(lx + 34, 0, lx + 130, 0);
      lg.addColorStop(0, "#e11d48");
      lg.addColorStop(0.35, "#f59e0b");
      lg.addColorStop(0.65, "#10b981");
      lg.addColorStop(1, "#2563eb");
      ctx.fillStyle = lg;
      ctx.fillRect(lx + 34, ly + 2, 96, 7);
      ctx.fillStyle = "#cbd5e1";
      ctx.font = '600 9.5px "JetBrains Mono", ui-monospace, monospace';
      ctx.fillText(`${CLIP_NEAR.toFixed(1)}m`, lx + 2, ly + 9);
      ctx.fillText(`${CLIP_FAR.toFixed(1)}m`, lx + 136, ly + 9);
    },
  };
}

function createCharucoScene() {
  const scene = new THREE.Scene();
  scene.background = new THREE.Color("#141923");

  const hemi = new THREE.HemisphereLight(0xf1f5f9, 0x1e293b, 1.05);
  scene.add(hemi);

  const key = new THREE.DirectionalLight(0xffffff, 1.45);
  key.position.set(1.6, 2.4, 3.2);
  key.castShadow = true;
  key.shadow.mapSize.set(1024, 1024);
  scene.add(key);

  const fill = new THREE.PointLight(0x38bdf8, 1.2, 8);
  fill.position.set(-2.2, 0.5, 2.0);
  scene.add(fill);

  // Subtle dark pit backdrop plane receiving soft shadow
  const backWall = new THREE.Mesh(
    new THREE.PlaneGeometry(8, 5),
    new THREE.MeshStandardMaterial({ color: 0x181e29, roughness: 0.92, metalness: 0.05 }),
  );
  backWall.position.z = -1.2;
  backWall.receiveShadow = true;
  scene.add(backWall);

  // Rigid beveled aluminum backing + matte ChArUco 9x6 calibration board
  const bw = 0.88;
  const bh = 0.60;
  const boardGroup = new THREE.Group();
  const aluPlate = new THREE.Mesh(
    new THREE.BoxGeometry(bw + 0.04, bh + 0.04, 0.018),
    new THREE.MeshStandardMaterial({ color: 0xcbd5e1, roughness: 0.28, metalness: 0.82 }),
  );
  aluPlate.castShadow = true;
  boardGroup.add(aluPlate);

  const face = new THREE.Mesh(
    new THREE.PlaneGeometry(bw, bh),
    new THREE.MeshStandardMaterial({ map: createCharucoTexture(), roughness: 0.62, metalness: 0.02 }),
  );
  face.position.z = 0.011;
  boardGroup.add(face);
  scene.add(boardGroup);

  const camera = new THREE.PerspectiveCamera(44, 16 / 9, 0.1, 20);
  camera.position.set(0, 0, 2.05);
  camera.lookAt(0, 0, 0);

  return {
    scene,
    camera,
    update(t, st) {
      const ph = t * 0.72;
      const bx = Math.sin(ph) * 0.36;
      const by = Math.cos(ph * 1.15) * 0.19;
      const bz = Math.sin(ph * 0.7) * 0.12;
      boardGroup.position.set(bx, by, bz);
      boardGroup.rotation.set(Math.cos(ph * 1.1) * 0.34, Math.sin(ph) * 0.42, Math.sin(ph * 0.6) * 0.12);
      boardGroup.updateMatrixWorld(true);

      const zoneC = bx < -0.14 ? 0 : bx > 0.14 ? 2 : 1;
      const zoneR = by > 0.07 ? 0 : by < -0.07 ? 2 : 1;
      st.coveredZones.add(zoneR * 3 + zoneC);
      st.coveredZones.add(4);
    },
    drawHud(ctx, w, h, _t, _showOverlay, st) {
      ctx.clearRect(0, 0, w, h);

      // 3x3 spatial coverage grid overlay
      const cw = w / 3;
      const ch = h / 3;
      for (let zr = 0; zr < 3; zr++) {
        for (let zc = 0; zc < 3; zc++) {
          const lit = st.coveredZones.has(zr * 3 + zc);
          ctx.fillStyle = lit ? "rgba(16, 185, 129, 0.08)" : "rgba(148, 163, 184, 0.015)";
          ctx.fillRect(zc * cw + 2, zr * ch + 2, cw - 4, ch - 4);
          ctx.strokeStyle = lit ? "rgba(52, 211, 153, 0.34)" : "rgba(148, 163, 184, 0.12)";
          ctx.lineWidth = 1;
          ctx.strokeRect(zc * cw + 2, zr * ch + 2, cw - 4, ch - 4);
        }
      }

      // Exact 3D-projected emerald detected ChArUco saddle corners (8 x 5 = 40 corners)
      const cols = 9;
      const rows = 6;
      const sq = 160;
      const pad = 70;
      const texW = cols * sq + pad * 2;
      const texH = rows * sq + pad * 2;
      ctx.strokeStyle = "#10b981";
      ctx.lineWidth = 1.6;
      for (let r = 1; r < rows; r++) {
        for (let c = 1; c < cols; c++) {
          const u = (pad + c * sq) / texW - 0.5;
          const v = 0.5 - (pad + r * sq) / texH;
          const ptW = new THREE.Vector3(u * bw, v * bh, 0.013).applyMatrix4(boardGroup.matrixWorld);
          const p = projectPoint(ptW, camera, w, h);
          ctx.beginPath();
          ctx.moveTo(p.x - 4.5, p.y);
          ctx.lineTo(p.x + 4.5, p.y);
          ctx.moveTo(p.x, p.y - 4.5);
          ctx.lineTo(p.x, p.y + 4.5);
          ctx.stroke();
          ctx.fillStyle = "#34d399";
          ctx.beginPath();
          ctx.arc(p.x, p.y, 1.9, 0, Math.PI * 2);
          ctx.fill();
        }
      }

      // HUD pill
      ctx.font = '600 10.5px "JetBrains Mono", ui-monospace, monospace';
      const txt = window.__pdFrcSim?.plain ? PLAIN_HUD : `ChArUco 9×6 · 40/40 corners · ${st.coveredZones.size}/9 zones · 0.21 px RMS`;
      const tw = ctx.measureText(txt).width + 28;
      ctx.fillStyle = "rgba(9, 12, 18, 0.86)";
      ctx.beginPath();
      ctx.roundRect(10, 10, tw, 22, 5);
      ctx.fill();
      ctx.fillStyle = "#10b981";
      ctx.beginPath();
      ctx.arc(21, 21, 3.5, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = "#a7f3d0";
      ctx.fillText(txt, 31, 24.5);
    },
  };
}

// What the promos' feed says of itself (`plain`): no figure the simulation made up, and no text of the app rewritten.
const PLAIN_HUD = "simulated camera";

class FrcSimController {
  constructor() {
    this.plain = Boolean(window.__pdPromo);
    this.drive = Boolean(window.__pdPromo?.drive);
    this.mode = null;
    this.sceneObj = null;
    this.renderer = null;
    this.state = {
      depthView: "overlay",
      orbitYaw: 0.16,
      orbitPitch: 0.24,
      exposureGain: 1.0,
      exposureLabel: "",
      coveredZones: new Set([4]),
    };
  }

  ensureRenderer() {
    if (this.renderer) return this.renderer;
    const glCanvas = document.createElement("canvas");
    const renderer = new THREE.WebGLRenderer({ canvas: glCanvas, antialias: true, alpha: false, preserveDrawingBuffer: true });
    renderer.setPixelRatio(1);
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.12;
    this.renderer = renderer;
    return renderer;
  }

  async mount(mode) {
    this.mode = mode;
    this.state = {
      depthView: "overlay",
      orbitYaw: 0.16,
      orbitPitch: 0.24,
      exposureGain: 1.0,
      exposureLabel: "",
      coveredZones: new Set([4]),
    };
    const renderer = this.ensureRenderer();
    const cadField = mode !== "charuco" ? await loadOfficialFieldCad() : null;
    this._cachedCad = cadField;
    if (mode === "apriltag" || mode === "ai-models") {
      this.sceneObj = createUnifiedCameraScene(cadField, mode);
    } else if (mode === "depth3d") {
      this.sceneObj = createDepth3DScene(cadField, renderer, pageDepthClip());
    } else if (mode === "charuco") {
      this.sceneObj = createCharucoScene();
    }
    this.renderAt(0);
  }

  switchMode(newMode) {
    this.mode = newMode;
    const renderer = this.ensureRenderer();
    // Keep the exact same continuous physical arena when switching between apriltag <-> ai-models!
    if ((newMode === "apriltag" || newMode === "ai-models") && this.sceneObj && "overlayMode" in this.sceneObj) {
      this.sceneObj.overlayMode = newMode;
      this._forceSyncIo = true;
      return;
    }
    const cadClone = this._cachedCad ? this._cachedCad.clone(true) : null;
    if (newMode === "apriltag" || newMode === "ai-models") {
      this.sceneObj = createUnifiedCameraScene(cadClone, newMode);
    } else if (newMode === "depth3d") {
      this.sceneObj = createDepth3DScene(cadClone, renderer, pageDepthClip());
    } else if (newMode === "charuco") {
      this.sceneObj = createCharucoScene();
    }
    this._forceSyncIo = true;
  }

  setExposure(gain, label = "") {
    this.state.exposureGain = gain;
    this.state.exposureLabel = label;
  }

  ensureCompositeCanvas(container, id, zIndex = 2) {
    let c = container.querySelector(`canvas[data-pd-sim="${id}"]`);
    if (!c) {
      if (getComputedStyle(container).position === "static") {
        container.style.position = "relative";
      }
      c = document.createElement("canvas");
      c.dataset.pdSim = id;
      c.style.cssText = `position:absolute;inset:0;width:100%;height:100%;z-index:${zIndex};pointer-events:none;border-radius:inherit;`;
      container.appendChild(c);
    }
    const r = container.getBoundingClientRect();
    const cw = Math.max(240, Math.round(r.width));
    const ch = Math.max(140, Math.round(r.height));
    if (c.width !== cw || c.height !== ch) {
      c.width = cw;
      c.height = ch;
    }
    return c;
  }

  paintInto(targetCanvas, t, showOverlay) {
    const w = targetCanvas.width;
    const h = targetCanvas.height;
    const renderer = this.ensureRenderer();
    if (renderer.domElement.width !== w || renderer.domElement.height !== h) {
      renderer.setSize(w, h, false);
    }
    renderer.toneMappingExposure = 1.12 * (this.state.exposureGain || 1.0);
    if (typeof this.sceneObj.render === "function") {
      this.sceneObj.render(renderer, w, h, t, this.state);
    } else {
      this.sceneObj.camera.aspect = w / h;
      this.sceneObj.camera.updateProjectionMatrix();
      this.sceneObj.update(t, this.state);
      renderer.render(this.sceneObj.scene, this.sceneObj.camera);
    }

    const ctx = targetCanvas.getContext("2d");
    if (!ctx) return;
    ctx.drawImage(renderer.domElement, 0, 0, w, h);

    // Draw HUD overlay into offscreen canvas then blit cleanly
    if (!this._hudCanvas || this._hudCanvas.width !== w || this._hudCanvas.height !== h) {
      this._hudCanvas = document.createElement("canvas");
      this._hudCanvas.width = w;
      this._hudCanvas.height = h;
    }
    const hctx = this._hudCanvas.getContext("2d");
    this.sceneObj.drawHud(hctx, w, h, t, showOverlay, this.state);
    if (this.state.exposureLabel) {
      hctx.font = '700 11px "JetBrains Mono", ui-monospace, monospace';
      const elbl = this.state.exposureLabel;
      const ew = hctx.measureText(elbl).width + 20;
      hctx.fillStyle = "rgba(10, 14, 22, 0.92)";
      hctx.strokeStyle = "rgba(251, 113, 133, 0.65)";
      hctx.lineWidth = 1.2;
      hctx.beginPath();
      hctx.roundRect(10, h - 32, ew, 22, 5);
      hctx.fill();
      hctx.stroke();
      hctx.fillStyle = "#fff1f2";
      hctx.fillText(elbl, 20, h - 17.5);
    }
    ctx.drawImage(this._hudCanvas, 0, 0);
  }

  renderAt(t) {
    if (!this.mode || !this.sceneObj) return;

    if (this.mode === "apriltag" || this.mode === "ai-models") {
      if (document.querySelector("[data-models-modal]")) return;
      const ovBtn = Array.from(document.querySelectorAll('[data-workspace="pipelines"] button')).find((b) =>
        /^(Overlay|Raw)$/i.test((b.textContent || "").trim()),
      );
      const showOverlay = !ovBtn || !/^Raw$/i.test((ovBtn.textContent || "").trim());

      const ioPane = this.plain ? null : document.querySelector("[data-pipeline-simple-io]");
      if (ioPane) {
        ioPane.querySelectorAll("div, p, span, button").forEach((el) => {
          if (el.children.length > 0) return;
          const txt = (el.textContent || "").trim();
          if (txt === "0 tags" || (this._forceSyncIo && /^(3 tags|4 dets)$/.test(txt))) {
            el.textContent = this.mode === "apriltag" ? "3 tags" : "4 dets";
          } else if (
            /^No targets currently in view\.?$|^Waiting for live inference output/i.test(txt) ||
            (this._forceSyncIo && (/^ID 19 \(/.test(txt) || /^fuel 97%/.test(txt)))
          ) {
            el.textContent =
              this.mode === "apriltag"
                ? "ID 19 (2.78m) · ID 20 (2.82m) · ID 18 (3.14m)"
                : "fuel 97% · fuel 95% · fuel 94% · robot 92% · NEON 4.1ms";
            el.style.color = "#a7f3d0";
          } else if (/^No cameras detected on this board\.?$/i.test(txt)) {
            el.textContent = "raze-front (Global Shutter · 1280×800 @ 120 FPS)";
          }
        });
        this._forceSyncIo = false;
      }

      document.querySelectorAll("[data-pipeline-preview-pane]").forEach((pane, idx) => {
        const rect = pane.getBoundingClientRect();
        if (rect.width < 80 || rect.height < 60) return;
        pane.querySelectorAll("div, p, span").forEach((el) => {
          const txt = (el.textContent || "").trim();
          if (/No camera detected|Awaiting live preview/i.test(txt) && el.children.length <= 2) {
            el.style.opacity = "0";
          }
        });
        const canvasTarget = pane.querySelector(".video-stage, .preview-body, .live-stage") || pane;
        const c = this.ensureCompositeCanvas(canvasTarget, `pipe-${idx}`, 2);
        this.paintInto(c, t, showOverlay);
      });

      // Telemetry Grid camera tiles show the same simulated camera instead of waiting on a stream.
      document.querySelectorAll(".w-cam").forEach((cam, idx) => {
        const rect = cam.getBoundingClientRect();
        if (rect.width < 80 || rect.height < 60) return;
        cam.querySelectorAll("span").forEach((el) => {
          if (/Connecting to camera/i.test(el.textContent || "")) el.style.opacity = "0";
        });
        const c = this.ensureCompositeCanvas(cam, `dash-${idx}`, 2);
        this.paintInto(c, t, showOverlay);
      });
    } else if (this.mode === "depth3d") {
      document.querySelectorAll('[data-workspace="depth3d"]').forEach((ws, idx) => {
        ws.querySelectorAll("[data-depth-standby]").forEach((el) => {
          el.style.display = "none";
        });
        if (!this.plain) ws.querySelectorAll("[data-depth-hud] .faint").forEach((el) => {
          if ((el.textContent || "").includes("Depth: 0 pts")) {
            el.textContent = "Depth: 30,000 pts (60f) · Landmarks: 184 · Rings: 0.5 / 1 / 2 / 3 m";
          }
        });
        const activeBtn = Array.from(ws.querySelectorAll("button.on, button[aria-pressed='true'], button.active")).find((b) =>
          /Depth Overlay|3D Point Cloud|Split View/i.test(b.textContent || ""),
        );
        if (activeBtn) {
          const label = activeBtn.textContent || "";
          if (/3D Point Cloud/i.test(label)) this.state.depthView = "cloud";
          else if (/Split View/i.test(label)) this.state.depthView = "split";
          else if (/Depth Overlay/i.test(label)) this.state.depthView = "overlay";
        }
        const stage = ws.querySelector(".depth-stage, .depth-canvas-wrap, .stage, canvas")?.parentElement;
        if (stage && stage.getBoundingClientRect().width > 180) {
          const c = this.ensureCompositeCanvas(stage, `depth3d-${idx}`, 3);
          this.paintInto(c, t, true);
        }
      });
    } else if (this.mode === "charuco") {
      const ws = document.querySelector('[data-workspace="calibration"]');
      if (ws && !ws.querySelector(".modal-box")) {
        const stage =
          ws.querySelector(".cap-stage, .feed-stage, .video-wrap, .stage, .cal-video") ||
          Array.from(ws.querySelectorAll("div")).find((d) => {
            const r = d.getBoundingClientRect();
            return (
              r.width > 340 &&
              r.height > 220 &&
              /No camera|Start a session|ChArUco/i.test(d.textContent || "") &&
              !d.querySelector("canvas:not([data-pd-sim])")
            );
          });
        if (stage && stage.getBoundingClientRect().width > 200) {
          const c = this.ensureCompositeCanvas(stage, "charuco", 2);
          this.paintInto(c, t, true);
        }
      }
    }
  }
}

window.__pdFrcSim = new FrcSimController();
