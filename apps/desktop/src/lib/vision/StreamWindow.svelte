<script lang="ts">
  // Standalone resizable Pop-out Live Camera / Pipeline Stream Window (`#/stream/<boardId>/<camId>`).
  // Renders the unobstructed live feed edge-to-edge with a sleek header/footer bar (zero badges covering video!).
  import { untrack } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import { inventory, topic } from "../stores/app.svelte";
  import type { BoardCamera, BoardView } from "../board/types";
  import { directMjpegUrl, startCameraStream } from "./cameraStream";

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
  let resolution = $state("");

  const activeCamera = $derived(
    cameras.find((c) => c.id === (selectedCamId || parsed.camId)) ?? cameras[0] ?? null,
  );
  const candidateMjpeg = $derived(
    !paused && activeCamera ? directMjpegUrl(activeCamera, device?.app_url ?? null) : null,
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

  // Keep board open while popped-out window is open
  $effect(() => {
    const id = parsed.boardId;
    if (!id) return;
    void call("board.open", { id }).catch(() => {});
    return () => {
      void call("board.close", { id }).catch(() => {});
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
    return startCameraStream(bid, cam, (u) => {
      if (u.src) camSrc = u.src;
      fps = u.fps;
      frameBytes = u.bytes;
      camStatus = u.status;
    });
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
    <Icon name="camera" />
    <b>{device?.name ?? parsed.boardId}</b>
    <span class="chip {camStatus === 'live' ? 'ok' : camStatus === 'error' ? 'err' : 'neu'} mono">
      <span class="dot {camStatus === 'live' ? 'ok pulse' : camStatus === 'error' ? 'err' : 'off'}"></span>
      {paused ? "Paused" : camStatus === "live" ? (fps > 0 ? `Live · ${fps} fps` : "Live") : "Connecting…"}
    </span>
    {#if resolution}
      <span class="chip neu mono">{resolution}</span>
    {/if}
    {#if frameBytes > 0}
      <span class="faint mono" style="font-size:11px">{(frameBytes / 1024).toFixed(1)} KB/f</span>
    {/if}
    <span class="sp"></span>
    {#if cameras.length > 1}
      <select
        class="sel"
        aria-label="Camera stream"
        value={activeCamera?.id ?? ""}
        onchange={(e) => {
          selectedCamId = (e.currentTarget as HTMLSelectElement).value;
          camSrc = null;
        }}
      >
        {#each cameras as c (c.id)}
          <option value={c.id}>{c.name}</option>
        {/each}
      </select>
    {/if}
    <button type="button" class="btn sm quiet" onclick={togglePause}>
      {paused ? "Resume" : "Pause"}
    </button>
    <button type="button" class="btn sm" disabled={!activeCamera || savingSnapshot} onclick={saveSnapshot}>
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
    {:else if paused}
      <div class="sw-empty">
        <Icon name="pause" sm={false} />
        <div>Stream paused</div>
      </div>
    {:else}
      <div class="sw-empty">
        <Icon name="camera" sm={false} />
        <div>Waiting for live stream from {activeCamera?.name ?? parsed.boardId}…</div>
      </div>
    {/if}
  </main>

  <footer class="sw-foot mono">
    <span>{statusMsg || (activeCamera ? (activeCamera.kind === "http" ? activeCamera.url : `${activeCamera.topic}.${activeCamera.field}`) : "No camera selected")}</span>
    <span class="sp"></span>
    <span>Unobstructed Live Stream · Atlas</span>
  </footer>
</div>

<style>
  .stream-win {
    width: 100vw;
    height: 100vh;
    display: flex;
    flex-direction: column;
    background: var(--bg-0, #0c0e12);
    color: var(--ink, #e5e7eb);
    overflow: hidden;
  }
  .sw-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    background: var(--bg-1, #14171f);
    border-bottom: 1px solid var(--line, #262b36);
    flex-shrink: 0;
  }
  .sw-stage {
    flex: 1;
    min-height: 0;
    background: #050608;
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
    gap: 10px;
    color: var(--ink-3, #94a3b8);
    font-size: 13px;
  }
  .sw-foot {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 5px 12px;
    font-size: 11px;
    color: var(--ink-3, #94a3b8);
    background: var(--bg-1, #14171f);
    border-top: 1px solid var(--line, #262b36);
    flex-shrink: 0;
  }
  .sp { flex: 1; }
  .faint { color: var(--ink-3, #94a3b8); }
  .sel {
    background: var(--bg-0, #0c0e12);
    border: 1px solid var(--line, #262b36);
    color: var(--ink, #e5e7eb);
    border-radius: 5px;
    padding: 3px 8px;
    font-size: 12px;
  }
</style>
