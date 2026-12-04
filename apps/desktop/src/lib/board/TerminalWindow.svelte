<script lang="ts">
  // Standalone popped-out terminal window rendered at `#/terminal/<id>` (without the sidebar).
  // Waits for the initial Atlas snapshot (`app.ready`) so it never falsely claims the board is
  // offline while connecting to the core IPC channel.
  import TerminalPane from "./TerminalPane.svelte";
  import { call } from "../api/client";
  import { app, inventory } from "../stores/app.svelte";
  import { nameOf } from "../devices/state";

  let { id }: { id: string } = $props();

  const device = $derived(inventory().devices.find((d) => d.id === id));
  const online = $derived(device?.presence === "online");
  const title = $derived(device ? nameOf(device) : id);

  // Keep the board session alive while the popped-out terminal window is open.
  $effect(() => {
    const open = id;
    if (!app.ready || !device) return;
    const ask = () => void call("board.open", { id: open }).catch(() => {});
    ask();
    const timer = setInterval(ask, 4000);
    return () => {
      clearInterval(timer);
      void call("board.close", { id: open }).catch(() => {});
    };
  });
</script>

<div class="solo-term" data-terminal-window>
  {#if !app.ready}
    <div class="empty-box" style="margin:auto">
      <div><span class="dot spin" style="margin-right:6px"></span>Connecting to Atlas core for {id}…</div>
    </div>
  {:else}
    <TerminalPane {id} boardName={title} {online} allowPopout={false} autoOpen={true} />
  {/if}
</div>

<style>
  .solo-term {
    height: 100vh;
    width: 100%;
    display: flex;
    flex-direction: column;
    background: var(--inset);
  }
</style>
