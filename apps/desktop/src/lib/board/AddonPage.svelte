<script lang="ts">
  // The one renderer of an add-on's described page (HeliOS docs/addons.md section 7, `addon-page` v1). The add-on
  // supplies no HTML, script or style: its `page.toml`, as the board's `addon.describe` gives it, is drawn with
  // Atlas's own parts (`.panel`, `.kv`, `.tbl`, `.seg`, `.chip`, `.btn`, StudioControl, select, input, Notice,
  // HelpTip). Every call goes through `board.addon.call`, which sends only a call the page declares, with its
  // declared arguments (crate::contract::check_described). Section 7.4's rules:
  // 1. a part with no `call` is read-only;
  // 2. a part's value is its `field` in its row, else in its section's `read` answer, else from its own `read`; a
  //    `value = "x"` part sets the page variable `x`, which starts at the first option;
  // 3. each declared argument is filled from the part's new value (its `arg`), the row's field, the page variable,
  //    or left to its declared default; a required one still missing shows a notice in the part's place;
  // 4. only `read` calls fill rows, options or reads; a `destructive` call is confirmed in place;
  // 5. after a write the section's reads and the table's rows are read again; a failure shows the board's words at
  //    that part;
  // 6. polling (`every_ms`, at least 500) runs only while the page is shown;
  // 7. an unknown part shows "This part needs a newer Atlas"; unknown fields are ignored; a part naming a call the
  //    page does not declare says so; a page of a newer version draws what it can, with one notice at the top.
  import { untrack } from "svelte";
  import { call } from "../api/client";
  import { logUiError } from "../stores/app.svelte";
  import HelpTip from "../ui/HelpTip.svelte";
  import Notice from "../ui/Notice.svelte";
  import StudioControl from "../ui/StudioControl.svelte";

  type Arg = { name: string; type: string; default?: unknown };
  type Decl = { name: string; args: Arg[]; ok: string; policy: string; summary?: string | null };
  type Part = { kind?: string; [key: string]: unknown };
  type Section = { title?: string; span?: number; read?: string; parts?: Part[] };
  type Row = Record<string, unknown>;
  type Option = { value: unknown; label: string };
  type Got = { value?: unknown; error?: string };

  let {
    boardId,
    addon,
    page,
    calls,
    live,
  }: {
    boardId: string;
    addon: string;
    page: Record<string, unknown>;
    calls: Decl[];
    /** The add-on runs: its calls are answered. Stopped, its controls are drawn off. */
    live: boolean;
  } = $props();

  /** The page format version this renderer draws. */
  const DRAWS = 1;
  const KNOWN = new Set(["kv", "table", "select", "text", "number", "choice", "toggle", "button", "status", "help"]);

  const version = $derived(Number(page["version"] ?? 1));
  const sections = $derived((Array.isArray(page["section"]) ? page["section"] : []) as Section[]);

  /** The page variables (`value = "x"` parts). */
  let vars = $state<Record<string, unknown>>({});
  /** What each read answered, by call and arguments. */
  let got = $state<Record<string, Got>>({});
  /** Bumped after a write: every read is asked again. */
  let epoch = $state(0);
  /** A write's failure, at its part, by part key. */
  let failed = $state<Record<string, string>>({});
  /** The part keys with a write on its way. */
  let sending = $state<Record<string, boolean>>({});
  /** The destructive part waiting for its confirm, by part key. */
  let confirming = $state("");

  const decl = (name: unknown): Decl | undefined =>
    typeof name === "string" ? calls.find((c) => c.name === name) : undefined;

  /** Fills `d`'s arguments (rule 3). */
  function fill(d: Decl, ctx: { arg?: unknown; value?: unknown; row?: Row }): { args: Row } | { missing: string } {
    const args: Row = {};
    for (const a of d.args) {
      if (typeof ctx.arg === "string" && ctx.arg === a.name && "value" in ctx) args[a.name] = ctx.value;
      else if (ctx.row && a.name in ctx.row) args[a.name] = ctx.row[a.name];
      else if (a.name in vars) args[a.name] = vars[a.name];
      else if (a.default === undefined) return { missing: a.name };
    }
    return { args };
  }

  const keyOf = (name: string, args: Row) => `${name}|${JSON.stringify(args)}`;

  /** Every page variable (`value = "x"`) declared by a part on this page. */
  const declaredVars = $derived.by(() => {
    const map = new Map<string, Part>();
    for (const s of sections) {
      for (const p of s.parts ?? []) {
        if (typeof p["value"] === "string" && p["value"] && !map.has(p["value"])) {
          map.set(p["value"], p);
        }
      }
    }
    return map;
  });

  type ReadPlan = { key: string; name: string; args: Row } | { pendingVar: string } | { problem: string };

  /** How a part reads call `name` (rules 3 and 4): its key, a waiting page variable, or why it cannot. */
  function readPlan(name: unknown, row?: Row): ReadPlan {
    const d = decl(name);
    if (!d) return { problem: `This part reads ${String(name)}, which the page does not declare.` };
    if (d.policy !== "read") return { problem: `This part reads through ${d.name}, which is not a read call.` };
    const filled = fill(d, { row });
    if ("missing" in filled) {
      if (declaredVars.has(filled.missing)) return { pendingVar: filled.missing };
      return { problem: `This part needs ${filled.missing}, which nothing on the page gives.` };
    }
    return { key: keyOf(d.name, filled.args), name: d.name, args: filled.args };
  }

  type VarState =
    | { kind: "ready" }
    | { kind: "pending" }
    | { kind: "empty" }
    | { kind: "error"; error: string }
    | { kind: "undeclared" };

  function varProviderState(varName: string): VarState {
    if (!declaredVars.has(varName)) return { kind: "undeclared" };
    if (varName in vars) return { kind: "ready" };
    const provider = declaredVars.get(varName)!;
    const rawOpts = provider["options"];
    if (typeof rawOpts === "string") {
      const plan = readPlan(rawOpts);
      if ("problem" in plan) return { kind: "error", error: plan.problem };
      if ("pendingVar" in plan) return { kind: "pending" };
      const entry = got[plan.key];
      if (!entry) return { kind: "pending" };
      if (entry.error) return { kind: "error", error: entry.error };
      return optionsOf(provider).length === 0 ? { kind: "empty" } : { kind: "pending" };
    }
    if (Array.isArray(rawOpts) && optionsOf(provider).length === 0) return { kind: "empty" };
    return { kind: "pending" };
  }

  /** Every read the page needs now: sections, parts, rows and options (rows' own reads after their rows come). */
  const plans = $derived.by((): ReadPlan[] => {
    const out: ReadPlan[] = [];
    const want = (name: unknown, row?: Row) => {
      if (typeof name === "string") out.push(readPlan(name, row));
    };
    for (const s of sections) {
      if (s.read) want(s.read);
      for (const p of s.parts ?? []) {
        if (!KNOWN.has(p.kind ?? "")) continue;
        if (p.kind === "table") {
          const rows = readPlan(p["rows"]);
          out.push(rows);
          if ("key" in rows) {
            for (const r of rowsOf(got[rows.key])) {
              for (const c of (Array.isArray(p["columns"]) ? p["columns"] : []) as Part[]) {
                if (typeof c["options"] === "string") want(c["options"], r);
              }
            }
          }
          continue;
        }
        if (typeof p["read"] === "string") want(p["read"]);
        if (typeof p["options"] === "string") want(p["options"]);
      }
    }
    return out;
  });

  async function read(plan: { key: string; name: string; args: Row }) {
    try {
      const value = await call("board.addon.call", { id: boardId, addon, call: plan.name, args: plan.args });
      got = { ...got, [plan.key]: { value } };
    } catch (e) {
      got = { ...got, [plan.key]: { error: e instanceof Error ? e.message : String(e) } };
    }
  }

  /** The reads asked in this epoch, so each is asked once until a write or a poll asks it again. */
  let asked = new Set<string>();
  let askedEpoch = -1;
  $effect(() => {
    const now = epoch;
    const list = plans;
    if (!live) return;
    untrack(() => {
      if (askedEpoch !== now) {
        asked = new Set();
        askedEpoch = now;
      }
      for (const plan of list) {
        if (!("key" in plan) || asked.has(plan.key)) continue;
        asked.add(plan.key);
        void read(plan);
      }
    });
  });

  // Polling (rule 6): each `status` part with `every_ms` reads again on its own beat while the page is shown.
  $effect(() => {
    if (!live) return;
    const timers: ReturnType<typeof setInterval>[] = [];
    for (const s of sections) {
      for (const p of s.parts ?? []) {
        if (p.kind !== "status" || typeof p["read"] !== "string") continue;
        const every = Math.max(500, Number(p["every_ms"] ?? 0));
        if (!p["every_ms"]) continue;
        const name = p["read"];
        timers.push(
          setInterval(() => {
            if (document.hidden) return;
            const plan = untrack(() => readPlan(name));
            if ("key" in plan) void read(plan);
          }, every),
        );
      }
    }
    return () => timers.forEach(clearInterval);
  });

  function rowsOf(g: Got | undefined): Row[] {
    return Array.isArray(g?.value) ? (g!.value as Row[]).filter((r) => r && typeof r === "object") : [];
  }

  function optionsOf(p: Part, row?: Row): Option[] {
    const raw = p["options"];
    let list: unknown[] = [];
    if (Array.isArray(raw)) list = raw;
    else if (typeof raw === "string") {
      const plan = readPlan(raw, row);
      if ("key" in plan && Array.isArray(got[plan.key]?.value)) list = got[plan.key]!.value as unknown[];
    }
    const out: Option[] = list.map((o) =>
      o && typeof o === "object"
        ? { value: (o as Row)["value"], label: String((o as Row)["label"] ?? (o as Row)["value"]) }
        : { value: o, label: String(o) },
    );
    if (typeof p["empty"] === "string") out.unshift({ value: null, label: p["empty"] });
    return out;
  }

  // A page variable starts at its first option (rule 2).
  $effect(() => {
    void got;
    const currentVars = untrack(() => vars);
    let next: Record<string, unknown> | null = null;
    for (const s of sections) {
      for (const p of s.parts ?? []) {
        if (typeof p["value"] !== "string") continue;
        const name = p["value"];
        if (name in currentVars) continue;
        const options = untrack(() => optionsOf(p));
        if (options.length > 0) {
          next ??= { ...currentVars };
          next[name] = options[0]!.value;
        }
      }
    }
    if (next) vars = next;
  });

  /** A part's value (rule 2). */
  function valueOf(p: Part, s: Section, row?: Row): unknown {
    if (typeof p["value"] === "string") return vars[p["value"]];
    const field = typeof p["field"] === "string" ? p["field"] : undefined;
    if (row) return field ? row[field] : undefined;
    const source = typeof p["read"] === "string" ? p["read"] : s.read;
    if (!source) return undefined;
    const plan = readPlan(source);
    if (!("key" in plan)) return undefined;
    const answer = got[plan.key]?.value;
    if (!field) return answer;
    return answer && typeof answer === "object" ? (answer as Row)[field] : undefined;
  }

  /** Why a part cannot be drawn as asked, or nothing (rules 3, 4 and 7). */
  function problemOf(p: Part, row?: Row): string {
    if (!KNOWN.has(p.kind ?? "")) return "This part needs a newer Atlas.";
    if (typeof p["call"] === "string") {
      const d = decl(p["call"]);
      if (!d) return `This part names ${p["call"]}, which the page does not declare.`;
      const filled = fill(d, { arg: p["arg"], value: null, row });
      if ("missing" in filled && !declaredVars.has(filled.missing)) {
        return `This part needs ${filled.missing}, which nothing on the page gives.`;
      }
    }
    for (const reads of [p["read"], p["rows"], typeof p["options"] === "string" ? p["options"] : undefined]) {
      if (typeof reads !== "string") continue;
      const plan = readPlan(reads, row);
      if ("problem" in plan) return plan.problem;
    }
    return "";
  }

  /** Whether a part is waiting on a declared page variable whose options are loading, empty, or errored. */
  function pendingOf(p: Part, row?: Row): { kind: "pending" | "empty" | "error"; text: string } | null {
    const waitingVars: string[] = [];
    if (typeof p["call"] === "string") {
      const d = decl(p["call"]);
      if (d) {
        const filled = fill(d, { arg: p["arg"], value: null, row });
        if ("missing" in filled && declaredVars.has(filled.missing)) waitingVars.push(filled.missing);
      }
    }
    for (const reads of [p["read"], p["rows"], typeof p["options"] === "string" ? p["options"] : undefined]) {
      if (typeof reads !== "string") continue;
      const plan = readPlan(reads, row);
      if ("pendingVar" in plan) waitingVars.push(plan.pendingVar);
    }
    for (const varName of waitingVars) {
      const st = varProviderState(varName);
      if (st.kind === "pending") return { kind: "pending", text: live ? `Loading ${varName}…` : "—" };
      if (st.kind === "empty") return { kind: "empty", text: "No options available yet." };
      if (st.kind === "error") return { kind: "error", text: st.error };
    }
    return null;
  }

  function forget(key: string) {
    const { [key]: _gone, ...rest } = failed;
    failed = rest;
  }

  // Started again, or stopped, what it refused before says nothing of it now.
  $effect(() => {
    void live;
    untrack(() => (failed = {}));
  });

  /** Sends part `p`'s call with its new value (rules 3 and 5). */
  async function send(key: string, p: Part, value: unknown, row?: Row) {
    const d = decl(p["call"]);
    if (!d) return;
    const filled = fill(d, { arg: p["arg"], value, row });
    if ("missing" in filled) return;
    sending = { ...sending, [key]: true };
    forget(key);
    try {
      await call("board.addon.call", { id: boardId, addon, call: d.name, args: filled.args });
    } catch (e) {
      const words = e instanceof Error ? e.message : String(e);
      failed = { ...failed, [key]: words };
      logUiError(`board.addon.call ${addon}.${d.name}`, e);
    } finally {
      sending = { ...sending, [key]: false };
      epoch += 1;
    }
  }

  function setVar(name: string, value: unknown) {
    vars = { ...vars, [name]: value };
  }

  function pick(key: string, p: Part, value: unknown, row?: Row) {
    if (typeof p["value"] === "string") setVar(p["value"], value);
    else if (typeof p["call"] === "string") void send(key, p, value, row);
  }

  function press(key: string, p: Part, row?: Row) {
    const d = decl(p["call"]);
    if (d?.policy === "destructive" && confirming !== key) {
      confirming = key;
      return;
    }
    confirming = "";
    void send(key, p, undefined, row);
  }

  function show(v: unknown, unit?: unknown): string {
    if (v === null || v === undefined || v === "") return "—";
    const text = typeof v === "object" ? JSON.stringify(v) : String(v);
    return typeof unit === "string" && unit ? `${text} ${unit}` : text;
  }

  function status(v: unknown): { tone: string; text: string; detail: string } | null {
    if (!v || typeof v !== "object") return null;
    const o = v as Row;
    const tone = ["ok", "warn", "err", "info", "off"].includes(String(o["tone"])) ? String(o["tone"]) : "off";
    return { tone, text: String(o["text"] ?? ""), detail: typeof o["detail"] === "string" ? o["detail"] : "" };
  }

  const colWidth = (c: Part): string =>
    c.kind === "toggle" || c.kind === "button" || c.kind === "choice"
      ? "max-content"
      : c.kind === "number"
        ? "minmax(0, 1.6fr)"
        : c.kind === "select"
          ? "minmax(0, 1.3fr)"
          : "minmax(0, 1fr)";

  const readError = (name: unknown, row?: Row): string => {
    if (typeof name !== "string") return "";
    const plan = readPlan(name, row);
    return "key" in plan ? (got[plan.key]?.error ?? "") : "";
  };

  /** A section's reads failed: the board's words, once at the section's top. */
  function sectionError(s: Section): string {
    const top = readError(s.read);
    if (top) return top;
    for (const p of s.parts ?? []) {
      if (typeof p["value"] === "string" && typeof p["options"] === "string") {
        const err = readError(p["options"]);
        if (err) return err;
      }
    }
    return "";
  }
</script>

{#snippet control(p: Part, s: Section, key: string, row?: Row)}
  {@const problem = problemOf(p, row)}
  {@const pending = !problem ? pendingOf(p, row) : null}
  {@const value = valueOf(p, s, row)}
  {@const off = !live || Boolean(sending[key])}
  {@const readOnly = typeof p["call"] !== "string" && typeof p["value"] !== "string"}
  {#if problem}
    <span class="ap-problem" data-addon-problem={p.kind ?? ""}><Notice tone="warn" text={problem} dismissible={false} /></span>
  {:else if pending}
    <span class="ap-sub mono" data-addon-pending={pending.kind}>
      {pending.kind === "error" ? "—" : pending.text}
    </span>
  {:else if p.kind === "text"}
    {#if readOnly}
      <span class="mono ell" data-addon-part="text">{show(value)}</span>
    {:else}
      <input
        class="inp ap-input"
        data-addon-part="text"
        aria-label={String(p["label"] ?? "Text")}
        value={value === null || value === undefined ? "" : String(value)}
        disabled={off}
        onkeydown={(e) => {
          if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur();
        }}
        onchange={(e) => pick(key, p, (e.currentTarget as HTMLInputElement).value, row)}
      />
    {/if}
  {:else if p.kind === "number"}
    <span class="ap-num" data-addon-part="number">
      {#if typeof value === "number"}
        <StudioControl
          label={String(p["label"] ?? "")}
          value={value}
          min={Number(p["min"] ?? 0)}
          max={Number(p["max"] ?? 100)}
          step={Number(p["step"] ?? 1)}
          unit={typeof p["unit"] === "string" ? p["unit"] : ""}
          decimals={Number(p["decimals"] ?? 0)}
          disabled={off || readOnly}
          onchange={(v) => pick(key, p, v, row)}
        />
      {:else}
        <span class="faint mono">—</span>
      {/if}
    </span>
  {:else if p.kind === "select"}
    {@const options = optionsOf(p, row)}
    {@const at = options.findIndex((o) => o.value === (value ?? null))}
    <select
      class="sel ap-select"
      data-addon-part="select"
      aria-label={String(p["label"] ?? "Choice")}
      disabled={off || readOnly}
      value={at < 0 ? "" : String(at)}
      onchange={(e) => {
        const i = Number((e.currentTarget as HTMLSelectElement).value);
        if (options[i]) pick(key, p, options[i]!.value, row);
      }}
    >
      {#if at < 0}<option value="" disabled>—</option>{/if}
      {#each options as o, i (i)}
        <option value={String(i)}>{o.label}</option>
      {/each}
    </select>
  {:else if p.kind === "choice" || p.kind === "toggle"}
    {@const options = p.kind === "toggle" ? [{ value: false, label: "Off" }, { value: true, label: "On" }] : optionsOf(p, row)}
    <span class="seg" role="radiogroup" aria-label={String(p["label"] ?? "Choice")} data-addon-part={p.kind}>
      {#each options as o, i (i)}
        <button
          type="button"
          role="radio"
          aria-checked={o.value === value}
          class:on={o.value === value}
          disabled={off || readOnly}
          onclick={() => {
            if (o.value !== value) pick(key, p, o.value, row);
          }}>{o.label}</button
        >
      {/each}
    </span>
  {:else if p.kind === "button"}
    {#if confirming === key}
      <span class="ap-confirm" data-addon-confirm>
        <span class="ell" title={String(p["confirm"] ?? "")}>{String(p["confirm"] ?? `Run ${String(p["label"] ?? "it")}?`)}</span>
        <button type="button" class="btn sm danger" data-addon-confirm-yes disabled={off} onclick={() => press(key, p, row)}
          >{String(p["label"] ?? "Run")}</button
        >
        <button type="button" class="btn sm quiet" data-addon-confirm-no onclick={() => (confirming = "")}>Cancel</button>
      </span>
    {:else}
      <button
        type="button"
        class="btn sm"
        class:danger={decl(p["call"])?.policy === "destructive"}
        data-addon-part="button"
        disabled={off}
        onclick={() => press(key, p, row)}>{String(p["label"] ?? p["call"])}</button
      >
    {/if}
  {:else if p.kind === "status"}
    {@const st = status(row ? value : valueOf({ ...p, field: undefined }, s))}
    <span class="ap-status" data-addon-part="status">
      {#if st}
        <span class="chip {st.tone}">{st.text}</span>
        {#if st.detail}<span class="ap-sub ell">{st.detail}</span>{/if}
      {:else}
        <span class="chip off">—</span>
      {/if}
    </span>
  {:else if p.kind === "help"}
    <span class="ap-help" data-addon-part="help"><span class="ap-sub">{String(p["label"] ?? "")}</span><HelpTip text={String(p["text"] ?? "")} align="left" /></span>
  {/if}
  {#if failed[key] && !row}
    <span class="ap-fail" data-addon-failed><Notice tone="err" text={failed[key]!} ondismiss={() => forget(key)} /></span>
  {/if}
{/snippet}

<div class="ap" data-addon-page={addon}>
  {#if version > DRAWS}
    <Notice
      tone="info"
      text={`This page is version ${version}; this Atlas draws version ${DRAWS} and shows what it can.`}
      dismissible={false}
    />
  {/if}
  <div class="ap-grid">
    {#each sections as s, si (si)}
      <section class="panel ap-sec" class:span2={s.span === 2} data-addon-section={s.title ?? si}>
        <div class="ph"><h2>{s.title ?? ""}</h2></div>
        <div class="ap-body">
          {#if sectionError(s)}
            <Notice tone="err" text={sectionError(s)} dismissible={false} />
          {/if}
          {#each s.parts ?? [] as p, pi (pi)}
            {@const key = `${si}.${pi}`}
            {#if p.kind === "kv"}
              {@const problem = problemOf(p)}
              {@const pending = !problem ? pendingOf(p) : null}
              {#if problem}
                <Notice tone="warn" text={problem} dismissible={false} />
              {:else if pending}
                <div class="ap-sub" data-addon-pending={pending.kind}>
                  {pending.kind === "error" ? `Unavailable: ${pending.text}` : pending.text}
                </div>
              {:else}
                <dl class="kv" data-addon-part="kv">
                  {#each (Array.isArray(p["items"]) ? p["items"] : []) as Part[] as item, ii (ii)}
                    {@const v = valueOf({ field: item["field"], read: p["read"] }, s)}
                    <dt>{String(item["label"] ?? item["field"] ?? "")}</dt>
                    <dd class="mono">{show(v, item["unit"])}</dd>
                  {/each}
                </dl>
              {/if}
            {:else if p.kind === "table"}
              {@const problem = problemOf(p)}
              {@const pending = !problem ? pendingOf(p) : null}
              {@const columns = (Array.isArray(p["columns"]) ? p["columns"] : []) as Part[]}
              {@const plan = readPlan(p["rows"])}
              {@const rows = "key" in plan ? rowsOf(got[plan.key]) : []}
              {@const template = columns.map(colWidth).join(" ")}
              {#if problem}
                <Notice tone="warn" text={problem} dismissible={false} />
              {:else if pending}
                <div class="ap-sub" data-addon-pending={pending.kind}>
                  {pending.kind === "error" ? `Unavailable: ${pending.text}` : pending.text}
                </div>
              {:else}
                {#if readError(p["rows"])}
                  <Notice tone="err" text={readError(p["rows"])} dismissible={false} />
                {/if}
                <div class="tbl ap-tbl" data-addon-part="table" style="grid-template-columns:{template}">
                  <div class="tr h">
                    {#each columns as c, ci (ci)}<span>{String(c["label"] ?? "")}</span>{/each}
                  </div>
                  {#each rows as r, ri (String(r[String(p["key"] ?? "")] ?? ri))}
                    <div class="tr" class:confirm={confirming.startsWith(`${key}.${ri}.`)} data-addon-row={String(r[String(p["key"] ?? "")] ?? ri)}>
                      {#each columns as c, ci (ci)}
                        <span class="ap-cell">{@render control(c, s, `${key}.${ri}.${ci}`, r)}</span>
                      {/each}
                    </div>
                    {#each columns as _, ci (ci)}
                      {@const at = `${key}.${ri}.${ci}`}
                      {#if failed[at]}
                        <span class="ap-fail ap-row-fail" data-addon-failed
                          ><Notice tone="err" text={failed[at]!} ondismiss={() => forget(at)} /></span
                        >
                      {/if}
                    {/each}
                  {/each}
                </div>
              {/if}
            {:else}
              <div class="ap-row" data-addon-kind={p.kind ?? ""}>
                {#if p["label"] && p.kind !== "number" && p.kind !== "help"}<span class="ap-lbl">{String(p["label"])}</span>{/if}
                {@render control(p, s, key)}
              </div>
            {/if}
          {/each}
        </div>
      </section>
    {/each}
  </div>
</div>

<style>
  .ap {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .ap-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-items: start;
    gap: 6px;
    min-width: 0;
  }
  .ap-sec {
    border-radius: 2px;
  }
  .ap-sec.span2 {
    grid-column: span 2;
  }
  .ap-body {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    min-width: 0;
  }
  .ap-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 24px;
    min-width: 0;
  }
  .ap-row[data-addon-kind="number"] {
    display: block;
  }
  .ap-lbl {
    width: 110px;
    flex: none;
    color: var(--fg-faint);
    font-size: 11.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ap-input,
  .ap-select {
    height: 24px;
    min-width: 0;
    flex: 1;
    max-width: 260px;
    border-radius: 2px;
    font-size: 11.5px;
  }
  .ap-tbl .ap-select,
  .ap-tbl .ap-input {
    max-width: none;
    width: 100%;
  }
  /* One grid for the whole table, each row on it (subgrid), so a column is as wide in every row as in its header. */
  .ap-tbl {
    display: grid;
    min-width: 0;
  }
  .ap-tbl .tr {
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
    gap: 8px;
    padding: 2px 10px;
  }
  /* In a row the header names the number: its control is one line, its value beside its slider. */
  .ap-tbl :global(.sc-wrap) {
    flex-direction: row-reverse;
    align-items: center;
    gap: 6px;
    padding: 0;
  }
  .ap-tbl :global(.sc-lbl),
  .ap-tbl :global(.sc-bounds) {
    display: none;
  }
  .ap-tbl :global(.sc-head) {
    flex: none;
  }
  .ap-tbl :global(.sc-track-wrap) {
    flex: 1;
    min-width: 0;
  }
  .ap-cell {
    display: flex;
    align-items: center;
    min-width: 0;
  }
  .ap-num {
    display: block;
    min-width: 0;
    width: 100%;
  }
  .ap-status {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .ap-sub {
    color: var(--fg-faint);
    font-size: 10.5px;
  }
  .ap-help {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .ap-confirm {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: 11px;
    color: var(--err-fg);
  }
  .ap-problem,
  .ap-fail {
    min-width: 0;
    flex: 1;
  }
  /* Under its row, as wide as the table: its words widen no column. */
  .ap-row-fail {
    grid-column: 1 / -1;
    width: 0;
    min-width: 100%;
    padding: 2px 10px;
  }
  .ell {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
