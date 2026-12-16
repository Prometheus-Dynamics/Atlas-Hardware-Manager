<script lang="ts">
  // Live F6 SystemCore controller screen:
  // - Honest state presentation when Orion is not installed (clean setup card, zero dimmed fake data)
  // - Unified Raze-style tabbed workspace once Orion is live:
  //   Overview · Hardware · CAN Bus · Orion & NT4 · Logs · Updates
  // - Merges `controller.hardware` 1.2 s single-flight polling + live `board:<orionBoardId>` Orion telemetry
  // - Reuses `HardwareCharts.svelte` (Hardware tab) & `OrionTopicsWorkspace.svelte` (Orion & NT4 tab)
  // - High-density multi-bus CAN Monitor supporting all 5 SPI CAN buses (`can_s0`..`can_s4`)
  import { untrack } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon, { type IconName } from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import Notice from "../ui/Notice.svelte";
  import Spark from "../ui/Spark.svelte";
  import HardwareCharts from "../board/HardwareCharts.svelte";
  import ImuViewer from "../board/ImuViewer.svelte";
  import OrionTopicsWorkspace from "../vision/OrionTopicsWorkspace.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import { app, breadcrumb, inventory, topic } from "../stores/app.svelte";
  import { nameOf, stateOf } from "../devices/state";
  import { eventTime } from "../ui/format";
  import { getBoardHostname, setBoardHostname, type HostnameInfo } from "../board/nt4";
  import type { BoardAction, BoardDevice, BoardReading, BoardView } from "../board/types";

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
    /** Null when the controller's package list could not be read. */
    orion_installed: boolean | null;
    orion_version: string | null;
    orion_reachable: boolean;
    gateway: boolean;
    node: { name: string; state: string | null; clock: string | null; recovery_why: string | null } | null;
    resources: ResourceItem[];
    products: ProductOffer[];
    boards_behind: BehindBoard[];
    hardware?: HardwareDevice[];
    /** Why `hardware` is empty when the read could not be made (no session, or the read did not get through). */
    hardware_error?: string | null;
    ssh_error: string | null;
  };

  type CanBusRateTracker = {
    lastTs: number;
    lastRx: number | null;
    lastTx: number | null;
    rxRate: number | null;
    txRate: number | null;
    rxHist: number[];
    txHist: number[];
  };

  type CanBusEntry = {
    key: string;
    iface: string;
    shown: string;
    bus: string | null;
    state: string;
    stateTone: "ok" | "warn" | "err" | "neu";
    bitrateLabel: string;
    busLoad: number | null;
    busLoadEstimated: boolean;
    rxFrames: number | null;
    txFrames: number | null;
    rxErrors: number | null;
    txErrors: number | null;
    busOff: number | null;
    restarts: number | null;
    rxBytes: number | null;
    txBytes: number | null;
    rxRate: number | null;
    txRate: number | null;
    rxHist: number[];
    txHist: number[];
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
  const hasDevice = $derived(device !== undefined);
  const word = $derived(device ? stateOf(device) : undefined);
  const teamNum = $derived(device?.identity.attributes["team"] ?? "—");

  let tab = $state<ScTab>("overview");
  let status = $state<ControllerStatus | null>(null);
  let liveHardware = $state<HardwareDevice[]>([]);
  // The last hardware read's reason for showing nothing (controller.hardware), shown instead of a blank list.
  let hardwareError = $state<string | null>(null);
  let hwHistories = $state<Record<string, number[]>>({});
  let polledHwTs = $state<number>(0);
  let hwLastTs = $state<number>(0);
  let cpuHist = $state<number[]>([]);
  let tempHist = $state<number[]>([]);
  let memHist = $state<number[]>([]);
  let storageHist = $state<number[]>([]);
  let canBusRates = $state<Record<string, CanBusRateTracker>>({});
  let loading = $state(false);
  let busy = $state("");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let confirmRemove = $state(false);

  // Optional SSH overrides (leave user blank so Atlas automatically tries systemcore -> admin -> root).
  let sshUser = $state("");
  let sshPassword = $state("");
  let sshKey = $state("");
  let catalogDir = $state("");

  // Hostname configuration state (shown in Updates tab alongside bundle & SSH settings).
  let hostLoadedFor = "";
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

  // Resolve the linked Orion board ID (via `device.orion_id`, matching IP in inventory, or controller `id`).
  const linkedOrionDevice = $derived.by(() => {
    if (device?.orion_id) {
      return inventory().devices.find((d) => d.id === device.orion_id) ?? null;
    }
    const myIp = status?.host ?? device?.ip ?? device?.identity.address ?? "";
    if (!myIp) return null;
    return (
      inventory().devices.find(
        (d) =>
          d.id !== id &&
          d.role !== "controller" &&
          (d.ip === myIp || d.identity.address === myIp),
      ) ?? null
    );
  });

  const orionBoardId = $derived(device?.orion_id || linkedOrionDevice?.id || id);
  const orionBoard = $derived(orionBoardId ? topic<BoardView>(`board:${orionBoardId}`) : undefined);
  const orionReadMs = $derived(orionBoard?.read_ms ?? 0);

  // The controller's own Orion node answering (the inventory's `orion_ready`) is proof Orion is up; the SSH status
  // can only add to it. Before, a status read replaced it, and a controller whose node answered read "Needs Orion".
  const hasOrion = $derived(
    device?.orion_ready === true || (status !== null && Boolean(status.orion_installed || status.orion_reachable)),
  );
  // Answering now, which is more than having it installed.
  const orionAnswers = $derived(device?.presence === "online" && (device.orion_ready === true || status?.orion_reachable === true));
  // Pure primitive effect triggers (Svelte 5 `===` equality prevents inventory-tick teardown storms).
  const openBoardTarget = $derived(app.ready && hasDevice && hasOrion ? orionBoardId : "");
  const statusTarget = $derived(app.ready && hasDevice ? id : "");
  const hwPollTarget = $derived(app.ready && hasDevice && hasOrion ? id : "");

  const checkingInitial = $derived(loading && status === null && device?.orion_ready === undefined);
  const coreBundleProducts = $derived(
    (status?.products ?? []).filter((p) => p.name.startsWith("systemcore-")),
  );
  const extraProducts = $derived(
    (status?.products ?? []).filter((p) => !p.name.startsWith("systemcore-")),
  );
  // With the package list unread nothing is known to be installed, so nothing is out of date or up to date.
  const bundleKnown = $derived(coreBundleProducts.length > 0 && !status?.ssh_error);
  const bundleNeedsUpdate = $derived(bundleKnown && coreBundleProducts.some((p) => p.offer !== "current"));

  // Keep the linked Orion board session open when Orion is reachable so `board:<orionBoardId>` and
  // `board_fast:<orionBoardId>` stream live hardware, actions, and animated charts.
  // Depends ONLY on primitive `openBoardTarget` so inventory updates never cause open/close storms.
  $effect(() => {
    const openId = openBoardTarget;
    if (!openId) return;
    let cancelled = false;
    let inFlight = false;
    let timer: number | undefined;

    const scheduleKeepalive = () => {
      if (cancelled) return;
      timer = window.setTimeout(() => {
        void poke();
      }, 9000);
    };

    const poke = async () => {
      if (cancelled || inFlight) return;
      inFlight = true;
      try {
        await call("board.open", { id: openId });
      } catch {
        // Transient error; next calm keepalive poke will retry.
      } finally {
        inFlight = false;
        scheduleKeepalive();
      }
    };

    void poke();
    return () => {
      cancelled = true;
      if (timer !== undefined) clearTimeout(timer);
      void call("board.close", { id: openId }).catch(() => {});
    };
  });

  function normalizeDeviceState(state: string | null | undefined): "running" | "retrying" | "off" | null {
    if (state === "running" || state === "retrying" || state === "off") return state;
    if (!state) return null;
    const lo = state.toLowerCase();
    if (lo === "ok" || lo === "active" || lo === "up" || lo === "live") return "running";
    if (lo === "degraded" || lo === "warn") return "retrying";
    if (lo === "stopped" || lo === "down") return "off";
    return null;
  }

  function fmtReadingValue(r: { number: number | null; text: string | null; unit: string | null }): string {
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
    if (val >= 1_000_000) return `${(val / 1_000_000).toFixed(val % 1_000_000 === 0 ? 0 : 2)} Mbps`;
    if (val >= 1_000) return `${(val / 1_000).toFixed(val % 1_000 === 0 ? 0 : 1)} kbps`;
    return unit ? `${val} ${unit}` : `${val} bps`;
  }

  function fmtCompactCount(val: number | null): string {
    if (val === null || !Number.isFinite(val)) return "—";
    const n = Math.round(val);
    if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
    if (n >= 10_000) return `${(n / 1_000).toFixed(1)}k`;
    return n.toLocaleString();
  }

  function fmtRate(rate: number | null): string {
    if (rate === null || !Number.isFinite(rate)) return "—";
    if (rate >= 1000) return `${(rate / 1000).toFixed(1)}k/s`;
    if (rate >= 10) return `${Math.round(rate)}/s`;
    return `${rate.toFixed(1)}/s`;
  }

  function mapToBoardDevice(dev: HardwareDevice, histories: Record<string, number[]>): BoardDevice {
    const readings: BoardReading[] = dev.readings.map((r) => {
      const key = `${dev.name}:${r.name}`;
      const hist = histories[key] ?? (r.number !== null && Number.isFinite(r.number) ? [r.number] : []);
      const isTemp = r.name.toLowerCase().includes("temp");
      return {
        name: r.name,
        number: r.number,
        text: r.text,
        unit: r.unit,
        kind: dev.kind,
        item: "value",
        low: null,
        high: null,
        warn_low: null,
        warn_high: null,
        settable: false,
        history: hist,
      };
    });
    return {
      name: dev.name,
      shown: dev.shown || dev.name,
      bus: dev.bus ?? null,
      kind: dev.kind ?? null,
      state: normalizeDeviceState(dev.state),
      reason: null,
      health: dev.health ?? null,
      health_reason: null,
      contracts: dev.contracts ?? [],
      listed: true,
      not_answering_for: null,
      readings,
    };
  }

  // Unified merged hardware list combining live Orion `board:<orionBoardId>.hardware` and
  // polled `controller.hardware` so whichever arrives first/fresher populates Vitals,
  // HardwareCharts, CAN Bus, and OrionTopicsWorkspace seamlessly!
  // Said where the hardware would be, while there is none: why the read shows nothing.
  const hardwareProblem = $derived(hardwareError ?? status?.hardware_error ?? null);

  const boardDevices = $derived.by((): BoardDevice[] => {
    const polled = liveHardware;
    const orionDevs = orionBoard?.hardware ?? [];
    if (orionDevs.length === 0 && polled.length === 0) return [];

    const byName = new Map<string, BoardDevice>();

    // Seed with Orion board devices first (richer metadata + server-side histories).
    for (const dev of orionDevs) {
      const enrichedReadings = dev.readings.map((r) => {
        const key = `${dev.name}:${r.name}`;
        const localHist = hwHistories[key];
        const history =
          r.history.length >= (localHist?.length ?? 0)
            ? r.history
            : (localHist ?? (r.number !== null ? [r.number] : []));
        return { ...r, history };
      });
      byName.set(dev.name, { ...dev, readings: enrichedReadings });
    }

    // Merge polled `controller.hardware` devices (adds SPI CAN buses, fills missing readings, updates latest values).
    for (const pdev of polled) {
      const existing = byName.get(pdev.name);
      if (!existing) {
        byName.set(pdev.name, mapToBoardDevice(pdev, hwHistories));
        continue;
      }
      const readingMap = new Map<string, BoardReading>(existing.readings.map((r) => [r.name, r]));
      for (const pr of pdev.readings) {
        const key = `${pdev.name}:${pr.name}`;
        const localHist = hwHistories[key];
        const prev = readingMap.get(pr.name);
        if (!prev) {
          readingMap.set(pr.name, {
            name: pr.name,
            number: pr.number,
            text: pr.text,
            unit: pr.unit,
            kind: pdev.kind,
            item: "value",
            low: null,
            high: null,
            warn_low: null,
            warn_high: null,
            settable: false,
            history: localHist ?? (pr.number !== null ? [pr.number] : []),
          });
        } else {
          const history =
            (localHist?.length ?? 0) > prev.history.length ? localHist! : prev.history;
          const polledFresher = polledHwTs > (orionBoard?.read_ms ?? 0);
          readingMap.set(pr.name, {
            ...prev,
            number: polledFresher
              ? (pr.number !== null ? pr.number : prev.number)
              : (prev.number !== null ? prev.number : pr.number),
            text: polledFresher
              ? (pr.text !== null ? pr.text : prev.text)
              : (prev.text !== null ? prev.text : pr.text),
            unit: prev.unit ?? pr.unit,
            history,
          });
        }
      }
      const contracts = Array.from(new Set([...(existing.contracts ?? []), ...(pdev.contracts ?? [])]));
      byName.set(pdev.name, {
        ...existing,
        bus: existing.bus ?? pdev.bus ?? null,
        kind: existing.kind ?? pdev.kind ?? null,
        contracts,
        readings: Array.from(readingMap.values()),
      });
    }

    return Array.from(byName.values());
  });

  const boardActions = $derived<BoardAction[]>(orionBoard?.actions ?? []);

  function extractVitals(devs: BoardDevice[]) {
    const findReading = (
      devPred: (d: BoardDevice) => boolean,
      names: string[],
      unitHint?: string,
    ): BoardReading | null => {
      const matching = devs.filter(devPred);
      // Search exact reading names across all matching devices first (prevents cross-device partial steals).
      for (const n of names) {
        for (const d of matching) {
          const exact = d.readings.find((x) => x.number !== null && x.name.toLowerCase() === n);
          if (exact && exact.number !== null) return exact;
        }
      }
      for (const n of names) {
        for (const d of matching) {
          const r = d.readings.find((x) => x.number !== null && x.name.toLowerCase().includes(n));
          if (r && r.number !== null) return r;
        }
      }
      if (unitHint) {
        for (const d of matching) {
          const r = d.readings.find((x) => x.number !== null && (x.unit ?? "").toLowerCase().includes(unitHint));
          if (r && r.number !== null) return r;
        }
      }
      return null;
    };
    const findNum = (devPred: (d: BoardDevice) => boolean, names: string[], unitHint?: string): number | null =>
      findReading(devPred, names, unitHint)?.number ?? null;
    const findText = (devPred: (d: BoardDevice) => boolean, names: string[]): string | null => {
      const matching = devs.filter(devPred);
      for (const n of names) {
        for (const d of matching) {
          const exact = d.readings.find((x) => x.text !== null && x.name.toLowerCase() === n);
          if (exact && exact.text !== null) return exact.text;
        }
      }
      for (const n of names) {
        for (const d of matching) {
          const r = d.readings.find((x) => x.text !== null && x.name.toLowerCase().includes(n));
          if (r && r.text !== null) return r.text;
        }
      }
      return null;
    };

    const anyDev = () => true;
    const isCpu = (d: BoardDevice) => {
      const hay = `${d.name} ${d.kind ?? ""}`.toLowerCase();
      return (
        hay.includes("stats") ||
        hay.includes("cpu") ||
        (d.contracts ?? []).includes("system.stats/1") ||
        d.readings.some((r) => r.name === "cpu_busy" || r.name === "usage")
      );
    };
    const isMem = (d: BoardDevice) => {
      const hay = `${d.name} ${d.kind ?? ""}`.toLowerCase();
      return (
        hay.includes("stats") ||
        hay.includes("mem") ||
        (d.contracts ?? []).includes("system.stats/1") ||
        d.readings.some((r) => r.name === "mem_total_kib" || r.name === "mem_available_kib" || r.name === "total_mb")
      );
    };
    const isTherm = (d: BoardDevice) => {
      const hay = `${d.name} ${d.kind ?? ""}`.toLowerCase();
      return (
        hay.includes("therm") ||
        hay.includes("temp") ||
        (d.contracts ?? []).some((c) => c.startsWith("thermal/")) ||
        d.readings.some((r) => r.name === "temperature" || r.name === "soc_temp" || r.name === "cpu_temp")
      );
    };
    const isCpuTherm = (d: BoardDevice) => isTherm(d) && /cpu|soc/i.test(`${d.name} ${d.shown}`);
    const isStorage = (d: BoardDevice) => {
      const hay = `${d.name} ${d.kind ?? ""}`.toLowerCase();
      return (
        hay.includes("stor") ||
        hay.includes("disk") ||
        hay.includes("fs") ||
        (d.contracts ?? []).some((c) => c.startsWith("storage/")) ||
        d.readings.some((r) => r.name === "used_permille" || r.name === "available_kib" || r.name === "used_pct")
      );
    };
    const isRootStorage = (d: BoardDevice) =>
      isStorage(d) && (d.name.toLowerCase().includes("root") || d.shown.includes("/"));

    // CPU usage: live `lemnos.stats` publishes `cpu_busy` (0..1 fraction OR 0..100%); sim may publish `usage`.
    const cpuReading =
      findReading(isCpu, ["cpu_busy", "usage", "cpu_pct", "cpu_usage"]) ?? findReading(anyDev, ["cpu_busy"]);
    let cpuPct: number | null = null;
    if (cpuReading && cpuReading.number !== null && Number.isFinite(cpuReading.number)) {
      const unitLo = (cpuReading.unit ?? "").trim().toLowerCase();
      const isFraction =
        cpuReading.name.toLowerCase() === "cpu_busy" &&
        cpuReading.number >= 0 &&
        cpuReading.number <= 1.0 &&
        unitLo !== "%";
      cpuPct = Math.max(0, Math.min(100, isFraction ? cpuReading.number * 100 : cpuReading.number));
    }
    const load1 = findNum(anyDev, ["load_1m", "load1"]);
    const load5 = findNum(anyDev, ["load_5m", "load5"]);
    const load15 = findNum(anyDev, ["load_15m", "load15"]);
    const throttled = findText(isCpu, ["throttl"]);

    // SoC temperature: live `lemnos.cpu-thermal` publishes `temperature` (°C); sim may publish `soc_temp`/`cpu_temp`.
    const tempReading =
      findReading(isCpuTherm, ["temperature", "soc_temp", "cpu_temp", "temp", "celsius"], "°c") ??
      findReading(anyDev, ["soc_temp", "cpu_temp"]);
    let tempC: number | null = null;
    if (tempReading && tempReading.number !== null && Number.isFinite(tempReading.number)) {
      const unitLo = (tempReading.unit ?? "").trim().toLowerCase();
      const isMilli = unitLo === "mc" || unitLo === "m°c" || tempReading.number > 250;
      tempC = isMilli ? tempReading.number / 1000 : tempReading.number;
    }

    // Memory: live `lemnos.stats` publishes `mem_total_kib`, `mem_available_kib`, `mem_cached_kib`; sim may publish `used_mb`/`total_mb`.
    const totalKib = findNum(isMem, ["mem_total_kib"]) ?? findNum(anyDev, ["mem_total_kib"]);
    const availKib =
      findNum(isMem, ["mem_available_kib", "mem_free_kib"]) ??
      findNum(anyDev, ["mem_available_kib", "mem_free_kib"]);
    const cachedKib = findNum(isMem, ["mem_cached_kib"]) ?? findNum(anyDev, ["mem_cached_kib"]);
    const buffersKib = (findNum(isMem, ["mem_buffers_kib"]) ?? findNum(anyDev, ["mem_buffers_kib"])) ?? 0;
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

    // Storage: live `lemnos.storage-root` publishes `available_kib`, `total_kib`, `used_permille` (`used_permille / 10` = % used); sim may publish `used_pct`/`free_gb`/`total_gb`.
    const storAvailKib =
      findNum(isRootStorage, ["available_kib", "avail_kib", "free_kib"]) ??
      findNum(isStorage, ["available_kib", "avail_kib", "free_kib"]);
    const storTotalKib =
      findNum(isRootStorage, ["total_kib"]) ??
      findNum(isStorage, ["total_kib"]);
    const storUsedPermille =
      findNum(isRootStorage, ["used_permille"]) ??
      findNum(isStorage, ["used_permille"]);
    let storagePct: number | null = null;
    if (storUsedPermille !== null && Number.isFinite(storUsedPermille)) {
      storagePct = Math.max(0, Math.min(100, storUsedPermille / 10));
    } else if (storTotalKib !== null && storTotalKib > 0 && storAvailKib !== null) {
      storagePct = Math.max(0, Math.min(100, ((storTotalKib - storAvailKib) / storTotalKib) * 100));
    } else {
      storagePct =
        findNum(isRootStorage, ["used_pct", "use_pct", "percent", "usage"], "%") ??
        findNum(isStorage, ["used_pct", "use_pct", "percent", "usage"], "%");
    }

    const storageFreeGb =
      storAvailKib !== null
        ? storAvailKib / (1024 * 1024)
        : (findNum(isRootStorage, ["free_gb", "avail_gb", "free_gib"]) ??
          findNum(isStorage, ["free_gb", "avail_gb", "free_gib"]));
    const storageTotalGb =
      storTotalKib !== null
        ? storTotalKib / (1024 * 1024)
        : (findNum(isRootStorage, ["total_gb", "size_gb", "total_gib"]) ??
          findNum(isStorage, ["total_gb", "size_gb", "total_gib"]));

    // Network links (`eth0`, `usb0`, etc.) — excludes dedicated CAN devices which have their own summary.
    const netIfaces: { devName: string; devShown: string; name: string; detail: string; up: boolean }[] = [];
    for (const d of devs) {
      if (isDedicatedCanDevice(d)) continue;
      const lo = `${d.name} ${d.shown} ${d.kind ?? ""} ${d.bus ?? ""}`.toLowerCase();
      if (!lo.includes("net") && !lo.includes("eth") && !lo.includes("iface")) continue;
      const carrierR = d.readings.find((r) => {
        const rn = r.name.toLowerCase();
        return rn === "carrier" || rn === "operstate" || rn === "link" || rn === "link_up";
      });
      // A device that does not say its carrier is not known to be a link, up or down.
      if (carrierR && (carrierR.number !== null || carrierR.text !== null)) {
        const val = fmtReadingValue(carrierR);
        const up =
          carrierR.number !== null
            ? carrierR.number >= 1
            : !/\b(0|false|down|off|disconnected|no-carrier|stopped)\b/i.test(val);
        netIfaces.push({
          devName: d.name,
          devShown: d.shown,
          name: d.name.replace(/^lemnos\./, ""),
          detail: val,
          up,
        });
      }
    }

    // USB device count.
    let usbCount: number | null = null;
    for (const d of devs) {
      const lo = `${d.name} ${d.shown} ${d.kind ?? ""} ${d.bus ?? ""}`.toLowerCase();
      if (!lo.includes("usb")) continue;
      for (const r of d.readings) {
        if (r.number !== null && (r.name.toLowerCase().includes("device") || r.name.toLowerCase().includes("count"))) {
          usbCount = (usbCount ?? 0) + Math.round(r.number);
        }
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
    };
  }

  function isDedicatedCanDevice(d: {
    name: string;
    kind?: string | null;
    contracts?: string[];
    readings?: BoardReading[];
  }): boolean {
    // Lemnos's netdev says it outright (`is_can`, `if_type == ARPHRD_CAN`), and gives every interface the `can_*`
    // readings (zero when not CAN), so a SystemCore's eth0, usb0, usb1 and wlan0 are not buses (Lemnos ca72f3a4
    // contracts/system-netdev).
    const isCan = (d.readings ?? []).find((r) => r.name === "is_can");
    if (isCan) return isCan.number !== null ? isCan.number >= 1 : /^(1|true|on|yes)$/i.test((isCan.text ?? "").trim());
    if ((d.kind ?? "").toLowerCase() === "can") return true;
    if ((d.contracts ?? []).some((c) => c.toLowerCase() === "can/1" || c.toLowerCase().startsWith("can/"))) return true;
    if (/can[-_]?s?\d+/i.test(d.name)) return true;
    if (
      (d.readings ?? []).some(
        (r) => r.name === "can_state" || r.name === "can_bitrate" || r.name === "can_bus_off",
      )
    ) {
      return true;
    }
    return false;
  }

  const LEMNOS_CAN_STATES = ["unknown", "error-active", "error-warning", "error-passive", "bus-off", "stopped", "sleeping"];

  function canBusStateTone(rawState: string): "ok" | "warn" | "err" | "neu" {
    const up = rawState.trim().toUpperCase();
    if (/BUS[-_ ]?OFF|FAULT/.test(up)) return "err";
    if (/ERROR[-_ ]?WARNING|ERROR[-_ ]?PASSIVE|WARN|DEGRADED/.test(up)) return "warn";
    if (/ERROR[-_ ]?ACTIVE|\bUP\b|RUNNING|\bOK\b|\bACTIVE\b|\bON\b/.test(up)) return "ok";
    if (/ERR/.test(up)) return "err";
    return "neu";
  }

  function pickExactNum(readings: BoardReading[], keys: string[]): number | null {
    for (const k of keys) {
      const exact = readings.find((x) => x.number !== null && x.name.toLowerCase() === k);
      if (exact && exact.number !== null) return exact.number;
    }
    return null;
  }

  function extractCanBuses(devs: BoardDevice[], rates: Record<string, CanBusRateTracker>): CanBusEntry[] {
    const pickReading = (
      readings: BoardReading[],
      exactKeys: string[],
      partialKeys: string[] = [],
    ): BoardReading | null => {
      for (const k of exactKeys) {
        const exact = readings.find((x) => x.name.toLowerCase() === k);
        if (exact) return exact;
      }
      for (const k of partialKeys) {
        const partial = readings.find((x) => x.name.toLowerCase().includes(k));
        if (partial) return partial;
      }
      return null;
    };
    const pickNum = (
      readings: BoardReading[],
      exactKeys: string[],
      partialKeys: string[] = [],
    ): number | null => {
      const exact = pickExactNum(readings, exactKeys);
      if (exact !== null) return exact;
      for (const k of partialKeys) {
        const partial = readings.find((x) => x.number !== null && x.name.toLowerCase().includes(k));
        if (partial && partial.number !== null) return partial.number;
      }
      return null;
    };

    const dedicated = devs.filter(isDedicatedCanDevice);
    const out: CanBusEntry[] = [];

    for (const dev of dedicated) {
      // Interface label: `interface` ?? derived from device name (`lemnos.can-s0` -> `can_s0`).
      const ifaceR = pickReading(dev.readings, ["interface", "iface"]);
      const nameMatch = /(can[-_]?s?\d+)/i.exec(`${dev.name} ${dev.shown}`);
      const iface =
        (ifaceR?.text && ifaceR.text.trim()) ||
        (nameMatch
          ? nameMatch[1]!.toLowerCase().replace(/-/g, "_")
          : dev.name.replace(/^lemnos\./, "").replace(/-/g, "_"));

      // State: live SocketCAN `can_state` FIRST -> sim `bus_state` -> `state` -> `carrier` (1/"up"/"on" => "up", else "down").
      const stateR = pickReading(
        dev.readings,
        ["can_state", "bus_state", "state", "operstate", "status"],
        ["can_state", "bus_state"],
      );
      const carrierR = pickReading(dev.readings, ["carrier"]);
      // Lemnos's `can_state` is its own code (contracts/system-netdev `CAN_STATE_*`): 0 unknown, then error-active,
      // error-warning, error-passive, bus-off, stopped, sleeping. Unknown says nothing: the carrier says up or down.
      const lemnosCan = stateR?.name.toLowerCase() === "can_state" && stateR.number !== null ? stateR.number : null;
      let rawState: string;
      if (lemnosCan !== null && lemnosCan >= 1 && lemnosCan <= 6) {
        rawState = LEMNOS_CAN_STATES[lemnosCan]!;
      } else if (lemnosCan === null && stateR && ((stateR.text !== null && stateR.text.trim() !== "") || stateR.number !== null)) {
        rawState = fmtReadingValue(stateR);
      } else if (carrierR) {
        const carrierUp =
          carrierR.number !== null
            ? carrierR.number >= 1
            : /^(1|true|on|up|yes|active)$/i.test((carrierR.text ?? "").trim());
        rawState = carrierUp ? "up" : "down";
      } else {
        rawState = "—";
      }
      const stateTone = canBusStateTone(rawState);

      // Bitrate: live `can_bitrate` FIRST -> sim `bitrate`.
      const bitrateR = pickReading(
        dev.readings,
        ["can_bitrate", "bitrate", "bit_rate", "baud"],
        ["bitrate", "bit_rate"],
      );
      let bitrateBps: number | null = null;
      if (bitrateR?.number !== null && bitrateR?.number !== undefined && Number.isFinite(bitrateR.number)) {
        const u = (bitrateR.unit ?? "").trim().toLowerCase();
        if (u.startsWith("m")) bitrateBps = bitrateR.number * 1_000_000;
        else if (u.startsWith("k")) bitrateBps = bitrateR.number * 1_000;
        else bitrateBps = bitrateR.number;
      }
      const bitrateLabel = bitrateR ? fmtBitrate(bitrateBps, bitrateR.text, bitrateR.unit) : "—";

      // Packet/frame counts: live `rx_packets`/`tx_packets` FIRST -> sim `rx_frames`/`tx_frames` -> `rx`/`tx`.
      const rxFrames = pickNum(dev.readings, ["rx_packets", "rx_frames", "rx_pkts", "rx"]);
      const txFrames = pickNum(dev.readings, ["tx_packets", "tx_frames", "tx_pkts", "tx"]);

      // Error counters: live `can_rx_errors`/`can_tx_errors`/`can_bus_off` FIRST -> sim names.
      const rxErrors = pickNum(dev.readings, ["can_rx_errors", "rx_errors", "rx_err"], ["rx_error", "rx_err"]);
      const txErrors = pickNum(dev.readings, ["can_tx_errors", "tx_errors", "tx_err"], ["tx_error", "tx_err"]);
      const busOff = pickNum(dev.readings, ["can_bus_off", "bus_off", "busoff"], ["bus_off", "busoff"]);
      const restarts = pickNum(dev.readings, ["can_restarts", "restarts", "restart"], ["restart"]);
      const rxBytes = pickNum(dev.readings, ["rx_bytes"]);
      const txBytes = pickNum(dev.readings, ["tx_bytes"]);

      const tracker = rates[dev.name];
      const rxRate = tracker ? tracker.rxRate : null;
      const txRate = tracker ? tracker.txRate : null;

      // Bus load: direct `bus_load` if reported; otherwise estimate utilization % from live `(rxRate + txRate) * 111 / bitrate * 100`.
      const directBusLoad = pickNum(
        dev.readings,
        ["bus_load", "can_bus_load", "load_pct", "utilization"],
        ["bus_load", "utilization"],
      );
      let busLoad: number | null = directBusLoad;
      let busLoadEstimated = false;
      if (busLoad === null && bitrateBps !== null && bitrateBps > 0 && (rxRate !== null || txRate !== null)) {
        const totalRate = (rxRate ?? 0) + (txRate ?? 0);
        busLoad = Math.max(0, Math.min(100, ((totalRate * 111) / bitrateBps) * 100));
        busLoadEstimated = true;
      }

      out.push({
        key: dev.name,
        iface,
        shown: dev.shown || iface,
        bus: dev.bus ?? null,
        state: rawState,
        stateTone,
        bitrateLabel,
        busLoad,
        busLoadEstimated,
        rxFrames,
        txFrames,
        rxErrors,
        txErrors,
        busOff,
        restarts,
        rxBytes,
        txBytes,
        rxRate,
        txRate,
        rxHist: tracker?.rxHist ?? [],
        txHist: tracker?.txHist ?? [],
      });
    }

    // Fallback: readings inside `lemnos.net` matching `/^can/i` if no dedicated CAN devices exist.
    if (out.length === 0) {
      for (const dev of devs) {
        if (!dev.name.toLowerCase().includes("net")) continue;
        // A netdev that says whether it is CAN (Lemnos `is_can`) was classed above: its `can_*` zeros are no bus.
        if (dev.readings.some((r) => r.name === "is_can")) continue;
        for (const r of dev.readings) {
          if (!/^can/i.test(r.name)) continue;
          const rawState = fmtReadingValue(r);
          out.push({
            key: `${dev.name}:${r.name}`,
            iface: r.name.toLowerCase(),
            shown: r.name,
            bus: dev.bus ?? null,
            state: rawState,
            stateTone: canBusStateTone(rawState),
            bitrateLabel: "—",
            busLoad: null,
            busLoadEstimated: false,
            rxFrames: null,
            txFrames: null,
            rxErrors: null,
            txErrors: null,
            busOff: null,
            restarts: null,
            rxBytes: null,
            txBytes: null,
            rxRate: null,
            txRate: null,
            rxHist: [],
            txHist: [],
          });
        }
      }
    }

    return out.sort((a, b) => a.iface.localeCompare(b.iface, undefined, { numeric: true }));
  }

  function updateReadingHistoriesAndCanRates(devs: BoardDevice[], tsMs: number) {
    if (devs.length === 0) return;
    untrack(() => {
      const now = tsMs || Date.now();
      const nextHist: Record<string, number[]> = { ...hwHistories };
      let histChanged = false;

      for (const dev of devs) {
        for (const r of dev.readings) {
          if (r.number === null || !Number.isFinite(r.number)) continue;
          const key = `${dev.name}:${r.name}`;
          const prev = nextHist[key] ?? [];
          nextHist[key] = [...prev, r.number].slice(-60);
          histChanged = true;
        }
      }
      if (histChanged) {
        hwHistories = nextHist;
      }

      // Update top-level vitals sparklines.
      const v = extractVitals(devs);
      const push = (arr: number[], val: number | null) =>
        val !== null && Number.isFinite(val) ? [...arr, val].slice(-60) : arr;
      cpuHist = push(cpuHist, v.cpuPct);
      tempHist = push(tempHist, v.tempC);
      memHist = push(memHist, v.memPct);
      storageHist = push(storageHist, v.storagePct);

      // Update per-bus RX/TX packet/frame rate & delta sparklines for every CAN bus (`can_s0`..`can_s4`).
      const canDevs = devs.filter(isDedicatedCanDevice);
      if (canDevs.length > 0) {
        const nextRates: Record<string, CanBusRateTracker> = { ...canBusRates };
        let ratesChanged = false;
        for (const cdev of canDevs) {
          const rx = pickExactNum(cdev.readings, ["rx_packets", "rx_frames", "rx_pkts", "rx"]);
          const tx = pickExactNum(cdev.readings, ["tx_packets", "tx_frames", "tx_pkts", "tx"]);
          if (rx === null && tx === null) continue;
          const prev = nextRates[cdev.name];
          if (!prev) {
            nextRates[cdev.name] = {
              lastTs: now,
              lastRx: rx,
              lastTx: tx,
              rxRate: null,
              txRate: null,
              rxHist: [],
              txHist: [],
            };
            ratesChanged = true;
          } else if (now > prev.lastTs) {
            const dtMs = now - prev.lastTs;
            const changed = rx !== prev.lastRx || tx !== prev.lastTx;
            // Suppress duplicate-counter samples arriving < 1 s apart between Orion & poll streams.
            if (!changed && dtMs < 1000) continue;
            if (changed && dtMs < 250) continue;
            const dtSec = Math.max(0.25, dtMs / 1000);
            const rate = (is: number | null, was: number | null) =>
              is === null || was === null ? null : Math.max(0, (is - was) / dtSec);
            const rxRate = rate(rx, prev.lastRx);
            const txRate = rate(tx, prev.lastTx);
            nextRates[cdev.name] = {
              lastTs: now,
              lastRx: rx,
              lastTx: tx,
              rxRate,
              txRate,
              rxHist: rxRate === null ? prev.rxHist : [...prev.rxHist, rxRate].slice(-60),
              txHist: txRate === null ? prev.txHist : [...prev.txHist, txRate].slice(-60),
            };
            ratesChanged = true;
          }
        }
        if (ratesChanged) {
          canBusRates = nextRates;
        }
      }
    });
  }

  function recordHardwareSample(devs: HardwareDevice[], tsMs: number) {
    if (devs.length === 0) return;
    untrack(() => {
      const now = tsMs || Date.now();
      liveHardware = devs;
      polledHwTs = now;
      hwLastTs = now;
      const mapped = devs.map((d) => mapToBoardDevice(d, hwHistories));
      updateReadingHistoriesAndCanRates(mapped, now);
    });
  }

  // Feed live Orion `board:<orionBoardId>` snapshots into vitals/CAN sparklines keyed strictly by primitive `orionReadMs`.
  let lastOrionReadMs = 0;
  $effect(() => {
    const readMs = orionReadMs;
    if (readMs <= 0 || readMs === lastOrionReadMs) return;
    untrack(() => {
      const devs = orionBoard?.hardware ?? [];
      if (devs.length > 0) {
        lastOrionReadMs = readMs;
        hwLastTs = Date.now();
        updateReadingHistoriesAndCanRates(devs, hwLastTs);
      }
    });
  });

  // The controller's IMU (the SystemCore's Lemnos `lemnos.imu`: `accelerometer/1` and `gyroscope/1`). Until the
  // hardware has been read it is assumed, so the viewer's place on the Overview does not jump when it arrives.
  const hasImu = $derived(
    boardDevices.length === 0 ||
      boardDevices.some(
        (d) =>
          (d.contracts ?? []).some((c) => c.startsWith("accelerometer/") || c.startsWith("gyroscope/")) ||
          d.name.toLowerCase().includes("imu"),
      ),
  );
  const vitals = $derived(extractVitals(boardDevices));
  const canBuses = $derived(extractCanBuses(boardDevices, canBusRates));
  /** The sum of what is reported; null when nothing is. */
  const sumKnown = (values: (number | null)[]): number | null => {
    const known = values.filter((v): v is number => v !== null && Number.isFinite(v));
    return known.length > 0 ? known.reduce((a, b) => a + b, 0) : null;
  };
  const fmtTotal = (v: number | null) => (v === null ? "—" : String(Math.round(v)));
  const canSummary = $derived.by(() => {
    const total = canBuses.length;
    const active = canBuses.filter((b) => b.stateTone === "ok").length;
    const warned = canBuses.filter((b) => b.stateTone === "warn").length;
    const faulted = canBuses.filter((b) => b.stateTone === "err").length;
    const state = (b: CanBusEntry) => b.state !== "—";
    const totalRx = sumKnown(canBuses.map((b) => b.rxFrames));
    const totalTx = sumKnown(canBuses.map((b) => b.txFrames));
    const totalRate = sumKnown(canBuses.flatMap((b) => [b.rxRate, b.txRate]));
    const totalRxErr = sumKnown(canBuses.map((b) => b.rxErrors));
    const totalTxErr = sumKnown(canBuses.map((b) => b.txErrors));
    const totalErr = sumKnown([totalRxErr, totalTxErr]);
    const totalBusOff = sumKnown(canBuses.map((b) => b.busOff));
    const loads = canBuses.map((b) => b.busLoad).filter((x): x is number => x !== null && Number.isFinite(x));
    const peakLoad = loads.length > 0 ? Math.max(...loads) : null;
    const avgLoad = loads.length > 0 ? loads.reduce((a, b) => a + b, 0) / loads.length : null;
    const tone: "ok" | "warn" | "err" | "neu" =
      faulted > 0 || (totalBusOff ?? 0) > 0 ? "err" : warned > 0 || (totalErr ?? 0) > 0 ? "warn" : active > 0 ? "ok" : "neu";
    return {
      total,
      active,
      warned,
      faulted,
      totalRx,
      totalTx,
      totalRate,
      totalRxErr,
      totalTxErr,
      totalErr,
      known: canBuses.filter(state).length,
      totalBusOff,
      peakLoad,
      avgLoad,
      tone,
    };
  });

  async function refresh() {
    const reqId = id;
    if (!hasDevice || !reqId) return;
    loading = true;
    try {
      const next = await call<ControllerStatus>("controller.status", {
        id: reqId,
        user: sshUser.trim() || undefined,
        password: sshPassword || undefined,
        key: sshKey.trim() || undefined,
        catalog_dir: catalogDir.trim() || undefined,
      });
      if (reqId !== id) return;
      status = next;
      if (next.hardware && next.hardware.length > 0) {
        recordHardwareSample(next.hardware, Date.now());
      }
    } catch (e) {
      if (reqId === id) {
        notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
      }
    } finally {
      if (reqId === id) {
        loading = false;
      }
    }
  }

  // Reset per-controller state ONLY when primitive controller `id` changes.
  let prevCtrlId = "";
  $effect(() => {
    const nextId = id;
    if (nextId === prevCtrlId) return;
    prevCtrlId = nextId;
    untrack(() => {
      tab = "overview";
      status = null;
      notice = null;
      confirmRemove = false;
      liveHardware = [];
      hardwareError = null;
      hwHistories = {};
      cpuHist = [];
      tempHist = [];
      memHist = [];
      storageHist = [];
      canBusRates = {};
      polledHwTs = 0;
      hwLastTs = 0;
      lastOrionReadMs = 0;
      hostLoadedFor = "";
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
  });

  // Initial `controller.status` probe — depends ONLY on primitive `statusTarget` (never on `device` object ref).
  $effect(() => {
    const targetId = statusTarget;
    if (!targetId) return;
    untrack(() => {
      void refresh();
    });
  });

  // Live 1.2 s Lemnos hardware telemetry polling while Orion is reachable on SystemCore.
  // Depends ONLY on primitive `hwPollTarget` and uses single-flight chained `setTimeout`
  // so slow/unreachable polls never overlap or lock up UI interaction.
  $effect(() => {
    const ctrlId = hwPollTarget;
    if (!ctrlId) return;
    let cancelled = false;
    let inFlight = false;
    let timer: number | undefined;

    const scheduleNext = () => {
      if (cancelled) return;
      timer = window.setTimeout(() => {
        void poll();
      }, 1200);
    };

    // One read that does not get through leaves the readings up; the third takes them down, with the reason: they
    // are no longer what the controller reads.
    let missed = 0;
    const miss = (why: string) => {
      missed += 1;
      if (missed < 3 && liveHardware.length > 0) return;
      liveHardware = [];
      polledHwTs = 0;
      hwLastTs = 0;
      hardwareError = why;
    };

    const poll = async () => {
      if (cancelled || inFlight) return;
      inFlight = true;
      try {
        const res = await call<{ hardware?: HardwareDevice[]; hardware_error?: string | null; ts_ms?: number }>(
          "controller.hardware",
          { id: ctrlId },
        );
        if (cancelled) return;
        if (res?.hardware && res.hardware.length > 0) {
          hardwareError = res.hardware_error ?? null;
          missed = 0;
          recordHardwareSample(res.hardware, res.ts_ms ?? Date.now());
        } else {
          miss(res?.hardware_error ?? "The controller listed no hardware");
        }
      } catch (e) {
        if (!cancelled) miss(e instanceof Error ? e.message : String(e));
      } finally {
        inFlight = false;
        scheduleNext();
      }
    };

    void poll();
    return () => {
      cancelled = true;
      if (timer !== undefined) clearTimeout(timer);
    };
  });

  // ----- Hostname loader & saver (shown in Updates tab) ------------------------------------
  async function loadHostname(force = false) {
    const target = orionBoardId;
    if (!target || !hasOrion) return;
    if (!force && hostLoadedFor === target) return;
    hostLoadedFor = target;
    hostUnavailable = "";
    try {
      const res = await getBoardHostname(target);
      if (orionBoardId !== target) return;
      hostInfo = res;
      hostInput = res.hostname ?? "";
    } catch (e) {
      hostUnavailable = e instanceof Error ? e.message : String(e);
    }
  }

  const hostnameLoadTarget = $derived(tab === "updates" && hasOrion ? orionBoardId : "");
  $effect(() => {
    const target = hostnameLoadTarget;
    if (!target) return;
    untrack(() => {
      void loadHostname(false);
    });
  });

  async function saveHostname(reset = false) {
    if (!orionBoardId || hostSaving) return;
    hostSaving = true;
    hostNote = null;
    try {
      const res = await setBoardHostname(orionBoardId, reset ? "" : hostInput.trim());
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
    const target = orionBoardId;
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
      if (orionBoardId === target) {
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

  const logsLoadTarget = $derived(tab === "logs" && hasOrion ? orionBoardId : "");
  $effect(() => {
    const target = logsLoadTarget;
    if (!target) return;
    untrack(() => {
      void fetchControllerLogs(false);
    });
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
      .activity.filter((a) => a.device === id || (orionBoardId && a.device === orionBoardId))
      .slice(0, 60),
  );

  const liveCtrlLogs = $derived.by((): CtrlLogRow[] => {
    const rows: CtrlLogRow[] = [];
    if (!logsClearedAtMs) {
      ctrlLogEntries.forEach((entry, idx) => {
        const up = (entry.level ?? "").toUpperCase();
        const lvl: "info" | "warn" | "err" =
          up === "ERROR" || up === "ERR" ? "err" : up === "WARN" || up === "WARNING" ? "warn" : "info";
        rows.push({
          key: `root:${entry.source}:${entry.unit}:${idx}`,
          time: "—",
          unit: entry.unit || "—",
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
            : null;
        notice = { tone: "ok", text: pkgSummary ? `Installed and started: ${pkgSummary}.` : "The install finished." };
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
        notice =
          res.ok === false
            ? { tone: "err", text: res.detail ?? `The board on controller port ${board.port} was not flashed.` }
            : { tone: "ok", text: res.detail ?? `Flashed board on controller port ${board.port}.` };
        await refresh();
      }
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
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
      {:else if hasOrion && !orionAnswers}
        <span class="chip warn" data-orion-state="silent"><span class="dot warn"></span>Orion not answering</span>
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
            <div class="val" style="font-size:15px">{checkingInitial ? "Checking…" : status?.orion_installed === false ? "Not installed" : "—"}</div>
            <div class="foot">{checkingInitial ? "Probing Orion :9200 & SSH…" : status?.orion_installed === false ? "Ready for 1-click install" : "Not read"}</div>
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
            {#if t.id === "can" && canSummary.total > 0}
              <span class="dot {canSummary.tone === 'neu' ? 'off' : canSummary.tone}"></span>
              <span class="chip neu mono" style="height:16px;padding:0 5px;font-size:10px">{canSummary.total}</span>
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
                <div class="val" style="font-size:15px">{checkingInitial ? "Checking…" : orionAnswers ? "Running" : "Not answering"}</div>
                <div class="foot">{status?.node?.name ?? "—"}</div>
              </div>
              <div class="tile">
                <div class="lbl">Packages &amp; Boards</div>
                <div class="val mono" style="font-size:15px">
                  {status && !status.ssh_error ? status.products.filter((p) => p.installed_version).length : "—"} pkgs · {status?.orion_reachable ? status.boards_behind.length : "—"} boards
                </div>
                <div class="foot">{status?.orion_reachable ? status.resources.length : "—"} Orion resources</div>
              </div>
            </div>
          </section>

          <!-- Live Vitals Strip with Sparklines -->
          <section class="panel sc-block" data-panel="controller-hardware">
            <div class="ph">
              <h2>Live Vitals</h2>
              <span class="chip {hardwareProblem ? 'warn' : boardDevices.length > 0 ? 'ok' : 'neu'} mono">
                {#if boardDevices.length > 0 && !hardwareProblem}
                  <span class="dot ok pulse"></span>{boardDevices.length} Lemnos sensors
                {:else if hardwareProblem}
                  <span class="dot warn"></span>Hardware not read
                {:else}
                  <span class="dot spin"></span>Subscribing to Lemnos…
                {/if}
              </span>
              {#if hwLastTs > 0 && !hardwareProblem}
                <span class="faint mono" style="font-size:10.5px">Live 1.2 s</span>
              {/if}
              <span class="grow"></span>
              <button type="button" class="btn sm quiet" onclick={() => (tab = "hardware")}>
                <Icon name="activity" />Hardware
              </button>
              <button type="button" class="btn sm quiet" onclick={() => (tab = "can")}>
                <Icon name="gauge" />CAN Bus
              </button>
            </div>

            {#if boardDevices.length === 0 && hardwareProblem}
              <div class="pb"><div class="note warn" data-hardware-error>{hardwareProblem}</div></div>
            {:else if boardDevices.length === 0}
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
                      vitals.load15 !== null ? vitals.load15.toFixed(2) : "",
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
                    Thermal sensor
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
                    {vitals.storagePct !== null ? vitals.storagePct.toFixed(1) : "—"}<small>%</small>
                  </div>
                  <div class="foot">
                    {vitals.storageFreeGb !== null && vitals.storageTotalGb !== null
                      ? `${vitals.storageFreeGb.toFixed(1)} / ${vitals.storageTotalGb.toFixed(1)} GiB free`
                      : "Root filesystem"}
                  </div>
                  {#if storageHist.length > 1}
                    <Spark values={storageHist} series={4} />
                  {/if}
                </div>

                <div class="tile">
                  <div class="lbl">CAN &amp; Links</div>
                  <div class="val" style="font-size:15px">
                    {#if canSummary.total > 0}
                      {canSummary.active}/{canSummary.total} CAN
                    {:else if vitals.netIfaces.length > 0}
                      {vitals.netIfaces.filter((n) => n.up).length}/{vitals.netIfaces.length} links
                    {:else}
                      —
                    {/if}
                  </div>
                  <div class="foot">
                    {[
                      canSummary.totalRate !== null ? `${fmtRate(canSummary.totalRate)} frames` : "",
                      vitals.usbCount !== null ? `${vitals.usbCount} USB` : "",
                      vitals.netIfaces.length > 0 ? `${vitals.netIfaces.filter((n) => n.up).length} net up` : "",
                    ].filter(Boolean).join(" · ")}
                  </div>
                </div>
              </div>
            {/if}
          </section>

          <!-- The controller's IMU, its Orion resources and packages, and the boards behind its gateway: three columns.
               The titles are short so all three fit at 1280 px without being cut. -->
          <div class="sc-three-col">
            <div class="sc-imu" data-panel="controller-imu">
              <!-- Fed only by the board's fast topic (each IMU sample over Orion), never by the 1.2 s hardware read,
                   which is for the readings table: a view on that read moves twice a second (the coordinator, C5). -->
              <ImuViewer boardId={orionBoardId} isRaze={false} model="systemcore" hardware={[]} {hasImu} />
            </div>
            <section class="panel" data-panel="controller-products">
              <div class="ph">
                <h2>Extensions</h2>
                <span class="grow"></span>
                {#if status}<span class="chip neu">{status.resources.length} resources</span>{/if}
                <button type="button" class="btn sm quiet" onclick={() => (tab = "orion")}>Orion &amp; NT4</button>
                <button type="button" class="btn sm quiet" onclick={() => (tab = "updates")}>Updates</button>
              </div>
              <div class="pb fill" style="gap:8px;overflow-y:auto">
                {#if status?.resources.length}
                  <div style="display:flex;flex-wrap:wrap;gap:4px">
                    {#each status.resources as res, idx (`${idx}:${typeof res === "string" ? res : res.name}`)}
                      <span class="chip neu mono">{typeof res === "string" ? res : `${res.name} · ${res.state}`}</span>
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
                            {prod.installed_version ?? `offers ${prod.version}`}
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
                    <div class="empty-box" style="margin:0"><div>{status && !status.ssh_error ? "No extensions on offer." : "—"}</div></div>
                  {/each}
                </div>
              </div>
            </section>

            <section class="panel" data-panel="controller-behind">
              <div class="ph">
                <h2>Boards Behind Gateway</h2>
                <span class="grow"></span>
                {#if status}<span class="chip neu">{status.orion_reachable ? status.boards_behind.length : "—"} boards</span>{/if}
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
                    <div>{status?.orion_reachable ? "No boards in USB boot mode detected behind this controller's USB ports." : "—"}</div>
                  </div>
                {/each}
              </div>
            </section>
          </div>
        </div>
      {:else if tab === "hardware"}
        <!-- Unified Shared Hardware Telemetry Workspace (reusing `HardwareCharts.svelte`) -->
        <div class="sc-fill-pane" data-panel="controller-hardware-tab">
          <HardwareCharts
            boardId={orionBoardId}
            isRaze={false}
            online={device.presence === "online"}
            hardware={boardDevices}
            actions={boardActions}
            showImu={false}
            showRing={false}
            showBoardControls={false}
            emptyText={hardwareProblem
              ? `Hardware not read: ${hardwareProblem}`
              : "Install or connect Orion on this controller to stream live hardware telemetry."}
          />
        </div>
      {:else if tab === "can"}
        <!-- Multi-Bus Live SPI CAN Bus Monitor (`can_s0`..`can_s4`) -->
        <div class="sc-scroll" data-panel="controller-can">
          <section class="panel sc-block">
            <div class="ph">
              <h2>CAN Bus Monitor</h2>
              <span class="chip mono {canSummary.tone}">
                <span class="dot {canSummary.tone === 'neu' ? 'off' : canSummary.tone} {canSummary.tone === 'ok' ? 'pulse' : ''}"></span>
                {#if canSummary.total > 0}
                  {canSummary.known > 0 ? canSummary.active : "—"}/{canSummary.total} {canSummary.total === 1 ? "bus" : "buses"} active
                {:else}
                  No CAN buses detected
                {/if}
              </span>
              {#if canSummary.totalBusOff !== null && canSummary.totalBusOff > 0}
                <span class="chip err mono">{Math.round(canSummary.totalBusOff)} bus-off</span>
              {/if}
              <span class="grow"></span>
              <span class="faint mono" style="font-size:10.5px">{canBuses.length > 0 && hwLastTs > 0 && !hardwareProblem ? "Live 1.2 s · " : ""}Lemnos SocketCAN</span>
            </div>

            {#if canBuses.length === 0}
              <div class="pb">
                <div class="empty-box" style="margin:0">
                  <Icon name="gauge" sm={false} />
                  <div>
                    No Lemnos CAN bus interfaces (<code>can_s0</code>..<code>can_s4</code>) reported yet by this SystemCore.
                    When <code>lemnosd</code> exposes SPI CAN telemetry, per-bus state, bitrate, load, error counters, and live RX/TX sparklines appear here automatically.
                  </div>
                </div>
              </div>
            {:else}
              <!-- Aggregate CAN Fleet Strip -->
              <div class="pb flush tiles" data-can-vitals>
                <div class="tile">
                  <div class="lbl">Active Buses</div>
                  <div class="val mono">
                    {canSummary.known > 0 ? canSummary.active : "—"}<small>/ {canSummary.total}</small>
                  </div>
                  <div class="foot">
                    {[
                      canSummary.warned > 0 ? `${canSummary.warned} warn` : "",
                      canSummary.faulted > 0 ? `${canSummary.faulted} fault` : "",
                    ].filter(Boolean).join(" · ")}
                  </div>
                </div>

                <div class="tile">
                  <div class="lbl">Aggregate Traffic</div>
                  <div class="val mono" style="font-size:16px">
                    {fmtRate(canSummary.totalRate)}
                  </div>
                  <div class="foot mono">
                    RX {fmtCompactCount(canSummary.totalRx)} · TX {fmtCompactCount(canSummary.totalTx)}
                  </div>
                </div>

                <div class="tile">
                  <div class="lbl">Peak / Avg Load</div>
                  <div class="val mono">
                    {canSummary.peakLoad !== null ? canSummary.peakLoad.toFixed(1) : "—"}<small>%</small>
                  </div>
                  <div class="foot">
                    {canSummary.avgLoad !== null ? `Average ${canSummary.avgLoad.toFixed(1)}% across ${canSummary.total} buses` : "Bus utilization"}
                  </div>
                </div>

                <div class="tile">
                  <div class="lbl">Total Errors &amp; Bus-Off</div>
                  <div
                    class="val mono"
                    style={(canSummary.totalBusOff ?? 0) > 0
                      ? "color:var(--err-fg)"
                      : (canSummary.totalErr ?? 0) > 0
                        ? "color:var(--warn-fg)"
                        : ""}
                  >
                    {fmtTotal(canSummary.totalErr)}
                    <small>err · {fmtTotal(canSummary.totalBusOff)} off</small>
                  </div>
                  <div class="foot">
                    RX err {fmtTotal(canSummary.totalRxErr)} · TX err {fmtTotal(canSummary.totalTxErr)}
                  </div>
                </div>
              </div>

              <!-- High-Density Multi-Bus Grid (`can_s0`..`can_s4`) -->
              <div class="pb can-grid" data-can-bus-grid>
                {#each canBuses as bus, idx (`canbus:${bus.key}:${idx}`)}
                  {@const loadPct = bus.busLoad !== null ? Math.max(0, Math.min(100, bus.busLoad)) : null}
                  {@const loadTone = loadPct !== null && loadPct >= 85 ? "err" : loadPct !== null && loadPct >= 65 ? "warn" : "ok"}
                  {@const rxErrCount = Math.round(bus.rxErrors ?? 0)}
                  {@const txErrCount = Math.round(bus.txErrors ?? 0)}
                  {@const busOffCount = Math.round(bus.busOff ?? 0)}
                  <article class="can-card" data-can-bus={bus.iface}>
                    <header class="can-card-head">
                      <span class="dot {bus.stateTone === 'neu' ? 'off' : bus.stateTone} {bus.stateTone === 'ok' ? 'pulse' : ''}"></span>
                      <span class="can-iface mono">{bus.iface}</span>
                      {#if bus.bus}
                        <span class="chip neu mono" style="font-size:10px">{bus.bus}</span>
                      {/if}
                      <span class="sp"></span>
                      {#if bus.bitrateLabel !== "—"}
                        <span class="chip info mono" style="font-size:10px">{bus.bitrateLabel}</span>
                      {/if}
                      <span class="chip {bus.stateTone} mono" style="font-size:10px">{bus.state}</span>
                    </header>

                    <div class="can-card-body">
                      <!-- Bus Load Progress Bar -->
                      <div class="can-load-row">
                        <div class="can-load-top">
                          <span class="faint">{bus.busLoadEstimated ? "Bus Load (est.)" : "Bus Load"}</span>
                          <b class="mono {loadTone === 'err' ? 'err-txt' : loadTone === 'warn' ? 'warn-txt' : ''}">
                            {loadPct !== null ? `${loadPct.toFixed(1)}%` : "—"}
                          </b>
                        </div>
                        <div class="can-load-bar" aria-label="{bus.iface} bus load">
                          <span
                            class="can-load-fill fill-{loadTone}"
                            style="width:{loadPct !== null ? loadPct : 0}%"
                          ></span>
                        </div>
                      </div>

                      <!-- RX / TX Frames & Live Rate -->
                      <div class="can-metrics mono">
                        <div class="can-stat">
                          <span class="faint">RX Frames</span>
                          <div class="can-stat-val">
                            <b>{fmtCompactCount(bus.rxFrames)}</b>
                            <span class="can-rate ok-txt">{fmtRate(bus.rxRate)}</span>
                          </div>
                        </div>
                        <div class="can-stat">
                          <span class="faint">TX Frames</span>
                          <div class="can-stat-val">
                            <b>{fmtCompactCount(bus.txFrames)}</b>
                            <span class="can-rate info-txt">{fmtRate(bus.txRate)}</span>
                          </div>
                        </div>
                      </div>

                      <!-- Error Counters: RX Errors, TX Errors, Bus-Off -->
                      <div class="can-errs mono">
                        <div class="can-err-pill" class:is-warn={rxErrCount > 0}>
                          <span class="faint">RX Err</span>
                          <b>{bus.rxErrors !== null ? rxErrCount : "—"}</b>
                        </div>
                        <div class="can-err-pill" class:is-warn={txErrCount > 0}>
                          <span class="faint">TX Err</span>
                          <b>{bus.txErrors !== null ? txErrCount : "—"}</b>
                        </div>
                        <div class="can-err-pill" class:is-err={busOffCount > 0}>
                          <span class="faint">Bus-Off</span>
                          <b>{bus.busOff !== null ? busOffCount : "—"}</b>
                        </div>
                      </div>

                      <!-- Live RX / TX Frame Rate Delta Sparklines -->
                      <div class="can-sparks">
                        <div class="can-spark-box">
                          <div class="can-spark-lbl mono">
                            <span class="faint">RX Δ/s</span>
                            <span>{fmtRate(bus.rxRate)}</span>
                          </div>
                          {#if bus.rxHist.length > 1}
                            <Spark values={bus.rxHist} series={1} />
                          {:else}
                            <div class="can-spark-idle faint mono">sampling…</div>
                          {/if}
                        </div>
                        <div class="can-spark-box">
                          <div class="can-spark-lbl mono">
                            <span class="faint">TX Δ/s</span>
                            <span>{fmtRate(bus.txRate)}</span>
                          </div>
                          {#if bus.txHist.length > 1}
                            <Spark values={bus.txHist} series={2} />
                          {:else}
                            <div class="can-spark-idle faint mono">sampling…</div>
                          {/if}
                        </div>
                      </div>
                    </div>
                  </article>
                {/each}
              </div>
            {/if}
          </section>
        </div>
      {:else if tab === "orion"}
        <!-- Unified Shared Orion & NT4 Workspace (exact Raze `OrionTopicsWorkspace.svelte`) -->
        <div class="sc-fill-pane" data-panel="controller-orion">
          <OrionTopicsWorkspace
            boardId={orionBoardId}
            boardName={status?.node?.name ?? nameOf(device)}
            ip={status?.host ?? device.ip ?? device.identity.address ?? null}
            mdns={device.mdns_host ?? (hostInfo?.supported === false ? null : hostInfo?.hostname) ?? null}
            online={orionAnswers}
            hardware={boardDevices}
            actions={boardActions}
          />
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
        <!-- Updates Tab: Bundle Install/Update/Remove, Web UI links, Extension .ipks, Hostname & SSH Overrides -->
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
              <span class="chip {!bundleKnown ? 'neu' : bundleNeedsUpdate ? 'warn' : 'ok'}">
                {!bundleKnown ? "—" : bundleNeedsUpdate ? "Update available" : "Up to date"}
              </span>
              <span class="grow"></span>
              {#if status?.orion_version}
                <span class="chip neu mono">Orion {status.orion_version}</span>
              {/if}
            </div>
            <div class="pb" style="display:flex;flex-direction:column;gap: 6px">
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
              <span class="chip neu mono">{status && !status.ssh_error ? extraProducts.length : "—"} available</span>
            </div>
            <div class="pb" style="display:flex;flex-direction:column;gap:6px">
              {#each extraProducts as prod, idx (`upd-ext:${prod.name}:${idx}`)}
                <div class="prod-row" data-product={prod.name}>
                  <div style="min-width:0">
                    <div style="display:flex;align-items:center;gap:6px">
                      <b>{prod.name}</b>
                      <span class="chip {prod.offer === 'current' ? 'ok' : prod.offer === 'update' ? 'warn' : 'neu'} mono">
                        {prod.installed_version ?? `offers ${prod.version}`}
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
                              {prod.installed_version ?? `offers ${prod.version}`}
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

          <!-- Controller Hostname Card -->
          <section class="panel sc-block">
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
                <div style="display:flex;gap:8px;align-items:flex-end;flex-wrap:wrap">
                  <label class="field-lbl" style="flex:1;min-width:200px">
                    <span class="faint">mDNS / System Hostname</span>
                    <input
                      class="inp mono"
                      bind:value={hostInput}
                      placeholder={hostInfo?.default_hostname || "systemcore"}
                    />
                  </label>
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
  .sc-scroll {
    min-height: 0;
    min-width: 0;
    height: 100%;
    overflow-y: auto;
    overflow-x: hidden;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-right: 2px;
  }
  .sc-fill-pane {
    min-height: 0;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .sc-block {
    flex: none;
  }
  .sc-three-col {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
    flex: none;
  }
  .sc-imu {
    min-width: 0;
    min-height: 260px;
    display: flex;
    flex-direction: column;
  }
  @media (max-width: 960px) {
    .sc-three-col {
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
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .setup-icon {
    width: 34px;
    height: 34px;
    border-radius: var(--r);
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
    gap: 6px;
    padding: 8px 10px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    min-width: 0;
  }

  /* Multi-Bus SPI CAN Monitor Grid */
  .can-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
    gap: 6px;
    border-top: 1px solid var(--hairline);
  }
  .can-card {
    border: 1px solid var(--glass-border);
    border-radius: var(--r);
    background: var(--inset);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .can-card-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
    min-width: 0;
  }
  .can-iface {
    font-weight: 700;
    font-size: 12.5px;
    color: var(--fg);
  }
  .can-card-body {
    padding: 9px 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .can-load-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .can-load-top {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 10.5px;
  }
  .can-load-bar {
    height: 6px;
    border-radius: 3px;
    background: var(--glass-strong);
    overflow: hidden;
  }
  .can-load-fill {
    display: block;
    height: 100%;
    border-radius: 3px;
    transition: width 220ms ease;
  }
  .fill-ok {
    background: var(--ok-fg);
  }
  .fill-warn {
    background: var(--warn-fg);
  }
  .fill-err {
    background: var(--err-fg);
  }
  .can-metrics {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
    font-size: 11px;
  }
  .can-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 5px 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    min-width: 0;
  }
  .can-stat > span {
    font-size: 10px;
  }
  .can-stat-val {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 6px;
  }
  .can-rate {
    font-size: 10px;
    font-weight: 600;
  }
  .can-errs {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 5px;
    font-size: 10.5px;
  }
  .can-err-pill {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
    padding: 4px 7px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--glass);
  }
  .can-err-pill.is-warn {
    border-color: var(--warn-fg);
    color: var(--warn-fg);
  }
  .can-err-pill.is-err {
    border-color: var(--err-fg);
    color: var(--err-fg);
  }
  .can-sparks {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }
  .can-spark-box {
    padding: 5px 7px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .can-spark-box :global(svg.spark) {
    display: block;
    width: 100%;
    height: 24px;
  }
  .can-spark-lbl {
    display: flex;
    justify-content: space-between;
    font-size: 9.5px;
  }
  .can-spark-idle {
    height: 24px;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 9.5px;
  }
  .ok-txt {
    color: var(--ok-fg);
  }
  .info-txt {
    color: var(--info, var(--accent-text));
  }
  .warn-txt {
    color: var(--warn-fg);
  }
  .err-txt {
    color: var(--err-fg);
  }

  .field-lbl {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
    min-width: 0;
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
    border-radius: var(--r);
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
    border-radius: var(--r);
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
