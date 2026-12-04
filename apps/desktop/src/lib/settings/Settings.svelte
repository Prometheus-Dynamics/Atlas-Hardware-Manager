<script lang="ts">
  // Clean Settings screen (Robot section removed): Release Channels & Updates, Security &
  // Trusted Keys, Appearance & Diagnostics, and About Atlas. Every setting saves immediately.
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import { call } from "../api/client";
  import type { Settings } from "../api/types";
  import { app, breadcrumb, logUiError, settings, topic } from "../stores/app.svelte";
  import { eventTime, size, when } from "../ui/format";
  import { purposeWord, shortFingerprint, type Bundle, type SupportInfo, type Trust, type TrustedKey, type Update } from "./types";

  const KEY_COLUMNS = "grid-template-columns:minmax(0,1fr) 150px 112px";
  const CHECK_COLUMNS = "grid-template-columns:70px 96px minmax(0,1fr) minmax(0,1fr)";
  const KEEP = [1, 2, 3, 4, 5, 6, 7, 8, 9];
  const CHANNELS = ["dev", "beta", "stable"];
  const THEMES = ["system", "dark", "light"];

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

  // ----- keys -----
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

  // ----- diagnostics -----
  let info = $state<SupportInfo | null>(null);
  let bundle = $state<Bundle | null>(null);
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
</script>

<Page
  title="Settings"
  crumb="Atlas /"
  grid="grid-template-columns:minmax(0,1.2fr) minmax(0,1fr); grid-template-rows:minmax(0,1.1fr) minmax(0,1fr);"
>
  <!-- Left Top: Security & Trusted Keys -->
  <section class="panel fill" data-panel="security">
    <div class="ph">
      <h2>Security &amp; Trusted Keys</h2>
      <span class="grow"></span>
      <button class="btn sm" onclick={addKey}><Icon name="plus" />Add key…</button>
    </div>
    <div class="pb fill" style="gap:8px">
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
        <div class="note {said.ok ? 'ok' : 'err'}">{said.words}</div>
      {/if}

      <div class="rows tbl" style="border:1px solid var(--hairline);border-radius:4px">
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
    </div>
  </section>

  <!-- Right Top: Release Channels & Updates -->
  <section class="panel fill" data-panel="updates">
    <div class="ph">
      <h2>Release Channels &amp; Slots</h2>
      <span class="grow"></span>
      {#if checked}<span class="faint">{checked}</span>{/if}
    </div>
    <div class="pb fill" style="gap:10px">
      {#if !current}
        <Skel rows={4} row="" style="height:22px" />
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
            <div class="faint" style="font-size:11px">Number of historical OS slots kept per board.</div>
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

        <div style="border-top:1px solid var(--hairline);padding-top:8px;display:flex;flex-direction:column;gap:6px">
          <div style="display:flex;align-items:center;gap:8px">
            <b>Atlas updates</b>
            <span class="chip neu mono">{app.version}</span>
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
            <div class="note warn">{update.words}</div>
          {:else if updateSaid}
            <div class="note warn">{updateSaid}</div>
          {:else if update?.words}
            <div class="faint" style="font-size:11px">{update.words}</div>
          {:else if !update?.source}
            <div class="faint" style="font-size:11px">Self-update feed not configured for this development build.</div>
          {/if}
        </div>
      {/if}
    </div>
  </section>

  <!-- Left Bottom: Recent Signature Checks -->
  <section class="panel fill" data-panel="checks">
    <div class="ph"><h2>Signature Verification Log</h2><span class="grow"></span><span class="kicker">newest first</span></div>
    <div class="pb flush tbl fill">
      <div class="tr h" style={CHECK_COLUMNS}><div>Time</div><div>Result</div><div>Subject</div><div>Signer</div></div>
      <div class="rows">
        {#each trust.checks as check, i (i)}
          <div class="tr" style={CHECK_COLUMNS}>
            <div class="faint mono">{eventTime(check.at_ms, app.now)}</div>
            <div><span class="chip {check.refused ? 'err' : 'ok'}">{check.refused ? "refused" : "verified"}</span></div>
            <div class="ell">{check.what}</div>
            <div class="faint ell">{check.result || check.subject || "—"}</div>
          </div>
        {:else}
          <div class="faint" style="padding:10px 12px;font-size:11px">No signature checks recorded in this session.</div>
        {/each}
      </div>
    </div>
  </section>

  <!-- Right Bottom: Appearance, Discovery, Clock Sync & Diagnostics -->
  <section class="panel fill" data-panel="support">
    <div class="ph"><h2>Workspace, Discovery &amp; Diagnostics</h2><span class="grow"></span><span class="chip neu">{app.mode}</span></div>
    <div class="pb fill" style="gap:9px;overflow-y:auto">
      {#if current}
        <div class="set-row">
          <div>
            <b>Appearance theme</b>
            <div class="faint" style="font-size:11px">Warm crimson-slate dark or crisp light theme.</div>
          </div>
          <div class="seg" role="radiogroup" aria-label="Theme">
            {#each THEMES as t (t)}
              <button type="button" class:on={current.theme === t} data-theme-choice={t} onclick={() => set({ theme: t as Settings["theme"] })}>{t}</button>
            {/each}
          </div>
        </div>
      {/if}

      <div class="env-grid mono">
        <div><span class="faint">USB-NCM Discovery</span><span>172.31.0.0/16 · serial-hash-v1</span></div>
        <div><span class="faint">Controller USB</span><span>172.27.0.1 / 172.26.0.1</span></div>
        <div><span class="faint">mDNS Service</span><span>_orion._tcp.local. (port 9200)</span></div>
        <div><span class="faint">Telemetry Rate</span><span>20 Hz fast Orion · 60 FPS WebGL/Canvas</span></div>
        <div><span class="faint">Controller Catalog</span><span>Auto-resolved (.ipk)</span></div>
        <div><span class="faint">Host Clock Sync</span><span>Automatic via orion.time</span></div>
      </div>

      <div style="border-top:1px solid var(--hairline);padding-top:8px;display:flex;flex-direction:column;gap:6px">
        <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap">
          <button type="button" class="btn" onclick={makeBundle}><Icon name="bundle" />Export support bundle</button>
          <button type="button" class="btn quiet" onclick={() => open("support.open_log")}>Open log</button>
          <button type="button" class="btn quiet" onclick={() => open("support.open_folder")}>Logs folder</button>
        </div>
        {#if bundle}
          <div class="note ok" data-bundle>Bundle written to <span class="mono">{bundle.path}</span> ({size(bundle.bytes)})</div>
        {/if}
        {#if said?.where === "support"}
          <div class="note err">{said.words}</div>
        {/if}
        {#if info}
          <div class="faint mono" style="font-size:10.5px;margin-top:auto">
            Atlas {app.version} · Log {size(info.log_bytes)}
          </div>
        {/if}
      </div>
    </div>
  </section>
</Page>

<style>
  .set-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .env-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 5px 12px;
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 10.5px;
  }
  .env-grid > div {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
</style>
