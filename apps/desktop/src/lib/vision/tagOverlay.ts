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
 *  where it gave way to another label). */
export type LabelSpot = { x: number; y: number; w: number; h: number; dy: number };

/** Where each tag's label pill stands on the picture, by tag id: above its box, clamped into the picture, and moved
 *  clear of the pills placed before it (left to right) so that no label hides another. A pill that meets one is
 *  stacked above it, or below it where the top of the picture leaves no room. `k` is the overlay's scale.
 *
 *  `previous` is what this gave for the frame before. Each label keeps the row it had there while the kept rows still
 *  clear each other and a new layout is not better by half a row: a live camera's corners move by fractions of a
 *  pixel every frame, and two tags side by side would otherwise trade rows each time their order flips. */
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
  type Pill = LabelSpot & { id: number };
  const meets = (a: Pill, b: Pill, room: number) =>
    a.x < b.x + b.w + room && b.x < a.x + a.w + room && a.y < b.y + b.h + room && b.y < a.y + a.h + room;
  const natural = (tag: (typeof tags)[number]): Pill => {
    const w = Math.max(66, tag.text.length * 9.2 + 16) * k;
    return { id: tag.id, x: Math.max(edge, Math.min(vw - w - edge, tag.box.x)), y: Math.max(edge, tag.box.y - 26 * k), w, h, dy: 0 };
  };
  const placed: Pill[] = [];
  for (const tag of [...tags].sort((a, b) => a.box.x - b.box.x || a.box.y - b.box.y)) {
    const pill = natural(tag);
    const home = pill.y;
    let down = false;
    for (let tries = 0; tries <= placed.length * 2; tries += 1) {
      const hit = placed.find((other) => meets(pill, other, gap));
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
  }
  const answer = (pills: Pill[]) => new Map(pills.map(({ id, ...at }) => [id, at]));
  // A new tag, or a picture drawn at another scale: nothing to keep.
  if (!previous || !tags.every((tag) => previous.get(tag.id)?.h === h)) return answer(placed);
  const kept = tags.map((tag) => {
    const pill = natural(tag);
    const home = pill.y;
    pill.y = Math.max(edge, Math.min(vh - h - edge, home + previous.get(tag.id)!.dy));
    pill.dy = pill.y - home;
    return pill;
  });
  // Kept rows may come a pixel or two closer than a new layout would set them, never onto each other.
  const clear = kept.every((a, i) => kept.every((b, j) => j <= i || !meets(a, b, 0)));
  const offRow = (pills: Pill[]) => pills.reduce((sum, p) => sum + Math.abs(p.dy), 0);
  return clear && offRow(placed) > offRow(kept) - 12 * k ? answer(kept) : answer(placed);
}
