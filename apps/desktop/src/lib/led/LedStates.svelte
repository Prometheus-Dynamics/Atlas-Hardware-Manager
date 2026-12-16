<script lang="ts">
  // The board's LED states (HeliOS docs/led-states.md): what its ring shows and why, and the look of each state, as
  // the board keeps it. The board's own LED manager draws them; this sends it a look, or asks it to show a state.
  import { call } from "../api/client";
  import { logUiError } from "../stores/app.svelte";
  import Notice from "../ui/Notice.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import { MIN_PERIOD, MOVES, SHAPES, lookText, parseLook, type Look, type Shape } from "./ledLook";

  type State = { name: string; look: string; shipped: string; default: boolean };
  type Ask = { state: string; source: string; class: string; priority?: number };
  type QueueItem = { animation: string; source?: string; class?: string; priority?: number; duration_ms?: number };
  type Status = Ask & {
    covered?: string | null;
    waiting?: Ask[];
    queue?: QueueItem[];
    brightness_pct?: number;
    leds: number;
    ceiling?: number | null;
  };

  let { boardId, online, onlook }: { boardId: string; online: boolean; onlook: (look: Look | null) => void } = $props();

  let states = $state.raw<State[] | null>(null);
  let status = $state.raw<Status | null>(null);
  let chosen = $state("idle");
  /** The look being set, until it is saved. */
  let draft = $state<Look | null>(null);
  let level = $state(100);
  let busy = $state("");
  let problem = $state("");

  const kept = $derived(states?.find((s) => s.name === chosen) ?? null);
  const text = $derived(draft ? lookText(draft) : "");
  const changed = $derived(kept !== null && draft !== null && text !== lookText(parseLook(kept.look) ?? draft));
  const asked = $derived(status?.class === "api");

  const words = (e: unknown) => (e instanceof Error ? e.message : String(e));
  const label = (name: string) => name.charAt(0).toUpperCase() + name.slice(1);

  $effect(() => onlook(draft));

  function pick(name: string) {
    chosen = name;
    const look = states?.find((s) => s.name === name)?.look;
    draft = look ? parseLook(look) : null;
  }

  async function readStates(id: string) {
    try {
      const read = await call<State[]>("board.led.states", { id });
      if (id !== boardId) return;
      states = read;
      pick(read.some((s) => s.name === chosen) ? chosen : (read[0]?.name ?? ""));
      problem = "";
    } catch (e) {
      if (id !== boardId) return;
      problem = words(e);
      logUiError("board.led.states", e);
    }
  }

  async function readStatus(id: string) {
    try {
      const read = await call<Status>("board.led.status", { id });
      if (id === boardId) status = read;
    } catch {
      // The states' own read says what is wrong.
      if (id === boardId) status = null;
    }
  }

  $effect(() => {
    const id = boardId;
    states = null;
    status = null;
    draft = null;
    problem = "";
    if (!id || !online) return;
    void readStates(id);
    void readStatus(id);
    const timer = window.setInterval(() => {
      if (!document.hidden) void readStatus(id);
    }, 1000);
    return () => window.clearInterval(timer);
  });

  async function act(what: string, name: string, args: Record<string, unknown>) {
    const id = boardId;
    busy = what;
    problem = "";
    try {
      await call(name, { id, ...args });
      if (what === "save" || what === "restore") await readStates(id);
      await readStatus(id);
    } catch (e) {
      problem = words(e);
      logUiError(name, e);
    } finally {
      busy = "";
    }
  }

  const set = (patch: Partial<Look>) => {
    if (draft) draft = { ...draft, ...patch };
  };
</script>

<aside class="panel led-states" data-panel="led-states">
  <div class="ph"><h2>Board States</h2></div>
  <div class="ls-body">
    {#if problem}
      <span data-led-problem><Notice tone="err" text={problem} ondismiss={() => (problem = "")} /></span>
    {/if}
    <dl class="kv" data-led-status>
      <dt>Showing</dt>
      <dd data-led-showing={status?.state ?? ""}>{status ? label(status.state) : "—"}{typeof status?.priority === "number" ? ` (prio ${status.priority})` : ""}</dd>
      <dt>Asked by</dt>
      <dd>{status ? status.source : "—"}</dd>
      {#if typeof status?.brightness_pct === "number"}<dt>Brightness</dt><dd class="mono">{status.brightness_pct}%</dd>{/if}
      {#if status?.covered}<dt>Covered</dt><dd class="ls-words" data-led-covered>{status.covered}</dd>{/if}
      {#if status?.waiting?.length}<dt>Waiting</dt><dd class="ls-words">{status.waiting.map((w) => `${label(w.state)} (${w.source})`).join(", ")}</dd>{/if}
      {#if status?.queue?.length}<dt>Queued</dt><dd class="ls-words">{status.queue.map((q) => q.animation).join(" → ")}</dd>{/if}
    </dl>

    <div class="ls-list" role="listbox" aria-label="LED states">
      {#each states ?? [] as s (s.name)}
        {@const look = parseLook(s.look)}
        <button
          type="button"
          role="option"
          aria-selected={s.name === chosen}
          class="ls-row"
          class:on={s.name === chosen}
          data-led-state={s.name}
          onclick={() => pick(s.name)}
        >
          <span class="ls-sw" style="background:{look && look.shape !== 'off' ? look.colour : 'transparent'}"></span>
          <b>{label(s.name)}</b>
          <span class="faint ls-shape">{look ? label(look.shape) : s.look}</span>
          {#if !s.default}<span class="chip info">Changed</span>{/if}
          {#if status?.state === s.name}<span class="chip ok">Showing</span>{/if}
        </button>
      {/each}
    </div>

    {#if kept && draft}
      <label class="ls-field">
        <span>Shape</span>
        <select
          class="sel"
          aria-label="Shape"
          value={draft.shape}
          onchange={(e) => set({ shape: (e.currentTarget as HTMLSelectElement).value as Shape })}
        >
          {#each SHAPES as shape (shape)}<option value={shape}>{label(shape)}</option>{/each}
        </select>
      </label>
      {#if draft.shape !== "off"}
        <div class="ls-colours">
          <label>
            <span>Colour</span>
            <input type="color" aria-label="Colour" value={draft.colour} oninput={(e) => set({ colour: (e.currentTarget as HTMLInputElement).value })} />
          </label>
          {#if draft.shape === "halves"}
            <label>
              <span>Second</span>
              <input type="color" aria-label="Second colour" value={draft.second} oninput={(e) => set({ second: (e.currentTarget as HTMLInputElement).value })} />
            </label>
          {/if}
        </div>
        <StudioControl label="Brightness" value={draft.brightness} min={0} max={255} step={1} onchange={(v) => set({ brightness: Math.round(v) })} />
        {#if MOVES.has(draft.shape)}
          <StudioControl
            label="Period"
            value={draft.period / 1000}
            min={MIN_PERIOD / 1000}
            max={10}
            step={0.1}
            decimals={1}
            unit="s"
            onchange={(v) => set({ period: Math.round(v * 1000) })}
          />
        {/if}
        {#if draft.shape === "comet"}
          <StudioControl label="Tail" value={draft.tail} min={1} max={Math.max(16, status?.leds ?? 0)} step={1} unit="LEDs" onchange={(v) => set({ tail: Math.round(v) })} />
        {/if}
      {/if}
      <div class="ls-acts">
        <button type="button" class="btn sm pri" data-led-save disabled={!online || !changed || busy !== ""} onclick={() => act("save", "board.led.state.set", { name: chosen, look: text })}>Save</button>
        <button
          type="button"
          class="btn sm"
          data-led-restore
          disabled={!online || busy !== "" || (kept.default && !changed)}
          onclick={() => (kept.default ? pick(chosen) : act("restore", "board.led.state.restore", { name: chosen }))}>Restore</button
        >
        {#if asked}
          <button type="button" class="btn sm" data-led-release disabled={!online || busy !== ""} onclick={() => act("release", "board.led.release", {})}>Stop Showing</button>
        {:else}
          <button type="button" class="btn sm" data-led-show disabled={!online || busy !== ""} onclick={() => act("show", "board.led.request", { state: chosen, level })}>Show</button>
        {/if}
      </div>
      {#if chosen === "illuminate"}
        <StudioControl label="Level" value={level} min={0} max={100} step={1} unit="%" onchange={(v) => (level = Math.round(v))} />
      {/if}
    {/if}
  </div>
</aside>

<style>
  .led-states {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }
  .ls-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 9px 10px;
    overflow-y: auto;
    min-height: 0;
    flex: 1;
  }
  .ls-words {
    white-space: normal;
  }
  .ls-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .ls-row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    padding: 3px 7px;
    border: 1px solid var(--border);
    border-radius: var(--r);
    background: var(--inset);
    color: var(--fg);
    font-size: 11.5px;
    text-align: left;
    cursor: pointer;
  }
  .ls-row.on {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .ls-sw {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    border: 1px solid var(--glass-border-strong);
    flex: none;
  }
  .ls-shape {
    flex: 1;
    min-width: 0;
  }
  .ls-field,
  .ls-colours label {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11.5px;
    color: var(--fg-muted);
  }
  .ls-field .sel {
    flex: 1;
  }
  .ls-colours {
    display: flex;
    gap: 12px;
  }
  .ls-colours input {
    width: 44px;
    height: 24px;
    padding: 2px;
    border: 1px solid var(--border);
    border-radius: var(--r);
    background: var(--inset);
    cursor: pointer;
  }
  .ls-acts {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .ls-acts > :last-child {
    margin-left: auto;
  }
</style>
