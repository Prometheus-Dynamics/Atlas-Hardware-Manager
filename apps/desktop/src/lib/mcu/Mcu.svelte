<script lang="ts">
  // Unified ESP32 / USB-Serial MCU screen (matching Raze Board tabbed workspace layout):
  // - Overview · Pipelines · Cameras · Hardware · Console · Firmware
  // - Live `esp.watch.start` / `esp.probe` / `esp.command` with single unambiguous selector
  // - Live 1 Hz `[MCU]` telemetry vitals: FPS, AVG/P50/P90/P99/MAX latency (2-decimal ms, strictly NO `min`!),
  //   tags, heap used/free, die temp, uptime
  // - Live `[CFG]` CV pipeline control, `[FRAME]` camera/virtual camera viewer + safe `camera.snapshot.save`
  // - Interactive serial console with auto-scroll & command input bar
  // - Flash & Recover (profiles + local `.bin`/manifest + locked chip + 5-stage progress) + Probe & Health
  import { onMount, untrack } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon, { type IconName } from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import Spark from "../ui/Spark.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import { breadcrumb, inventory, topic } from "../stores/app.svelte";
  import { isUsbSerialMcu, nameOf, stateOf } from "../devices/state";
  import { size } from "../ui/format";
  import {
    espDeviceIdForPort,
    formatUsbId,
    type EspCommandResult,
    type EspDeviceView,
    type EspFirmwareProfile,
    type EspHealthReport,
    type EspParsedConfig,
    type EspParsedFrame,
    type EspPort,
    type EspWatchSnapshot,
  } from "./types";

  let { id = "" }: { id?: string } = $props();

  type McuTab = "overview" | "pipelines" | "cameras" | "hardware" | "console" | "firmware";
  const TABS: { id: McuTab; label: string; icon: IconName }[] = [
    { id: "overview", label: "Overview", icon: "chip" },
    { id: "pipelines", label: "Pipelines", icon: "bolt" },
    { id: "cameras", label: "Cameras", icon: "camera" },
    { id: "hardware", label: "Hardware", icon: "activity" },
    { id: "console", label: "Console", icon: "terminal" },
    { id: "firmware", label: "Firmware", icon: "drive" },
  ];

  let tab = $state<McuTab>("overview");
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

  // Interactive CV pipeline controls synced from Lab `full-v2` `[CFG]` JSON / key=value lines.
  let cfgMode = $state("tag");
  let cfgTagFamily = $state("16h5");
  let cfgThreshold = $state(128);
  let cfgDecimate = $state(2);
  let cfgFpsCap = $state(0);
  let cfgLedRgb = $state("0,180,220");
  let lastSyncedCfgSeq = -1;

  // Camera stream, `fmt=r8` canvas decoder, and snapshot state.
  let streamActive = $state(false);
  let streamFpsTarget = $state(4);
  let r8CanvasEl = $state<HTMLCanvasElement | null>(null);
  let savingSnapshot = $state(false);
  let cameraNote = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  // Console auto-scroll, view clear, and command input bar.
  let autoScroll = $state(true);
  let clearedLineSeq = $state(0);
  let cmdInput = $state("");
  let sendingCmd = $state(false);
  let termEl = $state<HTMLDivElement | null>(null);
  type CmdEcho = { id: number; at: string; command: string; ok: boolean; response: string };
  let cmdHistory = $state<CmdEcho[]>([]);
  let cmdSeq = 0;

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
  const visibleLines = $derived(clearedLineSeq > 0 ? lines.filter((l) => l.seq > clearedLineSeq) : lines);
  const isTinyUsbNcm = $derived(matchedPort?.vid === 0x303a && matchedPort?.pid === 0x4001);

  // Parse EVERY live 1 Hz telemetry line robustly (case-insensitive, supports both `us` -> ms and `ms`,
  // `fps=92.4` and `92.4FPS`, `heap_used=123KB`/`KiB`/bytes, strictly NO `min` latency!).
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
      led?: string;
      imu?: Record<string, string>;
    };
    const fpsHistory: number[] = [];
    const avgHistory: number[] = [];
    const heapPctHistory: number[] = [];
    const tempHistory: number[] = [];
    let latest: ParsedTick | null = null;
    const imuReadings: Record<string, string> = {};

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
      const led = getToken("led");

      for (const sensorKey of ["imu", "roll", "pitch", "yaw", "accel", "gyro", "sensor", "vbus", "vbat"]) {
        const v = getToken(sensorKey);
        if (v !== undefined) imuReadings[sensorKey] = v;
      }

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
        temp !== undefined ||
        led !== undefined;
      if (!hasAny) continue;

      if (fps !== undefined) fpsHistory.push(fps);
      if (avg !== undefined) avgHistory.push(avg);
      if (temp !== undefined) tempHistory.push(temp);
      if (heapUsed !== undefined && heapFree !== undefined && heapUsed + heapFree > 0) {
        heapPctHistory.push((heapUsed / (heapUsed + heapFree)) * 100);
      }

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
        led: led ?? prev?.led,
        imu: Object.keys(imuReadings).length > 0 ? { ...imuReadings } : prev?.imu,
      };
    }
    return {
      latest,
      fpsHistory: fpsHistory.slice(-60),
      avgHistory: avgHistory.slice(-60),
      heapPctHistory: heapPctHistory.slice(-60),
      tempHistory: tempHistory.slice(-60),
      imuReadings,
    };
  });

  // Parse `[CFG] {...}` JSON objects (Lab `full-v2`) AND `key=value` lines + `watch.cfg` snapshot.
  const parsedConfig = $derived.by((): EspParsedConfig => {
    const raw: Record<string, string> = { ...(watch?.cfg ?? {}) };
    let seq: number | undefined;
    for (const ln of lines) {
      const idx = ln.line.toUpperCase().indexOf("[CFG]");
      if (idx < 0) continue;
      seq = ln.seq;
      const body = ln.line.slice(idx + 5).trim();
      if (body.startsWith("{")) {
        try {
          const obj = JSON.parse(body) as Record<string, unknown>;
          for (const [k, v] of Object.entries(obj)) {
            if (v === null || v === undefined) continue;
            if (Array.isArray(v)) {
              raw[k.toLowerCase()] = v.map((x) => String(x)).join(",");
            } else {
              raw[k.toLowerCase()] = String(v);
            }
          }
          continue;
        } catch {
          // Fall through to key=value parsing
        }
      }
      const kvRe = /\b([a-zA-Z0-9_.-]+)=([^\s,;|]+)/g;
      let m: RegExpExecArray | null;
      while ((m = kvRe.exec(body)) !== null) {
        raw[m[1]!.toLowerCase()] = m[2]!;
      }
    }
    const num = (v?: string) => (v !== undefined && Number.isFinite(Number(v)) ? Number(v) : undefined);
    const streamRaw = raw["stream"];
    return {
      board: raw["board"],
      camera: raw["camera"],
      mode: raw["mode"] ?? raw["cv_mode"] ?? raw["pipeline"],
      tag_family: raw["family"] ?? raw["tag_family"],
      threshold: num(raw["threshold"] ?? raw["thresh"]),
      decimate: num(raw["decimate"] ?? raw["quad_decimate"]),
      fps_cap: num(raw["fps_cap"]),
      blur: num(raw["blur"] ?? raw["sigma"]),
      led: raw["led"],
      stream: streamRaw !== undefined ? /^(1|true|on)$/i.test(streamRaw) : undefined,
      seq,
      raw,
    };
  });

  // Sync local Pipelines form controls whenever a newer `[CFG]` line arrives from the MCU.
  $effect(() => {
    const cfg = parsedConfig;
    if (cfg.seq !== undefined && cfg.seq !== lastSyncedCfgSeq) {
      lastSyncedCfgSeq = cfg.seq;
      if (cfg.mode) cfgMode = cfg.mode;
      if (cfg.tag_family) cfgTagFamily = cfg.tag_family;
      if (cfg.threshold !== undefined) cfgThreshold = Math.round(cfg.threshold);
      if (cfg.decimate !== undefined) cfgDecimate = Math.max(1, Math.min(4, Math.round(cfg.decimate)));
      if (cfg.fps_cap !== undefined) cfgFpsCap = Math.max(0, Math.min(120, Math.round(cfg.fps_cap)));
      if (cfg.led) cfgLedRgb = cfg.led;
      if (cfg.stream !== undefined) streamActive = cfg.stream;
    }
  });

  // Parse `[FRAME] ...` lines (both Lab `full-v2` `w=80 h=60 fmt=r8 b64=...` AND base64 JPEG payloads).
  const parsedCamera = $derived.by(() => {
    let latest: EspParsedFrame | null = null;
    let frameCount = 0;
    for (const ln of lines) {
      if (!/\[FRAME\]/i.test(ln.line)) continue;
      frameCount += 1;
      const text = ln.line;
      const getToken = (key: string) => {
        const m = new RegExp(`\\b${key}=([^\\s,;|]+)`, "i").exec(text);
        return m ? m[1] : undefined;
      };
      const num = (v?: string) => (v !== undefined && Number.isFinite(Number(v)) ? Number(v) : undefined);
      const fmt = (getToken("fmt") ?? getToken("format") ?? "").toLowerCase();
      const rawData = getToken("b64") ?? getToken("data") ?? getToken("jpeg") ?? getToken("img");
      const width = num(getToken("w") ?? getToken("width"));
      const height = num(getToken("h") ?? getToken("height"));
      let dataUrl: string | undefined;
      let r8B64: string | undefined;
      if (rawData && rawData.length >= 16) {
        if (fmt === "r8" || fmt === "gray" || fmt === "gray8" || fmt === "y8") {
          r8B64 = rawData;
        } else {
          dataUrl = rawData.startsWith("data:") ? rawData : `data:image/jpeg;base64,${rawData}`;
        }
      }
      const prevFrame = latest as EspParsedFrame | null;
      latest = {
        seq: ln.seq,
        ts_ms: ln.ts_ms,
        width: width ?? prevFrame?.width,
        height: height ?? prevFrame?.height,
        tags: num(getToken("tags")),
        fps: num(getToken("fps")),
        format: fmt ? fmt.toUpperCase() : dataUrl ? "JPEG" : undefined,
        bytes: num(getToken("bytes") ?? getToken("size")),
        dataUrl: r8B64 ? undefined : (dataUrl ?? prevFrame?.dataUrl),
        r8B64: r8B64 ?? (dataUrl ? undefined : prevFrame?.r8B64),
        rawLine: text,
      };
    }
    return { latest, frameCount };
  });

  // Paint `fmt=r8` 8-bit grayscale frames cleanly onto `<canvas>` whenever a new `[FRAME]` arrives!
  $effect(() => {
    const frame = parsedCamera.latest;
    const canvas = r8CanvasEl;
    if (!canvas || !frame?.r8B64 || !frame.width || !frame.height) return;
    const w = Math.max(1, Math.round(frame.width));
    const h = Math.max(1, Math.round(frame.height));
    try {
      const bin = atob(frame.r8B64);
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      const img = ctx.createImageData(w, h);
      const rgba = img.data;
      const count = Math.min(w * h, bin.length);
      for (let i = 0; i < count; i++) {
        const v = bin.charCodeAt(i);
        const o = i * 4;
        rgba[o] = v;
        rgba[o + 1] = v;
        rgba[o + 2] = v;
        rgba[o + 3] = 255;
      }
      ctx.putImageData(img, 0, 0);
    } catch {
      // Ignore partial/malformed base64 line
    }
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
      led: p?.led ?? parsedConfig.led,
    };
  });

  const heapTotalBytes = $derived(
    telemetry?.heap_used_bytes !== undefined && telemetry?.heap_free_bytes !== undefined
      ? telemetry.heap_used_bytes + telemetry.heap_free_bytes
      : undefined,
  );
  const heapUsedPct = $derived(
    heapTotalBytes && heapTotalBytes > 0 && telemetry?.heap_used_bytes !== undefined
      ? Math.min(100, Math.max(0, (telemetry.heap_used_bytes / heapTotalBytes) * 100))
      : null,
  );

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
        // Ignore storage errors.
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
    tab = "overview";
    clearedLineSeq = 0;
    lastSyncedCfgSeq = -1;
    streamActive = false;
    cameraNote = null;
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

  // Auto-scroll console terminal when new serial lines arrive.
  $effect(() => {
    const count = visibleLines.length;
    const onConsole = tab === "console";
    const follow = autoScroll;
    if (onConsole && follow && count > 0 && termEl) {
      queueMicrotask(() => {
        if (termEl) termEl.scrollTop = termEl.scrollHeight;
      });
    }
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

  async function sendEspCommand(command: string, label?: string): Promise<boolean> {
    const trimmed = command.trim();
    if (!trimmed || !activePortPath || sendingCmd) return false;
    sendingCmd = true;
    const at = new Date().toLocaleTimeString([], { hour12: false });
    breadcrumb(`esp.command ${espDeviceKey || activePortPath}: ${trimmed}`);
    try {
      const res = await call<EspCommandResult | string | null>("esp.command", {
        ...targetSelector(),
        command: trimmed,
      });
      const reply =
        typeof res === "string"
          ? res
          : res?.output || res?.response || res?.echo || (res?.lines?.length ? res.lines.join(" | ") : "Sent");
      cmdHistory = [{ id: ++cmdSeq, at, command: trimmed, ok: true, response: reply }, ...cmdHistory.slice(0, 19)];
      notice = { tone: "ok", text: `${label ?? trimmed}: ${reply}` };
      return true;
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      cmdHistory = [{ id: ++cmdSeq, at, command: trimmed, ok: false, response: msg }, ...cmdHistory.slice(0, 19)];
      notice = { tone: "err", text: `${label ?? trimmed} failed: ${msg}` };
      return false;
    } finally {
      sendingCmd = false;
    }
  }

  async function applyAllPipelineSettings() {
    if (!activePortPath || sendingCmd) return;
    const commands = [
      `SET family=${cfgTagFamily}`,
      `SET mode=${cfgMode}`,
      `SET threshold=${Math.round(cfgThreshold)}`,
      `SET decimate=${Math.max(1, Math.min(4, Math.round(cfgDecimate)))}`,
      `SET fps_cap=${Math.max(0, Math.min(120, Math.round(cfgFpsCap)))}`,
    ];
    for (const cmd of commands) {
      const ok = await sendEspCommand(cmd);
      if (!ok) return;
    }
    notice = {
      tone: "ok",
      text: `Applied CV pipeline (${cfgMode}, ${cfgTagFamily}, thr=${Math.round(cfgThreshold)}, dec=${Math.round(cfgDecimate)}, cap=${Math.round(cfgFpsCap)}).`,
    };
  }

  async function toggleCameraStream() {
    const next = !streamActive;
    const cmd = next ? `STREAM ON ${streamFpsTarget}` : "STREAM OFF";
    const ok = await sendEspCommand(cmd, next ? `Start Stream (${streamFpsTarget} fps)` : "Stop Stream");
    if (ok) streamActive = next;
  }

  async function saveCameraSnapshot() {
    const frame = parsedCamera.latest;
    const dataUrl = frame?.r8B64 && r8CanvasEl ? r8CanvasEl.toDataURL("image/png") : frame?.dataUrl;
    if (!dataUrl || savingSnapshot) return;
    savingSnapshot = true;
    cameraNote = null;
    const ext = dataUrl.startsWith("data:image/png") ? "png" : "jpg";
    const filename = `atlas-mcu-${(espDeviceKey || "esp32").replace(/[^a-z0-9-_]+/gi, "_")}-${Date.now()}.${ext}`;
    try {
      if (!IS_WEB_MODE) {
        const res = await call<{ path: string; display_path?: string; bytes: number }>("camera.snapshot.save", {
          filename,
          data_base64: dataUrl,
        });
        cameraNote = {
          tone: "ok",
          text: `Saved snapshot to ${res.display_path || res.path} (${(res.bytes / 1024).toFixed(1)} KB)`,
        };
      } else {
        const resp = await fetch(dataUrl);
        const blob = await resp.blob();
        const blobUrl = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = blobUrl;
        a.download = filename;
        document.body.appendChild(a);
        a.click();
        a.remove();
        setTimeout(() => URL.revokeObjectURL(blobUrl), 4000);
        cameraNote = { tone: "ok", text: `Downloaded snapshot ${filename}` };
      }
    } catch (e) {
      cameraNote = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      savingSnapshot = false;
    }
  }

  async function submitConsoleCommand() {
    const cmd = cmdInput.trim();
    if (!cmd) return;
    cmdInput = "";
    await sendEspCommand(cmd);
  }

  async function runProbe() {
    if (!activePortPath || busy) return;
    busy = "probe";
    lastOpDismissed = "";
    notice = { tone: "info", text: `Probing chip on ${activePortPath}…` };
    tab = "firmware";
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

  function fmtMs(ms?: number): string {
    if (ms === undefined || !Number.isFinite(ms)) return "—";
    return ms.toFixed(2);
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

  <!-- Unified Raze-style Workspace Tab Bar -->
  <nav class="ws-bar tabbar" aria-label="MCU workspaces" data-workspace-bar>
    {#each TABS as t (t.id)}
      <button
        type="button"
        class="ws-tab"
        class:on={tab === t.id}
        data-mcu-tab={t.id}
        onclick={() => (tab = t.id)}
      >
        <Icon name={t.icon} />
        <span>{t.label}</span>
        {#if t.id === "console" && watching}
          <span class="dot ok pulse"></span>
        {/if}
      </button>
    {/each}
  </nav>

  <!-- Full-Height Workspace Container -->
  <div class="mcu-workspace">
    {#if disabledReason && !busy}
      <Notice tone="warn" text={disabledReason} dismissible={false} />
    {/if}
    {#if notice}
      <Notice tone={notice.tone} text={notice.text} ondismiss={() => (notice = null)} />
    {/if}
    {#if lastOp?.error && lastOpDismissed !== lastOp.op}
      <Notice
        tone="err"
        text={`${lastOp.kind} failed: ${lastOp.error}${lastOp.needs_manual_boot ? " — Hold BOOT, tap RESET, release BOOT, and retry." : ""}`}
        ondismiss={() => (lastOpDismissed = lastOp.op)}
      />
    {/if}

    {#if tab === "overview"}
      <!-- Overview Tab: Live 1 Hz Vitals + Active Pipeline Summary + Recent Serial Stream -->
      <div class="mcu-scroll">
        <section class="panel mcu-block" data-panel="mcu-vitals">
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
                {fmtMs(telemetry?.avg_ms)}
                <small>/ {fmtMs(telemetry?.p50_ms)} ms</small>
              </div>
              <div class="foot">
                P90 {fmtMs(telemetry?.p90_ms)} · P99 {fmtMs(telemetry?.p99_ms)} · MAX {telemetry?.max_ms !== undefined ? `${fmtMs(telemetry.max_ms)} ms` : "—"}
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
              <div class="foot">
                {[
                  lastOp?.board?.flash_size ? `Flash ${lastOp.board.flash_size}` : activePortPath || "Click Probe",
                  telemetry?.seq !== undefined ? `Tick #${telemetry.seq}` : "",
                ].filter(Boolean).join(" · ")}
              </div>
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

        <!-- Executive Summary Grid: Active Pipeline Config + Recent Serial Lines -->
        <div class="mcu-two-col">
          <section class="panel">
            <div class="ph">
              <h2>Active Pipeline &amp; Config</h2>
              <span class="chip {parsedConfig.seq !== undefined ? 'ok' : 'neu'} mono">
                {parsedConfig.seq !== undefined ? `[CFG] #${parsedConfig.seq}` : "Defaults"}
              </span>
              <span class="grow"></span>
              <button
                type="button"
                class="btn sm quiet"
                disabled={!activePortPath || sendingCmd}
                onclick={() => sendEspCommand("GET CFG", "Sync Config")}
              >
                <Icon name="retry" />Sync Config
              </button>
              <button type="button" class="btn sm quiet" onclick={() => (tab = "pipelines")}>Configure</button>
            </div>
            <div class="pb" style="display:flex;flex-direction:column;gap:7px">
              <div class="kv-grid mono">
                <div><span class="faint">CV Mode</span><b>{parsedConfig.mode ?? cfgMode}</b></div>
                <div><span class="faint">Tag Family</span><b>{parsedConfig.tag_family ?? cfgTagFamily}</b></div>
                <div><span class="faint">Threshold</span><b>{parsedConfig.threshold ?? cfgThreshold}</b></div>
                <div><span class="faint">Decimate</span><b>{Math.round(parsedConfig.decimate ?? cfgDecimate)}</b></div>
                <div><span class="faint">FPS Cap</span><b>{(parsedConfig.fps_cap ?? cfgFpsCap) === 0 ? "Uncapped" : `${parsedConfig.fps_cap ?? cfgFpsCap} fps`}</b></div>
                <div><span class="faint">Camera / LED</span><b>{[parsedConfig.camera, telemetry?.led ? `RGB(${telemetry.led})` : ""].filter(Boolean).join(" · ") || "—"}</b></div>
              </div>
              <div style="display:flex;gap:6px;flex-wrap:wrap;margin-top:2px">
                <button type="button" class="btn sm" onclick={() => (tab = "cameras")}>
                  <Icon name="camera" />Open Camera View
                </button>
                <button type="button" class="btn sm quiet" onclick={() => (tab = "hardware")}>
                  <Icon name="activity" />Hardware Details
                </button>
                <button type="button" class="btn sm quiet" onclick={() => (tab = "firmware")}>
                  <Icon name="bolt" />Flash Firmware
                </button>
              </div>
            </div>
          </section>

          <section class="panel">
            <div class="ph">
              <h2>Recent Serial Stream</h2>
              <span class="chip neu mono">{lines.length} lines</span>
              <span class="grow"></span>
              <button type="button" class="btn sm quiet" onclick={() => (tab = "console")}>
                <Icon name="terminal" />Full Console
              </button>
            </div>
            <div class="term" style="max-height:190px">
              {#each lines.slice(-12) as ln, idx (`ov:${ln.seq}:${idx}`)}
                <div>{ln.line}</div>
              {:else}
                <div class="faint">
                  {watching ? `Listening on ${activePortPath} (${baud} baud)…` : 'Click "Start watching" to stream live [MCU] telemetry.'}
                </div>
              {/each}
            </div>
          </section>
        </div>
      </div>
    {:else if tab === "pipelines"}
      <!-- Pipelines Tab: Live CV Pipeline Controls via `esp.command` -->
      <div class="mcu-scroll" data-panel="mcu-pipelines">
        <section class="panel mcu-block">
          <div class="ph">
            <h2>MCU CV Pipeline Controls</h2>
            <span class="chip {parsedConfig.seq !== undefined ? 'ok' : 'neu'} mono">
              {parsedConfig.seq !== undefined ? `Synced [CFG] #${parsedConfig.seq}` : "Not synced yet"}
            </span>
            <span class="grow"></span>
            <button
              type="button"
              class="btn sm quiet"
              disabled={!activePortPath || sendingCmd}
              onclick={() => sendEspCommand("GET CFG", "Sync Config")}
            >
              <Icon name="retry" />Sync Config (GET CFG)
            </button>
            <button
              type="button"
              class="btn sm pri"
              disabled={!activePortPath || sendingCmd}
              onclick={applyAllPipelineSettings}
            >
              <Icon name="check" />{sendingCmd ? "Sending…" : "Apply All"}
            </button>
          </div>
          <div class="pb pipe-grid">
            <div class="mcu-card">
              <div class="mcu-card-head">
                <Icon name="sliders" /><b>Detection Mode &amp; Tag Family</b>
              </div>
              <div class="mcu-card-body">
                <div class="ctrl-row">
                  <label class="ctrl-lbl" for="mcu-cv-mode">
                    <span class="faint">CV Mode</span>
                    <select id="mcu-cv-mode" class="sel" bind:value={cfgMode}>
                      <option value="tag">tag (AprilTag)</option>
                      <option value="sobel">sobel (Edges)</option>
                      <option value="otsu">otsu (Threshold)</option>
                      <option value="ccl">ccl (Components)</option>
                      <option value="fast">fast (FAST-9 Corners)</option>
                    </select>
                  </label>
                  <button
                    type="button"
                    class="btn sm"
                    disabled={!activePortPath || sendingCmd}
                    onclick={() => sendEspCommand(`SET mode=${cfgMode}`, "Set Mode")}
                  >Set</button>
                </div>

                <div class="ctrl-row">
                  <label class="ctrl-lbl" for="mcu-tag-family">
                    <span class="faint">Tag Family</span>
                    <select id="mcu-tag-family" class="sel" bind:value={cfgTagFamily}>
                      <option value="16h5">16h5</option>
                      <option value="25h9">25h9</option>
                      <option value="36h11">36h11</option>
                      <option value="aruco4x4">aruco4x4</option>
                    </select>
                  </label>
                  <button
                    type="button"
                    class="btn sm"
                    disabled={!activePortPath || sendingCmd}
                    onclick={() => sendEspCommand(`SET family=${cfgTagFamily}`, "Set Family")}
                  >Set</button>
                </div>
              </div>
            </div>

            <div class="mcu-card">
              <div class="mcu-card-head">
                <Icon name="gear" /><b>Detector Tuning</b>
              </div>
              <div class="mcu-card-body">
                <div class="ctrl-row">
                  <div class="ctrl-lbl">
                    <div class="slider-top">
                      <span class="faint">Detection Threshold</span>
                      <b class="mono">{Math.round(cfgThreshold)}</b>
                    </div>
                    <input type="range" min="0" max="255" step="1" bind:value={cfgThreshold} />
                  </div>
                  <button
                    type="button"
                    class="btn sm"
                    disabled={!activePortPath || sendingCmd}
                    onclick={() => sendEspCommand(`SET threshold=${Math.round(cfgThreshold)}`, "Set Threshold")}
                  >Set</button>
                </div>

                <div class="ctrl-row">
                  <div class="ctrl-lbl">
                    <div class="slider-top">
                      <span class="faint">Quad Decimate</span>
                      <b class="mono">{Math.round(cfgDecimate)}×</b>
                    </div>
                    <input type="range" min="1" max="4" step="1" bind:value={cfgDecimate} />
                  </div>
                  <button
                    type="button"
                    class="btn sm"
                    disabled={!activePortPath || sendingCmd}
                    onclick={() => sendEspCommand(`SET decimate=${Math.round(cfgDecimate)}`, "Set Decimate")}
                  >Set</button>
                </div>

                <div class="ctrl-row">
                  <div class="ctrl-lbl">
                    <div class="slider-top">
                      <span class="faint">FPS Cap (0 = Uncapped)</span>
                      <b class="mono">{Math.round(cfgFpsCap) === 0 ? "Uncapped" : `${Math.round(cfgFpsCap)} fps`}</b>
                    </div>
                    <input type="range" min="0" max="120" step="5" bind:value={cfgFpsCap} />
                  </div>
                  <button
                    type="button"
                    class="btn sm"
                    disabled={!activePortPath || sendingCmd}
                    onclick={() => sendEspCommand(`SET fps_cap=${Math.round(cfgFpsCap)}`, "Set FPS Cap")}
                  >Set</button>
                </div>
              </div>
            </div>
          </div>
        </section>

        <!-- Live [CFG] Echo & Command History -->
        <div class="mcu-two-col">
          <section class="panel">
            <div class="ph">
              <h2>Reported MCU [CFG] Keys</h2>
              <span class="chip neu mono">{Object.keys(parsedConfig.raw).length} keys</span>
            </div>
            <div class="pb" style="display:flex;flex-direction:column;gap:5px">
              {#each Object.entries(parsedConfig.raw) as [k, v], idx (`cfg:${k}:${idx}`)}
                <div class="kv-row mono">
                  <span class="faint">{k}</span>
                  <b>{v}</b>
                </div>
              {:else}
                <div class="faint" style="font-size:11px">
                  No <code>[CFG]</code> line received yet. Click <b>Sync Config (GET CFG)</b> to query the running firmware.
                </div>
              {/each}
            </div>
          </section>

          <section class="panel">
            <div class="ph">
              <h2>Recent Command Echo</h2>
              <span class="chip neu mono">{cmdHistory.length}</span>
            </div>
            <div class="pb" style="display:flex;flex-direction:column;gap:5px">
              {#each cmdHistory.slice(0, 8) as rec (rec.id)}
                <div class="kv-row mono">
                  <span style="display:inline-flex;align-items:center;gap:6px;min-width:0">
                    <span class="dot {rec.ok ? 'ok' : 'err'}"></span>
                    <b class="ell">{rec.command}</b>
                  </span>
                  <span class="faint ell">{rec.response}</span>
                </div>
              {:else}
                <div class="faint" style="font-size:11px">Commands sent via <code>esp.command</code> appear here with their echo.</div>
              {/each}
            </div>
          </section>
        </div>
      </div>
    {:else if tab === "cameras"}
      <!-- Cameras Tab: Live OV5647 / Virtual ESP32 Camera Viewer + Safe Snapshot -->
      <section class="panel fill" style="min-height:0" data-panel="mcu-cameras">
        <div class="ph">
          <h2>MCU Camera &amp; Frame Preview</h2>
          <span class="chip {streamActive ? 'ok' : 'neu'}">
            {#if streamActive}<span class="dot ok pulse"></span>Streaming{:else}Standby{/if}
          </span>
          {#if parsedCamera.frameCount > 0}
            <span class="chip info mono">{parsedCamera.frameCount} {parsedCamera.frameCount === 1 ? "frame" : "frames"}</span>
          {/if}
          <span class="grow"></span>
          <button
            type="button"
            class="btn sm"
            disabled={!activePortPath || sendingCmd}
            onclick={() => sendEspCommand("SNAP", "Capture Frame")}
          >
            <Icon name="camera" />Capture Frame (SNAP)
          </button>
          <button
            type="button"
            class="btn sm {streamActive ? 'danger' : 'pri'}"
            disabled={!activePortPath || sendingCmd}
            onclick={toggleCameraStream}
          >
            <Icon name={streamActive ? "stop" : "play"} />{streamActive ? "Stop Stream" : "Start Stream"}
          </button>
          <button
            type="button"
            class="btn sm quiet"
            disabled={(!parsedCamera.latest?.dataUrl && !parsedCamera.latest?.r8B64) || savingSnapshot}
            onclick={saveCameraSnapshot}
          >
            <Icon name="download" />{savingSnapshot ? "Saving…" : "Save Snapshot"}
          </button>
        </div>

        {#if cameraNote}
          <Notice tone={cameraNote.tone} text={cameraNote.text} style="margin:8px 12px 0" ondismiss={() => (cameraNote = null)} />
        {/if}

        <div class="cam-stage">
          {#if parsedCamera.latest?.r8B64 && parsedCamera.latest.width && parsedCamera.latest.height}
            <div class="cam-frame-wrap">
              <canvas
                bind:this={r8CanvasEl}
                class="cam-img cam-r8-canvas"
                aria-label="Live MCU grayscale camera frame"
              ></canvas>
              <div class="cam-hud mono">
                <span>{parsedCamera.latest.width}×{parsedCamera.latest.height} · R8</span>
                {#if parsedConfig.camera}
                  <span>{parsedConfig.camera}</span>
                {/if}
                {#if parsedCamera.latest.tags !== undefined}
                  <span>Tags: {parsedCamera.latest.tags}</span>
                {/if}
                {#if parsedCamera.latest.fps !== undefined}
                  <span>{parsedCamera.latest.fps.toFixed(1)} fps</span>
                {/if}
                <span>Frame #{parsedCamera.latest.seq}</span>
              </div>
            </div>
          {:else if parsedCamera.latest?.dataUrl}
            <div class="cam-frame-wrap">
              <img class="cam-img" src={parsedCamera.latest.dataUrl} alt="Live MCU camera frame" />
              <div class="cam-hud mono">
                {#if parsedCamera.latest.width && parsedCamera.latest.height}
                  <span>{parsedCamera.latest.width}×{parsedCamera.latest.height}</span>
                {/if}
                {#if parsedCamera.latest.tags !== undefined}
                  <span>Tags: {parsedCamera.latest.tags}</span>
                {/if}
                {#if parsedCamera.latest.fps !== undefined}
                  <span>{parsedCamera.latest.fps.toFixed(1)} fps</span>
                {/if}
                <span>Frame #{parsedCamera.latest.seq}</span>
              </div>
            </div>
          {:else if parsedCamera.latest}
            <div class="cam-meta-preview">
              <div class="cam-meta-badge"><Icon name="camera" sm={false} /></div>
              <b>Live Frame Metadata Received (No JPEG payload in line)</b>
              <div class="kv-grid mono" style="max-width:460px;width:100%">
                <div>
                  <span class="faint">Resolution</span>
                  <b>{parsedCamera.latest.width && parsedCamera.latest.height ? `${parsedCamera.latest.width}×${parsedCamera.latest.height}` : "—"}</b>
                </div>
                <div>
                  <span class="faint">Tags Detected</span>
                  <b>{parsedCamera.latest.tags ?? telemetry?.tags_latest ?? "—"}</b>
                </div>
                <div>
                  <span class="faint">Frame Rate</span>
                  <b>{parsedCamera.latest.fps !== undefined ? `${parsedCamera.latest.fps.toFixed(1)} fps` : telemetry?.fps_latest !== undefined ? `${telemetry.fps_latest.toFixed(1)} fps` : "—"}</b>
                </div>
                <div>
                  <span class="faint">Format / Seq</span>
                  <b>{parsedCamera.latest.format ?? "RAW"} · #{parsedCamera.latest.seq}</b>
                </div>
              </div>
              <code class="faint mono cam-raw-line">{parsedCamera.latest.rawLine}</code>
            </div>
          {:else}
            <div class="empty-box" style="margin:auto">
              <Icon name="camera" sm={false} />
              <div>No <code>[FRAME]</code> lines received from this MCU yet.</div>
              <div class="faint" style="font-size:11px">
                Click <b>Capture Frame (SNAP)</b> or <b>Start Stream (STREAM ON)</b> to request frames from the OV5647 or virtual camera.
              </div>
            </div>
          {/if}
        </div>

        <div class="cam-foot mono faint">
          <span>Source: {detectedChip.split(" · ")[0]} ({activePortPath || "unplugged"})</span>
          <span class="sp"></span>
          {#if parsedCamera.latest}
            <span>
              Last frame #{parsedCamera.latest.seq}
              {parsedCamera.latest.width && parsedCamera.latest.height ? ` · ${parsedCamera.latest.width}×${parsedCamera.latest.height}` : ""}
              {parsedCamera.latest.tags !== undefined ? ` · ${parsedCamera.latest.tags} tags` : ""}
            </span>
          {:else}
            <span>Waiting for [FRAME] stream</span>
          {/if}
        </div>
      </section>
    {:else if tab === "hardware"}
      <!-- Hardware Tab: Latency Distribution, Heap Bar, Thermal/Uptime, IMU & Status LED -->
      <div class="mcu-scroll" data-panel="mcu-hardware">
        <div class="hw-grid">
          <!-- Loop Rate & 1 Hz Latency Distribution (Strictly NO `min`!) -->
          <div class="mcu-card">
            <div class="mcu-card-head">
              <Icon name="gauge" /><b>Loop Rate &amp; 1 Hz Latency</b>
              <span class="sp"></span>
              <span class="chip {telemetry?.fps_latest !== undefined ? 'ok' : 'neu'} mono">
                {telemetry?.fps_latest !== undefined ? `${telemetry.fps_latest.toFixed(1)} fps` : "—"}
              </span>
            </div>
            <div class="mcu-card-body">
              <div class="kv-grid mono">
                <div><span class="faint">AVG</span><b>{fmtMs(telemetry?.avg_ms)} ms</b></div>
                <div><span class="faint">P50</span><b>{fmtMs(telemetry?.p50_ms)} ms</b></div>
                <div><span class="faint">P90</span><b>{fmtMs(telemetry?.p90_ms)} ms</b></div>
                <div><span class="faint">P99</span><b>{fmtMs(telemetry?.p99_ms)} ms</b></div>
                <div><span class="faint">MAX</span><b>{fmtMs(telemetry?.max_ms)} ms</b></div>
                <div><span class="faint">Samples</span><b>{telemetry?.samples ?? 0}</b></div>
              </div>
              {#if parsedLineTelemetry.avgHistory.length > 1}
                <div class="hw-spark"><Spark values={parsedLineTelemetry.avgHistory} series={2} /></div>
              {/if}
            </div>
          </div>

          <!-- Heap Utilization Bar -->
          <div class="mcu-card">
            <div class="mcu-card-head">
              <Icon name="chip" /><b>Heap Utilization</b>
              <span class="sp"></span>
              <span class="chip {heapUsedPct !== null && heapUsedPct >= 85 ? 'warn' : 'ok'} mono">
                {heapUsedPct !== null ? `${Math.round(heapUsedPct)}% used` : "—"}
              </span>
            </div>
            <div class="mcu-card-body">
              <div class="mem-bar" aria-label="MCU heap utilization">
                <span class="mem-used" style="width:{heapUsedPct !== null ? Math.round(heapUsedPct) : 0}%"></span>
              </div>
              <div class="kv-grid mono">
                <div><span class="faint">Used</span><b>{fmtKib(telemetry?.heap_used_bytes)}</b></div>
                <div><span class="faint">Free</span><b>{fmtKib(telemetry?.heap_free_bytes)}</b></div>
                <div><span class="faint">Total</span><b>{fmtKib(heapTotalBytes)}</b></div>
                <div><span class="faint">Port</span><b>{activePortPath || "—"}</b></div>
              </div>
              {#if parsedLineTelemetry.heapPctHistory.length > 1}
                <div class="hw-spark"><Spark values={parsedLineTelemetry.heapPctHistory} series={1} /></div>
              {/if}
            </div>
          </div>

          <!-- Die Temperature & Uptime -->
          <div class="mcu-card">
            <div class="mcu-card-head">
              <Icon name="thermometer" /><b>Die Thermal &amp; Uptime</b>
              <span class="sp"></span>
              {#if telemetry?.temp_c !== undefined}
                <span class="chip {telemetry.temp_c >= 75 ? 'warn' : 'ok'} mono">{telemetry.temp_c.toFixed(1)} °C</span>
              {:else}
                <span class="chip neu mono">—</span>
              {/if}
            </div>
            <div class="mcu-card-body">
              <div class="kv-grid mono">
                <div><span class="faint">Die Temp</span><b>{telemetry?.temp_c !== undefined ? `${telemetry.temp_c.toFixed(1)} °C` : "—"}</b></div>
                <div><span class="faint">Uptime</span><b>{telemetry?.uptime ?? "—"}</b></div>
                <div><span class="faint">Board</span><b>{telemetry?.board ?? "—"}</b></div>
                <div><span class="faint">Firmware</span><b>{telemetry?.fw ?? "—"}</b></div>
              </div>
              {#if parsedLineTelemetry.tempHistory.length > 1}
                <div class="hw-spark"><Spark values={parsedLineTelemetry.tempHistory} series={3} /></div>
              {/if}
            </div>
          </div>

          <!-- IMU / Sensors & Status LED Control -->
          <div class="mcu-card">
            <div class="mcu-card-head">
              <Icon name="locate" /><b>Status LED &amp; Sensors</b>
              <span class="sp"></span>
              {#if telemetry?.led}
                <span class="chip info mono">LED {telemetry.led}</span>
              {/if}
            </div>
            <div class="mcu-card-body">
              <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center">
                <button
                  type="button"
                  class="btn sm"
                  disabled={!activePortPath || sendingCmd}
                  onclick={() => sendEspCommand("SET led=0,180,220", "LED Cyan")}
                >Cyan</button>
                <button
                  type="button"
                  class="btn sm"
                  disabled={!activePortPath || sendingCmd}
                  onclick={() => sendEspCommand("SET led=220,30,45", "LED Crimson")}
                >Crimson</button>
                <button
                  type="button"
                  class="btn sm"
                  disabled={!activePortPath || sendingCmd}
                  onclick={() => sendEspCommand("SET led=40,210,90", "LED Green")}
                >Green</button>
                <button
                  type="button"
                  class="btn sm quiet"
                  disabled={!activePortPath || sendingCmd}
                  onclick={() => sendEspCommand("SET led=0,0,0", "LED Off")}
                >Off</button>
                <input
                  class="inp mono"
                  style="width:94px;height:22px"
                  aria-label="LED RGB values"
                  placeholder="r,g,b"
                  bind:value={cfgLedRgb}
                />
                <button
                  type="button"
                  class="btn sm pri"
                  disabled={!activePortPath || sendingCmd}
                  onclick={() => sendEspCommand(`SET led=${cfgLedRgb.trim() || "0,180,220"}`, "Set LED RGB")}
                ><Icon name="sun" />Set RGB</button>
              </div>
              {#if Object.keys(parsedLineTelemetry.imuReadings).length > 0}
                <div class="kv-grid mono" style="margin-top:4px">
                  {#each Object.entries(parsedLineTelemetry.imuReadings) as [sk, sv], idx (`imu:${sk}:${idx}`)}
                    <div><span class="faint">{sk}</span><b>{sv}</b></div>
                  {/each}
                </div>
              {:else}
                <div class="faint" style="font-size:11px">
                  No IMU or auxiliary sensor fields reported in the serial telemetry stream.
                </div>
              {/if}
            </div>
          </div>
        </div>
      </div>
    {:else if tab === "console"}
      <!-- Console Tab: Live Serial Console + Auto-Scroll + Command Input Bar -->
      <section class="panel fill" style="min-height:0" data-panel="mcu-console">
        <div class="mcu-bar">
          <span class="faint">Baud</span>
          <select class="sel" bind:value={baud} disabled={watching}>
            <option value={115200}>115200</option>
            <option value={460800}>460800</option>
            <option value={921600}>921600</option>
          </select>
          {#if visibleLines.length > 0}
            <span class="chip neu mono">{visibleLines.length} lines</span>
          {/if}
          <label class="auto-scroll-lbl">
            <input type="checkbox" bind:checked={autoScroll} />
            <span class="faint">Auto-scroll</span>
          </label>
          <span class="sp"></span>
          <button
            type="button"
            class="btn sm quiet"
            disabled={visibleLines.length === 0}
            onclick={() => (clearedLineSeq = lines[lines.length - 1]?.seq ?? clearedLineSeq)}
          >Clear</button>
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

        <div class="term" bind:this={termEl}>
          {#each visibleLines as ln, idx (`ln:${ln.seq}:${idx}`)}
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

        <!-- Serial Command Input Bar -->
        <form
          class="cmd-bar"
          onsubmit={(e) => {
            e.preventDefault();
            void submitConsoleCommand();
          }}
        >
          <input
            class="inp mono cmd-inp"
            bind:value={cmdInput}
            disabled={!activePortPath || sendingCmd}
            placeholder="Send serial command via esp.command (e.g. GET CFG, SNAP, SET mode=apriltag, LED BLINK)…"
          />
          <button
            type="button"
            class="btn sm quiet"
            disabled={!activePortPath || sendingCmd}
            onclick={() => sendEspCommand("GET CFG", "GET CFG")}
          >GET CFG</button>
          <button
            type="button"
            class="btn sm quiet"
            disabled={!activePortPath || sendingCmd}
            onclick={() => sendEspCommand("SNAP", "SNAP")}
          >SNAP</button>
          <button type="submit" class="btn sm pri" disabled={!activePortPath || sendingCmd || !cmdInput.trim()}>
            <Icon name="terminal" />{sendingCmd ? "Sending…" : "Send"}
          </button>
        </form>
      </section>
    {:else}
      <!-- Firmware Tab: Flash & Recover + Probe & Health -->
      <div class="mcu-scroll" data-panel="mcu-firmware">
        <section class="panel mcu-block">
          <div class="ph">
            <h2>Flash &amp; Recover</h2>
            <span class="chip info mono">{detectedChip}</span>
            <span class="grow"></span>
            {#if activeFirmware}
              <span class="chip ok mono">{activeFirmware.name} ({size(activeFirmware.size)})</span>
            {/if}
          </div>
          <div class="flash-pane">
            <div class="flash-explainer">
              <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">
                <b>Target: {device ? nameOf(device) : activePortPath || "ESP32 MCU"}</b>
                {#if activePortPath}<span class="chip neu mono">{activePortPath}</span>{/if}
                {#if matchedPort}<span class="chip neu mono">{formatUsbId(matchedPort.vid, matchedPort.pid)}</span>{/if}
              </div>
              <p class="muted">
                Choose a local firmware release profile or pick any compiled <code>.bin</code> image (or verified <code>gaia.flash-manifest.json</code>).
                Atlas automatically pauses serial watching while writing and resumes afterward. Use <b>Erase &amp; Recover</b> only if the flash partition table is corrupted.
              </p>
            </div>

            <div class="flash-grid">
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
                    {#each profiles as prof, idx (`${prof.path}:${idx}`)}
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
        </section>

        <!-- Probe & Host Health Section -->
        <section class="panel mcu-block" data-panel="mcu-probe">
          <div class="ph">
            <h2>Probe &amp; Host Health</h2>
            <span class="grow"></span>
            <button type="button" class="btn sm pri" disabled={!activePortPath || !!busy} onclick={runProbe}>
              <Icon name="activity" />{busy === "probe" ? "Probing…" : "Probe Chip"}
            </button>
          </div>
          <div class="pb" style="display:flex;flex-direction:column;gap:10px">
            {#if health}
              <div class="note {health.espflash_ok ? 'ok' : 'warn'}">
                <b>Host espflash:</b> {health.espflash_ok ? `ready (${health.espflash_version ?? "detected"})` : `not available (${health.espflash_error ?? "install espflash"})`}
                · {health.device_count} USB-serial {health.device_count === 1 ? "port" : "ports"} visible ({health.all_accessible ? "all read/write accessible" : "check dialout/udev permissions"}).
              </div>
            {/if}
            {#if isTinyUsbNcm}
              <div class="note info">
                <b>TinyUSB CDC-NCM port ({activePortPath}, 303a:4001):</b> This USB interface does not auto-reset into ROM download mode. Hold <b>BOOT</b>, tap <b>RESET</b>, release <b>BOOT</b>, then click <b>Probe Chip</b> — or switch to the board's USB-JTAG/Serial port (<code>303a:1001</code>).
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
                <div>Click <b>Probe Chip</b> to inspect chip revision, flash size, crystal frequency, and MAC address.</div>
              </div>
            {/if}
          </div>
        </section>
      </div>
    {/if}
  </div>
</Page>

<style>
  .ws-bar {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 3px;
    height: auto;
    border-radius: 6px;
    border: 1px solid var(--glass-border);
    background: var(--glass);
    overflow-x: auto;
    flex: none;
  }
  .ws-tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 11px;
    border: 1px solid transparent;
    border-radius: 4px;
    background: transparent;
    color: var(--fg-muted);
    font-size: 11.5px;
    font-weight: 500;
    white-space: nowrap;
    cursor: pointer;
    margin-bottom: 0;
    transition: background 120ms ease, color 120ms ease, border-color 120ms ease;
  }
  .ws-tab:hover {
    color: var(--fg);
    background: var(--glass-hover);
  }
  .ws-tab:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -1px;
  }
  .ws-tab.on {
    color: var(--accent-text);
    background: var(--accent-tint);
    border-color: var(--accent);
    font-weight: 600;
  }
  .mcu-workspace {
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow: hidden;
  }
  .mcu-scroll {
    flex: 1;
    min-height: 0;
    min-width: 0;
    overflow-y: auto;
    overflow-x: hidden;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-right: 2px;
  }
  .mcu-block {
    flex: none;
  }
  .mcu-two-col {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
    flex: none;
  }
  .pipe-grid,
  .hw-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: 10px;
  }
  @media (max-width: 960px) {
    .mcu-two-col {
      grid-template-columns: 1fr;
    }
  }
  .mcu-card {
    border: 1px solid var(--glass-border);
    border-radius: 6px;
    background: var(--inset);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .mcu-card-head {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 7px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
    min-width: 0;
  }
  .mcu-card-body {
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 9px;
    min-width: 0;
  }
  .kv-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 12px;
    font-size: 11px;
  }
  .kv-grid > div {
    display: flex;
    justify-content: space-between;
    gap: 6px;
    padding: 5px 8px;
    border-radius: 4px;
    background: var(--glass);
    border: 1px solid var(--hairline);
    min-width: 0;
  }
  .kv-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 5px 8px;
    border-radius: 4px;
    background: var(--inset);
    border: 1px solid var(--hairline);
    font-size: 11px;
    min-width: 0;
  }
  .ctrl-row {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    min-width: 0;
  }
  .ctrl-lbl {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
  }
  .slider-top {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .mem-bar {
    height: 8px;
    border-radius: 4px;
    background: var(--glass-strong);
    overflow: hidden;
    display: flex;
  }
  .mem-used {
    background: var(--accent);
    height: 100%;
  }
  .hw-spark {
    height: 36px;
    width: 100%;
  }
  .hw-spark :global(svg.spark) {
    display: block;
    width: 100%;
    height: 36px;
  }
  .cam-stage {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 12px;
    background: var(--inset);
    overflow: auto;
  }
  .cam-frame-wrap {
    position: relative;
    max-width: 100%;
    max-height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }
  .cam-img {
    max-width: 100%;
    max-height: calc(100vh - 280px);
    border-radius: 6px;
    border: 1px solid var(--glass-border);
    object-fit: contain;
    background: #000;
  }
  .cam-r8-canvas {
    width: min(560px, 100%);
    height: auto;
    image-rendering: pixelated;
  }
  .cam-hud {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 10px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11px;
    color: var(--fg);
  }
  .cam-meta-preview {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 20px;
    border-radius: 8px;
    border: 1px solid var(--glass-border);
    background: var(--glass);
    max-width: 560px;
    width: 100%;
    text-align: center;
  }
  .cam-meta-badge {
    width: 40px;
    height: 40px;
    border-radius: 10px;
    display: grid;
    place-items: center;
    background: var(--accent-tint);
    color: var(--accent-text);
  }
  .cam-raw-line {
    font-size: 10.5px;
    word-break: break-all;
    max-width: 100%;
  }
  .cam-foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border-top: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 10.5px;
    flex: none;
  }
  .mcu-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass-strong);
    font-size: 11px;
    flex: none;
  }
  .auto-scroll-lbl {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    cursor: pointer;
    user-select: none;
  }
  .cmd-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 10px;
    border-top: 1px solid var(--hairline);
    background: var(--glass-strong);
    flex: none;
  }
  .cmd-inp {
    flex: 1;
    min-width: 0;
    height: 26px;
    font-size: 11.5px;
  }
  .flash-pane {
    display: flex;
    flex-direction: column;
    padding: 12px;
    gap: 12px;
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
  .sp {
    flex: 1;
  }
</style>
