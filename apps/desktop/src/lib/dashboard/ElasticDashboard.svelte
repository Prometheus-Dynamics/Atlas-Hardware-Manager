<script lang="ts">
  // Elastic-Style Multi-Device Orion Telemetry Grid (`#/dashboard` + embedded in Orion System):
  // - ZERO-LAG architecture: mutable off-reactive fast-telemetry Map flushed cleanly at 6 Hz via
  //   onMount interval (ZERO `$effect` read/write feedback loops, ZERO Svelte effect depth storms!)
  // - Real Elastic Drag-from-Tree UX: Left Live Orion Network Tree lists every connected device and
  //   all its live topics/fields, cameras, and 3D IMU with instant search; drag onto the grid or click `+`
  // - Full 9-widget palette: Line Graph, Radial Gauge, Compass/Gyro, Numeric KPI, Boolean LED,
  //   Toggle Switch, Slider/Setpoint Control, Live Camera Feed (with Pop-out), and 3D IMU
  // - Properties Inspector Drawer for editing any widget live (persisted to localStorage)
  import { onMount, untrack } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import UnifiedChart from "../board/UnifiedChart.svelte";
  import ImuViewer from "../board/ImuViewer.svelte";
  import { call } from "../api/client";
  import { inventory, subscribeFast, topic } from "../stores/app.svelte";
  import type { BoardCamera, BoardReading, BoardView } from "../board/types";
  import { openPopoutStream, startCameraStream } from "../vision/cameraStream";

  let {
    embedded = false,
    defaultBoardId = "",
  }: {
    embedded?: boolean;
    defaultBoardId?: string;
  } = $props();

  type WidgetKind = "chart" | "gauge" | "compass" | "kpi" | "led" | "toggle" | "slider" | "imu" | "camera";
  type WidgetDef = {
    id: string;
    kind: WidgetKind;
    title: string;
    boardId: string;
    sourceKey: string;
    cameraId?: string;
    unit?: string;
    span: 1 | 2 | 3;
    min?: number;
    max?: number;
    warn?: number;
    color?: string;
    /** Local interactive setpoint/toggle state when not bound to a write-back control */
    localBool?: boolean;
    localNum?: number;
  };

  const WIDGET_LABELS: Record<WidgetKind, string> = {
    chart: "Line Graph (30 Hz)",
    gauge: "Radial Dial / Gauge",
    compass: "Compass / Heading Gyro",
    kpi: "Numeric Readout",
    led: "Boolean LED Indicator",
    toggle: "Toggle Switch",
    slider: "Slider / Setpoint",
    camera: "Live Camera Feed",
    imu: "3D IMU Attitude",
  };

  const PALETTE = [
    "#e5484d",
    "#10b981",
    "#06b6d4",
    "#f59e0b",
    "#a855f7",
    "#3b82f6",
  ];

  const STORAGE_KEY = $derived(
    embedded && defaultBoardId
      ? `atlas.elastic.widgets.v2:${defaultBoardId}`
      : "atlas.elastic.widgets.v2",
  );

  const allDevices = $derived(inventory().devices);
  const orionBoards = $derived(
    allDevices.filter(
      (d) =>
        d.identity.state === "running" &&
        d.role !== "controller" &&
        (d.presence === "online" || d.id === defaultBoardId),
    ),
  );

  let widgets = $state<WidgetDef[]>([]);
  let selectedWidgetId = $state<string | null>(null);
  let showTree = $state(true);
  let treeSearch = $state("");
  let collapsedBoards = $state<Record<string, boolean>>({});
  let loadedKey = "";
  let seededDefault = false;

  // Off-reactive high-frequency caches flushed cleanly on a steady timer (zero reactive storms!)
  const fastMap = new Map<string, number>();
  let fastSnap = $state<Record<string, number>>({});
  let camFrames = $state<Record<string, { src: string; fps: number; status: "waiting" | "live" | "error" }>>({});

  // Drag state: either dragging a tree item onto the grid OR reordering existing widgets
  type TreeDrag = {
    kind: WidgetKind;
    boardId: string;
    title: string;
    sourceKey: string;
    cameraId?: string;
    unit?: string;
    min?: number;
    max?: number;
    warn?: number;
  };
  let draggingTree = $state<TreeDrag | null>(null);
  let dragWidgetId = $state<string | null>(null);
  let overWidgetId = $state<string | null>(null);
  let gridDropActive = $state(false);

  const selectedWidget = $derived(widgets.find((w) => w.id === selectedWidgetId) ?? null);

  function saveWidgets(list: WidgetDef[]) {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(list));
    } catch {
      // Storage unavailable
    }
  }

  function boardData(id: string): BoardView | undefined {
    return id ? topic<BoardView>(`board:${id}`) : undefined;
  }

  function boardLabel(id: string): string {
    const dev = allDevices.find((d) => d.id === id);
    return dev?.name ?? (id ? id.slice(0, 8) : "Board");
  }

  function findReading(id: string, key: string): BoardReading | null {
    const b = boardData(id);
    if (!b?.hardware) return null;
    for (const dev of b.hardware) {
      for (const r of dev.readings) {
        if (`${dev.name}.${r.name}` === key) return r;
      }
    }
    return null;
  }

  function liveNumber(w: WidgetDef): number | null {
    const fast = fastSnap[`${w.boardId}::${w.sourceKey}`];
    if (typeof fast === "number" && Number.isFinite(fast)) return fast;
    const r = findReading(w.boardId, w.sourceKey);
    return r && typeof r.number === "number" && Number.isFinite(r.number) ? r.number : null;
  }

  function liveText(w: WidgetDef): string {
    const n = liveNumber(w);
    const r = findReading(w.boardId, w.sourceKey);
    if (n !== null) {
      return Number.isInteger(n) ? String(n) : Math.abs(n) >= 10 ? n.toFixed(1) : n.toFixed(2);
    }
    return r?.text ?? "—";
  }

  function inferKind(devName: string, r: BoardReading): WidgetKind {
    const lo = `${devName}.${r.name}`.toLowerCase();
    if (lo.includes("yaw") || lo.includes("heading") || lo.includes("bearing")) return "compass";
    if (lo.includes("temp")) return "gauge";
    if (r.settable && (r.kind === "bool" || r.text === "true" || r.text === "false")) return "toggle";
    if (r.settable && r.number !== null) return "slider";
    if (r.number === null) return "led";
    if (lo.includes("voltage") || lo.includes("fps")) return "kpi";
    return "chart";
  }

  type TreeEntry = {
    key: string;
    label: string;
    sub: string;
    value: string;
    drag: TreeDrag;
  };

  function treeEntriesFor(boardId: string): TreeEntry[] {
    const b = boardData(boardId);
    const q = treeSearch.trim().toLowerCase();
    const out: TreeEntry[] = [];

    for (const cam of b?.cameras ?? []) {
      const entry: TreeEntry = {
        key: `cam:${cam.id}`,
        label: cam.name,
        sub: cam.kind === "http" ? "MJPEG Stream" : cam.topic,
        value: cam.live ? "LIVE" : "cam",
        drag: { kind: "camera", boardId, title: cam.name, sourceKey: "", cameraId: cam.id },
      };
      if (!q || `${entry.label} ${entry.sub} camera stream`.toLowerCase().includes(q)) out.push(entry);
    }

    const imuEntry: TreeEntry = {
      key: "special:imu",
      label: "3D Attitude / IMU",
      sub: "orientation · accel · gyro",
      value: "3D",
      drag: { kind: "imu", boardId, title: "3D Attitude", sourceKey: "imu" },
    };
    if (!q || "3d attitude imu orientation gyro".includes(q)) out.push(imuEntry);

    for (const dev of b?.hardware ?? []) {
      const shortDev = dev.shown.replace(/^lemnos\./, "");
      for (const r of dev.readings) {
        const fullKey = `${dev.name}.${r.name}`;
        const label = `${shortDev} · ${r.name.replaceAll("_", " ")}`;
        const liveV = fastSnap[`${boardId}::${fullKey}`];
        const num = typeof liveV === "number" ? liveV : r.number;
        const value =
          num !== null && Number.isFinite(num)
            ? `${Math.abs(num) >= 10 ? num.toFixed(1) : num.toFixed(2)}${r.unit ? ` ${r.unit}` : ""}`
            : (r.text ?? "—");
        if (!q || `${fullKey} ${label} ${r.unit ?? ""}`.toLowerCase().includes(q)) {
          out.push({
            key: fullKey,
            label,
            sub: fullKey,
            value,
            drag: {
              kind: inferKind(dev.name, r),
              boardId,
              title: label,
              sourceKey: fullKey,
              unit: r.unit ?? "",
              min: r.low ?? (r.name.includes("temp") ? 20 : 0),
              max: r.high ?? (r.name.includes("temp") ? 95 : 100),
              warn: r.warn_high ?? (r.name.includes("temp") ? 75 : 80),
            },
          });
        }
      }
    }
    return out;
  }

  function addFromTree(item: TreeDrag, insertBeforeId?: string) {
    const span: 1 | 2 | 3 = item.kind === "camera" || item.kind === "chart" ? 2 : 1;
    const next: WidgetDef = {
      id: `w-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      kind: item.kind,
      title: item.title,
      boardId: item.boardId,
      sourceKey: item.sourceKey,
      cameraId: item.cameraId,
      unit: item.unit ?? "",
      span,
      min: item.min ?? 0,
      max: item.max ?? 100,
      warn: item.warn ?? 80,
      color: PALETTE[widgets.length % PALETTE.length]!,
      localBool: true,
      localNum: item.min ?? 0,
    };
    if (insertBeforeId) {
      const idx = widgets.findIndex((w) => w.id === insertBeforeId);
      if (idx >= 0) {
        const copy = [...widgets];
        copy.splice(idx, 0, next);
        widgets = copy;
        saveWidgets(copy);
        return;
      }
    }
    widgets = [...widgets, next];
    saveWidgets(widgets);
  }

  function buildStarterWidgets(boardId: string): WidgetDef[] {
    const entries = treeEntriesFor(boardId);
    const starter: WidgetDef[] = [];
    const cam = entries.find((e) => e.drag.kind === "camera");
    const temp = entries.find((e) => /temp/i.test(e.key) && e.drag.sourceKey);
    const power = entries.find((e) => /lemnos\.power\.power/i.test(e.key));
    const yaw = entries.find((e) => /yaw/i.test(e.key));
    const volt = entries.find((e) => /bus_voltage/i.test(e.key));

    const push = (d: TreeDrag, kindOverride?: WidgetKind, span: 1 | 2 | 3 = 1) => {
      starter.push({
        id: `w-${starter.length}-${Date.now()}`,
        kind: kindOverride ?? d.kind,
        title: d.title,
        boardId,
        sourceKey: d.sourceKey,
        cameraId: d.cameraId,
        unit: d.unit ?? "",
        span,
        min: d.min ?? 0,
        max: d.max ?? 100,
        warn: d.warn ?? 80,
        color: PALETTE[starter.length % PALETTE.length]!,
      });
    };

    if (cam) push(cam.drag, "camera", 2);
    push({ kind: "imu", boardId, title: "3D Attitude", sourceKey: "imu" }, "imu", 1);
    if (temp) push(temp.drag, "gauge", 1);
    if (power) push(power.drag, "chart", 2);
    if (yaw) push(yaw.drag, "compass", 1);
    if (volt) push(volt.drag, "kpi", 1);
    return starter;
  }

  // Load persisted layout cleanly
  $effect(() => {
    const k = STORAGE_KEY;
    if (k === loadedKey) return;
    loadedKey = k;
    seededDefault = false;
    try {
      const raw = localStorage.getItem(k);
      if (raw) {
        const parsed = JSON.parse(raw) as WidgetDef[];
        if (Array.isArray(parsed) && parsed.length > 0) {
          widgets = parsed;
          seededDefault = true;
          return;
        }
      }
    } catch {
      // Ignore storage errors
    }
    widgets = [];
  });

  // Steady 6 Hz flush from mutable off-reactive fastMap -> fastSnap (ZERO effect feedback loops!)
  onMount(() => {
    const flush = setInterval(() => {
      if (fastMap.size === 0) return;
      const snap: Record<string, number> = {};
      for (const [k, v] of fastMap) snap[k] = v;
      fastSnap = snap;
    }, 160);
    return () => clearInterval(flush);
  });

  // Auto-open online Orion boards when standalone (keyed strictly by stable ID string!)
  const openBoardKey = $derived(
    embedded
      ? ""
      : Array.from(
          new Set([
            ...orionBoards.filter((b) => b.presence === "online").map((b) => b.id),
            ...widgets.map((w) => w.boardId).filter(Boolean),
          ]),
        )
          .sort()
          .join(","),
  );

  $effect(() => {
    if (embedded || !openBoardKey) return;
    const ids = openBoardKey.split(",").filter(Boolean);
    for (const id of ids) void call("board.open", { id }).catch(() => {});
    return () => {
      for (const id of ids) void call("board.close", { id }).catch(() => {});
    };
  });

  // Seed starter widgets ONCE when empty and first board's hardware snapshot arrives
  $effect(() => {
    if (seededDefault || widgets.length > 0) return;
    const targetId = defaultBoardId || orionBoards[0]?.id || "";
    if (!targetId) return;
    const b = boardData(targetId);
    if (!b || ((b.hardware?.length ?? 0) === 0 && (b.cameras?.length ?? 0) === 0)) return;
    seededDefault = true;
    const built = untrack(() => buildStarterWidgets(targetId));
    if (built.length > 0) {
      widgets = built;
      saveWidgets(built);
    }
  });

  // Subscribe to 30 Hz fast telemetry strictly into mutable `fastMap` (NEVER mutates $state!)
  const fastBoardKey = $derived(
    Array.from(
      new Set([
        ...widgets.map((w) => w.boardId).filter(Boolean),
        ...(defaultBoardId ? [defaultBoardId] : []),
      ]),
    )
      .sort()
      .join(","),
  );

  $effect(() => {
    if (!fastBoardKey) return;
    const ids = fastBoardKey.split(",").filter(Boolean);
    const unsubs: (() => void)[] = [];
    for (const bid of ids) {
      unsubs.push(
        subscribeFast(bid, (frame) => {
          for (const [k, v] of Object.entries(frame.scalars)) {
            if (typeof v === "number" && Number.isFinite(v)) {
              fastMap.set(`${bid}::${k}`, v);
            }
          }
        }),
      );
    }
    return () => {
      for (const u of unsubs) u();
    };
  });

  // Keyed sequential camera streams for `camera` widgets (zero overlapping timers, zero flicker!)
  const camWidgetKey = $derived(
    widgets
      .filter((w) => w.kind === "camera")
      .map((w) => {
        const cams = boardData(w.boardId)?.cameras ?? [];
        const cam = cams.find((c) => c.id === w.cameraId) ?? cams[0];
        return `${w.id}|${w.boardId}|${cam ? cam.id : ""}|${cam ? (cam.kind === "http" ? cam.url : cam.topic) : ""}`;
      })
      .join(";"),
  );

  $effect(() => {
    if (!camWidgetKey) return;
    const stops: (() => void)[] = [];
    const list = untrack(() => widgets.filter((w) => w.kind === "camera"));
    for (const w of list) {
      const cams = untrack(() => boardData(w.boardId)?.cameras ?? []);
      const cam = cams.find((c) => c.id === w.cameraId) ?? cams[0];
      if (!cam) continue;
      stops.push(
        startCameraStream(
          w.boardId,
          cam,
          (u) => {
            const cur = untrack(() => camFrames);
            camFrames = {
              ...cur,
              [w.id]: { src: u.src || cur[w.id]?.src || "", fps: u.fps, status: u.status },
            };
          },
          { intervalMs: 110 },
        ),
      );
    }
    return () => {
      for (const s of stops) s();
    };
  });

  function updateWidget(id: string, patch: Partial<WidgetDef>) {
    widgets = widgets.map((w) => (w.id === id ? { ...w, ...patch } : w));
    saveWidgets(widgets);
  }

  function removeWidget(id: string) {
    widgets = widgets.filter((w) => w.id !== id);
    if (selectedWidgetId === id) selectedWidgetId = null;
    saveWidgets(widgets);
  }

  function cycleSpan(id: string) {
    const w = widgets.find((x) => x.id === id);
    if (!w) return;
    const nextSpan: 1 | 2 | 3 = w.span === 1 ? 2 : w.span === 2 ? 3 : 1;
    updateWidget(id, { span: nextSpan });
  }

  function moveWidget(id: string, dir: -1 | 1) {
    const idx = widgets.findIndex((w) => w.id === id);
    const target = idx + dir;
    if (idx < 0 || target < 0 || target >= widgets.length) return;
    const copy = [...widgets];
    const [item] = copy.splice(idx, 1);
    copy.splice(target, 0, item!);
    widgets = copy;
    saveWidgets(copy);
  }

  function onDropCard(targetId: string) {
    if (draggingTree) {
      addFromTree(draggingTree, targetId);
      draggingTree = null;
      overWidgetId = null;
      gridDropActive = false;
      return;
    }
    if (!dragWidgetId || dragWidgetId === targetId) {
      dragWidgetId = null;
      overWidgetId = null;
      return;
    }
    const from = widgets.findIndex((w) => w.id === dragWidgetId);
    const to = widgets.findIndex((w) => w.id === targetId);
    if (from >= 0 && to >= 0) {
      const copy = [...widgets];
      const [item] = copy.splice(from, 1);
      copy.splice(to, 0, item!);
      widgets = copy;
      saveWidgets(copy);
    }
    dragWidgetId = null;
    overWidgetId = null;
  }

  function onDropGrid(e: DragEvent) {
    e.preventDefault();
    if (draggingTree) {
      addFromTree(draggingTree);
      draggingTree = null;
    }
    gridDropActive = false;
    overWidgetId = null;
  }

  function resetLayout() {
    const targetId = defaultBoardId || orionBoards[0]?.id || "";
    const fresh = targetId ? buildStarterWidgets(targetId) : [];
    widgets = fresh;
    selectedWidgetId = null;
    saveWidgets(fresh);
  }

  function gaugeArc(val: number | null, min = 0, max = 100) {
    const span = Math.max(1e-6, max - min);
    const frac = val === null ? 0 : Math.max(0, Math.min(1, (val - min) / span));
    const total = 220;
    return { frac, dash: `${(frac * total).toFixed(1)} ${total}` };
  }

  function boolState(w: WidgetDef): { active: boolean; tone: "ok" | "warn" | "err" | "neu"; label: string } {
    const n = liveNumber(w);
    const r = findReading(w.boardId, w.sourceKey);
    const txt = (r?.text ?? "").toLowerCase();
    if (txt === "ok" || txt === "running" || txt === "true" || txt === "on") {
      return { active: true, tone: "ok", label: r?.text ?? "ON" };
    }
    if (txt === "faulted" || txt === "error" || txt === "failed") {
      return { active: false, tone: "err", label: r?.text ?? "FAULT" };
    }
    if (txt === "degraded" || txt === "warn" || txt === "retrying") {
      return { active: true, tone: "warn", label: r?.text ?? "WARN" };
    }
    if (n !== null) {
      const active = n > 0.5;
      return { active, tone: active ? "ok" : "neu", label: active ? "ON" : "OFF" };
    }
    return { active: Boolean(w.localBool), tone: w.localBool ? "ok" : "neu", label: w.localBool ? "ON" : "OFF" };
  }

  const visibleBoards = $derived(
    embedded && defaultBoardId
      ? orionBoards.filter((b) => b.id === defaultBoardId)
      : orionBoards,
  );
</script>

{#snippet bodyContent()}
  <div class="elastic-shell" class:no-tree={!showTree} class:has-insp={Boolean(selectedWidget)} data-elastic-grid>
    <!-- Left: Live Orion Network Tree (Drag any topic directly onto the grid!) -->
    {#if showTree}
      <aside class="panel fill tree-pane" style="min-height:0">
        <div class="ph">
          <h2>Orion Network Tree</h2>
          <span class="chip neu mono">{visibleBoards.length}</span>
          <span class="sp"></span>
          <button type="button" class="btn sm quiet" onclick={() => (showTree = false)} title="Hide tree">‹</button>
        </div>
        <div class="tree-search">
          <input class="inp" style="width:100%" placeholder="Search devices, topics, cameras…" bind:value={treeSearch} />
        </div>
        <div class="tree-scroll">
          {#each visibleBoards as b (b.id)}
            {@const entries = treeEntriesFor(b.id)}
            {@const collapsed = Boolean(collapsedBoards[b.id])}
            <div class="tb-grp">
              <button
                type="button"
                class="tb-head"
                onclick={() => (collapsedBoards = { ...collapsedBoards, [b.id]: !collapsed })}
              >
                <span class="mono faint">{collapsed ? "▸" : "▾"}</span>
                <span class="dot ok"></span>
                <b class="ell">{b.name}</b>
                <span class="sp"></span>
                <span class="chip neu mono">{entries.length}</span>
              </button>
              {#if !collapsed}
                <div class="tb-list">
                  {#each entries as item (item.key)}
                    <div
                      class="tb-row"
                      role="listitem"
                      draggable="true"
                      ondragstart={() => (draggingTree = item.drag)}
                      ondragend={() => { draggingTree = null; gridDropActive = false; overWidgetId = null; }}
                    >
                      <span class="drag-dots">⋮⋮</span>
                      <div class="tb-info">
                        <span class="ell tb-lbl">{item.label}</span>
                        <span class="mono faint ell tb-val">{item.value}</span>
                      </div>
                      <button
                        type="button"
                        class="tb-add"
                        title="Add {item.label} to grid"
                        onclick={() => addFromTree(item.drag)}
                      >
                        +
                      </button>
                    </div>
                  {:else}
                    <div class="faint" style="padding:6px 10px;font-size:11px">No matching topics.</div>
                  {/each}
                </div>
              {/if}
            </div>
          {:else}
            <div class="empty-box" style="margin:12px">
              <div>Connect an Orion board to browse live topics and drag widgets onto the grid.</div>
            </div>
          {/each}
        </div>
      </aside>
    {/if}

    <!-- Center: Drag-and-Drop Elastic Widget Grid -->
    <div
      class="grid-stage {gridDropActive ? 'drop-active' : ''}"
      role="region"
      aria-label="Telemetry widget grid"
      ondragover={(e) => { e.preventDefault(); if (draggingTree) gridDropActive = true; }}
      ondragleave={() => (gridDropActive = false)}
      ondrop={onDropGrid}
    >
      {#if embedded || !showTree}
        <div class="elastic-bar">
          {#if !showTree}
            <button type="button" class="btn sm" onclick={() => (showTree = true)}>
              <Icon name="link" />Orion Tree
            </button>
          {/if}
          <span class="chip neu mono">{widgets.length} widgets</span>
          <span class="faint" style="font-size:11.5px">Drag topics from the Orion Tree onto the grid · click ⚙ to edit properties</span>
          <span class="sp"></span>
          <button type="button" class="btn sm quiet" onclick={resetLayout}>Reset Grid</button>
        </div>
      {/if}

      {#if widgets.length === 0}
        <div class="elastic-empty">
          <Icon name="grid" sm={false} />
          <h3>Drag any Orion topic from the left tree onto this grid</h3>
          <p class="faint">
            Mix live 30 Hz line graphs, radial gauges, compass dials, boolean LEDs, toggles, sliders, 3D IMU, and camera feeds across all boards.
          </p>
          {#if visibleBoards.length > 0}
            <button type="button" class="btn pri" onclick={resetLayout}>
              Auto-Populate from {visibleBoards[0]?.name}
            </button>
          {/if}
        </div>
      {:else}
        <div class="elastic-grid">
          {#each widgets as w (w.id)}
            {@const b = boardData(w.boardId)}
            {@const reading = findReading(w.boardId, w.sourceKey)}
            {@const val = liveNumber(w)}
            {@const camObj = w.kind === "camera" ? (b?.cameras?.find((c) => c.id === w.cameraId) ?? b?.cameras?.[0]) : null}
            <article
              class="w-card span-{w.span} {overWidgetId === w.id ? 'drop-over' : ''} {selectedWidgetId === w.id ? 'sel-card' : ''}"
              draggable="true"
              ondragstart={() => (dragWidgetId = w.id)}
              ondragend={() => { dragWidgetId = null; overWidgetId = null; }}
              ondragover={(e) => { e.preventDefault(); overWidgetId = w.id; }}
              ondragleave={() => { if (overWidgetId === w.id) overWidgetId = null; }}
              ondrop={(e) => { e.preventDefault(); e.stopPropagation(); onDropCard(w.id); }}
            >
              <header class="w-head">
                <span class="w-drag" title="Drag to reorder">⋮⋮</span>
                <div class="w-title-wrap">
                  <strong class="w-title">{w.title}</strong>
                  {#if !embedded}
                    <span class="w-board">{boardLabel(w.boardId)}</span>
                  {/if}
                </div>
                <span class="sp"></span>
                {#if w.kind === "camera" && camObj}
                  <button
                    type="button"
                    class="w-btn"
                    title="Pop-out stream window"
                    onclick={() => openPopoutStream(w.boardId, camObj.id, `${w.title} — Atlas Live Stream`)}
                  >
                    ↗
                  </button>
                {/if}
                <button type="button" class="w-btn" title="Move earlier" onclick={() => moveWidget(w.id, -1)}>‹</button>
                <button type="button" class="w-btn" title="Move later" onclick={() => moveWidget(w.id, 1)}>›</button>
                <button type="button" class="w-btn span-pill" title="Cycle width (1 / 2 / 3 cols)" onclick={() => cycleSpan(w.id)}>
                  {w.span}×
                </button>
                <button
                  type="button"
                  class="w-btn {selectedWidgetId === w.id ? 'on-btn' : ''}"
                  title="Widget properties"
                  onclick={() => (selectedWidgetId = selectedWidgetId === w.id ? null : w.id)}
                >
                  ⚙
                </button>
                <button type="button" class="w-btn del" title="Remove widget" onclick={() => removeWidget(w.id)}>×</button>
              </header>

              <div class="w-body">
                {#if w.kind === "chart"}
                  <UnifiedChart
                    boardId={w.boardId}
                    title={w.title}
                    unit={w.unit ?? reading?.unit ?? ""}
                    warnHigh={w.warn ?? reading?.warn_high ?? null}
                    height={138}
                    series={[
                      {
                        label: w.title,
                        scalarKey: w.sourceKey,
                        color: w.color ?? "#e5484d",
                        seed: reading?.history ?? [],
                      },
                    ]}
                  />
                {:else if w.kind === "gauge"}
                  {@const gMin = w.min ?? 0}
                  {@const gMax = w.max ?? 100}
                  {@const gWarn = w.warn ?? gMax * 0.8}
                  {@const arc = gaugeArc(val, gMin, gMax)}
                  {@const hot = val !== null && val >= gWarn}
                  <div class="gauge-box">
                    <svg viewBox="0 0 140 105" class="gauge-svg" aria-label="{w.title} gauge">
                      <path d="M 24 88 A 52.5 52.5 0 1 1 116 88" fill="none" stroke="var(--bg-3, #272c38)" stroke-width="11" stroke-linecap="round" />
                      <path
                        d="M 24 88 A 52.5 52.5 0 1 1 116 88"
                        fill="none"
                        stroke={hot ? "var(--err)" : (w.color ?? "var(--accent)")}
                        stroke-width="11"
                        stroke-linecap="round"
                        stroke-dasharray={arc.dash}
                      />
                    </svg>
                    <div class="gauge-val">
                      <span class="mono big">{liveText(w)}</span>
                      <span class="unit">{w.unit || reading?.unit || ""}</span>
                    </div>
                    <div class="gauge-range mono">
                      <span>{gMin}</span>
                      <span>warn {gWarn}</span>
                      <span>{gMax}</span>
                    </div>
                  </div>
                {:else if w.kind === "compass"}
                  {@const deg = val !== null ? ((val % 360) + 360) % 360 : 0}
                  <div class="compass-box">
                    <svg viewBox="0 0 140 140" class="compass-svg" aria-label="{w.title} compass">
                      <circle cx="70" cy="70" r="56" fill="none" stroke="var(--line-2, #334155)" stroke-width="2" />
                      <circle cx="70" cy="70" r="46" fill="none" stroke="var(--line, #1f2430)" stroke-dasharray="3 5" />
                      <text x="70" y="23" text-anchor="middle" fill="#e5484d" font-size="10" font-weight="700" font-family="monospace">N</text>
                      <text x="120" y="74" text-anchor="middle" fill="#94a3b8" font-size="9" font-family="monospace">E</text>
                      <text x="70" y="123" text-anchor="middle" fill="#94a3b8" font-size="9" font-family="monospace">S</text>
                      <text x="20" y="74" text-anchor="middle" fill="#94a3b8" font-size="9" font-family="monospace">W</text>
                      <g transform="rotate({deg.toFixed(1)} 70 70)">
                        <polygon points="70,26 64,70 76,70" fill={w.color ?? "#e5484d"} />
                        <polygon points="70,114 65,70 75,70" fill="#475569" />
                        <circle cx="70" cy="70" r="5" fill="#f8fafc" />
                      </g>
                    </svg>
                    <div class="compass-read mono">{deg.toFixed(1)}°</div>
                  </div>
                {:else if w.kind === "kpi"}
                  <div class="kpi-box">
                    <div class="kpi-num">
                      <span class="mono">{liveText(w)}</span>
                      <span class="kpi-unit">{w.unit || reading?.unit || ""}</span>
                    </div>
                    <div class="kpi-sub mono">{w.sourceKey}</div>
                    {#if reading?.history && reading.history.length > 1}
                      <div class="kpi-bounds mono">
                        <span>min {Math.min(...reading.history).toFixed(1)}</span>
                        <span>max {Math.max(...reading.history).toFixed(1)}</span>
                      </div>
                    {/if}
                  </div>
                {:else if w.kind === "led"}
                  {@const st = boolState(w)}
                  <div class="led-box">
                    <div class="led-orb {st.tone} {st.active ? 'lit' : ''}"></div>
                    <div class="led-meta">
                      <div class="led-state mono">{st.label}</div>
                      <div class="kpi-sub mono">{w.sourceKey}</div>
                    </div>
                  </div>
                {:else if w.kind === "toggle"}
                  {@const isOn = val !== null ? val > 0.5 : Boolean(w.localBool)}
                  <div class="toggle-box">
                    <button
                      type="button"
                      class="sw {isOn ? 'on' : ''}"
                      role="switch"
                      aria-checked={isOn}
                      aria-label="Toggle {w.title}"
                      onclick={() => updateWidget(w.id, { localBool: !isOn })}
                    ></button>
                    <div>
                      <div class="led-state mono">{isOn ? "ENABLED" : "DISABLED"}</div>
                      <div class="kpi-sub mono">{w.sourceKey}</div>
                    </div>
                  </div>
                {:else if w.kind === "slider"}
                  {@const curVal = w.localNum ?? val ?? (w.min ?? 0)}
                  <div class="slider-box">
                    <div class="slider-top mono">
                      <span class="faint">Setpoint</span>
                      <b>{Number(curVal).toFixed(2)} {w.unit || reading?.unit || ""}</b>
                    </div>
                    <input
                      type="range"
                      min={w.min ?? 0}
                      max={w.max ?? 100}
                      step={((w.max ?? 100) - (w.min ?? 0)) / 100 || 0.1}
                      value={curVal}
                      oninput={(e) => updateWidget(w.id, { localNum: Number((e.currentTarget as HTMLInputElement).value) })}
                    />
                    <div class="gauge-range mono">
                      <span>{w.min ?? 0}</span>
                      <span>live: {liveText(w)}</span>
                      <span>{w.max ?? 100}</span>
                    </div>
                  </div>
                {:else if w.kind === "imu"}
                  <div class="imu-embed">
                    <ImuViewer boardId={w.boardId} hardware={b?.hardware ?? []} />
                  </div>
                {:else if w.kind === "camera"}
                  {@const cf = camFrames[w.id]}
                  <div class="cam-embed">
                    {#if cf?.src}
                      <img src={cf.src} alt={w.title} class="cam-embed-img" />
                    {:else}
                      <div class="cam-wait faint">
                        <Icon name="camera" />
                        <span>Connecting to {w.title}…</span>
                      </div>
                    {/if}
                  </div>
                  {#if cf?.fps}
                    <div class="cam-foot-mini mono faint">Live · {cf.fps} fps</div>
                  {/if}
                {/if}
              </div>
            </article>
          {/each}
        </div>
      {/if}
    </div>

    <!-- Right: Widget Properties Inspector -->
    {#if selectedWidget}
      <aside class="panel fill insp-pane" style="min-height:0">
        <div class="ph">
          <h2>Widget Properties</h2>
          <span class="sp"></span>
          <button type="button" class="btn sm quiet" onclick={() => (selectedWidgetId = null)}>Close</button>
        </div>
        <div class="pb insp-body">
          <label class="fld">
            <span>Title</span>
            <input
              class="inp"
              value={selectedWidget.title}
              oninput={(e) => updateWidget(selectedWidget.id, { title: (e.currentTarget as HTMLInputElement).value })}
            />
          </label>
          <label class="fld">
            <span>Widget Type</span>
            <select
              class="sel"
              value={selectedWidget.kind}
              onchange={(e) => updateWidget(selectedWidget.id, { kind: (e.currentTarget as HTMLSelectElement).value as WidgetKind })}
            >
              {#each Object.entries(WIDGET_LABELS) as [k, lbl] (k)}
                <option value={k}>{lbl}</option>
              {/each}
            </select>
          </label>
          <div class="two-col">
            <label class="fld">
              <span>Unit</span>
              <input
                class="inp mono"
                value={selectedWidget.unit ?? ""}
                oninput={(e) => updateWidget(selectedWidget.id, { unit: (e.currentTarget as HTMLInputElement).value })}
              />
            </label>
            <label class="fld">
              <span>Width</span>
              <select
                class="sel"
                value={selectedWidget.span}
                onchange={(e) => updateWidget(selectedWidget.id, { span: Number((e.currentTarget as HTMLSelectElement).value) as 1 | 2 | 3 })}
              >
                <option value={1}>1 Column</option>
                <option value={2}>2 Columns</option>
                <option value={3}>3 Columns</option>
              </select>
            </label>
          </div>
          <div class="three-col">
            <label class="fld">
              <span>Min</span>
              <input type="number" step="any" class="inp mono" value={selectedWidget.min ?? 0} oninput={(e) => updateWidget(selectedWidget.id, { min: Number((e.currentTarget as HTMLInputElement).value) })} />
            </label>
            <label class="fld">
              <span>Max</span>
              <input type="number" step="any" class="inp mono" value={selectedWidget.max ?? 100} oninput={(e) => updateWidget(selectedWidget.id, { max: Number((e.currentTarget as HTMLInputElement).value) })} />
            </label>
            <label class="fld">
              <span>Warn</span>
              <input type="number" step="any" class="inp mono" value={selectedWidget.warn ?? 80} oninput={(e) => updateWidget(selectedWidget.id, { warn: Number((e.currentTarget as HTMLInputElement).value) })} />
            </label>
          </div>
          <div class="fld">
            <span>Accent Color</span>
            <div class="sw-row">
              {#each PALETTE as col (col)}
                <button
                  type="button"
                  class="sw-btn {selectedWidget.color === col ? 'on' : ''}"
                  style="background:{col}"
                  aria-label="Color {col}"
                  onclick={() => updateWidget(selectedWidget.id, { color: col })}
                ></button>
              {/each}
            </div>
          </div>
          <div class="faint mono" style="font-size:10.5px;word-break:break-all">
            Source: {selectedWidget.sourceKey || selectedWidget.cameraId || "—"}
          </div>
          <button type="button" class="btn danger sm" style="margin-top:auto" onclick={() => removeWidget(selectedWidget.id)}>
            <Icon name="trash" />Remove Widget
          </button>
        </div>
      </aside>
    {/if}
  </div>
{/snippet}

{#if embedded}
  {@render bodyContent()}
{:else}
  <Page
    title="Telemetry Grid"
    crumb="Tools"
    grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);"
  >
    {#snippet chips()}
      <span class="chip {orionBoards.length > 0 ? 'ok' : 'neu'}">
        <span class="dot {orionBoards.length > 0 ? 'ok' : 'off'}"></span>
        {orionBoards.length} online {orionBoards.length === 1 ? "board" : "boards"}
      </span>
      <span class="chip neu mono">{widgets.length} widgets</span>
    {/snippet}
    {#snippet actions()}
      <button type="button" class="btn quiet" onclick={() => (showTree = !showTree)}>
        <Icon name="link" />{showTree ? "Hide Tree" : "Show Orion Tree"}
      </button>
      <button type="button" class="btn quiet" onclick={resetLayout}>Reset Grid</button>
    {/snippet}
    {@render bodyContent()}
  </Page>
{/if}

<style>
  .elastic-shell {
    flex: 1;
    min-height: 0;
    height: 100%;
    display: grid;
    grid-template-columns: 270px minmax(0, 1fr);
    gap: 10px;
  }
  .elastic-shell.no-tree {
    grid-template-columns: minmax(0, 1fr);
  }
  .elastic-shell.has-insp {
    grid-template-columns: 260px minmax(0, 1fr) 270px;
  }
  .elastic-shell.no-tree.has-insp {
    grid-template-columns: minmax(0, 1fr) 270px;
  }
  @media (max-width: 960px) {
    .elastic-shell,
    .elastic-shell.has-insp {
      grid-template-columns: 1fr;
    }
  }
  .tree-pane,
  .insp-pane {
    display: flex;
    flex-direction: column;
  }
  .tree-search {
    padding: 8px 10px;
    border-bottom: 1px solid var(--hairline);
  }
  .tree-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .tb-grp {
    border: 1px solid var(--hairline);
    border-radius: 6px;
    background: var(--inset);
    overflow: hidden;
  }
  .tb-head {
    width: 100%;
    border: 0;
    background: var(--glass);
    color: var(--fg);
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    font-size: 11.5px;
    cursor: pointer;
    text-align: left;
  }
  .tb-list {
    display: flex;
    flex-direction: column;
    padding: 4px;
    gap: 2px;
  }
  .tb-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 6px;
    border-radius: 4px;
    cursor: grab;
    font-size: 11px;
    transition: background 0.12s ease;
  }
  .tb-row:hover {
    background: var(--glass-hover, rgba(255, 255, 255, 0.05));
  }
  .drag-dots {
    color: var(--ink-3);
    font-size: 10px;
    letter-spacing: -1px;
  }
  .tb-info {
    flex: 1;
    min-width: 0;
    display: flex;
    justify-content: space-between;
    gap: 6px;
  }
  .tb-lbl {
    color: var(--fg);
  }
  .tb-val {
    font-size: 10px;
    flex-shrink: 0;
  }
  .tb-add {
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg);
    border-radius: 4px;
    width: 20px;
    height: 20px;
    line-height: 1;
    font-size: 13px;
    cursor: pointer;
    flex-shrink: 0;
  }
  .tb-add:hover {
    border-color: var(--accent);
    color: var(--accent-text, var(--accent));
  }
  .grid-stage {
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 2px;
    border-radius: 8px;
    transition: box-shadow 0.14s ease;
  }
  .grid-stage.drop-active {
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .elastic-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-radius: 6px;
    background: var(--bg-1, var(--glass));
    border: 1px solid var(--hairline);
  }
  .elastic-empty {
    margin: auto;
    max-width: 440px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 32px 24px;
    border: 1px dashed var(--line-2, var(--hairline));
    border-radius: 10px;
    background: var(--inset);
  }
  .elastic-empty h3 {
    margin: 0;
    font-size: 15px;
  }
  .elastic-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
    align-content: start;
  }
  @media (max-width: 1180px) {
    .elastic-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  @media (max-width: 720px) {
    .elastic-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .w-card {
    display: flex;
    flex-direction: column;
    background: var(--bg-1, var(--inset));
    border: 1px solid var(--hairline);
    border-radius: 8px;
    overflow: hidden;
    min-height: 184px;
    transition: border-color 0.14s ease, box-shadow 0.14s ease;
  }
  .w-card.span-1 { grid-column: span 1; }
  .w-card.span-2 { grid-column: span 2; }
  .w-card.span-3 { grid-column: 1 / -1; }
  @media (max-width: 720px) {
    .w-card.span-2, .w-card.span-3 { grid-column: span 1; }
  }
  .w-card.sel-card {
    border-color: var(--accent);
  }
  .w-card.drop-over {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 32%, transparent);
  }
  .w-head {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 6px 9px;
    background: var(--glass);
    border-bottom: 1px solid var(--hairline);
    cursor: grab;
    user-select: none;
  }
  .w-drag {
    color: var(--ink-3);
    font-size: 11px;
    letter-spacing: -1px;
  }
  .w-title-wrap {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }
  .w-title {
    font-size: 12px;
    font-weight: 600;
    color: var(--fg);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .w-board {
    font-size: 10px;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .w-btn {
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink-3);
    border-radius: 4px;
    padding: 1px 5px;
    font-size: 12px;
    line-height: 1.3;
    cursor: pointer;
  }
  .w-btn:hover,
  .w-btn.on-btn {
    background: var(--glass-hover, rgba(255, 255, 255, 0.08));
    color: var(--fg);
  }
  .w-btn.span-pill {
    font-family: var(--mono);
    font-size: 10px;
    border-color: var(--hairline);
  }
  .w-btn.del:hover {
    color: var(--err);
  }
  .w-body {
    flex: 1;
    padding: 10px;
    display: flex;
    flex-direction: column;
    justify-content: center;
    min-height: 0;
  }
  .gauge-box {
    display: flex;
    flex-direction: column;
    align-items: center;
    position: relative;
  }
  .gauge-svg {
    width: 156px;
    height: 112px;
  }
  .gauge-val {
    position: absolute;
    top: 48px;
    display: flex;
    align-items: baseline;
    gap: 3px;
  }
  .gauge-val .big {
    font-size: 22px;
    font-weight: 700;
  }
  .gauge-val .unit {
    font-size: 11px;
    color: var(--ink-3);
  }
  .gauge-range {
    width: 100%;
    max-width: 190px;
    display: flex;
    justify-content: space-between;
    font-size: 10px;
    color: var(--ink-3);
  }
  .compass-box {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
  }
  .compass-svg {
    width: 126px;
    height: 126px;
  }
  .compass-read {
    font-size: 14px;
    font-weight: 700;
  }
  .kpi-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 4px 6px;
  }
  .kpi-num {
    display: flex;
    align-items: baseline;
    gap: 6px;
    font-size: 30px;
    font-weight: 700;
    line-height: 1.1;
  }
  .kpi-unit {
    font-size: 13px;
    font-weight: 500;
    color: var(--ink-3);
  }
  .kpi-sub {
    font-size: 10.5px;
    color: var(--ink-3);
    word-break: break-all;
  }
  .kpi-bounds {
    display: flex;
    gap: 12px;
    font-size: 10.5px;
    color: var(--ink-2);
    padding-top: 4px;
    border-top: 1px solid var(--hairline);
  }
  .led-box,
  .toggle-box {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 8px 6px;
  }
  .led-orb {
    width: 26px;
    height: 26px;
    border-radius: 999px;
    background: var(--bg-3, #272c38);
    border: 2px solid var(--hairline);
    flex-shrink: 0;
  }
  .led-orb.ok.lit {
    background: var(--ok);
    border-color: var(--ok);
    box-shadow: 0 0 14px color-mix(in srgb, var(--ok) 55%, transparent);
  }
  .led-orb.warn.lit {
    background: var(--warn);
    border-color: var(--warn);
    box-shadow: 0 0 14px color-mix(in srgb, var(--warn) 55%, transparent);
  }
  .led-orb.err {
    background: var(--err);
    border-color: var(--err);
    box-shadow: 0 0 14px color-mix(in srgb, var(--err) 55%, transparent);
  }
  .led-state {
    font-size: 15px;
    font-weight: 700;
  }
  .slider-box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 4px;
  }
  .slider-top {
    display: flex;
    justify-content: space-between;
    font-size: 12px;
  }
  .imu-embed {
    min-height: 224px;
    display: flex;
    flex-direction: column;
  }
  .cam-embed {
    min-height: 196px;
    border-radius: 6px;
    overflow: hidden;
    background: #050608;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .cam-embed-img {
    width: 100%;
    height: 100%;
    max-height: 280px;
    object-fit: contain;
    display: block;
  }
  .cam-wait {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
  }
  .cam-foot-mini {
    font-size: 10px;
    padding-top: 4px;
    text-align: right;
  }
  .insp-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    overflow-y: auto;
  }
  .fld {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
    color: var(--ink-2);
  }
  .two-col {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .three-col {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
  }
  .sw-row {
    display: flex;
    gap: 6px;
  }
  .sw-btn {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 2px solid transparent;
    cursor: pointer;
  }
  .sw-btn.on {
    border-color: #ffffff;
    box-shadow: 0 0 0 1px var(--accent);
  }
  .sp { flex: 1; }
</style>
