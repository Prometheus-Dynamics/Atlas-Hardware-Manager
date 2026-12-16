<script lang="ts">
  // Subtle self-documenting `?` badge with fixed viewport-clamped popover that never clips
  // inside scroll containers or `overflow: hidden` panels.
  let { text, align = "right" }: { text: string; align?: "left" | "right" | "center" } = $props();
  let open = $state(false);
  let btnEl = $state<HTMLButtonElement | null>(null);
  let popStyle = $state("");

  function computePosition() {
    if (!btnEl || typeof window === "undefined") return;
    const rect = btnEl.getBoundingClientRect();
    const popW = 230;
    const margin = 10;
    let left: number;
    if (align === "left") {
      left = rect.left;
    } else if (align === "center") {
      left = rect.left + rect.width / 2 - popW / 2;
    } else {
      left = rect.right - popW;
    }
    left = Math.max(margin, Math.min(window.innerWidth - popW - margin, left));

    // Prefer above the trigger; auto-flip below when near the top of the viewport.
    const above = rect.top > 96;
    if (above) {
      const bottom = Math.max(margin, window.innerHeight - rect.top + 6);
      popStyle = `left:${Math.round(left)}px;bottom:${Math.round(bottom)}px;top:auto`;
    } else {
      const top = Math.min(window.innerHeight - 60, rect.bottom + 6);
      popStyle = `left:${Math.round(left)}px;top:${Math.round(top)}px;bottom:auto`;
    }
  }

  function show() {
    computePosition();
    open = true;
  }

  function hide() {
    open = false;
  }

  function toggle(e: MouseEvent) {
    e.stopPropagation();
    if (open) {
      open = false;
    } else {
      computePosition();
      open = true;
    }
  }

  // Close popover on scroll or Escape so fixed tooltips never drift away from their trigger.
  $effect(() => {
    if (!open || typeof window === "undefined") return;
    const onScroll = () => (open = false);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") open = false;
    };
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", onScroll);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", onScroll);
      window.removeEventListener("keydown", onKey);
    };
  });
</script>

<span
  class="ht-wrap"
  role="group"
  onmouseenter={show}
  onmouseleave={hide}
>
  <button
    bind:this={btnEl}
    type="button"
    class="ht-btn"
    aria-label={text}
    aria-expanded={open}
    onfocus={show}
    onblur={hide}
    onclick={toggle}
  >?</button>
  {#if open}
    <span class="ht-pop" style={popStyle} role="tooltip" data-helptip-open>{text}</span>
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
    transition: border-color 0.12s, color 0.12s, background 0.12s;
  }
  .ht-btn:hover,
  .ht-btn:focus-visible {
    border-color: var(--accent);
    color: var(--fg);
    background: var(--accent-soft);
    outline: none;
  }
  .ht-pop {
    position: fixed;
    z-index: 9999;
    width: 230px;
    padding: 8px 10px;
    border-radius: var(--r);
    background: var(--glass-strong);
    border: 1px solid var(--glass-border-strong);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.62);
    color: var(--fg);
    font-size: 11px;
    font-weight: 400;
    line-height: 1.42;
    text-transform: none;
    letter-spacing: 0;
    pointer-events: none;
    white-space: normal;
    backdrop-filter: blur(16px);
  }
</style>
