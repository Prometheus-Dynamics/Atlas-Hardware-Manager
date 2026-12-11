<script lang="ts">
  // A board's add-ons (HeliOS docs/addons.md section 9). The left list is the board's installed add-ons, each named
  // by itself, and is the one switcher; Install adds one from a file. The right is the chosen add-on's entry: first
  // the part Atlas draws alike for every add-on, from `addon.list`, `addon.describe` and `addon.settings.get` (its
  // state and why, versions, interfaces, claims, settings, and enable, disable, update, rollback, remove, logs), then
  // what the add-on defines: its described page (AddonPage), its own UI in a frame with Open in browser, or nothing.
  // Atlas names no add-on: everything here is read from the board.
  import { untrack } from "svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import { breadcrumb, logUiError, topic } from "../stores/app.svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import AddonIcon, { type IconRef } from "./AddonIcon.svelte";
  import AddonPage from "./AddonPage.svelte";
  import type { BoardCamera } from "./types";
  import { styxCameraId, styxListEntries } from "../vision/cameraStream";

  type Interface = { name: string; range: string; offered?: string | null; met: boolean };
  type Claim = { name: string; kind: string; value?: unknown; met: boolean; holder?: string | null };
  type Item = {
    name: string;
    title?: string;
    version: string;
    previous?: string | null;
    summary?: string | null;
    state: string;
    why?: string | null;
    page?: string;
    url?: string | null;
    page_sha256?: string | null;
    interfaces?: Interface[];
    claims?: Claim[];
    warnings?: string[];
    icon?: IconRef;
    icon_dark?: IconRef;
    /** Who signed it: null where no key the board trusts did, absent on a board that does not say. */
    signed_by?: string | null;
    /** The account its program runs as; none: it runs no program. */
    account?: string | null;
    /** The cameras it was given, by Styx's id; absent on a board that gives none. */
    cameras?: string[];
  };
  type Decl = { name: string; args: { name: string; type: string; default?: unknown }[]; ok: string; policy: string };
  type Described = { name: string; page_kind: string; page?: Record<string, unknown> | null; page_sha256?: string | null; calls?: Decl[]; url?: string | null };
  type Declared = {
    key: string;
    type: string;
    default: unknown;
    min?: number;
    max?: number;
    step?: number;
    choices?: string[];
    label: string;
    help?: string;
    restart?: boolean;
  };
  type Setting = { declared: Declared; value?: unknown };
  /** `title` and `version` are the package's own, once it was read. */
  type Progress = { phase: string; sent: number; total: number; title?: string; version?: string };

  let {
    boardId,
    online,
    cameras = [],
    host = null,
  }: { boardId: string; online: boolean; cameras?: BoardCamera[]; host?: string | null } = $props();

  const STATE_WORDS: Record<string, string> = {
    running: "Running",
    starting: "Starting",
    starting_late: "Starting late",
    stopped: "Stopped",
    failed: "Failed",
    needs_update: "Needs an update for this HeliOS",
  };
  const STATE_TONE: Record<string, string> = {
    running: "ok",
    starting: "info",
    starting_late: "warn",
    stopped: "off",
    failed: "err",
    needs_update: "warn",
  };

  let list = $state<Item[] | null>(null);
  let listError = $state("");
  let chosen = $state("");
  let described = $state<Record<string, Described>>({});
  let settings = $state<Record<string, Setting[]>>({});
  /** The board's words for the last action, at the entry (or the list, for an install). */
  let said = $state<{ tone: "ok" | "err" | "info"; text: string; where: string } | null>(null);
  let busy = $state("");
  let confirmRemove = $state(false);
  /** The add-on's own page that has loaded: until then its frame, white while empty, is not drawn. */
  let frameShown = $state("");
  let logs = $state<string | null>(null);
  let settingError = $state<Record<string, string>>({});
  let claimError = $state<Record<string, string>>({});

  const item = $derived(list?.find((i) => i.name === chosen) ?? null);
  /** The add-on's own page. On the board's web page, `host` is where that came from: this computer may not resolve the
   *  board's .local name. */
  const url = $derived.by(() => {
    const at = item?.url && URL.canParse(item.url) ? new URL(item.url) : null;
    if (!at || !host || !at.hostname.endsWith(".local")) return item?.url;
    at.hostname = host;
    return at.href;
  });
  const entry = $derived(item ? described[item.name] : undefined);
  const progress = $derived(topic<Progress>(`addon_install:${boardId}`));
  /** What the last install left there: not this one's. */
  let before = $state.raw<Progress | undefined>(undefined);
  /** The install under way, until the board's answer to it is here. */
  const installing = $derived(busy === "install" && progress !== before ? progress : null);
  function stage(p: Progress): string {
    const what = p.title ? `${p.title} ${p.version ?? ""}` : "the package";
    if (p.phase === "sending") return `Sending ${what}: ${Math.round((p.sent / Math.max(1, p.total)) * 100)}%`;
    return p.title ? `Installing ${what}` : `Checking ${what}`;
  }

  async function loadList() {
    try {
      const got = await call<Item[]>("board.addon.list", { id: boardId });
      if (!Array.isArray(got)) {
        list = null;
        listError = "The board's add-on list was not reported.";
        return;
      }
      list = got;
      listError = "";
      if (!list.some((i) => i.name === chosen)) chosen = list[0]?.name ?? "";
    } catch (e) {
      listError = e instanceof Error ? e.message : String(e);
      logUiError("board.addon.list", e);
    }
  }

  async function loadEntry(name: string, digest: string | null | undefined) {
    const have = described[name];
    if (!have || have.page_sha256 !== (digest ?? null)) {
      try {
        const got = await call<Described>("board.addon.describe", { id: boardId, name });
        described = { ...described, [name]: got };
      } catch (e) {
        logUiError("board.addon.describe", e);
      }
    }
    try {
      const got = await call<{ settings: Setting[] }>("board.addon.settings.get", { id: boardId, name });
      settings = { ...settings, [name]: got.settings ?? [] };
    } catch (e) {
      logUiError("board.addon.settings.get", e);
    }
  }

  // The list: read when the view opens and after each change made here; between, the board's `addons` topic gives
  // each new list as it changes, also one nobody here asked for (an add-on that stopped or failed by itself).
  $effect(() => {
    if (!online) return;
    void boardId;
    untrack(() => void loadList());
  });
  const listSaid = $derived(topic<Item[]>(`addons:${boardId}`));
  $effect(() => {
    const now = listSaid;
    if (!Array.isArray(now)) return;
    untrack(() => {
      list = now;
      if (!now.some((i) => i.name === chosen)) chosen = now[0]?.name ?? "";
    });
  });
  // On a board's own page that topic is `addons`, its own board's, and the list is read again as it changes.
  $effect(() => {
    if (IS_WEB_MODE && topic("addons") && online) untrack(() => void loadList());
  });

  $effect(() => {
    const current = item;
    if (!current || !online) return;
    const name = current.name;
    const digest = current.page_sha256;
    untrack(() => void loadEntry(name, digest));
  });

  function choose(name: string) {
    chosen = name;
    confirmRemove = false;
    frameShown = "";
    logs = null;
    said = null;
    settingError = {};
    claimError = {};
    cameraError = {};
  }

  async function act(what: string, run: () => Promise<unknown>, done: string) {
    busy = what;
    said = null;
    breadcrumb(`add-on ${what}${item ? ` ${item.name}` : ""}`);
    try {
      await run();
      if (done) said = { tone: "ok", text: done, where: "entry" };
    } catch (e) {
      said = { tone: "err", text: e instanceof Error ? e.message : String(e), where: what === "install" ? "list" : "entry" };
      logUiError(`board.addon.${what}`, e);
    } finally {
      busy = "";
      await loadList();
    }
  }

  async function install() {
    before = progress;
    busy = "install";
    said = null;
    breadcrumb("add-on install");
    try {
      const got = await call<{ chosen: boolean; name?: string; title?: string; version?: string; installed?: Item }>("board.addon.install", {
        id: boardId,
      });
      if (got.chosen && got.name) {
        chosen = got.name;
        const why = got.installed?.why ? `: ${got.installed.why}` : "";
        said = { tone: "ok", text: `Installed ${got.title || got.name} ${got.version ?? ""}${why}`, where: "list" };
      }
    } catch (e) {
      said = { tone: "err", text: e instanceof Error ? e.message : String(e), where: "list" };
      logUiError("board.addon.install", e);
    } finally {
      busy = "";
      await loadList();
    }
  }

  const onBoard = (name: string, args: Record<string, unknown> = {}) => (callName: string) =>
    call(callName, { id: boardId, name, ...args });

  async function setSetting(name: string, key: string, value: unknown) {
    const { [key]: _gone, ...rest } = settingError;
    settingError = rest;
    try {
      const got = await call<{ settings: Setting[] }>("board.addon.settings.set", {
        id: boardId,
        name,
        values: { [key]: value },
      });
      settings = { ...settings, [name]: got.settings ?? [] };
    } catch (e) {
      settingError = { ...settingError, [key]: e instanceof Error ? e.message : String(e) };
      logUiError("board.addon.settings.set", e);
    }
  }

  async function setClaim(name: string, claim: Claim, value: unknown, take = false) {
    const { [claim.name]: _gone, ...rest } = claimError;
    claimError = rest;
    try {
      await call("board.addon.claims.set", { id: boardId, name, claim: claim.name, value, take });
    } catch (e) {
      claimError = { ...claimError, [claim.name]: e instanceof Error ? e.message : String(e) };
      logUiError("board.addon.claims.set", e);
    } finally {
      await loadList();
    }
  }

  // ── Cameras: which add-on was given each (`addon.list`), and who Styx says holds it now (`styx.list` `claimed_by`) ──
  /** Who holds each camera, by Styx's id: null where nobody does, undefined where Styx does not say. */
  let holders = $state<Record<string, string | null | undefined> | null>(null);
  let camerasError = $state("");
  let cameraBusy = $state("");
  let cameraError = $state<Record<string, string>>({});
  const takesCameras = $derived(Array.isArray(item?.cameras) && !!item?.account);
  /** The board's cameras, and any the add-on was given that is not there now. */
  const cameraIds = $derived([
    ...new Set([...Object.keys(holders ?? {}), ...(holders === null ? [] : (item?.cameras ?? []))]),
  ]);
  const cameraName = (id: string) => cameras.find((c) => styxCameraId(c) === id)?.name ?? id;
  const titleOf = (name: string) => list?.find((i) => i.name === name)?.title || name;
  function heldBy(id: string): string {
    const by = holders?.[id];
    if (by) return titleOf(by);
    const given = list?.find((i) => i.cameras?.includes(id));
    if (given) return `Given to ${given.title || given.name}, not held`;
    return by === null ? "No one" : "—";
  }

  async function readCameras() {
    const bid = boardId;
    try {
      const said = JSON.parse(await call<string>("board.action", { id: bid, action: "styx.list" }));
      if (bid !== boardId) return;
      holders = Object.fromEntries(
        styxListEntries(said).map((c) => [String(c.id), c.claimed_by as string | null | undefined]),
      );
      camerasError = "";
    } catch (e) {
      if (bid !== boardId) return;
      holders = null;
      const words = e instanceof Error ? e.message : String(e);
      // Orion's word for a resource nobody on the board provides.
      const why = words === "not found" ? "Styx is not running on this board." : words;
      // Asked each second: said once in the log.
      if (why !== camerasError) logUiError("styx.list", e);
      camerasError = why;
    }
  }

  $effect(() => {
    if (!online || !takesCameras) return;
    void boardId;
    let timer = 0;
    let shown = true;
    const read = async () => {
      await readCameras();
      if (shown) timer = window.setTimeout(read, 1000);
    };
    untrack(() => void read());
    return () => {
      shown = false;
      clearTimeout(timer);
      holders = null;
      camerasError = "";
    };
  });

  async function setCamera(addon: Item, id: string, give: boolean) {
    const { [id]: _gone, ...rest } = cameraError;
    cameraError = rest;
    cameraBusy = id;
    const others = (addon.cameras ?? []).filter((c) => c !== id);
    breadcrumb(`add-on ${addon.name}: ${give ? "give" : "take back"} ${id}`);
    try {
      await call("board.addon.cameras.set", { id: boardId, name: addon.name, cameras: give ? [...others, id] : others });
    } catch (e) {
      cameraError = { ...cameraError, [id]: e instanceof Error ? e.message : String(e) };
      logUiError("board.addon.cameras.set", e);
    } finally {
      await loadList();
      cameraBusy = "";
    }
  }

  async function showLogs(name: string) {
    if (logs !== null) {
      logs = null;
      return;
    }
    try {
      const got = await call<{ text?: string }>("board.addon.logs", { id: boardId, name, lines: 200 });
      logs = typeof got.text === "string" ? got.text : "Not reported.";
    } catch (e) {
      logs = e instanceof Error ? e.message : String(e);
      logUiError("board.addon.logs", e);
    }
  }

  /** The setting's value as the add-on reported it; null (not reported) is not its declared default. */
  const valueOf = (s: Setting): unknown => (s.value === undefined ? null : s.value);
  const show = (v: unknown) => (v === null || v === undefined || v === "" ? "—" : String(v));
</script>

<div class="aw" data-panel="addons">
  <section class="panel aw-list">
    <div class="ph">
      <h2>Add-ons</h2>
      <span class="grow"></span>
      <button type="button" class="btn sm" data-addon-install disabled={!online || busy !== ""} onclick={install}>
        <Icon name="upload" />Install…
      </button>
    </div>
    <div class="aw-said" data-addon-install-said={said?.where === "list" ? said.tone : ""}>
      {#if installing}
        <Notice
          tone="info"
          spinning
          dismissible={false}
          text={stage(installing)}
        />
      {:else if said?.where === "list"}
        <Notice tone={said.tone} text={said.text} ondismiss={() => (said = null)} />
      {/if}
    </div>
    <div class="tbl aw-rows" role="listbox" aria-label="Installed add-ons">
      {#if listError}
        <Notice tone="err" text={listError} dismissible={false} />
      {:else if list && list.length === 0}
        <div class="aw-empty">No add-ons on this board.</div>
      {/if}
      {#each list ?? [] as a (a.name)}
        <button
          type="button"
          role="option"
          aria-selected={a.name === chosen}
          class="tr aw-row"
          class:sel={a.name === chosen}
          data-addon={a.name}
          onclick={() => choose(a.name)}
        >
          <AddonIcon {boardId} addon={a} size={28} />
          <span class="aw-name"><b>{a.title || a.name}</b><span class="sub2 mono">{a.version}</span></span>
          <span class="chip {online ? (STATE_TONE[a.state] ?? 'off') : 'off'}" data-addon-state={a.state}>{!online ? "—" : a.state === "needs_update" ? "Needs update" : (STATE_WORDS[a.state] ?? a.state)}</span>
        </button>
      {/each}
    </div>
  </section>

  <section class="panel aw-entry" data-addon-entry={item?.name ?? ""}>
    {#if item}
      <div class="ph">
        <AddonIcon {boardId} addon={item} size={20} />
        <h2>{item.title || item.name}</h2>
        <span class="chip {online ? (STATE_TONE[item.state] ?? 'off') : 'off'}" data-addon-entry-state={item.state}>{!online ? "—" : (STATE_WORDS[item.state] ?? item.state)}</span>
        <span class="grow"></span>
        <div class="aw-actions">
          {#if confirmRemove}
            <span class="aw-confirm" data-addon-remove-confirm>
              <span>Remove {item.title || item.name}?</span>
              <button
                type="button"
                class="btn sm danger"
                data-addon-remove-yes
                disabled={busy !== ""}
                onclick={() => {
                  confirmRemove = false;
                  void act("remove", () => onBoard(item.name, { keep_state: true })("board.addon.remove"), "");
                }}>Remove</button
              >
              <button
                type="button"
                class="btn sm danger"
                data-addon-remove-data
                disabled={busy !== ""}
                onclick={() => {
                  confirmRemove = false;
                  void act("remove", () => onBoard(item.name, { keep_state: false })("board.addon.remove"), "");
                }}>Remove with its data</button
              >
              <button type="button" class="btn sm quiet" data-addon-remove-no onclick={() => (confirmRemove = false)}>Cancel</button>
            </span>
          {:else}
            {#if item.state === "starting_late"}
              <button
                type="button"
                class="btn sm"
                data-addon-start
                disabled={!online || busy !== ""}
                onclick={() => act("enable", () => onBoard(item.name)("board.addon.enable"), "")}>Start</button
              >
            {/if}
            {#if item.state === "stopped" && !item.why}
              <button
                type="button"
                class="btn sm"
                data-addon-enable
                disabled={!online || busy !== ""}
                onclick={() => act("enable", () => onBoard(item.name)("board.addon.enable"), "")}>Enable</button
              >
            {:else}
              <button
                type="button"
                class="btn sm"
                data-addon-disable
                disabled={!online || busy !== "" || item.state === "needs_update"}
                onclick={() => act("disable", () => onBoard(item.name)("board.addon.disable"), "")}>Disable</button
              >
            {/if}
            <button type="button" class="btn sm" data-addon-update disabled={!online || busy !== ""} onclick={install}>Update…</button>
            <button
              type="button"
              class="btn sm"
              data-addon-rollback
              disabled={!online || busy !== "" || !item.previous}
              title={item.previous ? `Back to ${item.previous}` : "No previous version is kept"}
              onclick={() => act("rollback", () => onBoard(item.name)("board.addon.rollback"), "")}>Rollback</button
            >
            <button type="button" class="btn sm" class:press={logs !== null} data-addon-logs disabled={!online} onclick={() => showLogs(item.name)}>Logs</button>
            <button type="button" class="btn sm danger" data-addon-remove disabled={!online || busy !== ""} onclick={() => (confirmRemove = true)}>Remove</button>
          {/if}
        </div>
      </div>
      <div class="aw-body">
        {#if said?.where === "entry"}
          <span data-addon-said={said.tone}><Notice tone={said.tone} text={said.text} ondismiss={() => (said = null)} /></span>
        {/if}
        {#if item.why}
          <span data-addon-why><Notice tone={item.state === "needs_update" || item.state === "failed" || item.state === "starting_late" ? "warn" : "info"} text={item.why} dismissible={false} /></span>
        {/if}
        {#each item.warnings ?? [] as w (w)}
          <Notice tone="warn" text={w} dismissible={false} />
        {/each}
        {#if logs !== null}
          <pre class="aw-logs mono" data-addon-logs-text>{logs || "No lines."}</pre>
        {/if}
        <div class="aw-std">
          <dl class="kv" data-addon-facts>
            <dt>Version</dt><dd class="mono">{item.version}</dd>
            <dt>Previous</dt><dd class="mono">{show(item.previous)}</dd>
            <dt>Signed by</dt>
            <dd data-addon-signer>{item.signed_by === null ? "No key this board trusts" : show(item.signed_by)}</dd>
            {#if item.summary}<dt>About</dt><dd class="aw-about">{item.summary}</dd>{/if}
            {#each item.interfaces ?? [] as i (i.name)}
              <dt>{i.name}</dt>
              <dd class="mono" data-addon-interface={i.name} data-met={i.met}>
                <span class="chip {i.met ? 'ok' : 'warn'}">{i.met ? "met" : "not met"}</span>
                needs {i.range} · {i.offered ? `board has ${i.offered}` : "board has none"}
              </dd>
            {/each}
          </dl>
          {#if (item.claims ?? []).length > 0}
            <div class="tbl aw-claims" data-addon-claims>
              <div class="tr h aw-claim"><span>Claim</span><span>Kind</span><span>Assigned</span><span>Change</span></div>
              {#each item.claims ?? [] as c (c.name)}
                <div class="tr aw-claim" class:warnrow={!c.met} data-addon-claim={c.name}>
                  <span class="mono">{c.name}</span>
                  <span>{c.kind}</span>
                  <span class="mono aw-claim-val" data-addon-claim-value
                    >{#if !c.met && c.holder && (list ?? []).some((a) => a.name === c.holder)}<AddonIcon
                        {boardId}
                        addon={(list ?? []).find((a) => a.name === c.holder)!}
                      />{/if}{c.met ? show(c.value) : c.holder ? `unmet: held by ${c.holder}` : "unmet"}</span
                  >
                  <span class="aw-claim-change">
                    {#if !c.met && c.holder}
                      <button
                        type="button"
                        class="btn sm"
                        data-addon-claim-take
                        disabled={!online}
                        onclick={() => setClaim(item.name, c, null, true)}>Take from {c.holder}</button
                      >
                    {:else if c.kind !== "hardware"}
                      <input
                        class="inp aw-input mono"
                        aria-label={`New value for ${c.name}`}
                        placeholder="New value"
                        disabled={!online}
                        onkeydown={(e) => {
                          if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur();
                        }}
                        onchange={(e) => {
                          const raw = (e.currentTarget as HTMLInputElement).value.trim();
                          if (!raw) return;
                          void setClaim(item.name, c, c.kind === "port" ? Number(raw) : raw);
                          (e.currentTarget as HTMLInputElement).value = "";
                        }}
                      />
                    {/if}
                  </span>
                </div>
                {#if claimError[c.name]}
                  <Notice tone="err" text={claimError[c.name]!} dismissible={false} />
                {/if}
              {/each}
            </div>
          {/if}
          {#if takesCameras}
            <div class="tbl aw-claims" data-addon-cameras>
              <div class="tr h aw-camera"><span>Camera</span><span>Held by</span><span></span></div>
              {#if camerasError}
                <Notice tone="err" text={camerasError} dismissible={false} />
              {:else if holders && cameraIds.length === 0}
                <div class="aw-empty">No cameras on this board.</div>
              {/if}
              {#each cameraIds as id (id)}
                {@const given = (item.cameras ?? []).includes(id)}
                <div class="tr aw-camera" data-addon-camera={id}>
                  <span>{cameraName(id)}</span>
                  <span data-addon-camera-holder>{online ? heldBy(id) : "—"}</span>
                  <span class="aw-claim-change">
                    <button
                      type="button"
                      class="btn sm"
                      data-addon-camera-set={given ? "take" : "give"}
                      disabled={!online || cameraBusy !== ""}
                      onclick={() => setCamera(item, id, !given)}>{given ? "Take back" : `Give to ${item.title || item.name}`}</button
                    >
                  </span>
                </div>
                {#if cameraError[id]}
                  <span data-addon-camera-error><Notice tone="err" text={cameraError[id]!} dismissible={false} /></span>
                {/if}
              {/each}
              {#if cameraIds.length > 0}
                <div class="aw-empty">While an add-on holds a camera, only it can change the camera's settings.</div>
              {/if}
            </div>
          {/if}
          {#if (settings[item.name] ?? []).length > 0}
            <div class="aw-settings" data-addon-settings>
              {#each settings[item.name] ?? [] as s (s.declared.key)}
                {@const d = s.declared}
                {@const v = valueOf(s)}
                <div class="aw-setting" data-addon-setting={d.key}>
                  {#if (d.type === "int" || d.type === "float") && v === null}
                    <span class="aw-lbl" title={d.help ?? ""}>{d.label}</span>
                    <span class="faint mono">Not reported</span>
                  {:else if d.type === "int" || d.type === "float"}
                    <StudioControl
                      label={d.label}
                      help={d.help}
                      value={Number(v)}
                      min={d.min ?? 0}
                      max={d.max ?? Math.max(100, Number(v) * 2)}
                      step={d.step ?? (d.type === "int" ? 1 : 0.1)}
                      decimals={d.type === "int" ? 0 : 1}
                      disabled={!online}
                      onchange={(n) => setSetting(item.name, d.key, d.type === "int" ? Math.round(n) : n)}
                    />
                  {:else}
                    <span class="aw-lbl" title={d.help ?? ""}>{d.label}</span>
                    {#if d.type === "bool" || d.type === "choice"}
                      {@const options = d.type === "bool" ? [false, true] : (d.choices ?? [])}
                      <span class="seg" role="radiogroup" aria-label={d.label}>
                        {#each options as o (String(o))}
                          <button
                            type="button"
                            role="radio"
                            aria-checked={o === v}
                            class:on={o === v}
                            disabled={!online}
                            onclick={() => {
                              if (o !== v) void setSetting(item.name, d.key, o);
                            }}>{d.type === "bool" ? (o ? "On" : "Off") : String(o)}</button
                          >
                        {/each}
                      </span>
                    {:else}
                      <input
                        class="inp aw-input"
                        aria-label={d.label}
                        value={String(v ?? "")}
                        disabled={!online}
                        onkeydown={(e) => {
                          if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur();
                        }}
                        onchange={(e) => setSetting(item.name, d.key, (e.currentTarget as HTMLInputElement).value)}
                      />
                    {/if}
                    {#if d.restart}<span class="sub2">restarts it</span>{/if}
                  {/if}
                  {#if settingError[d.key]}
                    <span class="aw-err" data-addon-setting-error><Notice tone="err" text={settingError[d.key]!} dismissible={false} /></span>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        </div>

        {#if item.page === "described" && entry?.page}
          {#key item.name}
            <AddonPage
              boardId={boardId}
              addon={item.name}
              page={entry.page}
              calls={entry.calls ?? []}
              live={online && item.state === "running"}
            />
          {/key}
          {#if item.state !== "running"}
            <Notice tone="info" text={`${item.title || item.name} is not running: its page is drawn with its controls off.`} dismissible={false} />
          {/if}
        {:else if item.page === "web"}
          <div class="aw-web" data-addon-web>
            <div class="aw-web-bar">
              <span class="mono ell">{url ?? "Not reported"}</span>
              <span class="grow"></span>
              <button
                type="button"
                class="btn sm"
                data-addon-open
                disabled={!url}
                onclick={() => url && call("board.open_url", { id: boardId, url }).catch((e) => logUiError("board.open_url", e))}
              >
                <Icon name="external" />Open in browser
              </button>
            </div>
            {#if url && item.state === "running"}
              <div class="aw-frame">
                {#key url}
                  <iframe
                    class:shown={frameShown === url}
                    title={item.title || item.name}
                    src={url}
                    onload={() => (frameShown = url ?? "")}
                  ></iframe>
                {/key}
              </div>
            {/if}
          </div>
        {/if}
      </div>
    {:else if list}
      <div class="aw-empty">Install an add-on from a file to see it here.</div>
    {/if}
  </section>
</div>

<style>
  .aw {
    display: grid;
    grid-template-columns: 260px minmax(0, 1fr);
    gap: 6px;
    min-height: 0;
    height: 100%;
    min-width: 0;
  }
  .aw .panel {
    border-radius: 2px;
  }
  .aw-list,
  .aw-entry {
    min-height: 0;
  }
  .aw-said {
    padding: 0 6px;
  }
  .aw-said:empty {
    display: none;
  }
  .aw-rows {
    overflow: auto;
    min-height: 0;
  }
  .aw-row {
    grid-template-columns: max-content minmax(0, 1fr) max-content;
    column-gap: 8px;
    width: 100%;
    border: 0;
    border-bottom: 1px solid var(--hairline);
    background: transparent;
    color: inherit;
    text-align: left;
    font: inherit;
    cursor: pointer;
  }
  /* The global `.sel` (a select's look) would give the chosen row a select's height, border and padding. */
  .aw .aw-row,
  .aw .aw-row.sel {
    height: auto;
    min-height: 30px;
    padding: 3px 12px;
    border-radius: 0;
    border: 0;
    border-bottom: 1px solid var(--hairline);
    background-clip: padding-box;
  }
  .aw .aw-row:not(.sel) {
    background: transparent;
  }
  .aw-claim-val {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .aw-name {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.25;
  }
  .aw-name .sub2 {
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .aw-name b {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .aw-empty {
    padding: 10px 12px;
    color: var(--fg-faint);
    font-size: 11.5px;
  }
  .aw-actions {
    display: flex;
    gap: 4px;
    align-items: center;
  }
  .aw-confirm {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    font-size: 11px;
    color: var(--err-fg);
  }
  .aw-body {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    overflow: auto;
    min-height: 0;
    flex: 1;
  }
  .aw-std {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 12px;
    min-width: 0;
  }
  .aw-claims {
    grid-column: span 1;
  }
  .aw-claim {
    grid-template-columns: minmax(0, 1.3fr) 58px minmax(0, 1.1fr) minmax(0, 1.1fr);
    padding: 0 6px;
  }
  .aw-claim > * {
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .aw-camera {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr) minmax(0, 1.2fr);
    padding: 0 6px;
  }
  /* The add-on's name in it may be longer than the column. */
  .aw-camera .btn {
    height: auto;
    min-height: 22px;
    min-width: 0;
    flex-shrink: 1;
    white-space: normal;
    overflow-wrap: anywhere;
    text-align: left;
  }
  .aw-claim-change {
    display: flex;
    align-items: center;
  }
  .aw-settings {
    grid-column: span 2;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 12px;
  }
  .aw-setting {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    flex-wrap: wrap;
  }
  .aw-setting :global(.sc-wrap) {
    flex: 1;
    min-width: 0;
  }
  .aw-lbl {
    width: 130px;
    flex: none;
    color: var(--fg-faint);
    font-size: 11.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .aw-input {
    height: 22px;
    min-width: 0;
    width: 100%;
    max-width: 220px;
    border-radius: 2px;
    font-size: 11.5px;
  }
  .aw-err {
    flex-basis: 100%;
  }
  .aw-logs {
    margin: 0;
    max-height: 140px;
    overflow: auto;
    padding: 6px 8px;
    background: var(--inset);
    border: 1px solid var(--hairline);
    border-radius: 2px;
    font-size: 10.5px;
    white-space: pre-wrap;
  }
  .aw-web {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
    flex: 1;
  }
  .aw-web-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-size: 11.5px;
  }
  .aw-about {
    white-space: normal;
  }
  .aw-frame iframe {
    display: block;
    width: 100%;
    height: 100%;
    border: 0;
    opacity: 0;
  }
  .aw-frame iframe.shown {
    opacity: 1;
  }
  .aw-frame {
    flex: 1;
    min-height: 320px;
    border: 1px solid var(--hairline);
    border-radius: 2px;
    background: var(--inset);
  }
  .grow {
    flex: 1;
  }
  .ell {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
