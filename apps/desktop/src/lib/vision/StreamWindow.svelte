<script lang="ts">
  // Standalone resizable Pop-out Live Camera / Pipeline Stream Window (`#/stream/<boardId>/<camId>`).
  // Renders the unobstructed live feed edge-to-edge with a sleek header/footer bar (zero badges covering video!).
  import { untrack } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import MlOverlay from "./MlOverlay.svelte";
  import { call } from "../api/client";
  import { keepBoardOpen } from "../api/live";
  import { IS_WEB_MODE } from "../api/mode";
  import { inventory, topic } from "../stores/app.svelte";
  import type { BoardCamera, BoardView } from "../board/types";
  import { cameraTitle } from "../board/types";
  import {
    directMjpegUrl,
    filterRealCameras,
    resolveMjpegUrl,
    styxCameraId,
    styxEntryFor,
    styxListEntries,
    startCameraStream,
  } from "./cameraStream";

  let { arg }: { arg: string } = $props();

  const parsed = $derived.by(() => {
    const parts = arg.split("/");
    const boardId = decodeURIComponent(parts[0] ?? "");
    const camId = decodeURIComponent(parts.slice(1).join("/") ?? "");
    return { boardId, camId };
  });

  const device = $derived(inventory().devices.find((d) => d.id === parsed.boardId));
  const board = $derived(parsed.boardId ? topic<BoardView>(`board:${parsed.boardId}`) : undefined);
  const cameras = $derived<BoardCamera[]>(board?.cameras ?? []);
  const appUrl = $derived(
    device?.app_url ?? (device?.ip ? `http://${device.ip}:5800` : null),
  );

  const PIPELINE_PREVIEW_CAM: BoardCamera = {
    id: "pipeline.preview",
    name: "Pipeline Preview",
    kind: "topic",
    topic: "pipeline.preview",
    field: "jpeg",
    live: true,
  };

  let selectedCamId = $state("");
  let paused = $state(false);
  let camSrc = $state<string | null>(null);
  let frozenSrc = $state<string | null>(null);
  let imgEl = $state<HTMLImageElement | null>(null);
  let streamNonce = $state(0);
  let directFailedFor = $state("");
  let usingDirectMjpeg = $state(false);
  let savingSnapshot = $state(false);
  let statusMsg = $state("");
  let camStatus = $state<"waiting" | "live" | "error">("waiting");
  let fps = $state(0);
  let frameBytes = $state(0);
  let bytesPerSec = $state(0);
  let resolution = $state("");
  let styxStats = $state<{
    bytesPerSec?: number;
    mbps?: number;
    avgFrameBytes?: number;
    achievedFps?: number;
  } | null>(null);

  const isPipelinePreviewTarget = $derived(
    (selectedCamId || parsed.camId) === "pipeline.preview",
  );
  const realCameras = $derived(filterRealCameras(cameras));
  // A stream with no frame for this long is shown as waiting, not live (same window as the Field3D tracking).
  const LIVE_STALE_MS = 2500;
  // Time of the last live frame from startCameraStream; not reactive.
  let lastFrameAt = 0;
  const availableStreams = $derived.by(() => {
    if (parsed.camId === "pipeline.preview" || selectedCamId === "pipeline.preview") {
      return [PIPELINE_PREVIEW_CAM, ...realCameras];
    }
    return realCameras;
  });

  const activeCamera = $derived.by((): BoardCamera | null => {
    const wanted = selectedCamId || parsed.camId;
    if (wanted === "pipeline.preview") return PIPELINE_PREVIEW_CAM;
    if (!wanted) return realCameras[0] ?? null;
    return realCameras.find((c) => c.id === wanted) ?? null;
  });
  // A named camera that the board's list does not have (checked once the board has answered).
  const camNotFound = $derived(
    !activeCamera && Boolean(selectedCamId || parsed.camId) && board !== undefined,
  );

  let loopbackUrl = $state<string | null>(null);
  let loopbackKey = $state("");
  const syncDirectUrl = $derived(
    !paused && activeCamera ? directMjpegUrl(activeCamera, appUrl) : null,
  );
  const lookupKey = $derived(
    !paused && activeCamera && !syncDirectUrl && activeCamera.kind === "topic" && activeCamera.topic
      ? `${parsed.boardId}|${activeCamera.id}|${activeCamera.topic}|${activeCamera.field}`
      : "",
  );
  $effect(() => {
    const key = lookupKey;
    if (!key) {
      loopbackUrl = null;
      loopbackKey = "";
      return;
    }
    const cam = activeCamera;
    const bid = parsed.boardId;
    let alive = true;
    void resolveMjpegUrl(bid, cam).then((url) => {
      if (!alive) return;
      loopbackUrl = url;
      loopbackKey = key;
    });
    return () => {
      alive = false;
    };
  });

  const candidateMjpeg = $derived(
    syncDirectUrl ?? (loopbackKey === lookupKey ? loopbackUrl : null),
  );
  const mjpegKey = $derived(
    activeCamera ? `${parsed.boardId}|${activeCamera.id}|${candidateMjpeg ?? ""}` : "",
  );
  const useDirectNow = $derived(Boolean(candidateMjpeg) && directFailedFor !== mjpegKey);
  const activeCamKey = $derived(
    activeCamera
      ? `${parsed.boardId}|${activeCamera.id}|${activeCamera.kind === "http" ? activeCamera.url : activeCamera.topic}|${useDirectNow ? "direct" : "poll"}|${streamNonce}`
      : "",
  );
  const displaySrc = $derived(paused ? frozenSrc : camSrc);

  // The board's own numbers when it reports them (a zero is a zero); else the stream's measured ones.
  const effectiveFps = $derived(
    styxStats?.achievedFps !== undefined ? Math.round(styxStats.achievedFps) : fps,
  );
  const effectiveBytesPerSec = $derived(
    styxStats?.bytesPerSec !== undefined ? styxStats.bytesPerSec : bytesPerSec,
  );
  const effectiveMbps = $derived(
    styxStats?.mbps !== undefined ? styxStats.mbps : (effectiveBytesPerSec * 8) / 1_000_000,
  );
  const effectiveFrameBytes = $derived(
    styxStats?.avgFrameBytes !== undefined ? styxStats.avgFrameBytes : frameBytes,
  );
  const bandwidthText = $derived.by(() => {
    if (effectiveBytesPerSec <= 0) return "";
    const mbPerSec = effectiveBytesPerSec / 1_048_576;
    const mbps = effectiveMbps;
    return `${mbPerSec >= 10 ? mbPerSec.toFixed(1) : mbPerSec.toFixed(2)} MB/s · ${mbps >= 10 ? mbps.toFixed(1) : mbps.toFixed(2)} Mbps`;
  });

  // Keep board open while popped-out window is open
  $effect(() => {
    const id = parsed.boardId;
    if (!id) return;
    return keepBoardOpen(id);
  });

  // Poll `styx.list` every 1000 ms (1 s) for Styx streams so FPS & MB/s stay live on direct MJPEG.
  $effect(() => {
    const bid = parsed.boardId;
    const cam = activeCamera;
    if (!bid || !styxCameraId(cam)) {
      styxStats = null;
      return;
    }
    let alive = true;
    const poll = async () => {
      try {
        const raw = await call<string>("board.action", { id: bid, action: "styx.list" });
        if (!alive) return;
        const match: any = styxEntryFor(styxListEntries(JSON.parse(raw)), styxCameraId(cam));
        if (match && typeof match === "object") {
          styxStats = {
            bytesPerSec: typeof match.preview_bytes_per_sec === "number" ? match.preview_bytes_per_sec : undefined,
            mbps: typeof match.preview_mbps === "number" ? match.preview_mbps : undefined,
            avgFrameBytes: typeof match.preview_avg_frame_bytes === "number" ? match.preview_avg_frame_bytes : undefined,
            achievedFps: typeof match.preview_achieved_fps === "number" ? match.preview_achieved_fps : undefined,
          };
        } else {
          styxStats = null;
        }
      } catch {
        // Optional live stats poll; a failed read leaves no numbers on screen.
        if (alive) styxStats = null;
      }
    };
    void poll();
    const timer = window.setInterval(() => {
      if (!document.hidden) void poll();
    }, 1000);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  $effect(() => {
    const key = activeCamKey;
    const isPaused = paused;
    const direct = useDirectNow;
    const directUrl = candidateMjpeg;
    if (!key || isPaused) {
      usingDirectMjpeg = false;
      if (isPaused) camSrc = null;
      return;
    }
    const cam = untrack(() => activeCamera);
    const bid = untrack(() => parsed.boardId);
    if (!cam || !bid) return;
    if (direct && directUrl) {
      usingDirectMjpeg = true;
      const sep = directUrl.includes("?") ? "&" : "?";
      camSrc = streamNonce > 0 ? `${directUrl}${sep}_t=${streamNonce}` : directUrl;
      camStatus = "waiting";
      return () => {
        usingDirectMjpeg = false;
      };
    }
    usingDirectMjpeg = false;
    camStatus = "waiting";
    fps = 0;
    frameBytes = 0;
    bytesPerSec = 0;
    camSrc = null;
    lastFrameAt = 0;
    return startCameraStream(bid, cam, (u) => {
      camSrc = u.src || null;
      fps = u.fps;
      frameBytes = u.bytes;
      bytesPerSec = u.bytesPerSec;
      camStatus = u.status;
      if (u.status === "live") lastFrameAt = performance.now();
    });
  });

  // A stream that goes silent drops back to waiting, with no fps, rate or frozen frame left.
  $effect(() => {
    if (!activeCamKey) return;
    const timer = window.setInterval(() => {
      if (document.hidden || camStatus !== "live" || lastFrameAt === 0) return;
      if (performance.now() - lastFrameAt <= LIVE_STALE_MS) return;
      lastFrameAt = 0;
      camStatus = "waiting";
      fps = 0;
      frameBytes = 0;
      bytesPerSec = 0;
      camSrc = null;
    }, 500);
    return () => clearInterval(timer);
  });

  function captureImg(): string | null {
    if (!imgEl || !imgEl.complete || imgEl.naturalWidth <= 0) return null;
    try {
      const c = document.createElement("canvas");
      c.width = imgEl.naturalWidth;
      c.height = imgEl.naturalHeight;
      const ctx = c.getContext("2d");
      if (!ctx) return null;
      ctx.drawImage(imgEl, 0, 0);
      return c.toDataURL("image/jpeg", 0.92);
    } catch {
      return null;
    }
  }

  function togglePause() {
    if (!activeCamera) return;
    if (!paused) {
      if (camSrc?.startsWith("data:")) {
        frozenSrc = camSrc;
      } else {
        const snap = captureImg();
        if (snap) {
          frozenSrc = snap;
        } else {
          const cam = activeCamera;
          const bid = parsed.boardId;
          void call<{ mime?: string; data_base64?: string } | null>(
            "board.camera.frame",
            cam.kind === "http" ? { id: bid, url: cam.url } : { id: bid, topic: cam.topic, field: cam.field },
          )
            .then((res) => {
              if (paused && res?.data_base64) {
                frozenSrc = `data:${res.mime ?? "image/jpeg"};base64,${res.data_base64}`;
              }
            })
            .catch(() => {});
        }
      }
      paused = true;
      camSrc = null;
    } else {
      frozenSrc = null;
      streamNonce += 1;
      paused = false;
    }
  }

  async function saveSnapshot() {
    if (!activeCamera || savingSnapshot) return;
    savingSnapshot = true;
    const filename = `atlas-stream-${activeCamera.name.replace(/[^a-z0-9-_]+/gi, "_")}-${Date.now()}.jpg`;
    const activeDataUrl =
      (paused ? frozenSrc : camSrc)?.startsWith("data:")
        ? (paused ? frozenSrc : camSrc)
        : captureImg();
    try {
      if (!IS_WEB_MODE) {
        const payload = activeDataUrl
          ? { filename, data_base64: activeDataUrl }
          : activeCamera.kind === "http"
            ? { filename, url: activeCamera.url }
            : { filename, board_id: parsed.boardId, topic: activeCamera.topic, field: activeCamera.field };
        const res = await call<{ path: string; display_path?: string; bytes: number }>(
          "camera.snapshot.save",
          payload,
        );
        statusMsg = `Saved to ${res.display_path || res.path}`;
      } else {
        let dataUrl = activeDataUrl;
        if (!dataUrl) {
          const frame = await call<{ mime?: string; data_base64?: string } | null>(
            "board.camera.frame",
            activeCamera.kind === "http"
              ? { id: parsed.boardId, url: activeCamera.url }
              : { id: parsed.boardId, topic: activeCamera.topic, field: activeCamera.field },
          );
          if (frame?.data_base64) {
            dataUrl = `data:${frame.mime ?? "image/jpeg"};base64,${frame.data_base64}`;
          }
        }
        if (!dataUrl) throw new Error("No frame available");
        const blob = await (await fetch(dataUrl)).blob();
        const blobUrl = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = blobUrl;
        a.download = filename;
        document.body.appendChild(a);
        a.click();
        a.remove();
        setTimeout(() => URL.revokeObjectURL(blobUrl), 4000);
        statusMsg = `Downloaded ${filename}`;
      }
      setTimeout(() => {
        statusMsg = "";
      }, 4500);
    } catch (e) {
      statusMsg = `Snapshot error: ${e instanceof Error ? e.message : String(e)}`;
    } finally {
      savingSnapshot = false;
    }
  }
</script>

<div class="stream-win" data-stream-window>
  <header class="sw-head">
    <Icon name={isPipelinePreviewTarget ? "layers" : "camera"} />
    <b>{device?.name ?? parsed.boardId}</b>
    <span class="chip {paused ? 'warn' : camStatus === 'live' || effectiveFps > 0 ? 'ok' : camStatus === 'error' ? 'err' : 'neu'} mono">
      <span class="dot {paused ? 'warn' : camStatus === 'live' || effectiveFps > 0 ? 'ok pulse' : camStatus === 'error' ? 'err' : 'off'}"></span>
      {#if paused}
        Paused
      {:else if camStatus === "error"}
        Error
      {:else if effectiveFps > 0}
        {effectiveFps} fps
      {:else if camStatus === "live"}
        Live
      {:else}
        Connecting…
      {/if}
    </span>
    {#if resolution}
      <span class="chip neu mono">{resolution}</span>
    {/if}
    {#if bandwidthText}
      <span class="chip info mono" data-stream-bandwidth>{bandwidthText}</span>
    {/if}
    {#if effectiveFrameBytes > 0}
      <span class="faint mono" style="font-size:11px">{(effectiveFrameBytes / 1024).toFixed(1)} KB/f</span>
    {/if}
    <span class="sp"></span>
    {#if availableStreams.length > 1}
      <select
        class="sel"
        aria-label="Camera stream"
        value={activeCamera?.id ?? ""}
        onchange={(e) => {
          selectedCamId = (e.currentTarget as HTMLSelectElement).value;
          paused = false;
          frozenSrc = null;
          camSrc = null;
          resolution = "";
          fps = 0;
          frameBytes = 0;
          bytesPerSec = 0;
          styxStats = null;
          streamNonce += 1;
        }}
      >
        {#each availableStreams as c (c.id)}
          <option value={c.id}>{c.name}</option>
        {/each}
      </select>
    {/if}
    <button type="button" class="btn sm {paused ? 'pri' : 'quiet'}" data-stream-pause onclick={togglePause}>
      <Icon name={paused ? "play" : "pause"} />{paused ? "Resume" : "Pause"}
    </button>
    <button
      type="button"
      class="btn sm"
      disabled={!activeCamera || savingSnapshot}
      data-stream-snapshot
      onclick={saveSnapshot}
    >
      <Icon name="download" />{savingSnapshot ? "Saving…" : "Snapshot"}
    </button>
  </header>

  <main class="sw-stage">
    {#if displaySrc}
      <img
        bind:this={imgEl}
        src={displaySrc}
        alt="Live camera feed"
        class="sw-img"
        onload={(e) => {
          const img = e.currentTarget as HTMLImageElement;
          if (img.naturalWidth > 0) resolution = `${img.naturalWidth}×${img.naturalHeight}`;
          if (!paused && usingDirectMjpeg) camStatus = "live";
        }}
        onerror={() => {
          if (!paused && usingDirectMjpeg) {
            directFailedFor = mjpegKey;
            usingDirectMjpeg = false;
            camSrc = null;
          }
        }}
      />
      <MlOverlay boardId={parsed.boardId} />
    {:else if paused}
      <div class="sw-empty">
        <Icon name="pause" sm={false} />
        <div>Stream paused</div>
      </div>
    {:else}
      <div class="sw-empty">
        <Icon name="camera" sm={false} />
        <div>
          {camNotFound ? "Camera not found" : `Waiting for live stream from ${activeCamera ? cameraTitle(activeCamera) : parsed.boardId}…`}
        </div>
      </div>
    {/if}
  </main>

  <footer class="sw-foot mono">
    <span>{statusMsg || (camNotFound ? "Camera not found" : activeCamera ? (activeCamera.kind === "http" ? activeCamera.url : `${activeCamera.topic}.${activeCamera.field}`) : "No camera selected")}</span>
    <span class="sp"></span>
    <span>{isPipelinePreviewTarget ? "Pipeline Preview Stream · Atlas" : "Unobstructed Live Stream · Atlas"}</span>
  </footer>
</div>

<style>
  .stream-win {
    width: 100vw;
    height: 100vh;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    color: var(--fg);
    overflow: hidden;
  }
  .sw-head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    padding: 6px 10px;
    background: var(--inset);
    border-bottom: 1px solid var(--hairline);
    flex-shrink: 0;
  }
  .sw-stage {
    flex: 1;
    min-height: 0;
    background: var(--bg);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .sw-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .sw-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    color: var(--fg-faint);
    font-size: 13px;
  }
  .sw-foot {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    font-size: 11px;
    color: var(--fg-faint);
    background: var(--inset);
    border-top: 1px solid var(--hairline);
    flex-shrink: 0;
  }
  .sp { flex: 1; }
  .faint { color: var(--fg-faint); }
  .sel {
    background: var(--glass);
    border: 1px solid var(--glass-border);
    color: var(--fg);
    border-radius: var(--r);
    padding: 3px 8px;
    font-size: 12px;
  }
</style>
