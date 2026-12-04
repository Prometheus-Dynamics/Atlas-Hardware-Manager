<script lang="ts">
  // Unified ESP32 / USB-Serial MCU screen:
  // - One dedicated page per MCU (no redundant internal port switcher dropdown)
  // - Live `esp.watch.start` / `esp.probe` passing single unambiguous selector
  // - Live `[MCU]` telemetry vitals: FPS, AVG/P50/P90/P99/MAX latency, tags, heap used/free, temp
  // - Flash & Recover with Firmware Profile Picker + Local `.bin` Upload + 5-stage progress
  // - Dismissible notices everywhere
  import { onMount, untrack } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import Spark from "../ui/Spark.svelte";
  import { call } from "../api/client";
  import { breadcrumb, inventory, topic } from "../stores/app.svelte";
  import { isUsbSerialMcu, nameOf, stateOf } from "../devices/state";
  import { size } from "../ui/format";
  import {
    espDeviceIdForPort,
    formatUsbId,
    type EspDeviceView,
    type EspFirmwareProfile,
    type EspHealthReport,
    type EspPort,
    type EspWatchSnapshot,
  } from "./types";

  let { id = "" }: { id?: string } = $props();

  type Tab = "console" | "flash" | "probe";
  let tab = $state<Tab>("console");
  let ports = $state<EspPort[]>([]);
  let health = $state<EspHealthReport | null>(null);
  let profiles = $state<EspFirmwareProfile[]>([]);
  let selectedProfile = $state("");
  let pickedFile = $state<{ path: string; name: string; size: number; kind: "bin" | "manifest" } | null>(null);
  let flashOffset = $state("0x0");
  let baud = $state(115200);
  let busy = $state("");
  let notice = $state<{ tone: "ok" | "err" | "info" | "warn"; text: string } | null>(null);
  let lastOpDismissed = $state("");

  const mcuDevices = $derived(inventory().devices.filter(isUsbSerialMcu));
  const device = $derived(mcuDevices.find((d) => d.id === id) ?? inventory().devices.find((d) => d.id === id));

  const matchedPort = $derived(
    ports.find((p) => device && (espDeviceIdForPort(p) === device.id || p.path === device.identity.address)) ??
      ports.find((p) => p.path === id) ??
      undefined,
  );
  const activePortPath = $derived(matchedPort?.path || device?.identity.address || "");
  const espDeviceKey = $derived(device?.id || (matchedPort ? espDeviceIdForPort(matchedPort) : ""));

  type EspTopic = { devices?: Record<string, EspDeviceView> };
  const espState = $derived(topic<EspTopic>("esp"));
  let activeWatchTopic = $state("");
  const deviceView = $derived(espDeviceKey ? espState?.devices?.[espDeviceKey] : undefined);
  const lastOp = $derived(deviceView?.last_op);

  const watchKey = $derived(activeWatchTopic || (espDeviceKey ? `esp-watch:${espDeviceKey}` : ""));
  const watch = $derived(watchKey ? topic<EspWatchSnapshot>(watchKey) : undefined);
  const watching = $derived(watch?.status === "watching");
  const lines = $derived(watch?.lines ?? []);
  const isTinyUsbNcm = $derived(matchedPort?.vid === 0x303a && matchedPort?.pid === 0x4001);

  // Parse EVERY live 1 Hz telemetry line robustly (case-insensitive, supports both `us` -> ms and `ms`,
  // `fps=92.4` and `92.4FPS`, `heap_used=123KB`/`KiB`/bytes, strictly NO `min`!).
  const parsedLineTelemetry = $derived.by(() => {
    type ParsedTick = {
      seq: number;
      ts_ms: number;
      board?: string;
      chip?: string;
      fw?: string;
      fps?: number;
      avg?: number;
      p50?: number;
      p90?: number;
      p99?: number;
      max?: number;
      tags?: number;
      heap_used_bytes?: number;
      heap_free_bytes?: number;
      temp_c?: number;
      uptime?: string;
    };
    const fpsHistory: number[] = [];
    const avgHistory: number[] = [];
    let latest: ParsedTick | null = null;

    const parseDurationMs = (raw?: string): number | undefined => {
      if (!raw) return undefined;
      const m = /^([0-9]+(?:\.[0-9]+)?)(us|µs|ms|s)?$/i.exec(raw.trim());
      if (!m) return undefined;
      const val = Number(m[1]);
      if (!Number.isFinite(val)) return undefined;
      const unit = (m[2] ?? "ms").toLowerCase();
      if (unit === "us" || unit === "µs") return val / 1000;
      if (unit === "s") return val * 1000;
      return val;
    };

    const parseBytes = (raw?: string): number | undefined => {
      if (!raw) return undefined;
      const m = /^([0-9]+(?:\.[0-9]+)?)(b|kb|kib|k|mb|mib|m)?$/i.exec(raw.trim());
      if (!m) return undefined;
      const val = Number(m[1]);
      if (!Number.isFinite(val)) return undefined;
      const unit = (m[2] ?? "").toLowerCase();
      if (unit === "mb" || unit === "mib" || unit === "m") return val * 1024 * 1024;
      if (unit === "kb" || unit === "kib" || unit === "k") return val * 1024;
      // Plain numeric `heap_used=312` in `[MCU]` lines is in KiB if < 4096, bytes otherwise.
      if (!unit && val < 4096) return val * 1024;
      return val;
    };

    for (const ln of lines) {
      const text = ln.line;
      const getToken = (key: string) => {
        const m = new RegExp(`\\b${key}=([^\\s,;|()\\[\\]]+)`, "i").exec(text);
        return m ? m[1] : undefined;
      };
      let fpsRaw = getToken("fps");
      let fps = fpsRaw !== undefined ? Number(fpsRaw.replace(/fps$/i, "")) : undefined;
      if (fps === undefined || !Number.isFinite(fps)) {
        const m = /\b([0-9]+(?:\.[0-9]+)?)\s*fps\b/i.exec(text);
        if (m) fps = Number(m[1]);
      }
      if (fps !== undefined && !Number.isFinite(fps)) fps = undefined;

      const avg = parseDurationMs(getToken("avg"));
      const p50 = parseDurationMs(getToken("p50"));
      const p90 = parseDurationMs(getToken("p90"));
      const p99 = parseDurationMs(getToken("p99"));
      const max = parseDurationMs(getToken("max"));
      const tagsRaw = getToken("tags");
      const tags = tagsRaw !== undefined && Number.isFinite(Number(tagsRaw)) ? Number(tagsRaw) : undefined;
      const heapUsed = parseBytes(getToken("heap_used"));
      const heapFree = parseBytes(getToken("heap_free") ?? getToken("free_heap") ?? getToken("heap"));
      const tempRaw = getToken("temp") ?? getToken("temp_c");
      const tempM = tempRaw ? /^(-?[0-9]+(?:\.[0-9]+)?)/.exec(tempRaw) : null;
      const temp = tempM ? Number(tempM[1]) : undefined;
      const uptime = getToken("uptime");
      const board = getToken("board");
      const chip = getToken("chip");
      const fw = getToken("fw") ?? getToken("firmware");

      const hasAny =
        fps !== undefined ||
        avg !== undefined ||
        p50 !== undefined ||
        p90 !== undefined ||
        p99 !== undefined ||
        max !== undefined ||
        tags !== undefined ||
        heapUsed !== undefined ||
        heapFree !== undefined ||
        temp !== undefined;
      if (!hasAny) continue;

      if (fps !== undefined) fpsHistory.push(fps);
      if (avg !== undefined) avgHistory.push(avg);
      const prev = latest as ParsedTick | null;
      latest = {
        seq: ln.seq,
        ts_ms: ln.ts_ms,
        board: board ?? prev?.board,
        chip: chip ?? prev?.chip,
        fw: fw ?? prev?.fw,
        fps: fps ?? prev?.fps,
        avg: avg ?? prev?.avg,
        p50: p50 ?? prev?.p50,
        p90: p90 ?? prev?.p90,
        p99: p99 ?? prev?.p99,
        max: max ?? prev?.max,
        tags: tags ?? prev?.tags,
        heap_used_bytes: heapUsed ?? prev?.heap_used_bytes,
        heap_free_bytes: heapFree ?? prev?.heap_free_bytes,
        temp_c: temp ?? prev?.temp_c,
        uptime: uptime ?? prev?.uptime,
      };
    }
    return {
      latest,
      fpsHistory: fpsHistory.slice(-60),
      avgHistory: avgHistory.slice(-60),
    };
  });

  // Always prefer the live latest 1 Hz tick (`p`) over the cumulative 200-line soak summary (`t`)
  // so FPS and AVG/P50/P90/P99/MAX reflect every single new second immediately!
  const telemetry = $derived.by(() => {
    const t = watch?.telemetry;
    const p = parsedLineTelemetry.latest;
    if (!t && !p) return null;
    return {
      seq: p?.seq,
      board: p?.board ?? t?.board,
      chip: p?.chip ?? t?.chip,
      fw: p?.fw ?? t?.fw,
      samples: Math.max(t?.samples ?? 0, parsedLineTelemetry.fpsHistory.length),
      fps_latest: p?.fps ?? t?.fps_latest,
      avg_ms: p?.avg ?? t?.avg_ms,
      p50_ms: p?.p50 ?? t?.p50_ms,
      p90_ms: p?.p90 ?? t?.p90_ms,
      p99_ms: p?.p99 ?? t?.p99_ms,
      max_ms: p?.max ?? t?.max_ms,
      tags_latest: p?.tags ?? t?.tags_latest,
      heap_used_bytes: p?.heap_used_bytes ?? t?.heap_used_bytes,
      heap_free_bytes: p?.heap_free_bytes ?? t?.heap_free_bytes,
      temp_c: p?.temp_c ?? t?.temp_c,
      uptime: p?.uptime,
    };
  });

  const needsRomRecovery = $derived(
    Boolean(lastOp?.error && (lastOp.needs_manual_boot || isTinyUsbNcm || /rom|boot|sync|timeout|wedged|busy/i.test(lastOp.error))),
  );

  // Cache probed chip name per ESP device key so exact chip (e.g. ESP32-S3, ESP32-P4, ESP32-C5) persists!
  let cachedChip = $state("");
  $effect(() => {
    const key = espDeviceKey;
    if (!key) {
      cachedChip = "";
      return;
    }
    try {
      cachedChip = localStorage.getItem(`atlas.esp.chip.v1:${key}`) ?? "";
    } catch {
      cachedChip = "";
    }
  });
  $effect(() => {
    const liveChip = telemetry?.chip || lastOp?.board?.chip || "";
    const key = espDeviceKey;
    if (liveChip && key && liveChip !== cachedChip) {
      cachedChip = liveChip;
      try {
        localStorage.setItem(`atlas.esp.chip.v1:${key}`, liveChip);
      } catch {
        // Ignore storage errors
      }
    }
  });

  function formatChipLabel(raw: string): string {
    const m = /esp32[-_]?([a-z][0-9]+)/i.exec(raw);
    if (m) return `ESP32-${m[1]!.toUpperCase()}`;
    if (/esp32\b/i.test(raw)) return "ESP32";
    return raw.toUpperCase();
  }

  const detectedChip = $derived.by(() => {
    const direct = telemetry?.chip || lastOp?.board?.chip || cachedChip;
    if (direct) return `${formatChipLabel(direct)} · Auto-detected`;
    const fromProduct = `${matchedPort?.product ?? ""} ${device?.identity.model ?? ""} ${device?.name ?? ""}`;
    const m = /esp32[-_]?([a-z][0-9]+)/i.exec(fromProduct);
    if (m) return `ESP32-${m[1]!.toUpperCase()} · Auto-detected`;
    return "ESP32 · Probe to identify";
  });

  // Build single unambiguous selector payload for `esp.*` RPC calls.
  function targetSelector(): { device?: string; port?: string } {
    return espDeviceKey ? { device: espDeviceKey } : { port: activePortPath };
  }

  const disabledReason = $derived.by(() => {
    if (!activePortPath) return "No USB-serial port detected for this MCU. Check the USB cable or dialout/udev permissions.";
    if (busy) return `Operation in progress (${busy})…`;
    return "";
  });

  // 5-stage visual progress for Flash / Recover (`Connect -> Erase -> Flash -> Verify -> Reset`).
  const STAGES = ["Connect", "Erase", "Flash", "Verify", "Reset"] as const;
  const flashStageIdx = $derived.by(() => {
    if (!lastOp || (lastOp.kind !== "flash" && lastOp.kind !== "recover")) return -1;
    if (lastOp.status === "done" || lastOp.status === "succeeded") return 5;
    if (lastOp.status === "queued") return 0;
    if (lastOp.status === "running") return lastOp.kind === "recover" ? 1 : 2;
    return -1;
  });

  const activeFirmware = $derived.by(() => {
    if (pickedFile) return pickedFile;
    const found = profiles.find((p) => p.path === selectedProfile);
    if (found) return { path: found.path, name: found.name, size: found.size, kind: found.kind, chip: found.chip };
    return null;
  });

  async function refreshAll() {
    try {
      const [pRes, h, profRes] = await Promise.all([
        call<{ ports?: EspPort[] } | EspPort[]>("esp.ports"),
        call<EspHealthReport>("esp.health").catch(() => null),
        call<{ profiles?: EspFirmwareProfile[] }>("esp.firmware_profiles").catch(() => ({ profiles: [] })),
      ]);
      ports = Array.isArray(pRes) ? pRes : (pRes?.ports ?? []);
      health = h;
      profiles = profRes?.profiles ?? [];
      if (!selectedProfile && profiles[0]) selectedProfile = profiles[0].path;
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  onMount(() => {
    void refreshAll();
  });

  let autoWatchedFor = "";
  $effect(() => {
    void id;
    activeWatchTopic = "";
  });

  // Auto-start DTR/RTS-safe read-only serial watch on page open so live `full-v1` telemetry streams immediately.
  $effect(() => {
    const port = activePortPath;
    const key = espDeviceKey || port;
    const alreadyWatching = watching;
    if (!port || !key || alreadyWatching || autoWatchedFor === key) return;
    autoWatchedFor = key;
    const sel = untrack(() => targetSelector());
    const b = untrack(() => baud);
    untrack(() => {
      void call<{ topic?: string }>("esp.watch.start", { ...sel, baud: b })
        .then((res) => {
          if (res?.topic) activeWatchTopic = res.topic;
        })
        .catch(() => {
          // Port may be busy or wedged in USB-ROM mode; user can retry manually.
        });
    });
  });

  async function toggleWatch() {
    if (!activePortPath || busy) return;
    busy = "watch";
    notice = null;
    try {
      if (watching) {
        await call("esp.watch.stop", { device: espDeviceKey || watch?.device });
        breadcrumb(`esp.watch.stop ${espDeviceKey}`);
      } else {
        const res = await call<{ topic?: string; port?: string }>("esp.watch.start", { ...targetSelector(), baud });
        if (res?.topic) activeWatchTopic = res.topic;
        breadcrumb(`esp.watch.start ${res?.topic ?? espDeviceKey ?? activePortPath}`);
      }
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function runProbe() {
    if (!activePortPath || busy) return;
    busy = "probe";
    lastOpDismissed = "";
    notice = { tone: "info", text: `Probing chip on ${activePortPath}…` };
    tab = "probe";
    try {
      await call("esp.probe", { ...targetSelector(), baud });
      notice = { tone: "ok", text: `Probe queued for ${activePortPath}; results update automatically below.` };
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function pickLocalFirmware() {
    notice = null;
    try {
      const picked = await call<{ path: string; name: string; size: number; kind: "bin" | "manifest" } | null>("esp.pick_firmware");
      if (picked) {
        pickedFile = picked;
        selectedProfile = "";
      }
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  async function runFlash(recover = false) {
    if (!activePortPath || busy) return;
    if (!activeFirmware) {
      notice = {
        tone: "warn",
        text: "Select a firmware profile or choose a local .bin / flash-manifest.json file first.",
      };
      return;
    }
    busy = recover ? "recover" : "flash";
    lastOpDismissed = "";
    notice = { tone: "info", text: `${recover ? "Erase & Recover" : "Flash"} starting on ${activePortPath}…` };
    try {
      if (activeFirmware.kind === "manifest") {
        await call(recover ? "esp.recover" : "esp.flash", {
          ...targetSelector(),
          manifest: activeFirmware.path,
        });
      } else {
        const parsedOffset = Number.parseInt(flashOffset.trim() || "0", 16);
        await call("esp.flash_bin", {
          ...targetSelector(),
          path: activeFirmware.path,
          chip: lastOp?.board?.chip?.toLowerCase() || telemetry?.chip || undefined,
          offset: Number.isFinite(parsedOffset) ? parsedOffset : 0,
          recover,
        });
      }
      notice = { tone: "ok", text: `${recover ? "Recovery" : "Flash"} job started for ${activeFirmware.name}.` };
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  function fmtKib(bytes?: number): string {
    if (bytes === undefined) return "—";
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
    return `${Math.round(bytes / 1024)} KiB`;
  }
</script>

<Page
  title={device ? nameOf(device) : matchedPort?.product ?? "ESP32 MCU"}
  crumb="Devices / ESP32 /"
  grid="grid-template-rows:auto minmax(0,1fr); grid-template-columns:minmax(0,1fr);"
>
  {#snippet chips()}
    {#if device}
      {@const st = stateOf(device)}
      <span class="chip {st.tone}"><span class="dot {st.dot}"></span>{st.word}</span>
    {/if}
    <span class="chip info">{telemetry?.chip ?? lastOp?.board?.chip ?? "ESP32 MCU"}</span>
    {#if telemetry?.fw}
      <span class="chip ok mono">{telemetry.fw}</span>
    {/if}
    {#if activePortPath}
      <span class="chip neu mono">{activePortPath}</span>
    {/if}
    {#if matchedPort}
      <span class="chip neu mono">{formatUsbId(matchedPort.vid, matchedPort.pid)}</span>
    {/if}
  {/snippet}

  {#snippet actions()}
    <button type="button" class="btn quiet" onclick={refreshAll}><Icon name="retry" />Refresh</button>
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
      <Icon name={watching ? "stop" : "terminal"} />{watching ? "Stop watching" : "Start watching"}
    </button>
  {/snippet}

  <section class="panel" data-panel="mcu-vitals">
    <div class="ph">
      <h2>MCU Telemetry &amp; Vitals</h2>
      {#if telemetry?.board}
        <span class="chip neu mono">{telemetry.board}</span>
      {/if}
      <span class="grow"></span>
      <span class="chip {watching ? 'ok' : 'neu'}">
        {#if watching}<span class="dot ok pulse"></span>Streaming {baud} baud{:else}Idle{/if}
      </span>
    </div>
    <div class="pb flush tiles mcu-tiles">
      <div class="tile">
        <div class="lbl">Frame Rate</div>
        <div class="val">{telemetry?.fps_latest !== undefined ? telemetry.fps_latest.toFixed(1) : "—"} <small>fps</small></div>
        <div class="foot">
          {[
            telemetry?.tags_latest !== undefined ? `Tags: ${telemetry.tags_latest}` : "",
            telemetry?.seq !== undefined ? `Tick #${telemetry.seq}` : telemetry?.samples ? `${telemetry.samples} samples` : "",
          ].filter(Boolean).join(" · ") || "Waiting for live [MCU] stream"}
        </div>
        {#if parsedLineTelemetry.fpsHistory.length > 1}
          <Spark values={parsedLineTelemetry.fpsHistory} series={1} />
        {/if}
      </div>
      <div class="tile">
        <div class="lbl">Latency AVG / P50</div>
        <div class="val">
          {telemetry?.avg_ms !== undefined ? telemetry.avg_ms.toFixed(2) : "—"}
          <small>/ {telemetry?.p50_ms !== undefined ? telemetry.p50_ms.toFixed(2) : "—"} ms</small>
        </div>
        <div class="foot">
          P90 {telemetry?.p90_ms !== undefined ? `${telemetry.p90_ms.toFixed(2)}` : "—"} · P99 {telemetry?.p99_ms !== undefined ? `${telemetry.p99_ms.toFixed(2)}` : "—"} · MAX {telemetry?.max_ms !== undefined ? `${telemetry.max_ms.toFixed(2)} ms` : "—"}
        </div>
        {#if parsedLineTelemetry.avgHistory.length > 1}
          <Spark values={parsedLineTelemetry.avgHistory} series={2} />
        {/if}
      </div>
      <div class="tile">
        <div class="lbl">Heap Free / Used</div>
        <div class="val mono" style="font-size:15px">
          {fmtKib(telemetry?.heap_free_bytes)}
          <small>/ {fmtKib(telemetry?.heap_used_bytes)}</small>
        </div>
        <div class="foot">
          {[
            telemetry?.temp_c !== undefined ? `${telemetry.temp_c.toFixed(1)} °C` : "",
            telemetry?.uptime ? `up ${telemetry.uptime}` : "",
          ].filter(Boolean).join(" · ") || activePortPath || "USB-Serial"}
        </div>
      </div>
      <div class="tile">
        <div class="lbl">Chip &amp; Port</div>
        <div class="val mono" style="font-size:14px">{detectedChip.split(" · ")[0]}</div>
        <div class="foot">{lastOp?.board?.flash_size ? `Flash ${lastOp.board.flash_size}` : activePortPath || "Click Probe to inspect"}</div>
      </div>
    </div>
    {#if needsRomRecovery}
      <div style="padding:0 12px 10px" data-rom-recovery>
        <div class="note warn" style="display:flex;align-items:center;gap:10px;flex-wrap:wrap">
          <div style="flex:1;min-width:220px">
            <b>ROM Bootloader Recovery Required:</b> Hold <b>BOOT</b> and tap <b>RESET</b> to enter ROM loader, then release <b>BOOT</b> and click Retry Probe.
          </div>
          <button type="button" class="btn sm pri" disabled={!activePortPath || !!busy} onclick={runProbe}>
            <Icon name="retry" />Retry Probe
          </button>
        </div>
      </div>
    {:else if isTinyUsbNcm && !telemetry}
      <div style="padding:0 12px 10px">
        <Notice
          tone="info"
          dismissible={false}
          text="USB-ROM / TinyUSB port (303a:4001): if probe fails or the port appears wedged, hold BOOT and tap RESET to enter ROM loader, then retry."
        />
      </div>
    {/if}
  </section>

  <section class="panel fill" data-panel="mcu-dock">
    <div class="tabbar">
      <button type="button" class:on={tab === "console"} onclick={() => (tab = "console")}><Icon name="terminal" />Serial Console</button>
      <button type="button" class:on={tab === "flash"} onclick={() => (tab = "flash")}><Icon name="bolt" />Flash &amp; Recover</button>
      <button type="button" class:on={tab === "probe"} onclick={() => (tab = "probe")}><Icon name="activity" />Probe &amp; Health</button>
    </div>

    {#if disabledReason && !busy}
      <Notice tone="warn" text={disabledReason} dismissible={false} style="margin:8px 12px 0" />
    {/if}
    {#if notice}
      <Notice tone={notice.tone} text={notice.text} style="margin:8px 12px 0" ondismiss={() => (notice = null)} />
    {/if}
    {#if lastOp?.error && lastOpDismissed !== lastOp.op}
      <Notice
        tone="err"
        text={`${lastOp.kind} failed: ${lastOp.error}${lastOp.needs_manual_boot ? " — Hold BOOT, tap RESET, release BOOT, and retry." : ""}`}
        style="margin:8px 12px 0"
        ondismiss={() => (lastOpDismissed = lastOp.op)}
      />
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
            {#if lines.length > 0}
              <span class="chip neu mono">{lines.length} lines</span>
            {/if}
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
                {#if watch?.error}
                  Watch error: {watch.error}
                {:else if watching}
                  Listening on {activePortPath} ({baud} baud) — waiting for serial output…
                  {#if isTinyUsbNcm}
                    This TinyUSB CDC-NCM port (303a:4001) only prints on explicit firmware log output; use its USB-JTAG/Serial port for continuous [MCU] telemetry, or hold BOOT + tap RESET before probing.
                  {/if}
                {:else}
                  Press "Start watching" to read non-resetting serial logs and live [MCU] FPS/latency/heap/temp telemetry.
                {/if}
              </div>
            {/each}
          </div>
        </div>
      {:else if tab === "flash"}
        <div class="pane flash-pane">
          <div class="flash-explainer">
            <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
              <b>Target: {nameOf(device ?? { id, name: activePortPath } as any)}</b>
              <span class="chip info mono">{detectedChip}</span>
              {#if activePortPath}<span class="chip neu mono">{activePortPath}</span>{/if}
              {#if matchedPort}<span class="chip neu mono">{formatUsbId(matchedPort.vid, matchedPort.pid)}</span>{/if}
              {#if activeFirmware}
                <span class="chip ok mono">Firmware: {activeFirmware.name} ({size(activeFirmware.size)})</span>
              {/if}
            </div>
            <p class="muted">
              Choose a local firmware release profile or pick any compiled <code>.bin</code> image (or verified <code>gaia.flash-manifest.json</code>).
              Atlas automatically pauses serial watching while writing and resumes afterward. Use <b>Erase &amp; Recover</b> only if the flash partition table is corrupted.
            </p>
          </div>

          <div class="flash-grid">
            <!-- Option A: Firmware Profile Picker -->
            <div class="flash-card">
              <div class="fc-head">
                <b>Firmware Release Profiles</b>
                <span class="chip neu">{profiles.length} found</span>
              </div>
              {#if profiles.length > 0}
                <select
                  class="sel"
                  style="width:100%"
                  value={selectedProfile}
                  onchange={(e) => {
                    selectedProfile = e.currentTarget.value;
                    pickedFile = null;
                  }}
                >
                  <option value="">— Select a profile —</option>
                  {#each profiles as prof (prof.path)}
                    <option value={prof.path}>
                      {prof.name} ({prof.chip ?? prof.kind} · {size(prof.size)})
                    </option>
                  {/each}
                </select>
              {:else}
                <div class="faint" style="font-size:11px">
                  No profiles in <code>~/.local/share/atlas/mcu-firmware</code> yet. Drop <code>.bin</code> or manifest files there, or upload a local binary on the right.
                </div>
              {/if}
            </div>

            <!-- Option B: Local Binary Picker -->
            <div class="flash-card">
              <div class="fc-head">
                <b>Upload Local Binary (.bin / manifest)</b>
                <button type="button" class="btn sm" onclick={pickLocalFirmware}>
                  <Icon name="upload" />Choose File…
                </button>
              </div>
              {#if pickedFile}
                <div class="picked-row mono">
                  <span class="ell"><b>{pickedFile.name}</b></span>
                  <span class="chip neu">{pickedFile.kind} · {size(pickedFile.size)}</span>
                </div>
              {:else}
                <div class="faint" style="font-size:11px">
                  Pick any merged <code>.bin</code> firmware image or verified <code>gaia.flash-manifest.json</code> from this computer.
                </div>
              {/if}
            </div>
          </div>

          <div class="flash-opts">
            <div class="opt-field">
              <span class="faint">Target chip (locked to board)</span>
              <span class="chip info mono" style="height:26px;padding:0 10px" data-locked-chip>
                <Icon name="lock" />{detectedChip}
              </span>
            </div>
            <span class="sp"></span>
            <button
              type="button"
              class="btn pri"
              disabled={!activePortPath || !activeFirmware || !!busy}
              onclick={() => runFlash(false)}
            >
              <Icon name="bolt" />{busy === "flash" ? "Flashing…" : "Flash Firmware"}
            </button>
            <button
              type="button"
              class="btn danger"
              disabled={!activePortPath || !activeFirmware || !!busy}
              onclick={() => runFlash(true)}
            >
              {busy === "recover" ? "Recovering…" : "Erase & Recover"}
            </button>
          </div>

          <details class="adv-box">
            <summary class="faint" style="cursor:pointer;font-size:11px">Advanced Flash Options (Flash Offset)</summary>
            <div class="flash-opts" style="margin-top:8px">
              <label class="opt-field">
                <span class="faint">Flash offset (hex, default 0x0 for merged .bin)</span>
                <input class="inp mono" style="width:120px" bind:value={flashOffset} placeholder="0x0" />
              </label>
            </div>
          </details>

          <!-- 5-Stage Flash Progress Strip -->
          <div class="stage-strip" data-flash-stages>
            {#each STAGES as stage, idx (stage)}
              {@const done = flashStageIdx > idx}
              {@const active = flashStageIdx === idx && lastOp?.status !== "failed"}
              <div class="stage-step" class:done class:active>
                <span class="stage-num">{done ? "✓" : idx + 1}</span>
                <span>{stage}</span>
              </div>
            {/each}
          </div>

          {#if lastOp && (lastOp.kind === "flash" || lastOp.kind === "recover")}
            <div class="note {lastOp.status === 'done' || lastOp.status === 'succeeded' ? 'ok' : lastOp.status === 'failed' ? 'err' : 'info'}">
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
          {#if isTinyUsbNcm}
            <div class="note info">
              <b>TinyUSB CDC-NCM port ({activePortPath}, 303a:4001):</b> This USB interface does not auto-reset into ROM download mode. Hold <b>BOOT</b>, tap <b>RESET</b>, release <b>BOOT</b>, then click <b>Probe now</b> — or switch to the board's USB-JTAG/Serial port (`303a:1001`).
            </div>
          {/if}
          {#if lastOp?.board}
            <div class="probe-grid mono">
              <div><span class="faint">Chip</span><b>{lastOp.board.chip}</b></div>
              <div><span class="faint">Revision</span><span>{lastOp.board.revision ?? "—"}</span></div>
              <div><span class="faint">Flash size</span><span>{lastOp.board.flash_size ?? "—"}</span></div>
              <div><span class="faint">Crystal</span><span>{lastOp.board.crystal_freq ?? lastOp.board.crystal_frequency ?? "—"}</span></div>
              <div><span class="faint">MAC</span><span>{lastOp.board.mac ?? "—"}</span></div>
              <div><span class="faint">Features</span><span>{lastOp.board.features ?? "—"}</span></div>
            </div>
          {:else if lastOp?.kind === "probe" && lastOp.status !== "failed"}
            <div class="note info"><span class="dot spin"></span>Probing chip on {activePortPath}…</div>
          {:else}
            <div class="empty-box" style="margin:0">
              <div>Click <b>Probe</b> to inspect chip revision, flash size, crystal frequency, and MAC address.</div>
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
  .flash-pane {
    display: flex;
    flex-direction: column;
    padding: 12px;
    gap: 12px;
    overflow-y: auto;
  }
  .flash-explainer {
    padding: 10px 12px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 12px;
  }
  .flash-explainer p {
    margin: 4px 0 0;
    font-size: 11.5px;
    line-height: 1.45;
  }
  .flash-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: 10px;
  }
  .flash-card {
    padding: 10px 12px;
    border-radius: 6px;
    border: 1px solid var(--glass-border);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .fc-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
  }
  .picked-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
    padding: 6px 8px;
    border-radius: 4px;
    background: var(--glass);
    border: 1px solid var(--hairline);
  }
  .flash-opts {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    flex-wrap: wrap;
  }
  .opt-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 10.5px;
  }
  .stage-strip {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 6px;
  }
  .stage-step {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11px;
    color: var(--fg-muted);
  }
  .stage-step.active {
    border-color: var(--accent);
    background: var(--accent-tint);
    color: var(--accent-text);
    font-weight: 600;
  }
  .stage-step.done {
    border-color: var(--ok-border, var(--hairline));
    color: var(--fg);
  }
  .stage-num {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-size: 10px;
    background: var(--glass);
    border: 1px solid var(--hairline);
  }
  .probe-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 6px;
    font-size: 11px;
  }
  .probe-grid > div {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    padding: 7px 10px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--inset);
  }
</style>
