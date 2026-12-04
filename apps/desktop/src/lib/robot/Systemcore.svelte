<script lang="ts">
  // Live F6 SystemCore controller screen:
  // - Honest state presentation (ZERO dimmed paywall / fake grayed overlay behind missing Orion!)
  // - One-click "Install Orion" auto-resolves the built-in .ipk and uses automatic data-driven
  //   SSH login (`systemcore` -> `admin` -> `root` with pure-Rust russh Curve25519 KEX)
  // - Dismissible notices
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import Notice from "../ui/Notice.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import { app, breadcrumb, inventory } from "../stores/app.svelte";
  import { nameOf, stateOf } from "../devices/state";

  let { id }: { id: string } = $props();

  type ProductOffer = {
    name: string;
    version: string;
    installed_version: string | null;
    offer: "install" | "update" | "current";
    description: string | null;
  };
  type BehindBoard = {
    port: string;
    serial: string | null;
    models: string[];
  };
  type ResourceItem = { name: string; kind: string; state: string } | string;
  type HardwareReading = {
    name: string;
    number: number | null;
    text: string | null;
    unit: string | null;
  };
  type HardwareDevice = {
    name: string;
    shown: string;
    kind: string | null;
    state: string | null;
    health: string | null;
    readings: HardwareReading[];
  };
  type ControllerStatus = {
    id: string;
    host: string;
    orion_installed: boolean;
    orion_version: string | null;
    orion_reachable: boolean;
    gateway: boolean;
    node: { name: string; state: string | null; clock: string | null; recovery_why: string | null } | null;
    resources: ResourceItem[];
    products: ProductOffer[];
    boards_behind: BehindBoard[];
    hardware?: HardwareDevice[];
    ssh_error: string | null;
  };

  const device = $derived(inventory().devices.find((d) => d.id === id));
  const word = $derived(device ? stateOf(device) : undefined);
  const teamNum = $derived(device?.identity.attributes["team"] ?? device?.serial ?? id.split(":")[1] ?? "—");

  let status = $state<ControllerStatus | null>(null);
  let loading = $state(false);
  let busy = $state("");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let confirmRemove = $state(false);

  // Optional SSH overrides (leave user blank so Atlas automatically tries systemcore -> admin -> root).
  let sshUser = $state("");
  let sshPassword = $state("");
  let sshKey = $state("");
  let catalogDir = $state("");

  async function refresh() {
    if (!device) return;
    loading = true;
    try {
      status = await call<ControllerStatus>("controller.status", {
        id,
        user: sshUser.trim() || undefined,
        password: sshPassword || undefined,
        key: sshKey.trim() || undefined,
        catalog_dir: catalogDir.trim() || undefined,
      });
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (app.ready && device) {
      void refresh();
    }
  });

  async function installOrion() {
    busy = "install";
    notice = { tone: "info", text: "Installing complete SystemCore bundle (Orion + Lemnos Telemetry + Gateway + Config) over SSH…" };
    breadcrumb(`controller.install ${id}`);
    try {
      const res = await call<ControllerStatus | { installed: boolean; name?: string; packages?: string[]; version?: string } | null>(
        "controller.install",
        {
          id,
          user: sshUser.trim() || undefined,
          password: sshPassword || undefined,
          key: sshKey.trim() || undefined,
        },
      );
      if (res) {
        const pkgSummary = "packages" in res && Array.isArray(res.packages) && res.packages.length > 0
          ? res.packages.join(", ")
          : "SystemCore Orion + Lemnos + Gateway bundle";
        notice = { tone: "ok", text: `Installed and started: ${pkgSummary}.` };
        await refresh();
      }
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function removeOrion() {
    busy = "remove";
    confirmRemove = false;
    notice = null;
    breadcrumb(`controller.remove ${id}`);
    try {
      const res = await call<{ removed?: boolean; package?: string } | null>("controller.remove", {
        id,
        user: sshUser.trim() || undefined,
        password: sshPassword || undefined,
        key: sshKey.trim() || undefined,
      });
      notice = { tone: "ok", text: `Removed SystemCore bundle${res?.package ? ` (${res.package})` : ""}.` };
      await refresh();
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function productAction(name: string, remove: boolean) {
    busy = `prod:${name}`;
    notice = null;
    try {
      await call(remove ? "controller.remove_product" : "controller.install_product", {
        id,
        name,
        user: sshUser.trim() || undefined,
        password: sshPassword || undefined,
        key: sshKey.trim() || undefined,
        catalog_dir: catalogDir.trim() || undefined,
      });
      notice = { tone: "ok", text: `${remove ? "Removed" : "Installed"} ${name}.` };
      await refresh();
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function flashBehind(board: BehindBoard) {
    busy = `flash:${board.port}`;
    notice = null;
    try {
      const res = await call<{ ok?: boolean; detail?: string; port?: string } | null>("controller.flash_behind", {
        id,
        port: board.port,
      });
      if (res) {
        notice = { tone: "ok", text: res.detail ?? `Flashed board on controller port ${board.port}.` };
        await refresh();
      }
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  const hasOrion = $derived(
    status !== null
      ? Boolean(status.orion_installed || status.orion_reachable)
      : device?.orion_ready === true,
  );
  const checkingInitial = $derived(loading && status === null && device?.orion_ready === undefined);
  const coreBundleProducts = $derived(
    (status?.products ?? []).filter((p) => p.name.startsWith("systemcore-")),
  );
  const extraProducts = $derived(
    (status?.products ?? []).filter((p) => !p.name.startsWith("systemcore-")),
  );
  const bundleNeedsUpdate = $derived(coreBundleProducts.some((p) => p.offer !== "current"));
  const hwDevices = $derived(status?.hardware ?? []);

  function fmtReading(r: HardwareReading): string {
    if (r.text !== null && r.text !== undefined) return r.text;
    if (r.number !== null && r.number !== undefined) {
      const n = Math.abs(r.number) >= 100 ? r.number.toFixed(0) : Number.isInteger(r.number) ? String(r.number) : r.number.toFixed(1);
      return r.unit ? `${n} ${r.unit}` : n;
    }
    return "—";
  }
</script>

{#if !app.ready}
  <Page title="Controller" crumb="Controllers /" grid="grid-template-columns:minmax(0,1fr); grid-template-rows:120px minmax(0,1fr);">
    <section class="panel"><div class="pb"><Skel rows={2} row="" style="height:26px" /></div></section>
    <section class="panel"><div class="pb"><Skel rows={5} row="" style="height:24px" /></div></section>
  </Page>
{:else if !device}
  <Page title="Controller" crumb="Controllers /" grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);">
    <section class="panel">
      <div class="pb" style="display:flex;min-height:0">
        <div class="empty-box" style="margin:auto"><div>Atlas has no record of this controller.</div></div>
      </div>
    </section>
  </Page>
{:else}
  <Page
    title={nameOf(device)}
    crumb="Controllers /"
    grid={hasOrion
      ? hwDevices.length > 0
        ? "grid-template-rows:auto auto minmax(0,1fr); grid-template-columns:minmax(0,1fr) minmax(0,1fr);"
        : "grid-template-rows:auto minmax(0,1fr); grid-template-columns:minmax(0,1fr) minmax(0,1fr);"
      : "grid-template-rows:auto minmax(0,1fr); grid-template-columns:minmax(0,1fr);"}
  >
    {#snippet chips()}
      {#if checkingInitial}
        <span class="chip info" data-orion-state="checking"><span class="dot spin"></span>Checking Orion…</span>
      {:else if hasOrion}
        <span class="chip ok" data-orion-state="installed"><span class="dot ok pulse"></span>Orion live</span>
      {:else if word}
        <span class="chip {word.tone}" data-orion-state="absent"><span class="dot {word.dot}"></span>{word.word}</span>
      {/if}
      <span class="chip neu mono">Team {teamNum}</span>
      <span class="chip neu mono">{status?.host ?? device.ip ?? device.identity.address}</span>
      {#if status?.orion_version}
        <span class="chip neu mono">Orion {status.orion_version}</span>
      {/if}
    {/snippet}

    {#snippet actions()}
      <button type="button" class="btn quiet" disabled={loading || !!busy} onclick={refresh}>
        <Icon name="retry" />Refresh
      </button>
      {#if !checkingInitial}
        {#if !hasOrion}
          <button type="button" class="btn pri" data-controller-install disabled={!!busy} onclick={installOrion}>
            <Icon name="download" />{busy === "install" ? "Installing Bundle…" : "Install SystemCore Bundle"}
          </button>
        {:else if confirmRemove}
          <button type="button" class="btn danger" data-controller-remove-confirm disabled={!!busy} onclick={removeOrion}>Confirm remove</button>
          <button type="button" class="btn quiet" onclick={() => (confirmRemove = false)}>Cancel</button>
        {:else}
          <button type="button" class="btn {bundleNeedsUpdate ? 'pri' : 'quiet'}" data-controller-install disabled={!!busy} onclick={installOrion}>
            <Icon name="download" />{busy === "install" ? "Updating Bundle…" : "Update SystemCore Bundle"}
          </button>
          <button type="button" class="btn danger" data-controller-remove disabled={!!busy} onclick={() => (confirmRemove = true)}>Remove Bundle</button>
        {/if}
      {/if}
    {/snippet}

    <!-- Top Vitals & Controller Identity Card -->
    <section class="panel" style="grid-column:1/-1" data-panel="controller-summary">
      <div class="ph">
        <h2>Controller Overview</h2>
        <span class="chip neu">SystemCore</span>
        <span class="grow"></span>
        {#if !IS_WEB_MODE && hasOrion && (status?.host || device.ip)}
          <button
            type="button"
            class="btn sm pri"
            data-open-atlas-web
            onclick={() => call("board.open_url", { url: `http://${status?.host ?? device.ip}:5808` }).catch(() => {})}
          >
            <Icon name="external" />Open Atlas Web UI (:5808)
          </button>
        {/if}
        {#if device.ip}
          <button type="button" class="btn sm quiet" onclick={() => call("board.open_url", { url: `http://${device.ip}:4800` }).catch(() => {})}>
            <Icon name="external" />Open Controller Web
          </button>
        {/if}
      </div>
      <div class="pb flush tiles">
        <div class="tile">
          <div class="lbl">Team Number</div>
          <div class="val mono">{teamNum}</div>
          <div class="foot">FRC Robot Controller</div>
        </div>
        <div class="tile">
          <div class="lbl">Address</div>
          <div class="val mono" style="font-size:15px">{status?.host ?? device.ip ?? device.identity.address}</div>
          <div class="foot">USB / Ethernet · SSH :22</div>
        </div>
        <div class="tile">
          <div class="lbl">Orion &amp; Gateway</div>
          <div class="val" style="font-size:15px">{checkingInitial ? "Checking…" : hasOrion ? "Running" : "Not installed"}</div>
          <div class="foot">{status?.node?.name ?? (checkingInitial ? "Probing Orion :9200 & SSH…" : hasOrion ? "Orion :9200 active" : "Ready for 1-click install")}</div>
        </div>
        <div class="tile">
          <div class="lbl">Packages &amp; Boards</div>
          <div class="val mono" style="font-size:15px">
            {hasOrion ? `${status?.products.length ?? 0} pkgs · ${status?.boards_behind.length ?? 0} boards` : "—"}
          </div>
          <div class="foot">{hasOrion ? `${status?.resources.length ?? 0} Orion resources` : "Available after Orion setup"}</div>
        </div>
      </div>

      {#if notice}
        <div data-controller-notice>
          <Notice
            tone={notice.tone}
            text={notice.text}
            spinning={busy === "install"}
            style="margin:8px 12px"
            ondismiss={() => (notice = null)}
          />
        </div>
      {/if}

      <details class="ssh-fold">
        <summary class="faint">SSH credentials &amp; package catalog (automatic by default)</summary>
        <div class="ssh-grid">
          <input class="inp mono" placeholder="SSH user (auto: systemcore / admin / root)" bind:value={sshUser} />
          <input class="inp mono" type="password" placeholder="SSH password (optional)" bind:value={sshPassword} />
          <input class="inp mono" placeholder="Private key path (optional)" bind:value={sshKey} />
          <input class="inp mono" placeholder="Product .ipk catalog dir (auto-detected)" bind:value={catalogDir} />
        </div>
      </details>
    </section>

    {#if !hasOrion}
      <!-- Clean, Honest Setup Prompt when Orion is Not Installed (ZERO dimmed fake data!) -->
      <section class="panel fill" data-panel="controller-setup">
        <div class="ph">
          <h2>Orion &amp; Gateway Setup</h2>
          <span class="chip neu">Optional controller package</span>
        </div>
        <div class="setup-body">
          <div class="setup-card">
            <div class="setup-icon"><Icon name="link" sm={false} /></div>
            <h3>Install Orion on {nameOf(device)}</h3>
            <p class="muted">
              Orion turns this SystemCore into a Prometheus gateway node — exposing live robot resources,
              controller `.ipk` product packages, and USB-connected coprocessors (like Raze cameras) directly inside Atlas.
            </p>
            <ul class="setup-list faint">
              <li>Installs the complete SystemCore bundle (<code>orion</code>, <code>lemnos</code>, <code>lemnosd</code>, <code>lemnos-orion</code>, <code>config</code>, plus Atlas On-Board Web UI <code>:5808</code> when present) in one atomic <code>opkg install</code> over pure-Rust SSH (never reflashes SystemCore OS).</li>
              <li>Runs <code>systemd-sysusers</code> and automatically enables &amp; starts <code>orion-comm</code>, <code>orion-node</code>, <code>lemnosd</code>, <code>lemnos-orion</code>, <code>atlas-gateway</code>, and <code>helios-api</code>.</li>
              <li>Unlocks live SystemCore CPU/RAM/thermal/network/USB telemetry, browser Fleet Hub at <code>:5808</code>, and USB-attached coprocessor management.</li>
            </ul>
            {#if status?.ssh_error}
              <Notice tone="warn" text={`SSH probe note: ${status.ssh_error}`} dismissible={false} />
            {/if}
            <div style="display:flex;gap:8px;margin-top:4px">
              <button type="button" class="btn pri" data-controller-install-card disabled={!!busy} onclick={installOrion}>
                <Icon name="download" />{busy === "install" ? "Installing SystemCore Bundle…" : "Install SystemCore Bundle"}
              </button>
              <button type="button" class="btn quiet" disabled={loading || !!busy} onclick={refresh}>
                <Icon name="retry" />Re-check status
              </button>
            </div>
          </div>
        </div>
      </section>
    {:else}
      <!-- Full-width Live SystemCore Hardware Vitals (when Lemnos telemetry answers over Orion) -->
      {#if hwDevices.length > 0}
        <section class="panel" style="grid-column:1/-1" data-panel="controller-hardware">
          <div class="ph">
            <h2>Live Controller Hardware Telemetry</h2>
            <span class="chip ok mono">{hwDevices.length} Lemnos devices</span>
            <span class="grow"></span>
            <span class="faint mono" style="font-size:10.5px">via lemnosd · lemnos-orion</span>
          </div>
          <div class="pb hw-grid">
            {#each hwDevices as dev (dev.name)}
              <div class="hw-card">
                <div class="hw-head">
                  <b>{dev.shown}</b>
                  <span class="chip {dev.health === 'ok' || dev.state === 'running' ? 'ok' : 'neu'} mono">
                    {dev.health ?? dev.state ?? "live"}
                  </span>
                </div>
                <div class="hw-readings">
                  {#each dev.readings.slice(0, 6) as r (r.name)}
                    <div class="hw-row">
                      <span class="faint mono">{r.name}</span>
                      <span class="mono">{fmtReading(r)}</span>
                    </div>
                  {/each}
                </div>
              </div>
            {/each}
          </div>
        </section>
      {/if}

      <!-- Left: Orion Resources & Products (.ipk) -->
      <section class="panel fill" data-panel="controller-products">
        <div class="ph">
          <h2>Orion Resources &amp; Extensions</h2>
          <span class="grow"></span>
          {#if status}<span class="chip neu">{status.resources.length} resources</span>{/if}
        </div>
        <div class="pb fill" style="gap:8px;overflow-y:auto">
          {#if status?.resources.length}
            <div style="display:flex;flex-wrap:wrap;gap:4px">
              {#each status.resources as res, idx (typeof res === "string" ? res : `${res.name}-${idx}`)}
                <span class="chip ok mono">{typeof res === "string" ? res : res.name}</span>
              {/each}
            </div>
          {/if}

          <div style="display:flex;flex-direction:column;gap:6px">
            {#each extraProducts as prod (prod.name)}
              <div class="prod-row" data-product={prod.name}>
                <div style="min-width:0">
                  <div style="display:flex;align-items:center;gap:6px">
                    <b>{prod.name}</b>
                    <span class="chip {prod.offer === 'current' ? 'ok' : prod.offer === 'update' ? 'warn' : 'neu'} mono">
                      {prod.installed_version ?? prod.version}
                    </span>
                  </div>
                  <div class="faint ell" style="font-size:10.5px">{prod.description ?? "Controller extension package"}</div>
                </div>
                <span class="sp"></span>
                {#if prod.offer === "current"}
                  <button type="button" class="btn sm quiet" disabled={!!busy} onclick={() => productAction(prod.name, true)}>Remove</button>
                {:else}
                  <button type="button" class="btn sm pri" disabled={!!busy} onclick={() => productAction(prod.name, false)}>
                    {prod.offer === "update" ? "Update" : "Install"}
                  </button>
                {/if}
              </div>
            {:else}
              {#if coreBundleProducts.length === 0}
                <div class="empty-box" style="margin:0"><div>All core SystemCore services are active.</div></div>
              {/if}
            {/each}
          </div>

          {#if coreBundleProducts.length > 0}
            <details class="adv-pkgs">
              <summary class="faint">Advanced Packages ({coreBundleProducts.length} core bundle .ipk modules)</summary>
              <div style="display:flex;flex-direction:column;gap:6px;margin-top:8px">
                {#each coreBundleProducts as prod (prod.name)}
                  <div class="prod-row" data-product={prod.name}>
                    <div style="min-width:0">
                      <div style="display:flex;align-items:center;gap:6px">
                        <b class="mono" style="font-size:11.5px">{prod.name}</b>
                        <span class="chip {prod.offer === 'current' ? 'ok' : prod.offer === 'update' ? 'warn' : 'neu'} mono">
                          {prod.installed_version ?? prod.version}
                        </span>
                      </div>
                      <div class="faint ell" style="font-size:10.5px">{prod.description ?? "Core SystemCore bundle component"}</div>
                    </div>
                    <span class="sp"></span>
                    {#if prod.offer === "current"}
                      <button type="button" class="btn sm quiet" disabled={!!busy} onclick={() => productAction(prod.name, true)}>Remove</button>
                    {:else}
                      <button type="button" class="btn sm quiet" disabled={!!busy} onclick={() => productAction(prod.name, false)}>
                        {prod.offer === "update" ? "Update" : "Install"}
                      </button>
                    {/if}
                  </div>
                {/each}
              </div>
            </details>
          {/if}
        </div>
      </section>

      <!-- Right: Boards Behind Gateway -->
      <section class="panel fill" data-panel="controller-behind">
        <div class="ph">
          <h2>Boards Behind Controller Gateway</h2>
          <span class="grow"></span>
          {#if status}<span class="chip neu">{status.boards_behind.length} USB ports</span>{/if}
        </div>
        <div class="pb fill" style="gap:8px;overflow-y:auto">
          {#each status?.boards_behind ?? [] as board (board.port)}
            <div class="prod-row" data-behind-board={board.port}>
              <div style="min-width:0">
                <div style="display:flex;align-items:center;gap:6px">
                  <b class="mono">USB {board.port}</b>
                  <span class="chip info">{board.models.join(", ") || "Bootloader board"}</span>
                </div>
                <div class="faint mono" style="font-size:10.5px">{board.serial ?? "USB boot-ROM"}</div>
              </div>
              <span class="sp"></span>
              <button type="button" class="btn sm pri" data-flash-behind={board.port} disabled={!!busy} onclick={() => flashBehind(board)}>
                <Icon name="bolt" />{busy === `flash:${board.port}` ? "Flashing…" : "Flash"}
              </button>
            </div>
          {:else}
            <div class="empty-box" style="margin:0">
              <Icon name="chip" sm={false} />
              <div>No boards in USB boot mode detected behind this controller's USB ports.</div>
            </div>
          {/each}
        </div>
      </section>
    {/if}
  </Page>
{/if}

<style>
  .ssh-fold {
    border-top: 1px solid var(--hairline);
    padding: 6px 12px;
    background: var(--inset);
    font-size: 11px;
  }
  .ssh-fold summary {
    cursor: pointer;
    user-select: none;
  }
  .ssh-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 6px;
    margin-top: 8px;
  }
  .setup-body {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
    overflow-y: auto;
  }
  .setup-card {
    max-width: 520px;
    width: 100%;
    padding: 20px 22px;
    border-radius: 8px;
    border: 1px solid var(--glass-border);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .setup-icon {
    width: 34px;
    height: 34px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    background: var(--accent-tint);
    color: var(--accent-text);
  }
  .setup-card h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .setup-card p {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
  }
  .setup-list {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11.5px;
    line-height: 1.45;
  }
  .prod-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--inset);
  }
  .hw-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(185px, 1fr));
    gap: 8px;
  }
  .hw-card {
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .hw-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-size: 12px;
  }
  .hw-readings {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .hw-row {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
  }
  .adv-pkgs {
    margin-top: 6px;
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11.5px;
  }
  .adv-pkgs summary {
    cursor: pointer;
    user-select: none;
    font-weight: 500;
  }
</style>
