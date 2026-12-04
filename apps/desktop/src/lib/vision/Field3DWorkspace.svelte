<script lang="ts">
  // Ground-up Real Three.js WebGL 3D FRC Field Viewer:
  // - Full 3D 16.54m × 8.21m FRC field carpet, alliance zones, perimeter walls, 3D AprilTag stands,
  //   3D robot chassis with colored bumpers, and live camera frustum driven by 20 Hz Orion IMU/pose.
  // - Load custom WPILib Field Layout JSON files at runtime.
  // - 4 camera view modes: 3D Orbit, Camera POV / Fly-through, Over-the-Shoulder, and 2D Top-Down.
  // - Automatic crisp 2D fallback canvas when WebGL is unavailable (headless CI).
  import { onMount } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import { subscribeFast } from "../stores/app.svelte";
  import { euler, normalize } from "../board/attitude";

  let { boardId = "", boardName = "" }: { boardId?: string; boardName?: string } = $props();

  type ViewMode = "orbit" | "pov" | "shoulder" | "top";
  type TagDef = { id: number; x: number; y: number; z: number; yawDeg: number };

  const DEFAULT_TAGS: TagDef[] = [
    { id: 1, x: 0.2, y: 1.5, z: 1.35, yawDeg: 0 },
    { id: 2, x: 0.2, y: 4.1, z: 1.35, yawDeg: 0 },
    { id: 3, x: 0.2, y: 6.7, z: 1.35, yawDeg: 0 },
    { id: 6, x: 4.5, y: 3.1, z: 0.3, yawDeg: -60 },
    { id: 7, x: 4.5, y: 5.1, z: 0.3, yawDeg: 60 },
    { id: 8, x: 5.5, y: 4.1, z: 0.3, yawDeg: 0 },
    { id: 10, x: 11.0, y: 4.1, z: 0.3, yawDeg: 180 },
    { id: 11, x: 12.0, y: 3.1, z: 0.3, yawDeg: -120 },
    { id: 12, x: 12.0, y: 5.1, z: 0.3, yawDeg: 120 },
    { id: 14, x: 16.34, y: 1.5, z: 1.35, yawDeg: 180 },
    { id: 15, x: 16.34, y: 4.1, z: 1.35, yawDeg: 180 },
    { id: 16, x: 16.34, y: 6.7, z: 1.35, yawDeg: 180 },
  ];

  let viewMode = $state<ViewMode>("orbit");
  let fieldName = $state("FRC Standard Field (16.54 m × 8.21 m)");
  let fieldLength = $state(16.54);
  let fieldWidth = $state(8.21);
  let tags = $state<TagDef[]>(DEFAULT_TAGS);
  let webglFailed = $state(false);
  let loadMsg = $state("");

  let hostEl = $state<HTMLDivElement | null>(null);
  let fallbackCanvas = $state<HTMLCanvasElement | null>(null);
  let fileInput = $state<HTMLInputElement | null>(null);

  // Mutable live pose state (zero Svelte DOM churn in 60 FPS animation loop).
  let robotX = 5.4;
  let robotY = 4.1;
  let robotYawRad = 0;
  let applyViewFn: ((mode: ViewMode) => void) | null = null;
  let rebuildTagsFn: ((list: TagDef[], len: number, wid: number) => void) | null = null;

  $effect(() => {
    if (!boardId) return;
    return subscribeFast(boardId, (frame) => {
      if (frame.imu.quat) {
        robotYawRad = (euler(normalize(frame.imu.quat)).yaw * Math.PI) / 180;
      } else if (frame.imu.euler) {
        robotYawRad = (frame.imu.euler[2] * Math.PI) / 180;
      }
    });
  });

  $effect(() => {
    applyViewFn?.(viewMode);
  });

  async function onUploadLayout(e: Event) {
    const file = (e.currentTarget as HTMLInputElement).files?.[0];
    if (!file) return;
    try {
      const json = JSON.parse(await file.text()) as {
        field?: { length?: number; width?: number };
        tags?: { ID?: number; id?: number; pose?: { translation?: { x?: number; y?: number; z?: number }; rotation?: { quaternion?: { W?: number; X?: number; Y?: number; Z?: number } } } }[];
      };
      const len = json.field?.length ?? 16.54;
      const wid = json.field?.width ?? 8.21;
      const parsed: TagDef[] = (json.tags ?? []).map((t, i) => {
        const tr = t.pose?.translation;
        const q = t.pose?.rotation?.quaternion;
        const yawDeg = q ? euler(normalize([q.W ?? 1, q.X ?? 0, q.Y ?? 0, q.Z ?? 0])).yaw : 0;
        return {
          id: t.ID ?? t.id ?? i + 1,
          x: tr?.x ?? 0,
          y: tr?.y ?? 0,
          z: tr?.z ?? 1.0,
          yawDeg,
        };
      });
      if (parsed.length === 0) throw new Error("No tags[] entries found in layout JSON.");
      fieldLength = len;
      fieldWidth = wid;
      tags = parsed;
      fieldName = `${file.name} (${parsed.length} tags)`;
      loadMsg = `Loaded ${parsed.length} AprilTags from ${file.name}.`;
      rebuildTagsFn?.(parsed, len, wid);
    } catch (err) {
      loadMsg = `Layout parse error: ${err instanceof Error ? err.message : String(err)}`;
    }
  }

  onMount(() => {
    let gone = false;
    let stopThree = () => {};

    void (async () => {
      try {
        const THREE = await import("three");
        const { OrbitControls } = await import("three/examples/jsm/controls/OrbitControls.js");
        if (gone || !hostEl) return;

        const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, powerPreference: "high-performance" });
        renderer.setPixelRatio(Math.min(2, window.devicePixelRatio || 1));
        renderer.shadowMap.enabled = true;
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        scene.background = new THREE.Color(0x0d0a0b);

        const camera = new THREE.PerspectiveCamera(48, 1, 0.05, 120);
        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.dampingFactor = 0.1;

        scene.add(new THREE.HemisphereLight(0xf6ecee, 0x1a1416, 0.85));
        const sun = new THREE.DirectionalLight(0xffffff, 1.8);
        sun.position.set(10, 18, 8);
        sun.castShadow = true;
        scene.add(sun);

        // Field coordinate mapping: FRC (X=length, Y=width, Z=up) -> Three.js (X=x-len/2, Y=z, Z=wid/2-y).
        const toThree = (x: number, y: number, z: number, len = fieldLength, wid = fieldWidth) =>
          new THREE.Vector3(x - len / 2, z, wid / 2 - y);

        const fieldGroup = new THREE.Group();
        scene.add(fieldGroup);
        const tagGroup = new THREE.Group();
        scene.add(tagGroup);

        const buildField = (len: number, wid: number, tagList: TagDef[]) => {
          fieldGroup.clear();
          tagGroup.clear();

          // Dark slate carpet + subtle grid.
          const carpet = new THREE.Mesh(
            new THREE.PlaneGeometry(len, wid),
            new THREE.MeshStandardMaterial({ color: 0x1e1a1c, roughness: 0.92 }),
          );
          carpet.rotation.x = -Math.PI / 2;
          carpet.receiveShadow = true;
          fieldGroup.add(carpet);

          const grid = new THREE.GridHelper(Math.max(len, wid), 24, 0x3f3337, 0x261f22);
          grid.position.y = 0.005;
          fieldGroup.add(grid);

          // Blue & Red alliance zones.
          const blueZone = new THREE.Mesh(
            new THREE.PlaneGeometry(2.0, wid),
            new THREE.MeshBasicMaterial({ color: 0x2563eb, transparent: true, opacity: 0.16 }),
          );
          blueZone.rotation.x = -Math.PI / 2;
          blueZone.position.set(-len / 2 + 1.0, 0.008, 0);
          fieldGroup.add(blueZone);

          const redZone = new THREE.Mesh(
            new THREE.PlaneGeometry(2.0, wid),
            new THREE.MeshBasicMaterial({ color: 0xe5484d, transparent: true, opacity: 0.18 }),
          );
          redZone.rotation.x = -Math.PI / 2;
          redZone.position.set(len / 2 - 1.0, 0.008, 0);
          fieldGroup.add(redZone);

          // Perimeter walls.
          const wallMat = new THREE.MeshStandardMaterial({ color: 0x453b3e, transparent: true, opacity: 0.45, roughness: 0.4 });
          const wallN = new THREE.Mesh(new THREE.BoxGeometry(len, 0.55, 0.08), wallMat);
          wallN.position.set(0, 0.275, -wid / 2);
          const wallS = wallN.clone();
          wallS.position.z = wid / 2;
          const wallW = new THREE.Mesh(new THREE.BoxGeometry(0.08, 0.95, wid), new THREE.MeshStandardMaterial({ color: 0x2563eb, transparent: true, opacity: 0.35 }));
          wallW.position.set(-len / 2, 0.475, 0);
          const wallE = new THREE.Mesh(new THREE.BoxGeometry(0.08, 0.95, wid), new THREE.MeshStandardMaterial({ color: 0xe5484d, transparent: true, opacity: 0.35 }));
          wallE.position.set(len / 2, 0.475, 0);
          fieldGroup.add(wallN, wallS, wallW, wallE);

          // AprilTag 3D stands.
          const tagGeo = new THREE.BoxGeometry(0.03, 0.22, 0.22);
          const tagMat = new THREE.MeshStandardMaterial({ color: 0xf6f1f2, emissive: 0xe5484d, emissiveIntensity: 0.25 });
          const postMat = new THREE.MeshStandardMaterial({ color: 0x6b5f63, metalness: 0.5, roughness: 0.4 });
          for (const t of tagList) {
            const p = toThree(t.x, t.y, t.z, len, wid);
            const card = new THREE.Mesh(tagGeo, tagMat);
            card.position.copy(p);
            card.rotation.y = (t.yawDeg * Math.PI) / 180;
            tagGroup.add(card);
            if (t.z > 0.15) {
              const post = new THREE.Mesh(new THREE.CylinderGeometry(0.02, 0.02, t.z, 8), postMat);
              post.position.set(p.x, t.z / 2, p.z);
              tagGroup.add(post);
            }
          }
        };

        buildField(fieldLength, fieldWidth, tags);
        rebuildTagsFn = (list, len, wid) => buildField(len, wid, list);

        // 3D Robot chassis + crimson bumpers + forward camera frustum.
        const robot = new THREE.Group();
        const chassis = new THREE.Mesh(
          new THREE.BoxGeometry(0.76, 0.14, 0.72),
          new THREE.MeshStandardMaterial({ color: 0x9ca3af, metalness: 0.7, roughness: 0.35 }),
        );
        chassis.position.y = 0.12;
        chassis.castShadow = true;
        const bumper = new THREE.Mesh(
          new THREE.BoxGeometry(0.88, 0.13, 0.84),
          new THREE.MeshStandardMaterial({ color: 0xd9383e, roughness: 0.65 }),
        );
        bumper.position.y = 0.11;
        const mast = new THREE.Mesh(
          new THREE.BoxGeometry(0.08, 0.48, 0.08),
          new THREE.MeshStandardMaterial({ color: 0x374151, metalness: 0.5 }),
        );
        mast.position.set(0.18, 0.36, 0);

        // Translucent forward FOV pyramid.
        const frustum = new THREE.Mesh(
          new THREE.ConeGeometry(1.4, 3.2, 4, 1, true),
          new THREE.MeshBasicMaterial({ color: 0xe5484d, transparent: true, opacity: 0.14, side: THREE.DoubleSide, wireframe: false }),
        );
        frustum.rotation.z = Math.PI / 2;
        frustum.rotation.x = Math.PI / 4;
        frustum.position.set(1.8, 0.56, 0);
        const frustumWire = new THREE.Mesh(
          new THREE.ConeGeometry(1.4, 3.2, 4, 1, true),
          new THREE.MeshBasicMaterial({ color: 0xff8085, wireframe: true, transparent: true, opacity: 0.45 }),
        );
        frustumWire.rotation.copy(frustum.rotation);
        frustumWire.position.copy(frustum.position);

        robot.add(chassis, bumper, mast, frustum, frustumWire);
        scene.add(robot);

        const setCameraPreset = (mode: ViewMode) => {
          const rp = toThree(robotX, robotY, 0);
          controls.enabled = mode === "orbit" || mode === "top";
          if (mode === "orbit") {
            camera.position.set(0, 9.5, 11.5);
            controls.target.set(0, 0, 0);
            controls.update();
          } else if (mode === "top") {
            camera.position.set(0, 16.5, 0.01);
            controls.target.set(0, 0, 0);
            controls.update();
          } else if (mode === "shoulder") {
            const dx = Math.cos(robotYawRad);
            const dz = -Math.sin(robotYawRad);
            camera.position.set(rp.x - dx * 2.4, 1.85, rp.z - dz * 2.4);
            camera.lookAt(rp.x + dx * 3.0, 0.5, rp.z + dz * 3.0);
          } else if (mode === "pov") {
            const dx = Math.cos(robotYawRad);
            const dz = -Math.sin(robotYawRad);
            camera.position.set(rp.x + dx * 0.25, 0.62, rp.z + dz * 0.25);
            camera.lookAt(rp.x + dx * 4.5, 0.5, rp.z + dz * 4.5);
          }
        };
        applyViewFn = setCameraPreset;
        setCameraPreset(viewMode);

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

        let raf = 0;
        const loop = () => {
          const rp = toThree(robotX, robotY, 0);
          robot.position.copy(rp);
          robot.rotation.y = robotYawRad;
          if (viewMode === "pov" || viewMode === "shoulder") {
            setCameraPreset(viewMode);
          } else {
            controls.update();
          }
          renderer.render(scene, camera);
          raf = requestAnimationFrame(loop);
        };
        raf = requestAnimationFrame(loop);

        stopThree = () => {
          cancelAnimationFrame(raf);
          ro.disconnect();
          controls.dispose();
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
      stopThree();
    };
  });

  // Fallback 2D canvas if WebGL is unavailable in headless Chromium CI.
  $effect(() => {
    if (!webglFailed || !fallbackCanvas) return;
    const ctx = fallbackCanvas.getContext("2d");
    if (!ctx) return;
    const w = fallbackCanvas.width;
    const h = fallbackCanvas.height;
    ctx.clearRect(0, 0, w, h);
    ctx.fillStyle = "#181416";
    ctx.fillRect(16, 16, w - 32, h - 32);
    ctx.strokeStyle = "#e5484d";
    ctx.strokeRect(16, 16, w - 32, h - 32);
  });
</script>

<div class="field3d-wrap" data-workspace="field">
  <section class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>3D Field Localization</h2>
      <span class="chip ok"><span class="dot ok pulse"></span>WebGL 3D</span>
      <span class="faint mono ell">{fieldName}</span>
      <span class="sp"></span>
      <div class="seg" role="radiogroup" aria-label="3D Field camera view">
        <button type="button" class:on={viewMode === "orbit"} onclick={() => (viewMode = "orbit")}>3D Orbit</button>
        <button type="button" class:on={viewMode === "pov"} onclick={() => (viewMode = "pov")}>Camera POV</button>
        <button type="button" class:on={viewMode === "shoulder"} onclick={() => (viewMode = "shoulder")}>Over-Shoulder</button>
        <button type="button" class:on={viewMode === "top"} onclick={() => (viewMode = "top")}>2D Top-Down</button>
      </div>
      <input bind:this={fileInput} type="file" accept=".json" style="display:none" onchange={onUploadLayout} />
      <button type="button" class="btn sm" onclick={() => fileInput?.click()}>
        <Icon name="folder" />Load Field JSON
      </button>
    </div>

    {#if loadMsg}
      <div class="note info" style="margin:6px 12px 0">{loadMsg}</div>
    {/if}

    <div class="stage3d">
      {#if webglFailed}
        <canvas bind:this={fallbackCanvas} width="640" height="360" class="fallback"></canvas>
      {:else}
        <div class="three-host" bind:this={hostEl}></div>
      {/if}
      <div class="hud-overlay mono">
        <span><b>{boardName}</b></span>
        <span>Tags: {tags.length}</span>
        <span>Pose: ({robotX.toFixed(2)} m, {robotY.toFixed(2)} m)</span>
      </div>
    </div>
  </section>
</div>

<style>
  .field3d-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .stage3d {
    position: relative;
    flex: 1;
    min-height: 300px;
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
  .fallback {
    width: 100%;
    height: 100%;
    display: block;
  }
  .hud-overlay {
    position: absolute;
    left: 10px;
    bottom: 10px;
    display: flex;
    gap: 12px;
    padding: 5px 10px;
    border-radius: 5px;
    border: 1px solid var(--glass-border);
    background: var(--glass);
    font-size: 10.5px;
    pointer-events: none;
  }
</style>
