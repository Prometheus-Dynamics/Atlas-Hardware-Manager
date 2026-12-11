// The points a mapping run follows in its camera's picture (`map.features`: `[[id, x, y], ...]`, pixels of the full
// frame). An id is the same point from one result to the next for as long as it is followed: its places make a short
// trail. A point no longer followed goes at once; nothing is drawn that the board did not send.

export type FeatureTrack = { id: number; x: number; y: number; /** Oldest first, the newest place last. */ trail: [number, number][] };

/** The features of a result, or null when it has none in this shape. */
export function featuresOf(raw: unknown): [number, number, number][] | null {
  if (!Array.isArray(raw)) return null;
  const out: [number, number, number][] = [];
  for (const f of raw) {
    if (!Array.isArray(f) || f.length < 3) continue;
    const [id, x, y] = [Number(f[0]), Number(f[1]), Number(f[2])];
    if (Number.isFinite(id) && Number.isFinite(x) && Number.isFinite(y)) out.push([id, x, y]);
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
