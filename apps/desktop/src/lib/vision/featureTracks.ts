// The points a mapping run follows in its camera's picture (`map.features`: `[[id, x, y], ...]`, pixels of the full
// frame). An id is the same point from one result to the next for as long as it is followed: its places make a short
// trail. A point no longer followed goes at once; nothing is drawn that the board did not send.

export type FeatureTrack = { id: number; x: number; y: number; /** Oldest first, the newest place last. */ trail: [number, number][] };

/** The features of a result, or null when it has none in this shape.
 *  Accepts `[id, x, y]` tuples, `[x, y]` pairs, `{ id?, track_id?, x, y }` / `{ pt: [x, y] }` / `{ position: [x, y] }`
 *  objects, and wrapped `{ features | tracks | keypoints: [...] }` envelopes from `features-live` / `mapping-3d-live`. */
export function featuresOf(raw: unknown): [number, number, number][] | null {
  let list: unknown[] | null = null;
  if (Array.isArray(raw)) {
    list = raw;
  } else if (raw && typeof raw === "object") {
    const obj = raw as Record<string, unknown>;
    const inner = obj.tracks ?? obj.features ?? obj.keypoints ?? obj.tracked_2d ?? obj.points;
    if (Array.isArray(inner)) list = inner;
  }
  if (!list) return null;
  const out: [number, number, number][] = [];
  for (let i = 0; i < list.length; i++) {
    const f = list[i];
    if (Array.isArray(f)) {
      if (f.length >= 3) {
        const [id, x, y] = [Number(f[0]), Number(f[1]), Number(f[2])];
        if (Number.isFinite(id) && Number.isFinite(x) && Number.isFinite(y)) out.push([id, x, y]);
      } else if (f.length === 2) {
        const [x, y] = [Number(f[0]), Number(f[1])];
        if (Number.isFinite(x) && Number.isFinite(y)) out.push([i, x, y]);
      }
    } else if (f && typeof f === "object") {
      const o = f as Record<string, unknown>;
      const id = Number(o.id ?? o.track_id ?? o.trackId ?? i);
      const pt = Array.isArray(o.pt)
        ? o.pt
        : Array.isArray(o.position)
          ? o.position
          : Array.isArray(o.xy)
            ? o.xy
            : null;
      const x = pt ? Number(pt[0]) : Number(o.x ?? o.u);
      const y = pt ? Number(pt[1]) : Number(o.y ?? o.v);
      if (Number.isFinite(id) && Number.isFinite(x) && Number.isFinite(y)) out.push([id, x, y]);
    }
  }
  return out;
}

export class FeatureTracks {
  private byId = new Map<number, FeatureTrack>();

  constructor(readonly trailLength = 8) {}

  /** One result's features; the tracks as they now stand. */
  take(features: [number, number, number][]): FeatureTrack[] {
    const next = new Map<number, FeatureTrack>();
    for (const [id, x, y] of features) {
      const before = this.byId.get(id);
      const trail: [number, number][] = before ? [...before.trail, [x, y]] : [[x, y]];
      if (trail.length > this.trailLength) trail.splice(0, trail.length - this.trailLength);
      next.set(id, { id, x, y, trail });
    }
    this.byId = next;
    return [...next.values()];
  }

  clear(): void {
    this.byId.clear();
  }
}
