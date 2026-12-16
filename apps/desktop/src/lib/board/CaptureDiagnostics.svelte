<script lang="ts">
  // The board's diagnostics capture as one action: capture on the board, fetch, check every file against its
  // manifest, save where the person picks (src-tauri/src/diagnostics.rs). Placed first on every line that offers a
  // restart, so the state is taken before a restart clears it. The outcome is CaptureOutcome.svelte's.
  import Icon from "../ui/Icon.svelte";
  import { call } from "../api/client";
  import { logUiError } from "../stores/app.svelte";
  import { RUNNING, captureSaid } from "./diagnostics";

  let {
    boardId,
    disabled = false,
    menu = false,
    onstart,
  }: { boardId: string; disabled?: boolean; menu?: boolean; onstart?: () => void } = $props();

  const said = $derived(captureSaid(boardId));
  const running = $derived(!!said && RUNNING.includes(said.phase));

  function capture() {
    if (running) return;
    onstart?.();
    call("board.diagnostics.capture", { id: boardId }).catch((e) => logUiError("diagnostics capture", e));
  }
</script>

<button
  type="button"
  class={menu ? "ws-sys-item" : "btn sm"}
  role={menu ? "menuitem" : undefined}
  data-capture-diagnostics
  disabled={disabled || running}
  onclick={capture}
>
  <Icon name="bundle" />{#if menu}<span>{running ? "Capturing…" : "Capture Diagnostics"}</span>{:else}{running ? "Capturing…" : "Capture Diagnostics"}{/if}
</button>

<style>
  .ws-sys-item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 27px;
    padding: 0 9px;
    border: 1px solid transparent;
    border-radius: 4px;
    background: transparent;
    color: var(--fg-muted);
    font: inherit;
    font-size: 11.5px;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    transition: background 110ms ease, color 110ms ease, border-color 110ms ease;
  }
  .ws-sys-item:hover:not(:disabled) {
    color: var(--fg);
    background: var(--glass-hover);
  }
  .ws-sys-item:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
