<script lang="ts">
  // Subtle self-documenting `?` badge with crisp hover/focus popover explanation.
  let { text, align = "right" }: { text: string; align?: "left" | "right" | "center" } = $props();
  let open = $state(false);
</script>

<span
  class="ht-wrap"
  role="group"
  onmouseenter={() => (open = true)}
  onmouseleave={() => (open = false)}
>
  <button
    type="button"
    class="ht-btn"
    aria-label={text}
    title={text}
    onfocus={() => (open = true)}
    onblur={() => (open = false)}
    onclick={(e) => {
      e.stopPropagation();
      open = !open;
    }}
  >?</button>
  {#if open}
    <span class="ht-pop {align}" role="tooltip">{text}</span>
  {/if}
</span>

<style>
  .ht-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
    vertical-align: middle;
  }
  .ht-btn {
    width: 15px;
    height: 15px;
    border-radius: 50%;
    border: 1px solid var(--glass-border-strong);
    background: var(--inset);
    color: var(--fg-muted);
    font-size: 9.5px;
    font-weight: 700;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: help;
    padding: 0;
    transition: border-color 0.12s, color 0.12s;
  }
  .ht-btn:hover,
  .ht-btn:focus-visible {
    border-color: var(--accent);
    color: var(--fg);
    outline: none;
  }
  .ht-pop {
    position: absolute;
    bottom: calc(100% + 6px);
    z-index: 60;
    width: 215px;
    padding: 7px 9px;
    border-radius: 6px;
    background: var(--glass-strong);
    border: 1px solid var(--glass-border-strong);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.55);
    color: var(--fg);
    font-size: 11px;
    font-weight: 400;
    line-height: 1.4;
    text-transform: none;
    letter-spacing: 0;
    pointer-events: none;
    white-space: normal;
  }
  .ht-pop.right {
    right: -4px;
  }
  .ht-pop.left {
    left: -4px;
  }
  .ht-pop.center {
    left: 50%;
    transform: translateX(-50%);
  }
</style>
