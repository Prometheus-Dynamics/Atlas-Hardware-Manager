// A board's live result topics, each sample as the board makes it (HeliOS `detections:*`, `calibration:*`): the core
// follows the board's topic while a page asks (`board.live.watch`, asked again every few seconds) and hands each
// sample to the page outside Svelte's reactivity.
import { untrack } from "svelte";
import { subscribeLive } from "../stores/app.svelte";
import { call } from "./client";

/** How often a page says it still reads a board or follows a topic (the core stops what nobody asked for in 12 s). */
const ASK_EVERY_MS = 4000;

/** Keeps board `id` open, its readings coming, until the returned function is called. */
export function keepBoardOpen(id: string): () => void {
  const ask = () => void call("board.open", { id }).catch(() => {});
  ask();
  const timer = window.setInterval(ask, ASK_EVERY_MS);
  return () => {
    window.clearInterval(timer);
    void call("board.close", { id }).catch(() => {});
  };
}

/** Each sample of board `boardId`'s live topic `name` as it comes, until the returned function is called. */
export function followBoardTopic<T>(
  boardId: string,
  name: "detections" | "calibration" | "map" | "depth",
  fn: (sample: T) => void,
): () => void {
  const ask = () => call("board.live.watch", { id: boardId, topic: name }).catch(() => {});
  void ask();
  const timer = window.setInterval(ask, ASK_EVERY_MS);
  // Untracked: the newest sample is handed over at once, and what `fn` reads then is no dependency of the effect
  // that follows the topic (it writes what it reads, so the effect would run again on every sample).
  const off = untrack(() => subscribeLive<T>(`${name}:${boardId}`, fn));
  return () => {
    window.clearInterval(timer);
    off();
  };
}
