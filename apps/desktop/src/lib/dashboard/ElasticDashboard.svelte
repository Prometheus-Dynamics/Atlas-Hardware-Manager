<script lang="ts">
  // Multi-Device Orion Telemetry Grid (`#/dashboard`, `#/dashboard-win` solo pop-out, or embedded):
  // - ZERO-LAG architecture: plain non-reactive `liveRawValues` + `liveRawHist` flushed at max 30 Hz
  //   inside a single demand-driven `requestAnimationFrame` loop (pauses when tab is hidden) into
  //   fine-grained per-key `$state.raw` cells; structural topic catalog is decoupled from live values
  // - Visible snap grid cells (`12×8`, `16×10`, `20×12`) with 1:1 pointer-tracked move/resize + ghost preview,
  //   and rock-solid Drag-and-Drop (HTML5 DnD + Pointer-Drag + Click-to-Drop)
  // - True responsive container-query cell scaling from `1×1` compact tiles through full-grid large tiles
  // - Multi-Page Tabs (`Drive`, `Vision`, `+ Page`, rename, delete) + Export/Import JSON + Pop-out Window
  // - Floating Overlay Right Drawer (`Topics` | `Properties`) that never shifts or reflows the grid canvas
  // - Type-Aware Widget Filtering (`scalar`, `boolean`, `text`, `pose`, `camera`, `container`)
  //   and Layout Container Widgets (`group`, `accordion`, `tabs`, `carousel`)
  import { onMount, untrack } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import UnifiedChart, { type ChartSeries } from "../board/UnifiedChart.svelte";
  import ImuViewer from "../board/ImuViewer.svelte";
  import { call } from "../api/client";
  import { followBoardTopic, keepBoardOpen } from "../api/live";
  import { IS_WEB_MODE } from "../api/mode";
  import { inventory, subscribeFast, topic } from "../stores/app.svelte";
  import type { BoardCamera, BoardDevice, BoardReading, BoardView } from "../board/types";
  import { openPopoutStream, startCameraStream } from "../vision/cameraStream";
  import { cameraMatchesTarget } from "../vision/cameraMatch";
  import { tagCamera } from "../vision/cameraResults";
  import MlOverlay from "../vision/MlOverlay.svelte";
  import TagOverlay from "../vision/TagOverlay.svelte";
  import { parseDetectionsResponse, type LiveDetection } from "../vision/tagOverlay";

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
    | "sparkline"
    | "gauge"
    | "compass"
    | "kpi"
    | "bar"
    | "led"
    | "toggle"
    | "slider"
    | "text"
    | "field"
    | "imu"
    | "camera"
    | "banner"
    | "group"
    | "accordion"
    | "tabs"
    | "carousel";

  type DataKind = "scalar" | "boolean" | "text" | "pose" | "camera" | "container" | "any";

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
    dataKinds: DataKind[];
    isContainer?: boolean;
  }[] = [
    { kind: "kpi",       label: "Number",          short: "Number",       defaultW: 3, defaultH: 2, dataKinds: ["scalar", "pose"] },
    { kind: "sparkline", label: "Sparkline",       short: "Sparkline",    defaultW: 3, defaultH: 2, dataKinds: ["scalar"] },
    { kind: "gauge",     label: "Gauge",           short: "Gauge",        defaultW: 3, defaultH: 3, dataKinds: ["scalar"] },
    { kind: "bar",       label: "Bar",             short: "Bar",          defaultW: 3, defaultH: 2, dataKinds: ["scalar"] },
    { kind: "chart",     label: "Graph",           short: "Graph",        defaultW: 4, defaultH: 3, dataKinds: ["scalar"] },
    { kind: "compass",   label: "Compass / Gyro",  short: "Compass",      defaultW: 3, defaultH: 3, dataKinds: ["scalar", "pose"] },
    { kind: "slider",    label: "Slider Control",  short: "Slider",       defaultW: 3, defaultH: 2, dataKinds: ["scalar"] },
    { kind: "led",       label: "LED Indicator",   short: "LED",          defaultW: 2, defaultH: 2, dataKinds: ["boolean"] },
    { kind: "toggle",    label: "Toggle Switch",   short: "Toggle",       defaultW: 2, defaultH: 2, dataKinds: ["boolean"] },
    { kind: "text",      label: "Text Readout",    short: "Text Readout", defaultW: 3, defaultH: 2, dataKinds: ["text"] },
    { kind: "banner",    label: "Status Badge",    short: "Status Badge", defaultW: 4, defaultH: 1, dataKinds: ["boolean", "text"] },
    { kind: "field",     label: "2D Field",        short: "2D Field",     defaultW: 4, defaultH: 3, dataKinds: ["pose"] },
    { kind: "imu",       label: "3D Pose",         short: "3D Pose",      defaultW: 4, defaultH: 3, dataKinds: ["pose"] },
    { kind: "camera",    label: "Camera Stream",   short: "Camera",       defaultW: 4, defaultH: 3, dataKinds: ["camera"] },
    { kind: "group",     label: "Group",           short: "Group",        defaultW: 4, defaultH: 3, dataKinds: ["container"], isContainer: true },
    { kind: "accordion", label: "Accordion",       short: "Accordion",    defaultW: 4, defaultH: 3, dataKinds: ["container"], isContainer: true },
    { kind: "tabs",      label: "Tabs",            short: "Tabs",         defaultW: 4, defaultH: 3, dataKinds: ["container"], isContainer: true },
    { kind: "carousel",  label: "Carousel",        short: "Carousel",     defaultW: 4, defaultH: 3, dataKinds: ["container"], isContainer: true },
  ];

  const DATA_KIND_BADGE: Record<DataKind, { label: string; cls: string }> = {
    scalar:    { label: "Scalar",    cls: "dk-scalar" },
    boolean:   { label: "Bool",      cls: "dk-bool" },
    text:      { label: "Text",      cls: "dk-text" },
    pose:      { label: "Pose",      cls: "dk-pose" },
    camera:    { label: "Camera",    cls: "dk-camera" },
    container: { label: "Container", cls: "dk-container" },
    any:       { label: "Any",       cls: "dk-any" },
  };

  const VALID_KINDS = new Set<string>(WIDGET_META.map((m) => m.kind));
  const PALETTE = ["#e5484d", "#10b981", "#38bdf8", "#f59e0b", "#a855f7", "#ec4899"];

  function isContainerKind(kind: WidgetKind): boolean {
    return kind === "group" || kind === "accordion" || kind === "tabs" || kind === "carousel";
  }

  function defaultKindForDataKind(dk: DataKind): WidgetKind {
    switch (dk) {
      case "scalar": return "kpi";
      case "boolean": return "led";
      case "text": return "text";
      case "pose": return "field";
      case "camera": return "camera";
      case "container": return "group";
      default: return "kpi";
    }
  }

  function isBoolText(txt: string): boolean {
    const v = txt.trim().toLowerCase();
    return (
      v === "true" ||
      v === "false" ||
      v === "on" ||
      v === "off" ||
      v === "yes" ||
      v === "no" ||
      v === "armed" ||
      v === "disarmed" ||
      v === "enabled" ||
      v === "disabled" ||
      v === "locked" ||
      v === "unlocked"
    );
  }

  function isTruthyText(txt: string): boolean {
    const v = txt.trim().toLowerCase();
    return v === "true" || v === "on" || v === "yes" || v === "armed" || v === "enabled" || v === "locked" || v === "1";
  }

  function inferDataKind(sourceKey: string, boardId?: string, widgetKind?: WidgetKind): DataKind {
    if (widgetKind && isContainerKind(widgetKind)) return "container";
    const sk = (sourceKey || "").trim().toLowerCase();
    if (sk.startsWith("local:group") || sk.startsWith("local:acc") || sk.startsWith("local:tabs") || sk.startsWith("local:deck")) {
      return "container";
    }
    if (sk.startsWith("camera:") || sk.includes("camera") || sk.includes("stream") || sk.includes("video")) {
      return "camera";
    }
    if (
      sk === "field:pose" ||
      sk === "imu:3d" ||
      sk.includes("pose") ||
      sk.includes("odom") ||
      sk.includes("field") ||
      sk.includes("attitude") ||
      sk.includes("quat")
    ) {
      return "pose";
    }
    if (boardId) {
      // Read ONLY structural topic catalog (never live scalar values!) so type inference never
      // recomputes on 30 Hz telemetry ticks.
      const cat = boardCatalog[boardId];
      if (cat) {
        const exact = cat.dataKindByKey.get(sourceKey);
        if (exact) return exact;
      }
      if (liveRawValues.has(`${boardId}|${sourceKey}`)) {
        const sample = liveRawValues.get(`${boardId}|${sourceKey}`);
        if (sample?.num !== null && sample?.num !== undefined) return "scalar";
        if (sample?.bool !== undefined) return "boolean";
      }
    }
    if (
      sk.includes("bool") ||
      sk.includes("lock") ||
      sk === "local:fc" ||
      sk.includes("flag") ||
      sk.includes("armed") ||
      sk.includes("enable") ||
      sk.includes("ready") ||
      sk.includes("switch") ||
      sk.includes("toggle") ||
      sk.includes("led") ||
      sk.includes("detect") ||
      sk.includes("valid") ||
      sk.includes("fault") ||
      sk.includes("connected")
    ) {
      return "boolean";
    }
    if (
      sk.includes("status") ||
      sk.includes("state") ||
      sk.includes("mode") ||
      sk.includes("msg") ||
      sk.includes("message") ||
      sk.includes("text") ||
      sk.includes("name") ||
      sk.includes("version") ||
      sk.includes("label") ||
      sk.includes("banner")
    ) {
      return "text";
    }
    if (
      sk.includes("temp") ||
      sk.includes("volt") ||
      sk.includes("watt") ||
      sk.includes("power") ||
      sk.includes("curr") ||
      sk.includes("amp") ||
      sk.includes("yaw") ||
      sk.includes("pitch") ||
      sk.includes("roll") ||
      sk.includes("speed") ||
      sk.includes("vel") ||
      sk.includes("rpm") ||
      sk.includes("lat") ||
      sk.includes("fps") ||
      sk.includes("pct") ||
      sk.includes("cpu") ||
      sk.includes("mem") ||
      sk.includes("load") ||
      sk.includes("freq") ||
      sk.includes("dist") ||
      sk.includes("angle") ||
      sk.includes("heading")
    ) {
      return "scalar";
    }
    if (widgetKind) {
      if (widgetKind === "camera") return "camera";
      if (widgetKind === "field" || widgetKind === "imu") return "pose";
      if (widgetKind === "led" || widgetKind === "toggle") return "boolean";
      if (widgetKind === "text" || widgetKind === "banner") return "text";
      return "scalar";
    }
    return "any";
  }

  function compatibleWidgetMeta(dk: DataKind, currentKind?: WidgetKind) {
    if (dk === "any") return WIDGET_META;
    const filtered = WIDGET_META.filter((m) => m.dataKinds.includes(dk));
    if (currentKind && !filtered.some((m) => m.kind === currentKind)) {
      const cur = WIDGET_META.find((m) => m.kind === currentKind);
      if (cur) return [cur, ...filtered];
    }
    return filtered;
  }

  function defaultContainerItems(boardId: string): ContainerItem[] {
    return [
      { id: "ci-1", label: "SoC Thermal", boardId, sourceKey: "thermal:temp", unit: "°C", color: "#f59e0b", min: 0, max: 100, warn: 75, kind: "bar" },
      { id: "ci-2", label: "Supply Rail", boardId, sourceKey: "power:voltage", unit: "V", color: "#10b981", min: 0, max: 14, kind: "kpi" },
      { id: "ci-3", label: "Bus Power", boardId, sourceKey: "power:power", unit: "W", color: "#e5484d", min: 0, max: 15, kind: "spark" },
    ];
  }

  const STORAGE_KEY = $derived(
    embedded && defaultBoardId
      ? `atlas.elastic.pages.v3:${defaultBoardId}`
      : "atlas.elastic.pages.v3",
  );

  // Stabilize Orion board list by (id, name) primitive signature so unrelated inventory ticks
  // (activity log, robot counts, presence heartbeats) never rebuild topic trees or subscriptions.
  const orionBoardSig = $derived.by(() => {
    const devices = inventory().devices;
    const parts: string[] = [];
    for (const d of devices) {
      if (
        d.identity.state === "running" &&
        d.role !== "controller" &&
        (d.presence === "online" || d.id === defaultBoardId)
      ) {
        parts.push(`${d.id}\x00${d.name}`);
      }
    }
    return parts.join("\x01");
  });
  const orionBoards = $derived.by(() => {
    if (!orionBoardSig) return [] as { id: string; name: string }[];
    return orionBoardSig.split("\x01").map((entry) => {
      const sep = entry.indexOf("\x00");
      return { id: entry.slice(0, sep), name: entry.slice(sep + 1) };
    });
  });
  const primaryBoardId = $derived(defaultBoardId || orionBoards[0]?.id || "");

  function defaultPages(primaryId: string): DashPage[] {
    return [
      {
        id: "drive",
        name: "Drive",
        cols: 12,
        rows: 8,
        widgets: [
          { id: "w-field", kind: "field", title: "Robot Field Pose", boardId: primaryId, sourceKey: "field:pose", col: 1, row: 1, w: 5, h: 5, color: "#38bdf8" },
          { id: "w-compass", kind: "compass", title: "Heading Gyro", boardId: primaryId, sourceKey: "imu:yaw", unit: "°", col: 6, row: 1, w: 3, h: 5, min: -180, max: 180, color: "#38bdf8" },
          { id: "w-gauge", kind: "gauge", title: "SoC Thermal", boardId: primaryId, sourceKey: "thermal:temp", unit: "°C", col: 9, row: 1, w: 4, h: 5, min: 0, max: 100, warn: 75, color: "#f59e0b" },
          { id: "w-chart", kind: "chart", title: "Bus Power", boardId: primaryId, sourceKey: "power:power", unit: "W", col: 1, row: 6, w: 8, h: 3, min: 0, max: 15, warn: 12, color: "#e5484d" },
          { id: "w-bar", kind: "bar", title: "Supply Rail", boardId: primaryId, sourceKey: "power:voltage", unit: "V", col: 9, row: 6, w: 4, h: 3, min: 0, max: 14, color: "#10b981" },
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
          { id: "v-field", kind: "field", title: "Tag Pose Map", boardId: primaryId, sourceKey: "field:pose", col: 1, row: 6, w: 8, h: 3, color: "#38bdf8" },
          { id: "v-tags", kind: "kpi", title: "AprilTags", boardId: primaryId, sourceKey: "vision:tags", unit: "tags", col: 9, row: 6, w: 2, h: 3, color: "#10b981" },
          { id: "v-fps", kind: "kpi", title: "Pipeline Hz", boardId: primaryId, sourceKey: "pipeline:fps", unit: "Hz", col: 11, row: 6, w: 2, h: 3, color: "#f59e0b" },
        ],
      },
    ];
  }

  let pages = $state<DashPage[]>(defaultPages(""));
  let activePageId = $state("drive");
  let selectedWidgetId = $state<string>("");
  let drawerOpen = $state(false);
  let drawerTab = $state<"topics" | "properties">("topics");
  let treeSearch = $state("");
  let collapsedBoards = $state<Record<string, boolean>>({});
  let expandedTopicKey = $state<string>("");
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

  // Context menu state (right-click on any widget OR empty grid canvas)
  type CtxMenuState =
    | { kind: "widget"; x: number; y: number; rawX: number; rawY: number; widgetId: string }
    | { kind: "canvas"; x: number; y: number; rawX: number; rawY: number; col: number; row: number };
  let ctxMenu = $state<CtxMenuState | null>(null);
  let ctxMenuEl = $state<HTMLDivElement | null>(null);

  // Post-mount exact viewport clamping for context menu (never clips off right or bottom edge)
  $effect(() => {
    const m = ctxMenu;
    const el = ctxMenuEl;
    if (!m || !el) return;
    const rect = el.getBoundingClientRect();
    const maxX = Math.max(8, window.innerWidth - rect.width - 12);
    const maxY = Math.max(8, window.innerHeight - rect.height - 12);
    const clampedX = Math.max(8, Math.min(m.rawX, maxX));
    const clampedY = Math.max(8, Math.min(m.rawY, maxY));
    if (Math.abs(clampedX - m.x) > 0.5 || Math.abs(clampedY - m.y) > 0.5) {
      ctxMenu = { ...m, x: clampedX, y: clampedY };
    }
  });

  // ── Zero-Lag Telemetry Engine ─────────────────────────────────────────────────────────────
  // Plain non-reactive ingestion maps -> single 30 Hz (>= 33 ms) rAF batch flush -> fine-grained
  // per-key `$state.raw` LiveCells. Layout `pages`/`widgets` are NEVER cloned on telemetry ticks.
  type LiveSample = {
    num: number | null;
    text: string;
    bool?: boolean;
  };

  type CatalogReadingMeta = {
    devName: string;
    devNameLower: string;
    devShown: string;
    readingName: string;
    readingNameLower: string;
    sourceKey: string;
    unit?: string;
    min?: number;
    max?: number;
    warn?: number;
    dataKind: DataKind;
  };

  type BoardTopicCatalog = {
    boardId: string;
    sig: string;
    cameras: BoardCamera[];
    readings: CatalogReadingMeta[];
    dataKindByKey: Map<string, DataKind>;
  };

  class LiveCell {
    num = $state.raw<number | null>(null);
    text = $state.raw<string>("");
    bool = $state.raw<boolean | undefined>(undefined);
    history = $state.raw<number[]>([]);
    angleDeg = $state.raw<number>(0);
    hasLive = $state.raw<boolean>(false);
    // Plain non-reactive consumer hints so we only copy history or step angles for keys that need them.
    wantsHistory = false;
    wantsAngle = false;

    constructor(seed?: LiveSample, seedHist?: number[], seedAngle?: number) {
      if (seed) {
        this.num = seed.num;
        this.text = seed.text;
        this.bool = seed.bool;
        this.history = seedHist && seedHist.length > 0 ? seedHist.slice() : seed.num !== null ? [seed.num] : [];
        this.angleDeg = seedAngle ?? (seed.num ?? 0);
        this.hasLive = true;
      }
    }
  }

  class CamCell {
    src = $state.raw<string>("");
    fps = $state.raw<number>(0);
    status = $state.raw<"waiting" | "live" | "error">("waiting");
    // The tags this tile's camera's tag pipeline found last, on the frame they are on; null when none is fresh.
    tags = $state.raw<LiveDetection[] | null>(null);
    tagFrame = $state.raw<{ w: number; h: number } | null>(null);
    // The tile's own toggle for its camera's boxes (tags and ML), on by default.
    showOverlay = $state.raw<boolean>(true);
  }

  // Plain non-reactive buffers (zero Svelte proxy overhead on incoming 20-60 Hz packets!)
  const liveRawValues = new Map<string, LiveSample>();
  const liveRawHist = new Map<string, number[]>();
  const liveDirtyKeys = new Set<string>();
  const liveDirtyHistKeys = new Set<string>();
  const fastSourceTimes = new Map<string, number>();
  const boardHardwareCache = new Map<string, BoardDevice[]>();

  // Shortest-arc continuous angle tracking per compass/gyro key (never whips 360° across ±180°)
  const liveAngleTarget = new Map<string, number>();
  const liveAngleDisplay = new Map<string, number>();
  const activeAngleKeys = new Set<string>();

  // Per-key reactive read cells (isolated per topic so updating yaw NEVER re-renders sibling tiles)
  const liveCells = new Map<string, LiveCell>();
  const camCells = new Map<string, CamCell>();
  const chartSeriesCache = new Map<string, { sig: string; series: ChartSeries[] }>();

  // Boards whose readings are in the plain buffers, and boards that have sent an IMU frame.
  let ingestedBoards = new Set<string>();
  const fastImuBoards = new Set<string>();

  /** Drops a board's readings once it stops answering, so its widgets show "—" and not its last value. */
  function forgetBoard(bid: string) {
    const prefix = `${bid}|`;
    for (const key of [...liveRawValues.keys(), ...liveRawHist.keys()]) {
      if (!key.startsWith(prefix)) continue;
      liveRawValues.delete(key);
      liveRawHist.delete(key);
      liveAngleTarget.delete(key);
      liveAngleDisplay.delete(key);
      activeAngleKeys.delete(key);
      fastSourceTimes.delete(key);
      liveDirtyKeys.add(key);
      liveDirtyHistKeys.add(key);
      liveDirty = true;
    }
    fastImuBoards.delete(bid);
    if (liveDirty) scheduleFlush();
  }

  function clearLiveCell(cell: LiveCell) {
    cell.hasLive = false;
    cell.num = null;
    cell.text = "";
    cell.bool = undefined;
    cell.history = [];
  }

  // Structural board topic catalog (updated ONLY when devices/reading keys/cameras change — NEVER on value ticks)
  let boardCatalog = $state.raw<Record<string, BoardTopicCatalog>>({});

  let liveDirty = false;
  const FLUSH_INTERVAL_MS = 33; // max 30 Hz UI snapshot flush
  let rafId = 0;
  let lastFlushMs = 0;
  let isMounted = false;

  function normalizeAngle180(deg: number): number {
    let a = (((deg + 180) % 360) + 360) % 360 - 180;
    if (a === -180 && deg > 0) a = 180;
    return a;
  }

  function shortestAngleDelta(fromDeg: number, toDeg: number): number {
    let d = (((toDeg - fromDeg + 180) % 360) + 360) % 360 - 180;
    if (d === -180 && toDeg > fromDeg) d = 180;
    return d;
  }

  // The cells of the page's widgets, made here and not by the widget that reads one: Svelte does not track state in
  // the calculation that made it, so a widget that made its own cell would never hear of its reading.
  const pageCells = $derived.by(() => {
    for (const key of activePageKeys) {
      if (!liveCells.has(key)) liveCells.set(key, new LiveCell(liveRawValues.get(key), liveRawHist.get(key)));
    }
    return liveCells;
  });

  function getLiveCell(key: string, wantsHistory = false, wantsAngle = false): LiveCell {
    let cell = pageCells.get(key);
    if (!cell) {
      const seed = liveRawValues.get(key);
      const seedHist = wantsHistory ? liveRawHist.get(key) : undefined;
      const seedAngle = wantsAngle ? (liveAngleDisplay.get(key) ?? liveAngleTarget.get(key) ?? seed?.num ?? 0) : 0;
      cell = new LiveCell(seed, seedHist, seedAngle);
      cell.wantsHistory = wantsHistory;
      cell.wantsAngle = wantsAngle;
      if (wantsAngle && seed?.num !== null && seed?.num !== undefined && !liveAngleTarget.has(key)) {
        liveAngleTarget.set(key, seed.num);
        liveAngleDisplay.set(key, seed.num);
      }
      liveCells.set(key, cell);
    } else {
      if (wantsHistory && !cell.wantsHistory) {
        cell.wantsHistory = true;
        if (liveRawHist.has(key) || liveRawValues.has(key)) {
          liveDirtyHistKeys.add(key);
          liveDirtyKeys.add(key);
          liveDirty = true;
          scheduleFlush();
        }
      }
      if (wantsAngle && !cell.wantsAngle) {
        cell.wantsAngle = true;
        const seedNum = liveRawValues.get(key)?.num;
        if (seedNum !== null && seedNum !== undefined && Number.isFinite(seedNum)) {
          if (!liveAngleTarget.has(key)) {
            liveAngleTarget.set(key, seedNum);
            liveAngleDisplay.set(key, seedNum);
          }
          activeAngleKeys.add(key);
          scheduleFlush();
        }
      }
    }
    return cell;
  }

  function getCamCell(widgetId: string): CamCell {
    let cell = camCells.get(widgetId);
    if (!cell) {
      cell = new CamCell();
      camCells.set(widgetId, cell);
    }
    return cell;
  }

  function scheduleFlush() {
    if (!isMounted || rafId !== 0) return;
    if (typeof document !== "undefined" && document.hidden) return;
    rafId = window.requestAnimationFrame(flushFrame);
  }

  function syncSampleToCell(key: string, cell: LiveCell, sample: LiveSample, histChanged: boolean) {
    if (!cell.hasLive) cell.hasLive = true;
    if (cell.num !== sample.num) cell.num = sample.num;
    if (cell.text !== sample.text) cell.text = sample.text;
    if (cell.bool !== sample.bool) cell.bool = sample.bool;
    if (cell.wantsHistory && (histChanged || cell.history.length === 0)) {
      const h = liveRawHist.get(key);
      if (h && h.length > 0) {
        cell.history = h.slice();
      } else if (sample.num !== null) {
        cell.history = [sample.num];
      }
    }
    if (cell.wantsAngle && sample.num !== null) {
      const target = liveAngleTarget.get(key);
      if (target === undefined) {
        liveAngleTarget.set(key, sample.num);
        liveAngleDisplay.set(key, sample.num);
        if (cell.angleDeg !== sample.num) cell.angleDeg = sample.num;
      } else {
        const cur = liveAngleDisplay.get(key);
        if (cur === undefined) {
          liveAngleDisplay.set(key, target);
          if (cell.angleDeg !== target) cell.angleDeg = target;
        } else if (Math.abs(target - cur) > 0.001) {
          activeAngleKeys.add(key);
        }
      }
    }
  }

  function flushFrame(now: number) {
    rafId = 0;
    if (!isMounted) return;
    if (typeof document !== "undefined" && document.hidden) return;
    if (!liveDirty && activeAngleKeys.size === 0) return;

    if (lastFlushMs > 0 && now - lastFlushMs < FLUSH_INTERVAL_MS) {
      rafId = window.requestAnimationFrame(flushFrame);
      return;
    }
    lastFlushMs = now;

    const keys = activePageKeys;

    if (liveDirty) {
      liveDirty = false;
      for (const key of liveDirtyKeys) {
        if (!keys.has(key)) continue;
        const cell = liveCells.get(key);
        if (!cell) continue;
        const sample = liveRawValues.get(key);
        if (!sample) {
          clearLiveCell(cell);
          continue;
        }
        syncSampleToCell(key, cell, sample, liveDirtyHistKeys.has(key));
      }
      liveDirtyKeys.clear();
      liveDirtyHistKeys.clear();
    }

    // Shortest-arc gyro needle stepping (smoothly crosses ±180° seam, settles to 0% idle CPU)
    if (activeAngleKeys.size > 0) {
      for (const key of Array.from(activeAngleKeys)) {
        if (!keys.has(key)) {
          activeAngleKeys.delete(key);
          continue;
        }
        const cell = liveCells.get(key);
        const target = liveAngleTarget.get(key);
        if (!cell || !cell.wantsAngle || target === undefined) {
          activeAngleKeys.delete(key);
          continue;
        }
        const cur = liveAngleDisplay.get(key) ?? target;
        const diff = target - cur;
        if (Math.abs(diff) <= 0.12) {
          let settled = target;
          if (Math.abs(settled) > 720) {
            settled = normalizeAngle180(settled);
            liveAngleTarget.set(key, settled);
          }
          liveAngleDisplay.set(key, settled);
          if (cell.angleDeg !== settled) cell.angleDeg = settled;
          activeAngleKeys.delete(key);
        } else {
          const next = cur + diff * 0.55;
          liveAngleDisplay.set(key, next);
          if (cell.angleDeg !== next) cell.angleDeg = next;
        }
      }
    }

    if (liveDirty || activeAngleKeys.size > 0) {
      scheduleFlush();
    }
  }

  function ingestRawScalar(key: string, v: number, appendHist: boolean, nowMs: number) {
    if (!Number.isFinite(v)) return;
    fastSourceTimes.set(key, nowMs);
    const prev = liveRawValues.get(key);
    const text = v.toFixed(1);
    const changed = !prev || prev.num !== v || prev.text !== text;
    if (changed) {
      liveRawValues.set(key, { num: v, text, bool: v > 0 });
      liveDirtyKeys.add(key);
      liveDirty = true;
    }
    if (appendHist) {
      let h = liveRawHist.get(key);
      if (!h) {
        h = [v];
        liveRawHist.set(key, h);
        liveDirtyHistKeys.add(key);
        liveDirtyKeys.add(key);
        liveDirty = true;
      } else {
        h.push(v);
        if (h.length > 48) h.shift();
        if (liveCells.get(key)?.wantsHistory) {
          liveDirtyHistKeys.add(key);
          liveDirtyKeys.add(key);
          liveDirty = true;
        }
      }
    }
    // Track shortest-arc continuous target angle for compass/gyro consumers
    const prevTarget = liveAngleTarget.get(key);
    if (prevTarget !== undefined) {
      const delta = shortestAngleDelta(prevTarget, v);
      if (Math.abs(delta) > 0.001) {
        liveAngleTarget.set(key, prevTarget + delta);
        if (liveCells.get(key)?.wantsAngle) {
          activeAngleKeys.add(key);
        }
      }
    } else if (liveCells.get(key)?.wantsAngle) {
      liveAngleTarget.set(key, v);
      liveAngleDisplay.set(key, v);
      activeAngleKeys.add(key);
    }
  }

  function ingestRawReading(key: string, r: BoardReading, nowMs: number) {
    // Do not clobber a fresher 20-30 Hz fast scalar stream with a 1 Hz slow board snapshot
    if (nowMs - (fastSourceTimes.get(key) ?? 0) < 1500) return;
    const n = r.number;
    const text = r.text ?? (n !== null ? n.toFixed(1) : "—");
    const bool = r.text && isBoolText(r.text) ? isTruthyText(r.text) : n !== null ? n > 0 : undefined;
    const prev = liveRawValues.get(key);
    const changed = !prev || prev.num !== n || prev.text !== text || prev.bool !== bool;
    if (changed) {
      liveRawValues.set(key, { num: n, text, bool });
      liveDirtyKeys.add(key);
      liveDirty = true;
    }
    if (r.history && r.history.length > 0) {
      const prevH = liveRawHist.get(key);
      const nextLast = r.history[r.history.length - 1];
      const prevLast = prevH && prevH.length > 0 ? prevH[prevH.length - 1] : undefined;
      if (!prevH || prevH.length !== r.history.length || prevLast !== nextLast) {
        liveRawHist.set(key, r.history.slice(-48));
        liveDirtyHistKeys.add(key);
        liveDirtyKeys.add(key);
        liveDirty = true;
      }
    }
    if (n !== null && Number.isFinite(n)) {
      const prevTarget = liveAngleTarget.get(key);
      if (prevTarget !== undefined) {
        const delta = shortestAngleDelta(prevTarget, n);
        if (Math.abs(delta) > 0.001) {
          liveAngleTarget.set(key, prevTarget + delta);
          if (liveCells.get(key)?.wantsAngle) activeAngleKeys.add(key);
        }
      } else if (liveCells.get(key)?.wantsAngle) {
        liveAngleTarget.set(key, n);
        liveAngleDisplay.set(key, n);
        activeAngleKeys.add(key);
      }
    }
  }

  // Grid measurement (for dynamic chart scaling when tiles grow large)
  let gridEl = $state<HTMLDivElement | null>(null);
  let gridCellH = $state(64);
  const GRID_GAP = 6;

  // Grid drag-move & drag-resize state with 1:1 pointer tracking + live snapped ghost preview
  let dragOp = $state<
    | null
    | {
        mode: "move" | "resize";
        widgetId: string;
        startGridX: number;
        startGridY: number;
        origPxW: number;
        origPxH: number;
        dx: number;
        dy: number;
        moved: boolean;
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
  let justDragged = false;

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
    dataKind?: DataKind;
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
  const selectedDataKind = $derived<DataKind>(
    selectedWidget ? inferDataKind(selectedWidget.sourceKey, selectedWidget.boardId, selectedWidget.kind) : "any",
  );
  const selectedCompatibleTypes = $derived(
    selectedWidget ? compatibleWidgetMeta(selectedDataKind, selectedWidget.kind) : WIDGET_META,
  );
  const activeTreePayload = $derived(draggingTree ?? armedTree);

  // Active page's non-local topic bindings (derived strictly from layout/config, NEVER telemetry ticks)
  const activeBindingMeta = $derived.by(() => {
    const keys = new Set<string>();
    const addBinding = (boardId: string, sourceKey: string) => {
      if (!boardId || !sourceKey || sourceKey.startsWith("local:")) return;
      keys.add(`${boardId}|${sourceKey}`);
    };
    for (const w of widgets) {
      addBinding(w.boardId, w.sourceKey);
      if (w.items) {
        for (const it of w.items) {
          addBinding(it.boardId || w.boardId, it.sourceKey);
        }
      }
    }
    return { keys };
  });
  const activePageKeys = $derived(activeBindingMeta.keys);

  // Sync any already-buffered raw telemetry into LiveCells when switching pages or adding/rebinding widgets
  $effect(() => {
    const meta = activeBindingMeta;
    untrack(() => {
      for (const key of meta.keys) {
        const cell = liveCells.get(key);
        const sample = liveRawValues.get(key);
        if (cell && sample) {
          syncSampleToCell(key, cell, sample, true);
        }
      }
      if (liveDirty || activeAngleKeys.size > 0) scheduleFlush();
    });
  });

  function openTopicsDrawer() {
    drawerTab = "topics";
    drawerOpen = true;
  }

  function openPropertiesDrawer(widgetId?: string) {
    if (widgetId) selectedWidgetId = widgetId;
    drawerTab = "properties";
    drawerOpen = true;
  }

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

  /** Saved pages without what the first pages used to hold that no board reports (a fixed "AUTO READY" banner, a lock
   *  light always on, a latency of 8.1 ms), and with the power reading's real name. */
  function withoutMadeUp(saved: DashPage[]): DashPage[] {
    const renamed = <T extends { sourceKey: string }>(w: T): T => (w.sourceKey === "power:watts" ? { ...w, sourceKey: "power:power" } : w);
    return saved.map((p) => ({
      ...p,
      widgets: p.widgets
        .filter(
          (w) =>
            !(w.kind === "banner" && w.bannerText === "AUTO READY · ORION TELEMETRY NOMINAL") &&
            !(w.kind === "led" && w.sourceKey === "local:lock") &&
            !(w.kind === "kpi" && w.sourceKey === "local:lat") &&
            !(w.kind === "toggle" && w.sourceKey === "local:fc"),
        )
        .map((w) => ({
          ...renamed(w),
          ...(w.bannerText === "ORION TELEMETRY ACTIVE" && { bannerText: undefined }),
          ...(w.items && { items: w.items.map(renamed) }),
        })),
    }));
  }

  // Load persisted multi-page Telemetry Grid once per STORAGE_KEY
  $effect(() => {
    const key = STORAGE_KEY;
    if (key === loadedKey) return;
    loadedKey = key;
    try {
      const raw = localStorage.getItem(key);
      if (raw) {
        const parsed = JSON.parse(raw) as DashPage[];
        if (Array.isArray(parsed) && parsed.length > 0) {
          pages = withoutMadeUp(parsed);
          activePageId = parsed[0]!.id;
          return;
        }
      }
    } catch {
      // Fall back to defaults
    }
    const primary = untrack(() => primaryBoardId);
    pages = defaultPages(primary);
    activePageId = pages[0]!.id;
  });

  /** Resolve a camera widget to a real connected board camera (never a fake/hardcoded camera). */
  function resolveWidgetCamera(w: WidgetDef, cams: BoardCamera[]): BoardCamera | undefined {
    if (cams.length === 0) return undefined;
    if (w.cameraId) {
      const exact = cams.find((c) => c.id === w.cameraId);
      if (exact) return exact;
    }
    const idxMatch = /^camera:(\d+)$/.exec(w.sourceKey);
    if (!w.cameraId || idxMatch || w.cameraId === "cam0") {
      const idx = idxMatch ? Number(idxMatch[1]) : 0;
      return cams[idx] ?? cams[0];
    }
    return undefined;
  }

  /** Match a seeded default vital key (thermal:temp / power:voltage / power:power) to a real board reading if needed. */
  function matchBoardDefaultReading(cat: BoardTopicCatalog | undefined, sourceKey: string): string | null {
    if (!cat || cat.readings.length === 0) return null;
    if (cat.dataKindByKey.has(sourceKey)) return sourceKey;
    const scalarReadings = cat.readings.filter((r) => r.dataKind === "scalar");
    if (sourceKey === "thermal:temp") {
      const hit =
        scalarReadings.find((r) => r.readingNameLower.includes("temp") && (r.devNameLower.includes("soc") || r.devNameLower.includes("cpu") || r.devNameLower.includes("thermal"))) ??
        scalarReadings.find((r) => r.readingNameLower.includes("temp") || (r.unit ?? "").includes("°C"));
      return hit?.sourceKey ?? null;
    }
    if (sourceKey === "power:voltage") {
      const hit =
        scalarReadings.find((r) => r.readingNameLower.includes("volt") && (r.devNameLower.includes("power") || r.devNameLower.includes("ina") || r.devNameLower.includes("rail") || r.devNameLower.includes("bus"))) ??
        scalarReadings.find((r) => r.readingNameLower.includes("volt") || r.unit === "V");
      return hit?.sourceKey ?? null;
    }
    if (sourceKey === "power:power") {
      const hit =
        scalarReadings.find((r) => (r.readingNameLower.includes("power") || r.readingNameLower.includes("watt")) && (r.devNameLower.includes("power") || r.devNameLower.includes("ina") || r.devNameLower.includes("bus"))) ??
        scalarReadings.find((r) => r.readingNameLower.includes("power") || r.readingNameLower.includes("watt") || r.unit === "W");
      return hit?.sourceKey ?? null;
    }
    return null;
  }

  // Backfill boardId, missing default cameraId, and seeded vital keys once a real online board's catalog arrives
  $effect(() => {
    const firstId = primaryBoardId;
    const catSnap = boardCatalog;
    if (!firstId) return;
    let changed = false;
    const nextPages = untrack(() =>
      pages.map((p) => {
        let pChanged = false;
        const nextWidgets = p.widgets.map((w) => {
          let updated = w;
          if (!updated.boardId) {
            updated = { ...updated, boardId: firstId };
            pChanged = true;
          }
          const cat = catSnap[updated.boardId];
          if (updated.kind === "camera" && !updated.cameraId && cat && cat.cameras.length > 0) {
            const cam = resolveWidgetCamera(updated, cat.cameras);
            if (cam) {
              updated = { ...updated, cameraId: cam.id };
              pChanged = true;
            }
          }
          if (
            (updated.id === "w-gauge" && updated.sourceKey === "thermal:temp") ||
            (updated.id === "w-bar" && updated.sourceKey === "power:voltage") ||
            (updated.id === "w-chart" && updated.sourceKey === "power:power")
          ) {
            const matched = matchBoardDefaultReading(cat, updated.sourceKey);
            if (matched && matched !== updated.sourceKey) {
              updated = { ...updated, sourceKey: matched };
              pChanged = true;
            }
          }
          return updated;
        });
        if (pChanged) changed = true;
        return pChanged ? { ...p, widgets: nextWidgets } : p;
      }),
    );
    if (changed) pages = nextPages;
  });

  // Open online boards & subscribe to their 20-30 Hz fast telemetry into plain non-reactive maps
  const openBoardKey = $derived(orionBoards.map((b) => b.id).sort().join(","));
  $effect(() => {
    const ids = openBoardKey ? openBoardKey.split(",") : [];
    const unsubs: (() => void)[] = [];
    for (const bid of ids) {
      unsubs.push(keepBoardOpen(bid));
      unsubs.push(
        subscribeFast(bid, (fast) => {
          if (!fast.live) return;
          const nowMs = performance.now();
          if (fast.imu?.euler || fast.imu?.quat) fastImuBoards.add(bid);
          if (fast.scalars) {
            for (const [k, v] of Object.entries(fast.scalars)) {
              if (typeof v === "number" && Number.isFinite(v)) {
                ingestRawScalar(`${bid}|${k}`, v, true, nowMs);
              }
            }
          }
          if (fast.imu?.euler) {
            ingestRawScalar(`${bid}|imu:roll`, fast.imu.euler[0], true, nowMs);
            ingestRawScalar(`${bid}|imu:pitch`, fast.imu.euler[1], true, nowMs);
            ingestRawScalar(`${bid}|imu:yaw`, fast.imu.euler[2], true, nowMs);
          } else if (fast.imu?.quat) {
            const [qw, qx, qy, qz] = fast.imu.quat;
            const sinr = 2 * (qw * qx + qy * qz);
            const cosr = 1 - 2 * (qx * qx + qy * qy);
            const sinp = 2 * (qw * qy - qz * qx);
            const siny = 2 * (qw * qz + qx * qy);
            const cosy = 1 - 2 * (qy * qy + qz * qz);
            const rollDeg = Math.atan2(sinr, cosr) * (180 / Math.PI);
            const pitchDeg = Math.asin(Math.max(-1, Math.min(1, sinp))) * (180 / Math.PI);
            const yawDeg = Math.atan2(siny, cosy) * (180 / Math.PI);
            if (Number.isFinite(rollDeg)) ingestRawScalar(`${bid}|imu:roll`, rollDeg, true, nowMs);
            if (Number.isFinite(pitchDeg)) ingestRawScalar(`${bid}|imu:pitch`, pitchDeg, true, nowMs);
            if (Number.isFinite(yawDeg)) ingestRawScalar(`${bid}|imu:yaw`, yawDeg, true, nowMs);
          }
          const pipe = (fast as Record<string, unknown>).pipeline as Record<string, unknown> | undefined;
          if (pipe && typeof pipe === "object") {
            const fps = Number(pipe.fps);
            if (Number.isFinite(fps) && fps >= 0) ingestRawScalar(`${bid}|pipeline:fps`, fps, true, nowMs);
            const lat = Number(pipe.latency_ms ?? pipe.frame_ms);
            if (Number.isFinite(lat) && lat >= 0) ingestRawScalar(`${bid}|pipeline:latency_ms`, lat, true, nowMs);
            const tagCount = Number(pipe.tags ?? pipe.detections);
            if (Number.isFinite(tagCount) && tagCount >= 0) ingestRawScalar(`${bid}|vision:tags`, tagCount, true, nowMs);
          }
          if (liveDirty || activeAngleKeys.size > 0) {
            scheduleFlush();
          }
        }),
      );
      unsubs.push(
        followBoardTopic<unknown>(bid, "detections", (raw) => {
          if (!raw || typeof raw !== "object") return;
          const s = raw as Record<string, unknown>;
          const nowMs = performance.now();
          const parsed = parseDetectionsResponse(s);
          if (parsed) {
            ingestRawScalar(`${bid}|vision:tags`, parsed.items.length, true, nowMs);
          }
          const fps = Number(s.fps);
          if (Number.isFinite(fps) && fps >= 0) {
            ingestRawScalar(`${bid}|pipeline:fps`, fps, true, nowMs);
          }
          if (liveDirty || activeAngleKeys.size > 0) {
            scheduleFlush();
          }
        }),
      );
    }
    return () => {
      for (const u of unsubs) u();
    };
  });

  // Single board:<id> ingestion bridge:
  // 1) Feeds non-fast hardware reading values into plain `liveRawValues` (throttled via 30 Hz rAF)
  // 2) Updates structural `boardCatalog` ONLY when devices/reading keys/cameras actually change
  $effect(() => {
    const ids = openBoardKey ? openBoardKey.split(",") : [];
    for (const bid of ingestedBoards) if (!ids.includes(bid)) forgetBoard(bid);
    ingestedBoards = new Set(ids);
    if (ids.length === 0) return;
    const nowMs = performance.now();
    let catalogChanged = false;
    let nextCatalogMap: Record<string, BoardTopicCatalog> | null = null;

    for (const bid of ids) {
      const bv = topic<BoardView>(`board:${bid}`);
      if (!bv || bv.connection?.live === false) {
        forgetBoard(bid);
        continue;
      }
      const hw = bv.hardware ?? [];
      boardHardwareCache.set(bid, hw);

      // 1) Ingest live reading values into plain non-reactive maps
      for (const dev of hw) {
        for (const r of dev.readings) {
          ingestRawReading(`${bid}|${dev.name}:${r.name}`, r, nowMs);
        }
      }

      // 2) Compute structural schema signature (NO live scalar values!)
      const sigParts: string[] = [];
      const cams = bv.cameras ?? [];
      for (const c of cams) {
        sigParts.push(`C:${c.id}:${c.name}`);
      }
      for (const dev of hw) {
        for (const r of dev.readings) {
          if (r.number === null && !r.text) continue;
          const dk: DataKind = r.number !== null ? "scalar" : r.text && isBoolText(r.text) ? "boolean" : "text";
          sigParts.push(`R:${dev.name}:${dev.shown}:${r.name}:${dk}:${r.unit ?? ""}:${r.low ?? ""}:${r.high ?? ""}:${r.warn_high ?? ""}`);
        }
      }
      const sig = sigParts.join("|");
      const prevCat = untrack(() => boardCatalog[bid]);
      if (!prevCat || prevCat.sig !== sig) {
        const readings: CatalogReadingMeta[] = [];
        const dataKindByKey = new Map<string, DataKind>();
        for (const dev of hw) {
          const dLo = dev.name.toLowerCase();
          for (const r of dev.readings) {
            if (r.number === null && !r.text) continue;
            const dk: DataKind = r.number !== null ? "scalar" : r.text && isBoolText(r.text) ? "boolean" : "text";
            const sourceKey = `${dev.name}:${r.name}`;
            dataKindByKey.set(sourceKey, dk);
            readings.push({
              devName: dev.name,
              devNameLower: dLo,
              devShown: dev.shown,
              readingName: r.name,
              readingNameLower: r.name.toLowerCase(),
              sourceKey,
              unit: r.unit ?? undefined,
              min: r.low ?? undefined,
              max: r.high ?? undefined,
              warn: r.warn_high ?? undefined,
              dataKind: dk,
            });
          }
        }
        if (!nextCatalogMap) {
          nextCatalogMap = { ...untrack(() => boardCatalog) };
        }
        nextCatalogMap[bid] = {
          boardId: bid,
          sig,
          cameras: cams.slice(),
          readings,
          dataKindByKey,
        };
        catalogChanged = true;
      }
    }

    if (catalogChanged && nextCatalogMap) {
      boardCatalog = nextCatalogMap;
    }
    if (liveDirty || activeAngleKeys.size > 0) {
      scheduleFlush();
    }
  });

  // Single 30 Hz rAF flush lifecycle (pauses when tab is hidden) + global Esc / context menu listeners
  onMount(() => {
    isMounted = true;
    if (liveDirty || activeAngleKeys.size > 0) {
      scheduleFlush();
    }
    const onVisibilityChange = () => {
      if (document.hidden) {
        if (rafId !== 0) {
          window.cancelAnimationFrame(rafId);
          rafId = 0;
        }
      } else if (liveDirty || activeAngleKeys.size > 0) {
        scheduleFlush();
      }
    };
    const closeCtx = () => (ctxMenu = null);
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (ctxMenu) {
          ctxMenu = null;
        } else if (armedTree) {
          armedTree = null;
          treeDropCell = null;
        } else if (drawerOpen) {
          drawerOpen = false;
        }
      }
    };
    document.addEventListener("visibilitychange", onVisibilityChange);
    window.addEventListener("click", closeCtx);
    window.addEventListener("resize", closeCtx);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      isMounted = false;
      if (rafId !== 0) {
        window.cancelAnimationFrame(rafId);
        rafId = 0;
      }
      if (toastTimer !== null) clearTimeout(toastTimer);
      document.removeEventListener("visibilitychange", onVisibilityChange);
      window.removeEventListener("click", closeCtx);
      window.removeEventListener("resize", closeCtx);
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
        const nextH = Math.max(48, (rect.height - (rows - 1) * 6) / rows);
        if (Math.abs(nextH - gridCellH) > 0.5) gridCellH = nextH;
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
          if (typeof document !== "undefined" && document.hidden) return;
          containerIdx[wid] = ((containerIdx[wid] ?? 0) + 1) % len;
        }, ms),
      );
    }
    return () => {
      for (const t of timers) clearInterval(t);
    };
  });

  // Live camera streams for any camera widget on the active page (isolated per-widget CamCell)
  const cameraWidgetKey = $derived(
    widgets
      .filter((w) => w.kind === "camera" && w.boardId)
      .map((w) => {
        const cams = boardCatalog[w.boardId]?.cameras ?? topic<BoardView>(`board:${w.boardId}`)?.cameras ?? [];
        const resolved = resolveWidgetCamera(w, cams);
        return `${w.id}:${w.boardId}:${w.cameraId ?? ""}:${resolved?.id ?? ""}`;
      })
      .join("|"),
  );
  $effect(() => {
    const key = cameraWidgetKey;
    if (!key) return;
    const camWidgets = untrack(() => widgets.filter((w) => w.kind === "camera" && w.boardId));
    const stops: (() => void)[] = [];
    for (const w of camWidgets) {
      const cams =
        untrack(() => boardCatalog[w.boardId]?.cameras) ??
        untrack(() => topic<BoardView>(`board:${w.boardId}`)?.cameras) ??
        [];
      const cam: BoardCamera | undefined = resolveWidgetCamera(w, cams);
      if (!cam) continue;
      const cell = getCamCell(w.id);
      stops.push(
        startCameraStream(
          w.boardId,
          cam,
          (u) => {
            if (typeof document !== "undefined" && document.hidden) return;
            if (cell.src !== u.src) cell.src = u.src;
            if (cell.fps !== u.fps) cell.fps = u.fps;
            if (cell.status !== u.status) cell.status = u.status;
          },
          { intervalMs: 90 },
        ),
      );
    }
    return () => {
      for (const s of stops) s();
    };
  });

  // The tags of each camera tile's camera. A result is this tile's only when its tags name this camera (cameraMatch),
  // so a tile never boxes another camera's tags; tags not renewed for 2 s are gone.
  $effect(() => {
    const key = cameraWidgetKey;
    if (!key) return;
    const camWidgets = untrack(() => widgets.filter((w) => w.kind === "camera" && w.boardId));
    const stops: (() => void)[] = [];
    for (const w of camWidgets) {
      const cam = untrack(() => widgetCamera(w));
      if (!cam) continue;
      const cell = getCamCell(w.id);
      let lastAt = 0;
      const off = followBoardTopic<unknown>(w.boardId, "detections", (raw) => {
        if (!raw || typeof raw !== "object") return;
        const s = raw as Record<string, unknown>;
        if (s.active === false) {
          lastAt = 0;
          cell.tags = null;
          cell.tagFrame = null;
          return;
        }
        if (!cameraMatchesTarget(cam, tagCamera(s))) return;
        const parsed = parseDetectionsResponse(s);
        if (!parsed) return;
        lastAt = performance.now();
        cell.tags = parsed.items;
        cell.tagFrame = parsed.fw && parsed.fh ? { w: parsed.fw, h: parsed.fh } : null;
      });
      const stale = setInterval(() => {
        if (document.hidden) return;
        if (lastAt > 0 && performance.now() - lastAt > 2000) {
          lastAt = 0;
          cell.tags = null;
          cell.tagFrame = null;
        }
      }, 500);
      stops.push(() => {
        clearInterval(stale);
        off();
      });
    }
    return () => {
      for (const stop of stops) stop();
    };
  });

  /** A board key's unit is the board's own; a local key keeps the unit the person set. */
  function shownUnit(w: WidgetDef): string {
    if (w.sourceKey.startsWith("local:")) return w.unit ?? "";
    if (w.sourceKey === "pipeline:fps") return "Hz";
    if (w.sourceKey === "pipeline:latency_ms") return "ms";
    if (w.sourceKey === "vision:tags") return "tags";
    if (w.sourceKey === "imu:roll" || w.sourceKey === "imu:pitch" || w.sourceKey === "imu:yaw") return "°";
    return boardCatalog[w.boardId]?.readings.find((r) => r.sourceKey === w.sourceKey)?.unit ?? "";
  }

  /** The camera a camera widget names, if its board lists it. */
  function widgetCamera(w: WidgetDef): BoardCamera | undefined {
    const cams = boardCatalog[w.boardId]?.cameras ?? topic<BoardView>(`board:${w.boardId}`)?.cameras ?? [];
    return resolveWidgetCamera(w, cams);
  }

  // What a widget shows of a reading no board reports: a dash, never a figure.
  const NO_READING: { num: number | null; text: string; history: number[] } = { num: null, text: "—", history: [] };

  // Fine-grained isolated per-widget readers (each widget subscribes ONLY to its own topic's LiveCell fields!)
  function readScalarCell(
    boardId: string,
    sourceKey: string,
    localNum?: number,
    localBool?: boolean,
  ): { num: number | null; text: string } {
    if (sourceKey.startsWith("local:")) {
      if (localNum === undefined && localBool === undefined) return NO_READING;
      const v = localNum ?? (localBool ? 1 : 0);
      return { num: v, text: String(v) };
    }
    if (boardId) {
      const cell = getLiveCell(`${boardId}|${sourceKey}`, false, false);
      if (cell.hasLive) return { num: cell.num, text: cell.text };
    }
    return NO_READING;
  }

  function readCompassCell(
    boardId: string,
    sourceKey: string,
    localNum?: number,
  ): { needleDeg: number | null; text: string } {
    if (sourceKey.startsWith("local:")) {
      if (localNum === undefined) return { needleDeg: null, text: NO_READING.text };
      const deg = localNum;
      return { needleDeg: deg, text: `${deg.toFixed(1)}°` };
    }
    if (boardId) {
      const key = `${boardId}|${sourceKey}`;
      const cell = getLiveCell(key, false, true);
      if (cell.hasLive) {
        const raw = cell.num;
        if (raw === null) return { needleDeg: null, text: NO_READING.text };
        const needle = liveAngleDisplay.has(key) ? cell.angleDeg : raw;
        return { needleDeg: needle, text: `${raw.toFixed(1)}°` };
      }
    }
    return { needleDeg: null, text: NO_READING.text };
  }

  function readSparkCell(
    boardId: string,
    sourceKey: string,
    localNum?: number,
    localBool?: boolean,
  ): { num: number | null; text: string; history: number[] } {
    if (sourceKey.startsWith("local:")) {
      if (localNum === undefined && localBool === undefined) return NO_READING;
      const v = localNum ?? (localBool ? 1 : 0);
      return { num: v, text: String(v), history: [v] };
    }
    if (boardId) {
      const cell = getLiveCell(`${boardId}|${sourceKey}`, true, false);
      if (cell.hasLive) {
        return {
          num: cell.num,
          text: cell.text,
          history: cell.history.length > 0 ? cell.history : cell.num !== null ? [cell.num] : NO_READING.history,
        };
      }
    }
    return NO_READING;
  }

  function readTextCell(
    boardId: string,
    sourceKey: string,
    localNum?: number,
    localBool?: boolean,
    bannerText?: string,
  ): { num: number | null; text: string; bool?: boolean } {
    if (sourceKey.startsWith("local:")) {
      if (localNum === undefined && localBool === undefined) {
        const banner = bannerText?.trim() ?? "";
        return banner ? { num: null, text: banner } : NO_READING;
      }
      const txt =
        bannerText?.trim() ||
        (localBool !== undefined && inferDataKind(sourceKey) === "boolean"
          ? localBool
            ? "ACTIVE"
            : "INACTIVE"
          : "");
      return { num: localNum ?? (localBool ? 1 : 0), text: txt, bool: localBool };
    }
    if (boardId) {
      const cell = getLiveCell(`${boardId}|${sourceKey}`, false, false);
      if (cell.hasLive) return { num: cell.num, text: cell.text, bool: cell.bool };
    }
    return NO_READING;
  }

  function readBoolCell(
    boardId: string,
    sourceKey: string,
    localBool?: boolean,
    localNum?: number,
  ): boolean | null {
    if (sourceKey.startsWith("local:")) {
      if (localBool !== undefined) return localBool;
      return localNum !== undefined ? localNum > 0 : null;
    }
    if (boardId) {
      const cell = getLiveCell(`${boardId}|${sourceKey}`, false, false);
      if (cell.hasLive) {
        if (cell.bool !== undefined) return cell.bool;
        return cell.num !== null ? cell.num > 0 : null;
      }
    }
    return null;
  }

  // Only subscribes a card's warning state when `w.warn` is actually configured (returns memoized boolean)
  function readWarnState(w: WidgetDef): boolean {
    if (w.warn === undefined) return false;
    const s = readScalarCell(w.boardId, w.sourceKey, w.localNum, w.localBool);
    return s.num !== null && s.num >= w.warn;
  }

  // Stable memoized series prop for UnifiedChart so it NEVER resubscribes on telemetry ticks
  function getChartSeries(w: WidgetDef, accent: string): ChartSeries[] {
    const cacheKey = `${w.boardId}|${w.sourceKey}`;
    // The newest reading is read here too, so a new value makes a new series (the chart takes it in).
    const latest = w.boardId && !w.sourceKey.startsWith("local:") ? getLiveCell(cacheKey).num : null;
    const sig = `${w.boardId}|${w.title}|${w.sourceKey}|${accent}|${latest}`;
    const cached = chartSeriesCache.get(w.id);
    if (cached && cached.sig === sig) return cached.series;
    const rawHist = liveRawHist.get(cacheKey);
    const rawVal = liveRawValues.get(cacheKey);
    const seed =
      rawHist && rawHist.length > 1
        ? rawHist.slice()
        : rawVal && rawVal.num !== null
          ? [rawVal.num]
          : [];
    const series: ChartSeries[] = [
      {
        label: w.title,
        scalarKey: w.sourceKey,
        seed,
        color: accent,
      },
    ];
    chartSeriesCache.set(w.id, { sig, series });
    return series;
  }

  // Single-pass sparkline geometry + warn line calculation (zero spread calls, minimal allocations)
  function buildSparkGeometry(
    vals: number[],
    minBound?: number,
    maxBound?: number,
    warn?: number,
    width = 100,
    height = 40,
  ): { line: string; area: string; warnY: number | null } {
    const len = vals.length;
    let lo: number;
    let hi: number;
    const hasMin = minBound !== undefined && Number.isFinite(minBound);
    const hasMax = maxBound !== undefined && Number.isFinite(maxBound);
    if (hasMin && hasMax) {
      lo = minBound!;
      hi = maxBound!;
    } else {
      let dataLo = Infinity;
      let dataHi = -Infinity;
      for (let i = 0; i < len; i++) {
        const v = vals[i]!;
        if (v < dataLo) dataLo = v;
        if (v > dataHi) dataHi = v;
      }
      if (len === 0) {
        dataLo = 0;
        dataHi = 0;
      }
      lo = hasMin ? minBound! : dataLo;
      hi = hasMax ? maxBound! : dataHi;
    }
    if (hi <= lo) {
      lo -= 1;
      hi += 1;
    }
    const pad = 3;
    const innerH = Math.max(4, height - pad * 2);
    const invSpan = 1 / (hi - lo);

    let line: string;
    if (len >= 2) {
      const invCount = width / (len - 1);
      const parts = new Array<string>(len);
      for (let i = 0; i < len; i++) {
        const x = i * invCount;
        const t = Math.max(0, Math.min(1, (vals[i]! - lo) * invSpan));
        const y = pad + (1 - t) * innerH;
        parts[i] = `${x.toFixed(1)},${y.toFixed(1)}`;
      }
      line = parts.join(" ");
    } else if (len === 0) {
      return { line: "", area: "", warnY: null };
    } else {
      const v0 = vals[0]!;
      const t = Math.max(0, Math.min(1, (v0 - lo) * invSpan));
      const y = (pad + (1 - t) * innerH).toFixed(1);
      line = `0.0,${y} ${width.toFixed(1)},${y}`;
    }
    const area = `0,${height} ${line} ${width},${height}`;
    let warnY: number | null = null;
    if (warn !== undefined && Number.isFinite(warn) && warn >= lo && warn <= hi) {
      warnY = pad + (1 - (warn - lo) * invSpan) * innerH;
    }
    return { line, area, warnY };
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
      localBool: def.localBool,
      localNum: def.localNum,
      bannerText: def.bannerText,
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
    chartSeriesCache.delete(id);
    camCells.delete(id);
    updateActivePage((p) => ({ ...p, widgets: p.widgets.filter((w) => w.id !== id) }));
    if (selectedWidgetId === id) selectedWidgetId = "";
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
      localNum: preset?.localNum,
      localBool: preset?.localBool,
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

  // Pointer drag-to-move & drag-to-resize directly on snap grid (1:1 zero-drift pointer tracking)
  function startWidgetDrag(e: PointerEvent, w: WidgetDef, mode: "move" | "resize") {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (mode === "move" && target?.closest("button, input, select, [data-resize-handle], [data-no-drag]")) return;
    if (!gridEl) return;
    e.preventDefault();
    e.stopPropagation();
    ctxMenu = null;
    selectedWidgetId = w.id;
    if (drawerOpen) {
      drawerTab = "properties";
    }

    const gridRect = gridEl.getBoundingClientRect();
    const cardEl = (e.currentTarget as HTMLElement | null)?.closest("[data-widget]") as HTMLElement | null;
    const cardRect = cardEl?.getBoundingClientRect();
    const startGridX = e.clientX - gridRect.left;
    const startGridY = e.clientY - gridRect.top;

    dragOp = {
      mode,
      widgetId: w.id,
      startGridX,
      startGridY,
      origPxW: cardRect?.width ?? Math.max(60, ((gridRect.width + GRID_GAP) / activePage.cols) * w.w - GRID_GAP),
      origPxH: cardRect?.height ?? Math.max(48, ((gridRect.height + GRID_GAP) / activePage.rows) * w.h - GRID_GAP),
      dx: 0,
      dy: 0,
      moved: false,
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
      const curGridX = ev.clientX - rect.left;
      const curGridY = ev.clientY - rect.top;
      const dx = curGridX - dragOp.startGridX;
      const dy = curGridY - dragOp.startGridY;
      const moved = dragOp.moved || Math.hypot(dx, dy) > 3;
      const pitchX = Math.max(16, (rect.width + GRID_GAP) / activePage.cols);
      const pitchY = Math.max(16, (rect.height + GRID_GAP) / activePage.rows);
      const dCols = Math.round(dx / pitchX);
      const dRows = Math.round(dy / pitchY);
      if (dragOp.mode === "move") {
        const nextCol = Math.max(1, Math.min(activePage.cols - dragOp.origW + 1, dragOp.origCol + dCols));
        const nextRow = Math.max(1, Math.min(activePage.rows - dragOp.origH + 1, dragOp.origRow + dRows));
        dragOp = { ...dragOp, dx, dy, moved, previewCol: nextCol, previewRow: nextRow };
      } else {
        const nextW = Math.max(1, Math.min(activePage.cols - dragOp.origCol + 1, dragOp.origW + dCols));
        const nextH = Math.max(1, Math.min(activePage.rows - dragOp.origRow + 1, dragOp.origH + dRows));
        dragOp = { ...dragOp, dx, dy, moved, previewW: nextW, previewH: nextH };
      }
    };
    const cleanup = () => {
      const op = dragOp;
      dragOp = null;
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", cleanup);
      window.removeEventListener("pointercancel", cleanup);
      if (op && op.moved) {
        justDragged = true;
        window.setTimeout(() => (justDragged = false), 60);
        if (
          op.previewCol !== op.origCol ||
          op.previewRow !== op.origRow ||
          op.previewW !== op.origW ||
          op.previewH !== op.origH
        ) {
          updateWidget(op.widgetId, {
            col: op.previewCol,
            row: op.previewRow,
            w: op.previewW,
            h: op.previewH,
          });
        }
      }
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", cleanup);
    window.addEventListener("pointercancel", cleanup);
  }

  function cellFromClient(clientX: number, clientY: number): { col: number; row: number } {
    if (!gridEl) return { col: 1, row: 1 };
    const rect = gridEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return { col: 1, row: 1 };
    const pitchX = (rect.width + GRID_GAP) / activePage.cols;
    const pitchY = (rect.height + GRID_GAP) / activePage.rows;
    const col = Math.max(1, Math.min(activePage.cols, Math.floor((clientX - rect.left) / Math.max(1, pitchX)) + 1));
    const row = Math.max(1, Math.min(activePage.rows, Math.floor((clientY - rect.top) / Math.max(1, pitchY)) + 1));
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
    if (target?.closest("[data-arm-topic], [data-topic-expand], [data-quick-kind]")) return;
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

  function onEmptyGridClick(e: MouseEvent) {
    if (armedTree || justDragged) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("[data-widget]")) return;
    if (selectedWidgetId) {
      selectedWidgetId = "";
    }
  }

  function clampInitialMenuPos(clientX: number, clientY: number, estW: number, estH: number) {
    const x = Math.max(8, Math.min(clientX, window.innerWidth - estW - 12));
    const y = Math.max(8, Math.min(clientY, window.innerHeight - estH - 12));
    return { x, y };
  }

  function openContextMenu(e: MouseEvent, widgetId: string) {
    e.preventDefault();
    e.stopPropagation();
    selectedWidgetId = widgetId;
    const pos = clampInitialMenuPos(e.clientX, e.clientY, 272, 340);
    ctxMenu = { kind: "widget", x: pos.x, y: pos.y, rawX: e.clientX, rawY: e.clientY, widgetId };
  }

  function openCanvasContextMenu(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    if (target?.closest("[data-widget]")) return;
    e.preventDefault();
    e.stopPropagation();
    const cell = cellFromClient(e.clientX, e.clientY);
    const pos = clampInitialMenuPos(e.clientX, e.clientY, 232, 240);
    ctxMenu = { kind: "canvas", x: pos.x, y: pos.y, rawX: e.clientX, rawY: e.clientY, col: cell.col, row: cell.row };
  }

  function addPage() {
    const id = `page-${Date.now()}`;
    const next: DashPage = { id, name: `Page ${pages.length + 1}`, cols: 12, rows: 8, widgets: [] };
    pages = [...pages, next];
    activePageId = id;
    selectedWidgetId = "";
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
      schema: "atlas.telemetry-grid.layout.v1",
      exportedAt: new Date().toISOString(),
      activePageId: activePage.id,
      pages: snapshotPages,
    };
    const json = JSON.stringify(payload, null, 2);
    const blob = new Blob([json], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "atlas-telemetry-grid.json";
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
      const imported = withoutMadeUp(result.pages);
      pages = imported;
      activePageId =
        result.activePageId && imported.some((p) => p.id === result.activePageId)
          ? result.activePageId
          : imported[0]!.id;
      selectedWidgetId = "";
      savePages(imported);
      const totalW = imported.reduce((sum, p) => sum + p.widgets.length, 0);
      showToast(`Imported ${imported.length} page(s), ${totalW} widget(s)`, "ok");
    } catch (err) {
      showToast(`Import failed: ${err instanceof Error ? err.message : "Invalid JSON"}`, "err");
    }
  }

  async function popoutDashboard() {
    const fallbackHash = "#/dashboard-win";
    if (IS_WEB_MODE) {
      const w = window.open(
        `${location.origin}${location.pathname}${fallbackHash}`,
        `atlas-telemetry-grid-${activePage.id}`,
        "width=1180,height=740",
      );
      if (!w) location.hash = fallbackHash.slice(1);
      return;
    }
    try {
      const res = await call<{ opened?: boolean; fallback?: boolean; hash?: string }>("window.open_dashboard", {
        page: activePage.name,
        title: `Telemetry Grid — ${activePage.name}`,
      });
      if (res && (!res.opened || res.fallback)) {
        const targetHash = res.hash ?? fallbackHash;
        const w = window.open(
          `${location.origin}${location.pathname}${targetHash}`,
          `atlas-telemetry-grid-${activePage.id}`,
          "width=1180,height=740",
        );
        if (!w) location.hash = targetHash.slice(1);
      }
    } catch {
      const w = window.open(
        `${location.origin}${location.pathname}${fallbackHash}`,
        `atlas-telemetry-grid-${activePage.id}`,
        "width=1180,height=740",
      );
      if (!w) location.hash = fallbackHash.slice(1);
    }
  }

  // Build Orion Network Tree entries from structural `boardCatalog` ONLY (never recomputes on
  // 30 Hz live value ticks, and skips work entirely when Topics drawer tab is not shown).
  type TreeItem = TreeDrag & { badge: string; dataKind: DataKind };
  const boardTree = $derived.by(() => {
    if (!drawerOpen || drawerTab !== "topics") return [] as { board: { id: string; name: string }; items: TreeItem[] }[];
    const q = treeSearch.trim().toLowerCase();
    return orionBoards.map((b) => {
      const cat = boardCatalog[b.id];
      const items: TreeItem[] = [];
      for (const cam of cat?.cameras ?? []) {
        items.push({
          kind: "camera",
          boardId: b.id,
          title: `${b.name} · ${cam.name}`,
          sourceKey: `camera:${cam.id}`,
          cameraId: cam.id,
          badge: "Camera",
          dataKind: "camera",
        });
      }
      // Pose and heading only for a board that reports an IMU.
      const hasImu = fastImuBoards.has(b.id) || (cat?.readings ?? []).some((r) => r.sourceKey.startsWith("imu:"));
      if (hasImu) {
        items.push({
          kind: "imu",
          boardId: b.id,
          title: `${b.name} · 3D Pose`,
          sourceKey: "imu:3d",
          badge: "Pose",
          dataKind: "pose",
        });
        items.push({
          kind: "compass",
          boardId: b.id,
          title: `${b.name} · Heading`,
          sourceKey: "imu:yaw",
          unit: "°",
          min: -180,
          max: 180,
          badge: "Scalar",
          dataKind: "scalar",
        });
      }
      for (const r of cat?.readings ?? []) {
        const dk = r.dataKind;
        items.push({
          kind: dk === "scalar" ? "chart" : dk === "boolean" ? "led" : "text",
          boardId: b.id,
          title: `${r.devShown} · ${r.readingName}`,
          sourceKey: r.sourceKey,
          unit: r.unit,
          min: r.min ?? 0,
          max: r.max ?? 100,
          warn: r.warn,
          badge: r.unit || DATA_KIND_BADGE[dk].label,
          dataKind: dk,
        });
      }
      const filtered = q
        ? items.filter((it) => it.title.toLowerCase().includes(q) || it.sourceKey.toLowerCase().includes(q) || it.dataKind.includes(q))
        : items;
      return { board: b, items: filtered };
    });
  });

  function boardAnswering(id: string): boolean {
    return topic<BoardView>(`board:${id}`)?.connection?.live !== false && topic<BoardView>(`board:${id}`) !== undefined;
  }

  // Always-available quick topics in Topics drawer tab
  const localTreeItems = $derived.by(() => {
    if (!drawerOpen || drawerTab !== "topics") return [] as TreeItem[];
    const primary = primaryBoardId;
    const base: TreeItem[] = [
      { kind: "gauge",   boardId: primary, title: "SoC Thermal",      sourceKey: "thermal:temp",  unit: "°C", min: 0, max: 100, warn: 75, badge: "°C",     dataKind: "scalar" },
      { kind: "bar",     boardId: primary, title: "Supply Rail",      sourceKey: "power:voltage", unit: "V",  min: 0, max: 14,            badge: "V",      dataKind: "scalar" },
      { kind: "chart",   boardId: primary, title: "Bus Power",        sourceKey: "power:power",   unit: "W",  min: 0, max: 15, warn: 12,  badge: "W",      dataKind: "scalar" },
      { kind: "compass", boardId: primary, title: "Heading Gyro",     sourceKey: "imu:yaw",       unit: "°",  min: -180, max: 180,        badge: "°",      dataKind: "scalar" },
      { kind: "field",   boardId: primary, title: "Robot Field Pose", sourceKey: "field:pose",                                             badge: "Pose",   dataKind: "pose" },
      { kind: "camera",  boardId: primary, title: "Camera Stream",    sourceKey: "camera:0",                                               badge: "Camera", dataKind: "camera" },
      { kind: "kpi",     boardId: primary, title: "AprilTags",        sourceKey: "vision:tags",   unit: "tags",                            badge: "Tags",   dataKind: "scalar" },
      { kind: "kpi",     boardId: primary, title: "Pipeline Hz",      sourceKey: "pipeline:fps",  unit: "Hz",                              badge: "Hz",     dataKind: "scalar" },
    ];
    const q = treeSearch.trim().toLowerCase();
    return q
      ? base.filter((it) => it.title.toLowerCase().includes(q) || it.sourceKey.toLowerCase().includes(q) || it.dataKind.includes(q))
      : base;
  });

  // Always-available layout container widgets in Topics drawer tab
  const containerTreeItems = $derived.by(() => {
    if (!drawerOpen || drawerTab !== "topics") return [] as TreeItem[];
    const primary = primaryBoardId;
    const base: TreeItem[] = [
      { kind: "group",     boardId: primary, title: "Group",     sourceKey: "local:group", badge: "Layout", dataKind: "container" },
      { kind: "accordion", boardId: primary, title: "Accordion", sourceKey: "local:acc",   badge: "Layout", dataKind: "container" },
      { kind: "tabs",      boardId: primary, title: "Tabs",      sourceKey: "local:tabs",  badge: "Layout", dataKind: "container" },
      { kind: "carousel",  boardId: primary, title: "Carousel",  sourceKey: "local:deck",  badge: "Layout", dataKind: "container" },
    ];
    const q = treeSearch.trim().toLowerCase();
    return q
      ? base.filter((it) => it.title.toLowerCase().includes(q) || it.sourceKey.toLowerCase().includes(q) || "container layout".includes(q))
      : base;
  });

  // Available topic suggestions for the Inspector's selected widget board (structural catalog only)
  const inspectorTopicOptions = $derived.by(() => {
    if (!drawerOpen || drawerTab !== "properties" || !selectedWidget) {
      return [] as { sourceKey: string; label: string; unit?: string; min?: number; max?: number; warn?: number }[];
    }
    const bid = selectedWidget.boardId || primaryBoardId;
    const out: { sourceKey: string; label: string; unit?: string; min?: number; max?: number; warn?: number }[] = [
      { sourceKey: "thermal:temp", label: "thermal:temp (SoC Thermal)", unit: "°C", min: 0, max: 100, warn: 75 },
      { sourceKey: "power:voltage", label: "power:voltage (Supply Rail)", unit: "V", min: 0, max: 14 },
      { sourceKey: "power:power", label: "power:power (Bus Power)", unit: "W", min: 0, max: 15, warn: 12 },
      { sourceKey: "imu:yaw", label: "imu:yaw (Heading)", unit: "°", min: -180, max: 180 },
      { sourceKey: "imu:pitch", label: "imu:pitch (Pitch)", unit: "°", min: -90, max: 90 },
      { sourceKey: "imu:roll", label: "imu:roll (Roll)", unit: "°", min: -180, max: 180 },
      { sourceKey: "vision:tags", label: "vision:tags (AprilTag Count)", unit: "tags", min: 0, max: 20 },
      { sourceKey: "pipeline:fps", label: "pipeline:fps (Pipeline Hz)", unit: "Hz", min: 0, max: 120 },
      { sourceKey: "imu:roll", label: "imu:roll (Roll)", unit: "°", min: -180, max: 180 },
      { sourceKey: "imu:3d", label: "imu:3d (3D IMU Attitude)" },
      { sourceKey: "field:pose", label: "field:pose (Robot Field Pose)" },
    ];
    const seen = new Set(out.map((o) => o.sourceKey));
    const cat = bid ? boardCatalog[bid] : undefined;
    for (const r of cat?.readings ?? []) {
      if (seen.has(r.sourceKey)) continue;
      seen.add(r.sourceKey);
      out.push({
        sourceKey: r.sourceKey,
        label: `${r.devShown} · ${r.readingName}${r.unit ? ` (${r.unit})` : ""}`,
        unit: r.unit,
        min: r.min,
        max: r.max,
        warn: r.warn,
      });
    }
    return out;
  });

  const selectedBoardCameras = $derived.by(() => {
    if (!selectedWidget?.boardId) return [] as BoardCamera[];
    return boardCatalog[selectedWidget.boardId]?.cameras ?? [];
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
    <rect x="0.5" y="0.5" width="25" height="17" rx="3" fill="var(--inset)" stroke="var(--glass-border)" />
    {#if kind === "chart"}
      <polyline points="3,13 8,9 13,11 18,5 23,7" fill="none" stroke="#e5484d" stroke-width="1.6" />
    {:else if kind === "sparkline"}
      <polygon points="3,15 3,12 8,9 13,11 18,6 23,8 23,15" fill="#38bdf8" fill-opacity="0.22" />
      <polyline points="3,12 8,9 13,11 18,6 23,8" fill="none" stroke="#38bdf8" stroke-width="1.5" />
    {:else if kind === "gauge"}
      <path d="M5,14 A8,8 0 0,1 21,14" fill="none" stroke="#38bdf8" stroke-width="2" />
      <line x1="13" y1="14" x2="18" y2="8" stroke="#f59e0b" stroke-width="1.5" />
    {:else if kind === "compass"}
      <circle cx="13" cy="9" r="6" fill="none" stroke="#38bdf8" stroke-width="1.3" />
      <polygon points="13,4 15,9 13,14 11,9" fill="#e5484d" />
    {:else if kind === "kpi"}
      <text x="13" y="12.5" text-anchor="middle" fill="var(--fg)" font-size="8.5" font-weight="700">42.8</text>
    {:else if kind === "text"}
      <line x1="4" y1="6.5" x2="22" y2="6.5" stroke="var(--fg)" stroke-width="1.6" stroke-linecap="round" />
      <line x1="4" y1="10.5" x2="18" y2="10.5" stroke="var(--fg-muted)" stroke-width="1.4" stroke-linecap="round" />
      <line x1="4" y1="14" x2="13" y2="14" stroke="var(--fg-faint)" stroke-width="1.2" stroke-linecap="round" />
    {:else if kind === "bar"}
      <rect x="3" y="7" width="20" height="4" rx="2" fill="var(--glass-strong)" />
      <rect x="3" y="7" width="14" height="4" rx="2" fill="#10b981" />
    {:else if kind === "led"}
      <circle cx="13" cy="9" r="4.5" fill="#10b981" />
    {:else if kind === "toggle"}
      <rect x="5" y="5.5" width="16" height="7" rx="3.5" fill="#10b981" />
      <circle cx="17.5" cy="9" r="2.5" fill="#ffffff" />
    {:else if kind === "slider"}
      <line x1="4" y1="9" x2="22" y2="9" stroke="var(--fg-faint)" stroke-width="2" />
      <circle cx="15" cy="9" r="3" fill="#a855f7" />
    {:else if kind === "field"}
      <rect x="3" y="3" width="20" height="12" fill="none" stroke="var(--fg-faint)" />
      <line x1="13" y1="3" x2="13" y2="15" stroke="#38bdf8" stroke-dasharray="2 1" />
      <rect x="7" y="7" width="4" height="4" fill="#e5484d" />
    {:else if kind === "imu"}
      <polygon points="13,3 20,7 20,12 13,15 6,12 6,7" fill="none" stroke="#a855f7" stroke-width="1.3" />
    {:else if kind === "camera"}
      <rect x="4" y="4" width="18" height="10" rx="1.5" fill="var(--glass-strong)" />
      <circle cx="13" cy="9" r="3" fill="none" stroke="#38bdf8" stroke-width="1.3" />
    {:else if kind === "group"}
      <rect x="3" y="3" width="9" height="5.5" rx="1.2" fill="var(--glass-strong)" stroke="#38bdf8" stroke-width="0.9" />
      <rect x="14" y="3" width="9" height="5.5" rx="1.2" fill="var(--glass-strong)" stroke="#10b981" stroke-width="0.9" />
      <rect x="3" y="10" width="9" height="5" rx="1.2" fill="var(--glass-strong)" stroke="#f59e0b" stroke-width="0.9" />
      <rect x="14" y="10" width="9" height="5" rx="1.2" fill="var(--glass-strong)" stroke="#a855f7" stroke-width="0.9" />
    {:else if kind === "accordion"}
      <rect x="3" y="3" width="20" height="5.5" rx="1" fill="var(--glass-strong)" stroke="#38bdf8" stroke-width="0.9" />
      <rect x="3" y="10" width="20" height="2.3" rx="0.8" fill="var(--glass-border)" />
      <rect x="3" y="13.4" width="20" height="2.3" rx="0.8" fill="var(--glass-border)" />
    {:else if kind === "tabs"}
      <rect x="3" y="3" width="6" height="3" rx="1" fill="#e5484d" />
      <rect x="10" y="3" width="6" height="3" rx="1" fill="var(--glass-border)" />
      <rect x="17" y="3" width="6" height="3" rx="1" fill="var(--glass-border)" />
      <rect x="3" y="6.8" width="20" height="8.5" rx="1.2" fill="var(--glass-strong)" stroke="var(--glass-border)" stroke-width="0.8" />
    {:else if kind === "carousel"}
      <polyline points="5.5,6.5 3.5,9 5.5,11.5" fill="none" stroke="var(--fg-muted)" stroke-width="1.2" />
      <rect x="7.5" y="4" width="11" height="8.5" rx="1.5" fill="var(--glass-strong)" stroke="#a855f7" stroke-width="1" />
      <polyline points="20.5,6.5 22.5,9 20.5,11.5" fill="none" stroke="var(--fg-muted)" stroke-width="1.2" />
      <circle cx="11" cy="14.8" r="1" fill="#a855f7" />
      <circle cx="13.5" cy="14.8" r="0.8" fill="var(--fg-faint)" />
      <circle cx="16" cy="14.8" r="0.8" fill="var(--fg-faint)" />
    {:else}
      <rect x="3" y="6" width="20" height="6" rx="2" fill="#10b981" />
    {/if}
  </svg>
{/snippet}

{#snippet subItemMetric(item: ContainerItem, parentBoardId: string, large: boolean)}
  {@const bid = item.boardId || parentBoardId}
  {@const col = item.color || "#38bdf8"}
  {#if item.kind === "bar"}
    {@const r = readScalarCell(bid, item.sourceKey, item.localNum, item.localBool)}
    {@const isWarn = item.warn !== undefined && r.num !== null && r.num >= item.warn}
    {@const accent = isWarn ? "#e5484d" : col}
    {@const lo = item.min ?? 0}
    {@const hi = item.max ?? 100}
    {@const frac = r.num !== null ? Math.max(0, Math.min(1, (r.num - lo) / Math.max(0.001, hi - lo))) : 0}
    <div class="ci-metric" class:large>
      <div class="ci-val-row mono">
        <b style="color:{isWarn ? 'var(--err-fg)' : 'var(--fg)'}">{r.text}</b>
        {#if item.unit}<span class="faint">{item.unit}</span>{/if}
      </div>
      <div class="ci-bar-track"><div class="ci-bar-fill" style="transform:scaleX({frac.toFixed(4)});background:{accent}"></div></div>
    </div>
  {:else if item.kind === "led"}
    {@const on = readBoolCell(bid, item.sourceKey, item.localBool, item.localNum)}
    <div class="ci-metric ci-led-row" class:large>
      <span class="ci-led-dot" class:on={Boolean(on)} style="--orb:{col}"></span>
      <b class="mono">{on === null ? "—" : on ? "TRUE" : "FALSE"}</b>
    </div>
  {:else if item.kind === "spark"}
    {@const r = readSparkCell(bid, item.sourceKey, item.localNum, item.localBool)}
    {@const isWarn = item.warn !== undefined && r.num !== null && r.num >= item.warn}
    {@const accent = isWarn ? "#e5484d" : col}
    {@const sp = buildSparkGeometry(r.history, item.min, item.max, item.warn, 120, 34)}
    <div class="ci-metric" class:large>
      <div class="ci-val-row mono">
        <b style="color:{isWarn ? 'var(--err-fg)' : 'var(--fg)'}">{r.text}</b>
        {#if item.unit}<span class="faint">{item.unit}</span>{/if}
      </div>
      <svg class="ci-spark" viewBox="0 0 120 34" preserveAspectRatio="none">
        {#if sp.warnY !== null}
          <line x1="0" y1={sp.warnY} x2="120" y2={sp.warnY} stroke="#f59e0b" stroke-dasharray="3 2" stroke-width="1" />
        {/if}
        <polygon points={sp.area} fill={accent} fill-opacity="0.18" />
        <polyline points={sp.line} fill="none" stroke={accent} stroke-width="1.8" vector-effect="non-scaling-stroke" />
      </svg>
    </div>
  {:else}
    {@const r = readScalarCell(bid, item.sourceKey, item.localNum, item.localBool)}
    {@const isWarn = item.warn !== undefined && r.num !== null && r.num >= item.warn}
    <div class="ci-metric" class:large>
      <div class="ci-val-row mono">
        <b style="color:{isWarn ? 'var(--err-fg)' : 'var(--fg)'}">{r.text}</b>
        {#if item.unit}<span class="faint">{item.unit}</span>{/if}
      </div>
    </div>
  {/if}
{/snippet}

{#snippet topicRow(it: TreeItem, displayLabel: string, rowKey: string)}
  {@const badgeInfo = DATA_KIND_BADGE[it.dataKind]}
  {@const compat = compatibleWidgetMeta(it.dataKind)}
  {@const isExpanded = expandedTopicKey === rowKey}
  <div class="tree-item-wrap">
    <div
      class="tree-item"
      class:on={armedTree?.sourceKey === it.sourceKey && armedTree?.boardId === it.boardId && armedTree?.kind === it.kind}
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
      <span class="ell">{displayLabel}</span>
      <span class="tree-item-r">
        <span class="dk-pill mono {badgeInfo.cls}">{badgeInfo.label}</span>
        {#if compat.length > 1 && it.dataKind !== "container"}
          <button
            type="button"
            class="tree-arm-btn"
            data-topic-expand
            title="Choose compatible widget type"
            aria-label="Choose widget type for {displayLabel}"
            aria-expanded={isExpanded}
            onclick={(e) => {
              e.stopPropagation();
              expandedTopicKey = isExpanded ? "" : rowKey;
            }}
          >{isExpanded ? "▾" : "+"}</button>
        {/if}
        <button
          type="button"
          class="tree-arm-btn"
          data-arm-topic
          title="Click-to-drop on a specific cell"
          aria-label="Place {it.title} on chosen cell"
          onclick={(e) => {
            e.stopPropagation();
            const isSame = armedTree?.sourceKey === it.sourceKey && armedTree?.boardId === it.boardId && armedTree?.kind === it.kind;
            armedTree = isSame ? null : it;
            treeDropCell = null;
            if (!isSame) drawerOpen = false;
          }}
        ><Icon name="target" /></button>
      </span>
    </div>
    {#if isExpanded && compat.length > 1}
      <div class="topic-compat-bar" data-quick-kind>
        {#each compat as m (m.kind)}
          <button
            type="button"
            class="topic-compat-btn"
            title="Add {displayLabel} as {m.label}"
            onclick={(e) => {
              e.stopPropagation();
              addWidget({ ...it, kind: m.kind });
              showToast(`Added ${displayLabel} (${m.label})`, "info");
            }}
          >{m.short}</button>
        {/each}
      </div>
    {/if}
  </div>
{/snippet}

{#snippet content()}
  <div class="el-shell" data-workspace="elastic-dashboard">
    <!-- Multi-Page Tab Bar + Grid Controls + Export/Import + Topics & Widgets Drawer Toggle -->
    <div class="el-topbar">
      <div class="page-tabs" role="tablist" aria-label="Telemetry Grid pages">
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
                  selectedWidgetId = "";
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

        <button
          type="button"
          class="btn sm quiet"
          data-export-layout
          title="Export multi-page Telemetry Grid layout as JSON"
          onclick={exportLayoutJson}
        >
          <Icon name="download" />Export
        </button>

        <button
          type="button"
          class="btn sm quiet"
          data-import-layout
          title="Import Telemetry Grid layout from JSON"
          onclick={() => importInputEl?.click()}
        >
          <Icon name="upload" />Import
        </button>
        <input
          bind:this={importInputEl}
          type="file"
          accept=".json,application/json"
          class="sr-only-inp"
          aria-label="Import Telemetry Grid layout JSON file"
          onchange={handleImportFile}
        />

        {#if !solo}
          <button type="button" class="btn sm quiet" data-popout-dashboard onclick={popoutDashboard}>
            <Icon name="external" />Pop-out
          </button>
        {/if}

        <button
          type="button"
          class="btn sm {drawerOpen ? 'pri' : ''}"
          data-toggle-drawer
          aria-expanded={drawerOpen}
          title="Toggle Topics & Widget Properties panel"
          onclick={() => (drawerOpen = !drawerOpen)}
        >
          <Icon name="layers" />Topics &amp; Widgets
        </button>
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

    <!-- Main Full-Bleed Telemetry Grid Canvas + Floating Overlay Right Drawer (Topics | Properties) -->
    <div class="el-body">
      <!-- Visible Snap Grid Canvas (NEVER shifts or reflows when drawer opens/closes) -->
      <div
        class="el-stage-wrap"
        role="presentation"
        onclick={onEmptyGridClick}
        oncontextmenu={openCanvasContextMenu}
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
          aria-label="Telemetry Grid snap canvas"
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

          <!-- Live Ghost Preview while Moving/Resizing or Dropping from Topics -->
          {#if dragOp && dragOp.moved}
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

          <!-- Placed Widgets (each widget isolates its own fine-grained LiveCell reads) -->
          {#each widgets as w (w.id)}
            {@const isSel = selectedWidgetId === w.id}
            {@const isDrag = dragOp?.widgetId === w.id}
            {@const isMoving = Boolean(isDrag && dragOp?.mode === "move" && dragOp?.moved)}
            {@const isResizing = Boolean(isDrag && dragOp?.mode === "resize" && dragOp?.moved)}
            {@const isCompact = w.w === 1 || w.h === 1}
            {@const isTiny = w.w === 1 && w.h === 1}
            {@const isWarn = readWarnState(w)}
            {@const accent = w.color || "#38bdf8"}
            {@const hideDefaultHead = w.kind === "banner" || (w.kind === "slider" && isCompact)}
            {@const liveDragCss = isMoving && dragOp
              ? `transform:translate3d(${dragOp.dx}px,${dragOp.dy}px,0);`
              : isResizing && dragOp
                ? `width:${Math.max(48, dragOp.origPxW + dragOp.dx)}px;height:${Math.max(40, dragOp.origPxH + dragOp.dy)}px;`
                : ""}
            <div
              class="w-card"
              class:w-sel={isSel}
              class:dragging={isMoving}
              class:resizing={isResizing}
              class:compact={isCompact}
              class:tiny={isTiny}
              class:w-warn={isWarn}
              style="grid-column:{w.col} / span {w.w}; grid-row:{w.row} / span {w.h}; --w-acc:{accent};{liveDragCss}"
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
                  {#if (w.kind === "chart" || w.kind === "sparkline") && !isCompact && (w.min !== undefined || w.max !== undefined || w.warn !== undefined)}
                    <span class="w-meta-pill mono" title="Configured bounds">
                      {w.min ?? "·"}–{w.max ?? "·"}{#if w.warn !== undefined} · !{w.warn}{/if}
                    </span>
                  {/if}
                  {#if w.kind === "camera" && w.boardId}
                    {@const resolvedCam = widgetCamera(w)}
                    <button
                      type="button"
                      class="w-btn"
                      title="Pop-out stream window"
                      disabled={!resolvedCam}
                      onclick={() => resolvedCam && openPopoutStream(w.boardId, resolvedCam.id, w.title)}
                    ><Icon name="external" /></button>
                    <button
                      type="button"
                      class="w-btn"
                      aria-label="Camera tags and detections"
                      aria-pressed={getCamCell(w.id).showOverlay}
                      data-tile-overlay-toggle
                      onclick={() => {
                        const cell = getCamCell(w.id);
                        cell.showOverlay = !cell.showOverlay;
                      }}
                    ><Icon name={getCamCell(w.id).showOverlay ? "eye" : "eyeOff"} /></button>
                  {/if}
                  <button
                    type="button"
                    class="w-btn w-edit-btn"
                    title="Edit widget properties"
                    aria-label="Edit {w.title} properties"
                    onclick={(e) => {
                      e.stopPropagation();
                      openPropertiesDrawer(w.id);
                    }}
                  ><Icon name="edit" /></button>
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
                  {@const isBoolBanner = inferDataKind(w.sourceKey, w.boardId, w.kind) === "boolean"}
                  {@const bVal = readTextCell(w.boardId, w.sourceKey, w.localNum, w.localBool, w.bannerText)}
                  {@const boolOn = isBoolBanner ? readBoolCell(w.boardId, w.sourceKey, w.localBool, w.localNum) : null}
                  <div class="w-banner" style="background:{accent}24;border-color:{accent}88;color:{accent}">
                    <span class="dot {isBoolBanner && boolOn ? 'ok pulse' : 'off'}"></span>
                    <b class="ell">{isBoolBanner ? (w.bannerText || (boolOn === null ? "—" : boolOn ? "TRUE · ACTIVE" : "FALSE · INACTIVE")) : (w.bannerText || bVal.text || w.title)}</b>
                    <span class="w-banner-acts">
                      <button
                        type="button"
                        class="w-btn"
                        title="Edit widget properties"
                        aria-label="Edit {w.title} properties"
                        onclick={(e) => {
                          e.stopPropagation();
                          openPropertiesDrawer(w.id);
                        }}
                      ><Icon name="edit" /></button>
                      <button
                        type="button"
                        class="w-btn"
                        title="Widget menu"
                        onclick={(e) => openContextMenu(e, w.id)}
                      >⋮</button>
                    </span>
                  </div>
                {:else if w.kind === "text"}
                  {@const tVal = readTextCell(w.boardId, w.sourceKey, w.localNum, w.localBool, w.bannerText)}
                  <div class="w-text">
                    <span class="w-text-val">{w.sourceKey.startsWith("local:") && w.bannerText ? w.bannerText : tVal.text}</span>
                    {#if shownUnit(w)}<span class="w-text-unit mono">{shownUnit(w)}</span>{/if}
                  </div>
                {:else if w.kind === "kpi"}
                  {@const kVal = readScalarCell(w.boardId, w.sourceKey, w.localNum, w.localBool)}
                  <div class="w-kpi">
                    <span class="kpi-num mono" style="color:{isWarn ? 'var(--err-fg)' : 'var(--fg)'}">{kVal.text}</span>
                    {#if shownUnit(w)}<span class="kpi-unit">{shownUnit(w)}</span>{/if}
                  </div>
                {:else if w.kind === "sparkline"}
                  {@const sVal = readSparkCell(w.boardId, w.sourceKey, w.localNum, w.localBool)}
                  {@const sp = buildSparkGeometry(sVal.history, w.min, w.max, w.warn, 160, 64)}
                  <div class="w-spark-full">
                    <div class="w-spark-hdr mono">
                      <b style="color:{isWarn ? 'var(--err-fg)' : 'var(--fg)'}">{sVal.text}</b>
                      {#if shownUnit(w)}<span class="faint">{shownUnit(w)}</span>{/if}
                    </div>
                    <svg class="w-spark-svg" viewBox="0 0 160 64" preserveAspectRatio="none">
                      {#if sp.warnY !== null}
                        <line x1="0" y1={sp.warnY} x2="160" y2={sp.warnY} stroke="#f59e0b" stroke-dasharray="3 2" stroke-width="1" />
                      {/if}
                      <polygon points={sp.area} fill={accent} fill-opacity="0.2" />
                      <polyline points={sp.line} fill="none" stroke={isWarn ? "#e5484d" : accent} stroke-width="2" vector-effect="non-scaling-stroke" />
                    </svg>
                  </div>
                {:else if w.kind === "bar"}
                  {@const bVal = readScalarCell(w.boardId, w.sourceKey, w.localNum, w.localBool)}
                  {@const lo = w.min ?? 0}
                  {@const hi = w.max ?? 100}
                  {@const frac = bVal.num !== null ? Math.max(0, Math.min(1, (bVal.num - lo) / Math.max(0.001, hi - lo))) : 0}
                  {@const warnPct = w.warn !== undefined && hi > lo ? Math.max(0, Math.min(100, ((w.warn - lo) / (hi - lo)) * 100)) : null}
                  <div class="w-bar">
                    <div class="w-bar-top mono">
                      <b style="color:{isWarn ? 'var(--err-fg)' : 'var(--fg)'}">{bVal.text}{shownUnit(w) ? ` ${shownUnit(w)}` : ""}</b>
                      {#if !isTiny}<span class="faint">{lo}–{hi}</span>{/if}
                    </div>
                    <div class="w-bar-track">
                      <div class="w-bar-fill" style="transform:scaleX({frac.toFixed(4)});background:{isWarn ? '#e5484d' : accent}"></div>
                      {#if warnPct !== null}
                        <span class="w-bar-warn-tick" style="left:{warnPct}%" title="Warn at {w.warn}"></span>
                      {/if}
                    </div>
                  </div>
                {:else if w.kind === "led"}
                  {@const on = readBoolCell(w.boardId, w.sourceKey, w.localBool, w.localNum)}
                  <div class="w-led">
                    <span class="led-orb" class:on={Boolean(on)} style="--orb:{accent}"></span>
                    {#if !isTiny}<b class="led-lbl mono">{on === null ? "—" : on ? "TRUE" : "FALSE"}</b>{/if}
                  </div>
                {:else if w.kind === "toggle"}
                  {@const isLocal = w.sourceKey.startsWith("local:")}
                  {@const on = isLocal ? (w.localBool ?? null) : readBoolCell(w.boardId, w.sourceKey, w.localBool, w.localNum)}
                  <button
                    type="button"
                    class="w-toggle"
                    class:on={on === true}
                    style="--tog-acc:{accent}"
                    data-no-drag
                    disabled={!isLocal}
                    onclick={() => isLocal && updateWidget(w.id, { localBool: !w.localBool })}
                  >
                    <span class="tog-knob"></span>
                    <b class="mono">{on === null ? "—" : on ? "ON" : "OFF"}</b>
                  </button>
                {:else if w.kind === "slider"}
                  {@const isLocal = w.sourceKey.startsWith("local:")}
                  {@const lo = w.min ?? 0}
                  {@const hi = w.max ?? 100}
                  {@const cur = isLocal ? (w.localNum ?? null) : readScalarCell(w.boardId, w.sourceKey, w.localNum, w.localBool).num}
                  {@const pct = cur === null || hi <= lo ? 0 : ((Math.max(lo, Math.min(hi, cur)) - lo) / (hi - lo)) * 100}
                  <div class="w-slider" data-no-drag>
                    <div class="w-sl-top">
                      {#if isCompact}
                        <b class="ell w-sl-title">{w.title}</b>
                      {/if}
                      {#if editingSliderId === w.id && isLocal}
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
                          title={isLocal ? "Click to type exact value" : undefined}
                          disabled={!isLocal}
                          onclick={() => {
                            editingSliderId = w.id;
                            sliderDraft = String(cur ?? lo);
                          }}
                        >{cur === null ? "—" : `${cur}${w.unit ? ` ${w.unit}` : ""}`}</button>
                      {/if}
                      {#if isCompact}
                        <span class="w-sl-acts">
                          <button
                            type="button"
                            class="w-btn"
                            title="Edit widget properties"
                            onclick={(e) => {
                              e.stopPropagation();
                              openPropertiesDrawer(w.id);
                            }}
                          ><Icon name="edit" /></button>
                          <button
                            type="button"
                            class="w-btn"
                            title="Widget menu"
                            onclick={(e) => openContextMenu(e, w.id)}
                          >⋮</button>
                        </span>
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
                        value={cur ?? lo}
                        disabled={!isLocal}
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
                  {@const gVal = readScalarCell(w.boardId, w.sourceKey, w.localNum, w.localBool)}
                  {@const lo = w.min ?? 0}
                  {@const hi = w.max ?? 100}
                  {@const frac = gVal.num !== null ? Math.max(0, Math.min(1, (gVal.num - lo) / Math.max(0.001, hi - lo))) : 0}
                  {@const dash = 141.4}
                  {@const warnFrac = w.warn !== undefined && hi > lo ? Math.max(0, Math.min(1, (w.warn - lo) / (hi - lo))) : null}
                  {@const warnAngle = warnFrac !== null ? Math.PI * (1 - warnFrac) : null}
                  <svg class="w-svg" viewBox="0 0 120 84" preserveAspectRatio="xMidYMid meet">
                    <path d="M 15 66 A 45 45 0 0 1 105 66" fill="none" stroke="var(--glass-strong)" stroke-width="9" stroke-linecap="round" />
                    <path
                      class="gauge-arc"
                      d="M 15 66 A 45 45 0 0 1 105 66"
                      fill="none"
                      stroke={isWarn ? "#e5484d" : accent}
                      stroke-width="9"
                      stroke-linecap="round"
                      stroke-dasharray={dash}
                      stroke-dashoffset={(dash * (1 - frac)).toFixed(2)}
                    />
                    {#if warnAngle !== null}
                      {@const wx1 = 60 + 38 * Math.cos(warnAngle)}
                      {@const wy1 = 66 - 38 * Math.sin(warnAngle)}
                      {@const wx2 = 60 + 51 * Math.cos(warnAngle)}
                      {@const wy2 = 66 - 51 * Math.sin(warnAngle)}
                      <line x1={wx1} y1={wy1} x2={wx2} y2={wy2} stroke="#f59e0b" stroke-width="2" />
                    {/if}
                    <text x="60" y="55" text-anchor="middle" fill={isWarn ? "var(--err-fg)" : "var(--fg)"} font-size="17" font-weight="700" class="mono">{gVal.text}</text>
                    <text x="60" y="70" text-anchor="middle" fill="var(--fg-muted)" font-size="9" class="mono">{shownUnit(w)}</text>
                    {#if !isTiny}
                      <text x="15" y="80" text-anchor="middle" fill="var(--fg-faint)" font-size="8" class="mono">{lo}</text>
                      <text x="105" y="80" text-anchor="middle" fill="var(--fg-faint)" font-size="8" class="mono">{hi}</text>
                    {/if}
                  </svg>
                {:else if w.kind === "compass"}
                  {@const cVal = readCompassCell(w.boardId, w.sourceKey, w.localNum)}
                  <svg class="w-svg" viewBox="0 0 110 110" preserveAspectRatio="xMidYMid meet">
                    <circle cx="55" cy="55" r="46" fill="var(--inset)" stroke="var(--glass-border)" stroke-width="2" />
                    <line x1="55" y1="9" x2="55" y2="13" stroke="var(--fg-muted)" stroke-width="1.5" />
                    <line x1="101" y1="55" x2="97" y2="55" stroke="var(--fg-faint)" stroke-width="1.2" />
                    <line x1="55" y1="101" x2="55" y2="97" stroke="var(--fg-faint)" stroke-width="1.2" />
                    <line x1="9" y1="55" x2="13" y2="55" stroke="var(--fg-faint)" stroke-width="1.2" />
                    <text x="55" y="21" text-anchor="middle" fill="var(--fg-muted)" font-size="9" font-weight="700">0°</text>
                    <text x="90" y="58" text-anchor="middle" fill="var(--fg-muted)" font-size="8">90°</text>
                    <text x="55" y="95" text-anchor="middle" fill="var(--fg-muted)" font-size="8">180°</text>
                    <text x="20" y="58" text-anchor="middle" fill="var(--fg-muted)" font-size="8">-90°</text>
                    {#if cVal.needleDeg !== null}
                      <g class="compass-needle" style="transform:rotate({cVal.needleDeg.toFixed(2)}deg)">
                        <polygon points="55,16 61,55 55,49 49,55" fill={accent} />
                        <polygon points="55,94 59,55 55,61 51,55" fill="var(--fg-faint)" />
                      </g>
                    {/if}
                    <circle cx="55" cy="55" r="4" fill="var(--fg)" />
                    <text x="55" y="74" text-anchor="middle" fill="var(--fg)" font-size="10.5" font-weight="700" class="mono">{cVal.text}</text>
                  </svg>
                {:else if w.kind === "chart"}
                  {#if isCompact}
                    {@const sVal = readSparkCell(w.boardId, w.sourceKey, w.localNum, w.localBool)}
                    {@const sp = buildSparkGeometry(sVal.history, w.min, w.max, w.warn, 120, 44)}
                    <div class="w-spark-compact">
                      <svg class="w-spark-svg" viewBox="0 0 120 44" preserveAspectRatio="none">
                        {#if sp.warnY !== null}
                          <line x1="0" y1={sp.warnY} x2="120" y2={sp.warnY} stroke="#f59e0b" stroke-dasharray="3 2" stroke-width="1" />
                        {/if}
                        <polygon points={sp.area} fill={accent} fill-opacity="0.2" />
                        <polyline points={sp.line} fill="none" stroke={isWarn ? "#e5484d" : accent} stroke-width="2" vector-effect="non-scaling-stroke" />
                      </svg>
                      <span class="w-spark-val mono" style="color:{isWarn ? 'var(--err-fg)' : 'var(--fg)'}">{sVal.text}{shownUnit(w) ? ` ${shownUnit(w)}` : ""}</span>
                    </div>
                  {:else}
                    {@const chartH = Math.max(76, Math.round(gridCellH * w.h - 70))}
                    <div class="w-chart-wrap">
                      <UnifiedChart
                        boardId={w.boardId}
                        title=""
                        unit={shownUnit(w)}
                        warnHigh={w.warn ?? null}
                        series={getChartSeries(w, accent)}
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
                    <text x="12" y="152" fill="#94a3b8" font-size="9" class="mono">—</text>
                  </svg>
                {:else if w.kind === "imu"}
                  <div class="w-imu-wrap">
                    <ImuViewer boardId={w.boardId} />
                  </div>
                {:else if w.kind === "camera"}
                  {@const cf = getCamCell(w.id)}
                  <div class="w-cam">
                    {#if cf.src}
                      <img src={cf.src} alt={w.title} />
                      {#if cf.showOverlay && cf.tags && cf.tagFrame}
                        <TagOverlay detections={cf.tags} frame={cf.tagFrame} compact />
                      {/if}
                      <MlOverlay boardId={w.boardId} camera={widgetCamera(w) ?? null} enabled={cf.showOverlay} />
                    {:else if !widgetCamera(w)}
                      <span class="faint mono" style="font-size:10.5px">No camera reported</span>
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
                            {@const previewR = readScalarCell(item.boardId || w.boardId, item.sourceKey, item.localNum, item.localBool)}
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

      <!-- Floating Overlay Right Drawer: [Topics | Properties] — NEVER shifts grid underneath -->
      <aside
        class="el-drawer"
        class:open={drawerOpen}
        aria-label="Topics and widget properties panel"
        aria-hidden={!drawerOpen}
      >
        <div class="drawer-hdr">
          <div class="drawer-tabs" role="tablist" aria-label="Telemetry Grid panel tabs">
            <button
              type="button"
              role="tab"
              aria-selected={drawerTab === "topics"}
              class="drawer-tab"
              class:on={drawerTab === "topics"}
              onclick={() => (drawerTab = "topics")}
            >
              <Icon name="layers" />Topics
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={drawerTab === "properties"}
              class="drawer-tab"
              class:on={drawerTab === "properties"}
              onclick={() => (drawerTab = "properties")}
            >
              <Icon name="sliders" />Properties
              {#if selectedWidget}
                <span class="drawer-sel-dot" aria-hidden="true"></span>
              {/if}
            </button>
          </div>
          <button
            type="button"
            class="btn sm quiet drawer-close"
            aria-label="Close panel"
            title="Close panel (Esc)"
            onclick={() => (drawerOpen = false)}
          >×</button>
        </div>

        {#if drawerTab === "topics"}
          <div class="drawer-pane" data-elastic-tree>
            <div class="tree-head">
              <input class="inp" placeholder="Filter Orion topics &amp; widgets…" bind:value={treeSearch} />
            </div>
            <div class="tree-scroll">
              {#each boardTree as entry (entry.board.id)}
                <div class="tree-grp">
                  <button
                    type="button"
                    class="tree-grp-btn"
                    onclick={() => (collapsedBoards[entry.board.id] = !collapsedBoards[entry.board.id])}
                  >
                    <span class="dot" class:ok={boardAnswering(entry.board.id)}></span>
                    <b class="ell">{entry.board.name}</b>
                    <span class="sp"></span>
                    <span class="faint mono">{entry.items.length}</span>
                  </button>
                  {#if !collapsedBoards[entry.board.id]}
                    <div class="tree-items">
                      {#each entry.items as it (`${it.boardId}:${it.sourceKey}`)}
                        {@render topicRow(it, it.title.replace(`${entry.board.name} · `, ""), `b:${it.boardId}:${it.sourceKey}`)}
                      {/each}
                    </div>
                  {/if}
                </div>
              {:else}
                <div class="faint tree-empty">
                  No online Orion boards yet. Drag a Quick Topic or Layout Container below, or connect a board.
                </div>
              {/each}

              <!-- Quick Topics (typed & always draggable!) -->
              {#if localTreeItems.length > 0}
                <div class="tree-grp">
                  <button
                    type="button"
                    class="tree-grp-btn"
                    onclick={() => (collapsedBoards["__local"] = !collapsedBoards["__local"])}
                  >
                    <span class="dot" style="background:var(--accent)"></span>
                    <b class="ell">Quick Topics</b>
                    <span class="sp"></span>
                    <span class="faint mono">{localTreeItems.length}</span>
                  </button>
                  {#if !collapsedBoards["__local"]}
                    <div class="tree-items">
                      {#each localTreeItems as it (`local:${it.kind}:${it.sourceKey}`)}
                        {@render topicRow(it, it.title, `l:${it.kind}:${it.sourceKey}`)}
                      {/each}
                    </div>
                  {/if}
                </div>
              {/if}

              <!-- Layout Containers (Group, Accordion, Tabs, Carousel) -->
              {#if containerTreeItems.length > 0}
                <div class="tree-grp">
                  <button
                    type="button"
                    class="tree-grp-btn"
                    onclick={() => (collapsedBoards["__containers"] = !collapsedBoards["__containers"])}
                  >
                    <span class="dot" style="background:var(--info)"></span>
                    <b class="ell">Layout Containers</b>
                    <span class="sp"></span>
                    <span class="faint mono">{containerTreeItems.length}</span>
                  </button>
                  {#if !collapsedBoards["__containers"]}
                    <div class="tree-items">
                      {#each containerTreeItems as it (`cont:${it.kind}`)}
                        {@render topicRow(it, it.title, `c:${it.kind}`)}
                      {/each}
                    </div>
                  {/if}
                </div>
              {/if}
            </div>
          </div>
        {:else}
          <div class="drawer-pane" data-elastic-inspector>
            {#if selectedWidget}
              {@const dkBadge = DATA_KIND_BADGE[selectedDataKind]}
              <div class="insp-b">
                <div class="insp-sel-bar">
                  <span class="w-dot" style="background:{selectedWidget.color || '#38bdf8'}"></span>
                  <b class="ell">{selectedWidget.title}</b>
                  <span class="sp"></span>
                  <span class="dk-pill mono {dkBadge.cls}" title="Detected data kind: {dkBadge.label}">{dkBadge.label}</span>
                </div>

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
                        const nextDk = inferDataKind(val, selectedWidget.boardId);
                        const curMeta = WIDGET_META.find((m) => m.kind === selectedWidget.kind);
                        const nextKind =
                          nextDk !== "any" && curMeta && !curMeta.dataKinds.includes(nextDk)
                            ? defaultKindForDataKind(nextDk)
                            : selectedWidget.kind;
                        if (match) {
                          updateWidget(selectedWidget.id, {
                            sourceKey: val,
                            kind: nextKind,
                            unit: match.unit ?? selectedWidget.unit,
                            min: match.min ?? selectedWidget.min,
                            max: match.max ?? selectedWidget.max,
                            warn: match.warn ?? selectedWidget.warn,
                          });
                        } else {
                          updateWidget(selectedWidget.id, { sourceKey: val, kind: nextKind });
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

                <!-- Live Editable Min / Max / Warn Bounds (scalar kinds) -->
                {#if selectedDataKind === "scalar" || selectedWidget.kind === "slider" || selectedWidget.kind === "gauge" || selectedWidget.kind === "bar" || selectedWidget.kind === "chart" || selectedWidget.kind === "sparkline" || selectedWidget.kind === "compass"}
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

                {#if selectedWidget.kind === "banner" || selectedWidget.kind === "text"}
                  <label class="p-fld">
                    <span>{selectedWidget.kind === "banner" ? "Badge Text" : "Fallback / Local Text"}</span>
                    <input
                      class="inp"
                      value={selectedWidget.bannerText ?? ""}
                      oninput={(e) => updateWidget(selectedWidget.id, { bannerText: (e.currentTarget as HTMLInputElement).value })}
                    />
                  </label>
                {/if}

                {#if selectedWidget.kind === "camera" && selectedBoardCameras.length > 0}
                  <label class="p-fld">
                    <span>Camera Stream</span>
                    <select
                      class="sel"
                      value={widgetCamera(selectedWidget)?.id ?? selectedBoardCameras[0]?.id ?? ""}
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

                <!-- Type-Aware Visual Widget-Type Picker Grid -->
                <div class="p-fld">
                  <div class="p-fld-hdr">
                    <span>Widget Type</span>
                    <span class="dk-pill mono {dkBadge.cls}" data-data-kind-badge={selectedDataKind}>{dkBadge.label}</span>
                  </div>
                  <div class="type-picker-grid" data-type-picker>
                    {#each selectedCompatibleTypes as m (m.kind)}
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
            {:else}
              <div class="insp-empty">
                <Icon name="sliders" sm={false} />
                <b>No Widget Selected</b>
                <span class="faint">Click any tile on the Telemetry Grid to inspect and edit its properties.</span>
                <button type="button" class="btn sm pri" onclick={() => (drawerTab = "topics")}>
                  <Icon name="layers" />Browse Topics &amp; Widgets
                </button>
              </div>
            {/if}
          </div>
        {/if}
      </aside>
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

    <!-- Viewport-Clamped Right-Click Context Menu (Widget OR Empty Canvas) -->
    {#if ctxMenu}
      {#if ctxMenu.kind === "widget"}
        {@const wid = ctxMenu.widgetId}
        {@const targetW = widgets.find((w) => w.id === wid)}
        {#if targetW}
          {@const wDataKind = inferDataKind(targetW.sourceKey, targetW.boardId, targetW.kind)}
          {@const wCompat = compatibleWidgetMeta(wDataKind, targetW.kind)}
          {@const wBadge = DATA_KIND_BADGE[wDataKind]}
          <div
            bind:this={ctxMenuEl}
            class="ctx-menu"
            style="left:{ctxMenu.x}px; top:{ctxMenu.y}px"
            role="menu"
          >
            <div class="ctx-head">
              <span class="ctx-title ell">{targetW.title}</span>
              <span class="dk-pill mono {wBadge.cls}">{wBadge.label}</span>
            </div>
            <div class="ctx-sec">Change Widget Type</div>
            <div class="ctx-types">
              {#each wCompat as m (m.kind)}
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
                openPropertiesDrawer(targetW.id);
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
      {:else}
        {@const cCol = ctxMenu.col}
        {@const cRow = ctxMenu.row}
        <div
          bind:this={ctxMenuEl}
          class="ctx-menu ctx-canvas"
          style="left:{ctxMenu.x}px; top:{ctxMenu.y}px"
          role="menu"
        >
          <div class="ctx-head">
            <span class="ctx-title">Telemetry Grid</span>
            <span class="faint mono">({cCol}, {cRow})</span>
          </div>
          <button
            type="button"
            class="ctx-act"
            onclick={() => {
              openTopicsDrawer();
              ctxMenu = null;
            }}
          ><Icon name="layers" />Add Topic / Open Topics</button>
          <div class="ctx-sep"></div>
          <div class="ctx-sec">Add Layout Container</div>
          <div class="ctx-types">
            {#each WIDGET_META.filter((m) => m.isContainer) as m (m.kind)}
              <button
                type="button"
                class="ctx-type-btn"
                onclick={() => {
                  addWidget({ kind: m.kind, title: m.label, col: cCol, row: cRow });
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
              addPage();
              ctxMenu = null;
            }}
          ><Icon name="plus" />New Page</button>
          {#if selectedWidgetId}
            <button
              type="button"
              class="ctx-act"
              onclick={() => {
                selectedWidgetId = "";
                ctxMenu = null;
              }}
            ><Icon name="x" />Deselect Widget</button>
          {/if}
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
    border-radius: var(--r);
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
    position: relative;
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: flex;
    overflow: hidden;
  }

  /* Floating Overlay Right Drawer (Topics | Properties) — NEVER shifts grid underneath */
  .el-drawer {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    width: min(320px, 92vw);
    z-index: 40;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--glass);
    border-left: 1px solid var(--glass-border-strong);
    box-shadow: -8px 0 28px rgba(0, 0, 0, 0.28);
    transform: translateX(100%);
    visibility: hidden;
    pointer-events: none;
    transition: transform 0.2s cubic-bezier(0.22, 1, 0.36, 1), visibility 0.2s ease;
    overflow: hidden;
  }
  .el-drawer.open {
    transform: translateX(0);
    visibility: visible;
    pointer-events: auto;
  }
  .drawer-hdr {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 8px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex-shrink: 0;
  }
  .drawer-tabs {
    flex: 1;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 3px;
    padding: 2px;
    border-radius: var(--r);
    background: var(--neutral-bg);
    border: 1px solid var(--hairline);
  }
  .drawer-tab {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding: 4px 8px;
    border: none;
    border-radius: 4px;
    background: transparent;
    color: var(--fg-muted);
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    position: relative;
  }
  .drawer-tab:hover {
    color: var(--fg);
  }
  .drawer-tab.on {
    background: var(--glass);
    color: var(--fg);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.14);
  }
  .drawer-sel-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
    flex-shrink: 0;
  }
  .drawer-close {
    flex-shrink: 0;
    font-size: 15px;
    padding: 2px 7px;
  }
  .drawer-pane {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .tree-head {
    padding: 8px;
    border-bottom: 1px solid var(--hairline);
    flex-shrink: 0;
  }
  .tree-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 6px 8px;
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
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg);
    font-size: 11.5px;
    cursor: pointer;
    min-width: 0;
  }
  .tree-items {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 4px 0 0 4px;
  }
  .tree-item-wrap {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .tree-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 5px;
    padding: 4px 6px;
    border-radius: var(--r);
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
    background: var(--inset);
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
    opacity: 0.72;
    font-size: 11px;
    font-weight: 700;
  }
  .tree-item:hover .tree-arm-btn,
  .tree-item.on .tree-arm-btn,
  .tree-arm-btn:focus-visible {
    opacity: 1;
    color: var(--accent);
  }
  .topic-compat-bar {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 4px 6px 5px 10px;
    border-left: 2px solid var(--hairline);
    margin-left: 6px;
  }
  .topic-compat-btn {
    padding: 2px 7px;
    border-radius: 99px;
    border: 1px solid var(--glass-border);
    background: var(--inset);
    color: var(--fg-muted);
    font-size: 10px;
    font-weight: 600;
    cursor: pointer;
  }
  .topic-compat-btn:hover {
    border-color: var(--accent);
    background: var(--accent-tint);
    color: var(--fg);
  }

  /* Data-Kind Type Badges (Scalar / Bool / Text / Pose / Camera / Container) */
  .dk-pill {
    display: inline-flex;
    align-items: center;
    padding: 1px 6px;
    border-radius: 99px;
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.02em;
    border: 1px solid var(--hairline);
    background: var(--neutral-bg);
    color: var(--fg-muted);
    flex-shrink: 0;
  }
  .dk-pill.dk-scalar {
    background: var(--info-bg);
    color: var(--info-fg);
    border-color: transparent;
  }
  .dk-pill.dk-bool {
    background: var(--ok-bg);
    color: var(--ok-fg);
    border-color: transparent;
  }
  .dk-pill.dk-text {
    background: var(--warn-bg);
    color: var(--warn-fg);
    border-color: transparent;
  }
  .dk-pill.dk-pose {
    background: color-mix(in srgb, var(--series-5) 16%, transparent);
    color: var(--series-5);
    border-color: transparent;
  }
  .dk-pill.dk-camera {
    background: var(--accent-tint);
    color: var(--accent-text);
    border-color: transparent;
  }
  .dk-pill.dk-container {
    background: var(--neutral-bg);
    color: var(--fg-muted);
  }

  .el-stage-wrap {
    flex: 1;
    min-height: 0;
    min-width: 0;
    padding: 10px;
    background: var(--bg);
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
    border-radius: var(--r);
    border: 1px dashed var(--glass-border);
    background: color-mix(in srgb, var(--fg) 2%, transparent);
  }
  .snap-cell.drop-hot {
    border: 2px solid var(--accent);
    background: var(--accent-tint-strong);
  }
  .ghost-cell {
    border-radius: var(--r);
    border: 2px dashed var(--accent);
    background: var(--accent-tint);
    pointer-events: none;
    z-index: 5;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .ghost-cell.tree-drop {
    background: var(--accent-tint-strong);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .drop-badge {
    padding: 3px 7px;
    border-radius: 99px;
    background: var(--glass);
    border: 1px solid var(--accent);
    color: var(--fg);
    font-size: 10px;
    max-width: 92%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .w-card {
    position: relative;
    z-index: 2;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--glass);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    user-select: none;
    box-shadow: var(--shadow-lift);
    cursor: grab;
    min-width: 0;
    min-height: 0;
  }
  .w-card:active {
    cursor: grabbing;
  }
  .w-card.w-warn {
    border-color: var(--err);
  }
  .w-card.w-sel {
    border-color: var(--accent);
    box-shadow: 0 0 0 1.5px var(--accent), var(--shadow-lift);
  }
  /* Snappy Zero-Drift Dragging & Resizing: strip ALL transitions for 1:1 pointer tracking */
  .w-card.dragging,
  .w-card.resizing {
    transition: none !important;
    will-change: transform, left, top, width, height;
    z-index: 30;
    box-shadow: 0 14px 32px rgba(0, 0, 0, 0.36), 0 0 0 1.5px var(--accent);
  }
  .w-card.dragging *,
  .w-card.resizing * {
    transition: none !important;
  }
  .w-card.dragging {
    cursor: grabbing;
  }
  .w-card.resizing {
    cursor: nwse-resize;
  }
  .w-head {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 5px 8px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11px;
    color: var(--fg);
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
    color: var(--fg-muted);
    background: var(--neutral-bg);
    border: 1px solid var(--hairline);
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
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: none;
    background: transparent;
    color: var(--fg-faint);
    cursor: pointer;
    padding: 1px 3px;
    font-size: 13px;
    line-height: 1;
    flex-shrink: 0;
    border-radius: 4px;
  }
  .w-btn:hover {
    color: var(--fg);
    background: var(--neutral-bg);
  }
  .w-edit-btn {
    opacity: 0.72;
  }
  .w-card:hover .w-edit-btn,
  .w-card.w-sel .w-edit-btn {
    opacity: 1;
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
    border-radius: var(--r);
    border: 1px solid;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    font-size: clamp(10px, min(32cqh, 5.5cqw), 28px);
    letter-spacing: 0.04em;
    padding: 0 38px 0 10px;
    position: relative;
  }
  .w-banner-acts {
    position: absolute;
    right: 4px;
    top: 50%;
    transform: translateY(-50%);
    display: inline-flex;
    align-items: center;
    gap: 1px;
    color: inherit;
    opacity: 0.75;
  }
  .w-banner-acts .w-btn {
    color: inherit;
  }
  .w-text {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    width: 100%;
    height: 100%;
    text-align: center;
    overflow: hidden;
  }
  .w-text-val {
    font-size: clamp(12px, min(28cqh, 11cqw), 34px);
    font-weight: 600;
    color: var(--fg);
    line-height: 1.25;
    word-break: break-word;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .w-text-unit {
    font-size: clamp(9px, min(14cqh, 8cqw), 14px);
    color: var(--fg-muted);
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
    color: var(--fg);
  }
  .kpi-unit {
    font-size: clamp(9px, min(16cqh, 10cqw), 26px);
    color: var(--fg-muted);
  }
  .w-spark-full {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 4px;
    min-height: 0;
  }
  .w-spark-hdr {
    display: flex;
    align-items: baseline;
    gap: 4px;
    font-size: clamp(11px, min(22cqh, 12cqw), 24px);
    line-height: 1;
    flex-shrink: 0;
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
    background: var(--glass-strong);
    overflow: hidden;
  }
  .w-bar-fill {
    width: 100%;
    height: 100%;
    border-radius: 99px;
    transform-origin: left center;
    will-change: transform;
    transition: none;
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
    background: var(--glass-strong);
    border: 2px solid var(--glass-border-strong);
    flex-shrink: 0;
  }
  .led-orb.on {
    background: radial-gradient(circle at 35% 32%, rgba(255, 255, 255, 0.55) 0%, var(--orb) 48%, color-mix(in srgb, var(--orb) 78%, #000) 100%);
    border-color: rgba(255, 255, 255, 0.65);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--orb) 28%, transparent);
  }
  .led-lbl {
    font-size: clamp(9px, min(16cqh, 10cqw), 24px);
    color: var(--fg);
    letter-spacing: 0.05em;
  }
  .w-toggle {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: clamp(4px, 4cqw, 12px);
    padding: clamp(3px, 8cqh, 14px) clamp(7px, 8cqw, 24px);
    border-radius: 99px;
    border: 1px solid var(--glass-border-strong);
    background: var(--glass-strong);
    color: var(--fg-muted);
    font-size: clamp(9.5px, min(20cqh, 12cqw), 26px);
    cursor: pointer;
    max-width: 100%;
  }
  .w-toggle.on {
    border-color: var(--tog-acc, #10b981);
    background: color-mix(in srgb, var(--tog-acc, #10b981) 24%, transparent);
    color: var(--fg);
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
  .w-sl-acts {
    display: inline-flex;
    align-items: center;
    gap: 1px;
    flex-shrink: 0;
  }
  .w-sl-title {
    font-size: clamp(9.5px, min(22cqh, 11cqw), 14px);
    color: var(--fg);
  }
  .w-sl-val {
    border: 1px solid var(--glass-border);
    background: var(--inset);
    color: var(--fg);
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
    background: var(--inset);
    color: var(--fg);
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
      var(--glass-strong) var(--sl-pct, 50%),
      var(--glass-strong) 100%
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
    background: var(--glass);
    border: 2px solid var(--sl-acc, #a855f7);
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.35);
  }
  .w-sl-bounds {
    display: flex;
    justify-content: space-between;
    font-size: clamp(9px, 10cqh, 13px);
  }
  /* Unbounded SVGs scale cleanly from 1×1 to full-grid with strict paint/layout isolation */
  .w-svg {
    width: 100%;
    height: 100%;
    display: block;
    contain: layout style paint;
  }
  .compass-needle {
    transform-box: view-box;
    transform-origin: 55px 55px;
    will-change: transform;
    transition: none;
  }
  .gauge-arc {
    transition: none;
  }
  .w-field-svg {
    width: 100%;
    height: 100%;
    display: block;
    contain: layout style paint;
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
    flex: 1;
    min-height: 0;
    display: block;
    contain: layout style paint;
  }
  .w-spark-val {
    position: absolute;
    right: 3px;
    top: 1px;
    font-size: clamp(9px, min(28cqh, 16cqw), 15px);
    font-weight: 700;
    background: color-mix(in srgb, var(--glass) 82%, transparent);
    padding: 0 3px;
    border-radius: var(--r);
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
    position: relative;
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
    background: var(--glass-strong);
    overflow: hidden;
  }
  .ci-bar-fill {
    width: 100%;
    height: 100%;
    border-radius: 99px;
    transform-origin: left center;
    will-change: transform;
    transition: none;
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
    background: var(--glass-strong);
    border: 1.5px solid var(--glass-border-strong);
    flex-shrink: 0;
  }
  .ci-metric.large .ci-led-dot {
    width: clamp(18px, 24cqh, 48px);
    height: clamp(18px, 24cqh, 48px);
  }
  .ci-led-dot.on {
    background: radial-gradient(circle at 35% 32%, rgba(255, 255, 255, 0.55) 0%, var(--orb) 52%, color-mix(in srgb, var(--orb) 78%, #000) 100%);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--orb) 30%, transparent);
  }
  .ci-spark {
    width: 100%;
    height: clamp(20px, 26cqh, 64px);
    display: block;
    contain: layout style paint;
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
    background: var(--inset);
    border: 1px solid var(--hairline);
    border-top: 2px solid var(--ci-acc, #38bdf8);
    border-radius: var(--r);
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
    color: var(--fg-muted);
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
    border: 1px solid var(--hairline);
    border-radius: var(--r);
    background: var(--inset);
    overflow: hidden;
    flex-shrink: 0;
  }
  .w-acc-sec.open {
    border-color: var(--glass-border-strong);
  }
  .w-acc-hdr {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 5px 7px;
    border: none;
    background: var(--glass-hover);
    color: var(--fg);
    font-size: 10.5px;
    cursor: pointer;
    text-align: left;
  }
  .w-acc-chev {
    color: var(--fg-muted);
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
    border-bottom: 1px solid var(--hairline);
  }
  .w-tab-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 7px;
    border-radius: 4px;
    border: 1px solid transparent;
    background: var(--inset);
    color: var(--fg-muted);
    font-size: 10px;
    cursor: pointer;
    max-width: 120px;
    flex-shrink: 0;
  }
  .w-tab-btn.on {
    border-color: var(--accent);
    background: var(--accent-tint);
    color: var(--fg);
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
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--inset);
    color: var(--fg);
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
    color: var(--fg-muted);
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
    background: var(--glass-border-strong);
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
    border: 1px solid var(--glass-border);
    border-radius: 4px;
    background: var(--inset);
    color: var(--fg-muted);
    cursor: pointer;
  }

  .w-resize {
    position: absolute;
    right: 2px;
    bottom: 2px;
    width: 12px;
    height: 12px;
    cursor: nwse-resize;
    border-right: 2px solid var(--fg-faint);
    border-bottom: 2px solid var(--fg-faint);
    border-radius: 0 0 3px 0;
    opacity: 0.65;
    z-index: 4;
  }
  .w-resize:hover {
    opacity: 1;
    border-color: var(--accent);
  }

  /* Properties Tab inside Overlay Right Drawer */
  .insp-b {
    padding: 9px 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow-y: auto;
    flex: 1;
    min-height: 0;
  }
  .insp-sel-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border-radius: var(--r);
    background: var(--inset);
    border: 1px solid var(--hairline);
    font-size: 11.5px;
    color: var(--fg);
  }
  .insp-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 8px;
    padding: 24px 18px;
    color: var(--fg-muted);
    font-size: 11.5px;
  }
  .insp-empty b {
    color: var(--fg);
    font-size: 12.5px;
  }
  .p-fld {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 11px;
    color: var(--fg-muted);
    min-width: 0;
  }
  .p-fld-hdr {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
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
    border-radius: var(--r);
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
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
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
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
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
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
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
    background: var(--glass);
    color: var(--fg);
    font-size: 11.5px;
    box-shadow: var(--shadow-lift), 0 8px 24px rgba(0, 0, 0, 0.35);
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
    border-radius: var(--r);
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

  /* Viewport-Clamped Right-Click Context Menu */
  .ctx-menu {
    position: fixed;
    z-index: 90;
    width: 268px;
    max-width: calc(100vw - 20px);
    max-height: calc(100vh - 20px);
    overflow-y: auto;
    padding: 8px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    box-shadow: var(--shadow-lift), 0 12px 32px rgba(0, 0, 0, 0.38);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .ctx-menu.ctx-canvas {
    width: 236px;
  }
  .ctx-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 2px 4px;
  }
  .ctx-title {
    font-size: 11.5px;
    font-weight: 700;
    color: var(--fg);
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
    border-radius: var(--r);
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
    border-radius: var(--r);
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
