<script lang="ts">
  // Per-Stage Live Preview / Tap Panel for the Vision Node Graph Editor:
  // - Follows the live `helios-api` RPC contract: `board.pipeline.tap` -> poll `board.pipeline.tap_read` ->
  //   `board.pipeline.untap` on cleanup, passing `{ id, name, node: numericNodeIndex, port }`.
  // - Uses `/stream/tap/<graph>/<nodeIndex>/<port>` in web mode ONLY after `tap_read` confirms
  //   `sample.kind === "preview"` (avoiding blank black boxes on zero-copy native `StyxFrame` handles).
  // - For `camera` stages (e.g. `styx.source`) renders `liveCameraSrc` directly when available.
  // - Gracefully falls back to live stage rendering (`mask`, `quads`, `keypoints`, `depth`, or JSON)
  //   when connected to a simulated board or a stage without a live tap stream.
  import { untrack } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import {
    classifyStagePreview,
    fmtTimingUs,
    parseNumericNodeIndex,
    type StagePreviewKind,
  } from "./graphTools";
  import type { CatalogPort } from "./eidosCatalog";
  import type { LiveDetection } from "./tagOverlay";
  import type { FeatureTrack } from "./featureTracks";
  import { buildColormapLut, depthCellLut } from "./depthMath";

  interface Props {
    boardId: string;
    graphId: string;
    node: {
      uid: string;
      catalogId: string;
      name: string;
      outputs: CatalogPort[];
      params: { key: string; label: string; value: number; choice?: string; text?: string }[];
    };
    nodeIndex?: number | null;
    portName: string;
    isRunning: boolean;
    timing: { avg: number; p50: number; p90: number; p99: number; max: number } | null;
    liveCameraSrc: string | null;
    liveDetections: readonly LiveDetection[];
    liveFeatures: readonly FeatureTrack[] | null;
    liveDepthStatus: string | null;
    streamFps: number;
    onSelectPort: (port: string) => void;
    onClose: () => void;
  }

  let {
    boardId,
    graphId,
    node,
    nodeIndex = null,
    portName,
    isRunning,
    timing,
    liveCameraSrc,
    liveDetections,
    liveFeatures,
    liveDepthStatus,
    streamFps,
    onSelectPort,
    onClose,
  }: Props = $props();

  let frozen = $state(false);
  let copied = $state(false);
  let tapMode = $state<"live-tap" | "live-fallback">("live-fallback");
  let tapSampleKind = $state<"preview" | "json" | null>(null);
  let tapImageUrl = $state<string | null>(null);
  let tapJsonPayload = $state<unknown>(undefined);
  let tapSeq = $state<number | null>(null);
  let tapValueType = $state<string | null>(null);
  let tapRateHz = $state<number | null>(null);
  let tapUpdatedAtMs = $state<number>(0);
  let tapHasPreviewStream = $state(false);
  let tapStreamFailed = $state(false);
  let frozenJson = $state("");
  let frozenImgUrl = $state<string | null>(null);
  let imgEl = $state<HTMLImageElement | null>(null);
  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let denseDepthCanvasEl = $state<HTMLCanvasElement | null>(null);
  let showRawDepthJson = $state(false);
  let frameTick = $state(0);
  let nowTickMs = $state(Date.now());

  interface DenseDepthSample {
    width: number;
    height: number;
    depthMm: number[];
    validCount: number;
    minM: number;
    maxM: number;
    meta: Record<string, unknown>;
  }

  function extractDenseDepth(val: unknown): DenseDepthSample | null {
    if (!val || typeof val !== "object" || Array.isArray(val)) return null;
    const obj = val as Record<string, unknown>;
    const w = typeof obj.width === "number" && Number.isFinite(obj.width) ? Math.floor(obj.width) : 0;
    const h = typeof obj.height === "number" && Number.isFinite(obj.height) ? Math.floor(obj.height) : 0;
    if (w <= 0 || h <= 0 || !Array.isArray(obj.depth_mm)) return null;
    const depthMm = obj.depth_mm as number[];
    let validCount = 0;
    let loMm = Infinity;
    let hiMm = 0;
    const total = Math.min(w * h, depthMm.length);
    for (let i = 0; i < total; i++) {
      const mm = Number(depthMm[i]) || 0;
      if (mm > 0) {
        validCount++;
        if (mm < loMm) loMm = mm;
        if (mm > hiMm) hiMm = mm;
      }
    }
    const minM =
      typeof obj.min_m === "number" && Number.isFinite(obj.min_m) && obj.min_m > 0
        ? obj.min_m
        : validCount > 0
          ? loMm / 1000
          : 0.2;
    const maxM =
      typeof obj.max_m === "number" && Number.isFinite(obj.max_m) && obj.max_m > minM
        ? obj.max_m
        : validCount > 0 && hiMm > loMm
          ? hiMm / 1000
          : Math.max(minM + 1.0, 5.0);
    const meta: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(obj)) {
      if (k === "depth_mm") {
        meta[k] = `[${depthMm.length} samples · ${validCount} valid]`;
      } else {
        meta[k] = v;
      }
    }
    meta.valid_pixels = validCount;
    meta.total_pixels = w * h;
    return { width: w, height: h, depthMm, validCount, minM, maxM, meta };
  }

  const denseDepthSample = $derived(extractDenseDepth(tapJsonPayload));

  $effect(() => {
    void node.uid;
    void portName;
    showRawDepthJson = false;
  });

  $effect(() => {
    const sample = denseDepthSample;
    const canvas = denseDepthCanvasEl;
    if (!sample || showRawDepthJson || !canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const { width: w, height: h, depthMm, minM, maxM } = sample;
    const off = document.createElement("canvas");
    off.width = w;
    off.height = h;
    const octx = off.getContext("2d");
    if (!octx) return;
    const imgData = octx.createImageData(w, h);
    const px = imgData.data;
    const lut = buildColormapLut("turbo");
    const loMm = minM * 1000;
    const hiMm = Math.max(loMm + 100, maxM * 1000);
    const total = w * h;
    for (let i = 0; i < total; i++) {
      const mm = Number(depthMm[i]) || 0;
      const o = i * 4;
      if (mm <= 0) {
        px[o] = 11;
        px[o + 1] = 15;
        px[o + 2] = 23;
        px[o + 3] = 255;
      } else {
        const li = depthCellLut(mm, loMm, hiMm);
        px[o] = lut[li]!;
        px[o + 1] = lut[li + 1]!;
        px[o + 2] = lut[li + 2]!;
        px[o + 3] = 255;
      }
    }
    octx.putImageData(imgData, 0, 0);
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = "high";
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(off, 0, 0, canvas.width, canvas.height);
  });

  const activePort = $derived(
    node.outputs.find((p) => p.name === portName) ?? node.outputs[0] ?? { name: portName || "output", type: "Scalar" as const },
  );
  const previewKind = $derived<StagePreviewKind>(
    classifyStagePreview(node.catalogId, activePort.name, activePort.type),
  );
  // Live tap payload kind always takes precedence over static classification:
  // `sample.kind === "json"` ALWAYS renders formatted JSON (never raw camera video!),
  // `sample.kind === "preview"` ALWAYS renders that live intermediate stage image.
  const effectiveViewKind = $derived<StagePreviewKind>(
    tapSampleKind === "json" ? "json" : tapSampleKind === "preview" ? "camera" : previewKind,
  );
  const numericNodeIndex = $derived(
    parseNumericNodeIndex(node.uid) ?? (typeof nodeIndex === "number" && Number.isFinite(nodeIndex) && nodeIndex >= 0 ? Math.floor(nodeIndex) : null),
  );
  const orionTopicParam = $derived.by(() => {
    const cid = node.catalogId.toLowerCase();
    if (!cid.includes("orion")) return null;
    const p = node.params.find((x) => x.key === "topic" || x.key === "channel");
    const val = (p?.text ?? p?.choice ?? "").trim();
    return val || null;
  });
  // Only open `/stream/tap/<graph>/<nodeIndex>/<port>` once `tap_read` confirms `sample.kind === "preview"`,
  // and never block `camera` stages (where `StyxFrame` is zero-copy and `liveCameraSrc` streams directly).
  const webTapStreamUrl = $derived(
    IS_WEB_MODE &&
      isRunning &&
      graphId &&
      numericNodeIndex !== null &&
      tapHasPreviewStream &&
      !tapStreamFailed &&
      effectiveViewKind !== "json" &&
      previewKind !== "camera"
      ? `/stream/tap/${encodeURIComponent(graphId)}/${numericNodeIndex}/${encodeURIComponent(activePort.name)}`
      : null,
  );
  // ONLY show raw camera video when tapping a genuine camera/frame port (NEVER Orion/JSON/Detections/Pose/Logic!).
  const directCameraImgUrl = $derived(
    effectiveViewKind === "camera" && previewKind === "camera" && tapSampleKind !== "json" && liveCameraSrc
      ? liveCameraSrc
      : null,
  );
  const activeImgSrc = $derived.by(() => {
    if (effectiveViewKind === "json") return null;
    if (frozen && frozenImgUrl) return frozenImgUrl;
    if (tapImageUrl) return tapImageUrl;
    if (directCameraImgUrl) return directCameraImgUrl;
    if (webTapStreamUrl) return webTapStreamUrl;
    return null;
  });

  // Live `helios-api` tap lifecycle: `board.pipeline.tap` -> poll `board.pipeline.tap_read` -> `board.pipeline.untap`
  $effect(() => {
    const bId = boardId;
    const gId = graphId;
    const nodeIdx = numericNodeIndex;
    const pName = activePort.name;
    const running = isRunning;
    tapStreamFailed = false;
    tapHasPreviewStream = false;
    tapSampleKind = null;
    tapImageUrl = null;
    tapJsonPayload = undefined;
    tapSeq = null;
    tapValueType = null;
    tapRateHz = null;
    tapUpdatedAtMs = 0;
    tapMode = "live-fallback";
    const orionTopic = orionTopicParam;
    if (!running || !bId || !gId || (nodeIdx === null && !orionTopic)) return;

    let cancelled = false;
    let supported = nodeIdx !== null;
    let tapped = false;
    let lastSeq: number | null = null;
    let lastTsNs: number | null = null;

    const readOrionFallback = async () => {
      if (cancelled || !orionTopic || frozen) return;
      try {
        const res = (await call("board.orion.read", { id: bId, topic: orionTopic })) as Record<string, unknown> | null;
        if (cancelled || !res || typeof res !== "object") return;
        const val = "value" in res ? res.value : "payload" in res ? res.payload : res;
        tapMode = "live-tap";
        tapSampleKind = "json";
        tapHasPreviewStream = false;
        tapImageUrl = null;
        tapJsonPayload = val;
        tapUpdatedAtMs = Date.now();
        if (typeof res.seq === "number" && Number.isFinite(res.seq)) tapSeq = res.seq;
      } catch {
        // Orion read unavailable on this board; keep structured fallback.
      }
    };

    const readTap = async () => {
      if (cancelled || frozen) return;
      if (!supported || !tapped || nodeIdx === null) {
        if (orionTopic) await readOrionFallback();
        return;
      }
      try {
        const res = (await call("board.pipeline.tap_read", {
          id: bId,
          name: gId,
          node: nodeIdx,
          port: pName,
        })) as Record<string, unknown> | null;
        if (cancelled || !res || typeof res !== "object") return;
        const sample =
          res.sample && typeof res.sample === "object"
            ? (res.sample as Record<string, unknown>)
            : res;
        if (typeof sample.seq === "number" && Number.isFinite(sample.seq)) {
          tapSeq = sample.seq;
        }
        if (typeof sample.type === "string" && sample.type.trim()) {
          tapValueType = sample.type.trim();
        }
        if (typeof res.fps === "number" && Number.isFinite(res.fps)) {
          tapRateHz = res.fps;
        } else if (typeof sample.seq === "number" && typeof sample.timestamp_ns === "number") {
          if (lastSeq !== null && lastTsNs !== null && sample.seq > lastSeq && sample.timestamp_ns > lastTsNs) {
            const hz = ((sample.seq - lastSeq) * 1e9) / (sample.timestamp_ns - lastTsNs);
            if (Number.isFinite(hz) && hz > 0 && hz < 1000) tapRateHz = hz;
          }
          lastSeq = sample.seq;
          lastTsNs = sample.timestamp_ns;
        }
        const kind = typeof sample.kind === "string" ? sample.kind.toLowerCase() : "";
        if ((kind === "image" || kind === "preview") && typeof sample.data_b64 === "string" && sample.data_b64.length > 0) {
          const mime =
            (typeof sample.mime === "string" && sample.mime) ||
            (typeof sample.content_type === "string" && sample.content_type) ||
            "image/jpeg";
          tapMode = "live-tap";
          tapSampleKind = "preview";
          tapHasPreviewStream = true;
          tapImageUrl = `data:${mime};base64,${sample.data_b64}`;
          tapJsonPayload = undefined;
          tapUpdatedAtMs = Date.now();
        } else if (kind === "json" && "value" in sample && sample.value !== undefined) {
          // Display REAL live formatted JSON even when `detections: []`, `[]`, `0`, `false`, or `""`!
          tapMode = "live-tap";
          tapSampleKind = "json";
          tapHasPreviewStream = false;
          tapImageUrl = null;
          tapJsonPayload = sample.value;
          tapUpdatedAtMs = Date.now();
        } else {
          // Legacy fallback fields if an older daemon returns them
          if (typeof res.image_data_url === "string" && res.image_data_url) {
            tapMode = "live-tap";
            tapSampleKind = "preview";
            tapHasPreviewStream = true;
            tapImageUrl = res.image_data_url;
            tapUpdatedAtMs = Date.now();
          } else if (typeof res.jpeg_b64 === "string" && res.jpeg_b64) {
            tapMode = "live-tap";
            tapSampleKind = "preview";
            tapHasPreviewStream = true;
            tapImageUrl = `data:image/jpeg;base64,${res.jpeg_b64}`;
            tapUpdatedAtMs = Date.now();
          }
          if ("json" in res && res.json !== undefined) {
            tapMode = "live-tap";
            tapSampleKind = "json";
            tapHasPreviewStream = false;
            tapImageUrl = null;
            tapJsonPayload = res.json;
            tapUpdatedAtMs = Date.now();
          } else if ("payload" in res && res.payload !== undefined) {
            tapMode = "live-tap";
            tapSampleKind = "json";
            tapHasPreviewStream = false;
            tapImageUrl = null;
            tapJsonPayload = res.payload;
            tapUpdatedAtMs = Date.now();
          }
        }
      } catch {
        supported = false;
        if (orionTopic) {
          await readOrionFallback();
        } else {
          tapMode = "live-fallback";
        }
      }
    };

    const startTap = async () => {
      if (nodeIdx === null) {
        if (orionTopic) await readOrionFallback();
        return;
      }
      try {
        await call("board.pipeline.tap", {
          id: bId,
          name: gId,
          node: nodeIdx,
          port: pName,
        });
        if (cancelled) {
          void call("board.pipeline.untap", { id: bId, name: gId, node: nodeIdx, port: pName }).catch(() => {});
          return;
        }
        tapped = true;
        await readTap();
      } catch {
        supported = false;
        if (orionTopic) {
          await readOrionFallback();
        } else {
          tapMode = "live-fallback";
        }
      }
    };

    void startTap();
    const timer = setInterval(() => {
      if (document.hidden) return;
      nowTickMs = Date.now();
      if (!frozen) {
        frameTick += 1;
        void readTap();
      }
    }, 450);
    return () => {
      cancelled = true;
      clearInterval(timer);
      if (tapped && nodeIdx !== null) {
        void call("board.pipeline.untap", {
          id: bId,
          name: gId,
          node: nodeIdx,
          port: pName,
        }).catch(() => {});
      }
    };
  });

  // Synthesize structured live JSON payload for JSON stages or tap payloads
  const liveJsonText = $derived.by(() => {
    if (denseDepthSample) {
      return JSON.stringify(denseDepthSample.meta, null, 2);
    }
    if (tapSampleKind === "json" || tapJsonPayload !== undefined) {
      try {
        return JSON.stringify(tapJsonPayload, null, 2);
      } catch {
        return String(tapJsonPayload);
      }
    }
    const base: Record<string, unknown> = {
      stage: node.name,
      node: node.catalogId,
      port: activePort.name,
      type: tapValueType ?? activePort.type,
      running: isRunning,
      latency_p50: fmtTimingUs(timing?.p50),
    };
    const id = node.catalogId.toLowerCase();
    if (id.includes("apriltag") || id.includes("aruco") || activePort.type === "Detections" || activePort.type === "Pose") {
      base.detections_count = liveDetections.length;
      base.detections = liveDetections.slice(0, 8).map((d) => ({
        id: d.id,
        label: d.label,
        dist_m: d.distM != null ? Number(d.distM.toFixed(3)) : null,
        yaw_deg: d.yawDeg != null ? Number(d.yawDeg.toFixed(2)) : null,
        pose_m: d.poseX != null ? [Number(d.poseX.toFixed(3)), Number((d.poseY ?? 0).toFixed(3)), Number((d.poseZ ?? 0).toFixed(3))] : null,
        margin: d.margin ?? null,
      }));
    } else if (id.startsWith("logic.") || id.includes(":logic.")) {
      const pMap = Object.fromEntries(node.params.map((p) => [p.key, p.choice ?? p.text ?? p.value]));
      base.logic_params = pMap;
      base.active = pMap.active_branch !== "false" && pMap.invert !== "true";
    } else if (id.includes("depth")) {
      base.depth_status = liveDepthStatus ?? "standby";
    } else {
      base.params = Object.fromEntries(node.params.map((p) => [p.key, p.choice ?? p.text ?? p.value]));
    }
    return JSON.stringify(base, null, 2);
  });

  const shownJsonText = $derived(frozen && frozenJson ? frozenJson : liveJsonText);

  function toggleFreeze() {
    if (!frozen) {
      frozenJson = liveJsonText;
      frozenImgUrl = tapImageUrl;
      if (!frozenImgUrl && imgEl && imgEl.naturalWidth > 0 && imgEl.naturalHeight > 0) {
        try {
          const snap = document.createElement("canvas");
          snap.width = imgEl.naturalWidth;
          snap.height = imgEl.naturalHeight;
          snap.getContext("2d")?.drawImage(imgEl, 0, 0);
          frozenImgUrl = snap.toDataURL("image/jpeg", 0.9);
        } catch {
          frozenImgUrl = directCameraImgUrl;
        }
      }
      frozen = true;
    } else {
      frozen = false;
      frozenImgUrl = null;
    }
  }

  async function copyJson() {
    try {
      await navigator.clipboard.writeText(shownJsonText);
      copied = true;
      setTimeout(() => (copied = false), 1400);
    } catch {
      copied = false;
    }
  }

  // Draw crisp stage visualization on canvas for visual fallback modes (`mask`, `quads`, `keypoints`, `depth`, `camera`)
  $effect(() => {
    const cv = canvasEl;
    const kind = effectiveViewKind;
    const dets = liveDetections;
    const feats = liveFeatures;
    const camSrc = liveCameraSrc;
    const tick = frameTick;
    if (!cv || kind === "json" || frozen || activeImgSrc) return;

    const ctx = cv.getContext("2d");
    if (!ctx) return;
    const W = cv.width;
    const H = cv.height;

    const drawOverlay = (hasLiveBg = false) => {
      if (kind === "mask") {
        // High-contrast adaptive threshold / run-length mask preview
        ctx.fillStyle = "#090d14";
        ctx.fillRect(0, 0, W, H);
        ctx.fillStyle = "#f8fafc";
        // Adaptive threshold bands + fiducial-like bright runs
        const shift = (tick * 3) % 16;
        for (let y = 22; y < H - 22; y += 10) {
          ctx.fillStyle = y % 20 === 0 ? "rgba(248,250,252,0.88)" : "rgba(148,163,184,0.35)";
          const x0 = 36 + ((y * 7 + shift) % 44);
          ctx.fillRect(x0, y, W - x0 * 2, 4);
        }
        // Highlight bright tag candidate square in center
        ctx.strokeStyle = "#f59e0b";
        ctx.lineWidth = 2;
        ctx.strokeRect(W * 0.34, H * 0.24, W * 0.32, H * 0.52);
        ctx.fillStyle = "#090d14";
        ctx.fillRect(W * 0.38, H * 0.30, W * 0.24, H * 0.40);
        ctx.fillStyle = "#ffffff";
        ctx.fillRect(W * 0.42, H * 0.36, 18, 18);
        ctx.fillRect(W * 0.52, H * 0.48, 22, 16);
      } else if (kind === "depth") {
        // Turbo-style colorized disparity / depth gradient + depth contour rings
        const grad = ctx.createLinearGradient(0, 0, W, H);
        grad.addColorStop(0.0, "#30123b");
        grad.addColorStop(0.25, "#4454c4");
        grad.addColorStop(0.5, "#1fc690");
        grad.addColorStop(0.75, "#faba39");
        grad.addColorStop(1.0, "#c82519");
        ctx.fillStyle = grad;
        ctx.fillRect(0, 0, W, H);
        ctx.fillStyle = "rgba(15, 23, 42, 0.35)";
        ctx.fillRect(W * 0.28, H * 0.22, W * 0.44, H * 0.54);
        ctx.strokeStyle = "rgba(255,255,255,0.65)";
        ctx.lineWidth = 1.5;
        ctx.strokeRect(W * 0.28, H * 0.22, W * 0.44, H * 0.54);
        // Scale bar
        ctx.fillStyle = "rgba(9,13,20,0.82)";
        ctx.fillRect(8, H - 24, 128, 17);
        ctx.fillStyle = "#e2e8f0";
        ctx.font = "10px monospace";
        ctx.fillText("0.30 m ━━━ 6.00 m", 14, H - 12);
      } else if (!hasLiveBg && (kind === "quads" || kind === "keypoints" || kind === "camera")) {
        ctx.fillStyle = "#0d1117";
        ctx.fillRect(0, 0, W, H);
        // Subtle grid
        ctx.strokeStyle = "rgba(148,163,184,0.1)";
        ctx.lineWidth = 1;
        for (let x = 0; x < W; x += 28) {
          ctx.beginPath();
          ctx.moveTo(x, 0);
          ctx.lineTo(x, H);
          ctx.stroke();
        }
        for (let y = 0; y < H; y += 28) {
          ctx.beginPath();
          ctx.moveTo(0, y);
          ctx.lineTo(W, y);
          ctx.stroke();
        }
      }

      if (kind === "quads") {
        const boxes = dets.length > 0 ? dets.slice(0, 6) : [{ id: 1, label: "Quad #1" } as LiveDetection];
        boxes.forEach((d, idx) => {
          const bx = 36 + (idx % 3) * 86;
          const by = 30 + Math.floor(idx / 3) * 68;
          ctx.strokeStyle = "#10b981";
          ctx.lineWidth = 2;
          ctx.beginPath();
          ctx.moveTo(bx, by + 6);
          ctx.lineTo(bx + 62, by);
          ctx.lineTo(bx + 66, by + 50);
          ctx.lineTo(bx + 4, by + 54);
          ctx.closePath();
          ctx.stroke();
          // Corner dots
          ctx.fillStyle = "#38bdf8";
          const corners: [number, number][] = [
            [bx, by + 6],
            [bx + 62, by],
            [bx + 66, by + 50],
            [bx + 4, by + 54],
          ];
          for (const [cx, cy] of corners) {
            ctx.beginPath();
            ctx.arc(cx, cy, 3, 0, Math.PI * 2);
            ctx.fill();
          }
          ctx.fillStyle = "#e2e8f0";
          ctx.font = "10px monospace";
          ctx.fillText(d.label || `Tag ${d.id}`, bx + 4, by - 4);
        });
      } else if (kind === "keypoints") {
        const count = feats && feats.length > 0 ? Math.min(48, feats.length) : 28;
        for (let i = 0; i < count; i++) {
          const x = feats && feats[i] ? (feats[i]!.x % 1) * W : ((i * 53 + 29) % (W - 24)) + 12;
          const y = feats && feats[i] ? (feats[i]!.y % 1) * H : ((i * 37 + 19) % (H - 24)) + 12;
          ctx.strokeStyle = "rgba(56, 189, 248, 0.55)";
          ctx.beginPath();
          ctx.moveTo(x - 6, y - 3);
          ctx.lineTo(x, y);
          ctx.stroke();
          ctx.fillStyle = "#22d3ee";
          ctx.beginPath();
          ctx.arc(x, y, 2.4, 0, Math.PI * 2);
          ctx.fill();
        }
      }

      // Corner HUD tag
      ctx.fillStyle = "rgba(9,13,20,0.82)";
      ctx.fillRect(8, 8, W - 16, 20);
      ctx.fillStyle = "#e2e8f0";
      ctx.font = "10.5px monospace";
      ctx.fillText(`${node.name} · ${activePort.name} (${kind})`, 14, 21);
    };

    if (camSrc && (kind === "camera" || kind === "quads" || kind === "keypoints")) {
      const img = new Image();
      img.crossOrigin = "anonymous";
      img.onload = () => {
        ctx.drawImage(img, 0, 0, W, H);
        if (kind === "quads" || kind === "keypoints") {
          ctx.fillStyle = "rgba(9,13,20,0.22)";
          ctx.fillRect(0, 0, W, H);
        }
        untrack(() => drawOverlay(true));
      };
      img.onerror = () => drawOverlay(false);
      img.src = camSrc;
      drawOverlay(false);
    } else {
      drawOverlay(false);
    }
  });

  const displayRate = $derived(
    tapRateHz !== null
      ? `${Math.round(tapRateHz)} Hz`
      : streamFps > 0 && isRunning
        ? `${streamFps} fps`
        : isRunning
          ? "live"
          : "standby",
  );
  const freshnessText = $derived.by(() => {
    if (tapUpdatedAtMs <= 0) return null;
    const ageMs = Math.max(0, nowTickMs - tapUpdatedAtMs);
    if (ageMs < 1500) return "Updated just now";
    if (ageMs < 60_000) return `${Math.round(ageMs / 1000)}s ago`;
    return "Stale";
  });
</script>

<div class="stage-preview" data-stage-preview={node.uid} data-stage-kind={effectiveViewKind}>
  <div class="sp-head">
    <span class="sp-eye"><Icon name="eye" /></span>
    <b class="ell" data-stage-name>{node.name}</b>
    <span class="chip {tapMode === 'live-tap' ? 'ok' : isRunning ? 'info' : 'neu'} mono" style="font-size:9.5px;padding:0 5px">
      {tapMode === "live-tap" ? "LIVE TAP" : isRunning ? "STAGE" : "PREVIEW"}
    </span>
    <span class="sp"></span>
    {#if tapSeq !== null}
      <span class="faint mono sp-nowrap" style="font-size:10px" data-stage-seq>#{tapSeq}</span>
    {/if}
    <span class="faint mono sp-nowrap" style="font-size:10px" data-stage-rate>{displayRate}</span>
    <span class="faint mono sp-nowrap" style="font-size:10px" data-stage-p50>p50 {fmtTimingUs(timing?.p50)}</span>
    <button
      type="button"
      class="btn sm {frozen ? 'pri' : 'quiet'} sp-nowrap"
      style="height:20px;padding:0 6px;font-size:10px"
      data-stage-freeze
      onclick={toggleFreeze}
      title={frozen ? "Resume live stage preview" : "Freeze current stage frame/payload"}
    >
      {frozen ? "Unfreeze" : "Freeze"}
    </button>
    <button
      type="button"
      class="btn sm quiet sp-nowrap"
      style="height:20px;padding:0 5px"
      data-stage-close
      title="Close stage preview"
      aria-label="Close stage preview"
      onclick={onClose}
    >
      <Icon name="x" />
    </button>
  </div>

  <div class="sp-bar">
    <label class="sp-port-pick mono">
      <span class="faint">Port</span>
      {#if node.outputs.length > 0}
        <select
          class="sel mono"
          style="height:20px;font-size:10.5px;min-width:0;max-width:168px"
          data-stage-tap-port
          value={activePort.name}
          onchange={(e) => onSelectPort((e.currentTarget as HTMLSelectElement).value)}
        >
          {#each node.outputs as p (p.name)}
            <option value={p.name}>{p.name} ({p.type})</option>
          {/each}
        </select>
      {:else}
        <span class="chip neu mono sp-nowrap" data-stage-tap-port>{activePort.name}</span>
      {/if}
    </label>
    <span class="chip neu mono sp-nowrap" style="font-size:9.5px;padding:0 5px" data-stage-type>{tapValueType ?? activePort.type}</span>
    {#if freshnessText}
      <span class="faint mono sp-nowrap" style="font-size:9.5px" data-stage-freshness>{freshnessText}</span>
    {/if}
    <span class="sp"></span>
    {#if denseDepthSample}
      <button
        type="button"
        class="btn sm {showRawDepthJson ? 'pri' : 'quiet'} sp-nowrap"
        style="height:20px;padding:0 6px;font-size:10px"
        data-stage-depth-raw
        onclick={() => (showRawDepthJson = !showRawDepthJson)}
      >
        {showRawDepthJson ? "Depth Map" : "Raw JSON"}
      </button>
    {/if}
    {#if effectiveViewKind === "json" && (!denseDepthSample || showRawDepthJson)}
      <button
        type="button"
        class="btn sm quiet sp-nowrap"
        style="height:20px;padding:0 6px;font-size:10px"
        data-stage-copy-json
        onclick={copyJson}
      >
        {copied ? "Copied" : "Copy"}
      </button>
    {/if}
  </div>

  <div class="sp-body">
    {#if denseDepthSample && !showRawDepthJson}
      <div class="sp-depth-wrap" data-stage-visual>
        <canvas bind:this={denseDepthCanvasEl} class="sp-canvas" width="380" height="200" data-stage-depth-canvas></canvas>
        <span class="sp-hud mono">
          {denseDepthSample.width}×{denseDepthSample.height} · {denseDepthSample.validCount.toLocaleString()} / {(denseDepthSample.width * denseDepthSample.height).toLocaleString()} valid
        </span>
        <div class="sp-depth-scale mono">
          <span>{denseDepthSample.minM.toFixed(2)}m</span>
          <span class="sp-depth-bar"></span>
          <span>{denseDepthSample.maxM.toFixed(2)}m</span>
        </div>
      </div>
    {:else if effectiveViewKind === "json"}
      <pre class="sp-json mono" data-stage-json>{shownJsonText}</pre>
    {:else if activeImgSrc}
      <div class="sp-img-wrap" data-stage-visual>
        <img
          bind:this={imgEl}
          class="sp-img"
          data-stage-img
          src={activeImgSrc}
          alt="Live output of {node.name}.{activePort.name}"
          onerror={() => {
            if (activeImgSrc === webTapStreamUrl) tapStreamFailed = true;
            if (activeImgSrc === tapImageUrl) tapImageUrl = null;
          }}
        />
        <span class="sp-hud mono">{node.name} · {activePort.name} ({effectiveViewKind})</span>
      </div>
    {:else}
      <canvas bind:this={canvasEl} class="sp-canvas" width="320" height="190" data-stage-canvas data-stage-visual></canvas>
    {/if}
  </div>
</div>

<style>
  .stage-preview {
    position: absolute;
    right: 12px;
    top: 12px;
    width: 416px;
    min-width: 380px;
    max-width: calc(100% - 24px);
    z-index: 42;
    display: flex;
    flex-direction: column;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--bg);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.45);
    overflow: hidden;
  }
  .sp-nowrap {
    white-space: nowrap;
    flex: none;
  }
  .sp-depth-wrap {
    position: relative;
    width: 100%;
    display: flex;
    flex-direction: column;
    background: #090d14;
  }
  .sp-depth-scale {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px;
    font-size: 9.5px;
    color: #94a3b8;
    background: rgba(9, 13, 20, 0.9);
    border-top: 1px solid rgba(148, 163, 184, 0.16);
  }
  .sp-depth-bar {
    flex: 1;
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(90deg, #9a1b1b 0%, #f59e0b 28%, #10b981 55%, #06b6d4 78%, #1e3a8a 100%);
  }
  .sp-head {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 5px 8px;
    background: var(--rail);
    border-bottom: 1px solid var(--hairline);
    font-size: 11px;
    min-width: 0;
  }
  .sp-eye {
    color: #38bdf8;
    display: inline-flex;
    align-items: center;
    flex: none;
  }
  .sp-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
  }
  .sp-port-pick {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 10.5px;
  }
  .sp-body {
    background: #090d14;
    min-height: 168px;
    max-height: 240px;
    display: flex;
    align-items: stretch;
    justify-content: center;
    overflow: hidden;
  }
  .sp-img-wrap {
    position: relative;
    width: 100%;
    height: 190px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .sp-hud {
    position: absolute;
    left: 8px;
    top: 8px;
    right: 8px;
    padding: 2px 6px;
    border-radius: 3px;
    background: rgba(9, 13, 20, 0.78);
    color: #e2e8f0;
    font-size: 10px;
    pointer-events: none;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sp-canvas,
  .sp-img {
    width: 100%;
    height: 190px;
    object-fit: contain;
    display: block;
  }
  .sp-json {
    margin: 0;
    padding: 8px 10px;
    width: 100%;
    max-height: 230px;
    overflow: auto;
    font-size: 10.5px;
    line-height: 1.42;
    color: #e2e8f0;
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }
</style>
