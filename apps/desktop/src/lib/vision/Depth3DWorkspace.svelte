<script lang="ts">
  // Dedicated Depth & 3D Map Studio (`Depth3DWorkspace.svelte`):
  // - Three clear view modes:
  //   1. `Depth Overlay` (DEFAULT): live colored camera video with a smooth, bilinearly-upsampled
  //      semi-transparent colorized depth heatmap meshed over pixels (`depth.grid_b64` u16 millimetre
  //      grid with automatic fallback splatting `depth.points`), opacity slider (default 55%),
  //      Colormap selector (Turbo / Inferno / Magma / Grayscale), live cursor metric distance crosshair,
  //      and min/max gradient legend bar.
  //   2. `Split View`: side-by-side Depth Overlay + Calm 3D Point Cloud.
  //   3. `3D Point Cloud`: calm non-exaggerated scaling (2.0 px default), soft 95th-percentile outlier
  //      clamping, subtle floor grid + metric distance rings (0.5 m, 1 m, 2 m, 3 m), sensor frustum,
  //      multi-frame accumulation ring buffer (Live / 10f / 25f / 60f), SLAM landmarks/keyframes, & .PLY export.
  import { watchGlContext } from "./glContext";
  import { onMount } from "svelte";
  import { loadThree, loadOrbitControls, loadStudioScene } from "../3d/load";
  import { call } from "../api/client";
  import { BoardMesh, meshSummaryOf, type MeshSummary } from "./boardMesh";
  import { followBoardTopic } from "../api/live";
  import type { BoardCamera } from "../board/types";
  import { cameraTitle } from "../board/types";
  import { prefs } from "../stores/prefs.svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import PrefsControls from "../ui/PrefsControls.svelte";
  import ActivePipelinesBar, { type ResultTab } from "./ActivePipelinesBar.svelte";
  import {
    ProgressiveMeshAccumulator,
    VoxelMapAccumulator,
    exportMeshObj,
    srgbToLinear,
  } from "./meshRecon";
  import {
    MeasureOverlay3D,
    computeMeasurement,
    formatInches,
    formatMeters,
    formatSignedMeters,
    snapColorCss,
    snapGlyph,
    type MeasureAnchor,
    type MeasureEntry,
    type ProjectedLabel,
  } from "../3d/measure3d";
  import {
    cameraMatchesTarget,
    filterLiveCameras,
    filterRealCameras,
    findMatchingCamera,
    isReplayCamera,
    isStereoCameraCandidate,
    resolveMjpegUrl,
    startCameraStream,
  } from "./cameraStream";
  import { extractQuat, extractVec3 } from "./localizationMath";
  import {
    buildColormapLut,
    colorizeDepthGridInto,
    colorizeRelativeGridInto,
    DEPTH_SOURCE_LABEL,
    depthKindOf,
    depthRateOf,
    depthSourceOf,
    type DepthKind,
    type DepthSource,
    colormapCssGradient,
    depthClip,
    depthLutOffset,
    computeSoftDepthCap,
    computeStereoEyeCrop,
    decodeDepthGridB64Into,
    fluQuatToDepthThree,
    fluToDepthThree,
    getColormapFloatLut,
    heightColorRgb,
    DEPTH_MAX_M,
    depthMmToMeters,
    opticalQuatToThree,
    opticalToThree,
    reportedPayloadFrame,
    serializePointCloudPly,
    unprojectDepthGridInto,
    type ColorMode,
    type DepthColormap,
    type DepthCoordFrame,
    type StereoEyeMode,
    isMapDelta,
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
    // Depth is computed on the camera's picture as it comes (HeliOS): accurate near the centre on a wide lens; the picture is not rectified yet.
    { id: "stereo-depth-live", label: "Stereo Depth", hint: "Depth from a stereo pair: accurate near the centre on a wide lens; the picture is not rectified yet." },
    { id: "stereo-mapping-3d-live", label: "Stereo 3D Map", hint: "Features and stereo depth, no tags or field layout, so the map is in the camera's starting frame. Depth is accurate near the centre on a wide lens; the picture is not rectified yet." },
    { id: "mono-depth-live", label: "Mono Depth", hint: "Features from one camera, no tags or field layout, so the map is in the camera's starting frame. Depth is accurate near the centre on a wide lens; the picture is not rectified yet." },
    { id: "mapping-3d-live", label: "3D Mapping", hint: "The field-frame map: tags and the field layout place it on the field." },
  ];

  const MAX_CLOUD_PTS = 150_000;
  const MAX_FRAME_PTS = 32_768;
  const MAX_MAP_PTS = 65_536;
  const MAX_KF_PTS = 2048;

  type IntrinsicsPx = { fx: number; fy: number; cx: number; cy: number; width: number; height: number };
  const numOrNull = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);

  // View & Controls state
  let viewMode = $state<DepthViewMode>("overlay");
  let activePreset = $state<string | null>(null);
  let presetBusy = $state<string | null>(null);
  let selectedCamId = $state<string>("");
  let userPickedCam = $state(false);
  let depthSourceCamera = $state<string | null>(null);
  /** Where the depth's lens numbers came from (the sample's `intrinsics`, HeliOS 32724b82): "calibration" (the
   *  stream's saved calibration), "default" (an uncalibrated nominal lens), "graph" (set by the user's graph); null
   *  when the board does not say. */
  let depthLens = $state<string | null>(null);
  const LENS_WORDS: Record<string, string> = {
    default: "Not calibrated: placed with a default lens",
    graph: "Lens numbers set by the graph",
  };
  let historyFrames = $state<1 | 10 | 25 | 60>(10);
  let pointSizePx = $state(2.0);
  let nearClipM = $state(0.2);
  let farClipM = $state(6.0);
  // The clip opens on the depths the first grid holds (its 1st to 99th percentile), until the user moves a slider.
  let clipFromData = true;
  let clipTaken = false;
  const NEAR_MAX_M = 3;
  const FAR_MIN_M = 0.5;
  // The Far Depth Clip slider is logarithmic over 0.5 m to the deepest a cell can say (65.5 m): fine near, coarse far.
  const FAR_STEPS = 1000;
  const farFromStep = (s: number) => FAR_MIN_M * Math.pow(DEPTH_MAX_M / FAR_MIN_M, s / FAR_STEPS);
  const stepFromFar = (m: number) =>
    Math.round((Math.log(Math.max(FAR_MIN_M, m) / FAR_MIN_M) / Math.log(DEPTH_MAX_M / FAR_MIN_M)) * FAR_STEPS);

  /** The opening clip from a grid's own depths: its 1st and 99th percentiles, once, unless the user set one. */
  function takeClipFromGrid(mm: Uint16Array, count: number) {
    if (!clipFromData || clipTaken) return;
    const seen: number[] = [];
    for (let i = 0; i < count; i++) if (mm[i]! > 0) seen.push(mm[i]!);
    if (seen.length < 16) return;
    seen.sort((a, b) => a - b);
    const lo = seen[Math.floor(seen.length * 0.01)]! / 1000;
    const hi = seen[Math.min(seen.length - 1, Math.floor(seen.length * 0.99))]! / 1000;
    nearClipM = Math.min(NEAR_MAX_M, Math.max(0.1, Math.floor(lo * 20) / 20));
    farClipM = Math.min(DEPTH_MAX_M, Math.max(FAR_MIN_M, nearClipM + 0.1, Math.ceil(hi * 10) / 10));
    clipTaken = true;
  }
  let colorMode = $state<ColorMode>("turbo");
  let overlayColormap = $state<DepthColormap>("turbo");
  let overlayOpacityPct = $state<number>(55);
  let frameOverride = $state<"auto" | DepthCoordFrame>("auto");
  // Coordinate frame the board reported for its payloads; null until one says.
  let detectedFrame = $state<DepthCoordFrame | null>(null);
  const shownFrame = $derived<DepthCoordFrame | null>(frameOverride === "auto" ? detectedFrame : frameOverride);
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
  let slamTrackedFeatures = $state(0);
  let slamLostStreak = 0;
  let slamLostSinceMs = 0;
  let depthStatusMsg = $state<string | null>(null);
  let depthErrorMsg = $state<string | null>(null);
  let showReplaySources = $state(false);
  let cloudFps = $state<number>(0);

  /** Calm smoothed SLAM badge: holds bootstrapping/initializing cleanly and requires sustained lost frames. */
  function updateCalmSlamState(rawState: string | null, featureCount: number) {
    slamTrackedFeatures = featureCount;
    if (!rawState) {
      slamState = null;
      slamLostStreak = 0;
      slamLostSinceMs = 0;
      return;
    }
    const lo = rawState.toLowerCase();
    const now = performance.now();
    if (lo === "lost") {
      // Never flicker bootstrapping <-> lost on brief motion pauses!
      if (slamState === "bootstrapping" || slamState === "initializing") {
        return;
      }
      slamLostStreak += 1;
      if (slamLostSinceMs === 0) slamLostSinceMs = now;
      if (slamLostStreak >= 5 && now - slamLostSinceMs >= 1600) {
        slamState = "lost";
      }
      return;
    }
    slamLostStreak = 0;
    slamLostSinceMs = 0;
    slamState = lo;
  }

  const slamBadgeText = $derived.by(() => {
    if (!slamState) return "";
    if (slamState === "bootstrapping" || slamState === "initializing") {
      return slamTrackedFeatures > 0
        ? `Initializing — move camera slowly (${slamTrackedFeatures} features)`
        : "Initializing — move camera slowly";
    }
    if (slamState === "tracking") {
      return slamTrackedFeatures > 0 ? `Tracking (${slamTrackedFeatures} features)` : "Tracking";
    }
    if (slamState === "relocalized") return "Relocalized";
    if (slamState === "lost") return "Tracking lost — pan back to mapped area";
    return `SLAM: ${slamState}`;
  });
  let observedRangeM = $state<[number, number] | null>(null);
  // What the depth's cells are (depthMath.depthKindOf): relative depth shows near/far order only, never metres.
  let depthKind = $state<DepthKind>("metric");
  // What made it, and its rate as the board measures it (that run's `rate_hz`); null when the board does not say.
  let depthSource = $state<DepthSource | null>(null);
  let boardDepthHz = $state<number | null>(null);
  const depthSourceLabel = $derived(depthSource ? DEPTH_SOURCE_LABEL[depthSource] : null);
  // The board's own rate when it gives one for this depth, else how often depth arrives here.
  const depthFps = $derived(boardDepthHz ?? (cloudFps > 0 ? cloudFps : null));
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
  let cursorReadout = $state<{ xPct: number; yPct: number; distM: number } | null>(null);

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
    /** Cells in millimetres, 0 = no depth. */
    mm: Uint16Array;
    w: number;
    h: number;
  };
  let latestGrid: DepthGridState | null = null;
  let offscreenGridCanvas: HTMLCanvasElement | null = null;
  let cachedOverlayImgData: ImageData | null = null;
  let cachedOverlayImgW = 0;
  let cachedOverlayImgH = 0;
  let scratchGridMm = new Uint16Array(16_384);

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

  // Defense-in-depth: exclude non-camera topics and filter out phantom replay-room / replay:* cameras unless toggled.
  const allRealCameras = $derived(filterRealCameras(cameras));
  const hasReplayCameras = $derived(allRealCameras.some(isReplayCamera));
  const realCameras = $derived(filterLiveCameras(cameras, showReplaySources));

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

    const { mm, w, h } = latestGrid;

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

    // The 3D cloud's own clip and colour per cell (depthMath.depthCellLut); relative depth by its order alone.
    if (depthKind === "relative") colorizeRelativeGridInto(mm, w * h, overlayColormap, px);
    else colorizeDepthGridInto(mm, w * h, nearClipM, farClipM, overlayColormap, px);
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
    // No grid for this camera, relative depth (no metres), or an invalid pixel: no metric to show, so no probe.
    if (depthKind === "relative" || !depthCameraMatches || !latestGrid || latestGrid.w <= 0 || latestGrid.h <= 0) {
      cursorReadout = null;
      return;
    }
    const gx = Math.min(latestGrid.w - 1, Math.floor(u * latestGrid.w));
    const gy = Math.min(latestGrid.h - 1, Math.floor(v * latestGrid.h));
    const distM = depthMmToMeters(latestGrid.mm[gy * latestGrid.w + gx] ?? 0);
    if (distM === null) {
      cursorReadout = null;
      return;
    }
    cursorReadout = {
      xPct: ((offX + u * drawW) / stageRect.width) * 100,
      yPct: ((offY + v * drawH) / stageRect.height) * 100,
      distM,
    };
  }

  /** Synthesize a depth grid (millimetres) from 3D optical points when `grid_b64` is absent. */
  function synthesizeGridFromPoints(
    coords: Float32Array,
    dists: Float32Array,
    count: number,
    intr: IntrinsicsPx,
  ): DepthGridState {
    const gw = 64;
    const gh = 40;
    const mm = new Uint16Array(gw * gh);
    for (let i = 0; i < count; i++) {
      const b = i * 3;
      const tx = coords[b]!;
      const ty = coords[b + 1]!;
      const tz = coords[b + 2]!; // forward is -Z
      const zFwd = -tz;
      if (!(zFwd > 0) || zFwd > DEPTH_MAX_M) continue;
      // Project with the board's own intrinsics (the inverse of the grid unprojection).
      const u = (intr.cx + (intr.fx * tx) / zFwd) / intr.width;
      const v = (intr.cy - (intr.fy * ty) / zFwd) / intr.height;
      if (u < 0 || u >= 1 || v < 0 || v >= 1) continue;
      const gx = Math.floor(u * gw);
      const gy = Math.floor(v * gh);
      const val = Math.max(1, Math.min(65_535, Math.round(dists[i]! * 1000)));
      // Splat a small 2x2 neighborhood for smooth bilinear interpolation
      for (let dy = 0; dy <= 1; dy++) {
        const ny = gy + dy;
        if (ny < 0 || ny >= gh) continue;
        for (let dx = 0; dx <= 1; dx++) {
          const nx = gx + dx;
          if (nx < 0 || nx >= gw) continue;
          const idx = ny * gw + nx;
          // The nearest surface wins a cell.
          if (mm[idx] === 0 || val < mm[idx]!) mm[idx] = val;
        }
      }
    }
    return { mm, w: gw, h: gh };
  }

  // Pre-allocated 150,000-point circular ring buffer (zero per-frame heap allocations!)
  type RingSlice = {
    start: number;
    count: number;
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
  // Last sample time per topic (not reactive): a stale timer clears a topic that stops.
  const LIVE_STALE_MS = 2500;
  let depthRxAtMs = 0;
  let mapRxAtMs = 0;

  // Pre-allocated GPU backing buffers (shared directly with Three.js BufferAttributes + PLY export)
  const stageCloudPos = new Float32Array(MAX_CLOUD_PTS * 3);
  const stageCloudCol = new Float32Array(MAX_CLOUD_PTS * 3);
  const stageMapPos = new Float32Array(MAX_MAP_PTS * 3);
  const stageMapCol = new Float32Array(MAX_MAP_PTS * 3);
  const stageKfPos = new Float32Array(MAX_KF_PTS * 3);
  const rawMapCoords = new Float32Array(MAX_MAP_PTS * 3);
  let rawMapCount = 0;

  let lastSensorPose: { pos: [number, number, number]; quat: [number, number, number, number] } | null = null;

  // Progressive Real-Time Surface Mesh & Persistent Voxel Map (`Grow (150k)`)
  type MeshRenderMode = "off" | "solid" | "wire";
  let meshMode = $state<MeshRenderMode>("solid");
  let voxelGrowMode = $state(false);
  let meshTriCount = $state(0);
  /** The board's own mesh (a mapping run's), kept in pieces as it sends them. */
  const boardMesh = new BoardMesh();
  let boardMeshPieces = $state(0);
  let meshPulling = false;
  let meshRetryAtMs = 0;

  /** Asks the board for the mesh pieces newer than those held, a page at a time, and draws them. */
  async function pullBoardMesh(summary: MeshSummary, frameKind: DepthCoordFrame) {
    const bid = boardId;
    if (meshPulling || !bid || performance.now() < meshRetryAtMs) return;
    let since = boardMesh.wants(summary);
    if (since === null) return;
    meshPulling = true;
    try {
      for (let page = 0; page < 64; page++) {
        const answer = await call<unknown>("board.pipeline.mesh", { id: bid, since, max_bytes: 1 << 20 });
        if (bid !== boardId) return;
        const got = boardMesh.take(answer, since);
        if (got === "done") break;
        since = got === "again" ? 0 : boardMesh.held;
      }
      drawBoardMesh(frameKind);
    } catch {
      // Asked again with the next result after a short wait (the failed call is in the app's log).
      meshRetryAtMs = performance.now() + 2000;
    } finally {
      meshPulling = false;
    }
  }

  function drawBoardMesh(frameKind: DepthCoordFrame) {
    boardMeshPieces = boardMesh.pieces.size;
    if (meshMode === "off") return;
    const { vertices, indices } = boardMesh.merged();
    if (indices.length < 3) {
      meshAcc.clear();
      meshTriCount = 0;
    } else {
      meshTriCount = meshAcc.ingestBoardMesh(vertices, indices, frameKind, overlayColormap, nearClipM, farClipM);
    }
    uploadMeshFn?.(meshTriCount);
    markDirtyFn?.();
  }
  const voxelAcc = new VoxelMapAccumulator(MAX_CLOUD_PTS, 0.04);
  const meshAcc = new ProgressiveMeshAccumulator(96_000);
  const MAX_FEATURE_RAYS = 120;
  const stageRayPos = new Float32Array(MAX_FEATURE_RAYS * 6);
  let uploadMeshFn: ((triCount: number) => void) | null = null;
  let uploadFeatureRaysFn: ((rayCount: number) => void) | null = null;
  let updateFrustumIntrinsicsFn: ((widthPx: number, heightPx: number, fx: number, fy: number, cx: number, cy: number) => void) | null = null;

  // Interactive 3D Measurement Tool (`M` hotkey, `Esc` to exit, `Shift` for freehand)
  let measureMode = $state(false);
  let snapEnabled = $state(true);
  let shiftHeld = $state(false);
  const effectiveSnap = $derived(snapEnabled && !shiftHeld);
  let measurePendingA = $state<MeasureAnchor | null>(null);
  let measureHover = $state<MeasureAnchor | null>(null);
  let measurements = $state<MeasureEntry[]>([]);
  let projectedMeasureLabels = $state<ProjectedLabel[]>([]);
  let nextMeasureId = 1;
  let syncMeasureLockedFn: (() => void) | null = null;
  let refreshMeasureHoverFn: (() => void) | null = null;

  function toggleMeasureMode() {
    if (viewMode === "overlay") viewMode = "cloud";
    measureMode = !measureMode;
    if (!measureMode) {
      measurePendingA = null;
      measureHover = null;
      shiftHeld = false;
    }
    markDirtyFn?.();
  }

  function toggleMeasureSnap() {
    snapEnabled = !snapEnabled;
    refreshMeasureHoverFn?.();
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
  let updateSensorPoseFn: ((pose: { pos: [number, number, number]; quat: [number, number, number, number] } | null) => void) | null = null;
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

  function pushFrameToRing(count: number) {
    const take = Math.min(count, MAX_CLOUD_PTS);
    if (take <= 0) return;

    if (historyFrames === 1) {
      ringPos.set(scratchFramePos.subarray(0, take * 3), 0);
      ringRgb.set(scratchFrameCol.subarray(0, take * 3), 0);
      ringDist.set(scratchFrameDist.subarray(0, take), 0);
      ringSlices = [{ start: 0, count: take }];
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

    ringSlices.push({ start: ringWriteCursor, count: take });
    ringWriteCursor = (ringWriteCursor + take) % MAX_CLOUD_PTS;
    ringTotalPts += take;
  }

  function rebuildAccumulatedCloud() {
    const [minC, maxC] = depthClip(nearClipM, farClipM);
    const mode = colorMode;
    const lut = getColormapFloatLut(overlayColormap);

    // Persistent 4 cm spatial-voxel accumulation mode (`Grow (150k)`)
    if (voxelGrowMode) {
      const vc = voxelAcc.count;
      if (vc === 0) {
        depthPointCount = 0;
        uploadCloudFn?.(0);
        return;
      }
      let out = 0;
      let obsMin = Infinity;
      let obsMax = 0;
      for (let i = 0; i < vc && out < MAX_CLOUD_PTS; i++) {
        const dist = voxelAcc.dist[i]!;
        if (dist < minC || dist > maxC) continue;
        if (dist < obsMin) obsMin = dist;
        if (dist > obsMax) obsMax = dist;
        const sb = i * 3;
        const db = out * 3;
        stageCloudPos[db] = voxelAcc.pos[sb]!;
        stageCloudPos[db + 1] = voxelAcc.pos[sb + 1]!;
        stageCloudPos[db + 2] = voxelAcc.pos[sb + 2]!;
        let cr = 0.2, cg = 0.8, cb = 1.0;
        if (mode === "rgb") {
          cr = voxelAcc.rgb[sb]!;
          cg = voxelAcc.rgb[sb + 1]!;
          cb = voxelAcc.rgb[sb + 2]!;
        } else if (mode === "height") {
          [cr, cg, cb] = heightColorRgb(voxelAcc.pos[sb + 1]!, -0.8, 1.4);
        } else {
          const li = depthLutOffset(dist, minC, maxC);
          cr = lut[li]!;
          cg = lut[li + 1]!;
          cb = lut[li + 2]!;
        }
        stageCloudCol[db] = srgbToLinear(cr);
        stageCloudCol[db + 1] = srgbToLinear(cg);
        stageCloudCol[db + 2] = srgbToLinear(cb);
        out++;
      }
      depthPointCount = out;
      if (out > 0 && Number.isFinite(obsMin) && obsMax > 0) {
        observedRangeM = [Math.round(obsMin * 100) / 100, Math.round(obsMax * 100) / 100];
      }
      uploadCloudFn?.(out);
      markDirtyFn?.();
      return;
    }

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
          const li = depthLutOffset(dist, minC, maxC);
          cr = lut[li]!;
          cg = lut[li + 1]!;
          cb = lut[li + 2]!;
        }
        stageCloudCol[db] = srgbToLinear(cr * ageFade);
        stageCloudCol[db + 1] = srgbToLinear(cg * ageFade);
        stageCloudCol[db + 2] = srgbToLinear(cb * ageFade);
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
    const [minC, maxC] = depthClip(nearClipM, farClipM);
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
    if (!raw || typeof raw !== "object") return;
    const d = raw as Record<string, unknown>;
    depthRxAtMs = performance.now();
    if (paused) return;
    hasDepthStream = true;
    const kind = depthKindOf(d);
    // Turned relative: the metric frames' cloud and mesh are dropped, never shown beside depth without metres.
    if (kind === "relative" && depthKind !== "relative") dropMetricCloud();
    depthKind = kind;
    depthSource = depthSourceOf(d);
    depthStatusMsg = typeof d.status === "string" && d.status.trim() ? d.status.trim() : null;
    depthErrorMsg = typeof d.error === "string" && d.error.trim() ? d.error.trim() : null;
    if (typeof d.camera === "string" && d.camera.trim()) {
      depthSourceCamera = d.camera.trim();
    }
    depthLens = typeof d.intrinsics === "string" && d.intrinsics.trim() ? d.intrinsics.trim() : null;

    const now = performance.now();
    rxTimestamps.push(now);
    while (rxTimestamps.length > 2 && now - rxTimestamps[0]! > 1200) rxTimestamps.shift();
    if (rxTimestamps.length >= 2) {
      const dt = (rxTimestamps[rxTimestamps.length - 1]! - rxTimestamps[0]!) / 1000;
      cloudFps = dt > 0.05 ? Math.round(((rxTimestamps.length - 1) / dt) * 10) / 10 : cloudFps;
    }

    // Pinhole intrinsics: all of them, or nothing is placed in the image.
    const fxN = numOrNull(d.fx);
    const fyN = numOrNull(d.fy);
    const cxN = numOrNull(d.cx);
    const cyN = numOrNull(d.cy);
    const wN = numOrNull(d.width);
    const hN = numOrNull(d.height);
    const intr: IntrinsicsPx | null =
      fxN !== null && fyN !== null && cxN !== null && cyN !== null && wN !== null && hN !== null &&
      fxN > 0 && fyN > 0 && wN > 0 && hN > 0
        ? { fx: fxN, fy: fyN, cx: cxN, cy: cyN, width: wN, height: hN }
        : null;

    // 1. Decode the depth grid (`grid_b64`: `grid_w` x `grid_h` u16 LE millimetres, up to 144x108) once into a
    //    reusable scratch buffer (zero per-frame allocations) for BOTH 2D Depth Overlay and dense 3D Cloud.
    const gridW = typeof d.grid_w === "number" && d.grid_w > 0 ? Math.floor(d.grid_w) : 0;
    const gridH = typeof d.grid_h === "number" && d.grid_h > 0 ? Math.floor(d.grid_h) : 0;
    const gridNeed = gridW * gridH;
    let decodedGridLen = 0;
    if (typeof d.grid_b64 === "string" && d.grid_b64.length > 0 && gridNeed > 0) {
      if (scratchGridMm.length < gridNeed) {
        scratchGridMm = new Uint16Array(gridNeed);
      }
      decodedGridLen = decodeDepthGridB64Into(d.grid_b64, scratchGridMm, gridNeed);
      if (decodedGridLen >= gridNeed) {
        // The clip is in metres: a relative grid sets none.
        if (depthKind === "metric") takeClipFromGrid(scratchGridMm, gridNeed);
        latestGrid = { mm: scratchGridMm, w: gridW, h: gridH };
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

    const frameKind = frameForPayload(d, detectedFrame ?? "optical");

    // 2. Prefer dense `grid_b64` unprojection whenever the grid and the intrinsics are present
    //    (up to 15,552 points/frame with zero heap allocations).
    const worldFromCam =
      Array.isArray(d.world_from_cam) && d.world_from_cam.length >= 12
        ? (d.world_from_cam as number[])
        : null;

    let count = 0;
    // Relative depth has no metres to place a point at: no cloud, no mesh (Eidos sends it no points either).
    if (depthKind === "relative") {
      observedRangeM = null;
    } else if (decodedGridLen >= gridNeed && gridNeed > 0 && intr) {
      updateFrustumIntrinsicsFn?.(intr.width, intr.height, intr.fx, intr.fy, intr.cx, intr.cy);
      count = unprojectDepthGridInto(
        {
          gridMm: scratchGridMm,
          gridW,
          gridH,
          width: intr.width,
          height: intr.height,
          fx: intr.fx,
          fy: intr.fy,
          cx: intr.cx,
          cy: intr.cy,
          worldFromCam,
          coordFrame: frameKind,
          minClipM: nearClipM,
          maxClipM: farClipM,
          colormap: overlayColormap,
          maxPoints: MAX_FRAME_PTS,
        },
        scratchFramePos,
        scratchFrameCol,
        scratchFrameDist,
      );
      // Where the board sends its own mesh, that is the one shown.
      if (meshMode !== "off" && boardMesh.pieces.size === 0) {
        const tris = meshAcc.ingestDepthGrid(
          {
            gridMm: scratchGridMm,
            gridW,
            gridH,
            width: intr.width,
            height: intr.height,
            fx: intr.fx,
            fy: intr.fy,
            cx: intr.cx,
            cy: intr.cy,
            nearClipM,
            farClipM,
            coordFrame: frameKind,
            worldFromCam,
            colormap: overlayColormap,
          },
          !voxelGrowMode && historyFrames === 1,
        );
        meshTriCount = tris;
        uploadMeshFn?.(tris);
      }
    } else {
      // Fallback: sparse `points: [[x,y,z,r,g,b], ...]` when `fx/fy` or `grid_b64` are absent.
      const pts = Array.isArray(d.points) ? (d.points as unknown[]) : [];
      const maxTake = Math.min(pts.length, MAX_FRAME_PTS);
      // Coloured and clipped like a grid's points: by forward depth over the shared near/far clip.
      const [clipNear, clipFar] = depthClip(nearClipM, farClipM);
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
        // Forward depth (the camera looks down -Z in the view), as a grid's points carry: not the range.
        const dist = -tz;
        if (dist < clipNear || dist > clipFar) continue;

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
            const li = depthLutOffset(dist, clipNear, clipFar);
            cr = lut[li]!;
            cg = lut[li + 1]!;
            cb = lut[li + 2]!;
          }
        } else {
          const li = depthLutOffset(dist, clipNear, clipFar);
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
      // A heatmap from points needs the intrinsics that place them.
      if (!hasGridStream && intr) {
        latestGrid = synthesizeGridFromPoints(scratchFramePos, scratchFrameDist, count, intr);
        if (active) renderDepthOverlayCanvas();
      }
      if (voxelGrowMode) {
        voxelAcc.ingest(scratchFramePos, scratchFrameCol, scratchFrameDist, count, nearClipM, farClipM);
      }
      pushFrameToRing(count);
      rebuildAccumulatedCloud();
    }
  }

  function ingestMapSample(raw: unknown) {
    if (!raw || typeof raw !== "object") return;
    const m = raw as Record<string, unknown>;
    mapRxAtMs = performance.now();
    if (paused) return;
    hasMapStream = true;
    const rawSlam = typeof m.state === "string" && m.state ? m.state : null;
    const trackedCount = Array.isArray(m.tracked_2d)
      ? m.tracked_2d.length
      : Array.isArray(m.features)
        ? m.features.length
        : typeof m.feature_count === "number"
          ? m.feature_count
          : 0;
    updateCalmSlamState(rawSlam, trackedCount);

    const frameKind = frameForPayload(m, "optical");

    // A delta's points are added to the map drawn; a snapshot replaces it (isMapDelta).
    const delta = isMapDelta(m);
    const pts = Array.isArray(m.points) ? (m.points as unknown[]) : [];
    let count = delta ? rawMapCount : 0;
    for (let i = 0; i < pts.length && count < MAX_MAP_PTS; i++) {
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

    const kfs = delta ? [] : Array.isArray(m.keyframes) ? (m.keyframes as Record<string, unknown>[]) : [];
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
    if (!delta) {
      keyframeCount = kfOut;
      uploadTrajFn?.(kfOut);
    }

    const mp = m.pose as Record<string, unknown> | undefined;
    if (mp && typeof mp === "object" && mp.valid !== false) {
      // A pose needs both its position and its rotation; without both there is no sensor to draw.
      const tr = extractVec3(mp.translation ?? mp);
      const rq = extractQuat(mp.quat ?? mp.rotation ?? mp);
      if (tr && rq) {
        const pos =
          frameKind === "flu" ? fluToDepthThree(tr[0], tr[1], tr[2]) : opticalToThree(tr[0], tr[1], tr[2]);
        const quat: [number, number, number, number] =
          frameKind === "flu"
            ? fluQuatToDepthThree(rq[0], rq[1], rq[2], rq[3])
            : opticalQuatToThree(rq[0], rq[1], rq[2], rq[3]);
        lastSensorPose = { pos, quat };
        updateSensorPoseFn?.(lastSensorPose);
      }
    }

    // Build active SLAM feature sightlines from the current camera pose to tracked 3D landmarks (none without a pose)
    const camOrigin = lastSensorPose?.pos ?? null;
    const rayStep = count > MAX_FEATURE_RAYS ? Math.ceil(count / MAX_FEATURE_RAYS) : 1;
    let rOut = 0;
    for (let i = 0; camOrigin && i < count && rOut < MAX_FEATURE_RAYS; i += rayStep) {
      const sb = i * 3;
      const rb = rOut * 6;
      stageRayPos[rb] = camOrigin[0];
      stageRayPos[rb + 1] = camOrigin[1];
      stageRayPos[rb + 2] = camOrigin[2];
      stageRayPos[rb + 3] = rawMapCoords[sb]!;
      stageRayPos[rb + 4] = rawMapCoords[sb + 1]!;
      stageRayPos[rb + 5] = rawMapCoords[sb + 2]!;
      rOut++;
    }
    uploadFeatureRaysFn?.(rOut);
    markDirtyFn?.();
  }

  /** Drops the depth frames' cloud and the mesh made from them (not the map, nor the board's own mesh). */
  function dropMetricCloud() {
    ringSlices = [];
    ringWriteCursor = 0;
    ringTotalPts = 0;
    bufferFrameCount = 0;
    voxelAcc.clear();
    meshAcc.clear();
    meshTriCount = 0;
    lastFramePoints = 0;
    observedRangeM = null;
    uploadMeshFn?.(0);
    rebuildAccumulatedCloud();
  }

  function clearCloud() {
    ringSlices = [];
    ringWriteCursor = 0;
    ringTotalPts = 0;
    voxelAcc.clear();
    meshAcc.clear();
    meshTriCount = 0;
    boardMesh.clear();
    boardMeshPieces = 0;
    rawMapCount = 0;
    latestGrid = null;
    clipTaken = false;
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
    observedRangeM = null;
    depthRxAtMs = 0;
    mapRxAtMs = 0;
    renderDepthOverlayCanvas();
    uploadCloudFn?.(0);
    uploadMapFn?.(0);
    uploadTrajFn?.(0);
    uploadMeshFn?.(0);
    uploadFeatureRaysFn?.(0);
    updateSensorPoseFn?.(null);
    markDirtyFn?.();
  }

  // The depth topic went quiet: drop its frames, grid and rate. A persistent `Grow` map stays, as designed.
  function clearDepthStream() {
    depthRxAtMs = 0;
    hasDepthStream = false;
    ringSlices = [];
    ringWriteCursor = 0;
    ringTotalPts = 0;
    bufferFrameCount = 0;
    latestGrid = null;
    hasGridStream = false;
    rxTimestamps = [];
    cloudFps = 0;
    boardDepthHz = null;
    depthSource = null;
    depthKind = "metric";
    lastFramePoints = 0;
    cursorReadout = null;
    if (!voxelGrowMode) observedRangeM = null;
    rebuildAccumulatedCloud();
    renderDepthOverlayCanvas();
    markDirtyFn?.();
  }

  // The map topic went quiet: drop its landmarks, keyframes, SLAM state and pose.
  function clearMapStream() {
    mapRxAtMs = 0;
    if (boardMesh.pieces.size > 0) {
      meshAcc.clear();
      meshTriCount = 0;
      uploadMeshFn?.(0);
    }
    boardMesh.clear();
    boardMeshPieces = 0;
    hasMapStream = false;
    slamState = null;
    rawMapCount = 0;
    rebuildMapColors();
    keyframeCount = 0;
    uploadTrajFn?.(0);
    uploadFeatureRaysFn?.(0);
    lastSensorPose = null;
    updateSensorPoseFn?.(null);
    markDirtyFn?.();
  }

  // The board's frame for this payload: its own statement, else the stream's last one. A fixed override wins.
  function frameForPayload(raw: Record<string, unknown>, fallback: DepthCoordFrame): DepthCoordFrame {
    const reported = reportedPayloadFrame(raw);
    if (reported) detectedFrame = reported;
    return frameOverride === "auto" ? (reported ?? fallback) : frameOverride;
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

  function exportObj() {
    if (meshTriCount <= 0) {
      showNotice("info", "No reconstructed 3D surface mesh triangles to export yet.");
      return;
    }
    const obj = exportMeshObj(meshAcc.pos, meshTriCount);
    const blob = new Blob([obj], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    const safeName = (boardName || "raze").replace(/[^a-zA-Z0-9_-]+/g, "-").toLowerCase();
    a.href = url;
    a.download = `${safeName}-surface-mesh.obj`;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    showNotice("ok", `Exported ${meshTriCount.toLocaleString()} mesh triangles to ${safeName}-surface-mesh.obj.`);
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
    depthLens = null;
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
      // The preset highlight follows the running list: none running means none highlighted.
      let running: string | null = null;
      for (const item of runsList) {
        if (!item || typeof item !== "object") continue;
        const r = item as Record<string, unknown>;
        const g = typeof r.graph === "string" ? r.graph : typeof r.name === "string" ? r.name : "";
        if (/(?:depth|stereo|mapping|slam)/i.test(g)) {
          running = g;
          if (typeof r.camera === "string" && r.camera.trim() && !depthSourceCamera) {
            depthSourceCamera = r.camera.trim();
          }
          break;
        }
      }
      activePreset = running;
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
          activePreset = dr && typeof dr.graph === "string" ? dr.graph : null;
          if (dr && typeof dr.camera === "string" && dr.camera.trim()) {
            depthSourceCamera = dr.camera.trim();
          }
        }
        if (typeof s.depth_status === "string" && s.depth_status.trim()) {
          depthStatusMsg = s.depth_status.trim();
        }
        if (typeof s.depth_error === "string" && s.depth_error.trim()) {
          depthErrorMsg = s.depth_error.trim();
        }
        if (s.depth && typeof s.depth === "object") {
          boardDepthHz = depthRateOf(s);
          ingestDepthSample(s.depth);
        }
        if (s.map && typeof s.map === "object") ingestMapSample(s.map);
        // The board's own mesh: the result says how far it has got, and what is newer is asked for (boardMesh.ts).
        const meshSummary = meshSummaryOf(s.mesh);
        if (meshSummary && s.map && typeof s.map === "object") {
          void pullBoardMesh(meshSummary, frameForPayload(s.map as Record<string, unknown>, "optical"));
        }
      }
    });

    // A topic that stops sending for LIVE_STALE_MS is cleared, not left showing its last values.
    const staleTimer = setInterval(() => {
      if (document.hidden) return;
      const now = performance.now();
      if (depthRxAtMs > 0 && now - depthRxAtMs > LIVE_STALE_MS) clearDepthStream();
      if (mapRxAtMs > 0 && now - mapRxAtMs > LIVE_STALE_MS) clearMapStream();
    }, 500);

    return () => {
      clearInterval(staleTimer);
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
          // Start directly behind & slightly above the camera frustum looking forward down -Z so
          // Left in 2D Depth Overlay = Left in 3D Space, Right = Right, Up = Up!
          camera.position.set(0.0, 0.42, 1.35);
          controls.target.set(0.0, -0.02, -1.55);
          controls.update();
        };
        applyDefaultCamera();

        const originAxes = new THREE.AxesHelper(0.28);
        scene.add(originAxes);

        // Live sensor camera wireframe frustum (points cleanly along -Z forward; updates from live fx/fy/cx/cy)
        const sensorGroup = new THREE.Group();
        // The sensor is drawn only once it has a reported pose and intrinsics (no invented origin or shape).
        let sensorPosed = false;
        let sensorShaped = false;
        const fz = -0.45;
        const frustumVerts = new Float32Array(16 * 3);
        const setFrustumShape = (fxL: number, fxR: number, fyB: number, fyT: number) => {
          const v = [
            0, 0, 0, fxL, fyB, fz,
            0, 0, 0, fxR, fyB, fz,
            0, 0, 0, fxR, fyT, fz,
            0, 0, 0, fxL, fyT, fz,
            fxL, fyB, fz, fxR, fyB, fz,
            fxR, fyB, fz, fxR, fyT, fz,
            fxR, fyT, fz, fxL, fyT, fz,
            fxL, fyT, fz, fxL, fyB, fz,
          ];
          frustumVerts.set(v);
        };
        setFrustumShape(-0.30, 0.30, -0.20, 0.20);
        const frustumGeo = new THREE.BufferGeometry();
        const frustumPosAttr = new THREE.BufferAttribute(frustumVerts, 3);
        frustumGeo.setAttribute("position", frustumPosAttr);
        const frustumLines = new THREE.LineSegments(
          frustumGeo,
          new THREE.LineBasicMaterial({ color: 0xe5484d, transparent: true, opacity: 0.92 }),
        );
        const sensorAxes = new THREE.AxesHelper(0.16);
        sensorGroup.add(frustumLines, sensorAxes);
        scene.add(sensorGroup);

        updateFrustumIntrinsicsFn = (wPx, hPx, fxVal, fyVal, cxVal, cyVal) => {
          if (wPx <= 0 || hPx <= 0 || fxVal <= 0 || fyVal <= 0) return;
          sensorShaped = true;
          const d = Math.abs(fz);
          const xL = ((0 - cxVal) / fxVal) * d;
          const xR = ((wPx - cxVal) / fxVal) * d;
          const yT = -((0 - cyVal) / fyVal) * d;
          const yB = -((hPx - cyVal) / fyVal) * d;
          setFrustumShape(xL, xR, yB, yT);
          frustumPosAttr.needsUpdate = true;
        };

        // Pre-allocated Live Progressive Surface Mesh GPU buffer (Solid + Wireframe overlays)
        const meshGeo = new THREE.BufferGeometry();
        const meshPosAttr = new THREE.BufferAttribute(meshAcc.pos, 3);
        const meshColAttr = new THREE.BufferAttribute(meshAcc.col, 3);
        meshGeo.setAttribute("position", meshPosAttr);
        meshGeo.setAttribute("color", meshColAttr);
        meshGeo.setDrawRange(0, 0);
        const meshSolidObj = new THREE.Mesh(
          meshGeo,
          new THREE.MeshBasicMaterial({
            vertexColors: true,
            side: THREE.DoubleSide,
            transparent: true,
            opacity: 0.78,
          }),
        );
        meshSolidObj.frustumCulled = false;
        const meshWireObj = new THREE.Mesh(
          meshGeo,
          new THREE.MeshBasicMaterial({
            vertexColors: true,
            wireframe: true,
            transparent: true,
            opacity: 0.72,
          }),
        );
        meshWireObj.frustumCulled = false;
        scene.add(meshSolidObj, meshWireObj);

        // Pre-allocated Live SLAM Feature Tracking Sightlines
        const rayGeo = new THREE.BufferGeometry();
        const rayPosAttr = new THREE.BufferAttribute(stageRayPos, 3);
        rayGeo.setAttribute("position", rayPosAttr);
        rayGeo.setDrawRange(0, 0);
        const featureRaysObj = new THREE.LineSegments(
          rayGeo,
          new THREE.LineBasicMaterial({ color: 0x34d399, transparent: true, opacity: 0.24 }),
        );
        featureRaysObj.frustumCulled = false;
        scene.add(featureRaysObj);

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
        let lastMeasureClient: { x: number; y: number } | null = null;

        const pickDepthAnchor = (clientX: number, clientY: number): MeasureAnchor | null => {
          const rect = renderer.domElement.getBoundingClientRect();
          if (rect.width <= 0 || rect.height <= 0) return null;
          const sx = clientX - rect.left;
          const sy = clientY - rect.top;
          pointerNdc.x = (sx / rect.width) * 2 - 1;
          pointerNdc.y = -(sy / rect.height) * 2 + 1;
          raycaster.setFromCamera(pointerNdc, camera);

          const doSnap = snapEnabled && !shiftHeld;
          const ro = raycaster.ray.origin;
          const rd = raycaster.ray.direction;

          if (doSnap) {
            // Priority 1: Snap to Camera Optical Origin / live sensor pose (<= 22 px)
            tmpWorld.copy(sensorGroup.position);
            tmpProj.copy(tmpWorld).project(camera);
            if (sensorPosed && tmpProj.z >= -1 && tmpProj.z <= 1) {
              const ox = (tmpProj.x * 0.5 + 0.5) * rect.width;
              const oy = (-tmpProj.y * 0.5 + 0.5) * rect.height;
              if (Math.hypot(ox - sx, oy - sy) <= 22) {
                return { x: tmpWorld.x, y: tmpWorld.y, z: tmpWorld.z, label: "Camera Origin", kind: "origin" };
              }
            }

            // Priority 2: Nearest 3D depth point or SLAM landmark to the cursor ray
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
          }

          // Floor / freehand plane projection
          const planeY = doSnap ? -0.6 : controls.target.y;
          if (Math.abs(rd.y) > 1e-4) {
            const tHit = (planeY - ro.y) / rd.y;
            if (tHit > 0.05 && tHit < 30) {
              tmpFloor.copy(ro).addScaledVector(rd, tHit);
              return doSnap
                ? { x: tmpFloor.x, y: planeY, z: tmpFloor.z, label: "Floor", kind: "floor" }
                : { x: tmpFloor.x, y: planeY, z: tmpFloor.z, label: shiftHeld ? "Freehand (Shift)" : "Freehand", kind: "freehand" };
            }
          }
          if (!doSnap) {
            // View-plane fallback at orbit target distance so freehand works at any pitch angle
            const dist = Math.max(0.4, camera.position.distanceTo(controls.target));
            tmpFloor.copy(ro).addScaledVector(rd, dist);
            return { x: tmpFloor.x, y: tmpFloor.y, z: tmpFloor.z, label: shiftHeld ? "Freehand (Shift)" : "Freehand", kind: "freehand" };
          }
          return null;
        };

        refreshMeasureHoverFn = () => {
          if (!measureMode || viewMode === "overlay" || !lastMeasureClient) return;
          measureHover = pickDepthAnchor(lastMeasureClient.x, lastMeasureClient.y);
          invalidate();
        };

        const onDomDown = (ev: PointerEvent) => {
          downX = ev.clientX;
          downY = ev.clientY;
        };
        const onDomMove = (ev: PointerEvent) => {
          if (!measureMode || viewMode === "overlay") return;
          lastMeasureClient = { x: ev.clientX, y: ev.clientY };
          if (ev.shiftKey !== shiftHeld) shiftHeld = ev.shiftKey;
          if (ev.buttons !== 0) return;
          measureHover = pickDepthAnchor(ev.clientX, ev.clientY);
          invalidate();
        };
        const onDomLeave = () => {
          lastMeasureClient = null;
          if (measureHover) {
            measureHover = null;
            invalidate();
          }
        };
        const onDomUp = (ev: PointerEvent) => {
          if (!measureMode || viewMode === "overlay" || ev.button !== 0) return;
          if (Math.hypot(ev.clientX - downX, ev.clientY - downY) > 5) return;
          if (ev.shiftKey !== shiftHeld) shiftHeld = ev.shiftKey;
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
          if (ev.key === "Shift" && measureMode && !shiftHeld) {
            shiftHeld = true;
            refreshMeasureHoverFn?.();
            return;
          }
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
              shiftHeld = false;
            }
            invalidate();
          }
        };
        const onKeyUp = (ev: KeyboardEvent) => {
          if (ev.key === "Shift" && shiftHeld) {
            shiftHeld = false;
            if (measureMode) refreshMeasureHoverFn?.();
          }
        };
        const onWindowBlur = () => {
          if (shiftHeld) {
            shiftHeld = false;
            if (measureMode) refreshMeasureHoverFn?.();
          }
        };
        window.addEventListener("keydown", onKeyDown);
        window.addEventListener("keyup", onKeyUp);
        window.addEventListener("blur", onWindowBlur);

        let gpuCloudCount = 0;
        let gpuMapCount = 0;
        let gpuTrajCount = 0;
        let gpuMeshTris = 0;
        let gpuRayCount = 0;
        let dirty = true;
        let isOrbiting = false;
        let dampingActive = false;
        let inView = true;
        let raf = 0;
        let lastPtSize = -1;
        let lastQuality = prefs.quality3d;
        const prevCamPos = new THREE.Vector3();
        const prevTarget = new THREE.Vector3();

        // Nothing is drawn while the context is lost; once it is back, the view draws again (`glContext.ts`).
        let glLost = false;
        const wantRun = () => !gone && !glLost && active && inView && !document.hidden && viewMode !== "overlay";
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
          // For the page's tests: how many points the cloud drawn has.
          if (hostEl) hostEl.dataset.cloudPoints = String(n);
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

        uploadMeshFn = (tris) => {
          const n = Math.max(0, Math.min(meshAcc.maxTris, tris));
          if (n > 0) {
            meshPosAttr.needsUpdate = true;
            meshColAttr.needsUpdate = true;
          }
          meshGeo.setDrawRange(0, n * 3);
          gpuMeshTris = n;
          invalidate();
        };

        uploadFeatureRaysFn = (rays) => {
          const n = Math.max(0, Math.min(MAX_FEATURE_RAYS, rays));
          if (n > 0) rayPosAttr.needsUpdate = true;
          rayGeo.setDrawRange(0, n * 2);
          gpuRayCount = n;
          invalidate();
        };

        updateSensorPoseFn = (pose) => {
          sensorPosed = pose !== null;
          if (pose) {
            sensorGroup.position.set(pose.pos[0], pose.pos[1], pose.pos[2]);
            sensorGroup.quaternion.set(pose.quat[0], pose.quat[1], pose.quat[2], pose.quat[3]);
          }
          invalidate();
        };

        resetViewFn = () => {
          applyDefaultCamera();
          dampingActive = false;
          invalidate();
        };

        updateSensorPoseFn(lastSensorPose);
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
          featureRaysObj.visible = showMapLandmarks && showCamFrustum && gpuRayCount > 0;
          meshSolidObj.visible = meshMode === "solid" && gpuMeshTris > 0;
          meshWireObj.visible = meshMode === "wire" && gpuMeshTris > 0;
          sensorGroup.visible = showCamFrustum && sensorPosed && sensorShaped;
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

          // The next frame is asked for in one place, `schedule`, which asks only when none is asked for: the
          // controls' "change" during update() above may have asked already (a second request here ran a second
          // loop after every pass the camera moved, thousands of draws a second on a drag).
          if (isOrbiting || dampingActive || dirty) schedule();
        }

        const io = new IntersectionObserver(([entry]) => {
          inView = entry?.isIntersecting ?? true;
          syncRun();
        });
        io.observe(hostEl);
        document.addEventListener("visibilitychange", syncRun);
        const unwatchGl = watchGlContext(renderer.domElement, hostEl, {
          lost: () => {
            glLost = true;
            syncRun();
          },
          restored: () => {
            glLost = false;
            syncRun();
          },
        });
        syncRun();

        teardown = () => {
          unwatchGl();
          cancelAnimationFrame(raf);
          raf = 0;
          ro.disconnect();
          io.disconnect();
          document.removeEventListener("visibilitychange", syncRun);
          window.removeEventListener("keydown", onKeyDown);
          window.removeEventListener("keyup", onKeyUp);
          window.removeEventListener("blur", onWindowBlur);
          renderer.domElement.removeEventListener("pointerdown", onDomDown);
          renderer.domElement.removeEventListener("pointermove", onDomMove);
          renderer.domElement.removeEventListener("pointerleave", onDomLeave);
          renderer.domElement.removeEventListener("pointerup", onDomUp);
          syncMeasureLockedFn = null;
          refreshMeasureHoverFn = null;
          measureOverlay.dispose();
          uploadCloudFn = null;
          uploadMapFn = null;
          uploadTrajFn = null;
          uploadMeshFn = null;
          uploadFeatureRaysFn = null;
          updateFrustumIntrinsicsFn = null;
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

<section class="panel fill depth-ws" class:embedded style="min-height:0;overflow:hidden" data-workspace="depth3d" data-depth-view-active={viewMode} data-mesh-tris={meshTriCount} data-board-mesh-pieces={boardMeshPieces}>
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

    {#if (depthPointCount > 0 || hasGridStream) && depthLens && depthLens !== "calibration"}
      <span class="chip warn mono" data-depth-lens={depthLens}>{LENS_WORDS[depthLens] ?? `Lens: ${depthLens}`}</span>
    {/if}

    {#if slamState}
      <span class="chip {slamState === 'tracking' || slamState === 'relocalized' ? 'ok' : slamState === 'lost' ? 'err' : 'warn'} mono" data-depth-slam-state={slamState}>
        {slamBadgeText}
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

    <button type="button" class="btn sm quiet" data-depth-export-obj title="Download reconstructed 3D surface mesh as Wavefront .OBJ" onclick={exportObj}>
      <Icon name="download" />.obj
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
                Activate <span class="mono">Stereo Depth</span> or <span class="mono">Mono Depth</span> above on {boardName} to show its depth over the camera picture (runs alongside an AprilTag or AI pipeline). Depth is accurate near the centre on a wide lens; the picture is not rectified yet.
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
                {cursorReadout.distM.toFixed(2)} m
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
            {#if depthSourceLabel}
              <div data-depth-source={depthSource}>{depthSourceLabel}{depthFps ? ` · ${depthFps.toFixed(1)} fps` : ""}</div>
            {/if}
            <div class="faint" data-depth-hud-kind={depthKind}>
              {#if depthKind === "relative"}
                Relative depth
              {:else}
                Hover image to probe metric distance · Range {nearClipM.toFixed(2)}–{farClipM.toFixed(2)} m
              {/if}
            </div>
          </div>

          {#if depthErrorMsg || depthStatusMsg}
            <div class="depth-mismatch-banner mono" data-depth-actionable-status>
              <span class="dot {depthErrorMsg ? 'err' : 'warn'}"></span>
              <span>{depthErrorMsg ?? depthStatusMsg}</span>
            </div>
          {:else if !depthCameraMatches && depthSourceCamera && (hasDepthStream || hasGridStream)}
            <div class="depth-mismatch-banner mono" data-depth-cam-mismatch>
              <span class="dot warn"></span>
              <span>
                {depthSourceLabel ?? "Depth"} is running on <b>{depthCameraTarget?.name ?? depthSourceCamera}</b>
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
          <div class="depth-legend mono" data-depth-legend={depthKind}>
            {#if depthKind === "relative"}
              <span>Near</span>
              <div class="legend-grad" style="background:{legendGradient}"></div>
              <span>Far</span>
            {:else}
              <span>{nearClipM.toFixed(2)} m</span>
              <div class="legend-grad" style="background:{legendGradient}"></div>
              <span>{farClipM.toFixed(2)} m</span>
            {/if}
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

          {#if depthErrorMsg || depthStatusMsg}
            <div class="depth-mismatch-banner mono" data-depth-cloud-status>
              <span class="dot {depthErrorMsg ? 'err' : 'warn'}"></span>
              <span>{depthErrorMsg ?? depthStatusMsg}</span>
            </div>
          {:else if depthKind === "relative" && viewMode === "cloud" && mapLandmarkCount === 0}
            <div class="depth-mismatch-banner mono" data-depth-relative-notice>
              <span class="dot info"></span>
              <span>Monocular AI depth outputs relative inverse depth (no metric scale) — view in Depth Overlay or Split View.</span>
              <button type="button" class="btn sm pri" onclick={() => (viewMode = "overlay")}>Depth Overlay</button>
            </div>
          {/if}

          {#if projectedMeasureLabels.length > 0}
            <div class="measure-labels" aria-hidden="true">
              {#each projectedMeasureLabels as lbl (lbl.id)}
                {#if lbl.kind === "hover"}
                  <div
                    class="m-hover-chip mono"
                    class:is-freehand={lbl.snapKind === "freehand"}
                    style="left:{lbl.xPx.toFixed(1)}px;top:{lbl.yPx.toFixed(1)}px"
                    data-measure-hover
                    data-snap-kind={lbl.snapKind ?? "cloud"}
                  >
                    <span class="m-glyph" style="color:{snapColorCss(lbl.snapKind ?? 'cloud')}">{lbl.glyph ?? snapGlyph(lbl.snapKind ?? "cloud")}</span>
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
                {#if measureMode}
                  <button
                    type="button"
                    class="md-snap-pill"
                    class:is-on={effectiveSnap}
                    class:is-shift={shiftHeld}
                    data-depth-measure-snap-toggle
                    data-snap-active={effectiveSnap ? "1" : "0"}
                    title="Toggle depth point / origin snapping (or hold Shift for temporary freehand)"
                    onclick={toggleMeasureSnap}
                  >
                    {#if shiftHeld}
                      Freehand (Shift)
                    {:else}
                      Snap: {snapEnabled ? "On" : "Off"}
                    {/if}
                  </button>
                {/if}
                <span class="sp"></span>
                {#if measurements.length > 0}
                  <button type="button" class="md-act" data-depth-measure-clear onclick={clearMeasurements}>Clear</button>
                {/if}
                {#if measureMode}
                  <button type="button" class="md-act" onclick={toggleMeasureMode} title="Exit Measure mode (Esc)">Done</button>
                {/if}
              </div>
              {#if measureMode}
                <div class="md-sub-hint">
                  {measurePendingA
                    ? `From ${measurePendingA.label} → click Point B · Hold Shift for freehand`
                    : "Snap to ◎ Camera Origin or Depth Pt · Hold Shift for freehand"}
                </div>
              {/if}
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
                Select a stereo or monocular preset above on {boardName} to stream its 3D points and map landmarks. Distance rings mark 0.5 m, 1 m, 2 m, and 3 m. Depth is accurate near the centre on a wide lens; the picture is not rectified yet.
              </div>
            </div>
          {/if}

          <div class="depth-hud mono" data-depth-hud>
            <div>
              <b>{boardName}</b> · 3D CLOUD · Frame: <b>{shownFrame ? shownFrame.toUpperCase() : "—"}</b>{paused ? " · PAUSED" : ""}
            </div>
            <div class="faint">
              Mesh: {meshTriCount.toLocaleString()} tris · Map: {depthPointCount.toLocaleString()} pts ({voxelGrowMode ? "Grow 150k" : `${bufferFrameCount}f`}) · Features: {mapLandmarkCount.toLocaleString()} · KFs: {keyframeCount}
            </div>
          </div>

          {#if viewMode === "cloud" && showCameraPip && (depthPreviewSrc || liveCamSrc || hasGridStream)}
            <div class="depth-pip" data-depth-pip>
              <div class="pip-hdr mono">
                <span class="dot ok"></span>
                <span class="ell">{depthPreviewSrc || (!liveCamSrc && hasGridStream) ? "Depth Map 2D" : activeCamera ? cameraTitle(activeCamera) : "Camera Feed"}</span>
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

        {#if realCameras.length > 0 || hasReplayCameras}
          <label class="dd-field">
            <div class="dd-row">
              <span>Camera Stream</span>
              {#if hasReplayCameras}
                <label class="dd-chk-inline">
                  <input type="checkbox" data-show-replay-sources bind:checked={showReplaySources} />
                  <span>Show replay sources</span>
                </label>
              {/if}
            </div>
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
                <option value={c.id}>{cameraTitle(c)}</option>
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

        {#if depthKind === "metric"}
        <label class="dd-field">
          <div class="dd-row">
            <span>Near Depth Clip</span>
            <span class="mono">{nearClipM.toFixed(2)} m</span>
          </div>
          <input
            type="range"
            min="0.1"
            max={NEAR_MAX_M}
            step="0.05"
            data-depth-near
            bind:value={nearClipM}
            oninput={() => (clipFromData = false)}
          />
        </label>

        <label class="dd-field">
          <div class="dd-row">
            <span>Far Depth Clip</span>
            <span class="mono">{farClipM.toFixed(2)} m</span>
          </div>
          <input
            type="range"
            min="0"
            max={FAR_STEPS}
            step="1"
            data-depth-far
            value={stepFromFar(farClipM)}
            oninput={(e) => {
              clipFromData = false;
              farClipM = Math.max(nearClipM + 0.1, farFromStep(Number(e.currentTarget.value)));
            }}
          />
        </label>
        {/if}
      </div>

      <div class="dd-sec">
        <div class="dd-head"><b>3D Cloud Settings</b></div>

        <div class="dd-field">
          <div class="dd-row">
            <span>Surface Mesh</span>
            <span class="mono">{meshMode === "off" ? "Off" : hasDepthStream || hasMapStream || meshTriCount > 0 ? `${meshMode} · ${meshTriCount.toLocaleString()} tris` : meshMode}</span>
          </div>
          <div class="seg" role="radiogroup" aria-label="Progressive surface mesh mode" data-depth-mesh-mode>
            <button type="button" class:on={meshMode === "solid"} onclick={() => { meshMode = "solid"; markDirtyFn?.(); }}>Solid</button>
            <button type="button" class:on={meshMode === "wire"} onclick={() => { meshMode = "wire"; markDirtyFn?.(); }}>Wire</button>
            <button type="button" class:on={meshMode === "off"} onclick={() => { meshMode = "off"; markDirtyFn?.(); }}>Off</button>
          </div>
        </div>

        <div class="dd-field">
          <div class="dd-row">
            <span>Map Accumulation</span>
            <span class="mono">{voxelGrowMode ? "Grow (150k)" : historyFrames === 1 ? "Live (1f)" : `${historyFrames} frames`}</span>
          </div>
          <div class="seg" role="radiogroup" aria-label="Accumulation frames" data-depth-history>
            <button type="button" class:on={!voxelGrowMode && historyFrames === 1} onclick={() => { voxelGrowMode = false; historyFrames = 1; rebuildAccumulatedCloud(); }}>Live</button>
            <button type="button" class:on={!voxelGrowMode && historyFrames === 25} onclick={() => { voxelGrowMode = false; historyFrames = 25; rebuildAccumulatedCloud(); }}>25f</button>
            <button type="button" class:on={!voxelGrowMode && historyFrames === 60} onclick={() => { voxelGrowMode = false; historyFrames = 60; rebuildAccumulatedCloud(); }}>60f</button>
            <button type="button" class:on={voxelGrowMode} data-depth-grow onclick={() => { voxelGrowMode = true; rebuildAccumulatedCloud(); }}>Grow</button>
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
            <span class="mono">{frameOverride === "auto" ? `Auto (${detectedFrame ?? "—"})` : frameOverride}</span>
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
            {hasDepthStream || hasMapStream ? "Streaming" : "—"}
          </span>
        </div>
        <div class="dd-kv mono">
          <span>Surface Mesh</span><b data-depth-stat-mesh>{hasDepthStream || hasMapStream || meshTriCount > 0 ? `${meshTriCount.toLocaleString()} tris` : "—"}</b>
          <span>Depth Cloud</span><b data-depth-stat-pts>{hasDepthStream || hasMapStream || depthPointCount > 0 ? depthPointCount.toLocaleString() : "—"}</b>
          <span>Last Frame</span><b>{hasDepthStream || hasMapStream || lastFramePoints > 0 ? lastFramePoints.toLocaleString() : "—"}</b>
          <span>Map Landmarks</span><b data-depth-stat-map>{hasMapStream || mapLandmarkCount > 0 ? mapLandmarkCount.toLocaleString() : "—"}</b>
          <span>Keyframes</span><b data-depth-stat-kfs>{hasMapStream || keyframeCount > 0 ? keyframeCount.toLocaleString() : "—"}</b>
          <span>Depth Source</span><b data-depth-stat-source>{depthSourceLabel ?? "—"}</b>
          <span>Depth Rate</span><b data-depth-stat-rate>{depthFps ? `${depthFps.toFixed(1)} fps` : "—"}</b>
          <span>Depth Span</span><b data-depth-stat-span>{depthKind === "relative" ? "Relative" : observedRangeM ? `${observedRangeM[0].toFixed(2)}–${observedRangeM[1].toFixed(2)} m` : "—"}</b>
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
      border-top: 1px solid var(--glass-border);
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
    background: var(--bg);
  }
  .depth-stage.is-split {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 1px;
    background: var(--glass-border);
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
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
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
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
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
    border-radius: var(--r);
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
    border-radius: var(--r);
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
    border-radius: var(--r);
    backdrop-filter: blur(8px);
  }
  .overlay-pane .depth-hud .faint {
    color: #cbd5e1;
  }
  .legend-grad {
    width: 112px;
    height: 8px;
    border-radius: 99px;
    border: 1px solid var(--glass-border);
  }
  .cloud-pane {
    position: relative;
    flex: 1 1 0;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    background: var(--bg);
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
    border-radius: var(--r);
    background: var(--glass);
    border: 1px solid var(--glass-border-strong);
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
    border-radius: var(--r);
    background: color-mix(in srgb, var(--glass) 90%, transparent);
    border: 1px solid var(--glass-border);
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
    border-radius: var(--r);
    overflow: hidden;
    background: var(--glass);
    border: 1px solid var(--glass-border-strong);
    box-shadow: 0 10px 24px rgba(0, 0, 0, 0.35);
    z-index: 4;
  }
  .pip-hdr {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px;
    font-size: 11px;
    border-bottom: 1px solid var(--glass-border);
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
    border-left: 1px solid var(--glass-border);
    background: var(--glass);
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .dd-sec {
    padding: 9px 10px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--inset);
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
  .dd-chk-inline {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 10.5px;
    color: var(--fg-muted);
    cursor: pointer;
    user-select: none;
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
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--glass);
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
  .m-hover-chip.is-freehand {
    border-color: rgba(148, 163, 184, 0.35);
    color: #94a3b8;
  }
  .m-glyph {
    font-size: 11px;
    line-height: 1;
    font-weight: 700;
  }
  .m-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    flex-shrink: 0;
    display: inline-block;
  }
  .md-snap-pill {
    border: 1px solid rgba(148, 163, 184, 0.38);
    background: rgba(15, 23, 42, 0.65);
    color: #94a3b8;
    border-radius: 999px;
    padding: 1px 7px;
    font-size: 9.5px;
    font-weight: 700;
    cursor: pointer;
    white-space: nowrap;
  }
  .md-snap-pill.is-on {
    border-color: rgba(16, 185, 129, 0.72);
    background: rgba(16, 185, 129, 0.16);
    color: #6ee7b7;
  }
  .md-snap-pill.is-shift {
    border-color: rgba(148, 163, 184, 0.65);
    background: rgba(148, 163, 184, 0.18);
    color: #cbd5e1;
  }
  .md-sub-hint {
    font-size: 9.5px;
    color: var(--fg-muted);
    line-height: 1.25;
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
  .md-act {
    border: 1px solid var(--glass-border);
    background: var(--glass);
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
    border: 1px solid var(--glass-border);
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
