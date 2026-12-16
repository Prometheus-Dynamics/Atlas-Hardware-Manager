// Pure camera topic filtering & cross-convention camera ID matching (`cameraMatch.ts`):
// - Defense-in-depth filter rejecting non-camera topics (such as `lemnos.lights.values`)
// - Normalizes Styx / Daedalus / Orion camera identifiers cleanly:
//     `usb_xhci-hcd_1-1-...` <-> `styx.usb:xhci-hcd.1-1.preview`
//     `lemnos_cam0-sensor-....isp1` <-> `styx.lemnos:cam0-sensor.preview`
//   while strictly refusing to match distinct sensors (`cam0` vs `cam1`, `usb` vs `lemnos`, port `1-1` vs `1-2`).
import type { BoardCamera } from "../board/types";

const NON_CAMERA_TOPIC_RE =
  /(?:^|[.:/_-])(lights|leds?|led_ring|imu|gyro|accel|mag|power|ina|thermal|temp|detections|calibration|journal|logs|nt4|slot|boot|system)(?:$|[.:/_-])/i;

/**
 * Defense-in-depth filter rejecting non-camera topics (such as `lemnos.lights.values`) that may
 * leak into `board.cameras[]` on older board builds.
 */
export function isRealCamera(cam: BoardCamera | null | undefined): cam is BoardCamera {
  if (!cam) return false;
  if (cam.kind === "http") return Boolean(cam.url);
  const topic = (cam.topic ?? "").trim();
  const id = (cam.id ?? "").trim();
  const name = (cam.name ?? "").trim();
  const field = (cam.field ?? "").trim();
  if (field.toLowerCase() === "values" && /lights/i.test(`${topic} ${id} ${name}`)) return false;
  if (NON_CAMERA_TOPIC_RE.test(topic)) return false;
  if (NON_CAMERA_TOPIC_RE.test(id) && !/preview|cam|styx|video|usb|stereo/i.test(id)) return false;
  if (/\blights\.values\b/i.test(`${topic} ${id} ${name}`)) return false;
  return true;
}

export function filterRealCameras(list: readonly BoardCamera[] | null | undefined): BoardCamera[] {
  if (!Array.isArray(list)) return [];
  return list.filter(isRealCamera);
}

/** Whether a camera source is a recorded/synthetic replay source (`replay-room`, `replay:*`, or Styx `replay: true`). */
export function isReplayCamera(cam: BoardCamera | null | undefined): boolean {
  if (!cam) return false;
  if (cam.kind === "topic" && cam.styx?.replay === true) return true;
  const hay = [
    cam.id,
    cam.name,
    cam.kind === "topic" ? cam.topic : cam.url,
    cam.kind === "topic" ? (cam.styx?.label ?? "") : "",
    cam.kind === "topic" ? (cam.styx?.camera ?? "") : "",
  ]
    .join(" ")
    .toLowerCase();
  return /\breplay-room\b/.test(hay) || /(?:^|\s|[/._-])replay[:_-]/i.test(hay);
}

/** Real cameras filtered for live pickers: excludes replay sources unless `includeReplay` is explicitly enabled. */
export function filterLiveCameras(
  list: readonly BoardCamera[] | null | undefined,
  includeReplay = false,
): BoardCamera[] {
  const real = filterRealCameras(list);
  return includeReplay ? real : real.filter((c) => !isReplayCamera(c));
}

/** All identity strings associated with a `BoardCamera` (Styx id, topic, id, name). */
export function cameraIdentifiers(cam: BoardCamera | null | undefined): string[] {
  if (!cam) return [];
  const out: string[] = [];
  if (cam.kind === "topic") {
    if (cam.styx?.camera) out.push(cam.styx.camera);
    if (cam.topic) out.push(cam.topic);
  }
  if (cam.id) out.push(cam.id);
  if (cam.name) out.push(cam.name);
  return out;
}

const CAMERA_NOISE_TOKENS = new Set([
  "styx",
  "preview",
  "frame",
  "frames",
  "stream",
  "video",
  "mjpeg",
  "jpg",
  "jpeg",
  "isp",
  "isp0",
  "isp1",
  "sensor",
  "camera",
  "raw",
  "rgb",
  "nv12",
  "yuyv",
  "v4l2",
  "uvc",
  "dev",
  "values",
]);

function normalizeCameraSig(raw: string | null | undefined): {
  rawLower: string;
  camNum: string | null;
  usbPort: string | null;
  isUsb: boolean;
  isLemnos: boolean;
  core: string[];
} {
  const s = (raw ?? "").trim().toLowerCase();
  const camMatch = /\bcam(\d+)\b/i.exec(s) ?? /cam(\d+)/i.exec(s);
  const camNum = camMatch ? `cam${camMatch[1]}` : null;
  // Match USB bus-port patterns like `xhci-hcd.1-1`, `xhci-hcd_1-1-1.0`, `usb-1-1:1.0`, `1-1.2`
  const usbPortMatch =
    /(?:xhci[_.-]?hcd|usb)[_.:/-]+(\d+[-_]\d+)(?:[-_.:]|$)/i.exec(s) ??
    /(?:^|[_.:/-])(\d+-\d+)(?:[-_.:]|$)/.exec(s);
  const usbPort = usbPortMatch ? usbPortMatch[1]!.replace(/_/g, "-") : null;
  const isUsb = /\busb\b|usb[_.:/-]|xhci/i.test(s);
  const isLemnos = /\blemnos\b|lemnos[_.:/-]|csi/i.test(s);
  const tokens = s
    .split(/[^a-z0-9]+/g)
    .filter((t) => t.length > 0 && !CAMERA_NOISE_TOKENS.has(t));
  const core: string[] = [];
  for (const t of tokens) {
    if (!core.includes(t)) core.push(t);
  }
  return { rawLower: s, camNum, usbPort, isUsb, isLemnos, core };
}

/**
 * Matches two camera identifiers across Styx/Daedalus/Orion naming conventions:
 * - `usb_xhci-hcd_1-1-...` <-> `styx.usb:xhci-hcd.1-1.preview`
 * - `lemnos_cam0-sensor-....isp1` <-> `styx.lemnos:cam0-sensor.preview`
 * Strictly refuses to match distinct sensors (`cam0` vs `cam1`, `usb` vs `lemnos`, port `1-1` vs `1-2`).
 */
export function camerasMatch(a: string | null | undefined, b: string | null | undefined): boolean {
  if (!a || !b) return false;
  const sa = normalizeCameraSig(a);
  const sb = normalizeCameraSig(b);
  if (!sa.rawLower || !sb.rawLower) return false;
  if (sa.rawLower === sb.rawLower) return true;
  if (sa.camNum && sb.camNum && sa.camNum !== sb.camNum) return false;
  if (sa.usbPort && sb.usbPort && sa.usbPort !== sb.usbPort) return false;
  if ((sa.isUsb && sb.isLemnos) || (sa.isLemnos && sb.isUsb)) return false;

  if (sa.camNum && sb.camNum && sa.camNum === sb.camNum) return true;
  if (sa.usbPort && sb.usbPort && sa.usbPort === sb.usbPort) return true;
  if (sa.isUsb && sb.isUsb && !sa.usbPort && !sb.usbPort) return true;

  if (sa.core.length > 0 && sb.core.length > 0) {
    const aStr = sa.core.join("-");
    const bStr = sb.core.join("-");
    if (aStr === bStr) return true;
    const setA = new Set(sa.core);
    const setB = new Set(sb.core);
    const small = setA.size <= setB.size ? setA : setB;
    const big = setA.size <= setB.size ? setB : setA;
    let hits = 0;
    for (const tok of small) {
      if (big.has(tok)) hits++;
    }
    if (small.size >= 2 && hits === small.size) return true;
    if (small.size === 1 && hits === 1) {
      const only = [...small][0]!;
      if (only !== "lemnos" && only !== "usb" && only !== "xhci" && only !== "hcd") return true;
    }
  }
  return false;
}

export function cameraMatchesTarget(
  cam: BoardCamera | null | undefined,
  target: string | null | undefined,
): boolean {
  if (!cam || !target) return false;
  for (const ident of cameraIdentifiers(cam)) {
    if (camerasMatch(ident, target)) return true;
  }
  return false;
}

export function findMatchingCamera(
  list: readonly BoardCamera[],
  target: string | null | undefined,
): BoardCamera | null {
  if (!target) return null;
  for (const cam of list) {
    if (cameraMatchesTarget(cam, target)) return cam;
  }
  return null;
}

export function isStereoCameraCandidate(cam: BoardCamera): boolean {
  const hay = cameraIdentifiers(cam).join(" ").toLowerCase();
  return /\bstereo\b|\bsbs\b|\bdepth\b|\busb\b|usb[:_.-]|xhci/i.test(hay);
}
