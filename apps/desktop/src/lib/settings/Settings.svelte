<script lang="ts">
  // Compact, information-dense Settings screen with shared synced PrefsControls:
  // - Appearance, Units (mm/m/in), 3D Quality, FPS Cap, Telemetry Rate, Default Team # & Auto-Save
  // - Security & Trusted Keys + Recent Signature Checks
  // - Release Channels, Keep-Last Slots & Atlas Updates
  // - Diagnostics (.zip + text), Atlas App Logs shortcut, Keyboard Shortcuts & About
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import Notice from "../ui/Notice.svelte";
  import PrefsControls from "../ui/PrefsControls.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import type { Settings } from "../api/types";
  import { app, breadcrumb, logUiError, settings, topic } from "../stores/app.svelte";
  import { prefs, setPref } from "../stores/prefs.svelte";
  import { go } from "../stores/route.svelte";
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
    !update?.source
      ? ""
      : update.checked_ms === null
        ? "not checked yet"
        : app.now - update.checked_ms < 60_000
          ? "checked just now"
          : `checked ${when(update.checked_ms, app.now)}`,
  );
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
  let exportingZip = $state(false);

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

  async function exportDiagZip() {
    if (exportingZip) return;
    exportingZip = true;
    said = null;
    try {
      diagZip = await call<{ path: string; bytes: number; files: { name: string }[] }>("support.export_diagnostics", {});
      void readInfo();
    } catch (error) {
      said = { where: "support", words: words(error) };
    } finally {
      exportingZip = false;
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
</script>

<Page
  title="Settings"
  crumb="Atlas /"
  grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);"
>
  <div class="settings-shell">
    <div class="settings-grid">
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
          <div class="faint" style="font-size:11px">Controls DPR, shadows, and render cap in 3D Field, IMU &amp; Calibration.</div>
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
        <div style="display:flex;align-items:center;gap:10px">
          <input
            type="number"
            class="inp mono"
            style="width:82px;height:24px"
            aria-label="Default FRC Team Number"
            value={prefs.defaultTeam}
            onchange={(e) => setPref("defaultTeam", Math.max(1, Math.min(25599, Number(e.currentTarget.value) || 6390)))}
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
          <b>Show Camera FOV Frustums in 3D Field</b>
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
    <div class="pb" style="gap:10px">
      {#if !current}
        <Skel rows={3} row="" style="height:22px" />
      {:else}
        <div class="set-row">
          <div>
            <b>Release channel</b>
            <div class="faint" style="font-size:11px">Controls OS image releases and Atlas self-updates.</div>
          </div>
          <div class="seg" role="radiogroup" aria-label="Release channel">
            {#each CHANNELS as ch (ch)}
              <button type="button" class:on={current.channel === ch} data-channel={ch} onclick={() => set({ channel: ch })}>{ch}</button>
            {/each}
          </div>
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

        <div class="sub-card">
          <div style="display:flex;align-items:center;gap:8px">
            <b>Atlas Version</b>
            <span class="chip neu mono">{app.version}</span>
            <span class="chip neu">{app.mode}</span>
            <span class="sp"></span>
            {#if update?.phase === "available"}
              <button class="btn sm pri" onclick={() => ask("update.download")}>Download {update.version}</button>
            {:else if update?.phase === "ready"}
              <button class="btn sm pri" onclick={() => ask("update.apply")}>Apply update</button>
            {:else if update?.source}
              <button class="btn sm" onclick={() => ask("update.check")}>Check now</button>
            {/if}
          </div>
          {#if update?.phase === "downloading"}
            <div class="bar"><i style="width:{part}%"></i></div>
            <div class="faint mono">{part}% · {size(update.downloaded)} / {size(update.size ?? 0)}</div>
          {:else if update && (update.phase === "failed" || update.phase === "refused" || update.phase === "retrying")}
            <Notice tone="warn" text={update.words} dismissible={false} />
          {:else if updateSaid}
            <Notice tone="warn" text={updateSaid} ondismiss={() => (updateSaid = "")} />
          {:else if update?.words}
            <div class="faint" style="font-size:11px">{update.words}</div>
          {:else if !update?.source}
            <div class="faint" style="font-size:11px">Self-update feed is not configured for this local development build.</div>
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
    <div class="pb fill" style="gap:10px;overflow-y:auto">
      <div class="sub-card">
        <div style="display:flex;align-items:center;gap:6px">
          <b>Atlas Logs &amp; Diagnostics</b>
          {#if info}<span class="chip neu mono">{size(info.log_bytes)}</span>{/if}
        </div>
        <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap">
          <button class="btn sm" onclick={() => go("logs")}><Icon name="log" />View Atlas Logs</button>
          <button class="btn sm pri" disabled={exportingZip} onclick={exportDiagZip}>
            <Icon name="bundle" />{exportingZip ? "Exporting…" : "Export Diagnostics (.zip)"}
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

      <div class="sub-card">
        <b>Keyboard &amp; Viewport Shortcuts</b>
        <div class="shortcut-grid mono">
          <div><span class="faint">Pipelines Graph</span><span>Right-click: Add Node · Wheel: Zoom · Del: Remove</span></div>
          <div><span class="faint">Pipelines Pan</span><span>Drag background or Middle-drag</span></div>
          <div><span class="faint">3D IMU / Field</span><span>Drag: Orbit · Double-click: Reset</span></div>
          <div><span class="faint">Robot Mount Gizmo</span><span>T: Translate · R: Rotate</span></div>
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
    gap: 12px;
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
    gap: 12px;
    flex-wrap: wrap;
  }
  .sub-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 9px 11px;
    border-radius: 6px;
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
</style>
