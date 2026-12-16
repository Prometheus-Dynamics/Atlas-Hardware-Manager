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

  /** The result to place the robot from, of those that `place` it: the same camera's for as long as it places it and
   *  is kept (until it is too old, `drop`), so cameras that differ by a little do not move the robot back and forth.
   *  Another camera's newer result does not take over: results come in bursts on a loaded board or PC, and a lead
   *  half a second behind (CI 2026-12-11) moved the robot to the other camera's place and back. Null when none does. */
  lead(place: (value: T) => boolean): T | null {
    const placing = [...this.#kept].filter(([, kept]) => place(kept.value));
    const chosen = placing.find(([key]) => key === this.#lead) ?? placing[0] ?? null;
    this.#lead = chosen?.[0] ?? null;
    return chosen?.[1].value ?? null;
  }

  /** Every camera's, `first` before the others. */
  all(first: T | null = null): T[] {
    const values = [...this.#kept.values()].map((kept) => kept.value);
    return first === null ? values : [first, ...values.filter((value) => value !== first)];
  }
}

export type StreamMetrics = {
  /** True camera capture rate reported by the board (`camera_fps`), never conflated with pipeline rate. */
  cameraFps: number | null;
  /** Pipeline processing rate (`pipeline_fps` or active run `rate_hz`). */
  pipelineFps: number | null;
  /** Real end-to-end or pipeline latency in milliseconds (`latency_ms`). */
  latencyMs: number | null;
  /** Monotonic/capture timestamp in nanoseconds for frame-exact overlay synchronization. */
  timestampNs: number | null;
  captureNs: number | null;
  /** Actionable depth status/error message from `depth_status` / `depth.status` / `depth.error`. */
  depthStatus: string | null;
  depthError: string | null;
  /** Live SLAM mapping telemetry from `map` payload so Live Output is never blank while mapping runs. */
  slam: {
    state: string | null;
    trackedFeatures: number;
    keyframes: number;
    mapPoints: number;
    tags: number;
  } | null;
};

function finitePositive(v: unknown): number | null {
  return typeof v === "number" && Number.isFinite(v) && v > 0 ? v : null;
}

function nonEmptyStr(v: unknown): string | null {
  return typeof v === "string" && v.trim().length > 0 ? v.trim() : null;
}

/** Extracts honest separate Camera FPS, Pipeline FPS, real latency, timestamps, depth status, and SLAM stats. */
export function extractStreamMetrics(sample: Record<string, unknown>, activePipelineName?: string): StreamMetrics {
  const runs = Array.isArray(sample.runs) ? (sample.runs as Record<string, unknown>[]) : [];
  const matchedRun = activePipelineName
    ? runs.find((r) => r?.graph === activePipelineName || r?.name === activePipelineName)
    : runs[0];
  const cameraFps =
    finitePositive(sample.camera_fps) ??
    finitePositive(matchedRun?.camera_fps) ??
    null;
  const pipelineFps =
    finitePositive(sample.pipeline_fps) ??
    finitePositive(matchedRun?.rate_hz) ??
    finitePositive(sample.rate_hz) ??
    null;
  const latencyMs =
    finitePositive(sample.latency_ms) ??
    finitePositive(matchedRun?.latency_ms) ??
    null;
  const timestampNs = finitePositive(sample.timestamp_ns);
  const captureNs = finitePositive(sample.capture_ns);

  const depthObj = sample.depth && typeof sample.depth === "object" ? (sample.depth as Record<string, unknown>) : null;
  const depthStatus = nonEmptyStr(sample.depth_status) ?? nonEmptyStr(depthObj?.status) ?? null;
  const depthError = nonEmptyStr(sample.depth_error) ?? nonEmptyStr(depthObj?.error) ?? null;

  const mapObj = sample.map && typeof sample.map === "object" ? (sample.map as Record<string, unknown>) : null;
  let slam: StreamMetrics["slam"] = null;
  if (mapObj) {
    const tracked2d = Array.isArray(mapObj.tracked_2d)
      ? mapObj.tracked_2d.length
      : Array.isArray(mapObj.features)
        ? mapObj.features.length
        : typeof mapObj.feature_count === "number"
          ? mapObj.feature_count
          : 0;
    const keyframes = Array.isArray(mapObj.keyframes)
      ? mapObj.keyframes.length
      : typeof mapObj.keyframe_count === "number"
        ? mapObj.keyframe_count
        : 0;
    const mapPoints = Array.isArray(mapObj.points)
      ? mapObj.points.length
      : typeof mapObj.point_count === "number"
        ? mapObj.point_count
        : 0;
    const tags = Array.isArray(mapObj.tags)
      ? mapObj.tags.length
      : Array.isArray(sample.detections)
        ? sample.detections.length
        : 0;
    slam = {
      state: nonEmptyStr(mapObj.state),
      trackedFeatures: tracked2d,
      keyframes,
      mapPoints,
      tags,
    };
  }
  return { cameraFps, pipelineFps, latencyMs, timestampNs, captureNs, depthStatus, depthError, slam };
}
