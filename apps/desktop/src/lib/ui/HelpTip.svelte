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
    border: 1px solid var(--border);
    background: var(--inset);
    color: var(--ink-3);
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
    color: var(--ink);
    outline: none;
  }
  .ht-pop {
    position: absolute;
    bottom: calc(100% + 6px);
    z-index: 60;
    width: 215px;
    padding: 7px 9px;
    border-radius: var(--r);
    background: var(--surface);
    border: 1px solid var(--border-2);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.48);
    color: var(--ink);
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
