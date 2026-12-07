<script lang="ts">
  // Unified Mission Control navigation rail: Fleet overview, Controllers, Boards & Sensors,
  // Bootloader Devices, Offline, Disks, and Tools (Atlas Logs + Settings).
  // Standalone Flash & Update is removed from Tools — users flash from inside a device or by
  // selecting a Bootloader entry directly.
  import Icon, { type IconName } from "../ui/Icon.svelte";
  import { HAS_DESKTOP_TOOLS, IS_WEB_MODE } from "../api/mode";
  import { app, inventory, topic } from "../stores/app.svelte";
  import { href, route } from "../stores/route.svelte";
  import { nameOf, pageOf, stateOf } from "../devices/state";
  import { customColorOf } from "../devices/prefs.svelte";
  import { tree } from "../devices/tree";
  import type { BoardView } from "../board/types";
  import { sidebarState, toggleSidebar } from "./sidebarState.svelte";

  const groups = $derived(tree(inventory()));
  const totalVisible = $derived(
    groups.controllers.length +
      groups.boards.length +
      (HAS_DESKTOP_TOOLS ? groups.bootloaders.length + groups.disks.length : 0) +
      groups.offline.length,
  );
  const fleetCount = $derived(
    groups.controllers.length + groups.boards.length + groups.offline.length,
  );
  // Adaptive On-Board Web Mode:
  // - Single standalone board (`fleetCount === 1` and it's a running board): focused Single-Device Cockpit
  //   with direct board sections in the sidebar (no duplicated 11-tab bar on the board page).
  // - Multi-device fleet (`fleetCount >= 2` or controllers present): full Atlas Fleet Hub sidebar.
  const soloBoard = $derived(
    IS_WEB_MODE &&
      groups.controllers.length === 0 &&
      groups.offline.length === 0 &&
      groups.boards.length === 1 &&
      pageOf(groups.boards[0]!) === "board"
      ? groups.boards[0]!
      : null,
  );
  const soloView = $derived(soloBoard ? topic<BoardView>(`board:${soloBoard.id}`) : undefined);
  const soloHasVision = $derived.by(() => {
    if (!soloBoard) return false;
    const prod = (soloBoard.identity.versions["product"] ?? soloBoard.identity.versions["slot"] ?? "").toLowerCase();
    if (prod.includes("photonvision") || prod.includes("pv20")) return false;
    return (
      prod.includes("helios") ||
      prod.includes("demo-os") ||
      soloBoard.id.startsWith("simulated:") ||
      (soloView?.hardware ?? []).some((d) => {
        const n = d.name.toLowerCase();
        return n.includes("daedalus") || n.includes("eidos") || n.includes("styx");
      })
    );
  });
  const soloSections = $derived.by((): { id: string; label: string; icon: IconName }[] => {
    const out: { id: string; label: string; icon: IconName }[] = [
      { id: "overview", label: "Overview", icon: "chip" },
    ];
    if (soloHasVision) out.push({ id: "pipelines", label: "Pipelines", icon: "bolt" });
    out.push({ id: "cameras", label: "Cameras", icon: "camera" });
    if (soloHasVision) {
      out.push({ id: "field", label: "Localization", icon: "locate" });
      out.push({ id: "depth3d", label: "Depth & 3D Map", icon: "cube" });
      out.push({ id: "calibration", label: "Calibration", icon: "gear" });
    }
    out.push({ id: "hardware", label: "Hardware", icon: "activity" });
    out.push({ id: "files", label: "Files", icon: "folder" });
    out.push({ id: "terminal", label: "Terminal", icon: "terminal" });
    out.push({ id: "logs", label: "Logs", icon: "log" });
    out.push({ id: "slots", label: "OS & Slots", icon: "drive" });
    out.push({ id: "orion", label: "Orion & NT4", icon: "link" });
    return out;
  });
  const on = (page: string, arg = "") => route.page === page && (arg === "" || route.arg === arg);
  const onSoloTab = (tab: string) =>
    soloBoard !== null &&
    route.page === "board" &&
    route.arg === soloBoard.id &&
    (route.tab || "overview") === tab;
</script>

<aside class="side" class:has-titlebar={!IS_WEB_MODE} class:collapsed={sidebarState.collapsed} data-sidebar-collapsed={sidebarState.collapsed ? "1" : "0"}>
  {#if IS_WEB_MODE}
    <div class="brand">
      <img
        class="brand-flame"
        src="./prometheus-flame.png"
        alt=""
        aria-hidden="true"
        draggable="false"
      />
      <b>Atlas</b>
      <span class="web-pill" title={soloBoard ? "Direct single-board cockpit" : "Multi-device Orion web hub"}>
        {soloBoard ? "On-Board" : fleetCount >= 2 ? "Fleet Hub" : "On-Board Web"}
      </span>
    </div>

    <button
      type="button"
      class="cmd-trigger"
      data-open-palette
      title="Open Command Palette (Ctrl+K)"
      onclick={() => window.dispatchEvent(new CustomEvent("atlas:open-palette"))}
    >
      <Icon name="search" />
      <span class="ell">Quick jump…</span>
      <kbd class="mono">⌘K</kbd>
    </button>
  {/if}

  {#if soloBoard}
    {@const soloState = stateOf(soloBoard)}
    {@const soloVer = soloBoard.default_version ?? soloBoard.identity.versions["os"] ?? ""}
    <div class="rows" style="flex:0 1 auto" data-tree data-solo-cockpit>
      <a class="solo-card" href={href("board", soloBoard.id, "overview")}>
        <div class="solo-top">
          <span class="dot {soloState.dot} {soloState.tone === 'ok' ? 'pulse' : ''}"></span>
          <b class="ell">{nameOf(soloBoard)}</b>
        </div>
        <div class="solo-sub faint mono ell">
          {[soloVer, soloBoard.ip ?? "Local Board"].filter(Boolean).join(" · ")}
        </div>
      </a>

      <div class="sec up">Board</div>
      {#each soloSections as sec (sec.id)}
        <a
          class="nav"
          class:on={onSoloTab(sec.id)}
          href={href("board", soloBoard.id, sec.id)}
          data-solo-nav={sec.id}
          style="--d:0"
        >
          <Icon name={sec.icon} /><span class="t">{sec.label}</span>
        </a>
      {/each}
    </div>
  {:else}
  <div class="rows" style="flex:0 1 auto" data-tree>
    <div class="sec up">Devices</div>
    <a class="nav" class:on={route.page === "devices"} href={href("devices")} title="All devices" style="--d:0">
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
  {/if}

  <div class="sec up">Tools</div>
  <a class="nav" class:on={route.page === "dashboard"} href={href("dashboard")} title="Telemetry Grid" style="--d:0">
    <Icon name="grid" /><span class="t">Telemetry Grid</span>
  </a>
  <a class="nav" class:on={route.page === "color"} href={href("color")} title="Color Calibration" style="--d:0">
    <Icon name="palette" /><span class="t">Color Calibration</span>
  </a>
  <a class="nav" class:on={route.page === "leds"} href={href("leds")} title="LED Studio" style="--d:0">
    <Icon name="bolt" /><span class="t">LED Studio</span>
  </a>
  <a class="nav" class:on={route.page === "docs"} href={href("docs")} title="Docs" style="--d:0">
    <Icon name="book" /><span class="t">Docs</span>
  </a>
  <a class="nav" class:on={route.page === "logs"} href={href("logs")} title="Atlas Logs" style="--d:0">
    <Icon name="log" /><span class="t">Atlas Logs</span>
  </a>
  <a class="nav" class:on={route.page === "settings"} href={href("settings")} title="Settings" style="--d:0">
    <Icon name="gear" /><span class="t">Settings</span>
  </a>

  {#if soloBoard}
    <div class="solo-foot">
      <a class="nav" class:on={route.page === "devices"} href={href("devices")} title="Network Devices" style="--d:0">
        <Icon name="chip" /><span class="t">Network Devices</span>
        <span class="meta num">{fleetCount}</span>
      </a>
    </div>
  {/if}

  <div class="side-foot">
    <button
      type="button"
      class="side-collapse-btn"
      data-side-collapse-btn
      title={sidebarState.collapsed ? "Expand sidebar" : "Collapse sidebar"}
      aria-label={sidebarState.collapsed ? "Expand sidebar" : "Collapse sidebar"}
      onclick={toggleSidebar}
    >
      <Icon name="sidebar" />
      <span class="t">{sidebarState.collapsed ? "Expand" : "Collapse"}</span>
    </button>
  </div>
</aside>

<style>
  .side.has-titlebar {
    padding-top: 4px;
  }
  .brand-flame {
    height: 18px;
    width: auto;
    display: block;
    object-fit: contain;
    flex: none;
  }
  .cmd-trigger {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 2px 8px 6px;
    padding: 5px 8px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--inset);
    color: var(--fg-muted);
    font-size: 11px;
    cursor: pointer;
    text-align: left;
    transition: border-color 110ms ease, color 110ms ease, background 110ms ease;
  }
  .cmd-trigger:hover {
    border-color: var(--glass-border-strong);
    color: var(--fg);
    background: var(--glass-hover);
  }
  .cmd-trigger kbd {
    margin-left: auto;
    font-size: 9.5px;
    padding: 1px 4px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg-faint);
  }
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
  .solo-card {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin: 6px 8px 2px;
    padding: 8px 10px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--inset);
    text-decoration: none;
    color: var(--fg);
    transition: border-color 110ms ease, background 110ms ease;
  }
  .solo-card:hover {
    border-color: var(--accent);
    background: var(--glass-hover);
  }
  .solo-top {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    min-width: 0;
  }
  .solo-top .dot {
    flex: none;
    flex-shrink: 0;
    margin-left: 1px;
  }
  :global(.side .nav) {
    overflow: visible;
  }
  :global(.side .nav > .dot) {
    flex: none;
    flex-shrink: 0;
    margin: 0 1px;
  }
  :global(.side .brand > .dot) {
    flex: none;
    flex-shrink: 0;
  }
  .solo-sub {
    font-size: 10px;
    padding-left: 14px;
  }
  .solo-foot {
    margin-top: auto;
    padding-top: 6px;
    border-top: 1px solid var(--hairline);
  }
  .side-foot {
    margin-top: auto;
    padding: 6px 8px 0;
    border-top: 1px solid var(--hairline);
    flex: none;
  }
  .side-collapse-btn {
    width: 100%;
    height: 26px;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 0 6px;
    border-radius: var(--r);
    border: 1px solid transparent;
    background: transparent;
    color: var(--fg-faint);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
    transition: background 110ms ease, color 110ms ease;
  }
  .side-collapse-btn:hover {
    background: var(--glass-hover);
    color: var(--fg);
  }
  .side.collapsed .sec,
  .side.collapsed .t,
  .side.collapsed .meta,
  .side.collapsed .brand b,
  .side.collapsed .web-pill,
  .side.collapsed .cmd-trigger span,
  .side.collapsed .cmd-trigger kbd,
  .side.collapsed .solo-sub {
    display: none;
  }
  .side.collapsed .brand {
    justify-content: center;
    padding: 0;
  }
  .side.collapsed .cmd-trigger {
    justify-content: center;
    padding: 5px;
    margin: 4px 6px 6px;
  }
  .side.collapsed :global(.nav) {
    justify-content: center;
    padding: 0;
    margin: 1px 6px;
    border-radius: var(--r);
  }
  .side.collapsed .side-foot {
    padding: 6px 6px 0;
  }
  .side.collapsed .side-collapse-btn {
    justify-content: center;
    padding: 0;
  }
</style>
