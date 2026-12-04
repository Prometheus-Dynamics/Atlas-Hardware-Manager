<script lang="ts">
  // Live F6 SystemCore controller screen:
  // - One-click "Install Orion" auto-resolves the built-in .ipk (ZERO file picker!)
  // - Sections requiring Orion show a clean grayed/faded overlay: "Install Orion to access …"
  // - Richer SystemCore vitals (Team #, IP, SSH status, packages, NodeFacts, Gateway boards)
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import { call } from "../api/client";
  import { app, breadcrumb, inventory } from "../stores/app.svelte";
  import { go } from "../stores/route.svelte";
  import { nameOf, stateOf } from "../devices/state";

  let { id }: { id: string } = $props();

  type ProductOffer = {
    name: string;
    version: string;
    installed_version: string | null;
    offer: "install" | "update" | "current";
    description: string;
  };
  type BehindBoard = {
    port: string;
    family: string;
    chip: string;
    serial: string | null;
  };
  type ResourceItem = { name: string; kind: string; state: string } | string;
  type ControllerStatus = {
    id: string;
    host: string;
    orion_installed: boolean;
    orion_version: string | null;
    node_name: string | null;
    fingerprint: string | null;
    resources: ResourceItem[];
    products: ProductOffer[];
    boards_behind: BehindBoard[];
    ssh_error: string | null;
  };

  const device = $derived(inventory().devices.find((d) => d.id === id));
  const word = $derived(device ? stateOf(device) : undefined);
  const teamNum = $derived(device?.identity.attributes["team"] ?? device?.serial ?? id.split(":")[1] ?? "—");

  let status = $state<ControllerStatus | null>(null);
  let loading = $state(false);
  let busy = $state("");
  let notice = $state<{ ok: boolean; text: string } | null>(null);
  let confirmRemove = $state(false);

  // Optional SSH bootstrap overrides (defaults: root, standard empty/root password or key).
  let sshUser = $state("root");
  let sshPassword = $state("");
  let sshKey = $state("");
  let catalogDir = $state("");

  async function refresh() {
    if (!device) return;
    loading = true;
    try {
      status = await call<ControllerStatus>("controller.status", {
        id,
        user: sshUser || undefined,
        password: sshPassword || undefined,
        key: sshKey || undefined,
        catalog_dir: catalogDir || undefined,
      });
    } catch (e) {
      notice = { ok: false, text: e instanceof Error ? e.message : String(e) };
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
    notice = { ok: true, text: "Deploying built-in Orion & Gateway package over SSH…" };
    breadcrumb(`controller.install ${id}`);
    try {
      const res = await call<ControllerStatus | { installed: boolean; name?: string; version?: string } | null>(
        "controller.install",
        {
          id,
          user: sshUser || undefined,
          password: sshPassword || undefined,
          key: sshKey || undefined,
        },
      );
      if (res) {
        notice = { ok: true, text: "Orion & Gateway installed and running on controller." };
        await refresh();
      }
    } catch (e) {
      notice = { ok: false, text: e instanceof Error ? e.message : String(e) };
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
      await call("controller.remove", {
        id,
        user: sshUser || undefined,
        password: sshPassword || undefined,
        key: sshKey || undefined,
      });
      notice = { ok: true, text: "Orion removed from controller." };
      await refresh();
    } catch (e) {
      notice = { ok: false, text: e instanceof Error ? e.message : String(e) };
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
        user: sshUser || undefined,
        password: sshPassword || undefined,
        key: sshKey || undefined,
        catalog_dir: catalogDir || undefined,
      });
      notice = { ok: true, text: `${remove ? "Removed" : "Installed"} ${name}.` };
      await refresh();
    } catch (e) {
      notice = { ok: false, text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  async function flashBehind(board: BehindBoard) {
    busy = `flash:${board.port}`;
    notice = null;
    try {
      const res = await call<{ flashed: boolean; port: string } | null>("controller.flash_behind", {
        id,
        port: board.port,
      });
      if (res) {
        notice = { ok: true, text: `Flashed ${board.chip} on controller port ${board.port}.` };
        await refresh();
      }
    } catch (e) {
      notice = { ok: false, text: e instanceof Error ? e.message : String(e) };
    } finally {
      busy = "";
    }
  }

  const hasOrion = $derived(Boolean(status?.orion_installed));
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
    grid="grid-template-rows:auto minmax(0,1fr); grid-template-columns:minmax(0,1fr) minmax(0,1fr);"
  >
    {#snippet chips()}
      {#if hasOrion}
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
      {#if !hasOrion}
        <button type="button" class="btn pri" data-controller-install disabled={!!busy} onclick={installOrion}>
          <Icon name="download" />{busy === "install" ? "Installing Orion…" : "Install Orion"}
        </button>
      {:else if confirmRemove}
        <button type="button" class="btn danger" data-controller-remove-confirm disabled={!!busy} onclick={removeOrion}>Confirm remove</button>
        <button type="button" class="btn quiet" onclick={() => (confirmRemove = false)}>Cancel</button>
      {:else}
        <button type="button" class="btn danger" data-controller-remove disabled={!!busy} onclick={() => (confirmRemove = true)}>Remove Orion</button>
      {/if}
    {/snippet}

    <!-- Top Vitals & Controller Identity Card -->
    <section class="panel" style="grid-column:1/-1" data-panel="controller-summary">
      <div class="ph">
        <h2>Controller Overview</h2>
        <span class="chip neu">SystemCore</span>
        <span class="grow"></span>
        {#if device.ip}
          <button type="button" class="btn sm quiet" onclick={() => call("open.url", { url: `http://${device.ip}:4800` }).catch(() => {})}>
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
          <div class="val" style="font-size:15px">{hasOrion ? "Running" : "Not installed"}</div>
          <div class="foot">{status?.node_name ?? "One-click install ready"}</div>
        </div>
        <div class="tile">
          <div class="lbl">Packages &amp; Boards</div>
          <div class="val mono" style="font-size:15px">{status?.products.length ?? 0} <small>pkgs</small> · {status?.boards_behind.length ?? 0} <small>boards</small></div>
          <div class="foot">{status?.resources.length ?? 0} Orion resources</div>
        </div>
      </div>

      {#if notice}
        <div class="note {notice.ok ? 'ok' : 'err'}" style="margin:8px 12px" data-controller-notice>
          {#if busy === "install"}<span class="dot spin"></span>{/if}
          {notice.text}
        </div>
      {/if}

      <details class="ssh-fold">
        <summary class="faint">SSH bootstrap &amp; catalog options (pure-Rust russh, automatic by default)</summary>
        <div class="ssh-grid">
          <input class="inp mono" placeholder="SSH user (default: root)" bind:value={sshUser} />
          <input class="inp mono" type="password" placeholder="SSH password (optional)" bind:value={sshPassword} />
          <input class="inp mono" placeholder="Private key path (optional)" bind:value={sshKey} />
          <input class="inp mono" placeholder="Product .ipk catalog dir (auto-detected)" bind:value={catalogDir} />
        </div>
      </details>
    </section>

    <!-- Left: Orion Resources & Products (.ipk) — Grayed with Overlay if Orion not installed -->
    <section class="panel fill gated-host" data-panel="controller-products">
      <div class="ph">
        <h2>Orion Resources &amp; Products (.ipk)</h2>
        <span class="grow"></span>
        {#if status}<span class="chip neu">{status.products.length} packages</span>{/if}
      </div>
      <div class="pb fill" class:gated-dim={!hasOrion} style="gap:8px;overflow-y:auto">
        {#if status?.resources.length}
          <div style="display:flex;flex-wrap:wrap;gap:4px">
            {#each status.resources as res, idx (typeof res === "string" ? res : `${res.name}-${idx}`)}
              <span class="chip ok mono">{typeof res === "string" ? res : res.name}</span>
            {/each}
          </div>
        {/if}

        <div style="display:flex;flex-direction:column;gap:6px">
          {#each status?.products ?? [] as prod (prod.name)}
            <div class="prod-row" data-product={prod.name}>
              <div style="min-width:0">
                <div style="display:flex;align-items:center;gap:6px">
                  <b>{prod.name}</b>
                  <span class="chip {prod.offer === 'current' ? 'ok' : prod.offer === 'update' ? 'warn' : 'neu'} mono">
                    {prod.installed_version ?? prod.version}
                  </span>
                </div>
                <div class="faint ell" style="font-size:10.5px">{prod.description}</div>
              </div>
              <span class="sp"></span>
              {#if prod.offer === "current"}
                <button type="button" class="btn sm quiet" disabled={!!busy || !hasOrion} onclick={() => productAction(prod.name, true)}>Remove</button>
              {:else}
                <button type="button" class="btn sm pri" disabled={!!busy || !hasOrion} onclick={() => productAction(prod.name, false)}>
                  {prod.offer === "update" ? "Update" : "Install"}
                </button>
              {/if}
            </div>
          {:else}
            <div class="empty-box" style="margin:0"><div>Built-in SystemCore packages will appear once Orion is active.</div></div>
          {/each}
        </div>
      </div>

      {#if !hasOrion}
        <div class="gate-overlay" data-gate-overlay>
          <div class="gate-card">
            <Icon name="lock" sm={false} />
            <b>Install Orion to access packages &amp; live resources</b>
            <button type="button" class="btn sm pri" disabled={!!busy} onclick={installOrion}>
              <Icon name="download" />{busy === "install" ? "Installing…" : "Install Orion"}
            </button>
          </div>
        </div>
      {/if}
    </section>

    <!-- Right: Boards Behind Controller (Gateway) — Grayed with Overlay if Orion not installed -->
    <section class="panel fill gated-host" data-panel="controller-boards">
      <div class="ph">
        <h2>Boards Behind Controller</h2>
        <span class="grow"></span>
        {#if status}<span class="chip neu">{status.boards_behind.length} detected</span>{/if}
      </div>
      <div class="pb fill" class:gated-dim={!hasOrion} style="gap:8px;overflow-y:auto">
        {#each status?.boards_behind ?? [] as b (b.port)}
          <div class="prod-row" data-behind-board={b.port}>
            <div style="min-width:0">
              <div style="display:flex;align-items:center;gap:6px">
                <span class="dot acc"></span>
                <b>{b.chip}</b>
                <span class="chip neu mono">{b.port}</span>
              </div>
              <div class="faint mono" style="font-size:10.5px">{b.family}{b.serial ? ` · ${b.serial}` : ""}</div>
            </div>
            <span class="sp"></span>
            <button type="button" class="btn sm pri" data-flash-behind={b.port} disabled={!!busy || !hasOrion} onclick={() => flashBehind(b)}>
              <Icon name="bolt" />{busy === `flash:${b.port}` ? "Flashing…" : "Flash"}
            </button>
          </div>
        {:else}
          <div class="empty-box" style="margin:0">
            <div>No boards detected behind this controller's USB gateway yet.</div>
            <button type="button" class="btn sm quiet" onclick={() => go("devices")}>View all devices</button>
          </div>
        {/each}
      </div>

      {#if !hasOrion}
        <div class="gate-overlay" data-gate-overlay>
          <div class="gate-card">
            <Icon name="lock" sm={false} />
            <b>Install Orion to access gateway boards &amp; remote flashing</b>
            <button type="button" class="btn sm pri" disabled={!!busy} onclick={installOrion}>
              <Icon name="download" />{busy === "install" ? "Installing…" : "Install Orion"}
            </button>
          </div>
        </div>
      {/if}
    </section>
  </Page>
{/if}

<style>
  .ssh-fold {
    border-top: 1px solid var(--hairline);
    padding: 6px 12px;
    font-size: 11px;
    background: var(--inset);
  }
  .ssh-fold summary {
    cursor: pointer;
  }
  .ssh-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: 6px;
    margin-top: 8px;
  }
  .prod-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border: 1px solid var(--hairline);
    border-radius: 6px;
    background: var(--inset);
  }
  .gated-host {
    position: relative;
  }
  .gated-dim {
    opacity: 0.28;
    filter: grayscale(0.7);
    pointer-events: none;
    user-select: none;
  }
  .gate-overlay {
    position: absolute;
    inset: 34px 0 0 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
    z-index: 2;
  }
  .gate-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 14px 18px;
    border-radius: 8px;
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    box-shadow: var(--shadow-lift);
    text-align: center;
    font-size: 11.5px;
    max-width: 280px;
  }
</style>
