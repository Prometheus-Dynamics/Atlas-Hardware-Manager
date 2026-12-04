<script lang="ts">
  // Styx / Orion / MJPEG Live Cameras & Dynamic ISP Studio:
  // - Zero invented controls: when no cameras exist, shows a clean "No cameras detected" state.
  // - Queries real `styx.list`, `styx.modes`, `styx.controls` with exact JSON `{"camera":"<id>"}`.
  // - Renders 100% dynamic standard + device controls & real sensor modes reported by Styx.
  // - Native direct MJPEG streaming (`:1181`/`:1182` for PhotonVision and `:5800/stream?topic=...`
  //   for HeliOS) with automatic zero-delay fallback to `board.camera.frame` + live MB/s & Mbps HUD.
  // - Unmistakable rotating chevron indicators on all collapsible accordion groups.
  import { untrack } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import HelpTip from "../ui/HelpTip.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import type { BoardAction, BoardCamera } from "../board/types";
  import {
    directMjpegUrl,
    fallbackStyxCameraName,
    openPopoutStream,
    resolveStyxCameraId,
    startCameraStream,
  } from "./cameraStream";

  let {
    boardId,
    online = true,
    cameras = [],
    actions = [],
    appUrl = null,
  }: {
    boardId: string;
    online?: boolean;
    cameras?: BoardCamera[];
    actions?: BoardAction[];
    appUrl?: string | null;
  } = $props();

  let selectedCamId = $state("");
  let paused = $state(false);
  let camSrc = $state<string | null>(null);
  let frozenSrc = $state<string | null>(null);
  let camImgEl = $state<HTMLImageElement | null>(null);
  let streamNonce = $state(0);
  let savingSnapshot = $state(false);
  let camStatus = $state<"waiting" | "live" | "error">("waiting");
  let streamFps = $state(0);
  let frameBytes = $state(0);
  let bytesPerSec = $state(0);
  let styxPreviewStats = $state<{
    bytesPerSec?: number;
    mbps?: number;
    avgFrameBytes?: number;
    achievedFps?: number;
    encodeUs?: number;
    viewers?: number;
  } | null>(null);
  let naturalRes = $state("");
  let directFailedFor = $state("");
  let usingDirectMjpeg = $state(false);

  // Live Stream Preview Settings (`styx.set_preview` contract: fps_milli 1..=120000, max_width 16..=1920, quality 1..=100)
  let previewFpsCap = $state<0 | 120 | 60 | 30 | 15 | 5>(0); // 0 = Uncapped
  let previewMaxWidth = $state<1280 | 640 | 480>(640);
  let previewQuality = $state(75);

  type StyxMode = {
    index: number;
    width: number;
    height: number;
    max_fps_milli: number;
    bits?: number;
    format: string;
    current: boolean;
    label: string;
  };

  type StyxStandardControl = {
    name: string;
    label: string;
    valueKind: "auto" | "manual" | "flag" | "text";
    value: number | boolean | string;
    auto?: boolean;
    unit: string;
    min?: number;
    max?: number;
    step: number;
    range_text?: string;
    access: string;
  };

  type StyxDeviceControl = {
    id: number;
    name: string;
    kind: "menu" | "range" | "bool";
    min?: number;
    max?: number;
    step: number;
    value: number | boolean;
    menu?: { value: number; label: string }[];
  };

  let styxModes = $state<StyxMode[]>([]);
  let styxStandardControls = $state<StyxStandardControl[]>([]);
  let styxDeviceControls = $state<StyxDeviceControl[]>([]);
  let styxLoaded = $state(false);
  let styxLoading = $state(false);
  let styxLoadedFor = "";

  let activeModeIndex = $state<number>(0);
  let recording = $state(false);
  let note = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  const activeCamera = $derived(cameras.find((c) => c.id === selectedCamId) ?? cameras[0] ?? null);
  const styxCameraName = $derived(fallbackStyxCameraName(activeCamera));
  let resolvedStyxId = $state("");
  const styxTargetId = $derived(resolvedStyxId || styxCameraName);

  const actionNames = $derived(new Set(actions.map((a) => a.name)));
  const isStyxTopic = $derived(activeCamera?.kind === "topic" && activeCamera.topic.startsWith("styx."));
  const hasStyxControls = $derived(
    actionNames.has("styx.controls") || actionNames.has("styx.set_control") || isStyxTopic,
  );
  const hasStyxModes = $derived(
    actionNames.has("styx.modes") || actionNames.has("styx.switch_mode") || isStyxTopic,
  );
  const previewActionName = $derived.by(() => {
    const perCam = `styx.${styxCameraName}.set_preview`;
    if (actionNames.has(perCam)) return perCam;
    if (actionNames.has("styx.set_preview") || isStyxTopic) return "styx.set_preview";
    return "";
  });
  const hasStyxPreview = $derived(previewActionName.length > 0 && activeCamera !== null);
  const hasStyxRecord = $derived(
    (actionNames.has("styx.record.start") && actionNames.has("styx.record.stop")) || isStyxTopic,
  );

  const candidateMjpeg = $derived(
    !paused && online && activeCamera ? directMjpegUrl(activeCamera, appUrl) : null,
  );
  const mjpegKey = $derived(
    activeCamera ? `${boardId}|${activeCamera.id}|${candidateMjpeg ?? ""}` : "",
  );
  const useDirectNow = $derived(
    Boolean(candidateMjpeg) && directFailedFor !== mjpegKey && previewFpsCap === 0,
  );

  const activeCamKey = $derived(
    activeCamera
      ? `${boardId}|${activeCamera.id}|${activeCamera.kind === "http" ? activeCamera.url : activeCamera.topic}|${previewFpsCap}|${useDirectNow ? "direct" : "poll"}|${streamNonce}`
      : "",
  );
  const displaySrc = $derived(paused ? frozenSrc : camSrc);

  // Format bandwidth cleanly as MB/s + Mbps (preferring live Styx 560386af telemetry when available)
  const effectiveBytesPerSec = $derived(
    styxPreviewStats?.bytesPerSec !== undefined && styxPreviewStats.bytesPerSec > 0
      ? styxPreviewStats.bytesPerSec
      : bytesPerSec,
  );
  const effectiveMbps = $derived(
    styxPreviewStats?.mbps !== undefined && styxPreviewStats.mbps > 0
      ? styxPreviewStats.mbps
      : (effectiveBytesPerSec * 8) / 1_000_000,
  );
  const effectiveFps = $derived(
    styxPreviewStats?.achievedFps !== undefined && styxPreviewStats.achievedFps > 0
      ? Math.round(styxPreviewStats.achievedFps)
      : streamFps,
  );
  const effectiveFrameBytes = $derived(
    styxPreviewStats?.avgFrameBytes !== undefined && styxPreviewStats.avgFrameBytes > 0
      ? styxPreviewStats.avgFrameBytes
      : frameBytes,
  );
  const bandwidthText = $derived.by(() => {
    if (effectiveBytesPerSec <= 0) return "";
    const mbPerSec = effectiveBytesPerSec / 1_048_576;
    const mbps = effectiveMbps;
    return `${mbPerSec >= 10 ? mbPerSec.toFixed(1) : mbPerSec.toFixed(2)} MB/s · ${mbps >= 10 ? mbps.toFixed(1) : mbps.toFixed(2)} Mbps`;
  });

  // Poll `styx.list` every 2s when Styx is active so live `preview_bytes_per_sec`, `preview_mbps`,
  // `preview_achieved_fps`, `preview_avg_frame_bytes`, `preview_encode_us`, and `preview_viewers`
  // stay live even during zero-copy direct MJPEG streaming!
  $effect(() => {
    const bid = boardId;
    const target = styxTargetId;
    const isOnline = online;
    const active = styxLoaded || isStyxTopic;
    if (!bid || !target || !isOnline || !active) {
      styxPreviewStats = null;
      return;
    }
    let alive = true;
    const poll = async () => {
      try {
        const raw = await call<string>("board.action", { id: bid, action: "styx.list" });
        if (!alive) return;
        const parsed = tryJson(raw);
        const list: any[] = Array.isArray(parsed)
          ? parsed
          : Array.isArray(parsed?.cameras)
            ? parsed.cameras
            : Array.isArray(parsed?.devices)
              ? parsed.devices
              : [];
        const tLo = target.toLowerCase();
        const match =
          list.find((c) => {
            const cid = String(c?.id ?? c?.camera ?? c?.name ?? "").toLowerCase();
            return cid === tLo || cid.includes(tLo) || tLo.includes(cid);
          }) ?? (list.length === 1 ? list[0] : null);
        if (match && typeof match === "object") {
          const bps = typeof match.preview_bytes_per_sec === "number" ? match.preview_bytes_per_sec : undefined;
          const mbps = typeof match.preview_mbps === "number" ? match.preview_mbps : undefined;
          const avgB = typeof match.preview_avg_frame_bytes === "number" ? match.preview_avg_frame_bytes : undefined;
          const fps = typeof match.preview_achieved_fps === "number" ? match.preview_achieved_fps : undefined;
          const encUs = typeof match.preview_encode_us === "number" ? match.preview_encode_us : undefined;
          const viewers = typeof match.preview_viewers === "number" ? match.preview_viewers : undefined;
          if (bps !== undefined || mbps !== undefined || fps !== undefined) {
            styxPreviewStats = {
              bytesPerSec: bps,
              mbps,
              avgFrameBytes: avgB,
              achievedFps: fps,
              encodeUs: encUs,
              viewers,
            };
          }
        }
      } catch {
        // Optional live stats poll
      }
    };
    void poll();
    const timer = window.setInterval(() => void poll(), 2000);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  // Live video transport: prefer native browser MJPEG (zero-copy full FPS on Raze #1 & #2),
  // automatically falling back to zero-delay `startCameraStream` on error or when FPS cap is active.
  $effect(() => {
    const key = activeCamKey;
    const isOnline = online;
    const isPaused = paused;
    const direct = useDirectNow;
    const directUrl = candidateMjpeg;
    const cap = previewFpsCap;
    if (!isOnline || !key || isPaused) {
      usingDirectMjpeg = false;
      if (isPaused) {
        // Detach live MJPEG URL immediately so the browser closes the TCP stream on Pause.
        camSrc = null;
      }
      return;
    }
    const cam = untrack(() => activeCamera);
    const bid = untrack(() => boardId);
    if (!cam || !bid) return;

    if (direct && directUrl) {
      usingDirectMjpeg = true;
      const sep = directUrl.includes("?") ? "&" : "?";
      camSrc = streamNonce > 0 ? `${directUrl}${sep}_t=${streamNonce}` : directUrl;
      camStatus = "waiting";
      // Probe one frame size in background once to estimate direct MJPEG bandwidth if frameBytes is 0.
      void call<{ bytes?: number } | null>(
        "board.camera.frame",
        cam.kind === "http" ? { id: bid, url: cam.url } : { id: bid, topic: cam.topic, field: cam.field },
      )
        .then((res) => {
          if (res?.bytes && res.bytes > 0) {
            frameBytes = res.bytes;
            if (bytesPerSec === 0) bytesPerSec = res.bytes * 30;
          }
        })
        .catch(() => {});
      return () => {
        usingDirectMjpeg = false;
      };
    }

    usingDirectMjpeg = false;
    const intervalMs = cap === 0 ? 0 : Math.max(4, Math.round(1000 / cap));
    return startCameraStream(
      bid,
      cam,
      (u) => {
        if (u.src) camSrc = u.src;
        streamFps = u.fps;
        frameBytes = u.bytes;
        bytesPerSec = u.bytesPerSec;
        camStatus = u.status;
      },
      { intervalMs },
    );
  });

  function tryJson(raw: string): any {
    try {
      return JSON.parse(raw);
    } catch {
      return null;
    }
  }

  function humanizeName(name: string): string {
    return name
      .replace(/[_-]+/g, " ")
      .replace(/\b\w/g, (ch) => ch.toUpperCase());
  }

  // Query real Styx camera id, modes, and controls using exact JSON `{"camera":"<id>"}`.
  $effect(() => {
    const cam = activeCamera;
    const isOnline = online;
    const camKey = cam ? `${boardId}|${cam.id}|${styxCameraName}` : "";
    if (!isOnline || !boardId || !cam || styxLoadedFor === camKey) return;
    const mayHaveStyx = untrack(() => hasStyxControls || hasStyxModes || hasStyxPreview);
    if (!mayHaveStyx) {
      styxModes = [];
      styxStandardControls = [];
      styxDeviceControls = [];
      styxLoaded = false;
      return;
    }
    styxLoadedFor = camKey;
    styxLoading = true;
    const actSnap = untrack(() => actionNames);
    const prevAct = untrack(() => previewActionName);

    void (async () => {
      try {
        const targetId = await resolveStyxCameraId(boardId, cam, actSnap);
        resolvedStyxId = targetId;
        const camArg = JSON.stringify({ camera: targetId });

        // 1. Live preview config
        if (prevAct) {
          try {
            const raw = await call<string>("board.action", {
              id: boardId,
              action: prevAct,
              args: camArg,
            });
            const parsed = tryJson(raw);
            if (parsed && typeof parsed === "object") {
              if (typeof parsed.fps_milli === "number") {
                const fps = Math.round(parsed.fps_milli / 1000);
                if (fps >= 120) previewFpsCap = 0;
                else if (fps >= 60) previewFpsCap = 60;
                else if (fps >= 30) previewFpsCap = 30;
                else if (fps >= 15) previewFpsCap = 15;
                else previewFpsCap = 5;
              }
              if (typeof parsed.max_width === "number") {
                previewMaxWidth = parsed.max_width >= 1000 ? 1280 : parsed.max_width >= 560 ? 640 : 480;
              }
              if (typeof parsed.quality === "number") {
                previewQuality = Math.max(1, Math.min(100, Math.round(parsed.quality)));
              }
            }
          } catch {
            // Optional preview state query
          }
        }

        // 2. Real sensor modes (`styx.modes`)
        try {
          const raw = await call<string>("board.action", {
            id: boardId,
            action: "styx.modes",
            args: camArg,
          });
          const parsed = tryJson(raw);
          const rawModes: any[] = Array.isArray(parsed)
            ? parsed
            : Array.isArray(parsed?.modes)
              ? parsed.modes
              : [];
          const mapped: StyxMode[] = rawModes.map((m, idx) => {
            const width = Number(m.width ?? 0);
            const height = Number(m.height ?? 0);
            const maxFpsMilli = Number(m.max_fps_milli ?? (m.fps ? m.fps * 1000 : 0));
            const fpsText = maxFpsMilli > 0 ? `${(maxFpsMilli / 1000).toFixed(maxFpsMilli % 1000 === 0 ? 0 : 1)} FPS` : "";
            const fmt = String(m.format ?? "");
            const bits = typeof m.bits === "number" ? `${m.bits}-bit` : "";
            const label =
              typeof m === "string"
                ? m
                : `${width}×${height}${fpsText ? ` @ ${fpsText}` : ""}${fmt ? ` (${fmt}${bits ? ` ${bits}` : ""})` : ""}`;
            return {
              index: typeof m.index === "number" ? m.index : idx,
              width,
              height,
              max_fps_milli: maxFpsMilli,
              bits: typeof m.bits === "number" ? m.bits : undefined,
              format: fmt,
              current: Boolean(m.current),
              label,
            };
          });
          styxModes = mapped;
          const cur = mapped.find((m) => m.current) ?? mapped[0];
          if (cur) activeModeIndex = cur.index;
        } catch {
          styxModes = [];
        }

        // 3. Real Styx standard + device controls (`styx.controls`)
        try {
          const raw = await call<string>("board.action", {
            id: boardId,
            action: "styx.controls",
            args: camArg,
          });
          const parsed = tryJson(raw);
          const stdList: StyxStandardControl[] = [];
          const devList: StyxDeviceControl[] = [];

          if (parsed && Array.isArray(parsed.standard)) {
            for (const c of parsed.standard) {
              const name = String(c.name ?? "").trim();
              if (!name) continue;
              const valObj = c.value;
              const kind = (valObj && typeof valObj === "object" ? String(valObj.kind ?? "manual") : typeof valObj === "boolean" ? "flag" : typeof valObj === "number" ? "manual" : "text") as StyxStandardControl["valueKind"];
              const rawVal = valObj && typeof valObj === "object" ? (valObj.value ?? c.effective ?? c.default ?? 0) : valObj;
              const min = c.range?.kind === "range" && typeof c.range.min === "number" ? c.range.min : undefined;
              const max = c.range?.kind === "range" && typeof c.range.max === "number" ? c.range.max : undefined;
              const span = min !== undefined && max !== undefined ? Math.abs(max - min) : 100;
              const step = span <= 5 ? 0.05 : span <= 40 ? 0.2 : span <= 200 ? 1 : span <= 5000 ? 10 : 50;
              stdList.push({
                name,
                label: humanizeName(name),
                valueKind: kind,
                value: kind === "flag" ? Boolean(rawVal) : kind === "text" ? String(rawVal ?? "") : Number(rawVal ?? 0),
                auto: kind === "auto" ? true : typeof c.auto === "boolean" ? c.auto : undefined,
                unit: String(c.unit ?? ""),
                min,
                max,
                step,
                range_text: typeof c.range_text === "string" ? c.range_text : undefined,
                access: String(c.access ?? "rw"),
              });
            }
          }

          if (parsed && Array.isArray(parsed.device)) {
            for (const d of parsed.device) {
              const idNum = Number(d.id);
              const name = String(d.name ?? "").trim();
              if (!Number.isFinite(idNum) || !name) continue;
              const kind = (d.kind === "menu" || d.kind === "bool" ? d.kind : "range") as StyxDeviceControl["kind"];
              devList.push({
                id: idNum,
                name,
                kind,
                min: typeof d.min === "number" ? d.min : undefined,
                max: typeof d.max === "number" ? d.max : undefined,
                step: typeof d.step === "number" && d.step > 0 ? d.step : 1,
                value: kind === "bool" ? Boolean(d.value) : Number(d.value ?? d.default ?? 0),
                menu: Array.isArray(d.menu)
                  ? d.menu.map((opt: any) => ({ value: Number(opt.value), label: String(opt.label ?? opt.value) }))
                  : undefined,
              });
            }
          }

          styxStandardControls = stdList;
          styxDeviceControls = devList;
          styxLoaded = stdList.length > 0 || devList.length > 0 || styxModes.length > 0;
        } catch {
          styxStandardControls = [];
          styxDeviceControls = [];
          styxLoaded = styxModes.length > 0;
        }
      } finally {
        styxLoading = false;
      }
    })();
  });

  async function pushPreview(patch: { fps_milli?: number; max_width?: number; quality?: number }) {
    if (!online || !previewActionName) return;
    try {
      await call("board.action", {
        id: boardId,
        action: previewActionName,
        args: JSON.stringify({ camera: styxTargetId, ...patch }),
      });
      const summary = [
        patch.fps_milli !== undefined ? `${Math.round(patch.fps_milli / 1000)} fps` : "",
        patch.max_width !== undefined ? `${patch.max_width}px` : "",
        patch.quality !== undefined ? `Q${patch.quality}` : "",
      ]
        .filter(Boolean)
        .join(" · ");
      note = { tone: "ok", text: `Live preview updated (${styxTargetId}: ${summary})` };
    } catch (e) {
      note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  function selectPreviewFps(cap: 0 | 120 | 60 | 30 | 15 | 5) {
    previewFpsCap = cap;
    const fpsMilli = cap === 0 ? 120000 : cap * 1000;
    void pushPreview({ fps_milli: fpsMilli });
  }

  function selectPreviewWidth(w: 1280 | 640 | 480) {
    previewMaxWidth = w;
    void pushPreview({ max_width: w });
  }

  async function pushStandardControl(ctl: StyxStandardControl, nextVal: number | boolean | string) {
    if (!online) return;
    try {
      const valPayload =
        typeof nextVal === "boolean"
          ? nextVal
          : typeof nextVal === "number"
            ? nextVal
            : nextVal;
      await call("board.action", {
        id: boardId,
        action: "styx.set_control",
        args: JSON.stringify({ camera: styxTargetId, name: ctl.name, value: valPayload }),
      });
      note = { tone: "ok", text: `Updated ${ctl.label} = ${String(nextVal)}${ctl.unit ? ` ${ctl.unit}` : ""}` };
    } catch (e) {
      note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  async function pushDeviceControl(ctl: StyxDeviceControl, nextVal: number | boolean) {
    if (!online) return;
    try {
      const numeric = typeof nextVal === "boolean" ? (nextVal ? 1 : 0) : nextVal;
      await call("board.action", {
        id: boardId,
        action: "styx.set_control",
        args: JSON.stringify({ camera: styxTargetId, id: ctl.id, value: numeric }),
      });
      note = { tone: "ok", text: `Updated ${ctl.name} = ${String(nextVal)}` };
    } catch (e) {
      note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  async function switchMode(modeIdx: number) {
    activeModeIndex = modeIdx;
    const chosen = styxModes.find((m) => m.index === modeIdx);
    if (!online || !chosen) return;
    try {
      await call("board.action", {
        id: boardId,
        action: "styx.switch_mode",
        args: JSON.stringify({
          camera: styxTargetId,
          width: chosen.width,
          height: chosen.height,
          fps_milli: chosen.max_fps_milli || undefined,
          format: chosen.format || undefined,
        }),
      });
      note = { tone: "ok", text: `Switched ${styxTargetId} → ${chosen.label}` };
    } catch (e) {
      note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  async function toggleRecord() {
    if (!online || !activeCamera) return;
    if (hasStyxRecord) {
      try {
        await call("board.action", {
          id: boardId,
          action: recording ? "styx.record.stop" : "styx.record.start",
          args: JSON.stringify({ camera: styxTargetId }),
        });
        recording = !recording;
        note = {
          tone: "ok",
          text: recording ? `Recording ${styxTargetId} on board…` : "Recording stopped and saved on board.",
        };
      } catch (e) {
        note = { tone: "err", text: e instanceof Error ? e.message : String(e) };
      }
    }
  }

  function selectCamera(camId: string) {
    selectedCamId = camId;
    paused = false;
    frozenSrc = null;
    camSrc = null;
    naturalRes = "";
    bytesPerSec = 0;
    streamFps = 0;
    styxPreviewStats = null;
    styxLoadedFor = "";
    streamNonce += 1;
  }

  function captureImgToDataUrl(img: HTMLImageElement | null): string | null {
    if (!img || !img.complete || img.naturalWidth <= 0 || img.naturalHeight <= 0) return null;
    try {
      const c = document.createElement("canvas");
      c.width = img.naturalWidth;
      c.height = img.naturalHeight;
      const ctx = c.getContext("2d");
      if (!ctx) return null;
      ctx.drawImage(img, 0, 0);
      return c.toDataURL("image/jpeg", 0.92);
    } catch {
      return null;
    }
  }

  function togglePause() {
    if (!activeCamera) return;
    if (!paused) {
      // Capture current frame immediately before detaching live MJPEG stream!
      if (camSrc && camSrc.startsWith("data:")) {
        frozenSrc = camSrc;
      } else {
        const snap = captureImgToDataUrl(camImgEl);
        if (snap) {
          frozenSrc = snap;
        } else {
          // Cross-origin direct MJPEG stream: fetch single exact JPEG frame in background while immediately detaching live stream.
          const cam = activeCamera;
          const bid = boardId;
          void call<{ mime?: string; data_base64?: string } | null>(
            "board.camera.frame",
            cam.kind === "http" ? { id: bid, url: cam.url } : { id: bid, topic: cam.topic, field: cam.field },
          )
            .then((res) => {
              if (paused && res?.data_base64) {
                frozenSrc = `data:${res.mime ?? "image/jpeg"};base64,${res.data_base64}`;
              }
            })
            .catch(() => {});
        }
      }
      paused = true;
      camSrc = null;
    } else {
      frozenSrc = null;
      streamNonce += 1;
      paused = false;
    }
  }

  async function saveSnapshot() {
    if (!activeCamera || savingSnapshot) return;
    savingSnapshot = true;
    const filename = `atlas-${styxCameraName}-${Date.now()}.jpg`;
    const activeDataUrl =
      (paused ? frozenSrc : camSrc)?.startsWith("data:")
        ? (paused ? frozenSrc : camSrc)
        : captureImgToDataUrl(camImgEl);

    try {
      if (!IS_WEB_MODE) {
        // Desktop Tauri mode: ALWAYS save via Rust RPC — NEVER navigate `<a href="data:...">` inside WebView!
        const payload = activeDataUrl
          ? { filename, data_base64: activeDataUrl }
          : activeCamera.kind === "http"
            ? { filename, url: activeCamera.url }
            : { filename, board_id: boardId, topic: activeCamera.topic, field: activeCamera.field };
        const res = await call<{ path: string; display_path?: string; bytes: number }>(
          "camera.snapshot.save",
          payload,
        );
        const shownPath = res.display_path || res.path;
        note = {
          tone: "ok",
          text: `Saved snapshot to ${shownPath} (${(res.bytes / 1024).toFixed(1)} KB)`,
        };
      } else {
        // Pure browser web mode: safe Blob download (never navigate directly to MJPEG stream URL).
        let dataUrl = activeDataUrl;
        if (!dataUrl) {
          const frame = await call<{ mime?: string; data_base64?: string } | null>(
            "board.camera.frame",
            activeCamera.kind === "http"
              ? { id: boardId, url: activeCamera.url }
              : { id: boardId, topic: activeCamera.topic, field: activeCamera.field },
          );
          if (frame?.data_base64) {
            dataUrl = `data:${frame.mime ?? "image/jpeg"};base64,${frame.data_base64}`;
          }
        }
        if (!dataUrl) throw new Error("No camera frame available to save.");
        const resp = await fetch(dataUrl);
        const blob = await resp.blob();
        const blobUrl = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = blobUrl;
        a.download = filename;
        document.body.appendChild(a);
        a.click();
        a.remove();
        setTimeout(() => URL.revokeObjectURL(blobUrl), 4000);
        note = { tone: "ok", text: `Downloaded snapshot ${filename}` };
      }
    } catch (e) {
      note = { tone: "err", text: `Snapshot failed: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      savingSnapshot = false;
    }
  }
</script>

<div class="cam-workspace" data-workspace="cameras">
  <!-- Generous, Unobstructed Live Video Stage with 3 Balanced Header Groups -->
  <section class="panel fill cam-main" style="min-height:0">
    <div class="cam-ph">
      <!-- Group 1: Scalable Camera Dropdown + Status Dot -->
      <div class="cam-ph-group cam-ph-left">
        {#if cameras.length > 0}
          <span
            class="dot {paused ? 'warn' : camStatus === 'live' ? 'ok pulse' : camStatus === 'error' ? 'err' : 'off'}"
            title={paused ? "Stream paused" : camStatus === "live" ? "Live stream" : camStatus}
          ></span>
          <select
            class="sel cam-picker"
            aria-label="Select camera"
            data-camera-select
            value={activeCamera?.id ?? ""}
            onchange={(e) => selectCamera((e.currentTarget as HTMLSelectElement).value)}
          >
            {#each cameras as cam (cam.id)}
              <option value={cam.id}>
                {cam.name}{activeCamera?.id === cam.id && naturalRes ? ` · ${naturalRes}` : ""}
              </option>
            {/each}
          </select>
          {#if cameras.length > 1}
            <span class="chip neu mono" title="{cameras.length} cameras connected">{cameras.length} cams</span>
          {/if}
        {:else}
          <h2>Live Camera</h2>
          <span class="chip neu mono">
            <span class="dot off"></span>No cameras detected
          </span>
        {/if}
      </div>

      <!-- Group 2: Live FPS · Resolution · Bandwidth (MB/s & Mbps) -->
      {#if cameras.length > 0}
        <div class="cam-ph-group cam-ph-telemetry" data-stream-telemetry>
          <span class="chip {paused ? 'warn' : camStatus === 'live' ? 'ok' : camStatus === 'error' ? 'err' : 'neu'} mono">
            {#if paused}
              Paused
            {:else if camStatus === "live"}
              {effectiveFps > 0 ? `${effectiveFps} fps` : usingDirectMjpeg ? "MJPEG" : "Live"}
            {:else if camStatus === "error"}
              Stream error
            {:else}
              Connecting…
            {/if}
          </span>
          {#if naturalRes}
            <span class="chip neu mono">{naturalRes}</span>
          {/if}
          {#if bandwidthText}
            <span class="chip info mono" data-stream-bandwidth>{bandwidthText}</span>
          {/if}
        </div>

        <!-- Group 3: Pause | Snapshot | Pop-out | Rec -->
        <div class="cam-ph-group cam-ph-acts">
          <button
            type="button"
            class="btn sm {paused ? 'pri' : 'quiet'}"
            disabled={!activeCamera}
            data-stream-pause
            onclick={togglePause}
          >
            <Icon name={paused ? "play" : "pause"} />{paused ? "Resume" : "Pause"}
          </button>
          <button
            type="button"
            class="btn sm quiet"
            disabled={!activeCamera || (!displaySrc && camStatus !== "live") || savingSnapshot}
            data-stream-snapshot
            onclick={saveSnapshot}
          >
            <Icon name="download" />{savingSnapshot ? "Saving…" : "Snapshot"}
          </button>
          <button
            type="button"
            class="btn sm"
            disabled={!activeCamera}
            data-stream-popout
            onclick={() =>
              activeCamera &&
              openPopoutStream(boardId, activeCamera.id, `${activeCamera.name} — Atlas Live Stream`)}
          >
            <Icon name="external" />Pop-out
          </button>
          {#if hasStyxRecord}
            <button
              type="button"
              class="btn sm {recording ? 'danger' : ''}"
              disabled={!online}
              onclick={toggleRecord}
            >
              {recording ? "■ Stop" : "● Rec"}
            </button>
          {/if}
        </div>
      {/if}
    </div>

    <div class="cam-stage">
      {#if cameras.length === 0}
        <div class="empty-box" data-no-cameras>
          <Icon name="camera" sm={false} />
          <div style="font-weight:600;color:var(--fg)">No cameras detected</div>
          <div class="faint" style="max-width:340px">
            This board has not reported any connected camera sensors or MJPEG video streams over Orion.
          </div>
        </div>
      {:else if displaySrc}
        <img
          bind:this={camImgEl}
          class="cam-img"
          src={displaySrc}
          alt="Live feed from {activeCamera?.name ?? 'camera'}"
          onload={(e) => {
            const img = e.currentTarget as HTMLImageElement;
            if (img.naturalWidth > 0) naturalRes = `${img.naturalWidth}×${img.naturalHeight}`;
            if (!paused && usingDirectMjpeg) camStatus = "live";
          }}
          onerror={() => {
            if (!paused && usingDirectMjpeg) {
              // Transparently fall back to `board.camera.frame` RPC stream when direct MJPEG isn't served.
              directFailedFor = mjpegKey;
              usingDirectMjpeg = false;
              camSrc = null;
            }
          }}
        />
      {:else if paused}
        <div class="empty-box" data-stream-paused-box>
          <Icon name="pause" sm={false} />
          <div style="font-weight:600;color:var(--fg)">Stream paused</div>
          <button type="button" class="btn sm pri" onclick={togglePause}>
            <Icon name="play" />Resume live stream
          </button>
        </div>
      {:else}
        <div class="empty-box">
          <Icon name="camera" sm={false} />
          <div>Connecting to {activeCamera?.name ?? "camera"}…</div>
        </div>
      {/if}
    </div>

    <div class="cam-foot mono">
      <span>
        {#if activeCamera}
          {activeCamera.kind === "http" ? activeCamera.url : `${activeCamera.topic}.${activeCamera.field}`}
        {:else}
          No active camera
        {/if}
      </span>
      <span class="sp"></span>
      {#if bandwidthText}
        <span>{bandwidthText}</span>
      {/if}
      {#if effectiveFrameBytes > 0}
        <span>· {(effectiveFrameBytes / 1024).toFixed(1)} KB/frame</span>
      {/if}
      {#if styxPreviewStats?.encodeUs}
        <span>· encode {(styxPreviewStats.encodeUs / 1000).toFixed(1)} ms</span>
      {/if}
    </div>
  </section>

  <!-- Studio Camera & ISP Controls Panel (100% Real Hardware Truth — Zero Invented Controls!) -->
  <aside class="panel fill cam-side" style="min-height:0">
    <div class="ph">
      <h2>Camera &amp; ISP Studio</h2>
      <span class="sp"></span>
      {#if activeCamera}
        <span class="chip neu mono" title={styxTargetId}>{styxTargetId}</span>
      {/if}
    </div>
    <div class="pb ctl-scroll">
      {#if note}
        <Notice tone={note.tone} text={note.text} ondismiss={() => (note = null)} />
      {/if}

      {#if cameras.length === 0}
        <div class="empty-box" style="margin:auto;padding:20px" data-no-camera-controls>
          <Icon name="camera" sm={false} />
          <div>No camera controls available.</div>
          <div class="faint" style="font-size:11px">Connect a camera sensor to inspect real capture modes and ISP controls.</div>
        </div>
      {:else}
        <!-- Group 1: Live Stream & Sensor Modes (only shows modes actually advertised by Styx!) -->
        <details class="grp-fold" open>
          <summary class="grp-sum">
            <span class="fold-chev" aria-hidden="true">▸</span>
            <Icon name="gauge" />
            <span>Capture &amp; Stream</span>
            <span class="sp"></span>
            <HelpTip text="Controls live preview bandwidth and real sensor capture modes reported by Styx." />
          </summary>
          <div class="grp-body">
            {#if styxModes.length > 0}
              <label class="field-lbl">
                <span>Sensor Capture Mode ({styxModes.length} modes)</span>
                <select
                  class="sel mono"
                  aria-label="Sensor capture mode"
                  value={activeModeIndex}
                  onchange={(e) => switchMode(Number((e.currentTarget as HTMLSelectElement).value))}
                >
                  {#each styxModes as m (m.index)}
                    <option value={m.index}>{m.label}</option>
                  {/each}
                </select>
              </label>
            {/if}

            {#if hasStyxPreview}
              <label class="row-sel">
                <span>Preview FPS Limit <HelpTip text="Caps the live preview stream rate pushed via styx.set_preview (0 = uncapped direct MJPEG)." /></span>
                <select
                  class="sel mono cam-mini-sel"
                  aria-label="Stream FPS limit"
                  value={previewFpsCap}
                  onchange={(e) =>
                    selectPreviewFps(
                      Number((e.currentTarget as HTMLSelectElement).value) as 0 | 120 | 60 | 30 | 15 | 5,
                    )}
                >
                  <option value={0}>Uncapped (Max FPS)</option>
                  <option value={120}>120 FPS</option>
                  <option value={60}>60 FPS</option>
                  <option value={30}>30 FPS</option>
                  <option value={15}>15 FPS</option>
                  <option value={5}>5 FPS</option>
                </select>
              </label>

              <div class="row-sel">
                <span>Preview Width <HelpTip text="Live preview max width pushed via styx.set_preview (16..1920 px)." /></span>
                <div class="seg-mini">
                  {#each [480, 640, 1280] as w (w)}
                    <button
                      type="button"
                      class="btn sm {previewMaxWidth === w ? 'pri' : 'quiet'}"
                      onclick={() => selectPreviewWidth(w as 1280 | 640 | 480)}
                    >{w}p</button>
                  {/each}
                </div>
              </div>

              <StudioControl
                label="Preview Quality"
                icon="aperture"
                help="JPEG encoder quality for live Orion preview frames (1..100). Lower reduces network bandwidth."
                bind:value={previewQuality}
                min={10}
                max={100}
                step={5}
                unit="%"
                onchange={(v) => void pushPreview({ quality: v })}
              />
            {:else if activeCamera?.kind === "http"}
              <div class="faint" style="font-size:11px;line-height:1.45">
                Streaming direct HTTP MJPEG from <code>{activeCamera.url}</code>. Sensor exposure and pipeline settings are managed by this board's web interface.
              </div>
            {/if}
          </div>
        </details>

        {#if styxLoading}
          <div class="faint" style="padding:10px;font-size:11px">Reading live controls from Styx…</div>
        {/if}

        <!-- Group 2: Dynamic Standard Styx Controls (Exposure, Gain, White Balance, etc.) -->
        {#if styxStandardControls.length > 0}
          <details class="grp-fold" open>
            <summary class="grp-sum">
              <span class="fold-chev" aria-hidden="true">▸</span>
              <Icon name="sun" />
              <span>Standard ISP Controls ({styxStandardControls.length})</span>
              <span class="sp"></span>
              <HelpTip text="Live controls reported directly by styx.controls on this camera sensor." />
            </summary>
            <div class="grp-body">
              {#each styxStandardControls as ctl (ctl.name)}
                {#if ctl.valueKind === "flag"}
                  <label class="chk">
                    <input
                      type="checkbox"
                      checked={Boolean(ctl.value)}
                      disabled={ctl.access === "ro"}
                      onchange={(e) => {
                        const v = (e.currentTarget as HTMLInputElement).checked;
                        ctl.value = v;
                        void pushStandardControl(ctl, v);
                      }}
                    />
                    <span>{ctl.label}</span>
                  </label>
                {:else if ctl.valueKind === "text"}
                  <label class="row-sel">
                    <span>{ctl.label}</span>
                    <input
                      class="inp mono"
                      style="width:128px"
                      disabled={ctl.access === "ro"}
                      value={String(ctl.value)}
                      onchange={(e) => {
                        const v = (e.currentTarget as HTMLInputElement).value;
                        ctl.value = v;
                        void pushStandardControl(ctl, v);
                      }}
                    />
                  </label>
                {:else}
                  <StudioControl
                    label={ctl.label}
                    help={ctl.range_text ? `Range: ${ctl.range_text}` : undefined}
                    value={Number(ctl.value)}
                    min={ctl.min ?? 0}
                    max={ctl.max ?? Math.max(100, Number(ctl.value) * 2)}
                    step={ctl.step}
                    decimals={ctl.step < 1 ? 2 : 0}
                    unit={ctl.unit}
                    disabled={ctl.access === "ro"}
                    disabledReason={ctl.access === "ro" ? "Read-only sensor metric" : undefined}
                    onchange={(v) => {
                      ctl.value = v;
                      void pushStandardControl(ctl, v);
                    }}
                  />
                {/if}
              {/each}
            </div>
          </details>
        {/if}

        <!-- Group 3: Dynamic Hardware / V4L2 Device Controls reported by Styx -->
        {#if styxDeviceControls.length > 0}
          <details class="grp-fold" open>
            <summary class="grp-sum">
              <span class="fold-chev" aria-hidden="true">▸</span>
              <Icon name="sliders" />
              <span>Sensor Hardware Controls ({styxDeviceControls.length})</span>
              <span class="sp"></span>
              <HelpTip text="Hardware-specific V4L2 / sensor registers exposed by this camera driver." />
            </summary>
            <div class="grp-body">
              {#each styxDeviceControls as dctl (dctl.id)}
                {#if dctl.kind === "bool"}
                  <label class="chk">
                    <input
                      type="checkbox"
                      checked={Boolean(dctl.value)}
                      onchange={(e) => {
                        const v = (e.currentTarget as HTMLInputElement).checked;
                        dctl.value = v;
                        void pushDeviceControl(dctl, v);
                      }}
                    />
                    <span>{dctl.name}</span>
                  </label>
                {:else if dctl.kind === "menu" && dctl.menu && dctl.menu.length > 0}
                  <label class="row-sel">
                    <span>{dctl.name}</span>
                    <select
                      class="sel mono"
                      value={Number(dctl.value)}
                      onchange={(e) => {
                        const v = Number((e.currentTarget as HTMLSelectElement).value);
                        dctl.value = v;
                        void pushDeviceControl(dctl, v);
                      }}
                    >
                      {#each dctl.menu as opt (opt.value)}
                        <option value={opt.value}>{opt.label}</option>
                      {/each}
                    </select>
                  </label>
                {:else}
                  <StudioControl
                    label={dctl.name}
                    value={Number(dctl.value)}
                    min={dctl.min ?? 0}
                    max={dctl.max ?? 100}
                    step={dctl.step}
                    decimals={dctl.step < 1 ? 2 : 0}
                    onchange={(v) => {
                      dctl.value = v;
                      void pushDeviceControl(dctl, v);
                    }}
                  />
                {/if}
              {/each}
            </div>
          </details>
        {/if}

        {#if !styxLoading && styxStandardControls.length === 0 && styxDeviceControls.length === 0 && styxModes.length === 0}
          <div class="note info" style="font-size:11px;line-height:1.45">
            This camera stream does not expose Styx ISP controls over Orion. Live preview, snapshot, and pop-out streaming remain active.
          </div>
        {/if}
      {/if}
    </div>
  </aside>
</div>

<style>
  .cam-workspace {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 340px;
    gap: 10px;
    overflow: hidden;
  }
  @media (max-width: 1020px) {
    .cam-workspace {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(200px, 1fr) minmax(220px, 0.92fr);
    }
  }
  .cam-main {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .cam-ph {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 6px 12px;
    min-height: 38px;
    padding: 6px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex-shrink: 0;
  }
  .cam-ph-group {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    min-width: 0;
  }
  .cam-ph-left {
    flex: 0 1 auto;
  }
  .cam-ph-left h2 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--fg);
  }
  .cam-picker {
    height: 24px;
    max-width: 240px;
    font-size: 11.5px;
    font-weight: 600;
    padding: 0 24px 0 8px;
  }
  .cam-ph-telemetry {
    flex: 1 1 auto;
    justify-content: center;
  }
  .cam-ph-acts {
    flex: 0 0 auto;
    justify-content: flex-end;
    gap: 5px;
  }
  .cam-mini-sel {
    height: 24px;
    font-size: 11px;
    padding: 0 24px 0 8px;
  }
  .cam-stage {
    flex: 1;
    min-height: 150px;
    background: var(--bg);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .cam-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .cam-foot {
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
  .ctl-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .grp-fold {
    border: 1px solid var(--hairline);
    border-radius: 5px;
    background: var(--inset);
    padding: 0 10px;
  }
  .grp-sum {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 0;
    font-size: 11px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-muted);
    cursor: pointer;
    user-select: none;
    list-style: none;
  }
  .grp-sum::-webkit-details-marker {
    display: none;
  }
  .fold-chev {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    font-size: 12px;
    color: var(--fg-muted);
    transition: transform 140ms ease, color 140ms ease;
    transform: rotate(0deg);
  }
  .grp-fold[open] > .grp-sum .fold-chev {
    transform: rotate(90deg);
    color: var(--accent-text);
  }
  .grp-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 10px;
    border-top: 1px solid var(--hairline);
    padding-top: 8px;
  }
  .field-lbl {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
    color: var(--fg-muted);
  }
  .seg-mini {
    display: flex;
    gap: 4px;
  }
  .chk {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--fg);
    cursor: pointer;
  }
  .row-sel {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
    color: var(--fg-muted);
  }
  .sp {
    flex: 1;
  }
</style>
