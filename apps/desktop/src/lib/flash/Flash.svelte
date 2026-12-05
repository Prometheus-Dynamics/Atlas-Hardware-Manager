<script lang="ts">
  // Unified Flash & Update screen: handles both USB Boot-ROM first-flash and running-board OTA
  // slot updates from one screen, with (a) GitHub Release channel + changelog + one-click download
  // & install, (b) local .flash / .img.xz / .bundle file picker, and (c) animated staged progress
  // (Transfer -> Verify -> Reboot -> Reconnect).
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import Notice from "../ui/Notice.svelte";
  import { call } from "../api/client";
  import { app, breadcrumb, inventory, settings, topic } from "../stores/app.svelte";
  import { go } from "../stores/route.svelte";
  import { clock, dayTime, size } from "../ui/format";
  import { nameOf, stateOf } from "../devices/state";
  import type { BoardView } from "../board/types";
  import { recentWord, signatureWords, type FlashView, type FlowStep, type StepKey } from "./types";

  let { id = "" }: { id?: string } = $props();

  type ReleaseAsset = { name: string; size: number; url: string };
  type ReleaseItem = {
    tag: string;
    name: string;
    prerelease: boolean;
    published_at: string | null;
    notes: string;
    html_url: string | null;
    assets: ReleaseAsset[];
  };

  const flash = $derived(topic<FlashView>("flash"));
  const image = $derived(flash?.image ?? null);
  const run = $derived(flash?.run ?? null);
  const flow = $derived(run?.flow ?? null);

  const allDevices = $derived(inventory().devices);
  const roms = $derived(allDevices.filter((d) => d.presence === "online" && d.identity.state === "boot-rom"));
  const runningBoards = $derived(
    allDevices.filter((d) => d.presence === "online" && (d.identity.state === "running" || d.identity.state === "recovery")),
  );
  const targets = $derived([...runningBoards, ...roms]);

  let pickedTargetId = $state("");
  const targetId = $derived(pickedTargetId || id || run?.device || targets[0]?.id || "");
  const targetDevice = $derived(targets.find((d) => d.id === targetId) ?? allDevices.find((d) => d.id === targetId));
  const isOta = $derived(
    targetDevice !== undefined &&
      (targetDevice.identity.state === "running" || targetDevice.identity.state === "recovery"),
  );
  const romBoard = $derived(!isOta ? roms.find((d) => d.id === targetId) ?? (roms.length === 1 ? roms[0] : undefined) : undefined);
  const rom = $derived(flash?.roms.find((r) => (romBoard?.id ?? run?.device ?? "").startsWith(`${r.family}:`)));

  // Keep running board's topic open while updating it so live OTA install progress streams in.
  const otaBoard = $derived(isOta && targetDevice ? topic<BoardView>(`board:${targetDevice.id}`) : undefined);
  const otaInstall = $derived(otaBoard?.install);
  $effect(() => {
    if (!isOta || !targetDevice) return;
    const openId = targetDevice.id;
    const ask = () => void call("board.open", { id: openId }).catch(() => {});
    ask();
    const timer = setInterval(ask, 3000);
    return () => {
      clearInterval(timer);
      void call("board.close", { id: openId }).catch(() => {});
    };
  });

  // Source mode: GitHub Releases vs Local File
  let sourceTab = $state<"releases" | "local">("releases");
  let releases = $state<ReleaseItem[]>([]);
  let releaseRepo = $state("");
  let releasesLoading = $state(false);
  let releasesError = $state("");
  let downloadBusy = $state("");
  let downloadMsg = $state("");

  async function loadReleases() {
    releasesLoading = true;
    releasesError = "";
    try {
      const res = await call<{ repo: string; channel: string; releases: ReleaseItem[] }>("flash.releases", {
        channel: settings()?.channel,
      });
      releaseRepo = res.repo;
      releases = res.releases ?? [];
    } catch (e) {
      releasesError = e instanceof Error ? e.message : String(e);
    } finally {
      releasesLoading = false;
    }
  }

  $effect(() => {
    if (app.ready && releases.length === 0 && !releasesLoading && !releasesError) {
      void loadReleases();
    }
  });

  const currentVersion = $derived(targetDevice?.default_version ?? targetDevice?.identity.versions["os"] ?? "");
  const latestRelease = $derived(releases[0]);
  const updateAvailable = $derived(
    Boolean(latestRelease && (!currentVersion || !latestRelease.tag.includes(currentVersion))),
  );

  // Staged 4-phase progress model: Transfer -> Verify -> Reboot -> Reconnect
  type PhaseState = "pend" | "cur" | "done" | "fail";
  const stages = $derived.by((): { key: string; label: string; state: PhaseState }[] => {
    if (isOta && otaInstall) {
      const s = otaInstall.stage;
      if (s === "done")
        return [
          { key: "transfer", label: "Transfer", state: "done" },
          { key: "verify", label: "Verify", state: "done" },
          { key: "reboot", label: "Reboot", state: "done" },
          { key: "reconnect", label: "Reconnect", state: "done" },
        ];
      if (s === "failed" || s === "cancelled")
        return [
          { key: "transfer", label: "Transfer", state: "fail" },
          { key: "verify", label: "Verify", state: "pend" },
          { key: "reboot", label: "Reboot", state: "pend" },
          { key: "reconnect", label: "Reconnect", state: "pend" },
        ];
      if (s === "installing" || s === "unknown")
        return [
          { key: "transfer", label: "Transfer", state: "done" },
          { key: "verify", label: "Verify", state: "cur" },
          { key: "reboot", label: "Reboot", state: "pend" },
          { key: "reconnect", label: "Reconnect", state: "pend" },
        ];
      return [
        { key: "transfer", label: "Transfer", state: "cur" },
        { key: "verify", label: "Verify", state: "pend" },
        { key: "reboot", label: "Reboot", state: "pend" },
        { key: "reconnect", label: "Reconnect", state: "pend" },
      ];
    }
    if (flow) {
      const stepOf = (k: StepKey) => flow.steps.find((s) => s.key === k)?.state ?? "pending";
      const map = (s: FlowStep["state"]): PhaseState =>
        s === "done" ? "done" : s === "running" ? "cur" : s === "retrying" || s === "refused" || s === "stopped" ? "fail" : "pend";
      const write = stepOf("write");
      const boot = stepOf("boot");
      return [
        { key: "transfer", label: "Transfer", state: map(stepOf("loader") === "done" && stepOf("flasher") === "done" ? write : stepOf("loader")) },
        { key: "verify", label: "Verify", state: write === "done" ? "done" : write === "running" ? "cur" : "pend" },
        { key: "reboot", label: "Reboot", state: boot === "done" ? "done" : write === "done" ? "cur" : "pend" },
        { key: "reconnect", label: "Reconnect", state: map(boot) },
      ];
    }
    return [
      { key: "transfer", label: "Transfer", state: "pend" },
      { key: "verify", label: "Verify", state: "pend" },
      { key: "reboot", label: "Reboot", state: "pend" },
      { key: "reconnect", label: "Reconnect", state: "pend" },
    ];
  });

  // Boot-ROM actions
  const active = $derived(run !== null && ["queued", "running"].includes(run.status));
  const booted = $derived(run?.status === "booted");
  const readyToFlash = $derived(!isOta && image?.state === "ready" && romBoard !== undefined && rom !== undefined && !active);
  const waiting = $derived(active ? flow?.steps.find((s) => s.state === "retrying" || s.state === "stopped" || s.state === "refused") : undefined);
  const ended = $derived(run !== null && ["refused", "failed", "unknown", "interrupted"].includes(run.status));

  let busy = $state(false);
  async function ask(name: string, args?: unknown) {
    if (busy) return;
    busy = true;
    breadcrumb(name);
    try {
      await call(name, args);
    } catch (e) {
      downloadMsg = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  async function startBootRomFlash() {
    if (!romBoard) return;
    if (run) await call("flash.dismiss").catch(() => {});
    await ask("flash.start", { id: romBoard.id });
  }

  async function pickLocalAndInstall() {
    if (isOta && targetDevice) {
      await ask("board.slots.install", { id: targetDevice.id });
    } else {
      await ask("flash.pick_image");
    }
  }

  async function downloadAndInstall(asset: ReleaseAsset) {
    if (downloadBusy) return;
    downloadBusy = asset.name;
    downloadMsg = "";
    breadcrumb(`download release ${asset.name}`);
    try {
      const res = await call<{ ok: boolean; path?: string; simulated?: boolean; detail?: string }>("flash.download_release", {
        url: asset.url,
        name: asset.name,
        board_id: isOta ? targetDevice?.id : undefined,
      });
      if (res.simulated) {
        downloadMsg = res.detail ?? `Downloaded ${asset.name}.`;
        if (isOta && targetDevice) {
          await call("board.slots.install", { id: targetDevice.id }).catch(() => {});
        }
      } else if (res.path && isOta && targetDevice) {
        downloadMsg = `Starting OTA install of ${asset.name} on ${nameOf(targetDevice)}…`;
        await call("board.slots.install", { id: targetDevice.id, path: res.path });
      } else if (res.path) {
        downloadMsg = `Loaded ${asset.name}. Ready to flash.`;
        sourceTab = "local";
      }
    } catch (e) {
      downloadMsg = e instanceof Error ? e.message : String(e);
    } finally {
      downloadBusy = "";
    }
  }
</script>

{#if !app.ready}
  <Page title="Flash & Update" crumb="Atlas /" grid="grid-template-columns:minmax(0,1.25fr) minmax(0,0.95fr); grid-template-rows:minmax(0,1fr);">
    <section class="panel"><div class="ph"><h2>Release &amp; image source</h2></div><div class="pb"><Skel rows={5} row="" style="height:26px" /></div></section>
    <section class="panel"><div class="ph"><h2>Progress &amp; log</h2></div><div class="pb"><Skel rows={5} row="" style="height:22px" /></div></section>
  </Page>
{:else}
  <Page
    title="Flash & Update"
    crumb={targetDevice ? `Devices / ${nameOf(targetDevice)} /` : "Atlas /"}
    grid="grid-template-rows:auto minmax(0,1fr); grid-template-columns:minmax(0,1.22fr) minmax(0,0.98fr);"
  >
    {#snippet chips()}
      {#if targetDevice}
        {@const st = stateOf(targetDevice)}
        <span class="chip {st.tone}"><span class="dot {st.dot}"></span>{nameOf(targetDevice)} · {isOta ? "OTA slot update" : "USB Boot ROM"}</span>
      {:else}
        <span class="chip neu">Select a board or plug one in</span>
      {/if}
      {#if updateAvailable && latestRelease}
        <span class="chip acc" data-update-badge><span class="dot acc pulse"></span>Update available: {latestRelease.tag}</span>
      {/if}
    {/snippet}

    {#snippet actions()}
      {#if targetDevice && isOta}
        <button class="btn quiet" onclick={() => go("board", targetDevice.id)}>Back to board</button>
      {/if}
      {#if !isOta && active}
        <button class="btn danger" onclick={() => ask("flash.cancel")}>Cancel flash</button>
      {:else if !isOta && readyToFlash}
        <button class="btn pri" data-flash-start disabled={busy} onclick={startBootRomFlash}><Icon name="bolt" />Flash board</button>
      {/if}
    {/snippet}

    <!-- Animated Staged Progress Bar -->
    <section class="panel" style="grid-column:1/-1" data-panel="stages">
      <div class="ph">
        <h2>Target &amp; Update Pipeline</h2>
        <select
          class="sel"
          aria-label="Target device"
          value={targetId}
          onchange={(e) => (pickedTargetId = e.currentTarget.value)}
        >
          {#if targets.length === 0}
            <option value="">No board connected</option>
          {:else}
            {#each targets as d (d.id)}
              <option value={d.id}>
                {nameOf(d)} ({d.identity.state === "boot-rom" ? "USB Bootloader" : `Running ${d.default_version ?? d.identity.versions["os"] ?? ""}`.trim()})
              </option>
            {/each}
          {/if}
        </select>
        <span class="grow"></span>
        {#if otaInstall && !otaInstall.final}
          <span class="chip acc"><span class="dot spin"></span>{otaInstall.stage} · {Math.round(otaInstall.percent ?? 0)}%</span>
        {:else if booted}
          <span class="chip ok"><span class="dot ok"></span>Booted &amp; verified</span>
        {:else if active}
          <span class="chip acc"><span class="dot spin"></span>Flashing…</span>
        {/if}
      </div>
      <div class="docker-stages" data-stage-track>
        {#each stages as st, i (st.key)}
          {@const runStep = flow?.steps.find((s) => s.state === "running")}
          {@const runPct = runStep && runStep.state === "running" && runStep.progress && runStep.progress.total > 0 ? Math.round((runStep.progress.done / runStep.progress.total) * 100) : undefined}
          {@const pct = st.state === "done" ? 100 : st.state === "cur" ? Math.max(12, Math.round(otaInstall?.percent ?? runPct ?? 55)) : 0}
          <div class="dstage {st.state}" data-stage={st.key} data-stage-state={st.state}>
            <div class="dstage-head">
              {#if st.state === "done"}
                <span class="dico ok"><Icon name="check" /></span>
              {:else if st.state === "cur"}
                <span class="dot spin"></span>
              {:else if st.state === "fail"}
                <span class="dot err"></span>
              {:else}
                <span class="dico"><Icon name={st.key === "transfer" ? "download" : st.key === "verify" ? "lock" : st.key === "reboot" ? "power" : "link"} /></span>
              {/if}
              <b>{st.label}</b>
              <span class="sp"></span>
              <span class="mono faint" style="font-size:10px">
                {st.state === "done" ? "Done" : st.state === "cur" ? `${pct}%` : st.state === "fail" ? "Failed" : `Step ${i + 1}`}
              </span>
            </div>
            <div class="dstage-bar">
              <div class="dstage-fill {st.state}" style="width:{pct}%"></div>
            </div>
          </div>
        {/each}
      </div>
      {#if !isOta && romBoard}
        <div class="note warn" style="margin:0 12px 10px" data-bootloader-notice>
          <b>Generic USB Bootloader ({romBoard.identity.attributes["soc"] ?? "Boot ROM"}):</b>
          multiple boards share this silicon USB ID. Confirm the target hardware and select the exact product image before flashing.
        </div>
      {/if}
    </section>

    <!-- Left Column: Source Picker (GitHub Releases vs Local File) -->
    <section class="panel fill" data-panel="source">
      <div class="ph">
        <h2>Image source</h2>
        <div class="seg">
          <button type="button" class:on={sourceTab === "releases"} data-tab="releases" onclick={() => (sourceTab = "releases")}>GitHub Releases</button>
          <button type="button" class:on={sourceTab === "local"} data-tab="local" onclick={() => (sourceTab = "local")}>Local file</button>
        </div>
        <span class="grow"></span>
        {#if sourceTab === "releases"}
          <button class="btn sm quiet" disabled={releasesLoading} onclick={loadReleases}>
            <Icon name="retry" />{releasesLoading ? "Checking…" : "Refresh"}
          </button>
        {/if}
      </div>

      {#if sourceTab === "releases"}
        <div class="rows" style="padding:10px 12px;display:flex;flex-direction:column;gap:8px" data-releases-pane>
          {#if downloadMsg}
            <div data-download-msg>
              <Notice tone="info" text={downloadMsg} ondismiss={() => (downloadMsg = "")} />
            </div>
          {/if}
          {#if releasesError}
            <Notice tone="warn" text={releasesError} ondismiss={() => (releasesError = "")} />
          {/if}
          {#if releasesLoading && releases.length === 0}
            <Skel rows={4} row="" style="height:28px" />
          {:else if releases.length === 0}
            <div class="empty-box" style="margin:0">
              <div>No GitHub releases found for <span class="mono">{releaseRepo || "this channel"}</span>.</div>
              <button class="btn sm" onclick={() => (sourceTab = "local")}>Use a local .flash file instead</button>
            </div>
          {:else}
            {#each releases as rel (rel.tag)}
              <div class="rel-card" data-release={rel.tag}>
                <div class="rel-head">
                  <b>{rel.name || rel.tag}</b>
                  <span class="chip {rel.prerelease ? 'info' : 'ok'}">{rel.tag}</span>
                  {#if rel === latestRelease && updateAvailable}
                    <span class="chip acc">Update available</span>
                  {/if}
                  <span class="sp"></span>
                  {#if rel.published_at}
                    <span class="faint mono">{rel.published_at.slice(0, 10)}</span>
                  {/if}
                </div>
                {#if rel.notes}
                  <div class="rel-notes muted">{rel.notes}</div>
                {/if}
                <div class="rel-assets">
                  {#each rel.assets as asset (asset.name)}
                    <div class="asset-row">
                      <Icon name="file" />
                      <span class="mono ell">{asset.name}</span>
                      <span class="faint mono">{size(asset.size)}</span>
                      <span class="sp"></span>
                      <button
                        class="btn sm pri"
                        data-download-asset={asset.name}
                        disabled={Boolean(downloadBusy) || (!targetDevice && isOta)}
                        onclick={() => downloadAndInstall(asset)}
                      >
                        <Icon name="download" />
                        {downloadBusy === asset.name ? "Downloading…" : isOta ? "Download & Install" : "Download & Load"}
                      </button>
                    </div>
                  {:else}
                    <div class="faint" style="font-size:11px">No `.flash`, `.img.xz`, or `.bundle` assets attached.</div>
                  {/each}
                </div>
              </div>
            {/each}
          {/if}
        </div>
      {:else}
        <div class="pb fill" style="gap: 6px" data-local-pane>
          <div class="local-box">
            <Icon name="bolt" sm={false} />
            <div style="font-weight:600;color:var(--fg)">
              {isOta ? "Install local OS image via OTA" : "Choose a local first-flash image"}
            </div>
            <div class="muted" style="max-width:380px">
              Supports signed `.flash`, `.img.xz`, and `.bundle` images. Atlas verifies the board target and signature before writing.
            </div>
            <button class="btn pri" data-pick-local disabled={busy} onclick={pickLocalAndInstall}>
              <Icon name="folder" />{isOta ? "Choose image & install…" : "Choose image…"}
            </button>
          </div>

          {#if image}
            <div class="note {image.state === 'refused' ? 'err' : image.state === 'ready' ? 'ok' : 'info'}" data-picked-image>
              {#if image.state === "ready"}
                <b>{image.file}</b> · {size(image.bytes)} · {image.board} · {signatureWords(image, settings()?.security ?? false)}
                {#if !isOta && readyToFlash}
                  <div style="margin-top:6px">
                    <button class="btn sm pri" onclick={startBootRomFlash}><Icon name="bolt" />Start flash now</button>
                  </div>
                {/if}
              {:else if image.state === "refused"}
                Refused: {image.words}
              {:else}
                Reading {image.file}…
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </section>

    <!-- Right Column: Live Progress, Failure Controls, and Activity Log -->
    <section class="panel fill" data-panel="progress">
      <div class="ph">
        <h2>Status &amp; transfer log</h2>
        <span class="grow"></span>
        {#if waiting}
          <button class="btn sm pri" onclick={() => ask("flash.retry")}><Icon name="retry" />Retry now</button>
          {#if waiting.state === "retrying"}
            <button class="btn sm" onclick={() => ask("flash.stop")}><Icon name="stop" />Stop retrying</button>
          {/if}
        {/if}
        {#if ended || booted}
          <button class="btn sm quiet" onclick={() => ask("flash.dismiss")}>Clear</button>
        {/if}
      </div>

      <div class="pb fill" style="gap:8px">
        {#if isOta && otaInstall}
          <div class="note {otaInstall.stage === 'failed' ? 'err' : otaInstall.stage === 'done' ? 'ok' : 'acc'}" data-ota-progress>
            <div style="display:flex;align-items:center;gap:8px;margin-bottom:4px">
              <b>{otaInstall.title}</b>
              <span class="chip neu">{otaInstall.stage}</span>
              <span class="sp"></span>
              {#if !otaInstall.final}
                <button class="btn sm quiet" onclick={() => targetDevice && call("board.slots.install.cancel", { id: targetDevice.id })}>Cancel</button>
              {/if}
            </div>
            {#if otaInstall.percent !== null && !otaInstall.final}
              <div class="bar"><i style="width:{otaInstall.percent}%"></i></div>
            {/if}
            <div class="faint" style="margin-top:4px">{otaInstall.busy ?? otaInstall.detail}</div>
          </div>
        {/if}

        {#if run}
          <div class="rows lines" style="flex:1;min-height:0;background:var(--inset);padding:8px 10px;border-radius:4px;border:1px solid var(--hairline)">
            {#each run.log as line, i (i)}
              <div class="ln">
                <span class="t">{clock(line.at_ms)}</span>
                <span class="lv-{line.level}">{line.level}</span>
                <span>{line.text}</span>
              </div>
            {:else}
              <div class="faint">Waiting for flash progress…</div>
            {/each}
          </div>
        {:else}
          <div class="empty-box" style="margin:0">
            <div style="font-weight:600;color:var(--fg)">Ready</div>
            <div class="muted" style="max-width:340px">
              Pick a GitHub release or a local `.flash` file on the left. Transfer, signature verification, reboot, and reconnection progress stream live here.
            </div>
          </div>
        {/if}

        {#if (flash?.recent.length ?? 0) > 0}
          <div style="border-top:1px solid var(--hairline);padding-top:6px">
            <div class="up faint" style="margin-bottom:4px">Recent flashes</div>
            {#each (flash?.recent ?? []).slice(0, 3) as rec, i (i)}
              <div style="display:flex;gap:8px;font-size:11px;padding:2px 0">
                <b class="ell">{rec.name}</b>
                <span class="sp"></span>
                <span class="muted">{recentWord(rec).word} · {dayTime(rec.at_ms, app.now)}</span>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    </section>
  </Page>
{/if}

<style>
  .docker-stages {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
    padding: 8px 12px 10px;
  }
  @media (max-width: 720px) {
    .docker-stages {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .dstage {
    border: 1px solid var(--glass-border);
    border-radius: var(--r);
    background: var(--inset);
    padding: 7px 9px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    transition: border-color 180ms ease, background 180ms ease;
  }
  .dstage.cur {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .dstage.done {
    border-color: var(--ok);
  }
  .dstage.fail {
    border-color: var(--err);
    background: var(--err-bg);
  }
  .dstage-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
  }
  .dico {
    display: inline-flex;
    color: var(--fg-muted);
  }
  .dico.ok {
    color: var(--ok-fg);
  }
  .dstage-bar {
    height: 4px;
    border-radius: 99px;
    background: var(--hairline);
    overflow: hidden;
  }
  .dstage-fill {
    height: 100%;
    border-radius: 99px;
    background: var(--fg-faint);
    transition: width 320ms ease;
  }
  .dstage-fill.cur {
    background: var(--accent);
    animation: pulse-live 1.4s ease-in-out infinite;
  }
  .dstage-fill.done {
    background: var(--ok);
  }
  .dstage-fill.fail {
    background: var(--err);
  }
  .rel-card {
    border: 1px solid var(--glass-border);
    border-radius: var(--r);
    background: var(--inset);
    padding: 9px 11px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .rel-head {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .rel-notes {
    font-size: 11px;
    line-height: 1.45;
    white-space: pre-wrap;
    max-height: 76px;
    overflow-y: auto;
  }
  .rel-assets {
    display: flex;
    flex-direction: column;
    gap: 4px;
    border-top: 1px solid var(--hairline);
    padding-top: 6px;
  }
  .asset-row {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 11px;
  }
  .local-box {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 8px;
    padding: 20px 14px;
    border: 1px dashed var(--glass-border-strong);
    border-radius: var(--r);
    background: var(--inset);
  }
</style>
