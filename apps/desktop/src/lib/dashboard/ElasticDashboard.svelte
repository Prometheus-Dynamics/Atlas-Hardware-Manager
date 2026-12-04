<script lang="ts">
  // Elastic-style Multi-Device Orion Telemetry Grid:
  // - Standalone `#/dashboard` tool (across all connected Orion boards) OR embedded inside a board's Orion System tab
  // - Drag-and-drop reorderable & resizable (1/2/3-col span) live widgets persisted to localStorage
  // - Widget types: UnifiedChart (line), Radial Arc Gauge, KPI Numeric, Boolean/Health LED, 3D IMU, Live Camera
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import UnifiedChart from "../board/UnifiedChart.svelte";
  import ImuViewer from "../board/ImuViewer.svelte";
  import { call } from "../api/client";
  import { inventory, subscribeFast, topic } from "../stores/app.svelte";
  import type { BoardCamera, BoardReading, BoardView } from "../board/types";

  let {
    embedded = false,
    defaultBoardId = "",
  }: {
    embedded?: boolean;
    defaultBoardId?: string;
  } = $props();

  type WidgetKind = "chart" | "gauge" | "kpi" | "led" | "imu" | "camera";
  type WidgetDef = {
    id: string;
    kind: WidgetKind;
    title: string;
    boardId: string;
    /** For chart/gauge/kpi/led: `<device>.<reading>` */
    sourceKey: string;
    /** For camera: camera id or topic */
    cameraId?: string;
    unit?: string;
    span: 1 | 2 | 3;
    min?: number;
    max?: number;
    warn?: number;
    color?: string;
  };

  const STORAGE_KEY = $derived(
    embedded && defaultBoardId
      ? `atlas.elastic.widgets.v1:${defaultBoardId}`
      : "atlas.elastic.widgets.v1",
  );

  const PALETTE = [
    "var(--accent)",
    "var(--ok)",
    "var(--warn)",
    "#38bdf8",
    "#c084fc",
    "#fb923c",
  ];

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
  let loadedKey = "";
  let seededDefault = false;

  // Live fast-poll scalar cache keyed by `${boardId}::${scalarKey}`
  let fastValues = $state<Record<string, number>>({});
  // Live camera frames keyed by widget id
  let camFrames = $state<Record<string, { src: string; fps: number; status: "waiting" | "live" | "error" }>>({});

  // Modal state for "+ Add Widget"
  let showAdd = $state(false);
  let draftBoardId = $state("");
  let draftKind = $state<WidgetKind>("chart");
  let draftTitle = $state("");
  let draftSourceKey = $state("");
  let draftCameraId = $state("");
  let draftSpan = $state<1 | 2 | 3>(1);
  let draftMin = $state(0);
  let draftMax = $state(100);
  let draftWarn = $state(80);
  let draftColor = $state(PALETTE[0]!);

  // Drag-and-drop state
  let dragId = $state<string | null>(null);
  let overId = $state<string | null>(null);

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

  type SourceOption = {
    key: string;
    label: string;
    device: string;
    reading: BoardReading;
  };

  function readingsForBoard(id: string): SourceOption[] {
    const b = boardData(id);
    if (!b?.hardware) return [];
    const out: SourceOption[] = [];
    for (const dev of b.hardware) {
      const shortDev = dev.shown.replace(/^lemnos\./, "");
      for (const r of dev.readings) {
        out.push({
          key: `${dev.name}.${r.name}`,
          label: `${shortDev} · ${r.name.replaceAll("_", " ")}`,
          device: dev.name,
          reading: r,
        });
      }
    }
    return out;
  }

  function camerasForBoard(id: string): BoardCamera[] {
    return boardData(id)?.cameras ?? [];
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
    const fast = fastValues[`${w.boardId}::${w.sourceKey}`];
    if (typeof fast === "number" && Number.isFinite(fast)) return fast;
    const r = findReading(w.boardId, w.sourceKey);
    return r && typeof r.number === "number" && Number.isFinite(r.number) ? r.number : null;
  }

  function liveText(w: WidgetDef): string {
    const n = liveNumber(w);
    const r = findReading(w.boardId, w.sourceKey);
    if (n !== null) {
      const s = Number.isInteger(n) ? String(n) : Math.abs(n) >= 10 ? n.toFixed(1) : n.toFixed(2);
      return s;
    }
    return r?.text ?? "—";
  }

  function buildStarterWidgets(boardId: string): WidgetDef[] {
    const opts = readingsForBoard(boardId);
    const cams = camerasForBoard(boardId);
    const starter: WidgetDef[] = [];
    const pick = (pred: (o: SourceOption) => boolean) => opts.find(pred);

    const temp = pick((o) => /temp/i.test(o.key) && o.reading.number !== null);
    const power = pick(
      (o) =>
        (o.device.toLowerCase().includes("power") || o.reading.name === "power") &&
        (o.reading.name === "power" || o.reading.name === "bus_voltage") &&
        o.reading.number !== null,
    );
    const volt = pick((o) => o.reading.name === "bus_voltage" && o.reading.number !== null);
    const anyNum = opts.find((o) => o.reading.number !== null && o !== temp && o !== power);

    if (cams.length > 0) {
      starter.push({
        id: `w-cam-${Date.now()}`,
        kind: "camera",
        title: cams[0]!.name,
        boardId,
        sourceKey: "",
        cameraId: cams[0]!.id,
        span: 2,
      });
    }
    starter.push({
      id: `w-imu-${Date.now() + 1}`,
      kind: "imu",
      title: "3D Attitude",
      boardId,
      sourceKey: "imu",
      span: 1,
    });
    if (temp) {
      starter.push({
        id: `w-temp-${Date.now() + 2}`,
        kind: "gauge",
        title: "SoC Temperature",
        boardId,
        sourceKey: temp.key,
        unit: temp.reading.unit ?? "°C",
        span: 1,
        min: 20,
        max: 95,
        warn: 75,
        color: "var(--accent)",
      });
    }
    if (power) {
      starter.push({
        id: `w-pwr-${Date.now() + 3}`,
        kind: "chart",
        title: power.label,
        boardId,
        sourceKey: power.key,
        unit: power.reading.unit ?? "W",
        span: 2,
        color: "var(--ok)",
      });
    } else if (anyNum) {
      starter.push({
        id: `w-num-${Date.now() + 3}`,
        kind: "chart",
        title: anyNum.label,
        boardId,
        sourceKey: anyNum.key,
        unit: anyNum.reading.unit ?? "",
        span: 2,
        color: "var(--ok)",
      });
    }
    if (volt) {
      starter.push({
        id: `w-v-${Date.now() + 4}`,
        kind: "kpi",
        title: "Bus Voltage",
        boardId,
        sourceKey: volt.key,
        unit: volt.reading.unit ?? "V",
        span: 1,
        color: "#38bdf8",
      });
    }
    return starter;
  }

  // Load persisted layout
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

  // Auto-open referenced Orion boards when running standalone
  $effect(() => {
    if (embedded) return;
    const ids = new Set<string>();
    for (const w of widgets) if (w.boardId) ids.add(w.boardId);
    for (const b of orionBoards) ids.add(b.id);
    if (draftBoardId) ids.add(draftBoardId);
    const opened: string[] = [];
    for (const id of ids) {
      if (allDevices.some((d) => d.id === id && d.presence === "online")) {
        opened.push(id);
        void call("board.open", { id }).catch(() => {});
      }
    }
    return () => {
      for (const id of opened) {
        void call("board.close", { id }).catch(() => {});
      }
    };
  });

  // Seed default widgets once the first board's hardware snapshot arrives (only if layout is empty)
  $effect(() => {
    if (seededDefault || widgets.length > 0) return;
    const targetId = defaultBoardId || orionBoards[0]?.id || "";
    if (!targetId) return;
    const b = boardData(targetId);
    if (!b || ((b.hardware?.length ?? 0) === 0 && (b.cameras?.length ?? 0) === 0)) return;
    seededDefault = true;
    const built = buildStarterWidgets(targetId);
    if (built.length > 0) {
      widgets = built;
      saveWidgets(built);
    }
  });

  // Subscribe to 30 Hz fast telemetry for all boards currently on the grid
  $effect(() => {
    const ids = Array.from(new Set(widgets.map((w) => w.boardId).filter(Boolean)));
    const unsubs: (() => void)[] = [];
    let lastFlush = 0;
    const pending: Record<string, number> = {};
    for (const bid of ids) {
      unsubs.push(
        subscribeFast(bid, (frame) => {
          for (const [k, v] of Object.entries(frame.scalars)) {
            if (typeof v === "number" && Number.isFinite(v)) {
              pending[`${bid}::${k}`] = v;
            }
          }
          const now = performance.now();
          if (now - lastFlush >= 120) {
            lastFlush = now;
            fastValues = { ...fastValues, ...pending };
          }
        }),
      );
    }
    return () => {
      for (const u of unsubs) u();
    };
  });

  // Poll live camera frames for any `camera` widgets
  $effect(() => {
    const camWidgets = widgets.filter((w) => w.kind === "camera");
    if (camWidgets.length === 0) return;
    let alive = true;
    const lastAt: Record<string, number> = {};

    const pollOne = async (w: WidgetDef) => {
      const cams = camerasForBoard(w.boardId);
      const cam = cams.find((c) => c.id === w.cameraId) ?? cams[0];
      if (!cam) return;
      if (cam.kind === "http") {
        camFrames = { ...camFrames, [w.id]: { src: cam.url, fps: 30, status: "live" } };
        return;
      }
      try {
        const frame = await call<{ mime: string; data_base64?: string; data?: string } | null>(
          "board.camera.frame",
          { id: w.boardId, topic: cam.topic, field: cam.field },
        );
        if (!alive) return;
        const b64 = frame?.data_base64 ?? frame?.data;
        if (b64) {
          const now = performance.now();
          const prev = lastAt[w.id] ?? 0;
          const fps = prev > 0 && now - prev > 15 ? Math.round(1000 / (now - prev)) : 0;
          lastAt[w.id] = now;
          camFrames = {
            ...camFrames,
            [w.id]: { src: `data:${frame!.mime};base64,${b64}`, fps, status: "live" },
          };
        }
      } catch {
        if (alive) {
          camFrames = {
            ...camFrames,
            [w.id]: { src: camFrames[w.id]?.src ?? "", fps: 0, status: "error" },
          };
        }
      }
    };

    const tickAll = () => {
      for (const w of camWidgets) void pollOne(w);
    };
    tickAll();
    const timer = setInterval(tickAll, 140);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  function openAddModal() {
    draftBoardId = defaultBoardId || orionBoards[0]?.id || "";
    draftKind = "chart";
    draftSpan = 1;
    draftColor = PALETTE[widgets.length % PALETTE.length]!;
    const opts = readingsForBoard(draftBoardId);
    const firstNum = opts.find((o) => o.reading.number !== null) ?? opts[0];
    draftSourceKey = firstNum?.key ?? "";
    draftTitle = firstNum?.label ?? "Live Metric";
    const cams = camerasForBoard(draftBoardId);
    draftCameraId = cams[0]?.id ?? "";
    draftMin = firstNum?.reading.low ?? 0;
    draftMax = firstNum?.reading.high ?? 100;
    draftWarn = firstNum?.reading.warn_high ?? 80;
    showAdd = true;
  }

  function onDraftBoardChange(nextBoard: string) {
    draftBoardId = nextBoard;
    const opts = readingsForBoard(nextBoard);
    const first = opts.find((o) => o.reading.number !== null) ?? opts[0];
    draftSourceKey = first?.key ?? "";
    if (draftKind !== "imu" && draftKind !== "camera") {
      draftTitle = first?.label ?? "Live Metric";
    }
    const cams = camerasForBoard(nextBoard);
    draftCameraId = cams[0]?.id ?? "";
  }

  function onDraftSourceChange(key: string) {
    draftSourceKey = key;
    const opt = readingsForBoard(draftBoardId).find((o) => o.key === key);
    if (opt) {
      draftTitle = opt.label;
      if (opt.reading.low !== null) draftMin = opt.reading.low;
      if (opt.reading.high !== null) draftMax = opt.reading.high;
      if (opt.reading.warn_high !== null) draftWarn = opt.reading.warn_high;
    }
  }

  function commitAddWidget() {
    if (!draftBoardId) return;
    const opt = readingsForBoard(draftBoardId).find((o) => o.key === draftSourceKey);
    const cam = camerasForBoard(draftBoardId).find((c) => c.id === draftCameraId);
    const next: WidgetDef = {
      id: `w-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      kind: draftKind,
      title:
        draftTitle.trim() ||
        (draftKind === "imu"
          ? "3D Attitude"
          : draftKind === "camera"
            ? (cam?.name ?? "Live Camera")
            : (opt?.label ?? "Telemetry")),
      boardId: draftBoardId,
      sourceKey: draftKind === "imu" ? "imu" : draftKind === "camera" ? "" : draftSourceKey,
      cameraId: draftKind === "camera" ? draftCameraId : undefined,
      unit: opt?.reading.unit ?? "",
      span: draftSpan,
      min: draftMin,
      max: draftMax,
      warn: draftWarn,
      color: draftColor,
    };
    widgets = [...widgets, next];
    saveWidgets(widgets);
    showAdd = false;
  }

  function removeWidget(id: string) {
    widgets = widgets.filter((w) => w.id !== id);
    saveWidgets(widgets);
  }

  function cycleSpan(id: string) {
    widgets = widgets.map((w) => {
      if (w.id !== id) return w;
      const nextSpan: 1 | 2 | 3 = w.span === 1 ? 2 : w.span === 2 ? 3 : 1;
      return { ...w, span: nextSpan };
    });
    saveWidgets(widgets);
  }

  function moveWidget(id: string, dir: -1 | 1) {
    const idx = widgets.findIndex((w) => w.id === id);
    const target = idx + dir;
    if (idx < 0 || target < 0 || target >= widgets.length) return;
    const copy = [...widgets];
    const [item] = copy.splice(idx, 1);
    copy.splice(target, 0, item!);
    widgets = copy;
    saveWidgets(widgets);
  }

  function onDropOn(targetId: string) {
    if (!dragId || dragId === targetId) {
      dragId = null;
      overId = null;
      return;
    }
    const from = widgets.findIndex((w) => w.id === dragId);
    const to = widgets.findIndex((w) => w.id === targetId);
    if (from >= 0 && to >= 0) {
      const copy = [...widgets];
      const [item] = copy.splice(from, 1);
      copy.splice(to, 0, item!);
      widgets = copy;
      saveWidgets(widgets);
    }
    dragId = null;
    overId = null;
  }

  function resetLayout() {
    const targetId = defaultBoardId || orionBoards[0]?.id || "";
    const fresh = targetId ? buildStarterWidgets(targetId) : [];
    widgets = fresh;
    saveWidgets(fresh);
  }

  function gaugeArc(val: number | null, min = 0, max = 100) {
    const span = Math.max(1e-6, max - min);
    const frac = val === null ? 0 : Math.max(0, Math.min(1, (val - min) / span));
    const total = 220; // arc length for 240° sweep at r=52.5
    return { frac, dash: `${(frac * total).toFixed(1)} ${total}` };
  }

  function boolOn(w: WidgetDef): { active: boolean; tone: "ok" | "warn" | "err" | "neu"; label: string } {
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
      return { active, tone: active ? "ok" : "neu", label: active ? `ON (${n.toFixed(1)})` : "OFF" };
    }
    return { active: false, tone: "neu", label: r?.text || "STANDBY" };
  }
</script>

{#snippet bodyContent()}
  <div class="elastic-wrap" data-elastic-grid>
    {#if embedded}
      <div class="elastic-bar">
        <span class="chip neu">{widgets.length} widgets</span>
        <span class="muted">Drag cards to reorder · click span badge to resize</span>
        <span class="sp"></span>
        <button type="button" class="btn sm quiet" onclick={resetLayout}>Reset Grid</button>
        <button type="button" class="btn sm pri" onclick={openAddModal}>
          <Icon name="plus" />Add Widget
        </button>
      </div>
    {/if}

    {#if widgets.length === 0}
      <div class="elastic-empty">
        <Icon name="grid" sm={false} />
        <h3>Build your live Orion Telemetry Grid</h3>
        <p class="muted">
          Combine live line charts, radial gauges, KPI readouts, 3D IMU views, and camera streams from any connected Orion board.
        </p>
        <div class="row">
          <button type="button" class="btn pri" onclick={openAddModal}>
            <Icon name="plus" />Add First Widget
          </button>
          {#if orionBoards.length > 0}
            <button type="button" class="btn" onclick={resetLayout}>Auto-Populate From {orionBoards[0]?.name}</button>
          {/if}
        </div>
      </div>
    {:else}
      <div class="elastic-grid">
        {#each widgets as w (w.id)}
          {@const b = boardData(w.boardId)}
          {@const reading = findReading(w.boardId, w.sourceKey)}
          {@const val = liveNumber(w)}
          <article
            class="w-card span-{w.span} {overId === w.id ? 'drop-over' : ''}"
            draggable="true"
            ondragstart={() => (dragId = w.id)}
            ondragend={() => { dragId = null; overId = null; }}
            ondragover={(e) => { e.preventDefault(); overId = w.id; }}
            ondragleave={() => { if (overId === w.id) overId = null; }}
            ondrop={(e) => { e.preventDefault(); onDropOn(w.id); }}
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
              <button type="button" class="w-btn" title="Move earlier" onclick={() => moveWidget(w.id, -1)}>‹</button>
              <button type="button" class="w-btn" title="Move later" onclick={() => moveWidget(w.id, 1)}>›</button>
              <button type="button" class="w-btn span-pill" title="Cycle width (1 / 2 / 3 cols)" onclick={() => cycleSpan(w.id)}>
                {w.span}×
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
                      color: w.color ?? "var(--accent)",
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
                    <path
                      d="M 24 88 A 52.5 52.5 0 1 1 116 88"
                      fill="none"
                      stroke="var(--bg-3)"
                      stroke-width="11"
                      stroke-linecap="round"
                    />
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
              {:else if w.kind === "kpi"}
                <div class="kpi-box">
                  <div class="kpi-num">
                    <span class="mono">{liveText(w)}</span>
                    <span class="kpi-unit">{w.unit || reading?.unit || ""}</span>
                  </div>
                  <div class="kpi-sub mono">{w.sourceKey}</div>
                  {#if reading?.history && reading.history.length > 1}
                    {@const minV = Math.min(...reading.history)}
                    {@const maxV = Math.max(...reading.history)}
                    <div class="kpi-bounds mono">
                      <span>min {minV.toFixed(1)}</span>
                      <span>max {maxV.toFixed(1)}</span>
                    </div>
                  {/if}
                </div>
              {:else if w.kind === "led"}
                {@const st = boolOn(w)}
                <div class="led-box">
                  <div class="led-orb {st.tone} {st.active ? 'lit' : ''}"></div>
                  <div class="led-meta">
                    <div class="led-state mono">{st.label}</div>
                    <div class="kpi-sub mono">{w.sourceKey}</div>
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
                    <span class="cam-badge mono">{cf.fps > 0 ? `${cf.fps} fps` : "LIVE"}</span>
                  {:else}
                    <div class="cam-wait muted">
                      <Icon name="camera" />
                      <span>Waiting for {w.title}…</span>
                    </div>
                  {/if}
                </div>
              {/if}
            </div>
          </article>
        {/each}
      </div>
    {/if}
  </div>

  {#if showAdd}
    <div
      class="modal-bg"
      role="dialog"
      aria-modal="true"
      aria-label="Add telemetry widget"
      tabindex="-1"
      onclick={(e) => { if (e.target === e.currentTarget) showAdd = false; }}
      onkeydown={(e) => { if (e.key === "Escape") showAdd = false; }}
    >
      <div class="modal-card">
        <div class="ph">
          <h2>Add Telemetry Widget</h2>
          <span class="sp"></span>
          <button type="button" class="btn sm quiet" onclick={() => (showAdd = false)}>Close</button>
        </div>
        <div class="modal-body">
          <label class="fld">
            <span>Orion Board</span>
            <select
              value={draftBoardId}
              onchange={(e) => onDraftBoardChange((e.currentTarget as HTMLSelectElement).value)}
            >
              {#if orionBoards.length === 0}
                <option value="">No online Orion boards</option>
              {:else}
                {#each orionBoards as b (b.id)}
                  <option value={b.id}>{b.name} {b.ip ? `(${b.ip})` : ""}</option>
                {/each}
              {/if}
            </select>
          </label>

          <label class="fld">
            <span>Widget Type</span>
            <select bind:value={draftKind}>
              <option value="chart">Live Line Chart (30 Hz)</option>
              <option value="gauge">Radial Arc Gauge</option>
              <option value="kpi">Numeric KPI Tile</option>
              <option value="led">Boolean / Health LED</option>
              <option value="imu">3D IMU Orientation</option>
              <option value="camera">Live Camera Stream</option>
            </select>
          </label>

          {#if draftKind === "camera"}
            {@const cams = camerasForBoard(draftBoardId)}
            <label class="fld">
              <span>Camera Stream</span>
              <select bind:value={draftCameraId}>
                {#if cams.length === 0}
                  <option value="">No cameras discovered on this board</option>
                {:else}
                  {#each cams as c (c.id)}
                    <option value={c.id}>{c.name}</option>
                  {/each}
                {/if}
              </select>
            </label>
          {:else if draftKind !== "imu"}
            {@const opts = readingsForBoard(draftBoardId)}
            <label class="fld">
              <span>Orion Reading / Topic</span>
              <select
                value={draftSourceKey}
                onchange={(e) => onDraftSourceChange((e.currentTarget as HTMLSelectElement).value)}
              >
                {#if opts.length === 0}
                  <option value="">Loading board telemetry…</option>
                {:else}
                  {#each opts as o (o.key)}
                    <option value={o.key}>{o.label} ({o.key})</option>
                  {/each}
                {/if}
              </select>
            </label>
          {/if}

          <div class="two-col">
            <label class="fld">
              <span>Widget Title</span>
              <input type="text" bind:value={draftTitle} placeholder="e.g. Bus Power" />
            </label>
            <label class="fld">
              <span>Column Width</span>
              <select bind:value={draftSpan}>
                <option value={1}>1 Column (Compact)</option>
                <option value={2}>2 Columns (Wide)</option>
                <option value={3}>3 Columns (Full Row)</option>
              </select>
            </label>
          </div>

          {#if draftKind === "gauge" || draftKind === "chart"}
            <div class="three-col">
              <label class="fld">
                <span>Min</span>
                <input type="number" step="any" bind:value={draftMin} />
              </label>
              <label class="fld">
                <span>Max</span>
                <input type="number" step="any" bind:value={draftMax} />
              </label>
              <label class="fld">
                <span>Warn Threshold</span>
                <input type="number" step="any" bind:value={draftWarn} />
              </label>
            </div>
          {/if}

          <div class="modal-foot">
            <button type="button" class="btn quiet" onclick={() => (showAdd = false)}>Cancel</button>
            <button type="button" class="btn pri" disabled={!draftBoardId} onclick={commitAddWidget}>
              <Icon name="plus" />Add to Grid
            </button>
          </div>
        </div>
      </div>
    </div>
  {/if}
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
      <span class="chip neu">{widgets.length} widgets</span>
    {/snippet}
    {#snippet actions()}
      <button type="button" class="btn quiet" onclick={resetLayout}>Reset Grid</button>
      <button type="button" class="btn pri" onclick={openAddModal}>
        <Icon name="plus" />Add Widget
      </button>
    {/snippet}
    {@render bodyContent()}
  </Page>
{/if}

<style>
  .elastic-wrap {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    height: 100%;
    overflow: auto;
    padding: 2px;
  }
  .elastic-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-radius: 6px;
    background: var(--bg-1);
    border: 1px solid var(--line);
    font-size: 12px;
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
    border: 1px dashed var(--line-2);
    border-radius: 10px;
    background: var(--bg-1);
  }
  .elastic-empty h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .elastic-empty p {
    margin: 0;
    font-size: 12.5px;
    line-height: 1.5;
  }
  .elastic-empty .row {
    display: flex;
    gap: 8px;
    margin-top: 6px;
  }
  .elastic-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
    align-content: start;
  }
  @media (max-width: 1120px) {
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
    background: var(--bg-1);
    border: 1px solid var(--line);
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
  .w-card.drop-over {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 32%, transparent);
  }
  .w-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    background: var(--bg-2);
    border-bottom: 1px solid var(--line);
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
    gap: 7px;
    min-width: 0;
  }
  .w-title {
    font-size: 12px;
    font-weight: 600;
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .w-board {
    font-size: 10.5px;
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
  .w-btn:hover {
    background: var(--bg-3);
    color: var(--ink);
  }
  .w-btn.span-pill {
    font-family: var(--mono);
    font-size: 10px;
    border-color: var(--line);
  }
  .w-btn.del:hover {
    color: var(--err);
    border-color: color-mix(in srgb, var(--err) 40%, transparent);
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
    color: var(--ink);
  }
  .gauge-val .unit {
    font-size: 11px;
    color: var(--ink-3);
  }
  .gauge-range {
    width: 100%;
    max-width: 180px;
    display: flex;
    justify-content: space-between;
    font-size: 10px;
    color: var(--ink-3);
    margin-top: -4px;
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
    font-size: 32px;
    font-weight: 700;
    color: var(--ink);
    line-height: 1.1;
  }
  .kpi-unit {
    font-size: 13px;
    font-weight: 500;
    color: var(--ink-3);
  }
  .kpi-sub {
    font-size: 11px;
    color: var(--ink-3);
    word-break: break-all;
  }
  .kpi-bounds {
    display: flex;
    gap: 12px;
    font-size: 10.5px;
    color: var(--ink-2);
    padding-top: 4px;
    border-top: 1px solid var(--line);
  }
  .led-box {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 8px 6px;
  }
  .led-orb {
    width: 26px;
    height: 26px;
    border-radius: 999px;
    background: var(--bg-3);
    border: 2px solid var(--line-2);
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
    font-size: 16px;
    font-weight: 700;
    color: var(--ink);
  }
  .imu-embed {
    min-height: 230px;
    display: flex;
    flex-direction: column;
  }
  .cam-embed {
    position: relative;
    min-height: 185px;
    border-radius: 6px;
    overflow: hidden;
    background: var(--bg-0);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .cam-embed-img {
    width: 100%;
    height: 100%;
    max-height: 260px;
    object-fit: contain;
    display: block;
  }
  .cam-badge {
    position: absolute;
    top: 6px;
    right: 6px;
    font-size: 10px;
    padding: 2px 6px;
    border-radius: 4px;
    background: color-mix(in srgb, var(--bg-0) 80%, transparent);
    color: var(--ok);
    border: 1px solid color-mix(in srgb, var(--ok) 40%, transparent);
  }
  .cam-wait {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
  }
  .modal-bg {
    position: fixed;
    inset: 0;
    z-index: 90;
    background: rgba(0, 0, 0, 0.58);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }
  .modal-card {
    width: 100%;
    max-width: 480px;
    background: var(--bg-1);
    border: 1px solid var(--line-2);
    border-radius: 10px;
    overflow: hidden;
    box-shadow: 0 18px 48px rgba(0, 0, 0, 0.45);
  }
  .modal-body {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 11px;
  }
  .fld {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11.5px;
    color: var(--ink-2);
  }
  .fld select,
  .fld input {
    background: var(--bg-0);
    border: 1px solid var(--line);
    border-radius: 5px;
    color: var(--ink);
    padding: 6px 8px;
    font-size: 12.5px;
  }
  .two-col {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .three-col {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
  }
  .modal-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 6px;
    border-top: 1px solid var(--line);
  }
  .sp { flex: 1; }
  .muted { color: var(--ink-3); }
</style>
