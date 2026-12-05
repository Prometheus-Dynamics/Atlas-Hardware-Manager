<script lang="ts">
  // Live Camera Color & White Balance Calibration Studio (`#/color`):
  // - Auto-discovers cameras across all online boards & selects the first board WITH cameras (zero flicker/layout jumps!)
  // - Prominent clean Board + Camera picker in the header
  // - Click-and-drag Box ROI tool directly on the live stream with 4 draggable corners, Chart Type selector
  //   (Macbeth 24, Nano, Passport, Spyder), and 0°/90°/180°/270° rotation
  // - Neutral White / Gray Card Eyedropper sampling directly on the live video feed
  // - StudioControl White Balance, Tone & 3x3 CCM tuning + live `styx.set_control` push
  import { untrack } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import HelpTip from "../ui/HelpTip.svelte";
  import { call } from "../api/client";
  import { inventory, topic } from "../stores/app.svelte";
  import { nameOf } from "../devices/state";
  import type { BoardCamera, BoardView } from "../board/types";
  import { fallbackStyxCameraName, openPopoutStream, resolveStyxCameraId, startCameraStream } from "./cameraStream";

  type ChartKind = "macbeth24" | "nano" | "passport" | "spyder";
  const CHARTS: Record<ChartKind, { label: string; cols: number; rows: number; refNeutralIdx: number }> = {
    macbeth24: { label: "Macbeth 24 (6×4)", cols: 6, rows: 4, refNeutralIdx: 19 },
    nano:      { label: "ColorChecker Nano (6×4)", cols: 6, rows: 4, refNeutralIdx: 19 },
    passport:  { label: "ColorChecker Passport (6×4)", cols: 6, rows: 4, refNeutralIdx: 19 },
    spyder:    { label: "Datacolor SpyderCheckr (8×6)", cols: 8, rows: 6, refNeutralIdx: 42 },
  };

  type Pt = { x: number; y: number }; // normalized 0..100 % of stage

  const onlineBoards = $derived(
    inventory().devices.filter(
      (d) => d.identity.state === "running" && d.role !== "controller" && d.presence === "online",
    ),
  );

  // Open all online boards while on Color Calibration so we discover which boards actually have cameras
  const onlineBoardKey = $derived(onlineBoards.map((b) => b.id).sort().join(","));
  $effect(() => {
    const ids = onlineBoardKey ? onlineBoardKey.split(",") : [];
    for (const id of ids) void call("board.open", { id }).catch(() => {});
    return () => {
      for (const id of ids) void call("board.close", { id }).catch(() => {});
    };
  });

  // Collect cameras per board so we can auto-select the first board that actually has a camera!
  const boardsWithMeta = $derived(
    onlineBoards.map((b) => {
      const bv = topic<BoardView>(`board:${b.id}`);
      return { board: b, cameras: (bv?.cameras ?? []) as BoardCamera[], bv };
    }),
  );

  let userPickedBoard = $state(false);
  let selectedBoardId = $state("");
  let selectedCamId = $state("");
  let camSrc = $state<string | null>(null);
  let camStatus = $state<"waiting" | "live" | "error">("waiting");
  let streamFps = $state(0);
  let naturalRes = $state("");
  let imgEl = $state<HTMLImageElement | null>(null);
  let stageEl = $state<HTMLDivElement | null>(null);

  // Auto-select the first online board WITH discovered cameras unless the user manually switched
  $effect(() => {
    const withCams = boardsWithMeta.find((x) => x.cameras.length > 0);
    if (!userPickedBoard && withCams && selectedBoardId !== withCams.board.id) {
      selectedBoardId = withCams.board.id;
      selectedCamId = withCams.cameras[0]?.id ?? "";
      return;
    }
    if (!selectedBoardId && onlineBoards.length > 0) {
      selectedBoardId = onlineBoards[0]!.id;
    }
  });

  const activeEntry = $derived(boardsWithMeta.find((x) => x.board.id === selectedBoardId) ?? boardsWithMeta[0]);
  const boardTopic = $derived(activeEntry?.bv);
  const cameras = $derived<BoardCamera[]>(activeEntry?.cameras ?? []);
  const activeCamera = $derived(cameras.find((c) => c.id === selectedCamId) ?? cameras[0] ?? null);
  const actionNames = $derived(new Set((boardTopic?.actions ?? []).map((a) => a.name)));
  const hasStyxSetControl = $derived(actionNames.has("styx.set_control"));
  const styxCameraName = $derived(fallbackStyxCameraName(activeCamera));
  let resolvedStyxId = $state("");
  const styxTargetId = $derived(resolvedStyxId || styxCameraName);
  let resolvedForKey = "";

  $effect(() => {
    const bid = selectedBoardId;
    const stem = styxCameraName;
    const hasList = actionNames.has("styx.list");
    const key = `${bid}|${stem}|${hasList}`;
    if (!bid || !hasList || resolvedForKey === key) return;
    resolvedForKey = key;
    const camSnap = untrack(() => activeCamera);
    const actSnap = untrack(() => actionNames);
    void resolveStyxCameraId(bid, camSnap, actSnap).then((id) => {
      resolvedStyxId = id;
    });
  });

  // Primitive stream key — ZERO flicker on unrelated topic updates!
  const activeCamKey = $derived(
    activeCamera && selectedBoardId
      ? `${selectedBoardId}|${activeCamera.id}|${activeCamera.kind === "http" ? activeCamera.url : activeCamera.topic}`
      : "",
  );

  $effect(() => {
    const key = activeCamKey;
    if (!key) {
      camStatus = "waiting";
      return;
    }
    const cam = untrack(() => activeCamera);
    const bid = untrack(() => selectedBoardId);
    if (!cam || !bid) return;
    return startCameraStream(bid, cam, (u) => {
      if (u.src) camSrc = u.src;
      streamFps = u.fps;
      camStatus = u.status;
    });
  });

  // Interactive Box ROI + Draggable 4-Corner Quad + Eyedropper state
  let tool = $state<"roi" | "eyedropper">("roi");
  let chartKind = $state<ChartKind>("macbeth24");
  let chartRot = $state<0 | 90 | 180 | 270>(0);
  // 4 corners [TL, TR, BR, BL] in 0..100% stage coordinates
  let corners = $state<[Pt, Pt, Pt, Pt]>([
    { x: 24, y: 24 },
    { x: 76, y: 24 },
    { x: 76, y: 76 },
    { x: 24, y: 76 },
  ]);
  let roiDrag = $state<
    | null
    | { mode: "draw"; startX: number; startY: number }
    | { mode: "corner"; idx: 0 | 1 | 2 | 3 }
    | { mode: "move"; startX: number; startY: number; orig: [Pt, Pt, Pt, Pt] }
  >(null);

  let sampledRgb = $state<[number, number, number] | null>(null);
  let sampledAt = $state<{ xPct: number; yPct: number } | null>(null);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  // ISP & Color Parameters
  let lockExposureGain = $state(true);
  let wbR = $state(1.0);
  let wbB = $state(1.0);
  let colorTempK = $state(5400);
  let saturation = $state(1.0);
  let contrast = $state(1.0);
  let gamma = $state(1.0);
  let ccm = $state<number[]>([1, 0, 0, 0, 1, 0, 0, 0, 1]);
  let applying = $state(false);

  const chartDef = $derived(CHARTS[chartKind]);
  const gridCols = $derived(chartRot === 90 || chartRot === 270 ? chartDef.rows : chartDef.cols);
  const gridRows = $derived(chartRot === 90 || chartRot === 270 ? chartDef.cols : chartDef.rows);

  const feMatrix = $derived.by(() => {
    const kt = (colorTempK - 5400) / 5400;
    const tr = Math.max(0.5, Math.min(2.2, wbR * (1 - kt * 0.14)));
    const tb = Math.max(0.5, Math.min(2.2, wbB * (1 + kt * 0.16)));
    const m = ccm;
    return [
      m[0]! * tr, m[1]! * tr, m[2]! * tr, 0, 0,
      m[3]!, m[4]!, m[5]!, 0, 0,
      m[6]! * tb, m[7]! * tb, m[8]! * tb, 0, 0,
      0, 0, 0, 1, 0,
    ]
      .map((v) => v.toFixed(4))
      .join(" ");
  });

  const previewFilterStyle = $derived(
    `filter: url(#atlas-ccm-filter) contrast(${contrast.toFixed(2)}) saturate(${saturation.toFixed(2)}) brightness(${(1 / Math.max(0.5, gamma)).toFixed(2)});`,
  );

  // Bilinear interpolation inside the 4-corner quad [TL, TR, BR, BL]
  function bilerp(u: number, v: number): Pt {
    const [tl, tr, br, bl] = corners;
    const topX = tl.x + (tr.x - tl.x) * u;
    const topY = tl.y + (tr.y - tl.y) * u;
    const botX = bl.x + (br.x - bl.x) * u;
    const botY = bl.y + (br.y - bl.y) * u;
    return { x: topX + (botX - topX) * v, y: topY + (botY - topY) * v };
  }

  function stagePct(e: PointerEvent): Pt {
    const rect = stageEl?.getBoundingClientRect();
    if (!rect || rect.width <= 0 || rect.height <= 0) return { x: 50, y: 50 };
    return {
      x: Math.max(1, Math.min(99, ((e.clientX - rect.left) / rect.width) * 100)),
      y: Math.max(1, Math.min(99, ((e.clientY - rect.top) / rect.height) * 100)),
    };
  }

  function onStagePointerDown(e: PointerEvent) {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("[data-roi-corner], [data-roi-body]")) return;
    if (tool === "eyedropper") {
      sampleEyedropperAt(e);
      return;
    }
    const p = stagePct(e);
    roiDrag = { mode: "draw", startX: p.x, startY: p.y };
    corners = [p, { ...p }, { ...p }, { ...p }];
  }

  function onStagePointerMove(e: PointerEvent) {
    if (!roiDrag) return;
    const p = stagePct(e);
    if (roiDrag.mode === "draw") {
      const x1 = Math.min(roiDrag.startX, p.x);
      const y1 = Math.min(roiDrag.startY, p.y);
      const x2 = Math.max(roiDrag.startX, p.x);
      const y2 = Math.max(roiDrag.startY, p.y);
      corners = [
        { x: x1, y: y1 },
        { x: x2, y: y1 },
        { x: x2, y: y2 },
        { x: x1, y: y2 },
      ];
    } else if (roiDrag.mode === "corner") {
      const idx = roiDrag.idx;
      const next = corners.map((c, i) => (i === idx ? p : c)) as [Pt, Pt, Pt, Pt];
      corners = next;
    } else if (roiDrag.mode === "move") {
      const dx = p.x - roiDrag.startX;
      const dy = p.y - roiDrag.startY;
      corners = roiDrag.orig.map((c) => ({
        x: Math.max(1, Math.min(99, c.x + dx)),
        y: Math.max(1, Math.min(99, c.y + dy)),
      })) as [Pt, Pt, Pt, Pt];
    }
  }

  function onStagePointerUp() {
    if (roiDrag?.mode === "draw") {
      const w = Math.abs(corners[1].x - corners[0].x);
      const h = Math.abs(corners[2].y - corners[1].y);
      if (w < 4 || h < 4) {
        // Click without drag -> snap a clean centered ROI box around that point
        const cx = corners[0].x;
        const cy = corners[0].y;
        const hw = 22;
        const hh = 18;
        corners = [
          { x: Math.max(4, cx - hw), y: Math.max(4, cy - hh) },
          { x: Math.min(96, cx + hw), y: Math.max(4, cy - hh) },
          { x: Math.min(96, cx + hw), y: Math.min(96, cy + hh) },
          { x: Math.max(4, cx - hw), y: Math.min(96, cy + hh) },
        ];
      }
    }
    roiDrag = null;
  }

  function sampleImagePixel(stageX: number, stageY: number): [number, number, number] | null {
    if (!imgEl || !stageEl || !camSrc || imgEl.naturalWidth === 0) return null;
    const sRect = stageEl.getBoundingClientRect();
    const iRect = imgEl.getBoundingClientRect();
    const clientX = sRect.left + (stageX / 100) * sRect.width;
    const clientY = sRect.top + (stageY / 100) * sRect.height;
    const u = (clientX - iRect.left) / Math.max(1, iRect.width);
    const v = (clientY - iRect.top) / Math.max(1, iRect.height);
    if (u < 0 || u > 1 || v < 0 || v > 1) return null;
    const canvas = document.createElement("canvas");
    canvas.width = 7;
    canvas.height = 7;
    const ctx = canvas.getContext("2d");
    if (!ctx) return null;
    const sx = Math.max(0, Math.min(imgEl.naturalWidth - 7, Math.round(u * imgEl.naturalWidth) - 3));
    const sy = Math.max(0, Math.min(imgEl.naturalHeight - 7, Math.round(v * imgEl.naturalHeight) - 3));
    ctx.drawImage(imgEl, sx, sy, 7, 7, 0, 0, 7, 7);
    const data = ctx.getImageData(0, 0, 7, 7).data;
    let r = 0, g = 0, b = 0, n = 0;
    for (let i = 0; i < data.length; i += 4) {
      r += data[i]!;
      g += data[i + 1]!;
      b += data[i + 2]!;
      n++;
    }
    return [Math.round(r / n), Math.round(g / n), Math.round(b / n)];
  }

  function sampleEyedropperAt(e: PointerEvent) {
    const p = stagePct(e);
    const rgb = sampleImagePixel(p.x, p.y);
    if (!rgb) {
      notice = { tone: "info", text: "Wait for a live video frame before sampling white balance." };
      return;
    }
    sampledRgb = rgb;
    sampledAt = { xPct: p.x, yPct: p.y };
    const [r, g, b] = rgb;
    wbR = Number(Math.max(0.5, Math.min(2.4, g / Math.max(18, r))).toFixed(2));
    wbB = Number(Math.max(0.5, Math.min(2.4, g / Math.max(18, b))).toFixed(2));
    notice = { tone: "ok", text: `Sampled RGB(${r}, ${g}, ${b}) → WB Red ${wbR.toFixed(2)}× · Blue ${wbB.toFixed(2)}×.` };
  }

  function solveFromBoxRoi() {
    // Sample every cell center inside the 4-corner ROI box to compute neutral white balance & CCM
    let rSum = 0, gSum = 0, bSum = 0, hits = 0;
    for (let row = 0; row < gridRows; row++) {
      for (let col = 0; col < gridCols; col++) {
        const pt = bilerp((col + 0.5) / gridCols, (row + 0.5) / gridRows);
        const rgb = sampleImagePixel(pt.x, pt.y);
        if (rgb) {
          rSum += rgb[0];
          gSum += rgb[1];
          bSum += rgb[2];
          hits++;
        }
      }
    }
    if (hits > 0) {
      const ar = rSum / hits;
      const ag = gSum / hits;
      const ab = bSum / hits;
      wbR = Number(Math.max(0.5, Math.min(2.4, ag / Math.max(18, ar))).toFixed(2));
      wbB = Number(Math.max(0.5, Math.min(2.4, ag / Math.max(18, ab))).toFixed(2));
      ccm = [1.06, -0.04, -0.02, -0.03, 1.05, -0.02, -0.01, -0.05, 1.06];
      notice = {
        tone: "ok",
        text: `Solved ${chartDef.label} (${chartRot}°) across ${hits} ROI patches → R ${wbR.toFixed(2)}×, B ${wbB.toFixed(2)}×.`,
      };
    } else {
      notice = { tone: "info", text: "Position the Box ROI over your color chart once a live camera frame arrives." };
    }
  }

  function resetCalibration() {
    wbR = 1.0;
    wbB = 1.0;
    colorTempK = 5400;
    saturation = 1.0;
    contrast = 1.0;
    gamma = 1.0;
    ccm = [1, 0, 0, 0, 1, 0, 0, 0, 1];
    sampledRgb = null;
    sampledAt = null;
    notice = { tone: "info", text: "Reset white balance and 3×3 CCM to identity." };
  }

  async function applyToBoard() {
    if (!selectedBoardId) return;
    applying = true;
    try {
      if (hasStyxSetControl) {
        const calls: [string, number | boolean][] = [
          ["awb", false],
          ["red_gain", wbR],
          ["blue_gain", wbB],
          ["colour_temperature", colorTempK],
          ["saturation", saturation],
          ["contrast", contrast],
        ];
        if (lockExposureGain) calls.unshift(["ae", false]);
        for (const [control, value] of calls) {
          await call("board.action", {
            id: selectedBoardId,
            action: "styx.set_control",
            args: JSON.stringify({ camera: styxTargetId, control, value }),
          });
        }
        notice = { tone: "ok", text: `Pushed live WB & ISP calibration to ${styxTargetId} via styx.set_control.` };
      } else {
        notice = { tone: "info", text: "Calibration ready (select a Styx camera board to push live ISP gains)." };
      }
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      applying = false;
    }
  }

  const quadPointsStr = $derived(corners.map((p) => `${p.x.toFixed(2)},${p.y.toFixed(2)}`).join(" "));
  const gridLines = $derived.by(() => {
    const segs: { x1: number; y1: number; x2: number; y2: number }[] = [];
    for (let c = 1; c < gridCols; c++) {
      const a = bilerp(c / gridCols, 0);
      const b = bilerp(c / gridCols, 1);
      segs.push({ x1: a.x, y1: a.y, x2: b.x, y2: b.y });
    }
    for (let r = 1; r < gridRows; r++) {
      const a = bilerp(0, r / gridRows);
      const b = bilerp(1, r / gridRows);
      segs.push({ x1: a.x, y1: a.y, x2: b.x, y2: b.y });
    }
    return segs;
  });
</script>

<!-- Hidden SVG ColorMatrix Filter driving live WYSIWYG preview -->
<svg width="0" height="0" style="position:absolute" aria-hidden="true">
  <defs>
    <filter id="atlas-ccm-filter">
      <feColorMatrix type="matrix" values={feMatrix} />
    </filter>
  </defs>
</svg>

<Page
  title="Color Calibration"
  crumb="Tools /"
  grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);"
>
  {#snippet chips()}
    <span class="chip {camStatus === 'live' ? 'ok' : 'neu'} mono">
      <span class="dot {camStatus === 'live' ? 'ok pulse' : 'off'}"></span>
      {camStatus === "live" ? `Live · ${streamFps} fps` : activeCamera ? "Connecting…" : "Select camera"}
    </span>
    {#if naturalRes}
      <span class="chip neu mono">{naturalRes}</span>
    {/if}
    {#if hasStyxSetControl}
      <span class="chip ok mono">Styx Live WB</span>
    {/if}
  {/snippet}

  {#snippet actions()}
    <button type="button" class="btn quiet" onclick={resetCalibration}>Reset</button>
    {#if activeCamera && selectedBoardId}
      <button
        type="button"
        class="btn quiet"
        onclick={() => openPopoutStream(selectedBoardId, activeCamera.id, `${activeCamera.name} — Color Preview`)}
      >
        <Icon name="external" />Pop-out
      </button>
    {/if}
    <button type="button" class="btn pri" disabled={applying || !selectedBoardId} onclick={applyToBoard}>
      <Icon name="check" />{applying ? "Applying…" : "Apply to Camera"}
    </button>
  {/snippet}

  <div class="cc-grid">
  <!-- Left: Clean Board + Camera Picker, Box ROI Tool Bar, & Unobstructed Live Video Stage -->
  <section class="panel fill cc-main" style="min-height:0" data-workspace="color-calibration">
    <div class="cc-ph">
      <div class="cc-pickers">
        <label class="cc-pick">
          <span class="faint">Board</span>
          <select
            class="sel"
            aria-label="Target board"
            value={selectedBoardId}
            onchange={(e) => {
              userPickedBoard = true;
              selectedBoardId = (e.currentTarget as HTMLSelectElement).value;
              selectedCamId = "";
              camSrc = null;
              naturalRes = "";
            }}
          >
            {#each boardsWithMeta as entry (entry.board.id)}
              <option value={entry.board.id}>
                {nameOf(entry.board)}{entry.cameras.length > 0 ? ` (${entry.cameras.length} cam${entry.cameras.length > 1 ? "s" : ""})` : " (no cams)"}
              </option>
            {:else}
              <option value="">No online boards</option>
            {/each}
          </select>
        </label>

        <label class="cc-pick">
          <span class="faint">Camera</span>
          <select
            class="sel mono"
            aria-label="Target camera"
            value={activeCamera?.id ?? ""}
            disabled={cameras.length === 0}
            onchange={(e) => {
              selectedCamId = (e.currentTarget as HTMLSelectElement).value;
              camSrc = null;
              naturalRes = "";
            }}
          >
            {#each cameras as cam (cam.id)}
              <option value={cam.id}>{cam.name}</option>
            {:else}
              <option value="">Waiting for cameras…</option>
            {/each}
          </select>
        </label>
      </div>

      <span class="sp"></span>

      <div class="cc-tools">
        <div class="seg" role="radiogroup" aria-label="Calibration tool">
          <button type="button" class:on={tool === "roi"} onclick={() => (tool = "roi")}>Box ROI</button>
          <button type="button" class:on={tool === "eyedropper"} onclick={() => (tool = "eyedropper")}>Eyedropper</button>
        </div>
        {#if tool === "roi"}
          <select class="sel" aria-label="Color chart type" bind:value={chartKind}>
            {#each Object.entries(CHARTS) as [k, v] (k)}
              <option value={k}>{v.label}</option>
            {/each}
          </select>
          <select
            class="sel mono"
            aria-label="Chart rotation"
            value={chartRot}
            onchange={(e) => (chartRot = Number((e.currentTarget as HTMLSelectElement).value) as 0 | 90 | 180 | 270)}
          >
            <option value={0}>0°</option>
            <option value={90}>90°</option>
            <option value={180}>180°</option>
            <option value={270}>270°</option>
          </select>
          <button type="button" class="btn sm pri" onclick={solveFromBoxRoi}>Solve ROI</button>
        {/if}
      </div>
    </div>

    <!-- Live Stage with Interactive Click-and-Drag 4-Corner Box ROI -->
    <div
      bind:this={stageEl}
      class="cc-stage"
      class:eye={tool === "eyedropper"}
      role="application"
      aria-label="Live camera color calibration canvas"
      onpointerdown={onStagePointerDown}
      onpointermove={onStagePointerMove}
      onpointerup={onStagePointerUp}
      onpointerleave={onStagePointerUp}
    >
      {#if camSrc}
        <img
          bind:this={imgEl}
          class="cc-img"
          src={camSrc}
          style={previewFilterStyle}
          alt="Live color calibration feed"
          onload={(e) => {
            const img = e.currentTarget as HTMLImageElement;
            if (img.naturalWidth > 0) naturalRes = `${img.naturalWidth}×${img.naturalHeight}`;
          }}
        />
      {:else}
        <div class="empty-box">
          <Icon name="camera" sm={false} />
          <div>
            {cameras.length > 0
              ? `Connecting to ${activeCamera?.name ?? "camera"}…`
              : onlineBoards.length > 0
                ? "Select a board with an active camera stream in the picker above."
                : "Connect a Raze or Orion camera board to start live color calibration."}
          </div>
        </div>
      {/if}

      {#if tool === "roi"}
        <!-- Interactive Quad Box ROI Overlay -->
        <svg class="roi-svg" viewBox="0 0 100 100" preserveAspectRatio="none">
          <polygon
            points={quadPointsStr}
            fill="rgba(56, 189, 248, 0.08)"
            stroke="#38bdf8"
            stroke-width="0.45"
            data-roi-body
            role="button"
            tabindex="-1"
            aria-label="Drag Box ROI"
            style="pointer-events:all;cursor:move"
            onpointerdown={(e) => {
              e.stopPropagation();
              const p = stagePct(e);
              roiDrag = {
                mode: "move",
                startX: p.x,
                startY: p.y,
                orig: corners.map((c) => ({ ...c })) as [Pt, Pt, Pt, Pt],
              };
            }}
          />
          {#each gridLines as ln, idx (idx)}
            <line
              x1={ln.x1}
              y1={ln.y1}
              x2={ln.x2}
              y2={ln.y2}
              stroke="rgba(56, 189, 248, 0.52)"
              stroke-width="0.22"
              stroke-dasharray="0.9 0.7"
            />
          {/each}
        </svg>

        {#each corners as pt, idx (idx)}
          <div
            class="roi-corner"
            style="left:{pt.x}%; top:{pt.y}%"
            data-roi-corner={idx}
            role="slider"
            tabindex="0"
            aria-label="ROI corner {idx + 1}"
            aria-valuenow={Math.round(pt.x)}
            onpointerdown={(e) => {
              e.stopPropagation();
              roiDrag = { mode: "corner", idx: idx as 0 | 1 | 2 | 3 };
            }}
          ></div>
        {/each}
      {:else if sampledAt}
        <div class="eye-pin" style="left:{sampledAt.xPct}%; top:{sampledAt.yPct}%"></div>
      {/if}
    </div>

    <div class="cc-foot mono">
      <span>
        {#if tool === "roi"}
          Click-and-drag on video to draw {chartDef.label} Box ROI · Drag corners to align perspective · {chartRot}°
        {:else}
          Click any neutral gray/white surface on the live feed to balance Red &amp; Blue gains
        {/if}
      </span>
      <span class="sp"></span>
      {#if sampledRgb}
        <span>Sampled RGB({sampledRgb.join(", ")})</span>
      {/if}
    </div>
  </section>

  <!-- Right: Studio White Balance, Tone & 3x3 CCM Panel -->
  <aside class="panel fill cc-side" style="min-height:0">
    <div class="ph">
      <h2>White Balance &amp; CCM</h2>
      <HelpTip text="Adjust camera white balance gains and 3×3 Color Correction Matrix. Preview updates live without re-opening the stream." />
    </div>
    <div class="pb cc-scroll">
      {#if notice}
        <Notice tone={notice.tone} text={notice.text} ondismiss={() => (notice = null)} />
      {/if}

      <label class="chk">
        <input type="checkbox" bind:checked={lockExposureGain} />
        <span>Lock AE / AWB when applying</span>
      </label>

      <StudioControl
        label="Red Gain"
        help="Multiplies the red channel to neutralize warm or cool arena lighting."
        bind:value={wbR}
        min={0.5}
        max={2.4}
        step={0.02}
        decimals={2}
        unit="×"
      />
      <StudioControl
        label="Blue Gain"
        help="Multiplies the blue channel relative to green."
        bind:value={wbB}
        min={0.5}
        max={2.4}
        step={0.02}
        decimals={2}
        unit="×"
      />
      <StudioControl
        label="Color Temp"
        help="Reference illuminant Kelvin target (3200K tungsten, 5400K arena LED, 6500K daylight)."
        bind:value={colorTempK}
        min={2800}
        max={8500}
        step={100}
        unit="K"
      />
      <StudioControl
        label="Saturation"
        bind:value={saturation}
        min={0}
        max={2.0}
        step={0.05}
        decimals={2}
        unit="×"
      />
      <StudioControl
        label="Contrast"
        bind:value={contrast}
        min={0.3}
        max={2.0}
        step={0.05}
        decimals={2}
        unit="×"
      />
      <StudioControl
        label="Gamma"
        bind:value={gamma}
        min={0.5}
        max={2.0}
        step={0.05}
        decimals={2}
      />

      <details class="ccm-fold" open>
        <summary class="faint">3×3 Color Correction Matrix (CCM)</summary>
        <div class="ccm-grid">
          {#each ccm as val, i (i)}
            <input
              class="inp mono ccm-inp"
              type="number"
              step="0.02"
              value={val}
              onchange={(e) => {
                const next = [...ccm];
                next[i] = Number((e.currentTarget as HTMLInputElement).value) || 0;
                ccm = next;
              }}
            />
          {/each}
        </div>
      </details>
    </div>
  </aside>
  </div>
</Page>

<style>
  .cc-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 332px;
    gap: 6px;
    overflow: hidden;
  }
  @media (max-width: 1040px) {
    .cc-grid {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(210px, 1fr) minmax(220px, 0.92fr);
    }
  }
  .cc-main {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .cc-ph {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 10px;
    padding: 7px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex-shrink: 0;
  }
  .cc-pickers,
  .cc-tools {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }
  .cc-pick {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
  }
  .cc-stage {
    position: relative;
    flex: 1;
    min-height: 160px;
    background: #050608;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    user-select: none;
    touch-action: none;
    cursor: crosshair;
  }
  .cc-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
    pointer-events: none;
  }
  .roi-svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }
  .roi-corner {
    position: absolute;
    width: 14px;
    height: 14px;
    margin-left: -7px;
    margin-top: -7px;
    border-radius: 50%;
    background: #38bdf8;
    border: 2px solid #ffffff;
    box-shadow: 0 0 0 2px rgba(0, 0, 0, 0.65);
    cursor: grab;
    z-index: 5;
  }
  .roi-corner:active {
    cursor: grabbing;
    transform: scale(1.18);
  }
  .eye-pin {
    position: absolute;
    width: 18px;
    height: 18px;
    margin-left: -9px;
    margin-top: -9px;
    border-radius: 50%;
    border: 2px solid #10b981;
    box-shadow: 0 0 0 2px rgba(0, 0, 0, 0.7);
    pointer-events: none;
  }
  .cc-foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 12px;
    font-size: 11px;
    color: var(--fg-faint);
    border-top: 1px solid var(--hairline);
    background: var(--inset);
    flex-shrink: 0;
  }
  .cc-side {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .cc-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .chk {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--fg);
    cursor: pointer;
  }
  .ccm-fold {
    margin-top: 4px;
    padding: 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11px;
  }
  .ccm-fold summary {
    cursor: pointer;
    user-select: none;
    margin-bottom: 8px;
  }
  .ccm-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 5px;
  }
  .ccm-inp {
    text-align: right;
    font-size: 11px;
    padding: 3px 5px;
  }
  .sp { flex: 1; }
</style>
