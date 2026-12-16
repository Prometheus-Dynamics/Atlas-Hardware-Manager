// Clean device grouping for the sidebar and unified Devices view: Controllers, Boards,
// Bootloaders, Removable disks, and Offline. One record per physical device, deduplicating
// boot-ROM <-> offline running board pairs by serial, serial suffix, remembered USB port/path,
// or active flash/update target.

import type { Device, Inventory } from "../api/types";
import type { FlashRun } from "../flash/types";
import { nameOf } from "./state";

export type Groups = {
  /** Online robot controllers (e.g. SystemCore). */
  controllers: Device[];
  /** Online running/recovery boards and MCUs. */
  boards: Device[];
  /** Generic USB bootloader devices waiting to be flashed (never mislabeled as a specific board). */
  bootloaders: Device[];
  /** Removable disks for direct image writes. */
  disks: Device[];
  /** Offline devices remembered from previous scans. */
  offline: Device[];
  /** Live transitional status badge per device id (e.g. `Bootloader · Updating…`, `Rebooting…`). */
  statusText: Record<string, string>;
};

const byName = (a: Device, b: Device) => nameOf(a).localeCompare(nameOf(b)) || a.id.localeCompare(b.id);

/** Tracks board ids currently executing an in-place OTA reboot/verification so sidebar rows stay calm. */
const activeOtaReboots = new Map<string, string>();
let otaRebootEpoch = 0;

export function setBoardUpdateActivity(id: string, status: string | null): void {
  if (status) activeOtaReboots.set(id, status);
  else activeOtaReboots.delete(id);
  otaRebootEpoch++;
}

export function getBoardUpdateActivity(id: string): string | undefined {
  void otaRebootEpoch;
  return activeOtaReboots.get(id);
}

/** The device a record is reached through, when its followed link is a gateway. */
export function gatewayOf(device: Device): string | undefined {
  const followed = device.links.find((sighting) => sighting.link === device.identity.link);
  if (followed?.kind.kind !== "gateway") return undefined;
  const via = followed.kind.via as { family?: string; serial?: string; node?: string };
  return via.family !== undefined ? `${via.family}:${via.serial}` : via.node;
}

/** Extract a normalized board serial token for cross-mode (boot-ROM <-> running) deduplication. */
export function serialOf(device: Device): string {
  const s = (device.serial ?? device.id.split(":")[1] ?? "").toLowerCase();
  return s.replace(/[^0-9a-f]/g, "");
}

/** Extract a normalized physical USB bus-port token (e.g. `1-2`, `1-2.3`) when present. */
export function normalizeUsbPort(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const cleaned = raw.trim().toLowerCase().replace(/^usb[:-]/, "");
  for (const tok of cleaned.split(/[/:_\s,]+/)) {
    if (/^\d+-\d+(?:\.\d+)*$/.test(tok)) return tok;
  }
  return null;
}

export function usbPortOf(device: Device): string | null {
  if (device.usb_port) {
    const p = normalizeUsbPort(device.usb_port);
    if (p) return p;
  }
  const attrs = device.identity.attributes ?? {};
  for (const key of ["usb.port", "usb_port", "usb.path", "usb_path", "port"]) {
    const p = normalizeUsbPort(attrs[key]);
    if (p) return p;
  }
  if (device.identity.state === "boot-rom") {
    const p = normalizeUsbPort(device.identity.address);
    if (p) return p;
  }
  for (let i = device.links.length - 1; i >= 0; i--) {
    const link = device.links[i]!;
    if (link.kind.kind === "usb-boot" || link.kind.kind === "usb-serial" || link.kind.kind === "usb-network") {
      const p = normalizeUsbPort(link.address);
      if (p) return p;
    }
  }
  return null;
}

function serialsMatch(a: string, b: string): boolean {
  if (a.length < 6 || b.length < 6) return false;
  return (
    a === b ||
    a.endsWith(b) ||
    b.endsWith(a) ||
    (a.length >= 8 && b.length >= 8 && a.slice(-8) === b.slice(-8))
  );
}

function samePhysicalBoard(offlineDev: Device, onlineList: Device[], activeFlashPort: string | null, activeFlashIds: Set<string>): Device | undefined {
  const offSer = serialOf(offlineDev);
  const offPort = usbPortOf(offlineDev);
  if (activeFlashIds.has(offlineDev.id)) {
    const flashRom = onlineList.find((on) => on.identity.state === "boot-rom" && activeFlashIds.has(on.id));
    if (flashRom) return flashRom;
  }
  return onlineList.find((on) => {
    if (on.merged_offline_id && on.merged_offline_id === offlineDev.id) return true;
    if (serialsMatch(offSer, serialOf(on))) return true;
    const onPort = usbPortOf(on);
    if (offPort && onPort && offPort === onPort) return true;
    if (activeFlashPort && offPort && offPort === activeFlashPort && on.identity.state === "boot-rom") return true;
    return false;
  });
}

export function tree(inventory: Inventory, flashRun?: FlashRun | null): Groups {
  const devices = [...inventory.devices].sort(byName);
  const online = devices.filter((device) => device.presence === "online");
  const controllers = online.filter((device) => device.role === "controller");
  const controllerIps = new Set(controllers.map((c) => c.ip).filter((ip): ip is string => Boolean(ip)));
  const controllerOrionIds = new Set(
    controllers.map((c) => c.orion_id).filter((oid): oid is string => Boolean(oid)),
  );
  const disks = online.filter((device) => device.identity.state === "removable-disk");
  const rawBootloaders = online.filter((device) => device.identity.state === "boot-rom");
  const boards = online.filter(
    (device) =>
      device.role !== "controller" &&
      device.identity.state !== "boot-rom" &&
      device.identity.state !== "removable-disk" &&
      device.identity.state !== "robot-device" &&
      !controllerOrionIds.has(device.id) &&
      !(device.ip && controllerIps.has(device.ip)),
  );

  const flashActive = flashRun != null && (flashRun.status === "queued" || flashRun.status === "running");
  const activeFlashPort = flashActive ? normalizeUsbPort(flashRun.port) : null;
  const activeFlashIds = new Set<string>();
  if (flashActive) {
    activeFlashIds.add(flashRun.device);
    if (flashRun.new_identity) activeFlashIds.add(flashRun.new_identity);
  }

  const statusText: Record<string, string> = {};
  for (const dev of devices) {
    if (dev.activity_status) {
      statusText[dev.id] = dev.activity_status;
    } else if (activeOtaReboots.has(dev.id)) {
      statusText[dev.id] = activeOtaReboots.get(dev.id)!;
    }
  }

  // Clone bootloaders so we can annotate merged names/statuses without mutating store objects.
  const bootloaders = rawBootloaders.map((rom) => {
    const port = usbPortOf(rom);
    const isFlashing =
      flashActive &&
      (activeFlashIds.has(rom.id) || (activeFlashPort !== null && port === activeFlashPort));
    if (isFlashing && !statusText[rom.id]) {
      statusText[rom.id] = "Bootloader · Updating…";
    }
    return rom;
  });

  // Never keep stale offline USB boot-ROM ghosts (a bootloader only exists while connected),
  // and dedupe offline records whose serial/suffix, remembered USB port/path, controller IP,
  // or active flash target is already online (including online bootloaders!).
  const mergedBootNames = new Map<string, string>();
  const seenOfflineSerials = new Set<string>();
  const offline = devices.filter((device) => {
    if (device.presence !== "offline") return false;
    if (
      device.identity.state === "robot-device" ||
      device.identity.state === "boot-rom" ||
      device.identity.state === "removable-disk"
    )
      return false;
    if (controllerOrionIds.has(device.id)) return false;
    if (device.ip && controllerIps.has(device.ip)) return false;
    const matchedOnline = samePhysicalBoard(device, online, activeFlashPort, activeFlashIds);
    if (matchedOnline) {
      if (matchedOnline.identity.state === "boot-rom") {
        const friendly = device.label ?? device.identity.name ?? (device.name !== device.id ? device.name : null);
        if (friendly && !mergedBootNames.has(matchedOnline.id)) {
          mergedBootNames.set(matchedOnline.id, friendly);
        }
        if (activeOtaReboots.has(device.id) && !statusText[matchedOnline.id]) {
          statusText[matchedOnline.id] = activeOtaReboots.get(device.id)!;
        }
      }
      return false;
    }
    const ser = serialOf(device);
    if (ser.length >= 6) {
      if (seenOfflineSerials.has(ser)) return false;
      seenOfflineSerials.add(ser);
    }
    return true;
  });

  const finalBootloaders = bootloaders.map((rom) => {
    const mergedName = mergedBootNames.get(rom.id);
    if (mergedName && rom.label === null && rom.identity.name === null) {
      return { ...rom, name: mergedName, identity: { ...rom.identity, name: mergedName } };
    }
    return rom;
  });

  return { controllers, boards, bootloaders: finalBootloaders, disks, offline, statusText };
}
