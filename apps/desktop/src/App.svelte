<script lang="ts">
  // Unified shell: Frameless desktop TitleBar (desktop only) + Sidebar + active screen,
  // or solo full-viewport popped-out Terminal / Stream / Telemetry Grid window.
  import { onMount } from "svelte";
  import TitleBar from "./lib/shell/TitleBar.svelte";
  import Sidebar from "./lib/shell/Sidebar.svelte";
  import Devices from "./lib/devices/Devices.svelte";
  import Lazy from "./lib/ui/Lazy.svelte";
  import { IS_WEB_MODE } from "./lib/api/mode";
  import { app, inventory, topic } from "./lib/stores/app.svelte";
  import Notice from "./lib/ui/Notice.svelte";
  import { go, route } from "./lib/stores/route.svelte";
  import { nameOf } from "./lib/devices/state";
  import { sidebarState } from "./lib/shell/sidebarState.svelte";
  import { VIRTUAL_CAMERA_ENABLED } from "./lib/stores/features";

  /** What the core found opening the saved files (topic `app.notices`); each line goes when dismissed. */
  const startNotices = $derived(topic<string[]>("app.notices") ?? []);
  let dismissedNotices = $state<string[]>([]);

  const loadBoard = () => import("./lib/board/Board.svelte");
  const loadPalette = () => import("./lib/shell/CommandPalette.svelte");
  const loadElastic = () => import("./lib/dashboard/ElasticDashboard.svelte");
  const loadColor = () => import("./lib/vision/ColorCalibration.svelte");
  const loadVirtualCamera = () => import("./lib/vision/VirtualCameraStudio.svelte");
  const loadLedStudio = () => import("./lib/led/LedStudio.svelte");
  const loadDocs = () => import("./lib/docs/DocsPage.svelte");
  const loadFlash = () => import("./lib/flash/Flash.svelte");
  const loadDisk = () => import("./lib/flash/Disk.svelte");
  const loadSystemcore = () => import("./lib/robot/Systemcore.svelte");
  const loadAppLogs = () => import("./lib/settings/AppLogs.svelte");
  const loadSettings = () => import("./lib/settings/Settings.svelte");
  const loadTerminalWin = () => import("./lib/board/TerminalWindow.svelte");
  const loadStreamWin = () => import("./lib/vision/StreamWindow.svelte");

  let paletteMounted = $state(false);
  onMount(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k" && !paletteMounted) {
        e.preventDefault();
        paletteMounted = true;
      }
    };
    const onOpen = () => {
      if (!paletteMounted) paletteMounted = true;
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("atlas:open-palette", onOpen);
    // Warm the Board chunk lazily after first paint so opening a board feels instant without slowing cold start.
    const idle =
      typeof requestIdleCallback === "function"
        ? requestIdleCallback(() => void loadBoard(), { timeout: 1500 })
        : window.setTimeout(() => void loadBoard(), 600);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("atlas:open-palette", onOpen);
      if (typeof cancelIdleCallback === "function" && typeof idle === "number") {
        cancelIdleCallback(idle);
      } else if (typeof idle === "number") {
        clearTimeout(idle);
      }
    };
  });

  const soloTitle = $derived.by(() => {
    if (route.page === "dashboard-win") return "Telemetry Grid";
    if (route.page === "terminal") {
      const dev = inventory().devices.find((d) => d.id === route.arg);
      return `Terminal · ${dev ? nameOf(dev) : route.arg || "Board"}`;
    }
    if (route.page === "stream") {
      return `Camera Stream · ${route.arg || "Live"}`;
    }
    return "Atlas";
  });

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
  $effect(() => {
    if (!VIRTUAL_CAMERA_ENABLED && route.page === "virtual") {
      go("devices");
    }
  });
</script>

<div class="shell-root" class:desk={!IS_WEB_MODE}>
  {#if route.page === "terminal"}
    {#if !IS_WEB_MODE}<TitleBar solo={true} title={soloTitle} />{/if}
    <div class="app solo">
      {#key route.arg}<Lazy load={loadTerminalWin} id={route.arg} />{/key}
    </div>
  {:else if route.page === "stream"}
    {#if !IS_WEB_MODE}<TitleBar solo={true} title={soloTitle} />{/if}
    <div class="app solo">
      {#key route.arg}<Lazy load={loadStreamWin} arg={route.arg} />{/key}
    </div>
  {:else if route.page === "dashboard-win"}
    {#if !IS_WEB_MODE}<TitleBar solo={true} title={soloTitle} />{/if}
    <div class="app solo">
      <Lazy load={loadElastic} solo={true} />
    </div>
  {:else}
    {#if !IS_WEB_MODE}<TitleBar />{/if}
    <!-- What opening the saved files found (settings or device list from another build of Atlas), said once. -->
    {#each startNotices.filter((line) => !dismissedNotices.includes(line)) as line (line)}
      <div data-app-notice>
        <Notice tone="info" text={line} style="margin:4px 8px 0" ondismiss={() => (dismissedNotices = [...dismissedNotices, line])} />
      </div>
    {/each}
    <div class="app" class:side-collapsed={sidebarState.collapsed}>
      <Sidebar />
      {#if route.page === "devices"}
        <Devices />
      {:else if route.page === "dashboard"}
        <Lazy load={loadElastic} />
      {:else if route.page === "color"}
        <Lazy load={loadColor} />
      {:else if route.page === "virtual" && VIRTUAL_CAMERA_ENABLED}
        <Lazy load={loadVirtualCamera} />
      {:else if route.page === "virtual"}
        <Devices />
      {:else if route.page === "leds"}
        <Lazy load={loadLedStudio} boardId={route.arg} />
      {:else if route.page === "docs"}
        <Lazy load={loadDocs} />
      {:else if route.page === "board"}
        {#key route.arg}<Lazy load={loadBoard} id={route.arg} />{/key}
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
    {#if paletteMounted}
      <Lazy load={loadPalette} initialOpen={true} />
    {/if}
  {/if}
</div>

<style>
  .shell-root {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100vh;
    height: 100dvh;
    min-height: 0;
    overflow: hidden;
  }
  .shell-root.desk {
    border: 1px solid var(--glass-border-strong);
  }
  :global(html.atlas-maximized) .shell-root.desk {
    border-color: transparent;
    border-width: 0;
  }
  .shell-root :global(.app) {
    flex: 1 1 0%;
    min-height: 0;
    height: auto;
  }
  .shell-root :global(.app.side-collapsed) {
    grid-template-columns: 72px minmax(0, 1fr);
  }
</style>
