import type { Device } from "../api/types";
import type { IconName } from "../ui/Icon.svelte";

const defaultLabelOf = (d: Device): string =>
  (d.name || d.model_name || d.id || "").trim();

/** Choose a crisp, distinct SVG icon for each device category in the sidebar rail. */
export function deviceIcon(d: Device, labelOf: (dev: Device) => string = defaultLabelOf): IconName {
  const idLo = d.id.toLowerCase();
  const labelLo = labelOf(d).toLowerCase();
  const modelLo = (d.identity.model ?? d.model_name ?? "").toLowerCase();
  const prod = (d.identity.versions["product"] ?? "").toLowerCase();

  if (d.role === "controller" || idLo.includes("systemcore") || labelLo.includes("systemcore")) {
    return "systemcore";
  }
  if (d.identity.state === "boot-rom") return "plug";
  if (d.identity.state === "removable-disk") return "drive";
  if (prod.includes("photonvision") || prod.includes("pv20") || labelLo.includes("photon")) {
    return "aperture";
  }
  if (
    idLo.includes("esp32") ||
    labelLo.includes("esp32") ||
    modelLo.includes("esp32") ||
    labelLo.includes("waveshare") ||
    modelLo.includes("waveshare")
  ) {
    return "esp32";
  }
  if (
    idLo.includes("raze") ||
    labelLo.includes("raze") ||
    modelLo.includes("raze") ||
    idLo.startsWith("simulated:")
  ) {
    return "camera";
  }
  return "chip";
}

function baseShortLabel(d: Device, labelOf: (dev: Device) => string): string {
  const raw = labelOf(d).trim();
  const lo = raw.toLowerCase();
  const modelLo = (d.identity.model ?? d.model_name ?? "").toLowerCase();
  const prod = (d.identity.versions["product"] ?? "").toLowerCase();

  // 1. Controllers (SystemCore / roboRIO)
  if (d.role === "controller" || lo.includes("systemcore") || d.id.toLowerCase().includes("systemcore")) {
    const num = /(\d+)$/.exec(raw);
    if (num) return `SC ${num[1]}`;
    return "SysCore";
  }

  // 2. PhotonVision nodes
  if (prod.includes("photonvision") || prod.includes("pv20") || lo.includes("photon")) {
    const num = /(\d+)$/.exec(raw);
    return num ? `Phot ${num[1]}` : "Photon";
  }

  // 3. MCU / ESP32 boards (e.g. ESP32-C3, ESP32-C5, ESP32-P4, ESP32-S3 1.47B, ESP32-S3 3.16)
  const combined = `${raw} ${d.model_name ?? ""}`;
  const espMatch = /esp32[-_\s]?([a-z]\d)/i.exec(combined);
  if (espMatch) {
    const fam = espMatch[1]!.toUpperCase(); // C3, C5, P4, S3, C6, H2
    const rest = combined.slice((espMatch.index ?? 0) + espMatch[0].length);
    const sizeMatch = /\b(\d+\.\d{1,2})\s*[a-z]?\b/i.exec(rest);
    if (sizeMatch) return `${fam} ${sizeMatch[1]}`;
    const variantMatch = /\b(mini|zero|pro|touch|lcd|cam|eth|poe|devkit)\b/i.exec(rest);
    if (variantMatch && fam === "S3") {
      const v = variantMatch[1]!.slice(0, 4);
      return `${fam} ${v[0]!.toUpperCase()}${v.slice(1).toLowerCase()}`;
    }
    return fam;
  }

  // 4. Raze cameras (e.g. raze-e5226d57, raze-front, raze-2)
  if (lo.includes("raze") || d.id.toLowerCase().includes("raze") || modelLo.includes("raze")) {
    if (d.identity.state === "boot-rom") return "Raze BL";
    const roleMatch = /raze[-_\s]+(front|rear|back|left|right|intake|turret|top|bot)/i.exec(raw);
    if (roleMatch) {
      const r = roleMatch[1]!.toLowerCase();
      const abbr: Record<string, string> = {
        front: "Fr",
        rear: "Rr",
        back: "Bk",
        left: "Lt",
        right: "Rt",
        intake: "In",
        turret: "Tu",
        top: "Tp",
        bot: "Bt",
      };
      return `Raze ${abbr[r] ?? r.slice(0, 2)}`;
    }
    const shortNum = /raze[-_\s#]?(\d{1,2})\b/i.exec(raw);
    if (shortNum) return `Raze ${shortNum[1]}`;
    return "Raze";
  }

  // 5. Removable storage disks (e.g. "SD card 64 GB" -> "SD 64G")
  if (d.identity.state === "removable-disk") {
    const capMatch = /(\d+)\s*(gb|tb|mb)/i.exec(raw);
    if (capMatch) {
      const unit = capMatch[2]!.toUpperCase()[0];
      const prefix = lo.includes("sd") ? "SD" : lo.includes("usb") ? "USB" : "Disk";
      return `${prefix} ${capMatch[1]}${unit}`;
    }
    return raw.length <= 8 ? raw : "Disk";
  }

  // 6. Bootloaders
  if (d.identity.state === "boot-rom") {
    if (raw.length > 0 && raw.length <= 8 && !/^usb\b/i.test(raw)) return raw;
    if (lo.includes("usb")) return "USB BL";
    return "Boot";
  }

  // 7. Generic / bench / USB devices — keep concise human name (never mysterious 2-char initials)
  if (raw.length <= 8) return raw;
  const cleaned = raw
    .replace(/^usb[\s\-_]+/i, "USB ")
    .replace(/\s+/g, " ")
    .trim();
  if (cleaned.length <= 8) return cleaned;
  return cleaned.slice(0, 8).trimEnd();
}

function tailTag(d: Device, labelOf: (dev: Device) => string): string {
  const src = `${labelOf(d)} ${d.id}`;
  const hex = /([0-9a-f]{2})\b/gi;
  let last = "";
  let m: RegExpExecArray | null;
  while ((m = hex.exec(src)) !== null) {
    last = m[1]!;
  }
  if (last) return last.toLowerCase();
  const alnum = d.id.replace(/[^a-z0-9]/gi, "");
  return alnum.slice(-2).toLowerCase();
}

/**
 * Compute crisp, human-readable, collision-free short labels for every device in the
 * collapsed 72 px vertical icon rail. Guarantees no two visible devices ever show an
 * identical cryptic label.
 */
export function buildCollapsedLabels(
  devices: Device[],
  labelOf: (dev: Device) => string = defaultLabelOf,
): Map<string, string> {
  const baseById = new Map<string, string>();
  const buckets = new Map<string, Device[]>();

  for (const d of devices) {
    const base = baseShortLabel(d, labelOf);
    baseById.set(d.id, base);
    const key = base.toLowerCase();
    const list = buckets.get(key) ?? [];
    list.push(d);
    buckets.set(key, list);
  }

  const out = new Map<string, string>();
  for (const [, list] of buckets) {
    if (list.length === 1) {
      const only = list[0]!;
      out.set(only.id, baseById.get(only.id)!);
      continue;
    }

    // Multiple devices collided on the same base label — disambiguate cleanly!
    const tails = list.map((d) => tailTag(d, labelOf));
    const uniqueTails = new Set(tails.filter(Boolean)).size === list.length;

    list.forEach((d, idx) => {
      const base = baseById.get(d.id)!;
      const stem = base.length > 5 ? base.slice(0, 5).trimEnd() : base;
      if (uniqueTails && tails[idx]) {
        out.set(d.id, `${stem}·${tails[idx]}`);
      } else {
        out.set(d.id, `${stem} #${idx + 1}`);
      }
    });
  }

  return out;
}
