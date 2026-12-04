<script lang="ts">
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
    type Quat,
    caseOrientation,
    euler,
    fromEulerDeg,
    fromGravity,
    headingOffset,
    mahonyStep,
    multiply,
    normalize,
    slerp,
  } from "./attitude";

  let {
    boardId = "",
    isRaze = true,
    hardware = [],
    hasImu = true,
    onCalibrate,
    calibrating = false,
  }: {
    boardId?: string;
    isRaze?: boolean;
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
  let resetOrbitFn: (() => void) | null = null;

  function predictQuat(base: Quat, gyro: [number, number, number] | null, ageSec: number): Quat {
    if (!gyro || ageSec <= 0) return base;
    // Cap dead-reckoning lookahead so stale packets never spin away.
    const dt = Math.min(0.18, ageSec);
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
      const dt = lastSampleMs > 0 ? (tsMs - lastSampleMs) / 1000 : 0.033;
      next =
        lastSampleMs === 0
          ? fromGravity(imu.accel[0], imu.accel[1], imu.accel[2])
          : mahonyStep(rawQuat, imu.gyro, imu.accel, dt);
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
      latestGyro = imu.gyro;
    }

    if (!changed) return;

    rawQuat = next;
    // Apply hardware CASE_IN_IMU transform (case frame -> IMU frame -> world frame), then user yaw zero.
    const worldCase = isRaze ? caseOrientation(next) : next;
    targetQuat = multiply(yawZero, worldCase);
    lastSampleMs = tsMs;
    lastSamplePerfMs = performance.now();
    hasLiveSignal = true;

    const now = performance.now();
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
      if (rollEl) rollEl.textContent = `${ang.roll.toFixed(1)}°`;
      if (pitchEl) pitchEl.textContent = `${ang.pitch.toFixed(1)}°`;
      if (yawEl) yawEl.textContent = `${ang.yaw.toFixed(1)}°`;
    }, 80);

    void (async () => {
      try {
        const THREE = await import("three");
        const { GLTFLoader } = await import("three/examples/jsm/loaders/GLTFLoader.js");
        const { RoomEnvironment } = await import("three/examples/jsm/environments/RoomEnvironment.js");
        const { toCreasedNormals } = await import("three/examples/jsm/utils/BufferGeometryUtils.js");
        const { OrbitControls } = await import("three/examples/jsm/controls/OrbitControls.js");
        if (gone || !hostEl) return;

        const dprCap = prefs.quality3d === "low" ? 1 : prefs.quality3d === "medium" ? 1.5 : 2;
        const renderer = new THREE.WebGLRenderer({ antialias: prefs.quality3d !== "low", alpha: true, powerPreference: "high-performance" });
        renderer.setPixelRatio(Math.min(dprCap, window.devicePixelRatio || 1));
        renderer.toneMapping = THREE.ACESFilmicToneMapping;
        renderer.toneMappingExposure = 1.08;
        renderer.shadowMap.enabled = prefs.quality3d !== "low";
        renderer.shadowMap.type = THREE.PCFSoftShadowMap;
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        const teardown: (() => void)[] = [];
        let freed = false;
        stopThree = () => {
          if (freed) return;
          freed = true;
          for (const undo of teardown.splice(0)) undo();
          scene.traverse((node) => {
            const mesh = node as InstanceType<typeof THREE.Mesh>;
            mesh.geometry?.dispose();
            for (const mat of [mesh.material ?? []].flat()) mat.dispose();
          });
          renderer.dispose();
          renderer.forceContextLoss();
          renderer.domElement.remove();
        };

        const pmrem = new THREE.PMREMGenerator(renderer);
        const environment = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
        teardown.push(() => {
          environment.dispose();
          pmrem.dispose();
        });
        scene.environment = environment;
        scene.environmentIntensity = 0.9;

        const camera = new THREE.PerspectiveCamera(32, 1, 0.005, 1.5);
        const VIEW_FROM = new THREE.Vector3(0.075, 0.07, 0.11).normalize();
        const FIT_RADIUS = 0.042;

        scene.add(new THREE.HemisphereLight(0xf6ecee, 0x171214, 0.42));
        const key = new THREE.DirectionalLight(0xffffff, 2.5);
        key.position.set(0.12, 0.3, 0.16);
        key.castShadow = true;
        key.shadow.mapSize.set(1024, 1024);
        key.shadow.camera.near = 0.05;
        key.shadow.camera.far = 0.8;
        key.shadow.camera.left = key.shadow.camera.bottom = -0.07;
        key.shadow.camera.right = key.shadow.camera.top = 0.07;
        key.shadow.bias = -0.0004;
        key.shadow.normalBias = 0.0008;
        key.shadow.radius = 4;
        scene.add(key);

        const rim = new THREE.DirectionalLight(0xff8085, 1.2);
        rim.position.set(-0.5, 0.25, -0.45);
        scene.add(rim);

        const fill = new THREE.DirectionalLight(0xffe2c4, 0.45);
        fill.position.set(-0.4, -0.1, 0.4);
        scene.add(fill);

        const floor = new THREE.Mesh(
          new THREE.PlaneGeometry(0.45, 0.45),
          new THREE.ShadowMaterial({ opacity: 0.38 }),
        );
        floor.rotation.x = -Math.PI / 2;
        floor.position.y = -0.042;
        floor.receiveShadow = true;
        scene.add(floor);

        const grid = new THREE.GridHelper(0.18, 12, 0xe5484d, 0x2d2427);
        grid.position.y = -0.0425;
        (grid.material as InstanceType<typeof THREE.Material>).transparent = true;
        (grid.material as InstanceType<typeof THREE.Material>).opacity = 0.32;
        scene.add(grid);

        // World z-up mapped onto Three.js y-up via -90° about X (exact match with hardware frame).
        const board = new THREE.Group();
        const world = new THREE.Group();
        world.quaternion.setFromAxisAngle(new THREE.Vector3(1, 0, 0), -Math.PI / 2);
        world.add(board);
        scene.add(world);

        board.add(new THREE.ArrowHelper(new THREE.Vector3(1, 0, 0), new THREE.Vector3(), 0.052, 0xef4444, 0.008, 0.005));
        board.add(new THREE.ArrowHelper(new THREE.Vector3(0, 1, 0), new THREE.Vector3(), 0.052, 0x10b981, 0.008, 0.005));
        board.add(new THREE.ArrowHelper(new THREE.Vector3(0, 0, 1), new THREE.Vector3(), 0.052, 0xf59e0b, 0.008, 0.005));

        const MATERIALS: Record<string, InstanceType<typeof THREE.MeshStandardMaterial>> = {
          TOP: new THREE.MeshPhysicalMaterial({ color: 0x4a4649, roughness: 0.46, metalness: 0, clearcoat: 0.28, clearcoatRoughness: 0.48 }),
          BOTTOM: new THREE.MeshPhysicalMaterial({ color: 0x383437, roughness: 0.55, metalness: 0, clearcoat: 0.15, clearcoatRoughness: 0.6 }),
          HEATSINK: new THREE.MeshStandardMaterial({ color: 0xb9b4b6, roughness: 0.26, metalness: 0.95 }),
          DIFFUSER: new THREE.MeshStandardMaterial({
            color: 0xf6f1f2,
            roughness: 0.38,
            transparent: true,
            opacity: 0.88,
            emissive: new THREE.Color(0xe5484d),
            emissiveIntensity: 0.5,
          }),
          BUTTON: new THREE.MeshStandardMaterial({ color: 0x4a4649, roughness: 0.55 }),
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

        if (isRaze) {
          try {
            const gltf = await new GLTFLoader().loadAsync("/models/raze-case.glb");
            if (gone) return;
            gltf.scene.traverse((node) => {
              const mesh = node as InstanceType<typeof THREE.Mesh>;
              if (mesh.isMesh) {
                mesh.geometry = toCreasedNormals(mesh.geometry, Math.PI / 6);
                const own = MATERIALS[mesh.name] ?? MATERIALS[mesh.parent?.name ?? ""];
                if (own) mesh.material = own;
                else {
                  const loaded = mesh.material as InstanceType<typeof THREE.MeshStandardMaterial>;
                  if (loaded) loaded.flatShading = false;
                }
                mesh.castShadow = true;
                mesh.receiveShadow = true;
                const part = mesh.name || mesh.parent?.name || "";
                if (part === "TOP" || part === "BOTTOM") {
                  mesh.add(
                    new THREE.LineSegments(
                      new THREE.EdgesGeometry(mesh.geometry, 35),
                      new THREE.LineBasicMaterial({ color: 0x0b090a, transparent: true, opacity: 0.55 }),
                    ),
                  );
                }
              }
            });
            board.add(gltf.scene);

            const front = new THREE.Box3().setFromObject(gltf.scene).max.z;
            const lens = new THREE.Group();
            const barrel = new THREE.Mesh(
              new THREE.CylinderGeometry(0.0047, 0.0049, 0.004, 48, 1, true),
              new THREE.MeshStandardMaterial({ color: 0x5b5659, roughness: 0.35, metalness: 0.9, side: THREE.DoubleSide }),
            );
            const bezel = new THREE.Mesh(
              new THREE.TorusGeometry(0.0043, 0.00055, 12, 48),
              new THREE.MeshStandardMaterial({ color: 0x8f898c, roughness: 0.25, metalness: 0.95 }),
            );
            bezel.rotation.x = Math.PI / 2;
            bezel.position.y = 0.002;
            const iris = new THREE.Mesh(
              new THREE.CircleGeometry(0.0039, 48),
              new THREE.MeshStandardMaterial({ color: 0x261822, roughness: 0.3, metalness: 0.5, emissive: 0x1a0b12, emissiveIntensity: 0.6 }),
            );
            iris.rotation.x = -Math.PI / 2;
            iris.position.y = 0.0008;
            const pupil = new THREE.Mesh(
              new THREE.CircleGeometry(0.0017, 32),
              new THREE.MeshStandardMaterial({ color: 0x050405, roughness: 0.2 }),
            );
            pupil.rotation.x = -Math.PI / 2;
            pupil.position.y = 0.00085;
            const glass = new THREE.Mesh(
              new THREE.SphereGeometry(0.0042, 48, 12, 0, Math.PI * 2, 0, Math.PI / 5),
              new THREE.MeshPhysicalMaterial({
                color: 0xd8b4b8,
                roughness: 0.04,
                metalness: 0,
                transparent: true,
                opacity: 0.28,
                clearcoat: 1,
                clearcoatRoughness: 0.03,
                envMapIntensity: 2.2,
              }),
            );
            glass.scale.y = 0.35;
            glass.position.y = 0.0006;
            lens.add(barrel, bezel, iris, pupil, glass);
            lens.rotation.x = Math.PI / 2;
            lens.position.set(0, 0, front - 0.0021);
            board.add(lens);
          } catch {
            addSensorFallback();
          }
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
          // Continuous gyro dead-reckoning between Orion packets + critically damped 60 FPS SLERP
          // eliminates visible stepping on both 4 Hz and 30 Hz boards.
          const ageSec = lastSamplePerfMs > 0 ? (now - lastSamplePerfMs) / 1000 : 0;
          const predictedRaw = predictQuat(rawQuat, latestGyro, ageSec);
          const predictedWorld = isRaze ? caseOrientation(predictedRaw) : predictedRaw;
          const goal = hasLiveSignal ? multiply(yawZero, predictedWorld) : targetQuat;
          const alpha = 1 - Math.exp(-22 * dt);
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
    border-radius: 6px;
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
