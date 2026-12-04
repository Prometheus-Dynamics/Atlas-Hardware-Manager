<script lang="ts">
  // Unified shell: Sidebar + active screen, or solo full-viewport popped-out Terminal window.
  import Sidebar from "./lib/shell/Sidebar.svelte";
  import Devices from "./lib/devices/Devices.svelte";
  import ElasticDashboard from "./lib/dashboard/ElasticDashboard.svelte";
  import ColorCalibration from "./lib/vision/ColorCalibration.svelte";
  import Board from "./lib/board/Board.svelte";
  import Flash from "./lib/flash/Flash.svelte";
  import Disk from "./lib/flash/Disk.svelte";
  import Mcu from "./lib/mcu/Mcu.svelte";
  import Systemcore from "./lib/robot/Systemcore.svelte";
  import AppLogs from "./lib/settings/AppLogs.svelte";
  import Settings from "./lib/settings/Settings.svelte";
  import TerminalWindow from "./lib/board/TerminalWindow.svelte";
  import StreamWindow from "./lib/vision/StreamWindow.svelte";
  import CommandPalette from "./lib/shell/CommandPalette.svelte";
  import { IS_WEB_MODE } from "./lib/api/mode";
  import { app, inventory } from "./lib/stores/app.svelte";
  import { go, route } from "./lib/stores/route.svelte";

  // Adaptive On-Board Web Mode (`dist-web/` on :5800):
  // - Single standalone board (1 board, no peer fleet): auto-open straight into its Board Cockpit.
  // - Multi-device Fleet Hub (2+ devices / controllers): land on All Devices so the full fleet is visible.
  let webAutoOpened = $state(false);
  $effect(() => {
    if (!IS_WEB_MODE || webAutoOpened || !app.ready) return;
    const h = location.hash;
    const atDefaultLanding = route.page === "devices" && (h === "" || h === "#" || h === "#/" || h === "#/devices");
    if (!atDefaultLanding) {
      webAutoOpened = true;
      return;
    }
    const devices = inventory().devices;
    const onlineBoards = devices.filter(
      (d) => d.presence === "online" && d.identity.state === "running" && d.role !== "controller",
    );
    const nonTools = devices.filter(
      (d) => d.identity.state !== "boot-rom" && d.identity.state !== "removable-disk",
    );
    if (nonTools.length === 1 && onlineBoards.length === 1) {
      webAutoOpened = true;
      go("board", onlineBoards[0]!.id, "overview");
    }
  });
</script>

{#if route.page === "terminal"}
  <div class="app solo">
    {#key route.arg}<TerminalWindow id={route.arg} />{/key}
  </div>
{:else if route.page === "stream"}
  <div class="app solo">
    {#key route.arg}<StreamWindow arg={route.arg} />{/key}
  </div>
{:else if route.page === "dashboard-win"}
  <div class="app solo">
    <ElasticDashboard solo={true} />
  </div>
{:else}
  <div class="app">
    <Sidebar />
    {#if route.page === "devices"}
      <Devices />
    {:else if route.page === "dashboard"}
      <ElasticDashboard />
    {:else if route.page === "color"}
      <ColorCalibration />
    {:else if route.page === "board"}
      {#key route.arg}<Board id={route.arg} />{/key}
    {:else if route.page === "flash"}
      <Flash id={route.arg} />
    {:else if route.page === "disk"}
      <Disk id={route.arg} />
    {:else if route.page === "mcu"}
      {#key route.arg}<Mcu id={route.arg} />{/key}
    {:else if route.page === "systemcore"}
      {#key route.arg}<Systemcore id={route.arg} />{/key}
    {:else if route.page === "logs"}
      <AppLogs />
    {:else}
      <Settings />
    {/if}
  </div>
  <CommandPalette />
{/if}
