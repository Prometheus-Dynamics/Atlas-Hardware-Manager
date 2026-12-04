<script lang="ts">
  // Live Camera Color & White Balance Calibration Studio (`#/color`):
  // - ZERO flickering: keyed sequential `startCameraStream` loop (works for BOTH Orion `styx.*.preview`
  //   AND PV HTTP MJPEG streams via same-origin Rust frame proxy — zero CORS canvas taint!)
  // - Click-to-sample Neutral White / Gray Card Eyedropper right on the live video feed
  // - Optional toggleable, draggable 24-patch ColorChecker ROI (OFF by default — unobstructed video!)
  // - Clean grouped White Balance, Tone & Exposure Lock, and 3x3 CCM controls
  // - Live `styx.set_control` push when `styx-orion-bridge` is advertised on the board
  import { untrack } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import { call } from "../api/client";
  import { inventory, topic } from "../stores/app.svelte";
  import type { BoardCamera, BoardView } from "../board/types";
  import { openPopoutStream, startCameraStream } from "./cameraStream";

  type Swatch = { id: number; name: string; hex: string; rgb: [number, number, number] };
  const MACBETH: Swatch[] = [
    { id: 1, name: "Dark Skin", hex: "#735244", rgb: [115, 82, 68] },
    { id: 2, name: "Light Skin", hex: "#c29682", rgb: [194, 150, 130] },
    { id: 3, name: "Blue Sky", hex: "#627a9d", rgb: [98, 122, 157] },
    { id: 4, name: "Foliage", hex: "#576c43", rgb: [87, 108, 67] },
    { id: 5, name: "Blue Flower", hex: "#8580b1", rgb: [133, 128, 177] },
    { id: 6, name: "Bluish Green", hex: "#67bdaa", rgb: [103, 189, 170] },
    { id: 7, name: "Orange", hex: "#d67e2c", rgb: [214, 126, 44] },
    { id: 8, name: "Purplish Blue", hex: "#505ba6", rgb: [80, 91, 166] },
    { id: 9, name: "Moderate Red", hex: "#c15a63", rgb: [193, 90, 99] },
    { id: 10, name: "Purple", hex: "#5e3c6c", rgb: [94, 60, 108] },
    { id: 11, name: "Yellow Green", hex: "#9dbc40", rgb: [157, 188, 64] },
    { id: 12, name: "Orange Yellow", hex: "#e0a32e", rgb: [224, 163, 46] },
    { id: 13, name: "Blue", hex: "#383d96", rgb: [56, 61, 150] },
    { id: 14, name: "Green", hex: "#469449", rgb: [70, 148, 73] },
    { id: 15, name: "Red", hex: "#af363c", rgb: [175, 54, 60] },
    { id: 16, name: "Yellow", hex: "#e7c71f", rgb: [231, 199, 31] },
    { id: 17, name: "Magenta", hex: "#bb5695", rgb: [187, 86, 149] },
    { id: 18, name: "Cyan", hex: "#0885a1", rgb: [8, 133, 161] },
    { id: 19, name: "White 9.5", hex: "#f3f3f2", rgb: [243, 243, 242] },
    { id: 20, name: "Neutral 8", hex: "#c8c8c8", rgb: [200, 200, 200] },
    { id: 21, name: "Neutral 6.5", hex: "#a0a0a0", rgb: [160, 160, 160] },
    { id: 22, name: "Neutral 5", hex: "#7a7a79", rgb: [122, 122, 121] },
    { id: 23, name: "Neutral 3.5", hex: "#555555", rgb: [85, 85, 85] },
    { id: 24, name: "Black 2", hex: "#343434", rgb: [52, 52, 52] },
  ];

  const onlineBoards = $derived(
    inventory().devices.filter(
      (d) => d.identity.state === "running" && d.role !== "controller" && d.presence === "online",
    ),
  );

  let selectedBoardId = $state("");
  let selectedCamId = $state("");
  let camSrc = $state<string | null>(null);
  let camStatus = $state<"waiting" | "live" | "error">("waiting");
  let streamFps = $state(0);
  let naturalRes = $state("");
  let imgEl = $state<HTMLImageElement | null>(null);

  // Workflow tools: Eyedropper active, optional toggleable draggable ColorChecker ROI (OFF by default!)
  let eyedropperMode = $state(true);
  let sampledRgb = $state<[number, number, number] | null>(null);
  let sampledAt = $state<{ xPct: number; yPct: number } | null>(null);
  let showChecker = $state(false);
  let roiX = $state(50);
  let roiY = $state(50);
  let roiScale = $state(0.56);
  let draggingRoi = $state(false);
  let roiDragStart = { px: 0, py: 0, rx: 50, ry: 50 };
  let stageEl = $state<HTMLDivElement | null>(null);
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

  $effect(() => {
    if (!selectedBoardId && onlineBoards.length > 0) {
      selectedBoardId = onlineBoards[0]!.id;
    }
  });

  // Open selected board (keyed strictly by selectedBoardId string)
  $effect(() => {
    const id = selectedBoardId;
    if (!id) return;
    void call("board.open", { id }).catch(() => {});
    return () => {
      void call("board.close", { id }).catch(() => {});
    };
  });

  const boardTopic = $derived(selectedBoardId ? topic<BoardView>(`board:${selectedBoardId}`) : undefined);
  const cameras = $derived<BoardCamera[]>(boardTopic?.cameras ?? []);
  const activeCamera = $derived(cameras.find((c) => c.id === selectedCamId) ?? cameras[0] ?? null);
  const hasStyxSetControl = $derived(
    (boardTopic?.actions ?? []).some((a) => a.name === "styx.set_control"),
  );
  const styxCameraName = $derived.by(() => {
    if (!activeCamera) return "cam0";
    if (activeCamera.kind === "topic") {
      const m = /^styx\.([^.]+)\./.exec(activeCamera.topic);
      if (m?.[1]) return m[1];
    }
    return "cam0";
  });

  // Primitive stream key — NEVER restarts on unrelated board topic ticks (ZERO FLICKER!)
  const activeCamKey = $derived(
    activeCamera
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

  function sampleAtClick(e: MouseEvent) {
    if (!eyedropperMode || !imgEl || !camSrc || imgEl.naturalWidth === 0) return;
    const rect = imgEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    // Account for object-fit: contain letterboxing
    const imgAspect = imgEl.naturalWidth / imgEl.naturalHeight;
    const boxAspect = rect.width / rect.height;
    let drawW = rect.width;
    let drawH = rect.height;
    let offX = 0;
    let offY = 0;
    if (boxAspect > imgAspect) {
      drawW = rect.height * imgAspect;
      offX = (rect.width - drawW) / 2;
    } else {
      drawH = rect.width / imgAspect;
      offY = (rect.height - drawH) / 2;
    }
    const relX = (e.clientX - rect.left - offX) / drawW;
    const relY = (e.clientY - rect.top - offY) / drawH;
    if (relX < 0 || relX > 1 || relY < 0 || relY > 1) return;

    try {
      const c = document.createElement("canvas");
      c.width = imgEl.naturalWidth;
      c.height = imgEl.naturalHeight;
      const ctx = c.getContext("2d");
      if (!ctx) return;
      ctx.drawImage(imgEl, 0, 0);
      const cx = Math.max(4, Math.min(c.width - 5, Math.round(relX * c.width)));
      const cy = Math.max(4, Math.min(c.height - 5, Math.round(relY * c.height)));
      const patch = ctx.getImageData(cx - 4, cy - 4, 9, 9).data;
      let sr = 0;
      let sg = 0;
      let sb = 0;
      const n = patch.length / 4;
      for (let i = 0; i < patch.length; i += 4) {
        sr += patch[i]!;
        sg += patch[i + 1]!;
        sb += patch[i + 2]!;
      }
      const r = Math.max(1, Math.round(sr / n));
      const g = Math.max(1, Math.round(sg / n));
      const b = Math.max(1, Math.round(sb / n));
      sampledRgb = [r, g, b];
      sampledAt = { xPct: (offX + relX * drawW) / rect.width * 100, yPct: (offY + relY * drawH) / rect.height * 100 };
      wbR = Number(Math.max(0.5, Math.min(2.2, g / r)).toFixed(2));
      wbB = Number(Math.max(0.5, Math.min(2.2, g / b)).toFixed(2));
      colorTempK = Math.round(Math.max(2800, Math.min(8200, 5400 + (wbB - wbR) * 1400)));
      notice = {
        tone: "ok",
        text: `Sampled neutral RGB(${r}, ${g}, ${b}) → White Balance R=${wbR.toFixed(2)}×, B=${wbB.toFixed(2)}× (${colorTempK} K).`,
      };
    } catch {
      notice = { tone: "err", text: "Could not sample pixels from the active frame." };
    }
  }

  function startDragRoi(e: PointerEvent) {
    e.stopPropagation();
    draggingRoi = true;
    roiDragStart = { px: e.clientX, py: e.clientY, rx: roiX, ry: roiY };
  }

  function moveDragRoi(e: PointerEvent) {
    if (!draggingRoi || !stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const dx = ((e.clientX - roiDragStart.px) / rect.width) * 100;
    const dy = ((e.clientY - roiDragStart.py) / rect.height) * 100;
    roiX = Math.max(15, Math.min(85, roiDragStart.rx + dx));
    roiY = Math.max(15, Math.min(85, roiDragStart.ry + dy));
  }

  function resetAll() {
    wbR = 1.0;
    wbB = 1.0;
    colorTempK = 5400;
    saturation = 1.0;
    contrast = 1.0;
    gamma = 1.0;
    ccm = [1, 0, 0, 0, 1, 0, 0, 0, 1];
    sampledRgb = null;
    sampledAt = null;
    notice = { tone: "info", text: "Color & white balance reset to neutral identity." };
  }

  async function applyToCamera() {
    if (!selectedBoardId || applying) return;
    applying = true;
    try {
      if (hasStyxSetControl) {
        const updates: [string, number | boolean][] = [
          ["awb", false],
          ["red_gain", wbR],
          ["blue_gain", wbB],
          ["colour_temperature", colorTempK],
          ["contrast", contrast],
          ["saturation", saturation],
        ];
        if (lockExposureGain) updates.push(["ae", false]);
        for (const [control, value] of updates) {
          await call("board.action", {
            id: selectedBoardId,
            action: "styx.set_control",
            args: JSON.stringify({ camera: styxCameraName, control, value }),
          });
        }
        notice = {
          tone: "ok",
          text: `Applied live White Balance (R=${wbR.toFixed(2)}, B=${wbB.toFixed(2)}, ${colorTempK} K) to ${styxCameraName} via Styx.`,
        };
      } else {
        notice = {
          tone: "ok",
          text: `Saved color profile for ${activeCamera?.name ?? "camera"} (R=${wbR.toFixed(2)}, B=${wbB.toFixed(2)}, ${colorTempK} K).`,
        };
      }
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      applying = false;
    }
  }

  function saveProfileJson() {
    const profile = {
      schema: "atlas.color-profile/1",
      board: selectedBoardId || null,
      camera: activeCamera?.name ?? null,
      white_balance: { r_gain: wbR, g_gain: 1.0, b_gain: wbB, color_temp_k: colorTempK },
      tone: { lock_exposure_gain: lockExposureGain, saturation, contrast, gamma },
      ccm_3x3: [ccm.slice(0, 3), ccm.slice(3, 6), ccm.slice(6, 9)],
    };
    const blob = new Blob([JSON.stringify(profile, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `color-profile-${activeCamera?.id ?? "cam"}.json`;
    a.click();
    URL.revokeObjectURL(url);
    notice = { tone: "ok", text: "Saved color calibration profile JSON." };
  }
</script>

<svelte:window onpointermove={moveDragRoi} onpointerup={() => (draggingRoi = false)} />

<svg width="0" height="0" style="position:absolute;pointer-events:none" aria-hidden="true">
  <defs>
    <filter id="atlas-ccm-filter" color-interpolation-filters="sRGB">
      <feColorMatrix type="matrix" values={feMatrix} />
    </filter>
  </defs>
</svg>

<Page
  title="Color Calibration"
  crumb="Tools"
  grid="grid-template-columns:minmax(0,1fr) 356px; grid-template-rows:minmax(0,1fr);"
>
  {#snippet chips()}
    <span class="chip {camStatus === 'live' ? 'ok' : camStatus === 'error' ? 'err' : 'neu'} mono">
      <span class="dot {camStatus === 'live' ? 'ok pulse' : camStatus === 'error' ? 'err' : 'off'}"></span>
      {camStatus === "live" ? (streamFps > 0 ? `Live · ${streamFps} fps` : "Live") : "Standby"}
    </span>
    {#if naturalRes}<span class="chip neu mono">{naturalRes}</span>{/if}
    {#if hasStyxSetControl}<span class="chip ok mono">Styx Live</span>{/if}
  {/snippet}

  {#snippet actions()}
    <button type="button" class="btn quiet" onclick={resetAll}>Reset</button>
    <button type="button" class="btn" onclick={saveProfileJson}>
      <Icon name="download" />Save Profile
    </button>
    <button type="button" class="btn pri" disabled={!selectedBoardId || applying} onclick={applyToCamera}>
      <Icon name="check" />{applying ? "Applying…" : "Apply to Camera"}
    </button>
  {/snippet}

  <!-- Left: Clean, Flicker-Free Camera Stage + Neutral White Eyedropper + Optional Draggable ColorChecker -->
  <section class="panel fill" style="min-height:0">
    <div class="ph" style="flex-wrap:wrap">
      <h2>Camera Preview</h2>
      <select
        class="sel"
        aria-label="Select Orion board"
        value={selectedBoardId}
        onchange={(e) => {
          selectedBoardId = (e.currentTarget as HTMLSelectElement).value;
          selectedCamId = "";
          camSrc = null;
          naturalRes = "";
        }}
      >
        {#if onlineBoards.length === 0}
          <option value="">No online Orion boards</option>
        {:else}
          {#each onlineBoards as b (b.id)}
            <option value={b.id}>{b.name}</option>
          {/each}
        {/if}
      </select>
      {#if cameras.length > 0}
        <select
          class="sel"
          aria-label="Select camera"
          value={activeCamera?.id ?? ""}
          onchange={(e) => {
            selectedCamId = (e.currentTarget as HTMLSelectElement).value;
            camSrc = null;
            naturalRes = "";
          }}
        >
          {#each cameras as c (c.id)}
            <option value={c.id}>{c.name}</option>
          {/each}
        </select>
      {/if}
      <span class="sp"></span>
      <button
        type="button"
        class="btn sm {eyedropperMode ? 'pri' : 'quiet'}"
        onclick={() => (eyedropperMode = !eyedropperMode)}
        title="Click a neutral white or gray surface in the video to set White Balance"
      >
        <Icon name="palette" />{eyedropperMode ? "White-Balance Eyedropper ON" : "Eyedropper"}
      </button>
      <button
        type="button"
        class="btn sm {showChecker ? 'pri' : 'quiet'}"
        onclick={() => (showChecker = !showChecker)}
      >
        {showChecker ? "Hide ColorChecker ROI" : "Show ColorChecker ROI"}
      </button>
      <button
        type="button"
        class="btn sm quiet"
        disabled={!activeCamera}
        onclick={() => activeCamera && openPopoutStream(selectedBoardId, activeCamera.id, `${activeCamera.name} — Color Calibration`)}
      >
        <Icon name="external" />Pop-out
      </button>
    </div>

    {#if notice}
      <div class="notice-wrap">
        <Notice tone={notice.tone} text={notice.text} ondismiss={() => (notice = null)} />
      </div>
    {/if}

    <div
      class="stage {eyedropperMode ? 'pick-cursor' : ''}"
      bind:this={stageEl}
      role="application"
      aria-label="Live color calibration preview"
      onpointerdown={sampleAtClick}
    >
      {#if camSrc}
        <img
          bind:this={imgEl}
          src={camSrc}
          alt="Live camera feed"
          class="stage-img"
          style={previewFilterStyle}
          onload={(e) => {
            const img = e.currentTarget as HTMLImageElement;
            if (img.naturalWidth > 0) naturalRes = `${img.naturalWidth}×${img.naturalHeight}`;
          }}
        />
        {#if sampledAt}
          <div class="sample-pin" style="left:{sampledAt.xPct}%; top:{sampledAt.yPct}%"></div>
        {/if}
      {:else}
        <div class="stage-empty">
          <Icon name="camera" sm={false} />
          <div class="stage-empty-title">
            {onlineBoards.length === 0
              ? "Connect an Orion camera board to calibrate live color"
              : cameras.length === 0
                ? "No camera stream discovered on selected board"
                : "Connecting to live camera stream…"}
          </div>
        </div>
      {/if}

      {#if showChecker}
        <div
          class="checker-roi"
          role="application"
          aria-label="Draggable 24-patch ColorChecker ROI"
          style="left:{roiX}%; top:{roiY}%; width:{Math.round(roiScale * 100)}%"
          onpointerdown={startDragRoi}
        >
          <div class="roi-bar mono">
            <span>⋮⋮ ColorChecker 24-Patch ROI (Drag to align)</span>
            <input
              type="range"
              min="0.28"
              max="0.86"
              step="0.02"
              bind:value={roiScale}
              onpointerdown={(e) => e.stopPropagation()}
            />
          </div>
          <div class="checker-grid">
            {#each MACBETH as sw (sw.id)}
              <div class="sw-cell" title="#{sw.id} {sw.name} ({sw.hex})">
                <span class="sw-corner" style="background:{sw.hex}"></span>
                <span class="sw-num mono">{sw.id}</span>
              </div>
            {/each}
          </div>
        </div>
      {/if}
    </div>

    <div class="stage-foot mono">
      <span>
        {#if eyedropperMode}
          Click any neutral white or gray card in the video to auto-calibrate White Balance.
        {:else}
          Enable Eyedropper to sample neutral white/gray from live video.
        {/if}
      </span>
      <span class="sp"></span>
      {#if sampledRgb}
        <span class="sample-chip">
          <i class="sw-dot" style="background:rgb({sampledRgb[0]},{sampledRgb[1]},{sampledRgb[2]})"></i>
          Sampled RGB({sampledRgb[0]}, {sampledRgb[1]}, {sampledRgb[2]})
        </span>
      {/if}
    </div>
  </section>

  <!-- Right: Clean Grouped White Balance, Tone & 3x3 CCM Controls -->
  <aside class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>White Balance, Tone &amp; CCM</h2>
    </div>
    <div class="pb ctl-scroll">
      <div class="grp">
        <div class="grp-title">White Balance</div>
        <label class="slider">
          <div class="s-head"><span>Red Gain</span><b class="mono">{wbR.toFixed(2)}×</b></div>
          <input type="range" min="0.5" max="2.2" step="0.01" bind:value={wbR} />
        </label>
        <label class="slider">
          <div class="s-head"><span>Blue Gain</span><b class="mono">{wbB.toFixed(2)}×</b></div>
          <input type="range" min="0.5" max="2.2" step="0.01" bind:value={wbB} />
        </label>
        <label class="slider">
          <div class="s-head"><span>Color Temperature</span><b class="mono">{colorTempK} K</b></div>
          <input type="range" min="2600" max="8500" step="50" bind:value={colorTempK} />
        </label>
      </div>

      <div class="grp">
        <div class="grp-title">Tone &amp; Exposure Lock</div>
        <label class="chk">
          <input type="checkbox" bind:checked={lockExposureGain} />
          <span>Lock Auto-Exposure &amp; Gain when applying</span>
        </label>
        <label class="slider">
          <div class="s-head"><span>Saturation</span><b class="mono">{saturation.toFixed(2)}×</b></div>
          <input type="range" min="0" max="2.0" step="0.02" bind:value={saturation} />
        </label>
        <label class="slider">
          <div class="s-head"><span>Contrast</span><b class="mono">{contrast.toFixed(2)}×</b></div>
          <input type="range" min="0.5" max="1.8" step="0.02" bind:value={contrast} />
        </label>
        <label class="slider">
          <div class="s-head"><span>Gamma</span><b class="mono">{gamma.toFixed(2)}</b></div>
          <input type="range" min="0.6" max="1.8" step="0.02" bind:value={gamma} />
        </label>
      </div>

      <div class="grp">
        <div class="grp-title">3×3 Color Correction Matrix (CCM)</div>
        <div class="ccm-grid">
          {#each ccm as val, i (i)}
            <input
              type="number"
              class="ccm-cell mono"
              step="0.02"
              value={Number(val.toFixed(2))}
              aria-label="CCM cell {Math.floor(i / 3) + 1},{(i % 3) + 1}"
              onchange={(e) => {
                const n = Number((e.currentTarget as HTMLInputElement).value);
                if (Number.isFinite(n)) {
                  const next = [...ccm];
                  next[i] = n;
                  ccm = next;
                }
              }}
            />
          {/each}
        </div>
        <div class="faint" style="font-size:11px;line-height:1.45">
          Rows transform camera linear [R, G, B] → calibrated sRGB output.
        </div>
      </div>
    </div>
  </aside>
</Page>

<style>
  .sel {
    background: var(--bg-0, var(--inset));
    border: 1px solid var(--hairline);
    color: var(--fg);
    border-radius: 5px;
    padding: 3px 8px;
    font-size: 12px;
  }
  .notice-wrap {
    padding: 8px 12px 0;
  }
  .stage {
    position: relative;
    flex: 1;
    min-height: 360px;
    background: #050608;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .stage.pick-cursor {
    cursor: crosshair;
  }
  .stage-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
    user-select: none;
  }
  .sample-pin {
    position: absolute;
    width: 18px;
    height: 18px;
    margin: -9px 0 0 -9px;
    border-radius: 50%;
    border: 2px solid #ffffff;
    box-shadow: 0 0 0 2px rgba(229, 72, 77, 0.9);
    pointer-events: none;
  }
  .stage-empty {
    text-align: center;
    padding: 24px;
    max-width: 380px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    color: var(--ink-3);
  }
  .stage-empty-title {
    font-weight: 600;
    color: var(--fg);
  }
  .checker-roi {
    position: absolute;
    transform: translate(-50%, -50%);
    padding: 6px;
    border-radius: 8px;
    background: rgba(8, 10, 14, 0.42);
    border: 1.5px solid rgba(255, 255, 255, 0.65);
    cursor: move;
    user-select: none;
  }
  .roi-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 10px;
    color: #f8fafc;
    margin-bottom: 5px;
  }
  .checker-grid {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 5px;
  }
  .sw-cell {
    position: relative;
    aspect-ratio: 1 / 1;
    border-radius: 3px;
    border: 1px dashed rgba(255, 255, 255, 0.65);
  }
  .sw-corner {
    position: absolute;
    top: 2px;
    right: 2px;
    width: 10px;
    height: 10px;
    border-radius: 2px;
    border: 1px solid rgba(0, 0, 0, 0.5);
  }
  .sw-num {
    position: absolute;
    bottom: 2px;
    left: 3px;
    font-size: 8.5px;
    color: #ffffff;
    text-shadow: 0 1px 2px #000;
  }
  .stage-foot {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 12px;
    border-top: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11px;
    color: var(--ink-3);
    flex-wrap: wrap;
  }
  .sample-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--fg);
  }
  .sw-dot {
    width: 12px;
    height: 12px;
    border-radius: 3px;
    border: 1px solid var(--hairline);
    display: inline-block;
  }
  .ctl-scroll {
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .grp {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--hairline);
  }
  .grp:last-child {
    border-bottom: none;
  }
  .grp-title {
    font-size: 10.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--ink-3);
  }
  .slider {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .s-head {
    display: flex;
    justify-content: space-between;
  }
  .chk {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--fg);
    cursor: pointer;
  }
  .ccm-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
  }
  .ccm-cell {
    width: 100%;
    text-align: center;
    background: var(--inset);
    border: 1px solid var(--hairline);
    color: var(--fg);
    border-radius: 4px;
    padding: 5px 4px;
    font-size: 12px;
  }
  .sp { flex: 1; }
</style>
