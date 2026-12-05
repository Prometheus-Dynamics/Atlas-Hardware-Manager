<script module lang="ts">
  // Persist live streaming state and last rendered frame preview per MCU device ID across tab switches & remounts.
  const mcuStreamingById = new Map<string, boolean>();
  const mcuPreviewById = new Map<string, { url: string; info: string; isR8: boolean }>();
</script>

<script lang="ts">
  // Unified ESP32 / USB-Serial MCU screen (matching Raze Board tabbed workspace layout):
  // - Overview · Pipelines · Cameras · Hardware · Console · Firmware
  // - Live `esp.watch.start` / `esp.probe` / `esp.command` with single unambiguous selector
  // - Live 1 Hz `[MCU]` telemetry vitals: FPS, AVG/P50/P90/P99/MAX latency (2-decimal ms, strictly NO `min`!),
  //   tags, heap used/free, min heap, PSRAM, die temp, Wi-Fi RSSI, CPU freq, uptime, QMI8658 IMU
  // - Reuses `PipelinesWorkspace.svelte` (`mcuMode=true`, `GET GRAPH` / `SET GRAPH` + live camera preview)
  // - Reuses `HardwareCharts.svelte` (pure MCU hardware sensors: thermal, SRAM/PSRAM, radio, live 3D QMI8658 IMU)
  // - Mirrors Raze Camera Studio full-viewport framing + real measured FPS + 2 s Legacy Firmware Detection banner
  // - Interactive serial console (`[FRAME]` noise hidden by default) + Flash & Recover
  import { onDestroy, onMount, untrack } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon, { type IconName } from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import Spark from "../ui/Spark.svelte";
  import HardwareCharts from "../board/HardwareCharts.svelte";
  import PipelinesWorkspace from "../vision/PipelinesWorkspace.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import { breadcrumb, inventory, topic } from "../stores/app.svelte";
  import { isUsbSerialMcu, nameOf, stateOf } from "../devices/state";
  import { size } from "../ui/format";
  import type { BoardDevice, BoardReading } from "../board/types";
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
  let noticeTimer: ReturnType<typeof setTimeout> | null = null;
  let lastOpDismissed = $state("");

  // MCU pipeline graph JSON synced via `GET GRAPH` / `SET GRAPH <json>` and `[GRAPH]` lines.
  let mcuGraphJson = $state<string | null>(null);
  let lastSyncedGraphSeq = -1;

  // Camera Studio controls & state (mirrors Raze CamerasWorkspace layout).
  let streamActive = $state(false);
  let streamFpsTarget = $state(4);
  let camRes = $state("qvga");
  let camQuality = $state(24);
  let camAutoExposure = $state(true);
  let camExposure = $state(300);
  let camGain = $state(10);
  let camBrightness = $state(0);
  let camContrast = $state(0);
  let camHMirror = $state(false);
  let camVFlip = $state(false);
  let cfgLedRgb = $state("0,180,220");
  let lastSyncedCfgSeq = -1;
  let r8CanvasEl = $state<HTMLCanvasElement | null>(null);
  let offscreenCanvas: HTMLCanvasElement | null = null;
  let livePreviewDataUrl = $state<string | null>(null);
  let livePreviewIsR8 = $state(false);
  let persistedPreview = $state<{ url: string; info: string; isR8: boolean } | null>(null);
  let frameTimestamps = $state<number[]>([]);
  let nowTick = $state(Date.now());
  let lastTrackedFrameSeq = -1;
  let manualStopAt = 0;
  let savingSnapshot = $state(false);
  let cameraNote = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let cameraNoteTimer: ReturnType<typeof setTimeout> | null = null;

  function setNotice(next: { tone: "ok" | "err" | "info" | "warn"; text: string } | null) {
    if (noticeTimer) {
      clearTimeout(noticeTimer);
      noticeTimer = null;
    }
    notice = next;
    // Auto-dismiss transient action banners after 3000 ms; keep errors & warnings sticky.
    if (next && (next.tone === "ok" || next.tone === "info")) {
      noticeTimer = setTimeout(() => {
        notice = null;
        noticeTimer = null;
      }, 3000);
    }
  }

  function setCameraNote(next: { tone: "ok" | "err" | "info"; text: string } | null) {
    if (cameraNoteTimer) {
      clearTimeout(cameraNoteTimer);
      cameraNoteTimer = null;
    }
    cameraNote = next;
    if (next && (next.tone === "ok" || next.tone === "info")) {
      cameraNoteTimer = setTimeout(() => {
        cameraNote = null;
        cameraNoteTimer = null;
      }, 3000);
    }
  }

  // Legacy firmware detection (2000 ms watch after `GET CFG` or `SNAP` while serial is connected).
  let legacyFirmwareDetected = $state(false);
  let legacyBannerDismissed = $state(false);
  let legacyTimer: ReturnType<typeof setTimeout> | null = null;
  let pendingLegacyCheck = $state<{
    kind: "cfg" | "snap";
    baselineCfgSeq: number | undefined;
    baselineFrameSeq: number | undefined;
  } | null>(null);

  // Console auto-scroll, `[FRAME]` noise filter, view clear, and command input bar.
  let autoScroll = $state(true);
  let showRawFrames = $state(false);
  let clearedLineSeq = $state(0);
  let cmdInput = $state("");
  let sendingCmd = $state(false);
  let termEl = $state<HTMLDivElement | null>(null);
  let overviewTermEl = $state<HTMLDivElement | null>(null);

  const mcuDevices = $derived(inventory().devices.filter(isUsbSerialMcu));
  const device = $derived(mcuDevices.find((d) => d.id === id) ?? inventory().devices.find((d) => d.id === id));

  const matchedPort = $derived(
    ports.find((p) => device && (espDeviceIdForPort(p) === device.id || p.path === device.identity.address)) ??
      ports.find((p) => p.path === id) ??
      undefined,
  );
  const activePortPath = $derived(matchedPort?.path || device?.identity.address || "");
  const espDeviceKey = $derived(device?.id || (matchedPort ? espDeviceIdForPort(matchedPort) : ""));
  const persistKey = $derived(id || espDeviceKey || activePortPath);
  const online = $derived(Boolean(activePortPath) && device?.presence !== "offline");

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

  function isFrameNoiseLine(line: string): boolean {
    return (
      /\[FRAME\]/i.test(line) ||
      /\b(?:b64|jpeg|data|img)=[A-Za-z0-9+/=]{48,}/i.test(line) ||
      /data:image\//i.test(line)
    );
  }

  const hiddenFrameCount = $derived(
    visibleLines.reduce((acc, l) => acc + (isFrameNoiseLine(l.line) ? 1 : 0), 0),
  );
  const consoleLines = $derived(
    showRawFrames ? visibleLines : visibleLines.filter((l) => !isFrameNoiseLine(l.line)),
  );
  const isTinyUsbNcm = $derived(matchedPort?.vid === 0x303a && matchedPort?.pid === 0x4001);

  function parseUptimeSeconds(raw?: string): number | undefined {
    if (!raw) return undefined;
    const trimmed = raw.trim();
    if (/^[0-9]+(?:\.[0-9]+)?$/.test(trimmed)) return Number(trimmed);
    const simpleSec = /^([0-9]+(?:\.[0-9]+)?)s$/i.exec(trimmed);
    if (simpleSec) return Number(simpleSec[1]);
    let total = 0;
    let matched = false;
    const re = /([0-9]+(?:\.[0-9]+)?)(d|h|m|s)/gi;
    let m: RegExpExecArray | null;
    while ((m = re.exec(trimmed)) !== null) {
      matched = true;
      const n = Number(m[1]);
      const u = m[2]!.toLowerCase();
      if (u === "d") total += n * 86400;
      else if (u === "h") total += n * 3600;
      else if (u === "m") total += n * 60;
      else total += n;
    }
    return matched ? total : undefined;
  }

  function extractGraphJsonFromText(text: string): string | null {
    const trimmed = text.trim();
    if (!trimmed) return null;
    const markerIdx = trimmed.toUpperCase().indexOf("[GRAPH]");
    const slice = markerIdx >= 0 ? trimmed.slice(markerIdx + 7).trim() : trimmed;
    const start = slice.indexOf("{");
    const end = slice.lastIndexOf("}");
    if (start < 0 || end <= start) return null;
    const candidate = slice.slice(start, end + 1);
    try {
      const parsed = JSON.parse(candidate) as unknown;
      if (parsed && typeof parsed === "object") {
        return JSON.stringify(parsed);
      }
    } catch {
      // Incomplete or non-JSON line
    }
    return null;
  }

  // Parse EVERY live 1 Hz telemetry line robustly (case-insensitive, supports both `us` -> ms and `ms`,
  // `fps=92.4` and `92.4FPS`, `heap_used=123KB`/`KiB`/bytes, `min_free_heap`, `total_heap`, `psram_free`,
  // `total_psram`, `wifi_rssi`, `cpu_freq_mhz`, `uptime_s`, QMI8658 IMU `imu=roll,pitch[,yaw]` / `ax/ay/az` / `gx/gy/gz`,
  // strictly NO `min` latency!).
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
      total_heap_bytes?: number;
      min_free_heap_bytes?: number;
      psram_free_bytes?: number;
      psram_used_bytes?: number;
      total_psram_bytes?: number;
      temp_c?: number;
      wifi_rssi?: number;
      cpu_freq_mhz?: number;
      uptime?: string;
      uptime_s?: number;
      led?: string;
      imu?: Record<string, number>;
    };
    const fpsHistory: number[] = [];
    const avgHistory: number[] = [];
    const p50History: number[] = [];
    const p90History: number[] = [];
    const p99History: number[] = [];
    const maxHistory: number[] = [];
    const heapFreeKibHistory: number[] = [];
    const heapUsedKibHistory: number[] = [];
    const minFreeHeapKibHistory: number[] = [];
    const psramFreeKibHistory: number[] = [];
    const psramUsedKibHistory: number[] = [];
    const tempHistory: number[] = [];
    const rssiHistory: number[] = [];
    const cpuFreqHistory: number[] = [];
    const imuHistories: Record<string, number[]> = {};
    const imuLatest: Record<string, number> = {};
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

    const parseSignedNum = (raw?: string): number | undefined => {
      if (!raw) return undefined;
      const m = /^(-?[0-9]+(?:\.[0-9]+)?)/.exec(raw.trim());
      if (!m) return undefined;
      const val = Number(m[1]);
      return Number.isFinite(val) ? val : undefined;
    };

    const pushImu = (canonicalKey: string, val: number | undefined): boolean => {
      if (val === undefined || !Number.isFinite(val)) return false;
      imuLatest[canonicalKey] = val;
      imuHistories[canonicalKey] = [...(imuHistories[canonicalKey] ?? []), val].slice(-60);
      return true;
    };

    const imuAliasGroups: [string, string[]][] = [
      ["roll", ["roll", "imu_roll", "roll_deg"]],
      ["pitch", ["pitch", "imu_pitch", "pitch_deg"]],
      ["yaw", ["yaw", "imu_yaw", "yaw_deg", "heading"]],
      ["acceleration.x", ["acceleration.x", "accel_x", "accel.x", "ax"]],
      ["acceleration.y", ["acceleration.y", "accel_y", "accel.y", "ay"]],
      ["acceleration.z", ["acceleration.z", "accel_z", "accel.z", "az"]],
      ["angular_rate.x", ["angular_rate.x", "gyro_x", "gyro.x", "gx"]],
      ["angular_rate.y", ["angular_rate.y", "gyro_y", "gyro.y", "gy"]],
      ["angular_rate.z", ["angular_rate.z", "gyro_z", "gyro.z", "gz"]],
      ["magnetic_field.x", ["magnetic_field.x", "mag_x", "mag.x", "mx"]],
      ["magnetic_field.y", ["magnetic_field.y", "mag_y", "mag.y", "my"]],
      ["magnetic_field.z", ["magnetic_field.z", "mag_z", "mag.z", "mz"]],
    ];

    for (const ln of lines) {
      const text = ln.line;
      if (isFrameNoiseLine(text)) continue;

      const getToken = (key: string) => {
        const escaped = key.replace(/\./g, "\\.");
        const m = new RegExp(`\\b${escaped}=([^\\s,;|()\\[\\]]+)`, "i").exec(text);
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
      const heapUsed = parseBytes(getToken("heap_used") ?? getToken("used_heap"));
      const heapFree = parseBytes(getToken("heap_free") ?? getToken("free_heap") ?? getToken("heap"));
      const totalHeap = parseBytes(getToken("total_heap") ?? getToken("heap_total"));
      const minFreeHeap = parseBytes(getToken("min_free_heap") ?? getToken("min_heap"));
      const psramFree = parseBytes(getToken("psram_free") ?? getToken("free_psram") ?? getToken("psram"));
      const psramUsed = parseBytes(getToken("psram_used") ?? getToken("used_psram"));
      const totalPsram = parseBytes(getToken("total_psram") ?? getToken("psram_total"));
      const temp = parseSignedNum(
        getToken("cpu_temp") ?? getToken("soc_temp") ?? getToken("die_temp") ?? getToken("temp_c") ?? getToken("temp"),
      );
      const rssi = parseSignedNum(getToken("wifi_rssi") ?? getToken("rssi"));
      const cpuFreq = parseSignedNum(getToken("cpu_freq_mhz") ?? getToken("cpu_mhz") ?? getToken("freq_mhz"));
      const uptime = getToken("uptime");
      const uptimeS = parseSignedNum(getToken("uptime_s")) ?? parseUptimeSeconds(uptime);
      const board = getToken("board");
      const chip = getToken("chip");
      const fw = getToken("fw") ?? getToken("firmware");
      const led = getToken("led");

      let hasImu = false;
      // Parse compact QMI8658 tuple formats: `imu=roll,pitch` or `imu=roll,pitch,yaw`
      const imuTuple = /\bimu=\s*(-?[0-9]+(?:\.[0-9]+)?)\s*,\s*(-?[0-9]+(?:\.[0-9]+)?)(?:\s*,\s*(-?[0-9]+(?:\.[0-9]+)?))?/i.exec(text);
      if (imuTuple) {
        if (pushImu("roll", Number(imuTuple[1]))) hasImu = true;
        if (pushImu("pitch", Number(imuTuple[2]))) hasImu = true;
        if (imuTuple[3] !== undefined && pushImu("yaw", Number(imuTuple[3]))) hasImu = true;
      }
      // Parse optional `accel=x,y,z` / `gyro=x,y,z` tuples
      const accelTuple = /\baccel=\s*(-?[0-9]+(?:\.[0-9]+)?)\s*,\s*(-?[0-9]+(?:\.[0-9]+)?)\s*,\s*(-?[0-9]+(?:\.[0-9]+)?)/i.exec(text);
      if (accelTuple) {
        if (pushImu("acceleration.x", Number(accelTuple[1]))) hasImu = true;
        if (pushImu("acceleration.y", Number(accelTuple[2]))) hasImu = true;
        if (pushImu("acceleration.z", Number(accelTuple[3]))) hasImu = true;
      }
      const gyroTuple = /\bgyro=\s*(-?[0-9]+(?:\.[0-9]+)?)\s*,\s*(-?[0-9]+(?:\.[0-9]+)?)\s*,\s*(-?[0-9]+(?:\.[0-9]+)?)/i.exec(text);
      if (gyroTuple) {
        if (pushImu("angular_rate.x", Number(gyroTuple[1]))) hasImu = true;
        if (pushImu("angular_rate.y", Number(gyroTuple[2]))) hasImu = true;
        if (pushImu("angular_rate.z", Number(gyroTuple[3]))) hasImu = true;
      }
      // Parse individual scalar IMU tokens (`roll=...`, `pitch=...`, `ax=...`, `gx=...`, etc.)
      for (const [canonical, aliases] of imuAliasGroups) {
        for (const alias of aliases) {
          const v = parseSignedNum(getToken(alias));
          if (v !== undefined) {
            if (pushImu(canonical, v)) hasImu = true;
            break;
          }
        }
      }

      const derivedHeapUsed =
        heapUsed !== undefined
          ? heapUsed
          : totalHeap !== undefined && heapFree !== undefined
            ? Math.max(0, totalHeap - heapFree)
            : undefined;
      const derivedPsramUsed =
        psramUsed !== undefined
          ? psramUsed
          : totalPsram !== undefined && psramFree !== undefined
            ? Math.max(0, totalPsram - psramFree)
            : undefined;

      const hasAny =
        fps !== undefined ||
        avg !== undefined ||
        p50 !== undefined ||
        p90 !== undefined ||
        p99 !== undefined ||
        max !== undefined ||
        tags !== undefined ||
        derivedHeapUsed !== undefined ||
        heapFree !== undefined ||
        totalHeap !== undefined ||
        minFreeHeap !== undefined ||
        psramFree !== undefined ||
        derivedPsramUsed !== undefined ||
        totalPsram !== undefined ||
        temp !== undefined ||
        rssi !== undefined ||
        cpuFreq !== undefined ||
        uptimeS !== undefined ||
        led !== undefined ||
        hasImu;
      if (!hasAny) continue;

      if (fps !== undefined) fpsHistory.push(fps);
      if (avg !== undefined) avgHistory.push(avg);
      if (p50 !== undefined) p50History.push(p50);
      if (p90 !== undefined) p90History.push(p90);
      if (p99 !== undefined) p99History.push(p99);
      if (max !== undefined) maxHistory.push(max);
      if (heapFree !== undefined) heapFreeKibHistory.push(heapFree / 1024);
      if (derivedHeapUsed !== undefined) heapUsedKibHistory.push(derivedHeapUsed / 1024);
      if (minFreeHeap !== undefined) minFreeHeapKibHistory.push(minFreeHeap / 1024);
      if (psramFree !== undefined) psramFreeKibHistory.push(psramFree / 1024);
      if (derivedPsramUsed !== undefined) psramUsedKibHistory.push(derivedPsramUsed / 1024);
      if (temp !== undefined) tempHistory.push(temp);
      if (rssi !== undefined) rssiHistory.push(rssi);
      if (cpuFreq !== undefined) cpuFreqHistory.push(cpuFreq);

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
        heap_used_bytes: derivedHeapUsed ?? prev?.heap_used_bytes,
        heap_free_bytes: heapFree ?? prev?.heap_free_bytes,
        total_heap_bytes: totalHeap ?? prev?.total_heap_bytes,
        min_free_heap_bytes: minFreeHeap ?? prev?.min_free_heap_bytes,
        psram_free_bytes: psramFree ?? prev?.psram_free_bytes,
        psram_used_bytes: derivedPsramUsed ?? prev?.psram_used_bytes,
        total_psram_bytes: totalPsram ?? prev?.total_psram_bytes,
        temp_c: temp ?? prev?.temp_c,
        wifi_rssi: rssi ?? prev?.wifi_rssi,
        cpu_freq_mhz: cpuFreq ?? prev?.cpu_freq_mhz,
        uptime: uptime ?? prev?.uptime,
        uptime_s: uptimeS ?? prev?.uptime_s,
        led: led ?? prev?.led,
        imu: Object.keys(imuLatest).length > 0 ? { ...imuLatest } : prev?.imu,
      };
    }
    return {
      latest,
      fpsHistory: fpsHistory.slice(-60),
      avgHistory: avgHistory.slice(-60),
      p50History: p50History.slice(-60),
      p90History: p90History.slice(-60),
      p99History: p99History.slice(-60),
      maxHistory: maxHistory.slice(-60),
      heapFreeKibHistory: heapFreeKibHistory.slice(-60),
      heapUsedKibHistory: heapUsedKibHistory.slice(-60),
      minFreeHeapKibHistory: minFreeHeapKibHistory.slice(-60),
      psramFreeKibHistory: psramFreeKibHistory.slice(-60),
      psramUsedKibHistory: psramUsedKibHistory.slice(-60),
      tempHistory: tempHistory.slice(-60),
      rssiHistory: rssiHistory.slice(-60),
      cpuFreqHistory: cpuFreqHistory.slice(-60),
      imuLatest,
      imuHistories,
    };
  });

  // Parse `[CFG] {...}` JSON objects AND `key=value` lines + `watch.cfg` snapshot.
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

  // Sync camera & LED controls whenever a newer `[CFG]` line arrives from the MCU.
  $effect(() => {
    const cfg = parsedConfig;
    if (cfg.seq !== undefined && cfg.seq !== lastSyncedCfgSeq) {
      lastSyncedCfgSeq = cfg.seq;
      if (cfg.led) cfgLedRgb = cfg.led;
      if (cfg.stream !== undefined) {
        streamActive = cfg.stream;
        const key = untrack(() => persistKey);
        if (key) mcuStreamingById.set(key, cfg.stream);
      }
      const raw = cfg.raw;
      if (raw["res"] || raw["resolution"]) camRes = (raw["res"] || raw["resolution"] || "qvga").toLowerCase();
      if (raw["quality"] && Number.isFinite(Number(raw["quality"]))) camQuality = Number(raw["quality"]);
      if (raw["exposure"] && Number.isFinite(Number(raw["exposure"]))) camExposure = Number(raw["exposure"]);
      if (raw["gain"] && Number.isFinite(Number(raw["gain"]))) camGain = Number(raw["gain"]);
      if (raw["brightness"] && Number.isFinite(Number(raw["brightness"]))) camBrightness = Number(raw["brightness"]);
      if (raw["contrast"] && Number.isFinite(Number(raw["contrast"]))) camContrast = Number(raw["contrast"]);
      if (raw["hmirror"] !== undefined) camHMirror = /^(1|true|on)$/i.test(raw["hmirror"]);
      if (raw["vflip"] !== undefined) camVFlip = /^(1|true|on)$/i.test(raw["vflip"]);
      if (raw["ae"] !== undefined) camAutoExposure = /^(1|true|on)$/i.test(raw["ae"]);
    }
  });

  // Parse `[GRAPH] {...}` lines from serial watch automatically so PipelinesWorkspace stays synced.
  $effect(() => {
    let latestSeq = lastSyncedGraphSeq;
    let latestJson: string | null = null;
    for (const ln of lines) {
      if (ln.seq <= latestSeq) continue;
      if (!/\[GRAPH\]/i.test(ln.line)) continue;
      const extracted = extractGraphJsonFromText(ln.line);
      if (extracted) {
        latestSeq = ln.seq;
        latestJson = extracted;
      }
    }
    if (latestJson && latestSeq !== lastSyncedGraphSeq) {
      lastSyncedGraphSeq = latestSeq;
      mcuGraphJson = latestJson;
    }
  });

  // Parse `[FRAME] ...` lines (both `fmt=r8` AND base64 JPEG payloads).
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

  // Track real `[FRAME]` arrival timestamps for measured FPS (2 s sliding window) & auto-infer active streaming.
  $effect(() => {
    const newTimestamps: number[] = [];
    const now = Date.now();
    const isInitialHydration = lastTrackedFrameSeq < 0;
    let maxSeq = lastTrackedFrameSeq;
    for (const ln of lines) {
      if (ln.seq <= maxSeq) continue;
      if (!/\[FRAME\]/i.test(ln.line)) continue;
      maxSeq = ln.seq;
      const isEpochMs = typeof ln.ts_ms === "number" && Number.isFinite(ln.ts_ms) && ln.ts_ms > 1_000_000_000_000;
      if (isEpochMs) {
        if (now - ln.ts_ms <= 4000) {
          newTimestamps.push(ln.ts_ms);
        }
      } else if (!isInitialHydration) {
        newTimestamps.push(now);
      }
    }
    if (maxSeq === lastTrackedFrameSeq) return;
    lastTrackedFrameSeq = maxSeq;
    if (newTimestamps.length === 0) return;
    const merged = [...untrack(() => frameTimestamps), ...newTimestamps]
      .filter((ts) => now - ts <= 4000)
      .slice(-80);
    frameTimestamps = merged;
    nowTick = now;

    // Auto-infer `streamActive = true` when >= 2 fresh `[FRAME]` packets arrive within 2.5 s
    // so leaving and returning to Cameras always accurately shows `Stop Stream`.
    const recentCount = merged.filter((ts) => now - ts <= 2500).length;
    if (recentCount >= 2 && now - manualStopAt > 1500) {
      if (!untrack(() => streamActive)) {
        streamActive = true;
      }
      const key = untrack(() => persistKey);
      if (key) mcuStreamingById.set(key, true);
    }
  });

  // Decay rolling measured FPS smoothly to 0 when `[FRAME]` packets stop arriving.
  $effect(() => {
    if (frameTimestamps.length === 0 && !streamActive) return;
    const timer = setInterval(() => {
      nowTick = Date.now();
    }, 500);
    return () => clearInterval(timer);
  });

  const measuredStreamFps = $derived.by(() => {
    const now = nowTick;
    const ts = frameTimestamps;
    const inWindow = ts.filter((t) => now - t <= 2000);
    if (inWindow.length >= 2) {
      const spanSec = (inWindow[inWindow.length - 1]! - inWindow[0]!) / 1000;
      if (spanSec >= 0.15) return (inWindow.length - 1) / spanSec;
      return inWindow.length / 2.0;
    }
    if (inWindow.length === 1 && ts.length >= 2) {
      const last = ts[ts.length - 1]!;
      const prev = ts[ts.length - 2]!;
      const dt = (last - prev) / 1000;
      if (dt > 0.05 && dt <= 3.5 && now - last <= 2500) {
        return 1 / dt;
      }
    }
    return 0;
  });

  // Cancel Legacy Firmware Detection timer immediately if a matching `[CFG]` or `[FRAME]` reply arrives!
  function clearLegacyCheck() {
    if (legacyTimer) {
      clearTimeout(legacyTimer);
      legacyTimer = null;
    }
    pendingLegacyCheck = null;
  }

  $effect(() => {
    const check = pendingLegacyCheck;
    if (!check) return;
    const cfgSeq = parsedConfig.seq;
    const frameSeq = parsedCamera.latest?.seq;
    if (check.kind === "cfg" && cfgSeq !== undefined && cfgSeq !== check.baselineCfgSeq) {
      clearLegacyCheck();
      legacyFirmwareDetected = false;
    } else if (check.kind === "snap" && frameSeq !== undefined && frameSeq !== check.baselineFrameSeq) {
      clearLegacyCheck();
      legacyFirmwareDetected = false;
    }
  });

  onDestroy(() => {
    clearLegacyCheck();
    if (noticeTimer) clearTimeout(noticeTimer);
    if (cameraNoteTimer) clearTimeout(cameraNoteTimer);
  });

  // Decode R8 / JPEG `[FRAME]` offscreen regardless of active tab so BOTH Cameras & Pipelines floating preview
  // update live AND the last frame persists cleanly across tab switches!
  $effect(() => {
    const frame = parsedCamera.latest;
    const key = persistKey;
    if (!frame) return;

    const dims = frame.width && frame.height ? `${frame.width}×${frame.height}` : "";
    const fpsNow = untrack(() => measuredStreamFps);
    const infoParts = [dims, fpsNow > 0 ? `${fpsNow.toFixed(1)} fps` : frame.format || ""].filter(Boolean);
    const info = infoParts.join(" · ");

    if (frame.r8B64 && frame.width && frame.height) {
      const w = Math.max(1, Math.round(frame.width));
      const h = Math.max(1, Math.round(frame.height));
      try {
        const bin = atob(frame.r8B64);
        if (!offscreenCanvas && typeof document !== "undefined") {
          offscreenCanvas = document.createElement("canvas");
        }
        const srcCanvas = offscreenCanvas;
        if (!srcCanvas) return;
        if (srcCanvas.width !== w || srcCanvas.height !== h) {
          srcCanvas.width = w;
          srcCanvas.height = h;
        }
        const ctx = srcCanvas.getContext("2d");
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
        const url = srcCanvas.toDataURL("image/png");
        livePreviewDataUrl = url;
        livePreviewIsR8 = true;
        if (key) {
          const entry = { url, info, isR8: true };
          mcuPreviewById.set(key, entry);
          persistedPreview = entry;
        }
      } catch {
        // Ignore partial/malformed base64 line
      }
    } else if (frame.dataUrl) {
      livePreviewDataUrl = frame.dataUrl;
      livePreviewIsR8 = false;
      if (key) {
        const entry = { url: frame.dataUrl, info, isR8: false };
        mcuPreviewById.set(key, entry);
        persistedPreview = entry;
      }
    }
  });

  // Paint decoded R8 frame onto the visible Camera Studio `<canvas>` whenever mounted or updated.
  $effect(() => {
    const canvas = r8CanvasEl;
    const frame = parsedCamera.latest;
    void livePreviewDataUrl;
    if (!canvas || !frame?.r8B64 || !frame.width || !frame.height || !offscreenCanvas) return;
    const w = offscreenCanvas.width;
    const h = offscreenCanvas.height;
    if (w <= 0 || h <= 0) return;
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.drawImage(offscreenCanvas, 0, 0);
  });

  const effectivePreviewUrl = $derived(livePreviewDataUrl ?? persistedPreview?.url ?? null);
  const effectivePreviewIsR8 = $derived(livePreviewDataUrl ? livePreviewIsR8 : Boolean(persistedPreview?.isR8));
  const mcuPreviewInfo = $derived.by(() => {
    const frame = parsedCamera.latest;
    const dims = frame?.width && frame?.height ? `${frame.width}×${frame.height}` : "";
    const parts = [
      dims,
      measuredStreamFps > 0 ? `${measuredStreamFps.toFixed(1)} fps` : frame?.format || "",
    ].filter(Boolean);
    if (parts.length > 0) return parts.join(" · ");
    return persistedPreview?.info || null;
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
      total_heap_bytes: p?.total_heap_bytes,
      min_free_heap_bytes: p?.min_free_heap_bytes,
      psram_free_bytes: p?.psram_free_bytes,
      psram_used_bytes: p?.psram_used_bytes,
      total_psram_bytes: p?.total_psram_bytes,
      temp_c: p?.temp_c ?? t?.temp_c,
      wifi_rssi: p?.wifi_rssi,
      cpu_freq_mhz: p?.cpu_freq_mhz,
      uptime: p?.uptime,
      uptime_s: p?.uptime_s,
      led: p?.led ?? parsedConfig.led,
    };
  });

  // Map PURE live ESP32 hardware sensors into `BoardDevice[]` for `<HardwareCharts>`
  // (SoC die thermal, SRAM/PSRAM, radio/clock, QMI8658 IMU — strictly ZERO pipeline stats!).
  const hasMcuImu = $derived(Object.keys(parsedLineTelemetry.imuLatest).length > 0);

  const mcuHardwareDevices = $derived.by((): BoardDevice[] => {
    const t = telemetry;
    const imuEntries = Object.entries(parsedLineTelemetry.imuLatest);
    if (!t && imuEntries.length === 0) return [];
    const devs: BoardDevice[] = [];

    const mkReading = (
      name: string,
      value: number | undefined,
      unit: string | null,
      history: number[],
      warnHigh: number | null = null,
    ): BoardReading | null => {
      if (value === undefined && history.length === 0) return null;
      const num = value !== undefined && Number.isFinite(value) ? value : null;
      return {
        name,
        number: num,
        text: null,
        unit,
        kind: null,
        item: "value",
        low: null,
        high: null,
        warn_low: null,
        warn_high: warnHigh,
        settable: false,
        history: history.length > 0 ? history : num !== null ? [num] : [],
      };
    };

    // 1. System Stats (`mem_total_kib`/`mem_available_kib`/`uptime_s`) -> powers HardwareCharts Memory Card!
    const statsReadings: BoardReading[] = [];
    if (t) {
      const sramTotalBytes =
        t.total_heap_bytes ??
        (t.heap_free_bytes !== undefined && t.heap_used_bytes !== undefined
          ? t.heap_free_bytes + t.heap_used_bytes
          : undefined);
      const psramTotalBytes =
        t.total_psram_bytes ??
        (t.psram_free_bytes !== undefined && t.psram_used_bytes !== undefined
          ? t.psram_free_bytes + t.psram_used_bytes
          : undefined);
      const combinedTotalBytes =
        sramTotalBytes !== undefined || psramTotalBytes !== undefined
          ? (sramTotalBytes ?? 0) + (psramTotalBytes ?? 0)
          : undefined;
      const combinedFreeBytes =
        combinedTotalBytes !== undefined
          ? (sramTotalBytes !== undefined ? (t.heap_free_bytes ?? 0) : 0) +
            (psramTotalBytes !== undefined ? (t.psram_free_bytes ?? 0) : 0)
          : undefined;

      if (combinedTotalBytes && combinedTotalBytes > 0 && combinedFreeBytes !== undefined) {
        const rTot = mkReading("mem_total_kib", combinedTotalBytes / 1024, "KiB", []);
        const rAvail = mkReading("mem_available_kib", combinedFreeBytes / 1024, "KiB", []);
        const rCache = mkReading("mem_cached_kib", 0, "KiB", []);
        if (rTot) statsReadings.push(rTot);
        if (rAvail) statsReadings.push(rAvail);
        if (rCache) statsReadings.push(rCache);
      }
      if (t.uptime_s !== undefined) {
        const rUp = mkReading("uptime_s", t.uptime_s, "s", []);
        if (rUp) statsReadings.push(rUp);
      }
    }
    if (statsReadings.length > 0) {
      devs.push({
        name: "esp.stats",
        shown: "MCU System Stats",
        bus: activePortPath || "usb-serial",
        kind: "stats",
        state: watching ? "running" : "off",
        reason: null,
        health: "ok",
        health_reason: null,
        contracts: ["system.stats/1"],
        listed: true,
        not_answering_for: null,
        readings: statsReadings,
      });
    }

    // 2. Heap & PSRAM Telemetry Charts (`free_heap`, `used_heap`, `min_free_heap`, `psram_free`, `psram_used`)
    if (t) {
      const heapReadings = [
        mkReading(
          "free_heap",
          t.heap_free_bytes !== undefined ? t.heap_free_bytes / 1024 : undefined,
          "KiB",
          parsedLineTelemetry.heapFreeKibHistory,
        ),
        mkReading(
          "used_heap",
          t.heap_used_bytes !== undefined ? t.heap_used_bytes / 1024 : undefined,
          "KiB",
          parsedLineTelemetry.heapUsedKibHistory,
        ),
        mkReading(
          "min_free_heap",
          t.min_free_heap_bytes !== undefined ? t.min_free_heap_bytes / 1024 : undefined,
          "KiB",
          parsedLineTelemetry.minFreeHeapKibHistory,
        ),
        mkReading(
          "psram_free",
          t.psram_free_bytes !== undefined ? t.psram_free_bytes / 1024 : undefined,
          "KiB",
          parsedLineTelemetry.psramFreeKibHistory,
        ),
        mkReading(
          "psram_used",
          t.psram_used_bytes !== undefined ? t.psram_used_bytes / 1024 : undefined,
          "KiB",
          parsedLineTelemetry.psramUsedKibHistory,
        ),
      ].filter((r): r is BoardReading => r !== null);
      if (heapReadings.length > 0) {
        devs.push({
          name: "esp.heap",
          shown: "ESP32 SRAM & PSRAM",
          bus: "internal-sram",
          kind: "memory",
          state: "running",
          reason: null,
          health: "ok",
          health_reason: null,
          contracts: [],
          listed: true,
          not_answering_for: null,
          readings: heapReadings,
        });
      }

      // 3. Die Thermal Telemetry (`cpu_temp`)
      const tempR = mkReading("cpu_temp", t.temp_c, "°C", parsedLineTelemetry.tempHistory, 80);
      if (tempR) {
        devs.push({
          name: "esp.thermal",
          shown: "SoC Die Thermal",
          bus: "internal-adc",
          kind: "thermal",
          state: "running",
          reason: null,
          health: t.temp_c !== undefined && t.temp_c >= 75 ? "degraded" : "ok",
          health_reason: t.temp_c !== undefined && t.temp_c >= 75 ? "Elevated die temperature" : null,
          contracts: ["thermal/1"],
          listed: true,
          not_answering_for: null,
          readings: [tempR],
        });
      }

      // 4. Radio & Clock (`wifi_rssi`, `cpu_freq_mhz`)
      const radioReadings = [
        mkReading("wifi_rssi", t.wifi_rssi, "dBm", parsedLineTelemetry.rssiHistory),
        mkReading("cpu_freq_mhz", t.cpu_freq_mhz, "MHz", parsedLineTelemetry.cpuFreqHistory),
      ].filter((r): r is BoardReading => r !== null);
      if (radioReadings.length > 0) {
        devs.push({
          name: "esp.radio",
          shown: "Radio & Clock",
          bus: "soc",
          kind: "radio",
          state: "running",
          reason: null,
          health: "ok",
          health_reason: null,
          contracts: [],
          listed: true,
          not_answering_for: null,
          readings: radioReadings,
        });
      }
    }

    // 5. Real Onboard QMI8658 IMU (`roll`, `pitch`, `yaw`, `acceleration.x/y/z`, `angular_rate.x/y/z`, `magnetic_field.x/y/z`)
    if (imuEntries.length > 0) {
      const imuReadings: BoardReading[] = imuEntries.map(([k, v]) => ({
        name: k,
        number: v,
        text: null,
        unit: k.startsWith("acceleration")
          ? "m/s²"
          : k.startsWith("angular_rate")
            ? "rad/s"
            : k.startsWith("magnetic_field")
              ? "µT"
              : "°",
        kind: "imu",
        item: "value",
        low: null,
        high: null,
        warn_low: null,
        warn_high: null,
        settable: false,
        history: parsedLineTelemetry.imuHistories[k] ?? [v],
      }));
      devs.push({
        name: "esp.imu",
        shown: "Onboard IMU (QMI8658)",
        bus: "i2c",
        kind: "imu",
        state: "running",
        reason: null,
        health: "ok",
        health_reason: null,
        contracts: ["imu/1"],
        listed: true,
        not_answering_for: null,
        readings: imuReadings,
      });
    }

    return devs;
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
      setNotice({ tone: "err", text: e instanceof Error ? e.message : String(e) });
    }
  }

  onMount(() => {
    void refreshAll();
  });

  let autoWatchedFor = "";
  $effect(() => {
    const devId = id;
    activeWatchTopic = "";
    tab = "overview";
    clearedLineSeq = 0;
    lastSyncedCfgSeq = -1;
    lastSyncedGraphSeq = -1;
    lastTrackedFrameSeq = -1;
    frameTimestamps = [];
    mcuGraphJson = null;
    livePreviewDataUrl = null;
    livePreviewIsR8 = false;
    streamActive = devId ? (mcuStreamingById.get(devId) ?? false) : false;
    persistedPreview = devId ? (mcuPreviewById.get(devId) ?? null) : null;
    setCameraNote(null);
    legacyFirmwareDetected = false;
    legacyBannerDismissed = false;
    clearLegacyCheck();
  });

  // Auto-start DTR/RTS-safe read-only serial watch on page open so live telemetry streams immediately.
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

  // Auto-scroll console terminal (both Overview and Console tabs) when new serial lines arrive.
  $effect(() => {
    const count = consoleLines.length;
    const activeTab = tab;
    const follow = autoScroll;
    if (!follow || count === 0) return;
    const targetEl = activeTab === "console" ? termEl : activeTab === "overview" ? overviewTermEl : null;
    if (targetEl) {
      queueMicrotask(() => {
        if (targetEl) targetEl.scrollTop = targetEl.scrollHeight;
      });
    }
  });

  async function toggleWatch() {
    if (!activePortPath || busy) return;
    busy = "watch";
    setNotice(null);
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
      setNotice({ tone: "err", text: e instanceof Error ? e.message : String(e) });
    } finally {
      busy = "";
    }
  }

  function armLegacyTimeout(kind: "cfg" | "snap", baselineCfgSeq: number | undefined, baselineFrameSeq: number | undefined) {
    clearLegacyCheck();
    if (!activePortPath) return;
    pendingLegacyCheck = { kind, baselineCfgSeq, baselineFrameSeq };
    legacyTimer = setTimeout(() => {
      legacyTimer = null;
      const active = pendingLegacyCheck;
      if (!active || !activePortPath) return;
      const gotCfg = active.kind === "cfg" && parsedConfig.seq !== undefined && parsedConfig.seq !== active.baselineCfgSeq;
      const gotFrame =
        active.kind === "snap" &&
        parsedCamera.latest?.seq !== undefined &&
        parsedCamera.latest.seq !== active.baselineFrameSeq;
      pendingLegacyCheck = null;
      if (!gotCfg && !gotFrame) {
        legacyFirmwareDetected = true;
        legacyBannerDismissed = false;
      }
    }, 2000);
  }

  async function sendEspCommand(command: string, label?: string): Promise<{ ok: boolean; reply: string }> {
    const trimmed = command.trim();
    if (!trimmed || !activePortPath || sendingCmd) return { ok: false, reply: "" };

    const upper = trimmed.toUpperCase();
    const isCfgCmd = upper === "GET CFG" || upper.startsWith("GET CFG ");
    const isSnapCmd = upper === "SNAP" || upper.startsWith("SNAP ");
    const baselineCfgSeq = parsedConfig.seq;
    const baselineFrameSeq = parsedCamera.latest?.seq;

    if (isCfgCmd) armLegacyTimeout("cfg", baselineCfgSeq, baselineFrameSeq);
    else if (isSnapCmd) armLegacyTimeout("snap", baselineCfgSeq, baselineFrameSeq);

    sendingCmd = true;
    breadcrumb(`esp.command ${espDeviceKey || activePortPath}: ${trimmed}`);
    try {
      const res = await call<EspCommandResult | string | null>("esp.command", {
        ...targetSelector(),
        command: trimmed,
      });
      const reply =
        typeof res === "string"
          ? res
          : res?.output || res?.response || res?.echo || (res?.lines?.length ? res.lines.join(" | ") : "");

      // Check if direct command reply already proves full-v2/v3 firmware responded.
      if (isCfgCmd && /(\[CFG\]|\{|mode=|family=|threshold=|\bOK\b)/i.test(reply)) {
        clearLegacyCheck();
        legacyFirmwareDetected = false;
      } else if (isSnapCmd && /(\[FRAME\]|b64=|data:image|\bOK\b)/i.test(reply)) {
        clearLegacyCheck();
        legacyFirmwareDetected = false;
      }

      const graphInReply = extractGraphJsonFromText(reply);
      if (graphInReply) {
        mcuGraphJson = graphInReply;
      }

      setNotice({ tone: "ok", text: `${label ?? trimmed}: ${reply || "Sent"}` });
      return { ok: true, reply };
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setNotice({ tone: "err", text: `${label ?? trimmed} failed: ${msg}` });
      return { ok: false, reply: msg };
    } finally {
      sendingCmd = false;
    }
  }

  async function syncMcuGraph() {
    if (!activePortPath) return;
    const res = await sendEspCommand("GET GRAPH", "Sync MCU Graph");
    if (res.ok) {
      const extracted = extractGraphJsonFromText(res.reply);
      if (extracted) {
        mcuGraphJson = extracted;
      }
    }
  }

  async function applyMcuGraph(graphJson: string) {
    if (!activePortPath) return;
    let compact = graphJson.trim();
    try {
      compact = JSON.stringify(JSON.parse(compact));
    } catch {
      compact = compact.replace(/\s+/g, " ");
    }
    const res = await sendEspCommand(`SET GRAPH ${compact}`, "Apply MCU Graph");
    if (res.ok) {
      mcuGraphJson = compact;
    }
  }

  async function toggleCameraStream() {
    const next = !streamActive;
    const cmd = next ? `STREAM ON ${streamFpsTarget}` : "STREAM OFF";
    if (!next) manualStopAt = Date.now();
    const res = await sendEspCommand(cmd, next ? "Stream started" : "Stream stopped");
    if (res.ok) {
      streamActive = next;
      if (persistKey) mcuStreamingById.set(persistKey, next);
      if (!next) {
        manualStopAt = Date.now();
      }
    }
  }

  async function saveCameraSnapshot() {
    const dataUrl = effectivePreviewUrl ?? (parsedCamera.latest?.r8B64 && r8CanvasEl ? r8CanvasEl.toDataURL("image/png") : parsedCamera.latest?.dataUrl);
    if (!dataUrl || savingSnapshot) return;
    savingSnapshot = true;
    setCameraNote(null);
    const ext = dataUrl.startsWith("data:image/png") ? "png" : "jpg";
    const filename = `atlas-mcu-${(espDeviceKey || "esp32").replace(/[^a-z0-9-_]+/gi, "_")}-${Date.now()}.${ext}`;
    try {
      if (!IS_WEB_MODE) {
        const res = await call<{ path: string; display_path?: string; bytes: number }>("camera.snapshot.save", {
          filename,
          data_base64: dataUrl,
        });
        setCameraNote({
          tone: "ok",
          text: `Saved snapshot to ${res.display_path || res.path} (${(res.bytes / 1024).toFixed(1)} KB)`,
        });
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
        setCameraNote({ tone: "ok", text: `Downloaded snapshot ${filename}` });
      }
    } catch (e) {
      setCameraNote({ tone: "err", text: e instanceof Error ? e.message : String(e) });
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
    setNotice({ tone: "info", text: `Probing chip on ${activePortPath}…` });
    tab = "firmware";
    try {
      await call("esp.probe", { ...targetSelector(), baud });
      setNotice({ tone: "ok", text: `Probe queued for ${activePortPath}; results update automatically below.` });
    } catch (e) {
      setNotice({ tone: "err", text: e instanceof Error ? e.message : String(e) });
    } finally {
      busy = "";
    }
  }

  async function pickLocalFirmware() {
    setNotice(null);
    try {
      const picked = await call<{ path: string; name: string; size: number; kind: "bin" | "manifest" } | null>("esp.pick_firmware");
      if (picked) {
        pickedFile = picked;
        selectedProfile = "";
      }
    } catch (e) {
      setNotice({ tone: "err", text: e instanceof Error ? e.message : String(e) });
    }
  }

  async function runFlash(recover = false) {
    if (!activePortPath || busy) return;
    if (!activeFirmware) {
      setNotice({
        tone: "warn",
        text: "Select a firmware profile or choose a local .bin / flash-manifest.json file first.",
      });
      return;
    }
    busy = recover ? "recover" : "flash";
    lastOpDismissed = "";
    setNotice({ tone: "info", text: `${recover ? "Erase & Recover" : "Flash"} starting on ${activePortPath}…` });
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
      setNotice({ tone: "ok", text: `${recover ? "Recovery" : "Flash"} job started for ${activeFirmware.name}.` });
    } catch (e) {
      setNotice({ tone: "err", text: e instanceof Error ? e.message : String(e) });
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
  <div class="mcu-workspace" data-panel-mcu>
    {#if disabledReason && !busy}
      <Notice tone="warn" text={disabledReason} dismissible={false} />
    {/if}
    {#if legacyFirmwareDetected && !legacyBannerDismissed}
      <div class="legacy-banner" role="alert" data-legacy-firmware-banner>
        <Icon name="bolt" />
        <div class="legacy-text">
          <b>Legacy firmware detected</b> — hold <b>BOOT</b> + tap <b>RESET</b> to flash <code>full-v3</code>
        </div>
        <button
          type="button"
          class="btn sm pri"
          onclick={() => {
            tab = "firmware";
          }}
        >
          <Icon name="drive" />Open Firmware Flasher
        </button>
        <button
          type="button"
          class="btn sm quiet"
          aria-label="Dismiss legacy firmware warning"
          onclick={() => (legacyBannerDismissed = true)}
        >
          <Icon name="x" />
        </button>
      </div>
    {/if}
    {#if notice}
      <Notice tone={notice.tone} text={notice.text} ondismiss={() => setNotice(null)} />
    {/if}
    {#if lastOp?.error && lastOpDismissed !== lastOp.op}
      <Notice
        tone="err"
        text={`${lastOp.kind} failed: ${lastOp.error}${lastOp.needs_manual_boot ? " — Hold BOOT, tap RESET, release BOOT, and retry." : ""}`}
        ondismiss={() => (lastOpDismissed = lastOp.op)}
      />
    {/if}

    {#if tab === "overview"}
      <!-- Overview Tab: Crisp Live Vitals + Chip Identity Badges + Full-Height Live Serial Console -->
      <div class="mcu-overview-pane">
        <section class="panel mcu-block" data-panel="mcu-vitals">
          <div class="ph">
            <h2>MCU Telemetry &amp; Vitals</h2>
            {#if telemetry?.board}
              <span class="chip neu mono">{telemetry.board}</span>
            {/if}
            <span class="chip {online ? 'ok' : 'neu'} mono">
              {online ? (watching ? "Live USB-Serial" : "Connected") : "Disconnected"}
            </span>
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

          <!-- Compact Chip Identity Badges Strip (no redundant tab-jump buttons) -->
          <div class="mcu-id-bar mono" data-panel="mcu-connection">
            <span class="id-badge"><span class="faint">Chip</span><b>{detectedChip.split(" · ")[0]}</b></span>
            <span class="id-badge"><span class="faint">FW</span><b>{telemetry?.fw ?? "—"}</b></span>
            <span class="id-badge"><span class="faint">Port</span><b>{activePortPath || "—"}</b></span>
            <span class="id-badge"><span class="faint">USB</span><b>{matchedPort ? formatUsbId(matchedPort.vid, matchedPort.pid) : "—"}</b></span>
            {#if telemetry?.board}
              <span class="id-badge"><span class="faint">Board</span><b>{telemetry.board}</b></span>
            {/if}
            {#if lastOp?.board?.flash_size || telemetry?.psram_free_bytes !== undefined}
              <span class="id-badge">
                <span class="faint">{lastOp?.board?.flash_size ? "Flash" : "PSRAM"}</span>
                <b>{lastOp?.board?.flash_size ?? fmtKib(telemetry?.psram_free_bytes)}</b>
              </span>
            {/if}
            {#if hasMcuImu}
              <span class="chip ok mono">IMU live</span>
            {/if}
          </div>

          {#if needsRomRecovery}
            <div style="padding:0 12px 10px" data-rom-recovery>
              <div class="note warn" style="display:flex;align-items:center;gap: 6px;flex-wrap:wrap">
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

        <!-- Full-Height Live Serial Console Stream -->
        <section class="panel fill mcu-overview-console" data-panel="mcu-overview-console">
          <div class="ph mcu-console-ph">
            <h2>Live Serial Console</h2>
            <span class="chip neu mono">{consoleLines.length} lines</span>
            <button
              type="button"
              class="chip-toggle mono"
              class:on={showRawFrames}
              aria-pressed={showRawFrames}
              data-toggle-raw-frame
              onclick={() => (showRawFrames = !showRawFrames)}
            >
              <span>Show raw [FRAME]</span>
              {#if !showRawFrames && hiddenFrameCount > 0}
                <span class="hidden-cnt">{hiddenFrameCount} hidden</span>
              {/if}
            </button>
            <label class="auto-scroll-lbl">
              <input type="checkbox" bind:checked={autoScroll} />
              <span class="faint">Auto-scroll</span>
            </label>
            <span class="grow"></span>
            <button
              type="button"
              class="btn sm quiet"
              disabled={visibleLines.length === 0}
              onclick={() => (clearedLineSeq = lines[lines.length - 1]?.seq ?? clearedLineSeq)}
            >Clear</button>
          </div>
          <div class="term mcu-term-fill" bind:this={overviewTermEl}>
            {#each consoleLines as ln, idx (`ov:${ln.seq}:${idx}`)}
              <div>{ln.line}</div>
            {:else}
              <div class="faint">
                {#if !showRawFrames && hiddenFrameCount > 0}
                  {hiddenFrameCount} raw [FRAME] {hiddenFrameCount === 1 ? "line" : "lines"} hidden — toggle "Show raw [FRAME]" above to inspect payloads.
                {:else}
                  {watching ? `Listening on ${activePortPath} (${baud} baud)…` : 'Click "Start watching" to stream live [MCU] telemetry.'}
                {/if}
              </div>
            {/each}
          </div>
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
              placeholder="Send serial command (e.g. GET CFG, GET GRAPH, SNAP, STREAM ON 4)…"
            />
            <button type="submit" class="btn sm pri" disabled={!activePortPath || sendingCmd || !cmdInput.trim()}>
              <Icon name="terminal" />{sendingCmd ? "Sending…" : "Send"}
            </button>
          </form>
        </section>
      </div>
    {:else if tab === "pipelines"}
      <!-- Pipelines Tab: Reuses shared `PipelinesWorkspace.svelte` in MCU Graph Mode + Live ESP32 Frame Preview -->
      <div class="mcu-fill-pane" data-panel="mcu-pipelines">
        <PipelinesWorkspace
          boardId={espDeviceKey || id || "esp32"}
          boardName={device ? nameOf(device) : matchedPort?.product ?? "ESP32 MCU"}
          {online}
          hardware={mcuHardwareDevices}
          mcuMode={true}
          {mcuGraphJson}
          mcuPreviewUrl={effectivePreviewUrl}
          {mcuPreviewInfo}
          onMcuApplyGraph={applyMcuGraph}
          onMcuSyncGraph={syncMcuGraph}
        />
      </div>
    {:else if tab === "cameras"}
      <!-- Cameras Tab: Full Camera Studio Viewport (matching Raze CamerasWorkspace framing) + Grouped Studio Sidebar -->
      <div class="cam-workspace" data-panel="mcu-cameras">
        <section class="panel fill cam-main" style="min-height:0">
          <div class="cam-ph">
            <!-- Group 1: Camera Identity & Live Dot -->
            <div class="cam-ph-group cam-ph-left">
              <span
                class="dot {streamActive || measuredStreamFps > 0 ? 'ok pulse' : effectivePreviewUrl ? 'ok' : online ? 'info' : 'off'}"
                title={streamActive ? "Live MCU camera stream" : "Camera standby"}
              ></span>
              <h2 style="margin:0;font-size:12.5px">{parsedConfig.camera || "MCU Camera"}</h2>
              <span class="chip neu mono">{detectedChip.split(" · ")[0]}</span>
            </div>

            <!-- Group 2: Real Measured FPS · Resolution · Format · Tags · Frame Count -->
            <div class="cam-ph-group cam-ph-telemetry">
              <span class="chip {measuredStreamFps > 0 ? 'ok' : streamActive ? 'info' : 'neu'} mono" data-mcu-measured-fps>
                {#if measuredStreamFps > 0}
                  {measuredStreamFps.toFixed(1)} fps
                {:else if streamActive}
                  Streaming · 0.0 fps
                {:else}
                  Standby
                {/if}
              </span>
              {#if parsedCamera.latest?.width && parsedCamera.latest?.height}
                <span class="chip neu mono">{parsedCamera.latest.width}×{parsedCamera.latest.height}</span>
              {/if}
              {#if parsedCamera.latest?.format}
                <span class="chip info mono">{parsedCamera.latest.format}</span>
              {/if}
              {#if parsedCamera.latest?.tags !== undefined}
                <span class="chip neu mono">{parsedCamera.latest.tags} {parsedCamera.latest.tags === 1 ? "tag" : "tags"}</span>
              {/if}
              {#if parsedCamera.frameCount > 0}
                <span class="chip neu mono">{parsedCamera.frameCount} {parsedCamera.frameCount === 1 ? "frame" : "frames"}</span>
              {/if}
            </div>

            <!-- Group 3: Capture | Start/Stop Stream | Snapshot -->
            <div class="cam-ph-group cam-ph-acts">
              <button
                type="button"
                class="btn sm"
                disabled={!activePortPath || sendingCmd}
                onclick={() => void sendEspCommand("SNAP", "Capture Frame")}
              >
                <Icon name="camera" />Capture (SNAP)
              </button>
              <button
                type="button"
                class="btn sm {streamActive ? 'danger' : 'pri'}"
                disabled={!activePortPath || sendingCmd}
                data-mcu-stream-toggle
                onclick={toggleCameraStream}
              >
                <Icon name={streamActive ? "stop" : "play"} />{streamActive ? "Stop Stream" : "Start Stream"}
              </button>
              <button
                type="button"
                class="btn sm quiet"
                disabled={!effectivePreviewUrl || savingSnapshot}
                onclick={saveCameraSnapshot}
              >
                <Icon name="download" />{savingSnapshot ? "Saving…" : "Snapshot"}
              </button>
            </div>
          </div>

          <div class="cam-stage">
            {#if parsedCamera.latest?.r8B64 && parsedCamera.latest.width && parsedCamera.latest.height}
              <canvas
                bind:this={r8CanvasEl}
                class="cam-viewport cam-r8-canvas"
                aria-label="Live MCU grayscale camera frame"
              ></canvas>
            {:else if effectivePreviewUrl}
              <img
                class="cam-viewport"
                class:cam-r8-canvas={effectivePreviewIsR8}
                src={effectivePreviewUrl}
                alt="Live MCU camera frame"
              />
            {:else if parsedCamera.latest}
              <div class="cam-meta-preview">
                <div class="cam-meta-badge"><Icon name="camera" sm={false} /></div>
                <b>Live Frame Metadata Received (No image payload in line)</b>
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
                    <span class="faint">Measured FPS</span>
                    <b>{measuredStreamFps > 0 ? `${measuredStreamFps.toFixed(1)} fps` : "—"}</b>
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
                <div style="font-weight:600;color:var(--fg)">No live frames received yet</div>
                <div class="faint" style="font-size:11px;max-width:340px">
                  Click <b>Capture (SNAP)</b> or <b>Start Stream</b> to request live JPEG or R8 frames from the MCU sensor over USB serial.
                </div>
                <div style="display:flex;gap:6px;margin-top:4px">
                  <button
                    type="button"
                    class="btn sm pri"
                    disabled={!activePortPath || sendingCmd}
                    onclick={() => void sendEspCommand("SNAP", "Capture Frame")}
                  >
                    <Icon name="camera" />Capture (SNAP)
                  </button>
                  <button
                    type="button"
                    class="btn sm quiet"
                    disabled={!activePortPath || sendingCmd}
                    onclick={() => void sendEspCommand("GET CFG", "Sync Config")}
                  >
                    <Icon name="retry" />Sync Config (GET CFG)
                  </button>
                </div>
              </div>
            {/if}
          </div>

          <div class="cam-foot mono faint">
            <span>Source: {detectedChip.split(" · ")[0]} ({activePortPath || "unplugged"})</span>
            {#if parsedConfig.camera}
              <span>· {parsedConfig.camera}</span>
            {/if}
            <span class="sp"></span>
            {#if parsedCamera.latest}
              <span>
                Frame #{parsedCamera.latest.seq}
                {parsedCamera.latest.width && parsedCamera.latest.height ? ` · ${parsedCamera.latest.width}×${parsedCamera.latest.height}` : ""}
                {parsedCamera.latest.format ? ` · ${parsedCamera.latest.format}` : ""}
                {measuredStreamFps > 0 ? ` · ${measuredStreamFps.toFixed(1)} fps` : ""}
                {parsedCamera.latest.tags !== undefined ? ` · ${parsedCamera.latest.tags} tags` : ""}
              </span>
            {:else if persistedPreview?.info}
              <span>Cached preview · {persistedPreview.info}</span>
            {:else}
              <span>Waiting for [FRAME] stream</span>
            {/if}
          </div>
        </section>

        <!-- Grouped Camera & Sensor Studio Controls Sidebar (mirrors Raze CamerasWorkspace) -->
        <aside class="panel fill cam-side" style="min-height:0">
          <div class="ph cam-side-ph">
            <h2>Camera &amp; Sensor Studio</h2>
            <span class="sp"></span>
            <button
              type="button"
              class="btn sm quiet"
              disabled={!activePortPath || sendingCmd}
              onclick={() => void sendEspCommand("GET CFG", "Sync Config")}
            >
              <Icon name="retry" />GET CFG
            </button>
          </div>
          <div class="pb ctl-scroll">
            {#if cameraNote}
              <Notice tone={cameraNote.tone} text={cameraNote.text} ondismiss={() => setCameraNote(null)} />
            {/if}

            <!-- Group 1: Capture & Stream -->
            <details class="grp-fold" open>
              <summary class="grp-sum">
                <span class="fold-chev" aria-hidden="true">▸</span>
                <Icon name="gauge" />
                <span>Capture &amp; Stream</span>
              </summary>
              <div class="grp-body">
                <label class="row-sel">
                  <span>Resolution</span>
                  <select
                    class="sel mono cam-mini-sel"
                    aria-label="Camera resolution"
                    bind:value={camRes}
                    disabled={!activePortPath || sendingCmd}
                    onchange={() => void sendEspCommand(`SET res=${camRes}`, "Set Resolution")}
                  >
                    <option value="qqvga">160×120 (QQVGA)</option>
                    <option value="qvga">320×240 (QVGA)</option>
                    <option value="vga">640×480 (VGA)</option>
                    <option value="svga">800×600 (SVGA)</option>
                  </select>
                </label>

                <label class="row-sel">
                  <span>Stream FPS Target</span>
                  <select
                    class="sel mono cam-mini-sel"
                    aria-label="Stream FPS target"
                    bind:value={streamFpsTarget}
                    disabled={!activePortPath || sendingCmd}
                    onchange={() => {
                      if (streamActive) void sendEspCommand(`STREAM ON ${streamFpsTarget}`, `Stream ${streamFpsTarget} fps`);
                    }}
                  >
                    <option value={1}>1 fps</option>
                    <option value={2}>2 fps</option>
                    <option value={4}>4 fps</option>
                    <option value={8}>8 fps</option>
                    <option value={15}>15 fps</option>
                  </select>
                </label>

                <div class="ctl-card">
                  <div class="slider-top">
                    <span class="faint">JPEG Quality</span>
                    <b class="mono">{camQuality}</b>
                  </div>
                  <input
                    type="range"
                    min="10"
                    max="63"
                    step="1"
                    aria-label="JPEG quality"
                    bind:value={camQuality}
                    disabled={!activePortPath || sendingCmd}
                    onchange={() => void sendEspCommand(`SET quality=${camQuality}`, "Set JPEG Quality")}
                  />
                </div>
              </div>
            </details>

            <!-- Group 2: Exposure & Gain -->
            <details class="grp-fold" open>
              <summary class="grp-sum">
                <span class="fold-chev" aria-hidden="true">▸</span>
                <Icon name="sun" />
                <span>Exposure &amp; Gain</span>
              </summary>
              <div class="grp-body">
                <label class="chk-row">
                  <input
                    type="checkbox"
                    bind:checked={camAutoExposure}
                    disabled={!activePortPath || sendingCmd}
                    onchange={() => void sendEspCommand(`SET ae=${camAutoExposure ? 1 : 0}`, "Auto Exposure")}
                  />
                  <span>Auto Exposure (AEC)</span>
                </label>

                <div class="ctl-card">
                  <div class="slider-top">
                    <span class="faint">Manual Exposure</span>
                    <b class="mono">{camExposure}</b>
                  </div>
                  <input
                    type="range"
                    min="10"
                    max="1200"
                    step="10"
                    aria-label="Manual exposure"
                    bind:value={camExposure}
                    disabled={!activePortPath || sendingCmd || camAutoExposure}
                    onchange={() => void sendEspCommand(`SET exposure=${camExposure}`, "Set Exposure")}
                  />
                </div>

                <div class="ctl-card">
                  <div class="slider-top">
                    <span class="faint">Sensor Gain</span>
                    <b class="mono">{camGain}</b>
                  </div>
                  <input
                    type="range"
                    min="0"
                    max="30"
                    step="1"
                    aria-label="Sensor gain"
                    bind:value={camGain}
                    disabled={!activePortPath || sendingCmd}
                    onchange={() => void sendEspCommand(`SET gain=${camGain}`, "Set Gain")}
                  />
                </div>

                <div class="ctl-card">
                  <div class="slider-top">
                    <span class="faint">Brightness</span>
                    <b class="mono">{camBrightness > 0 ? `+${camBrightness}` : camBrightness}</b>
                  </div>
                  <input
                    type="range"
                    min="-2"
                    max="2"
                    step="1"
                    aria-label="Brightness"
                    bind:value={camBrightness}
                    disabled={!activePortPath || sendingCmd}
                    onchange={() => void sendEspCommand(`SET brightness=${camBrightness}`, "Set Brightness")}
                  />
                </div>

                <div class="ctl-card">
                  <div class="slider-top">
                    <span class="faint">Contrast</span>
                    <b class="mono">{camContrast > 0 ? `+${camContrast}` : camContrast}</b>
                  </div>
                  <input
                    type="range"
                    min="-2"
                    max="2"
                    step="1"
                    aria-label="Contrast"
                    bind:value={camContrast}
                    disabled={!activePortPath || sendingCmd}
                    onchange={() => void sendEspCommand(`SET contrast=${camContrast}`, "Set Contrast")}
                  />
                </div>
              </div>
            </details>

            <!-- Group 3: Orientation & Geometry -->
            <details class="grp-fold" open>
              <summary class="grp-sum">
                <span class="fold-chev" aria-hidden="true">▸</span>
                <Icon name="move" />
                <span>Orientation &amp; Geometry</span>
              </summary>
              <div class="grp-body">
                <label class="chk-row">
                  <input
                    type="checkbox"
                    bind:checked={camHMirror}
                    disabled={!activePortPath || sendingCmd}
                    onchange={() => void sendEspCommand(`SET hmirror=${camHMirror ? 1 : 0}`, "Horizontal Mirror")}
                  />
                  <span>Horizontal Mirror (hmirror)</span>
                </label>
                <label class="chk-row">
                  <input
                    type="checkbox"
                    bind:checked={camVFlip}
                    disabled={!activePortPath || sendingCmd}
                    onchange={() => void sendEspCommand(`SET vflip=${camVFlip ? 1 : 0}`, "Vertical Flip")}
                  />
                  <span>Vertical Flip (vflip)</span>
                </label>
              </div>
            </details>

            <!-- Group 4: Status LED -->
            <details class="grp-fold">
              <summary class="grp-sum">
                <span class="fold-chev" aria-hidden="true">▸</span>
                <Icon name="locate" />
                <span>Onboard Status LED</span>
              </summary>
              <div class="grp-body">
                <div style="display:flex;gap:5px;flex-wrap:wrap">
                  <button type="button" class="btn sm" disabled={!activePortPath || sendingCmd} onclick={() => void sendEspCommand("SET led=0,180,220", "LED Cyan")}>Cyan</button>
                  <button type="button" class="btn sm" disabled={!activePortPath || sendingCmd} onclick={() => void sendEspCommand("SET led=220,30,45", "LED Crimson")}>Crimson</button>
                  <button type="button" class="btn sm" disabled={!activePortPath || sendingCmd} onclick={() => void sendEspCommand("SET led=40,210,90", "LED Green")}>Green</button>
                  <button type="button" class="btn sm quiet" disabled={!activePortPath || sendingCmd} onclick={() => void sendEspCommand("SET led=0,0,0", "LED Off")}>Off</button>
                </div>
                <div style="display:flex;gap:6px;align-items:center">
                  <input
                    class="inp mono"
                    style="flex:1;height:24px"
                    aria-label="LED RGB values"
                    placeholder="r,g,b"
                    bind:value={cfgLedRgb}
                  />
                  <button
                    type="button"
                    class="btn sm pri"
                    disabled={!activePortPath || sendingCmd}
                    onclick={() => void sendEspCommand(`SET led=${cfgLedRgb.trim() || "0,180,220"}`, "Set LED RGB")}
                  >Set</button>
                </div>
              </div>
            </details>
          </div>
        </aside>
      </div>
    {:else if tab === "hardware"}
      <!-- Hardware Tab: Reuses shared `HardwareCharts.svelte` with 60-sample rolling ESP32 telemetry buffers -->
      <div class="mcu-fill-pane" data-panel="mcu-hardware">
        <div class="led-strip">
          <Icon name="locate" />
          <b>Status LED</b>
          {#if telemetry?.led}
            <span class="chip info mono">RGB({telemetry.led})</span>
          {/if}
          <span class="sp"></span>
          <button type="button" class="btn sm" disabled={!activePortPath || sendingCmd} onclick={() => void sendEspCommand("SET led=0,180,220", "LED Cyan")}>Cyan</button>
          <button type="button" class="btn sm" disabled={!activePortPath || sendingCmd} onclick={() => void sendEspCommand("SET led=220,30,45", "LED Crimson")}>Crimson</button>
          <button type="button" class="btn sm" disabled={!activePortPath || sendingCmd} onclick={() => void sendEspCommand("SET led=40,210,90", "LED Green")}>Green</button>
          <button type="button" class="btn sm quiet" disabled={!activePortPath || sendingCmd} onclick={() => void sendEspCommand("SET led=0,0,0", "LED Off")}>Off</button>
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
            onclick={() => void sendEspCommand(`SET led=${cfgLedRgb.trim() || "0,180,220"}`, "Set LED RGB")}
          ><Icon name="sun" />Set RGB</button>
        </div>

        <HardwareCharts
          boardId={espDeviceKey || id}
          isRaze={false}
          {online}
          hardware={mcuHardwareDevices}
          actions={[]}
          showImu={hasMcuImu}
          showRing={false}
          showUsbPower={false}
          showBoardControls={false}
          emptyText="Connect to the ESP32-S3 over USB serial to stream live MCU hardware telemetry."
        />
      </div>
    {:else if tab === "console"}
      <!-- Console Tab: Live Serial Console + `[FRAME]` Noise Filter + Auto-Scroll + Command Input Bar -->
      <section class="panel fill" style="min-height:0" data-panel="mcu-console">
        <div class="mcu-bar">
          <span class="faint">Baud</span>
          <select class="sel" bind:value={baud} disabled={watching}>
            <option value={115200}>115200</option>
            <option value={460800}>460800</option>
            <option value={921600}>921600</option>
          </select>
          {#if consoleLines.length > 0}
            <span class="chip neu mono">{consoleLines.length} lines</span>
          {/if}
          <button
            type="button"
            class="chip-toggle mono"
            class:on={showRawFrames}
            aria-pressed={showRawFrames}
            data-toggle-raw-frame
            onclick={() => (showRawFrames = !showRawFrames)}
          >
            <span>Show raw [FRAME]</span>
            {#if !showRawFrames && hiddenFrameCount > 0}
              <span class="hidden-cnt">{hiddenFrameCount} hidden</span>
            {/if}
          </button>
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
          {#each consoleLines as ln, idx (`ln:${ln.seq}:${idx}`)}
            <div>{ln.line}</div>
          {:else}
            <div class="faint">
              {#if watch?.error}
                Watch error: {watch.error}
              {:else if !showRawFrames && hiddenFrameCount > 0}
                {hiddenFrameCount} raw [FRAME] {hiddenFrameCount === 1 ? "line" : "lines"} hidden — toggle "Show raw [FRAME]" above to inspect payloads.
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
            placeholder="Send serial command via esp.command (e.g. GET CFG, GET GRAPH, SNAP, SET mode=tag)…"
          />
          <button
            type="button"
            class="btn sm quiet"
            disabled={!activePortPath || sendingCmd}
            onclick={() => void sendEspCommand("GET CFG", "GET CFG")}
          >GET CFG</button>
          <button
            type="button"
            class="btn sm quiet"
            disabled={!activePortPath || sendingCmd}
            onclick={() => void sendEspCommand("SNAP", "SNAP")}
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
          <div class="pb" style="display:flex;flex-direction:column;gap: 6px">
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
    border-radius: var(--r);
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
  .mcu-fill-pane {
    flex: 1;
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
    gap: 6px;
    padding-right: 2px;
  }
  .mcu-overview-pane {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow: hidden;
  }
  .mcu-block {
    flex: none;
  }
  .mcu-id-bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    padding: 7px 12px;
    border-top: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11px;
  }
  .id-badge {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 7px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg);
  }
  .mcu-overview-console {
    flex: 1;
    min-height: 160px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .mcu-console-ph {
    flex: none;
    flex-wrap: wrap;
    gap: 6px;
  }
  .mcu-term-fill {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .chip-toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 22px;
    padding: 0 8px;
    border-radius: 999px;
    border: 1px solid var(--glass-border);
    background: var(--inset);
    color: var(--fg-muted);
    font-size: 10.5px;
    font-weight: 600;
    cursor: pointer;
    transition: background 120ms ease, color 120ms ease, border-color 120ms ease;
  }
  .chip-toggle:hover {
    color: var(--fg);
    background: var(--glass-hover);
    border-color: var(--glass-border-strong);
  }
  .chip-toggle:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .chip-toggle.on {
    color: var(--accent-text);
    background: var(--accent-tint);
    border-color: var(--accent);
  }
  .hidden-cnt {
    padding: 0 5px;
    border-radius: 999px;
    background: var(--neutral-bg);
    color: var(--fg-faint);
    font-size: 9.5px;
    font-weight: 600;
  }
  .legacy-banner {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-radius: var(--r);
    border: 1px solid var(--warn-fg);
    background: var(--inset);
    color: var(--warn-fg);
    font-size: 11.5px;
    flex-wrap: wrap;
    flex: none;
  }
  .legacy-text {
    flex: 1;
    min-width: 220px;
    color: var(--fg);
  }
  .led-strip {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    padding: 6px 10px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
    flex: none;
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
  .slider-top {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
  }

  /* Camera Studio layout (mirrors Raze CamerasWorkspace.svelte) */
  .cam-workspace {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 310px;
    grid-template-rows: minmax(0, 1fr);
    gap: 6px;
    overflow: hidden;
  }
  @media (max-width: 980px) {
    .cam-workspace {
      grid-template-columns: 1fr;
      grid-template-rows: minmax(220px, 1fr) minmax(240px, 0.9fr);
      overflow-y: auto;
    }
  }
  .cam-main,
  .cam-side {
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .cam-ph {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    padding: 6px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex: none;
  }
  .cam-ph-group {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex-wrap: wrap;
  }
  .cam-side-ph {
    flex: none;
  }
  .ctl-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  .grp-fold {
    border: 1px solid var(--hairline);
    border-radius: var(--r);
    background: var(--inset);
    overflow: hidden;
    flex: none;
    transition: border-color 140ms ease;
  }
  .grp-fold:hover {
    border-color: var(--glass-border-strong);
  }
  .grp-sum {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 10px;
    background: var(--glass);
    font-size: 11.5px;
    font-weight: 600;
    color: var(--fg);
    cursor: pointer;
    user-select: none;
    list-style: none;
    transition: background 120ms ease, color 120ms ease;
  }
  .grp-sum:hover {
    background: var(--glass-hover);
  }
  .grp-sum:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .grp-sum::-webkit-details-marker {
    display: none;
  }
  .fold-chev {
    font-size: 10px;
    color: var(--fg-faint);
    transition: transform 120ms ease, color 120ms ease;
  }
  .grp-fold[open] .fold-chev {
    transform: rotate(90deg);
    color: var(--accent-text);
  }
  .grp-body {
    padding: 9px 10px;
    border-top: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  .row-sel {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
    color: var(--fg-muted);
  }
  .cam-mini-sel {
    max-width: 156px;
    cursor: pointer;
    transition: border-color 120ms ease, background 120ms ease;
  }
  .cam-mini-sel:hover:not(:disabled) {
    border-color: var(--glass-border-strong);
    background: var(--glass-hover);
  }
  .cam-mini-sel:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .ctl-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    transition: border-color 120ms ease, background 120ms ease, box-shadow 120ms ease;
  }
  .ctl-card:hover {
    border-color: var(--glass-border-strong);
    background: var(--glass-hover);
  }
  .ctl-card:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent-tint);
  }
  .ctl-card input[type="range"] {
    width: 100%;
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }
  .ctl-card input[type="range"]:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }
  .ctl-card input[type="range"]:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    border-radius: 3px;
  }
  .chk-row {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 6px 9px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11px;
    color: var(--fg);
    cursor: pointer;
    transition: border-color 120ms ease, background 120ms ease;
  }
  .chk-row:hover {
    border-color: var(--glass-border-strong);
    background: var(--glass-hover);
  }
  .chk-row:focus-within {
    border-color: var(--accent);
  }
  .chk-row input[type="checkbox"] {
    accent-color: var(--accent);
    cursor: pointer;
  }
  .cam-workspace :global(.btn:hover:not(:disabled)) {
    border-color: var(--glass-border-strong);
    filter: brightness(1.06);
  }
  .cam-workspace :global(.btn:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .cam-stage {
    flex: 1;
    min-height: 150px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--bg);
    overflow: hidden;
    position: relative;
  }
  .cam-viewport {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
    background: #000;
    image-rendering: auto;
  }
  .cam-r8-canvas {
    image-rendering: pixelated;
  }
  .cam-meta-preview {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 20px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--glass);
    max-width: 560px;
    width: 100%;
    text-align: center;
  }
  .cam-meta-badge {
    width: 40px;
    height: 40px;
    border-radius: var(--r);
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

  /* Console & Firmware */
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
    gap: 8px;
  }
  .flash-explainer {
    padding: 10px 12px;
    border-radius: var(--r);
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
    gap: 6px;
  }
  .flash-card {
    padding: 10px 12px;
    border-radius: var(--r);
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
    gap: 6px;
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
    border-radius: var(--r);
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
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
  }
  .sp {
    flex: 1;
  }
</style>
