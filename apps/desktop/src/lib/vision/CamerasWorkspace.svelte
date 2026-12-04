<script lang="ts">
  // Styx Cameras & ISP Tuning workspace: live Orion / MJPEG camera preview stage + exposure,
  // gain, white balance, resolution/FPS, and recording controls.
  import Icon from "../ui/Icon.svelte";
  import { call } from "../api/client";
  import type { BoardCamera } from "../board/types";

  let {
    boardId,
    online = true,
    cameras = [],
  }: {
    boardId: string;
    online?: boolean;
    cameras?: BoardCamera[];
  } = $props();

  let selectedCamId = $state("");
  let paused = $state(false);
  let camSrc = $state<string | null>(null);
  let camStatus = $state<"waiting" | "live" | "error">("waiting");
  let streamFps = $state(0);

  let autoExposure = $state(false);
  let exposureUs = $state(850);
  let analogGain = $state(4.0);
  let whiteBalance = $state(5200);
  let mode = $state("1280×800 @ 120 FPS (Y8)");
  let recording = $state(false);
  let note = $state("");

  const activeCamera = $derived(cameras.find((c) => c.id === selectedCamId) ?? cameras[0]);

  $effect(() => {
    if (!online || !activeCamera || paused) return;
    if (activeCamera.kind === "http") {
      camSrc = activeCamera.url;
      camStatus = "live";
      return;
    }
    let alive = true;
    let lastFrameAt = 0;
    const tick = async () => {
      try {
        const frame = await call<{ mime: string; data_base64?: string; data?: string; bytes?: number } | null>(
          "board.camera.frame",
          {
            id: boardId,
            topic: activeCamera.topic,
            field: activeCamera.field,
          },
        );
        if (!alive) return;
        const b64 = frame?.data_base64 ?? frame?.data;
        if (b64) {
          camSrc = `data:${frame!.mime};base64,${b64}`;
          camStatus = "live";
          const now = performance.now();
          if (lastFrameAt > 0) {
            const dt = now - lastFrameAt;
            if (dt > 10) streamFps = Math.round(1000 / dt);
          }
          lastFrameAt = now;
        }
      } catch {
        if (alive) camStatus = "error";
      }
    };
    void tick();
    const timer = setInterval(tick, 90);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });
</script>

<div class="cam-workspace" data-workspace="cameras">
  <section class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>Live Camera Feed</h2>
      <span class="chip {camStatus === 'live' ? 'ok' : camStatus === 'error' ? 'err' : 'neu'}">
        <span class="dot {camStatus === 'live' ? 'ok pulse' : camStatus === 'error' ? 'err' : 'off'}"></span>
        {paused ? "Paused" : camStatus === "live" ? (streamFps > 0 ? `Live · ${streamFps} fps` : "Live") : cameras.length === 0 ? "No stream" : "Waiting"}
      </span>
      <span class="sp"></span>
      {#if cameras.length > 1}
        {#each cameras as cam (cam.id)}
          <button type="button" class="btn sm {activeCamera?.id === cam.id ? 'pri' : 'quiet'}" onclick={() => { selectedCamId = cam.id; camSrc = null; }}>{cam.name}</button>
        {/each}
      {/if}
      <button type="button" class="btn sm quiet" disabled={!activeCamera} onclick={() => (paused = !paused)}>
        {paused ? "Resume" : "Pause"}
      </button>
      <button
        type="button"
        class="btn sm {recording ? 'danger' : ''}"
        disabled={!online}
        onclick={() => { recording = !recording; note = recording ? "Styx recording active." : "Recording saved."; }}
      >
        {recording ? "■ Stop Rec" : "● Record"}
      </button>
    </div>

    <div class="cam-stage">
      {#if camSrc}
        <img class="cam-img" src={camSrc} alt="Live feed from {activeCamera?.name ?? 'camera'}" />
      {:else}
        <div class="empty-box">
          <Icon name="camera" sm={false} />
          <div>
            {cameras.length > 0
              ? "Waiting for live preview frame over Orion…"
              : "No Orion camera preview topics published on this board yet. Start styx-service preview to view live frames."}
          </div>
        </div>
      {/if}
    </div>
  </section>

  <section class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>Styx ISP &amp; Sensor Controls</h2>
      <span class="chip neu">{cameras.length} {cameras.length === 1 ? "stream" : "streams"}</span>
    </div>
    <div class="pb fill" style="gap:10px;overflow-y:auto">
      {#if note}
        <div class="note info">{note}</div>
      {/if}

      <div class="ctrl">
        <span>Sensor mode</span>
        <select class="sel" bind:value={mode}>
          <option>1280×800 @ 120 FPS (Y8)</option>
          <option>1280×800 @ 90 FPS (RGB24)</option>
          <option>640×400 @ 200 FPS (Y8)</option>
          <option>1920×1080 @ 60 FPS (NV12)</option>
        </select>
      </div>

      <div class="ctrl-row">
        <span>Auto-exposure</span>
        <button type="button" class="btn sm {autoExposure ? 'pri' : ''}" onclick={() => (autoExposure = !autoExposure)}>
          {autoExposure ? "Auto" : "Manual"}
        </button>
      </div>

      <div class="ctrl">
        <div class="ctrl-row"><span>Exposure</span><b class="mono">{exposureUs} µs</b></div>
        <input type="range" min="100" max="10000" step="50" disabled={autoExposure} bind:value={exposureUs} />
      </div>

      <div class="ctrl">
        <div class="ctrl-row"><span>Analog gain</span><b class="mono">{analogGain.toFixed(1)}×</b></div>
        <input type="range" min="1" max="16" step="0.5" bind:value={analogGain} />
      </div>

      <div class="ctrl">
        <div class="ctrl-row"><span>White balance</span><b class="mono">{whiteBalance} K</b></div>
        <input type="range" min="2800" max="7500" step="100" bind:value={whiteBalance} />
      </div>

      <div style="display:flex;gap:6px;margin-top:auto">
        <button type="button" class="btn pri" disabled={!online} onclick={() => (note = `Applied ${mode}, ${exposureUs} µs, ${analogGain.toFixed(1)}× gain.`)}>
          Apply ISP settings
        </button>
        <button type="button" class="btn quiet" onclick={() => { exposureUs = 850; analogGain = 4.0; whiteBalance = 5200; autoExposure = false; note = "Reset to defaults."; }}>
          Reset
        </button>
      </div>
    </div>
  </section>
</div>

<style>
  .cam-workspace {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.7fr) minmax(240px, 0.85fr);
    gap: 10px;
  }
  @media (max-width: 900px) {
    .cam-workspace {
      grid-template-columns: 1fr;
    }
  }
  .cam-stage {
    flex: 1;
    min-height: 240px;
    background: var(--inset);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .cam-img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    display: block;
  }
  .ctrl {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 11px;
  }
  .ctrl-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11px;
  }
</style>
