<script lang="ts">
  // Fresh-slate Board page: uncluttered top vitals (CPU, Temp, Memory, Power, Camera FPS — zero
  // Current/Exposure/Frame length), primary "Open Web UI" action, animated Reboot/Locate states,
  // clean Slots + compact collapsible Last Boots, and a capability-driven dock:
  // Logs (never dead empty), Hardware (live graphs + 3D IMU), Files (tree + inspector),
  // Camera (when reported), and Terminal (fixed scroll + Pop-out Window).
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Spark from "../ui/Spark.svelte";
  import Skel from "../ui/Skel.svelte";
  import HardwareCharts from "./HardwareCharts.svelte";
  import TerminalPane from "./TerminalPane.svelte";
  import PipelinesWorkspace from "../vision/PipelinesWorkspace.svelte";
  import CamerasWorkspace from "../vision/CamerasWorkspace.svelte";
  import FieldCalWorkspace from "../vision/FieldCalWorkspace.svelte";
  import OrionTopicsWorkspace from "../vision/OrionTopicsWorkspace.svelte";
  import { call } from "../api/client";
  import { app, breadcrumb, inventory, scan, topic } from "../stores/app.svelte";
  import { go } from "../stores/route.svelte";
  import { clock, dayTime, eventTime, size } from "../ui/format";
  import { nameOf, reachedBy, stateOf } from "../devices/state";
  import type { BoardCamera, BoardReading, BoardView, Slot } from "./types";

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
    const ask = () => void call("board.open", { id: open }).catch(() => {});
    ask();
    const timer = setInterval(ask, 4000);
    return () => {
      clearInterval(timer);
      void call("board.close", { id: open }).catch(() => {});
    };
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
  const list = $derived(board?.slots?.state === "ok" ? board.slots.list : undefined);
  const runningSlot = $derived(list?.slots.find((slot) => slot.running));
  const offered = $derived(online && board?.actions ? board.actions : undefined);
  const locate = $derived(offered?.find((a) => a.name === "locate" && a.direct));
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

  // Animated Reboot lifecycle: idle -> rebooting -> offline -> reconnecting -> online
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

  async function run(what: string, name: string, args: Record<string, unknown>) {
    if (busy) return;
    busy = what;
    breadcrumb(`${name} on ${id}`);
    try {
      await call(name, { id, ...args });
    } catch {
      // Refusal arrives via topic `said`.
    } finally {
      busy = "";
    }
  }

  async function triggerReboot() {
    if (!reboot || busy) return;
    rebootPhase = "rebooting";
    await run("reboot", "board.action", { action: reboot.name });
  }

  async function triggerLocate() {
    if (!locate || busy) return;
    locating = true;
    await run("locate", "board.action", { action: locate.name });
    setTimeout(() => {
      locating = false;
    }, 6000);
  }

  // ----- uncluttered top vitals strip ------------------------------------------------------
  // Strictly CPU, Temperature, Memory, Power (+ Camera FPS when present).
  // Explicitly excludes Current, Exposure, Frame length, Gain.
  const EXCLUDED_VITALS = new Set(["current", "exposure", "exposure_us", "frame_length", "gain", "analog_gain", "gain_milli"]);

  type Tile = {
    key: string;
    name: string;
    label: string;
    valueText: string;
    unitText: string;
    footText: string;
    history: number[];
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

  const tiles = $derived.by((): Tile[] => {
    const hw = board?.hardware ?? [];
    const statsDev = hw.find(
      (dev) =>
        dev.state !== "off" &&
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
        const scale = cpu.number <= 1.0 && (cpu.high === null || cpu.high <= 1.0) ? 100 : 1;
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
    const toTile = (raw: RawTile): Tile => ({
      key: raw.from + raw.reading.name,
      name: raw.reading.name,
      label: raw.reading.name.replaceAll("_", " "),
      valueText: number(raw.reading.number ?? 0, raw.reading.unit),
      unitText: unitOf(raw.reading.unit),
      footText: readingFoot(raw.reading, raw.from),
      history: raw.reading.history,
      over: over(raw.reading),
    });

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

    // For non-camera / simulated sensor boards without CPU/Mem/Power, fill cleanly up to 4 non-excluded tiles.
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

  const stale = $derived(board?.connection && !board.connection.live ? board.connection : undefined);
  const boardHealth = $derived(board?.health);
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

  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 250);
    return () => clearInterval(timer);
  });
  const updated = $derived(board ? Math.max(0, (now - board.read_ms) / 1000).toFixed(1) : "0.0");

  // ----- slots & compact collapsible Last Boots --------------------------------------------
  let removing = $state("");
  const install = $derived(board?.install);
  const installing = $derived(install !== undefined && !install.final);
  $effect(() => {
    if (install?.stage === "done") void call("board.slots.install.dismiss", { id }).catch(() => {});
  });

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
    if (install.stage === "sending" && install.sent !== null && install.total !== null)
      return `${Math.round(install.percent ?? 0)}% · ${size(install.sent)} of ${size(install.total)}`;
    if (install.percent !== null) return `${Math.round(install.percent)}% · ${install.detail}`;
    return install.detail;
  }
  function slotDetail(slot: Slot): string {
    if (slot.trial && slot.running) return `Trial running — confirm to keep, or rolls back to ${list?.default ? slotName(list.default) : "default"}.`;
    if (slot.trial) return "Trial boot requested; board will restart into this slot.";
    if (slot.failed) return `Boot failed (${slot.failures} ${slot.failures === 1 ? "failure" : "failures"}).`;
    if (slot.running && slot.default) return `Running now · ${size(slot.size)} · ${slot.signed}`;
    if (slot.running) return `Running now (not default) · ${size(slot.size)}`;
    if (slot.default && list?.trial_slot) return "Fallback default while trial runs.";
    if (slot.default) return "Default at next boot.";
    if (slot.pinned) return "Pinned · excluded from keep-last-N pruning.";
    if (slot.previous) return `Previous default · kept by keep-last-${list?.keep ?? ""}.`;
    return `${size(slot.size)} · ${slot.signed}`;
  }
  const fallback = (slot: Slot) => slot.default && !slot.running && !slot.trial && Boolean(list?.trial_slot);
  const removable = (slot: Slot) => !slot.running && !slot.default && !slot.trial && !slot.pinned && (list?.slots.length ?? 0) > 1;
  const keeps = $derived([...new Set([1, 2, 3, 4, 5, 6, 7, 8, 9, list?.keep ?? 3])].filter((n) => n > 0).sort((a, b) => a - b));
  const bootsRead = $derived(board?.slots?.state === "ok" ? board.slots : undefined);
  const boots = $derived.by(() => {
    const raw = [...(bootsRead?.boots ?? [])].reverse().slice(0, 8);
    return raw.map((b) => {
      const year = Number(b.utc.slice(0, 4));
      const t = year >= 2000 ? dayTime(Date.parse(b.utc), app.now) : `boot #${b.n}`;
      return { n: b.n, time: t, slot: slotName(b.slot), outcome: b.outcome, reset: b.reset };
    });
  });

  // ----- mission control workspaces (1-6 keyboard shortcuts) --------------------------------
  type Workspace = "overview" | "pipelines" | "cameras" | "field" | "hardware" | "orion";
  let workspace = $state<Workspace>("overview");
  const WORKSPACES: { id: Workspace; label: string; kbd: string }[] = [
    { id: "overview", label: "Overview", kbd: "1" },
    { id: "pipelines", label: "Pipelines", kbd: "2" },
    { id: "cameras", label: "Cameras", kbd: "3" },
    { id: "field", label: "3D Field & Cal", kbd: "4" },
    { id: "hardware", label: "Hardware & IMU", kbd: "5" },
    { id: "orion", label: "Orion & NT4", kbd: "6" },
  ];

  $effect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT")) return;
      const found = WORKSPACES.find((w) => w.kbd === e.key);
      if (found) workspace = found.id;
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // ----- dock tabs -------------------------------------------------------------------------
  type Tab = "logs" | "hardware" | "files" | "camera" | "term";
  let tab = $state<Tab>("logs");
  const cameras = $derived<BoardCamera[]>(board?.cameras ?? []);
  const unread = $derived(!online ? "Board is offline." : "");

  // ----- logs (Orion log stream + rich fallback from activity / health / boots) ------------
  let logFilter = $state<"all" | "warn">("all");
  const rawLogs = $derived(board?.logs ?? []);
  const clockUnset = $derived(rawLogs.some((l) => l.wall_ms === null));

  type LogRow = { key: string; time: string; level: "info" | "warn" | "err" | "ok"; text: string; isResult?: boolean };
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

  const logRows = $derived.by((): LogRow[] => {
    const out: LogRow[] = [];
    for (const r of results) {
      out.push({
        key: `res-${r.at_ms}-${r.message}`,
        time: eventTime(r.at_ms, app.now),
        level: r.kind === "action" ? "ok" : "err",
        text: r.message,
        isResult: true,
      });
    }
    if (rawLogs.length > 0) {
      rawLogs.forEach((line, i) => {
        out.push({
          key: `log-${i}-${line.boot_ms}`,
          time: line.wall_ms !== null ? clock(line.wall_ms) : fmtBootMs(line.boot_ms),
          level: levelOf(line.text),
          text: line.text,
        });
      });
    } else {
      // Fallback when the board doesn't publish a `logs` topic: surface live health, boots & Atlas activity so Logs is never dead empty.
      if (boardHealth && boardHealth.total_count > 0) {
        out.push({
          key: "health-summary",
          time: "live",
          level: boardHealth.status === "ok" ? "ok" : boardHealth.status === "faulted" ? "err" : "warn",
          text:
            boardHealth.status === "ok"
              ? `Board health nominal (${boardHealth.ok_count}/${boardHealth.total_count} devices ok)`
              : `Board health ${boardHealth.status}: ${boardHealth.issues.map((i) => `${i.device}${i.reason ? ` (${i.reason})` : ""}`).join(", ")}`,
        });
      }
      for (const act of boardActivity) {
        if (act.kind === "action" || act.kind === "action-failed") continue;
        out.push({
          key: `act-${act.at_ms}-${act.message}`,
          time: eventTime(act.at_ms, app.now),
          level: act.level,
          text: act.message,
        });
      }
      for (const b of boots.slice(0, 4)) {
        out.push({
          key: `boot-${b.n}`,
          time: b.time,
          level: b.outcome === "fell-back" ? "warn" : "info",
          text: `Boot #${b.n}: ${b.slot} (${b.outcome}${b.reset ? `, reset: ${b.reset}` : ""})`,
        });
      }
    }
    return logFilter === "warn" ? out.filter((r) => r.level === "warn" || r.level === "err") : out;
  });

  // ----- redesigned two-column File Explorer (Tree left + Inspector right) -----------------
  type FileRoot = { name: string; writable: boolean };
  type RawFileEntry = { name: string; kind: string; size: number; mtime: number | null; too_long?: boolean };
  type FileEntry = { name: string; path: string; kind: "dir" | "file"; size: number; mtime: number | null };
  let filesOffered = $state<boolean | null>(null);
  let fileRoots = $state<FileRoot[]>([]);
  let activeRoot = $state("");
  let activeDir = $state("");
  let fileEntries = $state<FileEntry[]>([]);
  let selectedFile = $state<FileEntry | null>(null);
  let filePreview = $state<{ text: string; truncated: boolean; binary: boolean } | null>(null);
  let editMode = $state(false);
  let editText = $state("");
  let filesMsg = $state("");
  let filesLoading = $state(false);
  const activeRootWritable = $derived(fileRoots.find((r) => r.name === activeRoot)?.writable ?? false);

  function joinFilePath(dir: string, name: string): string {
    return dir ? `${dir}/${name}` : name;
  }

  async function loadRoots() {
    if (!online) return;
    filesLoading = true;
    filesMsg = "";
    try {
      const res = await call<{ offered: boolean; roots: FileRoot[] }>("board.files.roots", { id });
      filesOffered = res.offered;
      fileRoots = res.roots;
      const firstRoot = res.roots[0];
      if (firstRoot && !res.roots.some((r) => r.name === activeRoot)) {
        activeRoot = firstRoot.name;
        activeDir = "";
        selectedFile = null;
        filePreview = null;
      }
      if (activeRoot) await loadDir(activeRoot, activeDir);
    } catch (e) {
      filesMsg = e instanceof Error ? e.message : String(e);
    } finally {
      filesLoading = false;
    }
  }

  async function loadDir(root: string, path: string) {
    filesLoading = true;
    filesMsg = "";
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
      filesMsg = e instanceof Error ? e.message : String(e);
    } finally {
      filesLoading = false;
    }
  }

  async function inspectFile(entry: FileEntry) {
    if (entry.kind === "dir") {
      selectedFile = null;
      filePreview = null;
      editMode = false;
      await loadDir(activeRoot, entry.path);
      return;
    }
    selectedFile = entry;
    editMode = false;
    filesMsg = "";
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
      filePreview = null;
      filesMsg = e instanceof Error ? e.message : String(e);
    }
  }

  async function saveFile() {
    if (!selectedFile) return;
    try {
      await call("board.files.write", { id, root: activeRoot, path: selectedFile.path, text: editText });
      filePreview = { text: editText, truncated: false, binary: false };
      editMode = false;
      filesMsg = `Saved ${selectedFile.name}.`;
    } catch (e) {
      filesMsg = e instanceof Error ? e.message : String(e);
    }
  }

  async function downloadFile() {
    if (!selectedFile) return;
    try {
      const res = await call<{ path?: string }>("board.files.download", { id, root: activeRoot, path: selectedFile.path });
      filesMsg = res?.path ? `Downloaded to ${res.path}` : `Downloaded ${selectedFile.name}`;
    } catch (e) {
      filesMsg = e instanceof Error ? e.message : String(e);
    }
  }

  async function backupFiles() {
    try {
      const res = await call<{ path?: string }>("board.files.backup", { id });
      filesMsg = res?.path ? `Backup saved to ${res.path}` : "Backup completed.";
    } catch (e) {
      filesMsg = e instanceof Error ? e.message : String(e);
    }
  }

  $effect(() => {
    if (tab === "files" && online && filesOffered === null) {
      void loadRoots();
    }
  });

  // ----- camera preview (capability-driven) ------------------------------------------------
  let selectedCameraId = $state("");
  let camPaused = $state(false);
  let camSrc = $state<string | null>(null);
  let camStatus = $state<"waiting" | "live" | "error">("waiting");
  const activeCamera = $derived(cameras.find((c) => c.id === selectedCameraId) ?? cameras[0]);

  $effect(() => {
    if (tab !== "camera" || !online || !activeCamera || camPaused) return;
    if (activeCamera.kind === "http") {
      camSrc = activeCamera.url;
      return;
    }
    let alive = true;
    const tick = async () => {
      try {
        const frame = await call<{ mime: string; data: string } | null>("board.camera.frame", {
          id,
          topic: activeCamera.topic,
          field: activeCamera.field,
        });
        if (!alive) return;
        if (frame?.data) {
          camSrc = `data:${frame.mime};base64,${frame.data}`;
          camStatus = "live";
        }
      } catch {
        if (alive) camStatus = "error";
      }
    };
    void tick();
    const timer = setInterval(tick, 250);
    return () => {
      alive = false;
      clearInterval(timer);
    };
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
  <Page title="Board" crumb="Devices /" grid="grid-template-rows:134px minmax(0,1fr); grid-template-columns:minmax(0,0.92fr) minmax(0,1.25fr);">
    <section class="panel" style="grid-column:1/-1">
      <div class="ph"><h2>Vitals</h2></div>
      <div class="pb flush tiles">{#each { length: 4 } as _, i (i)}{@render loadingTile()}{/each}</div>
    </section>
    <section class="panel"><div class="ph"><h2>Slots</h2></div><div class="pb"><Skel rows={4} row="" style="height:26px" /></div></section>
    <section class="panel"><div class="ph"><h2>Board Console</h2></div><div class="pb"><Skel rows={5} row="" style="height:18px" /></div></section>
  </Page>
{:else if !device}
  <Page title="Board" crumb="Devices /" grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);">
    <section class="panel">
      <div class="pb" style="display:flex;min-height:0;padding:0">
        <div class="empty-box"><div>Atlas has no record of this board.</div></div>
      </div>
    </section>
  </Page>
{:else}
  <Page
    title={nameOf(device)}
    crumb="Devices /"
    grid={workspace === "overview"
      ? "grid-template-rows:auto auto minmax(0,1fr); grid-template-columns:minmax(0,0.92fr) minmax(0,1.28fr);"
      : "grid-template-rows:auto minmax(0,1fr); grid-template-columns:minmax(0,1fr);"}
  >
    {#snippet chips()}
      {#if rebootPhase === "rebooting"}
        <span class="chip warn" data-reboot-state="rebooting"><span class="dot spin"></span>Rebooting…</span>
      {:else if rebootPhase === "offline"}
        <span class="chip warn" data-reboot-state="offline"><span class="dot warn pulse"></span>Offline · waiting for boot…</span>
      {:else if rebootPhase === "reconnecting"}
        <span class="chip info" data-reboot-state="reconnecting"><span class="dot spin"></span>Reconnecting…</span>
      {:else if rebootPhase === "online"}
        <span class="chip ok" data-reboot-state="online"><span class="dot ok"></span>Back online</span>
      {:else if word}
        <span class="chip {word.tone}"><span class="dot {word.dot} {word.tone === 'ok' ? 'pulse' : ''}"></span>{word.word}</span>
      {/if}
      {#if locating}
        <span class="chip acc" data-locate-active><span class="dot acc pulse"></span>Locating board…</span>
      {/if}
      {#if runningSlot}<span class="chip neu">{slotName(runningSlot.id, true)}</span>{/if}
      {#if device.identity.versions["os"]}<span class="chip neu">{device.identity.versions["product"] ?? ""} {device.identity.versions["os"]}</span>{/if}
      {#each reach as r (r)}<span class="chip neu">{r}</span>{/each}
    {/snippet}

    {#snippet actions()}
      {#if board?.busy}
        <span class="chip warn" data-board-busy><span class="dot warn"></span>Busy · {board.busy.for_s} s</span>
        <button class="btn sm" data-busy-stop onclick={() => call("board.busy.stop", { id }).catch(() => {})}>Stop</button>
      {/if}
      <button class="btn" class:dis={!locate} disabled={!locate || !!busy} onclick={triggerLocate}>
        <Icon name="locate" />{locating ? "Locating…" : "Locate"}
      </button>
      <button class="btn" class:dis={!reboot} disabled={!reboot || !!busy} onclick={triggerReboot}>
        <Icon name="power" />{rebootPhase === "rebooting" ? "Rebooting…" : "Reboot"}
      </button>
      <button class="btn pri" data-open-update onclick={() => go("flash", id)}>
        <Icon name="bolt" />Update
      </button>
    {/snippet}

    <!-- Unified Mission Control Workspace Switcher -->
    <nav class="ws-bar" style="grid-column:1/-1" aria-label="Device workspaces" data-workspace-bar>
      {#each WORKSPACES as ws (ws.id)}
        <button
          type="button"
          class="ws-tab"
          class:on={workspace === ws.id}
          data-ws={ws.id}
          onclick={() => (workspace = ws.id)}
        >
          <span>{ws.label}</span>
          <span class="ws-kbd mono">{ws.kbd}</span>
        </button>
      {/each}
    </nav>

    {#if workspace === "pipelines"}
      <PipelinesWorkspace boardName={nameOf(device)} {online} hardware={board?.hardware ?? []} />
    {:else if workspace === "cameras"}
      <CamerasWorkspace boardId={id} {online} {cameras} />
    {:else if workspace === "field"}
      <FieldCalWorkspace boardId={id} boardName={nameOf(device)} />
    {:else if workspace === "hardware"}
      <section class="panel fill" style="min-height:0">
        <HardwareCharts boardId={id} hardware={board?.hardware ?? []} stale={Boolean(stale)} />
      </section>
    {:else if workspace === "orion"}
      <OrionTopicsWorkspace
        boardName={nameOf(device)}
        ip={device.ip}
        mdns={device.mdns_host}
        hardware={board?.hardware ?? []}
        actions={board?.actions ?? []}
      />
    {:else}
    <!-- Top Vitals Strip + Metadata + Primary "Open Web UI" -->
    <section class="panel" style="grid-column:1/-1" data-panel="readings">
      <div class="ph">
        <h2>Vitals</h2>
        {#if !online}<span class="kicker">offline · waiting for reconnection</span>
        {:else if stale}<span class="kicker ell" data-stale>{stale.reason}</span>
        {:else if tiles.length > 0}<span class="kicker">live · last 60 s</span>{/if}
        <span class="grow"></span>
        {#if stale && online}
          <span class="chip warn"><span class="dot warn"></span>Stale · last read shown</span>
        {:else if online && board?.connection?.live}
          <span class="faint mono">updated {updated} s ago</span>
        {/if}
      </div>

      {#if tiles.length > 0 && online}
        <div class="pb flush tiles">
          {#each tiles as tile, i (tile.key)}
            <div class="tile" data-reading={tile.name}>
              <div class="lbl">{tile.label}</div>
              <div class="val" style={tile.over ? "color:var(--err-fg)" : ""}>{tile.valueText} <small>{tile.unitText}</small></div>
              <div class="foot">{tile.footText}</div>
              <Spark values={tile.history} series={stale ? "offline" : i + 1} />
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
        {#if online && boardHealth && boardHealth.total_count > 0}
          {@const tone = boardHealth.status === "ok" ? "ok" : boardHealth.status === "degraded" ? "warn" : boardHealth.status === "faulted" ? "err" : "neu"}
          <span class="chip {tone}" data-board-health={boardHealth.status}>
            <span class="dot {tone}"></span>
            {boardHealth.status === "ok" ? `Health OK (${boardHealth.ok_count}/${boardHealth.total_count})` : `${boardHealth.status}: ${boardHealth.issues.map((i) => i.device).slice(0, 2).join(", ")}`}
          </span>
        {/if}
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
        {#if online && webUiUrl}
          <button type="button" class="btn sm pri" data-open-web-ui data-board-app-url={webUiUrl} onclick={openWebUi}>
            <Icon name="external" />Open Web UI
          </button>
        {/if}
        <span class="grow"></span>
        {#if device.serial}
          <span class="meta-item ell">
            <span class="faint">Serial</span>
            <span class="mono faint ell" data-board-serial>{device.serial}</span>
          </span>
        {/if}
      </div>
    </section>

    <!-- Left Column: Slots + Compact Collapsible Last Boots -->
    <section class="panel fill" style="min-height:0" data-panel="slots">
      <div class="ph">
        <h2>OS Slots</h2>
        {#if list && online}<span class="chip neu">{list.slots.length + (installing ? 1 : 0)} kept</span>{/if}
        <span class="grow"></span>
        <button class="btn sm pri" disabled={!online || installing || !!busy} data-slots-install onclick={() => go("flash", id)}>
          <Icon name="plus" />Install / Update
        </button>
      </div>
      {#if list && online}
        <div class="fill" style="flex:1;min-height:0">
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
                    <div class="l2 {install.stage === 'failed' ? 'err' : ''}" style="white-space:normal" data-install-detail>{install.detail || "Nothing was installed."}</div>
                  {:else}
                    <div class="l2">
                      <div class="bar"><i style="width:{install.percent ?? 0}%"></i></div>
                      <div class="ell" style="margin-top:3px">{installLine()}</div>
                    </div>
                  {/if}
                </div>
                <div class="acts">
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
                        <span class="chip warn"><span class="dot warn"></span>{slot.running ? "Trial" : "Trial pending"}</span>
                      {:else if slot.running}
                        <span class="chip ok"><span class="dot ok"></span>Running</span>
                      {/if}
                      {#if fallback(slot)}<span class="chip neu">Fallback</span>
                      {:else if slot.default && !slot.trial}<span class="chip neu">Default</span>{/if}
                      {#if slot.pinned}<span class="chip neu">Pinned</span>{/if}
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
                      <button disabled={!!busy} class="btn sm pri" onclick={() => run("confirm", "board.slots.confirm", { slot: slot.id })}>Confirm</button>
                      <button disabled={!!busy} class="btn sm" onclick={() => run("rollback", "board.slots.rollback", { slot: slot.id })}>Roll back</button>
                    {/if}
                    {#if slot.pinned}
                      <button disabled={!!busy} class="btn sm" onclick={() => run("unpin", "board.slots.unpin", { slot: slot.id })}>Unpin</button>
                    {:else}
                      <button disabled={!!busy} class="btn sm" onclick={() => run("pin", "board.slots.pin", { slot: slot.id })}><Icon name="pin" />Pin</button>
                    {/if}
                    {#if !slot.running && !slot.trial && !list.trial_slot}
                      <button disabled={!!busy} class="btn sm" onclick={() => run("trial", "board.slots.trial", { slot: slot.id })}>Trial</button>
                    {/if}
                    {#if !slot.default && !slot.trial}
                      <button disabled={!!busy} class="btn sm" onclick={() => run("default", "board.slots.default", { slot: slot.id })}>Set default</button>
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
            · pinned &amp; default stay
          </div>

          <!-- Compact collapsible Last Boots disclosure tucked out of main space -->
          <details class="boots-disclosure" data-boots>
            <summary class="boots-toggle">
              <span class="up muted">Last boots</span>
              <span class="chip neu">{boots.length}</span>
            </summary>
            <div class="boots-body">
              {#each boots as boot (boot.n)}
                <div class="boot-row mono">
                  <span class="faint">{boot.time}</span>
                  <span>{boot.slot}</span>
                  <span class="muted ell">{boot.outcome}{boot.reset ? ` · ${boot.reset}` : ""}</span>
                </div>
              {:else}
                <div class="faint" style="padding:6px 10px;font-size:11px">No boot history reported yet.</div>
              {/each}
            </div>
          </details>
        </div>
      {:else if reading}
        <div class="pb"><Skel rows={4} row="" style="height:34px" /></div>
      {:else}
        <div class="empty-box"><div>{unread || "This board does not expose A/B OS slots."}</div></div>
      {/if}
    </section>

    <!-- Right Column: Capability-Driven Dock (Logs, Hardware + 3D IMU, Files, Camera, Terminal) -->
    <section class="panel fill" style="min-height:0" data-panel="dock">
      <div class="tabbar">
        <button type="button" class:on={tab === "logs"} onclick={() => (tab = "logs")}><Icon name="log" />Logs</button>
        <button type="button" class:on={tab === "hardware"} onclick={() => (tab = "hardware")}><Icon name="activity" />Hardware</button>
        <button type="button" class:on={tab === "files"} onclick={() => (tab = "files")}><Icon name="folder" />Files</button>
        {#if cameras.length > 0}
          <button type="button" class:on={tab === "camera"} onclick={() => (tab = "camera")}><Icon name="camera" />Camera</button>
        {/if}
        <button type="button" class:on={tab === "term"} onclick={() => (tab = "term")}><Icon name="terminal" />Terminal</button>
      </div>

      <div class="panes">
        {#if tab === "logs"}
          <div class="pane" style="display:flex">
            <div class="subbar">
              <div class="seg">
                <button type="button" class:on={logFilter === "all"} onclick={() => (logFilter = "all")}>All ({logRows.length})</button>
                <button type="button" class:on={logFilter === "warn"} onclick={() => (logFilter = "warn")}>Warnings &amp; Errors</button>
              </div>
              {#if rawLogs.length === 0 && online}
                <span class="chip neu">Activity &amp; health</span>
              {/if}
              <span class="sp"></span>
              <button
                type="button"
                class="btn sm quiet"
                disabled={logRows.length === 0}
                onclick={() => copyText("logs", logRows.map((l) => `${l.time} [${l.level}] ${l.text}`).join("\n"))}
              >
                {copied === "logs" ? "Copied" : "Copy"}
              </button>
            </div>
            {#if clockUnset}
              <div class="note info" style="margin:6px 10px 0" data-clock-unset>Board clock not set: times count from the board's start.</div>
            {/if}
            <div class="pb lines" style="flex:1;min-height:0">
              {#each logRows as row (row.key)}
                <div class="ln" data-result={row.isResult ? row.level : undefined}>
                  <span class="t">{row.time}</span>
                  <span class="lv-{row.level}">{row.level}</span>
                  <span>{row.text}</span>
                </div>
              {:else}
                <div class="empty-box" style="margin:0">{unread || "Waiting for board logs and activity…"}</div>
              {/each}
            </div>
          </div>
        {:else if tab === "hardware"}
          <div class="pane" style="display:flex">
            {#if !online}
              <div class="empty-box"><div>{unread}</div></div>
            {:else}
              <HardwareCharts boardId={id} hardware={board?.hardware ?? []} stale={Boolean(stale)} />
            {/if}
          </div>
        {:else if tab === "files"}
          <div class="pane" style="display:flex" data-panel-files>
            {#if !online}
              <div class="empty-box"><div>{unread}</div></div>
            {:else if filesOffered === false}
              <div class="empty-box"><div>This board does not expose Orion file roots.</div></div>
            {:else}
              <div class="subbar">
                {#each fileRoots as r (r.name)}
                  <button type="button" class="btn sm {activeRoot === r.name ? 'pri' : 'quiet'}" onclick={() => { selectedFile = null; filePreview = null; void loadDir(r.name, ""); }}>
                    {r.name}
                  </button>
                {/each}
                {#if activeDir}
                  <button
                    type="button"
                    class="btn sm quiet"
                    onclick={() => {
                      const up = activeDir.split("/").slice(0, -1).join("/");
                      selectedFile = null;
                      filePreview = null;
                      void loadDir(activeRoot, up);
                    }}
                  >
                    ↑ Up
                  </button>
                {/if}
                <span class="mono faint ell">/{activeRoot}{activeDir ? `/${activeDir}` : ""}</span>
                <span class="sp"></span>
                <button type="button" class="btn sm" onclick={backupFiles}><Icon name="download" />Backup</button>
                <button type="button" class="btn sm quiet" onclick={() => loadRoots()}><Icon name="retry" /></button>
              </div>
              {#if filesMsg}
                <div class="note info" style="margin:6px 10px 0" data-files-msg>{filesMsg}</div>
              {/if}
              <div class="files-split">
                <!-- Left: Directory Tree -->
                <div class="files-tree">
                  {#if filesLoading && fileEntries.length === 0}
                    <div style="padding:10px"><Skel rows={5} row="" style="height:20px" /></div>
                  {:else}
                    {#each fileEntries as entry (entry.path)}
                      <button
                        type="button"
                        class="file-item"
                        class:sel={selectedFile?.path === entry.path}
                        data-file-entry={entry.name}
                        data-file-kind={entry.kind}
                        onclick={() => inspectFile(entry)}
                      >
                        <Icon name={entry.kind === "dir" ? "folder" : "file"} />
                        <span class="ell">{entry.name}{entry.kind === "dir" ? "/" : ""}</span>
                        {#if entry.kind === "file"}<span class="faint mono">{size(entry.size)}</span>{/if}
                      </button>
                    {:else}
                      <div class="faint" style="padding:12px;font-size:11px">Empty directory.</div>
                    {/each}
                  {/if}
                </div>
                <!-- Right: File Inspector -->
                <div class="files-inspector">
                  {#if selectedFile}
                    <div class="insp-head">
                      <b class="ell">{selectedFile.name}</b>
                      <span class="chip neu mono">{size(selectedFile.size)}</span>
                      {#if !activeRootWritable}<span class="chip neu">Read-only</span>{/if}
                      <span class="sp"></span>
                      <button type="button" class="btn sm" onclick={downloadFile}><Icon name="download" />Download</button>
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
                    {:else if filePreview.binary}
                      <div class="empty-box"><div>Binary file ({size(selectedFile.size)}). Use Download to inspect locally.</div></div>
                    {:else if editMode}
                      <textarea class="file-editor mono" data-file-editor bind:value={editText}></textarea>
                    {:else}
                      <pre class="file-pre mono" data-file-preview>{filePreview.text}</pre>
                    {/if}
                  {:else}
                    <div class="empty-box">
                      <Icon name="file" sm={false} />
                      <div>Select a file from the tree to inspect, edit, or download.</div>
                    </div>
                  {/if}
                </div>
              </div>
            {/if}
          </div>
        {:else if tab === "camera"}
          <div class="pane" style="display:flex" data-panel-camera>
            {#if !online || !activeCamera}
              <div class="empty-box"><div>{unread || "No camera streams published."}</div></div>
            {:else}
              <div class="subbar">
                <span class="chip {camStatus === 'live' ? 'ok' : camStatus === 'error' ? 'err' : 'info'}">
                  <span class="dot {camStatus === 'live' ? 'ok pulse' : camStatus === 'error' ? 'err' : 'info'}"></span>
                  {camPaused ? "Paused" : camStatus === "live" ? "Live" : camStatus === "error" ? "Error" : "Waiting"}
                </span>
                <span class="mono faint ell">{activeCamera.name}</span>
                <span class="sp"></span>
                {#if cameras.length > 1}
                  {#each cameras as cam (cam.id)}
                    <button type="button" class="btn sm {activeCamera.id === cam.id ? 'pri' : 'quiet'}" onclick={() => { selectedCameraId = cam.id; camSrc = null; }}>{cam.name}</button>
                  {/each}
                {/if}
                <button type="button" class="btn sm quiet" onclick={() => (camPaused = !camPaused)}>{camPaused ? "Resume" : "Pause"}</button>
              </div>
              <div class="cam-stage">
                {#if camSrc}
                  <img class="cam-img" src={camSrc} alt="Camera feed from {activeCamera.name}" />
                {:else}
                  <div class="empty-box"><div>Waiting for live camera frame…</div></div>
                {/if}
              </div>
            {/if}
          </div>
        {:else}
          <div class="pane" style="display:flex">
            <TerminalPane {id} boardName={nameOf(device)} {online} allowPopout={true} />
          </div>
        {/if}
      </div>
    </section>
    {/if}
  </Page>
{/if}

<style>
  .ws-bar {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 3px;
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
    transition: background 120ms ease, color 120ms ease, border-color 120ms ease;
  }
  .ws-tab:hover {
    color: var(--fg);
    background: var(--glass-hover);
  }
  .ws-tab.on {
    color: var(--accent-text);
    background: var(--accent-tint);
    border-color: var(--accent);
    font-weight: 600;
  }
  .ws-kbd {
    font-size: 9.5px;
    opacity: 0.6;
    padding: 0 4px;
    border-radius: 3px;
    border: 1px solid var(--glass-border-strong);
  }
  .board-meta {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 5px 12px;
    border-top: 1px solid var(--hairline);
    font-size: 11px;
    min-height: 32px;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    background: var(--inset);
  }
  .meta-item {
    display: inline-flex;
    align-items: center;
    gap: 5px;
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
  .boots-disclosure {
    border-top: 1px solid var(--hairline);
    background: var(--inset);
    flex: none;
  }
  .boots-toggle {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    cursor: pointer;
    list-style: none;
  }
  .boots-body {
    max-height: 120px;
    overflow-y: auto;
    border-top: 1px solid var(--hairline);
  }
  .boot-row {
    display: grid;
    grid-template-columns: 74px 72px minmax(0, 1fr);
    gap: 8px;
    padding: 4px 12px;
    font-size: 10.5px;
    border-bottom: 1px solid var(--hairline);
  }
  .files-split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(160px, 0.44fr) minmax(0, 1fr);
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
    cursor: default;
  }
  .file-item:hover {
    background: var(--glass-hover);
  }
  .file-item.sel {
    background: var(--accent-tint);
    color: var(--accent-text);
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
  .cam-stage {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 8px;
    background: var(--inset);
    overflow: hidden;
  }
  .cam-img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    border-radius: 4px;
    border: 1px solid var(--hairline);
  }
</style>
