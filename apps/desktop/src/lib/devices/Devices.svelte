<script lang="ts">
  // Unified Devices overview: Controllers, Boards, Removable disks, and Offline devices.
  // Calm live watching status + explicit "Scan now" button (never a stuck spinning scanner).
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import { call } from "../api/client";
  import type { ActivityLine, Device } from "../api/types";
  import { app, breadcrumb, inventory, scan } from "../stores/app.svelte";
  import { go, href } from "../stores/route.svelte";
  import { count, eventTime, when } from "../ui/format";
  import { argOf, canFlash, kindOf, nameOf, pageOf, reachedBy, stateOf } from "./state";
  import { tree } from "./tree";

  const COLUMNS = "grid-template-columns: minmax(0,1.55fr) 172px minmax(0,1.35fr) 110px 72px";
  const ONE = "grid-template-columns:minmax(0,1fr)";
  const LIST = "grid-template-rows: minmax(0,1fr) 144px; grid-template-columns: minmax(0,1fr);";
  const EVENT_LINES = 6;

  type Group = { title: string; rows: Device[] };

  const all = $derived(inventory());
  const groups = $derived.by((): Group[] => {
    const t = tree(all);
    return [
      { title: "Controllers", rows: t.controllers },
      { title: "Boards & sensors", rows: t.boards },
      { title: "Bootloader devices", rows: t.bootloaders },
      { title: "Removable disks", rows: t.disks },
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

  function told(activity: ActivityLine[]): ActivityLine[] {
    const out: ActivityLine[] = [];
    const merged = new Set<ActivityLine>();
    const kept = activity.filter((line) => line.message !== `renamed to ${nameById(line.device) ?? line.name}`);
    kept.forEach((line, index) => {
      if (merged.has(line)) return;
      const before = line.message.startsWith("now followed over ") ? kept.slice(index + 1).find((older) => older.device === line.device) : undefined;
      if (before?.message.startsWith("found on ")) {
        merged.add(before);
        out.push({ ...line, message: `${before.message}, ${line.message}` });
      } else out.push(line);
    });
    return out;
  }

  const events = $derived.by(() => {
    const label = (text: string) =>
      links.reduce((out, link) => out.replace(new RegExp(`(^|\\s)${link.id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?=$|[\\s,])`, "g"), `$1${link.label}`), text);
    const now = failing.map((problem) => ({
      time: "now",
      level: "warn",
      text: `Looking on ${problem.label} is failing (${problem.error}). ${problem.next}.`,
    }));
    const happened = told(all.activity).map((line) => ({
      time: eventTime(line.at_ms, app.now),
      level: line.level,
      text: `${nameById(line.device) ?? line.name}: ${label(line.message)}`,
    }));
    return [...now, ...happened].slice(0, EVENT_LINES);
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
      <button class="btn sm" data-scan-now disabled={scanningNow} onclick={scanNow}>
        <Icon name="retry" />{scanningNow ? "Scanning…" : "Scan now"}
      </button>
      <button class="btn sm quiet" style="width:58px;justify-content:center" onclick={toggleScan}>
        {paused ? "Resume" : "Pause"}
      </button>
      <span class="chip {paused ? 'off' : scanningNow || !firstRoundDone ? 'info' : 'ok'}" data-scan={paused ? "off" : "on"}>
        {#if paused}
          <span class="dot off"></span>Paused
        {:else if scanningNow || !firstRoundDone}
          <span class="dot spin"></span>Scanning…
        {:else}
          <span class="dot ok pulse"></span>Watching · USB &amp; network
        {/if}
      </span>
    {/if}
  </div>
{/snippet}

{#if !app.ready}
  <Page title="Devices" crumb="Atlas /" grid={LIST}>
    <section class="panel">
      {@render header()}
      <div class="pb flush tbl" style="padding:0;display:flex;flex-direction:column">
        <div class="tr h" style="{COLUMNS};flex:none">
          <div>Device</div>
          <div>State</div>
          <div>Reached by</div>
          <div>Version</div>
          <div>Seen</div>
        </div>
        <div class="rows"><Skel rows={4} columns={COLUMNS} cells={3} row="tr dev" /></div>
      </div>
    </section>
    <section class="panel">
      <div class="ph"><h2>Recent activity</h2><span class="grow"></span><span class="kicker">newest first</span></div>
      <div class="pb"><Skel rows={3} row="" style="height:17px;display:flex;align-items:center" /></div>
    </section>
  </Page>
{:else if visibleCount === 0}
  <Page title="Devices" crumb="Atlas /" grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);">
    <section class="panel">
      {@render header()}
      <div class="pb" style="display:flex;min-height:0;padding:0">
        <div class="empty-box">
          <Icon name="plug" sm={false} />
          <div style="font-size:14px;font-weight:600;color:var(--fg)">No devices connected yet</div>
          <div style="max-width:440px">
            {#if paused}
              Discovery is paused. Press Resume or Scan now to check USB and the local network.
            {:else}
              Plug in a board, controller, or sensor over USB, or join its network. Boards in boot ROM appear immediately and Atlas watches continuously while you work.
            {/if}
          </div>
          {#each failing as problem (problem.link)}
            <div class="note warn" style="max-width:520px;text-align:left" data-link={problem.link}>
              <b>{problem.label}</b> is not answering: {problem.error}. {problem.next}.
            </div>
          {/each}
          <div style="display:flex;gap:8px;margin-top:6px">
            <button class="btn" onclick={scanNow}><Icon name="retry" />Scan now</button>
            <a class="btn pri" href={href("flash")}><Icon name="bolt" />Flash &amp; Update</a>
          </div>
        </div>
      </div>
    </section>
  </Page>
{:else}
  <Page title="Devices" crumb="Atlas /" grid={LIST}>
    <section class="panel">
      {@render header()}
      <div class="pb flush tbl" style="padding:0;display:flex;flex-direction:column">
        <div class="tr h" style="{COLUMNS};flex:none">
          <div>Device</div>
          <div>State</div>
          <div>Reached by</div>
          <div>Version</div>
          <div>Seen</div>
        </div>
        <div class="rows">
          {#if failing.length > 0}
            <div class="tr g" style={ONE}><div>Not answering · devices on these links are shown as last seen</div></div>
            {#each failing as problem (problem.link)}
              <div class="tr warnrow" style="grid-template-columns:160px minmax(0,1fr) auto;min-height:30px" data-link={problem.link}>
                <div class="swrap"><span class="dot warn"></span><b>{problem.label}</b></div>
                <div class="muted">{problem.error}</div>
                <div class="faint">{problem.next}</div>
              </div>
            {/each}
          {/if}
          {#each groups as group (group.title)}
            <div class="tr g" style={ONE}><div>{group.title}</div></div>
            {#each group.rows as device (device.id)}
              {@const state = stateOf(device)}
              {@const kind = kindOf(device)}
              {@const reach = reachedBy(device, links, nameById)}
              <div
                class="tr dev link"
                class:dim={device.presence === "offline"}
                class:warnrow={state.tone === "warn" && device.presence === "online"}
                class:errrow={state.tone === "err"}
                style={COLUMNS}
                role="button"
                tabindex="0"
                data-device={device.id}
                onclick={() => open(device)}
                onkeydown={(event) => {
                  if (event.key === "Enter" || event.key === " ") {
                    event.preventDefault();
                    open(device);
                  }
                }}
              >
                <div class="name">
                  <b>{nameOf(device)}</b>
                  {#if kind}<span class="sub2"> · {kind}</span>{/if}
                </div>
                <div>
                  <span class="chip {state.tone}"><span class="dot {state.dot}"></span>{state.word}</span>
                </div>
                <div class="swrap">
                  {#each reach as word (word)}
                    <span class="chip neu">{word}</span>
                  {/each}
                </div>
                <div class="mono faint">{device.default_version ?? device.identity.versions["os"] ?? "—"}</div>
                <div class="acts">
                  {#if canFlash(device)}
                    <button class="btn sm pri" onclick={(event) => flash(event, device)}>Flash</button>
                  {:else}
                    <span class="faint">{device.presence === "online" ? "now" : when(device.last_seen_ms, app.now)}</span>
                  {/if}
                </div>
              </div>
            {/each}
          {/each}
        </div>
      </div>
    </section>

    <section class="panel">
      <div class="ph"><h2>Recent activity</h2><span class="grow"></span><span class="kicker">newest first</span></div>
      <div class="pb lines">
        {#each events as event, i (i)}
          <div class="ln">
            <span class="t">{event.time}</span>
            <span class="lv-{event.level}">{event.level}</span>
            <span>{event.text}</span>
          </div>
        {:else}
          <div class="faint" style="padding:4px 0">No device events recorded yet.</div>
        {/each}
      </div>
    </section>
  </Page>
{/if}
