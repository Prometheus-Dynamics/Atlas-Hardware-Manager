// A board's diagnostics capture as the core says it on `diagnostics:<board>` (src-tauri/src/diagnostics.rs): what the
// capture button and the outcome block on the board page read.
import { topic } from "../stores/app.svelte";

/** One part's outcome, as the capture's manifest holds it (HeliOS docs/diagnostics.md). */
export type CapturePart = {
  name: string;
  ok: boolean;
  seconds?: number;
  bytes?: number;
  truncated?: boolean;
  error?: string;
  note?: string;
};

export type CaptureSaid = {
  phase:
    | "capturing"
    | "fetching"
    | "checking"
    | "choosing"
    | "saved"
    | "not-saved"
    | "refused"
    | "failed";
  got?: number;
  size?: number;
  parts?: CapturePart[] | null;
  files?: number;
  path?: string;
  error?: string;
};

/** The phases while a capture runs. */
export const RUNNING = ["capturing", "fetching", "checking", "choosing"];

export function captureSaid(boardId: string): CaptureSaid | undefined {
  return topic<CaptureSaid>(`diagnostics:${boardId}`) ?? undefined;
}

/** A part's outcome in one word: kept, timed out (its limit ran out) or failed. */
export function partState(part: CapturePart): "ok" | "timed-out" | "failed" {
  if (part.ok) return "ok";
  return /did not answer within|timed out|within \d+ ?m?s/i.test(
    part.error ?? "",
  )
    ? "timed-out"
    : "failed";
}
