<script lang="ts">
  // Live F6 Controller management screen (SystemCore): installs/updates/removes the Orion +
  // gateway package over pure-Rust SSH, displays live Orion NodeFacts & resources, manages
  // product .ipk packages from catalog, and flashes USB-boot boards behind the controller.
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import { call } from "../api/client";
  import { app, breadcrumb, inventory, logUiError, scan } from "../stores/app.svelte";
  import { nameOf, stateOf } from "../devices/state";
  import { eventTime, size, when } from "../ui/format";

  let { id }: { id: string } = $props();

  type ProductRow = {
    name: string;
    version: string;
    arch: string;
    size: number;
    signed: boolean;
    description: string | null;
    installed_version: string | null;
    offer: "install" | "update" | "current" | string;
  };
  type BehindRow = { port: string; serial: string | null; models: string[] };
  type ControllerStatus = {
    id: string;
    host: string;
    package_available: boolean;
    orion_installed: boolean;
    orion_version: string | null;
    orion_reachable: boolean;
    gateway: boolean;
    node: { name: string; state: string | null; clock: string | null; recovery_why: string | null } | null;
    resources: { name: string; kind: string; state: string }[];
    products: ProductRow[];
    boards_behind: BehindRow[];
    ssh_error: string | null;
  };

  const all = $derived(inventory());
  const device = $derived(all.devices.find((d) => d.id === id));
  const online = $derived(device?.presence === "online");
  const log = $derived(all.activity.filter((line) => line.device === id));
  const worded = (text: string) => (scan()?.links ?? []).reduce((out, link) => out.split(` ${link.id}`).join(` ${link.label}`), text);
  const host = (address: string) => /^[a-z+]+:\/\/([^:/]+)/.exec(address)?.[1] ?? address;

  let status = $state<ControllerStatus | null>(null);
  let loading = $state(false);
  let busy = $state("");
  let said = $state<{ ok: boolean; text: string } | null>(null);
  let confirmRemove = $state(false);

  // Optional SSH credentials for live hardware bootstrap
  let sshUser = $state("admin");
  let sshPassword = $state("");
  let sshKey = $state("");

  const authArgs = () => ({
    id,
    ...(sshUser.trim() ? { user: sshUser.trim() } : {}),
    ...(sshPassword ? { password: sshPassword } : {}),
    ...(sshKey.trim() ? { key: sshKey.trim() } : {}),
  });

  async function refresh() {
    if (!device) return;
    loading = true;
    try {
      status = await call<ControllerStatus>("controller.status", authArgs());
    } catch (error) {
      said = { ok: false, text: error instanceof Error ? error.message : String(error) };
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    const cur = id;
    if (app.ready && device && cur) {
      void refresh();
    }
  });

  async function installOrion() {
    if (busy) return;
    busy = "install";
    said = null;
    breadcrumb(`controller.install on ${id}`);
    try {
      const res = await call<ControllerStatus | { installed: boolean; name: string; version: string } | null>(
        "controller.install",
        authArgs(),
      );
      if (res && "orion_installed" in res) {
        status = res;
        said = { ok: true, text: `Orion ${res.orion_version ?? ""} installed and gateway active.` };
      } else if (res && "installed" in res) {
        said = { ok: true, text: `Installed ${res.name} ${res.version}.` };
        await refresh();
      }
    } catch (error) {
      said = { ok: false, text: error instanceof Error ? error.message : String(error) };
    } finally {
      busy = "";
    }
  }

  async function removeOrion() {
    if (busy) return;
    busy = "remove";
    said = null;
    confirmRemove = false;
    breadcrumb(`controller.remove on ${id}`);
    try {
      const res = await call<ControllerStatus | { removed: boolean }>("controller.remove", authArgs());
      if (res && "orion_installed" in res) {
        status = res;
      } else {
        await refresh();
      }
      said = { ok: true, text: "Removed Orion package from controller." };
    } catch (error) {
      said = { ok: false, text: error instanceof Error ? error.message : String(error) };
    } finally {
      busy = "";
    }
  }

  async function installProduct(name: string) {
    if (busy) return;
    busy = `prod:${name}`;
    said = null;
    breadcrumb(`controller.install_product ${name} on ${id}`);
    try {
      const res = await call<ControllerStatus | { installed: boolean }>("controller.install_product", {
        ...authArgs(),
        name,
      });
      if (res && "orion_installed" in res) status = res;
      else await refresh();
      said = { ok: true, text: `Installed product package ${name}.` };
    } catch (error) {
      said = { ok: false, text: error instanceof Error ? error.message : String(error) };
    } finally {
      busy = "";
    }
  }

  async function removeProduct(name: string) {
    if (busy) return;
    busy = `rm:${name}`;
    said = null;
    breadcrumb(`controller.remove_product ${name} on ${id}`);
    try {
      const res = await call<ControllerStatus | { removed: boolean }>("controller.remove_product", {
        ...authArgs(),
        name,
      });
      if (res && "orion_installed" in res) status = res;
      else await refresh();
      said = { ok: true, text: `Removed product package ${name}.` };
    } catch (error) {
      said = { ok: false, text: error instanceof Error ? error.message : String(error) };
    } finally {
      busy = "";
    }
  }

  async function flashBehind(port: string) {
    if (busy) return;
    busy = `flash:${port}`;
    said = null;
    try {
      const res = await call<{ ok?: boolean; detail?: string } | null>("controller.flash_behind", { id, port });
      if (res?.detail) said = { ok: true, text: res.detail };
    } catch (error) {
      said = { ok: false, text: error instanceof Error ? error.message : String(error) };
    } finally {
      busy = "";
    }
  }

  async function openPage() {
    said = null;
    try {
      await call("robot.open_page", { id });
    } catch (error) {
      said = { ok: false, text: error instanceof Error ? error.message : String(error) };
      logUiError("systemcore.open_page", error);
    }
  }
</script>

{#if !app.ready}
  <Page title="Controller" crumb="Devices /" grid="grid-template-columns:minmax(0,1fr) minmax(0,1.1fr); grid-template-rows:minmax(0,1fr);">
    <section class="panel"><div class="ph"><h2>Device</h2></div><div class="pb"><Skel rows={6} row="" style="height:20px" /></div></section>
    <section class="panel"><div class="ph"><h2>Controller packages</h2></div><div class="pb"><Skel rows={5} row="" style="height:24px" /></div></section>
  </Page>
{:else if device === undefined}
  <Page title="Controller" crumb="Devices /" grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);">
    <section class="panel"><div class="empty-box"><div>Atlas knows no controller under this name.</div></div></section>
  </Page>
{:else}
  {@const state = stateOf(device)}
  <Page
    title={device.model_name ?? device.identity.model ?? "SystemCore"}
    crumb="Devices / Controllers /"
    grid="grid-template-columns:minmax(0,0.95fr) minmax(0,1.15fr); grid-template-rows:minmax(0,1fr);"
  >
    {#snippet chips()}
      <span class="chip neu">{nameOf(device)}</span>
      {#if !online}
        <span class="chip {state.tone}"><span class="dot {state.dot}"></span>{state.word}</span>
      {:else if status?.orion_installed}
        <span class="chip ok" data-orion-state="installed"><span class="dot ok pulse"></span>Orion {status.orion_version ?? "installed"}</span>
        {#if status.gateway}<span class="chip info">Gateway ready</span>{/if}
      {:else}
        <span class="chip warn" data-orion-state="missing"><span class="dot warn"></span>Orion not installed</span>
      {/if}
    {/snippet}

    {#snippet actions()}
      <button class="btn quiet" disabled={loading} onclick={refresh}><Icon name="retry" />{loading ? "Checking…" : "Refresh"}</button>
      {#if online && device.shown.includes("open-ui")}
        <button class="btn pri" onclick={openPage}><Icon name="external" />Open Web UI</button>
      {/if}
    {/snippet}

    <!-- Left Column: Device Identity + Live NodeFacts / Resources -->
    <div style="display:grid;grid-template-rows:auto minmax(0,1fr);gap:10px;min-height:0;min-width:0">
      <section class="panel" data-panel="device">
        <div class="ph">
          <h2>Controller identity</h2>
          <span class="grow"></span>
          <span class="chip neu">{online ? host(device.identity.address) : "offline"}</span>
        </div>
        <div class="pb">
          <dl class="kv" style="grid-template-columns:104px minmax(0,1fr) 104px minmax(0,1fr)">
            <dt>Model</dt><dd>{device.model_name ?? device.identity.model ?? "Controller"}</dd>
            <dt>Team</dt><dd>{device.identity.attributes["team"] ?? "—"}</dd>
            <dt>Address</dt><dd class="mono">{host(device.identity.address)}</dd>
            <dt>Last seen</dt><dd>{online ? "now" : when(device.last_seen_ms, app.now)}</dd>
            <dt>Orion</dt><dd>{status?.orion_installed ? (status.orion_version ?? "installed") : "not installed"}</dd>
            <dt>Gateway</dt><dd>{status?.gateway ? "active" : "inactive"}</dd>
          </dl>
          <details class="ssh-fold">
            <summary class="faint">SSH bootstrap credentials (for live controller)</summary>
            <div class="ssh-grid">
              <input class="inp" aria-label="SSH user" bind:value={sshUser} placeholder="User (admin)" />
              <input class="inp" type="password" aria-label="SSH password" bind:value={sshPassword} placeholder="Password (optional)" />
              <input class="inp" aria-label="SSH private key path" bind:value={sshKey} placeholder="Private key path (optional)" />
            </div>
          </details>
        </div>
      </section>

      <section class="panel fill" data-panel="live">
        <div class="ph">
          <h2>Live Orion node &amp; resources</h2>
          <span class="grow"></span>
          <span class="kicker">{status?.node ? status.node.name : "via Orion"}</span>
        </div>
        <div class="pb fill" style="gap:8px">
          {#if status?.node}
            <dl class="kv" style="grid-template-columns:84px minmax(0,1fr) 84px minmax(0,1fr)">
              <dt>Node</dt><dd class="mono">{status.node.name}</dd>
              <dt>State</dt><dd>{status.node.state ?? "running"}</dd>
              <dt>Clock</dt><dd>{status.node.clock ?? "—"}</dd>
              <dt>Resources</dt><dd>{status.resources.length}</dd>
            </dl>
            <div class="rows" style="border-top:1px solid var(--hairline);margin-top:4px">
              {#each status.resources as res (res.name)}
                <div class="tr" style="grid-template-columns:minmax(0,1fr) minmax(0,1fr) auto;padding:0 4px">
                  <b class="mono">{res.name}</b>
                  <span class="faint mono">{res.kind}</span>
                  <span class="chip {res.state === 'ready' ? 'ok' : 'warn'}">{res.state}</span>
                </div>
              {/each}
            </div>
          {:else}
            <div class="empty-box" style="margin:0">
              <div style="max-width:340px">
                Install the Orion + gateway package on the right to inspect live node facts, resources, and USB-connected boards behind this controller.
              </div>
            </div>
          {/if}
        </div>
      </section>
    </div>

    <!-- Right Column: Orion & Product Packages + Boards Behind + Activity -->
    <div style="display:grid;grid-template-rows:auto auto minmax(0,1fr);gap:10px;min-height:0;min-width:0">
      <section class="panel" data-panel="install">
        <div class="ph">
          <h2>Packages on this controller</h2>
          <span class="grow"></span>
          {#if status?.orion_installed}
            <span class="chip ok">Orion active</span>
          {:else}
            <span class="chip acc">Ready to install</span>
          {/if}
        </div>
        <div class="pb flush">
          {#if said}
            <div class="note {said.ok ? 'ok' : 'err'}" style="margin:8px 12px 0" data-controller-said>{said.text}</div>
          {/if}
          {#if status?.ssh_error && !status.orion_installed}
            <div class="note warn" style="margin:8px 12px 0">SSH probe: {status.ssh_error}</div>
          {/if}

          <!-- Base Orion & Gateway package -->
          <div class="pkg-row" data-orion-pkg>
            <div style="min-width:0">
              <div style="display:flex;align-items:center;gap:6px">
                <b>Orion &amp; Gateway</b>
                <span class="chip {status?.orion_installed ? 'ok' : 'neu'}">
                  {status?.orion_installed ? `v${status.orion_version ?? "installed"}` : "not installed"}
                </span>
              </div>
              <div class="muted" style="font-size:11px;margin-top:2px">
                Enables Orion discovery, live controller telemetry, and gateway flashing of boards connected over USB.
              </div>
            </div>
            <div class="acts">
              {#if status?.orion_installed}
                {#if confirmRemove}
                  <button class="btn sm" onclick={() => (confirmRemove = false)}>Cancel</button>
                  <button class="btn sm danger" data-confirm-remove disabled={!!busy} onclick={removeOrion}>Confirm remove</button>
                {:else}
                  <button class="btn sm danger" data-remove-orion disabled={!!busy || !online} onclick={() => (confirmRemove = true)}>Remove</button>
                {/if}
              {:else}
                <button class="btn sm pri" data-install-orion disabled={!!busy || !online} onclick={installOrion}>
                  <Icon name="download" />{busy === "install" ? "Installing…" : "Install Orion"}
                </button>
              {/if}
            </div>
          </div>

          <!-- Product .ipk packages -->
          <div class="subhead"><span class="up muted">Product packages (.ipk)</span></div>
          {#if status && status.products.length > 0}
            {#each status.products as prod (prod.name)}
              <div class="pkg-row" data-product={prod.name}>
                <div style="min-width:0">
                  <div style="display:flex;align-items:center;gap:6px">
                    <b class="mono">{prod.name}</b>
                    <span class="chip neu mono">{prod.version}</span>
                    <span class="chip {prod.signed ? 'ok' : 'warn'}">{prod.signed ? "signed" : "unsigned"}</span>
                    <span class="faint mono">{size(prod.size)}</span>
                  </div>
                  {#if prod.description}<div class="faint ell" style="font-size:11px;margin-top:2px">{prod.description}</div>{/if}
                </div>
                <div class="acts">
                  {#if prod.installed_version}
                    <button class="btn sm danger" data-product-remove={prod.name} disabled={!!busy} onclick={() => removeProduct(prod.name)}>Remove</button>
                  {:else}
                    <button
                      class="btn sm pri"
                      data-product-install={prod.name}
                      disabled={!!busy || !status.orion_installed}
                      onclick={() => installProduct(prod.name)}
                    >
                      {busy === `prod:${prod.name}` ? "Installing…" : "Install"}
                    </button>
                  {/if}
                </div>
              </div>
            {/each}
          {:else}
            <div class="faint" style="padding:8px 12px;font-size:11px">
              No product `.ipk` catalog loaded. Set `ATLAS_CONTROLLER_CATALOG` to offer extra packages here.
            </div>
          {/if}
        </div>
      </section>

      <!-- Boards Behind This Controller -->
      <section class="panel" data-panel="behind">
        <div class="ph">
          <h2>Boards behind this controller</h2>
          <span class="grow"></span>
          <span class="chip neu">{status?.boards_behind.length ?? 0} seen</span>
        </div>
        <div class="pb flush tbl">
          {#each status?.boards_behind ?? [] as b (b.port)}
            <div class="tr" style="grid-template-columns:minmax(0,1fr) auto;min-height:34px" data-behind={b.port}>
              <div class="ell">
                <b>USB {b.port}</b>
                {#if b.models.length > 0}<span class="muted"> · {b.models.join(", ")}</span>{/if}
                {#if b.serial}<span class="faint mono"> ({b.serial})</span>{/if}
              </div>
              <button class="btn sm pri" data-flash-behind={b.port} disabled={!!busy} onclick={() => flashBehind(b.port)}>
                <Icon name="bolt" />{busy === `flash:${b.port}` ? "Flashing…" : "Flash"}
              </button>
            </div>
          {:else}
            <div class="faint" style="padding:8px 12px;font-size:11px">
              {status?.orion_installed ? "No USB-boot boards currently attached to this controller." : "Install Orion above to discover and flash boards attached over USB."}
            </div>
          {/each}
        </div>
      </section>

      <!-- Controller Activity Log -->
      <section class="panel fill" data-panel="log">
        <div class="ph"><h2>Controller activity</h2><span class="grow"></span><span class="kicker">newest first</span></div>
        <div class="pb lines">
          {#each log as line, i (i)}
            <div class="ln">
              <span class="t">{eventTime(line.at_ms, app.now)}</span>
              <span class="lv-{line.level}">{line.level}</span>
              <span>{worded(line.message)}</span>
            </div>
          {:else}
            <div class="faint">No controller events yet.</div>
          {/each}
        </div>
      </section>
    </div>
  </Page>
{/if}

<style>
  .ssh-fold {
    margin-top: 8px;
    padding-top: 6px;
    border-top: 1px solid var(--hairline);
    font-size: 11px;
  }
  .ssh-fold summary {
    cursor: pointer;
  }
  .ssh-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
    margin-top: 6px;
  }
  .pkg-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--hairline);
  }
  .pkg-row:last-child {
    border-bottom: 0;
  }
</style>
