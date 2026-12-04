<script lang="ts">
  // Unified navigation rail: All devices, Controllers, Boards, Offline, Disks, and Tools.
  // No Robot wrapper section — every device is first-class and capability-driven.
  import Icon from "../ui/Icon.svelte";
  import { app, inventory } from "../stores/app.svelte";
  import { href, route } from "../stores/route.svelte";
  import { nameOf, pageOf, stateOf } from "../devices/state";
  import { tree } from "../devices/tree";

  const groups = $derived(tree(inventory()));
  const shortVersion = $derived(app.version.split("+")[0] ?? "");
  const totalVisible = $derived(
    groups.controllers.length + groups.boards.length + groups.disks.length + groups.offline.length,
  );
  const on = (page: string, arg = "") => page !== "flash" && route.page === page && (arg === "" || route.arg === arg);
</script>

<aside class="side">
  <div class="brand">
    <span class="dot acc"></span>
    <b>Atlas</b>
    <span class="ell">{shortVersion}</span>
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
        <a class="nav" class:on={on("systemcore", device.id)} href={href("systemcore", device.id)} style="--d:1">
          <span class="dot {state.dot}"></span><span class="t">{nameOf(device)}</span>
        </a>
      {/each}
    {/if}

    {#each groups.boards as device (device.id)}
      {@const state = stateOf(device)}
      <a class="nav" class:on={on(pageOf(device), device.id)} href={href(pageOf(device), device.id)} style="--d:1">
        <span class="dot {state.dot}"></span><span class="t">{nameOf(device)}</span>
      </a>
    {/each}

    {#if groups.offline.length > 0}
      <div class="sec up">Offline</div>
      {#each groups.offline as device (device.id)}
        <a class="nav off" class:on={on(pageOf(device), device.id)} href={href(pageOf(device), device.id)} style="--d:1">
          <span class="dot off"></span><span class="t">{nameOf(device)}</span>
        </a>
      {/each}
    {/if}

    {#if groups.disks.length > 0}
      <div class="sec up">Disks</div>
      {#each groups.disks as device (device.id)}
        <a class="nav" class:on={on("disk", device.id)} href={href("disk", device.id)} style="--d:1">
          <span class="dot info"></span><span class="t">{nameOf(device)}</span>
        </a>
      {/each}
    {/if}
  </div>

  <div class="sec up">Tools</div>
  <a class="nav" class:on={route.page === "flash"} href={href("flash")} style="--d:0">
    <Icon name="bolt" /><span class="t">Flash &amp; Update</span>
  </a>
  <a class="nav" class:on={route.page === "settings"} href={href("settings")} style="--d:0">
    <Icon name="gear" /><span class="t">Settings</span>
  </a>
</aside>
