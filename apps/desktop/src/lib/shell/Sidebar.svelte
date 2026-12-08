<script lang="ts">
  // Unified Mission Control navigation rail: Fleet overview, Controllers, Boards & Sensors,
  // Bootloader Devices, Offline, Disks, and Tools.
  // - Collapsed mode (~60px): flame pinned top-left + aligned collapse toggle, recognizable
  //   device-type icons + 2-char monogram badge (R1, R2, SC, etc.) + status pip + fixed hover flyout.
  // - Windowed mode (1024x680, 1100x720): pinned header, internal flex-1 scrollable device list,
  //   compact pinned Tools & collapse toggle at bottom.
  import Icon, { type IconName } from "../ui/Icon.svelte";
  import { HAS_DESKTOP_TOOLS, IS_WEB_MODE } from "../api/mode";
  import { app, inventory, topic } from "../stores/app.svelte";
  import { href, route } from "../stores/route.svelte";
  import { nameOf, pageOf, stateOf } from "../devices/state";
  import { customColorOf } from "../devices/prefs.svelte";
  import { tree } from "../devices/tree";
  import type { Device } from "../api/types";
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

  // Adaptive On-Board Web Mode: single standalone board vs multi-device fleet hub.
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

  function deviceIcon(d: Device): IconName {
    if (d.role === "controller" || d.id.toLowerCase().includes("systemcore")) return "systemcore";
    if (d.identity.state === "boot-rom") return "plug";
    if (d.identity.state === "removable-disk") return "drive";
    const prod = (d.identity.versions["product"] ?? "").toLowerCase();
    if (prod.includes("photonvision") || prod.includes("pv20")) return "photon";
    const idLo = d.id.toLowerCase();
    const modelLo = (d.identity.model ?? d.model_name ?? "").toLowerCase();
    if (idLo.includes("raze") || modelLo.includes("raze") || idLo.startsWith("simulated:")) return "camera";
    return "chip";
  }

  function deviceMonogram(d: Device, idx: number): string {
    const label = nameOf(d).trim();
    const lo = label.toLowerCase();
    if (d.role === "controller" || lo.includes("systemcore")) {
      const m = /(\d+)$/.exec(label);
      return m ? `S${m[1]}` : "SC";
    }
    if (d.identity.state === "boot-rom") return "BL";
    if (d.identity.state === "removable-disk") return "DK";
    const prod = (d.identity.versions["product"] ?? "").toLowerCase();
    if (prod.includes("photonvision") || lo.includes("photon")) return "PV";
    if (lo.includes("raze") || d.id.toLowerCase().includes("raze")) {
      const m = /(\d+)/.exec(label);
      return `R${m ? m[1] : idx + 1}`;
    }
    const words = label.split(/[\s\-_#:]+/).filter(Boolean);
    if (words.length >= 2) return `${words[0]![0] ?? ""}${words[1]![0] ?? ""}`.toUpperCase().slice(0, 2);
    return (label.slice(0, 2) || "DV").toUpperCase();
  }

  // Rich floating flyout tooltip shown on hover/focus when the sidebar is collapsed (~60 px).
  type FlyoutInfo = {
    y: number;
    title: string;
    status?: string;
    tone?: string;
    lines: string[];
  };
  let flyout = $state<FlyoutInfo | null>(null);

  function showDeviceFlyout(e: Event, d: Device) {
    if (!sidebarState.collapsed) return;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const st = stateOf(d);
    const bv = topic<BoardView>(`board:${d.id}`);
    const slot = bv?.slots?.state === "ok" ? bv.slots.list.slots.find((s) => s.running)?.id : undefined;
    const prod = d.identity.versions["product"] ?? d.identity.versions["os"] ?? "";
    const activePipe = bv?.actions?.find((a) => a.name.startsWith("pipeline.")) ? undefined : undefined;
    void activePipe;
    const lines: string[] = [];
    if (d.ip) lines.push(`IP: ${d.ip}`);
    if (prod) lines.push(`OS: ${prod}`);
    if (slot) lines.push(`Slot: ${slot}`);
    if (d.model_name && !nameOf(d).includes(d.model_name)) lines.push(d.model_name);
    if (lines.length === 0) lines.push(d.id);
    flyout = {
      y: Math.max(12, Math.min(window.innerHeight - 96, rect.top + rect.height / 2)),
      title: nameOf(d),
      status: st.word,
      tone: st.tone,
      lines,
    };
  }

  function showToolFlyout(e: Event, label: string, sub?: string) {
    if (!sidebarState.collapsed) return;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    flyout = {
      y: Math.max(12, Math.min(window.innerHeight - 64, rect.top + rect.height / 2)),
      title: label,
      lines: sub ? [sub] : [],
    };
  }

  function hideFlyout() {
    flyout = null;
  }
</script>

<aside
  class="side"
  class:has-titlebar={!IS_WEB_MODE}
  class:collapsed={sidebarState.collapsed}
  data-sidebar-collapsed={sidebarState.collapsed ? "1" : "0"}
  onmouseleave={hideFlyout}
>
  <div class="side-head">
    {#if IS_WEB_MODE}
      <div class="brand">
        <a class="brand-home" href={href("devices")} title="Atlas · All Devices">
          <img
            class="brand-flame"
            src="./prometheus-flame.png"
            alt=""
            aria-hidden="true"
            draggable="false"
          />
          <b>Atlas</b>
        </a>
        {#if !sidebarState.collapsed}
          <span class="web-pill" title={soloBoard ? "Direct single-board cockpit" : "Multi-device Orion web hub"}>
            {soloBoard ? "On-Board" : fleetCount >= 2 ? "Fleet" : "Web"}
          </span>
        {/if}
        <button
          type="button"
          class="brand-toggle"
          data-toggle-sidebar
          title={sidebarState.collapsed ? "Expand sidebar" : "Collapse sidebar"}
          aria-label="Toggle sidebar"
          onclick={toggleSidebar}
        >
          <Icon name="sidebar" />
        </button>
      </div>

      <button
        type="button"
        class="cmd-trigger"
        data-open-palette
        title="Open Command Palette (Ctrl+K)"
        onmouseenter={(e) => showToolFlyout(e, "Quick Jump", "Ctrl+K")}
        onmouseleave={hideFlyout}
        onclick={() => window.dispatchEvent(new CustomEvent("atlas:open-palette"))}
      >
        <Icon name="search" />
        <span class="ell">Quick jump…</span>
        <kbd class="mono">⌘K</kbd>
      </button>
    {/if}
  </div>

  {#if soloBoard}
    {@const soloState = stateOf(soloBoard)}
    {@const soloVer = soloBoard.default_version ?? soloBoard.identity.versions["os"] ?? ""}
    <div class="rows side-scroll" data-tree data-solo-cockpit>
      <a
        class="solo-card"
        href={href("board", soloBoard.id, "overview")}
        onmouseenter={(e) => showDeviceFlyout(e, soloBoard)}
        onmouseleave={hideFlyout}
      >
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
          onmouseenter={(e) => showToolFlyout(e, sec.label)}
          onmouseleave={hideFlyout}
          style="--d:0"
        >
          <Icon name={sec.icon} /><span class="t">{sec.label}</span>
        </a>
      {/each}
    </div>
  {:else}
    <div class="rows side-scroll" data-tree>
      <div class="sec up">Devices</div>
      <a
        class="nav"
        class:on={route.page === "devices"}
        href={href("devices")}
        onmouseenter={(e) => showToolFlyout(e, "All Devices", `${totalVisible} discovered`)}
        onmouseleave={hideFlyout}
        style="--d:0"
      >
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
        {#each groups.controllers as device, idx (device.id)}
          {@const state = stateOf(device)}
          {@const ccol = customColorOf(device.id)}
          {@const mono = deviceMonogram(device, idx)}
          <a
            class="nav dev-nav"
            class:on={on("systemcore", device.id)}
            href={href("systemcore", device.id)}
            data-dev-nav={device.id}
            onmouseenter={(e) => showDeviceFlyout(e, device)}
            onmouseleave={hideFlyout}
            onfocus={(e) => showDeviceFlyout(e, device)}
            onblur={hideFlyout}
            style="--d:1"
          >
            <span class="dot exp-dot {state.dot}" style={ccol ? `box-shadow:0 0 0 2px ${ccol}` : ""}></span>
            {#if sidebarState.collapsed}
              <span class="dev-badge" data-dev-badge={mono} style={ccol ? `--dev-ring:${ccol}` : ""}>
                <Icon name={deviceIcon(device)} />
                <span class="dev-mono mono">{mono}</span>
                <span class="dev-pip {state.dot}"></span>
              </span>
            {/if}
            <span class="t">{nameOf(device)}</span>
          </a>
        {/each}
      {/if}

      {#if groups.boards.length > 0}
        <div class="sec up">Boards &amp; Sensors</div>
        {#each groups.boards as device, idx (device.id)}
          {@const state = stateOf(device)}
          {@const ccol = customColorOf(device.id)}
          {@const mono = deviceMonogram(device, idx)}
          <a
            class="nav dev-nav"
            class:on={on(pageOf(device), device.id)}
            href={href(pageOf(device), device.id)}
            data-dev-nav={device.id}
            onmouseenter={(e) => showDeviceFlyout(e, device)}
            onmouseleave={hideFlyout}
            onfocus={(e) => showDeviceFlyout(e, device)}
            onblur={hideFlyout}
            style="--d:1"
          >
            <span class="dot exp-dot {state.dot}" style={ccol ? `box-shadow:0 0 0 2px ${ccol}` : ""}></span>
            {#if sidebarState.collapsed}
              <span class="dev-badge" data-dev-badge={mono} style={ccol ? `--dev-ring:${ccol}` : ""}>
                <Icon name={deviceIcon(device)} />
                <span class="dev-mono mono">{mono}</span>
                <span class="dev-pip {state.dot}"></span>
              </span>
            {/if}
            <span class="t">{nameOf(device)}</span>
          </a>
        {/each}
      {/if}

      {#if HAS_DESKTOP_TOOLS && groups.bootloaders.length > 0}
        <div class="sec up">Bootloaders</div>
        {#each groups.bootloaders as device, idx (device.id)}
          {@const mono = deviceMonogram(device, idx)}
          <a
            class="nav dev-nav"
            class:on={on("flash", device.id)}
            href={href("flash", device.id)}
            data-dev-nav={device.id}
            onmouseenter={(e) => showDeviceFlyout(e, device)}
            onmouseleave={hideFlyout}
            style="--d:1"
          >
            <span class="dot exp-dot acc"></span>
            {#if sidebarState.collapsed}
              <span class="dev-badge" data-dev-badge={mono}>
                <Icon name="plug" />
                <span class="dev-mono mono">{mono}</span>
                <span class="dev-pip acc"></span>
              </span>
            {/if}
            <span class="t">{nameOf(device)}</span>
          </a>
        {/each}
      {/if}

      {#if groups.offline.length > 0}
        <div class="sec up">Offline</div>
        {#each groups.offline as device, idx (device.id)}
          {@const mono = deviceMonogram(device, idx)}
          <a
            class="nav dev-nav off"
            class:on={on(pageOf(device), device.id)}
            href={href(pageOf(device), device.id)}
            data-dev-nav={device.id}
            onmouseenter={(e) => showDeviceFlyout(e, device)}
            onmouseleave={hideFlyout}
            style="--d:1"
          >
            <span class="dot exp-dot off"></span>
            {#if sidebarState.collapsed}
              <span class="dev-badge off" data-dev-badge={mono}>
                <Icon name={deviceIcon(device)} />
                <span class="dev-mono mono">{mono}</span>
                <span class="dev-pip off"></span>
              </span>
            {/if}
            <span class="t">{nameOf(device)}</span>
          </a>
        {/each}
      {/if}

      {#if HAS_DESKTOP_TOOLS && groups.disks.length > 0}
        <div class="sec up">Disks</div>
        {#each groups.disks as device, idx (device.id)}
          {@const mono = deviceMonogram(device, idx)}
          <a
            class="nav dev-nav"
            class:on={on("disk", device.id)}
            href={href("disk", device.id)}
            data-dev-nav={device.id}
            onmouseenter={(e) => showDeviceFlyout(e, device)}
            onmouseleave={hideFlyout}
            style="--d:1"
          >
            <span class="dot exp-dot info"></span>
            {#if sidebarState.collapsed}
              <span class="dev-badge" data-dev-badge={mono}>
                <Icon name="drive" />
                <span class="dev-mono mono">{mono}</span>
                <span class="dev-pip info"></span>
              </span>
            {/if}
            <span class="t">{nameOf(device)}</span>
          </a>
        {/each}
      {/if}
    </div>
  {/if}

  <div class="side-tools">
    <div class="sec up">Tools</div>
    <a class="nav tool-nav" class:on={route.page === "dashboard"} href={href("dashboard")} onmouseenter={(e) => showToolFlyout(e, "Telemetry Grid")} onmouseleave={hideFlyout} style="--d:0">
      <Icon name="grid" /><span class="t">Telemetry Grid</span>
    </a>
    <a class="nav tool-nav" class:on={route.page === "color"} href={href("color")} onmouseenter={(e) => showToolFlyout(e, "Color Calibration")} onmouseleave={hideFlyout} style="--d:0">
      <Icon name="palette" /><span class="t">Color Calibration</span>
    </a>
    <a class="nav tool-nav" class:on={route.page === "leds"} href={href("leds")} onmouseenter={(e) => showToolFlyout(e, "LED Studio")} onmouseleave={hideFlyout} style="--d:0">
      <Icon name="bolt" /><span class="t">LED Studio</span>
    </a>
    <a class="nav tool-nav" class:on={route.page === "docs"} href={href("docs")} onmouseenter={(e) => showToolFlyout(e, "Docs")} onmouseleave={hideFlyout} style="--d:0">
      <Icon name="book" /><span class="t">Docs</span>
    </a>
    <a class="nav tool-nav" class:on={route.page === "logs"} href={href("logs")} onmouseenter={(e) => showToolFlyout(e, "Atlas Logs")} onmouseleave={hideFlyout} style="--d:0">
      <Icon name="log" /><span class="t">Atlas Logs</span>
    </a>
    <a class="nav tool-nav" class:on={route.page === "settings"} href={href("settings")} onmouseenter={(e) => showToolFlyout(e, "Settings")} onmouseleave={hideFlyout} style="--d:0">
      <Icon name="gear" /><span class="t">Settings</span>
    </a>

    {#if soloBoard}
      <div class="solo-foot">
        <a class="nav tool-nav" class:on={route.page === "devices"} href={href("devices")} onmouseenter={(e) => showToolFlyout(e, "Network Devices", `${fleetCount} online`)} onmouseleave={hideFlyout} style="--d:0">
          <Icon name="chip" /><span class="t">Network Devices</span>
          <span class="meta num">{fleetCount}</span>
        </a>
      </div>
    {/if}
  </div>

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

{#if sidebarState.collapsed && flyout}
  <div class="side-flyout" style="top:{flyout.y}px" role="tooltip" data-sidebar-flyout>
    <div class="fly-top">
      <b>{flyout.title}</b>
      {#if flyout.status}
        <span class="chip {flyout.tone ?? 'neu'} mono" style="font-size:10px;padding:1px 5px">{flyout.status}</span>
      {/if}
    </div>
    {#each flyout.lines as line, idx (`${idx}-${line}`)}
      <div class="fly-sub mono">{line}</div>
    {/each}
  </div>
{/if}

<style>
  /* Strict flex-column layout so header + tools stay pinned and only the device tree scrolls */
  .side {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    overflow: hidden;
  }
  .side.has-titlebar {
    padding-top: 4px;
  }
  .side-head {
    flex: none;
  }
  .side-scroll {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
  }
  .side-tools {
    flex: none;
    border-top: 1px solid var(--hairline);
    padding-top: 4px;
  }
  .side-tools .sec {
    margin-top: 2px;
    margin-bottom: 2px;
  }
  .side-tools :global(.tool-nav) {
    min-height: 25px;
    height: 25px;
  }
  .brand-home {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    text-decoration: none;
    color: inherit;
    min-width: 0;
  }
  .brand-flame {
    height: 18px;
    width: auto;
    display: block;
    object-fit: contain;
    flex: none;
  }
  .brand-toggle {
    margin-left: auto;
    width: 24px;
    height: 24px;
    border-radius: var(--r);
    border: 1px solid transparent;
    background: transparent;
    color: var(--fg-faint);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex: none;
    transition: background 110ms ease, color 110ms ease;
  }
  .brand-toggle:hover {
    background: var(--glass-hover);
    color: var(--fg);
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
    margin-left: 4px;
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
  .dev-badge {
    display: none;
    position: relative;
    align-items: center;
    justify-content: center;
    gap: 2px;
    width: 44px;
    height: 30px;
    border-radius: var(--r);
    border: 1px solid var(--dev-ring, var(--hairline));
    background: var(--inset);
    color: var(--fg-muted);
    flex-direction: row;
    padding: 0 3px;
  }
  .dev-badge.off {
    opacity: 0.6;
  }
  .dev-badge :global(svg) {
    width: 13px;
    height: 13px;
    flex: none;
  }
  .dev-mono {
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: -0.02em;
    color: var(--fg);
    line-height: 1;
  }
  .dev-pip {
    position: absolute;
    top: -3px;
    right: -3px;
    width: 7px;
    height: 7px;
    border-radius: 99px;
    border: 1.5px solid var(--bg-elev, var(--bg));
    background: var(--fg-faint);
  }
  .dev-pip.ok {
    background: var(--ok);
  }
  .dev-pip.warn {
    background: var(--warn);
  }
  .dev-pip.err {
    background: var(--err);
  }
  .dev-pip.acc {
    background: var(--accent);
  }
  .dev-pip.info {
    background: var(--info);
  }
  .dev-pip.off {
    background: var(--fg-faint);
  }
  .solo-sub {
    font-size: 10px;
    padding-left: 14px;
  }
  .solo-foot {
    padding-top: 4px;
    border-top: 1px solid var(--hairline);
  }
  .side-foot {
    padding: 5px 8px 6px;
    border-top: 1px solid var(--hairline);
    flex: none;
  }
  .side-collapse-btn {
    width: 100%;
    height: 24px;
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

  /* Collapsed 60 px rail styles */
  .side.collapsed .sec,
  .side.collapsed .t,
  .side.collapsed .meta,
  .side.collapsed .brand b,
  .side.collapsed .web-pill,
  .side.collapsed .cmd-trigger span,
  .side.collapsed .cmd-trigger kbd,
  .side.collapsed .solo-sub,
  .side.collapsed .exp-dot {
    display: none;
  }
  .side.collapsed .dev-badge {
    display: inline-flex;
  }
  .side.collapsed .nav.on .dev-badge {
    border-color: var(--accent);
    background: var(--accent-tint);
    color: var(--accent-text);
  }
  .side.collapsed .brand {
    flex-direction: column;
    justify-content: center;
    align-items: center;
    gap: 4px;
    padding: 6px 4px 4px;
    height: auto;
  }
  .side.collapsed .brand-toggle {
    margin-left: 0;
  }
  .side.collapsed .cmd-trigger {
    justify-content: center;
    padding: 5px;
    margin: 2px 8px 4px;
  }
  .side.collapsed :global(.nav) {
    justify-content: center;
    padding: 0;
    margin: 2px 6px;
    border-radius: var(--r);
  }
  .side.collapsed :global(.dev-nav) {
    height: 34px;
    min-height: 34px;
  }
  .side.collapsed .side-foot {
    padding: 5px 6px 6px;
  }
  .side.collapsed .side-collapse-btn {
    justify-content: center;
    padding: 0;
  }

  /* Floating rich flyout tooltip beside collapsed rail (never clipped by scroll) */
  .side-flyout {
    position: fixed;
    left: 66px;
    transform: translateY(-50%);
    z-index: 9500;
    min-width: 158px;
    max-width: 250px;
    padding: 7px 10px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--glass-strong);
    backdrop-filter: blur(12px);
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.34);
    pointer-events: none;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .fly-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
    color: var(--fg);
  }
  .fly-sub {
    font-size: 10.5px;
    color: var(--fg-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
