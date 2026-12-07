<script lang="ts">
  // Unified shell: Sidebar + active screen, or solo full-viewport popped-out Terminal window.
  import Sidebar from "./lib/shell/Sidebar.svelte";
  import Devices from "./lib/devices/Devices.svelte";
  import Board from "./lib/board/Board.svelte";
  import CommandPalette from "./lib/shell/CommandPalette.svelte";
  import Lazy from "./lib/ui/Lazy.svelte";
  import { IS_WEB_MODE } from "./lib/api/mode";
  import { app, inventory } from "./lib/stores/app.svelte";
  import { go, route } from "./lib/stores/route.svelte";

  const loadElastic = () => import("./lib/dashboard/ElasticDashboard.svelte");
  const loadColor = () => import("./lib/vision/ColorCalibration.svelte");
  const loadLedStudio = () => import("./lib/led/LedStudio.svelte");
  const loadFlash = () => import("./lib/flash/Flash.svelte");
  const loadDisk = () => import("./lib/flash/Disk.svelte");
  const loadSystemcore = () => import("./lib/robot/Systemcore.svelte");
  const loadAppLogs = () => import("./lib/settings/AppLogs.svelte");
  const loadSettings = () => import("./lib/settings/Settings.svelte");
  const loadTerminalWin = () => import("./lib/board/TerminalWindow.svelte");
  const loadStreamWin = () => import("./lib/vision/StreamWindow.svelte");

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
    {#key route.arg}<Lazy load={loadTerminalWin} id={route.arg} />{/key}
  </div>
{:else if route.page === "stream"}
  <div class="app solo">
    {#key route.arg}<Lazy load={loadStreamWin} arg={route.arg} />{/key}
  </div>
{:else if route.page === "dashboard-win"}
  <div class="app solo">
    <Lazy load={loadElastic} solo={true} />
  </div>
{:else}
  <div class="app">
    <Sidebar />
    {#if route.page === "devices"}
      <Devices />
    {:else if route.page === "dashboard"}
      <Lazy load={loadElastic} />
    {:else if route.page === "color"}
      <Lazy load={loadColor} />
    {:else if route.page === "leds"}
      <Lazy load={loadLedStudio} boardId={route.arg} />
    {:else if route.page === "board"}
      {#key route.arg}<Board id={route.arg} />{/key}
    {:else if route.page === "flash"}
      <Lazy load={loadFlash} id={route.arg} />
    {:else if route.page === "disk"}
      <Lazy load={loadDisk} id={route.arg} />
    {:else if route.page === "systemcore"}
      {#key route.arg}<Lazy load={loadSystemcore} id={route.arg} />{/key}
    {:else if route.page === "logs"}
      <Lazy load={loadAppLogs} />
    {:else}
      <Lazy load={loadSettings} />
    {/if}
  </div>
  <CommandPalette />
{/if}
