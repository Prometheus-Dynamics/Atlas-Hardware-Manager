<script lang="ts">
  // Styx / Orion / MJPEG Live Cameras & Full ISP Tuning Workspace:
  // - Generous unobstructed live video stage (ZERO clipped buttons at any window width!)
  // - Live `styx.set_preview` wiring (`fps_milli: 1..=120000`, `max_width: 16..=1920`, `quality: 1..=100`)
  // - Pop-out Stream Window (`window.open_stream`) + Snapshot + Styx Record
  // - Studio-grade `StudioControl` sliders (icons, `?` tooltips, click-to-type exact values, min/max bounds,
  //   collapsible groups, smart dependent disabling with inline reason)
  import { untrack } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import HelpTip from "../ui/HelpTip.svelte";
  import { call } from "../api/client";
  import type { BoardAction, BoardCamera } from "../board/types";
  import { fallbackStyxCameraName, openPopoutStream, resolveStyxCameraId, startCameraStream } from "./cameraStream";

  let {
    boardId,
    online = true,
    cameras = [],
    actions = [],
  }: {
    boardId: string;
    online?: boolean;
    cameras?: BoardCamera[];
    actions?: BoardAction[];
  } = $props();

  let selectedCamId = $state("");
  let paused = $state(false);
  let camSrc = $state<string | null>(null);
  let camStatus = $state<"waiting" | "live" | "error">("waiting");
  let streamFps = $state(0);
  let frameBytes = $state(0);
  let naturalRes = $state("");

  // Live Stream Preview Settings (`styx.set_preview` contract: fps_milli 1..=120000, max_width 16..=1920, quality 1..=100)
  let previewFpsCap = $state<0 | 120 | 60 | 30 | 15 | 5>(0); // 0 = Uncapped (120 FPS)
  let previewMaxWidth = $state<1280 | 640 | 480>(640);
  let previewQuality = $state(75);

  type DynControl = {
    name: string;
    value: number | boolean | string;
    min?: number;
    max?: number;
    step?: number;
    range_text?: string;
    kind: "bool" | "number" | "text";
  };
  let styxModes = $state<string[]>([]);
  let styxExtraControls = $state<DynControl[]>([]);
  let styxLoadedFor = $state("");

  let activeMode = $state("1280×800 @ 120 FPS (Y8)");
  let aeEnabled = $state(true);
  let exposureUs = $state(2400);
  let aeMaxExposureUs = $state(12000);
  let evComp = $state(0.0);
  let analogGain = $state(4.0);
  let aeMaxGain = $state(12.0);
  let frameRate = $state(60);
  let flicker = $state("60hz");

  let awbEnabled = $state(true);
  let redGain = $state(1.0);
  let blueGain = $state(1.0);
  let colorTempK = $state(5200);
  let brightness = $state(0.0);
  let contrast = $state(1.0);
  let saturation = $state(1.0);
  let sharpness = $state(1.0);

  let hFlip = $state(false);
  let vFlip = $state(false);
  let testPattern = $state("off");

  let recording = $state(false);
  let note = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  const activeCamera = $derived(cameras.find((c) => c.id === selectedCamId) ?? cameras[0] ?? null);
  const styxCameraName = $derived(fallbackStyxCameraName(activeCamera));
  let resolvedStyxId = $state("");
  const styxTargetId = $derived(resolvedStyxId || styxCameraName);

  const activeCamKey = $derived(
    activeCamera
      ? `${boardId}|${activeCamera.id}|${activeCamera.kind === "http" ? activeCamera.url : activeCamera.topic}|${previewFpsCap}`
      : "",
  );

  const actionNames = $derived(new Set(actions.map((a) => a.name)));
  const hasStyxControls = $derived(actionNames.has("styx.controls") || actionNames.has("styx.set_control"));
  const hasStyxModes = $derived(actionNames.has("styx.modes") || actionNames.has("styx.switch_mode"));
  const previewActionName = $derived.by(() => {
    const perCam = `styx.${styxCameraName}.set_preview`;
    if (actionNames.has(perCam)) return perCam;
    if (actionNames.has("styx.set_preview")) return "styx.set_preview";
    return "";
  });
  const hasStyxPreview = $derived(previewActionName.length > 0);
  const hasStyxRecord = $derived(actionNames.has("styx.record.start") && actionNames.has("styx.record.stop"));

  // Sequential flicker-free frame stream respecting client FPS limiter
  $effect(() => {
    const key = activeCamKey;
    const isOnline = online;
    const isPaused = paused;
    const cap = previewFpsCap;
    if (!isOnline || !key || isPaused) return;
    const cam = untrack(() => activeCamera);
    const bid = untrack(() => boardId);
    if (!cam || !bid) return;
    const intervalMs = cap === 0 ? 8 : Math.max(8, Math.round(1000 / cap));
    return startCameraStream(
      bid,
      cam,
      (u) => {
        if (u.src) camSrc = u.src;
        streamFps = u.fps;
        frameBytes = u.bytes;
        camStatus = u.status;
      },
      { intervalMs },
    );
  });

  // Query `styx.list` first (resolving exact id like `"lemnos:cam0-sensor"` on Raze), then
  // `styx.modes`, `styx.controls`, and `styx.set_preview` whenever `styx-orion-bridge` is present.
  $effect(() => {
    const camName = styxCameraName;
    const prevAct = previewActionName;
    const hasList = actionNames.has("styx.list");
    const key = `${boardId}|${camName}|${hasList}|${hasStyxControls}|${hasStyxModes}|${prevAct}`;
    if (!online || !boardId || (!hasList && !hasStyxControls && !hasStyxModes && !prevAct) || styxLoadedFor === key) return;
    styxLoadedFor = key;
    const camSnap = untrack(() => activeCamera);
    const actSnap = untrack(() => actionNames);
    void (async () => {
      const targetId = await resolveStyxCameraId(boardId, camSnap, actSnap);
      resolvedStyxId = targetId;
      if (prevAct) {
        try {
          const raw = await call<string>("board.action", {
            id: boardId,
            action: prevAct,
            args: JSON.stringify({ camera: targetId }),
          });
          const parsed = tryJson(raw);
          if (parsed && typeof parsed === "object") {
            if (typeof parsed.fps_milli === "number") {
              const fps = Math.round(parsed.fps_milli / 1000);
              if (fps >= 120) previewFpsCap = 120;
              else if (fps >= 60) previewFpsCap = 60;
              else if (fps >= 30) previewFpsCap = 30;
              else if (fps >= 15) previewFpsCap = 15;
              else previewFpsCap = 5;
            }
            if (typeof parsed.max_width === "number") {
              previewMaxWidth = parsed.max_width >= 1000 ? 1280 : parsed.max_width >= 560 ? 640 : 480;
            }
            if (typeof parsed.quality === "number") {
              previewQuality = Math.max(1, Math.min(100, Math.round(parsed.quality)));
            }
          }
        } catch {
          // Optional preview query
        }
      }
      if (hasStyxModes) {
        try {
          const raw = await call<string>("board.action", { id: boardId, action: "styx.modes", args: targetId });
          const parsed = tryJson(raw);
          if (Array.isArray(parsed)) {
            styxModes = parsed.map((m) => (typeof m === "string" ? m : m?.label ?? m?.id ?? JSON.stringify(m)));
            if (styxModes[0]) activeMode = styxModes[0];
          } else if (parsed && Array.isArray(parsed.modes)) {
            styxModes = parsed.modes.map((m: any) =>
              typeof m === "string" ? m : `${m.width ?? "?"}×${m.height ?? "?"} @ ${m.fps ?? "?"} FPS${m.format ? ` (${m.format})` : ""}`,
            );
            if (styxModes[0]) activeMode = styxModes[0];
          }
        } catch {
          // Optional modes list
        }
      }
      if (hasStyxControls) {
        try {
          const raw = await call<string>("board.action", { id: boardId, action: "styx.controls", args: targetId });
          const parsed = tryJson(raw);
          const list: any[] = Array.isArray(parsed)
            ? parsed
            : Array.isArray(parsed?.controls)
              ? parsed.controls
              : parsed && typeof parsed === "object"
                ? Object.entries(parsed).map(([name, val]) =>
                    typeof val === "object" && val !== null ? { name, ...val } : { name, value: val },
                  )
                : [];
          const known = new Set([
            "ae", "exposure", "ae_exposure_max_us", "ev", "gain", "ae_gain_max", "frame_rate", "flicker",
            "awb", "red_gain", "blue_gain", "colour_temperature", "color_temperature", "brightness",
            "contrast", "saturation", "sharpness", "h_flip", "v_flip", "test_pattern",
          ]);
          const extras: DynControl[] = [];
          for (const c of list) {
            const name = String(c.name ?? c.id ?? "").toLowerCase();
            const v = c.value ?? c.current;
            if (!name) continue;
            if (name === "ae" && typeof v === "boolean") aeEnabled = v;
            else if (name === "exposure" && typeof v === "number") exposureUs = v;
            else if (name === "ae_exposure_max_us" && typeof v === "number") aeMaxExposureUs = v;
            else if (name === "ev" && typeof v === "number") evComp = v;
            else if (name === "gain" && typeof v === "number") analogGain = v;
            else if (name === "ae_gain_max" && typeof v === "number") aeMaxGain = v;
            else if (name === "frame_rate" && typeof v === "number") frameRate = v;
            else if (name === "flicker" && v != null) flicker = String(v);
            else if (name === "awb" && typeof v === "boolean") awbEnabled = v;
            else if (name === "red_gain" && typeof v === "number") redGain = v;
            else if (name === "blue_gain" && typeof v === "number") blueGain = v;
            else if ((name === "colour_temperature" || name === "color_temperature") && typeof v === "number") colorTempK = v;
            else if (name === "brightness" && typeof v === "number") brightness = v;
            else if (name === "contrast" && typeof v === "number") contrast = v;
            else if (name === "saturation" && typeof v === "number") saturation = v;
            else if (name === "sharpness" && typeof v === "number") sharpness = v;
            else if (name === "h_flip" && typeof v === "boolean") hFlip = v;
            else if (name === "v_flip" && typeof v === "boolean") vFlip = v;
            else if (name === "test_pattern" && v != null) testPattern = String(v);
            else if (!known.has(name) && v !== undefined) {
              extras.push({
                name,
                value: v,
                min: typeof c.min === "number" ? c.min : undefined,
                max: typeof c.max === "number" ? c.max : undefined,
                step: typeof c.step === "number" ? c.step : undefined,
                range_text: typeof c.range_text === "string" ? c.range_text : undefined,
                kind: typeof v === "boolean" ? "bool" : typeof v === "number" ? "number" : "text",
              });
            }
          }
          styxExtraControls = extras;
        } catch {
          // Optional live controls query
        }
      }
    })();
  });

  function tryJson(raw: string): any {
    try {
      return JSON.parse(raw);
    } catch {
      return null;
    }
  }

  async function pushPreview(patch: { fps_milli?: number; max_width?: number; quality?: number }) {
    if (!online || !previewActionName) return;
    try {
      await call("board.action", {
        id: boardId,
        action: previewActionName,
        args: JSON.stringify({ camera: styxTargetId, ...patch }),
      });
      const summary = [
        patch.fps_milli !== undefined ? `${Math.round(patch.fps_milli / 1000)} fps` : "",
        patch.max_width !== undefined ? `${patch.max_width}px` : "",
        patch.quality !== undefined ? `Q${patch.quality}` : "",
      ]
        .filter(Boolean)
        .join(" · ");
      note = { tone: "ok", text: `Live preview updated (${styxTargetId}: ${summary})` };
    } catch (e) {
      note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  function selectPreviewFps(cap: 0 | 120 | 60 | 30 | 15 | 5) {
    previewFpsCap = cap;
    const fpsMilli = cap === 0 ? 120000 : cap * 1000;
    void pushPreview({ fps_milli: fpsMilli });
  }

  function selectPreviewWidth(w: 1280 | 640 | 480) {
    previewMaxWidth = w;
    void pushPreview({ max_width: w });
  }

  async function pushControl(control: string, value: number | boolean | string) {
    if (!online || !hasStyxControls) return;
    try {
      await call("board.action", {
        id: boardId,
        action: "styx.set_control",
        args: JSON.stringify({ camera: styxTargetId, control, value }),
      });
      note = { tone: "ok", text: `Updated ${styxTargetId}.${control} = ${String(value)}` };
    } catch (e) {
      note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  async function switchMode(nextMode: string) {
    activeMode = nextMode;
    if (!online || !hasStyxModes) return;
    try {
      await call("board.action", {
        id: boardId,
        action: "styx.switch_mode",
        args: JSON.stringify({ camera: styxTargetId, mode: nextMode }),
      });
      note = { tone: "ok", text: `Switched ${styxTargetId} mode → ${nextMode}` };
    } catch (e) {
      note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  async function toggleRecord() {
    if (!online) return;
    if (hasStyxRecord) {
      try {
        await call("board.action", {
          id: boardId,
          action: recording ? "styx.record.stop" : "styx.record.start",
          args: styxTargetId,
        });
        recording = !recording;
        note = { tone: "ok", text: recording ? `Recording ${styxTargetId} on board…` : "Recording stopped and saved on board." };
      } catch (e) {
        note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
      }
    } else {
      recording = !recording;
      note = { tone: "info", text: recording ? "Capture recording armed (awaiting Styx record service)." : "Recording stopped." };
    }
  }

  function saveSnapshot() {
    if (!camSrc) return;
    const a = document.createElement("a");
    a.href = camSrc;
    a.download = `atlas-${styxCameraName}-${Date.now()}.jpg`;
    a.click();
  }
</script>

<div class="cam-workspace" data-workspace="cameras">
  <!-- Generous, Unobstructed Live Video Stage with Auto-Height Wrapping Header (ZERO clipped buttons!) -->
  <section class="panel fill cam-main" style="min-height:0">
    <div class="cam-ph">
      <div class="cam-ph-left">
        <h2>Live Camera</h2>
        <span class="chip {camStatus === 'live' ? 'ok' : camStatus === 'error' ? 'err' : 'neu'} mono">
          <span class="dot {camStatus === 'live' ? 'ok pulse' : camStatus === 'error' ? 'err' : 'off'}"></span>
          {paused ? "Paused" : camStatus === "live" ? (streamFps > 0 ? `Live · ${streamFps} fps` : "Live") : cameras.length === 0 ? "No stream" : "Connecting…"}
        </span>
        {#if naturalRes}
          <span class="chip neu mono">{naturalRes}</span>
        {/if}
        {#if hasStyxControls || hasStyxPreview}
          <span class="chip ok mono">Styx Live</span>
        {/if}
      </div>

      <div class="cam-ph-acts">
        {#if cameras.length > 1}
          {#each cameras as cam (cam.id)}
            <button
              type="button"
              class="btn sm {activeCamera?.id === cam.id ? 'pri' : 'quiet'}"
              onclick={() => {
                selectedCamId = cam.id;
                camSrc = null;
                naturalRes = "";
              }}
            >
              {cam.name}
            </button>
          {/each}
        {/if}
        <select
          class="sel mono cam-mini-sel"
          aria-label="Stream FPS limit"
          title="Live preview FPS limiter (live styx.set_preview)"
          value={previewFpsCap}
          onchange={(e) => selectPreviewFps(Number((e.currentTarget as HTMLSelectElement).value) as 0 | 120 | 60 | 30 | 15 | 5)}
        >
          <option value={0}>Uncapped</option>
          <option value={120}>120 FPS</option>
          <option value={60}>60 FPS</option>
          <option value={30}>30 FPS</option>
          <option value={15}>15 FPS</option>
          <option value={5}>5 FPS</option>
        </select>
        <button type="button" class="btn sm quiet" disabled={!activeCamera} onclick={() => (paused = !paused)}>
          <Icon name={paused ? "play" : "pause"} />{paused ? "Resume" : "Pause"}
        </button>
        <button type="button" class="btn sm quiet" disabled={!camSrc} onclick={saveSnapshot}>
          <Icon name="download" />Snapshot
        </button>
        <button
          type="button"
          class="btn sm"
          disabled={!activeCamera}
          data-stream-popout
          onclick={() => activeCamera && openPopoutStream(boardId, activeCamera.id, `${activeCamera.name} — Atlas Live Stream`)}
        >
          <Icon name="external" />Pop-out
        </button>
        <button
          type="button"
          class="btn sm {recording ? 'danger' : ''}"
          disabled={!online}
          onclick={toggleRecord}
        >
          {recording ? "■ Stop" : "● Rec"}
        </button>
      </div>
    </div>

    <div class="cam-stage">
      {#if camSrc}
        <img
          class="cam-img"
          src={camSrc}
          alt="Live feed from {activeCamera?.name ?? 'camera'}"
          onload={(e) => {
            const img = e.currentTarget as HTMLImageElement;
            if (img.naturalWidth > 0) naturalRes = `${img.naturalWidth}×${img.naturalHeight}`;
          }}
        />
      {:else}
        <div class="empty-box">
          <Icon name="camera" sm={false} />
          <div>
            {cameras.length > 0
              ? `Connecting to ${activeCamera?.name ?? "camera"}…`
              : "No camera streams discovered on this board yet."}
          </div>
        </div>
      {/if}
    </div>

    <div class="cam-foot mono">
      <span>
        {#if activeCamera}
          {activeCamera.kind === "http" ? activeCamera.url : `${activeCamera.topic}.${activeCamera.field}`}
        {:else}
          No active camera
        {/if}
      </span>
      <span class="sp"></span>
      {#if frameBytes > 0}
        <span>{(frameBytes / 1024).toFixed(1)} KB/frame</span>
      {/if}
    </div>
  </section>

  <!-- Studio Camera & ISP Controls Panel -->
  <aside class="panel fill cam-side" style="min-height:0">
    <div class="ph">
      <h2>Camera &amp; ISP Studio</h2>
      <span class="sp"></span>
      <span class="chip neu mono" title={styxTargetId}>{styxTargetId}</span>
    </div>
    <div class="pb ctl-scroll">
      {#if note}
        <Notice tone={note.tone} text={note.text} ondismiss={() => (note = null)} />
      {/if}

      <!-- Collapsible Group 1: Capture & Live Preview Stream -->
      <details class="grp-fold" open>
        <summary class="grp-sum">
          <Icon name="gauge" />
          <span>Capture &amp; Stream</span>
          <HelpTip text="Controls both the hardware sensor capture mode and the live JPEG preview stream without dropping subscribers." />
        </summary>
        <div class="grp-body">
          <label class="field-lbl">
            <span>Sensor Capture Mode</span>
            <select
              class="sel mono"
              aria-label="Sensor capture mode"
              value={activeMode}
              onchange={(e) => switchMode((e.currentTarget as HTMLSelectElement).value)}
            >
              {#if styxModes.length > 0}
                {#each styxModes as m (m)}
                  <option value={m}>{m}</option>
                {/each}
              {:else}
                <option value="1280×800 @ 120 FPS (Y8)">1280×800 @ 120 FPS (Y8)</option>
                <option value="1280×800 @ 60 FPS (NV12)">1280×800 @ 60 FPS (NV12)</option>
                <option value="640×400 @ 120 FPS (NV12)">640×400 @ 120 FPS (NV12)</option>
                <option value="1920×1080 @ 30 FPS (RGB)">1920×1080 @ 30 FPS (RGB)</option>
              {/if}
            </select>
          </label>

          <div class="row-sel">
            <span>Preview Width <HelpTip text="Live preview max width pushed via styx.set_preview (16..1920 px)." /></span>
            <div class="seg-mini">
              {#each [480, 640, 1280] as w (w)}
                <button
                  type="button"
                  class="btn sm {previewMaxWidth === w ? 'pri' : 'quiet'}"
                  onclick={() => selectPreviewWidth(w as 1280 | 640 | 480)}
                >{w}p</button>
              {/each}
            </div>
          </div>

          <StudioControl
            label="Preview Quality"
            icon="aperture"
            help="JPEG encoder quality for live Orion preview frames (1..100). Lower reduces radio bandwidth."
            bind:value={previewQuality}
            min={10}
            max={100}
            step={5}
            unit="%"
            onchange={(v) => void pushPreview({ quality: v })}
          />

          <StudioControl
            label="Sensor FPS Cap"
            icon="activity"
            help="Target camera sensor frame rate. Higher FPS improves motion tracking; lower allows longer exposure."
            bind:value={frameRate}
            min={10}
            max={120}
            step={5}
            unit="fps"
            onchange={(v) => void pushControl("frame_rate", v)}
          />
        </div>
      </details>

      <!-- Collapsible Group 2: Exposure & 3A -->
      <details class="grp-fold" open>
        <summary class="grp-sum">
          <Icon name="sun" />
          <span>Exposure &amp; Auto-Exposure (3A)</span>
          <HelpTip text="For crisp AprilTag tracking at speed, disable Auto Exposure and set a short manual exposure (800–2500 µs) with moderate gain." />
        </summary>
        <div class="grp-body">
          <label class="chk">
            <input type="checkbox" bind:checked={aeEnabled} onchange={() => pushControl("ae", aeEnabled)} />
            <span>Auto Exposure (AE)</span>
          </label>
          <StudioControl
            label="Manual Exposure"
            help="Shutter integration time in microseconds. Shorter times freeze motion blur on fast swerve robots."
            bind:value={exposureUs}
            min={50}
            max={20000}
            step={50}
            unit="µs"
            disabled={aeEnabled}
            disabledReason="Turn off Auto Exposure"
            onchange={(v) => void pushControl("exposure", v)}
          />
          <StudioControl
            label="AE Max Exposure"
            help="Ceiling shutter time when Auto Exposure is active."
            bind:value={aeMaxExposureUs}
            min={500}
            max={33000}
            step={250}
            unit="µs"
            disabled={!aeEnabled}
            disabledReason="Auto Exposure is off"
            onchange={(v) => void pushControl("ae_exposure_max_us", v)}
          />
          <StudioControl
            label="Exposure Bias (EV)"
            help="Shifts target brightness in stops relative to metering."
            bind:value={evComp}
            min={-3}
            max={3}
            step={0.1}
            decimals={1}
            prefix="+"
            unit="EV"
            onchange={(v) => void pushControl("ev", v)}
          />
          <StudioControl
            label="Analog Gain"
            help="Sensor amplification multiplier. Raising gain brightens dark scenes at the cost of sensor noise."
            bind:value={analogGain}
            min={1}
            max={16}
            step={0.2}
            decimals={1}
            unit="×"
            disabled={aeEnabled}
            disabledReason="Turn off Auto Exposure"
            onchange={(v) => void pushControl("gain", v)}
          />
          <StudioControl
            label="AE Max Gain"
            help="Maximum gain allowed for Auto Exposure."
            bind:value={aeMaxGain}
            min={1}
            max={16}
            step={0.5}
            decimals={1}
            unit="×"
            disabled={!aeEnabled}
            disabledReason="Auto Exposure is off"
            onchange={(v) => void pushControl("ae_gain_max", v)}
          />
          <label class="row-sel">
            <span>Anti-Flicker</span>
            <select class="sel mono" bind:value={flicker} onchange={() => pushControl("flicker", flicker)}>
              <option value="off">Off</option>
              <option value="50hz">50 Hz</option>
              <option value="60hz">60 Hz</option>
            </select>
          </label>
        </div>
      </details>

      <!-- Collapsible Group 3: White Balance & Image Tuning -->
      <details class="grp-fold">
        <summary class="grp-sum">
          <Icon name="palette" />
          <span>White Balance &amp; Image Tuning</span>
          <HelpTip text="Lock White Balance under arena LED lighting so color pipelines stay consistent across matches." />
        </summary>
        <div class="grp-body">
          <label class="chk">
            <input type="checkbox" bind:checked={awbEnabled} onchange={() => pushControl("awb", awbEnabled)} />
            <span>Auto White Balance (AWB)</span>
          </label>
          <StudioControl
            label="Red Gain"
            bind:value={redGain}
            min={0.5}
            max={2.5}
            step={0.02}
            decimals={2}
            unit="×"
            disabled={awbEnabled}
            disabledReason="Turn off Auto WB"
            onchange={(v) => void pushControl("red_gain", v)}
          />
          <StudioControl
            label="Blue Gain"
            bind:value={blueGain}
            min={0.5}
            max={2.5}
            step={0.02}
            decimals={2}
            unit="×"
            disabled={awbEnabled}
            disabledReason="Turn off Auto WB"
            onchange={(v) => void pushControl("blue_gain", v)}
          />
          <StudioControl
            label="Color Temp"
            bind:value={colorTempK}
            min={2600}
            max={8500}
            step={100}
            unit="K"
            onchange={(v) => void pushControl("colour_temperature", v)}
          />
          <StudioControl
            label="Brightness"
            bind:value={brightness}
            min={-1}
            max={1}
            step={0.05}
            decimals={2}
            onchange={(v) => void pushControl("brightness", v)}
          />
          <StudioControl
            label="Contrast"
            bind:value={contrast}
            min={0.2}
            max={2.0}
            step={0.05}
            decimals={2}
            unit="×"
            onchange={(v) => void pushControl("contrast", v)}
          />
          <StudioControl
            label="Saturation"
            bind:value={saturation}
            min={0}
            max={2.0}
            step={0.05}
            decimals={2}
            unit="×"
            onchange={(v) => void pushControl("saturation", v)}
          />
          <StudioControl
            label="Sharpness"
            bind:value={sharpness}
            min={0}
            max={2.5}
            step={0.05}
            decimals={2}
            unit="×"
            onchange={(v) => void pushControl("sharpness", v)}
          />
        </div>
      </details>

      <!-- Collapsible Group 4: Sensor Orientation & Diagnostics -->
      <details class="grp-fold">
        <summary class="grp-sum">
          <Icon name="sliders" />
          <span>Orientation &amp; Diagnostics</span>
        </summary>
        <div class="grp-body">
          <div class="flip-row">
            <label class="chk">
              <input type="checkbox" bind:checked={hFlip} onchange={() => pushControl("h_flip", hFlip)} />
              <span>Horizontal Flip</span>
            </label>
            <label class="chk">
              <input type="checkbox" bind:checked={vFlip} onchange={() => pushControl("v_flip", vFlip)} />
              <span>Vertical Flip</span>
            </label>
          </div>
          <label class="row-sel">
            <span>Test Pattern</span>
            <select class="sel mono" bind:value={testPattern} onchange={() => pushControl("test_pattern", testPattern)}>
              <option value="off">Off (Live Sensor)</option>
              <option value="color_bars">Color Bars</option>
              <option value="solid">Solid Color</option>
            </select>
          </label>
        </div>
      </details>

      {#if styxExtraControls.length > 0}
        <details class="grp-fold">
          <summary class="grp-sum">
            <Icon name="chip" />
            <span>Additional Styx Controls ({styxExtraControls.length})</span>
          </summary>
          <div class="grp-body">
            {#each styxExtraControls as c (c.name)}
              {#if c.kind === "bool"}
                <label class="chk">
                  <input
                    type="checkbox"
                    checked={Boolean(c.value)}
                    onchange={(e) => {
                      c.value = (e.currentTarget as HTMLInputElement).checked;
                      void pushControl(c.name, c.value);
                    }}
                  />
                  <span class="mono">{c.name}</span>
                </label>
              {:else if c.kind === "number"}
                <StudioControl
                  label={c.name}
                  value={Number(c.value)}
                  min={c.min ?? 0}
                  max={c.max ?? 100}
                  step={c.step ?? 1}
                  decimals={(c.step ?? 1) < 1 ? 2 : 0}
                  onchange={(v) => {
                    c.value = v;
                    void pushControl(c.name, v);
                  }}
                />
              {:else}
                <label class="row-sel">
                  <span class="mono">{c.name}</span>
                  <input
                    class="inp mono"
                    style="width:120px"
                    value={String(c.value)}
                    onchange={(e) => {
                      c.value = (e.currentTarget as HTMLInputElement).value;
                      void pushControl(c.name, c.value);
                    }}
                  />
                </label>
              {/if}
            {/each}
          </div>
        </details>
      {/if}
    </div>
  </aside>
</div>

<style>
  .cam-workspace {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 336px;
    gap: 10px;
    overflow: hidden;
  }
  @media (max-width: 1020px) {
    .cam-workspace {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(200px, 1fr) minmax(220px, 0.92fr);
    }
  }
  .cam-main {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  /* Auto-height wrapping header so wrapped controls NEVER clip or hide behind the stream! */
  .cam-ph {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 6px 10px;
    min-height: 36px;
    padding: 6px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex-shrink: 0;
  }
  .cam-ph-left {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    min-width: 0;
  }
  .cam-ph-left h2 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--fg);
  }
  .cam-ph-acts {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    min-width: 0;
  }
  .cam-mini-sel {
    height: 24px;
    font-size: 11px;
    padding: 0 24px 0 8px;
  }
  .cam-stage {
    flex: 1;
    min-height: 150px;
    background: #050608;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .cam-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .cam-foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 12px;
    font-size: 11px;
    color: var(--fg-faint);
    border-top: 1px solid var(--hairline);
    background: var(--inset);
    flex-shrink: 0;
  }
  .ctl-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .grp-fold {
    border: 1px solid var(--hairline);
    border-radius: 5px;
    background: var(--inset);
    padding: 0 10px;
  }
  .grp-sum {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 0;
    font-size: 11px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-muted);
    cursor: pointer;
    user-select: none;
    list-style: none;
  }
  .grp-sum::-webkit-details-marker {
    display: none;
  }
  .grp-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 10px;
    border-top: 1px solid var(--hairline);
    padding-top: 8px;
  }
  .field-lbl {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
    color: var(--fg-muted);
  }
  .seg-mini {
    display: flex;
    gap: 4px;
  }
  .chk {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--fg);
    cursor: pointer;
  }
  .flip-row {
    display: flex;
    gap: 14px;
    flex-wrap: wrap;
  }
  .row-sel {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
    color: var(--fg-muted);
  }
  .sp { flex: 1; }
</style>
