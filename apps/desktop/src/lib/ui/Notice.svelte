<script lang="ts">
  // Reusable dismissible inline status/error/warning banner.
  // `tone="ok"` notices with `dismissible && ondismiss` auto-dismiss after 4s (paused on hover)
  // unless `autoDismissMs={0}` is explicitly passed.
  import Icon from "./Icon.svelte";

  let {
    tone = "info",
    text = "",
    spinning = false,
    dismissible = true,
    autoDismissMs,
    ondismiss,
    style = "",
  }: {
    tone?: "ok" | "warn" | "err" | "info";
    text: string;
    spinning?: boolean;
    dismissible?: boolean;
    autoDismissMs?: number;
    ondismiss?: () => void;
    style?: string;
  } = $props();

  let hovered = $state(false);
  const effectiveAutoDismissMs = $derived(
    autoDismissMs !== undefined
      ? autoDismissMs
      : tone === "ok" && dismissible && Boolean(ondismiss)
        ? 4000
        : 0,
  );

  $effect(() => {
    const ms = effectiveAutoDismissMs;
    const cb = ondismiss;
    void text;
    if (!dismissible || !cb || ms <= 0 || hovered) return;
    const timer = setTimeout(() => {
      cb();
    }, ms);
    return () => clearTimeout(timer);
  });
</script>

<div
  class="note {tone} notice-row"
  {style}
  role={tone === "err" ? "alert" : "status"}
  onmouseenter={() => (hovered = true)}
  onmouseleave={() => (hovered = false)}
>
  {#if spinning}<span class="dot spin"></span>{/if}
  <span class="notice-body">{text}</span>
  {#if dismissible && ondismiss}
    <button
      type="button"
      class="notice-close"
      aria-label="Dismiss message"
      title="Dismiss"
      onclick={ondismiss}
    >
      <Icon name="x" />
    </button>
  {/if}
</div>

<style>
  .notice-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .notice-body {
    flex: 1;
    min-width: 0;
    word-break: break-word;
    /* A message of several lines (a board's diagnostics, one a line) keeps its lines. */
    white-space: pre-line;
  }
  .notice-close {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: inherit;
    opacity: 0.72;
    cursor: pointer;
  }
  .notice-close:hover {
    opacity: 1;
    background: var(--glass-hover);
  }
</style>
