/**
 * Per-board TTL + in-flight deduplication + mutation-invalidated RPC metadata cache.
 *
 * Eliminates redundant Orion round-trips when switching tabs (`styx.list`, `styx.modes`,
 * `styx.controls`, `board.pipeline.catalog`, `board.led.animations`, `board.led.states`,
 * `board.calibration.get`, `board.helios.offers`) while immediately invalidating matching
 * buckets whenever a mutation runs (`styx.set_*`, `calibration.save/put`, `led.animation.*`,
 * `board.pipeline.deploy/patch/activate`, reboot/restart).
 */

export type CacheBucket = "styx" | "pipeline" | "led" | "calibration" | "offers";

type CacheRule = {
  bucket: CacheBucket;
  ttlMs: number;
  boardId: string;
  key: string;
};

type CacheEntry = {
  value: unknown;
  expiresAt: number;
  boardId: string;
  bucket: CacheBucket;
};

const entries = new Map<string, CacheEntry>();
const inflight = new Map<string, Promise<unknown>>();
const MAX_ENTRIES = 256;

function cloneValue<T>(v: T): T {
  if (v === null || v === undefined || typeof v !== "object") return v;
  try {
    return structuredClone(v);
  } catch {
    return JSON.parse(JSON.stringify(v)) as T;
  }
}

function stableKey(args: unknown): string {
  if (!args || typeof args !== "object") return "";
  const rec = args as Record<string, unknown>;
  const keys = Object.keys(rec).sort();
  return JSON.stringify(keys.map((k) => [k, rec[k]]));
}

function boardIdOf(args: unknown): string {
  if (!args || typeof args !== "object") return "";
  const id = (args as Record<string, unknown>).id;
  return typeof id === "string" ? id : "";
}

function matchCacheRule(name: string, args: unknown): CacheRule | null {
  const boardId = boardIdOf(args);
  if (!boardId) return null;

  if (name === "board.action" && args && typeof args === "object") {
    const action = String((args as Record<string, unknown>).action ?? "");
    if (action === "styx.list") {
      return { bucket: "styx", ttlMs: 15_000, boardId, key: `styx.list|${boardId}` };
    }
    if (action === "styx.modes") {
      return { bucket: "styx", ttlMs: 15_000, boardId, key: `styx.modes|${boardId}|${stableKey(args)}` };
    }
    if (action === "styx.controls") {
      return { bucket: "styx", ttlMs: 10_000, boardId, key: `styx.controls|${boardId}|${stableKey(args)}` };
    }
    return null;
  }

  if (name === "board.pipeline.catalog") {
    return { bucket: "pipeline", ttlMs: 60_000, boardId, key: `pipeline.catalog|${boardId}|${stableKey(args)}` };
  }
  if (name === "board.led.animations") {
    return { bucket: "led", ttlMs: 20_000, boardId, key: `led.animations|${boardId}` };
  }
  if (name === "board.led.states") {
    return { bucket: "led", ttlMs: 20_000, boardId, key: `led.states|${boardId}` };
  }
  if (name === "board.calibration.get") {
    return { bucket: "calibration", ttlMs: 20_000, boardId, key: `calibration.get|${boardId}|${stableKey(args)}` };
  }
  if (name === "board.helios.offers") {
    return { bucket: "offers", ttlMs: 30_000, boardId, key: `helios.offers|${boardId}` };
  }
  return null;
}

/** Invalidate cached entries for a board (optionally restricted to one bucket). */
export function invalidateBoardCache(boardId?: string, bucket?: CacheBucket): void {
  for (const [k, entry] of entries) {
    if (boardId && entry.boardId !== boardId) continue;
    if (bucket && entry.bucket !== bucket) continue;
    entries.delete(k);
  }
  for (const k of inflight.keys()) {
    if (boardId && !k.includes(`|${boardId}`)) continue;
    if (bucket) {
      if (bucket === "styx" && !k.startsWith("styx.")) continue;
      if (bucket === "pipeline" && !k.startsWith("pipeline.")) continue;
      if (bucket === "led" && !k.startsWith("led.")) continue;
      if (bucket === "calibration" && !k.startsWith("calibration.")) continue;
      if (bucket === "offers" && !k.startsWith("helios.")) continue;
    }
    inflight.delete(k);
  }
}

function invalidateForMutation(name: string, args: unknown): void {
  const boardId = boardIdOf(args);
  if (!boardId) return;

  if (name === "board.action" && args && typeof args === "object") {
    const action = String((args as Record<string, unknown>).action ?? "");
    if (
      action === "styx.set_control" ||
      action === "styx.switch_mode" ||
      action === "styx.set_preview" ||
      action.startsWith("styx.set_")
    ) {
      invalidateBoardCache(boardId, "styx");
      if (action === "styx.switch_mode") {
        invalidateBoardCache(boardId, "calibration");
      }
    }
    return;
  }

  if (
    name === "board.calibration.save" ||
    name === "board.calibration.put" ||
    name === "board.calibration.reset" ||
    name === "board.calibration.solve"
  ) {
    invalidateBoardCache(boardId, "calibration");
    return;
  }

  if (
    name === "board.led.animation.save" ||
    name === "board.led.animation.delete" ||
    name === "board.led.state.set" ||
    name === "board.led.state.restore" ||
    name === "board.led.brightness.set"
  ) {
    invalidateBoardCache(boardId, "led");
    return;
  }

  if (
    name === "board.pipeline.deploy" ||
    name === "board.pipeline.patch" ||
    name === "board.pipeline.activate" ||
    name === "board.pipeline.stop" ||
    name === "board.pipeline.delete" ||
    name === "board.pipeline.rename"
  ) {
    invalidateBoardCache(boardId, "pipeline");
    return;
  }

  if (name === "board.reboot" || name === "board.software.restart" || name === "board.close") {
    invalidateBoardCache(boardId);
  }
}

/**
 * Wraps a raw RPC invocation with TTL caching, in-flight deduplication, and automatic
 * mutation invalidation.
 */
export async function cachedRpc<T>(
  name: string,
  args: unknown,
  fetcher: () => Promise<T>,
): Promise<T> {
  const rule = matchCacheRule(name, args);
  if (!rule) {
    try {
      const res = await fetcher();
      invalidateForMutation(name, args);
      return res;
    } catch (err) {
      // Even a partial/failed mutation may have changed board state; invalidate conservatively.
      invalidateForMutation(name, args);
      throw err;
    }
  }

  const now = Date.now();
  const hit = entries.get(rule.key);
  if (hit && hit.expiresAt > now) {
    return cloneValue(hit.value as T);
  }

  const pending = inflight.get(rule.key);
  if (pending) {
    return cloneValue((await pending) as T);
  }

  const promise = fetcher()
    .then((val) => {
      if (entries.size >= MAX_ENTRIES) {
        const oldestKey = entries.keys().next().value;
        if (oldestKey !== undefined) entries.delete(oldestKey);
      }
      entries.set(rule.key, {
        value: cloneValue(val),
        expiresAt: Date.now() + rule.ttlMs,
        boardId: rule.boardId,
        bucket: rule.bucket,
      });
      return val;
    })
    .finally(() => {
      inflight.delete(rule.key);
    });

  inflight.set(rule.key, promise);
  return cloneValue((await promise) as T);
}
