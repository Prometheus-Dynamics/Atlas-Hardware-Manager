// Persisted per-device customization: custom display name and icon accent color.
// Shared reactively by Devices.svelte, Sidebar.svelte, and device detail headers.

const STORAGE_KEY = "atlas.device.prefs.v1";

export type DevicePref = {
  name?: string;
  color?: string;
};

export const DEVICE_COLORS = [
  { label: "Default", value: "" },
  { label: "Crimson", value: "#e5484d" },
  { label: "Emerald", value: "#10b981" },
  { label: "Sky", value: "#38bdf8" },
  { label: "Amber", value: "#f59e0b" },
  { label: "Violet", value: "#a855f7" },
  { label: "Pink", value: "#ec4899" },
  { label: "Teal", value: "#14b8a6" },
] as const;

function loadPrefs(): Record<string, DevicePref> {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? (parsed as Record<string, DevicePref>) : {};
  } catch {
    return {};
  }
}

let store = $state<Record<string, DevicePref>>(loadPrefs());

function save() {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify($state.snapshot(store)));
  } catch {
    // Ignore storage quota / headless errors
  }
}

export function getDevicePref(id: string): DevicePref {
  return store[id] ?? {};
}

export function setDevicePref(id: string, patch: DevicePref) {
  const cur = store[id] ?? {};
  const next: DevicePref = {
    name: patch.name !== undefined ? patch.name.trim() || undefined : cur.name,
    color: patch.color !== undefined ? patch.color || undefined : cur.color,
  };
  if (!next.name && !next.color) {
    const copy = { ...store };
    delete copy[id];
    store = copy;
  } else {
    store = { ...store, [id]: next };
  }
  save();
}

export function customNameOf(id: string, fallback: string): string {
  return store[id]?.name || fallback;
}

export function customColorOf(id: string): string {
  return store[id]?.color || "";
}
