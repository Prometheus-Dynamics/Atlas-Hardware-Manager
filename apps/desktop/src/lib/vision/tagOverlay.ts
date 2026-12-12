// The AprilTag boxes on a camera's picture. `parseDetectionsResponse` reads a board's `detections` sample as the tags
// it carries (corners or a box, pose, family); `TagOverlay.svelte` draws them. The Pipelines preview and the Telemetry
// Grid's camera tiles both use these, so a tag is boxed the same wherever a camera is shown.

/** Null where the board reported nothing; a detection keeps its id and place even then. */
export type LiveDetection = {
  id: number;
  label: string;
  family: string | null;
  poseX: number | null;
  poseY: number | null;
  poseZ: number | null;
  distM: number | null;
  yawDeg: number | null;
  pitchDeg: number | null;
  hamming?: number;
  margin: number | null;
  /** Null when the board gave neither corners nor a box: nothing is drawn. */
  box: { x: number; y: number; w: number; h: number } | null;
  corners?: [number, number][];
};

export function tryParseJson(raw: unknown): any {
  if (typeof raw === "string") {
    try {
      return JSON.parse(raw);
    } catch {
      return null;
    }
  }
  return raw;
}

export function parseDetectionsResponse(raw: unknown): { items: LiveDetection[]; fw?: number; fh?: number } | null {
  // A `pipeline_detections` sample of the detections topic (helios/api/board.toml): `detections` and `poses` (each an
  // AprilTag item as Eidos gives it), its `family` and the frame size.
  const parsed = tryParseJson(raw);
  if (!parsed || typeof parsed !== "object" || !Array.isArray(parsed.detections)) return null;
  const arr: any[] = parsed.detections;
  const fw = Number(parsed.frame_width ?? 0);
  const fh = Number(parsed.frame_height ?? 0);
  const defaultFamily = typeof parsed.family === "string" && parsed.family ? parsed.family : null;
  const poseItems: any[] = Array.isArray(parsed.poses) ? parsed.poses : [];
  const poseById = new Map<number, any>();
  for (const p of poseItems) {
    const pid = Number(p?.id ?? p?.tag_id ?? NaN);
    if (Number.isFinite(pid)) poseById.set(pid, p);
  }
  const num = (v: unknown): number | null => {
    if (v === null || v === undefined || v === "") return null;
    const n = Number(v);
    return Number.isFinite(n) ? n : null;
  };

  const items: LiveDetection[] = arr.map((d, idx) => {
    const idNum = Number(d.id ?? d.tag_id ?? d.fiducial_id ?? idx);
    const id = Number.isFinite(idNum) ? idNum : idx;
    // The sample's family is its tags'; a result with a class of its own is no tag.
    const classed = d.label != null || d.class_id != null || d.class_name != null;
    const family = String(d.family ?? d.tag_family ?? (classed ? null : defaultFamily) ?? "") || null;

    // A pose is matched by tag id only; a list position is another tag's pose.
    const matchedPoseItem = poseById.get(id) ?? null;
    const poseObj = matchedPoseItem?.pose ?? d.pose ?? d.camera_to_target ?? {};
    const trans = poseObj?.translation ?? d.translation;

    let px: number | null = null;
    let py: number | null = null;
    let pz: number | null = null;
    if (Array.isArray(trans) && trans.length >= 3) {
      px = num(trans[0]);
      py = num(trans[1]);
      pz = num(trans[2]);
    } else if (trans && typeof trans === "object") {
      px = num(trans.x);
      py = num(trans.y);
      pz = num(trans.z);
    } else {
      px = num(poseObj?.x ?? d.x_m ?? d.tx);
      py = num(poseObj?.y ?? d.y_m ?? d.ty);
      pz = num(poseObj?.z ?? d.z_m ?? d.tz);
    }
    const pose = px !== null && py !== null && pz !== null ? { x: px, y: py, z: pz } : null;

    const rawDist = num(d.distance_m ?? d.dist_m ?? d.distance);
    const distM = rawDist !== null && rawDist > 0 ? rawDist : pose ? Math.hypot(pose.x, pose.y, pose.z) : null;

    const explicitYaw = num(d.yaw_deg ?? poseObj?.yaw_deg ?? poseObj?.yaw ?? d.yaw);
    const explicitPitch = num(d.pitch_deg ?? poseObj?.pitch_deg ?? poseObj?.pitch ?? d.pitch);
    const yawDeg =
      explicitYaw ??
      (pose ? (Math.abs(pose.z) > 1e-4 ? (Math.atan2(pose.x, pose.z) * 180) / Math.PI : 0) : null);
    const pitchDeg =
      explicitPitch ??
      (pose
        ? Math.hypot(pose.x, pose.z) > 1e-4
          ? (Math.atan2(-pose.y, Math.hypot(pose.x, pose.z)) * 180) / Math.PI
          : 0
        : null);

    const hamming = typeof d.hamming === "number" && Number.isFinite(d.hamming) ? d.hamming : undefined;
    const margin = num(d.decision_margin ?? d.margin ?? d.confidence ?? d.score);

    let corners: [number, number][] | undefined;
    let box: { x: number; y: number; w: number; h: number } | null = null;

    if (Array.isArray(d.corners) && d.corners.length >= 4) {
      const pts: [number, number][] = d.corners
        .map((pt: any): [number, number] | null => {
          if (Array.isArray(pt) && pt.length >= 2) {
            const cx = Number(pt[0]);
            const cy = Number(pt[1]);
            return Number.isFinite(cx) && Number.isFinite(cy) ? [cx, cy] : null;
          }
          if (pt && typeof pt === "object") {
            const cx = Number(pt.x);
            const cy = Number(pt.y);
            return Number.isFinite(cx) && Number.isFinite(cy) ? [cx, cy] : null;
          }
          return null;
        })
        .filter((p: [number, number] | null): p is [number, number] => p !== null);
      if (pts.length >= 4) {
        corners = pts;
        const xs = pts.map((p) => p[0]);
        const ys = pts.map((p) => p[1]);
        const bx = Math.min(...xs);
        const by = Math.min(...ys);
        box = { x: bx, y: by, w: Math.max(24, Math.max(...xs) - bx), h: Math.max(24, Math.max(...ys) - by) };
      }
    } else if (d.bbox && typeof d.bbox === "object") {
      // A list is two corners, x1 y1 x2 y2 (HeliOS `ml`).
      const [x1, y1, x2, y2] = Array.isArray(d.bbox) ? d.bbox.map(num) : [];
      const bb = Array.isArray(d.bbox)
        ? { x: x1, y: y1, w: x2 === null || x1 === null ? null : x2 - x1, h: y2 === null || y1 === null ? null : y2 - y1 }
        : { x: num(d.bbox.x), y: num(d.bbox.y), w: num(d.bbox.w ?? d.bbox.width), h: num(d.bbox.h ?? d.bbox.height) };
      if (bb.x !== null && bb.y !== null && bb.w !== null && bb.h !== null) {
        box = { x: bb.x, y: bb.y, w: Math.max(24, bb.w), h: Math.max(24, bb.h) };
      }
    }

    return {
      id,
      label: d.label ? String(d.label) : `#${id}`,
      family,
      poseX: pose?.x ?? null,
      poseY: pose?.y ?? null,
      poseZ: pose?.z ?? null,
      distM,
      yawDeg,
      pitchDeg,
      hamming,
      margin,
      box,
      corners,
    };
  });

  return {
    items,
    fw: Number.isFinite(fw) && fw > 0 ? fw : undefined,
    fh: Number.isFinite(fh) && fh > 0 ? fh : undefined,
  };
}

/** A tag label pill on the picture; `dy` is how far it stands from its own spot above its tag (0, or a row up or down
 *  where it gave way to another label); `held` is how many frames its row has been kept since the labels were last laid
 *  out afresh. */
export type LabelSpot = { x: number; y: number; w: number; h: number; dy: number; held: number };

/** At most this many frames go by between fresh layouts while the kept rows hold, to catch a better one. */
const RELAYOUT_EVERY = 30;

/** Where each tag's label pill stands on the picture, by tag id: above its box, clamped into the picture, and moved
 *  clear of the pills placed before it (left to right) so that no label hides another. A pill that meets one is
 *  stacked above it, or below it where the top of the picture leaves no room. `k` is the overlay's scale.
 *
 *  `previous` is what this gave for the frame before. Each label keeps the row it had there while the kept rows still
 *  clear each other: a live camera's corners move by fractions of a pixel every frame, and two tags side by side would
 *  otherwise trade rows each time their order flips. The labels are laid out afresh on a new tag, a new scale, a clash,
 *  a label whose own spot has come free, or every RELAYOUT_EVERY frames; the fresh layout replaces the kept rows only
 *  when it is better by half a row. */
export function placeTagLabels(
  tags: readonly { id: number; box: { x: number; y: number; w: number; h: number }; text: string }[],
  vw: number,
  vh: number,
  k: number,
  previous?: ReadonlyMap<number, LabelSpot>,
): Map<number, LabelSpot> {
  const gap = 2 * k;
  const edge = 4 * k;
  const h = 22 * k;
  const n = tags.length;
  const meets = (ax: number, ay: number, aw: number, b: LabelSpot, room: number) =>
    ax < b.x + b.w + room && b.x < ax + aw + room && ay < b.y + b.h + room && b.y < ay + h + room;
  const width = (text: string) => Math.max(66, text.length * 9.2 + 16) * k;
  const homeX = (x: number, w: number) => Math.max(edge, Math.min(vw - w - edge, x));
  const homeY = (y: number) => Math.max(edge, y - 26 * k);

  const fresh = (): LabelSpot[] => {
    const order = tags.map((_, i) => i).sort((a, b) => tags[a]!.box.x - tags[b]!.box.x || tags[a]!.box.y - tags[b]!.box.y);
    const out = new Array<LabelSpot>(n);
    const placed: LabelSpot[] = [];
    for (const i of order) {
      const tag = tags[i]!;
      const w = width(tag.text);
      const home = homeY(tag.box.y);
      const pill: LabelSpot = { x: homeX(tag.box.x, w), y: home, w, h, dy: 0, held: 0 };
      let down = false;
      for (let tries = 0; tries <= placed.length * 2; tries += 1) {
        const hit = placed.find((other) => meets(pill.x, pill.y, w, other, gap));
        if (!hit) break;
        if (!down && hit.y - h - gap >= edge) {
          pill.y = hit.y - h - gap;
        } else {
          down = true;
          pill.y = Math.min(vh - h - edge, hit.y + hit.h + gap);
        }
      }
      pill.dy = pill.y - home;
      placed.push(pill);
      out[i] = pill;
    }
    return out;
  };
  const answer = (pills: LabelSpot[]) => {
    const map = new Map<number, LabelSpot>();
    for (let i = 0; i < n; i += 1) map.set(tags[i]!.id, pills[i]!);
    return map;
  };

  // A new tag, or a picture drawn at another scale: nothing to keep.
  if (!previous) return answer(fresh());
  const kept = new Array<LabelSpot>(n);
  let held = 0;
  for (let i = 0; i < n; i += 1) {
    const tag = tags[i]!;
    const before = previous.get(tag.id);
    if (!before || before.h !== h) return answer(fresh());
    const w = width(tag.text);
    const home = homeY(tag.box.y);
    const y = Math.max(edge, Math.min(vh - h - edge, home + before.dy));
    kept[i] = { x: homeX(tag.box.x, w), y, w, h, dy: y - home, held: before.held + 1 };
    held = Math.max(held, before.held + 1);
  }
  // Kept rows may come a pixel or two closer than a fresh layout would set them, never onto each other.
  for (let i = 0; i < n; i += 1) {
    const a = kept[i]!;
    for (let j = i + 1; j < n; j += 1) if (meets(a.x, a.y, a.w, kept[j]!, 0)) return answer(fresh());
  }
  // A fresh layout can be better only where a label stands off its own spot, and at once only where that spot has come
  // free (its tag moved away); else every RELAYOUT_EVERY frames.
  let free = held >= RELAYOUT_EVERY;
  for (let i = 0; i < n && !free; i += 1) {
    const a = kept[i]!;
    if (a.dy === 0) continue;
    const y = a.y - a.dy;
    free = kept.every((b, j) => j === i || !meets(a.x, y, a.w, b, gap));
  }
  if (!free) return answer(kept);
  const placed = fresh();
  let offFresh = 0;
  let offKept = 0;
  for (let i = 0; i < n; i += 1) {
    offFresh += Math.abs(placed[i]!.dy);
    offKept += Math.abs(kept[i]!.dy);
  }
  if (offFresh > offKept - 12 * k) {
    for (const pill of kept) pill.held = 0;
    return answer(kept);
  }
  return answer(placed);
}
