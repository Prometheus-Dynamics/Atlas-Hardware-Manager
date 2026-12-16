<script lang="ts">
  // Selective Diagnostics Bundle Export Modal:
  // Lets the user pick exact sections (`Atlas Logs`, `Device Logs`, `Pipelines`, `Calibration`,
  // `Orion / Network State`, `Hardware Inventory`) and target scope before building a `.zip`.
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import { call } from "../api/client";
  import { inventory } from "../stores/app.svelte";
  import { isUsbSerialMcu, nameOf } from "../devices/state";
  import { size } from "../ui/format";

  let {
    open = false,
    defaultBoardId = "",
    onclose,
    onexported,
  }: {
    open: boolean;
    defaultBoardId?: string;
    onclose: () => void;
    onexported?: (arch: { path: string; bytes: number; files: { name: string }[] }) => void;
  } = $props();

  let scopeBoardId = $state("");
  let includeAtlasLogs = $state(true);
  let includeDeviceLogs = $state(true);
  let includePipelines = $state(true);
  let includeCalibration = $state(true);
  let includeOrionState = $state(true);
  let includeHardware = $state(true);
  let exporting = $state(false);
  let error = $state("");

  $effect(() => {
    if (open) {
      scopeBoardId = defaultBoardId;
      error = "";
    }
  });

  $effect(() => {
    if (!open || typeof window === "undefined") return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onclose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const boards = $derived(
    inventory().devices.filter(
      (d) => d.role !== "controller" && d.identity.state === "running" && !isUsbSerialMcu(d),
    ),
  );

  const selectedCount = $derived(
    [includeAtlasLogs, includeDeviceLogs, includePipelines, includeCalibration, includeOrionState, includeHardware].filter(Boolean).length,
  );

  function collectLocalSnapshot(prefix: string): Record<string, unknown> | null {
    try {
      const out: Record<string, unknown> = {};
      let found = 0;
      for (let i = 0; i < localStorage.length; i++) {
        const k = localStorage.key(i);
        if (!k || !k.toLowerCase().includes(prefix)) continue;
        const raw = localStorage.getItem(k);
        if (!raw) continue;
        try {
          out[k] = JSON.parse(raw);
        } catch {
          out[k] = raw;
        }
        found++;
      }
      return found > 0 ? out : null;
    } catch {
      return null;
    }
  }

  function setAll(val: boolean) {
    includeAtlasLogs = val;
    includeDeviceLogs = val;
    includePipelines = val;
    includeCalibration = val;
    includeOrionState = val;
    includeHardware = val;
  }

  async function runExport() {
    if (exporting || selectedCount === 0) return;
    exporting = true;
    error = "";
    try {
      const arch = await call<{ path: string; bytes: number; files: { name: string }[] }>(
        "support.export_diagnostics",
        {
          id: scopeBoardId || undefined,
          include_atlas_logs: includeAtlasLogs,
          include_device_logs: includeDeviceLogs,
          include_pipelines: includePipelines,
          include_calibration: includeCalibration,
          include_orion_state: includeOrionState,
          include_hardware: includeHardware,
          pipelines_json: includePipelines ? collectLocalSnapshot("pipeline") : undefined,
          calibration_json: includeCalibration ? collectLocalSnapshot("calib") : undefined,
        },
      );
      onexported?.(arch);
      onclose();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      exporting = false;
    }
  }
</script>

{#if open}
  <div
    class="diag-backdrop"
    role="dialog"
    aria-modal="true"
    aria-label="Export Diagnostics Bundle"
    data-diagnostics-modal
    tabindex="-1"
    onclick={(e) => {
      if (e.target === e.currentTarget) onclose();
    }}
    onkeydown={(e) => {
      if (e.key === "Escape") onclose();
    }}
  >
    <div class="diag-card">
      <div class="diag-head">
        <Icon name="bundle" />
        <h3>Export Diagnostics Bundle (.zip)</h3>
        <span class="sp"></span>
        <button type="button" class="diag-close" onclick={onclose} aria-label="Close">×</button>
      </div>

      <div class="diag-body">
        <p class="faint" style="margin:0;font-size:11.5px;line-height:1.45">
          Choose which diagnostic sections to package into a local ZIP archive. Atlas never uploads diagnostics automatically.
        </p>

        {#if boards.length > 0}
          <label class="diag-scope">
            <span class="faint">Scope</span>
            <select class="sel mono" bind:value={scopeBoardId}>
              <option value="">Entire Fleet (all open boards)</option>
              {#each boards as b (b.id)}
                <option value={b.id}>{nameOf(b)}{b.ip ? ` (${b.ip})` : ""}</option>
              {/each}
            </select>
          </label>
        {/if}

        <div class="diag-sec-bar">
          <b>Sections ({selectedCount}/6 selected)</b>
          <span class="sp"></span>
          <button type="button" class="btn sm quiet" onclick={() => setAll(true)}>Select All</button>
          <button type="button" class="btn sm quiet" onclick={() => setAll(false)}>Clear</button>
        </div>

        <div class="diag-grid">
          <label class="diag-opt" class:checked={includeAtlasLogs}>
            <input type="checkbox" bind:checked={includeAtlasLogs} />
            <div>
              <b>Atlas Logs</b>
              <div class="faint">Desktop app logs, call errors &amp; breadcrumbs</div>
            </div>
          </label>
          <label class="diag-opt" class:checked={includeDeviceLogs}>
            <input type="checkbox" bind:checked={includeDeviceLogs} />
            <div>
              <b>Device Logs</b>
              <div class="faint">Board journal, lemnosd &amp; service logs</div>
            </div>
          </label>
          <label class="diag-opt" class:checked={includePipelines}>
            <input type="checkbox" bind:checked={includePipelines} />
            <div>
              <b>Pipelines</b>
              <div class="faint">Vision graphs, node parameters &amp; presets</div>
            </div>
          </label>
          <label class="diag-opt" class:checked={includeCalibration}>
            <input type="checkbox" bind:checked={includeCalibration} />
            <div>
              <b>Calibration</b>
              <div class="faint">Camera intrinsics, distortion &amp; board specs</div>
            </div>
          </label>
          <label class="diag-opt" class:checked={includeOrionState}>
            <input type="checkbox" bind:checked={includeOrionState} />
            <div>
              <b>Orion / Network State</b>
              <div class="faint">Inventory, scan links, jobs, actions &amp; local NT4</div>
            </div>
          </label>
          <label class="diag-opt" class:checked={includeHardware}>
            <input type="checkbox" bind:checked={includeHardware} />
            <div>
              <b>Hardware Inventory</b>
              <div class="faint">Sensors, health status, cameras, ring &amp; slots</div>
            </div>
          </label>
        </div>

        {#if error}
          <Notice tone="err" text={error} ondismiss={() => (error = "")} />
        {/if}
      </div>

      <div class="diag-foot">
        <span class="faint mono" style="font-size:10.5px">Stored locally · {size(0).replace("0 B", "Uncompressed .zip")}</span>
        <span class="sp"></span>
        <button type="button" class="btn sm quiet" onclick={onclose}>Cancel</button>
        <button
          type="button"
          class="btn sm pri"
          data-confirm-export-diag
          disabled={exporting || selectedCount === 0}
          onclick={runExport}
        >
          <Icon name="bundle" />{exporting ? "Building ZIP…" : `Export ${selectedCount} Section${selectedCount === 1 ? "" : "s"}`}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .diag-backdrop {
    position: fixed;
    inset: 0;
    z-index: 9000;
    background: rgba(8, 10, 14, 0.62);
    backdrop-filter: blur(6px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }
  .diag-card {
    width: 100%;
    max-width: 548px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--bg);
    color: var(--fg);
    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.55);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .diag-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 11px 14px;
    border-bottom: 1px solid var(--hairline);
    background: var(--rail);
    color: var(--fg);
  }
  .diag-head h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--fg);
  }
  .diag-close {
    width: 24px;
    height: 24px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    color: var(--fg);
    font-size: 16px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
    transition: background 110ms ease, border-color 110ms ease;
  }
  .diag-close:hover {
    background: var(--glass-hover);
    border-color: var(--accent);
    color: var(--fg);
  }
  .diag-body {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 11px;
    background: var(--bg);
    color: var(--fg);
  }
  .diag-scope {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-size: 11.5px;
    color: var(--fg);
  }
  .diag-sec-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--fg);
  }
  .diag-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
  @media (max-width: 520px) {
    .diag-grid {
      grid-template-columns: 1fr;
    }
  }
  .diag-opt {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 9px 10px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--rail);
    color: var(--fg);
    cursor: pointer;
    font-size: 11.5px;
    transition: border-color 110ms ease, background 110ms ease;
  }
  .diag-opt:hover {
    border-color: var(--glass-border-strong);
  }
  .diag-opt.checked {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .diag-opt input {
    margin-top: 2px;
    accent-color: var(--accent);
  }
  .diag-opt .faint {
    font-size: 10.5px;
    margin-top: 2px;
    line-height: 1.35;
    color: var(--fg-muted);
  }
  .diag-foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    border-top: 1px solid var(--hairline);
    background: var(--rail);
    color: var(--fg);
  }
  .sp {
    flex: 1;
  }
</style>
