// What kind of device a row is, from its identity and links alone: pure (no stores), so plain specs can test it.
import type { Device } from "../api/types";

export function isHosted(device: Device): boolean {
  return device.identity.attributes["hosted.resource"] !== undefined;
}

export function isUsbSerialMcu(device: Device): boolean {
  return (
    !isHosted(device) &&
    device.role !== "controller" &&
    device.identity.state !== "boot-rom" &&
    device.identity.state !== "removable-disk" &&
    device.identity.state !== "robot-device" &&
    device.links.some((sighting) => sighting.kind.kind === "usb-serial")
  );
}

/** The device list's product badge: what the device is, in a customer's words (no chip or vendor names). */
export function productBadge(device: Device): { label: string; tone: "acc" | "info" | "ok" | "warn" | "neu" } {
  if (device.role === "controller") return { label: "SystemCore", tone: "warn" };
  if (device.identity.state === "boot-rom") return { label: "Bootloader", tone: "acc" };
  if (device.identity.state === "removable-disk") return { label: "Storage Disk", tone: "neu" };
  if (isUsbSerialMcu(device)) return { label: "Microcontroller", tone: "info" };
  const prod = (device.identity.versions["product"] ?? device.identity.versions["slot"] ?? "").toLowerCase();
  if (prod.includes("photonvision") || prod.includes("pv20")) return { label: "PhotonVision", tone: "info" };
  if (prod.includes("helios")) return { label: "HeliOS next", tone: "acc" };
  if (prod.includes("bench")) return { label: "raze-bench", tone: "ok" };
  if (prod) return { label: device.identity.versions["product"] ?? prod, tone: "neu" };
  return { label: device.model_name ?? device.identity.model ?? "Orion Node", tone: "neu" };
}
