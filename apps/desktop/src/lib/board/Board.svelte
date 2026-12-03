<script lang="ts">
  // The board page (docs/mockups/board.html): readings across the top, slots on the left, and a
  // dock of logs, hardware, files and terminal on the right. Everything on it is what the board
  // reports through Orion; the page reads the topic `board:<id>` while it is shown.
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Spark from "../ui/Spark.svelte";
  import Skel from "../ui/Skel.svelte";
  import { call } from "../api/client";
  import { app, breadcrumb, inventory, scan, topic } from "../stores/app.svelte";
  import { clock, dayTime, size } from "../ui/format";
  import { kindOf, nameOf, reachedBy, stateOf } from "../devices/state";
  import type { BoardCamera, BoardDevice, BoardReading, BoardView, Slot } from "./types";

  let { id }: { id: string } = $props();

  const device = $derived(inventory().devices.find((d) => d.id === id));
  const board = $derived(topic<BoardView>(`board:${id}`));
  const links = $derived(scan()?.links ?? []);
  const online = $derived(device?.presence === "online");
  const known = $derived(device !== undefined);

  // The core reads the board only while a page asks for it: ask now, and keep asking.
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

  // ----- top bar ---------------------------------------------------------------------------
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
  // What the board offers to run: the methods its devices describe. `undefined` until it is read.
  const offered = $derived(online && board?.actions ? board.actions : undefined);
  // The top bar has a place for two controls, always there as the mockup draws them. Each one can be
  // pressed when the board is online and lists it as a short action, and is off, with its reason in
  // words, when it does not.
  // Locate: the board's own locate, when it offers one (Lemnos designs the board side).
  const locate = $derived(offered?.find((a) => a.name === "locate" && a.direct));
  // Reboot is the restart a device of the board serves (Lemnos `system.reboot/1`).
  const reboot = $derived(offered?.find((a) => a.name === "system.reboot.reboot" && a.direct));
  /** Why a control in the top bar is off, in words; empty while the board is not read. */
  const missing = $derived.by(() => {
    if (!offered) return online && board?.actions_error ? "Atlas could not read what this board offers." : "";
    const names = [locate ? "" : "locate", reboot ? "" : "reboot"].filter(Boolean);
    return names.length > 0 ? `This board doesn't offer ${names.join(" or ")}.` : "";
  });
  /** What the last call said, until the next one. A refusal carries the board's own words. */
  const said = $derived(board?.said);
  /** What was asked of this board and how it ended, newest first: kept in its history, so a
   *  result stays on the page (and in Recent events) after the moment it was said. */
  const results = $derived(
    inventory()
      .activity.filter((line) => line.device === id && (line.kind === "action" || line.kind === "action-failed"))
      .slice(0, 3),
  );
  /** The slot a refusal is about (a slot call is noted as "remove slot-4"): its words are shown
   *  in that slot's row too. Every result is also a lasting line of the log pane. */
  const refusedSlot = $derived(said && !said.ok ? (list?.slots.find((slot) => said.what.endsWith(` ${slot.id}`))?.id ?? "") : "");
  /** The board is online and its first read has not arrived: its panels show bars, not "none". */
  const reading = $derived(online && (board === undefined || (board.reach === "orion" && (board.hardware?.length ?? 0) === 0 && !board.slots)));
  /** A slot as the mockup names it: "Slot 4" heading a row or a chip, "slot 4" inside a sentence. An
   *  id a board gives that is not `slot-N` is shown as the board gives it. */
  const slotName = (slot: string, heading = false) => {
    const n = /^slot-(\d+)$/.exec(slot);
    return n ? `${heading ? "Slot" : "slot"} ${n[1]}` : slot;
  };

  let busy = $state("");
  async function run(what: string, name: string, args: Record<string, unknown>) {
    if (busy) return;
    busy = what;
    breadcrumb(`${name} on ${id}`);
    try {
      await call(name, { id, ...args });
    } catch {
      // The refusal is on the page already (the topic's `said`), and in the app's log.
    } finally {
      busy = "";
    }
  }

  // ----- readings --------------------------------------------------------------------------
  type Tile = {
    key: string;
    name: string;
    label: string;
    valueText: string;
    unitText: string;
    footText: string;
    history: number[];
    over: boolean;
    reading?: BoardReading;
  };
  /** A value as the mockup writes it: one decimal ("52.4", "4.1"), whole from 100 and for a percent. */
  const number = (value: number, unit: string | null = null) => (Math.abs(value) >= 100 || unit === "%" ? value.toFixed(0) : value.toFixed(1));
  const short = (value: number) => String(Number(value.toPrecision(4)));
  /** A unit as a person writes it: the board's "m/s^2" is "m/s²". */
  const unitOf = (unit: string | null) => (unit ?? "").replace(/\^2\b/g, "²").replace(/\^3\b/g, "³");
  /** Human-readable uptime from seconds (e.g. "2h 12m", "3d 4h", "45s"). */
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
  /** Two facts about a scalar reading (the mockup's "max 58 · limit 85"): the highest it read in
   *  the shown history, and its limit, or else its range, or else the device it comes from. */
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

    // Synthesize mockup-faithful CPU % and Memory GB tiles when `system.stats/1` is present.
    let cpuTile: Tile | undefined;
    let memTile: Tile | undefined;
    if (statsDev) {
      const cpu = statVal("cpu_busy");
      const load1 = statVal("load_1m");
      const up = statVal("uptime_s");
      if (cpu && cpu.number !== null) {
        // Lemnos system-stats reports `cpu_busy` as 0..1 (Unit::One, exponent -3); accept 0..100 too.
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
        if (dev === statsDev && reading.name === "uptime_s" && cpuTile) continue;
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
      reading: raw.reading,
    });
    // Lead with CPU (when system.stats/1 is present), temperature, Memory (when present), power,
    // and current, taking one of each first so a second thermometer does not crowd out the rest.
    const out: Tile[] = [];
    const used = new Set<RawTile>();
    const pick = (name: string, units: string[]) =>
      all.find((t) => !used.has(t) && t.reading.name === name) ??
      all.find((t) => !used.has(t) && t.reading.unit !== null && units.includes(t.reading.unit));
    if (cpuTile) out.push(cpuTile);
    const temp = pick("temperature", ["°C", "C"]);
    if (temp) {
      used.add(temp);
      out.push(toTile(temp));
    }
    if (memTile) out.push(memTile);
    for (const found of [pick("power", ["W"]), pick("current", ["A"])]) {
      if (found && out.length < 5) {
        used.add(found);
        out.push(toTile(found));
      }
    }
    for (const raw of all) {
      if (out.length >= 5) break;
      if (!used.has(raw)) out.push(toTile(raw));
    }
    return out;
  });
  const stale = $derived(board?.connection && !board.connection.live ? board.connection : undefined);
  const boardHealth = $derived(board?.health);
  let copied = $state("");
  async function copyText(label: string, value: string) {
    try {
      await navigator.clipboard.writeText(value);
      copied = label;
      setTimeout(() => {
        if (copied === label) copied = "";
      }, 1500);
    } catch {
      // Clipboard may be unavailable in headless contexts.
    }
  }
  async function openAppUrl(url: string) {
    breadcrumb(`open app url ${url}`);
    await call("board.open_url", { id, url }).catch(() => {});
  }
  /** What a device reads, for the Hardware tab: its values, and its controls' values. An action
   * has no value, and a control that reports none is a setting, not a reading: neither is listed.
   * A value the board describes and has not published yet reads "—". */
  function reads(dev: BoardDevice): string {
    const shown = dev.readings.filter((r) => r.item !== "action" && !(r.item === "control" && r.number === null && r.text === null));
    if (shown.length === 0) return "reads nothing";
    return shown
      .map((r) => `${r.name.replaceAll("_", " ")} ${r.number !== null ? number(r.number, r.unit) : (r.text ?? "—")}${r.unit && (r.number !== null || r.text !== null) ? ` ${unitOf(r.unit)}` : ""}`)
      .join(" · ");
  }
  // "updated 0.5 s ago" in tenths: the app's clock moves once a second, so this page keeps its own
  // while it is shown.
  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 100);
    return () => clearInterval(timer);
  });
  const updated = $derived(board ? Math.max(0, (now - board.read_ms) / 1000).toFixed(1) : "0.0");

  // ----- slots -----------------------------------------------------------------------------
  let removing = $state("");
  const install = $derived(board?.install);
  const installing = $derived(install !== undefined && !install.final);
  $effect(() => {
    // An install that ended well is in the list now: its line has nothing left to say.
    if (install?.stage === "done") void call("board.slots.install.dismiss", { id }).catch(() => {});
  });
  const STAGE: Record<string, string> = {
    preparing: "Preparing",
    waiting: "Waiting for the board",
    sending: "Writing",
    installing: "Installing",
    unknown: "Checking",
    failed: "Failed",
    cancelled: "Cancelled",
    done: "Installed",
  };
  function installLine(): string {
    if (!install) return "";
    if (install.busy) return install.busy;
    if (install.stage === "sending" && install.sent !== null && install.total !== null)
      return `${Math.round(install.percent ?? 0)}% · ${size(install.sent)} of ${size(install.total)} · ordinary update`;
    if (install.percent !== null) return `${Math.round(install.percent)}% · ${install.detail}`;
    return install.detail;
  }
  function slotDetail(slot: Slot): string {
    if (slot.trial && slot.running) return `Not confirmed. Falls back to ${list?.default ? slotName(list.default) : "the default"}.`;
    if (slot.trial) return "Trial boot asked for. The board restarts into it.";
    if (slot.failed) return `Did not boot (${slot.failures} ${slot.failures === 1 ? "failure" : "failures"}).`;
    if (slot.running && slot.default) return `Running now. ${size(slot.size)} · ${slot.signed}.`;
    if (slot.running) return `Running now, not the default. ${size(slot.size)}.`;
    if (slot.default && list?.trial_slot) return "The default. The board falls back to it if the trial does not hold.";
    if (slot.default) return "Default at the next boot.";
    if (slot.pinned) return "Never removed by keep-last-N.";
    if (slot.previous) return `Previous default. Kept by keep-last-${list?.keep ?? ""}.`;
    return `${size(slot.size)} · ${slot.signed}`;
  }
  /** While a trial runs, the default is what the board falls back to. */
  const fallback = (slot: Slot) => slot.default && !slot.running && !slot.trial && Boolean(list?.trial_slot);
  const removable = (slot: Slot) => !slot.running && !slot.default && !slot.trial && !slot.pinned && (list?.slots.length ?? 0) > 1;
  const keeps = $derived([...new Set([1, 2, 3, 4, 5, 6, 7, 8, 9, list?.keep ?? 3])].filter((n) => n > 0).sort((a, b) => a - b));
  /** Last boots is the board's own boot history (Lemnos keeps the last 16), newest first. */
  type Boot = { time: string; slot: string; words: string };
  const OUTCOME: Record<string, string> = {
    "on-trial": "trial started, waiting for confirm",
    confirmed: "trial confirmed as default",
    "fell-back": "trial not confirmed, rolled back",
    unknown: "booted",
  };
  const bootsRead = $derived(board?.slots?.state === "ok" ? board.slots : undefined);
  const boots = $derived(
    [...(bootsRead?.boots ?? [])].reverse().map((entry): Boot => {
      const ms = Date.parse(entry.utc);
      const time = Number.isNaN(ms) || ms < 946_684_800_000 ? "clock not set" : dayTime(ms, app.now);
      const asked = entry.requested.startsWith("by:") ? `, restart asked by ${entry.requested.slice(3)}` : "";
      const reset = entry.reset && entry.reset !== "none" && entry.reset !== "-" ? ` (reset: ${entry.reset})` : "";
      return { time, slot: slotName(entry.slot), words: `${OUTCOME[entry.outcome] ?? entry.outcome}${asked}${reset}` };
    }),
  );

  // ----- dock ------------------------------------------------------------------------------
  type Tab = "logs" | "hardware" | "files" | "term" | "camera";
  let tab = $state<Tab>("logs");
  const cameras = $derived<BoardCamera[]>(board?.cameras ?? []);
  const TABS = $derived<[Tab, string][]>([
    ["logs", "Logs"],
    ["hardware", "Hardware"],
    ["files", "Files"],
    ["term", "Terminal"],
    ...(cameras.length > 0 ? ([["camera", "Camera"]] as [Tab, string][]) : []),
  ]);

  // ----- camera preview (F4) ---------------------------------------------------------------
  let selectedCameraId = $state("");
  const activeCamera = $derived(cameras.find((c) => c.id === selectedCameraId) ?? cameras[0]);
  let camPaused = $state(false);
  let camSrc = $state<string | null>(null);
  let camStatus = $state<"waiting" | "live" | "reconnecting" | "error">("waiting");
  let camDetail = $state("");
  let camFrames = $state(0);
  let camNonce = $state(0);

  $effect(() => {
    if (tab === "camera" && cameras.length === 0) tab = "logs";
  });

  $effect(() => {
    const cam = activeCamera;
    if (tab !== "camera" || !online || !cam || camPaused) return;
    if (cam.kind === "http") {
      camStatus = "waiting";
      camDetail = cam.url;
      camSrc = camNonce > 0 ? `${cam.url}${cam.url.includes("?") ? "&" : "?"}_r=${camNonce}` : cam.url;
      return;
    }
    let stopped = false;
    const pull = async () => {
      if (stopped) return;
      try {
        const reply = (await call("board.camera.frame", {
          id,
          topic: cam.topic,
          field: cam.field,
        })) as { mime: string; data_base64: string; bytes: number; at_ms: number } | null;
        if (stopped) return;
        if (reply) {
          camSrc = `data:${reply.mime};base64,${reply.data_base64}`;
          camStatus = "live";
          camFrames += 1;
          camDetail = `${reply.mime.replace("image/", "").toUpperCase()} · ${fileSize(reply.bytes)}`;
        } else {
          camStatus = "waiting";
          camDetail = `waiting for frames on ${cam.topic}`;
        }
      } catch (error) {
        if (!stopped) {
          camStatus = "error";
          camDetail = words(error);
        }
      }
    };
    void pull();
    const timer = setInterval(pull, 250);
    return () => {
      stopped = true;
      clearInterval(timer);
    };
  });
  /** `+0:04:12`: hours, minutes and seconds since the board started. */
  const sinceBoot = (ms: number) => {
    const s = Math.floor(ms / 1000);
    return `+${Math.floor(s / 3600)}:${String(Math.floor(s / 60) % 60).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
  };
  const logs = $derived(
    (board?.logs ?? []).map((line) => {
      const level = /^\s*(warn|warning)\b/i.test(line.text) ? "warn" : /^\s*(err|error|fail)/i.test(line.text) ? "err" : "info";
      // A line has a wall time once the board's clock is set; until then it counts from the board's start,
      // and the pane says so once above the lines (never a 1970 or 2000 date).
      const time = line.wall_ms !== null ? clock(line.wall_ms) : sinceBoot(line.boot_ms);
      // A line that starts with its level has it in the level column, once.
      return { time, level, text: line.text.replace(/^\s*(info|warn|warning|err|error)\s*:\s*/i, "") };
    }),
  );
  // ----- terminal -----------------------------------------------------------------------------
  // A shell on the board, opened by a person and closed by one. Output is read on a timer while it is
  // open, from the byte the page has; what the board refuses is said in its own words.
  let tid = $state<number | null>(null);
  let shownText = $state("");
  let termEnded = $state<string | null>(null);
  let termWords = $state("");
  let typed = $state("");
  let offset = 0;
  /** Terminal escape sequences (colours, cursor moves) are not shown: the pane is plain text. */
  const plain = (text: string) =>
    text.replace(/\x1b\][^\x07]*\x07/g, "").replace(/\x1b\[[0-?]*[ -/]*[@-~]/g, "").replace(/\r/g, "");
  const words = (error: unknown) => (typeof error === "string" ? error : error instanceof Error ? error.message : String(error));

  async function openTerminal() {
    termWords = "";
    termEnded = null;
    shownText = "";
    offset = 0;
    try {
      const reply = (await call("board.terminal.open", { id, cols: 100, rows: 24 })) as { tid: number };
      tid = reply.tid;
    } catch (error) {
      termWords = words(error);
    }
  }

  async function closeTerminal() {
    if (tid !== null) void call("board.terminal.close", { tid }).catch(() => {});
    tid = null;
    termEnded = null;
  }

  function typeKey(event: KeyboardEvent) {
    if (tid === null) return;
    if (event.key === "Enter") {
      const text = typed;
      typed = "";
      void call("board.terminal.send", { tid, text: text + "\n" }).catch((error) => (termEnded = words(error)));
    } else if (event.ctrlKey && event.key.toLowerCase() === "c") {
      void call("board.terminal.send", { tid, text: "\u0003" }).catch(() => {});
    }
  }

  // While a terminal is open, its output is read every 150 ms until the shell ends. Leaving the tab or
  // the page closes it (the cleanup), so no shell outlives the view a person is looking at.
  $effect(() => {
    const open = tid;
    if (open === null) return;
    let stopped = false;
    const pull = async () => {
      if (stopped) return;
      try {
        const reply = (await call("board.terminal.read", { tid: open, from: offset })) as { data: string; next: number; ended: string | null };
        offset = reply.next;
        if (reply.data) shownText = (shownText + plain(reply.data)).slice(-20000);
        if (reply.ended) {
          termEnded = reply.ended;
          stopped = true;
        }
      } catch (error) {
        termEnded = words(error);
        stopped = true;
      }
    };
    void pull();
    const timer = setInterval(pull, 150);
    return () => {
      stopped = true;
      clearInterval(timer);
      void call("board.terminal.close", { tid: open }).catch(() => {});
    };
  });

  // ----- files & backup -----------------------------------------------------------------------
  type FileRoot = { name: string; writable: boolean };
  type FileEntry = { name: string; kind: "file" | "dir" | "link" | "other"; size: number; mtime: number; too_long: boolean };
  type OpenFile = { root: string; path: string; writable: boolean; text: string; saved: string };
  let filesState = $state<"idle" | "loading" | "offered" | "not-offered" | "error">("idle");
  let fileRoots = $state<FileRoot[]>([]);
  let fileRoot = $state<string | null>(null);
  let filePath = $state("");
  let fileEntries = $state<FileEntry[]>([]);
  let selectedFile = $state<string | null>(null);
  let openFile = $state<OpenFile | null>(null);
  let filesBusy = $state("");
  let filesNote = $state<{ ok: boolean; text: string; folder?: string } | null>(null);
  let lastBackup = $state<string | null>(null);
  const FILES_COLS = "grid-template-columns:minmax(0,1fr) 84px 72px";
  const joinRel = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);
  const rootWritable = (name: string | null) => fileRoots.some((r) => r.name === name && r.writable);
  const fileSize = (bytes: number) =>
    bytes < 1024 ? `${bytes} B` : bytes < 1024 * 1024 ? `${(bytes / 1024).toFixed(1)} KB` : `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  const fileMtime = (secs: number) => (secs > 0 ? clock(secs * 1000) : "·");

  async function loadRoots() {
    filesState = "loading";
    filesNote = null;
    try {
      const reply = (await call("board.files.roots", { id })) as { offered: boolean; roots: FileRoot[] };
      if (!reply.offered) {
        fileRoots = [];
        filesState = "not-offered";
        return;
      }
      fileRoots = reply.roots;
      filesState = "offered";
    } catch (error) {
      filesNote = { ok: false, text: words(error) };
      filesState = "error";
    }
  }

  async function listDir(root: string, path: string) {
    filesBusy = "loading";
    filesNote = null;
    try {
      const reply = (await call("board.files.list", { id, root, path })) as { entries: FileEntry[] };
      fileRoot = root;
      filePath = path;
      fileEntries = reply.entries;
      selectedFile = null;
      openFile = null;
    } catch (error) {
      filesNote = { ok: false, text: words(error) };
    } finally {
      filesBusy = "";
    }
  }

  function goUp() {
    if (fileRoot === null) return;
    if (!filePath) {
      fileRoot = null;
      fileEntries = [];
      selectedFile = null;
      openFile = null;
      filesNote = null;
      return;
    }
    const idx = filePath.lastIndexOf("/");
    void listDir(fileRoot, idx < 0 ? "" : filePath.slice(0, idx));
  }

  async function clickEntry(entry: FileEntry) {
    if (fileRoot === null || filesBusy) return;
    const rel = joinRel(filePath, entry.name);
    if (entry.kind === "dir") {
      await listDir(fileRoot, rel);
      return;
    }
    if (entry.kind !== "file") return;
    selectedFile = rel;
    filesBusy = "loading";
    filesNote = null;
    try {
      const reply = (await call("board.files.read", { id, root: fileRoot, path: rel })) as { text: string };
      openFile = { root: fileRoot, path: rel, writable: rootWritable(fileRoot), text: reply.text, saved: reply.text };
    } catch (error) {
      filesNote = { ok: false, text: words(error) };
    } finally {
      filesBusy = "";
    }
  }

  async function saveFile() {
    if (!openFile || !openFile.writable || filesBusy) return;
    const current = openFile;
    filesBusy = "saving";
    filesNote = null;
    try {
      await call("board.files.write", { id, root: current.root, path: current.path, text: current.text });
      openFile = { ...current, saved: current.text };
      filesNote = { ok: true, text: `Saved ${current.root}/${current.path}.` };
    } catch (error) {
      filesNote = { ok: false, text: words(error) };
    } finally {
      filesBusy = "";
    }
  }

  async function downloadFile(root: string, path: string) {
    if (filesBusy) return;
    filesBusy = "downloading";
    filesNote = null;
    try {
      const reply = (await call("board.files.download", { id, root, path })) as { path: string; bytes: number };
      filesNote = { ok: true, text: `Downloaded ${fileSize(reply.bytes)} to ${reply.path}`, folder: reply.path };
    } catch (error) {
      filesNote = { ok: false, text: words(error) };
    } finally {
      filesBusy = "";
    }
  }

  async function backupFiles() {
    if (filesBusy) return;
    filesBusy = "backing up";
    filesNote = null;
    try {
      const reply = (await call("board.files.backup", { id })) as { path: string; files: number; total_bytes: number };
      lastBackup = reply.path;
      filesNote = {
        ok: true,
        text: `Backed up ${reply.files} ${reply.files === 1 ? "file" : "files"} (${fileSize(reply.total_bytes)}) to ${reply.path}`,
        folder: reply.path,
      };
    } catch (error) {
      filesNote = { ok: false, text: words(error) };
    } finally {
      filesBusy = "";
    }
  }

  async function restoreBackup() {
    if (!lastBackup || filesBusy) return;
    filesBusy = "restoring";
    filesNote = null;
    try {
      const reply = (await call("board.files.restore", { id, path: lastBackup })) as { files: number; total_bytes: number };
      if (fileRoot !== null) {
        const listed = (await call("board.files.list", { id, root: fileRoot, path: filePath })) as { entries: FileEntry[] };
        fileEntries = listed.entries;
      }
      filesNote = {
        ok: true,
        text: `Restored ${reply.files} ${reply.files === 1 ? "file" : "files"} (${fileSize(reply.total_bytes)}).`,
      };
    } catch (error) {
      filesNote = { ok: false, text: words(error) };
    } finally {
      filesBusy = "";
    }
  }

  $effect(() => {
    void id;
    if (!online) {
      filesState = "idle";
      fileRoot = null;
      filePath = "";
      fileEntries = [];
      selectedFile = null;
      openFile = null;
      return;
    }
    if (tab === "files" && filesState === "idle") {
      void loadRoots();
    }
  });

  const hardware = $derived(board?.hardware ?? []);
  const HW = "grid-template-columns:minmax(0,1.2fr) 56px 96px minmax(0,1.6fr)";
  const BOOTS = "grid-template-columns:96px 52px minmax(0,1fr);min-height:22px;font-size:11px";

  /** Why there is nothing to read, in one line; empty when the board is read. */
  const unread = $derived.by(() => {
    if (!device) return "";
    if (!online) return `${nameOf(device)} is offline. Nothing is read until it answers again.`;
    if (!board) return "";
    if (board.reach === "none") return "This device is not reached through Orion, so there is nothing to read from it.";
    return "";
  });
</script>

<!-- A tile that is not read yet: a real tile's own lines, each a bar, so the panel is the height it will be. -->
{#snippet loadingTile()}
  <div class="tile" data-loading>
    <div class="lbl" style="position:relative">&nbsp;<div class="ph-skel" style="position:absolute;left:0;top:2px;width:48%"></div></div>
    <div class="val" style="position:relative">&nbsp;<div class="ph-skel" style="position:absolute;left:0;top:3px;width:66%;height:16px"></div></div>
    <div class="foot" style="position:relative">&nbsp;<div class="ph-skel" style="position:absolute;left:0;top:2px;width:80%"></div></div>
    <Spark values={[]} />
  </div>
{/snippet}

{#if !app.ready}
  <!-- Before the core's first answer nothing is known about this board, not even whether there is one. -->
  <Page title="Board" crumb="Devices /" grid="grid-template-rows:auto minmax(0,1fr); grid-template-columns:minmax(0,1fr) minmax(0,1fr);">
    <section class="panel" style="grid-column:1/-1" data-panel="readings">
      <div class="ph"><h2>Readings</h2></div>
      <div class="pb flush tiles">
        {#each { length: 5 } as _, i (i)}
          {@render loadingTile()}
        {/each}
      </div>
    </section>
    <section class="panel fill" style="min-height:0" data-panel="slots">
      <div class="ph"><h2>Slots</h2><span class="grow"></span><button class="btn sm pri" disabled><Icon name="plus" />Install…</button></div>
      <div class="pb flush"><Skel rows={3} row="slot tall" columns="" /></div>
    </section>
    <section class="panel dock" data-panel="dock">
      <!-- svelte-ignore a11y_label_has_associated_control -->
      <div class="tabbar">{#each TABS as [key, label] (key)}<label class:on={key === "logs"}>{label}</label>{/each}</div>
      <div class="pb"><Skel rows={4} row="" style="height:17px;display:flex;align-items:center" /></div>
    </section>
  </Page>
{:else if !device}
  <Page title="Board" crumb="Devices /" grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);">
    <section class="panel">
      <div class="pb" style="display:flex;min-height:0;padding:0">
        <div class="empty-box"><div>Atlas has no record of this board.</div><a class="btn" href="#/devices">All devices</a></div>
      </div>
    </section>
  </Page>
{:else}
  <Page title={nameOf(device)} crumb="Devices /" grid="grid-template-rows:auto minmax(0,1fr); grid-template-columns:minmax(0,1fr) minmax(0,1fr);">
    {#snippet chips()}
      {#if word}<span class="chip {word.tone}"><span class="dot {word.dot}"></span>{word.word}</span>{/if}
      {#if online && runningSlot}
        <span class="chip {runningSlot.trial ? 'warn' : 'neu'}">{slotName(runningSlot.id, true)}{runningSlot.trial ? " · trial" : ""}</span>
      {/if}
      {#if kindOf(device)}<span class="chip neu">{kindOf(device)}</span>{/if}
      {#each reach as word (word)}
        {#if online}<span class="chip neu">{word}</span>{:else}<span class="faint ell">last {word}</span>{/if}
      {/each}
    {/snippet}
    {#snippet actions()}
      {#if board?.busy}
        <span class="chip warn" data-board-busy><span class="dot warn"></span>The board is busy · trying again · {board.busy.for_s} s so far</span>
        <button class="btn" data-busy-stop onclick={() => call("board.busy.stop", { id }).catch(() => {})}>Stop</button>
      {/if}
      {#if missing}<span class="faint" data-not-offered>{missing}</span>{/if}
      <button class="btn" class:dis={!locate} disabled={!locate || !!busy} onclick={() => locate && run("locate", "board.action", { action: locate.name })}><Icon name="locate" />Locate</button>
      <button class="btn" class:dis={!reboot} disabled={!reboot || !!busy} onclick={() => reboot && run("reboot", "board.action", { action: reboot.name })}><Icon name="power" />Reboot</button>
    {/snippet}

    <section class="panel" style="grid-column:1/-1" data-panel="readings">
      <div class="ph">
        <h2>Readings</h2>
        {#if !online}<span class="kicker">offline · nothing is read until it answers again</span>
        {:else if stale}<span class="kicker ell" data-stale>{stale.reason}</span>
        {:else if tiles.length > 0}<span class="kicker">live · last 60 s</span>{/if}
        <span class="grow"></span>
        {#if stale && online}
          <span class="chip warn" style="flex:none"><span class="dot warn"></span>Not answering · shown as last read</span>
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
          <!-- Only what the board reports: a board with fewer readings has fewer tiles, never a
               nameless one. -->
        </div>
      {:else if online && reading}
        <!-- Not read yet: bars. (states.html, Reading tile.) -->
        <div class="pb flush tiles" data-tiles="loading">
          {#each { length: 5 } as _, i (i)}{@render loadingTile()}{/each}
        </div>
      {:else}
        <!-- Nothing to show, offline or with no readings: one sentence where the tiles would be, in a
             box of exactly their height. -->
        <div class="pb flush" style="position:relative" data-tiles={online ? "none" : "offline"}>
          <div class="tiles" style="visibility:hidden">{@render loadingTile()}</div>
          <div class="empty-box" style="position:absolute;inset:0;margin:8px 10px;padding:8px">
            <div>{unread || "This board reports no readings."}</div>
          </div>
        </div>
      {/if}
      {#if device.ip || device.mdns_host || device.serial || (online && boardHealth && boardHealth.total_count > 0)}
        <div class="board-meta" data-board-info>
          {#if online && boardHealth && boardHealth.total_count > 0}
            {@const tone = boardHealth.status === "ok" ? "ok" : boardHealth.status === "degraded" ? "warn" : boardHealth.status === "faulted" ? "err" : "neu"}
            <span class="chip {tone}" data-board-health={boardHealth.status}>
              {#if tone !== "neu"}<span class="dot {tone}"></span>{/if}
              {#if boardHealth.status === "ok"}
                Health ok ({boardHealth.ok_count}/{boardHealth.total_count})
              {:else}
                {boardHealth.status === "faulted" ? "Faulted" : "Degraded"}: {boardHealth.issues.map((i) => i.device).slice(0, 2).join(", ")}
              {/if}
            </span>
          {/if}
          {#if device.ip}
            <span class="meta-item">
              <span class="faint">IP</span>
              <span class="mono" data-board-ip>{device.ip}</span>
              <button type="button" class="btn sm quiet meta-copy" onclick={() => device.ip && copyText("ip", device.ip)}>{copied === "ip" ? "Copied" : "Copy"}</button>
            </span>
          {/if}
          {#if device.mdns_host}
            <span class="meta-item ell">
              <span class="faint">mDNS</span>
              <span class="mono ell" data-board-mdns>{device.mdns_host}</span>
              <button type="button" class="btn sm quiet meta-copy" onclick={() => device.mdns_host && copyText("mdns", device.mdns_host)}>{copied === "mdns" ? "Copied" : "Copy"}</button>
            </span>
          {/if}
          {#if device.serial}
            <span class="meta-item ell">
              <span class="faint">Serial</span>
              <span class="mono faint ell" data-board-serial>{device.serial}</span>
            </span>
          {/if}
          <span class="grow"></span>
          {#if online && device.app_url}
            <button type="button" class="btn sm quiet" data-board-app-url={device.app_url} onclick={() => device.app_url && openAppUrl(device.app_url)}>
              Open app ({device.app_url.replace(/^https?:\/\//, "")})
            </button>
          {/if}
        </div>
      {/if}
    </section>

    <section class="panel fill" style="min-height:0" data-panel="slots">
      <div class="ph">
        <h2>Slots</h2>
        <!-- The row being written counts: it is kept once it is written (the mockup's "5 kept" with five rows). -->
        {#if list && online}<span class="chip neu">{list.slots.length + (installing ? 1 : 0)} kept</span>{/if}
        <span class="grow"></span>
        <!-- Always in its place; it can be pressed when the board's slots are read and nothing is being installed. -->
        <button class="btn sm pri" disabled={!list || !online || installing || !!busy} onclick={() => run("install", "board.slots.install", {})}><Icon name="plus" />Install…</button>
      </div>
      {#if list && online}
        <div class="fill" style="flex:1;min-height:0">
          <div class="rows" style="flex:0 1 auto">
            {#if install && install.stage !== "done"}
              <div class="slot tall {install.final ? '' : 'write'}" data-install={install.stage}>
                <div style="min-width:0">
                  <div class="l1">
                    <b class="ell">{install.title}</b>
                    <span class="chip {install.stage === 'failed' ? 'err' : install.final ? 'neu' : 'acc'}">
                      {#if !install.final}<span class="dot acc"></span>{:else if install.stage === "failed"}<span class="dot err"></span>{/if}{STAGE[install.stage]}
                    </span>
                  </div>
                  {#if install.final}
                    <!-- The reason in full: it wraps instead of being cut. -->
                    <div class="l2 {install.stage === 'failed' ? 'err' : ''}" style="white-space:normal;padding-bottom:4px" data-install-detail>{install.detail || "Nothing was installed."}</div>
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
                    <div class="l1">
                      <b>Remove {slotName(slot.id)}?</b>
                      {#if list.keep > 0 && list.slots.length > list.keep}<span class="chip err"><span class="dot err"></span>Over keep-last-{list.keep}</span>{/if}
                    </div>
                    <div class="l2">{slot.version} · this cannot be undone</div>
                  </div>
                  <div class="acts">
                    <button class="btn sm" onclick={() => (removing = "")}>Cancel</button>
                    <button
                      class="btn sm danger"
                      onclick={async () => {
                        await run("remove", "board.slots.remove", { slot: slot.id });
                        removing = "";
                      }}>Remove slot</button
                    >
                  </div>
                </div>
              {:else}
                <div class="slot tall {slot.trial ? 'trial' : slot.default && !fallback(slot) ? 'dflt' : ''}" data-slot={slot.id}>
                  <div style="min-width:0">
                    <div class="l1">
                      <b class="ell">{slotName(slot.id, true)} · {slot.version}</b>
                      {#if slot.trial}
                        <span class="chip warn"><span class="dot warn"></span>{slot.running ? "Trial, running" : "Trial"}</span>
                      {:else if slot.running}
                        <span class="chip ok"><span class="dot ok"></span>Running</span>
                      {/if}
                      {#if fallback(slot)}<span class="chip neu">Fallback</span>
                      {:else if slot.default && !slot.trial}<span class="chip neu">Default</span>{/if}
                      {#if slot.previous && !slot.running && !list.trial_slot}<span class="chip neu">Fallback</span>{/if}
                      {#if slot.pinned}<span class="chip neu">Pinned</span>{/if}
                      {#if slot.failed}<span class="chip err"><span class="dot err"></span>Failed</span>{/if}
                    </div>
                    {#if refusedSlot === slot.id && said}
                      <!-- What the board answered to the last thing asked of this slot, in its own words. -->
                      <div class="l2 err" style="white-space:normal;padding-bottom:4px" data-refused>{said.what.replace(` ${slot.id}`, "")} refused: {said.words}</div>
                    {:else}
                      <div class="l2 {slot.failed ? 'err' : ''}">{slotDetail(slot)}</div>
                    {/if}
                  </div>
                  <div class="acts">
                    {#if slot.trial && slot.running}
                      <!-- The person decides: keep this trial as the default, or restart into the fallback. -->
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
            · pinned and default slots stay
          </div>
          <div class="subhead"><h2 class="up" style="margin:0;color:var(--fg-muted)">Last boots</h2></div>
          <div style="padding:2px 10px 4px" data-boots>
            {#each boots as boot, i (i)}
              <div class="tr dim {i > 1 ? 'more-s' : ''}" style={BOOTS}>
                <div class="faint">{boot.time || "·"}</div>
                <div>{boot.slot}</div>
                <div style="white-space:normal">{boot.words}</div>
              </div>
            {:else}
              <div class="tr dim" style="grid-template-columns:minmax(0,1fr);min-height:22px;font-size:11px">
                <div class="faint">{bootsRead?.boots_error ? `The boot history could not be read: ${bootsRead.boots_error}` : "The board reports no boots yet."}</div>
              </div>
            {/each}
          </div>
        </div>
      {:else if reading || (online && board?.reach !== "none" && !board?.slots)}
        <div class="pb flush" data-slots-state="unread"><Skel rows={3} row="slot tall" columns="" /></div>
      {:else if online && board?.slots?.state === "error"}
        <!-- A read that failed is a row that says so, with the board's words (states.html, Board row / Error). -->
        <div class="pb flush tbl" data-slots-state="error">
          <div class="tr errrow" style="grid-template-columns:minmax(0,1fr);min-height:44px">
            <div style="white-space:normal"><b>read failed</b> <span class="muted">The board's slots could not be read: {board.slots.error}</span></div>
          </div>
        </div>
      {:else}
        <div class="pb" style="display:flex;min-height:0;padding:0">
          <div class="empty-box" data-slots-state={board?.slots?.state ?? "unread"}>
            <div>
              {#if unread}{unread}
              {:else if board?.slots?.state === "none"}This board has no slots: it does not offer them. An Orion node without Lemnos is normal.
              {:else}This board did not report what it offers, so its slots are not known.{/if}
            </div>
          </div>
        </div>
      {/if}
    </section>

    <section class="panel dock" data-panel="dock">
      <div class="tabbar" role="tablist">
        {#each TABS as [key, label] (key)}
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_element_to_interactive_role, a11y_label_has_associated_control -->
          <label
            class:on={tab === key}
            role="tab"
            tabindex="0"
            aria-selected={tab === key}
            onclick={() => (tab = key)}
            onkeydown={(event) => {
              if (event.key === "Enter" || event.key === " ") tab = key;
            }}>{label}</label
          >
        {/each}
        <span class="grow" style="flex:1"></span>
      </div>
      <div class="panes">
        {#if tab === "logs"}
          <div class="pane pane-logs" style="display:flex">
            {#if reading}
              <div class="pb" style="flex:1" data-logs="loading"><Skel rows={4} row="" style="height:17px;display:flex;align-items:center" /></div>
            {:else if results.length > 0 || (logs.length > 0 && online)}
              <div class="pb lines" style="flex:1">
                {#each results as line (`${line.at_ms} ${line.message}`)}
                  <!-- What was asked of the board and how it ended, in full; it stays until newer results push it out. -->
                  <div class="ln" style="white-space:normal;overflow:visible" data-result={line.kind === "action" ? "ok" : "refused"}><span class="t">{clock(line.at_ms)}</span><span class="lv-{line.level === "err" ? "err" : "ok"}">{line.level === "err" ? "err" : "ok"}</span><span style="overflow:visible">{line.message}</span></div>
                {/each}
                {#if online && (board?.logs_missed ?? 0) > 0}
                  <!-- Lines the board logged that never reached Atlas are said, not silently skipped. -->
                  <div class="ln" style="white-space:normal" data-logs-missed><span class="t">·</span><span class="lv-warn">warn</span><span>{board?.logs_missed} {board?.logs_missed === 1 ? "line was" : "lines were"} lost before Atlas read them.</span></div>
                {/if}
                {#if online && (board?.logs ?? []).some((line) => line.wall_ms === null)}
                  <div class="faint" style="padding:2px 0 3px;font-size:11px" data-clock-unset>Board clock not set: times count from the board's start.</div>
                {/if}
                {#each online ? logs : [] as line, i (i)}
                  <div class="ln {i >= 10 ? 'more-s' : ''}"><span class="t">{line.time}</span><span class="lv-{line.level}">{line.level}</span><span>{line.text}</span></div>
                {/each}
              </div>
            {:else}
              <div class="empty-box"><div>{unread || "No log lines since this page opened."}</div></div>
            {/if}
          </div>
        {:else if tab === "hardware"}
          <div class="pane" style="display:flex">
            {#if reading}
              <div class="pb flush tbl" style="padding:0" data-hardware="loading"><Skel rows={4} columns={HW} cells={2} style="min-height:24px" /></div>
            {:else if hardware.length > 0 && online}
              <div class="pb flush tbl" style="padding:0;display:flex;flex-direction:column">
                <div class="tr h" style={HW}><div>Device</div><div>Bus</div><div>State</div><div>Reads</div></div>
                <div class="rows">
                  {#each hardware as dev (dev.name)}
                    <div class="tr" style="{HW};min-height:24px" data-device={dev.name}>
                      <div><b>{dev.shown.replace(/^lemnos\./, "")}</b> <span class="faint">{dev.kind ?? ""}</span></div>
                      <div class="muted">{dev.bus ?? "·"}</div>
                      <div>
                        {#if dev.state === "running"}<span class="chip ok"><span class="dot ok"></span>running</span>
                        {:else if dev.state === "retrying"}<span class="chip warn"><span class="dot warn"></span>retrying</span>
                        {:else if dev.state === "off"}<span class="chip off"><span class="dot off"></span>off</span>
                        {:else}<span class="faint">not reported</span>{/if}
                        {#if dev.state === "running" && dev.health && dev.health !== "ok" && dev.health !== "healthy"}
                          <span class="chip {dev.health === 'degraded' ? 'warn' : 'err'}" data-dev-health={dev.health}><span class="dot {dev.health === 'degraded' ? 'warn' : 'err'}"></span>{dev.health}</span>
                        {/if}
                        {#if dev.not_answering_for}<span class="chip warn" data-not-answering><span class="dot warn"></span>isn't answering yet, for {dev.not_answering_for}</span>{/if}
                      </div>
                      <!-- What it reads, or why it does not, in full: the line wraps instead of being cut. -->
                      <div class="faint" style="white-space:normal;padding:3px 0" data-reads>
                        {dev.state === "running" || dev.state === null ? reads(dev) : (dev.reason ?? "")}{#if dev.health_reason && dev.health_reason !== dev.reason} · {dev.health_reason}{/if}
                      </div>
                    </div>
                  {/each}
                </div>
              </div>
            {:else}
              <div class="empty-box"><div>{unread || "This board describes no hardware."}</div></div>
            {/if}
          </div>
        {:else if tab === "files"}
          <div class="pane pane-files" style="display:flex;flex-direction:column" data-panel-files>
            {#if !online}
              <div class="empty-box"><div>{unread}</div></div>
            {:else if filesState === "loading" || filesState === "idle"}
              <div class="pb flush tbl" style="padding:0" data-files="loading"><Skel rows={4} columns={FILES_COLS} cells={2} style="min-height:24px" /></div>
            {:else if filesState === "not-offered"}
              <div class="empty-box" data-not-offered="files">
                <div>This board doesn't offer files yet.</div>
              </div>
            {:else if filesState === "error"}
              <div class="empty-box" data-files="error">
                <div>{filesNote?.text || "Could not read files from this board."}</div>
                <button class="btn" onclick={loadRoots}>Retry</button>
              </div>
            {:else}
              <div class="ph" style="height:26px">
                <span class="mono faint" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap" data-files-path>
                  {openFile ? `${openFile.root}/${openFile.path}` : fileRoot ? `${fileRoot}/${filePath ? `${filePath}/` : ""}` : "roots/"}
                </span>
                <span class="grow"></span>
                {#if openFile}
                  {#if openFile.writable}
                    <button class="btn sm pri" data-file-save disabled={!!filesBusy || openFile.text === openFile.saved} onclick={saveFile}>
                      {filesBusy === "saving" ? "Saving…" : "Save"}
                    </button>
                  {:else}
                    <span class="faint" style="font-size:10.5px" data-file-ro>read-only</span>
                  {/if}
                  <button class="btn sm" data-file-download disabled={!!filesBusy} onclick={() => openFile && downloadFile(openFile.root, openFile.path)}>
                    Download
                  </button>
                  <button class="btn sm" data-file-close disabled={!!filesBusy} onclick={() => (openFile = null)}>Close</button>
                {:else}
                  {#if fileRoot !== null}
                    <button class="btn sm" data-files-up disabled={!!filesBusy} onclick={goUp}>Up</button>
                  {/if}
                  {#if selectedFile !== null && fileRoot !== null}
                    <button class="btn sm" data-file-download disabled={!!filesBusy} onclick={() => fileRoot && selectedFile && downloadFile(fileRoot, selectedFile)}>
                      Download
                    </button>
                  {/if}
                  <button class="btn sm" data-files-backup disabled={!!filesBusy} onclick={backupFiles}>
                    {filesBusy === "backing up" ? "Backing up…" : "Back up"}
                  </button>
                  {#if lastBackup !== null}
                    <button class="btn sm" data-files-restore disabled={!!filesBusy} onclick={restoreBackup}>
                      {filesBusy === "restoring" ? "Restoring…" : "Restore"}
                    </button>
                  {/if}
                {/if}
              </div>
              {#if filesNote}
                <div class="pb" style="padding:4px 10px;font-size:11px;display:flex;align-items:center;gap:8px;border-bottom:1px solid var(--glass-border)" data-files-note>
                  <span class={filesNote.ok ? "faint" : "err"} style="white-space:normal;flex:1">{filesNote.text}</span>
                  {#if filesNote.folder}
                    <button class="btn sm" data-files-open-folder onclick={() => filesNote?.folder && void call("board.files.open_folder", { path: filesNote.folder })}>Open folder</button>
                  {/if}
                </div>
              {/if}
              {#if openFile}
                <textarea
                  data-file-editor
                  readonly={!openFile.writable}
                  bind:value={openFile.text}
                  aria-label="File contents"
                  style="flex:1;min-height:0;width:100%;resize:none;border:0;background:transparent;color:inherit;font-family:var(--font-code);font-size:11.5px;line-height:1.45;padding:8px 10px;outline:none"
                ></textarea>
              {:else if fileRoot === null}
                <div class="pb flush tbl" style="padding:0;display:flex;flex-direction:column" data-files-list="roots">
                  <div class="tr h" style="{FILES_COLS};min-height:22px"><div>Name</div><div>Access</div><div></div></div>
                  <div class="rows">
                    {#each fileRoots as root (root.name)}
                      <button
                        type="button"
                        class="tr"
                        style="{FILES_COLS};min-height:24px;width:100%;text-align:left;background:transparent;border-left:0;border-right:0;border-top:0;color:inherit;font:inherit;cursor:pointer"
                        data-file-root={root.name}
                        onclick={() => listDir(root.name, "")}
                      >
                        <div><svg class="i sm" viewBox="0 0 24 24" aria-hidden="true"><path d="M3 6h6l2 2h10v11H3z" /></svg> {root.name}/</div>
                        <div class="faint">{root.writable ? "read-write" : "read-only"}</div>
                        <div class="faint">·</div>
                      </button>
                    {/each}
                  </div>
                </div>
              {:else}
                <div class="pb flush tbl" style="padding:0;display:flex;flex-direction:column" data-files-list="dir">
                  <div class="tr h" style="{FILES_COLS};min-height:22px"><div>Name</div><div>Size</div><div>Modified</div></div>
                  <div class="rows">
                    {#if fileEntries.length === 0}
                      <div class="faint" style="padding:10px;font-size:11px">Empty directory.</div>
                    {:else}
                      {#each fileEntries as entry (entry.name)}
                        <button
                          type="button"
                          class="tr"
                          style="{FILES_COLS};min-height:24px;width:100%;text-align:left;background:transparent;border-left:0;border-right:0;border-top:0;color:inherit;font:inherit;cursor:pointer"
                          data-file-entry={entry.name}
                          data-file-kind={entry.kind}
                          onclick={() => clickEntry(entry)}
                        >
                          <div>
                            {#if entry.kind === "dir"}
                              <svg class="i sm" viewBox="0 0 24 24" aria-hidden="true"><path d="M3 6h6l2 2h10v11H3z" /></svg>
                            {:else}
                              <svg class="i sm" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 3h8l4 4v14H6z M14 3v4h4" /></svg>
                            {/if}
                            {entry.name}{entry.kind === "dir" ? "/" : ""}
                          </div>
                          <div class="faint">{entry.kind === "file" ? fileSize(entry.size) : ""}</div>
                          <div class="faint">{entry.kind === "file" ? fileMtime(entry.mtime) : "·"}</div>
                        </button>
                      {/each}
                    {/if}
                  </div>
                </div>
              {/if}
            {/if}
          </div>
        {:else if tab === "camera"}
          <div class="pane pane-camera" style="display:flex;flex-direction:column" data-panel-camera>
            {#if !online || !activeCamera}
              <div class="empty-box"><div>{unread || "This board publishes no camera preview topics."}</div></div>
            {:else}
              <div class="ph" style="height:26px">
                <span class="chip {camStatus === 'live' ? 'ok' : camStatus === 'error' ? 'err' : 'info'}" data-camera-status={camStatus}>
                  <span class="dot {camStatus === 'live' ? 'ok' : camStatus === 'error' ? 'err' : 'info'}"></span>
                  {camPaused ? "Paused" : camStatus === "live" ? "Live" : camStatus === "error" ? "Error" : "Waiting"}
                </span>
                <span class="mono faint ell" style="font-size:11px">{activeCamera.name}{camDetail ? ` · ${camDetail}` : ""}</span>
                <span class="grow"></span>
                {#if cameras.length > 1}
                  {#each cameras as cam (cam.id)}
                    <button type="button" class="btn sm {activeCamera.id === cam.id ? 'pri' : 'quiet'}" onclick={() => { selectedCameraId = cam.id; camSrc = null; camFrames = 0; }}>{cam.name}</button>
                  {/each}
                {/if}
                <button type="button" class="btn sm quiet" data-camera-pause onclick={() => (camPaused = !camPaused)}>
                  {camPaused ? "Resume" : "Pause"}
                </button>
              </div>
              <div class="cam-stage">
                {#if camSrc}
                  <img
                    class="cam-img"
                    src={camSrc}
                    alt="Live camera preview from {activeCamera.name}"
                    data-camera-img
                    onload={() => {
                      if (activeCamera.kind === "http") {
                        camStatus = "live";
                        camFrames += 1;
                      }
                    }}
                    onerror={() => {
                      if (activeCamera.kind === "http") {
                        camStatus = "reconnecting";
                        setTimeout(() => (camNonce += 1), 1500);
                      }
                    }}
                  />
                {:else}
                  <div class="empty-box"><div>{camDetail || "Waiting for camera frame…"}</div></div>
                {/if}
              </div>
            {/if}
          </div>
        {:else}
          <div class="pane pane-term" style="display:flex;flex-direction:column" data-panel-term>
            {#if tid === null}
              <div class="empty-box" data-term="closed">
                <div>{termWords || (online ? "No terminal is open." : "The board is not reached through Orion now.")}</div>
                <button class="btn" data-term-open disabled={!online} onclick={openTerminal}>{termEnded ? "Open again" : "Open terminal"}</button>
              </div>
            {:else}
              <div class="pb" style="display:flex;align-items:center;gap:8px;padding:6px 10px;font-size:11px" data-term="open"><span class="faint">root shell on {nameOf(device)} · {termEnded ? "ended" : "open"}</span><span class="grow" style="flex:1"></span><button class="btn" data-term-close onclick={closeTerminal}>Close</button></div>
              <div class="term" style="flex:1;min-height:0;display:flex;flex-direction:column;justify-content:flex-end;white-space:pre-wrap;word-break:break-all;margin:0" data-term-out><span>{shownText}</span></div>
              {#if termEnded}
                <div class="pb" style="font-size:11px;padding:6px 10px;color:var(--warn-fg,inherit)" data-term-ended>{termEnded}</div>
              {:else}
                <input style="font-family:var(--font-code);font-size:11px;background:var(--glass-strong);color:inherit;border:0;border-top:1px solid var(--glass-border-strong);padding:6px 10px;width:100%" data-term-in aria-label="Type into the terminal" bind:value={typed} onkeydown={typeKey} placeholder="type a command, then Enter" />
              {/if}
            {/if}
          </div>
        {/if}
      </div>
    </section>
  </Page>
{/if}

<style>
  .board-meta {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 10px;
    border-top: 1px solid var(--hairline);
    font-size: 11px;
    min-height: 28px;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
  }
  .meta-item {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .meta-copy {
    height: 18px;
    padding: 0 5px;
    font-size: 10px;
  }
  .cam-stage {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 8px;
    background: var(--inset, rgba(0, 0, 0, 0.2));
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
