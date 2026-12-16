<script lang="ts">
  import { size } from "../ui/format";
  import { currentStep, elapsed, percent, phaseNames, statusTitle, steps } from "./boot";
  import type { FlashRun } from "./types";

  let { run, now, busy, ask }: {
    run: FlashRun;
    now: number;
    busy: boolean;
    ask: (name: string, args?: unknown) => Promise<void>;
  } = $props();

  const flow = $derived(run.flow);
  const step = $derived(currentStep(run));
  const active = $derived(run.status === "running" || run.status === "queued");
  const waiting = $derived(active && step && "error" in step ? step : null);
  const startup = $derived(active && (step?.key === "loader" || step?.key === "flasher"));
  const restart = $derived(startup && step?.key === "flasher" && step.state !== "refused" && run.bootloader_on_port);
  const recover = $derived(startup && !restart && (waiting?.state === "retrying" || step?.state === "running")
    && run.usb_recovery_after_ms != null && now - run.flow_started_ms >= run.usb_recovery_after_ms
    && flow?.steps.some((s) => s.key === "write" && s.state === "pending"));
  const progress = $derived(active && step?.key === "write" && step.state === "running" ? step.progress : undefined);
  const written = $derived(flow?.written);
  const boot = $derived(step?.key === "boot" && !!written);
  const problem = $derived(waiting?.error || run.error || (flow?.end?.end === "refused" ? flow.end.words : ""));
  const phases = ["receiving", "writing", "verifying"] as const;
  const index = $derived(steps.findIndex((s) => s.key === step?.key));
  const retryAt = $derived(waiting?.state === "retrying" ? run.flow_started_ms + waiting.retry_at_ms : 0);
</script>

<div class="ph">
  <h2>Flash status</h2>
  <span class="grow"></span>
  <span class="muted mono" data-flash-time>{elapsed((run.ended_ms ?? now) - run.started_ms)} elapsed</span>
</div>
<div class="pb status" data-flash-status={run.status}>
  <div role="status" aria-live="polite">
    <div class="up muted">
      {#if index >= 0}Step {index + 1} of {steps.length} · {steps[index]?.name}{:else}{run.name}{/if}
      {#if active && step && "attempt" in step && step.attempt > 1} · Attempt {step.attempt}{/if}
    </div>
    <h3 data-flash-title>{statusTitle(run, step)}</h3>
    {#if run.status === "booted" && flow?.end?.end === "booted"}
      <p class="ok-fg">{flow.end.words}</p>
      {#if run.new_identity}
        <div class="note warn" data-installed-identity>
          The new installation on USB {run.port} has a different device key. Check the target and key before reconnecting.
          <p class="mono">{run.new_identity}</p>
          <button class="btn sm" disabled={busy} onclick={() => ask("flash.connect_installation", { job: run.job, fingerprint: run.new_identity })}>
            Trust this installation and connect
          </button>
        </div>
      {/if}
    {:else if startup}
      <p data-startup>
        {#if restart}
          A bootloader is back on USB {run.port}.
          {waiting?.state === "stopped" ? "Restart the flasher to check the board again." : "Atlas will check the board again before continuing."}
        {:else if waiting?.state === "refused"}
          Check {run.device} on USB {run.port} before retrying.
        {:else if waiting?.state === "stopped"}
          Automatic retries are paused for {run.device} on USB {run.port}.
        {:else if recover}
          Waiting for {run.device} to reconnect on USB {run.port}.
        {:else if step?.key === "loader" && waiting}
          Waiting for the bootloader or temporary flasher on USB {run.port}.
        {:else if step?.key === "loader"}
          Loading the temporary flasher into memory on USB {run.port}. Keep the board powered and connected.
        {:else}
          Waiting for the temporary flasher on USB {run.port} to identify {run.device}.
        {/if}
      </p>
      {#if recover}
        <p class="note warn" data-usb-recovery>
          USB startup is taking longer than expected. If it stays stuck, cancel this flash first.
          Disconnect USB and any external power from {run.device} only. If it supports USB power,
          try booting on USB {run.port} with DC disconnected. Leave the other devices connected.
        </p>
      {/if}
      <p class="muted" data-image-pending>OS image transfer has not started.</p>
    {:else if boot && active}
      <p data-boot-wait>
        {#if run.bootloader_on_port}
          A device on USB {run.port} is in bootloader mode. Check the boot setting on {run.device}.
          Waiting for it to report slot {flow?.image.slot}.
        {:else}
          Waiting for {run.device} to report slot {flow?.image.slot}. The USB connection may disappear during restart.
        {/if}
        {#if waiting?.state === "stopped" || waiting?.state === "refused"}
          Checking is paused. Retrying this step only checks the boot.
        {:else}
          Atlas will keep checking without writing the image again.
        {/if}
      </p>
    {:else if active && step?.state === "running" && !progress}
      <p>{step.key === "write" ? "Waiting for the board to accept the image." : step.detail}</p>
    {:else if run.status === "cancelled"}
      <p>{written ? "The write was verified. The running slot was not confirmed." : "Atlas stopped the job. Check the board before trying again."}</p>
    {/if}
  </div>

  {#if progress || written}
    <div class="measure">
      {#if written}
        <strong>Write verified</strong>
        <div data-verified>{size(written.written)} written · {size(written.verified)} read back and checked</div>
        <div class="muted">Signature · {written.signature}</div>
      {:else if progress}
        {#each phases as phase}
          {#if phase !== "receiving" || progress.phase === phase}
            {@const current = progress.phase === phase}
            {@const done = phase === "writing" && progress.phase === "verifying"}
            {@const pct = current ? percent(progress) : null}
            <div class="phase" class:done>
              <div class="metrics">
                <span class:muted={!current}>{phaseNames[phase]}</span>
                {#if done}
                  <strong>Complete</strong>
                {:else if current}
                  <span class="mono">
                    {progress.total > 0 ? size(progress.done) + " of " + size(progress.total) : size(progress.done)}
                    {#if pct !== null}<b> · {pct}%</b>{/if}
                  </span>
                {:else}
                  <span class="muted">Pending</span>
                {/if}
              </div>
              {#if pct !== null}
                <div class="meter" role="progressbar" aria-label={phaseNames[phase]} aria-valuenow={pct}
                  aria-valuemin="0" aria-valuemax="100" data-phase={phase}>
                  <div style:width={pct + "%"}></div>
                </div>
              {:else}
                <div class="meter" aria-hidden="true"></div>
              {/if}
            </div>
          {/if}
        {/each}
      {/if}
    </div>
  {/if}

  {#if problem && !restart}
    <div class={waiting?.state === "retrying" ? (startup && run.usb_recovery_after_ms != null ? "muted" : "note warn") : "note err"} data-flash-error>{problem}</div>
  {/if}
  {#if waiting}
    <div class="controls">
      {#if restart}
        <button class="btn sm pri" disabled={busy} onclick={() => ask("flash.retry", { restart_loader: true })}>Restart flasher</button>
      {:else}
        <button class="btn sm pri" disabled={busy} onclick={() => ask("flash.retry")}>{waiting.state === "stopped" ? "Resume" : "Retry now"}</button>
      {/if}
      {#if waiting.state === "retrying"}
        <button class="btn sm" disabled={busy} onclick={() => ask("flash.stop")}>Pause retries</button>
        <span class="muted mono" data-retry-time>{retryAt > now ? "Retry in " + Math.ceil((retryAt - now) / 1000) + " s" : "Retry due"}</span>
      {/if}
    </div>
  {/if}
  <dl>
    <dt>Target</dt><dd class="mono">{run.device} · USB {run.port}</dd>
    {#if flow}
      <dt>Image</dt><dd title={flow.image.file}>{flow.image.file.split(/[\\/]/).pop()}</dd>
      <dt>Slot</dt><dd class="mono">{flow.image.slot}</dd>
    {/if}
    {#if active}
      <dt>Last change</dt><dd class="mono">{elapsed(now - run.changed_ms)} ago</dd>
    {/if}
  </dl>
</div>

<style>
  .status { overflow-y: auto; overflow-wrap: anywhere; padding: 16px; }
  .status > * + * { margin-top: 14px; }
  h3 { font-size: 18px; line-height: 1.3; margin: 5px 0 0; }
  p { margin: 6px 0 0; color: var(--fg-muted); font-size: 12px; line-height: 1.55; }
  .measure { display: grid; gap: 6px; font-size: 12px; }
  .measure strong { color: var(--ok-fg); }
  .metrics, .controls { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .metrics { justify-content: space-between; }
  .phase { display: grid; gap: 6px; padding: 4px 0; }
  .phase.done .meter { background: var(--ok); }
  .meter { height: 7px; border-radius: var(--r); background: var(--hairline); overflow: hidden; }
  .meter > div { height: 100%; background: var(--accent); }
  dl { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 7px 16px; border-top: 1px solid var(--hairline); padding-top: 12px; font-size: 12px; }
  dt { color: var(--fg-muted); }
  dd { margin: 0; }
</style>
