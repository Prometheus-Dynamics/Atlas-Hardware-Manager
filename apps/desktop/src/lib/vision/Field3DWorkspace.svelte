<script lang="ts">
  // 60 FPS WebGL 3D FRC Field Localization Workspace:
  // - Bright arena 3-point + hemisphere lighting & procedural 2048x1024 FRC Field Floor Map texture
  // - Custom asset loaders: Load Custom Field .glb, Custom Floor Map image, or WPILib AprilTag layout .json
  // - FIXED camera FOV frustums (apex starts right at lens z=0 and widens outward along +Z!)
  // - Real 10x10 `tag36h11` AprilTag bit-matrix textures (NearestFilter, zero blur)
  // - Actual mounted `raze-case.glb` cameras on swerve robot chassis + Camera POV auto-hides own frustum
  import { onMount } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import PrefsControls from "../ui/PrefsControls.svelte";
  import { subscribeFast } from "../stores/app.svelte";
  import { prefs, setPref, type Quality3D } from "../stores/prefs.svelte";
  import { makeTag36h11Canvas } from "./tag36h11";

  let { boardId = "", boardName }: { boardId?: string; boardName: string } = $props();

  const FIELD_L = 16.54;
  const FIELD_W = 8.21;

  type TagDef = { id: number; x: number; y: number; z: number; yaw: number };
  type CamView = "orbit" | "top" | "cam0" | "cam1";
  let camView = $state<CamView>("orbit");
  let webglFailed = $state(false);
  let fps = $state(60);
  let hostEl = $state<HTMLDivElement | null>(null);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let showAssets = $state(false);
  let activeLayoutName = $state("2026 Default (16 tags)");

  let pose = $state({ x: 4.2, y: 3.1, headingDeg: 22, visibleTags: [1, 2, 7] });
  let liveImuYaw = 0;

  const DEFAULT_TAGS: TagDef[] = [
    { id: 1, x: 15.07, y: 0.25, z: 1.35, yaw: 120 },
    { id: 2, x: 16.18, y: 0.88, z: 1.35, yaw: 120 },
    { id: 3, x: 16.58, y: 4.98, z: 1.45, yaw: 180 },
    { id: 4, x: 16.58, y: 5.54, z: 1.45, yaw: 180 },
    { id: 5, x: 14.7, y: 8.2, z: 1.35, yaw: -90 },
    { id: 6, x: 1.84, y: 8.2, z: 1.35, yaw: -90 },
    { id: 7, x: -0.04, y: 5.54, z: 1.45, yaw: 0 },
    { id: 8, x: -0.04, y: 4.98, z: 1.45, yaw: 0 },
    { id: 9, x: 0.36, y: 0.88, z: 1.35, yaw: 60 },
    { id: 10, x: 1.46, y: 0.25, z: 1.35, yaw: 60 },
    { id: 11, x: 11.9, y: 3.71, z: 1.32, yaw: -60 },
    { id: 12, x: 11.9, y: 4.5, z: 1.32, yaw: 60 },
    { id: 13, x: 11.22, y: 4.1, z: 1.32, yaw: 180 },
    { id: 14, x: 5.32, y: 4.1, z: 1.32, yaw: 0 },
    { id: 15, x: 4.64, y: 4.5, z: 1.32, yaw: 120 },
    { id: 16, x: 4.64, y: 3.71, z: 1.32, yaw: -120 },
  ];

  let tags = $state<TagDef[]>([...DEFAULT_TAGS]);

  // Multi-camera rig with distinct per-camera accent colors (Cam 0 = Cyan, Cam 1 = Amber)
  const RIG_CAMS = [
    { id: "cam0", label: "Front-L Raze", colorHex: "#06b6d4", colorInt: 0x06b6d4, x: 0.32, y: 0.22, z: 0.36, yawDeg: -10, pitchDeg: -12 },
    { id: "cam1", label: "Front-R Raze", colorHex: "#f59e0b", colorInt: 0xf59e0b, x: 0.32, y: -0.22, z: 0.36, yawDeg: 10, pitchDeg: -12 },
  ];

  // Dynamic asset hooks populated once Three.js initializes
  let applyFloorImageFn: ((url: string) => void) | null = null;
  let applyCustomGlbFn: ((buf: ArrayBuffer, name: string) => Promise<void>) | null = null;
  let rebuildTagsFn: ((list: TagDef[]) => void) | null = null;

  function makeProceduralFieldFloor(): HTMLCanvasElement {
    const c = document.createElement("canvas");
    c.width = 2048;
    c.height = 1024;
    const ctx = c.getContext("2d")!;
    // Bright, crisp arena carpet
    ctx.fillStyle = "#3c475a";
    ctx.fillRect(0, 0, c.width, c.height);

    // Subtle carpet grain
    ctx.fillStyle = "rgba(255,255,255,0.04)";
    for (let y = 0; y < c.height; y += 8) {
      ctx.fillRect(0, y, c.width, 2);
    }

    // Meter grid lines
    const pxPerM = c.width / FIELD_L;
    ctx.strokeStyle = "rgba(226,232,240,0.09)";
    ctx.lineWidth = 2;
    for (let x = 0; x <= FIELD_L; x += 1) {
      const gx = x * pxPerM;
      ctx.beginPath();
      ctx.moveTo(gx, 0);
      ctx.lineTo(gx, c.height);
      ctx.stroke();
    }
    for (let y = 0; y <= FIELD_W; y += 1) {
      const gy = (y / FIELD_W) * c.height;
      ctx.beginPath();
      ctx.moveTo(0, gy);
      ctx.lineTo(c.width, gy);
      ctx.stroke();
    }

    // Blue & Red alliance wing tints & tape lines
    const wingW = 5.87 * pxPerM;
    ctx.fillStyle = "rgba(37, 99, 235, 0.12)";
    ctx.fillRect(0, 0, wingW, c.height);
    ctx.fillStyle = "rgba(220, 38, 38, 0.12)";
    ctx.fillRect(c.width - wingW, 0, wingW, c.height);

    // Blue starting & wing lines
    ctx.strokeStyle = "#3b82f6";
    ctx.lineWidth = 8;
    ctx.beginPath();
    ctx.moveTo(wingW, 0);
    ctx.lineTo(wingW, c.height);
    ctx.stroke();

    // Red wing line
    ctx.strokeStyle = "#ef4444";
    ctx.lineWidth = 8;
    ctx.beginPath();
    ctx.moveTo(c.width - wingW, 0);
    ctx.lineTo(c.width - wingW, c.height);
    ctx.stroke();

    // White center line & center circle
    ctx.strokeStyle = "#f1f5f9";
    ctx.lineWidth = 8;
    ctx.beginPath();
    ctx.moveTo(c.width / 2, 0);
    ctx.lineTo(c.width / 2, c.height);
    ctx.stroke();

    ctx.strokeStyle = "rgba(241,245,249,0.5)";
    ctx.lineWidth = 5;
    ctx.beginPath();
    ctx.arc(c.width / 2, c.height / 2, 1.2 * pxPerM, 0, Math.PI * 2);
    ctx.stroke();

    // Stage / Reef hexagonal zones
    const drawHex = (cxM: number, cyM: number, radM: number, stroke: string) => {
      const cx = cxM * pxPerM;
      const cy = (1 - cyM / FIELD_W) * c.height;
      const r = radM * pxPerM;
      ctx.strokeStyle = stroke;
      ctx.lineWidth = 7;
      ctx.beginPath();
      for (let i = 0; i < 6; i++) {
        const a = (i * Math.PI) / 3;
        const px = cx + Math.cos(a) * r;
        const py = cy + Math.sin(a) * r;
        if (i === 0) ctx.moveTo(px, py);
        else ctx.lineTo(px, py);
      }
      ctx.closePath();
      ctx.stroke();
    };
    drawHex(4.9, FIELD_W / 2, 1.05, "#60a5fa");
    drawHex(FIELD_L - 4.9, FIELD_W / 2, 1.05, "#f87171");

    // Alliance zone labels
    ctx.font = "800 54px Inter, system-ui, sans-serif";
    ctx.textAlign = "center";
    ctx.fillStyle = "rgba(96, 165, 250, 0.35)";
    ctx.fillText("BLUE ALLIANCE", wingW * 0.44, c.height - 64);
    ctx.fillStyle = "rgba(248, 113, 113, 0.35)";
    ctx.fillText("RED ALLIANCE", c.width - wingW * 0.44, c.height - 64);

    return c;
  }

  function handleFloorMapUpload(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    const url = URL.createObjectURL(file);
    applyFloorImageFn?.(url);
    notice = { tone: "ok", text: `Loaded custom floor map: ${file.name}` };
    input.value = "";
  }

  async function handleGlbUpload(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      const buf = await file.arrayBuffer();
      await applyCustomGlbFn?.(buf, file.name);
      notice = { tone: "ok", text: `Loaded 3D field model: ${file.name}` };
    } catch (e) {
      notice = { tone: "err", text: `GLB load failed: ${e instanceof Error ? e.message : String(e)}` };
    }
    input.value = "";
  }

  async function handleTagJsonUpload(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      const raw = JSON.parse(await file.text()) as {
        tags?: {
          ID?: number;
          id?: number;
          pose?: {
            translation?: { x?: number; y?: number; z?: number };
            rotation?: { quaternion?: { W?: number; X?: number; Y?: number; Z?: number } };
          };
          x?: number;
          y?: number;
          z?: number;
          yaw?: number;
        }[];
      };
      const parsed: TagDef[] = [];
      for (const item of raw.tags ?? []) {
        const id = item.ID ?? item.id;
        if (typeof id !== "number") continue;
        if (item.pose?.translation) {
          const { x = 0, y = 0, z = 1.2 } = item.pose.translation;
          const q = item.pose.rotation?.quaternion;
          let yaw = 0;
          if (q) {
            const w = q.W ?? 1, qx = q.X ?? 0, qy = q.Y ?? 0, qz = q.Z ?? 0;
            yaw = (Math.atan2(2 * (w * qz + qx * qy), 1 - 2 * (qy * qy + qz * qz)) * 180) / Math.PI;
          }
          parsed.push({ id, x, y, z, yaw });
        } else if (typeof item.x === "number" && typeof item.y === "number") {
          parsed.push({ id, x: item.x, y: item.y, z: item.z ?? 1.2, yaw: item.yaw ?? 0 });
        }
      }
      if (parsed.length === 0) throw new Error("No valid AprilTag entries found in JSON.");
      tags = parsed;
      activeLayoutName = `${file.name} (${parsed.length} tags)`;
      rebuildTagsFn?.(parsed);
      notice = { tone: "ok", text: `Loaded ${parsed.length} AprilTags from ${file.name}.` };
    } catch (e) {
      notice = { tone: "err", text: `Tag layout error: ${e instanceof Error ? e.message : String(e)}` };
    }
    input.value = "";
  }

  $effect(() => {
    if (!boardId) return;
    return subscribeFast(boardId, (frame) => {
      if (frame.imu.euler) {
        liveImuYaw = frame.imu.euler[2];
      }
    });
  });

  onMount(() => {
    let gone = false;
    let teardown = () => {};

    void (async () => {
      try {
        const THREE = await import("three");
        const { OrbitControls } = await import("three/examples/jsm/controls/OrbitControls.js");
        const { GLTFLoader } = await import("three/examples/jsm/loaders/GLTFLoader.js");
        const { RoomEnvironment } = await import("three/examples/jsm/environments/RoomEnvironment.js");
        if (gone || !hostEl) return;

        const dprFor = (q: Quality3D) => (q === "low" ? 1 : q === "medium" ? 1.5 : 2);
        const renderer = new THREE.WebGLRenderer({
          antialias: prefs.quality3d !== "low",
          alpha: false,
          powerPreference: "high-performance",
        });
        renderer.setPixelRatio(Math.min(dprFor(prefs.quality3d), window.devicePixelRatio || 1));
        renderer.setClearColor(0x232c3b, 1);
        renderer.toneMapping = THREE.ACESFilmicToneMapping;
        renderer.toneMappingExposure = 1.44;
        renderer.shadowMap.enabled = prefs.quality3d !== "low";
        renderer.shadowMap.type = THREE.PCFSoftShadowMap;
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        scene.fog = new THREE.Fog(0x232c3b, 36, 78);
        const pmrem = new THREE.PMREMGenerator(renderer);
        const highEnvTex = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
        pmrem.dispose();

        const camera = new THREE.PerspectiveCamera(46, 1, 0.08, 95);
        camera.position.set(FIELD_L * 0.5, 11.2, FIELD_W + 7.2);

        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.dampingFactor = 0.08;
        controls.target.set(FIELD_L * 0.5, 0.3, FIELD_W * 0.5);
        controls.maxPolarAngle = Math.PI * 0.49;

        // Bright, balanced 3-point + hemisphere arena lighting
        const ambLight = new THREE.AmbientLight(0xf1f5f9, 0.55);
        scene.add(ambLight);
        const hemiLight = new THREE.HemisphereLight(0xf8fafc, 0x263042, 1.05);
        scene.add(hemiLight);
        const sun = new THREE.DirectionalLight(0xffffff, 1.9);
        sun.position.set(FIELD_L * 0.45, 18, FIELD_W * 0.5 + 6);
        sun.castShadow = prefs.quality3d !== "low";
        sun.shadow.mapSize.set(prefs.quality3d === "high" ? 2048 : 1024, prefs.quality3d === "high" ? 2048 : 1024);
        sun.shadow.camera.left = -10;
        sun.shadow.camera.right = 10;
        sun.shadow.camera.top = 7;
        sun.shadow.camera.bottom = -7;
        scene.add(sun);

        const rim = new THREE.DirectionalLight(0xdbeafe, 0.75);
        rim.position.set(FIELD_L * 0.8, 10, -6);
        scene.add(rim);

        // Procedural FRC Field Floor Map
        const floorTex = new THREE.CanvasTexture(makeProceduralFieldFloor());
        floorTex.colorSpace = THREE.SRGBColorSpace;
        floorTex.anisotropy = 4;
        const carpetMat = new THREE.MeshStandardMaterial({ map: floorTex, roughness: 0.85, metalness: 0.04 });
        const lowCarpetMat = new THREE.MeshBasicMaterial({ color: 0x2b323e });
        const carpet = new THREE.Mesh(
          new THREE.PlaneGeometry(FIELD_L, FIELD_W),
          carpetMat as InstanceType<typeof THREE.Material>,
        );
        carpet.rotation.x = -Math.PI / 2;
        carpet.position.set(FIELD_L / 2, 0, FIELD_W / 2);
        carpet.receiveShadow = true;
        scene.add(carpet);

        const applyQuality = (q: Quality3D) => {
          renderer.setPixelRatio(Math.min(dprFor(q), window.devicePixelRatio || 1));
          renderer.shadowMap.enabled = q !== "low";
          renderer.shadowMap.needsUpdate = true;
          sun.castShadow = q !== "low";
          if (q === "low") {
            scene.environment = null;
            carpet.material = lowCarpetMat;
            ambLight.intensity = 1.35;
            hemiLight.intensity = 0.85;
            sun.intensity = 1.25;
            rim.intensity = 0.3;
            renderer.toneMappingExposure = 1.28;
          } else if (q === "medium") {
            scene.environment = null;
            carpet.material = carpetMat;
            ambLight.intensity = 0.9;
            hemiLight.intensity = 1.45;
            sun.intensity = 2.3;
            rim.intensity = 1.05;
            sun.shadow.mapSize.set(1024, 1024);
            sun.shadow.map?.dispose();
            sun.shadow.map = null;
            renderer.toneMappingExposure = 1.42;
          } else {
            scene.environment = highEnvTex;
            carpet.material = carpetMat;
            ambLight.intensity = 0.85;
            hemiLight.intensity = 1.6;
            sun.intensity = 2.65;
            rim.intensity = 1.45;
            sun.shadow.mapSize.set(2048, 2048);
            sun.shadow.map?.dispose();
            sun.shadow.map = null;
            renderer.toneMappingExposure = 1.52;
          }
        };
        applyQuality(prefs.quality3d);

        applyFloorImageFn = (url: string) => {
          const loader = new THREE.TextureLoader();
          loader.load(url, (tex) => {
            tex.colorSpace = THREE.SRGBColorSpace;
            tex.anisotropy = 4;
            carpetMat.map?.dispose();
            carpetMat.map = tex;
            carpetMat.needsUpdate = true;
            URL.revokeObjectURL(url);
          });
        };

        // Custom Field GLB group
        const customFieldGroup = new THREE.Group();
        scene.add(customFieldGroup);
        applyCustomGlbFn = async (buf: ArrayBuffer) => {
          while (customFieldGroup.children.length > 0) {
            customFieldGroup.remove(customFieldGroup.children[0]!);
          }
          const loader = new GLTFLoader();
          const gltf = await loader.parseAsync(buf, "");
          customFieldGroup.add(gltf.scene);
        };

        // Alliance Perimeter Walls (Blue left, Red right)
        const wallMatBlue = new THREE.MeshStandardMaterial({ color: 0x2563eb, roughness: 0.45, metalness: 0.2 });
        const wallMatRed = new THREE.MeshStandardMaterial({ color: 0xdc2626, roughness: 0.45, metalness: 0.2 });
        const wallMatSide = new THREE.MeshStandardMaterial({ color: 0x475569, roughness: 0.55, metalness: 0.25 });
        const wBlue = new THREE.Mesh(new THREE.BoxGeometry(0.08, 0.9, FIELD_W), wallMatBlue);
        wBlue.position.set(-0.04, 0.45, FIELD_W / 2);
        const wRed = new THREE.Mesh(new THREE.BoxGeometry(0.08, 0.9, FIELD_W), wallMatRed);
        wRed.position.set(FIELD_L + 0.04, 0.45, FIELD_W / 2);
        const wTop = new THREE.Mesh(new THREE.BoxGeometry(FIELD_L, 0.45, 0.06), wallMatSide);
        wTop.position.set(FIELD_L / 2, 0.225, -0.03);
        const wBot = new THREE.Mesh(new THREE.BoxGeometry(FIELD_L, 0.45, 0.06), wallMatSide);
        wBot.position.set(FIELD_L / 2, 0.225, FIELD_W + 0.03);
        scene.add(wBlue, wRed, wTop, wBot);

        // Dynamic AprilTag Group (supports swapping WPILib layouts live + detected highlight frames & ID badges!)
        const tagsGroup = new THREE.Group();
        scene.add(tagsGroup);
        let tagTextures: InstanceType<typeof THREE.CanvasTexture>[] = [];
        const tagMeta = new Map<
          number,
          { pos: InstanceType<typeof THREE.Vector3>; frame: InstanceType<typeof THREE.LineSegments>; badge: InstanceType<typeof THREE.Sprite> }
        >();
        const postGeo = new THREE.CylinderGeometry(0.024, 0.024, 1, 8);
        const postMat = new THREE.MeshStandardMaterial({ color: 0x64748b, roughness: 0.45, metalness: 0.65 });
        const plateGeo = new THREE.PlaneGeometry(0.21, 0.21);
        const backGeo = new THREE.BoxGeometry(0.22, 0.22, 0.015);
        const backMat = new THREE.MeshStandardMaterial({ color: 0x1e293b, roughness: 0.6 });
        const hiFrameGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.27, 0.27, 0.04));

        const makeTagBadgeTex = (id: number) => {
          const c = document.createElement("canvas");
          c.width = 128;
          c.height = 56;
          const ctx = c.getContext("2d")!;
          ctx.fillStyle = "rgba(16, 185, 129, 0.92)";
          ctx.beginPath();
          ctx.roundRect(4, 4, 120, 48, 12);
          ctx.fill();
          ctx.fillStyle = "#042014";
          ctx.font = "700 26px ui-monospace, monospace";
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText(`TAG ${id}`, 64, 29);
          const tex = new THREE.CanvasTexture(c);
          tex.colorSpace = THREE.SRGBColorSpace;
          return tex;
        };

        const buildTags = (list: TagDef[]) => {
          while (tagsGroup.children.length > 0) tagsGroup.remove(tagsGroup.children[0]!);
          for (const t of tagTextures) t.dispose();
          tagTextures = [];
          tagMeta.clear();
          const postInst = new THREE.InstancedMesh(postGeo, postMat, list.length);
          const dummy = new THREE.Object3D();
          list.forEach((t, idx) => {
            const zWorld = FIELD_W - t.y;
            dummy.position.set(t.x, t.z / 2, zWorld);
            dummy.scale.set(1, t.z, 1);
            dummy.rotation.set(0, 0, 0);
            dummy.updateMatrix();
            postInst.setMatrixAt(idx, dummy.matrix);

            const tex = new THREE.CanvasTexture(makeTag36h11Canvas(t.id, 16));
            tex.magFilter = THREE.NearestFilter;
            tex.minFilter = THREE.NearestFilter;
            tex.generateMipmaps = false;
            tex.colorSpace = THREE.SRGBColorSpace;
            tagTextures.push(tex);

            const tagNode = new THREE.Group();
            tagNode.position.set(t.x, t.z, zWorld);
            tagNode.rotation.y = ((t.yaw + 90) * Math.PI) / 180;
            const plate = new THREE.Mesh(plateGeo, new THREE.MeshBasicMaterial({ map: tex }));
            plate.position.z = 0.009;
            const backing = new THREE.Mesh(backGeo, backMat);
            const hiFrame = new THREE.LineSegments(
              hiFrameGeo,
              new THREE.LineBasicMaterial({ color: 0x10b981, transparent: true, opacity: 0.95 }),
            );
            hiFrame.visible = false;
            const badgeTex = makeTagBadgeTex(t.id);
            tagTextures.push(badgeTex);
            const badge = new THREE.Sprite(new THREE.SpriteMaterial({ map: badgeTex, transparent: true, depthTest: false }));
            badge.position.set(0, 0.28, 0);
            badge.scale.set(0.42, 0.18, 1);
            badge.visible = false;
            tagNode.add(backing, plate, hiFrame, badge);
            tagsGroup.add(tagNode);
            tagMeta.set(t.id, { pos: new THREE.Vector3(t.x, t.z, zWorld), frame: hiFrame, badge });
          });
          postInst.instanceMatrix.needsUpdate = true;
          tagsGroup.add(postInst);
        };
        buildTags(tags);
        rebuildTagsFn = buildTags;

        // Per-camera colored laser sightlines from each camera mount to detected AprilTags
        const MAX_RAYS = 32;
        const rayPositions = new Float32Array(MAX_RAYS * 2 * 3);
        const rayColors = new Float32Array(MAX_RAYS * 2 * 3);
        const rayGeo = new THREE.BufferGeometry();
        rayGeo.setAttribute("position", new THREE.BufferAttribute(rayPositions, 3));
        rayGeo.setAttribute("color", new THREE.BufferAttribute(rayColors, 3));
        rayGeo.setDrawRange(0, 0);
        const sightlines = new THREE.LineSegments(
          rayGeo,
          new THREE.LineBasicMaterial({ vertexColors: true, transparent: true, opacity: 0.92 }),
        );
        sightlines.frustumCulled = false;
        scene.add(sightlines);

        // Swerve Robot Chassis with Rounded Bumpers + Mounted `raze-case.glb` Cameras
        const robot = new THREE.Group();
        const roundedRectShape = (w: number, d: number, r: number) => {
          const s = new THREE.Shape();
          const hw = w / 2, hd = d / 2;
          s.moveTo(-hw + r, -hd);
          s.lineTo(hw - r, -hd);
          s.quadraticCurveTo(hw, -hd, hw, -hd + r);
          s.lineTo(hw, hd - r);
          s.quadraticCurveTo(hw, hd, hw - r, hd);
          s.lineTo(-hw + r, hd);
          s.quadraticCurveTo(-hw, hd, -hw, hd - r);
          s.lineTo(-hw, -hd + r);
          s.quadraticCurveTo(-hw, -hd, -hw + r, -hd);
          return s;
        };

        const bumperGeo = new THREE.ExtrudeGeometry(roundedRectShape(0.86, 0.86, 0.09), {
          depth: 0.14,
          bevelEnabled: true,
          bevelThickness: 0.015,
          bevelSize: 0.015,
          bevelSegments: 3,
        });
        bumperGeo.rotateX(Math.PI / 2);
        const bumperMesh = new THREE.Mesh(
          bumperGeo,
          new THREE.MeshStandardMaterial({ color: 0xdc2626, roughness: 0.5, metalness: 0.08 }),
        );
        bumperMesh.position.y = 0.19;
        bumperMesh.castShadow = true;
        bumperMesh.receiveShadow = true;
        robot.add(bumperMesh);

        const chassis = new THREE.Mesh(
          new THREE.BoxGeometry(0.72, 0.16, 0.72),
          new THREE.MeshStandardMaterial({ color: 0x334155, roughness: 0.4, metalness: 0.72 }),
        );
        chassis.position.y = 0.14;
        chassis.castShadow = true;
        robot.add(chassis);

        let razeTemplate: InstanceType<typeof THREE.Group> | null = null;
        try {
          const gltf = await new GLTFLoader().loadAsync("/models/raze-case.glb");
          if (!gone) {
            gltf.scene.traverse((node) => {
              const m = node as InstanceType<typeof THREE.Mesh>;
              if (m.isMesh) {
                const name = m.name || m.parent?.name || "";
                m.material =
                  name === "HEATSINK"
                    ? new THREE.MeshStandardMaterial({ color: 0xcbd5e1, roughness: 0.28, metalness: 0.88 })
                    : name === "DIFFUSER"
                      ? new THREE.MeshStandardMaterial({ color: 0xf8fafc, emissive: 0xe5484d, emissiveIntensity: 0.65 })
                      : new THREE.MeshStandardMaterial({ color: 0x334155, roughness: 0.45, metalness: 0.2 });
                m.castShadow = true;
              }
            });
            razeTemplate = gltf.scene;
          }
        } catch {
          razeTemplate = null;
        }

        // FIXED FOV Frustum Geometry: rotateX(-PI/2) puts apex at z=0 (camera lens!) and base at z=+4.4!
        const frustums = new Map<string, InstanceType<typeof THREE.Group>>();
        const camAnchors = new Map<string, InstanceType<typeof THREE.Group>>();
        const frustumDepth = 4.4;
        const frustumGeo = new THREE.ConeGeometry(1.8, frustumDepth, 4, 1, true);
        frustumGeo.rotateX(-Math.PI / 2);
        frustumGeo.rotateZ(Math.PI / 4);
        frustumGeo.translate(0, 0, frustumDepth / 2);
        const frustumEdgesGeo = new THREE.EdgesGeometry(frustumGeo);

        for (const c of RIG_CAMS) {
          const mount = new THREE.Group();
          mount.position.set(c.x, c.z, -c.y);
          mount.rotation.order = "YXZ";
          mount.rotation.y = ((c.yawDeg - 90) * Math.PI) / 180;
          mount.rotation.x = (c.pitchDeg * Math.PI) / 180;

          if (razeTemplate) {
            const camModel = razeTemplate.clone(true);
            camModel.scale.setScalar(1.35);
            camModel.traverse((n) => {
              const mesh = n as InstanceType<typeof THREE.Mesh>;
              if (mesh.isMesh && (mesh.name === "DIFFUSER" || mesh.parent?.name === "DIFFUSER")) {
                mesh.material = new THREE.MeshStandardMaterial({
                  color: 0xffffff,
                  emissive: c.colorInt,
                  emissiveIntensity: 1.1,
                });
              }
            });
            mount.add(camModel);
          } else {
            mount.add(
              new THREE.Mesh(
                new THREE.BoxGeometry(0.08, 0.06, 0.05),
                new THREE.MeshStandardMaterial({ color: c.colorInt, roughness: 0.35, metalness: 0.4 }),
              ),
            );
          }

          // Subtle camera color indicator ring around mount
          const markerDot = new THREE.Mesh(
            new THREE.SphereGeometry(0.032, 12, 12),
            new THREE.MeshBasicMaterial({ color: c.colorInt }),
          );
          markerDot.position.set(0, 0.07, 0);
          mount.add(markerDot);

          // Ultra-subtle per-camera FOV frustum (0.03 fill / 0.15 edges)
          const frustumGrp = new THREE.Group();
          const frustumMesh = new THREE.Mesh(
            frustumGeo,
            new THREE.MeshBasicMaterial({
              color: c.colorInt,
              transparent: true,
              opacity: 0.03,
              side: THREE.DoubleSide,
              depthWrite: false,
            }),
          );
          const frustumLines = new THREE.LineSegments(
            frustumEdgesGeo,
            new THREE.LineBasicMaterial({ color: c.colorInt, transparent: true, opacity: 0.15 }),
          );
          frustumGrp.add(frustumMesh, frustumLines);
          mount.add(frustumGrp);
          frustums.set(c.id, frustumGrp);
          camAnchors.set(c.id, mount);
          robot.add(mount);
        }
        scene.add(robot);

        const tmpCamPos = new THREE.Vector3();
        const tmpCamDir = new THREE.Vector3();
        const tmpLookAt = new THREE.Vector3();
        const tmpQuat = new THREE.Quaternion();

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

        let lastQuality = prefs.quality3d;
        let lastCamView: CamView = camView;
        let raf = 0;
        let frames = 0;
        let fpsTimer = performance.now();
        let lastRenderMs = 0;

        const loop = (now: number) => {
          if (gone) return;
          const minFrameMs = 1000 / Math.max(30, prefs.fpsCap || 60);
          if (now - lastRenderMs < minFrameMs - 1.5) {
            raf = requestAnimationFrame(loop);
            return;
          }
          lastRenderMs = now;

          if (lastQuality !== prefs.quality3d) {
            lastQuality = prefs.quality3d;
            applyQuality(lastQuality);
          }

          const t = now * 0.00035;
          const rx = 4.2 + Math.cos(t) * 1.4;
          const ry = 3.6 + Math.sin(t * 1.3) * 1.1;
          const heading = liveImuYaw !== 0 ? liveImuYaw : (Math.atan2(Math.cos(t * 1.3) * 1.3, -Math.sin(t)) * 180) / Math.PI;
          robot.position.set(rx, 0, FIELD_W - ry);
          robot.rotation.y = (heading * Math.PI) / 180;
          robot.updateMatrixWorld(true);

          for (const [cid, grp] of frustums) {
            grp.visible = prefs.showFrustums && camView !== cid;
          }

          // Compute live per-camera colored sightlines & detected tag highlights
          const seenBy = new Map<number, number>();
          let rayCount = 0;
          const toTag = new THREE.Vector3();
          const tmpCol = new THREE.Color();
          for (const c of RIG_CAMS) {
            const anchor = camAnchors.get(c.id);
            if (!anchor) continue;
            tmpCol.setHex(c.colorInt);
            anchor.getWorldPosition(tmpCamPos);
            anchor.getWorldQuaternion(tmpQuat);
            tmpCamDir.set(0, 0, 1).applyQuaternion(tmpQuat).normalize();
            for (const [tid, meta] of tagMeta) {
              toTag.subVectors(meta.pos, tmpCamPos);
              const dist = toTag.length();
              if (dist > 0.3 && dist < 7.2) {
                toTag.divideScalar(dist);
                if (tmpCamDir.dot(toTag) > 0.72) {
                  seenBy.set(tid, c.colorInt);
                  if (rayCount < MAX_RAYS) {
                    const base = rayCount * 6;
                    rayPositions[base] = tmpCamPos.x;
                    rayPositions[base + 1] = tmpCamPos.y;
                    rayPositions[base + 2] = tmpCamPos.z;
                    rayPositions[base + 3] = meta.pos.x;
                    rayPositions[base + 4] = meta.pos.y;
                    rayPositions[base + 5] = meta.pos.z;
                    rayColors[base] = tmpCol.r;
                    rayColors[base + 1] = tmpCol.g;
                    rayColors[base + 2] = tmpCol.b;
                    rayColors[base + 3] = tmpCol.r;
                    rayColors[base + 4] = tmpCol.g;
                    rayColors[base + 5] = tmpCol.b;
                    rayCount++;
                  }
                }
              }
            }
          }
          for (const [tid, meta] of tagMeta) {
            const colInt = seenBy.get(tid);
            const det = colInt !== undefined;
            meta.frame.visible = det;
            meta.badge.visible = det;
            if (colInt !== undefined) {
              (meta.frame.material as InstanceType<typeof THREE.LineBasicMaterial>).color.setHex(colInt);
            }
          }
          rayGeo.attributes.position!.needsUpdate = true;
          rayGeo.attributes.color!.needsUpdate = true;
          rayGeo.setDrawRange(0, rayCount * 2);

          if (camView === "cam0" || camView === "cam1") {
            const anchor = camAnchors.get(camView);
            if (anchor) {
              anchor.getWorldPosition(tmpCamPos);
              anchor.getWorldQuaternion(tmpQuat);
              tmpCamDir.set(0, 0, 1).applyQuaternion(tmpQuat);
              tmpLookAt.copy(tmpCamPos).addScaledVector(tmpCamDir, 4.0);
              camera.position.copy(tmpCamPos).addScaledVector(tmpCamDir, 0.06);
              camera.lookAt(tmpLookAt);
            }
          } else if (camView === "top") {
            if (lastCamView !== "top") {
              camera.position.set(FIELD_L / 2, 18.5, FIELD_W / 2 + 0.01);
              controls.target.set(FIELD_L / 2, 0, FIELD_W / 2);
            }
            controls.update();
          } else {
            if (lastCamView !== "orbit") {
              camera.position.set(FIELD_L * 0.5, 11.2, FIELD_W + 7.2);
              controls.target.set(FIELD_L * 0.5, 0.3, FIELD_W * 0.5);
            }
            controls.update();
          }
          lastCamView = camView;

          renderer.render(scene, camera);

          frames++;
          if (now - fpsTimer >= 600) {
            fps = Math.round((frames * 1000) / (now - fpsTimer));
            pose = { x: rx, y: ry, headingDeg: Math.round(heading), visibleTags: Array.from(seenBy.keys()).sort((a, b) => a - b) };
            frames = 0;
            fpsTimer = now;
          }
          raf = requestAnimationFrame(loop);
        };
        raf = requestAnimationFrame(loop);

        teardown = () => {
          cancelAnimationFrame(raf);
          ro.disconnect();
          controls.dispose();
          floorTex.dispose();
          highEnvTex.dispose();
          lowCarpetMat.dispose();
          for (const tex of tagTextures) tex.dispose();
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

<section class="panel fill" style="min-height:0;overflow:hidden" data-workspace="field">
  <div class="ph" style="flex-wrap:wrap">
    <h2>3D Field &amp; AprilTag Pose</h2>
    <span class="chip ok mono">{fps} FPS</span>
    <span class="chip neu mono">X {pose.x.toFixed(2)}m · Y {pose.y.toFixed(2)}m · {pose.headingDeg}°</span>
    <span class="sp"></span>
    <div class="seg" role="radiogroup" aria-label="Camera viewpoint">
      <button type="button" class:on={camView === "orbit"} onclick={() => (camView = "orbit")}>Orbit</button>
      <button type="button" class:on={camView === "top"} onclick={() => (camView = "top")}>Top-Down</button>
      {#each RIG_CAMS as c (c.id)}
        <button type="button" class:on={camView === c.id} onclick={() => (camView = c.id as CamView)}>
          <span class="cam-swatch" style="background:{c.colorHex}"></span>{c.label}
        </button>
      {/each}
    </div>
    <button
      type="button"
      class="btn sm {prefs.showFrustums ? '' : 'quiet'}"
      title="Show or hide camera FOV frustum cones"
      onclick={() => setPref("showFrustums", !prefs.showFrustums)}
    >
      <Icon name={prefs.showFrustums ? "eye" : "eyeOff"} />Frustums
    </button>
    <button
      type="button"
      class="btn sm {showAssets ? 'pri' : 'quiet'}"
      onclick={() => (showAssets = !showAssets)}
    >
      <Icon name="upload" />Field Assets
    </button>
    <PrefsControls showQuality={true} compact={true} />
  </div>

  {#if showAssets}
    <!-- Field Assets Modal (never shifts or shrinks the 3D viewport!) -->
    <div
      class="asset-modal-bg"
      role="dialog"
      aria-modal="true"
      aria-label="Custom 3D Field Assets"
      tabindex="-1"
      onclick={(e) => { if (e.target === e.currentTarget) showAssets = false; }}
      onkeydown={(e) => { if (e.key === "Escape") showAssets = false; }}
    >
      <div class="asset-modal">
        <div class="ph">
          <h2>Field Assets &amp; AprilTag Layout</h2>
          <span class="sp"></span>
          <button type="button" class="btn sm quiet" onclick={() => (showAssets = false)}>Close</button>
        </div>
        <div class="asset-modal-body">
          <div class="faint" style="font-size:12px">
            Active layout: <b class="mono">{activeLayoutName}</b> ({tags.length} tags)
          </div>
          <label class="asset-drop">
            <Icon name="upload" />
            <div>
              <b>Custom 3D Field Model (.glb / .gltf)</b>
              <div class="faint">Overlay an official CAD field mesh on the arena floor</div>
            </div>
            <input type="file" accept=".glb,.gltf" style="display:none" onchange={handleGlbUpload} />
          </label>
          <label class="asset-drop">
            <Icon name="upload" />
            <div>
              <b>Custom Field Floor Map (.png / .jpg / .webp)</b>
              <div class="faint">Replace the top-down arena carpet texture</div>
            </div>
            <input type="file" accept="image/png,image/jpeg,image/webp" style="display:none" onchange={handleFloorMapUpload} />
          </label>
          <label class="asset-drop">
            <Icon name="upload" />
            <div>
              <b>WPILib AprilTag Layout (.json)</b>
              <div class="faint">Load official seasonal tag poses &amp; orientations</div>
            </div>
            <input type="file" accept=".json" style="display:none" onchange={handleTagJsonUpload} />
          </label>
        </div>
      </div>
    </div>
  {/if}

  {#if notice}
    <Notice tone={notice.tone} text={notice.text} style="margin:6px 10px 0" ondismiss={() => (notice = null)} />
  {/if}

  <div class="field-stage">
    {#if webglFailed}
      <div class="empty-box" style="margin:auto">
        <div>WebGL unavailable in this headless renderer. Robot Pose: X {pose.x.toFixed(2)} m, Y {pose.y.toFixed(2)} m ({boardName}).</div>
      </div>
    {:else}
      <div class="three-host" bind:this={hostEl}></div>
      <div class="field-hud mono">
        <div>
          <b>{boardName}</b> · tag36h11 ({tags.length} tags) ·
          <span style="color:var(--ok)">{pose.visibleTags.length > 0 ? `Tracking IDs: ${pose.visibleTags.join(", ")}` : "Scanning…"}</span>
        </div>
        <div class="faint">
          {camView === "cam0" || camView === "cam1" ? "Camera POV (active frustum auto-hidden)" : "Drag: Orbit · Scroll: Zoom · Right-drag: Pan"}
        </div>
      </div>
    {/if}
  </div>
</section>

<style>
  .cam-swatch {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    margin-right: 5px;
    vertical-align: middle;
  }
  .asset-modal-bg {
    position: fixed;
    inset: 0;
    z-index: 95;
    background: rgba(0, 0, 0, 0.56);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }
  .asset-modal {
    width: 100%;
    max-width: 460px;
    background: var(--bg-1, var(--surface));
    border: 1px solid var(--line-2, var(--hairline));
    border-radius: 10px;
    overflow: hidden;
    box-shadow: 0 20px 50px rgba(0, 0, 0, 0.5);
  }
  .asset-modal-body {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .asset-drop {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border-radius: 7px;
    border: 1px dashed var(--line-2, var(--hairline));
    background: var(--inset);
    cursor: pointer;
    font-size: 12px;
    transition: border-color 0.14s ease, background 0.14s ease;
  }
  .asset-drop:hover {
    border-color: var(--accent);
    background: var(--bg-2, var(--surface));
  }
  .field-stage {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    background: var(--inset);
  }
  .three-host {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .three-host :global(canvas) {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }
  .field-hud {
    position: absolute;
    left: 10px;
    bottom: 10px;
    padding: 6px 10px;
    border-radius: 6px;
    border: 1px solid var(--glass-border);
    background: var(--glass-strong);
    font-size: 10.5px;
    pointer-events: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
</style>
