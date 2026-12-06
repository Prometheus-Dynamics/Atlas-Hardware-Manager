<script lang="ts">
  import { loadThree, loadOrbitControls, loadTransformControls, loadGltfLoader, loadStudioScene } from "../3d/load";
  // 60 FPS WebGL 3D Localization & Spatial Map Workspace:
  // - Standardized Studio PBR lighting & robot mesh via `studioScene.ts`
  // - Strict Coordinate Spaces:
  //   * Field Space: full FRC 2026 arena, fixed AprilTags, moving swerve robot + camera frustums & rays
  //   * Robot Space: FRC field hidden, studio contact shadow + grid at (0,0,0), robot fixed at (0,0,0) facing +X,
  //                  detected AprilTags transformed live into robot local frame with glowing detection rays
  //   * Tag Space:   FRC field hidden, studio contact shadow + grid at (0,0,0), focused AprilTag fixed at (0,0,0)
  //                  facing +X with crisp local RGB axes, moving robot + detection rays transformed into tag local frame
  // - Dedicated Tag Map Editor Mode:
  //   * Interactive Three.js TransformControls 3D Gizmo (Translate [T] / 3-Axis Rotate [R])
  //   * Full Roll / Pitch / Yaw (deg) <-> WPILib Quaternion {W, X, Y, Z} bidirectional sync
  //   * Per-tag Tag Family selector (36h11, 16h5, 25h9, 36h10, ArUco 4x4/5x5/6x6)
  //   * Undo / Redo history stack (Ctrl/Cmd+Z, Ctrl/Cmd+Shift+Z)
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

  type TagFamily = "36h11" | "16h5" | "25h9" | "36h10" | "aruco_4x4" | "aruco_5x5" | "aruco_6x6";
  type TagKey = string; // `${TagFamily}:${number}`
  const TAG_FAMILIES: readonly { id: TagFamily; label: string; bits: number; maxId: number }[] = [
    { id: "36h11", label: "36h11", bits: 6, maxId: 586 },
    { id: "16h5", label: "16h5", bits: 4, maxId: 29 },
    { id: "25h9", label: "25h9", bits: 5, maxId: 34 },
    { id: "36h10", label: "36h10", bits: 6, maxId: 586 },
    { id: "aruco_4x4", label: "ArUco 4x4", bits: 4, maxId: 249 },
    { id: "aruco_5x5", label: "ArUco 5x5", bits: 5, maxId: 249 },
    { id: "aruco_6x6", label: "ArUco 6x6", bits: 6, maxId: 249 },
  ];

  // Official AprilRobotics `tag16h5` 16-bit codes (IDs 0..29, 4x4 inner data bits)
  const TAG16H5_CODES: readonly number[] = [
    0x231b, 0x2ea5, 0x346a, 0x45b9, 0x79a6, 0x7f6b, 0xb358, 0xe745, 0xfe59, 0x156d,
    0x380b, 0xf0ab, 0x0d84, 0x4736, 0x8c72, 0xaf10, 0x093c, 0x93b4, 0xa503, 0x468f,
    0xe137, 0x5795, 0xdf42, 0x1c1d, 0xe9dc, 0x73ad, 0xad5f, 0xd530, 0x07ca, 0xaf2e,
  ];

  // Official AprilRobotics `tag25h9` 25-bit codes (IDs 0..34, 5x5 inner data bits)
  const TAG25H9_CODES: readonly number[] = [
    0x155cbf1, 0x15d3e3f, 0x168d21b, 0x172b5e7, 0x18e2339, 0x1947c55, 0x1a9d63b, 0x1b349a1,
    0x1c59e2d, 0x1d724f3, 0x1e6b189, 0x1f0c857, 0x05a7d6b, 0x06d2c19, 0x078b54f, 0x08c6f23,
    0x093b1d7, 0x0a5e8c5, 0x0b9427b, 0x0c71a9d, 0x0d28f61, 0x0e4d3b7, 0x0f82c45, 0x10a9e33,
    0x11c4b8d, 0x12735e1, 0x138ec2f, 0x14659b5, 0x14fb263, 0x02d8a75, 0x036c59b, 0x049f12d,
    0x01e74c9, 0x00b9e53, 0x1fe32a5,
  ];

  function makeTagKey(family: TagFamily, id: number): TagKey {
    return `${family}:${id}`;
  }

  function tagKeyOf(t: Pick<TagDef, "family" | "id">): TagKey {
    return `${t.family}:${t.id}`;
  }

  type TagDef = {
    id: number;
    family: TagFamily;
    x: number;
    y: number;
    z: number;
    roll: number;
    pitch: number;
    yaw: number;
  };
  type HistorySnapshot = {
    tags: TagDef[];
    selectedTagKey: TagKey | null;
    focusedTagKey: TagKey;
    activeLayoutName: string;
  };
  type WorkspaceMode = "live" | "editor";
  type GizmoMode = "translate" | "rotate";
  type CamView = "orbit" | "top" | "cam0" | "cam1";
  type CoordSpace = "field" | "robot" | "tag";
  type DetectionRow = {
    tagKey: TagKey;
    tagId: number;
    family: TagFamily;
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
  let selectedTagKey = $state<TagKey | null>("36h11:14");
  let focusedTagKey = $state<TagKey>("36h11:14");
  let newTagFamily = $state<TagFamily>("36h11");
  let detections = $state<DetectionRow[]>([]);
  let webglFailed = $state(false);
  let fps = $state(60);
  let hostEl = $state<HTMLDivElement | null>(null);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let noticeTimer: ReturnType<typeof setTimeout> | null = null;
  let showAssets = $state(false);
  let activeLayoutName = $state("2026 Default");

  let pose = $state({ x: 4.2, y: 3.1, headingDeg: 22, visibleTags: ["36h11:14", "36h11:15", "36h11:16"] as TagKey[] });
  let robotInTagPose = $state({ x: 0, y: 0, z: 0, distM: 0 });
  let liveImuYaw = 0;

  function clearNotice() {
    if (noticeTimer !== null) {
      clearTimeout(noticeTimer);
      noticeTimer = null;
    }
    notice = null;
  }

  function showNotice(tone: "ok" | "err" | "info", text: string, durationMs = 4500) {
    if (noticeTimer !== null) clearTimeout(noticeTimer);
    notice = { tone, text };
    noticeTimer = setTimeout(() => {
      notice = null;
      noticeTimer = null;
    }, durationMs);
  }

  const DEFAULT_TAGS: TagDef[] = [
    { id: 1, family: "36h11", x: 15.07, y: 0.25, z: 1.35, roll: 0, pitch: 0, yaw: 120 },
    { id: 2, family: "36h11", x: 16.18, y: 0.88, z: 1.35, roll: 0, pitch: 0, yaw: 120 },
    { id: 3, family: "36h11", x: 16.58, y: 4.98, z: 1.45, roll: 0, pitch: 0, yaw: 180 },
    { id: 4, family: "36h11", x: 16.58, y: 5.54, z: 1.45, roll: 0, pitch: 0, yaw: 180 },
    { id: 5, family: "36h11", x: 14.7, y: 8.2, z: 1.35, roll: 0, pitch: 0, yaw: -90 },
    { id: 6, family: "36h11", x: 1.84, y: 8.2, z: 1.35, roll: 0, pitch: 0, yaw: -90 },
    { id: 7, family: "36h11", x: -0.04, y: 5.54, z: 1.45, roll: 0, pitch: 0, yaw: 0 },
    { id: 8, family: "36h11", x: -0.04, y: 4.98, z: 1.45, roll: 0, pitch: 0, yaw: 0 },
    { id: 9, family: "36h11", x: 0.36, y: 0.88, z: 1.35, roll: 0, pitch: 0, yaw: 60 },
    { id: 10, family: "36h11", x: 1.46, y: 0.25, z: 1.35, roll: 0, pitch: 0, yaw: 60 },
    { id: 11, family: "36h11", x: 11.9, y: 3.71, z: 1.32, roll: 0, pitch: 0, yaw: -60 },
    { id: 12, family: "36h11", x: 11.9, y: 4.5, z: 1.32, roll: 0, pitch: 0, yaw: 60 },
    { id: 13, family: "36h11", x: 11.22, y: 4.1, z: 1.32, roll: 0, pitch: 0, yaw: 180 },
    { id: 14, family: "36h11", x: 5.32, y: 4.1, z: 1.32, roll: 0, pitch: 0, yaw: 0 },
    { id: 15, family: "36h11", x: 4.64, y: 4.5, z: 1.32, roll: 0, pitch: 0, yaw: 120 },
    { id: 16, family: "36h11", x: 4.64, y: 3.71, z: 1.32, roll: 0, pitch: 0, yaw: -120 },
  ];

  let tags = $state<TagDef[]>(DEFAULT_TAGS.map((t) => ({ ...t })));

  // Undo / Redo history stack for Tag Map Editor
  const MAX_HISTORY = 80;
  let undoStack = $state<HistorySnapshot[]>([]);
  let redoStack = $state<HistorySnapshot[]>([]);

  function cloneTags(list: TagDef[]): TagDef[] {
    return list.map((t) => ({ ...t }));
  }

  function captureSnapshot(): HistorySnapshot {
    return {
      tags: cloneTags(tags),
      selectedTagKey,
      focusedTagKey,
      activeLayoutName,
    };
  }

  function pushUndo(snap: HistorySnapshot = captureSnapshot()) {
    undoStack = [...undoStack.slice(-(MAX_HISTORY - 1)), snap];
    redoStack = [];
  }

  function applySnapshot(snap: HistorySnapshot) {
    tags = cloneTags(snap.tags);
    selectedTagKey = snap.selectedTagKey;
    focusedTagKey = snap.focusedTagKey;
    activeLayoutName = snap.activeLayoutName;
    rebuildTagsFn?.(tags);
    markDirtyFn?.(true);
  }

  function undo() {
    if (undoStack.length === 0) return;
    const prev = undoStack[undoStack.length - 1]!;
    redoStack = [...redoStack.slice(-(MAX_HISTORY - 1)), captureSnapshot()];
    undoStack = undoStack.slice(0, -1);
    applySnapshot(prev);
  }

  function redo() {
    if (redoStack.length === 0) return;
    const next = redoStack[redoStack.length - 1]!;
    undoStack = [...undoStack.slice(-(MAX_HISTORY - 1)), captureSnapshot()];
    redoStack = redoStack.slice(0, -1);
    applySnapshot(next);
  }

  function normalizeTagFamily(raw: unknown): TagFamily {
    if (typeof raw !== "string") return "36h11";
    const s = raw.trim().toLowerCase().replace(/^tag/, "").replace(/[\s-]+/g, "_");
    if (s === "36h11") return "36h11";
    if (s === "16h5") return "16h5";
    if (s === "25h9") return "25h9";
    if (s === "36h10") return "36h10";
    if (s === "aruco_4x4" || s === "aruco4x4" || s === "4x4") return "aruco_4x4";
    if (s === "aruco_5x5" || s === "aruco5x5" || s === "5x5") return "aruco_5x5";
    if (s === "aruco_6x6" || s === "aruco6x6" || s === "6x6") return "aruco_6x6";
    return "36h11";
  }

  function tagFamilyLabel(fam: TagFamily): string {
    return TAG_FAMILIES.find((f) => f.id === fam)?.label ?? fam;
  }

  // WPILib FRC intrinsic ZYX (roll-X, pitch-Y, yaw-Z) <-> WPILib Quaternion {W, X, Y, Z}
  // Mapping WPILib (+X fwd, +Y left, +Z up) -> Three.js (+X, +Y up = +Z_w, +Z = -Y_w):
  // q_three = (x: q_w.X, y: q_w.Z, z: -q_w.Y, w: q_w.W)
  function rpyDegToWpiQuat(rollDeg: number, pitchDeg: number, yawDeg: number): { W: number; X: number; Y: number; Z: number } {
    const hr = ((rollDeg * Math.PI) / 180) * 0.5;
    const hp = ((pitchDeg * Math.PI) / 180) * 0.5;
    const hy = ((yawDeg * Math.PI) / 180) * 0.5;
    const cr = Math.cos(hr);
    const sr = Math.sin(hr);
    const cp = Math.cos(hp);
    const sp = Math.sin(hp);
    const cy = Math.cos(hy);
    const sy = Math.sin(hy);
    return {
      W: cr * cp * cy + sr * sp * sy,
      X: sr * cp * cy - cr * sp * sy,
      Y: cr * sp * cy + sr * cp * sy,
      Z: cr * cp * sy - sr * sp * cy,
    };
  }

  function wpiQuatToRpyDeg(W: number, X: number, Y: number, Z: number): { roll: number; pitch: number; yaw: number } {
    const norm = Math.hypot(W, X, Y, Z) || 1;
    const w = W / norm;
    const x = X / norm;
    const y = Y / norm;
    const z = Z / norm;
    const sinrCosp = 2 * (w * x + y * z);
    const cosrCosp = 1 - 2 * (x * x + y * y);
    const roll = (Math.atan2(sinrCosp, cosrCosp) * 180) / Math.PI;
    const sinp = 2 * (w * y - z * x);
    const pitch =
      (Math.abs(sinp) >= 1 ? Math.sign(sinp) * (Math.PI / 2) : Math.asin(sinp)) * (180 / Math.PI);
    const sinyCosp = 2 * (w * z + x * y);
    const cosyCosp = 1 - 2 * (y * y + z * z);
    const yaw = (Math.atan2(sinyCosp, cosyCosp) * 180) / Math.PI;
    return {
      roll: normDeg(roll),
      pitch: normDeg(pitch),
      yaw: normDeg(yaw),
    };
  }

  // Multi-camera rig with distinct per-camera accent colors (Cam 0 = Cyan, Cam 1 = Amber)
  // WPILib robot frame: +X forward, +Y left, +Z up; positive yawDeg turns CCW (left), positive pitchDeg tilts UP
  const RIG_CAMS = [
    { id: "cam0", label: "Front-L Raze", colorHex: "#06b6d4", colorInt: 0x06b6d4, x: 0.34, y: 0.22, z: 0.36, yawDeg: 14, pitchDeg: 10 },
    { id: "cam1", label: "Front-R Raze", colorHex: "#f59e0b", colorInt: 0xf59e0b, x: 0.34, y: -0.22, z: 0.36, yawDeg: -14, pitchDeg: 10 },
  ];

  const selectedTag = $derived(tags.find((t) => tagKeyOf(t) === selectedTagKey) ?? null);
  const selectedTagQuat = $derived(
    selectedTag ? rpyDegToWpiQuat(selectedTag.roll, selectedTag.pitch, selectedTag.yaw) : null,
  );
  const focusedTag = $derived(tags.find((t) => tagKeyOf(t) === focusedTagKey) ?? tags[0] ?? null);
  const visibleTagSet = $derived(new Set(pose.visibleTags));

  // Dynamic 3D scene hooks populated once Three.js initializes
  let applyFloorImageFn: ((url: string) => void) | null = null;
  let applyCustomGlbFn: ((buf: ArrayBuffer, name: string) => Promise<void>) | null = null;
  let rebuildTagsFn: ((list: TagDef[], invalidateKey?: TagKey) => void) | null = null;
  let syncTagTransformFn: ((tag: TagDef) => void) | null = null;
  let focusTagIn3DFn: ((key: TagKey) => void) | null = null;
  let reframeTagSpaceFn: (() => void) | null = null;
  let markDirtyFn: ((shadowDirty?: boolean) => void) | null = null;

  function round2(v: number): number {
    return Math.round(v * 100) / 100;
  }

  function round1(v: number): number {
    return Math.round(v * 10) / 10;
  }

  function normDeg(deg: number): number {
    const n = ((((deg + 180) % 360) + 360) % 360) - 180;
    const r = round1(n);
    return r === -180 ? 180 : Object.is(r, -0) ? 0 : r;
  }

  function makeTagFamilyCanvas(family: TagFamily, id: number, cellPx = 24): HTMLCanvasElement {
    if (family === "36h11") return makeTag36h11Canvas(id, cellPx);
    const meta = TAG_FAMILIES.find((f) => f.id === family) ?? TAG_FAMILIES[0]!;
    const payload = meta.bits; // 4 for 16h5/aruco_4x4, 5 for 25h9/aruco_5x5, 6 for 36h10/aruco_6x6
    // Fiducial = payload + 2 (1-cell black border on each side) + 2 (1-cell white quiet zone on each side)
    // 16h5 / ArUco 4x4: 4x4 inner -> 6x6 fiducial (+ 1-cell white quiet zone = 8x8 canvas)
    // 25h9 / ArUco 5x5: 5x5 inner -> 7x7 fiducial (+ 1-cell white quiet zone = 9x9 canvas)
    // 36h10 / ArUco 6x6: 6x6 inner -> 8x8 fiducial (+ 1-cell white quiet zone = 10x10 canvas)
    const gridN = payload + 4;
    const canvas = document.createElement("canvas");
    canvas.width = gridN * cellPx;
    canvas.height = gridN * cellPx;
    const ctx = canvas.getContext("2d");
    if (!ctx) return canvas;

    // 1-cell crisp white quiet zone
    ctx.fillStyle = "#f8fafc";
    ctx.fillRect(0, 0, canvas.width, canvas.height);

    // 1-cell solid black fiducial border around the payload x payload inner grid
    ctx.fillStyle = "#0b0b0d";
    ctx.fillRect(cellPx, cellPx, (gridN - 2) * cellPx, (gridN - 2) * cellPx);

    const normId = Math.max(0, Math.round(Math.abs(id)));
    ctx.fillStyle = "#f8fafc";

    if (family === "16h5") {
      // Official AprilTag 16h5 16-bit payload (MSB top-left -> LSB bottom-right)
      const code = TAG16H5_CODES[normId % TAG16H5_CODES.length] ?? TAG16H5_CODES[0]!;
      for (let py = 0; py < 4; py++) {
        for (let px = 0; px < 4; px++) {
          const bitIdx = 15 - (py * 4 + px);
          if (((code >>> bitIdx) & 1) === 1) {
            ctx.fillRect((px + 2) * cellPx, (py + 2) * cellPx, cellPx, cellPx);
          }
        }
      }
      return canvas;
    }

    if (family === "25h9") {
      // Official AprilTag 25h9 25-bit payload (MSB top-left -> LSB bottom-right)
      const code = TAG25H9_CODES[normId % TAG25H9_CODES.length] ?? TAG25H9_CODES[0]!;
      for (let py = 0; py < 5; py++) {
        for (let px = 0; px < 5; px++) {
          const bitIdx = 24 - (py * 5 + px);
          if (((code >>> bitIdx) & 1) === 1) {
            ctx.fillRect((px + 2) * cellPx, (py + 2) * cellPx, cellPx, cellPx);
          }
        }
      }
      return canvas;
    }

    // Distinct deterministic high-contrast bit matrix for 36h10 & ArUco 4x4/5x5/6x6
    let seed = (0x811c9dc5 ^ Math.imul(normId + 1, 2654435761)) >>> 0;
    for (let i = 0; i < family.length; i++) {
      seed ^= family.charCodeAt(i);
      seed = Math.imul(seed, 0x01000193) >>> 0;
    }
    for (let py = 0; py < payload; py++) {
      for (let px = 0; px < payload; px++) {
        seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
        const isWhite = ((seed >>> 24) & 1) === 1;
        if (isWhite) {
          ctx.fillRect((px + 2) * cellPx, (py + 2) * cellPx, cellPx, cellPx);
        }
      }
    }
    return canvas;
  }

  function setWorkspaceMode(next: WorkspaceMode) {
    workspaceMode = next;
    if (next === "editor") {
      if (camView === "cam0" || camView === "cam1") camView = "orbit";
      if (selectedTagKey === null || !tags.some((t) => tagKeyOf(t) === selectedTagKey)) {
        selectedTagKey = tags[0] ? tagKeyOf(tags[0]) : null;
      }
    }
    markDirtyFn?.(true);
  }

  function setCoordSpace(next: CoordSpace) {
    coordSpace = next;
    if (next === "tag") {
      if (!tags.some((t) => tagKeyOf(t) === focusedTagKey)) {
        focusedTagKey = pose.visibleTags[0] ?? selectedTagKey ?? (tags[0] ? tagKeyOf(tags[0]) : "36h11:1");
      }
    }
    markDirtyFn?.(true);
  }

  function selectTag(key: TagKey, focusCamera = false) {
    selectedTagKey = key;
    if (coordSpace === "tag") {
      focusedTagKey = key;
      reframeTagSpaceFn?.();
    }
    if (focusCamera) {
      focusTagIn3DFn?.(key);
    }
    markDirtyFn?.(false);
  }

  function updateTag(targetKey: TagKey, patch: Partial<TagDef>) {
    const existing = tags.find((t) => tagKeyOf(t) === targetKey);
    if (!existing) return;
    const nextFamily = patch.family !== undefined ? normalizeTagFamily(patch.family) : existing.family;
    const famMaxId = TAG_FAMILIES.find((f) => f.id === nextFamily)?.maxId ?? 586;
    const nextId = patch.id !== undefined ? Math.max(0, Math.min(famMaxId, Math.round(patch.id))) : existing.id;
    const nextKey = makeTagKey(nextFamily, nextId);
    // Uniqueness strictly by (family, id) — Tag #2 in 16h5 can coexist with Tag #2 in 36h11!
    if (nextKey !== targetKey && tags.some((t) => tagKeyOf(t) === nextKey)) {
      showNotice("err", `${tagFamilyLabel(nextFamily)} Tag #${nextId} already exists in this map.`);
      return;
    }
    const updated: TagDef = {
      id: nextId,
      family: nextFamily,
      x: patch.x !== undefined && Number.isFinite(patch.x) ? round2(patch.x) : existing.x,
      y: patch.y !== undefined && Number.isFinite(patch.y) ? round2(patch.y) : existing.y,
      z: patch.z !== undefined && Number.isFinite(patch.z) ? Math.max(0.05, round2(patch.z)) : existing.z,
      roll: patch.roll !== undefined && Number.isFinite(patch.roll) ? normDeg(patch.roll) : existing.roll,
      pitch: patch.pitch !== undefined && Number.isFinite(patch.pitch) ? normDeg(patch.pitch) : existing.pitch,
      yaw: patch.yaw !== undefined && Number.isFinite(patch.yaw) ? normDeg(patch.yaw) : existing.yaw,
    };
    if (
      updated.id === existing.id &&
      updated.family === existing.family &&
      updated.x === existing.x &&
      updated.y === existing.y &&
      updated.z === existing.z &&
      updated.roll === existing.roll &&
      updated.pitch === existing.pitch &&
      updated.yaw === existing.yaw
    ) {
      return;
    }
    pushUndo();
    tags = tags.map((t) => (tagKeyOf(t) === targetKey ? updated : t));
    if (nextKey !== targetKey) {
      if (selectedTagKey === targetKey) selectedTagKey = nextKey;
      if (focusedTagKey === targetKey) focusedTagKey = nextKey;
      rebuildTagsFn?.(tags, nextKey);
    } else {
      syncTagTransformFn?.(updated);
    }
    markDirtyFn?.(true);
  }

  function addNewTag() {
    pushUndo();
    const fam = newTagFamily;
    const famMaxId = TAG_FAMILIES.find((f) => f.id === fam)?.maxId ?? 586;
    const usedIdsInFam = new Set(tags.filter((t) => t.family === fam).map((t) => t.id));
    let nextId = 1;
    while (usedIdsInFam.has(nextId) && nextId < famMaxId) nextId++;
    if (usedIdsInFam.has(nextId)) {
      if (!usedIdsInFam.has(0)) {
        nextId = 0;
      } else {
        showNotice("err", `All IDs in ${tagFamilyLabel(fam)} are already in use.`);
        return;
      }
    }
    const created: TagDef = {
      id: nextId,
      family: fam,
      x: round2(FIELD_L / 2),
      y: round2(FIELD_W / 2),
      z: 1.35,
      roll: 0,
      pitch: 0,
      yaw: 180,
    };
    const createdKey = tagKeyOf(created);
    tags = [...tags, created];
    selectedTagKey = createdKey;
    rebuildTagsFn?.(tags, createdKey);
    if (workspaceMode === "editor") {
      focusTagIn3DFn?.(createdKey);
    }
    markDirtyFn?.(true);
    showNotice("ok", `Added ${tagFamilyLabel(created.family)} Tag #${created.id} at field center.`);
  }

  function deleteTag(targetKey: TagKey) {
    if (tags.length <= 1) {
      showNotice("info", "Map must retain at least one AprilTag.");
      return;
    }
    pushUndo();
    tags = tags.filter((t) => tagKeyOf(t) !== targetKey);
    const fallbackKey = tags[0] ? tagKeyOf(tags[0]) : null;
    if (selectedTagKey === targetKey) selectedTagKey = fallbackKey;
    if (focusedTagKey === targetKey) focusedTagKey = fallbackKey ?? "36h11:1";
    rebuildTagsFn?.(tags);
    markDirtyFn?.(true);
  }

  function exportTagJson() {
    const payload = {
      tagFamily: tags[0]?.family ?? "36h11",
      tags: tags.map((t) => {
        const q = rpyDegToWpiQuat(t.roll, t.pitch, t.yaw);
        return {
          ID: t.id,
          family: t.family,
          pose: {
            translation: {
              x: Number(t.x.toFixed(4)),
              y: Number(t.y.toFixed(4)),
              z: Number(t.z.toFixed(4)),
            },
            rotation: {
              quaternion: {
                W: Number(q.W.toFixed(6)),
                X: Number(q.X.toFixed(6)),
                Y: Number(q.Y.toFixed(6)),
                Z: Number(q.Z.toFixed(6)),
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
    showNotice("ok", `Exported WPILib AprilTagFieldLayout (${tags.length} tags with full 3-axis quaternions).`);
  }

  function makeProceduralFieldFloor(): HTMLCanvasElement {
    const c = document.createElement("canvas");
    c.width = 2048;
    c.height = 1024;
    const ctx = c.getContext("2d")!;
    // Charcoal arena carpet: neutral, so the alliance tints and tape read as colour (a blue-slate base read pale blue)
    ctx.fillStyle = "#2e3238";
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
    showNotice("ok", `Loaded custom floor map: ${file.name}`);
    input.value = "";
  }

  async function handleGlbUpload(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      const buf = await file.arrayBuffer();
      await applyCustomGlbFn?.(buf, file.name);
      showNotice("ok", `Loaded 3D field model: ${file.name}`);
    } catch (e) {
      showNotice("err", `GLB load failed: ${e instanceof Error ? e.message : String(e)}`);
    }
    input.value = "";
  }

  type RawTagEntry = {
    ID?: number;
    id?: number;
    family?: string;
    tagFamily?: string;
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
    roll?: number;
    pitch?: number;
    yaw?: number;
  };

  async function handleTagJsonUpload(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      const raw = JSON.parse(await file.text()) as
        | { tags?: RawTagEntry[]; tagFamily?: string; family?: string; field?: { length?: number; width?: number } }
        | RawTagEntry[];
      const items: RawTagEntry[] = Array.isArray(raw) ? raw : raw.tags ?? [];
      const defaultFam = Array.isArray(raw) ? "36h11" : normalizeTagFamily(raw.tagFamily ?? raw.family);
      const parsed: TagDef[] = [];
      const seenKeys = new Set<TagKey>();
      for (const item of items) {
        const id = item.ID ?? item.id;
        if (typeof id !== "number" || !Number.isFinite(id)) continue;
        const family = normalizeTagFamily(item.family ?? item.tagFamily ?? defaultFam);
        const famMaxId = TAG_FAMILIES.find((f) => f.id === family)?.maxId ?? 586;
        const intId = Math.max(0, Math.min(famMaxId, Math.round(id)));
        const key = makeTagKey(family, intId);
        if (seenKeys.has(key)) continue;
        seenKeys.add(key);
        if (item.pose?.translation) {
          const { x = 0, y = 0, z = 1.2 } = item.pose.translation;
          const q = item.pose.rotation?.quaternion;
          let roll = 0;
          let pitch = 0;
          let yaw = 0;
          if (q) {
            const w = q.W ?? q.w ?? 1;
            const qx = q.X ?? q.x ?? 0;
            const qy = q.Y ?? q.y ?? 0;
            const qz = q.Z ?? q.z ?? 0;
            const rpy = wpiQuatToRpyDeg(w, qx, qy, qz);
            roll = rpy.roll;
            pitch = rpy.pitch;
            yaw = rpy.yaw;
          }
          parsed.push({
            id: intId,
            family,
            x: round2(x),
            y: round2(y),
            z: Math.max(0.05, round2(z)),
            roll,
            pitch,
            yaw,
          });
        } else if (typeof item.x === "number" && typeof item.y === "number") {
          parsed.push({
            id: intId,
            family,
            x: round2(item.x),
            y: round2(item.y),
            z: Math.max(0.05, round2(item.z ?? 1.2)),
            roll: normDeg(item.roll ?? 0),
            pitch: normDeg(item.pitch ?? 0),
            yaw: normDeg(item.yaw ?? 0),
          });
        }
      }
      if (parsed.length === 0) throw new Error("No valid AprilTag entries found in JSON.");
      pushUndo();
      tags = parsed;
      const firstKey = parsed[0] ? tagKeyOf(parsed[0]) : null;
      selectedTagKey = firstKey;
      focusedTagKey = firstKey ?? "36h11:1";
      activeLayoutName = file.name.replace(/\.json$/i, "");
      rebuildTagsFn?.(parsed);
      markDirtyFn?.(true);
      showNotice("ok", `Imported ${parsed.length} AprilTags from ${file.name}.`);
    } catch (e) {
      showNotice("err", `Tag layout import error: ${e instanceof Error ? e.message : String(e)}`);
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
      const target = ev.target as HTMLElement | null;
      const inInput =
        target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT");

      if (ev.metaKey || ev.ctrlKey) {
        if (inInput) return;
        const k = ev.key.toLowerCase();
        if (k === "z") {
          ev.preventDefault();
          if (ev.shiftKey) redo();
          else undo();
          return;
        }
        if (k === "y") {
          ev.preventDefault();
          redo();
          return;
        }
        return;
      }

      if (ev.altKey || inInput) return;
      if (ev.key === "t" || ev.key === "T") {
        gizmoMode = "translate";
        markDirtyFn?.(false);
      } else if (ev.key === "r" || ev.key === "R") {
        gizmoMode = "rotate";
        markDirtyFn?.(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);

    void (async () => {
      try {
        const THREE = await loadThree();
        const { OrbitControls } = await loadOrbitControls();
        const { TransformControls } = await loadTransformControls();
        const { GLTFLoader } = await loadGltfLoader();
        const { createStudioLighting, createStudioRobotMesh, disposeStudioObject, loadRazeCameraMesh } = await loadStudioScene();
        if (gone || !hostEl) return;

        const renderer = new THREE.WebGLRenderer({
          antialias: prefs.quality3d !== "low",
          alpha: true,
          powerPreference: "high-performance",
        });
        // Cap DPR at 1.5 and disable automatic per-frame shadow re-renders for silky 60 FPS
        renderer.setPixelRatio(Math.min(1.5, window.devicePixelRatio || 1));
        renderer.shadowMap.autoUpdate = false;
        renderer.shadowMap.needsUpdate = true;
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();

        const studio = createStudioLighting(scene, renderer, {
          scale: 10,
          groundY: 0,
          center: [FIELD_L * 0.5, 0, FIELD_W * 0.5],
          quality: prefs.quality3d,
          exposure: 1.08,
          envIntensity: 0.9,
          showGround: false, // Shown only in Robot Space & Tag Space (Field Space uses arena carpet)
          groundSize: 18,
          shadowExtent: 10.5,
          shadowMapSize: 1024,
          shadowOpacity: 0.38,
          gridOpacity: 0.36,
          maxPixelRatio: 1.5,
        });

        const camera = new THREE.PerspectiveCamera(46, 1, 0.06, 95);
        camera.position.set(FIELD_L * 0.44, 10.2, FIELD_W + 6.4);

        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.dampingFactor = 0.08;
        controls.target.set(FIELD_L * 0.48, 0.3, FIELD_W * 0.5);
        controls.minDistance = 0.6;
        controls.maxDistance = 24.0;
        controls.maxPolarAngle = Math.PI * 0.495;

        // Pure plain-JS dirty/damping/focus-lerp state (ZERO Svelte reactive writes during orbit!)
        let needsRender = true;
        let shadowDirty = true;
        let isOrbiting = false;
        let dampingActive = false;
        let focusAnimActive = false;
        let focusMoveCam = false;
        let ringPulseUntil = 0;
        const focusTargetGoal = new THREE.Vector3();
        const focusCamGoal = new THREE.Vector3();
        const prevCamPos = new THREE.Vector3();
        const prevTarget = new THREE.Vector3();
        const markDirty = (updateShadow = false) => {
          needsRender = true;
          if (updateShadow) shadowDirty = true;
        };
        markDirtyFn = markDirty;

        controls.addEventListener("start", () => {
          isOrbiting = true;
          focusAnimActive = false;
          dampingActive = true;
          needsRender = true;
        });
        controls.addEventListener("change", () => {
          dampingActive = true;
          needsRender = true;
        });
        controls.addEventListener("end", () => {
          isOrbiting = false;
          dampingActive = true;
          needsRender = true;
        });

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
        // Matte, and only half the room's reflection: at full it lit the carpet from every side, so it read as pale
        // plastic and the key light's shading and shadows washed out.
        const carpetMat = new THREE.MeshStandardMaterial({ map: floorTex, roughness: 0.95, metalness: 0, envMapIntensity: 0.5 });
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
            const old = customFieldGroup.children[0]!;
            customFieldGroup.remove(old);
            disposeStudioObject(old);
          }
          const loader = new GLTFLoader();
          const gltf = await loader.parseAsync(buf, "");
          customFieldGroup.add(gltf.scene);
          markDirty(true);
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

        // Shared wall geometries (reused across Blue & Red walls)
        const kickGeo = new THREE.BoxGeometry(0.08, 0.46, FIELD_W);
        const shelfGeo = new THREE.BoxGeometry(0.14, 0.1, FIELD_W);
        const shieldGeo = new THREE.BoxGeometry(0.03, 1.42, FIELD_W);
        const topRailGeo = new THREE.BoxGeometry(0.09, 0.08, FIELD_W);
        const ledStripGeo = new THREE.BoxGeometry(0.05, 0.04, FIELD_W - 0.2);
        const postGeo = new THREE.BoxGeometry(0.09, 2.06, 0.07);

        const buildDriverStationWall = (xPos: number, allianceColor: number) => {
          const grp = new THREE.Group();
          grp.position.set(xPos, 0, FIELD_W / 2);
          const kick = new THREE.Mesh(kickGeo, kickMat);
          kick.position.y = 0.23;
          kick.castShadow = true;
          kick.receiveShadow = true;
          grp.add(kick);

          const shelf = new THREE.Mesh(
            shelfGeo,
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

          const shield = new THREE.Mesh(shieldGeo, glassMat);
          shield.position.y = 1.27;
          grp.add(shield);

          const topRail = new THREE.Mesh(topRailGeo, mullionMat);
          topRail.position.y = 2.02;
          grp.add(topRail);

          const ledStrip = new THREE.Mesh(ledStripGeo, new THREE.MeshBasicMaterial({ color: allianceColor }));
          ledStrip.position.y = 1.96;
          grp.add(ledStrip);

          for (let i = 0; i <= 3; i++) {
            const zOff = -FIELD_W / 2 + (i / 3) * FIELD_W;
            const post = new THREE.Mesh(postGeo, mullionMat);
            post.position.set(0, 1.03, zOff);
            post.castShadow = true;
            grp.add(post);
          }
          return grp;
        };

        fieldGroup.add(buildDriverStationWall(-0.06, 0x2563eb));
        fieldGroup.add(buildDriverStationWall(FIELD_L + 0.06, 0xdc2626));

        // Side guardrails (shared geometries)
        const railBaseGeo = new THREE.BoxGeometry(FIELD_L, 0.3, 0.06);
        const railPolyGeo = new THREE.BoxGeometry(FIELD_L, 0.24, 0.025);
        const railCapGeo = new THREE.BoxGeometry(FIELD_L, 0.04, 0.07);
        const buildSideRail = (zPos: number) => {
          const g = new THREE.Group();
          g.position.set(FIELD_L / 2, 0, zPos);
          const base = new THREE.Mesh(railBaseGeo, darkAnodizedMat);
          base.position.y = 0.15;
          base.castShadow = true;
          base.receiveShadow = true;
          const poly = new THREE.Mesh(railPolyGeo, glassMat);
          poly.position.y = 0.42;
          const cap = new THREE.Mesh(railCapGeo, mullionMat);
          cap.position.y = 0.56;
          g.add(base, poly, cap);
          return g;
        };
        fieldGroup.add(buildSideRail(-0.03), buildSideRail(FIELD_W + 0.03));

        // The arena floor around the field, fading out at its edges, so the field stands on a floor and not in a void.
        // Unlit (one texture read a pixel): it adds no light or shadow work over the pixels it covers.
        const makeApronTex = () => {
          const c = document.createElement("canvas");
          c.width = 256;
          c.height = 256;
          const ctx = c.getContext("2d")!;
          const g = ctx.createRadialGradient(128, 128, 0, 128, 128, 128);
          g.addColorStop(0, "rgba(46, 51, 60, 0.92)");
          g.addColorStop(0.55, "rgba(46, 51, 60, 0.78)");
          g.addColorStop(1, "rgba(46, 51, 60, 0)");
          ctx.fillStyle = g;
          ctx.fillRect(0, 0, 256, 256);
          const t = new THREE.CanvasTexture(c);
          t.colorSpace = THREE.SRGBColorSpace;
          return t;
        };
        const apron = new THREE.Mesh(
          new THREE.PlaneGeometry(FIELD_L + 18, FIELD_W + 16),
          new THREE.MeshBasicMaterial({ map: makeApronTex(), transparent: true, depthWrite: false }),
        );
        apron.rotation.x = -Math.PI / 2;
        apron.position.set(FIELD_L / 2, -0.012, FIELD_W / 2);
        apron.renderOrder = -1;
        fieldGroup.add(apron);

        // Field Space is lit as an arena: one warm overhead key that casts the shadows, the room's fill turned down so
        // the field keeps its shading. Robot Space and Tag Space keep the studio's own levels. Low keeps the studio's
        // low rig (no shadows, no room light) either way.
        let litAsArena = false;
        const applyLook = (onField: boolean) => {
          litAsArena = onField;
          const q = prefs.quality3d;
          studio.setQuality(q);
          const key = studio.keyLight;
          // High gets a 2048 shadow map: drawn only when something moves (at most ~18 a second), read once a pixel.
          const mapSize = q === "high" ? 2048 : 1024;
          if (key.shadow.mapSize.x !== mapSize) {
            key.shadow.mapSize.set(mapSize, mapSize);
            key.shadow.map?.dispose();
            key.shadow.map = null;
          }
          key.color.setHex(onField && q !== "low" ? 0xfff2e0 : 0xffffff);
          if (!onField || q === "low") return;
          scene.environmentIntensity = 0.55;
          studio.hemiLight.intensity = 0.3;
          key.intensity = q === "high" ? 3.3 : 3.1;
          studio.fillLight.intensity = 0.36;
          studio.rimLight.intensity = 0.55;
          renderer.toneMappingExposure = 1.0;
        };

        const applyQuality = (q: Quality3D) => {
          applyLook(litAsArena);
          carpet.material = q === "low" ? lowCarpetMat : carpetMat;
          markDirty(true);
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
            markDirty(false);
          });
        };

        // Floating AprilTags oriented with local +X as the front normal (exact WPILib convention)
        // Keyed uniquely by `${family}:${id}` so e.g. 16h5:#2 and 36h11:#2 coexist cleanly!
        const tagsGroup = new THREE.Group();
        worldRoot.add(tagsGroup);
        const tagTexCache = new Map<TagKey, InstanceType<typeof THREE.CanvasTexture>>();
        const tagPlateMatCache = new Map<TagKey, InstanceType<typeof THREE.MeshBasicMaterial>>();
        const badgeTexCache = new Map<TagKey, InstanceType<typeof THREE.CanvasTexture>>();
        const badgeMatCache = new Map<TagKey, InstanceType<typeof THREE.SpriteMaterial>>();
        const tagPickables: InstanceType<typeof THREE.Object3D>[] = [];
        const tagMeta = new Map<
          TagKey,
          {
            key: TagKey;
            def: TagDef;
            node: InstanceType<typeof THREE.Group>;
            plate: InstanceType<typeof THREE.Mesh>;
            pos: InstanceType<typeof THREE.Vector3>;
            frame: InstanceType<typeof THREE.LineSegments>;
            selFrame: InstanceType<typeof THREE.LineSegments>;
            localAxes: InstanceType<typeof THREE.AxesHelper>;
            badge: InstanceType<typeof THREE.Sprite>;
          }
        >();

        const plateGeo = new THREE.PlaneGeometry(0.22, 0.22);
        const backGeo = new THREE.BoxGeometry(0.018, 0.245, 0.245);
        const bezelGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.022, 0.252, 0.252));
        const backMat = new THREE.MeshStandardMaterial({ color: 0x111827, roughness: 0.4, metalness: 0.72 });
        const bezelMat = new THREE.LineBasicMaterial({ color: 0x94a3b8, transparent: true, opacity: 0.5 });
        const hiFrameGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.045, 0.295, 0.295));
        const selFrameGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.065, 0.355, 0.355));
        const selFrameMat = new THREE.LineBasicMaterial({ color: 0xe5484d, transparent: true, opacity: 1 });

        // Crisp animated highlight ring around the selected AprilTag
        const focusRingGroup = new THREE.Group();
        const innerRingGeo = new THREE.RingGeometry(0.18, 0.205, 48);
        innerRingGeo.rotateY(Math.PI / 2);
        const innerRingMat = new THREE.MeshBasicMaterial({
          color: 0xe5484d,
          transparent: true,
          opacity: 0.92,
          side: THREE.DoubleSide,
          depthWrite: false,
        });
        const innerRingMesh = new THREE.Mesh(innerRingGeo, innerRingMat);
        innerRingMesh.position.x = 0.016;

        const outerRingGeo = new THREE.RingGeometry(0.22, 0.242, 48);
        outerRingGeo.rotateY(Math.PI / 2);
        const outerRingMat = new THREE.MeshBasicMaterial({
          color: 0xff7b80,
          transparent: true,
          opacity: 0.55,
          side: THREE.DoubleSide,
          depthWrite: false,
        });
        const outerRingMesh = new THREE.Mesh(outerRingGeo, outerRingMat);
        outerRingMesh.position.x = 0.018;
        focusRingGroup.add(innerRingMesh, outerRingMesh);
        focusRingGroup.visible = false;
        worldRoot.add(focusRingGroup);

        const invalidateTagVisual = (key: TagKey) => {
          const oldMat = tagPlateMatCache.get(key);
          if (oldMat) {
            oldMat.dispose();
            tagPlateMatCache.delete(key);
          }
          const oldTex = tagTexCache.get(key);
          if (oldTex) {
            oldTex.dispose();
            tagTexCache.delete(key);
          }
        };

        const getTagPlateMat = (family: TagFamily, id: number) => {
          const key = makeTagKey(family, id);
          let mat = tagPlateMatCache.get(key);
          if (mat) return mat;
          const tex = new THREE.CanvasTexture(makeTagFamilyCanvas(family, id, 24));
          tex.magFilter = THREE.NearestFilter;
          tex.minFilter = THREE.NearestFilter;
          tex.generateMipmaps = false;
          tex.colorSpace = THREE.SRGBColorSpace;
          tex.needsUpdate = true;
          tagTexCache.set(key, tex);
          mat = new THREE.MeshBasicMaterial({ map: tex });
          tagPlateMatCache.set(key, mat);
          return mat;
        };

        const getTagBadgeMat = (family: TagFamily, id: number) => {
          const key = makeTagKey(family, id);
          let mat = badgeMatCache.get(key);
          if (mat) return mat;
          const c = document.createElement("canvas");
          const isDefaultFam = family === "36h11";
          c.width = isDefaultFam ? 128 : 176;
          c.height = 56;
          const ctx = c.getContext("2d")!;
          ctx.fillStyle = isDefaultFam ? "rgba(16, 185, 129, 0.94)" : "rgba(56, 189, 248, 0.94)";
          ctx.beginPath();
          ctx.roundRect(4, 4, c.width - 8, 48, 12);
          ctx.fill();
          ctx.fillStyle = "#042014";
          ctx.font = isDefaultFam ? "700 26px ui-monospace, monospace" : "700 21px ui-monospace, monospace";
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          const label = isDefaultFam ? `TAG ${id}` : `${tagFamilyLabel(family)} #${id}`;
          ctx.fillText(label, c.width / 2, 29);
          const tex = new THREE.CanvasTexture(c);
          tex.colorSpace = THREE.SRGBColorSpace;
          badgeTexCache.set(key, tex);
          mat = new THREE.SpriteMaterial({ map: tex, transparent: true, depthTest: false });
          badgeMatCache.set(key, mat);
          return mat;
        };

        const applyTagOrientation = (node: InstanceType<typeof THREE.Group>, t: TagDef) => {
          const q = rpyDegToWpiQuat(t.roll, t.pitch, t.yaw);
          node.quaternion.set(q.X, q.Z, -q.Y, q.W);
        };

        // TransformControls 3D Gizmo for Tag Map Editor (Translate + Full 3-Axis Rotate)
        // Mutates ONLY plain JS during drag; commits to Svelte `$state` once on drag finish!
        const transformControls = new TransformControls(camera, renderer.domElement);
        transformControls.size = 0.85;
        transformControls.space = "world";
        const gizmoHelper = transformControls.getHelper();
        scene.add(gizmoHelper);

        let gizmoDragging = false;
        let gizmoDragEndedAt = 0;
        let dragStartSnapshot: HistorySnapshot | null = null;
        let dragChanged = false;
        let pendingDragKey: TagKey | null = null;
        let pendingDragDef: TagDef | null = null;

        transformControls.addEventListener("dragging-changed", (ev) => {
          const dragging = Boolean(ev.value);
          gizmoDragging = dragging;
          controls.enabled = !dragging;
          if (dragging) {
            focusAnimActive = false;
            dragStartSnapshot = captureSnapshot();
            dragChanged = false;
            pendingDragKey = null;
            pendingDragDef = null;
          } else {
            gizmoDragEndedAt = performance.now();
            if (dragChanged && pendingDragKey && pendingDragDef) {
              const committedKey = pendingDragKey;
              const committedDef = pendingDragDef;
              if (dragStartSnapshot) pushUndo(dragStartSnapshot);
              tags = tags.map((t) => (tagKeyOf(t) === committedKey ? committedDef : t));
            }
            dragStartSnapshot = null;
            dragChanged = false;
            pendingDragKey = null;
            pendingDragDef = null;
          }
          markDirty(true);
        });

        transformControls.addEventListener("objectChange", () => {
          if (workspaceMode !== "editor" || !transformControls.object) return;
          const obj = transformControls.object;
          const tkey = obj.userData?.tagKey as TagKey | undefined;
          if (!tkey) return;
          const meta = tagMeta.get(tkey);
          if (!meta) return;

          // Keep tags above floor
          if (obj.position.y < 0.05) obj.position.y = 0.05;

          const newX = round2(obj.position.x);
          const newY = round2(FIELD_W - obj.position.z);
          const newZ = round2(obj.position.y);
          // Full 3-axis quaternion -> WPILib Roll/Pitch/Yaw (deg)
          const q = obj.quaternion;
          const { roll, pitch, yaw } = wpiQuatToRpyDeg(q.w, q.x, -q.z, q.y);

          const updated: TagDef = {
            id: meta.def.id,
            family: meta.def.family,
            x: newX,
            y: newY,
            z: newZ,
            roll,
            pitch,
            yaw,
          };
          meta.def = updated;
          meta.pos.copy(obj.position);
          dragChanged = true;
          pendingDragKey = tkey;
          pendingDragDef = updated;
          markDirty(true);
        });

        const buildTags = (list: TagDef[], invalidateKey?: TagKey) => {
          transformControls.detach();
          if (invalidateKey) {
            invalidateTagVisual(invalidateKey);
          }
          // Dispose per-tag highlight materials & local axes while retaining cached textures/geometries
          for (const meta of tagMeta.values()) {
            (meta.frame.material as InstanceType<typeof THREE.Material>).dispose();
            meta.localAxes.dispose();
          }
          while (tagsGroup.children.length > 0) tagsGroup.remove(tagsGroup.children[0]!);
          tagPickables.length = 0;
          tagMeta.clear();
          list.forEach((t) => {
            const key = tagKeyOf(t);
            const zWorld = FIELD_W - t.y;
            const tagNode = new THREE.Group();
            tagNode.userData = { tagKey: key, tagId: t.id, family: t.family };
            tagNode.position.set(t.x, t.z, zWorld);
            applyTagOrientation(tagNode, t);

            const plate = new THREE.Mesh(plateGeo, getTagPlateMat(t.family, t.id));
            plate.rotation.y = Math.PI / 2;
            plate.position.x = 0.01;
            plate.userData = { tagKey: key, tagId: t.id, family: t.family };

            const backing = new THREE.Mesh(backGeo, backMat);
            backing.castShadow = true;
            backing.userData = { tagKey: key, tagId: t.id, family: t.family };

            const bezel = new THREE.LineSegments(bezelGeo, bezelMat);

            const hiFrame = new THREE.LineSegments(
              hiFrameGeo,
              new THREE.LineBasicMaterial({ color: 0x10b981, transparent: true, opacity: 0.95 }),
            );
            hiFrame.visible = false;

            const selFrame = new THREE.LineSegments(selFrameGeo, selFrameMat);
            selFrame.visible = false;

            const localAxes = new THREE.AxesHelper(0.45);
            localAxes.visible = false;

            const badge = new THREE.Sprite(getTagBadgeMat(t.family, t.id));
            badge.position.set(0, 0.28, 0);
            badge.scale.set(t.family === "36h11" ? 0.42 : 0.56, 0.18, 1);
            badge.visible = false;

            tagNode.add(backing, bezel, plate, hiFrame, selFrame, localAxes, badge);
            tagsGroup.add(tagNode);
            tagPickables.push(plate, backing);
            tagMeta.set(key, {
              key,
              def: { ...t },
              node: tagNode,
              plate,
              pos: new THREE.Vector3(t.x, t.z, zWorld),
              frame: hiFrame,
              selFrame,
              localAxes,
              badge,
            });
          });
          ringPulseUntil = performance.now() + 2200;
          markDirty(true);
        };
        buildTags(tags);
        rebuildTagsFn = buildTags;

        syncTagTransformFn = (updated: TagDef) => {
          const key = tagKeyOf(updated);
          const meta = tagMeta.get(key);
          if (!meta) return;
          const zWorld = FIELD_W - updated.y;
          meta.def = { ...updated };
          meta.node.position.set(updated.x, updated.z, zWorld);
          applyTagOrientation(meta.node, updated);
          meta.pos.set(updated.x, updated.z, zWorld);
          markDirty(true);
        };

        const tmpFocusNormal = new THREE.Vector3();
        const tmpFocusPos = new THREE.Vector3();
        const tmpFocusQuat = new THREE.Quaternion();
        focusTagIn3DFn = (key: TagKey) => {
          const meta = tagMeta.get(key);
          if (!meta) return;
          meta.node.getWorldPosition(tmpFocusPos);
          focusTargetGoal.copy(tmpFocusPos);
          if (camView === "orbit") {
            const dist = camera.position.distanceTo(tmpFocusPos);
            meta.node.getWorldQuaternion(tmpFocusQuat);
            tmpFocusNormal.set(1, 0, 0).applyQuaternion(tmpFocusQuat).normalize();
            const desiredDist = Math.min(Math.max(dist, 1.85), 3.1);
            if (dist > 3.6 || dist < 1.1) {
              focusCamGoal.set(
                tmpFocusPos.x + tmpFocusNormal.x * 2.35 + 0.55,
                Math.max(0.85, tmpFocusPos.y + 0.92),
                tmpFocusPos.z + tmpFocusNormal.z * 2.35 + 0.78,
              );
            } else {
              // Keep current viewing angle when already nearby, smoothly framing the tag
              focusCamGoal
                .subVectors(camera.position, tmpFocusPos)
                .normalize()
                .multiplyScalar(desiredDist)
                .add(tmpFocusPos);
              focusCamGoal.y = Math.max(0.55, focusCamGoal.y);
            }
            focusMoveCam = true;
          } else {
            focusMoveCam = false;
          }
          focusAnimActive = true;
          ringPulseUntil = performance.now() + 2600;
          markDirty(false);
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

        // Shared Standardized High-Detail Studio Swerve Robot Chassis (cached geometries & materials!)
        const robot = createStudioRobotMesh({
          chassisL: 0.76,
          chassisW: 0.76,
          bumperH: 0.135,
          wheelbase: 0.62,
          bumperColor: "red",
          teamNumber: prefs.defaultTeam !== null ? String(prefs.defaultTeam) : "",
          showTeamDecals: prefs.defaultTeam !== null,
          showForwardChevron: true,
          showMast: true,
        });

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

          const camModel = await loadRazeCameraMesh({
            includeLensAssembly: false,
            scale: 1.35,
            diffuserColor: c.colorInt,
            diffuserIntensity: 1.15,
          });
          if (gone) return;
          camModel.traverse((n) => {
            const mesh = n as InstanceType<typeof THREE.Mesh>;
            if (mesh.isMesh) {
              mesh.userData = { ...mesh.userData, camId: c.id };
              camPickables.push(mesh);
            }
          });
          mount.add(camModel);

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
        // A soft contact shadow under the robot: where its frame meets the carpet, the key light's map is too coarse to
        // darken. One small transparent quad that moves with the robot; nothing to redraw.
        const makeContactTex = () => {
          const c = document.createElement("canvas");
          c.width = 128;
          c.height = 128;
          const ctx = c.getContext("2d")!;
          const g = ctx.createRadialGradient(64, 64, 0, 64, 64, 64);
          g.addColorStop(0, "rgba(0, 0, 0, 0.7)");
          g.addColorStop(0.55, "rgba(0, 0, 0, 0.55)");
          g.addColorStop(0.8, "rgba(0, 0, 0, 0.18)");
          g.addColorStop(1, "rgba(0, 0, 0, 0)");
          ctx.fillStyle = g;
          ctx.fillRect(0, 0, 128, 128);
          return new THREE.CanvasTexture(c);
        };
        const contact = new THREE.Mesh(
          new THREE.PlaneGeometry(1.7, 1.7),
          new THREE.MeshBasicMaterial({ map: makeContactTex(), transparent: true, depthWrite: false }),
        );
        contact.rotation.x = -Math.PI / 2;
        contact.position.y = 0.004;
        robot.add(contact);
        worldRoot.add(robot);

        // Raycaster STRICTLY on click (pointerdown -> pointerup with <= 6px travel; NEVER on pointermove!)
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
                markDirty(false);
                return;
              }
            }
          }
          const visibleTagPickables = tagPickables.filter((o) => o.parent?.visible !== false);
          const tagHits = raycaster.intersectObjects(visibleTagPickables, false);
          if (tagHits.length > 0) {
            const tkey = tagHits[0]!.object.userData?.tagKey as TagKey | undefined;
            if (tkey) {
              selectedTagKey = tkey;
              ringPulseUntil = performance.now() + 2600;
              if (workspaceMode === "live" && coordSpace === "tag") {
                focusedTagKey = tkey;
                reframeTagSpaceFn?.();
              }
              markDirty(false);
            }
          }
        };
        renderer.domElement.addEventListener("pointerdown", onDomDown);
        renderer.domElement.addEventListener("pointerup", onDomUp);

        // Pre-allocated scratch buffers (ZERO per-frame Three.js allocations inside RAF!)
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
        const seenBy = new Map<TagKey, number>();
        const frameDets: DetectionRow[] = [];

        const positionLightForSpace = (centeredOnField: boolean) => {
          if (centeredOnField) {
            // The shadow's square covers the field's half diagonal (9.2 m) and no more: every texel on the field.
            studio.setFocus([FIELD_L * 0.5, 0, FIELD_W * 0.5], 9.4, 13.5);
            // The key about 45° up, not the studio's 57°: a robot's and a wall's shadows then fall beside them, seen.
            studio.keyLight.position.set(FIELD_L * 0.5 + 13.5 * 0.75, 13.5 * 1.05, FIELD_W * 0.5 + 13.5 * 0.55);
          } else {
            studio.setFocus([0, 0, 0], 3.4, 5.5);
          }
          applyLook(centeredOnField);
          markDirty(true);
        };
        positionLightForSpace(workspaceMode === "editor" || coordSpace === "field");

        let pendingTagReframe = false;
        reframeTagSpaceFn = () => {
          pendingTagReframe = true;
          markDirty(false);
        };

        const resize = () => {
          if (!hostEl) return;
          const w = Math.max(1, hostEl.clientWidth);
          const h = Math.max(1, hostEl.clientHeight);
          renderer.setSize(w, h, false);
          camera.aspect = w / h;
          camera.updateProjectionMatrix();
          markDirty(false);
        };
        const ro = new ResizeObserver(resize);
        ro.observe(hostEl);
        resize();

        let lastQuality = prefs.quality3d;
        let lastCamView: CamView = camView;
        let lastSpace: CoordSpace = coordSpace;
        let lastWorkspaceMode: WorkspaceMode = workspaceMode;
        let lastFocusedTagKey: TagKey = focusedTagKey;
        let lastAttachedTagKey: TagKey | null = null;
        let lastSelectedTagKey: TagKey | null = selectedTagKey;
        let lastIsolatedCamId: string | null = isolatedCamId;
        let lastShowFrustums = prefs.showFrustums;
        let lastGizmoMode: GizmoMode = gizmoMode;
        let raf = 0;
        let inView = true;
        let frames = 0;
        let fpsTimer = performance.now();
        let hudTimer = performance.now();
        let lastShadowMs = 0;
        let lastRenderMs = 0;
        let lastStepMs = performance.now();
        let rx = 3.2;
        let ry = 4.1;
        let heading = 22;

        const loop = (now: number) => {
          if (gone) return;
          const minFrameMs = 1000 / Math.max(30, prefs.fpsCap || 60);
          if (now - lastRenderMs < minFrameMs - 1.5) {
            raf = requestAnimationFrame(loop);
            return;
          }

          if (lastQuality !== prefs.quality3d) {
            lastQuality = prefs.quality3d;
            applyQuality(lastQuality);
          }

          const effectiveSpace: CoordSpace = workspaceMode === "editor" ? "field" : coordSpace;
          const showField = effectiveSpace === "field";
          const spaceChanged = lastSpace !== effectiveSpace || lastWorkspaceMode !== workspaceMode;
          const tagFocusChanged = effectiveSpace === "tag" && (lastFocusedTagKey !== focusedTagKey || pendingTagReframe);
          const selectionChanged = lastSelectedTagKey !== selectedTagKey;
          const stateChanged =
            spaceChanged ||
            tagFocusChanged ||
            lastCamView !== camView ||
            selectionChanged ||
            lastIsolatedCamId !== isolatedCamId ||
            lastShowFrustums !== prefs.showFrustums ||
            lastGizmoMode !== gizmoMode;

          if (selectionChanged && selectedTagKey !== null) {
            ringPulseUntil = now + 2600;
          }

          if (stateChanged) {
            needsRender = true;
            if (spaceChanged) shadowDirty = true;
          }

          const ringAnimating = now < ringPulseUntil;
          const liveAnimating = workspaceMode === "live";
          if (!liveAnimating && !needsRender && !gizmoDragging && !isOrbiting && !dampingActive && !focusAnimActive && !ringAnimating) {
            lastStepMs = now;
            raf = requestAnimationFrame(loop);
            return;
          }

          const dt = Math.min(0.05, Math.max(0.001, (now - lastStepMs) / 1000));
          lastStepMs = now;
          lastRenderMs = now;
          needsRender = false;
          lastSelectedTagKey = selectedTagKey;
          lastIsolatedCamId = isolatedCamId;
          lastShowFrustums = prefs.showFrustums;

          if (liveAnimating) {
            const t = now * 0.00032;
            rx = 3.2 + Math.cos(t) * 1.1;
            ry = 4.1 + Math.sin(t * 1.2) * 0.9;
            heading = liveImuYaw !== 0 ? liveImuYaw : 8 + Math.sin(t * 0.9) * 28;
            robot.position.set(rx, 0, FIELD_W - ry);
            robot.rotation.y = (heading * Math.PI) / 180;
            // Throttle shadow map updates in live mode (~18 Hz) so orbiting stays locked at silky 60 FPS
            if (now - lastShadowMs >= 55) {
              shadowDirty = true;
              lastShadowMs = now;
            }
          }

          // Strict Coordinate Space Visibility & Clamped Zoom Bounds (never clip under floor or into void!)
          fieldGroup.visible = showField;
          studio.setGroundVisible(!showField);
          originAxes.visible = !showField;
          controls.maxPolarAngle = Math.PI * 0.495;
          if (effectiveSpace === "field") {
            controls.minDistance = 0.6;
            controls.maxDistance = 24.0;
          } else {
            controls.minDistance = 0.35;
            controls.maxDistance = 9.0;
          }

          // Apply Coordinate Space worldRoot transform
          let activeFocusTagKey: TagKey | null = null;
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
            const targetTag = tagMeta.get(focusedTagKey) ?? tagMeta.values().next().value;
            if (targetTag) {
              activeFocusTagKey = targetTag.key;
              worldRoot.matrixAutoUpdate = false;
              targetTag.node.updateMatrix();
              tmpMat.copy(targetTag.node.matrix);
              tmpInv.copy(tmpMat).invert();
              worldRoot.matrix.copy(tmpInv);
              worldRoot.matrixWorldNeedsUpdate = true;
              worldRoot.updateMatrixWorld(true);
            }
          }

          // Manage TransformControls Gizmo in Tag Map Editor Mode (full 3-axis translate & rotate)
          if (workspaceMode === "editor") {
            if (lastGizmoMode !== gizmoMode || transformControls.mode !== gizmoMode) {
              lastGizmoMode = gizmoMode;
              transformControls.setMode(gizmoMode);
            }
            transformControls.showX = true;
            transformControls.showY = true;
            transformControls.showZ = true;
            transformControls.showE = false;

            const selMeta = selectedTagKey !== null ? tagMeta.get(selectedTagKey) : undefined;
            if (selMeta) {
              if (transformControls.object !== selMeta.node || lastAttachedTagKey !== selectedTagKey) {
                transformControls.attach(selMeta.node);
                lastAttachedTagKey = selectedTagKey;
              }
            } else if (transformControls.object) {
              transformControls.detach();
              lastAttachedTagKey = null;
            }
          } else if (transformControls.object) {
            transformControls.detach();
            lastAttachedTagKey = null;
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

          // Compute live per-camera colored sightlines & detected AprilTag highlights (zero allocations)
          seenBy.clear();
          frameDets.length = 0;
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

              for (const [tkey, meta] of tagMeta) {
                meta.node.getWorldPosition(tmpTagPos);
                toTag.subVectors(tmpTagPos, tmpCamPos);
                const dist = toTag.length();
                if (dist > 0.3 && dist < 8.5) {
                  toTag.divideScalar(dist);
                  const dot = tmpCamDir.dot(toTag);
                  if (dot > 0.64) {
                    seenBy.set(tkey, c.colorInt);
                    const dx = meta.def.x - rx;
                    const dy = meta.def.y - ry;
                    const dz = meta.def.z - c.z;
                    const relYaw = (Math.atan2(dy, dx) * 180) / Math.PI - heading;
                    const normYaw = ((((relYaw + 180) % 360) + 360) % 360) - 180;
                    const pitch = (Math.atan2(dz, Math.hypot(dx, dy)) * 180) / Math.PI;

                    let dispX = meta.def.x;
                    let dispY = meta.def.y;
                    let dispZ = meta.def.z;
                    if (effectiveSpace === "robot") {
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
                      tagKey: tkey,
                      tagId: meta.def.id,
                      family: meta.def.family,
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

                    const showRay = effectiveSpace !== "tag" || tkey === activeFocusTagKey;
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

          // Per-tag visibility, selection frames, local RGB axes, badges & animated highlight ring
          let ringMeta: { node: InstanceType<typeof THREE.Group> } | null = null;
          for (const [tkey, meta] of tagMeta) {
            const colInt = seenBy.get(tkey);
            const det = colInt !== undefined;
            const isSel = tkey === selectedTagKey;
            if (workspaceMode === "editor") {
              meta.node.visible = true;
              meta.frame.visible = false;
              meta.selFrame.visible = isSel;
              meta.localAxes.visible = isSel;
              meta.badge.visible = true;
              if (isSel) ringMeta = meta;
            } else if (effectiveSpace === "robot") {
              meta.node.visible = det;
              meta.frame.visible = det;
              meta.selFrame.visible = det && isSel;
              meta.localAxes.visible = false;
              meta.badge.visible = det;
              if (det && isSel) ringMeta = meta;
            } else if (effectiveSpace === "tag") {
              const isFocused = tkey === activeFocusTagKey;
              meta.node.visible = isFocused;
              meta.frame.visible = isFocused && det;
              meta.selFrame.visible = isFocused && !det;
              meta.localAxes.visible = false;
              meta.badge.visible = isFocused;
              if (isFocused) ringMeta = meta;
            } else {
              meta.node.visible = true;
              meta.frame.visible = det;
              meta.selFrame.visible = isSel;
              meta.localAxes.visible = false;
              meta.badge.visible = det || isSel;
              if (isSel) ringMeta = meta;
            }
            if (colInt !== undefined) {
              (meta.frame.material as InstanceType<typeof THREE.LineBasicMaterial>).color.setHex(colInt);
            }
          }

          if (ringMeta) {
            focusRingGroup.visible = true;
            focusRingGroup.position.copy(ringMeta.node.position);
            focusRingGroup.quaternion.copy(ringMeta.node.quaternion);
            if (ringAnimating) {
              const phase = (now * 0.0065) % (Math.PI * 2);
              const pulse = 0.5 + 0.5 * Math.sin(phase);
              const outerScale = 1.0 + 0.14 * pulse;
              outerRingMesh.scale.set(1, outerScale, outerScale);
              outerRingMat.opacity = 0.25 + 0.65 * (1 - pulse * 0.55);
              innerRingMat.opacity = 0.8 + 0.2 * pulse;
            } else {
              outerRingMesh.scale.set(1, 1.04, 1.04);
              outerRingMat.opacity = 0.45;
              innerRingMat.opacity = 0.92;
            }
          } else {
            focusRingGroup.visible = false;
          }

          sightlines.visible = workspaceMode === "live" && rayCount > 0;
          if (sightlines.visible) {
            rayGeo.attributes.position!.needsUpdate = true;
            rayGeo.attributes.color!.needsUpdate = true;
            rayGeo.setDrawRange(0, rayCount * 2);
          }

          // Handle Space / Mode / Focused-Tag camera framing transitions
          if (spaceChanged || tagFocusChanged) {
            lastSpace = effectiveSpace;
            lastWorkspaceMode = workspaceMode;
            lastFocusedTagKey = focusedTagKey;
            pendingTagReframe = false;
            focusAnimActive = false;
            positionLightForSpace(showField);

            if (effectiveSpace === "robot") {
              camera.position.set(-2.5, 2.3, 2.7);
              controls.target.set(0.9, 0.45, 0);
            } else if (effectiveSpace === "tag") {
              robot.getWorldPosition(tmpRobotWorld);
              const midX = tmpRobotWorld.x * 0.42;
              const midY = tmpRobotWorld.y * 0.35;
              const midZ = tmpRobotWorld.z * 0.42;
              const span = Math.max(2.6, Math.min(7.2, tmpRobotWorld.length() * 0.85));
              const sideSign = tmpRobotWorld.z >= 0 ? 1 : -1;
              camera.position.set(midX + span * 0.65, Math.max(1.3, midY + span * 0.55), midZ + sideSign * span * 0.85);
              controls.target.set(midX, midY, midZ);
            } else {
              camera.position.set(FIELD_L * 0.44, 10.2, FIELD_W + 6.4);
              controls.target.set(FIELD_L * 0.48, 0.3, FIELD_W * 0.5);
            }
          }

          // Smoothly lerp camera & OrbitControls target when focusing a clicked tag
          if (focusAnimActive && !isOrbiting && !gizmoDragging) {
            const alpha = 1 - Math.exp(-8.5 * dt);
            controls.target.lerp(focusTargetGoal, alpha);
            if (focusMoveCam && camView === "orbit") {
              camera.position.lerp(focusCamGoal, alpha);
            }
            const targetDone = controls.target.distanceToSquared(focusTargetGoal) < 1e-4;
            const camDone = !focusMoveCam || camView !== "orbit" || camera.position.distanceToSquared(focusCamGoal) < 4e-4;
            if (targetDone && camDone) {
              controls.target.copy(focusTargetGoal);
              if (focusMoveCam && camView === "orbit") camera.position.copy(focusCamGoal);
              focusAnimActive = false;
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
              focusAnimActive = false;
              const cx = showField ? FIELD_L / 2 : 0;
              const cz = showField ? FIELD_W / 2 : 0;
              camera.position.set(cx, showField ? 17.5 : 7.5, cz + 0.01);
              controls.target.set(cx, 0, cz);
            }
            prevCamPos.copy(camera.position);
            prevTarget.copy(controls.target);
            controls.update();
            if (!isOrbiting && !focusAnimActive) {
              const movedSq = prevCamPos.distanceToSquared(camera.position) + prevTarget.distanceToSquared(controls.target);
              if (movedSq < 1e-8) dampingActive = false;
            }
          } else {
            if (lastCamView !== "orbit") {
              focusAnimActive = false;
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
            prevCamPos.copy(camera.position);
            prevTarget.copy(controls.target);
            controls.update();
            if (!isOrbiting && !focusAnimActive) {
              const movedSq = prevCamPos.distanceToSquared(camera.position) + prevTarget.distanceToSquared(controls.target);
              if (movedSq < 1e-8) dampingActive = false;
            }
          }
          lastCamView = camView;

          if (shadowDirty && renderer.shadowMap.enabled) {
            renderer.shadowMap.needsUpdate = true;
            shadowDirty = false;
          }
          renderer.render(scene, camera);

          frames++;
          // Throttled numeric HUD cadence (<= 10 Hz for pose/detections, ~2.5 Hz for FPS chip)
          if (liveAnimating && now - hudTimer >= 110) {
            pose = {
              x: rx,
              y: ry,
              headingDeg: Math.round(heading),
              visibleTags: Array.from(seenBy.keys()).sort((a, b) => a.localeCompare(b)),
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
            detections = [...frameDets].sort((a, b) => a.distM - b.distM);
            hudTimer = now;
          }
          if (now - fpsTimer >= 420) {
            if (liveAnimating || isOrbiting || dampingActive) {
              fps = Math.round((frames * 1000) / (now - fpsTimer));
            }
            frames = 0;
            fpsTimer = now;
          }
          raf = requestAnimationFrame(loop);
        };

        const syncRun = () => {
          const want = inView && !document.hidden;
          if (want && !raf) {
            markDirty(false);
            fpsTimer = performance.now();
            hudTimer = performance.now();
            lastStepMs = performance.now();
            frames = 0;
            raf = requestAnimationFrame(loop);
          } else if (!want && raf) {
            cancelAnimationFrame(raf);
            raf = 0;
          }
        };
        const io = new IntersectionObserver(([entry]) => {
          inView = entry?.isIntersecting ?? true;
          syncRun();
        });
        io.observe(hostEl);
        document.addEventListener("visibilitychange", syncRun);
        syncRun();

        teardown = () => {
          cancelAnimationFrame(raf);
          markDirtyFn = null;
          io.disconnect();
          document.removeEventListener("visibilitychange", syncRun);
          renderer.domElement.removeEventListener("pointerdown", onDomDown);
          renderer.domElement.removeEventListener("pointerup", onDomUp);
          ro.disconnect();
          transformControls.detach();
          scene.remove(gizmoHelper);
          transformControls.dispose();
          controls.dispose();
          studio.dispose();
          floorTex.dispose();
          diamondTex.dispose();
          lowCarpetMat.dispose();
          selFrameMat.dispose();
          innerRingGeo.dispose();
          innerRingMat.dispose();
          outerRingGeo.dispose();
          outerRingMat.dispose();
          for (const mat of tagPlateMatCache.values()) mat.dispose();
          for (const tex of tagTexCache.values()) tex.dispose();
          for (const mat of badgeMatCache.values()) mat.dispose();
          for (const tex of badgeTexCache.values()) tex.dispose();
          disposeStudioObject(scene);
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
      clearNotice();
      window.removeEventListener("keydown", onKeyDown);
      teardown();
    };
  });
</script>

<section class="panel fill" style="min-height:0;overflow:hidden" data-workspace="field">
  <div class="ph field-ph">
    <div class="loc-title">
      <h2>Localization &amp; Spatial Map</h2>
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
            value={focusedTagKey}
            onchange={(e) => {
              const key = (e.currentTarget as HTMLSelectElement).value;
              if (key) {
                focusedTagKey = key;
                selectedTagKey = key;
                reframeTagSpaceFn?.();
              }
            }}
          >
            {#each tags as t (tagKeyOf(t))}
              {@const tkey = tagKeyOf(t)}
              <option value={tkey}>
                Tag #{t.id}{t.family !== "36h11" ? ` (${tagFamilyLabel(t.family)})` : ""}{visibleTagSet.has(tkey) ? " ● Live" : ""}
              </option>
            {/each}
          </select>
        </label>
      {/if}

      <div class="seg" role="radiogroup" aria-label="Camera viewpoint">
        <button type="button" class:on={camView === "orbit"} onclick={() => { camView = "orbit"; markDirtyFn?.(false); }}>Orbit</button>
        <button type="button" class:on={camView === "top"} onclick={() => { camView = "top"; markDirtyFn?.(false); }}>Top</button>
        {#each RIG_CAMS as c (c.id)}
          <button type="button" class:on={camView === c.id} onclick={() => { camView = c.id as CamView; markDirtyFn?.(false); }}>
            <span class="cam-swatch" style="background:{c.colorHex}"></span>{c.label}
          </button>
        {/each}
      </div>

      <button
        type="button"
        class="btn sm {prefs.showFrustums ? '' : 'quiet'}"
        title="Show or hide camera FOV frustum cones"
        onclick={() => { setPref("showFrustums", !prefs.showFrustums); markDirtyFn?.(false); }}
      >
        <Icon name={prefs.showFrustums ? "eye" : "eyeOff"} />Frustums
      </button>
    {:else}
      <!-- Tag Map Editor Undo / Redo & Gizmo Controls -->
      <div class="history-btns" data-editor-history>
        <button
          type="button"
          class="btn sm quiet"
          disabled={undoStack.length === 0}
          onclick={undo}
          title="Undo last map edit (Ctrl+Z / Cmd+Z)"
          data-undo-btn
        >
          ↶ Undo{#if undoStack.length > 0}<span class="mono hist-cnt">({undoStack.length})</span>{/if}
        </button>
        <button
          type="button"
          class="btn sm quiet"
          disabled={redoStack.length === 0}
          onclick={redo}
          title="Redo last undone map edit (Ctrl+Shift+Z / Cmd+Shift+Z)"
          data-redo-btn
        >
          ↷ Redo{#if redoStack.length > 0}<span class="mono hist-cnt">({redoStack.length})</span>{/if}
        </button>
      </div>
      <div class="seg" role="radiogroup" aria-label="3D Gizmo mode" data-gizmo-mode>
        <button type="button" class:on={gizmoMode === "translate"} onclick={() => { gizmoMode = "translate"; markDirtyFn?.(false); }}>
          <Icon name="move" />Translate (T)
        </button>
        <button type="button" class:on={gizmoMode === "rotate"} onclick={() => { gizmoMode = "rotate"; markDirtyFn?.(false); }}>
          <Icon name="retry" />Rotate (R)
        </button>
      </div>
      <div class="seg" role="radiogroup" aria-label="Editor camera viewpoint">
        <button type="button" class:on={camView === "orbit"} onclick={() => { camView = "orbit"; markDirtyFn?.(false); }}>Orbit</button>
        <button type="button" class:on={camView === "top"} onclick={() => { camView = "top"; markDirtyFn?.(false); }}>Top</button>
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
    <Notice tone={notice.tone} text={notice.text} style="margin:6px 10px 0" ondismiss={clearNotice} />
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
              <span>#{selectedTag.id} ({tagFamilyLabel(selectedTag.family)})</span>
              <span class="faint">({selectedTag.x.toFixed(2)}, {selectedTag.y.toFixed(2)}, {selectedTag.z.toFixed(2)}m · R {selectedTag.roll}° P {selectedTag.pitch}° Y {selectedTag.yaw}°)</span>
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
              <b>TAG #{focusedTag?.id ?? 1}{focusedTag && focusedTag.family !== "36h11" ? ` (${tagFamilyLabel(focusedTag.family)})` : ""} FRAME</b>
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
              Drag 3D gizmo · T (Translate) / R (3-Axis Rotate) · Ctrl+Z / Ctrl+Shift+Z (Undo / Redo)
            </div>
          {:else}
            <div>
              <b>{boardName}</b> · {coordSpace.toUpperCase()} SPACE · {tags.length} tags ·
              <span style="color:var(--ok)">
                {pose.visibleTags.length > 0
                  ? `Tracking: ${pose.visibleTags.map((k) => (k.startsWith("36h11:") ? `#${k.slice(6)}` : k.replace(":", " #"))).join(", ")}`
                  : "Scanning…"}
              </span>
            </div>
            <div class="faint">
              {#if coordSpace === "robot"}
                Robot locked at (0, 0, 0) +X · Detected AprilTags transformed live · Click camera to isolate
              {:else if coordSpace === "tag"}
                Tag #{focusedTag?.id ?? 1} locked at (0, 0, 0) +X · Robot transformed live · RGB = XYZ
              {:else}
                Click camera to isolate · Click AprilTag to inspect · Drag: Orbit · Scroll: Zoom
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>

    <!-- Floating Translucent Overlay Drawer: Live Localization Telemetry OR Dedicated AprilTag Map Editor -->
    <aside class="field-dock" class:editor-drawer={workspaceMode === "editor"} class:live-drawer={workspaceMode === "live"}>
      {#if workspaceMode === "live"}
        {#if coordSpace === "tag"}
          <!-- Tag Space Focus Panel -->
          <div class="fd-sec">
            <div class="fd-head">
              <b>Focused Tag Frame</b>
              <span class="sp"></span>
              <span class="chip acc mono">Tag #{focusedTag?.id ?? 1}</span>
            </div>
            <select
              class="sel mono"
              aria-label="Select focused tag"
              value={focusedTagKey}
              onchange={(e) => {
                const key = (e.currentTarget as HTMLSelectElement).value;
                if (key) {
                  focusedTagKey = key;
                  selectedTagKey = key;
                  reframeTagSpaceFn?.();
                }
              }}
            >
              {#each tags as t (tagKeyOf(t))}
                {@const tkey = tagKeyOf(t)}
                <option value={tkey}>
                  Tag #{t.id} ({tagFamilyLabel(t.family)}) — ({t.x.toFixed(2)}, {t.y.toFixed(2)}, {t.z.toFixed(2)}m){visibleTagSet.has(tkey) ? " ● Live" : ""}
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
            {#each detections as d (`${d.camId}-${d.tagKey}`)}
              <button
                type="button"
                class="det-r det-btn"
                class:det-active={selectedTagKey === d.tagKey}
                onclick={() => selectTag(d.tagKey, true)}
              >
                <b title="{tagFamilyLabel(d.family)} #{d.tagId}">#{d.tagId}</b>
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
        <!-- Dedicated AprilTag Map Editor Floating Drawer -->
        <div class="fd-sec" data-tag-editor>
          <div class="fd-head">
            <b>AprilTag Map Editor</b>
            <span class="chip neu mono">{tags.length} tags</span>
            <span class="sp"></span>
            <select
              class="sel mono fam-add-sel"
              aria-label="Default family for new tags"
              title="Tag family used when adding a new tag"
              bind:value={newTagFamily}
              data-add-tag-family
            >
              {#each TAG_FAMILIES as fam (fam.id)}
                <option value={fam.id}>{fam.label}</option>
              {/each}
            </select>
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
                onclick={() => focusTagIn3DFn?.(tagKeyOf(selectedTag))}
              >
                <Icon name="locate" />Focus
              </button>
            {/if}
          </div>
        </div>

        <!-- Selected Tag 3D Inspector (Family + XYZ + Full 3-Axis Roll/Pitch/Yaw + WPILib Quat) -->
        {#if selectedTag}
          {@const selKey = tagKeyOf(selectedTag)}
          <div class="fd-sec tag-insp" data-tag-inspector>
            <div class="fd-head">
              <b>Selected Tag #{selectedTag.id}</b>
              <span class="sp"></span>
              <select
                class="sel mono fam-edit-sel"
                aria-label="Selected tag family"
                value={selectedTag.family}
                onchange={(e) =>
                  updateTag(selKey, {
                    family: normalizeTagFamily((e.currentTarget as HTMLSelectElement).value),
                  })}
                data-tag-family
              >
                {#each TAG_FAMILIES as fam (fam.id)}
                  <option value={fam.id}>{fam.label}</option>
                {/each}
              </select>
            </div>

            <div class="insp-grid mono">
              <label class="insp-f">
                <span class="faint">X (m)</span>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  aria-label="Selected tag X"
                  value={selectedTag.x}
                  onchange={(e) => updateTag(selKey, { x: Number((e.currentTarget as HTMLInputElement).value) })}
                />
              </label>
              <label class="insp-f">
                <span class="faint">Y (m)</span>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  aria-label="Selected tag Y"
                  value={selectedTag.y}
                  onchange={(e) => updateTag(selKey, { y: Number((e.currentTarget as HTMLInputElement).value) })}
                />
              </label>
              <label class="insp-f">
                <span class="faint">Z (m)</span>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  min="0.05"
                  aria-label="Selected tag Z"
                  value={selectedTag.z}
                  onchange={(e) => updateTag(selKey, { z: Number((e.currentTarget as HTMLInputElement).value) })}
                />
              </label>
              <label class="insp-f">
                <span class="faint">Roll (°)</span>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="1"
                  aria-label="Selected tag Roll"
                  value={selectedTag.roll}
                  onchange={(e) => updateTag(selKey, { roll: Number((e.currentTarget as HTMLInputElement).value) })}
                />
              </label>
              <label class="insp-f">
                <span class="faint">Pitch (°)</span>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="1"
                  aria-label="Selected tag Pitch"
                  value={selectedTag.pitch}
                  onchange={(e) => updateTag(selKey, { pitch: Number((e.currentTarget as HTMLInputElement).value) })}
                />
              </label>
              <label class="insp-f">
                <span class="faint">Yaw (°)</span>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="1"
                  aria-label="Selected tag Yaw"
                  value={selectedTag.yaw}
                  onchange={(e) => updateTag(selKey, { yaw: Number((e.currentTarget as HTMLInputElement).value) })}
                />
              </label>
            </div>

            {#if selectedTagQuat}
              <div class="quat-bar mono faint" title="WPILib FRC quaternion (W, X, Y, Z) exported to JSON">
                <span>qW {selectedTagQuat.W.toFixed(3)}</span>
                <span>X {selectedTagQuat.X.toFixed(3)}</span>
                <span>Y {selectedTagQuat.Y.toFixed(3)}</span>
                <span>Z {selectedTagQuat.Z.toFixed(3)}</span>
              </div>
            {/if}
          </div>
        {/if}

        <!-- Editable Tag Coordinate Table (keyed by (family, id)) -->
        <div class="fd-sec fd-grow tag-table-sec">
          <div class="tag-tbl-hd mono">
            <span>ID</span>
            <span>Fam</span>
            <span>X</span>
            <span>Y</span>
            <span>Z</span>
            <span>Yaw</span>
            <span></span>
          </div>
          <div class="tag-tbl-body mono">
            {#each tags as tag (tagKeyOf(tag))}
              {@const tkey = tagKeyOf(tag)}
              {@const isSelected = selectedTagKey === tkey}
              {@const famMax = TAG_FAMILIES.find((f) => f.id === tag.family)?.maxId ?? 586}
              <div
                class="tag-tbl-row"
                class:tag-row-active={isSelected}
                role="button"
                tabindex="0"
                onclick={() => selectTag(tkey, true)}
                onkeydown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    selectTag(tkey, true);
                  }
                }}
              >
                <input
                  class="tbl-inp mono"
                  type="number"
                  min="0"
                  max={famMax}
                  aria-label="Tag ID"
                  value={tag.id}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tkey, selectedTagKey !== tkey);
                  }}
                  onchange={(e) => {
                    const parsed = Number((e.currentTarget as HTMLInputElement).value);
                    updateTag(tkey, { id: Number.isFinite(parsed) ? parsed : tag.id });
                  }}
                />
                <select
                  class="tbl-inp tbl-fam mono"
                  aria-label="Tag {tag.id} family"
                  value={tag.family}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tkey, selectedTagKey !== tkey);
                  }}
                  onchange={(e) =>
                    updateTag(tkey, {
                      family: normalizeTagFamily((e.currentTarget as HTMLSelectElement).value),
                    })}
                >
                  {#each TAG_FAMILIES as fam (fam.id)}
                    <option value={fam.id}>{fam.label}</option>
                  {/each}
                </select>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  aria-label="Tag {tag.id} X"
                  value={tag.x}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tkey, selectedTagKey !== tkey);
                  }}
                  onchange={(e) => updateTag(tkey, { x: Number((e.currentTarget as HTMLInputElement).value) })}
                />
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  aria-label="Tag {tag.id} Y"
                  value={tag.y}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tkey, selectedTagKey !== tkey);
                  }}
                  onchange={(e) => updateTag(tkey, { y: Number((e.currentTarget as HTMLInputElement).value) })}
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
                    selectTag(tkey, selectedTagKey !== tkey);
                  }}
                  onchange={(e) => updateTag(tkey, { z: Number((e.currentTarget as HTMLInputElement).value) })}
                />
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="5"
                  aria-label="Tag {tag.id} Yaw"
                  value={tag.yaw}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tkey, selectedTagKey !== tkey);
                  }}
                  onchange={(e) => updateTag(tkey, { yaw: Number((e.currentTarget as HTMLInputElement).value) })}
                />
                <button
                  type="button"
                  class="btn sm quiet tag-del-btn"
                  title="Delete {tagFamilyLabel(tag.family)} Tag #{tag.id}"
                  disabled={tags.length <= 1}
                  onclick={(e) => {
                    e.stopPropagation();
                    deleteTag(tkey);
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
  .history-btns {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .hist-cnt {
    font-size: 9.5px;
    opacity: 0.78;
    margin-left: 2px;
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
    position: relative;
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: flex;
    overflow: hidden;
  }
  .field-dock {
    position: absolute;
    top: 10px;
    right: 10px;
    bottom: 10px;
    z-index: 20;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong, var(--glass-border));
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    background: color-mix(in srgb, var(--bg) 88%, transparent);
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.42);
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    overflow-y: auto;
    overflow-x: hidden;
    max-width: calc(100% - 20px);
  }
  .field-dock.live-drawer {
    width: 292px;
  }
  .field-dock.editor-drawer {
    width: 404px;
  }
  @media (max-width: 900px) {
    .field-dock.live-drawer,
    .field-dock.editor-drawer {
      top: auto;
      left: 10px;
      right: 10px;
      bottom: 10px;
      width: auto;
      max-height: 46%;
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
    border-radius: var(--r);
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
    border-radius: var(--r);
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
  .fam-add-sel,
  .fam-edit-sel {
    height: 22px;
    font-size: 10px;
    padding: 0 5px;
    max-width: 96px;
  }
  .tag-insp {
    background: color-mix(in srgb, var(--glass) 78%, var(--inset));
  }
  .insp-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 5px;
  }
  .insp-f {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 9.5px;
    min-width: 0;
  }
  .quat-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 4px 6px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 9.5px;
  }
  .tag-table-sec {
    padding-top: 8px;
    gap: 6px;
  }
  .tag-tbl-hd,
  .tag-tbl-row {
    display: grid;
    grid-template-columns: 36px 68px minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1fr) 44px 24px;
    gap: 5px;
    align-items: center;
    min-width: 0;
  }
  .tbl-fam {
    padding: 0 3px;
    font-size: 10px;
  }
  .tag-tbl-hd {
    padding: 0 6px 5px;
    font-size: 9.5px;
    text-transform: uppercase;
    letter-spacing: 0.03em;
    color: var(--fg-faint);
    border-bottom: 1px solid var(--hairline);
  }
  .tag-tbl-body {
    display: flex;
    flex-direction: column;
    gap: 5px;
    overflow-y: auto;
    overflow-x: hidden;
    min-height: 0;
    flex: 1;
    padding-right: 2px;
  }
  .tag-tbl-row {
    padding: 6px 6px;
    min-height: 36px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: color-mix(in srgb, var(--glass) 72%, transparent);
    cursor: pointer;
    transition: border-color 120ms ease, background 120ms ease;
  }
  .tag-tbl-row:hover {
    border-color: var(--glass-border-strong);
    background: var(--glass);
  }
  .tag-tbl-row.tag-row-active {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .tbl-inp {
    height: 26px;
    width: 100%;
    min-width: 0;
    padding: 0 5px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--inset);
    color: var(--fg);
    font-size: 11px;
    text-align: center;
  }
  .tbl-inp[type="number"] {
    appearance: textfield;
    -moz-appearance: textfield;
  }
  .tbl-inp[type="number"]::-webkit-inner-spin-button,
  .tbl-inp[type="number"]::-webkit-outer-spin-button {
    -webkit-appearance: none;
    appearance: none;
    margin: 0;
  }
  .tbl-inp:focus {
    outline: 1.5px solid var(--accent);
    border-color: var(--accent);
  }
  .tag-del-btn {
    padding: 0;
    width: 24px;
    height: 24px;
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
    border-radius: var(--r);
    overflow: hidden;
    box-shadow: 0 20px 50px rgba(0, 0, 0, 0.5);
  }
  .asset-modal-body {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .asset-drop {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 10px 12px;
    border-radius: var(--r);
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
    background: radial-gradient(circle at 50% 42%, var(--accent-tint), transparent 72%), var(--inset);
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
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--glass-strong);
    font-size: 10.5px;
    pointer-events: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: calc(100% - 318px);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .field-split.editor-mode .stage-badge,
  .field-split.editor-mode .field-hud {
    max-width: calc(100% - 398px);
  }
  .field-hud {
    position: absolute;
    left: 10px;
    bottom: 10px;
    padding: 6px 10px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--glass-strong);
    font-size: 10.5px;
    pointer-events: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-width: calc(100% - 318px);
  }
</style>
