<script lang="ts">
  // Unified Mission Control navigation rail: Fleet overview, Controllers, Boards & Sensors,
  // Bootloader Devices, Offline, Disks, and Tools.
  // - Collapsed mode (72 px): sleek vertical stacked icon rail (centered 18 px SVG icon +
  //   crisp single-line centered micro-label underneath, guaranteed collision-free short labels,
  //   corner status pip, and fixed hover flyout card).
  // - Windowed mode (1024x680, 1100x720): pinned header, internal flex-1 scrollable device list,
  //   compact pinned Tools & Expand/Collapse control at bottom.
  import Icon, { type IconName } from "../ui/Icon.svelte";
  import { call } from "../api/client";
  import { HAS_DESKTOP_TOOLS, IS_WEB_MODE } from "../api/mode";
  import { VIRTUAL_CAMERA_ENABLED } from "../stores/features";
  import { app, breadcrumb, logUiError, inventory, topic } from "../stores/app.svelte";
  import { href, route } from "../stores/route.svelte";
  import { nameOf, pageOf, stateOf } from "../devices/state";
  import { customColorOf } from "../devices/prefs.svelte";
  import { tree } from "../devices/tree";
  import type { Device } from "../api/types";
  import { flashBadge } from "../flash/boot";
  import type { FlashView } from "../flash/types";
  import type { BoardView } from "../board/types";
  import { sidebarState, toggleSidebar } from "./sidebarState.svelte";
  import { buildCollapsedLabels, deviceIcon } from "./sidebarLabels";

  const activeFlashRun = $derived(HAS_DESKTOP_TOOLS ? topic<FlashView>("flash")?.run ?? null : null);
  const groups = $derived(tree(inventory(), activeFlashRun));
  const visibleDevices = $derived([
    ...groups.controllers,
    ...groups.boards,
    ...(HAS_DESKTOP_TOOLS ? groups.bootloaders : []),
    ...groups.offline,
    ...(HAS_DESKTOP_TOOLS ? groups.disks : []),
  ]);
  const collapsedLabels = $derived(buildCollapsedLabels(visibleDevices, nameOf));
  const totalVisible = $derived(visibleDevices.length);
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
  // Single-tier navigation for On-Board :5800 matching Desktop Board.svelte (zero two-tier menus,
  // zero vertical sidebar scroll at 1024×680): 4 direct primary views + ONE clean `System ▾` popover.
  type SoloSection = { id: string; label: string; short: string; icon: IconName };
  const soloSections = $derived.by((): SoloSection[] => {
    const out: SoloSection[] = [
      { id: "overview", label: "Overview", short: "Overview", icon: "grid" },
    ];
    if (soloHasVision) {
      out.push({ id: "pipelines", label: "Cameras & Pipelines", short: "Pipes", icon: "bolt" });
      out.push({ id: "results", label: "Results", short: "Results", icon: "cube" });
      out.push({ id: "calibration", label: "Calibration", short: "Calib", icon: "gear" });
    } else {
      out.push({ id: "cameras", label: "Cameras", short: "Cams", icon: "camera" });
    }
    if (soloAddons) out.push({ id: "addons", label: "Add-ons", short: "Add-ons", icon: "layers" });
    return out;
  });
  /** The solo board offers add-ons, as Board.svelte asks of every board. */
  let soloAddons = $state(false);
  const soloOnline = $derived(soloBoard?.presence === "online" ? soloBoard.id : "");
  $effect(() => {
    const id = soloOnline;
    if (!id) return;
    call<{ calls: string[] }>("board.helios.offers", { id })
      .then((got) => (soloAddons = got.calls.includes("addon.list")))
      .catch((e) => logUiError("board.helios.offers", e));
  });

  const SOLO_SYSTEM_ITEMS: SoloSection[] = [
    { id: "hardware", label: "Hardware", short: "HW", icon: "activity" },
    { id: "orion", label: "Network & NT4", short: "Net", icon: "link" },
    { id: "files", label: "Files & Models", short: "Files", icon: "folder" },
    { id: "logs", label: "Logs", short: "Logs", icon: "log" },
    { id: "slots", label: "Updates & Slots", short: "Slots", icon: "drive" },
    { id: "terminal", label: "Terminal", short: "Term", icon: "terminal" },
  ];

  let locatingId = $state<string | null>(null);
  async function locateDevice(e: MouseEvent, d: Device) {
    e.preventDefault();
    e.stopPropagation();
    breadcrumb(`sidebar: locate ${d.id}`);
    try {
      await call("board.locate", { id: d.id });
    } catch {
      return; // The board does not offer locate.
    }
    locatingId = d.id;
    setTimeout(() => {
      if (locatingId === d.id) locatingId = null;
    }, 2500);
  }

  function singleVersionOf(dev: Device): string {
    const prod = (dev.identity.versions["product"] ?? "").trim();
    const os = (dev.identity.versions["os"] ?? dev.identity.versions["firmware"] ?? "").trim();
    if (!prod && !os) return "";
    if (!prod) return os;
    if (!os) return prod;
    const prodLo = prod.toLowerCase();
    const osLo = os.toLowerCase();
    const osBare = osLo.replace(/^v(?=\d)/, "");
    if (prodLo === osLo || prodLo.includes(osLo) || (osBare && prodLo.includes(osBare))) return prod;
    if (osLo.includes(prodLo)) return os;
    return `${prod} ${os}`;
  }
  let soloSysOpen = $state(false);
  let soloSysBtnEl = $state<HTMLButtonElement | null>(null);
  let soloSysPos = $state<{ top: number; left: number }>({ top: 0, left: 0 });
  const activeSoloSys = $derived(
    soloBoard !== null && route.page === "board" && route.arg === soloBoard.id
      ? (SOLO_SYSTEM_ITEMS.find((s) => s.id === route.tab) ?? null)
      : null,
  );

  function toggleSoloSys() {
    if (soloSysOpen) {
      soloSysOpen = false;
      return;
    }
    if (soloSysBtnEl && typeof window !== "undefined") {
      const r = soloSysBtnEl.getBoundingClientRect();
      const menuH = SOLO_SYSTEM_ITEMS.length * 31 + 12;
      soloSysPos = {
        top: Math.max(8, Math.min(window.innerHeight - menuH - 8, Math.round(r.top))),
        left: Math.round(r.right + 8),
      };
    }
    soloSysOpen = true;
  }

  $effect(() => {
    if (!soloSysOpen || typeof window === "undefined") return;
    const onDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest("[data-solo-sys-menu]") || target?.closest('[data-solo-nav="system"]')) return;
      soloSysOpen = false;
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") soloSysOpen = false;
    };
    window.addEventListener("pointerdown", onDown, true);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("keydown", onKey);
    };
  });

  const flashStatus = $derived(HAS_DESKTOP_TOOLS ? flashBadge(topic<FlashView>("flash")?.run) : "");
  const TOOLS: { page: string; label: string; short: string; icon: IconName }[] = [
    ...(HAS_DESKTOP_TOOLS ? [{ page: "flash", label: "Flash & Update", short: "Flash", icon: "download" as const }] : []),
    { page: "dashboard", label: "Telemetry Grid", short: "Grid", icon: "activity" },
    ...(VIRTUAL_CAMERA_ENABLED ? [{ page: "virtual", label: "Virtual Camera", short: "Virtual", icon: "aperture" as const }] : []),
    { page: "color", label: "Color Calibration", short: "Color", icon: "palette" },
    { page: "leds", label: "LED Studio", short: "LEDs", icon: "bolt" },
    { page: "docs", label: "Docs", short: "Docs", icon: "book" },
    { page: "logs", label: "Atlas Logs", short: "Logs", icon: "log" },
    { page: "settings", label: "Settings", short: "Settings", icon: "gear" },
  ];

  const on = (page: string, arg = "") => route.page === page && (arg === "" || route.arg === arg);
  const onSoloTab = (sec: SoloSection) => {
    if (soloBoard === null || route.page !== "board" || route.arg !== soloBoard.id) return false;
    const raw = route.tab || "overview";
    const resolved =
      soloHasVision && raw === "cameras"
        ? "pipelines"
        : soloHasVision && (raw === "field" || raw === "depth3d")
          ? "results"
          : raw;
    return resolved === sec.id;
  };

  function shortOf(d: Device): string {
    return collapsedLabels.get(d.id) ?? nameOf(d).slice(0, 7);
  }

  function iconKindClass(icon: IconName): string {
    if (icon === "systemcore") return "kind-ctrl";
    if (icon === "camera") return "kind-cam";
    if (icon === "esp32") return "kind-mcu";
    if (icon === "plug") return "kind-boot";
    if (icon === "drive") return "kind-disk";
    return "kind-chip";
  }

  // Rich floating flyout tooltip shown on hover/focus when the sidebar is collapsed (72 px).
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
    const lines: string[] = [];
    if (d.ip) lines.push(`IP: ${d.ip}`);
    if (prod) lines.push(`OS: ${prod}`);
    if (slot) lines.push(`Slot: ${slot}`);
    if (d.model_name && !nameOf(d).includes(d.model_name)) lines.push(d.model_name);
    if (lines.length === 0) lines.push(d.id);
    flyout = {
      y: Math.max(16, Math.min(window.innerHeight - 96, rect.top + rect.height / 2)),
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
      y: Math.max(16, Math.min(window.innerHeight - 64, rect.top + rect.height / 2)),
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
          {#if !sidebarState.collapsed}
            <b>Atlas</b>
          {/if}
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
          <Icon name={sidebarState.collapsed ? "sidebarOpen" : "sidebarClose"} />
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
        {#if !sidebarState.collapsed}
          <span class="ell">Quick jump…</span>
          <kbd class="mono">⌘K</kbd>
        {/if}
      </button>
    {/if}
  </div>

  {#if soloBoard}
    {@const soloState = stateOf(soloBoard)}
    {@const soloVer = singleVersionOf(soloBoard)}
    <div class="rows side-scroll" data-tree data-solo-cockpit>
      {#if !sidebarState.collapsed}
        <div class="solo-card-wrap">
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
          {#if soloBoard.presence === "online"}
            <button
              type="button"
              class="side-loc-btn solo-loc-btn"
              class:locating={locatingId === soloBoard.id}
              data-sidebar-locate={soloBoard.id}
              title="Locate board"
              aria-label="Locate {nameOf(soloBoard)}"
              onclick={(e) => void locateDevice(e, soloBoard)}
            >
              <Icon name="locate" />
            </button>
          {/if}
        </div>
        <div class="sec up">Board</div>
      {/if}
      {#each soloSections as sec (sec.id)}
        <a
          class="nav"
          class:rail-item={sidebarState.collapsed}
          class:on={onSoloTab(sec)}
          href={href("board", soloBoard.id, sec.id)}
          data-solo-nav={sec.id}
          onclick={() => (soloSysOpen = false)}
          onmouseenter={(e) => showToolFlyout(e, sec.label)}
          onmouseleave={hideFlyout}
          style="--d:0"
        >
          {#if sidebarState.collapsed}
            <span class="rail-ico"><Icon name={sec.icon} sm={false} /></span>
            <span class="rail-lbl">{sec.short}</span>
          {:else}
            <Icon name={sec.icon} /><span class="t">{sec.label}</span>
          {/if}
        </a>
      {/each}

      <button
        type="button"
        bind:this={soloSysBtnEl}
        class="nav solo-sys-btn"
        class:rail-item={sidebarState.collapsed}
        class:on={activeSoloSys !== null}
        data-solo-nav="system"
        aria-haspopup="menu"
        aria-expanded={soloSysOpen}
        onclick={toggleSoloSys}
        onmouseenter={(e) => showToolFlyout(e, activeSoloSys ? `System · ${activeSoloSys.label}` : "System")}
        onmouseleave={hideFlyout}
        style="--d:0"
      >
        {#if sidebarState.collapsed}
          <span class="rail-ico"><Icon name={activeSoloSys?.icon ?? "activity"} sm={false} /></span>
          <span class="rail-lbl">{activeSoloSys?.short ?? "System"}</span>
        {:else}
          <Icon name={activeSoloSys?.icon ?? "activity"} />
          <span class="t ell">{activeSoloSys ? `System · ${activeSoloSys.label}` : "System"}</span>
          <span class="solo-caret" aria-hidden="true">▸</span>
        {/if}
      </button>

      {#if soloSysOpen}
        <div
          class="solo-sys-menu"
          role="menu"
          aria-label="System utilities"
          data-solo-sys-menu
          style="top:{soloSysPos.top}px;left:{soloSysPos.left}px"
        >
          {#each SOLO_SYSTEM_ITEMS as item (item.id)}
            <a
              class="solo-sys-item"
              class:on={activeSoloSys?.id === item.id}
              role="menuitem"
              href={href("board", soloBoard.id, item.id)}
              data-solo-nav={item.id}
              onclick={() => (soloSysOpen = false)}
            >
              <Icon name={item.icon} />
              <span>{item.label}</span>
            </a>
          {/each}
        </div>
      {/if}
    </div>
  {:else}
    <div class="rows side-scroll" data-tree>
      <div class="sec up">Devices</div>
      <a
        class="nav overview-nav"
        class:rail-item={sidebarState.collapsed}
        class:on={route.page === "devices"}
        href={href("devices")}
        data-overview-nav
        onmouseenter={(e) => showToolFlyout(e, "Overview", `${totalVisible} devices discovered`)}
        onmouseleave={hideFlyout}
        style="--d:0"
      >
        {#if sidebarState.collapsed}
          <span class="rail-ico kind-overview">
            <Icon name="grid" sm={false} />
          </span>
          <span class="rail-lbl">Overview</span>
        {:else}
          <Icon name="grid" /><span class="t">All devices</span>
          {#if app.ready && totalVisible > 0}<span class="meta num">{totalVisible}</span>{/if}
        {/if}
      </a>

      {#if !app.ready}
        {#each [70, 52] as width (width)}
          <div style="height:26px;display:flex;align-items:center;padding:0 12px 0 26px" data-loading>
            <div class="ph-skel" style="width:{width}%"></div>
          </div>
        {/each}
      {:else if totalVisible === 0 && !sidebarState.collapsed}
        <a class="nav off" href={href("devices")} style="--d:1"><span class="t">No devices yet</span></a>
      {/if}

      {#if groups.controllers.length > 0}
        <div class="sec up">Controllers</div>
        {#each groups.controllers as device (device.id)}
          {@const state = stateOf(device)}
          {@const ccol = customColorOf(device.id)}
          {@const icon = deviceIcon(device, nameOf)}
          {@const shortLbl = shortOf(device)}
          {#if sidebarState.collapsed}
            <a
              class="nav dev-nav rail-item"
              class:on={on("systemcore", device.id)}
              href={href("systemcore", device.id)}
              data-dev-nav={device.id}
              onmouseenter={(e) => showDeviceFlyout(e, device)}
              onmouseleave={hideFlyout}
              onfocus={(e) => showDeviceFlyout(e, device)}
              onblur={hideFlyout}
              style="--d:1"
            >
              <span class="rail-tile" data-dev-badge={shortLbl} style={ccol ? `--dev-ring:${ccol}` : ""}>
                <span class="rail-ico {iconKindClass(icon)}">
                  <Icon name={icon} sm={false} />
                  <span class="dev-pip {state.dot}"></span>
                </span>
                <span class="rail-lbl">{shortLbl}</span>
              </span>
            </a>
          {:else}
            <div class="dev-row" class:has-loc={device.presence === "online"}>
              <a
                class="nav dev-nav"
                class:on={on("systemcore", device.id)}
                href={href("systemcore", device.id)}
                data-dev-nav={device.id}
                style="--d:1"
              >
                <span class="dot exp-dot {state.dot}" style={ccol ? `box-shadow:0 0 0 2px ${ccol}` : ""}></span>
                <span class="t">{nameOf(device)}</span>
              </a>
              {#if device.presence === "online"}
                <button
                  type="button"
                  class="side-loc-btn"
                  class:locating={locatingId === device.id}
                  data-sidebar-locate={device.id}
                  title="Locate board"
                  aria-label="Locate {nameOf(device)}"
                  onclick={(e) => void locateDevice(e, device)}
                >
                  <Icon name="locate" />
                </button>
              {/if}
            </div>
          {/if}
        {/each}
      {/if}

      {#if groups.boards.length > 0}
        <div class="sec up">Boards &amp; Sensors</div>
        {#each groups.boards as device (device.id)}
          {@const state = stateOf(device)}
          {@const ccol = customColorOf(device.id)}
          {@const icon = deviceIcon(device, nameOf)}
          {@const shortLbl = shortOf(device)}
          {#if sidebarState.collapsed}
            <a
              class="nav dev-nav rail-item"
              class:on={on(pageOf(device), device.id)}
              href={href(pageOf(device), device.id)}
              data-dev-nav={device.id}
              onmouseenter={(e) => showDeviceFlyout(e, device)}
              onmouseleave={hideFlyout}
              onfocus={(e) => showDeviceFlyout(e, device)}
              onblur={hideFlyout}
              style="--d:1"
            >
              <span class="rail-tile" data-dev-badge={shortLbl} style={ccol ? `--dev-ring:${ccol}` : ""}>
                <span class="rail-ico {iconKindClass(icon)}">
                  <Icon name={icon} sm={false} />
                  <span class="dev-pip {state.dot}"></span>
                </span>
                <span class="rail-lbl">{shortLbl}</span>
              </span>
            </a>
          {:else}
            <div class="dev-row" class:has-loc={device.presence === "online"}>
              <a
                class="nav dev-nav"
                class:on={on(pageOf(device), device.id)}
                href={href(pageOf(device), device.id)}
                data-dev-nav={device.id}
                style="--d:1"
              >
                <span class="dot exp-dot {state.dot}" style={ccol ? `box-shadow:0 0 0 2px ${ccol}` : ""}></span>
                <span class="t">{nameOf(device)}</span>
              </a>
              {#if device.presence === "online"}
                <button
                  type="button"
                  class="side-loc-btn"
                  class:locating={locatingId === device.id}
                  data-sidebar-locate={device.id}
                  title="Locate board"
                  aria-label="Locate {nameOf(device)}"
                  onclick={(e) => void locateDevice(e, device)}
                >
                  <Icon name="locate" />
                </button>
              {/if}
            </div>
          {/if}
        {/each}
      {/if}

      {#if HAS_DESKTOP_TOOLS && groups.bootloaders.length > 0}
        <div class="sec up">Bootloaders</div>
        {#each groups.bootloaders as device (device.id)}
          {@const shortLbl = groups.bootloaders.length > 1 ? device.id.slice(-4) : shortOf(device)}
          {@const liveTag = groups.statusText[device.id] ?? device.activity_status ?? ""}
          <a
            class="nav dev-nav"
            class:rail-item={sidebarState.collapsed}
            class:on={on("flash", device.id)}
            href={href("flash", device.id)}
            data-dev-nav={device.id}
            onmouseenter={(e) => showDeviceFlyout(e, device)}
            onmouseleave={hideFlyout}
            style="--d:1"
          >
            {#if sidebarState.collapsed}
              <span class="rail-tile" data-dev-badge={shortLbl}>
                <span class="rail-ico kind-boot">
                  <Icon name="plug" sm={false} />
                  <span class="dev-pip acc"></span>
                </span>
                <span class="rail-lbl">{shortLbl}</span>
              </span>
            {:else}
              <span class="dot exp-dot acc"></span>
              <span class="t" title={nameOf(device)}>{groups.bootloaders.length > 1 ? `${device.id.split(":").pop()} · USB ${device.identity.address}` : nameOf(device)}</span>
              {#if liveTag}<span class="meta" style="color:var(--accent-text);font-size:10px" data-dev-activity={device.id}>{liveTag}</span>{/if}
            {/if}
          </a>
        {/each}
      {/if}

      {#if groups.offline.length > 0}
        <div class="sec up">Offline</div>
        {#each groups.offline as device (device.id)}
          {@const icon = deviceIcon(device, nameOf)}
          {@const shortLbl = shortOf(device)}
          {@const liveTag = groups.statusText[device.id] ?? device.activity_status ?? ""}
          <a
            class="nav dev-nav off"
            class:rail-item={sidebarState.collapsed}
            class:on={on(pageOf(device), device.id)}
            href={href(pageOf(device), device.id)}
            data-dev-nav={device.id}
            onmouseenter={(e) => showDeviceFlyout(e, device)}
            onmouseleave={hideFlyout}
            style="--d:1"
          >
            {#if sidebarState.collapsed}
              <span class="rail-tile off" data-dev-badge={shortLbl}>
                <span class="rail-ico {iconKindClass(icon)}">
                  <Icon name={icon} sm={false} />
                  <span class="dev-pip {liveTag ? 'acc' : 'off'}"></span>
                </span>
                <span class="rail-lbl">{shortLbl}</span>
              </span>
            {:else}
              <span class="dot exp-dot {liveTag ? 'acc' : 'off'}"></span>
              <span class="t">{nameOf(device)}</span>
              {#if liveTag}<span class="meta" style="color:var(--accent-text);font-size:10px" data-dev-activity={device.id}>{liveTag}</span>{/if}
            {/if}
          </a>
        {/each}
      {/if}

      {#if HAS_DESKTOP_TOOLS && groups.disks.length > 0}
        <div class="sec up">Disks</div>
        {#each groups.disks as device (device.id)}
          {@const shortLbl = shortOf(device)}
          <a
            class="nav dev-nav"
            class:rail-item={sidebarState.collapsed}
            class:on={on("disk", device.id)}
            href={href("disk", device.id)}
            data-dev-nav={device.id}
            onmouseenter={(e) => showDeviceFlyout(e, device)}
            onmouseleave={hideFlyout}
            style="--d:1"
          >
            {#if sidebarState.collapsed}
              <span class="rail-tile" data-dev-badge={shortLbl}>
                <span class="rail-ico kind-disk">
                  <Icon name="drive" sm={false} />
                  <span class="dev-pip info"></span>
                </span>
                <span class="rail-lbl">{shortLbl}</span>
              </span>
            {:else}
              <span class="dot exp-dot info"></span>
              <span class="t">{nameOf(device)}</span>
            {/if}
          </a>
        {/each}
      {/if}
    </div>
  {/if}

  <div class="side-tools">
    <div class="sec up">Tools</div>
    {#each TOOLS as tool (tool.page)}
      {@const status = tool.page === "flash" ? flashStatus : ""}
      <a
        class="nav tool-nav"
        class:rail-item={sidebarState.collapsed}
        class:rail-tool={sidebarState.collapsed}
        class:on={route.page === tool.page}
        href={href(tool.page as Parameters<typeof href>[0])}
        aria-label={status ? `${tool.label} · ${status}` : tool.label}
        onmouseenter={(e) => showToolFlyout(e, tool.label, status)}
        onmouseleave={hideFlyout}
        style="--d:0"
      >
        {#if sidebarState.collapsed}
          <span class="rail-ico rail-tool-ico"><Icon name={tool.icon} /></span>
          <span class="rail-lbl" class:flash-status={!!status}>{tool.short}</span>
        {:else}
          <Icon name={tool.icon} /><span class="t">{tool.label}</span>
          {#if status}<span class="flash-status">{status}</span>{/if}
        {/if}
      </a>
    {/each}

    {#if soloBoard}
      <div class="solo-foot">
        <a
          class="nav tool-nav"
          class:rail-item={sidebarState.collapsed}
          class:rail-tool={sidebarState.collapsed}
          class:on={route.page === "devices"}
          href={href("devices")}
          onmouseenter={(e) => showToolFlyout(e, "Network Devices", `${fleetCount} online`)}
          onmouseleave={hideFlyout}
          style="--d:0"
        >
          {#if sidebarState.collapsed}
            <span class="rail-ico rail-tool-ico"><Icon name="grid" /></span>
            <span class="rail-lbl">Fleet</span>
          {:else}
            <Icon name="grid" /><span class="t">Network Devices</span>
            <span class="meta num">{fleetCount}</span>
          {/if}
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
      <Icon name={sidebarState.collapsed ? "sidebarOpen" : "sidebarClose"} />
      {#if sidebarState.collapsed}
        <span class="rail-lbl">Expand</span>
      {:else}
        <span class="t">Collapse</span>
      {/if}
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
  .side-tools .flash-status {
    color: var(--accent-text);
    font-size: 11px;
    font-weight: 600;
    flex: none;
  }
  .side-tools .sec {
    margin-top: 2px;
    margin-bottom: 2px;
  }
  .side:not(.collapsed) .side-tools :global(.tool-nav) {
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
  .solo-card-wrap {
    position: relative;
    margin: 6px 8px 2px;
  }
  .solo-card {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 8px 28px 8px 10px;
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
  .dev-row {
    position: relative;
    display: flex;
    align-items: center;
    min-width: 0;
  }
  .dev-row > :global(a.nav.dev-nav) {
    flex: 1;
    min-width: 0;
  }
  .dev-row.has-loc > :global(a.nav.dev-nav) {
    padding-right: 30px;
  }
  .side-loc-btn {
    position: absolute;
    right: 6px;
    top: 50%;
    transform: translateY(-50%);
    width: 20px;
    height: 20px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 4px;
    background: transparent;
    color: var(--fg-faint);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    opacity: 0.7;
    transition: opacity 110ms ease, color 110ms ease, background 110ms ease, border-color 110ms ease;
  }
  .solo-loc-btn {
    top: 8px;
    right: 6px;
    transform: none;
  }
  .dev-row:hover .side-loc-btn,
  .solo-card-wrap:hover .side-loc-btn,
  .side-loc-btn:hover,
  .side-loc-btn:focus-visible {
    opacity: 1;
    color: var(--fg);
  }
  .side-loc-btn:hover {
    background: var(--glass-hover);
    border-color: var(--glass-border-strong);
    color: var(--accent-text);
  }
  .side-loc-btn.locating {
    opacity: 1;
    background: var(--accent-tint);
    border-color: var(--accent);
    color: var(--accent-text);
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

  /* =========================================================================
   * Collapsed 72 px Vertical Stacked Icon Rail (Linear / VS Code / Figma)
   * ========================================================================= */
  .side.collapsed .sec,
  .side.collapsed .meta,
  .side.collapsed .web-pill,
  .side.collapsed .solo-sub {
    display: none;
  }
  .side.collapsed .brand {
    flex-direction: row;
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
    margin: 2px 10px 6px;
  }
  .side.collapsed .side-scroll {
    padding: 4px 5px 6px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
  }
  .side.collapsed .side-tools {
    padding: 6px 5px 4px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1px;
  }
  .side.collapsed :global(.nav.rail-item) {
    width: 60px;
    min-width: 60px;
    max-width: 60px;
    height: auto;
    min-height: 44px;
    margin: 0;
    padding: 5px 3px 4px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    border-radius: 6px;
    border: 1px solid transparent;
    box-sizing: border-box;
    overflow: hidden;
    text-align: center;
    color: var(--fg-muted);
    transition: background 110ms ease, border-color 110ms ease, color 110ms ease;
  }
  .side.collapsed :global(.nav.rail-item:hover) {
    background: var(--glass-hover);
    color: var(--fg);
  }
  .side.collapsed :global(.nav.rail-item.on) {
    background: var(--accent-tint);
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    color: var(--fg);
  }
  .side.collapsed :global(.nav.rail-item.on::before) {
    display: none;
  }
  .side.collapsed :global(.nav.rail-tool) {
    min-height: 34px;
    padding: 4px 3px 3px;
    gap: 2px;
  }
  .rail-tile {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    min-width: 0;
  }
  .rail-tile.off {
    opacity: 0.56;
  }
  .rail-ico {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 22px;
    border-radius: 5px;
    color: var(--fg-muted);
    flex: none;
  }
  .rail-ico :global(svg) {
    width: 18px;
    height: 18px;
    display: block;
    flex: none;
  }
  .rail-tool-ico {
    width: 20px;
    height: 17px;
  }
  .rail-tool-ico :global(svg) {
    width: 15px;
    height: 15px;
  }
  /* Subtle semantic device-category icon tints */
  .rail-ico.kind-overview {
    color: var(--fg);
  }
  .rail-ico.kind-ctrl {
    color: #f59e0b;
  }
  .rail-ico.kind-cam {
    color: #e2e8f0;
  }
  .rail-ico.kind-mcu {
    color: #a78bfa;
  }
  .rail-ico.kind-boot {
    color: var(--accent);
  }
  .rail-ico.kind-disk {
    color: var(--info);
  }
  .side.collapsed .nav.rail-item.on .rail-ico {
    color: var(--accent-text);
  }
  .rail-lbl {
    display: block;
    width: 100%;
    max-width: 100%;
    font-size: 9.5px;
    font-weight: 500;
    line-height: 1.15;
    letter-spacing: -0.01em;
    color: var(--fg-muted);
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .side.collapsed .nav.rail-item.on .rail-lbl {
    color: var(--fg);
    font-weight: 600;
  }
  .dev-pip {
    position: absolute;
    top: -1px;
    right: -2px;
    width: 7px;
    height: 7px;
    border-radius: 99px;
    border: 1.5px solid var(--bg);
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
  .side.collapsed .side-foot {
    padding: 5px 5px 6px;
    display: flex;
    justify-content: center;
  }
  .side.collapsed .side-collapse-btn {
    width: 60px;
    height: auto;
    min-height: 36px;
    flex-direction: column;
    justify-content: center;
    align-items: center;
    gap: 2px;
    padding: 4px 3px;
    border-radius: 6px;
  }
  .side.collapsed .side-collapse-btn :global(svg) {
    width: 15px;
    height: 15px;
  }

  /* Compact vertical rhythm for shorter windowed screens (e.g. 1024x680) */
  @media (max-height: 760px) {
    .side.collapsed :global(.nav.rail-item) {
      min-height: 40px;
      padding: 4px 3px 3px;
      gap: 2px;
    }
    .side.collapsed :global(.nav.rail-tool) {
      min-height: 30px;
      padding: 3px 2px 2px;
      gap: 1px;
    }
    .side.collapsed .rail-lbl {
      font-size: 9px;
    }
  }

  /* Floating rich flyout tooltip beside collapsed 72 px rail (never clipped by scroll) */
  .side-flyout {
    position: fixed;
    left: 78px;
    transform: translateY(-50%);
    z-index: 9500;
    min-width: 164px;
    max-width: 260px;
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
  .solo-sys-btn {
    width: 100%;
    border: none;
    background: transparent;
    text-align: left;
    cursor: pointer;
    font: inherit;
  }
  .solo-caret {
    margin-left: auto;
    font-size: 9px;
    opacity: 0.7;
  }
  .solo-sys-menu {
    position: fixed;
    z-index: 9520;
    min-width: 184px;
    padding: 5px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong, var(--border-strong));
    background: var(--glass-strong);
    backdrop-filter: blur(16px);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.42);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .solo-sys-item {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 29px;
    padding: 0 9px;
    border-radius: 4px;
    border: 1px solid transparent;
    color: var(--fg-muted);
    font-size: 11.5px;
    font-weight: 500;
    text-decoration: none;
    transition: background 110ms ease, color 110ms ease, border-color 110ms ease;
  }
  .solo-sys-item:hover {
    color: var(--fg);
    background: var(--glass-hover);
  }
  .solo-sys-item.on {
    color: var(--accent-text);
    background: var(--accent-tint);
    border-color: var(--accent);
    font-weight: 600;
  }
</style>
