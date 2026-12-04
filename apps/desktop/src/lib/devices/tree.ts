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

export function tree(inventory: Inventory): Groups {
  const devices = [...inventory.devices].sort(byName);
  const online = devices.filter((device) => device.presence === "online");
  const controllers = online.filter((device) => device.role === "controller");
  const disks = online.filter((device) => device.identity.state === "removable-disk");
  const bootloaders = online.filter((device) => device.identity.state === "boot-rom");
  const boards = online.filter(
    (device) =>
      device.role !== "controller" &&
      device.identity.state !== "boot-rom" &&
      device.identity.state !== "removable-disk" &&
      device.identity.state !== "robot-device",
  );
  const offline = devices.filter(
    (device) => device.presence === "offline" && device.identity.state !== "robot-device",
  );
  return { controllers, boards, bootloaders, disks, offline };
}
