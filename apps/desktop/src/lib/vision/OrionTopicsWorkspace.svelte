<script lang="ts">
  // Mission Control Orion & NT4 System panel:
  // - Left: Searchable Orion subsystem tree + Pinned Watchlist + 1-click copy path/value
  // - Right: Structured Action Invocation Form with call history + NT4 Bridge config (synced with prefs.defaultTeam)
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import ElasticDashboard from "../dashboard/ElasticDashboard.svelte";
  import { call } from "../api/client";
  import { setPref } from "../stores/prefs.svelte";
  import {
    getBoardNt4,
    joinRules,
    parseTeamFromServer,
    resetBoardNt4,
    setBoardNt4,
    teamToServer,
    nt4Patch,
    nt4Peer,
    type Nt4Config,
  } from "../board/nt4";
  import type { BoardAction, BoardDevice } from "../board/types";

  let {
    boardId = "",
    boardName,
    ip = null,
    endpoint = "",
    mdns = null,
    online = true,
    hardware = [],
    actions = [],
  }: {
    boardId?: string;
    boardName: string;
    ip?: string | null;
    endpoint?: string;
    mdns?: string | null;
    online?: boolean;
    hardware?: BoardDevice[];
    actions?: BoardAction[];
  } = $props();

  let viewMode = $state<"subsystems" | "elastic">("subsystems");
  let filter = $state("");
  let copied = $state("");
  let pinnedPaths = $state<string[]>([]);
  let collapsedSubs = $state<Record<string, boolean>>({});

  // The NT4 form shows the board's configuration only once the board has given it (`nt4State`); until then it is blank.
  let nt4Team = $state<number | null>(null);
  let nt4Server = $state("");
  let nt4Off = $state(false);
  let nt4Name = $state("");
  let nt4PeriodMs = $state<number | null>(null);
  let nt4PublishText = $state("");
  let nt4AcceptText = $state("");
  let nt4State = $state<Nt4Config | null>(null);
  let nt4Saving = $state(false);
  let nt4Note = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let nt4LoadedFor = "";
  let nt4Request = 0;
  const nt4Locked = $derived(!online || nt4Saving || !nt4State);

  function applyNt4(cfg: Nt4Config) {
    nt4State = cfg;
    nt4Off = cfg.mode === "off";
    nt4Server = cfg.server ?? "";
    nt4Team = parseTeamFromServer(cfg.server);
    nt4Name = cfg.name ?? "";
    nt4PeriodMs = cfg.period_ms;
    nt4PublishText = joinRules(cfg.publish);
    nt4AcceptText = joinRules(cfg.accept);
  }

  function clearNt4() {
    nt4State = null;
    nt4Off = false;
    nt4Team = null;
    nt4Server = "";
    nt4Name = "";
    nt4PeriodMs = null;
    nt4PublishText = "";
    nt4AcceptText = "";
  }

  // The first read and status polls share one request at a time. A late first
  // answer must never replace a draft made after a faster poll.
  $effect(() => {
    const bid = boardId;
    if (nt4LoadedFor !== bid) {
      nt4LoadedFor = bid;
      ++nt4Request;
      nt4Saving = false;
      clearNt4();
    }
    if (!bid || !online) return;
    let active = true;
    let asking = false;
    async function read() {
      const request = nt4Request;
      asking = true;
      const now = await getBoardNt4(bid).catch(() => null);
      asking = false;
      if (!active || !now || request !== nt4Request || nt4Saving) return;
      if (nt4State) nt4State = now;
      else applyNt4(now);
    }
    void read();
    const timer = setInterval(() => {
      if (!document.hidden && !asking && !nt4Saving) void read();
    }, 5000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  });

  async function applyNt4Live() {
    if (!boardId || nt4Locked) return;
    const request = ++nt4Request;
    nt4Saving = true;
    nt4Note = null;
    const sent = nt4Patch({
      off: nt4Off,
      server: nt4Server,
      team: nt4Team,
      name: nt4Name,
      periodMs: nt4PeriodMs ?? 0,
      publishText: nt4PublishText,
      acceptText: nt4AcceptText,
    });
    if ("hint" in sent) {
      nt4Note = { tone: "err", text: sent.hint };
      nt4Saving = false;
      return;
    }
    try {
      const updated = await setBoardNt4(boardId, sent.patch);
      if (request !== nt4Request) return;
      applyNt4(updated);
      setPref("defaultTeam", nt4Team);
      nt4Note = {
        tone: updated.supported ? "ok" : "info",
        text: updated.supported
          ? `Applied NT4 live on ${boardName} (${updated.server || "disabled"}, ${updated.period_ms} ms).`
          : updated.status || `Saved NT4 settings for ${boardName}.`,
      };
    } catch (e) {
      if (request === nt4Request) nt4Note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      if (request === nt4Request) nt4Saving = false;
    }
  }

  async function resetNt4Live() {
    if (!boardId || nt4Locked) return;
    const request = ++nt4Request;
    nt4Saving = true;
    nt4Note = null;
    try {
      const updated = await resetBoardNt4(boardId);
      if (request !== nt4Request) return;
      applyNt4(updated);
      nt4Note = { tone: "ok", text: `Reset NT4 settings on ${boardName} to defaults.` };
    } catch (e) {
      if (request === nt4Request) nt4Note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      if (request === nt4Request) nt4Saving = false;
    }
  }

  // Structured Orion Action Invocation Form + history
  let selectedAction = $state("");
  let actionArgs = $state("");
  let runningAction = $state(false);
  type CallRecord = { id: number; at: string; ok: boolean; action: string; args: string; output: string };
  let history = $state<CallRecord[]>([]);
  let callSeq = 0;

  $effect(() => {
    if (!selectedAction && actions.length > 0) {
      selectedAction = actions[0]!.name;
    }
  });

  const activeActionObj = $derived(actions.find((a) => a.name === selectedAction) ?? null);

  async function runOrionAction() {
    if (!boardId || !selectedAction || !online || runningAction) return;
    runningAction = true;
    const argsStr = actionArgs.trim();
    const at = new Date().toLocaleTimeString([], { hour12: false });
    try {
      const out = await call<string>("board.action", {
        id: boardId,
        action: selectedAction,
        args: argsStr ? argsStr : undefined,
      });
      history = [
        { id: ++callSeq, at, ok: true, action: selectedAction, args: argsStr, output: out || "Succeeded (no output)" },
        ...history.slice(0, 9),
      ];
    } catch (e) {
      history = [
        {
          id: ++callSeq,
          at,
          ok: false,
          action: selectedAction,
          args: argsStr,
          output: e instanceof Error ? e.message : String(e),
        },
        ...history.slice(0, 9),
      ];
    } finally {
      runningAction = false;
    }
  }

  function fmtValue(num: number | null, text: string | null, unit: string | null): string {
    if (num !== null && Number.isFinite(num)) {
      const s = Number.isInteger(num) ? String(num) : Math.abs(num) >= 10 ? num.toFixed(1) : num.toFixed(2);
      return unit ? `${s} ${unit}` : s;
    }
    return text ?? "—";
  }

  function prettyName(raw: string): string {
    return raw.replaceAll("_", " ").replaceAll(".", " · ");
  }

  type TopicRow = { path: string; sub: string; label: string; value: string };

  const allItems = $derived.by((): TopicRow[] => {
    const out: TopicRow[] = [];
    for (const dev of hardware) {
      const sub = dev.shown.replace(/^lemnos\./, "");
      for (const r of dev.readings) {
        out.push({
          path: `${dev.name}.${r.name}`,
          sub,
          label: prettyName(r.name),
          value: fmtValue(r.number, r.text, r.unit),
        });
      }
    }
    return out;
  });

  const pinnedItems = $derived(
    pinnedPaths
      .map((p) => allItems.find((i) => i.path === p))
      .filter((x): x is TopicRow => Boolean(x)),
  );

  const deviceCards = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    return hardware
      .map((dev) => {
        const title = dev.shown.replace(/^lemnos\./, "");
        const items = dev.readings
          .filter(
            (r) =>
              !q ||
              title.toLowerCase().includes(q) ||
              r.name.toLowerCase().includes(q) ||
              (r.text ?? "").toLowerCase().includes(q),
          )
          .map((r) => ({
            path: `${dev.name}.${r.name}`,
            sub: title,
            label: prettyName(r.name),
            value: fmtValue(r.number, r.text, r.unit),
          }));
        return {
          id: dev.name,
          title,
          health: dev.health ?? dev.state ?? null,
          contracts: dev.contracts,
          items,
        };
      })
      .filter((c) => c.items.length > 0 || (!q && c.contracts.length > 0));
  });

  const filteredActions = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return actions;
    return actions.filter(
      (a) =>
        a.name.toLowerCase().includes(q) ||
        (a.label ?? "").toLowerCase().includes(q) ||
        (a.description ?? "").toLowerCase().includes(q),
    );
  });

  function togglePin(path: string, event: MouseEvent) {
    event.stopPropagation();
    if (pinnedPaths.includes(path)) {
      pinnedPaths = pinnedPaths.filter((p) => p !== path);
    } else {
      pinnedPaths = [...pinnedPaths, path];
    }
  }

  function copyText(key: string, val: string) {
    navigator.clipboard?.writeText(val).catch(() => {});
    copied = key;
    setTimeout(() => {
      if (copied === key) copied = "";
    }, 1200);
  }
</script>

<div class="orion-shell" data-workspace="orion">
  <div class="orion-modebar">
    <button
      type="button"
      class="btn sm {viewMode === 'subsystems' ? 'pri' : 'quiet'}"
      aria-pressed={viewMode === "subsystems"}
      onclick={() => (viewMode = "subsystems")}
    >
      <Icon name="link" />Subsystems &amp; Watchlist
    </button>
    <button
      type="button"
      class="btn sm {viewMode === 'elastic' ? 'pri' : 'quiet'}"
      aria-pressed={viewMode === "elastic"}
      onclick={() => (viewMode = "elastic")}
    >
      <Icon name="grid" />Telemetry Grid
    </button>
    <span class="sp"></span>
    <span class="faint mono" style="font-size:11px">{boardName}{ip ? ` · ${ip}` : ""}</span>
  </div>

  {#if viewMode === "elastic"}
    <div class="orion-elastic">
      <ElasticDashboard embedded={true} defaultBoardId={boardId} />
    </div>
  {:else}
<div class="orion-wrap">
  <!-- Left: Searchable Subsystem Tree + Pinned Watchlist -->
  <section class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>Subsystems &amp; Watchlist</h2>
      <span class="chip neu mono">{hardware.length > 0 ? deviceCards.length : "—"} subsystems</span>
      <span class="chip neu mono">{hardware.length > 0 ? allItems.length : "—"} topics</span>
      <span class="sp"></span>
      <input
        class="inp"
        style="width:230px;height:22px"
        placeholder="Filter resources, topics, actions…"
        bind:value={filter}
      />
    </div>
    <div class="cards-scroll">
      <!-- Pinned Watchlist -->
      {#if pinnedItems.length > 0}
        <div class="sub-card watch-card">
          <div class="sub-head">
            <Icon name="star" />
            <b>Pinned Watchlist</b>
            <span class="chip acc mono">{pinnedItems.length}</span>
            <span class="sp"></span>
            <button type="button" class="btn sm quiet" onclick={() => (pinnedPaths = [])}>Clear</button>
          </div>
          <div class="sub-grid">
            {#each pinnedItems as item (item.path)}
              <div class="kv-pill pinned">
                <button
                  type="button"
                  class="kv-main"
                  title="Click to copy {item.path} = {item.value}"
                  onclick={() => copyText(item.path, `${item.path}=${item.value}`)}
                >
                  <span class="faint ell">{item.sub} · {item.label}</span>
                  <b class="mono ell">{copied === item.path ? "Copied" : item.value}</b>
                </button>
                <button
                  type="button"
                  class="pin-btn on"
                  title="Unpin from watchlist"
                  onclick={(e) => togglePin(item.path, e)}
                >
                  <Icon name="star" />
                </button>
              </div>
            {/each}
          </div>
        </div>
      {/if}

      {#each deviceCards as card (card.id)}
        {@const collapsed = Boolean(collapsedSubs[card.id])}
        <div class="sub-card">
          <button
            type="button"
            class="sub-head sub-toggle"
            onclick={() => (collapsedSubs = { ...collapsedSubs, [card.id]: !collapsed })}
          >
            <span class="faint mono" style="width:10px">{collapsed ? "▸" : "▾"}</span>
            <b>{card.title}</b>
            <span class="chip {card.health === 'ok' || card.health === 'running' ? 'ok' : card.health === 'degraded' ? 'warn' : 'neu'}">{card.health ?? "—"}</span>
            <span class="chip neu mono">{card.items.length}</span>
            <span class="sp"></span>
            <span class="faint mono" style="font-size:10px">{card.contracts.slice(0, 2).join(" · ")}</span>
          </button>
          {#if !collapsed}
            <div class="sub-grid">
              {#each card.items as item (item.path)}
                {@const isPinned = pinnedPaths.includes(item.path)}
                <div class="kv-pill">
                  <button
                    type="button"
                    class="kv-main"
                    title="Click to copy {item.path}"
                    onclick={() => copyText(item.path, item.path)}
                  >
                    <span class="faint ell">{item.label}</span>
                    <b class="mono ell">{copied === item.path ? "Copied" : item.value}</b>
                  </button>
                  <button
                    type="button"
                    class="pin-btn"
                    class:on={isPinned}
                    title={isPinned ? "Unpin from watchlist" : "Pin to live watchlist"}
                    onclick={(e) => togglePin(item.path, e)}
                  >
                    <Icon name="star" />
                  </button>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {:else}
        <div class="empty-box"><div>No Orion topics match "{filter}".</div></div>
      {/each}

      {#if filteredActions.length > 0}
        <div class="sub-card">
          <div class="sub-head">
            <b>Published Orion Actions</b>
            <span class="chip neu">{filteredActions.length}</span>
            <span class="sp"></span>
            <span class="faint" style="font-size:10px">Click to load into Invocation Form</span>
          </div>
          <div class="sub-grid">
            {#each filteredActions as act (act.name)}
              <button
                type="button"
                class="act-pill"
                class:sel-act={selectedAction === act.name}
                aria-pressed={selectedAction === act.name}
                title={act.description ?? act.name}
                onclick={() => (selectedAction = act.name)}
              >
                <span class="ell">{act.label ?? act.name}</span>
                <span class="chip neu mono">{act.direct ? "direct" : "call"}</span>
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  </section>

  <!-- Right Column: Structured Action Invocation Form + NT4 Bridge -->
  <div class="right-col">
    <section class="panel" data-panel="orion-runner">
      <div class="ph">
        <h2>Action Invocation</h2>
        <span class="chip neu mono">{actions.length || "—"} offered</span>
      </div>
      <div class="pb" style="gap:8px">
        {#if actions.length === 0}
          <div class="faint" style="font-size:11px">No callable Orion actions reported by this board yet.</div>
        {:else}
          <div class="ctrl">
            <span>Action</span>
            <select class="sel mono" bind:value={selectedAction}>
              {#each actions as act (act.name)}
                <option value={act.name}>{act.name}{act.label ? ` — ${act.label}` : ""}</option>
              {/each}
            </select>
            {#if activeActionObj?.description}
              <div class="faint" style="font-size:10.5px">{activeActionObj.description}</div>
            {/if}
          </div>

          <div class="ctrl">
            <span>Arguments (space-separated words or JSON)</span>
            <div style="display:flex;gap:6px">
              <input
                type="text"
                class="inp mono"
                style="flex:1"
                placeholder={activeActionObj?.args ? `Expects ${activeActionObj.args} arg(s)` : "Optional arguments…"}
                bind:value={actionArgs}
                onkeydown={(e) => {
                  if (e.key === "Enter") void runOrionAction();
                }}
              />
              <button
                type="button"
                class="btn sm pri"
                disabled={!online || !selectedAction || runningAction}
                onclick={runOrionAction}
              >
                <Icon name="play" />{runningAction ? "Running…" : "Invoke"}
              </button>
            </div>
          </div>

          {#if history.length > 0}
            <div class="hist-box mono">
              {#each history as rec (rec.id)}
                <div class="hist-row" class:err={!rec.ok}>
                  <span class="faint">{rec.at}</span>
                  <span class="ell"><b>{rec.action}</b>{rec.args ? ` ${rec.args}` : ""}</span>
                  <span class="ell {rec.ok ? 'ok-txt' : 'err-txt'}" title={rec.output}>{rec.output}</span>
                </div>
              {/each}
            </div>
          {/if}
        {/if}
      </div>
    </section>

    <section class="panel fill" style="min-height:0">
      <div class="ph">
        <h2>NetworkTables 4 (NT4) Bridge</h2>
        {#if nt4Team !== null}<span class="chip {nt4State?.connected ? 'ok' : 'acc'} mono">Team {nt4Team}</span>{/if}
      </div>
      <div class="pb fill" style="gap:8px;overflow-y:auto">
        <div class="kv-box mono">
          <div><span class="faint">Orion Endpoint</span><span class="ell">{endpoint.startsWith("orion+tcp://") ? endpoint.split("#")[0] : ip ? `orion+tcp://${ip}:9200` : "Local Board"}</span></div>
          <div><span class="faint">mDNS Host</span><span>{mdns ?? "—"}</span></div>
          <div><span class="faint">Node</span><span>{boardName}</span></div>
          {#if nt4Peer(nt4State)}
            <div data-nt4-peer><span class="faint">NT4 peer</span><span class="ell">{nt4Peer(nt4State)}</span></div>
          {/if}
        </div>

        <div class="ctrl">
          <span>NT4 Client</span>
          <div class="seg" role="radiogroup" aria-label="NT4 client mode">
            <button type="button" role="radio" aria-checked={nt4State !== null && !nt4Off} class:on={nt4State !== null && !nt4Off} disabled={nt4Locked} onclick={() => (nt4Off = false)}>On</button>
            <button type="button" role="radio" aria-checked={nt4State !== null && nt4Off} class:on={nt4State !== null && nt4Off} disabled={nt4Locked} onclick={() => (nt4Off = true)}>Off</button>
          </div>
        </div>

        <div style="display:grid;grid-template-columns:1fr 1.3fr;gap:6px">
          <div class="ctrl">
            <span>FRC Team #</span>
            <input
              type="number"
              class="inp mono"
              placeholder="—"
              min="1" max="25599" aria-label="NT4 FRC Team Number"
              disabled={nt4Locked}
              bind:value={nt4Team}
              oninput={(event) => {
                nt4Off = false;
                nt4Server = teamToServer(event.currentTarget.valueAsNumber);
              }}
            />
          </div>
          <div class="ctrl">
            <span>NT4 Server</span>
            <input type="text" class="inp mono" aria-label="NT4 Server Address" placeholder="Host or IP address" disabled={nt4Locked} bind:value={nt4Server} oninput={(event) => { nt4Off = false; nt4Team = parseTeamFromServer(event.currentTarget.value); }} />
          </div>
        </div>

        <div style="display:grid;grid-template-columns:1.3fr 0.7fr;gap:6px">
          <div class="ctrl">
            <span>Identity Name</span>
            <input type="text" class="inp mono" placeholder={boardName} disabled={nt4Locked} bind:value={nt4Name} />
          </div>
          <div class="ctrl">
            <span>Period (ms)</span>
            <input type="number" class="inp mono" placeholder="—" min="5" max="5000" step="5" disabled={nt4Locked} bind:value={nt4PeriodMs} />
          </div>
        </div>

        <div class="ctrl">
          <span>Publish Rules</span>
          <input type="text" class="inp mono" placeholder="lemnos.*, styx.*" disabled={nt4Locked} bind:value={nt4PublishText} />
        </div>

        <div class="ctrl">
          <span>Accept Rules</span>
          <input type="text" class="inp mono" placeholder="robot.*" disabled={nt4Locked} bind:value={nt4AcceptText} />
        </div>

        {#if nt4Note}
          <Notice tone={nt4Note.tone} text={nt4Note.text} ondismiss={() => (nt4Note = null)} />
        {/if}

        <div style="display:flex;gap:6px;margin-top:auto">
          <button
            type="button"
            class="btn pri"
            style="flex:1"
            disabled={nt4Locked}
            data-nt4-apply
            onclick={applyNt4Live}
          >
            <Icon name="check" />{nt4Saving ? "Applying…" : "Apply Live"}
          </button>
          <button
            type="button"
            class="btn quiet"
            disabled={nt4Locked}
            onclick={resetNt4Live}
          >
            Reset
          </button>
        </div>
      </div>
    </section>
  </div>
</div>
  {/if}
</div>

<style>
  .orion-shell {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .orion-modebar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-radius: var(--r);
    background: var(--glass);
    border: 1px solid var(--hairline);
    flex: none;
  }
  .orion-elastic {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .orion-wrap {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.65fr) minmax(300px, 0.95fr);
    gap: 6px;
    overflow: hidden;
  }
  .right-col {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
  }
  @media (max-width: 1020px) {
    .orion-wrap {
      grid-template-columns: 1fr;
      overflow-y: auto;
    }
    .orion-wrap > section {
      max-height: 320px;
    }
  }
  .cards-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .sub-card {
    border: 1px solid var(--hairline);
    border-radius: var(--r);
    background: var(--inset);
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .watch-card {
    border-color: var(--accent);
    background: var(--glass);
  }
  .sub-head {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
  }
  .sub-toggle {
    width: 100%;
    border: 0;
    background: transparent;
    color: var(--fg);
    padding: 0;
    text-align: left;
    cursor: pointer;
  }
  .sub-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(195px, 1fr));
    gap: 5px;
  }
  .kv-pill {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 4px 6px 4px 8px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11px;
    min-width: 0;
  }
  .kv-pill.pinned {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .kv-main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    border: 0;
    background: transparent;
    color: var(--fg);
    padding: 0;
    cursor: pointer;
    text-align: left;
    font: inherit;
  }
  .pin-btn {
    width: 20px;
    height: 20px;
    border: 0;
    border-radius: var(--r);
    background: transparent;
    color: var(--fg-faint);
    display: grid;
    place-items: center;
    cursor: pointer;
    flex: none;
  }
  .pin-btn:hover {
    color: var(--fg);
    background: var(--glass-hover);
  }
  .pin-btn.on {
    color: var(--warn-fg);
  }
  .act-pill {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 5px 8px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg);
    font-size: 11px;
    cursor: pointer;
    min-width: 0;
    text-align: left;
  }
  .act-pill:hover {
    border-color: var(--accent);
    background: var(--glass-hover);
  }
  .act-pill.sel-act {
    border-color: var(--accent);
    background: var(--accent-tint);
    color: var(--accent-text);
  }
  .hist-box {
    display: flex;
    flex-direction: column;
    gap: 3px;
    max-height: 120px;
    overflow-y: auto;
    padding: 6px 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 10.5px;
  }
  .hist-row {
    display: grid;
    grid-template-columns: 56px minmax(0, 0.9fr) minmax(0, 1.1fr);
    gap: 6px;
    align-items: center;
  }
  .ok-txt {
    color: var(--ok-fg);
  }
  .err-txt {
    color: var(--err-fg);
  }
  .kv-box {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 8px 10px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11px;
  }
  .kv-box > div {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .ctrl {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
  }
</style>
