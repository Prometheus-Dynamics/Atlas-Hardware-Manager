<script lang="ts">
  // Elastic-Style Multi-Device Orion Telemetry Grid (`#/dashboard`, `#/dashboard-win` solo pop-out, or embedded):
  // - ZERO-LAG architecture: mutable off-reactive `fastMap` + `fastHist` flushed at 6 Hz via onMount interval
  // - Visible snap grid cells (`12×8`, `16×10`, `20×12`) with live drag-to-move ghost preview,
  //   drag-to-resize corner handle, and rock-solid Drag-and-Drop (HTML5 DnD + Pointer-Drag + Click-to-Drop)
  // - True responsive container-query cell scaling from `1×1` compact tiles through full-grid large tiles
  // - Multi-Page Tabs (`Drive`, `Vision`, `+ Page`, rename, delete) + Export/Import JSON + Pop-out Window
  // - Upgraded Properties Inspector with live Min/Max/Warn bounds, Board/Topic binding, Visual Type Picker,
  //   and Layout Container Widgets (`group`, `accordion`, `tabs`, `carousel`)
  import { onMount, untrack } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import UnifiedChart from "../board/UnifiedChart.svelte";
  import ImuViewer from "../board/ImuViewer.svelte";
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
    | "banner"
    | "group"
    | "accordion"
    | "tabs"
    | "carousel";

  type ContainerItemKind = "kpi" | "bar" | "led" | "spark";

  type ContainerItem = {
    id: string;
    label: string;
    boardId?: string;
    sourceKey: string;
    unit?: string;
    color?: string;
    min?: number;
    max?: number;
    warn?: number;
    kind?: ContainerItemKind;
    localNum?: number;
    localBool?: boolean;
  };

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
    items?: ContainerItem[];
    carouselIntervalSec?: number;
  };

  type DashPage = {
    id: string;
    name: string;
    cols: number;
    rows: number;
    widgets: WidgetDef[];
  };

  const WIDGET_META: {
    kind: WidgetKind;
    label: string;
    short: string;
    defaultW: number;
    defaultH: number;
    isContainer?: boolean;
  }[] = [
    { kind: "chart",     label: "Sparkline / Graph", short: "Graph",     defaultW: 4, defaultH: 3 },
    { kind: "gauge",     label: "Radial Gauge",      short: "Gauge",     defaultW: 3, defaultH: 3 },
    { kind: "compass",   label: "Compass / Gyro",    short: "Compass",   defaultW: 3, defaultH: 3 },
    { kind: "kpi",       label: "Number KPI",        short: "Number",    defaultW: 3, defaultH: 2 },
    { kind: "bar",       label: "Bar Meter",         short: "Bar",       defaultW: 3, defaultH: 2 },
    { kind: "led",       label: "Boolean LED",       short: "LED",       defaultW: 2, defaultH: 2 },
    { kind: "toggle",    label: "Toggle Switch",     short: "Toggle",    defaultW: 2, defaultH: 2 },
    { kind: "slider",    label: "Slider Control",    short: "Slider",    defaultW: 3, defaultH: 2 },
    { kind: "field",     label: "Mini 3D Field",     short: "Field",     defaultW: 4, defaultH: 3 },
    { kind: "imu",       label: "3D IMU Attitude",   short: "3D IMU",    defaultW: 4, defaultH: 3 },
    { kind: "camera",    label: "Camera Feed",       short: "Camera",    defaultW: 4, defaultH: 3 },
    { kind: "banner",    label: "Status Banner",     short: "Banner",    defaultW: 4, defaultH: 1 },
    { kind: "group",     label: "Group Card",        short: "Group",     defaultW: 4, defaultH: 3, isContainer: true },
    { kind: "accordion", label: "Accordion Stack",   short: "Accordion", defaultW: 4, defaultH: 3, isContainer: true },
    { kind: "tabs",      label: "Tabbed Panel",      short: "Tabs",      defaultW: 4, defaultH: 3, isContainer: true },
    { kind: "carousel",  label: "Slide Carousel",    short: "Carousel",  defaultW: 4, defaultH: 3, isContainer: true },
  ];

  const VALID_KINDS = new Set<string>(WIDGET_META.map((m) => m.kind));
  const PALETTE = ["#e5484d", "#10b981", "#38bdf8", "#f59e0b", "#a855f7", "#ec4899"];

  function isContainerKind(kind: WidgetKind): boolean {
    return kind === "group" || kind === "accordion" || kind === "tabs" || kind === "carousel";
  }

  function defaultContainerItems(boardId: string): ContainerItem[] {
    return [
      { id: "ci-1", label: "SoC Thermal", boardId, sourceKey: "thermal:temp", unit: "°C", color: "#f59e0b", min: 0, max: 100, warn: 75, kind: "bar" },
      { id: "ci-2", label: "Supply Rail", boardId, sourceKey: "power:voltage", unit: "V", color: "#10b981", min: 0, max: 14, kind: "kpi" },
      { id: "ci-3", label: "Bus Power", boardId, sourceKey: "power:watts", unit: "W", color: "#e5484d", min: 0, max: 15, kind: "spark" },
    ];
  }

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
          { id: "w-chart", kind: "chart", title: "Bus Power (30 Hz)", boardId: primaryId, sourceKey: "power:watts", unit: "W", col: 1, row: 6, w: 6, h: 3, min: 0, max: 15, warn: 12, color: "#e5484d" },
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

  // Inline slider exact-value editing state (per widget id)
  let editingSliderId = $state<string | null>(null);
  let sliderDraft = $state("");

  // Container runtime interactive state (tabs active index, carousel slide + pause, accordion open map)
  let containerIdx = $state<Record<string, number>>({});
  let carouselPaused = $state<Record<string, boolean>>({});
  let accordionOpen = $state<Record<string, Record<string, boolean>>>({});

  // Toast notifications (export/import/drop feedback)
  let toast = $state<{ msg: string; kind: "ok" | "err" | "info" } | null>(null);
  let toastTimer: number | null = null;
  function showToast(msg: string, kind: "ok" | "err" | "info" = "ok") {
    toast = { msg, kind };
    if (toastTimer !== null) clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => {
      toast = null;
      toastTimer = null;
    }, 3600);
  }

  let importInputEl = $state<HTMLInputElement | null>(null);

  // Context menu state (right-click on any widget)
  let ctxMenu = $state<{ x: number; y: number; widgetId: string } | null>(null);

  // Off-reactive high-frequency caches flushed cleanly at 6 Hz (ZERO reactive storms!)
  const fastMap = new Map<string, number>();
  const fastHist = new Map<string, number[]>();
  let fastSnap = $state<Record<string, number>>({});
  let fastTick = $state(0);
  let camFrames = $state<Record<string, { src: string; fps: number; status: "waiting" | "live" | "error" }>>({});

  // Grid measurement (for dynamic chart scaling when tiles grow large)
  let gridEl = $state<HTMLDivElement | null>(null);
  let gridCellH = $state(64);

  // Grid drag-move & drag-resize state with live snapped ghost preview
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
  let armedTree = $state<TreeDrag | null>(null);
  let pointerDrag = $state<{
    item: TreeDrag;
    x: number;
    y: number;
    active: boolean;
  } | null>(null);
  let cancelPointerTracker: (() => void) | null = null;
  let suppressNextTreeClick = false;

  const activePage = $derived(pages.find((p) => p.id === activePageId) ?? pages[0]!);
  const widgets = $derived(activePage.widgets);
  const selectedWidget = $derived(widgets.find((w) => w.id === selectedWidgetId) ?? null);
  const activeTreePayload = $derived(draggingTree ?? armedTree);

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
    const pushFast = (key: string, v: number) => {
      fastMap.set(key, v);
      let h = fastHist.get(key);
      if (!h) {
        h = [v];
        fastHist.set(key, h);
      } else {
        h.push(v);
        if (h.length > 48) h.shift();
      }
    };
    for (const bid of ids) {
      void call("board.open", { id: bid }).catch(() => {});
      unsubs.push(
        subscribeFast(bid, (fast) => {
          if (fast.scalars) {
            for (const [k, v] of Object.entries(fast.scalars)) {
              if (typeof v === "number" && Number.isFinite(v)) pushFast(`${bid}|${k}`, v);
            }
          }
          if (fast.imu?.euler) {
            pushFast(`${bid}|imu:roll`, fast.imu.euler[0]);
            pushFast(`${bid}|imu:pitch`, fast.imu.euler[1]);
            pushFast(`${bid}|imu:yaw`, fast.imu.euler[2]);
          }
        }),
      );
    }
    return () => {
      for (const u of unsubs) u();
      for (const bid of ids) void call("board.close", { id: bid }).catch(() => {});
    };
  });

  // Flush fast telemetry cleanly at 6 Hz + observe grid height + Escape to cancel armed drop
  onMount(() => {
    const timer = window.setInterval(() => {
      if (fastMap.size > 0) {
        fastSnap = Object.fromEntries(fastMap);
        fastTick += 1;
      }
    }, 160);
    const closeCtx = () => (ctxMenu = null);
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        ctxMenu = null;
        if (armedTree) {
          armedTree = null;
          treeDropCell = null;
        }
      }
    };
    window.addEventListener("click", closeCtx);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      clearInterval(timer);
      if (toastTimer !== null) clearTimeout(toastTimer);
      window.removeEventListener("click", closeCtx);
      window.removeEventListener("keydown", onKeyDown);
    };
  });

  // Observe grid element height so large chart tiles smoothly scale their canvas height
  $effect(() => {
    const el = gridEl;
    const rows = activePage.rows;
    if (!el || typeof ResizeObserver === "undefined") return;
    const updateCell = () => {
      const rect = el.getBoundingClientRect();
      if (rect.height > 0 && rows > 0) {
        gridCellH = Math.max(48, (rect.height - (rows - 1) * 6) / rows);
      }
    };
    updateCell();
    const ro = new ResizeObserver(updateCell);
    ro.observe(el);
    return () => ro.disconnect();
  });

  // Auto-cycle carousel widgets on the active page
  const carouselKey = $derived(
    widgets
      .filter((w) => w.kind === "carousel" && (w.carouselIntervalSec ?? 0) > 0 && (w.items?.length ?? 0) > 1)
      .map((w) => `${w.id}:${w.carouselIntervalSec}:${w.items?.length ?? 0}:${carouselPaused[w.id] ? 1 : 0}`)
      .join("|"),
  );
  $effect(() => {
    const key = carouselKey;
    if (!key) return;
    const list = untrack(() =>
      widgets.filter(
        (w) =>
          w.kind === "carousel" &&
          (w.carouselIntervalSec ?? 0) > 0 &&
          (w.items?.length ?? 0) > 1 &&
          !carouselPaused[w.id],
      ),
    );
    const timers: number[] = [];
    for (const w of list) {
      const ms = Math.max(1000, Math.round((w.carouselIntervalSec ?? 4) * 1000));
      const len = w.items?.length ?? 1;
      const wid = w.id;
      timers.push(
        window.setInterval(() => {
          containerIdx[wid] = ((containerIdx[wid] ?? 0) + 1) % len;
        }, ms),
      );
    }
    return () => {
      for (const t of timers) clearInterval(t);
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

  function resolveSource(
    boardId: string,
    sourceKey: string,
    fallbackKind?: string,
    localNum?: number,
    localBool?: boolean,
  ): { num: number | null; text: string; history: number[] } {
    void fastTick; // keep sparkline histories synced with 6 Hz flush
    if (sourceKey.startsWith("local:")) {
      const v = localNum ?? (localBool ? 1 : 0);
      return { num: v, text: String(v), history: [v] };
    }
    const cacheKey = `${boardId}|${sourceKey}`;
    const fastVal = fastSnap[cacheKey];
    const fHist = fastHist.get(cacheKey);
    const bv = boardId ? topic<BoardView>(`board:${boardId}`) : undefined;
    if (bv?.hardware) {
      const [devPart, readPart] = sourceKey.split(":");
      for (const dev of bv.hardware) {
        const dLo = dev.name.toLowerCase();
        for (const r of dev.readings) {
          const rLo = r.name.toLowerCase();
          if (
            `${dev.name}:${r.name}` === sourceKey ||
            (devPart && readPart && dLo.includes(devPart.toLowerCase()) && rLo.includes(readPart.toLowerCase()))
          ) {
            const n = fastVal ?? r.number;
            const hist =
              fHist && fHist.length > 1
                ? fHist
                : r.history && r.history.length > 0
                  ? r.history
                  : n !== null
                    ? [n]
                    : [];
            return {
              num: n,
              text: fastVal !== undefined ? fastVal.toFixed(1) : r.text ?? (n !== null ? n.toFixed(1) : "—"),
              history: hist,
            };
          }
        }
      }
    }
    if (fastVal !== undefined) {
      return {
        num: fastVal,
        text: fastVal.toFixed(1),
        history: fHist && fHist.length > 1 ? fHist : [fastVal],
      };
    }
    // Helpful deterministic preview values when simulated board lacks a specific reading
    const sk = sourceKey.toLowerCase();
    if (sk.includes("temp")) return { num: 47.2, text: "47.2", history: [45.1, 45.8, 46.2, 46.7, 47.0, 47.2] };
    if (sk.includes("voltage")) return { num: 12.4, text: "12.4", history: [12.3, 12.4, 12.4, 12.35, 12.4] };
    if (sk.includes("watt") || sk.includes("power")) return { num: 4.8, text: "4.8", history: [4.2, 4.4, 4.9, 4.7, 4.6, 5.1, 4.8] };
    if (sk.includes("yaw")) return { num: 24.5, text: "24.5", history: [20.0, 22.1, 23.8, 24.5] };
    if (fallbackKind === "compass") return { num: 24.5, text: "24.5", history: [24.5] };
    if (fallbackKind === "gauge") return { num: 47.2, text: "47.2", history: [45, 46, 47.2] };
    if (fallbackKind === "bar") return { num: 12.4, text: "12.4", history: [12.3, 12.4] };
    if (fallbackKind === "chart" || fallbackKind === "spark") {
      return { num: 4.8, text: "4.8", history: [4.2, 4.4, 4.9, 4.7, 4.6, 5.1, 4.8] };
    }
    return { num: localNum ?? null, text: localNum !== undefined ? String(localNum) : "—", history: [] };
  }

  function resolveValue(w: WidgetDef) {
    return resolveSource(w.boardId, w.sourceKey, w.kind, w.localNum, w.localBool);
  }

  function sparkPolyline(vals: number[], minBound?: number, maxBound?: number, width = 100, height = 40): {
    line: string;
    area: string;
    warnY: number | null;
  } {
    const pts = vals.length >= 2 ? vals : vals.length === 1 ? [vals[0]!, vals[0]!] : [0, 0];
    let lo = minBound !== undefined && Number.isFinite(minBound) ? minBound : Math.min(...pts);
    let hi = maxBound !== undefined && Number.isFinite(maxBound) ? maxBound : Math.max(...pts);
    if (hi <= lo) {
      lo -= 1;
      hi += 1;
    }
    const pad = 3;
    const innerH = Math.max(4, height - pad * 2);
    const coords = pts.map((v, i) => {
      const x = (i / Math.max(1, pts.length - 1)) * width;
      const t = Math.max(0, Math.min(1, (v - lo) / (hi - lo)));
      const y = pad + (1 - t) * innerH;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    });
    const line = coords.join(" ");
    const area = `0,${height} ${line} ${width},${height}`;
    return { line, area, warnY: null };
  }

  function sparkWarnY(warn: number | undefined, vals: number[], minBound?: number, maxBound?: number, height = 40): number | null {
    if (warn === undefined || !Number.isFinite(warn)) return null;
    const pts = vals.length >= 1 ? vals : [0];
    let lo = minBound !== undefined && Number.isFinite(minBound) ? minBound : Math.min(...pts);
    let hi = maxBound !== undefined && Number.isFinite(maxBound) ? maxBound : Math.max(...pts);
    if (hi <= lo) {
      lo -= 1;
      hi += 1;
    }
    if (warn < lo || warn > hi) return null;
    const pad = 3;
    const innerH = Math.max(4, height - pad * 2);
    return pad + (1 - (warn - lo) / (hi - lo)) * innerH;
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
    const boardId = def.boardId ?? (defaultBoardId || orionBoards[0]?.id || "");
    const created: WidgetDef = {
      id,
      kind: def.kind,
      title: def.title,
      boardId,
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
      items: isContainerKind(def.kind) ? (def.items ?? defaultContainerItems(boardId)) : def.items,
      carouselIntervalSec: def.kind === "carousel" ? (def.carouselIntervalSec ?? 4) : def.carouselIntervalSec,
    };
    updateActivePage((p) => ({ ...p, widgets: [...p.widgets, created] }));
    selectedWidgetId = id;
  }

  function updateWidget(id: string, patch: Partial<WidgetDef>) {
    updateActivePage((p) => ({
      ...p,
      widgets: p.widgets.map((w) => {
        if (w.id !== id) return w;
        const merged = { ...w, ...patch };
        if (patch.kind && isContainerKind(patch.kind) && (!merged.items || merged.items.length === 0)) {
          merged.items = defaultContainerItems(merged.boardId);
        }
        if (patch.kind === "carousel" && merged.carouselIntervalSec === undefined) {
          merged.carouselIntervalSec = 4;
        }
        return merged;
      }),
    }));
  }

  function deleteWidget(id: string) {
    updateActivePage((p) => ({ ...p, widgets: p.widgets.filter((w) => w.id !== id) }));
    if (selectedWidgetId === id) selectedWidgetId = null;
  }

  function duplicateWidget(w: WidgetDef) {
    const copy = JSON.parse(JSON.stringify($state.snapshot(w))) as WidgetDef;
    const slot = findFreeSlot(copy.w, copy.h, activePage.cols, activePage.rows, activePage.widgets);
    copy.id = `w-${Date.now()}-${Math.random().toString(36).slice(2, 5)}`;
    copy.title = `${copy.title} Copy`;
    copy.col = slot.col;
    copy.row = slot.row;
    updateActivePage((p) => ({ ...p, widgets: [...p.widgets, copy] }));
    selectedWidgetId = copy.id;
  }

  // Container sub-item mutators
  function addContainerItem(w: WidgetDef, preset?: Partial<ContainerItem>) {
    const existing = w.items ?? [];
    const nextItem: ContainerItem = {
      id: `ci-${Date.now()}-${Math.random().toString(36).slice(2, 5)}`,
      label: preset?.label ?? `Metric ${existing.length + 1}`,
      boardId: preset?.boardId ?? w.boardId,
      sourceKey: preset?.sourceKey ?? `local:ci${existing.length + 1}`,
      unit: preset?.unit ?? "",
      color: preset?.color ?? PALETTE[existing.length % PALETTE.length],
      min: preset?.min ?? 0,
      max: preset?.max ?? 100,
      warn: preset?.warn,
      kind: preset?.kind ?? "kpi",
      localNum: preset?.localNum ?? 42,
      localBool: preset?.localBool ?? true,
    };
    updateWidget(w.id, { items: [...existing, nextItem] });
  }

  function updateContainerItem(w: WidgetDef, itemId: string, patch: Partial<ContainerItem>) {
    const items = (w.items ?? []).map((it) => (it.id === itemId ? { ...it, ...patch } : it));
    updateWidget(w.id, { items });
  }

  function removeContainerItem(w: WidgetDef, itemId: string) {
    const items = (w.items ?? []).filter((it) => it.id !== itemId);
    updateWidget(w.id, { items });
    const idx = containerIdx[w.id] ?? 0;
    if (idx >= items.length) {
      containerIdx[w.id] = Math.max(0, items.length - 1);
    }
  }

  function moveContainerItem(w: WidgetDef, index: number, delta: -1 | 1) {
    const items = [...(w.items ?? [])];
    const target = index + delta;
    if (target < 0 || target >= items.length) return;
    const tmp = items[index]!;
    items[index] = items[target]!;
    items[target] = tmp;
    updateWidget(w.id, { items });
  }

  function isAccordionItemOpen(widgetId: string, itemId: string, index: number): boolean {
    const map = accordionOpen[widgetId];
    if (!map || map[itemId] === undefined) return index === 0;
    return map[itemId]!;
  }

  function toggleAccordionItem(widgetId: string, itemId: string, index: number) {
    const prev = accordionOpen[widgetId] ?? {};
    const cur = prev[itemId] === undefined ? index === 0 : prev[itemId]!;
    accordionOpen = {
      ...accordionOpen,
      [widgetId]: { ...prev, [itemId]: !cur },
    };
  }

  // Pointer drag-to-move & drag-to-resize directly on snap grid
  function startWidgetDrag(e: PointerEvent, w: WidgetDef, mode: "move" | "resize") {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (mode === "move" && target?.closest("button, input, select, [data-resize-handle], [data-no-drag]")) return;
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
    if (rect.width <= 0 || rect.height <= 0) return { col: 1, row: 1 };
    const col = Math.max(1, Math.min(activePage.cols, Math.floor(((clientX - rect.left) / rect.width) * activePage.cols) + 1));
    const row = Math.max(1, Math.min(activePage.rows, Math.floor(((clientY - rect.top) / rect.height) * activePage.rows) + 1));
    return { col, row };
  }

  function pointInsideGrid(clientX: number, clientY: number): boolean {
    if (!gridEl) return false;
    const rect = gridEl.getBoundingClientRect();
    return clientX >= rect.left && clientX <= rect.right && clientY >= rect.top && clientY <= rect.bottom;
  }

  function previewSpanForTree(item: TreeDrag | null, cell: { col: number; row: number }): {
    col: number;
    row: number;
    w: number;
    h: number;
  } {
    const meta = WIDGET_META.find((m) => m.kind === item?.kind);
    const w = Math.min(activePage.cols, meta?.defaultW ?? 3);
    const h = Math.min(activePage.rows, meta?.defaultH ?? 2);
    return {
      col: Math.max(1, Math.min(activePage.cols - w + 1, cell.col)),
      row: Math.max(1, Math.min(activePage.rows - h + 1, cell.row)),
      w,
      h,
    };
  }

  function parseTreeDrag(raw: string | null | undefined): TreeDrag | null {
    if (!raw) return null;
    try {
      const obj = JSON.parse(raw) as Partial<TreeDrag>;
      if (obj && typeof obj.title === "string" && typeof obj.sourceKey === "string" && typeof obj.kind === "string" && VALID_KINDS.has(obj.kind)) {
        return {
          kind: obj.kind as WidgetKind,
          boardId: typeof obj.boardId === "string" ? obj.boardId : "",
          title: obj.title,
          sourceKey: obj.sourceKey,
          cameraId: typeof obj.cameraId === "string" ? obj.cameraId : undefined,
          unit: typeof obj.unit === "string" ? obj.unit : undefined,
          min: typeof obj.min === "number" ? obj.min : undefined,
          max: typeof obj.max === "number" ? obj.max : undefined,
          warn: typeof obj.warn === "number" ? obj.warn : undefined,
        };
      }
    } catch {
      // Ignore non-JSON drag payloads
    }
    return null;
  }

  function hasTopicTransfer(dt: DataTransfer | null): boolean {
    if (!dt) return false;
    const types = Array.from(dt.types ?? []);
    return types.includes("application/x-atlas-topic") || types.includes("text/plain");
  }

  function onTreeDragStart(e: DragEvent, it: TreeDrag) {
    // Native HTML5 DnD took over — stop pointer-drag fallback cleanly
    if (cancelPointerTracker) {
      cancelPointerTracker();
      cancelPointerTracker = null;
    }
    pointerDrag = null;
    armedTree = null;
    draggingTree = it;
    if (e.dataTransfer) {
      const serialized = JSON.stringify(it);
      try {
        e.dataTransfer.setData("application/x-atlas-topic", serialized);
        e.dataTransfer.setData("text/plain", serialized);
      } catch {
        // Ignore restricted WebView dataTransfer errors
      }
      e.dataTransfer.effectAllowed = "copy";
    }
  }

  function onTreeDragEnd() {
    draggingTree = null;
    treeDropCell = null;
  }

  function startTreePointerDrag(e: PointerEvent, it: TreeDrag) {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("[data-arm-topic]")) return;
    // IMPORTANT: Do NOT call e.preventDefault() here so native HTML5 `dragstart` still fires first!
    // If HTML5 DnD doesn't fire (e.g. WebKitGTK / pointer-only drag), this tracker activates after >6px.
    if (cancelPointerTracker) cancelPointerTracker();
    const startX = e.clientX;
    const startY = e.clientY;
    let active = false;

    const detach = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      if (cancelPointerTracker === detach) cancelPointerTracker = null;
    };
    cancelPointerTracker = detach;

    const onMove = (ev: PointerEvent) => {
      const dist = Math.hypot(ev.clientX - startX, ev.clientY - startY);
      if (!active && dist < 7) return;
      if (!active) {
        active = true;
        armedTree = null;
        draggingTree = it;
      }
      pointerDrag = { item: it, x: ev.clientX, y: ev.clientY, active: true };
      if (pointInsideGrid(ev.clientX, ev.clientY)) {
        treeDropCell = cellFromClient(ev.clientX, ev.clientY);
      } else {
        treeDropCell = null;
      }
    };

    const onUp = (ev: PointerEvent) => {
      detach();
      if (active) {
        suppressNextTreeClick = true;
        window.setTimeout(() => (suppressNextTreeClick = false), 50);
        if (pointInsideGrid(ev.clientX, ev.clientY)) {
          const cell = cellFromClient(ev.clientX, ev.clientY);
          addWidget({ ...it, col: cell.col, row: cell.row });
          showToast(`Placed ${it.title} at (${cell.col}, ${cell.row})`, "info");
        }
        pointerDrag = null;
        draggingTree = null;
        treeDropCell = null;
      }
    };

    const onCancel = () => {
      // Browser fired pointercancel because native HTML5 dragstart took over:
      // detach listeners WITHOUT clearing draggingTree!
      detach();
      pointerDrag = null;
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
  }

  function onGridDragOver(e: DragEvent) {
    if (!draggingTree && !hasTopicTransfer(e.dataTransfer)) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
    treeDropCell = cellFromClient(e.clientX, e.clientY);
  }

  function onGridDragLeave(e: DragEvent) {
    const current = e.currentTarget as HTMLElement | null;
    const related = e.relatedTarget as Node | null;
    if (current && related && current.contains(related)) return;
    treeDropCell = null;
  }

  function onGridDrop(e: DragEvent) {
    e.preventDefault();
    e.stopPropagation();
    const payload =
      draggingTree ??
      parseTreeDrag(e.dataTransfer?.getData("application/x-atlas-topic")) ??
      parseTreeDrag(e.dataTransfer?.getData("text/plain"));
    const cell = cellFromClient(e.clientX, e.clientY);
    draggingTree = null;
    treeDropCell = null;
    pointerDrag = null;
    if (!payload) return;
    addWidget({ ...payload, col: cell.col, row: cell.row });
    showToast(`Placed ${payload.title} at (${cell.col}, ${cell.row})`, "info");
  }

  function onGridPointerMove(e: PointerEvent) {
    if (!armedTree) return;
    treeDropCell = cellFromClient(e.clientX, e.clientY);
  }

  function onGridClick(e: MouseEvent) {
    if (!armedTree) return;
    e.preventDefault();
    e.stopPropagation();
    const cell = cellFromClient(e.clientX, e.clientY);
    const item = armedTree;
    armedTree = null;
    treeDropCell = null;
    addWidget({ ...item, col: cell.col, row: cell.row });
    showToast(`Placed ${item.title} at (${cell.col}, ${cell.row})`, "info");
  }

  function openContextMenu(e: MouseEvent, widgetId: string) {
    e.preventDefault();
    e.stopPropagation();
    selectedWidgetId = widgetId;
    const x = Math.min(window.innerWidth - 280, e.clientX);
    const y = Math.min(window.innerHeight - 360, e.clientY);
    ctxMenu = { x: Math.max(8, x), y: Math.max(8, y), widgetId };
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

  // Export & Import JSON layout persistence
  function exportLayoutJson() {
    const snapshotPages = $state.snapshot(pages);
    const payload = {
      schema: "atlas.elastic.layout.v1",
      exportedAt: new Date().toISOString(),
      activePageId: activePage.id,
      pages: snapshotPages,
    };
    const json = JSON.stringify(payload, null, 2);
    const blob = new Blob([json], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `atlas-dashboard-${new Date().toISOString().slice(0, 10)}.json`;
    document.body.appendChild(a);
    a.click();
    a.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    const totalW = snapshotPages.reduce((sum, p) => sum + p.widgets.length, 0);
    showToast(`Exported ${snapshotPages.length} page(s), ${totalW} widget(s)`, "ok");
  }

  function sanitizeImportedPages(raw: unknown): { pages: DashPage[]; activePageId?: string } | { error: string } {
    let rawPages: unknown = null;
    let preferredActive: string | undefined;
    if (Array.isArray(raw)) {
      rawPages = raw;
    } else if (raw && typeof raw === "object" && Array.isArray((raw as { pages?: unknown }).pages)) {
      rawPages = (raw as { pages: unknown[] }).pages;
      const aid = (raw as { activePageId?: unknown }).activePageId;
      if (typeof aid === "string") preferredActive = aid;
    } else {
      return { error: "Expected JSON with a 'pages' array." };
    }
    const list = rawPages as unknown[];
    if (list.length === 0) return { error: "Layout JSON contains zero pages." };

    const cleanPages: DashPage[] = [];
    for (let pi = 0; pi < list.length; pi++) {
      const p = list[pi] as Record<string, unknown> | null;
      if (!p || typeof p !== "object") return { error: `Page #${pi + 1} is not an object.` };
      const cols = Math.max(4, Math.min(32, Number(p.cols) || 12));
      const rows = Math.max(3, Math.min(24, Number(p.rows) || 8));
      const rawWidgets = Array.isArray(p.widgets) ? p.widgets : [];
      const cleanWidgets: WidgetDef[] = [];
      for (let wi = 0; wi < rawWidgets.length; wi++) {
        const rw = rawWidgets[wi] as Record<string, unknown> | null;
        if (!rw || typeof rw !== "object") continue;
        const kind = typeof rw.kind === "string" && VALID_KINDS.has(rw.kind) ? (rw.kind as WidgetKind) : "kpi";
        const wSpan = Math.max(1, Math.min(cols, Math.round(Number(rw.w) || 3)));
        const hSpan = Math.max(1, Math.min(rows, Math.round(Number(rw.h) || 2)));
        const col = Math.max(1, Math.min(cols - wSpan + 1, Math.round(Number(rw.col) || 1)));
        const row = Math.max(1, Math.min(rows - hSpan + 1, Math.round(Number(rw.row) || 1)));
        const rawItems = Array.isArray(rw.items) ? rw.items : undefined;
        const cleanItems: ContainerItem[] | undefined = rawItems
          ? rawItems
              .filter((x): x is Record<string, unknown> => Boolean(x && typeof x === "object"))
              .map((ci, idx) => ({
                id: typeof ci.id === "string" && ci.id ? ci.id : `ci-${idx + 1}`,
                label: typeof ci.label === "string" ? ci.label : `Item ${idx + 1}`,
                boardId: typeof ci.boardId === "string" ? ci.boardId : undefined,
                sourceKey: typeof ci.sourceKey === "string" ? ci.sourceKey : `local:ci${idx + 1}`,
                unit: typeof ci.unit === "string" ? ci.unit : undefined,
                color: typeof ci.color === "string" ? ci.color : undefined,
                min: typeof ci.min === "number" && Number.isFinite(ci.min) ? ci.min : undefined,
                max: typeof ci.max === "number" && Number.isFinite(ci.max) ? ci.max : undefined,
                warn: typeof ci.warn === "number" && Number.isFinite(ci.warn) ? ci.warn : undefined,
                kind:
                  ci.kind === "kpi" || ci.kind === "bar" || ci.kind === "led" || ci.kind === "spark"
                    ? ci.kind
                    : "kpi",
                localNum: typeof ci.localNum === "number" ? ci.localNum : undefined,
                localBool: typeof ci.localBool === "boolean" ? ci.localBool : undefined,
              }))
          : undefined;
        cleanWidgets.push({
          id: typeof rw.id === "string" && rw.id ? rw.id : `w-${pi}-${wi}-${Date.now()}`,
          kind,
          title: typeof rw.title === "string" && rw.title ? rw.title : "Widget",
          boardId: typeof rw.boardId === "string" ? rw.boardId : "",
          sourceKey: typeof rw.sourceKey === "string" ? rw.sourceKey : `local:w${wi}`,
          cameraId: typeof rw.cameraId === "string" ? rw.cameraId : undefined,
          unit: typeof rw.unit === "string" ? rw.unit : undefined,
          col,
          row,
          w: wSpan,
          h: hSpan,
          min: typeof rw.min === "number" && Number.isFinite(rw.min) ? rw.min : undefined,
          max: typeof rw.max === "number" && Number.isFinite(rw.max) ? rw.max : undefined,
          warn: typeof rw.warn === "number" && Number.isFinite(rw.warn) ? rw.warn : undefined,
          color: typeof rw.color === "string" ? rw.color : PALETTE[wi % PALETTE.length],
          localBool: typeof rw.localBool === "boolean" ? rw.localBool : undefined,
          localNum: typeof rw.localNum === "number" && Number.isFinite(rw.localNum) ? rw.localNum : undefined,
          bannerText: typeof rw.bannerText === "string" ? rw.bannerText : undefined,
          items: cleanItems,
          carouselIntervalSec:
            typeof rw.carouselIntervalSec === "number" && Number.isFinite(rw.carouselIntervalSec)
              ? Math.max(0, rw.carouselIntervalSec)
              : undefined,
        });
      }
      cleanPages.push({
        id: typeof p.id === "string" && p.id ? p.id : `page-${pi + 1}`,
        name: typeof p.name === "string" && p.name.trim() ? p.name.trim() : `Page ${pi + 1}`,
        cols,
        rows,
        widgets: cleanWidgets,
      });
    }
    return { pages: cleanPages, activePageId: preferredActive };
  }

  async function handleImportFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    try {
      const text = await file.text();
      const parsed = JSON.parse(text) as unknown;
      const result = sanitizeImportedPages(parsed);
      if ("error" in result) {
        showToast(`Import failed: ${result.error}`, "err");
        return;
      }
      pages = result.pages;
      activePageId =
        result.activePageId && result.pages.some((p) => p.id === result.activePageId)
          ? result.activePageId
          : result.pages[0]!.id;
      selectedWidgetId = null;
      savePages(result.pages);
      const totalW = result.pages.reduce((sum, p) => sum + p.widgets.length, 0);
      showToast(`Imported ${result.pages.length} page(s), ${totalW} widget(s)`, "ok");
    } catch (err) {
      showToast(`Import failed: ${err instanceof Error ? err.message : "Invalid JSON"}`, "err");
    }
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

  // Always-available local/container draggable items in left sidebar
  const localTreeItems = $derived.by(() => {
    const primary = defaultBoardId || orionBoards[0]?.id || "";
    const base: TreeItem[] = [
      { kind: "gauge",     boardId: primary, title: "SoC Thermal",     sourceKey: "thermal:temp",  unit: "°C", min: 0, max: 100, warn: 75, badge: "°C" },
      { kind: "bar",       boardId: primary, title: "Supply Rail",     sourceKey: "power:voltage", unit: "V",  min: 0, max: 14, badge: "V" },
      { kind: "chart",     boardId: primary, title: "Bus Power",       sourceKey: "power:watts",   unit: "W",  min: 0, max: 15, warn: 12, badge: "W" },
      { kind: "compass",   boardId: primary, title: "Heading Gyro",    sourceKey: "imu:yaw",       unit: "°",  min: -180, max: 180, badge: "°" },
      { kind: "group",     boardId: primary, title: "Metrics Group",   sourceKey: "local:group",   badge: "grp" },
      { kind: "accordion", boardId: primary, title: "Accordion Stack", sourceKey: "local:acc",     badge: "acc" },
      { kind: "tabs",      boardId: primary, title: "Tabbed Panel",    sourceKey: "local:tabs",    badge: "tab" },
      { kind: "carousel",  boardId: primary, title: "Slide Carousel",  sourceKey: "local:deck",    badge: "deck" },
    ];
    const q = treeSearch.trim().toLowerCase();
    return q
      ? base.filter((it) => it.title.toLowerCase().includes(q) || it.sourceKey.toLowerCase().includes(q))
      : base;
  });

  // Available topic suggestions for the Inspector's selected widget board
  const inspectorTopicOptions = $derived.by(() => {
    const bid = selectedWidget?.boardId || defaultBoardId || orionBoards[0]?.id || "";
    const out: { sourceKey: string; label: string; unit?: string; min?: number; max?: number; warn?: number }[] = [
      { sourceKey: "thermal:temp", label: "thermal:temp (SoC Thermal)", unit: "°C", min: 0, max: 100, warn: 75 },
      { sourceKey: "power:voltage", label: "power:voltage (Supply Rail)", unit: "V", min: 0, max: 14 },
      { sourceKey: "power:watts", label: "power:watts (Bus Power)", unit: "W", min: 0, max: 15, warn: 12 },
      { sourceKey: "imu:yaw", label: "imu:yaw (Heading)", unit: "°", min: -180, max: 180 },
      { sourceKey: "imu:pitch", label: "imu:pitch (Pitch)", unit: "°", min: -90, max: 90 },
      { sourceKey: "imu:roll", label: "imu:roll (Roll)", unit: "°", min: -180, max: 180 },
      { sourceKey: "imu:3d", label: "imu:3d (3D IMU Attitude)" },
      { sourceKey: "field:pose", label: "field:pose (Robot Field Pose)" },
    ];
    const seen = new Set(out.map((o) => o.sourceKey));
    const bv = bid ? topic<BoardView>(`board:${bid}`) : undefined;
    for (const dev of bv?.hardware ?? []) {
      for (const r of dev.readings as BoardReading[]) {
        const key = `${dev.name}:${r.name}`;
        if (seen.has(key)) continue;
        seen.add(key);
        out.push({
          sourceKey: key,
          label: `${dev.shown} · ${r.name}${r.unit ? ` (${r.unit})` : ""}`,
          unit: r.unit ?? undefined,
          min: r.low ?? undefined,
          max: r.high ?? undefined,
          warn: r.warn_high ?? undefined,
        });
      }
    }
    return out;
  });

  const selectedBoardCameras = $derived.by(() => {
    if (!selectedWidget?.boardId) return [] as BoardCamera[];
    const bv = topic<BoardView>(`board:${selectedWidget.boardId}`);
    return bv?.cameras ?? [];
  });

  function parseOptionalNum(raw: string): number | undefined {
    const trimmed = raw.trim();
    if (trimmed === "") return undefined;
    const n = Number(trimmed);
    return Number.isFinite(n) ? n : undefined;
  }

  function commitSliderEdit(w: WidgetDef) {
    if (editingSliderId !== w.id) return;
    editingSliderId = null;
    const parsed = Number(sliderDraft.trim());
    if (!Number.isFinite(parsed)) return;
    const lo = w.min ?? 0;
    const hi = w.max ?? 100;
    const clamped = Math.max(lo, Math.min(hi, parsed));
    updateWidget(w.id, { localNum: clamped });
  }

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
    {:else if kind === "group"}
      <rect x="3" y="3" width="9" height="5.5" rx="1.2" fill="#1e293b" stroke="#38bdf8" stroke-width="0.9" />
      <rect x="14" y="3" width="9" height="5.5" rx="1.2" fill="#1e293b" stroke="#10b981" stroke-width="0.9" />
      <rect x="3" y="10" width="9" height="5" rx="1.2" fill="#1e293b" stroke="#f59e0b" stroke-width="0.9" />
      <rect x="14" y="10" width="9" height="5" rx="1.2" fill="#1e293b" stroke="#a855f7" stroke-width="0.9" />
    {:else if kind === "accordion"}
      <rect x="3" y="3" width="20" height="5.5" rx="1" fill="#1e293b" stroke="#38bdf8" stroke-width="0.9" />
      <rect x="3" y="10" width="20" height="2.3" rx="0.8" fill="#2c3543" />
      <rect x="3" y="13.4" width="20" height="2.3" rx="0.8" fill="#2c3543" />
    {:else if kind === "tabs"}
      <rect x="3" y="3" width="6" height="3" rx="1" fill="#e5484d" />
      <rect x="10" y="3" width="6" height="3" rx="1" fill="#2c3543" />
      <rect x="17" y="3" width="6" height="3" rx="1" fill="#2c3543" />
      <rect x="3" y="6.8" width="20" height="8.5" rx="1.2" fill="#1e293b" stroke="#334155" stroke-width="0.8" />
    {:else if kind === "carousel"}
      <polyline points="5.5,6.5 3.5,9 5.5,11.5" fill="none" stroke="#94a3b8" stroke-width="1.2" />
      <rect x="7.5" y="4" width="11" height="8.5" rx="1.5" fill="#1e293b" stroke="#a855f7" stroke-width="1" />
      <polyline points="20.5,6.5 22.5,9 20.5,11.5" fill="none" stroke="#94a3b8" stroke-width="1.2" />
      <circle cx="11" cy="14.8" r="1" fill="#a855f7" />
      <circle cx="13.5" cy="14.8" r="0.8" fill="#475569" />
      <circle cx="16" cy="14.8" r="0.8" fill="#475569" />
    {:else}
      <rect x="3" y="6" width="20" height="6" rx="2" fill="#10b981" />
    {/if}
  </svg>
{/snippet}

{#snippet subItemMetric(item: ContainerItem, parentBoardId: string, large: boolean)}
  {@const bid = item.boardId || parentBoardId}
  {@const r = resolveSource(bid, item.sourceKey, item.kind ?? "kpi", item.localNum, item.localBool)}
  {@const col = item.color || "#38bdf8"}
  {@const isWarn = item.warn !== undefined && r.num !== null && r.num >= item.warn}
  {@const accent = isWarn ? "#e5484d" : col}
  {#if item.kind === "bar"}
    {@const lo = item.min ?? 0}
    {@const hi = item.max ?? 100}
    {@const pct = r.num !== null ? Math.max(0, Math.min(100, ((r.num - lo) / Math.max(0.001, hi - lo)) * 100)) : 0}
    <div class="ci-metric" class:large>
      <div class="ci-val-row mono">
        <b style="color:{isWarn ? '#ff7b80' : '#f8fafc'}">{r.text}</b>
        {#if item.unit}<span class="faint">{item.unit}</span>{/if}
      </div>
      <div class="ci-bar-track"><div class="ci-bar-fill" style="width:{pct}%;background:{accent}"></div></div>
    </div>
  {:else if item.kind === "led"}
    {@const on = Boolean(item.localBool ?? (r.num !== null && r.num > 0))}
    <div class="ci-metric ci-led-row" class:large>
      <span class="ci-led-dot" class:on style="--orb:{accent}"></span>
      <b class="mono">{on ? "TRUE" : "FALSE"}</b>
    </div>
  {:else if item.kind === "spark"}
    {@const sp = sparkPolyline(r.history, item.min, item.max, 120, 34)}
    {@const wy = sparkWarnY(item.warn, r.history, item.min, item.max, 34)}
    <div class="ci-metric" class:large>
      <div class="ci-val-row mono">
        <b style="color:{isWarn ? '#ff7b80' : '#f8fafc'}">{r.text}</b>
        {#if item.unit}<span class="faint">{item.unit}</span>{/if}
      </div>
      <svg class="ci-spark" viewBox="0 0 120 34" preserveAspectRatio="none">
        {#if wy !== null}
          <line x1="0" y1={wy} x2="120" y2={wy} stroke="#f59e0b" stroke-dasharray="3 2" stroke-width="1" />
        {/if}
        <polygon points={sp.area} fill={accent} fill-opacity="0.18" />
        <polyline points={sp.line} fill="none" stroke={accent} stroke-width="1.8" vector-effect="non-scaling-stroke" />
      </svg>
    </div>
  {:else}
    <div class="ci-metric" class:large>
      <div class="ci-val-row mono">
        <b style="color:{isWarn ? '#ff7b80' : '#f8fafc'}">{r.text}</b>
        {#if item.unit}<span class="faint">{item.unit}</span>{/if}
      </div>
    </div>
  {/if}
{/snippet}

{#snippet content()}
  <div class="el-shell" data-workspace="elastic-dashboard">
    <!-- Multi-Page Tab Bar + Grid Controls + Export/Import + Pop-out -->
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

      <div class="el-tools">
        <button type="button" class="btn sm {showTree ? 'pri' : 'quiet'}" onclick={() => (showTree = !showTree)}>
          <Icon name="layers" />Topics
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
          <option value="12x8">12×8</option>
          <option value="16x10">16×10</option>
          <option value="20x12">20×12</option>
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
          <option value="">+ Widget…</option>
          <optgroup label="Telemetry & Controls">
            {#each WIDGET_META.filter((m) => !m.isContainer) as m (m.kind)}
              <option value={m.kind}>{m.label}</option>
            {/each}
          </optgroup>
          <optgroup label="Layout Containers">
            {#each WIDGET_META.filter((m) => m.isContainer) as m (m.kind)}
              <option value={m.kind}>{m.label}</option>
            {/each}
          </optgroup>
        </select>

        <button
          type="button"
          class="btn sm quiet"
          data-export-layout
          title="Export multi-page dashboard layout as JSON"
          onclick={exportLayoutJson}
        >
          <Icon name="download" />Export
        </button>

        <button
          type="button"
          class="btn sm quiet"
          data-import-layout
          title="Import dashboard layout from JSON"
          onclick={() => importInputEl?.click()}
        >
          <Icon name="upload" />Import
        </button>
        <input
          bind:this={importInputEl}
          type="file"
          accept=".json,application/json"
          class="sr-only-inp"
          aria-label="Import dashboard layout JSON file"
          onchange={handleImportFile}
        />

        {#if !solo}
          <button type="button" class="btn sm" data-popout-dashboard onclick={popoutDashboard}>
            <Icon name="external" />Pop-out
          </button>
        {/if}
      </div>
    </div>

    <!-- Armed click-to-drop bar -->
    {#if armedTree}
      <div class="arm-bar">
        <Icon name="target" />
        <span>Click any grid cell to place <b>{armedTree.title}</b></span>
        <span class="sp"></span>
        <button
          type="button"
          class="btn sm quiet"
          onclick={() => {
            armedTree = null;
            treeDropCell = null;
          }}
        >Cancel (Esc)</button>
      </div>
    {/if}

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
                        class:on={armedTree?.sourceKey === it.sourceKey && armedTree?.boardId === it.boardId}
                        draggable="true"
                        role="button"
                        tabindex="0"
                        data-tree-topic={it.sourceKey}
                        ondragstart={(e) => onTreeDragStart(e, it)}
                        ondragend={onTreeDragEnd}
                        onpointerdown={(e) => startTreePointerDrag(e, it)}
                        onclick={() => {
                          if (suppressNextTreeClick) return;
                          addWidget(it);
                        }}
                        onkeydown={(e) => {
                          if (e.key === "Enter" || e.key === " ") {
                            e.preventDefault();
                            addWidget(it);
                          }
                        }}
                        title="Drag onto any grid cell, click crosshair to aim cell, or click to auto-place"
                      >
                        <span class="ell">{it.title.replace(`${entry.board.name} · `, "")}</span>
                        <span class="tree-item-r">
                          <span class="chip neu mono">{it.badge}</span>
                          <button
                            type="button"
                            class="tree-arm-btn"
                            data-arm-topic
                            title="Click-to-drop on a specific cell"
                            aria-label="Place {it.title} on chosen cell"
                            onclick={(e) => {
                              e.stopPropagation();
                              armedTree = armedTree?.sourceKey === it.sourceKey && armedTree?.boardId === it.boardId ? null : it;
                              treeDropCell = null;
                            }}
                          ><Icon name="target" /></button>
                        </span>
                      </div>
                    {/each}
                  </div>
                {/if}
              </div>
            {:else}
              <div class="faint tree-empty">
                No online Orion boards yet. Drag a Quick Topic / Container below or connect a board.
              </div>
            {/each}

            <!-- Quick Topics & Layout Containers (always draggable!) -->
            {#if localTreeItems.length > 0}
              <div class="tree-grp">
                <button
                  type="button"
                  class="tree-grp-btn"
                  onclick={() => (collapsedBoards["__local"] = !collapsedBoards["__local"])}
                >
                  <span class="dot" style="background:var(--accent)"></span>
                  <b class="ell">Quick Topics &amp; Containers</b>
                  <span class="sp"></span>
                  <span class="faint mono">{localTreeItems.length}</span>
                </button>
                {#if !collapsedBoards["__local"]}
                  <div class="tree-items">
                    {#each localTreeItems as it (`local:${it.kind}:${it.sourceKey}`)}
                      <div
                        class="tree-item"
                        class:on={armedTree?.sourceKey === it.sourceKey && armedTree?.kind === it.kind}
                        draggable="true"
                        role="button"
                        tabindex="0"
                        data-tree-topic={it.sourceKey}
                        ondragstart={(e) => onTreeDragStart(e, it)}
                        ondragend={onTreeDragEnd}
                        onpointerdown={(e) => startTreePointerDrag(e, it)}
                        onclick={() => {
                          if (suppressNextTreeClick) return;
                          addWidget(it);
                        }}
                        onkeydown={(e) => {
                          if (e.key === "Enter" || e.key === " ") {
                            e.preventDefault();
                            addWidget(it);
                          }
                        }}
                        title="Drag onto any grid cell, click crosshair to aim cell, or click to auto-place"
                      >
                        <span class="ell">{it.title}</span>
                        <span class="tree-item-r">
                          <span class="chip neu mono">{it.badge}</span>
                          <button
                            type="button"
                            class="tree-arm-btn"
                            data-arm-topic
                            title="Click-to-drop on a specific cell"
                            aria-label="Place {it.title} on chosen cell"
                            onclick={(e) => {
                              e.stopPropagation();
                              armedTree = armedTree?.sourceKey === it.sourceKey && armedTree?.kind === it.kind ? null : it;
                              treeDropCell = null;
                            }}
                          ><Icon name="target" /></button>
                        </span>
                      </div>
                    {/each}
                  </div>
                {/if}
              </div>
            {/if}
          </div>
        </aside>
      {/if}

      <!-- Visible Snap Grid Canvas -->
      <div
        class="el-stage-wrap"
        role="presentation"
        ondragover={onGridDragOver}
        ondrop={onGridDrop}
      >
        <div
          bind:this={gridEl}
          class="el-grid"
          class:armed={Boolean(armedTree)}
          style="--cols:{activePage.cols}; --rows:{activePage.rows}"
          data-elastic-grid
          role="region"
          aria-label="Elastic telemetry snap grid"
          ondragenter={onGridDragOver}
          ondragover={onGridDragOver}
          ondragleave={onGridDragLeave}
          ondrop={onGridDrop}
        >
          {#if armedTree}
            <button
              type="button"
              class="arm-drop-overlay"
              aria-label="Click a grid cell to place {armedTree.title}"
              onpointermove={onGridPointerMove}
              onpointerleave={() => (treeDropCell = null)}
              onclick={onGridClick}
            ></button>
          {/if}
          <!-- Explicit Visible Snap Grid Cell Matrix -->
          <div class="snap-cells" aria-hidden="true">
            {#each gridCells as idx (idx)}
              {@const c = (idx % activePage.cols) + 1}
              {@const r = Math.floor(idx / activePage.cols) + 1}
              {@const isHot = Boolean(treeDropCell && treeDropCell.col === c && treeDropCell.row === r)}
              <div class="snap-cell" class:drop-hot={isHot}></div>
            {/each}
          </div>

          <!-- Live Ghost Preview while Moving/Resizing or Dropping from Tree -->
          {#if dragOp}
            <div
              class="ghost-cell"
              style="grid-column:{dragOp.previewCol} / span {dragOp.previewW}; grid-row:{dragOp.previewRow} / span {dragOp.previewH}"
            ></div>
          {/if}
          {#if treeDropCell && activeTreePayload}
            {@const preview = previewSpanForTree(activeTreePayload, treeDropCell)}
            <div
              class="ghost-cell tree-drop"
              data-drop-preview
              style="grid-column:{preview.col} / span {preview.w}; grid-row:{preview.row} / span {preview.h}"
            >
              <span class="drop-badge mono">Drop {activeTreePayload.title} · ({preview.col},{preview.row})</span>
            </div>
          {/if}

          <!-- Placed Widgets -->
          {#each widgets as w (w.id)}
            {@const val = resolveValue(w)}
            {@const isSel = selectedWidgetId === w.id}
            {@const isDrag = dragOp?.widgetId === w.id}
            {@const isCompact = w.w === 1 || w.h === 1}
            {@const isTiny = w.w === 1 && w.h === 1}
            {@const isWarn = w.warn !== undefined && val.num !== null && val.num >= w.warn}
            {@const accent = w.color || "#38bdf8"}
            {@const hideDefaultHead = w.kind === "banner" || (w.kind === "slider" && isCompact)}
            <div
              class="w-card"
              class:w-sel={isSel}
              class:dragging={isDrag}
              class:compact={isCompact}
              class:tiny={isTiny}
              class:w-warn={isWarn}
              style="grid-column:{w.col} / span {w.w}; grid-row:{w.row} / span {w.h}; --w-acc:{accent}"
              data-widget={w.id}
              data-widget-kind={w.kind}
              role="region"
              aria-label={w.title}
              onpointerdown={(e) => startWidgetDrag(e, w, "move")}
              oncontextmenu={(e) => openContextMenu(e, w.id)}
            >
              {#if !hideDefaultHead}
                <div class="w-head">
                  <span class="w-dot" style="background:{isWarn ? '#e5484d' : accent}"></span>
                  <b class="ell">{w.title}</b>
                  <span class="sp"></span>
                  {#if w.kind === "chart" && !isCompact && (w.min !== undefined || w.max !== undefined || w.warn !== undefined)}
                    <span class="w-meta-pill mono" title="Configured bounds">
                      {w.min ?? "·"}–{w.max ?? "·"}{#if w.warn !== undefined} · !{w.warn}{/if}
                    </span>
                  {/if}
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
                    <button
                      type="button"
                      class="w-btn w-banner-menu"
                      title="Widget menu"
                      onclick={(e) => openContextMenu(e, w.id)}
                    >⋮</button>
                  </div>
                {:else if w.kind === "kpi"}
                  <div class="w-kpi">
                    <span class="kpi-num mono" style="color:{isWarn ? '#ff7b80' : '#f8fafc'}">{val.text}</span>
                    {#if w.unit}<span class="kpi-unit">{w.unit}</span>{/if}
                  </div>
                {:else if w.kind === "bar"}
                  {@const lo = w.min ?? 0}
                  {@const hi = w.max ?? 100}
                  {@const pct = val.num !== null ? Math.max(0, Math.min(100, ((val.num - lo) / Math.max(0.001, hi - lo)) * 100)) : 0}
                  {@const warnPct = w.warn !== undefined && hi > lo ? Math.max(0, Math.min(100, ((w.warn - lo) / (hi - lo)) * 100)) : null}
                  <div class="w-bar">
                    <div class="w-bar-top mono">
                      <b style="color:{isWarn ? '#ff7b80' : '#f8fafc'}">{val.text}{w.unit ? ` ${w.unit}` : ""}</b>
                      {#if !isTiny}<span class="faint">{lo}–{hi}</span>{/if}
                    </div>
                    <div class="w-bar-track">
                      <div class="w-bar-fill" style="width:{pct}%;background:{isWarn ? '#e5484d' : accent}"></div>
                      {#if warnPct !== null}
                        <span class="w-bar-warn-tick" style="left:{warnPct}%" title="Warn at {w.warn}"></span>
                      {/if}
                    </div>
                  </div>
                {:else if w.kind === "led"}
                  {@const on = Boolean(w.localBool ?? (val.num !== null && val.num > 0))}
                  <div class="w-led">
                    <span class="led-orb" class:on style="--orb:{accent}"></span>
                    {#if !isTiny}<b class="led-lbl mono">{on ? "TRUE" : "FALSE"}</b>{/if}
                  </div>
                {:else if w.kind === "toggle"}
                  <button
                    type="button"
                    class="w-toggle"
                    class:on={Boolean(w.localBool)}
                    style="--tog-acc:{accent}"
                    data-no-drag
                    onclick={() => updateWidget(w.id, { localBool: !w.localBool })}
                  >
                    <span class="tog-knob"></span>
                    <b class="mono">{w.localBool ? "ON" : "OFF"}</b>
                  </button>
                {:else if w.kind === "slider"}
                  {@const lo = w.min ?? 0}
                  {@const hi = w.max ?? 100}
                  {@const cur = Math.max(lo, Math.min(hi, w.localNum ?? lo))}
                  {@const pct = hi > lo ? ((cur - lo) / (hi - lo)) * 100 : 0}
                  <div class="w-slider" data-no-drag>
                    <div class="w-sl-top">
                      {#if isCompact}
                        <b class="ell w-sl-title">{w.title}</b>
                      {/if}
                      {#if editingSliderId === w.id}
                        <input
                          class="w-sl-edit mono"
                          type="number"
                          min={lo}
                          max={hi}
                          bind:value={sliderDraft}
                          onblur={() => commitSliderEdit(w)}
                          onkeydown={(e) => {
                            if (e.key === "Enter") commitSliderEdit(w);
                            else if (e.key === "Escape") editingSliderId = null;
                          }}
                        />
                      {:else}
                        <button
                          type="button"
                          class="w-sl-val mono"
                          title="Click to type exact value"
                          onclick={() => {
                            editingSliderId = w.id;
                            sliderDraft = String(cur);
                          }}
                        >{cur}{w.unit ? ` ${w.unit}` : ""}</button>
                      {/if}
                      {#if isCompact}
                        <button
                          type="button"
                          class="w-btn"
                          title="Widget menu"
                          onclick={(e) => openContextMenu(e, w.id)}
                        >⋮</button>
                      {/if}
                    </div>
                    <div class="w-sl-track-wrap">
                      <input
                        class="w-sl-range"
                        type="range"
                        aria-label={w.title}
                        min={lo}
                        max={hi}
                        step={hi - lo <= 10 ? 0.1 : 1}
                        value={cur}
                        style="--sl-pct:{pct}%; --sl-acc:{accent}"
                        oninput={(e) => updateWidget(w.id, { localNum: Number((e.currentTarget as HTMLInputElement).value) })}
                      />
                    </div>
                    {#if !isCompact}
                      <div class="w-sl-bounds mono faint">
                        <span>{lo}{w.unit ?? ""}</span>
                        <span>{hi}{w.unit ?? ""}</span>
                      </div>
                    {/if}
                  </div>
                {:else if w.kind === "gauge"}
                  {@const lo = w.min ?? 0}
                  {@const hi = w.max ?? 100}
                  {@const frac = val.num !== null ? Math.max(0, Math.min(1, (val.num - lo) / Math.max(0.001, hi - lo))) : 0}
                  {@const dash = 141.4}
                  {@const warnFrac = w.warn !== undefined && hi > lo ? Math.max(0, Math.min(1, (w.warn - lo) / (hi - lo))) : null}
                  {@const warnAngle = warnFrac !== null ? Math.PI * (1 - warnFrac) : null}
                  <svg class="w-svg" viewBox="0 0 120 84" preserveAspectRatio="xMidYMid meet">
                    <path d="M 15 66 A 45 45 0 0 1 105 66" fill="none" stroke="#222a36" stroke-width="9" stroke-linecap="round" />
                    <path
                      d="M 15 66 A 45 45 0 0 1 105 66"
                      fill="none"
                      stroke={isWarn ? "#e5484d" : accent}
                      stroke-width="9"
                      stroke-linecap="round"
                      stroke-dasharray={dash}
                      stroke-dashoffset={dash * (1 - frac)}
                    />
                    {#if warnAngle !== null}
                      {@const wx1 = 60 + 38 * Math.cos(warnAngle)}
                      {@const wy1 = 66 - 38 * Math.sin(warnAngle)}
                      {@const wx2 = 60 + 51 * Math.cos(warnAngle)}
                      {@const wy2 = 66 - 51 * Math.sin(warnAngle)}
                      <line x1={wx1} y1={wy1} x2={wx2} y2={wy2} stroke="#f59e0b" stroke-width="2" />
                    {/if}
                    <text x="60" y="55" text-anchor="middle" fill={isWarn ? "#ff7b80" : "#f1f5f9"} font-size="17" font-weight="700" class="mono">{val.text}</text>
                    <text x="60" y="70" text-anchor="middle" fill="#94a3b8" font-size="9" class="mono">{w.unit ?? ""}</text>
                    {#if !isTiny}
                      <text x="15" y="80" text-anchor="middle" fill="#64748b" font-size="8" class="mono">{lo}</text>
                      <text x="105" y="80" text-anchor="middle" fill="#64748b" font-size="8" class="mono">{hi}</text>
                    {/if}
                  </svg>
                {:else if w.kind === "compass"}
                  {@const deg = val.num ?? 0}
                  <svg class="w-svg" viewBox="0 0 110 110" preserveAspectRatio="xMidYMid meet">
                    <circle cx="55" cy="55" r="46" fill="#0d1117" stroke="#293241" stroke-width="2" />
                    <text x="55" y="20" text-anchor="middle" fill="#94a3b8" font-size="9" font-weight="700">0°</text>
                    <text x="91" y="58" text-anchor="middle" fill="#94a3b8" font-size="8">90°</text>
                    <text x="55" y="96" text-anchor="middle" fill="#94a3b8" font-size="8">180°</text>
                    <text x="19" y="58" text-anchor="middle" fill="#94a3b8" font-size="8">-90°</text>
                    <g transform="rotate({deg} 55 55)">
                      <polygon points="55,16 61,55 55,49 49,55" fill={accent} />
                      <polygon points="55,92 59,55 55,61 51,55" fill="#475569" />
                    </g>
                    <circle cx="55" cy="55" r="4" fill="#f8fafc" />
                    <text x="55" y="74" text-anchor="middle" fill="#f8fafc" font-size="10.5" font-weight="700" class="mono">{deg.toFixed(1)}°</text>
                  </svg>
                {:else if w.kind === "chart"}
                  {#if isCompact}
                    {@const sp = sparkPolyline(val.history, w.min, w.max, 120, 44)}
                    {@const wy = sparkWarnY(w.warn, val.history, w.min, w.max, 44)}
                    <div class="w-spark-compact">
                      <svg class="w-spark-svg" viewBox="0 0 120 44" preserveAspectRatio="none">
                        {#if wy !== null}
                          <line x1="0" y1={wy} x2="120" y2={wy} stroke="#f59e0b" stroke-dasharray="3 2" stroke-width="1" />
                        {/if}
                        <polygon points={sp.area} fill={accent} fill-opacity="0.2" />
                        <polyline points={sp.line} fill="none" stroke={isWarn ? "#e5484d" : accent} stroke-width="2" vector-effect="non-scaling-stroke" />
                      </svg>
                      <span class="w-spark-val mono" style="color:{isWarn ? '#ff7b80' : '#f8fafc'}">{val.text}{w.unit ? ` ${w.unit}` : ""}</span>
                    </div>
                  {:else}
                    {@const chartH = Math.max(76, Math.round(gridCellH * w.h - 70))}
                    <div class="w-chart-wrap">
                      <UnifiedChart
                        boardId={w.boardId}
                        title=""
                        unit={w.unit ?? ""}
                        warnHigh={w.warn ?? null}
                        series={[{ label: w.title, scalarKey: w.sourceKey, seed: val.history.length > 1 ? val.history : [0, val.num ?? 0], color: accent }]}
                        height={chartH}
                      />
                    </div>
                  {/if}
                {:else if w.kind === "field"}
                  <svg class="w-field-svg" viewBox="0 0 330 165" preserveAspectRatio="xMidYMid meet">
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
                  <div class="w-imu-wrap">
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
                {:else if w.kind === "group"}
                  {@const items = w.items ?? []}
                  <div class="w-group-grid" data-no-drag>
                    {#each items as item (item.id)}
                      <div class="w-group-cell" style="--ci-acc:{item.color || accent}">
                        <div class="w-group-lbl">
                          <span class="w-dot" style="background:{item.color || accent}"></span>
                          <span class="ell">{item.label}</span>
                        </div>
                        {@render subItemMetric(item, w.boardId, false)}
                      </div>
                    {:else}
                      <div class="faint mono" style="font-size:10.5px">Add items in Properties</div>
                    {/each}
                  </div>
                {:else if w.kind === "accordion"}
                  {@const items = w.items ?? []}
                  <div class="w-acc-list" data-no-drag>
                    {#each items as item, idx (item.id)}
                      {@const open = isAccordionItemOpen(w.id, item.id, idx)}
                      {@const previewR = resolveSource(item.boardId || w.boardId, item.sourceKey, item.kind ?? "kpi", item.localNum, item.localBool)}
                      <div class="w-acc-sec" class:open>
                        <button
                          type="button"
                          class="w-acc-hdr"
                          aria-expanded={open}
                          onclick={() => toggleAccordionItem(w.id, item.id, idx)}
                        >
                          <span class="w-acc-chev">{open ? "▾" : "▸"}</span>
                          <span class="w-dot" style="background:{item.color || accent}"></span>
                          <b class="ell">{item.label}</b>
                          <span class="sp"></span>
                          {#if !open}
                            <span class="mono faint">{previewR.text}{item.unit ? ` ${item.unit}` : ""}</span>
                          {/if}
                        </button>
                        {#if open}
                          <div class="w-acc-body">
                            {@render subItemMetric(item, w.boardId, false)}
                            <span class="mono faint w-acc-src ell">{item.sourceKey}</span>
                          </div>
                        {/if}
                      </div>
                    {:else}
                      <div class="faint mono" style="font-size:10.5px">Add sections in Properties</div>
                    {/each}
                  </div>
                {:else if w.kind === "tabs"}
                  {@const items = w.items ?? []}
                  {@const activeIdx = Math.min(Math.max(0, containerIdx[w.id] ?? 0), Math.max(0, items.length - 1))}
                  {@const activeItem = items[activeIdx]}
                  <div class="w-tabs-wrap" data-no-drag>
                    <div class="w-tabs-bar" role="tablist">
                      {#each items as item, idx (item.id)}
                        <button
                          type="button"
                          role="tab"
                          aria-selected={idx === activeIdx}
                          class="w-tab-btn"
                          class:on={idx === activeIdx}
                          onclick={() => (containerIdx[w.id] = idx)}
                        >
                          <span class="w-dot" style="background:{item.color || accent}"></span>
                          <span class="ell">{item.label}</span>
                        </button>
                      {/each}
                    </div>
                    <div class="w-tabs-panel">
                      {#if activeItem}
                        {@render subItemMetric(activeItem, w.boardId, true)}
                        <span class="mono faint w-sub-topic ell">{activeItem.sourceKey}</span>
                      {:else}
                        <div class="faint mono" style="font-size:10.5px">Add tabs in Properties</div>
                      {/if}
                    </div>
                  </div>
                {:else if w.kind === "carousel"}
                  {@const items = w.items ?? []}
                  {@const activeIdx = Math.min(Math.max(0, containerIdx[w.id] ?? 0), Math.max(0, items.length - 1))}
                  {@const activeItem = items[activeIdx]}
                  {@const paused = Boolean(carouselPaused[w.id])}
                  <div class="w-car-wrap" data-no-drag>
                    <div class="w-car-stage">
                      <button
                        type="button"
                        class="w-car-nav"
                        aria-label="Previous slide"
                        disabled={items.length <= 1}
                        onclick={() => (containerIdx[w.id] = (activeIdx - 1 + items.length) % Math.max(1, items.length))}
                      >‹</button>
                      <div class="w-car-slide">
                        {#if activeItem}
                          <div class="w-car-lbl">
                            <span class="w-dot" style="background:{activeItem.color || accent}"></span>
                            <b class="ell">{activeItem.label}</b>
                          </div>
                          {@render subItemMetric(activeItem, w.boardId, true)}
                          <span class="mono faint w-sub-topic ell">{activeItem.sourceKey}</span>
                        {:else}
                          <div class="faint mono" style="font-size:10.5px">Add slides in Properties</div>
                        {/if}
                      </div>
                      <button
                        type="button"
                        class="w-car-nav"
                        aria-label="Next slide"
                        disabled={items.length <= 1}
                        onclick={() => (containerIdx[w.id] = (activeIdx + 1) % Math.max(1, items.length))}
                      >›</button>
                    </div>
                    {#if items.length > 1}
                      <div class="w-car-foot">
                        <div class="w-car-dots">
                          {#each items as item, idx (item.id)}
                            <button
                              type="button"
                              class="w-car-dot"
                              class:on={idx === activeIdx}
                              aria-label="Slide {idx + 1}: {item.label}"
                              onclick={() => (containerIdx[w.id] = idx)}
                            ></button>
                          {/each}
                        </div>
                        {#if (w.carouselIntervalSec ?? 0) > 0}
                          <button
                            type="button"
                            class="w-car-play"
                            title={paused ? "Resume auto-cycle" : "Pause auto-cycle"}
                            aria-label={paused ? "Resume auto-cycle" : "Pause auto-cycle"}
                            onclick={() => (carouselPaused[w.id] = !paused)}
                          >
                            <Icon name={paused ? "play" : "pause"} />
                          </button>
                        {/if}
                      </div>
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
        <aside class="el-insp" data-elastic-inspector>
          <div class="insp-h">
            <b>Properties</b>
            <span class="sp"></span>
            <button type="button" class="btn sm quiet" aria-label="Close inspector" onclick={() => (selectedWidgetId = null)}>×</button>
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
              <span>Board</span>
              <select
                class="sel"
                value={selectedWidget.boardId}
                onchange={(e) => updateWidget(selectedWidget.id, { boardId: (e.currentTarget as HTMLSelectElement).value })}
              >
                <option value="">Local / Unbound</option>
                {#each orionBoards as b (b.id)}
                  <option value={b.id}>{b.name}</option>
                {/each}
                {#if selectedWidget.boardId && !orionBoards.some((b) => b.id === selectedWidget.boardId)}
                  <option value={selectedWidget.boardId}>{selectedWidget.boardId}</option>
                {/if}
              </select>
            </label>

            {#if !isContainerKind(selectedWidget.kind)}
              <label class="p-fld">
                <span>Topic Source</span>
                <input
                  class="inp mono"
                  list="atlas-topic-suggestions"
                  value={selectedWidget.sourceKey}
                  placeholder="e.g. thermal:temp"
                  oninput={(e) => {
                    const val = (e.currentTarget as HTMLInputElement).value;
                    const match = inspectorTopicOptions.find((o) => o.sourceKey === val);
                    if (match) {
                      updateWidget(selectedWidget.id, {
                        sourceKey: val,
                        unit: match.unit ?? selectedWidget.unit,
                        min: match.min ?? selectedWidget.min,
                        max: match.max ?? selectedWidget.max,
                        warn: match.warn ?? selectedWidget.warn,
                      });
                    } else {
                      updateWidget(selectedWidget.id, { sourceKey: val });
                    }
                  }}
                />
                <datalist id="atlas-topic-suggestions">
                  {#each inspectorTopicOptions as opt (opt.sourceKey)}
                    <option value={opt.sourceKey}>{opt.label}</option>
                  {/each}
                </datalist>
              </label>

              <div class="p-grid2">
                <label class="p-fld">
                  <span>Unit</span>
                  <input
                    class="inp mono"
                    value={selectedWidget.unit ?? ""}
                    placeholder="°C, V, W…"
                    oninput={(e) => updateWidget(selectedWidget.id, { unit: (e.currentTarget as HTMLInputElement).value })}
                  />
                </label>
                <label class="p-fld">
                  <span>Custom Color</span>
                  <input
                    class="inp-color"
                    type="color"
                    value={selectedWidget.color ?? "#38bdf8"}
                    oninput={(e) => updateWidget(selectedWidget.id, { color: (e.currentTarget as HTMLInputElement).value })}
                  />
                </label>
              </div>
            {/if}

            <!-- Accent Color Swatches -->
            <div class="p-fld">
              <span>Color Swatch</span>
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

            <!-- Live Editable Min / Max / Warn Bounds -->
            {#if !isContainerKind(selectedWidget.kind) && selectedWidget.kind !== "banner" && selectedWidget.kind !== "camera" && selectedWidget.kind !== "imu"}
              <div class="p-fld">
                <span>Bounds (Min / Max / Warn)</span>
                <div class="p-grid3">
                  <input
                    class="inp mono"
                    type="number"
                    step="any"
                    placeholder="Min"
                    aria-label="Minimum bound"
                    value={selectedWidget.min ?? ""}
                    oninput={(e) => updateWidget(selectedWidget.id, { min: parseOptionalNum((e.currentTarget as HTMLInputElement).value) })}
                  />
                  <input
                    class="inp mono"
                    type="number"
                    step="any"
                    placeholder="Max"
                    aria-label="Maximum bound"
                    value={selectedWidget.max ?? ""}
                    oninput={(e) => updateWidget(selectedWidget.id, { max: parseOptionalNum((e.currentTarget as HTMLInputElement).value) })}
                  />
                  <input
                    class="inp mono"
                    type="number"
                    step="any"
                    placeholder="Warn"
                    aria-label="Warning threshold"
                    value={selectedWidget.warn ?? ""}
                    oninput={(e) => updateWidget(selectedWidget.id, { warn: parseOptionalNum((e.currentTarget as HTMLInputElement).value) })}
                  />
                </div>
              </div>
            {/if}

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

            {#if selectedWidget.kind === "camera" && selectedBoardCameras.length > 0}
              <label class="p-fld">
                <span>Camera Feed</span>
                <select
                  class="sel"
                  value={selectedWidget.cameraId ?? selectedBoardCameras[0]?.id ?? ""}
                  onchange={(e) => updateWidget(selectedWidget.id, { cameraId: (e.currentTarget as HTMLSelectElement).value })}
                >
                  {#each selectedBoardCameras as cam (cam.id)}
                    <option value={cam.id}>{cam.name}</option>
                  {/each}
                </select>
              </label>
            {/if}

            {#if selectedWidget.kind === "carousel"}
              <label class="p-fld">
                <span>Auto-Cycle (seconds, 0 = manual)</span>
                <input
                  class="inp mono"
                  type="number"
                  min="0"
                  max="60"
                  step="1"
                  value={selectedWidget.carouselIntervalSec ?? 4}
                  oninput={(e) =>
                    updateWidget(selectedWidget.id, {
                      carouselIntervalSec: Math.max(0, Number((e.currentTarget as HTMLInputElement).value) || 0),
                    })}
                />
              </label>
            {/if}

            <!-- Container Sub-Items Editor -->
            {#if isContainerKind(selectedWidget.kind)}
              <div class="p-sec-box">
                <div class="p-sec-hdr">
                  <span>Container Items ({selectedWidget.items?.length ?? 0})</span>
                  <button
                    type="button"
                    class="btn sm quiet"
                    data-add-subitem
                    onclick={() => addContainerItem(selectedWidget)}
                  ><Icon name="plus" />Item</button>
                </div>

                <select
                  class="sel"
                  aria-label="Bind Orion topic into container"
                  value=""
                  onchange={(e) => {
                    const sk = (e.currentTarget as HTMLSelectElement).value;
                    if (!sk) return;
                    const opt = inspectorTopicOptions.find((o) => o.sourceKey === sk);
                    addContainerItem(selectedWidget, {
                      label: opt?.label.split(" (")[0] ?? sk,
                      sourceKey: sk,
                      unit: opt?.unit,
                      min: opt?.min,
                      max: opt?.max,
                      warn: opt?.warn,
                      kind: "kpi",
                    });
                    (e.currentTarget as HTMLSelectElement).value = "";
                  }}
                >
                  <option value="">+ Bind Orion Topic…</option>
                  {#each inspectorTopicOptions as opt (opt.sourceKey)}
                    <option value={opt.sourceKey}>{opt.label}</option>
                  {/each}
                </select>

                <div class="ci-edit-list">
                  {#each selectedWidget.items ?? [] as item, idx (item.id)}
                    <div class="ci-edit-card">
                      <div class="ci-edit-row">
                        <input
                          class="inp"
                          placeholder="Label"
                          value={item.label}
                          oninput={(e) => updateContainerItem(selectedWidget, item.id, { label: (e.currentTarget as HTMLInputElement).value })}
                        />
                        <button
                          type="button"
                          class="w-btn"
                          title="Move up"
                          disabled={idx === 0}
                          onclick={() => moveContainerItem(selectedWidget, idx, -1)}
                        >↑</button>
                        <button
                          type="button"
                          class="w-btn"
                          title="Move down"
                          disabled={idx === (selectedWidget.items?.length ?? 1) - 1}
                          onclick={() => moveContainerItem(selectedWidget, idx, 1)}
                        >↓</button>
                        <button
                          type="button"
                          class="w-btn err-btn"
                          title="Remove item"
                          onclick={() => removeContainerItem(selectedWidget, item.id)}
                        >×</button>
                      </div>
                      <div class="ci-edit-row2">
                        <input
                          class="inp mono"
                          list="atlas-topic-suggestions"
                          placeholder="topic:key"
                          value={item.sourceKey}
                          oninput={(e) => updateContainerItem(selectedWidget, item.id, { sourceKey: (e.currentTarget as HTMLInputElement).value })}
                        />
                        <input
                          class="inp mono ci-unit-inp"
                          placeholder="unit"
                          value={item.unit ?? ""}
                          oninput={(e) => updateContainerItem(selectedWidget, item.id, { unit: (e.currentTarget as HTMLInputElement).value })}
                        />
                        <select
                          class="sel ci-kind-sel"
                          aria-label="Sub-item display style"
                          value={item.kind ?? "kpi"}
                          onchange={(e) =>
                            updateContainerItem(selectedWidget, item.id, {
                              kind: (e.currentTarget as HTMLSelectElement).value as ContainerItemKind,
                            })}
                        >
                          <option value="kpi">Num</option>
                          <option value="bar">Bar</option>
                          <option value="spark">Spark</option>
                          <option value="led">LED</option>
                        </select>
                      </div>
                    </div>
                  {/each}
                </div>
              </div>
            {/if}

            <!-- Visual Widget-Type Picker Grid -->
            <div class="p-fld">
              <span>Widget Type</span>
              <div class="type-picker-grid" data-type-picker>
                {#each WIDGET_META as m (m.kind)}
                  <button
                    type="button"
                    class="type-card"
                    class:on={selectedWidget.kind === m.kind}
                    title={m.label}
                    onclick={() => updateWidget(selectedWidget.id, { kind: m.kind })}
                  >
                    {@render thumbSvg(m.kind)}
                    <span class="ell">{m.short}</span>
                  </button>
                {/each}
              </div>
            </div>

            <!-- Grid Span Controls -->
            <div class="p-grid2">
              <label class="p-fld">
                <span>Col Span</span>
                <input
                  class="inp mono"
                  type="number"
                  min="1"
                  max={activePage.cols}
                  value={selectedWidget.w}
                  onchange={(e) =>
                    updateWidget(selectedWidget.id, {
                      w: Math.max(1, Math.min(activePage.cols - selectedWidget.col + 1, Number((e.currentTarget as HTMLInputElement).value) || 1)),
                    })}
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
                  onchange={(e) =>
                    updateWidget(selectedWidget.id, {
                      h: Math.max(1, Math.min(activePage.rows - selectedWidget.row + 1, Number((e.currentTarget as HTMLInputElement).value) || 1)),
                    })}
                />
              </label>
            </div>

            <div class="insp-actions">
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

    <!-- Floating Pointer-Drag Ghost Pill (fallback when native HTML5 DnD doesn't initiate) -->
    {#if pointerDrag?.active}
      <div class="ptr-ghost" style="left:{pointerDrag.x + 12}px; top:{pointerDrag.y + 12}px">
        <span class="dot" style="background:var(--accent)"></span>
        <b>{pointerDrag.item.title}</b>
        {#if treeDropCell}
          <span class="mono faint">({treeDropCell.col},{treeDropCell.row})</span>
        {/if}
      </div>
    {/if}

    <!-- Status Toast -->
    {#if toast}
      <div class="el-toast {toast.kind}" role="status" aria-live="polite">
        <Icon name={toast.kind === "err" ? "x" : "check"} />
        <span>{toast.msg}</span>
      </div>
    {/if}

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
                <span class="ell">{m.short}</span>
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
          ><Icon name="sliders" />Properties</button>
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
    min-width: 0;
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg);
  }
  .el-shell {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    position: relative;
    overflow: hidden;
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
    min-width: 0;
  }
  .el-tools {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    min-width: 0;
  }
  .sr-only-inp {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }
  .page-tabs {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
    min-width: 0;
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
  .arm-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    font-size: 11.5px;
    background: var(--accent-tint);
    border-bottom: 1px solid var(--accent);
    color: var(--fg);
    flex-shrink: 0;
  }
  .el-body {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: grid;
    grid-template-columns: 224px minmax(0, 1fr);
    overflow: hidden;
  }
  .el-body.no-tree {
    grid-template-columns: minmax(0, 1fr);
  }
  .el-body.has-insp {
    grid-template-columns: 224px minmax(0, 1fr) 268px;
  }
  .el-body.no-tree.has-insp {
    grid-template-columns: minmax(0, 1fr) 268px;
  }
  @media (max-width: 1120px) {
    .el-body {
      grid-template-columns: 190px minmax(0, 1fr);
    }
    .el-body.has-insp {
      grid-template-columns: 190px minmax(0, 1fr) 236px;
    }
    .el-body.no-tree.has-insp {
      grid-template-columns: minmax(0, 1fr) 236px;
    }
  }
  .el-tree {
    border-right: 1px solid var(--hairline);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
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
  .tree-empty {
    padding: 8px 6px;
    font-size: 11px;
    line-height: 1.4;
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
    min-width: 0;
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
    gap: 5px;
    padding: 4px 6px;
    border-radius: 5px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--fg-muted);
    font-size: 11px;
    cursor: grab;
    user-select: none;
    min-width: 0;
  }
  .tree-item:hover,
  .tree-item.on {
    border-color: var(--accent);
    background: var(--glass);
    color: var(--fg);
  }
  .tree-item.on {
    background: var(--accent-tint);
  }
  .tree-item-r {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
  }
  .tree-arm-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: none;
    border-radius: 4px;
    background: transparent;
    color: var(--fg-faint);
    cursor: pointer;
    opacity: 0.65;
  }
  .tree-item:hover .tree-arm-btn,
  .tree-item.on .tree-arm-btn,
  .tree-arm-btn:focus-visible {
    opacity: 1;
    color: var(--accent);
  }
  .el-stage-wrap {
    flex: 1;
    min-height: 0;
    min-width: 0;
    padding: 10px;
    background: #080b10;
    overflow: auto;
    display: flex;
  }
  .el-grid {
    position: relative;
    flex: 1;
    width: 100%;
    min-width: 0;
    min-height: 440px;
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    grid-template-rows: repeat(var(--rows), minmax(52px, 1fr));
    gap: 6px;
  }
  .el-grid.armed {
    cursor: crosshair;
  }
  .arm-drop-overlay {
    position: absolute;
    inset: 0;
    z-index: 4;
    border: none;
    padding: 0;
    margin: 0;
    background: transparent;
    cursor: crosshair;
  }
  /* Visible Snap Grid Cell Matrix */
  .snap-cells {
    position: absolute;
    inset: 0;
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    grid-template-rows: repeat(var(--rows), minmax(52px, 1fr));
    gap: 6px;
    pointer-events: none;
    z-index: 0;
  }
  .snap-cell {
    border-radius: 5px;
    border: 1px dashed rgba(148, 163, 184, 0.16);
    background: rgba(255, 255, 255, 0.015);
    transition: background 0.1s ease, border-color 0.1s ease;
  }
  .snap-cell.drop-hot {
    border: 2px solid var(--accent);
    background: rgba(229, 72, 77, 0.24);
  }
  .ghost-cell {
    border-radius: 7px;
    border: 2px dashed var(--accent);
    background: rgba(229, 72, 77, 0.16);
    pointer-events: none;
    z-index: 5;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .ghost-cell.tree-drop {
    background: rgba(229, 72, 77, 0.22);
    box-shadow: inset 0 0 0 1px rgba(229, 72, 77, 0.55);
  }
  .drop-badge {
    padding: 3px 7px;
    border-radius: 99px;
    background: rgba(15, 18, 23, 0.88);
    border: 1px solid var(--accent);
    color: #fff;
    font-size: 10px;
    max-width: 92%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
    min-width: 0;
    min-height: 0;
  }
  .w-card:active {
    cursor: grabbing;
  }
  .w-card.w-warn {
    border-color: rgba(229, 72, 77, 0.72);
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
    gap: 5px;
    padding: 5px 8px;
    border-bottom: 1px solid #1f2733;
    background: #181f2a;
    font-size: 11px;
    color: #e2e8f0;
    flex-shrink: 0;
    min-width: 0;
  }
  .w-card.compact .w-head {
    padding: 2px 5px;
    font-size: 9.5px;
    gap: 4px;
  }
  .w-card.tiny .w-head {
    padding: 1px 4px;
    font-size: 9px;
  }
  .w-meta-pill {
    font-size: 9.5px;
    color: #94a3b8;
    background: rgba(15, 23, 42, 0.7);
    border: 1px solid #283240;
    border-radius: 4px;
    padding: 1px 4px;
    flex-shrink: 0;
  }
  .w-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
  }
  .w-card.tiny .w-dot {
    width: 5px;
    height: 5px;
  }
  .w-btn {
    border: none;
    background: transparent;
    color: var(--fg-faint);
    cursor: pointer;
    padding: 0 3px;
    font-size: 13px;
    line-height: 1;
    flex-shrink: 0;
  }
  .w-btn:hover {
    color: var(--fg);
  }
  .w-btn.err-btn:hover {
    color: var(--err-fg);
  }
  .w-btn:disabled {
    opacity: 0.3;
    cursor: default;
  }
  .w-body {
    flex: 1;
    min-height: 0;
    min-width: 0;
    padding: 6px 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    container-type: size;
    container-name: wbody;
  }
  .w-card.compact .w-body {
    padding: 3px 5px;
  }
  .w-card.tiny .w-body {
    padding: 2px 3px;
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
    font-size: clamp(10px, min(32cqh, 5.5cqw), 28px);
    letter-spacing: 0.04em;
    padding: 0 10px;
    position: relative;
  }
  .w-banner-menu {
    position: absolute;
    right: 4px;
    top: 50%;
    transform: translateY(-50%);
    color: inherit;
    opacity: 0.7;
  }
  .w-kpi {
    display: flex;
    align-items: baseline;
    justify-content: center;
    gap: clamp(3px, 2cqw, 10px);
    width: 100%;
    min-width: 0;
  }
  .kpi-num {
    font-size: clamp(14px, min(42cqh, 24cqw), 86px);
    font-weight: 700;
    line-height: 1;
    color: #f8fafc;
  }
  .kpi-unit {
    font-size: clamp(9px, min(16cqh, 10cqw), 26px);
    color: #94a3b8;
  }
  .w-bar {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: clamp(3px, 6cqh, 12px);
    min-width: 0;
  }
  .w-bar-top {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 4px;
    font-size: clamp(10px, min(20cqh, 11cqw), 30px);
  }
  .w-bar-track {
    position: relative;
    height: clamp(7px, 20cqh, 38px);
    border-radius: 99px;
    background: #1e293b;
    overflow: hidden;
  }
  .w-bar-fill {
    height: 100%;
    border-radius: 99px;
    transition: width 0.15s ease;
  }
  .w-bar-warn-tick {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    background: #f59e0b;
    pointer-events: none;
  }
  .w-led {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: clamp(3px, 6cqh, 14px);
    width: 100%;
    height: 100%;
  }
  .led-orb {
    width: clamp(14px, min(50cqh, 40cqw), 150px);
    height: clamp(14px, min(50cqh, 40cqw), 150px);
    border-radius: 50%;
    background: #1e293b;
    border: 2px solid #334155;
    flex-shrink: 0;
  }
  .led-orb.on {
    background: var(--orb);
    border-color: #ffffff88;
    box-shadow: 0 0 18px var(--orb);
  }
  .led-lbl {
    font-size: clamp(9px, min(16cqh, 10cqw), 24px);
    color: #e2e8f0;
    letter-spacing: 0.05em;
  }
  .w-toggle {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: clamp(4px, 4cqw, 12px);
    padding: clamp(3px, 8cqh, 14px) clamp(7px, 8cqw, 24px);
    border-radius: 99px;
    border: 1px solid #334155;
    background: #1e293b;
    color: #cbd5e1;
    font-size: clamp(9.5px, min(20cqh, 12cqw), 26px);
    cursor: pointer;
    max-width: 100%;
  }
  .w-toggle.on {
    border-color: var(--tog-acc, #10b981);
    background: color-mix(in srgb, var(--tog-acc, #10b981) 24%, transparent);
    color: #f8fafc;
  }
  .tog-knob {
    width: clamp(10px, min(24cqh, 14cqw), 28px);
    height: clamp(10px, min(24cqh, 14cqw), 28px);
    border-radius: 50%;
    background: currentColor;
    flex-shrink: 0;
  }
  /* Responsive zero-duplicate-header Slider Widget */
  .w-slider {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: clamp(2px, 6cqh, 10px);
    min-width: 0;
  }
  .w-sl-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
    min-width: 0;
  }
  .w-sl-title {
    font-size: clamp(9.5px, min(22cqh, 11cqw), 14px);
    color: #e2e8f0;
  }
  .w-sl-val {
    border: 1px solid #283240;
    background: #0d1117;
    color: #f8fafc;
    border-radius: 4px;
    padding: 1px 6px;
    font-size: clamp(10px, min(24cqh, 12cqw), 24px);
    font-weight: 700;
    cursor: text;
    flex-shrink: 0;
  }
  .w-sl-val:hover {
    border-color: var(--accent);
  }
  .w-sl-edit {
    width: 68px;
    padding: 1px 5px;
    border-radius: 4px;
    border: 1px solid var(--accent);
    background: #0d1117;
    color: #f8fafc;
    font-size: 11px;
  }
  .w-sl-track-wrap {
    width: 100%;
    display: flex;
    align-items: center;
  }
  .w-sl-range {
    -webkit-appearance: none;
    appearance: none;
    width: 100%;
    height: clamp(6px, 14cqh, 14px);
    border-radius: 99px;
    background: linear-gradient(
      to right,
      var(--sl-acc, #a855f7) 0%,
      var(--sl-acc, #a855f7) var(--sl-pct, 50%),
      #1e293b var(--sl-pct, 50%),
      #1e293b 100%
    );
    outline: none;
    cursor: pointer;
  }
  .w-sl-range::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: clamp(12px, 24cqh, 22px);
    height: clamp(12px, 24cqh, 22px);
    border-radius: 50%;
    background: #f8fafc;
    border: 2px solid var(--sl-acc, #a855f7);
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.5);
  }
  .w-sl-bounds {
    display: flex;
    justify-content: space-between;
    font-size: clamp(9px, 10cqh, 13px);
  }
  /* Unbounded SVGs scale cleanly from 1×1 to full-grid! */
  .w-svg {
    width: 100%;
    height: 100%;
    display: block;
  }
  .w-field-svg {
    width: 100%;
    height: 100%;
    display: block;
  }
  .w-spark-compact {
    position: relative;
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .w-spark-svg {
    width: 100%;
    height: 100%;
    display: block;
  }
  .w-spark-val {
    position: absolute;
    right: 3px;
    top: 1px;
    font-size: clamp(9px, min(28cqh, 16cqw), 15px);
    font-weight: 700;
    background: rgba(13, 17, 23, 0.72);
    padding: 0 3px;
    border-radius: 3px;
  }
  .w-chart-wrap {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }
  .w-chart-wrap :global(.uchart) {
    height: 100%;
    flex: 1;
    border: none;
    background: transparent;
  }
  .w-imu-wrap {
    width: 100%;
    height: 100%;
    min-height: 0;
    min-width: 0;
  }
  .w-imu-wrap :global(.imu-stage) {
    min-height: 48px;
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

  /* Layout Container Widgets: Group, Accordion, Tabs, Carousel */
  .ci-metric {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .ci-val-row {
    display: flex;
    align-items: baseline;
    gap: 4px;
    font-size: clamp(12px, min(18cqh, 11cqw), 24px);
  }
  .ci-metric.large .ci-val-row {
    justify-content: center;
    font-size: clamp(18px, min(30cqh, 18cqw), 54px);
  }
  .ci-bar-track {
    width: 100%;
    height: clamp(5px, 8cqh, 14px);
    border-radius: 99px;
    background: #1e293b;
    overflow: hidden;
  }
  .ci-bar-fill {
    height: 100%;
    border-radius: 99px;
    transition: width 0.15s ease;
  }
  .ci-led-row {
    flex-direction: row;
    align-items: center;
    justify-content: center;
    gap: 6px;
  }
  .ci-led-dot {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: #1e293b;
    border: 1.5px solid #334155;
    flex-shrink: 0;
  }
  .ci-metric.large .ci-led-dot {
    width: clamp(18px, 24cqh, 48px);
    height: clamp(18px, 24cqh, 48px);
  }
  .ci-led-dot.on {
    background: var(--orb);
    box-shadow: 0 0 10px var(--orb);
  }
  .ci-spark {
    width: 100%;
    height: clamp(20px, 26cqh, 64px);
    display: block;
  }
  .w-sub-topic {
    font-size: 9.5px;
    max-width: 100%;
  }

  .w-group-grid {
    width: 100%;
    height: 100%;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(84px, 1fr));
    gap: 5px;
    overflow-y: auto;
    align-content: start;
  }
  .w-group-cell {
    background: #0d1117;
    border: 1px solid #222a36;
    border-top: 2px solid var(--ci-acc, #38bdf8);
    border-radius: 5px;
    padding: 5px 6px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .w-group-lbl {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 10px;
    color: #94a3b8;
    min-width: 0;
  }

  .w-acc-list {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 4px;
    overflow-y: auto;
    min-width: 0;
  }
  .w-acc-sec {
    border: 1px solid #222a36;
    border-radius: 5px;
    background: #0d1117;
    overflow: hidden;
    flex-shrink: 0;
  }
  .w-acc-sec.open {
    border-color: #334155;
  }
  .w-acc-hdr {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 5px 7px;
    border: none;
    background: #161d27;
    color: #e2e8f0;
    font-size: 10.5px;
    cursor: pointer;
    text-align: left;
  }
  .w-acc-chev {
    color: #94a3b8;
    width: 10px;
    flex-shrink: 0;
  }
  .w-acc-body {
    padding: 6px 8px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .w-acc-src {
    font-size: 9px;
  }

  .w-tabs-wrap {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-height: 0;
    min-width: 0;
  }
  .w-tabs-bar {
    display: flex;
    gap: 3px;
    overflow-x: auto;
    flex-shrink: 0;
    padding-bottom: 2px;
    border-bottom: 1px solid #1f2733;
  }
  .w-tab-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 7px;
    border-radius: 4px;
    border: 1px solid transparent;
    background: #0d1117;
    color: #94a3b8;
    font-size: 10px;
    cursor: pointer;
    max-width: 120px;
    flex-shrink: 0;
  }
  .w-tab-btn.on {
    border-color: var(--accent);
    background: var(--accent-tint);
    color: #f8fafc;
    font-weight: 600;
  }
  .w-tabs-panel {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    padding: 4px;
  }

  .w-car-wrap {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 4px;
    min-height: 0;
    min-width: 0;
  }
  .w-car-stage {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .w-car-nav {
    width: 22px;
    height: 28px;
    border-radius: 5px;
    border: 1px solid #283240;
    background: #181f2a;
    color: #e2e8f0;
    font-size: 15px;
    line-height: 1;
    cursor: pointer;
    flex-shrink: 0;
  }
  .w-car-nav:hover:not(:disabled) {
    border-color: var(--accent);
  }
  .w-car-nav:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .w-car-slide {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    text-align: center;
  }
  .w-car-lbl {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    color: #cbd5e1;
    max-width: 100%;
  }
  .w-car-foot {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .w-car-dots {
    display: inline-flex;
    gap: 5px;
    align-items: center;
  }
  .w-car-dot {
    width: 7px;
    height: 7px;
    padding: 0;
    border-radius: 50%;
    border: none;
    background: #334155;
    cursor: pointer;
  }
  .w-car-dot.on {
    background: var(--accent);
    transform: scale(1.2);
  }
  .w-car-play {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: 1px solid #283240;
    border-radius: 4px;
    background: #181f2a;
    color: #cbd5e1;
    cursor: pointer;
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
    z-index: 4;
  }
  .w-resize:hover {
    opacity: 1;
    border-color: var(--accent);
  }

  /* Upgraded Right Properties Inspector */
  .el-insp {
    border-left: 1px solid var(--hairline);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }
  .insp-h {
    display: flex;
    align-items: center;
    padding: 7px 10px;
    border-bottom: 1px solid var(--hairline);
    font-size: 12px;
    flex-shrink: 0;
  }
  .insp-b {
    padding: 9px 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow-y: auto;
    min-height: 0;
  }
  .p-fld {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 11px;
    color: var(--fg-muted);
    min-width: 0;
  }
  .p-grid2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }
  .p-grid3 {
    display: grid;
    grid-template-columns: 1fr 1fr 1fr;
    gap: 5px;
  }
  .inp-color {
    width: 100%;
    height: 24px;
    padding: 1px 2px;
    border-radius: 5px;
    border: 1px solid var(--glass-border);
    background: var(--glass);
    cursor: pointer;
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
  .type-picker-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
  }
  .type-card {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 4px 5px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg-muted);
    font-size: 10.5px;
    cursor: pointer;
    text-align: left;
    min-width: 0;
  }
  .type-card:hover {
    border-color: var(--glass-border-strong);
    color: var(--fg);
  }
  .type-card.on {
    border-color: var(--accent);
    background: var(--accent-tint);
    color: var(--fg);
    font-weight: 600;
  }
  .p-sec-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 7px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--glass);
  }
  .p-sec-hdr {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11px;
    font-weight: 600;
    color: var(--fg);
  }
  .ci-edit-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 200px;
    overflow-y: auto;
  }
  .ci-edit-card {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 5px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--inset);
  }
  .ci-edit-row {
    display: flex;
    align-items: center;
    gap: 3px;
  }
  .ci-edit-row2 {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 44px 62px;
    gap: 3px;
  }
  .ci-unit-inp {
    padding: 0 4px;
  }
  .ci-kind-sel {
    padding: 0 3px;
    font-size: 10.5px;
  }
  .insp-actions {
    display: flex;
    gap: 6px;
    margin-top: 4px;
  }

  /* Floating pointer drag ghost */
  .ptr-ghost {
    position: fixed;
    z-index: 120;
    pointer-events: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border-radius: 99px;
    border: 1px solid var(--accent);
    background: rgba(15, 18, 23, 0.94);
    color: #f8fafc;
    font-size: 11.5px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.55);
  }

  /* Toast notification */
  .el-toast {
    position: absolute;
    right: 14px;
    bottom: 14px;
    z-index: 95;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 11px;
    border-radius: 6px;
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    color: var(--fg);
    font-size: 11.5px;
    box-shadow: var(--shadow-lift);
  }
  .el-toast.ok {
    border-color: var(--ok);
    color: var(--ok-fg);
  }
  .el-toast.err {
    border-color: var(--err);
    color: var(--err-fg);
  }
  .el-toast.info {
    border-color: var(--accent);
  }

  /* Right-click Context Menu */
  .ctx-menu {
    position: fixed;
    z-index: 90;
    width: 264px;
    max-height: 82vh;
    overflow-y: auto;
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
    min-width: 0;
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
  .sp {
    flex: 1;
  }
</style>
