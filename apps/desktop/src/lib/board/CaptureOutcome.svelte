<script lang="ts">
  // What the board's diagnostics capture did, as the core says it: the step it is at, then each part's outcome from
  // the archive's manifest (a part that timed out or failed is shown so, with the board's words), and where it was
  // saved, or why nothing was.
  import Icon from "../ui/Icon.svelte";
  import { size as bytes } from "../ui/format";
  import { RUNNING, captureSaid, partState, type CaptureSaid } from "./diagnostics";

  let { boardId }: { boardId: string } = $props();

  const said = $derived(captureSaid(boardId));
  let closed = $state<CaptureSaid | undefined>(undefined);
  const shown = $derived(said && said !== closed ? said : undefined);
  const running = $derived(!!shown && RUNNING.includes(shown.phase));
  const tone = $derived(
    !shown ? "neu" : running ? "info" : shown.phase === "saved" ? "ok" : shown.phase === "not-saved" ? "neu" : "err",
  );
  const words = $derived.by(() => {
    const s = shown;
    if (!s) return "";
    switch (s.phase) {
      case "capturing":
        return "Capturing on the board…";
      case "fetching":
        return `Fetching ${s.got == null ? "" : bytes(s.got)}${s.size == null ? "" : `${s.got == null ? "" : " "}of ${bytes(s.size)}`}`.trim();
      case "checking":
        return "Checking every file against the manifest…";
      case "choosing":
        return "Choose where to save the capture";
      case "saved":
        return `Saved ${s.size == null ? "" : `${bytes(s.size)}, `}${s.files == null ? "" : `${s.files} files checked: `}${s.path ?? ""}`;
      case "not-saved":
        return "Not saved: no file was chosen";
      case "refused":
        return `Refused: ${s.error ?? ""}`;
      default:
        return `Failed: ${s.error ?? ""}`;
    }
  });
  const notOk = $derived((shown?.parts ?? []).filter((p) => !p.ok));
</script>

{#if shown}
  <div class="cap" data-capture-outcome data-capture-phase={shown.phase}>
    <div class="cap-head">
      <span class="dot {tone} {running ? 'spin' : ''}"></span>
      <Icon name="bundle" />
      <b>Diagnostics capture</b>
      <span class="cap-words ell" data-capture-words>{words}</span>
      {#if !running}
        <button type="button" class="cap-close" aria-label="Close the capture's outcome" data-capture-close onclick={() => (closed = shown)}>
          <Icon name="x" />
        </button>
      {/if}
    </div>
    {#if shown.parts && shown.parts.length > 0}
      <div class="cap-parts">
        {#each shown.parts as part (part.name)}
          {@const st = partState(part)}
          <span
            class="chip {st === 'ok' ? 'ok' : st === 'timed-out' ? 'warn' : 'err'}"
            data-capture-part={part.name}
            data-capture-part-state={st}
          >
            <span class="dot {st === 'ok' ? 'ok' : st === 'timed-out' ? 'warn' : 'err'}"></span>{part.name}
            <small>{st === "ok" ? (part.truncated ? "cut to its cap" : "kept") : st === "timed-out" ? "timed out" : "failed"}</small>
          </span>
        {/each}
      </div>
      {#each notOk as part (part.name)}
        <div class="cap-why" data-capture-why={part.name}><b>{part.name}</b> {part.error ?? ""}</div>
      {/each}
    {/if}
  </div>
{/if}

<style>
  .cap {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 12px;
    border-top: 1px solid var(--border);
    font-size: 12px;
  }
  .cap-head {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .cap-words {
    flex: 1;
    min-width: 0;
  }
  .cap-close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: inherit;
    cursor: pointer;
  }
  .cap-parts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .cap-parts small {
    margin-left: 4px;
    opacity: 0.8;
  }
  .cap-why {
    color: var(--warn-fg);
    word-break: break-word;
  }
</style>
