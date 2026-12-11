<script lang="ts">
  // Styx / Orion / MJPEG Live Cameras & Dynamic ISP Studio:
  // - Zero invented controls: when no cameras exist, shows a clean "No cameras detected" state.
  // - Queries real `styx.list`, `styx.modes`, `styx.controls` with exact JSON `{"camera":"<id>"}`.
  // - Renders 100% dynamic standard + device controls & real sensor modes reported by Styx.
  // - Native direct MJPEG streaming (`:1181`/`:1182` for PhotonVision and `:5800/stream?topic=...`
  //   for HeliOS) with automatic zero-delay fallback to `board.camera.frame` + live MB/s & Mbps HUD.
  // - Unmistakable rotating chevron indicators on all collapsible accordion groups.
  import { camShown, camText } from "./camUnits";
  import { untrack } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import { CamSets, controlSpan, flagAsOption } from "./camControlSets.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import HelpTip from "../ui/HelpTip.svelte";
  import ActivePipelinesBar, { type ResultTab } from "./ActivePipelinesBar.svelte";
  import MlOverlay from "./MlOverlay.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import type { BoardAction, BoardCamera } from "../board/types";
  import { cameraTitle } from "../board/types";
  import {
    directMjpegUrl,
    fetchLoopbackStreamStats,
    filterRealCameras,
    openPopoutStream,
    resolveMjpegUrl,
    styxListEntries,
    startCameraStream,
  } from "./cameraStream";

  let {
    boardId,
    online = true,
    cameras = [],
    actions = [],
    appUrl = null,
    onNavigate,
  }: {
    boardId: string;
    online?: boolean;
    cameras?: BoardCamera[];
    actions?: BoardAction[];
    appUrl?: string | null;
    onNavigate?: (ws: ResultTab) => void;
  } = $props();

  let selectedCamId = $state("");
  let paused = $state(false);
  let showMlOverlay = $state(true);
  let camSrc = $state<string | null>(null);
  let frozenSrc = $state<string | null>(null);
  let camImgEl = $state<HTMLImageElement | null>(null);
  let streamNonce = $state(0);
  let savingSnapshot = $state(false);
  let camStatus = $state<"waiting" | "live" | "error">("waiting");
  let streamFps = $state(0);
  // Capture to screen, from the preview's own capture time (Styx SPV1 v2); null when the board does not say.
  let latencyMs = $state<number | null>(null);
  let frameBytes = $state(0);
  let bytesPerSec = $state(0);
  let styxPreviewStats = $state<{
    bytesPerSec?: number;
    mbps?: number;
    avgFrameBytes?: number;
    achievedFps?: number;
    encodeUs?: number;
    viewers?: number;
  } | null>(null);
  let naturalRes = $state("");
  let directFailedFor = $state("");
  let usingDirectMjpeg = $state(false);

  // Live Stream Preview Settings (`styx.set_preview` contract: fps_milli 1..=120000, max_width 16..=1920, quality 1..=100)
  // null = not read from the board yet (or the read failed): shown as "—". 0 = Uncapped.
  let previewFpsCap = $state<number | null>(null);
  let previewMaxWidth = $state<number | null>(null);
  let previewQuality = $state(75);

  type StyxMode = {
    index: number;
    width: number | null;
    height: number | null;
    max_fps_milli: number;
    bits?: number;
    format: string;
    current: boolean;
    label: string;
  };

  type StyxStandardControl = {
    name: string;
    label: string;
    controlType: "enum" | "flag" | "range" | "text";
    wireKind: "bool" | "int" | "float" | "text";
    /** undefined when the board reported no value for it. */
    value: number | boolean | string | undefined;
    auto: boolean;
    supportsAuto: boolean;
    defaultValue?: number | boolean | string;
    defaultAuto?: boolean;
    unit: string;
    min?: number;
    max?: number;
    step: number;
    options?: string[];
    range_text?: string;
    access: string;
  };

  type StyxDeviceControl = {
    id: number;
    name: string;
    kind: "menu" | "range" | "bool";
    min?: number;
    max?: number;
    step: number;
    /** undefined when the board reported no value for it. */
    value: number | boolean | undefined;
    defaultValue?: number | boolean;
    menu?: { value: number; label: string }[];
  };

  let styxModes = $state<StyxMode[]>([]);
  let styxStandardControls = $state<StyxStandardControl[]>([]);
  let styxDeviceControls = $state<StyxDeviceControl[]>([]);
  let styxLoaded = $state(false);
  let styxLoading = $state(false);
  let styxLoadedFor = "";
  let resettingAll = $state(false);

  const DUPLICATE_PREVIEW_NAMES = new Set([
    "preview_fps_milli",
    "preview_max_width",
    "preview_quality",
    "preview.fps_milli",
    "preview.max_width",
    "preview.quality",
  ]);

  function isDuplicatePreviewControl(name: string): boolean {
    const lo = name.trim().toLowerCase();
    return DUPLICATE_PREVIEW_NAMES.has(lo) || lo.startsWith("preview.");
  }

  function isTestPatternControl(name: string): boolean {
    const lo = name.trim().toLowerCase();
    return lo.includes("test_pattern") || lo.includes("test pattern");
  }

  function extractControlScalar(raw: unknown): number | boolean | string | undefined {
    if (raw === null || raw === undefined) return undefined;
    if (typeof raw === "object") {
      const o = raw as Record<string, unknown>;
      if (o.value !== undefined && o.value !== null) {
        return extractControlScalar(o.value);
      }
      return undefined;
    }
    if (typeof raw === "number" || typeof raw === "boolean" || typeof raw === "string") {
      return raw;
    }
    return undefined;
  }

  function toFiniteNumber(v: unknown): number | undefined {
    if (typeof v === "number" && Number.isFinite(v)) return v;
    if (typeof v === "string" && v.trim() !== "") {
      const n = Number(v.trim());
      if (Number.isFinite(n)) return n;
    }
    return undefined;
  }

  function parseRangeText(rangeText?: string): {
    options?: string[];
    min?: number;
    max?: number;
    hasFloat?: boolean;
  } {
    if (!rangeText) return {};
    const trimmed = rangeText.trim();
    if (!trimmed) return {};
    if (trimmed.includes("|")) {
      const parts = trimmed
        .split("|")
        .map((s) => s.trim())
        .filter((s) => s.length > 0);
      if (parts.length >= 2) return { options: parts };
    }
    const m = /^(-?\d+(?:\.\d+)?)\s*\.\.=?\s*(-?\d+(?:\.\d+)?)$/.exec(trimmed);
    if (m && m[1] !== undefined && m[2] !== undefined) {
      const a = Number(m[1]);
      const b = Number(m[2]);
      if (Number.isFinite(a) && Number.isFinite(b) && a <= b) {
        return {
          min: a,
          max: b,
          hasFloat: m[1].includes(".") || m[2].includes("."),
        };
      }
    }
    return {};
  }

  function computeStep(min?: number, max?: number, hasFloat?: boolean): number {
    if (min === undefined || max === undefined) return 1;
    const span = Math.abs(max - min);
    if (span <= 0) return 1;
    if (span <= 2) return 0.05;
    if (span <= 6) return 0.1;
    if (span <= 20) return hasFloat ? 0.1 : 0.5;
    if (span <= 40) return 0.5;
    if (span <= 250) return 1;
    if (span <= 5000) return 10;
    return 50;
  }

  function decimalsForStep(step: number): number {
    if (step < 0.1) return 2;
    if (step < 1) return 1;
    return 0;
  }

  function canResetStandard(ctl: StyxStandardControl): boolean {
    if (ctl.access === "ro") return false;
    if (ctl.defaultAuto === true) return !ctl.auto;
    if (ctl.defaultValue !== undefined) {
      if (ctl.auto) return true;
      if (typeof ctl.value === "number" && typeof ctl.defaultValue === "number") {
        return Math.abs(ctl.value - ctl.defaultValue) > 1e-6;
      }
      return ctl.value !== ctl.defaultValue;
    }
    return false;
  }

  function canResetDevice(dctl: StyxDeviceControl): boolean {
    if (dctl.defaultValue === undefined) return false;
    if (typeof dctl.value === "number" && typeof dctl.defaultValue === "number") {
      return Math.abs(dctl.value - dctl.defaultValue) > 1e-6;
    }
    return dctl.value !== dctl.defaultValue;
  }

  type IspGroupKey = "exposure" | "color" | "orientation" | "tuning";

  function classifyStandardControl(name: string): IspGroupKey {
    const lo = name.trim().toLowerCase();
    // 1. Color & White Balance (check red_gain / blue_gain before generic "gain")
    if (
      lo.includes("white_balance") ||
      lo.includes("awb") ||
      lo.includes("wb_") ||
      lo.includes("red_gain") ||
      lo.includes("blue_gain") ||
      lo.includes("colour") ||
      lo.includes("color") ||
      lo.includes("saturation") ||
      lo.includes("hue") ||
      lo.includes("tint") ||
      lo.includes("temp")
    ) {
      return "color";
    }
    // 2. Orientation & Geometry
    if (
      lo.includes("v_flip") ||
      lo.includes("h_flip") ||
      lo.includes("flip") ||
      lo.includes("mirror") ||
      lo.includes("rotate") ||
      lo.includes("rotation") ||
      lo.includes("crop") ||
      lo.includes("roi") ||
      lo.includes("binning")
    ) {
      return "orientation";
    }
    // 3. Exposure & Gain
    if (
      lo.includes("exposure") ||
      lo.includes("gain") ||
      lo.includes("iso") ||
      lo.includes("shutter") ||
      /(^|[_\-\s])ev($|[_\-\s])/.test(lo) ||
      lo.includes("ae_") ||
      lo.includes("metering") ||
      lo.includes("flicker") ||
      lo.includes("frame_duration") ||
      lo.includes("fps")
    ) {
      return "exposure";
    }
    // 4. Image Tuning (brightness, contrast, sharpness, denoise, noise, gamma, hdr, backlight, tone, and others)
    return "tuning";
  }

  const ispStandardControls = $derived(
    styxStandardControls.filter((c) => !isTestPatternControl(c.name)),
  );
  const exposureGainControls = $derived(
    ispStandardControls.filter((c) => classifyStandardControl(c.name) === "exposure"),
  );
  const colorWbControls = $derived(
    ispStandardControls.filter((c) => classifyStandardControl(c.name) === "color"),
  );
  const orientationGeomControls = $derived(
    ispStandardControls.filter((c) => classifyStandardControl(c.name) === "orientation"),
  );
  const imageTuningControls = $derived(
    ispStandardControls.filter((c) => classifyStandardControl(c.name) === "tuning"),
  );
  const ispDeviceControls = $derived(
    styxDeviceControls.filter((d) => !isTestPatternControl(d.name)),
  );
  const diagStandardControls = $derived(
    styxStandardControls.filter((c) => isTestPatternControl(c.name)),
  );
  const diagDeviceControls = $derived(
    styxDeviceControls.filter((d) => isTestPatternControl(d.name)),
  );
  const modifiedIspCount = $derived(
    ispStandardControls.filter(canResetStandard).length +
      ispDeviceControls.filter(canResetDevice).length,
  );
  const anyIspHasDefault = $derived(
    ispStandardControls.some(
      (c) => c.access !== "ro" && (c.defaultAuto !== undefined || c.defaultValue !== undefined),
    ) || ispDeviceControls.some((d) => d.defaultValue !== undefined),
  );

  // The mode the board reports as current (null: none reported). Recording as the board reports it (null: unknown).
  let activeModeIndex = $state<number | null>(null);
  let recording = $state<boolean | null>(null);
  /** Why the Styx controls could not be read (empty when they were read or not yet asked). */
  let styxReadError = $state("");
  let note = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  /** The camera controls' sets: what the camera last confirmed, the newest set of each, and failures. */
  const camSets = new CamSets();

  // Defense-in-depth: exclude non-camera topics (e.g. `lemnos.lights.values`) from camera selectors & streams.
  const realCameras = $derived(filterRealCameras(cameras));

  // The page opens on the first real camera: Styx's first (the list puts them first), else a PhotonVision stream,
  // else whatever frames the board publishes.
  const activeCamera = $derived(
    realCameras.find((c) => c.id === selectedCamId) ??
      realCameras.find((c) => (c.kind === "topic" && c.styx) || c.kind === "http") ??
      realCameras[0] ??
      null,
  );
  // The Styx camera is the one Styx's listing names for this preview (`styx.cameras`), never a guess from a name.
  const styxCamera = $derived(activeCamera?.kind === "topic" ? (activeCamera.styx ?? null) : null);
  const styxTargetId = $derived(styxCamera?.camera ?? "");

  const isStyxTopic = $derived(styxCamera !== null);
  const hasStyxControls = $derived(isStyxTopic);
  const hasStyxModes = $derived(isStyxTopic);
  const previewActionName = $derived(isStyxTopic ? "styx.set_preview" : "");
  const hasStyxPreview = $derived(previewActionName.length > 0 && activeCamera !== null);
  const hasStyxRecord = $derived(isStyxTopic);

  let resolvedLoopbackUrl = $state<string | null>(null);
  let resolvedLoopbackKey = $state("");

  const syncDirectUrl = $derived(
    !paused && online && activeCamera ? directMjpegUrl(activeCamera, appUrl) : null,
  );
  const loopbackLookupKey = $derived(
    !paused && online && activeCamera && !syncDirectUrl && activeCamera.kind === "topic" && activeCamera.topic
      ? `${boardId}|${activeCamera.id}|${activeCamera.topic}|${activeCamera.field}`
      : "",
  );

  $effect(() => {
    const key = loopbackLookupKey;
    if (!key) {
      resolvedLoopbackUrl = null;
      resolvedLoopbackKey = "";
      return;
    }
    const cam = untrack(() => activeCamera);
    const bid = untrack(() => boardId);
    let alive = true;
    void resolveMjpegUrl(bid, cam).then((url) => {
      if (!alive) return;
      resolvedLoopbackUrl = url;
      resolvedLoopbackKey = key;
    });
    return () => {
      alive = false;
    };
  });

  const candidateMjpeg = $derived(
    syncDirectUrl ?? (resolvedLoopbackKey === loopbackLookupKey ? resolvedLoopbackUrl : null),
  );
  const awaitingLoopbackResolve = $derived(
    Boolean(loopbackLookupKey) && resolvedLoopbackKey !== loopbackLookupKey,
  );
  const mjpegKey = $derived(
    activeCamera ? `${boardId}|${activeCamera.id}|${candidateMjpeg ?? ""}` : "",
  );
  // Direct MJPEG only when uncapped; a camera with no Styx preview has no cap to read, so it is not held back.
  const useDirectNow = $derived(
    Boolean(candidateMjpeg) &&
      directFailedFor !== mjpegKey &&
      (previewFpsCap === 0 || (previewFpsCap === null && !hasStyxPreview)),
  );
  const isLoopbackMjpeg = $derived(
    Boolean(usingDirectMjpeg && candidateMjpeg?.startsWith("http://127.0.0.1:")),
  );

  // Poll lightweight zero-image stats (2 Hz) while streaming over local loopback MJPEG so live FPS,
  // SPV1 capture latency, bandwidth, and dynamic rotation dimensions stay updated without base64 IPC.
  $effect(() => {
    const active = isLoopbackMjpeg && !paused && online;
    const cam = activeCamera;
    const bid = boardId;
    if (!active || !cam || !bid) return;
    let alive = true;
    const pollStats = () => {
      void fetchLoopbackStreamStats(bid, cam).then((st) => {
        if (!alive || !st) return;
        streamFps = Number.isFinite(st.fps) ? Math.round(st.fps) : 0;
        frameBytes = Number.isFinite(st.bytes) ? st.bytes : 0;
        bytesPerSec = Number.isFinite(st.bytes_per_sec) ? st.bytes_per_sec : 0;
        latencyMs = st.latency_ms !== null && Number.isFinite(st.latency_ms) ? st.latency_ms : null;
        if (st.width > 0 && st.height > 0) naturalRes = `${st.width}×${st.height}`;
        const flowing = st.active && st.fps > 0;
        camStatus = flowing ? "live" : "waiting";
        if (flowing) lastFrameAt = performance.now();
      });
    };
    pollStats();
    const timer = window.setInterval(pollStats, 500);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  // A stream with no frame for this long is shown as waiting (the Field3D tracking uses the same window).
  const LIVE_STALE_MS = 2500;
  // Time of the last frame that was live (not reactive).
  let lastFrameAt = 0;

  /** The live readings of a stream that has stopped: nothing is left on screen from it. */
  function clearLiveReadings() {
    camStatus = "waiting";
    streamFps = 0;
    latencyMs = null;
    frameBytes = 0;
    bytesPerSec = 0;
  }

  // A stream that goes silent drops back to waiting. A direct MJPEG keeps its connection, so only the readings go.
  $effect(() => {
    if (!activeCamKey) return;
    const timer = window.setInterval(() => {
      if (camStatus !== "live" || lastFrameAt === 0) return;
      if (performance.now() - lastFrameAt <= LIVE_STALE_MS) return;
      lastFrameAt = 0;
      clearLiveReadings();
      if (!usingDirectMjpeg) camSrc = null;
    }, 500);
    return () => clearInterval(timer);
  });

  const activeCamKey = $derived(
    activeCamera
      ? `${boardId}|${activeCamera.id}|${activeCamera.kind === "http" ? activeCamera.url : activeCamera.topic}|${previewFpsCap}|${useDirectNow ? "direct" : "poll"}|${streamNonce}`
      : "",
  );
  const displaySrc = $derived(paused ? frozenSrc : camSrc);

  // Format bandwidth cleanly as MB/s + Mbps (preferring live Styx 560386af telemetry when available)
  // The board's own figures when it reports them (a zero is a zero); else the stream's measured ones.
  const effectiveBytesPerSec = $derived(
    styxPreviewStats?.bytesPerSec !== undefined ? styxPreviewStats.bytesPerSec : bytesPerSec,
  );
  const effectiveMbps = $derived(
    styxPreviewStats?.mbps !== undefined ? styxPreviewStats.mbps : (effectiveBytesPerSec * 8) / 1_000_000,
  );
  const effectiveFps = $derived(
    styxPreviewStats?.achievedFps !== undefined ? Math.round(styxPreviewStats.achievedFps) : streamFps,
  );
  const effectiveFrameBytes = $derived(
    styxPreviewStats?.avgFrameBytes !== undefined ? styxPreviewStats.avgFrameBytes : frameBytes,
  );
  const bandwidthText = $derived.by(() => {
    if (effectiveBytesPerSec <= 0) return "";
    const mbPerSec = effectiveBytesPerSec / 1_048_576;
    const mbps = effectiveMbps;
    return `${mbPerSec >= 10 ? mbPerSec.toFixed(1) : mbPerSec.toFixed(2)} MB/s · ${mbps >= 10 ? mbps.toFixed(1) : mbps.toFixed(2)} Mbps`;
  });

  async function fetchStyxStats(bid: string, target: string): Promise<void> {
    try {
      const raw = await call<string>("board.action", { id: bid, action: "styx.list" });
      if (bid !== boardId || target !== styxTargetId) return;
      const match: any = styxListEntries(tryJson(raw)).find((entry: any) => entry?.id === target) ?? null;
      if (!match || typeof match !== "object") {
        styxPreviewStats = null;
        recording = null;
        return;
      }
      recording = typeof match.recording === "boolean" ? match.recording : null;
      const bps =
        typeof match.preview_bytes_per_sec === "number" && Number.isFinite(match.preview_bytes_per_sec)
          ? match.preview_bytes_per_sec
          : undefined;
      const mbps =
        typeof match.preview_mbps === "number" && Number.isFinite(match.preview_mbps)
          ? match.preview_mbps
          : undefined;
      const avgB =
        typeof match.preview_avg_frame_bytes === "number" && Number.isFinite(match.preview_avg_frame_bytes)
          ? match.preview_avg_frame_bytes
          : undefined;
      const fps =
        typeof match.preview_achieved_fps === "number" && Number.isFinite(match.preview_achieved_fps)
          ? match.preview_achieved_fps
          : undefined;
      const encUs =
        typeof match.preview_encode_us === "number" && Number.isFinite(match.preview_encode_us)
          ? match.preview_encode_us
          : undefined;
      const viewers =
        typeof match.preview_viewers === "number" && Number.isFinite(match.preview_viewers)
          ? match.preview_viewers
          : undefined;
      styxPreviewStats =
        bps !== undefined || mbps !== undefined || fps !== undefined || avgB !== undefined
          ? { bytesPerSec: bps, mbps, avgFrameBytes: avgB, achievedFps: fps, encodeUs: encUs, viewers }
          : null;
    } catch {
      // Optional live stats poll: a failed read leaves no numbers on screen.
      styxPreviewStats = null;
      recording = null;
    }
  }

  // Poll `styx.list` every 1000 ms (1 s) when Styx is active so live `preview_bytes_per_sec`,
  // `preview_mbps`, `preview_achieved_fps`, `preview_avg_frame_bytes`, `preview_encode_us`,
  // and `preview_viewers` react immediately even during zero-copy direct MJPEG streaming!
  $effect(() => {
    const bid = boardId;
    const target = styxTargetId;
    const isOnline = online;
    const active = styxLoaded || isStyxTopic;
    // Paused, nothing moves: the fps and rate figures stop with the picture.
    if (!bid || !target || !isOnline || !active || paused) {
      styxPreviewStats = null;
      return;
    }
    let alive = true;
    const tick = () => {
      if (!alive) return;
      void fetchStyxStats(bid, target);
    };
    tick();
    const timer = window.setInterval(tick, 1000);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  // Live video transport: prefer native browser MJPEG (zero-copy full FPS on Raze #1 & #2),
  // automatically falling back to zero-delay `startCameraStream` on error or when FPS cap is active.
  $effect(() => {
    const key = activeCamKey;
    const isOnline = online;
    const isPaused = paused;
    const direct = useDirectNow;
    const directUrl = candidateMjpeg;
    const cap = previewFpsCap;
    const waitingResolve = awaitingLoopbackResolve && cap === 0;
    if (!isOnline || !key || isPaused || waitingResolve) {
      usingDirectMjpeg = false;
      if (isPaused) {
        // Detach live MJPEG URL immediately so the browser closes the TCP stream on Pause.
        camSrc = null;
      }
      if (!isOnline) {
        camSrc = null;
        naturalRes = "";
      }
      if (!isOnline || isPaused) clearLiveReadings();
      return;
    }
    const cam = untrack(() => activeCamera);
    const bid = untrack(() => boardId);
    if (!cam || !bid) return;

    if (direct && directUrl) {
      usingDirectMjpeg = true;
      const sep = directUrl.includes("?") ? "&" : "?";
      camSrc = streamNonce > 0 ? `${directUrl}${sep}_t=${streamNonce}` : directUrl;
      camStatus = "waiting";
      // One frame's size, read once in the background: the bytes of a frame, not a rate (no fps is assumed).
      void call<{ bytes?: number } | null>(
        "board.camera.frame",
        cam.kind === "http" ? { id: bid, url: cam.url } : { id: bid, topic: cam.topic, field: cam.field },
      )
        .then((res) => {
          if (res?.bytes && res.bytes > 0) frameBytes = res.bytes;
        })
        .catch(() => {});
      return () => {
        usingDirectMjpeg = false;
      };
    }

    usingDirectMjpeg = false;
    // Unknown or uncapped: no artificial gap between frames.
    const intervalMs = cap === null || cap === 0 ? 0 : Math.max(4, Math.round(1000 / cap));
    return startCameraStream(
      bid,
      cam,
      (u) => {
        camSrc = u.src || null;
        streamFps = u.fps;
        latencyMs = u.latencyMs;
        frameBytes = u.bytes;
        bytesPerSec = u.bytesPerSec;
        camStatus = u.status;
        if (u.status === "live") lastFrameAt = performance.now();
      },
      { intervalMs },
    );
  });

  function tryJson(raw: string): any {
    try {
      return JSON.parse(raw);
    } catch {
      return null;
    }
  }

  function humanizeName(name: string): string {
    return name
      .replace(/[_-]+/g, " ")
      .replace(/\b\w/g, (ch) => ch.toUpperCase());
  }

  // Query real Styx camera id, modes, and controls using exact JSON `{"camera":"<id>"}`.
  $effect(() => {
    const cam = activeCamera;
    const isOnline = online;
    const camKey = cam ? `${boardId}|${cam.id}|${styxTargetId}` : "";
    if (!isOnline || !boardId || !cam || styxLoadedFor === camKey) return;
    const mayHaveStyx = untrack(() => hasStyxControls || hasStyxModes || hasStyxPreview);
    if (!mayHaveStyx) {
      styxModes = [];
      activeModeIndex = null;
      styxStandardControls = [];
      styxDeviceControls = [];
      styxLoaded = false;
      return;
    }
    styxLoadedFor = camKey;
    styxLoading = true;
    styxReadError = "";
    recording = null;
    const prevAct = untrack(() => previewActionName);
    const targetId = untrack(() => styxTargetId);

    void (async () => {
      try {
        const camArg = JSON.stringify({ camera: targetId });

        // 1. Live preview config (nothing shown from the last camera until this camera's own answer)
        if (prevAct) {
          previewFpsCap = null;
          previewMaxWidth = null;
          try {
            const raw = await call<string>("board.action", {
              id: boardId,
              action: prevAct,
              args: camArg,
            });
            const parsed = tryJson(raw);
            if (parsed && typeof parsed === "object") {
              if (typeof parsed.fps_milli === "number" && Number.isFinite(parsed.fps_milli)) {
                const fps = Math.round(parsed.fps_milli / 1000);
                previewFpsCap = fps >= 120 ? 0 : fps;
              }
              if (typeof parsed.max_width === "number" && Number.isFinite(parsed.max_width)) {
                previewMaxWidth = parsed.max_width;
              }
              if (typeof parsed.quality === "number") {
                previewQuality = Math.max(1, Math.min(100, Math.round(parsed.quality)));
              }
            }
          } catch {
            // Optional preview state query
          }
        }

        // 2. Real sensor modes (`styx.modes`)
        try {
          const raw = await call<string>("board.action", {
            id: boardId,
            action: "styx.modes",
            args: camArg,
          });
          const parsed = tryJson(raw);
          const rawModes: any[] = Array.isArray(parsed)
            ? parsed
            : Array.isArray(parsed?.modes)
              ? parsed.modes
              : [];
          const mapped: StyxMode[] = rawModes.map((m, idx) => {
            const width = m.width === undefined || m.width === null || !Number.isFinite(Number(m.width)) ? null : Number(m.width);
            const height = m.height === undefined || m.height === null || !Number.isFinite(Number(m.height)) ? null : Number(m.height);
            const maxFpsMilli = Number(m.max_fps_milli ?? (m.fps ? m.fps * 1000 : 0));
            const fpsText = maxFpsMilli > 0 ? `${(maxFpsMilli / 1000).toFixed(maxFpsMilli % 1000 === 0 ? 0 : 1)} FPS` : "";
            const fmt = String(m.format ?? "");
            const bits = typeof m.bits === "number" ? `${m.bits}-bit` : "";
            const label =
              typeof m === "string"
                ? m
                : `${width ?? "—"}×${height ?? "—"}${fpsText ? ` @ ${fpsText}` : ""}${fmt ? ` (${fmt}${bits ? ` ${bits}` : ""})` : ""}`;
            return {
              index: typeof m.index === "number" ? m.index : idx,
              width,
              height,
              max_fps_milli: maxFpsMilli,
              bits: typeof m.bits === "number" ? m.bits : undefined,
              format: fmt,
              current: Boolean(m.current),
              label,
            };
          });
          styxModes = mapped;
          // The mode the board says is current; none is selected when it says none.
          const cur = mapped.find((m) => m.current);
          activeModeIndex = cur ? cur.index : null;
        } catch (e) {
          styxModes = [];
          activeModeIndex = null;
          styxReadError = e instanceof Error ? e.message : String(e);
        }

        // 3. Real Styx standard + device controls (`styx.controls`)
        try {
          const raw = await call<string>("board.action", {
            id: boardId,
            action: "styx.controls",
            args: camArg,
          });
          const parsed = tryJson(raw);
          const stdList: StyxStandardControl[] = [];
          const devList: StyxDeviceControl[] = [];

          if (parsed && Array.isArray(parsed.standard)) {
            for (const c of parsed.standard) {
              const name = String(c.name ?? "").trim();
              if (!name || isDuplicatePreviewControl(name)) continue;

              const valObj = c.value;
              const valKind =
                valObj && typeof valObj === "object"
                  ? String(valObj.kind ?? "").toLowerCase()
                  : "";
              const defObj = c.default;
              const defKind =
                defObj && typeof defObj === "object"
                  ? String(defObj.kind ?? "").toLowerCase()
                  : "";
              const effObj = c.effective;
              const effKind =
                effObj && typeof effObj === "object"
                  ? String(effObj.kind ?? "").toLowerCase()
                  : "";
              const rangeKind =
                c.range && typeof c.range === "object"
                  ? String(c.range.kind ?? "").toLowerCase()
                  : "";

              const rangeText = typeof c.range_text === "string" ? c.range_text : undefined;
              const parsedRange = parseRangeText(rangeText);

              // The span the current mode allows (`effective`) before the sensor's whole `range` (camControlSets).
              const { min, max } = controlSpan(c, parsedRange);
              const options = parsedRange.options;
              const explicitInt =
                valKind === "int" || defKind === "int" || effKind === "int" || rangeKind === "int";
              const explicitFloat =
                valKind === "float" || defKind === "float" || effKind === "float" || rangeKind === "float";
              const rawStep =
                typeof c.step === "number" && Number.isFinite(c.step) && c.step > 0
                  ? c.step
                  : computeStep(min, max, explicitFloat || (!explicitInt && parsedRange.hasFloat));
              const step = explicitInt ? Math.max(1, Math.round(rawStep)) : rawStep;

              const valScalar = extractControlScalar(valObj);
              const effScalar = extractControlScalar(effObj);
              const defScalar = extractControlScalar(defObj);

              // Auto is what the board holds (`value.kind`). Styx's `auto: true` is also on controls whose value is
              // text or a flag (brightness, contrast, saturation, sharpness, flicker on Raze #2, 2026-12-05), and
              // Styx never answers an auto set on those, so it neither makes a control auto nor offers Auto there.
              const isAuto = valKind === "auto";
              const defaultAuto =
                defKind === "auto"
                  ? true
                  : defObj !== undefined && defObj !== null
                    ? false
                    : undefined;

              let controlType: StyxStandardControl["controlType"];
              if (options && options.length >= 2) {
                controlType = "enum";
              } else if (
                valKind === "flag" ||
                valKind === "bool" ||
                defKind === "flag" ||
                defKind === "bool" ||
                rangeKind === "bool" ||
                typeof valScalar === "boolean" ||
                typeof defScalar === "boolean"
              ) {
                controlType = "flag";
              } else if (
                (min !== undefined && max !== undefined) ||
                valKind === "auto" ||
                valKind === "manual" ||
                valKind === "int" ||
                valKind === "float" ||
                defKind === "int" ||
                defKind === "float" ||
                rangeKind === "int" ||
                rangeKind === "float" ||
                typeof valScalar === "number" ||
                typeof defScalar === "number" ||
                typeof effScalar === "number"
              ) {
                controlType = "range";
              } else {
                controlType = "text";
              }

              // Styx wire kind for `styx.set_control` tagged JSON payload (never "manual" or "flag" on the wire!)
              let wireKind: StyxStandardControl["wireKind"];
              if (controlType === "flag") {
                wireKind = "bool";
              } else if (controlType === "enum" && options && options.every((o) => /^-?\d+$/.test(o))) {
                // A menu of numbers is sent as a number (Styx 89fea20d: `rotation` is an int).
                wireKind = "int";
              } else if (controlType === "enum" || controlType === "text") {
                wireKind = "text";
              } else if (explicitInt) {
                wireKind = "int";
              } else if (
                explicitFloat ||
                parsedRange.hasFloat ||
                !Number.isInteger(step) ||
                (typeof valScalar === "number" && !Number.isInteger(valScalar)) ||
                (typeof defScalar === "number" && !Number.isInteger(defScalar)) ||
                (typeof effScalar === "number" && !Number.isInteger(effScalar))
              ) {
                wireKind = "float";
              } else {
                wireKind = "int";
              }

              // Only what the board reported: undefined when it reported no current value (the page shows "—").
              let value: number | boolean | string | undefined;
              let defaultValue: number | boolean | string | undefined;
              let supportsAuto = false;
              let autoFlag = false;

              if (controlType === "enum" && options) {
                const autoOption = options.find((o) => o.toLowerCase() === "auto");
                const held = valScalar ?? effScalar ?? defScalar;
                const rawStr =
                  isAuto && autoOption
                    ? autoOption
                    : held === undefined
                      ? undefined
                      : String(flagAsOption(options, held));
                value =
                  rawStr === undefined
                    ? undefined
                    : options.includes(rawStr)
                      ? rawStr
                      : (options.find((o) => o.toLowerCase() === rawStr.toLowerCase()) ?? rawStr);
                if (defKind === "auto" && autoOption) {
                  defaultValue = autoOption;
                } else if (defScalar !== undefined) {
                  const ds = String(flagAsOption(options, defScalar));
                  defaultValue = options.find((o) => o.toLowerCase() === ds.toLowerCase()) ?? ds;
                }
                if (isAuto && !autoOption) {
                  supportsAuto = true;
                  autoFlag = true;
                }
              } else if (controlType === "flag") {
                const held = valScalar ?? effScalar ?? defScalar;
                value = held === undefined ? undefined : Boolean(held);
                if (typeof defScalar === "boolean") defaultValue = defScalar;
              } else if (controlType === "range") {
                const defNum = toFiniteNumber(defScalar);
                const effNum = toFiniteNumber(effScalar);
                const valNum = toFiniteNumber(valScalar);
                // On Auto the board holds no number: none is shown (the Auto pill says so).
                value = isAuto ? undefined : (valNum ?? effNum);
                defaultValue = defNum;
                autoFlag = isAuto;
                // Offered on a control of the auto|manual shape that Styx marks `auto` (exposure stays offerable once
                // set manual), never on a text or flag value.
                supportsAuto = isAuto || defKind === "auto" || (c.auto === true && valKind === "manual");
              } else {
                const held = valScalar ?? effScalar ?? defScalar;
                value = held === undefined ? undefined : String(held);
                if (defScalar !== undefined) defaultValue = String(defScalar);
              }

              stdList.push({
                name,
                label: humanizeName(name),
                controlType,
                wireKind,
                value,
                auto: autoFlag,
                supportsAuto,
                defaultValue,
                defaultAuto: controlType === "range" ? defaultAuto : undefined,
                unit: String(c.unit ?? ""),
                min,
                max,
                step,
                options,
                range_text: rangeText,
                access: String(c.access ?? "rw"),
              });
            }
          }

          if (parsed && Array.isArray(parsed.device)) {
            for (const d of parsed.device) {
              const idNum = Number(d.id);
              const name = String(d.name ?? "").trim();
              if (!Number.isFinite(idNum) || !name || isDuplicatePreviewControl(name)) continue;
              // Styx names a device control's kind `integer`, `boolean`, `menu`, ... (`device_kind_name`).
              const kind: StyxDeviceControl["kind"] =
                d.kind === "menu" ? "menu" : d.kind === "boolean" || d.kind === "bool" ? "bool" : "range";
              const dMin = typeof d.min === "number" && Number.isFinite(d.min) ? d.min : undefined;
              const dMax = typeof d.max === "number" && Number.isFinite(d.max) ? d.max : undefined;
              const dDefScalar = extractControlScalar(d.default);
              const dValScalar = extractControlScalar(d.value);
              const dDefVal =
                dDefScalar === undefined
                  ? undefined
                  : kind === "bool"
                    ? Boolean(dDefScalar)
                    : toFiniteNumber(dDefScalar);
              const dVal =
                kind === "bool"
                  ? dValScalar === undefined ? undefined : Boolean(dValScalar)
                  : toFiniteNumber(dValScalar);

              devList.push({
                id: idNum,
                name,
                kind,
                min: dMin,
                max: dMax,
                step: typeof d.step === "number" && d.step > 0 ? d.step : 1,
                value: dVal,
                defaultValue: dDefVal,
                menu: Array.isArray(d.menu)
                  ? d.menu.map((opt: any) => ({ value: Number(opt.value), label: String(opt.label ?? opt.value) }))
                  : undefined,
              });
            }
          }

          // Styx lists `rotation` and `colour` only on a camera with a processed stream; on another it refuses them
          // ("has no processed stream"). They stay on the page, and that refusal is shown when one is set.
          if (cam.kind === "topic" && cam.styx && !cam.styx.processed) {
            const unlisted: [string, string, string[], StyxStandardControl["wireKind"]][] = [
              ["rotation", "deg", ["0", "90", "180", "270"], "int"],
              ["colour", "", ["colour", "mono"], "text"],
            ];
            for (const [name, unit, options, wireKind] of unlisted) {
              if (stdList.some((c) => c.name === name)) continue;
              stdList.push({
                name,
                label: humanizeName(name),
                controlType: "enum",
                wireKind,
                value: options[0]!,
                auto: false,
                supportsAuto: false,
                unit,
                step: 1,
                options,
                range_text: options.join("|"),
                access: "read_write",
              });
            }
          }
          styxStandardControls = stdList;
          styxDeviceControls = devList;
          camSets.reset([
            ...stdList.map((c): [string, { value: number | boolean | string | undefined; auto: boolean }] => [
              c.name,
              { value: c.value, auto: c.auto },
            ]),
            ...devList.map((d): [string, { value: number | boolean | string | undefined; auto: boolean }] => [
              `dev:${d.id}`,
              { value: d.value, auto: false },
            ]),
          ]);
          styxLoaded = stdList.length > 0 || devList.length > 0 || styxModes.length > 0;
        } catch (e) {
          styxStandardControls = [];
          styxDeviceControls = [];
          styxLoaded = styxModes.length > 0;
          styxReadError = e instanceof Error ? e.message : String(e);
        }
      } finally {
        styxLoading = false;
      }
    })();
  });

  async function pushPreview(patch: { fps_milli?: number; max_width?: number; quality?: number }) {
    if (!online || !previewActionName) return;
    const bid = boardId;
    const target = styxTargetId;
    try {
      await call("board.action", {
        id: bid,
        action: previewActionName,
        args: JSON.stringify({ camera: target, ...patch }),
      });
      const summary = [
        patch.fps_milli !== undefined ? `${Math.round(patch.fps_milli / 1000)} fps` : "",
        patch.max_width !== undefined ? `${patch.max_width}px` : "",
        patch.quality !== undefined ? `Q${patch.quality}` : "",
      ]
        .filter(Boolean)
        .join(" · ");
      note = { tone: "ok", text: `Live preview updated (${target}: ${summary})` };
      // Refresh live MB/s, Mbps, KB/frame, and FPS quickly after encoder settings change.
      window.setTimeout(() => void fetchStyxStats(bid, target), 350);
    } catch (e) {
      note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  const previewWidthChoices = $derived(
    previewMaxWidth !== null && ![480, 640, 1280].includes(previewMaxWidth)
      ? [480, 640, 1280, previewMaxWidth].sort((a, b) => a - b)
      : [480, 640, 1280],
  );

  function selectPreviewFps(cap: number) {
    previewFpsCap = cap;
    const fpsMilli = cap === 0 ? 120000 : cap * 1000;
    void pushPreview({ fps_milli: fpsMilli });
  }

  function selectPreviewWidth(w: number) {
    previewMaxWidth = w;
    void pushPreview({ max_width: w });
  }

  async function pushStandardAuto(ctl: StyxStandardControl, _quiet = false): Promise<boolean> {
    if (!online) return false;
    const { name, label, unit } = ctl;
    const latest = camSets.begin(name);
    try {
      await call("board.action", {
        id: boardId,
        action: "styx.set_control",
        args: JSON.stringify({ camera: styxTargetId, name, value: { kind: "auto" } }),
      });
      const back = await readBackControls(styxTargetId, name);
      if (latest()) {
        camSets.say(
          name,
          back === undefined || back.auto
            ? null
            : `${label}: sent Auto, the camera holds ${String(back.held)}${unit ? ` ${unit}` : ""}`,
        );
      }
      return true;
    } catch (e) {
      if (latest()) camSetFailed(name, label, e);
      return false;
    } finally {
      camSets.end();
    }
  }

  /**
   * Every control as `styx.controls` gives it now, shown on the page: one set can move others (a temperature turns
   * AWB off, AWB back on makes the temperature and gains auto again). Returns the named control's value as held, or
   * undefined when the camera does not list it or the read fails.
   */
  async function readBackControls(camera: string, name: string): Promise<{ held?: number | boolean | string; auto: boolean } | undefined> {
    let entries: any[];
    try {
      const raw = await call<string>("board.action", {
        id: boardId,
        action: "styx.controls",
        args: JSON.stringify({ camera }),
      });
      entries = tryJson(raw)?.standard ?? [];
    } catch {
      return undefined;
    }
    if (camera !== styxTargetId) return undefined;
    const byName = new Map<string, any>(entries.filter((e) => typeof e?.name === "string").map((e) => [e.name, e]));
    styxStandardControls = styxStandardControls.map((c) => {
      const entry = byName.get(c.name);
      if (!entry) return c;
      if (String(entry.value?.kind ?? "").toLowerCase() === "auto") {
        const autoOption = c.options?.find((o) => o.toLowerCase() === "auto");
        const value = autoOption ?? c.value;
        camSets.confirm(c.name, { value, auto: true });
        return { ...c, auto: true, value };
      }
      const held = extractControlScalar(entry.value);
      if (held === undefined) return c;
      const value =
        c.controlType === "enum"
          ? String(flagAsOption(c.options ?? [], held))
          : c.controlType === "range"
            ? (toFiniteNumber(held) ?? c.value)
            : held;
      camSets.confirm(c.name, { value, auto: false });
      return { ...c, auto: false, value };
    });
    const entry = byName.get(name);
    if (!entry) return undefined;
    const own = styxStandardControls.find((c) => c.name === name);
    return String(entry.value?.kind ?? "").toLowerCase() === "auto"
      ? { auto: true }
      : { held: flagAsOption(own?.options ?? [], extractControlScalar(entry.value)) as number | boolean | string, auto: false };
  }

  /** A set that failed: the control shows what the camera last confirmed, and why on the control itself. */
  function camSetFailed(name: string, label: string, e: unknown) {
    const was = camSets.failed(name, label, e);
    const live = styxStandardControls.find((c) => c.name === name);
    if (live && was) {
      live.value = was.value;
      live.auto = was.auto;
    }
  }

  /** Two values the same to the board: "0.40" holds what 0.4 sent. */
  function sameValue(a: unknown, b: unknown): boolean {
    const x = toFiniteNumber(a);
    const y = toFiniteNumber(b);
    return x !== undefined && y !== undefined ? Math.abs(x - y) < 1e-6 : String(a) === String(b);
  }

  function encodeStandardWireValue(
    ctl: StyxStandardControl,
    nextVal: number | boolean | string,
  ): { kind: "bool"; value: boolean } | { kind: "int"; value: number } | { kind: "float"; value: number } | { kind: "text"; value: string } {
    if (ctl.wireKind === "bool") {
      return { kind: "bool", value: Boolean(nextVal) };
    }
    if (ctl.wireKind === "text") {
      return { kind: "text", value: String(nextVal) };
    }
    const num = Number(nextVal);
    if (ctl.wireKind === "float") {
      return { kind: "float", value: Number.isFinite(num) ? num : 0 };
    }
    return { kind: "int", value: Number.isFinite(num) ? Math.round(num) : 0 };
  }

  async function pushStandardControl(
    ctl: StyxStandardControl,
    nextVal: number | boolean | string,
    _quiet = false,
  ): Promise<boolean> {
    if (!online) return false;
    const { name, label } = ctl;
    const latest = camSets.begin(name);
    try {
      const tagged = encodeStandardWireValue(ctl, nextVal);
      const camera = styxTargetId;
      await call("board.action", {
        id: boardId,
        action: "styx.set_control",
        args: JSON.stringify({ camera, name, value: tagged }),
      });
      // What Styx holds now, read back (`styx.controls`): the page shows that, not what was sent; a difference is
      // said on the control.
      const back = await readBackControls(camera, name);
      if (latest()) {
        const held = back?.auto ? "Auto" : back?.held;
        camSets.say(
          name,
          held === undefined || sameValue(held, tagged.value)
            ? null
            : `${label}: sent ${camText(tagged.value, ctl.unit)}, the camera holds ${back?.auto ? "Auto" : camText(held, ctl.unit)}`,
        );
      }
      return true;
    } catch (e) {
      if (latest()) camSetFailed(name, label, e);
      return false;
    } finally {
      camSets.end();
    }
  }

  async function toggleStandardAuto(ctl: StyxStandardControl) {
    if (ctl.access === "ro") return;
    if (ctl.auto) {
      ctl.auto = false;
      // The manual value to start from: the one the board holds, else its default, else the sensor's floor.
      const numVal = toFiniteNumber(ctl.value) ?? toFiniteNumber(ctl.defaultValue) ?? ctl.min ?? 0;
      ctl.value = numVal;
      await pushStandardControl(ctl, numVal);
    } else {
      ctl.auto = true;
      await pushStandardAuto(ctl);
    }
  }

  async function resetStandardControl(ctl: StyxStandardControl, quiet = false): Promise<boolean> {
    if (ctl.access === "ro") return false;
    if (ctl.defaultAuto === true) {
      ctl.auto = true;
      if (ctl.defaultValue !== undefined) ctl.value = ctl.defaultValue;
      return await pushStandardAuto(ctl, quiet);
    }
    if (ctl.defaultValue !== undefined) {
      ctl.auto = false;
      ctl.value = ctl.defaultValue;
      return await pushStandardControl(ctl, ctl.defaultValue, quiet);
    }
    return false;
  }

  async function pushDeviceControl(
    ctl: StyxDeviceControl,
    nextVal: number | boolean,
    _quiet = false,
  ): Promise<boolean> {
    if (!online) return false;
    const key = `dev:${ctl.id}`;
    const latest = camSets.begin(key);
    try {
      const taggedValue =
        ctl.kind === "bool"
          ? { kind: "bool", value: Boolean(nextVal) }
          : { kind: "int", value: Math.round(Number(nextVal)) };
      // One shape (Styx 89fea20d): `{camera, id, value: {kind, value}}`. A refusal is shown as Styx gives it.
      await call("board.action", {
        id: boardId,
        action: "styx.set_control",
        args: JSON.stringify({ camera: styxTargetId, id: ctl.id, value: taggedValue }),
      });
      if (latest()) {
        camSets.confirm(key, { value: nextVal, auto: false });
        camSets.say(key, null);
      }
      return true;
    } catch (e) {
      if (latest()) {
        const was = camSets.failed(key, ctl.name, e);
        const live = styxDeviceControls.find((d) => d.id === ctl.id);
        if (live && was) live.value = was.value as number | boolean;
      }
      return false;
    } finally {
      camSets.end();
    }
  }

  async function resetDeviceControl(dctl: StyxDeviceControl, quiet = false): Promise<boolean> {
    if (dctl.defaultValue === undefined) return false;
    dctl.value = dctl.defaultValue;
    return await pushDeviceControl(dctl, dctl.defaultValue, quiet);
  }

  async function resetAllIspDefaults() {
    if (!online || resettingAll) return;
    resettingAll = true;
    let count = 0;
    try {
      for (const ctl of ispStandardControls) {
        if (ctl.access === "ro") continue;
        if (ctl.defaultAuto !== undefined || ctl.defaultValue !== undefined) {
          const ok = await resetStandardControl(ctl, true);
          if (ok) count += 1;
        }
      }
      for (const dctl of ispDeviceControls) {
        if (dctl.defaultValue !== undefined) {
          const ok = await resetDeviceControl(dctl, true);
          if (ok) count += 1;
        }
      }
      note =
        count > 0
          ? { tone: "ok", text: `Reset ${count} ISP control${count === 1 ? "" : "s"} to sensor defaults.` }
          : { tone: "info", text: "No ISP controls with known defaults to reset." };
    } finally {
      resettingAll = false;
    }
  }

  async function switchMode(modeIdx: number) {
    const before = activeModeIndex;
    activeModeIndex = modeIdx;
    const chosen = styxModes.find((m) => m.index === modeIdx);
    if (!online || !chosen || chosen.width === null || chosen.height === null) {
      activeModeIndex = before;
      return;
    }
    try {
      await call("board.action", {
        id: boardId,
        action: "styx.switch_mode",
        args: JSON.stringify({
          camera: styxTargetId,
          width: chosen.width,
          height: chosen.height,
          fps_milli: chosen.max_fps_milli || undefined,
          format: chosen.format || undefined,
        }),
      });
      note = { tone: "ok", text: `Switched ${styxTargetId} → ${chosen.label}` };
    } catch (e) {
      // The mode the camera still has is the one selected.
      activeModeIndex = before;
      note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  async function toggleRecord() {
    if (!online || !activeCamera) return;
    if (hasStyxRecord) {
      const starting = recording !== true;
      try {
        await call("board.action", {
          id: boardId,
          action: starting ? "styx.record.start" : "styx.record.stop",
          args: JSON.stringify({ camera: styxTargetId }),
        });
        note = {
          tone: "ok",
          text: starting ? `Recording ${styxTargetId} on board…` : "Recording stopped and saved on board.",
        };
        // The button follows the board's own state, read back, not this click.
        const bid = boardId;
        const target = styxTargetId;
        window.setTimeout(() => void fetchStyxStats(bid, target), 350);
      } catch (e) {
        note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
      }
    }
  }

  function selectCamera(camId: string) {
    selectedCamId = camId;
    paused = false;
    frozenSrc = null;
    camSrc = null;
    naturalRes = "";
    bytesPerSec = 0;
    streamFps = 0;
    latencyMs = null;
    styxPreviewStats = null;
    recording = null;
    styxLoadedFor = "";
    streamNonce += 1;
  }

  function captureImgToDataUrl(img: HTMLImageElement | null): string | null {
    if (!img || !img.complete || img.naturalWidth <= 0 || img.naturalHeight <= 0) return null;
    try {
      const c = document.createElement("canvas");
      c.width = img.naturalWidth;
      c.height = img.naturalHeight;
      const ctx = c.getContext("2d");
      if (!ctx) return null;
      ctx.drawImage(img, 0, 0);
      return c.toDataURL("image/jpeg", 0.92);
    } catch {
      return null;
    }
  }

  function togglePause() {
    if (!activeCamera) return;
    if (!paused) {
      // Capture current frame immediately before detaching live MJPEG stream!
      if (camSrc && camSrc.startsWith("data:")) {
        frozenSrc = camSrc;
      } else {
        const snap = captureImgToDataUrl(camImgEl);
        if (snap) {
          frozenSrc = snap;
        } else {
          // Cross-origin direct MJPEG stream: fetch single exact JPEG frame in background while immediately detaching live stream.
          const cam = activeCamera;
          const bid = boardId;
          void call<{ mime?: string; data_base64?: string } | null>(
            "board.camera.frame",
            cam.kind === "http" ? { id: bid, url: cam.url } : { id: bid, topic: cam.topic, field: cam.field },
          )
            .then((res) => {
              if (paused && res?.data_base64) {
                frozenSrc = `data:${res.mime ?? "image/jpeg"};base64,${res.data_base64}`;
              }
            })
            .catch(() => {});
        }
      }
      paused = true;
      camSrc = null;
    } else {
      frozenSrc = null;
      streamNonce += 1;
      paused = false;
    }
  }

  async function saveSnapshot() {
    if (!activeCamera || savingSnapshot) return;
    savingSnapshot = true;
    const filename = `atlas-${(styxTargetId || activeCamera.name).replace(/[^A-Za-z0-9_-]+/g, "-")}-${Date.now()}.jpg`;
    const activeDataUrl =
      (paused ? frozenSrc : camSrc)?.startsWith("data:")
        ? (paused ? frozenSrc : camSrc)
        : captureImgToDataUrl(camImgEl);

    try {
      if (!IS_WEB_MODE) {
        // Desktop Tauri mode: ALWAYS save via Rust RPC — NEVER navigate `<a href="data:...">` inside WebView!
        const payload = activeDataUrl
          ? { filename, data_base64: activeDataUrl }
          : activeCamera.kind === "http"
            ? { filename, url: activeCamera.url }
            : { filename, board_id: boardId, topic: activeCamera.topic, field: activeCamera.field };
        const res = await call<{ path: string; display_path?: string; bytes: number }>(
          "camera.snapshot.save",
          payload,
        );
        const shownPath = res.display_path || res.path;
        note = {
          tone: "ok",
          text: `Saved snapshot to ${shownPath} (${(res.bytes / 1024).toFixed(1)} KB)`,
        };
      } else {
        // Pure browser web mode: safe Blob download (never navigate directly to MJPEG stream URL).
        let dataUrl = activeDataUrl;
        if (!dataUrl) {
          const frame = await call<{ mime?: string; data_base64?: string } | null>(
            "board.camera.frame",
            activeCamera.kind === "http"
              ? { id: boardId, url: activeCamera.url }
              : { id: boardId, topic: activeCamera.topic, field: activeCamera.field },
          );
          if (frame?.data_base64) {
            dataUrl = `data:${frame.mime ?? "image/jpeg"};base64,${frame.data_base64}`;
          }
        }
        if (!dataUrl) throw new Error("No camera frame available to save.");
        const resp = await fetch(dataUrl);
        const blob = await resp.blob();
        const blobUrl = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = blobUrl;
        a.download = filename;
        document.body.appendChild(a);
        a.click();
        a.remove();
        setTimeout(() => URL.revokeObjectURL(blobUrl), 4000);
        note = { tone: "ok", text: `Downloaded snapshot ${filename}` };
      }
    } catch (e) {
      note = { tone: "err", text: `Snapshot failed: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      savingSnapshot = false;
    }
  }
</script>

{#snippet renderStandardControl(ctl: StyxStandardControl)}
  {@const resettable = canResetStandard(ctl)}
  {#if ctl.controlType === "enum" && ctl.options}
    <div class="ctl-card ctl-row-wrap">
      <label class="row-sel" style="flex:1;min-width:0">
        <span class="ell" title={ctl.range_text ? `${ctl.label} (${ctl.range_text})` : ctl.label}>{ctl.label}</span>
        <select
          class="sel mono cam-enum-sel"
          aria-label={ctl.label}
          disabled={ctl.access === "ro"}
          value={ctl.value === undefined ? "" : String(ctl.value)}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLSelectElement).value;
            ctl.value = v;
            ctl.auto = v.toLowerCase() === "auto";
            void pushStandardControl(ctl, v);
          }}
        >
          {#if ctl.value === undefined}
            <option value="" disabled>—</option>
          {/if}
          {#each ctl.options as opt (opt)}
            <option value={opt}>{opt}</option>
          {/each}
        </select>
      </label>
      <div class="rst-slot">
        <button
          type="button"
          class="rst-btn"
          class:reset-hidden={!resettable}
          tabindex={resettable ? 0 : -1}
          aria-hidden={!resettable}
          title={resettable ? `Reset ${ctl.label} to default (${String(ctl.defaultValue)})` : undefined}
          aria-label="Reset {ctl.label} to default"
          onclick={() => void resetStandardControl(ctl)}
        >↺</button>
      </div>
    </div>
  {:else if ctl.controlType === "flag"}
    <div class="ctl-card ctl-row-wrap">
      <label class="chk" style="flex:1;min-width:0">
        <input
          type="checkbox"
          checked={ctl.value === true}
          disabled={ctl.access === "ro"}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLInputElement).checked;
            ctl.value = v;
            void pushStandardControl(ctl, v);
          }}
        />
        <span class="ell">{ctl.label}</span>
        {#if ctl.value === undefined}<span class="faint mono">—</span>{/if}
      </label>
      <div class="rst-slot">
        <button
          type="button"
          class="rst-btn"
          class:reset-hidden={!resettable}
          tabindex={resettable ? 0 : -1}
          aria-hidden={!resettable}
          title={resettable ? `Reset ${ctl.label} to default (${String(ctl.defaultValue)})` : undefined}
          aria-label="Reset {ctl.label} to default"
          onclick={() => void resetStandardControl(ctl)}
        >↺</button>
      </div>
    </div>
  {:else if ctl.controlType === "text"}
    <div class="ctl-card ctl-row-wrap">
      <label class="row-sel" style="flex:1;min-width:0">
        <span class="ell">{ctl.label}</span>
        <input
          class="inp mono"
          style="width:124px"
          disabled={ctl.access === "ro"}
          value={ctl.value === undefined ? "" : String(ctl.value)}
          placeholder={ctl.value === undefined ? "—" : undefined}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLInputElement).value;
            ctl.value = v;
            void pushStandardControl(ctl, v);
          }}
        />
      </label>
      <div class="rst-slot">
        <button
          type="button"
          class="rst-btn"
          class:reset-hidden={!resettable}
          tabindex={resettable ? 0 : -1}
          aria-hidden={!resettable}
          title={resettable ? `Reset ${ctl.label} to default (${String(ctl.defaultValue)})` : undefined}
          aria-label="Reset {ctl.label} to default"
          onclick={() => void resetStandardControl(ctl)}
        >↺</button>
      </div>
    </div>
  {:else if ctl.min === undefined || ctl.max === undefined}
    <!-- The board reported no range for it: the page says so and makes none up. -->
    <div class="ctl-card ctl-row-wrap" data-cam-no-range={ctl.name}>
      <label class="row-sel" style="flex:1;min-width:0">
        <span class="ell">{ctl.label}</span>
        <input
          class="inp mono"
          inputmode="decimal"
          aria-label={ctl.label}
          disabled={ctl.access === "ro"}
          value={ctl.value === undefined ? "" : String(ctl.value)}
          placeholder={ctl.value === undefined ? "—" : undefined}
          onchange={(e) => {
            const v = Number((e.currentTarget as HTMLInputElement).value);
            if (!Number.isFinite(v)) return;
            ctl.auto = false;
            ctl.value = v;
            void pushStandardControl(ctl, v);
          }}
        />
      </label>
      <span class="chip mono">no range from the board</span>
    </div>
  {:else}
    {@const shown = camShown(ctl.unit)}
    {@const safeNum = toFiniteNumber(ctl.value) ?? null}
    {@const safeMin = ctl.min / shown.scale}
    {@const safeMax = ctl.max / shown.scale}
    <div class="ctl-card ctl-range-block" class:ctl-auto-active={ctl.auto} data-cam-control={ctl.name}>
      {#if ctl.supportsAuto}
        <div class="ctl-meta-bar">
          <button
            type="button"
            class="auto-pill mono"
            class:on={ctl.auto}
            disabled={ctl.access === "ro"}
            title={ctl.auto ? "Auto mode active — click or drag slider to switch to manual" : "Manual mode — click to restore Auto"}
            onclick={() => void toggleStandardAuto(ctl)}
          >
            {ctl.auto ? "Auto" : "Manual"}
          </button>
          <span class="auto-hint" class:reset-hidden={!ctl.auto}>Sensor auto (drag slider for manual)</span>
        </div>
      {/if}
      <div class="ctl-slider-row">
        <div style="flex:1;min-width:0">
          <StudioControl
            label={ctl.label}
            help={ctl.range_text ? `Range: ${shown.scale === 1 ? ctl.range_text : `${camText(ctl.min, ctl.unit)} to ${camText(ctl.max, ctl.unit)}`}` : undefined}
            value={safeNum === null ? null : safeNum / shown.scale}
            min={safeMin}
            max={safeMax}
            step={ctl.step / shown.scale}
            decimals={shown.scale === 1 ? decimalsForStep(ctl.step) : 2}
            unit={shown.unit}
            disabled={ctl.access === "ro"}
            disabledReason={ctl.access === "ro" ? "Read-only sensor metric" : undefined}
            onchange={(v) => {
              // Sent in the camera's own unit (gain in thousandths: 1.5× is 1500).
              const own = shown.scale === 1 ? v : Math.round(v * shown.scale);
              ctl.auto = false;
              ctl.value = own;
              void pushStandardControl(ctl, own);
            }}
          />
        </div>
        <div class="rst-slot rst-slot-slider">
          <button
            type="button"
            class="rst-btn"
            class:reset-hidden={!resettable}
            tabindex={resettable ? 0 : -1}
            aria-hidden={!resettable}
            title={resettable ? `Reset ${ctl.label} to default (${ctl.defaultAuto ? "Auto" : String(ctl.defaultValue)})` : undefined}
            aria-label="Reset {ctl.label} to default"
            onclick={() => void resetStandardControl(ctl)}
          >↺</button>
        </div>
      </div>
    </div>
  {/if}
  {#if camSets.faults[ctl.name]}
    <div data-cam-fault={ctl.name}>
      <Notice tone="err" text={camSets.faults[ctl.name] ?? ""} style="margin:2px 0 4px" ondismiss={() => camSets.say(ctl.name, null)} />
    </div>
  {/if}
{/snippet}

{#snippet renderDeviceControl(dctl: StyxDeviceControl)}
  {@const resettable = canResetDevice(dctl)}
  {#if dctl.kind === "bool"}
    <div class="ctl-card ctl-row-wrap">
      <label class="chk" style="flex:1;min-width:0">
        <input
          type="checkbox"
          checked={dctl.value === true}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLInputElement).checked;
            dctl.value = v;
            void pushDeviceControl(dctl, v);
          }}
        />
        <span class="ell">{dctl.name}</span>
        {#if dctl.value === undefined}<span class="faint mono">—</span>{/if}
      </label>
      <div class="rst-slot">
        <button
          type="button"
          class="rst-btn"
          class:reset-hidden={!resettable}
          tabindex={resettable ? 0 : -1}
          aria-hidden={!resettable}
          title={resettable ? `Reset ${dctl.name} to default (${String(dctl.defaultValue)})` : undefined}
          aria-label="Reset {dctl.name} to default"
          onclick={() => void resetDeviceControl(dctl)}
        >↺</button>
      </div>
    </div>
  {:else if dctl.kind === "menu" && dctl.menu && dctl.menu.length > 0}
    <div class="ctl-card ctl-row-wrap">
      <label class="row-sel" style="flex:1;min-width:0">
        <span class="ell">{dctl.name}</span>
        <select
          class="sel mono cam-enum-sel"
          value={toFiniteNumber(dctl.value) ?? ""}
          onchange={(e) => {
            const v = Number((e.currentTarget as HTMLSelectElement).value);
            dctl.value = v;
            void pushDeviceControl(dctl, v);
          }}
        >
          {#if toFiniteNumber(dctl.value) === undefined}
            <option value="" disabled>—</option>
          {/if}
          {#each dctl.menu as opt (opt.value)}
            <option value={opt.value}>{opt.label}</option>
          {/each}
        </select>
      </label>
      <div class="rst-slot">
        <button
          type="button"
          class="rst-btn"
          class:reset-hidden={!resettable}
          tabindex={resettable ? 0 : -1}
          aria-hidden={!resettable}
          title={resettable ? `Reset ${dctl.name} to default` : undefined}
          aria-label="Reset {dctl.name} to default"
          onclick={() => void resetDeviceControl(dctl)}
        >↺</button>
      </div>
    </div>
  {:else}
    {@const safeNum = toFiniteNumber(dctl.value) ?? null}
    <div class="ctl-card ctl-range-block">
      <div class="ctl-slider-row">
        <div style="flex:1;min-width:0">
          <StudioControl
            label={dctl.name}
            value={safeNum}
            min={dctl.min ?? 0}
            max={dctl.max ?? 100}
            step={dctl.step}
            decimals={decimalsForStep(dctl.step)}
            onchange={(v) => {
              dctl.value = v;
              void pushDeviceControl(dctl, v);
            }}
          />
        </div>
        <div class="rst-slot rst-slot-slider">
          <button
            type="button"
            class="rst-btn"
            class:reset-hidden={!resettable}
            tabindex={resettable ? 0 : -1}
            aria-hidden={!resettable}
            title={resettable ? `Reset ${dctl.name} to default (${String(dctl.defaultValue)})` : undefined}
            aria-label="Reset {dctl.name} to default"
            onclick={() => void resetDeviceControl(dctl)}
          >↺</button>
        </div>
      </div>
    </div>
  {/if}
  {#if camSets.faults[`dev:${dctl.id}`]}
    <div data-cam-fault={`dev:${dctl.id}`}>
      <Notice tone="err" text={camSets.faults[`dev:${dctl.id}`] ?? ""} style="margin:2px 0 4px" ondismiss={() => camSets.say(`dev:${dctl.id}`, null)} />
    </div>
  {/if}
{/snippet}

<div class="cam-workspace" data-workspace="cameras" data-cam-sets-pending={camSets.pending}>
  <!-- Generous, Unobstructed Live Video Stage with Compact Balanced Header -->
  <section class="panel fill cam-main" style="min-height:0">
    <div class="cam-ph">
      <!-- Group 1: Scalable Camera Dropdown + Status Dot -->
      <div class="cam-ph-group cam-ph-left">
        {#if realCameras.length > 0}
          <span
            class="dot {paused ? 'warn' : camStatus === 'live' ? 'ok pulse' : camStatus === 'error' ? 'err' : 'off'}"
            title={paused ? "Stream paused" : camStatus === "live" ? "Live stream" : camStatus}
          ></span>
          <select
            class="sel cam-picker"
            aria-label="Select camera"
            data-camera-select
            value={activeCamera?.id ?? ""}
            onchange={(e) => selectCamera((e.currentTarget as HTMLSelectElement).value)}
          >
            {#each realCameras as cam (cam.id)}
              <option value={cam.id}>
                {cameraTitle(cam)}{activeCamera?.id === cam.id && naturalRes ? ` · ${naturalRes}` : ""}
              </option>
            {/each}
          </select>
        {:else}
          <span class="chip neu mono">
            <span class="dot off"></span>No cameras detected
          </span>
        {/if}
      </div>

      <!-- Group 2: live state and latency. The size is in the picker's label and the rates in the foot line: once each. -->
      {#if realCameras.length > 0}
        <div class="cam-ph-group cam-ph-telemetry" data-stream-telemetry>
          <span
            class="chip {paused ? 'warn' : camStatus === 'live' || effectiveFps > 0 ? 'ok' : camStatus === 'error' ? 'err' : 'neu'} mono"
            data-stream-fps
          >
            {#if paused}
              Paused
            {:else if camStatus === "error"}
              Stream error
            {:else if effectiveFps > 0}
              {effectiveFps} fps
            {:else if camStatus === "live"}
              {usingDirectMjpeg ? "MJPEG · Live" : "Live"}
            {:else}
              Connecting…
            {/if}
          </span>
          {#if !paused && latencyMs !== null}
            <span class="chip neu mono" title="From capture on the board to this screen" data-stream-latency>{Math.round(latencyMs)} ms</span>
          {/if}
        </div>

        <!-- Group 3: Overlay | Pause | Snapshot | Pop-out | Rec -->
        <div class="cam-ph-group cam-ph-acts">
          <button
            type="button"
            class="btn sm {showMlOverlay ? 'quiet' : 'quiet'}"
            disabled={!activeCamera}
            title={showMlOverlay ? "Hide AI/pipeline overlay on camera feed" : "Show AI/pipeline overlay for this camera"}
            data-camera-overlay-toggle
            onclick={() => (showMlOverlay = !showMlOverlay)}
          >
            <Icon name={showMlOverlay ? "eye" : "eyeOff"} />{showMlOverlay ? "Overlay" : "Raw"}
          </button>
          <button
            type="button"
            class="btn sm {paused ? 'pri' : 'quiet'}"
            disabled={!activeCamera}
            data-stream-pause
            onclick={togglePause}
          >
            <Icon name={paused ? "play" : "pause"} />{paused ? "Resume" : "Pause"}
          </button>
          <button
            type="button"
            class="btn sm quiet"
            disabled={!activeCamera || (!displaySrc && camStatus !== "live") || savingSnapshot}
            data-stream-snapshot
            onclick={saveSnapshot}
          >
            <Icon name="download" />{savingSnapshot ? "Saving…" : "Snapshot"}
          </button>
          <button
            type="button"
            class="btn sm"
            disabled={!activeCamera}
            data-stream-popout
            onclick={() =>
              activeCamera &&
              openPopoutStream(boardId, activeCamera.id, `${activeCamera.name} — Atlas Live Stream`)}
          >
            <Icon name="external" />Pop-out
          </button>
          {#if hasStyxRecord}
            <button
              type="button"
              class="btn sm {recording === true ? 'danger' : ''}"
              disabled={!online}
              onclick={toggleRecord}
            >
              {recording === true ? "■ Stop" : "● Rec"}
            </button>
          {/if}
        </div>
      {/if}
    </div>

    <ActivePipelinesBar {boardId} currentTab="cameras" {onNavigate} />

    <div class="cam-stage">
      {#if realCameras.length === 0}
        <div class="empty-box" data-no-cameras>
          <Icon name="camera" sm={false} />
          <div style="font-weight:600;color:var(--fg)">No cameras detected</div>
          <div class="faint" style="max-width:340px">
            This board has not reported any connected camera sensors or MJPEG video streams over Orion.
          </div>
        </div>
      {:else if displaySrc}
        <img
          bind:this={camImgEl}
          class="cam-img"
          src={displaySrc}
          alt="Feed from {activeCamera ? cameraTitle(activeCamera) : 'camera'}"
          onload={(e) => {
            const img = e.currentTarget as HTMLImageElement;
            if (img.naturalWidth > 0) naturalRes = `${img.naturalWidth}×${img.naturalHeight}`;
            if (!paused && usingDirectMjpeg) camStatus = "live";
          }}
          onerror={() => {
            if (!paused && usingDirectMjpeg) {
              // Transparently fall back to `board.camera.frame` RPC stream when direct MJPEG isn't served.
              directFailedFor = mjpegKey;
              usingDirectMjpeg = false;
              camSrc = null;
            }
          }}
        />
        <MlOverlay {boardId} camera={activeCamera} enabled={showMlOverlay} />
      {:else if paused}
        <div class="empty-box" data-stream-paused-box>
          <Icon name="pause" sm={false} />
          <div style="font-weight:600;color:var(--fg)">Stream paused</div>
          <button type="button" class="btn sm pri" onclick={togglePause}>
            <Icon name="play" />Resume live stream
          </button>
        </div>
      {:else}
        <div class="empty-box">
          <Icon name="camera" sm={false} />
          <div>Connecting to {activeCamera ? cameraTitle(activeCamera) : "camera"}…</div>
        </div>
      {/if}
    </div>

    <div class="cam-foot mono">
      <span class="ell">
        {#if activeCamera}
          {activeCamera.kind === "http" ? activeCamera.url : `${activeCamera.topic}.${activeCamera.field}`}
        {:else}
          No active camera
        {/if}
      </span>
      <span class="sp"></span>
      {#if paused}
        <span>Paused</span>
      {:else}
        {#if effectiveFps > 0}
          <span data-foot-fps>{effectiveFps} fps</span>
        {/if}
        {#if bandwidthText}
          <span>· {bandwidthText}</span>
        {/if}
      {/if}
      {#if effectiveFrameBytes > 0 && !paused}
        <span>· {(effectiveFrameBytes / 1024).toFixed(1)} KB/frame</span>
      {/if}
      {#if styxPreviewStats?.encodeUs}
        <span>· encode {(styxPreviewStats.encodeUs / 1000).toFixed(1)} ms</span>
      {/if}
    </div>
  </section>

  <!-- Studio Camera & ISP Controls Panel (100% Real Hardware Truth — Zero Invented Controls!) -->
  <aside class="panel fill cam-side" style="min-height:0">
    <div class="ph cam-side-ph">
      <h2>ISP &amp; Controls</h2>
      <span class="sp"></span>
      {#if anyIspHasDefault}
        <button
          type="button"
          class="btn sm quiet"
          disabled={!online || resettingAll}
          title="Reset all ISP controls to sensor defaults"
          data-isp-reset-all
          onclick={() => void resetAllIspDefaults()}
        >
          ↺ Reset All{modifiedIspCount > 0 ? ` (${modifiedIspCount})` : ""}
        </button>
      {/if}
      {#if activeCamera}
        <span class="chip neu mono" title={styxTargetId}>{styxTargetId}</span>
      {/if}
    </div>
    <div class="pb ctl-scroll">
      {#if note}
        <Notice tone={note.tone} text={note.text} ondismiss={() => (note = null)} />
      {/if}

      {#if cameras.length === 0}
        <div class="empty-box" style="margin:auto;padding:20px" data-no-camera-controls>
          <Icon name="camera" sm={false} />
          <div>No camera controls available.</div>
          <div class="faint" style="font-size:11px">Connect a camera sensor to inspect real capture modes and ISP controls.</div>
        </div>
      {:else}
        <!-- Group 1: Live Stream & Sensor Modes (only shows modes actually advertised by Styx!) -->
        <details class="grp-fold" open>
          <summary class="grp-sum">
            <span class="fold-chev" aria-hidden="true">▸</span>
            <Icon name="gauge" />
            <span>Capture &amp; Stream</span>
            <span class="sp"></span>
            <HelpTip text="Controls live preview bandwidth and real sensor capture modes reported by Styx." />
          </summary>
          <div class="grp-body">
            {#if styxModes.length > 0}
              <label class="field-lbl">
                <span>Sensor Capture Mode ({styxModes.length} modes)</span>
                <select
                  class="sel mono"
                  aria-label="Sensor capture mode"
                  value={activeModeIndex}
                  onchange={(e) => switchMode(Number((e.currentTarget as HTMLSelectElement).value))}
                >
                  {#each styxModes as m (m.index)}
                    <option value={m.index}>{m.label}</option>
                  {/each}
                </select>
              </label>
            {/if}

            {#if hasStyxPreview}
              <label class="row-sel">
                <span>Preview FPS Limit <HelpTip text="Caps the live preview stream rate pushed via styx.set_preview (0 = uncapped direct MJPEG)." /></span>
                <select
                  class="sel mono cam-mini-sel"
                  aria-label="Stream FPS limit"
                  value={previewFpsCap ?? ""}
                  onchange={(e) => selectPreviewFps(Number((e.currentTarget as HTMLSelectElement).value))}
                >
                  {#if previewFpsCap === null}
                    <option value="" disabled>—</option>
                  {/if}
                  <option value={0}>Uncapped (Max FPS)</option>
                  <option value={120}>120 FPS</option>
                  <option value={60}>60 FPS</option>
                  <option value={30}>30 FPS</option>
                  <option value={15}>15 FPS</option>
                  <option value={5}>5 FPS</option>
                  {#if previewFpsCap !== null && ![0, 120, 60, 30, 15, 5].includes(previewFpsCap)}
                    <option value={previewFpsCap}>{previewFpsCap} FPS</option>
                  {/if}
                </select>
              </label>

              <div class="row-sel">
                <span>Preview Width <HelpTip text="Live preview max width pushed via styx.set_preview (16..1920 px)." /></span>
                <div class="seg-mini">
                  {#each previewWidthChoices as w (w)}
                    <button
                      type="button"
                      class="btn sm {previewMaxWidth === w ? 'pri' : 'quiet'}"
                      onclick={() => selectPreviewWidth(w)}
                    >{w}p</button>
                  {/each}
                </div>
              </div>

              <StudioControl
                label="Preview Quality"
                icon="aperture"
                help="JPEG encoder quality for live Orion preview frames (1..100). Lower reduces network bandwidth."
                bind:value={previewQuality}
                min={10}
                max={100}
                step={5}
                unit="%"
                onchange={(v) => void pushPreview({ quality: v })}
              />
            {:else if activeCamera?.kind === "http"}
              <div class="faint" style="font-size:11px;line-height:1.45">
                Streaming direct HTTP MJPEG from <code>{activeCamera.url}</code>. Sensor exposure and pipeline settings are managed by this board's web interface.
              </div>
            {/if}
          </div>
        </details>

        {#if styxLoading}
          <div class="faint" style="padding:10px;font-size:11px">Reading live controls from Styx…</div>
        {/if}

        <!-- 1. Exposure & Gain -->
        {#if exposureGainControls.length > 0}
          <details class="grp-fold" open data-isp-group="exposure">
            <summary class="grp-sum">
              <span class="fold-chev" aria-hidden="true">▸</span>
              <Icon name="sun" />
              <span>Exposure &amp; Gain ({exposureGainControls.length})</span>
              <span class="sp"></span>
              <HelpTip text="Exposure time, sensor gain, ISO, shutter, and auto-exposure metering controls." />
            </summary>
            <div class="grp-body">
              {#each exposureGainControls as ctl (ctl.name)}
                {@render renderStandardControl(ctl)}
              {/each}
            </div>
          </details>
        {/if}

        <!-- 2. Color & White Balance -->
        {#if colorWbControls.length > 0}
          <details class="grp-fold" open data-isp-group="color">
            <summary class="grp-sum">
              <span class="fold-chev" aria-hidden="true">▸</span>
              <Icon name="palette" />
              <span>Color &amp; White Balance ({colorWbControls.length})</span>
              <span class="sp"></span>
              <HelpTip text="White balance, red/blue color gains, saturation, hue, and color temperature." />
            </summary>
            <div class="grp-body">
              {#each colorWbControls as ctl (ctl.name)}
                {@render renderStandardControl(ctl)}
              {/each}
            </div>
          </details>
        {/if}

        <!-- 3. Orientation & Geometry -->
        {#if orientationGeomControls.length > 0}
          <details class="grp-fold" open data-isp-group="orientation">
            <summary class="grp-sum">
              <span class="fold-chev" aria-hidden="true">▸</span>
              <Icon name="move" />
              <span>Orientation &amp; Geometry ({orientationGeomControls.length})</span>
              <span class="sp"></span>
              <HelpTip text="Horizontal/vertical flip, mirror, rotation, crop ROI, and sensor binning." />
            </summary>
            <div class="grp-body">
              {#each orientationGeomControls as ctl (ctl.name)}
                {@render renderStandardControl(ctl)}
              {/each}
            </div>
          </details>
        {/if}

        <!-- 4. Image Tuning -->
        {#if imageTuningControls.length > 0}
          <details class="grp-fold" open data-isp-group="tuning">
            <summary class="grp-sum">
              <span class="fold-chev" aria-hidden="true">▸</span>
              <Icon name="aperture" />
              <span>Image Tuning ({imageTuningControls.length})</span>
              <span class="sp"></span>
              <HelpTip text="Brightness, contrast, sharpness, denoise, gamma, HDR, and tone adjustments." />
            </summary>
            <div class="grp-body">
              {#each imageTuningControls as ctl (ctl.name)}
                {@render renderStandardControl(ctl)}
              {/each}
            </div>
          </details>
        {/if}

        <!-- 5. Sensor Hardware Controls (V4L2 device controls if present) -->
        {#if ispDeviceControls.length > 0}
          <details class="grp-fold" open data-isp-group="hardware">
            <summary class="grp-sum">
              <span class="fold-chev" aria-hidden="true">▸</span>
              <Icon name="sliders" />
              <span>Sensor Hardware Controls ({ispDeviceControls.length})</span>
              <span class="sp"></span>
              <HelpTip text="Hardware-specific V4L2 / sensor registers exposed by this camera driver." />
            </summary>
            <div class="grp-body">
              {#each ispDeviceControls as dctl (dctl.id)}
                {@render renderDeviceControl(dctl)}
              {/each}
            </div>
          </details>
        {/if}

        <!-- 6. Diagnostics (Collapsed by Default — Test Patterns) -->
        {#if diagStandardControls.length > 0 || diagDeviceControls.length > 0}
          <details class="grp-fold" data-diagnostics-accordion>
            <summary class="grp-sum">
              <span class="fold-chev" aria-hidden="true">▸</span>
              <Icon name="activity" />
              <span>Diagnostics ({diagStandardControls.length + diagDeviceControls.length})</span>
              <span class="sp"></span>
              <HelpTip text="Sensor hardware test pattern (0 = Off / Live)" />
            </summary>
            <div class="grp-body">
              {#each diagStandardControls as ctl (ctl.name)}
                {@render renderStandardControl(ctl)}
              {/each}
              {#each diagDeviceControls as dctl (dctl.id)}
                {@render renderDeviceControl(dctl)}
              {/each}
            </div>
          </details>
        {/if}

        {#if !styxLoading && styxStandardControls.length === 0 && styxDeviceControls.length === 0 && styxModes.length === 0}
          {#if styxReadError}
            <Notice tone="err" text={`Could not read the Styx controls: ${styxReadError}`} />
          {:else}
            <div class="note info" style="font-size:11px;line-height:1.45">
              This camera stream does not expose Styx ISP controls over Orion. Live preview, snapshot, and pop-out streaming remain active.
            </div>
          {/if}
        {/if}
      {/if}
    </div>
  </aside>
</div>

<style>
  .cam-workspace {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 356px;
    gap: 6px;
    overflow: hidden;
  }
  @media (max-width: 1020px) {
    .cam-workspace {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(200px, 1fr) minmax(220px, 0.92fr);
    }
  }
  .cam-main {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .cam-ph {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px 8px;
    min-height: 34px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex-shrink: 0;
  }
  .cam-ph-group {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    min-width: 0;
  }
  .cam-ph-left {
    flex: 0 1 auto;
  }
  .cam-picker {
    height: 24px;
    max-width: 220px;
    font-size: 11.5px;
    font-weight: 600;
    padding: 0 22px 0 7px;
  }
  .cam-ph-telemetry {
    flex: 0 1 auto;
    gap: 5px;
    justify-content: flex-start;
  }
  .cam-ph-acts {
    margin-left: auto;
    flex: 0 0 auto;
    justify-content: flex-end;
    gap: 4px;
  }
  .cam-side-ph {
    gap: 6px;
  }
  .cam-mini-sel {
    height: 24px;
    font-size: 11px;
    padding: 0 24px 0 8px;
  }
  .cam-enum-sel {
    height: 24px;
    font-size: 11px;
    padding: 0 22px 0 7px;
    max-width: 155px;
  }
  .cam-stage {
    position: relative;
    flex: 1;
    min-height: 150px;
    background: var(--bg);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .cam-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .cam-foot {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    font-size: 11px;
    color: var(--fg-faint);
    border-top: 1px solid var(--hairline);
    background: var(--inset);
    flex-shrink: 0;
    min-width: 0;
  }
  .ctl-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .grp-fold {
    border: 1px solid var(--hairline);
    border-radius: var(--r);
    background: var(--inset);
    padding: 0 10px;
  }
  .grp-sum {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 9px 0;
    font-size: 11px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-muted);
    cursor: pointer;
    user-select: none;
    list-style: none;
  }
  .grp-sum::-webkit-details-marker {
    display: none;
  }
  .fold-chev {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    font-size: 12px;
    color: var(--fg-muted);
    transition: transform 140ms ease, color 140ms ease;
    transform: rotate(0deg);
  }
  .grp-fold[open] > .grp-sum .fold-chev {
    transform: rotate(90deg);
    color: var(--accent-text);
  }
  .grp-body {
    display: flex;
    flex-direction: column;
    gap: 11px;
    padding: 10px 0 12px;
    border-top: 1px solid var(--hairline);
  }
  .ctl-card {
    padding: 10px 12px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    transition: background 140ms ease, border-color 140ms ease;
  }
  .ctl-row-wrap {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .ctl-range-block {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .ctl-range-block.ctl-auto-active {
    border-color: rgba(56, 189, 248, 0.35);
    background: var(--info-bg);
  }
  .ctl-slider-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
  }
  .ctl-meta-bar {
    display: flex;
    align-items: center;
    gap: 7px;
    min-height: 20px;
  }
  .auto-pill {
    display: inline-flex;
    align-items: center;
    padding: 2px 7px;
    border-radius: 999px;
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    border: 1px solid var(--glass-border);
    background: var(--glass);
    color: var(--fg-muted);
    cursor: pointer;
    flex-shrink: 0;
    transition: background 0.12s, color 0.12s, border-color 0.12s;
  }
  .auto-pill:hover:not(:disabled) {
    border-color: var(--info);
    color: var(--fg);
  }
  .auto-pill.on {
    background: var(--info);
    border-color: var(--info);
    color: var(--on-accent);
  }
  .auto-pill:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .auto-hint {
    font-size: 10px;
    color: var(--info-fg);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rst-slot {
    width: 24px;
    height: 24px;
    flex: 0 0 24px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .rst-slot-slider {
    margin-top: 2px;
  }
  .rst-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    border-radius: 4px;
    border: 1px solid var(--glass-border);
    background: var(--inset);
    color: var(--fg-muted);
    font-size: 11.5px;
    line-height: 1;
    cursor: pointer;
    flex-shrink: 0;
    padding: 0;
    transition: color 0.12s, border-color 0.12s, background 0.12s;
  }
  .rst-btn:hover {
    color: var(--accent-text);
    border-color: var(--accent);
    background: var(--glass-hover);
  }
  .reset-hidden {
    visibility: hidden;
    pointer-events: none;
  }
  .field-lbl {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
    color: var(--fg-muted);
  }
  .seg-mini {
    display: flex;
    gap: 4px;
  }
  .chk {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--fg);
    cursor: pointer;
  }
  .row-sel {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
    color: var(--fg-muted);
  }
  .sp {
    flex: 1;
  }
</style>
