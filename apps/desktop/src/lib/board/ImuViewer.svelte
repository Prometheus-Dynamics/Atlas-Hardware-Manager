<script lang="ts">
  import { watchGlContext } from "../vision/glContext";
  import { loadThree, loadOrbitControls, loadStudioScene } from "../3d/load";
  // Real 3D WebGL IMU Orientation Viewer:
  // - Loads the CAD `raze-case.glb` + optical lens assembly via Three.js (`RoomEnvironment`, PBR,
  //   soft shadow floor, OrbitControls). No dropdown clutter on Raze boards!
  // - Uses hardware-verified Lemnos `orientation/1` (`quaternion.{w,x,y,z}`, `roll`/`pitch`/`yaw`
  //   with automatic rad->deg handling) and `imu` (`acceleration.{x,y,z}`, `angular_rate.{x,y,z}`)
  //   in board coordinates. Only the CAD model needs a fixed rotation.
  import { onMount, untrack } from "svelte";
  import { subscribeFast, type FastTelemetry } from "../stores/app.svelte";
  import { followBoardRing } from "../led/liveRing";
  import { prefs } from "../stores/prefs.svelte";
  import type { BoardDevice } from "./types";
  import {
    type MahonyState,
    type Quat,
    FusedView,
    RAZE_MODEL_IN_BOARD,
    createMahonyState,
    euler,
    fromEulerDeg,
    fromGravity,
    headingOffset,
    MAX_DT,
    mahonyStep,
    multiply,
    normalize,
    settle,
    slerp,
    DRAW_DEADBAND_RAD,
    DRAW_TAU_S,
    angleBetween,
  } from "./attitude";

  let {
    boardId = "",
    isRaze = false,
    model,
    hardware = [],
    hasImu = false,
    stale = false,
    onCalibrate,
    calibrating = false,
    active = true,
  }: {
    boardId?: string;
    isRaze?: boolean;
    model?: "raze" | "systemcore" | "board";
    hardware?: BoardDevice[];
    hasImu?: boolean;
    /** The board's link is stale: its last hardware snapshot is not a reading now. */
    stale?: boolean;
    onCalibrate?: () => void;
    calibrating?: boolean;
    active?: boolean;
  } = $props();

  let webglFailed = $state(false);
  let hasLiveSignal = $state(false);
  /** The view has drawn a reading: from then on it stays, its one WebGL context kept, and a quiet stream shows it
   *  stale (the last pose, dimmed) instead of taking the view away and making a new context when samples return. */
  let everLive = $state(false);
  const shown = $derived(hasImu || hasLiveSignal || everLive);
  const quiet = $derived(everLive && !hasLiveSignal);
  let rateHz = $state(0);
  let sourceKind = $state<"fused" | "euler" | "mahony" | "tilt" | "standby">("standby");
  /** The board gives a heading (a quaternion or Euler angles); gravity and gyro alone give none. */
  let headingKnown = false;
  /** When the newest sample arrived (`performance.now()`, ms): a frame repeating the last sample does not count. */
  let lastSampledUs: number | undefined;
  let frameArrivedAt = 0;
  const LIVE_WINDOW_MS = 2000;

  let hostEl = $state<HTMLDivElement | null>(null);
  let fallbackCanvas = $state<HTMLCanvasElement | null>(null);
  let rollEl = $state<HTMLElement | null>(null);
  let pitchEl = $state<HTMLElement | null>(null);
  let yawEl = $state<HTMLElement | null>(null);

  // Mutable high-frequency state outside Svelte reactivity so 30-60 Hz updates cost zero DOM diffs.
  let targetQuat: Quat = [1, 0, 0, 0];
  let displayQuat: Quat = [1, 0, 0, 0];
  let fusedView: FusedView | null = null;
  let yawZero: Quat = [1, 0, 0, 0];
  let rawQuat: Quat = [1, 0, 0, 0];
  let lastSamplePerfMs = 0;
  let lastSampleMs = 0;
  /** Samples taken in so far, on the readout (`data-samples`): the rate the feed is delivered at, measured where it is drawn. */
  let samplesIn = 0;
  let fastStreamActive = false;
  let sampleTimes: number[] = [];
  /** Wall-clock delivery timestamps (`performance.now()`, ms) of distinct sample arrivals (ignoring intra-batch loops). */
  let arrivalTimes: number[] = [];
  // The last raw accelerometer/gyro sample fused: the board's fast topic is published again with no new sample
  // (every 250 ms of quiet), and fusing that same sample twice would integrate its rate twice and count it twice.
  let lastInput = "";
  let resetOrbitFn: (() => void) | null = null;
  let invalidateFn: (() => void) | null = null;
  let syncActiveFn: (() => void) | null = null;
  let resizeThreeFn: (() => void) | null = null;
  let applyQualityFn: (() => void) | null = null;
  let invalidate2dFn: (() => void) | null = null;
  /** The time of the view's newest frame (`performance.now()`, ms). */
  let frameAt = 0;
  /** The gyro of the last sample fused (rad/s). */
  let lastGyroIn: [number, number, number] | null = null;
  /** Stationary gyro bias & stillness dwell state for fallback client-side Mahony fusion. */
  let mahonyState: MahonyState = createMahonyState();
  /** Where the view's goal was (IMU frame) when the newest sample came, and the goal it last drew. */
  let glideFrom: Quat | null = null;
  let shownRaw: Quat | null = null;
  /** Cached glide period (s), recomputed only when new samples arrive (zero per-frame array allocations). */
  let cachedGlidePeriod = 0.033;

  /** The source's sample period in seconds: the median gap between its last samples' own stamps (0.033 before
   *  there are two). */
  function samplePeriod(): number {
    if (sampleTimes.length < 3) return 0.033;
    const gaps = sampleTimes.slice(1).map((t, i) => (t - (sampleTimes[i] ?? t)) / 1000).sort((a, b) => a - b);
    return Math.min(MAX_DT, Math.max(0.005, gaps[Math.floor(gaps.length / 2)] ?? 0.033));
  }

  /** Median wall-clock gap between distinct arrivals (s): matches `samplePeriod()` when packets arrive steadily,
   *  and widens automatically when high-rate updates arrive in batches under load so the viewer glides smoothly
   *  across the batch interval instead of jumping in 20 ms and holding still until the next batch. */
  function recomputeGlidePeriod(): number {
    const base = samplePeriod();
    if (arrivalTimes.length < 3) {
      cachedGlidePeriod = base;
      return base;
    }
    const gaps = arrivalTimes.slice(1).map((t, i) => (t - (arrivalTimes[i] ?? t)) / 1000).sort((a, b) => a - b);
    const arrival = Math.min(0.25, Math.max(0.005, gaps[Math.floor(gaps.length / 2)] ?? base));
    cachedGlidePeriod = Math.min(MAX_DT, Math.max(base, arrival));
    return cachedGlidePeriod;
  }

  function ingestImu(imu: FastTelemetry["imu"], tsMs: number, sampledUs?: number) {
    // Live while new samples come. A sample is new by the time the board took it (`imu_sample_us`): between samples
    // Atlas sends the last reading again (every 250 ms on a quiet board) with its old time, and a board at rest or
    // a filtered output can hold the very same value for seconds while live. Once a board's frames carry that time,
    // a frame without it (the full read's, once a second) is no news; a board whose frames never carry it (a hosted
    // board's own fast topic, which Atlas passes on only when that board's stamp moves) has each frame new.
    const carries = Boolean(imu.quat || imu.euler || imu.accel);
    const fresh = carries && (sampledUs === undefined ? lastSampledUs === undefined : sampledUs !== lastSampledUs);
    if (sampledUs !== undefined) lastSampledUs = sampledUs;
    if (!fresh) return;
    frameArrivedAt = performance.now();
    hasLiveSignal = true;
    everLive = true;
    let next: Quat | null = null;
    headingKnown = imu.quat !== null || imu.euler !== null;
    if (imu.quat) {
      // Priority 1: Lemnos `orientation/1` fused quaternion (board frame -> world z-up).
      next = normalize(imu.quat);
      sourceKind = "fused";
    } else if (imu.euler) {
      // Priority 2: Board-fused Euler angles (`lemnos.orientation` roll/pitch/yaw).
      next = fromEulerDeg(imu.euler[0], imu.euler[1], imu.euler[2]);
      sourceKind = imu.euler_fused ? "fused" : "euler";
    } else if (imu.accel && imu.gyro) {
      // Priority 3: Fallback client-side Mahony ONLY when board publishes neither quat nor Euler.
      const input = `${imu.accel.join(",")}|${imu.gyro.join(",")}`;
      if (input === lastInput) return;
      lastInput = input;
      const dt = lastSampleMs > 0 ? (tsMs - lastSampleMs) / 1000 : 0.033;
      // The rate over the step from the last sample to this one: the mean of the two samples' rates (the rate
      // is taken as changing evenly between them). This sample's rate alone, over a 250 ms step at 4 Hz, turned
      // the attitude the new way for the whole step at a reversal, and the accelerometer then pulled it back.
      const g = imu.gyro;
      const prev = lastGyroIn ?? g;
      const rate: [number, number, number] = [(g[0] + prev[0]) / 2, (g[1] + prev[1]) / 2, (g[2] + prev[2]) / 2];
      lastGyroIn = g;
      next =
        lastSampleMs === 0
          ? fromGravity(imu.accel[0], imu.accel[1], imu.accel[2])
          : mahonyStep(rawQuat, rate, imu.accel, dt, mahonyState, g);
      sourceKind = "mahony";
    } else if (imu.accel) {
      next = fromGravity(imu.accel[0], imu.accel[1], imu.accel[2]);
      sourceKind = "tilt";
    }
    if (!next) return;
    if (headingKnown && imu.gyro) {
      fusedView ??= new FusedView();
      next = fusedView.sample(next, imu.gyro, sampledUs === undefined ? tsMs : sampledUs / 1000);
    } else {
      fusedView = null;
    }

    // Enforce shortest-path quaternion hemisphere continuity (q and -q represent the same rotation).
    const dotPrev =
      next[0] * rawQuat[0] + next[1] * rawQuat[1] + next[2] * rawQuat[2] + next[3] * rawQuat[3];
    if (dotPrev < 0) {
      next = [-next[0], -next[1], -next[2], -next[3]];
    }

    // Deduplicate repeated snapshots from 30 Hz fast-polling when the board itself publishes at 4 Hz:
    // resetting lastSamplePerfMs on an unchanged quaternion causes sawtooth snap-back jitter!
    // What moves the view: the first sample, then a different one.
    const changed =
      samplesIn === 0 ||
      Math.abs(next[0] - rawQuat[0]) > 1e-5 ||
      Math.abs(next[1] - rawQuat[1]) > 1e-5 ||
      Math.abs(next[2] - rawQuat[2]) > 1e-5 ||
      Math.abs(next[3] - rawQuat[3]) > 1e-5;

    if (!changed) {
      return;
    }

    // Glide from where the view was when this sample arrived to `next` over one sample period (see `stepLoop`).
    glideFrom = shownRaw ?? next;
    rawQuat = next;
    targetQuat = multiply(yawZero, next);
    lastSampleMs = tsMs;
    samplesIn += 1;
    const perfNow = performance.now();
    lastSamplePerfMs = perfNow;
    const prevArrival = arrivalTimes[arrivalTimes.length - 1];
    if (prevArrival === undefined || perfNow - prevArrival >= 5) {
      arrivalTimes.push(perfNow);
      while (arrivalTimes.length > 16 || (arrivalTimes.length > 0 && perfNow - (arrivalTimes[0] ?? perfNow) > 2000)) {
        arrivalTimes.shift();
      }
    }

    // The rate is counted on the samples' own stamps (when the app published each one), not on when they reached
    // the page: frames that arrive bunched (a page busy loading) would otherwise read hundreds of hertz.
    const now = tsMs;
    sampleTimes.push(now);
    while (sampleTimes.length > 0 && now - (sampleTimes[0] ?? now) > 2000) sampleTimes.shift();
    if (sampleTimes.length >= 2) {
      const first = sampleTimes[0] ?? now;
      const last = sampleTimes[sampleTimes.length - 1] ?? now;
      const span = (last - first) / 1000;
      rateHz = span > 0.08 ? Math.round((sampleTimes.length - 1) / span) : 0;
    }
    recomputeGlidePeriod();
    invalidateFn?.();
    invalidate2dFn?.();
  }

  // Fallback feed from 1 Hz `hardware` prop — ONLY used until `board_fast:<id>` arrives so 1 Hz
  // updates never interfere with or clobber the 30 Hz live stream.
  $effect(() => {
    if (fastStreamActive || stale) return;
    const flat: Record<string, { v: number; unit: string }> = {};
    for (const dev of hardware) {
      for (const r of dev.readings) {
        if (r.number !== null && Number.isFinite(r.number)) {
          flat[r.name.toLowerCase()] = { v: r.number, unit: (r.unit ?? "").toLowerCase() };
        }
      }
    }
    const pick = (...names: string[]) => {
      for (const n of names) {
        if (flat[n] !== undefined) return flat[n];
      }
      return undefined;
    };
    const qw = pick("quaternion.w", "qw", "quat_w", "orientation.w");
    const qx = pick("quaternion.x", "qx", "quat_x", "orientation.x");
    const qy = pick("quaternion.y", "qy", "quat_y", "orientation.y");
    const qz = pick("quaternion.z", "qz", "quat_z", "orientation.z");
    const q = qw && qx && qy && qz ? ([qw.v, qx.v, qy.v, qz.v] as Quat) : null;

    const ax = pick("acceleration.x", "accel_x", "accel.x", "ax");
    const ay = pick("acceleration.y", "accel_y", "accel.y", "ay");
    const az = pick("acceleration.z", "accel_z", "accel.z", "az");
    const a = ax && ay && az ? ([ax.v, ay.v, az.v] as [number, number, number]) : null;

    const gx = pick("angular_rate.x", "gyro_x", "gyro.x", "gx");
    const gy = pick("angular_rate.y", "gyro_y", "gyro.y", "gy");
    const gz = pick("angular_rate.z", "gyro_z", "gyro.z", "gz");
    const gScale = gx?.unit.includes("deg") || gx?.unit.includes("°") ? Math.PI / 180 : 1;
    const g = gx && gy && gz ? ([gx.v * gScale, gy.v * gScale, gz.v * gScale] as [number, number, number]) : null;

    const r = pick("roll", "roll_rad", "roll_deg", "orientation.roll");
    const p = pick("pitch", "pitch_rad", "pitch_deg", "orientation.pitch");
    const y = pick("yaw", "yaw_rad", "yaw_deg", "heading", "orientation.yaw");
    let e: [number, number, number] | null = null;
    if (r && p && y) {
      const rad = r.unit.includes("rad") || p.unit.includes("rad") || y.unit.includes("rad");
      const k = rad ? 180 / Math.PI : 1;
      e = [r.v * k, p.v * k, y.v * k];
    }
    if (q || a || e) {
      ingestImu({ quat: q, accel: a, gyro: g, mag: null, euler: e }, Date.now());
    }
  });

  // Direct 30 Hz subscription (bypasses Svelte reactive tree completely).
  $effect(() => {
    if (!boardId) return;
    fastStreamActive = false;
    lastSampledUs = undefined;
    mahonyState = createMahonyState();
    fusedView = null;
    lastSampleMs = 0;
    lastGyroIn = null;
    lastInput = "";
    sampleTimes = [];
    arrivalTimes = [];
    cachedGlidePeriod = 0.033;
    return subscribeFast(boardId, (frame) => {
      if (!frame.live) return;
      if (frame.imu.quat || frame.imu.euler || frame.imu.accel) {
        fastStreamActive = true;
      }
      ingestImu(frame.imu, frame.ts_ms, frame.imu_sample_us ?? undefined);
    });
  });

  function zeroHeading() {
    yawZero = headingOffset(rawQuat);
    targetQuat = multiply(yawZero, rawQuat);
    invalidateFn?.();
    invalidate2dFn?.();
  }

  function resetView() {
    yawZero = [1, 0, 0, 0];
    targetQuat = rawQuat;
    resetOrbitFn?.();
    invalidateFn?.();
    invalidate2dFn?.();
  }

  // Keep-alive pause/resume when parent tab toggles `active` (0% CPU/GPU while hidden, < 5 ms resume).
  $effect(() => {
    const isAct = active;
    syncActiveFn?.();
    if (isAct) {
      resizeThreeFn?.();
      invalidateFn?.();
      invalidate2dFn?.();
    }
  });

  $effect(() => {
    void prefs.quality3d;
    applyQualityFn?.();
    invalidateFn?.();
  });

  onMount(() => {
    let lastHudAt = -1;
    let lookedAt = performance.now();
    const hudTimer = window.setInterval(() => {
      if (document.hidden) return;
      // No frame for a while: the view is no longer live, and its angles say so. A page that was itself busy (drawing
      // this view in software takes seconds) has not yet been given what arrived meanwhile, so it looks again first.
      const now = performance.now();
      const busy = now - lookedAt > 500;
      lookedAt = now;
      if (busy && hasLiveSignal) {
        // Main thread was stalled (e.g. software WebGL under heavy load); give queued frames a
        // brief drain window before declaring the stream stale on the very next 80 ms tick.
        frameArrivedAt = Math.max(frameArrivedAt, now - (LIVE_WINDOW_MS - 600));
      }
      if (hasLiveSignal && !busy && now - frameArrivedAt > LIVE_WINDOW_MS) {
        hasLiveSignal = false;
        rateHz = 0;
        sourceKind = "standby";
        lastHudAt = -1;
      }
      if (!active) return;
      if (frameAt === lastHudAt && lastHudAt >= 0) return;
      lastHudAt = frameAt;
      const ang = euler(displayQuat);
      if (rollEl) {
        rollEl.textContent = hasLiveSignal ? `${ang.roll.toFixed(1)}°` : "—";
        // When the angles shown were drawn (the view's frame time, ms): what the readout's motion is timed by.
        rollEl.dataset.at = frameAt.toFixed(1);
        rollEl.dataset.samples = String(samplesIn);
      }
      if (pitchEl) pitchEl.textContent = hasLiveSignal ? `${ang.pitch.toFixed(1)}°` : "—";
      if (yawEl) yawEl.textContent = hasLiveSignal && headingKnown ? `${ang.yaw.toFixed(1)}°` : "—";
    }, 80);

    return () => {
      clearInterval(hudTimer);
    };
  });

  // Mount Three.js whenever `hostEl` appears (handles `hasImu` transitioning false -> true after initial board read).
  $effect(() => {
    const el = hostEl;
    if (!el || webglFailed) return;
    let gone = false;
    let stopThree = () => {};

    void (async () => {
      try {
        const THREE = await loadThree();
        const { OrbitControls } = await loadOrbitControls();
        const { createStudioLighting, disposeStudioObject, loadRazeCameraMesh, loadSystemcoreMesh, setRazeRingPixels } = await loadStudioScene();
        if (gone || hostEl !== el) return;

        const resolvedModel = untrack(() => model ?? (isRaze ? "raze" : "board"));
        const isSystemcore = resolvedModel === "systemcore";
        const initQuality = untrack(() => prefs.quality3d);

        const dprCap = initQuality === "low" ? 1 : 1.5;
        const renderer = new THREE.WebGLRenderer({ antialias: initQuality !== "low", alpha: true, powerPreference: "high-performance" });
        const gl = renderer.getContext();
        const glRenderer = String(gl?.getParameter(gl.RENDERER) ?? "");
        const isSoftGl = /swiftshader|llvmpipe|software|mesa offscreen/i.test(glRenderer);
        const effQuality = isSoftGl ? "low" : initQuality;
        renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, isSoftGl ? 1 : dprCap));
        el.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        const teardown: (() => void)[] = [];
        let freed = false;

        const studio = createStudioLighting(scene, renderer, {
          scale: isSystemcore ? 0.22 : 0.12,
          groundY: isSystemcore ? -0.055 : -0.042,
          center: [0, 0, 0],
          quality: effQuality,
          exposure: 1.08,
          envIntensity: 0.9,
          showGround: true,
          groundSize: isSystemcore ? 0.75 : 0.45,
          shadowExtent: isSystemcore ? 0.14 : 0.075,
          shadowMapSize: effQuality === "high" ? 1024 : 512,
          shadowOpacity: 0.38,
          gridOpacity: 0.36,
          maxPixelRatio: isSoftGl ? 1 : dprCap,
        });
        teardown.push(() => studio.dispose());

        stopThree = () => {
          if (freed) return;
          freed = true;
          invalidateFn = null;
          syncActiveFn = null;
          resizeThreeFn = null;
          applyQualityFn = null;
          resetOrbitFn = null;
          for (const undo of teardown.splice(0)) undo();
          disposeStudioObject(scene);
          renderer.dispose();
          renderer.forceContextLoss();
          renderer.domElement.remove();
        };

        const camera = new THREE.PerspectiveCamera(32, 1, 0.005, 2.5);
        const VIEW_FROM = new THREE.Vector3(0.075, 0.07, 0.11).normalize();
        const FIT_RADIUS = isSystemcore ? 0.078 : 0.042;

        // World z-up mapped onto Three.js y-up via -90° about X (exact match with hardware frame).
        const board = new THREE.Group();
        const world = new THREE.Group();
        world.quaternion.setFromAxisAngle(new THREE.Vector3(1, 0, 0), -Math.PI / 2);
        world.add(board);
        scene.add(world);

        const axisLen = isSystemcore ? 0.095 : 0.052;
        const headLen = isSystemcore ? 0.014 : 0.008;
        const headWid = isSystemcore ? 0.009 : 0.005;
        board.add(new THREE.ArrowHelper(new THREE.Vector3(1, 0, 0), new THREE.Vector3(), axisLen, 0xef4444, headLen, headWid));
        board.add(new THREE.ArrowHelper(new THREE.Vector3(0, 1, 0), new THREE.Vector3(), axisLen, 0x10b981, headLen, headWid));
        board.add(new THREE.ArrowHelper(new THREE.Vector3(0, 0, 1), new THREE.Vector3(), axisLen, 0xf59e0b, headLen, headWid));

        const addSensorFallback = () => {
          const pcb = new THREE.Mesh(
            new THREE.BoxGeometry(0.055, 0.042, 0.012),
            new THREE.MeshPhysicalMaterial({ color: 0x261f22, roughness: 0.4, metalness: 0.25, clearcoat: 0.3 }),
          );
          pcb.castShadow = true;
          pcb.receiveShadow = true;
          const ic = new THREE.Mesh(
            new THREE.BoxGeometry(0.016, 0.016, 0.005),
            new THREE.MeshStandardMaterial({ color: 0xe5484d, roughness: 0.3, metalness: 0.7 }),
          );
          ic.position.z = 0.007;
          board.add(pcb, ic);
        };

        let liveRazeMesh: InstanceType<typeof THREE.Group> | null = null;
        if (resolvedModel === "raze") {
          const razeMesh = await loadRazeCameraMesh({
            includeLensAssembly: true,
            edgeLines: effQuality !== "low",
            diffuserColor: 0xe5484d,
            diffuserIntensity: 0.5,
          });
          if (gone || !hostEl) return;
          const [w, x, y, z] = RAZE_MODEL_IN_BOARD;
          razeMesh.quaternion.set(x, y, z, w);
          board.add(razeMesh);
          liveRazeMesh = razeMesh;
        } else if (resolvedModel === "systemcore") {
          const scMesh = await loadSystemcoreMesh({
            edgeLines: effQuality !== "low",
          });
          if (gone || !hostEl) return;
          board.add(scMesh);
        } else {
          addSensorFallback();
        }

        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.dampingFactor = 0.12;
        controls.enablePan = false;
        controls.rotateSpeed = 0.85;
        controls.target.set(0, 0, 0);

        let fit = 0.12;
        let moved = false;
        let dirty = true;
        let isOrbiting = false;
        let raf = 0;
        let inView = true;
        let lastFrameTime = performance.now();
        let lastGpuRenderMs = 0;
        // Software WebGL (SwiftShader/llvmpipe) renders on CPU; pace GPU draws to ~22 FPS so the
        // main thread stays responsive while SLERP + telemetry keep running smoothly at 60 Hz.
        const minRenderGapMs = isSoftGl ? 45 : 0;
        let lastCssW = 0;
        let lastCssH = 0;

        const qThree = new THREE.Quaternion();
        const prevRenderedQuat = new THREE.Quaternion(Number.NaN, 0, 0, 0);
        const prevCamPos = new THREE.Vector3();

        // Nothing is drawn while the context is lost; once it is back, the view draws again (`glContext.ts`).
        let glLost = false;
        const wantRun = () => !gone && !freed && !glLost && active && inView && !document.hidden;
        function stepLoop(now: number) {
          raf = 0;
          if (!wantRun()) return;
          const dt = Math.min(0.05, Math.max(0.001, (now - lastFrameTime) / 1000));
          lastFrameTime = now;
          frameAt = now;
          // Low-latency critically-damped SLERP:
          // - At real-time IMU rates (>= 12 Hz, period <= 80 ms, e.g. 30-50 Hz Raze), track `rawQuat` directly
          //   with a tight 16 ms time constant — ZERO full-period lookbehind lag!
          // - Only on ultra-slow legacy feeds (<= 10 Hz, e.g. 4 Hz controller), monotonically glide across the
          //   inter-sample gap so the 3D view never freezes for >200 ms between sparse samples.
          const LIVE_TRACK_TAU_S = 0.016;
          const ageSec = lastSamplePerfMs > 0 ? Math.max(0, (now - lastSamplePerfMs) / 1000) : 0;
          const period = cachedGlidePeriod;
          const useSlowGlide = period > 0.08 && glideFrom !== null;
          const glideDone = !useSlowGlide || ageSec >= period;
          const predictedRaw = useSlowGlide
            ? slerp(glideFrom!, rawQuat, Math.min(1, ageSec / period))
            : rawQuat;
          shownRaw = predictedRaw;
          const goal = hasLiveSignal ? multiply(yawZero, predictedRaw) : targetQuat;
          // The drawn pose only: the readings are not smoothed. Sensor noise at rest moves the goal inside the
          // dead-band, which the drawing holds still through.
          const tau = useSlowGlide ? Math.min(DRAW_TAU_S, 0.022) : LIVE_TRACK_TAU_S;
          const alpha = 1 - Math.exp(-dt / tau);
          displayQuat = settle(displayQuat, goal, alpha, DRAW_DEADBAND_RAD);

          // Check hemisphere-invariant convergence to `goal` so rAF stops completely when idle.
          const dotGoal =
            displayQuat[0] * goal[0] +
            displayQuat[1] * goal[1] +
            displayQuat[2] * goal[2] +
            displayQuat[3] * goal[3];
          const sgn = dotGoal < 0 ? -1 : 1;
          const qDist = Math.hypot(
            displayQuat[0] - sgn * goal[0],
            displayQuat[1] - sgn * goal[1],
            displayQuat[2] - sgn * goal[2],
            displayQuat[3] - sgn * goal[3],
          );
          if (glideDone && qDist < 1e-5) {
            displayQuat = goal;
          }

          qThree.set(displayQuat[1], displayQuat[2], displayQuat[3], displayQuat[0]);
          const quatChanged =
            !Number.isFinite(prevRenderedQuat.x) || 1 - Math.abs(prevRenderedQuat.dot(qThree)) > 1e-8;
          prevCamPos.copy(camera.position);
          controls.update();
          const camMoved = prevCamPos.distanceToSquared(camera.position) > 1e-10;
          if (dirty || quatChanged || camMoved) {
            if (dirty || minRenderGapMs === 0 || now - lastGpuRenderMs >= minRenderGapMs) {
              board.quaternion.copy(qThree);
              prevRenderedQuat.copy(qThree);
              dirty = false;
              lastGpuRenderMs = now;
              renderer.render(scene, camera);
            }
          }

          const held = angleBetween(displayQuat, goal) <= DRAW_DEADBAND_RAD;
          const needMore = dirty || !glideDone || !held || isOrbiting || camMoved;
          // Asked for only when nothing has asked yet: the controls' "change" during update() above asks through
          // `schedule`, and a second request here ran a second loop after every pass the camera moved.
          if (needMore && !raf && wantRun()) {
            raf = requestAnimationFrame(stepLoop);
          }
        }
        const schedule = () => {
          if (!raf && wantRun()) {
            lastFrameTime = performance.now() - 16;
            raf = requestAnimationFrame(stepLoop);
          }
        };
        const invalidate = () => {
          dirty = true;
          schedule();
        };
        invalidateFn = invalidate;

        applyQualityFn = () => {
          const nextQ = isSoftGl ? "low" : prefs.quality3d;
          studio.setQuality(nextQ);
          renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, nextQ === "low" ? 1 : 1.5));
          invalidate();
        };

        // Drive the 3D Raze camera's 16-LED ring live from board_fast.ring_pixels / led.status
        const ringBoardId = untrack(() => boardId);
        if (liveRazeMesh && ringBoardId) {
          const meshRef = liveRazeMesh;
          teardown.push(
            followBoardRing(ringBoardId, (snap) => {
              if (gone || freed) return;
              if (setRazeRingPixels(meshRef, snap.pixels)) {
                invalidate();
              }
            }),
          );
        }

        controls.addEventListener("start", () => {
          moved = true;
          isOrbiting = true;
          invalidate();
        });
        controls.addEventListener("change", () => {
          invalidate();
        });
        controls.addEventListener("end", () => {
          isOrbiting = false;
          invalidate();
        });
        const home = () => {
          moved = false;
          camera.position.copy(VIEW_FROM).multiplyScalar(fit);
          camera.lookAt(0, 0, 0);
          controls.update();
          invalidate();
        };
        resetOrbitFn = home;
        renderer.domElement.addEventListener("dblclick", home);
        renderer.domElement.style.cursor = "grab";

        const resize = () => {
          if (!hostEl) return;
          const w = hostEl.clientWidth;
          const h = hostEl.clientHeight;
          if (w <= 0 || h <= 0) return;
          if (w === lastCssW && h === lastCssH) return;
          lastCssW = w;
          lastCssH = h;
          renderer.setSize(w, h, false);
          camera.aspect = w / h;
          const vertical = (camera.fov * Math.PI) / 180;
          const horizontal = 2 * Math.atan(Math.tan(vertical / 2) * camera.aspect);
          const before = fit;
          fit = FIT_RADIUS / Math.sin(Math.min(vertical, horizontal) / 2);
          controls.minDistance = fit * 0.45;
          controls.maxDistance = fit * 3;
          if (moved) camera.position.multiplyScalar(fit / before);
          else camera.position.copy(VIEW_FROM).multiplyScalar(fit);
          camera.lookAt(0, 0, 0);
          camera.updateProjectionMatrix();
          controls.update();
          invalidate();
        };
        resizeThreeFn = resize;
        const ro = new ResizeObserver(resize);
        ro.observe(hostEl);
        resize();

        const syncRun = () => {
          if (wantRun()) {
            invalidate();
          } else if (raf) {
            cancelAnimationFrame(raf);
            raf = 0;
          }
        };
        syncActiveFn = syncRun;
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
            dirty = true;
            syncRun();
          },
        });
        syncRun();

        teardown.push(() => {
          unwatchGl();
          cancelAnimationFrame(raf);
          raf = 0;
          ro.disconnect();
          io.disconnect();
          document.removeEventListener("visibilitychange", syncRun);
          renderer.domElement.removeEventListener("dblclick", home);
          controls.dispose();
        });
      } catch {
        stopThree();
        if (!gone) webglFailed = true;
      }
    })();

        return () => {
      gone = true;
      stopThree();
    };
  });

  $effect(() => {
    if (!webglFailed || !fallbackCanvas || !active) {
      invalidate2dFn = null;
      return;
    }
    const ctx = fallbackCanvas.getContext("2d");
    if (!ctx) return;
    let raf = 0;
    const draw2d = (now: number) => {
      raf = 0;
      if (!fallbackCanvas || !active) return;
      frameAt = now;
      displayQuat = settle(displayQuat, targetQuat, 0.32, DRAW_DEADBAND_RAD);
      const dot =
        displayQuat[0] * targetQuat[0] +
        displayQuat[1] * targetQuat[1] +
        displayQuat[2] * targetQuat[2] +
        displayQuat[3] * targetQuat[3];
      const sgn = dot < 0 ? -1 : 1;
      const dist = Math.hypot(
        displayQuat[0] - sgn * targetQuat[0],
        displayQuat[1] - sgn * targetQuat[1],
        displayQuat[2] - sgn * targetQuat[2],
        displayQuat[3] - sgn * targetQuat[3],
      );
      if (dist < 1e-6) displayQuat = targetQuat;

      const w = fallbackCanvas.width;
      const h = fallbackCanvas.height;
      ctx.clearRect(0, 0, w, h);
      const ang = euler(displayQuat);
      ctx.save();
      ctx.translate(w / 2, h / 2);
      ctx.rotate((ang.roll * Math.PI) / 180);
      ctx.strokeStyle = "#e5484d";
      ctx.lineWidth = 2;
      ctx.strokeRect(-48, -32, 96, 64);
      ctx.fillStyle = "rgba(229, 72, 77, 0.14)";
      ctx.fillRect(-48, -32, 96, 64);
      ctx.restore();
      if (dist >= 1e-6) {
        raf = requestAnimationFrame(draw2d);
      }
    };
    const wake = () => {
      if (!raf && active) raf = requestAnimationFrame(draw2d);
    };
    invalidate2dFn = wake;
    wake();
    return () => {
      invalidate2dFn = null;
      cancelAnimationFrame(raf);
    };
  });
</script>

<div class="imu-card" data-imu-viewer>
  <div class="imu-head">
    <b>3D Orientation</b>
    <span class="chip {hasLiveSignal ? 'ok' : 'neu'}">
      {#if hasLiveSignal}
        <span class="dot ok pulse"></span>
        {sourceKind === "fused" ? "Fused" : sourceKind === "mahony" ? "Mahony" : sourceKind === "tilt" ? "Tilt" : "Euler"}{rateHz > 0 ? ` · ${rateHz} Hz` : ""}
      {:else}
        Standby
      {/if}
    </span>
    <span class="sp"></span>
    {#if onCalibrate}
      <button type="button" class="btn sm" disabled={calibrating} onclick={onCalibrate} title="Recalibrate board IMU bias">
        {calibrating ? "Calibrating…" : "Calibrate IMU"}
      </button>
    {/if}
    <button type="button" class="btn sm quiet" onclick={zeroHeading} title="Zero yaw heading">Zero yaw</button>
    <button type="button" class="btn sm quiet" onclick={resetView} title="Reset camera orbit (or double-click)">Reset</button>
  </div>

  <div class="imu-stage">
    {#if shown}
      {#if webglFailed}
        <canvas
          bind:this={fallbackCanvas}
          width="320"
          height="260"
          class="fallback-canvas"
          class:unseen={!hasLiveSignal && !everLive}
          class:stale={quiet}
          data-stale={quiet}
        ></canvas>
      {:else}
        <div class="three-host" class:unseen={!hasLiveSignal && !everLive} class:stale={quiet} data-stale={quiet} bind:this={hostEl}></div>
      {/if}
    {/if}
    {#if !hasLiveSignal && !everLive}
      <div class="imu-unavailable" data-imu-unavailable>
        <div class="imu-unavail-title">No IMU reading</div>
      </div>
    {/if}
    {#if shown}
      <div class="imu-hint faint">Drag to orbit · Scroll to zoom · Double-click to reset</div>
    {/if}
  </div>

  {#if shown}
    <div class="imu-readouts mono">
      <div><span class="faint">Roll</span><b bind:this={rollEl}>—</b></div>
      <div><span class="faint">Pitch</span><b bind:this={pitchEl}>—</b></div>
      <div><span class="faint">Yaw</span><b bind:this={yawEl}>—</b></div>
    </div>
  {/if}
</div>

<style>
  .imu-card {
    display: flex;
    flex-direction: column;
    height: 100%;
    border: 1px solid var(--glass-border);
    border-radius: var(--r);
    background: var(--inset);
    overflow: hidden;
    min-width: 0;
  }
  .imu-head {
    display: flex;
    align-items: center;
    flex-wrap: nowrap;
    gap: 4px;
    padding: 5px 8px;
    border-bottom: 1px solid var(--hairline);
    font-size: 10.5px;
    flex: none;
    overflow: hidden;
  }
  .imu-head b,
  .imu-head :global(.btn) {
    white-space: nowrap;
    flex: none;
  }
  .imu-head :global(.chip) {
    font-size: 10px;
    padding: 0 5px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .imu-head :global(.btn.sm) {
    padding: 0 5px;
    font-size: 10.5px;
  }
  .imu-stage {
    position: relative;
    width: 100%;
    flex: 1 1 180px;
    min-height: 160px;
    background: radial-gradient(circle at 50% 42%, var(--accent-tint), transparent 72%);
  }
  .imu-unavailable {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 18px;
    text-align: center;
    font-size: 11.5px;
    line-height: 1.45;
  }
  .unseen {
    visibility: hidden;
  }
  /* The stream has gone quiet: the last pose stays, dimmed as the board page dims a stale link. */
  .stale {
    opacity: 0.72;
  }
  .imu-unavail-title {
    font-weight: 600;
    color: var(--fg);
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
    touch-action: none;
  }
  .fallback-canvas {
    width: 100%;
    height: 100%;
    display: block;
  }
  .imu-hint {
    position: absolute;
    bottom: 6px;
    right: 8px;
    font-size: 9.5px;
    pointer-events: none;
    opacity: 0.72;
  }
  .imu-readouts {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    border-top: 1px solid var(--hairline);
    font-size: 10.5px;
    flex: none;
  }
  .imu-readouts > div {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 5px;
    padding: 5px 8px;
    border-right: 1px solid var(--hairline);
    min-width: 0;
  }
  .imu-readouts > div:last-child {
    border-right: 0;
  }
</style>
