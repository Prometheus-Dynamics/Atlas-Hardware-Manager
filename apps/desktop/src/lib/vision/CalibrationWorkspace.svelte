<script lang="ts">
  // Separate Dedicated Calibration & 3D Robot Mount Studio:
  // - Left: Interactive Three.js 3D Robot Chassis with configurable dimensions, alliance bumpers
  //   featuring rendered Team Number textures, and live-positioned `raze-case.glb` CAD camera +
  //   translucent FOV frustum for visual mounting verification.
  // - Right: Extrinsics (X/Y/Z/Roll/Pitch/Yaw), Robot Chassis & Bumper Team # settings, and
  //   Lens Intrinsics Calibration (Pinhole/Fisheye, fx/fy/cx/cy, distortion, ChArUco capture).
  import { onMount } from "svelte";
  import Icon from "../ui/Icon.svelte";

  let { boardName = "" }: { boardName?: string } = $props();

  let subTab = $state<"mount" | "intrinsics">("mount");

  // Robot chassis & bumpers
  let robotLength = $state(0.76);
  let robotWidth = $state(0.72);
  let teamNumber = $state("6390");
  let alliance = $state<"red" | "blue">("red");

  // Raze camera mount extrinsics (robot center frame: +X forward, +Y left, +Z up)
  let mountX = $state(0.28);
  let mountY = $state(0.0);
  let mountZ = $state(0.46);
  let mountRoll = $state(0);
  let mountPitch = $state(18);
  let mountYaw = $state(0);
  let showFrustum = $state(true);

  // Intrinsics calibration
  let lensModel = $state("OpenCV Pinhole (OV9782)");
  let samples = $state(24);
  let savedNote = $state("");
  let webglFailed = $state(false);

  let hostEl = $state<HTMLDivElement | null>(null);
  let fallbackCanvas = $state<HTMLCanvasElement | null>(null);

  let syncSceneFn: (() => void) | null = null;
  $effect(() => {
    void [robotLength, robotWidth, teamNumber, alliance, mountX, mountY, mountZ, mountRoll, mountPitch, mountYaw, showFrustum];
    syncSceneFn?.();
  });

  onMount(() => {
    let gone = false;
    let stopThree = () => {};

    void (async () => {
      try {
        const THREE = await import("three");
        const { GLTFLoader } = await import("three/examples/jsm/loaders/GLTFLoader.js");
        const { RoomEnvironment } = await import("three/examples/jsm/environments/RoomEnvironment.js");
        const { OrbitControls } = await import("three/examples/jsm/controls/OrbitControls.js");
        if (gone || !hostEl) return;

        const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, powerPreference: "high-performance" });
        renderer.setPixelRatio(Math.min(2, window.devicePixelRatio || 1));
        renderer.toneMapping = THREE.ACESFilmicToneMapping;
        renderer.shadowMap.enabled = true;
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        const pmrem = new THREE.PMREMGenerator(renderer);
        const env = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
        scene.environment = env;
        scene.environmentIntensity = 0.85;

        const camera = new THREE.PerspectiveCamera(42, 1, 0.02, 20);
        camera.position.set(1.25, 0.92, 1.35);
        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.dampingFactor = 0.1;
        controls.target.set(0, 0.28, 0);
        controls.update();

        scene.add(new THREE.HemisphereLight(0xf6ecee, 0x161214, 0.7));
        const key = new THREE.DirectionalLight(0xffffff, 2.0);
        key.position.set(2.0, 3.2, 2.0);
        key.castShadow = true;
        scene.add(key);

        const grid = new THREE.GridHelper(3.0, 20, 0xe5484d, 0x2a2225);
        scene.add(grid);

        // World Z-up (robot +X forward, +Y left, +Z up) mapped to Three.js Y-up.
        const robotRoot = new THREE.Group();
        scene.add(robotRoot);

        const chassisGroup = new THREE.Group();
        robotRoot.add(chassisGroup);

        const camMount = new THREE.Group();
        robotRoot.add(camMount);

        // Load real CAD `raze-case.glb` scaled slightly up for crisp visibility on a full 0.8m chassis.
        const razeHolder = new THREE.Group();
        camMount.add(razeHolder);
        try {
          const gltf = await new GLTFLoader().loadAsync("/models/raze-case.glb");
          if (gone) return;
          gltf.scene.scale.setScalar(1.35);
          // Case lens is +Z; align +Z along robot +X forward (+90 deg about Y).
          gltf.scene.rotation.y = Math.PI / 2;
          razeHolder.add(gltf.scene);
        } catch {
          const box = new THREE.Mesh(
            new THREE.BoxGeometry(0.06, 0.07, 0.09),
            new THREE.MeshStandardMaterial({ color: 0xe5484d, roughness: 0.4 }),
          );
          razeHolder.add(box);
        }

        // Translucent FOV frustum pointing forward (+X).
        const frustum = new THREE.Mesh(
          new THREE.ConeGeometry(0.42, 0.95, 4, 1, true),
          new THREE.MeshBasicMaterial({ color: 0xe5484d, transparent: true, opacity: 0.14, side: THREE.DoubleSide }),
        );
        frustum.rotation.z = Math.PI / 2;
        frustum.rotation.x = Math.PI / 4;
        frustum.position.set(0.48, 0, 0);
        const frustumWire = new THREE.Mesh(
          new THREE.ConeGeometry(0.42, 0.95, 4, 1, true),
          new THREE.MeshBasicMaterial({ color: 0xff8085, wireframe: true, transparent: true, opacity: 0.45 }),
        );
        frustumWire.rotation.copy(frustum.rotation);
        frustumWire.position.copy(frustum.position);
        const frustumGroup = new THREE.Group();
        frustumGroup.add(frustum, frustumWire);
        camMount.add(frustumGroup);

        const makeBumperTex = (num: string, colorHex: string) => {
          const c = document.createElement("canvas");
          c.width = 512;
          c.height = 128;
          const ctx = c.getContext("2d");
          if (ctx) {
            ctx.fillStyle = colorHex;
            ctx.fillRect(0, 0, 512, 128);
            ctx.fillStyle = "#ffffff";
            ctx.font = "bold 76px monospace";
            ctx.textAlign = "center";
            ctx.textBaseline = "middle";
            ctx.fillText(num || "6390", 256, 68);
          }
          const tex = new THREE.CanvasTexture(c);
          tex.needsUpdate = true;
          return tex;
        };

        const syncScene = () => {
          chassisGroup.clear();
          const L = Math.max(0.4, Math.min(1.2, robotLength));
          const W = Math.max(0.4, Math.min(1.2, robotWidth));

          // Aluminum bellypan + swerve frame.
          const frame = new THREE.Mesh(
            new THREE.BoxGeometry(L, 0.08, W),
            new THREE.MeshStandardMaterial({ color: 0x9ca3af, metalness: 0.78, roughness: 0.3 }),
          );
          frame.position.y = 0.09;
          chassisGroup.add(frame);

          // Colored alliance bumpers with rendered Team Number texture on all 4 sides.
          const hex = alliance === "red" ? "#c8282f" : "#1d4ed8";
          const tex = makeBumperTex(teamNumber, hex);
          const sideMat = new THREE.MeshStandardMaterial({ map: tex, roughness: 0.65 });
          const capMat = new THREE.MeshStandardMaterial({ color: hex, roughness: 0.7 });
          const bH = 0.125;
          const bT = 0.075;

          const frontBumper = new THREE.Mesh(new THREE.BoxGeometry(bT, bH, W + bT * 2), [sideMat, sideMat, capMat, capMat, capMat, capMat]);
          frontBumper.position.set(L / 2 + bT / 2, 0.11, 0);
          const backBumper = frontBumper.clone();
          backBumper.position.x = -(L / 2 + bT / 2);

          const leftBumper = new THREE.Mesh(new THREE.BoxGeometry(L, bH, bT), [capMat, capMat, capMat, capMat, sideMat, sideMat]);
          leftBumper.position.set(0, 0.11, -(W / 2 + bT / 2));
          const rightBumper = leftBumper.clone();
          rightBumper.position.z = W / 2 + bT / 2;

          // Mast post connecting bellypan to mounted camera.
          const mast = new THREE.Mesh(
            new THREE.CylinderGeometry(0.014, 0.014, Math.max(0.05, mountZ - 0.1), 12),
            new THREE.MeshStandardMaterial({ color: 0x4b5563, metalness: 0.65, roughness: 0.35 }),
          );
          mast.position.set(mountX, 0.1 + Math.max(0.05, mountZ - 0.1) / 2, -mountY);

          // Forward +X arrow indicator on chassis.
          const fwd = new THREE.ArrowHelper(new THREE.Vector3(1, 0, 0), new THREE.Vector3(0, 0.14, 0), L * 0.65, 0x10b981, 0.09, 0.05);
          chassisGroup.add(frontBumper, backBumper, leftBumper, rightBumper, mast, fwd);

          // Position & orient Raze CAD camera (robot +X forward -> Three +X, robot +Y left -> Three -Z, robot +Z up -> Three +Y).
          camMount.position.set(mountX, mountZ, -mountY);
          camMount.rotation.order = "YXZ";
          camMount.rotation.set(
            (mountRoll * Math.PI) / 180,
            (mountYaw * Math.PI) / 180,
            (mountPitch * Math.PI) / 180,
          );
          frustumGroup.visible = showFrustum;
        };

        syncSceneFn = syncScene;
        syncScene();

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
          controls.update();
          renderer.render(scene, camera);
          raf = requestAnimationFrame(loop);
        };
        raf = requestAnimationFrame(loop);

        stopThree = () => {
          cancelAnimationFrame(raf);
          ro.disconnect();
          controls.dispose();
          env.dispose();
          pmrem.dispose();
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
</script>

<div class="cal-wrap" data-workspace="calibration">
  <!-- Left: Interactive 3D Robot Chassis + Bumpers + Positioned Raze CAD -->
  <section class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>3D Robot Mount &amp; Camera Alignment</h2>
      <span class="chip acc mono">Team {teamNumber}</span>
      <span class="sp"></span>
      <button type="button" class="btn sm {showFrustum ? 'pri' : 'quiet'}" onclick={() => (showFrustum = !showFrustum)}>
        {showFrustum ? "FOV Frustum ON" : "FOV Frustum OFF"}
      </button>
    </div>
    <div class="stage3d">
      {#if webglFailed}
        <canvas bind:this={fallbackCanvas} width="520" height="320" class="fallback"></canvas>
      {:else}
        <div class="three-host" bind:this={hostEl}></div>
      {/if}
      <div class="hud-chip mono faint">
        +X Forward (Green) · {boardName}: ({mountX.toFixed(2)}, {mountY.toFixed(2)}, {mountZ.toFixed(2)}) m · Pitch {mountPitch}° · Yaw {mountYaw}°
      </div>
    </div>
  </section>

  <!-- Right: Extrinsics / Bumpers vs Lens Intrinsics Calibration -->
  <section class="panel fill" style="min-height:0">
    <div class="tabbar">
      <button type="button" class:on={subTab === "mount"} onclick={() => (subTab = "mount")}>Robot Mount</button>
      <button type="button" class:on={subTab === "intrinsics"} onclick={() => (subTab = "intrinsics")}>Lens Intrinsics</button>
    </div>

    <div class="pb fill" style="gap:9px;overflow-y:auto">
      {#if savedNote}<div class="note ok">{savedNote}</div>{/if}

      {#if subTab === "mount"}
        <div class="sec-lbl">Robot Chassis &amp; Bumpers</div>
        <div class="row-2">
          <label class="fld"><span>Team #</span><input class="inp mono" bind:value={teamNumber} /></label>
          <div class="fld">
            <span>Bumper Color</span>
            <div class="seg">
              <button type="button" class:on={alliance === "red"} onclick={() => (alliance = "red")}>Red</button>
              <button type="button" class:on={alliance === "blue"} onclick={() => (alliance = "blue")}>Blue</button>
            </div>
          </div>
        </div>
        <div class="row-2">
          <label class="fld"><span>Length (m)</span><input type="number" step="0.02" class="inp mono" bind:value={robotLength} /></label>
          <label class="fld"><span>Width (m)</span><input type="number" step="0.02" class="inp mono" bind:value={robotWidth} /></label>
        </div>

        <div class="sec-lbl" style="margin-top:4px">Camera Extrinsics ({boardName})</div>
        <div class="sl-row"><span>Forward X</span><input type="range" min="-0.6" max="0.6" step="0.01" bind:value={mountX} /><b class="mono">{mountX.toFixed(2)}m</b></div>
        <div class="sl-row"><span>Left Y</span><input type="range" min="-0.6" max="0.6" step="0.01" bind:value={mountY} /><b class="mono">{mountY.toFixed(2)}m</b></div>
        <div class="sl-row"><span>Height Z</span><input type="range" min="0.1" max="1.2" step="0.01" bind:value={mountZ} /><b class="mono">{mountZ.toFixed(2)}m</b></div>
        <div class="sl-row"><span>Pitch</span><input type="range" min="-45" max="60" step="1" bind:value={mountPitch} /><b class="mono">{mountPitch}°</b></div>
        <div class="sl-row"><span>Yaw</span><input type="range" min="-180" max="180" step="1" bind:value={mountYaw} /><b class="mono">{mountYaw}°</b></div>
        <div class="sl-row"><span>Roll</span><input type="range" min="-45" max="45" step="1" bind:value={mountRoll} /><b class="mono">{mountRoll}°</b></div>

        <div style="display:flex;gap:6px;margin-top:auto">
          <button type="button" class="btn pri" onclick={() => (savedNote = `Saved 3D mount for ${boardName} (${mountX.toFixed(2)}, ${mountY.toFixed(2)}, ${mountZ.toFixed(2)} m).`)}>
            <Icon name="check" />Save mount transform
          </button>
          <button type="button" class="btn quiet" onclick={() => { mountX = 0.28; mountY = 0; mountZ = 0.46; mountPitch = 18; mountYaw = 0; mountRoll = 0; }}>
            Reset
          </button>
        </div>
      {:else}
        <div class="sec-lbl">Camera Lens Model</div>
        <select class="sel" bind:value={lensModel}>
          <option>OpenCV Pinhole (OV9782)</option>
          <option>OpenCV Fisheye (Wide 120°)</option>
          <option>Brown-Conrady 8-param</option>
        </select>

        <div class="intr-box mono">
          <div><span class="faint">Focal fx / fy</span><span>892.4 / 891.8 px</span></div>
          <div><span class="faint">Principal cx / cy</span><span>640.2 / 399.5 px</span></div>
          <div><span class="faint">Distortion k1, k2</span><span>-0.0842, 0.0217</span></div>
          <div><span class="faint">Reprojection RMS</span><span style="color:var(--ok-fg)">0.19 px</span></div>
          <div><span class="faint">Captured boards</span><span>{samples} frames</span></div>
        </div>

        <div style="display:flex;gap:6px;margin-top:auto">
          <button type="button" class="btn pri" onclick={() => { samples += 1; savedNote = `Captured ChArUco calibration frame #${samples}.`; }}>
            <Icon name="camera" />Capture ChArUco Frame
          </button>
          <button type="button" class="btn" onclick={() => (savedNote = `Solved intrinsics (${lensModel}, RMS 0.19 px) for ${boardName}.`)}>
            Solve &amp; Save
          </button>
        </div>
      {/if}
    </div>
  </section>
</div>

<style>
  .cal-wrap {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.6fr) minmax(270px, 0.95fr);
    gap: 10px;
  }
  @media (max-width: 920px) {
    .cal-wrap {
      grid-template-columns: 1fr;
    }
  }
  .stage3d {
    position: relative;
    flex: 1;
    min-height: 280px;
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
  .hud-chip {
    position: absolute;
    left: 10px;
    bottom: 8px;
    padding: 4px 9px;
    border-radius: 5px;
    background: var(--glass);
    border: 1px solid var(--glass-border);
    font-size: 10px;
    pointer-events: none;
  }
  .sec-lbl {
    font-size: 10.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--fg-muted);
  }
  .row-2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .fld {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
  }
  .sl-row {
    display: grid;
    grid-template-columns: 74px minmax(0, 1fr) 52px;
    align-items: center;
    gap: 8px;
    font-size: 11px;
  }
  .sl-row b {
    text-align: right;
  }
  .intr-box {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 9px 11px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11px;
  }
  .intr-box > div {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
</style>
