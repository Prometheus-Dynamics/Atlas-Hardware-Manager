// Shared client types & helpers for live Orion NetworkTables 4 (NT4) and board hostname RPCs.
// Matches both Atlas Desktop (`board.rs`) and on-board `helios-api` (:5800) schemas identically.
import { call } from "../api/client";

export type Nt4Config = {
  mode?: string;
  server: string | null;
  /** The socket peer, when reported. May change without changing the selector. */
  connected_server?: string | null;
  listen?: string | null;
  name: string;
  period_ms: number;
  max_payload: number;
  publish: string[];
  accept: string[];
  connected: boolean;
  status: string;
  supported: boolean;
};

export type HostnameInfo = {
  /** Null when the board does not say. */
  hostname: string | null;
  default_hostname: string | null;
  said?: string;
  supported: boolean;
};

/** Only team selectors request discovery. A conventional team IP is still a literal. */
export function teamToServer(team: number): string {
  return Number.isInteger(team) && team >= 1 && team <= 25599 ? `team/${team}` : "";
}

export function parseTeamFromServer(server: string | null | undefined): number | null {
  const match = /^team\/(\d+)(?::\d+)?$/.exec(server?.trim() ?? "");
  const team = Number(match?.[1]);
  return teamToServer(team) ? team : null;
}

export function nt4Peer(cfg: Nt4Config | null): string | null {
  if (!cfg?.connected || (cfg.mode && cfg.mode !== "client")) return null;
  if (cfg.connected_server !== undefined) return cfg.connected_server || null;
  // Older boards can identify a peer only for a configured literal socket address.
  const server = cfg.server ?? "";
  if (!/^(?:\d+\.\d+\.\d+\.\d+|\[[\da-fA-F:]+\]):\d+$/.test(server)) return null;
  return URL.canParse(`http://${server}`) ? server : null;
}

export function splitRules(text: string): string[] {
  return text
    .split(/[,\n]+/)
    .map((s) => s.trim())
    .filter((s) => s.length > 0);
}

export function joinRules(list: string[] | undefined): string {
  return (list ?? []).join(", ");
}

export type Nt4Form = {
  off: boolean;
  server: string;
  team: number | null;
  name: string;
  periodMs: number;
  publishText: string;
  acceptText: string;
};
export type Nt4Patch = Parameters<typeof setBoardNt4>[1];

/** The team field requests discovery. A typed server stays literal, even at a team's usual IP.
 *  Off is explicit so that a blank form cannot silently disable the client. */
export function nt4Patch(form: Nt4Form): { patch: Nt4Patch } | { hint: string } {
  const rest = {
    name: form.name.trim(),
    period_ms: Number(form.periodMs) || 0,
    publish: splitRules(form.publishText),
    accept: splitRules(form.acceptText),
  };
  if (form.off) return { patch: { off: true, ...rest } };
  const server = form.server.trim();
  const team = form.team;
  // Preserve an explicit selector port and any manually entered endpoint verbatim.
  if (server && (team == null || server !== teamToServer(team))) return { patch: { server, ...rest } };
  if (team != null) {
    if (!teamToServer(team)) return { hint: `team ${team} is not a team number (1 to 25599)` };
    return { patch: { team, ...rest } };
  }
  return { hint: "Client mode needs a server or a team number. Choose Off to switch it off." };
}

export async function getBoardNt4(id: string): Promise<Nt4Config> {
  return call<Nt4Config>("board.nt4.get", { id });
}

export async function setBoardNt4(
  id: string,
  patch: {
    off?: boolean;
    server?: string;
    team?: number;
    name?: string;
    period_ms?: number;
    max_payload?: number;
    publish?: string[];
    accept?: string[];
  },
): Promise<Nt4Config> {
  return call<Nt4Config>("board.nt4.set", { id, ...patch });
}

export async function resetBoardNt4(id: string): Promise<Nt4Config> {
  return call<Nt4Config>("board.nt4.reset", { id });
}

export async function getBoardHostname(id: string): Promise<HostnameInfo> {
  return call<HostnameInfo>("board.hostname.get", { id });
}

/** Sets the board's network name; `""` gives it its default back (helios/api/board.toml `board.hostname.set`). */
export async function setBoardHostname(id: string, name: string): Promise<HostnameInfo> {
  return call<HostnameInfo>("board.hostname.set", { id, name });
}
