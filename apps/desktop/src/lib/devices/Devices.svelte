<script lang="ts">
  // Unified Fleet / All Devices view:
  // - Merged Device + Reachability column (larger crisp device icon, name, IP/USB/mDNS subtitle)
  // - User-resizable column dividers (`onpointerdown` drag handles) + auto-fit so Version never clips
  // - Quick Locate + Web UI actions directly on online boards; Flash on bootloaders
  // - On-demand System Log drawer & dismissible notices
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import Notice from "../ui/Notice.svelte";
  import { call } from "../api/client";
  import type { ActivityLine, Device } from "../api/types";
  import { app, breadcrumb, inventory, scan } from "../stores/app.svelte";
  import { go } from "../stores/route.svelte";
  import { count, eventTime, when } from "../ui/format";
  import { argOf, canFlash, isUsbSerialMcu, kindOf, nameOf, pageOf, reachedBy, stateOf } from "./state";
  import { tree } from "./tree";

  const ONE = "grid-template-columns:minmax(0,1fr)";

  // User-resizable column widths (px for fixed columns, minmax for Device & Actions).
  let colProduct = $state(138);
  let colState = $state(152);
  let colVersion = $state(182);
  let colActions = $state(164);

  const gridStyle = $derived(
    `grid-template-columns: minmax(220px, 1fr) ${colProduct}px ${colState}px ${colVersion}px ${colActions}px`,
  );

  function startResize(event: PointerEvent, which: "product" | "state" | "version" | "actions") {
    event.preventDefault();
    event.stopPropagation();
    const startX = event.clientX;
    const startW =
      which === "product" ? colProduct : which === "state" ? colState : which === "version" ? colVersion : colActions;
    const onMove = (e: PointerEvent) => {
      // Dragging the left divider of a right-hand column shrinks/grows that column intuitively.
      const dx = e.clientX - startX;
      const next = Math.max(96, Math.min(340, startW - dx));
      if (which === "product") colProduct = next;
      else if (which === "state") colState = next;
      else if (which === "version") colVersion = next;
      else colActions = next;
    };
    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  type Group = { title: string; rows: Device[] };

  const all = $derived(inventory());
  const groups = $derived.by((): Group[] => {
    const t = tree(all);
    return [
      { title: "Controllers", rows: t.controllers },
      { title: "Boards & sensors", rows: t.boards },
      { title: "Bootloader devices", rows: t.bootloaders },
      { title: "Removable disks", rows: t.disks },
      { title: "Offline", rows: t.offline },
    ].filter((group) => group.rows.length > 0);
  });
  const visibleCount = $derived(groups.reduce((acc, g) => acc + g.rows.length, 0));

  const links = $derived(scan()?.links ?? []);
  const nameById = (id: string) => {
    const device = all.devices.find((d) => d.id === id);
    return device ? nameOf(device) : undefined;
  };
  const paused = $derived(scan()?.paused ?? false);
  const firstRoundDone = $derived(scan()?.first_round_done ?? false);
  const failing = $derived(
    (scan()?.problems ?? []).map((problem) => ({
      link: problem.link,
      label: links.find((l) => l.id === problem.link)?.label ?? problem.link,
      error: problem.error,
      next: `Try ${problem.attempt + 1} in ${Math.max(1, Math.round(problem.retry_in_ms / 1000))} s`,
    })),
  );

  function productBadge(device: Device): { label: string; tone: "acc" | "info" | "ok" | "warn" | "neu" } {
    if (device.role === "controller") return { label: "SystemCore", tone: "warn" };
    if (device.identity.state === "boot-rom") return { label: "Bootloader", tone: "acc" };
    if (device.identity.state === "removable-disk") return { label: "Storage Disk", tone: "neu" };
    if (isUsbSerialMcu(device)) return { label: "ESP32 MCU", tone: "info" };
    const prod = (device.identity.versions["product"] ?? device.identity.versions["slot"] ?? "").toLowerCase();
    if (prod.includes("photonvision") || prod.includes("pv20")) return { label: "PhotonVision", tone: "info" };
    if (prod.includes("helios")) return { label: "HeliOS next", tone: "acc" };
    if (prod.includes("bench")) return { label: "raze-bench", tone: "ok" };
    if (prod) return { label: device.identity.versions["product"] ?? prod, tone: "neu" };
    return { label: device.model_name ?? device.identity.model ?? "Orion Node", tone: "neu" };
  }

  function iconOf(device: Device): "camera" | "chip" | "bolt" | "drive" | "terminal" | "link" {
    if (device.role === "controller") return "link";
    if (device.identity.state === "boot-rom") return "bolt";
    if (device.identity.state === "removable-disk") return "drive";
    if (isUsbSerialMcu(device)) return "terminal";
    const prod = (device.identity.versions["product"] ?? "").toLowerCase();
    if (prod.includes("helios") || prod.includes("photon") || (device.identity.model ?? "").toLowerCase().includes("raze")) {
      return "camera";
    }
    return "chip";
  }

  function supportsLocate(device: Device): boolean {
    return (
      device.presence === "online" &&
      device.role !== "controller" &&
      device.identity.state !== "boot-rom" &&
      device.identity.state !== "removable-disk" &&
      !isUsbSerialMcu(device)
    );
  }

  let locatingId = $state("");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  async function locateDevice(event: MouseEvent, device: Device) {
    event.stopPropagation();
    if (locatingId) return;
    locatingId = device.id;
    breadcrumb(`locate ${device.id} from devices`);
    try {
      await call("board.action", { id: device.id, action: "locate" });
      notice = { tone: "ok", text: `Locate flash sent to ${nameOf(device)}.` };
    } catch (e) {
      notice = { tone: "err", text: `${nameOf(device)}: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      setTimeout(() => {
        if (locatingId === device.id) locatingId = "";
      }, 2200);
    }
  }

  let showActivity = $state(false);
  const events = $derived.by(() => {
    const label = (text: string) =>
      links.reduce((out, link) => out.replace(new RegExp(`(^|\\s)${link.id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?=$|[\\s,])`, "g"), `$1${link.label}`), text);
    const now = failing.map((problem) => ({
      time: "now",
      level: "warn",
      text: `Looking on ${problem.label} is failing (${problem.error}). ${problem.next}.`,
    }));
    const happened = all.activity.slice(0, 20).map((line: ActivityLine) => ({
      time: eventTime(line.at_ms, app.now),
      level: line.level,
      text: `${nameById(line.device) ?? line.name}: ${label(line.message)}`,
    }));
    return [...now, ...happened];
  });

  function open(device: Device) {
    go(pageOf(device), argOf(device));
  }

  function flash(event: MouseEvent, device: Device) {
    event.stopPropagation();
    go("flash", device.id);
  }

  let scanningNow = $state(false);
  async function scanNow() {
    if (scanningNow) return;
    scanningNow = true;
    breadcrumb("scan now pressed");
    try {
      await call("scan.now");
    } catch {
      // Logged in core.
    } finally {
      setTimeout(() => {
        scanningNow = false;
      }, 650);
    }
  }

  async function toggleScan() {
    breadcrumb(paused ? "resume scan pressed" : "pause scan pressed");
    await call(paused ? "scan.resume" : "scan.pause").catch(() => {});
  }
</script>

{#snippet header()}
  <div class="ph">
    <h2>Connected hardware</h2>
    {#if app.ready}
      <span class="chip neu">{count(visibleCount, "device")}</span>
      <span class="grow"></span>
      {#if failing.length > 0}
        <span class="chip warn" data-failing><span class="dot warn"></span>{count(failing.length, "link")} not answering</span>
      {/if}
      {#if paused}
        <span class="chip neu" data-scan="off"><span class="dot off"></span>Paused</span>
      {:else}
        <span class="chip ok" data-scan="on">
          <span class="dot ok {scanningNow ? 'pulse' : ''}"></span>
          {scanningNow ? "Scanning…" : "Watching · USB & network"}
        </span>
      {/if}
      <button type="button" class="btn sm" data-scan-now disabled={paused || scanningNow} onclick={scanNow}>
        <Icon name="retry" />Scan now
      </button>
      <button type="button" class="btn sm quiet" onclick={toggleScan}>{paused ? "Resume" : "Pause"}</button>
      <button type="button" class="btn sm {showActivity ? 'pri' : 'quiet'}" data-activity-toggle onclick={() => (showActivity = !showActivity)}>
        <Icon name="log" />System Log
      </button>
    {/if}
  </div>
{/snippet}

{#if app.unreachable}
  <Page title="Devices" crumb="" grid={ONE}>
    <section class="panel" data-panel="unreachable">
      {@render header()}
      <div class="pb" style="display:flex;min-height:0">
        <div class="empty-box" style="margin:auto">
          <div class="note err" style="max-width:440px">
            Atlas cannot reach its own core ({app.unreachable}). Keeping watch — this page will reconnect automatically.
          </div>
        </div>
      </div>
    </section>
  </Page>
{:else}
  <Page
    title="Devices"
    crumb=""
    grid={showActivity ? "grid-template-rows: minmax(0,1fr) 170px; grid-template-columns: minmax(0,1fr);" : ONE}
  >
    {#snippet chips()}
      {#if app.ready}
        <span class="chip neu">{count(visibleCount, "device")}</span>
      {/if}
    {/snippet}

    <section class="panel fill" data-panel="devices">
      {@render header()}
      {#if notice}
        <Notice tone={notice.tone} text={notice.text} style="margin:8px 12px 0" ondismiss={() => (notice = null)} />
      {/if}
      {#if !app.ready}
        <div class="pb"><Skel rows={6} row="" style="height:26px" /></div>
      {:else if visibleCount === 0}
        <div class="pb" style="display:flex;min-height:0">
          <div class="empty-box" style="margin:auto" data-empty>
            <Icon name="chip" sm={false} />
            <div>
              {paused
                ? "Discovery is paused. Click Resume or Scan now to look for USB and network devices."
                : firstRoundDone
                  ? "No devices found yet. Plug in a Raze, SystemCore, ESP32, or bootloader device over USB or Ethernet."
                  : "Looking for devices on USB and local network…"}
            </div>
          </div>
        </div>
      {:else}
        <div class="pb flush tbl fill">
          <div class="tr h res-head" style={gridStyle}>
            <div class="hc">Device &amp; Connection</div>
            <div class="hc">
              <span class="col-grip" role="separator" aria-orientation="vertical" onpointerdown={(e) => startResize(e, "product")}></span>
              OS / Product
            </div>
            <div class="hc">
              <span class="col-grip" role="separator" aria-orientation="vertical" onpointerdown={(e) => startResize(e, "state")}></span>
              State
            </div>
            <div class="hc">
              <span class="col-grip" role="separator" aria-orientation="vertical" onpointerdown={(e) => startResize(e, "version")}></span>
              Version
            </div>
            <div class="hc" style="justify-content:flex-end">
              <span class="col-grip" role="separator" aria-orientation="vertical" onpointerdown={(e) => startResize(e, "actions")}></span>
              Actions
            </div>
          </div>
          <div class="rows">
            {#each groups as group (group.title)}
              <div class="tr g">{group.title}</div>
              {#each group.rows as device (device.id)}
                {@const state = stateOf(device)}
                {@const badge = productBadge(device)}
                {@const reached = reachedBy(device, links, nameById)}
                {@const version = device.default_version ?? device.identity.versions["os"] ?? device.identity.versions["firmware"] ?? "—"}
                {@const subLine =
                  device.presence === "offline"
                    ? `Last seen ${when(device.last_seen_ms, app.now)}`
                    : [device.ip ?? kindOf(device), ...reached].filter(Boolean).join(" · ") || device.identity.address || device.id}
                <div
                  class="tr dev"
                  class:off={device.presence === "offline"}
                  class:warnrow={state.tone === "warn"}
                  class:errrow={state.tone === "err"}
                  style={gridStyle}
                  data-device={device.id}
                  role="button"
                  tabindex="0"
                  onclick={() => open(device)}
                  onkeydown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      open(device);
                    }
                  }}
                >
                  <div class="dev-cell">
                    <span class="dev-ico" class:ok={state.tone === "ok"} class:acc={state.tone === "acc"} class:warn={state.tone === "warn"}>
                      <Icon name={iconOf(device)} sm={false} />
                      <span class="ico-dot dot {state.dot}"></span>
                    </span>
                    <div class="ell">
                      <div class="dev-name ell">{nameOf(device)}</div>
                      <div class="faint ell mono" style="font-size:10px">{subLine}</div>
                    </div>
                  </div>
                  <div>
                    <span class="chip {badge.tone}" data-product-badge>{badge.label}</span>
                  </div>
                  <div>
                    <span class="chip {state.tone}"><span class="dot {state.dot}"></span>{state.word}</span>
                  </div>
                  <div class="mono faint ver-cell" title={version}>{version}</div>
                  <div class="dev-acts">
                    {#if canFlash(device)}
                      <button type="button" class="btn sm pri" onclick={(e) => flash(e, device)}>
                        <Icon name="bolt" />Flash
                      </button>
                    {:else}
                      {#if supportsLocate(device)}
                        <button
                          type="button"
                          class="btn sm quiet"
                          title="Flash status ring to locate board"
                          disabled={locatingId === device.id}
                          onclick={(e) => locateDevice(e, device)}
                        >
                          <Icon name="locate" />{locatingId === device.id ? "…" : "Locate"}
                        </button>
                      {/if}
                      {#if device.presence === "online" && device.app_url}
                        <button
                          type="button"
                          class="btn sm quiet"
                          title="Open device web UI"
                          onclick={(e) => {
                            e.stopPropagation();
                            void call("board.open_url", { id: device.id, url: device.app_url }).catch(() => {});
                          }}
                        >
                          <Icon name="external" />Web UI
                        </button>
                      {/if}
                    {/if}
                  </div>
                </div>
              {/each}
            {/each}
          </div>
        </div>
      {/if}
    </section>

    {#if showActivity}
      <section class="panel fill" data-panel="activity">
        <div class="ph">
          <h2>System Log</h2>
          <span class="chip neu">{events.length} events</span>
          <span class="grow"></span>
          <button type="button" class="btn sm quiet" onclick={() => go("logs")}>Open Full Atlas Logs</button>
          <button type="button" class="btn sm quiet" onclick={() => (showActivity = false)}>Hide</button>
        </div>
        <div class="pb lines" style="flex:1;min-height:0">
          {#each events as event, i (`${i}-${event.text}`)}
            <div class="ln">
              <span class="t">{event.time}</span>
              <span class="lv-{event.level}">{event.level}</span>
              <span>{event.text}</span>
            </div>
          {:else}
            <div class="faint" style="padding:10px 0">No device events recorded yet.</div>
          {/each}
        </div>
      </section>
    {/if}
  </Page>
{/if}

<style>
  .tr.dev {
    cursor: pointer;
    min-height: 46px;
    padding-top: 6px;
    padding-bottom: 6px;
  }
  .hc {
    position: relative;
    display: flex;
    align-items: center;
    user-select: none;
  }
  .col-grip {
    position: absolute;
    left: -6px;
    top: 2px;
    bottom: 2px;
    width: 8px;
    cursor: col-resize;
    border-left: 1px solid transparent;
  }
  .col-grip:hover {
    border-left-color: var(--accent);
  }
  .dev-cell {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .dev-ico {
    position: relative;
    width: 30px;
    height: 30px;
    border-radius: 6px;
    display: grid;
    place-items: center;
    background: var(--inset);
    border: 1px solid var(--hairline);
    color: var(--fg-muted);
    flex: none;
  }
  .dev-ico.ok {
    border-color: var(--ok-border, var(--hairline));
    color: var(--fg);
  }
  .dev-ico.acc {
    color: var(--accent-text);
  }
  .ico-dot {
    position: absolute;
    right: -2px;
    bottom: -2px;
    width: 8px;
    height: 8px;
    box-shadow: 0 0 0 2px var(--glass);
  }
  .dev-name {
    font-weight: 600;
    color: var(--fg);
  }
  .ver-cell {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11px;
  }
  .dev-acts {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 5px;
  }
</style>
