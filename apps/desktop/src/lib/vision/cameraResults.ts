// What each camera of a board found last. A result names one camera (HeliOS `pipeline_detections`: `apriltag_camera`,
// on an older board `camera`), so with a pipeline on each of two cameras every result says nothing of the other one:
// a page that shows the newest result alone blinks between them. Each camera's newest is kept until it is too old.

/** The camera whose tags a result carries; "" when the board names none. `camera` is the run's that made the board
 *  send it, which can be another one's (an AI run's result carries the tags found last). */
export function tagCamera(sample: Record<string, unknown>): string {
  for (const name of [sample.apriltag_camera, sample.camera]) {
    if (typeof name === "string" && name.trim()) return name.trim();
  }
  return "";
}

/** How much older than the newest the result of the camera whose robot position is shown may be: past that, another
 *  camera's is shown. */
const LEAD_MS = 500;

type Kept<T> = { value: T; stampNs: number | null; atMs: number };

/** Each camera's newest result, read as a `T`. */
export class CameraResults<T> {
  #kept = new Map<string, Kept<T>>();
  #lead: string | null = null;

  /** Takes in a result read as `value`. `cameraOf` says which camera a name the board gives is of: two streams of
   *  one camera are one camera. */
  take(sample: Record<string, unknown>, value: T, nowMs: number, cameraOf: (name: string) => string): void {
    // No run finds tags any more: what was found last is over.
    if (sample.apriltag_camera === null) this.#kept.clear();
    const name = tagCamera(sample);
    // Nor is what a camera found that no run reads any more.
    const runs = Array.isArray(sample.runs) ? (sample.runs as { camera?: unknown }[]).map((run) => run?.camera) : [];
    for (const kept of this.#kept.keys()) {
      if (kept === name) continue;
      const same = cameraOf(kept) === cameraOf(name);
      if (same && this.#lead === kept) this.#lead = name;
      if (same || (runs.length > 0 && !runs.includes(kept))) this.#kept.delete(kept);
    }
    const stampNs = typeof sample.timestamp_ns === "number" ? sample.timestamp_ns : null;
    const before = this.#kept.get(name);
    // The same frame's result sent again (with another run's) is no newer.
    const again = before !== undefined && stampNs !== null && before.stampNs === stampNs;
    this.#kept.set(name, { value, stampNs, atMs: again ? before.atMs : nowMs });
  }

  /** Forgets what is older than `maxMs`; true when something was. */
  drop(nowMs: number, maxMs: number): boolean {
    let dropped = false;
    for (const [key, kept] of this.#kept) {
      if (nowMs - kept.atMs > maxMs) dropped = this.#kept.delete(key) || dropped;
    }
    return dropped;
  }

  /** The page stood still for `ms`, so no result could come in: it makes none older. */
  stoodStill(ms: number): void {
    for (const kept of this.#kept.values()) kept.atMs += ms;
  }

  clear(): void {
    this.#kept.clear();
    this.#lead = null;
  }

  get size(): number {
    return this.#kept.size;
  }

  /** The result to place the robot from, of those that `place` it: the same camera's while it does, so cameras that
   *  differ by a little do not move the robot back and forth. Null when none does. */
  lead(place: (value: T) => boolean): T | null {
    const placing = [...this.#kept].filter(([, kept]) => place(kept.value));
    const newest = Math.max(...placing.map(([, kept]) => kept.atMs));
    const live = placing.filter(([, kept]) => newest - kept.atMs <= LEAD_MS);
    const chosen = live.find(([key]) => key === this.#lead) ?? live[0] ?? null;
    this.#lead = chosen?.[0] ?? null;
    return chosen?.[1].value ?? null;
  }

  /** Every camera's, `first` before the others. */
  all(first: T | null = null): T[] {
    const values = [...this.#kept.values()].map((kept) => kept.value);
    return first === null ? values : [first, ...values.filter((value) => value !== first)];
  }
}
