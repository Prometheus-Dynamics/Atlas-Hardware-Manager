<script lang="ts">
  // Bootloader flashes, running-board installs and serial firmware have different progress sources.
  import BootStatus from "./BootStatus.svelte";
  import { activity, steps } from "./boot";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import Notice from "../ui/Notice.svelte";
  import { onMount } from "svelte";
  import { call, onFileDrag } from "../api/client";
  import { keepBoardOpen } from "../api/live";
  import { app, breadcrumb, inventory, settings, topic } from "../stores/app.svelte";
  import { go, goInPlace } from "../stores/route.svelte";
  import { clock, dayTime, size } from "../ui/format";
  import { nameOf, stateOf } from "../devices/state";
  import type { BoardView } from "../board/types";
  import { recentWord, signatureWords, type EspFirmware, type EspView, type FlashView } from "./types";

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

  const allDevices = $derived(inventory().devices);
  const roms = $derived(allDevices.filter((d) => d.presence === "online" && d.identity.state === "boot-rom"));
  const runningBoards = $derived(
    allDevices.filter((d) => d.presence === "online" && (d.identity.state === "running" || d.identity.state === "recovery")),
  );
  // Espressif chips on this computer's USB serial ports (`esp` topic): a row each, named by the HeliOS device
  // served on it, else by its port. A row's id is its chip's key; a device page's Update opens its row.
  const esp = $derived(topic<EspView>("esp"));
  const espPorts = $derived(esp?.ports ?? []);
  // A device served on one of those ports is flashed through its port's row, so it is listed once, there.
  const servedOnPorts = $derived(new Set(espPorts.flatMap((p) => (p.hosted ? [p.hosted] : []))));
  const targets = $derived([...runningBoards, ...roms].filter((d) => !servedOnPorts.has(d.id)));
  const rowOf = (wanted: string) => espPorts.find((p) => p.hosted === wanted)?.device ?? wanted;

  // The tool follows the job across USB re-enumeration. With no job, always let
  // the person pick a target. A hotplug must never move a staged image to a sibling.
  const targetId = $derived(id ? rowOf(id) : run?.device ?? "");
  const missingTarget = $derived(!!targetId && !targets.some((d) => d.id === targetId) && !espPorts.some((p) => p.device === targetId));
  // Another board's flash is not this one's.
  const ownRun = $derived(run?.device === targetId ? run : null);
  const lines = $derived(ownRun ? activity(ownRun) : []);
  const flow = $derived(ownRun?.flow ?? null);
  const espTarget = $derived(espPorts.find((p) => p.device === targetId));
  const espHosted = $derived(espTarget?.hosted ? allDevices.find((d) => d.id === espTarget.hosted) : undefined);
  const espName = $derived(
    espTarget ? (espHosted ? nameOf(espHosted) : `${espTarget.product ?? "USB serial"} · ${espTarget.path}`) : "",
  );
  const espOp = $derived(espTarget ? esp?.devices[espTarget.device]?.last_op : undefined);
  const espLabel = (p: { path: string; serial?: string; product?: string; hosted?: string }) => {
    const served = p.hosted ? allDevices.find((d) => d.id === p.hosted) : undefined;
    return served ? `${nameOf(served)} (${p.path})` : `${p.product ?? "USB serial"} (${p.path}${p.serial ? ` · ${p.serial}` : ""})`;
  };
  const espBusy = $derived(espOp !== undefined && ["queued", "running", "retrying"].includes(espOp.status));
  const targetDevice = $derived(
    espTarget ? espHosted : targets.find((d) => d.id === targetId) ?? allDevices.find((d) => d.id === targetId),
  );
  const isOta = $derived(
    !missingTarget && !espTarget && !ownRun &&
      targetDevice !== undefined &&
      (targetDevice.identity.state === "running" || targetDevice.identity.state === "recovery"),
  );
  const romBoard = $derived(!isOta && !espTarget ? roms.find((d) => d.id === targetId) : undefined);
  const rom = $derived(flash?.roms.find((r) => (romBoard?.id ?? ownRun?.device ?? "").startsWith(`${r.family}:`)));

  // Keep running board's topic open while updating it so live OTA install progress streams in.
  const otaBoard = $derived(isOta && targetDevice ? topic<BoardView>(`board:${targetDevice.id}`) : undefined);
  const otaInstall = $derived(otaBoard?.install);
  const otaRunningSlot = $derived(
    otaBoard?.slots?.state === "ok" ? otaBoard.slots.list.slots.find((s) => s.running) : undefined,
  );
  let otaAutoBootKey = $state("");
  let otaBootPhase = $state<"idle" | "rebooting" | "reconnecting" | "verifying" | "confirmed">("idle");
  let otaBootSlot = $state("");

  $effect(() => {
    if (!isOta || !targetDevice) return;
    const openId = targetDevice.id;
    return keepBoardOpen(openId);
  });

  // Auto-boot into newly installed OTA slot as soon as `otaInstall` finishes, tracking reboot -> reconnect -> verify.
  $effect(() => {
    const dev = targetDevice;
    const inst = otaInstall;
    if (!dev) return;
    if (inst?.stage === "done") {
      const slotId = (inst.slot || inst.detail || "").trim();
      const key = `${dev.id}:${slotId}:${inst.file}`;
      if (slotId && otaAutoBootKey !== key) {
        otaAutoBootKey = key;
        otaBootSlot = slotId;
        otaBootPhase = "rebooting";
        void call("board.slots.trial", { id: dev.id, slot: slotId }).catch(() => {});
      }
    } else if (otaBootPhase === "rebooting" && dev.presence === "offline") {
      otaBootPhase = "reconnecting";
    } else if ((otaBootPhase === "rebooting" || otaBootPhase === "reconnecting") && dev.presence === "online") {
      if (otaRunningSlot?.id === otaBootSlot) {
        otaBootPhase = otaRunningSlot.trial ? "verifying" : "confirmed";
      } else if (otaBootPhase === "reconnecting" && otaBoard?.connection?.live) {
        otaBootPhase = otaRunningSlot?.trial ? "verifying" : "confirmed";
      }
    } else if (otaBootPhase === "verifying" && otaRunningSlot && !otaRunningSlot.trial) {
      otaBootPhase = "confirmed";
    }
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

  // The version it runs: its own, or its running slot's.
  const currentVersion = $derived(
    targetDevice?.identity.versions["os"] ??
      (otaBoard?.slots?.state === "ok" ? otaBoard.slots.list.slots.find((s) => s.running)?.version : undefined) ??
      "",
  );
  const latestRelease = $derived(releases[0]);
  const updateAvailable = $derived(
    Boolean(latestRelease && currentVersion && !latestRelease.tag.includes(currentVersion)),
  );

  // Running-board installs and serial firmware use their own progress model.
  type PhaseState = "pend" | "cur" | "done" | "fail";
  const stages = $derived.by((): { key: string; label: string; state: PhaseState }[] => {
    if (espTarget) {
      // espflash writes and verifies in one run, then resets the chip; a served device is back once its port
      // serves it again.
      const s = espOp?.kind === "probe" ? undefined : espOp?.status;
      const back = Boolean(espTarget.hosted);
      const phase = (cur: PhaseState, done: boolean): PhaseState => (s === "done" && done ? "done" : cur);
      const failed = s === "failed" || s === "unknown" || s === "cancelled" || s === "interrupted";
      return [
        { key: "transfer", label: "Transfer", state: failed ? "fail" : s === "queued" || s === "running" || s === "retrying" ? "cur" : phase("pend", true) },
        { key: "verify", label: "Verify", state: phase("pend", true) },
        { key: "reboot", label: "Reboot", state: phase("pend", true) },
        { key: "reconnect", label: "Reconnect", state: phase("pend", back) },
      ];
    }
    if (isOta && (otaInstall || otaBootPhase !== "idle")) {
      const s = otaInstall?.stage;
      if (s === "done" || otaBootPhase !== "idle")
        return [
          { key: "transfer", label: "Transfer", state: "done" },
          { key: "verify", label: "Verify", state: "done" },
          { key: "reboot", label: "Reboot", state: otaBootPhase === "rebooting" ? "cur" : otaBootPhase === "idle" ? "pend" : "done" },
          {
            key: "reconnect",
            label: "Reconnect",
            state: otaBootPhase === "confirmed" ? "done" : otaBootPhase === "reconnecting" || otaBootPhase === "verifying" ? "cur" : "pend",
          },
        ];
      if (!otaInstall) {
        return [
          { key: "transfer", label: "Transfer", state: "pend" },
          { key: "verify", label: "Verify", state: "pend" },
          { key: "reboot", label: "Reboot", state: "pend" },
          { key: "reconnect", label: "Reconnect", state: "pend" },
        ];
      }
      const sent = otaInstall.sent !== null && otaInstall.total !== null && otaInstall.total > 0 && otaInstall.sent >= otaInstall.total;
      if (s === "failed" || s === "cancelled")
        return [
          { key: "transfer", label: "Transfer", state: sent ? "done" : "fail" },
          { key: "verify", label: "Verify", state: sent ? "fail" : "pend" },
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
    return [
      { key: "transfer", label: "Transfer", state: "pend" },
      { key: "verify", label: "Verify", state: "pend" },
      { key: "reboot", label: "Reboot", state: "pend" },
      { key: "reconnect", label: "Reconnect", state: "pend" },
    ];
  });

  type DroppedImage = { path: string; name: string };
  let staged = $state<(DroppedImage & { target: string }) | null>(null);
  let dragging = $state(false);
  let localError = $state("");

  // Boot-ROM actions
  const active = $derived(run !== null && ["queued", "running"].includes(run.status));
  const readyToFlash = $derived(!ownRun && !localError && image?.state === "ready" && romBoard && rom && !active);
  const bootTarget = $derived(!espTarget && !isOta);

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
    if (!romBoard || !readyToFlash || busy) return;
    downloadMsg = "";
    const id = romBoard.id;
    if (run) await call("flash.dismiss").catch(() => {});
    if (romBoard?.id === id && readyToFlash) await ask("flash.start", { id });
  }

  // Espressif: the firmware chosen in the file dialog, then a flash, an erase-and-flash or a probe as a job.
  let espFirmware = $state<EspFirmware | null>(null);
  async function pickEspFirmware(drop = false) {
    if (busy) return;
    busy = true;
    downloadMsg = "";
    if (drop) espFirmware = null;
    const command = drop ? "esp.drop_firmware" : "esp.pick_firmware";
    breadcrumb(command);
    try {
      espFirmware = (await call<EspFirmware | null>(command)) ?? espFirmware;
    } catch (e) {
      downloadMsg = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }
  async function espWrite(erase: boolean) {
    if (!espTarget || !espFirmware) return;
    const target = { device: espTarget.device };
    if (espFirmware.kind === "manifest") {
      await ask(erase ? "esp.recover" : "esp.flash", { ...target, manifest: espFirmware.path });
    } else {
      await ask("esp.flash_bin", { ...target, path: espFirmware.path, recover: erase });
    }
  }

  const sourceBusy = $derived(!targetId || missingTarget || busy || !!downloadBusy || active || !!ownRun || espBusy || !!(otaInstall && !otaInstall.final));
  onMount(() => onFileDrag((event) => {
    dragging = event === "enter" && !sourceBusy;
    if (event === "drop" && !sourceBusy) {
      if (espTarget) void pickEspFirmware(true);
      else void dropImage();
    }
  }));

  // A drop selects an image. Only a subsequent click can write it to the chosen device.
  async function dropImage() {
    sourceTab = "local";
    staged = null;
    localError = "";
    downloadMsg = "";
    busy = true;
    const target = targetId;
    const ota = isOta;
    breadcrumb("flash.drop_image");
    try {
      const result = await call<DroppedImage | boolean>("flash.drop_image", { ota });
      if (ota && typeof result !== "boolean" && target === targetId) staged = { ...result, target };
    } catch (e) {
      localError = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  async function installDropped() {
    if (sourceBusy || !isOta || !staged || staged.target !== targetId) return;
    const { target: id, path } = staged;
    staged = null;
    await ask("board.slots.install", { id, path });
  }

  async function pickLocalAndInstall() {
    staged = null;
    localError = "";
    downloadMsg = "";
    if (isOta && targetDevice) {
      await ask("board.slots.install", { id: targetDevice.id });
    } else {
      await ask("flash.pick_image");
    }
  }

  async function downloadAndInstall(asset: ReleaseAsset) {
    if (sourceBusy) return;
    const target = targetId;
    const ota = isOta;
    staged = null;
    localError = "";
    downloadBusy = asset.name;
    downloadMsg = "";
    breadcrumb(`download release ${asset.name}`);
    try {
      const res = await call<{ ok: boolean; path?: string; simulated?: boolean; detail?: string }>("flash.download_release", {
        url: asset.url,
        name: asset.name,
        board_id: ota ? target : undefined,
      });
      if (target !== targetId || ota !== isOta || missingTarget || active) {
        downloadMsg = "Target changed while downloading. Check the device and select the release again.";
        return;
      }
      if (res.simulated) {
        downloadMsg = res.detail ?? `Downloaded ${asset.name}.`;
        if (isOta && targetDevice) {
          await call("board.slots.install", { id: target });
        }
      } else if (res.path && isOta && targetDevice) {
        downloadMsg = `Starting OTA install of ${asset.name} on ${nameOf(targetDevice)}…`;
        await call("board.slots.install", { id: target, path: res.path });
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
      {#if espTarget}
        <span class="chip {espOp?.status === 'failed' ? 'err' : espBusy ? 'acc' : 'ok'}" data-esp-target={espTarget.device}>
          <span class="dot {espOp?.status === 'failed' ? 'err' : espBusy ? 'spin' : 'ok'}"></span>{espName} · USB serial
        </span>
      {:else if ownRun}
        <span class="chip neu" data-flash-chip={ownRun.status}>USB {ownRun.port}</span>
      {:else if targetDevice}
        {@const st = stateOf(targetDevice)}
        <span class="chip {st.tone}"><span class="dot {st.dot}"></span>{nameOf(targetDevice)}{isOta ? " · OTA slot update" : targetDevice.identity.state === "boot-rom" ? " · USB Boot ROM" : ""}</span>
      {:else}
        <span class="chip neu">Select a board or plug one in</span>
      {/if}
      {#if !ownRun && updateAvailable && latestRelease}
        <span class="chip acc" data-update-badge><span class="dot acc"></span>Update available: {latestRelease.tag}</span>
      {/if}
    {/snippet}

    {#snippet actions()}
      {#if espHosted}
        <button class="btn quiet" onclick={() => espHosted && go("board", espHosted.id)}>Back to board</button>
      {/if}
      {#if espTarget && espFirmware && !espBusy}
        <button class="btn pri" data-esp-flash disabled={busy} onclick={() => espWrite(false)}><Icon name="bolt" />Flash {espFirmware.name}</button>
      {/if}
      {#if targetDevice && isOta}
        <button class="btn quiet" onclick={() => go("board", targetDevice.id)}>Back to board</button>
      {/if}
      {#if active && ownRun}
        <button class="btn danger" disabled={busy} onclick={() => ask("flash.cancel")}>{flow?.written ? "Stop waiting" : "Cancel flash"}</button>
      {:else if ownRun}
        <button class="btn" disabled={busy} onclick={() => ask("flash.dismiss")}>Clear</button>
      {:else if active && run}
        <button class="btn" onclick={() => { if (run) go("flash", run.device); }}>View active flash</button>
      {:else if readyToFlash}
        <button class="btn pri" data-flash-start disabled={busy} onclick={startBootRomFlash}><Icon name="bolt" />Flash board</button>
      {/if}
    {/snippet}

    <!-- Keep the original USB target selected while it changes identity during a flash. -->
    <section class="panel" style="grid-column:1/-1" data-panel="stages">
      <div class="ph">
        <h2>Target device</h2>
        <select
          class="sel"
          aria-label="Target device"
          disabled={!!ownRun && active}
          value={targetId}
          onchange={(e) => {
            goInPlace("flash", e.currentTarget.value);
            staged = null;
            localError = "";
            downloadMsg = "";
          }}
        >
          {#if missingTarget}
            <option value={targetId}>{targetId} · {ownRun ? `USB ${ownRun.port}` : "Disconnected"}</option>
          {:else if !targetId}
            <option value="" disabled>{targets.length || espPorts.length ? "Select a device" : "No board connected"}</option>
          {/if}
          {#if targets.length || espPorts.length}
            {#each targets as d (d.id)}
              <option value={d.id}>
                {#if d.identity.state === "boot-rom" && roms.length > 1}
                  {d.id} · USB {d.identity.address}
                {:else}
                  {nameOf(d)} ({d.identity.state === "boot-rom" ? "USB Bootloader" : `Running ${d.identity.versions["os"] ?? ""}`.trim()})
                {/if}
              </option>
            {/each}
            {#if espPorts.length > 0}
              <optgroup label="USB serial (microcontroller)">
                {#each espPorts as p (p.device)}
                  <option value={p.device}>{espLabel(p)}</option>
                {/each}
              </optgroup>
            {/if}
          {/if}
        </select>
        <span class="grow"></span>
        {#if espTarget && espOp && espOp.kind !== "probe"}
          {#if espBusy}
            <span class="chip acc"><span class="dot spin"></span>Flashing…</span>
          {:else if espOp.status === "done"}
            <span class="chip ok" data-esp-flashed><span class="dot ok"></span>Flashed {espOp.image ?? ""}</span>
          {/if}
        {:else if otaInstall && !otaInstall.final}
          <span class="chip acc"><span class="dot spin"></span>{otaInstall.stage}{otaInstall.percent !== null ? ` · ${Math.round(otaInstall.percent)}%` : ""}</span>
        {:else if ownRun}
          <span class="muted mono">{ownRun.name}</span>
        {/if}
      </div>
      {#if ownRun || romBoard}
        <ol class="boot-steps" data-stage-track aria-label="Bootloader flash steps">
          {#each steps as item, i (item.key)}
            {@const step = flow?.steps.find((s) => s.key === item.key)}
            {@const state = step?.state ?? "pending"}
            {@const current = state !== "done" && state !== "pending"}
            <li data-stage={item.key} data-stage-state={state} class:current aria-current={current && active ? "step" : undefined}>
              <span>{#if state === "done"}<Icon name="check" />{:else}{i+1}{/if}</span>
              {item.name}
            </li>
          {/each}
        </ol>
      {:else if espTarget || isOta}
      <div class="docker-stages" data-stage-track>
        {#each stages as st, i (st.key)}
          {@const pct = st.state === "done" ? 100 : st.state === "cur" && st.key === "transfer" ? otaInstall?.percent ?? null : null}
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
                {st.state === "done" ? "Done" : st.state === "cur" ? (pct === null ? "…" : `${Math.round(pct)}%`) : st.state === "fail" ? "Failed" : `Step ${i + 1}`}
              </span>
            </div>
            <div class="dstage-bar">
              {#if pct !== null}
                <div class="dstage-fill {st.state}" style="width:{pct}%"></div>
              {/if}
            </div>
          </div>
        {/each}
      </div>
      {/if}
      {#if ownRun && active}
        {#each allDevices.filter((d) => d.presence === "offline" && ownRun?.usb_peers?.includes(d.id)) as peer (peer.id)}
          <div class="note warn" data-flash-peer style="margin:0 12px 10px" role="status">
            Lost contact with {nameOf(peer)}. Atlas is checking for it again. This flash still targets {ownRun.device} on USB {ownRun.port}.
          </div>
        {/each}
      {/if}
      {#if !ownRun && active && run && bootTarget}
        <div class="note warn" style="margin:0 12px 10px" data-active-target>
          Atlas is flashing {run.device} on USB {run.port}. Choose View active flash to follow it or cancel.
        </div>
      {:else if !ownRun && romBoard}
        <div class="note warn" style="margin:0 12px 10px" data-bootloader-notice>
          <b>Generic USB Bootloader ({romBoard.identity.attributes["soc"] ?? "Boot ROM"}):</b>
          multiple boards share this silicon USB ID. Confirm the target hardware and select the exact product image before flashing.
        </div>
      {/if}
    </section>

    <!-- Left Column: Source Picker (GitHub Releases vs Local File) -->
    <section class="panel fill" class:dragging data-panel="source">
      {#if ownRun}
        <BootStatus run={ownRun} now={app.now} {busy} {ask} />
        {#if downloadMsg}
          <Notice tone="warn" text={downloadMsg} ondismiss={() => (downloadMsg = "")} />
        {/if}
      {:else if espTarget}
      <div class="ph">
        <h2>Firmware</h2>
        <span class="grow"></span>
        <button class="btn sm quiet" data-esp-probe disabled={busy || espBusy} onclick={() => espTarget && ask("esp.probe", { device: espTarget.device })}>
          <Icon name="search" />Read chip
        </button>
      </div>
      <div class="pb fill" style="gap: 6px" data-esp-pane>
        {#if downloadMsg}
          <Notice tone="warn" text={downloadMsg} ondismiss={() => (downloadMsg = "")} />
        {/if}
        <div class="local-box">
          <Icon name="bolt" sm={false} />
          <div style="font-weight:600;color:var(--fg)">Drop firmware here for {espName}</div>
          <div class="muted" style="max-width:380px">
            A merged `.bin` or Gaia `.image` is written at 0x0. A Gaia manifest (an image's `.manifest`, or `flash-manifest.json`) is checked before the port is opened.
          </div>
          <button class="btn pri" data-esp-pick disabled={busy || espBusy} onclick={() => pickEspFirmware()}>
            <Icon name="folder" />Choose firmware…
          </button>
        </div>
        {#if espFirmware}
          <div class="note info" data-esp-firmware>
            <b>{espFirmware.name}</b> · {size(espFirmware.size)} · {espFirmware.kind === "manifest" ? "flash manifest" : "raw .bin"}{espFirmware.chip ? ` · ${espFirmware.chip}` : ""}
            <div style="margin-top:6px;display:flex;gap:6px">
              <button class="btn sm" data-esp-recover disabled={busy || espBusy} onclick={() => espWrite(true)}><Icon name="retry" />Erase &amp; flash</button>
            </div>
          </div>
        {/if}
      </div>
      {:else}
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
                        disabled={sourceBusy || (!targetDevice && isOta)}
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
              Drop a .flash, .img.xz or .img file here, or choose one from your computer.
              {#if isOta}Atlas prepares the .bundle for the board from that image.{/if}
            </div>
            <button class="btn pri" data-pick-local disabled={sourceBusy} onclick={pickLocalAndInstall}>
              <Icon name="folder" />{isOta ? "Choose image & install…" : "Choose image…"}
            </button>
          </div>

          {#if downloadMsg}
            <Notice tone="warn" text={downloadMsg} ondismiss={() => (downloadMsg = "")} />
          {/if}
          {#if localError}
            <div class="note err" data-drop-error>{localError}</div>
          {:else if staged && staged.target === targetId && targetDevice && isOta}
            <div class="note info" data-staged-image>
              <b>{staged.name}</b>
              <div style="margin-top:6px">
                <button class="btn sm pri" data-install-dropped disabled={sourceBusy} onclick={installDropped}>
                  <Icon name="bolt" />Install on {nameOf(targetDevice)}
                </button>
              </div>
            </div>
          {:else if !isOta && image}
            <div class="note {image.state === 'refused' ? 'err' : image.state === 'ready' ? 'ok' : 'info'}" data-picked-image>
              {#if image.state === "ready"}
                <b>{image.file}</b> · {size(image.bytes)} · {image.board} · {signatureWords(image, settings()?.security ?? false)}
              {:else if image.state === "refused"}
                Refused: {image.words}
              {:else}
                Reading {image.file}…
              {/if}
            </div>
          {/if}
        </div>
      {/if}
      {/if}
    </section>

    <!-- Right Column: Live Progress, Failure Controls, and Activity Log -->
    <section class="panel fill" data-panel="progress">
      <div class="ph">
        <h2>{ownRun ? "Flash activity" : "Status & transfer log"}</h2>
        <span class="grow"></span>
        {#if ownRun}<span class="faint">Newest first</span>{/if}
      </div>

      <div class="pb fill" style="gap:8px">
        {#if espTarget}
          {#if espOp}
            {@const failed = ["failed", "unknown", "cancelled", "interrupted"].includes(espOp.status)}
            <div class="note {failed ? 'err' : espOp.status === 'done' ? 'ok' : 'acc'}" data-esp-op={espOp.status}>
              <div style="display:flex;align-items:center;gap:8px;margin-bottom:4px">
                <b>{espOp.kind === "probe" ? "Read chip" : espOp.kind === "recover" ? "Erase & flash" : "Flash"}{espOp.image ? ` · ${espOp.image}` : ""}</b>
                <span class="chip neu">{espOp.status}</span>
                <span class="sp"></span>
                <span class="faint mono">{clock(espOp.updated_ms)}</span>
              </div>
              {#if espOp.error}<div data-esp-error>{espOp.error}</div>{/if}
              {#if espOp.needs_manual_boot}
                <div style="margin-top:4px">The chip did not enter its ROM loader: hold BOOT, press RESET, then try again.</div>
              {/if}
            </div>
            {#if espOp.board}
              <div class="rows" data-esp-board>
                <div class="ln"><span class="faint">Chip</span><span class="mono">{espOp.board.chip}{espOp.board.revision ? ` (${espOp.board.revision})` : ""}</span></div>
                {#if espOp.board.flash_size}<div class="ln"><span class="faint">Flash</span><span class="mono">{espOp.board.flash_size}</span></div>{/if}
                {#if espOp.board.mac}<div class="ln"><span class="faint">MAC</span><span class="mono">{espOp.board.mac}</span></div>{/if}
              </div>
            {/if}
          {:else}
            <div class="empty-box" style="margin:0">
              <div class="muted" style="max-width:340px">
                Choose firmware on the left. Atlas's local server lets the port go while espflash writes, and serves it again after.
              </div>
            </div>
          {/if}
        {:else if isOta && otaInstall}
          <div class="note {otaInstall.stage === 'failed' ? 'err' : otaInstall.stage === 'done' ? 'ok' : 'acc'}" data-ota-progress>
            <div style="display:flex;align-items:center;gap:8px;margin-bottom:4px">
              <b>{otaInstall.title}</b>
              <span class="chip neu">{otaInstall.stage}</span>
              <span class="sp"></span>
              {#if !otaInstall.final}
                <button class="btn sm quiet" onclick={() => targetDevice && call("board.slots.install.cancel", { id: targetDevice.id })}>Cancel</button>
              {:else if otaInstall.other_product}
                <button class="btn sm" data-ota-keep-data onclick={() => targetDevice && ask("board.slots.install.keep_data", { id: targetDevice.id })}
                  >Install keeping its data</button
                >
              {/if}
            </div>
            {#if otaInstall.percent !== null && !otaInstall.final}
              <div class="bar"><i style="width:{otaInstall.percent}%"></i></div>
            {/if}
            <div class="faint" style="margin-top:4px">{otaInstall.busy ?? otaInstall.detail}</div>
          </div>
        {/if}

        {#if espTarget}
          <!-- An Espressif row's job is its note above; the image flow's log and picker text are not its. -->
        {:else if ownRun}
          <div class="activity" data-flash-log>
            {#each lines as line}
              <div class="entry">
                <time class="mono faint">{clock(line.at_ms)}</time>
                <div><b class="muted">{line.label}</b> {line.text}</div>
              </div>
            {:else}
              <div class="faint">Waiting for the flash job to start.</div>
            {/each}
          </div>
        {:else}
          <div class="empty-box" style="margin:0">
            <div class="muted" style="max-width:340px">
              {#if !targetId}
                Choose a target device above to flash a bootloader or update a running board.
              {:else if missingTarget}
                Waiting for {targetId} to reconnect. Choose another target to switch devices.
              {:else if bootTarget}
                {#if active && run}
                  This board is idle. Wait for the selected flash to finish before starting another.
                {:else}
                  {image?.state === "ready" ? "Confirm the target and image, then choose Flash board." : "Select an OS image to begin."}
                  Atlas starts a temporary flasher in memory before sending the OS image.
                {/if}
              {:else}
                Choose a release or a local OS image. Transfer and slot installation progress will appear here.
              {/if}
            </div>
          </div>
        {/if}

        {#if !ownRun && !espTarget && (flash?.recent.length ?? 0) > 0}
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
  .boot-steps {
    list-style: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 13px 14px;
    margin: 0;
  }
  .boot-steps li {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--fg-muted);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
  }
  .boot-steps li:not(:last-child) { flex: 1; }
  .boot-steps li:not(:last-child)::after { content: ""; flex: 1; height: 1px; background: var(--hairline); }
  .boot-steps li span {
    display: grid;
    place-items: center;
    box-sizing: border-box;
    width: 22px;
    height: 22px;
    border: 1px solid var(--glass-border-strong);
    border-radius: 50%;
    font-variant-numeric: tabular-nums;
  }
  .boot-steps li.current { color: var(--fg); }
  .boot-steps li.current span { background: var(--accent); color: var(--on-accent); border-color: var(--accent); }
  .boot-steps li[data-stage-state="done"] span { color: var(--ok-fg); border-color: var(--ok); }
  .boot-steps li[data-stage-state="done"]::after { background: var(--ok); }
  .activity { padding: 0 2px; overflow-y: auto; min-height: 0; }
  .entry { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 10px; padding: 8px 0; font-size: 12px; line-height: 1.5; overflow-wrap: anywhere; }
  .entry + .entry { border-top: 1px solid var(--hairline); }
  .entry b { display: block; font-size: 11px; }
  @media (max-width: 940px) {
    .boot-steps { display: grid; grid-template-columns: repeat(3, minmax(0,1fr)); }
    .boot-steps li:not(:last-child)::after { display: none; }
  }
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
  [data-panel="source"].dragging {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  [data-staged-image], [data-picked-image] {
    overflow-wrap: anywhere;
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
