<script lang="ts" module>
  import type { BoardCamera } from "../board/types";

  export type ResultsMode = "depth" | "field" | "split" | "detections";
  export type CameraStream = BoardCamera;
</script>

<script lang="ts">
  // Unified Pipeline Results Workspace (`ResultsWorkspace.svelte`):
  // - Marries `3D Field & Localization`, `3D Depth`, `Split`, and `Detections` into ONE
  //   pipeline-driven output workspace with a compact single-row 38 px mode switcher.
  // - Keep-alive sub-views: once `Field3DWorkspace` or `Depth3DWorkspace` has been viewed,
  //   it stays mounted and toggles `display: none` + `active={...}` so mode switches take
  //   < 5 ms with ZERO WebGL context teardown/re-initialization and 0% idle GPU usage.
  import { untrack } from "svelte";
  import { followBoardTopic } from "../api/live";
  import Icon from "../ui/Icon.svelte";
  import Lazy from "../ui/Lazy.svelte";
  import PrefsControls from "../ui/PrefsControls.svelte";
  import { extractQuat, extractVec3, normalizeTagFamily, wpiQuatToRpyDeg } from "./localizationMath";
  import { CameraResults, tagCamera } from "./cameraResults";
  import { camerasMatch } from "./cameraMatch";
  import type { MlClassScore, MlDetection, MlPayload, MlTimingUs } from "./MlOverlay.svelte";
  import type { ResultTab } from "./ActivePipelinesBar.svelte";

  const loadField3D = () => import("./Field3DWorkspace.svelte");
  const loadDepth3D = () => import("./Depth3DWorkspace.svelte");

  let {
    boardId,
    boardName = "",
    cameras = [],
    active = true,
    initialMode,
    onNavigate,
  }: {
    boardId: string;
    boardName?: string;
    cameras?: CameraStream[];
    active?: boolean;
    initialMode?: ResultsMode;
    onNavigate?: (ws: any) => void;
  } = $props();

  const displayBoardName = $derived(boardName || boardId || "Board");

  let mode = $state<ResultsMode>(untrack(() => initialMode ?? "field"));
  let prevInitialMode: ResultsMode | undefined = untrack(() => initialMode);

  $effect(() => {
    if (initialMode !== undefined && initialMode !== prevInitialMode) {
      prevInitialMode = initialMode;
      mode = initialMode;
    }
  });

  // Lazy-mount 3D sub-views on first visit, then keep them alive for < 5 ms tab switching.
  let fieldMounted = $state(untrack(() => mode === "field" || mode === "split"));
  let depthMounted = $state(untrack(() => mode === "depth" || mode === "split"));

  $effect(() => {
    if (mode === "field" || mode === "split") fieldMounted = true;
    if (mode === "depth" || mode === "split") depthMounted = true;
  });

  function handleChildNavigate(ws: ResultTab | string) {
    if (ws === "field") {
      mode = "field";
      return;
    }
    if (ws === "depth3d" || ws === "depth") {
      mode = "depth";
      return;
    }
    onNavigate?.(ws);
  }

  // ---------------------------------------------------------------------------
  // Live telemetry & Detections readout state (strictly zero fake data!)
  // ---------------------------------------------------------------------------

  type LiveTagRow = {
    key: string;
    id: number;
    // null when the board did not report the family or camera.
    family: string | null;
    camera: string | null;
    distM: number | null;
    x: number | null;
    y: number | null;
    z: number | null;
    yawDeg: number | null;
    pitchDeg: number | null;
    margin: number | null;
  };

  type LivePoseSummary = {
    x: number;
    y: number;
    z: number;
    headingDeg: number | null;
    source: string | null;
    inliers: number | null;
    rmsPx: number | null;
    disambiguated: boolean;
  };

  type LiveRunSummary = {
    graph: string;
    camera: string | null;
    rateHz: number | null;
  };

  let activeRuns = $state<LiveRunSummary[]>([]);
  let activeGraph = $state<string | null>(null);
  let detRateHz = $state<number | null>(null);
  /** What each of the board's cameras found last. */
  const cameraResults = new CameraResults<{ pose: LivePoseSummary | null; refused: string | null; rows: LiveTagRow[] }>();
  let livePose = $state<LivePoseSummary | null>(null);
  /** Why the board did not call the robot's pose valid (its `why`), when no camera gives a valid one. */
  let refusedPose = $state<string | null>(null);
  let tagRows = $state<LiveTagRow[]>([]);
  let mlPayload = $state<MlPayload | null>(null);
  let mlDetections = $state<MlDetection[]>([]);
  let mlClasses = $state<MlClassScore[]>([]);
  let depthPtsCount = $state(0);
  let depthGridRes = $state<string | null>(null);
  let hasDepthLive = $state(false);
  let detRxAtMs = 0;
  let depthRxAtMs = 0;
  let lastUpdateMs = $state(0);
  // True while a detections sample is live; cleared when it stops or goes stale.
  let detLive = $state(false);

  const STALE_MS = 2500;

  function clearDetectionsState() {
    detLive = false;
    activeRuns = [];
    activeGraph = null;
    detRateHz = null;
    cameraResults.clear();
    livePose = null;
    refusedPose = null;
    tagRows = [];
    mlPayload = null;
    mlDetections = [];
    mlClasses = [];
    detRxAtMs = 0;
  }

  function clearDepthStatus() {
    depthPtsCount = 0;
    depthGridRes = null;
    hasDepthLive = false;
    depthRxAtMs = 0;
  }

  function parseDepthMeta(raw: unknown) {
    if (!raw || typeof raw !== "object") return;
    const d = raw as Record<string, unknown>;
    depthRxAtMs = performance.now();
    hasDepthLive = true;
    const gw = typeof d.grid_w === "number" && d.grid_w > 0 ? Math.floor(d.grid_w) : 0;
    const gh = typeof d.grid_h === "number" && d.grid_h > 0 ? Math.floor(d.grid_h) : 0;
    if (gw > 0 && gh > 0 && typeof d.grid_b64 === "string" && d.grid_b64.length > 0) {
      depthGridRes = `${gw}×${gh}`;
    }
    // Grid cells are not points: a point count comes only from a points list.
    depthPtsCount = Array.isArray(d.points) ? d.points.length : 0;
  }

  /** Shows what all the cameras found last: the robot's place from one that gives it, every camera's tags. */
  function showCameraResults() {
    livePose = cameraResults.lead((result) => result.pose !== null)?.pose ?? null;
    refusedPose = livePose ? null : (cameraResults.lead((result) => result.refused !== null)?.refused ?? null);
    tagRows = cameraResults
      .all()
      .flatMap((result) => result.rows)
      .sort((a, b) => (a.distM ?? 999) - (b.distM ?? 999) || a.id - b.id);
  }

  function ingestDetections(raw: unknown) {
    if (!raw || typeof raw !== "object") return;
    const s = raw as Record<string, unknown>;
    if (s.active === false) {
      clearDetectionsState();
      return;
    }
    const now = performance.now();
    detRxAtMs = now;
    lastUpdateMs = Date.now();
    detLive = true;

    if (typeof s.graph === "string" && s.graph.trim()) {
      activeGraph = s.graph.trim();
    }
    if (typeof s.rate_hz === "number" && Number.isFinite(s.rate_hz) && s.rate_hz > 0) {
      detRateHz = Math.round(s.rate_hz * 10) / 10;
    }

    if (Array.isArray(s.runs)) {
      const nextRuns: LiveRunSummary[] = [];
      for (const item of s.runs) {
        if (!item || typeof item !== "object") continue;
        const r = item as Record<string, unknown>;
        const g = typeof r.graph === "string" ? r.graph.trim() : typeof r.name === "string" ? r.name.trim() : "";
        if (!g) continue;
        nextRuns.push({
          graph: g,
          camera: typeof r.camera === "string" && r.camera.trim() ? r.camera.trim() : null,
          rateHz: typeof r.rate_hz === "number" && r.rate_hz > 0 ? Math.round(r.rate_hz * 10) / 10 : null,
        });
      }
      activeRuns = nextRuns;
    }

    // Robot pose summary
    let pose: LivePoseSummary | null = null;
    const rp = (s.robot_pose ?? s.field_to_robot ?? s.field_pose) as Record<string, unknown> | undefined;
    // A pose the board did not call valid, and why: HeliOS's ambiguity floor (`refused`, `why`) or Eidos's mirror
    // verdict (`status` "ambiguous", HeliOS 2026-12-11: its status is the reason when there is no `why`). A
    // not-valid pose with any other status (the board found none) is no reason to show.
    const refused =
      rp && typeof rp === "object" && rp.valid === false && (typeof rp.refused === "string" || rp.status === "ambiguous")
        ? typeof rp.why === "string" && rp.why.trim()
          ? rp.why.trim()
          : typeof rp.refused === "string"
            ? rp.refused
            : "ambiguous"
        : null;
    if (rp && typeof rp === "object" && rp.valid !== false) {
      const tr = extractVec3(rp.translation ?? rp);
      if (tr) {
        const rq = extractQuat(rp.quat ?? rp.rotation ?? rp);
        const headingDeg = rq
          ? Math.round(wpiQuatToRpyDeg(rq[0], rq[1], rq[2], rq[3]).yaw)
          : Number.isFinite(Number(rp.yaw_deg ?? rp.heading_deg ?? rp.yaw))
            ? Math.round(Number(rp.yaw_deg ?? rp.heading_deg ?? rp.yaw))
            : null;
        const rawSrc =
          typeof rp.source === "string" ? rp.source : rp.imu_fused === true ? "vision+imu" : rp.imu_fused === false ? "vision" : null;
        pose = {
          x: Math.round(tr[0] * 100) / 100,
          y: Math.round(tr[1] * 100) / 100,
          z: Math.round(tr[2] * 100) / 100,
          headingDeg,
          source: rawSrc,
          inliers:
            typeof rp.inlier_tags === "number" && Number.isFinite(rp.inlier_tags)
              ? Math.round(rp.inlier_tags)
              : Array.isArray(rp.inlier_ids)
                ? rp.inlier_ids.length
                : null,
          rmsPx: typeof rp.rms_px === "number" && Number.isFinite(rp.rms_px) ? Math.round(rp.rms_px * 100) / 100 : null,
          // Eidos's mirror verdict on a valid pose: its mirrored solve was ruled out.
          disambiguated: rp.mirror === "disambiguated",
        };
      }
    }

    // AprilTag detections & poses
    const camName = tagCamera(s) || null;
    const defaultFam = normalizeTagFamily(typeof s.family === "string" ? s.family : "36h11");
    const detArr = Array.isArray(s.detections) ? (s.detections as Record<string, unknown>[]) : [];
    const poseArr = Array.isArray(s.poses) ? (s.poses as Record<string, unknown>[]) : [];
    const poseById = new Map<number, Record<string, unknown>>();
    for (const p of poseArr) {
      const pid = Number(p?.id ?? p?.tag_id ?? NaN);
      if (Number.isFinite(pid)) poseById.set(pid, p);
    }

    const src = detArr.length > 0 ? detArr : poseArr;
    const rows: LiveTagRow[] = [];
    const seen = new Set<string>();
    for (let i = 0; i < src.length; i++) {
      const item = src[i]!;
      const idRaw = Number(item.id ?? item.tag_id ?? item.fiducial_id ?? NaN);
      if (!Number.isFinite(idRaw)) continue;
      const id = Math.round(idRaw);
      const family = normalizeTagFamily(String(item.family ?? item.tag_family ?? defaultFam));
      const familyReported = typeof (item.family ?? item.tag_family ?? s.family) === "string";
      const key = `${family}:${id}`;
      if (seen.has(key)) continue;
      seen.add(key);

      // Match a pose by tag id only; another tag's pose is never shown for this one.
      const poseItem = poseById.get(id) ?? (detArr.length > 0 ? null : item);
      const poseObj = (poseItem?.pose ?? item.pose ?? item.camera_to_target ?? poseItem) as Record<string, unknown> | null;
      const trans = extractVec3(poseObj?.translation ?? item.translation);
      const distM = trans ? Math.round(Math.hypot(trans[0], trans[1], trans[2]) * 100) / 100 : null;
      const yawDeg =
        trans && Math.abs(trans[2]) > 1e-4
          ? Math.round(((Math.atan2(trans[0], trans[2]) * 180) / Math.PI) * 10) / 10
          : null;
      const pitchDeg =
        trans && Math.hypot(trans[0], trans[2]) > 1e-4
          ? Math.round(((Math.atan2(-trans[1], Math.hypot(trans[0], trans[2])) * 180) / Math.PI) * 10) / 10
          : null;
      const marginRaw = item.decision_margin ?? item.margin;
      const margin =
        typeof marginRaw === "number" && Number.isFinite(marginRaw) ? Math.round(marginRaw * 10) / 10 : null;

      rows.push({
        key: `${camName}:${key}`,
        id,
        family: familyReported ? family : null,
        camera: typeof item.camera === "string" && item.camera.trim() ? item.camera.trim() : camName,
        distM,
        x: trans ? Math.round(trans[0] * 100) / 100 : null,
        y: trans ? Math.round(trans[1] * 100) / 100 : null,
        z: trans ? Math.round(trans[2] * 100) / 100 : null,
        yawDeg,
        pitchDeg,
        margin,
      });
    }
    cameraResults.take(s, { pose, refused, rows }, now, (name) => (camerasMatch(name, camName) ? (camName ?? name) : name));
    showCameraResults();

    // ML / AI detections & classifications
    const rawMl = (s.ml ?? null) as MlPayload | null;
    if (rawMl && typeof rawMl === "object") {
      const dets = Array.isArray(rawMl.detections) ? rawMl.detections : [];
      const cls = Array.isArray(rawMl.classes) ? rawMl.classes : [];
      if (dets.length > 0 || cls.length > 0) {
        mlPayload = rawMl;
        mlDetections = dets;
        mlClasses = cls;
      } else {
        mlPayload = null;
        mlDetections = [];
        mlClasses = [];
      }
    } else {
      mlPayload = null;
      mlDetections = [];
      mlClasses = [];
    }

    if (s.depth && typeof s.depth === "object") {
      parseDepthMeta(s.depth);
    }
  }

  $effect(() => {
    const bid = boardId;
    const isAct = active;
    if (!bid || !isAct) return;

    const offDet = followBoardTopic<unknown>(bid, "detections", ingestDetections);
    const offDepth = followBoardTopic<unknown>(bid, "depth", parseDepthMeta);
    const timer = window.setInterval(() => {
      const now = performance.now();
      if (detRxAtMs > 0 && now - detRxAtMs > STALE_MS) {
        clearDetectionsState();
      } else if (cameraResults.drop(now, STALE_MS)) {
        showCameraResults();
      }
      if (depthRxAtMs > 0 && now - depthRxAtMs > STALE_MS) {
        clearDepthStatus();
      }
    }, 600);

    return () => {
      window.clearInterval(timer);
      offDepth();
      offDet();
    };
  });

  function timingMs(t: MlTimingUs | null | undefined, a: keyof MlTimingUs, b: keyof MlTimingUs): string | null {
    if (!t) return null;
    const us = t[a] ?? t[b];
    if (typeof us !== "number" || !Number.isFinite(us)) return null;
    return `${(us / 1000).toFixed(1)} ms`;
  }

  const mlTotalMs = $derived(timingMs(mlPayload?.timing_us, "total", "total_us"));
  const mlInferMs = $derived(timingMs(mlPayload?.timing_us, "infer", "infer_us"));
  const mlPrepMs = $derived(timingMs(mlPayload?.timing_us, "prep", "prep_us"));
  const mlPostMs = $derived(timingMs(mlPayload?.timing_us, "post", "post_us"));
  const totalDetCount = $derived(tagRows.length + mlDetections.length + mlClasses.length);
  const hasFieldLive = $derived(livePose !== null || tagRows.length > 0);
</script>

<section class="panel fill results-ws" data-workspace="results" data-results-active-mode={mode}>
  <!-- Compact single-row 38 px top mode switcher + adaptive live pipeline status pills -->
  <header class="results-bar">
    <div class="seg results-seg" role="radiogroup" aria-label="Results view mode" data-results-switcher>
      <button
        type="button"
        class:on={mode === "field"}
        data-results-mode="field"
        onclick={() => (mode = "field")}
      >
        {#if hasFieldLive}<span class="dot ok"></span>{/if}
        3D Field &amp; Localization
      </button>
      <button
        type="button"
        class:on={mode === "depth"}
        data-results-mode="depth"
        onclick={() => (mode = "depth")}
      >
        {#if hasDepthLive}<span class="dot ok"></span>{/if}
        3D Depth
      </button>
      <button
        type="button"
        class:on={mode === "split"}
        data-results-mode="split"
        onclick={() => (mode = "split")}
      >
        Split
      </button>
      <button
        type="button"
        class:on={mode === "detections"}
        data-results-mode="detections"
        onclick={() => (mode = "detections")}
      >
        {#if totalDetCount > 0}<span class="dot ok"></span>{/if}
        Detections{#if totalDetCount > 0} <span class="mono results-cnt">({totalDetCount})</span>{/if}
      </button>
    </div>

    <span class="sp"></span>

    <!-- Adaptive live status pills (click to jump directly to the relevant output view) -->
    <div class="results-pills mono" data-results-status-pills>
      {#if livePose}
        <button
          type="button"
          class="chip ok pill-btn"
          title="Live robot pose — click to view 3D Field"
          onclick={() => (mode = "field")}
        >
          <span class="dot ok pulse"></span>
          {livePose.x.toFixed(2)}, {livePose.y.toFixed(2)}m · {livePose.headingDeg !== null ? `${livePose.headingDeg}°` : "—"}
        </button>
      {/if}

      {#if tagRows.length > 0}
        <button
          type="button"
          class="chip ok pill-btn"
          title="Active AprilTag detections"
          onclick={() => (mode = "detections")}
        >
          {tagRows.length} {tagRows.length === 1 ? "tag" : "tags"}
        </button>
      {/if}

      {#if hasDepthLive}
        <button
          type="button"
          class="chip ok pill-btn"
          title="Live depth stream — click to view 3D Depth"
          onclick={() => (mode = "depth")}
        >
          <span class="dot ok"></span>
          Depth {depthPtsCount > 0 ? `${depthPtsCount.toLocaleString()} pts` : depthGridRes ?? "Live"}
        </button>
      {/if}

      {#if mlDetections.length > 0 || mlClasses.length > 0}
        <button
          type="button"
          class="chip ok pill-btn"
          title="Live AI detections — click to inspect"
          onclick={() => (mode = "detections")}
        >
          AI {mlDetections.length > 0 ? `${mlDetections.length} obj` : `${mlClasses.length} cls`}
        </button>
      {/if}

      {#if !livePose && tagRows.length === 0 && !hasDepthLive && mlDetections.length === 0 && mlClasses.length === 0}
        <span class="chip neu" data-results-standby-pill>
          <span class="dot off"></span>
          {activeGraph ? `${activeGraph}${detRateHz ? ` · ${detRateHz} Hz` : ""}` : "Standby"}
        </span>
      {/if}
    </div>

    <PrefsControls showQuality={true} compact={true} />
  </header>

  <div class="results-body">
    <!-- Keep-alive 3D sub-views container (Field3D & Depth3D stay mounted across mode switches!) -->
    <div
      class="results-views"
      class:is-split={mode === "split"}
      class:hidden-pane={mode === "detections"}
    >
      {#if fieldMounted}
        <div
          class="results-pane"
          class:hidden-pane={mode !== "field" && mode !== "split"}
          data-results-pane="field"
        >
          <Lazy
            load={loadField3D}
            {boardId}
            boardName={displayBoardName}
            {cameras}
            active={active && (mode === "field" || mode === "split")}
            embedded={true}
            onNavigate={handleChildNavigate}
          />
        </div>
      {/if}

      {#if depthMounted}
        <div
          class="results-pane"
          class:hidden-pane={mode !== "depth" && mode !== "split"}
          data-results-pane="depth"
        >
          <Lazy
            load={loadDepth3D}
            {boardId}
            boardName={displayBoardName}
            {cameras}
            active={active && (mode === "depth" || mode === "split")}
            embedded={true}
            onNavigate={handleChildNavigate}
          />
        </div>
      {/if}
    </div>

    <!-- Live Detections & AprilTag / AI Readout Table -->
    {#if mode === "detections"}
      <div class="det-view" data-results-pane="detections">
        <div class="det-summary">
          <div class="det-kpi">
            <span class="det-kpi-lbl">Active Pipeline</span>
            <b class="mono ell">
              {#if !detLive}
                —
              {:else if activeRuns.length > 0}
                {activeRuns.map((r) => r.graph).join(", ")}
              {:else if activeGraph}
                {activeGraph}
              {:else}
                Idle
              {/if}
            </b>
            <span class="faint mono">
              {#if !detLive}
                —
              {:else if detRateHz}
                {`${detRateHz.toFixed(1)} Hz`}
              {:else if activeRuns.length > 0}
                {`${activeRuns.length} running`}
              {:else}
                No active stream
              {/if}
            </span>
          </div>

          <div class="det-kpi">
            <span class="det-kpi-lbl">Robot Pose</span>
            <b class="mono">
              {#if !detLive}
                —
              {:else if livePose}
                X {livePose.x.toFixed(2)} · Y {livePose.y.toFixed(2)} m
              {:else if refusedPose}
                Not valid
              {:else}
                Standby
              {/if}
            </b>
            <span class="faint mono">
              {#if !detLive}
                —
              {:else if livePose}
                Yaw {livePose.headingDeg !== null ? `${livePose.headingDeg}°` : "—"} · {livePose.source ?? "—"}{livePose.rmsPx !== null ? ` · ${livePose.rmsPx}px RMS` : ""}{#if livePose.disambiguated}<span data-results-pose-disambiguated>&nbsp;· disambiguated</span>{/if}
              {:else if refusedPose}
                <span data-results-pose-refused>{refusedPose}</span>
              {:else}
                Awaiting fiducial / fusion pose
              {/if}
            </span>
          </div>

          <div class="det-kpi">
            <span class="det-kpi-lbl">AprilTags</span>
            <b class="mono" data-results-tag-count>{detLive ? tagRows.length : "—"}</b>
            <span class="faint mono">
              {#if !detLive}
                —
              {:else if tagRows.length > 0}
                Nearest {tagRows[0]!.distM !== null ? `${tagRows[0]!.distM.toFixed(2)} m` : "—"}
              {:else}
                No tags in view
              {/if}
            </span>
          </div>

          <div class="det-kpi">
            <span class="det-kpi-lbl">AI / ML Output</span>
            <b class="mono" data-results-ml-count>{detLive ? mlDetections.length + mlClasses.length : "—"}</b>
            <span class="faint mono">
              {#if !detLive}
                —
              {:else if mlPayload?.accelerator}
                {mlPayload.accelerator.toUpperCase()}{mlInferMs ? ` · ${mlInferMs}` : mlTotalMs ? ` · ${mlTotalMs}` : ""}
              {:else if mlTotalMs}
                {mlTotalMs}
              {:else}
                Idle
              {/if}
            </span>
          </div>
        </div>

        {#if tagRows.length === 0 && mlDetections.length === 0 && mlClasses.length === 0 && !livePose}
          <div class="det-standby" data-results-detections-standby>
            <div class="det-standby-row">
              <span class="dot off"></span>
              <b>No Live Detections</b>
            </div>
            <p class="faint">
              Subscribed to <span class="mono">detections:{boardId}</span> on {displayBoardName}. Start an AprilTag,
              AI Object Detect, or Classifier pipeline to see real-time target poses, bounding boxes, and confidences here.
            </p>
            {#if onNavigate}
              <div class="det-standby-acts">
                <button type="button" class="btn sm pri" onclick={() => onNavigate("pipelines")}>
                  <Icon name="bolt" />Open Pipelines
                </button>
                <button type="button" class="btn sm" onclick={() => (mode = "field")}>
                  <Icon name="locate" />3D Field
                </button>
              </div>
            {/if}
          </div>
        {:else}
          <!-- AprilTag Detections Table -->
          <div class="det-card">
            <div class="det-card-hdr">
              <b>AprilTag Fiducials</b>
              <span class="chip {tagRows.length > 0 ? 'ok' : 'neu'} mono">{tagRows.length}</span>
              <span class="sp"></span>
              {#if lastUpdateMs > 0}
                <span class="faint mono" style="font-size:10.5px">Live topic: detections:{boardId}</span>
              {/if}
            </div>
            {#if tagRows.length === 0}
              <div class="det-empty faint">No AprilTags currently detected in frame.</div>
            {:else}
              <div class="det-table-wrap">
                <table class="det-table mono" data-results-tag-table>
                  <thead>
                    <tr>
                      <th>Tag</th>
                      <th>Family</th>
                      <th>Camera</th>
                      <th class="num">Dist (m)</th>
                      <th class="num">X / Y / Z (m)</th>
                      <th class="num">Yaw / Pitch</th>
                      <th class="num">Margin</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each tagRows as row (row.key)}
                      <tr>
                        <td><b>#{row.id}</b></td>
                        <td>{row.family ?? "—"}</td>
                        <td class="ell">{row.camera ?? "—"}</td>
                        <td class="num">{row.distM !== null ? row.distM.toFixed(2) : "—"}</td>
                        <td class="num">
                          {row.x !== null && row.y !== null && row.z !== null
                            ? `${row.x.toFixed(2)}, ${row.y.toFixed(2)}, ${row.z.toFixed(2)}`
                            : "—"}
                        </td>
                        <td class="num">
                          {row.yawDeg !== null && row.pitchDeg !== null
                            ? `${row.yawDeg.toFixed(1)}° / ${row.pitchDeg.toFixed(1)}°`
                            : "—"}
                        </td>
                        <td class="num">{row.margin !== null ? row.margin.toFixed(1) : "—"}</td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            {/if}
          </div>

          <!-- AI / ML Detections & Top-K Classifications -->
          {#if mlDetections.length > 0 || mlClasses.length > 0}
            <div class="det-card">
              <div class="det-card-hdr">
                <b>AI / ML Inference</b>
                {#if mlPayload?.accelerator}
                  <span class="chip ok mono">{mlPayload.accelerator.toUpperCase()}</span>
                {/if}
                <span class="sp"></span>
                {#if mlPrepMs || mlInferMs || mlPostMs || mlTotalMs}
                  <span class="faint mono" style="font-size:10.5px">
                    {#if mlPrepMs}Prep {mlPrepMs} · {/if}
                    {#if mlInferMs}Infer {mlInferMs} · {/if}
                    {#if mlPostMs}Post {mlPostMs} · {/if}
                    {#if mlTotalMs}Total {mlTotalMs}{/if}
                  </span>
                {/if}
              </div>

              {#if mlDetections.length > 0}
                <div class="det-table-wrap">
                  <table class="det-table mono" data-results-ml-table>
                    <thead>
                      <tr>
                        <th>Label</th>
                        <th class="num">Class</th>
                        <th class="num">Confidence</th>
                        <th class="num">Bounding Box [x, y, w, h]</th>
                      </tr>
                    </thead>
                    <tbody>
                      {#each mlDetections as d, idx (`${d.class_id ?? idx}-${idx}`)}
                        {@const confPct =
                          typeof d.confidence === "number" && Number.isFinite(d.confidence)
                            ? d.confidence <= 1
                              ? d.confidence * 100
                              : d.confidence
                            : null}
                        <tr>
                          <td><b>{d.label || (d.class_id != null ? `class_${d.class_id}` : "—")}</b></td>
                          <td class="num">{d.class_id ?? "—"}</td>
                          <td class="num">{confPct !== null ? `${confPct.toFixed(1)}%` : "—"}</td>
                          <td class="num">
                            {Array.isArray(d.bbox) && d.bbox.length >= 4
                              ? `[${d.bbox.slice(0, 4).map((v) => Number(v).toFixed(2)).join(", ")}]`
                              : "—"}
                          </td>
                        </tr>
                      {/each}
                    </tbody>
                  </table>
                </div>
              {/if}

              {#if mlClasses.length > 0}
                <div class="det-classes">
                  {#each mlClasses as c, idx (`cls-${c.class_id ?? idx}-${idx}`)}
                    {@const pct =
                      typeof c.confidence === "number" && Number.isFinite(c.confidence)
                        ? Math.max(0, Math.min(100, c.confidence <= 1 ? c.confidence * 100 : c.confidence))
                        : null}
                    <div class="det-cls-row">
                      <span class="det-cls-lbl ell">{c.label || (c.class_id != null ? `class_${c.class_id}` : "—")}</span>
                      <div class="det-cls-bar"><div class="det-cls-fill" style="width:{(pct ?? 0).toFixed(1)}%"></div></div>
                      <span class="mono det-cls-pct">{pct !== null ? `${pct.toFixed(1)}%` : "—"}</span>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          {/if}
        {/if}
      </div>
    {/if}
  </div>
</section>

<style>
  .results-ws {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }
  .results-bar {
    height: 38px;
    min-height: 38px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    overflow: hidden;
    min-width: 0;
    contain: layout style paint;
  }
  .results-seg {
    flex: none;
  }
  .results-seg button {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }
  .results-seg :global(.dot) {
    width: 6px;
    height: 6px;
    min-width: 6px;
    padding: 0;
    border-radius: 50%;
    flex: 0 0 auto;
  }
  .results-cnt {
    font-size: 10px;
    opacity: 0.85;
  }
  .results-pills {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    overflow: hidden;
  }
  .pill-btn {
    cursor: pointer;
    white-space: nowrap;
    flex-shrink: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pill-btn:hover {
    filter: brightness(1.08);
  }
  .results-body {
    flex: 1 1 auto;
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .results-views {
    flex: 1 1 auto;
    min-height: 0;
    min-width: 0;
    display: flex;
    overflow: hidden;
  }
  .results-views.is-split {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 1px;
    background: var(--border);
  }
  .results-pane {
    flex: 1 1 0;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg);
  }
  .hidden-pane {
    display: none !important;
  }

  /* Detections readout view */
  .det-view {
    flex: 1 1 auto;
    min-height: 0;
    min-width: 0;
    overflow-y: auto;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .det-summary {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
  }
  @media (max-width: 980px) {
    .det-summary {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .det-kpi {
    padding: 9px 11px;
    border-radius: var(--r);
    border: 1px solid var(--border);
    background: var(--bg-elev);
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .det-kpi-lbl {
    font-size: 10px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--fg-faint);
  }
  .det-kpi b {
    font-size: 13px;
    color: var(--fg);
  }
  .det-kpi .faint {
    font-size: 10.5px;
  }
  .det-standby {
    margin: auto;
    max-width: 460px;
    padding: 18px 20px;
    border-radius: var(--r-md);
    border: 1px solid var(--border-strong);
    background: var(--bg-elev);
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 8px;
    font-size: 12px;
  }
  .det-standby p {
    margin: 0;
    line-height: 1.5;
  }
  .det-standby-row {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 13px;
  }
  .det-standby-acts {
    display: flex;
    gap: 6px;
    margin-top: 4px;
  }
  .det-card {
    border-radius: var(--r);
    border: 1px solid var(--border);
    background: var(--bg-elev);
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .det-card-hdr {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 7px 11px;
    border-bottom: 1px solid var(--hairline);
    font-size: 12px;
  }
  .det-empty {
    padding: 14px 12px;
    font-size: 11.5px;
  }
  .det-table-wrap {
    overflow-x: auto;
    min-width: 0;
  }
  .det-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 11.5px;
  }
  .det-table th,
  .det-table td {
    padding: 6px 10px;
    border-bottom: 1px solid var(--hairline);
    text-align: left;
    white-space: nowrap;
  }
  .det-table th {
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-faint);
    background: var(--inset);
  }
  .det-table tr:last-child td {
    border-bottom: 0;
  }
  .det-table .num {
    text-align: right;
  }
  .det-classes {
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .det-cls-row {
    display: grid;
    grid-template-columns: 140px minmax(0, 1fr) 52px;
    align-items: center;
    gap: 8px;
    font-size: 11.5px;
  }
  .det-cls-bar {
    height: 7px;
    border-radius: 99px;
    background: var(--inset);
    overflow: hidden;
  }
  .det-cls-fill {
    height: 100%;
    background: var(--accent);
    border-radius: 99px;
  }
  .det-cls-pct {
    text-align: right;
    font-size: 11px;
  }
</style>
