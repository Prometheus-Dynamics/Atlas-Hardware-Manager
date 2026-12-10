<script lang="ts">
  // Fixed, rock-solid Orion shell terminal: proper scrollable viewport, auto-scroll to latest
  // output, Ctrl+C & history keys, ResizeObserver -> board.terminal.resize, and Pop-out Window.
  import Icon from "../ui/Icon.svelte";
  import { call } from "../api/client";
  import { breadcrumb } from "../stores/app.svelte";

  let {
    id,
    boardName,
    online = true,
    allowPopout = true,
    autoOpen = false,
  }: {
    id: string;
    boardName: string;
    online?: boolean;
    allowPopout?: boolean;
    autoOpen?: boolean;
  } = $props();

  let tid = $state<number | null>(null);
  let termFrom = $state(0);
  let termText = $state("");
  let termEnded = $state("");
  /** Polls that failed in a row: the board is not answering the terminal. */
  let pollFails = $state(0);
  let termWords = $state("");
  let opening = $state(false);
  let typed = $state("");
  let history = $state<string[]>([]);
  let histIdx = $state(-1);

  let outEl = $state<HTMLDivElement | null>(null);
  let inEl = $state<HTMLInputElement | null>(null);

  const ANSI = /\x1b(?:\[[0-9;?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\)|[@-Z\\-_])/g;
  const shownText = $derived(termText.replace(ANSI, "").replace(/\r\n/g, "\n").replace(/\r/g, ""));

  $effect(() => {
    // Auto-scroll to bottom whenever new terminal text arrives.
    const _ = shownText.length;
    if (outEl) outEl.scrollTop = outEl.scrollHeight;
  });

  function measureGrid(): { cols: number; rows: number } {
    const w = outEl?.clientWidth ?? 640;
    const h = outEl?.clientHeight ?? 360;
    return {
      cols: Math.max(40, Math.min(240, Math.floor((w - 24) / 7))),
      rows: Math.max(12, Math.min(80, Math.floor((h - 20) / 17))),
    };
  }

  async function openTerminal() {
    if (!online || opening) return;
    opening = true;
    termWords = "";
    termEnded = "";
    pollFails = 0;
    termText = "";
    termFrom = 0;
    breadcrumb(`open terminal on ${id}`);
    try {
      const { cols, rows } = measureGrid();
      const ans = await call<{ tid: number }>("board.terminal.open", { id, cols, rows });
      tid = ans.tid;
      setTimeout(() => inEl?.focus(), 30);
    } catch (error) {
      termWords = error instanceof Error ? error.message : String(error);
    } finally {
      opening = false;
    }
  }

  async function closeTerminal() {
    const cur = tid;
    tid = null;
    if (cur !== null) {
      await call("board.terminal.close", { tid: cur }).catch(() => {});
    }
  }

  async function popout() {
    breadcrumb(`popout terminal for ${id}`);
    try {
      const res = await call<{ opened: boolean; fallback: boolean; hash: string }>("window.open_terminal", {
        id,
        title: `Atlas Terminal — ${boardName}`,
      });
      if (res.fallback) {
        window.open(`${location.origin}${location.pathname}${res.hash}`, `atlas-term-${id}`, "width=880,height=540");
      }
    } catch {
      const hash = `#/terminal/${encodeURIComponent(id)}`;
      window.open(`${location.origin}${location.pathname}${hash}`, `atlas-term-${id}`, "width=880,height=540");
    }
  }

  async function sendRaw(text: string) {
    if (tid === null || termEnded) return;
    await call("board.terminal.send", { tid, text }).catch(() => {});
  }

  async function onKey(event: KeyboardEvent) {
    if (tid === null || termEnded) return;
    if (event.ctrlKey && event.key.toLowerCase() === "c") {
      event.preventDefault();
      await sendRaw("\x03");
      return;
    }
    if (event.ctrlKey && event.key.toLowerCase() === "l") {
      event.preventDefault();
      termText = "";
      return;
    }
    if (event.key === "ArrowUp") {
      if (history.length > 0) {
        event.preventDefault();
        histIdx = Math.min(history.length - 1, histIdx + 1);
        typed = history[history.length - 1 - histIdx] ?? "";
      }
      return;
    }
    if (event.key === "ArrowDown") {
      if (histIdx >= 0) {
        event.preventDefault();
        histIdx -= 1;
        typed = histIdx >= 0 ? (history[history.length - 1 - histIdx] ?? "") : "";
      }
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      const cmd = typed;
      typed = "";
      histIdx = -1;
      if (cmd.trim()) history = [...history.slice(-49), cmd];
      await sendRaw(`${cmd}\n`);
    }
  }

  // Poll live terminal output while open.
  $effect(() => {
    const cur = tid;
    if (cur === null) return;
    let alive = true;
    const poll = async () => {
      try {
        const res = await call<{ data: string; next: number; ended: string | null }>("board.terminal.read", {
          tid: cur,
          from: termFrom,
        });
        if (!alive || tid !== cur) return;
        pollFails = 0;
        if (res.data) termText = (termText + res.data).slice(-131072);
        termFrom = res.next;
        if (res.ended) termEnded = res.ended;
      } catch {
        // Closed or transiently unreachable.
        if (alive && tid === cur) pollFails += 1;
      }
    };
    void poll();
    const timer = setInterval(poll, 120);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  // Resize terminal when container size changes.
  $effect(() => {
    const el = outEl;
    const cur = tid;
    if (!el || cur === null) return;
    let last = "";
    const obs = new ResizeObserver(() => {
      const { cols, rows } = measureGrid();
      const k = `${cols}x${rows}`;
      if (k !== last) {
        last = k;
        void call("board.terminal.resize", { tid: cur, cols, rows }).catch(() => {});
      }
    });
    obs.observe(el);
    return () => obs.disconnect();
  });

  // Auto-open in popped-out window mode.
  $effect(() => {
    if (autoOpen && online && tid === null && !opening && !termEnded && !termWords) {
      void openTerminal();
    }
  });

  // Clean up when component unmounts.
  $effect(() => {
    return () => {
      if (tid !== null) {
        const cur = tid;
        tid = null;
        void call("board.terminal.close", { tid: cur }).catch(() => {});
      }
    };
  });
</script>

<div class="term-wrap" data-panel-term>
  {#if tid === null}
    <div class="empty-box" data-term="closed">
      <Icon name="terminal" sm={false} />
      <div>{termWords || (online ? `Open a root shell on ${boardName} over Orion.` : "Board is offline; reconnect to open a terminal.")}</div>
      <div style="display:flex;gap:8px">
        <button class="btn pri" data-term-open disabled={!online || opening} onclick={openTerminal}>
          {opening ? "Opening…" : termEnded ? "Reconnect" : "Open terminal"}
        </button>
        {#if allowPopout}
          <button class="btn" data-term-popout disabled={!online} onclick={popout}>
            <Icon name="external" />Pop-out Window
          </button>
        {/if}
      </div>
    </div>
  {:else}
    <div class="term-bar" data-term="open">
      <span class="dot {termEnded || pollFails > 0 || !online ? 'warn' : 'ok pulse'}"></span>
      <span class="mono ell">{boardName} · {termEnded ? "session ended" : !online || pollFails > 0 ? "Not answering" : "connected"}</span>
      <span class="sp"></span>
      <button type="button" class="btn sm quiet" onclick={() => sendRaw("\x03")} disabled={!!termEnded}>Ctrl+C</button>
      <button type="button" class="btn sm quiet" onclick={() => (termText = "")}>Clear</button>
      {#if allowPopout}
        <button type="button" class="btn sm quiet" data-term-popout onclick={popout}>
          <Icon name="external" />Pop-out
        </button>
      {/if}
      {#if termEnded}
        <button type="button" class="btn sm pri" onclick={openTerminal}>Reconnect</button>
      {/if}
      <button type="button" class="btn sm" data-term-close onclick={closeTerminal}>Close</button>
    </div>
    <div class="term" role="region" aria-label="Terminal output" bind:this={outEl} data-term-out onpointerdown={() => inEl?.focus()}>
      <pre class="term-pre">{shownText}</pre>
    </div>
    {#if termEnded}
      <div class="term-ended" data-term-ended>{termEnded}</div>
    {:else}
      <div class="term-input-row">
        <span class="mono prompt">$</span>
        <input
          bind:this={inEl}
          class="term-in mono"
          data-term-in
          aria-label="Type into the terminal"
          bind:value={typed}
          onkeydown={onKey}
          placeholder="Type a command and press Enter (Ctrl+C interrupts, ↑/↓ history)"
        />
      </div>
    {/if}
  {/if}
</div>

<style>
  .term-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .term-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass-strong);
    font-size: 11px;
    flex: none;
  }
  .term-pre {
    margin: 0;
    font: inherit;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .term-ended {
    padding: 6px 10px;
    font-size: 11px;
    color: var(--warn-fg);
    background: var(--warn-bg);
    border-top: 1px solid var(--hairline);
    flex: none;
  }
  .term-input-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px;
    height: 30px;
    background: var(--glass-strong);
    border-top: 1px solid var(--glass-border-strong);
    flex: none;
  }
  .prompt {
    color: var(--accent-text);
    font-weight: 600;
  }
  .term-in {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--fg);
  }
</style>
