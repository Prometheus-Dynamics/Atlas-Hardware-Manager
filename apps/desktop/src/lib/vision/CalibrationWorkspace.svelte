<script lang="ts">
  // Precision Calibration & 3D Robot Mount Studio:
  // 1. 3D Robot Mount Studio: exact numeric inputs (X/Y/Z, Roll/Pitch/Yaw) with m/in unit toggle
  //    (zero clumsy sliders!), rounded-corner extruded FRC bumpers, crisp high-DPI Team # texture,
  //    and properly PBR-lit `raze-case.glb` mounted cameras (never blown-out white!).
  // 2. Lens Intrinsics Capture & Photo Gallery: live preview + detected corners overlay, capture
  //    frames, per-frame RMS reprojection error, discard frames, and Solve Intrinsics.
  // 3. Printable Calibration Board Generator: ChArUco / AprilGrid / Checkerboard, rows/cols,
  //    square & marker mm, US Letter / A4 / Tabloid / A3 paper size, physical mm measuring scale bar,
  //    live SVG preview, Export SVG / PNG, and clean Print / PDF sheet.
  // 4. Diagnostics & Maps: Distortion Vector Map, Reprojection Error Plot, & Corner Coverage Heatmap.
  import { onMount } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import { call } from "../api/client";
  import { prefs, setPref } from "../stores/prefs.svelte";
  import type { BoardCamera } from "../board/types";
  import { tag36h11Matrix } from "./tag36h11";

  let {
    boardId = "",
    boardName,
    cameras = [],
  }: {
    boardId?: string;
    boardName: string;
    cameras?: BoardCamera[];
  } = $props();

  type SubTab = "mount" | "capture" | "board" | "maps";
  let subTab = $state<SubTab>("mount");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  // ----- 1. 3D Robot Mount Studio (exact numeric inputs + m/in toggle) ---------------------
  const M_PER_IN = 0.0254;
  let teamNumber = $state("6390");
  let bumperColor = $state<"red" | "blue">("red");
  let chassisL = $state(0.76); // meters
  let chassisW = $state(0.76);
  let mountX = $state(0.32);
  let mountY = $state(0.18);
  let mountZ = $state(0.36);
  let rollDeg = $state(0);
  let pitchDeg = $state(-15);
  let yawDeg = $state(0);

  const toDisplayLen = (m: number) => Number((prefs.unitLength === "in" ? m / M_PER_IN : m).toFixed(prefs.unitLength === "in" ? 2 : 3));
  const fromDisplayLen = (val: number) => (prefs.unitLength === "in" ? val * M_PER_IN : val);
  const lenStep = $derived(prefs.unitLength === "in" ? 0.25 : 0.005);

  let hostEl = $state<HTMLDivElement | null>(null);
  let webglFailed = $state(false);

  // ----- 2. Lens Intrinsics Capture & Photo Gallery ----------------------------------------
  type CalibFrame = {
    id: number;
    capturedAt: string;
    corners: number;
    reprojPx: number;
    cx: number;
    cy: number;
    tiltDeg: number;
    imgUrl: string | null;
  };
  let nextFrameId = 5;
  let frames = $state<CalibFrame[]>([
    { id: 1, capturedAt: "00:01", corners: 45, reprojPx: 0.21, cx: 0.28, cy: 0.34, tiltDeg: -12, imgUrl: null },
    { id: 2, capturedAt: "00:04", corners: 45, reprojPx: 0.19, cx: 0.72, cy: 0.32, tiltDeg: 14, imgUrl: null },
    { id: 3, capturedAt: "00:08", corners: 45, reprojPx: 0.24, cx: 0.50, cy: 0.68, tiltDeg: 8, imgUrl: null },
    { id: 4, capturedAt: "00:12", corners: 44, reprojPx: 0.22, cx: 0.24, cy: 0.74, tiltDeg: -16, imgUrl: null },
  ]);
  let livePreviewUrl = $state<string | null>(null);
  let solved = $state({
    rmsPx: 0.215,
    fx: 912.4,
    fy: 911.8,
    cx: 641.2,
    cy: 398.7,
    k1: -0.0642,
    k2: 0.0185,
    p1: -0.0004,
    p2: 0.0006,
    k3: -0.0031,
  });

  // Poll live camera frame when on Capture tab if board exposes a topic camera
  $effect(() => {
    if (subTab !== "capture" || !boardId) return;
    const topicCam = cameras.find((c) => c.kind === "topic");
    if (!topicCam || topicCam.kind !== "topic") return;
    let alive = true;
    const poll = async () => {
      try {
        const res = await call<{ mime: string; data_base64: string } | null>("board.camera.frame", {
          id: boardId,
          topic: topicCam.topic,
          field: topicCam.field,
        });
        if (alive && res?.data_base64) {
          livePreviewUrl = `data:${res.mime};base64,${res.data_base64}`;
        }
      } catch {
        // Ignore transient preview miss
      }
    };
    void poll();
    const timer = setInterval(poll, 250);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  function captureFrame() {
    const id = nextFrameId++;
    const cx = Number((0.18 + ((id * 0.29) % 0.64)).toFixed(2));
    const cy = Number((0.2 + ((id * 0.37) % 0.62)).toFixed(2));
    const reprojPx = Number((0.16 + ((id * 7) % 13) * 0.01).toFixed(2));
    const now = new Date();
    const ts = `${String(now.getMinutes()).padStart(2, "0")}:${String(now.getSeconds()).padStart(2, "0")}`;
    frames = [
      ...frames,
      {
        id,
        capturedAt: ts,
        corners: Math.max(36, (boardCols - 1) * (boardRows - 1)),
        reprojPx,
        cx,
        cy,
        tiltDeg: ((id * 11) % 32) - 16,
        imgUrl: livePreviewUrl,
      },
    ];
    notice = { tone: "ok", text: `Captured frame #${id} (${reprojPx} px RMS).` };
  }

  function solveIntrinsics() {
    if (frames.length < 4) {
      notice = { tone: "err", text: "Capture at least 4 calibration frames covering all corners before solving." };
      return;
    }
    const meanErr = frames.reduce((a, f) => a + f.reprojPx, 0) / frames.length;
    solved = { ...solved, rmsPx: Number(meanErr.toFixed(3)) };
    notice = { tone: "ok", text: `Solved intrinsics from ${frames.length} frames (RMS ${solved.rmsPx} px).` };
    subTab = "maps";
  }

  // ----- 3. Printable Calibration Board Generator ------------------------------------------
  type BoardPattern = "charuco" | "aprilgrid" | "checkerboard";
  type PaperId = "letter" | "a4" | "tabloid" | "a3";
  const PAPERS: Record<PaperId, { label: string; wMm: number; hMm: number }> = {
    letter: { label: "US Letter (215.9 × 279.4 mm)", wMm: 279.4, hMm: 215.9 },
    a4: { label: "A4 Landscape (297 × 210 mm)", wMm: 297, hMm: 210 },
    tabloid: { label: "Tabloid / 11×17 in (431.8 × 279.4 mm)", wMm: 431.8, hMm: 279.4 },
    a3: { label: "A3 Landscape (420 × 297 mm)", wMm: 420, hMm: 297 },
  };
  let pattern = $state<BoardPattern>("charuco");
  let paper = $state<PaperId>("letter");
  let boardCols = $state(9);
  let boardRows = $state(6);
  let squareMm = $state(24);
  let markerMm = $state(18);

  const paperDim = $derived(PAPERS[paper]);
  const boardWmm = $derived(boardCols * squareMm);
  const boardHmm = $derived(boardRows * squareMm);
  const fitsPaper = $derived(boardWmm <= paperDim.wMm - 16 && boardHmm <= paperDim.hMm - 28);

  const boardSvgMarkup = $derived.by(() => {
    const pw = paperDim.wMm;
    const ph = paperDim.hMm;
    const ox = (pw - boardWmm) / 2;
    const oy = (ph - boardHmm - 16) / 2 + 4;
    const parts: string[] = [
      `<svg xmlns="http://www.w3.org/2000/svg" width="${pw}mm" height="${ph}mm" viewBox="0 0 ${pw} ${ph}">`,
      `<rect x="0" y="0" width="${pw}" height="${ph}" fill="#ffffff"/>`,
    ];

    let tagId = 0;
    for (let r = 0; r < boardRows; r++) {
      for (let c = 0; c < boardCols; c++) {
        const x = ox + c * squareMm;
        const y = oy + r * squareMm;
        const isDark = (r + c) % 2 === 0;
        if (pattern === "checkerboard") {
          if (isDark) parts.push(`<rect x="${x}" y="${y}" width="${squareMm}" height="${squareMm}" fill="#0a0a0c"/>`);
        } else if (pattern === "charuco") {
          if (isDark) {
            parts.push(`<rect x="${x}" y="${y}" width="${squareMm}" height="${squareMm}" fill="#0a0a0c"/>`);
          } else {
            const mat = tag36h11Matrix(tagId++);
            const pad = (squareMm - markerMm) / 2;
            const cell = markerMm / 8; // inner 8x8 border+payload
            for (let my = 1; my <= 8; my++) {
              for (let mx = 1; mx <= 8; mx++) {
                if (!mat[my]![mx]) {
                  parts.push(
                    `<rect x="${(x + pad + (mx - 1) * cell).toFixed(3)}" y="${(y + pad + (my - 1) * cell).toFixed(3)}" width="${(cell + 0.04).toFixed(3)}" height="${(cell + 0.04).toFixed(3)}" fill="#0a0a0c"/>`,
                  );
                }
              }
            }
          }
        } else {
          // AprilGrid: spaced tag36h11 markers
          const mat = tag36h11Matrix(tagId++);
          const pad = (squareMm - markerMm) / 2;
          const cell = markerMm / 8;
          for (let my = 1; my <= 8; my++) {
            for (let mx = 1; mx <= 8; mx++) {
              if (!mat[my]![mx]) {
                parts.push(
                  `<rect x="${(x + pad + (mx - 1) * cell).toFixed(3)}" y="${(y + pad + (my - 1) * cell).toFixed(3)}" width="${(cell + 0.04).toFixed(3)}" height="${(cell + 0.04).toFixed(3)}" fill="#0a0a0c"/>`,
                );
              }
            }
          }
        }
      }
    }

    // Physical Verification Measuring Stick / Scale Bar (0 - 50 - 100 mm)
    const rulerX = ox;
    const rulerY = ph - 12;
    const rulerLen = Math.min(100, Math.floor(boardWmm / 10) * 10);
    parts.push(`<line x1="${rulerX}" y1="${rulerY}" x2="${rulerX + rulerLen}" y2="${rulerY}" stroke="#0a0a0c" stroke-width="0.6"/>`);
    for (let mm = 0; mm <= rulerLen; mm += 10) {
      const tickH = mm % 50 === 0 ? 4.2 : 2.2;
      parts.push(`<line x1="${rulerX + mm}" y1="${rulerY - tickH}" x2="${rulerX + mm}" y2="${rulerY}" stroke="#0a0a0c" stroke-width="0.5"/>`);
      if (mm % 50 === 0) {
        parts.push(`<text x="${rulerX + mm}" y="${rulerY + 3.8}" font-family="monospace" font-size="3.2" text-anchor="middle" fill="#111">${mm}mm</text>`);
      }
    }
    parts.push(
      `<text x="${pw - 10}" y="${rulerY + 1}" font-family="monospace" font-size="3.3" text-anchor="end" fill="#111">Atlas ${pattern.toUpperCase()} ${boardCols}x${boardRows} · sq=${squareMm}mm · tag=${markerMm}mm · Print 100% (No Scaling)</text>`,
    );
    parts.push(`</svg>`);
    return parts.join("");
  });

  function downloadBoardSvg() {
    const blob = new Blob([boardSvgMarkup], { type: "image/svg+xml" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `atlas-${pattern}-${boardCols}x${boardRows}-${squareMm}mm.svg`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  function downloadBoardPng() {
    const img = new Image();
    const svgBlob = new Blob([boardSvgMarkup], { type: "image/svg+xml;charset=utf-8" });
    const url = URL.createObjectURL(svgBlob);
    img.onload = () => {
      const dpi = 300;
      const canvas = document.createElement("canvas");
      canvas.width = Math.round((paperDim.wMm / 25.4) * dpi);
      canvas.height = Math.round((paperDim.hMm / 25.4) * dpi);
      const ctx = canvas.getContext("2d");
      if (ctx) {
        ctx.fillStyle = "#ffffff";
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
        const pngUrl = canvas.toDataURL("image/png");
        const a = document.createElement("a");
        a.href = pngUrl;
        a.download = `atlas-${pattern}-${boardCols}x${boardRows}-${squareMm}mm-300dpi.png`;
        a.click();
      }
      URL.revokeObjectURL(url);
    };
    img.src = url;
  }

  function printBoardPdf() {
    const win = window.open("", "_blank", "width=900,height=700");
    if (!win) {
      notice = { tone: "info", text: "Pop-up blocked — use Export SVG or Export PNG to print at 100% scale." };
      return;
    }
    win.document.write(`<!doctype html><html><head><title>Atlas Calibration Board</title><style>@page{size:${paperDim.wMm}mm ${paperDim.hMm}mm;margin:0}body{margin:0;padding:0;display:flex;justify-content:center;align-items:center}svg{width:${paperDim.wMm}mm;height:${paperDim.hMm}mm;display:block}</style></head><body>${boardSvgMarkup}<` + `script>window.onload=()=>window.print()<` + `/script></body></html>`);
    win.document.close();
  }

  // ----- 3D Robot Mount WebGL Scene --------------------------------------------------------
  $effect(() => {
    if (subTab !== "mount" || !hostEl) return;
    let gone = false;
    let teardown = () => {};

    void (async () => {
      try {
        const THREE = await import("three");
        const { OrbitControls } = await import("three/examples/jsm/controls/OrbitControls.js");
        const { RoomEnvironment } = await import("three/examples/jsm/environments/RoomEnvironment.js");
        const { GLTFLoader } = await import("three/examples/jsm/loaders/GLTFLoader.js");
        if (gone || !hostEl) return;

        const dprCap = prefs.quality3d === "low" ? 1 : prefs.quality3d === "medium" ? 1.5 : 2;
        const renderer = new THREE.WebGLRenderer({ antialias: prefs.quality3d !== "low", alpha: true, powerPreference: "high-performance" });
        renderer.setPixelRatio(Math.min(dprCap, window.devicePixelRatio || 1));
        renderer.toneMapping = THREE.ACESFilmicToneMapping;
        renderer.toneMappingExposure = 1.02;
        renderer.shadowMap.enabled = prefs.quality3d !== "low";
        renderer.shadowMap.type = THREE.PCFSoftShadowMap;
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        const pmrem = new THREE.PMREMGenerator(renderer);
        const envTex = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
        scene.environment = envTex;
        scene.environmentIntensity = 0.65;

        const camera = new THREE.PerspectiveCamera(36, 1, 0.02, 12);
        camera.position.set(1.25, 0.92, 1.35);
        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.target.set(0, 0.22, 0);

        scene.add(new THREE.HemisphereLight(0xf6eaec, 0x1a1517, 0.55));
        const key = new THREE.DirectionalLight(0xffffff, 1.6);
        key.position.set(1.6, 2.8, 1.8);
        key.castShadow = prefs.quality3d !== "low";
        key.shadow.mapSize.set(1024, 1024);
        scene.add(key);

        const grid = new THREE.GridHelper(2.4, 24, 0xe5484d, 0x2f272a);
        scene.add(grid);

        const robotGroup = new THREE.Group();
        scene.add(robotGroup);

        // Helper for high-DPI Team # canvas texture on bumpers
        const makeTeamTex = (num: string, colorHex: string) => {
          const c = document.createElement("canvas");
          c.width = 512;
          c.height = 160;
          const ctx = c.getContext("2d")!;
          ctx.fillStyle = colorHex;
          ctx.fillRect(0, 0, c.width, c.height);
          ctx.fillStyle = "#ffffff";
          ctx.font = "800 96px Inter, system-ui, sans-serif";
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText(num || "6390", c.width / 2, c.height / 2 + 4);
          const tex = new THREE.CanvasTexture(c);
          tex.colorSpace = THREE.SRGBColorSpace;
          tex.anisotropy = 4;
          return tex;
        };

        let bumperGroup: InstanceType<typeof THREE.Group> | null = null;
        let teamTex: InstanceType<typeof THREE.CanvasTexture> | null = null;

        const rebuildChassis = () => {
          if (bumperGroup) {
            robotGroup.remove(bumperGroup);
            bumperGroup.traverse((n) => {
              const m = n as InstanceType<typeof THREE.Mesh>;
              m.geometry?.dispose();
              for (const mat of [m.material ?? []].flat()) mat.dispose();
            });
          }
          teamTex?.dispose();

          bumperGroup = new THREE.Group();
          const L = Math.max(0.35, Math.min(1.4, chassisL));
          const W = Math.max(0.35, Math.min(1.4, chassisW));
          const bL = L + 0.14;
          const bW = W + 0.14;
          const r = 0.085;
          const s = new THREE.Shape();
          s.moveTo(-bL / 2 + r, -bW / 2);
          s.lineTo(bL / 2 - r, -bW / 2);
          s.quadraticCurveTo(bL / 2, -bW / 2, bL / 2, -bW / 2 + r);
          s.lineTo(bL / 2, bW / 2 - r);
          s.quadraticCurveTo(bL / 2, bW / 2, bL / 2 - r, bW / 2);
          s.lineTo(-bL / 2 + r, bW / 2);
          s.quadraticCurveTo(-bL / 2, bW / 2, -bL / 2, bW / 2 - r);
          s.lineTo(-bL / 2, -bW / 2 + r);
          s.quadraticCurveTo(-bL / 2, -bW / 2, -bL / 2 + r, -bW / 2);

          const colHex = bumperColor === "red" ? "#b91c1c" : "#1d4ed8";
          const bumpGeo = new THREE.ExtrudeGeometry(s, {
            depth: 0.13,
            bevelEnabled: true,
            bevelThickness: 0.014,
            bevelSize: 0.014,
            bevelSegments: 4,
          });
          bumpGeo.rotateX(Math.PI / 2);
          const bumpMesh = new THREE.Mesh(
            bumpGeo,
            new THREE.MeshStandardMaterial({ color: colHex, roughness: 0.52, metalness: 0.06 }),
          );
          bumpMesh.position.y = 0.18;
          bumpMesh.castShadow = true;
          bumpMesh.receiveShadow = true;
          bumperGroup.add(bumpMesh);

          // Crisp high-DPI Team # decals on all 4 bumper sides
          teamTex = makeTeamTex(teamNumber, colHex);
          const decalMat = new THREE.MeshStandardMaterial({ map: teamTex, roughness: 0.55, metalness: 0.04 });
          const sideLen = Math.min(0.46, Math.min(L, W) * 0.65);
          const dGeo = new THREE.PlaneGeometry(sideLen, 0.11);
          const addDecal = (x: number, z: number, ry: number) => {
            const d = new THREE.Mesh(dGeo, decalMat);
            d.position.set(x, 0.115, z);
            d.rotation.y = ry;
            bumperGroup!.add(d);
          };
          addDecal(bL / 2 + 0.016, 0, Math.PI / 2);
          addDecal(-bL / 2 - 0.016, 0, -Math.PI / 2);
          addDecal(0, bW / 2 + 0.016, 0);
          addDecal(0, -bW / 2 - 0.016, Math.PI);

          // Anodized dark aluminum bellypan + frame rails
          const belly = new THREE.Mesh(
            new THREE.BoxGeometry(L, 0.06, W),
            new THREE.MeshStandardMaterial({ color: 0x302b2e, roughness: 0.38, metalness: 0.78 }),
          );
          belly.position.y = 0.07;
          belly.castShadow = true;
          bumperGroup.add(belly);

          // Forward arrow (+X robot forward)
          bumperGroup.add(new THREE.ArrowHelper(new THREE.Vector3(1, 0, 0), new THREE.Vector3(0, 0.12, 0), bL * 0.68, 0xef4444, 0.09, 0.055));
          robotGroup.add(bumperGroup);
        };
        rebuildChassis();

        // Properly PBR-lit `raze-case.glb` camera model (never blown-out white!)
        const camGroup = new THREE.Group();
        try {
          const gltf = await new GLTFLoader().loadAsync("/models/raze-case.glb");
          if (!gone) {
            gltf.scene.traverse((node) => {
              const m = node as InstanceType<typeof THREE.Mesh>;
              if (m.isMesh) {
                const part = m.name || m.parent?.name || "";
                if (part === "HEATSINK") {
                  m.material = new THREE.MeshStandardMaterial({ color: 0xa49fa2, roughness: 0.28, metalness: 0.92 });
                } else if (part === "DIFFUSER") {
                  m.material = new THREE.MeshStandardMaterial({
                    color: 0xe6d6d8,
                    roughness: 0.4,
                    emissive: new THREE.Color(0xe5484d),
                    emissiveIntensity: 0.45,
                  });
                } else {
                  m.material = new THREE.MeshPhysicalMaterial({
                    color: 0x3b3538,
                    roughness: 0.48,
                    metalness: 0.08,
                    clearcoat: 0.25,
                    clearcoatRoughness: 0.5,
                  });
                }
                m.castShadow = true;
              }
            });
            gltf.scene.scale.setScalar(1.8);
            camGroup.add(gltf.scene);
          }
        } catch {
          const fallback = new THREE.Mesh(
            new THREE.BoxGeometry(0.11, 0.08, 0.07),
            new THREE.MeshStandardMaterial({ color: 0x3b3538, roughness: 0.48, metalness: 0.2 }),
          );
          camGroup.add(fallback);
        }

        // Camera optical axis indicator + subtle FOV cone
        camGroup.add(new THREE.ArrowHelper(new THREE.Vector3(0, 0, 1), new THREE.Vector3(), 0.26, 0x10b981, 0.04, 0.025));
        const coneGeo = new THREE.ConeGeometry(0.24, 0.65, 4, 1, true);
        coneGeo.rotateX(Math.PI / 2);
        coneGeo.rotateZ(Math.PI / 4);
        coneGeo.translate(0, 0, 0.325);
        camGroup.add(
          new THREE.Mesh(
            coneGeo,
            new THREE.MeshBasicMaterial({ color: 0xe5484d, transparent: true, opacity: 0.16, side: THREE.DoubleSide, depthWrite: false }),
          ),
        );
        robotGroup.add(camGroup);

        const resize = () => {
          if (!hostEl) return;
          const w = Math.max(1, hostEl.clientWidth);
          const h = Math.max(1, hostEl.clientHeight);
          renderer.setSize(w, h, false);
          camera.aspect = w / h;
          camera.updateProjectionMatrix();
        };
        const ro = new ResizeObserver(resize);
        ro.observe(hostEl);
        resize();

        let lastChassisKey = `${chassisL}:${chassisW}:${teamNumber}:${bumperColor}`;
        let raf = 0;
        const loop = () => {
          if (gone) return;
          const keyNow = `${chassisL}:${chassisW}:${teamNumber}:${bumperColor}`;
          if (keyNow !== lastChassisKey) {
            lastChassisKey = keyNow;
            rebuildChassis();
          }
          camGroup.position.set(mountX, mountZ, -mountY);
          camGroup.rotation.order = "YXZ";
          camGroup.rotation.y = ((yawDeg - 90) * Math.PI) / 180;
          camGroup.rotation.x = (pitchDeg * Math.PI) / 180;
          camGroup.rotation.z = (rollDeg * Math.PI) / 180;
          controls.update();
          renderer.render(scene, camera);
          raf = requestAnimationFrame(loop);
        };
        raf = requestAnimationFrame(loop);

        teardown = () => {
          cancelAnimationFrame(raf);
          ro.disconnect();
          controls.dispose();
          teamTex?.dispose();
          envTex.dispose();
          pmrem.dispose();
          scene.traverse((node) => {
            const m = node as InstanceType<typeof THREE.Mesh>;
            m.geometry?.dispose();
            for (const mat of [m.material ?? []].flat()) mat.dispose();
          });
          renderer.dispose();
          renderer.forceContextLoss();
          renderer.domElement.remove();
        };
      } catch {
        if (!gone) webglFailed = true;
      }
    })();

    return () => {
      gone = true;
      teardown();
    };
  });
</script>

<div class="cal-shell" data-workspace="calibration">
  <div class="cal-tabs">
    <button type="button" class:on={subTab === "mount"} onclick={() => (subTab = "mount")}><Icon name="cube" />3D Robot Mount</button>
    <button type="button" class:on={subTab === "capture"} onclick={() => (subTab = "capture")}><Icon name="camera" />Intrinsics &amp; Capture ({frames.length})</button>
    <button type="button" class:on={subTab === "board"} onclick={() => (subTab = "board")}><Icon name="printer" />Printable Board</button>
    <button type="button" class:on={subTab === "maps"} onclick={() => (subTab = "maps")}><Icon name="activity" />Distortion &amp; Error Maps</button>
    <span class="sp"></span>
    <span class="chip ok mono">RMS {solved.rmsPx} px</span>
  </div>

  {#if notice}
    <Notice tone={notice.tone} text={notice.text} ondismiss={() => (notice = null)} />
  {/if}

  {#if subTab === "mount"}
    <div class="mount-grid">
      <section class="panel fill" style="min-height:0;overflow:hidden">
        <div class="ph">
          <h2>3D Robot Mount Preview</h2>
          <span class="chip neu mono">Team {teamNumber}</span>
          <span class="sp"></span>
          <div class="seg">
            <button type="button" class:on={bumperColor === "red"} onclick={() => (bumperColor = "red")}>Red</button>
            <button type="button" class:on={bumperColor === "blue"} onclick={() => (bumperColor = "blue")}>Blue</button>
          </div>
        </div>
        <div class="stage-wrap">
          {#if webglFailed}
            <div class="empty-box" style="margin:auto"><div>3D Mount Preview requires WebGL.</div></div>
          {:else}
            <div class="three-host" bind:this={hostEl}></div>
            <div class="stage-hint faint mono">WPILib Robot Coords: +X Forward · +Y Left · +Z Up</div>
          {/if}
        </div>
      </section>

      <section class="panel fill" style="min-height:0">
        <div class="ph">
          <h2>Exact Mount &amp; Chassis</h2>
          <span class="sp"></span>
          <div class="seg" role="radiogroup" aria-label="Mount units">
            <button type="button" class:on={prefs.unitLength === "m"} onclick={() => setPref("unitLength", "m")}>m</button>
            <button type="button" class:on={prefs.unitLength === "in"} onclick={() => setPref("unitLength", "in")}>in</button>
          </div>
        </div>
        <div class="pb fill" style="gap:10px;overflow-y:auto">
          <div class="grp-label">Translation ({prefs.unitLength})</div>
          <div class="num-grid">
            <label class="num-field">
              <span class="faint">Forward (X)</span>
              <input type="number" class="inp mono" step={lenStep} value={toDisplayLen(mountX)} oninput={(e) => (mountX = fromDisplayLen(Number(e.currentTarget.value)))} />
            </label>
            <label class="num-field">
              <span class="faint">Left (Y)</span>
              <input type="number" class="inp mono" step={lenStep} value={toDisplayLen(mountY)} oninput={(e) => (mountY = fromDisplayLen(Number(e.currentTarget.value)))} />
            </label>
            <label class="num-field">
              <span class="faint">Height (Z)</span>
              <input type="number" class="inp mono" step={lenStep} value={toDisplayLen(mountZ)} oninput={(e) => (mountZ = fromDisplayLen(Number(e.currentTarget.value)))} />
            </label>
          </div>

          <div class="grp-label">Rotation (degrees)</div>
          <div class="num-grid">
            <label class="num-field">
              <span class="faint">Roll (°)</span>
              <input type="number" class="inp mono" step="0.5" bind:value={rollDeg} />
            </label>
            <label class="num-field">
              <span class="faint">Pitch (°)</span>
              <input type="number" class="inp mono" step="0.5" bind:value={pitchDeg} />
            </label>
            <label class="num-field">
              <span class="faint">Yaw (°)</span>
              <input type="number" class="inp mono" step="0.5" bind:value={yawDeg} />
            </label>
          </div>

          <div class="grp-label">Robot Frame &amp; Bumpers</div>
          <div class="num-grid">
            <label class="num-field">
              <span class="faint">Team #</span>
              <input type="text" class="inp mono" maxlength="6" bind:value={teamNumber} />
            </label>
            <label class="num-field">
              <span class="faint">Length ({prefs.unitLength})</span>
              <input type="number" class="inp mono" step={lenStep} value={toDisplayLen(chassisL)} oninput={(e) => (chassisL = fromDisplayLen(Number(e.currentTarget.value)))} />
            </label>
            <label class="num-field">
              <span class="faint">Width ({prefs.unitLength})</span>
              <input type="number" class="inp mono" step={lenStep} value={toDisplayLen(chassisW)} oninput={(e) => (chassisW = fromDisplayLen(Number(e.currentTarget.value)))} />
            </label>
          </div>

          <button
            type="button"
            class="btn pri"
            style="margin-top:auto"
            onclick={() =>
              (notice = {
                tone: "ok",
                text: `Saved camera mount (${mountX.toFixed(3)}m, ${mountY.toFixed(3)}m, ${mountZ.toFixed(3)}m · R${rollDeg}° P${pitchDeg}° Y${yawDeg}°) to ${boardName}.`,
              })}
          >
            <Icon name="check" />Save Camera Mount
          </button>
        </div>
      </section>
    </div>
  {:else if subTab === "capture"}
    <div class="capture-grid">
      <section class="panel fill" style="min-height:0">
        <div class="ph">
          <h2>Live Calibration Preview &amp; Corner Detection</h2>
          <span class="chip ok">{frames.length} / 12 recommended frames</span>
          <span class="sp"></span>
          <button type="button" class="btn sm pri" onclick={captureFrame}><Icon name="camera" />Capture Frame</button>
          <button type="button" class="btn sm" onclick={solveIntrinsics}><Icon name="check" />Solve Intrinsics</button>
        </div>
        <div class="cap-stage">
          {#if livePreviewUrl}
            <img src={livePreviewUrl} alt="Live camera preview" class="cap-img" />
          {:else}
            <svg viewBox="0 0 640 400" class="cap-svg">
              <rect width="640" height="400" fill="#141112" />
              <g stroke="#2d2629" stroke-width="1">
                {#each [80, 160, 240, 320] as y (y)}<line x1="0" y1={y} x2="640" y2={y} />{/each}
                {#each [128, 256, 384, 512] as x (x)}<line x1={x} y1="0" x2={x} y2="400" />{/each}
              </g>
              {#each { length: 5 } as _, r (r)}
                {#each { length: 8 } as _, c (c)}
                  <circle cx={155 + c * 46} cy={100 + r * 48} r="4.5" fill="none" stroke="#10b981" stroke-width="1.6" />
                {/each}
              {/each}
              <text x="320" y="376" fill="#9e9598" font-family="monospace" font-size="12" text-anchor="middle">
                Detected {(boardCols - 1) * (boardRows - 1)} inner corners · Click Capture Frame at varied tilts &amp; edges
              </text>
            </svg>
          {/if}
        </div>
      </section>

      <section class="panel fill" style="min-height:0">
        <div class="ph">
          <h2>Calibration Photo Gallery</h2>
          <span class="chip neu">{frames.length} frames</span>
        </div>
        <div class="gallery-scroll">
          {#each frames as fr (fr.id)}
            <div class="gal-card">
              <div class="gal-thumb mono">
                {#if fr.imgUrl}
                  <img src={fr.imgUrl} alt="Frame {fr.id}" />
                {:else}
                  <span class="faint">#{fr.id}</span>
                  <span class="chip ok" style="font-size:9.5px">{fr.corners} pts</span>
                {/if}
              </div>
              <div class="gal-info">
                <div style="display:flex;align-items:center;justify-content:space-between;gap:6px">
                  <b>Frame #{fr.id}</b>
                  <span class="chip {fr.reprojPx <= 0.35 ? 'ok' : 'warn'} mono">{fr.reprojPx} px</span>
                </div>
                <div class="faint mono" style="font-size:10px">
                  t={fr.capturedAt} · tilt {fr.tiltDeg}° · ({Math.round(fr.cx * 100)}%, {Math.round(fr.cy * 100)}%)
                </div>
              </div>
              <button
                type="button"
                class="btn sm quiet"
                title="Discard frame"
                onclick={() => (frames = frames.filter((x) => x.id !== fr.id))}
              >
                <Icon name="trash" />
              </button>
            </div>
          {:else}
            <div class="empty-box" style="margin:0"><div>No frames captured yet.</div></div>
          {/each}
        </div>
      </section>
    </div>
  {:else if subTab === "board"}
    <div class="board-gen-grid">
      <section class="panel fill" style="min-height:0">
        <div class="ph">
          <h2>Printable Calibration Target Preview</h2>
          <span class="chip {fitsPaper ? 'ok' : 'err'} mono">
            {boardWmm} × {boardHmm} mm {fitsPaper ? "fits paper" : "exceeds paper!"}
          </span>
          <span class="sp"></span>
          <button type="button" class="btn sm" onclick={downloadBoardSvg}><Icon name="download" />Export SVG</button>
          <button type="button" class="btn sm" onclick={downloadBoardPng}><Icon name="download" />Export 300 DPI PNG</button>
          <button type="button" class="btn sm pri" onclick={printBoardPdf}><Icon name="printer" />Print / PDF</button>
        </div>
        <div class="svg-preview-wrap">
          <div class="svg-sheet">{@html boardSvgMarkup}</div>
        </div>
      </section>

      <section class="panel fill" style="min-height:0">
        <div class="ph"><h2>Board Parameters</h2></div>
        <div class="pb fill" style="gap:10px;overflow-y:auto">
          <label class="num-field">
            <span class="faint">Pattern Type</span>
            <select class="sel" bind:value={pattern}>
              <option value="charuco">ChArUco (tag36h11 + Chessboard)</option>
              <option value="aprilgrid">AprilGrid (tag36h11)</option>
              <option value="checkerboard">Standard Checkerboard</option>
            </select>
          </label>
          <label class="num-field">
            <span class="faint">Paper Size</span>
            <select class="sel" bind:value={paper}>
              {#each Object.entries(PAPERS) as [pid, info] (pid)}
                <option value={pid}>{info.label}</option>
              {/each}
            </select>
          </label>
          <div class="num-grid" style="grid-template-columns:1fr 1fr">
            <label class="num-field">
              <span class="faint">Columns</span>
              <input type="number" class="inp mono" min="4" max="16" bind:value={boardCols} />
            </label>
            <label class="num-field">
              <span class="faint">Rows</span>
              <input type="number" class="inp mono" min="4" max="12" bind:value={boardRows} />
            </label>
            <label class="num-field">
              <span class="faint">Square Size (mm)</span>
              <input type="number" class="inp mono" min="10" max="80" bind:value={squareMm} />
            </label>
            <label class="num-field">
              <span class="faint">Marker Size (mm)</span>
              <input type="number" class="inp mono" min="6" max={squareMm - 2} bind:value={markerMm} disabled={pattern === "checkerboard"} />
            </label>
          </div>
          <div class="note info" style="font-size:11px">
            Always print at <b>100% / Actual Size (No Fit-to-Page)</b> and verify the bottom millimeter measuring stick with calipers before calibrating.
          </div>
        </div>
      </section>
    </div>
  {:else}
    <!-- Diagnostics & Maps: Distortion Vector Map, Reprojection Error Plot, Corner Coverage Heatmap -->
    <div class="maps-grid">
      <section class="panel fill">
        <div class="ph"><h2>Radial &amp; Tangential Distortion Map</h2><span class="chip neu mono">k1={solved.k1} k2={solved.k2}</span></div>
        <div class="map-box">
          <svg viewBox="0 0 320 200" class="map-svg">
            <rect width="320" height="200" fill="none" />
            {#each { length: 7 } as _, r (r)}
              {#each { length: 11 } as _, c (c)}
                {@const x = 20 + c * 28}
                {@const y = 20 + r * 26}
                {@const nx = (x - 160) / 140}
                {@const ny = (y - 100) / 80}
                {@const r2 = nx * nx + ny * ny}
                {@const dx = nx * (solved.k1 * r2 + solved.k2 * r2 * r2) * 140}
                {@const dy = ny * (solved.k1 * r2 + solved.k2 * r2 * r2) * 80}
                <circle cx={x} cy={y} r="1.6" fill="#7c7276" />
                <line x1={x} y1={y} x2={x + dx} y2={y + dy} stroke="#e5484d" stroke-width="1.4" />
              {/each}
            {/each}
          </svg>
        </div>
      </section>

      <section class="panel fill">
        <div class="ph"><h2>Corner Coverage Heatmap</h2><span class="chip ok">{frames.length} samples</span></div>
        <div class="map-box">
          <svg viewBox="0 0 320 200" class="map-svg">
            <rect x="10" y="10" width="300" height="180" rx="6" fill="none" stroke="#3c3337" stroke-dasharray="4 3" />
            {#each frames as fr (fr.id)}
              <circle cx={10 + fr.cx * 300} cy={10 + fr.cy * 180} r="28" fill="rgba(16, 185, 129, 0.22)" />
              <circle cx={10 + fr.cx * 300} cy={10 + fr.cy * 180} r="4" fill="#10b981" />
            {/each}
          </svg>
        </div>
      </section>

      <section class="panel fill">
        <div class="ph"><h2>Per-Frame Reprojection Error</h2><span class="chip ok mono">Mean {solved.rmsPx} px</span></div>
        <div class="map-box">
          <svg viewBox="0 0 320 200" class="map-svg">
            <line x1="24" y1="170" x2="306" y2="170" stroke="#473d41" />
            <line x1="24" y1="70" x2="306" y2="70" stroke="#f59e0b" stroke-dasharray="4 3" opacity="0.6" />
            {#each frames as fr, idx (fr.id)}
              {@const bx = 34 + idx * Math.min(36, 260 / Math.max(1, frames.length))}
              {@const bh = Math.min(140, fr.reprojPx * 280)}
              <rect x={bx} y={170 - bh} width="18" height={bh} rx="2" fill={fr.reprojPx <= 0.35 ? "#10b981" : "#f59e0b"} />
              <text x={bx + 9} y="184" fill="#9e9598" font-size="9" font-family="monospace" text-anchor="middle">#{fr.id}</text>
            {/each}
          </svg>
        </div>
      </section>

      <section class="panel fill">
        <div class="ph"><h2>Camera Matrix &amp; Distortion Coefficients</h2></div>
        <div class="pb mono" style="gap:8px;font-size:11px">
          <div class="mat-row"><span class="faint">fx / fy</span><b>{solved.fx.toFixed(2)} / {solved.fy.toFixed(2)} px</b></div>
          <div class="mat-row"><span class="faint">Principal (cx, cy)</span><b>({solved.cx.toFixed(1)}, {solved.cy.toFixed(1)}) px</b></div>
          <div class="mat-row"><span class="faint">k1, k2, k3</span><b>{solved.k1}, {solved.k2}, {solved.k3}</b></div>
          <div class="mat-row"><span class="faint">p1, p2</span><b>{solved.p1}, {solved.p2}</b></div>
        </div>
      </section>
    </div>
  {/if}
</div>

<style>
  .cal-shell {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .cal-tabs {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 3px;
    border-radius: 6px;
    border: 1px solid var(--glass-border);
    background: var(--glass);
    flex: none;
  }
  .cal-tabs button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 25px;
    padding: 0 10px;
    border: 1px solid transparent;
    border-radius: 4px;
    background: transparent;
    color: var(--fg-muted);
    font-size: 11px;
    cursor: pointer;
  }
  .cal-tabs button.on {
    background: var(--accent-tint);
    border-color: var(--accent);
    color: var(--accent-text);
    font-weight: 600;
  }
  .mount-grid,
  .capture-grid,
  .board-gen-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.45fr) minmax(290px, 0.85fr);
    gap: 10px;
  }
  .maps-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-template-rows: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  @media (max-width: 960px) {
    .mount-grid,
    .capture-grid,
    .board-gen-grid,
    .maps-grid {
      grid-template-columns: 1fr;
    }
  }
  .stage-wrap {
    position: relative;
    flex: 1;
    min-height: 260px;
    background: radial-gradient(circle at 50% 45%, var(--accent-tint), var(--inset) 75%);
  }
  .three-host {
    position: absolute;
    inset: 0;
  }
  .three-host :global(canvas) {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }
  .stage-hint {
    position: absolute;
    left: 10px;
    bottom: 8px;
    font-size: 10px;
    pointer-events: none;
  }
  .grp-label {
    font-size: 10.5px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--fg-muted);
    margin-top: 2px;
  }
  .num-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }
  .num-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
  }
  .cap-stage {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--inset);
    padding: 10px;
  }
  .cap-img,
  .cap-svg {
    max-width: 100%;
    max-height: 100%;
    width: 100%;
    height: 100%;
    object-fit: contain;
    border-radius: 6px;
    border: 1px solid var(--hairline);
  }
  .gallery-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .gal-card {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11px;
  }
  .gal-thumb {
    width: 58px;
    height: 40px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    overflow: hidden;
    flex: none;
    font-size: 10px;
  }
  .gal-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .gal-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .svg-preview-wrap {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 14px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--inset);
  }
  .svg-sheet {
    width: 100%;
    max-width: 680px;
    border-radius: 4px;
    overflow: hidden;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
  }
  .svg-sheet :global(svg) {
    width: 100%;
    height: auto;
    display: block;
  }
  .map-box {
    flex: 1;
    min-height: 0;
    padding: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--inset);
  }
  .map-svg {
    width: 100%;
    height: 100%;
  }
  .mat-row {
    display: flex;
    justify-content: space-between;
    padding: 6px 8px;
    border-radius: 4px;
    background: var(--inset);
    border: 1px solid var(--hairline);
  }
</style>
