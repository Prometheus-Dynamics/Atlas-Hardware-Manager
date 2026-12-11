<script lang="ts">
  // Interactive 16-Pixel RGBW LED Ring Studio & Keyframe Timeline Animator:
  // - Shows the add-on that holds the LED ring (its claim) & provides an explicit Override toggle
  // - Click or drag directly on the unclipped circular SVG LED ring to paint pixels
  // - Brush, Fill, Gradient, Chase, Rainbow, Pulse, and Clear pattern tools + R/G/B/W StudioControls
  // - Genuine horizontal Keyframe Timeline Track with proportional duration blocks, draggable duration handles,
  //   smooth `fade` / `cut` transition interpolation, scrub playhead, and live playback over `board.ring.set` (`pixels/1`)
  import { onDestroy } from "svelte";
  import { call } from "../api/client";
  import AddonIcon, { type Iconed } from "./AddonIcon.svelte";
  import { go } from "../stores/route.svelte";
  import Icon from "../ui/Icon.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import HelpTip from "../ui/HelpTip.svelte";

  type RgbaPixel = [number, number, number, number]; // [R, G, B, W]
  type Keyframe = {
    id: number;
    name: string;
    durationMs: number;
    transition: "cut" | "fade";
    pixels: RgbaPixel[];
  };

  let {
    boardId = "",
    resource = "",
    pixelCount = null,
    livePixels = null,
    liveBrightness = null,
    liveLayer = null,
    livePattern = null,
    liveLocating = false,
    stateSource = "not_reported",
    online = true,
    ringHolder = null,
    compact = false,
    onNotice,
  }: {
    boardId?: string;
    resource?: string;
    /** The ring's LED count as the board reports it; null when it reports none. */
    pixelCount?: number | null;
    livePixels?: RgbaPixel[] | null;
    liveBrightness?: number | null;
    liveLayer?: string | null;
    livePattern?: string | null;
    liveLocating?: boolean;
    stateSource?: "lemnos" | "synced" | "not_reported";
    online?: boolean;
    /** The add-on that holds the board's LED ring (its `led-ring` claim), or none: Atlas then drives it freely. */
    /** The running add-on that drives the ring (its `led-ring` claim), as the board lists it: named with its icon. */
    ringHolder?: (Iconed & { title?: string }) | null;
    compact?: boolean;
    onNotice?: (tone: "ok" | "err" | "info", text: string) => void;
  } = $props();

  /** Frame size for editing (16 until the board says); shown only when the board reports a count. */
  const count = $derived(pixelCount === null ? 16 : Math.max(4, Math.min(64, pixelCount)));
  let overrideOwner = $state(false);
  const holderName = $derived(ringHolder ? ringHolder.title || ringHolder.name : "");
  const canWriteRing = $derived(online && (!ringHolder || overrideOwner));

  const blankFrame = (n: number): RgbaPixel[] => Array.from({ length: n }, () => [0, 0, 0, 0]);
  const solidFrame = (n: number, c: RgbaPixel): RgbaPixel[] =>
    Array.from({ length: n }, () => [...c] as RgbaPixel);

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

  function makeRainbow(n: number, shift = 0): RgbaPixel[] {
    return Array.from({ length: n }, (_, i) => {
      const [r, g, b] = hsvToRgb(((i / n) * 360 + shift) % 360, 1, 0.92);
      return [r, g, b, 0];
    });
  }

  function makeGradient(n: number, a: RgbaPixel, b: RgbaPixel): RgbaPixel[] {
    return Array.from({ length: n }, (_, i) => {
      const t = n <= 1 ? 0 : Math.abs((i / (n / 2)) - 1);
      return [
        Math.round(a[0] + (b[0] - a[0]) * t),
        Math.round(a[1] + (b[1] - a[1]) * t),
        Math.round(a[2] + (b[2] - a[2]) * t),
        Math.round(a[3] + (b[3] - a[3]) * t),
      ];
    });
  }

  function makeChase(n: number, head: number, color: RgbaPixel): RgbaPixel[] {
    return Array.from({ length: n }, (_, i) => {
      const d = Math.min(Math.abs(i - head), n - Math.abs(i - head));
      const k = Math.max(0, 1 - d / 3.2);
      return [
        Math.round(color[0] * k),
        Math.round(color[1] * k),
        Math.round(color[2] * k),
        Math.round(color[3] * k),
      ];
    });
  }

  let kfSeq = 4;
  let keyframes = $state<Keyframe[]>([
    { id: 1, name: "Crimson Glow", durationMs: 500, transition: "fade", pixels: blankFrame(16) },
    { id: 2, name: "Chase Peak", durationMs: 450, transition: "fade", pixels: blankFrame(16) },
    { id: 3, name: "Warm White", durationMs: 500, transition: "fade", pixels: blankFrame(16) },
  ]);
  let activeKfIdx = $state(0);
  let brush = $state<RgbaPixel>([229, 72, 77, 0]);
  let brushSecondary = $state<RgbaPixel>([56, 189, 248, 0]);
  let masterBrightness = $state(100);
  let syncedBadge = $state<"lemnos" | "synced" | "local">("local");
  // The brightness the board reports (0..255) is the starting point, not a guess.
  $effect(() => {
    if (liveBrightness !== null) masterBrightness = Math.round((liveBrightness / 255) * 100);
  });
  let readingRing = $state(false);
  let painting = $state(false);
  let sending = $state(false);
  let locating = $state(false);
  let playing = $state(false);
  let loopPlayback = $state(true);
  let playheadMs = $state(0);
  let livePreviewPixels = $state<RgbaPixel[] | null>(null);
  let lastSyncedJson = "";

  // Sync ring editor from live Lemnos / backend readback whenever hardware state updates.
  $effect(() => {
    if (livePixels && livePixels.length > 0 && !painting && !playing) {
      const sig = JSON.stringify(livePixels);
      if (sig !== lastSyncedJson) {
        lastSyncedJson = sig;
        const normalized = Array.from({ length: count }, (_, i) => (livePixels[i] ? ([...livePixels[i]!] as RgbaPixel) : ([0, 0, 0, 0] as RgbaPixel)));
        keyframes = keyframes.map((k, idx) => (idx === activeKfIdx ? { ...k, pixels: normalized } : k));
      }
      syncedBadge = stateSource === "lemnos" ? "lemnos" : "synced";
    } else if (stateSource === "not_reported" && syncedBadge !== "synced") {
      syncedBadge = "local";
    }
    // Painting or a lost link: what is shown is no longer what the board last reported or was sent.
    if (painting || !online) syncedBadge = "local";
  });

  function scaleByBrightness(frame: RgbaPixel[]): RgbaPixel[] {
    const k = Math.max(0, Math.min(100, masterBrightness)) / 100;
    if (k >= 0.999) return frame;
    return frame.map(([r, g, b, w]) => [
      Math.round(r * k),
      Math.round(g * k),
      Math.round(b * k),
      Math.round(w * k),
    ]);
  }

  async function readFromBoard() {
    if (!boardId || !online || readingRing) return;
    readingRing = true;
    try {
      const res = await call<{ pixels?: RgbaPixel[] | null; state_source?: string } | null>("board.ring.get", { id: boardId });
      if (res?.pixels && res.pixels.length > 0) {
        const normalized = Array.from({ length: count }, (_, i) => (res.pixels![i] ? ([...res.pixels![i]!] as RgbaPixel) : ([0, 0, 0, 0] as RgbaPixel)));
        setActivePixels(normalized);
        syncedBadge = res.state_source === "lemnos" ? "lemnos" : "synced";
        onNotice?.("ok", `Synced ${normalized.length} LEDs from board.`);
      } else {
        onNotice?.("info", "The board reported no pixels.");
      }
    } catch (e) {
      onNotice?.("err", `Read ring: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      readingRing = false;
    }
  }

  const activeKf = $derived(keyframes[activeKfIdx] ?? keyframes[0]!);
  const displayedPixels = $derived(livePreviewPixels ?? activeKf.pixels);
  // The ring is drawn as it is lit: at the brightness the frame is sent with.
  const shownPixels = $derived(scaleByBrightness(displayedPixels));
  const totalDurationMs = $derived(
    Math.max(100, keyframes.reduce((acc, k) => acc + k.durationMs, 0)),
  );

  // Sync pixel length if board reports different LED count
  $effect(() => {
    const n = count;
    if (keyframes.some((k) => k.pixels.length !== n)) {
      keyframes = keyframes.map((k) => ({
        ...k,
        pixels: Array.from({ length: n }, (_, i) => k.pixels[i] ?? [0, 0, 0, 0]),
      }));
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

  function setActivePixels(nextPixels: RgbaPixel[]) {
    livePreviewPixels = null;
    keyframes = keyframes.map((k, idx) =>
      idx === activeKfIdx ? { ...k, pixels: nextPixels } : k,
    );
  }

  function paintPixel(idx: number) {
    const base = activeKf.pixels;
    setActivePixels(base.map((p, i) => (i === idx ? ([...brush] as RgbaPixel) : p)));
  }

  function applyTool(tool: "fill" | "gradient" | "chase" | "rainbow" | "pulse" | "alt" | "clear") {
    if (tool === "clear") setActivePixels(blankFrame(count));
    else if (tool === "fill") setActivePixels(solidFrame(count, brush));
    else if (tool === "gradient") setActivePixels(makeGradient(count, brush, brushSecondary));
    else if (tool === "chase") setActivePixels(makeChase(count, (activeKfIdx * 4) % count, brush));
    else if (tool === "rainbow") setActivePixels(makeRainbow(count, activeKfIdx * 45));
    else if (tool === "pulse") {
      setActivePixels(
        solidFrame(count, [
          Math.round(brush[0] * 0.4),
          Math.round(brush[1] * 0.4),
          Math.round(brush[2] * 0.4),
          Math.round(brush[3] * 0.4),
        ]),
      );
    } else if (tool === "alt") {
      setActivePixels(
        Array.from({ length: count }, (_, i) => (i % 2 === 0 ? ([...brush] as RgbaPixel) : [0, 0, 0, 0])),
      );
    }
  }

  function loadSequencePreset(preset: "crimson" | "rainbow" | "chase" | "target" | "breathe" | "alliance_red" | "alliance_blue") {
    stopPlayback();
    livePreviewPixels = null;
    activeKfIdx = 0;
    if (preset === "crimson" || preset === "breathe") {
      keyframes = [
        { id: ++kfSeq, name: "Breathe Low", durationMs: 650, transition: "fade", pixels: solidFrame(count, [48, 8, 12, 0]) },
        { id: ++kfSeq, name: "Breathe Peak", durationMs: 650, transition: "fade", pixels: solidFrame(count, [240, 42, 48, 18]) },
      ];
    } else if (preset === "alliance_red") {
      keyframes = [
        { id: ++kfSeq, name: "Red Alliance", durationMs: 600, transition: "fade", pixels: solidFrame(count, [235, 24, 28, 0]) },
        { id: ++kfSeq, name: "Red Pulse", durationMs: 600, transition: "fade", pixels: solidFrame(count, [120, 10, 14, 0]) },
      ];
    } else if (preset === "alliance_blue") {
      keyframes = [
        { id: ++kfSeq, name: "Blue Alliance", durationMs: 600, transition: "fade", pixels: solidFrame(count, [24, 104, 245, 0]) },
        { id: ++kfSeq, name: "Blue Pulse", durationMs: 600, transition: "fade", pixels: solidFrame(count, [12, 48, 130, 0]) },
      ];
    } else if (preset === "rainbow") {
      keyframes = [
        { id: ++kfSeq, name: "Phase 0°", durationMs: 400, transition: "fade", pixels: makeRainbow(count, 0) },
        { id: ++kfSeq, name: "Phase 120°", durationMs: 400, transition: "fade", pixels: makeRainbow(count, 120) },
        { id: ++kfSeq, name: "Phase 240°", durationMs: 400, transition: "fade", pixels: makeRainbow(count, 240) },
      ];
    } else if (preset === "chase") {
      const q = Math.max(1, Math.floor(count / 4));
      keyframes = [0, 1, 2, 3].map((step) => ({
        id: ++kfSeq,
        name: `Arc ${step + 1}`,
        durationMs: 220,
        transition: "fade",
        pixels: makeChase(count, (step * q) % count, [56, 189, 248, 0]),
      }));
    } else {
      keyframes = [
        { id: ++kfSeq, name: "Lock Flash", durationMs: 220, transition: "cut", pixels: solidFrame(count, [16, 210, 129, 30]) },
        { id: ++kfSeq, name: "Hold", durationMs: 400, transition: "fade", pixels: solidFrame(count, [10, 90, 56, 0]) },
      ];
    }
  }

  function addKeyframe() {
    const next: Keyframe = {
      id: ++kfSeq,
      name: `Key ${keyframes.length + 1}`,
      durationMs: 450,
      transition: "fade",
      pixels: activeKf.pixels.map((p) => [...p] as RgbaPixel),
    };
    keyframes = [...keyframes, next];
    activeKfIdx = keyframes.length - 1;
  }

  function deleteKeyframe(idx: number) {
    if (keyframes.length <= 1) return;
    keyframes = keyframes.filter((_, i) => i !== idx);
    activeKfIdx = Math.min(activeKfIdx, keyframes.length - 1);
  }

  function sampleTimelineAt(ms: number): { frame: RgbaPixel[]; kfIndex: number } {
    const total = totalDurationMs;
    const t = ((ms % total) + total) % total;
    let cursor = 0;
    for (let i = 0; i < keyframes.length; i++) {
      const cur = keyframes[i]!;
      const dur = Math.max(50, cur.durationMs);
      if (t < cursor + dur || i === keyframes.length - 1) {
        const next = keyframes[(i + 1) % keyframes.length]!;
        const local = Math.max(0, Math.min(1, (t - cursor) / dur));
        if (cur.transition === "cut") {
          return { frame: cur.pixels, kfIndex: i };
        }
        const blended: RgbaPixel[] = cur.pixels.map((p, pIdx) => {
          const q = next.pixels[pIdx] ?? [0, 0, 0, 0];
          return [
            Math.round(p[0] + (q[0] - p[0]) * local),
            Math.round(p[1] + (q[1] - p[1]) * local),
            Math.round(p[2] + (q[2] - p[2]) * local),
            Math.round(p[3] + (q[3] - p[3]) * local),
          ];
        });
        return { frame: blended, kfIndex: i };
      }
      cursor += dur;
    }
    return { frame: activeKf.pixels, kfIndex: 0 };
  }

  // Draggable duration edge resize on timeline blocks
  function startResizeDuration(event: PointerEvent, idx: number) {
    event.preventDefault();
    event.stopPropagation();
    const startX = event.clientX;
    const startMs = keyframes[idx]?.durationMs ?? 450;
    const onMove = (e: PointerEvent) => {
      const deltaMs = Math.round(((e.clientX - startX) * 5) / 50) * 50;
      const nextMs = Math.max(100, Math.min(3000, startMs + deltaMs));
      keyframes = keyframes.map((k, i) => (i === idx ? { ...k, durationMs: nextMs } : k));
    };
    const cleanup = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", cleanup);
      window.removeEventListener("pointercancel", cleanup);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", cleanup);
    window.addEventListener("pointercancel", cleanup);
  }

  let inflight = false;
  // A frame asked for while another is on its way is sent after it: the newest one only, so the last
  // brightness or frame the user chose is the one the ring ends on.
  let pending: { frame: RgbaPixel[]; quiet: boolean } | null = null;
  async function pushFrame(frame: RgbaPixel[], quiet = false) {
    if (!boardId || !canWriteRing) return;
    if (inflight) {
      pending = { frame, quiet: quiet && (pending?.quiet ?? true) };
      return;
    }
    const scaled = scaleByBrightness(frame);
    inflight = true;
    if (!quiet) sending = true;
    try {
      await call("board.ring.set", {
        id: boardId,
        resource: resource || undefined,
        hold_s: quiet ? 60 : 0,
        pixels: scaled,
      });
      syncedBadge = "synced";
      lastSyncedJson = JSON.stringify(scaled);
      if (!quiet) onNotice?.("ok", `Pushed ${scaled.length} RGBW pixels (${masterBrightness}% brightness) to LED ring.`);
    } catch (e) {
      if (!quiet) onNotice?.("err", `LED ring: ${e instanceof Error ? e.message : String(e)}`);
      else stopPlayback();
    } finally {
      inflight = false;
      if (!quiet) sending = false;
    }
    const next = pending;
    pending = null;
    if (next) void pushFrame(next.frame, next.quiet);
  }

  // The brightness is sent when it is set: the frame on show goes out again at the new level. While a
  // sequence plays, its next frame takes the new level.
  function sendBrightness() {
    if (playing || !canWriteRing) return;
    void pushFrame(displayedPixels, false);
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

  let playTimer = 0;
  let lastTick = 0;

  function stopPlayback() {
    if (playTimer) {
      clearInterval(playTimer);
      playTimer = 0;
    }
    playing = false;
    livePreviewPixels = null;
  }

  function startPlayback() {
    stopPlayback();
    playing = true;
    lastTick = performance.now();
    playTimer = window.setInterval(() => {
      const now = performance.now();
      const dt = now - lastTick;
      lastTick = now;
      const nextMs = playheadMs + dt;
      if (!loopPlayback && nextMs >= totalDurationMs) {
        playheadMs = 0;
        stopPlayback();
        return;
      }
      playheadMs = nextMs % totalDurationMs;
      const { frame } = sampleTimelineAt(playheadMs);
      livePreviewPixels = frame;
      if (canWriteRing) void pushFrame(frame, true);
    }, 65);
  }

  onDestroy(() => stopPlayback());

  const SWATCHES: [string, RgbaPixel][] = [
    ["Crimson", [229, 72, 77, 0]],
    ["Emerald", [16, 185, 129, 0]],
    ["Sky", [56, 189, 248, 0]],
    ["Amber", [245, 158, 11, 0]],
    ["Violet", [168, 85, 247, 0]],
    ["Warm W", [255, 220, 185, 140]],
    ["Pure W", [0, 0, 0, 255]],
    ["Off", [0, 0, 0, 0]],
  ];

  // Ring pixel coordinates on a 240×240 viewBox (generous padding so glows NEVER clip!)
  const ringCoords = $derived(
    Array.from({ length: count }, (_, i) => {
      const a = (i / count) * Math.PI * 2 - Math.PI / 2;
      const r = 82;
      return { i, x: 120 + Math.cos(a) * r, y: 120 + Math.sin(a) * r };
    }),
  );

  function blockGradient(kf: Keyframe): string {
    const stops = [0, 0.25, 0.5, 0.75, 1].map((t) => {
      const idx = Math.min(kf.pixels.length - 1, Math.floor(t * kf.pixels.length));
      return rgbwToCss(kf.pixels[idx] ?? [0, 0, 0, 0]);
    });
    return `linear-gradient(90deg, ${stops.join(", ")})`;
  }
</script>

<section class="led-studio" class:compact data-panel="led-ring">
  <div class="ph led-ph">
    <h2>{compact ? "LED Ring" : "LED Ring Keyframe Studio"}</h2>
    <span class="chip neu mono">{pixelCount === null ? "—" : count} RGBW LEDs</span>
    <span class="chip {syncedBadge === 'local' ? 'neu' : 'ok'}" data-ring-sync={syncedBadge}>
      {syncedBadge === "lemnos" ? "Live Lemnos sync" : syncedBadge === "synced" ? "Last sent from Atlas" : "Local studio"}
    </span>
    {#if liveLayer}
      <span class="chip info mono" title="Active Lemnos indicator layer">layer: {liveLayer}{livePattern ? ` · ${livePattern}` : ""}</span>
    {/if}
    {#if liveBrightness !== null}
      <span class="chip neu mono" title="Hardware LED brightness (0..255)">HW {Math.round((liveBrightness / 255) * 100)}%</span>
    {/if}
    {#if liveLocating}
      <span class="chip acc"><span class="dot acc pulse"></span>Locating</span>
    {/if}
    {#if ringHolder}
      <span class="chip {overrideOwner ? 'warn' : 'info'}" data-ring-holder={holderName}>
        {#if !overrideOwner}<AddonIcon {boardId} addon={ringHolder} />{/if}{overrideOwner ? "Override active" : `Managed by ${holderName}`}
      </span>
      <label class="ovr-chk" title={`Temporarily override ${holderName}'s ring control from Atlas`}>
        <input type="checkbox" bind:checked={overrideOwner} />
        <span>Override Ring</span>
      </label>
    {/if}
    <span class="grow"></span>
    <button type="button" class="btn sm quiet" disabled={!online || readingRing} onclick={readFromBoard} title="Sync ring state from board">
      <Icon name="retry" />{readingRing ? "Syncing…" : "Sync"}
    </button>
    <button type="button" class="btn sm quiet" disabled={!online || locating} onclick={runLocate}>
      <Icon name="locate" />{locating ? "Flashing…" : "Locate"}
    </button>
    {#if compact}
      <button type="button" class="btn sm pri" onclick={() => go("leds", boardId)} data-open-led-studio>
        <Icon name="external" />Open in LED Studio
      </button>
    {:else}
      <button
        type="button"
        class="btn sm {playing ? 'danger' : 'pri'}"
        onclick={() => (playing ? stopPlayback() : startPlayback())}
      >
        <Icon name={playing ? "stop" : "play"} />{playing ? "Stop Timeline" : "Play Timeline"}
      </button>
      <button
        type="button"
        class="btn sm"
        disabled={!canWriteRing || sending}
        title={!canWriteRing && ringHolder ? "Enable Override Ring first" : "Push current ring pixels to hardware"}
        onclick={() => pushFrame(displayedPixels, false)}
      >
        <Icon name="bolt" />{sending ? "Pushing…" : "Push to Ring"}
      </button>
    {/if}
  </div>

  <!-- Top Stage: Interactive Ring + Studio Brush & Tools -->
  <div class="led-top">
    <!-- Circular Interactive SVG LED Ring (unclipped 240x240 stage) -->
    <div
      class="ring-stage"
      role="application"
      aria-label="Interactive LED ring canvas"
      onpointerup={() => (painting = false)}
      onpointerleave={() => (painting = false)}
    >
      <svg class="ring-svg" viewBox="0 0 240 240">
        <defs>
          <filter id="led-glow" x="-40%" y="-40%" width="180%" height="180%">
            <feGaussianBlur stdDeviation="3.5" result="blur" />
            <feMerge>
              <feMergeNode in="blur" />
              <feMergeNode in="SourceGraphic" />
            </feMerge>
          </filter>
        </defs>
        <circle cx="120" cy="120" r="99" fill="none" stroke="var(--hairline)" stroke-width="1.2" />
        <circle cx="120" cy="120" r="65" fill="none" stroke="var(--hairline)" stroke-width="1" stroke-dasharray="3 4" />
        {#each ringCoords as pt (pt.i)}
          {@const px = shownPixels[pt.i] ?? [0, 0, 0, 0]}
          {@const lit = px[0] + px[1] + px[2] + px[3] > 18}
          <g
            class="led-pt"
            data-led={pt.i}
            data-rgbw={px.join(",")}
            role="button"
            tabindex="-1"
            aria-label="Paint LED {pt.i}"
            onpointerdown={(e) => {
              e.preventDefault();
              stopPlayback();
              painting = true;
              paintPixel(pt.i);
            }}
            onpointerenter={() => {
              if (painting) paintPixel(pt.i);
            }}
          >
            <circle
              cx={pt.x}
              cy={pt.y}
              r={lit ? 11 : 9.5}
              fill={lit ? rgbwToCss(px) : "#161b22"}
              stroke={lit ? "#ffffff66" : "#38414e"}
              stroke-width="1.4"
              filter={lit ? "url(#led-glow)" : undefined}
            />
            <text x={pt.x} y={pt.y + 3} text-anchor="middle" class="led-idx">{pt.i}</text>
          </g>
        {/each}
        <text x="120" y="114" text-anchor="middle" class="ring-center-title">{activeKf.name}</text>
        <text x="120" y="131" text-anchor="middle" class="ring-center-sub mono">
          {playing ? `${Math.round(playheadMs)} / ${totalDurationMs} ms` : `${activeKf.durationMs} ms · ${activeKf.transition}`}
        </text>
      </svg>
    </div>

    <!-- Brush, Pattern Tools, Color Swatches & RGBW Sliders -->
    <div class="led-controls">
      <div class="tool-row">
        <span class="sec-lbl">{compact ? "Quick Controls" : "Pattern Tools"} {#if !compact}<HelpTip text="Apply patterns directly to the selected keyframe, or click & drag individual LEDs on the ring." />{/if}</span>
        <div class="tool-btns">
          <button type="button" class="btn sm quiet" onclick={() => applyTool("fill")}>Fill All</button>
          {#if !compact}
            <button type="button" class="btn sm quiet" onclick={() => applyTool("gradient")}>Gradient</button>
            <button type="button" class="btn sm quiet" onclick={() => applyTool("chase")}>Chase</button>
          {/if}
          <button type="button" class="btn sm quiet" onclick={() => applyTool("rainbow")}>Rainbow</button>
          {#if !compact}
            <button type="button" class="btn sm quiet" onclick={() => applyTool("pulse")}>Dim Pulse</button>
            <button type="button" class="btn sm quiet" onclick={() => applyTool("alt")}>Alternate</button>
          {/if}
          <button type="button" class="btn sm quiet" onclick={() => applyTool("clear")}>Clear</button>
        </div>
      </div>

      {#if !compact}
      <div class="tool-row">
        <span class="sec-lbl">Brush Color &amp; Swatches</span>
        <div class="swatch-strip">
          <input
            type="color"
            class="color-inp"
            aria-label="Primary brush color"
            value={hexFromBrush()}
            oninput={(e) => setBrushHex((e.currentTarget as HTMLInputElement).value)}
          />
          {#each SWATCHES as [label, col] (label)}
            <button
              type="button"
              class="swatch-chip"
              title={label}
              onclick={() => (brush = [...col] as RgbaPixel)}
            >
              <span class="sw-dot" style="background:{rgbwToCss(col)}"></span>
              <span>{label}</span>
            </button>
          {/each}
        </div>
      </div>

      <div class="tool-row">
        <span class="sec-lbl">Animation Presets</span>
        <div class="tool-btns">
          <button type="button" class="btn sm quiet" onclick={() => loadSequencePreset("breathe")}>Breathe</button>
          <button type="button" class="btn sm quiet" onclick={() => loadSequencePreset("chase")}>Chase</button>
          <button type="button" class="btn sm quiet" onclick={() => loadSequencePreset("rainbow")}>Rainbow</button>
          <button type="button" class="btn sm quiet" onclick={() => loadSequencePreset("target")}>Target Lock</button>
          <button type="button" class="btn sm quiet" onclick={() => loadSequencePreset("alliance_red")}>Alliance Red</button>
          <button type="button" class="btn sm quiet" onclick={() => loadSequencePreset("alliance_blue")}>Alliance Blue</button>
        </div>
      </div>
      {/if}

      <div class="rgbw-grid">
        <StudioControl label="Brightness" bind:value={masterBrightness} min={0} max={100} step={5} unit="%" onchange={sendBrightness} />
        {#if !compact}
          <StudioControl label="Red" bind:value={brush[0]} min={0} max={255} step={1} />
          <StudioControl label="Green" bind:value={brush[1]} min={0} max={255} step={1} />
          <StudioControl label="Blue" bind:value={brush[2]} min={0} max={255} step={1} />
          <StudioControl label="White (W)" bind:value={brush[3]} min={0} max={255} step={1} />
        {/if}
      </div>

      {#if !compact}
      <div class="kf-inspector">
        <label class="kf-field">
          <span>Keyframe Name</span>
          <input
            class="inp"
            value={activeKf.name}
            oninput={(e) => {
              const name = (e.currentTarget as HTMLInputElement).value;
              keyframes = keyframes.map((k, i) => (i === activeKfIdx ? { ...k, name } : k));
            }}
          />
        </label>
        <label class="kf-field">
          <span>Duration (ms)</span>
          <input
            class="inp mono"
            type="number"
            min="100"
            max="3000"
            step="50"
            value={activeKf.durationMs}
            onchange={(e) => {
              const durationMs = Math.max(100, Math.min(3000, Number((e.currentTarget as HTMLInputElement).value) || 450));
              keyframes = keyframes.map((k, i) => (i === activeKfIdx ? { ...k, durationMs } : k));
            }}
          />
        </label>
        <label class="kf-field">
          <span>Transition</span>
          <select
            class="sel"
            value={activeKf.transition}
            onchange={(e) => {
              const transition = (e.currentTarget as HTMLSelectElement).value as "cut" | "fade";
              keyframes = keyframes.map((k, i) => (i === activeKfIdx ? { ...k, transition } : k));
            }}
          >
            <option value="fade">Smooth Fade</option>
            <option value="cut">Hard Cut</option>
          </select>
        </label>
      </div>
      {/if}
    </div>
  </div>

  {#if !compact}
  <!-- Bottom Horizontal Keyframe Timeline Track -->
  <div class="timeline-dock" data-led-timeline>
    <div class="tl-bar">
      <b>Keyframe Timeline</b>
      <span class="chip neu mono">{keyframes.length} keys · {totalDurationMs} ms</span>
      <label class="ovr-chk">
        <input type="checkbox" bind:checked={loopPlayback} />
        <span>Loop</span>
      </label>
      <span class="sp"></span>
      <span class="faint" style="font-size:10.5px">Presets:</span>
      <button type="button" class="btn sm quiet" onclick={() => loadSequencePreset("crimson")}>Pulse</button>
      <button type="button" class="btn sm quiet" onclick={() => loadSequencePreset("chase")}>Chase</button>
      <button type="button" class="btn sm quiet" onclick={() => loadSequencePreset("rainbow")}>Rainbow</button>
      <button type="button" class="btn sm quiet" onclick={() => loadSequencePreset("target")}>Target Lock</button>
      <button type="button" class="btn sm pri" onclick={addKeyframe}><Icon name="plus" />Keyframe</button>
    </div>

    <div class="tl-track-wrap">
      <div class="tl-track">
        {#each keyframes as kf, idx (kf.id)}
          {@const flexWeight = Math.max(0.15, kf.durationMs / totalDurationMs)}
          <div
            class="tl-block"
            class:on={idx === activeKfIdx}
            style="flex:{flexWeight} 1 0"
            role="button"
            tabindex="0"
            onclick={() => {
              stopPlayback();
              activeKfIdx = idx;
            }}
            onkeydown={(e) => {
              if (e.key === "Enter" || e.key === " ") {
                e.preventDefault();
                stopPlayback();
                activeKfIdx = idx;
              }
            }}
          >
            <div class="tl-strip" style="background:{blockGradient(kf)}"></div>
            <div class="tl-meta">
              <b class="ell">{kf.name}</b>
              <span class="mono faint">{kf.durationMs}ms · {kf.transition}</span>
            </div>
            {#if keyframes.length > 1}
              <button
                type="button"
                class="tl-del"
                title="Delete keyframe"
                onclick={(e) => {
                  e.stopPropagation();
                  deleteKeyframe(idx);
                }}
              >×</button>
            {/if}
            <span
              class="tl-handle"
              role="separator"
              aria-orientation="vertical"
              title="Drag to resize keyframe duration"
              onpointerdown={(e) => startResizeDuration(e, idx)}
            ></span>
          </div>
        {/each}

        {#if playing}
          <div class="tl-playhead" style="left:{((playheadMs / totalDurationMs) * 100).toFixed(2)}%"></div>
        {/if}
      </div>

      <!-- Scrub bar -->
      <input
        class="tl-scrub"
        type="range"
        min="0"
        max={totalDurationMs}
        step="10"
        value={playheadMs}
        aria-label="Scrub timeline playhead"
        oninput={(e) => {
          stopPlayback();
          playheadMs = Number((e.currentTarget as HTMLInputElement).value);
          const { frame, kfIndex } = sampleTimelineAt(playheadMs);
          activeKfIdx = kfIndex;
          livePreviewPixels = frame;
        }}
      />
    </div>
  </div>
  {/if}
</section>

<style>
  .led-studio {
    flex: none;
    border: 1px solid var(--hairline);
    border-radius: var(--r);
    background: var(--glass);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .led-ph {
    height: auto;
    min-height: 36px;
    padding: 6px 12px;
    flex-wrap: wrap;
    gap: 6px;
  }
  .ovr-chk {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    color: var(--fg-muted);
    cursor: pointer;
  }
  .led-top {
    display: grid;
    grid-template-columns: 248px minmax(0, 1fr);
    gap: 8px;
    padding: 12px 14px;
    align-items: start;
  }
  @media (max-width: 820px) {
    .led-top {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .ring-stage {
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--inset);
    border: 1px solid var(--hairline);
    border-radius: var(--r);
    padding: 8px;
    user-select: none;
    touch-action: none;
  }
  .ring-svg {
    width: 224px;
    height: 224px;
    display: block;
    overflow: visible;
  }
  .led-pt {
    cursor: crosshair;
  }
  .led-idx {
    font-size: 7.5px;
    font-weight: 700;
    fill: #ffffffcc;
    pointer-events: none;
    user-select: none;
  }
  .ring-center-title {
    font-size: 11px;
    font-weight: 600;
    fill: var(--fg);
  }
  .ring-center-sub {
    font-size: 9.5px;
    fill: var(--fg-faint);
  }
  .led-controls {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .tool-row {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .sec-lbl {
    font-size: 10.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-faint);
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .tool-btns {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .swatch-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }
  .color-inp {
    width: 28px;
    height: 24px;
    padding: 0;
    border: 1px solid var(--glass-border-strong);
    border-radius: var(--r);
    background: transparent;
    cursor: pointer;
  }
  .swatch-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 7px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg-muted);
    font-size: 10.5px;
    cursor: pointer;
  }
  .swatch-chip:hover {
    border-color: var(--accent);
    color: var(--fg);
  }
  .sw-dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    border: 1px solid #ffffff33;
  }
  .rgbw-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px 12px;
  }
  .kf-inspector {
    display: grid;
    grid-template-columns: minmax(0, 1.3fr) minmax(0, 0.8fr) minmax(0, 0.9fr);
    gap: 8px;
    padding-top: 4px;
    border-top: 1px solid var(--hairline);
  }
  .kf-field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 10.5px;
    color: var(--fg-faint);
  }
  .timeline-dock {
    border-top: 1px solid var(--hairline);
    background: var(--inset);
    padding: 10px 14px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .tl-bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 12px;
  }
  .tl-track-wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .tl-track {
    position: relative;
    display: flex;
    gap: 4px;
    min-height: 54px;
    padding: 4px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--bg);
    overflow-x: auto;
  }
  .tl-block {
    position: relative;
    min-width: 96px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    padding: 5px 10px 6px 8px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 4px;
    cursor: pointer;
    overflow: hidden;
  }
  .tl-block.on {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .tl-strip {
    height: 6px;
    border-radius: 3px;
    border: 1px solid #ffffff22;
  }
  .tl-meta {
    display: flex;
    flex-direction: column;
    font-size: 10.5px;
    min-width: 0;
  }
  .tl-del {
    position: absolute;
    top: 3px;
    right: 6px;
    width: 16px;
    height: 16px;
    border: none;
    background: transparent;
    color: var(--fg-faint);
    cursor: pointer;
    font-size: 13px;
    line-height: 1;
    padding: 0;
  }
  .tl-del:hover {
    color: var(--err-fg);
  }
  .tl-handle {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    width: 6px;
    cursor: ew-resize;
    background: transparent;
  }
  .tl-handle:hover {
    background: var(--accent);
  }
  .tl-playhead {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    background: var(--accent);
    box-shadow: 0 0 8px var(--accent);
    pointer-events: none;
    z-index: 4;
  }
  .tl-scrub {
    width: 100%;
    height: 4px;
    accent-color: var(--accent);
    cursor: pointer;
  }
  .sp { flex: 1; }
</style>
