// Shared client types & helpers for live Orion NetworkTables 4 (NT4) and board hostname RPCs.
// Matches both Atlas Desktop (`board.rs`) and on-board `helios-api` (:5800) schemas identically.
import { call } from "../api/client";

export type Nt4Config = {
  mode?: string;
  server: string | null;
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

export function teamToServer(team: number): string {
  const t = Math.max(1, Math.min(25599, Math.round(team)));
  return `10.${Math.floor(t / 100)}.${t % 100}.2`;
}

export function parseTeamFromServer(server: string | null | undefined): number | null {
  if (!server) return null;
  const m = /^10\.(\d{1,3})\.(\d{1,3})\.2(?::\d+)?$/.exec(server.trim());
  if (!m) return null;
  const hi = Number(m[1]);
  const lo = Number(m[2]);
  if (!Number.isFinite(hi) || !Number.isFinite(lo) || lo >= 100) return null;
  const team = hi * 100 + lo;
  return team > 0 && team <= 25599 ? team : null;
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

/** What the NT4 form sends, or the hint that keeps it from being sent. The form shows the board's live values
 *  (Apply waits for them), so every field goes. Off sends `off` with the rest and no server; client mode sends its
 *  server. A hint only saves a round trip the board would refuse, and keeps a node reached by Orion directly (which
 *  takes the whole configuration, an empty server being off) from being switched off by an empty field. */
export function nt4Patch(form: Nt4Form): { patch: Nt4Patch } | { hint: string } {
  const rest = {
    name: form.name.trim(),
    period_ms: Number(form.periodMs) || 0,
    publish: splitRules(form.publishText),
    accept: splitRules(form.acceptText),
  };
  if (form.off) return { patch: { off: true, ...rest } };
  const server = form.server.trim();
  if (server) return { patch: { server, ...rest } };
  if (form.team !== null && !(form.team >= 1 && form.team <= 25599)) {
    return { hint: `team ${form.team} is not a team number (1 to 25599)` };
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
