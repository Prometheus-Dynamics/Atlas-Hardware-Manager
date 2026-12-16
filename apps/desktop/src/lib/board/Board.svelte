<script module lang="ts">
  const loadHardware = () => import("./HardwareCharts.svelte");
  const loadImuViewer = () => import("./ImuViewer.svelte");
  const loadPipelines = () => import("../vision/PipelinesWorkspace.svelte");
  const loadCameras = () => import("../vision/CamerasWorkspace.svelte");
  const loadResults = () => import("../vision/ResultsWorkspace.svelte");
  const loadCalibration = () => import("../vision/CalibrationWorkspace.svelte");
  const loadOrionTopics = () => import("../vision/OrionTopicsWorkspace.svelte");
  const loadTerminalPane = () => import("./TerminalPane.svelte");
</script>

<script lang="ts">
  // Unified Board Screen:
  // - Overview: Vitals (CPU, Temp, Memory, Power, FPS — no "updated X s ago", Stale chip only when stale),
  //   Metadata + Open Web UI, and spacious File Explorer (Upload/Download/New Folder/Rename/Delete/Edit/Backup) + Terminal
  // - Dedicated Workbench Tabs: Overview, Pipelines, Cameras, 3D Field, Calibration, Hardware, Logs, OS & Slots, Orion & NT4
  // - All notices dismissible
  import Page from "../ui/Page.svelte";
  import { onMount, untrack } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import Spark from "../ui/Spark.svelte";
  import Skel from "../ui/Skel.svelte";
  import Notice from "../ui/Notice.svelte";
  import AddonsWorkspace from "./AddonsWorkspace.svelte";
  import AddonIcon, { type IconRef } from "./AddonIcon.svelte";
  import AddonPage from "./AddonPage.svelte";
  import {
    ADDON_PLACEMENT_EVENT,
    extractDirectBoardIp,
    readAddonPlacementOverrides,
    resolveAddonPlacement,
    resolveAddonUrl,
    type AddonPlacement,
  } from "./addonNav";
  import CaptureDiagnostics from "./CaptureDiagnostics.svelte";
  import CaptureOutcome from "./CaptureOutcome.svelte";
  import Lazy from "../ui/Lazy.svelte";
  import { call, onFileDrag } from "../api/client";
  import { keepBoardOpen } from "../api/live";
  import { IS_WEB_MODE } from "../api/mode";
  import { app, breadcrumb, inventory, logUiError, scan, settings, topic } from "../stores/app.svelte";
  import { go, goInPlace, route } from "../stores/route.svelte";
  import { clock, dayTime, eventTime, size, uptime } from "../ui/format";
  import { isHosted, nameOf, pageOf, reachedBy, stateOf } from "../devices/state";
  import { clockPeersOf, type ClockPeer } from "./clockPeers";
  import { npuStatus } from "./npuStatus";
  import { setBoardUpdateActivity, tree } from "../devices/tree";
  import type { BoardCamera, BoardHealth, BoardReading, BoardView, Slot } from "./types";

  let { id }: { id: string } = $props();

  const device = $derived(inventory().devices.find((d) => d.id === id));
  const board = $derived(topic<BoardView>(`board:${id}`));
  const links = $derived(scan()?.links ?? []);
  const online = $derived(device?.presence === "online");
  const known = $derived(device !== undefined);

  // Keep the board's Orion session open while this screen is active.
  $effect(() => {
    const open = id;
    if (!known) return;
    return keepBoardOpen(open);
  });

  // ----- top bar & animated Reboot / Locate states -----------------------------------------
  const word = $derived(device ? stateOf(device) : undefined);
  const reach = $derived(
    device
      ? reachedBy(device, links, (other) => {
          const found = inventory().devices.find((d) => d.id === other);
          return found ? nameOf(found) : undefined;
        })
      : [],
  );
  const stale = $derived(board?.connection && !board.connection.live ? board.connection : undefined);
  const list = $derived(board?.slots?.state === "ok" ? board.slots.list : undefined);
  const runningSlot = $derived(online && !stale ? list?.slots.find((slot) => slot.running) : undefined);
  const offered = $derived(online && board?.actions ? board.actions : undefined);
  const locate = $derived(offered?.find((a) => a.name === "locate" && a.direct));
  const canLocate = $derived(online && Boolean(board?.can_locate || locate));

  // A microcontroller the app's local server serves (atlas-board `hosted`): its page is the Overview, its journal
  // when it has the `board` module, and Locate. It has no OS, slots, files or shell, and reboots by its own rule.
  const hostedDevice = $derived(device ? isHosted(device) : false);
  const hosted = $derived(board?.hosted ?? null);
  const hostedModules = $derived((device?.identity.attributes["hosted.modules"] ?? "").split(" ").filter(Boolean));
  // The fault's text starts open while the fault is current, closed once the board is back; a click turns it.
  let faultOpenFor = $state<{ at: number; open: boolean } | null>(null);
  let panicShown = $state(false);
  const faultShown = $derived.by(() => {
    const fault = hosted?.last_fault;
    if (!fault) return false;
    // Words that say no fault (`kind` null) start closed: only a fault opens itself.
    return faultOpenFor?.at === fault.at_ms ? faultOpenFor.open : fault.current && fault.kind !== null;
  });
  const reboot = $derived(offered?.find((a) => a.name === "system.reboot.reboot" && a.direct));
  const said = $derived(board?.said);
  const results = $derived(
    inventory()
      .activity.filter((line) => line.device === id && (line.kind === "action" || line.kind === "action-failed"))
      .slice(0, 6),
  );
  const boardActivity = $derived(inventory().activity.filter((line) => line.device === id).slice(0, 40));
  const refusedSlot = $derived(said && !said.ok ? (list?.slots.find((slot) => said.what.endsWith(` ${slot.id}`))?.id ?? "") : "");
  const reading = $derived(online && (board === undefined || (board.reach === "orion" && (board.hardware?.length ?? 0) === 0 && !board.slots)));

  const slotName = (slot: string, heading = false) => {
    const n = /^slot-(\d+)$/.exec(slot);
    return n ? `${heading ? "Slot" : "slot"} ${n[1]}` : slot;
  };

  let rebootPhase = $state<"idle" | "rebooting" | "offline" | "reconnecting" | "online">("idle");
  let locating = $state(false);
  let busy = $state("");

  $effect(() => {
    if (rebootPhase === "rebooting" && !online) {
      rebootPhase = "offline";
    } else if ((rebootPhase === "offline" || rebootPhase === "reconnecting") && online && board?.connection?.live) {
      rebootPhase = "online";
      const t = setTimeout(() => {
        if (rebootPhase === "online") rebootPhase = "idle";
      }, 4000);
      return () => clearTimeout(t);
    } else if (rebootPhase === "offline" && online) {
      rebootPhase = "reconnecting";
    }
  });

  /** Sends one call; false when the board refused it (its words arrive on the topic's `said`). */
  async function run(what: string, name: string, args: Record<string, unknown>): Promise<boolean> {
    if (busy) return false;
    busy = what;
    breadcrumb(`${name} on ${id}`);
    try {
      await call(name, { id, ...args });
      return true;
    } catch {
      // Refusal arrives via topic `said`.
      return false;
    } finally {
      busy = "";
    }
  }

  async function triggerReboot() {
    if (!reboot || busy) return;
    if (await run("reboot", "board.action", { action: reboot.name })) rebootPhase = "rebooting";
  }

  async function triggerLocate() {
    if (!canLocate || busy) return;
    if (!(await run("locate", "board.locate", {}))) return;
    locating = true;
    setTimeout(() => {
      locating = false;
    }, 3500);
  }

  // ----- uncluttered top vitals strip ------------------------------------------------------
  const EXCLUDED_VITALS = new Set(["current", "exposure", "exposure_us", "frame_length", "gain", "analog_gain", "gain_milli"]);

  type Tile = {
    key: string;
    name: string;
    label: string;
    valueText: string;
    unitText: string;
    footText: string;
    history: number[];
    latestNum: number | null;
    minSpan?: number;
    minFloor?: number | null;
    maxCeil?: number | null;
    over: boolean;
  };
  const number = (value: number, unit: string | null = null) => (Math.abs(value) >= 100 || unit === "%" ? value.toFixed(0) : value.toFixed(1));
  const short = (value: number) => String(Number(value.toPrecision(4)));
  const unitOf = (unit: string | null) => (unit ?? "").replace(/\^2\b/g, "²").replace(/\^3\b/g, "³");

  function uptimeText(secs: number): string {
    const s = Math.max(0, Math.floor(secs));
    const days = Math.floor(s / 86_400);
    const hours = Math.floor((s % 86_400) / 3600);
    const mins = Math.floor((s % 3600) / 60);
    if (days > 0) return `${days}d ${hours}h`;
    if (hours > 0) return `${hours}h ${mins}m`;
    if (mins > 0) return `${mins}m ${s % 60}s`;
    return `${s}s`;
  }

  const over = (r: BoardReading) => r.number !== null && ((r.warn_high !== null && r.number > r.warn_high) || (r.warn_low !== null && r.number < r.warn_low));

  function readingFoot(reading: BoardReading, from: string): string {
    const { low, high, warn_high, warn_low, history } = reading;
    const parts: string[] = [];
    if (history.length > 0) parts.push(`max ${number(Math.max(...history), reading.unit)}`);
    if (warn_high !== null) parts.push(`limit ${short(warn_high)}`);
    else if (warn_low !== null) parts.push(`limit ${short(warn_low)}`);
    else if (low !== null && high !== null) parts.push(`${short(low)} to ${short(high)}`);
    else parts.push(from);
    return parts.join(" · ");
  }

  // A hosted board's vitals are the numbers of its `board_fast` (HeliOS api/board.toml `scalars`), each kept for the
  // last 60 samples (a minute at the topic's 1 Hz). HeliOS names each number with its unit (`p99_ms`, `heap_free_kb`,
  // `temp_c`, `uptime_s`; `fps` a rate: HeliOS boards/helios-mcu/src/lib.rs `board_fast_json`).
  const HOSTED_HISTORY = 60;
  /** The numbers shown first, in this order; then any other, up to [HOSTED_TILES]. `uptime_s` and `seq` are
   *  counters, not readings: the uptime is said beside the chip. */
  const HOSTED_FIRST = ["temp_c", "fps", "p99_ms", "heap_free_kb", "psram_free_kb", "sram_free_kb"];
  const HOSTED_NOT_TILES = new Set(["uptime_s", "seq"]);
  const HOSTED_TILES = 5;
  const HOSTED_UNITS: [string, string][] = [["_ms", "ms"], ["_kb", "KB"], ["_c", "°C"], ["_s", "s"]];
  let hostedHistory = $state<{ id: string; at: number; of: Record<string, number[]> }>({ id: "", at: -1, of: {} });
  $effect(() => {
    const fast = hosted?.fast;
    const activeId = id;
    if (!fast || stale) return;
    untrack(() => {
      const kept = hostedHistory.id === activeId ? hostedHistory : { id: activeId, at: -1, of: {} };
      if (kept.at === fast.ts_ms) return;
      const of: Record<string, number[]> = {};
      for (const [name, value] of Object.entries(fast.scalars)) {
        if (typeof value === "number") of[name] = [...(kept.of[name] ?? []), value].slice(-HOSTED_HISTORY);
      }
      hostedHistory = { id: activeId, at: fast.ts_ms, of };
    });
  });
  const hostedTiles = $derived.by((): Tile[] => {
    const scalars = (stale ? null : hosted?.fast?.scalars) ?? {};
    const names = Object.keys(scalars).filter((name) => !HOSTED_NOT_TILES.has(name) && typeof scalars[name] === "number");
    const ordered = [...HOSTED_FIRST.filter((name) => names.includes(name)), ...names.filter((name) => !HOSTED_FIRST.includes(name))];
    return ordered.slice(0, HOSTED_TILES).map((name) => {
      const unit = name === "fps" ? "fps" : (HOSTED_UNITS.find(([suffix]) => name.endsWith(suffix))?.[1] ?? "");
      const bare = unit && name !== "fps" ? name.slice(0, name.lastIndexOf("_")) : name;
      const history = hostedHistory.id === id ? (hostedHistory.of[name] ?? []) : [];
      return {
        key: `hosted:${name}`,
        name,
        label: bare.replaceAll("_", " "),
        valueText: number(scalars[name] ?? 0, unit),
        unitText: unit,
        footText: history.length > 1 ? `max ${number(Math.max(...history), unit)} · min ${number(Math.min(...history), unit)}` : "board_fast",
        history,
        latestNum: typeof scalars[name] === "number" ? scalars[name]! : null,
        minSpan: name === "temp_c" ? 8 : name === "fps" ? 10 : 5,
        minFloor: name === "fps" || name.endsWith("_kb") || name.endsWith("_ms") ? 0 : null,
        maxCeil: null,
        over: false,
      };
    });
  });

  function vitalBounds(name: string, unit: string | null): { minSpan: number; minFloor: number | null; maxCeil: number | null } {
    const lo = name.toLowerCase();
    const u = (unit ?? "").toLowerCase();
    if (lo === "cpu" || u === "%") return { minSpan: 20, minFloor: 0, maxCeil: 100 };
    if (lo === "memory") return { minSpan: 15, minFloor: 0, maxCeil: 100 };
    if (lo.includes("temp") || u.includes("c")) return { minSpan: 8, minFloor: null, maxCeil: null };
    if (lo.includes("power") || u === "w") return { minSpan: 2, minFloor: 0, maxCeil: null };
    if (lo.includes("fps") || lo.includes("frame_rate") || u === "fps" || u === "hz") return { minSpan: 10, minFloor: 0, maxCeil: null };
    return { minSpan: 4, minFloor: null, maxCeil: null };
  }

  const rawTiles = $derived.by((): Tile[] => {
    if (hostedDevice) return hostedTiles;
    const hw = board?.hardware ?? [];
    const statsDev = hw.find(
      (dev) =>
        dev.state !== "off" &&
        dev.not_answering_for === null &&
        ((dev.contracts ?? []).includes("system.stats/1") || dev.readings.some((r) => r.name === "cpu_busy")),
    );
    const statVal = (name: string) => statsDev?.readings.find((r) => r.name === name);

    let cpuTile: Tile | undefined;
    let memTile: Tile | undefined;
    if (statsDev) {
      const cpu = statVal("cpu_busy");
      const load1 = statVal("load_1m");
      const up = statVal("uptime_s");
      if (cpu && cpu.number !== null) {
        // Lemnos `system-stats` emits `cpu_busy` as a 0.0..=1.0 fraction even when describe reports
        // `high = 1000` (permille) and empty/`1` unit. Scale fractions cleanly to 0..100%.
        const unitLo = (cpu.unit ?? "").trim().toLowerCase();
        const isFractionUnit = unitLo === "" || unitLo === "1" || unitLo === "ratio" || unitLo === "fraction";
        const scale = isFractionUnit && cpu.number <= 1.0 ? 100 : 1;
        const pct = Math.max(0, Math.min(100, cpu.number * scale));
        const parts: string[] = [];
        if (load1 && load1.number !== null) parts.push(`load ${load1.number.toFixed(2)}`);
        if (up && up.number !== null) parts.push(`up ${uptimeText(up.number)}`);
        cpuTile = {
          key: `${statsDev.name}:cpu`,
          name: "cpu",
          label: "CPU",
          valueText: number(pct, "%"),
          unitText: "%",
          footText: parts.join(" · ") || "system.stats",
          history: cpu.history.map((v) => v * scale),
          latestNum: pct,
          minSpan: 20,
          minFloor: 0,
          maxCeil: 100,
          over: pct >= 95,
        };
      }
      const memTotal = statVal("mem_total_kib");
      const memAvail = statVal("mem_available_kib");
      if (memTotal && memTotal.number !== null && memTotal.number > 0 && memAvail && memAvail.number !== null) {
        const totalGb = memTotal.number / (1024 * 1024);
        const usedKib = Math.max(0, memTotal.number - memAvail.number);
        const usedGb = usedKib / (1024 * 1024);
        const pct = Math.round((usedKib / memTotal.number) * 100);
        memTile = {
          key: `${statsDev.name}:memory`,
          name: "memory",
          label: "Memory",
          valueText: usedGb.toFixed(1),
          unitText: `/ ${totalGb.toFixed(1)} GB`,
          footText: `${pct}% used`,
          history: memAvail.history.map((avail) => Math.max(0, ((memTotal.number! - avail) / memTotal.number!) * 100)),
          latestNum: (usedKib / memTotal.number) * 100,
          minSpan: 15,
          minFloor: 0,
          maxCeil: 100,
          over: pct >= 90,
        };
      }
    }

    type RawTile = { reading: BoardReading; from: string };
    const all: RawTile[] = [];
    for (const dev of hw) {
      if (dev.state === "off") continue;
      for (const reading of dev.readings) {
        if (EXCLUDED_VITALS.has(reading.name.toLowerCase())) continue;
        if (dev === statsDev && ["cpu_busy", "mem_total_kib", "mem_available_kib", "uptime_s", "load_1m"].includes(reading.name)) continue;
        if (reading.number !== null && reading.unit !== null) {
          all.push({ reading, from: dev.shown.replace(/^lemnos\./, "") });
        }
      }
    }
    const toTile = (raw: RawTile): Tile => {
      const bounds = vitalBounds(raw.reading.name, raw.reading.unit);
      return {
        key: raw.from + raw.reading.name,
        name: raw.reading.name,
        label: raw.reading.name.replaceAll("_", " "),
        valueText: number(raw.reading.number ?? 0, raw.reading.unit),
        unitText: unitOf(raw.reading.unit),
        footText: readingFoot(raw.reading, raw.from),
        history: raw.reading.history,
        latestNum: raw.reading.number,
        ...bounds,
        over: over(raw.reading),
      };
    };

    const out: Tile[] = [];
    const used = new Set<RawTile>();
    const pick = (names: string[], units: string[]) =>
      all.find((t) => !used.has(t) && names.includes(t.reading.name.toLowerCase())) ??
      all.find((t) => !used.has(t) && t.reading.unit !== null && units.includes(t.reading.unit));

    if (cpuTile) out.push(cpuTile);
    const temp = pick(["temperature", "temp", "soc_temp"], ["°C", "C"]);
    if (temp) { used.add(temp); out.push(toTile(temp)); }
    if (memTile) out.push(memTile);
    const power = pick(["power", "total_power"], ["W"]);
    if (power) { used.add(power); out.push(toTile(power)); }
    const fps = pick(["fps", "camera_fps", "frame_rate"], ["fps", "Hz"]);
    if (fps && out.length < 5) { used.add(fps); out.push(toTile(fps)); }

    if (!cpuTile && !memTile && !power) {
      for (const raw of all) {
        if (out.length >= 4) break;
        if (!used.has(raw)) {
          used.add(raw);
          out.push(toTile(raw));
        }
      }
    }
    return out;
  });

  // Fixed-cadence 1 Hz time-bucketed sparkline history (60 s fixed window) so irregular telemetry
  // bursts update calmly once per second instead of frantically shifting the sparkline left.
  const VITALS_WINDOW_S = 60;
  type BucketSeries = { lastSec: number; buckets: number[]; latest: number };
  let vitalsBucketBoard = "";
  const vitalsBuckets = new Map<string, BucketSeries>();
  let vitalsSampled = $state<Record<string, number[]>>({});

  function syncVitalsBuckets(nowMs: number, currentTiles: Tile[], advanceClock: boolean) {
    const sec = Math.floor(nowMs / 1000);
    if (vitalsBucketBoard !== id) {
      vitalsBucketBoard = id;
      vitalsBuckets.clear();
    }
    let changed = false;
    for (const tile of currentTiles) {
      const val = tile.latestNum;
      if (val === null || !Number.isFinite(val)) continue;
      let series = vitalsBuckets.get(tile.key);
      if (!series) {
        const seed = tile.history.filter((v) => Number.isFinite(v)).slice(-VITALS_WINDOW_S);
        const initial = seed.length >= 2 ? seed : seed.length === 1 ? [seed[0]!, val] : [val, val];
        series = { lastSec: sec, buckets: initial.slice(-VITALS_WINDOW_S), latest: val };
        vitalsBuckets.set(tile.key, series);
        changed = true;
      } else {
        series.latest = val;
        if (sec > series.lastSec) {
          const gap = Math.min(VITALS_WINDOW_S, sec - series.lastSec);
          const prevVal = series.buckets[series.buckets.length - 1] ?? val;
          for (let g = 1; g < gap; g++) series.buckets.push(prevVal);
          series.buckets.push(val);
          if (series.buckets.length > VITALS_WINDOW_S) {
            series.buckets.splice(0, series.buckets.length - VITALS_WINDOW_S);
          }
          series.lastSec = sec;
          changed = true;
        } else if (advanceClock && series.buckets.length > 0) {
          // Within the same second bucket, quietly update the tail in-place without shifting left.
          if (series.buckets[series.buckets.length - 1] !== val) {
            series.buckets[series.buckets.length - 1] = val;
            changed = true;
          }
        }
      }
    }
    if (changed) {
      const next: Record<string, number[]> = {};
      for (const [k, s] of vitalsBuckets) next[k] = [...s.buckets];
      vitalsSampled = next;
    }
  }

  $effect(() => {
    const currentTiles = rawTiles;
    if (!online || stale || currentTiles.length === 0) return;
    untrack(() => syncVitalsBuckets(Date.now(), currentTiles, false));
  });

  $effect(() => {
    if (workspace !== "overview" || !online || stale) return;
    const timer = setInterval(() => {
      if (!document.hidden) syncVitalsBuckets(Date.now(), rawTiles, true);
    }, 1000);
    return () => clearInterval(timer);
  });

  const tiles = $derived.by((): Tile[] =>
    rawTiles.map((t) => ({
      ...t,
      history: vitalsSampled[t.key] ?? t.history,
    })),
  );

  const boardHealth = $derived(board?.health);
  // The board's NPU (Lemnos's `npu/1` device): a warning on the Overview while it is not Ready (degraded, failed,
  // retrying or held), with Lemnos's reason; nothing while Ready or when the board has none.
  const boardNpu = $derived(npuStatus(board?.hardware ?? []));
  /** A held stream in a person's words: the device and Lemnos's reason, each. */
  function heldWords(health: BoardHealth): string {
    return (health.held ?? []).map((h) => (h.reason ? `${h.device} (${h.reason})` : h.device)).join(", ");
  }
  const webUiUrl = $derived(device?.app_url ?? (device?.ip ? `http://${device.ip}:5800` : null));

  let copied = $state("");
  async function copyText(label: string, value: string) {
    try {
      await navigator.clipboard.writeText(value);
      copied = label;
      setTimeout(() => {
        if (copied === label) copied = "";
      }, 1500);
    } catch {
      // Clipboard unavailable in headless mode.
    }
  }

  async function openWebUi() {
    if (!webUiUrl) return;
    breadcrumb(`open web ui ${webUiUrl}`);
    await call("board.open_url", { id, url: webUiUrl }).catch(() => {});
  }

  // ----- slots & 1-Click Seamless OS Update (in-place on this board!) ---------------------
  let removing = $state("");
  const install = $derived(board?.install);
  const installing = $derived(install !== undefined && !install.final);

  type OtaReleaseAsset = { name: string; size: number; url: string };
  type OtaReleaseItem = {
    tag: string;
    name: string;
    prerelease: boolean;
    published_at: string | null;
    notes: string;
    assets: OtaReleaseAsset[];
  };
  type OtaFlowPhase = "idle" | "uploading" | "booting" | "offline" | "reconnecting" | "verifying" | "confirmed" | "failed";

  let otaModalOpen = $state(false);
  let otaSourceTab = $state<"releases" | "local">("releases");
  let otaReleases = $state<OtaReleaseItem[]>([]);
  let otaReleasesLoading = $state(false);
  let otaReleasesError = $state("");
  let otaDownloadBusy = $state("");
  let otaMsg = $state("");
  let otaStaged = $state<{ path: string; name: string; target: string } | null>(null);
  let otaDragging = $state(false);
  let otaLocalError = $state("");
  let otaFlowPhase = $state<OtaFlowPhase>("idle");
  let otaTargetSlot = $state("");
  let otaTargetVersion = $state("");
  let otaFlowError = $state("");
  let otaAutoBootedKey = $state("");

  async function loadOtaReleases() {
    if (otaReleasesLoading) return;
    otaReleasesLoading = true;
    otaReleasesError = "";
    try {
      const res = await call<{ repo: string; channel: string; releases: OtaReleaseItem[] }>("flash.releases", {
        channel: settings()?.channel,
      });
      otaReleases = res.releases ?? [];
    } catch (e) {
      otaReleasesError = e instanceof Error ? e.message : String(e);
    } finally {
      otaReleasesLoading = false;
    }
  }

  function openOtaModal() {
    if (hostedDevice) {
      go("flash", id);
      return;
    }
    otaModalOpen = true;
    otaMsg = "";
    otaLocalError = "";
    if (otaReleases.length === 0 && !otaReleasesLoading) {
      void loadOtaReleases();
    }
  }

  onMount(() =>
    onFileDrag((event) => {
      if (!otaModalOpen || hostedDevice || IS_WEB_MODE) return;
      const locked = installing || !!otaDownloadBusy || !!busy;
      otaDragging = event === "enter" && !locked;
      if (event === "drop" && !locked) {
        void dropOtaImage();
      }
    }),
  );

  async function dropOtaImage() {
    otaSourceTab = "local";
    otaStaged = null;
    otaLocalError = "";
    otaMsg = "";
    const target = id;
    breadcrumb("board: flash.drop_image (ota)");
    try {
      const result = await call<{ path: string; name: string } | boolean>("flash.drop_image", { ota: true });
      if (typeof result !== "boolean" && target === id) {
        otaStaged = { ...result, target };
      }
    } catch (e) {
      otaLocalError = e instanceof Error ? e.message : String(e);
    }
  }

  async function installStagedOta() {
    if (!otaStaged || otaStaged.target !== id || installing || !!busy) return;
    const { path } = otaStaged;
    otaStaged = null;
    otaFlowError = "";
    otaFlowPhase = "uploading";
    await run("install", "board.slots.install", { path });
  }

  async function pickLocalOtaAndInstall() {
    if (installing || !!busy) return;
    otaStaged = null;
    otaLocalError = "";
    otaMsg = "";
    otaFlowError = "";
    const ok = await run("install", "board.slots.install", {});
    if (ok) otaFlowPhase = "uploading";
  }

  async function downloadOtaReleaseAndInstall(asset: OtaReleaseAsset) {
    if (installing || !!otaDownloadBusy || !!busy) return;
    const target = id;
    otaStaged = null;
    otaLocalError = "";
    otaFlowError = "";
    otaDownloadBusy = asset.name;
    otaMsg = "";
    breadcrumb(`board: download release ${asset.name}`);
    try {
      const res = await call<{ ok: boolean; path?: string; simulated?: boolean; detail?: string }>("flash.download_release", {
        url: asset.url,
        name: asset.name,
        board_id: target,
      });
      if (target !== id) return;
      otaFlowPhase = "uploading";
      if (res.simulated) {
        otaMsg = res.detail ?? `Downloaded ${asset.name}. Installing…`;
        await call("board.slots.install", { id: target });
      } else if (res.path) {
        otaMsg = `Installing ${asset.name}…`;
        await call("board.slots.install", { id: target, path: res.path });
      }
    } catch (e) {
      otaFlowError = e instanceof Error ? e.message : String(e);
      otaFlowPhase = "failed";
    } finally {
      otaDownloadBusy = "";
    }
  }

  async function triggerAutoBootIntoSlot(slotId: string, versionLabel: string) {
    otaTargetSlot = slotId;
    otaTargetVersion = versionLabel || slotId;
    otaFlowPhase = "booting";
    otaFlowError = "";
    setBoardUpdateActivity(id, "Rebooting…");
    breadcrumb(`auto-boot into installed slot ${slotId} on ${id}`);
    try {
      await call("board.slots.trial", { id, slot: slotId });
      // Dismiss the completed upload record once trial boot is requested so the flow moves seamlessly to rebooting.
      await call("board.slots.install.dismiss", { id }).catch(() => {});
    } catch (e) {
      otaFlowError = e instanceof Error ? e.message : String(e);
      otaFlowPhase = "failed";
      setBoardUpdateActivity(id, null);
    }
  }

  // Track board switch cleanly
  let otaFlowBoardId = "";
  $effect(() => {
    if (otaFlowBoardId !== id) {
      otaFlowBoardId = id;
      otaModalOpen = false;
      otaStaged = null;
      otaFlowPhase = "idle";
      otaTargetSlot = "";
      otaTargetVersion = "";
      otaFlowError = "";
      otaAutoBootedKey = "";
    }
  });

  // Seamless 4-step OTA state machine:
  // Step 1: Upload & verify (`install`) ->
  // Step 2: Auto-boot newly installed slot (`board.slots.trial`) ->
  // Step 3: Track reboot -> offline -> reconnecting -> online ->
  // Step 4: Calm trial verification ("Verifying new OS (auto-confirming…)") -> "Updated to <version>"!
  $effect(() => {
    const inst = install;
    const isOnline = online;
    const isLive = Boolean(board?.connection?.live);
    const curRunning = runningSlot;
    const curList = list;
    const targetId = id;

    untrack(() => {
      if (inst && !inst.final) {
        if (otaFlowPhase === "idle" || otaFlowPhase === "confirmed" || otaFlowPhase === "failed") {
          otaFlowPhase = "uploading";
        }
        otaTargetVersion = inst.title || otaTargetVersion;
        return;
      }
      if (inst?.stage === "failed" || inst?.stage === "cancelled") {
        otaFlowPhase = "failed";
        otaFlowError = inst.detail || "Install did not complete.";
        setBoardUpdateActivity(targetId, null);
        return;
      }
      if (inst?.stage === "done") {
        const installedSlot = (inst.slot || inst.detail || "").trim();
        const key = `${targetId}:${installedSlot}:${inst.file}:${inst.title}`;
        if (installedSlot && otaAutoBootedKey !== key) {
          otaAutoBootedKey = key;
          void triggerAutoBootIntoSlot(installedSlot, inst.title || installedSlot);
        }
        return;
      }

      if (otaFlowPhase === "booting") {
        if (!isOnline) {
          otaFlowPhase = "offline";
          setBoardUpdateActivity(targetId, "Rebooting…");
        } else if (curRunning && curRunning.id === otaTargetSlot) {
          if (curRunning.trial) {
            otaFlowPhase = "verifying";
            setBoardUpdateActivity(targetId, "Verifying OS…");
          } else {
            otaTargetVersion = curRunning.version || otaTargetVersion;
            otaFlowPhase = "confirmed";
            setBoardUpdateActivity(targetId, null);
          }
        } else if (curList?.trial_slot && curList.trial_slot === otaTargetSlot && curRunning?.trial) {
          otaFlowPhase = "verifying";
          setBoardUpdateActivity(targetId, "Verifying OS…");
        }
      } else if (otaFlowPhase === "offline") {
        if (isOnline && !isLive) {
          otaFlowPhase = "reconnecting";
          setBoardUpdateActivity(targetId, "Reconnecting…");
        } else if (isOnline && isLive) {
          if (curRunning?.trial || curList?.trial) {
            otaFlowPhase = "verifying";
            setBoardUpdateActivity(targetId, "Verifying OS…");
          } else {
            otaTargetVersion = curRunning?.version || otaTargetVersion;
            otaFlowPhase = "confirmed";
            setBoardUpdateActivity(targetId, null);
          }
        }
      } else if (otaFlowPhase === "reconnecting") {
        if (isOnline && isLive) {
          if (curRunning?.trial || curList?.trial) {
            otaFlowPhase = "verifying";
            setBoardUpdateActivity(targetId, "Verifying OS…");
          } else {
            otaTargetVersion = curRunning?.version || otaTargetVersion;
            otaFlowPhase = "confirmed";
            setBoardUpdateActivity(targetId, null);
          }
        }
      } else if (otaFlowPhase === "verifying") {
        if (isOnline && isLive && curRunning && !curRunning.trial && !curList?.trial) {
          otaTargetVersion = curRunning.version || otaTargetVersion;
          otaFlowPhase = "confirmed";
          setBoardUpdateActivity(targetId, null);
        }
      } else if (otaFlowPhase === "idle" && isOnline && isLive && curRunning?.trial) {
        // Board opened while already in trial boot: track verification calmly.
        otaTargetSlot = curRunning.id;
        otaTargetVersion = curRunning.version || curRunning.id;
        otaFlowPhase = "verifying";
      }
    });
  });

  const activeTrialSlot = $derived(
    online && !stale ? list?.slots.find((s) => s.trial && s.running) ?? null : null,
  );
  const trialPendingReason = $derived((list?.trial?.reason ?? "").trim());
  const trialConfirmInS = $derived(
    typeof list?.trial?.confirm_in_s === "number" && Number.isFinite(list.trial.confirm_in_s)
      ? Math.max(0, Math.round(list.trial.confirm_in_s))
      : null,
  );
  const trialVerifyingLabel = $derived(
    trialConfirmInS !== null && trialConfirmInS > 0
      ? `Verifying new OS (auto-confirming in ${trialConfirmInS}s…)`
      : "Verifying new OS (auto-confirming…)",
  );
  const showOtaBanner = $derived(
    !hostedDevice &&
      (installing ||
        otaFlowPhase !== "idle" ||
        activeTrialSlot !== null ||
        Boolean(install && install.stage !== "done")),
  );

  const STAGE: Record<string, string> = {
    preparing: "Preparing",
    waiting: "Waiting for board",
    sending: "Transferring",
    installing: "Installing",
    unknown: "Verifying",
    failed: "Failed",
    cancelled: "Cancelled",
    done: "Installed",
  };
  function installLine(): string {
    if (!install) return "";
    if (install.busy) return install.busy;
    const pct = install.percent !== null ? `${Math.round(install.percent)}% · ` : "";
    if (install.stage === "sending" && install.sent !== null && install.total !== null)
      return `${pct}${size(install.sent)} of ${size(install.total)}`;
    return `${pct}${install.detail}`;
  }
  function slotDetail(slot: Slot): string {
    if (slot.trial && slot.running) {
      return trialPendingReason
        ? `${trialVerifyingLabel} · ${trialPendingReason}`
        : `${trialVerifyingLabel} — falls back to ${list?.default ? slotName(list.default) : "default"} if unhealthy.`;
    }
    if (slot.trial) return "Trial boot requested; board is restarting into this slot.";
    if (slot.failed) return `Boot failed (${slot.failures} ${slot.failures === 1 ? "failure" : "failures"}).`;
    if (slot.running && slot.default) return `Running now · ${size(slot.size)} · ${slot.signed}`;
    if (slot.running) return `Running now (not default) · ${size(slot.size)}`;
    if (slot.default && list?.trial_slot) return "Fallback default while new OS verifies.";
    if (slot.default) return "Default at next boot.";
    if (slot.pinned) return "Pinned · excluded from keep-last-N pruning.";
    if (slot.previous) return `Previous default · kept by keep-last-${list?.keep ?? ""}.`;
    return `${size(slot.size)} · ${slot.signed}`;
  }
  const fallback = (slot: Slot) => slot.default && !slot.running && !slot.trial && Boolean(list?.trial_slot);
  const removable = (slot: Slot) => !slot.running && !slot.default && !slot.trial && !slot.pinned && (list?.slots.length ?? 0) > 1;
  const keeps = $derived([...new Set([1, 2, 3, 4, 5, 6, 7, 8, 9, list?.keep ?? 3])].filter((n) => n > 0).sort((a, b) => a - b));
  function shortSlotLabel(slot: string): string {
    const basic = slotName(slot);
    if (basic.length <= 16) return basic;
    // Compact long Gaia slot IDs like `helios-raze-2026.1.0-dev.1067-0ae6f3bd` -> `dev.1067-0ae6f3bd`
    const parts = basic.split("-").filter(Boolean);
    if (parts.length >= 2) {
      const tail = parts.slice(-2).join("-");
      if (tail.length <= 20) return tail;
    }
    return basic.slice(-16);
  }
  const bootsRead = $derived(board?.slots?.state === "ok" ? board.slots : undefined);
  /** Why the slots are not listed, as the board said it: its error, that it has none, or that it said nothing. */
  const slotsNote = $derived(
    board?.slots?.state === "error"
      ? board.slots.error
      : board?.slots?.state === "none"
        ? "This board does not expose A/B OS slots."
        : "Slots not reported.",
  );
  const boots = $derived.by(() => {
    const raw = [...(bootsRead?.boots ?? [])].reverse().slice(0, 12);
    return raw.map((b) => {
      const year = Number(b.utc.slice(0, 4));
      const t = year >= 2000 ? dayTime(Date.parse(b.utc), app.now) : `boot #${b.n}`;
      return { n: b.n, time: t, slot: shortSlotLabel(b.slot), rawSlot: slotName(b.slot), outcome: b.outcome, reset: b.reset };
    });
  });
  // Last boots is a short strip under the slots (the user, 2026-12-04: it "takes up a lot of space"): the newest
  // few, and the rest of the twelve on a click.
  const BOOTS_SHOWN = 3;
  let bootsAll = $state(false);
  const bootsShown = $derived(bootsAll ? boots : boots.slice(0, BOOTS_SHOWN));

  // In standalone On-Board Web Mode (1 single board, no peer fleet), the Sidebar acts as the
  // board's primary navigation rail, so we omit duplicate tab buttons in the compact workbench bar.
  const fleetGroups = $derived(tree(inventory()));
  const isStandaloneWeb = $derived(
    IS_WEB_MODE &&
      fleetGroups.controllers.length === 0 &&
      fleetGroups.offline.length === 0 &&
      fleetGroups.boards.length === 1 &&
      pageOf(fleetGroups.boards[0]!) === "board",
  );

  const singleVersion = $derived.by(() => {
    if (!device) return "";
    const prod = (device.identity.versions["product"] ?? "").trim();
    const os = (device.identity.versions["os"] ?? "").trim();
    if (!prod && !os) return "";
    if (!prod) return os;
    if (!os) return prod;
    const prodLo = prod.toLowerCase();
    const osLo = os.toLowerCase();
    const osBare = osLo.replace(/^v(?=\d)/, "");
    if (prodLo === osLo || prodLo.includes(osLo) || (osBare && prodLo.includes(osBare))) return prod;
    if (osLo.includes(prodLo)) return os;
    return `${prod} ${os}`;
  });

  // ----- capability-gated workbench tabs ---------------------------------------------------
  type Workspace =
    | "overview"
    | "pipelines"
    | "cameras"
    | "results"
    | "calibration"
    | "hardware"
    | "files"
    | "terminal"
    | "logs"
    | "slots"
    | "orion"
    | "addons"
    | `addon:${string}`;
  type LegacyWorkspace = Workspace | "field" | "depth3d";
  type PipelinesMode = "simple" | "graph" | "cameras";
  type WsIcon = "chip" | "bolt" | "camera" | "locate" | "cube" | "gear" | "activity" | "folder" | "terminal" | "log" | "drive" | "link" | "layers";

  let workspace = $state<Workspace>("overview");
  let pipelinesInitialMode = $state<PipelinesMode>("simple");
  let addonsInitialAddon = $state<string | null>(null);
  let addonsInitialSubTab = $state<"page" | "manage" | "logs" | null>(null);
  let systemMenuOpen = $state(false);
  let systemBtnEl = $state<HTMLButtonElement | null>(null);
  let systemMenuPos = $state<{ top: number; left: number; rightAlign: boolean }>({ top: 0, left: 0, rightAlign: false });
  let pipelinesMenuOpen = $state(false);
  let pipelinesBtnEl = $state<HTMLButtonElement | null>(null);
  let pipelinesMenuPos = $state<{ top: number; left: number }>({ top: 0, left: 0 });

  // Keep-alive 3D container tracking per board `id` so switching Overview (IMU) / Results /
  // Calibration never tears down and recreates WebGL contexts.
  let visitedForId = $state("");
  let visitedOverview = $state(true);
  let visitedResults = $state(false);
  let visitedCalibration = $state(false);

  $effect(() => {
    const currentId = id;
    const ws = workspace;
    untrack(() => {
      if (visitedForId !== currentId) {
        visitedForId = currentId;
        visitedOverview = ws === "overview";
        visitedResults = ws === "results";
        visitedCalibration = ws === "calibration";
      } else {
        if (ws === "overview" && !visitedOverview) visitedOverview = true;
        if (ws === "results" && !visitedResults) visitedResults = true;
        if (ws === "calibration" && !visitedCalibration) visitedCalibration = true;
      }
    });
  });

  const SYSTEM_TABS: ReadonlySet<Workspace> = new Set(["hardware", "orion", "files", "logs", "slots", "terminal"]);

  function toggleSystemMenu() {
    if (systemMenuOpen) {
      systemMenuOpen = false;
      return;
    }
    if (systemBtnEl && typeof window !== "undefined") {
      const r = systemBtnEl.getBoundingClientRect();
      const menuW = 212;
      const estH = (systemTabs.length + 5) * 29 + 24;
      const rightAlign = r.left + menuW > window.innerWidth - 12;
      const top = Math.max(8, Math.min(window.innerHeight - estH - 8, Math.round(r.bottom + 5)));
      systemMenuPos = {
        top,
        left: rightAlign ? Math.max(8, Math.round(r.right - menuW)) : Math.round(r.left),
        rightAlign,
      };
    }
    systemMenuOpen = true;
    pipelinesMenuOpen = false;
  }

  function togglePipelinesMenu() {
    if (pipelinesMenuOpen) {
      pipelinesMenuOpen = false;
      return;
    }
    if (pipelinesBtnEl && typeof window !== "undefined") {
      const r = pipelinesBtnEl.getBoundingClientRect();
      const menuW = 216;
      const top = Math.max(8, Math.round(r.bottom + 5));
      const left = Math.max(8, Math.min(window.innerWidth - menuW - 8, Math.round(r.left)));
      pipelinesMenuPos = { top, left };
    }
    pipelinesMenuOpen = true;
    systemMenuOpen = false;
  }

  $effect(() => {
    if (!pipelinesMenuOpen || typeof window === "undefined") return;
    const onDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest("[data-pipelines-menu]") || target?.closest('[data-ws="pipelines"]')) return;
      pipelinesMenuOpen = false;
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") pipelinesMenuOpen = false;
    };
    const onResize = () => {
      pipelinesMenuOpen = false;
    };
    window.addEventListener("pointerdown", onDown, true);
    window.addEventListener("keydown", onKey);
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("resize", onResize);
    };
  });

  $effect(() => {
    if (!systemMenuOpen || typeof window === "undefined") return;
    const onDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest("[data-system-menu]") || target?.closest('[data-ws="system"]')) return;
      systemMenuOpen = false;
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") systemMenuOpen = false;
    };
    const onResize = () => {
      systemMenuOpen = false;
    };
    window.addEventListener("pointerdown", onDown, true);
    window.addEventListener("keydown", onKey);
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("resize", onResize);
    };
  });

  // The tab the address names (Sidebar `?tab=` links, the command palette), once the board offers it. A tab that is
  // clicked goes into the address too: an address still naming the old one took the click back at the next thing the
  // board said, and a link to a tab left by a click did nothing.
  const routeTab = $derived.by((): LegacyWorkspace | "" => {
    const t = route.tab as LegacyWorkspace | "";
    if (route.page !== "board" || route.arg !== id || t === "") return "";
    const offered = t === "field" || t === "depth3d" || (t === "cameras" && hasVisionStudio) || workspaces.some((w) => w.id === t);
    return offered ? t : "";
  });
  $effect(() => {
    if (routeTab !== "") {
      selectWorkspace(routeTab, false);
    } else if (route.page === "board" && route.arg === id && route.tab === "" && isStandaloneWeb) {
      workspace = "overview";
    }
  });

  function selectWorkspace(next: LegacyWorkspace, syncRoute = true) {
    let resolved: Workspace;
    if (next === "cameras" && hasVisionStudio) {
      pipelinesInitialMode = "cameras";
      resolved = "pipelines";
    } else if (next === "field" || next === "depth3d") {
      resolved = hasVisionStudio ? "results" : "overview";
    } else {
      resolved = next as Workspace;
    }
    workspace = resolved;
    systemMenuOpen = false;
    pipelinesMenuOpen = false;
    if (resolved !== "addons") {
      addonsInitialAddon = null;
      addonsInitialSubTab = null;
    }
    if (!syncRoute) return;
    // On its own the board page's tabs are the app's pages, and Back goes through them.
    if (isStandaloneWeb) go("board", id, resolved);
    else goInPlace("board", id, resolved);
  }

  const productStr = $derived(
    (device?.identity.versions["product"] ?? device?.identity.versions["slot"] ?? "").toLowerCase(),
  );
  const isRaze = $derived(
    (device?.id ?? "").toLowerCase().startsWith("raze:") ||
      (device?.identity.model ?? "").toLowerCase().includes("raze") ||
      (device?.model_name ?? "").toLowerCase().includes("raze") ||
      (device?.id ?? "").toLowerCase().startsWith("simulated:"),
  );
  const hasVisionStudio = $derived(
    productStr.includes("helios") ||
      productStr.includes("demo-os") ||
      (device?.id ?? "").startsWith("simulated:") ||
      (board?.hardware ?? []).some((d) => {
        const n = d.name.toLowerCase();
        return n.includes("daedalus") || n.includes("eidos") || n.includes("styx");
      }),
  );

  const hasSlotsCapability = $derived(
    device?.role !== "controller" && board?.slots?.state !== "none",
  );
  const hasImuHardware = $derived.by(() => {
    const hw = board?.hardware ?? [];
    if (hw.length === 0) return false; // Nothing reported: no IMU claimed.
    return hw.some((dev) => {
      const n = dev.name.toLowerCase();
      const k = (dev.kind ?? "").toLowerCase();
      if (n.includes("imu") || n.includes("orientation") || n.includes("gyro") || n.includes("accel") || k.includes("imu") || k.includes("orientation")) {
        return true;
      }
      if ((dev.contracts ?? []).some((c) => c.startsWith("orientation/") || c.startsWith("imu/"))) {
        return true;
      }
      return dev.readings.some((r) => {
        const rn = r.name.toLowerCase();
        return rn.includes("quaternion") || rn.includes("angular_rate") || rn.includes("acceleration") || rn === "roll" || rn === "pitch" || rn === "yaw";
      });
    });
  });

  const workspaces = $derived.by((): { id: Workspace; label: string; icon: WsIcon }[] => {
    const out: { id: Workspace; label: string; icon: WsIcon }[] = [
      { id: "overview", label: "Overview", icon: "chip" },
    ];
    if (hostedDevice) {
      if (hostedModules.includes("vision")) {
        out.push({ id: "pipelines", label: "Cameras & Pipelines", icon: "bolt" });
        out.push({ id: "results", label: "Results", icon: "cube" });
      } else if (
        hostedModules.includes("camera") ||
        cameras.length > 0 ||
        hosted?.offers?.includes("board.camera.frame")
      ) {
        out.push({ id: "cameras", label: "Cameras", icon: "camera" });
      }
      if (hostedModules.includes("board") || hostedModules.includes("hardware")) {
        out.push({ id: "hardware", label: "Hardware", icon: "activity" });
      }
      if (hostedModules.includes("board")) out.push({ id: "logs", label: "Logs", icon: "log" });
      if (hostedModules.includes("slots")) out.push({ id: "slots", label: "Updates & Slots", icon: "drive" });
      return out;
    }
    if (hasVisionStudio) {
      out.push({ id: "pipelines", label: "Cameras & Pipelines", icon: "bolt" });
      out.push({ id: "results", label: "Results", icon: "cube" });
      out.push({ id: "calibration", label: "Calibration", icon: "gear" });
    } else {
      out.push({ id: "cameras", label: "Cameras", icon: "camera" });
    }
    // The board's add-ons, when its helios-api offers them (HeliOS docs/addons.md): one tab, its list the switcher.
    if (addonsOffered) out.push({ id: "addons", label: "Add-ons", icon: "layers" });
    for (const a of pagedAddons) {
      out.push({ id: `addon:${a.name}` as Workspace, label: a.title || a.name, icon: "layers" });
    }
    out.push({ id: "hardware", label: "Hardware", icon: "activity" });
    out.push({ id: "orion", label: "Network & NT4", icon: "link" });
    if (device?.role !== "controller") {
      out.push({ id: "files", label: "Files & Models", icon: "folder" });
    }
    out.push({ id: "logs", label: "Logs", icon: "log" });
    if (hasSlotsCapability) {
      out.push({ id: "slots", label: "Updates & Slots", icon: "drive" });
    }
    if (device?.role !== "controller") {
      out.push({ id: "terminal", label: "Terminal", icon: "terminal" });
    }
    return out;
  });

  // Clean 5-slot single-tier navigation for Linux/HeliOS boards (zero stacked bars, zero scrollbars
  // at 1024×680): Overview | Cameras & Pipelines | Results | Calibration | System ▾.
  // Non-vision boards get Overview | Cameras | System ▾. Hosted MCUs keep their compact flat list.
  const primaryTabs = $derived.by((): { id: Workspace; label: string; icon: WsIcon }[] => {
    if (hostedDevice) return workspaces;
    const out: { id: Workspace; label: string; icon: WsIcon }[] = [
      { id: "overview", label: "Overview", icon: "chip" },
    ];
    if (hasVisionStudio) {
      out.push({ id: "pipelines", label: "Cameras & Pipelines", icon: "bolt" });
      out.push({ id: "results", label: "Results", icon: "cube" });
      out.push({ id: "calibration", label: "Calibration", icon: "gear" });
    } else {
      out.push({ id: "cameras", label: "Cameras", icon: "camera" });
    }
    if (addonsOffered) out.push({ id: "addons", label: "Add-ons", icon: "layers" });
    return out;
  });

  const systemTabs = $derived.by((): { id: Workspace; label: string; icon: WsIcon }[] => {
    if (hostedDevice) return [];
    return workspaces.filter((w) => SYSTEM_TABS.has(w.id));
  });
  const activeSystemAddon = $derived.by(
    () => systemPlacedAddons.find((a) => workspace === (`addon:${a.name}` as Workspace)) ?? null,
  );
  const activePipelineAddon = $derived.by(
    () => pipelinePlacedAddons.find((a) => workspace === (`addon:${a.name}` as Workspace)) ?? null,
  );
  const activeSystemTab = $derived(
    systemTabs.find((w) => w.id === workspace) ??
      (activeSystemAddon ? { id: `addon:${activeSystemAddon.name}` as Workspace, label: activeSystemAddon.title || activeSystemAddon.name, icon: "layers" as WsIcon } : null),
  );
  const activeWorkspaceLabel = $derived(workspaces.find((w) => w.id === workspace)?.label ?? "Overview");
  const showNavStack = $derived(!isStandaloneWeb);

  $effect(() => {
    const current = workspaces;
    if (!current.some((w) => w.id === untrack(() => workspace))) {
      workspace = "overview";
    }
  });

  const cameras = $derived<BoardCamera[]>(board?.cameras ?? []);
  const unread = $derived(!online ? "Board is offline." : "");

  // ----- Dedicated Board Logs tab (100% Capability-Based Unit List!) -----------------------
  let logUnit = $state<string>("all");
  const logUnits = $derived.by((): { id: string; label: string }[] => {
    const seen = new Set<string>();
    const list: { id: string; label: string }[] = [{ id: "all", label: "All" }];
    if (journalOffered) {
      for (const u of journalUnits) list.push({ id: u, label: u });
      if (logUnit !== "all" && !journalUnits.includes(logUnit)) list.push({ id: logUnit, label: logUnit });
      return list;
    }
    for (const u of board?.units ?? []) {
      if (u && !seen.has(u)) {
        seen.add(u);
        list.push({ id: u, label: u });
      }
    }
    for (const entry of rootLogEntries) {
      if (entry.unit && !seen.has(entry.unit)) {
        seen.add(entry.unit);
        list.push({ id: entry.unit, label: entry.unit });
      }
    }
    return list;
  });

  $effect(() => {
    const units = logUnits;
    const cur = untrack(() => logUnit);
    if (cur !== "all" && !units.some((u) => u.id === cur)) {
      logUnit = "all";
    }
  });
  let logFilter = $state<"all" | "warn" | "err">("all");
  let logSearch = $state("");
  let logsPaused = $state(false);
  let clearedAtMs = $state(0);
  let frozenLogs = $state<LogRow[] | null>(null);
  let clockNoticeDismissed = $state(false);
  let rootLogEntries = $state<{ source: string; unit: string; level: string; text: string }[]>([]);
  let rootLogFiles = $state<string[]>([]);
  let rootLogsFetching = $state(false);
  // Non-reactive guards prevent $effect re-entry loops when a board does not offer root logs.
  let rootLogsFetchedFor = "";
  let rootLogsUnsupportedFor = "";
  let boardLogsNotice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let exportingDiag = $state(false);

  async function fetchRootLogs(force = false) {
    if (!online || rootLogsFetching) return;
    if (!force && (rootLogsFetchedFor === id || rootLogsUnsupportedFor === id)) return;
    const targetId = id;
    rootLogsFetching = true;
    rootLogsFetchedFor = targetId;
    try {
      const res = await call<{
        entries?: { source: string; unit: string; level: string; text: string }[];
        files_read?: string[];
      }>("board.logs.fetch", { id: targetId, limit: 300 });
      if (id === targetId) {
        rootLogEntries = res.entries ?? [];
        rootLogFiles = res.files_read ?? [];
      }
    } catch {
      // Board does not expose logs/app file roots (e.g. `not found`); stop retrying automatically.
      rootLogsUnsupportedFor = targetId;
    } finally {
      rootLogsFetching = false;
    }
  }

  $effect(() => {
    const activeId = id;
    const isLogs = workspace === "logs";
    const isOnline = online;
    if (isLogs && isOnline && activeId) {
      untrack(() => {
        void fetchRootLogs(false);
      });
    }
  });

  // ----- The board API over Orion (its `helios-*` resource): what it offers, its journal, a software restart --------
  // The board's record lists the calls it offers; a board without them keeps the older pieces above.
  let heliosCalls = $state<string[]>([]);
  let heliosCallsFor = "";
  const journalOffered = $derived(online && heliosCalls.includes("board.journal"));
  const softwareRestartOffered = $derived(online && heliosCalls.includes("board.software.restart"));
  // The board's diagnostics capture (HeliOS docs/diagnostics.md): offered first wherever a restart is, so a fault's
  // state is taken before a restart clears it.
  const captureOffered = $derived(online && heliosCalls.includes("board.diagnostics.capture"));
  const addonsOffered = $derived(heliosCalls.includes("addon.list"));
  // This board's clock against each peer it hears (board.clock.peers, HeliOS docs/two-board-sync.md), read once a
  // second while the Overview is open. In sync while the board leans on a fresh method (`using`); with none fresh, its
  // offset is carried by the drift estimate alone: drifting (HeliOS 2026-12-11).
  const clockOffered = $derived(online && heliosCalls.includes("board.clock.peers"));
  let clockPeers = $state<ClockPeer[]>([]);
  $effect(() => {
    const targetId = id;
    if (!clockOffered || workspace !== "overview" || !targetId) {
      clockPeers = [];
      return;
    }
    let live = true;
    let asking = false;
    let failed = "";
    const read = async () => {
      if (asking) return;
      asking = true;
      try {
        const raw = await call<unknown>("board.clock.peers", { id: targetId });
        if (live) clockPeers = clockPeersOf(raw);
        failed = "";
      } catch (error) {
        if (live) clockPeers = [];
        // Logged once per new error, not once a second.
        if (String(error) !== failed) logUiError("board.clock.peers", error);
        failed = String(error);
      } finally {
        asking = false;
      }
    };
    void read();
    const timer = window.setInterval(() => {
      if (!document.hidden) void read();
    }, 1000);
    return () => {
      live = false;
      window.clearInterval(timer);
    };
  });
  const resolvedBoardHost = $derived(
    IS_WEB_MODE
      ? location.hostname
      : (extractDirectBoardIp(device?.ip) ??
          extractDirectBoardIp(device?.app_url) ??
          extractDirectBoardIp(device?.identity.address)),
  );

  // Who drives the LED ring and which add-ons expose pages / navigation placements.
  type ListedAddon = {
    title?: string;
    name: string;
    version?: string;
    state: string;
    why?: string | null;
    page?: string;
    url?: string | null;
    page_sha256?: string | null;
    page_placement?: string | null;
    cameras?: string[];
    claims?: { kind: string; value?: unknown; met: boolean }[];
    icon?: IconRef;
    icon_dark?: IconRef;
  };
  type DescribedAddon = {
    name: string;
    page_kind: string;
    page?: Record<string, unknown> | null;
    page_sha256?: string | null;
    calls?: { name: string; args: { name: string; type: string; default?: unknown }[]; ok: string; policy: string; summary?: string | null }[];
    url?: string | null;
  };
  function ringHolderOf(list: ListedAddon[] | null | undefined): ListedAddon | null {
    // A running add-on drives what it holds; a stopped one drives nothing.
    const holder = (list ?? []).find(
      (a) =>
        a.state === "running" &&
        (a.claims ?? []).some((c) => c.kind === "hardware" && c.value === "led-ring" && c.met),
    );
    return holder ?? null;
  }
  let listedAddons = $state<ListedAddon[]>([]);
  let addonPlacementOverrides = $state<Record<string, AddonPlacement>>({});
  let addonDescribedCache = $state<Record<string, DescribedAddon>>({});
  let standaloneAddonFrameShown = $state("");
  const ringHolder = $derived(ringHolderOf(listedAddons));

  const pagedAddons = $derived(
    listedAddons.filter((a) => a.page === "web" || a.page === "described"),
  );
  const topPlacedAddons = $derived(
    hostedDevice
      ? []
      : pagedAddons.filter((a) => resolveAddonPlacement(id, a.name, a.page_placement, addonPlacementOverrides) === "top"),
  );
  const pipelinePlacedAddons = $derived(
    hostedDevice
      ? []
      : pagedAddons.filter((a) => resolveAddonPlacement(id, a.name, a.page_placement, addonPlacementOverrides) === "pipelines"),
  );
  const systemPlacedAddons = $derived(
    hostedDevice
      ? []
      : pagedAddons.filter((a) => resolveAddonPlacement(id, a.name, a.page_placement, addonPlacementOverrides) === "system"),
  );
  const activeStandaloneAddon = $derived.by((): ListedAddon | null => {
    if (!workspace.startsWith("addon:")) return null;
    const name = workspace.slice("addon:".length);
    return listedAddons.find((a) => a.name === name) ?? null;
  });
  const activeStandaloneAddonUrl = $derived(resolveAddonUrl(activeStandaloneAddon?.url, resolvedBoardHost));

  $effect(() => {
    const activeId = id;
    addonPlacementOverrides = readAddonPlacementOverrides(activeId);
    if (typeof window === "undefined") return;
    const onPlacement = (ev: Event) => {
      const detail = (ev as CustomEvent<{ boardId?: string }>).detail;
      if (!detail?.boardId || detail.boardId === activeId) {
        addonPlacementOverrides = readAddonPlacementOverrides(activeId);
      }
    };
    window.addEventListener(ADDON_PLACEMENT_EVENT, onPlacement);
    return () => window.removeEventListener(ADDON_PLACEMENT_EVENT, onPlacement);
  });

  // Follow `addon.list` and `addons:<id>` whenever the board offers add-ons and is online,
  // so top-bar / dropdown placements and LED ring holder stay live across every tab.
  $effect(() => {
    const activeId = id;
    if (!online || !addonsOffered) {
      if (!addonsOffered) listedAddons = [];
      return;
    }
    untrack(() => {
      call<ListedAddon[]>("board.addon.list", { id: activeId })
        .then((list) => {
          if (id === activeId && Array.isArray(list)) listedAddons = list;
        })
        .catch((e) => logUiError("board.addon.list", e));
    });
  });
  const addonsSaid = $derived(topic<ListedAddon[]>(`addons:${id}`));
  $effect(() => {
    const now = addonsSaid;
    if (Array.isArray(now)) listedAddons = now;
  });

  $effect(() => {
    const cur = activeStandaloneAddon;
    const activeId = id;
    if (!cur || !online || cur.page !== "described") return;
    const have = untrack(() => addonDescribedCache[cur.name]);
    if (have && have.page_sha256 === (cur.page_sha256 ?? null)) return;
    untrack(() => {
      call<DescribedAddon>("board.addon.describe", { id: activeId, name: cur.name })
        .then((got) => {
          if (id === activeId) addonDescribedCache = { ...addonDescribedCache, [cur.name]: got };
        })
        .catch((e) => logUiError("board.addon.describe", e));
    });
  });

  function openAddonManage(name: string) {
    addonsInitialAddon = name;
    addonsInitialSubTab = "manage";
    selectWorkspace("addons");
  }

  $effect(() => {
    const activeId = id;
    if (!online || !activeId || untrack(() => heliosCallsFor) === activeId) return;
    untrack(() => {
      heliosCallsFor = activeId;
      call<{ calls: string[] }>("board.helios.offers", { id: activeId })
        .then((res) => {
          if (id === activeId) heliosCalls = res.calls ?? [];
        })
        .catch((e) => {
          heliosCallsFor = "";
          logUiError("board.helios.offers", e);
        });
    });
  });

  type JournalEntry = { ts_ms: number; unit: string; level: string; text: string };
  /** One board.journal answer (HeliOS api/board.toml `shape.journal`): `older` reads the lines before it (`before`),
   *  null at the oldest kept line; `next` (and `cursor`) the lines after it; `truncated` that the board cut the page
   *  to fit its answer. */
  type JournalAnswer = {
    entries: JournalEntry[];
    cursor: string | null;
    older?: string | null;
    next?: string | null;
    truncated?: boolean;
  };
  /** A page as the Logs view holds it: its lines, where the lines before it start, and on which side the board cut
   *  it (going back it keeps the newest, so the cut is above; going forward it keeps the oldest, so below). */
  type JournalPage = { entries: JournalEntry[]; older: string | null; cut: "above" | "below" | null };
  /** The most journal lines the page keeps while following: past it, the oldest pages go. */
  const JOURNAL_KEEP = 2000;
  /** The lines one journal read asks for, on every board. Never the whole journal: every read names `lines`, and a
   *  board whose answer has less room sends fewer and says `truncated`. */
  const JOURNAL_PAGE = 300;
  let journalPages = $state<JournalPage[]>([]);
  let journalUnits = $state<string[]>([]);
  let journalError = $state("");
  let journalReading = $state(false);
  let journalAsked = false;
  let journalCursor: string | null = null;
  let journalFor = "";
  /** Where Older reads from: the oldest page's `older`, null when that page starts at the board's oldest line. */
  const journalOlder = $derived(journalPages[0]?.older ?? null);

  const journalPageOf = (res: JournalAnswer, back: boolean): JournalPage => ({
    entries: res.entries,
    older: res.older ?? null,
    cut: res.truncated ? (back ? "above" : "below") : null,
  });

  /** Reads the board's journal: the newest lines of the chosen unit (`fresh`), those after the last read, or
   *  (`older`) the page before the oldest the view holds. */
  async function readJournal(fresh: boolean, older = false) {
    if (!journalOffered) return;
    if (journalReading) {
      // A fresh read is never lost to the one under way: it follows it.
      if (fresh) journalAsked = true;
      return;
    }
    if (older && !journalOlder) return;
    const targetId = id;
    const unit = logUnit === "all" ? "" : logUnit;
    journalReading = true;
    try {
      if (fresh) {
        const units = await call<{ units: string[] }>("board.journal.units", { id: targetId });
        if (id === targetId) journalUnits = units.units ?? [];
      }
      const res = await call<JournalAnswer>("board.journal", {
        id: targetId,
        unit,
        lines: JOURNAL_PAGE,
        ...(older ? { before: journalOlder } : { after: fresh ? "" : (journalCursor ?? "") }),
      });
      if (id !== targetId || unit !== (logUnit === "all" ? "" : logUnit)) return;
      if (older) {
        if (res.entries.length > 0 || res.older == null) journalPages = [journalPageOf(res, true), ...journalPages];
      } else if (fresh) {
        journalPages = [journalPageOf(res, true)];
        journalCursor = res.next ?? res.cursor ?? null;
      } else {
        if (res.entries.length > 0) {
          const pages = [...journalPages, journalPageOf(res, false)];
          let lines = pages.reduce((n, page) => n + page.entries.length, 0);
          while (lines > JOURNAL_KEEP && pages.length > 1) lines -= pages.shift()!.entries.length;
          journalPages = pages;
        }
        journalCursor = res.next ?? res.cursor ?? journalCursor;
      }
      journalError = "";
    } catch (e) {
      journalError = e instanceof Error ? e.message : String(e);
      logUiError("board.journal", e);
    } finally {
      journalReading = false;
      if (journalAsked) {
        journalAsked = false;
        void readJournal(true);
      }
    }
  }

  /** Whether the journal is on screen: the Logs page, or Overview's Live Board Log. */
  const journalShown = $derived(journalOffered && (workspace === "logs" || workspace === "overview"));
  // A fresh read when either opens on a board that offers its journal, and when the unit changes.
  $effect(() => {
    const key = `${workspace}|${id}|${logUnit}`;
    if (!journalShown) {
      untrack(() => (journalFor = ""));
      return;
    }
    const prev = untrack(() => journalFor);
    if (prev === key) return;
    const otherBoard = prev.split("|")[1] !== id;
    untrack(() => {
      journalFor = key;
      if (otherBoard) journalPages = [];
      void readJournal(true);
    });
  });

  /** How often the page asks for the lines after the last it has, while they show and the Logs page is not paused. */
  const JOURNAL_FOLLOW_MS = 2000;
  $effect(() => {
    if (!journalShown || (workspace === "logs" && logsPaused)) return;
    const timer = setInterval(() => {
      if (!document.hidden) void readJournal(false);
    }, JOURNAL_FOLLOW_MS);
    return () => clearInterval(timer);
  });

  let softwareRestart = $state<{ tone: "ok" | "err"; text: string } | null>(null);
  const showWorkbenchBar = $derived(
    showNavStack || rebootPhase !== "idle" || !online || locating || Boolean(softwareRestart) || Boolean(board?.busy),
  );
  // Match `.body` grid-template-rows to the exact number of visible top bars (`.wb-bar`, `.ota-banner`)
  // so the active workspace pane ALWAYS occupies the `minmax(0,1fr)` row — never Row 1 (`auto`) in
  // standalone On-Board Web Mode where `.wb-bar` is omitted.
  const boardPageGrid = $derived.by(() => {
    const rows: string[] = [];
    if (showWorkbenchBar) rows.push("auto");
    if (showOtaBanner) rows.push("auto");
    rows.push("minmax(0,1fr)");
    return `grid-template-rows:${rows.join(" ")}; grid-template-columns:minmax(0,1fr);`;
  });
  async function restartSoftware() {
    if (!softwareRestartOffered || busy) return;
    busy = "software-restart";
    softwareRestart = null;
    breadcrumb(`board.software.restart on ${id}`);
    try {
      await call("board.software.restart", { id });
      softwareRestart = { tone: "ok", text: "Software restarting" };
      setTimeout(() => {
        if (softwareRestart?.tone === "ok") softwareRestart = null;
      }, 6000);
    } catch (e) {
      softwareRestart = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function exportBoardDiagnostics() {
    if (exportingDiag) return;
    exportingDiag = true;
    try {
      const arch = await call<{ path: string; bytes: number; files: { name: string }[] }>(
        "support.export_diagnostics",
        { id },
      );
      boardLogsNotice = {
        tone: "ok",
        text: `Diagnostics bundle (${size(arch.bytes)}, ${arch.files.length} files) saved to ${arch.path}`,
      };
    } catch (e) {
      boardLogsNotice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      exportingDiag = false;
    }
  }

  const rawLogs = $derived(board?.logs ?? []);
  const MIN_VALID_EPOCH_MS = Date.UTC(2025, 0, 1);
  const clockUnset = $derived(
    rawLogs.some((l) => l.wall_ms === null || l.wall_ms < MIN_VALID_EPOCH_MS),
  );

  type LogRow = {
    key: string;
    time: string;
    unit?: string;
    level: "info" | "warn" | "err" | "ok";
    text: string;
    isResult?: boolean;
    ts?: number;
    /** Where the board cut a journal page to fit its answer: a mark between lines, not a line. */
    cut?: boolean;
  };
  const fmtBootMs = (ms: number) => {
    const s = Math.floor(ms / 1000);
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const sec = s % 60;
    return `+${h}:${String(m).padStart(2, "0")}:${String(sec).padStart(2, "0")}`;
  };
  const levelOf = (text: string): "info" | "warn" | "err" => {
    const lo = text.toLowerCase();
    if (lo.startsWith("err") || lo.includes("error:") || lo.includes("fault") || lo.includes("failed")) return "err";
    if (lo.startsWith("warn") || lo.includes("warning:") || lo.includes("degraded")) return "warn";
    return "info";
  };

  const liveLogRows = $derived.by((): LogRow[] => {
    const out: LogRow[] = [];
    results.forEach((r, idx) => {
      if (clearedAtMs && r.at_ms < clearedAtMs) return;
      out.push({
        key: `res-${idx}-${r.at_ms}-${r.message}`,
        time: eventTime(r.at_ms, app.now),
        // The board's own resource on a hosted board; nothing is named for a Lemnos board's line.
        unit: hostedDevice ? (hosted?.resource ?? undefined) : undefined,
        level: r.kind === "action" ? "ok" : "err",
        text: r.message,
        isResult: true,
        ts: r.at_ms,
      });
    });
    if (journalOffered) {
      // Clear empties the pages the view holds (clearLogs): a hosted board stamps its lines with its milliseconds
      // since it started, not the time of day, so no time says which lines came before the Clear.
      const cutRow = (p: number, side: "above" | "below"): LogRow => ({
        key: `journal-cut-${p}-${side}`,
        time: "",
        level: "info",
        text:
          side === "above"
            ? "The board sent fewer lines than asked, to fit its answer: Older reads the lines before."
            : "The board sent fewer lines than asked, to fit its answer: the next read brings the rest.",
        cut: true,
      });
      journalPages.forEach((page, p) => {
        if (page.cut === "above") out.push(cutRow(p, "above"));
        page.entries.forEach((entry, i) => {
          out.push({
            key: `journal-${p}-${i}-${entry.ts_ms}`,
            time: hostedDevice ? uptime(entry.ts_ms) : clock(entry.ts_ms),
            unit: entry.unit,
            level: entry.level === "error" ? "err" : entry.level === "warn" ? "warn" : "info",
            text: entry.text,
            ts: entry.ts_ms,
          });
        });
        if (page.cut === "below") out.push(cutRow(p, "below"));
      });
      return out;
    }
    if (rawLogs.length > 0) {
      rawLogs.forEach((line, i) => {
        const hasValidWall = line.wall_ms !== null && line.wall_ms >= MIN_VALID_EPOCH_MS;
        if (clearedAtMs && hasValidWall && line.wall_ms! < clearedAtMs) return;
        out.push({
          key: `log-${i}-${line.boot_ms}`,
          time: hasValidWall ? clock(line.wall_ms!) : fmtBootMs(line.boot_ms),
          level: levelOf(line.text),
          text: line.text,
          ts: line.wall_ms ?? undefined,
        });
      });
    }
    if (!clearedAtMs && rootLogEntries.length > 0) {
      rootLogEntries.forEach((entry, i) => {
        const lvl = entry.level === "ERROR" ? "err" : entry.level === "WARN" ? "warn" : "info";
        out.push({
          key: `root-${i}-${entry.source}`,
          time: entry.source,
          unit: entry.unit,
          level: lvl,
          text: entry.text,
        });
      });
    }
    if (rawLogs.length === 0) {
      if (boardHealth && boardHealth.status !== "unknown" && boardHealth.total_count > 0 && !clearedAtMs) {
        out.push({
          key: "health-summary",
          time: "live",
          level:
            boardHealth.status === "ok" ? "ok" : boardHealth.status === "faulted" ? "err" : boardHealth.status === "held" ? "info" : "warn",
          text:
            boardHealth.status === "ok"
              ? `Board health nominal (${boardHealth.ok_count}/${boardHealth.total_count} devices ok)`
              : boardHealth.status === "held"
                ? `Held: ${heldWords(boardHealth)}`
                : `Board health ${boardHealth.status}: ${boardHealth.issues.map((i) => `${i.device}${i.reason ? ` (${i.reason})` : ""}`).join(", ")}`,
        });
      }
      boardActivity.forEach((act, idx) => {
        if (act.kind === "action" || act.kind === "action-failed") return;
        if (clearedAtMs && act.at_ms < clearedAtMs) return;
        out.push({
          key: `act-${idx}-${act.at_ms}-${act.message}`,
          time: eventTime(act.at_ms, app.now),
          level: act.level,
          text: act.message,
          ts: act.at_ms,
        });
      });
      if (!clearedAtMs) {
        for (const b of boots.slice(0, 4)) {
          out.push({
            key: `boot-${b.n}`,
            time: b.time,
            unit: undefined,
            level: b.outcome === "fell-back" ? "warn" : "info",
            text: `Boot #${b.n}: ${b.slot} (${b.outcome}${b.reset ? `, reset: ${b.reset}` : ""})`,
          });
        }
      }
    }
    return out;
  });

  /** Overview's Live Board Log: what was asked of the board, then its journal from the newest line back. */
  const overviewLogRows = $derived(
    journalOffered
      ? [...liveLogRows.filter((row) => row.isResult), ...liveLogRows.filter((row) => !row.isResult && !row.cut).reverse()]
      : liveLogRows,
  );

  const shownLogs = $derived.by(() => {
    const base = logsPaused && frozenLogs ? frozenLogs : liveLogRows;
    const q = logSearch.trim().toLowerCase();
    return base.filter((row) => {
      if (row.cut) return true;
      if (logFilter === "warn" && row.level !== "warn" && row.level !== "err") return false;
      if (logFilter === "err" && row.level !== "err") return false;
      if (logUnit !== "all" && journalOffered) {
        if (row.unit !== logUnit) return false;
      } else if (logUnit !== "all") {
        const lo = row.text.toLowerCase();
        const u = (row.unit ?? "").toLowerCase();
        const matchUnit =
          u === logUnit ||
          lo.includes(logUnit) ||
          (logUnit === "styx-service" && lo.includes("styx")) ||
          (logUnit === "daedalusd" && (lo.includes("daedalus") || lo.includes("eidos"))) ||
          (logUnit === "orion-comm" && lo.includes("orion")) ||
          (logUnit === "helios-api" && lo.includes("helios")) ||
          (logUnit === "kernel" &&
            (lo.includes("kernel") ||
              lo.includes("dmesg") ||
              lo.includes("linux") ||
              lo.includes("rkisp") ||
              lo.includes("v4l2") ||
              lo.includes("mmcblk") ||
              lo.includes("ext4") ||
              lo.includes("thermal") ||
              /^\[\s*\d+\.\d+\]/.test(row.text.trim())));
        if (!matchUnit) return false;
      }
      if (q && !row.text.toLowerCase().includes(q) && !(row.unit ?? "").toLowerCase().includes(q)) return false;
      return true;
    });
  });

  function togglePauseLogs() {
    if (!logsPaused) {
      frozenLogs = [...liveLogRows];
      logsPaused = true;
    } else {
      frozenLogs = null;
      logsPaused = false;
    }
  }

  function clearLogs() {
    clearedAtMs = Date.now();
    if (journalOffered) journalPages = [];
    if (logsPaused) frozenLogs = [];
  }

  function downloadBoardLogs() {
    const content = shownLogs.map((l) => `${l.time} [${l.level}] ${l.text}`).join("\n") + "\n";
    const blob = new Blob([content], { type: "text/plain" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${(device ? nameOf(device) : id).replace(/[^a-z0-9-_]+/gi, "_")}-logs.log`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  // ----- Full-Featured File Explorer (Upload, Download, Mkdir, Rename, Delete, Edit, Backup)
  type FileRoot = { name: string; writable: boolean };
  type RawFileEntry = { name: string; kind: string; size: number; mtime: number | null; too_long?: boolean };
  type FileEntry = { name: string; path: string; kind: "dir" | "file"; size: number; mtime: number | null };
  let filesOffered = $state<boolean | null>(null);
  let fileRoots = $state<FileRoot[]>([]);
  let activeRoot = $state("");
  let activeDir = $state("");
  let fileEntries = $state<FileEntry[]>([]);
  let selectedFile = $state<FileEntry | null>(null);
  /** `error`: why no text is shown (the board's own words); binary only when the board says the file is binary. */
  let filePreview = $state<{ text: string; truncated: boolean; binary: boolean; error?: string } | null>(null);
  let editMode = $state(false);
  let editText = $state("");
  let filesMsg = $state<{ tone: "ok" | "err" | "info" | "warn"; text: string } | null>(null);
  let filesLoading = $state(false);
  let inlineEdit = $state<null | { kind: "new_file" | "new_folder" | "rename"; targetPath?: string; value: string }>(null);
  let confirmDeletePath = $state<string | null>(null);
  let inlineBusy = $state(false);
  let pathInput = $state("");
  let atVirtualRoot = $state(false);
  const activeRootWritable = $derived(fileRoots.find((r) => r.name === activeRoot)?.writable ?? false);
  const pathCrumbs = $derived(activeDir ? activeDir.split("/").filter(Boolean) : []);

  function focusSelect(node: HTMLInputElement) {
    queueMicrotask(() => {
      node.focus();
      const val = node.value;
      const dot = val.lastIndexOf(".");
      if (dot > 0) {
        node.setSelectionRange(0, dot);
      } else {
        node.select();
      }
    });
  }

  $effect(() => {
    pathInput = activeRoot ? `/${activeRoot}${activeDir ? `/${activeDir}` : ""}` : "/";
  });

  function openVirtualRoot() {
    atVirtualRoot = true;
    activeRoot = "";
    activeDir = "";
    selectedFile = null;
    filePreview = null;
    inlineEdit = null;
    confirmDeletePath = null;
    filesMsg = null;
    fileEntries = fileRoots.map((r) => ({
      name: r.name,
      path: r.name,
      kind: "dir" as const,
      size: 0,
      mtime: null,
    }));
    pathInput = "/";
  }

  async function navigatePathInput() {
    const raw = pathInput.trim();
    const cleaned = raw.replace(/^\/+|\/+$/g, "");
    selectedFile = null;
    filePreview = null;
    inlineEdit = null;
    confirmDeletePath = null;
    filesMsg = null;
    if (!cleaned) {
      openVirtualRoot();
      return;
    }
    const [first, ...rest] = cleaned.split("/");
    const matchedRoot = fileRoots.find((r) => r.name.toLowerCase() === first?.toLowerCase());
    if (matchedRoot) {
      await loadDir(matchedRoot.name, rest.join("/"));
      return;
    }
    if (activeRoot) {
      // Try navigating relative to the active root first; if it fails, tell the user which Orion roots exist.
      try {
        filesLoading = true;
        const res = await call<{ entries: RawFileEntry[] }>("board.files.list", {
          id,
          root: activeRoot,
          path: cleaned,
        });
        fileEntries = (res.entries ?? []).map((e) => ({
          name: e.name,
          path: joinFilePath(cleaned, e.name),
          kind: e.kind === "dir" ? "dir" : "file",
          size: e.size,
          mtime: e.mtime,
        }));
        activeDir = cleaned;
      } catch (e) {
        const rootsList = fileRoots.map((r) => `/${r.name}`).join(", ");
        const why = friendlyFileError(e instanceof Error ? e.message : String(e), raw);
        filesMsg = {
          tone: "warn",
          text: `${why} Exposed Orion file roots on this board: ${rootsList || "none"}. Use Terminal for full filesystem paths.`,
        };
      } finally {
        filesLoading = false;
      }
    }
  }

  function joinFilePath(dir: string, name: string): string {
    return dir ? `${dir}/${name}` : name;
  }

  function friendlyFileError(raw: string, path = ""): string {
    const lo = raw.toLowerCase();
    if (lo.includes("permission") && (path.endsWith(".journal") || path.endsWith(".journal~") || activeRoot === "logs")) {
      return "This systemd binary journal is owned by root on the board and cannot be opened as plain text. Use the Board Logs tab to read service logs.";
    }
    if (lo.includes("exceeding the")) {
      return `${raw} — use Download to inspect large or binary files locally.`;
    }
    return raw;
  }

  async function loadRoots() {
    if (!online) return;
    filesLoading = true;
    filesMsg = null;
    try {
      const res = await call<{ offered: boolean; roots: FileRoot[] }>("board.files.roots", { id });
      filesOffered = res.offered;
      fileRoots = res.roots;
      if (atVirtualRoot) {
        openVirtualRoot();
        return;
      }
      const firstRoot = res.roots[0];
      if (firstRoot && !res.roots.some((r) => r.name === activeRoot)) {
        activeRoot = firstRoot.name;
        activeDir = "";
        selectedFile = null;
        filePreview = null;
      }
      if (activeRoot) await loadDir(activeRoot, activeDir);
    } catch (e) {
      filesMsg = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      filesLoading = false;
    }
  }

  async function loadDir(root: string, path: string) {
    atVirtualRoot = false;
    filesLoading = true;
    filesMsg = null;
    try {
      const res = await call<{ entries: RawFileEntry[] }>("board.files.list", { id, root, path });
      fileEntries = (res.entries ?? []).map((e) => ({
        name: e.name,
        path: joinFilePath(path, e.name),
        kind: e.kind === "dir" ? "dir" : "file",
        size: e.size,
        mtime: e.mtime,
      }));
      activeRoot = root;
      activeDir = path;
    } catch (e) {
      fileEntries = [];
      filesMsg = { tone: "err", text: friendlyFileError(e instanceof Error ? e.message : String(e), path) };
    } finally {
      filesLoading = false;
    }
  }

  async function inspectFile(entry: FileEntry) {
    if (entry.kind === "dir") {
      selectedFile = null;
      filePreview = null;
      editMode = false;
      inlineEdit = null;
      confirmDeletePath = null;
      if (!activeRoot) {
        await loadDir(entry.name, "");
        return;
      }
      await loadDir(activeRoot, entry.path);
      return;
    }
    selectedFile = entry;
    editMode = false;
    inlineEdit = null;
    confirmDeletePath = null;
    filesMsg = null;
    // Skip inline read for files above the 256 KiB preview cap (avoids noisy CALL_FAILED logs).
    const MAX_PREVIEW_BYTES = 256 * 1024;
    if (entry.size > MAX_PREVIEW_BYTES) {
      filePreview = { text: "", truncated: true, binary: false, error: `${size(entry.size)} — over the 256 KiB inline preview limit.` };
      filesMsg = {
        tone: "info",
        text: `${entry.name} is ${size(entry.size)} (over the 256 KiB inline preview limit) — click Download to inspect it locally.`,
      };
      return;
    }
    try {
      const res = await call<{ text?: string; binary?: boolean; truncated?: boolean }>("board.files.read", {
        id,
        root: activeRoot,
        path: entry.path,
      });
      filePreview = {
        text: res.text ?? "",
        truncated: Boolean(res.truncated),
        binary: Boolean(res.binary),
      };
      editText = res.text ?? "";
    } catch (e) {
      const text = friendlyFileError(e instanceof Error ? e.message : String(e), entry.path);
      filePreview = { text: "", truncated: false, binary: false, error: text };
      filesMsg = { tone: "warn", text };
    }
  }

  async function saveFile() {
    if (!selectedFile) return;
    try {
      await call("board.files.write", { id, root: activeRoot, path: selectedFile.path, text: editText });
      filePreview = { text: editText, truncated: false, binary: false };
      editMode = false;
      filesMsg = { tone: "ok", text: `Saved ${selectedFile.name}.` };
    } catch (e) {
      filesMsg = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  async function uploadFile() {
    if (!activeRoot || !activeRootWritable) return;
    try {
      const res = await call<{ name?: string; bytes?: number } | null>("board.files.upload", {
        id,
        root: activeRoot,
        dir: activeDir,
      });
      if (res) {
        filesMsg = {
          tone: "ok",
          text: `Uploaded ${res.name ?? "file"}${res.bytes != null ? ` (${size(res.bytes)})` : ""}.`,
        };
        await loadDir(activeRoot, activeDir);
      }
    } catch (e) {
      filesMsg = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  function startNewFile() {
    if (!activeRoot || !activeRootWritable) return;
    confirmDeletePath = null;
    inlineEdit = { kind: "new_file", value: "" };
  }

  function startNewFolder() {
    if (!activeRoot || !activeRootWritable) return;
    confirmDeletePath = null;
    inlineEdit = { kind: "new_folder", value: "" };
  }

  function startRename(entry: FileEntry) {
    if (!activeRoot || !activeRootWritable) return;
    confirmDeletePath = null;
    selectedFile = entry;
    inlineEdit = { kind: "rename", targetPath: entry.path, value: entry.name };
  }

  async function commitInlineEdit() {
    if (!inlineEdit || inlineBusy || !activeRoot) return;
    const { kind, targetPath, value } = inlineEdit;
    const trimmed = value.trim();
    if (!trimmed) {
      inlineEdit = null;
      return;
    }
    inlineBusy = true;
    try {
      if (kind === "new_file") {
        const nextPath = joinFilePath(activeDir, trimmed);
        await call("board.files.write", { id, root: activeRoot, path: nextPath, text: "" });
        inlineEdit = null;
        await loadDir(activeRoot, activeDir);
        const created = fileEntries.find((e) => e.path === nextPath) ?? {
          name: trimmed,
          path: nextPath,
          kind: "file" as const,
          size: 0,
          mtime: null,
        };
        selectedFile = created;
        filePreview = { text: "", truncated: false, binary: false };
        editText = "";
        editMode = true;
        filesMsg = { tone: "ok", text: `Created ${trimmed}.` };
      } else if (kind === "new_folder") {
        await call("board.files.mkdir", { id, root: activeRoot, path: joinFilePath(activeDir, trimmed) });
        inlineEdit = null;
        await loadDir(activeRoot, activeDir);
        filesMsg = { tone: "ok", text: `Created folder ${trimmed}.` };
      } else if (kind === "rename" && targetPath) {
        const oldName = targetPath.includes("/") ? targetPath.slice(targetPath.lastIndexOf("/") + 1) : targetPath;
        if (trimmed === oldName) {
          inlineEdit = null;
          return;
        }
        const parent = targetPath.includes("/") ? targetPath.slice(0, targetPath.lastIndexOf("/")) : "";
        const nextPath = joinFilePath(parent, trimmed);
        await call("board.files.rename", { id, root: activeRoot, from: targetPath, to: nextPath, replace: false });
        inlineEdit = null;
        await loadDir(activeRoot, activeDir);
        const updated = fileEntries.find((e) => e.path === nextPath) ?? null;
        if (selectedFile?.path === targetPath) {
          selectedFile = updated;
        }
        filesMsg = { tone: "ok", text: `Renamed to ${trimmed}.` };
      }
    } catch (e) {
      filesMsg = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      inlineBusy = false;
    }
  }

  async function confirmDeleteEntry(entry: FileEntry) {
    if (!activeRoot || inlineBusy) return;
    inlineBusy = true;
    try {
      await call("board.files.remove", { id, root: activeRoot, path: entry.path });
      confirmDeletePath = null;
      if (selectedFile?.path === entry.path) {
        selectedFile = null;
        filePreview = null;
        editMode = false;
      }
      await loadDir(activeRoot, activeDir);
      filesMsg = { tone: "ok", text: `Deleted ${entry.name}.` };
    } catch (e) {
      filesMsg = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      inlineBusy = false;
    }
  }

  let downloadingZip = $state(false);
  let fileCtxMenu = $state<{ x: number; y: number; entry: FileEntry | null } | null>(null);

  function openFileContextMenu(e: MouseEvent, entry: FileEntry | null) {
    e.preventDefault();
    e.stopPropagation();
    const menuW = 216;
    const menuH = 228;
    const vw = typeof window !== "undefined" ? window.innerWidth : 1280;
    const vh = typeof window !== "undefined" ? window.innerHeight : 800;
    fileCtxMenu = {
      x: Math.max(8, Math.min(e.clientX, vw - menuW - 8)),
      y: Math.max(8, Math.min(e.clientY, vh - menuH - 8)),
      entry,
    };
  }

  $effect(() => {
    if (!fileCtxMenu || typeof window === "undefined") return;
    const close = () => (fileCtxMenu = null);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") fileCtxMenu = null;
    };
    window.addEventListener("pointerdown", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("keydown", onKey);
    };
  });

  async function downloadFile(targetEntry?: FileEntry | null) {
    const target = targetEntry ?? selectedFile;
    if (!target || target.kind === "dir") return;
    try {
      const res = await call<{ path?: string; display_path?: string }>("board.files.download", {
        id,
        root: activeRoot,
        path: target.path,
      });
      const shown = res?.display_path ?? res?.path;
      filesMsg = { tone: "ok", text: shown ? `Downloaded to ${shown}` : `Downloaded ${target.name}` };
    } catch (e) {
      filesMsg = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  async function downloadFolderZip(targetEntry?: FileEntry | null) {
    if (!activeRoot || downloadingZip) return;
    downloadingZip = true;
    const folderPath = targetEntry?.kind === "dir" ? targetEntry.path : activeDir;
    filesMsg = { tone: "info", text: `Packaging /${activeRoot}${folderPath ? `/${folderPath}` : ""} into ZIP…` };
    try {
      const res = await call<{ path: string; display_path?: string; files: number; bytes: number }>(
        "board.files.download_zip",
        { id, root: activeRoot, path: folderPath },
      );
      filesMsg = {
        tone: "ok",
        text: `Downloaded folder ZIP (${res.files} files${res.bytes != null ? `, ${size(res.bytes)}` : ""}) to ${res.display_path ?? res.path}`,
      };
    } catch (e) {
      filesMsg = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      downloadingZip = false;
    }
  }

  async function backupFiles() {
    try {
      const res = await call<{ path?: string }>("board.files.backup", { id });
      filesMsg = { tone: "ok", text: res?.path ? `Backup saved to ${res.path}` : "Backup completed." };
    } catch (e) {
      filesMsg = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  $effect(() => {
    if (workspace === "files" && online && untrack(() => filesOffered) === null) {
      untrack(() => void loadRoots());
    }
  });
</script>

{#snippet loadingTile()}
  <div class="tile">
    <div class="ph-skel" style="width:45%;margin:3px 0"></div>
    <div class="ph-skel" style="width:65%;height:18px;margin:4px 0"></div>
    <div class="ph-skel" style="width:80%"></div>
  </div>
{/snippet}

{#if !app.ready}
  <Page title="Board" crumb="" grid="grid-template-rows:134px minmax(0,1fr); grid-template-columns:minmax(0,1fr);">
    <section class="panel">
      <div class="ph"><h2>Vitals</h2></div>
      <div class="pb flush tiles">{#each { length: 4 } as _, i (i)}{@render loadingTile()}{/each}</div>
    </section>
    <section class="panel"><div class="ph"><h2>Board Console</h2></div><div class="pb"><Skel rows={5} row="" style="height:22px" /></div></section>
  </Page>
{:else if !device}
  <Page title="Board" crumb="" grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);">
    <section class="panel">
      <div class="pb" style="display:flex;min-height:0;padding:0">
        <div class="empty-box"><div>Atlas has no record of this board.</div></div>
      </div>
    </section>
  </Page>
{:else}
  <Page
    title={nameOf(device)}
    crumb=""
    hideHeader={true}
    grid={boardPageGrid}
  >
    <!-- Single Compact 38 px Workbench Bar: Identity on left + 5 Clean Single-Tier Tabs on right.
         In on-board :5800 standalone web mode, Sidebar's solo-card already holds device name + OS version + nav,
         so only show status chips here when active (zero header duplication). -->
    {#if showWorkbenchBar}
    <div class="wb-bar" data-workspace-bar>
      <div class="wb-id">
        {#if rebootPhase === "rebooting"}
          <span class="chip warn" data-reboot-state="rebooting"><span class="dot spin"></span>Rebooting…</span>
        {:else if rebootPhase === "offline"}
          <span class="chip warn" data-reboot-state="offline"><span class="dot warn pulse"></span>Offline · booting…</span>
        {:else if rebootPhase === "reconnecting"}
          <span class="chip info" data-reboot-state="reconnecting"><span class="dot spin"></span>Reconnecting…</span>
        {:else if rebootPhase === "online"}
          <span class="chip ok" data-reboot-state="online"><span class="dot ok"></span>Back online</span>
        {:else if showNavStack && word}
          <span
            class="dot {word.dot} {word.tone === 'ok' ? 'pulse' : ''}"
            title={word.word}
            data-board-status-dot={word.tone}
          ></span>
        {/if}
        {#if showNavStack}
          <h1 class="wb-name ell" data-board-heading>{nameOf(device)}</h1>
          {#if !online && rebootPhase === "idle"}
            <span class="chip off">Offline</span>
          {/if}
          {#if singleVersion}
            <span class="chip neu mono wb-ver" title={singleVersion}>{singleVersion}</span>
          {/if}
        {:else if !online && rebootPhase === "idle"}
          <span class="chip off">Offline</span>
        {/if}
        {#if locating}
          <span class="chip acc" data-locate-active><span class="dot acc pulse"></span>Locating…</span>
        {/if}
        {#if softwareRestart}
          <span
            class="chip {softwareRestart.tone} ell"
            style="max-width:220px"
            data-software-restart-said={softwareRestart.tone}
            title={softwareRestart.text}
          >
            <span class="dot {softwareRestart.tone}"></span>{softwareRestart.text}
          </span>
        {/if}
        {#if board?.busy}
          <span class="chip warn" data-board-busy><span class="dot warn"></span>Busy · {board.busy.for_s}s</span>
          <button type="button" class="btn sm" data-busy-stop onclick={() => call("board.busy.stop", { id }).catch(() => {})}>Stop</button>
        {/if}
      </div>

      {#if showNavStack}
        <span class="wb-sep" aria-hidden="true"></span>
        <nav class="ws-tabs" aria-label="Device workspaces">
          {#each primaryTabs as tab (tab.id)}
            {#if tab.id === "pipelines" && pipelinePlacedAddons.length > 0}
              <button
                type="button"
                bind:this={pipelinesBtnEl}
                class="ws-tab"
                class:on={workspace === "pipelines" || activePipelineAddon !== null}
                class:open={pipelinesMenuOpen}
                data-ws="pipelines"
                aria-haspopup="menu"
                aria-expanded={pipelinesMenuOpen}
                onclick={togglePipelinesMenu}
              >
                <Icon name={tab.icon} />
                <span class="ell">{activePipelineAddon ? (activePipelineAddon.title || activePipelineAddon.name) : tab.label}</span>
                <span class="ws-caret" aria-hidden="true">▾</span>
              </button>
            {:else}
              <button
                type="button"
                class="ws-tab"
                class:on={workspace === tab.id}
                data-ws={tab.id}
                onclick={() => {
                  if (tab.id === "pipelines") pipelinesInitialMode = "simple";
                  selectWorkspace(tab.id);
                }}
              >
                <Icon name={tab.icon} />
                <span>{tab.label}</span>
              </button>
            {/if}
          {/each}

          {#each topPlacedAddons as a (a.name)}
            {@const wsId = `addon:${a.name}` as Workspace}
            <button
              type="button"
              class="ws-tab ws-addon-tab"
              class:on={workspace === wsId}
              data-ws={wsId}
              data-top-addon={a.name}
              onclick={() => selectWorkspace(wsId)}
            >
              <AddonIcon boardId={id} addon={a} size={15} />
              <span>{a.title || a.name}</span>
            </button>
          {/each}

          {#if systemTabs.length > 0 || systemPlacedAddons.length > 0}
            <button
              type="button"
              bind:this={systemBtnEl}
              class="ws-tab ws-sys-btn"
              class:on={activeSystemTab !== null}
              class:open={systemMenuOpen}
              data-ws="system"
              aria-haspopup="menu"
              aria-expanded={systemMenuOpen}
              onclick={toggleSystemMenu}
            >
              <Icon name={activeSystemTab?.icon ?? "activity"} />
              <span class="ell">{activeSystemTab ? `System · ${activeSystemTab.label}` : "System"}</span>
              <span class="ws-caret" aria-hidden="true">▾</span>
            </button>
          {/if}
        </nav>

        {#if pipelinesMenuOpen && pipelinePlacedAddons.length > 0}
          <div
            class="ws-sys-menu"
            role="menu"
            aria-label="Cameras, Pipelines, and vision add-ons"
            data-pipelines-menu
            style="top:{pipelinesMenuPos.top}px;left:{pipelinesMenuPos.left}px"
          >
            <div class="ws-sys-hdr mono">Vision</div>
            <button
              type="button"
              role="menuitem"
              class="ws-sys-item"
              class:on={workspace === "pipelines"}
              data-ws-menu-item="pipelines"
              onclick={() => {
                pipelinesInitialMode = "simple";
                selectWorkspace("pipelines");
              }}
            >
              <Icon name="bolt" />
              <span>Cameras &amp; Pipelines</span>
              {#if workspace === "pipelines"}<span class="ws-sys-check" aria-hidden="true">●</span>{/if}
            </button>
            <div class="ws-sys-sep" role="separator"></div>
            <div class="ws-sys-hdr mono">Add-ons</div>
            {#each pipelinePlacedAddons as a (a.name)}
              {@const wsId = `addon:${a.name}` as Workspace}
              <button
                type="button"
                role="menuitem"
                class="ws-sys-item"
                class:on={workspace === wsId}
                data-ws={wsId}
                onclick={() => selectWorkspace(wsId)}
              >
                <AddonIcon boardId={id} addon={a} size={15} />
                <span>{a.title || a.name}</span>
                {#if workspace === wsId}<span class="ws-sys-check" aria-hidden="true">●</span>{/if}
              </button>
            {/each}
          </div>
        {/if}

        {#if systemMenuOpen && (systemTabs.length > 0 || systemPlacedAddons.length > 0)}
          <div
            class="ws-sys-menu"
            role="menu"
            aria-label="System utilities"
            data-system-menu
            style="top:{systemMenuPos.top}px;left:{systemMenuPos.left}px"
          >
            <div class="ws-sys-hdr mono">System</div>
            {#each systemTabs as sub (sub.id)}
              <button
                type="button"
                role="menuitem"
                class="ws-sys-item"
                class:on={workspace === sub.id}
                data-ws={sub.id}
                onclick={() => selectWorkspace(sub.id)}
              >
                <Icon name={sub.icon} />
                <span>{sub.label}</span>
                {#if workspace === sub.id}<span class="ws-sys-check" aria-hidden="true">●</span>{/if}
              </button>
            {/each}
            {#if systemPlacedAddons.length > 0}
              <div class="ws-sys-sep" role="separator"></div>
              <div class="ws-sys-hdr mono">Add-ons</div>
              {#each systemPlacedAddons as a (a.name)}
                {@const wsId = `addon:${a.name}` as Workspace}
                <button
                  type="button"
                  role="menuitem"
                  class="ws-sys-item"
                  class:on={workspace === wsId}
                  data-ws={wsId}
                  onclick={() => selectWorkspace(wsId)}
                >
                  <AddonIcon boardId={id} addon={a} size={15} />
                  <span>{a.title || a.name}</span>
                  {#if workspace === wsId}<span class="ws-sys-check" aria-hidden="true">●</span>{/if}
                </button>
              {/each}
            {/if}

            <div class="ws-sys-sep" role="separator"></div>
            <div class="ws-sys-hdr mono">Maintenance</div>
            <button
              type="button"
              role="menuitem"
              class="ws-sys-item"
              data-sys-action="locate"
              disabled={!canLocate || !!busy}
              onclick={() => {
                systemMenuOpen = false;
                void triggerLocate();
              }}
            >
              <Icon name="locate" />
              <span>{locating ? "Locating…" : "Locate"}</span>
            </button>
            {#if !IS_WEB_MODE && online && webUiUrl}
              <button
                type="button"
                role="menuitem"
                class="ws-sys-item"
                data-sys-action="web-ui"
                onclick={() => {
                  systemMenuOpen = false;
                  void openWebUi();
                }}
              >
                <Icon name="external" />
                <span>Web UI</span>
              </button>
            {/if}
            {#if captureOffered}
              <CaptureDiagnostics boardId={id} menu disabled={!!busy} onstart={() => (systemMenuOpen = false)} />
            {/if}
            {#if softwareRestartOffered}
              <button
                type="button"
                role="menuitem"
                class="ws-sys-item"
                data-sys-action="restart-software"
                disabled={!!busy}
                onclick={() => {
                  systemMenuOpen = false;
                  void restartSoftware();
                }}
              >
                <Icon name="retry" />
                <span>{busy === "software-restart" ? "Restarting…" : "Restart Software"}</span>
              </button>
            {/if}
            {#if !hostedDevice}
              <button
                type="button"
                role="menuitem"
                class="ws-sys-item"
                data-sys-action="reboot"
                disabled={!reboot || !!busy}
                onclick={() => {
                  systemMenuOpen = false;
                  void triggerReboot();
                }}
              >
                <Icon name="power" />
                <span>{rebootPhase === "rebooting" ? "Rebooting…" : "Reboot"}</span>
              </button>
            {/if}
            {#if !IS_WEB_MODE}
              <button
                type="button"
                role="menuitem"
                class="ws-sys-item ws-sys-pri"
                data-sys-action="update"
                onclick={() => {
                  systemMenuOpen = false;
                  go("flash", id);
                }}
              >
                <Icon name="bolt" />
                <span>Flash &amp; Update</span>
              </button>
            {/if}
          </div>
        {/if}
      {:else}
        <span class="grow"></span>
        <span class="chip neu">{activeWorkspaceLabel}</span>
        {#each reach as r, idx (`${idx}-${r}`)}<span class="chip neu" class:hide-narrow={idx > 0}>{r}</span>{/each}
      {/if}
    </div>
    {/if}

    {#if showOtaBanner}
      {@const bannerTone =
        otaFlowPhase === "failed" || install?.stage === "failed"
          ? "err"
          : otaFlowPhase === "confirmed"
            ? "ok"
            : otaFlowPhase === "verifying" || activeTrialSlot
              ? "info"
              : "acc"}
      <div class="ota-banner {bannerTone}" data-ota-banner={otaFlowPhase} role="status">
        <div class="ota-banner-main">
          <div class="ota-banner-row">
            {#if otaFlowPhase === "confirmed"}
              <span class="dot ok"></span>
              <b data-ota-confirmed>Updated to {otaTargetVersion || runningSlot?.version || "new OS"}</b>
            {:else if otaFlowPhase === "failed" || install?.stage === "failed"}
              <span class="dot err"></span>
              <b>OS Update failed</b>
            {:else if otaFlowPhase === "verifying" || activeTrialSlot}
              <span class="dot spin"></span>
              <b data-trial-status>{trialVerifyingLabel}</b>
            {:else if otaFlowPhase === "reconnecting"}
              <span class="dot spin"></span>
              <b>Reconnecting to {nameOf(device)}…</b>
            {:else if otaFlowPhase === "offline"}
              <span class="dot spin"></span>
              <b>Rebooting into {otaTargetVersion || otaTargetSlot || "new OS"} (board offline)…</b>
            {:else if otaFlowPhase === "booting"}
              <span class="dot spin"></span>
              <b>Starting new OS ({otaTargetVersion || otaTargetSlot})…</b>
            {:else}
              <span class="dot spin"></span>
              <b>{install?.title ? `Installing ${install.title}` : "Installing OS Update"}</b>
            {/if}
            <span class="sp"></span>
            {#if !otaModalOpen && !IS_WEB_MODE && (installing || otaFlowPhase === "uploading" || otaFlowPhase === "booting" || otaFlowPhase === "offline" || otaFlowPhase === "reconnecting")}
              <button type="button" class="btn sm quiet" onclick={() => (otaModalOpen = true)}>Details</button>
            {/if}
            {#if otaFlowPhase === "failed" && otaTargetSlot && online}
              <button
                type="button"
                class="btn sm pri"
                onclick={() => void triggerAutoBootIntoSlot(otaTargetSlot, otaTargetVersion)}
              >
                Retry boot
              </button>
            {/if}
            {#if otaFlowPhase === "confirmed" || otaFlowPhase === "failed"}
              <button
                type="button"
                class="btn sm quiet"
                onclick={() => {
                  otaFlowPhase = "idle";
                  otaFlowError = "";
                  setBoardUpdateActivity(id, null);
                  if (install?.final) void run("dismiss", "board.slots.install.dismiss", {});
                }}
              >
                Dismiss
              </button>
            {/if}
          </div>
          {#if installing && install}
            <div class="ota-banner-sub">
              <div class="bar"><i style="width:{install.percent ?? 0}%"></i></div>
              <span class="mono faint" style="font-size:11px">{installLine()}</span>
            </div>
          {:else if otaFlowPhase === "verifying" || activeTrialSlot}
            {#if trialPendingReason}
              <div class="ota-banner-sub faint" data-trial-reason>Health check pending: {trialPendingReason}</div>
            {/if}
            {#if activeTrialSlot}
              <details class="trial-adv" data-trial-advanced>
                <summary>Advanced / Recovery</summary>
                <div class="trial-adv-acts">
                  <button
                    type="button"
                    disabled={!!busy}
                    class="btn sm"
                    data-trial-confirm-now
                    onclick={() => run("confirm", "board.slots.confirm", { slot: activeTrialSlot.id })}
                  >
                    Confirm now
                  </button>
                  <button
                    type="button"
                    disabled={!!busy}
                    class="btn sm danger"
                    data-trial-rollback
                    onclick={() => run("rollback", "board.slots.rollback", { slot: activeTrialSlot.id })}
                  >
                    Roll back
                  </button>
                </div>
              </details>
            {/if}
          {:else if otaFlowError}
            <div class="ota-banner-sub err">{otaFlowError}</div>
          {/if}
        </div>
      </div>
    {/if}

    <!-- Keep-Alive Heavy 3D Workspaces (Overview IMU, Results, Calibration) — instant < 5 ms tab switch -->
    {#key id}
      {#if visitedOverview}
        <div class="ws-pane ws-overview" class:ws-hidden={workspace !== "overview"} data-keepalive="overview">
          <!-- Overview: Compact Vitals + Quick Actions + Metadata + Active Pipelines Summary -->
          <section class="panel" data-panel="readings">
            <div class="ph vitals-ph">
              <h2>Vitals</h2>
              {#if !online}<span class="kicker">offline · waiting for reconnection</span>
              {:else if stale}<span class="kicker ell" data-stale>{stale.reason}</span>
              {:else if tiles.length > 0}<span class="kicker">live · last 60 s</span>{/if}
              {#if stale && online}
                <span class="chip warn" data-stale-chip><span class="dot warn"></span>Stale</span>
              {/if}
              <span class="grow"></span>
              <div class="ov-actions" data-board-actions>
                <button
                  type="button"
                  class="btn sm"
                  class:dis={!canLocate}
                  disabled={!canLocate || !!busy}
                  onclick={triggerLocate}
                >
                  <Icon name="locate" />{locating ? "Locating…" : "Locate"}
                </button>
                {#if !IS_WEB_MODE && online && webUiUrl}
                  <button
                    type="button"
                    class="btn sm"
                    data-open-web-ui
                    data-board-app-url={webUiUrl}
                    title="Open on-board Web UI"
                    onclick={openWebUi}
                  >
                    <Icon name="external" />Web UI
                  </button>
                {/if}
                {#if captureOffered}
                  <CaptureDiagnostics boardId={id} disabled={!!busy} />
                {/if}
                {#if softwareRestartOffered}
                  <button
                    type="button"
                    class="btn sm"
                    data-software-restart
                    disabled={!!busy}
                    onclick={restartSoftware}
                  >
                    <Icon name="retry" />{busy === "software-restart" ? "Restarting…" : "Restart Software"}
                  </button>
                {/if}
                {#if !hostedDevice}
                  <button
                    type="button"
                    class="btn sm"
                    class:dis={!reboot}
                    disabled={!reboot || !!busy}
                    onclick={triggerReboot}
                  >
                    <Icon name="power" />{rebootPhase === "rebooting" ? "Rebooting…" : "Reboot"}
                  </button>
                {/if}
                <!-- A served microcontroller's Update is its Espressif row on the Flash page; Linux boards update in-place. -->
                {#if !IS_WEB_MODE}
                  <button type="button" class="btn sm pri" data-open-update onclick={openOtaModal}>
                    <Icon name="bolt" />Update
                  </button>
                {/if}
              </div>
            </div>

            <CaptureOutcome boardId={id} />

            {#if tiles.length > 0 && online}
              <div class="pb flush tiles">
                {#each tiles as tile, i (tile.key)}
                  <div class="tile" data-reading={tile.name}>
                    <div class="lbl">{tile.label}</div>
                    <div class="val" style={tile.over ? "color:var(--err-fg)" : ""}>{tile.valueText} <small>{tile.unitText}</small></div>
                    <div class="foot">{tile.footText}</div>
                    <Spark
                      values={tile.history}
                      series={stale ? "offline" : i + 1}
                      minSpan={tile.minSpan ?? null}
                      minFloor={tile.minFloor ?? null}
                      maxCeil={tile.maxCeil ?? null}
                      windowSize={60}
                    />
                  </div>
                {/each}
              </div>
            {:else if online && reading}
              <div class="pb flush tiles" data-tiles="loading">
                {#each { length: 4 } as _, i (i)}{@render loadingTile()}{/each}
              </div>
            {:else}
              <div class="pb flush" style="padding:10px 12px" data-tiles={online ? "none" : "offline"}>
                <div class="faint">{unread || "This board reports no vitals readings yet."}</div>
              </div>
            {/if}

            <div class="board-meta" data-board-info>
              {#if online && !stale && boardHealth && boardHealth.status !== "unknown" && boardHealth.total_count > 0}
                {@const tone = boardHealth.status === "ok" ? "ok" : boardHealth.status === "held" ? "info" : boardHealth.status === "degraded" ? "warn" : boardHealth.status === "faulted" ? "err" : "neu"}
                <span class="chip {tone}" data-board-health={boardHealth.status}>
                  <span class="dot {tone}"></span>
                  {boardHealth.status === "ok"
                    ? `Health OK (${boardHealth.ok_count}/${boardHealth.total_count})`
                    : boardHealth.status === "held"
                      ? `Held: ${heldWords(boardHealth)}`
                      : `${boardHealth.status}: ${boardHealth.issues.map((i) => i.device).slice(0, 2).join(", ")}`}
                </span>
                {#if boardHealth.status !== "held" && (boardHealth.held ?? []).length > 0}
                  <span class="chip info" data-board-held>Held: {heldWords(boardHealth)}</span>
                {/if}
              {/if}
              {#if online && !stale && boardNpu.state !== "ready" && boardNpu.state !== "absent"}
                {@const tone = boardNpu.state === "failed" ? "err" : boardNpu.state === "held" ? "info" : "warn"}
                <span class="chip {tone} npu-warn" data-board-npu={boardNpu.state}>
                  <span class="dot {tone}"></span><span class="ell">NPU {boardNpu.word}{boardNpu.reason ? ` · ${boardNpu.reason}` : ""}</span>
                </span>
              {/if}
              {#each clockPeers as peer (peer.node)}
                <span class="chip {peer.inSync ? 'ok' : 'warn'}" data-clock-peer={peer.node} data-clock-state={peer.inSync ? "in-sync" : "drifting"}>
                  <span class="dot {peer.inSync ? 'ok' : 'warn'}"></span>Clock vs {peer.node}: {peer.inSync ? "In sync" : "Drifting"} · {peer.offset} ± {peer.sigma}{peer.method ? ` · ${peer.method}` : ""}
                </span>
              {/each}
              {#if runningSlot}
                <span class="chip neu hide-narrow">{slotName(runningSlot.id, true)}</span>
              {/if}
              {#each reach as r, idx (`${idx}-${r}`)}
                <span class="chip neu" class:hide-narrow={idx > 0}>{r}</span>
              {/each}
              {#if device.ip}
                <span class="meta-item">
                  <span class="faint">IP</span>
                  <span class="mono" data-board-ip>{device.ip}</span>
                  <button type="button" class="btn sm quiet" onclick={() => device.ip && copyText("ip", device.ip)}>
                    {copied === "ip" ? "Copied" : "Copy IP"}
                  </button>
                </span>
              {/if}
              {#if device.mdns_host}
                <span class="meta-item ell">
                  <span class="faint">mDNS</span>
                  <span class="mono ell" data-board-mdns>{device.mdns_host}</span>
                  <button type="button" class="btn sm quiet" onclick={() => device.mdns_host && copyText("mdns", device.mdns_host)}>
                    {copied === "mdns" ? "Copied" : "Copy mDNS"}
                  </button>
                </span>
              {/if}
              {#if hostedDevice}
                {@const chip = device.identity.attributes["hosted.chip"]}
                {@const firmware = device.identity.versions["firmware"]}
                {#if chip}<span class="meta-item"><span class="faint">Chip</span><span class="mono" data-hosted-chip>{chip}</span></span>{/if}
                {#if firmware}<span class="meta-item"><span class="faint">Firmware</span><span class="mono" data-hosted-firmware>{firmware}</span></span>{/if}
                {#if hosted?.port}<span class="meta-item ell"><span class="faint">Port</span><span class="mono ell" data-hosted-port>{hosted.port}</span></span>{/if}
                {#if hostedModules.length > 0}<span class="meta-item"><span class="faint">Modules</span><span class="mono" data-hosted-modules>{hostedModules.join(" ")}</span></span>{/if}
                {#if online && hosted?.fast && !stale}<span class="meta-item"><span class="faint">Up</span><span class="mono" data-hosted-uptime>{uptime(hosted.fast.ts_ms).slice(0, -4)}</span></span>{/if}
                {#if hosted?.last_fault && hosted.last_fault.kind === null}
                  {@const words = hosted.last_fault}
                  <button
                    type="button"
                    class="meta-item last-words"
                    data-last-words
                    aria-expanded={faultShown}
                    onclick={() => (faultOpenFor = { at: words.at_ms, open: !faultShown })}
                  >
                    <span class="faint">Last words</span><span class="mono">{clock(words.at_ms)}</span>
                  </button>
                {:else if hosted?.last_fault}
                  {@const fault = hosted.last_fault}
                  <button
                    type="button"
                    class="chip fault-chip {fault.current ? 'err' : 'neu'}"
                    class:previous={!fault.current}
                    data-last-fault={fault.current ? "current" : "previous"}
                    data-fault-kind={fault.kind}
                    aria-expanded={faultShown}
                    onclick={() => (faultOpenFor = { at: fault.at_ms, open: !faultShown })}
                  >
                    <span class="dot {fault.current ? 'err' : ''}"></span>{fault.current ? "Last fault" : "Previous fault"} · {fault.kind} {clock(fault.at_ms)}
                  </button>
                {/if}
                {#if hosted?.last_panic}
                  <button type="button" class="chip fault-chip neu" data-last-panic aria-expanded={panicShown} onclick={() => (panicShown = !panicShown)}>
                    <span class="dot err"></span>Previous boot panicked
                  </button>
                {/if}
              {/if}
              <span class="grow"></span>
              {#if device.serial}
                <span class="meta-item ell">
                  <span class="faint">Serial</span>
                  <span class="mono faint ell" data-board-serial>{device.serial}</span>
                </span>
              {/if}
            </div>
            {#if hosted?.last_fault && faultShown}
              <pre class="fault-text mono" data-fault-text>{hosted.last_fault.text}</pre>
            {/if}
            {#if hosted?.last_panic && panicShown}
              <pre class="fault-text mono" data-panic-text>{hosted.last_panic}</pre>
            {/if}
          </section>

          <!-- Executive Overview Dashboard: Live 3D IMU + Expanded Live Board Log -->
          <div class="ov-grid" class:solo={hostedDevice} data-panel="overview-dash">
            {#if !hostedDevice}
              <div class="ov-left">
                <Lazy
                  load={loadImuViewer}
                  boardId={id}
                  {isRaze}
                  hardware={board?.hardware ?? []}
                  hasImu={hasImuHardware}
                  stale={Boolean(stale)}
                  active={workspace === "overview"}
                />
              </div>
            {/if}

            <section class="panel fill" style="min-height:0">
              <div class="ph">
                <h2>Live Board Log</h2>
                <span class="chip neu mono">{board ? `${overviewLogRows.length} events` : "—"}</span>
                <span class="grow"></span>
                <button type="button" class="btn sm quiet" onclick={() => selectWorkspace("logs")}>
                  <Icon name="log" />Full Log View
                </button>
              </div>
              <div class="pb log-scroll" style="flex:1;min-height:0">
                {#each overviewLogRows.slice(0, 60) as row (row.key)}
                  <div class="log-ln">
                    <span class="log-time mono">{row.time}</span>
                    {#if row.unit}<span class="unit-tag mono">{row.unit}</span>{/if}
                    <span class="log-lvl lv-{row.level} mono">{row.level}</span>
                    <span class="log-msg mono">{row.text}</span>
                  </div>
                {:else}
                  <div class="empty-box" style="margin:0">{unread || journalError || "No recent board events yet."}</div>
                {/each}
              </div>
            </section>
          </div>
        </div>
      {/if}

      {#if visitedResults && hasVisionStudio}
        <div class="ws-pane" class:ws-hidden={workspace !== "results"} data-keepalive="results">
          <Lazy
            load={loadResults}
            boardId={id}
            boardName={nameOf(device)}
            {cameras}
            active={workspace === "results"}
            onNavigate={(ws: LegacyWorkspace) => selectWorkspace(ws)}
          />
        </div>
      {/if}

      {#if visitedCalibration && hasVisionStudio}
        <div class="ws-pane" class:ws-hidden={workspace !== "calibration"} data-keepalive="calibration">
          <Lazy load={loadCalibration} boardId={id} boardName={nameOf(device)} {cameras} />
        </div>
      {/if}
    {/key}

    {#if workspace === "pipelines"}
      <Lazy
        load={loadPipelines}
        boardId={id}
        boardName={nameOf(device)}
        {online}
        hardware={board?.hardware ?? []}
        {cameras}
        actions={board?.actions ?? []}
        initialMode={pipelinesInitialMode}
        appUrl={webUiUrl}
        onNavigate={(ws: LegacyWorkspace) => selectWorkspace(ws)}
      />
    {:else if workspace === "addons"}
      <AddonsWorkspace
        boardId={id}
        {online}
        {cameras}
        host={resolvedBoardHost}
        initialAddon={addonsInitialAddon}
        initialSubTab={addonsInitialSubTab}
      />
    {:else if workspace.startsWith("addon:") && activeStandaloneAddon}
      {@const a = activeStandaloneAddon}
      {@const aUrl = activeStandaloneAddonUrl}
      {@const aEntry = addonDescribedCache[a.name]}
      <section class="panel fill ws-addon-full" style="min-height:0;overflow:hidden" data-panel="addon-standalone" data-addon-standalone={a.name}>
        <div class="ph ws-addon-bar">
          <AddonIcon boardId={id} addon={a} size={18} />
          <h2>{a.title || a.name}</h2>
          <span class="chip {online ? (a.state === 'running' ? 'ok' : a.state === 'failed' ? 'err' : 'warn') : 'off'}">{online ? a.state : "offline"}</span>
          {#if (a.cameras?.length ?? 0) > 0}
            <span class="chip neu mono" data-addon-cam-badge>{a.cameras!.length} cam{a.cameras!.length === 1 ? "" : "s"}</span>
          {/if}
          <span class="grow"></span>
          {#if a.page === "web" && aUrl}
            <button
              type="button"
              class="btn sm quiet"
              data-addon-standalone-open
              onclick={() => call("board.open_url", { id, url: aUrl }).catch((e) => logUiError("board.open_url", e))}
            >
              <Icon name="external" />Open in browser
            </button>
          {/if}
          <button
            type="button"
            class="btn sm"
            data-addon-standalone-manage
            onclick={() => openAddonManage(a.name)}
          >
            <Icon name="gear" />Manage
          </button>
        </div>
        {#if a.page === "web"}
          {#if aUrl && a.state === "running" && online}
            <div class="ws-addon-iframe-wrap">
              {#key aUrl}
                <iframe
                  class:shown={standaloneAddonFrameShown === aUrl}
                  title={a.title || a.name}
                  src={aUrl}
                  onload={() => (standaloneAddonFrameShown = aUrl ?? "")}
                ></iframe>
              {/key}
            </div>
          {:else}
            <div style="padding:12px">
              <Notice
                tone="info"
                text={`${a.title || a.name} is ${online ? a.state : "offline"}. Open Manage to enable or inspect it.`}
                dismissible={false}
              />
            </div>
          {/if}
        {:else if a.page === "described" && aEntry?.page}
          <div class="ws-addon-described-wrap">
            {#key a.name}
              <AddonPage
                boardId={id}
                addon={a.name}
                page={aEntry.page}
                calls={aEntry.calls ?? []}
                live={online && a.state === "running"}
              />
            {/key}
          </div>
        {:else}
          <div style="padding:12px">
            <Notice tone="info" text={`Loading ${a.title || a.name}…`} dismissible={false} />
          </div>
        {/if}
      </section>
    {:else if workspace === "cameras"}
      <Lazy load={loadCameras} boardId={id} {online} {cameras} actions={board?.actions ?? []} appUrl={webUiUrl} onNavigate={(ws: LegacyWorkspace) => selectWorkspace(ws)} />
    {:else if workspace === "hardware"}
      <section class="panel fill" style="min-height:0;overflow:hidden" data-panel="hardware">
        <Lazy
          load={loadHardware}
          boardId={id}
          {isRaze}
          {online}
          hardware={board?.hardware ?? []}
          actions={board?.actions ?? null}
          ring={board?.ring ?? null}
          stale={Boolean(stale)}
          {ringHolder}
          showImu={!hostedDevice || hasImuHardware}
        />
      </section>
    {:else if workspace === "files"}
      <!-- Dedicated Full-Height File Explorer -->
      <section class="panel fill" style="min-height:0" data-panel="dock" data-panel-files>
        <div class="ph">
          <span class="chip neu mono">{activeRoot ? `/${activeRoot}${activeDir ? `/${activeDir}` : ""}` : "/"}</span>
          <span class="grow"></span>
          <button type="button" class="btn sm quiet" onclick={() => loadRoots()} title="Refresh files">
            <Icon name="retry" />Refresh
          </button>
          <button type="button" class="btn sm quiet" onclick={backupFiles}><Icon name="download" />Backup</button>
        </div>
        {#if !online}
          <div class="empty-box"><div>{unread}</div></div>
        {:else if filesOffered === false}
          <div class="empty-box"><div>This board does not expose Orion file roots.</div></div>
        {:else}
          <div class="subbar" style="flex-wrap:wrap">
            <button
              type="button"
              class="btn sm mono {!activeRoot ? 'pri' : 'quiet'}"
              title="Show all exposed board roots (/)"
              data-files-root-slash
              onclick={openVirtualRoot}
            >/</button>
            {#each fileRoots as r (r.name)}
              <button
                type="button"
                class="btn sm {activeRoot === r.name ? 'pri' : 'quiet'}"
                onclick={() => {
                  selectedFile = null;
                  filePreview = null;
                  inlineEdit = null;
                  confirmDeletePath = null;
                  void loadDir(r.name, "");
                }}
              >
                {r.name}
              </button>
            {/each}
            <button
              type="button"
              class="btn sm quiet"
              disabled={!activeRoot && !activeDir}
              title="Go up one folder"
              onclick={() => {
                selectedFile = null;
                filePreview = null;
                inlineEdit = null;
                confirmDeletePath = null;
                if (!activeDir && activeRoot) {
                  pathInput = "/";
                  void navigatePathInput();
                  return;
                }
                const up = activeDir.split("/").slice(0, -1).join("/");
                void loadDir(activeRoot, up);
              }}
            >
              <Icon name="arrowUp" />Up
            </button>
            <form
              class="path-form"
              onsubmit={(e) => {
                e.preventDefault();
                void navigatePathInput();
              }}
            >
              <input
                class="inp mono path-inp"
                aria-label="Current board path"
                bind:value={pathInput}
                placeholder="/app or /logs"
              />
              <button type="submit" class="btn sm">Go</button>
            </form>
            <span class="sp"></span>
            {#if activeRoot}
              <button
                type="button"
                class="btn sm quiet"
                disabled={downloadingZip}
                data-file-download-zip
                onclick={() => void downloadFolderZip(null)}
                title="Download current folder recursively as a .zip archive"
              >
                <Icon name="bundle" />{downloadingZip ? "Zipping…" : "Download Folder (.zip)"}
              </button>
            {/if}
            {#if activeRootWritable}
              <button type="button" class="btn sm" data-file-upload onclick={uploadFile} title="Upload local file into current folder">
                <Icon name="upload" />Upload File
              </button>
              <button type="button" class="btn sm quiet" data-file-new-file onclick={startNewFile} title="Create new empty file">
                <Icon name="file" />New File
              </button>
              <button type="button" class="btn sm quiet" data-file-mkdir onclick={startNewFolder} title="Create new folder">
                <Icon name="folderPlus" />New Folder
              </button>
            {/if}
          </div>
          {#if activeRoot && pathCrumbs.length > 0}
            <div class="crumb-strip mono">
              <button type="button" class="crumb-btn" onclick={() => { selectedFile = null; filePreview = null; void loadDir(activeRoot, ""); }}>
                /{activeRoot}
              </button>
              {#each pathCrumbs as seg, idx (idx)}
                <span class="faint">/</span>
                <button
                  type="button"
                  class="crumb-btn"
                  onclick={() => {
                    selectedFile = null;
                    filePreview = null;
                    void loadDir(activeRoot, pathCrumbs.slice(0, idx + 1).join("/"));
                  }}
                >
                  {seg}
                </button>
              {/each}
            </div>
          {/if}

          {#if filesMsg}
            <div data-files-msg>
              <Notice
                tone={filesMsg.tone}
                text={filesMsg.text}
                style="margin:6px 10px 0"
                ondismiss={() => (filesMsg = null)}
              />
            </div>
          {/if}

          <div class="files-split">
            <div class="files-tree" role="tree" aria-label="Board files" tabindex="-1" oncontextmenu={(e) => openFileContextMenu(e, null)}>
              {#if inlineEdit && (inlineEdit.kind === "new_file" || inlineEdit.kind === "new_folder")}
                <div class="file-inline-row" data-file-inline-create={inlineEdit.kind}>
                  <Icon name={inlineEdit.kind === "new_folder" ? "folder" : "file"} />
                  <input
                    class="file-inline-inp mono"
                    use:focusSelect
                    placeholder={inlineEdit.kind === "new_folder" ? "folder-name" : "filename.toml"}
                    bind:value={inlineEdit.value}
                    disabled={inlineBusy}
                    onkeydown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        void commitInlineEdit();
                      } else if (e.key === "Escape") {
                        e.preventDefault();
                        inlineEdit = null;
                      }
                    }}
                  />
                  <button type="button" class="btn sm pri" disabled={inlineBusy} onclick={() => void commitInlineEdit()}>OK</button>
                  <button type="button" class="btn sm quiet" disabled={inlineBusy} onclick={() => (inlineEdit = null)}>✕</button>
                </div>
              {/if}

              {#if filesLoading && fileEntries.length === 0}
                <div style="padding:10px"><Skel rows={5} row="" style="height:20px" /></div>
              {:else}
                {#each fileEntries as entry (entry.path)}
                  {#if inlineEdit?.kind === "rename" && inlineEdit.targetPath === entry.path}
                    <div class="file-inline-row" data-file-inline-rename={entry.name}>
                      <Icon name={entry.kind === "dir" ? "folder" : "file"} />
                      <input
                        class="file-inline-inp mono"
                        use:focusSelect
                        bind:value={inlineEdit.value}
                        disabled={inlineBusy}
                        onkeydown={(e) => {
                          if (e.key === "Enter") {
                            e.preventDefault();
                            void commitInlineEdit();
                          } else if (e.key === "Escape") {
                            e.preventDefault();
                            inlineEdit = null;
                          }
                        }}
                      />
                      <button type="button" class="btn sm pri" disabled={inlineBusy} onclick={() => void commitInlineEdit()}>OK</button>
                      <button type="button" class="btn sm quiet" disabled={inlineBusy} onclick={() => (inlineEdit = null)}>✕</button>
                    </div>
                  {:else if confirmDeletePath === entry.path}
                    <div class="file-inline-row file-delete-row" data-file-inline-delete={entry.name}>
                      <Icon name="trash" />
                      <span class="ell">Delete <b>{entry.name}</b>?</span>
                      <button type="button" class="btn sm danger" disabled={inlineBusy} onclick={() => void confirmDeleteEntry(entry)}>Delete</button>
                      <button type="button" class="btn sm quiet" disabled={inlineBusy} onclick={() => (confirmDeletePath = null)}>Cancel</button>
                    </div>
                  {:else}
                    <button
                      type="button"
                      class="file-item"
                      class:file-selected={selectedFile?.path === entry.path}
                      data-file-entry={entry.name}
                      data-file-kind={entry.kind}
                      onclick={() => {
                        if (!activeRoot && entry.kind === "dir") {
                          void loadDir(entry.name, "");
                        } else {
                          void inspectFile(entry);
                        }
                      }}
                      oncontextmenu={(e) => {
                        if (activeRoot) {
                          selectedFile = entry;
                          openFileContextMenu(e, entry);
                        }
                      }}
                    >
                      <Icon name={entry.kind === "dir" ? "folder" : "file"} />
                      <span class="ell">{entry.name}{entry.kind === "dir" ? "/" : ""}</span>
                      {#if entry.kind === "file"}<span class="faint mono">{size(entry.size)}</span>{/if}
                    </button>
                  {/if}
                {:else}
                  {#if !inlineEdit && !filesMsg}
                    <div class="faint" style="padding:12px;font-size:11px">Empty directory. Right-click to create a file, folder, or upload.</div>
                  {/if}
                {/each}
              {/if}
            </div>
            <div class="files-inspector">
              {#if selectedFile}
                <div class="insp-head">
                  <b class="ell">{selectedFile.name}</b>
                  <span class="chip neu mono">{size(selectedFile.size)}</span>
                  {#if !activeRootWritable}<span class="chip neu">Read-only</span>{/if}
                  <span class="sp"></span>
                  <button type="button" class="btn sm" onclick={() => void downloadFile()}><Icon name="download" />Download</button>
                  {#if activeRootWritable}
                    <button type="button" class="btn sm quiet" onclick={() => selectedFile && startRename(selectedFile)}>
                      <Icon name="edit" />Rename
                    </button>
                    <button
                      type="button"
                      class="btn sm quiet"
                      onclick={() => {
                        inlineEdit = null;
                        confirmDeletePath = selectedFile?.path ?? null;
                      }}
                    >
                      <Icon name="trash" />Delete
                    </button>
                  {/if}
                  {#if filePreview && !filePreview.binary && !filePreview.truncated && activeRootWritable}
                    {#if editMode}
                      <button type="button" class="btn sm pri" data-file-save onclick={saveFile}>Save</button>
                      <button type="button" class="btn sm quiet" onclick={() => (editMode = false)}>Cancel</button>
                    {:else}
                      <button type="button" class="btn sm" data-file-edit onclick={() => (editMode = true)}>Edit</button>
                    {/if}
                  {/if}
                </div>
                {#if !filePreview}
                  <div class="empty-box"><div>Loading preview…</div></div>
                {:else if filePreview.error}
                  <div class="empty-box"><div>{filePreview.error}</div></div>
                {:else if filePreview.binary}
                  <div class="empty-box">
                    <div>Binary or restricted file ({size(selectedFile.size)}). Use Download to inspect locally, or open Board Logs for system journals.</div>
                  </div>
                {:else if editMode}
                  <textarea class="file-editor mono" data-file-editor bind:value={editText}></textarea>
                {:else}
                  <pre class="file-pre mono" data-file-preview>{filePreview.text}</pre>
                {/if}
              {:else}
                <div class="empty-box">
                  <Icon name="file" sm={false} />
                  <div>Select a file from the tree to inspect, edit, rename, delete, or download.</div>
                </div>
              {/if}
            </div>
          </div>

          {#if fileCtxMenu}
            {@const target = fileCtxMenu.entry}
            <div
              class="file-ctx-menu"
              data-file-context-menu
              style="left:{fileCtxMenu.x}px;top:{fileCtxMenu.y}px"
              role="menu"
              tabindex="-1"
              onpointerdown={(e) => e.stopPropagation()}
            >
              {#if target?.kind === "dir"}
                <button type="button" class="fctx-item" onclick={() => { const t = target; fileCtxMenu = null; void loadDir(activeRoot, t.path); }}>
                  <Icon name="folder" />Open Folder
                </button>
                <button type="button" class="fctx-item" onclick={() => { const t = target; fileCtxMenu = null; void downloadFolderZip(t); }}>
                  <Icon name="bundle" />Download Folder (.zip)
                </button>
                {#if activeRootWritable}
                  <div class="fctx-sep"></div>
                  <button type="button" class="fctx-item" onclick={() => { const t = target; fileCtxMenu = null; startRename(t); }}>
                    <Icon name="edit" />Rename
                  </button>
                  <button type="button" class="fctx-item fctx-danger" onclick={() => { const t = target; fileCtxMenu = null; inlineEdit = null; confirmDeletePath = t.path; }}>
                    <Icon name="trash" />Delete
                  </button>
                {/if}
              {:else if target}
                <button type="button" class="fctx-item" onclick={() => { const t = target; fileCtxMenu = null; void inspectFile(t); }}>
                  <Icon name="file" />Open / Inspect
                </button>
                <button type="button" class="fctx-item" onclick={() => { const t = target; fileCtxMenu = null; void downloadFile(t); }}>
                  <Icon name="download" />Download File
                </button>
                {#if activeRootWritable}
                  <div class="fctx-sep"></div>
                  <button type="button" class="fctx-item" onclick={() => { const t = target; fileCtxMenu = null; startRename(t); }}>
                    <Icon name="edit" />Rename
                  </button>
                  <button type="button" class="fctx-item fctx-danger" onclick={() => { const t = target; fileCtxMenu = null; inlineEdit = null; confirmDeletePath = t.path; }}>
                    <Icon name="trash" />Delete
                  </button>
                {/if}
              {:else}
                {#if activeRootWritable}
                  <button type="button" class="fctx-item" onclick={() => { fileCtxMenu = null; startNewFile(); }}>
                    <Icon name="file" />New File
                  </button>
                  <button type="button" class="fctx-item" onclick={() => { fileCtxMenu = null; startNewFolder(); }}>
                    <Icon name="folderPlus" />New Folder
                  </button>
                  <button type="button" class="fctx-item" onclick={() => { fileCtxMenu = null; void uploadFile(); }}>
                    <Icon name="upload" />Upload File…
                  </button>
                  <div class="fctx-sep"></div>
                {/if}
                {#if activeRoot}
                  <button type="button" class="fctx-item" onclick={() => { fileCtxMenu = null; void downloadFolderZip(null); }}>
                    <Icon name="bundle" />Download Folder (.zip)
                  </button>
                {/if}
                <button type="button" class="fctx-item" onclick={() => { fileCtxMenu = null; void (activeRoot ? loadDir(activeRoot, activeDir) : loadRoots()); }}>
                  <Icon name="retry" />Refresh
                </button>
              {/if}
            </div>
          {/if}
        {/if}
      </section>
    {:else if workspace === "terminal"}
      <!-- Dedicated Full-Height Board Terminal -->
      <section class="panel fill" style="min-height:0" data-panel="terminal">
        <Lazy load={loadTerminalPane} {id} boardName={nameOf(device)} {online} allowPopout={true} />
      </section>
    {:else if workspace === "logs"}
      <!-- Dedicated Board Logs Workspace (100% Capability-Based Units + Full Wrapping Lines) -->
      <section class="panel fill" style="min-height:0;overflow:hidden" data-panel="board-logs">
        <div class="ph">
          <span class="chip neu mono">{board ? shownLogs.filter((row) => !row.cut).length : "—"} lines</span>
          {#if rootLogFiles.length > 0}
            <span class="chip ok mono">{rootLogFiles.length} root {rootLogFiles.length === 1 ? "file" : "files"}</span>
          {/if}
          <span class="grow"></span>
          {#if journalOffered}
            <button type="button" class="btn sm quiet" data-journal-refresh disabled={journalReading} onclick={() => void readJournal(true)}>
              <Icon name="retry" />{journalReading ? "Reading…" : "Refresh"}
            </button>
            <!-- The page before the oldest the view holds; off at the board's oldest line. -->
            <button
              type="button"
              class="btn sm quiet"
              data-journal-older={journalOlder ? "more" : "first"}
              disabled={journalReading || !journalOlder}
              onclick={() => void readJournal(false, true)}
            >
              Older
            </button>
          {:else}
            <button type="button" class="btn sm quiet" disabled={!online || rootLogsFetching} onclick={() => void fetchRootLogs(true)}>
              <Icon name="retry" />{rootLogsFetching ? "Reading…" : "Refresh"}
            </button>
          {/if}
          <button type="button" class="btn sm quiet" onclick={togglePauseLogs}>
            <Icon name={logsPaused ? "play" : "pause"} />{logsPaused ? "Resume" : "Pause"}
          </button>
          <button type="button" class="btn sm quiet" onclick={clearLogs}>Clear</button>
          <button
            type="button"
            class="btn sm quiet"
            disabled={shownLogs.length === 0}
            onclick={() => copyText("logs", shownLogs.map((l) => `${l.time} [${l.level}] ${l.text}`).join("\n"))}
          >
            {copied === "logs" ? "Copied" : "Copy"}
          </button>
          <button type="button" class="btn sm quiet" disabled={shownLogs.length === 0} onclick={downloadBoardLogs}>
            <Icon name="download" />Download
          </button>
          {#if !hostedDevice}
            <!-- A hosted board has no shell and no diagnostics bundle of its own. -->
            <button type="button" class="btn sm pri" disabled={exportingDiag} onclick={exportBoardDiagnostics}>
              <Icon name="bundle" />{exportingDiag ? "Exporting…" : "Export Diagnostics (.zip)"}
            </button>
            <button
              type="button"
              class="btn sm"
              onclick={() => selectWorkspace("terminal")}
            >
              <Icon name="terminal" />Open Terminal
            </button>
          {/if}
        </div>
        <div class="subbar" style="flex-wrap:wrap">
          <div class="seg" role="radiogroup" aria-label="Service unit filter">
            {#each logUnits as u (u.id)}
              <button type="button" class:on={logUnit === u.id} onclick={() => (logUnit = u.id)}>{u.label}</button>
            {/each}
          </div>
          <div class="seg" role="radiogroup" aria-label="Severity filter">
            <button type="button" class:on={logFilter === "all"} onclick={() => (logFilter = "all")}>All</button>
            <button type="button" class:on={logFilter === "warn"} onclick={() => (logFilter = "warn")}>Warn &amp; Err</button>
            <button type="button" class:on={logFilter === "err"} onclick={() => (logFilter = "err")}>Errors</button>
          </div>
          <span class="sp"></span>
          <input class="inp" style="width:210px;height:22px" placeholder="Search logs…" bind:value={logSearch} />
        </div>
        {#if boardLogsNotice}
          <Notice
            tone={boardLogsNotice.tone}
            text={boardLogsNotice.text}
            style="margin:6px 10px 0"
            ondismiss={() => (boardLogsNotice = null)}
          />
        {/if}
        {#if journalError}
          <Notice tone="err" text={journalError} style="margin:6px 10px 0" ondismiss={() => (journalError = "")} />
        {/if}
        {#if journalOffered}
          <!-- The board's own journal: no stand-in notice. -->
        {:else if clockUnset && !clockNoticeDismissed}
          <Notice
            tone="info"
            text="Board RTC is not yet synced — timestamps show relative boot time instead of wall clock."
            style="margin:6px 10px 0"
            ondismiss={() => (clockNoticeDismissed = true)}
          />
        {:else if online && !hostedDevice && rawLogs.length === 0 && rootLogFiles.length === 0}
          <Notice
            tone="info"
            text="This board does not yet stream live journald/dmesg topics over Orion. Showing health, Orion events, and boot history — use Open Terminal for interactive journalctl."
            dismissible={false}
            style="margin:6px 10px 0"
          />
        {/if}
        <div class="pb log-scroll" style="flex:1;min-height:0">
          {#each shownLogs as row (row.key)}
            {#if row.cut}
              <div class="log-ln log-cut" data-journal-cut>{row.text}</div>
            {:else}
            <div class="log-ln" data-result={row.isResult ? row.level : undefined}>
              <span class="log-time mono">{row.time}</span>
              {#if row.unit}<span class="unit-tag mono">{row.unit}</span>{/if}
              <span class="log-lvl lv-{row.level} mono">{row.level}</span>
              <span class="log-msg mono">{row.text}</span>
            </div>
            {/if}
          {:else}
            <div class="empty-box" style="margin:0">{unread || (board ? "No log lines match the active filter." : "—")}</div>
          {/each}
        </div>
      </section>
    {:else if workspace === "slots"}
      <!-- OS & Slots: the slots, then a short strip of the last boots under them -->
      <section class="panel fill" style="min-height:0" data-panel="slots">
        <div class="ph">
          {#if list && online}<span class="chip neu">{list.slots.length} kept</span>{/if}
          <span class="grow"></span>
          {#if IS_WEB_MODE}
            <span class="chip neu" title="OS image flashing & slot uploads run from Atlas Desktop">Install OS updates via Atlas Desktop</span>
          {:else}
            <button class="btn sm pri" disabled={!online || installing || !!busy} data-slots-install onclick={openOtaModal}>
              <Icon name="plus" />Install OS Update
            </button>
          {/if}
        </div>
        {#if list && online}
          <div class="slots-grid">
            <div class="slots-main">
              <div class="rows" style="flex:1 1 auto">
                {#if install && install.stage !== "done"}
                  <div class="slot tall {install.final ? '' : 'write'}" data-install={install.stage}>
                    <div style="min-width:0">
                      <div class="l1">
                        <b class="ell">{install.title}</b>
                        <span class="chip {install.stage === 'failed' ? 'err' : install.final ? 'neu' : 'acc'}">
                          {#if !install.final}<span class="dot spin"></span>{:else if install.stage === "failed"}<span class="dot err"></span>{/if}{STAGE[install.stage]}
                        </span>
                      </div>
                      {#if install.final}
                        <div class="l2 {install.stage === 'failed' ? 'err' : ''}" style="white-space:normal" data-install-detail>{install.detail}</div>
                      {:else}
                        <div class="l2">
                          <div class="bar"><i style="width:{install.percent ?? 0}%"></i></div>
                          <div class="ell" style="margin-top:3px">{installLine()}</div>
                        </div>
                      {/if}
                    </div>
                    <div class="acts">
                      {#if install.final && install.other_product}
                        <button disabled={!!busy} class="btn sm" data-install-keep-data onclick={() => run("keep", "board.slots.install.keep_data", {})}
                          >Install keeping its data</button
                        >
                      {/if}
                      {#if install.final}
                        <button disabled={!!busy} class="btn sm" onclick={() => run("dismiss", "board.slots.install.dismiss", {})}>Dismiss</button>
                      {:else}
                        <button disabled={!!busy} class="btn sm quiet" onclick={() => run("cancel", "board.slots.install.cancel", {})}>Cancel</button>
                      {/if}
                    </div>
                  </div>
                {/if}
                {#each list.slots as slot (slot.id)}
                  {#if removing === slot.id}
                    <div class="slot tall confirm" data-slot={slot.id}>
                      <div style="min-width:0">
                        <div class="l1"><b>Remove {slotName(slot.id)}?</b></div>
                        <div class="l2">{slot.version} · this cannot be undone</div>
                      </div>
                      <div class="acts">
                        <button class="btn sm" onclick={() => (removing = "")}>Cancel</button>
                        <button class="btn sm danger" onclick={async () => { await run("remove", "board.slots.remove", { slot: slot.id }); removing = ""; }}>Remove slot</button>
                      </div>
                    </div>
                  {:else}
                    <div class="slot tall {slot.trial ? 'trial' : slot.default && !fallback(slot) ? 'dflt' : ''}" data-slot={slot.id}>
                      <div style="min-width:0">
                        <div class="l1">
                          <b class="ell">{slotName(slot.id, true)} · {slot.version}</b>
                          {#if slot.trial}
                            <span class="chip warn"><span class="dot warn"></span>{slot.running ? "Trial" : "Boot pending"}</span>
                          {:else if slot.running}
                            <span class="chip ok"><span class="dot ok"></span>Running</span>
                          {/if}
                          {#if fallback(slot)}<span class="chip neu">Fallback</span>
                          {:else if slot.default && !slot.trial}<span class="chip neu">Default</span>{/if}
                          {#if slot.pinned}<span class="chip warn">Favorited</span>{/if}
                          {#if slot.failed}<span class="chip err"><span class="dot err"></span>Failed</span>{/if}
                        </div>
                        {#if refusedSlot === slot.id && said}
                          <div class="l2 err" style="white-space:normal" data-refused>{said.what.replace(` ${slot.id}`, "")} refused: {said.words}</div>
                        {:else}
                          <div class="l2 {slot.failed ? 'err' : ''}">{slotDetail(slot)}</div>
                        {/if}
                      </div>
                      <div class="acts">
                        {#if slot.trial && slot.running}
                          <details class="trial-adv inline" data-trial-advanced>
                            <summary>Advanced / Recovery</summary>
                            <div class="trial-adv-acts">
                              <button disabled={!!busy} class="btn sm pri" onclick={() => run("confirm", "board.slots.confirm", { slot: slot.id })}>Confirm now</button>
                              <button disabled={!!busy} class="btn sm danger" onclick={() => run("rollback", "board.slots.rollback", { slot: slot.id })}>Roll back</button>
                            </div>
                          </details>
                        {/if}
                        {#if slot.pinned}
                          <button
                            disabled={!!busy}
                            class="btn sm fav-on"
                            title="Remove from favorites (allows pruning)"
                            onclick={() => run("unpin", "board.slots.unpin", { slot: slot.id })}
                          >
                            <Icon name="star" />Favorited
                          </button>
                        {:else}
                          <button
                            disabled={!!busy}
                            class="btn sm"
                            title="Favorite slot to keep it protected from pruning"
                            onclick={() => run("pin", "board.slots.pin", { slot: slot.id })}
                          >
                            <Icon name="star" />Favorite
                          </button>
                        {/if}
                        {#if !slot.running && !slot.trial && !list.trial_slot}
                          <button
                            disabled={!!busy}
                            class="btn sm"
                            title="Reboot once into this slot with automatic fallback if unhealthy"
                            onclick={() => run("trial", "board.slots.trial", { slot: slot.id })}
                          >
                            Boot into
                          </button>
                        {/if}
                        {#if !slot.default && !slot.trial}
                          <button disabled={!!busy} class="btn sm" onclick={() => run("default", "board.slots.default", { slot: slot.id })}>Set as default</button>
                        {/if}
                        {#if removable(slot)}
                          <button class="btn sm" onclick={() => (removing = slot.id)}>Remove</button>
                        {/if}
                      </div>
                    </div>
                  {/if}
                {/each}
              </div>

              <div class="keep">
                Keep last
                <select class="sel" aria-label="Keep last" value={list.keep} onchange={(event) => run("keep", "board.slots.keep", { keep: Number(event.currentTarget.value) })}>
                  {#each keeps as n (n)}<option value={n}>{n}</option>{/each}
                </select>
                · favorited &amp; default stay protected
              </div>
            </div>

            <aside class="boots-card" data-boots>
              <div class="boots-card-head">
                <b>Last boots</b>
                <span class="chip neu mono">{boots.length}</span>
                <span class="grow"></span>
                {#if boots.length > BOOTS_SHOWN}
                  <button type="button" class="btn sm quiet" data-boots-more aria-expanded={bootsAll} onclick={() => (bootsAll = !bootsAll)}>
                    {bootsAll ? "Show the newest 3" : `Show all ${boots.length}`}
                  </button>
                {/if}
              </div>
              <div class="boots-card-body">
                {#each bootsShown as boot (boot.n)}
                  {@const bTone = boot.outcome === "confirmed" ? "ok" : boot.outcome === "on-trial" ? "warn" : boot.outcome === "fell-back" ? "err" : "neu"}
                  <div class="boot-row mono">
                    <span class="faint ell">{boot.time}</span>
                    <b class="ell" title={boot.rawSlot}>{boot.slot}</b>
                    <span class="boot-out">
                      <span class="chip {bTone}">{boot.outcome}</span>
                      {#if boot.reset}<span class="faint ell">{boot.reset}</span>{/if}
                    </span>
                  </div>
                {:else}
                  <div class="faint" style="padding:12px;font-size:11px">{bootsRead?.boots_error ?? "No boot history reported yet."}</div>
                {/each}
              </div>
            </aside>
          </div>
        {:else if reading}
          <div class="pb"><Skel rows={4} row="" style="height:34px" /></div>
        {:else}
          <div class="empty-box"><div>{unread || slotsNote}</div></div>
        {/if}
      </section>
    {:else if workspace === "orion"}
      <Lazy
        load={loadOrionTopics}
        endpoint={device.identity.address}
        boardId={id}
        boardName={nameOf(device)}
        ip={device.ip}
        mdns={device.mdns_host}
        {online}
        hardware={board?.hardware ?? []}
        actions={board?.actions ?? []}
      />
    {/if}

    {#if otaModalOpen && !IS_WEB_MODE && !hostedDevice}
      {@const otaSteps = [
        {
          key: "upload",
          label: "Upload & Verify",
          state:
            otaFlowPhase === "failed" && (!install || install.stage === "failed" || install.stage === "cancelled")
              ? "fail"
              : otaFlowPhase === "booting" ||
                  otaFlowPhase === "offline" ||
                  otaFlowPhase === "reconnecting" ||
                  otaFlowPhase === "verifying" ||
                  otaFlowPhase === "confirmed"
                ? "done"
                : installing || otaFlowPhase === "uploading"
                  ? "cur"
                  : "pend",
        },
        {
          key: "boot",
          label: "Auto-Boot",
          state:
            otaFlowPhase === "offline" || otaFlowPhase === "reconnecting" || otaFlowPhase === "verifying" || otaFlowPhase === "confirmed"
              ? "done"
              : otaFlowPhase === "booting"
                ? "cur"
                : otaFlowPhase === "failed" && otaTargetSlot
                  ? "fail"
                  : "pend",
        },
        {
          key: "reconnect",
          label: "Reconnect",
          state:
            otaFlowPhase === "verifying" || otaFlowPhase === "confirmed"
              ? "done"
              : otaFlowPhase === "offline" || otaFlowPhase === "reconnecting"
                ? "cur"
                : "pend",
        },
        {
          key: "confirm",
          label: "Verify OS",
          state:
            otaFlowPhase === "confirmed"
              ? "done"
              : otaFlowPhase === "verifying" || activeTrialSlot
                ? "cur"
                : "pend",
        },
      ]}
      {@const otaLocked = installing || !!otaDownloadBusy || !!busy || otaFlowPhase === "booting" || otaFlowPhase === "offline" || otaFlowPhase === "reconnecting"}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div
        class="ota-backdrop"
        role="dialog"
        tabindex="-1"
        aria-modal="true"
        aria-label="Install OS Update"
        data-ota-modal
        onclick={(e) => {
          if (e.target === e.currentTarget) otaModalOpen = false;
        }}
        onkeydown={(e) => {
          if (e.key === "Escape") otaModalOpen = false;
        }}
      >
        <div class="ota-dialog" class:dragging={otaDragging}>
          <div class="ota-head">
            <Icon name="bolt" />
            <b>Install OS Update · {nameOf(device)}</b>
            {#if singleVersion}<span class="chip neu mono">{singleVersion}</span>{/if}
            <span class="sp"></span>
            <button type="button" class="btn sm quiet" data-ota-close onclick={() => (otaModalOpen = false)}>Close</button>
          </div>

          <div class="ota-steps" data-ota-steps>
            {#each otaSteps as st, idx (st.key)}
              <div class="ota-step {st.state}" data-ota-step={st.key} data-ota-step-state={st.state}>
                <span class="ota-step-num">
                  {#if st.state === "done"}<Icon name="check" />{:else if st.state === "cur"}<span class="dot spin"></span>{:else if st.state === "fail"}<span class="dot err"></span>{:else}{idx + 1}{/if}
                </span>
                <span>{st.label}</span>
              </div>
            {/each}
          </div>

          {#if install || otaFlowPhase !== "idle" || activeTrialSlot}
            <div
              class="note {otaFlowPhase === 'failed' || install?.stage === 'failed' ? 'err' : otaFlowPhase === 'confirmed' ? 'ok' : otaFlowPhase === 'verifying' || activeTrialSlot ? 'info' : 'acc'}"
              data-ota-progress
            >
              <div style="display:flex;align-items:center;gap:8px;margin-bottom:4px">
                <b>
                  {#if otaFlowPhase === "confirmed"}
                    Updated to {otaTargetVersion || runningSlot?.version || "new OS"}
                  {:else if otaFlowPhase === "verifying" || activeTrialSlot}
                    {trialVerifyingLabel}
                  {:else if otaFlowPhase === "offline"}
                    Rebooting into {otaTargetVersion || otaTargetSlot}…
                  {:else if otaFlowPhase === "reconnecting"}
                    Reconnecting to {nameOf(device)}…
                  {:else if otaFlowPhase === "booting"}
                    Booting into {otaTargetVersion || otaTargetSlot}…
                  {:else if install}
                    {install.title}
                  {:else}
                    OS Update
                  {/if}
                </b>
                <span class="chip neu">
                  {#if otaFlowPhase === "confirmed"}done{:else if install && !install.final}{install.stage}{:else}{otaFlowPhase}{/if}
                </span>
                <span class="sp"></span>
                {#if install && !install.final}
                  <button type="button" class="btn sm quiet" onclick={() => run("cancel", "board.slots.install.cancel", {})}>Cancel</button>
                {:else if install?.final && install.other_product}
                  <button
                    type="button"
                    class="btn sm"
                    data-ota-keep-data
                    onclick={() => {
                      otaFlowPhase = "uploading";
                      void run("keep", "board.slots.install.keep_data", {});
                    }}
                  >
                    Install keeping its data
                  </button>
                {/if}
              </div>
              {#if install && !install.final && install.percent !== null}
                <div class="bar"><i style="width:{install.percent}%"></i></div>
              {/if}
              {#if install && install.stage !== "done"}
                <div class="faint" style="margin-top:4px">{install.busy ?? install.detail}</div>
              {:else if otaFlowPhase === "verifying" || activeTrialSlot}
                <div class="faint" style="margin-top:4px">
                  {trialPendingReason
                    ? `Health check pending: ${trialPendingReason}`
                    : "Automatic health checks are confirming this OS boot."}
                </div>
              {:else if otaFlowError}
                <div class="err" style="margin-top:4px">{otaFlowError}</div>
              {/if}
            </div>
          {/if}

          <div class="ota-tabs">
            <div class="seg">
              <button type="button" class:on={otaSourceTab === "releases"} data-tab="releases" onclick={() => (otaSourceTab = "releases")}>GitHub Releases</button>
              <button type="button" class:on={otaSourceTab === "local"} data-tab="local" onclick={() => (otaSourceTab = "local")}>Local file</button>
            </div>
            <span class="sp"></span>
            {#if otaSourceTab === "releases"}
              <button type="button" class="btn sm quiet" disabled={otaReleasesLoading} onclick={loadOtaReleases}>
                <Icon name="retry" />{otaReleasesLoading ? "Checking…" : "Refresh"}
              </button>
            {/if}
          </div>

          <div class="ota-body">
            {#if otaSourceTab === "releases"}
              {#if otaMsg}<Notice tone="info" text={otaMsg} ondismiss={() => (otaMsg = "")} />{/if}
              {#if otaReleasesError}<Notice tone="warn" text={otaReleasesError} ondismiss={() => (otaReleasesError = "")} />{/if}
              {#if otaReleasesLoading && otaReleases.length === 0}
                <Skel rows={3} row="" style="height:26px" />
              {:else if otaReleases.length === 0}
                <div class="empty-box" style="margin:0">
                  <div>No GitHub releases found for this channel.</div>
                  <button type="button" class="btn sm" onclick={() => (otaSourceTab = "local")}>Choose a local image instead</button>
                </div>
              {:else}
                {#each otaReleases as rel (rel.tag)}
                  <div class="ota-rel-card" data-release={rel.tag}>
                    <div class="ota-rel-head">
                      <b>{rel.name || rel.tag}</b>
                      <span class="chip {rel.prerelease ? 'info' : 'ok'}">{rel.tag}</span>
                      <span class="sp"></span>
                      {#if rel.published_at}<span class="faint mono" style="font-size:10.5px">{rel.published_at.slice(0, 10)}</span>{/if}
                    </div>
                    {#each rel.assets as asset (asset.name)}
                      <div class="ota-asset-row">
                        <Icon name="file" />
                        <span class="mono ell">{asset.name}</span>
                        <span class="faint mono">{size(asset.size)}</span>
                        <span class="sp"></span>
                        <button
                          type="button"
                          class="btn sm pri"
                          data-download-asset={asset.name}
                          disabled={otaLocked || !online}
                          onclick={() => downloadOtaReleaseAndInstall(asset)}
                        >
                          <Icon name="download" />{otaDownloadBusy === asset.name ? "Downloading…" : "Install & Auto-Boot"}
                        </button>
                      </div>
                    {/each}
                  </div>
                {/each}
              {/if}
            {:else}
              <div class="ota-local-box" data-local-pane>
                <Icon name="bolt" sm={false} />
                <div style="font-weight:600">Drop an OS image here or choose a local file</div>
                <div class="muted" style="font-size:11.5px;max-width:380px;text-align:center">
                  Supports `.flash`, `.img.xz`, `.img`, or `.bundle`. Atlas uploads, verifies, and automatically reboots into the new OS.
                </div>
                <button type="button" class="btn pri" data-pick-local disabled={otaLocked || !online} onclick={pickLocalOtaAndInstall}>
                  <Icon name="folder" />Choose image &amp; install…
                </button>
              </div>
              {#if otaLocalError}
                <div class="note err" data-drop-error>{otaLocalError}</div>
              {:else if otaStaged && otaStaged.target === id}
                <div class="note info" data-staged-image>
                  <b>{otaStaged.name}</b>
                  <div style="margin-top:6px">
                    <button type="button" class="btn sm pri" data-install-dropped disabled={otaLocked || !online} onclick={installStagedOta}>
                      <Icon name="bolt" />Install &amp; Auto-Boot on {nameOf(device)}
                    </button>
                  </div>
                </div>
              {/if}
            {/if}
          </div>
        </div>
      </div>
    {/if}
  </Page>
{/if}

<style>
  .wb-bar {
    height: 38px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 8px 0 10px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--glass);
    overflow: hidden;
    min-width: 0;
    flex: none;
  }
  .wb-id {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    flex: 0 1 auto;
    overflow: hidden;
  }
  .wb-name {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    line-height: 1.2;
    max-width: 180px;
    min-width: 0;
    color: var(--fg);
  }
  .wb-ver {
    font-size: 10px;
    max-width: 170px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .wb-sep {
    width: 1px;
    height: 16px;
    background: var(--hairline);
    flex: none;
  }
  .ws-tabs {
    display: flex;
    align-items: center;
    gap: 3px;
    margin-left: auto;
    min-width: 0;
    flex: 0 1 auto;
    overflow: hidden;
  }
  .ws-pane {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    min-width: 0;
    min-height: 0;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }
  .ws-pane.ws-overview {
    grid-template-rows: auto minmax(0, 1fr);
    gap: var(--gap);
  }
  .ws-pane.ws-hidden {
    display: none !important;
  }
  .ws-caret {
    font-size: 9px;
    opacity: 0.72;
    margin-left: 1px;
    transition: transform 120ms ease;
  }
  .ws-sys-btn {
    max-width: 196px;
  }
  .ws-sys-btn.open .ws-caret {
    transform: rotate(180deg);
  }
  .ws-sys-menu {
    position: fixed;
    z-index: 260;
    min-width: 204px;
    padding: 5px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.42);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .ws-sys-hdr {
    padding: 3px 9px 2px;
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: var(--fg-faint);
  }
  .ws-sys-sep {
    height: 1px;
    background: var(--hairline);
    margin: 4px 4px;
  }
  .ws-sys-menu :global(.ws-sys-item) {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 27px;
    padding: 0 9px;
    border: 1px solid transparent;
    border-radius: 4px;
    background: transparent;
    color: var(--fg-muted);
    font: inherit;
    font-size: 11.5px;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    transition: background 110ms ease, color 110ms ease, border-color 110ms ease;
  }
  .ws-sys-menu :global(.ws-sys-item:hover:not(:disabled)) {
    color: var(--fg);
    background: var(--glass-hover);
  }
  .ws-sys-menu :global(.ws-sys-item:disabled) {
    opacity: 0.45;
    cursor: default;
  }
  .ws-sys-menu :global(.ws-sys-item.on) {
    color: var(--accent-text);
    background: var(--accent-tint);
    border-color: var(--accent);
    font-weight: 600;
  }
  .ws-sys-menu :global(.ws-sys-item.ws-sys-pri) {
    color: var(--accent-text);
  }
  .ws-sys-check {
    margin-left: auto;
    font-size: 7px;
    color: var(--accent);
  }
  .ws-addon-tab {
    gap: 5px;
  }
  .ws-addon-full {
    display: flex;
    flex-direction: column;
  }
  .ws-addon-bar {
    gap: 8px;
    flex: none;
  }
  .ws-addon-iframe-wrap {
    flex: 1;
    min-height: 0;
    background: var(--inset);
  }
  .ws-addon-iframe-wrap iframe {
    display: block;
    width: 100%;
    height: 100%;
    border: 0;
    opacity: 0;
    transition: opacity 120ms ease;
  }
  .ws-addon-iframe-wrap iframe.shown {
    opacity: 1;
  }
  .ws-addon-described-wrap {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 8px 10px;
  }
  .ws-tab {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 10px;
    border: 1px solid transparent;
    border-radius: 4px;
    background: transparent;
    color: var(--fg-muted);
    font-size: 11.5px;
    font-weight: 500;
    white-space: nowrap;
    cursor: pointer;
    min-width: 0;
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
  .vitals-ph {
    height: auto;
    min-height: 32px;
    padding: 4px 12px;
    flex-wrap: wrap;
    row-gap: 4px;
  }
  .ov-actions {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    flex: none;
  }
  @media (max-width: 1220px) {
    .hide-narrow {
      display: none;
    }
    .wb-bar {
      gap: 6px;
      padding: 0 6px 0 8px;
    }
    .wb-name {
      max-width: 118px;
      font-size: 12.5px;
    }
    .ws-tabs {
      gap: 2px;
    }
    .ws-tab {
      height: 24px;
      padding: 0 7px;
      gap: 4px;
      font-size: 11px;
    }
    .ws-sys-btn {
      max-width: 148px;
    }
  }
  /* Lemnos's reason can be long: the NPU warning keeps one line and the row's width. */
  .npu-warn {
    max-width: 100%;
    min-width: 0;
  }
  .board-meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 14px;
    padding: 6px 12px;
    border-top: 1px solid var(--hairline);
    font-size: 11px;
    min-height: 32px;
    min-width: 0;
    background: var(--inset);
  }
  .meta-item {
    display: inline-flex;
    align-items: center;
    gap: 6px;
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
  .slots-grid {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow-y: auto;
  }
  .slots-main {
    display: flex;
    flex-direction: column;
    flex: 1 0 auto;
    min-width: 0;
  }
  .boots-card {
    display: flex;
    flex-direction: column;
    flex: none;
    border-top: 1px solid var(--hairline);
    background: var(--inset);
  }
  .boots-card-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
    flex: none;
  }
  .boots-card-head .grow {
    flex: 1;
  }
  .boot-row {
    display: grid;
    grid-template-columns: 88px minmax(96px, 220px) minmax(0, 1fr);
    align-items: center;
    gap: 8px;
    padding: 3px 12px;
    font-size: 10.5px;
    border-bottom: 1px solid var(--hairline);
  }
  .boot-out {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .ov-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(290px, 0.85fr) minmax(0, 1.35fr);
    gap: 6px;
    contain: layout style;
  }
  @media (max-width: 900px) {
    .ov-grid {
      grid-template-columns: 1fr;
    }
  }
  .ov-grid.solo {
    grid-template-columns: minmax(0, 1fr);
  }
  .fault-chip {
    cursor: pointer;
    font: inherit;
  }
  .last-words {
    border: 0;
    background: none;
    padding: 0;
    font: inherit;
    color: inherit;
    cursor: pointer;
  }
  .fault-chip.previous {
    opacity: 0.7;
  }
  .fault-text {
    margin: 0;
    padding: 6px 12px;
    max-height: 160px;
    overflow: auto;
    border-top: 1px solid var(--hairline);
    white-space: pre-wrap;
    word-break: break-word;
    font-size: 11px;
  }
  .ov-left {
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .ov-quick {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 6px;
    padding: 8px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
  }
  .ov-qbtn {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 9px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg);
    text-align: left;
    cursor: pointer;
    font-size: 11px;
    transition: border-color 110ms ease, background 110ms ease;
  }
  .ov-qbtn:hover {
    border-color: var(--accent);
    background: var(--glass-hover);
  }
  .ov-qbtn span {
    display: flex;
    flex-direction: column;
    gap: 1px;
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
  .log-cut {
    color: var(--fg-faint);
    font-style: italic;
    border-bottom-style: dashed;
  }
  .log-time {
    color: var(--fg-faint);
    font-size: 10px;
    flex: none;
    min-width: 68px;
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
  .fav-on {
    border-color: var(--warn);
    background: var(--warn-bg);
    color: var(--warn-fg);
  }
  .unit-tag {
    padding: 0 5px;
    border-radius: var(--r);
    background: var(--neutral-bg);
    color: var(--fg-muted);
    font-size: 10px;
    flex: none;
  }
  .path-form {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: 1 1 220px;
    min-width: 160px;
    max-width: 440px;
  }
  .path-inp {
    width: 100%;
    height: 22px;
    font-size: 11px;
  }
  .crumb-strip {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 3px 10px;
    font-size: 10.5px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex-wrap: wrap;
  }
  .crumb-btn {
    border: 0;
    background: transparent;
    color: var(--fg-muted);
    font: inherit;
    padding: 1px 4px;
    border-radius: var(--r);
    cursor: pointer;
  }
  .crumb-btn:hover {
    background: var(--glass-hover);
    color: var(--fg);
  }
  .files-split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(210px, 0.36fr) minmax(0, 1fr);
    overflow: hidden;
  }
  .files-tree {
    border-right: 1px solid var(--hairline);
    overflow-y: auto;
    background: var(--inset);
    scrollbar-width: thin;
  }
  .file-item {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border: 0;
    border-bottom: 1px solid var(--hairline);
    background: transparent;
    color: var(--fg);
    text-align: left;
    font-size: 11.5px;
    cursor: pointer;
  }
  .file-item:hover {
    background: var(--glass-hover);
  }
  .file-item.file-selected {
    background: var(--accent-tint);
    color: var(--accent-text);
  }
  .file-inline-row {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 4px 8px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
  }
  .file-inline-row.file-delete-row {
    background: var(--err-bg);
    color: var(--err-fg);
  }
  .file-inline-inp {
    flex: 1;
    min-width: 0;
    height: 22px;
    padding: 0 6px;
    border-radius: 4px;
    border: 1px solid var(--accent);
    background: var(--inset);
    color: var(--fg);
    font-size: 11px;
    outline: none;
  }
  .files-inspector {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }
  .insp-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    flex: none;
  }
  .file-pre {
    flex: 1;
    margin: 0;
    padding: 10px;
    overflow: auto;
    background: var(--inset);
    white-space: pre-wrap;
    word-break: break-word;
    font-size: 11px;
    line-height: 1.45;
  }
  .file-editor {
    flex: 1;
    border: 0;
    outline: none;
    resize: none;
    padding: 10px;
    background: var(--inset);
    color: var(--fg);
    font-size: 11px;
    line-height: 1.45;
  }
  .file-ctx-menu {
    position: fixed;
    z-index: 9500;
    min-width: 196px;
    padding: 4px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--bg);
    color: var(--fg);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.45);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .fctx-item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 6px 9px;
    border: 0;
    border-radius: var(--r);
    background: transparent;
    color: var(--fg);
    font-size: 11.5px;
    text-align: left;
    cursor: pointer;
    transition: background 90ms ease;
  }
  .fctx-item:hover {
    background: var(--glass-hover);
  }
  .fctx-item.fctx-danger {
    color: var(--err-fg);
  }
  .fctx-item.fctx-danger:hover {
    background: var(--err-bg);
  }
  .fctx-sep {
    height: 1px;
    background: var(--hairline);
    margin: 3px 4px;
  }
  .ota-banner {
    flex: none;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    padding: 8px 12px;
    font-size: 12px;
  }
  .ota-banner.ok {
    border-color: var(--ok);
    background: var(--ok-bg);
  }
  .ota-banner.err {
    border-color: var(--err);
    background: var(--err-bg);
  }
  .ota-banner.acc {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .ota-banner.info {
    border-color: var(--info);
    background: var(--inset);
  }
  .ota-banner-main {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .ota-banner-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .ota-banner-sub {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11.5px;
  }
  .trial-adv {
    margin-top: 2px;
    font-size: 11px;
  }
  .trial-adv summary {
    cursor: pointer;
    color: var(--fg-muted);
    user-select: none;
    font-weight: 600;
  }
  .trial-adv summary:hover {
    color: var(--fg);
  }
  .trial-adv-acts {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
  }
  .trial-adv.inline {
    display: inline-block;
    text-align: right;
  }
  .ota-backdrop {
    position: fixed;
    inset: 0;
    z-index: 9000;
    background: rgba(8, 8, 12, 0.56);
    backdrop-filter: blur(4px);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 64px 16px 16px;
  }
  .ota-dialog {
    width: min(620px, 100%);
    max-height: min(640px, 90vh);
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px;
    border-radius: calc(var(--r) + 2px);
    border: 1px solid var(--glass-border-strong);
    background: var(--bg);
    box-shadow: 0 22px 54px rgba(0, 0, 0, 0.52);
    overflow: hidden;
  }
  .ota-dialog.dragging {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px var(--accent), 0 22px 54px rgba(0, 0, 0, 0.52);
  }
  .ota-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .ota-steps {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 6px;
  }
  .ota-step {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11px;
    font-weight: 600;
    color: var(--fg-muted);
  }
  .ota-step.cur {
    border-color: var(--accent);
    color: var(--fg);
  }
  .ota-step.done {
    border-color: var(--ok);
    color: var(--ok-fg);
  }
  .ota-step.fail {
    border-color: var(--err);
    color: var(--err-fg);
  }
  .ota-step-num {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 1px solid var(--hairline);
    display: grid;
    place-items: center;
    font-size: 10px;
    flex: none;
  }
  .ota-tabs {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .ota-body {
    flex: 1 1 auto;
    min-height: 160px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ota-rel-card {
    border: 1px solid var(--hairline);
    border-radius: var(--r);
    background: var(--inset);
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ota-rel-head,
  .ota-asset-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11.5px;
  }
  .ota-local-box {
    border: 1px dashed var(--glass-border-strong);
    border-radius: var(--r);
    background: var(--inset);
    padding: 24px 16px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }
</style>
