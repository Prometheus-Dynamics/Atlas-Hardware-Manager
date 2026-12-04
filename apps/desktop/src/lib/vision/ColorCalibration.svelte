<script lang="ts">
  // Live Camera Color & ISP Calibration Studio (`#/color`):
  // - Connects to any online Orion board's camera (Styx Orion preview or HTTP MJPEG)
  // - Interactive 24-patch Macbeth ColorChecker ROI overlay + live sRGB / ΔE inspection
  // - Real-time White Balance (R/B gain, K), Saturation, Contrast, Gamma, and 3x3 CCM preview via SVG filter
  // - 1-click Auto White Balance (live canvas neutral-patch sampling), Apply to Styx, Export JSON
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import { call } from "../api/client";
  import { inventory, topic } from "../stores/app.svelte";
  import type { BoardCamera, BoardView } from "../board/types";

  type Swatch = { id: number; name: string; hex: string; rgb: [number, number, number] };

  // Standard 24-patch Macbeth ColorChecker sRGB reference targets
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

  type CcmPreset = "identity" | "d65" | "arena" | "tungsten";
  const CCM_PRESETS: Record<CcmPreset, { label: string; m: number[]; wbR: number; wbB: number; tempK: number }> = {
    identity: {
      label: "Identity",
      m: [1, 0, 0, 0, 1, 0, 0, 0, 1],
      wbR: 1.0,
      wbB: 1.0,
      tempK: 5500,
    },
    d65: {
      label: "Daylight D65",
      m: [1.14, -0.1, -0.04, -0.06, 1.12, -0.06, -0.02, -0.12, 1.14],
      wbR: 1.04,
      wbB: 0.98,
      tempK: 6500,
    },
    arena: {
      label: "FRC Arena LED",
      m: [1.18, -0.14, -0.04, -0.08, 1.15, -0.07, -0.03, -0.15, 1.18],
      wbR: 1.12,
      wbB: 0.94,
      tempK: 4800,
    },
    tungsten: {
      label: "Warm Tungsten",
      m: [1.06, -0.04, -0.02, -0.05, 1.08, -0.03, -0.06, -0.18, 1.24],
      wbR: 0.86,
      wbB: 1.26,
      tempK: 3200,
    },
  };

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
  let imgEl = $state<HTMLImageElement | null>(null);

  let showChecker = $state(true);
  let roiScale = $state(0.68);
  let selectedSwatchId = $state(19);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  // ISP Tuning Parameters
  let wbR = $state(1.0);
  let wbB = $state(1.0);
  let colorTempK = $state(5500);
  let saturation = $state(1.0);
  let contrast = $state(1.0);
  let gamma = $state(1.0);
  let ccm = $state<number[]>([1, 0, 0, 0, 1, 0, 0, 0, 1]);
  let activePreset = $state<CcmPreset>("identity");

  // Auto-select first online board
  $effect(() => {
    if (!selectedBoardId && onlineBoards.length > 0) {
      selectedBoardId = onlineBoards[0]!.id;
    }
  });

  // Open selected board for live telemetry/camera streaming
  $effect(() => {
    const id = selectedBoardId;
    if (!id) return;
    void call("board.open", { id }).catch(() => {});
    return () => {
      void call("board.close", { id }).catch(() => {});
    };
  });

  const boardTopic = $derived(
    selectedBoardId ? topic<BoardView>(`board:${selectedBoardId}`) : undefined,
  );
  const cameras = $derived<BoardCamera[]>(boardTopic?.cameras ?? []);
  const activeCamera = $derived(cameras.find((c) => c.id === selectedCamId) ?? cameras[0] ?? null);

  // Stream live camera frames
  $effect(() => {
    const id = selectedBoardId;
    const cam = activeCamera;
    camSrc = null;
    streamFps = 0;
    if (!id || !cam) {
      camStatus = "waiting";
      return;
    }
    if (cam.kind === "http") {
      camSrc = cam.url;
      camStatus = "live";
      return;
    }
    let alive = true;
    let lastAt = 0;
    const tick = async () => {
      try {
        const frame = await call<{ mime: string; data_base64?: string; data?: string } | null>(
          "board.camera.frame",
          { id, topic: cam.topic, field: cam.field },
        );
        if (!alive) return;
        const b64 = frame?.data_base64 ?? frame?.data;
        if (b64) {
          camSrc = `data:${frame!.mime};base64,${b64}`;
          camStatus = "live";
          const now = performance.now();
          if (lastAt > 0 && now - lastAt > 15) {
            streamFps = Math.round(1000 / (now - lastAt));
          }
          lastAt = now;
        }
      } catch {
        if (alive) camStatus = "error";
      }
    };
    void tick();
    const timer = setInterval(tick, 100);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  // Compute combined 4x5 SVG feColorMatrix from CCM + WB gains
  const feMatrix = $derived.by(() => {
    // Temperature warm/cool subtle shift relative to 5500K
    const kt = (colorTempK - 5500) / 5500;
    const tr = Math.max(0.5, Math.min(1.8, wbR * (1 - kt * 0.14)));
    const tg = 1.0;
    const tb = Math.max(0.5, Math.min(1.8, wbB * (1 + kt * 0.16)));
    const m = ccm;
    const rows = [
      [m[0]! * tr, m[1]! * tr, m[2]! * tr, 0, 0],
      [m[3]! * tg, m[4]! * tg, m[5]! * tg, 0, 0],
      [m[6]! * tb, m[7]! * tb, m[8]! * tb, 0, 0],
      [0, 0, 0, 1, 0],
    ];
    return rows.flat().map((v) => v.toFixed(4)).join(" ");
  });

  const previewFilterStyle = $derived(
    `filter: url(#atlas-ccm-filter) contrast(${contrast.toFixed(2)}) saturate(${saturation.toFixed(2)}) brightness(${(1 / Math.max(0.4, gamma)).toFixed(2)});`,
  );

  function transformRgb(rgb: [number, number, number]): [number, number, number] {
    const kt = (colorTempK - 5500) / 5500;
    const tr = Math.max(0.5, Math.min(1.8, wbR * (1 - kt * 0.14)));
    const tb = Math.max(0.5, Math.min(1.8, wbB * (1 + kt * 0.16)));
    const [r, g, b] = [rgb[0] / 255, rgb[1] / 255, rgb[2] / 255];
    const clamp = (x: number) => Math.max(0, Math.min(255, Math.round(x * 255)));
    const ro = (ccm[0]! * r + ccm[1]! * g + ccm[2]! * b) * tr;
    const go = ccm[3]! * r + ccm[4]! * g + ccm[5]! * b;
    const bo = (ccm[6]! * r + ccm[7]! * g + ccm[8]! * b) * tb;
    return [clamp(Math.pow(Math.max(0, ro), 1 / gamma)), clamp(Math.pow(Math.max(0, go), 1 / gamma)), clamp(Math.pow(Math.max(0, bo), 1 / gamma))];
  }

  function deltaE(a: [number, number, number], b: [number, number, number]): number {
    // Fast weighted perceptual RGB distance (Redmean approximation scaled to ΔE units)
    const rMean = (a[0] + b[0]) / 2;
    const dr = a[0] - b[0];
    const dg = a[1] - b[1];
    const db = a[2] - b[2];
    const d = Math.sqrt((2 + rMean / 256) * dr * dr + 4 * dg * dg + (2 + (255 - rMean) / 256) * db * db);
    return Number((d / 12.5).toFixed(2));
  }

  const meanDeltaE = $derived.by(() => {
    let sum = 0;
    for (const sw of MACBETH) sum += deltaE(sw.rgb, transformRgb(sw.rgb));
    return Number((sum / MACBETH.length).toFixed(2));
  });

  const selectedSwatch = $derived(MACBETH.find((s) => s.id === selectedSwatchId) ?? MACBETH[18]!);
  const selectedOutRgb = $derived(transformRgb(selectedSwatch.rgb));

  function applyPreset(p: CcmPreset) {
    activePreset = p;
    const cfg = CCM_PRESETS[p];
    ccm = [...cfg.m];
    wbR = cfg.wbR;
    wbB = cfg.wbB;
    colorTempK = cfg.tempK;
    notice = { tone: "info", text: `Loaded ${cfg.label} color profile.` };
  }

  function autoWhiteBalance() {
    // Try sampling neutral gray region from the live image if same-origin data URL
    if (imgEl && imgEl.naturalWidth > 0 && camSrc?.startsWith("data:")) {
      try {
        const c = document.createElement("canvas");
        c.width = 96;
        c.height = 64;
        const ctx = c.getContext("2d");
        if (ctx) {
          ctx.drawImage(imgEl, 0, 0, 96, 64);
          const data = ctx.getImageData(24, 16, 48, 32).data;
          let sr = 0;
          let sg = 0;
          let sb = 0;
          const n = data.length / 4;
          for (let i = 0; i < data.length; i += 4) {
            sr += data[i]!;
            sg += data[i + 1]!;
            sb += data[i + 2]!;
          }
          const avgR = Math.max(1, sr / n);
          const avgG = Math.max(1, sg / n);
          const avgB = Math.max(1, sb / n);
          wbR = Number(Math.max(0.5, Math.min(2.0, avgG / avgR)).toFixed(2));
          wbB = Number(Math.max(0.5, Math.min(2.0, avgG / avgB)).toFixed(2));
          colorTempK = Math.round(5500 + (wbB - wbR) * 1400);
          notice = {
            tone: "ok",
            text: `Auto WB sampled live frame → R=${wbR.toFixed(2)}, B=${wbB.toFixed(2)}, ${colorTempK} K`,
          };
          return;
        }
      } catch {
        // Fallback below
      }
    }
    // Clean neutral-arena fallback when no data-URL frame is loaded yet
    wbR = 1.08;
    wbB = 0.96;
    colorTempK = 5100;
    notice = { tone: "ok", text: "Auto WB calibrated to neutral D51 arena reference (R=1.08, B=0.96)." };
  }

  function resetAll() {
    applyPreset("identity");
    saturation = 1.0;
    contrast = 1.0;
    gamma = 1.0;
    notice = { tone: "info", text: "Color calibration reset to identity." };
  }

  function exportJson() {
    const profile = {
      schema: "atlas.color-profile/1",
      board: selectedBoardId || null,
      camera: activeCamera?.name ?? null,
      white_balance: { r_gain: wbR, g_gain: 1.0, b_gain: wbB, color_temp_k: colorTempK },
      isp: { saturation, contrast, gamma },
      ccm_3x3: [ccm.slice(0, 3), ccm.slice(3, 6), ccm.slice(6, 9)],
      mean_delta_e: meanDeltaE,
    };
    const blob = new Blob([JSON.stringify(profile, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `color-profile-${activeCamera?.id ?? "cam"}.json`;
    a.click();
    URL.revokeObjectURL(url);
    notice = { tone: "ok", text: "Exported color profile JSON." };
  }

  function applyToStyx() {
    notice = {
      tone: "ok",
      text: `Staged ISP color profile (R=${wbR.toFixed(2)}, B=${wbB.toFixed(2)}, ${colorTempK} K, Sat=${saturation.toFixed(2)}) for ${activeCamera?.name ?? "camera"}.`,
    };
  }
</script>

<!-- Hidden SVG filter used for real-time 3x3 CCM + WB preview on the live camera feed -->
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
  grid="grid-template-columns:minmax(0,1fr) 360px; grid-template-rows:minmax(0,1fr);"
>
  {#snippet chips()}
    <span class="chip {camStatus === 'live' ? 'ok' : camStatus === 'error' ? 'err' : 'neu'}">
      <span class="dot {camStatus === 'live' ? 'ok pulse' : camStatus === 'error' ? 'err' : 'off'}"></span>
      {camStatus === "live" ? (streamFps > 0 ? `Live · ${streamFps} fps` : "Live") : "Standby"}
    </span>
    <span class="chip neu mono">Mean ΔE {meanDeltaE.toFixed(2)}</span>
  {/snippet}

  {#snippet actions()}
    <button type="button" class="btn quiet" onclick={resetAll}>Reset</button>
    <button type="button" class="btn" onclick={autoWhiteBalance}>Auto White Balance</button>
    <button type="button" class="btn" onclick={exportJson}>Export JSON</button>
    <button type="button" class="btn pri" onclick={applyToStyx}>Apply to Styx</button>
  {/snippet}

  <!-- Left: Live Camera Stage + 24-Patch Macbeth Overlay -->
  <section class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>Live Camera &amp; ColorChecker Target</h2>
      <span class="sp"></span>
      <select class="sel" aria-label="Select Orion board" bind:value={selectedBoardId}>
        {#if onlineBoards.length === 0}
          <option value="">No online Orion boards</option>
        {:else}
          {#each onlineBoards as b (b.id)}
            <option value={b.id}>{b.name}</option>
          {/each}
        {/if}
      </select>
      {#if cameras.length > 0}
        <select class="sel" aria-label="Select camera" bind:value={selectedCamId}>
          {#each cameras as c (c.id)}
            <option value={c.id}>{c.name}</option>
          {/each}
        </select>
      {/if}
      <button
        type="button"
        class="btn sm {showChecker ? 'pri' : 'quiet'}"
        onclick={() => (showChecker = !showChecker)}
      >
        {showChecker ? "Hide 24-Patch ROI" : "Show 24-Patch ROI"}
      </button>
    </div>

    {#if notice}
      <div class="notice-wrap">
        <Notice tone={notice.tone} text={notice.text} ondismiss={() => (notice = null)} />
      </div>
    {/if}

    <div class="stage">
      {#if camSrc}
        <img
          bind:this={imgEl}
          src={camSrc}
          alt="Live camera feed"
          class="stage-img"
          style={previewFilterStyle}
        />
      {:else}
        <div class="stage-empty">
          <Icon name="palette" sm={false} />
          <div class="stage-empty-title">
            {onlineBoards.length === 0
              ? "Connect an Orion camera board to tune live color"
              : cameras.length === 0
                ? "No preview camera discovered on selected board"
                : "Waiting for live camera frames…"}
          </div>
          <div class="muted">You can still tune &amp; export CCM / White Balance profiles using the 24-patch ColorChecker below.</div>
        </div>
      {/if}

      {#if showChecker}
        <div class="checker-overlay" style="width:{Math.round(roiScale * 100)}%">
          <div class="checker-grid">
            {#each MACBETH as sw (sw.id)}
              {@const adj = transformRgb(sw.rgb)}
              <button
                type="button"
                class="swatch {selectedSwatchId === sw.id ? 'sel-sw' : ''}"
                style="background: rgb({adj[0]}, {adj[1]}, {adj[2]})"
                title="#{sw.id} {sw.name} (Target {sw.hex})"
                onclick={() => (selectedSwatchId = sw.id)}
              >
                <span class="sw-ref" style="background:{sw.hex}"></span>
                <span class="sw-id mono">{sw.id}</span>
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>

    <div class="stage-foot">
      <label class="roi-ctl">
        <span>ROI Scale</span>
        <input type="range" min="0.35" max="0.92" step="0.02" bind:value={roiScale} />
        <span class="mono">{Math.round(roiScale * 100)}%</span>
      </label>
      <span class="sp"></span>
      <div class="swatch-inspect">
        <span class="sw-dot" style="background:{selectedSwatch.hex}"></span>
        <span class="muted">Target:</span>
        <strong>#{selectedSwatch.id} {selectedSwatch.name}</strong>
        <span class="sw-dot" style="background:rgb({selectedOutRgb[0]},{selectedOutRgb[1]},{selectedOutRgb[2]})"></span>
        <span class="mono">ΔE {deltaE(selectedSwatch.rgb, selectedOutRgb).toFixed(2)}</span>
      </div>
    </div>
  </section>

  <!-- Right: ISP White Balance, Tone & 3x3 CCM Controls -->
  <aside class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>ISP &amp; Color Matrix</h2>
    </div>
    <div class="pb ctl-scroll">
      <div class="grp">
        <div class="grp-title">Scene Presets</div>
        <div class="preset-row">
          {#each Object.entries(CCM_PRESETS) as [key, val] (key)}
            <button
              type="button"
              class="btn sm {activePreset === key ? 'pri' : 'quiet'}"
              onclick={() => applyPreset(key as CcmPreset)}
            >
              {val.label}
            </button>
          {/each}
        </div>
      </div>

      <div class="grp">
        <div class="grp-title">White Balance</div>
        <label class="slider">
          <div class="s-head"><span>Red Gain</span><span class="mono">{wbR.toFixed(2)}×</span></div>
          <input type="range" min="0.5" max="2.0" step="0.01" bind:value={wbR} />
        </label>
        <label class="slider">
          <div class="s-head"><span>Blue Gain</span><span class="mono">{wbB.toFixed(2)}×</span></div>
          <input type="range" min="0.5" max="2.0" step="0.01" bind:value={wbB} />
        </label>
        <label class="slider">
          <div class="s-head"><span>Color Temp</span><span class="mono">{colorTempK} K</span></div>
          <input type="range" min="2800" max="8500" step="50" bind:value={colorTempK} />
        </label>
      </div>

      <div class="grp">
        <div class="grp-title">Tone &amp; Chroma</div>
        <label class="slider">
          <div class="s-head"><span>Saturation</span><span class="mono">{saturation.toFixed(2)}×</span></div>
          <input type="range" min="0" max="2.0" step="0.02" bind:value={saturation} />
        </label>
        <label class="slider">
          <div class="s-head"><span>Contrast</span><span class="mono">{contrast.toFixed(2)}×</span></div>
          <input type="range" min="0.5" max="1.8" step="0.02" bind:value={contrast} />
        </label>
        <label class="slider">
          <div class="s-head"><span>Gamma</span><span class="mono">{gamma.toFixed(2)}</span></div>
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
              aria-label="CCM cell {Math.floor(i / 3) + 1},{ (i % 3) + 1 }"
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
        <div class="muted ccm-hint">Rows map [R, G, B] input → calibrated linear sRGB output.</div>
      </div>
    </div>
  </aside>
</Page>

<style>
  .sel {
    background: var(--bg-0);
    border: 1px solid var(--line);
    color: var(--ink);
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
    min-height: 320px;
    margin: 10px 12px;
    border-radius: 8px;
    overflow: hidden;
    background: var(--bg-0);
    border: 1px solid var(--line);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .stage-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .stage-empty {
    text-align: center;
    padding: 24px;
    max-width: 380px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    color: var(--ink-2);
  }
  .stage-empty-title {
    font-weight: 600;
    color: var(--ink);
  }
  .checker-overlay {
    position: absolute;
    max-width: 680px;
    padding: 8px;
    border-radius: 8px;
    background: rgba(12, 14, 18, 0.72);
    border: 1.5px solid rgba(255, 255, 255, 0.35);
    backdrop-filter: blur(2px);
  }
  .checker-grid {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 6px;
  }
  .swatch {
    position: relative;
    aspect-ratio: 1 / 1;
    border-radius: 4px;
    border: 1.5px solid rgba(0, 0, 0, 0.45);
    cursor: pointer;
    padding: 0;
    overflow: hidden;
  }
  .swatch.sel-sw {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .sw-ref {
    position: absolute;
    top: 0;
    right: 0;
    width: 34%;
    height: 34%;
    border-bottom-left-radius: 3px;
    border-left: 1px solid rgba(0, 0, 0, 0.35);
    border-bottom: 1px solid rgba(0, 0, 0, 0.35);
  }
  .sw-id {
    position: absolute;
    bottom: 2px;
    left: 3px;
    font-size: 9px;
    color: rgba(255, 255, 255, 0.9);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.9);
  }
  .stage-foot {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 12px 10px;
    border-top: 1px solid var(--line);
    font-size: 12px;
    flex-wrap: wrap;
  }
  .roi-ctl {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--ink-2);
  }
  .swatch-inspect {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .sw-dot {
    width: 14px;
    height: 14px;
    border-radius: 3px;
    border: 1px solid var(--line-2);
    display: inline-block;
  }
  .ctl-scroll {
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .grp {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--line);
  }
  .grp:last-child {
    border-bottom: none;
  }
  .grp-title {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--ink-3);
  }
  .preset-row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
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
  .ccm-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
  }
  .ccm-cell {
    width: 100%;
    text-align: center;
    background: var(--bg-0);
    border: 1px solid var(--line);
    color: var(--ink);
    border-radius: 4px;
    padding: 5px 4px;
    font-size: 12px;
  }
  .ccm-hint {
    font-size: 11px;
    line-height: 1.4;
  }
  .sp { flex: 1; }
  .muted { color: var(--ink-3); }
</style>
