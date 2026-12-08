<script lang="ts">
  // Sleek 38 px frameless client-side desktop titlebar (rendered only in Desktop mode, `!IS_WEB_MODE`).
  // Handles window drag, double-click maximize/restore, Wayland/X11 edge resize handles,
  // live breadcrumb, Command Palette trigger, fleet online pill, quick Docs/Theme/Settings actions,
  // and crisp geometric SVG window controls.
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import Icon from "../ui/Icon.svelte";
  import { call } from "../api/client";
  import type { Device, Settings } from "../api/types";
  import { app, breadcrumb, inventory, logUiError, settings } from "../stores/app.svelte";
  import { go, route } from "../stores/route.svelte";
  import { nameOf, stateOf } from "../devices/state";
  import { sidebarState, toggleSidebar } from "./sidebarState.svelte";

  type ResizeDir =
    | "North"
    | "South"
    | "East"
    | "West"
    | "NorthEast"
    | "NorthWest"
    | "SouthEast"
    | "SouthWest";

  let {
    solo = false,
    title = "",
  }: {
    solo?: boolean;
    title?: string;
  } = $props();

  let maximized = $state(false);
  let hasTauri = $state(false);

  const isTauri = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

  const shortVersion = $derived(app.version.split("+")[0] ?? "");
  const devices = $derived(inventory().devices);
  const onlineCount = $derived(
    devices.filter((d) => d.presence === "online" && d.identity.state !== "robot-device").length,
  );

  const currentTheme = $derived.by((): "dark" | "light" => {
    const t = settings()?.theme;
    if (t === "dark" || t === "light") return t;
    if (typeof window !== "undefined" && window.matchMedia?.("(prefers-color-scheme: light)").matches) {
      return "light";
    }
    return "dark";
  });

  function singleVersionOf(dev: Device): string {
    const prod = (dev.identity.versions["product"] ?? "").trim();
    const os = (dev.identity.versions["os"] ?? dev.default_version ?? dev.identity.versions["firmware"] ?? "").trim();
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

  const activeDevice = $derived.by((): Device | null => {
    if (solo) return null;
    if ((route.page === "board" || route.page === "systemcore") && route.arg) {
      return devices.find((d) => d.id === route.arg) ?? null;
    }
    return null;
  });
  const activeDeviceState = $derived(activeDevice ? stateOf(activeDevice) : null);
  const activeDeviceVersion = $derived(activeDevice ? singleVersionOf(activeDevice) : "");

  const activeCrumb = $derived.by(() => {
    if (solo) return title || "Atlas Window";
    switch (route.page) {
      case "devices":
        return "All Devices";
      case "dashboard":
        return "Telemetry Grid";
      case "color":
        return "Color Calibration";
      case "leds":
        return "LED Studio";
      case "docs":
        return "Docs";
      case "logs":
        return "Atlas Logs";
      case "settings":
        return "Settings";
      case "flash":
        return "Flash & Update";
      case "disk":
        return "Removable Disk";
      case "board":
      case "systemcore": {
        const dev = devices.find((d) => d.id === route.arg);
        return dev ? nameOf(dev) : route.arg || (route.page === "systemcore" ? "SystemCore" : "Board");
      }
      default:
        return "Atlas";
    }
  });

  async function toggleTheme() {
    const base = settings();
    if (!base) return;
    const nextTheme: Settings["theme"] = currentTheme === "dark" ? "light" : "dark";
    breadcrumb(`titlebar: theme -> ${nextTheme}`);
    try {
      await call<Settings>("settings.set", { ...base, theme: nextTheme });
    } catch (error) {
      logUiError("titlebar.theme", error);
    }
  }

  function withWin(fn: (win: ReturnType<typeof getCurrentWindow>) => Promise<unknown> | void) {
    if (!isTauri()) return;
    try {
      const res = fn(getCurrentWindow());
      if (res && typeof (res as Promise<unknown>).catch === "function") {
        void (res as Promise<unknown>).catch(() => {});
      }
    } catch {
      // ignore outside Tauri runtime
    }
  }

  function onBarMouseDown(e: MouseEvent) {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("button, a, input, select, textarea, [data-no-drag]")) return;
    if (e.detail >= 2) {
      withWin((w) => w.toggleMaximize());
    } else {
      withWin((w) => w.startDragging());
    }
  }

  function startResize(dir: ResizeDir, e: MouseEvent) {
    if (e.button !== 0 || maximized) return;
    e.preventDefault();
    withWin((w) => w.startResizeDragging(dir));
  }

  $effect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.classList.toggle("atlas-maximized", maximized);
    }
  });

  onMount(() => {
    hasTauri = isTauri();
    if (!hasTauri) return;
    let unlisten: (() => void) | null = null;
    const win = getCurrentWindow();
    const syncMax = () => {
      void win
        .isMaximized()
        .then((m) => {
          maximized = m;
        })
        .catch(() => {});
    };
    syncMax();
    void win
      .onResized(() => syncMax())
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => {
      unlisten?.();
      document.documentElement.classList.remove("atlas-maximized");
    };
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<header
  class="tb"
  class:solo
  data-titlebar
  data-tauri-drag-region
  onmousedown={onBarMouseDown}
>
  <div class="tb-left" class:rail-collapsed={!solo && sidebarState.collapsed} data-tauri-drag-region>
    <div class="tb-rail-zone">
      <button
        type="button"
        class="tb-brand"
        title="All Devices"
        onclick={() => {
          if (!solo) go("devices");
        }}
      >
        <img
          class="tb-flame"
          src="./prometheus-flame.png"
          alt=""
          aria-hidden="true"
          draggable="false"
        />
        {#if solo || !sidebarState.collapsed}
          <b>Atlas</b>
          {#if shortVersion}
            <span class="tb-ver ell">{shortVersion}</span>
          {/if}
        {/if}
      </button>
      {#if !solo}
        <button
          type="button"
          class="tb-icon-btn tb-rail-toggle"
          class:on={sidebarState.collapsed}
          data-toggle-sidebar
          title={sidebarState.collapsed ? "Expand sidebar" : "Collapse sidebar"}
          aria-label="Toggle sidebar"
          onclick={toggleSidebar}
        >
          <Icon name={sidebarState.collapsed ? "sidebarOpen" : "sidebarClose"} />
        </button>
      {/if}
    </div>

    <span class="tb-sep" aria-hidden="true"></span>

    {#if !solo && sidebarState.collapsed}
      <button
        type="button"
        class="tb-brand tb-brand-compact"
        title="All Devices"
        onclick={() => go("devices")}
      >
        <b>Atlas</b>
      </button>
    {/if}

    {#if solo}
      <span class="tb-crumb ell" data-tauri-drag-region>{activeCrumb}</span>
    {:else if activeDevice && activeDeviceState}
      <button
        type="button"
        class="tb-dev-id"
        data-titlebar-device={activeDevice.id}
        title="{nameOf(activeDevice)} · {activeDeviceState.word}{activeDeviceVersion ? ` · ${activeDeviceVersion}` : ''} — Back to All Devices"
        onclick={() => go("devices")}
      >
        <span class="dot {activeDeviceState.dot} {activeDeviceState.tone === 'ok' ? 'pulse' : ''}"></span>
        <span class="tb-dev-name ell">{nameOf(activeDevice)}</span>
        {#if activeDeviceVersion}
          <span class="tb-dev-ver mono ell">{activeDeviceVersion}</span>
        {/if}
      </button>
    {:else}
      <button
        type="button"
        class="tb-crumb-pill ell"
        title="Back to All Devices"
        onclick={() => go("devices")}
      >
        <span class="ell">{activeCrumb}</span>
      </button>
    {/if}
  </div>

  {#if !solo}
    <div class="tb-center" data-tauri-drag-region>
      <button
        type="button"
        class="tb-cmd"
        data-open-palette
        title="Open Command Palette (Ctrl+K)"
        onclick={() => window.dispatchEvent(new CustomEvent("atlas:open-palette"))}
      >
        <Icon name="search" />
        <span class="ell">Search devices, pipelines, docs…</span>
        <kbd class="mono">Ctrl+K</kbd>
      </button>
    </div>
  {/if}

  <div class="tb-right">
    {#if !solo}
      <button
        type="button"
        class="tb-pill"
        title="Connected devices online"
        onclick={() => go("devices")}
      >
        <span class="dot {onlineCount > 0 ? 'ok' : 'off'}"></span>
        <span class="num">{onlineCount}</span>
        <span class="tb-pill-lbl">online</span>
      </button>

      <button
        type="button"
        class="tb-icon-btn"
        class:on={route.page === "docs"}
        title="Prometheus Dynamics Docs"
        aria-label="Open Docs"
        onclick={() => go("docs")}
      >
        <Icon name="book" />
      </button>

      <button
        type="button"
        class="tb-icon-btn"
        title={currentTheme === "dark" ? "Switch to Light theme" : "Switch to Dark theme"}
        aria-label="Toggle color theme"
        onclick={toggleTheme}
      >
        <Icon name={currentTheme === "dark" ? "sun" : "moon"} />
      </button>

      <button
        type="button"
        class="tb-icon-btn"
        class:on={route.page === "settings"}
        title="Settings"
        aria-label="Open Settings"
        onclick={() => go("settings")}
      >
        <Icon name="gear" />
      </button>

      <span class="tb-sep" aria-hidden="true"></span>
    {/if}

    <div class="tb-win-ctrls" data-no-drag>
      <button
        type="button"
        class="tb-win-btn"
        aria-label="Minimize window"
        title="Minimize"
        onclick={() => withWin((w) => w.minimize())}
      >
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M1 5.5h8" stroke="currentColor" stroke-width="1.2" stroke-linecap="square" />
        </svg>
      </button>

      <button
        type="button"
        class="tb-win-btn"
        aria-label={maximized ? "Restore window" : "Maximize window"}
        title={maximized ? "Restore" : "Maximize"}
        onclick={() => withWin((w) => w.toggleMaximize())}
      >
        {#if maximized}
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
            <rect x="1.2" y="2.8" width="6" height="6" stroke="currentColor" stroke-width="1.1" />
            <path d="M3 2.8V1.2h5.8V7H7.2" stroke="currentColor" stroke-width="1.1" />
          </svg>
        {:else}
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
            <rect x="1.4" y="1.4" width="7.2" height="7.2" stroke="currentColor" stroke-width="1.15" />
          </svg>
        {/if}
      </button>

      <button
        type="button"
        class="tb-win-btn tb-close"
        aria-label="Close window"
        title="Close"
        onclick={() => withWin((w) => w.close())}
      >
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M1.6 1.6l6.8 6.8M8.4 1.6l-6.8 6.8" stroke="currentColor" stroke-width="1.2" stroke-linecap="square" />
        </svg>
      </button>
    </div>
  </div>
</header>

{#if hasTauri && !maximized}
  <!-- 4 px frameless resize edge & corner handles for smooth Wayland/X11/Windows/macOS resizing -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="rz rz-n" onmousedown={(e) => startResize("North", e)}></div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="rz rz-s" onmousedown={(e) => startResize("South", e)}></div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="rz rz-e" onmousedown={(e) => startResize("East", e)}></div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="rz rz-w" onmousedown={(e) => startResize("West", e)}></div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="rz rz-nw" onmousedown={(e) => startResize("NorthWest", e)}></div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="rz rz-ne" onmousedown={(e) => startResize("NorthEast", e)}></div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="rz rz-sw" onmousedown={(e) => startResize("SouthWest", e)}></div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="rz rz-se" onmousedown={(e) => startResize("SouthEast", e)}></div>
{/if}

<style>
  .tb {
    flex: none;
    height: 38px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(180px, 340px) minmax(0, 1fr);
    align-items: center;
    gap: 8px;
    padding: 0 0 0 10px;
    background: var(--glass-strong);
    border-bottom: 1px solid var(--hairline);
    user-select: none;
    -webkit-user-select: none;
    position: relative;
    z-index: 40;
  }
  .tb.solo {
    grid-template-columns: minmax(0, 1fr) auto;
  }

  .tb-left {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    height: 100%;
  }
  .tb-rail-zone {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 100%;
    flex: none;
  }
  .tb-left.rail-collapsed {
    margin-left: -10px;
    gap: 8px;
  }
  .tb-left.rail-collapsed .tb-rail-zone {
    width: 72px;
    justify-content: center;
    gap: 4px;
    padding: 0 4px;
    border-right: 1px solid var(--hairline);
  }
  .tb-left.rail-collapsed .tb-sep {
    display: none;
  }
  .tb-left.rail-collapsed .tb-brand:not(.tb-brand-compact) {
    padding: 3px;
  }
  .tb-brand-compact {
    padding: 3px 4px;
    font-size: 12.5px;
    letter-spacing: -0.01em;
  }
  .tb-brand {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 6px 3px 4px;
    border-radius: var(--r);
    border: 0;
    background: transparent;
    color: var(--fg);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
    flex: none;
    transition: background 110ms ease;
  }
  .tb-brand:hover {
    background: var(--glass-hover);
  }
  .tb-flame {
    height: 18px;
    width: auto;
    display: block;
    object-fit: contain;
    flex: none;
  }
  .tb-ver {
    font-family: var(--mono);
    font-size: 10px;
    color: var(--fg-faint);
    max-width: 96px;
  }

  .tb-sep {
    width: 1px;
    height: 14px;
    background: var(--hairline);
    flex: none;
  }

  .tb-crumb-pill {
    display: inline-flex;
    align-items: center;
    max-width: 220px;
    min-width: 0;
    padding: 2px 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg-muted);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
    transition: border-color 110ms ease, color 110ms ease, background 110ms ease;
  }
  .tb-crumb-pill:hover {
    border-color: var(--glass-border-strong);
    color: var(--fg);
    background: var(--glass-hover);
  }
  .tb-dev-id {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 290px;
    min-width: 0;
    height: 24px;
    padding: 0 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
    transition: border-color 110ms ease, background 110ms ease;
  }
  .tb-dev-id:hover {
    border-color: var(--glass-border-strong);
    background: var(--glass-hover);
  }
  .tb-dev-name {
    font-weight: 600;
    min-width: 0;
    flex: 0 1 auto;
  }
  .tb-dev-ver {
    font-size: 10px;
    color: var(--fg-muted);
    padding: 0 5px;
    height: 16px;
    line-height: 16px;
    border-radius: 99px;
    background: var(--neutral-bg);
    max-width: 140px;
    flex: 0 1 auto;
  }
  .tb-crumb {
    font-size: 11.5px;
    color: var(--fg-muted);
    min-width: 0;
  }

  .tb-center {
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
  }
  .tb-cmd {
    width: 100%;
    height: 25px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--inset);
    color: var(--fg-muted);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
    text-align: left;
    min-width: 0;
    transition: border-color 110ms ease, color 110ms ease, background 110ms ease;
  }
  .tb-cmd:hover {
    border-color: var(--glass-border-strong);
    color: var(--fg);
    background: var(--glass-hover);
  }
  .tb-cmd kbd {
    margin-left: auto;
    flex: none;
    font-size: 9.5px;
    padding: 1px 4px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg-faint);
  }

  .tb-right {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
    min-width: 0;
    height: 100%;
  }

  .tb-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg-muted);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
    white-space: nowrap;
    margin-right: 2px;
    transition: border-color 110ms ease, color 110ms ease, background 110ms ease;
  }
  .tb-pill:hover {
    border-color: var(--glass-border-strong);
    color: var(--fg);
    background: var(--glass-hover);
  }

  .tb-icon-btn {
    width: 26px;
    height: 26px;
    border-radius: var(--r);
    border: 1px solid transparent;
    background: transparent;
    color: var(--fg-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background 110ms ease, color 110ms ease, border-color 110ms ease;
  }
  .tb-icon-btn:hover {
    background: var(--glass-hover);
    color: var(--fg);
  }
  .tb-icon-btn.on {
    background: var(--accent-tint);
    border-color: var(--accent);
    color: var(--accent-text);
  }

  .tb-win-ctrls {
    display: inline-flex;
    align-items: stretch;
    height: 100%;
    margin-left: 2px;
  }
  .tb-win-btn {
    width: 40px;
    height: 100%;
    border: 0;
    background: transparent;
    color: var(--fg-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background 100ms ease, color 100ms ease;
  }
  .tb-win-btn:hover {
    background: var(--glass-hover);
    color: var(--fg);
  }
  .tb-win-btn.tb-close:hover {
    background: var(--err);
    color: #fff;
  }

  /* Invisible 4 px resize handles around window perimeter */
  .rz {
    position: fixed;
    z-index: 9990;
  }
  .rz-n { top: 0; left: 6px; right: 6px; height: 4px; cursor: n-resize; }
  .rz-s { bottom: 0; left: 6px; right: 6px; height: 4px; cursor: s-resize; }
  .rz-e { top: 6px; bottom: 6px; right: 0; width: 4px; cursor: e-resize; }
  .rz-w { top: 6px; bottom: 6px; left: 0; width: 4px; cursor: w-resize; }
  .rz-nw { top: 0; left: 0; width: 6px; height: 6px; cursor: nw-resize; }
  .rz-ne { top: 0; right: 0; width: 6px; height: 6px; cursor: ne-resize; }
  .rz-sw { bottom: 0; left: 0; width: 6px; height: 6px; cursor: sw-resize; }
  .rz-se { bottom: 0; right: 0; width: 6px; height: 6px; cursor: se-resize; }

  @media (max-width: 1080px) {
    .tb {
      grid-template-columns: minmax(0, 1fr) minmax(150px, 240px) auto;
    }
    .tb-pill-lbl {
      display: none;
    }
    .tb-crumb-pill {
      max-width: 140px;
    }
    .tb-dev-id {
      max-width: 210px;
    }
    .tb-dev-ver {
      max-width: 96px;
    }
  }
</style>
