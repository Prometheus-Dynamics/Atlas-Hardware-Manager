<script lang="ts">
  // Dedicated Atlas Application Logs viewer (`#/logs`): live tail of Atlas's own log file via
  // `support.logs` with level filtering, search, pause/resume, copy, download, and 1-click
  // Diagnostics Bundle (.zip) export via `support.export_diagnostics`.
  import { onMount } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import { clock, size } from "../ui/format";

  type LogEntry = { ts_ms: number | null; kind: string; text: string };
  type LogsAnswer = { path: string | null; total_lines: number; lines: LogEntry[] };
  type DiagArchive = { path: string; bytes: number; files: { name: string; bytes: number }[] };

  let entries = $state<LogEntry[]>([]);
  let logPath = $state<string | null>(null);
  let totalLines = $state(0);
  let clearedCount = $state(0);
  let paused = $state(false);
  let level = $state<"all" | "err" | "warn" | "crumb">("all");
  let search = $state("");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let loading = $state(false);
  let exporting = $state(false);
  let scrollEl = $state<HTMLDivElement | null>(null);

  function entryTone(kind: string): "err" | "warn" | "info" {
    const k = kind.toUpperCase();
    if (k.includes("FAIL") || k.includes("ERR")) return "err";
    if (k.includes("WARN")) return "warn";
    return "info";
  }

  const visibleEntries = $derived(clearedCount > 0 ? entries.slice(clearedCount) : entries);

  const filtered = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return visibleEntries.filter((e) => {
      const tone = entryTone(e.kind);
      if (level === "err" && tone !== "err") return false;
      if (level === "warn" && tone === "info") return false;
      if (level === "crumb" && !e.kind.toUpperCase().includes("CRUMB")) return false;
      if (q && !e.text.toLowerCase().includes(q) && !e.kind.toLowerCase().includes(q)) return false;
      return true;
    });
  });

  function clearVisible() {
    clearedCount = entries.length;
  }

  async function refresh(resetCleared = false) {
    if (loading) return;
    loading = true;
    try {
      const ans = await call<LogsAnswer>("support.logs", { limit: 600 });
      const next = ans.lines ?? [];
      if (resetCleared || next.length < clearedCount) clearedCount = 0;
      entries = next;
      logPath = ans.path ?? null;
      totalLines = ans.total_lines ?? entries.length;
      if (!paused && scrollEl) {
        const atBottom = scrollEl.scrollHeight - scrollEl.scrollTop - scrollEl.clientHeight < 64;
        if (atBottom) {
          queueMicrotask(() => {
            if (scrollEl) scrollEl.scrollTop = scrollEl.scrollHeight;
          });
        }
      }
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void refresh();
    const timer = setInterval(() => {
      if (!paused && !document.hidden) void refresh();
    }, 2500);
    return () => clearInterval(timer);
  });

  function formatLine(e: LogEntry): string {
    const ts = e.ts_ms ? clock(e.ts_ms) : "—";
    return `${ts} [${e.kind}] ${e.text}`;
  }

  async function copyLogs() {
    try {
      await navigator.clipboard.writeText(filtered.map(formatLine).join("\n"));
      notice = { tone: "ok", text: `Copied ${filtered.length} log lines to clipboard.` };
    } catch {
      notice = { tone: "err", text: "Clipboard unavailable in this environment." };
    }
  }

  function downloadLogs() {
    const blob = new Blob([filtered.map(formatLine).join("\n") + "\n"], { type: "text/plain" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `atlas-app-logs-${Date.now()}.log`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  async function exportZip() {
    if (exporting) return;
    exporting = true;
    try {
      const arch = await call<DiagArchive>("support.export_diagnostics", {});
      notice = {
        tone: "ok",
        text: `Diagnostics bundle (${size(arch.bytes)}, ${arch.files.length} files) saved to ${arch.path}`,
      };
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    } finally {
      exporting = false;
    }
  }

  async function openFolder() {
    try {
      await call("support.open_log_folder");
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }
</script>

<Page title="Atlas Logs" crumb="Tools /" grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);">
  {#snippet chips()}
    <span class="chip neu mono">{filtered.length} / {totalLines} lines</span>
    <span class="chip {paused ? 'warn' : 'ok'}">
      <span class="dot {paused ? 'warn' : 'ok pulse'}"></span>{paused ? "Paused" : "Live tail"}
    </span>
  {/snippet}

  {#snippet actions()}
    <button type="button" class="btn quiet" onclick={() => (paused = !paused)}>
      <Icon name={paused ? "play" : "pause"} />{paused ? "Resume" : "Pause"}
    </button>
    <button type="button" class="btn quiet" onclick={() => void refresh(true)}><Icon name="retry" />Refresh</button>
    <button type="button" class="btn quiet" disabled={visibleEntries.length === 0} onclick={clearVisible}>Clear</button>
    <button type="button" class="btn quiet" disabled={filtered.length === 0} onclick={copyLogs}>Copy</button>
    <button type="button" class="btn quiet" disabled={filtered.length === 0} onclick={downloadLogs}><Icon name="download" />Download</button>
    <button type="button" class="btn pri" disabled={exporting} onclick={exportZip}>
      <Icon name="bundle" />{exporting ? "Exporting…" : "Export Diagnostics (.zip)"}
    </button>
    {#if !IS_WEB_MODE}
      <button type="button" class="btn quiet" onclick={openFolder}><Icon name="folder" />Folder</button>
    {/if}
  {/snippet}

  <section class="panel fill" style="min-height:0;overflow:hidden" data-panel="atlas-logs">
    <div class="ph">
      <h2>Application Event &amp; RPC Log</h2>
      <div class="seg">
        <button type="button" class:on={level === "all"} onclick={() => (level = "all")}>All</button>
        <button type="button" class:on={level === "err"} onclick={() => (level = "err")}>Errors</button>
        <button type="button" class:on={level === "warn"} onclick={() => (level = "warn")}>Warn &amp; Err</button>
        <button type="button" class:on={level === "crumb"} onclick={() => (level = "crumb")}>Activity</button>
      </div>
      <span class="grow"></span>
      <input class="inp" style="width:240px;height:24px" placeholder="Filter logs, RPC calls, devices…" bind:value={search} />
    </div>

    {#if notice}
      <Notice tone={notice.tone} text={notice.text} style="margin:8px 12px 0" ondismiss={() => (notice = null)} />
    {/if}

    {#if logPath}
      <div class="log-path mono faint">Log file: {logPath}</div>
    {/if}

    <div class="pb lines app-log-scroll" bind:this={scrollEl}>
      {#each filtered as entry, idx (`${entry.ts_ms ?? idx}-${idx}`)}
        {@const tone = entryTone(entry.kind)}
        <div class="ln">
          <span class="t">{entry.ts_ms ? clock(entry.ts_ms) : "—"}</span>
          <span class="lv-{tone}">{entry.kind}</span>
          <span>{entry.text}</span>
        </div>
      {:else}
        <div class="empty-box" style="margin:0">
          <div>{search ? `No log lines match "${search}".` : "No Atlas application logs recorded yet."}</div>
        </div>
      {/each}
    </div>
  </section>
</Page>

<style>
  .log-path {
    padding: 5px 12px;
    font-size: 10.5px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex: none;
  }
  .app-log-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: auto;
  }
</style>
