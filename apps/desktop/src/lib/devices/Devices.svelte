<script lang="ts">
  // Unified Fleet / All Devices view: prominent OS/Product badges (HeliOS next, PhotonVision,
  // raze-bench, SystemCore, ESP32, Bootloader), device type icons, calm live Watching status +
  // Scan now, and on-demand Activity Log drawer (instead of cluttering the bottom).
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import { call } from "../api/client";
  import type { ActivityLine, Device } from "../api/types";
  import { app, breadcrumb, inventory, scan } from "../stores/app.svelte";
  import { go } from "../stores/route.svelte";
  import { count, eventTime, when } from "../ui/format";
  import { argOf, canFlash, isUsbSerialMcu, kindOf, nameOf, pageOf, reachedBy, stateOf } from "./state";
  import { tree } from "./tree";

  const COLUMNS = "grid-template-columns: minmax(0,1.55fr) 136px 158px minmax(0,1.25fr) 104px 72px";
  const ONE = "grid-template-columns:minmax(0,1fr)";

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

  /** Prominent OS / Product badge so PhotonVision vs HeliOS next vs SystemCore vs ESP32 is unmistakable. */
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
          <div class="tr h" style={COLUMNS}>
            <div>Device</div>
            <div>OS / Product</div>
            <div>State</div>
            <div>Reachable by</div>
            <div>Version</div>
            <div></div>
          </div>
          <div class="rows">
            {#each groups as group (group.title)}
              <div class="tr g">{group.title}</div>
              {#each group.rows as device (device.id)}
                {@const state = stateOf(device)}
                {@const badge = productBadge(device)}
                {@const reached = reachedBy(device, links, nameById)}
                {@const version = device.default_version ?? device.identity.versions["os"] ?? device.identity.versions["firmware"] ?? "—"}
                <div
                  class="tr dev"
                  class:off={device.presence === "offline"}
                  class:warnrow={state.tone === "warn"}
                  class:errrow={state.tone === "err"}
                  style={COLUMNS}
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
                    <span class="dev-ico"><Icon name={iconOf(device)} /></span>
                    <div class="ell">
                      <div class="dev-name ell">{nameOf(device)}</div>
                      <div class="faint ell" style="font-size:10px">
                        {device.ip ?? kindOf(device) ?? device.serial ?? device.id}
                      </div>
                    </div>
                  </div>
                  <div>
                    <span class="chip {badge.tone}" data-product-badge>{badge.label}</span>
                  </div>
                  <div>
                    <span class="chip {state.tone}"><span class="dot {state.dot}"></span>{state.word}</span>
                  </div>
                  <div class="ell faint">
                    {#if device.presence === "offline"}
                      last seen {when(device.last_seen_ms, app.now)}
                    {:else}
                      {reached.join(" · ") || device.identity.address || "—"}
                    {/if}
                  </div>
                  <div class="mono faint ell">{version}</div>
                  <div style="justify-content:flex-end">
                    {#if canFlash(device)}
                      <button type="button" class="btn sm pri" onclick={(e) => flash(e, device)}>
                        <Icon name="bolt" />Flash
                      </button>
                    {:else if device.presence === "online" && device.app_url}
                      <button
                        type="button"
                        class="btn sm quiet"
                        onclick={(e) => {
                          e.stopPropagation();
                          void call("open.url", { url: device.app_url }).catch(() => {});
                        }}
                      >
                        Web UI
                      </button>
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
          <h2>System Activity Log</h2>
          <span class="grow"></span>
          <button type="button" class="btn sm quiet" onclick={() => (showActivity = false)}>Hide</button>
        </div>
        <div class="pb lines" style="flex:1;min-height:0">
          {#each events as ev, i (i)}
            <div class="ln">
              <span class="t">{ev.time}</span>
              <span class="lv-{ev.level}">{ev.level}</span>
              <span>{ev.text}</span>
            </div>
          {:else}
            <div class="faint" style="font-size:11px">No recent discovery or action events yet.</div>
          {/each}
        </div>
      </section>
    {/if}
  </Page>
{/if}

<style>
  .tr.dev {
    height: 44px;
    cursor: pointer;
  }
  .dev-cell {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 0;
  }
  .dev-ico {
    width: 28px;
    height: 28px;
    border-radius: 6px;
    border: 1px solid var(--glass-border);
    background: var(--inset);
    color: var(--accent-text);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
  }
  .dev-name {
    font-weight: 600;
    font-size: 12px;
    color: var(--fg);
  }
</style>
