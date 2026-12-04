<script lang="ts">
  // Redesigned Hardware tab: live multi-series SVG telemetry charts + interactive 3D IMU
  // orientation viewer + compact collapsible device health inventory.
  import Spark from "../ui/Spark.svelte";
  import ImuViewer from "./ImuViewer.svelte";
  import type { BoardDevice, BoardReading } from "./types";

  let { hardware = [], stale = false }: { hardware: BoardDevice[]; stale?: boolean } = $props();

  type SeriesCard = {
    key: string;
    label: string;
    value: string;
    unit: string;
    stats: string;
    history: number[];
    series: number;
    over: boolean;
  };

  const fmt = (v: number, unit: string | null) => (Math.abs(v) >= 100 || unit === "%" ? v.toFixed(0) : v.toFixed(1));
  const unitOf = (u: string | null) => (u ?? "").replace(/\^2\b/g, "²").replace(/\^3\b/g, "³");

  const charts = $derived.by((): SeriesCard[] => {
    const out: SeriesCard[] = [];
    let idx = 1;
    const statsDev = hardware.find(
      (d) => d.state !== "off" && ((d.contracts ?? []).includes("system.stats/1") || d.readings.some((r) => r.name === "cpu_busy")),
    );
    if (statsDev) {
      const cpu = statsDev.readings.find((r) => r.name === "cpu_busy");
      if (cpu && cpu.number !== null) {
        const scale = cpu.number <= 1 && (cpu.high === null || cpu.high <= 1) ? 100 : 1;
        const hist = cpu.history.map((v) => v * scale);
        const cur = cpu.number * scale;
        const max = hist.length ? Math.max(...hist) : cur;
        const avg = hist.length ? hist.reduce((a, b) => a + b, 0) / hist.length : cur;
        out.push({
          key: "cpu",
          label: "CPU Load",
          value: cur.toFixed(0),
          unit: "%",
          stats: `avg ${avg.toFixed(0)}% · max ${max.toFixed(0)}%`,
          history: hist,
          series: idx++,
          over: cur >= 92,
        });
      }
      const memTot = statsDev.readings.find((r) => r.name === "mem_total_kib");
      const memAv = statsDev.readings.find((r) => r.name === "mem_available_kib");
      if (memTot?.number && memAv && memAv.number !== null) {
        const usedPct = Math.max(0, ((memTot.number - memAv.number) / memTot.number) * 100);
        const hist = memAv.history.map((a) => Math.max(0, ((memTot.number! - a) / memTot.number!) * 100));
        const usedGb = (memTot.number - memAv.number) / (1024 * 1024);
        const totGb = memTot.number / (1024 * 1024);
        out.push({
          key: "ram",
          label: "Memory",
          value: `${usedGb.toFixed(1)}`,
          unit: `/ ${totGb.toFixed(1)} GB`,
          stats: `${usedPct.toFixed(0)}% used`,
          history: hist,
          series: idx++,
          over: usedPct >= 90,
        });
      }
    }

    const pushReading = (dev: BoardDevice, r: BoardReading, label?: string) => {
      if (r.number === null) return;
      const hist = r.history;
      const max = hist.length ? Math.max(...hist) : r.number;
      const avg = hist.length ? hist.reduce((a, b) => a + b, 0) / hist.length : r.number;
      const over =
        (r.warn_high !== null && r.number > r.warn_high) || (r.warn_low !== null && r.number < r.warn_low);
      out.push({
        key: `${dev.name}:${r.name}`,
        label: label ?? r.name.replaceAll("_", " "),
        value: fmt(r.number, r.unit),
        unit: unitOf(r.unit),
        stats: `avg ${fmt(avg, r.unit)} · max ${fmt(max, r.unit)}`,
        history: hist,
        series: idx++,
        over,
      });
    };

    const seen = new Set<string>();
    const wanted = ["temperature", "power", "fps", "pressure", "voltage"];
    for (const key of wanted) {
      for (const dev of hardware) {
        if (dev.state === "off") continue;
        for (const r of dev.readings) {
          if (r.name === key && r.number !== null && !seen.has(`${dev.name}:${r.name}`)) {
            seen.add(`${dev.name}:${r.name}`);
            pushReading(dev, r);
          }
        }
      }
    }
    for (const dev of hardware) {
      if (dev.state === "off" || out.length >= 6) continue;
      for (const r of dev.readings) {
        if (out.length >= 6) break;
        if (r.item === "action" || r.number === null || r.unit === null) continue;
        if (["cpu_busy", "mem_total_kib", "mem_available_kib", "uptime_s", "load_1m"].includes(r.name)) continue;
        const id = `${dev.name}:${r.name}`;
        if (seen.has(id)) continue;
        seen.add(id);
        pushReading(dev, r);
      }
    }
    return out;
  });

  const toneOf = (dev: BoardDevice) => {
    if (dev.health === "faulted" || dev.state === "off") return "err";
    if (dev.health === "degraded" || dev.state === "retrying") return "warn";
    return "ok";
  };
</script>

<div class="hw-wrap" data-panel-hardware>
  <div class="hw-top">
    <div class="hw-charts" data-hw-charts>
      {#each charts as c (c.key)}
        <div class="chart-card" data-chart={c.key}>
          <div class="chart-head">
            <span class="up faint">{c.label}</span>
            <span class="mono" style={c.over ? "color:var(--err-fg)" : ""}>
              <b>{c.value}</b> <small class="muted">{c.unit}</small>
            </span>
          </div>
          <Spark values={c.history} series={stale ? "offline" : c.series} height={44} />
          <div class="chart-foot faint mono">{c.stats}</div>
        </div>
      {:else}
        <div class="empty-box" style="margin:0">No numeric telemetry streams reported yet.</div>
      {/each}
    </div>
    <ImuViewer {hardware} />
  </div>

  <details class="hw-devices" open={charts.length === 0}>
    <summary class="hw-summary">
      <span class="up muted">Hardware components</span>
      <span class="chip neu">{hardware.length}</span>
    </summary>
    <div class="hw-list">
      {#each hardware as dev (dev.name)}
        {@const tone = toneOf(dev)}
        <div class="hw-row" data-device={dev.name}>
          <span class="dot {tone}"></span>
          <b class="ell">{dev.shown.replace(/^lemnos\./, "")}</b>
          <span class="faint mono ell">{dev.bus ?? dev.kind ?? "—"}</span>
          <span class="chip {tone}">{dev.health ?? dev.state ?? "ok"}</span>
        </div>
      {/each}
    </div>
  </details>
</div>

<style>
  .hw-wrap {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    scrollbar-width: thin;
  }
  .hw-top {
    display: grid;
    grid-template-columns: minmax(0, 1.35fr) minmax(210px, 0.95fr);
    gap: 8px;
    align-items: stretch;
  }
  @media (max-width: 960px) {
    .hw-top {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .hw-charts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: 8px;
  }
  .chart-card {
    background: var(--inset);
    border: 1px solid var(--hairline);
    border-radius: 6px;
    padding: 7px 9px 6px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .chart-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 6px;
  }
  .chart-head b {
    font-size: 14px;
  }
  .chart-foot {
    font-size: 10px;
  }
  .hw-devices {
    border: 1px solid var(--hairline);
    border-radius: 6px;
    background: var(--inset);
  }
  .hw-summary {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    cursor: pointer;
    list-style: none;
  }
  .hw-list {
    border-top: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
  }
  .hw-row {
    display: grid;
    grid-template-columns: 10px minmax(0, 1fr) minmax(0, 0.8fr) auto;
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--hairline);
    font-size: 11px;
  }
  .hw-row:last-child {
    border-bottom: 0;
  }
</style>
