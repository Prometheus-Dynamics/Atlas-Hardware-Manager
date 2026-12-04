<script lang="ts">
  // Unified ESP32 / USB-Serial MCU screen:
  // - Fixes `esp.ports` response unwrap (`{ ports: [...] }`) so activePort resolves reliably
  // - Fixes `esp.watch.stop` (`{ device }`) and live async probe/flash status via `topic("esp")`
  // - Always explains why any control is disabled with clear inline/tooltip feedback
  import { onMount } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import { call } from "../api/client";
  import { breadcrumb, inventory, topic } from "../stores/app.svelte";
  import { isUsbSerialMcu, nameOf, stateOf } from "../devices/state";
  import {
    espDeviceIdForPort,
    formatUsbId,
    type EspDeviceView,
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

  const mcuDevices = $derived(inventory().devices.filter(isUsbSerialMcu));
  const device = $derived(mcuDevices.find((d) => d.id === id) ?? inventory().devices.find((d) => d.id === id));

  // Fall back to the device record's own USB-serial address if `esp.ports` hasn't answered yet.
  const activePortPath = $derived(
    selectedPort ||
      ports.find((p) => device && (espDeviceIdForPort(p) === device.id || p.path === device.identity.address))?.path ||
      device?.identity.address ||
      ports[0]?.path ||
      "",
  );
  const activePort = $derived(ports.find((p) => p.path === activePortPath));
  const espDeviceKey = $derived(
    device?.id || (activePort ? espDeviceIdForPort(activePort) : ""),
  );

  // Live ESP32 state pushed by Rust on `esp` and `esp-watch:<device>` topics.
  type EspTopic = { devices?: Record<string, EspDeviceView> };
  const espState = $derived(topic<EspTopic>("esp"));
  const deviceView = $derived(espDeviceKey ? espState?.devices?.[espDeviceKey] : undefined);
  const lastOp = $derived(deviceView?.last_op);

  const watchKey = $derived(espDeviceKey ? `esp-watch:${espDeviceKey}` : "");
  const watch = $derived(watchKey ? topic<EspWatchSnapshot>(watchKey) : undefined);
  const watching = $derived(watch?.status === "watching");
  const telemetry = $derived(watch?.telemetry ?? null);
  const lines = $derived(watch?.lines ?? []);

  const disabledReason = $derived.by(() => {
    if (!activePortPath) return "No USB-serial port detected for this MCU. Check USB cable or udev permissions.";
    if (busy) return `Operation in progress (${busy})…`;
    return "";
  });

  async function refreshPorts() {
    try {
      const [pRes, h] = await Promise.all([
        call<{ ports?: EspPort[] } | EspPort[]>("esp.ports"),
        call<EspHealthReport>("esp.health").catch(() => null),
      ]);
      ports = Array.isArray(pRes) ? pRes : (pRes?.ports ?? []);
      health = h;
      if (!selectedPort && activePortPath) selectedPort = activePortPath;
    } catch (e) {
      message = { ok: false, text: e instanceof Error ? e.message : String(e) };
    }
  }

  onMount(() => {
    void refreshPorts();
  });

  async function toggleWatch() {
    if (!activePortPath || busy) return;
    busy = "watch";
    message = null;
    try {
      if (watching) {
        await call("esp.watch.stop", { device: espDeviceKey });
        breadcrumb(`esp.watch.stop ${espDeviceKey}`);
      } else {
        await call("esp.watch.start", {
          device: espDeviceKey || undefined,
          port: activePortPath,
          baud,
        });
        breadcrumb(`esp.watch.start ${activePortPath}`);
      }
    } catch (e) {
      message = { ok: false, text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function runProbe() {
    if (!activePortPath || busy) return;
    busy = "probe";
    message = { ok: true, text: `Probing chip on ${activePortPath}…` };
    tab = "probe";
    try {
      await call("esp.probe", {
        device: espDeviceKey || undefined,
        port: activePortPath,
        baud,
      });
      message = { ok: true, text: `Probe queued for ${activePortPath}; live results appear below.` };
    } catch (e) {
      message = { ok: false, text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function runFlash(recover = false) {
    if (!activePortPath || busy) return;
    if (!manifestPath.trim()) {
      message = {
        ok: false,
        text: "Enter the path to a verified gaia.flash-manifest JSON file before flashing or recovering.",
      };
      return;
    }
    busy = recover ? "recover" : "flash";
    message = { ok: true, text: `${recover ? "Recovery" : "Flash"} starting on ${activePortPath}…` };
    try {
      await call(recover ? "esp.recover" : "esp.flash", {
        device: espDeviceKey || undefined,
        port: activePortPath,
        manifest: manifestPath.trim(),
      });
      message = { ok: true, text: `${recover ? "Recovery" : "Flash"} job running on ${activePortPath}.` };
    } catch (e) {
      message = { ok: false, text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }
</script>

<Page
  title={device ? nameOf(device) : activePort?.product ?? "ESP32 MCU"}
  crumb="Devices / ESP32 /"
  grid="grid-template-rows:auto minmax(0,1fr); grid-template-columns:minmax(0,1fr);"
>
  {#snippet chips()}
    {#if device}
      {@const st = stateOf(device)}
      <span class="chip {st.tone}"><span class="dot {st.dot}"></span>{st.word}</span>
    {/if}
    <span class="chip info">ESP32 MCU</span>
    {#if activePortPath}
      <span class="chip neu mono">{activePortPath}</span>
    {/if}
    {#if activePort}
      <span class="chip neu mono">{formatUsbId(activePort.vid, activePort.pid)}</span>
    {/if}
  {/snippet}

  {#snippet actions()}
    <button type="button" class="btn quiet" onclick={refreshPorts}><Icon name="retry" />Refresh</button>
    <button
      type="button"
      class="btn"
      disabled={!activePortPath || !!busy}
      title={disabledReason || "Query ESP32 chip revision, flash size, and MAC"}
      onclick={runProbe}
    >
      <Icon name="activity" />{busy === "probe" ? "Probing…" : "Probe"}
    </button>
    <button
      type="button"
      class="btn pri"
      disabled={!activePortPath || !!busy}
      title={disabledReason || "Read non-resetting serial logs & telemetry"}
      onclick={toggleWatch}
    >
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
        <div class="lbl">Serial Port</div>
        <div class="val mono" style="font-size:15px">{activePortPath || "—"}</div>
        <div class="foot">{activePort?.usb_port ?? device?.identity.attributes["usb-port"] ?? "USB-Serial"}</div>
      </div>
      <div class="tile">
        <div class="lbl">Chip / Serial</div>
        <div class="val mono" style="font-size:14px">{lastOp?.board?.chip ?? activePort?.serial ?? device?.serial ?? "—"}</div>
        <div class="foot">{lastOp?.board?.flash_size ? `Flash ${lastOp.board.flash_size}` : activePort ? formatUsbId(activePort.vid, activePort.pid) : "Click Probe to inspect chip"}</div>
      </div>
      <div class="tile">
        <div class="lbl">Frame Rate</div>
        <div class="val">{telemetry?.fps_latest !== undefined ? telemetry.fps_latest.toFixed(1) : "—"} <small>fps</small></div>
        <div class="foot">{telemetry?.samples ? `${telemetry.samples} frames` : "Open console for live FPS"}</div>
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
      <button type="button" class:on={tab === "console"} onclick={() => (tab = "console")}><Icon name="terminal" />Serial Console</button>
      <button type="button" class:on={tab === "flash"} onclick={() => (tab = "flash")}><Icon name="bolt" />Flash &amp; Recover</button>
      <button type="button" class:on={tab === "probe"} onclick={() => (tab = "probe")}><Icon name="activity" />Probe &amp; Health</button>
    </div>

    {#if disabledReason}
      <div class="note warn" style="margin:8px 12px 0">{disabledReason}</div>
    {/if}
    {#if message}
      <div class="note {message.ok ? 'ok' : 'err'}" style="margin:8px 12px 0">{message.text}</div>
    {/if}
    {#if lastOp?.error}
      <div class="note err" style="margin:8px 12px 0">{lastOp.kind} failed: {lastOp.error}</div>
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
            <button
              type="button"
              class="btn sm pri"
              disabled={!activePortPath || !!busy}
              title={disabledReason || "Start or stop non-resetting serial watch"}
              onclick={toggleWatch}
            >
              {watching ? "Stop watching" : "Start watching"}
            </button>
          </div>
          <div class="term">
            {#each lines as ln (ln.seq)}
              <div>{ln.line}</div>
            {:else}
              <div class="faint">
                {watch?.error
                  ? `Watch error: ${watch.error}`
                  : 'Press "Start watching" to read non-resetting serial output and FPS telemetry from this ESP32.'}
              </div>
            {/each}
          </div>
        </div>
      {:else if tab === "flash"}
        <div class="pane" style="display:flex;padding:12px;gap:10px;overflow-y:auto">
          <div class="muted" style="font-size:11.5px">
            Flash or recover <b>{activePortPath || "this ESP32"}</b> using a verified <code>gaia.flash-manifest</code> JSON file. Any active serial watch pauses automatically while flashing.
          </div>
          <div style="display:flex;gap:8px;max-width:680px;flex-wrap:wrap">
            <input class="inp mono" style="flex:1;min-width:260px" bind:value={manifestPath} placeholder="/path/to/flash-manifest.json" />
            <button
              type="button"
              class="btn pri"
              disabled={!activePortPath || !!busy}
              title={disabledReason || "Verify manifest SHA-256/CRC32C and flash"}
              onclick={() => runFlash(false)}
            >
              <Icon name="bolt" />{busy === "flash" ? "Flashing…" : "Flash"}
            </button>
            <button
              type="button"
              class="btn danger"
              disabled={!activePortPath || !!busy}
              title={disabledReason || "Full erase + recover flash"}
              onclick={() => runFlash(true)}
            >
              {busy === "recover" ? "Recovering…" : "Erase & Recover"}
            </button>
          </div>
          {#if lastOp && (lastOp.kind === "flash" || lastOp.kind === "recover")}
            <div class="note {lastOp.status === 'succeeded' ? 'ok' : lastOp.status === 'failed' ? 'err' : 'info'}">
              <b>{lastOp.kind} ({lastOp.status}):</b> {lastOp.flash?.output ?? lastOp.recover?.flash_output ?? lastOp.error ?? "Running…"}
            </div>
          {/if}
        </div>
      {:else}
        <div class="pane" style="display:flex;padding:12px;gap:10px;overflow-y:auto">
          {#if health}
            <div class="note {health.espflash_ok ? 'ok' : 'warn'}">
              <b>Host espflash:</b> {health.espflash_ok ? `ready (${health.espflash_version ?? "detected"})` : `not available (${health.espflash_error ?? "install espflash"})`}
              · {health.device_count} USB-serial {health.device_count === 1 ? "port" : "ports"} visible ({health.all_accessible ? "all read/write accessible" : "check dialout/udev permissions"}).
            </div>
          {/if}
          {#if lastOp?.board}
            <div class="probe-grid mono">
              <div><span class="faint">Chip</span><b>{lastOp.board.chip}</b></div>
              <div><span class="faint">Revision</span><span>{lastOp.board.revision ?? "—"}</span></div>
              <div><span class="faint">Flash size</span><span>{lastOp.board.flash_size ?? "—"}</span></div>
              <div><span class="faint">Crystal</span><span>{lastOp.board.crystal_frequency ?? "—"}</span></div>
              <div><span class="faint">MAC</span><span>{lastOp.board.mac ?? "—"}</span></div>
              <div><span class="faint">Features</span><span>{lastOp.board.features ?? "—"}</span></div>
            </div>
          {:else if lastOp?.kind === "probe" && lastOp.status !== "failed"}
            <div class="note info"><span class="dot spin"></span>Probing chip on {activePortPath}…</div>
          {:else}
            <div class="empty-box" style="margin:0">
              <div>Click <b>Probe</b> in the top bar to read chip revision, flash size, crystal frequency, and MAC address.</div>
              <button type="button" class="btn sm pri" disabled={!activePortPath || !!busy} onclick={runProbe}>
                <Icon name="activity" />Probe now
              </button>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </section>
</Page>

<style>
  .mcu-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass-strong);
    font-size: 11px;
  }
  .probe-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
    gap: 8px;
    padding: 10px 12px;
    border: 1px solid var(--glass-border);
    border-radius: 6px;
    background: var(--inset);
    font-size: 11px;
  }
  .probe-grid > div {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
</style>
