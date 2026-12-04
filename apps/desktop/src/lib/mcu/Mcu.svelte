<script lang="ts">
  // Unified ESP32 / USB-Serial MCU screen matching the exact Board.svelte precision dark design
  // language: clean header chips, vitals strip (FPS / P50 / P99 / port), Serial Console, Flash &
  // Recover, and Probe & Health tabs.
  import { onMount } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import { call } from "../api/client";
  import { breadcrumb, inventory, topic } from "../stores/app.svelte";
  import { isUsbSerialMcu, nameOf, stateOf } from "../devices/state";
  import {
    espDeviceIdForPort,
    formatUsbId,
    type EspHealthReport,
    type EspPort,
    type EspWatchSnapshot,
  } from "./types";

  let { id = "" }: { id?: string } = $props();

  type Tab = "console" | "flash" | "probe";
  let tab = $state<Tab>("console");
  let ports = $state<EspPort[]>([]);
  let health = $state<EspHealthReport | null>(null);
  let selectedPort = $state("");
  let baud = $state(115200);
  let manifestPath = $state("");
  let busy = $state("");
  let message = $state<{ ok: boolean; text: string } | null>(null);
  let probeOutput = $state<Record<string, unknown> | null>(null);

  const mcuDevices = $derived(inventory().devices.filter(isUsbSerialMcu));
  const device = $derived(mcuDevices.find((d) => d.id === id) ?? inventory().devices.find((d) => d.id === id));
  const activePort = $derived(
    ports.find((p) => p.path === selectedPort) ??
      ports.find((p) => device && espDeviceIdForPort(p) === device.id) ??
      ports[0],
  );
  const watchKey = $derived(activePort ? `esp-watch:${espDeviceIdForPort(activePort)}` : "");
  const watch = $derived(watchKey ? topic<EspWatchSnapshot>(watchKey) : undefined);
  const watching = $derived(watch?.status === "watching");
  const telemetry = $derived(watch?.telemetry ?? null);
  const lines = $derived(watch?.lines ?? []);

  async function refreshPorts() {
    try {
      const [p, h] = await Promise.all([
        call<EspPort[]>("esp.ports"),
        call<EspHealthReport>("esp.health").catch(() => null),
      ]);
      ports = p ?? [];
      health = h;
      if (!selectedPort && activePort) selectedPort = activePort.path;
    } catch (e) {
      message = { ok: false, text: e instanceof Error ? e.message : String(e) };
    }
  }

  onMount(() => {
    void refreshPorts();
  });

  async function toggleWatch() {
    if (!activePort || busy) return;
    busy = "watch";
    message = null;
    try {
      if (watching) {
        await call("esp.watch.stop", { port: activePort.path });
        breadcrumb(`esp.watch.stop ${activePort.path}`);
      } else {
        await call("esp.watch.start", { port: activePort.path, baud });
        breadcrumb(`esp.watch.start ${activePort.path}`);
      }
    } catch (e) {
      message = { ok: false, text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function runProbe() {
    if (!activePort || busy) return;
    busy = "probe";
    message = null;
    try {
      probeOutput = await call<Record<string, unknown>>("esp.probe", { port: activePort.path });
      message = { ok: true, text: `Probed ${activePort.path} successfully.` };
    } catch (e) {
      message = { ok: false, text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function runFlash(recover = false) {
    if (!activePort || busy) return;
    if (!manifestPath.trim()) {
      message = { ok: false, text: "Enter a firmware manifest or .bin path to flash." };
      return;
    }
    busy = recover ? "recover" : "flash";
    message = null;
    try {
      await call(recover ? "esp.recover" : "esp.flash", {
        port: activePort.path,
        manifest: manifestPath.trim(),
      });
      message = { ok: true, text: `${recover ? "Recovery" : "Flash"} job started on ${activePort.path}.` };
    } catch (e) {
      message = { ok: false, text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }
</script>

<Page
  title={device ? nameOf(device) : activePort?.product ?? "ESP32 MCU"}
  crumb="Devices / USB-Serial /"
  grid="grid-template-rows:auto minmax(0,1fr); grid-template-columns:minmax(0,1fr);"
>
  {#snippet chips()}
    {#if device}
      {@const st = stateOf(device)}
      <span class="chip {st.tone}"><span class="dot {st.dot}"></span>{st.word}</span>
    {/if}
    {#if activePort}
      <span class="chip neu mono">{activePort.path}</span>
      <span class="chip neu mono">{formatUsbId(activePort.vid, activePort.pid)}</span>
    {:else}
      <span class="chip off">No USB-serial port selected</span>
    {/if}
  {/snippet}

  {#snippet actions()}
    <button class="btn quiet" onclick={refreshPorts}><Icon name="retry" />Refresh</button>
    <button class="btn" disabled={!activePort || !!busy} onclick={runProbe}><Icon name="activity" />Probe</button>
    <button class="btn pri" disabled={!activePort || !!busy} onclick={toggleWatch}>
      <Icon name={watching ? "stop" : "terminal"} />{watching ? "Stop console" : "Open console"}
    </button>
  {/snippet}

  <section class="panel" data-panel="mcu-vitals">
    <div class="ph">
      <h2>MCU Vitals</h2>
      {#if ports.length > 1}
        <select class="sel" aria-label="USB-serial port" bind:value={selectedPort}>
          {#each ports as p (p.path)}
            <option value={p.path}>{p.path} ({p.product ?? formatUsbId(p.vid, p.pid)})</option>
          {/each}
        </select>
      {/if}
      <span class="grow"></span>
      <span class="chip {watching ? 'ok' : 'neu'}">
        {#if watching}<span class="dot ok pulse"></span>Streaming {baud} baud{:else}Idle{/if}
      </span>
    </div>
    <div class="pb flush tiles">
      <div class="tile">
        <div class="lbl">Port</div>
        <div class="val mono" style="font-size:15px">{activePort?.path ?? "—"}</div>
        <div class="foot">{activePort?.usb_port ?? "USB-Serial"}</div>
      </div>
      <div class="tile">
        <div class="lbl">Serial</div>
        <div class="val mono" style="font-size:15px">{activePort?.serial ?? "—"}</div>
        <div class="foot">{activePort ? formatUsbId(activePort.vid, activePort.pid) : "Not connected"}</div>
      </div>
      <div class="tile">
        <div class="lbl">Frame rate</div>
        <div class="val">{telemetry?.fps_latest !== undefined ? telemetry.fps_latest.toFixed(1) : "—"} <small>fps</small></div>
        <div class="foot">{telemetry?.samples ? `${telemetry.samples} frames` : "Start console for telemetry"}</div>
      </div>
      <div class="tile">
        <div class="lbl">Latency P50 / P99</div>
        <div class="val">
          {telemetry?.p50_ms !== undefined ? telemetry.p50_ms.toFixed(1) : "—"}
          <small>/ {telemetry?.p99_ms !== undefined ? telemetry.p99_ms.toFixed(1) : "—"} ms</small>
        </div>
        <div class="foot">MAX {telemetry?.max_ms !== undefined ? `${telemetry.max_ms.toFixed(1)} ms` : "—"}</div>
      </div>
    </div>
  </section>

  <section class="panel fill" data-panel="mcu-dock">
    <div class="tabbar">
      <button type="button" class="tab-btn" class:on={tab === "console"} onclick={() => (tab = "console")}><Icon name="terminal" />Serial Console</button>
      <button type="button" class="tab-btn" class:on={tab === "flash"} onclick={() => (tab = "flash")}><Icon name="bolt" />Flash &amp; Recover</button>
      <button type="button" class="tab-btn" class:on={tab === "probe"} onclick={() => (tab = "probe")}><Icon name="activity" />Probe &amp; Health</button>
    </div>

    {#if message}
      <div class="note {message.ok ? 'ok' : 'err'}" style="margin:8px 12px 0">{message.text}</div>
    {/if}

    <div class="panes">
      {#if tab === "console"}
        <div class="pane" style="display:flex">
          <div class="mcu-bar">
            <span class="faint">Baud</span>
            <select class="sel" bind:value={baud} disabled={watching}>
              <option value={115200}>115200</option>
              <option value={460800}>460800</option>
              <option value={921600}>921600</option>
            </select>
            <span class="sp"></span>
            <button class="btn sm pri" disabled={!activePort || !!busy} onclick={toggleWatch}>
              {watching ? "Stop" : "Start watching"}
            </button>
          </div>
          <div class="term">
            {#each lines as ln (ln.seq)}
              <div>{ln.line}</div>
            {:else}
              <div class="faint">Press "Start watching" to read non-resetting serial output from this MCU.</div>
            {/each}
          </div>
        </div>
      {:else if tab === "flash"}
        <div class="pane" style="display:flex;padding:12px;gap:10px">
          <div class="muted" style="font-size:11.5px">
            Flash or recover this ESP32 using a verified `gaia.flash-manifest` JSON or merged firmware binary. Any active serial watch pauses automatically.
          </div>
          <div style="display:flex;gap:8px;max-width:620px">
            <input class="inp mono" bind:value={manifestPath} placeholder="/path/to/flash-manifest.json" />
            <button class="btn pri" disabled={!activePort || !!busy} onclick={() => runFlash(false)}>
              <Icon name="bolt" />{busy === "flash" ? "Flashing…" : "Flash"}
            </button>
            <button class="btn" disabled={!activePort || !!busy} onclick={() => runFlash(true)}>Recover</button>
          </div>
        </div>
      {:else}
        <div class="pane" style="display:flex;padding:12px;gap:10px;overflow-y:auto">
          {#if health}
            <div class="note {health.espflash_ok ? 'ok' : 'warn'}">
              Host espflash readiness: {health.espflash_ok ? "ready" : "missing tools"} ({health.espflash_version ?? health.espflash_error ?? "not detected"})
            </div>
          {/if}
          {#if probeOutput}
            <pre class="mono" style="margin:0;padding:10px;background:var(--inset);border:1px solid var(--hairline);border-radius:4px;overflow:auto">{JSON.stringify(probeOutput, null, 2)}</pre>
          {:else}
            <div class="empty-box" style="margin:0">
              <div>Click <b>Probe</b> in the top bar to query chip revision, flash size, and MAC address.</div>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </section>
</Page>

<style>
  .tab-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 0 12px;
    border: 0;
    border-bottom: 2px solid transparent;
    margin-bottom: -1px;
    background: transparent;
    color: var(--fg-muted);
    font-size: 11.5px;
    cursor: default;
  }
  .tab-btn:hover {
    color: var(--fg);
    background: var(--glass-hover);
  }
  .tab-btn.on {
    color: var(--accent-text);
    border-bottom-color: var(--accent);
    font-weight: 600;
  }
  .mcu-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass-strong);
    font-size: 11px;
  }
</style>
