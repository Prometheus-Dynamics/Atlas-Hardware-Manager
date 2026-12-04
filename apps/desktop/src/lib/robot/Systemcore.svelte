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
  import Spark from "../ui/Spark.svelte";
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
    bus?: string | null;
    state: string | null;
    health: string | null;
    contracts?: string[];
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
  let liveHardware = $state<HardwareDevice[]>([]);
  let hwLastTs = $state<number>(0);
  let cpuHist = $state<number[]>([]);
  let tempHist = $state<number[]>([]);
  let memHist = $state<number[]>([]);
  let storageHist = $state<number[]>([]);
  let loading = $state(false);
  let busy = $state("");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let confirmRemove = $state(false);

  // Optional SSH overrides (leave user blank so Atlas automatically tries systemcore -> admin -> root).
  let sshUser = $state("");
  let sshPassword = $state("");
  let sshKey = $state("");
  let catalogDir = $state("");

  function extractVitals(devs: HardwareDevice[]) {
    const findNum = (devPred: (d: HardwareDevice) => boolean, names: string[], unitHint?: string): number | null => {
      for (const d of devs) {
        if (!devPred(d)) continue;
        for (const n of names) {
          const r = d.readings.find((x) => x.number !== null && x.name.toLowerCase().includes(n));
          if (r && r.number !== null) return r.number;
        }
        if (unitHint) {
          const r = d.readings.find((x) => x.number !== null && (x.unit ?? "").toLowerCase().includes(unitHint));
          if (r && r.number !== null) return r.number;
        }
      }
      return null;
    };
    const findText = (devPred: (d: HardwareDevice) => boolean, names: string[]): string | null => {
      for (const d of devs) {
        if (!devPred(d)) continue;
        for (const n of names) {
          const r = d.readings.find((x) => x.text !== null && x.name.toLowerCase().includes(n));
          if (r && r.text !== null) return r.text;
        }
      }
      return null;
    };
    const anyDev = () => true;
    const isCpu = (d: HardwareDevice) =>
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("cpu") ||
      (d.contracts ?? []).includes("system.stats/1");
    const isMem = (d: HardwareDevice) =>
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("mem") ||
      (d.contracts ?? []).includes("system.stats/1");
    const isTherm = (d: HardwareDevice) =>
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("therm") ||
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("temp") ||
      (d.contracts ?? []).some((c) => c.startsWith("thermal/"));
    const isStorage = (d: HardwareDevice) =>
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("stor") ||
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("disk") ||
      `${d.name} ${d.kind ?? ""}`.toLowerCase().includes("fs");

    const cpuPct = findNum(isCpu, ["usage", "cpu_pct", "cpu_usage", "util"]);
    const load1 = findNum(anyDev, ["load_1m", "load1"]);
    const load5 = findNum(anyDev, ["load_5m", "load5"]);
    const load15 = findNum(anyDev, ["load_15m", "load15"]);
    const throttled = findText(isCpu, ["throttl"]);

    const tempC = findNum(isTherm, ["soc_temp", "cpu_temp", "temp", "celsius"], "°c") ?? findNum(anyDev, ["soc_temp", "cpu_temp"]);

    // Support both `mem_total_kib`/`mem_available_kib` (system.stats/1) AND `used_mb`/`total_mb`!
    const totalKib = findNum(isMem, ["mem_total_kib"]);
    const availKib = findNum(isMem, ["mem_available_kib"]);
    const cachedKib = findNum(isMem, ["mem_cached_kib"]);
    const buffersKib = findNum(isMem, ["mem_buffers_kib"]) ?? 0;
    const usedMb = findNum(isMem, ["used_mb", "mem_used_mb", "used_mib"]);
    const cachedMb = findNum(isMem, ["cached_mb", "mem_cached_mb"]);
    const totalMb = findNum(isMem, ["total_mb", "mem_total_mb", "total_mib"]);

    let memTotalGb: number | null = null;
    let memUsedGb: number | null = null;
    let memCachedGb: number | null = null;
    let memAvailGb: number | null = null;
    let memPct: number | null = null;
    let memCachedPct = 0;

    if (totalKib !== null && totalKib > 0 && availKib !== null) {
      const usedKib = Math.max(0, totalKib - availKib);
      const cacheKib = (cachedKib ?? 0) + buffersKib;
      memTotalGb = totalKib / (1024 * 1024);
      memUsedGb = usedKib / (1024 * 1024);
      memCachedGb = cacheKib / (1024 * 1024);
      memAvailGb = availKib / (1024 * 1024);
      memPct = Math.min(100, Math.max(0, (usedKib / totalKib) * 100));
      memCachedPct = Math.min(100 - memPct, Math.max(0, (cacheKib / totalKib) * 100));
    } else if (totalMb !== null && totalMb > 0 && usedMb !== null) {
      memTotalGb = totalMb / 1024;
      memUsedGb = usedMb / 1024;
      memCachedGb = cachedMb !== null ? cachedMb / 1024 : 0;
      memAvailGb = Math.max(0, totalMb - usedMb) / 1024;
      memPct = Math.min(100, Math.max(0, (usedMb / totalMb) * 100));
      memCachedPct = cachedMb !== null ? Math.min(100 - memPct, Math.max(0, (cachedMb / totalMb) * 100)) : 0;
    }

    const storagePct = findNum(isStorage, ["used_pct", "use_pct", "percent", "usage"], "%");
    const storageFreeGb = findNum(isStorage, ["free_gb", "avail_gb", "free_gib"]);
    const storageTotalGb = findNum(isStorage, ["total_gb", "size_gb", "total_gib"]);

    // Network interfaces (`eth0`, `usb0`, `can0`, etc.)
    const netIfaces: { name: string; detail: string; up: boolean }[] = [];
    for (const d of devs) {
      const lo = `${d.name} ${d.kind ?? ""}`.toLowerCase();
      if (!lo.includes("net") && !lo.includes("eth") && !lo.includes("can") && !lo.includes("iface")) continue;
      for (const r of d.readings) {
        const val = fmtReading(r);
        const up = !/\b(down|off|disconnected|no-carrier)\b/i.test(val);
        netIfaces.push({ name: r.name, detail: val, up });
      }
    }

    // USB device count / entries
    let usbCount: number | null = null;
    const usbDetails: { name: string; value: string }[] = [];
    for (const d of devs) {
      const lo = `${d.name} ${d.kind ?? ""}`.toLowerCase();
      if (!lo.includes("usb")) continue;
      for (const r of d.readings) {
        if (r.number !== null && (r.name.toLowerCase().includes("device") || r.name.toLowerCase().includes("count"))) {
          usbCount = Math.round(r.number);
        }
        usbDetails.push({ name: r.name, value: fmtReading(r) });
      }
    }

    return {
      cpuPct,
      load1,
      load5,
      load15,
      throttled,
      tempC,
      memTotalGb,
      memUsedGb,
      memCachedGb,
      memAvailGb,
      memPct,
      memCachedPct,
      storagePct,
      storageFreeGb,
      storageTotalGb,
      netIfaces,
      usbCount,
      usbDetails,
    };
  }

  function recordHardwareSample(devs: HardwareDevice[], tsMs: number) {
    if (devs.length === 0) return;
    liveHardware = devs;
    hwLastTs = tsMs || Date.now();
    const v = extractVitals(devs);
    const push = (arr: number[], val: number | null) =>
      val !== null && Number.isFinite(val) ? [...arr, val].slice(-60) : arr;
    cpuHist = push(cpuHist, v.cpuPct);
    tempHist = push(tempHist, v.tempC);
    memHist = push(memHist, v.memPct);
    storageHist = push(storageHist, v.storagePct);
  }

  async function refresh() {
    if (!device) return;
    loading = true;
    try {
      const next = await call<ControllerStatus>("controller.status", {
        id,
        user: sshUser.trim() || undefined,
        password: sshPassword || undefined,
        key: sshKey.trim() || undefined,
        catalog_dir: catalogDir.trim() || undefined,
      });
      status = next;
      if (next.hardware && next.hardware.length > 0) {
        recordHardwareSample(next.hardware, Date.now());
      }
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void id;
    liveHardware = [];
    cpuHist = [];
    tempHist = [];
    memHist = [];
    storageHist = [];
    hwLastTs = 0;
  });

  $effect(() => {
    if (app.ready && device) {
      void refresh();
    }
  });

  // Live 1.5s Lemnos hardware telemetry polling while Orion is reachable on SystemCore.
  $effect(() => {
    const ready = app.ready && Boolean(device) && hasOrion;
    const ctrlId = id;
    if (!ready || !ctrlId) return;
    let alive = true;
    const poll = async () => {
      try {
        const res = await call<{ hardware?: HardwareDevice[]; ts_ms?: number }>("controller.hardware", { id: ctrlId });
        if (!alive) return;
        if (res?.hardware && res.hardware.length > 0) {
          recordHardwareSample(res.hardware, res.ts_ms ?? Date.now());
        }
      } catch {
        // Keep last live readings on transient network hiccup
      }
    };
    void poll();
    const timer = window.setInterval(() => void poll(), 1500);
    return () => {
      alive = false;
      clearInterval(timer);
    };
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
  const hwDevices = $derived(liveHardware.length > 0 ? liveHardware : (status?.hardware ?? []));
  const vitals = $derived(extractVitals(hwDevices));

  function devTone(dev: HardwareDevice): "ok" | "warn" | "err" | "neu" {
    const h = (dev.health ?? "").toLowerCase();
    if (h === "ok" || h === "healthy") return "ok";
    if (h === "degraded" || h === "warn") return "warn";
    if (h) return "err";
    return dev.state === "running" ? "ok" : "neu";
  }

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
      ? "grid-template-rows:minmax(0,1fr); grid-template-columns:minmax(0,1fr);"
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

    {#if !hasOrion}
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
      <div class="sc-scroll">
      <!-- Top Vitals & Controller Identity Card -->
      <section class="panel sc-block" data-panel="controller-summary">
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
            <div class="val" style="font-size:15px">{checkingInitial ? "Checking…" : "Running"}</div>
            <div class="foot">{status?.node?.name ?? "Orion :9200 active"}</div>
          </div>
          <div class="tile">
            <div class="lbl">Packages &amp; Boards</div>
            <div class="val mono" style="font-size:15px">
              {status?.products.length ?? 0} pkgs · {status?.boards_behind.length ?? 0} boards
            </div>
            <div class="foot">{status?.resources.length ?? 0} Orion resources</div>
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

      <!-- Full-width Raze-Style Live Controller Vitals + Sparklines + Structured Hardware Cards -->
      <section class="panel sc-block" data-panel="controller-hardware">
        <div class="ph">
          <h2>Live Controller Hardware</h2>
          <span class="chip {hwDevices.length > 0 ? 'ok' : 'neu'} mono">
            {#if hwDevices.length > 0}
              <span class="dot ok pulse"></span>{hwDevices.length} Lemnos sensors
            {:else}
              <span class="dot spin"></span>Subscribing to Lemnos…
            {/if}
          </span>
          <span class="grow"></span>
          {#if hwLastTs > 0}
            <span class="faint mono" style="font-size:10.5px">Live 1.5 s · lemnosd</span>
          {/if}
        </div>

        {#if hwDevices.length === 0}
          <div class="pb"><Skel rows={2} row="" style="height:36px" /></div>
        {:else}
          <!-- Live Vitals Tile Strip with Sparklines (matching Raze Board Overview!) -->
          <div class="pb flush tiles" data-controller-vitals>
            <div class="tile">
              <div class="lbl">CPU Usage</div>
              <div class="val">
                {vitals.cpuPct !== null ? vitals.cpuPct.toFixed(1) : "—"}<small>%</small>
              </div>
              <div class="foot">
                {[
                  vitals.load1 !== null ? `Load ${vitals.load1.toFixed(2)}` : "",
                  vitals.load5 !== null ? vitals.load5.toFixed(2) : "",
                  vitals.throttled ? `Throttle ${vitals.throttled}` : "",
                ].filter(Boolean).join(" · ") || "Controller SoC"}
              </div>
              {#if cpuHist.length > 1}
                <Spark values={cpuHist} series={1} />
              {/if}
            </div>

            <div class="tile">
              <div class="lbl">SoC Temp</div>
              <div class="val">
                {vitals.tempC !== null ? vitals.tempC.toFixed(1) : "—"}<small> °C</small>
              </div>
              <div class="foot">
                {vitals.tempC !== null ? (vitals.tempC >= 75 ? "Thermal warning" : "Nominal thermal") : "Thermal sensor"}
              </div>
              {#if tempHist.length > 1}
                <Spark values={tempHist} series={3} />
              {/if}
            </div>

            <div class="tile">
              <div class="lbl">Memory</div>
              <div class="val">
                {vitals.memUsedGb !== null ? vitals.memUsedGb.toFixed(2) : "—"}
                <small>{vitals.memTotalGb !== null ? `/ ${vitals.memTotalGb.toFixed(1)} GiB` : "GiB"}</small>
              </div>
              <div class="foot">
                {vitals.memPct !== null ? `${Math.round(vitals.memPct)}% used` : "RAM"}
                {vitals.memAvailGb !== null ? ` · ${vitals.memAvailGb.toFixed(2)} GiB free` : ""}
              </div>
              {#if memHist.length > 1}
                <Spark values={memHist} series={2} />
              {/if}
            </div>

            <div class="tile">
              <div class="lbl">Storage /</div>
              <div class="val">
                {vitals.storagePct !== null ? Math.round(vitals.storagePct) : "—"}<small>%</small>
              </div>
              <div class="foot">
                {vitals.storageFreeGb !== null && vitals.storageTotalGb !== null
                  ? `${vitals.storageFreeGb.toFixed(1)} / ${vitals.storageTotalGb.toFixed(1)} GB free`
                  : "Root filesystem"}
              </div>
              {#if storageHist.length > 1}
                <Spark values={storageHist} series={4} />
              {/if}
            </div>

            <div class="tile">
              <div class="lbl">Network &amp; USB</div>
              <div class="val" style="font-size:15px">
                {vitals.netIfaces.filter((n) => n.up).length}/{vitals.netIfaces.length || 0} links
              </div>
              <div class="foot">
                {vitals.usbCount !== null ? `${vitals.usbCount} USB ${vitals.usbCount === 1 ? "device" : "devices"}` : "Ethernet · USB · CAN"}
              </div>
            </div>
          </div>

          <!-- Structured Hardware Cards Grid (matching HardwareCharts.svelte!) -->
          <div class="pb sc-hw-cards">
            <!-- System Memory Breakdown Card -->
            {#if vitals.memPct !== null && vitals.memTotalGb !== null}
              <div class="sc-card">
                <div class="sc-card-head">
                  <Icon name="chip" /><b>System Memory</b>
                  <span class="sp"></span>
                  <span class="chip {vitals.memPct >= 85 ? 'warn' : 'ok'} mono">{Math.round(vitals.memPct)}% used</span>
                </div>
                <div class="sc-card-body">
                  <div class="mem-bar" aria-label="Controller memory utilization">
                    <span class="mem-used" style="width:{Math.round(vitals.memPct)}%"></span>
                    <span class="mem-cached" style="width:{Math.round(vitals.memCachedPct)}%"></span>
                  </div>
                  <div class="mem-grid mono">
                    <div><span class="faint">Used</span><b>{vitals.memUsedGb?.toFixed(2)} GiB</b></div>
                    <div><span class="faint">Cached</span><span>{(vitals.memCachedGb ?? 0).toFixed(2)} GiB</span></div>
                    <div><span class="faint">Available</span><span>{(vitals.memAvailGb ?? 0).toFixed(2)} GiB</span></div>
                    <div><span class="faint">Total</span><span>{vitals.memTotalGb.toFixed(2)} GiB</span></div>
                  </div>
                </div>
              </div>
            {/if}

            <!-- Network Interfaces Card (eth0 / usb0 / can0) -->
            {#if vitals.netIfaces.length > 0}
              <div class="sc-card">
                <div class="sc-card-head">
                  <Icon name="link" /><b>Network &amp; Bus Links</b>
                  <span class="sp"></span>
                  <span class="chip neu mono">{vitals.netIfaces.length} ifaces</span>
                </div>
                <div class="sc-card-body">
                  {#each vitals.netIfaces as iface (iface.name)}
                    <div class="sc-kv-row">
                      <span style="display:inline-flex;align-items:center;gap:6px">
                        <span class="dot {iface.up ? 'ok' : 'off'}"></span>
                        <b class="mono">{iface.name}</b>
                      </span>
                      <span class="mono faint ell">{iface.detail}</span>
                    </div>
                  {/each}
                </div>
              </div>
            {/if}

            <!-- Storage & USB Topology Card -->
            <div class="sc-card">
              <div class="sc-card-head">
                <Icon name="drive" /><b>Storage &amp; USB</b>
                <span class="sp"></span>
                {#if vitals.usbCount !== null}
                  <span class="chip info mono">{vitals.usbCount} USB</span>
                {/if}
              </div>
              <div class="sc-card-body">
                {#if vitals.storagePct !== null}
                  <div class="sc-kv-row">
                    <span>Root Partition (/)</span>
                    <b class="mono">{Math.round(vitals.storagePct)}% used</b>
                  </div>
                  <div class="mem-bar" aria-label="Storage utilization">
                    <span class="mem-used" style="width:{Math.min(100, Math.round(vitals.storagePct))}%"></span>
                  </div>
                {/if}
                {#each vitals.usbDetails.slice(0, 4) as u (u.name)}
                  <div class="sc-kv-row">
                    <span class="faint mono">{u.name}</span>
                    <span class="mono ell">{u.value}</span>
                  </div>
                {:else}
                  <div class="faint" style="font-size:11px">USB topology monitored by Lemnos.</div>
                {/each}
              </div>
            </div>
          </div>

          <!-- Expandable Compact Driver Diagnostics (matching HardwareCharts.svelte) -->
          <details class="sc-diag-fold">
            <summary class="faint">
              <b>Hardware Driver Diagnostics</b>
              <span class="chip neu mono">{hwDevices.length} drivers</span>
              <span class="sp"></span>
              <span style="font-size:10.5px">Click to inspect all raw readings</span>
            </summary>
            <div class="sc-diag-table">
              {#each hwDevices as dev (dev.name)}
                <div class="sc-diag-row">
                  <span class="dot {devTone(dev) === 'neu' ? 'off' : devTone(dev)}"></span>
                  <b class="ell">{dev.shown}</b>
                  <span class="faint mono ell">{dev.bus ?? dev.kind ?? "—"}</span>
                  <span class="chip {devTone(dev)}">{dev.health ?? dev.state ?? "live"}</span>
                  <span class="faint mono ell">
                    {dev.readings.map((r) => `${r.name}: ${fmtReading(r)}`).join(" · ") || "nominal"}
                  </span>
                </div>
              {/each}
            </div>
          </details>
        {/if}
      </section>

      <!-- Bottom 2-column Grid: Orion Resources & Products + Boards Behind Gateway -->
      <div class="sc-two-col">
      <!-- Left: Orion Resources & Products (.ipk) -->
      <section class="panel" data-panel="controller-products">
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
      <section class="panel" data-panel="controller-behind">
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
      </div>
      </div>
    {/if}
  </Page>
{/if}

<style>
  .sc-scroll {
    min-height: 0;
    height: 100%;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-right: 2px;
  }
  .sc-block {
    flex: none;
  }
  .sc-two-col {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
    flex: none;
  }
  @media (max-width: 960px) {
    .sc-two-col {
      grid-template-columns: 1fr;
    }
  }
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
  .sc-hw-cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 10px;
    border-top: 1px solid var(--hairline);
  }
  .sc-card {
    border: 1px solid var(--glass-border);
    border-radius: 6px;
    background: var(--inset);
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .sc-card-head {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 7px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
  }
  .sc-card-body {
    padding: 9px 10px;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .sc-kv-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
    min-width: 0;
  }
  .mem-bar {
    height: 8px;
    border-radius: 4px;
    background: var(--glass-strong);
    overflow: hidden;
    display: flex;
  }
  .mem-used {
    background: var(--accent);
    height: 100%;
  }
  .mem-cached {
    background: var(--info);
    opacity: 0.65;
    height: 100%;
  }
  .mem-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px 12px;
    font-size: 11px;
  }
  .mem-grid > div {
    display: flex;
    justify-content: space-between;
    gap: 6px;
  }
  .sc-diag-fold {
    border-top: 1px solid var(--hairline);
    background: var(--inset);
  }
  .sc-diag-fold summary {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    cursor: pointer;
    user-select: none;
    list-style: none;
    font-size: 11px;
  }
  .sc-diag-fold summary::-webkit-details-marker {
    display: none;
  }
  .sc-diag-table {
    border-top: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
  }
  .sc-diag-row {
    display: grid;
    grid-template-columns: 12px minmax(110px, 0.8fr) minmax(64px, 0.45fr) 76px minmax(0, 1.8fr);
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border-bottom: 1px solid var(--hairline);
    font-size: 11px;
  }
  .sc-diag-row:last-child {
    border-bottom: 0;
  }
  .sp {
    flex: 1;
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
