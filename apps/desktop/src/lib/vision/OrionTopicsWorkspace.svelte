<script lang="ts">
  // Live Orion & NT4 Topic Explorer: renders EVERY live Orion device reading & action reported
  // by this node over Orion (grouped by namespace, filterable, click-to-copy), plus NT4 bridge
  // team/server configuration card.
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
  let nt4Note = $state("");

  type TopicRow = { ns: string; path: string; kind: "PUB" | "ACT"; value: string; unit: string };

  const allRows = $derived.by((): TopicRow[] => {
    const out: TopicRow[] = [];
    for (const dev of hardware) {
      const ns = dev.name.includes(".") ? dev.name.split(".")[0]! : "orion";
      for (const r of dev.readings) {
        const val =
          r.number !== null
            ? Number.isInteger(r.number)
              ? String(r.number)
              : r.number.toFixed(3)
            : r.text ?? "—";
        out.push({
          ns,
          path: `${dev.name}.${r.name}`,
          kind: "PUB",
          value: val,
          unit: r.unit ?? "",
        });
      }
    }
    for (const a of actions) {
      const name = a.name ?? "";
      const ns = name.includes(".") ? name.split(".")[0]! : "action";
      out.push({
        ns,
        path: name,
        kind: "ACT",
        value: a.label ?? a.description ?? name,
        unit: a.direct ? "direct" : "call",
      });
    }
    return out;
  });

  const filtered = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return allRows;
    return allRows.filter((r) => r.path.toLowerCase().includes(q) || r.value.toLowerCase().includes(q));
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
  <section class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>Live Orion &amp; NT4 Topic Tree</h2>
      <span class="chip ok mono">{allRows.length} entries</span>
      <span class="sp"></span>
      <input class="inp" style="width:210px;height:22px" placeholder="Filter topics, devices, actions…" bind:value={filter} />
    </div>
    <div class="topic-list">
      {#each filtered as row (row.path + row.kind)}
        <button type="button" class="topic-row" onclick={() => copyPath(row.path)}>
          <span class="chip {row.kind === 'PUB' ? 'acc' : 'info'} mono">{row.kind}</span>
          <span class="mono ell">{row.path}</span>
          <span class="sp"></span>
          <span class="mono val ell">{copied === row.path ? "Copied!" : `${row.value}${row.unit ? ` ${row.unit}` : ""}`}</span>
        </button>
      {:else}
        <div class="empty-box"><div>No Orion topics match "{filter}".</div></div>
      {/each}
    </div>
  </section>

  <section class="panel fill" style="min-height:0">
    <div class="ph">
      <h2>Orion Node &amp; NT4 Bridge</h2>
      <span class="chip neu mono">{boardName}</span>
    </div>
    <div class="pb fill" style="gap:10px;overflow-y:auto">
      <div class="kv-box mono">
        <div><span class="faint">Orion endpoint</span><span>{ip ? `orion+tcp://${ip}:9200` : "USB / mDNS"}</span></div>
        <div><span class="faint">mDNS host</span><span>{mdns ?? "—"}</span></div>
        <div><span class="faint">Resources</span><span>{hardware.length} devices · {actions.length} actions</span></div>
      </div>

      <div class="ctrl">
        <span>FRC Team Number (NT4)</span>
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
        <span>NT4 Server IP</span>
        <input type="text" class="inp mono" bind:value={nt4Server} />
      </div>

      {#if nt4Note}
        <div class="note ok">{nt4Note}</div>
      {/if}

      <button
        type="button"
        class="btn pri"
        style="margin-top:auto"
        onclick={() => (nt4Note = `NT4 bridge target set to Team ${nt4Team} (${nt4Server}:5810) for ${boardName}.`)}
      >
        Save NT4 config
      </button>
    </div>
  </section>
</div>

<style>
  .orion-wrap {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.75fr) minmax(240px, 0.85fr);
    gap: 10px;
  }
  @media (max-width: 900px) {
    .orion-wrap {
      grid-template-columns: 1fr;
    }
  }
  .topic-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
  }
  .topic-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    border: 0;
    border-bottom: 1px solid var(--hairline);
    background: transparent;
    color: var(--fg);
    font-size: 11px;
    text-align: left;
    cursor: pointer;
    min-width: 0;
  }
  .topic-row:hover {
    background: var(--glass-hover);
  }
  .val {
    color: var(--accent-text);
    max-width: 240px;
  }
  .kv-box {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 8px 10px;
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
