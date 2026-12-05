<script lang="ts">
  // Shared high-contrast preference toggle controls synced across Settings, 3D Field, Calibration, and Hardware.
  import { prefs, setPref, type FpsCap, type LengthUnit, type Quality3D } from "../stores/prefs.svelte";

  let {
    showUnits = false,
    showQuality = false,
    showFps = false,
    showHz = false,
    compact = false,
  }: {
    showUnits?: boolean;
    showQuality?: boolean;
    showFps?: boolean;
    showHz?: boolean;
    compact?: boolean;
  } = $props();

  const UNITS: { id: LengthUnit; label: string }[] = [
    { id: "mm", label: "mm" },
    { id: "m", label: "m" },
    { id: "in", label: "in" },
  ];
  const QUALITIES: { id: Quality3D; label: string }[] = [
    { id: "low", label: "Low" },
    { id: "medium", label: "Med" },
    { id: "high", label: "High" },
  ];
  const FPS: FpsCap[] = [30, 60, 120];
  const HZ = [10, 20, 30, 60] as const;
</script>

<div class="pref-ctrl" class:compact>
  {#if showUnits}
    <div class="seg hi-seg" role="radiogroup" aria-label="Length unit">
      {#each UNITS as u (u.id)}
        <button
          type="button"
          class:on={prefs.unitLength === u.id}
          data-unit-choice={u.id}
          onclick={() => setPref("unitLength", u.id)}
        >
          {u.label}
        </button>
      {/each}
    </div>
  {/if}

  {#if showQuality}
    <div class="seg hi-seg" role="radiogroup" aria-label="3D quality">
      {#each QUALITIES as q (q.id)}
        <button
          type="button"
          class:on={prefs.quality3d === q.id}
          data-quality-3d={q.id}
          onclick={() => setPref("quality3d", q.id)}
        >
          {q.label}
        </button>
      {/each}
    </div>
  {/if}

  {#if showFps}
    <div class="seg hi-seg" role="radiogroup" aria-label="3D FPS cap">
      {#each FPS as f (f)}
        <button
          type="button"
          class:on={prefs.fpsCap === f}
          data-fps-cap={f}
          onclick={() => setPref("fpsCap", f)}
        >
          {f} fps
        </button>
      {/each}
    </div>
  {/if}

  {#if showHz}
    <div class="seg hi-seg" role="radiogroup" aria-label="Telemetry rate">
      {#each HZ as h (h)}
        <button
          type="button"
          class:on={prefs.telemetryHz === h}
          data-hz-choice={h}
          onclick={() => setPref("telemetryHz", h)}
        >
          {h} Hz
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .pref-ctrl {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .hi-seg {
    background: var(--inset);
    border: 1px solid var(--glass-border-strong);
    padding: 2px;
    border-radius: var(--r);
    display: inline-flex;
    gap: 2px;
  }
  .hi-seg button {
    height: 22px;
    padding: 0 9px;
    border: 1px solid transparent;
    border-radius: var(--r);
    background: transparent;
    color: var(--fg-muted);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    transition: background 100ms ease, color 100ms ease, border-color 100ms ease;
  }
  .compact .hi-seg button {
    height: 20px;
    padding: 0 7px;
    font-size: 10.5px;
  }
  .hi-seg button:hover {
    color: var(--fg);
    background: var(--glass-hover);
  }
  .hi-seg button.on {
    background: var(--accent);
    color: var(--on-accent);
    border-color: var(--accent);
  }
</style>
