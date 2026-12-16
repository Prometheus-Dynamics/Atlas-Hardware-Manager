// Shared navigation placement & URL host rewriting helpers for board add-ons.
// Used by both AddonsWorkspace.svelte and Board.svelte so user-chosen placement
// ("top" | "pipelines" | "system" | "addons") stays synchronized in real time.

export type AddonPlacement = "top" | "pipelines" | "system" | "addons";

export const ADDON_PLACEMENTS: { id: AddonPlacement; label: string; help: string }[] = [
  { id: "top", label: "Top Bar tab", help: "Show as a first-class tab in the board top bar" },
  { id: "pipelines", label: "Under Cameras & Pipelines", help: "Show inside the Cameras & Pipelines dropdown" },
  { id: "system", label: "Inside System ▾", help: "Show inside the System utilities dropdown" },
  { id: "addons", label: "Add-ons tab only", help: "Keep inside the Add-ons workspace only" },
];

export const ADDON_PLACEMENT_EVENT = "atlas:addon-placement-changed";

const STORAGE_PREFIX = "atlas.addon.placement.v1:";

export function normalizePlacement(raw: unknown): AddonPlacement | null {
  if (typeof raw !== "string") return null;
  const s = raw.trim().toLowerCase();
  if (s === "top" || s === "pipelines" || s === "system" || s === "addons") return s;
  return null;
}

export function readAddonPlacementOverrides(boardId: string): Record<string, AddonPlacement> {
  if (typeof window === "undefined" || !boardId) return {};
  try {
    const raw = window.localStorage?.getItem(`${STORAGE_PREFIX}${boardId}`);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    if (!parsed || typeof parsed !== "object") return {};
    const out: Record<string, AddonPlacement> = {};
    for (const [k, v] of Object.entries(parsed)) {
      const p = normalizePlacement(v);
      if (p) out[k] = p;
    }
    return out;
  } catch {
    return {};
  }
}

export function resolveAddonPlacement(
  boardId: string,
  addonName: string,
  boardDefault: unknown,
  overrides?: Record<string, AddonPlacement>,
): AddonPlacement {
  const map = overrides ?? readAddonPlacementOverrides(boardId);
  return map[addonName] ?? normalizePlacement(boardDefault) ?? "addons";
}

export function saveAddonPlacement(boardId: string, addonName: string, placement: AddonPlacement): Record<string, AddonPlacement> {
  const next = { ...readAddonPlacementOverrides(boardId), [addonName]: placement };
  if (typeof window !== "undefined" && boardId) {
    try {
      window.localStorage?.setItem(`${STORAGE_PREFIX}${boardId}`, JSON.stringify(next));
    } catch {
      // Ignore private-mode storage errors.
    }
    window.dispatchEvent(new CustomEvent(ADDON_PLACEMENT_EVENT, { detail: { boardId, addonName, placement } }));
  }
  return next;
}

const IPV4_RE = /^\d{1,3}(?:\.\d{1,3}){3}$/;

/**
 * Extracts a direct IPv4/IPv6 host from a board's connection address (`172.31.209.217:4840`,
 * `http://172.31.12.81:5800`, `[fd00::1]:4840`), returning `null` for non-IP or `.local` addresses
 * so simulated tests (`sim-board.local`) remain untouched while real boards bypass WebKitGTK `.local` mDNS stalls.
 */
export function extractDirectBoardIp(address: string | null | undefined): string | null {
  if (!address || typeof address !== "string") return null;
  let s = address.trim();
  if (!s) return null;
  // Hosted addresses can be `<host>/<resource>`
  const slash = s.indexOf("://");
  if (slash >= 0) s = s.slice(slash + 3);
  const pathIdx = s.indexOf("/");
  if (pathIdx >= 0) s = s.slice(0, pathIdx);
  if (s.startsWith("[")) {
    const end = s.indexOf("]");
    if (end > 1) {
      const inner = s.slice(1, end);
      return inner.includes(":") ? inner : null;
    }
    return null;
  }
  const colon = s.lastIndexOf(":");
  const host = colon > 0 && /^\d+$/.test(s.slice(colon + 1)) ? s.slice(0, colon) : s;
  if (IPV4_RE.test(host) && !host.startsWith("127.")) return host;
  return null;
}

/** Rewrites `.local` add-on URLs to a direct board IP/host when available so WebKitGTK loads iframes & MJPEG streams cleanly. */
export function resolveAddonUrl(rawUrl: string | null | undefined, host: string | null | undefined): string | undefined {
  if (!rawUrl) return undefined;
  const at = URL.canParse(rawUrl) ? new URL(rawUrl) : null;
  const h = host?.trim();
  if (!at || !h || !at.hostname.endsWith(".local")) return rawUrl;
  at.hostname = h;
  return at.href;
}
