<script lang="ts">
  // Compact, information-dense Settings screen with shared synced PrefsControls:
  // - Appearance, Units (mm/m/in), 3D Quality, FPS Cap, Telemetry Rate, Default Team # & Auto-Save
  // - Security & Trusted Keys + Recent Signature Checks
  // - Release Channels, Keep-Last Slots & Atlas Updates
  // - Diagnostics (.zip + text), Atlas App Logs shortcut, Keyboard Shortcuts & About
  import { onMount } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import Notice from "../ui/Notice.svelte";
  import HelpTip from "../ui/HelpTip.svelte";
  import PrefsControls from "../ui/PrefsControls.svelte";
  import DiagnosticsModal from "./DiagnosticsModal.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import type { CustomChannel, LocalServerStatus, Settings, UsbGatewayStatus } from "../api/types";
  import { app, breadcrumb, inventory, logUiError, settings, topic } from "../stores/app.svelte";
  import { prefs, setPref } from "../stores/prefs.svelte";
  import { go } from "../stores/route.svelte";
  import { ONLINE_DOCS_BASE } from "../docs/site/onlineDocs";
  import { isUsbSerialMcu, nameOf } from "../devices/state";
  import {
    getBoardHostname,
    getBoardNt4,
    joinRules,
    parseTeamFromServer,
    resetBoardNt4,
    setBoardHostname,
    setBoardNt4,
    teamToServer,
    nt4Patch,
    nt4Peer,
    type HostnameInfo,
    type Nt4Config,
  } from "../board/nt4";
  import { eventTime, size, when } from "../ui/format";
  import { purposeWord, shortFingerprint, type Bundle, type SupportInfo, type Trust, type TrustedKey, type Update } from "./types";

  const KEY_COLUMNS = "grid-template-columns:minmax(0,1fr) 136px 96px";
  const CHECK_COLUMNS = "grid-template-columns:64px 90px minmax(0,1fr) minmax(0,1fr)";
  const KEEP = [1, 2, 3, 4, 5, 6, 7, 8, 9];
  const CHANNELS = ["dev", "beta", "stable"] as const;
  const THEMES = ["system", "dark", "light"] as const;

  const current = $derived(settings());
  const trust = $derived(topic<Trust>("trust") ?? { keys: [], problems: [], checks: [] });
  const update = $derived(topic<Update>("update"));
  const checked = $derived(
    !update
      ? ""
      : update.checked_ms === null
        ? "not checked yet"
        : app.now - update.checked_ms < 60_000
          ? "checked just now"
          : `checked ${when(update.checked_ms, app.now)}`,
  );
  const INSTALL_KIND_LABEL: Record<Update["kind"], string> = {
    rpm: "RPM",
    deb: "DEB",
    "app-image": "AppImage",
    dmg: "DMG",
    msi: "MSI",
    nsis: "NSIS",
    source: "Source",
  };
  const updateKindLabel = $derived(update ? INSTALL_KIND_LABEL[update.kind] : "Desktop");
  const updateRepoShown = $derived(update?.repo || current?.update_repo || "Prometheus-Dynamics/Atlas-Hardware-Manager");
  let editingRepo = $state(false);
  let repoDraft = $state("");
  function saveUpdateRepo() {
    const trimmed = repoDraft.trim();
    void set({ update_repo: trimmed });
    editingRepo = false;
  }
  const part = $derived(update?.size ? Math.min(100, Math.round((update.downloaded / update.size) * 100)) : 0);

  let updateSaid = $state("");
  let said = $state<{ where: "keys" | "support"; words: string; ok?: boolean } | null>(null);
  const words = (error: unknown) => (error instanceof Error ? error.message : String(error));

  async function ask(name: string) {
    updateSaid = "";
    breadcrumb(name);
    try {
      await call(name);
    } catch (error) {
      updateSaid = words(error);
    }
  }

  let answered: Settings | null = null;
  let sending: Promise<void> = Promise.resolve();
  function set(change: Partial<Settings>) {
    breadcrumb(`setting changed: ${Object.keys(change).join(", ")}`);
    sending = sending.then(async () => {
      const base = answered ?? current;
      if (!base) return;
      try {
        answered = await call<Settings>("settings.set", { ...base, ...change });
      } catch (error) {
        logUiError("settings.set", error);
      }
    });
    return sending;
  }

  let openKey = $state<string | null>(null);
  let removing = $state(false);
  const shown = $derived(trust.keys.find((key) => key.key_id === openKey) ?? null);

  function details(key: TrustedKey) {
    removing = false;
    openKey = openKey === key.key_id ? null : key.key_id;
  }

  async function addKey() {
    said = null;
    try {
      const added = await call<string[] | false>("trust.add");
      if (added) said = { where: "keys", words: `Added ${added.join(", ")}.`, ok: true };
    } catch (error) {
      said = { where: "keys", words: words(error) };
    }
  }

  async function removeKey(key: TrustedKey) {
    try {
      await call("trust.remove", { key_id: key.key_id });
      openKey = null;
      said = null;
    } catch (error) {
      said = { where: "keys", words: words(error) };
    }
    removing = false;
  }

  let info = $state<SupportInfo | null>(null);
  let bundle = $state<Bundle | null>(null);
  let diagZip = $state<{ path: string; bytes: number; files: { name: string }[] } | null>(null);
  let diagModalOpen = $state(false);

  // ----- Built-in Orion / USB Gateway (`atlas-usb-gateway`) --------------------------------
  const usbGw = $derived(topic<UsbGatewayStatus>("usb_gateway"));
  let gwPortDraft = $state(9210);
  let gwPortTouched = false;
  let gwBusy = $state(false);
  let gwCopied = $state("");
  let gwNote = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  $effect(() => {
    const saved = current?.gateway_port ?? usbGw?.requested_port;
    if (!gwPortTouched && saved && saved >= 1024) {
      gwPortDraft = saved;
    }
  });

  async function configureGateway(patch: { port?: number; lan?: boolean }) {
    if (gwBusy) return;
    gwBusy = true;
    gwNote = null;
    try {
      const res = await call<UsbGatewayStatus>("usb_gateway.configure", patch);
      gwPortTouched = false;
      if (patch.port !== undefined) gwPortDraft = patch.port;
      gwNote = {
        tone: "ok",
        text: res.lan
          ? `Orion/USB gateway sharing on LAN (${res.bind}).`
          : `Orion/USB gateway bound to loopback (${res.bind}).`,
      };
    } catch (error) {
      gwNote = { tone: "err", text: words(error) };
    } finally {
      gwBusy = false;
    }
  }

  async function copyGatewayUrl(url: string) {
    try {
      await navigator.clipboard.writeText(url);
      gwCopied = url;
      setTimeout(() => {
        if (gwCopied === url) gwCopied = "";
      }, 1800);
    } catch {
      gwNote = { tone: "info", text: `Copy URL: ${url}` };
    }
  }

  // ----- Built-in Local Atlas NT4 Server (`atlas-nt` / `orion-nt4`) -------------------------
  const localSrv = $derived(topic<LocalServerStatus>("local_server"));
  let localPort = $state(5810);
  let localPersist = $state(false);
  let localSrvBusy = $state(false);
  let localSrvNote = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  async function toggleLocalServer() {
    if (localSrvBusy) return;
    localSrvBusy = true;
    localSrvNote = null;
    try {
      if (localSrv?.running) {
        await call<LocalServerStatus>("local_server.stop");
        localSrvNote = { tone: "info", text: "Built-in local NT4 server stopped." };
      } else {
        const res = await call<LocalServerStatus>("local_server.start", {
          port: Math.max(1024, Math.min(65535, Number(localPort) || 5810)),
          persist: localPersist,
        });
        localSrvNote = { tone: "ok", text: `Local NT4 server listening on ${res.bind}.` };
      }
    } catch (error) {
      localSrvNote = { tone: "err", text: words(error) };
    } finally {
      localSrvBusy = false;
    }
  }

  // ----- Release Channels & Sources (Official Locked Prometheus + Custom Channels) ----------
  let newChName = $state("");
  let newChUrl = $state("");
  let editChOrig = $state("");
  let editChName = $state("");
  let editChUrl = $state("");
  let chNote = $state<{ tone: "ok" | "err"; text: string } | null>(null);
  const customChannels = $derived<CustomChannel[]>(
    (current?.custom_channels ?? []).map((c) => ({ ...c, enabled: c.enabled !== false })),
  );
  const subscribedOfficial = $derived<string[]>(
    current?.subscribed_channels && current.subscribed_channels.length > 0
      ? current.subscribed_channels
      : ["dev", "beta", "stable"],
  );
  const allChannels = $derived<string[]>([
    ...CHANNELS.filter((c) => subscribedOfficial.includes(c) || current?.channel === c),
    ...customChannels.filter((c) => c.enabled !== false).map((c) => c.name),
  ]);

  function toggleOfficialTrack(track: (typeof CHANNELS)[number]) {
    if (!current) return;
    const has = subscribedOfficial.includes(track);
    let next = has ? subscribedOfficial.filter((t) => t !== track) : [...subscribedOfficial, track];
    if (next.length === 0) {
      chNote = { tone: "err", text: "At least one official Prometheus channel track must stay enabled." };
      return;
    }
    chNote = null;
    const patch: Partial<Settings> = { subscribed_channels: next };
    if (has && current.channel === track) patch.channel = next[0]!;
    void set(patch);
  }

  function addCustomChannel() {
    if (!current) return;
    const name = newChName.trim();
    const url = newChUrl.trim();
    if (!name) {
      chNote = { tone: "err", text: "Enter a channel name (e.g. team-1234)." };
      return;
    }
    if (CHANNELS.includes(name.toLowerCase() as (typeof CHANNELS)[number])) {
      chNote = { tone: "err", text: `"${name}" is a built-in official Prometheus channel.` };
      return;
    }
    if (!url.startsWith("https://") && !url.startsWith("http://")) {
      chNote = { tone: "err", text: "Feed URL must start with https:// or http://." };
      return;
    }
    const next = [...customChannels.filter((c) => c.name !== name), { name, url, enabled: true }];
    void set({ custom_channels: next });
    newChName = "";
    newChUrl = "";
    chNote = { tone: "ok", text: `Added release channel "${name}".` };
  }

  function toggleCustomChannel(name: string) {
    if (!current) return;
    const next = customChannels.map((c) => (c.name === name ? { ...c, enabled: !(c.enabled !== false) } : c));
    const toggled = next.find((c) => c.name === name);
    const patch: Partial<Settings> = { custom_channels: next };
    if (toggled && !toggled.enabled && current.channel === name) {
      patch.channel = subscribedOfficial[0] ?? "stable";
    }
    void set(patch);
  }

  function startEditCustomChannel(ch: CustomChannel) {
    editChOrig = ch.name;
    editChName = ch.name;
    editChUrl = ch.url;
    chNote = null;
  }

  function saveEditCustomChannel() {
    if (!current || !editChOrig) return;
    const name = editChName.trim();
    const url = editChUrl.trim();
    if (!name || (!url.startsWith("https://") && !url.startsWith("http://"))) {
      chNote = { tone: "err", text: "Enter a valid channel name and http(s):// feed URL." };
      return;
    }
    const next = customChannels.map((c) =>
      c.name === editChOrig ? { name, url, enabled: c.enabled !== false } : c,
    );
    const patch: Partial<Settings> = { custom_channels: next };
    if (current.channel === editChOrig) patch.channel = name;
    void set(patch);
    editChOrig = "";
    chNote = { tone: "ok", text: `Updated channel "${name}".` };
  }

  function removeCustomChannel(name: string) {
    if (!current) return;
    const next = customChannels.filter((c) => c.name !== name);
    const patch: Partial<Settings> = { custom_channels: next };
    if (current.channel === name) patch.channel = subscribedOfficial[0] ?? "dev";
    if (editChOrig === name) editChOrig = "";
    void set(patch);
  }

  onMount(() => {
    const onOpenDiag = () => (diagModalOpen = true);
    window.addEventListener("atlas:open-diagnostics", onOpenDiag);
    return () => window.removeEventListener("atlas:open-diagnostics", onOpenDiag);
  });

  const readInfo = () =>
    call<SupportInfo>("support.info")
      .then((answer) => (info = answer))
      .catch((error) => logUiError("support.info", error));
  $effect(() => {
    void readInfo();
  });

  async function makeBundle() {
    said = null;
    try {
      bundle = await call<Bundle>("support.make_bundle");
      void readInfo();
    } catch (error) {
      said = { where: "support", words: words(error) };
    }
  }

  async function open(name: string) {
    said = null;
    try {
      await call(name);
    } catch (error) {
      said = { where: "support", words: words(error) };
    }
  }

  // ----- Live Orion, NetworkTables 4 (NT4) & Device Identity (Orion-capable boards ONLY!) ---
  const onlineBoards = $derived(
    inventory().devices.filter(
      (d) =>
        d.presence === "online" &&
        d.identity.state === "running" &&
        d.role !== "controller" &&
        !isUsbSerialMcu(d),
    ),
  );
  let targetBoardId = $state("");
  const activeBoard = $derived(
    onlineBoards.find((b) => b.id === targetBoardId) ?? onlineBoards[0] ?? null,
  );
  $effect(() => {
    if (!targetBoardId && onlineBoards.length > 0) {
      targetBoardId = onlineBoards[0]!.id;
    } else if (targetBoardId && onlineBoards.length > 0 && !onlineBoards.some((b) => b.id === targetBoardId)) {
      targetBoardId = onlineBoards[0]!.id;
    }
  });

  let nt4Loading = $state(false);
  let nt4Saving = $state(false);
  let nt4State = $state<Nt4Config | null>(null);
  let nt4Team = $state<number | null>(null);
  let nt4Server = $state("");
  let nt4Off = $state(false);
  let nt4Name = $state("");
  let nt4PeriodMs = $state<number | null>(null);
  let nt4PublishText = $state("");
  let nt4AcceptText = $state("");
  let nt4Note = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  let hostInfo = $state<HostnameInfo | null>(null);
  let hostDraft = $state("");
  let hostSaving = $state(false);
  let loadedBoardId = "";
  // Switching A → B → A can leave two reads of A in flight. Only the latest
  // load or write may populate the form or unlock it for edits.
  let nt4Request = 0;
  const nt4Locked = $derived(nt4Loading || nt4Saving || !nt4State);

  function applyNt4ToForm(cfg: Nt4Config) {
    nt4State = cfg;
    nt4Off = cfg.mode === "off";
    nt4Server = cfg.server ?? "";
    nt4Team = parseTeamFromServer(cfg.server);
    nt4Name = cfg.name ?? "";
    nt4PeriodMs = cfg.period_ms ?? null;
    nt4PublishText = joinRules(cfg.publish);
    nt4AcceptText = joinRules(cfg.accept);
  }

  // The fields are disabled while this runs: what it reads replaces them, so an edit typed into them meanwhile was lost
  // (a team typed as Settings opened lost the server it filled).
  async function loadBoardOrionConfig(boardId: string) {
    if (!boardId) return;
    const request = ++nt4Request;
    nt4Saving = false;
    nt4Loading = true;
    nt4Note = null;
    // Blank until this board says: never the last board's, never a default's.
    nt4State = null;
    nt4Off = false;
    nt4Team = null;
    nt4Server = nt4Name = nt4PublishText = nt4AcceptText = "";
    nt4PeriodMs = null;
    hostInfo = null;
    hostDraft = "";
    try {
      const [cfgRes, hostRes] = await Promise.allSettled([
        getBoardNt4(boardId),
        getBoardHostname(boardId),
      ]);
      if (request !== nt4Request) return;
      if (cfgRes.status === "fulfilled" && cfgRes.value) {
        applyNt4ToForm(cfgRes.value);
      } else if (cfgRes.status === "rejected") {
        nt4Note = { tone: "err", text: words(cfgRes.reason) };
      }
      if (hostRes.status === "fulfilled" && hostRes.value) {
        hostInfo = hostRes.value;
        hostDraft = hostRes.value.hostname ?? "";
      } else if (hostRes.status === "rejected" && !nt4Note) {
        nt4Note = { tone: "err", text: words(hostRes.reason) };
      }
    } finally {
      if (request === nt4Request) nt4Loading = false;
    }
  }

  $effect(() => {
    const bid = activeBoard?.id ?? "";
    if (!bid || bid === loadedBoardId) return;
    loadedBoardId = bid;
    void loadBoardOrionConfig(bid);
  });
  // Whether the board's NT4 is connected is asked again while the page is open; the form keeps what is typed.
  $effect(() => {
    const bid = activeBoard?.id ?? "";
    if (!bid) return;
    let asking = false;
    const timer = setInterval(async () => {
      if (asking || nt4Loading || nt4Saving || document.hidden) return;
      asking = true;
      const request = nt4Request;
      const now = await getBoardNt4(bid).catch(() => null);
      asking = false;
      if (!now || bid !== loadedBoardId || request !== nt4Request) return;
      if (nt4State) nt4State = now;
      else applyNt4ToForm(now);
    }, 5000);
    return () => clearInterval(timer);
  });

  async function saveNt4Live() {
    if (!activeBoard || nt4Locked) return;
    const request = ++nt4Request;
    nt4Saving = true;
    nt4Note = null;
    breadcrumb(`settings apply NT4 on ${activeBoard.id}`);
    const sent = nt4Patch({
      off: nt4Off,
      server: nt4Server,
      team: nt4Team,
      name: nt4Name,
      periodMs: nt4PeriodMs ?? 0,
      publishText: nt4PublishText,
      acceptText: nt4AcceptText,
    });
    if ("hint" in sent) {
      nt4Note = { tone: "err", text: sent.hint };
      nt4Saving = false;
      return;
    }
    try {
      const updated = await setBoardNt4(activeBoard.id, sent.patch);
      if (request !== nt4Request) return;
      applyNt4ToForm(updated);
      setPref("defaultTeam", nt4Team);
      nt4Note = {
        tone: updated.supported ? "ok" : "info",
        text: updated.supported
          ? `Applied NT4 settings live on ${nameOf(activeBoard)} (${updated.server || "disabled"}, ${updated.period_ms} ms) — no restart required.`
          : updated.status || `Saved NT4 defaults for ${nameOf(activeBoard)}.`,
      };
    } catch (error) {
      if (request === nt4Request) nt4Note = { tone: "err", text: words(error) };
    } finally {
      if (request === nt4Request) nt4Saving = false;
    }
  }

  async function resetNt4Live() {
    if (!activeBoard || nt4Saving || nt4Loading) return;
    const request = ++nt4Request;
    nt4Saving = true;
    nt4Note = null;
    breadcrumb(`settings reset NT4 on ${activeBoard.id}`);
    try {
      const updated = await resetBoardNt4(activeBoard.id);
      if (request !== nt4Request) return;
      applyNt4ToForm(updated);
      nt4Note = { tone: "ok", text: `Reset NT4 settings on ${nameOf(activeBoard)} to defaults.` };
    } catch (error) {
      if (request === nt4Request) nt4Note = { tone: "err", text: words(error) };
    } finally {
      if (request === nt4Request) nt4Saving = false;
    }
  }

  async function saveHostname(resetToDefault = false) {
    if (!activeBoard || hostSaving) return;
    hostSaving = true;
    nt4Note = null;
    breadcrumb(`settings ${resetToDefault ? "reset" : "set"} hostname on ${activeBoard.id}`);
    try {
      const res = await setBoardHostname(activeBoard.id, resetToDefault ? "" : hostDraft.trim());
      hostInfo = res;
      hostDraft = res.hostname ?? "";
      nt4Note = {
        tone: "ok",
        text: res.said
          ? `Hostname: ${res.hostname}.local (${res.said})`
          : `Board hostname updated to ${res.hostname}.local.`,
      };
    } catch (error) {
      nt4Note = { tone: "err", text: words(error) };
    } finally {
      hostSaving = false;
    }
  }
</script>

<Page
  title="Settings"
  crumb="Atlas /"
  grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);"
>
  <div class="settings-shell">
    <div class="settings-grid">
      <!-- Top Full-Width Card: Live Orion, NetworkTables 4 (NT4) & Device Identity -->
      <section class="panel" style="grid-column:1/-1" data-panel="orion-nt4">
        <div class="ph">
          <h2>Orion, NetworkTables (NT4) &amp; Device Identity</h2>
          {#if activeBoard}
            {#if nt4State?.connected}
              <span class="chip ok"><span class="dot ok pulse"></span>NT4 Live</span>
            {:else if nt4State?.supported}
              <span class="chip neu">{nt4State.mode === "off" ? "NT4 Off" : "NT4 not connected"}</span>
            {:else}
              <span class="chip neu">{nt4Loading ? "Reading…" : "—"}</span>
            {/if}
          {/if}
          <span class="grow"></span>
          {#if onlineBoards.length > 1}
            <label class="board-pick-lbl">
              <span class="faint">Board</span>
              <select
                class="sel mono"
                aria-label="Target board for Orion and NT4 settings"
                bind:value={targetBoardId}
              >
                {#each onlineBoards as b (b.id)}
                  <option value={b.id}>{nameOf(b)}{b.ip ? ` (${b.ip})` : ""}</option>
                {/each}
              </select>
            </label>
          {:else if activeBoard}
            <span class="chip neu mono">{nameOf(activeBoard)}{activeBoard.ip ? ` · ${activeBoard.ip}` : ""}</span>
          {/if}
          {#if activeBoard}
            <button
              type="button"
              class="btn sm quiet"
              disabled={nt4Loading || nt4Saving}
              onclick={() => activeBoard && loadBoardOrionConfig(activeBoard.id)}
            >
              <Icon name="retry" />Refresh
            </button>
          {/if}
        </div>
        <div class="pb" style="gap: 6px">
          {#if !activeBoard}
            <div class="faint" style="font-size:11.5px">
              Connect an online Orion board to configure live NetworkTables 4 (NT4) and mDNS hostname settings here.
            </div>
          {:else}
            {#if nt4Note}
              <Notice tone={nt4Note.tone} text={nt4Note.text} ondismiss={() => (nt4Note = null)} />
            {/if}
            <div class="orion-set-grid">
              <!-- Left: Live NetworkTables 4 (NT4) Bridge -->
              <div class="sub-card">
                <div style="display:flex;align-items:center;gap:6px">
                  <b>NetworkTables 4 (NT4) Bridge</b>
                  <HelpTip text="Applies live to the board's Orion NT4 bridge without restarting Orion or dropping camera streams." />
                  <span class="sp"></span>
                  {#if nt4State?.status}
                    <span class="faint mono ell" style="font-size:10px;max-width:220px" title={nt4State.status}>{nt4State.status}</span>
                  {/if}
                </div>

                {#if nt4Peer(nt4State)}
                  <div class="mono ell" data-nt4-peer>Connected to {nt4Peer(nt4State)}</div>
                {/if}
                <div class="nt4-fields">
                  <div class="nf">
                    <span class="faint">NT4 Client</span>
                    <div class="seg" role="radiogroup" aria-label="NT4 client mode">
                      <button type="button" role="radio" aria-checked={nt4State !== null && !nt4Off} class:on={nt4State !== null && !nt4Off} disabled={nt4Locked} onclick={() => (nt4Off = false)}>On</button>
                      <button type="button" role="radio" aria-checked={nt4State !== null && nt4Off} class:on={nt4State !== null && nt4Off} disabled={nt4Locked} onclick={() => (nt4Off = true)}>Off</button>
                    </div>
                  </div>
                  <label class="nf">
                    <span class="faint">FRC Team #</span>
                    <input
                      type="number"
                      class="inp mono"
                      min="1"
                      max="25599"
                      aria-label="NT4 FRC Team Number"
                      disabled={nt4Locked}
                      bind:value={nt4Team}
                      oninput={(event) => {
                        nt4Off = false;
                        nt4Server = teamToServer(event.currentTarget.valueAsNumber);
                      }}
                    />
                  </label>
                  <label class="nf">
                    <span class="faint">NT4 Server Address</span>
                    <input
                      type="text"
                      class="inp mono"
                      placeholder="Host or IP address"
                      aria-label="NT4 Server Address"
                      disabled={nt4Locked}
                      bind:value={nt4Server}
                      oninput={(event) => { nt4Off = false; nt4Team = parseTeamFromServer(event.currentTarget.value); }}
                    />
                  </label>
                  <label class="nf">
                    <span class="faint">NT4 Identity Name</span>
                    <input
                      type="text"
                      class="inp mono"
                      placeholder={nameOf(activeBoard)}
                      aria-label="NT4 Identity Name"
                      disabled={nt4Locked}
                      bind:value={nt4Name}
                    />
                  </label>
                  <label class="nf">
                    <span class="faint">Publish Period (ms)</span>
                    <input
                      type="number"
                      class="inp mono"
                      min="5"
                      max="5000"
                      step="5"
                      aria-label="NT4 Publish Period ms"
                      disabled={nt4Locked}
                      bind:value={nt4PeriodMs}
                    />
                  </label>
                  <label class="nf">
                    <span class="faint">Publish Rules <HelpTip text="Comma-separated Orion topic prefixes published to NetworkTables (e.g. lemnos.*, styx.*)." /></span>
                    <input
                      type="text"
                      class="inp mono"
                      placeholder="lemnos.*, styx.*"
                      aria-label="NT4 Publish Rules"
                      disabled={nt4Locked}
                      bind:value={nt4PublishText}
                    />
                  </label>
                  <label class="nf">
                    <span class="faint">Accept Rules <HelpTip text="Comma-separated NT4 topics mirrored back into Orion (e.g. robot.*)." /></span>
                    <input
                      type="text"
                      class="inp mono"
                      placeholder="robot.*"
                      aria-label="NT4 Accept Rules"
                      disabled={nt4Locked}
                      bind:value={nt4AcceptText}
                    />
                  </label>
                </div>

                <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;margin-top:2px">
                  <button
                    type="button"
                    class="btn sm pri"
                    data-nt4-apply
                    disabled={nt4Locked}
                    onclick={saveNt4Live}
                  >
                    <Icon name="check" />{nt4Saving ? "Applying…" : "Apply Live (No Restart)"}
                  </button>
                  <button
                    type="button"
                    class="btn sm quiet"
                    data-nt4-reset
                    disabled={nt4Saving || nt4Loading}
                    onclick={resetNt4Live}
                  >
                    Reset to Defaults
                  </button>
                </div>
              </div>

              <!-- Right: Device Identity & mDNS Hostname -->
              <div class="sub-card">
                <div style="display:flex;align-items:center;gap:6px">
                  <b>Device Identity &amp; mDNS Hostname</b>
                  <HelpTip text="Updates the board's hostname and *.local mDNS advertisement over Orion." />
                </div>

                <label class="nf">
                  <span class="faint">Board Hostname (*.local)</span>
                  <div style="display:flex;align-items:center;gap:6px">
                    <input
                      type="text"
                      class="inp mono"
                      style="flex:1"
                      placeholder={hostInfo?.default_hostname ?? ""}
                      aria-label="Board Hostname"
                      disabled={nt4Loading}
                      bind:value={hostDraft}
                      onkeydown={(e) => {
                        if (e.key === "Enter") void saveHostname(false);
                      }}
                    />
                    <span class="faint mono" style="font-size:11px">.local</span>
                  </div>
                </label>

                <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap">
                  <button
                    type="button"
                    class="btn sm pri"
                    data-hostname-apply
                    disabled={hostSaving || nt4Loading || !hostDraft.trim()}
                    onclick={() => saveHostname(false)}
                  >
                    <Icon name="check" />{hostSaving ? "Saving…" : "Apply Hostname"}
                  </button>
                  <button
                    type="button"
                    class="btn sm quiet"
                    disabled={hostSaving || nt4Loading}
                    onclick={() => saveHostname(true)}
                  >
                    Reset Default
                  </button>
                </div>

                <div class="id-kv mono">
                  <div><span class="faint">Orion Endpoint</span><span>{activeBoard.identity.address || "—"}</span></div>
                  <div><span class="faint">Active mDNS</span><span>{hostInfo?.hostname ? `${hostInfo.hostname}.local` : "—"}</span></div>
                  <div><span class="faint">Image Default</span><span>{hostInfo?.default_hostname ? `${hostInfo.default_hostname}.local` : "—"}</span></div>
                </div>
              </div>
            </div>
          {/if}
        </div>
      </section>

      <!-- Built-in Orion / USB Gateway (exposes USB-attached serial boards over Orion) -->
      {#if !IS_WEB_MODE}
        <section class="panel" style="grid-column:1/-1" data-panel="usb-gateway">
          <div class="ph">
            <h2>Built-in Orion / USB Gateway</h2>
            <HelpTip text="Exposes USB-attached serial boards directly over Orion so `atlas`, `orion`, and remote Atlas hosts can connect via orion+tcp:// without a separate daemon. Loopback-only by default; enable LAN Share to expose on 0.0.0.0." />
            {#if usbGw?.running}
              <span class="chip ok" data-usb-gw-status>
                <span class="dot ok pulse"></span>{usbGw.lan ? "LAN Shared" : "Loopback"} · {usbGw.bind}
              </span>
              <span class="chip neu mono">{usbGw.serving_devices} USB {usbGw.serving_devices === 1 ? "board" : "boards"}</span>
              <span class="chip neu mono">{usbGw.clients} {usbGw.clients === 1 ? "client" : "clients"}</span>
            {:else}
              <span class="chip neu" data-usb-gw-status>Inactive</span>
            {/if}
            <span class="grow"></span>
            <label class="board-pick-lbl" style="cursor:pointer">
              <input
                type="checkbox"
                data-usb-gw-lan
                aria-label="Share Orion/USB gateway on LAN"
                disabled={gwBusy || !usbGw?.running}
                checked={Boolean(usbGw?.lan)}
                onchange={(e) => void configureGateway({ lan: e.currentTarget.checked })}
              />
              <span class="faint">LAN Share (0.0.0.0)</span>
            </label>
          </div>
          <div class="pb" style="gap:8px">
            <div class="local-srv-row">
              <div class="faint" style="font-size:11.5px;flex:1;min-width:220px">
                Local CLI tools auto-discover this gateway via <code class="mono">gateway.json</code>. Turn on LAN Share or run <code class="mono">atlas tunnel</code> on another machine to reach USB boards remotely.
              </div>
              <label class="board-pick-lbl">
                <span class="faint">Port</span>
                <input
                  type="number"
                  class="inp mono"
                  style="width:82px;height:24px"
                  min="1024"
                  max="65535"
                  aria-label="Orion USB Gateway Port"
                  disabled={gwBusy || !usbGw?.running}
                  value={gwPortDraft}
                  oninput={(e) => {
                    gwPortTouched = true;
                    gwPortDraft = Number(e.currentTarget.value);
                  }}
                />
              </label>
              <button
                type="button"
                class="btn sm"
                data-usb-gw-apply
                disabled={gwBusy || !usbGw?.running}
                onclick={() =>
                  void configureGateway({
                    port: Math.max(1024, Math.min(65535, Math.round(Number(gwPortDraft) || 9210))),
                    lan: Boolean(usbGw?.lan),
                  })}
              >
                <Icon name="check" />{gwBusy ? "Applying…" : "Apply Port"}
              </button>
            </div>

            {#if usbGw?.url}
              <div class="gw-urls" data-usb-gw-urls>
                <div class="gw-url-row">
                  <span class="chip neu mono">Local</span>
                  <code class="mono gw-url-code" data-usb-gw-url>{usbGw.url}</code>
                  <button
                    type="button"
                    class="btn sm quiet"
                    data-usb-gw-copy
                    onclick={() => usbGw?.url && copyGatewayUrl(usbGw.url)}
                  >
                    <Icon name={gwCopied === usbGw.url ? "check" : "copy"} />
                    {gwCopied === usbGw.url ? "Copied" : "Copy"}
                  </button>
                </div>
                {#if usbGw.lan && usbGw.lan_urls.length > 0}
                  {#each usbGw.lan_urls as lanUrl (lanUrl)}
                    <div class="gw-url-row">
                      <span class="chip ok mono">LAN</span>
                      <code class="mono gw-url-code">{lanUrl}</code>
                      <button
                        type="button"
                        class="btn sm quiet"
                        onclick={() => copyGatewayUrl(lanUrl)}
                      >
                        <Icon name={gwCopied === lanUrl ? "check" : "copy"} />
                        {gwCopied === lanUrl ? "Copied" : "Copy"}
                      </button>
                    </div>
                  {/each}
                {/if}
              </div>
            {/if}

            {#if usbGw && usbGw.ports.length > 0}
              <div class="gw-ports" data-usb-gw-ports>
                {#each usbGw.ports as p (p.path)}
                  <div class="gw-port-row mono">
                    <span class="chip {p.state === 'serving' ? 'ok' : p.state === 'waiting' ? 'warn' : 'neu'}">{p.state}</span>
                    <b>{p.device ?? p.path}</b>
                    <span class="faint">{p.path}</span>
                    {#if p.usb?.product}<span class="faint">· {p.usb.product}</span>{/if}
                    {#if p.why}<span class="faint">· {p.why}</span>{/if}
                  </div>
                {/each}
              </div>
            {:else if usbGw?.running}
              <div class="faint mono" style="font-size:11px" data-usb-gw-empty>
                No USB-serial boards attached right now. Plug in a board to serve it automatically over Orion.
              </div>
            {/if}

            {#if usbGw?.note}
              <Notice tone="info" text={usbGw.note} dismissible={false} />
            {/if}
            {#if gwNote}
              <Notice tone={gwNote.tone} text={gwNote.text} ondismiss={() => (gwNote = null)} />
            {/if}
            {#if usbGw?.last_error}
              <Notice tone="err" text={usbGw.last_error} dismissible={false} />
            {/if}
          </div>
        </section>
      {/if}

      <!-- Built-in Local Atlas NT4 Server (separate from Per-Board Orion/NT4 config!) -->
      {#if !IS_WEB_MODE}
        <section class="panel" style="grid-column:1/-1" data-panel="local-server">
          <div class="ph">
            <h2>Built-in Local Atlas NT4 Server</h2>
            <HelpTip text="Runs an in-process NetworkTables 4 (NT4) server right on this computer for bench testing without a RoboRIO or SystemCore." />
            {#if localSrv?.running}
              <span class="chip ok"><span class="dot ok pulse"></span>Running · {localSrv.bind}</span>
              <span class="chip neu mono">{localSrv.clients} {localSrv.clients === 1 ? "client" : "clients"}</span>
              <span class="chip neu mono">{localSrv.topics} {localSrv.topics === 1 ? "topic" : "topics"}</span>
            {:else}
              <span class="chip neu">Stopped</span>
            {/if}
            <span class="grow"></span>
            <button
              type="button"
              class="btn sm {localSrv?.running ? 'danger' : 'pri'}"
              data-local-server-toggle
              disabled={localSrvBusy}
              onclick={toggleLocalServer}
            >
              <Icon name={localSrv?.running ? "stop" : "play"} />
              {localSrvBusy ? "Working…" : localSrv?.running ? "Stop Local Server" : "Start Local NT4 Server"}
            </button>
          </div>
          <div class="pb" style="gap:8px">
            <div class="local-srv-row">
              <div class="faint" style="font-size:11.5px;flex:1;min-width:220px">
                Host a local NT4 server directly from Atlas Desktop so Raze boards can point their NT4 Server Address to this laptop on the bench.
              </div>
              <label class="board-pick-lbl">
                <span class="faint">Port</span>
                <input
                  type="number"
                  class="inp mono"
                  style="width:82px;height:24px"
                  min="1024"
                  max="65535"
                  disabled={Boolean(localSrv?.running)}
                  bind:value={localPort}
                />
              </label>
              <label class="board-pick-lbl" style="cursor:pointer">
                <input type="checkbox" disabled={Boolean(localSrv?.running)} bind:checked={localPersist} />
                <span class="faint">Persist topics</span>
              </label>
            </div>
            {#if localSrvNote}
              <Notice tone={localSrvNote.tone} text={localSrvNote.text} ondismiss={() => (localSrvNote = null)} />
            {/if}
            {#if localSrv?.last_error}
              <Notice tone="err" text={localSrv.last_error} dismissible={false} />
            {/if}
          </div>
        </section>
      {/if}

      <!-- Top Left: Appearance, Units, 3D Quality & Telemetry (synced across all workspaces) -->
  <section class="panel" data-panel="appearance">
    <div class="ph">
      <h2>Appearance, Units &amp; 3D Studio</h2>
      <span class="chip neu">Synced live</span>
    </div>
    <div class="pb" style="gap:9px">
      <div class="set-row">
        <div>
          <b>Theme</b>
          <div class="faint" style="font-size:11px">Crisp slate workspace with crimson accents.</div>
        </div>
        <div class="seg" role="radiogroup" aria-label="Theme">
          {#each THEMES as th (th)}
            <button type="button" class:on={(current?.theme ?? "system") === th} data-theme-choice={th} onclick={() => current && set({ theme: th })}>
              {th}
            </button>
          {/each}
        </div>
      </div>

      <div class="set-row">
        <div>
          <b>Dimension Units</b>
          <div class="faint" style="font-size:11px">Synced with Calibration &amp; Robot Mount Studio.</div>
        </div>
        <PrefsControls showUnits={true} />
      </div>

      <div class="set-row">
        <div>
          <b>3D Quality &amp; FPS Cap</b>
          <div class="faint" style="font-size:11px">Controls DPR, shadows, and render cap in Localization, IMU &amp; Calibration.</div>
        </div>
        <PrefsControls showQuality={true} showFps={true} />
      </div>

      <div class="set-row">
        <div>
          <b>Telemetry Rate</b>
          <div class="faint" style="font-size:11px">Target live chart and IMU refresh cadence.</div>
        </div>
        <PrefsControls showHz={true} />
      </div>

      <div class="set-row">
        <div>
          <b>Default FRC Team # &amp; Auto-Save Mounts</b>
          <div class="faint" style="font-size:11px">Pre-fills NT4 Team # and saves camera poses automatically.</div>
        </div>
        <div style="display:flex;align-items:center;gap: 6px">
          <input
            type="number"
            class="inp mono"
            style="width:82px;height:24px"
            aria-label="Default FRC Team Number"
            value={prefs.defaultTeam ?? ""}
            placeholder="none"
            onchange={(e) => {
              const team = Math.round(Number(e.currentTarget.value));
              setPref("defaultTeam", team >= 1 && team <= 25599 ? team : null);
            }}
          />
          <button
            type="button"
            class="sw {prefs.autoSaveMounts ? 'on' : ''}"
            role="switch"
            aria-checked={prefs.autoSaveMounts}
            aria-label="Auto-save camera mounts"
            onclick={() => setPref("autoSaveMounts", !prefs.autoSaveMounts)}
          ></button>
        </div>
      </div>

      <div class="set-row">
        <div>
          <b>Show Camera FOV Frustums in Localization</b>
          <div class="faint" style="font-size:11px">Active camera cone hides automatically in Camera POV.</div>
        </div>
        <button
          type="button"
          class="sw {prefs.showFrustums ? 'on' : ''}"
          role="switch"
          aria-checked={prefs.showFrustums}
          aria-label="Show FOV frustums"
          onclick={() => setPref("showFrustums", !prefs.showFrustums)}
        ></button>
      </div>

      <div class="set-row">
        <div>
          <b>Auto-Reconnect Telemetry Grid &amp; Streams</b>
          <div class="faint" style="font-size:11px">Automatically resume Orion telemetry widgets and camera feeds after board restarts.</div>
        </div>
        <button
          type="button"
          class="sw {prefs.autoReconnect ? 'on' : ''}"
          role="switch"
          aria-checked={prefs.autoReconnect}
          aria-label="Auto-reconnect telemetry and streams"
          onclick={() => setPref("autoReconnect", !prefs.autoReconnect)}
        ></button>
      </div>
    </div>
  </section>

  <!-- Top Right: Release Channels, Slots & Updates -->
  <section class="panel" data-panel="updates">
    <div class="ph">
      <h2>Release Channels &amp; Slots</h2>
      <span class="grow"></span>
      {#if checked}<span class="faint">{checked}</span>{/if}
    </div>
    <div class="pb" style="gap: 6px">
      {#if !current}
        <Skel rows={3} row="" style="height:22px" />
      {:else}
        <div class="set-row">
          <div>
            <b>Active Release Channel</b>
            <div class="faint" style="font-size:11px">Controls OS image releases and Atlas self-updates.</div>
          </div>
          <div class="seg" role="radiogroup" aria-label="Release channel">
            {#each allChannels as ch (ch)}
              <button type="button" class:on={current.channel === ch} data-channel={ch} onclick={() => set({ channel: ch })}>{ch}</button>
            {/each}
          </div>
        </div>

        <!-- Built-in Official Prometheus Dynamics Channel (Locked, Non-Removable) -->
        <div class="sub-card" data-official-channel>
          <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap">
            <Icon name="lock" />
            <b>Prometheus Dynamics Official</b>
            <span class="chip ok">Built-in · Locked</span>
            <span class="sp"></span>
            <span class="faint" style="font-size:10.5px">Track subscriptions</span>
          </div>
          <div class="official-tracks">
            {#each CHANNELS as track (track)}
              {@const subscribed = subscribedOfficial.includes(track)}
              <button
                type="button"
                class="track-pill"
                class:on={subscribed}
                data-official-track={track}
                onclick={() => toggleOfficialTrack(track)}
              >
                <span class="dot {subscribed ? 'ok' : 'off'}"></span>
                <span>{track.charAt(0).toUpperCase() + track.slice(1)}</span>
              </button>
            {/each}
            <span class="faint mono ell" style="font-size:10px;margin-left:auto">Signed releases · Non-removable</span>
          </div>
        </div>

        <div class="sub-card" data-custom-channels>
          <div style="display:flex;align-items:center;gap:6px">
            <b>Custom Release Channels &amp; Sources</b>
            <HelpTip text="Add team or bench signed release feeds alongside official tracks. Toggle, edit, or delete custom sources anytime." />
            <span class="sp"></span>
            <span class="chip neu">{customChannels.length} custom</span>
          </div>
          {#if customChannels.length > 0}
            <div class="ch-list">
              {#each customChannels as ch (ch.name)}
                {#if editChOrig === ch.name}
                  <div class="ch-add-row">
                    <input class="inp mono" style="width:110px" bind:value={editChName} aria-label="Edit channel name" />
                    <input class="inp mono" style="flex:1;min-width:120px" bind:value={editChUrl} aria-label="Edit channel URL" />
                    <button type="button" class="btn sm pri" onclick={saveEditCustomChannel}>Save</button>
                    <button type="button" class="btn sm quiet" onclick={() => (editChOrig = "")}>Cancel</button>
                  </div>
                {:else}
                  <div class="ch-row mono" class:ch-disabled={ch.enabled === false}>
                    <button
                      type="button"
                      class="sw {ch.enabled !== false ? 'on' : ''}"
                      role="switch"
                      aria-checked={ch.enabled !== false}
                      aria-label="Enable channel {ch.name}"
                      onclick={() => toggleCustomChannel(ch.name)}
                    ></button>
                    <b>{ch.name}</b>
                    <span class="faint ell" style="flex:1">{ch.url}</span>
                    <button type="button" class="btn sm quiet" title="Edit channel" onclick={() => startEditCustomChannel(ch)}>
                      <Icon name="edit" />
                    </button>
                    <button type="button" class="btn sm quiet" title="Delete channel" onclick={() => removeCustomChannel(ch.name)}>
                      <Icon name="trash" />
                    </button>
                  </div>
                {/if}
              {/each}
            </div>
          {/if}
          <div class="ch-add-row">
            <input class="inp mono" style="width:116px" placeholder="team-1234" aria-label="Custom channel name" bind:value={newChName} />
            <input class="inp mono" style="flex:1;min-width:140px" placeholder="https://releases.example.org/feed.json" aria-label="Custom feed URL" bind:value={newChUrl} />
            <button type="button" class="btn sm" data-add-channel onclick={addCustomChannel}>
              <Icon name="plus" />Add
            </button>
          </div>
          {#if chNote}
            <Notice tone={chNote.tone} text={chNote.text} ondismiss={() => (chNote = null)} />
          {/if}
        </div>

        <div class="set-row">
          <div>
            <b>Default keep-last slots</b>
            <div class="faint" style="font-size:11px">Historical OS slots kept per board before pruning.</div>
          </div>
          <select
            class="sel"
            aria-label="Default keep-last slots"
            value={current.keep_last}
            onchange={(e) => set({ keep_last: Number(e.currentTarget.value) })}
          >
            {#each KEEP as n (n)}<option value={n}>{n}</option>{/each}
          </select>
        </div>

        <div class="sub-card" data-update-card>
          <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap">
            <b>Atlas Self-Update</b>
            <span class="chip neu mono" data-atlas-version>v{app.version}</span>
            <span class="chip neu" data-update-kind>{updateKindLabel}</span>
            <span class="sp"></span>
            {#if update?.phase === "checking" || update?.phase === "retrying"}
              <button type="button" class="btn sm quiet" data-update-stop onclick={() => ask("update.stop")}>Stop</button>
            {:else if update?.phase === "available"}
              <button type="button" class="btn sm pri" data-update-download onclick={() => ask("update.download")}>
                Download {update.version}
              </button>
              <button type="button" class="btn sm quiet" data-update-check onclick={() => ask("update.check")}>Check now</button>
            {:else if update?.phase === "downloading"}
              <button type="button" class="btn sm quiet" data-update-cancel onclick={() => ask("update.cancel")}>Cancel</button>
            {:else if update?.phase === "ready"}
              <button type="button" class="btn sm pri" data-update-apply onclick={() => ask("update.apply")}>Apply update</button>
            {:else if update?.phase === "applied"}
              <button type="button" class="btn sm pri" data-update-restart onclick={() => ask("update.restart")}>Restart Atlas</button>
            {:else}
              <button type="button" class="btn sm" data-update-check onclick={() => ask("update.check")}>Check now</button>
            {/if}
          </div>

          <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;font-size:11px" class="faint">
            {#if update?.source_kind === "signed-feed"}
              <span>Signed release feed</span>
            {:else if editingRepo}
              <input
                class="inp mono"
                style="flex:1;min-width:180px;height:24px;font-size:11px"
                aria-label="GitHub update repository"
                placeholder="Prometheus-Dynamics/Atlas-Hardware-Manager"
                data-update-repo-input
                bind:value={repoDraft}
                onkeydown={(e) => {
                  if (e.key === "Enter") saveUpdateRepo();
                  if (e.key === "Escape") editingRepo = false;
                }}
              />
              <button type="button" class="btn sm pri" onclick={saveUpdateRepo}>Save</button>
              <button type="button" class="btn sm quiet" onclick={() => (editingRepo = false)}>Cancel</button>
            {:else}
              <span class="mono ell" data-update-repo title="GitHub Releases source">{updateRepoShown}</span>
              <button
                type="button"
                class="btn sm quiet"
                style="height:20px;padding:0 6px;font-size:10.5px"
                onclick={() => {
                  repoDraft = current?.update_repo ?? "";
                  editingRepo = true;
                }}
              >
                Change
              </button>
            {/if}
            {#if checked}
              <span class="sp"></span>
              <span data-update-checked>{checked}</span>
            {/if}
          </div>

          {#if update?.asset_name && (update.phase === "available" || update.phase === "downloading" || update.phase === "ready")}
            <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;font-size:11px" class="faint mono">
              <span class="ell" data-update-asset>{update.asset_name}</span>
              {#if update.size}<span>· {size(update.size)}</span>{/if}
              {#if update.phase === "ready" && update.sha256_verified}
                <span class="chip ok" style="font-size:10px">SHA-256 verified</span>
              {:else if update.phase === "ready" && update.sha256}
                <span class="chip neu" style="font-size:10px" title={update.sha256}>sha256 {update.sha256.slice(0, 12)}…</span>
              {/if}
            </div>
          {/if}

          {#if update?.phase === "downloading"}
            <div class="bar"><i style="width:{part}%"></i></div>
            <div class="faint mono" style="font-size:11px">{part}% · {size(update.downloaded)} / {size(update.size ?? 0)}</div>
          {:else if update && (update.phase === "failed" || update.phase === "refused" || update.phase === "retrying")}
            <Notice tone="warn" text={update.words} dismissible={false} />
          {:else if updateSaid}
            <Notice tone="warn" text={updateSaid} ondismiss={() => (updateSaid = "")} />
          {:else if update?.words}
            <div class={update.tone === "ok" ? "ok-txt" : update.tone === "acc" ? "acc-txt" : "faint"} style="font-size:11px" data-update-status>
              {update.words}
            </div>
          {/if}

          {#if update?.notes && (update.phase === "available" || update.phase === "ready")}
            <details style="font-size:11px">
              <summary class="faint" style="cursor:pointer">Release notes</summary>
              <pre class="mono faint" style="white-space:pre-wrap;margin:6px 0 0;max-height:140px;overflow-y:auto;font-size:10.5px">{update.notes}</pre>
            </details>
          {/if}
        </div>
      {/if}
    </div>
  </section>

  <!-- Bottom Left: Security & Trusted Keys + Recent Signature Checks -->
  <section class="panel fill" data-panel="security">
    <div class="ph">
      <h2>Security &amp; Trusted Keys</h2>
      <span class="chip neu">{trust.keys.length} keys</span>
      <span class="grow"></span>
      <button class="btn sm" onclick={addKey}><Icon name="plus" />Add key…</button>
    </div>
    <div class="pb fill" style="gap:8px;overflow-y:auto">
      <div class="set-row">
        <div>
          <b>Require signed images &amp; packages</b>
          <div class="faint" style="font-size:11px">Boards and controllers refuse unsigned images when turned on.</div>
        </div>
        <button
          type="button"
          class="sw {current ? (current.security ? 'on' : '') : 'dis'}"
          role="switch"
          aria-checked={current?.security ?? false}
          aria-label="Require signed images"
          disabled={!current}
          onclick={() => current && set({ security: !current.security })}
        ></button>
      </div>

      {#if said?.where === "keys"}
        <Notice tone={said.ok ? "ok" : "err"} text={said.words} ondismiss={() => (said = null)} />
      {/if}

      <div class="tbl" style="border:1px solid var(--hairline);border-radius:4px;overflow:hidden;flex:none">
        <div class="tr h" style={KEY_COLUMNS}><div>Key</div><div>Purpose</div><div></div></div>
        {#each trust.keys as key (key.key_id)}
          <div class="tr" style={KEY_COLUMNS} data-key={key.key_id}>
            <div class="ell"><b>{key.owner}</b> <span class="faint mono">{shortFingerprint(key)}</span></div>
            <div class="muted">{purposeWord(key)}</div>
            <div class="acts">
              <button class="btn sm quiet" onclick={() => details(key)}>{openKey === key.key_id ? "Hide" : "Details"}</button>
            </div>
          </div>
          {#if shown?.key_id === key.key_id}
            <div style="padding:8px 12px;background:var(--inset);border-bottom:1px solid var(--hairline);display:flex;flex-direction:column;gap:6px">
              <div class="mono faint" style="font-size:10.5px;word-break:break-all">{key.fingerprint}</div>
              <div style="display:flex;align-items:center;gap:6px">
                <span class="faint">{key.yours ? "Added by user" : key.source}</span>
                <span class="sp"></span>
                {#if key.yours}
                  {#if removing}
                    <button class="btn sm" onclick={() => (removing = false)}>Cancel</button>
                    <button class="btn sm danger" onclick={() => removeKey(key)}>Confirm remove</button>
                  {:else}
                    <button class="btn sm danger" onclick={() => (removing = true)}>Remove key</button>
                  {/if}
                {/if}
              </div>
            </div>
          {/if}
        {:else}
          <div class="faint" style="padding:10px 12px;font-size:11px">No trusted keys loaded.</div>
        {/each}
      </div>

      {#if trust.checks.length > 0}
        <div class="faint" style="font-size:10.5px;margin-top:2px">Recent signature checks ({trust.checks.length})</div>
        <div class="tbl" style="border:1px solid var(--hairline);border-radius:4px;overflow:hidden;flex:none" data-panel="checks">
          <div class="tr h" style={CHECK_COLUMNS}><div>Time</div><div>Result</div><div>Subject</div><div>Detail</div></div>
          {#each trust.checks.slice(0, 8) as chk, i (`${chk.at_ms}-${i}`)}
            <div class="tr" style={CHECK_COLUMNS}>
              <div class="faint mono">{eventTime(chk.at_ms, app.now)}</div>
              <div><span class="chip {chk.refused ? 'err' : 'ok'}">{chk.result}</span></div>
              <div class="ell">{chk.subject}</div>
              <div class="faint ell">{chk.what}</div>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </section>

  <!-- Bottom Right: Diagnostics, Logs, Shortcuts & About -->
  <section class="panel fill" data-panel="diagnostics">
    <div class="ph">
      <h2>Diagnostics, Logs &amp; Shortcuts</h2>
      <span class="grow"></span>
      {#if info?.app_bytes}<span class="chip neu mono">Binary {size(info.app_bytes)}</span>{/if}
    </div>
    <div class="pb fill" style="gap: 6px;overflow-y:auto">
      <div class="sub-card">
        <div style="display:flex;align-items:center;gap:6px">
          <b>Atlas Logs &amp; Diagnostics</b>
          {#if info}<span class="chip neu mono">{size(info.log_bytes)}</span>{/if}
        </div>
        <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap">
          <button class="btn sm" onclick={() => go("logs")}><Icon name="log" />View Atlas Logs</button>
          <button class="btn sm pri" data-open-diag-modal onclick={() => (diagModalOpen = true)}>
            <Icon name="bundle" />Export Diagnostics (.zip)…
          </button>
          <button class="btn sm quiet" onclick={makeBundle}>Text bundle</button>
          {#if !IS_WEB_MODE}
            <button class="btn sm quiet" onclick={() => open("support.open_log_folder")}><Icon name="folder" />Folder</button>
          {/if}
        </div>
        {#if info?.log_path}
          <div class="mono faint ell" style="font-size:10.5px">{info.log_path}</div>
        {/if}
        {#if diagZip}
          <Notice
            tone="ok"
            text={`Diagnostics archive (${size(diagZip.bytes)}, ${diagZip.files.length} files): ${diagZip.path}`}
            ondismiss={() => (diagZip = null)}
          />
        {/if}
        {#if bundle}
          <div data-bundle>
            <Notice
              tone="ok"
              text={`Bundle written (${size(bundle.bytes)}): ${bundle.path}`}
              ondismiss={() => (bundle = null)}
            />
          </div>
        {/if}
        {#if said?.where === "support"}
          <Notice tone="err" text={said.words} ondismiss={() => (said = null)} />
        {/if}
      </div>

      <div class="sub-card" data-docs-online>
        <div style="display:flex;align-items:center;gap:6px">
          <b>Online Docs</b>
          <span class="faint" style="font-size:11px">walkthroughs play from here; the app ships their stills</span>
        </div>
        <div style="display:flex;align-items:center;gap:6px">
          <input
            class="inp mono"
            style="flex:1;min-width:0;height:24px"
            aria-label="Online docs address"
            placeholder="none: show the stills only"
            value={prefs.docsOnline}
            onchange={(e) => setPref("docsOnline", e.currentTarget.value.trim())}
          />
          {#if prefs.docsOnline !== ONLINE_DOCS_BASE}
            <button class="btn sm quiet" onclick={() => setPref("docsOnline", ONLINE_DOCS_BASE)}>Default</button>
          {/if}
        </div>
      </div>

      <div class="sub-card">
        <b>Keyboard &amp; Viewport Shortcuts</b>
        <div class="shortcut-grid mono">
          <div><span class="faint">Command Palette</span><span>Ctrl+K / ⌘K: Jump to device, tab, or action</span></div>
          <div><span class="faint">Pipelines Graph</span><span>Right-click: Add Node · Wheel: Zoom · Del: Remove</span></div>
          <div><span class="faint">Localization / 3D</span><span>Drag: Orbit · T: Translate · R: Rotate · Dbl-click: Reset</span></div>
          <div><span class="faint">Board Terminal</span><span>Ctrl+C: SIGINT · Ctrl+L: Clear</span></div>
        </div>
      </div>

      <div class="sub-card" style="margin-top:auto">
        <div style="display:flex;justify-content:space-between;align-items:center">
          <b>Prometheus Atlas Hardware Manager</b>
          <span class="faint mono" style="font-size:10.5px">Orion · Lemnos · Gaia</span>
        </div>
        <div class="faint" style="font-size:11px;line-height:1.45">
          All telemetry stays local on this machine — Atlas connects directly to your boards, controllers, and USB-serial MCUs with zero cloud telemetry.
        </div>
      </div>
    </div>
  </section>
    </div>
  </div>
</Page>

<DiagnosticsModal
  open={diagModalOpen}
  defaultBoardId={activeBoard?.id ?? ""}
  onclose={() => (diagModalOpen = false)}
  onexported={(arch) => {
    diagZip = arch;
    void readInfo();
  }}
/>

<style>
  .settings-shell {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 4px 14px;
  }
  .settings-grid {
    max-width: 1280px;
    margin: 0 auto;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
    align-items: stretch;
  }
  @media (max-width: 1080px) {
    .settings-grid {
      grid-template-columns: 1fr;
    }
  }
  .set-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }
  .sub-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 9px 11px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11.5px;
  }
  .shortcut-grid {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 10.5px;
  }
  .shortcut-grid > div {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .board-pick-lbl {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
  }
  .orion-set-grid {
    display: grid;
    grid-template-columns: minmax(0, 1.45fr) minmax(260px, 0.95fr);
    gap: 6px;
    align-items: stretch;
  }
  @media (max-width: 960px) {
    .orion-set-grid {
      grid-template-columns: 1fr;
    }
  }
  .nt4-fields {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
  @media (max-width: 680px) {
    .nt4-fields {
      grid-template-columns: 1fr;
    }
  }
  .nf {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 11px;
  }
  .id-kv {
    margin-top: auto;
    padding-top: 8px;
    border-top: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 10.5px;
  }
  .id-kv > div {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .local-srv-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .gw-urls,
  .gw-ports {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .gw-url-row,
  .gw-port-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding: 4px 8px;
    border-radius: var(--r);
    background: var(--inset);
    border: 1px solid var(--hairline);
    font-size: 11px;
  }
  .gw-url-code {
    flex: 1;
    min-width: 180px;
    color: var(--fg);
    word-break: break-all;
  }
  .ch-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .ch-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    padding: 4px 6px;
    border-radius: 4px;
    background: var(--glass);
    border: 1px solid var(--hairline);
  }
  .ch-row .faint {
    flex: 1;
    min-width: 0;
  }
  .ch-row.ch-disabled {
    opacity: 0.56;
  }
  .official-tracks {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .track-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 9px;
    border-radius: 99px;
    border: 1px solid var(--glass-border);
    background: var(--glass);
    color: var(--fg-muted);
    font-size: 11px;
    font-weight: 500;
    cursor: pointer;
    transition: border-color 110ms ease, background 110ms ease, color 110ms ease;
  }
  .track-pill.on {
    border-color: var(--ok);
    background: var(--ok-bg);
    color: var(--ok-fg);
    font-weight: 600;
  }
  .ch-add-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
</style>
