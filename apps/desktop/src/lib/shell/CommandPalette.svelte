<script lang="ts">
  // Global Spotlight / Command Palette (`Ctrl+K` / `Cmd+K`):
  // Fuzzy search & instant keyboard navigation across all connected devices, board workspace tabs,
  // Atlas tools, and quick actions (Scan, Local NT4 Server, Locate, Diagnostics).
  import { onMount, tick } from "svelte";
  import Icon, { type IconName } from "../ui/Icon.svelte";
  import { HAS_DESKTOP_TOOLS } from "../api/mode";
  import { VIRTUAL_CAMERA_ENABLED } from "../stores/features";
  import { call } from "../api/client";
  import type { LocalServerStatus } from "../api/types";
  import { breadcrumb, inventory, topic } from "../stores/app.svelte";
  import { go, route } from "../stores/route.svelte";
  import { argOf, deviceIconOf, isUsbSerialMcu, nameOf, pageOf } from "../devices/state";

  type PaletteItem = {
    id: string;
    group: "Devices" | "Board Workspaces" | "Tools" | "Quick Actions";
    label: string;
    sub: string;
    icon: IconName;
    keywords: string;
    run: () => void | Promise<void>;
  };

  let { initialOpen = false }: { initialOpen?: boolean } = $props();
  let open = $state(false);
  let query = $state("");
  let activeIdx = $state(0);
  let inputEl = $state<HTMLInputElement | null>(null);

  const devices = $derived(inventory().devices);
  const localSrv = $derived(topic<LocalServerStatus>("local_server"));

  const activeBoard = $derived.by(() => {
    if (route.page === "board" && route.arg) {
      const found = devices.find((d) => d.id === route.arg);
      if (found) return found;
    }
    return (
      devices.find(
        (d) =>
          d.presence === "online" &&
          d.identity.state === "running" &&
          d.role !== "controller" &&
          !isUsbSerialMcu(d),
      ) ?? null
    );
  });

  const allItems = $derived.by((): PaletteItem[] => {
    const out: PaletteItem[] = [];

    // 1. Devices
    for (const d of devices) {
      if (d.identity.state === "robot-device") continue;
      out.push({
        id: `dev:${d.id}`,
        group: "Devices",
        label: nameOf(d),
        sub: `${d.presence === "online" ? "Online" : "Offline"}${d.ip ? ` · ${d.ip}` : ""} · ${d.id}`,
        icon: deviceIconOf(d),
        keywords: `${nameOf(d)} ${d.id} ${d.ip ?? ""} ${d.mdns_host ?? ""} ${d.model_name ?? ""}`.toLowerCase(),
        run: () => go(pageOf(d), argOf(d)),
      });
    }

    // 2. Board Workspaces (jump straight to any tab on active or first online board)
    if (activeBoard) {
      const bName = nameOf(activeBoard);
      const prod = (activeBoard.identity.versions["product"] ?? activeBoard.identity.versions["slot"] ?? "").toLowerCase();
      const hasVision =
        prod.includes("helios") || prod.includes("demo-os") || activeBoard.id.startsWith("simulated:");
      const wsList: [string, string, IconName, string][] = [
        ["overview", "Overview & Vitals", "chip", "vitals imu status home overview"],
        ...(hasVision
          ? ([
              ["pipelines", "Cameras & Pipelines", "bolt", "pipelines cameras styx exposure gain stream mjpeg apriltag graph nodes eidos"],
              ["results", "Results (3D Field, Map, Depth & Detections)", "cube", "results 3d field depth map localization detections tag pose"],
              ["calibration", "Calibration", "gear", "calibration charuco distortion intrinsics print"],
            ] as [string, string, IconName, string][])
          : ([["cameras", "Cameras", "camera", "cameras stream exposure gain mjpeg"]] as [string, string, IconName, string][])),
        ["hardware", "System → Hardware", "activity", "hardware led ring usb power charts system"],
        ["orion", "System → Network & NT4", "link", "network nt4 orion networktables topics hostname system"],
        ["files", "System → Files & Models", "folder", "files models upload download explorer system"],
        ["logs", "System → Logs", "log", "logs journal dmesg lemnosd system"],
        ["slots", "System → Updates & Slots", "drive", "updates ab slots trial boot os system"],
        ["terminal", "System → Terminal", "terminal", "terminal shell ssh console system"],
      ];
      for (const [tabId, label, icon, kw] of wsList) {
        out.push({
          id: `ws:${activeBoard.id}:${tabId}`,
          group: "Board Workspaces",
          label: `${bName} → ${label}`,
          sub: `Open ${label} on ${bName}`,
          icon,
          keywords: `${bName} ${label} ${tabId} ${kw}`.toLowerCase(),
          run: () => go("board", activeBoard.id, tabId),
        });
      }
    }

    // 3. Global Tools
    const tools: [string, string, string, IconName, string, () => void][] = [
      ["tool:devices", "All Devices", "Fleet inventory & discovery", "chip", "fleet home devices", () => go("devices")],
      ["tool:dashboard", "Telemetry Grid", "Elastic live telemetry dashboard", "grid", "elastic widgets charts dashboard", () => go("dashboard")],
      ...(VIRTUAL_CAMERA_ENABLED
        ? ([
            [
              "tool:virtual",
              "Virtual Camera Studio",
              "Offline GPU 3D test camera with fisheye/pinhole optics, ChArUco & ColorChecker",
              "aperture",
              "virtual camera studio sim offline fisheye pinhole charuco colorchecker glb",
              () => go("virtual"),
            ],
          ] as [string, string, string, IconName, string, () => void][])
        : []),
      ["tool:color", "Color Calibration", "Live camera white balance, Macbeth 24 chart & tone calibration", "palette", "color white balance wb macbeth gray card kelvin gain", () => go("color")],
      ["tool:leds", "LED Studio", "Multi-zone addressable LED effects, painter & timeline", "bolt", "leds ring strip ws2812 sk6812 gamma", () => go("leds")],
      ["tool:docs", "Docs", "Prometheus Dynamics documentation, hardware guides & PDLib", "book", "documentation manual pdlib helios raze systemcore limelight photonvision", () => go("docs")],
      ["tool:logs", "Atlas Logs", "Desktop application log viewer", "log", "app logs debug errors", () => go("logs")],
      ["tool:settings", "Settings", "Orion NT4, Local Server, Channels, Diagnostics", "gear", "preferences theme nt4 server diagnostics", () => go("settings")],
    ];
    if (HAS_DESKTOP_TOOLS) {
      tools.unshift(["tool:flash", "Flash & Update", "Install an image or return to a flash", "download", "flasher bootloader firmware usb update", () => go("flash")]);
    }
    for (const [id, label, sub, icon, kw, run] of tools) {
      out.push({ id, group: "Tools", label, sub, icon, keywords: `${label} ${sub} ${kw}`.toLowerCase(), run });
    }

    // 4. Quick Actions
    out.push({
      id: "act:scan",
      group: "Quick Actions",
      label: "Scan for Devices Now",
      sub: "Trigger immediate USB, Ethernet & Orion discovery",
      icon: "retry",
      keywords: "scan refresh discover find boards",
      run: () => {
        breadcrumb("palette: scan now");
        void call("scan.now").catch(() => {});
      },
    });
    out.push({
      id: "act:local-nt4",
      group: "Quick Actions",
      label: localSrv?.running ? "Stop Local Atlas NT4 Server" : "Start Local Atlas NT4 Server",
      sub: localSrv?.running ? `Currently listening on ${localSrv.bind}` : "Bind built-in NT4 server on 0.0.0.0:5810",
      icon: "link",
      keywords: "local server nt4 networktables start stop host",
      run: () => {
        breadcrumb(`palette: ${localSrv?.running ? "stop" : "start"} local nt4`);
        void call(localSrv?.running ? "local_server.stop" : "local_server.start", {}).catch(() => {});
      },
    });
    if (activeBoard && activeBoard.presence === "online") {
      out.push({
        id: "act:locate",
        group: "Quick Actions",
        label: `Locate ${nameOf(activeBoard)}`,
        sub: "Flash LED ring on board to identify physically",
        icon: "locate",
        keywords: `locate blink flash led ring ${nameOf(activeBoard)}`.toLowerCase(),
        run: () => {
          breadcrumb(`palette: locate ${activeBoard.id}`);
          void call("board.locate", { id: activeBoard.id }).catch(() => {});
        },
      });
    }
    out.push({
      id: "act:diag",
      group: "Quick Actions",
      label: "Export Diagnostics Bundle (.zip)…",
      sub: "Jump to Settings & open selective diagnostics export",
      icon: "bundle",
      keywords: "export diagnostics zip support logs bundle",
      run: () => {
        go("settings");
        setTimeout(() => window.dispatchEvent(new CustomEvent("atlas:open-diagnostics")), 60);
      },
    });

    return out;
  });

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return allItems.slice(0, 14);
    const terms = q.split(/\s+/).filter(Boolean);
    return allItems
      .filter((item) => terms.every((t) => item.keywords.includes(t) || item.label.toLowerCase().includes(t)))
      .slice(0, 18);
  });

  $effect(() => {
    if (activeIdx >= filtered.length) activeIdx = Math.max(0, filtered.length - 1);
  });

  async function openPalette() {
    open = true;
    query = "";
    activeIdx = 0;
    await tick();
    inputEl?.focus();
  }

  function closePalette() {
    open = false;
  }

  function execute(item: PaletteItem) {
    closePalette();
    void item.run();
  }

  onMount(() => {
    if (initialOpen) void openPalette();
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        if (open) closePalette();
        else void openPalette();
      } else if (open && e.key === "Escape") {
        e.preventDefault();
        closePalette();
      }
    };
    const onCustomOpen = () => void openPalette();
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("atlas:open-palette", onCustomOpen);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("atlas:open-palette", onCustomOpen);
    };
  });
</script>

{#if open}
  <div
    class="pal-backdrop"
    role="dialog"
    aria-modal="true"
    aria-label="Atlas Command Palette"
    data-command-palette
    tabindex="-1"
    onclick={(e) => {
      if (e.target === e.currentTarget) closePalette();
    }}
    onkeydown={(e) => {
      if (e.key === "Escape") closePalette();
    }}
  >
    <div class="pal-box">
      <div class="pal-input-row">
        <Icon name="search" />
        <input
          bind:this={inputEl}
          type="text"
          class="pal-input"
          placeholder="Jump to device, workspace, tool, or action…"
          bind:value={query}
          onkeydown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              activeIdx = filtered.length > 0 ? (activeIdx + 1) % filtered.length : 0;
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              activeIdx = filtered.length > 0 ? (activeIdx - 1 + filtered.length) % filtered.length : 0;
            } else if (e.key === "Enter" && filtered[activeIdx]) {
              e.preventDefault();
              execute(filtered[activeIdx]!);
            } else if (e.key === "Escape") {
              e.preventDefault();
              closePalette();
            }
          }}
        />
        <kbd class="mono pal-esc">ESC</kbd>
      </div>

      <div class="pal-list">
        {#each filtered as item, idx (item.id)}
          {@const showHeader = idx === 0 || filtered[idx - 1]?.group !== item.group}
          {#if showHeader}
            <div class="pal-group">{item.group}</div>
          {/if}
          <button
            type="button"
            class="pal-item"
            class:pal-active={idx === activeIdx}
            onmouseenter={() => (activeIdx = idx)}
            onclick={() => execute(item)}
          >
            <span class="pal-ico"><Icon name={item.icon} /></span>
            <span class="pal-text">
              <b class="ell">{item.label}</b>
              <span class="faint ell">{item.sub}</span>
            </span>
            {#if idx === activeIdx}
              <kbd class="mono pal-enter">↵</kbd>
            {/if}
          </button>
        {:else}
          <div class="pal-empty faint">No matching devices, workspaces, or actions for "{query}".</div>
        {/each}
      </div>

      <div class="pal-foot mono faint">
        <span>↑↓ Navigate</span>
        <span>↵ Open</span>
        <span>Esc Close</span>
        <span class="sp"></span>
        <span>Ctrl+K / ⌘K</span>
      </div>
    </div>
  </div>
{/if}

<style>
  .pal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 9500;
    background: rgba(0, 0, 0, 0.56);
    backdrop-filter: blur(6px);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: min(14vh, 110px) 16px 24px;
  }
  .pal-box {
    width: 100%;
    max-width: 580px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--glass-strong);
    box-shadow: 0 28px 72px rgba(0, 0, 0, 0.72);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .pal-input-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 12px 14px;
    border-bottom: 1px solid var(--hairline);
    color: var(--fg-muted);
  }
  .pal-input {
    flex: 1;
    border: none;
    background: transparent;
    color: var(--fg);
    font-size: 14px;
    outline: none;
  }
  .pal-esc,
  .pal-enter {
    font-size: 10px;
    padding: 2px 6px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg-faint);
  }
  .pal-list {
    max-height: min(56vh, 420px);
    overflow-y: auto;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .pal-group {
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--fg-faint);
    padding: 8px 8px 3px;
  }
  .pal-item {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 10px;
    border-radius: var(--r);
    border: 1px solid transparent;
    background: transparent;
    color: var(--fg);
    cursor: pointer;
    text-align: left;
    min-width: 0;
  }
  .pal-item.pal-active {
    background: var(--accent-tint);
    border-color: var(--accent);
  }
  .pal-ico {
    width: 24px;
    height: 24px;
    border-radius: var(--r);
    background: var(--inset);
    border: 1px solid var(--hairline);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    color: var(--fg-muted);
  }
  .pal-item.pal-active .pal-ico {
    color: var(--accent-text);
    border-color: var(--accent);
  }
  .pal-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
    font-size: 12px;
  }
  .pal-text .faint {
    font-size: 10.5px;
  }
  .pal-empty {
    padding: 22px 14px;
    text-align: center;
    font-size: 12px;
  }
  .pal-foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 14px;
    border-top: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 10px;
  }
  .sp {
    flex: 1;
  }
</style>
