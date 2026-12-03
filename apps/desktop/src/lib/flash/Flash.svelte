<script lang="ts">
  // Flash a board (docs/mockups/flash.html, flash-failed.html): the steps on the left, and on the
  // right the image, the board in its boot ROM and the flash's log, or the failing step with its
  // manual off. The steps are the flash flow's own (crates/core/flash-flow), the engine `atlas
  // flash` runs too: nothing is drawn as done that the flow did not do. A family with no storage
  // gadget or flasher image in this build is refused at step 4, and the page says so.
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Skel from "../ui/Skel.svelte";
  import { call } from "../api/client";
  import { app, breadcrumb, inventory, settings, topic } from "../stores/app.svelte";
  import { go } from "../stores/route.svelte";
  import { clock, dayTime, size } from "../ui/format";
  import { isUsbSerialMcu, nameOf } from "../devices/state";
  import { recentWord, signatureWords, type FlashLine, type FlashView, type FlowStep, type StepKey } from "./types";

  let { id }: { id: string } = $props();

  const flash = $derived(topic<FlashView>("flash"));
  const image = $derived(flash?.image ?? null);
  const run = $derived(flash?.run ?? null);
  const flow = $derived(run?.flow ?? null);
  const roms = $derived(inventory().devices.filter((d) => d.presence === "online" && d.identity.state === "boot-rom"));
  const usbSerialMcus = $derived(inventory().devices.filter((d) => d.presence === "online" && isUsbSerialMcu(d)));
  /** The board this page is about: the one it was opened for, the one being flashed, or the only
   *  one there is. With several and none named, the person chooses. */
  const board = $derived(roms.find((d) => d.id === id) ?? roms.find((d) => d.id === run?.device) ?? (id === "" && roms.length === 1 ? roms[0] : undefined));
  const rom = $derived(flash?.roms.find((r) => (board?.id ?? run?.device ?? "").startsWith(`${r.family}:`)));
  const port = $derived(board?.identity.address ?? run?.port ?? "");

  const active = $derived(run !== null && ["queued", "running"].includes(run.status));
  const booted = $derived(run?.status === "booted");
  const ready = $derived(image?.state === "ready" && board !== undefined && rom !== undefined && !active);
  /** The board left its boot ROM for the flash (it runs the flasher, or its new image). */
  const away = $derived(board === undefined && run !== null);

  /** The step that waits: failing and trying again, stopped by hand, or refused. */
  const waiting = $derived(active ? flow?.steps.find((s) => s.state === "retrying" || s.state === "stopped" || s.state === "refused") : undefined);
  /** A flash that ended without booting, with what it ended on. */
  const ended = $derived(run !== null && ["refused", "failed", "unknown", "interrupted"].includes(run.status));
  const failing = $derived(waiting !== undefined || ended);
  const stopped = $derived(waiting?.state === "stopped");

  let busy = $state(false);
  /** The support bundle's file, once one was made from here. */
  let bundled = $state("");
  async function bundle() {
    try {
      const made = await call<{ path: string }>("support.make_bundle");
      bundled = `Support bundle written to ${made.path}`;
    } catch (error) {
      bundled = error instanceof Error ? error.message : String(error);
    }
  }

  async function ask(name: string, args?: unknown) {
    if (busy) return;
    busy = true;
    breadcrumb(name);
    try {
      await call(name, args);
    } catch {
      // The core has logged it; the page shows the state the core is in.
    } finally {
      busy = false;
    }
  }
  const start = async () => {
    if (!board) return;
    if (run) await call("flash.dismiss").catch(() => {});
    await ask("flash.start", { id: board.id });
  };

  // ----- the six steps ----------------------------------------------------------------------
  type Step = { key: StepKey; state: "done" | "cur" | "pend" | "fail"; title: string; detail: string };
  const TITLES: Record<StepKey, string> = {
    image: "Pick image",
    board: "Board in boot ROM",
    loader: "Loader sent",
    flasher: "Flasher image running",
    write: "Write and verify",
    boot: "First boot",
  };
  /** A step's name in the failure panel's title and the header's chip. */
  const SHORT: Record<StepKey, string> = { image: "Image", board: "Board", loader: "Loader", flasher: "Flasher", write: "Write", boot: "First boot" };
  const tries = (n: number) => `${n} ${n === 1 ? "try" : "tries"}`;
  const percent = (done: number, total: number) => (total > 0 ? Math.floor((100 * done) / total) : 0);
  const fromFlow = (step: FlowStep): Step => {
    const title = TITLES[step.key];
    switch (step.state) {
      case "done":
        return { key: step.key, state: "done", title, detail: step.detail };
      case "running":
        return {
          key: step.key,
          state: "cur",
          title,
          detail: step.progress ? `${step.progress.phase} · ${percent(step.progress.done, step.progress.total)}%` : `${step.detail}${step.attempt > 1 ? ` · try ${step.attempt}` : ""}`,
        };
      case "retrying":
        return { key: step.key, state: "fail", title, detail: `${tries(step.attempt)} so far, trying again` };
      case "stopped":
        return { key: step.key, state: "fail", title, detail: `stopped by hand after ${tries(step.attempt)}` };
      case "refused":
        return { key: step.key, state: "fail", title, detail: step.error };
      case "cancelled":
        return { key: step.key, state: "pend", title, detail: "cancelled here" };
      default:
        return { key: step.key, state: "pend", title, detail: "not started" };
    }
  };
  const steps = $derived.by((): Step[] => {
    if (flow) return flow.steps.map(fromFlow);
    const out: Step[] = [];
    if (image?.state === "ready") out.push({ key: "image", state: "done", title: TITLES.image, detail: `${image.file} · ${size(image.bytes)}` });
    else if (image?.state === "refused") out.push({ key: "image", state: "fail", title: TITLES.image, detail: "not a first-flash image" });
    else out.push({ key: "image", state: "cur", title: TITLES.image, detail: image ? "reading the slot out of the image" : "no image chosen yet" });
    const imageDone = image?.state === "ready";
    if (board) out.push({ key: "board", state: "done", title: TITLES.board, detail: `${rom?.label ?? "Boot ROM"} · USB ${port}` });
    else
      out.push({
        key: "board",
        state: imageDone ? "cur" : "pend",
        title: TITLES.board,
        detail: roms.length > 1 ? `${roms.length} boards in boot ROM, choose one` : "waiting for a board in its boot ROM",
      });
    out.push({ key: "loader", state: imageDone && board ? "cur" : "pend", title: TITLES.loader, detail: imageDone && board ? "ready to send" : "not started" });
    out.push({ key: "flasher", state: "pend", title: TITLES.flasher, detail: rom && !rom.flasher ? "none in this build for this family" : "not started" });
    out.push({ key: "write", state: "pend", title: TITLES.write, detail: "not started" });
    out.push({ key: "boot", state: "pend", title: TITLES.boot, detail: "not started" });
    return out;
  });

  // ----- the failure panel ------------------------------------------------------------------
  /** The step a flash that ended without booting ended on. */
  const endedAt = $derived(flow?.end && flow.end.end !== "booted" ? flow.end.step : ([...(flow?.steps ?? [])].reverse().find((s) => s.state !== "pending")?.key ?? "image"));
  const failedAt = $derived<StepKey>(waiting?.key ?? endedAt);
  const waitLeft = $derived(waiting?.state === "retrying" && run ? Math.max(0, run.flow_started_ms + waiting.retry_at_ms - app.now) : 0);
  const waited = $derived(waiting?.state === "retrying" && waiting.retry_in_ms > 0 ? Math.min(100, Math.round(100 * (1 - waitLeft / waiting.retry_in_ms))) : 0);
  const lastError = $derived(waiting && "error" in waiting ? waiting.error : (run?.error ?? ""));
  const secs = (ms: number) => {
    const s = ms / 1000;
    return `${s >= 10 || Number.isInteger(s) ? Math.round(s) : s.toFixed(1)} s`;
  };
  /** What is true of the board where the flash failed. */
  const where = (key: StepKey) =>
    key === "write"
      ? "The image is not on the board as it was chosen: Retry writes all of it again."
      : key === "boot"
        ? "The image is written and was read back whole. Atlas keeps looking for the board running it."
        : "Nothing was written. The board is still safe to flash.";
  const note = $derived(
    stopped
      ? `Stopped by hand. ${where(failedAt)}`
      : waiting?.state === "refused"
        ? `Refused: this does not change by itself. ${where(failedAt)}`
        : waiting?.state === "retrying"
          ? `Trying again by itself. ${where(failedAt)}`
          : `The flash ended here and is not tried again on its own. ${where(failedAt)}`,
  );

  /** The flow's lines and the app's, newest first, each at its wall-clock time. */
  const lines = $derived.by((): FlashLine[] => {
    if (!run) return [];
    const level = (text: string): FlashLine["level"] => (/^try \d+: /.test(text) || text.startsWith("err: ") ? "err" : text.startsWith("warn: ") ? "warn" : "info");
    const strip = (text: string) => text.replace(/^(warn|err): /, "");
    const fromFlow = (flow?.log ?? []).map((line) => ({ at_ms: run.flow_started_ms + line.at_ms, level: level(line.text), text: strip(line.text) }));
    return [...run.log, ...fromFlow].sort((a, b) => b.at_ms - a.at_ms);
  });
  /** The three newest flashes; the block keeps three rows' height however many there are. */
  const recent = $derived((flash?.recent ?? []).slice(0, 3));
  /** An image packed with xz (the one OS image, `.flash`, or an `.img.xz`): its size is the packed one. */
  const compressed = (file: string) => /\.(flash|xz)$/i.test(file);
  /** The folder a chosen file is in, said beside its name. */
  const folder = (path: string) => path.replace(/[\\/][^\\/]*$/, "") || "/";
</script>

<Page title="Flash a board" crumb="Atlas /" grid="grid-template-columns:260px minmax(0,1fr); grid-template-rows:minmax(0,1fr);">
  {#snippet chips()}
    {#if board || run}
      <span class="chip acc"><span class="dot acc"></span>{rom?.label ?? run?.family ?? "Boot ROM"}</span>
      <span class="chip neu">{board ? nameOf(board) : run?.name}</span>
    {/if}
    {#if run && failing}
      <span class="chip {stopped ? 'off' : 'err'}" data-flash-chip="failed">{stopped ? "stopped" : "failed"} at {SHORT[failedAt].toLowerCase()}</span>
    {:else if booted && flow?.end?.end === "booted"}
      <span class="chip ok" data-flash-chip="booted">runs {flow.end.slot}</span>
    {/if}
  {/snippet}
  {#snippet actions()}
    {#if usbSerialMcus.length > 0}
      <button class="btn quiet" onclick={() => go("mcu", usbSerialMcus[0]?.id ?? "")}>
        <Icon name="chip" />USB-Serial MCUs ({usbSerialMcus.length})
      </button>
    {/if}
    {#if active}
      <button disabled={!!busy} class="btn quiet" onclick={() => ask("flash.cancel")}>Cancel</button>
    {:else if ready}
      {#if run}<button disabled={!!busy} class="btn quiet" onclick={() => ask("flash.dismiss")}>Clear</button>{/if}
      <button disabled={!!busy} class="btn pri" onclick={start}><Icon name="bolt" />{run ? "Flash again" : "Flash"}</button>
    {:else if run}
      <button disabled={!!busy} class="btn quiet" onclick={() => ask("flash.dismiss")}>Clear</button>
    {/if}
  {/snippet}

  <section class="panel" data-panel="steps">
    <div class="ph"><h2>Steps</h2></div>
    <div class="pb" style="padding:6px 12px">
      {#if !app.ready}<Skel rows={6} row="" style="height:42px;display:flex;align-items:center" />{/if}
      {#each app.ready ? steps : [] as step, index (step.key)}
        <div class="step {step.state}" data-step={step.key} data-state={step.state}>
          <div class="mark">{#if step.state === "done"}&#10003;{:else if step.state === "fail"}!{:else}{index + 1}{/if}</div>
          <div style="min-width:0">
            <div class="st">{step.title}</div>
            <!-- In full: a long detail (a refusal, a file name) wraps instead of being cut. -->
            <div class="sd" style="white-space:normal;overflow-wrap:anywhere">{step.detail}</div>
          </div>
        </div>
      {/each}
    </div>
    <div class="subhead"><h2 class="up" style="margin:0;color:var(--fg-muted)">Recent flashes here</h2></div>
    <div style="padding:2px 10px;flex:none" data-panel="recent">
      {#each recent as done (done.at_ms + done.name)}
        {@const word = recentWord(done)}
        <div class="tr" style="grid-template-columns:minmax(0,1fr) 88px;min-height:24px;font-size:11px">
          <div><b>{done.name}</b> <span class="faint">{dayTime(done.at_ms, app.now)}</span></div>
          <div><span class="chip {word.tone}">{#if word.tone !== "off"}<span class="dot {word.tone}"></span>{/if}{word.word}</span></div>
        </div>
      {:else}
        {#if app.ready}
          <div class="tr faint" style="grid-template-columns:minmax(0,1fr);min-height:24px;font-size:11px;border-bottom:0"><div>None yet on this computer.</div></div>
        {:else}
          <Skel rows={1} style="min-height:24px;border-bottom:0" />
        {/if}
      {/each}
      <!-- Rows kept for flashes not made yet, so the block is as tall with one as with three. -->
      {#each { length: 3 - Math.max(1, recent.length) } as _, i (i)}
        <div class="tr" style="grid-template-columns:minmax(0,1fr) 88px;min-height:24px;font-size:11px;visibility:hidden;border-bottom:0" aria-hidden="true"><div>·</div></div>
      {/each}
    </div>
  </section>

  {#if run && failing}
    {@const state = waiting?.state ?? "ended"}
    <div style="display:grid;grid-template-rows:auto minmax(0,1fr);gap:8px;min-height:0;min-width:0">
      <section class="panel" data-panel="failure" data-status={state} data-failed-step={failedAt}>
        <div class="ph">
          <h2>{SHORT[failedAt]} {stopped ? "stopped" : state === "refused" ? "refused" : "failed"}</h2><span class="grow"></span>
          {#if state === "retrying"}
            <span class="chip err"><span class="dot err"></span>Retrying</span>
          {:else if state === "stopped"}
            <span class="chip off"><span class="dot off"></span>Stopped</span>
          {:else if state === "refused"}
            <span class="chip err"><span class="dot err"></span>Refused</span>
          {:else}
            <span class="chip err"><span class="dot err"></span>Failed</span>
          {/if}
        </div>
        <div class="pb" style="display:flex;flex-direction:column;gap:8px">
          <div class="note" class:err={!stopped} style="white-space:normal" data-note="failure">{note}</div>
          <dl class="kv">
            {#if waiting && "attempt" in waiting}
              <dt>Attempts</dt><dd>{waiting.attempt} so far, never gives up on its own</dd>
            {/if}
            <dt>Last error</dt><dd style="white-space:normal;overflow-wrap:anywhere" data-last-error>{lastError}</dd>
            {#if waiting?.state === "retrying"}
              <dt>Backoff</dt><dd>{secs(waiting.retry_in_ms)}, capped at {secs(flash?.backoff_cap_ms ?? 0)} between tries</dd>
              <dt>Next try</dt><dd class="num">in {Math.ceil(waitLeft / 1000)} s</dd>
            {:else if waiting}
              <dt>Backoff</dt><dd>{stopped ? "stopped by hand" : "none: it waits for you"}</dd>
              <dt>Next try</dt><dd>not until you press Retry</dd>
            {/if}
          </dl>
          <div class="bar err" style="height:4px"><i style="width:{waiting?.state === 'retrying' ? waited : 0}%"></i></div>
          <div style="display:flex;gap:6px;align-items:center;flex-wrap:nowrap">
            {#if waiting?.state === "retrying"}
              <button disabled={!!busy} class="btn sm pri" onclick={() => ask("flash.retry")}><Icon name="retry" />Retry now</button>
              <button disabled={!!busy} class="btn sm" onclick={() => ask("flash.stop")}><Icon name="stop" />Stop retrying</button>
            {:else if waiting}
              <button disabled={!!busy} class="btn sm pri" onclick={() => ask("flash.retry")}><Icon name="retry" />Retry</button>
            {:else if board && rom && image?.state === "ready"}
              <button disabled={!!busy} class="btn sm pri" onclick={start}><Icon name="retry" />Start again</button>
            {/if}
            <span class="sp"></span>
            <button disabled={!!busy} class="btn sm quiet" onclick={bundle}><Icon name="bundle" />Make support bundle</button>
          </div>
          <!-- Where the bundle was written, in full. -->
          <div class="faint" style="font-size:11px;white-space:normal;overflow-wrap:anywhere" data-bundled>
            {bundled ||
              (state === "retrying"
                ? "Stop retrying is a manual off. Nothing starts again until you press Retry."
                : waiting
                  ? "Nothing starts again until you press Retry."
                  : "Nothing is tried again on its own.")}
          </div>
        </div>
      </section>
      <section class="panel" data-panel="log">
        <div class="ph"><h2>Log</h2><span class="grow"></span><span class="kicker">this flash only</span></div>
        <div class="pb lines">
          {#each lines as line, index (index)}
            <div class="ln"><span class="t">{clock(line.at_ms)}</span><span class="lv-{line.level}">{line.level}</span><span>{line.text}</span></div>
          {/each}
        </div>
      </section>
    </div>
  {:else}
    <div style="display:grid;grid-template-rows:auto auto minmax(0,1fr);gap:8px;min-height:0;min-width:0">
      <section class="panel" data-panel="image" data-image={image?.state ?? "none"}>
        <div class="ph">
          <h2>Image</h2><span class="grow"></span><span class="chip neu">first-flash image</span>
          <!-- Always in its place: it cannot be pressed while a flash is running. -->
          <button class="btn sm" class:pri={app.ready && !active && image?.state !== "ready"} disabled={!app.ready || active || !!busy} onclick={() => ask("flash.pick_image")}><Icon name="folder" />{image ? "Choose another…" : "Choose image…"}</button>
        </div>
        <div class="pb">
          <!-- The same four rows in every state, so the panels below never move. A refused file's
               reason takes the place of the three rows that have nothing to say about it. -->
          <dl class="kv" style="grid-template-rows:repeat(4,auto)">
            <dt style="grid-area:1/1">File</dt>
            <dd style="grid-area:1/2" data-file>
              {#if !app.ready}
                <div class="ph-skel" style="width:40%;margin-top:3px"></div>
                <div class="faint" style="font-size:10.5px;visibility:hidden" aria-hidden="true">·</div>
              {:else if image}
                <div class="ell" data-file-name>{image.file}</div>
                <div class="faint ell" style="font-size:10.5px" data-file-folder>{folder(image.path)}</div>
              {:else}
                <div data-file-name>none chosen yet</div>
                <div class="faint" style="font-size:10.5px;visibility:hidden" aria-hidden="true">·</div>
              {/if}
            </dd>
            {#if image?.state === "refused"}
              <dt style="grid-area:2/1;visibility:hidden">Size</dt>
              <dt style="grid-area:3/1;visibility:hidden">Built for</dt>
              <dt style="grid-area:4/1;visibility:hidden">Signature</dt>
              <dd class="note err" style="grid-area:2/1/5/-1;white-space:normal;overflow:hidden" data-refused>{image.words}</dd>
            {:else}
              <dt style="grid-area:2/1">Size</dt>
              <dd style="grid-area:2/2">
                {#if image?.state === "ready"}{size(image.bytes)} {compressed(image.file) ? "compressed" : "file"}, {size(image.raw_bytes)} written{:else if image}{size(image.bytes)}{image.state === "reading" ? " · reading" : ""}{:else}·{/if}
              </dd>
              <dt style="grid-area:3/1">Built for</dt><dd style="grid-area:3/2" data-built-for>{image?.state === "ready" ? `${image.board}${image.slots.length ? ` · ${image.slots.length === 1 ? "slot" : "slots"} ${image.slots.join(", ")}` : ""}` : "·"}</dd>
              <dt style="grid-area:4/1">Signature</dt><dd style="grid-area:4/2">{signatureWords(image, settings()?.security ?? false)}</dd>
            {/if}
          </dl>
        </div>
      </section>
      <section class="panel" data-panel="board">
        <div class="ph">
          <h2>Board</h2><span class="grow"></span>
          {#if !app.ready}
            <span class="chip info"><span class="dot info"></span>Scanning</span>
          {:else if board}
            <span class="chip acc"><span class="dot acc"></span>found in boot ROM</span>
          {:else if away}
            <span class="chip info"><span class="dot info"></span>being flashed</span>
          {:else}
            <span class="chip info"><span class="dot spin"></span>Looking on USB</span>
          {/if}
        </div>
        {#if !app.ready}
          <div class="pb"><Skel rows={4} row="" style="height:18px;display:flex;align-items:center" /><div class="note" style="margin-top:8px;visibility:hidden">·</div></div>
        {:else if board || away}
          <div class="pb" data-board={board ? "found" : "away"}>
            <dl class="kv">
              <dt>Found on</dt><dd>USB {port}{board ? ` · boot ID ${board.identity.attributes["usb-id"] ?? board.identity.attributes["usb"] ?? "not reported"}` : ""}</dd>
              <dt>Family</dt><dd>{rom?.label ?? board?.identity.model ?? run?.family ?? "boot ROM"}{board ? "" : " · left its boot ROM for the flash"}</dd>
              <dt>Loader</dt><dd style="white-space:normal;overflow-wrap:anywhere" data-loader>{rom?.loader ?? "none in this build for this family"}</dd>
              <dt>Flasher image</dt><dd style="white-space:normal;overflow-wrap:anywhere" data-flasher>{rom?.flasher ?? "none in this build for this family"}</dd>
            </dl>
            <div class="note" class:warn={rom !== undefined && !rom.flasher} class:ok={booted} style="margin-top:8px" data-note="limit">
              {#if booted && flow?.end?.end === "booted"}
                Flashed: {flow.end.words}.
              {:else if rom && !rom.flasher}
                This build sends the loader and stops at the flasher: it has no storage gadget or flasher image for this family. Nothing is written to the board.
              {:else}
                {rom?.note ?? "The flash starts the board's storage gadget, writes the image and reads all of it back, then restarts the board and waits for it to run the new slot."}
              {/if}
            </div>
          </div>
        {:else if roms.length > 1}
          <div class="pb flush tbl">
            {#each roms as candidate (candidate.id)}
              <div class="tr link" role="button" tabindex="0" data-choose={candidate.id} style="grid-template-columns:minmax(0,1fr) 150px;min-height:26px" onclick={() => go("flash", candidate.id)} onkeydown={(e) => e.key === "Enter" && go("flash", candidate.id)}>
                <div><b>{nameOf(candidate)}</b> <span class="faint">USB {candidate.identity.address}</span></div>
                <div><span class="chip acc"><span class="dot acc"></span>Boot ROM, waiting</span></div>
              </div>
            {/each}
          </div>
        {:else}
          <!-- The same rows as for a board that was found, so the panel keeps its height and the log below does not move. -->
          <div class="pb" data-board="none">
            <dl class="kv">
              <dt>Found on</dt><dd class="faint">·</dd>
              <dt>Family</dt><dd class="faint">·</dd>
              <dt>Loader</dt><dd class="faint">·</dd>
              <dt>Flasher image</dt><dd class="faint">·</dd>
            </dl>
            <div class="note" style="margin-top:8px">
              No board is in its boot ROM. Plug one in over USB with its boot button held; it shows up here as soon as it does, and Atlas keeps looking.
            </div>
          </div>
        {/if}
      </section>
      <section class="panel" data-panel="sent">
        <div class="ph"><h2>Log</h2><span class="grow"></span><span class="kicker">this flash only</span></div>
        <div class="pb" style="display:flex;flex-direction:column;gap:8px">
          {#if flow?.loaded || flow?.written}
            <dl class="kv">
              {#each flow?.loaded?.facts ?? [] as [label, value] (label)}
                <dt>{label}</dt><dd>{value}</dd>
              {/each}
              {#if flow?.written}
                <dt>Written</dt><dd style="white-space:normal;overflow-wrap:anywhere" data-written>{size(flow.written.written)}, read back whole · {flow.written.signature}</dd>
              {/if}
            </dl>
          {/if}
          {#if run}
            <div class="lines" style="flex:1;min-height:0">
              {#each lines as line, index (index)}
                <div class="ln"><span class="t">{clock(line.at_ms)}</span><span class="lv-{line.level}">{line.level}</span><span>{line.text}</span></div>
              {/each}
            </div>
          {:else if app.ready}
            <div class="faint" style="font-size:11px">Nothing has been sent yet.</div>
          {:else}
            <Skel rows={2} row="" style="height:17px;display:flex;align-items:center" />
          {/if}
        </div>
      </section>
    </div>
  {/if}
</Page>
