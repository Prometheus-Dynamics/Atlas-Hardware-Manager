<script lang="ts">
  // Live F6 SystemCore controller screen:
  // - Honest state presentation when Orion is not installed (clean setup card, zero dimmed fake data)
  // - Unified Raze-style tabbed workspace once Orion is live:
  //   Overview · Hardware · CAN Bus · Orion & NT4 · Logs · Updates
  // - Live 1.5 s Lemnos hardware polling with sparklines, CAN bus telemetry, and globally unique `{#each}` keys
  import { untrack } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon, { type IconName } from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import Notice from "../ui/Notice.svelte";
  import Spark from "../ui/Spark.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import { app, breadcrumb, inventory } from "../stores/app.svelte";
  import { prefs, setPref } from "../stores/prefs.svelte";
  import { nameOf, stateOf } from "../devices/state";
  import { eventTime } from "../ui/format";
  import {
    getBoardHostname,
    getBoardNt4,
    joinRules,
    parseTeamFromServer,
    resetBoardNt4,
    setBoardHostname,
    setBoardNt4,
    splitRules,
    teamToServer,
    type HostnameInfo,
    type Nt4Config,
  } from "../board/nt4";

  let { id }: { id: string } = $props();

  type ProductOffer = {
    name: string;
    version: string;
    installed_version: string | null;
    offer: "install" | "update" | "current";
    description: string | null;
  };
  type BehindBoard = {
    port: string;
    serial: string | null;
    models: string[];
  };
  type ResourceItem = { name: string; kind: string; state: string } | string;
  type HardwareReading = {
    name: string;
    number: number | null;
    text: string | null;
    unit: string | null;
  };
  type HardwareDevice = {
    name: string;
    shown: string;
    kind: string | null;
    bus?: string | null;
    state: string | null;
    health: string | null;
    contracts?: string[];
    readings: HardwareReading[];
  };
  type ControllerStatus = {
    id: string;
    host: string;
    orion_installed: boolean;
    orion_version: string | null;
    orion_reachable: boolean;
    gateway: boolean;
    node: { name: string; state: string | null; clock: string | null; recovery_why: string | null } | null;
    resources: ResourceItem[];
    products: ProductOffer[];
    boards_behind: BehindBoard[];
    hardware?: HardwareDevice[];
    ssh_error: string | null;
  };

  type ScTab = "overview" | "hardware" | "can" | "orion" | "logs" | "updates";
  const TABS: { id: ScTab; label: string; icon: IconName }[] = [
    { id: "overview", label: "Overview", icon: "chip" },
    { id: "hardware", label: "Hardware", icon: "activity" },
    { id: "can", label: "CAN Bus", icon: "gauge" },
    { id: "orion", label: "Orion & NT4", icon: "link" },
    { id: "logs", label: "Logs", icon: "log" },
    { id: "updates", label: "Updates", icon: "download" },
  ];

  const device = $derived(inventory().devices.find((d) => d.id === id));
  const word = $derived(device ? stateOf(device) : undefined);
  const teamNum = $derived(device?.identity.attributes["team"] ?? device?.serial ?? id.split(":")[1] ?? "—");
  const orionTargetId = $derived(device?.orion_id || id);

  let tab = $state<ScTab>("overview");
  let status = $state<ControllerStatus | null>(null);
  let liveHardware = $state<HardwareDevice[]>([]);
  let hwLastTs = $state<number>(0);
  let cpuHist = $state<number[]>([]);
  let tempHist = $state<number[]>([]);
  let memHist = $state<number[]>([]);
  let storageHist = $state<number[]>([]);
  let canActivityHist = $state<number[]>([]);
  let canErrHist = $state<number[]>([]);
  let lastCanTotalPackets = -1;
  let loading = $state(false);
  let busy = $state("");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let confirmRemove = $state(false);

  // Optional SSH overrides (leave user blank so Atlas automatically tries systemcore -> admin -> root).
  let sshUser = $state("");
  let sshPassword = $state("");
  let sshKey = $state("");
  let catalogDir = $state("");

  // Orion & NT4 / Hostname live config state (non-reactive guard prevents $effect loops).
  let nt4LoadedFor = "";
  let nt4Loading = $state(false);
  let nt4Saving = $state(false);
  let nt4Unavailable = $state("");
  let nt4State = $state<Nt4Config | null>(null);
  let nt4Team = $state(prefs.defaultTeam);
  let nt4Server = $state(teamToServer(prefs.defaultTeam));
  let nt4Name = $state("");
  let nt4PeriodMs = $state(20);
  let nt4PublishText = $state("lemnos.*, styx.*");
  let nt4AcceptText = $state("robot.*");
  let nt4Note = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  let hostInfo = $state<HostnameInfo | null>(null);
  let hostInput = $state("");
  let hostUnavailable = $state("");
  let hostSaving = $state(false);
  let hostNote = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  // Controller Logs state (safe non-reactive guards prevent infinite retry when RPC unavailable).
  type RootLogEntry = { source: string; unit: string; level: string; text: string };
  let ctrlLogEntries = $state<RootLogEntry[]>([]);
  let ctrlLogFiles = $state<string[]>([]);
  let ctrlLogsFetching = $state(false);
  let ctrlLogsUnavailable = $state("");
  let ctrlLogsFetchedFor = "";
  let ctrlLogsUnsupportedFor = "";
  let logUnit = $state("all");
  let logFilter = $state<"all" | "warn" | "err">("all");
  let logSearch = $state("");
  let logsClearedAtMs = $state(0);
  let copiedLogs = $state(false);

  function fmtReading(r: HardwareReading): string {
    if (r.text !== null && r.text !== undefined) return r.text;
    if (r.number !== null && r.number !== undefined) {
      const n =
        Math.abs(r.number) >= 100
          ? r.number.toFixed(0)
          : Number.isInteger(r.number)
            ? String(r.number)
            : r.number.toFixed(1);
      return r.unit ? `${n} ${r.unit}` : n;
    }
    return "—";
  }

  function fmtBitrate(val: number | null, text: string | null, unit: string | null): string {
    if (text && text.trim()) return text.trim();
    if (val === null || !Number.isFinite(val)) return "—";
    if (val >= 1_000_000) return `${(val / 1_000_000).toFixed(val % 1_000_000 === 0 ? 0 : 2)} Mb/s`;
    if (val >= 1_000) return `${(val / 1_000).toFixed(val % 1_000 === 0 ? 0 : 1)} kb/s`;
    return unit ? `${val} ${unit}` : `${val} b/s`;
  }

  function fmtBytesCompact(val: number | null): string {
    if (val === null || !Number.isFinite(val)) return "—";
    if (val >= 1024 * 1024 * 1024) return `${(val / (1024 * 1024 * 1024)).toFixed(2)} GiB`;
    if (val >= 1024 * 1024) return `${(val / (1024 * 1024)).toFixed(1)} MiB`;
    if (val >= 1024) return `${(val / 1024).toFixed(1)} KiB`;
    return `${Math.round(val)} B`;
  }

  function extractVitals(devs: HardwareDevice[]) {
    const findReading = (
      devPred: (d: HardwareDevice) => boolean,
      names: string[],
      unitHint?: string,
    ): HardwareReading | null => {
      for (const d of devs) {
        if (!devPred(d)) continue;
        for (const n of names) {
          const r = d.readings.find((x) => x.number !== null && x.name.toLowerCase().includes(n));
          if (r && r.number !== null) return r;
        }
        if (unitHint) {
          const r = d.readings.find((x) => x.number !== null && (x.unit ?? "").toLowerCase().includes(unitHint));
          if (r && r.number !== null) return r;
        }
      }
      return null;
    };
    const findNum = (devPred: (d: HardwareDevice) => boolean, names: string[], unitHint?: string): number | null =>
      findReading(devPred, names, unitHint)?.number ?? null;
    const findText = (devPred: (d: HardwareDevice) => boolean, names: string[]): string | null => {
      for (const d of devs) {
        if (!devPred(d)) continue;
        for (const n of names) {
          const r = d.readings.find((x) => x.text !== null && x.name.toLowerCase().includes(n));
          if (r && r.text !== null) return r.text;
        }
      }
      return null;
    };
    const anyDev = () => true;
    const isCpu = (d: HardwareDevice) =>
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("cpu") ||
      (d.contracts ?? []).includes("system.stats/1");
    const isMem = (d: HardwareDevice) =>
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("mem") ||
      (d.contracts ?? []).includes("system.stats/1");
    const isTherm = (d: HardwareDevice) =>
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("therm") ||
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("temp") ||
      (d.contracts ?? []).some((c) => c.startsWith("thermal/"));
    const isStorage = (d: HardwareDevice) =>
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("stor") ||
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("disk") ||
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("fs");

    const cpuReading = findReading(isCpu, ["cpu_busy", "usage", "cpu_pct", "cpu_usage", "util"]);
    let cpuPct: number | null = null;
    if (cpuReading && cpuReading.number !== null) {
      const unitLo = (cpuReading.unit ?? "").trim().toLowerCase();
      const isFraction =
        cpuReading.name.toLowerCase() === "cpu_busy" &&
        cpuReading.number <= 1.0 &&
        (unitLo === "" || unitLo === "1" || unitLo === "ratio" || unitLo === "fraction");
      cpuPct = Math.max(0, Math.min(100, isFraction ? cpuReading.number * 100 : cpuReading.number));
    }
    const load1 = findNum(anyDev, ["load_1m", "load1"]);
    const load5 = findNum(anyDev, ["load_5m", "load5"]);
    const load15 = findNum(anyDev, ["load_15m", "load15"]);
    const throttled = findText(isCpu, ["throttl"]);

    const tempC =
      findNum(isTherm, ["soc_temp", "cpu_temp", "temp", "celsius"], "°c") ??
      findNum(anyDev, ["soc_temp", "cpu_temp"]);

    // Support both `mem_total_kib`/`mem_available_kib` (system.stats/1) AND `used_mb`/`total_mb`.
    const totalKib = findNum(isMem, ["mem_total_kib"]);
    const availKib = findNum(isMem, ["mem_available_kib"]);
    const cachedKib = findNum(isMem, ["mem_cached_kib"]);
    const buffersKib = findNum(isMem, ["mem_buffers_kib"]) ?? 0;
    const usedMb = findNum(isMem, ["used_mb", "mem_used_mb", "used_mib"]);
    const cachedMb = findNum(isMem, ["cached_mb", "mem_cached_mb"]);
    const totalMb = findNum(isMem, ["total_mb", "mem_total_mb", "total_mib"]);

    let memTotalGb: number | null = null;
    let memUsedGb: number | null = null;
    let memCachedGb: number | null = null;
    let memAvailGb: number | null = null;
    let memPct: number | null = null;
    let memCachedPct = 0;

    if (totalKib !== null && totalKib > 0 && availKib !== null) {
      const usedKib = Math.max(0, totalKib - availKib);
      const cacheKib = (cachedKib ?? 0) + buffersKib;
      memTotalGb = totalKib / (1024 * 1024);
      memUsedGb = usedKib / (1024 * 1024);
      memCachedGb = cacheKib / (1024 * 1024);
      memAvailGb = availKib / (1024 * 1024);
      memPct = Math.min(100, Math.max(0, (usedKib / totalKib) * 100));
      memCachedPct = Math.min(100 - memPct, Math.max(0, (cacheKib / totalKib) * 100));
    } else if (totalMb !== null && totalMb > 0 && usedMb !== null) {
      memTotalGb = totalMb / 1024;
      memUsedGb = usedMb / 1024;
      memCachedGb = cachedMb !== null ? cachedMb / 1024 : 0;
      memAvailGb = Math.max(0, totalMb - usedMb) / 1024;
      memPct = Math.min(100, Math.max(0, (usedMb / totalMb) * 100));
      memCachedPct = cachedMb !== null ? Math.min(100 - memPct, Math.max(0, (cachedMb / totalMb) * 100)) : 0;
    }

    const storagePct = findNum(isStorage, ["used_pct", "use_pct", "percent", "usage"], "%");
    const storageFreeGb = findNum(isStorage, ["free_gb", "avail_gb", "free_gib"]);
    const storageTotalGb = findNum(isStorage, ["total_gb", "size_gb", "total_gib"]);

    // Network & Bus links (`eth0`, `usb0`, `can0`, etc.) — always carry `devName` so keys stay unique.
    const netIfaces: { devName: string; devShown: string; name: string; detail: string; up: boolean }[] = [];
    for (const d of devs) {
      const lo = `${d.name} ${d.shown} ${d.kind ?? ""} ${d.bus ?? ""}`.toLowerCase();
      if (!lo.includes("net") && !lo.includes("eth") && !lo.includes("can") && !lo.includes("iface")) continue;
      for (const r of d.readings) {
        const val = fmtReading(r);
        const up = !/\b(down|off|disconnected|no-carrier|bus-off)\b/i.test(val);
        netIfaces.push({ devName: d.name, devShown: d.shown, name: r.name, detail: val, up });
      }
    }

    // USB device count / entries — carry `devName` to guarantee unique `{#each}` keys.
    let usbCount: number | null = null;
    const usbDetails: { devName: string; devShown: string; name: string; value: string }[] = [];
    for (const d of devs) {
      const lo = `${d.name} ${d.shown} ${d.kind ?? ""} ${d.bus ?? ""}`.toLowerCase();
      if (!lo.includes("usb")) continue;
      for (const r of d.readings) {
        if (r.number !== null && (r.name.toLowerCase().includes("device") || r.name.toLowerCase().includes("count"))) {
          usbCount = (usbCount ?? 0) + Math.round(r.number);
        }
        usbDetails.push({ devName: d.name, devShown: d.shown, name: r.name, value: fmtReading(r) });
      }
    }

    return {
      cpuPct,
      load1,
      load5,
      load15,
      throttled,
      tempC,
      memTotalGb,
      memUsedGb,
      memCachedGb,
      memAvailGb,
      memPct,
      memCachedPct,
      storagePct,
      storageFreeGb,
      storageTotalGb,
      netIfaces,
      usbCount,
      usbDetails,
    };
  }

  type CanBusSummary = {
    present: boolean;
    ifaceName: string;
    devices: HardwareDevice[];
    state: string;
    stateTone: "ok" | "warn" | "err" | "neu";
    bitrateLabel: string;
    busOff: number | null;
    restarts: number | null;
    errorWarning: number | null;
    errorPassive: number | null;
    rxErrors: number | null;
    txErrors: number | null;
    rxPackets: number | null;
    txPackets: number | null;
    rxBytes: number | null;
    txBytes: number | null;
    totalPackets: number | null;
    totalErrors: number | null;
  };

  function extractCanBus(devs: HardwareDevice[]): CanBusSummary {
    const isCanDevice = (d: HardwareDevice) => {
      const hay = `${d.name} ${d.shown} ${d.kind ?? ""} ${d.bus ?? ""} ${(d.contracts ?? []).join(" ")}`.toLowerCase();
      if (/\bcan[0-9]*\b|socketcan|canbus|can_bus/.test(hay)) return true;
      return d.readings.some((r) => {
        const rn = r.name.toLowerCase();
        return rn.includes("bus_off") || rn.includes("error_passive") || rn.includes("error_warning") || /\bcan[0-9]+\b/.test(rn);
      });
    };

    const matched = devs.filter(isCanDevice);
    if (matched.length === 0) {
      return {
        present: false,
        ifaceName: "can0",
        devices: [],
        state: "No CAN device",
        stateTone: "neu",
        bitrateLabel: "—",
        busOff: null,
        restarts: null,
        errorWarning: null,
        errorPassive: null,
        rxErrors: null,
        txErrors: null,
        rxPackets: null,
        txPackets: null,
        rxBytes: null,
        txBytes: null,
        totalPackets: null,
        totalErrors: null,
      };
    }

    const allReadings: HardwareReading[] = [];
    for (const d of matched) {
      for (const r of d.readings) allReadings.push(r);
    }

    const pickNum = (keys: string[]): number | null => {
      for (const k of keys) {
        const r = allReadings.find((x) => x.number !== null && x.name.toLowerCase() === k);
        if (r && r.number !== null) return r.number;
      }
      for (const k of keys) {
        const r = allReadings.find((x) => x.number !== null && x.name.toLowerCase().includes(k));
        if (r && r.number !== null) return r.number;
      }
      return null;
    };
    const pickReading = (keys: string[]): HardwareReading | null => {
      for (const k of keys) {
        const r = allReadings.find((x) => x.name.toLowerCase() === k);
        if (r) return r;
      }
      for (const k of keys) {
        const r = allReadings.find((x) => x.name.toLowerCase().includes(k));
        if (r) return r;
      }
      return null;
    };

    const primary = matched.find((d) => `${d.name} ${d.shown}`.toLowerCase().includes("can0")) ?? matched[0]!;
    const ifaceMatch = /\b(can[0-9]+)\b/i.exec(`${primary.name} ${primary.shown}`);
    const ifaceName = ifaceMatch ? ifaceMatch[1]!.toLowerCase() : primary.shown || "can0";

    const stateR = pickReading(["can_state", "bus_state", "state", "operstate", "status"]);
    const rawState = (stateR ? fmtReading(stateR) : primary.state ?? primary.health ?? "UNKNOWN").toUpperCase();
    const stateTone: "ok" | "warn" | "err" | "neu" =
      /BUS[-_ ]?OFF|ERR|FAULT|STOPPED/.test(rawState) && !/ERROR[-_ ]?ACTIVE/.test(rawState)
        ? "err"
        : /PASSIVE|WARN|DEGRADED/.test(rawState)
          ? "warn"
          : /ERROR[-_ ]?ACTIVE|UP|RUNNING|OK|ACTIVE/.test(rawState)
            ? "ok"
            : "neu";

    const bitrateR = pickReading(["bitrate", "baud", "bit_rate"]);
    const bitrateLabel = bitrateR ? fmtBitrate(bitrateR.number, bitrateR.text, bitrateR.unit) : "—";

    const busOff = pickNum(["bus_off", "busoff"]);
    const restarts = pickNum(["restarts", "restart"]);
    const errorWarning = pickNum(["error_warning", "err_warn"]);
    const errorPassive = pickNum(["error_passive", "err_pass"]);
    const rxErrors = pickNum(["rx_errors", "rx_err"]);
    const txErrors = pickNum(["tx_errors", "tx_err"]);
    const rxPackets = pickNum(["rx_packets", "rx_frames", "rx_pkts"]);
    const txPackets = pickNum(["tx_packets", "tx_frames", "tx_pkts"]);
    const rxBytes = pickNum(["rx_bytes"]);
    const txBytes = pickNum(["tx_bytes"]);

    const totalPackets =
      rxPackets !== null || txPackets !== null ? (rxPackets ?? 0) + (txPackets ?? 0) : null;
    const totalErrors =
      rxErrors !== null || txErrors !== null || busOff !== null
        ? (rxErrors ?? 0) + (txErrors ?? 0) + (busOff ?? 0)
        : null;

    return {
      present: true,
      ifaceName,
      devices: matched,
      state: rawState,
      stateTone,
      bitrateLabel,
      busOff,
      restarts,
      errorWarning,
      errorPassive,
      rxErrors,
      txErrors,
      rxPackets,
      txPackets,
      rxBytes,
      txBytes,
      totalPackets,
      totalErrors,
    };
  }

  function recordHardwareSample(devs: HardwareDevice[], tsMs: number) {
    if (devs.length === 0) return;
    liveHardware = devs;
    hwLastTs = tsMs || Date.now();
    const v = extractVitals(devs);
    const push = (arr: number[], val: number | null) =>
      val !== null && Number.isFinite(val) ? [...arr, val].slice(-60) : arr;
    cpuHist = push(cpuHist, v.cpuPct);
    tempHist = push(tempHist, v.tempC);
    memHist = push(memHist, v.memPct);
    storageHist = push(storageHist, v.storagePct);

    const can = extractCanBus(devs);
    if (can.present) {
      if (can.totalPackets !== null) {
        if (lastCanTotalPackets >= 0) {
          const delta = Math.max(0, can.totalPackets - lastCanTotalPackets);
          canActivityHist = [...canActivityHist, delta].slice(-60);
        }
        lastCanTotalPackets = can.totalPackets;
      }
      if (can.totalErrors !== null) {
        canErrHist = push(canErrHist, can.totalErrors);
      }
    }
  }

  async function refresh() {
    if (!device) return;
    loading = true;
    try {
      const next = await call<ControllerStatus>("controller.status", {
        id,
        user: sshUser.trim() || undefined,
        password: sshPassword || undefined,
        key: sshKey.trim() || undefined,
        catalog_dir: catalogDir.trim() || undefined,
      });
      status = next;
      if (next.hardware && next.hardware.length > 0) {
        recordHardwareSample(next.hardware, Date.now());
      }
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      loading = false;
    }
  }

  // Reset per-controller state when switching controller IDs.
  $effect(() => {
    void id;
    tab = "overview";
    liveHardware = [];
    cpuHist = [];
    tempHist = [];
    memHist = [];
    storageHist = [];
    canActivityHist = [];
    canErrHist = [];
    lastCanTotalPackets = -1;
    hwLastTs = 0;
    nt4LoadedFor = "";
    nt4State = null;
    nt4Unavailable = "";
    nt4Note = null;
    hostInfo = null;
    hostInput = "";
    hostUnavailable = "";
    hostNote = null;
    ctrlLogEntries = [];
    ctrlLogFiles = [];
    ctrlLogsUnavailable = "";
    ctrlLogsFetchedFor = "";
    ctrlLogsUnsupportedFor = "";
    logUnit = "all";
    logFilter = "all";
    logSearch = "";
    logsClearedAtMs = 0;
  });

  $effect(() => {
    if (app.ready && device) {
      void refresh();
    }
  });

  const hasOrion = $derived(
    status !== null
      ? Boolean(status.orion_installed || status.orion_reachable)
      : device?.orion_ready === true,
  );
  const checkingInitial = $derived(loading && status === null && device?.orion_ready === undefined);
  const coreBundleProducts = $derived(
    (status?.products ?? []).filter((p) => p.name.startsWith("systemcore-")),
  );
  const extraProducts = $derived(
    (status?.products ?? []).filter((p) => !p.name.startsWith("systemcore-")),
  );
  const bundleNeedsUpdate = $derived(coreBundleProducts.some((p) => p.offer !== "current"));
  const hwDevices = $derived(liveHardware.length > 0 ? liveHardware : (status?.hardware ?? []));
  const vitals = $derived(extractVitals(hwDevices));
  const canInfo = $derived(extractCanBus(hwDevices));

  // Live 1.5 s Lemnos hardware telemetry polling while Orion is reachable on SystemCore.
  $effect(() => {
    const ready = app.ready && Boolean(device) && hasOrion;
    const ctrlId = id;
    if (!ready || !ctrlId) return;
    let alive = true;
    const poll = async () => {
      try {
        const res = await call<{ hardware?: HardwareDevice[]; ts_ms?: number }>("controller.hardware", { id: ctrlId });
        if (!alive) return;
        if (res?.hardware && res.hardware.length > 0) {
          recordHardwareSample(res.hardware, res.ts_ms ?? Date.now());
        }
      } catch {
        // Keep last live readings on transient network hiccup.
      }
    };
    void poll();
    const timer = window.setInterval(() => void poll(), 1500);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  // ----- Orion & NT4 / Hostname loaders & handlers -----------------------------------------
  function applyNt4(cfg: Nt4Config) {
    nt4State = cfg;
    nt4Server = cfg.server ?? "";
    const parsed = parseTeamFromServer(cfg.server);
    if (parsed !== null) nt4Team = parsed;
    nt4Name = cfg.name ?? "";
    nt4PeriodMs = cfg.period_ms ?? 20;
    nt4PublishText = joinRules(cfg.publish);
    nt4AcceptText = joinRules(cfg.accept);
  }

  async function loadOrionConfig(force = false) {
    const target = orionTargetId;
    if (!target || !hasOrion || nt4Loading) return;
    if (!force && nt4LoadedFor === target) return;
    nt4LoadedFor = target;
    nt4Loading = true;
    nt4Unavailable = "";
    hostUnavailable = "";
    try {
      const [nt4Res, hostRes] = await Promise.allSettled([
        getBoardNt4(target),
        getBoardHostname(target),
      ]);
      if (orionTargetId !== target) return;
      if (nt4Res.status === "fulfilled") {
        applyNt4(nt4Res.value);
      } else {
        nt4Unavailable = nt4Res.reason instanceof Error ? nt4Res.reason.message : String(nt4Res.reason);
      }
      if (hostRes.status === "fulfilled") {
        hostInfo = hostRes.value;
        hostInput = hostRes.value.hostname ?? "";
      } else {
        hostUnavailable = hostRes.reason instanceof Error ? hostRes.reason.message : String(hostRes.reason);
      }
    } finally {
      nt4Loading = false;
    }
  }

  $effect(() => {
    const isOrionTab = tab === "orion";
    const ready = hasOrion;
    const target = orionTargetId;
    if (isOrionTab && ready && target) {
      untrack(() => {
        void loadOrionConfig(false);
      });
    }
  });

  async function applyNt4Live() {
    if (!orionTargetId || nt4Saving) return;
    nt4Saving = true;
    nt4Note = null;
    try {
      const updated = await setBoardNt4(orionTargetId, {
        server: nt4Server.trim(),
        team: nt4Team,
        name: nt4Name.trim() || (device ? nameOf(device) : "SystemCore"),
        period_ms: Math.max(5, Math.min(5000, Number(nt4PeriodMs) || 20)),
        publish: splitRules(nt4PublishText),
        accept: splitRules(nt4AcceptText),
      });
      applyNt4(updated);
      setPref("defaultTeam", nt4Team);
      nt4Note = {
        tone: updated.supported ? "ok" : "info",
        text: updated.supported
          ? `Applied NT4 live (${updated.server || "disabled"}, ${updated.period_ms} ms).`
          : updated.status || "Saved NT4 settings.",
      };
    } catch (e) {
      nt4Note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      nt4Saving = false;
    }
  }

  async function resetNt4Live() {
    if (!orionTargetId || nt4Saving) return;
    nt4Saving = true;
    nt4Note = null;
    try {
      const updated = await resetBoardNt4(orionTargetId);
      applyNt4(updated);
      nt4Note = { tone: "ok", text: "Reset NT4 settings to controller defaults." };
    } catch (e) {
      nt4Note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      nt4Saving = false;
    }
  }

  async function saveHostname(reset = false) {
    if (!orionTargetId || hostSaving) return;
    hostSaving = true;
    hostNote = null;
    try {
      const res = await setBoardHostname(orionTargetId, reset ? null : hostInput.trim() || null);
      hostInfo = res;
      hostInput = res.hostname ?? "";
      hostNote = {
        tone: res.supported ? "ok" : "info",
        text: res.said || (reset ? `Reset hostname to ${res.hostname}.` : `Updated hostname to ${res.hostname}.`),
      };
    } catch (e) {
      hostNote = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      hostSaving = false;
    }
  }

  // ----- Controller Logs loader & filtering ------------------------------------------------
  async function fetchControllerLogs(force = false) {
    const target = orionTargetId;
    if (!target || !hasOrion || ctrlLogsFetching) return;
    if (!force && (ctrlLogsFetchedFor === target || ctrlLogsUnsupportedFor === target)) return;
    ctrlLogsFetching = true;
    ctrlLogsFetchedFor = target;
    ctrlLogsUnavailable = "";
    try {
      const res = await call<{ entries?: RootLogEntry[]; files_read?: string[] }>("board.logs.fetch", {
        id: target,
        limit: 300,
      });
      if (orionTargetId === target) {
        ctrlLogEntries = res?.entries ?? [];
        ctrlLogFiles = res?.files_read ?? [];
      }
    } catch (e) {
      ctrlLogsUnsupportedFor = target;
      ctrlLogsUnavailable = e instanceof Error ? e.message : String(e);
    } finally {
      ctrlLogsFetching = false;
    }
  }

  $effect(() => {
    const isLogsTab = tab === "logs";
    const ready = hasOrion;
    const target = orionTargetId;
    if (isLogsTab && ready && target) {
      untrack(() => {
        void fetchControllerLogs(false);
      });
    }
  });

  type CtrlLogRow = {
    key: string;
    time: string;
    unit: string;
    level: "info" | "warn" | "err" | "ok";
    text: string;
  };

  const ctrlActivity = $derived(
    inventory()
      .activity.filter((a) => a.device === id || (orionTargetId && a.device === orionTargetId))
      .slice(0, 60),
  );

  const liveCtrlLogs = $derived.by((): CtrlLogRow[] => {
    const rows: CtrlLogRow[] = [];
    if (!logsClearedAtMs) {
      ctrlLogEntries.forEach((entry, idx) => {
        const up = (entry.level ?? "").toUpperCase();
        const lvl: "info" | "warn" | "err" = up === "ERROR" || up === "ERR" ? "err" : up === "WARN" || up === "WARNING" ? "warn" : "info";
        rows.push({
          key: `root:${entry.source}:${entry.unit}:${idx}`,
          time: entry.source || "log",
          unit: entry.unit || "controller",
          level: lvl,
          text: entry.text,
        });
      });
    }
    ctrlActivity.forEach((act, idx) => {
      if (logsClearedAtMs && act.at_ms < logsClearedAtMs) return;
      rows.push({
        key: `act:${act.at_ms}:${idx}`,
        time: eventTime(act.at_ms, app.now),
        unit: "atlas",
        level: act.kind === "action" ? "ok" : act.level,
        text: act.message,
      });
    });
    return rows;
  });

  const ctrlLogUnits = $derived.by(() => {
    const seen = new Set<string>();
    const list: { id: string; label: string }[] = [{ id: "all", label: "All" }];
    for (const row of liveCtrlLogs) {
      if (row.unit && !seen.has(row.unit)) {
        seen.add(row.unit);
        list.push({ id: row.unit, label: row.unit });
      }
    }
    return list;
  });

  const shownCtrlLogs = $derived.by(() => {
    const q = logSearch.trim().toLowerCase();
    return liveCtrlLogs.filter((row) => {
      if (logFilter === "warn" && row.level !== "warn" && row.level !== "err") return false;
      if (logFilter === "err" && row.level !== "err") return false;
      if (logUnit !== "all" && row.unit !== logUnit) return false;
      if (q && !row.text.toLowerCase().includes(q) && !row.unit.toLowerCase().includes(q)) return false;
      return true;
    });
  });

  async function copyLogs() {
    try {
      const txt = shownCtrlLogs.map((r) => `${r.time} [${r.unit}] [${r.level}] ${r.text}`).join("\n");
      await navigator.clipboard.writeText(txt);
      copiedLogs = true;
      setTimeout(() => {
        copiedLogs = false;
      }, 1500);
    } catch {
      // Clipboard unavailable in headless environments.
    }
  }

  // ----- Controller Bundle / Package / Gateway Actions -------------------------------------
  async function installOrion() {
    busy = "install";
    notice = {
      tone: "info",
      text: "Installing complete SystemCore bundle (Orion + Lemnos Telemetry + Gateway + Config) over SSH…",
    };
    breadcrumb(`controller.install ${id}`);
    try {
      const res = await call<
        ControllerStatus | { installed: boolean; name?: string; packages?: string[]; version?: string } | null
      >("controller.install", {
        id,
        user: sshUser.trim() || undefined,
        password: sshPassword || undefined,
        key: sshKey.trim() || undefined,
      });
      if (res) {
        const pkgSummary =
          "packages" in res && Array.isArray(res.packages) && res.packages.length > 0
            ? res.packages.join(", ")
            : "SystemCore Orion + Lemnos + Gateway bundle";
        notice = { tone: "ok", text: `Installed and started: ${pkgSummary}.` };
        await refresh();
      }
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function removeOrion() {
    busy = "remove";
    confirmRemove = false;
    notice = null;
    breadcrumb(`controller.remove ${id}`);
    try {
      const res = await call<{ removed?: boolean; package?: string } | null>("controller.remove", {
        id,
        user: sshUser.trim() || undefined,
        password: sshPassword || undefined,
        key: sshKey.trim() || undefined,
      });
      notice = { tone: "ok", text: `Removed SystemCore bundle${res?.package ? ` (${res.package})` : ""}.` };
      await refresh();
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function productAction(name: string, remove: boolean) {
    busy = `prod:${name}`;
    notice = null;
    try {
      await call(remove ? "controller.remove_product" : "controller.install_product", {
        id,
        name,
        user: sshUser.trim() || undefined,
        password: sshPassword || undefined,
        key: sshKey.trim() || undefined,
        catalog_dir: catalogDir.trim() || undefined,
      });
      notice = { tone: "ok", text: `${remove ? "Removed" : "Installed"} ${name}.` };
      await refresh();
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function flashBehind(board: BehindBoard) {
    busy = `flash:${board.port}`;
    notice = null;
    try {
      const res = await call<{ ok?: boolean; detail?: string; port?: string } | null>("controller.flash_behind", {
        id,
        port: board.port,
      });
      if (res) {
        notice = { tone: "ok", text: res.detail ?? `Flashed board on controller port ${board.port}.` };
        await refresh();
      }
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  function devTone(dev: HardwareDevice): "ok" | "warn" | "err" | "neu" {
    const h = (dev.health ?? "").toLowerCase();
    if (h === "ok" || h === "healthy") return "ok";
    if (h === "degraded" || h === "warn") return "warn";
    if (h) return "err";
    return dev.state === "running" ? "ok" : "neu";
  }

  function openAtlasWeb() {
    const host = status?.host ?? device?.ip;
    if (host) void call("board.open_url", { url: `http://${host}:5808` }).catch(() => {});
  }

  function openControllerWeb() {
    const host = device?.ip ?? status?.host;
    if (host) void call("board.open_url", { url: `http://${host}:4800` }).catch(() => {});
  }
</script>

{#if !app.ready}
  <Page title="Controller" crumb="Controllers /" grid="grid-template-columns:minmax(0,1fr); grid-template-rows:120px minmax(0,1fr);">
    <section class="panel"><div class="pb"><Skel rows={2} row="" style="height:26px" /></div></section>
    <section class="panel"><div class="pb"><Skel rows={5} row="" style="height:24px" /></div></section>
  </Page>
{:else if !device}
  <Page title="Controller" crumb="Controllers /" grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);">
    <section class="panel">
      <div class="pb" style="display:flex;min-height:0">
        <div class="empty-box" style="margin:auto"><div>Atlas has no record of this controller.</div></div>
      </div>
    </section>
  </Page>
{:else}
  <Page
    title={nameOf(device)}
    crumb="Controllers /"
    grid="grid-template-rows:auto minmax(0,1fr); grid-template-columns:minmax(0,1fr);"
  >
    {#snippet chips()}
      {#if checkingInitial}
        <span class="chip info" data-orion-state="checking"><span class="dot spin"></span>Checking Orion…</span>
      {:else if hasOrion}
        <span class="chip ok" data-orion-state="installed"><span class="dot ok pulse"></span>Orion live</span>
      {:else if word}
        <span class="chip {word.tone}" data-orion-state="absent"><span class="dot {word.dot}"></span>{word.word}</span>
      {/if}
      <span class="chip neu mono">Team {teamNum}</span>
      <span class="chip neu mono">{status?.host ?? device.ip ?? device.identity.address}</span>
      {#if status?.orion_version}
        <span class="chip neu mono">Orion {status.orion_version}</span>
      {/if}
    {/snippet}

    {#snippet actions()}
      <button type="button" class="btn quiet" disabled={loading || !!busy} onclick={refresh}>
        <Icon name="retry" />Refresh
      </button>
      {#if !checkingInitial}
        {#if !hasOrion}
          <button type="button" class="btn pri" data-controller-install disabled={!!busy} onclick={installOrion}>
            <Icon name="download" />{busy === "install" ? "Installing Bundle…" : "Install SystemCore Bundle"}
          </button>
        {:else if confirmRemove}
          <button
            type="button"
            class="btn danger"
            data-controller-remove-confirm={tab !== "updates" ? "" : undefined}
            disabled={!!busy}
            onclick={removeOrion}
          >Confirm remove</button>
          <button type="button" class="btn quiet" onclick={() => (confirmRemove = false)}>Cancel</button>
        {:else}
          <button
            type="button"
            class="btn {bundleNeedsUpdate ? 'pri' : 'quiet'}"
            data-controller-install={tab !== "updates" ? "" : undefined}
            disabled={!!busy}
            onclick={installOrion}
          >
            <Icon name="download" />{busy === "install" ? "Updating Bundle…" : "Update SystemCore Bundle"}
          </button>
          <button
            type="button"
            class="btn danger"
            data-controller-remove={tab !== "updates" ? "" : undefined}
            disabled={!!busy}
            onclick={() => (confirmRemove = true)}
          >Remove Bundle</button>
        {/if}
      {/if}
    {/snippet}

    {#if !hasOrion}
      <!-- Top Vitals & Controller Identity Card (when Orion is not yet installed) -->
      <section class="panel" style="grid-column:1/-1" data-panel="controller-summary">
        <div class="ph">
          <h2>Controller Overview</h2>
          <span class="chip neu">SystemCore</span>
          <span class="grow"></span>
          {#if device.ip}
            <button type="button" class="btn sm quiet" onclick={openControllerWeb}>
              <Icon name="external" />Open Controller Web
            </button>
          {/if}
        </div>
        <div class="pb flush tiles">
          <div class="tile">
            <div class="lbl">Team Number</div>
            <div class="val mono">{teamNum}</div>
            <div class="foot">FRC Robot Controller</div>
          </div>
          <div class="tile">
            <div class="lbl">Address</div>
            <div class="val mono" style="font-size:15px">{status?.host ?? device.ip ?? device.identity.address}</div>
            <div class="foot">USB / Ethernet · SSH :22</div>
          </div>
          <div class="tile">
            <div class="lbl">Orion &amp; Gateway</div>
            <div class="val" style="font-size:15px">{checkingInitial ? "Checking…" : "Not installed"}</div>
            <div class="foot">{checkingInitial ? "Probing Orion :9200 & SSH…" : "Ready for 1-click install"}</div>
          </div>
          <div class="tile">
            <div class="lbl">Packages &amp; Boards</div>
            <div class="val mono" style="font-size:15px">—</div>
            <div class="foot">Available after Orion setup</div>
          </div>
        </div>

        {#if notice}
          <div data-controller-notice>
            <Notice
              tone={notice.tone}
              text={notice.text}
              spinning={busy === "install"}
              style="margin:8px 12px"
              ondismiss={() => (notice = null)}
            />
          </div>
        {/if}

        <details class="ssh-fold">
          <summary class="faint">SSH credentials &amp; package catalog (automatic by default)</summary>
          <div class="ssh-grid">
            <input class="inp mono" placeholder="SSH user (auto: systemcore / admin / root)" bind:value={sshUser} />
            <input class="inp mono" type="password" placeholder="SSH password (optional)" bind:value={sshPassword} />
            <input class="inp mono" placeholder="Private key path (optional)" bind:value={sshKey} />
            <input class="inp mono" placeholder="Product .ipk catalog dir (auto-detected)" bind:value={catalogDir} />
          </div>
        </details>
      </section>

      <!-- Clean, Honest Setup Prompt when Orion is Not Installed (ZERO dimmed fake data!) -->
      <section class="panel fill" data-panel="controller-setup">
        <div class="ph">
          <h2>Orion &amp; Gateway Setup</h2>
          <span class="chip neu">Optional controller package</span>
        </div>
        <div class="setup-body">
          <div class="setup-card">
            <div class="setup-icon"><Icon name="link" sm={false} /></div>
            <h3>Install Orion on {nameOf(device)}</h3>
            <p class="muted">
              Orion turns this SystemCore into a Prometheus gateway node — exposing live robot resources,
              controller `.ipk` product packages, and USB-connected coprocessors (like Raze cameras) directly inside Atlas.
            </p>
            <ul class="setup-list faint">
              <li>Installs the complete SystemCore bundle (<code>orion</code>, <code>lemnos</code>, <code>lemnosd</code>, <code>lemnos-orion</code>, <code>config</code>, plus Atlas On-Board Web UI <code>:5808</code> when present) in one atomic <code>opkg install</code> over pure-Rust SSH (never reflashes SystemCore OS).</li>
              <li>Runs <code>systemd-sysusers</code> and automatically enables &amp; starts <code>orion-comm</code>, <code>orion-node</code>, <code>lemnosd</code>, <code>lemnos-orion</code>, <code>atlas-gateway</code>, and <code>helios-api</code>.</li>
              <li>Unlocks live SystemCore CPU/RAM/thermal/network/USB/CAN telemetry, browser Fleet Hub at <code>:5808</code>, and USB-attached coprocessor management.</li>
            </ul>
            {#if status?.ssh_error}
              <Notice tone="warn" text={`SSH probe note: ${status.ssh_error}`} dismissible={false} />
            {/if}
            <div style="display:flex;gap:8px;margin-top:4px;flex-wrap:wrap">
              <button type="button" class="btn pri" data-controller-install-card disabled={!!busy} onclick={installOrion}>
                <Icon name="download" />{busy === "install" ? "Installing SystemCore Bundle…" : "Install SystemCore Bundle"}
              </button>
              <button type="button" class="btn quiet" disabled={loading || !!busy} onclick={refresh}>
                <Icon name="retry" />Re-check status
              </button>
            </div>
          </div>
        </div>
      </section>
    {:else}
      <!-- Unified Raze-style Workspace Tab Bar -->
      <nav class="ws-bar tabbar" aria-label="Controller workspaces" data-workspace-bar>
        {#each TABS as t (t.id)}
          <button
            type="button"
            class="ws-tab"
            class:on={tab === t.id}
            data-sc-tab={t.id}
            onclick={() => (tab = t.id)}
          >
            <Icon name={t.icon} />
            <span>{t.label}</span>
            {#if t.id === "can" && canInfo.present}
              <span class="dot {canInfo.stateTone === 'neu' ? 'off' : canInfo.stateTone}"></span>
            {/if}
          </button>
        {/each}
      </nav>

      <!-- Workspace Content Pane -->
      {#if tab === "overview"}
        <div class="sc-scroll">
          {#if notice}
            <div data-controller-notice>
              <Notice
                tone={notice.tone}
                text={notice.text}
                spinning={busy === "install"}
                ondismiss={() => (notice = null)}
              />
            </div>
          {/if}

          <!-- Controller Identity Strip -->
          <section class="panel sc-block" data-panel="controller-summary">
            <div class="ph">
              <h2>Controller Overview</h2>
              <span class="chip neu">SystemCore</span>
              {#if status?.gateway}
                <span class="chip ok">Gateway active</span>
              {/if}
              <span class="grow"></span>
              {#if !IS_WEB_MODE && (status?.host || device.ip)}
                <button type="button" class="btn sm pri" data-open-atlas-web onclick={openAtlasWeb}>
                  <Icon name="external" />Open Atlas Web UI (:5808)
                </button>
              {/if}
              {#if device.ip || status?.host}
                <button type="button" class="btn sm quiet" onclick={openControllerWeb}>
                  <Icon name="external" />Open Controller Web (:4800)
                </button>
              {/if}
            </div>
            <div class="pb flush tiles">
              <div class="tile">
                <div class="lbl">Team Number</div>
                <div class="val mono">{teamNum}</div>
                <div class="foot">FRC Robot Controller</div>
              </div>
              <div class="tile">
                <div class="lbl">Address</div>
                <div class="val mono" style="font-size:15px">{status?.host ?? device.ip ?? device.identity.address}</div>
                <div class="foot">USB / Ethernet · SSH :22</div>
              </div>
              <div class="tile">
                <div class="lbl">Orion &amp; Gateway</div>
                <div class="val" style="font-size:15px">{checkingInitial ? "Checking…" : "Running"}</div>
                <div class="foot">{status?.node?.name ?? "Orion :9200 active"}</div>
              </div>
              <div class="tile">
                <div class="lbl">Packages &amp; Boards</div>
                <div class="val mono" style="font-size:15px">
                  {status?.products.length ?? 0} pkgs · {status?.boards_behind.length ?? 0} boards
                </div>
                <div class="foot">{status?.resources.length ?? 0} Orion resources</div>
              </div>
            </div>
          </section>

          <!-- Live Vitals Strip with Sparklines -->
          <section class="panel sc-block" data-panel="controller-hardware">
            <div class="ph">
              <h2>Live Vitals</h2>
              <span class="chip {hwDevices.length > 0 ? 'ok' : 'neu'} mono">
                {#if hwDevices.length > 0}
                  <span class="dot ok pulse"></span>{hwDevices.length} Lemnos sensors
                {:else}
                  <span class="dot spin"></span>Subscribing to Lemnos…
                {/if}
              </span>
              {#if hwLastTs > 0}
                <span class="faint mono" style="font-size:10.5px">Live 1.5 s</span>
              {/if}
              <span class="grow"></span>
              <button type="button" class="btn sm quiet" onclick={() => (tab = "hardware")}>
                <Icon name="activity" />Hardware
              </button>
              <button type="button" class="btn sm quiet" onclick={() => (tab = "can")}>
                <Icon name="gauge" />CAN Bus
              </button>
            </div>

            {#if hwDevices.length === 0}
              <div class="pb"><Skel rows={2} row="" style="height:36px" /></div>
            {:else}
              <div class="pb flush tiles" data-controller-vitals>
                <div class="tile">
                  <div class="lbl">CPU Usage</div>
                  <div class="val">
                    {vitals.cpuPct !== null ? vitals.cpuPct.toFixed(1) : "—"}<small>%</small>
                  </div>
                  <div class="foot">
                    {[
                      vitals.load1 !== null ? `Load ${vitals.load1.toFixed(2)}` : "",
                      vitals.load5 !== null ? vitals.load5.toFixed(2) : "",
                      vitals.throttled ? `Throttle ${vitals.throttled}` : "",
                    ].filter(Boolean).join(" · ") || "Controller SoC"}
                  </div>
                  {#if cpuHist.length > 1}
                    <Spark values={cpuHist} series={1} />
                  {/if}
                </div>

                <div class="tile">
                  <div class="lbl">SoC Temp</div>
                  <div class="val">
                    {vitals.tempC !== null ? vitals.tempC.toFixed(1) : "—"}<small> °C</small>
                  </div>
                  <div class="foot">
                    {vitals.tempC !== null ? (vitals.tempC >= 75 ? "Thermal warning" : "Nominal thermal") : "Thermal sensor"}
                  </div>
                  {#if tempHist.length > 1}
                    <Spark values={tempHist} series={3} />
                  {/if}
                </div>

                <div class="tile">
                  <div class="lbl">Memory</div>
                  <div class="val">
                    {vitals.memUsedGb !== null ? vitals.memUsedGb.toFixed(2) : "—"}
                    <small>{vitals.memTotalGb !== null ? `/ ${vitals.memTotalGb.toFixed(1)} GiB` : "GiB"}</small>
                  </div>
                  <div class="foot">
                    {vitals.memPct !== null ? `${Math.round(vitals.memPct)}% used` : "RAM"}
                    {vitals.memAvailGb !== null ? ` · ${vitals.memAvailGb.toFixed(2)} GiB free` : ""}
                  </div>
                  {#if memHist.length > 1}
                    <Spark values={memHist} series={2} />
                  {/if}
                </div>

                <div class="tile">
                  <div class="lbl">Storage /</div>
                  <div class="val">
                    {vitals.storagePct !== null ? Math.round(vitals.storagePct) : "—"}<small>%</small>
                  </div>
                  <div class="foot">
                    {vitals.storageFreeGb !== null && vitals.storageTotalGb !== null
                      ? `${vitals.storageFreeGb.toFixed(1)} / ${vitals.storageTotalGb.toFixed(1)} GB free`
                      : "Root filesystem"}
                  </div>
                  {#if storageHist.length > 1}
                    <Spark values={storageHist} series={4} />
                  {/if}
                </div>

                <div class="tile">
                  <div class="lbl">Network &amp; USB</div>
                  <div class="val" style="font-size:15px">
                    {vitals.netIfaces.filter((n) => n.up).length}/{vitals.netIfaces.length || 0} links
                  </div>
                  <div class="foot">
                    {[
                      vitals.usbCount !== null ? `${vitals.usbCount} USB` : "",
                      canInfo.present ? `${canInfo.ifaceName} ${canInfo.state}` : "",
                    ].filter(Boolean).join(" · ") || "Ethernet · USB · CAN"}
                  </div>
                </div>
              </div>
            {/if}
          </section>

          <!-- Compact Orion Resources & Packages + Boards Behind Gateway (preserves E2E flow on Overview) -->
          <div class="sc-two-col">
            <section class="panel" data-panel="controller-products">
              <div class="ph">
                <h2>Orion Resources &amp; Extensions</h2>
                <span class="grow"></span>
                {#if status}<span class="chip neu">{status.resources.length} resources</span>{/if}
                <button type="button" class="btn sm quiet" onclick={() => (tab = "orion")}>Orion &amp; NT4</button>
                <button type="button" class="btn sm quiet" onclick={() => (tab = "updates")}>Updates</button>
              </div>
              <div class="pb fill" style="gap:8px;overflow-y:auto">
                {#if status?.resources.length}
                  <div style="display:flex;flex-wrap:wrap;gap:4px">
                    {#each status.resources as res, idx (`${idx}:${typeof res === "string" ? res : res.name}`)}
                      <span class="chip ok mono">{typeof res === "string" ? res : res.name}</span>
                    {/each}
                  </div>
                {/if}

                <div style="display:flex;flex-direction:column;gap:6px">
                  {#each extraProducts as prod, idx (`${prod.name}:${idx}`)}
                    <div class="prod-row" data-product={prod.name}>
                      <div style="min-width:0">
                        <div style="display:flex;align-items:center;gap:6px">
                          <b>{prod.name}</b>
                          <span class="chip {prod.offer === 'current' ? 'ok' : prod.offer === 'update' ? 'warn' : 'neu'} mono">
                            {prod.installed_version ?? prod.version}
                          </span>
                        </div>
                        <div class="faint ell" style="font-size:10.5px">{prod.description ?? "Controller extension package"}</div>
                      </div>
                      <span class="sp"></span>
                      {#if prod.offer === "current"}
                        <button type="button" class="btn sm quiet" disabled={!!busy} onclick={() => productAction(prod.name, true)}>Remove</button>
                      {:else}
                        <button type="button" class="btn sm pri" disabled={!!busy} onclick={() => productAction(prod.name, false)}>
                          {prod.offer === "update" ? "Update" : "Install"}
                        </button>
                      {/if}
                    </div>
                  {:else}
                    {#if coreBundleProducts.length === 0}
                      <div class="empty-box" style="margin:0"><div>All core SystemCore services are active.</div></div>
                    {/if}
                  {/each}
                </div>
              </div>
            </section>

            <section class="panel" data-panel="controller-behind">
              <div class="ph">
                <h2>Boards Behind Controller Gateway</h2>
                <span class="grow"></span>
                {#if status}<span class="chip neu">{status.boards_behind.length} USB ports</span>{/if}
              </div>
              <div class="pb fill" style="gap:8px;overflow-y:auto">
                {#each status?.boards_behind ?? [] as board, idx (`${board.port}:${board.serial ?? ""}:${idx}`)}
                  <div class="prod-row" data-behind-board={board.port}>
                    <div style="min-width:0">
                      <div style="display:flex;align-items:center;gap:6px">
                        <b class="mono">USB {board.port}</b>
                        <span class="chip info">{board.models.join(", ") || "Bootloader board"}</span>
                      </div>
                      <div class="faint mono" style="font-size:10.5px">{board.serial ?? "USB boot-ROM"}</div>
                    </div>
                    <span class="sp"></span>
                    <button type="button" class="btn sm pri" data-flash-behind={board.port} disabled={!!busy} onclick={() => flashBehind(board)}>
                      <Icon name="bolt" />{busy === `flash:${board.port}` ? "Flashing…" : "Flash"}
                    </button>
                  </div>
                {:else}
                  <div class="empty-box" style="margin:0">
                    <Icon name="chip" sm={false} />
                    <div>No boards in USB boot mode detected behind this controller's USB ports.</div>
                  </div>
                {/each}
              </div>
            </section>
          </div>
        </div>
      {:else if tab === "hardware"}
        <!-- Dedicated Hardware Workspace: Memory, Network/Bus, Storage/USB, all Lemnos sensor cards & Diagnostics -->
        <div class="sc-scroll" data-panel="controller-hardware-tab">
          <section class="panel sc-block">
            <div class="ph">
              <h2>Structured Hardware Summary</h2>
              <span class="chip {hwDevices.length > 0 ? 'ok' : 'neu'} mono">
                {#if hwDevices.length > 0}
                  <span class="dot ok pulse"></span>{hwDevices.length} Lemnos devices
                {:else}
                  <span class="dot spin"></span>Subscribing…
                {/if}
              </span>
              <span class="grow"></span>
              {#if hwLastTs > 0}
                <span class="faint mono" style="font-size:10.5px">Live 1.5 s · lemnosd</span>
              {/if}
            </div>

            {#if hwDevices.length === 0}
              <div class="pb"><Skel rows={3} row="" style="height:36px" /></div>
            {:else}
              <div class="pb sc-hw-cards" style="border-top:0">
                <!-- System Memory Breakdown Card -->
                {#if vitals.memPct !== null && vitals.memTotalGb !== null}
                  <div class="sc-card">
                    <div class="sc-card-head">
                      <Icon name="chip" /><b>System Memory</b>
                      <span class="sp"></span>
                      <span class="chip {vitals.memPct >= 85 ? 'warn' : 'ok'} mono">{Math.round(vitals.memPct)}% used</span>
                    </div>
                    <div class="sc-card-body">
                      <div class="mem-bar" aria-label="Controller memory utilization">
                        <span class="mem-used" style="width:{Math.round(vitals.memPct)}%"></span>
                        <span class="mem-cached" style="width:{Math.round(vitals.memCachedPct)}%"></span>
                      </div>
                      <div class="mem-grid mono">
                        <div><span class="faint">Used</span><b>{vitals.memUsedGb?.toFixed(2)} GiB</b></div>
                        <div><span class="faint">Cached</span><span>{(vitals.memCachedGb ?? 0).toFixed(2)} GiB</span></div>
                        <div><span class="faint">Available</span><span>{(vitals.memAvailGb ?? 0).toFixed(2)} GiB</span></div>
                        <div><span class="faint">Total</span><span>{vitals.memTotalGb.toFixed(2)} GiB</span></div>
                      </div>
                    </div>
                  </div>
                {/if}

                <!-- Network & Bus Links Card -->
                <div class="sc-card">
                  <div class="sc-card-head">
                    <Icon name="link" /><b>Network &amp; Bus Links</b>
                    <span class="sp"></span>
                    <span class="chip neu mono">{vitals.netIfaces.length} readings</span>
                  </div>
                  <div class="sc-card-body">
                    {#each vitals.netIfaces as iface, idx (`${iface.devName}:${iface.name}:${idx}`)}
                      <div class="sc-kv-row">
                        <span style="display:inline-flex;align-items:center;gap:6px;min-width:0">
                          <span class="dot {iface.up ? 'ok' : 'off'}"></span>
                          <b class="mono ell">{iface.devShown}</b>
                          <span class="faint mono">{iface.name}</span>
                        </span>
                        <span class="mono ell">{iface.detail}</span>
                      </div>
                    {:else}
                      <div class="faint" style="font-size:11px">No network or bus interface readings reported yet.</div>
                    {/each}
                  </div>
                </div>

                <!-- Storage & USB Topology Card -->
                <div class="sc-card">
                  <div class="sc-card-head">
                    <Icon name="drive" /><b>Storage &amp; USB Topology</b>
                    <span class="sp"></span>
                    {#if vitals.usbCount !== null}
                      <span class="chip info mono">{vitals.usbCount} USB</span>
                    {/if}
                  </div>
                  <div class="sc-card-body">
                    {#if vitals.storagePct !== null}
                      <div class="sc-kv-row">
                        <span>Root Partition (/)</span>
                        <b class="mono">{Math.round(vitals.storagePct)}% used</b>
                      </div>
                      <div class="mem-bar" aria-label="Storage utilization">
                        <span class="mem-used" style="width:{Math.min(100, Math.round(vitals.storagePct))}%"></span>
                      </div>
                    {/if}
                    {#each vitals.usbDetails as u, idx (`${u.devName}:${u.name}:${idx}`)}
                      <div class="sc-kv-row">
                        <span class="faint mono ell">{u.devShown} · {u.name}</span>
                        <span class="mono ell">{u.value}</span>
                      </div>
                    {:else}
                      <div class="faint" style="font-size:11px">USB topology monitored by Lemnos.</div>
                    {/each}
                  </div>
                </div>
              </div>
            {/if}
          </section>

          <!-- All Live Lemnos Sensor Cards -->
          {#if hwDevices.length > 0}
            <section class="panel sc-block">
              <div class="ph">
                <h2>Lemnos Hardware Sensors</h2>
                <span class="chip neu mono">{hwDevices.length} active</span>
                <span class="grow"></span>
                <span class="faint" style="font-size:10.5px">Live per-device readings</span>
              </div>
              <div class="pb sc-hw-cards" style="border-top:0">
                {#each hwDevices as dev, idx (`${dev.name}:${idx}`)}
                  <div class="sc-card" data-hw-device={dev.name}>
                    <div class="sc-card-head">
                      <span class="dot {devTone(dev) === 'neu' ? 'off' : devTone(dev)}"></span>
                      <b class="ell">{dev.shown}</b>
                      <span class="sp"></span>
                      {#if dev.bus || dev.kind}
                        <span class="faint mono" style="font-size:10px">{dev.bus ?? dev.kind}</span>
                      {/if}
                      <span class="chip {devTone(dev)}">{dev.health ?? dev.state ?? "live"}</span>
                    </div>
                    <div class="sc-card-body">
                      {#each dev.readings as r, rIdx (`${dev.name}:${r.name}:${rIdx}`)}
                        <div class="sc-kv-row">
                          <span class="faint mono ell">{r.name}</span>
                          <b class="mono ell">{fmtReading(r)}</b>
                        </div>
                      {:else}
                        <div class="faint" style="font-size:11px">Nominal — no numeric readings exposed.</div>
                      {/each}
                    </div>
                  </div>
                {/each}
              </div>

              <!-- Expandable Driver Diagnostics Table -->
              <details class="sc-diag-fold">
                <summary class="faint">
                  <b>Hardware Driver Diagnostics</b>
                  <span class="chip neu mono">{hwDevices.length} drivers</span>
                  <span class="sp"></span>
                  <span style="font-size:10.5px">Click to inspect all raw readings</span>
                </summary>
                <div class="sc-diag-table">
                  {#each hwDevices as dev, idx (`diag:${dev.name}:${idx}`)}
                    <div class="sc-diag-row">
                      <span class="dot {devTone(dev) === 'neu' ? 'off' : devTone(dev)}"></span>
                      <b class="ell">{dev.shown}</b>
                      <span class="faint mono ell">{dev.bus ?? dev.kind ?? "—"}</span>
                      <span class="chip {devTone(dev)}">{dev.health ?? dev.state ?? "live"}</span>
                      <span class="faint mono ell">
                        {dev.readings.map((r) => `${r.name}: ${fmtReading(r)}`).join(" · ") || "nominal"}
                      </span>
                    </div>
                  {/each}
                </div>
              </details>
            </section>
          {/if}
        </div>
      {:else if tab === "can"}
        <!-- Dedicated Live CAN Bus Viewer -->
        <div class="sc-scroll" data-panel="controller-can">
          <section class="panel sc-block">
            <div class="ph">
              <h2>CAN Bus Monitor</h2>
              <span class="chip mono {canInfo.stateTone}">
                <span class="dot {canInfo.stateTone === 'neu' ? 'off' : canInfo.stateTone} {canInfo.stateTone === 'ok' ? 'pulse' : ''}"></span>
                {canInfo.ifaceName} · {canInfo.state}
              </span>
              {#if canInfo.bitrateLabel !== "—"}
                <span class="chip info mono">{canInfo.bitrateLabel}</span>
              {/if}
              <span class="grow"></span>
              <span class="faint mono" style="font-size:10.5px">Live 1.5 s · Lemnos SocketCAN</span>
            </div>

            {#if !canInfo.present}
              <div class="pb">
                <div class="empty-box" style="margin:0">
                  <Icon name="gauge" sm={false} />
                  <div>
                    No Lemnos CAN bus interface (<code>can0</code>) reported yet by this SystemCore.
                    When <code>lemnosd</code> exposes CAN telemetry, live bus state, bitrate, error counters, and traffic sparklines appear here automatically.
                  </div>
                </div>
              </div>
            {:else}
              <div class="pb flush tiles" data-can-vitals>
                <div class="tile">
                  <div class="lbl">Bus State &amp; Bitrate</div>
                  <div class="val" style="font-size:16px">{canInfo.state}</div>
                  <div class="foot">Bitrate {canInfo.bitrateLabel} · {canInfo.ifaceName}</div>
                </div>

                <div class="tile">
                  <div class="lbl">Bus-Off &amp; Flags</div>
                  <div class="val mono" style={canInfo.busOff && canInfo.busOff > 0 ? "color:var(--err-fg)" : ""}>
                    {canInfo.busOff !== null ? Math.round(canInfo.busOff) : "0"}
                    <small>bus-off</small>
                  </div>
                  <div class="foot">
                    {[
                      canInfo.restarts !== null ? `Restarts ${Math.round(canInfo.restarts)}` : "",
                      canInfo.errorWarning !== null ? `Warn ${Math.round(canInfo.errorWarning)}` : "",
                      canInfo.errorPassive !== null ? `Passive ${Math.round(canInfo.errorPassive)}` : "",
                    ].filter(Boolean).join(" · ") || "Controller CAN transceiver"}
                  </div>
                </div>

                <div class="tile">
                  <div class="lbl">RX / TX Errors</div>
                  <div class="val mono" style={(canInfo.rxErrors ?? 0) + (canInfo.txErrors ?? 0) > 0 ? "color:var(--warn-fg)" : ""}>
                    {canInfo.rxErrors !== null ? Math.round(canInfo.rxErrors) : "—"}
                    <small>/ {canInfo.txErrors !== null ? Math.round(canInfo.txErrors) : "—"}</small>
                  </div>
                  <div class="foot">
                    {canInfo.totalErrors !== null
                      ? canInfo.totalErrors === 0
                        ? "Zero bus errors"
                        : `${Math.round(canInfo.totalErrors)} total error events`
                      : "Error counters"}
                  </div>
                  {#if canErrHist.length > 1}
                    <Spark values={canErrHist} series={3} />
                  {/if}
                </div>

                <div class="tile">
                  <div class="lbl">RX / TX Frames</div>
                  <div class="val mono" style="font-size:15px">
                    {canInfo.rxPackets !== null ? Math.round(canInfo.rxPackets) : "—"}
                    <small>/ {canInfo.txPackets !== null ? Math.round(canInfo.txPackets) : "—"}</small>
                  </div>
                  <div class="foot">
                    {canInfo.rxBytes !== null || canInfo.txBytes !== null
                      ? `RX ${fmtBytesCompact(canInfo.rxBytes)} · TX ${fmtBytesCompact(canInfo.txBytes)}`
                      : "Delta frames / 1.5 s tick"}
                  </div>
                  {#if canActivityHist.length > 1}
                    <Spark values={canActivityHist} series={1} />
                  {/if}
                </div>
              </div>

              {#if canInfo.totalPackets === 0}
                <Notice
                  tone="info"
                  dismissible={false}
                  style="margin:8px 12px"
                  text={`CAN interface ${canInfo.ifaceName} is present (${canInfo.state}) with 0 frames received so far — bus is currently on standby.`}
                />
              {/if}

              <div class="pb sc-hw-cards">
                {#each canInfo.devices as cdev, idx (`can:${cdev.name}:${idx}`)}
                  <div class="sc-card">
                    <div class="sc-card-head">
                      <span class="dot {devTone(cdev) === 'neu' ? 'off' : devTone(cdev)}"></span>
                      <b class="mono">{cdev.shown}</b>
                      <span class="sp"></span>
                      <span class="chip {devTone(cdev)}">{cdev.health ?? cdev.state ?? "live"}</span>
                    </div>
                    <div class="sc-card-body">
                      {#each cdev.readings as r, rIdx (`can:${cdev.name}:${r.name}:${rIdx}`)}
                        <div class="sc-kv-row">
                          <span class="faint mono">{r.name}</span>
                          <b class="mono">{fmtReading(r)}</b>
                        </div>
                      {/each}
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </section>
        </div>
      {:else if tab === "orion"}
        <!-- Dedicated Orion & NT4 Configuration + Resources & Gateway Management -->
        <div class="sc-scroll" data-panel="controller-orion">
          <!-- Orion Node Status Card -->
          <section class="panel sc-block">
            <div class="ph">
              <h2>Orion Node Status</h2>
              <span class="chip ok"><span class="dot ok pulse"></span>Connected</span>
              {#if status?.gateway}<span class="chip info">Gateway</span>{/if}
              <span class="grow"></span>
              <button type="button" class="btn sm quiet" disabled={nt4Loading} onclick={() => void loadOrionConfig(true)}>
                <Icon name="retry" />{nt4Loading ? "Loading…" : "Reload Config"}
              </button>
            </div>
            <div class="pb flush tiles">
              <div class="tile">
                <div class="lbl">Node Name</div>
                <div class="val mono" style="font-size:14px">{status?.node?.name ?? nameOf(device)}</div>
                <div class="foot">Orion ID: {orionTargetId}</div>
              </div>
              <div class="tile">
                <div class="lbl">Node State</div>
                <div class="val" style="font-size:15px">{status?.node?.state ?? "running"}</div>
                <div class="foot">{status?.node?.recovery_why ?? "Nominal operation"}</div>
              </div>
              <div class="tile">
                <div class="lbl">Orion Version</div>
                <div class="val mono" style="font-size:15px">{status?.orion_version ?? "—"}</div>
                <div class="foot">{status?.node?.clock ? `Clock ${status.node.clock}` : "Orion :9200"}</div>
              </div>
              <div class="tile">
                <div class="lbl">Host &amp; mDNS</div>
                <div class="val mono" style="font-size:14px">{status?.host ?? device.ip ?? "—"}</div>
                <div class="foot">{device.mdns_host ?? hostInfo?.hostname ?? "Local network"}</div>
              </div>
            </div>
          </section>

          <!-- Hostname & NT4 Config Grid -->
          <div class="sc-two-col">
            <!-- Hostname Card -->
            <section class="panel">
              <div class="ph">
                <h2>Controller Hostname</h2>
                <span class="grow"></span>
                {#if hostInfo?.default_hostname}
                  <span class="chip neu mono">default: {hostInfo.default_hostname}</span>
                {/if}
              </div>
              <div class="pb" style="display:flex;flex-direction:column;gap:8px">
                {#if hostUnavailable}
                  <Notice
                    tone="info"
                    dismissible={false}
                    text={`Hostname RPC is not exposed on this controller Orion node (${hostUnavailable}).`}
                  />
                {:else}
                  <label class="field-lbl">
                    <span class="faint">mDNS / System Hostname</span>
                    <input
                      class="inp mono"
                      bind:value={hostInput}
                      placeholder={hostInfo?.default_hostname || "systemcore"}
                    />
                  </label>
                  <div style="display:flex;gap:6px;flex-wrap:wrap">
                    <button type="button" class="btn sm pri" disabled={hostSaving || !hostInput.trim()} onclick={() => saveHostname(false)}>
                      {hostSaving ? "Saving…" : "Apply Hostname"}
                    </button>
                    <button type="button" class="btn sm quiet" disabled={hostSaving} onclick={() => saveHostname(true)}>
                      Reset Default
                    </button>
                  </div>
                {/if}
                {#if hostNote}
                  <Notice tone={hostNote.tone} text={hostNote.text} ondismiss={() => (hostNote = null)} />
                {/if}
              </div>
            </section>

            <!-- NT4 Bridge Configuration Card -->
            <section class="panel">
              <div class="ph">
                <h2>NetworkTables 4 (NT4)</h2>
                <span class="grow"></span>
                {#if nt4State}
                  <span class="chip {nt4State.connected ? 'ok' : nt4State.supported ? 'neu' : 'warn'}">
                    {nt4State.connected ? "Connected" : nt4State.status || (nt4State.supported ? "Configured" : "Not supported")}
                  </span>
                {/if}
              </div>
              <div class="pb" style="display:flex;flex-direction:column;gap:8px">
                {#if nt4Unavailable}
                  <Notice
                    tone="info"
                    dismissible={false}
                    text={`NT4 RPC is not exposed on this controller Orion node (${nt4Unavailable}).`}
                  />
                {:else}
                  <div class="nt4-grid">
                    <label class="field-lbl">
                      <span class="faint">FRC Team #</span>
                      <input
                        class="inp mono"
                        type="number"
                        min="1"
                        max="25599"
                        bind:value={nt4Team}
                        oninput={() => (nt4Server = teamToServer(Number(nt4Team) || 1))}
                      />
                    </label>
                    <label class="field-lbl">
                      <span class="faint">NT4 Server</span>
                      <input class="inp mono" bind:value={nt4Server} placeholder="10.0.0.2" />
                    </label>
                    <label class="field-lbl">
                      <span class="faint">Client Name</span>
                      <input class="inp mono" bind:value={nt4Name} placeholder={nameOf(device)} />
                    </label>
                    <label class="field-lbl">
                      <span class="faint">Period (ms)</span>
                      <input class="inp mono" type="number" min="5" max="5000" bind:value={nt4PeriodMs} />
                    </label>
                  </div>
                  <label class="field-lbl">
                    <span class="faint">Publish rules (comma-separated)</span>
                    <input class="inp mono" bind:value={nt4PublishText} placeholder="lemnos.*, styx.*" />
                  </label>
                  <label class="field-lbl">
                    <span class="faint">Accept rules (comma-separated)</span>
                    <input class="inp mono" bind:value={nt4AcceptText} placeholder="robot.*" />
                  </label>
                  <div style="display:flex;gap:6px;flex-wrap:wrap">
                    <button type="button" class="btn sm pri" disabled={nt4Saving} onclick={applyNt4Live}>
                      {nt4Saving ? "Applying…" : "Apply NT4"}
                    </button>
                    <button type="button" class="btn sm quiet" disabled={nt4Saving} onclick={resetNt4Live}>
                      Reset Defaults
                    </button>
                  </div>
                {/if}
                {#if nt4Note}
                  <Notice tone={nt4Note.tone} text={nt4Note.text} ondismiss={() => (nt4Note = null)} />
                {/if}
              </div>
            </section>
          </div>

          <!-- Full Orion Resources & Gateway Boards -->
          <div class="sc-two-col">
            <section class="panel">
              <div class="ph">
                <h2>Exposed Orion Resources</h2>
                <span class="grow"></span>
                <span class="chip neu mono">{status?.resources.length ?? 0}</span>
              </div>
              <div class="pb" style="display:flex;flex-direction:column;gap:6px">
                {#each status?.resources ?? [] as res, idx (`orion-res:${idx}:${typeof res === "string" ? res : res.name}`)}
                  <div class="prod-row">
                    <b class="mono">{typeof res === "string" ? res : res.name}</b>
                    <span class="sp"></span>
                    {#if typeof res !== "string"}
                      <span class="faint mono" style="font-size:10.5px">{res.kind}</span>
                      <span class="chip ok">{res.state}</span>
                    {:else}
                      <span class="chip ok">active</span>
                    {/if}
                  </div>
                {:else}
                  <div class="empty-box" style="margin:0"><div>No Orion resources reported yet.</div></div>
                {/each}
              </div>
            </section>

            <section class="panel">
              <div class="ph">
                <h2>Gateway Boards Behind Controller</h2>
                <span class="grow"></span>
                <span class="chip neu mono">{status?.boards_behind.length ?? 0} USB</span>
              </div>
              <div class="pb" style="display:flex;flex-direction:column;gap:6px">
                {#each status?.boards_behind ?? [] as board, idx (`orion-behind:${board.port}:${board.serial ?? ""}:${idx}`)}
                  <div class="prod-row">
                    <div style="min-width:0">
                      <div style="display:flex;align-items:center;gap:6px">
                        <b class="mono">USB {board.port}</b>
                        <span class="chip info">{board.models.join(", ") || "Bootloader board"}</span>
                      </div>
                      <div class="faint mono" style="font-size:10.5px">{board.serial ?? "USB boot-ROM"}</div>
                    </div>
                    <span class="sp"></span>
                    <button type="button" class="btn sm pri" disabled={!!busy} onclick={() => flashBehind(board)}>
                      <Icon name="bolt" />{busy === `flash:${board.port}` ? "Flashing…" : "Flash"}
                    </button>
                  </div>
                {:else}
                  <div class="empty-box" style="margin:0">
                    <div>No boards in USB boot mode behind this controller gateway.</div>
                  </div>
                {/each}
              </div>
            </section>
          </div>
        </div>
      {:else if tab === "logs"}
        <!-- Live Controller Logs Viewer -->
        <section class="panel fill" style="min-height:0" data-panel="controller-logs">
          <div class="ph">
            <h2>Controller Service Logs</h2>
            <span class="chip neu mono">{shownCtrlLogs.length} lines</span>
            {#if ctrlLogFiles.length > 0}
              <span class="chip ok mono">{ctrlLogFiles.length} log {ctrlLogFiles.length === 1 ? "file" : "files"}</span>
            {/if}
            <span class="grow"></span>
            <button type="button" class="btn sm quiet" disabled={ctrlLogsFetching} onclick={() => void fetchControllerLogs(true)}>
              <Icon name="retry" />{ctrlLogsFetching ? "Reading…" : "Refresh"}
            </button>
            <button type="button" class="btn sm quiet" onclick={() => (logsClearedAtMs = Date.now())}>Clear</button>
            <button type="button" class="btn sm quiet" disabled={shownCtrlLogs.length === 0} onclick={copyLogs}>
              {copiedLogs ? "Copied" : "Copy"}
            </button>
          </div>
          <div class="subbar" style="flex-wrap:wrap">
            <div class="seg" role="radiogroup" aria-label="Unit filter">
              {#each ctrlLogUnits as u, idx (`${u.id}:${idx}`)}
                <button type="button" class:on={logUnit === u.id} onclick={() => (logUnit = u.id)}>{u.label}</button>
              {/each}
            </div>
            <div class="seg" role="radiogroup" aria-label="Severity filter">
              <button type="button" class:on={logFilter === "all"} onclick={() => (logFilter = "all")}>All</button>
              <button type="button" class:on={logFilter === "warn"} onclick={() => (logFilter = "warn")}>Warn &amp; Err</button>
              <button type="button" class:on={logFilter === "err"} onclick={() => (logFilter = "err")}>Errors</button>
            </div>
            <span class="sp"></span>
            <input class="inp" style="width:210px;height:22px" placeholder="Search controller logs…" bind:value={logSearch} />
          </div>
          {#if ctrlLogsUnavailable}
            <Notice
              tone="info"
              dismissible={false}
              style="margin:6px 10px 0"
              text={`Live journal/log file root is unavailable on this controller (${ctrlLogsUnavailable}). Showing Atlas controller activity below.`}
            />
          {/if}
          <div class="pb log-scroll" style="flex:1;min-height:0">
            {#each shownCtrlLogs as row, idx (`${row.key}:${idx}`)}
              <div class="log-ln">
                <span class="log-time mono">{row.time}</span>
                <span class="unit-tag mono">{row.unit}</span>
                <span class="log-lvl lv-{row.level} mono">{row.level}</span>
                <span class="log-msg mono">{row.text}</span>
              </div>
            {:else}
              <div class="empty-box" style="margin:0">No controller log entries match the active filter.</div>
            {/each}
          </div>
        </section>
      {:else}
        <!-- Updates Tab: Bundle Install/Update/Remove, Web UI links, Extension .ipks, Advanced Core Modules, SSH Overrides -->
        <div class="sc-scroll" data-panel="controller-updates">
          {#if notice}
            <div data-controller-notice>
              <Notice
                tone={notice.tone}
                text={notice.text}
                spinning={busy === "install"}
                ondismiss={() => (notice = null)}
              />
            </div>
          {/if}

          <!-- Bundle Management Card -->
          <section class="panel sc-block">
            <div class="ph">
              <h2>SystemCore Bundle &amp; Web Interfaces</h2>
              <span class="chip {bundleNeedsUpdate ? 'warn' : 'ok'}">
                {bundleNeedsUpdate ? "Update available" : "Up to date"}
              </span>
              <span class="grow"></span>
              {#if status?.orion_version}
                <span class="chip neu mono">Orion {status.orion_version}</span>
              {/if}
            </div>
            <div class="pb" style="display:flex;flex-direction:column;gap:10px">
              <div class="prod-row" style="flex-wrap:wrap">
                <div style="min-width:200px;flex:1">
                  <b>Complete SystemCore Bundle</b>
                  <div class="faint" style="font-size:11px">
                    Atomic <code>opkg</code> install/update of <code>orion</code>, <code>lemnosd</code>, <code>lemnos-orion</code>, <code>atlas-gateway</code>, and <code>helios-api</code> over SSH (never reflashes SystemCore OS).
                  </div>
                </div>
                <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center">
                  {#if confirmRemove}
                    <button type="button" class="btn sm danger" data-controller-remove-confirm disabled={!!busy} onclick={removeOrion}>
                      Confirm remove
                    </button>
                    <button type="button" class="btn sm quiet" onclick={() => (confirmRemove = false)}>Cancel</button>
                  {:else}
                    <button
                      type="button"
                      class="btn sm {bundleNeedsUpdate ? 'pri' : ''}"
                      data-controller-install
                      disabled={!!busy}
                      onclick={installOrion}
                    >
                      <Icon name="download" />{busy === "install" ? "Updating Bundle…" : bundleNeedsUpdate ? "Update SystemCore Bundle" : "Reinstall / Update Bundle"}
                    </button>
                    <button type="button" class="btn sm danger" data-controller-remove disabled={!!busy} onclick={() => (confirmRemove = true)}>
                      Remove Bundle
                    </button>
                  {/if}
                </div>
              </div>

              <div style="display:flex;gap:8px;flex-wrap:wrap">
                {#if !IS_WEB_MODE && (status?.host || device.ip)}
                  <button type="button" class="btn sm pri" data-open-atlas-web onclick={openAtlasWeb}>
                    <Icon name="external" />Open Atlas Web UI (:5808)
                  </button>
                {/if}
                {#if device.ip || status?.host}
                  <button type="button" class="btn sm quiet" onclick={openControllerWeb}>
                    <Icon name="external" />Open Controller Web (:4800)
                  </button>
                {/if}
              </div>
            </div>
          </section>

          <!-- Extension .ipk Packages -->
          <section class="panel sc-block">
            <div class="ph">
              <h2>Extension .ipk Packages</h2>
              <span class="chip neu mono">{extraProducts.length} available</span>
            </div>
            <div class="pb" style="display:flex;flex-direction:column;gap:6px">
              {#each extraProducts as prod, idx (`upd-ext:${prod.name}:${idx}`)}
                <div class="prod-row" data-product={prod.name}>
                  <div style="min-width:0">
                    <div style="display:flex;align-items:center;gap:6px">
                      <b>{prod.name}</b>
                      <span class="chip {prod.offer === 'current' ? 'ok' : prod.offer === 'update' ? 'warn' : 'neu'} mono">
                        {prod.installed_version ?? prod.version}
                      </span>
                    </div>
                    <div class="faint ell" style="font-size:10.5px">{prod.description ?? "Controller extension package"}</div>
                  </div>
                  <span class="sp"></span>
                  {#if prod.offer === "current"}
                    <button type="button" class="btn sm quiet" disabled={!!busy} onclick={() => productAction(prod.name, true)}>Remove</button>
                  {:else}
                    <button type="button" class="btn sm pri" disabled={!!busy} onclick={() => productAction(prod.name, false)}>
                      {prod.offer === "update" ? "Update" : "Install"}
                    </button>
                  {/if}
                </div>
              {:else}
                <div class="empty-box" style="margin:0"><div>No optional extension `.ipk` packages in the current catalog.</div></div>
              {/each}

              {#if coreBundleProducts.length > 0}
                <details class="adv-pkgs">
                  <summary class="faint">Advanced Packages ({coreBundleProducts.length} core bundle .ipk modules)</summary>
                  <div style="display:flex;flex-direction:column;gap:6px;margin-top:8px">
                    {#each coreBundleProducts as prod, idx (`upd-core:${prod.name}:${idx}`)}
                      <div class="prod-row" data-product={prod.name}>
                        <div style="min-width:0">
                          <div style="display:flex;align-items:center;gap:6px">
                            <b class="mono" style="font-size:11.5px">{prod.name}</b>
                            <span class="chip {prod.offer === 'current' ? 'ok' : prod.offer === 'update' ? 'warn' : 'neu'} mono">
                              {prod.installed_version ?? prod.version}
                            </span>
                          </div>
                          <div class="faint ell" style="font-size:10.5px">{prod.description ?? "Core SystemCore bundle component"}</div>
                        </div>
                        <span class="sp"></span>
                        {#if prod.offer === "current"}
                          <button type="button" class="btn sm quiet" disabled={!!busy} onclick={() => productAction(prod.name, true)}>Remove</button>
                        {:else}
                          <button type="button" class="btn sm quiet" disabled={!!busy} onclick={() => productAction(prod.name, false)}>
                            {prod.offer === "update" ? "Update" : "Install"}
                          </button>
                        {/if}
                      </div>
                    {/each}
                  </div>
                </details>
              {/if}
            </div>
          </section>

          <!-- SSH Credentials & Catalog Overrides Fold -->
          <section class="panel sc-block">
            <details class="ssh-fold" style="border-top:0">
              <summary class="faint"><b>SSH Credentials &amp; Package Catalog Overrides</b> (automatic by default)</summary>
              <div class="ssh-grid">
                <input class="inp mono" placeholder="SSH user (auto: systemcore / admin / root)" bind:value={sshUser} />
                <input class="inp mono" type="password" placeholder="SSH password (optional)" bind:value={sshPassword} />
                <input class="inp mono" placeholder="Private key path (optional)" bind:value={sshKey} />
                <input class="inp mono" placeholder="Product .ipk catalog dir (auto-detected)" bind:value={catalogDir} />
              </div>
              <div style="margin-top:8px;display:flex;gap:6px">
                <button type="button" class="btn sm" disabled={loading || !!busy} onclick={refresh}>
                  <Icon name="retry" />Apply &amp; Refresh Status
                </button>
              </div>
            </details>
          </section>
        </div>
      {/if}
    {/if}
  </Page>
{/if}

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
  .sc-scroll {
    min-height: 0;
    min-width: 0;
    height: 100%;
    overflow-y: auto;
    overflow-x: hidden;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-right: 2px;
  }
  .sc-block {
    flex: none;
  }
  .sc-two-col {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
    flex: none;
  }
  @media (max-width: 960px) {
    .sc-two-col {
      grid-template-columns: 1fr;
    }
  }
  .ssh-fold {
    border-top: 1px solid var(--hairline);
    padding: 8px 12px;
    background: var(--inset);
    font-size: 11px;
  }
  .ssh-fold summary {
    cursor: pointer;
    user-select: none;
  }
  .ssh-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 6px;
    margin-top: 8px;
  }
  .setup-body {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
    overflow-y: auto;
  }
  .setup-card {
    max-width: 520px;
    width: 100%;
    padding: 20px 22px;
    border-radius: 8px;
    border: 1px solid var(--glass-border);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .setup-icon {
    width: 34px;
    height: 34px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    background: var(--accent-tint);
    color: var(--accent-text);
  }
  .setup-card h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .setup-card p {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
  }
  .setup-list {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11.5px;
    line-height: 1.45;
  }
  .prod-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    min-width: 0;
  }
  .sc-hw-cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 10px;
    border-top: 1px solid var(--hairline);
  }
  .sc-card {
    border: 1px solid var(--glass-border);
    border-radius: 6px;
    background: var(--inset);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .sc-card-head {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 7px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
    min-width: 0;
  }
  .sc-card-body {
    padding: 9px 10px;
    display: flex;
    flex-direction: column;
    gap: 7px;
    min-width: 0;
  }
  .sc-kv-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
    min-width: 0;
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
  .mem-cached {
    background: var(--info);
    opacity: 0.65;
    height: 100%;
  }
  .mem-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px 12px;
    font-size: 11px;
  }
  .mem-grid > div {
    display: flex;
    justify-content: space-between;
    gap: 6px;
  }
  .sc-diag-fold {
    border-top: 1px solid var(--hairline);
    background: var(--inset);
  }
  .sc-diag-fold summary {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    cursor: pointer;
    user-select: none;
    list-style: none;
    font-size: 11px;
  }
  .sc-diag-fold summary::-webkit-details-marker {
    display: none;
  }
  .sc-diag-table {
    border-top: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
  }
  .sc-diag-row {
    display: grid;
    grid-template-columns: 12px minmax(110px, 0.8fr) minmax(64px, 0.45fr) 76px minmax(0, 1.8fr);
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border-bottom: 1px solid var(--hairline);
    font-size: 11px;
  }
  .sc-diag-row:last-child {
    border-bottom: 0;
  }
  .field-lbl {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
    min-width: 0;
  }
  .nt4-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
  .subbar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass-strong);
    flex: none;
    min-width: 0;
  }
  .log-scroll {
    overflow-y: auto;
    overflow-x: auto;
    display: flex;
    flex-direction: column;
    gap: 0;
    padding: 4px 0;
  }
  .log-ln {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 4px 12px;
    font-size: 11px;
    line-height: 1.45;
    border-bottom: 1px solid var(--hairline);
  }
  .log-time {
    color: var(--fg-faint);
    font-size: 10px;
    flex: none;
    min-width: 68px;
  }
  .unit-tag {
    padding: 0 5px;
    border-radius: 3px;
    background: var(--neutral-bg);
    color: var(--fg-muted);
    font-size: 10px;
    flex: none;
  }
  .log-lvl {
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    flex: none;
    min-width: 34px;
  }
  .log-msg {
    flex: 1;
    min-width: 0;
    white-space: pre-wrap;
    word-break: break-word;
    color: var(--fg);
  }
  .sp {
    flex: 1;
  }
  .adv-pkgs {
    margin-top: 6px;
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11.5px;
  }
  .adv-pkgs summary {
    cursor: pointer;
    user-select: none;
    font-weight: 500;
  }
</style>
