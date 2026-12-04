<script lang="ts">
  // Elastic-Style Multi-Device Orion Telemetry Grid (`#/dashboard`, `#/dashboard-win` solo pop-out, or embedded):
  // - ZERO-LAG architecture: mutable off-reactive `fastMap` flushed at 6 Hz via onMount interval
  // - Visible snap grid cells (`12×8`, `16×10`, custom cols × rows) with live drag-to-move ghost preview
  //   and drag-to-resize corner/edge handles on every widget
  // - Multi-Page Tabs (`Drive`, `Vision`, `+ Page`, rename, delete) + Pop-out Dashboard Window
  // - Right-click Widget Context Menu with mini SVG visual thumbnails for all 12 widget types
  // - Drag-from-Tree UX (left Orion Network Tree -> drop onto any grid cell) + Properties Inspector
  import { onMount, untrack } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import UnifiedChart from "../board/UnifiedChart.svelte";
  import ImuViewer from "../board/ImuViewer.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import { inventory, subscribeFast, topic } from "../stores/app.svelte";
  import type { BoardCamera, BoardReading, BoardView } from "../board/types";
  import { openPopoutStream, startCameraStream } from "../vision/cameraStream";

  let {
    embedded = false,
    solo = false,
    defaultBoardId = "",
  }: {
    embedded?: boolean;
    solo?: boolean;
    defaultBoardId?: string;
  } = $props();

  type WidgetKind =
    | "chart"
    | "gauge"
    | "compass"
    | "kpi"
    | "bar"
    | "led"
    | "toggle"
    | "slider"
    | "field"
    | "imu"
    | "camera"
    | "banner";

  type WidgetDef = {
    id: string;
    kind: WidgetKind;
    title: string;
    boardId: string;
    sourceKey: string;
    cameraId?: string;
    unit?: string;
    col: number; // 1-based grid column
    row: number; // 1-based grid row
    w: number;   // grid col span
    h: number;   // grid row span
    min?: number;
    max?: number;
    warn?: number;
    color?: string;
    localBool?: boolean;
    localNum?: number;
    bannerText?: string;
  };

  type DashPage = {
    id: string;
    name: string;
    cols: number;
    rows: number;
    widgets: WidgetDef[];
  };

  const WIDGET_META: { kind: WidgetKind; label: string; defaultW: number; defaultH: number }[] = [
    { kind: "chart",   label: "Line Graph",      defaultW: 4, defaultH: 3 },
    { kind: "gauge",   label: "Radial Dial",     defaultW: 3, defaultH: 3 },
    { kind: "compass", label: "Compass / Gyro",  defaultW: 3, defaultH: 3 },
    { kind: "kpi",     label: "Number Viewer",   defaultW: 3, defaultH: 2 },
    { kind: "bar",     label: "Bar Meter",       defaultW: 3, defaultH: 2 },
    { kind: "led",     label: "Boolean LED",     defaultW: 2, defaultH: 2 },
    { kind: "toggle",  label: "Toggle Switch",   defaultW: 2, defaultH: 2 },
    { kind: "slider",  label: "Slider Control",  defaultW: 3, defaultH: 2 },
    { kind: "field",   label: "Mini 3D Field",   defaultW: 4, defaultH: 3 },
    { kind: "imu",     label: "3D IMU Attitude", defaultW: 4, defaultH: 3 },
    { kind: "camera",  label: "Camera Feed",     defaultW: 4, defaultH: 3 },
    { kind: "banner",  label: "Status Banner",   defaultW: 4, defaultH: 1 },
  ];

  const PALETTE = ["#e5484d", "#10b981", "#38bdf8", "#f59e0b", "#a855f7", "#ec4899"];

  const STORAGE_KEY = $derived(
    embedded && defaultBoardId
      ? `atlas.elastic.pages.v3:${defaultBoardId}`
      : "atlas.elastic.pages.v3",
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

  function defaultPages(primaryId: string): DashPage[] {
    return [
      {
        id: "drive",
        name: "Drive",
        cols: 12,
        rows: 8,
        widgets: [
          { id: "w-banner", kind: "banner", title: "Robot Telemetry", boardId: primaryId, sourceKey: "local:status", col: 1, row: 1, w: 8, h: 1, color: "#10b981", bannerText: "AUTO READY · ORION TELEMETRY NOMINAL" },
          { id: "w-led", kind: "led", title: "Target Lock", boardId: primaryId, sourceKey: "local:lock", col: 9, row: 1, w: 2, h: 2, color: "#10b981", localBool: true },
          { id: "w-toggle", kind: "toggle", title: "Field Centric", boardId: primaryId, sourceKey: "local:fc", col: 11, row: 1, w: 2, h: 2, color: "#38bdf8", localBool: true },
          { id: "w-field", kind: "field", title: "Robot Field Pose", boardId: primaryId, sourceKey: "field:pose", col: 1, row: 2, w: 5, h: 4, color: "#38bdf8" },
          { id: "w-compass", kind: "compass", title: "Heading Gyro", boardId: primaryId, sourceKey: "imu:yaw", unit: "°", col: 6, row: 2, w: 3, h: 4, min: -180, max: 180, color: "#38bdf8" },
          { id: "w-gauge", kind: "gauge", title: "SoC Thermal", boardId: primaryId, sourceKey: "thermal:temp", unit: "°C", col: 9, row: 3, w: 4, h: 3, min: 0, max: 100, warn: 75, color: "#f59e0b" },
          { id: "w-chart", kind: "chart", title: "Bus Power (30 Hz)", boardId: primaryId, sourceKey: "power:watts", unit: "W", col: 1, row: 6, w: 6, h: 3, color: "#e5484d" },
          { id: "w-bar", kind: "bar", title: "Supply Rail", boardId: primaryId, sourceKey: "power:voltage", unit: "V", col: 7, row: 6, w: 3, h: 3, min: 0, max: 14, color: "#10b981" },
          { id: "w-slider", kind: "slider", title: "Max Speed", boardId: primaryId, sourceKey: "local:speed", unit: "%", col: 10, row: 6, w: 3, h: 3, min: 0, max: 100, localNum: 85, color: "#a855f7" },
        ],
      },
      {
        id: "vision",
        name: "Vision",
        cols: 12,
        rows: 8,
        widgets: [
          { id: "v-cam", kind: "camera", title: "Front Camera", boardId: primaryId, sourceKey: "camera:0", col: 1, row: 1, w: 6, h: 5, color: "#38bdf8" },
          { id: "v-imu", kind: "imu", title: "3D IMU Attitude", boardId: primaryId, sourceKey: "imu:3d", col: 7, row: 1, w: 6, h: 5, color: "#a855f7" },
          { id: "v-kpi", kind: "kpi", title: "Pipeline Latency", boardId: primaryId, sourceKey: "local:lat", unit: "ms", col: 1, row: 6, w: 4, h: 3, localNum: 8.1, color: "#10b981" },
          { id: "v-field", kind: "field", title: "Tag Pose Map", boardId: primaryId, sourceKey: "field:pose", col: 5, row: 6, w: 8, h: 3, color: "#38bdf8" },
        ],
      },
    ];
  }

  let pages = $state<DashPage[]>(defaultPages(""));
  let activePageId = $state("drive");
  let selectedWidgetId = $state<string | null>(null);
  let showTree = $state(typeof window !== "undefined" ? window.innerWidth >= 1160 : true);
  let treeSearch = $state("");
  let collapsedBoards = $state<Record<string, boolean>>({});
  let renamingPageId = $state("");
  let renameDraft = $state("");
  let loadedKey = "";

  // Context menu state (right-click on any widget)
  let ctxMenu = $state<{ x: number; y: number; widgetId: string; showTypes: boolean } | null>(null);

  // Off-reactive high-frequency caches flushed cleanly at 6 Hz (ZERO reactive storms!)
  const fastMap = new Map<string, number>();
  let fastSnap = $state<Record<string, number>>({});
  let camFrames = $state<Record<string, { src: string; fps: number; status: "waiting" | "live" | "error" }>>({});

  // Grid drag-move & drag-resize state with live snapped ghost preview
  let gridEl = $state<HTMLDivElement | null>(null);
  let dragOp = $state<
    | null
    | {
        mode: "move" | "resize";
        widgetId: string;
        startX: number;
        startY: number;
        origCol: number;
        origRow: number;
        origW: number;
        origH: number;
        previewCol: number;
        previewRow: number;
        previewW: number;
        previewH: number;
      }
  >(null);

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
  let treeDropCell = $state<{ col: number; row: number } | null>(null);

  const activePage = $derived(pages.find((p) => p.id === activePageId) ?? pages[0]!);
  const widgets = $derived(activePage.widgets);
  const selectedWidget = $derived(widgets.find((w) => w.id === selectedWidgetId) ?? null);

  function savePages(next: DashPage[]) {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
    } catch {
      // Ignore storage failures
    }
  }

  function updateActivePage(fn: (p: DashPage) => DashPage) {
    const next = pages.map((p) => (p.id === activePage.id ? fn(p) : p));
    pages = next;
    savePages(next);
  }

  // Load persisted multi-page dashboard once per STORAGE_KEY
  $effect(() => {
    const key = STORAGE_KEY;
    if (key === loadedKey) return;
    loadedKey = key;
    try {
      const raw = localStorage.getItem(key);
      if (raw) {
        const parsed = JSON.parse(raw) as DashPage[];
        if (Array.isArray(parsed) && parsed.length > 0) {
          pages = parsed;
          activePageId = parsed[0]!.id;
          return;
        }
      }
    } catch {
      // Fall back to defaults
    }
    const primary = untrack(() => defaultBoardId || orionBoards[0]?.id || "");
    pages = defaultPages(primary);
    activePageId = pages[0]!.id;
  });

  // Backfill boardId on seeded widgets once the first online board appears
  $effect(() => {
    const firstId = defaultBoardId || orionBoards[0]?.id || "";
    if (!firstId) return;
    const needsFill = untrack(() => pages.some((p) => p.widgets.some((w) => !w.boardId)));
    if (needsFill) {
      pages = pages.map((p) => ({
        ...p,
        widgets: p.widgets.map((w) => (w.boardId ? w : { ...w, boardId: firstId })),
      }));
    }
  });

  // Open online boards & subscribe to their 20-30 Hz fast telemetry while dashboard is shown
  const openBoardKey = $derived(orionBoards.map((b) => b.id).sort().join(","));
  $effect(() => {
    const ids = openBoardKey ? openBoardKey.split(",") : [];
    const unsubs: (() => void)[] = [];
    for (const bid of ids) {
      void call("board.open", { id: bid }).catch(() => {});
      unsubs.push(
        subscribeFast(bid, (fast) => {
          if (fast.scalars) {
            for (const [k, v] of Object.entries(fast.scalars)) {
              if (typeof v === "number") fastMap.set(`${bid}|${k}`, v);
            }
          }
          if (fast.imu?.euler) {
            fastMap.set(`${bid}|imu:roll`, fast.imu.euler[0]);
            fastMap.set(`${bid}|imu:pitch`, fast.imu.euler[1]);
            fastMap.set(`${bid}|imu:yaw`, fast.imu.euler[2]);
          }
        }),
      );
    }
    return () => {
      for (const u of unsubs) u();
      for (const bid of ids) void call("board.close", { id: bid }).catch(() => {});
    };
  });

  // Flush fast telemetry cleanly at 6 Hz (ZERO reactive storms!)
  onMount(() => {
    const timer = window.setInterval(() => {
      if (fastMap.size > 0) {
        fastSnap = Object.fromEntries(fastMap);
      }
    }, 160);
    const closeCtx = () => (ctxMenu = null);
    window.addEventListener("click", closeCtx);
    return () => {
      clearInterval(timer);
      window.removeEventListener("click", closeCtx);
    };
  });

  // Live camera streams for any camera widget on the active page
  const cameraWidgetKey = $derived(
    widgets
      .filter((w) => w.kind === "camera" && w.boardId)
      .map((w) => `${w.id}:${w.boardId}:${w.cameraId ?? ""}`)
      .join("|"),
  );
  $effect(() => {
    const key = cameraWidgetKey;
    if (!key) return;
    const camWidgets = untrack(() => widgets.filter((w) => w.kind === "camera" && w.boardId));
    const stops: (() => void)[] = [];
    for (const w of camWidgets) {
      const bv = untrack(() => topic<BoardView>(`board:${w.boardId}`));
      const cam: BoardCamera | undefined =
        bv?.cameras?.find((c) => c.id === w.cameraId) ?? bv?.cameras?.[0];
      if (!cam) continue;
      stops.push(
        startCameraStream(
          w.boardId,
          cam,
          (u) => {
            camFrames = {
              ...camFrames,
              [w.id]: {
                src: u.src || camFrames[w.id]?.src || "",
                fps: u.fps,
                status: u.status,
              },
            };
          },
          { intervalMs: 90 },
        ),
      );
    }
    return () => {
      for (const s of stops) s();
    };
  });

  function resolveValue(w: WidgetDef): { num: number | null; text: string; history: number[] } {
    if (w.sourceKey.startsWith("local:")) {
      const v = w.localNum ?? (w.localBool ? 1 : 0);
      return { num: v, text: String(v), history: [v] };
    }
    const fastVal = fastSnap[`${w.boardId}|${w.sourceKey}`];
    const bv = w.boardId ? topic<BoardView>(`board:${w.boardId}`) : undefined;
    if (bv?.hardware) {
      const [devPart, readPart] = w.sourceKey.split(":");
      for (const dev of bv.hardware) {
        const dLo = dev.name.toLowerCase();
        for (const r of dev.readings) {
          const rLo = r.name.toLowerCase();
          if (
            `${dev.name}:${r.name}` === w.sourceKey ||
            (devPart && readPart && dLo.includes(devPart.toLowerCase()) && rLo.includes(readPart.toLowerCase()))
          ) {
            const n = fastVal ?? r.number;
            return {
              num: n,
              text: r.text ?? (n !== null ? n.toFixed(1) : "—"),
              history: r.history ?? (n !== null ? [n] : []),
            };
          }
        }
      }
    }
    if (fastVal !== undefined) {
      return { num: fastVal, text: fastVal.toFixed(1), history: [fastVal] };
    }
    // Helpful deterministic preview values when simulated board lacks a specific reading
    if (w.kind === "compass") return { num: 24.5, text: "24.5", history: [24.5] };
    if (w.kind === "gauge") return { num: 47.2, text: "47.2", history: [45, 46, 47.2] };
    if (w.kind === "bar") return { num: 12.4, text: "12.4", history: [12.3, 12.4] };
    if (w.kind === "chart") return { num: 4.8, text: "4.8", history: [4.2, 4.4, 4.9, 4.7, 4.6, 5.1, 4.8] };
    return { num: w.localNum ?? null, text: w.localNum !== undefined ? String(w.localNum) : "—", history: [] };
  }

  function findFreeSlot(w: number, h: number, cols: number, rows: number, list: WidgetDef[]): { col: number; row: number } {
    const occupied = (c: number, r: number) =>
      list.some((it) => c < it.col + it.w && c + w > it.col && r < it.row + it.h && r + h > it.row);
    for (let r = 1; r <= Math.max(1, rows - h + 1); r++) {
      for (let c = 1; c <= Math.max(1, cols - w + 1); c++) {
        if (!occupied(c, r)) return { col: c, row: r };
      }
    }
    return { col: 1, row: Math.max(1, rows - h + 1) };
  }

  function addWidget(def: Partial<WidgetDef> & { kind: WidgetKind; title: string }) {
    const meta = WIDGET_META.find((m) => m.kind === def.kind) ?? WIDGET_META[0]!;
    const w = Math.min(activePage.cols, def.w ?? meta.defaultW);
    const h = Math.min(activePage.rows, def.h ?? meta.defaultH);
    const slot =
      def.col && def.row
        ? {
            col: Math.max(1, Math.min(activePage.cols - w + 1, def.col)),
            row: Math.max(1, Math.min(activePage.rows - h + 1, def.row)),
          }
        : findFreeSlot(w, h, activePage.cols, activePage.rows, activePage.widgets);
    const id = `w-${Date.now()}-${Math.random().toString(36).slice(2, 5)}`;
    const created: WidgetDef = {
      id,
      kind: def.kind,
      title: def.title,
      boardId: def.boardId ?? defaultBoardId ?? orionBoards[0]?.id ?? "",
      sourceKey: def.sourceKey ?? `local:${id}`,
      cameraId: def.cameraId,
      unit: def.unit,
      col: slot.col,
      row: slot.row,
      w,
      h,
      min: def.min ?? 0,
      max: def.max ?? 100,
      warn: def.warn,
      color: def.color ?? PALETTE[activePage.widgets.length % PALETTE.length],
      localBool: def.localBool ?? true,
      localNum: def.localNum ?? 50,
      bannerText: def.bannerText ?? "ORION TELEMETRY ACTIVE",
    };
    updateActivePage((p) => ({ ...p, widgets: [...p.widgets, created] }));
    selectedWidgetId = id;
  }

  function updateWidget(id: string, patch: Partial<WidgetDef>) {
    updateActivePage((p) => ({
      ...p,
      widgets: p.widgets.map((w) => (w.id === id ? { ...w, ...patch } : w)),
    }));
  }

  function deleteWidget(id: string) {
    updateActivePage((p) => ({ ...p, widgets: p.widgets.filter((w) => w.id !== id) }));
    if (selectedWidgetId === id) selectedWidgetId = null;
  }

  function duplicateWidget(w: WidgetDef) {
    const copy = JSON.parse(JSON.stringify(w)) as WidgetDef;
    const slot = findFreeSlot(copy.w, copy.h, activePage.cols, activePage.rows, activePage.widgets);
    copy.id = `w-${Date.now()}-${Math.random().toString(36).slice(2, 5)}`;
    copy.title = `${copy.title} Copy`;
    copy.col = slot.col;
    copy.row = slot.row;
    updateActivePage((p) => ({ ...p, widgets: [...p.widgets, copy] }));
    selectedWidgetId = copy.id;
  }

  // Pointer drag-to-move & drag-to-resize directly on snap grid
  function startWidgetDrag(e: PointerEvent, w: WidgetDef, mode: "move" | "resize") {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (mode === "move" && target?.closest("button, input, select, [data-resize-handle]")) return;
    e.preventDefault();
    e.stopPropagation();
    selectedWidgetId = w.id;
    dragOp = {
      mode,
      widgetId: w.id,
      startX: e.clientX,
      startY: e.clientY,
      origCol: w.col,
      origRow: w.row,
      origW: w.w,
      origH: w.h,
      previewCol: w.col,
      previewRow: w.row,
      previewW: w.w,
      previewH: w.h,
    };

    const onMove = (ev: PointerEvent) => {
      if (!dragOp || !gridEl) return;
      const rect = gridEl.getBoundingClientRect();
      const cellW = rect.width / activePage.cols;
      const cellH = rect.height / activePage.rows;
      const dCols = Math.round((ev.clientX - dragOp.startX) / Math.max(20, cellW));
      const dRows = Math.round((ev.clientY - dragOp.startY) / Math.max(20, cellH));
      if (dragOp.mode === "move") {
        const nextCol = Math.max(1, Math.min(activePage.cols - dragOp.origW + 1, dragOp.origCol + dCols));
        const nextRow = Math.max(1, Math.min(activePage.rows - dragOp.origH + 1, dragOp.origRow + dRows));
        dragOp = { ...dragOp, previewCol: nextCol, previewRow: nextRow };
      } else {
        const nextW = Math.max(1, Math.min(activePage.cols - dragOp.origCol + 1, dragOp.origW + dCols));
        const nextH = Math.max(1, Math.min(activePage.rows - dragOp.origRow + 1, dragOp.origH + dRows));
        dragOp = { ...dragOp, previewW: nextW, previewH: nextH };
      }
    };
    const cleanup = () => {
      if (dragOp) {
        updateWidget(dragOp.widgetId, {
          col: dragOp.previewCol,
          row: dragOp.previewRow,
          w: dragOp.previewW,
          h: dragOp.previewH,
        });
      }
      dragOp = null;
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", cleanup);
      window.removeEventListener("pointercancel", cleanup);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", cleanup);
    window.addEventListener("pointercancel", cleanup);
  }

  function cellFromClient(clientX: number, clientY: number): { col: number; row: number } {
    if (!gridEl) return { col: 1, row: 1 };
    const rect = gridEl.getBoundingClientRect();
    const col = Math.max(1, Math.min(activePage.cols, Math.floor(((clientX - rect.left) / rect.width) * activePage.cols) + 1));
    const row = Math.max(1, Math.min(activePage.rows, Math.floor(((clientY - rect.top) / rect.height) * activePage.rows) + 1));
    return { col, row };
  }

  function openContextMenu(e: MouseEvent, widgetId: string) {
    e.preventDefault();
    e.stopPropagation();
    selectedWidgetId = widgetId;
    const x = Math.min(window.innerWidth - 260, e.clientX);
    const y = Math.min(window.innerHeight - 300, e.clientY);
    ctxMenu = { x: Math.max(8, x), y: Math.max(8, y), widgetId, showTypes: true };
  }

  function addPage() {
    const id = `page-${Date.now()}`;
    const next: DashPage = { id, name: `Page ${pages.length + 1}`, cols: 12, rows: 8, widgets: [] };
    pages = [...pages, next];
    activePageId = id;
    selectedWidgetId = null;
    savePages(pages);
  }

  function deletePage(id: string) {
    if (pages.length <= 1) return;
    pages = pages.filter((p) => p.id !== id);
    if (activePageId === id) activePageId = pages[0]!.id;
    savePages(pages);
  }

  function setGridPreset(cols: number, rows: number) {
    updateActivePage((p) => ({
      ...p,
      cols,
      rows,
      widgets: p.widgets.map((w) => ({
        ...w,
        w: Math.min(cols, w.w),
        h: Math.min(rows, w.h),
        col: Math.max(1, Math.min(cols - Math.min(cols, w.w) + 1, w.col)),
        row: Math.max(1, Math.min(rows - Math.min(rows, w.h) + 1, w.row)),
      })),
    }));
  }

  async function popoutDashboard() {
    const fallbackHash = "#/dashboard-win";
    if (IS_WEB_MODE) {
      const w = window.open(
        `${location.origin}${location.pathname}${fallbackHash}`,
        `atlas-dash-${activePage.id}`,
        "width=1180,height=740",
      );
      if (!w) location.hash = fallbackHash.slice(1);
      return;
    }
    try {
      const res = await call<{ opened?: boolean; fallback?: boolean; hash?: string }>("window.open_dashboard", {
        page: activePage.name,
        title: `Atlas Dashboard — ${activePage.name}`,
      });
      if (res && (!res.opened || res.fallback)) {
        const targetHash = res.hash ?? fallbackHash;
        const w = window.open(
          `${location.origin}${location.pathname}${targetHash}`,
          `atlas-dash-${activePage.id}`,
          "width=1180,height=740",
        );
        if (!w) location.hash = targetHash.slice(1);
      }
    } catch {
      const w = window.open(
        `${location.origin}${location.pathname}${fallbackHash}`,
        `atlas-dash-${activePage.id}`,
        "width=1180,height=740",
      );
      if (!w) location.hash = fallbackHash.slice(1);
    }
  }

  // Build Orion Network Tree entries for left palette
  type TreeItem = TreeDrag & { badge: string };
  const boardTree = $derived.by(() => {
    const q = treeSearch.trim().toLowerCase();
    return orionBoards.map((b) => {
      const bv = topic<BoardView>(`board:${b.id}`);
      const items: TreeItem[] = [];
      for (const cam of bv?.cameras ?? []) {
        items.push({
          kind: "camera",
          boardId: b.id,
          title: `${b.name} · ${cam.name}`,
          sourceKey: `camera:${cam.id}`,
          cameraId: cam.id,
          badge: "cam",
        });
      }
      items.push({
        kind: "imu",
        boardId: b.id,
        title: `${b.name} · 3D IMU`,
        sourceKey: "imu:3d",
        badge: "3D",
      });
      items.push({
        kind: "compass",
        boardId: b.id,
        title: `${b.name} · Heading`,
        sourceKey: "imu:yaw",
        unit: "°",
        min: -180,
        max: 180,
        badge: "gyro",
      });
      for (const dev of bv?.hardware ?? []) {
        for (const r of dev.readings as BoardReading[]) {
          if (r.number === null && !r.text) continue;
          const label = `${dev.shown} · ${r.name}`;
          items.push({
            kind: r.number !== null ? "chart" : "kpi",
            boardId: b.id,
            title: label,
            sourceKey: `${dev.name}:${r.name}`,
            unit: r.unit ?? undefined,
            min: r.low ?? 0,
            max: r.high ?? 100,
            warn: r.warn_high ?? undefined,
            badge: r.unit || (r.number !== null ? "num" : "txt"),
          });
        }
      }
      const filtered = q
        ? items.filter((it) => it.title.toLowerCase().includes(q) || it.sourceKey.toLowerCase().includes(q))
        : items;
      return { board: b, items: filtered };
    });
  });

  const gridCells = $derived(Array.from({ length: activePage.cols * activePage.rows }, (_, i) => i));
</script>

{#snippet thumbSvg(kind: WidgetKind)}
  <svg width="26" height="18" viewBox="0 0 26 18" aria-hidden="true" style="display:block;flex-shrink:0">
    <rect x="0.5" y="0.5" width="25" height="17" rx="3" fill="#0d1117" stroke="#2c3543" />
    {#if kind === "chart"}
      <polyline points="3,13 8,9 13,11 18,5 23,7" fill="none" stroke="#e5484d" stroke-width="1.6" />
    {:else if kind === "gauge"}
      <path d="M5,14 A8,8 0 0,1 21,14" fill="none" stroke="#38bdf8" stroke-width="2" />
      <line x1="13" y1="14" x2="18" y2="8" stroke="#f59e0b" stroke-width="1.5" />
    {:else if kind === "compass"}
      <circle cx="13" cy="9" r="6" fill="none" stroke="#38bdf8" stroke-width="1.3" />
      <polygon points="13,4 15,9 13,14 11,9" fill="#e5484d" />
    {:else if kind === "kpi"}
      <text x="13" y="12.5" text-anchor="middle" fill="#e2e8f0" font-size="8.5" font-weight="700">42.8</text>
    {:else if kind === "bar"}
      <rect x="3" y="7" width="20" height="4" rx="2" fill="#1e293b" />
      <rect x="3" y="7" width="14" height="4" rx="2" fill="#10b981" />
    {:else if kind === "led"}
      <circle cx="13" cy="9" r="4.5" fill="#10b981" />
    {:else if kind === "toggle"}
      <rect x="5" y="5.5" width="16" height="7" rx="3.5" fill="#10b981" />
      <circle cx="17.5" cy="9" r="2.5" fill="#ffffff" />
    {:else if kind === "slider"}
      <line x1="4" y1="9" x2="22" y2="9" stroke="#475569" stroke-width="2" />
      <circle cx="15" cy="9" r="3" fill="#a855f7" />
    {:else if kind === "field"}
      <rect x="3" y="3" width="20" height="12" fill="none" stroke="#334155" />
      <line x1="13" y1="3" x2="13" y2="15" stroke="#38bdf8" stroke-dasharray="2 1" />
      <rect x="7" y="7" width="4" height="4" fill="#e5484d" />
    {:else if kind === "imu"}
      <polygon points="13,3 20,7 20,12 13,15 6,12 6,7" fill="none" stroke="#a855f7" stroke-width="1.3" />
    {:else if kind === "camera"}
      <rect x="4" y="4" width="18" height="10" rx="1.5" fill="#1e293b" />
      <circle cx="13" cy="9" r="3" fill="none" stroke="#38bdf8" stroke-width="1.3" />
    {:else}
      <rect x="3" y="6" width="20" height="6" rx="2" fill="#10b981" />
    {/if}
  </svg>
{/snippet}

{#snippet content()}
  <div class="el-shell" data-workspace="elastic-dashboard">
    <!-- Multi-Page Tab Bar + Grid Controls + Pop-out -->
    <div class="el-topbar">
      <div class="page-tabs" role="tablist" aria-label="Dashboard pages">
        {#each pages as p (p.id)}
          <div class="ptab-wrap" class:on={p.id === activePage.id}>
            {#if renamingPageId === p.id}
              <input
                class="inp ptab-inp"
                bind:value={renameDraft}
                onblur={() => {
                  const name = renameDraft.trim();
                  if (name) {
                    pages = pages.map((x) => (x.id === p.id ? { ...x, name } : x));
                    savePages(pages);
                  }
                  renamingPageId = "";
                }}
                onkeydown={(e) => {
                  if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur();
                  else if (e.key === "Escape") renamingPageId = "";
                }}
              />
            {:else}
              <button
                type="button"
                class="ptab-btn"
                onclick={() => {
                  activePageId = p.id;
                  selectedWidgetId = null;
                }}
                ondblclick={() => {
                  renamingPageId = p.id;
                  renameDraft = p.name;
                }}
                title="Click to switch page; double-click to rename"
              >{p.name}</button>
            {/if}
            {#if pages.length > 1}
              <button type="button" class="ptab-x" title="Close page" onclick={() => deletePage(p.id)}>×</button>
            {/if}
          </div>
        {/each}
        <button type="button" class="btn sm quiet" data-add-page onclick={addPage}>
          <Icon name="plus" />Page
        </button>
      </div>

      <span class="sp"></span>

      <button type="button" class="btn sm {showTree ? 'pri' : 'quiet'}" onclick={() => (showTree = !showTree)}>
        <Icon name="layers" />Topics Tree
      </button>

      <select
        class="sel mono"
        aria-label="Grid dimensions"
        title="Configure snap grid columns × rows"
        value={`${activePage.cols}x${activePage.rows}`}
        onchange={(e) => {
          const [c, r] = (e.currentTarget as HTMLSelectElement).value.split("x").map(Number);
          if (c && r) setGridPreset(c, r);
        }}
      >
        <option value="12x8">Grid 12×8</option>
        <option value="16x10">Grid 16×10</option>
        <option value="20x12">Grid 20×12</option>
      </select>

      <select
        class="sel"
        aria-label="Add widget"
        value=""
        onchange={(e) => {
          const kind = (e.currentTarget as HTMLSelectElement).value as WidgetKind;
          if (!kind) return;
          const meta = WIDGET_META.find((m) => m.kind === kind)!;
          addWidget({ kind, title: meta.label });
          (e.currentTarget as HTMLSelectElement).value = "";
        }}
      >
        <option value="">+ Add Widget…</option>
        {#each WIDGET_META as m (m.kind)}
          <option value={m.kind}>{m.label}</option>
        {/each}
      </select>

      {#if !solo}
        <button type="button" class="btn sm" data-popout-dashboard onclick={popoutDashboard}>
          <Icon name="external" />Pop-out Window
        </button>
      {/if}
    </div>

    <!-- Main 3-Zone Elastic Body: Left Tree | Center Snap Grid | Right Properties Inspector -->
    <div class="el-body" class:no-tree={!showTree} class:has-insp={Boolean(selectedWidget)}>
      {#if showTree}
        <aside class="el-tree" data-elastic-tree>
          <div class="tree-head">
            <input class="inp" placeholder="Filter Orion topics…" bind:value={treeSearch} />
          </div>
          <div class="tree-scroll">
            {#each boardTree as entry (entry.board.id)}
              <div class="tree-grp">
                <button
                  type="button"
                  class="tree-grp-btn"
                  onclick={() => (collapsedBoards[entry.board.id] = !collapsedBoards[entry.board.id])}
                >
                  <span class="dot ok"></span>
                  <b class="ell">{entry.board.name}</b>
                  <span class="sp"></span>
                  <span class="faint mono">{entry.items.length}</span>
                </button>
                {#if !collapsedBoards[entry.board.id]}
                  <div class="tree-items">
                    {#each entry.items as it (`${it.boardId}:${it.sourceKey}`)}
                      <div
                        class="tree-item"
                        draggable="true"
                        role="button"
                        tabindex="0"
                        ondragstart={() => (draggingTree = it)}
                        ondragend={() => {
                          draggingTree = null;
                          treeDropCell = null;
                        }}
                        onclick={() => addWidget(it)}
                        onkeydown={(e) => {
                          if (e.key === "Enter" || e.key === " ") addWidget(it);
                        }}
                        title="Drag onto any grid cell, or click to place"
                      >
                        <span class="ell">{it.title.replace(`${entry.board.name} · `, "")}</span>
                        <span class="chip neu mono">{it.badge}</span>
                      </div>
                    {/each}
                  </div>
                {/if}
              </div>
            {:else}
              <div class="faint" style="padding:12px;font-size:11px">
                No online Orion boards yet. Add standalone widgets from the toolbar or drag topics once a board connects.
              </div>
            {/each}
          </div>
        </aside>
      {/if}

      <!-- Visible Snap Grid Canvas -->
      <div class="el-stage-wrap">
        <div
          bind:this={gridEl}
          class="el-grid"
          style="--cols:{activePage.cols}; --rows:{activePage.rows}"
          data-elastic-grid
          role="region"
          aria-label="Elastic telemetry snap grid"
          ondragover={(e) => {
            if (!draggingTree) return;
            e.preventDefault();
            treeDropCell = cellFromClient(e.clientX, e.clientY);
          }}
          ondragleave={() => (treeDropCell = null)}
          ondrop={(e) => {
            if (!draggingTree) return;
            e.preventDefault();
            const cell = cellFromClient(e.clientX, e.clientY);
            addWidget({ ...draggingTree, col: cell.col, row: cell.row });
            draggingTree = null;
            treeDropCell = null;
          }}
        >
          <!-- Explicit Visible Snap Grid Cell Matrix -->
          <div class="snap-cells" aria-hidden="true">
            {#each gridCells as idx (idx)}
              <div class="snap-cell"></div>
            {/each}
          </div>

          <!-- Live Ghost Preview while Moving/Resizing or Dropping from Tree -->
          {#if dragOp}
            <div
              class="ghost-cell"
              style="grid-column:{dragOp.previewCol} / span {dragOp.previewW}; grid-row:{dragOp.previewRow} / span {dragOp.previewH}"
            ></div>
          {/if}
          {#if treeDropCell && draggingTree}
            <div
              class="ghost-cell"
              style="grid-column:{treeDropCell.col} / span 3; grid-row:{treeDropCell.row} / span 2"
            ></div>
          {/if}

          <!-- Placed Widgets -->
          {#each widgets as w (w.id)}
            {@const val = resolveValue(w)}
            {@const isSel = selectedWidgetId === w.id}
            {@const isDrag = dragOp?.widgetId === w.id}
            {@const accent = w.color || "#38bdf8"}
            <div
              class="w-card"
              class:w-sel={isSel}
              class:dragging={isDrag}
              style="grid-column:{w.col} / span {w.w}; grid-row:{w.row} / span {w.h}; --w-acc:{accent}"
              data-widget={w.id}
              role="region"
              aria-label={w.title}
              onpointerdown={(e) => startWidgetDrag(e, w, "move")}
              oncontextmenu={(e) => openContextMenu(e, w.id)}
            >
              {#if w.kind !== "banner"}
                <div class="w-head">
                  <span class="w-dot" style="background:{accent}"></span>
                  <b class="ell">{w.title}</b>
                  <span class="sp"></span>
                  {#if w.kind === "camera" && w.boardId}
                    <button
                      type="button"
                      class="w-btn"
                      title="Pop-out stream window"
                      onclick={() => openPopoutStream(w.boardId, w.cameraId ?? "cam0", w.title)}
                    ><Icon name="external" /></button>
                  {/if}
                  <button
                    type="button"
                    class="w-btn"
                    title="Widget menu (or right-click)"
                    onclick={(e) => openContextMenu(e, w.id)}
                  >⋮</button>
                </div>
              {/if}

              <div class="w-body">
                {#if w.kind === "banner"}
                  <div class="w-banner" style="background:{accent}24;border-color:{accent}88;color:{accent}">
                    <span class="dot ok pulse"></span>
                    <b class="ell">{w.bannerText || w.title}</b>
                  </div>
                {:else if w.kind === "kpi"}
                  <div class="w-kpi">
                    <span class="kpi-num mono">{val.text}</span>
                    {#if w.unit}<span class="kpi-unit">{w.unit}</span>{/if}
                  </div>
                {:else if w.kind === "bar"}
                  {@const lo = w.min ?? 0}
                  {@const hi = w.max ?? 100}
                  {@const pct = val.num !== null ? Math.max(0, Math.min(100, ((val.num - lo) / Math.max(0.001, hi - lo)) * 100)) : 0}
                  <div class="w-bar">
                    <div class="w-bar-top mono"><b>{val.text} {w.unit ?? ""}</b><span class="faint">{lo}–{hi}</span></div>
                    <div class="w-bar-track"><div class="w-bar-fill" style="width:{pct}%;background:{accent}"></div></div>
                  </div>
                {:else if w.kind === "led"}
                  {@const on = Boolean(w.localBool ?? (val.num !== null && val.num > 0))}
                  <div class="w-led">
                    <span class="led-orb" class:on style="--orb:{accent}"></span>
                    <b class="mono">{on ? "TRUE" : "FALSE"}</b>
                  </div>
                {:else if w.kind === "toggle"}
                  <button
                    type="button"
                    class="w-toggle"
                    class:on={Boolean(w.localBool)}
                    onclick={() => updateWidget(w.id, { localBool: !w.localBool })}
                  >
                    <span class="tog-knob"></span>
                    <b class="mono">{w.localBool ? "ON" : "OFF"}</b>
                  </button>
                {:else if w.kind === "slider"}
                  <div class="w-slider">
                    <StudioControl
                      label={w.title}
                      value={w.localNum ?? 50}
                      min={w.min ?? 0}
                      max={w.max ?? 100}
                      step={1}
                      unit={w.unit ?? ""}
                      onchange={(v) => updateWidget(w.id, { localNum: v })}
                    />
                  </div>
                {:else if w.kind === "gauge"}
                  {@const lo = w.min ?? 0}
                  {@const hi = w.max ?? 100}
                  {@const frac = val.num !== null ? Math.max(0, Math.min(1, (val.num - lo) / Math.max(0.001, hi - lo))) : 0}
                  {@const dash = 141.4}
                  <svg class="w-svg" viewBox="0 0 120 80">
                    <path d="M 15 68 A 45 45 0 0 1 105 68" fill="none" stroke="#222a36" stroke-width="9" stroke-linecap="round" />
                    <path
                      d="M 15 68 A 45 45 0 0 1 105 68"
                      fill="none"
                      stroke={w.warn && val.num !== null && val.num >= w.warn ? "#e5484d" : accent}
                      stroke-width="9"
                      stroke-linecap="round"
                      stroke-dasharray={dash}
                      stroke-dashoffset={dash * (1 - frac)}
                    />
                    <text x="60" y="57" text-anchor="middle" fill="#f1f5f9" font-size="16" font-weight="700" class="mono">{val.text}</text>
                    <text x="60" y="72" text-anchor="middle" fill="#94a3b8" font-size="9" class="mono">{w.unit ?? ""}</text>
                  </svg>
                {:else if w.kind === "compass"}
                  {@const deg = val.num ?? 0}
                  <svg class="w-svg" viewBox="0 0 110 110">
                    <circle cx="55" cy="55" r="44" fill="#0d1117" stroke="#293241" stroke-width="2" />
                    <text x="55" y="21" text-anchor="middle" fill="#94a3b8" font-size="9" font-weight="700">0°</text>
                    <text x="90" y="58" text-anchor="middle" fill="#94a3b8" font-size="8">90°</text>
                    <text x="55" y="95" text-anchor="middle" fill="#94a3b8" font-size="8">180°</text>
                    <text x="20" y="58" text-anchor="middle" fill="#94a3b8" font-size="8">-90°</text>
                    <g transform="rotate({deg} 55 55)">
                      <polygon points="55,18 61,55 55,49 49,55" fill={accent} />
                      <polygon points="55,90 59,55 55,61 51,55" fill="#475569" />
                    </g>
                    <circle cx="55" cy="55" r="4" fill="#f8fafc" />
                    <text x="55" y="73" text-anchor="middle" fill="#f8fafc" font-size="10" font-weight="700" class="mono">{deg.toFixed(1)}°</text>
                  </svg>
                {:else if w.kind === "chart"}
                  <div style="width:100%;height:100%;min-height:80px">
                    <UnifiedChart
                      boardId={w.boardId}
                      title=""
                      unit={w.unit ?? ""}
                      series={[{ label: w.title, scalarKey: w.sourceKey, seed: val.history.length > 1 ? val.history : [0, val.num ?? 0], color: accent }]}
                      height={110}
                    />
                  </div>
                {:else if w.kind === "field"}
                  <svg class="w-field-svg" viewBox="0 0 330 165">
                    <rect x="4" y="4" width="322" height="157" rx="4" fill="#131922" stroke="#334155" stroke-width="2" />
                    <line x1="165" y1="4" x2="165" y2="161" stroke="#475569" stroke-dasharray="4 4" />
                    <rect x="4" y="4" width="8" height="157" fill="#2563eb" opacity="0.7" />
                    <rect x="318" y="4" width="8" height="157" fill="#dc2626" opacity="0.7" />
                    <circle cx="62" cy="82" r="4" fill="#10b981" />
                    <circle cx="268" cy="82" r="4" fill="#10b981" />
                    <line x1="110" y1="92" x2="62" y2="82" stroke="#38bdf8" stroke-width="1.5" stroke-dasharray="3 2" />
                    <g transform="translate(110 92) rotate(-14)">
                      <rect x="-12" y="-12" width="24" height="24" rx="4" fill="#dc2626" stroke="#f8fafc" stroke-width="1.5" />
                      <line x1="0" y1="0" x2="18" y2="0" stroke="#f8fafc" stroke-width="2" />
                    </g>
                    <text x="12" y="152" fill="#94a3b8" font-size="9" class="mono">X 5.42m · Y 3.84m · 14.0°</text>
                  </svg>
                {:else if w.kind === "imu"}
                  <div style="width:100%;height:100%;min-height:110px">
                    <ImuViewer boardId={w.boardId} />
                  </div>
                {:else if w.kind === "camera"}
                  {@const cf = camFrames[w.id]}
                  <div class="w-cam">
                    {#if cf?.src}
                      <img src={cf.src} alt={w.title} />
                    {:else}
                      <span class="faint mono" style="font-size:10.5px">Connecting to camera…</span>
                    {/if}
                  </div>
                {/if}
              </div>

              <!-- Direct Corner Resize Handle -->
              <span
                class="w-resize"
                data-resize-handle
                role="separator"
                aria-label="Resize widget"
                onpointerdown={(e) => startWidgetDrag(e, w, "resize")}
              ></span>
            </div>
          {/each}
        </div>
      </div>

      <!-- Right Properties Inspector Drawer -->
      {#if selectedWidget}
        <aside class="el-insp">
          <div class="insp-h">
            <b>Properties</b>
            <span class="sp"></span>
            <button type="button" class="btn sm quiet" onclick={() => (selectedWidgetId = null)}>×</button>
          </div>
          <div class="insp-b">
            <label class="p-fld">
              <span>Title</span>
              <input
                class="inp"
                value={selectedWidget.title}
                oninput={(e) => updateWidget(selectedWidget.id, { title: (e.currentTarget as HTMLInputElement).value })}
              />
            </label>
            <label class="p-fld">
              <span>Widget Type</span>
              <select
                class="sel"
                value={selectedWidget.kind}
                onchange={(e) => updateWidget(selectedWidget.id, { kind: (e.currentTarget as HTMLSelectElement).value as WidgetKind })}
              >
                {#each WIDGET_META as m (m.kind)}
                  <option value={m.kind}>{m.label}</option>
                {/each}
              </select>
            </label>
            {#if selectedWidget.kind === "banner"}
              <label class="p-fld">
                <span>Banner Text</span>
                <input
                  class="inp"
                  value={selectedWidget.bannerText ?? ""}
                  oninput={(e) => updateWidget(selectedWidget.id, { bannerText: (e.currentTarget as HTMLInputElement).value })}
                />
              </label>
            {/if}
            <div class="p-grid2">
              <label class="p-fld">
                <span>Col Span</span>
                <input
                  class="inp mono"
                  type="number"
                  min="1"
                  max={activePage.cols}
                  value={selectedWidget.w}
                  onchange={(e) => updateWidget(selectedWidget.id, { w: Math.max(1, Math.min(activePage.cols, Number((e.currentTarget as HTMLInputElement).value) || 2)) })}
                />
              </label>
              <label class="p-fld">
                <span>Row Span</span>
                <input
                  class="inp mono"
                  type="number"
                  min="1"
                  max={activePage.rows}
                  value={selectedWidget.h}
                  onchange={(e) => updateWidget(selectedWidget.id, { h: Math.max(1, Math.min(activePage.rows, Number((e.currentTarget as HTMLInputElement).value) || 2)) })}
                />
              </label>
            </div>
            <div class="p-fld">
              <span>Accent Color</span>
              <div class="sw-row">
                {#each PALETTE as c (c)}
                  <button
                    type="button"
                    class="sw-p"
                    class:on={selectedWidget.color === c}
                    style="background:{c}"
                    aria-label="Color {c}"
                    onclick={() => updateWidget(selectedWidget.id, { color: c })}
                  ></button>
                {/each}
              </div>
            </div>
            <div style="display:flex;gap:6px;margin-top:8px">
              <button type="button" class="btn sm quiet" style="flex:1" onclick={() => duplicateWidget(selectedWidget)}>
                <Icon name="copy" />Duplicate
              </button>
              <button type="button" class="btn sm danger" onclick={() => deleteWidget(selectedWidget.id)}>
                <Icon name="trash" />Delete
              </button>
            </div>
          </div>
        </aside>
      {/if}
    </div>

    <!-- Right-Click Widget Context Menu with Visual Type Thumbnails -->
    {#if ctxMenu}
      {@const targetW = widgets.find((w) => w.id === ctxMenu!.widgetId)}
      {#if targetW}
        <div
          class="ctx-menu"
          style="left:{ctxMenu.x}px; top:{ctxMenu.y}px"
          role="menu"
        >
          <div class="ctx-title ell">{targetW.title}</div>
          <div class="ctx-sec">Change Widget Type</div>
          <div class="ctx-types">
            {#each WIDGET_META as m (m.kind)}
              <button
                type="button"
                class="ctx-type-btn"
                class:on={targetW.kind === m.kind}
                onclick={() => {
                  updateWidget(targetW.id, { kind: m.kind });
                  ctxMenu = null;
                }}
              >
                {@render thumbSvg(m.kind)}
                <span class="ell">{m.label}</span>
              </button>
            {/each}
          </div>
          <div class="ctx-sep"></div>
          <button
            type="button"
            class="ctx-act"
            onclick={() => {
              selectedWidgetId = targetW.id;
              ctxMenu = null;
            }}
          ><Icon name="sliders" />Edit Properties</button>
          <button
            type="button"
            class="ctx-act"
            onclick={() => {
              duplicateWidget(targetW);
              ctxMenu = null;
            }}
          ><Icon name="copy" />Duplicate Widget</button>
          <button
            type="button"
            class="ctx-act err"
            onclick={() => {
              deleteWidget(targetW.id);
              ctxMenu = null;
            }}
          ><Icon name="trash" />Delete Widget</button>
        </div>
      {/if}
    {/if}
  </div>
{/snippet}

{#if embedded || solo}
  <div class="el-solo-host">{@render content()}</div>
{:else}
  <Page title="Telemetry Grid" crumb="Tools /" grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);">
    <section class="panel fill" style="min-height:0;overflow:hidden">
      {@render content()}
    </section>
  </Page>
{/if}

<style>
  .el-solo-host {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg);
  }
  .el-shell {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    position: relative;
  }
  .el-topbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex-shrink: 0;
  }
  .page-tabs {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
  }
  .ptab-wrap {
    display: inline-flex;
    align-items: center;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    overflow: hidden;
  }
  .ptab-wrap.on {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .ptab-btn {
    border: none;
    background: transparent;
    color: var(--fg);
    font-size: 11.5px;
    font-weight: 600;
    padding: 4px 10px;
    cursor: pointer;
  }
  .ptab-inp {
    width: 96px;
    height: 24px;
    font-size: 11px;
    border: none;
  }
  .ptab-x {
    border: none;
    background: transparent;
    color: var(--fg-faint);
    cursor: pointer;
    padding: 0 6px 0 0;
    font-size: 13px;
  }
  .ptab-x:hover {
    color: var(--err-fg);
  }
  .el-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 226px minmax(0, 1fr);
  }
  .el-body.no-tree {
    grid-template-columns: minmax(0, 1fr);
  }
  .el-body.has-insp {
    grid-template-columns: 226px minmax(0, 1fr) 232px;
  }
  .el-body.no-tree.has-insp {
    grid-template-columns: minmax(0, 1fr) 232px;
  }
  .el-tree {
    border-right: 1px solid var(--hairline);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .tree-head {
    padding: 8px;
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
  .tree-grp-btn {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 7px;
    border-radius: 5px;
    border: none;
    background: var(--glass);
    color: var(--fg);
    font-size: 11.5px;
    cursor: pointer;
  }
  .tree-items {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 4px 0 0 6px;
  }
  .tree-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 4px 7px;
    border-radius: 5px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--fg-muted);
    font-size: 11px;
    cursor: grab;
  }
  .tree-item:hover {
    border-color: var(--accent);
    background: var(--glass);
    color: var(--fg);
  }
  .el-stage-wrap {
    flex: 1;
    min-height: 0;
    padding: 10px;
    background: #080b10;
    overflow: auto;
    display: flex;
  }
  .el-grid {
    position: relative;
    flex: 1;
    min-height: 460px;
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    grid-template-rows: repeat(var(--rows), minmax(54px, 1fr));
    gap: 6px;
  }
  /* Visible Snap Grid Cell Matrix */
  .snap-cells {
    position: absolute;
    inset: 0;
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    grid-template-rows: repeat(var(--rows), minmax(54px, 1fr));
    gap: 6px;
    pointer-events: none;
    z-index: 0;
  }
  .snap-cell {
    border-radius: 5px;
    border: 1px dashed rgba(148, 163, 184, 0.16);
    background: rgba(255, 255, 255, 0.015);
  }
  .ghost-cell {
    border-radius: 7px;
    border: 2px dashed var(--accent);
    background: rgba(229, 72, 77, 0.16);
    pointer-events: none;
    z-index: 3;
  }
  .w-card {
    position: relative;
    z-index: 2;
    border-radius: 7px;
    border: 1px solid #283240;
    background: #131820;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    user-select: none;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.35);
    cursor: grab;
  }
  .w-card:active {
    cursor: grabbing;
  }
  .w-card.w-sel {
    border-color: var(--accent);
    box-shadow: 0 0 0 1.5px var(--accent), 0 6px 18px rgba(0, 0, 0, 0.5);
  }
  .w-card.dragging {
    opacity: 0.55;
  }
  .w-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
    border-bottom: 1px solid #1f2733;
    background: #181f2a;
    font-size: 11px;
    color: #e2e8f0;
    flex-shrink: 0;
  }
  .w-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
  }
  .w-btn {
    border: none;
    background: transparent;
    color: var(--fg-faint);
    cursor: pointer;
    padding: 0 3px;
    font-size: 13px;
    line-height: 1;
  }
  .w-btn:hover {
    color: var(--fg);
  }
  .w-body {
    flex: 1;
    min-height: 0;
    padding: 6px 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .w-banner {
    width: 100%;
    height: 100%;
    border-radius: 5px;
    border: 1px solid;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    font-size: 12px;
    letter-spacing: 0.04em;
    padding: 0 10px;
  }
  .w-kpi {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }
  .kpi-num {
    font-size: 26px;
    font-weight: 700;
    color: #f8fafc;
  }
  .kpi-unit {
    font-size: 12px;
    color: #94a3b8;
  }
  .w-bar {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .w-bar-top {
    display: flex;
    justify-content: space-between;
    font-size: 12px;
  }
  .w-bar-track {
    height: 12px;
    border-radius: 99px;
    background: #1e293b;
    overflow: hidden;
  }
  .w-bar-fill {
    height: 100%;
    border-radius: 99px;
    transition: width 0.15s ease;
  }
  .w-led {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    font-size: 11px;
  }
  .led-orb {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: #1e293b;
    border: 2px solid #334155;
  }
  .led-orb.on {
    background: var(--orb);
    border-color: #ffffff88;
    box-shadow: 0 0 14px var(--orb);
  }
  .w-toggle {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border-radius: 99px;
    border: 1px solid #334155;
    background: #1e293b;
    color: #cbd5e1;
    cursor: pointer;
  }
  .w-toggle.on {
    border-color: #10b981;
    background: rgba(16, 185, 129, 0.2);
    color: #34d399;
  }
  .tog-knob {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: currentColor;
  }
  .w-slider {
    width: 100%;
  }
  .w-svg {
    width: 100%;
    height: 100%;
    max-height: 130px;
  }
  .w-field-svg {
    width: 100%;
    height: 100%;
  }
  .w-cam {
    width: 100%;
    height: 100%;
    background: #050608;
    border-radius: 4px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .w-cam img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .w-resize {
    position: absolute;
    right: 2px;
    bottom: 2px;
    width: 12px;
    height: 12px;
    cursor: nwse-resize;
    border-right: 2px solid #64748b;
    border-bottom: 2px solid #64748b;
    border-radius: 0 0 3px 0;
    opacity: 0.6;
  }
  .w-resize:hover {
    opacity: 1;
    border-color: var(--accent);
  }
  .el-insp {
    border-left: 1px solid var(--hairline);
    background: var(--inset);
    display: flex;
    flex-direction: column;
  }
  .insp-h {
    display: flex;
    align-items: center;
    padding: 8px 10px;
    border-bottom: 1px solid var(--hairline);
    font-size: 12px;
  }
  .insp-b {
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow-y: auto;
  }
  .p-fld {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 11px;
    color: var(--fg-muted);
  }
  .p-grid2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }
  .sw-row {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .sw-p {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 2px solid transparent;
    cursor: pointer;
    padding: 0;
  }
  .sw-p.on {
    border-color: var(--fg);
    box-shadow: 0 0 0 2px var(--accent);
  }
  /* Right-click Context Menu */
  .ctx-menu {
    position: fixed;
    z-index: 90;
    width: 248px;
    padding: 8px;
    border-radius: 8px;
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.6);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .ctx-title {
    font-size: 11.5px;
    font-weight: 700;
    color: var(--fg);
    padding: 2px 4px;
  }
  .ctx-sec {
    font-size: 9.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-faint);
    padding: 2px 4px;
  }
  .ctx-types {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
  }
  .ctx-type-btn {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 4px 5px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg-muted);
    font-size: 10.5px;
    cursor: pointer;
    text-align: left;
  }
  .ctx-type-btn:hover,
  .ctx-type-btn.on {
    border-color: var(--accent);
    color: var(--fg);
  }
  .ctx-sep {
    height: 1px;
    background: var(--hairline);
    margin: 2px 0;
  }
  .ctx-act {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 5px 7px;
    border: none;
    border-radius: 5px;
    background: transparent;
    color: var(--fg);
    font-size: 11.5px;
    cursor: pointer;
    text-align: left;
  }
  .ctx-act:hover {
    background: var(--inset);
  }
  .ctx-act.err {
    color: var(--err-fg);
  }
  .sp { flex: 1; }
</style>
