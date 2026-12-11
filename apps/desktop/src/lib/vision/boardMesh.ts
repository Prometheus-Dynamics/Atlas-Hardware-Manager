// The board's mesh, as a mapping run builds it (HeliOS api/board.toml `board.pipeline.mesh`). Each result's `mesh` says how far the
// board's mesh has got (`{epoch, seq, pieces, submaps, bytes}`); what is newer than what is held is asked for with
// `board.pipeline.mesh {since, max_bytes}`, a page at a time. Pieces are kept by (submap, part), a newer one in the
// place of the older; a submap that has fewer parts than before loses its higher ones. Vertices are in their
// submap's frame and are placed with its pose. A new epoch is a new mesh: everything held goes.

export type MeshSummary = { epoch: string; seq: number };

export type MeshPiece = {
  submap: number;
  revision: number;
  part: number;
  parts: number;
  vertices: number[];
  indices: number[];
};

export type MeshSubmap = {
  submap: number;
  revision: number;
  translation: [number, number, number];
  /** [w, x, y, z] */
  quat: [number, number, number, number];
};

const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);

/** A result's `mesh`, or null when it has none (or not in this shape). */
export function meshSummaryOf(raw: unknown): MeshSummary | null {
  if (!raw || typeof raw !== "object") return null;
  const m = raw as Record<string, unknown>;
  const seq = num(m.seq);
  if ((typeof m.epoch !== "string" && typeof m.epoch !== "number") || seq === null) return null;
  return { epoch: String(m.epoch), seq };
}

function pieceOf(raw: unknown): MeshPiece | null {
  if (!raw || typeof raw !== "object") return null;
  const p = raw as Record<string, unknown>;
  const [submap, revision, part, parts] = [num(p.submap), num(p.revision), num(p.part), num(p.parts)];
  if (submap === null || part === null || parts === null || !Array.isArray(p.vertices) || !Array.isArray(p.indices)) {
    return null;
  }
  return { submap, revision: revision ?? 0, part, parts, vertices: p.vertices as number[], indices: p.indices as number[] };
}

function submapOf(raw: unknown): MeshSubmap | null {
  if (!raw || typeof raw !== "object") return null;
  const s = raw as Record<string, unknown>;
  const submap = num(s.submap);
  const t = Array.isArray(s.translation) ? s.translation.map(num) : [];
  const q = Array.isArray(s.quat) ? s.quat.map(num) : [];
  if (submap === null || t.length !== 3 || q.length !== 4 || t.includes(null) || q.includes(null)) return null;
  return {
    submap,
    revision: num(s.revision) ?? 0,
    translation: t as [number, number, number],
    quat: q as [number, number, number, number],
  };
}

export class BoardMesh {
  epoch: string | null = null;
  /** The board's `seq` that every piece held is up to. */
  held = 0;
  /** Pieces the board let go past what it keeps. */
  dropped = 0;
  /** Goes up with every change, so a view knows to draw again. */
  version = 0;
  readonly pieces = new Map<string, MeshPiece>();
  readonly submaps = new Map<number, MeshSubmap>();

  clear(): void {
    this.epoch = null;
    this.held = 0;
    this.dropped = 0;
    this.pieces.clear();
    this.submaps.clear();
    this.version++;
  }

  /** Where to ask from for what `summary` says is newer, or null when nothing is. */
  wants(summary: MeshSummary): number | null {
    if (summary.epoch !== this.epoch) return 0;
    return summary.seq > this.held ? this.held : null;
  }

  /**
   * One page of `board.pipeline.mesh`, asked `since`: "more" (ask again from `next`), "done", or "again" (it is of a
   * new epoch and was not asked from the start: everything held went, ask from 0).
   */
  take(raw: unknown, since: number): "more" | "done" | "again" {
    if (!raw || typeof raw !== "object") return "done";
    const page = raw as Record<string, unknown>;
    if (typeof page.epoch !== "string" && typeof page.epoch !== "number") return "done";
    const epoch = String(page.epoch);
    if (epoch !== this.epoch) {
      this.clear();
      this.epoch = epoch;
      if (since !== 0) return "again";
    }
    for (const s of Array.isArray(page.submaps) ? page.submaps : []) {
      const sub = submapOf(s);
      if (sub) this.submaps.set(sub.submap, sub);
    }
    for (const p of Array.isArray(page.pieces) ? page.pieces : []) {
      const piece = pieceOf(p);
      if (!piece) continue;
      this.pieces.set(`${piece.submap}:${piece.part}`, piece);
      // A submap now in fewer parts loses the ones past them.
      for (const [key, held] of this.pieces) {
        if (held.submap === piece.submap && held.part >= piece.parts) this.pieces.delete(key);
      }
    }
    const next = num(page.next);
    if (next !== null && next > this.held) this.held = next;
    this.dropped = num(page.dropped) ?? this.dropped;
    this.version++;
    return page.more === true ? "more" : "done";
  }

  /** Every piece placed by its submap's pose, in the map's frame; a piece whose submap has no pose yet is left out. */
  merged(): { vertices: number[]; indices: number[] } {
    const vertices: number[] = [];
    const indices: number[] = [];
    const keys = [...this.pieces.keys()].sort((a, b) => {
      const [sa, pa] = a.split(":").map(Number) as [number, number];
      const [sb, pb] = b.split(":").map(Number) as [number, number];
      return sa - sb || pa - pb;
    });
    for (const key of keys) {
      const piece = this.pieces.get(key)!;
      const pose = this.submaps.get(piece.submap);
      if (!pose) continue;
      const [w, qx, qy, qz] = pose.quat;
      const n = Math.hypot(w, qx, qy, qz) || 1;
      const [a, b, c, d] = [w / n, qx / n, qy / n, qz / n];
      // Rotation matrix of the unit quaternion.
      const m = [
        1 - 2 * (c * c + d * d), 2 * (b * c - a * d), 2 * (b * d + a * c),
        2 * (b * c + a * d), 1 - 2 * (b * b + d * d), 2 * (c * d - a * b),
        2 * (b * d - a * c), 2 * (c * d + a * b), 1 - 2 * (b * b + c * c),
      ];
      const [tx, ty, tz] = pose.translation;
      const base = vertices.length / 3;
      const count = Math.floor(piece.vertices.length / 3);
      for (let i = 0; i < count; i++) {
        const x = piece.vertices[i * 3]!;
        const y = piece.vertices[i * 3 + 1]!;
        const z = piece.vertices[i * 3 + 2]!;
        vertices.push(
          m[0]! * x + m[1]! * y + m[2]! * z + tx,
          m[3]! * x + m[4]! * y + m[5]! * z + ty,
          m[6]! * x + m[7]! * y + m[8]! * z + tz,
        );
      }
      for (const i of piece.indices) if (i < count) indices.push(base + i);
      // A triangle cut by a bad index would shift every one after it: keep whole triangles only.
      indices.length -= indices.length % 3;
    }
    return { vertices, indices };
  }
}
