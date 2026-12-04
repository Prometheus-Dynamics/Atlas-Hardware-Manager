<script lang="ts">
  // Unified Mission Control navigation rail: Fleet overview, Controllers, Boards & Sensors,
  // Bootloader Devices, Offline, Disks, and Tools (Atlas Logs + Settings).
  // Standalone Flash & Update is removed from Tools — users flash from inside a device or by
  // selecting a Bootloader entry directly.
  import Icon from "../ui/Icon.svelte";
  import { HAS_DESKTOP_TOOLS, IS_WEB_MODE } from "../api/mode";
  import { app, inventory } from "../stores/app.svelte";
  import { href, route } from "../stores/route.svelte";
  import { nameOf, pageOf, stateOf } from "../devices/state";
  import { customColorOf } from "../devices/prefs.svelte";
  import { tree } from "../devices/tree";

  const groups = $derived(tree(inventory()));
  const shortVersion = $derived(app.version.split("+")[0] ?? "");
  const totalVisible = $derived(
    groups.controllers.length +
      groups.boards.length +
      (HAS_DESKTOP_TOOLS ? groups.bootloaders.length + groups.disks.length : 0) +
      groups.offline.length,
  );
  const on = (page: string, arg = "") => route.page === page && (arg === "" || route.arg === arg);
</script>

<aside class="side">
  <div class="brand">
    <span class="dot acc"></span>
    <b>Atlas</b>
    {#if IS_WEB_MODE}
      <span class="web-pill" title="Connected directly to on-board web server">On-Board Web</span>
    {:else}
      <span class="ell">{shortVersion}</span>
    {/if}
  </div>

  <div class="rows" style="flex:0 1 auto" data-tree>
    <div class="sec up">Devices</div>
    <a class="nav" class:on={route.page === "devices"} href={href("devices")} style="--d:0">
      <Icon name="chip" /><span class="t">All devices</span>
      {#if app.ready && totalVisible > 0}<span class="meta num">{totalVisible}</span>{/if}
    </a>
    {#if !app.ready}
      {#each [70, 52] as width (width)}
        <div style="height:26px;display:flex;align-items:center;padding:0 12px 0 26px" data-loading>
          <div class="ph-skel" style="width:{width}%"></div>
        </div>
      {/each}
    {:else if totalVisible === 0}
      <a class="nav off" href={href("devices")} style="--d:1"><span class="t">No devices yet</span></a>
    {/if}

    {#if groups.controllers.length > 0}
      <div class="sec up">Controllers</div>
      {#each groups.controllers as device (device.id)}
        {@const state = stateOf(device)}
        {@const ccol = customColorOf(device.id)}
        <a class="nav" class:on={on("systemcore", device.id)} href={href("systemcore", device.id)} style="--d:1">
          <span class="dot {state.dot}" style={ccol ? `box-shadow:0 0 0 2px ${ccol}` : ""}></span><span class="t">{nameOf(device)}</span>
        </a>
      {/each}
    {/if}

    {#if groups.boards.length > 0}
      <div class="sec up">Boards &amp; Sensors</div>
      {#each groups.boards as device (device.id)}
        {@const state = stateOf(device)}
        {@const ccol = customColorOf(device.id)}
        <a class="nav" class:on={on(pageOf(device), device.id)} href={href(pageOf(device), device.id)} style="--d:1">
          <span class="dot {state.dot}" style={ccol ? `box-shadow:0 0 0 2px ${ccol}` : ""}></span><span class="t">{nameOf(device)}</span>
        </a>
      {/each}
    {/if}

    {#if HAS_DESKTOP_TOOLS && groups.bootloaders.length > 0}
      <div class="sec up">Bootloaders</div>
      {#each groups.bootloaders as device (device.id)}
        <a class="nav" class:on={on("flash", device.id)} href={href("flash", device.id)} style="--d:1">
          <span class="dot acc"></span><span class="t">{nameOf(device)}</span>
        </a>
      {/each}
    {/if}

    {#if groups.offline.length > 0}
      <div class="sec up">Offline</div>
      {#each groups.offline as device (device.id)}
        <a class="nav off" class:on={on(pageOf(device), device.id)} href={href(pageOf(device), device.id)} style="--d:1">
          <span class="dot off"></span><span class="t">{nameOf(device)}</span>
        </a>
      {/each}
    {/if}

    {#if HAS_DESKTOP_TOOLS && groups.disks.length > 0}
      <div class="sec up">Disks</div>
      {#each groups.disks as device (device.id)}
        <a class="nav" class:on={on("disk", device.id)} href={href("disk", device.id)} style="--d:1">
          <span class="dot info"></span><span class="t">{nameOf(device)}</span>
        </a>
      {/each}
    {/if}
  </div>

  <div class="sec up">Tools</div>
  <a class="nav" class:on={route.page === "dashboard"} href={href("dashboard")} style="--d:0">
    <Icon name="grid" /><span class="t">Telemetry Grid</span>
  </a>
  <a class="nav" class:on={route.page === "color"} href={href("color")} style="--d:0">
    <Icon name="palette" /><span class="t">Color Calibration</span>
  </a>
  <a class="nav" class:on={route.page === "logs"} href={href("logs")} style="--d:0">
    <Icon name="log" /><span class="t">Atlas Logs</span>
  </a>
  <a class="nav" class:on={route.page === "settings"} href={href("settings")} style="--d:0">
    <Icon name="gear" /><span class="t">Settings</span>
  </a>
</aside>

<style>
  .web-pill {
    margin-left: auto;
    padding: 1px 6px;
    border-radius: 99px;
    border: 1px solid var(--glass-border-strong);
    background: var(--accent-tint);
    color: var(--accent-text);
    font-size: 9.5px;
    font-weight: 600;
    letter-spacing: 0.02em;
    white-space: nowrap;
  }
</style>
