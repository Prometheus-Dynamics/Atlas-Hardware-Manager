<script lang="ts">
  import { loadThree, loadOrbitControls, loadStudioScene } from "../3d/load";
  // Real 3D WebGL IMU Orientation Viewer:
  // - Loads the CAD `raze-case.glb` + optical lens assembly via Three.js (`RoomEnvironment`, PBR,
  //   soft shadow floor, OrbitControls). No dropdown clutter on Raze boards!
  // - Uses hardware-verified Lemnos `orientation/1` (`quaternion.{w,x,y,z}`, `roll`/`pitch`/`yaw`
  //   with automatic rad->deg handling) and `imu` (`acceleration.{x,y,z}`, `angular_rate.{x,y,z}`)
  //   with `CASE_IN_IMU = [0, √½, -√½, 0]` and smooth 60 FPS SLERP (zero Svelte DOM churn).
  import { onMount } from "svelte";
  import { subscribeFast, type FastTelemetry } from "../stores/app.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import type { BoardDevice } from "./types";
  import {
    type MahonyState,
    type Quat,
    caseOrientation,
    createMahonyState,
    euler,
    fromEulerDeg,
    fromGravity,
    headingOffset,
    MAX_DT,
    mahonyStep,
    multiply,
    normalize,
    slerp,
  } from "./attitude";

  let {
    boardId = "",
    isRaze = true,
    model,
    hardware = [],
    hasImu = true,
    onCalibrate,
    calibrating = false,
  }: {
    boardId?: string;
    isRaze?: boolean;
    model?: "raze" | "systemcore" | "board";
    hardware?: BoardDevice[];
    hasImu?: boolean;
    onCalibrate?: () => void;
    calibrating?: boolean;
  } = $props();

  let webglFailed = $state(false);
  let hasLiveSignal = $state(false);
  let rateHz = $state(0);
  let sourceKind = $state<"fused" | "euler" | "mahony" | "standby">("standby");

  let hostEl = $state<HTMLDivElement | null>(null);
  let fallbackCanvas = $state<HTMLCanvasElement | null>(null);
  let rollEl = $state<HTMLElement | null>(null);
  let pitchEl = $state<HTMLElement | null>(null);
  let yawEl = $state<HTMLElement | null>(null);

  // Mutable high-frequency state outside Svelte reactivity so 30-60 Hz updates cost zero DOM diffs.
  let targetQuat: Quat = caseOrientation([1, 0, 0, 0]);
  let displayQuat: Quat = caseOrientation([1, 0, 0, 0]);
  let yawZero: Quat = [1, 0, 0, 0];
  let rawQuat: Quat = [1, 0, 0, 0];
  let latestGyro: [number, number, number] | null = null;
  let lastSamplePerfMs = 0;
  let lastSampleMs = 0;
  let fastStreamActive = false;
  let sampleTimes: number[] = [];
  // The last raw accelerometer/gyro sample fused: the board's fast topic is published again with no new sample
  // (every 250 ms of quiet), and fusing that same sample twice would integrate its rate twice and count it twice.
  let lastInput = "";
  let resetOrbitFn: (() => void) | null = null;
  /** The time of the view's newest frame (`performance.now()`, ms). */
  let frameAt = 0;
  /** The gyro of the last sample fused (rad/s). */
  let lastGyroIn: [number, number, number] | null = null;
  /** Stationary gyro bias & stillness dwell state for fallback client-side Mahony fusion. */
  let mahonyState: MahonyState = createMahonyState();
  /** Where the view's goal was (IMU frame) when the newest sample came, and the goal it last drew. */
  let glideFrom: Quat | null = null;
  let shownRaw: Quat | null = null;
  /** A source slower than this (s between samples) is shown sample to sample, never ahead of its newest one. */
  const GLIDE_ABOVE_S = 0.05;

  /** The view's smoothing time constant, in seconds: crisp stop response without overshoot. */
  const SMOOTH_S = 0.008;

  /** The source's sample period in seconds: the median gap between its last samples' own stamps (0.033 before
   *  there are two). Ahead of the newest sample the view is carried by the gyro for at most this long, so it never
   *  runs past where the next sample will put it; and a step a new sample still makes is spread over a share of it. */
  function samplePeriod(): number {
    if (sampleTimes.length < 3) return 0.033;
    const gaps = sampleTimes.slice(1).map((t, i) => (t - (sampleTimes[i] ?? t)) / 1000).sort((a, b) => a - b);
    return Math.min(MAX_DT, Math.max(0.005, gaps[Math.floor(gaps.length / 2)] ?? 0.033));
  }

  function predictQuat(base: Quat, gyro: [number, number, number] | null, ageSec: number, period: number): Quat {
    if (!gyro || ageSec <= 0) return base;
    // Up to when the next sample is due, never past it: a lookahead longer than the sample period (it was a fixed
    // 180 ms) ran ahead of each 4 Hz sample and then snapped back to it.
    const dt = Math.min(period, ageSec);
    const [gx, gy, gz] = gyro;
    const speedSq = gx * gx + gy * gy + gz * gz;
    if (speedSq < 1e-5) return base;
    const half = 0.5 * dt;
    const dq: Quat = normalize([1, gx * half, gy * half, gz * half]);
    return normalize(multiply(base, dq));
  }

  function ingestImu(imu: FastTelemetry["imu"], tsMs: number) {
    let next: Quat | null = null;
    if (imu.quat) {
      // Priority 1: Lemnos `orientation/1` fused quaternion (IMU frame -> world z-up).
      next = normalize(imu.quat);
      sourceKind = "fused";
    } else if (imu.euler) {
      // Priority 2: Board-fused Euler angles (`lemnos.orientation` roll/pitch/yaw -> zero drift!).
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
      sourceKind = "mahony";
    }
    if (!next) return;

    // Enforce shortest-path quaternion hemisphere continuity (q and -q represent the same rotation).
    const dotPrev =
      next[0] * rawQuat[0] + next[1] * rawQuat[1] + next[2] * rawQuat[2] + next[3] * rawQuat[3];
    if (dotPrev < 0) {
      next = [-next[0], -next[1], -next[2], -next[3]];
    }

    // Deduplicate repeated snapshots from 30 Hz fast-polling when the board itself publishes at 4 Hz:
    // resetting lastSamplePerfMs on an unchanged quaternion causes sawtooth snap-back jitter!
    const changed =
      !hasLiveSignal ||
      Math.abs(next[0] - rawQuat[0]) > 1e-5 ||
      Math.abs(next[1] - rawQuat[1]) > 1e-5 ||
      Math.abs(next[2] - rawQuat[2]) > 1e-5 ||
      Math.abs(next[3] - rawQuat[3]) > 1e-5;

    if (imu.gyro) {
      if (sourceKind === "mahony") {
        latestGyro = mahonyState.stationary
          ? [0, 0, 0]
          : [
              imu.gyro[0] - mahonyState.bias[0],
              imu.gyro[1] - mahonyState.bias[1],
              imu.gyro[2] - mahonyState.bias[2],
            ];
      } else {
        latestGyro = imu.gyro;
      }
    }

    if (!changed) {
      // Board stopped moving: clear any residual gyro extrapolation so the 3D view halts immediately.
      latestGyro = [0, 0, 0];
      return;
    }

    // If the angular step between consecutive samples is tiny on a fast fused stream, zero gyro lookahead
    // so coming to rest feels immediate with no trailing glide.
    const dotStep = Math.min(1, Math.abs(dotPrev));
    const stepRad = 2 * Math.acos(dotStep);
    if (sourceKind !== "mahony" && stepRad < 0.002) {
      latestGyro = [0, 0, 0];
    }

    // A slow source's view glides from where it is now to this sample over one sample period (see `stepLoop`).
    glideFrom = shownRaw ?? next;
    rawQuat = next;
    // Apply hardware CASE_IN_IMU transform (case frame -> IMU frame -> world frame), then user yaw zero.
    const worldCase = isRaze ? caseOrientation(next) : next;
    targetQuat = multiply(yawZero, worldCase);
    lastSampleMs = tsMs;
    lastSamplePerfMs = performance.now();
    hasLiveSignal = true;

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
  }

  // Fallback feed from 1 Hz `hardware` prop — ONLY used until `board_fast:<id>` arrives so 1 Hz
  // updates never interfere with or clobber the 30 Hz live stream.
  $effect(() => {
    if (fastStreamActive) return;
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
    const a = ax || ay || az ? ([ax?.v ?? 0, ay?.v ?? 0, az?.v ?? 9.81] as [number, number, number]) : null;

    const gx = pick("angular_rate.x", "gyro_x", "gyro.x", "gx");
    const gy = pick("angular_rate.y", "gyro_y", "gyro.y", "gy");
    const gz = pick("angular_rate.z", "gyro_z", "gyro.z", "gz");
    const gScale = gx?.unit.includes("deg") || gx?.unit.includes("°") ? Math.PI / 180 : 1;
    const g = gx && gy && gz ? ([gx.v * gScale, gy.v * gScale, gz.v * gScale] as [number, number, number]) : null;

    const r = pick("roll", "roll_rad", "roll_deg", "orientation.roll");
    const p = pick("pitch", "pitch_rad", "pitch_deg", "orientation.pitch");
    const y = pick("yaw", "yaw_rad", "yaw_deg", "heading", "orientation.yaw");
    let e: [number, number, number] | null = null;
    if (r || p || y) {
      const rad = (r?.unit.includes("rad") || p?.unit.includes("rad") || y?.unit.includes("rad")) ?? false;
      const k = rad ? 180 / Math.PI : 1;
      e = [(r?.v ?? 0) * k, (p?.v ?? 0) * k, (y?.v ?? 0) * k];
    }
    if (q || a || e) {
      ingestImu({ quat: q, accel: a, gyro: g, mag: null, euler: e }, Date.now());
    }
  });

  // Direct 30 Hz subscription (bypasses Svelte reactive tree completely).
  $effect(() => {
    if (!boardId) return;
    fastStreamActive = false;
    mahonyState = createMahonyState();
    lastSampleMs = 0;
    lastGyroIn = null;
    lastInput = "";
    latestGyro = null;
    sampleTimes = [];
    return subscribeFast(boardId, (frame) => {
      if (frame.imu.quat || frame.imu.euler || frame.imu.accel) {
        fastStreamActive = true;
      }
      ingestImu(frame.imu, frame.ts_ms);
    });
  });

  function zeroHeading() {
    const worldCase = isRaze ? caseOrientation(rawQuat) : rawQuat;
    yawZero = headingOffset(worldCase);
    targetQuat = multiply(yawZero, worldCase);
  }

  function resetView() {
    yawZero = [1, 0, 0, 0];
    targetQuat = isRaze ? caseOrientation(rawQuat) : rawQuat;
    resetOrbitFn?.();
  }

  onMount(() => {
    let gone = false;
    let stopThree = () => {};
    let hudTimer = 0;

    hudTimer = window.setInterval(() => {
      const ang = euler(displayQuat);
      if (rollEl) {
        rollEl.textContent = `${ang.roll.toFixed(1)}°`;
        // When the angles shown were drawn (the view's frame time, ms): what the readout's motion is timed by.
        rollEl.dataset.at = frameAt.toFixed(1);
      }
      if (pitchEl) pitchEl.textContent = `${ang.pitch.toFixed(1)}°`;
      if (yawEl) yawEl.textContent = `${ang.yaw.toFixed(1)}°`;
    }, 80);

    void (async () => {
      try {
        const THREE = await loadThree();
        const { OrbitControls } = await loadOrbitControls();
        const { createStudioLighting, disposeStudioObject, loadRazeCameraMesh } = await loadStudioScene();
        if (gone || !hostEl) return;

        const dprCap = prefs.quality3d === "low" ? 1 : 1.5;
        const renderer = new THREE.WebGLRenderer({ antialias: prefs.quality3d !== "low", alpha: true, powerPreference: "high-performance" });
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        const teardown: (() => void)[] = [];
        let freed = false;

        const studio = createStudioLighting(scene, renderer, {
          scale: 0.12,
          groundY: -0.042,
          center: [0, 0, 0],
          quality: prefs.quality3d,
          exposure: 1.08,
          envIntensity: 0.9,
          showGround: true,
          groundSize: 0.45,
          shadowExtent: 0.075,
          shadowMapSize: 1024,
          shadowOpacity: 0.38,
          gridOpacity: 0.36,
          maxPixelRatio: dprCap,
        });
        teardown.push(() => studio.dispose());

        stopThree = () => {
          if (freed) return;
          freed = true;
          for (const undo of teardown.splice(0)) undo();
          disposeStudioObject(scene);
          renderer.dispose();
          renderer.forceContextLoss();
          renderer.domElement.remove();
        };

        const camera = new THREE.PerspectiveCamera(32, 1, 0.005, 1.5);
        const VIEW_FROM = new THREE.Vector3(0.075, 0.07, 0.11).normalize();
        const FIT_RADIUS = 0.042;

        // World z-up mapped onto Three.js y-up via -90° about X (exact match with hardware frame).
        const board = new THREE.Group();
        const world = new THREE.Group();
        world.quaternion.setFromAxisAngle(new THREE.Vector3(1, 0, 0), -Math.PI / 2);
        world.add(board);
        scene.add(world);

        board.add(new THREE.ArrowHelper(new THREE.Vector3(1, 0, 0), new THREE.Vector3(), 0.052, 0xef4444, 0.008, 0.005));
        board.add(new THREE.ArrowHelper(new THREE.Vector3(0, 1, 0), new THREE.Vector3(), 0.052, 0x10b981, 0.008, 0.005));
        board.add(new THREE.ArrowHelper(new THREE.Vector3(0, 0, 1), new THREE.Vector3(), 0.052, 0xf59e0b, 0.008, 0.005));

        const addSystemcoreMesh = () => {
          const sc = new THREE.Group();
          const bodyMat = new THREE.MeshPhysicalMaterial({
            color: 0x1e242c,
            roughness: 0.34,
            metalness: 0.78,
            clearcoat: 0.28,
            clearcoatRoughness: 0.35,
          });
          const lidMat = new THREE.MeshPhysicalMaterial({
            color: 0x2a313c,
            roughness: 0.28,
            metalness: 0.82,
            clearcoat: 0.35,
            clearcoatRoughness: 0.28,
          });
          const flangeMat = new THREE.MeshStandardMaterial({ color: 0x475569, roughness: 0.35, metalness: 0.85 });
          const shieldMat = new THREE.MeshStandardMaterial({ color: 0x94a3b8, roughness: 0.25, metalness: 0.92 });
          const headerMat = new THREE.MeshStandardMaterial({ color: 0x0f172a, roughness: 0.55, metalness: 0.2 });
          const pinMat = new THREE.MeshStandardMaterial({ color: 0xeab308, roughness: 0.25, metalness: 0.9 });
          const accentMat = new THREE.MeshStandardMaterial({
            color: 0xe5484d,
            emissive: 0xe5484d,
            emissiveIntensity: 0.35,
            roughness: 0.3,
            metalness: 0.4,
          });
          const ledMat = new THREE.MeshStandardMaterial({
            color: 0x22c55e,
            emissive: 0x22c55e,
            emissiveIntensity: 0.9,
            roughness: 0.2,
          });

          // Main anodized aluminum chassis (X: 66mm, Y: 50mm, Z: 16mm)
          const chassisGeo = new THREE.BoxGeometry(0.066, 0.05, 0.015);
          const chassis = new THREE.Mesh(chassisGeo, bodyMat);
          chassis.castShadow = true;
          chassis.receiveShadow = true;
          sc.add(chassis);
          sc.add(
            new THREE.LineSegments(
              new THREE.EdgesGeometry(chassisGeo),
              new THREE.LineBasicMaterial({ color: 0x64748b, transparent: true, opacity: 0.4 }),
            ),
          );

          // Chamfered top heatsink lid + milled cooling fins
          const lid = new THREE.Mesh(new THREE.BoxGeometry(0.058, 0.042, 0.003), lidMat);
          lid.position.z = 0.0085;
          lid.castShadow = true;
          sc.add(lid);
          for (let i = -3; i <= 3; i++) {
            const fin = new THREE.Mesh(new THREE.BoxGeometry(0.0022, 0.036, 0.0018), flangeMat);
            fin.position.set(i * 0.0065, 0, 0.0105);
            sc.add(fin);
          }

          // Top status LED strip + brand emblem bar
          const emblem = new THREE.Mesh(new THREE.BoxGeometry(0.018, 0.005, 0.0012), accentMat);
          emblem.position.set(0.014, -0.015, 0.0104);
          const statusLed = new THREE.Mesh(new THREE.BoxGeometry(0.022, 0.0024, 0.0014), ledMat);
          statusLed.position.set(-0.014, -0.015, 0.0104);
          sc.add(emblem, statusLed);

          // Four corner mounting tabs with stainless standoffs
          const tabGeo = new THREE.BoxGeometry(0.008, 0.009, 0.003);
          const holeGeo = new THREE.CylinderGeometry(0.0018, 0.0018, 0.0036, 12);
          holeGeo.rotateX(Math.PI / 2);
          for (const sx of [-1, 1]) {
            for (const sy of [-1, 1]) {
              const tab = new THREE.Mesh(tabGeo, flangeMat);
              tab.position.set(sx * 0.035, sy * 0.022, -0.0055);
              const hole = new THREE.Mesh(holeGeo, headerMat);
              hole.position.set(sx * 0.036, sy * 0.022, -0.0055);
              sc.add(tab, hole);
            }
          }

          // Front face (+X): Dual RJ45 Ethernet + USB-C + Power/CAN connector block
          for (const oy of [-0.011, 0.004]) {
            const rj = new THREE.Mesh(new THREE.BoxGeometry(0.006, 0.011, 0.009), shieldMat);
            rj.position.set(0.0335, oy, -0.0005);
            const rjCavity = new THREE.Mesh(new THREE.BoxGeometry(0.0015, 0.008, 0.0065), headerMat);
            rjCavity.position.set(0.0362, oy, -0.0005);
            sc.add(rj, rjCavity);
          }
          const usbc = new THREE.Mesh(new THREE.BoxGeometry(0.004, 0.0075, 0.0034), shieldMat);
          usbc.position.set(0.0335, 0.0165, -0.001);
          sc.add(usbc);

          // Rear face (-X): 12V Power input (red/black) + Dual CAN-FD headers (yellow/green)
          const pwrRed = new THREE.Mesh(new THREE.BoxGeometry(0.005, 0.006, 0.007), new THREE.MeshStandardMaterial({ color: 0xdc2626, roughness: 0.4 }));
          pwrRed.position.set(-0.0335, -0.015, 0);
          const pwrBlk = new THREE.Mesh(new THREE.BoxGeometry(0.005, 0.006, 0.007), headerMat);
          pwrBlk.position.set(-0.0335, -0.009, 0);
          const canYel = new THREE.Mesh(new THREE.BoxGeometry(0.005, 0.005, 0.006), new THREE.MeshStandardMaterial({ color: 0xeab308, roughness: 0.4 }));
          canYel.position.set(-0.0335, 0.004, 0);
          const canGrn = new THREE.Mesh(new THREE.BoxGeometry(0.005, 0.005, 0.006), new THREE.MeshStandardMaterial({ color: 0x16a34a, roughness: 0.4 }));
          canGrn.position.set(-0.0335, 0.01, 0);
          const canYel2 = canYel.clone();
          canYel2.position.y = 0.016;
          sc.add(pwrRed, pwrBlk, canYel, canGrn, canYel2);

          // Side banks (+Y and -Y): DIO & PWM 3-pin header rails with gold pins
          for (const sy of [-1, 1]) {
            const bank = new THREE.Mesh(new THREE.BoxGeometry(0.044, 0.0045, 0.0065), headerMat);
            bank.position.set(0, sy * 0.0255, 0);
            sc.add(bank);
            for (let p = -4; p <= 4; p++) {
              const pin = new THREE.Mesh(new THREE.BoxGeometry(0.0016, 0.0022, 0.0038), pinMat);
              pin.position.set(p * 0.0044, sy * 0.0278, 0);
              sc.add(pin);
            }
          }

          board.add(sc);
        };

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

        const resolvedModel = model ?? (isRaze ? "raze" : "board");
        if (resolvedModel === "raze") {
          const razeMesh = await loadRazeCameraMesh({
            includeLensAssembly: true,
            edgeLines: true,
            diffuserColor: 0xe5484d,
            diffuserIntensity: 0.5,
          });
          if (gone) return;
          board.add(razeMesh);
        } else if (resolvedModel === "systemcore") {
          addSystemcoreMesh();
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
        controls.addEventListener("start", () => (moved = true));
        const home = () => {
          moved = false;
          camera.position.copy(VIEW_FROM).multiplyScalar(fit);
          camera.lookAt(0, 0, 0);
          controls.update();
        };
        resetOrbitFn = home;
        renderer.domElement.addEventListener("dblclick", home);
        renderer.domElement.style.cursor = "grab";

        const resize = () => {
          if (!hostEl) return;
          const w = Math.max(1, hostEl.clientWidth);
          const h = Math.max(1, hostEl.clientHeight);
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
        };
        const ro = new ResizeObserver(resize);
        ro.observe(hostEl);
        resize();

        const qThree = new THREE.Quaternion();
        let raf = 0;
        let inView = true;
        let lastFrameTime = performance.now();
        const stepLoop = (now: number) => {
          const dt = Math.min(0.05, Math.max(0.001, (now - lastFrameTime) / 1000));
          lastFrameTime = now;
          frameAt = now;
          // Continuous gyro dead-reckoning between Orion packets + critically damped 60 FPS SLERP
          // eliminates visible stepping on both 4 Hz and 30 Hz boards.
          const ageSec = lastSamplePerfMs > 0 ? Math.max(0, (now - lastSamplePerfMs) / 1000) : 0;
          const period = samplePeriod();
          // A slow source (4 Hz) is shown gliding from where the view was when its newest sample came to that
          // sample, over one sample period: it lags a period but never runs past a sample and snaps back, which a
          // gyro lookahead on a 250 ms old rate does whenever the turn slows or reverses (the user, 2026-12-05:
          // the SystemCore IMU "bounces between a few positions"). A fast source is carried by the gyro up to its
          // next sample, as before.
          const predictedRaw =
            period > GLIDE_ABOVE_S && glideFrom
              ? slerp(glideFrom, rawQuat, Math.min(1, ageSec / period))
              : predictQuat(rawQuat, latestGyro, ageSec, period);
          shownRaw = predictedRaw;
          const predictedWorld = isRaze ? caseOrientation(predictedRaw) : predictedRaw;
          const goal = hasLiveSignal ? multiply(yawZero, predictedWorld) : targetQuat;
          // Smoothing under one source period (a 30 Hz board: 33 ms): the gyro prediction carries the
          // view between samples, so the smoothing only hides the small step a new sample makes. It
          // was 45 ms (1/22 s), most of the viewer's lag (the user, 2026-12-05: "super laggy").
          // On a slow source (4 Hz) what a sample still changes (the accelerometer's pull) is spread over a share of
          // its period; with no gyro to carry the view, over half of it, so it glides from sample to sample.
          const tau =
            period > GLIDE_ABOVE_S
              ? SMOOTH_S
              : Math.max(SMOOTH_S, (latestGyro || sourceKind !== "mahony" ? 0.12 : 0.35) * period);
          const alpha = 1 - Math.exp(-dt / tau);
          displayQuat = slerp(displayQuat, goal, alpha);
          qThree.set(displayQuat[1], displayQuat[2], displayQuat[3], displayQuat[0]);
          board.quaternion.copy(qThree);
          controls.update();
          renderer.render(scene, camera);
          raf = requestAnimationFrame(stepLoop);
        };
        const syncRun = () => {
          const want = inView && !document.hidden;
          if (want && !raf) raf = requestAnimationFrame(stepLoop);
          else if (!want && raf) {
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

        teardown.push(() => {
          cancelAnimationFrame(raf);
          ro.disconnect();
          io.disconnect();
          document.removeEventListener("visibilitychange", syncRun);
          renderer.domElement.removeEventListener("dblclick", home);
          controls.dispose();
        });
      } catch {
        if (!gone) webglFailed = true;
      }
    })();

    return () => {
      gone = true;
      clearInterval(hudTimer);
      stopThree();
    };
  });

  $effect(() => {
    if (!webglFailed || !fallbackCanvas) return;
    const ctx = fallbackCanvas.getContext("2d");
    if (!ctx) return;
    let raf = 0;
    const draw2d = () => {
      if (!fallbackCanvas) return;
      displayQuat = slerp(displayQuat, targetQuat, 0.32);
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
      raf = requestAnimationFrame(draw2d);
    };
    raf = requestAnimationFrame(draw2d);
    return () => cancelAnimationFrame(raf);
  });
</script>

<div class="imu-card" data-imu-viewer>
  <div class="imu-head">
    <b>3D Orientation</b>
    <span class="chip {hasLiveSignal ? 'ok' : 'neu'}">
      {#if hasLiveSignal}
        <span class="dot ok pulse"></span>
        {sourceKind === "fused" ? "Fused" : sourceKind === "mahony" ? "Mahony" : "Euler"}{rateHz > 0 ? ` · ${rateHz} Hz` : ""}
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
    {#if !hasImu && !hasLiveSignal}
      <div class="imu-unavailable" data-imu-unavailable>
        <div class="imu-unavail-title">No IMU / Gyro reported</div>
        <div class="faint">This board does not advertise orientation, accelerometer, or gyroscope telemetry over Orion.</div>
      </div>
    {:else if webglFailed}
      <canvas bind:this={fallbackCanvas} width="320" height="260" class="fallback-canvas"></canvas>
    {:else}
      <div class="three-host" bind:this={hostEl}></div>
    {/if}
    {#if hasImu || hasLiveSignal}
      <div class="imu-hint faint">Drag to orbit · Scroll to zoom · Double-click to reset</div>
    {/if}
  </div>

  {#if hasImu || hasLiveSignal}
    <div class="imu-readouts mono">
      <div><span class="faint">Roll</span><b bind:this={rollEl}>0.0°</b></div>
      <div><span class="faint">Pitch</span><b bind:this={pitchEl}>0.0°</b></div>
      <div><span class="faint">Yaw</span><b bind:this={yawEl}>0.0°</b></div>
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
    flex-wrap: wrap;
    gap: 5px 6px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--hairline);
    font-size: 11px;
    flex: none;
  }
  .imu-head b {
    white-space: nowrap;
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
