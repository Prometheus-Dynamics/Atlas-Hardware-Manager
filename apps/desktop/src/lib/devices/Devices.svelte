<script lang="ts">
  // Unified Fleet / All Devices view:
  // - Single clean status display next to device icon (no duplicate State column, no Watching chip)
  // - Every column boundary drags; the widths are saved and kept at every window width
  // - Real `board.locate` action (only shown on boards that support locate / pixels/1 ring)
  // - Resizable & expandable System Log drawer
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import Notice from "../ui/Notice.svelte";
  import { call } from "../api/client";
  import { HAS_DESKTOP_TOOLS, IS_WEB_MODE } from "../api/mode";
  import type { ActivityLine, Device } from "../api/types";
  import { app, breadcrumb, inventory, scan } from "../stores/app.svelte";
  import { go } from "../stores/route.svelte";
  import { count, eventTime, when } from "../ui/format";
  import { argOf, canFlash, deviceIconOf, isUsbSerialMcu, kindOf, nameOf, pageOf, reachedBy, stateOf } from "./state";
  import { customColorOf, DEVICE_COLORS, getDevicePref, setDevicePref } from "./prefs.svelte";
  import { tree } from "./tree";

  const ONE = "grid-template-columns:minmax(0,1fr)";

  // Column widths (px) the person dragged, saved here and read back at start. The device column takes what is left.
  const COLUMNS_KEY = "atlas.devices.columns.v1";
  const COL_MIN = 104;
  const COL_MAX = 380;
  type Columns = { product: number; version: number; actions: number };
  const COLUMN_DEFAULTS: Columns = { product: 132, version: 176, actions: 164 };
  function loadColumns(): Columns {
    try {
      const saved = JSON.parse(localStorage.getItem(COLUMNS_KEY) ?? "{}") as Partial<Columns>;
      const width = (value: unknown, fallback: number) =>
        typeof value === "number" && value >= COL_MIN && value <= COL_MAX ? Math.round(value) : fallback;
      return {
        product: width(saved.product, COLUMN_DEFAULTS.product),
        version: width(saved.version, COLUMN_DEFAULTS.version),
        actions: width(saved.actions, COLUMN_DEFAULTS.actions),
      };
    } catch {
      return { ...COLUMN_DEFAULTS };
    }
  }
  const saved = loadColumns();
  let colProduct = $state(saved.product);
  let colVersion = $state(saved.version);
  let colActions = $state(saved.actions);
  let draggingCol = $state<"" | "product" | "version" | "actions">("");
  function saveColumns() {
    try {
      localStorage.setItem(COLUMNS_KEY, JSON.stringify({ product: colProduct, version: colVersion, actions: colActions }));
    } catch {
      // Storage unavailable (private/sandboxed context): the widths last until the page closes.
    }
  }

  const gridStyle = $derived(
    `--col-prod:${colProduct}px;--col-ver:${colVersion}px;--col-acts:${colActions}px`,
  );

  function startColResize(event: PointerEvent, which: "product" | "version" | "actions") {
    event.preventDefault();
    event.stopPropagation();
    const target = event.currentTarget as HTMLElement | null;
    target?.setPointerCapture?.(event.pointerId);
    draggingCol = which;
    const startX = event.clientX;
    const startW = which === "product" ? colProduct : which === "version" ? colVersion : colActions;
    const onMove = (e: PointerEvent) => {
      const dx = e.clientX - startX;
      // Left edge of a right-hand column: moving left widens that column, moving right narrows it.
      const next = Math.max(COL_MIN, Math.min(COL_MAX, Math.round(startW - dx)));
      if (which === "product") colProduct = next;
      else if (which === "version") colVersion = next;
      else colActions = next;
    };
    const cleanup = () => {
      draggingCol = "";
      saveColumns();
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", cleanup);
      window.removeEventListener("pointercancel", cleanup);
      window.removeEventListener("blur", cleanup);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", cleanup);
    window.addEventListener("pointercancel", cleanup);
    window.addEventListener("blur", cleanup);
  }

  // Resizable & expandable System Log drawer
  let showActivity = $state(false);
  let logExpanded = $state(false);
  let logHeight = $state(190);
  let draggingLog = $state(false);

  function startLogResize(event: PointerEvent) {
    event.preventDefault();
    const target = event.currentTarget as HTMLElement | null;
    target?.setPointerCapture?.(event.pointerId);
    draggingLog = true;
    const startY = event.clientY;
    const startH = logHeight;
    const onMove = (e: PointerEvent) => {
      const dy = startY - e.clientY;
      logHeight = Math.max(110, Math.min(540, Math.round(startH + dy)));
      logExpanded = false;
    };
    const cleanup = () => {
      draggingLog = false;
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", cleanup);
      window.removeEventListener("pointercancel", cleanup);
      window.removeEventListener("blur", cleanup);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", cleanup);
    window.addEventListener("pointercancel", cleanup);
    window.addEventListener("blur", cleanup);
  }

  const pageGrid = $derived.by(() => {
    if (!showActivity) return ONE;
    if (logExpanded) return "grid-template-rows: minmax(140px, 0.42fr) minmax(240px, 0.58fr); grid-template-columns: minmax(0,1fr);";
    return `grid-template-rows: minmax(0,1fr) ${logHeight}px; grid-template-columns: minmax(0,1fr);`;
  });

  type Group = { title: string; rows: Device[] };

  const all = $derived(inventory());
  const groups = $derived.by((): Group[] => {
    const t = tree(all);
    return [
      { title: "Controllers", rows: t.controllers },
      { title: "Boards & sensors", rows: t.boards },
      ...(HAS_DESKTOP_TOOLS
        ? [
            { title: "Bootloader devices", rows: t.bootloaders },
            { title: "Removable disks", rows: t.disks },
          ]
        : []),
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

  let editingId = $state("");
  let editNameDraft = $state("");
  let editColorDraft = $state("");

  function openCustomize(event: MouseEvent, device: Device) {
    event.stopPropagation();
    if (editingId === device.id) {
      editingId = "";
      return;
    }
    const pref = getDevicePref(device.id);
    editingId = device.id;
    editNameDraft = pref.name ?? "";
    editColorDraft = pref.color ?? "";
  }

  function saveCustomize(event: Event, id: string) {
    event.stopPropagation();
    setDevicePref(id, { name: editNameDraft, color: editColorDraft });
    editingId = "";
  }

  function supportsLocate(device: Device): boolean {
    if (device.presence !== "online") return false;
    if (device.role === "controller") return false;
    if (device.identity.state === "boot-rom" || device.identity.state === "removable-disk") return false;
    if (isUsbSerialMcu(device)) return false;
    const idLo = device.id.toLowerCase();
    const modelLo = (device.model_name ?? device.identity.model ?? "").toLowerCase();
    return idLo.startsWith("raze:") || idLo.startsWith("simulated:") || modelLo.includes("raze");
  }

  let locatingId = $state("");
  let forgettingId = $state("");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  async function forgetDevice(event: MouseEvent, device: Device) {
    event.stopPropagation();
    if (forgettingId || device.presence !== "offline") return;
    forgettingId = device.id;
    breadcrumb(`forget offline device ${device.id}`);
    try {
      await call("device.forget", { id: device.id });
      notice = { tone: "ok", text: `Forgot offline device ${nameOf(device)}.` };
    } catch (e) {
      notice = { tone: "err", text: `Could not forget ${nameOf(device)}: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      forgettingId = "";
    }
  }

  // Every offline record not placed in a robot, the ones the list folds away included: they have no row of their own.
  const forgettable = $derived(all.devices.filter((device) => device.presence === "offline" && device.robot === null).length);
  let forgettingAll = $state(false);
  async function forgetAllOffline(event: MouseEvent) {
    event.stopPropagation();
    if (forgettingAll) return;
    forgettingAll = true;
    breadcrumb("forget all offline devices");
    try {
      const reply = (await call("device.forget_offline")) as { forgotten: string[] };
      notice = { tone: "ok", text: `Forgot ${count(reply.forgotten.length, "offline device")}.` };
    } catch (e) {
      notice = { tone: "err", text: `Could not forget the offline devices: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      forgettingAll = false;
    }
  }

  async function locateDevice(event: MouseEvent, device: Device) {
    event.stopPropagation();
    if (locatingId) return;
    locatingId = device.id;
    breadcrumb(`locate ${device.id} from devices`);
    try {
      const reply = await call<string>("board.locate", { id: device.id });
      notice = { tone: "ok", text: `${nameOf(device)}: ${reply || "Locate flash sent."}` };
    } catch (e) {
      notice = { tone: "err", text: `${nameOf(device)}: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      setTimeout(() => {
        if (locatingId === device.id) locatingId = "";
      }, 1400);
    }
  }

  const events = $derived.by(() => {
    const label = (text: string) =>
      links.reduce((out, link) => out.replace(new RegExp(`(^|\\s)${link.id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?=$|[\\s,])`, "g"), `$1${link.label}`), text);
    const now = failing.map((problem) => ({
      time: "now",
      level: "warn",
      text: `Looking on ${problem.label} is failing (${problem.error}). ${problem.next}.`,
    }));
    const happened = all.activity.slice(0, 40).map((line: ActivityLine) => ({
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
        <span class="chip warn" data-scan="off"><span class="dot warn"></span>Scan paused</span>
      {/if}
      <button type="button" class="btn sm" data-scan-now disabled={paused || scanningNow} onclick={scanNow}>
        <Icon name="retry" />{scanningNow ? "Scanning…" : "Scan now"}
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
  <Page title="Devices" crumb="" grid={pageGrid}>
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
          <div class="tr h res-head dev-grid" style={gridStyle}>
            <div class="hc">Device &amp; Connection</div>
            <div class="hc">
              <span
                class="col-grip"
                class:active={draggingCol === "product"}
                role="separator"
                aria-orientation="vertical"
                aria-label="Resize OS/Product column"
                onpointerdown={(e) => startColResize(e, "product")}
              ></span>
              OS / Product
            </div>
            <div class="hc">
              <span
                class="col-grip"
                class:active={draggingCol === "version"}
                role="separator"
                aria-orientation="vertical"
                aria-label="Resize Version column"
                onpointerdown={(e) => startColResize(e, "version")}
              ></span>
              Version
            </div>
            <div class="hc" style="justify-content:flex-end">
              <span
                class="col-grip"
                class:active={draggingCol === "actions"}
                role="separator"
                aria-orientation="vertical"
                aria-label="Resize Actions column"
                onpointerdown={(e) => startColResize(e, "actions")}
              ></span>
              Actions
            </div>
          </div>
          <div class="rows">
            {#each groups as group (group.title)}
              <div class="tr g grp">
                <span class="g-title">{group.title}</span>
                {#if group.title === "Offline" && forgettable > 0}
                  <button type="button" class="btn sm quiet" data-forget-offline disabled={forgettingAll} onclick={forgetAllOffline}>
                    <Icon name="trash" />{forgettingAll ? "Forgetting…" : "Forget all offline"}
                  </button>
                {/if}
              </div>
              {#each group.rows as device (device.id)}
                {@const state = stateOf(device)}
                {@const badge = productBadge(device)}
                {@const ccol = customColorOf(device.id)}
                {@const reached = reachedBy(device, links, nameById)}
                {@const version = device.default_version ?? device.identity.versions["os"] ?? device.identity.versions["firmware"] ?? "—"}
                {@const subLine =
                  device.presence === "offline"
                    ? `Last seen ${when(device.last_seen_ms, app.now)}`
                    : [device.ip ?? kindOf(device), ...reached].filter(Boolean).join(" · ") || device.identity.address || device.id}
                <div
                  class="tr dev dev-grid"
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
                    <span
                      class="dev-ico"
                      class:ok={!ccol && state.tone === "ok"}
                      class:acc={!ccol && state.tone === "acc"}
                      class:warn={!ccol && state.tone === "warn"}
                      style={ccol ? `color:${ccol};border-color:${ccol}66;background:${ccol}18` : ""}
                    >
                      <Icon name={deviceIconOf(device)} sm={false} />
                      <span class="ico-dot dot {state.dot}"></span>
                    </span>
                    <div class="ell" style="min-width:0">
                      <div class="dev-name-row">
                        <span class="dev-name ell">{nameOf(device)}</span>
                        <span class="state-inline {state.tone}">{state.word}</span>
                      </div>
                      <div class="faint ell mono" style="font-size:10px">{subLine}</div>
                    </div>
                  </div>
                  <div style="min-width:0;overflow:hidden">
                    <span class="chip {badge.tone}" style="max-width:100%" data-product-badge><span class="ell">{badge.label}</span></span>
                  </div>
                  <div class="mono faint ver-cell" title={version}>{version}</div>
                  <div class="dev-acts">
                    <button
                      type="button"
                      class="btn sm quiet"
                      title="Customize device name & icon color"
                      data-customize-device={device.id}
                      onclick={(e) => openCustomize(e, device)}
                    >
                      <Icon name="edit" />
                    </button>
                    {#if canFlash(device)}
                      <button type="button" class="btn sm pri" onclick={(e) => flash(e, device)}>
                        <Icon name="bolt" />Flash
                      </button>
                    {:else}
                      {#if supportsLocate(device)}
                        <button
                          type="button"
                          class="btn sm quiet"
                          title="Flash LED ring to physically locate board"
                          disabled={locatingId === device.id}
                          onclick={(e) => locateDevice(e, device)}
                        >
                          <Icon name="locate" />{locatingId === device.id ? "Flashing…" : "Locate"}
                        </button>
                      {/if}
                      {#if device.presence === "offline"}
                        <button
                          type="button"
                          class="btn sm quiet"
                          title="Remove this offline device from remembered inventory"
                          data-forget-device={device.id}
                          disabled={forgettingId === device.id}
                          onclick={(e) => forgetDevice(e, device)}
                        >
                          <Icon name="trash" />{forgettingId === device.id ? "Forgetting…" : "Forget"}
                        </button>
                      {/if}
                      {#if !IS_WEB_MODE && device.presence === "online" && device.app_url}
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
                {#if editingId === device.id}
                  <div class="cust-bar" role="region" aria-label="Customize device">
                    <input
                      class="inp"
                      style="max-width:220px"
                      placeholder="Custom display name (blank = default)"
                      bind:value={editNameDraft}
                      onkeydown={(e) => {
                        if (e.key === "Enter") saveCustomize(e, device.id);
                        else if (e.key === "Escape") editingId = "";
                      }}
                    />
                    <div class="swatches" role="group" aria-label="Icon color">
                      {#each DEVICE_COLORS as c (c.label)}
                        <button
                          type="button"
                          class="sw-btn"
                          class:on={editColorDraft === c.value}
                          title={c.label}
                          style={c.value ? `background:${c.value}` : ""}
                          onclick={() => (editColorDraft = c.value)}
                        >
                          {#if !c.value}×{/if}
                        </button>
                      {/each}
                    </div>
                    <span class="grow"></span>
                    <button type="button" class="btn sm pri" onclick={(e) => saveCustomize(e, device.id)}>Save</button>
                    <button
                      type="button"
                      class="btn sm quiet"
                      onclick={(e) => {
                        e.stopPropagation();
                        setDevicePref(device.id, { name: "", color: "" });
                        editingId = "";
                      }}
                    >Reset</button>
                    <button type="button" class="btn sm quiet" onclick={() => (editingId = "")}>Cancel</button>
                  </div>
                {/if}
              {/each}
            {/each}
          </div>
        </div>
      {/if}
    </section>

    {#if showActivity}
      <section class="panel fill log-drawer" data-panel="activity">
        <div
          class="drawer-resizer"
          class:active={draggingLog}
          role="separator"
          aria-orientation="horizontal"
          aria-label="Resize System Log drawer"
          onpointerdown={startLogResize}
        ></div>
        <div class="ph">
          <h2>System Log</h2>
          <span class="chip neu">{events.length} events</span>
          <span class="grow"></span>
          <button
            type="button"
            class="btn sm quiet"
            title={logExpanded ? "Restore drawer height" : "Expand drawer"}
            onclick={() => (logExpanded = !logExpanded)}
          >
            <Icon name={logExpanded ? "minimize" : "maximize"} />{logExpanded ? "Restore" : "Expand"}
          </button>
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
  /* The dragged widths hold at every window width; when the window is too narrow for them, a column gives way only
     down to its floor, so nothing spills out of the table. */
  .dev-grid {
    grid-template-columns: minmax(180px, 1fr) minmax(88px, var(--col-prod, 132px)) minmax(88px, var(--col-ver, 176px)) minmax(
        136px,
        var(--col-acts, 164px)
      );
  }
  .tr.g.grp {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .tr.g.grp .g-title {
    flex: 1;
  }
  .tr.dev {
    cursor: pointer;
    min-height: 48px;
    padding-top: 7px;
    padding-bottom: 7px;
    border-left: 2px solid transparent;
    transition: background 110ms ease, border-color 110ms ease;
  }
  /* Override `.tr > * { overflow: hidden }` from atlas.css on `.dev-cell` so the status dot badge
     sitting on the corner of `.dev-ico` is never clipped horizontally or vertically. */
  .tr.dev > .dev-cell {
    overflow: visible;
  }
  .tr.dev:hover {
    background: var(--glass-hover);
    border-left-color: var(--accent);
  }
  .tr.dev:hover .dev-ico {
    border-color: var(--accent);
    color: var(--fg);
  }
  .tr.dev:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  /* `.tr > * { overflow: hidden }` (atlas.css) cut each grip in half: it sits across the column's left edge, so a
     pointer on its middle landed on the cell before it and the column did not drag. */
  .tr.res-head > .hc {
    overflow: visible;
  }
  .hc {
    position: relative;
    display: flex;
    align-items: center;
    user-select: none;
  }
  .col-grip {
    position: absolute;
    left: -8px;
    top: -4px;
    bottom: -4px;
    width: 14px;
    cursor: col-resize;
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 4;
    touch-action: none;
  }
  .col-grip::after {
    content: "";
    width: 2px;
    height: 14px;
    border-radius: 1px;
    background: var(--hairline);
    transition: background 100ms ease, height 100ms ease;
  }
  .col-grip:hover::after,
  .col-grip.active::after {
    background: var(--accent);
    height: 100%;
  }
  .dev-cell {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    overflow: visible;
  }
  .dev-ico {
    position: relative;
    width: 30px;
    height: 30px;
    margin: 2px 3px 2px 0;
    border-radius: var(--r);
    display: grid;
    place-items: center;
    background: var(--inset);
    border: 1px solid var(--hairline);
    color: var(--fg-muted);
    flex: none;
    overflow: visible;
  }
  .dev-ico.ok {
    border-color: var(--glass-border-strong);
    color: var(--fg);
  }
  .dev-ico.acc {
    color: var(--accent-text);
  }
  .ico-dot {
    position: absolute;
    right: -3px;
    bottom: -3px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    z-index: 2;
    box-shadow: 0 0 0 2px var(--glass);
  }
  .dev-name-row {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }
  .dev-name {
    font-weight: 600;
    color: var(--fg);
  }
  .state-inline {
    font-size: 10px;
    font-weight: 600;
    padding: 1px 6px;
    border-radius: 99px;
    background: var(--neutral-bg);
    color: var(--fg-muted);
    flex: none;
  }
  .state-inline.ok {
    background: var(--ok-bg);
    color: var(--ok-fg);
  }
  .state-inline.warn {
    background: var(--warn-bg);
    color: var(--warn-fg);
  }
  .state-inline.err {
    background: var(--err-bg);
    color: var(--err-fg);
  }
  .state-inline.acc {
    background: var(--accent-tint);
    color: var(--accent-text);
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
  .cust-bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 8px 14px;
    background: var(--inset);
    border-bottom: 1px solid var(--hairline);
    border-left: 2px solid var(--accent);
  }
  .swatches {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .sw-btn {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 2px solid var(--glass-border-strong);
    background: var(--glass);
    color: var(--fg-muted);
    font-size: 11px;
    line-height: 1;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
  }
  .sw-btn.on {
    border-color: var(--fg);
    box-shadow: 0 0 0 2px var(--accent);
  }
  .log-drawer {
    position: relative;
  }
  .drawer-resizer {
    position: absolute;
    top: -4px;
    left: 0;
    right: 0;
    height: 8px;
    cursor: row-resize;
    z-index: 6;
    touch-action: none;
  }
  .drawer-resizer::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 50%;
    transform: translateX(-50%);
    width: 44px;
    height: 3px;
    border-radius: 2px;
    background: var(--glass-border-strong);
    transition: background 120ms ease, width 120ms ease;
  }
  .drawer-resizer:hover::after,
  .drawer-resizer.active::after {
    background: var(--accent);
    width: 72px;
  }
</style>
