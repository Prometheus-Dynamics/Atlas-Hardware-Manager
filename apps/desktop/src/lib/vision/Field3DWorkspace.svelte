<script lang="ts">
  // 60 FPS WebGL 3D Localization & Spatial Map Workspace:
  // - Calibrated PBR 3-point lighting (Key + soft PCF shadows, cool Fill, crimson Rim, Hemisphere, RoomEnvironment PMREM)
  // - Strict Coordinate Spaces:
  //   * Field Space: full FRC 2026 arena, fixed AprilTags, moving swerve robot + camera frustums & rays
  //   * Robot Space: FRC field hidden, reference GridHelper + shadow catcher at (0,0,0), robot fixed at (0,0,0) facing +X,
  //                  detected AprilTags transformed live into robot local frame with glowing detection rays
  //   * Tag Space:   FRC field hidden, reference GridHelper + shadow catcher at (0,0,0), focused AprilTag fixed at (0,0,0)
  //                  facing +X with crisp local RGB axes, moving robot + detection rays transformed into tag local frame
  // - Dedicated Tag Map Editor Mode:
  //   * Interactive Three.js TransformControls 3D Gizmo (Translate [T] / Rotate [R]) two-way synced with editable tag table
  //   * WPILib AprilTagFieldLayout JSON & simple JSON Import / Export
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
  type WorkspaceMode = "live" | "editor";
  type GizmoMode = "translate" | "rotate";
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

  let workspaceMode = $state<WorkspaceMode>("live");
  let gizmoMode = $state<GizmoMode>("translate");
  let camView = $state<CamView>("orbit");
  let coordSpace = $state<CoordSpace>("field");
  let isolatedCamId = $state<string | null>(null);
  let selectedTagId = $state<number | null>(14);
  let focusedTagId = $state<number>(14);
  let detections = $state<DetectionRow[]>([]);
  let webglFailed = $state(false);
  let fps = $state(60);
  let hostEl = $state<HTMLDivElement | null>(null);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let showAssets = $state(false);
  let activeLayoutName = $state("2026 Default");

  let pose = $state({ x: 4.2, y: 3.1, headingDeg: 22, visibleTags: [14, 15, 16] as number[] });
  let robotInTagPose = $state({ x: 0, y: 0, z: 0, distM: 0 });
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

  let tags = $state<TagDef[]>(DEFAULT_TAGS.map((t) => ({ ...t })));

  // Multi-camera rig with distinct per-camera accent colors (Cam 0 = Cyan, Cam 1 = Amber)
  // WPILib robot frame: +X forward, +Y left, +Z up; positive yawDeg turns CCW (left), positive pitchDeg tilts UP
  const RIG_CAMS = [
    { id: "cam0", label: "Front-L Raze", colorHex: "#06b6d4", colorInt: 0x06b6d4, x: 0.34, y: 0.22, z: 0.36, yawDeg: 14, pitchDeg: 10 },
    { id: "cam1", label: "Front-R Raze", colorHex: "#f59e0b", colorInt: 0xf59e0b, x: 0.34, y: -0.22, z: 0.36, yawDeg: -14, pitchDeg: 10 },
  ];

  const selectedTag = $derived(tags.find((t) => t.id === selectedTagId) ?? null);
  const focusedTag = $derived(tags.find((t) => t.id === focusedTagId) ?? tags[0] ?? null);
  const visibleTagSet = $derived(new Set(pose.visibleTags));

  // Dynamic 3D scene hooks populated once Three.js initializes
  let applyFloorImageFn: ((url: string) => void) | null = null;
  let applyCustomGlbFn: ((buf: ArrayBuffer, name: string) => Promise<void>) | null = null;
  let rebuildTagsFn: ((list: TagDef[]) => void) | null = null;
  let syncTagTransformFn: ((tag: TagDef) => void) | null = null;
  let focusTagIn3DFn: ((id: number) => void) | null = null;
  let reframeTagSpaceFn: (() => void) | null = null;

  function round2(v: number): number {
    return Math.round(v * 100) / 100;
  }

  function round1(v: number): number {
    return Math.round(v * 10) / 10;
  }

  function normYawDeg(deg: number): number {
    const n = ((((deg + 180) % 360) + 360) % 360) - 180;
    return n === -180 ? 180 : round1(n);
  }

  function setWorkspaceMode(next: WorkspaceMode) {
    workspaceMode = next;
    if (next === "editor") {
      if (camView === "cam0" || camView === "cam1") camView = "orbit";
      if (selectedTagId === null || !tags.some((t) => t.id === selectedTagId)) {
        selectedTagId = tags[0]?.id ?? null;
      }
    }
  }

  function setCoordSpace(next: CoordSpace) {
    coordSpace = next;
    if (next === "tag") {
      if (!tags.some((t) => t.id === focusedTagId)) {
        focusedTagId = pose.visibleTags[0] ?? selectedTagId ?? tags[0]?.id ?? 1;
      }
    }
  }

  function selectTag(id: number, focusCamera = false) {
    selectedTagId = id;
    if (coordSpace === "tag") {
      focusedTagId = id;
      reframeTagSpaceFn?.();
    }
    if (focusCamera) {
      focusTagIn3DFn?.(id);
    }
  }

  function updateTag(targetId: number, patch: Partial<TagDef>) {
    const existing = tags.find((t) => t.id === targetId);
    if (!existing) return;
    const nextId = patch.id !== undefined ? Math.max(1, Math.min(587, Math.round(patch.id))) : existing.id;
    // Prevent duplicate tag ID collisions when editing ID
    if (nextId !== targetId && tags.some((t) => t.id === nextId)) {
      notice = { tone: "err", text: `Tag #${nextId} already exists in this map.` };
      return;
    }
    const updated: TagDef = {
      id: nextId,
      x: patch.x !== undefined && Number.isFinite(patch.x) ? round2(patch.x) : existing.x,
      y: patch.y !== undefined && Number.isFinite(patch.y) ? round2(patch.y) : existing.y,
      z: patch.z !== undefined && Number.isFinite(patch.z) ? Math.max(0.05, round2(patch.z)) : existing.z,
      yaw: patch.yaw !== undefined && Number.isFinite(patch.yaw) ? normYawDeg(patch.yaw) : existing.yaw,
    };
    tags = tags.map((t) => (t.id === targetId ? updated : t));
    if (nextId !== targetId) {
      if (selectedTagId === targetId) selectedTagId = nextId;
      if (focusedTagId === targetId) focusedTagId = nextId;
      rebuildTagsFn?.(tags);
    } else {
      syncTagTransformFn?.(updated);
    }
  }

  function addNewTag() {
    const maxId = tags.reduce((m, t) => Math.max(m, t.id), 0);
    const created: TagDef = {
      id: Math.min(587, maxId + 1),
      x: round2(FIELD_L / 2),
      y: round2(FIELD_W / 2),
      z: 1.35,
      yaw: 180,
    };
    tags = [...tags, created];
    selectedTagId = created.id;
    rebuildTagsFn?.(tags);
    if (workspaceMode === "editor") {
      focusTagIn3DFn?.(created.id);
    }
    notice = { tone: "ok", text: `Added AprilTag #${created.id} at field center.` };
  }

  function deleteTag(targetId: number) {
    if (tags.length <= 1) {
      notice = { tone: "info", text: "Map must retain at least one AprilTag." };
      return;
    }
    tags = tags.filter((t) => t.id !== targetId);
    if (selectedTagId === targetId) selectedTagId = tags[0]?.id ?? null;
    if (focusedTagId === targetId) focusedTagId = tags[0]?.id ?? 1;
    rebuildTagsFn?.(tags);
  }

  function exportTagJson() {
    const payload = {
      tags: tags.map((t) => {
        const halfRad = ((t.yaw * Math.PI) / 180) / 2;
        return {
          ID: t.id,
          pose: {
            translation: {
              x: Number(t.x.toFixed(4)),
              y: Number(t.y.toFixed(4)),
              z: Number(t.z.toFixed(4)),
            },
            rotation: {
              quaternion: {
                W: Number(Math.cos(halfRad).toFixed(6)),
                X: 0,
                Y: 0,
                Z: Number(Math.sin(halfRad).toFixed(6)),
              },
            },
          },
        };
      }),
      field: {
        length: FIELD_L,
        width: FIELD_W,
      },
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "apriltag-field-layout.json";
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
    notice = { tone: "ok", text: `Exported WPILib AprilTagFieldLayout (${tags.length} tags).` };
  }

  function makeProceduralFieldFloor(): HTMLCanvasElement {
    const c = document.createElement("canvas");
    c.width = 2048;
    c.height = 1024;
    const ctx = c.getContext("2d")!;
    // Crisp dark-slate arena carpet
    ctx.fillStyle = "#343e4f";
    ctx.fillRect(0, 0, c.width, c.height);

    // Subtle woven carpet texture
    ctx.fillStyle = "rgba(255,255,255,0.032)";
    for (let y = 0; y < c.height; y += 6) {
      ctx.fillRect(0, y, c.width, 2);
    }
    ctx.fillStyle = "rgba(0,0,0,0.035)";
    for (let x = 0; x < c.width; x += 10) {
      ctx.fillRect(x, 0, 2, c.height);
    }

    // Meter grid lines
    const pxPerM = c.width / FIELD_L;
    ctx.strokeStyle = "rgba(226,232,240,0.085)";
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
    ctx.fillStyle = "rgba(37, 99, 235, 0.13)";
    ctx.fillRect(0, 0, wingW, c.height);
    ctx.fillStyle = "rgba(220, 38, 38, 0.13)";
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

    ctx.strokeStyle = "rgba(241,245,249,0.52)";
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
    ctx.fillStyle = "rgba(96, 165, 250, 0.34)";
    ctx.fillText("BLUE ALLIANCE", wingW * 0.44, c.height - 64);
    ctx.fillStyle = "rgba(248, 113, 113, 0.34)";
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

  type RawTagEntry = {
    ID?: number;
    id?: number;
    pose?: {
      translation?: { x?: number; y?: number; z?: number };
      rotation?: {
        quaternion?: {
          W?: number;
          X?: number;
          Y?: number;
          Z?: number;
          w?: number;
          x?: number;
          y?: number;
          z?: number;
        };
      };
    };
    x?: number;
    y?: number;
    z?: number;
    yaw?: number;
  };

  async function handleTagJsonUpload(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      const raw = JSON.parse(await file.text()) as
        | { tags?: RawTagEntry[]; field?: { length?: number; width?: number } }
        | RawTagEntry[];
      const items: RawTagEntry[] = Array.isArray(raw) ? raw : raw.tags ?? [];
      const parsed: TagDef[] = [];
      const seenIds = new Set<number>();
      for (const item of items) {
        const id = item.ID ?? item.id;
        if (typeof id !== "number" || !Number.isFinite(id)) continue;
        const intId = Math.max(1, Math.round(id));
        if (seenIds.has(intId)) continue;
        seenIds.add(intId);
        if (item.pose?.translation) {
          const { x = 0, y = 0, z = 1.2 } = item.pose.translation;
          const q = item.pose.rotation?.quaternion;
          let yaw = 0;
          if (q) {
            const w = q.W ?? q.w ?? 1;
            const qx = q.X ?? q.x ?? 0;
            const qy = q.Y ?? q.y ?? 0;
            const qz = q.Z ?? q.z ?? 0;
            yaw = (Math.atan2(2 * (w * qz + qx * qy), 1 - 2 * (qy * qy + qz * qz)) * 180) / Math.PI;
          }
          parsed.push({ id: intId, x: round2(x), y: round2(y), z: Math.max(0.05, round2(z)), yaw: normYawDeg(yaw) });
        } else if (typeof item.x === "number" && typeof item.y === "number") {
          parsed.push({
            id: intId,
            x: round2(item.x),
            y: round2(item.y),
            z: Math.max(0.05, round2(item.z ?? 1.2)),
            yaw: normYawDeg(item.yaw ?? 0),
          });
        }
      }
      if (parsed.length === 0) throw new Error("No valid AprilTag entries found in JSON.");
      tags = parsed;
      selectedTagId = parsed[0]?.id ?? null;
      focusedTagId = parsed[0]?.id ?? 1;
      activeLayoutName = file.name.replace(/\.json$/i, "");
      rebuildTagsFn?.(parsed);
      notice = { tone: "ok", text: `Imported ${parsed.length} AprilTags from ${file.name}.` };
    } catch (e) {
      notice = { tone: "err", text: `Tag layout import error: ${e instanceof Error ? e.message : String(e)}` };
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

    const onKeyDown = (ev: KeyboardEvent) => {
      if (workspaceMode !== "editor" || showAssets) return;
      if (ev.metaKey || ev.ctrlKey || ev.altKey) return;
      const target = ev.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT")) {
        return;
      }
      if (ev.key === "t" || ev.key === "T") {
        gizmoMode = "translate";
      } else if (ev.key === "r" || ev.key === "R") {
        gizmoMode = "rotate";
      }
    };
    window.addEventListener("keydown", onKeyDown);

    void (async () => {
      try {
        const THREE = await import("three");
        const { OrbitControls } = await import("three/examples/jsm/controls/OrbitControls.js");
        const { TransformControls } = await import("three/examples/jsm/controls/TransformControls.js");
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
        renderer.setClearColor(0x171d28, 1);
        renderer.toneMapping = THREE.ACESFilmicToneMapping;
        renderer.toneMappingExposure = 1.24;
        renderer.shadowMap.enabled = prefs.quality3d !== "low";
        renderer.shadowMap.type = THREE.PCFSoftShadowMap;
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        scene.fog = new THREE.Fog(0x171d28, 34, 82);
        const pmrem = new THREE.PMREMGenerator(renderer);
        const envTex = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
        pmrem.dispose();

        const camera = new THREE.PerspectiveCamera(46, 1, 0.06, 95);
        camera.position.set(FIELD_L * 0.44, 10.2, FIELD_W + 6.4);

        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.dampingFactor = 0.08;
        controls.target.set(FIELD_L * 0.48, 0.3, FIELD_W * 0.5);
        controls.maxPolarAngle = Math.PI * 0.49;

        // Calibrated PBR Studio Lighting:
        // 1. Balanced HemisphereLight (cool overhead sky + deep slate floor bounce)
        const hemiLight = new THREE.HemisphereLight(0xeef4ff, 0x1c2536, 0.85);
        scene.add(hemiLight);

        // 2. Key DirectionalLight with calibrated soft PCF shadows
        const keyLight = new THREE.DirectionalLight(0xfff7ed, 2.5);
        keyLight.position.set(FIELD_L * 0.36, 16.0, FIELD_W * 0.5 + 8.5);
        keyLight.target.position.set(FIELD_L * 0.5, 0, FIELD_W * 0.5);
        keyLight.castShadow = prefs.quality3d !== "low";
        keyLight.shadow.mapSize.set(prefs.quality3d === "high" ? 2048 : 1024, prefs.quality3d === "high" ? 2048 : 1024);
        keyLight.shadow.camera.near = 1;
        keyLight.shadow.camera.far = 48;
        keyLight.shadow.camera.left = -11;
        keyLight.shadow.camera.right = 11;
        keyLight.shadow.camera.top = 7.5;
        keyLight.shadow.camera.bottom = -7.5;
        keyLight.shadow.bias = -0.0004;
        keyLight.shadow.normalBias = 0.024;
        keyLight.shadow.radius = 2.6;
        scene.add(keyLight);
        scene.add(keyLight.target);

        // 3. Cool Fill DirectionalLight (opposite side, soft shadow lift)
        const fillLight = new THREE.DirectionalLight(0x9ec5fe, 0.92);
        fillLight.position.set(FIELD_L * 0.85, 9.0, -7.5);
        scene.add(fillLight);

        // 4. Warm Crimson-Tinted Rim Accent Light (highlights anodized bevels & swerve contours)
        const rimLight = new THREE.DirectionalLight(0xff787d, 0.72);
        rimLight.position.set(-5.5, 6.5, -5.0);
        scene.add(rimLight);

        // Reference floor GridHelper + subtle ShadowMaterial ground shadow catcher (visible ONLY in Robot & Tag spaces)
        const refGrid = new THREE.GridHelper(18, 36, 0x4b5c78, 0x253044);
        const gridMats = Array.isArray(refGrid.material) ? refGrid.material : [refGrid.material];
        for (const gm of gridMats) {
          gm.transparent = true;
          gm.opacity = 0.62;
        }
        refGrid.visible = false;
        scene.add(refGrid);

        const shadowCatcherMat = new THREE.ShadowMaterial({ color: 0x03060c, opacity: 0.42, transparent: true });
        const shadowCatcher = new THREE.Mesh(new THREE.PlaneGeometry(24, 24), shadowCatcherMat);
        shadowCatcher.rotation.x = -Math.PI / 2;
        shadowCatcher.position.y = 0.001;
        shadowCatcher.receiveShadow = true;
        shadowCatcher.visible = false;
        scene.add(shadowCatcher);

        // Crisp Local RGB Origin Axes (visible in Robot Space & Tag Space at strict (0, 0, 0))
        const originAxes = new THREE.AxesHelper(0.95);
        originAxes.position.set(0, 0.012, 0);
        originAxes.visible = false;
        scene.add(originAxes);

        // World Root transforms smoothly across Field Space, Robot Space, and Tag Space
        const worldRoot = new THREE.Group();
        scene.add(worldRoot);

        // Dedicated Field Group (STRICTLY hidden in Robot Space & Tag Space!)
        const fieldGroup = new THREE.Group();
        worldRoot.add(fieldGroup);

        // Procedural FRC Field Floor Map
        const floorTex = new THREE.CanvasTexture(makeProceduralFieldFloor());
        floorTex.colorSpace = THREE.SRGBColorSpace;
        floorTex.anisotropy = 4;
        const carpetMat = new THREE.MeshStandardMaterial({ map: floorTex, roughness: 0.88, metalness: 0.03 });
        const lowCarpetMat = new THREE.MeshBasicMaterial({ color: 0x2b323e });
        const carpet = new THREE.Mesh(
          new THREE.PlaneGeometry(FIELD_L, FIELD_W),
          carpetMat as InstanceType<typeof THREE.Material>,
        );
        carpet.rotation.x = -Math.PI / 2;
        carpet.position.set(FIELD_L / 2, 0, FIELD_W / 2);
        carpet.receiveShadow = true;
        fieldGroup.add(carpet);

        // Custom Field GLB group (child of fieldGroup so it also hides in Robot/Tag spaces)
        const customFieldGroup = new THREE.Group();
        fieldGroup.add(customFieldGroup);
        applyCustomGlbFn = async (buf: ArrayBuffer) => {
          while (customFieldGroup.children.length > 0) {
            customFieldGroup.remove(customFieldGroup.children[0]!);
          }
          const loader = new GLTFLoader();
          const gltf = await loader.parseAsync(buf, "");
          customFieldGroup.add(gltf.scene);
        };

        // Authentic FRC Driver Station Walls (Diamond-plate kickplate + polycarbonate bays + anodized mullions + alliance LEDs)
        const makeDiamondPlateTex = () => {
          const c = document.createElement("canvas");
          c.width = 128;
          c.height = 128;
          const ctx = c.getContext("2d")!;
          ctx.fillStyle = "#3f4c5e";
          ctx.fillRect(0, 0, 128, 128);
          ctx.fillStyle = "#9fb0c7";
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
        const kickMat = new THREE.MeshStandardMaterial({ map: diamondTex, roughness: 0.34, metalness: 0.82 });
        const mullionMat = new THREE.MeshStandardMaterial({ color: 0xd8e1ed, roughness: 0.24, metalness: 0.9 });
        const darkAnodizedMat = new THREE.MeshPhysicalMaterial({
          color: 0x1e293b,
          roughness: 0.3,
          metalness: 0.82,
          clearcoat: 0.24,
          clearcoatRoughness: 0.32,
        });
        const glassMat = new THREE.MeshPhysicalMaterial({
          color: 0xdbeafe,
          transparent: true,
          opacity: 0.2,
          roughness: 0.06,
          metalness: 0.05,
          clearcoat: 0.9,
          clearcoatRoughness: 0.08,
        });

        const buildDriverStationWall = (xPos: number, allianceColor: number) => {
          const grp = new THREE.Group();
          grp.position.set(xPos, 0, FIELD_W / 2);
          const kick = new THREE.Mesh(new THREE.BoxGeometry(0.08, 0.46, FIELD_W), kickMat);
          kick.position.y = 0.23;
          kick.castShadow = true;
          kick.receiveShadow = true;
          grp.add(kick);

          const shelf = new THREE.Mesh(
            new THREE.BoxGeometry(0.14, 0.1, FIELD_W),
            new THREE.MeshStandardMaterial({
              color: allianceColor,
              emissive: allianceColor,
              emissiveIntensity: 0.42,
              roughness: 0.28,
              metalness: 0.25,
            }),
          );
          shelf.position.y = 0.51;
          grp.add(shelf);

          const shield = new THREE.Mesh(new THREE.BoxGeometry(0.03, 1.42, FIELD_W), glassMat);
          shield.position.y = 1.27;
          grp.add(shield);

          const topRail = new THREE.Mesh(new THREE.BoxGeometry(0.09, 0.08, FIELD_W), mullionMat);
          topRail.position.y = 2.02;
          grp.add(topRail);

          const ledStrip = new THREE.Mesh(
            new THREE.BoxGeometry(0.05, 0.04, FIELD_W - 0.2),
            new THREE.MeshBasicMaterial({ color: allianceColor }),
          );
          ledStrip.position.y = 1.96;
          grp.add(ledStrip);

          for (let i = 0; i <= 3; i++) {
            const zOff = -FIELD_W / 2 + (i / 3) * FIELD_W;
            const post = new THREE.Mesh(new THREE.BoxGeometry(0.09, 2.06, 0.07), mullionMat);
            post.position.set(0, 1.03, zOff);
            post.castShadow = true;
            grp.add(post);
          }
          return grp;
        };

        fieldGroup.add(buildDriverStationWall(-0.06, 0x2563eb));
        fieldGroup.add(buildDriverStationWall(FIELD_L + 0.06, 0xdc2626));

        // Side guardrails (anodized base + brushed aluminum top cap + clear polycarbonate strip)
        const buildSideRail = (zPos: number) => {
          const g = new THREE.Group();
          g.position.set(FIELD_L / 2, 0, zPos);
          const base = new THREE.Mesh(new THREE.BoxGeometry(FIELD_L, 0.3, 0.06), darkAnodizedMat);
          base.position.y = 0.15;
          base.castShadow = true;
          base.receiveShadow = true;
          const poly = new THREE.Mesh(new THREE.BoxGeometry(FIELD_L, 0.24, 0.025), glassMat);
          poly.position.y = 0.42;
          const cap = new THREE.Mesh(new THREE.BoxGeometry(FIELD_L, 0.04, 0.07), mullionMat);
          cap.position.y = 0.56;
          g.add(base, poly, cap);
          return g;
        };
        fieldGroup.add(buildSideRail(-0.03), buildSideRail(FIELD_W + 0.03));

        const applyQuality = (q: Quality3D) => {
          renderer.setPixelRatio(Math.min(dprFor(q), window.devicePixelRatio || 1));
          renderer.shadowMap.enabled = q !== "low";
          renderer.shadowMap.needsUpdate = true;
          keyLight.castShadow = q !== "low";
          if (q === "low") {
            scene.environment = null;
            carpet.material = lowCarpetMat;
            hemiLight.intensity = 1.15;
            keyLight.intensity = 1.45;
            fillLight.intensity = 0.55;
            rimLight.intensity = 0.32;
            renderer.toneMappingExposure = 1.15;
          } else if (q === "medium") {
            scene.environment = envTex;
            scene.environmentIntensity = 0.55;
            carpet.material = carpetMat;
            hemiLight.intensity = 0.9;
            keyLight.intensity = 2.3;
            fillLight.intensity = 0.85;
            rimLight.intensity = 0.68;
            keyLight.shadow.mapSize.set(1024, 1024);
            keyLight.shadow.map?.dispose();
            keyLight.shadow.map = null;
            renderer.toneMappingExposure = 1.22;
          } else {
            scene.environment = envTex;
            scene.environmentIntensity = 0.85;
            carpet.material = carpetMat;
            hemiLight.intensity = 0.88;
            keyLight.intensity = 2.75;
            fillLight.intensity = 0.98;
            rimLight.intensity = 0.82;
            keyLight.shadow.mapSize.set(2048, 2048);
            keyLight.shadow.map?.dispose();
            keyLight.shadow.map = null;
            renderer.toneMappingExposure = 1.28;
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

        // Floating AprilTags oriented with local +X as the front normal (exact WPILib convention: yaw=0 faces +X!)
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
            localAxes: InstanceType<typeof THREE.AxesHelper>;
            badge: InstanceType<typeof THREE.Sprite>;
          }
        >();

        // Tag geometry: front normal points along local +X so yaw = 0 faces +X and Tag Space fixes tag at (0,0,0) facing +X!
        const plateGeo = new THREE.PlaneGeometry(0.22, 0.22);
        const backGeo = new THREE.BoxGeometry(0.018, 0.245, 0.245);
        const bezelGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.022, 0.252, 0.252));
        const backMat = new THREE.MeshStandardMaterial({ color: 0x111827, roughness: 0.4, metalness: 0.72 });
        const bezelMat = new THREE.LineBasicMaterial({ color: 0x94a3b8, transparent: true, opacity: 0.5 });
        const hiFrameGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.045, 0.295, 0.295));
        const selFrameGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.065, 0.355, 0.355));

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

        // TransformControls 3D Gizmo for Tag Map Editor
        const transformControls = new TransformControls(camera, renderer.domElement);
        transformControls.size = 0.85;
        transformControls.space = "world";
        const gizmoHelper = transformControls.getHelper();
        scene.add(gizmoHelper);

        let gizmoDragging = false;
        let gizmoDragEndedAt = 0;
        const gizmoEuler = new THREE.Euler(0, 0, 0, "YXZ");

        transformControls.addEventListener("dragging-changed", (ev) => {
          const dragging = Boolean(ev.value);
          gizmoDragging = dragging;
          controls.enabled = !dragging;
          if (!dragging) gizmoDragEndedAt = performance.now();
        });

        transformControls.addEventListener("objectChange", () => {
          if (workspaceMode !== "editor" || !transformControls.object) return;
          const obj = transformControls.object;
          const tid = obj.userData?.tagId as number | undefined;
          if (tid === undefined) return;
          const meta = tagMeta.get(tid);
          if (!meta) return;

          // Keep tags above floor
          if (obj.position.y < 0.05) obj.position.y = 0.05;

          const newX = round2(obj.position.x);
          const newY = round2(FIELD_W - obj.position.z);
          const newZ = round2(obj.position.y);
          gizmoEuler.setFromQuaternion(obj.quaternion, "YXZ");
          const newYaw = normYawDeg((gizmoEuler.y * 180) / Math.PI);
          // Lock roll & pitch to keep AprilTags upright around Y-up
          obj.rotation.set(0, (newYaw * Math.PI) / 180, 0);

          const updated: TagDef = { id: tid, x: newX, y: newY, z: newZ, yaw: newYaw };
          meta.def = updated;
          meta.pos.copy(obj.position);
          tags = tags.map((t) => (t.id === tid ? updated : t));
        });

        const buildTags = (list: TagDef[]) => {
          transformControls.detach();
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
            tagNode.userData = { tagId: t.id };
            tagNode.position.set(t.x, t.z, zWorld);
            tagNode.rotation.y = (t.yaw * Math.PI) / 180;

            const plate = new THREE.Mesh(plateGeo, new THREE.MeshBasicMaterial({ map: tex }));
            plate.rotation.y = Math.PI / 2;
            plate.position.x = 0.01;
            plate.userData = { tagId: t.id };

            const backing = new THREE.Mesh(backGeo, backMat);
            backing.castShadow = true;
            backing.userData = { tagId: t.id };

            const bezel = new THREE.LineSegments(bezelGeo, bezelMat);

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

            const localAxes = new THREE.AxesHelper(0.45);
            localAxes.visible = false;

            const badgeTex = makeTagBadgeTex(t.id);
            tagTextures.push(badgeTex);
            const badge = new THREE.Sprite(new THREE.SpriteMaterial({ map: badgeTex, transparent: true, depthTest: false }));
            badge.position.set(0, 0.28, 0);
            badge.scale.set(0.42, 0.18, 1);
            badge.visible = false;

            tagNode.add(backing, bezel, plate, hiFrame, selFrame, localAxes, badge);
            tagsGroup.add(tagNode);
            tagPickables.push(plate, backing);
            tagMeta.set(t.id, {
              def: { ...t },
              node: tagNode,
              pos: new THREE.Vector3(t.x, t.z, zWorld),
              frame: hiFrame,
              selFrame,
              localAxes,
              badge,
            });
          });
        };
        buildTags(tags);
        rebuildTagsFn = buildTags;

        syncTagTransformFn = (updated: TagDef) => {
          const meta = tagMeta.get(updated.id);
          if (!meta) return;
          const zWorld = FIELD_W - updated.y;
          meta.def = { ...updated };
          meta.node.position.set(updated.x, updated.z, zWorld);
          meta.node.rotation.set(0, (updated.yaw * Math.PI) / 180, 0);
          meta.pos.set(updated.x, updated.z, zWorld);
        };

        focusTagIn3DFn = (id: number) => {
          const meta = tagMeta.get(id);
          if (!meta) return;
          const p = meta.node.position;
          controls.target.set(p.x, p.y, p.z);
          if (camView === "orbit") {
            const normalX = Math.cos((meta.def.yaw * Math.PI) / 180);
            const normalZ = -Math.sin((meta.def.yaw * Math.PI) / 180);
            camera.position.set(p.x + normalX * 2.6 + 0.9, Math.max(1.8, p.y + 1.15), p.z + normalZ * 2.6 + 1.4);
          }
          controls.update();
        };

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

        // Swerve Robot Chassis with Anodized Aluminum Deck, Swerve Modules, Rounded Bumpers & Mounted Raze Cameras
        const robot = new THREE.Group();
        const roundedRectShape = (w: number, d: number, r: number) => {
          const s = new THREE.Shape();
          const hw = w / 2;
          const hd = d / 2;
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

        const bumperGeo = new THREE.ExtrudeGeometry(roundedRectShape(0.86, 0.86, 0.095), {
          depth: 0.135,
          bevelEnabled: true,
          bevelThickness: 0.016,
          bevelSize: 0.016,
          bevelSegments: 3,
        });
        bumperGeo.rotateX(Math.PI / 2);
        const bumperMesh = new THREE.Mesh(
          bumperGeo,
          new THREE.MeshStandardMaterial({ color: 0xc81e2b, roughness: 0.58, metalness: 0.08 }),
        );
        bumperMesh.position.y = 0.195;
        bumperMesh.castShadow = true;
        bumperMesh.receiveShadow = true;
        robot.add(bumperMesh);

        // Anodized gunmetal swerve bellypan & frame
        const chassis = new THREE.Mesh(new THREE.BoxGeometry(0.7, 0.14, 0.7), darkAnodizedMat);
        chassis.position.y = 0.15;
        chassis.castShadow = true;
        chassis.receiveShadow = true;
        robot.add(chassis);

        // Brushed aluminum upper electronics deck & 4 swerve drive corner pods
        const brushedAlumMat = new THREE.MeshStandardMaterial({ color: 0xdbe4f0, roughness: 0.22, metalness: 0.92 });
        const wheelRubberMat = new THREE.MeshStandardMaterial({ color: 0x0f172a, roughness: 0.88, metalness: 0.05 });

        const topPlate = new THREE.Mesh(new THREE.BoxGeometry(0.54, 0.025, 0.54), brushedAlumMat);
        topPlate.position.y = 0.232;
        topPlate.castShadow = true;
        topPlate.receiveShadow = true;
        robot.add(topPlate);

        // Sensor mast rail for dual Raze cameras
        const mastPostL = new THREE.Mesh(new THREE.BoxGeometry(0.032, 0.16, 0.032), brushedAlumMat);
        mastPostL.position.set(0.28, 0.29, -0.22);
        const mastPostR = new THREE.Mesh(new THREE.BoxGeometry(0.032, 0.16, 0.032), brushedAlumMat);
        mastPostR.position.set(0.28, 0.29, 0.22);
        const mastCross = new THREE.Mesh(new THREE.BoxGeometry(0.03, 0.03, 0.5), brushedAlumMat);
        mastCross.position.set(0.3, 0.34, 0);
        robot.add(mastPostL, mastPostR, mastCross);

        // 4 Swerve Corner Modules + wheels
        const podGeo = new THREE.BoxGeometry(0.14, 0.085, 0.14);
        const wheelGeo = new THREE.CylinderGeometry(0.052, 0.052, 0.042, 16);
        wheelGeo.rotateX(Math.PI / 2);
        for (const sx of [-1, 1]) {
          for (const sz of [-1, 1]) {
            const pod = new THREE.Mesh(podGeo, brushedAlumMat);
            pod.position.set(sx * 0.26, 0.11, sz * 0.26);
            pod.castShadow = true;
            const wheel = new THREE.Mesh(wheelGeo, wheelRubberMat);
            wheel.position.set(sx * 0.26, 0.052, sz * 0.26);
            wheel.castShadow = true;
            robot.add(pod, wheel);
          }
        }

        // Crisp +X forward heading indicator chevron on top deck
        const chevronShape = new THREE.Shape();
        chevronShape.moveTo(0.14, 0);
        chevronShape.lineTo(-0.06, 0.085);
        chevronShape.lineTo(-0.02, 0);
        chevronShape.lineTo(-0.06, -0.085);
        chevronShape.closePath();
        const chevronGeo = new THREE.ShapeGeometry(chevronShape);
        chevronGeo.rotateX(-Math.PI / 2);
        const chevron = new THREE.Mesh(
          chevronGeo,
          new THREE.MeshBasicMaterial({ color: 0xf8fafc, side: THREE.DoubleSide }),
        );
        chevron.position.set(0.08, 0.248, 0);
        robot.add(chevron);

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
                    ? new THREE.MeshStandardMaterial({ color: 0xdbe4f0, roughness: 0.22, metalness: 0.92 })
                    : name === "DIFFUSER"
                      ? new THREE.MeshStandardMaterial({ color: 0xf8fafc, emissive: 0xe5484d, emissiveIntensity: 0.75 })
                      : new THREE.MeshStandardMaterial({ color: 0x263244, roughness: 0.38, metalness: 0.42 });
                m.castShadow = true;
              }
            });
            razeTemplate = gltf.scene;
          }
        } catch {
          razeTemplate = null;
        }

        // Camera FOV Frustums: apex at lens (0, 0, 0), widening outward along local +Z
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
                    emissiveIntensity: 1.2,
                  });
                }
              }
            });
            mount.add(camModel);
          } else {
            const fallbackBox = new THREE.Mesh(
              new THREE.BoxGeometry(0.085, 0.064, 0.055),
              new THREE.MeshStandardMaterial({ color: 0x334155, roughness: 0.36, metalness: 0.55 }),
            );
            fallbackBox.userData = { camId: c.id };
            camPickables.push(fallbackBox);
            mount.add(fallbackBox);
          }

          const outline = new THREE.LineSegments(
            camOutlineGeo,
            new THREE.LineBasicMaterial({ color: c.colorInt, transparent: true, opacity: 0.95 }),
          );
          mount.add(outline);
          camOutlines.set(c.id, outline);

          const frustumGrp = new THREE.Group();
          const frustumMesh = new THREE.Mesh(
            frustumGeo,
            new THREE.MeshBasicMaterial({
              color: c.colorInt,
              transparent: true,
              opacity: 0.048,
              side: THREE.DoubleSide,
              depthWrite: false,
            }),
          );
          const frustumLines = new THREE.LineSegments(
            frustumEdgesGeo,
            new THREE.LineBasicMaterial({ color: c.colorInt, transparent: true, opacity: 0.32 }),
          );
          frustumGrp.add(frustumMesh, frustumLines);
          mount.add(frustumGrp);
          frustums.set(c.id, frustumGrp);
          camAnchors.set(c.id, mount);
          robot.add(mount);
        }
        worldRoot.add(robot);

        // Raycaster for clicking AprilTags or Cameras directly in 3D
        const raycaster = new THREE.Raycaster();
        const pointerNdc = new THREE.Vector2();
        let downX = 0;
        let downY = 0;
        const onDomDown = (ev: PointerEvent) => {
          downX = ev.clientX;
          downY = ev.clientY;
        };
        const onDomUp = (ev: PointerEvent) => {
          if (gizmoDragging || performance.now() - gizmoDragEndedAt < 140) return;
          if (Math.hypot(ev.clientX - downX, ev.clientY - downY) > 6) return;
          const rect = renderer.domElement.getBoundingClientRect();
          if (rect.width <= 0 || rect.height <= 0) return;
          pointerNdc.x = ((ev.clientX - rect.left) / rect.width) * 2 - 1;
          pointerNdc.y = -((ev.clientY - rect.top) / rect.height) * 2 + 1;
          raycaster.setFromCamera(pointerNdc, camera);
          if (workspaceMode === "live") {
            const camHits = raycaster.intersectObjects(camPickables, false);
            if (camHits.length > 0) {
              const cid = camHits[0]!.object.userData?.camId as string | undefined;
              if (cid) {
                isolatedCamId = isolatedCamId === cid ? null : cid;
                return;
              }
            }
          }
          const visibleTagPickables = tagPickables.filter((o) => o.parent?.visible !== false);
          const tagHits = raycaster.intersectObjects(visibleTagPickables, false);
          if (tagHits.length > 0) {
            const tid = tagHits[0]!.object.userData?.tagId as number | undefined;
            if (tid !== undefined) {
              selectedTagId = tid;
              if (workspaceMode === "live" && coordSpace === "tag") {
                focusedTagId = tid;
                reframeTagSpaceFn?.();
              }
            }
          }
        };
        renderer.domElement.addEventListener("pointerdown", onDomDown);
        renderer.domElement.addEventListener("pointerup", onDomUp);

        const tmpCamPos = new THREE.Vector3();
        const tmpCamDir = new THREE.Vector3();
        const tmpTagPos = new THREE.Vector3();
        const tmpRobotWorld = new THREE.Vector3();
        const tmpLookAt = new THREE.Vector3();
        const tmpQuat = new THREE.Quaternion();
        const tmpMat = new THREE.Matrix4();
        const tmpInv = new THREE.Matrix4();
        const toTag = new THREE.Vector3();
        const tmpCol = new THREE.Color();

        const positionLightForSpace = (centeredOnField: boolean) => {
          if (centeredOnField) {
            keyLight.position.set(FIELD_L * 0.36, 16.0, FIELD_W * 0.5 + 8.5);
            keyLight.target.position.set(FIELD_L * 0.5, 0, FIELD_W * 0.5);
            keyLight.shadow.camera.left = -11;
            keyLight.shadow.camera.right = 11;
            keyLight.shadow.camera.top = 7.5;
            keyLight.shadow.camera.bottom = -7.5;
          } else {
            keyLight.position.set(5.2, 9.8, 6.2);
            keyLight.target.position.set(0, 0, 0);
            keyLight.shadow.camera.left = -8;
            keyLight.shadow.camera.right = 8;
            keyLight.shadow.camera.top = 8;
            keyLight.shadow.camera.bottom = -8;
          }
          keyLight.shadow.camera.updateProjectionMatrix();
          keyLight.target.updateMatrixWorld();
        };

        let pendingTagReframe = false;
        reframeTagSpaceFn = () => {
          pendingTagReframe = true;
        };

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
        let lastWorkspaceMode: WorkspaceMode = workspaceMode;
        let lastFocusedTag = focusedTagId;
        let lastAttachedTagId: number | null = null;
        let lastGizmoMode: GizmoMode = gizmoMode;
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

          const effectiveSpace: CoordSpace = workspaceMode === "editor" ? "field" : coordSpace;
          const showField = effectiveSpace === "field";

          // Strict Coordinate Space Visibility:
          // Hide ENTIRE FRC field in Robot Space & Tag Space; show subtle GridHelper + ShadowMaterial catcher at (0,0,0)
          fieldGroup.visible = showField;
          refGrid.visible = !showField;
          shadowCatcher.visible = !showField;
          originAxes.visible = !showField;
          controls.maxPolarAngle = effectiveSpace === "tag" ? Math.PI * 0.86 : Math.PI * 0.49;

          // Apply Coordinate Space worldRoot transform
          let activeFocusTagId: number | null = null;
          if (effectiveSpace === "field") {
            worldRoot.position.set(0, 0, 0);
            worldRoot.rotation.set(0, 0, 0);
            worldRoot.scale.set(1, 1, 1);
            worldRoot.matrixAutoUpdate = true;
            worldRoot.updateMatrixWorld(true);
          } else if (effectiveSpace === "robot") {
            // Fix Robot strictly at (0, 0, 0) facing +X; transform AprilTags into robot local frame
            worldRoot.matrixAutoUpdate = false;
            robot.updateMatrix();
            tmpInv.copy(robot.matrix).invert();
            worldRoot.matrix.copy(tmpInv);
            worldRoot.matrixWorldNeedsUpdate = true;
            worldRoot.updateMatrixWorld(true);
          } else {
            // Tag Space: Fix focused AprilTag strictly at (0, 0, 0) facing +X; transform Robot into tag local frame
            const targetTag = tagMeta.get(focusedTagId) ?? tagMeta.values().next().value;
            if (targetTag) {
              activeFocusTagId = targetTag.def.id;
              worldRoot.matrixAutoUpdate = false;
              targetTag.node.updateMatrix();
              tmpMat.copy(targetTag.node.matrix);
              tmpInv.copy(tmpMat).invert();
              worldRoot.matrix.copy(tmpInv);
              worldRoot.matrixWorldNeedsUpdate = true;
              worldRoot.updateMatrixWorld(true);
            }
          }

          // Manage TransformControls Gizmo in Tag Map Editor Mode
          if (workspaceMode === "editor") {
            if (lastGizmoMode !== gizmoMode || transformControls.mode !== gizmoMode) {
              lastGizmoMode = gizmoMode;
              transformControls.setMode(gizmoMode);
            }
            const isRot = gizmoMode === "rotate";
            transformControls.showX = !isRot;
            transformControls.showY = true;
            transformControls.showZ = !isRot;
            transformControls.showE = false;

            const selMeta = selectedTagId !== null ? tagMeta.get(selectedTagId) : undefined;
            if (selMeta) {
              if (transformControls.object !== selMeta.node || lastAttachedTagId !== selectedTagId) {
                transformControls.attach(selMeta.node);
                lastAttachedTagId = selectedTagId;
              }
            } else if (transformControls.object) {
              transformControls.detach();
              lastAttachedTagId = null;
            }
          } else if (transformControls.object) {
            transformControls.detach();
            lastAttachedTagId = null;
          }

          // Camera frustums visibility
          for (const [cid, grp] of frustums) {
            const isolatedOut = isolatedCamId !== null && isolatedCamId !== cid;
            grp.visible = workspaceMode === "live" && prefs.showFrustums && camView !== cid && !isolatedOut;
            const outl = camOutlines.get(cid);
            if (outl) {
              (outl.material as InstanceType<typeof THREE.LineBasicMaterial>).opacity = isolatedOut ? 0.18 : 0.95;
            }
          }

          // Compute live per-camera colored sightlines & detected AprilTag highlights
          const seenBy = new Map<number, number>();
          const frameDets: DetectionRow[] = [];
          let rayCount = 0;

          if (workspaceMode === "live") {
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
                    const relYaw = (Math.atan2(dy, dx) * 180) / Math.PI - heading;
                    const normYaw = ((((relYaw + 180) % 360) + 360) % 360) - 180;
                    const pitch = (Math.atan2(dz, Math.hypot(dx, dy)) * 180) / Math.PI;

                    // Express detection coordinates in the active coordinate space
                    let dispX = meta.def.x;
                    let dispY = meta.def.y;
                    let dispZ = meta.def.z;
                    if (effectiveSpace === "robot") {
                      // Robot world is at (0,0,0), +X fwd, +Y up, -Z left => WPILib (+X, -Z, +Y)
                      dispX = tmpTagPos.x;
                      dispY = -tmpTagPos.z;
                      dispZ = tmpTagPos.y;
                    } else if (effectiveSpace === "tag") {
                      robot.getWorldPosition(tmpRobotWorld);
                      dispX = tmpRobotWorld.x;
                      dispY = -tmpRobotWorld.z;
                      dispZ = tmpRobotWorld.y;
                    }

                    frameDets.push({
                      tagId: tid,
                      camId: c.id,
                      camLabel: c.label,
                      camColor: c.colorHex,
                      distM: dist,
                      x: dispX,
                      y: dispY,
                      z: dispZ,
                      yawDeg: normYaw,
                      pitchDeg: pitch,
                    });

                    // Draw sightlines only to tags visible in the active coordinate space
                    const showRay = effectiveSpace !== "tag" || tid === activeFocusTagId;
                    if (showRay && rayCount < MAX_RAYS) {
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
          }

          // Per-tag visibility, selection frames, local RGB axes, and badges
          for (const [tid, meta] of tagMeta) {
            const colInt = seenBy.get(tid);
            const det = colInt !== undefined;
            if (workspaceMode === "editor") {
              meta.node.visible = true;
              meta.frame.visible = false;
              meta.selFrame.visible = tid === selectedTagId;
              meta.localAxes.visible = tid === selectedTagId;
              meta.badge.visible = true;
            } else if (effectiveSpace === "robot") {
              // Robot Space: show every detected AprilTag transformed live around the fixed robot
              meta.node.visible = det;
              meta.frame.visible = det;
              meta.selFrame.visible = det && tid === selectedTagId;
              meta.localAxes.visible = false;
              meta.badge.visible = det;
            } else if (effectiveSpace === "tag") {
              // Tag Space: show only the focused tag strictly at (0,0,0) facing +X
              const isFocused = tid === activeFocusTagId;
              meta.node.visible = isFocused;
              meta.frame.visible = isFocused && det;
              meta.selFrame.visible = isFocused && !det;
              meta.localAxes.visible = false; // Crisp originAxes already marks (0,0,0) RGB frame
              meta.badge.visible = isFocused;
            } else {
              // Field Space: all field tags visible at their map coordinates
              meta.node.visible = true;
              meta.frame.visible = det;
              meta.selFrame.visible = tid === selectedTagId;
              meta.localAxes.visible = false;
              meta.badge.visible = det || tid === selectedTagId;
            }
            if (colInt !== undefined) {
              (meta.frame.material as InstanceType<typeof THREE.LineBasicMaterial>).color.setHex(colInt);
            }
          }

          sightlines.visible = workspaceMode === "live" && rayCount > 0;
          rayGeo.attributes.position!.needsUpdate = true;
          rayGeo.attributes.color!.needsUpdate = true;
          rayGeo.setDrawRange(0, rayCount * 2);

          // Handle Space / Mode / Focused-Tag camera framing transitions
          const spaceChanged = lastSpace !== effectiveSpace || lastWorkspaceMode !== workspaceMode;
          const tagFocusChanged = effectiveSpace === "tag" && (lastFocusedTag !== focusedTagId || pendingTagReframe);
          if (spaceChanged || tagFocusChanged) {
            lastSpace = effectiveSpace;
            lastWorkspaceMode = workspaceMode;
            lastFocusedTag = focusedTagId;
            pendingTagReframe = false;
            positionLightForSpace(showField);

            if (effectiveSpace === "robot") {
              camera.position.set(-2.5, 2.3, 2.7);
              controls.target.set(0.9, 0.45, 0);
            } else if (effectiveSpace === "tag") {
              // Frame BOTH the focused tag at (0,0,0) facing +X AND the moving robot in its frame
              robot.getWorldPosition(tmpRobotWorld);
              const midX = tmpRobotWorld.x * 0.42;
              const midY = tmpRobotWorld.y * 0.35;
              const midZ = tmpRobotWorld.z * 0.42;
              const span = Math.max(2.6, tmpRobotWorld.length() * 0.85);
              const sideSign = tmpRobotWorld.z >= 0 ? 1 : -1;
              camera.position.set(midX + span * 0.65, Math.max(1.3, midY + span * 0.55), midZ + sideSign * span * 0.85);
              controls.target.set(midX, midY, midZ);
            } else {
              camera.position.set(FIELD_L * 0.44, 10.2, FIELD_W + 6.4);
              controls.target.set(FIELD_L * 0.48, 0.3, FIELD_W * 0.5);
            }
          }

          if (workspaceMode === "live" && (camView === "cam0" || camView === "cam1")) {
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
              const cx = showField ? FIELD_L / 2 : 0;
              const cz = showField ? FIELD_W / 2 : 0;
              camera.position.set(cx, showField ? 17.5 : 8.5, cz + 0.01);
              controls.target.set(cx, 0, cz);
            }
            controls.update();
          } else {
            if (lastCamView !== "orbit") {
              if (showField) {
                camera.position.set(FIELD_L * 0.44, 10.2, FIELD_W + 6.4);
                controls.target.set(FIELD_L * 0.48, 0.3, FIELD_W * 0.5);
              } else if (effectiveSpace === "robot") {
                camera.position.set(-2.5, 2.3, 2.7);
                controls.target.set(0.9, 0.45, 0);
              } else {
                camera.position.set(2.8, 1.5, 3.0);
                controls.target.set(0.4, -0.3, 0);
              }
            }
            controls.update();
          }
          lastCamView = camView;

          renderer.render(scene, camera);

          frames++;
          if (now - fpsTimer >= 420) {
            fps = Math.round((frames * 1000) / (now - fpsTimer));
            pose = {
              x: rx,
              y: ry,
              headingDeg: Math.round(heading),
              visibleTags: Array.from(seenBy.keys()).sort((a, b) => a - b),
            };
            if (effectiveSpace === "tag") {
              robot.getWorldPosition(tmpRobotWorld);
              robotInTagPose = {
                x: round2(tmpRobotWorld.x),
                y: round2(-tmpRobotWorld.z),
                z: round2(tmpRobotWorld.y),
                distM: round2(tmpRobotWorld.length()),
              };
            }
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
          transformControls.detach();
          scene.remove(gizmoHelper);
          transformControls.dispose();
          controls.dispose();
          floorTex.dispose();
          diamondTex.dispose();
          envTex.dispose();
          lowCarpetMat.dispose();
          shadowCatcherMat.dispose();
          for (const tex of tagTextures) tex.dispose();
          scene.traverse((node) => {
            const m = node as InstanceType<typeof THREE.Mesh>;
            m.geometry?.dispose();
            const mats = m.material ? (Array.isArray(m.material) ? m.material : [m.material]) : [];
            for (const mat of mats) mat.dispose();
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
      window.removeEventListener("keydown", onKeyDown);
      teardown();
    };
  });
</script>

<section class="panel fill" style="min-height:0;overflow:hidden" data-workspace="field">
  <div class="ph field-ph">
    <div class="loc-title">
      <h2>Localization &amp; Spatial Map</h2>
      <span class="chip neu mono loc-sensors">AprilTags · LiDAR · Features</span>
    </div>
    <span class="chip ok mono">{fps} FPS</span>
    <span class="chip neu mono">X {pose.x.toFixed(2)}m · Y {pose.y.toFixed(2)}m · {pose.headingDeg}°</span>
    <span class="sp"></span>

    <!-- Top Mode Toggle: Live View | Tag Map Editor -->
    <div class="seg" role="radiogroup" aria-label="Workspace mode" data-view-mode>
      <button type="button" class:on={workspaceMode === "live"} onclick={() => setWorkspaceMode("live")}>
        Live View
      </button>
      <button type="button" class:on={workspaceMode === "editor"} onclick={() => setWorkspaceMode("editor")}>
        Tag Map Editor
      </button>
    </div>

    {#if workspaceMode === "live"}
      <div class="seg" role="radiogroup" aria-label="Coordinate space" data-coord-space>
        <button type="button" class:on={coordSpace === "field"} onclick={() => setCoordSpace("field")}>Field Space</button>
        <button type="button" class:on={coordSpace === "robot"} onclick={() => setCoordSpace("robot")}>Robot Space</button>
        <button type="button" class:on={coordSpace === "tag"} onclick={() => setCoordSpace("tag")}>Tag Space</button>
      </div>

      {#if coordSpace === "tag"}
        <label class="focus-pill" title="Focused AprilTag fixed at (0, 0, 0) facing +X">
          <Icon name="target" />
          <select
            class="sel mono focus-sel"
            aria-label="Focused AprilTag"
            data-focus-tag
            value={focusedTagId}
            onchange={(e) => {
              const id = Number((e.currentTarget as HTMLSelectElement).value);
              if (Number.isFinite(id)) {
                focusedTagId = id;
                selectedTagId = id;
                reframeTagSpaceFn?.();
              }
            }}
          >
            {#each tags as t (t.id)}
              <option value={t.id}>
                Tag #{t.id}{visibleTagSet.has(t.id) ? " ● Live" : ""}
              </option>
            {/each}
          </select>
        </label>
      {/if}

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
    {:else}
      <!-- Tag Map Editor Gizmo Controls -->
      <div class="seg" role="radiogroup" aria-label="3D Gizmo mode" data-gizmo-mode>
        <button type="button" class:on={gizmoMode === "translate"} onclick={() => (gizmoMode = "translate")}>
          <Icon name="move" />Translate (T)
        </button>
        <button type="button" class:on={gizmoMode === "rotate"} onclick={() => (gizmoMode = "rotate")}>
          <Icon name="retry" />Rotate (R)
        </button>
      </div>
      <div class="seg" role="radiogroup" aria-label="Editor camera viewpoint">
        <button type="button" class:on={camView === "orbit"} onclick={() => (camView = "orbit")}>Orbit</button>
        <button type="button" class:on={camView === "top"} onclick={() => (camView = "top")}>Top</button>
      </div>
    {/if}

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
    <!-- Field Assets Modal (never shifts or shrinks the 3D viewport) -->
    <div
      class="asset-modal-bg"
      role="dialog"
      aria-modal="true"
      aria-label="Custom 3D Field Assets"
      tabindex="-1"
      onclick={(e) => {
        if (e.target === e.currentTarget) showAssets = false;
      }}
      onkeydown={(e) => {
        if (e.key === "Escape") showAssets = false;
      }}
    >
      <div class="asset-modal">
        <div class="ph">
          <h2>Spatial Map Assets &amp; AprilTag Layout</h2>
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
              <b>Import AprilTag Map (.json)</b>
              <div class="faint">Supports WPILib AprilTagFieldLayout &amp; simple tag JSON</div>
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

  <div class="field-split" class:editor-mode={workspaceMode === "editor"}>
    <div class="field-stage">
      {#if webglFailed}
        <div class="empty-box" style="margin:auto">
          <div>WebGL unavailable in this headless renderer. Robot Pose: X {pose.x.toFixed(2)} m, Y {pose.y.toFixed(2)} m ({boardName}).</div>
        </div>
      {:else}
        <div class="three-host" bind:this={hostEl}></div>

        {#if workspaceMode === "editor"}
          <div class="stage-badge mono">
            <span class="dot acc"></span>
            <b>MAP EDITOR</b>
            {#if selectedTag}
              <span class="faint">·</span>
              <span>Tag #{selectedTag.id}</span>
              <span class="faint">({selectedTag.x.toFixed(2)}, {selectedTag.y.toFixed(2)}, {selectedTag.z.toFixed(2)}m · {selectedTag.yaw}°)</span>
            {/if}
            <span class="faint">·</span>
            <span style="color:var(--accent-text)">{gizmoMode === "translate" ? "TRANSLATE [T]" : "ROTATE [R]"}</span>
          </div>
        {:else if coordSpace !== "field"}
          <div class="stage-badge mono">
            <span class="dot ok"></span>
            {#if coordSpace === "robot"}
              <b>ROBOT FRAME</b>
              <span class="faint">· Origin (0,0,0) facing +X · {pose.visibleTags.length} live tag{pose.visibleTags.length === 1 ? "" : "s"}</span>
            {:else}
              <b>TAG #{focusedTag?.id ?? focusedTagId} FRAME</b>
              <span class="faint">· Tag fixed at (0,0,0) +X · Robot Δ({robotInTagPose.x.toFixed(2)}, {robotInTagPose.y.toFixed(2)}, {robotInTagPose.z.toFixed(2)}m)</span>
            {/if}
          </div>
        {/if}

        <div class="field-hud mono">
          {#if workspaceMode === "editor"}
            <div>
              <b>{boardName}</b> · TAG MAP EDITOR · {activeLayoutName} ({tags.length} tags)
            </div>
            <div class="faint">
              Drag 3D gizmo to reposition · Press T (Translate) or R (Rotate) · Click any AprilTag to select
            </div>
          {:else}
            <div>
              <b>{boardName}</b> · {coordSpace.toUpperCase()} SPACE · tag36h11 ({tags.length} tags) ·
              <span style="color:var(--ok)">
                {pose.visibleTags.length > 0 ? `Tracking IDs: ${pose.visibleTags.join(", ")}` : "Scanning…"}
              </span>
            </div>
            <div class="faint">
              {#if coordSpace === "robot"}
                Robot locked at (0, 0, 0) +X · Detected AprilTags transformed live · Click camera to isolate
              {:else if coordSpace === "tag"}
                Tag #{focusedTag?.id ?? focusedTagId} locked at (0, 0, 0) +X · Robot transformed live · RGB = XYZ
              {:else}
                Click camera to isolate · Click AprilTag to inspect · Drag: Orbit · Scroll: Zoom
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>

    <!-- Right Dock: Live Localization Telemetry OR Dedicated AprilTag Map Editor -->
    <aside class="field-dock">
      {#if workspaceMode === "live"}
        {#if coordSpace === "tag"}
          <!-- Tag Space Focus Panel -->
          <div class="fd-sec">
            <div class="fd-head">
              <b>Focused Tag Frame</b>
              <span class="sp"></span>
              <span class="chip acc mono">Tag #{focusedTag?.id ?? focusedTagId}</span>
            </div>
            <select
              class="sel mono"
              aria-label="Select focused tag"
              value={focusedTagId}
              onchange={(e) => {
                const id = Number((e.currentTarget as HTMLSelectElement).value);
                if (Number.isFinite(id)) {
                  focusedTagId = id;
                  selectedTagId = id;
                  reframeTagSpaceFn?.();
                }
              }}
            >
              {#each tags as t (t.id)}
                <option value={t.id}>
                  Tag #{t.id} — ({t.x.toFixed(2)}, {t.y.toFixed(2)}, {t.z.toFixed(2)}m){visibleTagSet.has(t.id) ? " ● Live" : ""}
                </option>
              {/each}
            </select>
            <div class="frame-kv mono">
              <span>Robot ΔX: <b>{robotInTagPose.x.toFixed(2)}m</b></span>
              <span>ΔY: <b>{robotInTagPose.y.toFixed(2)}m</b></span>
              <span>ΔZ: <b>{robotInTagPose.z.toFixed(2)}m</b></span>
              <span>Range: <b>{robotInTagPose.distM.toFixed(2)}m</b></span>
            </div>
          </div>
        {/if}

        <!-- Camera Isolation -->
        <div class="fd-sec">
          <div class="fd-head">
            <b>Cameras</b>
            <span class="sp"></span>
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

        <!-- Live Detections Table -->
        <div class="fd-sec fd-grow" data-detections-table>
          <div class="fd-head">
            <b>Live Detections</b>
            <span class="chip ok mono">{detections.length}</span>
            <span class="sp"></span>
            <button type="button" class="btn sm quiet" onclick={() => setWorkspaceMode("editor")}>
              <Icon name="edit" />Edit Map
            </button>
          </div>
          <div class="det-list mono">
            <div class="det-r det-hd">
              <span>Tag</span>
              <span>Cam</span>
              <span>Dist</span>
              <span>{coordSpace === "field" ? "Field XYZ" : coordSpace === "robot" ? "Robot XYZ" : "Rel XYZ"}</span>
              <span>Y / P</span>
            </div>
            {#each detections as d (`${d.camId}-${d.tagId}`)}
              <button
                type="button"
                class="det-r det-btn"
                class:det-active={selectedTagId === d.tagId}
                onclick={() => selectTag(d.tagId)}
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
      {:else}
        <!-- Dedicated AprilTag Map Editor Dock -->
        <div class="fd-sec" data-tag-editor>
          <div class="fd-head">
            <b>AprilTag Map Editor</b>
            <span class="chip neu mono">{tags.length} tags</span>
            <span class="sp"></span>
            <button type="button" class="btn sm pri" onclick={addNewTag}>
              <Icon name="plus" />Add Tag
            </button>
          </div>

          <div class="editor-io-row">
            <label class="btn sm editor-io-btn" title="Import WPILib AprilTagFieldLayout or simple JSON">
              <Icon name="upload" />Import .json
              <input type="file" accept=".json" style="display:none" onchange={handleTagJsonUpload} />
            </label>
            <button
              type="button"
              class="btn sm editor-io-btn"
              title="Export standard WPILib AprilTagFieldLayout JSON"
              onclick={exportTagJson}
            >
              <Icon name="download" />Export .json
            </button>
            {#if selectedTag}
              <button
                type="button"
                class="btn sm quiet"
                title="Focus camera on selected tag"
                onclick={() => focusTagIn3DFn?.(selectedTag.id)}
              >
                <Icon name="locate" />Focus
              </button>
            {/if}
          </div>
        </div>

        <!-- Editable Tag Coordinate Table -->
        <div class="fd-sec fd-grow tag-table-sec">
          <div class="tag-tbl-hd mono">
            <span>ID</span>
            <span>X (m)</span>
            <span>Y (m)</span>
            <span>Z (m)</span>
            <span>Yaw (°)</span>
            <span></span>
          </div>
          <div class="tag-tbl-body mono">
            {#each tags as tag (tag.id)}
              {@const isSelected = selectedTagId === tag.id}
              <div
                class="tag-tbl-row"
                class:tag-row-active={isSelected}
                role="button"
                tabindex="0"
                onclick={() => selectTag(tag.id, true)}
                onkeydown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    selectTag(tag.id, true);
                  }
                }}
              >
                <input
                  class="tbl-inp mono"
                  type="number"
                  min="1"
                  max="587"
                  aria-label="Tag ID"
                  value={tag.id}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tag.id, false);
                  }}
                  onchange={(e) =>
                    updateTag(tag.id, { id: Number((e.currentTarget as HTMLInputElement).value) || tag.id })}
                />
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  aria-label="Tag {tag.id} X"
                  value={tag.x}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tag.id, false);
                  }}
                  onchange={(e) => updateTag(tag.id, { x: Number((e.currentTarget as HTMLInputElement).value) })}
                />
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  aria-label="Tag {tag.id} Y"
                  value={tag.y}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tag.id, false);
                  }}
                  onchange={(e) => updateTag(tag.id, { y: Number((e.currentTarget as HTMLInputElement).value) })}
                />
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  min="0.05"
                  aria-label="Tag {tag.id} Z"
                  value={tag.z}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tag.id, false);
                  }}
                  onchange={(e) => updateTag(tag.id, { z: Number((e.currentTarget as HTMLInputElement).value) })}
                />
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="5"
                  aria-label="Tag {tag.id} Yaw"
                  value={tag.yaw}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tag.id, false);
                  }}
                  onchange={(e) => updateTag(tag.id, { yaw: Number((e.currentTarget as HTMLInputElement).value) })}
                />
                <button
                  type="button"
                  class="btn sm quiet tag-del-btn"
                  title="Delete Tag #{tag.id}"
                  disabled={tags.length <= 1}
                  onclick={(e) => {
                    e.stopPropagation();
                    deleteTag(tag.id);
                  }}
                >
                  <Icon name="trash" />
                </button>
              </div>
            {/each}
          </div>
        </div>
      {/if}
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
  .loc-title {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }
  .loc-sensors {
    font-size: 9.5px;
    opacity: 0.85;
  }
  @media (max-width: 1120px) {
    .loc-sensors {
      display: none;
    }
  }
  .focus-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--accent-text);
  }
  .focus-sel {
    height: 22px;
    font-size: 10.5px;
    padding: 0 6px;
    max-width: 148px;
  }
  .field-split {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 296px;
    overflow: hidden;
  }
  .field-split.editor-mode {
    grid-template-columns: minmax(0, 1fr) 368px;
  }
  @media (max-width: 1040px) {
    .field-split,
    .field-split.editor-mode {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(250px, 1fr) 245px;
    }
  }
  .field-dock {
    border-left: 1px solid var(--hairline);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    overflow-y: auto;
    overflow-x: hidden;
  }
  @media (max-width: 1040px) {
    .field-dock {
      border-left: 0;
      border-top: 1px solid var(--hairline);
    }
  }
  .fd-sec {
    padding: 9px 10px;
    border-bottom: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 7px;
    min-width: 0;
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
    min-width: 0;
  }
  .frame-kv {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px 8px;
    padding: 6px 8px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 10.5px;
    color: var(--fg-muted);
  }
  .frame-kv b {
    color: var(--fg);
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
    min-width: 0;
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
  .det-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 10px;
    overflow-y: auto;
    overflow-x: hidden;
    min-width: 0;
  }
  .det-r {
    display: grid;
    grid-template-columns: 32px 50px 42px minmax(0, 1fr) 50px;
    gap: 4px;
    align-items: center;
    padding: 4px 5px;
    border-radius: 4px;
    min-width: 0;
  }
  .det-r > * {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
  .det-btn.det-active {
    border-color: var(--accent);
    background: var(--accent-tint);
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
    flex-shrink: 0;
  }
  .editor-io-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .editor-io-btn {
    cursor: pointer;
  }
  .tag-table-sec {
    padding-top: 6px;
    gap: 4px;
  }
  .tag-tbl-hd,
  .tag-tbl-row {
    display: grid;
    grid-template-columns: 44px minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1fr) 54px 24px;
    gap: 4px;
    align-items: center;
    min-width: 0;
  }
  .tag-tbl-hd {
    padding: 0 4px 4px;
    font-size: 9.5px;
    text-transform: uppercase;
    color: var(--fg-faint);
    border-bottom: 1px solid var(--hairline);
  }
  .tag-tbl-body {
    display: flex;
    flex-direction: column;
    gap: 3px;
    overflow-y: auto;
    overflow-x: hidden;
    min-height: 0;
    flex: 1;
    padding-right: 2px;
  }
  .tag-tbl-row {
    padding: 3px 4px;
    border-radius: 5px;
    border: 1px solid transparent;
    background: var(--glass);
    cursor: pointer;
    transition: border-color 120ms ease, background 120ms ease;
  }
  .tag-tbl-row:hover {
    border-color: var(--glass-border-strong);
  }
  .tag-tbl-row.tag-row-active {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .tbl-inp {
    height: 22px;
    width: 100%;
    min-width: 0;
    padding: 0 4px;
    border-radius: 4px;
    border: 1px solid var(--glass-border);
    background: var(--inset);
    color: var(--fg);
    font-size: 10.5px;
  }
  .tbl-inp:focus {
    outline: 1.5px solid var(--accent);
    border-color: var(--accent);
  }
  .tag-del-btn {
    padding: 0;
    width: 22px;
    justify-content: center;
    color: var(--fg-faint);
  }
  .tag-del-btn:hover:not(:disabled) {
    color: var(--err-fg);
    background: var(--err-bg);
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
    min-width: 0;
    display: flex;
    background: var(--inset);
    overflow: hidden;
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
  .stage-badge {
    position: absolute;
    left: 10px;
    top: 10px;
    padding: 4px 9px;
    border-radius: 6px;
    border: 1px solid var(--glass-border);
    background: var(--glass-strong);
    font-size: 10.5px;
    pointer-events: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: calc(100% - 20px);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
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
    max-width: calc(100% - 20px);
  }
</style>
