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
  type CoordSpace = "field" | "robot" | "tag";
  type DetectionRow = {
    tagId: number;
    camId: string;
    camLabel: string;
    camColor: string;
    distM: number;
    x: number;
    y: number;
    z: number;
    yawDeg: number;
    pitchDeg: number;
  };

  let camView = $state<CamView>("orbit");
  let coordSpace = $state<CoordSpace>("field");
  let isolatedCamId = $state<string | null>(null);
  let selectedTagId = $state<number | null>(14);
  let detections = $state<DetectionRow[]>([]);
  let webglFailed = $state(false);
  let fps = $state(60);
  let hostEl = $state<HTMLDivElement | null>(null);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let showAssets = $state(false);
  let activeLayoutName = $state("2026 Default (16 tags)");

  let pose = $state({ x: 4.2, y: 3.1, headingDeg: 22, visibleTags: [14, 15, 16] });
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
  // WPILib robot frame: +X forward, +Y left, +Z up; positive yawDeg turns CCW (left), positive pitchDeg tilts UP
  const RIG_CAMS = [
    { id: "cam0", label: "Front-L Raze", colorHex: "#06b6d4", colorInt: 0x06b6d4, x: 0.34, y: 0.22, z: 0.36, yawDeg: 14, pitchDeg: 10 },
    { id: "cam1", label: "Front-R Raze", colorHex: "#f59e0b", colorInt: 0xf59e0b, x: 0.34, y: -0.22, z: 0.36, yawDeg: -14, pitchDeg: 10 },
  ];

  const selectedTag = $derived(tags.find((t) => t.id === selectedTagId) ?? null);

  function updateSelectedTag(patch: Partial<TagDef>) {
    if (selectedTagId === null) return;
    const prevId = selectedTagId;
    tags = tags.map((t) => (t.id === prevId ? { ...t, ...patch } : t));
    if (patch.id !== undefined) selectedTagId = patch.id;
    rebuildTagsFn?.(tags);
  }

  function addNewTag() {
    const maxId = tags.reduce((m, t) => Math.max(m, t.id), 0);
    const created: TagDef = { id: maxId + 1, x: Number(pose.x.toFixed(2)), y: Number(pose.y.toFixed(2)), z: 1.35, yaw: 180 };
    tags = [...tags, created];
    selectedTagId = created.id;
    rebuildTagsFn?.(tags);
  }

  function deleteSelectedTag() {
    if (selectedTagId === null || tags.length <= 1) return;
    tags = tags.filter((t) => t.id !== selectedTagId);
    selectedTagId = tags[0]?.id ?? null;
    rebuildTagsFn?.(tags);
  }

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

        // World Root transforms smoothly across Field Space, Robot Space, and Tag Space
        const worldRoot = new THREE.Group();
        scene.add(worldRoot);

        // Origin Axes helper (subtle in Robot/Tag spaces)
        const originAxes = new THREE.AxesHelper(1.2);
        originAxes.position.y = 0.02;
        originAxes.visible = false;
        scene.add(originAxes);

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
        worldRoot.add(carpet);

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
        worldRoot.add(customFieldGroup);
        applyCustomGlbFn = async (buf: ArrayBuffer) => {
          while (customFieldGroup.children.length > 0) {
            customFieldGroup.remove(customFieldGroup.children[0]!);
          }
          const loader = new GLTFLoader();
          const gltf = await loader.parseAsync(buf, "");
          customFieldGroup.add(gltf.scene);
        };

        // Authentic FRC Driver Station Walls (Diamond-plate kickplate + 3 polycarbonate driver bays + aluminum mullions + alliance LEDs!)
        const makeDiamondPlateTex = () => {
          const c = document.createElement("canvas");
          c.width = 128;
          c.height = 128;
          const ctx = c.getContext("2d")!;
          ctx.fillStyle = "#475569";
          ctx.fillRect(0, 0, 128, 128);
          ctx.fillStyle = "#94a3b8";
          for (let y = 8; y < 128; y += 16) {
            for (let x = 8; x < 128; x += 16) {
              ctx.save();
              ctx.translate(x, y);
              ctx.rotate(((x + y) % 32 === 0 ? 1 : -1) * (Math.PI / 4));
              ctx.fillRect(-5, -1.5, 10, 3);
              ctx.restore();
            }
          }
          const t = new THREE.CanvasTexture(c);
          t.wrapS = THREE.RepeatWrapping;
          t.wrapT = THREE.RepeatWrapping;
          t.repeat.set(16, 1);
          return t;
        };
        const diamondTex = makeDiamondPlateTex();
        const kickMat = new THREE.MeshStandardMaterial({ map: diamondTex, roughness: 0.42, metalness: 0.72 });
        const mullionMat = new THREE.MeshStandardMaterial({ color: 0xcbd5e1, roughness: 0.3, metalness: 0.85 });
        const glassMat = new THREE.MeshPhysicalMaterial({
          color: 0xdbeafe,
          transparent: true,
          opacity: 0.22,
          roughness: 0.08,
          metalness: 0.05,
        });

        const buildDriverStationWall = (xPos: number, allianceColor: number) => {
          const grp = new THREE.Group();
          grp.position.set(xPos, 0, FIELD_W / 2);
          // Diamond-plate steel kickplate (0..0.46m)
          const kick = new THREE.Mesh(new THREE.BoxGeometry(0.08, 0.46, FIELD_W), kickMat);
          kick.position.y = 0.23;
          grp.add(kick);
          // Colored alliance shelf strip
          const shelf = new THREE.Mesh(
            new THREE.BoxGeometry(0.14, 0.1, FIELD_W),
            new THREE.MeshStandardMaterial({ color: allianceColor, emissive: allianceColor, emissiveIntensity: 0.45, roughness: 0.3 }),
          );
          shelf.position.y = 0.51;
          grp.add(shelf);
          // Transparent polycarbonate shield (0.56..1.98m)
          const shield = new THREE.Mesh(new THREE.BoxGeometry(0.03, 1.42, FIELD_W), glassMat);
          shield.position.y = 1.27;
          grp.add(shield);
          // Top aluminum rail + glowing alliance LED strip
          const topRail = new THREE.Mesh(new THREE.BoxGeometry(0.09, 0.08, FIELD_W), mullionMat);
          topRail.position.y = 2.02;
          grp.add(topRail);
          const ledStrip = new THREE.Mesh(
            new THREE.BoxGeometry(0.05, 0.04, FIELD_W - 0.2),
            new THREE.MeshBasicMaterial({ color: allianceColor }),
          );
          ledStrip.position.y = 1.96;
          grp.add(ledStrip);
          // 4 vertical aluminum mullions dividing the 3 FRC Driver Station bays
          for (let i = 0; i <= 3; i++) {
            const zOff = -FIELD_W / 2 + (i / 3) * FIELD_W;
            const post = new THREE.Mesh(new THREE.BoxGeometry(0.09, 2.06, 0.07), mullionMat);
            post.position.set(0, 1.03, zOff);
            grp.add(post);
          }
          return grp;
        };

        worldRoot.add(buildDriverStationWall(-0.06, 0x2563eb));
        worldRoot.add(buildDriverStationWall(FIELD_L + 0.06, 0xdc2626));

        const wallMatSide = new THREE.MeshStandardMaterial({ color: 0x475569, roughness: 0.5, metalness: 0.3 });
        const wTop = new THREE.Mesh(new THREE.BoxGeometry(FIELD_L, 0.48, 0.06), wallMatSide);
        wTop.position.set(FIELD_L / 2, 0.24, -0.03);
        const wBot = new THREE.Mesh(new THREE.BoxGeometry(FIELD_L, 0.48, 0.06), wallMatSide);
        wBot.position.set(FIELD_L / 2, 0.24, FIELD_W + 0.03);
        worldRoot.add(wTop, wBot);

        // Floating AprilTags (ZERO posts!) with click raycasting + live edit support
        const tagsGroup = new THREE.Group();
        worldRoot.add(tagsGroup);
        let tagTextures: InstanceType<typeof THREE.CanvasTexture>[] = [];
        const tagPickables: InstanceType<typeof THREE.Object3D>[] = [];
        const tagMeta = new Map<
          number,
          {
            def: TagDef;
            node: InstanceType<typeof THREE.Group>;
            pos: InstanceType<typeof THREE.Vector3>;
            frame: InstanceType<typeof THREE.LineSegments>;
            selFrame: InstanceType<typeof THREE.LineSegments>;
            badge: InstanceType<typeof THREE.Sprite>;
          }
        >();
        const plateGeo = new THREE.PlaneGeometry(0.22, 0.22);
        const backGeo = new THREE.BoxGeometry(0.24, 0.24, 0.016);
        const backMat = new THREE.MeshStandardMaterial({ color: 0x0f172a, roughness: 0.55, metalness: 0.2 });
        const hiFrameGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.29, 0.29, 0.04));
        const selFrameGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.35, 0.35, 0.06));

        const makeTagBadgeTex = (id: number) => {
          const c = document.createElement("canvas");
          c.width = 128;
          c.height = 56;
          const ctx = c.getContext("2d")!;
          ctx.fillStyle = "rgba(16, 185, 129, 0.94)";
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
          tagPickables.length = 0;
          tagMeta.clear();
          list.forEach((t) => {
            const zWorld = FIELD_W - t.y;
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
            plate.userData = { tagId: t.id };
            const backing = new THREE.Mesh(backGeo, backMat);
            backing.userData = { tagId: t.id };
            const hiFrame = new THREE.LineSegments(
              hiFrameGeo,
              new THREE.LineBasicMaterial({ color: 0x10b981, transparent: true, opacity: 0.95 }),
            );
            hiFrame.visible = false;
            const selFrame = new THREE.LineSegments(
              selFrameGeo,
              new THREE.LineBasicMaterial({ color: 0xe5484d, transparent: true, opacity: 1 }),
            );
            selFrame.visible = false;
            const badgeTex = makeTagBadgeTex(t.id);
            tagTextures.push(badgeTex);
            const badge = new THREE.Sprite(new THREE.SpriteMaterial({ map: badgeTex, transparent: true, depthTest: false }));
            badge.position.set(0, 0.28, 0);
            badge.scale.set(0.42, 0.18, 1);
            badge.visible = false;
            tagNode.add(backing, plate, hiFrame, selFrame, badge);
            tagsGroup.add(tagNode);
            tagPickables.push(plate, backing);
            tagMeta.set(t.id, { def: t, node: tagNode, pos: new THREE.Vector3(t.x, t.z, zWorld), frame: hiFrame, selFrame, badge });
          });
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

        // FIXED FOV Frustum Geometry:
        // ConeGeometry apex starts at +Y, base at -Y -> rotateX(-PI/2) puts apex at -Z, base at +Z ->
        // translate(0, 0, depth/2) puts apex at lens (0, 0, 0) widening along local +Z!
        // Rotating mount around Y by (c.yawDeg + 90) turns local +Z into robot +X (FORWARD!),
        // and rotating around X by (-c.pitchDeg) tilts +Z UP when pitchDeg > 0!
        const frustums = new Map<string, InstanceType<typeof THREE.Group>>();
        const camAnchors = new Map<string, InstanceType<typeof THREE.Group>>();
        const camOutlines = new Map<string, InstanceType<typeof THREE.LineSegments>>();
        const camPickables: InstanceType<typeof THREE.Object3D>[] = [];
        const frustumDepth = 4.6;
        const frustumGeo = new THREE.ConeGeometry(1.75, frustumDepth, 4, 1, true);
        frustumGeo.rotateX(-Math.PI / 2);
        frustumGeo.rotateZ(Math.PI / 4);
        frustumGeo.translate(0, 0, frustumDepth / 2);
        const frustumEdgesGeo = new THREE.EdgesGeometry(frustumGeo);
        const camOutlineGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.115, 0.088, 0.075));

        for (const c of RIG_CAMS) {
          const mount = new THREE.Group();
          mount.position.set(c.x, c.z, -c.y);
          mount.rotation.order = "YXZ";
          mount.rotation.y = ((c.yawDeg + 90) * Math.PI) / 180;
          mount.rotation.x = (-c.pitchDeg * Math.PI) / 180;

          if (razeTemplate) {
            const camModel = razeTemplate.clone(true);
            camModel.scale.setScalar(1.35);
            camModel.traverse((n) => {
              const mesh = n as InstanceType<typeof THREE.Mesh>;
              if (mesh.isMesh) {
                mesh.userData = { camId: c.id };
                camPickables.push(mesh);
                if (mesh.name === "DIFFUSER" || mesh.parent?.name === "DIFFUSER") {
                  mesh.material = new THREE.MeshStandardMaterial({
                    color: 0xffffff,
                    emissive: c.colorInt,
                    emissiveIntensity: 1.15,
                  });
                }
              }
            });
            mount.add(camModel);
          } else {
            const fallbackBox = new THREE.Mesh(
              new THREE.BoxGeometry(0.085, 0.064, 0.055),
              new THREE.MeshStandardMaterial({ color: 0x334155, roughness: 0.4, metalness: 0.45 }),
            );
            fallbackBox.userData = { camId: c.id };
            camPickables.push(fallbackBox);
            mount.add(fallbackBox);
          }

          // Clean borderline-style camera color outline hugging the camera housing (ZERO floating dots!)
          const outline = new THREE.LineSegments(
            camOutlineGeo,
            new THREE.LineBasicMaterial({ color: c.colorInt, transparent: true, opacity: 0.95 }),
          );
          mount.add(outline);
          camOutlines.set(c.id, outline);

          // Ultra-subtle per-camera FOV frustum aligned 100% with camera optical axis (+Z)
          const frustumGrp = new THREE.Group();
          const frustumMesh = new THREE.Mesh(
            frustumGeo,
            new THREE.MeshBasicMaterial({
              color: c.colorInt,
              transparent: true,
              opacity: 0.045,
              side: THREE.DoubleSide,
              depthWrite: false,
            }),
          );
          const frustumLines = new THREE.LineSegments(
            frustumEdgesGeo,
            new THREE.LineBasicMaterial({ color: c.colorInt, transparent: true, opacity: 0.28 }),
          );
          frustumGrp.add(frustumMesh, frustumLines);
          mount.add(frustumGrp);
          frustums.set(c.id, frustumGrp);
          camAnchors.set(c.id, mount);
          robot.add(mount);
        }
        worldRoot.add(robot);

        // Raycaster for clicking AprilTags (Tag Map Editor) or Cameras (Camera Isolation) directly in 3D!
        const raycaster = new THREE.Raycaster();
        const pointerNdc = new THREE.Vector2();
        let downX = 0;
        let downY = 0;
        const onDomDown = (ev: PointerEvent) => {
          downX = ev.clientX;
          downY = ev.clientY;
        };
        const onDomUp = (ev: PointerEvent) => {
          if (Math.hypot(ev.clientX - downX, ev.clientY - downY) > 6) return;
          const rect = renderer.domElement.getBoundingClientRect();
          if (rect.width <= 0 || rect.height <= 0) return;
          pointerNdc.x = ((ev.clientX - rect.left) / rect.width) * 2 - 1;
          pointerNdc.y = -((ev.clientY - rect.top) / rect.height) * 2 + 1;
          raycaster.setFromCamera(pointerNdc, camera);
          const camHits = raycaster.intersectObjects(camPickables, false);
          if (camHits.length > 0) {
            const cid = camHits[0]!.object.userData?.camId as string | undefined;
            if (cid) {
              isolatedCamId = isolatedCamId === cid ? null : cid;
              return;
            }
          }
          const tagHits = raycaster.intersectObjects(tagPickables, false);
          if (tagHits.length > 0) {
            const tid = tagHits[0]!.object.userData?.tagId as number | undefined;
            if (tid !== undefined) {
              selectedTagId = tid;
            }
          }
        };
        renderer.domElement.addEventListener("pointerdown", onDomDown);
        renderer.domElement.addEventListener("pointerup", onDomUp);

        const tmpCamPos = new THREE.Vector3();
        const tmpCamDir = new THREE.Vector3();
        const tmpTagPos = new THREE.Vector3();
        const tmpLookAt = new THREE.Vector3();
        const tmpQuat = new THREE.Quaternion();
        const tmpMat = new THREE.Matrix4();
        const tmpInv = new THREE.Matrix4();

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
        let lastSpace: CoordSpace = coordSpace;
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

          const t = now * 0.00032;
          const rx = 3.2 + Math.cos(t) * 1.1;
          const ry = 4.1 + Math.sin(t * 1.2) * 0.9;
          const heading = liveImuYaw !== 0 ? liveImuYaw : 8 + Math.sin(t * 0.9) * 28;
          robot.position.set(rx, 0, FIELD_W - ry);
          robot.rotation.y = (heading * Math.PI) / 180;

          // Apply 3 Coordinate Spaces (`field` | `robot` | `tag`) via worldRoot inverse transform
          originAxes.visible = coordSpace !== "field";
          if (coordSpace === "field") {
            worldRoot.position.set(0, 0, 0);
            worldRoot.rotation.set(0, 0, 0);
            worldRoot.scale.set(1, 1, 1);
            worldRoot.matrixAutoUpdate = true;
            worldRoot.updateMatrixWorld(true);
          } else if (coordSpace === "robot") {
            worldRoot.matrixAutoUpdate = false;
            robot.updateMatrix();
            tmpInv.copy(robot.matrix).invert();
            worldRoot.matrix.copy(tmpInv);
            worldRoot.matrixWorldNeedsUpdate = true;
            worldRoot.updateMatrixWorld(true);
          } else {
            const targetTag = tagMeta.get(selectedTagId ?? 14) ?? tagMeta.values().next().value;
            if (targetTag) {
              worldRoot.matrixAutoUpdate = false;
              targetTag.node.updateMatrix();
              tmpMat.copy(targetTag.node.matrix);
              tmpInv.copy(tmpMat).invert();
              worldRoot.matrix.copy(tmpInv);
              worldRoot.matrixWorldNeedsUpdate = true;
              worldRoot.updateMatrixWorld(true);
            }
          }

          for (const [cid, grp] of frustums) {
            const isolatedOut = isolatedCamId !== null && isolatedCamId !== cid;
            grp.visible = prefs.showFrustums && camView !== cid && !isolatedOut;
            const outl = camOutlines.get(cid);
            if (outl) {
              (outl.material as InstanceType<typeof THREE.LineBasicMaterial>).opacity = isolatedOut ? 0.18 : 0.95;
            }
          }

          // Compute live per-camera colored sightlines & detected tag highlights (respecting Camera Isolation!)
          const seenBy = new Map<number, number>();
          const frameDets: DetectionRow[] = [];
          let rayCount = 0;
          const toTag = new THREE.Vector3();
          const tmpCol = new THREE.Color();
          for (const c of RIG_CAMS) {
            if (isolatedCamId !== null && isolatedCamId !== c.id) continue;
            const anchor = camAnchors.get(c.id);
            if (!anchor) continue;
            tmpCol.setHex(c.colorInt);
            anchor.getWorldPosition(tmpCamPos);
            anchor.getWorldQuaternion(tmpQuat);
            tmpCamDir.set(0, 0, 1).applyQuaternion(tmpQuat).normalize();
            for (const [tid, meta] of tagMeta) {
              meta.node.getWorldPosition(tmpTagPos);
              toTag.subVectors(tmpTagPos, tmpCamPos);
              const dist = toTag.length();
              if (dist > 0.3 && dist < 8.5) {
                toTag.divideScalar(dist);
                const dot = tmpCamDir.dot(toTag);
                if (dot > 0.64) {
                  seenBy.set(tid, c.colorInt);
                  const dx = meta.def.x - rx;
                  const dy = meta.def.y - ry;
                  const dz = meta.def.z - c.z;
                  const relYaw = ((Math.atan2(dy, dx) * 180) / Math.PI) - heading;
                  const normYaw = ((relYaw + 540) % 360) - 180;
                  const pitch = (Math.atan2(dz, Math.hypot(dx, dy)) * 180) / Math.PI;
                  frameDets.push({
                    tagId: tid,
                    camId: c.id,
                    camLabel: c.label,
                    camColor: c.colorHex,
                    distM: dist,
                    x: meta.def.x,
                    y: meta.def.y,
                    z: meta.def.z,
                    yawDeg: normYaw,
                    pitchDeg: pitch,
                  });
                  if (rayCount < MAX_RAYS) {
                    const base = rayCount * 6;
                    rayPositions[base] = tmpCamPos.x;
                    rayPositions[base + 1] = tmpCamPos.y;
                    rayPositions[base + 2] = tmpCamPos.z;
                    rayPositions[base + 3] = tmpTagPos.x;
                    rayPositions[base + 4] = tmpTagPos.y;
                    rayPositions[base + 5] = tmpTagPos.z;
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
            meta.selFrame.visible = tid === selectedTagId;
            meta.badge.visible = det || tid === selectedTagId;
            if (colInt !== undefined) {
              (meta.frame.material as InstanceType<typeof THREE.LineBasicMaterial>).color.setHex(colInt);
            }
          }
          rayGeo.attributes.position!.needsUpdate = true;
          rayGeo.attributes.color!.needsUpdate = true;
          rayGeo.setDrawRange(0, rayCount * 2);

          if (lastSpace !== coordSpace) {
            lastSpace = coordSpace;
            if (coordSpace === "robot") {
              camera.position.set(-2.6, 2.2, 2.6);
              controls.target.set(0.8, 0.35, 0);
            } else if (coordSpace === "tag") {
              camera.position.set(0, 1.3, 3.8);
              controls.target.set(0, 0, 0);
            } else {
              camera.position.set(FIELD_L * 0.42, 9.5, FIELD_W + 5.8);
              controls.target.set(FIELD_L * 0.45, 0.3, FIELD_W * 0.5);
            }
          }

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
              const cx = coordSpace === "field" ? FIELD_L / 2 : 0;
              const cz = coordSpace === "field" ? FIELD_W / 2 : 0;
              camera.position.set(cx, 17.5, cz + 0.01);
              controls.target.set(cx, 0, cz);
            }
            controls.update();
          } else {
            if (lastCamView !== "orbit") {
              if (coordSpace === "field") {
                camera.position.set(FIELD_L * 0.42, 9.5, FIELD_W + 5.8);
                controls.target.set(FIELD_L * 0.45, 0.3, FIELD_W * 0.5);
              } else {
                camera.position.set(-2.6, 2.2, 2.6);
                controls.target.set(0, 0.3, 0);
              }
            }
            controls.update();
          }
          lastCamView = camView;

          renderer.render(scene, camera);

          frames++;
          if (now - fpsTimer >= 450) {
            fps = Math.round((frames * 1000) / (now - fpsTimer));
            pose = { x: rx, y: ry, headingDeg: Math.round(heading), visibleTags: Array.from(seenBy.keys()).sort((a, b) => a - b) };
            detections = frameDets.sort((a, b) => a.distM - b.distM);
            frames = 0;
            fpsTimer = now;
          }
          raf = requestAnimationFrame(loop);
        };
        raf = requestAnimationFrame(loop);

        teardown = () => {
          cancelAnimationFrame(raf);
          renderer.domElement.removeEventListener("pointerdown", onDomDown);
          renderer.domElement.removeEventListener("pointerup", onDomUp);
          ro.disconnect();
          controls.dispose();
          floorTex.dispose();
          diamondTex.dispose();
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
  <div class="ph field-ph">
    <h2>3D Field &amp; AprilTag Pose</h2>
    <span class="chip ok mono">{fps} FPS</span>
    <span class="chip neu mono">X {pose.x.toFixed(2)}m · Y {pose.y.toFixed(2)}m · {pose.headingDeg}°</span>
    <span class="sp"></span>
    <div class="seg" role="radiogroup" aria-label="Coordinate space" data-coord-space>
      <button type="button" class:on={coordSpace === "field"} onclick={() => (coordSpace = "field")}>Field Space</button>
      <button type="button" class:on={coordSpace === "robot"} onclick={() => (coordSpace = "robot")}>Robot Space</button>
      <button type="button" class:on={coordSpace === "tag"} onclick={() => (coordSpace = "tag")}>Tag Space</button>
    </div>
    <div class="seg" role="radiogroup" aria-label="Camera viewpoint">
      <button type="button" class:on={camView === "orbit"} onclick={() => (camView = "orbit")}>Orbit</button>
      <button type="button" class:on={camView === "top"} onclick={() => (camView = "top")}>Top</button>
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
      <Icon name="upload" />Assets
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

  <div class="field-split">
    <div class="field-stage">
      {#if webglFailed}
        <div class="empty-box" style="margin:auto">
          <div>WebGL unavailable in this headless renderer. Robot Pose: X {pose.x.toFixed(2)} m, Y {pose.y.toFixed(2)} m ({boardName}).</div>
        </div>
      {:else}
        <div class="three-host" bind:this={hostEl}></div>
        <div class="field-hud mono">
          <div>
            <b>{boardName}</b> · {coordSpace.toUpperCase()} SPACE · tag36h11 ({tags.length} tags) ·
            <span style="color:var(--ok)">{pose.visibleTags.length > 0 ? `Tracking IDs: ${pose.visibleTags.join(", ")}` : "Scanning…"}</span>
          </div>
          <div class="faint">
            Click any camera to isolate · Click any AprilTag to edit pose · Drag: Orbit · Scroll: Zoom
          </div>
        </div>
      {/if}
    </div>

    <!-- Right Dock: Camera Isolation + Interactive Tag Map Editor + Live Detections Table -->
    <aside class="field-dock">
      <!-- Camera Isolation -->
      <div class="fd-sec">
        <div class="fd-head">
          <b>Cameras</b>
          {#if isolatedCamId}
            <button type="button" class="btn sm quiet" onclick={() => (isolatedCamId = null)}>Show All</button>
          {/if}
        </div>
        <div class="cam-iso-list">
          {#each RIG_CAMS as c (c.id)}
            {@const isIso = isolatedCamId === c.id}
            <button
              type="button"
              class="cam-iso-btn"
              class:on={isIso}
              class:dim={isolatedCamId !== null && !isIso}
              onclick={() => (isolatedCamId = isIso ? null : c.id)}
            >
              <span class="cam-ring" style="border-color:{c.colorHex}"></span>
              <span>{c.label}</span>
              <span class="sp"></span>
              <span class="faint mono">{isIso ? "Isolated" : `${c.yawDeg > 0 ? "+" : ""}${c.yawDeg}°`}</span>
            </button>
          {/each}
        </div>
      </div>

      <!-- Interactive AprilTag Map Editor -->
      <div class="fd-sec" data-tag-editor>
        <div class="fd-head">
          <b>Tag Map Editor</b>
          <span class="sp"></span>
          <button type="button" class="btn sm quiet" onclick={addNewTag}><Icon name="plus" />Tag</button>
        </div>
        {#if selectedTag}
          <div class="tag-grid">
            <label class="tf">
              <span>Tag ID</span>
              <input
                class="inp mono"
                type="number"
                min="1"
                max="587"
                value={selectedTag.id}
                onchange={(e) => updateSelectedTag({ id: Math.max(1, Number((e.currentTarget as HTMLInputElement).value) || selectedTag.id) })}
              />
            </label>
            <label class="tf">
              <span>Yaw (°)</span>
              <input
                class="inp mono"
                type="number"
                step="5"
                value={selectedTag.yaw}
                onchange={(e) => updateSelectedTag({ yaw: Number((e.currentTarget as HTMLInputElement).value) || 0 })}
              />
            </label>
            <label class="tf">
              <span>X (m)</span>
              <input
                class="inp mono"
                type="number"
                step="0.05"
                value={selectedTag.x}
                onchange={(e) => updateSelectedTag({ x: Number((e.currentTarget as HTMLInputElement).value) || 0 })}
              />
            </label>
            <label class="tf">
              <span>Y (m)</span>
              <input
                class="inp mono"
                type="number"
                step="0.05"
                value={selectedTag.y}
                onchange={(e) => updateSelectedTag({ y: Number((e.currentTarget as HTMLInputElement).value) || 0 })}
              />
            </label>
            <label class="tf">
              <span>Z (m)</span>
              <input
                class="inp mono"
                type="number"
                step="0.05"
                value={selectedTag.z}
                onchange={(e) => updateSelectedTag({ z: Number((e.currentTarget as HTMLInputElement).value) || 0 })}
              />
            </label>
            <div style="display:flex;align-items:flex-end">
              <button type="button" class="btn sm danger" style="width:100%" onclick={deleteSelectedTag}>
                <Icon name="trash" />Del
              </button>
            </div>
          </div>
        {:else}
          <div class="faint" style="font-size:11px">Click any floating AprilTag in 3D to edit its ID or position.</div>
        {/if}
      </div>

      <!-- Live Detections Table -->
      <div class="fd-sec fd-grow" data-detections-table>
        <div class="fd-head">
          <b>Live Detections</b>
          <span class="chip ok mono">{detections.length}</span>
        </div>
        <div class="det-list mono">
          <div class="det-r det-hd">
            <span>Tag</span><span>Cam</span><span>Dist</span><span>X / Y / Z</span><span>Y / P</span>
          </div>
          {#each detections as d (`${d.camId}-${d.tagId}`)}
            <button
              type="button"
              class="det-r det-btn"
              class:det-sel={selectedTagId === d.tagId}
              onclick={() => (selectedTagId = d.tagId)}
            >
              <b>#{d.tagId}</b>
              <span class="det-cam"><span class="cam-swatch" style="background:{d.camColor}"></span>{d.camId}</span>
              <span>{d.distM.toFixed(2)}m</span>
              <span>{d.x.toFixed(1)},{d.y.toFixed(1)},{d.z.toFixed(1)}</span>
              <span>{d.yawDeg.toFixed(0)}°/{d.pitchDeg.toFixed(0)}°</span>
            </button>
          {:else}
            <div class="faint" style="padding:10px 4px;font-size:10.5px">No tags currently inside camera frustums.</div>
          {/each}
        </div>
      </div>
    </aside>
  </div>
</section>

<style>
  .field-ph {
    height: auto;
    min-height: 36px;
    padding: 6px 12px;
    flex-wrap: wrap;
    gap: 6px;
  }
  .field-split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 292px;
  }
  @media (max-width: 960px) {
    .field-split {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(300px, 1fr) 230px;
    }
  }
  .field-dock {
    border-left: 1px solid var(--hairline);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
  }
  .fd-sec {
    padding: 9px 10px;
    border-bottom: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .fd-sec.fd-grow {
    flex: 1;
    min-height: 0;
    border-bottom: none;
  }
  .fd-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
  }
  .cam-iso-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .cam-iso-btn {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 5px 8px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg);
    font-size: 11.5px;
    cursor: pointer;
  }
  .cam-iso-btn.on {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .cam-iso-btn.dim {
    opacity: 0.45;
  }
  .cam-ring {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    border: 2px solid;
    flex-shrink: 0;
  }
  .tag-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }
  .tf {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 10px;
    color: var(--fg-faint);
  }
  .det-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 10px;
    overflow-y: auto;
  }
  .det-r {
    display: grid;
    grid-template-columns: 34px 52px 44px 1fr 54px;
    gap: 4px;
    align-items: center;
    padding: 4px 5px;
    border-radius: 4px;
  }
  .det-hd {
    color: var(--fg-faint);
    text-transform: uppercase;
    font-size: 9px;
    border-bottom: 1px solid var(--hairline);
  }
  .det-btn {
    border: 1px solid transparent;
    background: var(--glass);
    color: var(--fg);
    cursor: pointer;
    text-align: left;
  }
  .det-btn:hover,
  .det-btn.det-sel {
    border-color: var(--accent);
  }
  .det-cam {
    display: inline-flex;
    align-items: center;
  }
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
    background: var(--bg-1, var(--glass));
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
    background: var(--bg-2, var(--glass));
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
