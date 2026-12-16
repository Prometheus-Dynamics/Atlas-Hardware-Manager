<script lang="ts">
  // Studio-grade numeric slider control:
  // - Icon + human-friendly label + `?` HelpTip explainer
  // - Click-to-type exact numeric value right on the readout
  // - Visible Min / Max bounds under the slider
  // - Smart dependent disabled state with subtle inline reason
  import { tick } from "svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import HelpTip from "./HelpTip.svelte";

  let {
    label,
    value = $bindable(0),
    min = 0,
    max = 100,
    step = 1,
    unit = "",
    decimals = 0,
    prefix = "",
    icon,
    help = "",
    disabled = false,
    disabledReason = "",
    onchange,
  }: {
    label: string;
    /** Null: the board has not said. The readout is a dash and the track shows no place until a person sets one. */
    value: number | null;
    min?: number;
    max?: number;
    step?: number;
    unit?: string;
    decimals?: number;
    prefix?: string;
    icon?: IconName;
    help?: string;
    disabled?: boolean;
    disabledReason?: string;
    onchange?: (v: number) => void;
  } = $props();

  let editing = $state(false);
  let draft = $state<string | number>("");
  let inputEl = $state<HTMLInputElement | null>(null);

  const pct = $derived(
    value !== null && max > min ? Math.max(0, Math.min(100, ((value - min) / (max - min)) * 100)) : 0,
  );

  function fmt(v: number): string {
    const num = decimals > 0 ? v.toFixed(decimals) : String(Math.round(v));
    const sign = prefix === "+" && v >= 0 ? "+" : prefix && prefix !== "+" ? prefix : "";
    // A multiple is written against its number ("1.50×"), as Atlas writes gains elsewhere.
    return `${sign}${num}${unit === "×" ? "×" : unit ? ` ${unit}` : ""}`;
  }

  function startEdit() {
    if (disabled) return;
    draft = value === null ? "" : decimals > 0 ? value.toFixed(decimals) : String(value);
    editing = true;
    void tick().then(() => {
      inputEl?.focus();
      inputEl?.select();
    });
  }

  function commitEdit() {
    if (!editing) return;
    editing = false;
    // A number field binds a number, not text (`draft.trim` threw here, so a typed value was never sent).
    if (draft === null || String(draft).trim() === "") return;
    const parsed = Number(String(draft).trim());
    if (!Number.isFinite(parsed)) return;
    const clamped = Math.max(min, Math.min(max, parsed));
    const snapped = step > 0 ? Math.round((clamped - min) / step) * step + min : clamped;
    // Snapped to the step and held inside the span: a step from `min` can land past `max` (exposure 9..8099 in
    // steps of 50 snapped 8099 to 8109, a value that hung Raze #2's camera on 2026-12-09).
    const finalVal = Math.max(min, Math.min(max, Number(snapped.toFixed(Math.max(decimals, 4)))));
    value = finalVal;
    onchange?.(finalVal);
  }

  function onSliderInput(e: Event) {
    const next = Number((e.currentTarget as HTMLInputElement).value);
    value = next;
  }

  function onSliderChange(e: Event) {
    const next = Number((e.currentTarget as HTMLInputElement).value);
    value = next;
    onchange?.(next);
  }
</script>

<div class="sc-wrap" class:sc-disabled={disabled} class:sc-unsaid={value === null}>
  <div class="sc-head">
    <span class="sc-lbl">
      {#if icon}<span class="sc-ico"><Icon name={icon} /></span>{/if}
      <span>{label}</span>
      {#if help}<HelpTip text={help} />{/if}
    </span>

    {#if editing}
      <input
        bind:this={inputEl}
        class="sc-edit mono"
        type="number"
        {min}
        {max}
        {step}
        bind:value={draft}
        onblur={commitEdit}
        onkeydown={(e) => {
          if (e.key === "Enter") commitEdit();
          else if (e.key === "Escape") editing = false;
        }}
      />
    {:else}
      <button
        type="button"
        class="sc-val mono"
        {disabled}
        title={disabled ? disabledReason || "Disabled" : "Click to type an exact value"}
        onclick={startEdit}
      >
        {value === null ? "—" : fmt(value)}
      </button>
    {/if}
  </div>

  <div class="sc-track-wrap">
    <input
      class="sc-range"
      type="range"
      aria-label={label}
      {min}
      {max}
      {step}
      {disabled}
      value={value ?? min}
      style="--sc-pct:{pct.toFixed(1)}%"
      oninput={onSliderInput}
      onchange={onSliderChange}
    />
  </div>

  <div class="sc-bounds mono">
    <span>{fmt(min)}</span>
    {#if disabled && disabledReason}
      <span class="sc-reason">{disabledReason}</span>
    {/if}
    <span>{fmt(max)}</span>
  </div>
</div>

<style>
  .sc-wrap {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 4px 0;
  }
  .sc-wrap.sc-disabled {
    opacity: 0.52;
  }
  .sc-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-size: 11.5px;
    color: var(--fg-muted);
  }
  .sc-lbl {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }
  .sc-ico {
    display: inline-flex;
    color: var(--fg-faint);
    opacity: 0.9;
  }
  .sc-val {
    padding: 1px 6px;
    border-radius: 4px;
    border: 1px solid var(--glass-border);
    background: var(--inset);
    color: var(--fg);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
    flex-shrink: 0;
    cursor: text;
    transition: border-color 0.12s, background 0.12s;
  }
  .sc-val:hover:not(:disabled) {
    border-color: var(--accent);
    background: var(--glass-strong);
  }
  .sc-val:focus-visible,
  .sc-range:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .sc-val:disabled {
    cursor: not-allowed;
  }
  .sc-edit {
    width: 78px;
    padding: 1px 5px;
    border-radius: 4px;
    border: 1px solid var(--accent);
    background: var(--bg);
    color: var(--fg);
    font-size: 11px;
    text-align: right;
    outline: none;
  }
  .sc-track-wrap {
    display: flex;
    align-items: center;
    height: 16px;
  }
  .sc-range {
    width: 100%;
    height: 5px;
    border-radius: 99px;
    appearance: none;
    background: linear-gradient(
      to right,
      var(--accent) 0%,
      var(--accent) var(--sc-pct),
      var(--glass-border-strong) var(--sc-pct),
      var(--glass-border-strong) 100%
    );
    cursor: pointer;
  }
  .sc-range:disabled {
    cursor: not-allowed;
    background: var(--glass-border);
  }
  .sc-range::-webkit-slider-thumb {
    appearance: none;
    width: 13px;
    height: 13px;
    border-radius: 50%;
    background: var(--fg);
    border: 2px solid var(--accent);
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.55);
  }
  .sc-unsaid .sc-range:not(:hover, :focus)::-webkit-slider-thumb {
    opacity: 0;
  }
  .sc-range:disabled::-webkit-slider-thumb {
    border-color: var(--fg-faint);
    background: var(--fg-faint);
  }
  .sc-bounds {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 6px;
    font-size: 9.5px;
    color: var(--fg-faint);
  }
  .sc-reason {
    font-family: inherit;
    font-style: italic;
    color: var(--warn);
    text-align: center;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
