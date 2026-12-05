<script lang="ts">
  // The board's Calibration tab: a calibration session on the board (HeliOS board.toml `calibration.*`, Eidos
  // docs/calibration-session.md), asked as `board.calibration.<call>`. Eidos on the board looks for the target in the
  // camera's frames, keeps views, solves the lens and stores it where every pipeline reads it; this tab only asks and
  // shows what the board answers, in its words. Nothing is made up: no numbers until a solve gives them.
  //
  // - Opening the tab asks for the running session (`frames` with no session answers for the one running), so a
  //   session started earlier is picked up; a board that has no calibration calls shows that it has none.
  // - Start: the target (chessboard, ChArUco or tags and their sizes), the lens and the capture mode.
  // - While a session runs, its newest frame is read twice a second: whether the target is in view (or why no view
  //   would be kept), the views kept, the coverage of the image, and whether frames still come.
  // - Capture, Reset, Solve, Save and Stop are the board's calls; a refusal is shown as the board words it.
  import { call } from "../api/client";
  import Icon from "../ui/Icon.svelte";

  let { boardId, boardName }: { boardId: string; boardName: string } = $props();

  type Frame = {
    timestamp_ns?: number;
    width?: number;
    height?: number;
    detected?: boolean;
    acceptable?: boolean;
    reason?: string | null;
    views?: number;
    corner_count?: number;
    targets?: number;
    tilt_spread_deg?: number;
    solving?: boolean;
    coverage?: { grid?: number; cells?: number; counts?: number[][] };
  };
  type Report = {
    pass?: boolean;
    reasons?: string[];
    error?: string | null;
    lens?: string;
    fx?: number;
    fy?: number;
    cx?: number;
    cy?: number;
    rms_px?: number;
    held_out_px?: number;
    views?: number;
  };
  type Session = { id: string; camera: string; width?: number; height?: number };

  /** What the board said when asked for its session: not asked yet, no calibration calls, or the calls are there. */
  let offered = $state<"asking" | "none" | "yes">("asking");
  let session = $state<Session | null>(null);
  let frame = $state<Frame | null>(null);
  let result = $state<{ report?: Report; calibration?: unknown } | null>(null);
  let note = $state<{ tone: "ok" | "err"; text: string } | null>(null);
  let busy = $state(false);
  /** When the newest frame's timestamp last moved (ms, this machine's clock), to say when frames stop coming. */
  let movedAt = $state(0);
  let now = $state(Date.now());

  // The target and how to run, as Eidos takes them (`eidos:calibration_target`, millimetres here, metres on the wire).
  let kind = $state<"chessboard" | "charuco" | "tags">("chessboard");
  let cols = $state(9);
  let rows = $state(6);
  let squareMm = $state(25);
  let squaresX = $state(7);
  let squaresY = $state(5);
  let markerMm = $state(18);
  let tagMm = $state(165);
  let dictionary = $state("aprilTag36h11");
  let lens = $state<"auto" | "pinhole" | "fisheye">("auto");
  let capture = $state<"manual" | "auto">("manual");

  const DICTIONARIES = ["aprilTag36h11", "aruco_4x4_50", "aruco_5x5_100", "aruco_6x6_250"];

  const NOT_OFFERED = "is not on this board";
  const NO_SESSION = "no calibration session is running";

  const ask = <T,>(name: string, args: Record<string, unknown> = {}) =>
    call<T>(`board.calibration.${name}`, { id: boardId, ...args });
  const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

  // Why a frame gives no view, in plain words; Eidos's own word is kept beside it for any other reason.
  const REASONS: Record<string, string> = {
    not_detected: "No target in view",
    too_small: "The target is too small: bring it closer",
    duplicate_pose: "Same pose as a kept view: move or tilt the target",
    blurry: "The picture is blurred: hold the target still",
    partial: "Only part of the target is in view",
    too_oblique: "The target is tilted too far",
  };
  const reasonText = (reason: string | null | undefined) =>
    reason ? (REASONS[reason] ?? `No view kept: ${reason}`) : "";

  function takeFrames(answer: { session?: string; frame?: Frame | null; result?: unknown }) {
    const next = answer.frame ?? null;
    if (next?.timestamp_ns !== undefined && next.timestamp_ns !== frame?.timestamp_ns) movedAt = Date.now();
    frame = next;
    if (answer.result && typeof answer.result === "object") result = answer.result as typeof result;
  }

  // Opening the tab: is a session running, are the calls there at all.
  $effect(() => {
    const board = boardId;
    offered = "asking";
    session = null;
    frame = null;
    result = null;
    note = null;
    void (async () => {
      try {
        const answer = await call<{ session: string; frame?: Frame; result?: unknown }>("board.calibration.frames", {
          id: board,
        });
        if (board !== boardId) return;
        offered = "yes";
        session = { id: answer.session, camera: "", width: answer.frame?.width, height: answer.frame?.height };
        takeFrames(answer);
      } catch (e) {
        if (board !== boardId) return;
        const text = words(e);
        offered = text.includes(NOT_OFFERED) ? "none" : "yes";
        if (offered === "yes" && !text.includes(NO_SESSION)) note = { tone: "err", text };
      }
    })();
  });

  // While a session runs: its newest frame, twice a second.
  $effect(() => {
    const running = session?.id;
    if (!running) return;
    let stopped = false;
    const timer = window.setInterval(async () => {
      now = Date.now();
      if (busy) return;
      try {
        const answer = await ask<{ session: string; frame?: Frame; result?: unknown }>("frames", { session: running });
        if (!stopped && session?.id === running) takeFrames(answer);
      } catch (e) {
        if (stopped || session?.id !== running) return;
        const text = words(e);
        if (text.includes(NO_SESSION)) {
          session = null;
          frame = null;
          note = { tone: "err", text: `The session ended on the board: ${text}` };
        } else {
          note = { tone: "err", text };
        }
      }
    }, 500);
    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  });

  function target(): Record<string, unknown> {
    const m = (mm: number) => Number((mm / 1000).toFixed(5));
    if (kind === "chessboard") return { kind, cols, rows, square_m: m(squareMm) };
    if (kind === "charuco")
      return { kind, squares_x: squaresX, squares_y: squaresY, square_m: m(squareMm), marker_m: m(markerMm), dictionary };
    return { kind, tag_size_m: m(tagMm), dictionary };
  }

  async function act(what: () => Promise<void>) {
    if (busy) return;
    busy = true;
    try {
      await what();
    } catch (e) {
      note = { tone: "err", text: words(e) };
    } finally {
      busy = false;
    }
  }

  const start = () =>
    act(async () => {
      const answer = await ask<{ session: string; camera?: string; width?: number; height?: number }>("start", {
        target: target(),
        lens,
        capture,
      });
      session = { id: answer.session, camera: answer.camera ?? "", width: answer.width, height: answer.height };
      frame = null;
      result = null;
      movedAt = Date.now();
      note = { tone: "ok", text: `Session ${answer.session} started on ${answer.camera ?? "the camera"} at ${answer.width}×${answer.height}.` };
    });

  const captureView = () =>
    act(async () => {
      const answer = await ask<Frame & { accepted?: boolean; view_id?: number | null }>("capture", { session: session?.id });
      note = answer.accepted
        ? { tone: "ok", text: `View ${answer.view_id} kept (${answer.views ?? "?"} kept).` }
        : { tone: "err", text: reasonText(answer.reason) || "No view kept." };
    });

  const reset = () =>
    act(async () => {
      await ask("reset", { session: session?.id });
      result = null;
      note = { tone: "ok", text: "Every kept view dropped." };
    });

  const solve = () =>
    act(async () => {
      const answer = await ask<{ report?: Report; calibration?: unknown }>("solve", { session: session?.id });
      result = answer;
      const r = answer.report;
      note = r?.error
        ? { tone: "err", text: `No fit: ${r.error}` }
        : r?.pass
          ? { tone: "ok", text: `Solved: ${r.rms_px?.toFixed(3)} px over ${r.views} views.` }
          : { tone: "err", text: `Solved, but it fails its checks: ${(r?.reasons ?? []).join(", ")}` };
    });

  const save = () =>
    act(async () => {
      const answer = await ask<{ path?: string }>("save", { session: session?.id, force: false });
      note = { tone: "ok", text: `Saved on the board${answer.path ? `: ${answer.path}` : ""}.` };
    });

  const stop = () =>
    act(async () => {
      const answer = await ask<{ stopped?: string }>("stop", { session: session?.id });
      session = null;
      frame = null;
      result = null;
      note = { tone: "ok", text: `Session ${answer.stopped ?? ""} stopped.` };
    });

  const stalledFor = $derived(session && frame && movedAt ? Math.max(0, Math.round((now - movedAt) / 1000)) : 0);
  const views = $derived(frame?.views ?? 0);
  const coverage = $derived(frame?.coverage?.counts ?? []);
  const maxCount = $derived(Math.max(1, ...coverage.flat()));
  const report = $derived(result?.report ?? null);
</script>

<section class="panel fill" style="min-height:0" data-workspace="calibration">
  <div class="ph">
    <h2>Calibration</h2>
    {#if session}
      <span class="chip ok mono" data-cal-session>{session.id}{session.width ? ` · ${session.width}×${session.height}` : ""}</span>
    {/if}
  </div>

  {#if offered === "none"}
    <div class="cal-off" data-calibration="unavailable">
      <Icon name="camera" />
      <h3>Calibration is not available on {boardName}</h3>
      <p>This board offers no calibration calls. A board whose image has them calibrates its camera here.</p>
    </div>
  {:else if offered === "asking"}
    <div class="cal-off faint" data-calibration="asking">Asking {boardName} for its calibration session…</div>
  {:else}
    <div class="cal-body" data-calibration={session ? "running" : "idle"}>
      {#if note}
        <div class="cal-note mono" class:err={note.tone === "err"} data-cal-note>{note.text}</div>
      {/if}

      {#if !session}
        <div class="cal-form">
          <label class="cal-field">
            <span>Target</span>
            <select class="sel" aria-label="Target" bind:value={kind}>
              <option value="chessboard">Chessboard</option>
              <option value="charuco">ChArUco</option>
              <option value="tags">Tags</option>
            </select>
          </label>
          {#if kind === "chessboard"}
            <label class="cal-field"><span>Inner corners across</span><input class="inp mono" type="number" min="2" aria-label="Inner corners across" bind:value={cols} /></label>
            <label class="cal-field"><span>Inner corners down</span><input class="inp mono" type="number" min="2" aria-label="Inner corners down" bind:value={rows} /></label>
            <label class="cal-field"><span>Square (mm)</span><input class="inp mono" type="number" min="1" step="0.1" aria-label="Square (mm)" bind:value={squareMm} /></label>
          {:else if kind === "charuco"}
            <label class="cal-field"><span>Squares across</span><input class="inp mono" type="number" min="2" aria-label="Squares across" bind:value={squaresX} /></label>
            <label class="cal-field"><span>Squares down</span><input class="inp mono" type="number" min="2" aria-label="Squares down" bind:value={squaresY} /></label>
            <label class="cal-field"><span>Square (mm)</span><input class="inp mono" type="number" min="1" step="0.1" aria-label="Square (mm)" bind:value={squareMm} /></label>
            <label class="cal-field"><span>Marker (mm)</span><input class="inp mono" type="number" min="1" step="0.1" aria-label="Marker (mm)" bind:value={markerMm} /></label>
          {:else}
            <label class="cal-field"><span>Tag side (mm)</span><input class="inp mono" type="number" min="1" step="0.1" aria-label="Tag side (mm)" bind:value={tagMm} /></label>
          {/if}
          {#if kind !== "chessboard"}
            <label class="cal-field">
              <span>Dictionary</span>
              <select class="sel mono" aria-label="Dictionary" bind:value={dictionary}>
                {#each DICTIONARIES as d (d)}<option value={d}>{d}</option>{/each}
              </select>
            </label>
          {/if}
          <label class="cal-field">
            <span>Lens</span>
            <select class="sel" aria-label="Lens" bind:value={lens}>
              <option value="auto">Auto (best fit)</option>
              <option value="pinhole">Pinhole</option>
              <option value="fisheye">Fisheye</option>
            </select>
          </label>
          <label class="cal-field">
            <span>Capture</span>
            <select class="sel" aria-label="Capture" bind:value={capture}>
              <option value="manual">When I click Capture</option>
              <option value="auto">Every good view</option>
            </select>
          </label>
          <button type="button" class="btn pri" data-cal-start disabled={busy} onclick={start}>Start</button>
        </div>
      {:else}
        <div class="cal-live">
          <div class="cal-state" class:ok={frame?.acceptable} class:warn={frame && !frame.acceptable} data-cal-state>
            {#if !frame}
              Waiting for the first frame…
            {:else if frame.solving}
              Solving…
            {:else if frame.acceptable}
              Target in view: ready to capture
            {:else}
              {reasonText(frame.reason) || (frame.detected ? "Target in view" : "No target in view")}
            {/if}
          </div>
          <div class="cal-facts mono">
            <span data-cal-views>{views} view{views === 1 ? "" : "s"} kept{views < 12 ? " · a solve needs 12" : ""}</span>
            {#if frame?.detected}<span>{frame.corner_count} corners</span>{/if}
            {#if frame?.tilt_spread_deg}<span>tilt spread {frame.tilt_spread_deg.toFixed(1)}°</span>{/if}
            {#if stalledFor >= 3}
              <span class="err" data-cal-stalled>no new frame for {stalledFor} s</span>
            {/if}
          </div>
          {#if coverage.length}
            <div class="cal-cov-label">Kept corners across the image</div>
            <div class="cal-cov" data-cal-coverage>
              {#each coverage as row, y (y)}
                {#each row as count, x (x)}
                  <span style="opacity:{count ? 0.25 + (0.75 * count) / maxCount : 0.06}"></span>
                {/each}
              {/each}
            </div>
          {/if}
          <div class="cal-actions">
            <button type="button" class="btn pri" data-cal-capture disabled={busy} onclick={captureView}>Capture</button>
            <button type="button" class="btn quiet" data-cal-reset disabled={busy} onclick={reset}>Reset views</button>
            <button type="button" class="btn quiet" data-cal-solve disabled={busy || views < 12} onclick={solve}>Solve</button>
            <button type="button" class="btn quiet" data-cal-save disabled={busy || !report?.pass} onclick={save}>Save</button>
            <span class="grow"></span>
            <button type="button" class="btn quiet" data-cal-stop disabled={busy} onclick={stop}>Stop</button>
          </div>
          {#if report}
            <div class="cal-report mono" data-cal-report>
              <span>{report.pass ? "Passes its checks" : `Fails: ${(report.reasons ?? []).join(", ") || report.error}`}</span>
              {#if report.fx !== undefined}
                <span>lens {report.lens} · fx {report.fx?.toFixed(1)} fy {report.fy?.toFixed(1)} · cx {report.cx?.toFixed(1)} cy {report.cy?.toFixed(1)}</span>
                <span>error {report.rms_px?.toFixed(3)} px · held out {report.held_out_px?.toFixed(3)} px · {report.views} views</span>
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</section>

<style>
  .cal-off {
    margin: auto;
    max-width: 520px;
    display: grid;
    justify-items: center;
    gap: 8px;
    text-align: center;
    padding: 24px;
    color: var(--fg-muted);
  }
  .cal-off h3 {
    margin: 4px 0 0;
    font-size: 15px;
    font-weight: 600;
    color: var(--fg);
  }
  .cal-off p {
    margin: 0;
    font-size: 12.5px;
    line-height: 1.5;
  }
  .cal-body {
    display: grid;
    gap: 10px;
    padding: 10px 12px;
    align-content: start;
    min-height: 0;
    overflow-y: auto;
  }
  .cal-note {
    font-size: 12px;
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: 2px;
    color: var(--fg);
  }
  .cal-note.err {
    border-color: var(--err, #c0392b);
    color: var(--err, #c0392b);
  }
  .cal-form {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
    gap: 8px 12px;
    align-items: end;
  }
  .cal-field {
    display: grid;
    gap: 3px;
    font-size: 12px;
    color: var(--fg-muted);
  }
  .cal-live {
    display: grid;
    gap: 8px;
  }
  .cal-state {
    font-size: 15px;
    font-weight: 600;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: 2px;
  }
  .cal-state.ok {
    border-color: var(--ok, #2e9d5b);
  }
  .cal-state.warn {
    border-color: var(--warn, #c98a1b);
  }
  .cal-facts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    font-size: 12px;
    color: var(--fg-muted);
  }
  .err {
    color: var(--err, #c0392b);
  }
  .cal-cov {
    display: grid;
    grid-template-columns: repeat(8, 14px);
    grid-auto-rows: 10px;
    gap: 1px;
  }
  .cal-cov-label {
    font-size: 11px;
    color: var(--fg-muted);
  }
  .cal-cov span {
    background: var(--accent, #38bdf8);
    border-radius: 1px;
  }
  .cal-actions {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .cal-actions .grow {
    flex: 1;
  }
  .cal-report {
    display: grid;
    gap: 2px;
    font-size: 12px;
  }
</style>
