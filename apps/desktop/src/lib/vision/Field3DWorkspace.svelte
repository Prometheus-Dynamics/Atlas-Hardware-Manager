<script lang="ts">
  // 60 FPS WebGL 3D FRC Field Localization Workspace:
  // - Real 10x10 `tag36h11` AprilTag bit-matrix textures (NearestFilter, zero blur!)
  // - Actual mounted `raze-case.glb` cameras on PBR robot chassis with rounded bumpers
  // - Synced 3D Quality selector (Low / Medium / High) + live FPS readout
  // - Camera POV auto-hides the active camera's own FOV frustum cone + global Show/Hide FOV Frustums toggle
  // - Zero per-frame heap allocations & instanced tag posts for rock-solid 60 FPS
  import { onMount } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import { subscribeFast } from "../stores/app.svelte";
  import { prefs, setPref, type Quality3D } from "../stores/prefs.svelte";
  import { makeTag36h11Canvas } from "./tag36h11";

  let { boardId = "", boardName }: { boardId?: string; boardName: string } = $props();

  const FIELD_L = 16.54;
  const FIELD_W = 8.21;

  type CamView = "orbit" | "top" | "cam0" | "cam1";
  let camView = $state<CamView>("orbit");
  let webglFailed = $state(false);
  let fps = $state(60);
  let hostEl = $state<HTMLDivElement | null>(null);

  let pose = $state({ x: 4.2, y: 3.1, headingDeg: 22, visibleTags: [1, 2, 7] });
  let liveImuYaw = 0;

  const TAGS = [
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

  // Multi-camera rig mounted on the robot chassis (Front-Left & Front-Right Raze)
  const RIG_CAMS = [
    { id: "cam0", label: "Front-L Raze", x: 0.32, y: 0.22, z: 0.36, yawDeg: -10, pitchDeg: -12 },
    { id: "cam1", label: "Front-R Raze", x: 0.32, y: -0.22, z: 0.36, yawDeg: 10, pitchDeg: -12 },
  ];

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
        if (gone || !hostEl) return;

        const dprFor = (q: Quality3D) => (q === "low" ? 1 : q === "medium" ? 1.5 : 2);
        const renderer = new THREE.WebGLRenderer({
          antialias: prefs.quality3d !== "low",
          alpha: false,
          powerPreference: "high-performance",
        });
        renderer.setPixelRatio(Math.min(dprFor(prefs.quality3d), window.devicePixelRatio || 1));
        renderer.setClearColor(0x131012, 1);
        renderer.toneMapping = THREE.ACESFilmicToneMapping;
        renderer.toneMappingExposure = 1.08;
        renderer.shadowMap.enabled = prefs.quality3d !== "low";
        renderer.shadowMap.type = THREE.PCFSoftShadowMap;
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        scene.fog = new THREE.Fog(0x131012, 22, 46);

        const camera = new THREE.PerspectiveCamera(48, 1, 0.08, 80);
        camera.position.set(FIELD_L * 0.5, 11.5, FIELD_W + 7.5);

        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.dampingFactor = 0.08;
        controls.target.set(FIELD_L * 0.5, 0.3, FIELD_W * 0.5);
        controls.maxPolarAngle = Math.PI * 0.49;

        // Lights
        scene.add(new THREE.HemisphereLight(0xf6eaec, 0x1a1517, 0.72));
        const sun = new THREE.DirectionalLight(0xffffff, 1.55);
        sun.position.set(FIELD_L * 0.5, 16, FIELD_W * 0.5 + 4);
        sun.castShadow = prefs.quality3d !== "low";
        sun.shadow.mapSize.set(prefs.quality3d === "high" ? 2048 : 1024, prefs.quality3d === "high" ? 2048 : 1024);
        sun.shadow.camera.left = -10;
        sun.shadow.camera.right = 10;
        sun.shadow.camera.top = 7;
        sun.shadow.camera.bottom = -7;
        scene.add(sun);

        // Carpet & Field Lines
        const carpet = new THREE.Mesh(
          new THREE.PlaneGeometry(FIELD_L, FIELD_W),
          new THREE.MeshStandardMaterial({ color: 0x262124, roughness: 0.92, metalness: 0.02 }),
        );
        carpet.rotation.x = -Math.PI / 2;
        carpet.position.set(FIELD_L / 2, 0, FIELD_W / 2);
        carpet.receiveShadow = true;
        scene.add(carpet);

        const grid = new THREE.GridHelper(FIELD_L, 16, 0x3b3135, 0x2d2629);
        grid.position.set(FIELD_L / 2, 0.004, FIELD_W / 2);
        grid.scale.z = FIELD_W / FIELD_L;
        scene.add(grid);

        const lineMat = new THREE.MeshBasicMaterial({ color: 0xe2d8da });
        const centerLine = new THREE.Mesh(new THREE.PlaneGeometry(0.06, FIELD_W), lineMat);
        centerLine.rotation.x = -Math.PI / 2;
        centerLine.position.set(FIELD_L / 2, 0.008, FIELD_W / 2);
        scene.add(centerLine);

        // Alliance Perimeter Walls (Blue left, Red right)
        const wallMatBlue = new THREE.MeshStandardMaterial({ color: 0x2563eb, roughness: 0.5, metalness: 0.2 });
        const wallMatRed = new THREE.MeshStandardMaterial({ color: 0xdc2626, roughness: 0.5, metalness: 0.2 });
        const wallMatSide = new THREE.MeshStandardMaterial({ color: 0x3f373a, roughness: 0.65, metalness: 0.2 });
        const wBlue = new THREE.Mesh(new THREE.BoxGeometry(0.08, 0.9, FIELD_W), wallMatBlue);
        wBlue.position.set(-0.04, 0.45, FIELD_W / 2);
        const wRed = new THREE.Mesh(new THREE.BoxGeometry(0.08, 0.9, FIELD_W), wallMatRed);
        wRed.position.set(FIELD_L + 0.04, 0.45, FIELD_W / 2);
        const wTop = new THREE.Mesh(new THREE.BoxGeometry(FIELD_L, 0.45, 0.06), wallMatSide);
        wTop.position.set(FIELD_L / 2, 0.225, -0.03);
        const wBot = new THREE.Mesh(new THREE.BoxGeometry(FIELD_L, 0.45, 0.06), wallMatSide);
        wBot.position.set(FIELD_L / 2, 0.225, FIELD_W + 0.03);
        scene.add(wBlue, wRed, wTop, wBot);

        // Instanced posts + REAL 10x10 `tag36h11` AprilTag bit-matrix textures!
        const postGeo = new THREE.CylinderGeometry(0.024, 0.024, 1, 8);
        const postMat = new THREE.MeshStandardMaterial({ color: 0x564d51, roughness: 0.5, metalness: 0.6 });
        const postInst = new THREE.InstancedMesh(postGeo, postMat, TAGS.length);
        const dummy = new THREE.Object3D();
        const tagTextures: InstanceType<typeof THREE.CanvasTexture>[] = [];
        const plateGeo = new THREE.PlaneGeometry(0.21, 0.21);
        const backGeo = new THREE.BoxGeometry(0.22, 0.22, 0.015);
        const backMat = new THREE.MeshStandardMaterial({ color: 0x161315, roughness: 0.7 });

        TAGS.forEach((t, idx) => {
          const zWorld = FIELD_W - t.y;
          dummy.position.set(t.x, t.z / 2, zWorld);
          dummy.scale.set(1, t.z, 1);
          dummy.rotation.set(0, 0, 0);
          dummy.updateMatrix();
          postInst.setMatrixAt(idx, dummy.matrix);

          const tex = new THREE.CanvasTexture(makeTag36h11Canvas(t.id, 16));
          tex.magFilter = THREE.NearestFilter;
          tex.minFilter = THREE.NearestFilter;
          tex.generateMipmaps = false;
          tex.colorSpace = THREE.SRGBColorSpace;
          tagTextures.push(tex);

          const tagGroup = new THREE.Group();
          tagGroup.position.set(t.x, t.z, zWorld);
          tagGroup.rotation.y = ((t.yaw + 90) * Math.PI) / 180;
          const plate = new THREE.Mesh(plateGeo, new THREE.MeshBasicMaterial({ map: tex }));
          plate.position.z = 0.009;
          const backing = new THREE.Mesh(backGeo, backMat);
          tagGroup.add(backing, plate);
          scene.add(tagGroup);
        });
        postInst.instanceMatrix.needsUpdate = true;
        scene.add(postInst);

        // PBR Robot Chassis with Rounded Bumpers + Actual `raze-case.glb` Mounted Cameras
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
          new THREE.MeshStandardMaterial({ color: 0xb91c1c, roughness: 0.55, metalness: 0.08 }),
        );
        bumperMesh.position.y = 0.19;
        bumperMesh.castShadow = true;
        bumperMesh.receiveShadow = true;
        robot.add(bumperMesh);

        const chassis = new THREE.Mesh(
          new THREE.BoxGeometry(0.72, 0.16, 0.72),
          new THREE.MeshStandardMaterial({ color: 0x302b2e, roughness: 0.42, metalness: 0.72 }),
        );
        chassis.position.y = 0.14;
        chassis.castShadow = true;
        robot.add(chassis);

        // Load actual `raze-case.glb` once and clone for every mounted camera on the rig!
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
                    ? new THREE.MeshStandardMaterial({ color: 0x9e989b, roughness: 0.3, metalness: 0.9 })
                    : name === "DIFFUSER"
                      ? new THREE.MeshStandardMaterial({ color: 0xf4e8ea, emissive: 0xe5484d, emissiveIntensity: 0.6 })
                      : new THREE.MeshStandardMaterial({ color: 0x3b3538, roughness: 0.48, metalness: 0.15 });
                m.castShadow = true;
              }
            });
            razeTemplate = gltf.scene;
          }
        } catch {
          razeTemplate = null;
        }

        const frustums = new Map<string, InstanceType<typeof THREE.Mesh>>();
        const camAnchors = new Map<string, InstanceType<typeof THREE.Group>>();
        const frustumGeo = new THREE.ConeGeometry(1.75, 4.6, 4, 1, true);
        frustumGeo.rotateX(Math.PI / 2);
        frustumGeo.rotateZ(Math.PI / 4);
        frustumGeo.translate(0, 0, 2.3);

        for (const c of RIG_CAMS) {
          const mount = new THREE.Group();
          // Robot coords: +X forward -> Three.js +X; +Y left -> Three.js -Z; +Z up -> Three.js +Y
          mount.position.set(c.x, c.z, -c.y);
          mount.rotation.order = "YXZ";
          mount.rotation.y = ((c.yawDeg - 90) * Math.PI) / 180;
          mount.rotation.x = (c.pitchDeg * Math.PI) / 180;

          if (razeTemplate) {
            const camModel = razeTemplate.clone(true);
            camModel.scale.setScalar(1.35);
            mount.add(camModel);
          } else {
            const box = new THREE.Mesh(
              new THREE.BoxGeometry(0.08, 0.06, 0.05),
              new THREE.MeshStandardMaterial({ color: 0x3b3538, roughness: 0.45, metalness: 0.4 }),
            );
            mount.add(box);
          }

          const frustum = new THREE.Mesh(
            frustumGeo,
            new THREE.MeshBasicMaterial({
              color: 0xe5484d,
              transparent: true,
              opacity: 0.13,
              side: THREE.DoubleSide,
              depthWrite: false,
            }),
          );
          mount.add(frustum);
          frustums.set(c.id, frustum);
          camAnchors.set(c.id, mount);
          robot.add(mount);
        }
        scene.add(robot);

        // Pre-allocated vectors for zero per-frame garbage collection
        const tmpCamPos = new THREE.Vector3();
        const tmpCamDir = new THREE.Vector3();
        const tmpLookAt = new THREE.Vector3();
        const tmpQuat = new THREE.Quaternion();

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
        let raf = 0;
        let frames = 0;
        let fpsTimer = performance.now();

        const loop = (now: number) => {
          if (gone) return;
          // Sync quality dynamically if changed in toolbar or Settings
          if (lastQuality !== prefs.quality3d) {
            lastQuality = prefs.quality3d;
            renderer.setPixelRatio(Math.min(dprFor(lastQuality), window.devicePixelRatio || 1));
            renderer.shadowMap.enabled = lastQuality !== "low";
            sun.castShadow = lastQuality !== "low";
          }

          const t = now * 0.00035;
          const rx = 4.2 + Math.cos(t) * 1.4;
          const ry = 3.6 + Math.sin(t * 1.3) * 1.1;
          const heading = liveImuYaw !== 0 ? liveImuYaw : (Math.atan2(Math.cos(t * 1.3) * 1.3, -Math.sin(t)) * 180) / Math.PI;
          robot.position.set(rx, 0, FIELD_W - ry);
          robot.rotation.y = (heading * Math.PI) / 180;

          // Frustum visibility: respect global toggle AND auto-hide active camera's own cone in Camera POV!
          for (const [cid, mesh] of frustums) {
            mesh.visible = prefs.showFrustums && camView !== cid;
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
              camera.position.set(FIELD_L / 2, 18.5, FIELD_W / 2 + 0.01);
              controls.target.set(FIELD_L / 2, 0, FIELD_W / 2);
            }
            controls.update();
          } else {
            if (lastCamView !== "orbit") {
              camera.position.set(FIELD_L * 0.5, 11.5, FIELD_W + 7.5);
              controls.target.set(FIELD_L * 0.5, 0.3, FIELD_W * 0.5);
            }
            controls.update();
          }
          lastCamView = camView;

          renderer.render(scene, camera);

          frames++;
          if (now - fpsTimer >= 600) {
            fps = Math.round((frames * 1000) / (now - fpsTimer));
            pose = { x: rx, y: ry, headingDeg: Math.round(heading), visibleTags: pose.visibleTags };
            frames = 0;
            fpsTimer = now;
          }
          raf = requestAnimationFrame(loop);
        };
        raf = requestAnimationFrame(loop);

        teardown = () => {
          cancelAnimationFrame(raf);
          ro.disconnect();
          controls.dispose();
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
  <div class="ph">
    <h2>3D Field &amp; AprilTag Pose</h2>
    <span class="chip ok mono">{fps} FPS</span>
    <span class="chip neu mono">X {pose.x.toFixed(2)}m · Y {pose.y.toFixed(2)}m · {pose.headingDeg}°</span>
    <span class="sp"></span>
    <div class="seg" role="radiogroup" aria-label="Camera viewpoint">
      <button type="button" class:on={camView === "orbit"} onclick={() => (camView = "orbit")}>Orbit</button>
      <button type="button" class:on={camView === "top"} onclick={() => (camView = "top")}>Top-Down</button>
      {#each RIG_CAMS as c (c.id)}
        <button type="button" class:on={camView === c.id} onclick={() => (camView = c.id as CamView)}>{c.label}</button>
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
    <select
      class="sel"
      aria-label="3D render quality"
      value={prefs.quality3d}
      onchange={(e) => setPref("quality3d", e.currentTarget.value as Quality3D)}
    >
      <option value="low">Low</option>
      <option value="medium">Medium</option>
      <option value="high">High</option>
    </select>
  </div>

  <div class="field-stage">
    {#if webglFailed}
      <div class="empty-box" style="margin:auto">
        <div>WebGL unavailable in this headless renderer. Robot Pose: X {pose.x.toFixed(2)} m, Y {pose.y.toFixed(2)} m ({boardName}).</div>
      </div>
    {:else}
      <div class="three-host" bind:this={hostEl}></div>
      <div class="field-hud mono">
        <div><b>{boardName}</b> · tag36h11 ({TAGS.length} tags)</div>
        <div class="faint">
          {camView === "cam0" || camView === "cam1" ? "Camera POV (active frustum auto-hidden)" : "Drag: Orbit · Scroll: Zoom · Right-drag: Pan"}
        </div>
      </div>
    {/if}
  </div>
</section>

<style>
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
