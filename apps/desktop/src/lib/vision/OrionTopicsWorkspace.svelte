<script lang="ts">
  // Human-friendly Orion & NT4 System panel:
  // - Groups Orion devices into readable structured subsystem cards with human labels & units
  //   (not opaque raw number dumps!)
  // - Clean FRC Team # & live NT4 server configuration card
  import Icon from "../ui/Icon.svelte";
  import type { BoardAction, BoardDevice } from "../board/types";

  let {
    boardName,
    ip = null,
    mdns = null,
    hardware = [],
    actions = [],
  }: {
    boardName: string;
    ip?: string | null;
    mdns?: string | null;
    hardware?: BoardDevice[];
    actions?: BoardAction[];
  } = $props();

  let filter = $state("");
  let copied = $state("");
  let nt4Team = $state(6390);
  let nt4Server = $state("10.63.90.2");
  let nt4Mode = $state<"client" | "local">("client");
  let nt4Note = $state("");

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
      <input class="inp" style="width:210px;height:22px" placeholder="Search sensors, devices, topics…" bind:value={filter} />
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

      {#if actions.length > 0}
        <div class="sub-card">
          <div class="sub-head">
            <b>Published Orion Actions</b>
            <span class="chip neu">{actions.length}</span>
          </div>
          <div class="sub-grid">
            {#each actions as act (act.name)}
              <button type="button" class="kv-pill" onclick={() => copyPath(act.name)}>
                <span class="ell">{act.label ?? act.name}</span>
                <span class="chip neu mono">{copied === act.name ? "Copied" : act.direct ? "direct" : "call"}</span>
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  </section>

  <!-- Right: Structured NetworkTables 4 (NT4) & Orion Bridge Card -->
  <section class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>NetworkTables 4 (NT4) Bridge</h2>
      <span class="chip acc mono">Team {nt4Team}</span>
    </div>
    <div class="pb fill" style="gap:10px;overflow-y:auto">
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
        <div class="note ok">{nt4Note}</div>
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

<style>
  .orion-wrap {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.75fr) minmax(250px, 0.85fr);
    gap: 10px;
  }
  @media (max-width: 900px) {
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
  .kv-pill:hover {
    border-color: var(--accent);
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
