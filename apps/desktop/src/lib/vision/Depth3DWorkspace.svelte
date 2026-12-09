<script lang="ts">
  // Dedicated Depth & 3D Map Studio (`Depth3DWorkspace.svelte`):
  // - Three clear view modes:
  //   1. `Depth Overlay` (DEFAULT): live colored camera video with a smooth, bilinearly-upsampled
  //      semi-transparent colorized depth heatmap meshed over pixels (`depth.grid_b64` u8 inverse-depth
  //      grid with automatic fallback splatting `depth.points`), opacity slider (default 55%),
  //      Colormap selector (Turbo / Inferno / Magma / Grayscale), live cursor metric distance crosshair,
  //      and min/max gradient legend bar.
  //   2. `Split View`: side-by-side Depth Overlay + Calm 3D Point Cloud.
  //   3. `3D Point Cloud`: calm non-exaggerated scaling (2.0 px default), soft 95th-percentile outlier
  //      clamping, subtle floor grid + metric distance rings (0.5 m, 1 m, 2 m, 3 m), sensor frustum,
  //      multi-frame accumulation ring buffer (Live / 10f / 25f / 60f), SLAM landmarks/keyframes, & .PLY export.
  import { onMount } from "svelte";
  import { loadThree, loadOrbitControls, loadStudioScene } from "../3d/load";
  import { call } from "../api/client";
  import { followBoardTopic } from "../api/live";
  import type { BoardCamera } from "../board/types";
  import { prefs } from "../stores/prefs.svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import PrefsControls from "../ui/PrefsControls.svelte";
  import ActivePipelinesBar, { type ResultTab } from "./ActivePipelinesBar.svelte";
  import {
    MeasureOverlay3D,
    computeMeasurement,
    formatInches,
    formatMeters,
    formatSignedMeters,
    snapColorCss,
    type MeasureAnchor,
    type MeasureEntry,
    type ProjectedLabel,
  } from "../3d/measure3d";
  import {
    cameraMatchesTarget,
    filterRealCameras,
    findMatchingCamera,
    isStereoCameraCandidate,
    resolveMjpegUrl,
    startCameraStream,
  } from "./cameraStream";
  import { extractQuat, extractVec3 } from "./localizationMath";
  import {
    buildColormapLut,
    colormapCssGradient,
    computeSoftDepthCap,
    computeStereoEyeCrop,
    decodeDepthGridB64Into,
    detectPayloadFrame,
    fluQuatToDepthThree,
    fluToDepthThree,
    getColormapFloatLut,
    heightColorRgb,
    inverseDepthByteToMeters,
    opticalQuatToThree,
    opticalToThree,
    serializePointCloudPly,
    unprojectDepthGridInto,
    type ColorMode,
    type DepthColormap,
    type DepthCoordFrame,
    type StereoEyeMode,
  } from "./depthMath";

  let {
    boardId = "",
    boardName,
    cameras = [],
    onNavigate,
    active = true,
    embedded = false,
  }: {
    boardId?: string;
    boardName: string;
    cameras?: BoardCamera[];
    onNavigate?: (ws: ResultTab) => void;
    active?: boolean;
    embedded?: boolean;
  } = $props();

  type DepthViewMode = "overlay" | "split" | "cloud";

  type DepthPresetId =
    | "stereo-depth-live"
    | "stereo-mapping-3d-live"
    | "mono-depth-live"
    | "mapping-3d-live";

  const PRESETS: readonly { id: DepthPresetId; label: string; hint: string }[] = [
    { id: "stereo-depth-live", label: "Stereo Depth", hint: "Metric stereo SGBM depth overlay & cloud" },
    { id: "stereo-mapping-3d-live", label: "Stereo 3D Map", hint: "Stereo metric depth + SLAM landmarks" },
    { id: "mono-depth-live", label: "Mono Depth", hint: "Monocular keyframe dense depth" },
    { id: "mapping-3d-live", label: "3D Mapping", hint: "Feature SLAM landmarks & keyframes" },
  ];

  const MAX_CLOUD_PTS = 150_000;
  const MAX_FRAME_PTS = 32_768;
  const MAX_MAP_PTS = 65_536;
  const MAX_KF_PTS = 2048;

  // View & Controls state
  let viewMode = $state<DepthViewMode>("overlay");
  let activePreset = $state<string | null>(null);
  let presetBusy = $state<string | null>(null);
  let selectedCamId = $state<string>("");
  let userPickedCam = $state(false);
  let depthSourceCamera = $state<string | null>(null);
  let historyFrames = $state<1 | 10 | 25 | 60>(10);
  let pointSizePx = $state(2.0);
  let nearClipM = $state(0.2);
  let farClipM = $state(6.0);
  let colorMode = $state<ColorMode>("turbo");
  let overlayColormap = $state<DepthColormap>("turbo");
  let overlayOpacityPct = $state<number>(55);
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
  let hasGridStream = $state(false);
  let bufferFrameCount = $state(0);

  // 2D Depth Overlay canvas + SBS stereo eye crop + live cursor readout state
  let overlayCanvasEl = $state<HTMLCanvasElement | null>(null);
  let overlayStageEl = $state<HTMLDivElement | null>(null);
  let overlayImgEl = $state<HTMLImageElement | null>(null);
  let stereoEyeMode = $state<StereoEyeMode>("auto");
  let imgNaturalSize = $state<{ w: number; h: number } | null>(null);
  let cursorReadout = $state<{ xPct: number; yPct: number; distM: number | null } | null>(null);

  const stereoCrop = $derived.by(() => {
    const nat = imgNaturalSize;
    if (!nat || nat.w <= 0 || nat.h <= 0) {
      return computeStereoEyeCrop(640, 400, stereoEyeMode);
    }
    return computeStereoEyeCrop(nat.w, nat.h, stereoEyeMode);
  });

  function swapStereoEye() {
    const cur = stereoCrop.eye;
    stereoEyeMode = cur === "right" ? "left" : "right";
  }

  function onOverlayImgLoad() {
    const img = overlayImgEl;
    if (!img || img.naturalWidth <= 0 || img.naturalHeight <= 0) return;
    if (!imgNaturalSize || imgNaturalSize.w !== img.naturalWidth || imgNaturalSize.h !== img.naturalHeight) {
      imgNaturalSize = { w: img.naturalWidth, h: img.naturalHeight };
    }
    renderDepthOverlayCanvas();
  }

  type DepthGridState = {
    bytes: Uint8Array;
    w: number;
    h: number;
    minM: number;
    maxM: number;
  };
  let latestGrid: DepthGridState | null = null;
  let offscreenGridCanvas: HTMLCanvasElement | null = null;
  let cachedOverlayImgData: ImageData | null = null;
  let cachedOverlayImgW = 0;
  let cachedOverlayImgH = 0;
  let scratchGridBytes = new Uint8Array(32_768);

  // 2D live camera / stereo preview state
  let depthPreviewSrc = $state<string | null>(null);
  let pipCanvasEl = $state<HTMLCanvasElement | null>(null);
  let liveCamSrc = $state<string | null>(null);
  $effect(() => {
    if (pipCanvasEl && hasGridStream) renderDepthOverlayCanvas();
  });
  let liveCamFps = $state(0);
  let webglFailed = $state(false);
  let hostEl = $state<HTMLDivElement | null>(null);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let noticeTimer: ReturnType<typeof setTimeout> | null = null;

  const legendGradient = $derived(colormapCssGradient(overlayColormap));

  function showNotice(tone: "ok" | "err" | "info", text: string) {
    notice = { tone, text };
    if (noticeTimer) clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => {
      notice = null;
      noticeTimer = null;
    }, 4000);
  }

  // Defense-in-depth: exclude non-camera topics (e.g. `lemnos.lights.values`)
  const realCameras = $derived(filterRealCameras(cameras));

  // Matched depth source camera (by `depth.camera`, depth run's `camera`, or USB/stereo fallback)
  const depthCameraTarget = $derived.by((): BoardCamera | null => {
    if (realCameras.length === 0) return null;
    if (depthSourceCamera) {
      const m = findMatchingCamera(realCameras, depthSourceCamera);
      if (m) return m;
    }
    if (activePreset && /stereo/i.test(activePreset)) {
      const s = realCameras.find(isStereoCameraCandidate);
      if (s) return s;
    }
    return null;
  });

  // Keep selected camera synced with reported real board cameras (preferring depth camera automatically)
  const activeCamera = $derived.by(() => {
    if (realCameras.length === 0) return null;
    const picked = realCameras.find((c) => c.id === selectedCamId);
    if (picked) return picked;
    return depthCameraTarget ?? realCameras[0]!;
  });

  // Strict per-camera depth binding: NEVER overlay depth heatmap onto a non-matching camera!
  const depthCameraMatches = $derived.by(() => {
    if (!depthSourceCamera || !activeCamera) return true;
    return cameraMatchesTarget(activeCamera, depthSourceCamera);
  });

  function switchToDepthCamera() {
    userPickedCam = false;
    const target = depthCameraTarget;
    if (target) {
      selectedCamId = target.id;
    }
  }

  $effect(() => {
    if (realCameras.length === 0) return;
    const target = depthCameraTarget;
    if (!userPickedCam && target && selectedCamId !== target.id) {
      selectedCamId = target.id;
      return;
    }
    if (!realCameras.some((c) => c.id === selectedCamId)) {
      selectedCamId = (target ?? realCameras[0]!).id;
    }
  });

  // Live 2D camera stream for Depth Overlay, Split View, or 3D PiP (prefers zero-base64 native MJPEG!)
  let usingMjpegOverlay = $state(false);
  $effect(() => {
    const needFeed = active && (viewMode !== "cloud" || showCameraPip);
    const cam = activeCamera;
    const bid = boardId;
    if (!needFeed || !cam || !bid) {
      liveCamSrc = null;
      liveCamFps = 0;
      usingMjpegOverlay = false;
      return;
    }
    let alive = true;
    let stopFallback: (() => void) | null = null;
    void resolveMjpegUrl(bid, cam).then((mjpegUrl) => {
      if (!alive) return;
      if (mjpegUrl) {
        liveCamSrc = mjpegUrl;
        liveCamFps = 0;
        usingMjpegOverlay = true;
        return;
      }
      usingMjpegOverlay = false;
      stopFallback = startCameraStream(
        bid,
        cam,
        (u) => {
          if (u.src) liveCamSrc = u.src;
          liveCamFps = u.fps;
        },
        { intervalMs: viewMode === "cloud" ? 66 : 33 },
      );
    });
    return () => {
      alive = false;
      usingMjpegOverlay = false;
      stopFallback?.();
    };
  });

  // Continuous smooth 60 FPS canvas repaint while streaming native `multipart/x-mixed-replace` MJPEG
  // (browser `<img>.onload` only fires on the first multipart frame, so rAF composites every new frame).
  // Automatically paused when `!active` (hidden keep-alive tab) so CPU/GPU usage drops to 0%.
  $effect(() => {
    if (!active || !usingMjpegOverlay || viewMode === "cloud" || paused) return;
    let rafId = 0;
    const step = () => {
      renderDepthOverlayCanvas();
      rafId = requestAnimationFrame(step);
    };
    rafId = requestAnimationFrame(step);
    return () => cancelAnimationFrame(rafId);
  });

  function renderDepthOverlayCanvas() {
    const canvas = overlayCanvasEl;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const img = overlayImgEl;
    const hasImg = Boolean(img && img.complete && img.naturalWidth > 0 && img.naturalHeight > 0);
    const crop = hasImg
      ? computeStereoEyeCrop(img!.naturalWidth, img!.naturalHeight, stereoEyeMode)
      : computeStereoEyeCrop(
          latestGrid ? Math.max(640, latestGrid.w * 4) : 640,
          latestGrid ? Math.max(400, latestGrid.h * 4) : 400,
          "full",
        );

    const cw = Math.max(1, crop.sw);
    const ch = Math.max(1, crop.sh);
    if (canvas.width !== cw || canvas.height !== ch) {
      canvas.width = cw;
      canvas.height = ch;
    }

    ctx.globalAlpha = 1;
    ctx.clearRect(0, 0, cw, ch);

    // 1. Draw the exact cropped single eye (or solid dark stage when rendering pure grid_b64 depth)
    if (hasImg) {
      ctx.drawImage(img!, crop.sx, crop.sy, crop.sw, crop.sh, 0, 0, cw, ch);
    } else {
      ctx.fillStyle = "#0b0e14";
      ctx.fillRect(0, 0, cw, ch);
    }

    // 2. Strict per-camera guard: NEVER overlay depth on a camera that does not match `depth.camera`!
    if (!depthCameraMatches) return;

    // 3. Composite the smooth bilinearly-upsampled colorized depth heatmap onto the exact same pixel grid
    if (!latestGrid || latestGrid.w <= 0 || latestGrid.h <= 0) return;

    const { bytes, w, h, minM, maxM } = latestGrid;
    const lut = buildColormapLut(overlayColormap);
    const clipNear = Math.max(0.05, nearClipM);
    const clipFar = Math.max(clipNear + 0.1, farClipM);

    if (!offscreenGridCanvas) {
      offscreenGridCanvas = document.createElement("canvas");
    }
    if (offscreenGridCanvas.width !== w || offscreenGridCanvas.height !== h) {
      offscreenGridCanvas.width = w;
      offscreenGridCanvas.height = h;
    }
    const octx = offscreenGridCanvas.getContext("2d");
    if (!octx) return;
    if (!cachedOverlayImgData || cachedOverlayImgW !== w || cachedOverlayImgH !== h) {
      cachedOverlayImgData = octx.createImageData(w, h);
      cachedOverlayImgW = w;
      cachedOverlayImgH = h;
    }
    const imgData = cachedOverlayImgData;
    const px = imgData.data;

    for (let i = 0; i < w * h; i++) {
      const b = bytes[i] ?? 0;
      const o = i * 4;
      if (b === 0) {
        px[o + 3] = 0;
        continue;
      }
      const dist = inverseDepthByteToMeters(b, minM, maxM);
      if (dist === null || dist < clipNear || dist > clipFar) {
        px[o + 3] = 0;
        continue;
      }
      const li = b * 3;
      px[o] = lut[li]!;
      px[o + 1] = lut[li + 1]!;
      px[o + 2] = lut[li + 2]!;
      px[o + 3] = 255;
    }
    octx.putImageData(imgData, 0, 0);

    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = "high";
    ctx.globalAlpha = hasImg ? Math.max(0, Math.min(1, overlayOpacityPct / 100)) : 1;
    ctx.drawImage(offscreenGridCanvas, 0, 0, cw, ch);
    ctx.globalAlpha = 1;

    // Also mirror the smooth colorized depth map into the 3D Cloud 2D PiP canvas when mounted.
    if (pipCanvasEl && !depthPreviewSrc && !liveCamSrc) {
      const pctx = pipCanvasEl.getContext("2d");
      if (pctx) {
        pctx.fillStyle = "#0b0e14";
        pctx.fillRect(0, 0, pipCanvasEl.width, pipCanvasEl.height);
        pctx.imageSmoothingEnabled = true;
        pctx.imageSmoothingQuality = "high";
        pctx.drawImage(offscreenGridCanvas, 0, 0, pipCanvasEl.width, pipCanvasEl.height);
      }
    }
  }

  function updateCursorDepth(ev: MouseEvent) {
    const el = overlayStageEl;
    const canvas = overlayCanvasEl;
    if (!el || !canvas) return;
    const stageRect = el.getBoundingClientRect();
    if (stageRect.width <= 0 || stageRect.height <= 0) return;

    // Map pointer against the exact letterboxed image rect (`object-fit: contain`) so cursor
    // metric probes align pixel-for-pixel with the cropped eye & depth heatmap.
    const natAspect = canvas.width > 0 && canvas.height > 0 ? canvas.width / canvas.height : 16 / 10;
    const boxAspect = stageRect.width / stageRect.height;
    let drawW = stageRect.width;
    let drawH = stageRect.height;
    let offX = 0;
    let offY = 0;
    if (boxAspect > natAspect) {
      drawW = stageRect.height * natAspect;
      offX = (stageRect.width - drawW) / 2;
    } else {
      drawH = stageRect.width / natAspect;
      offY = (stageRect.height - drawH) / 2;
    }

    const u = Math.max(0, Math.min(1, (ev.clientX - stageRect.left - offX) / Math.max(1, drawW)));
    const v = Math.max(0, Math.min(1, (ev.clientY - stageRect.top - offY) / Math.max(1, drawH)));
    let distM: number | null = null;
    if (depthCameraMatches && latestGrid && latestGrid.w > 0 && latestGrid.h > 0) {
      const gx = Math.min(latestGrid.w - 1, Math.floor(u * latestGrid.w));
      const gy = Math.min(latestGrid.h - 1, Math.floor(v * latestGrid.h));
      const byte = latestGrid.bytes[gy * latestGrid.w + gx] ?? 0;
      distM = inverseDepthByteToMeters(byte, latestGrid.minM, latestGrid.maxM);
    }
    cursorReadout = {
      xPct: ((offX + u * drawW) / stageRect.width) * 100,
      yPct: ((offY + v * drawH) / stageRect.height) * 100,
      distM,
    };
  }

  /** Synthesize a smooth inverse-depth u8 grid from 3D optical points when `grid_b64` is absent. */
  function synthesizeGridFromPoints(
    coords: Float32Array,
    dists: Float32Array,
    count: number,
    minM: number,
    maxM: number,
  ): DepthGridState | null {
    if (count === 0) return null;
    const gw = 64;
    const gh = 40;
    const bytes = new Uint8Array(gw * gh);
    const far = 1 / Math.max(0.2, maxM);
    const near = 1 / Math.max(0.05, minM);
    const span = Math.max(1e-5, near - far);
    // Approximate pinhole FOV (~90 deg horiz, ~64 deg vert) for fallback splatting
    const tanX = 0.92;
    const tanY = 0.62;
    for (let i = 0; i < count; i++) {
      const b = i * 3;
      const tx = coords[b]!;
      const ty = coords[b + 1]!;
      const tz = coords[b + 2]!; // forward is -Z
      const zFwd = -tz;
      if (zFwd < minM || zFwd > maxM) continue;
      const u = 0.5 + tx / (2 * zFwd * tanX);
      const v = 0.5 - ty / (2 * zFwd * tanY);
      if (u < 0 || u >= 1 || v < 0 || v >= 1) continue;
      const gx = Math.floor(u * gw);
      const gy = Math.floor(v * gh);
      const invZ = 1 / Math.max(minM, dists[i]!);
      const norm = Math.max(0, Math.min(1, (invZ - far) / span));
      const val = Math.max(1, Math.min(255, Math.round(1 + norm * 254)));
      // Splat a small 2x2 neighborhood for smooth bilinear interpolation
      for (let dy = 0; dy <= 1; dy++) {
        const ny = gy + dy;
        if (ny < 0 || ny >= gh) continue;
        for (let dx = 0; dx <= 1; dx++) {
          const nx = gx + dx;
          if (nx < 0 || nx >= gw) continue;
          const idx = ny * gw + nx;
          if (val > bytes[idx]!) bytes[idx] = val;
        }
      }
    }
    return { bytes, w: gw, h: gh, minM, maxM };
  }

  // Pre-allocated 150,000-point circular ring buffer (zero per-frame heap allocations!)
  type RingSlice = {
    start: number;
    count: number;
    minM: number;
    maxM: number;
  };
  const ringPos = new Float32Array(MAX_CLOUD_PTS * 3);
  const ringRgb = new Float32Array(MAX_CLOUD_PTS * 3);
  const ringDist = new Float32Array(MAX_CLOUD_PTS);
  let ringSlices: RingSlice[] = [];
  let ringWriteCursor = 0;
  let ringTotalPts = 0;

  // Reusable single-frame unprojection scratch buffers (200×150 = 30,000+ pts, zero allocs)
  const scratchFramePos = new Float32Array(MAX_FRAME_PTS * 3);
  const scratchFrameCol = new Float32Array(MAX_FRAME_PTS * 3);
  const scratchFrameDist = new Float32Array(MAX_FRAME_PTS);
  const softCapSample = new Float32Array(300);

  let rxTimestamps: number[] = [];

  // Pre-allocated GPU backing buffers (shared directly with Three.js BufferAttributes + PLY export)
  const stageCloudPos = new Float32Array(MAX_CLOUD_PTS * 3);
  const stageCloudCol = new Float32Array(MAX_CLOUD_PTS * 3);
  const stageMapPos = new Float32Array(MAX_MAP_PTS * 3);
  const stageMapCol = new Float32Array(MAX_MAP_PTS * 3);
  const stageKfPos = new Float32Array(MAX_KF_PTS * 3);
  const rawMapCoords = new Float32Array(MAX_MAP_PTS * 3);
  let rawMapCount = 0;

  let lastSensorPose: { pos: [number, number, number]; quat: [number, number, number, number] } | null = null;

  // Interactive 3D Measurement Tool (`M` hotkey, `Esc` to exit)
  let measureMode = $state(false);
  let measurePendingA = $state<MeasureAnchor | null>(null);
  let measureHover = $state<MeasureAnchor | null>(null);
  let measurements = $state<MeasureEntry[]>([]);
  let projectedMeasureLabels = $state<ProjectedLabel[]>([]);
  let nextMeasureId = 1;
  let syncMeasureLockedFn: (() => void) | null = null;

  function toggleMeasureMode() {
    if (viewMode === "overlay") viewMode = "cloud";
    measureMode = !measureMode;
    if (!measureMode) {
      measurePendingA = null;
      measureHover = null;
    }
    markDirtyFn?.();
  }

  function deleteMeasurement(id: number) {
    measurements = measurements.filter((m) => m.id !== id);
    syncMeasureLockedFn?.();
    markDirtyFn?.();
  }

  function clearMeasurements() {
    measurements = [];
    measurePendingA = null;
    syncMeasureLockedFn?.();
    markDirtyFn?.();
  }

  // Three.js runtime hooks wired inside onMount
  let uploadCloudFn: ((count: number) => void) | null = null;
  let uploadMapFn: ((count: number) => void) | null = null;
  let uploadTrajFn: ((count: number) => void) | null = null;
  let updateSensorPoseFn: ((pos: [number, number, number], quat: [number, number, number, number]) => void) | null = null;
  let resetViewFn: (() => void) | null = null;
  let resizeThreeFn: (() => void) | null = null;
  let markDirtyFn: (() => void) | null = null;
  let syncActiveFn: (() => void) | null = null;

  function computeRingSliceSoftCap(slice: RingSlice, maxClipM: number): number {
    if (slice.count <= 8) return maxClipM;
    if (slice.start + slice.count <= MAX_CLOUD_PTS) {
      return computeSoftDepthCap(ringDist.subarray(slice.start, slice.start + slice.count), slice.count, maxClipM);
    }
    const step = Math.max(1, Math.floor(slice.count / 256));
    let n = 0;
    for (let i = 0; i < slice.count && n < softCapSample.length; i += step) {
      const idx = (slice.start + i) % MAX_CLOUD_PTS;
      const v = ringDist[idx]!;
      if (v > 0.05 && v <= maxClipM) softCapSample[n++] = v;
    }
    if (n === 0) return maxClipM;
    const sub = softCapSample.subarray(0, n);
    sub.sort();
    const p95 = sub[Math.min(n - 1, Math.floor(n * 0.95))]!;
    return Math.min(maxClipM, Math.max(0.8, p95 * 1.15));
  }

  function pushFrameToRing(count: number, minM: number, maxM: number) {
    const take = Math.min(count, MAX_CLOUD_PTS);
    if (take <= 0) return;

    if (historyFrames === 1) {
      ringPos.set(scratchFramePos.subarray(0, take * 3), 0);
      ringRgb.set(scratchFrameCol.subarray(0, take * 3), 0);
      ringDist.set(scratchFrameDist.subarray(0, take), 0);
      ringSlices = [{ start: 0, count: take, minM, maxM }];
      ringWriteCursor = take % MAX_CLOUD_PTS;
      ringTotalPts = take;
      return;
    }

    while (
      ringSlices.length > 0 &&
      (ringSlices.length >= historyFrames || ringTotalPts + take > MAX_CLOUD_PTS)
    ) {
      const dropped = ringSlices.shift()!;
      ringTotalPts -= dropped.count;
    }

    const firstPart = Math.min(take, MAX_CLOUD_PTS - ringWriteCursor);
    ringPos.set(scratchFramePos.subarray(0, firstPart * 3), ringWriteCursor * 3);
    ringRgb.set(scratchFrameCol.subarray(0, firstPart * 3), ringWriteCursor * 3);
    ringDist.set(scratchFrameDist.subarray(0, firstPart), ringWriteCursor);
    const rem = take - firstPart;
    if (rem > 0) {
      ringPos.set(scratchFramePos.subarray(firstPart * 3, take * 3), 0);
      ringRgb.set(scratchFrameCol.subarray(firstPart * 3, take * 3), 0);
      ringDist.set(scratchFrameDist.subarray(firstPart, take), 0);
    }

    ringSlices.push({ start: ringWriteCursor, count: take, minM, maxM });
    ringWriteCursor = (ringWriteCursor + take) % MAX_CLOUD_PTS;
    ringTotalPts += take;
  }

  function rebuildAccumulatedCloud() {
    if (ringSlices.length === 0) {
      depthPointCount = 0;
      bufferFrameCount = 0;
      uploadCloudFn?.(0);
      return;
    }

    while (ringSlices.length > historyFrames) {
      const dropped = ringSlices.shift()!;
      ringTotalPts -= dropped.count;
    }
    bufferFrameCount = ringSlices.length;

    const minC = Math.max(0.05, nearClipM);
    const rawMaxC = Math.max(minC + 0.1, farClipM);
    const latest = ringSlices[ringSlices.length - 1]!;
    // Soft 95th-percentile clamp so sparse stereo outlier dots never blow up 3D framing
    const maxC = computeRingSliceSoftCap(latest, rawMaxC);
    const invSpan = 1 / Math.max(0.1, maxC - minC);
    const mode = colorMode;
    const lut = getColormapFloatLut(overlayColormap);

    const stride = ringTotalPts > MAX_CLOUD_PTS ? Math.ceil(ringTotalPts / MAX_CLOUD_PTS) : 1;

    let out = 0;
    let obsMin = Infinity;
    let obsMax = 0;

    for (let f = 0; f < ringSlices.length; f++) {
      const fr = ringSlices[f]!;
      const ageFade =
        ringSlices.length <= 1 ? 1.0 : 0.65 + 0.35 * ((f + 1) / ringSlices.length);
      for (let i = 0; i < fr.count && out < MAX_CLOUD_PTS; i += stride) {
        const ringIdx = (fr.start + i) % MAX_CLOUD_PTS;
        const dist = ringDist[ringIdx]!;
        if (dist < minC || dist > maxC) continue;
        if (dist < obsMin) obsMin = dist;
        if (dist > obsMax) obsMax = dist;

        const sb = ringIdx * 3;
        const db = out * 3;
        const tx = ringPos[sb]!;
        const ty = ringPos[sb + 1]!;
        const tz = ringPos[sb + 2]!;
        stageCloudPos[db] = tx;
        stageCloudPos[db + 1] = ty;
        stageCloudPos[db + 2] = tz;

        let cr = 0.2;
        let cg = 0.8;
        let cb = 1.0;
        if (mode === "rgb") {
          cr = ringRgb[sb]!;
          cg = ringRgb[sb + 1]!;
          cb = ringRgb[sb + 2]!;
        } else if (mode === "height") {
          [cr, cg, cb] = heightColorRgb(ty, -0.8, 1.4);
        } else {
          const norm = 1 - Math.max(0, Math.min(1, (dist - minC) * invSpan));
          const li = Math.round(norm * 255) * 3;
          cr = lut[li]!;
          cg = lut[li + 1]!;
          cb = lut[li + 2]!;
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
    uploadCloudFn?.(out);
    markDirtyFn?.();
  }

  function rebuildMapColors() {
    if (rawMapCount === 0) {
      mapLandmarkCount = 0;
      uploadMapFn?.(0);
      return;
    }
    const minC = Math.max(0.05, nearClipM);
    const maxC = Math.max(minC + 0.1, farClipM);
    const invSpan = 1 / (maxC - minC);
    const lut = getColormapFloatLut(overlayColormap);
    let out = 0;
    for (let i = 0; i < rawMapCount && out < MAX_MAP_PTS; i++) {
      const sb = i * 3;
      const tx = rawMapCoords[sb]!;
      const ty = rawMapCoords[sb + 1]!;
      const tz = rawMapCoords[sb + 2]!;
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
        const norm = Math.max(0, Math.min(1, (dist - minC) * invSpan));
        const li = Math.round((0.15 + (1 - norm) * 0.78) * 255) * 3;
        stageMapCol[db] = lut[li]!;
        stageMapCol[db + 1] = lut[li + 1]!;
        stageMapCol[db + 2] = lut[li + 2]!;
      }
      out++;
    }
    mapLandmarkCount = out;
    uploadMapFn?.(out);
    markDirtyFn?.();
  }

  function ingestDepthSample(raw: unknown) {
    if (paused || !raw || typeof raw !== "object") return;
    const d = raw as Record<string, unknown>;
    hasDepthStream = true;
    if (typeof d.camera === "string" && d.camera.trim()) {
      depthSourceCamera = d.camera.trim();
    }

    const now = performance.now();
    rxTimestamps.push(now);
    while (rxTimestamps.length > 2 && now - rxTimestamps[0]! > 1200) rxTimestamps.shift();
    if (rxTimestamps.length >= 2) {
      const dt = (rxTimestamps[rxTimestamps.length - 1]! - rxTimestamps[0]!) / 1000;
      cloudFps = dt > 0.05 ? Math.round(((rxTimestamps.length - 1) / dt) * 10) / 10 : cloudFps;
    }

    const minM = typeof d.min_m === "number" && Number.isFinite(d.min_m) ? d.min_m : 0.2;
    const maxM = typeof d.max_m === "number" && Number.isFinite(d.max_m) && d.max_m > minM ? d.max_m : 6.0;

    // 1. Decode inverse-depth u8 grid (`grid_b64`, `grid_w`, `grid_h`, e.g. 200×150 = 30,000 px) once into
    //    reusable scratch buffer (zero per-frame allocations) for BOTH 2D Depth Overlay and dense 3D Cloud.
    const gridW = typeof d.grid_w === "number" && d.grid_w > 0 ? Math.floor(d.grid_w) : 0;
    const gridH = typeof d.grid_h === "number" && d.grid_h > 0 ? Math.floor(d.grid_h) : 0;
    const gridNeed = gridW * gridH;
    let decodedGridLen = 0;
    if (typeof d.grid_b64 === "string" && d.grid_b64.length > 0 && gridNeed > 0) {
      if (scratchGridBytes.length < gridNeed) {
        scratchGridBytes = new Uint8Array(gridNeed);
      }
      decodedGridLen = decodeDepthGridB64Into(d.grid_b64, scratchGridBytes, gridNeed);
      if (decodedGridLen >= gridNeed) {
        latestGrid = { bytes: scratchGridBytes, w: gridW, h: gridH, minM, maxM };
        hasGridStream = true;
        if (active && viewMode !== "cloud") {
          renderDepthOverlayCanvas();
        } else if (active && pipCanvasEl && !depthPreviewSrc && !liveCamSrc) {
          renderDepthOverlayCanvas();
        }
      }
    }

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

    const frameKind: DepthCoordFrame =
      frameOverride === "auto" ? detectPayloadFrame(d, detectedFrame) : frameOverride;
    detectedFrame = frameKind;

    // 2. Prefer dense `grid_b64` unprojection whenever `grid_b64`, `grid_w > 0`, `grid_h > 0`, `fx > 0`, `fy > 0`
    //    are present (up to 30,000 points/frame with zero heap allocations!).
    const fx = typeof d.fx === "number" && Number.isFinite(d.fx) && d.fx > 0 ? d.fx : 0;
    const fy = typeof d.fy === "number" && Number.isFinite(d.fy) && d.fy > 0 ? d.fy : 0;
    const widthPx = typeof d.width === "number" && Number.isFinite(d.width) && d.width > 0 ? d.width : gridW;
    const heightPx = typeof d.height === "number" && Number.isFinite(d.height) && d.height > 0 ? d.height : gridH;
    const cx = typeof d.cx === "number" && Number.isFinite(d.cx) ? d.cx : widthPx * 0.5;
    const cy = typeof d.cy === "number" && Number.isFinite(d.cy) ? d.cy : heightPx * 0.5;
    const worldFromCam =
      Array.isArray(d.world_from_cam) && d.world_from_cam.length >= 12
        ? (d.world_from_cam as number[])
        : null;

    let count = 0;
    if (decodedGridLen >= gridNeed && gridNeed > 0 && fx > 0 && fy > 0) {
      count = unprojectDepthGridInto(
        {
          gridBytes: scratchGridBytes,
          gridW,
          gridH,
          width: widthPx,
          height: heightPx,
          fx,
          fy,
          cx,
          cy,
          minM,
          maxM,
          worldFromCam,
          coordFrame: frameKind,
          minClipM: minM,
          maxClipM: maxM,
          colormap: overlayColormap,
          maxPoints: MAX_FRAME_PTS,
        },
        scratchFramePos,
        scratchFrameCol,
        scratchFrameDist,
      );
    } else {
      // Fallback: sparse `points: [[x,y,z,r,g,b], ...]` when `fx/fy` or `grid_b64` are absent.
      const pts = Array.isArray(d.points) ? (d.points as unknown[]) : [];
      const maxTake = Math.min(pts.length, MAX_FRAME_PTS);
      const invSpan = 1 / Math.max(0.1, maxM - minM);
      const lut = getColormapFloatLut(overlayColormap);

      for (let i = 0; i < pts.length && count < maxTake; i++) {
        const p = pts[i];
        if (!Array.isArray(p) || p.length < 3) continue;
        const x = Number(p[0]);
        const y = Number(p[1]);
        const z = Number(p[2]);
        if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) continue;

        const tx = frameKind === "flu" ? -y : x;
        const ty = frameKind === "flu" ? z : -y;
        const tz = frameKind === "flu" ? -x : -z;
        const dist = Math.hypot(tx, ty, tz);
        if (dist < 0.02 || dist > 60) continue;

        const b = count * 3;
        scratchFramePos[b] = tx;
        scratchFramePos[b + 1] = ty;
        scratchFramePos[b + 2] = tz;
        scratchFrameDist[count] = dist;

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
            const li = Math.round((1 - Math.max(0, Math.min(1, (dist - minM) * invSpan))) * 255) * 3;
            cr = lut[li]!;
            cg = lut[li + 1]!;
            cb = lut[li + 2]!;
          }
        } else {
          const li = Math.round((1 - Math.max(0, Math.min(1, (dist - minM) * invSpan))) * 255) * 3;
          cr = lut[li]!;
          cg = lut[li + 1]!;
          cb = lut[li + 2]!;
        }
        scratchFrameCol[b] = cr;
        scratchFrameCol[b + 1] = cg;
        scratchFrameCol[b + 2] = cb;
        count++;
      }
    }

    lastFramePoints = count;
    if (count > 0) {
      if (!hasGridStream) {
        latestGrid = synthesizeGridFromPoints(scratchFramePos, scratchFrameDist, count, minM, maxM);
        if (active) renderDepthOverlayCanvas();
      }
      pushFrameToRing(count, minM, maxM);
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

    const pts = Array.isArray(m.points) ? (m.points as unknown[]) : [];
    const take = Math.min(pts.length, MAX_MAP_PTS);
    let count = 0;
    for (let i = 0; i < pts.length && count < take; i++) {
      const p = pts[i];
      if (!Array.isArray(p) || p.length < 3) continue;
      const x = Number(p[0]);
      const y = Number(p[1]);
      const z = Number(p[2]);
      if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) continue;
      const b = count * 3;
      rawMapCoords[b] = frameKind === "flu" ? -y : x;
      rawMapCoords[b + 1] = frameKind === "flu" ? z : -y;
      rawMapCoords[b + 2] = frameKind === "flu" ? -x : -z;
      count++;
    }
    rawMapCount = count;
    rebuildMapColors();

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
    uploadTrajFn?.(kfOut);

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
    ringSlices = [];
    ringWriteCursor = 0;
    ringTotalPts = 0;
    rawMapCount = 0;
    latestGrid = null;
    hasGridStream = false;
    rxTimestamps = [];
    depthPointCount = 0;
    lastFramePoints = 0;
    mapLandmarkCount = 0;
    keyframeCount = 0;
    bufferFrameCount = 0;
    cloudFps = 0;
    lastSensorPose = null;
    cursorReadout = null;
    renderDepthOverlayCanvas();
    uploadCloudFn?.(0);
    uploadMapFn?.(0);
    uploadTrajFn?.(0);
    updateSensorPoseFn?.([0, 0, 0], [0, 0, 0, 1]);
    markDirtyFn?.();
  }

  async function activatePreset(presetId: DepthPresetId) {
    if (!boardId || presetBusy) return;
    presetBusy = presetId;
    try {
      await call("board.pipeline.activate", { id: boardId, name: presetId, additive: true });
      activePreset = presetId;
      clearCloud();
      window.dispatchEvent(new CustomEvent("atlas:pipelines-changed", { detail: { boardId } }));
      showNotice("ok", `Added concurrent pipeline "${presetId}" on ${boardName} (existing pipelines kept running).`);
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

  // Re-apply color mode, colormap, clip bounds, or history depth live (even when paused!)
  $effect(() => {
    void historyFrames;
    void nearClipM;
    void farClipM;
    void colorMode;
    void overlayColormap;
    renderDepthOverlayCanvas();
    rebuildAccumulatedCloud();
    rebuildMapColors();
  });

  // Resize Three.js cleanly whenever switching view modes (overlay <-> split <-> cloud) or waking from keep-alive pause
  $effect(() => {
    const isAct = active;
    void viewMode;
    syncActiveFn?.();
    if (!isAct) return;
    requestAnimationFrame(() => {
      resizeThreeFn?.();
      renderDepthOverlayCanvas();
      markDirtyFn?.();
    });
  });

  // Trigger demand-driven 3D repaint whenever quality, point size, or layer visibility changes
  $effect(() => {
    void prefs.quality3d;
    void pointSizePx;
    void showDepthCloud;
    void showMapLandmarks;
    void showCamFrustum;
    void showTrajectory;
    markDirtyFn?.();
  });

  // Redraw 2D overlay canvas whenever colormap, blend, clip range, stereo eye crop, or camera match changes
  $effect(() => {
    if (!active) return;
    void overlayColormap;
    void overlayOpacityPct;
    void nearClipM;
    void farClipM;
    void stereoEyeMode;
    void viewMode;
    void overlayCanvasEl;
    void depthCameraMatches;
    void activeCamera;
    renderDepthOverlayCanvas();
  });

  // Subscribe to board depth, map, and detections topics
  $effect(() => {
    const bid = boardId;
    clearCloud();
    hasDepthStream = false;
    hasMapStream = false;
    slamState = null;
    depthSourceCamera = null;
    userPickedCam = false;
    if (!bid) return;

    const extractDepthRunFromList = (res: unknown) => {
      if (!res || typeof res !== "object") return;
      const obj = res as Record<string, unknown>;
      const runsList = Array.isArray(obj.active_runs)
        ? obj.active_runs
        : Array.isArray(obj.runs)
          ? obj.runs
          : obj.active && typeof obj.active === "object"
            ? [obj.active]
            : [];
      for (const item of runsList) {
        if (!item || typeof item !== "object") continue;
        const r = item as Record<string, unknown>;
        const g = typeof r.graph === "string" ? r.graph : typeof r.name === "string" ? r.name : "";
        if (/(?:depth|stereo|mapping|slam)/i.test(g)) {
          activePreset = g;
          if (typeof r.camera === "string" && r.camera.trim() && !depthSourceCamera) {
            depthSourceCamera = r.camera.trim();
          }
          break;
        }
      }
      if (typeof obj.active === "string") activePreset = obj.active;
    };

    const syncList = () => {
      void call<unknown>("board.pipeline.list", { id: bid })
        .then(extractDepthRunFromList)
        .catch(() => {});
    };
    syncList();
    const onChanged = () => syncList();
    window.addEventListener("atlas:pipelines-changed", onChanged);

    const offDepth = followBoardTopic<unknown>(bid, "depth", (sample) => {
      ingestDepthSample(sample);
    });
    const offMap = followBoardTopic<unknown>(bid, "map", (sample) => {
      ingestMapSample(sample);
    });
    const offDet = followBoardTopic<unknown>(bid, "detections", (sample) => {
      if (sample && typeof sample === "object") {
        const s = sample as Record<string, unknown>;
        if (Array.isArray(s.runs)) {
          const dr = (s.runs as Record<string, unknown>[]).find(
            (r) => typeof r?.graph === "string" && /(?:depth|stereo|mapping|slam)/i.test(r.graph),
          );
          if (dr) {
            if (typeof dr.graph === "string") activePreset = dr.graph;
            if (typeof dr.camera === "string" && dr.camera.trim()) {
              depthSourceCamera = dr.camera.trim();
            }
          }
        }
        if (s.depth && typeof s.depth === "object") ingestDepthSample(s.depth);
        if (s.map && typeof s.map === "object") ingestMapSample(s.map);
      }
    });

    return () => {
      window.removeEventListener("atlas:pipelines-changed", onChanged);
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

        const renderer = new THREE.WebGLRenderer({ antialias: prefs.quality3d !== "low", alpha: true, powerPreference: "high-performance" });
        const gl = renderer.getContext();
        const glRenderer = String(gl?.getParameter(gl.RENDERER) ?? "");
        const isSoftGl = /swiftshader|llvmpipe|software|mesa offscreen/i.test(glRenderer);
        const effQuality = isSoftGl ? "low" : prefs.quality3d;
        renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, isSoftGl ? 1 : 1.5));
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        const studio = createStudioLighting(scene, renderer, {
          scale: 4,
          groundY: -0.6,
          center: [0, -0.6, -1.5],
          quality: effQuality,
          showGround: true,
          groundSize: 12,
          gridOpacity: 0.28,
          maxPixelRatio: isSoftGl ? 1 : 1.5,
        });

        // Subtle metric distance rings on the studio floor (0.5 m, 1.0 m, 2.0 m, 3.0 m)
        const ringsGroup = new THREE.Group();
        ringsGroup.position.y = -0.595;
        for (const r of [0.5, 1.0, 2.0, 3.0]) {
          const segs = 64;
          const pts: number[] = [];
          for (let i = 0; i <= segs; i++) {
            const a = (i / segs) * Math.PI * 2;
            pts.push(Math.cos(a) * r, 0, Math.sin(a) * r);
          }
          const rg = new THREE.BufferGeometry();
          rg.setAttribute("position", new THREE.BufferAttribute(new Float32Array(pts), 3));
          const rm = new THREE.LineBasicMaterial({
            color: r === 1.0 ? 0xe5484d : 0x64748b,
            transparent: true,
            opacity: r === 1.0 ? 0.45 : 0.24,
          });
          ringsGroup.add(new THREE.Line(rg, rm));
        }
        scene.add(ringsGroup);

        const camera = new THREE.PerspectiveCamera(48, 16 / 9, 0.05, 80);
        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.dampingFactor = 0.09;
        controls.minDistance = 0.35;
        controls.maxDistance = 16;

        const applyDefaultCamera = () => {
          camera.position.set(1.25, 0.85, 1.35);
          controls.target.set(0, -0.05, -1.5);
          controls.update();
        };
        applyDefaultCamera();

        const originAxes = new THREE.AxesHelper(0.28);
        scene.add(originAxes);

        // Live sensor camera wireframe frustum (points cleanly along -Z forward)
        const sensorGroup = new THREE.Group();
        const fz = -0.42;
        const fx = 0.28;
        const fy = 0.19;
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
          new THREE.LineBasicMaterial({ color: 0xe5484d, transparent: true, opacity: 0.9 }),
        );
        const sensorAxes = new THREE.AxesHelper(0.16);
        sensorGroup.add(frustumLines, sensorAxes);
        scene.add(sensorGroup);

        // Pre-allocated 150,000-point Depth Cloud GPU buffer (directly backed by stageCloudPos/Col, zero per-frame allocs!)
        const cloudGeo = new THREE.BufferGeometry();
        const cloudPosAttr = new THREE.BufferAttribute(stageCloudPos, 3);
        const cloudColAttr = new THREE.BufferAttribute(stageCloudCol, 3);
        cloudGeo.setAttribute("position", cloudPosAttr);
        cloudGeo.setAttribute("color", cloudColAttr);
        cloudGeo.setDrawRange(0, 0);
        const cloudMat = new THREE.PointsMaterial({
          size: 0.016,
          vertexColors: true,
          sizeAttenuation: true,
          transparent: true,
          opacity: 0.9,
        });
        const cloudObj = new THREE.Points(cloudGeo, cloudMat);
        cloudObj.frustumCulled = false;
        scene.add(cloudObj);

        // Pre-allocated SLAM Map Landmarks GPU buffer (directly backed by stageMapPos/Col)
        const mapGeo = new THREE.BufferGeometry();
        const mapPosAttr = new THREE.BufferAttribute(stageMapPos, 3);
        const mapColAttr = new THREE.BufferAttribute(stageMapCol, 3);
        mapGeo.setAttribute("position", mapPosAttr);
        mapGeo.setAttribute("color", mapColAttr);
        mapGeo.setDrawRange(0, 0);
        const mapMat = new THREE.PointsMaterial({
          size: 0.028,
          vertexColors: true,
          sizeAttenuation: true,
          transparent: true,
          opacity: 0.94,
        });
        const mapObj = new THREE.Points(mapGeo, mapMat);
        mapObj.frustumCulled = false;
        scene.add(mapObj);

        // Pre-allocated SLAM Keyframe Trajectory GPU buffer (directly backed by stageKfPos)
        const trajGeo = new THREE.BufferGeometry();
        const trajPosAttr = new THREE.BufferAttribute(stageKfPos, 3);
        trajGeo.setAttribute("position", trajPosAttr);
        trajGeo.setDrawRange(0, 0);
        const trajLine = new THREE.Line(
          trajGeo,
          new THREE.LineBasicMaterial({ color: 0x10b981, transparent: true, opacity: 0.9 }),
        );
        trajLine.frustumCulled = false;
        const kfDots = new THREE.Points(
          trajGeo,
          new THREE.PointsMaterial({ color: 0x38bdf8, size: 0.05, sizeAttenuation: true }),
        );
        kfDots.frustumCulled = false;
        scene.add(trajLine, kfDots);

        // Interactive 3D Measurement overlay for Depth Cloud & SLAM landmarks
        const measureOverlay = new MeasureOverlay3D(THREE, { scale: 0.62 });
        scene.add(measureOverlay.group);
        syncMeasureLockedFn = () => {
          measureOverlay.syncLocked(measurements);
          invalidate();
        };

        const raycaster = new THREE.Raycaster();
        const pointerNdc = new THREE.Vector2();
        const tmpWorld = new THREE.Vector3();
        const tmpProj = new THREE.Vector3();
        const tmpFloor = new THREE.Vector3();
        let downX = 0;
        let downY = 0;

        const pickDepthAnchor = (clientX: number, clientY: number): MeasureAnchor | null => {
          const rect = renderer.domElement.getBoundingClientRect();
          if (rect.width <= 0 || rect.height <= 0) return null;
          const sx = clientX - rect.left;
          const sy = clientY - rect.top;
          pointerNdc.x = (sx / rect.width) * 2 - 1;
          pointerNdc.y = -(sy / rect.height) * 2 + 1;
          raycaster.setFromCamera(pointerNdc, camera);

          // Priority 1: Snap to Camera Optical Origin / live sensor pose (<= 22 px)
          tmpWorld.copy(sensorGroup.position);
          tmpProj.copy(tmpWorld).project(camera);
          if (tmpProj.z >= -1 && tmpProj.z <= 1) {
            const ox = (tmpProj.x * 0.5 + 0.5) * rect.width;
            const oy = (-tmpProj.y * 0.5 + 0.5) * rect.height;
            if (Math.hypot(ox - sx, oy - sy) <= 22) {
              return { x: tmpWorld.x, y: tmpWorld.y, z: tmpWorld.z, label: "Camera Origin", kind: "origin" };
            }
          }

          // Priority 2: Nearest 3D depth point or SLAM landmark to the cursor ray
          const ro = raycaster.ray.origin;
          const rd = raycaster.ray.direction;
          let bestDistSq = Infinity;
          let bestPt: MeasureAnchor | null = null;
          const scanBuffer = (buf: Float32Array, count: number, label: string, maxRayDist: number) => {
            if (count <= 0) return;
            const step = count > 24000 ? Math.ceil(count / 24000) : 1;
            const threshSq = maxRayDist * maxRayDist;
            for (let i = 0; i < count; i += step) {
              const b = i * 3;
              const px = buf[b]!;
              const py = buf[b + 1]!;
              const pz = buf[b + 2]!;
              const vx = px - ro.x;
              const vy = py - ro.y;
              const vz = pz - ro.z;
              const t = vx * rd.x + vy * rd.y + vz * rd.z;
              if (t <= 0.05) continue;
              const cx = ro.x + rd.x * t - px;
              const cy = ro.y + rd.y * t - py;
              const cz = ro.z + rd.z * t - pz;
              const perpSq = cx * cx + cy * cy + cz * cz;
              const tolSq = threshSq * Math.max(0.5, t * 0.55);
              if (perpSq < tolSq && t * t < bestDistSq) {
                bestDistSq = t * t;
                bestPt = { x: px, y: py, z: pz, label, kind: "cloud" };
              }
            }
          };
          if (showDepthCloud && gpuCloudCount > 0) scanBuffer(stageCloudPos, gpuCloudCount, "Depth Pt", 0.09);
          if (showMapLandmarks && gpuMapCount > 0) scanBuffer(stageMapPos, gpuMapCount, "Landmark", 0.11);
          if (bestPt) return bestPt;

          // Priority 3: Studio floor plane y = -0.6
          if (Math.abs(rd.y) > 1e-4) {
            const tHit = (-0.6 - ro.y) / rd.y;
            if (tHit > 0.05 && tHit < 30) {
              tmpFloor.copy(ro).addScaledVector(rd, tHit);
              return { x: tmpFloor.x, y: -0.6, z: tmpFloor.z, label: "Floor", kind: "floor" };
            }
          }
          return null;
        };

        const onDomDown = (ev: PointerEvent) => {
          downX = ev.clientX;
          downY = ev.clientY;
        };
        const onDomMove = (ev: PointerEvent) => {
          if (!measureMode || viewMode === "overlay" || ev.buttons !== 0) return;
          measureHover = pickDepthAnchor(ev.clientX, ev.clientY);
          invalidate();
        };
        const onDomLeave = () => {
          if (measureHover) {
            measureHover = null;
            invalidate();
          }
        };
        const onDomUp = (ev: PointerEvent) => {
          if (!measureMode || viewMode === "overlay" || ev.button !== 0) return;
          if (Math.hypot(ev.clientX - downX, ev.clientY - downY) > 5) return;
          const anchor = pickDepthAnchor(ev.clientX, ev.clientY);
          if (!anchor) return;
          if (!measurePendingA) {
            measurePendingA = anchor;
          } else {
            const entry = computeMeasurement(nextMeasureId++, measurePendingA, anchor, "optical");
            measurements = [...measurements, entry];
            measurePendingA = null;
            measureOverlay.syncLocked(measurements);
          }
          invalidate();
        };
        renderer.domElement.addEventListener("pointerdown", onDomDown);
        renderer.domElement.addEventListener("pointermove", onDomMove);
        renderer.domElement.addEventListener("pointerleave", onDomLeave);
        renderer.domElement.addEventListener("pointerup", onDomUp);

        const onKeyDown = (ev: KeyboardEvent) => {
          if (!active || viewMode === "overlay") return;
          const target = ev.target as HTMLElement | null;
          if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT")) return;
          if (ev.metaKey || ev.ctrlKey || ev.altKey) return;
          if (ev.key === "m" || ev.key === "M") {
            ev.preventDefault();
            toggleMeasureMode();
          } else if (ev.key === "Escape" && (measurePendingA || measureMode)) {
            ev.preventDefault();
            if (measurePendingA) measurePendingA = null;
            else {
              measureMode = false;
              measureHover = null;
            }
            invalidate();
          }
        };
        window.addEventListener("keydown", onKeyDown);

        let gpuCloudCount = 0;
        let gpuMapCount = 0;
        let gpuTrajCount = 0;
        let dirty = true;
        let isOrbiting = false;
        let dampingActive = false;
        let inView = true;
        let raf = 0;
        let lastPtSize = -1;
        let lastQuality = prefs.quality3d;
        const prevCamPos = new THREE.Vector3();
        const prevTarget = new THREE.Vector3();

        const wantRun = () => !gone && active && inView && !document.hidden && viewMode !== "overlay";
        const schedule = () => {
          if (!raf && wantRun()) {
            raf = requestAnimationFrame(loop);
          }
        };
        const invalidate = () => {
          dirty = true;
          schedule();
        };
        markDirtyFn = invalidate;

        const syncRun = () => {
          if (wantRun()) {
            invalidate();
          } else if (raf) {
            cancelAnimationFrame(raf);
            raf = 0;
          }
        };
        syncActiveFn = syncRun;

        controls.addEventListener("start", () => {
          isOrbiting = true;
          dampingActive = true;
          invalidate();
        });
        controls.addEventListener("change", () => {
          dampingActive = true;
          invalidate();
        });
        controls.addEventListener("end", () => {
          isOrbiting = false;
          dampingActive = true;
          invalidate();
        });

        uploadCloudFn = (count) => {
          const n = Math.max(0, Math.min(MAX_CLOUD_PTS, count));
          if (n > 0) {
            cloudPosAttr.needsUpdate = true;
            cloudColAttr.needsUpdate = true;
          }
          cloudGeo.setDrawRange(0, n);
          gpuCloudCount = n;
          invalidate();
        };

        uploadMapFn = (count) => {
          const n = Math.max(0, Math.min(MAX_MAP_PTS, count));
          if (n > 0) {
            mapPosAttr.needsUpdate = true;
            mapColAttr.needsUpdate = true;
          }
          mapGeo.setDrawRange(0, n);
          gpuMapCount = n;
          invalidate();
        };

        uploadTrajFn = (count) => {
          const n = Math.max(0, Math.min(MAX_KF_PTS, count));
          if (n > 0) {
            trajPosAttr.needsUpdate = true;
          }
          trajGeo.setDrawRange(0, n);
          gpuTrajCount = n;
          invalidate();
        };

        updateSensorPoseFn = (pos, quat) => {
          sensorGroup.position.set(pos[0], pos[1], pos[2]);
          sensorGroup.quaternion.set(quat[0], quat[1], quat[2], quat[3]);
          invalidate();
        };

        resetViewFn = () => {
          applyDefaultCamera();
          dampingActive = false;
          invalidate();
        };

        if (lastSensorPose) updateSensorPoseFn(lastSensorPose.pos, lastSensorPose.quat);
        rebuildAccumulatedCloud();
        rebuildMapColors();

        const resize = () => {
          if (!hostEl) return;
          const w = hostEl.clientWidth;
          const h = hostEl.clientHeight;
          if (w <= 0 || h <= 0) return;
          renderer.setSize(w, h, false);
          camera.aspect = w / h;
          camera.updateProjectionMatrix();
          invalidate();
        };
        resizeThreeFn = resize;
        const ro = new ResizeObserver(resize);
        ro.observe(hostEl);
        resize();

        function loop() {
          raf = 0;
          if (!wantRun()) return;

          if (prefs.quality3d !== lastQuality) {
            lastQuality = prefs.quality3d;
            studio.setQuality(lastQuality);
            renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, lastQuality === "low" ? 1 : 1.5));
            dirty = true;
          }

          // Calm non-exaggerated world point size
          const worldSize = 0.0075 * pointSizePx;
          if (Math.abs(worldSize - lastPtSize) > 1e-5) {
            lastPtSize = worldSize;
            cloudMat.size = worldSize;
            mapMat.size = worldSize * 1.4;
            dirty = true;
          }

          cloudObj.visible = showDepthCloud && gpuCloudCount > 0;
          mapObj.visible = showMapLandmarks && gpuMapCount > 0;
          sensorGroup.visible = showCamFrustum;
          trajLine.visible = showTrajectory && gpuTrajCount >= 2;
          kfDots.visible = showTrajectory && gpuTrajCount > 0;

          prevCamPos.copy(camera.position);
          prevTarget.copy(controls.target);
          controls.update();
          const movedSq =
            prevCamPos.distanceToSquared(camera.position) +
            prevTarget.distanceToSquared(controls.target);
          if (!isOrbiting && movedSq < 1e-9) {
            dampingActive = false;
          } else if (movedSq >= 1e-9) {
            dampingActive = true;
          }

          if (dirty || isOrbiting || dampingActive) {
            const showMeasure = measureMode || measurements.length > 0;
            measureOverlay.group.visible = showMeasure;
            if (showMeasure) {
              measureOverlay.updateFrame(camera, measureMode, measurePendingA, measureHover);
            }
            renderer.render(scene, camera);
            if (showMeasure && hostEl) {
              projectedMeasureLabels = measureOverlay.projectLabels(
                camera,
                hostEl.clientWidth,
                hostEl.clientHeight,
                measurements,
                measureMode,
                measurePendingA,
                measureHover,
              );
            } else if (projectedMeasureLabels.length > 0) {
              projectedMeasureLabels = [];
            }
            dirty = false;
          }

          if (isOrbiting || dampingActive || dirty) {
            raf = requestAnimationFrame(loop);
          }
        }

        const io = new IntersectionObserver(([entry]) => {
          inView = entry?.isIntersecting ?? true;
          syncRun();
        });
        io.observe(hostEl);
        document.addEventListener("visibilitychange", syncRun);
        syncRun();

        teardown = () => {
          cancelAnimationFrame(raf);
          raf = 0;
          ro.disconnect();
          io.disconnect();
          document.removeEventListener("visibilitychange", syncRun);
          window.removeEventListener("keydown", onKeyDown);
          renderer.domElement.removeEventListener("pointerdown", onDomDown);
          renderer.domElement.removeEventListener("pointermove", onDomMove);
          renderer.domElement.removeEventListener("pointerleave", onDomLeave);
          renderer.domElement.removeEventListener("pointerup", onDomUp);
          syncMeasureLockedFn = null;
          measureOverlay.dispose();
          uploadCloudFn = null;
          uploadMapFn = null;
          uploadTrajFn = null;
          updateSensorPoseFn = null;
          resetViewFn = null;
          resizeThreeFn = null;
          markDirtyFn = null;
          syncActiveFn = null;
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

<section class="panel fill depth-ws" class:embedded style="min-height:0;overflow:hidden" data-workspace="depth3d" data-depth-view-active={viewMode}>
  <div class="ph depth-ph">
    {#if depthPointCount > 0 || mapLandmarkCount > 0 || hasGridStream}
      <span class="chip ok mono" data-depth-status="live">
        <span class="dot ok pulse"></span>
        {depthPointCount > 0 ? `${depthPointCount.toLocaleString()} depth` : hasGridStream ? "Depth Grid Live" : ""}{depthPointCount > 0 && mapLandmarkCount > 0 ? " · " : ""}{mapLandmarkCount > 0 ? `${mapLandmarkCount.toLocaleString()} map` : ""}
      </span>
    {:else}
      <span class="chip neu mono" data-depth-status="standby">
        <span class="dot off"></span>Standby · No depth stream
      </span>
    {/if}

    {#if slamState}
      <span class="chip {slamState === 'tracking' || slamState === 'relocalized' ? 'ok' : slamState === 'lost' ? 'err' : 'warn'} mono" data-depth-slam-state>
        SLAM: {slamState}
      </span>
    {/if}

    <!-- Primary View Mode Switcher: Depth Overlay (DEFAULT) | Split View | 3D Point Cloud -->
    <div class="seg" role="radiogroup" aria-label="Depth view mode" data-depth-view-mode>
      <button type="button" class:on={viewMode === "overlay"} data-depth-view="overlay" onclick={() => (viewMode = "overlay")}>
        Depth Overlay
      </button>
      <button type="button" class:on={viewMode === "split"} data-depth-view="split" onclick={() => (viewMode = "split")}>
        Split View
      </button>
      <button type="button" class:on={viewMode === "cloud"} data-depth-view="cloud" onclick={() => (viewMode = "cloud")}>
        3D Point Cloud
      </button>
    </div>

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
      title="Pause or resume incoming depth frames"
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

    <button
      type="button"
      class="btn sm {measureMode ? 'pri' : 'quiet'}"
      data-depth-measure-toggle
      aria-pressed={measureMode}
      title="3D Tape Measure (M) — Measure between depth cloud points or Camera Origin (Esc to exit)"
      onclick={toggleMeasureMode}
    >
      <Icon name="ruler" />Measure{#if measurements.length > 0}<span class="mono m-cnt">{measurements.length}</span>{/if}
    </button>

    <button type="button" class="btn sm pri" data-depth-export-ply title="Download reconstructed 3D point cloud as ASCII .PLY" onclick={exportPly}>
      <Icon name="download" />Export .ply
    </button>

    {#if !embedded}
      <PrefsControls showQuality={true} compact={true} />
    {/if}
  </div>

  {#if !embedded}
    <ActivePipelinesBar {boardId} currentTab="depth3d" {onNavigate} />
  {/if}

  {#if notice}
    <Notice tone={notice.tone} text={notice.text} style="margin:6px 10px 0" ondismiss={() => (notice = null)} />
  {/if}

  <div class="depth-split">
    <div class="depth-stage" class:is-split={viewMode === "split"} data-depth-stage>
      <!-- 2D Live Camera (with automatic SBS stereo single-eye crop) + Smooth Colorized Depth Heatmap -->
      {#if viewMode === "overlay" || viewMode === "split"}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="overlay-pane"
          bind:this={overlayStageEl}
          data-depth-overlay-pane
          data-sbs-detected={stereoCrop.isSbs ? "1" : "0"}
          data-stereo-eye={stereoCrop.eye}
          onmousemove={updateCursorDepth}
          onmouseleave={() => (cursorReadout = null)}
        >
          {#if liveCamSrc || depthPreviewSrc}
            <!-- Hidden source image decoded for pixel-exact SBS stereo cropping onto the unified canvas -->
            <img
              class="overlay-src-hidden"
              src={liveCamSrc ?? depthPreviewSrc ?? ""}
              alt=""
              crossorigin="anonymous"
              bind:this={overlayImgEl}
              onload={onOverlayImgLoad}
            />
          {:else if !hasGridStream && depthPointCount === 0}
            <div class="overlay-empty">
              <div class="standby-row">
                <span class="dot off"></span>
                <b>Depth Overlay Ready</b>
              </div>
              <div class="faint" style="font-size:12px;max-width:340px;text-align:center">
                Activate <span class="mono">Stereo Depth</span> or <span class="mono">Mono Depth</span> above on {boardName} to mesh a live semi-transparent metric depth heatmap over the camera feed (runs alongside any active AprilTag or AI pipeline).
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

          <canvas
            class="overlay-heat"
            width="640"
            height="400"
            bind:this={overlayCanvasEl}
            data-depth-overlay-canvas
          ></canvas>

          {#if cursorReadout}
            <div
              class="cursor-crosshair mono"
              style="left:{cursorReadout.xPct}%;top:{cursorReadout.yPct}%"
              data-depth-cursor-readout
            >
              <span class="cross-ring"></span>
              <span class="cross-pill">
                {cursorReadout.distM !== null ? `${cursorReadout.distM.toFixed(2)} m` : "—"}
              </span>
            </div>
          {/if}

          <!-- Depth Overlay Top HUD -->
          <div class="depth-hud mono">
            <div class="hud-line">
              <b>{boardName}</b> · DEPTH OVERLAY · {overlayColormap.toUpperCase()} ({overlayOpacityPct}%)
              {#if stereoCrop.eye !== "full"}
                <span class="sbs-pill" data-sbs-badge>
                  {stereoCrop.isSbs ? "SBS " : ""}{stereoCrop.eye === "left" ? "Left Eye" : "Right Eye"}
                </span>
                <button type="button" class="sbs-swap-btn" data-depth-swap-eye onclick={swapStereoEye}>
                  Swap
                </button>
              {/if}
              {#if liveCamFps > 0}<span class="faint"> · {liveCamFps} fps</span>{/if}
            </div>
            <div class="faint">
              Hover image to probe metric distance · Range {nearClipM.toFixed(2)}–{farClipM.toFixed(2)} m
            </div>
          </div>

          {#if !depthCameraMatches && depthSourceCamera && (hasDepthStream || hasGridStream)}
            <div class="depth-mismatch-banner mono" data-depth-cam-mismatch>
              <span class="dot warn"></span>
              <span>
                Stereo Depth is running on <b>{depthCameraTarget?.name ?? depthSourceCamera}</b>
              </span>
              {#if depthCameraTarget}
                <button
                  type="button"
                  class="btn sm pri"
                  data-depth-switch-cam
                  onclick={switchToDepthCamera}
                >
                  Switch to Depth Camera
                </button>
              {/if}
            </div>
          {/if}

          <!-- Min / Max Depth Color Legend Bar -->
          <div class="depth-legend mono" data-depth-legend>
            <span>{nearClipM.toFixed(2)} m</span>
            <div class="legend-grad" style="background:{legendGradient}"></div>
            <span>{farClipM.toFixed(2)} m</span>
          </div>
        </div>
      {/if}

      <!-- Calm 3D Point Cloud & SLAM Reconstruction Viewport (kept mounted for instant mode toggles) -->
      <div class="cloud-pane" class:hidden-pane={viewMode === "overlay"} data-depth-cloud-pane>
        {#if webglFailed}
          <div class="empty-box" style="margin:auto">
            <div>WebGL unavailable in this renderer. Depth points: {depthPointCount.toLocaleString()}, Map landmarks: {mapLandmarkCount.toLocaleString()}.</div>
          </div>
        {:else}
          <div class="three-host" class:measure-cursor={measureMode} bind:this={hostEl}></div>

          {#if projectedMeasureLabels.length > 0}
            <div class="measure-labels" aria-hidden="true">
              {#each projectedMeasureLabels as lbl (lbl.id)}
                {#if lbl.kind === "hover"}
                  <div
                    class="m-hover-chip mono"
                    style="left:{lbl.xPx.toFixed(1)}px;top:{lbl.yPx.toFixed(1)}px"
                    data-measure-hover
                  >
                    <span class="m-dot" style="background:{snapColorCss(lbl.snapKind ?? 'cloud')}"></span>
                    {lbl.text}
                  </div>
                {:else}
                  <div
                    class="m-pill mono"
                    class:is-preview={lbl.kind === "preview"}
                    style="left:{lbl.xPx.toFixed(1)}px;top:{lbl.yPx.toFixed(1)}px"
                    data-measure-label={lbl.kind}
                  >
                    <span class="m-pill-val">{lbl.text}</span>
                    {#if lbl.sub}
                      <span class="m-pill-sub">{lbl.sub}</span>
                    {/if}
                  </div>
                {/if}
              {/each}
            </div>
          {/if}

          {#if measureMode || measurements.length > 0}
            <div class="measure-drawer mono" data-depth-measure-drawer>
              <div class="md-head">
                <Icon name="ruler" />
                <b>3D MEASURE</b>
                <span class="md-hint">
                  {#if measureMode}
                    {measurePendingA ? `From ${measurePendingA.label} → click Point B` : "Click Depth Pt, Camera Origin or Floor"}
                  {:else}
                    {measurements.length} ruler{measurements.length === 1 ? "" : "s"}
                  {/if}
                </span>
                <span class="sp"></span>
                {#if measurements.length > 0}
                  <button type="button" class="md-act" data-depth-measure-clear onclick={clearMeasurements}>Clear</button>
                {/if}
                {#if measureMode}
                  <button type="button" class="md-act" onclick={toggleMeasureMode} title="Exit Measure mode (Esc)">Done</button>
                {/if}
              </div>
              {#if measurements.length > 0}
                <div class="md-list">
                  {#each measurements as entry (entry.id)}
                    <div class="md-row" data-measure-entry>
                      <div class="md-main">
                        <span class="md-route">
                          <span class="m-dot" style="background:{snapColorCss(entry.a.kind)}"></span>
                          {entry.a.label}
                          <span class="faint">→</span>
                          <span class="m-dot" style="background:{snapColorCss(entry.b.kind)}"></span>
                          {entry.b.label}
                        </span>
                        <span class="md-total">{formatMeters(entry.dist3d)} <span class="faint">({formatInches(entry.dist3d)})</span></span>
                      </div>
                      <div class="md-deltas faint">
                        <span>2D {formatMeters(entry.dist2d)}</span>
                        <span>ΔX {formatSignedMeters(entry.dx)}</span>
                        <span>ΔY {formatSignedMeters(entry.dy)}</span>
                        <span>ΔZ {formatSignedMeters(entry.dz)}</span>
                      </div>
                      <button
                        type="button"
                        class="md-del"
                        title="Remove measurement"
                        aria-label="Remove measurement"
                        onclick={() => deleteMeasurement(entry.id)}
                      >×</button>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          {/if}

          {#if depthPointCount === 0 && mapLandmarkCount === 0 && viewMode === "cloud"}
            <div class="depth-standby" data-depth-standby>
              <div class="standby-row">
                <span class="dot off"></span>
                <b>3D Point Cloud Standby</b>
              </div>
              <div class="faint">
                Select a stereo or monocular preset above on {boardName} to stream live 3D points and SLAM landmarks. Distance rings mark 0.5 m, 1 m, 2 m, and 3 m.
              </div>
            </div>
          {/if}

          <div class="depth-hud mono" data-depth-hud>
            <div>
              <b>{boardName}</b> · 3D CLOUD · Frame: <b>{detectedFrame.toUpperCase()}</b>{paused ? " · PAUSED" : ""}
            </div>
            <div class="faint">
              Depth: {depthPointCount.toLocaleString()} pts ({bufferFrameCount}f) · Landmarks: {mapLandmarkCount.toLocaleString()} · Rings: 0.5 / 1 / 2 / 3 m
            </div>
          </div>

          {#if viewMode === "cloud" && showCameraPip && (depthPreviewSrc || liveCamSrc || hasGridStream)}
            <div class="depth-pip" data-depth-pip>
              <div class="pip-hdr mono">
                <span class="dot ok"></span>
                <span class="ell">{depthPreviewSrc || (!liveCamSrc && hasGridStream) ? "Depth Map 2D" : activeCamera?.name || "Camera Feed"}</span>
                {#if liveCamFps > 0 && !depthPreviewSrc && liveCamSrc}
                  <span class="faint">{liveCamFps} fps</span>
                {/if}
                <button type="button" class="pip-close" aria-label="Hide 2D preview" onclick={() => (showCameraPip = false)}>×</button>
              </div>
              {#if depthPreviewSrc || liveCamSrc}
                <img src={depthPreviewSrc ?? liveCamSrc ?? ""} alt="Live 2D camera / depth preview" />
              {:else}
                <canvas bind:this={pipCanvasEl} class="pip-canvas" width="320" height="200"></canvas>
              {/if}
            </div>
          {/if}
        {/if}
      </div>
    </div>

    <aside class="depth-dock" data-depth-inspector>
      <div class="dd-sec">
        <div class="dd-head">
          <b>Depth &amp; Overlay Controls</b>
          <span class="sp"></span>
          <span class="chip neu mono">{prefs.quality3d}</span>
        </div>

        {#if realCameras.length > 0}
          <label class="dd-field">
            <span>Camera Stream</span>
            <select
              class="sel mono"
              data-depth-cam
              value={activeCamera?.id ?? ""}
              onchange={(e) => {
                selectedCamId = (e.currentTarget as HTMLSelectElement).value;
                userPickedCam = true;
              }}
            >
              {#each realCameras as c (c.id)}
                <option value={c.id}>{c.name || c.id}</option>
              {/each}
            </select>
          </label>
        {/if}

        <label class="dd-field">
          <div class="dd-row">
            <span>Overlay Blend</span>
            <span class="mono">{overlayOpacityPct}%</span>
          </div>
          <input type="range" min="0" max="100" step="5" data-depth-opacity bind:value={overlayOpacityPct} />
        </label>

        <div class="dd-field">
          <div class="dd-row">
            <span>Depth Colormap</span>
            <span class="mono">{overlayColormap}</span>
          </div>
          <div class="seg" role="radiogroup" aria-label="Depth colormap" data-depth-colormap>
            <button type="button" class:on={overlayColormap === "turbo"} onclick={() => (overlayColormap = "turbo")}>Turbo</button>
            <button type="button" class:on={overlayColormap === "inferno"} onclick={() => (overlayColormap = "inferno")}>Inferno</button>
            <button type="button" class:on={overlayColormap === "magma"} onclick={() => (overlayColormap = "magma")}>Magma</button>
            <button type="button" class:on={overlayColormap === "grayscale"} onclick={() => (overlayColormap = "grayscale")}>Gray</button>
          </div>
        </div>

        <div class="dd-field">
          <div class="dd-row">
            <span>Stereo Eye Crop</span>
            <span class="mono">{stereoCrop.isSbs ? `SBS (${stereoCrop.eye})` : stereoEyeMode}</span>
          </div>
          <div class="seg" role="radiogroup" aria-label="Stereo eye crop" data-depth-stereo-eye>
            <button type="button" class:on={stereoEyeMode === "auto"} onclick={() => (stereoEyeMode = "auto")}>Auto</button>
            <button type="button" class:on={stereoEyeMode === "left"} onclick={() => (stereoEyeMode = "left")}>Left</button>
            <button type="button" class:on={stereoEyeMode === "right"} onclick={() => (stereoEyeMode = "right")}>Right</button>
            <button type="button" class:on={stereoEyeMode === "full"} onclick={() => (stereoEyeMode = "full")}>Full</button>
          </div>
        </div>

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
      </div>

      <div class="dd-sec">
        <div class="dd-head"><b>3D Cloud Settings</b></div>

        <div class="dd-field">
          <div class="dd-row">
            <span>Accumulation Buffer</span>
            <span class="mono">{historyFrames === 1 ? "Live (1f)" : `${historyFrames} frames`}</span>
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
            <span>3D Color Source</span>
            <span class="mono">{colorMode}</span>
          </div>
          <div class="seg" role="radiogroup" aria-label="Point cloud color mode" data-depth-color-mode>
            <button type="button" class:on={colorMode === "turbo"} onclick={() => (colorMode = "turbo")}>Depth</button>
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
  .depth-ws.embedded {
    border: 0;
    border-radius: 0;
    box-shadow: none;
    background: transparent;
    container-type: inline-size;
  }
  .depth-ws.embedded .depth-ph {
    min-height: 34px;
    padding: 4px 10px;
  }
  .depth-ws.embedded .depth-split {
    grid-template-columns: minmax(0, 1fr) 236px;
  }
  @container (max-width: 680px) {
    .depth-ws.embedded .depth-split {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(0, 1fr) auto;
    }
    .depth-ws.embedded .depth-dock {
      max-height: 170px;
      border-left: 0;
      border-top: 1px solid var(--border);
    }
  }
  .depth-ph {
    height: auto;
    min-height: 38px;
    padding: 5px 12px;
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
    display: flex;
    overflow: hidden;
    background: var(--bg-canvas, var(--bg));
  }
  .depth-stage.is-split {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 1px;
    background: var(--border);
  }
  .overlay-pane {
    position: relative;
    flex: 1 1 0;
    min-width: 0;
    min-height: 0;
    background: #0b0e14;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: crosshair;
  }
  .depth-mismatch-banner {
    position: absolute;
    left: 50%;
    bottom: 44px;
    transform: translateX(-50%);
    z-index: 6;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    border-radius: var(--r);
    background: rgba(11, 14, 20, 0.92);
    border: 1px solid rgba(245, 158, 11, 0.55);
    color: #f8fafc;
    font-size: 11px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
    max-width: calc(100% - 24px);
    flex-wrap: wrap;
    justify-content: center;
  }
  .overlay-src-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }
  .hud-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    pointer-events: auto;
  }
  .sbs-pill {
    padding: 0 5px;
    border-radius: 4px;
    background: rgba(56, 189, 248, 0.22);
    border: 1px solid rgba(56, 189, 248, 0.55);
    color: #bae6fd;
    font-size: 9.5px;
    font-weight: 700;
  }
  .sbs-swap-btn {
    padding: 0 6px;
    height: 17px;
    border-radius: 4px;
    border: 1px solid var(--border-strong);
    background: var(--bg-elev);
    color: var(--fg);
    font: inherit;
    font-size: 9.5px;
    cursor: pointer;
  }
  .sbs-swap-btn:hover {
    border-color: var(--accent);
    color: var(--accent-text);
  }
  .overlay-heat {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    pointer-events: none;
    z-index: 2;
    mix-blend-mode: normal;
  }
  .overlay-empty {
    position: relative;
    z-index: 3;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 18px 20px;
    border-radius: var(--r-md);
    border: 1px solid var(--border-strong);
    background: var(--bg-elev);
  }
  .cursor-crosshair {
    position: absolute;
    transform: translate(-50%, -50%);
    pointer-events: none;
    z-index: 5;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .cross-ring {
    width: 14px;
    height: 14px;
    border-radius: 99px;
    border: 2px solid #fff;
    box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.75);
  }
  .cross-pill {
    padding: 2px 6px;
    border-radius: var(--r-sm);
    background: rgba(12, 14, 19, 0.88);
    color: #fff;
    border: 1px solid rgba(255, 255, 255, 0.25);
    font-size: 11px;
    font-weight: 700;
    white-space: nowrap;
  }
  .depth-legend {
    position: absolute;
    right: 10px;
    bottom: 10px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 9px;
    border-radius: var(--r-sm);
    background: rgba(11, 14, 20, 0.84);
    color: #f1f5f9;
    border: 1px solid rgba(255, 255, 255, 0.16);
    backdrop-filter: blur(8px);
    font-size: 10.5px;
    z-index: 4;
    pointer-events: none;
  }
  .overlay-pane .depth-hud {
    background: rgba(11, 14, 20, 0.84);
    color: #f1f5f9;
    border: 1px solid rgba(255, 255, 255, 0.16);
    padding: 5px 9px;
    border-radius: var(--r-sm);
    backdrop-filter: blur(8px);
  }
  .overlay-pane .depth-hud .faint {
    color: #cbd5e1;
  }
  .legend-grad {
    width: 112px;
    height: 8px;
    border-radius: 99px;
    border: 1px solid var(--border);
  }
  .cloud-pane {
    position: relative;
    flex: 1 1 0;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    background: var(--bg-canvas, var(--bg));
  }
  .cloud-pane.hidden-pane {
    display: none;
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
    max-width: 400px;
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
    z-index: 4;
    max-width: calc(100% - 20px);
  }
  .depth-pip {
    position: absolute;
    left: 10px;
    bottom: 10px;
    width: 240px;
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
  .depth-pip img,
  .depth-pip .pip-canvas {
    display: block;
    width: 100%;
    aspect-ratio: 16 / 10;
    object-fit: cover;
    background: #0b0e14;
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
  .m-cnt {
    font-size: 10px;
    padding: 0 4px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.16);
    margin-left: 2px;
  }
  .three-host.measure-cursor {
    cursor: crosshair;
  }
  .measure-labels {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
    z-index: 4;
  }
  .m-pill {
    position: absolute;
    transform: translate(-50%, -50%);
    padding: 3px 8px;
    border-radius: 6px;
    background: rgba(9, 13, 20, 0.92);
    border: 1px solid rgba(56, 189, 248, 0.78);
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.48);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1px;
    white-space: nowrap;
  }
  .m-pill.is-preview {
    border-color: rgba(251, 191, 36, 0.88);
  }
  .m-pill-val {
    font-size: 11px;
    font-weight: 700;
    color: #f8fafc;
    line-height: 1.2;
  }
  .m-pill-sub {
    font-size: 9.5px;
    color: #94a3b8;
    line-height: 1.15;
  }
  .m-hover-chip {
    position: absolute;
    transform: translate(-50%, -100%);
    padding: 2px 7px;
    border-radius: 4px;
    background: rgba(9, 13, 20, 0.9);
    border: 1px solid rgba(148, 163, 184, 0.42);
    color: #e2e8f0;
    font-size: 10px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }
  .m-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    flex-shrink: 0;
    display: inline-block;
  }
  .measure-drawer {
    position: absolute;
    left: 10px;
    bottom: 44px;
    z-index: 6;
    min-width: 270px;
    max-width: min(390px, calc(100% - 20px));
    padding: 7px 9px;
    border-radius: var(--r);
    border: 1px solid rgba(56, 189, 248, 0.45);
    background: var(--glass-strong);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.4);
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 10.5px;
  }
  .md-head {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--fg);
  }
  .md-hint {
    color: var(--fg-muted);
    font-size: 10px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .md-act {
    border: 1px solid var(--border);
    background: var(--bg-soft);
    color: var(--fg);
    border-radius: 4px;
    padding: 1px 6px;
    font-size: 10px;
    cursor: pointer;
  }
  .md-act:hover {
    border-color: var(--accent);
    color: var(--accent-text);
  }
  .md-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 140px;
    overflow-y: auto;
  }
  .md-row {
    position: relative;
    padding: 5px 24px 5px 7px;
    border-radius: 4px;
    background: rgba(15, 23, 42, 0.55);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .md-main {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .md-route {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-weight: 600;
    color: var(--fg);
  }
  .md-total {
    font-weight: 700;
    color: #38bdf8;
    white-space: nowrap;
  }
  .md-deltas {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    font-size: 9.5px;
  }
  .md-del {
    position: absolute;
    right: 4px;
    top: 4px;
    width: 18px;
    height: 18px;
    border: none;
    background: transparent;
    color: var(--fg-muted);
    font-size: 13px;
    line-height: 1;
    cursor: pointer;
    border-radius: 3px;
  }
  .md-del:hover {
    background: rgba(244, 63, 94, 0.2);
    color: #fb7185;
  }
</style>
