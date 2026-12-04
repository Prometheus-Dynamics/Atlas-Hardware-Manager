<script lang="ts">
  // Interactive 16-Pixel RGBW LED Ring Editor & Animator:
  // - Click or click-drag directly on the circular SVG LED ring to paint pixels
  // - Per-channel R / G / B / W sliders + quick color swatches + selection presets (All/Half/Alt/Clear)
  // - Animations, States, Keyframes & Transitions with live playback over `board.ring.set` (`pixels/1`)
  // - 1-click Locate Flash via `board.locate`
  import { onDestroy } from "svelte";
  import { call } from "../api/client";
  import Icon from "../ui/Icon.svelte";

  type RgbaPixel = [number, number, number, number]; // [R, G, B, W]
  type Keyframe = { id: number; name: string; durationMs: number; transition: "cut" | "fade"; pixels: RgbaPixel[] };

  let {
    boardId = "",
    resource = "",
    pixelCount = 16,
    online = true,
    onNotice,
  }: {
    boardId?: string;
    resource?: string;
    pixelCount?: number;
    online?: boolean;
    onNotice?: (tone: "ok" | "err" | "info", text: string) => void;
  } = $props();

  const count = $derived(Math.max(4, Math.min(64, pixelCount || 16)));
  const blankFrame = (n: number): RgbaPixel[] => Array.from({ length: n }, () => [0, 0, 0, 0]);
  const solidFrame = (n: number, c: RgbaPixel): RgbaPixel[] => Array.from({ length: n }, () => [...c] as RgbaPixel);

  let pixels = $state<RgbaPixel[]>(solidFrame(16, [229, 72, 77, 0]));
  let brush = $state<RgbaPixel>([229, 72, 77, 0]);
  let painting = $state(false);
  let sending = $state(false);
  let locating = $state(false);

  // Mode tabs: Paint | Animations | Keyframes
  let mode = $state<"paint" | "anim" | "keyframes">("paint");
  let animPreset = $state<"breathing" | "chase" | "scanner" | "rainbow" | "status_ok" | "status_warn" | "status_err">("breathing");
  let animSpeed = $state(1.2);
  let playing = $state(false);

  // Keyframes & Transitions editor
  let kfSeq = 2;
  let keyframes = $state<Keyframe[]>([
    { id: 1, name: "Crimson Pulse", durationMs: 450, transition: "fade", pixels: solidFrame(16, [229, 40, 48, 0]) },
    { id: 2, name: "Warm White", durationMs: 450, transition: "fade", pixels: solidFrame(16, [255, 220, 200, 120]) },
  ]);
  let activeKfIdx = $state(0);

  $effect(() => {
    if (pixels.length !== count) {
      pixels = Array.from({ length: count }, (_, i) => pixels[i] ?? [0, 0, 0, 0]);
    }
  });

  function rgbwToCss([r, g, b, w]: RgbaPixel): string {
    const rr = Math.min(255, Math.round(r + w * 0.85));
    const gg = Math.min(255, Math.round(g + w * 0.82));
    const bb = Math.min(255, Math.round(b + w * 0.78));
    return `rgb(${rr}, ${gg}, ${bb})`;
  }

  function hexFromBrush(): string {
    return `#${[brush[0], brush[1], brush[2]].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
  }

  function setBrushHex(hex: string) {
    const m = /^#?([0-9a-f]{6})$/i.exec(hex);
    if (!m) return;
    const n = Number.parseInt(m[1]!, 16);
    brush = [(n >> 16) & 255, (n >> 8) & 255, n & 255, brush[3]];
  }

  function paintPixel(idx: number) {
    const next = pixels.map((p, i) => (i === idx ? ([...brush] as RgbaPixel) : p));
    pixels = next;
  }

  function fillPreset(kind: "all" | "alt" | "top" | "bottom" | "off") {
    if (kind === "off") {
      pixels = blankFrame(count);
    } else if (kind === "all") {
      pixels = solidFrame(count, brush);
    } else if (kind === "alt") {
      pixels = Array.from({ length: count }, (_, i) => (i % 2 === 0 ? ([...brush] as RgbaPixel) : [0, 0, 0, 0]));
    } else if (kind === "top") {
      const half = Math.floor(count / 2);
      pixels = Array.from({ length: count }, (_, i) => (i < half ? ([...brush] as RgbaPixel) : [0, 0, 0, 0]));
    } else {
      const half = Math.floor(count / 2);
      pixels = Array.from({ length: count }, (_, i) => (i >= half ? ([...brush] as RgbaPixel) : [0, 0, 0, 0]));
    }
  }

  let inflight = false;
  async function pushFrame(frame: RgbaPixel[], quiet = false) {
    if (!boardId || !online || inflight) return;
    inflight = true;
    if (!quiet) sending = true;
    try {
      await call("board.ring.set", {
        id: boardId,
        resource: resource || undefined,
        pixels: frame,
      });
      if (!quiet) onNotice?.("ok", `Updated LED ring (${frame.length} RGBW pixels).`);
    } catch (e) {
      if (!quiet) onNotice?.("err", `LED ring: ${e instanceof Error ? e.message : String(e)}`);
      else stopPlayback();
    } finally {
      inflight = false;
      if (!quiet) sending = false;
    }
  }

  async function runLocate() {
    if (!boardId || !online || locating) return;
    stopPlayback();
    locating = true;
    try {
      const msg = await call<string>("board.locate", { id: boardId });
      onNotice?.("ok", msg || "Locate flash sent.");
    } catch (e) {
      onNotice?.("err", `Locate: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      locating = false;
    }
  }

  function hsvToRgb(h: number, s: number, v: number): [number, number, number] {
    const c = v * s;
    const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
    const m = v - c;
    let r = 0, g = 0, b = 0;
    if (h < 60) [r, g, b] = [c, x, 0];
    else if (h < 120) [r, g, b] = [x, c, 0];
    else if (h < 180) [r, g, b] = [0, c, x];
    else if (h < 240) [r, g, b] = [0, x, c];
    else if (h < 300) [r, g, b] = [x, 0, c];
    else [r, g, b] = [c, 0, x];
    return [Math.round((r + m) * 255), Math.round((g + m) * 255), Math.round((b + m) * 255)];
  }

  function computeAnimFrame(tSec: number): RgbaPixel[] {
    const t = tSec * animSpeed;
    if (animPreset === "status_ok") return solidFrame(count, [16, 185, 129, 0]);
    if (animPreset === "status_warn") return solidFrame(count, [245, 158, 11, 0]);
    if (animPreset === "status_err") {
      const k = 0.25 + 0.75 * (0.5 + 0.5 * Math.sin(t * 7));
      return solidFrame(count, [Math.round(255 * k), Math.round(20 * k), Math.round(24 * k), 0]);
    }
    if (animPreset === "breathing") {
      const k = 0.08 + 0.92 * (0.5 + 0.5 * Math.sin(t * Math.PI * 1.4));
      return solidFrame(count, [
        Math.round(brush[0] * k),
        Math.round(brush[1] * k),
        Math.round(brush[2] * k),
        Math.round(brush[3] * k),
      ]);
    }
    if (animPreset === "chase") {
      const head = ((t * 8) % count + count) % count;
      return Array.from({ length: count }, (_, i) => {
        const d = Math.min(Math.abs(i - head), count - Math.abs(i - head));
        const k = Math.max(0, 1 - d / 3.2);
        return [Math.round(brush[0] * k), Math.round(brush[1] * k), Math.round(brush[2] * k), Math.round(brush[3] * k)];
      });
    }
    if (animPreset === "scanner") {
      const pos = (0.5 + 0.5 * Math.sin(t * 3.2)) * (count - 1);
      return Array.from({ length: count }, (_, i) => {
        const k = Math.max(0, 1 - Math.abs(i - pos) / 2.4);
        return [Math.round(brush[0] * k), Math.round(brush[1] * k), Math.round(brush[2] * k), Math.round(brush[3] * k)];
      });
    }
    // rainbow
    return Array.from({ length: count }, (_, i) => {
      const hue = ((i / count) * 360 + t * 140) % 360;
      const [r, g, b] = hsvToRgb(hue, 1, 0.9);
      return [r, g, b, 0];
    });
  }

  let playTimer = 0;
  let playStartMs = 0;

  function stopPlayback() {
    if (playTimer) {
      clearInterval(playTimer);
      playTimer = 0;
    }
    playing = false;
  }

  function startPlayback() {
    stopPlayback();
    playing = true;
    playStartMs = performance.now();
    playTimer = window.setInterval(() => {
      const elapsedMs = performance.now() - playStartMs;
      let frame: RgbaPixel[];
      if (mode === "keyframes" && keyframes.length > 0) {
        const total = keyframes.reduce((a, k) => a + Math.max(80, k.durationMs), 0);
        let cursor = elapsedMs % total;
        let idx = 0;
        for (let i = 0; i < keyframes.length; i++) {
          const dur = Math.max(80, keyframes[i]!.durationMs);
          if (cursor < dur) {
            idx = i;
            break;
          }
          cursor -= dur;
        }
        const curr = keyframes[idx]!;
        const next = keyframes[(idx + 1) % keyframes.length]!;
        const frac = curr.transition === "fade" ? cursor / Math.max(80, curr.durationMs) : 0;
        activeKfIdx = idx;
        frame = Array.from({ length: count }, (_, p) => {
          const a = curr.pixels[p] ?? [0, 0, 0, 0];
          const b = next.pixels[p] ?? [0, 0, 0, 0];
          return [
            Math.round(a[0] + (b[0] - a[0]) * frac),
            Math.round(a[1] + (b[1] - a[1]) * frac),
            Math.round(a[2] + (b[2] - a[2]) * frac),
            Math.round(a[3] + (b[3] - a[3]) * frac),
          ];
        });
      } else {
        frame = computeAnimFrame(elapsedMs / 1000);
      }
      pixels = frame;
      if (online) void pushFrame(frame, true);
    }, 95);
  }

  function saveCurrentAsKeyframe() {
    const snap = pixels.map((p) => [...p] as RgbaPixel);
    keyframes = [
      ...keyframes,
      { id: ++kfSeq, name: `Frame ${keyframes.length + 1}`, durationMs: 400, transition: "fade", pixels: snap },
    ];
    activeKfIdx = keyframes.length - 1;
  }

  function loadKeyframe(idx: number) {
    activeKfIdx = idx;
    const kf = keyframes[idx];
    if (kf) pixels = kf.pixels.map((p) => [...p] as RgbaPixel);
  }

  function deleteKeyframe(idx: number) {
    if (keyframes.length <= 1) return;
    keyframes = keyframes.filter((_, i) => i !== idx);
    activeKfIdx = Math.max(0, Math.min(activeKfIdx, keyframes.length - 1));
  }

  onDestroy(stopPlayback);

  const SWATCHES: { label: string; rgbw: RgbaPixel }[] = [
    { label: "Crimson", rgbw: [229, 32, 42, 0] },
    { label: "Emerald", rgbw: [16, 185, 129, 0] },
    { label: "Amber", rgbw: [245, 158, 11, 0] },
    { label: "Cobalt", rgbw: [37, 99, 235, 0] },
    { label: "Violet", rgbw: [168, 85, 247, 0] },
    { label: "Warm White", rgbw: [0, 0, 0, 220] },
    { label: "Off", rgbw: [0, 0, 0, 0] },
  ];
</script>

<svelte:window onpointerup={() => (painting = false)} />

<div class="ring-studio" data-led-ring-editor>
  <div class="ring-head">
    <Icon name="sun" />
    <b>LED Ring Studio</b>
    <span class="chip neu mono">{count} RGBW LEDs</span>
    {#if resource}<span class="faint mono" style="font-size:10px">{resource}</span>{/if}
    <span class="sp"></span>
    <div class="seg">
      <button type="button" class:on={mode === "paint"} onclick={() => (mode = "paint")}>Paint</button>
      <button type="button" class:on={mode === "anim"} onclick={() => (mode = "anim")}>Animations</button>
      <button type="button" class:on={mode === "keyframes"} onclick={() => (mode = "keyframes")}>Keyframes</button>
    </div>
    <button type="button" class="btn sm" disabled={!online || locating} onclick={runLocate}>
      <Icon name="locate" />{locating ? "Flashing…" : "Locate"}
    </button>
  </div>

  <div class="ring-body">
    <!-- Interactive Circular 16-Pixel SVG Ring -->
    <div class="ring-visual">
      <svg viewBox="-12 -12 224 224" class="ring-svg" role="group" aria-label="Interactive LED ring pixels">
        <circle cx="100" cy="100" r="76" class="ring-track" />
        <circle cx="100" cy="100" r="46" class="ring-inner" />
        <text x="100" y="96" text-anchor="middle" class="ring-lbl">{count} px</text>
        <text x="100" y="110" text-anchor="middle" class="ring-sub">{playing ? "PLAYING" : "CLICK / DRAG"}</text>
        {#each pixels as px, i (i)}
          {@const angle = (i / count) * Math.PI * 2 - Math.PI / 2}
          {@const cx = 100 + Math.cos(angle) * 76}
          {@const cy = 100 + Math.sin(angle) * 76}
          {@const lit = px[0] + px[1] + px[2] + px[3] > 6}
          <g
            class="led-node"
            role="button"
            tabindex="0"
            aria-label="LED {i}"
            onpointerdown={(e) => {
              e.preventDefault();
              painting = true;
              paintPixel(i);
            }}
            onpointerenter={() => {
              if (painting) paintPixel(i);
            }}
            onkeydown={(e) => {
              if (e.key === "Enter" || e.key === " ") {
                e.preventDefault();
                paintPixel(i);
              }
            }}
          >
            {#if lit}
              <circle {cx} {cy} r="13.5" fill={rgbwToCss(px)} opacity="0.28" />
            {/if}
            <circle
              {cx}
              {cy}
              r="9.5"
              fill={lit ? rgbwToCss(px) : "var(--glass)"}
              stroke={lit ? "var(--fg)" : "var(--glass-border-strong)"}
              stroke-width="1.4"
            />
            <text x={cx} y={cy + 3} text-anchor="middle" class="led-idx">{i}</text>
          </g>
        {/each}
      </svg>
      <div class="ring-actions">
        <button type="button" class="btn sm pri" disabled={!online || sending} onclick={() => pushFrame(pixels)}>
          <Icon name="check" />{sending ? "Sending…" : "Apply to Ring"}
        </button>
        <button
          type="button"
          class="btn sm quiet"
          disabled={!online || sending}
          onclick={() => {
            stopPlayback();
            fillPreset("off");
            void pushFrame(blankFrame(count));
          }}
        >
          All Off
        </button>
      </div>
    </div>

    <!-- Right Controls Column -->
    <div class="ring-controls">
      {#if mode === "paint"}
        <div class="swatches">
          <input
            type="color"
            class="color-in"
            value={hexFromBrush()}
            oninput={(e) => setBrushHex(e.currentTarget.value)}
            title="Pick RGB color"
          />
          {#each SWATCHES as sw (sw.label)}
            <button
              type="button"
              class="swatch"
              title={sw.label}
              style="background:{rgbwToCss(sw.rgbw)}"
              onclick={() => (brush = [...sw.rgbw] as RgbaPixel)}
            ></button>
          {/each}
        </div>

        <div class="sliders mono">
          {#each ["R", "G", "B", "W"] as ch, idx (ch)}
            <label class="sl-row">
              <span>{ch}</span>
              <input
                type="range"
                min="0"
                max="255"
                value={brush[idx]}
                oninput={(e) => {
                  const next = [...brush] as RgbaPixel;
                  next[idx] = Number(e.currentTarget.value);
                  brush = next;
                }}
              />
              <b>{brush[idx]}</b>
            </label>
          {/each}
        </div>

        <div class="quick-row">
          <button type="button" class="btn sm quiet" onclick={() => fillPreset("all")}>Fill All</button>
          <button type="button" class="btn sm quiet" onclick={() => fillPreset("alt")}>Alternating</button>
          <button type="button" class="btn sm quiet" onclick={() => fillPreset("top")}>Top Half</button>
          <button type="button" class="btn sm quiet" onclick={() => fillPreset("bottom")}>Bottom Half</button>
          <button type="button" class="btn sm quiet" onclick={() => fillPreset("off")}>Clear</button>
        </div>
      {:else if mode === "anim"}
        <div class="anim-grid">
          {#each [
            ["breathing", "Breathing"],
            ["chase", "Orbit Chase"],
            ["scanner", "Larson Scanner"],
            ["rainbow", "Rainbow Cycle"],
            ["status_ok", "State: Healthy"],
            ["status_warn", "State: Warning"],
            ["status_err", "State: Fault Pulse"],
          ] as [id, label] (id)}
            <button
              type="button"
              class="btn sm {animPreset === id ? 'pri' : ''}"
              onclick={() => {
                animPreset = id as typeof animPreset;
                pixels = computeAnimFrame(0.35);
              }}
            >
              {label}
            </button>
          {/each}
        </div>
        <label class="sl-row mono">
          <span>Speed</span>
          <input type="range" min="0.3" max="3" step="0.1" bind:value={animSpeed} />
          <b>{animSpeed.toFixed(1)}×</b>
        </label>
        <div class="quick-row">
          <button
            type="button"
            class="btn sm {playing ? 'danger' : 'pri'}"
            onclick={() => (playing ? stopPlayback() : startPlayback())}
          >
            <Icon name={playing ? "stop" : "play"} />{playing ? "Stop Stream" : "Play Live on Ring"}
          </button>
        </div>
      {:else}
        <div class="kf-list">
          {#each keyframes as kf, idx (kf.id)}
            <div class="kf-row" class:active={activeKfIdx === idx}>
              <button type="button" class="kf-pick" onclick={() => loadKeyframe(idx)}>
                <b>{kf.name}</b>
              </button>
              <input
                type="number"
                class="inp mono"
                style="width:66px;height:22px"
                min="80"
                max="5000"
                step="50"
                bind:value={kf.durationMs}
                title="Duration (ms)"
              />
              <span class="faint mono" style="font-size:10px">ms</span>
              <select class="sel" style="height:22px" bind:value={kf.transition}>
                <option value="fade">Fade</option>
                <option value="cut">Cut</option>
              </select>
              <button
                type="button"
                class="btn sm quiet"
                disabled={keyframes.length <= 1}
                onclick={() => deleteKeyframe(idx)}
              >
                <Icon name="x" />
              </button>
            </div>
          {/each}
        </div>
        <div class="quick-row">
          <button type="button" class="btn sm" onclick={saveCurrentAsKeyframe}>
            <Icon name="plus" />Capture Current Ring
          </button>
          <button
            type="button"
            class="btn sm {playing ? 'danger' : 'pri'}"
            onclick={() => (playing ? stopPlayback() : startPlayback())}
          >
            <Icon name={playing ? "stop" : "play"} />{playing ? "Stop Sequence" : "Play Sequence"}
          </button>
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .ring-studio {
    border: 1px solid var(--glass-border);
    border-radius: 6px;
    background: var(--inset);
    display: flex;
    flex-direction: column;
    min-height: fit-content;
  }
  .ring-head {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
    flex-wrap: wrap;
    border-radius: 6px 6px 0 0;
  }
  .ring-body {
    display: grid;
    grid-template-columns: 232px minmax(0, 1fr);
    gap: 16px;
    padding: 14px 16px;
    align-items: center;
  }
  @media (max-width: 760px) {
    .ring-body {
      grid-template-columns: 1fr;
    }
  }
  .ring-visual {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 4px;
  }
  .ring-svg {
    width: 210px;
    height: 210px;
    overflow: visible;
    user-select: none;
    touch-action: none;
  }
  .ring-track {
    fill: none;
    stroke: var(--hairline);
    stroke-width: 24;
  }
  .ring-inner {
    fill: var(--glass);
    stroke: var(--glass-border);
    stroke-width: 1;
  }
  .ring-lbl {
    fill: var(--fg);
    font-size: 12px;
    font-weight: 700;
    font-family: var(--font-code);
  }
  .ring-sub {
    fill: var(--fg-faint);
    font-size: 8px;
    letter-spacing: 0.06em;
  }
  .led-node {
    cursor: pointer;
  }
  .led-idx {
    fill: var(--fg-faint);
    font-size: 7.5px;
    font-family: var(--font-code);
    pointer-events: none;
  }
  .ring-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .ring-controls {
    display: flex;
    flex-direction: column;
    gap: 9px;
    min-width: 0;
  }
  .swatches {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .color-in {
    width: 28px;
    height: 24px;
    padding: 0;
    border: 1px solid var(--glass-border-strong);
    border-radius: 4px;
    background: transparent;
    cursor: pointer;
  }
  .swatch {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 1px solid var(--glass-border-strong);
    cursor: pointer;
  }
  .sliders {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 11px;
  }
  .sl-row {
    display: grid;
    grid-template-columns: 36px minmax(0, 1fr) 34px;
    align-items: center;
    gap: 8px;
    font-size: 11px;
  }
  .sl-row b {
    text-align: right;
  }
  .quick-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .anim-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
    gap: 6px;
  }
  .kf-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
    max-height: 140px;
    overflow-y: auto;
  }
  .kf-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 6px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11px;
  }
  .kf-row.active {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .kf-pick {
    flex: 1;
    border: 0;
    background: transparent;
    color: var(--fg);
    text-align: left;
    cursor: pointer;
    font: inherit;
  }
</style>
