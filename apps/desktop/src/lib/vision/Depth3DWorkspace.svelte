<script lang="ts">
  // Dedicated Depth & 3D Feature Reconstruction Studio (`Depth3DWorkspace.svelte`):
  // - Cleanly separated from the FRC Field / Localization workspace.
  // - Converts Eidos `export.depth_json` and `export.map_json` payloads from optical camera frame
  //   (+X right, +Y down, +Z forward) or FLU rig frame (+X fwd, +Y left, +Z up) into a consistent
  //   right-handed Three.js Y-up studio frame (+X right, +Y up, -Z forward).
  // - Multi-frame point-cloud ring buffer (Live 1f vs Accumulate 10/25/60 frames) with Pause,
  //   Clear Map, live Near/Far clip, Color Mode (Turbo / Height / RGB), Point Size, and ASCII .PLY export.
  // - Live 2D stereo/camera PiP preview + SLAM keyframe trajectory & landmark reconstruction.
  import { onMount } from "svelte";
  import { loadThree, loadOrbitControls, loadStudioScene } from "../3d/load";
  import { call } from "../api/client";
  import { followBoardTopic } from "../api/live";
  import type { BoardCamera } from "../board/types";
  import { prefs } from "../stores/prefs.svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import PrefsControls from "../ui/PrefsControls.svelte";
  import { directMjpegUrl, startCameraStream } from "./cameraStream";
  import { extractQuat, extractVec3 } from "./localizationMath";
  import {
    detectPayloadFrame,
    fluQuatToDepthThree,
    fluToDepthThree,
    heightColorRgb,
    opticalQuatToThree,
    opticalToThree,
    serializePointCloudPly,
    turboColorRgb,
    type ColorMode,
    type DepthCoordFrame,
  } from "./depthMath";

  let {
    boardId = "",
    boardName,
    cameras = [],
    onNavigate,
  }: {
    boardId?: string;
    boardName: string;
    cameras?: BoardCamera[];
    onNavigate?: (ws: "pipelines" | "field" | "calibration") => void;
  } = $props();

  type DepthPresetId =
    | "stereo-depth-live"
    | "stereo-mapping-3d-live"
    | "mono-depth-live"
    | "mapping-3d-live";

  const PRESETS: readonly { id: DepthPresetId; label: string; hint: string }[] = [
    { id: "stereo-depth-live", label: "Stereo Depth", hint: "Metric stereo SGBM depth point cloud" },
    { id: "stereo-mapping-3d-live", label: "Stereo 3D Map", hint: "Stereo metric depth + SLAM landmarks" },
    { id: "mono-depth-live", label: "Mono Depth", hint: "Monocular keyframe dense depth" },
    { id: "mapping-3d-live", label: "3D Mapping", hint: "Feature SLAM landmarks & keyframes" },
  ];

  const MAX_CLOUD_PTS = 120_000;
  const MAX_MAP_PTS = 65_536;
  const MAX_KF_PTS = 2048;

  // Controls state
  let activePreset = $state<string | null>(null);
  let presetBusy = $state<string | null>(null);
  let selectedCamId = $state<string>("");
  let historyFrames = $state<1 | 10 | 25 | 60>(10);
  let pointSizePx = $state(3.5);
  let nearClipM = $state(0.2);
  let farClipM = $state(6.0);
  let colorMode = $state<ColorMode>("turbo");
  let frameOverride = $state<"auto" | DepthCoordFrame>("auto");
  let detectedFrame = $state<DepthCoordFrame>("optical");
  let paused = $state(false);

  // Layer toggles
  let showDepthCloud = $state(true);
  let showMapLandmarks = $state(true);
  let showCamFrustum = $state(true);
  let showTrajectory = $state(true);
  let showCameraPip = $state(true);

  // Live telemetry stats (strictly zero fake points when idle)
  let depthPointCount = $state(0);
  let lastFramePoints = $state(0);
  let mapLandmarkCount = $state(0);
  let keyframeCount = $state(0);
  let slamState = $state<string | null>(null);
  let cloudFps = $state<number>(0);
  let observedRangeM = $state<[number, number]>([0.2, 6.0]);
  let hasDepthStream = $state(false);
  let hasMapStream = $state(false);
  let bufferFrameCount = $state(0);

  // 2D live camera / stereo preview state
  let depthPreviewSrc = $state<string | null>(null);
  let liveCamSrc = $state<string | null>(null);
  let liveCamFps = $state(0);
  let webglFailed = $state(false);
  let hostEl = $state<HTMLDivElement | null>(null);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let noticeTimer: ReturnType<typeof setTimeout> | null = null;

  function showNotice(tone: "ok" | "err" | "info", text: string) {
    notice = { tone, text };
    if (noticeTimer) clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => {
      notice = null;
      noticeTimer = null;
    }, 4000);
  }

  // Keep selected camera synced with reported board cameras
  const activeCamera = $derived.by(() => {
    if (cameras.length === 0) return null;
    return cameras.find((c) => c.id === selectedCamId) ?? cameras[0]!;
  });

  $effect(() => {
    if (cameras.length > 0 && !cameras.some((c) => c.id === selectedCamId)) {
      selectedCamId = cameras[0]!.id;
    }
  });

  // Live 2D camera stream for PiP preview (only while PiP is visible)
  $effect(() => {
    const cam = activeCamera;
    const bid = boardId;
    if (!showCameraPip || !cam || !bid) {
      liveCamSrc = null;
      liveCamFps = 0;
      return;
    }
    const direct = directMjpegUrl(cam);
    if (direct) {
      liveCamSrc = direct;
      liveCamFps = 0;
      return;
    }
    const stop = startCameraStream(
      bid,
      cam,
      (u) => {
        if (u.src) liveCamSrc = u.src;
        liveCamFps = u.fps;
      },
      { intervalMs: 66 }, // ~15 fps cap for PiP so 3D cloud keeps full GPU priority
    );
    return () => {
      stop();
    };
  });

  // Pre-allocated ring buffer of decoded depth frames (re-filtered & re-colored on the fly)
  type StoredDepthFrame = {
    coords: Float32Array; // 3D Three.js studio coords (x, y, z)
    srcRgb: Float32Array; // Source RGB 0..1
    dists: Float32Array;  // Metric distance from sensor (m)
    count: number;
    minM: number;
    maxM: number;
  };
  let depthRing: StoredDepthFrame[] = [];
  let rxTimestamps: number[] = [];

  // Pre-allocated staging buffers for GPU upload & PLY export
  const stageCloudPos = new Float32Array(MAX_CLOUD_PTS * 3);
  const stageCloudCol = new Float32Array(MAX_CLOUD_PTS * 3);
  const stageMapPos = new Float32Array(MAX_MAP_PTS * 3);
  const stageMapCol = new Float32Array(MAX_MAP_PTS * 3);
  const stageKfPos = new Float32Array(MAX_KF_PTS * 3);

  let lastSensorPose: { pos: [number, number, number]; quat: [number, number, number, number] } | null = null;
  let lastMapRaw: {
    coords: Float32Array;
    count: number;
  } | null = null;

  // Three.js runtime hooks wired inside onMount
  let uploadCloudFn: ((pos: Float32Array, col: Float32Array, count: number) => void) | null = null;
  let uploadMapFn: ((pos: Float32Array, col: Float32Array, count: number) => void) | null = null;
  let uploadTrajFn: ((pos: Float32Array, count: number) => void) | null = null;
  let updateSensorPoseFn: ((pos: [number, number, number], quat: [number, number, number, number]) => void) | null = null;
  let resetViewFn: (() => void) | null = null;
  let markDirtyFn: (() => void) | null = null;

  function rebuildAccumulatedCloud() {
    if (depthRing.length === 0) {
      depthPointCount = 0;
      bufferFrameCount = 0;
      uploadCloudFn?.(stageCloudPos, stageCloudCol, 0);
      return;
    }

    // Trim ring buffer to configured history depth
    while (depthRing.length > historyFrames) {
      depthRing.shift();
    }
    bufferFrameCount = depthRing.length;

    const minC = Math.max(0.05, nearClipM);
    const maxC = Math.max(minC + 0.1, farClipM);
    const span = maxC - minC;
    const mode = colorMode;

    // Count total candidate points so we stride evenly if over MAX_CLOUD_PTS
    let totalRaw = 0;
    for (let f = 0; f < depthRing.length; f++) totalRaw += depthRing[f]!.count;
    const stride = totalRaw > MAX_CLOUD_PTS ? Math.ceil(totalRaw / MAX_CLOUD_PTS) : 1;

    let out = 0;
    let obsMin = Infinity;
    let obsMax = 0;

    for (let f = 0; f < depthRing.length; f++) {
      const fr = depthRing[f]!;
      const ageFade =
        depthRing.length <= 1 ? 1.0 : 0.62 + 0.38 * ((f + 1) / depthRing.length);
      for (let i = 0; i < fr.count && out < MAX_CLOUD_PTS; i += stride) {
        const dist = fr.dists[i]!;
        if (dist < minC || dist > maxC) continue;
        if (dist < obsMin) obsMin = dist;
        if (dist > obsMax) obsMax = dist;

        const sb = i * 3;
        const db = out * 3;
        const tx = fr.coords[sb]!;
        const ty = fr.coords[sb + 1]!;
        const tz = fr.coords[sb + 2]!;
        stageCloudPos[db] = tx;
        stageCloudPos[db + 1] = ty;
        stageCloudPos[db + 2] = tz;

        let cr = 0.2;
        let cg = 0.8;
        let cb = 1.0;
        if (mode === "rgb") {
          cr = fr.srcRgb[sb]!;
          cg = fr.srcRgb[sb + 1]!;
          cb = fr.srcRgb[sb + 2]!;
        } else if (mode === "height") {
          [cr, cg, cb] = heightColorRgb(ty, -0.8, 1.4);
        } else {
          const norm = Math.max(0, Math.min(1, (dist - minC) / span));
          [cr, cg, cb] = turboColorRgb(1 - norm);
        }
        stageCloudCol[db] = cr * ageFade;
        stageCloudCol[db + 1] = cg * ageFade;
        stageCloudCol[db + 2] = cb * ageFade;
        out++;
      }
    }

    depthPointCount = out;
    if (out > 0 && Number.isFinite(obsMin) && obsMax > 0) {
      observedRangeM = [Math.round(obsMin * 100) / 100, Math.round(obsMax * 100) / 100];
    }
    uploadCloudFn?.(stageCloudPos, stageCloudCol, out);
    markDirtyFn?.();
  }

  function rebuildMapColors() {
    if (!lastMapRaw || lastMapRaw.count === 0) {
      mapLandmarkCount = 0;
      uploadMapFn?.(stageMapPos, stageMapCol, 0);
      return;
    }
    const { coords, count } = lastMapRaw;
    const minC = Math.max(0.05, nearClipM);
    const maxC = Math.max(minC + 0.1, farClipM);
    const span = maxC - minC;
    let out = 0;
    for (let i = 0; i < count && out < MAX_MAP_PTS; i++) {
      const sb = i * 3;
      const tx = coords[sb]!;
      const ty = coords[sb + 1]!;
      const tz = coords[sb + 2]!;
      const dist = Math.hypot(tx, ty, tz);
      const db = out * 3;
      stageMapPos[db] = tx;
      stageMapPos[db + 1] = ty;
      stageMapPos[db + 2] = tz;
      if (colorMode === "height") {
        const [r, g, b] = heightColorRgb(ty, -0.8, 1.5);
        stageMapCol[db] = r;
        stageMapCol[db + 1] = g;
        stageMapCol[db + 2] = b;
      } else {
        const norm = Math.max(0, Math.min(1, (dist - minC) / span));
        const [r, g, b] = turboColorRgb(0.15 + (1 - norm) * 0.78);
        stageMapCol[db] = r;
        stageMapCol[db + 1] = g;
        stageMapCol[db + 2] = b;
      }
      out++;
    }
    mapLandmarkCount = out;
    uploadMapFn?.(stageMapPos, stageMapCol, out);
    markDirtyFn?.();
  }

  function ingestDepthSample(raw: unknown) {
    if (paused || !raw || typeof raw !== "object") return;
    const d = raw as Record<string, unknown>;
    hasDepthStream = true;

    const now = performance.now();
    rxTimestamps.push(now);
    while (rxTimestamps.length > 2 && now - rxTimestamps[0]! > 1200) rxTimestamps.shift();
    if (rxTimestamps.length >= 2) {
      const dt = (rxTimestamps[rxTimestamps.length - 1]! - rxTimestamps[0]!) / 1000;
      cloudFps = dt > 0.05 ? Math.round(((rxTimestamps.length - 1) / dt) * 10) / 10 : cloudFps;
    }

    const minM = typeof d.min_m === "number" && Number.isFinite(d.min_m) ? d.min_m : 0.2;
    const maxM = typeof d.max_m === "number" && Number.isFinite(d.max_m) && d.max_m > minM ? d.max_m : 6.0;

    // Optional pre-rendered 2D depth preview image
    const imgObj = d.image as Record<string, unknown> | undefined;
    if (imgObj && typeof imgObj.data_base64 === "string" && imgObj.data_base64) {
      const mime = typeof imgObj.mime === "string" && imgObj.mime ? imgObj.mime : "image/jpeg";
      depthPreviewSrc = `data:${mime};base64,${imgObj.data_base64}`;
    } else if (typeof d.preview_base64 === "string" && d.preview_base64) {
      depthPreviewSrc = d.preview_base64.startsWith("data:")
        ? d.preview_base64
        : `data:image/jpeg;base64,${d.preview_base64}`;
    } else {
      depthPreviewSrc = null;
    }

    const pts = Array.isArray(d.points) ? (d.points as unknown[]) : [];
    const frameKind: DepthCoordFrame =
      frameOverride === "auto" ? detectPayloadFrame(d, detectedFrame) : frameOverride;
    detectedFrame = frameKind;

    const maxTake = Math.min(pts.length, 32_768);
    const coords = new Float32Array(maxTake * 3);
    const srcRgb = new Float32Array(maxTake * 3);
    const dists = new Float32Array(maxTake);
    let count = 0;
    const span = Math.max(0.1, maxM - minM);

    for (let i = 0; i < pts.length && count < maxTake; i++) {
      const p = pts[i];
      if (!Array.isArray(p) || p.length < 3) continue;
      const x = Number(p[0]);
      const y = Number(p[1]);
      const z = Number(p[2]);
      if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) continue;

      const [tx, ty, tz] = frameKind === "flu" ? fluToDepthThree(x, y, z) : opticalToThree(x, y, z);
      const dist = Math.hypot(tx, ty, tz);
      if (dist < 0.02 || dist > 60) continue;

      const b = count * 3;
      coords[b] = tx;
      coords[b + 1] = ty;
      coords[b + 2] = tz;
      dists[count] = dist;

      let cr = 0.2;
      let cg = 0.8;
      let cb = 1.0;
      if (p.length >= 6 && Number.isFinite(Number(p[3]))) {
        const rRaw = Number(p[3]);
        const gRaw = Number(p[4]);
        const bRaw = Number(p[5]);
        if (rRaw !== 0 || gRaw !== 0 || bRaw !== 0) {
          const sc = rRaw > 1 || gRaw > 1 || bRaw > 1 ? 1 / 255 : 1;
          cr = Math.max(0, Math.min(1, rRaw * sc));
          cg = Math.max(0, Math.min(1, gRaw * sc));
          cb = Math.max(0, Math.min(1, bRaw * sc));
        } else {
          [cr, cg, cb] = turboColorRgb(1 - Math.max(0, Math.min(1, (dist - minM) / span)));
        }
      } else {
        [cr, cg, cb] = turboColorRgb(1 - Math.max(0, Math.min(1, (dist - minM) / span)));
      }
      srcRgb[b] = cr;
      srcRgb[b + 1] = cg;
      srcRgb[b + 2] = cb;
      count++;
    }

    lastFramePoints = count;
    if (count > 0) {
      depthRing.push({ coords, srcRgb, dists, count, minM, maxM });
      while (depthRing.length > historyFrames) depthRing.shift();
      rebuildAccumulatedCloud();
    }
  }

  function ingestMapSample(raw: unknown) {
    if (paused || !raw || typeof raw !== "object") return;
    const m = raw as Record<string, unknown>;
    hasMapStream = true;
    slamState = typeof m.state === "string" && m.state ? m.state : "tracking";

    const frameKind: DepthCoordFrame =
      frameOverride === "auto" ? detectPayloadFrame(m, "optical") : frameOverride;
    detectedFrame = frameKind;

    // 3D map landmarks: [[x, y, z], ...]
    const pts = Array.isArray(m.points) ? (m.points as unknown[]) : [];
    const take = Math.min(pts.length, MAX_MAP_PTS);
    const coords = new Float32Array(take * 3);
    let count = 0;
    for (let i = 0; i < pts.length && count < take; i++) {
      const p = pts[i];
      if (!Array.isArray(p) || p.length < 3) continue;
      const x = Number(p[0]);
      const y = Number(p[1]);
      const z = Number(p[2]);
      if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) continue;
      const [tx, ty, tz] = frameKind === "flu" ? fluToDepthThree(x, y, z) : opticalToThree(x, y, z);
      const b = count * 3;
      coords[b] = tx;
      coords[b + 1] = ty;
      coords[b + 2] = tz;
      count++;
    }
    lastMapRaw = { coords, count };
    rebuildMapColors();

    // SLAM keyframe trajectory
    const kfs = Array.isArray(m.keyframes) ? (m.keyframes as Record<string, unknown>[]) : [];
    let kfOut = 0;
    const kfStart = Math.max(0, kfs.length - MAX_KF_PTS);
    for (let i = kfStart; i < kfs.length; i++) {
      const tr = extractVec3(kfs[i]?.translation ?? kfs[i]);
      if (!tr) continue;
      const [tx, ty, tz] =
        frameKind === "flu" ? fluToDepthThree(tr[0], tr[1], tr[2]) : opticalToThree(tr[0], tr[1], tr[2]);
      const b = kfOut * 3;
      stageKfPos[b] = tx;
      stageKfPos[b + 1] = ty;
      stageKfPos[b + 2] = tz;
      kfOut++;
    }
    keyframeCount = kfOut;
    uploadTrajFn?.(stageKfPos, kfOut);

    // Current SLAM camera pose
    const mp = m.pose as Record<string, unknown> | undefined;
    if (mp && typeof mp === "object" && mp.valid !== false) {
      const tr = extractVec3(mp.translation ?? mp);
      const rq = extractQuat(mp.quat ?? mp.rotation ?? mp);
      if (tr) {
        const pos =
          frameKind === "flu" ? fluToDepthThree(tr[0], tr[1], tr[2]) : opticalToThree(tr[0], tr[1], tr[2]);
        const quat: [number, number, number, number] = rq
          ? frameKind === "flu"
            ? fluQuatToDepthThree(rq[0], rq[1], rq[2], rq[3])
            : opticalQuatToThree(rq[0], rq[1], rq[2], rq[3])
          : [0, 0, 0, 1];
        lastSensorPose = { pos, quat };
        updateSensorPoseFn?.(pos, quat);
      }
    }
    markDirtyFn?.();
  }

  function clearCloud() {
    depthRing = [];
    lastMapRaw = null;
    rxTimestamps = [];
    depthPointCount = 0;
    lastFramePoints = 0;
    mapLandmarkCount = 0;
    keyframeCount = 0;
    bufferFrameCount = 0;
    cloudFps = 0;
    lastSensorPose = null;
    uploadCloudFn?.(stageCloudPos, stageCloudCol, 0);
    uploadMapFn?.(stageMapPos, stageMapCol, 0);
    uploadTrajFn?.(stageKfPos, 0);
    updateSensorPoseFn?.([0, 0, 0], [0, 0, 0, 1]);
    markDirtyFn?.();
  }

  async function activatePreset(presetId: DepthPresetId) {
    if (!boardId || presetBusy) return;
    presetBusy = presetId;
    try {
      await call("board.pipeline.activate", { id: boardId, name: presetId });
      activePreset = presetId;
      clearCloud();
      showNotice("ok", `Activated pipeline preset "${presetId}" on ${boardName}.`);
    } catch (err) {
      showNotice(
        "err",
        `Could not activate "${presetId}": ${err instanceof Error ? err.message : String(err)}`,
      );
    } finally {
      presetBusy = null;
    }
  }

  function exportPly() {
    const totalPts =
      (showDepthCloud ? depthPointCount : 0) + (showMapLandmarks ? mapLandmarkCount : 0);
    if (totalPts === 0) {
      showNotice("info", "No reconstructed 3D points to export yet.");
      return;
    }
    const mergedPos = new Float32Array(totalPts * 3);
    const mergedCol = new Float32Array(totalPts * 3);
    let offset = 0;
    if (showDepthCloud && depthPointCount > 0) {
      mergedPos.set(stageCloudPos.subarray(0, depthPointCount * 3), 0);
      mergedCol.set(stageCloudCol.subarray(0, depthPointCount * 3), 0);
      offset += depthPointCount;
    }
    if (showMapLandmarks && mapLandmarkCount > 0) {
      mergedPos.set(stageMapPos.subarray(0, mapLandmarkCount * 3), offset * 3);
      mergedCol.set(stageMapCol.subarray(0, mapLandmarkCount * 3), offset * 3);
      offset += mapLandmarkCount;
    }
    const ply = serializePointCloudPly(mergedPos, mergedCol, offset);
    const blob = new Blob([ply], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    const safeName = (boardName || "raze").replace(/[^a-zA-Z0-9_-]+/g, "-").toLowerCase();
    a.href = url;
    a.download = `${safeName}-depth-3d-map.ply`;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    showNotice("ok", `Exported ${offset.toLocaleString()} 3D points to ${safeName}-depth-3d-map.ply.`);
  }

  // Re-apply color mode, clip bounds, or history depth live (even when paused!)
  $effect(() => {
    void historyFrames;
    void nearClipM;
    void farClipM;
    void colorMode;
    rebuildAccumulatedCloud();
    rebuildMapColors();
  });

  // Subscribe to board depth, map, and detections topics (also forwards embedded depth/map)
  $effect(() => {
    const bid = boardId;
    clearCloud();
    hasDepthStream = false;
    hasMapStream = false;
    slamState = null;
    if (!bid) return;

    void call<{ active?: string | null }>("board.pipeline.list", { id: bid })
      .then((res) => {
        if (res && typeof res.active === "string") activePreset = res.active;
      })
      .catch(() => {});

    const offDepth = followBoardTopic<unknown>(bid, "depth", (sample) => {
      ingestDepthSample(sample);
    });
    const offMap = followBoardTopic<unknown>(bid, "map", (sample) => {
      ingestMapSample(sample);
    });
    const offDet = followBoardTopic<unknown>(bid, "detections", (sample) => {
      if (sample && typeof sample === "object") {
        const s = sample as Record<string, unknown>;
        if (s.depth && typeof s.depth === "object") ingestDepthSample(s.depth);
        if (s.map && typeof s.map === "object") ingestMapSample(s.map);
      }
    });

    return () => {
      offDet();
      offMap();
      offDepth();
    };
  });

  onMount(() => {
    let gone = false;
    let teardown = () => {};

    void (async () => {
      if (!hostEl) return;
      try {
        const [THREE, { OrbitControls }, { createStudioLighting, disposeStudioObject }] =
          await Promise.all([loadThree(), loadOrbitControls(), loadStudioScene()]);
        if (gone || !hostEl) return;

        const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, powerPreference: "high-performance" });
        renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        const studio = createStudioLighting(scene, renderer, {
          scale: 4,
          groundY: -0.65,
          center: [0, -0.65, -1.6],
          quality: prefs.quality3d,
          showGround: true,
          groundSize: 16,
          gridOpacity: 0.34,
          maxPixelRatio: 1.5,
        });

        const camera = new THREE.PerspectiveCamera(52, 16 / 9, 0.05, 120);
        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.dampingFactor = 0.09;
        controls.minDistance = 0.25;
        controls.maxDistance = 24;

        const applyDefaultCamera = () => {
          // Sit cleanly behind & slightly above the sensor looking along -Z into the 0.4..4.0 m cloud
          camera.position.set(1.35, 0.95, 1.45);
          controls.target.set(0, 0, -1.65);
          controls.update();
        };
        applyDefaultCamera();

        // Origin coordinate axes at sensor reference (0, 0, 0): X=Red(Right), Y=Green(Up), Z=Blue(Back)
        const originAxes = new THREE.AxesHelper(0.32);
        scene.add(originAxes);

        // Live sensor camera wireframe frustum (points cleanly along -Z forward)
        const sensorGroup = new THREE.Group();
        const fz = -0.45;
        const fx = 0.30;
        const fy = 0.21;
        const frustumVerts = new Float32Array([
          0, 0, 0, -fx, -fy, fz,
          0, 0, 0, fx, -fy, fz,
          0, 0, 0, fx, fy, fz,
          0, 0, 0, -fx, fy, fz,
          -fx, -fy, fz, fx, -fy, fz,
          fx, -fy, fz, fx, fy, fz,
          fx, fy, fz, -fx, fy, fz,
          -fx, fy, fz, -fx, -fy, fz,
        ]);
        const frustumGeo = new THREE.BufferGeometry();
        frustumGeo.setAttribute("position", new THREE.BufferAttribute(frustumVerts, 3));
        const frustumLines = new THREE.LineSegments(
          frustumGeo,
          new THREE.LineBasicMaterial({ color: 0xe5484d, transparent: true, opacity: 0.92 }),
        );
        const sensorAxes = new THREE.AxesHelper(0.18);
        sensorGroup.add(frustumLines, sensorAxes);
        scene.add(sensorGroup);

        // Pre-allocated Depth Point Cloud GPU buffer
        const cloudGeo = new THREE.BufferGeometry();
        const cloudPosBuf = new Float32Array(MAX_CLOUD_PTS * 3);
        const cloudColBuf = new Float32Array(MAX_CLOUD_PTS * 3);
        cloudGeo.setAttribute("position", new THREE.BufferAttribute(cloudPosBuf, 3));
        cloudGeo.setAttribute("color", new THREE.BufferAttribute(cloudColBuf, 3));
        cloudGeo.setDrawRange(0, 0);
        const cloudMat = new THREE.PointsMaterial({
          size: 0.028,
          vertexColors: true,
          sizeAttenuation: true,
          transparent: true,
          opacity: 0.94,
        });
        const cloudObj = new THREE.Points(cloudGeo, cloudMat);
        cloudObj.frustumCulled = false;
        scene.add(cloudObj);

        // Pre-allocated SLAM Map Landmarks GPU buffer
        const mapGeo = new THREE.BufferGeometry();
        const mapPosBuf = new Float32Array(MAX_MAP_PTS * 3);
        const mapColBuf = new Float32Array(MAX_MAP_PTS * 3);
        mapGeo.setAttribute("position", new THREE.BufferAttribute(mapPosBuf, 3));
        mapGeo.setAttribute("color", new THREE.BufferAttribute(mapColBuf, 3));
        mapGeo.setDrawRange(0, 0);
        const mapMat = new THREE.PointsMaterial({
          size: 0.048,
          vertexColors: true,
          sizeAttenuation: true,
          transparent: true,
          opacity: 0.96,
        });
        const mapObj = new THREE.Points(mapGeo, mapMat);
        mapObj.frustumCulled = false;
        scene.add(mapObj);

        // Pre-allocated SLAM Keyframe Trajectory GPU buffer
        const trajGeo = new THREE.BufferGeometry();
        const trajPosBuf = new Float32Array(MAX_KF_PTS * 3);
        trajGeo.setAttribute("position", new THREE.BufferAttribute(trajPosBuf, 3));
        trajGeo.setDrawRange(0, 0);
        const trajLine = new THREE.Line(
          trajGeo,
          new THREE.LineBasicMaterial({ color: 0x10b981, transparent: true, opacity: 0.92 }),
        );
        trajLine.frustumCulled = false;
        const kfDots = new THREE.Points(
          trajGeo,
          new THREE.PointsMaterial({ color: 0x38bdf8, size: 0.065, sizeAttenuation: true }),
        );
        kfDots.frustumCulled = false;
        scene.add(trajLine, kfDots);

        let gpuCloudCount = 0;
        let gpuMapCount = 0;
        let gpuTrajCount = 0;
        let dirty = true;
        let isOrbiting = false;

        controls.addEventListener("start", () => {
          isOrbiting = true;
          dirty = true;
        });
        controls.addEventListener("change", () => {
          dirty = true;
        });
        controls.addEventListener("end", () => {
          isOrbiting = false;
          dirty = true;
        });

        uploadCloudFn = (pos, col, count) => {
          const n = Math.max(0, Math.min(MAX_CLOUD_PTS, count));
          if (n > 0) {
            cloudPosBuf.set(pos.subarray(0, n * 3), 0);
            cloudColBuf.set(col.subarray(0, n * 3), 0);
            cloudGeo.attributes.position!.needsUpdate = true;
            cloudGeo.attributes.color!.needsUpdate = true;
          }
          cloudGeo.setDrawRange(0, n);
          gpuCloudCount = n;
          dirty = true;
        };

        uploadMapFn = (pos, col, count) => {
          const n = Math.max(0, Math.min(MAX_MAP_PTS, count));
          if (n > 0) {
            mapPosBuf.set(pos.subarray(0, n * 3), 0);
            mapColBuf.set(col.subarray(0, n * 3), 0);
            mapGeo.attributes.position!.needsUpdate = true;
            mapGeo.attributes.color!.needsUpdate = true;
          }
          mapGeo.setDrawRange(0, n);
          gpuMapCount = n;
          dirty = true;
        };

        uploadTrajFn = (pos, count) => {
          const n = Math.max(0, Math.min(MAX_KF_PTS, count));
          if (n > 0) {
            trajPosBuf.set(pos.subarray(0, n * 3), 0);
            trajGeo.attributes.position!.needsUpdate = true;
          }
          trajGeo.setDrawRange(0, n);
          gpuTrajCount = n;
          dirty = true;
        };

        updateSensorPoseFn = (pos, quat) => {
          sensorGroup.position.set(pos[0], pos[1], pos[2]);
          sensorGroup.quaternion.set(quat[0], quat[1], quat[2], quat[3]);
          dirty = true;
        };

        resetViewFn = () => {
          applyDefaultCamera();
          dirty = true;
        };

        markDirtyFn = () => {
          dirty = true;
        };

        // Sync any already-buffered data
        if (lastSensorPose) updateSensorPoseFn(lastSensorPose.pos, lastSensorPose.quat);
        rebuildAccumulatedCloud();
        rebuildMapColors();

        const resize = () => {
          if (!hostEl) return;
          const w = Math.max(1, hostEl.clientWidth);
          const h = Math.max(1, hostEl.clientHeight);
          renderer.setSize(w, h, false);
          camera.aspect = w / h;
          camera.updateProjectionMatrix();
          dirty = true;
        };
        const ro = new ResizeObserver(resize);
        ro.observe(hostEl);
        resize();

        let lastPtSize = -1;
        let lastQuality = prefs.quality3d;
        let raf = 0;
        const loop = () => {
          if (gone) return;

          if (prefs.quality3d !== lastQuality) {
            lastQuality = prefs.quality3d;
            studio.setQuality(lastQuality);
            dirty = true;
          }

          const worldSize = 0.008 * pointSizePx;
          if (Math.abs(worldSize - lastPtSize) > 1e-5) {
            lastPtSize = worldSize;
            cloudMat.size = worldSize;
            mapMat.size = worldSize * 1.45;
            dirty = true;
          }

          cloudObj.visible = showDepthCloud && gpuCloudCount > 0;
          mapObj.visible = showMapLandmarks && gpuMapCount > 0;
          sensorGroup.visible = showCamFrustum;
          trajLine.visible = showTrajectory && gpuTrajCount >= 2;
          kfDots.visible = showTrajectory && gpuTrajCount > 0;

          if (dirty || isOrbiting) {
            controls.update();
            renderer.render(scene, camera);
            dirty = false;
          }
          raf = requestAnimationFrame(loop);
        };
        raf = requestAnimationFrame(loop);

        teardown = () => {
          cancelAnimationFrame(raf);
          ro.disconnect();
          uploadCloudFn = null;
          uploadMapFn = null;
          uploadTrajFn = null;
          updateSensorPoseFn = null;
          resetViewFn = null;
          markDirtyFn = null;
          controls.dispose();
          studio.dispose();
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
      if (noticeTimer) clearTimeout(noticeTimer);
      teardown();
    };
  });
</script>

<section class="panel fill depth-ws" style="min-height:0;overflow:hidden" data-workspace="depth3d">
  <div class="ph depth-ph">
    {#if depthPointCount > 0 || mapLandmarkCount > 0}
      <span class="chip ok mono" data-depth-status="live">
        <span class="dot ok pulse"></span>
        {depthPointCount > 0 ? `${depthPointCount.toLocaleString()} depth` : ""}{depthPointCount > 0 && mapLandmarkCount > 0 ? " · " : ""}{mapLandmarkCount > 0 ? `${mapLandmarkCount.toLocaleString()} map` : ""}
      </span>
    {:else}
      <span class="chip neu mono" data-depth-status="standby">
        <span class="dot off"></span>Standby · No 3D cloud
      </span>
    {/if}

    {#if slamState}
      <span class="chip {slamState === 'tracking' || slamState === 'relocalized' ? 'ok' : slamState === 'lost' ? 'err' : 'warn'} mono" data-depth-slam-state>
        SLAM: {slamState}
      </span>
    {/if}

    <span class="sp"></span>

    <div class="seg preset-seg" role="group" aria-label="Depth & 3D Map presets" data-depth-presets>
      {#each PRESETS as p (p.id)}
        <button
          type="button"
          class:on={activePreset === p.id}
          disabled={presetBusy !== null}
          title={p.hint}
          data-depth-preset={p.id}
          onclick={() => void activatePreset(p.id)}
        >
          {p.label}
        </button>
      {/each}
    </div>

    <button
      type="button"
      class="btn sm {paused ? 'pri' : 'quiet'}"
      data-depth-pause
      title="Pause or resume incoming 3D cloud frames"
      onclick={() => {
        paused = !paused;
        markDirtyFn?.();
      }}
    >
      <Icon name={paused ? "play" : "pause"} />{paused ? "Resume" : "Pause"}
    </button>

    <button type="button" class="btn sm quiet" data-depth-clear title="Clear accumulated 3D cloud & map" onclick={clearCloud}>
      <Icon name="trash" />Clear
    </button>

    <button type="button" class="btn sm quiet" data-depth-reset title="Reset 3D camera framing" onclick={() => resetViewFn?.()}>
      <Icon name="locate" />Reset
    </button>

    <button type="button" class="btn sm pri" data-depth-export-ply title="Download reconstructed 3D point cloud as ASCII .PLY" onclick={exportPly}>
      <Icon name="download" />Export .ply
    </button>

    <PrefsControls showQuality={true} compact={true} />
  </div>

  {#if notice}
    <Notice tone={notice.tone} text={notice.text} style="margin:6px 10px 0" ondismiss={() => (notice = null)} />
  {/if}

  <div class="depth-split">
    <div class="depth-stage" data-depth-stage>
      {#if webglFailed}
        <div class="empty-box" style="margin:auto">
          <div>WebGL unavailable in this renderer. Depth points: {depthPointCount.toLocaleString()}, Map landmarks: {mapLandmarkCount.toLocaleString()}.</div>
        </div>
      {:else}
        <div class="three-host" bind:this={hostEl}></div>

        {#if depthPointCount === 0 && mapLandmarkCount === 0}
          <div class="depth-standby" data-depth-standby>
            <div class="standby-row">
              <span class="dot off"></span>
              <b>Depth &amp; 3D Reconstruction Standby</b>
            </div>
            <div class="faint">
              Select a stereo or monocular depth preset above (e.g. <span class="mono">Stereo Depth</span> or <span class="mono">Stereo 3D Map</span>) on {boardName} to stream live 3D point clouds and SLAM landmarks.
            </div>
            {#if onNavigate}
              <div class="standby-acts">
                <button type="button" class="btn sm pri" onclick={() => onNavigate("pipelines")}>
                  <Icon name="bolt" />Open Pipelines
                </button>
                <button type="button" class="btn sm" onclick={() => onNavigate("field")}>
                  <Icon name="locate" />Localization
                </button>
              </div>
            {/if}
          </div>
        {/if}

        <!-- Floating Live Stats HUD -->
        <div class="depth-hud mono" data-depth-hud>
          <div>
            <b>{boardName}</b> · DEPTH &amp; 3D MAP · Frame: <b>{detectedFrame.toUpperCase()}</b>{paused ? " · PAUSED" : ""}
          </div>
          <div class="faint">
            Depth: {depthPointCount.toLocaleString()} pts ({bufferFrameCount}f) · Landmarks: {mapLandmarkCount.toLocaleString()} · Keyframes: {keyframeCount} · Range: {observedRangeM[0].toFixed(2)}–{observedRangeM[1].toFixed(2)} m{cloudFps > 0 ? ` · ${cloudFps.toFixed(1)} Hz` : ""}
          </div>
        </div>

        <!-- Live 2D Camera / Stereo PiP Overlay -->
        {#if showCameraPip && (depthPreviewSrc || liveCamSrc)}
          <div class="depth-pip" data-depth-pip>
            <div class="pip-hdr mono">
              <span class="dot ok"></span>
              <span class="ell">{depthPreviewSrc ? "Depth Map 2D" : activeCamera?.name || "Camera Feed"}</span>
              {#if liveCamFps > 0 && !depthPreviewSrc}
                <span class="faint">{liveCamFps} fps</span>
              {/if}
              <button type="button" class="pip-close" aria-label="Hide 2D preview" onclick={() => (showCameraPip = false)}>×</button>
            </div>
            <img src={depthPreviewSrc ?? liveCamSrc ?? ""} alt="Live 2D camera / depth preview" />
          </div>
        {/if}
      {/if}
    </div>

    <aside class="depth-dock" data-depth-inspector>
      <div class="dd-sec">
        <div class="dd-head">
          <b>Reconstruction Controls</b>
          <span class="sp"></span>
          <span class="chip neu mono">{prefs.quality3d}</span>
        </div>

        {#if cameras.length > 0}
          <label class="dd-field">
            <span>Active Camera (2D PiP)</span>
            <select class="sel mono" data-depth-cam bind:value={selectedCamId}>
              {#each cameras as c (c.id)}
                <option value={c.id}>{c.name || c.id}</option>
              {/each}
            </select>
          </label>
        {/if}

        <div class="dd-field">
          <div class="dd-row">
            <span>Accumulation Buffer</span>
            <span class="mono">{historyFrames === 1 ? "Live (1 frame)" : `${historyFrames} frames`}</span>
          </div>
          <div class="seg" role="radiogroup" aria-label="Accumulation frames" data-depth-history>
            {#each [1, 10, 25, 60] as n (n)}
              <button type="button" class:on={historyFrames === n} onclick={() => (historyFrames = n as 1 | 10 | 25 | 60)}>
                {n === 1 ? "Live" : `${n}f`}
              </button>
            {/each}
          </div>
        </div>

        <div class="dd-field">
          <div class="dd-row">
            <span>Color Mode</span>
            <span class="mono">{colorMode}</span>
          </div>
          <div class="seg" role="radiogroup" aria-label="Point cloud color mode" data-depth-color-mode>
            <button type="button" class:on={colorMode === "turbo"} onclick={() => (colorMode = "turbo")}>Turbo</button>
            <button type="button" class:on={colorMode === "height"} onclick={() => (colorMode = "height")}>Height</button>
            <button type="button" class:on={colorMode === "rgb"} onclick={() => (colorMode = "rgb")}>RGB</button>
          </div>
        </div>

        <label class="dd-field">
          <div class="dd-row">
            <span>Point Size</span>
            <span class="mono">{pointSizePx.toFixed(1)} px</span>
          </div>
          <input type="range" min="1" max="8" step="0.5" data-depth-pt-size bind:value={pointSizePx} />
        </label>

        <label class="dd-field">
          <div class="dd-row">
            <span>Near Depth Clip</span>
            <span class="mono">{nearClipM.toFixed(2)} m</span>
          </div>
          <input type="range" min="0.1" max="3.0" step="0.05" data-depth-near bind:value={nearClipM} />
        </label>

        <label class="dd-field">
          <div class="dd-row">
            <span>Far Depth Clip</span>
            <span class="mono">{farClipM.toFixed(2)} m</span>
          </div>
          <input type="range" min="0.5" max="10.0" step="0.1" data-depth-far bind:value={farClipM} />
        </label>

        <div class="dd-field">
          <div class="dd-row">
            <span>Input Frame</span>
            <span class="mono">{frameOverride === "auto" ? `Auto (${detectedFrame})` : frameOverride}</span>
          </div>
          <div class="seg" role="radiogroup" aria-label="Coordinate frame convention" data-depth-frame-mode>
            <button type="button" class:on={frameOverride === "auto"} onclick={() => (frameOverride = "auto")}>Auto</button>
            <button type="button" class:on={frameOverride === "optical"} onclick={() => (frameOverride = "optical")}>Optical</button>
            <button type="button" class:on={frameOverride === "flu"} onclick={() => (frameOverride = "flu")}>FLU</button>
          </div>
        </div>
      </div>

      <div class="dd-sec">
        <div class="dd-head"><b>Scene Layers</b></div>
        <div class="dd-pills" data-depth-layers>
          <button type="button" class="dock-pill" class:on={showDepthCloud} data-depth-layer="cloud" onclick={() => { showDepthCloud = !showDepthCloud; markDirtyFn?.(); }}>Depth Cloud</button>
          <button type="button" class="dock-pill" class:on={showMapLandmarks} data-depth-layer="landmarks" onclick={() => { showMapLandmarks = !showMapLandmarks; markDirtyFn?.(); }}>Landmarks</button>
          <button type="button" class="dock-pill" class:on={showCamFrustum} data-depth-layer="frustum" onclick={() => { showCamFrustum = !showCamFrustum; markDirtyFn?.(); }}>Frustum</button>
          <button type="button" class="dock-pill" class:on={showTrajectory} data-depth-layer="trajectory" onclick={() => { showTrajectory = !showTrajectory; markDirtyFn?.(); }}>Trajectory</button>
          <button type="button" class="dock-pill" class:on={showCameraPip} data-depth-layer="pip" onclick={() => (showCameraPip = !showCameraPip)}>2D PiP</button>
        </div>
      </div>

      <div class="dd-sec" data-depth-stats>
        <div class="dd-head">
          <b>Live Telemetry</b>
          <span class="sp"></span>
          <span class="chip {hasDepthStream || hasMapStream ? 'ok' : 'neu'} mono">
            {hasDepthStream || hasMapStream ? "Streaming" : "Idle"}
          </span>
        </div>
        <div class="dd-kv mono">
          <span>Depth Cloud</span><b data-depth-stat-pts>{depthPointCount.toLocaleString()}</b>
          <span>Last Frame</span><b>{lastFramePoints.toLocaleString()}</b>
          <span>Map Landmarks</span><b data-depth-stat-map>{mapLandmarkCount.toLocaleString()}</b>
          <span>Keyframes</span><b data-depth-stat-kfs>{keyframeCount.toLocaleString()}</b>
          <span>Cloud Rate</span><b>{cloudFps > 0 ? `${cloudFps.toFixed(1)} Hz` : "—"}</b>
          <span>Depth Span</span><b>{observedRangeM[0].toFixed(2)}–{observedRangeM[1].toFixed(2)} m</b>
        </div>
      </div>
    </aside>
  </div>
</section>

<style>
  .depth-ws {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .depth-ph {
    flex-wrap: wrap;
    gap: 6px;
  }
  .preset-seg {
    flex-wrap: wrap;
  }
  .depth-split {
    flex: 1 1 auto;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 280px;
    overflow: hidden;
  }
  @media (max-width: 980px) {
    .depth-split {
      grid-template-columns: minmax(0, 1fr) 236px;
    }
  }
  .depth-stage {
    position: relative;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    background: var(--bg-canvas, var(--bg));
  }
  .three-host {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .three-host :global(canvas) {
    display: block;
    width: 100% !important;
    height: 100% !important;
  }
  .depth-standby {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    max-width: 420px;
    padding: 14px 16px;
    border-radius: var(--r-md);
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.25);
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 12px;
    z-index: 4;
  }
  .standby-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .standby-acts {
    display: flex;
    gap: 6px;
    margin-top: 2px;
  }
  .depth-hud {
    position: absolute;
    left: 10px;
    top: 10px;
    padding: 6px 10px;
    border-radius: var(--r-sm);
    background: color-mix(in srgb, var(--bg-elev) 88%, transparent);
    border: 1px solid var(--border);
    backdrop-filter: blur(8px);
    font-size: 11px;
    line-height: 1.4;
    pointer-events: none;
    z-index: 3;
    max-width: calc(100% - 20px);
  }
  .depth-pip {
    position: absolute;
    left: 10px;
    bottom: 10px;
    width: 248px;
    max-width: 42%;
    border-radius: var(--r-md);
    overflow: hidden;
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    box-shadow: 0 10px 24px rgba(0, 0, 0, 0.35);
    z-index: 4;
  }
  .pip-hdr {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px;
    font-size: 11px;
    border-bottom: 1px solid var(--border);
  }
  .pip-close {
    margin-left: auto;
    border: none;
    background: transparent;
    color: var(--fg-muted);
    cursor: pointer;
    font-size: 14px;
    line-height: 1;
    padding: 0 3px;
  }
  .pip-close:hover {
    color: var(--fg);
  }
  .depth-pip img {
    display: block;
    width: 100%;
    height: auto;
    max-height: 164px;
    object-fit: cover;
  }
  .depth-dock {
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    border-left: 1px solid var(--border);
    background: var(--bg-elev);
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .dd-sec {
    padding: 9px 10px;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--bg-surface);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .dd-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
  }
  .dd-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11.5px;
    color: var(--fg-muted);
  }
  .dd-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .dd-field input[type="range"] {
    width: 100%;
    accent-color: var(--accent);
  }
  .dd-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .dock-pill {
    padding: 3px 8px;
    font-size: 11px;
    font-weight: 500;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--bg-elev);
    color: var(--fg-muted);
    cursor: pointer;
  }
  .dock-pill.on {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  .dd-kv {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 4px 8px;
    font-size: 11.5px;
    color: var(--fg-muted);
  }
  .dd-kv b {
    color: var(--fg);
    text-align: right;
  }
</style>
