// Device display metadata: human name, kind subtitle, state tone/word, route destination,
// and reachability chips. Shared by Sidebar, Devices list, and detail screens.

import type { Device, Link, LinkSighting } from "../api/types";
import type { IconName } from "../ui/Icon.svelte";
import { size } from "../ui/format";
import { customNameOf } from "./prefs.svelte";

export type Tone = "ok" | "warn" | "err" | "info" | "acc" | "off";
export type StateWord = { tone: Tone; word: string; dot: Tone | "ring" };

export function stateOf(device: Device): StateWord {
  if (device.presence === "offline") return { tone: "off", word: "Offline", dot: "off" };
  const { state, lemnos } = device.identity;
  switch (state) {
    case "running":
      if (lemnos.state === "not-answering") return { tone: "err", word: "Lemnos not answering", dot: "err" };
      if (lemnos.state === "revision-mismatch") return { tone: "warn", word: "Update available", dot: "warn" };
      return { tone: "ok", word: "Online", dot: "ok" };
    case "recovery":
      return { tone: "warn", word: "Recovery", dot: "warn" };
    case "boot-rom":
      return { tone: "acc", word: "Boot ROM, waiting", dot: "acc" };
    case "removable-disk":
      return { tone: "info", word: "Removable disk", dot: "info" };
    case "robot-device":
      if (device.role === "controller") {
        if (device.orion_ready === true) return { tone: "ok", word: "Orion ready", dot: "ok" };
        return { tone: "warn", word: "Needs Orion", dot: "warn" };
      }
      return { tone: "ok", word: "Reporting", dot: "ok" };
  }
}

/** Whether this device is reached over a USB-serial MCU link (not a boot ROM, disk, or controller). */
/** A device a host serves: a microcontroller the app's local server finds on a USB serial port, keyed by its
 *  board and chip id. Its page is the board page, read from its resource. */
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

/** Where a device's row or tree entry leads. */
export function pageOf(device: Device): "board" | "flash" | "disk" | "systemcore" {
  if (device.role === "controller") return "systemcore";
  if (device.presence === "online" && device.identity.state === "boot-rom") return "flash";
  if (device.identity.state === "removable-disk") return "disk";
  // A plain USB serial chip (no HeliOS device on it) is flashed on the Flash page, its Espressif row.
  if (isUsbSerialMcu(device)) return "flash";
  return "board";
}

export function argOf(device: Device): string {
  return device.id;
}

export function canFlash(device: Device): boolean {
  return device.presence === "online" && device.identity.state === "boot-rom" && device.shown.includes("flash");
}

const diskSize = (device: Device) => {
  const bytes = Number(device.identity.attributes["size-bytes"]);
  return Number.isFinite(bytes) && bytes > 0 ? size(bytes) : "";
};

const romModel = (model: string) => model.replace(/\s*\([0-9a-f]{4}:[0-9a-f]{4}\)$/i, "");

const romFamily = (model: string) => {
  const found = /^(.+?)\s+boot ROM$/i.exec(romModel(model));
  return found ? `${found[1]} family` : romModel(model);
};

export function defaultNameOf(device: Device): string {
  if (device.label !== null || device.identity.name !== null) return device.name;
  const model = device.model_name ?? device.identity.model;
  if (model === null) return device.name;
  if (device.identity.state === "boot-rom") return romModel(model);
  return device.identity.state === "removable-disk" ? `${model} ${diskSize(device)}`.trim() : model;
}

export function nameOf(device: Device): string {
  return customNameOf(device.id, defaultNameOf(device));
}

/** Distinctive OS / Product icon per device category and firmware stack. */
export function deviceIconOf(device: Device): IconName {
  if (device.role === "controller") return "systemcore";
  if (device.identity.state === "boot-rom") return "bolt";
  if (device.identity.state === "removable-disk") return "drive";
  if (isUsbSerialMcu(device)) return "esp32";
  const prod = (device.identity.versions["product"] ?? device.identity.versions["slot"] ?? "").toLowerCase();
  if (prod.includes("photonvision") || prod.includes("pv20")) return "photon";
  if (prod.includes("helios")) return "helios";
  if ((device.identity.model ?? "").toLowerCase().includes("raze") || prod.includes("bench")) return "camera";
  return "chip";
}

export function kindOf(device: Device): string {
  const { state, versions, attributes, model } = device.identity;
  const named = device.label !== null || device.identity.name !== null;
  const what = device.model_name ?? model ?? "";
  if (state === "removable-disk") return (attributes["device"] ?? "").replace(/^.*\//, "");
  if (state === "running" || state === "recovery") {
    const version = versions["os"] ?? versions["firmware"] ?? versions["bootloader"];
    return [versions["product"] ?? what, version].filter(Boolean).join(" ");
  }
  if (state === "boot-rom") return named && what ? romFamily(what) : "";
  return named ? what : "";
}

const LIVE_MS = 150_000;

function isLocalSocketAddress(address: string, linkId: string): boolean {
  return (
    linkId === "local-orion" ||
    address.startsWith("unix:") ||
    address.startsWith("orion+unix://") ||
    address.includes("/run/orion/")
  );
}

function host(address: string): string {
  const found = /^[a-z+]+:\/\/([^:/]+)/.exec(address);
  return found?.[1] ?? address;
}

function linkWord(
  sighting: LinkSighting,
  links: Link[],
  alone: boolean,
  hasEthernetHost: boolean,
  names: (id: string) => string | undefined,
): string {
  if (isLocalSocketAddress(sighting.address, sighting.link)) {
    return "Local Board";
  }
  const label = links.find((link) => link.id === sighting.link)?.label ?? sighting.link;
  switch (sighting.kind.kind) {
    case "usb-network": {
      const ip = /^[a-z+]+:\/\/([^:/]+)/.exec(sighting.address)?.[1];
      return ip && !hasEthernetHost ? `${label} · ${ip}` : label;
    }
    case "usb-serial":
      return label;
    case "ethernet": {
      const h = host(sighting.address);
      if (h.startsWith("unix:") || h.includes("/run/orion/")) return "Local Board";
      return alone ? `network ${h}` : h;
    }
    case "usb-boot":
      return `${label} ${sighting.address} · boot ROM`;
    case "local-disk":
      return label;
    case "gateway": {
      const via = sighting.kind.via as { family?: string; serial?: string; node?: string };
      const id = via.family !== undefined ? `${via.family}:${via.serial}` : (via.node ?? "");
      return `USB via ${names(id) ?? id}`;
    }
    case "simulated":
      return "simulated";
  }
}

export function reachedBy(device: Device, links: Link[], names: (id: string) => string | undefined): string[] {
  const live =
    device.presence === "online"
      ? device.links.filter((sighting) => sighting.last_seen_ms >= device.last_seen_ms - LIVE_MS)
      : device.links;
  const ORDER = ["usb-network", "usb-serial", "usb-boot", "local-disk", "ethernet", "gateway", "simulated"];
  const shown = (live.length > 0 ? live : device.links.slice(-1))
    .slice()
    .sort((a, b) => ORDER.indexOf(a.kind.kind) - ORDER.indexOf(b.kind.kind) || a.link.localeCompare(b.link));
  const hasEthernetHost = shown.some((sighting) => sighting.kind.kind === "ethernet");
  return shown.map((sighting) => linkWord(sighting, links, shown.length === 1, hasEthernetHost, names));
}
