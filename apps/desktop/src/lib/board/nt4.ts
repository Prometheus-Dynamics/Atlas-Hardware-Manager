// Shared client types & helpers for live Orion NetworkTables 4 (NT4) and board hostname RPCs.
// Matches both Atlas Desktop (`board.rs`) and on-board `helios-api` (:5800) schemas identically.
import { call } from "../api/client";

export type Nt4Config = {
  server: string | null;
  listen: string | null;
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
  hostname: string;
  default_hostname: string;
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

export async function getBoardNt4(id: string): Promise<Nt4Config> {
  return call<Nt4Config>("board.nt4.get", { id });
}

export async function setBoardNt4(
  id: string,
  patch: {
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

export async function setBoardHostname(id: string, name: string | null): Promise<HostnameInfo> {
  return call<HostnameInfo>("board.hostname.set", { id, name });
}
