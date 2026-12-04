<script lang="ts">
  // Standalone resizable Pop-out Live Camera / Pipeline Stream Window (`#/stream/<boardId>/<camId>`).
  // Renders the unobstructed live feed edge-to-edge with a sleek header/footer bar (zero badges covering video!).
  import { untrack } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import { call } from "../api/client";
  import { inventory, topic } from "../stores/app.svelte";
  import type { BoardCamera, BoardView } from "../board/types";
  import { startCameraStream } from "./cameraStream";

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
  let camStatus = $state<"waiting" | "live" | "error">("waiting");
  let fps = $state(0);
  let frameBytes = $state(0);
  let resolution = $state("");

  const activeCamera = $derived(
    cameras.find((c) => c.id === (selectedCamId || parsed.camId)) ?? cameras[0] ?? null,
  );
  const activeCamKey = $derived(
    activeCamera
      ? `${parsed.boardId}|${activeCamera.id}|${activeCamera.kind === "http" ? activeCamera.url : activeCamera.topic}`
      : "",
  );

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
    if (!key || isPaused) return;
    const cam = untrack(() => activeCamera);
    const bid = untrack(() => parsed.boardId);
    if (!cam || !bid) return;
    return startCameraStream(bid, cam, (u) => {
      if (u.src) camSrc = u.src;
      fps = u.fps;
      frameBytes = u.bytes;
      camStatus = u.status;
    });
  });

  function saveSnapshot() {
    if (!camSrc) return;
    const a = document.createElement("a");
    a.href = camSrc;
    a.download = `atlas-stream-${activeCamera?.name.replace(/[^a-z0-9-_]+/gi, "_") ?? "cam"}.jpg`;
    a.click();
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
    <button type="button" class="btn sm quiet" onclick={() => (paused = !paused)}>
      {paused ? "Resume" : "Pause"}
    </button>
    <button type="button" class="btn sm" disabled={!camSrc} onclick={saveSnapshot}>
      <Icon name="download" />Snapshot
    </button>
  </header>

  <main class="sw-stage">
    {#if camSrc}
      <img
        src={camSrc}
        alt="Live camera feed"
        class="sw-img"
        onload={(e) => {
          const img = e.currentTarget as HTMLImageElement;
          if (img.naturalWidth > 0) resolution = `${img.naturalWidth}×${img.naturalHeight}`;
        }}
      />
    {:else}
      <div class="sw-empty">
        <Icon name="camera" sm={false} />
        <div>Waiting for live stream from {activeCamera?.name ?? parsed.boardId}…</div>
      </div>
    {/if}
  </main>

  <footer class="sw-foot mono">
    <span>{activeCamera ? (activeCamera.kind === "http" ? activeCamera.url : `${activeCamera.topic}.${activeCamera.field}`) : "No camera selected"}</span>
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
