<script lang="ts">
  // The board's Calibration tab: a calibration session on the board (HeliOS board.toml `calibration.*`, Eidos
  // docs/calibration-session.md), asked as `board.calibration.<call>`. Eidos on the board looks for the target in the
  // camera's frames, keeps views, solves the lens and stores it where every pipeline reads it; this tab asks and shows
  // what the board answers, in its words. Nothing is made up: no number is shown that the board did not give.
  //
  // Three steps, as the page this replaced had them (its Mount step waits for HeliOS's camera mount call):
  // - Target & resolution: the target (chessboard, ChArUco or tags), lens and capture mode; the camera's modes from
  //   Styx (`styx.modes`), which of them have a saved calibration (`calibration.get` per size), and switching the
  //   camera's mode (`styx.switch_mode`); the target as an SVG to print.
  // - Capture: the camera's preview with the target's corners drawn on the very frame Eidos found them on (paired by
  //   the frame's capture time, `timestamp_ns`, which the preview's SPV1 header carries too); the frame's state, the
  //   coverage of the image, the kept views as the board lists them (each with its frame's image; dropped, or opened to
  //   see its corners and where the last solve puts them), and Capture, Reset, Solve, Save and Stop. Each frame message
  //   and solve comes as the board makes it, on its `calibration` topic (HeliOS aad1ad1b).
  // - Distortion & verify: the solve's results and uncertainty, the held-out error, each view's error, the lens's
  //   distortion drawn from its own coefficients, where the target was in each view (the solve's per-view pose), and
  //   export to Eidos, OpenCV or PhotonVision files; for the last solve or a calibration saved on the board.
  import { call } from "../api/client";
  import { followBoardTopic } from "../api/live";
  import { IS_WEB_MODE } from "../api/mode";
  import type { BoardCamera } from "../board/types";
  import Icon from "../ui/Icon.svelte";
  import { startCameraStream } from "./cameraStream";
  import {
    EXPORT_FORMATS,
    coefficientList,
    exportCalibration,
    formatLabel,
    importCalibration,
    mountTransform,
    radialProfile,
    readCalibration,
    shiftPx,
    targetSvg,
    warpPx,
    type Calib,
    type ExportFormat,
    type Imported,
    type Mount,
    type Transform,
    transformMount,
  } from "./calibrationMath";

  let {
    boardId,
    boardName,
    cameras = [],
  }: { boardId: string; boardName: string; cameras?: BoardCamera[] } = $props();

  type Board = { tag?: number; acceptable?: boolean; corners?: [number, number][]; outline?: [number, number][] };
  type Frame = {
    timestamp_ns?: number;
    width?: number;
    height?: number;
    detected?: boolean;
    acceptable?: boolean;
    accepted?: boolean;
    view_id?: number | null;
    reason?: string | null;
    views?: number;
    corner_count?: number;
    tilt_spread_deg?: number;
    solving?: boolean;
    coverage?: { grid?: number; cells?: number; counts?: number[][] };
    boards?: Board[];
    /** Every kept view, in fit order, with the capture time of the frame it was kept from (Eidos `frame_json`). */
    kept?: { view_id: number; tag?: number; corner_count?: number; tilt_deg?: number; timestamp_ns?: number }[];
  };
  /** A pose as Eidos gives it: the target in the camera's optical frame (x right, y down, z forward), metres. */
  type Pose = { translation: { x: number; y: number; z: number }; rotation: { w: number; x: number; y: number; z: number } };
  type Report = {
    pass?: boolean;
    reasons?: string[];
    error?: string | null;
    lens?: string;
    lens_source?: string;
    width?: number;
    height?: number;
    fx?: number;
    fy?: number;
    cx?: number;
    cy?: number;
    distortion?: number[];
    fov_horizontal_deg?: number;
    fov_vertical_deg?: number;
    fov_diagonal_deg?: number;
    views?: number;
    rms_px?: number;
    mean_px?: number;
    held_out_px?: number;
    focal_sigma?: number;
    principal_sigma_px?: [number, number];
    focal_asymmetry?: number;
    iterations?: number;
    converged?: boolean;
    per_view?: { view_id: number; tag?: number; rms_px: number; camera_from_target?: Pose }[];
  };
  type Result = { report?: Report; calibration?: unknown };
  type Session = { id: string; camera: string; width?: number; height?: number };
  type Mode = { index: number; width: number; height: number; fps_milli: number; format: string; current: boolean };
  type Kept = { id: number; corners: number; rms?: number; tilt?: number };
  /** One frame message or solve result of the `calibration` topic (`calibration_update`). */
  type Update = { session: string; timestamp_ns?: number | null; sequence?: number | null; frame?: Frame | null; result?: unknown };
  type ViewImage = { mime: string; data_base64: string; width?: number | null; height?: number | null; timestamp_ns?: number | null };
  /** `calibration.view`: a kept view's corners as kept and where the last solve that fitted it puts them. */
  type ViewAnswer = {
    view_id: number;
    timestamp_ns?: number | null;
    detected: ([number, number] | null)[];
    reprojected: ([number, number] | null)[];
    rms_px?: number | null;
    image?: ViewImage | null;
  };

  /** What the board said when asked for its session: not asked yet, no calibration calls, or the calls are there. */
  let offered = $state<"asking" | "none" | "yes">("asking");
  let step = $state<"setup" | "capture" | "verify">("setup");
  let session = $state<Session | null>(null);
  let frame = $state<Frame | null>(null);
  let result = $state<Result | null>(null);
  let note = $state<{ tone: "ok" | "err"; text: string } | null>(null);
  let busy = $state(false);
  /** When the newest frame's timestamp last moved (ms, this machine's clock), to say when frames stop coming. */
  let movedAt = $state(0);
  let now = $state(Date.now());
  /** The views this tab knows the ids of: from captures, auto-kept frames and the last solve's per-view errors. */
  let kept = $state<Kept[]>([]);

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
  const MIN_VIEWS = 12;
  const NOT_OFFERED = "is not on this board";
  const NO_SESSION = "no calibration session is running";
  const NOT_SAVED = "no calibration is saved";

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

  // ---- The camera ------------------------------------------------------------------------------------------------

  type StyxCam = Extract<BoardCamera, { kind: "topic" }>;
  const styxCams = $derived(cameras.filter((c): c is StyxCam => c.kind === "topic" && !!c.styx));
  let camChoice = $state("");
  const cam = $derived(styxCams.find((c) => c.id === camChoice) ?? styxCams[0] ?? null);
  // The camera picker shows the camera in use: the first Styx camera until one is picked.
  $effect(() => {
    if (cam && cam.id !== camChoice) camChoice = cam.id;
  });
  const styxId = $derived(cam?.styx?.camera ?? "");

  let modes = $state<Mode[]>([]);
  let modeChoice = $state<number | null>(null);
  /** The saved calibration per frame size ("WxH"): the board's file, or null when none is saved at that size. */
  let saved = $state<Record<string, unknown | null>>({});
  const sizeKey = (w: number | undefined, h: number | undefined) => `${w ?? 0}x${h ?? 0}`;

  async function readSaved(width: number, height: number) {
    const key = sizeKey(width, height);
    try {
      const answer = await ask<{ calibration?: unknown }>("get", { camera: styxId, width, height });
      saved = { ...saved, [key]: answer.calibration ?? null };
    } catch (e) {
      saved = { ...saved, [key]: null };
      if (!words(e).includes(NOT_SAVED)) note = { tone: "err", text: words(e) };
    }
  }

  // The camera's modes (Styx `styx.modes`) and which sizes have a saved calibration.
  $effect(() => {
    const camera = styxId;
    const board = boardId;
    if (offered !== "yes" || !camera) return;
    void (async () => {
      let list: Mode[] = [];
      try {
        const raw = await call<string>("board.action", { id: board, action: "styx.modes", args: JSON.stringify({ camera }) });
        const parsed = typeof raw === "string" ? JSON.parse(raw) : raw;
        const items: Record<string, unknown>[] = Array.isArray(parsed) ? parsed : Array.isArray(parsed?.modes) ? parsed.modes : [];
        list = items.map((m, i) => ({
          index: typeof m.index === "number" ? m.index : i,
          width: Number(m.width ?? 0),
          height: Number(m.height ?? 0),
          fps_milli: Number(m.max_fps_milli ?? 0),
          format: String(m.format ?? ""),
          current: Boolean(m.current),
        }));
      } catch (e) {
        note = { tone: "err", text: `The camera's modes: ${words(e)}` };
      }
      if (board !== boardId || camera !== styxId) return;
      modes = list;
      modeChoice = (list.find((m) => m.current) ?? list[0])?.index ?? null;
      const sizes = new Set(list.map((m) => sizeKey(m.width, m.height)));
      if (session?.width) sizes.add(sizeKey(session.width, session.height));
      for (const key of sizes) {
        const [w, h] = key.split("x").map(Number);
        await readSaved(w!, h!);
      }
    })();
  });

  const chosenMode = $derived(modes.find((m) => m.index === modeChoice) ?? null);
  const fps = (milli: number) => (milli ? ` @ ${(milli / 1000).toFixed(milli % 1000 ? 1 : 0)} fps` : "");
  const modeLabel = (m: Mode) => `${m.width}×${m.height}${fps(m.fps_milli)}${m.format ? ` ${m.format}` : ""}`;

  const switchMode = () =>
    act(async () => {
      const m = chosenMode;
      if (!m) return;
      await call("board.action", {
        id: boardId,
        action: "styx.switch_mode",
        args: JSON.stringify({ camera: styxId, width: m.width, height: m.height, fps_milli: m.fps_milli || undefined, format: m.format || undefined }),
      });
      modes = modes.map((x) => ({ ...x, current: x.index === m.index }));
      note = { tone: "ok", text: `${styxId} now runs at ${modeLabel(m)}.` };
    });

  // ---- The session -----------------------------------------------------------------------------------------------

  function remember(f: Frame | null | undefined) {
    if (f?.accepted && typeof f.view_id === "number" && !kept.some((k) => k.id === f.view_id)) {
      kept = [...kept, { id: f.view_id, corners: f.corner_count ?? 0 }];
    }
  }

  function takeResult(r: unknown) {
    if (!r || typeof r !== "object" || !("report" in r)) return;
    result = r as Result;
    const perView = result.report?.per_view ?? [];
    if (!perView.length) return;
    const byId = new Map(kept.map((k) => [k.id, k]));
    for (const v of perView) byId.set(v.view_id, { id: v.view_id, corners: byId.get(v.view_id)?.corners ?? 0, rms: v.rms_px });
    kept = [...byId.values()].sort((a, b) => a.id - b.id);
  }

  function takeFrames(answer: { session?: string; frame?: Frame | null; result?: unknown }) {
    const next = answer.frame ?? null;
    if (next?.timestamp_ns !== undefined && next.timestamp_ns !== frame?.timestamp_ns) movedAt = Date.now();
    frame = next;
    if (next?.kept) {
      // The board's own list: every kept view, also those kept before this tab opened or from elsewhere.
      const known = new Map(kept.map((k) => [k.id, k]));
      kept = next.kept.map((v) => ({ id: v.view_id, corners: v.corner_count ?? 0, tilt: v.tilt_deg, rms: known.get(v.view_id)?.rms }));
    } else {
      remember(next);
    }
    takeResult(answer.result);
    pair();
  }

  // Opening the tab: is a session running, are the calls there at all.
  $effect(() => {
    const board = boardId;
    offered = "asking";
    step = "setup";
    session = null;
    frame = null;
    result = null;
    note = null;
    kept = [];
    void (async () => {
      try {
        const answer = await call<{ session: string; frame?: Frame; result?: unknown }>("board.calibration.frames", { id: board });
        if (board !== boardId) return;
        offered = "yes";
        session = { id: answer.session, camera: "", width: answer.frame?.width, height: answer.frame?.height };
        step = "capture";
        takeFrames(answer);
      } catch (e) {
        if (board !== boardId) return;
        const text = words(e);
        offered = text.includes(NOT_OFFERED) ? "none" : "yes";
        if (offered === "yes" && !text.includes(NO_SESSION)) note = { tone: "err", text };
      }
    })();
  });

  /** How long the calibration topic may be silent before the board is asked whether the session still runs. */
  const SILENT_MS = 3000;

  // While a session runs: each frame message and solve result as the board makes it (its `calibration` topic). While
  // the topic is silent, the board is asked every few seconds whether the session still runs, and for its newest frame.
  $effect(() => {
    const running = session?.id;
    const board = boardId;
    if (!running) return;
    let stopped = false;
    let checking = false;
    let checkedAt = Date.now();
    const off = followBoardTopic<Update>(board, "calibration", (u) => {
      if (stopped || u.session !== running || session?.id !== running) return;
      if (u.frame) takeFrames({ frame: u.frame });
      if (u.result) takeResult(u.result);
    });
    const timer = window.setInterval(async () => {
      now = Date.now();
      if (stopped || busy || checking || now - movedAt < SILENT_MS || now - checkedAt < SILENT_MS) return;
      checking = true;
      checkedAt = now;
      try {
        const answer = await ask<{ session: string; frame?: Frame; result?: unknown }>("frames", { session: running });
        if (!stopped && session?.id === running) takeFrames(answer);
      } catch (e) {
        if (stopped || session?.id !== running) return;
        const text = words(e);
        if (text.includes(NO_SESSION)) {
          session = null;
          frame = null;
          step = "setup";
          note = { tone: "err", text: `The session ended on the board: ${text}` };
        } else {
          note = { tone: "err", text };
        }
      } finally {
        checking = false;
      }
    }, 1000);
    return () => {
      stopped = true;
      off();
      window.clearInterval(timer);
    };
  });

  // ---- Kept views: each one's frame image, and its corners against the last solve ----------------------------------

  const dataUrl = (image: ViewImage) => `data:${image.mime};base64,${image.data_base64}`;
  /** Each kept view's image as a data URL (null: the board had none), by session and view: asked once each. */
  let thumbs = $state<Record<string, string | null>>({});
  let fetchingThumbs = $state(false);
  $effect(() => {
    const running = session?.id;
    if (!running || step !== "capture" || fetchingThumbs) return;
    const missing = kept.map((k) => k.id).filter((id) => !(`${running}:${id}` in thumbs));
    if (!missing.length) return;
    fetchingThumbs = true;
    void (async () => {
      for (const id of missing) {
        if (session?.id !== running) break;
        let src: string | null = null;
        try {
          const view = await ask<ViewAnswer>("view", { session: running, view_id: id });
          src = view.image ? dataUrl(view.image) : null;
        } catch {
          // A view dropped meanwhile has no image: none is shown.
        }
        thumbs = { ...thumbs, [`${running}:${id}`]: src };
      }
      fetchingThumbs = false;
    })();
  });
  const thumbOf = (id: number) => thumbs[`${session?.id}:${id}`] ?? null;

  /** The kept view opened in place of the live preview, as the board answered `calibration.view`. */
  let inspected = $state<ViewAnswer | null>(null);
  /** The reprojection errors are a fraction of a pixel: drawn this many times longer to be seen. */
  const ARROW_SCALE = 20;
  const inspect = (id: number) =>
    act(async () => {
      inspected = await ask<ViewAnswer>("view", { session: session?.id, view_id: id });
    });
  const arrows = $derived(
    (inspected?.detected ?? []).flatMap((d, i) => {
      const r = inspected?.reprojected[i];
      if (!d || !r) return [];
      return [{ x1: d[0], y1: d[1], x2: d[0] + (r[0] - d[0]) * ARROW_SCALE, y2: d[1] + (r[1] - d[1]) * ARROW_SCALE }];
    }),
  );
  $effect(() => {
    if (!session || step !== "capture") inspected = null;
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
        camera: styxId,
        target: target(),
        lens,
        capture,
      });
      session = { id: answer.session, camera: answer.camera ?? "", width: answer.width, height: answer.height };
      frame = null;
      result = null;
      kept = [];
      inspected = null;
      movedAt = Date.now();
      step = "capture";
      note = { tone: "ok", text: `Session ${answer.session} started on ${answer.camera ?? "the camera"} at ${answer.width}×${answer.height}.` };
      if (answer.width && answer.height && !(sizeKey(answer.width, answer.height) in saved)) void readSaved(answer.width, answer.height);
    });

  const captureView = () =>
    act(async () => {
      const answer = await ask<Frame>("capture", { session: session?.id });
      remember(answer);
      note = answer.accepted
        ? { tone: "ok", text: `View ${answer.view_id} kept (${answer.views ?? "?"} kept).` }
        : { tone: "err", text: reasonText(answer.reason) || "No view kept." };
    });

  const dropView = (id: number) =>
    act(async () => {
      await ask("drop_views", { session: session?.id, views: [id] });
      kept = kept.filter((k) => k.id !== id);
      note = { tone: "ok", text: `View ${id} dropped.` };
    });

  const reset = () =>
    act(async () => {
      await ask("reset", { session: session?.id });
      kept = [];
      result = null;
      note = { tone: "ok", text: "Every kept view dropped." };
    });

  const solve = () =>
    act(async () => {
      const answer = await ask<Result>("solve", { session: session?.id });
      takeResult(answer);
      const r = answer.report;
      note = r?.error
        ? { tone: "err", text: `No fit: ${r.error}` }
        : r?.pass
          ? { tone: "ok", text: `Solved: ${r.rms_px?.toFixed(3)} px over ${r.views} views.` }
          : { tone: "err", text: `Solved, but it fails its checks: ${(r?.reasons ?? []).join(", ")}` };
      if (answer.calibration) verifySource = "solve";
    });

  const save = () =>
    act(async () => {
      const answer = await ask<{ path?: string; tag_graph?: string }>("save", { session: session?.id, force: false });
      note = { tone: "ok", text: `Saved on the board${answer.path ? `: ${answer.path}` : ""}.${graphWords(answer.tag_graph)}` };
      const c = readCalibration(result?.calibration);
      if (c) saved = { ...saved, [sizeKey(c.width, c.height)]: result?.calibration ?? null };
    });

  const stop = () =>
    act(async () => {
      const answer = await ask<{ stopped?: string }>("stop", { session: session?.id });
      session = null;
      frame = null;
      kept = [];
      step = "setup";
      note = { tone: "ok", text: `Session ${answer.stopped ?? ""} stopped.` };
    });

  // ---- The preview, and the corners on the frame they were found on -----------------------------------------------

  type Shot = { ts: number; src: string; w: number; h: number };
  /** The preview frames of the last two seconds or so, by capture time. Not reactive: read by `pair`. */
  let ring: Shot[] = [];
  let latest = $state<{ src: string; fps: number; ts: number | null } | null>(null);
  let streamState = $state<"waiting" | "live" | "error">("waiting");
  /** The newest calibration frame whose own preview frame came in, with that preview frame. */
  let paired = $state<{ shot: Shot; frame: Frame } | null>(null);

  function pair() {
    const f = frame;
    if (!f || f.timestamp_ns === undefined || paired?.frame.timestamp_ns === f.timestamp_ns) return;
    const shot = ring.find((s) => s.ts === f.timestamp_ns);
    if (shot) paired = { shot, frame: f };
  }

  $effect(() => {
    const c = cam;
    const board = boardId;
    if (step !== "capture" || !session || !c) return;
    ring = [];
    paired = null;
    latest = null;
    streamState = "waiting";
    const stopStream = startCameraStream(board, c, (u) => {
      if (u.status !== "live") {
        streamState = u.status;
        return;
      }
      streamState = "live";
      const ts = u.source?.timestampNs ?? null;
      latest = { src: u.src, fps: u.fps, ts };
      if (ts !== null && u.source) {
        ring.push({ ts, src: u.src, w: u.source.width, h: u.source.height });
        if (ring.length > 40) ring.shift();
        pair();
      }
    });
    return stopStream;
  });

  /** What the preview shows: the paired frame while it is recent (a second), else the newest preview frame. */
  const shown = $derived.by(() => {
    if (paired && latest?.ts != null && latest.ts - paired.shot.ts < 1e9) return { src: paired.shot.src, overlay: paired.frame };
    return latest ? { src: latest.src, overlay: null } : null;
  });
  const overlayText = $derived(
    !latest
      ? ""
      : latest.ts === null
        ? "This preview does not name its frames, so no corners are drawn on it."
        : shown?.overlay
          ? shown.overlay.detected
            ? "Corners drawn on the frame they were found on."
            : "No target found on this frame."
          : "Waiting for the frame the board read to come in the preview.",
  );

  // ---- What the page shows ----------------------------------------------------------------------------------------

  const stalledFor = $derived(session && frame && movedAt ? Math.max(0, Math.round((now - movedAt) / 1000)) : 0);
  const views = $derived(frame?.views ?? 0);
  const coverage = $derived(frame?.coverage?.counts ?? []);
  const maxCount = $derived(Math.max(1, ...coverage.flat()));
  const report = $derived(result?.report ?? null);
  const unlisted = $derived(Math.max(0, views - kept.length));

  /** Verify reads the last solve or a calibration saved on the board at one size. */
  let verifySource = $state<"solve" | string>("solve");
  const savedSizes = $derived(Object.entries(saved).filter(([, c]) => c).map(([key]) => key));
  const solvedCal = $derived(readCalibration(result?.calibration));
  const vcal = $derived<Calib | null>(verifySource === "solve" ? solvedCal : readCalibration(saved[verifySource]));
  const vreport = $derived(verifySource === "solve" ? report : null);
  const canVerify = $derived(!!solvedCal || savedSizes.length > 0);

  // Where the target was in each view the solve fitted (`per_view[].camera_from_target`): its distance, and how far
  // it was turned and tilted from facing the camera, from its normal (the target's z axis) in the camera's frame.
  const poses = $derived(
    (vreport?.per_view ?? []).flatMap((v) => {
      const p = v.camera_from_target;
      if (!p) return [];
      const { w, x, y, z } = p.rotation;
      const axis = (ax: number, ay: number, az: number) => [
        (1 - 2 * (y * y + z * z)) * ax + 2 * (x * y - w * z) * ay + 2 * (x * z + w * y) * az,
        2 * (x * y + w * z) * ax + (1 - 2 * (x * x + z * z)) * ay + 2 * (y * z - w * x) * az,
        2 * (x * z - w * y) * ax + 2 * (y * z + w * x) * ay + (1 - 2 * (x * x + y * y)) * az,
      ];
      const [nx, ny, nz] = axis(0, 0, 1) as [number, number, number];
      const facing = nz < 0 ? -1 : 1;
      const deg = (r: number) => (r * 180) / Math.PI;
      return [
        {
          id: v.view_id,
          t: p.translation,
          across: axis(1, 0, 0) as [number, number, number],
          down: axis(0, 1, 0) as [number, number, number],
          turn: deg(Math.atan2(nx * facing, nz * facing)),
          tilt: deg(Math.atan2(ny * facing, nz * facing)),
        },
      ];
    }),
  );
  const span = (values: number[]) => (values.length ? { lo: Math.min(...values), hi: Math.max(...values) } : null);
  const poseSpan = $derived({ depth: span(poses.map((p) => p.t.z)), turn: span(poses.map((p) => p.turn)), tilt: span(poses.map((p) => p.tilt)) });
  /** The plots' scale: the farthest target, with room. */
  const poseReach = $derived(Math.max(0.1, ...poses.map((p) => Math.hypot(p.t.x, p.t.y, p.t.z))) * 1.15);
  $effect(() => {
    if (verifySource === "solve" && !solvedCal && savedSizes.length) verifySource = savedSizes[0]!;
  });

  // ---- Distortion drawings, from the calibration's own coefficients -------------------------------------------------

  let amp = $state<1 | 3>(1);
  let heatCanvas = $state<HTMLCanvasElement | null>(null);
  let gridCanvas = $state<HTMLCanvasElement | null>(null);
  let peakShift = $state(0);
  const CW = 320;
  const ch = $derived(vcal ? Math.round((CW * vcal.height) / vcal.width) : 200);

  function heat(t: number): string {
    const x = Math.max(0, Math.min(1, t));
    const a = x < 0.5 ? x / 0.5 : 1;
    const b = x < 0.5 ? 0 : (x - 0.5) / 0.5;
    return `rgb(${Math.round(20 + 225 * a)}, ${Math.round(40 + 130 * a - 110 * b)}, ${Math.round(90 + 40 * a - 110 * b)})`;
  }

  $effect(() => {
    const c = vcal;
    const canvas = heatCanvas;
    if (!c || !canvas || step !== "verify") return;
    const H = ch;
    canvas.width = CW;
    canvas.height = H;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const cell = 8;
    const nx = Math.ceil(CW / cell);
    const ny = Math.ceil(H / cell);
    const mags: number[] = [];
    let peak = 1e-9;
    for (let r = 0; r < ny; r++)
      for (let q = 0; q < nx; q++) {
        const [du, dv] = shiftPx(c, ((q + 0.5) / nx) * c.width, ((r + 0.5) / ny) * c.height);
        const m = Math.hypot(du, dv);
        mags.push(m);
        peak = Math.max(peak, m);
      }
    peakShift = peak;
    for (let r = 0; r < ny; r++)
      for (let q = 0; q < nx; q++) {
        ctx.fillStyle = heat(mags[r * nx + q]! / peak);
        ctx.fillRect(q * cell, r * cell, cell + 0.5, cell + 0.5);
      }
    // The principal point.
    const px = (c.cx / c.width) * CW;
    const py = (c.cy / c.height) * H;
    ctx.strokeStyle = "#fff";
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    ctx.moveTo(px - 7, py);
    ctx.lineTo(px + 7, py);
    ctx.moveTo(px, py - 7);
    ctx.lineTo(px, py + 7);
    ctx.stroke();
  });

  $effect(() => {
    const c = vcal;
    const canvas = gridCanvas;
    const a = amp;
    if (!c || !canvas || step !== "verify") return;
    const H = ch;
    canvas.width = CW;
    canvas.height = H;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const sx = CW / c.width;
    const sy = H / c.height;
    ctx.clearRect(0, 0, CW, H);
    const lines = (warp: boolean) => {
      const n = 12;
      const m = Math.max(4, Math.round((n * c.height) / c.width));
      const path = (pts: [number, number][]) => {
        ctx.beginPath();
        pts.forEach(([u, v], i) => {
          const [x, y] = warp ? warpPx(c, u, v, a) : [u, v];
          if (i) ctx.lineTo(x * sx, y * sy);
          else ctx.moveTo(x * sx, y * sy);
        });
        ctx.stroke();
      };
      for (let i = 0; i <= n; i++) path(Array.from({ length: 33 }, (_, j) => [(i / n) * c.width, (j / 32) * c.height]));
      for (let i = 0; i <= m; i++) path(Array.from({ length: 33 }, (_, j) => [(j / 32) * c.width, (i / m) * c.height]));
    };
    ctx.lineWidth = 1;
    ctx.strokeStyle = "rgba(127,127,127,0.45)";
    lines(false);
    ctx.lineWidth = 1.4;
    ctx.strokeStyle = getComputedStyle(canvas).getPropertyValue("--accent").trim() || "#38bdf8";
    lines(true);
  });

  const profile = $derived(vcal ? radialProfile(vcal) : []);
  const profileMax = $derived(Math.max(0.01, ...profile.map((p) => Math.abs(p.dr))));
  // The zero line is in the middle: barrel distortion pulls points in (negative), pincushion pushes them out.
  const profilePath = $derived(
    profile.map((p, i) => `${i ? "L" : "M"}${(34 + p.r * 276).toFixed(1)},${(60 - (p.dr / profileMax) * 48).toFixed(1)}`).join(" "),
  );
  const perView = $derived(vreport?.per_view ?? []);
  const perViewMax = $derived(Math.max(0.01, ...perView.map((v) => v.rms_px)));

  // ---- Export and the printable target -------------------------------------------------------------------------------

  let exportFormat = $state<ExportFormat>("eidos");
  const exportPlan = $derived(vcal ? exportCalibration(exportFormat, vcal, { camera: styxId || session?.camera || "camera", rmsPx: vreport?.rms_px ?? null }) : null);

  async function saveText(content: string, filename: string, mime: string, ext: string): Promise<string | null> {
    if (!IS_WEB_MODE) {
      const res = await call<{ saved: boolean; path?: string; display_path?: string }>("file.save_text", {
        title: "Save",
        suggested_name: filename,
        extensions: [ext],
        content,
      });
      return res?.saved ? (res.display_path ?? res.path ?? filename) : null;
    }
    const url = URL.createObjectURL(new Blob([content], { type: mime }));
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    return filename;
  }

  const saveExport = () =>
    act(async () => {
      const plan = exportPlan;
      if (!plan || "error" in plan) return;
      const where = await saveText(plan.content, plan.filename, "application/json", "json");
      if (where) note = { tone: "ok", text: `Calibration saved to ${where}.` };
    });

  const printable = $derived(targetSvg({ kind, cols, rows, squareMm, squaresX, squaresY, markerMm, tagMm, dictionary }));
  const savePrintable = () =>
    act(async () => {
      if ("error" in printable) return;
      const where = await saveText(printable.svg, `calibration-target-${kind}.svg`, "image/svg+xml", "svg");
      if (where) note = { tone: "ok", text: `Target saved to ${where}: print it at 100 %.` };
    });

  // ---- Where the camera sits on the robot, and a calibration from a file -------------------------------------------

  /** What became of the board's running tag graph (HeliOS: not running, running on another camera, reloaded with it,
   * not reloaded), after a sentence. */
  const graphWords = (word: string | undefined) => (word ? ` Tag graph ${word}.` : "");

  const ZERO_MOUNT: Mount = { forward: 0, left: 0, up: 0, turn: 0, tilt: 0, roll: 0 };
  let mount = $state<Mount>({ ...ZERO_MOUNT });
  /** What the board said of the mount: not asked yet, none kept, kept (and where), or no mount calls on this board. */
  let mountState = $state<{ kind: "asking" | "none" | "kept" | "absent"; path?: string; graph?: string }>({ kind: "asking" });
  $effect(() => {
    const camera = styxId;
    const board = boardId;
    if (offered !== "yes" || !camera) return;
    void (async () => {
      try {
        const answer = await call<{ transform?: Transform | null }>("board.camera.mount.get", { id: board, camera });
        if (board !== boardId || camera !== styxId) return;
        mount = answer.transform ? roundMount(transformMount(answer.transform)) : { ...ZERO_MOUNT };
        mountState = { kind: answer.transform ? "kept" : "none" };
      } catch (e) {
        if (board !== boardId || camera !== styxId) return;
        mountState = { kind: words(e).includes(NOT_OFFERED) ? "absent" : "none" };
        if (mountState.kind !== "absent") note = { tone: "err", text: `The camera's mount: ${words(e)}` };
      }
    })();
  });
  const roundMount = (m: Mount): Mount => {
    const r = (v: number, d: number) => Math.round(v * 10 ** d) / 10 ** d;
    return { forward: r(m.forward, 3), left: r(m.left, 3), up: r(m.up, 3), turn: r(m.turn, 1), tilt: r(m.tilt, 1), roll: r(m.roll, 1) };
  };
  const saveMount = () =>
    act(async () => {
      const answer = await call<{ transform?: Transform | null; path?: string; tag_graph?: string }>("board.camera.mount.set", {
        id: boardId,
        camera: styxId,
        transform: mountTransform(mount),
      });
      if (answer.transform) mount = roundMount(transformMount(answer.transform));
      mountState = { kind: "kept", path: answer.path, graph: answer.tag_graph };
      note = { tone: "ok", text: `Mount kept on the board${answer.path ? `: ${answer.path}` : ""}.${graphWords(answer.tag_graph)}` };
    });

  /** The file chosen for import, read: what it holds, or why it is not a calibration. */
  let imported = $state<{ name: string; read: Imported | { error: string } } | null>(null);
  let fileInput = $state<HTMLInputElement | null>(null);
  const importedCal = $derived(imported && !("error" in imported.read) ? imported.read : null);
  const importedView = $derived(importedCal ? readCalibration({ ...importedCal.calibration, width: importedCal.width, height: importedCal.height }) : null);

  const chooseImport = () =>
    act(async () => {
      if (IS_WEB_MODE) {
        fileInput?.click();
        return;
      }
      const res = await call<{ opened: boolean; name?: string; content?: string }>("file.open_text", {
        title: "Import a calibration",
        extensions: ["json"],
      });
      if (res?.opened && typeof res.content === "string") imported = { name: res.name ?? "file", read: importCalibration(res.content) };
    });
  async function webPicked(e: Event) {
    const file = (e.currentTarget as HTMLInputElement).files?.[0];
    if (file) imported = { name: file.name, read: importCalibration(await file.text()) };
    (e.currentTarget as HTMLInputElement).value = "";
  }
  const putImport = () =>
    act(async () => {
      const c = importedCal;
      const name = imported?.name ?? "the file";
      if (!c) return;
      const answer = await call<{ path?: string; tag_graph?: string }>("board.calibration.put", {
        id: boardId,
        camera: styxId,
        width: c.width,
        height: c.height,
        calibration: c.calibration,
      });
      note = { tone: "ok", text: `${name} saved on the board${answer.path ? `: ${answer.path}` : ""}.${graphWords(answer.tag_graph)}` };
      imported = null;
      // What the board keeps now, read back: the mode at that size says it is calibrated, and Verify offers it.
      await readSaved(c.width, c.height);
    });

  const n = (v: number | undefined, digits = 2) => (typeof v === "number" ? v.toFixed(digits) : "–");
  const sigmas = $derived.by(() => {
    const u = (vcal?.raw.uncertainty ?? null) as { kind?: string; sigma?: Record<string, unknown> } | null;
    const s = u?.sigma;
    if (!s) return null;
    const v = (key: string) => (typeof s[key] === "number" ? (s[key] as number) : undefined);
    return { kind: u?.kind ?? "", fx: v("fx"), fy: v("fy"), cx: v("cx"), cy: v("cy"), distortion: Array.isArray(s.distortion) ? (s.distortion as number[]) : [] };
  });
</script>

<section class="panel fill" style="min-height:0" data-workspace="calibration">
  <div class="ph">
    <h2>Calibration</h2>
    {#if session}
      <span class="chip ok mono" data-cal-session>{session.id}{session.width ? ` · ${session.width}×${session.height}` : ""}</span>
    {/if}
    {#if offered === "yes"}
      <span class="grow"></span>
      <div class="cal-steps" role="tablist" aria-label="Calibration steps">
        <button type="button" role="tab" class="cal-step" class:on={step === "setup"} aria-selected={step === "setup"} data-cal-step="setup" onclick={() => (step = "setup")}>
          <b>1</b> Target &amp; resolution
        </button>
        <button type="button" role="tab" class="cal-step" class:on={step === "capture"} aria-selected={step === "capture"} data-cal-step="capture" disabled={!session} onclick={() => (step = "capture")}>
          <b>2</b> Capture
        </button>
        <button type="button" role="tab" class="cal-step" class:on={step === "verify"} aria-selected={step === "verify"} data-cal-step="verify" disabled={!canVerify} onclick={() => (step = "verify")}>
          <b>3</b> Distortion &amp; verify
        </button>
      </div>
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

      {#if step === "setup"}
        <div class="cal-cols">
          <div class="cal-card">
            <h3>Target</h3>
            <div class="cal-form">
              <label class="cal-field">
                <span>Target</span>
                <select class="sel" aria-label="Target" bind:value={kind} disabled={!!session}>
                  <option value="chessboard">Chessboard</option>
                  <option value="charuco">ChArUco</option>
                  <option value="tags">Tags</option>
                </select>
              </label>
              {#if kind === "chessboard"}
                <label class="cal-field"><span>Inner corners across</span><input class="inp mono" type="number" min="2" aria-label="Inner corners across" bind:value={cols} disabled={!!session} /></label>
                <label class="cal-field"><span>Inner corners down</span><input class="inp mono" type="number" min="2" aria-label="Inner corners down" bind:value={rows} disabled={!!session} /></label>
                <label class="cal-field"><span>Square (mm)</span><input class="inp mono" type="number" min="1" step="0.1" aria-label="Square (mm)" bind:value={squareMm} disabled={!!session} /></label>
              {:else if kind === "charuco"}
                <label class="cal-field"><span>Squares across</span><input class="inp mono" type="number" min="2" aria-label="Squares across" bind:value={squaresX} disabled={!!session} /></label>
                <label class="cal-field"><span>Squares down</span><input class="inp mono" type="number" min="2" aria-label="Squares down" bind:value={squaresY} disabled={!!session} /></label>
                <label class="cal-field"><span>Square (mm)</span><input class="inp mono" type="number" min="1" step="0.1" aria-label="Square (mm)" bind:value={squareMm} disabled={!!session} /></label>
                <label class="cal-field"><span>Marker (mm)</span><input class="inp mono" type="number" min="1" step="0.1" aria-label="Marker (mm)" bind:value={markerMm} disabled={!!session} /></label>
              {:else}
                <label class="cal-field"><span>Tag side (mm)</span><input class="inp mono" type="number" min="1" step="0.1" aria-label="Tag side (mm)" bind:value={tagMm} disabled={!!session} /></label>
              {/if}
              {#if kind !== "chessboard"}
                <label class="cal-field">
                  <span>Dictionary</span>
                  <select class="sel mono" aria-label="Dictionary" bind:value={dictionary} disabled={!!session}>
                    {#each DICTIONARIES as d (d)}<option value={d}>{d}</option>{/each}
                  </select>
                </label>
              {/if}
              <label class="cal-field">
                <span>Lens</span>
                <select class="sel" aria-label="Lens" bind:value={lens} disabled={!!session}>
                  <option value="auto">Auto (best fit)</option>
                  <option value="pinhole">Pinhole</option>
                  <option value="fisheye">Fisheye</option>
                </select>
              </label>
              <label class="cal-field">
                <span>Capture</span>
                <select class="sel" aria-label="Capture" bind:value={capture} disabled={!!session}>
                  <option value="manual">When I click Capture</option>
                  <option value="auto">Every good view</option>
                </select>
              </label>
            </div>
            <div class="cal-actions">
              {#if session}
                <span class="faint">Session {session.id} runs with this target. Stop it to change the target.</span>
              {:else}
                <button type="button" class="btn pri" data-cal-start disabled={busy} onclick={start}>Start</button>
              {/if}
            </div>
          </div>

          <div class="cal-card" data-cal-resolution>
            <h3>Resolution</h3>
            {#if styxCams.length > 1}
              <label class="cal-field">
                <span>Camera</span>
                <select class="sel mono" aria-label="Camera" bind:value={camChoice} disabled={!!session}>
                  {#each styxCams as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
                </select>
              </label>
            {/if}
            {#if !styxId}
              <p class="faint">{boardName} lists no Styx camera, so its modes cannot be read here.</p>
            {:else if !modes.length}
              <p class="faint">{styxId} lists no modes.</p>
            {:else}
              <p class="faint">A calibration is for one frame size. Pick the size the pipelines run at.</p>
              <div class="cal-modes" role="radiogroup" aria-label="Camera mode">
                {#each modes as m (m.index)}
                  {@const has = saved[sizeKey(m.width, m.height)]}
                  <label class="cal-mode" class:on={modeChoice === m.index} data-cal-mode={sizeKey(m.width, m.height)}>
                    <input type="radio" name="cal-mode" value={m.index} bind:group={modeChoice} disabled={!!session} />
                    <span class="mono">{modeLabel(m)}</span>
                    {#if m.current}<span class="chip">in use</span>{/if}
                    <span class="chip" class:ok={!!has} data-cal-saved={has ? "yes" : "no"}>{has ? "calibrated" : "not calibrated"}</span>
                  </label>
                {/each}
              </div>
              <p class="cal-warn">Switching the mode changes the camera for every pipeline on {boardName}, not only for calibration.</p>
              <div class="cal-actions">
                <button type="button" class="btn quiet" data-cal-switch disabled={busy || !!session || !chosenMode || chosenMode.current} onclick={switchMode}>
                  Switch the camera to {chosenMode ? `${chosenMode.width}×${chosenMode.height}` : "this mode"}
                </button>
              </div>
            {/if}
          </div>

          <div class="cal-card" data-cal-print>
            <h3>Print the target</h3>
            {#if "error" in printable}
              <p class="faint">{printable.error}</p>
            {:else}
              <div class="cal-print">{@html printable.svg}</div>
              <div class="cal-actions">
                <span class="faint mono">{printable.wMm.toFixed(0)}×{printable.hMm.toFixed(0)} mm sheet</span>
                <span class="grow"></span>
                <button type="button" class="btn quiet" data-cal-print-save disabled={busy} onclick={savePrintable}>Save SVG</button>
              </div>
            {/if}
          </div>

          <div class="cal-card" data-cal-mount={mountState.kind}>
            <h3>Where the camera sits</h3>
            {#if mountState.kind === "absent"}
              <p class="faint">{boardName} keeps no camera mount.</p>
            {:else}
              <p class="faint">From the robot's centre on the floor, as the robot faces. The tag graph places the robot from it.</p>
              <div class="cal-form cal-form3">
                <label class="cal-field"><span>Forward (m)</span><input class="inp mono" type="number" step="0.01" aria-label="Forward (m)" bind:value={mount.forward} /></label>
                <label class="cal-field"><span>Left (m)</span><input class="inp mono" type="number" step="0.01" aria-label="Left (m)" bind:value={mount.left} /></label>
                <label class="cal-field"><span>Up (m)</span><input class="inp mono" type="number" step="0.01" aria-label="Up (m)" bind:value={mount.up} /></label>
                <label class="cal-field"><span>Turned left (°)</span><input class="inp mono" type="number" step="1" aria-label="Turned left (°)" bind:value={mount.turn} /></label>
                <label class="cal-field"><span>Tilted up (°)</span><input class="inp mono" type="number" step="1" aria-label="Tilted up (°)" bind:value={mount.tilt} /></label>
                <label class="cal-field"><span>Rolled (°)</span><input class="inp mono" type="number" step="1" aria-label="Rolled (°)" bind:value={mount.roll} /></label>
              </div>
              <div class="cal-actions">
                <span class="faint mono" data-cal-mount-state>
                  {mountState.kind === "asking" ? "asking the board…" : mountState.kind === "kept" ? `kept${mountState.graph ? ` · tag graph ${mountState.graph}` : ""}` : "none kept yet"}
                </span>
                <span class="grow"></span>
                <button type="button" class="btn quiet" data-cal-mount-save disabled={busy || mountState.kind === "asking"} onclick={saveMount}>Keep on the board</button>
              </div>
            {/if}
          </div>

          <div class="cal-card" data-cal-import>
            <h3>Import a calibration</h3>
            <p class="faint">A file from Eidos, OpenCV (JSON) or PhotonVision, for one frame size.</p>
            {#if imported && "error" in imported.read}
              <p class="err" data-cal-import-error>{imported.name}: {imported.read.error}</p>
            {:else if importedCal && importedView}
              <dl class="cal-dl mono" data-cal-import-preview>
                <dt>File</dt><dd>{imported?.name} ({formatLabel(importedCal.format)})</dd>
                <dt>Size</dt><dd>{importedCal.width}×{importedCal.height}</dd>
                <dt>Lens</dt><dd>{importedView.lens}</dd>
                <dt>fx, fy</dt><dd>{n(importedView.fx)}, {n(importedView.fy)} px</dd>
                <dt>cx, cy</dt><dd>{n(importedView.cx)}, {n(importedView.cy)} px</dd>
              </dl>
            {:else if importedCal}
              <p class="faint" data-cal-import-preview>{imported?.name}: {importedCal.width}×{importedCal.height} ({formatLabel(importedCal.format)}); the board checks its values.</p>
            {/if}
            <div class="cal-actions">
              <input type="file" accept=".json,application/json" hidden bind:this={fileInput} onchange={webPicked} />
              <button type="button" class="btn quiet" data-cal-import-choose disabled={busy} onclick={chooseImport}>Choose file…</button>
              <span class="grow"></span>
              <button type="button" class="btn pri" data-cal-import-save disabled={busy || !importedCal || !styxId} onclick={putImport}>Save on the board</button>
            </div>
          </div>
        </div>
      {:else if step === "capture" && session}
        <div class="cal-cols cal-capture">
          <div class="cal-card cal-preview-card">
            {#if styxCams.length > 1}
              <select class="sel mono" aria-label="Preview camera" bind:value={camChoice}>
                {#each styxCams as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
              </select>
            {/if}
            {#if inspected}
              {@const fw = session.width ?? inspected.image?.width ?? 4}
              {@const fh = session.height ?? inspected.image?.height ?? 3}
              <div class="cal-preview" style="aspect-ratio:{fw} / {fh}" data-cal-inspect={inspected.view_id}>
                {#if inspected.image}
                  <img src={dataUrl(inspected.image)} alt="The frame view {inspected.view_id} was kept from" />
                {:else}
                  <div class="cal-preview-empty faint">The board kept no image of this view's frame.</div>
                {/if}
                <svg viewBox="0 0 {fw} {fh}" preserveAspectRatio="none" data-cal-inspect-overlay>
                  {#each inspected.detected as d, j (j)}
                    {#if d}<circle class="cal-corner ok" cx={d[0]} cy={d[1]} r={Math.max(fw, fh) / 260} />{/if}
                  {/each}
                  {#each arrows as a, j (j)}
                    <line class="cal-arrow" x1={a.x1} y1={a.y1} x2={a.x2} y2={a.y2} stroke-width={Math.max(fw, fh) / 400} />
                  {/each}
                </svg>
              </div>
              <div class="cal-facts mono">
                <span data-cal-inspect-facts>{`view ${inspected.view_id} · ${inspected.detected.length} corners · ${
                  inspected.rms_px != null
                    ? `${inspected.rms_px.toFixed(3)} px after the last solve · arrows ×${ARROW_SCALE}`
                    : "no solve has fitted this view yet"
                }`}</span>
              </div>
              <div class="cal-actions">
                <button type="button" class="btn quiet" data-cal-live onclick={() => (inspected = null)}>Back to the live preview</button>
              </div>
            {:else}
            <div class="cal-preview" style="aspect-ratio:{session.width ?? 4} / {session.height ?? 3}" data-cal-preview>
              {#if shown}
                <img src={shown.src} alt="Camera preview" />
                {#if shown.overlay?.boards?.length && shown.overlay.width && shown.overlay.height}
                  <svg viewBox="0 0 {shown.overlay.width} {shown.overlay.height}" preserveAspectRatio="none" data-cal-overlay>
                    {#each shown.overlay.boards as b, i (i)}
                      {@const r = Math.max(shown.overlay.width, shown.overlay.height) / 220}
                      {#if b.outline?.length}
                        <polygon class="cal-outline" class:ok={b.acceptable} points={b.outline.map((p) => p.join(",")).join(" ")} stroke-width={r * 0.8} />
                      {/if}
                      {#each b.corners ?? [] as p, j (j)}
                        <circle class="cal-corner" class:ok={b.acceptable} cx={p[0]} cy={p[1]} r={r} />
                      {/each}
                    {/each}
                  </svg>
                {/if}
              {:else}
                <div class="cal-preview-empty faint">
                  {#if !cam}{boardName} lists no camera preview.{:else if streamState === "error"}The preview does not answer.{:else}Waiting for the preview…{/if}
                </div>
              {/if}
            </div>
            <div class="cal-facts mono">
              {#if latest}<span data-cal-preview-fps>preview {latest.fps} fps</span>{/if}
              <span data-cal-overlay-state>{overlayText}</span>
            </div>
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
              <span data-cal-views>{views} view{views === 1 ? "" : "s"} kept{views < MIN_VIEWS ? ` · a solve needs ${MIN_VIEWS}` : ""}</span>
              {#if frame?.detected}<span>{frame.corner_count} corners</span>{/if}
              {#if frame?.tilt_spread_deg}<span>tilt spread {frame.tilt_spread_deg.toFixed(1)}°</span>{/if}
              {#if stalledFor >= 3}
                <span class="err" data-cal-stalled>no new frame for {stalledFor} s</span>
              {/if}
            </div>
            {/if}
            <div class="cal-actions">
              <button type="button" class="btn pri" data-cal-capture disabled={busy} onclick={captureView}>Capture</button>
              <button type="button" class="btn quiet" data-cal-reset disabled={busy} onclick={reset}>Reset views</button>
              <button type="button" class="btn quiet" data-cal-solve disabled={busy || views < MIN_VIEWS} onclick={solve}>Solve</button>
              <button type="button" class="btn quiet" data-cal-save disabled={busy || !report?.pass} onclick={save}>Save</button>
              <span class="grow"></span>
              <button type="button" class="btn quiet" data-cal-stop disabled={busy} onclick={stop}>Stop</button>
            </div>
          </div>

          <div class="cal-side">
            <div class="cal-card">
              <h3>Coverage</h3>
              {#if coverage.length}
                <div class="cal-cov" data-cal-coverage style="grid-template-columns:repeat({coverage[0]?.length ?? 8}, 1fr)">
                  {#each coverage as row, y (y)}
                    {#each row as count, x (x)}
                      <span style="opacity:{count ? 0.25 + (0.75 * count) / maxCount : 0.06}" title="{count} corners"></span>
                    {/each}
                  {/each}
                </div>
                <div class="faint mono" data-cal-cells>{frame?.coverage?.cells ?? 0} of {coverage.flat().length} cells hold kept corners</div>
              {:else}
                <p class="faint">No frame yet.</p>
              {/if}
            </div>
            <div class="cal-card cal-kept">
              <h3>Kept views <span class="faint mono" data-cal-kept-count>{kept.length}</span></h3>
              {#if kept.length}
                <ul data-cal-kept>
                  {#each kept as k (k.id)}
                    <li data-cal-view={k.id}>
                      <button type="button" class="cal-view-open" class:on={inspected?.view_id === k.id} aria-label="Open view {k.id}" data-cal-open={k.id} disabled={busy} onclick={() => inspect(k.id)}>
                        {#if thumbOf(k.id)}<img src={thumbOf(k.id)} alt="" data-cal-thumb={k.id} />{:else}<span class="cal-thumb-empty"></span>{/if}
                        <span class="mono">#{k.id}</span>
                      </button>
                      <span class="mono faint">{k.rms !== undefined ? `${k.rms.toFixed(3)} px` : ""}</span>
                      <button type="button" class="btn sm quiet" aria-label="Drop view {k.id}" data-cal-drop={k.id} disabled={busy} onclick={() => dropView(k.id)}>Drop</button>
                    </li>
                  {/each}
                </ul>
              {:else}
                <p class="faint">No view kept yet.</p>
              {/if}
              {#if unlisted}
                <p class="faint" data-cal-unlisted>{unlisted} earlier view{unlisted === 1 ? " is" : "s are"} kept but not listed: the board names a view only as it keeps it, and a solve lists them all.</p>
              {/if}
            </div>
            {#if report}
              <div class="cal-card cal-report mono" data-cal-report>
                <span>{report.pass ? "Passes its checks" : `Fails: ${(report.reasons ?? []).join(", ") || report.error}`}</span>
                {#if report.fx !== undefined}
                  <span>error {n(report.rms_px, 3)} px · held out {n(report.held_out_px, 3)} px · {report.views} views</span>
                  <button type="button" class="btn sm quiet" onclick={() => ((verifySource = "solve"), (step = "verify"))}>Distortion &amp; verify</button>
                {/if}
              </div>
            {/if}
          </div>
        </div>
      {:else if step === "verify"}
        <div class="cal-verify-head">
          <label class="cal-field cal-inline">
            <span>Calibration</span>
            <select class="sel mono" aria-label="Calibration to verify" bind:value={verifySource} data-cal-source>
              {#if solvedCal}<option value="solve">Last solve ({solvedCal.width}×{solvedCal.height})</option>{/if}
              {#each savedSizes as key (key)}<option value={key}>Saved on the board at {key.replace("x", "×")}</option>{/each}
            </select>
          </label>
        </div>
        {#if !vcal}
          <p class="faint">This calibration's lens model is not one this page draws.</p>
        {:else}
          <div class="cal-grid">
            <div class="cal-card" data-cal-results>
              <h3>Results</h3>
              <dl class="cal-dl mono">
                <dt>Lens</dt><dd>{vcal.lens}{vreport?.lens_source ? ` (${vreport.lens_source})` : ""}</dd>
                <dt>Size</dt><dd>{vcal.width}×{vcal.height}</dd>
                <dt>fx, fy</dt><dd>{n(vcal.fx)}, {n(vcal.fy)} px</dd>
                <dt>cx, cy</dt><dd>{n(vcal.cx)}, {n(vcal.cy)} px</dd>
                {#each coefficientList(vcal) as k (k.name)}<dt>{k.name}</dt><dd>{k.value.toFixed(5)}</dd>{/each}
                {#if vreport}
                  <dt>Field of view</dt><dd>{n(vreport.fov_horizontal_deg, 1)}° × {n(vreport.fov_vertical_deg, 1)}° ({n(vreport.fov_diagonal_deg, 1)}° diagonal)</dd>
                  <dt>Checks</dt><dd class:err={!vreport.pass}>{vreport.pass ? "pass" : (vreport.reasons ?? []).join(", ")}</dd>
                  <dt>Fit</dt><dd>{vreport.iterations ?? "–"} iterations{vreport.converged === false ? ", not converged" : ""}</dd>
                {/if}
              </dl>
            </div>

            <div class="cal-card" data-cal-uncertainty>
              <h3>Uncertainty</h3>
              <dl class="cal-dl mono">
                {#if vreport?.focal_sigma !== undefined}
                  <dt>Focal σ</dt><dd>{(vreport.focal_sigma * 100).toFixed(2)} % ({n(vreport.focal_sigma * vcal.fx)} px)</dd>
                {/if}
                {#if vreport?.principal_sigma_px}
                  <dt>Centre σ</dt><dd>{n(vreport.principal_sigma_px[0])}, {n(vreport.principal_sigma_px[1])} px</dd>
                {/if}
                {#if vreport?.focal_asymmetry !== undefined}
                  <dt>fx/fy differ</dt><dd>{(vreport.focal_asymmetry * 100).toFixed(2)} %</dd>
                {/if}
                {#if sigmas}
                  <dt>σ fx, fy</dt><dd>{n(sigmas.fx)}, {n(sigmas.fy)} px</dd>
                  <dt>σ cx, cy</dt><dd>{n(sigmas.cx)}, {n(sigmas.cy)} px</dd>
                  {#if sigmas.distortion.length}<dt>σ coefficients</dt><dd>{sigmas.distortion.map((s) => s.toFixed(4)).join(" ")}</dd>{/if}
                  <dt>Kind</dt><dd>{sigmas.kind}</dd>
                {/if}
                {#if !vreport && !sigmas}<dt>–</dt><dd>This calibration carries no uncertainty.</dd>{/if}
              </dl>
            </div>

            <div class="cal-card" data-cal-errors>
              <h3>Error per view</h3>
              {#if vreport}
                <div class="mono cal-small">rms {n(vreport.rms_px, 3)} px · mean {n(vreport.mean_px, 3)} px · held out {n(vreport.held_out_px, 3)} px</div>
                <p class="faint cal-small">Held out: the error on views the fit did not use. Near the rms means the fit generalises.</p>
                <div class="cal-bars" data-cal-bars>
                  {#each perView as v (v.view_id)}
                    <span class="cal-bar" style="height:{(v.rms_px / perViewMax) * 100}%" title="view {v.view_id}: {v.rms_px.toFixed(3)} px"></span>
                  {/each}
                </div>
                <div class="faint mono cal-small">{perView.length} views · tallest {perViewMax.toFixed(3)} px</div>
              {:else}
                <p class="faint">A saved calibration keeps no per-view errors. Solve again to see them.</p>
              {/if}
            </div>

            <div class="cal-card" data-cal-export>
              <h3>Export</h3>
              <label class="cal-field">
                <span>Format</span>
                <select class="sel" aria-label="Export format" bind:value={exportFormat}>
                  {#each EXPORT_FORMATS as f (f.id)}<option value={f.id}>{f.label}</option>{/each}
                </select>
              </label>
              {#if exportPlan && "error" in exportPlan}
                <p class="faint">{exportPlan.error}</p>
              {:else if exportPlan}
                <div class="faint mono cal-small">{exportPlan.filename}</div>
              {/if}
              <div class="cal-actions">
                <button type="button" class="btn pri" data-cal-export-save disabled={busy || !exportPlan || "error" in exportPlan} onclick={saveExport}>Save file</button>
              </div>
            </div>
            <div class="cal-card" data-cal-heatmap>
              <h3>Distortion</h3>
              <canvas bind:this={heatCanvas} width={CW} height={ch} class="cal-canvas"></canvas>
              <div class="faint mono cal-small">how far the lens moves each pixel · up to {peakShift.toFixed(1)} px · + principal point</div>
            </div>

            <div class="cal-card" data-cal-warp>
              <h3>
                Straight lines through the lens
                <span class="grow"></span>
                <span class="cal-seg">
                  <button type="button" class="btn sm" class:quiet={amp !== 1} onclick={() => (amp = 1)}>1×</button>
                  <button type="button" class="btn sm" class:quiet={amp !== 3} onclick={() => (amp = 3)}>3×</button>
                </span>
              </h3>
              <canvas bind:this={gridCanvas} width={CW} height={ch} class="cal-canvas"></canvas>
              <div class="faint mono cal-small">grey: straight · colour: as the camera sees them{amp === 3 ? " (shift ×3)" : ""}</div>
            </div>

            <div class="cal-card" data-cal-poses>
              <h3>Target poses</h3>
              {#if poses.length}
                {@const R = poseReach}
                <div class="cal-poses">
                  <svg viewBox="{-R} {-0.05 * R} {2 * R} {1.1 * R}" aria-label="The target in each view, from above" data-cal-poses-above>
                    <line class="axis" x1="0" y1="0" x2="0" y2={R} />
                    <polygon class="cal-cam" points="0,0 {-0.06 * R},{-0.04 * R} {0.06 * R},{-0.04 * R}" />
                    {#each poses as p (p.id)}
                      {@const h = 0.07 * R}
                      <line class="cal-pose" x1={p.t.x - p.across[0] * h} y1={p.t.z - p.across[2] * h} x2={p.t.x + p.across[0] * h} y2={p.t.z + p.across[2] * h} stroke-width={0.012 * R} data-cal-pose={p.id} />
                    {/each}
                  </svg>
                  <svg viewBox="{-0.05 * R} {-R / 2} {1.1 * R} {R}" aria-label="The target in each view, from the side">
                    <line class="axis" x1="0" y1="0" x2={R} y2="0" />
                    <polygon class="cal-cam" points="0,0 {-0.04 * R},{-0.06 * R} {-0.04 * R},{0.06 * R}" />
                    {#each poses as p (p.id)}
                      {@const h = 0.07 * R}
                      <line class="cal-pose" x1={p.t.z - p.down[2] * h} y1={p.t.y - p.down[1] * h} x2={p.t.z + p.down[2] * h} y2={p.t.y + p.down[1] * h} stroke-width={0.012 * R} />
                    {/each}
                  </svg>
                </div>
                <div class="faint mono cal-small cal-poses-legend"><span>from above</span><span>from the side</span></div>
                {#if poseSpan.depth && poseSpan.turn && poseSpan.tilt}
                  <dl class="cal-dl mono" data-cal-pose-span>
                    <dt>Distance</dt><dd>{n(poseSpan.depth.lo)} to {n(poseSpan.depth.hi)} m</dd>
                    <dt>Turned</dt><dd>{n(poseSpan.turn.lo, 0)}° to {n(poseSpan.turn.hi, 0)}°</dd>
                    <dt>Tilted</dt><dd>{n(poseSpan.tilt.lo, 0)}° to {n(poseSpan.tilt.hi, 0)}°</dd>
                  </dl>
                {/if}
              {:else}
                <p class="faint">{vreport ? "This solve gives no pose per view." : "A saved calibration keeps no views. Solve again to see where the target was."}</p>
              {/if}
            </div>

            <div class="cal-card" data-cal-radial>
              <h3>Radial profile</h3>
              <svg viewBox="0 0 320 124" class="cal-radial" aria-label="Radial distortion">
                <line x1="34" y1="60" x2="310" y2="60" class="axis" />
                <line x1="34" y1="12" x2="34" y2="108" class="axis" />
                <path d={profilePath} class="curve" data-cal-radial-curve />
                <text x="30" y="15" class="lbl" text-anchor="end">+{profileMax.toFixed(1)}</text>
                <text x="30" y="63" class="lbl" text-anchor="end">0</text>
                <text x="30" y="111" class="lbl" text-anchor="end">−{profileMax.toFixed(1)}</text>
                <text x="34" y="121" class="lbl">centre</text>
                <text x="310" y="121" class="lbl" text-anchor="end">far corner</text>
              </svg>
              <div class="faint mono cal-small">radial shift (px) from the principal point out to the far corner</div>
            </div>

          </div>
        {/if}
      {/if}
    </div>
  {/if}
</section>

<style>
  .grow {
    flex: 1;
  }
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
  .cal-steps {
    display: flex;
    gap: 2px;
  }
  .cal-step {
    font: inherit;
    font-size: 12px;
    padding: 4px 10px;
    border: 1px solid var(--line);
    border-radius: 2px;
    background: transparent;
    color: var(--fg-muted);
    cursor: pointer;
  }
  .cal-step b {
    font-weight: 700;
    margin-right: 4px;
  }
  .cal-step.on {
    color: var(--fg);
    border-color: var(--accent, #38bdf8);
  }
  .cal-step:disabled {
    opacity: 0.45;
    cursor: default;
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
  .cal-cols {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
    gap: 10px;
    align-items: start;
  }
  .cal-capture {
    grid-template-columns: minmax(360px, 2fr) minmax(260px, 1fr);
  }
  .cal-side {
    display: grid;
    gap: 10px;
  }
  .cal-card {
    display: grid;
    gap: 8px;
    padding: 10px;
    border: 1px solid var(--line);
    border-radius: 2px;
    align-content: start;
    min-width: 0;
  }
  .cal-card h3 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
  }
  .cal-card p {
    margin: 0;
    font-size: 12px;
  }
  .cal-form {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 8px 12px;
    align-items: end;
  }
  .cal-view-open {
    min-width: 0;
    overflow: hidden;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 2px;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  .cal-view-open.on {
    border-color: var(--accent);
  }
  .cal-view-open img,
  .cal-thumb-empty {
    display: block;
    width: 28px;
    height: 21px;
    object-fit: cover;
    border-radius: 2px;
    background: var(--line);
  }
  .cal-arrow {
    stroke: var(--err, #c0392b);
  }
  .cal-poses {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .cal-poses svg {
    width: 100%;
    height: 110px;
  }
  .cal-poses .axis {
    stroke: var(--line);
    stroke-width: 0.004;
    vector-effect: non-scaling-stroke;
  }
  .cal-poses-legend {
    display: grid;
    grid-template-columns: 1fr 1fr;
    text-align: center;
  }
  .cal-pose {
    stroke: var(--accent);
    stroke-linecap: round;
  }
  .cal-cam {
    fill: var(--fg-muted);
  }
  .cal-form3 {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  .cal-field {
    display: grid;
    gap: 3px;
    font-size: 12px;
    color: var(--fg-muted);
  }
  .cal-inline {
    grid-template-columns: auto minmax(220px, 320px);
    align-items: center;
    gap: 8px;
  }
  .cal-modes {
    display: grid;
    gap: 3px;
  }
  .cal-mode {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 6px;
    border: 1px solid var(--line);
    border-radius: 2px;
    font-size: 12px;
    cursor: pointer;
  }
  .cal-mode.on {
    border-color: var(--accent, #38bdf8);
  }
  .cal-mode .mono {
    flex: 1;
  }
  .cal-warn {
    color: var(--warn, #c98a1b);
  }
  .cal-print {
    background: #fff;
    border: 1px solid var(--line);
    height: 180px;
    display: grid;
    place-items: center;
    overflow: hidden;
  }
  .cal-print :global(svg) {
    width: 100%;
    height: 100%;
  }
  .cal-preview {
    position: relative;
    width: 100%;
    max-height: 52vh;
    background: #0b0f17;
    border-radius: 2px;
    overflow: hidden;
  }
  .cal-preview img,
  .cal-preview svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .cal-preview img {
    object-fit: fill;
  }
  .cal-preview-empty {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font-size: 12px;
  }
  .cal-outline {
    fill: none;
    stroke: var(--warn, #c98a1b);
  }
  .cal-outline.ok {
    stroke: var(--ok, #2e9d5b);
  }
  .cal-corner {
    fill: var(--warn, #c98a1b);
  }
  .cal-corner.ok {
    fill: var(--ok, #2e9d5b);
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
    grid-auto-rows: 14px;
    gap: 1px;
    max-width: 240px;
  }
  .cal-cov span {
    background: var(--accent, #38bdf8);
    border-radius: 1px;
  }
  /* Every kept view in sight: two to a row, no inner scroll. */
  .cal-kept ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 2px 10px;
  }
  .cal-kept li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 4px;
    font-size: 11.5px;
    white-space: nowrap;
  }
  .cal-actions {
    display: flex;
    gap: 6px;
    align-items: center;
    font-size: 12px;
  }
  .cal-report {
    font-size: 12px;
    gap: 4px;
  }
  .cal-verify-head {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  .cal-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 10px;
    align-items: start;
  }
  .cal-dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px 12px;
    margin: 0;
    font-size: 12px;
  }
  .cal-dl dt {
    color: var(--fg-muted);
  }
  .cal-dl dd {
    margin: 0;
  }
  .cal-small {
    font-size: 11px;
  }
  .cal-bars {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 70px;
    border-bottom: 1px solid var(--line);
  }
  .cal-bar {
    flex: 1;
    min-width: 2px;
    background: var(--accent, #38bdf8);
  }
  .cal-canvas {
    width: 100%;
    height: auto;
    max-height: 200px;
    object-fit: contain;
    border-radius: 2px;
    background: #0b0f17;
  }
  .cal-seg {
    display: inline-flex;
    gap: 2px;
  }
  .cal-radial {
    width: 100%;
    height: auto;
  }
  .cal-radial .axis {
    stroke: var(--line);
    stroke-width: 1;
  }
  .cal-radial .curve {
    fill: none;
    stroke: var(--accent, #38bdf8);
    stroke-width: 1.6;
  }
  .cal-radial .lbl {
    fill: var(--fg-muted);
    font-size: 11px;
    font-family: var(--mono, monospace);
  }
</style>
