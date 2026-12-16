<script lang="ts">
  // Live Camera Color & White Balance Calibration Studio (`#/color`):
  // - Auto-discovers cameras across all online boards & selects the first board WITH cameras (zero flicker/layout jumps!)
  // - Prominent clean Board + Camera picker in the header
  // - Click-and-drag Box ROI tool directly on the live stream with 4 draggable corners, Chart Type selector
  //   (Macbeth 24, Nano, Passport, Spyder), and 0°/90°/180°/270° rotation
  // - Neutral White / Gray Card Eyedropper sampling directly on the live video feed; it and the ROI solve move the
  //   board's red and blue gains from the gains in force
  // - White balance (AWB, temperature, red/blue gain) and tone (saturation, contrast): each slider sets the board's
  //   Styx control at once (`styx.set_control`) and shows what the board reads back. The picture is the camera's
  //   own: nothing is drawn over it, so a control that changes nothing shows at once (the user, 2026-12-03: the
  //   sliders "do nothing", when they moved only a filter on the preview).
  import { untrack } from "svelte";
  import Page from "../ui/Page.svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import HelpTip from "../ui/HelpTip.svelte";
  import { call } from "../api/client";
  import { inventory, topic } from "../stores/app.svelte";
  import { nameOf } from "../devices/state";
  import type { BoardCamera, BoardView } from "../board/types";
  import { cameraTitle } from "../board/types";
  import { openPopoutStream, startCameraStream, styxCameraId } from "./cameraStream";
  import {
    VIRTUAL_BOARD_ID,
    persistVirtualCam,
    virtualCam,
  } from "./virtualCamera.svelte";
  import type { Device } from "../api/types";

  type ChartKind = "macbeth24" | "nano" | "passport" | "spyder";
  const CHARTS: Record<ChartKind, { label: string; cols: number; rows: number; refNeutralIdx: number }> = {
    macbeth24: { label: "Macbeth 24 (6×4)", cols: 6, rows: 4, refNeutralIdx: 19 },
    nano:      { label: "ColorChecker Nano (6×4)", cols: 6, rows: 4, refNeutralIdx: 19 },
    passport:  { label: "ColorChecker Passport (6×4)", cols: 6, rows: 4, refNeutralIdx: 19 },
    spyder:    { label: "Datacolor SpyderCheckr (8×6)", cols: 8, rows: 6, refNeutralIdx: 42 },
  };

  type Pt = { x: number; y: number }; // normalized 0..100 % of stage

  const onlineBoards = $derived(
    inventory().devices.filter(
      (d) => d.identity.state === "running" && d.role !== "controller" && d.presence === "online",
    ),
  );

  // Open all online boards while on Color Calibration so we discover which boards actually have cameras
  const onlineBoardKey = $derived(onlineBoards.map((b) => b.id).sort().join(","));
  // An open is a lease the app keeps for 12 s (`KEEP_FOR`, board.rs): each listed board is asked again every 4 s, as
  // the Board page asks, and closed when it leaves the list or the page closes. Asked once, the lease ran out and the
  // board's cameras were gone from the page (Raze #2, 2026-12-05).
  const opened = new Set<string>();
  $effect(() => {
    const ids = new Set(onlineBoardKey ? onlineBoardKey.split(",") : []);
    for (const id of [...opened]) {
      if (ids.has(id)) continue;
      opened.delete(id);
      void call("board.close", { id }).catch(() => {});
    }
    const ask = () => {
      for (const id of ids) void call("board.open", { id }).catch(() => {});
    };
    for (const id of ids) opened.add(id);
    ask();
    const timer = window.setInterval(() => {
      if (!document.hidden) ask();
    }, 4000);
    return () => window.clearInterval(timer);
  });
  $effect(() => () => {
    for (const id of opened) void call("board.close", { id }).catch(() => {});
    opened.clear();
  });

  const VIRTUAL_DEVICE: Device = {
    id: VIRTUAL_BOARD_ID,
    key: { family: "virtual", serial: "studio" },
    name: "Virtual Camera Studio (Offline)",
    role: null,
    presence: "online",
    health: "ok",
    first_seen_ms: 0,
    last_seen_ms: 0,
    label: "Virtual Camera Studio",
    robot: null,
    shown: [],
    offers_reported: false,
    model_name: "Virtual Camera Studio",
    default_version: null,
    serial: "studio",
    ip: null,
    mdns_host: null,
    app_url: null,
    identity: {
      key: { family: "virtual", serial: "studio" },
      model: "Virtual Camera Studio",
      name: "Virtual Camera Studio (Offline)",
      state: "running",
      lemnos: { state: "absent" },
      versions: {},
      link: "virtual",
      address: "local",
      attributes: {},
    },
    links: [],
  };

  // Collect cameras across online boards (including real `helios-sim` virtual boards in BOARDS & SENSORS).
  const boardsWithMeta = $derived.by(() =>
    onlineBoards.map((b) => {
      const bv = topic<BoardView>(`board:${b.id}`);
      return { board: b, cameras: (bv?.cameras ?? []) as BoardCamera[], bv };
    }),
  );

  let userPickedBoard = $state(false);
  let selectedBoardId = $state("");
  let selectedCamId = $state("");
  let camSrc = $state<string | null>(null);
  let camStatus = $state<"waiting" | "live" | "error">("waiting");
  /** The frame rate of the stream while it is live; null when it is not. */
  let streamFps = $state<number | null>(null);
  let naturalRes = $state("");
  let imgEl = $state<HTMLImageElement | null>(null);
  let stageEl = $state<HTMLDivElement | null>(null);

  // Auto-select the first online board WITH discovered cameras unless the user manually switched
  $effect(() => {
    const withCams = boardsWithMeta.find((x) => x.cameras.length > 0);
    if (!userPickedBoard && withCams && selectedBoardId !== withCams.board.id) {
      selectedBoardId = withCams.board.id;
      selectedCamId = withCams.cameras[0]?.id ?? "";
      return;
    }
    if (!selectedBoardId && onlineBoards.length > 0) {
      selectedBoardId = onlineBoards[0]!.id;
    }
  });

  const activeEntry = $derived(boardsWithMeta.find((x) => x.board.id === selectedBoardId) ?? boardsWithMeta[0]);
  const boardTopic = $derived(activeEntry?.bv);
  const cameras = $derived<BoardCamera[]>(activeEntry?.cameras ?? []);
  // The first real camera, as on the Cameras page: Styx's first, else a PhotonVision stream.
  const activeCamera = $derived(
    cameras.find((c) => c.id === selectedCamId) ??
      cameras.find((c) => (c.kind === "topic" && c.styx) || c.kind === "http") ??
      cameras[0] ??
      null,
  );
  // The Styx camera, as Styx's listing names it; a camera Styx does not list takes no `styx.set_control`.
  const styxTargetId = $derived(styxCameraId(activeCamera));
  const hasStyxSetControl = $derived(styxTargetId.length > 0);

  // Primitive stream key — ZERO flicker on unrelated topic updates!
  const activeCamKey = $derived(
    activeCamera && selectedBoardId
      ? `${selectedBoardId}|${activeCamera.id}|${activeCamera.kind === "http" ? activeCamera.url : activeCamera.topic}`
      : "",
  );

  $effect(() => {
    const key = activeCamKey;
    if (!key) {
      camStatus = "waiting";
      return;
    }
    const cam = untrack(() => activeCamera);
    const bid = untrack(() => selectedBoardId);
    if (!cam || !bid) return;
    // A new camera starts with nothing shown until its own frames arrive.
    camSrc = null;
    naturalRes = "";
    streamFps = null;
    camStatus = "waiting";
    return startCameraStream(bid, cam, (u) => {
      camStatus = u.status;
      streamFps = u.status === "live" ? u.fps : null;
      if (u.status === "live" && u.src) camSrc = u.src;
      else if (u.status !== "live") camSrc = null;
    });
  });

  // Interactive Box ROI + Draggable 4-Corner Quad + Eyedropper state
  let tool = $state<"roi" | "eyedropper">("roi");
  let chartKind = $state<ChartKind>("macbeth24");
  let chartRot = $state<0 | 90 | 180 | 270>(0);
  // 4 corners [TL, TR, BR, BL] in 0..100% stage coordinates
  let corners = $state<[Pt, Pt, Pt, Pt]>([
    { x: 24, y: 24 },
    { x: 76, y: 24 },
    { x: 76, y: 76 },
    { x: 24, y: 76 },
  ]);
  // The box is drawn only once the person starts one (or asks to solve with none): an opened page shows the camera's
  // picture clean (the user, 2026-12-11: a chart grid over the picture on opening "looks bad").
  let boxShown = $state(false);
  let roiDrag = $state<
    | null
    | { mode: "draw"; startX: number; startY: number }
    | { mode: "corner"; idx: 0 | 1 | 2 | 3 }
    | { mode: "move"; startX: number; startY: number; orig: [Pt, Pt, Pt, Pt] }
  >(null);

  let sampledRgb = $state<[number, number, number] | null>(null);
  let sampledAt = $state<{ xPct: number; yPct: number } | null>(null);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  // White balance and tone as the board holds them, read from Styx (`styx.controls`, and `styx.list` for the gains
  // and temperature in force while AWB runs); every slider sets the board's own control and shows what it reads back.
  // The page draws nothing over the picture: what the camera sends is what is shown. Gamma and a colour matrix are
  // not on it: Styx has no control for either.
  type Wb = {
    /** Auto white balance as the board reports it; undefined when it does not say. */
    awb?: boolean;
    /** Red and blue gains in force, in thousandths of green's (`wb_gains`). */
    redMilli?: number;
    blueMilli?: number;
    /** The temperature in force: AWB's estimate, or the one set (`colour_temperature`). */
    tempK?: number;
    saturation?: number;
    contrast?: number;
  };
  let wb = $state<Wb | null>(null);
  let wbBusy = $state(false);

  const chartDef = $derived(CHARTS[chartKind]);
  const gridCols = $derived(chartRot === 90 || chartRot === 270 ? chartDef.rows : chartDef.cols);
  const gridRows = $derived(chartRot === 90 || chartRot === 270 ? chartDef.cols : chartDef.rows);

  const num = (v: unknown): number | undefined => {
    const n = typeof v === "string" ? Number(v.trim()) : v;
    return typeof n === "number" && Number.isFinite(n) ? n : undefined;
  };

  /** Reads the board's white balance and tone into `wb`. A failed read clears it: nothing is shown that the board did
   *  not say in this read. Returns whether the read came back. */
  async function readWb(): Promise<boolean> {
    const board = selectedBoardId;
    const camera = styxTargetId;
    if (!board || !camera) {
      wb = null;
      return false;
    }
    if (board === VIRTUAL_BOARD_ID) {
      const tempNorm = Math.max(0.4, Math.min(2.4, virtualCam.colorTempK / 5600));
      wb = {
        awb: false,
        redMilli: Math.round(1000 * (2 - tempNorm + virtualCam.tint * 0.2)),
        blueMilli: Math.round(1000 * (tempNorm + virtualCam.tint * 0.2)),
        tempK: virtualCam.colorTempK,
        saturation: Number(Math.max(0, Math.min(4, 1 + virtualCam.exposureEv * 0.4)).toFixed(2)),
        contrast: Number(Math.max(0, Math.min(4, virtualCam.gain)).toFixed(2)),
      };
      return true;
    }
    try {
      const [controlsRaw, listRaw] = await Promise.all([
        call<string>("board.action", { id: board, action: "styx.controls", args: JSON.stringify({ camera }) }),
        call<string>("board.action", { id: board, action: "styx.list", args: "{}" }),
      ]);
      if (board !== selectedBoardId || camera !== styxTargetId) return false;
      const parse = (raw: unknown) => (typeof raw === "string" ? JSON.parse(raw) : raw) as any;
      const standard: any[] = parse(controlsRaw)?.standard ?? [];
      const held = (name: string) => standard.find((c) => c?.name === name)?.value;
      const summary = (parse(listRaw)?.cameras ?? []).find((c: any) => c?.id === camera);
      const gains = Array.isArray(summary?.wb_gains) ? summary.wb_gains : [];
      const manualMilli = (name: string) => (held(name)?.kind === "manual" ? num(held(name)?.value) : undefined);
      const awbHeld = held("awb")?.value;
      wb = {
        awb: typeof awbHeld === "boolean" ? awbHeld : undefined,
        redMilli: num(gains[0]) ?? manualMilli("red_gain"),
        blueMilli: num(gains[1]) ?? manualMilli("blue_gain"),
        tempK: num(summary?.colour_temperature) ?? num(held("colour_temperature")?.value),
        saturation: num(held("saturation")?.value),
        contrast: num(held("contrast")?.value),
      };
      return true;
    } catch {
      // The next read tries again.
      wb = null;
      return false;
    }
  }

  // Read while the page is open on a Styx camera, once a second, as the Cameras page reads its listing.
  $effect(() => {
    // Another camera's values are not kept: clear until this camera's read comes back.
    wb = null;
    if (!selectedBoardId || !styxTargetId) return;
    void readWb();
    const timer = window.setInterval(() => {
      if (!document.hidden && !wbBusy) void readWb();
    }, 1000);
    return () => window.clearInterval(timer);
  });

  type Wire = { kind: "bool"; value: boolean } | { kind: "int" | "float"; value: number };

  /** Sets the board's controls in order, then reads back and says what the board holds. */
  async function setControls(calls: [string, Wire][], said: () => string): Promise<void> {
    if (!selectedBoardId || !styxTargetId) return;
    wbBusy = true;
    try {
      if (selectedBoardId === VIRTUAL_BOARD_ID) {
        for (const [name, value] of calls) {
          if (name === "colour_temperature" && typeof value.value === "number") {
            virtualCam.colorTempK = Math.max(2500, Math.min(8500, Math.round(value.value)));
          } else if (name === "red_gain" && typeof value.value === "number") {
            const ratio = value.value / 1000;
            virtualCam.colorTempK = Math.max(2500, Math.min(8500, Math.round(5600 * (2 - ratio))));
          } else if (name === "blue_gain" && typeof value.value === "number") {
            const ratio = value.value / 1000;
            virtualCam.colorTempK = Math.max(2500, Math.min(8500, Math.round(5600 * ratio)));
          } else if (name === "contrast" && typeof value.value === "number") {
            virtualCam.gain = Math.max(0.5, Math.min(4.0, value.value));
          } else if (name === "saturation" && typeof value.value === "number") {
            virtualCam.exposureEv = Math.max(-2.5, Math.min(2.5, (value.value - 1) * 1.25));
          }
        }
        persistVirtualCam();
        await readWb();
        notice = { tone: "ok", text: said() };
        return;
      }
      for (const [name, value] of calls) {
        await call("board.action", {
          id: selectedBoardId,
          action: "styx.set_control",
          args: JSON.stringify({ camera: styxTargetId, name, value }),
        });
      }
      const back = await readWb();
      notice = back ? { tone: "ok", text: said() } : { tone: "err", text: "The board did not read its controls back." };
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
      await readWb();
    } finally {
      wbBusy = false;
    }
  }

  const gainText = (milli?: number) => (milli === undefined ? "—" : `${(milli / 1000).toFixed(2)}×`);
  const fixed2 = (v?: number) => (v === undefined ? "—" : v.toFixed(2));
  const GAIN_MIN = 250;
  const GAIN_MAX = 8000;
  const clampGain = (milli: number) => Math.round(Math.max(GAIN_MIN, Math.min(GAIN_MAX, milli)));

  /** Red and blue gains moved by the factors that make the sampled colour neutral, from the gains in force. */
  async function balanceBy(rFactor: number, bFactor: number, what: string) {
    if (wb?.redMilli === undefined || wb?.blueMilli === undefined) {
      notice = { tone: "info", text: "The board does not say its gains in force yet; try again in a moment." };
      return;
    }
    const red = clampGain(wb.redMilli * rFactor);
    const blue = clampGain(wb.blueMilli * bFactor);
    await setControls(
      [
        ["red_gain", { kind: "int", value: red }],
        ["blue_gain", { kind: "int", value: blue }],
      ],
      () => `${what} → board holds red ${gainText(wb?.redMilli)}, blue ${gainText(wb?.blueMilli)}${wb?.awb ? " (AWB on)" : ""}.`,
    );
  }

  // Bilinear interpolation inside the 4-corner quad [TL, TR, BR, BL]
  function bilerp(u: number, v: number): Pt {
    const [tl, tr, br, bl] = corners;
    const topX = tl.x + (tr.x - tl.x) * u;
    const topY = tl.y + (tr.y - tl.y) * u;
    const botX = bl.x + (br.x - bl.x) * u;
    const botY = bl.y + (br.y - bl.y) * u;
    return { x: topX + (botX - topX) * v, y: topY + (botY - topY) * v };
  }

  function stagePct(e: PointerEvent): Pt {
    const rect = stageEl?.getBoundingClientRect();
    if (!rect || rect.width <= 0 || rect.height <= 0) return { x: 50, y: 50 };
    return {
      x: Math.max(1, Math.min(99, ((e.clientX - rect.left) / rect.width) * 100)),
      y: Math.max(1, Math.min(99, ((e.clientY - rect.top) / rect.height) * 100)),
    };
  }

  function onStagePointerDown(e: PointerEvent) {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("[data-roi-corner], [data-roi-body]")) return;
    if (tool === "eyedropper") {
      sampleEyedropperAt(e);
      return;
    }
    const p = stagePct(e);
    boxShown = true;
    roiDrag = { mode: "draw", startX: p.x, startY: p.y };
    corners = [p, { ...p }, { ...p }, { ...p }];
  }

  function onStagePointerMove(e: PointerEvent) {
    if (!roiDrag) return;
    const p = stagePct(e);
    if (roiDrag.mode === "draw") {
      const x1 = Math.min(roiDrag.startX, p.x);
      const y1 = Math.min(roiDrag.startY, p.y);
      const x2 = Math.max(roiDrag.startX, p.x);
      const y2 = Math.max(roiDrag.startY, p.y);
      corners = [
        { x: x1, y: y1 },
        { x: x2, y: y1 },
        { x: x2, y: y2 },
        { x: x1, y: y2 },
      ];
    } else if (roiDrag.mode === "corner") {
      const idx = roiDrag.idx;
      const next = corners.map((c, i) => (i === idx ? p : c)) as [Pt, Pt, Pt, Pt];
      corners = next;
    } else if (roiDrag.mode === "move") {
      const dx = p.x - roiDrag.startX;
      const dy = p.y - roiDrag.startY;
      corners = roiDrag.orig.map((c) => ({
        x: Math.max(1, Math.min(99, c.x + dx)),
        y: Math.max(1, Math.min(99, c.y + dy)),
      })) as [Pt, Pt, Pt, Pt];
    }
  }

  /** A corner handle moved by the arrow keys, a hundredth of the picture at a time (five with Shift). */
  function onCornerKey(e: KeyboardEvent, idx: number) {
    const step = e.shiftKey ? 5 : 1;
    const dx = e.key === "ArrowLeft" ? -step : e.key === "ArrowRight" ? step : 0;
    const dy = e.key === "ArrowUp" ? -step : e.key === "ArrowDown" ? step : 0;
    if (!dx && !dy) return;
    e.preventDefault();
    const within = (v: number) => Math.max(0, Math.min(100, v));
    corners = corners.map((c, i) => (i === idx ? { x: within(c.x + dx), y: within(c.y + dy) } : c)) as [Pt, Pt, Pt, Pt];
  }

  function onStagePointerUp() {
    if (roiDrag?.mode === "draw") {
      const w = Math.abs(corners[1].x - corners[0].x);
      const h = Math.abs(corners[2].y - corners[1].y);
      if (w < 4 || h < 4) {
        // Click without drag -> snap a clean centered ROI box around that point
        const cx = corners[0].x;
        const cy = corners[0].y;
        const hw = 22;
        const hh = 18;
        corners = [
          { x: Math.max(4, cx - hw), y: Math.max(4, cy - hh) },
          { x: Math.min(96, cx + hw), y: Math.max(4, cy - hh) },
          { x: Math.min(96, cx + hw), y: Math.min(96, cy + hh) },
          { x: Math.max(4, cx - hw), y: Math.min(96, cy + hh) },
        ];
      }
    }
    roiDrag = null;
  }

  function sampleImagePixel(stageX: number, stageY: number): [number, number, number] | null {
    if (!imgEl || !stageEl || !camSrc || imgEl.naturalWidth === 0) return null;
    const sRect = stageEl.getBoundingClientRect();
    const iRect = imgEl.getBoundingClientRect();
    const clientX = sRect.left + (stageX / 100) * sRect.width;
    const clientY = sRect.top + (stageY / 100) * sRect.height;
    const u = (clientX - iRect.left) / Math.max(1, iRect.width);
    const v = (clientY - iRect.top) / Math.max(1, iRect.height);
    if (u < 0 || u > 1 || v < 0 || v > 1) return null;
    const canvas = document.createElement("canvas");
    canvas.width = 7;
    canvas.height = 7;
    const ctx = canvas.getContext("2d");
    if (!ctx) return null;
    const sx = Math.max(0, Math.min(imgEl.naturalWidth - 7, Math.round(u * imgEl.naturalWidth) - 3));
    const sy = Math.max(0, Math.min(imgEl.naturalHeight - 7, Math.round(v * imgEl.naturalHeight) - 3));
    ctx.drawImage(imgEl, sx, sy, 7, 7, 0, 0, 7, 7);
    const data = ctx.getImageData(0, 0, 7, 7).data;
    let r = 0, g = 0, b = 0, n = 0;
    for (let i = 0; i < data.length; i += 4) {
      r += data[i]!;
      g += data[i + 1]!;
      b += data[i + 2]!;
      n++;
    }
    return [Math.round(r / n), Math.round(g / n), Math.round(b / n)];
  }

  function sampleEyedropperAt(e: PointerEvent) {
    const p = stagePct(e);
    const rgb = sampleImagePixel(p.x, p.y);
    if (!rgb) {
      notice = { tone: "info", text: "Wait for a live video frame before sampling white balance." };
      return;
    }
    sampledRgb = rgb;
    sampledAt = { xPct: p.x, yPct: p.y };
    const [r, g, b] = rgb;
    void balanceBy(g / Math.max(18, r), g / Math.max(18, b), `Sampled RGB(${r}, ${g}, ${b})`);
  }

  function solveFromBoxRoi() {
    if (!boxShown) {
      // No box yet: show one where it can be dragged onto the chart, and solve nothing.
      boxShown = true;
      notice = { tone: "info", text: "Drag the box over your color chart, then press Solve ROI." };
      return;
    }
    // Sample every cell center inside the 4-corner ROI box to compute neutral white balance & CCM
    let rSum = 0, gSum = 0, bSum = 0, hits = 0;
    for (let row = 0; row < gridRows; row++) {
      for (let col = 0; col < gridCols; col++) {
        const pt = bilerp((col + 0.5) / gridCols, (row + 0.5) / gridRows);
        const rgb = sampleImagePixel(pt.x, pt.y);
        if (rgb) {
          rSum += rgb[0];
          gSum += rgb[1];
          bSum += rgb[2];
          hits++;
        }
      }
    }
    if (hits > 0) {
      const ar = rSum / hits;
      const ag = gSum / hits;
      const ab = bSum / hits;
      void balanceBy(ag / Math.max(18, ar), ag / Math.max(18, ab), `Solved ${chartDef.label} (${chartRot}°) across ${hits} ROI patches`);
    } else {
      notice = { tone: "info", text: "Position the Box ROI over your color chart once a live camera frame arrives." };
    }
  }

  /** White balance back to AWB, saturation and contrast to their 1.00 default, on the board. */
  function resetCalibration() {
    sampledRgb = null;
    sampledAt = null;
    void setControls(
      [
        ["awb", { kind: "bool", value: true }],
        ["saturation", { kind: "float", value: 1 }],
        ["contrast", { kind: "float", value: 1 }],
      ],
      () => `AWB ${wb?.awb === undefined ? "—" : wb.awb ? "on" : "off"}; saturation ${fixed2(wb?.saturation)}, contrast ${fixed2(wb?.contrast)}.`,
    );
  }

  const quadPointsStr = $derived(corners.map((p) => `${p.x.toFixed(2)},${p.y.toFixed(2)}`).join(" "));
  const gridLines = $derived.by(() => {
    const segs: { x1: number; y1: number; x2: number; y2: number }[] = [];
    for (let c = 1; c < gridCols; c++) {
      const a = bilerp(c / gridCols, 0);
      const b = bilerp(c / gridCols, 1);
      segs.push({ x1: a.x, y1: a.y, x2: b.x, y2: b.y });
    }
    for (let r = 1; r < gridRows; r++) {
      const a = bilerp(0, r / gridRows);
      const b = bilerp(1, r / gridRows);
      segs.push({ x1: a.x, y1: a.y, x2: b.x, y2: b.y });
    }
    return segs;
  });
</script>

<Page
  title="Color Calibration"
  crumb="Tools /"
  grid="grid-template-columns:minmax(0,1fr); grid-template-rows:minmax(0,1fr);"
>
  {#snippet chips()}
    <span class="chip {camStatus === 'live' ? 'ok' : 'neu'} mono">
      <span class="dot {camStatus === 'live' ? 'ok pulse' : 'off'}"></span>
      {camStatus === "live"
        ? `Live · ${streamFps === null ? "—" : streamFps} fps`
        : camStatus === "error"
          ? "Stream error"
          : activeCamera
            ? "Connecting…"
            : "Select camera"}
    </span>
    {#if naturalRes}
      <span class="chip neu mono">{naturalRes}</span>
    {/if}
    {#if hasStyxSetControl && wb}
      <span class="chip ok mono">Styx Live WB</span>
    {/if}
  {/snippet}

  {#snippet actions()}
    <button type="button" class="btn quiet" disabled={!styxTargetId && !sampledAt} onclick={resetCalibration}>Reset</button>
    {#if activeCamera && selectedBoardId}
      <button
        type="button"
        class="btn quiet"
        onclick={() => openPopoutStream(selectedBoardId, activeCamera.id, `${activeCamera.name} — Color Preview`)}
      >
        <Icon name="external" />Pop-out
      </button>
    {/if}
  {/snippet}

  <div class="cc-grid">
  <!-- Left: Clean Board + Camera Picker, Box ROI Tool Bar, & Unobstructed Live Video Stage -->
  <section class="panel fill cc-main" style="min-height:0" data-workspace="color-calibration">
    <div class="cc-ph">
      <div class="cc-pickers">
        <label class="cc-pick">
          <span class="faint">Board</span>
          <select
            class="sel"
            aria-label="Target board"
            value={selectedBoardId}
            onchange={(e) => {
              userPickedBoard = true;
              selectedBoardId = (e.currentTarget as HTMLSelectElement).value;
              selectedCamId = "";
              camSrc = null;
              naturalRes = "";
            }}
          >
            {#each boardsWithMeta as entry (entry.board.id)}
              <option value={entry.board.id}>
                {nameOf(entry.board)}{entry.cameras.length > 0 ? ` (${entry.cameras.length} cam${entry.cameras.length > 1 ? "s" : ""})` : " (no cams)"}
              </option>
            {:else}
              <option value="">No online boards</option>
            {/each}
          </select>
        </label>

        <label class="cc-pick">
          <span class="faint">Camera</span>
          <select
            class="sel mono"
            aria-label="Target camera"
            value={activeCamera?.id ?? ""}
            disabled={cameras.length === 0}
            onchange={(e) => {
              selectedCamId = (e.currentTarget as HTMLSelectElement).value;
              camSrc = null;
              naturalRes = "";
            }}
          >
            {#each cameras as cam (cam.id)}
              <option value={cam.id}>{cam.name}</option>
            {:else}
              <option value="">Waiting for cameras…</option>
            {/each}
          </select>
        </label>
      </div>

      <span class="sp"></span>

      <div class="cc-tools">
        <div class="seg" role="radiogroup" aria-label="Calibration tool">
          <button type="button" class:on={tool === "roi"} onclick={() => (tool = "roi")}>Box ROI</button>
          <button type="button" class:on={tool === "eyedropper"} onclick={() => (tool = "eyedropper")}>Eyedropper</button>
        </div>
        {#if tool === "roi"}
          <select class="sel" aria-label="Color chart type" bind:value={chartKind}>
            {#each Object.entries(CHARTS) as [k, v] (k)}
              <option value={k}>{v.label}</option>
            {/each}
          </select>
          <select
            class="sel mono"
            aria-label="Chart rotation"
            value={chartRot}
            onchange={(e) => (chartRot = Number((e.currentTarget as HTMLSelectElement).value) as 0 | 90 | 180 | 270)}
          >
            <option value={0}>0°</option>
            <option value={90}>90°</option>
            <option value={180}>180°</option>
            <option value={270}>270°</option>
          </select>
          <button type="button" class="btn sm pri" onclick={solveFromBoxRoi}>Solve ROI</button>
        {/if}
      </div>
    </div>

    <!-- Live Stage with Interactive Click-and-Drag 4-Corner Box ROI -->
    <div
      bind:this={stageEl}
      class="cc-stage"
      class:eye={tool === "eyedropper"}
      role="application"
      aria-label="Live camera color calibration canvas"
      onpointerdown={onStagePointerDown}
      onpointermove={onStagePointerMove}
      onpointerup={onStagePointerUp}
      onpointerleave={onStagePointerUp}
    >
      {#if camSrc}
        <img
          bind:this={imgEl}
          class="cc-img"
          src={camSrc}
          alt="Live color calibration feed"
          onload={(e) => {
            const img = e.currentTarget as HTMLImageElement;
            if (img.naturalWidth > 0) naturalRes = `${img.naturalWidth}×${img.naturalHeight}`;
          }}
        />
      {:else}
        <div class="empty-box">
          <Icon name="camera" sm={false} />
          <div>
            {cameras.length > 0
              ? `Connecting to ${activeCamera ? cameraTitle(activeCamera) : "camera"}…`
              : onlineBoards.length > 0
                ? "Select a board with an active camera stream in the picker above."
                : "Connect a Raze or Orion camera board to start live color calibration."}
          </div>
        </div>
      {/if}

      {#if tool === "roi" && boxShown}
        <!-- Interactive Quad Box ROI Overlay -->
        <svg class="roi-svg" viewBox="0 0 100 100" preserveAspectRatio="none" data-roi-box>
          <polygon
            points={quadPointsStr}
            fill="rgba(56, 189, 248, 0.08)"
            stroke="#38bdf8"
            stroke-width="0.45"
            data-roi-body
            role="button"
            tabindex="-1"
            aria-label="Drag Box ROI"
            style="pointer-events:all;cursor:move"
            onpointerdown={(e) => {
              e.stopPropagation();
              const p = stagePct(e);
              roiDrag = {
                mode: "move",
                startX: p.x,
                startY: p.y,
                orig: corners.map((c) => ({ ...c })) as [Pt, Pt, Pt, Pt],
              };
            }}
          />
          {#each gridLines as ln, idx (idx)}
            <line
              x1={ln.x1}
              y1={ln.y1}
              x2={ln.x2}
              y2={ln.y2}
              stroke="rgba(56, 189, 248, 0.52)"
              stroke-width="0.22"
              stroke-dasharray="0.9 0.7"
            />
          {/each}
        </svg>

        {#each corners as pt, idx (idx)}
          <div
            class="roi-corner"
            style="left:{pt.x}%; top:{pt.y}%"
            data-roi-corner={idx}
            role="slider"
            tabindex="0"
            aria-label="ROI corner {idx + 1}"
            aria-valuenow={Math.round(pt.x)}
            aria-valuetext="{Math.round(pt.x)}% across, {Math.round(pt.y)}% down"
            onkeydown={(e) => onCornerKey(e, idx)}
            onpointerdown={(e) => {
              e.stopPropagation();
              roiDrag = { mode: "corner", idx: idx as 0 | 1 | 2 | 3 };
            }}
          ></div>
        {/each}
      {:else if sampledAt}
        <div class="eye-pin" style="left:{sampledAt.xPct}%; top:{sampledAt.yPct}%"></div>
      {/if}
    </div>

    <div class="cc-foot mono">
      <span>
        {#if tool === "roi"}
          Click-and-drag on video to draw {chartDef.label} Box ROI · Drag corners to align perspective · {chartRot}°
        {:else}
          Click any neutral gray/white surface on the live feed to balance Red &amp; Blue gains
        {/if}
      </span>
      <span class="sp"></span>
      {#if sampledRgb}
        <span>Sampled RGB({sampledRgb.join(", ")})</span>
      {/if}
    </div>
  </section>

  <!-- Right: the board's white balance and tone, each set live and shown as the board reads it back -->
  <aside class="panel fill cc-side" style="min-height:0" data-wb-panel>
    <div class="ph">
      <h2>White Balance &amp; Tone</h2>
      <HelpTip text="Each control sets the camera on the board at once and shows what the board reads back." />
    </div>
    <div class="pb cc-scroll">
      {#if notice}
        <Notice tone={notice.tone} text={notice.text} ondismiss={() => (notice = null)} />
      {/if}

      {#if !hasStyxSetControl}
        <div class="faint">This camera takes no settings from Atlas: Styx does not list it.</div>
      {:else}
        <label class="chk">
          <input
            type="checkbox"
            data-wb-awb
            checked={wb?.awb === true}
            disabled={!wb || wb.awb === undefined || wbBusy}
            onchange={(e) => {
              const on = (e.currentTarget as HTMLInputElement).checked;
              void setControls([["awb", { kind: "bool", value: on }]], () =>
                wb?.awb ? `AWB on${wb.tempK !== undefined ? `: board reports ${wb.tempK} K` : ""}.` : "AWB off: the gains and temperature stay as set.",
              );
            }}
          />
          <span>Auto white balance</span>
          {#if wb && wb.awb === undefined}<span class="faint mono">—</span>{/if}
        </label>
        <div class="faint mono" data-wb-board>
          Board reports {wb?.tempK !== undefined ? `${wb.tempK} K` : "—"} · red {gainText(wb?.redMilli)} · blue {gainText(wb?.blueMilli)}
        </div>

        <StudioControl
          label="Color Temp"
          help="Sets the white balance to this temperature on the board; that turns AWB off. Auto white balance gives it back."
          value={wb?.tempK ?? null}
          min={1000}
          max={20000}
          step={50}
          unit="K"
          disabled={wb?.tempK === undefined || wbBusy}
          disabledReason="Waiting for the board's reading"
          onchange={(k) =>
            void setControls([["colour_temperature", { kind: "int", value: Math.round(k) }]], () =>
              `Color temperature: board reports ${wb?.tempK ?? "—"} K${wb?.awb ? " (AWB on)" : ", AWB off"}.`,
            )}
        />
        <StudioControl
          label="Red Gain"
          help="The red channel's gain relative to green, set on the board."
          value={wb?.redMilli === undefined ? null : wb.redMilli / 1000}
          min={GAIN_MIN / 1000}
          max={GAIN_MAX / 1000}
          step={0.01}
          decimals={2}
          unit="×"
          disabled={wb?.redMilli === undefined || wbBusy}
          disabledReason="Waiting for the board's reading"
          onchange={(x) =>
            void setControls([["red_gain", { kind: "int", value: clampGain(x * 1000) }]], () => `Red gain: board holds ${gainText(wb?.redMilli)}.`)}
        />
        <StudioControl
          label="Blue Gain"
          help="The blue channel's gain relative to green, set on the board."
          value={wb?.blueMilli === undefined ? null : wb.blueMilli / 1000}
          min={GAIN_MIN / 1000}
          max={GAIN_MAX / 1000}
          step={0.01}
          decimals={2}
          unit="×"
          disabled={wb?.blueMilli === undefined || wbBusy}
          disabledReason="Waiting for the board's reading"
          onchange={(x) =>
            void setControls([["blue_gain", { kind: "int", value: clampGain(x * 1000) }]], () => `Blue gain: board holds ${gainText(wb?.blueMilli)}.`)}
        />
        <StudioControl
          label="Saturation"
          value={wb?.saturation ?? null}
          min={0}
          max={4}
          step={0.05}
          decimals={2}
          unit="×"
          disabled={wb?.saturation === undefined || wbBusy}
          disabledReason="Waiting for the board's reading"
          onchange={(x) =>
            void setControls([["saturation", { kind: "float", value: x }]], () => `Saturation: board holds ${wb?.saturation?.toFixed(2) ?? "—"}.`)}
        />
        <StudioControl
          label="Contrast"
          value={wb?.contrast ?? null}
          min={0}
          max={4}
          step={0.05}
          decimals={2}
          unit="×"
          disabled={wb?.contrast === undefined || wbBusy}
          disabledReason="Waiting for the board's reading"
          onchange={(x) =>
            void setControls([["contrast", { kind: "float", value: x }]], () => `Contrast: board holds ${wb?.contrast?.toFixed(2) ?? "—"}.`)}
        />
      {/if}
    </div>
  </aside>
  </div>
</Page>

<style>
  .cc-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 332px;
    gap: 6px;
    overflow: hidden;
  }
  @media (max-width: 1040px) {
    .cc-grid {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(210px, 1fr) minmax(220px, 0.92fr);
    }
  }
  .cc-main {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .cc-ph {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 10px;
    padding: 7px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex-shrink: 0;
  }
  .cc-pickers,
  .cc-tools {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }
  .cc-pick {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
  }
  .cc-stage {
    position: relative;
    flex: 1;
    min-height: 160px;
    background: #050608;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    user-select: none;
    touch-action: none;
    cursor: crosshair;
  }
  .cc-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
    pointer-events: none;
  }
  .roi-svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }
  .roi-corner {
    position: absolute;
    width: 14px;
    height: 14px;
    margin-left: -7px;
    margin-top: -7px;
    border-radius: 50%;
    background: #38bdf8;
    border: 2px solid #ffffff;
    box-shadow: 0 0 0 2px rgba(0, 0, 0, 0.65);
    cursor: grab;
    z-index: 5;
  }
  .roi-corner:active {
    cursor: grabbing;
    transform: scale(1.18);
  }
  .eye-pin {
    position: absolute;
    width: 18px;
    height: 18px;
    margin-left: -9px;
    margin-top: -9px;
    border-radius: 50%;
    border: 2px solid #10b981;
    box-shadow: 0 0 0 2px rgba(0, 0, 0, 0.7);
    pointer-events: none;
  }
  .cc-foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 12px;
    font-size: 11px;
    color: var(--fg-faint);
    border-top: 1px solid var(--hairline);
    background: var(--inset);
    flex-shrink: 0;
  }
  .cc-side {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .cc-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .chk {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--fg);
    cursor: pointer;
  }
  .sp { flex: 1; }
</style>
