<script lang="ts">
  // Hardware & IMU workspace panel: real 3D CAD `raze-case.glb` IMU viewer + 60 FPS Canvas
  // rolling telemetry strip-charts + live Lemnos hardware inventory table.
  import type { BoardDevice } from "./types";
  import ImuViewer from "./ImuViewer.svelte";
  import LiveChart from "./LiveChart.svelte";

  let {
    boardId = "",
    hardware = [],
    stale = false,
  }: {
    boardId?: string;
    hardware?: BoardDevice[];
    stale?: boolean;
  } = $props();

  const PALETTE = ["#22d3ee", "#10b981", "#f59e0b", "#a78bfa", "#38bdf8", "#f43f5e"];

  const chartSpecs = $derived.by(() => {
    const out: {
      key: string;
      label: string;
      unit: string;
      seed: number[];
      warnHigh: number | null;
      color: string;
    }[] = [];
    for (const dev of hardware) {
      const devLabel = dev.shown.replace(/^lemnos\./, "");
      for (const r of dev.readings) {
        if (r.number === null && r.history.length === 0) continue;
        const key = `${dev.name}:${r.name}`;
        out.push({
          key,
          label: `${devLabel} · ${r.name.replaceAll("_", " ")}`,
          unit: r.unit ?? "",
          seed: r.history.length > 0 ? r.history : r.number !== null ? [r.number] : [],
          warnHigh: r.warn_high,
          color: PALETTE[out.length % PALETTE.length]!,
        });
      }
    }
    return out.slice(0, 12);
  });

  const devTone = (dev: BoardDevice) => {
    const h = (dev.health ?? "").toLowerCase();
    if (h === "ok" || h === "healthy") return "ok";
    if (h === "degraded" || h === "warn" || dev.state === "retrying") return "warn";
    if (h) return "err";
    return dev.state === "running" ? "ok" : "neu";
  };
</script>

<div class="hw-wrap" class:stale data-panel-hardware>
  <div class="hw-top">
    <ImuViewer {boardId} {hardware} />

    <div class="charts-col" data-hw-charts>
      {#if chartSpecs.length > 0}
        <div class="charts-grid">
          {#each chartSpecs as spec (spec.key)}
            <LiveChart
              {boardId}
              scalarKey={spec.key}
              seed={spec.seed}
              color={spec.color}
              unit={spec.unit}
              label={spec.label}
              warnHigh={spec.warnHigh}
            />
          {/each}
        </div>
      {:else}
        <div class="empty-box" style="margin:0">
          <div>Waiting for live numeric telemetry streams from Orion…</div>
        </div>
      {/if}
    </div>
  </div>

  <!-- Hardware Device Inventory Table -->
  <div class="hw-devs">
    <div class="hw-subhead">
      <b>Hardware &amp; Lemnos Devices</b>
      <span class="chip neu">{hardware.length} reported</span>
    </div>
    <div class="hw-table">
      {#each hardware as dev (dev.name)}
        <div class="hw-row" data-device={dev.name}>
          <span class="dot {devTone(dev) === 'neu' ? 'off' : devTone(dev)}"></span>
          <b class="ell">{dev.shown}</b>
          <span class="faint mono ell">{dev.bus ?? dev.kind ?? "—"}</span>
          <span class="chip {devTone(dev)}">{dev.health ?? dev.state ?? "reported"}</span>
          <span class="faint ell">{dev.health_reason ?? dev.reason ?? (dev.contracts.join(", ") || "nominal")}</span>
        </div>
      {:else}
        <div class="faint" style="padding:10px;font-size:11px">No hardware devices reported yet.</div>
      {/each}
    </div>
  </div>
</div>

<style>
  .hw-wrap {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .hw-wrap.stale {
    opacity: 0.72;
  }
  .hw-top {
    display: grid;
    grid-template-columns: minmax(270px, 0.95fr) minmax(0, 1.45fr);
    gap: 10px;
    align-items: start;
  }
  @media (max-width: 960px) {
    .hw-top {
      grid-template-columns: 1fr;
    }
  }
  .charts-col {
    min-width: 0;
  }
  .charts-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(195px, 1fr));
    gap: 8px;
  }
  .hw-devs {
    border: 1px solid var(--glass-border);
    border-radius: 6px;
    background: var(--inset);
    overflow: hidden;
  }
  .hw-subhead {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--hairline);
    font-size: 11px;
  }
  .hw-table {
    display: flex;
    flex-direction: column;
  }
  .hw-row {
    display: grid;
    grid-template-columns: 10px minmax(110px, 0.9fr) minmax(70px, 0.6fr) auto minmax(0, 1.4fr);
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    font-size: 11px;
    border-bottom: 1px solid var(--hairline);
  }
  .hw-row:last-child {
    border-bottom: 0;
  }
</style>
