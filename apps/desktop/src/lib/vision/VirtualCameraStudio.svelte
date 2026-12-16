<script lang="ts">
  // Virtual Camera Devices (Gaia `helios-sim` .simbundle manager) + Interactive GPU 3D Studio (`#/virtual`):
  // - Manage signed Gaia `.simbundle` archives, spawn/configure/pose/stop real `helios-sim` virtual boards
  //   that auto-appear in Atlas BOARDS & SENSORS, and stream Three.js GPU frames (incl. custom .glb CAD)
  //   directly into any running `helios-sim` instance via `sim_cam.push_frame`.
  // - 100% offline Three.js PBR studio (FRC 2026 REBUILT, FTC 2027 BIOBUZZ, ChArUco Target, Macbeth ColorChecker)
  //   with WASD + Mouse Look + real GLSL Brown-Conrady Pinhole & Kannala-Brandt Fisheye lens distortion.
  import { onMount } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import Notice from "../ui/Notice.svelte";
  import { go } from "../stores/route.svelte";
  import { inventory } from "../stores/app.svelte";
  import {
    WAYPOINT_PRESETS,
    addCurrentPoseWaypoint,
    applyVirtualOpticsPreset,
    applyWaypointPreset,
    clearCustomVirtualModel,
    computeVirtualIntrinsics,
    loadCustomVirtualModelFile,
    persistVirtualCam,
    resetVirtualPose,
    setVirtualResolution,
    virtualCam,
    virtualEngine,
    virtualRuntime,
    type VirtualLightingPreset,
    type VirtualMotionMode,
    type VirtualSceneKind,
  } from "./virtualCamera.svelte";
  import {
    configureSimCam,
    fetchRemoteSimReleases,
    fetchSimBundleStatus,
    fetchSimCamInstances,
    installRemoteSimBundle,
    installSimBundle,
    revertToBuiltinSimBundle,
    setPoseSimCam,
    simCamStream,
    spawnSimCam,
    startStreamingToSimCam,
    stopSimCam,
    stopStreamingToSimCam,
    type RemoteSimRelease,
    type SimBundleStatus,
    type SimCamInstance,
  } from "./simCamClient.svelte";

  type WorkspaceMode = "devices" | "studio";
  let mode = $state<WorkspaceMode>("devices");

  function resolveDeviceKey(inst: SimCamInstance): string | null {
    const devs = inventory().devices;
    const hit = devs.find(
      (d) =>
        (inst.board_id && d.id === inst.board_id) ||
        (inst.serial && (d.serial === inst.serial || d.id.endsWith(`:${inst.serial}`))) ||
        (inst.orion_addr && d.identity.address === inst.orion_addr) ||
        (inst.name && (d.name === inst.name || d.identity.name === inst.name)),
    );
    return hit?.id ?? inst.board_id ?? null;
  }

  function nudgePose(field: "x" | "y" | "z" | "yawDeg" | "pitchDeg" | "rollDeg", delta: number) {
    virtualCam.motionMode = "manual";
    const next = Number((virtualCam[field] + delta).toFixed(field.endsWith("Deg") ? 1 : 3));
    virtualCam[field] = next;
    persistVirtualCam();
  }

  // ---- 3D Studio viewport state ----
  let viewportEl = $state<HTMLDivElement | null>(null);
  let fileInputEl = $state<HTMLInputElement | null>(null);
  let controlTab = $state<"scene" | "optics" | "cad">("scene");
  let draggingLook = $state(false);
  let lastPtrX = 0;
  let lastPtrY = 0;

  // ---- Gaia .simbundle + helios-sim Device Manager state ----
  let bundleStatus = $state<SimBundleStatus | null>(null);
  let bundleLoading = $state(false);
  let instances = $state<SimCamInstance[]>([]);
  let instancesLoading = $state(false);
  let simNotice = $state<{ tone: "ok" | "warn" | "err"; text: string } | null>(null);

  // Install modal state
  let showInstallModal = $state(false);
  let installPath = $state("");
  let installing = $state(false);
  let remoteReleases = $state<RemoteSimRelease[]>([]);
  let remoteErrors = $state<string[]>([]);
  let remoteLoading = $state(false);
  let remoteChecked = $state(false);
  let revertingBuiltin = $state(false);

  // Spawn Virtual Camera form state
  let spawnName = $state("sim-front");
  let spawnResPreset = $state<"1280x800" | "640x400" | "1920x1080" | "custom">("1280x800");
  let spawnW = $state(1280);
  let spawnH = $state(800);
  let spawnFps = $state(60);
  let spawnLens = $state<"fisheye" | "pinhole">("fisheye");
  let spawnHfov = $state(118);
  let spawnK1 = $state(-0.08);
  let spawnK2 = $state(0.015);
  let spawnK3 = $state(-0.004);
  let spawnK4 = $state(0.001);
  let spawnExposureUs = $state(1500);
  let spawnGainDb = $state(2.0);
  let spawnNoise = $state(0.01);
  let spawnScene = $state<"frc2026" | "ftc2027" | "charuco" | "macbeth" | "external">("frc2026");
  let spawnMotion = $state<"static" | "orbit" | "drive" | "charuco-sweep" | "pose-driven" | "waypoints">("orbit");
  let spawnMount = $state<[number, number, number, number, number, number]>([0.24, 0, 0.36, 0, -15, 0]);
  let spawnNt4 = $state("");
  let spawning = $state(false);

  // Per-instance live config & pose editor state
  let expandedPid = $state<number | null>(null);
  let liveScene = $state<"frc2026" | "ftc2027" | "charuco" | "macbeth" | "external">("frc2026");
  let liveMotion = $state<"static" | "orbit" | "drive" | "charuco-sweep" | "pose-driven" | "waypoints">("orbit");
  let liveExposureUs = $state(1500);
  let liveGainDb = $state(2.0);
  let liveNoise = $state(0.01);
  let liveHfov = $state(118);
  let liveRobotPose = $state<[number, number, number, number, number, number]>([2.0, 4.0, 0, 0, 0, 0]);
  let liveCamPose = $state<[number, number, number, number, number, number]>([0.24, 0, 0.36, 0, -15, 0]);
  let stoppingPid = $state<number | null>(null);

  const intrinsics = $derived.by(() => {
    void virtualCam.width;
    void virtualCam.height;
    void virtualCam.hfovDeg;
    void virtualCam.lensModel;
    void virtualCam.k1;
    void virtualCam.k2;
    void virtualCam.k3;
    void virtualCam.k4;
    return computeVirtualIntrinsics();
  });

  const SCENES: { id: VirtualSceneKind; label: string; desc: string }[] = [
    { id: "frc2026", label: "FRC 2026", desc: "Official REBUILT 3D field + tag36h11 AprilTags" },
    { id: "ftc2027", label: "FTC 2027", desc: "Official BIOBUZZ 3D field + FTC AprilTags" },
    { id: "empty-frc", label: "Empty FRC", desc: "Obstacle-free FRC carpet + guardrails + tags" },
    { id: "empty-ftc", label: "Empty FTC", desc: "Obstacle-free FTC 6×6 foam tiles + walls + tags" },
    { id: "open-grid", label: "Open World", desc: "Endless studio metric grid at origin" },
    { id: "charuco", label: "ChArUco", desc: "Real AprilTag 36h11 calibration target + sweep" },
    { id: "colorchecker", label: "ColorChecker", desc: "Macbeth 24-patch + 18% neutral gray card" },
  ];

  const MOTIONS: { id: VirtualMotionMode; label: string }[] = [
    { id: "manual", label: "Manual" },
    { id: "orbit", label: "Orbit" },
    { id: "waypoints", label: "Custom Path" },
    { id: "calib-sweep", label: "Calib Sweep" },
  ];

  const LIGHTS: { id: VirtualLightingPreset; label: string }[] = [
    { id: "arena", label: "Arena" },
    { id: "warm", label: "Warm" },
    { id: "cool", label: "Cool" },
    { id: "harsh", label: "Harsh" },
  ];

  const SIM_SCENES: { id: typeof spawnScene; label: string }[] = [
    { id: "frc2026", label: "FRC 2026" },
    { id: "ftc2027", label: "FTC 2027" },
    { id: "charuco", label: "ChArUco" },
    { id: "macbeth", label: "Macbeth" },
    { id: "external", label: "External GPU" },
  ];

  const SIM_MOTIONS: { id: typeof spawnMotion; label: string }[] = [
    { id: "static", label: "Static" },
    { id: "orbit", label: "Orbit" },
    { id: "drive", label: "Drive" },
    { id: "waypoints", label: "Custom Path" },
    { id: "charuco-sweep", label: "ChArUco Sweep" },
    { id: "pose-driven", label: "Pose-Driven" },
  ];

  function wireWaypointsPayload() {
    return virtualCam.waypoints.map((w) => ({
      x: w.x,
      y: w.y,
      z: w.z,
      yaw_deg: w.yawDeg,
      speed_mps: w.speedMps,
      dwell_s: w.dwellS,
    }));
  }

  function moveWaypoint(idx: number, delta: -1 | 1) {
    const next = idx + delta;
    if (next < 0 || next >= virtualCam.waypoints.length) return;
    const copy = [...virtualCam.waypoints];
    const [row] = copy.splice(idx, 1);
    copy.splice(next, 0, row!);
    virtualCam.waypoints = copy;
    persistVirtualCam();
  }

  function deleteWaypoint(id: string) {
    virtualCam.waypoints = virtualCam.waypoints.filter((w) => w.id !== id);
    persistVirtualCam();
  }

  async function syncWaypointsToRunningSims() {
    if (instances.length === 0) return;
    const payload = {
      motion: "waypoints",
      waypoints: wireWaypointsPayload(),
      waypoints_loop: virtualCam.waypointsLoop,
    };
    try {
      await Promise.all(instances.map((inst) => configureSimCam(inst, payload)));
      simNotice = { tone: "ok", text: `Synced ${virtualCam.waypoints.length} waypoints to ${instances.length} running helios-sim instance(s).` };
    } catch (e) {
      simNotice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  function applySpawnResPreset(preset: typeof spawnResPreset) {
    spawnResPreset = preset;
    if (preset === "1280x800") {
      spawnW = 1280;
      spawnH = 800;
    } else if (preset === "640x400") {
      spawnW = 640;
      spawnH = 400;
    } else if (preset === "1920x1080") {
      spawnW = 1920;
      spawnH = 1080;
    }
  }

  function formatBytes(bytes: number): string {
    if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(0)} KiB`;
    return `${bytes} B`;
  }

  async function refreshBundleStatus() {
    bundleLoading = true;
    try {
      bundleStatus = await fetchSimBundleStatus();
    } catch {
      // Desktop RPC may be unavailable in pure browser preview; keep graceful empty state.
    } finally {
      bundleLoading = false;
    }
  }

  async function refreshInstances() {
    instancesLoading = true;
    try {
      instances = await fetchSimCamInstances();
    } catch {
      // Non-fatal in pure browser mode.
    } finally {
      instancesLoading = false;
    }
  }

  async function handleInstallBundle(opts: { path?: string; pick?: boolean }) {
    installing = true;
    simNotice = null;
    try {
      const res = await installSimBundle(opts);
      if (res.cancelled) return;
      if (res.installed) {
        simNotice = {
          tone: "ok",
          text: `Installed Gaia helios-sim ${res.version ?? ""} (verified by ${res.signed_by ?? "trusted key"}).`,
        };
        showInstallModal = false;
        installPath = "";
        await refreshBundleStatus();
      }
    } catch (e) {
      simNotice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      installing = false;
    }
  }

  async function handleCheckRemoteReleases() {
    remoteLoading = true;
    remoteErrors = [];
    try {
      const res = await fetchRemoteSimReleases();
      remoteReleases = res.releases;
      remoteErrors = res.errors;
      remoteChecked = true;
    } catch (e) {
      remoteErrors = [e instanceof Error ? e.message : String(e)];
      remoteChecked = true;
    } finally {
      remoteLoading = false;
    }
  }

  async function handleInstallRemote(rel: RemoteSimRelease) {
    installing = true;
    simNotice = null;
    try {
      const res = await installRemoteSimBundle(rel.url, rel.filename);
      if (res.installed) {
        simNotice = {
          tone: "ok",
          text: `Downloaded & installed ${rel.filename} (${res.version ?? rel.tag}, verified by ${res.signed_by ?? "trusted key"}).`,
        };
        showInstallModal = false;
        await refreshBundleStatus();
      }
    } catch (e) {
      simNotice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      installing = false;
    }
  }

  async function handleRevertBuiltin() {
    revertingBuiltin = true;
    simNotice = null;
    try {
      const res = await revertToBuiltinSimBundle();
      if (res.reverted) {
        simNotice = {
          tone: "ok",
          text: `Reverted to built-in Gaia helios-sim ${res.version ?? ""}.`,
        };
        showInstallModal = false;
        await refreshBundleStatus();
      }
    } catch (e) {
      simNotice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      revertingBuiltin = false;
    }
  }

  async function handleSpawn() {
    if (spawning) return;
    spawning = true;
    simNotice = null;
    try {
      const inst = await spawnSimCam({
        name: spawnName.trim() || "sim-cam",
        width: Math.max(160, Math.round(spawnW)),
        height: Math.max(120, Math.round(spawnH)),
        fps: Math.max(1, Math.min(240, Number(spawnFps) || 60)),
        hfov: Math.max(20, Math.min(170, Number(spawnHfov) || 90)),
        lens: spawnLens,
        scene: spawnScene,
        motion: spawnMotion,
        exposure_us: Math.max(1, Math.round(Number(spawnExposureUs) || 1500)),
        gain_db: Number(spawnGainDb) || 0,
        noise: Number(spawnNoise) || 0,
        k1: spawnK1,
        k2: spawnK2,
        k3: spawnK3,
        k4: spawnK4,
        mount: [...spawnMount],
        waypoints: spawnMotion === "waypoints" ? wireWaypointsPayload() : undefined,
        waypoints_loop: spawnMotion === "waypoints" ? virtualCam.waypointsLoop : undefined,
        nt4: spawnNt4.trim() || undefined,
      });
      simNotice = {
        tone: "ok",
        text: `Spawned ${inst.name} (PID ${inst.pid} · ${inst.orion_addr}). Auto-discovering in BOARDS & SENSORS.`,
      };
      // Increment default name suffix so spawning a 2nd virtual camera is 1 click!
      const m = spawnName.match(/^(.*?)(\d+)$/);
      if (m) spawnName = `${m[1]}${Number(m[2]) + 1}`;
      else spawnName = `${spawnName}-2`;
      await refreshInstances();
    } catch (e) {
      simNotice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      spawning = false;
    }
  }

  function openInstanceControls(inst: SimCamInstance) {
    if (expandedPid === inst.pid) {
      expandedPid = null;
      return;
    }
    expandedPid = inst.pid;
    const cfg = (inst.config ?? {}) as Record<string, unknown>;
    if (typeof cfg.scene === "string" && SIM_SCENES.some((s) => s.id === cfg.scene)) {
      liveScene = cfg.scene as typeof liveScene;
    }
    if (typeof cfg.motion === "string" && SIM_MOTIONS.some((m) => m.id === cfg.motion)) {
      liveMotion = cfg.motion as typeof liveMotion;
    }
    if (typeof cfg.exposure_us === "number") liveExposureUs = cfg.exposure_us;
    if (typeof cfg.gain_db === "number") liveGainDb = cfg.gain_db;
    if (typeof cfg.noise === "number") liveNoise = cfg.noise;
    if (typeof cfg.hfov === "number") liveHfov = cfg.hfov;
  }

  async function applyLiveConfig(inst: SimCamInstance) {
    try {
      await configureSimCam(inst, {
        scene: liveScene,
        motion: liveMotion,
        exposure_us: Math.max(1, Math.round(Number(liveExposureUs) || 1500)),
        gain_db: liveGainDb,
        noise: liveNoise,
        hfov: liveHfov,
        ...(liveMotion === "waypoints"
          ? { waypoints: wireWaypointsPayload(), waypoints_loop: virtualCam.waypointsLoop }
          : {}),
      });
      simNotice = { tone: "ok", text: `Updated live config on ${inst.name}.` };
      await refreshInstances();
    } catch (e) {
      simNotice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  async function applyLivePose(inst: SimCamInstance) {
    try {
      await setPoseSimCam(inst, {
        robot_pose: [...liveRobotPose],
        camera_pose: [...liveCamPose],
      });
      simNotice = { tone: "ok", text: `Updated pose on ${inst.name}.` };
    } catch (e) {
      simNotice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  async function handleStop(inst: SimCamInstance) {
    stoppingPid = inst.pid;
    simNotice = null;
    try {
      await stopSimCam(inst);
      if (expandedPid === inst.pid) expandedPid = null;
      simNotice = { tone: "ok", text: `Stopped ${inst.name} (PID ${inst.pid}).` };
      await refreshInstances();
    } catch (e) {
      simNotice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      stoppingPid = null;
    }
  }

  function toggleGpuStream(inst: SimCamInstance) {
    if (simCamStream.targetSimUrl === inst.sim_url) {
      stopStreamingToSimCam();
    } else {
      void startStreamingToSimCam(inst);
    }
  }

  function selectScene(kind: VirtualSceneKind) {
    virtualCam.scene = kind;
    resetVirtualPose(kind);
    if (kind === "charuco") {
      virtualCam.motionMode = "calib-sweep";
    } else if (kind === "colorchecker") {
      virtualCam.motionMode = "manual";
    }
    persistVirtualCam();
  }

  function onPointerDown(e: PointerEvent) {
    if (e.button !== 0) return;
    if (virtualCam.motionMode !== "manual") {
      virtualCam.motionMode = "manual";
    }
    draggingLook = true;
    lastPtrX = e.clientX;
    lastPtrY = e.clientY;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onPointerMove(e: PointerEvent) {
    if (!draggingLook) return;
    const dx = e.clientX - lastPtrX;
    const dy = e.clientY - lastPtrY;
    lastPtrX = e.clientX;
    lastPtrY = e.clientY;
    virtualCam.yawDeg = Number((((virtualCam.yawDeg - dx * 0.25 + 540) % 360) - 180).toFixed(1));
    virtualCam.pitchDeg = Number(Math.max(-85, Math.min(85, virtualCam.pitchDeg - dy * 0.22)).toFixed(1));
  }

  function onPointerUp(e: PointerEvent) {
    if (!draggingLook) return;
    draggingLook = false;
    if ((e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId)) {
      (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
    }
    persistVirtualCam();
  }

  function onWheel(e: WheelEvent) {
    e.preventDefault();
    if (virtualCam.motionMode !== "manual") {
      virtualCam.motionMode = "manual";
    }
    const step = (e.deltaY > 0 ? -0.18 : 0.18) * (e.shiftKey ? 2.5 : 1.0);
    const yawRad = (virtualCam.yawDeg * Math.PI) / 180;
    virtualCam.x = Number((virtualCam.x - Math.sin(yawRad) * step).toFixed(3));
    virtualCam.z = Number((virtualCam.z - Math.cos(yawRad) * step).toFixed(3));
    persistVirtualCam();
  }

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === "Escape" && showInstallModal && !installing) {
      showInstallModal = false;
      return;
    }
    if (mode !== "studio") return;
    const tag = document.activeElement?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    const k = e.key.toLowerCase();
    if (k === "r") {
      resetVirtualPose();
      return;
    }
    if (["w", "a", "s", "d", "q", "e", "shift"].includes(k)) {
      if (virtualCam.motionMode !== "manual" && k !== "shift") {
        virtualCam.motionMode = "manual";
      }
      virtualEngine.heldKeys.add(k);
    }
  }

  function onKeyUp(e: KeyboardEvent) {
    virtualEngine.heldKeys.delete(e.key.toLowerCase());
  }

  function onFileSelected(e: Event) {
    const inp = e.currentTarget as HTMLInputElement;
    const file = inp.files?.[0];
    if (file) loadCustomVirtualModelFile(file);
    inp.value = "";
  }

  $effect(() => {
    if (mode !== "studio") {
      virtualEngine.heldKeys.clear();
      return;
    }
    const el = viewportEl;
    if (!el) return;
    void virtualEngine.attachHost(el);
    return () => {
      virtualEngine.heldKeys.clear();
      virtualEngine.detachHost(el);
    };
  });

  onMount(() => {
    void refreshBundleStatus();
    void refreshInstances();
    const timer = setInterval(() => {
      if (document.hidden) return;
      if (mode === "devices" || instances.length > 0) {
        void refreshInstances();
      }
    }, 2500);
    return () => {
      clearInterval(timer);
      virtualEngine.heldKeys.clear();
    };
  });
</script>

<svelte:window onkeydown={onKeyDown} onkeyup={onKeyUp} />

<Page title="Virtual Devices" crumb="Gaia helios-sim & 3D Scene Controller" grid="grid-template-columns:minmax(0,1fr);grid-template-rows:minmax(0,1fr);">
  {#snippet actions()}
    <div class="seg vc-mode-seg" role="tablist" aria-label="Virtual camera workspace mode">
      <button
        type="button"
        class:on={mode === "devices"}
        data-vc-tab="devices"
        onclick={() => {
          mode = "devices";
          void refreshBundleStatus();
          void refreshInstances();
        }}
      >
        <Icon name="chip" />Virtual Devices ({instances.length})
      </button>
      <button type="button" class:on={mode === "studio"} data-vc-tab="studio" onclick={() => (mode = "studio")}>
        <Icon name="aperture" />3D Scene &amp; Pose
      </button>
    </div>

    {#if simCamStream.targetName}
      <button
        type="button"
        class="btn sm ok"
        title="Streaming 3D Studio GPU canvas frames to {simCamStream.targetName}; click to stop"
        onclick={stopStreamingToSimCam}
      >
        <Icon name="bolt" />GPU → {simCamStream.targetName} ({simCamStream.pushedFps} FPS) ×
      </button>
    {/if}

    {#if mode === "studio"}
      <button type="button" class="btn sm quiet" onclick={() => resetVirtualPose()}>
        <Icon name="retry" />Reset Pose
      </button>
    {:else}
      {#if bundleStatus?.installed}
        <span class="chip ok mono" data-sim-builtin-chip>
          {bundleStatus.builtin ? `Built-in helios-sim ${bundleStatus.version ?? ""}` : `helios-sim ${bundleStatus.version ?? ""}`}
        </span>
      {/if}
      <button type="button" class="btn sm {bundleStatus?.installed ? 'quiet' : 'pri'}" data-sim-install-open onclick={() => (showInstallModal = true)}>
        <Icon name="download" />{bundleStatus?.installed ? "Update Bundle…" : "Install .simbundle…"}
      </button>
    {/if}
  {/snippet}

  {#if mode === "devices"}
    <div class="sim-layout" data-workspace="virtual-devices">
      <!-- Compact helios-sim Runtime Status Bar (hides noisy Quick-Install banner when built-in sim is ready) -->
      <section class="panel sim-banner" class:sim-banner-compact={bundleStatus?.installed}>
        <div class="sim-banner-left">
          <span class="chip {bundleStatus?.installed ? 'ok' : 'warn'} mono">
            {#if bundleStatus?.installed}
              {bundleStatus.builtin
                ? `Built-in helios-sim ${bundleStatus.version ?? ""}`
                : `Gaia Bundle · ${bundleStatus.version ?? "installed"}`}
            {:else}
              helios-sim Not Found
            {/if}
          </span>
          {#if bundleStatus?.installed && bundleStatus.bundle_dir}
            <span class="faint mono sim-path" title={bundleStatus.bundle_dir}>{bundleStatus.bundle_dir}</span>
          {:else}
            <span class="faint" style="font-size:11.5px">
              Provide a signed Gaia <code>helios-sim-*.simbundle</code> archive to spawn real Orion/Styx/Daedalus virtual camera boards.
            </span>
          {/if}
        </div>
        <div class="sim-banner-right">
          {#if (bundleStatus?.available_bundles?.length ?? 0) > 0 && !bundleStatus?.installed}
            <button
              type="button"
              class="btn sm pri"
              disabled={installing}
              onclick={() => void handleInstallBundle({ path: bundleStatus!.available_bundles[0]!.path })}
            >
              <Icon name="bolt" />Install {bundleStatus!.available_bundles[0]!.filename}
            </button>
          {/if}
          {#if bundleStatus?.installed && !bundleStatus?.builtin && bundleStatus?.has_builtin}
            <button
              type="button"
              class="btn sm quiet"
              data-sim-revert-builtin
              disabled={revertingBuiltin || installing}
              onclick={() => void handleRevertBuiltin()}
            >
              <Icon name="retry" />{revertingBuiltin ? "Reverting…" : "Revert to Built-in"}
            </button>
          {/if}
          <button type="button" class="btn sm quiet" onclick={() => (showInstallModal = true)}>
            <Icon name="upload" />{bundleStatus?.installed ? "Update Bundle…" : "Choose .simbundle…"}
          </button>
          <button
            type="button"
            class="btn sm quiet"
            disabled={bundleLoading || instancesLoading}
            onclick={() => {
              void refreshBundleStatus();
              void refreshInstances();
            }}
          >
            <Icon name="retry" />Refresh
          </button>
        </div>
      </section>

      {#if simNotice}
        <Notice
          tone={simNotice.tone}
          text={simNotice.text}
          autoDismissMs={simNotice.tone === "ok" ? 4000 : 0}
          ondismiss={() => (simNotice = null)}
        />
      {/if}

      <div class="sim-columns">
        <!-- Left: Spawn Virtual Camera Form -->
        <section class="panel fill sim-spawn-panel">
          <div class="sim-sec-head">
            <span>Spawn Virtual Camera (<code>helios-sim</code>)</span>
            <span class="faint mono" style="font-size:10px">Real Orion + Styx + Daedalus + Eidos</span>
          </div>

          <div class="sim-form-body">
            <div class="sim-grid2">
              <label class="nf">
                <span class="faint">Camera Name</span>
                <input type="text" class="inp mono" bind:value={spawnName} placeholder="sim-front" />
              </label>
              <label class="nf">
                <span class="faint">Frame Rate (FPS)</span>
                <input type="number" class="inp mono" min="1" max="240" bind:value={spawnFps} />
              </label>
            </div>

            <div class="sim-field">
              <span class="faint">Resolution</span>
              <div class="seg" style="width:100%">
                <button type="button" style="flex:1" class:on={spawnResPreset === "1280x800"} onclick={() => applySpawnResPreset("1280x800")}>1280×800</button>
                <button type="button" style="flex:1" class:on={spawnResPreset === "640x400"} onclick={() => applySpawnResPreset("640x400")}>640×400</button>
                <button type="button" style="flex:1" class:on={spawnResPreset === "1920x1080"} onclick={() => applySpawnResPreset("1920x1080")}>1920×1080</button>
                <button type="button" style="flex:1" class:on={spawnResPreset === "custom"} onclick={() => applySpawnResPreset("custom")}>Custom</button>
              </div>
              {#if spawnResPreset === "custom"}
                <div class="sim-grid2" style="margin-top:5px">
                  <label class="nf"><span class="faint">Width</span><input type="number" class="inp mono" min="160" max="3840" bind:value={spawnW} /></label>
                  <label class="nf"><span class="faint">Height</span><input type="number" class="inp mono" min="120" max="2160" bind:value={spawnH} /></label>
                </div>
              {/if}
            </div>

            <div class="sim-grid2">
              <div class="sim-field">
                <span class="faint">Lens Model</span>
                <div class="seg" style="width:100%">
                  <button type="button" style="flex:1" class:on={spawnLens === "fisheye"} onclick={() => (spawnLens = "fisheye")}>Fisheye</button>
                  <button type="button" style="flex:1" class:on={spawnLens === "pinhole"} onclick={() => (spawnLens = "pinhole")}>Pinhole</button>
                </div>
              </div>
              <label class="nf">
                <span class="faint">Horizontal FOV (°)</span>
                <input type="number" class="inp mono" min="25" max="170" step="1" bind:value={spawnHfov} />
              </label>
            </div>

            <div class="sim-field">
              <span class="faint">Distortion Coefficients (k1..k4)</span>
              <div class="sim-grid4">
                <label class="nf"><span class="faint">k1</span><input type="number" class="inp mono" step="0.005" bind:value={spawnK1} /></label>
                <label class="nf"><span class="faint">k2</span><input type="number" class="inp mono" step="0.002" bind:value={spawnK2} /></label>
                <label class="nf"><span class="faint">k3</span><input type="number" class="inp mono" step="0.001" bind:value={spawnK3} /></label>
                <label class="nf"><span class="faint">k4</span><input type="number" class="inp mono" step="0.001" bind:value={spawnK4} /></label>
              </div>
            </div>

            <div class="sim-field">
              <span class="faint">Sensor ISP</span>
              <div class="sim-grid3">
                <label class="nf"><span class="faint">Exposure (µs)</span><input type="number" class="inp mono" min="50" max="30000" step="100" bind:value={spawnExposureUs} /></label>
                <label class="nf"><span class="faint">Gain (dB)</span><input type="number" class="inp mono" min="0" max="24" step="0.5" bind:value={spawnGainDb} /></label>
                <label class="nf"><span class="faint">Noise σ</span><input type="number" class="inp mono" min="0" max="0.2" step="0.005" bind:value={spawnNoise} /></label>
              </div>
            </div>

            <div class="sim-grid2">
              <label class="nf">
                <span class="faint">Scene</span>
                <select class="inp" bind:value={spawnScene}>
                  {#each SIM_SCENES as s (s.id)}
                    <option value={s.id}>{s.label}</option>
                  {/each}
                </select>
              </label>
              <label class="nf">
                <span class="faint">Motion</span>
                <select class="inp" bind:value={spawnMotion}>
                  {#each SIM_MOTIONS as m (m.id)}
                    <option value={m.id}>{m.label}</option>
                  {/each}
                </select>
              </label>
            </div>

            <div class="sim-field">
              <span class="faint">Mount Pose (m / deg: X, Y, Z, Roll, Pitch, Yaw)</span>
              <div class="sim-grid3">
                <label class="nf"><span class="faint">X (m)</span><input type="number" class="inp mono" step="0.01" bind:value={spawnMount[0]} /></label>
                <label class="nf"><span class="faint">Y (m)</span><input type="number" class="inp mono" step="0.01" bind:value={spawnMount[1]} /></label>
                <label class="nf"><span class="faint">Z (m)</span><input type="number" class="inp mono" step="0.01" bind:value={spawnMount[2]} /></label>
                <label class="nf"><span class="faint">Roll (°)</span><input type="number" class="inp mono" step="1" bind:value={spawnMount[3]} /></label>
                <label class="nf"><span class="faint">Pitch (°)</span><input type="number" class="inp mono" step="1" bind:value={spawnMount[4]} /></label>
                <label class="nf"><span class="faint">Yaw (°)</span><input type="number" class="inp mono" step="1" bind:value={spawnMount[5]} /></label>
              </div>
            </div>

            <label class="nf">
              <span class="faint">NT4 Server (optional, e.g. <code>127.0.0.1:5810</code>)</span>
              <input type="text" class="inp mono" bind:value={spawnNt4} placeholder="Optional WPILib NT4 broker" />
            </label>

            <button
              type="button"
              class="btn pri"
              style="margin-top:4px"
              data-sim-spawn-btn
              disabled={spawning || !bundleStatus?.installed}
              onclick={() => void handleSpawn()}
            >
              <Icon name="bolt" />{spawning ? "Spawning Virtual Camera…" : "Spawn Virtual Camera"}
            </button>
          </div>
        </section>

        <!-- Right: Running Virtual Camera Instances -->
        <section class="panel fill sim-list-panel">
          <div class="sim-sec-head">
            <span>Running Virtual Camera Devices ({instances.length})</span>
            <span class="faint mono" style="font-size:10px">Atlas-spawned &amp; external CLI / WPILib</span>
          </div>

          <div class="sim-list-body">
            {#if instances.length === 0}
              <div class="empty-box" style="margin:auto;max-width:420px;text-align:center">
                <Icon name="chip" sm={false} />
                <div style="font-weight:600">No running virtual cameras detected</div>
                <div class="faint" style="font-size:11.5px;line-height:1.45">
                  Spawn one on the left, or launch <code>helios-sim run</code> from a terminal / WPILib simulation — Atlas auto-discovers every live instance in <code>{bundleStatus?.runtime_dir ?? "$XDG_RUNTIME_DIR/helios-sim"}</code> and lists it in <strong>BOARDS &amp; SENSORS</strong>.
                </div>
              </div>
            {:else}
              {#each instances as inst (inst.pid)}
                {@const streamingHere = simCamStream.targetSimUrl === inst.sim_url}
                {@const isExpanded = expandedPid === inst.pid}
                {@const deviceKey = resolveDeviceKey(inst)}
                <article class="sim-inst-card" data-sim-instance={inst.name}>
                  <div class="sim-inst-head">
                    <div class="sim-inst-title">
                      <span class="sim-dot" class:on={inst.online}></span>
                      <strong>{inst.name}</strong>
                      <span class="chip {inst.owned ? 'acc' : 'neu'} mono">{inst.owned ? "Atlas" : "External"}</span>
                      <span class="chip neu mono">PID {inst.pid}</span>
                    </div>
                    <div class="sim-inst-actions">
                      {#if deviceKey}
                        <button
                          type="button"
                          class="btn sm pri"
                          data-sim-open-device={inst.name}
                          onclick={() => go("board", deviceKey)}
                        >
                          <Icon name="external" />Open Device
                        </button>
                      {/if}
                      <button
                        type="button"
                        class="btn sm {streamingHere ? 'ok' : ''}"
                        data-sim-stream-gpu={inst.name}
                        title="Capture Atlas 3D Studio GPU canvas (incl. custom .glb models) and push live frames into this virtual camera"
                        onclick={() => toggleGpuStream(inst)}
                      >
                        <Icon name="aperture" />{streamingHere ? `Streaming GPU (${simCamStream.pushedFps} FPS)` : "Stream 3D Studio GPU View → Camera"}
                      </button>
                      <button type="button" class="btn sm quiet" onclick={() => openInstanceControls(inst)}>
                        <Icon name="sliders" />{isExpanded ? "Hide Controls" : "Live Config & Pose"}
                      </button>
                      <button
                        type="button"
                        class="btn sm quiet"
                        disabled={stoppingPid === inst.pid}
                        onclick={() => void handleStop(inst)}
                      >
                        <Icon name="stop" />{stoppingPid === inst.pid ? "Stopping…" : "Stop"}
                      </button>
                    </div>
                  </div>

                  <div class="sim-inst-meta mono">
                    <span>Orion: <b>{inst.orion_addr}</b></span>
                    {#if inst.http_url}<span>Web: <b>{inst.http_url}</b></span>{/if}
                    <span>Control: <b>{inst.sim_url}</b></span>
                    {#if inst.serial}<span>Serial: <b>{inst.serial}</b></span>{/if}
                  </div>

                  {#if streamingHere && simCamStream.lastError}
                    <Notice tone="warn" text={`GPU push warning: ${simCamStream.lastError}`} />
                  {/if}

                  {#if isExpanded}
                    <div class="sim-live-controls">
                      <div class="sim-grid3">
                        <label class="nf">
                          <span class="faint">Scene</span>
                          <select class="inp" bind:value={liveScene}>
                            {#each SIM_SCENES as s (s.id)}
                              <option value={s.id}>{s.label}</option>
                            {/each}
                          </select>
                        </label>
                        <label class="nf">
                          <span class="faint">Motion</span>
                          <select class="inp" bind:value={liveMotion}>
                            {#each SIM_MOTIONS as m (m.id)}
                              <option value={m.id}>{m.label}</option>
                            {/each}
                          </select>
                        </label>
                        <label class="nf">
                          <span class="faint">HFOV (°)</span>
                          <input type="number" class="inp mono" min="25" max="170" bind:value={liveHfov} />
                        </label>
                        <label class="nf">
                          <span class="faint">Exposure (µs)</span>
                          <input type="number" class="inp mono" min="50" max="30000" step="100" bind:value={liveExposureUs} />
                        </label>
                        <label class="nf">
                          <span class="faint">Gain (dB)</span>
                          <input type="number" class="inp mono" min="0" max="24" step="0.5" bind:value={liveGainDb} />
                        </label>
                        <label class="nf">
                          <span class="faint">Noise σ</span>
                          <input type="number" class="inp mono" min="0" max="0.2" step="0.005" bind:value={liveNoise} />
                        </label>
                      </div>
                      <div style="display:flex;justify-content:flex-end">
                        <button type="button" class="btn sm pri" onclick={() => void applyLiveConfig(inst)}>
                          Apply Live Config
                        </button>
                      </div>

                      <div class="sim-pose-row">
                        <div class="faint" style="font-size:10.5px;font-weight:600">Robot Pose [x, y, z, r, p, y]</div>
                        <div class="sim-grid6">
                          {#each liveRobotPose as _, idx (idx)}
                            <input type="number" class="inp mono" step="0.05" bind:value={liveRobotPose[idx]} />
                          {/each}
                        </div>
                        <div class="faint" style="font-size:10.5px;font-weight:600">Camera Mount Pose [x, y, z, r, p, y]</div>
                        <div class="sim-grid6">
                          {#each liveCamPose as _, idx (idx)}
                            <input type="number" class="inp mono" step="0.05" bind:value={liveCamPose[idx]} />
                          {/each}
                        </div>
                        <div style="display:flex;justify-content:flex-end">
                          <button type="button" class="btn sm" onclick={() => void applyLivePose(inst)}>
                            Push Live Pose
                          </button>
                        </div>
                      </div>
                    </div>
                  {/if}
                </article>
              {/each}
            {/if}
          </div>
        </section>
      </div>
    </div>
  {:else}
  <div class="vc-layout" data-workspace="virtual-camera">
    <!-- Left: Interactive GPU 3D Viewport + Live Optical HUD -->
    <section class="panel fill vc-stage-panel" style="min-height:0">
      <div class="vc-topbar">
        <div class="seg" role="radiogroup" aria-label="Virtual scene">
          {#each SCENES as s (s.id)}
            <button
              type="button"
              class:on={virtualCam.scene === s.id}
              title={s.desc}
              data-vc-scene={s.id}
              onclick={() => selectScene(s.id)}
            >
              {s.label}
            </button>
          {/each}
        </div>
        <span class="sp"></span>
        <div class="seg" role="radiogroup" aria-label="Studio resolution" data-vc-res>
          <button type="button" class:on={virtualCam.width === 640} onclick={() => setVirtualResolution("640x400")}>640×400</button>
          <button type="button" class:on={virtualCam.width === 1280} onclick={() => setVirtualResolution("1280x800")}>1280×800</button>
          <button type="button" class:on={virtualCam.width === 1920} onclick={() => setVirtualResolution("1920x1080")}>1920×1080</button>
        </div>
        <span class="chip ok mono" data-vc-fps>{virtualRuntime.fps} FPS</span>
        <span class="chip acc mono">
          {intrinsics.lens === "fisheye" ? "Fisheye" : "Pinhole"} · H {intrinsics.hfovDeg.toFixed(0)}° · V {intrinsics.vfovDeg.toFixed(0)}° · D {intrinsics.dfovDeg.toFixed(0)}°
        </span>
      </div>

      <div
        class="vc-viewport"
        class:dragging={draggingLook}
        role="application"
        aria-label="Interactive virtual camera viewport"
        onpointerdown={onPointerDown}
        onpointermove={onPointerMove}
        onpointerup={onPointerUp}
        onpointercancel={onPointerUp}
        onwheel={onWheel}
      >
        {#if virtualRuntime.webglFailed}
          <div class="empty-box" style="margin:auto">
            <Icon name="aperture" sm={false} />
            <div>WebGL unavailable in this renderer.</div>
          </div>
        {:else}
          <div class="vc-canvas-host" bind:this={viewportEl}></div>
        {/if}

        <div class="vc-hud-bottom mono">
          <span>fx {intrinsics.fx.toFixed(1)} · fy {intrinsics.fy.toFixed(1)} · cx {intrinsics.cx.toFixed(0)} · cy {intrinsics.cy.toFixed(0)}</span>
          <span class="sp"></span>
          <span>Pose ({virtualCam.x.toFixed(2)}, {virtualCam.y.toFixed(2)}, {virtualCam.z.toFixed(2)}) m · Y {virtualCam.yawDeg.toFixed(0)}° P {virtualCam.pitchDeg.toFixed(0)}° R {virtualCam.rollDeg.toFixed(0)}°</span>
        </div>

        <div class="vc-controls-hint mono">
          Drag: Look · Scroll: Dolly · WASD/QE: Move · Shift: Fast · R: Reset
        </div>
      </div>
    </section>

    <!-- Right: Tabbed Studio Controls Rail -->
    <aside class="panel fill vc-rail" style="min-height:0">
      <div class="vc-rail-tabs">
        <div class="seg" style="width:100%">
          <button type="button" style="flex:1" class:on={controlTab === "scene"} onclick={() => (controlTab = "scene")}>
            Scene &amp; Pose
          </button>
          <button type="button" style="flex:1" class:on={controlTab === "optics"} onclick={() => (controlTab = "optics")}>
            Optics &amp; ISP
          </button>
          <button type="button" style="flex:1" class:on={controlTab === "cad"} onclick={() => (controlTab = "cad")}>
            Custom CAD
          </button>
        </div>
      </div>

      <div class="vc-rail-body">
        {#if controlTab === "scene"}
          <div class="vc-card">
            <div class="vc-card-title">Camera Motion Preset</div>
            <div class="seg" style="width:100%">
              {#each MOTIONS as m (m.id)}
                <button
                  type="button"
                  style="flex:1"
                  class:on={virtualCam.motionMode === m.id}
                  onclick={() => {
                    virtualCam.motionMode = m.id;
                    if (m.id === "waypoints") virtualEngine.resetWaypointClock();
                    persistVirtualCam();
                  }}
                >
                  {m.label}
                </button>
              {/each}
            </div>
          </div>

          {#if virtualCam.motionMode === "waypoints"}
            <div class="vc-card" data-vc-waypoints>
              <div class="vc-row">
                <span class="vc-card-title" style="margin:0">Waypoint Trajectory ({virtualCam.waypoints.length})</span>
                <div style="display:flex;gap:4px;align-items:center">
                  <button
                    type="button"
                    class="btn sm {virtualCam.waypointsPlaying ? 'pri' : 'quiet'}"
                    onclick={() => {
                      virtualCam.waypointsPlaying = !virtualCam.waypointsPlaying;
                      persistVirtualCam();
                    }}
                  >
                    <Icon name={virtualCam.waypointsPlaying ? "pause" : "play"} />{virtualCam.waypointsPlaying ? "Pause" : "Play"}
                  </button>
                  <label class="vc-wp-loop mono">
                    <input
                      type="checkbox"
                      checked={virtualCam.waypointsLoop}
                      onchange={(e) => {
                        virtualCam.waypointsLoop = (e.currentTarget as HTMLInputElement).checked;
                        persistVirtualCam();
                      }}
                    />
                    Loop
                  </label>
                </div>
              </div>
              <div style="display:flex;gap:4px;flex-wrap:wrap">
                {#each Object.entries(WAYPOINT_PRESETS) as [key, p] (key)}
                  <button
                    type="button"
                    class="btn sm quiet"
                    onclick={() => applyWaypointPreset(key as keyof typeof WAYPOINT_PRESETS)}
                  >
                    {p.label}
                  </button>
                {/each}
                <button type="button" class="btn sm" onclick={addCurrentPoseWaypoint}>
                  + Add Current Pose
                </button>
                {#if instances.length > 0}
                  <button type="button" class="btn sm pri" onclick={() => void syncWaypointsToRunningSims()}>
                    Sync → Sim ({instances.length})
                  </button>
                {/if}
              </div>
              <div class="vc-wp-list">
                {#each virtualCam.waypoints as wp, i (wp.id)}
                  <div class="vc-wp-row">
                    <div class="vc-wp-head mono">
                      <b>#{i + 1}</b>
                      <span class="sp"></span>
                      <button type="button" class="btn sm quiet" disabled={i === 0} onclick={() => moveWaypoint(i, -1)} title="Move up">↑</button>
                      <button type="button" class="btn sm quiet" disabled={i === virtualCam.waypoints.length - 1} onclick={() => moveWaypoint(i, 1)} title="Move down">↓</button>
                      <button type="button" class="btn sm quiet" onclick={() => deleteWaypoint(wp.id)} title="Delete waypoint">×</button>
                    </div>
                    <div class="vc-wp-grid mono">
                      <label class="nf"><span class="faint">X</span><input type="number" class="inp mono" step="0.1" bind:value={wp.x} onchange={persistVirtualCam} /></label>
                      <label class="nf"><span class="faint">Y</span><input type="number" class="inp mono" step="0.1" bind:value={wp.y} onchange={persistVirtualCam} /></label>
                      <label class="nf"><span class="faint">Z</span><input type="number" class="inp mono" step="0.05" bind:value={wp.z} onchange={persistVirtualCam} /></label>
                      <label class="nf"><span class="faint">Yaw°</span><input type="number" class="inp mono" step="5" bind:value={wp.yawDeg} onchange={persistVirtualCam} /></label>
                      <label class="nf"><span class="faint">m/s</span><input type="number" class="inp mono" min="0.1" max="8" step="0.1" bind:value={wp.speedMps} onchange={persistVirtualCam} /></label>
                      <label class="nf"><span class="faint">Dwell</span><input type="number" class="inp mono" min="0" max="10" step="0.1" bind:value={wp.dwellS} onchange={persistVirtualCam} /></label>
                    </div>
                  </div>
                {/each}
              </div>
            </div>
          {/if}

          <div class="vc-card" data-vc-manual-pose>
            <div class="vc-card-title">Manual Rig Pose (unbounded m / deg)</div>
            <div class="vc-pose-grid mono">
              <label class="nf">
                <span class="faint">X (m)</span>
                <div class="vc-num-nudge">
                  <button type="button" class="btn sm quiet" onclick={() => nudgePose("x", -0.25)} title="X -0.25 m">−</button>
                  <input
                    type="number"
                    class="inp mono"
                    step="0.05"
                    data-vc-pose-x
                    value={virtualCam.x}
                    onchange={(e) => {
                      const v = Number((e.currentTarget as HTMLInputElement).value);
                      if (!Number.isFinite(v)) return;
                      virtualCam.motionMode = "manual";
                      virtualCam.x = v;
                      persistVirtualCam();
                    }}
                  />
                  <button type="button" class="btn sm quiet" onclick={() => nudgePose("x", 0.25)} title="X +0.25 m">+</button>
                </div>
              </label>
              <label class="nf">
                <span class="faint">Y Height (m)</span>
                <div class="vc-num-nudge">
                  <button type="button" class="btn sm quiet" onclick={() => nudgePose("y", -0.1)} title="Y -0.1 m">−</button>
                  <input
                    type="number"
                    class="inp mono"
                    step="0.05"
                    data-vc-pose-y
                    value={virtualCam.y}
                    onchange={(e) => {
                      const v = Number((e.currentTarget as HTMLInputElement).value);
                      if (!Number.isFinite(v)) return;
                      virtualCam.motionMode = "manual";
                      virtualCam.y = v;
                      persistVirtualCam();
                    }}
                  />
                  <button type="button" class="btn sm quiet" onclick={() => nudgePose("y", 0.1)} title="Y +0.1 m">+</button>
                </div>
              </label>
              <label class="nf">
                <span class="faint">Z Depth (m)</span>
                <div class="vc-num-nudge">
                  <button type="button" class="btn sm quiet" onclick={() => nudgePose("z", -0.25)} title="Z -0.25 m">−</button>
                  <input
                    type="number"
                    class="inp mono"
                    step="0.05"
                    data-vc-pose-z
                    value={virtualCam.z}
                    onchange={(e) => {
                      const v = Number((e.currentTarget as HTMLInputElement).value);
                      if (!Number.isFinite(v)) return;
                      virtualCam.motionMode = "manual";
                      virtualCam.z = v;
                      persistVirtualCam();
                    }}
                  />
                  <button type="button" class="btn sm quiet" onclick={() => nudgePose("z", 0.25)} title="Z +0.25 m">+</button>
                </div>
              </label>
              <label class="nf">
                <span class="faint">Yaw (°)</span>
                <div class="vc-num-nudge">
                  <button type="button" class="btn sm quiet" onclick={() => nudgePose("yawDeg", -5)} title="Yaw -5°">−</button>
                  <input
                    type="number"
                    class="inp mono"
                    step="1"
                    data-vc-pose-yaw
                    value={virtualCam.yawDeg}
                    onchange={(e) => {
                      const v = Number((e.currentTarget as HTMLInputElement).value);
                      if (!Number.isFinite(v)) return;
                      virtualCam.motionMode = "manual";
                      virtualCam.yawDeg = v;
                      persistVirtualCam();
                    }}
                  />
                  <button type="button" class="btn sm quiet" onclick={() => nudgePose("yawDeg", 5)} title="Yaw +5°">+</button>
                </div>
              </label>
              <label class="nf">
                <span class="faint">Pitch (°)</span>
                <div class="vc-num-nudge">
                  <button type="button" class="btn sm quiet" onclick={() => nudgePose("pitchDeg", -5)} title="Pitch -5°">−</button>
                  <input
                    type="number"
                    class="inp mono"
                    step="1"
                    data-vc-pose-pitch
                    value={virtualCam.pitchDeg}
                    onchange={(e) => {
                      const v = Number((e.currentTarget as HTMLInputElement).value);
                      if (!Number.isFinite(v)) return;
                      virtualCam.motionMode = "manual";
                      virtualCam.pitchDeg = v;
                      persistVirtualCam();
                    }}
                  />
                  <button type="button" class="btn sm quiet" onclick={() => nudgePose("pitchDeg", 5)} title="Pitch +5°">+</button>
                </div>
              </label>
              <label class="nf">
                <span class="faint">Roll (°)</span>
                <div class="vc-num-nudge">
                  <button type="button" class="btn sm quiet" onclick={() => nudgePose("rollDeg", -5)} title="Roll -5°">−</button>
                  <input
                    type="number"
                    class="inp mono"
                    step="1"
                    data-vc-pose-roll
                    value={virtualCam.rollDeg}
                    onchange={(e) => {
                      const v = Number((e.currentTarget as HTMLInputElement).value);
                      if (!Number.isFinite(v)) return;
                      virtualCam.motionMode = "manual";
                      virtualCam.rollDeg = v;
                      persistVirtualCam();
                    }}
                  />
                  <button type="button" class="btn sm quiet" onclick={() => nudgePose("rollDeg", 5)} title="Roll +5°">+</button>
                </div>
              </label>
            </div>
          </div>

          {#if virtualCam.scene === "charuco"}
            <div class="vc-card">
              <div class="vc-card-title">ChArUco Target Geometry (tag36h11)</div>
              <div class="vc-grid2">
                <label class="nf">
                  <span class="faint">Columns</span>
                  <input
                    type="number"
                    class="inp mono"
                    min="4"
                    max="14"
                    value={virtualCam.charucoCols}
                    onchange={(e) => {
                      virtualCam.charucoCols = Math.max(4, Math.min(14, Number((e.currentTarget as HTMLInputElement).value) || 7));
                      persistVirtualCam();
                    }}
                  />
                </label>
                <label class="nf">
                  <span class="faint">Rows</span>
                  <input
                    type="number"
                    class="inp mono"
                    min="3"
                    max="12"
                    value={virtualCam.charucoRows}
                    onchange={(e) => {
                      virtualCam.charucoRows = Math.max(3, Math.min(12, Number((e.currentTarget as HTMLInputElement).value) || 5));
                      persistVirtualCam();
                    }}
                  />
                </label>
                <label class="nf">
                  <span class="faint">Square (mm)</span>
                  <input
                    type="number"
                    class="inp mono"
                    min="12"
                    max="60"
                    value={virtualCam.charucoSquareMm}
                    onchange={(e) => {
                      virtualCam.charucoSquareMm = Math.max(12, Math.min(60, Number((e.currentTarget as HTMLInputElement).value) || 34));
                      persistVirtualCam();
                    }}
                  />
                </label>
                <label class="nf">
                  <span class="faint">Marker (mm)</span>
                  <input
                    type="number"
                    class="inp mono"
                    min="8"
                    max="56"
                    value={virtualCam.charucoMarkerMm}
                    onchange={(e) => {
                      virtualCam.charucoMarkerMm = Math.max(8, Math.min(virtualCam.charucoSquareMm - 2, Number((e.currentTarget as HTMLInputElement).value) || 26));
                      persistVirtualCam();
                    }}
                  />
                </label>
              </div>
            </div>
          {/if}
        {:else if controlTab === "optics"}
          <div class="vc-card">
            <div class="vc-card-title">Sensor Format &amp; Lens Presets</div>
            <div class="vc-row">
              <span class="faint">Resolution</span>
              <div class="seg">
                <button type="button" class:on={virtualCam.width === 640} onclick={() => setVirtualResolution("640x400")}>640×400</button>
                <button type="button" class:on={virtualCam.width === 1280} onclick={() => setVirtualResolution("1280x800")}>1280×800</button>
                <button type="button" class:on={virtualCam.width === 1920} onclick={() => setVirtualResolution("1920x1080")}>1920×1080</button>
              </div>
            </div>
            <div class="vc-row">
              <span class="faint">Frame Cap</span>
              <div class="seg">
                <button type="button" class:on={virtualCam.fpsCap === 30} onclick={() => { virtualCam.fpsCap = 30; persistVirtualCam(); }}>30 FPS</button>
                <button type="button" class:on={virtualCam.fpsCap === 60} onclick={() => { virtualCam.fpsCap = 60; persistVirtualCam(); }}>60 FPS</button>
              </div>
            </div>
            <div class="vc-row">
              <span class="faint">Lens Model</span>
              <div class="seg">
                <button type="button" class:on={virtualCam.lensModel === "pinhole"} onclick={() => { virtualCam.lensModel = "pinhole"; persistVirtualCam(); }}>Pinhole</button>
                <button type="button" class:on={virtualCam.lensModel === "fisheye"} onclick={() => { virtualCam.lensModel = "fisheye"; persistVirtualCam(); }}>Fisheye</button>
              </div>
            </div>
            <div style="display:flex;gap:4px;flex-wrap:wrap;margin-top:2px">
              <button type="button" class="btn sm quiet" onclick={() => applyVirtualOpticsPreset("rectilinear")}>Rectilinear (0)</button>
              <button type="button" class="btn sm quiet" onclick={() => applyVirtualOpticsPreset("raze150")}>Raze 150° Fisheye</button>
              <button type="button" class="btn sm quiet" onclick={() => applyVirtualOpticsPreset("wide-barrel")}>Wide Barrel</button>
            </div>
          </div>

          <div class="vc-card">
            <div class="vc-card-title">Lens Intrinsics &amp; Distortion (GPU Shader)</div>
            <StudioControl
              label="Horizontal FOV"
              value={virtualCam.hfovDeg}
              min={45}
              max={135}
              step={1}
              unit="°"
              onchange={(v) => { virtualCam.hfovDeg = v; persistVirtualCam(); }}
            />
            <StudioControl
              label="Radial k1"
              value={virtualCam.k1}
              min={-0.45}
              max={0.25}
              step={0.01}
              decimals={3}
              onchange={(v) => { virtualCam.k1 = v; persistVirtualCam(); }}
            />
            <StudioControl
              label="Radial k2"
              value={virtualCam.k2}
              min={-0.15}
              max={0.2}
              step={0.005}
              decimals={3}
              onchange={(v) => { virtualCam.k2 = v; persistVirtualCam(); }}
            />
            <StudioControl
              label="Radial k3"
              value={virtualCam.k3}
              min={-0.08}
              max={0.08}
              step={0.002}
              decimals={3}
              onchange={(v) => { virtualCam.k3 = v; persistVirtualCam(); }}
            />
            {#if virtualCam.lensModel === "fisheye"}
              <StudioControl
                label="Fisheye k4"
                value={virtualCam.k4}
                min={-0.04}
                max={0.04}
                step={0.002}
                decimals={3}
                onchange={(v) => { virtualCam.k4 = v; persistVirtualCam(); }}
              />
            {/if}
          </div>

          <div class="vc-card">
            <div class="vc-card-title">Sensor ISP &amp; Arena Lighting</div>
            <div class="seg" style="width:100%">
              {#each LIGHTS as l (l.id)}
                <button
                  type="button"
                  style="flex:1"
                  class:on={virtualCam.lighting === l.id}
                  onclick={() => { virtualCam.lighting = l.id; persistVirtualCam(); }}
                >
                  {l.label}
                </button>
              {/each}
            </div>
            <StudioControl
              label="Exposure Comp"
              value={virtualCam.exposureEv}
              min={-2.5}
              max={2.5}
              step={0.1}
              decimals={1}
              unit="EV"
              onchange={(v) => { virtualCam.exposureEv = v; persistVirtualCam(); }}
            />
            <StudioControl
              label="Sensor Gain"
              value={virtualCam.gain}
              min={0.5}
              max={4.0}
              step={0.1}
              decimals={2}
              unit="×"
              onchange={(v) => { virtualCam.gain = v; persistVirtualCam(); }}
            />
            <StudioControl
              label="White Balance"
              value={virtualCam.colorTempK}
              min={2500}
              max={8500}
              step={100}
              unit="K"
              onchange={(v) => { virtualCam.colorTempK = v; persistVirtualCam(); }}
            />
            <StudioControl
              label="WB Tint (G/M)"
              value={virtualCam.tint}
              min={-1.0}
              max={1.0}
              step={0.05}
              decimals={2}
              onchange={(v) => { virtualCam.tint = v; persistVirtualCam(); }}
            />
            <StudioControl
              label="Sensor Noise"
              value={virtualCam.noise}
              min={0}
              max={0.16}
              step={0.004}
              decimals={3}
              onchange={(v) => { virtualCam.noise = v; persistVirtualCam(); }}
            />
          </div>
        {:else}
          <div class="vc-card">
            <div class="vc-card-title">Custom Local .GLB / .GLTF Model</div>
            <div class="faint" style="font-size:11px;line-height:1.45">
              Drop in any robot CAD, custom game piece, or calibration prop directly into the active virtual scene.
            </div>
            <input
              bind:this={fileInputEl}
              type="file"
              accept=".glb,.gltf"
              style="display:none"
              onchange={onFileSelected}
            />
            <div style="display:flex;gap:6px;align-items:center">
              <button type="button" class="btn sm pri" onclick={() => fileInputEl?.click()}>
                <Icon name="upload" />Load .GLB / .GLTF…
              </button>
              {#if virtualCam.customModelName}
                <button type="button" class="btn sm quiet" onclick={clearCustomVirtualModel}>
                  <Icon name="trash" />Clear
                </button>
              {/if}
            </div>
            {#if virtualRuntime.modelLoading}
              <div class="faint mono" style="font-size:11px">Loading model…</div>
            {:else if virtualRuntime.modelError}
              <Notice tone="err" text={virtualRuntime.modelError} />
            {:else if virtualCam.customModelName}
              <div class="chip ok mono" style="align-self:flex-start">{virtualCam.customModelName}</div>
            {/if}
          </div>

          {#if virtualCam.customModelUrl}
            <div class="vc-card">
              <div class="vc-card-title">Model Transform</div>
              <StudioControl label="Pos X" value={virtualCam.customX} min={-8} max={8} step={0.05} decimals={2} unit="m" onchange={(v) => (virtualCam.customX = v)} />
              <StudioControl label="Pos Y" value={virtualCam.customY} min={-2} max={4} step={0.05} decimals={2} unit="m" onchange={(v) => (virtualCam.customY = v)} />
              <StudioControl label="Pos Z" value={virtualCam.customZ} min={-8} max={8} step={0.05} decimals={2} unit="m" onchange={(v) => (virtualCam.customZ = v)} />
              <StudioControl label="Rot X" value={virtualCam.customRxDeg} min={-180} max={180} step={5} unit="°" onchange={(v) => (virtualCam.customRxDeg = v)} />
              <StudioControl label="Rot Y" value={virtualCam.customRyDeg} min={-180} max={180} step={5} unit="°" onchange={(v) => (virtualCam.customRyDeg = v)} />
              <StudioControl label="Rot Z" value={virtualCam.customRzDeg} min={-180} max={180} step={5} unit="°" onchange={(v) => (virtualCam.customRzDeg = v)} />
              <StudioControl label="Scale" value={virtualCam.customScale} min={0.05} max={5.0} step={0.05} decimals={2} unit="×" onchange={(v) => (virtualCam.customScale = v)} />
            </div>
          {/if}
        {/if}
      </div>
    </aside>
  </div>
  {/if}

  {#if showInstallModal}
    <div
      class="sim-modal-backdrop"
      role="presentation"
      onclick={(e) => {
        if (e.target === e.currentTarget && !installing) showInstallModal = false;
      }}
    >
      <div class="sim-modal-card" role="dialog" aria-modal="true" aria-label="Install Gaia .simbundle">
        <div class="sim-modal-head">
          <strong>Install / Update Gaia <code>.simbundle</code></strong>
          <button type="button" class="btn sm quiet" disabled={installing} onclick={() => (showInstallModal = false)}>Close</button>
        </div>
        <div class="sim-modal-body">
          <p class="faint" style="font-size:11.5px;margin:0;line-height:1.45">
            Atlas verifies every <code>.simbundle</code> archive's Ed25519 <code>LMNSSIG1</code> signature (domain <code>"helios-sim"</code>) and <code>SHA256SUMS</code> before extracting.
          </p>

          <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap">
            <button
              type="button"
              class="btn sm pri"
              disabled={installing || revertingBuiltin}
              onclick={() => void handleInstallBundle({ pick: true })}
            >
              <Icon name="upload" />{installing ? "Verifying & Installing…" : "Choose .simbundle File…"}
            </button>
            <button
              type="button"
              class="btn sm"
              data-sim-check-remote
              disabled={remoteLoading || installing}
              onclick={() => void handleCheckRemoteReleases()}
            >
              <Icon name="download" />{remoteLoading ? "Checking Releases…" : "Check Remote Releases"}
            </button>
            {#if bundleStatus?.installed && !bundleStatus?.builtin && bundleStatus?.has_builtin}
              <button
                type="button"
                class="btn sm quiet"
                data-sim-revert-builtin-modal
                disabled={revertingBuiltin || installing}
                onclick={() => void handleRevertBuiltin()}
              >
                <Icon name="retry" />{revertingBuiltin ? "Reverting…" : "Revert to Built-in"}
              </button>
            {/if}
          </div>

          {#if remoteChecked}
            <div class="sim-avail-sec" data-sim-remote-list>
              <div class="faint" style="font-size:10.5px;font-weight:700;text-transform:uppercase;letter-spacing:0.05em">
                Remote GitHub Releases
              </div>
              {#if remoteReleases.length === 0}
                <div class="faint" style="font-size:11.5px">
                  No <code>helios-sim-*.simbundle</code> release assets found yet.
                  {#if remoteErrors.length > 0}
                    <span class="mono"> ({remoteErrors.join("; ")})</span>
                  {/if}
                </div>
              {:else}
                {#each remoteReleases as rel (rel.url)}
                  <div class="sim-avail-row">
                    <div style="min-width:0;flex:1">
                      <div class="mono" style="font-size:11.5px;font-weight:600">{rel.filename}</div>
                      <div class="faint mono sim-path" title={rel.url}>
                        {rel.repo} · {rel.tag} · {formatBytes(rel.size_bytes)}{rel.published_at ? ` · ${rel.published_at.slice(0, 10)}` : ""}
                      </div>
                    </div>
                    <button
                      type="button"
                      class="btn sm pri"
                      disabled={installing}
                      onclick={() => void handleInstallRemote(rel)}
                    >
                      {installing ? "Installing…" : "Download & Install"}
                    </button>
                  </div>
                {/each}
              {/if}
            </div>
          {/if}

          <div class="sim-path-row">
            <input
              type="text"
              class="inp mono"
              style="flex:1"
              bind:value={installPath}
              placeholder="/path/to/helios-sim-0.1.0-x86_64.simbundle"
            />
            <button
              type="button"
              class="btn sm"
              disabled={installing || !installPath.trim()}
              onclick={() => void handleInstallBundle({ path: installPath.trim() })}
            >
              Install Path
            </button>
          </div>

          {#if (bundleStatus?.available_bundles?.length ?? 0) > 0}
            <div class="sim-avail-sec">
              <div class="faint" style="font-size:10.5px;font-weight:700;text-transform:uppercase;letter-spacing:0.05em">
                Detected Local Bundles
              </div>
              {#each bundleStatus!.available_bundles as b (b.path)}
                <div class="sim-avail-row">
                  <div style="min-width:0;flex:1">
                    <div class="mono" style="font-size:11.5px;font-weight:600">{b.filename}</div>
                    <div class="faint mono sim-path" title={b.path}>{b.path} · {formatBytes(b.size_bytes)}</div>
                  </div>
                  <button
                    type="button"
                    class="btn sm pri"
                    disabled={installing}
                    onclick={() => void handleInstallBundle({ path: b.path })}
                  >
                    Install
                  </button>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      </div>
    </div>
  {/if}
</Page>

<style>
  .vc-layout {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 330px;
    gap: 6px;
    overflow: hidden;
  }
  @media (max-width: 980px) {
    .vc-layout {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(260px, 1fr) minmax(240px, 0.9fr);
    }
  }
  .vc-pose-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }
  .vc-num-nudge {
    display: flex;
    align-items: center;
    gap: 3px;
  }
  .vc-num-nudge input {
    flex: 1;
    min-width: 0;
    height: 24px;
    padding: 0 6px;
    font-size: 11px;
  }
  .vc-num-nudge button {
    width: 22px;
    height: 24px;
    padding: 0;
    justify-content: center;
    flex: none;
  }
  .vc-stage-panel {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .vc-topbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex-shrink: 0;
  }
  .vc-viewport {
    position: relative;
    flex: 1;
    min-height: 0;
    background: #0b0f17;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: grab;
  }
  .vc-viewport.dragging {
    cursor: grabbing;
  }
  .vc-canvas-host {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .vc-hud-bottom {
    position: absolute;
    left: 10px;
    right: 10px;
    bottom: 10px;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 5px 10px;
    border-radius: var(--r);
    background: rgba(11, 15, 23, 0.86);
    border: 1px solid rgba(255, 255, 255, 0.14);
    color: #e2e8f0;
    font-size: 10.5px;
    pointer-events: none;
  }
  .vc-controls-hint {
    position: absolute;
    top: 10px;
    right: 10px;
    padding: 4px 8px;
    border-radius: var(--r);
    background: rgba(11, 15, 23, 0.82);
    border: 1px solid rgba(255, 255, 255, 0.12);
    color: #cbd5e1;
    font-size: 10px;
    pointer-events: none;
  }
  .vc-rail {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .vc-rail-tabs {
    padding: 6px 8px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex-shrink: 0;
  }
  .vc-rail-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .vc-card {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 9px 10px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--inset);
  }
  .vc-card-title {
    font-size: 11px;
    font-weight: 700;
    color: var(--fg);
  }
  .vc-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
  }
  .vc-grid2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }

  /* ---- Gaia Virtual Camera Device Manager ---- */
  .vc-mode-seg button {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .sim-layout {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow: hidden;
  }
  .sim-banner {
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
    padding: 8px 12px;
    flex-shrink: 0;
  }
  .sim-banner-left,
  .sim-banner-right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    min-width: 0;
  }
  .sim-path {
    font-size: 10.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 440px;
  }
  .sim-columns {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 370px minmax(0, 1fr);
    gap: 8px;
    overflow: hidden;
  }
  @media (max-width: 1020px) {
    .sim-columns {
      grid-template-columns: minmax(0, 1fr);
      overflow-y: auto;
    }
  }
  .sim-spawn-panel,
  .sim-list-panel {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }
  .sim-sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11.5px;
    font-weight: 700;
    flex-shrink: 0;
  }
  .sim-form-body,
  .sim-list-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  .sim-list-body :global(.empty-box) {
    flex: 0 0 auto;
    padding: 28px 24px;
    gap: 8px;
  }
  .sim-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
  }
  .sim-grid2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }
  .sim-grid3 {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }
  .sim-grid4 {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 5px;
  }
  .sim-grid6 {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 4px;
  }
  .sim-inst-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--inset);
  }
  .sim-inst-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
  }
  .sim-inst-title {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
  }
  .sim-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--fg-faint);
  }
  .sim-dot.on {
    background: var(--ok);
    box-shadow: 0 0 8px var(--ok);
  }
  .sim-inst-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
  }
  .sim-inst-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    font-size: 10.5px;
    color: var(--fg-muted);
  }
  .sim-live-controls {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--hairline);
  }
  .sim-pose-row {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding-top: 6px;
    border-top: 1px dashed var(--hairline);
  }
  .sim-modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 1200;
    background: rgba(8, 12, 20, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }
  .sim-modal-card {
    width: min(560px, 100%);
    background: var(--glass);
    border: 1px solid var(--glass-border-strong);
    border-radius: var(--r);
    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.55);
    overflow: hidden;
  }
  .sim-modal-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 14px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 12.5px;
  }
  .sim-modal-body {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .sim-path-row {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .sim-avail-sec {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 6px;
    border-top: 1px solid var(--hairline);
  }
  .sim-avail-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 7px 9px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
  }
  .sim-banner-compact {
    padding: 5px 10px;
  }
  .vc-wp-loop {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--fg-muted);
    cursor: pointer;
  }
  .vc-wp-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 240px;
    overflow-y: auto;
    padding-right: 2px;
  }
  .vc-wp-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 6px 8px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--inset);
  }
  .vc-wp-head {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
  }
  .vc-wp-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 4px;
  }
  .vc-wp-grid .inp {
    height: 22px;
    padding: 0 5px;
    font-size: 10.5px;
  }
</style>
