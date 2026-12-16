<script lang="ts">
  // Single searchable combobox for Orion Subscribe topics — replaces duplicated <select> + <input>.
  // Filters live Orion channels + common defaults as you type, lets you pick any item or enter a custom topic.
  export type OrionComboOption = {
    topic: string;
    type?: string;
    peer?: string;
    rateHz?: number | null;
    running?: boolean;
  };

  let {
    value,
    options = [],
    placeholder = "Search or enter Orion topic…",
    ariaLabel = "Orion subscribe topic",
    variant = "node",
    testId = "",
    onChange,
  }: {
    value: string;
    options: OrionComboOption[];
    placeholder?: string;
    ariaLabel?: string;
    variant?: "node" | "inspector";
    testId?: string;
    onChange: (nextTopic: string) => void;
  } = $props();

  let open = $state(false);
  let draft = $state("");
  let activeIdx = $state(0);
  let wrapEl = $state<HTMLDivElement | null>(null);
  let inputEl = $state<HTMLInputElement | null>(null);
  const listboxId = $derived(`orion-topic-lb-${testId || "default"}`);

  $effect(() => {
    if (!open) draft = value;
  });

  const filtered = $derived.by(() => {
    const q = draft.trim().toLowerCase();
    // When freshly opened with exact current value, show ALL choices (highlighting current) unless user edits/filters
    if (!q || q === value.trim().toLowerCase()) return options;
    return options.filter(
      (o) =>
        o.topic.toLowerCase().includes(q) ||
        (o.type && o.type.toLowerCase().includes(q)) ||
        (o.peer && o.peer.toLowerCase().includes(q)),
    );
  });

  function commit(next: string) {
    const trimmed = next.trim();
    open = false;
    if (trimmed && trimmed !== value) {
      draft = trimmed;
      onChange(trimmed);
    } else {
      draft = value;
    }
  }

  function handleFocus() {
    draft = value;
    activeIdx = Math.max(
      0,
      options.findIndex((o) => o.topic === value),
    );
    open = true;
  }

  function handleBlur(e: FocusEvent) {
    const nextTarget = e.relatedTarget as Node | null;
    if (nextTarget && wrapEl?.contains(nextTarget)) return;
    commit(draft);
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (!open) open = true;
      else if (filtered.length > 0) activeIdx = (activeIdx + 1) % filtered.length;
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (open && filtered.length > 0) activeIdx = (activeIdx - 1 + filtered.length) % filtered.length;
    } else if (e.key === "Enter") {
      e.preventDefault();
      const picked = open && filtered[activeIdx] && draft.trim() !== value.trim() ? filtered[activeIdx]!.topic : draft;
      commit(picked);
      inputEl?.blur();
    } else if (e.key === "Escape") {
      e.preventDefault();
      draft = value;
      open = false;
      inputEl?.blur();
    }
  }
</script>

<div
  class="orion-combo"
  class:node={variant === "node"}
  class:inspector={variant === "inspector"}
  class:open
  bind:this={wrapEl}
  data-orion-topic-combo={testId || undefined}
>
  <div class="combo-input-row">
    <input
      bind:this={inputEl}
      class="combo-inp mono"
      type="text"
      role="combobox"
      aria-label={ariaLabel}
      aria-controls={listboxId}
      aria-expanded={open}
      aria-autocomplete="list"
      data-orion-topic-input={testId || undefined}
      {placeholder}
      value={open ? draft : value}
      onfocus={handleFocus}
      onblur={handleBlur}
      oninput={(e) => {
        draft = (e.currentTarget as HTMLInputElement).value;
        activeIdx = 0;
        open = true;
      }}
      onkeydown={handleKeydown}
    />
    <button
      type="button"
      class="combo-chev"
      tabindex="-1"
      aria-label="Toggle Orion topic suggestions"
      data-orion-topic-toggle={testId || undefined}
      onpointerdown={(e) => e.preventDefault()}
      onclick={() => {
        if (open) {
          open = false;
        } else {
          draft = value;
          open = true;
          inputEl?.focus();
        }
      }}
    >
      ▾
    </button>
  </div>

  {#if open}
    <div id={listboxId} class="combo-pop mono" role="listbox" data-orion-topic-listbox={testId || undefined}>
      {#each filtered as opt, idx (opt.topic)}
        <button
          type="button"
          class="combo-opt"
          class:active={idx === activeIdx}
          class:current={opt.topic === value}
          role="option"
          aria-selected={opt.topic === value}
          data-orion-topic-option={opt.topic}
          onpointerdown={(e) => {
            e.preventDefault();
            commit(opt.topic);
          }}
        >
          <span class="combo-opt-topic ell" title={opt.topic}>{opt.topic}</span>
          <span class="combo-opt-meta">
            {#if opt.running}<span class="combo-live-dot" title="Live"></span>{/if}
            {#if opt.rateHz && opt.rateHz > 0}<span class="combo-badge hz">{opt.rateHz.toFixed(0)}Hz</span>{/if}
            {#if opt.type && opt.type !== "Any"}<span class="combo-badge">{opt.type}</span>{/if}
            {#if opt.peer && opt.peer !== "local"}<span class="combo-badge peer">{opt.peer}</span>{/if}
          </span>
        </button>
      {:else}
        <button
          type="button"
          class="combo-opt custom"
          onpointerdown={(e) => {
            e.preventDefault();
            commit(draft);
          }}
        >
          <span class="ell">Use custom: <b>{draft.trim()}</b></span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .orion-combo {
    position: relative;
    width: 100%;
    min-width: 0;
  }
  .combo-input-row {
    display: flex;
    align-items: center;
    width: 100%;
    border-radius: 4px;
    border: 1px solid rgba(148, 163, 184, 0.3);
    background: #0c1118;
    overflow: hidden;
  }
  .orion-combo.inspector .combo-input-row {
    background: var(--inset);
    border-color: var(--glass-border);
  }
  .orion-combo.open .combo-input-row {
    border-color: #22d3ee;
    box-shadow: 0 0 0 1px rgba(34, 211, 238, 0.32);
  }
  .combo-inp {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: #e2e8f0;
    font-size: 10px;
    height: 22px;
    padding: 0 5px;
    outline: none;
  }
  .orion-combo.inspector .combo-inp {
    color: var(--fg);
    font-size: 11px;
    height: 26px;
    padding: 0 7px;
  }
  .combo-chev {
    flex: none;
    width: 20px;
    height: 22px;
    border: 0;
    border-left: 1px solid rgba(148, 163, 184, 0.18);
    background: transparent;
    color: #94a3b8;
    font-size: 10px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
  }
  .orion-combo.inspector .combo-chev {
    height: 26px;
    width: 24px;
    color: var(--fg-muted);
  }
  .combo-chev:hover {
    color: #22d3ee;
  }
  .combo-pop {
    position: absolute;
    left: 0;
    right: 0;
    top: calc(100% + 3px);
    z-index: 65;
    max-height: 196px;
    overflow-y: auto;
    border-radius: 6px;
    border: 1px solid rgba(56, 189, 248, 0.42);
    background: #0b1018;
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.65);
    padding: 3px;
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 220px;
  }
  .orion-combo.inspector .combo-pop {
    min-width: 0;
    background: var(--bg);
    border-color: var(--glass-border-strong);
  }
  .combo-opt {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    width: 100%;
    padding: 4px 6px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: #e2e8f0;
    font-size: 10px;
    text-align: left;
    cursor: pointer;
    min-width: 0;
  }
  .orion-combo.inspector .combo-opt {
    color: var(--fg);
    font-size: 10.5px;
    padding: 5px 7px;
  }
  .combo-opt:hover,
  .combo-opt.active {
    background: rgba(6, 182, 212, 0.2);
    color: #ffffff;
  }
  .orion-combo.inspector .combo-opt:hover,
  .orion-combo.inspector .combo-opt.active {
    background: var(--accent-tint);
    color: var(--fg);
  }
  .combo-opt.current {
    font-weight: 700;
  }
  .combo-opt-topic {
    flex: 1;
    min-width: 0;
  }
  .combo-opt-meta {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex: none;
  }
  .combo-live-dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: #10b981;
  }
  .combo-badge {
    font-size: 8.5px;
    padding: 0 4px;
    border-radius: 3px;
    background: rgba(148, 163, 184, 0.16);
    color: #cbd5e1;
    line-height: 14px;
  }
  .combo-badge.hz {
    background: rgba(16, 185, 129, 0.18);
    color: #34d399;
  }
  .combo-badge.peer {
    background: rgba(6, 182, 212, 0.2);
    color: #22d3ee;
  }
</style>
