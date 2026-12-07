<script lang="ts">
  // Dedicated Tools -> LED Studio workspace:
  // Full-room LED pattern, procedural effect generator, keyframe timeline, 60 FPS live preview
  // (Ring or Linear Strip layout), saved animation library, and live board upload via `board.ring.set`.
  import { onDestroy, untrack } from "svelte";
  import { call } from "../api/client";
  import { inventory } from "../stores/app.svelte";
  import { nameOf } from "../devices/state";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import StudioControl from "../ui/StudioControl.svelte";

  type RgbaPixel = [number, number, number, number];
  type EffectKind = "solid" | "breathe" | "chase" | "rainbow" | "comet" | "strobe" | "scanner" | "alliance";
  type Keyframe = {
    id: number;
    name: string;
    durationMs: number;
    transition: "cut" | "fade";
    pixels: RgbaPixel[];
  };
  type SavedAnim = {
    id: string;
    name: string;
    mode: "effect" | "timeline";
    effect?: EffectKind;
    primary?: RgbaPixel;
    secondary?: RgbaPixel;
    speed?: number;
    tail?: number;
    brightness: number;
    keyframes?: Keyframe[];
    builtIn?: boolean;
  };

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

  let layout = $state<"ring" | "strip">("ring");
  let ledCount = $state(16);
  let studioMode = $state<"effect" | "timeline">("effect");
  let effectKind = $state<EffectKind>("comet");
  let primary = $state<RgbaPixel>([229, 72, 77, 0]);
  let secondary = $state<RgbaPixel>([37, 99, 235, 0]);
  let speed = $state(1.2);
  let tailLen = $state(5);
  let masterBrightness = $state(85);
  let playing = $state(true);
  let liveStream = $state(false);
  let painting = $state(false);
  let sending = $state(false);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  let nextKfId = 1;
  const blankFrame = (n: number): RgbaPixel[] => Array.from({ length: n }, () => [0, 0, 0, 0]);
  const solidFrame = (n: number, c: RgbaPixel): RgbaPixel[] => Array.from({ length: n }, () => [...c] as RgbaPixel);

  let keyframes = $state<Keyframe[]>([
    { id: nextKfId++, name: "Crimson Peak", durationMs: 450, transition: "fade", pixels: solidFrame(16, [229, 72, 77, 0]) },
    { id: nextKfId++, name: "Ember Glow", durationMs: 450, transition: "fade", pixels: solidFrame(16, [85, 20, 24, 0]) },
    { id: nextKfId++, name: "White Flash", durationMs: 250, transition: "fade", pixels: solidFrame(16, [255, 220, 195, 160]) },
  ]);
  let activeKfIdx = $state(0);
  let saveName = $state("Custom Pattern");

  const BUILTIN_ANIMS: SavedAnim[] = [
    { id: "bi-comet", name: "Prometheus Comet", mode: "effect", effect: "comet", primary: [229, 72, 77, 0], secondary: [30, 8, 10, 0], speed: 1.4, tail: 6, brightness: 90, builtIn: true },
    { id: "bi-rainbow", name: "Spectrum Wheel", mode: "effect", effect: "rainbow", primary: [229, 72, 77, 0], secondary: [0, 0, 0, 0], speed: 0.9, tail: 5, brightness: 85, builtIn: true },
    { id: "bi-breathe-ok", name: "Target Lock Breathe", mode: "effect", effect: "breathe", primary: [16, 185, 129, 0], secondary: [0, 0, 0, 0], speed: 1.0, tail: 4, brightness: 80, builtIn: true },
    { id: "bi-scanner", name: "Cylon Scanner", mode: "effect", effect: "scanner", primary: [245, 158, 11, 0], secondary: [0, 0, 0, 0], speed: 1.6, tail: 5, brightness: 85, builtIn: true },
    { id: "bi-alliance", name: "Alliance Split", mode: "effect", effect: "alliance", primary: [220, 38, 38, 0], secondary: [37, 99, 235, 0], speed: 0.7, tail: 4, brightness: 85, builtIn: true },
    { id: "bi-strobe", name: "Pit Alert Strobe", mode: "effect", effect: "strobe", primary: [255, 180, 0, 80], secondary: [0, 0, 0, 0], speed: 2.5, tail: 3, brightness: 75, builtIn: true },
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
      // Ignore storage quota errors.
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

  function evalEffectFrame(tSec: number, n: number): RgbaPixel[] {
    const out: RgbaPixel[] = [];
    const ph = tSec * speed;
    for (let i = 0; i < n; i++) {
      if (effectKind === "solid") {
        out.push([...primary]);
      } else if (effectKind === "breathe") {
        const k = 0.15 + 0.85 * (0.5 + 0.5 * Math.sin(ph * Math.PI * 2));
        out.push([Math.round(primary[0] * k), Math.round(primary[1] * k), Math.round(primary[2] * k), Math.round(primary[3] * k)]);
      } else if (effectKind === "rainbow") {
        const [r, g, b] = hsvToRgb(((i / n) * 360 + ph * 180) % 360, 1, 0.95);
        out.push([r, g, b, 0]);
      } else if (effectKind === "chase") {
        const idx = Math.floor(ph * n) % n;
        const hit = (i - idx + n) % Math.max(2, Math.round(n / 4)) === 0;
        out.push(hit ? [...primary] : [...secondary]);
      } else if (effectKind === "comet") {
        const head = (ph * n) % n;
        const dist = (head - i + n) % n;
        const k = dist <= tailLen ? Math.pow(1 - dist / Math.max(1, tailLen), 1.8) : 0;
        out.push([
          Math.round(secondary[0] + (primary[0] - secondary[0]) * k),
          Math.round(secondary[1] + (primary[1] - secondary[1]) * k),
          Math.round(secondary[2] + (primary[2] - secondary[2]) * k),
          Math.round(secondary[3] + (primary[3] - secondary[3]) * k),
        ]);
      } else if (effectKind === "scanner") {
        const pos = (0.5 + 0.5 * Math.sin(ph * Math.PI)) * (n - 1);
        const d = Math.abs(i - pos);
        const k = Math.max(0, 1 - d / Math.max(1, tailLen * 0.65));
        out.push([Math.round(primary[0] * k), Math.round(primary[1] * k), Math.round(primary[2] * k), Math.round(primary[3] * k)]);
      } else if (effectKind === "strobe") {
        const on = Math.sin(ph * Math.PI * 6) > 0;
        out.push(on ? [...primary] : [0, 0, 0, 0]);
      } else {
        const rot = Math.floor(ph * 4) % n;
        const half = ((i + rot) % n) < n / 2;
        out.push(half ? [...primary] : [...secondary]);
      }
    }
    return out;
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
  const totalDurationMs = $derived(keyframes.reduce((s, k) => s + k.durationMs, 0));

  let previewPixels = $state<RgbaPixel[]>(solidFrame(16, [229, 72, 77, 0]));
  let playheadMs = $state(0);

  function scalePixels(px: RgbaPixel[]): RgbaPixel[] {
    const k = Math.max(0, Math.min(1, masterBrightness / 100));
    return px.map(([r, g, b, w]) => [Math.round(r * k), Math.round(g * k), Math.round(b * k), Math.round(w * k)]);
  }

  function rgbwToCss(p: RgbaPixel): string {
    const r = Math.min(255, Math.round(p[0] + p[3] * 0.85));
    const g = Math.min(255, Math.round(p[1] + p[3] * 0.82));
    const b = Math.min(255, Math.round(p[2] + p[3] * 0.72));
    return `rgb(${r}, ${g}, ${b})`;
  }

  function toHex(p: RgbaPixel): string {
    return `#${[p[0], p[1], p[2]].map((v) => Math.max(0, Math.min(255, v)).toString(16).padStart(2, "0")).join("")}`;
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

  async function pushToBoard(px: RgbaPixel[], quiet = false) {
    if (!activeBoard) {
      if (!quiet) notice = { tone: "err", text: "Select an online board first to upload LED frames." };
      return;
    }
    if (quiet && streamInFlight) return;
    if (quiet) streamInFlight = true;
    else sending = true;
    try {
      await call("board.ring.set", { id: activeBoard.id, pixels: scalePixels(px) });
      if (!quiet) notice = { tone: "ok", text: `Applied LED frame to ${nameOf(activeBoard)} (${masterBrightness}% brightness).` };
    } catch (e) {
      if (!quiet) notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      if (quiet) streamInFlight = false;
      else sending = false;
    }
  }

  $effect(() => {
    const running = playing;
    const mode = studioMode;
    cancelAnimationFrame(rafId);
    startedAt = performance.now();
    if (!running && mode === "timeline") {
      previewPixels = untrack(() => activeKf.pixels);
      return;
    }
    const tick = (now: number) => {
      const elapsedSec = (now - startedAt) / 1000;
      let frame: RgbaPixel[];
      if (mode === "effect") {
        frame = evalEffectFrame(running ? elapsedSec : 0, ledCount);
      } else {
        const total = Math.max(100, totalDurationMs);
        const ms = ((now - startedAt) % total + total) % total;
        playheadMs = Math.round(ms);
        let acc = 0;
        let idx = 0;
        for (let i = 0; i < keyframes.length; i++) {
          if (ms < acc + keyframes[i]!.durationMs) {
            idx = i;
            break;
          }
          acc += keyframes[i]!.durationMs;
        }
        const cur = keyframes[idx]!;
        const nxt = keyframes[(idx + 1) % keyframes.length]!;
        const u = Math.max(0, Math.min(1, (ms - acc) / Math.max(1, cur.durationMs)));
        frame =
          cur.transition === "fade"
            ? cur.pixels.map((p, i) => {
                const q = nxt.pixels[i] ?? [0, 0, 0, 0];
                return [
                  Math.round(p[0] + (q[0] - p[0]) * u),
                  Math.round(p[1] + (q[1] - p[1]) * u),
                  Math.round(p[2] + (q[2] - p[2]) * u),
                  Math.round(p[3] + (q[3] - p[3]) * u),
                ];
              })
            : cur.pixels;
      }
      previewPixels = frame;
      if (liveStream && activeBoard && now - lastStreamPushAt >= 66) {
        lastStreamPushAt = now;
        void pushToBoard(frame, true);
      }
      if (running || mode === "effect") {
        rafId = requestAnimationFrame(tick);
      }
    };
    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  });

  onDestroy(() => cancelAnimationFrame(rafId));

  function bakeEffectToTimeline() {
    const steps = 6;
    const baked: Keyframe[] = [];
    for (let i = 0; i < steps; i++) {
      baked.push({
        id: nextKfId++,
        name: `${effectKind} #${i + 1}`,
        durationMs: 220,
        transition: "fade",
        pixels: evalEffectFrame(i / (steps * Math.max(0.2, speed)), ledCount),
      });
    }
    keyframes = baked;
    activeKfIdx = 0;
    studioMode = "timeline";
    notice = { tone: "ok", text: `Baked ${steps} keyframes from "${effectKind}" into the timeline.` };
  }

  function paintPixel(idx: number) {
    if (studioMode !== "timeline") studioMode = "timeline";
    playing = false;
    keyframes = keyframes.map((k, ki) =>
      ki !== activeKfIdx ? k : { ...k, pixels: k.pixels.map((p, pi) => (pi === idx ? ([...primary] as RgbaPixel) : p)) },
    );
    previewPixels = keyframes[activeKfIdx]!.pixels;
  }

  function saveCurrentAnimation() {
    const trimmed = saveName.trim() || `Pattern ${userLibrary.length + 1}`;
    const item: SavedAnim = {
      id: `user-${Date.now()}`,
      name: trimmed,
      mode: studioMode,
      effect: effectKind,
      primary: [...primary],
      secondary: [...secondary],
      speed,
      tail: tailLen,
      brightness: masterBrightness,
      keyframes: studioMode === "timeline" ? keyframes.map((k) => ({ ...k, pixels: k.pixels.map((p) => [...p] as RgbaPixel) })) : undefined,
    };
    userLibrary = [item, ...userLibrary];
    persistLibrary();
    notice = { tone: "ok", text: `Saved "${trimmed}" to LED Studio library.` };
  }

  function loadAnimation(item: SavedAnim) {
    studioMode = item.mode;
    if (item.effect) effectKind = item.effect;
    if (item.primary) primary = [...item.primary];
    if (item.secondary) secondary = [...item.secondary];
    if (typeof item.speed === "number") speed = item.speed;
    if (typeof item.tail === "number") tailLen = item.tail;
    masterBrightness = item.brightness;
    if (item.keyframes && item.keyframes.length > 0) {
      keyframes = item.keyframes.map((k) => ({ ...k, id: nextKfId++, pixels: resizeFrame(k.pixels, ledCount) }));
      activeKfIdx = 0;
    }
    playing = true;
    notice = { tone: "info", text: `Loaded "${item.name}".` };
  }

  function deleteAnimation(id: string) {
    userLibrary = userLibrary.filter((a) => a.id !== id);
    persistLibrary();
  }

  const shownPixels = $derived(scalePixels(previewPixels));
  const ringCoords = $derived(
    Array.from({ length: ledCount }, (_, i) => {
      const a = (i / ledCount) * Math.PI * 2 - Math.PI / 2;
      const r = 96;
      return { i, x: 130 + Math.cos(a) * r, y: 130 + Math.sin(a) * r };
    }),
  );

  const EFFECTS: { id: EffectKind; label: string }[] = [
    { id: "solid", label: "Solid" },
    { id: "breathe", label: "Breathe" },
    { id: "chase", label: "Chase" },
    { id: "rainbow", label: "Rainbow" },
    { id: "comet", label: "Comet" },
    { id: "scanner", label: "Scanner" },
    { id: "strobe", label: "Strobe" },
    { id: "alliance", label: "Alliance Split" },
  ];
</script>

<main class="main led-page" data-page="led-studio">
  <div class="led-bar">
    <div class="led-title">
      <Icon name="bolt" />
      <b>LED Studio</b>
      <span class="chip neu mono">{ledCount} RGBW</span>
    </div>

    <div class="seg" role="tablist" aria-label="LED Studio mode">
      <button type="button" class:on={studioMode === "effect"} onclick={() => (studioMode = "effect")}>Effects</button>
      <button type="button" class:on={studioMode === "timeline"} onclick={() => (studioMode = "timeline")}>Timeline ({keyframes.length})</button>
    </div>

    <div class="seg" role="tablist" aria-label="LED layout preview">
      <button type="button" class:on={layout === "ring"} onclick={() => (layout = "ring")}>Ring</button>
      <button type="button" class:on={layout === "strip"} onclick={() => (layout = "strip")}>Strip</button>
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

    <label class="stream-chk">
      <input type="checkbox" bind:checked={liveStream} disabled={!activeBoard} />
      <span>Live Stream</span>
    </label>
    <button type="button" class="btn sm {playing ? 'quiet' : 'pri'}" onclick={() => (playing = !playing)}>
      <Icon name={playing ? "stop" : "play"} />{playing ? "Pause" : "Play"}
    </button>
    <button type="button" class="btn sm pri" disabled={!activeBoard || sending} onclick={() => void pushToBoard(previewPixels)}>
      <Icon name="bolt" />{sending ? "Sending…" : "Apply to Board"}
    </button>
  </div>

  {#if notice}
    <div style="padding:0 12px"><Notice tone={notice.tone} text={notice.text} ondismiss={() => (notice = null)} /></div>
  {/if}

  <div class="led-grid">
    <!-- Left Column: Effect Generator & Colors -->
    <aside class="panel led-side">
      <div class="ph"><h2>Pattern &amp; Colors</h2></div>
      <div class="side-body">
        <div class="field-lbl">Effect Generator</div>
        <div class="fx-grid">
          {#each EFFECTS as fx (fx.id)}
            <button
              type="button"
              class="btn sm {studioMode === 'effect' && effectKind === fx.id ? 'pri' : 'quiet'}"
              onclick={() => {
                studioMode = "effect";
                effectKind = fx.id;
                playing = true;
              }}
            >
              {fx.label}
            </button>
          {/each}
        </div>

        <div class="color-pair">
          <label class="col-pick">
            <span>Primary</span>
            <input type="color" value={toHex(primary)} oninput={(e) => (primary = parseHex((e.currentTarget as HTMLInputElement).value, primary[3]))} />
          </label>
          <label class="col-pick">
            <span>Secondary</span>
            <input type="color" value={toHex(secondary)} oninput={(e) => (secondary = parseHex((e.currentTarget as HTMLInputElement).value, secondary[3]))} />
          </label>
        </div>

        <StudioControl label="Brightness" bind:value={masterBrightness} min={0} max={100} step={5} unit="%" />
        <StudioControl label="Speed" bind:value={speed} min={0.1} max={4} step={0.1} unit="×" />
        <StudioControl label="Tail Length" bind:value={tailLen} min={1} max={16} step={1} unit=" LEDs" />
        <StudioControl label="LED Count" bind:value={ledCount} min={8} max={64} step={1} />
        <StudioControl label="White (W)" bind:value={primary[3]} min={0} max={255} step={5} />

        <div class="btn-row">
          <button type="button" class="btn sm" onclick={bakeEffectToTimeline}>Bake to Timeline</button>
          <button type="button" class="btn sm quiet" onclick={() => void pushToBoard(blankFrame(ledCount))}>All Off</button>
        </div>
      </div>
    </aside>

    <!-- Center Stage: Large 60 FPS Preview + Keyframe Timeline -->
    <section class="panel led-center">
      <div class="ph">
        <h2>Live 60 FPS Preview</h2>
        <span class="chip neu mono">{layout === "ring" ? "Circular Ring" : "Linear Strip"}</span>
        <span class="grow"></span>
        <span class="faint mono" style="font-size:11px">{studioMode === "timeline" ? `Playhead ${playheadMs} / ${totalDurationMs} ms` : `Effect: ${effectKind}`}</span>
      </div>

      <div
        class="preview-stage"
        role="application"
        aria-label="Interactive LED preview canvas"
        onpointerup={() => (painting = false)}
        onpointerleave={() => (painting = false)}
      >
        {#if layout === "ring"}
          <svg class="studio-ring" viewBox="0 0 260 260">
            <circle cx="130" cy="130" r="114" fill="none" stroke="var(--hairline)" stroke-width="1.2" />
            <circle cx="130" cy="130" r="78" fill="none" stroke="var(--hairline)" stroke-width="1" stroke-dasharray="3 4" />
            {#each ringCoords as pt (pt.i)}
              {@const px = shownPixels[pt.i] ?? [0, 0, 0, 0]}
              {@const lit = px[0] + px[1] + px[2] + px[3] > 18}
              <g
                class="led-dot"
                role="button"
                tabindex="-1"
                aria-label="Paint LED {pt.i}"
                onpointerdown={() => {
                  painting = true;
                  paintPixel(pt.i);
                }}
                onpointerenter={() => {
                  if (painting) paintPixel(pt.i);
                }}
              >
                {#if lit}
                  <circle cx={pt.x} cy={pt.y} r="13" fill={rgbwToCss(px)} opacity="0.28" />
                {/if}
                <circle
                  cx={pt.x}
                  cy={pt.y}
                  r={ledCount > 32 ? 5.5 : 8.5}
                  fill={lit ? rgbwToCss(px) : "var(--inset)"}
                  stroke="var(--border)"
                  stroke-width="1.2"
                />
              </g>
            {/each}
            <text x="130" y="126" text-anchor="middle" fill="var(--fg)" font-size="13" font-weight="700">{masterBrightness}%</text>
            <text x="130" y="142" text-anchor="middle" fill="var(--fg-faint)" font-size="9.5">{activeBoard ? nameOf(activeBoard) : "Preview"}</text>
          </svg>
        {:else}
          <div class="strip-wrap">
            {#each shownPixels as px, i (i)}
              {@const lit = px[0] + px[1] + px[2] + px[3] > 18}
              <button
                type="button"
                class="strip-led"
                aria-label="Paint LED {i}"
                style="background:{lit ? rgbwToCss(px) : 'var(--inset)'}; box-shadow:{lit ? `0 0 12px ${rgbwToCss(px)}` : 'none'}"
                onpointerdown={() => {
                  painting = true;
                  paintPixel(i);
                }}
                onpointerenter={() => {
                  if (painting) paintPixel(i);
                }}
              ></button>
            {/each}
          </div>
        {/if}
      </div>

      <!-- Keyframe Timeline Dock -->
      <div class="tl-box">
        <div class="tl-hdr">
          <b>Keyframe Timeline</b>
          <span class="chip neu mono">{keyframes.length} keys · {totalDurationMs} ms</span>
          <span class="grow"></span>
          <button
            type="button"
            class="btn sm"
            onclick={() => {
              keyframes = [...keyframes, { id: nextKfId++, name: `Key ${keyframes.length + 1}`, durationMs: 350, transition: "fade", pixels: resizeFrame(activeKf.pixels, ledCount) }];
              activeKfIdx = keyframes.length - 1;
              studioMode = "timeline";
            }}
          >
            <Icon name="plus" />Add Keyframe
          </button>
          {#if keyframes.length > 1}
            <button
              type="button"
              class="btn sm quiet"
              onclick={() => {
                keyframes = keyframes.filter((_, i) => i !== activeKfIdx);
                activeKfIdx = Math.max(0, activeKfIdx - 1);
              }}
            >
              Delete
            </button>
          {/if}
        </div>
        <div class="tl-cards">
          {#each keyframes as kf, i (kf.id)}
            <button
              type="button"
              class="kf-pill"
              class:on={studioMode === "timeline" && i === activeKfIdx}
              onclick={() => {
                studioMode = "timeline";
                activeKfIdx = i;
                playing = false;
                previewPixels = kf.pixels;
              }}
            >
              <span class="kf-swatch" style="background:{rgbwToCss(kf.pixels[0] ?? [0, 0, 0, 0])}"></span>
              <span class="ell">{kf.name}</span>
              <span class="faint mono">{kf.durationMs}ms</span>
            </button>
          {/each}
        </div>
      </div>
    </section>

    <!-- Right Column: Saved Animation Library -->
    <aside class="panel led-side">
      <div class="ph"><h2>Animation Library</h2></div>
      <div class="side-body">
        <div class="save-row">
          <input class="inp" placeholder="Animation name…" bind:value={saveName} />
          <button type="button" class="btn sm pri" onclick={saveCurrentAnimation}>Save</button>
        </div>
        <div class="lib-list">
          {#each allLibrary as item (item.id)}
            <div class="lib-item">
              <div class="lib-meta">
                <b class="ell">{item.name}</b>
                <span class="faint mono" style="font-size:10px">{item.mode === "effect" ? item.effect : `${item.keyframes?.length ?? 0} keys`} · {item.brightness}%</span>
              </div>
              <button type="button" class="btn sm quiet" onclick={() => loadAnimation(item)}>Load</button>
              {#if !item.builtIn}
                <button type="button" class="btn sm quiet" aria-label="Delete {item.name}" onclick={() => deleteAnimation(item.id)}>×</button>
              {/if}
            </div>
          {/each}
        </div>
      </div>
    </aside>
  </div>
</main>

<style>
  .led-page { display: flex; flex-direction: column; gap: 10px; height: 100%; overflow: hidden; }
  .led-bar { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; padding: 8px 12px; border-bottom: 1px solid var(--border); }
  .led-title { display: inline-flex; align-items: center; gap: 6px; font-size: 13px; }
  .stream-chk { display: inline-flex; align-items: center; gap: 5px; font-size: 11.5px; color: var(--fg-muted); cursor: pointer; }
  .led-grid { flex: 1; min-height: 0; display: grid; grid-template-columns: 270px minmax(0, 1fr) 260px; gap: 10px; padding: 0 12px 12px; }
  .led-side { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  .side-body { flex: 1; min-height: 0; overflow-y: auto; padding: 10px; display: flex; flex-direction: column; gap: 10px; }
  .field-lbl { font-size: 10.5px; font-weight: 600; color: var(--fg-faint); text-transform: uppercase; letter-spacing: 0.04em; }
  .fx-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 5px; }
  .color-pair { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .col-pick { display: flex; align-items: center; justify-content: space-between; font-size: 11px; color: var(--fg-muted); padding: 4px 8px; border: 1px solid var(--border); border-radius: var(--r); }
  .col-pick input { width: 28px; height: 22px; border: 0; background: transparent; cursor: pointer; }
  .btn-row { display: flex; gap: 6px; flex-wrap: wrap; }
  .led-center { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  .preview-stage { flex: 1; min-height: 0; display: grid; place-items: center; padding: 12px; background: var(--inset); }
  .studio-ring { width: min(320px, 100%); height: min(320px, 100%); }
  .led-dot { cursor: pointer; }
  .strip-wrap { display: flex; flex-wrap: wrap; gap: 8px; justify-content: center; max-width: 560px; padding: 16px; border: 1px solid var(--border); border-radius: var(--r); background: var(--panel); }
  .strip-led { width: 22px; height: 22px; border-radius: 50%; border: 1px solid var(--border); cursor: pointer; }
  .tl-box { border-top: 1px solid var(--border); padding: 10px; display: flex; flex-direction: column; gap: 8px; }
  .tl-hdr { display: flex; align-items: center; gap: 8px; }
  .tl-cards { display: flex; gap: 6px; overflow-x: auto; padding-bottom: 2px; }
  .kf-pill { display: inline-flex; align-items: center; gap: 6px; padding: 6px 9px; border-radius: var(--r); border: 1px solid var(--border); background: var(--inset); color: var(--fg); font-size: 11px; cursor: pointer; white-space: nowrap; }
  .kf-pill.on { border-color: var(--acc); background: var(--panel); }
  .kf-swatch { width: 10px; height: 10px; border-radius: 50%; border: 1px solid var(--border); }
  .save-row { display: flex; gap: 6px; }
  .save-row .inp { flex: 1; min-width: 0; }
  .lib-list { display: flex; flex-direction: column; gap: 6px; }
  .lib-item { display: flex; align-items: center; gap: 6px; padding: 7px 8px; border-radius: var(--r); border: 1px solid var(--border); background: var(--inset); }
  .lib-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; font-size: 11.5px; }
  @media (max-width: 1100px) {
    .led-grid { grid-template-columns: 1fr; overflow-y: auto; }
  }
</style>
