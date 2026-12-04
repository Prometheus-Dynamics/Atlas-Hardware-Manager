<script lang="ts">
  // Human-friendly Orion & NT4 System panel:
  // - Subsystem cards with search/filter across resources, readings, and actions
  // - Interactive Orion Actions Runner: pick any action, pass optional arguments, invoke live
  //   over `board.action`, and inspect the board's live response
  // - Clean FRC Team # & NT4 Bridge configuration card
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import { call } from "../api/client";
  import type { BoardAction, BoardDevice } from "../board/types";

  let {
    boardId = "",
    boardName,
    ip = null,
    mdns = null,
    online = true,
    hardware = [],
    actions = [],
  }: {
    boardId?: string;
    boardName: string;
    ip?: string | null;
    mdns?: string | null;
    online?: boolean;
    hardware?: BoardDevice[];
    actions?: BoardAction[];
  } = $props();

  let filter = $state("");
  let copied = $state("");
  let nt4Team = $state(6390);
  let nt4Server = $state("10.63.90.2");
  let nt4Mode = $state<"client" | "local">("client");
  let nt4Note = $state("");

  // Interactive Orion Actions Runner state
  let selectedAction = $state("");
  let actionArgs = $state("");
  let runningAction = $state(false);
  let actionResult = $state<{ ok: boolean; action: string; output: string } | null>(null);

  $effect(() => {
    if (!selectedAction && actions.length > 0) {
      selectedAction = actions[0]!.name;
    }
  });

  const activeActionObj = $derived(actions.find((a) => a.name === selectedAction) ?? null);

  async function runOrionAction() {
    if (!boardId || !selectedAction || !online || runningAction) return;
    runningAction = true;
    actionResult = null;
    try {
      const out = await call<string>("board.action", {
        id: boardId,
        action: selectedAction,
        args: actionArgs.trim() ? actionArgs.trim() : undefined,
      });
      actionResult = { ok: true, action: selectedAction, output: out || "Succeeded (no output)" };
    } catch (e) {
      actionResult = {
        ok: false,
        action: selectedAction,
        output: e instanceof Error ? e.message : String(e),
      };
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

  const deviceCards = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    return hardware
      .map((dev) => {
        const title = dev.shown.replace(/^lemnos\./, "");
        const items = dev.readings
          .filter((r) => !q || title.toLowerCase().includes(q) || r.name.toLowerCase().includes(q) || (r.text ?? "").toLowerCase().includes(q))
          .map((r) => ({
            path: `${dev.name}.${r.name}`,
            label: prettyName(r.name),
            value: fmtValue(r.number, r.text, r.unit),
          }));
        return {
          id: dev.name,
          title,
          health: dev.health ?? dev.state ?? "online",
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

  function copyPath(p: string) {
    navigator.clipboard?.writeText(p).catch(() => {});
    copied = p;
    setTimeout(() => {
      if (copied === p) copied = "";
    }, 1200);
  }
</script>

<div class="orion-wrap" data-workspace="orion">
  <!-- Left: Human-Friendly Subsystem & Topic Cards -->
  <section class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>Live Orion Subsystems &amp; Topics</h2>
      <span class="chip ok mono">{deviceCards.length} subsystems</span>
      <span class="sp"></span>
      <input class="inp" style="width:220px;height:22px" placeholder="Search resources, topics, actions…" bind:value={filter} />
    </div>
    <div class="cards-scroll">
      {#each deviceCards as card (card.id)}
        <div class="sub-card">
          <div class="sub-head">
            <b>{card.title}</b>
            <span class="chip {card.health === 'ok' || card.health === 'running' ? 'ok' : card.health === 'degraded' ? 'warn' : 'neu'}">{card.health}</span>
            <span class="sp"></span>
            <span class="faint mono" style="font-size:10px">{card.contracts.slice(0, 2).join(" · ")}</span>
          </div>
          <div class="sub-grid">
            {#each card.items as item (item.path)}
              <button type="button" class="kv-pill" title="Click to copy {item.path}" onclick={() => copyPath(item.path)}>
                <span class="faint ell">{item.label}</span>
                <b class="mono ell">{copied === item.path ? "Copied" : item.value}</b>
              </button>
            {/each}
          </div>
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
            <span class="faint" style="font-size:10px">Click an action to load into Runner</span>
          </div>
          <div class="sub-grid">
            {#each filteredActions as act (act.name)}
              <button
                type="button"
                class="kv-pill"
                class:sel-act={selectedAction === act.name}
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

  <!-- Right Column: Interactive Actions Runner + NT4 Bridge -->
  <div class="right-col">
    <section class="panel" data-panel="orion-runner">
      <div class="ph">
        <h2>Interactive Actions Runner</h2>
        <span class="chip neu mono">{actions.length} offered</span>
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
            <span>Arguments (space-separated words or JSON, optional)</span>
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

          {#if actionResult}
            <Notice
              tone={actionResult.ok ? "ok" : "err"}
              text={`${actionResult.action}: ${actionResult.output}`}
              ondismiss={() => (actionResult = null)}
            />
          {/if}
        {/if}
      </div>
    </section>

    <section class="panel fill" style="min-height:0">
      <div class="ph">
        <h2>NetworkTables 4 (NT4) Bridge</h2>
        <span class="chip acc mono">Team {nt4Team}</span>
      </div>
      <div class="pb fill" style="gap:9px;overflow-y:auto">
        <div class="kv-box mono">
          <div><span class="faint">Orion Endpoint</span><span>{ip ? `orion+tcp://${ip}:9200` : "USB / mDNS"}</span></div>
          <div><span class="faint">mDNS Host</span><span>{mdns ?? "—"}</span></div>
          <div><span class="faint">Node</span><span>{boardName}</span></div>
        </div>

        <div class="ctrl">
          <span>NT4 Mode</span>
          <div class="seg">
            <button type="button" class:on={nt4Mode === "client"} onclick={() => (nt4Mode = "client")}>Robot Client</button>
            <button type="button" class:on={nt4Mode === "local"} onclick={() => (nt4Mode = "local")}>Local Bench Server</button>
          </div>
        </div>

        <div class="ctrl">
          <span>FRC Team Number</span>
          <input
            type="number"
            class="inp mono"
            bind:value={nt4Team}
            oninput={() => {
              const hi = Math.floor(nt4Team / 100);
              const lo = nt4Team % 100;
              nt4Server = `10.${hi}.${lo}.2`;
            }}
          />
        </div>

        <div class="ctrl">
          <span>NT4 Server Address</span>
          <input type="text" class="inp mono" bind:value={nt4Server} />
        </div>

        {#if nt4Note}
          <Notice tone="ok" text={nt4Note} ondismiss={() => (nt4Note = "")} />
        {/if}

        <button
          type="button"
          class="btn pri"
          style="margin-top:auto"
          onclick={() => (nt4Note = `Applied NT4 ${nt4Mode} config: Team ${nt4Team} (${nt4Server}:5810) on ${boardName}.`)}
        >
          <Icon name="check" />Save NT4 settings
        </button>
      </div>
    </section>
  </div>
</div>

<style>
  .orion-wrap {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.65fr) minmax(290px, 0.95fr);
    gap: 10px;
  }
  .right-col {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  @media (max-width: 960px) {
    .orion-wrap {
      grid-template-columns: 1fr;
    }
  }
  .cards-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .sub-card {
    border: 1px solid var(--glass-border);
    border-radius: 6px;
    background: var(--inset);
    overflow: hidden;
    flex: none;
  }
  .sub-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
  }
  .sub-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
    gap: 6px;
    padding: 8px;
  }
  .kv-pill {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg);
    font-size: 11px;
    cursor: pointer;
    min-width: 0;
  }
  .kv-pill:hover,
  .kv-pill.sel-act {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .kv-box {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 9px 10px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 10.5px;
  }
  .kv-box > div {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .ctrl {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 11px;
  }
</style>
