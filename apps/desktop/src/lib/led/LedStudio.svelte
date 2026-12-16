<script lang="ts">
  // Pro-Grade FRC / Robotics LED Studio (`Tools -> LED Studio`):
  // - 4 Hardware Layouts: Circular Ring (PCB + glow + index tooltips), Linear Strip (zoomable),
  //   Dual Mirrored Strip (L+R robot rails), and 2D Matrix (W x H).
  // - Multi-Zone Segments: independent effect, colors, speed, tail, reverse, and meter % per range.
  // - 15 Procedural Effects + Gamma 2.2 + RGBW White channels + Live 5-30 Hz Orion board streaming.
  // - Full Pixel Painter (Brush, Eraser, Eyedropper, Bucket Fill, Gradient Fill, Mirror Symmetry,
  //   Shift/Flip/Invert/Clear, Undo/Redo Ctrl+Z/Ctrl+Y, FRC Swatches).
  // - Upgraded Timeline (inline rename, duration, Cut/Linear/Ease, Duplicate/Reorder, Loop/Ping-Pong/Once,
  //   scrubbable playhead, mini pixel-bar thumbnails, Bake Steps 4..24) + JSON I/O + PDLib Code Export.
  import { onDestroy, untrack } from "svelte";
  import { call } from "../api/client";
  import { keepBoardOpen } from "../api/live";
  import { inventory, topic } from "../stores/app.svelte";
  import { nameOf } from "../devices/state";
  import type { BoardView } from "../board/types";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import {
    EFFECTS,
    FRC_SWATCHES,
    applyMasterAndGamma,
    clampByte,
    evalTimelineFrame,
    evalZonesFrame,
    generatePdLibCode,
    lerpPixel,
    type CodeLang,
    type EasingKind,
    type EffectKind,
    type Keyframe,
    type LayoutKind,
    type LedZone,
    type PaintTool,
    type PlaybackMode,
    type RgbaPixel,
    type SavedAnim,
  } from "./ledEngine";

  import LedStates from "./LedStates.svelte";
  import { drawLook, lookText, MIN_PERIOD, onScreen, type Look } from "./ledLook";
  import { followBoardRing, type LiveRingSnapshot } from "./liveRing";

  let { boardId = "" }: { boardId?: string } = $props();

  const LIB_KEY = "atlas.led.studio.library.v1";

  const onlineBoards = $derived(
    inventory().devices.filter((d) => d.presence === "online" && d.identity.state === "running"),
  );

  let selectedBoardId = $state("");
  $effect(() => {
    const cur = untrack(() => selectedBoardId);
    if (boardId && !cur) {
      selectedBoardId = boardId;
    } else if (!cur && onlineBoards.length > 0) {
      selectedBoardId = onlineBoards[0]!.id;
    }
  });
  const activeBoard = $derived(onlineBoards.find((d) => d.id === selectedBoardId) ?? null);
  const activeBoardView = $derived(selectedBoardId ? topic<BoardView>(`board:${selectedBoardId}`) : undefined);

  // The chosen board is kept open: its ring's readings come while the studio is up.
  $effect(() => {
    if (selectedBoardId) return keepBoardOpen(selectedBoardId);
  });

  // Real-time board ring readback ("Live on board") from board_fast.ring_pixels / led.status
  let liveRing = $state<LiveRingSnapshot>({ pixels: null, source: "none", state: null, animating: false });
  $effect(() => {
    const bid = selectedBoardId;
    if (!bid || !activeBoard) {
      liveRing = { pixels: null, source: "none", state: null, animating: false };
      return;
    }
    return followBoardRing(bid, (snap) => {
      liveRing = snap;
    });
  });

  // ---- Board Named Animation Library (`led.animations`, `led.animation.save/delete`, `led.queue`, `led.brightness.set`) ----
  type BoardAnimFrame = { pixels: RgbaPixel[]; duration_ms: number; easing?: string };
  type BoardAnim = {
    name: string;
    kind: "pattern" | "timeline";
    look?: string;
    frames?: BoardAnimFrame[];
    loop?: boolean;
    shipped?: string;
    builtin: boolean;
    default: boolean;
  };
  type LedQueueEntry = {
    animation: string;
    source?: string;
    class?: string;
    priority?: number;
    duration_ms?: number;
  };
  type LedStatusExt = {
    state?: string;
    source?: string;
    class?: string;
    priority?: number;
    brightness_pct?: number;
    waiting?: { state: string; source: string; class?: string; priority?: number }[];
    queue?: LedQueueEntry[];
  };

  let boardAnims = $state<BoardAnim[]>([]);
  let boardAnimSupported = $state(true);
  let boardBrightnessPct = $state(25);
  let boardBrightnessSaving = $state(false);
  let boardLedStatus = $state<LedStatusExt | null>(null);
  let boardAnimBusy = $state<string | null>(null);
  let boardSaveName = $state("custom_pulse");
  let boardSaving = $state(false);

  async function refreshBoardAnimations(bid: string) {
    if (!bid) return;
    try {
      const res = await call<{ brightness_pct?: number; animations?: BoardAnim[] }>("board.led.animations", { id: bid });
      if (bid !== selectedBoardId) return;
      boardAnimSupported = true;
      boardAnims = Array.isArray(res?.animations) ? res.animations : [];
      if (typeof res?.brightness_pct === "number" && Number.isFinite(res.brightness_pct)) {
        boardBrightnessPct = Math.max(5, Math.min(100, Math.round(res.brightness_pct)));
      }
    } catch {
      // Graceful fallback on older firmware without `led.animations`: load `led.states`
      try {
        const legacy = await call<{ name: string; look: string; shipped?: string; default?: boolean }[]>("board.led.states", { id: bid });
        if (bid !== selectedBoardId) return;
        boardAnimSupported = false;
        boardAnims = Array.isArray(legacy)
          ? legacy.map((s) => ({
              name: s.name,
              kind: "pattern" as const,
              look: s.look,
              shipped: s.shipped,
              builtin: true,
              default: s.default !== false,
            }))
          : [];
      } catch {
        if (bid === selectedBoardId) boardAnims = [];
      }
    }
  }

  async function refreshBoardLedStatus(bid: string) {
    if (!bid) return;
    try {
      const st = await call<LedStatusExt>("board.led.status", { id: bid });
      if (bid !== selectedBoardId) return;
      boardLedStatus = st;
      if (typeof st?.brightness_pct === "number" && Number.isFinite(st.brightness_pct)) {
        boardBrightnessPct = Math.max(5, Math.min(100, Math.round(st.brightness_pct)));
      }
    } catch {
      if (bid === selectedBoardId) boardLedStatus = null;
    }
  }

  $effect(() => {
    const bid = selectedBoardId;
    const online = activeBoard !== null;
    boardAnims = [];
    boardLedStatus = null;
    if (!bid || !online) return;
    void refreshBoardAnimations(bid);
    void refreshBoardLedStatus(bid);
    const timer = window.setInterval(() => {
      if (!document.hidden) void refreshBoardLedStatus(bid);
    }, 1500);
    return () => window.clearInterval(timer);
  });

  function sanitizeAnimName(raw: string): string {
    return raw
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9_-]+/g, "_")
      .replace(/^_+|_+$/g, "");
  }

  function buildCurrentAnimationPayload(): { look?: string; frames?: BoardAnimFrame[]; loop?: boolean } {
    if (studioMode === "timeline") {
      const baseFrames: BoardAnimFrame[] = keyframes.map((k) => ({
        pixels: applyMasterAndGamma(k.pixels, masterBrightness, useGamma),
        duration_ms: Math.max(20, Math.round(k.durationMs)),
        easing: k.easing,
      }));
      const frames =
        playbackMode === "pingpong" && baseFrames.length > 2
          ? [...baseFrames, ...baseFrames.slice(1, -1).reverse()]
          : baseFrames;
      return { frames, loop: playbackMode !== "once" };
    }
    const nativeLook = nativeLookForActiveZones();
    if (nativeLook) return { look: nativeLook };
    const isStatic = zones.every((z) => z.effect === "solid" || z.effect === "meter");
    if (isStatic) {
      return {
        frames: [{ pixels: applyMasterAndGamma(previewPixels, masterBrightness, useGamma), duration_ms: 500, easing: "cut" }],
        loop: true,
      };
    }
    const stepCount = 24;
    const baseSpeed = Math.max(0.2, activeZone.speed);
    const cycleSec = Math.max(0.4, Math.min(8, 1 / baseSpeed));
    const frameMs = Math.max(25, Math.round((cycleSec * 1000) / stepCount));
    return {
      frames: Array.from({ length: stepCount }, (_, i) => ({
        pixels: applyMasterAndGamma(evalZonesFrame(zones, (i / stepCount) * cycleSec, ledCount), masterBrightness, useGamma),
        duration_ms: frameMs,
        easing: "linear",
      })),
      loop: true,
    };
  }

  async function saveAnimationToBoard() {
    if (!activeBoard) {
      notice = { tone: "err", text: "Select an online board first to save a named animation." };
      return;
    }
    const slug = sanitizeAnimName(boardSaveName);
    if (!slug) {
      notice = { tone: "err", text: "Enter a valid animation name (letters, numbers, _ or -)." };
      return;
    }
    boardSaveName = slug;
    boardSaving = true;
    try {
      const payload = buildCurrentAnimationPayload();
      await call("board.led.animation.save", { id: activeBoard.id, name: slug, ...payload });
      await refreshBoardAnimations(activeBoard.id);
      notice = {
        tone: "ok",
        text: `Saved "${slug}" to ${nameOf(activeBoard)} — callable by name from any Graph Editor LED Play node.`,
      };
    } catch (e) {
      notice = { tone: "err", text: `Save to board failed: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      boardSaving = false;
    }
  }

  async function triggerBoardAnim(name: string, mode: "replace" | "queue" | "clear" = "replace") {
    if (!activeBoard) return;
    boardAnimBusy = `${mode}:${name}`;
    try {
      if (boardAnimSupported) {
        await call("board.led.queue", {
          id: activeBoard.id,
          animation: name,
          mode,
          priority: 80,
          hold_s: mode === "queue" ? 3 : 0,
          source: "led-studio",
        });
      } else {
        await call("board.led.request", { id: activeBoard.id, state: name });
      }
      await refreshBoardLedStatus(activeBoard.id);
      notice = {
        tone: "ok",
        text:
          mode === "clear"
            ? `Cleared LED queue on ${nameOf(activeBoard)}.`
            : mode === "queue"
              ? `Queued "${name}" on ${nameOf(activeBoard)}.`
              : `Playing "${name}" on ${nameOf(activeBoard)}.`,
      };
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      boardAnimBusy = null;
    }
  }

  async function deleteBoardAnim(anim: BoardAnim) {
    if (!activeBoard) return;
    boardAnimBusy = `del:${anim.name}`;
    try {
      await call("board.led.animation.delete", { id: activeBoard.id, name: anim.name });
      await refreshBoardAnimations(activeBoard.id);
      notice = {
        tone: "ok",
        text: anim.builtin ? `Restored default "${anim.name}".` : `Deleted "${anim.name}" from ${nameOf(activeBoard)}.`,
      };
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      boardAnimBusy = null;
    }
  }

  async function setBoardBrightness(nextPct: number) {
    const clamped = Math.max(5, Math.min(100, Math.round(nextPct)));
    boardBrightnessPct = clamped;
    if (!activeBoard || !boardAnimSupported) return;
    boardBrightnessSaving = true;
    try {
      await call("board.led.brightness.set", { id: activeBoard.id, brightness: clamped });
      await refreshBoardLedStatus(activeBoard.id);
    } catch (e) {
      notice = { tone: "err", text: `Board brightness: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      boardBrightnessSaving = false;
    }
  }

  async function releaseBoardRing() {
    if (!activeBoard) return;
    try {
      await call("board.led.release", { id: activeBoard.id });
      await refreshBoardLedStatus(activeBoard.id);
      notice = { tone: "info", text: `Released LED ring back to ${nameOf(activeBoard)}.` };
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  // Auto-sync `ledCount` when the selected board reports `ring.pixel_count`; the count the board reports is shown
  // as it is, or "—" when it reports none.
  let syncedBoardKey = "";
  $effect(() => {
    const bid = selectedBoardId;
    const reported = activeBoardView?.ring?.pixel_count ?? null;
    const count = bid && reported !== null && reported >= 1 && reported <= 256 ? reported : null;
    ledReported = count;
    if (count !== null) {
      const key = `${bid}:${count}`;
      if (syncedBoardKey !== key) {
        syncedBoardKey = key;
        untrack(() => {
          ledCount = count;
          clampZonesToLedCount(count);
        });
      }
    }
  });
  // The board's brightness reading (0..255) is the starting point.
  $effect(() => {
    const b = activeBoardView?.ring?.brightness;
    if (typeof b === "number") masterBrightness = Math.round((b / 255) * 100);
  });

  let layout = $state<LayoutKind>("ring");
  let ledReported = $state<number | null>(null);
  let ledCount = $state(16);
  let stripZoom = $state<1 | 1.5 | 2>(1);
  let matrixCols = $state(8);
  let matrixRows = $state(4);
  let studioMode = $state<"effect" | "timeline">("effect");
  /** The board's own LED states, in place of the effects and the timeline. */
  let statesMode = $state(false);
  let stateLook = $state.raw<Look | null>(null);
  let masterBrightness = $state(25);
  let useGamma = $state(true);
  let playing = $state(true);
  let liveStream = $state(false);
  let streamHz = $state(15);
  let achievedFps = $state<number | null>(null);
  let sending = $state(false);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let hoveredIdx = $state<number | null>(null);

  // Multi-zone segments
  let nextZoneId = 1;
  const makeZone = (
    name: string,
    start: number,
    end: number,
    effect: EffectKind = "comet",
    primary: RgbaPixel = [229, 72, 77, 0],
    secondary: RgbaPixel = [18, 22, 34, 0],
  ): LedZone => ({
    id: nextZoneId++,
    name,
    start,
    end,
    effect,
    primary,
    secondary,
    speed: 1.2,
    tail: 5,
    reverse: false,
    meterPct: 72,
  });

  let zones = $state<LedZone[]>([makeZone("Full Strip", 0, 15, "comet", [229, 72, 77, 0], [18, 22, 34, 0])]);
  let activeZoneId = $state(1);
  const activeZone = $derived(zones.find((z) => z.id === activeZoneId) ?? zones[0]!);

  function updateActiveZone(patch: Partial<LedZone>) {
    const tid = activeZone.id;
    zones = zones.map((z) => (z.id === tid ? { ...z, ...patch } : z));
  }

  function clampZonesToLedCount(n: number) {
    const last = Math.max(0, n - 1);
    if (zones.length === 1) {
      zones = [{ ...zones[0]!, start: 0, end: last }];
    } else {
      zones = zones.map((z) => ({
        ...z,
        start: Math.max(0, Math.min(last, z.start)),
        end: Math.max(0, Math.min(last, z.end)),
      }));
    }
  }

  function splitIntoTwoZones() {
    const mid = Math.max(1, Math.floor(ledCount / 2));
    const z1 = makeZone("Left / Front", 0, mid - 1, activeZone.effect, [...activeZone.primary], [...activeZone.secondary]);
    const z2 = makeZone("Right / Rear", mid, Math.max(mid, ledCount - 1), "breathe", [37, 99, 235, 0], [10, 16, 36, 0]);
    zones = [z1, z2];
    activeZoneId = z1.id;
    studioMode = "effect";
    notice = { tone: "info", text: `Split ${ledCount} LEDs into 2 independent zones (0–${mid - 1} & ${mid}–${ledCount - 1}).` };
  }

  function addZone() {
    const last = Math.max(0, ledCount - 1);
    const z = makeZone(`Zone ${zones.length + 1}`, Math.floor(last / 2), last, "rainbow", [16, 185, 129, 0], [0, 0, 0, 0]);
    zones = [...zones, z];
    activeZoneId = z.id;
    studioMode = "effect";
  }

  function removeZone(id: number) {
    if (zones.length <= 1) return;
    zones = zones.filter((z) => z.id !== id);
    if (activeZoneId === id) activeZoneId = zones[0]!.id;
  }

  // Paint & Timeline state
  let paintTool = $state<PaintTool>("brush");
  let mirrorPaint = $state(false);
  let painting = $state(false);
  let bakeSteps = $state(8);
  let playbackMode = $state<PlaybackMode>("loop");
  let showCodeModal = $state(false);
  let codeLang = $state<CodeLang>("java");
  let codeCopied = $state(false);

  let nextKfId = 1;
  const blankFrame = (n: number): RgbaPixel[] => Array.from({ length: n }, () => [0, 0, 0, 0]);
  const solidFrame = (n: number, c: RgbaPixel): RgbaPixel[] => Array.from({ length: n }, () => [...c] as RgbaPixel);
  const cloneFrames = (list: Keyframe[]): Keyframe[] =>
    list.map((k) => ({ ...k, pixels: k.pixels.map((p) => [...p] as RgbaPixel) }));

  let keyframes = $state<Keyframe[]>([
    { id: nextKfId++, name: "Crimson Peak", durationMs: 420, easing: "ease", pixels: solidFrame(16, [229, 72, 77, 0]) },
    { id: nextKfId++, name: "Ember Glow", durationMs: 420, easing: "ease", pixels: solidFrame(16, [85, 20, 24, 0]) },
    { id: nextKfId++, name: "White Flash", durationMs: 260, easing: "linear", pixels: solidFrame(16, [255, 220, 195, 160]) },
  ]);
  let activeKfIdx = $state(0);
  let undoStack = $state<Keyframe[][]>([]);
  let redoStack = $state<Keyframe[][]>([]);
  let saveName = $state("Custom Pattern");

  function pushUndo() {
    undoStack = [...undoStack.slice(-29), cloneFrames(keyframes)];
    redoStack = [];
  }

  function undo() {
    if (undoStack.length === 0) return;
    const prev = undoStack[undoStack.length - 1]!;
    redoStack = [...redoStack.slice(-29), cloneFrames(keyframes)];
    undoStack = undoStack.slice(0, -1);
    keyframes = prev;
    activeKfIdx = Math.min(activeKfIdx, Math.max(0, keyframes.length - 1));
    if (!playing && studioMode === "timeline") previewPixels = keyframes[activeKfIdx]!.pixels;
  }

  function redo() {
    if (redoStack.length === 0) return;
    const next = redoStack[redoStack.length - 1]!;
    undoStack = [...undoStack.slice(-29), cloneFrames(keyframes)];
    redoStack = redoStack.slice(0, -1);
    keyframes = next;
    activeKfIdx = Math.min(activeKfIdx, Math.max(0, keyframes.length - 1));
    if (!playing && studioMode === "timeline") previewPixels = keyframes[activeKfIdx]!.pixels;
  }

  const BUILTIN_ANIMS: SavedAnim[] = [
    { id: "bi-comet", name: "Prometheus Comet", mode: "effect", effect: "comet", primary: [229, 72, 77, 0], secondary: [30, 8, 10, 0], speed: 1.4, tail: 6, brightness: 90, builtIn: true },
    { id: "bi-rainbow-wave", name: "Rainbow Wave", mode: "effect", effect: "rainbow_wave", primary: [229, 72, 77, 0], secondary: [0, 0, 0, 0], speed: 1.0, tail: 5, brightness: 85, builtIn: true },
    { id: "bi-fire", name: "Ember Fire", mode: "effect", effect: "fire", primary: [249, 115, 22, 0], secondary: [0, 0, 0, 0], speed: 1.1, tail: 5, brightness: 90, builtIn: true },
    { id: "bi-plasma", name: "Plasma Field", mode: "effect", effect: "plasma", primary: [147, 51, 234, 0], secondary: [6, 182, 212, 0], speed: 1.0, tail: 5, brightness: 85, builtIn: true },
    { id: "bi-meter", name: "Battery / Intake Meter", mode: "effect", effect: "meter", primary: [16, 185, 129, 0], secondary: [15, 23, 42, 0], speed: 1.0, tail: 4, meterPct: 78, brightness: 85, builtIn: true },
    { id: "bi-heartbeat", name: "Status Heartbeat", mode: "effect", effect: "heartbeat", primary: [16, 185, 129, 0], secondary: [6, 24, 18, 0], speed: 1.0, tail: 4, brightness: 85, builtIn: true },
    { id: "bi-scanner", name: "Cylon Scanner", mode: "effect", effect: "scanner", primary: [245, 158, 11, 0], secondary: [18, 12, 4, 0], speed: 1.5, tail: 5, brightness: 85, builtIn: true },
    { id: "bi-alliance", name: "Alliance Split", mode: "effect", effect: "alliance", primary: [220, 38, 38, 0], secondary: [37, 99, 235, 0], speed: 0.7, tail: 4, brightness: 85, builtIn: true },
  ];

  function loadUserLibrary(): SavedAnim[] {
    try {
      const raw = localStorage.getItem(LIB_KEY);
      if (!raw) return [];
      const parsed = JSON.parse(raw);
      return Array.isArray(parsed) ? parsed : [];
    } catch {
      return [];
    }
  }
  let userLibrary = $state<SavedAnim[]>(loadUserLibrary());
  const allLibrary = $derived([...BUILTIN_ANIMS, ...userLibrary]);

  function persistLibrary() {
    try {
      localStorage.setItem(LIB_KEY, JSON.stringify(userLibrary));
    } catch {
      // Ignore quota errors.
    }
  }

  function resizeFrame(px: RgbaPixel[], n: number): RgbaPixel[] {
    return Array.from({ length: n }, (_, i) => (px[i] ? ([...px[i]!] as RgbaPixel) : [0, 0, 0, 0]));
  }

  $effect(() => {
    const n = ledCount;
    const cur = untrack(() => keyframes);
    if (cur.some((k) => k.pixels.length !== n)) {
      keyframes = cur.map((k) => (k.pixels.length === n ? k : { ...k, pixels: resizeFrame(k.pixels, n) }));
    }
  });

  const activeKf = $derived(keyframes[Math.min(activeKfIdx, Math.max(0, keyframes.length - 1))] ?? keyframes[0]!);
  const totalDurationMs = $derived(Math.max(100, keyframes.reduce((s, k) => s + Math.max(20, k.durationMs), 0)));

  let previewPixels = $state<RgbaPixel[]>(solidFrame(16, [229, 72, 77, 0]));
  let playheadMs = $state(0);

  function rgbwToCss(p: RgbaPixel): string {
    const r = Math.min(255, Math.round(p[0] + p[3] * 0.85));
    const g = Math.min(255, Math.round(p[1] + p[3] * 0.82));
    const b = Math.min(255, Math.round(p[2] + p[3] * 0.72));
    return `rgb(${r}, ${g}, ${b})`;
  }

  function toHex(p: RgbaPixel): string {
    return `#${[p[0], p[1], p[2]].map((v) => clampByte(v).toString(16).padStart(2, "0")).join("")}`;
  }

  function parseHex(hex: string, curW: number): RgbaPixel {
    const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex);
    if (!m) return [229, 72, 77, curW];
    return [parseInt(m[1]!, 16), parseInt(m[2]!, 16), parseInt(m[3]!, 16), curW];
  }

  let rafId = 0;
  let startedAt = performance.now();
  let lastStreamPushAt = 0;
  let streamInFlight = false;
  let streamPushStamps: number[] = [];

  /** Try to map a single full-ring procedural effect cleanly to a native Lemnos pattern string. */
  function nativeLookForActiveZones(): string | null {
    if (zones.length !== 1) return null;
    const z = zones[0]!;
    if (z.start !== 0 || z.end < ledCount - 1 || z.reverse) return null;
    if (z.primary[3] > 0 || z.secondary[3] > 0) return null;
    const secLum = z.secondary[0] + z.secondary[1] + z.secondary[2];
    const brightness = Math.max(1, Math.min(255, Math.round((masterBrightness / 100) * 255)));
    const period = Math.max(MIN_PERIOD, Math.round(1000 / Math.max(0.2, z.speed)));
    const colour = toHex(z.primary);
    const second = toHex(z.secondary);
    if (z.effect === "breathe" && secLum < 24) {
      return lookText({ shape: "breathe", colour, second: "#000000", period: Math.round(period * 2), tail: 4, brightness, rest: [] });
    }
    if (z.effect === "comet" && secLum < 24) {
      return lookText({ shape: "comet", colour, second: "#000000", period, tail: Math.max(1, Math.round(z.tail)), brightness, rest: [] });
    }
    if (z.effect === "chase" && secLum < 24) {
      return lookText({ shape: "chase", colour, second: "#000000", period, tail: 4, brightness, rest: [] });
    }
    if (z.effect === "strobe" && secLum < 24) {
      return lookText({ shape: "blink", colour, second: "#000000", period, tail: 4, brightness, rest: [] });
    }
    if (z.effect === "alliance") {
      return lookText({ shape: "halves", colour, second, period, tail: 4, brightness, rest: [] });
    }
    return null;
  }

  /** Apply the full active animation (Timeline frames, native Lemnos look, or baked smooth loop) to the board. */
  async function applyToBoard() {
    if (!activeBoard) {
      notice = { tone: "err", text: "Select an online board first to upload LED frames." };
      return;
    }
    sending = true;
    try {
      if (studioMode === "timeline") {
        if (keyframes.length <= 1) {
          const px = applyMasterAndGamma(keyframes[0]?.pixels ?? previewPixels, masterBrightness, useGamma);
          await call("board.ring.set", { id: activeBoard.id, hold_s: 0, pixels: px });
          notice = {
            tone: "ok",
            text: `Applied ${px.length} RGBW pixels to ${nameOf(activeBoard)} (${masterBrightness}%${useGamma ? " · γ2.2" : ""}).`,
          };
          return;
        }
        const baseFrames = keyframes.map((k) => ({
          pixels: applyMasterAndGamma(k.pixels, masterBrightness, useGamma),
          duration_ms: Math.max(20, Math.round(k.durationMs)),
          easing: k.easing,
        }));
        const frames =
          playbackMode === "pingpong" && baseFrames.length > 2
            ? [...baseFrames, ...baseFrames.slice(1, -1).reverse()]
            : baseFrames;
        try {
          await call("board.ring.set", {
            id: activeBoard.id,
            hold_s: 0,
            frames,
            loop: playbackMode !== "once",
          });
          notice = {
            tone: "ok",
            text: `Applied ${ledCount} RGBW pixels (${frames.length}-frame timeline) to ${nameOf(activeBoard)} (${masterBrightness}%${useGamma ? " · γ2.2" : ""}).`,
          };
          return;
        } catch (err) {
          // Graceful fallback if an older board only supports single static `pixels`
          const px = applyMasterAndGamma(previewPixels, masterBrightness, useGamma);
          await call("board.ring.set", { id: activeBoard.id, hold_s: 0, pixels: px });
          notice = {
            tone: "info",
            text: `Applied ${px.length} RGBW pixels (static fallback — board did not accept frames: ${err instanceof Error ? err.message : String(err)}).`,
          };
          return;
        }
      }

      // Effect mode: static effects (`solid`, `meter`) send exact RGBW pixels; moving effects send native look or smooth baked loop!
      const isStatic = zones.every((z) => z.effect === "solid" || z.effect === "meter");
      if (isStatic) {
        const px = applyMasterAndGamma(previewPixels, masterBrightness, useGamma);
        await call("board.ring.set", { id: activeBoard.id, hold_s: 0, pixels: px });
        notice = {
          tone: "ok",
          text: `Applied ${px.length} RGBW pixels to ${nameOf(activeBoard)} (${masterBrightness}%${useGamma ? " · γ2.2" : ""}).`,
        };
        return;
      }

      const nativeLook = nativeLookForActiveZones();
      if (nativeLook) {
        try {
          await call("board.ring.set", { id: activeBoard.id, hold_s: 0, look: nativeLook });
          notice = {
            tone: "ok",
            text: `Applied ${ledCount} RGBW pixels (${nativeLook}) to ${nameOf(activeBoard)}.`,
          };
          return;
        } catch {
          // Fall through to baked frames / static pixels on older boards
        }
      }

      const stepCount = 24;
      const baseSpeed = Math.max(0.2, activeZone.speed);
      const cycleSec = Math.max(0.4, Math.min(8, 1 / baseSpeed));
      const frameMs = Math.max(25, Math.round((cycleSec * 1000) / stepCount));
      const frames = Array.from({ length: stepCount }, (_, i) => ({
        pixels: applyMasterAndGamma(evalZonesFrame(zones, (i / stepCount) * cycleSec, ledCount), masterBrightness, useGamma),
        duration_ms: frameMs,
        easing: "linear" as const,
      }));
      try {
        await call("board.ring.set", {
          id: activeBoard.id,
          hold_s: 0,
          frames,
          loop: true,
        });
        notice = {
          tone: "ok",
          text: `Applied ${ledCount} RGBW pixels (${frames.length}-frame ${activeZone.effect} animation) to ${nameOf(activeBoard)} (${masterBrightness}%${useGamma ? " · γ2.2" : ""}).`,
        };
      } catch {
        const px = applyMasterAndGamma(previewPixels, masterBrightness, useGamma);
        await call("board.ring.set", { id: activeBoard.id, hold_s: 0, pixels: px });
        notice = {
          tone: "ok",
          text: `Applied ${px.length} RGBW pixels to ${nameOf(activeBoard)} (${masterBrightness}%${useGamma ? " · γ2.2" : ""}).`,
        };
      }
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      sending = false;
    }
  }

  async function pushToBoard(px: RgbaPixel[], quiet = false) {
    if (!activeBoard) {
      if (!quiet) notice = { tone: "err", text: "Select an online board first to upload LED frames." };
      return;
    }
    if (quiet && streamInFlight) return;
    if (quiet) streamInFlight = true;
    else sending = true;
    try {
      await call("board.ring.set", {
        id: activeBoard.id,
        // What a person applies stays until something else is asked for; a stream ends itself when it stops.
        hold_s: quiet ? 60 : 0,
        pixels: applyMasterAndGamma(px, masterBrightness, useGamma),
      });
      if (quiet) {
        const now = performance.now();
        streamPushStamps.push(now);
        while (streamPushStamps.length > 0 && now - streamPushStamps[0]! > 1500) streamPushStamps.shift();
        if (streamPushStamps.length >= 2) {
          const span = (streamPushStamps[streamPushStamps.length - 1]! - streamPushStamps[0]!) / 1000;
          achievedFps = span > 0.1 ? Math.round((streamPushStamps.length - 1) / span) : 0;
        }
      } else {
        notice = {
          tone: "ok",
          text: `Applied ${px.length} RGBW pixels to ${nameOf(activeBoard)} (${masterBrightness}%${useGamma ? " · γ2.2" : ""}).`,
        };
      }
    } catch (e) {
      // A failed push is said, and no rate is kept for it.
      if (quiet) achievedFps = null;
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      if (quiet) streamInFlight = false;
      else sending = false;
    }
  }

  $effect(() => {
    if (!liveStream) {
      streamPushStamps = [];
      achievedFps = null;
    }
  });

  $effect(() => {
    const running = playing;
    const mode = studioMode;
    const states = statesMode;
    cancelAnimationFrame(rafId);
    startedAt = performance.now() - playheadMs;
    if (!running && mode === "timeline" && !states) {
      previewPixels = untrack(() => activeKf.pixels);
      return;
    }
    const tick = (now: number) => {
      const elapsedMs = now - startedAt;
      let frame: RgbaPixel[];
      if (states) {
        frame = stateLook ? onScreen(drawLook(stateLook, ledCount, running ? elapsedMs : 0)) : blankFrame(ledCount);
      } else if (mode === "effect") {
        frame = evalZonesFrame(zones, running ? elapsedMs / 1000 : 0, ledCount);
      } else {
        const ev = evalTimelineFrame(keyframes, elapsedMs, playbackMode);
        frame = ev.frame;
        playheadMs = ev.playheadMs;
        if (ev.done) {
          previewPixels = frame;
          playing = false;
          return;
        }
      }
      previewPixels = frame;
      const minGapMs = Math.max(33, Math.round(1000 / Math.max(5, Math.min(30, streamHz))));
      if (liveStream && !states && activeBoard && now - lastStreamPushAt >= minGapMs) {
        lastStreamPushAt = now;
        void pushToBoard(frame, true);
      }
      if (running || mode === "effect" || states) {
        rafId = requestAnimationFrame(tick);
      }
    };
    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  });

  onDestroy(() => cancelAnimationFrame(rafId));

  function scrubTimeline(ms: number) {
    studioMode = "timeline";
    playing = false;
    playheadMs = ms;
    const ev = evalTimelineFrame(keyframes, ms, "once");
    previewPixels = ev.frame;
  }

  function bakeEffectToTimeline() {
    pushUndo();
    const steps = Math.max(4, Math.min(24, Math.round(bakeSteps)));
    const baseSpeed = Math.max(0.2, activeZone.speed);
    const baked: Keyframe[] = [];
    for (let i = 0; i < steps; i++) {
      baked.push({
        id: nextKfId++,
        name: `${activeZone.effect} #${i + 1}`,
        durationMs: 200,
        easing: "linear",
        pixels: evalZonesFrame(zones, i / (steps * baseSpeed), ledCount),
      });
    }
    keyframes = baked;
    activeKfIdx = 0;
    studioMode = "timeline";
    notice = { tone: "ok", text: `Baked ${steps} keyframes into the timeline.` };
  }

  function pixelsEqual(a: RgbaPixel, b: RgbaPixel): boolean {
    return a[0] === b[0] && a[1] === b[1] && a[2] === b[2] && a[3] === b[3];
  }

  function applyPaintAt(idx: number, recordUndo = false) {
    if (statesMode || idx < 0 || idx >= ledCount) return;
    if (paintTool === "eyedropper") {
      const picked = previewPixels[idx] ?? [0, 0, 0, 0];
      updateActiveZone({ primary: [...picked] });
      paintTool = "brush";
      notice = { tone: "info", text: `Picked pixel #${idx} (${toHex(picked)} W:${picked[3]}).` };
      return;
    }

    if (studioMode !== "timeline") studioMode = "timeline";
    playing = false;
    if (recordUndo) pushUndo();

    const curPx = activeKf.pixels.map((p) => [...p] as RgbaPixel);
    const paintColor: RgbaPixel = paintTool === "eraser" ? [0, 0, 0, 0] : [...activeZone.primary];

    if (paintTool === "gradient") {
      for (let i = 0; i < curPx.length; i++) {
        const u = curPx.length > 1 ? i / (curPx.length - 1) : 0;
        curPx[i] = lerpPixel(activeZone.primary, activeZone.secondary, u);
      }
    } else if (paintTool === "bucket") {
      const targetCol = curPx[idx]!;
      let l = idx;
      while (l > 0 && pixelsEqual(curPx[l - 1]!, targetCol)) l--;
      let r = idx;
      while (r < curPx.length - 1 && pixelsEqual(curPx[r + 1]!, targetCol)) r++;
      for (let i = l; i <= r; i++) curPx[i] = [...paintColor];
    } else {
      curPx[idx] = [...paintColor];
      if (mirrorPaint) {
        const mirrorIdx = ledCount - 1 - idx;
        if (mirrorIdx >= 0 && mirrorIdx < curPx.length) curPx[mirrorIdx] = [...paintColor];
      }
    }

    keyframes = keyframes.map((k, ki) => (ki === activeKfIdx ? { ...k, pixels: curPx } : k));
    previewPixels = curPx;
  }

  function transformActiveFrame(op: "shift-l" | "shift-r" | "flip" | "invert" | "clear" | "fill") {
    if (studioMode !== "timeline") studioMode = "timeline";
    playing = false;
    pushUndo();
    const px = activeKf.pixels.map((p) => [...p] as RgbaPixel);
    let next: RgbaPixel[];
    if (op === "shift-l") next = [...px.slice(1), px[0]!];
    else if (op === "shift-r") next = [px[px.length - 1]!, ...px.slice(0, -1)];
    else if (op === "flip") next = [...px].reverse();
    else if (op === "invert") next = px.map(([r, g, b, w]) => [255 - r, 255 - g, 255 - b, 255 - w]);
    else if (op === "fill") next = solidFrame(ledCount, activeZone.primary);
    else next = blankFrame(ledCount);
    keyframes = keyframes.map((k, ki) => (ki === activeKfIdx ? { ...k, pixels: next } : k));
    previewPixels = next;
  }

  function duplicateKeyframe(idx: number) {
    pushUndo();
    const src = keyframes[idx]!;
    const copy: Keyframe = {
      id: nextKfId++,
      name: `${src.name} copy`,
      durationMs: src.durationMs,
      easing: src.easing,
      pixels: src.pixels.map((p) => [...p] as RgbaPixel),
    };
    keyframes = [...keyframes.slice(0, idx + 1), copy, ...keyframes.slice(idx + 1)];
    activeKfIdx = idx + 1;
  }

  function moveKeyframe(idx: number, delta: -1 | 1) {
    const dest = idx + delta;
    if (dest < 0 || dest >= keyframes.length) return;
    pushUndo();
    const list = [...keyframes];
    const [item] = list.splice(idx, 1);
    list.splice(dest, 0, item!);
    keyframes = list;
    activeKfIdx = dest;
  }

  function deleteKeyframe(idx: number) {
    if (keyframes.length <= 1) return;
    pushUndo();
    keyframes = keyframes.filter((_, i) => i !== idx);
    activeKfIdx = Math.min(activeKfIdx, keyframes.length - 1);
  }

  function saveCurrentAnimation() {
    const trimmed = saveName.trim() || `Pattern ${userLibrary.length + 1}`;
    const item: SavedAnim = {
      id: `user-${Date.now()}`,
      name: trimmed,
      mode: studioMode,
      ledCount,
      layout,
      brightness: masterBrightness,
      gamma: useGamma,
      zones: zones.map((z) => ({ ...z, primary: [...z.primary], secondary: [...z.secondary] })),
      keyframes: studioMode === "timeline" ? cloneFrames(keyframes) : undefined,
      playbackMode,
    };
    userLibrary = [item, ...userLibrary];
    persistLibrary();
    notice = { tone: "ok", text: `Saved "${trimmed}" to LED Studio library.` };
  }

  function loadAnimation(item: SavedAnim) {
    studioMode = item.mode;
    if (item.layout) layout = item.layout;
    if (typeof item.gamma === "boolean") useGamma = item.gamma;
    masterBrightness = item.brightness;
    if (item.playbackMode) playbackMode = item.playbackMode;
    if (item.zones && item.zones.length > 0) {
      zones = item.zones.map((z) => ({
        ...z,
        id: nextZoneId++,
        primary: [...z.primary] as RgbaPixel,
        secondary: [...z.secondary] as RgbaPixel,
      }));
      clampZonesToLedCount(ledCount);
      activeZoneId = zones[0]!.id;
    } else if (item.effect) {
      const z = makeZone(
        "Full Strip",
        0,
        Math.max(0, ledCount - 1),
        item.effect,
        item.primary ? ([...item.primary] as RgbaPixel) : [229, 72, 77, 0],
        item.secondary ? ([...item.secondary] as RgbaPixel) : [0, 0, 0, 0],
      );
      if (typeof item.speed === "number") z.speed = item.speed;
      if (typeof item.tail === "number") z.tail = item.tail;
      if (typeof item.reverse === "boolean") z.reverse = item.reverse;
      if (typeof item.meterPct === "number") z.meterPct = item.meterPct;
      zones = [z];
      activeZoneId = z.id;
    }
    if (item.keyframes && item.keyframes.length > 0) {
      keyframes = item.keyframes.map((k) => ({
        ...k,
        id: nextKfId++,
        easing: (k as Keyframe).easing ?? "linear",
        pixels: resizeFrame(k.pixels, ledCount),
      }));
      activeKfIdx = 0;
    }
    playing = true;
    notice = { tone: "info", text: `Loaded "${item.name}".` };
  }

  function deleteAnimation(id: string) {
    userLibrary = userLibrary.filter((a) => a.id !== id);
    persistLibrary();
  }

  function exportPresetJson() {
    const payload: SavedAnim = {
      id: `export-${Date.now()}`,
      name: saveName.trim() || "atlas-led-preset",
      mode: studioMode,
      ledCount,
      layout,
      brightness: masterBrightness,
      gamma: useGamma,
      zones,
      keyframes: studioMode === "timeline" ? keyframes : undefined,
      playbackMode,
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${payload.name.toLowerCase().replace(/[^a-z0-9_-]+/g, "-")}.led.json`;
    a.click();
    URL.revokeObjectURL(url);
    notice = { tone: "ok", text: `Exported preset JSON (${payload.name}).` };
  }

  async function importPresetJson(ev: Event) {
    const inp = ev.currentTarget as HTMLInputElement;
    const file = inp.files?.[0];
    if (!file) return;
    try {
      const parsed = JSON.parse(await file.text()) as SavedAnim;
      if (!parsed || typeof parsed !== "object" || (parsed.mode !== "effect" && parsed.mode !== "timeline")) {
        throw new Error("Invalid Atlas LED Studio preset JSON.");
      }
      loadAnimation(parsed);
      notice = { tone: "ok", text: `Imported preset "${parsed.name || file.name}".` };
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
    inp.value = "";
  }

  const generatedCode = $derived(
    generatePdLibCode({
      lang: codeLang,
      mode: studioMode,
      ledCount,
      brightness: masterBrightness,
      gamma: useGamma,
      zone: activeZone,
      pixels: previewPixels,
      boardName: activeBoard ? nameOf(activeBoard) : "raze-0",
    }),
  );

  async function copyCodeSnippet() {
    try {
      await navigator.clipboard.writeText(generatedCode);
      codeCopied = true;
      setTimeout(() => (codeCopied = false), 1600);
    } catch {
      notice = { tone: "info", text: "Clipboard unavailable — select and copy directly from the code box." };
    }
  }

  function onKeyDown(ev: KeyboardEvent) {
    const tag = (ev.target as HTMLElement | null)?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    if (ev.key === "Escape" && showCodeModal) {
      showCodeModal = false;
      return;
    }
    if (ev.metaKey || ev.ctrlKey) {
      const k = ev.key.toLowerCase();
      if (k === "z") {
        ev.preventDefault();
        if (ev.shiftKey) redo();
        else undo();
      } else if (k === "y") {
        ev.preventDefault();
        redo();
      }
    }
  }

  const shownPixels = $derived(statesMode ? previewPixels : applyMasterAndGamma(previewPixels, masterBrightness, useGamma));
  const ringCoords = $derived(
    Array.from({ length: ledCount }, (_, i) => {
      const a = (i / ledCount) * Math.PI * 2 - Math.PI / 2;
      const r = 102;
      return { i, x: 140 + Math.cos(a) * r, y: 140 + Math.sin(a) * r };
    }),
  );
  const dualHalf = $derived(Math.max(1, Math.ceil(ledCount / 2)));
  const matrixCells = $derived.by(() => {
    const cols = Math.max(2, Math.min(32, matrixCols));
    const rows = Math.max(2, Math.min(16, matrixRows));
    const total = cols * rows;
    return Array.from({ length: total }, (_, i) => i);
  });
</script>

<svelte:window onkeydown={onKeyDown} onpointerup={() => (painting = false)} />

<main class="main led-page" data-page="led-studio">
  <div class="led-bar">
    <div class="led-title">
      <Icon name="bolt" />
      <b>LED Studio</b>
      <span class="chip neu mono">{ledReported === null ? "—" : ledCount} RGBW</span>
    </div>

    <div class="seg" role="tablist" aria-label="LED Studio mode">
      <button type="button" class:on={!statesMode && studioMode === "effect"} onclick={() => { statesMode = false; studioMode = "effect"; }}>Effects</button>
      <button type="button" class:on={!statesMode && studioMode === "timeline"} onclick={() => { statesMode = false; studioMode = "timeline"; }}>Timeline ({keyframes.length})</button>
      <button type="button" class:on={statesMode} data-led-states-tab onclick={() => { statesMode = true; liveStream = false; playing = true; }}>States</button>
    </div>

    <div class="seg" role="tablist" aria-label="LED layout preview" data-led-layouts>
      <button type="button" class:on={layout === "ring"} onclick={() => (layout = "ring")}>Ring</button>
      <button type="button" class:on={layout === "strip"} onclick={() => (layout = "strip")}>Strip</button>
      <button type="button" class:on={layout === "dual"} onclick={() => (layout = "dual")}>Dual</button>
      <button type="button" class:on={layout === "matrix"} onclick={() => { layout = "matrix"; ledCount = matrixCols * matrixRows; clampZonesToLedCount(ledCount); }}>Matrix</button>
    </div>

    <select class="sel mono" aria-label="Target board" bind:value={selectedBoardId} data-led-board-select>
      {#if onlineBoards.length === 0}
        <option value="">No online boards</option>
      {:else}
        {#each onlineBoards as d (d.id)}
          <option value={d.id}>{nameOf(d)}</option>
        {/each}
      {/if}
    </select>

    <span class="grow"></span>

    {#if !statesMode}
    <label class="stream-chk" title="Continuously stream rendered LED frames to the board over Orion">
      <input type="checkbox" bind:checked={liveStream} disabled={!activeBoard} />
      <span>Stream</span>
      <select class="sel mono hz-sel" aria-label="Live stream rate Hz" bind:value={streamHz}>
        <option value={5}>5 Hz</option>
        <option value={10}>10 Hz</option>
        <option value={15}>15 Hz</option>
        <option value={20}>20 Hz</option>
        <option value={30}>30 Hz</option>
      </select>
      {#if liveStream}
        <span class="chip {achievedFps === null ? 'neu' : 'ok'} mono" data-led-stream-fps>{achievedFps ?? "—"} fps</span>
      {/if}
    </label>

    <button type="button" class="btn sm quiet" data-led-code-btn onclick={() => (showCodeModal = true)}>
      <Icon name="copy" />Copy Code
    </button>
    {/if}
    <button type="button" class="btn sm {playing ? 'quiet' : 'pri'}" onclick={() => (playing = !playing)}>
      <Icon name={playing ? "pause" : "play"} />{playing ? "Pause" : "Play"}
    </button>
    {#if !statesMode}
      <button type="button" class="btn sm pri" disabled={!activeBoard || sending} onclick={() => void applyToBoard()}>
        <Icon name="bolt" />{sending ? "Sending…" : "Apply"}
      </button>
    {/if}
  </div>

  {#if notice}
    <div style="padding:0 12px"><Notice tone={notice.tone} text={notice.text} ondismiss={() => (notice = null)} /></div>
  {/if}

  <div class="led-grid" class:states={statesMode}>
    {#if statesMode}
      <LedStates boardId={selectedBoardId} online={activeBoard !== null} onlook={(look) => (stateLook = look)} />
    {:else}
    <!-- Left Column: Multi-Zone Segments, 15 Effects, RGBW Colors & Hardware Options -->
    <aside class="panel led-side">
      <div class="ph">
        <h2>Zones &amp; Effects</h2>
        <span class="sp"></span>
        <button type="button" class="btn sm quiet" style="height:20px;padding:0 6px" onclick={splitIntoTwoZones} title="Split into 2 independent zones">
          Split 2
        </button>
        <button type="button" class="btn sm quiet" style="height:20px;padding:0 6px" onclick={addZone} title="Add custom segment zone">
          + Zone
        </button>
      </div>
      <div class="side-body">
        <!-- Zone Tabs -->
        <div class="zone-list" data-led-zones>
          {#each zones as z (z.id)}
            <div class="zone-pill" class:on={z.id === activeZone.id}>
              <button type="button" class="zone-sel" onclick={() => { activeZoneId = z.id; studioMode = "effect"; }}>
                <span class="z-sw" style="background:{toHex(z.primary)}"></span>
                <b class="ell">{z.name}</b>
                <span class="mono faint">[{z.start}–{z.end}]</span>
              </button>
              {#if zones.length > 1}
                <button type="button" class="btn sm quiet" style="height:18px;padding:0 4px" onclick={() => removeZone(z.id)}>×</button>
              {/if}
            </div>
          {/each}
        </div>

        {#if zones.length > 1}
          <div class="zone-range mono">
            <label>
              <span>Start</span>
              <input type="number" min="0" max={ledCount - 1} value={activeZone.start} onchange={(e) => updateActiveZone({ start: Math.max(0, Math.min(ledCount - 1, Number((e.currentTarget as HTMLInputElement).value) || 0)) })} />
            </label>
            <label>
              <span>End</span>
              <input type="number" min="0" max={ledCount - 1} value={activeZone.end} onchange={(e) => updateActiveZone({ end: Math.max(0, Math.min(ledCount - 1, Number((e.currentTarget as HTMLInputElement).value) || 0)) })} />
            </label>
          </div>
        {/if}

        <!-- 15 Procedural Effects -->
        <div class="field-lbl">Effects ({EFFECTS.length})</div>
        <div class="fx-grid" data-led-effects>
          {#each EFFECTS as fx (fx.id)}
            <button
              type="button"
              class="btn sm {studioMode === 'effect' && activeZone.effect === fx.id ? 'pri' : 'quiet'}"
              onclick={() => {
                studioMode = "effect";
                updateActiveZone({ effect: fx.id });
                playing = true;
              }}
            >
              {fx.label}
            </button>
          {/each}
        </div>

        <!-- FRC Quick Swatches -->
        <div class="field-lbl">FRC Palette</div>
        <div class="swatch-row">
          {#each FRC_SWATCHES as sw (sw.name)}
            <button
              type="button"
              class="swatch-btn"
              style="background:{sw.hex}"
              title="{sw.name} (Click: Primary · Shift+Click: Secondary)"
              onclick={(e) => {
                if (e.shiftKey) updateActiveZone({ secondary: [...sw.color] });
                else updateActiveZone({ primary: [...sw.color] });
              }}
            ></button>
          {/each}
        </div>

        <!-- Primary & Secondary RGB + White channel -->
        <div class="color-pair">
          <label class="col-pick">
            <span>Primary</span>
            <input type="color" value={toHex(activeZone.primary)} oninput={(e) => updateActiveZone({ primary: parseHex((e.currentTarget as HTMLInputElement).value, activeZone.primary[3]) })} />
            <span class="mono faint">{toHex(activeZone.primary)}</span>
          </label>
          <label class="col-pick">
            <span>Secondary</span>
            <input type="color" value={toHex(activeZone.secondary)} oninput={(e) => updateActiveZone({ secondary: parseHex((e.currentTarget as HTMLInputElement).value, activeZone.secondary[3]) })} />
            <span class="mono faint">{toHex(activeZone.secondary)}</span>
          </label>
        </div>

        <StudioControl label="Primary White (W)" value={activeZone.primary[3]} min={0} max={255} step={1} onchange={(v) => updateActiveZone({ primary: [activeZone.primary[0], activeZone.primary[1], activeZone.primary[2], Math.round(v)] })} />
        <StudioControl label="Secondary White (W)" value={activeZone.secondary[3]} min={0} max={255} step={1} onchange={(v) => updateActiveZone({ secondary: [activeZone.secondary[0], activeZone.secondary[1], activeZone.secondary[2], Math.round(v)] })} />

        <StudioControl label="Master Brightness" value={masterBrightness} min={0} max={100} step={1} unit="%" onchange={(v) => (masterBrightness = Math.round(v))} />
        <StudioControl label="Effect Speed" value={activeZone.speed} min={0.1} max={4} step={0.1} decimals={1} unit="×" onchange={(v) => updateActiveZone({ speed: v })} />
        <StudioControl label="Tail / Spacing" value={activeZone.tail} min={1} max={Math.max(2, ledCount)} step={1} onchange={(v) => updateActiveZone({ tail: Math.round(v) })} />

        {#if activeZone.effect === "meter"}
          <StudioControl label="Meter Fill Level" value={activeZone.meterPct} min={0} max={100} step={1} unit="%" onchange={(v) => updateActiveZone({ meterPct: Math.round(v) })} />
        {/if}

        {#if layout === "matrix"}
          <div class="zone-range mono">
            <label>
              <span>Matrix W</span>
              <input type="number" min="2" max="32" value={matrixCols} onchange={(e) => { matrixCols = Math.max(2, Math.min(32, Number((e.currentTarget as HTMLInputElement).value) || 8)); ledCount = matrixCols * matrixRows; clampZonesToLedCount(ledCount); }} />
            </label>
            <label>
              <span>Matrix H</span>
              <input type="number" min="2" max="16" value={matrixRows} onchange={(e) => { matrixRows = Math.max(2, Math.min(16, Number((e.currentTarget as HTMLInputElement).value) || 4)); ledCount = matrixCols * matrixRows; clampZonesToLedCount(ledCount); }} />
            </label>
          </div>
        {:else}
          <StudioControl
            label="LED Count"
            value={ledCount}
            min={4}
            max={120}
            step={1}
            onchange={(v) => {
              ledCount = Math.max(4, Math.min(120, Math.round(v)));
              clampZonesToLedCount(ledCount);
            }}
          />
        {/if}

        <div class="toggle-row">
          <label class="chk-mini">
            <input type="checkbox" checked={activeZone.reverse} onchange={(e) => updateActiveZone({ reverse: (e.currentTarget as HTMLInputElement).checked })} />
            <span>Reverse</span>
          </label>
          <label class="chk-mini">
            <input type="checkbox" bind:checked={useGamma} />
            <span>Gamma 2.2</span>
          </label>
        </div>

        <div class="bake-row">
          <label class="bake-steps mono" title="Keyframes to sample when baking effect into timeline">
            <span>Steps</span>
            <input type="number" min="4" max="24" bind:value={bakeSteps} />
          </label>
          <button type="button" class="btn sm" style="flex:1" onclick={bakeEffectToTimeline}>
            <Icon name="layers" />Bake → Timeline
          </button>
        </div>
      </div>
    </aside>
    {/if}

    <!-- Center Column: Interactive Stage (4 Layouts + Painter Toolbar) & Upgraded Timeline -->
    <section class="led-center">
      <div class="panel led-stage-panel">
        <div class="ph">
          <h2>
            {#if layout === "ring"}Circular Ring{:else if layout === "strip"}Linear Strip{:else if layout === "dual"}Dual Mirrored Rails{:else}2D Matrix ({matrixCols}×{matrixRows}){/if}
          </h2>
          <span class="chip {liveStream ? 'ok' : 'neu'} mono">{liveStream ? "Streaming live" : statesMode ? "State preview" : "Editor preview"}</span>
          {#if hoveredIdx !== null}
            <span class="chip acc mono">LED #{hoveredIdx} · {toHex(shownPixels[hoveredIdx] ?? [0, 0, 0, 0])}</span>
          {/if}
          <span class="sp"></span>

          {#if !statesMode}
          <!-- Paint Tools Bar -->
          <div class="seg" role="radiogroup" aria-label="Pixel paint tool" data-paint-tools>
            <button type="button" class:on={paintTool === "brush"} onclick={() => (paintTool = "brush")} title="Brush">Brush</button>
            <button type="button" class:on={paintTool === "eraser"} onclick={() => (paintTool = "eraser")} title="Eraser">Erase</button>
            <button type="button" class:on={paintTool === "eyedropper"} onclick={() => (paintTool = "eyedropper")} title="Pick pixel color">Pick</button>
            <button type="button" class:on={paintTool === "bucket"} onclick={() => (paintTool = "bucket")} title="Contiguous bucket fill">Fill</button>
            <button type="button" class:on={paintTool === "gradient"} onclick={() => (paintTool = "gradient")} title="Gradient across strip">Grad</button>
          </div>

          <button type="button" class="btn sm {mirrorPaint ? 'pri' : 'quiet'}" onclick={() => (mirrorPaint = !mirrorPaint)} title="Mirror symmetry painting">
            Mirror
          </button>
          {/if}

          {#if layout === "strip"}
            <div class="seg" role="radiogroup" aria-label="Strip zoom">
              <button type="button" class:on={stripZoom === 1} onclick={() => (stripZoom = 1)}>1×</button>
              <button type="button" class:on={stripZoom === 1.5} onclick={() => (stripZoom = 1.5)}>1.5×</button>
              <button type="button" class:on={stripZoom === 2} onclick={() => (stripZoom = 2)}>2×</button>
            </div>
          {/if}
        </div>

        {#if !statesMode}
        <!-- Frame Transform Strip -->
        <div class="paint-strip">
          <button type="button" class="btn sm quiet" onclick={() => transformActiveFrame("shift-l")} title="Shift pixels left">← Shift</button>
          <button type="button" class="btn sm quiet" onclick={() => transformActiveFrame("shift-r")} title="Shift pixels right">Shift →</button>
          <button type="button" class="btn sm quiet" onclick={() => transformActiveFrame("flip")} title="Reverse pixel order">Flip</button>
          <button type="button" class="btn sm quiet" onclick={() => transformActiveFrame("invert")} title="Invert RGBW channels">Invert</button>
          <button type="button" class="btn sm quiet" onclick={() => transformActiveFrame("fill")} title="Fill frame with Primary">Fill All</button>
          <button type="button" class="btn sm quiet" onclick={() => transformActiveFrame("clear")} title="Clear frame to off">Clear</button>
          <span class="sp"></span>
          <button type="button" class="btn sm quiet" disabled={undoStack.length === 0} onclick={undo} title="Undo (Ctrl+Z)">↶</button>
          <button type="button" class="btn sm quiet" disabled={redoStack.length === 0} onclick={redo} title="Redo (Ctrl+Y)">↷</button>
        </div>
        {/if}

        <div class="led-canvas">
          {#if activeBoard}
            <div class="live-board-card" data-led-live-board>
              <div class="lbc-head">
                <span class="lbc-dot" class:on={liveRing.pixels !== null}></span>
                <b>Live on board</b>
              </div>
              <svg viewBox="0 0 84 84" class="lbc-svg" aria-label="Live board LED ring">
                <circle cx="42" cy="42" r="34" fill="none" stroke="#11161f" stroke-width="11" />
                <circle cx="42" cy="42" r="39.5" fill="none" stroke="rgba(148,163,184,0.22)" stroke-width="0.7" />
                <circle cx="42" cy="42" r="28.5" fill="none" stroke="rgba(148,163,184,0.2)" stroke-width="0.7" />
                {#each Array.from({ length: 16 }, (_, i) => i) as idx (idx)}
                  {@const a = (idx / 16) * Math.PI * 2 - Math.PI / 2}
                  {@const lx = 42 + Math.cos(a) * 34}
                  {@const ly = 42 + Math.sin(a) * 34}
                  {@const srcPx = liveRing.pixels && liveRing.pixels.length > 0 ? liveRing.pixels[Math.floor((idx * liveRing.pixels.length) / 16)] : null}
                  {@const disp = srcPx ? onScreen([srcPx])[0]! : null}
                  {@const fill = disp ? rgbwToCss(disp) : "#1d2432"}
                  <circle cx={lx} cy={ly} r="3.4" {fill} stroke="rgba(255,255,255,0.24)" stroke-width="0.5" />
                {/each}
              </svg>
              <div class="lbc-meta mono">
                {#if liveRing.state}
                  <span>{liveRing.state}{liveRing.animating ? " · anim" : ""}</span>
                {:else if liveRing.pixels}
                  <span>{liveRing.pixels.length} px live</span>
                {:else}
                  <span>No readback</span>
                {/if}
              </div>
              {#if liveRing.state === "custom" && !statesMode}
                <button type="button" class="btn sm quiet lbc-rel" onclick={() => void releaseBoardRing()}>Release</button>
              {/if}
            </div>
          {/if}
          {#if layout === "ring"}
            <svg viewBox="0 0 280 280" class="ring-svg" aria-label="LED Ring Preview">
              <defs>
                <radialGradient id="pcb-bg" cx="50%" cy="50%" r="50%">
                  <stop offset="60%" stop-color="#11161f" />
                  <stop offset="100%" stop-color="#090c12" />
                </radialGradient>
              </defs>
              <!-- Realistic matte dark PCB ring + copper mounting holes & index tick -->
              <circle cx="140" cy="140" r="118" fill="none" stroke="url(#pcb-bg)" stroke-width="34" />
              <circle cx="140" cy="140" r="134" fill="none" stroke="rgba(148,163,184,0.22)" stroke-width="1.2" />
              <circle cx="140" cy="140" r="102" fill="none" stroke="rgba(148,163,184,0.14)" stroke-width="0.8" stroke-dasharray="3 3" />
              <circle cx="140" cy="140" r="70" fill="none" stroke="rgba(148,163,184,0.2)" stroke-width="1.2" />
              <text x="140" y="135" text-anchor="middle" fill="var(--fg-muted)" font-size="11" font-family="monospace">{ledCount} RGBW</text>
              <text x="140" y="151" text-anchor="middle" fill="var(--fg-faint)" font-size="9.5" font-family="monospace">
                {statesMode ? (stateLook?.shape.toUpperCase() ?? "") : studioMode === "effect" ? (zones.length > 1 ? `${zones.length} ZONES` : activeZone.effect.toUpperCase()) : `KF ${activeKfIdx + 1}/${keyframes.length}`}
              </text>
              {#each ringCoords as pt (pt.i)}
                {@const px = shownPixels[pt.i] ?? [0, 0, 0, 0]}
                {@const css = rgbwToCss(px)}
                {@const lit = px[0] + px[1] + px[2] + px[3] > 24}
                <g
                  role="button"
                  tabindex="0"
                  aria-label="LED pixel {pt.i}"
                  onpointerdown={() => { painting = true; applyPaintAt(pt.i, true); }}
                  onpointerenter={() => { hoveredIdx = pt.i; if (painting) applyPaintAt(pt.i, false); }}
                  onpointerleave={() => { if (hoveredIdx === pt.i) hoveredIdx = null; }}
                  onkeydown={(e) => { if (e.key === "Enter" || e.key === " ") applyPaintAt(pt.i, true); }}
                  style="cursor:crosshair"
                >
                  <title>LED #{pt.i} — {toHex(px)} (W:{px[3]})</title>
                  {#if lit}
                    <circle cx={pt.x} cy={pt.y} r="17" fill={css} opacity="0.24" />
                  {/if}
                  <rect x={pt.x - 8} y={pt.y - 8} width="16" height="16" rx="3" fill="#181f2a" stroke="rgba(255,255,255,0.16)" stroke-width="0.9" />
                  <circle cx={pt.x} cy={pt.y} r="6.2" fill={css} stroke={hoveredIdx === pt.i ? "#fff" : "rgba(255,255,255,0.28)"} stroke-width={hoveredIdx === pt.i ? "1.6" : "0.8"} />
                </g>
              {/each}
            </svg>
          {:else if layout === "strip"}
            <div class="strip-scroll">
              <div class="strip-bar" style="gap:{Math.round(4 * stripZoom)}px">
                {#each shownPixels as px, i (i)}
                  {@const css = rgbwToCss(px)}
                  {@const lit = px[0] + px[1] + px[2] + px[3] > 24}
                  <button
                    type="button"
                    class="strip-led"
                    style="width:{Math.round(24 * stripZoom)}px;height:{Math.round(38 * stripZoom)}px;background:{css};box-shadow:{lit ? `0 0 12px ${css}` : 'none'}"
                    title="LED #{i} — {toHex(px)} W:{px[3]}"
                    onpointerdown={() => { painting = true; applyPaintAt(i, true); }}
                    onpointerenter={() => { hoveredIdx = i; if (painting) applyPaintAt(i, false); }}
                    onpointerleave={() => { if (hoveredIdx === i) hoveredIdx = null; }}
                  >
                    <span class="mono">{i}</span>
                  </button>
                {/each}
              </div>
            </div>
          {:else if layout === "dual"}
            <div class="dual-rails">
              <div class="dual-row">
                <span class="dual-lbl mono">LEFT RAIL (0–{dualHalf - 1})</span>
                <div class="strip-bar">
                  {#each shownPixels.slice(0, dualHalf) as px, i (i)}
                    {@const css = rgbwToCss(px)}
                    {@const lit = px[0] + px[1] + px[2] + px[3] > 24}
                    <button
                      type="button"
                      class="strip-led"
                      style="background:{css};box-shadow:{lit ? `0 0 10px ${css}` : 'none'}"
                      title="Left #{i} — {toHex(px)}"
                      onpointerdown={() => { painting = true; applyPaintAt(i, true); }}
                      onpointerenter={() => { hoveredIdx = i; if (painting) applyPaintAt(i, false); }}
                      onpointerleave={() => { if (hoveredIdx === i) hoveredIdx = null; }}
                    ><span class="mono">{i}</span></button>
                  {/each}
                </div>
              </div>
              <div class="dual-row">
                <span class="dual-lbl mono">RIGHT RAIL ({dualHalf}–{ledCount - 1})</span>
                <div class="strip-bar">
                  {#each shownPixels.slice(dualHalf) as px, offset (offset)}
                    {@const idx = dualHalf + offset}
                    {@const css = rgbwToCss(px)}
                    {@const lit = px[0] + px[1] + px[2] + px[3] > 24}
                    <button
                      type="button"
                      class="strip-led"
                      style="background:{css};box-shadow:{lit ? `0 0 10px ${css}` : 'none'}"
                      title="Right #{idx} — {toHex(px)}"
                      onpointerdown={() => { painting = true; applyPaintAt(idx, true); }}
                      onpointerenter={() => { hoveredIdx = idx; if (painting) applyPaintAt(idx, false); }}
                      onpointerleave={() => { if (hoveredIdx === idx) hoveredIdx = null; }}
                    ><span class="mono">{idx}</span></button>
                  {/each}
                </div>
              </div>
            </div>
          {:else}
            <div class="matrix-grid" style="grid-template-columns: repeat({matrixCols}, minmax(18px, 28px));">
              {#each matrixCells as idx (idx)}
                {@const px = shownPixels[idx] ?? [0, 0, 0, 0]}
                {@const css = rgbwToCss(px)}
                {@const lit = px[0] + px[1] + px[2] + px[3] > 24}
                <button
                  type="button"
                  class="mat-led"
                  style="background:{css};box-shadow:{lit ? `0 0 8px ${css}` : 'none'}"
                  title="Pixel #{idx} — {toHex(px)}"
                  onpointerdown={() => { painting = true; applyPaintAt(idx, true); }}
                  onpointerenter={() => { hoveredIdx = idx; if (painting) applyPaintAt(idx, false); }}
                  onpointerleave={() => { if (hoveredIdx === idx) hoveredIdx = null; }}
                ></button>
              {/each}
            </div>
          {/if}
        </div>
      </div>

      {#if boardLedStatus && activeBoard}
        <div class="led-queue-strip mono" data-led-queue-strip>
          <span class="chip ok">{boardLedStatus.state ?? "idle"}</span>
          <span class="faint">owner <b>{boardLedStatus.source ?? "system"}</b></span>
          {#if typeof boardLedStatus.priority === "number"}
            <span class="chip neu">prio {boardLedStatus.priority}</span>
          {/if}
          {#if boardLedStatus.waiting?.length}
            <span class="faint">waiting: {boardLedStatus.waiting.map((w) => `${w.state}(${w.source})`).join(", ")}</span>
          {/if}
          {#if boardLedStatus.queue?.length}
            <span class="chip info">queue ({boardLedStatus.queue.length}): {boardLedStatus.queue.map((q) => q.animation).join(" → ")}</span>
            <button type="button" class="btn sm quiet" style="height:19px;padding:0 6px;font-size:10px" onclick={() => void triggerBoardAnim("idle", "clear")}>Clear Queue</button>
          {/if}
          <span class="sp"></span>
          {#if boardAnimSupported}
            <label class="board-bright-ctl" title="Persisted board-wide LED brightness ceiling (5–100%)">
              <span class="faint">Board Brightness</span>
              <input
                type="range"
                min="5"
                max="100"
                step="5"
                value={boardBrightnessPct}
                disabled={boardBrightnessSaving}
                onchange={(e) => void setBoardBrightness(Number((e.currentTarget as HTMLInputElement).value))}
              />
              <b>{boardBrightnessPct}%</b>
            </label>
          {/if}
        </div>
      {/if}

      {#if !statesMode}
      <!-- Upgraded Keyframe Timeline & Interactive Scrubbable Playhead -->
      <div class="panel led-timeline">
        <div class="ph">
          <h2>Keyframe Timeline</h2>
          <span class="chip neu mono">{playheadMs} / {totalDurationMs} ms</span>
          <span class="sp"></span>
          <div class="seg" role="radiogroup" aria-label="Timeline playback mode">
            <button type="button" class:on={playbackMode === "loop"} onclick={() => (playbackMode = "loop")}>Loop</button>
            <button type="button" class:on={playbackMode === "pingpong"} onclick={() => (playbackMode = "pingpong")}>Ping-Pong</button>
            <button type="button" class:on={playbackMode === "once"} onclick={() => (playbackMode = "once")}>Once</button>
          </div>
          <button
            type="button"
            class="btn sm quiet"
            onclick={() => {
              pushUndo();
              keyframes = [...keyframes, { id: nextKfId++, name: `Frame ${keyframes.length + 1}`, durationMs: 350, easing: "ease", pixels: previewPixels.map((p) => [...p] as RgbaPixel) }];
              activeKfIdx = keyframes.length - 1;
              studioMode = "timeline";
            }}
          >
            <Icon name="plus" />Add Frame
          </button>
        </div>

        <!-- Scrubbable Playhead Bar -->
        <div class="scrub-row">
          <input
            type="range"
            class="scrub-slider"
            aria-label="Timeline playhead"
            min="0"
            max={Math.max(1, totalDurationMs - 1)}
            value={playheadMs}
            oninput={(e) => scrubTimeline(Number((e.currentTarget as HTMLInputElement).value))}
          />
        </div>

        <div class="kf-row">
          {#each keyframes as kf, i (kf.id)}
            <div class="kf-card" class:on={studioMode === "timeline" && activeKfIdx === i}>
              <div class="kf-top">
                <input
                  class="kf-name mono"
                  aria-label="Keyframe name"
                  value={kf.name}
                  onfocus={() => { studioMode = "timeline"; activeKfIdx = i; }}
                  onchange={(e) => {
                    const val = (e.currentTarget as HTMLInputElement).value;
                    keyframes = keyframes.map((item, idx) => (idx === i ? { ...item, name: val } : item));
                  }}
                />
                <div class="kf-acts">
                  <button type="button" class="btn sm quiet" style="height:17px;padding:0 4px" disabled={i === 0} title="Move left" onclick={() => moveKeyframe(i, -1)}>◀</button>
                  <button type="button" class="btn sm quiet" style="height:17px;padding:0 4px" disabled={i === keyframes.length - 1} title="Move right" onclick={() => moveKeyframe(i, 1)}>▶</button>
                  <button type="button" class="btn sm quiet" style="height:17px;padding:0 4px" title="Duplicate keyframe" onclick={() => duplicateKeyframe(i)}>⧉</button>
                  {#if keyframes.length > 1}
                    <button type="button" class="btn sm quiet" style="height:17px;padding:0 4px" title="Delete keyframe" onclick={() => deleteKeyframe(i)}>×</button>
                  {/if}
                </div>
              </div>

              <!-- Miniature Pixel-Bar Thumbnail -->
              <button
                type="button"
                class="kf-thumb"
                title="Select keyframe {kf.name}"
                onclick={() => { studioMode = "timeline"; activeKfIdx = i; playing = false; previewPixels = kf.pixels; }}
              >
                {#each kf.pixels.slice(0, 32) as px, pi (pi)}
                  <span style="background:{rgbwToCss(px)}"></span>
                {/each}
              </button>

              <div class="kf-meta">
                <input
                  class="kf-ms mono"
                  type="number"
                  min="40"
                  max="10000"
                  step="50"
                  aria-label="Duration ms"
                  value={kf.durationMs}
                  onchange={(e) => {
                    const v = Math.max(40, Number((e.currentTarget as HTMLInputElement).value) || 300);
                    keyframes = keyframes.map((item, idx) => (idx === i ? { ...item, durationMs: v } : item));
                  }}
                />
                <span class="faint mono">ms</span>
                <select
                  class="kf-ease mono"
                  aria-label="Keyframe easing"
                  value={kf.easing}
                  onchange={(e) => {
                    const easing = (e.currentTarget as HTMLSelectElement).value as EasingKind;
                    keyframes = keyframes.map((item, idx) => (idx === i ? { ...item, easing } : item));
                  }}
                >
                  <option value="cut">Cut</option>
                  <option value="linear">Linear</option>
                  <option value="ease">Ease</option>
                </select>
              </div>
            </div>
          {/each}
        </div>
      </div>
      {/if}
    </section>

    {#if !statesMode}
    <!-- Right Column: Board Named Animations (Graph-Callable Library) + Local Presets -->
    <aside class="panel led-lib">
      <div class="ph">
        <h2>Board Animations</h2>
        <span class="chip neu mono">{boardAnims.length}</span>
        <span class="sp"></span>
        <button type="button" class="btn sm quiet" style="height:20px;padding:0 6px" onclick={exportPresetJson} title="Export active preset JSON">
          <Icon name="download" />JSON
        </button>
        <label class="btn sm quiet" style="height:20px;padding:0 6px;cursor:pointer" title="Import preset JSON">
          <Icon name="upload" />Import
          <input type="file" accept=".json" style="display:none" onchange={importPresetJson} />
        </label>
      </div>
      <div class="lib-body">
        <!-- Save to Board by Name (callable from any Graph Editor LED Play node) -->
        <div class="board-save-card" data-led-save-board-card>
          <div class="field-lbl">Save to Board by Name</div>
          <div class="save-row">
            <input class="inp mono" placeholder="animation_name" bind:value={boardSaveName} data-led-board-anim-name />
            <button
              type="button"
              class="btn sm pri"
              data-led-save-board
              disabled={!activeBoard || boardSaving || !boardAnimSupported}
              onclick={() => void saveAnimationToBoard()}
            >
              {boardSaving ? "Saving…" : "Save"}
            </button>
          </div>
          <div class="faint" style="font-size:10px;line-height:1.35">
            Callable by name from any Graph Editor <b>LED Play</b> node (<code>eidos:led.play</code>).
          </div>
        </div>

        <!-- Shipped & Custom Named Animations on Selected Board -->
        {#if boardAnims.length > 0}
          <div class="lib-list" data-led-board-anims>
            {#each boardAnims as anim (anim.name)}
              {@const isShowing = boardLedStatus?.state === anim.name}
              <div class="board-anim-row" class:active={isShowing} data-board-anim={anim.name}>
                <div class="bar-top">
                  <b class="mono ell">{anim.name}</b>
                  {#if isShowing}<span class="chip ok" style="font-size:9px;padding:0 4px">Live</span>{/if}
                  <span class="chip neu" style="font-size:9px;padding:0 4px">{anim.builtin ? (anim.default ? "shipped" : "edited") : anim.kind}</span>
                </div>
                <div class="bar-acts">
                  <button
                    type="button"
                    class="btn sm quiet"
                    style="height:19px;padding:0 6px;font-size:10px"
                    disabled={!activeBoard || boardAnimBusy !== null}
                    onclick={() => void triggerBoardAnim(anim.name, "replace")}
                  >
                    Play
                  </button>
                  {#if boardAnimSupported}
                    <button
                      type="button"
                      class="btn sm quiet"
                      style="height:19px;padding:0 6px;font-size:10px"
                      disabled={!activeBoard || boardAnimBusy !== null}
                      onclick={() => void triggerBoardAnim(anim.name, "queue")}
                    >
                      Queue
                    </button>
                    {#if !anim.builtin || !anim.default}
                      <button
                        type="button"
                        class="btn sm quiet"
                        style="height:19px;padding:0 5px;font-size:10px"
                        disabled={!activeBoard || boardAnimBusy !== null}
                        title={anim.builtin ? "Restore shipped default" : "Delete custom animation"}
                        onclick={() => void deleteBoardAnim(anim)}
                      >
                        {anim.builtin ? "Reset" : "×"}
                      </button>
                    {/if}
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        {/if}

        <div class="field-lbl" style="margin-top:4px">Studio Presets ({allLibrary.length})</div>
        <div class="save-row">
          <input class="inp" placeholder="Local preset…" bind:value={saveName} />
          <button type="button" class="btn sm" onclick={saveCurrentAnimation}>Keep</button>
        </div>
        <div class="lib-list">
          {#each allLibrary as item (item.id)}
            <div class="lib-item">
              <button type="button" class="lib-load" onclick={() => loadAnimation(item)}>
                <span class="lib-swatch" style="background:{item.primary ? toHex(item.primary) : item.zones?.[0] ? toHex(item.zones[0].primary) : '#e5484d'}"></span>
                <div class="lib-txt">
                  <b class="ell">{item.name}</b>
                  <span class="faint mono">{item.mode === "effect" ? (item.zones && item.zones.length > 1 ? `${item.zones.length} zones` : item.effect ?? "effect") : `${item.keyframes?.length ?? 0} frames`}</span>
                </div>
              </button>
              {#if !item.builtIn}
                <button type="button" class="btn sm quiet" style="height:22px;padding:0 5px" onclick={() => deleteAnimation(item.id)}>×</button>
              {/if}
            </div>
          {/each}
        </div>
      </div>
    </aside>
    {/if}
  </div>

  <!-- Copy PDLib Code Modal (Java / C++20 / Python / Rust) -->
  {#if showCodeModal}
    <div
      class="code-modal-bg"
      role="dialog"
      aria-modal="true"
      aria-label="Copy PDLib LED Code"
      tabindex="-1"
      onclick={(e) => { if (e.target === e.currentTarget) showCodeModal = false; }}
      onkeydown={(e) => { if (e.key === "Escape") showCodeModal = false; }}
    >
      <div class="code-modal">
        <div class="ph">
          <h2>Copy PDLib LED Code</h2>
          <span class="sp"></span>
          <div class="seg" role="tablist" aria-label="PDLib language">
            <button type="button" class:on={codeLang === "java"} onclick={() => (codeLang = "java")}>Java</button>
            <button type="button" class:on={codeLang === "cpp"} onclick={() => (codeLang = "cpp")}>C++20</button>
            <button type="button" class:on={codeLang === "python"} onclick={() => (codeLang = "python")}>Python</button>
            <button type="button" class:on={codeLang === "rust"} onclick={() => (codeLang = "rust")}>Rust</button>
          </div>
          <button type="button" class="btn sm pri" onclick={copyCodeSnippet}>
            <Icon name={codeCopied ? "check" : "copy"} />{codeCopied ? "Copied!" : "Copy"}
          </button>
          <button type="button" class="btn sm quiet" onclick={() => (showCodeModal = false)}>Close</button>
        </div>
        <pre class="code-pre mono" data-led-code-output>{generatedCode}</pre>
      </div>
    </div>
  {/if}
</main>

<style>
  .led-page { display: flex; flex-direction: column; height: 100%; min-height: 0; gap: 8px; padding: 10px 12px; overflow: hidden; }
  .led-bar { display: flex; align-items: center; gap: 7px; flex-wrap: wrap; min-height: 36px; }
  .led-title { display: inline-flex; align-items: center; gap: 6px; font-size: 13.5px; }
  .stream-chk { display: inline-flex; align-items: center; gap: 5px; font-size: 11px; color: var(--fg-muted); }
  .hz-sel { height: 22px; font-size: 10.5px; padding: 0 4px; }
  .led-grid { display: grid; grid-template-columns: 286px minmax(0, 1fr) 268px; gap: 8px; flex: 1; min-height: 0; overflow: hidden; }
  .led-queue-strip { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; padding: 6px 10px; border-radius: var(--r); border: 1px solid var(--glass-border); background: var(--glass); font-size: 10.5px; }
  .board-bright-ctl { display: inline-flex; align-items: center; gap: 6px; font-size: 10.5px; }
  .board-bright-ctl input[type="range"] { width: 84px; accent-color: var(--accent); cursor: pointer; }
  .board-save-card { display: flex; flex-direction: column; gap: 5px; padding: 7px 8px; border-radius: var(--r); border: 1px solid var(--accent); background: var(--accent-tint); }
  .board-anim-row { display: flex; flex-direction: column; gap: 4px; padding: 5px 7px; border: 1px solid var(--glass-border); border-radius: var(--r); background: var(--inset); }
  .board-anim-row.active { border-color: var(--ok); background: color-mix(in srgb, var(--ok) 10%, var(--inset)); }
  .bar-top { display: flex; align-items: center; gap: 5px; font-size: 11px; min-width: 0; }
  .bar-acts { display: flex; align-items: center; gap: 4px; }
  .led-grid.states { grid-template-columns: 286px minmax(0, 1fr); }
  @media (max-width: 1120px) { .led-grid { grid-template-columns: 256px minmax(0, 1fr); } .led-lib { display: none; } }
  @media (max-width: 780px) { .led-grid { grid-template-columns: minmax(0, 1fr); overflow-y: auto; } }
  .led-side, .led-lib { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  .side-body, .lib-body { padding: 9px 10px; display: flex; flex-direction: column; gap: 8px; overflow-y: auto; min-height: 0; flex: 1; }
  .field-lbl { font-size: 10px; font-weight: 600; text-transform: uppercase; letter-spacing: 0.04em; color: var(--fg-faint); }
  .zone-list { display: flex; flex-direction: column; gap: 4px; }
  .zone-pill { display: flex; align-items: center; gap: 4px; padding: 3px 5px; border: 1px solid var(--border); border-radius: var(--r); background: var(--inset); }
  .zone-pill.on { border-color: var(--accent); background: var(--accent-tint); }
  .zone-sel { flex: 1; min-width: 0; display: flex; align-items: center; gap: 6px; background: none; border: none; color: var(--fg); font-size: 11px; cursor: pointer; text-align: left; }
  .z-sw { width: 10px; height: 10px; border-radius: 50%; flex: none; }
  .zone-range { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px; }
  .zone-range label { display: flex; flex-direction: column; gap: 2px; font-size: 10px; color: var(--fg-faint); }
  .zone-range input { height: 24px; padding: 0 6px; border: 1px solid var(--border); border-radius: var(--r); background: var(--inset); color: var(--fg); }
  .fx-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 4px; }
  .swatch-row { display: grid; grid-template-columns: repeat(8, minmax(0, 1fr)); gap: 4px; }
  .swatch-btn { height: 20px; border-radius: 4px; border: 1px solid rgba(255,255,255,0.22); cursor: pointer; padding: 0; }
  .swatch-btn:hover { transform: scale(1.08); }
  .color-pair { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px; }
  .col-pick { display: flex; flex-direction: column; gap: 3px; font-size: 10.5px; color: var(--fg-muted); }
  .col-pick input[type="color"] { width: 100%; height: 24px; border: 1px solid var(--glass-border); border-radius: var(--r); background: var(--inset); padding: 2px; cursor: pointer; }
  .toggle-row { display: flex; align-items: center; gap: 12px; }
  .chk-mini { display: inline-flex; align-items: center; gap: 5px; font-size: 11px; color: var(--fg-muted); cursor: pointer; }
  .bake-row { display: flex; align-items: center; gap: 6px; }
  .bake-steps { display: inline-flex; align-items: center; gap: 4px; font-size: 10.5px; color: var(--fg-muted); }
  .bake-steps input { width: 46px; height: 24px; padding: 0 5px; border: 1px solid var(--glass-border); border-radius: var(--r); background: var(--inset); color: var(--fg); }

  .led-center { display: flex; flex-direction: column; gap: 8px; min-height: 0; min-width: 0; }
  .led-stage-panel { flex: 1; display: flex; flex-direction: column; min-height: 0; }
  .paint-strip { display: flex; align-items: center; gap: 4px; flex-wrap: wrap; padding: 4px 10px; border-bottom: 1px solid var(--hairline); background: var(--inset); }
  .led-canvas { position: relative; flex: 1; display: flex; align-items: center; justify-content: center; padding: 12px; min-height: 210px; background: radial-gradient(circle at center, rgba(229,72,77,0.06), transparent 68%); overflow: auto; }
  .live-board-card { position: absolute; top: 10px; right: 10px; z-index: 3; display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 7px 9px; border-radius: 6px; background: var(--glass); border: 1px solid var(--glass-border-strong); box-shadow: 0 6px 20px rgba(0, 0, 0, 0.14); min-width: 108px; }
  .lbc-head { display: inline-flex; align-items: center; gap: 5px; font-size: 10.5px; color: var(--fg); }
  .lbc-dot { width: 6px; height: 6px; border-radius: 50%; background: var(--fg-faint); }
  .lbc-dot.on { background: var(--ok); box-shadow: 0 0 6px var(--ok); }
  .lbc-svg { width: 72px; height: 72px; }
  .lbc-meta { font-size: 9.5px; color: var(--fg-faint); text-align: center; }
  .lbc-rel { height: 19px; padding: 0 7px; font-size: 10px; width: 100%; }
  .ring-svg { width: min(280px, 100%); height: auto; max-height: 280px; }
  .strip-scroll { width: 100%; overflow-x: auto; padding: 12px 4px; display: flex; justify-content: center; }
  .strip-bar { display: flex; flex-wrap: nowrap; gap: 4px; align-items: center; padding: 8px; border-radius: var(--r); border: 1px solid var(--glass-border); background: #0d1118; }
  .strip-led { width: 24px; height: 38px; border-radius: 4px; border: 1px solid rgba(255,255,255,0.2); cursor: crosshair; display: flex; align-items: flex-end; justify-content: center; padding-bottom: 2px; font-size: 8.5px; color: rgba(255,255,255,0.72); flex: none; }
  .dual-rails { display: flex; flex-direction: column; gap: 12px; width: 100%; max-width: 100%; overflow-x: auto; align-items: center; }
  .dual-row { display: flex; flex-direction: column; gap: 4px; align-items: center; max-width: 100%; }
  .dual-lbl { font-size: 10px; color: var(--fg-faint); }
  .matrix-grid { display: grid; gap: 4px; padding: 10px; border-radius: var(--r); border: 1px solid var(--glass-border); background: #0d1118; }
  .mat-led { aspect-ratio: 1; border-radius: 4px; border: 1px solid rgba(255,255,255,0.18); cursor: crosshair; padding: 0; }

  .led-timeline { flex: none; display: flex; flex-direction: column; max-height: 196px; }
  .scrub-row { padding: 4px 10px 0; }
  .scrub-slider { width: 100%; accent-color: var(--accent); cursor: pointer; }
  .kf-row { display: flex; gap: 6px; padding: 6px 10px 8px; overflow-x: auto; }
  .kf-card { display: flex; flex-direction: column; gap: 5px; min-width: 158px; padding: 6px 7px; border: 1px solid var(--glass-border); border-radius: var(--r); background: var(--inset); flex: none; }
  .kf-card.on { border-color: var(--accent); background: var(--accent-tint); }
  .kf-top { display: flex; align-items: center; gap: 4px; }
  .kf-name { flex: 1; min-width: 0; height: 20px; padding: 0 4px; border: 1px solid transparent; border-radius: 3px; background: transparent; color: var(--fg); font-size: 11px; font-weight: 600; }
  .kf-name:focus { border-color: var(--accent); background: var(--inset); outline: none; }
  .kf-acts { display: inline-flex; gap: 2px; flex: none; }
  .kf-thumb { display: flex; height: 12px; width: 100%; border-radius: 3px; overflow: hidden; border: 1px solid var(--glass-border); padding: 0; cursor: pointer; background: #0b0e14; }
  .kf-thumb span { flex: 1; height: 100%; }
  .kf-meta { display: flex; align-items: center; gap: 4px; font-size: 10px; }
  .kf-ms { width: 52px; height: 20px; padding: 0 4px; border: 1px solid var(--glass-border); border-radius: 4px; background: var(--inset); color: var(--fg); font-size: 10px; }
  .kf-ease { height: 20px; padding: 0 3px; border: 1px solid var(--glass-border); border-radius: 4px; background: var(--inset); color: var(--fg); font-size: 10px; flex: 1; }

  .save-row { display: flex; gap: 5px; }
  .save-row .inp { flex: 1; min-width: 0; height: 26px; font-size: 11.5px; }
  .lib-list { display: flex; flex-direction: column; gap: 5px; }
  .lib-item { display: flex; align-items: center; gap: 4px; padding: 4px; border: 1px solid var(--glass-border); border-radius: var(--r); background: var(--inset); }
  .lib-load { flex: 1; min-width: 0; display: flex; align-items: center; gap: 7px; background: none; border: none; color: var(--fg); text-align: left; cursor: pointer; padding: 2px; }
  .lib-swatch { width: 14px; height: 14px; border-radius: 4px; flex: none; border: 1px solid rgba(255,255,255,0.2); }
  .lib-txt { display: flex; flex-direction: column; min-width: 0; font-size: 11px; }
  .lib-txt span { font-size: 9.5px; }

  .code-modal-bg { position: fixed; inset: 0; z-index: 90; background: rgba(6, 9, 14, 0.72); backdrop-filter: blur(4px); display: flex; align-items: center; justify-content: center; padding: 16px; }
  .code-modal { width: min(680px, 100%); max-height: 85vh; display: flex; flex-direction: column; background: var(--glass); border: 1px solid var(--glass-border-strong); border-radius: var(--r); overflow: hidden; box-shadow: 0 20px 50px rgba(0, 0, 0, 0.5); }
  .code-pre { margin: 0; padding: 14px; overflow: auto; font-size: 12px; line-height: 1.5; background: var(--inset); color: var(--fg); }
</style>
