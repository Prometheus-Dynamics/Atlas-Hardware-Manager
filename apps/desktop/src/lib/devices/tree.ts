// Clean device grouping for the sidebar and unified Devices view: Controllers, Boards,
// Removable disks, and Offline. One record per device, no Robot wrapper section.

import type { Device, Inventory } from "../api/types";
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
};

const byName = (a: Device, b: Device) => nameOf(a).localeCompare(nameOf(b)) || a.id.localeCompare(b.id);

/** The device a record is reached through, when its followed link is a gateway. */
export function gatewayOf(device: Device): string | undefined {
  const followed = device.links.find((sighting) => sighting.link === device.identity.link);
  if (followed?.kind.kind !== "gateway") return undefined;
  const via = followed.kind.via as { family?: string; serial?: string; node?: string };
  return via.family !== undefined ? `${via.family}:${via.serial}` : via.node;
}

/** Extract a normalized board serial token for cross-mode (boot-ROM <-> running) deduplication. */
function serialOf(device: Device): string {
  const s = (device.serial ?? device.id.split(":")[1] ?? "").toLowerCase();
  return s.replace(/[^0-9a-f]/g, "");
}

function samePhysicalBoard(offlineDev: Device, onlineList: Device[]): boolean {
  const offSer = serialOf(offlineDev);
  if (offSer.length < 6) return false;
  return onlineList.some((on) => {
    const onSer = serialOf(on);
    if (onSer.length < 6) return false;
    return onSer === offSer || onSer.endsWith(offSer) || offSer.endsWith(onSer);
  });
}

export function tree(inventory: Inventory): Groups {
  const devices = [...inventory.devices].sort(byName);
  const online = devices.filter((device) => device.presence === "online");
  const controllers = online.filter((device) => device.role === "controller");
  const controllerIps = new Set(controllers.map((c) => c.ip).filter((ip): ip is string => Boolean(ip)));
  const controllerOrionIds = new Set(
    controllers.map((c) => c.orion_id).filter((oid): oid is string => Boolean(oid)),
  );
  const disks = online.filter((device) => device.identity.state === "removable-disk");
  const bootloaders = online.filter((device) => device.identity.state === "boot-rom");
  const boards = online.filter(
    (device) =>
      device.role !== "controller" &&
      device.identity.state !== "boot-rom" &&
      device.identity.state !== "removable-disk" &&
      device.identity.state !== "robot-device" &&
      !controllerOrionIds.has(device.id) &&
      !(device.ip && controllerIps.has(device.ip)),
  );
  // Never keep stale offline USB boot-ROM ghosts (a bootloader only exists while connected),
  // and dedupe offline records whose serial (or 8-char suffix) or controller IP is already online.
  const seenOfflineSerials = new Set<string>();
  const offline = devices.filter((device) => {
    if (device.presence !== "offline") return false;
    if (device.identity.state === "robot-device" || device.identity.state === "boot-rom") return false;
    if (controllerOrionIds.has(device.id)) return false;
    if (device.ip && controllerIps.has(device.ip)) return false;
    if (samePhysicalBoard(device, online)) return false;
    const ser = serialOf(device);
    if (ser.length >= 6) {
      if (seenOfflineSerials.has(ser)) return false;
      seenOfflineSerials.add(ser);
    }
    return true;
  });
  return { controllers, boards, bootloaders, disks, offline };
}
