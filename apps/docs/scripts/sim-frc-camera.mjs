// Real Three.js PBR 3D simulated FRC 2026 vision camera feeds for Prometheus Atlas walkthroughs.
// Bundled by capture-gifs.mjs via `bun build` and injected into Atlas with ZERO external network fetches.
// Driven deterministically via `window.__pdFrcSim.renderAt(simTimeSec)` at locked 30.00 FPS on hardware GPU.

import * as THREE from "../../desktop/node_modules/three/build/three.module.js";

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

  // 8x8 black outer border + 6x6 deterministic tag36h11 data pattern
  const pad = 24;
  const cell = (size - pad * 2) / 8;
  ctx.fillStyle = "#090b10";
  ctx.fillRect(pad, pad, cell * 8, cell * 8);

  let seed = (tagId * 2654435761) >>> 0;
  for (let r = 0; r < 6; r++) {
    for (let col = 0; col < 6; col++) {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      const isWhite = (seed >>> 29) & 1;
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

  // Blue Alliance & white FRC gaffer tape markings
  ctx.fillStyle = "#2563eb";
  ctx.fillRect(0, 210, 1024, 14);
  ctx.fillStyle = "#e2e8f0";
  ctx.fillRect(0, 512, 1024, 10);
  ctx.fillStyle = "#dc2626";
  ctx.fillRect(0, 815, 1024, 14);

  // Subtle hexagonal Reef zone tape outline
  ctx.strokeStyle = "rgba(59, 130, 246, 0.85)";
  ctx.lineWidth = 10;
  ctx.beginPath();
  for (let k = 0; k < 6; k++) {
    const a = (k * Math.PI) / 3 + Math.PI / 6;
    const px = 512 + Math.cos(a) * 190;
    const py = 512 + Math.sin(a) * 190;
    if (k === 0) ctx.moveTo(px, py);
    else ctx.lineTo(px, py);
  }
  ctx.closePath();
  ctx.stroke();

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

function buildFrcArenaBase(scene) {
  scene.background = new THREE.Color("#10141c");
  scene.fog = new THREE.Fog("#10141c", 6.5, 16.0);

  // Overhead studio / FRC venue lighting
  const hemi = new THREE.HemisphereLight(0xdbeafe, 0x1e293b, 0.95);
  scene.add(hemi);

  const key = new THREE.DirectionalLight(0xffffff, 1.55);
  key.position.set(2.8, 5.4, 3.2);
  key.castShadow = true;
  key.shadow.mapSize.set(1024, 1024);
  key.shadow.camera.near = 0.5;
  key.shadow.camera.far = 16;
  const sc = 4.2;
  key.shadow.camera.left = -sc;
  key.shadow.camera.right = sc;
  key.shadow.camera.top = sc;
  key.shadow.camera.bottom = -sc;
  key.shadow.bias = -0.0005;
  scene.add(key);

  const rimBlue = new THREE.PointLight(0x3b82f6, 3.8, 9.0);
  rimBlue.position.set(-2.6, 2.2, -1.8);
  scene.add(rimBlue);

  const rimWarm = new THREE.PointLight(0xf97316, 2.2, 8.5);
  rimWarm.position.set(2.5, 1.8, 1.8);
  scene.add(rimWarm);

  // FRC Arena carpet floor
  const floorMat = new THREE.MeshStandardMaterial({
    map: createArenaCarpetTexture(),
    roughness: 0.88,
    metalness: 0.04,
  });
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(14, 14), floorMat);
  floor.rotation.x = -Math.PI / 2;
  floor.receiveShadow = true;
  scene.add(floor);

  // Distant Alliance Driver Station Wall + polycarbonate bays + steel trusses
  const wallGroup = new THREE.Group();
  const baseWallMat = new THREE.MeshStandardMaterial({ color: 0x1e293b, roughness: 0.52, metalness: 0.35 });
  const polyMat = new THREE.MeshStandardMaterial({
    color: 0x1d4ed8,
    roughness: 0.22,
    metalness: 0.15,
    transparent: true,
    opacity: 0.42,
  });
  const trussMat = new THREE.MeshStandardMaterial({ color: 0x94a3b8, roughness: 0.35, metalness: 0.78 });

  const lowerWall = new THREE.Mesh(new THREE.BoxGeometry(10.5, 0.92, 0.18), baseWallMat);
  lowerWall.position.set(0, 0.46, -4.4);
  lowerWall.receiveShadow = true;
  wallGroup.add(lowerWall);

  const blueStripe = new THREE.Mesh(
    new THREE.BoxGeometry(10.5, 0.12, 0.20),
    new THREE.MeshStandardMaterial({ color: 0x2563eb, roughness: 0.4, metalness: 0.2, emissive: 0x1d4ed8, emissiveIntensity: 0.35 }),
  );
  blueStripe.position.set(0, 0.92, -4.39);
  wallGroup.add(blueStripe);

  const upperPoly = new THREE.Mesh(new THREE.BoxGeometry(10.5, 1.25, 0.08), polyMat);
  upperPoly.position.set(0, 1.58, -4.4);
  wallGroup.add(upperPoly);

  for (let x = -4.2; x <= 4.21; x += 1.68) {
    const post = new THREE.Mesh(new THREE.BoxGeometry(0.11, 2.35, 0.18), trussMat);
    post.position.set(x, 1.18, -4.36);
    wallGroup.add(post);
  }
  const topBeam = new THREE.Mesh(new THREE.BoxGeometry(10.6, 0.14, 0.22), trussMat);
  topBeam.position.set(0, 2.28, -4.36);
  wallGroup.add(topBeam);

  // Subtle overhead venue light panels
  const lightBarMat = new THREE.MeshBasicMaterial({ color: 0xe2e8f0 });
  for (let x = -3.0; x <= 3.0; x += 3.0) {
    const lb = new THREE.Mesh(new THREE.BoxGeometry(1.3, 0.06, 0.22), lightBarMat);
    lb.position.set(x, 3.6, -2.5);
    wallGroup.add(lb);
  }
  scene.add(wallGroup);

  // Realistic Brushed-Steel Hexagonal FRC 2026 Reef Structure
  const reefGroup = new THREE.Group();
  reefGroup.position.set(0, 0, -1.65);
  const steelMat = new THREE.MeshStandardMaterial({ color: 0x64748b, roughness: 0.34, metalness: 0.72 });
  const darkSteelMat = new THREE.MeshStandardMaterial({ color: 0x334155, roughness: 0.42, metalness: 0.65 });
  const reefTrimMat = new THREE.MeshStandardMaterial({ color: 0x2563eb, roughness: 0.45, metalness: 0.25 });
  const coralPipeMat = new THREE.MeshStandardMaterial({ color: 0x94a3b8, roughness: 0.28, metalness: 0.85 });

  // Hexagonal base pedestal
  const hexBase = new THREE.Mesh(new THREE.CylinderGeometry(0.84, 0.90, 0.44, 6), darkSteelMat);
  hexBase.position.y = 0.22;
  hexBase.rotation.y = Math.PI / 6;
  hexBase.castShadow = true;
  hexBase.receiveShadow = true;
  reefGroup.add(hexBase);

  // Alliance accent rim around top of hex base
  const hexRim = new THREE.Mesh(new THREE.CylinderGeometry(0.86, 0.86, 0.07, 6), reefTrimMat);
  hexRim.position.y = 0.45;
  hexRim.rotation.y = Math.PI / 6;
  reefGroup.add(hexRim);

  // Central brushed-steel hexagonal column
  const col = new THREE.Mesh(new THREE.CylinderGeometry(0.30, 0.34, 1.55, 6), steelMat);
  col.position.y = 1.22;
  col.rotation.y = Math.PI / 6;
  col.castShadow = true;
  col.receiveShadow = true;
  reefGroup.add(col);

  // Angled L2/L3/L4 Coral Reef scoring branches
  for (let k = 0; k < 6; k++) {
    const ang = (k * Math.PI) / 3;
    for (const [yH, len, tilt] of [
      [0.86, 0.50, 0.62],
      [1.24, 0.56, 0.55],
      [1.64, 0.54, 0.42],
    ]) {
      const pipe = new THREE.Mesh(new THREE.CylinderGeometry(0.022, 0.024, len, 10), coralPipeMat);
      pipe.position.set(Math.sin(ang) * 0.42, yH, Math.cos(ang) * 0.42);
      pipe.rotation.order = "YXZ";
      pipe.rotation.y = ang;
      pipe.rotation.x = tilt;
      pipe.castShadow = true;
      reefGroup.add(pipe);
    }
  }
  scene.add(reefGroup);

  return { reefGroup };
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

function createAprilTagScene() {
  const scene = new THREE.Scene();
  buildFrcArenaBase(scene);

  const tags = [
    { id: 14, pos: new THREE.Vector3(0.0, 0.30, -0.77), rotY: 0, size: 0.175 },
    { id: 18, pos: new THREE.Vector3(-0.74, 0.30, -1.21), rotY: -Math.PI / 3, size: 0.175 },
    { id: 24, pos: new THREE.Vector3(1.12, 0.58, -4.28), rotY: -0.10, size: 0.24 },
  ];

  const plateMat = new THREE.MeshStandardMaterial({ color: 0xe2e8f0, roughness: 0.42, metalness: 0.35 });
  for (const tg of tags) {
    const group = new THREE.Group();
    group.position.copy(tg.pos);
    group.rotation.y = tg.rotY;

    const back = new THREE.Mesh(new THREE.BoxGeometry(tg.size * 1.12, tg.size * 1.12, 0.012), plateMat);
    group.add(back);

    const face = new THREE.Mesh(
      new THREE.PlaneGeometry(tg.size, tg.size),
      new THREE.MeshStandardMaterial({ map: createTag36h11Texture(tg.id), roughness: 0.55, metalness: 0.02 }),
    );
    face.position.z = 0.008;
    group.add(face);
    scene.add(group);
    tg.group = group;
  }

  const camera = new THREE.PerspectiveCamera(56, 16 / 9, 0.08, 30);

  return {
    scene,
    camera,
    update(t) {
      // Smooth realistic robot swerve motion tracking the FRC Reef
      const cx = Math.sin(t * 0.55) * 0.42 - 0.12;
      const cy = 0.64 + Math.sin(t * 0.85) * 0.035;
      const cz = 1.48 + Math.cos(t * 0.45) * 0.16;
      camera.position.set(cx, cy, cz);
      camera.lookAt(Math.sin(t * 0.35) * 0.12, 0.44, -1.65);
      camera.updateMatrixWorld();
    },
    drawHud(ctx, w, h, t, showOverlay) {
      ctx.clearRect(0, 0, w, h);
      // Subtle realistic camera lens vignette
      const vig = ctx.createRadialGradient(w * 0.5, h * 0.5, w * 0.34, w * 0.5, h * 0.5, w * 0.72);
      vig.addColorStop(0, "rgba(0,0,0,0)");
      vig.addColorStop(1, "rgba(4,7,12,0.34)");
      ctx.fillStyle = vig;
      ctx.fillRect(0, 0, w, h);

      if (showOverlay) {
        for (const tg of tags) {
          const hs = tg.size * 0.5;
          const corners = [
            new THREE.Vector3(-hs, hs, 0.01),
            new THREE.Vector3(hs, hs, 0.01),
            new THREE.Vector3(hs, -hs, 0.01),
            new THREE.Vector3(-hs, -hs, 0.01),
          ].map((v) => projectPoint(v.applyMatrix4(tg.group.matrixWorld), camera, w, h));

          // Crisp glowing emerald AprilTag quad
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

          // Corner sub-pixel reticle dots
          ctx.fillStyle = "#34d399";
          for (const cp of corners) {
            ctx.beginPath();
            ctx.arc(cp.x, cp.y, 2.8, 0, Math.PI * 2);
            ctx.fill();
          }

          // 3D RGB Pose Axes (X=red, Y=green, Z=blue normal)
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

          // Crisp ID + Metric Range Pill
          const dist = camera.position.distanceTo(tg.pos);
          const label = `ID ${tg.id} · ${dist.toFixed(2)}m`;
          ctx.font = '700 11px "JetBrains Mono", ui-monospace, monospace';
          const tw = ctx.measureText(label).width + 14;
          const bx = Math.min(corners[0].x, corners[3].x);
          const by = Math.min(corners[0].y, corners[1].y) - 24;
          ctx.fillStyle = "rgba(8, 12, 18, 0.88)";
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

      // Live camera stream status chip top-left
      ctx.font = '600 10.5px "JetBrains Mono", ui-monospace, monospace';
      const hudTxt = showOverlay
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
    },
  };
}

function createAiModelsScene() {
  const scene = new THREE.Scene();
  buildFrcArenaBase(scene);

  // Glossy translucent teal Algae game piece sphere
  const algaeMat = new THREE.MeshStandardMaterial({
    color: 0x14b8a6,
    roughness: 0.18,
    metalness: 0.12,
    emissive: 0x0f766e,
    emissiveIntensity: 0.22,
  });
  const algae = new THREE.Mesh(new THREE.SphereGeometry(0.20, 32, 24), algaeMat);
  algae.castShadow = true;
  algae.receiveShadow = true;
  scene.add(algae);

  // Matte-orange 3D Coral PVC game piece tube
  const coralMat = new THREE.MeshStandardMaterial({
    color: 0xf97316,
    roughness: 0.34,
    metalness: 0.08,
    emissive: 0xc2410c,
    emissiveIntensity: 0.16,
  });
  const coral = new THREE.Mesh(new THREE.CylinderGeometry(0.068, 0.068, 0.34, 24), coralMat);
  coral.rotation.z = Math.PI / 2;
  coral.castShadow = true;
  coral.receiveShadow = true;
  scene.add(coral);

  // Detailed 3D blue-bumper FRC swerve robot driving smoothly
  const robot = buildSwerveRobot();
  scene.add(robot);

  const camera = new THREE.PerspectiveCamera(54, 16 / 9, 0.08, 30);

  return {
    scene,
    camera,
    update(t) {
      camera.position.set(Math.sin(t * 0.35) * 0.18, 0.86, 1.98);
      camera.lookAt(0.0, 0.34, -0.75);
      camera.updateMatrixWorld();

      algae.position.set(-0.46 + Math.sin(t * 0.9) * 0.06, 0.20 + Math.abs(Math.sin(t * 1.6)) * 0.015, 0.42);
      coral.position.set(0.06 + Math.cos(t * 0.7) * 0.05, 0.07, 0.66);
      coral.rotation.y = 0.25 + Math.sin(t * 0.5) * 0.12;

      robot.position.set(0.60 + Math.sin(t * 0.68) * 0.16, 0.0, -0.14 + Math.cos(t * 0.55) * 0.10);
      robot.rotation.y = -0.40 + Math.sin(t * 0.68) * 0.16;
      robot.updateMatrixWorld(true);
    },
    drawHud(ctx, w, h, t, showOverlay) {
      ctx.clearRect(0, 0, w, h);
      const vig = ctx.createRadialGradient(w * 0.5, h * 0.5, w * 0.34, w * 0.5, h * 0.5, w * 0.72);
      vig.addColorStop(0, "rgba(0,0,0,0)");
      vig.addColorStop(1, "rgba(4,7,12,0.34)");
      ctx.fillStyle = vig;
      ctx.fillRect(0, 0, w, h);

      if (showOverlay) {
        const objects = [
          { obj: algae, label: "algae 94%", color: "#14b8a6", pad: 6 },
          { obj: coral, label: "coral 96%", color: "#fb923c", pad: 6 },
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

          // Crisp corner ticks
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
          const tw = ctx.measureText(item.label).width + 12;
          ctx.fillStyle = "rgba(8, 12, 18, 0.90)";
          ctx.strokeStyle = item.color;
          ctx.lineWidth = 1.2;
          ctx.beginPath();
          ctx.roundRect(minX, Math.max(36, minY - 22), tw, 19, 4);
          ctx.fill();
          ctx.stroke();
          ctx.fillStyle = "#f8fafc";
          ctx.fillText(item.label, minX + 6, Math.max(36, minY - 22) + 13);
        }
      }

      ctx.font = '600 10.5px "JetBrains Mono", ui-monospace, monospace';
      const hudTxt = "YOLOv8n INT8 · NEON · H2D 0.2ms · Invoke 4.1ms · 120 FPS";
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
    },
  };
}

function createDepth3DScene() {
  const scene = new THREE.Scene();
  scene.background = new THREE.Color("#0b0f16");

  // Sample a dense, clean 26,000-point metric Turbo 3D point cloud of the FRC Reef + Swerve Robot + Game Pieces + Floor
  const positions = [];
  const colors = [];
  const addPt = (x, y, z) => {
    positions.push(x, y, z);
    const dist = Math.hypot(x, y - 0.45, z - 2.4);
    const norm = (dist - 0.65) / 4.2;
    const [r, g, b] = turboColor(1.0 - norm);
    colors.push(r, g, b);
  };

  // Floor carpet grid
  for (let x = -2.4; x <= 2.4; x += 0.085) {
    for (let z = -2.2; z <= 1.9; z += 0.085) {
      addPt(x, 0.0, z);
    }
  }
  // Hexagonal Reef pedestal + central column + scoring branches
  for (let a = 0; a < Math.PI * 2; a += 0.055) {
    for (let y = 0.04; y <= 0.46; y += 0.032) {
      addPt(Math.cos(a) * 0.78, y, -0.55 + Math.sin(a) * 0.78);
    }
    for (let y = 0.46; y <= 1.72; y += 0.032) {
      addPt(Math.cos(a) * 0.28, y, -0.55 + Math.sin(a) * 0.28);
    }
  }
  for (let k = 0; k < 6; k++) {
    const ang = (k * Math.PI) / 3;
    for (const yH of [0.85, 1.24, 1.62]) {
      for (let d = 0.28; d <= 0.68; d += 0.025) {
        addPt(Math.cos(ang) * d, yH + (d - 0.28) * 0.35, -0.55 + Math.sin(ang) * d);
      }
    }
  }
  // Swerve robot bumper box + elevator frame at front-right
  for (let x = 0.32; x <= 1.12; x += 0.036) {
    for (let y = 0.04; y <= 0.22; y += 0.034) {
      addPt(x, y, 0.52);
      addPt(x, y, 1.28);
    }
  }
  for (let z = 0.52; z <= 1.28; z += 0.036) {
    for (let y = 0.04; y <= 0.22; y += 0.034) {
      addPt(0.32, y, z);
      addPt(1.12, y, z);
    }
  }
  for (const sx of [0.54, 0.90]) {
    for (let y = 0.22; y <= 0.86; y += 0.032) {
      addPt(sx, y, 0.86);
      addPt(sx + 0.03, y, 0.86);
    }
  }
  // Algae sphere at front-left
  for (let lat = -Math.PI / 2; lat <= Math.PI / 2; lat += 0.14) {
    for (let lon = 0; lon < Math.PI * 2; lon += 0.16) {
      const r = 0.21;
      addPt(-0.82 + Math.cos(lat) * Math.cos(lon) * r, 0.21 + Math.sin(lat) * r, 0.72 + Math.cos(lat) * Math.sin(lon) * r);
    }
  }
  // Coral tube at center-front
  for (let x = -0.18; x <= 0.18; x += 0.025) {
    for (let a = 0; a < Math.PI * 2; a += 0.35) {
      addPt(x, 0.08 + Math.sin(a) * 0.075, 1.04 + Math.cos(a) * 0.075);
    }
  }

  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
  geo.setAttribute("color", new THREE.Float32BufferAttribute(colors, 3));
  const ptsMat = new THREE.PointsMaterial({ size: 0.032, vertexColors: true, sizeAttenuation: true });
  const cloud = new THREE.Points(geo, ptsMat);
  scene.add(cloud);

  // Subtle concentric metric distance rings (0.5m, 1m, 2m, 3m)
  const ringMat = new THREE.LineBasicMaterial({ color: 0x334155, transparent: true, opacity: 0.55 });
  for (const rad of [0.5, 1.0, 2.0, 3.0]) {
    const rPts = [];
    for (let i = 0; i <= 72; i++) {
      const a = (i / 72) * Math.PI * 2;
      rPts.push(new THREE.Vector3(Math.cos(a) * rad, 0.005, Math.sin(a) * rad));
    }
    scene.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints(rPts), ringMat));
  }

  // Camera optical frustum wireframe
  const frustumGeo = new THREE.BufferGeometry().setFromPoints([
    new THREE.Vector3(0, 0.55, 2.15), new THREE.Vector3(-0.42, 0.85, 1.35),
    new THREE.Vector3(0, 0.55, 2.15), new THREE.Vector3(0.42, 0.85, 1.35),
    new THREE.Vector3(0, 0.55, 2.15), new THREE.Vector3(-0.42, 0.25, 1.35),
    new THREE.Vector3(0, 0.55, 2.15), new THREE.Vector3(0.42, 0.25, 1.35),
    new THREE.Vector3(-0.42, 0.85, 1.35), new THREE.Vector3(0.42, 0.85, 1.35),
    new THREE.Vector3(0.42, 0.85, 1.35), new THREE.Vector3(0.42, 0.25, 1.35),
    new THREE.Vector3(0.42, 0.25, 1.35), new THREE.Vector3(-0.42, 0.25, 1.35),
    new THREE.Vector3(-0.42, 0.25, 1.35), new THREE.Vector3(-0.42, 0.85, 1.35),
  ]);
  const frustum = new THREE.LineSegments(frustumGeo, new THREE.LineBasicMaterial({ color: 0xf43f5e }));
  scene.add(frustum);

  const camera = new THREE.PerspectiveCamera(50, 16 / 9, 0.08, 30);

  return {
    scene,
    camera,
    update(t, st) {
      if (st.depthView === "overlay") {
        frustum.visible = false;
        ptsMat.size = 0.044;
        camera.position.set(Math.sin(t * 0.45) * 0.14, 0.72, 2.38);
        camera.lookAt(0, 0.44, -0.45);
      } else {
        frustum.visible = true;
        ptsMat.size = 0.036;
        const yaw = st.orbitYaw + Math.sin(t * 0.65) * 0.035;
        const pitch = st.orbitPitch + Math.cos(t * 0.5) * 0.012;
        const dist = 3.55;
        camera.position.set(
          Math.sin(yaw) * Math.cos(pitch) * dist,
          0.35 + Math.sin(pitch) * dist,
          Math.cos(yaw) * Math.cos(pitch) * dist + 0.15,
        );
        camera.lookAt(0, 0.36, 0.12);
      }
      camera.updateMatrixWorld();
    },
    drawHud(ctx, w, h, _t, _showOverlay, st) {
      ctx.clearRect(0, 0, w, h);
      // Legend bar bottom-right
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
      ctx.fillText("0.2m", lx + 2, ly + 9);
      ctx.fillText("6.0m", lx + 136, ly + 9);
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
      const txt = `ChArUco 9×6 · 40/40 corners · ${st.coveredZones.size}/9 zones · 0.21 px RMS`;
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

class FrcSimController {
  constructor() {
    this.mode = null;
    this.sceneObj = null;
    this.renderer = null;
    this.state = {
      depthView: "overlay",
      orbitYaw: 0.42,
      orbitPitch: 0.36,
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

  mount(mode) {
    this.mode = mode;
    this.state = {
      depthView: "overlay",
      orbitYaw: 0.42,
      orbitPitch: 0.36,
      coveredZones: new Set([4]),
    };
    this.ensureRenderer();
    if (mode === "apriltag") this.sceneObj = createAprilTagScene();
    else if (mode === "ai-models") this.sceneObj = createAiModelsScene();
    else if (mode === "depth3d") this.sceneObj = createDepth3DScene();
    else if (mode === "charuco") this.sceneObj = createCharucoScene();
    this.renderAt(0);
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
    this.sceneObj.camera.aspect = w / h;
    this.sceneObj.camera.updateProjectionMatrix();
    this.sceneObj.update(t, this.state);
    renderer.render(this.sceneObj.scene, this.sceneObj.camera);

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

      const ioPane = document.querySelector("[data-pipeline-simple-io]");
      if (ioPane) {
        ioPane.querySelectorAll("div, p, span, button").forEach((el) => {
          if (el.children.length > 0) return;
          const txt = (el.textContent || "").trim();
          if (txt === "0 tags") {
            el.textContent = this.mode === "apriltag" ? "3 tags" : "3 dets";
          } else if (/^No targets currently in view\.?$|^Waiting for live inference output/i.test(txt)) {
            el.textContent =
              this.mode === "apriltag"
                ? "ID 14 (2.14m) · ID 18 (2.68m) · ID 24 (5.42m)"
                : "coral 96% · algae 94% · robot 92% · NEON 4.1ms";
            el.style.color = "#a7f3d0";
          } else if (/^No cameras detected on this board\.?$/i.test(txt)) {
            el.textContent = "raze-front (Global Shutter · 1280×800 @ 120 FPS)";
          }
        });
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
    } else if (this.mode === "depth3d") {
      document.querySelectorAll('[data-workspace="depth3d"]').forEach((ws, idx) => {
        ws.querySelectorAll("[data-depth-standby]").forEach((el) => {
          el.style.display = "none";
        });
        ws.querySelectorAll("[data-depth-hud] .faint").forEach((el) => {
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
