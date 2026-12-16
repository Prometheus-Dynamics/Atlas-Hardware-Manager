//! A mapping run's map, as a board sends it (HeliOS ec9dcdc7, api/board.toml): the result's `map`
//! (`eidos:export.map_json`: the camera's pose, the landmarks, the keyframes that are the camera's path, the features
//! it follows in the frame), the result's `mesh` (how far the mesh has got), and the mesh itself, which the board
//! keeps in pieces and gives on `board.pipeline.mesh`.
//!
//! The scene: a camera that sways and turns slowly in a room of three walls (optical axes: x right, y down, z
//! forward from where the run started). The features are the landmarks that fall in the frame, each with its own id,
//! so they move across the picture as the camera does. The mesh grows a wall piece at a time and each piece is
//! refined twice; a first revision comes in two parts and later ones in one, so a viewer must drop a part a newer
//! revision no longer has.

use serde_json::{Value, json};

/// Seconds between two updates of the mesh.
const MESH_STEP_S: f64 = 1.0;
/// Wall pieces (submaps), and the revisions each gets.
const SUBMAPS: u64 = 6;
const REVISIONS: u64 = 3;
/// Keyframes: one a second, at most as many as Eidos keeps.
const KEYFRAMES_MAX: u64 = 200;
/// The map comes whole every this many frames (a snapshot: its points, keyframes and tags, about 2 Hz at the
/// preview's 15 fps); the frames between carry only the points first seen in that frame (a delta: keyframes and tags
/// empty), as Raze #2's mapping-3d-live sends it (HeliOS, 2026-12-11: 1,881 points in a snapshot, 0-385 in a delta).
pub const SNAPSHOT_EVERY: u64 = 8;

fn r(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// The landmarks: on the back wall (z 3 m) and the two side walls (x +-1.5 m).
fn landmarks() -> Vec<[f64; 3]> {
    let mut points = Vec::with_capacity(96);
    for i in 0..32u32 {
        let u = f64::from(i) / 31.0;
        let y = 0.6 * (f64::from(i % 4) / 3.0) - 0.3;
        points.push([-1.5 + 3.0 * u, y, 3.0]);
        points.push([-1.5, y, 1.0 + 2.0 * u]);
        points.push([1.5, y, 1.0 + 2.0 * u]);
    }
    points
}

/// The camera at `t` seconds into the run: its place and its turn about y (radians).
fn camera_at(t: f64) -> ([f64; 3], f64) {
    (
        [0.6 * (0.4 * t).sin(), 0.0, 0.3 * (0.25 * t).sin()],
        0.15 * (0.3 * t).sin(),
    )
}

/// A turn about y as `[w, x, y, z]`.
fn quat_y(angle: f64) -> [f64; 4] {
    [(angle / 2.0).cos(), 0.0, (angle / 2.0).sin(), 0.0]
}

/// The result's `map` at `elapsed_ns` into the run, for a frame of `width` x `height` every `frame_ns`. Landmark `i`
/// is first seen in the run's frame `i`.
#[must_use]
pub fn map_json(camera: &str, elapsed_ns: u64, frame_ns: u64, width: u32, height: u32) -> Value {
    let t = elapsed_ns as f64 / 1e9;
    let frame = elapsed_ns / frame_ns.max(1);
    let snapshot = frame.is_multiple_of(SNAPSHOT_EVERY);
    let ([cx, cy, cz], yaw) = camera_at(t);
    let (w, h) = (f64::from(width), f64::from(height));
    let focal = w * 0.9;
    let points = landmarks();
    let (s, c) = yaw.sin_cos();
    let features: Vec<Value> = points
        .iter()
        .enumerate()
        .filter_map(|(id, [x, y, z])| {
            let (dx, dy, dz) = (x - cx, y - cy, z - cz);
            let (xc, zc) = (c * dx - s * dz, s * dx + c * dz);
            if zc < 0.2 {
                return None;
            }
            let (u, v) = (w / 2.0 + focal * xc / zc, h / 2.0 + focal * dy / zc);
            (u >= 0.0 && u < w && v >= 0.0 && v < h).then(|| json!([id, r(u), r(v)]))
        })
        .collect();
    let keyframes: Vec<Value> = if snapshot {
        (0..=(t as u64).min(KEYFRAMES_MAX - 1))
            .map(|k| {
                let (at, turn) = camera_at(k as f64);
                json!({ "frame": k * 30, "translation": at.map(r), "quat": quat_y(turn).map(r) })
            })
            .collect()
    } else {
        Vec::new()
    };
    let known = usize::try_from(frame + 1)
        .unwrap_or(usize::MAX)
        .min(points.len());
    let sent: &[[f64; 3]] = if snapshot {
        &points[..known]
    } else {
        usize::try_from(frame)
            .ok()
            .and_then(|f| points.get(f..=f))
            .unwrap_or(&[])
    };
    json!({
        "camera": camera,
        "state": "tracking",
        "pose": {
            "valid": true,
            "frame": (t * 30.0) as u64,
            "translation": [r(cx), r(cy), r(cz)],
            "quat": quat_y(yaw).map(r),
            "rms_px": 0.6,
            "points": features.len(),
        },
        "points": sent.iter().map(|p| json!(p.map(r))).collect::<Vec<_>>(),
        "keyframes": keyframes,
        "features": features,
        "tags": [],
    })
}

/// The result's `mesh` at `elapsed_ns` into run `run_id`: how far the mesh has got, or None before its first piece.
#[must_use]
pub fn mesh_json(elapsed_ns: u64, run_id: u64) -> Option<Value> {
    let done = updates_done(elapsed_ns);
    (done > 0).then(|| {
        let pieces = pieces_at(done);
        let bytes: usize = pieces.iter().map(Piece::bytes).sum();
        json!({
            "epoch": run_id,
            "seq": done,
            "pieces": pieces.len(),
            "submaps": pieces.iter().map(|p| p.submap).max().map_or(0, |m| m + 1),
            "bytes": bytes,
        })
    })
}

fn updates_done(elapsed_ns: u64) -> u64 {
    ((elapsed_ns as f64 / 1e9 / MESH_STEP_S) as u64).min(SUBMAPS * REVISIONS)
}

struct Piece {
    submap: u64,
    revision: u64,
    part: u64,
    parts: u64,
    /// The update that made it.
    seq: u64,
    vertices: Vec<f64>,
    indices: Vec<u32>,
}

impl Piece {
    /// About what it takes in the answer.
    fn bytes(&self) -> usize {
        self.vertices.len() * 7 + self.indices.len() * 4 + 64
    }

    fn json(&self) -> Value {
        json!({
            "submap": self.submap,
            "revision": self.revision,
            "part": self.part,
            "parts": self.parts,
            "vertices": self.vertices,
            "indices": self.indices,
        })
    }
}

/// Where a wall piece stands: its place and turn.
fn submap_pose(submap: u64) -> ([f64; 3], [f64; 4]) {
    let side = std::f64::consts::FRAC_PI_2;
    match submap {
        0 => ([-0.75, 0.0, 3.0], quat_y(0.0)),
        1 => ([0.75, 0.0, 3.0], quat_y(0.0)),
        2 => ([-1.5, 0.0, 1.5], quat_y(side)),
        3 => ([-1.5, 0.0, 2.5], quat_y(side)),
        4 => ([1.5, 0.0, 1.5], quat_y(-side)),
        _ => ([1.5, 0.0, 2.5], quat_y(-side)),
    }
}

/// Every piece after `done` updates: each wall piece at its newest revision.
fn pieces_at(done: u64) -> Vec<Piece> {
    let mut out = Vec::new();
    for submap in 0..SUBMAPS {
        let first = submap * REVISIONS;
        if done <= first {
            break;
        }
        let latest = (done - 1).min(first + REVISIONS - 1);
        let revision = latest - first + 1;
        let parts = if revision == 1 { 2 } else { 1 };
        let rows = 2 + 2 * revision as usize;
        // The wall piece in its own frame: 1 m wide, as high as it is known, a little uneven.
        let cols = 6usize;
        let height = 0.8 * revision as f64 / REVISIONS as f64;
        let per = rows.div_ceil(parts as usize);
        for part in 0..parts {
            let lo = part as usize * per;
            let hi = ((part as usize + 1) * per + 1).min(rows);
            let mut vertices = Vec::new();
            for j in lo..hi {
                let y = -0.4 + height * j as f64 / (rows - 1) as f64;
                for i in 0..cols {
                    let x = -0.5 + i as f64 / (cols - 1) as f64;
                    vertices.extend([r(x), r(y), r(0.03 * (3.0 * x + 2.0 * y).sin())]);
                }
            }
            let mut indices = Vec::new();
            let band = (hi - lo) as u32;
            for j in 0..band.saturating_sub(1) {
                for i in 0..cols as u32 - 1 {
                    let a = j * cols as u32 + i;
                    let b = a + cols as u32;
                    indices.extend([a, b, a + 1, a + 1, b, b + 1]);
                }
            }
            out.push(Piece {
                submap,
                revision,
                part,
                parts,
                seq: latest + 1,
                vertices,
                indices,
            });
        }
    }
    out
}

/// `board.pipeline.mesh {since, max_bytes}` at `elapsed_ns` into run `run_id` (None: no mapping run).
#[must_use]
pub fn mesh_page(run: Option<(u64, u64)>, args: &Value) -> Value {
    let since = args.get("since").and_then(Value::as_u64).unwrap_or(0);
    let max_bytes = args
        .get("max_bytes")
        .and_then(Value::as_u64)
        .unwrap_or(1 << 20)
        .max(4096) as usize;
    let Some((run_id, elapsed_ns)) = run else {
        return json!({ "epoch": Value::Null, "seq": 0, "next": 0, "more": false, "pieces": [], "submaps": [], "dropped": 0 });
    };
    let done = updates_done(elapsed_ns);
    let mut newer: Vec<Piece> = pieces_at(done)
        .into_iter()
        .filter(|p| p.seq > since)
        .collect();
    newer.sort_by_key(|p| (p.seq, p.part));
    // A submap's parts go together: a page ends between two updates.
    let (mut taken, mut bytes, mut next) = (Vec::new(), 0usize, since);
    let mut more = false;
    let mut at = 0;
    while at < newer.len() {
        let seq = newer[at].seq;
        let group: Vec<&Piece> = newer[at..].iter().take_while(|p| p.seq == seq).collect();
        let size: usize = group.iter().map(|p| p.bytes()).sum();
        if !taken.is_empty() && bytes + size > max_bytes {
            more = true;
            break;
        }
        bytes += size;
        next = seq;
        at += group.len();
        taken.extend(group.into_iter().map(Piece::json));
    }
    let submaps: Vec<Value> = (0..SUBMAPS)
        .filter(|s| done > s * REVISIONS)
        .map(|s| {
            let (t, q) = submap_pose(s);
            let revision = ((done - 1).min(s * REVISIONS + REVISIONS - 1)) - s * REVISIONS + 1;
            json!({ "submap": s, "revision": revision, "translation": t, "quat": q.map(r) })
        })
        .collect();
    json!({
        "epoch": run_id,
        "seq": done,
        "next": next,
        "more": more,
        "pieces": taken,
        "submaps": submaps,
        "dropped": 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: u64 = 1_000_000_000 / 15;

    #[test]
    fn a_snapshot_comes_every_eighth_frame_and_the_deltas_between_add_up_to_the_next() {
        let count = |f: u64| {
            map_json("cam", f * FRAME, FRAME, 1280, 800)["points"]
                .as_array()
                .unwrap()
                .len()
        };
        let keyframes = |f: u64| {
            map_json("cam", f * FRAME, FRAME, 1280, 800)["keyframes"]
                .as_array()
                .unwrap()
                .len()
        };
        assert_eq!(count(8), 9);
        assert!(keyframes(8) > 0, "a snapshot has the keyframes");
        assert_eq!(keyframes(9), 0, "a delta has none");
        let deltas: usize = (9..16).map(count).sum();
        assert_eq!(
            count(8) + deltas,
            count(16) - 1,
            "the deltas and the next frame's new point make the next snapshot"
        );
        // Once every landmark is known a delta is empty and a snapshot is the whole map.
        assert_eq!(count(201), 0);
        assert_eq!(count(200), landmarks().len());
    }

    #[test]
    fn features_follow_the_landmarks_in_the_frame() {
        let a = map_json("cam", 0, FRAME, 1280, 800);
        let b = map_json("cam", 32 * FRAME, FRAME, 1280, 800);
        let ids = |m: &Value| {
            m["features"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f[0].as_u64().unwrap())
                .collect::<Vec<_>>()
        };
        assert!(ids(&a).len() > 20, "{a}");
        let same: Vec<u64> = ids(&a)
            .into_iter()
            .filter(|id| ids(&b).contains(id))
            .collect();
        assert!(!same.is_empty());
        let at = |m: &Value, id: u64| {
            m["features"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f[0] == id)
                .unwrap()[1]
                .as_f64()
                .unwrap()
        };
        assert!(
            same.iter().any(|&id| (at(&a, id) - at(&b, id)).abs() > 1.0),
            "they move"
        );
        assert!(mesh_json(0, 1).is_none(), "no mesh before the first update");
        assert_eq!(mesh_json(2_000_000_000, 1).unwrap()["seq"], 2);
        assert_eq!(b["keyframes"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn the_mesh_comes_in_pages_and_a_revision_drops_a_part() {
        let s = |n: u64| n * 1_000_000_000;
        let first = mesh_page(Some((1, s(1))), &json!({}));
        assert_eq!(
            first["pieces"].as_array().unwrap().len(),
            2,
            "revision 1 is two parts"
        );
        assert_eq!(first["next"], 1);
        let second = mesh_page(Some((1, s(2))), &json!({ "since": 1 }));
        let pieces = second["pieces"].as_array().unwrap();
        assert_eq!(pieces.len(), 1);
        assert_eq!(
            (pieces[0]["revision"].as_u64(), pieces[0]["parts"].as_u64()),
            (Some(2), Some(1))
        );
        // Everything at once, a page at a time.
        let (mut since, mut got, mut pages) = (0, 0, 0);
        loop {
            let page = mesh_page(
                Some((1, s(30))),
                &json!({ "since": since, "max_bytes": 4096 }),
            );
            got += page["pieces"].as_array().unwrap().len();
            pages += 1;
            since = page["next"].as_u64().unwrap();
            if page["more"] != true {
                break;
            }
        }
        assert_eq!((got, since), (SUBMAPS as usize, SUBMAPS * REVISIONS));
        assert!(pages > 1);
        assert_eq!(mesh_page(None, &json!({}))["pieces"], json!([]));
    }
}
