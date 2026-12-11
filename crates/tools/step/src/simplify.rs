//! A light model from a full one: every part's triangles cut down so the whole robot, every placed copy counted,
//! is at most a budget, with the camera parts kept whole (they are what a person picks a mount from), and parts
//! too small to see at robot scale, or fasteners, left out. The simplifier is meshoptimizer's (MIT).
//!
//! The light model keeps positions and triangles only: a viewer draws CAD faces flat-shaded from them, and the
//! full model's normals would more than double its size.

use serde::Serialize;
use serde_json::{Value, json};

use crate::glb::{self, Builder, Glb};

/// The words a camera part's name, or a name above it in the tree, starts a word with.
pub const CAMERA_WORDS: [&str; 8] = [
    "helios",
    "raze",
    "camera",
    "cam",
    "lens",
    "limelight",
    "photon",
    "vision",
];
/// The words a fastener's name starts a word with.
const FASTENER_WORDS: [&str; 8] = [
    "screw", "bolt", "nut", "washer", "rivet", "shcs", "bhcs", "fhcs",
];
/// The words a see-through part's name starts a word with (its own name, its mesh's or its material's).
const CLEAR_WORDS: [&str; 4] = ["polycarbonate", "lexan", "acrylic", "plexi"];
/// A word a see-through part's name has whole ("Clear Panel", not "Clearance").
const CLEAR_WHOLE: [&str; 2] = ["clear", "transparent"];
/// How much of what is behind a see-through part it lets through: its alpha.
pub const CLEAR_ALPHA: f64 = 0.25;
/// A part the CAD gave no colour: bare aluminium, a mid-rough metal (grey under the viewer's room light).
const ALUMINIUM: [f64; 4] = [0.77, 0.79, 0.82, 1.0];
/// A part's tint when it is see-through and the CAD gave it no colour.
const CLEAR_TINT: [f64; 3] = [0.7, 0.78, 0.92];

/// A part whose every placed copy is smaller than this across (metres) is left out: at robot scale it is a few
/// pixels, and CAD has thousands of them (the converter notes measured the same cut).
pub const SMALLEST_M: f64 = 0.015;

/// Whether `name` names a see-through part.
#[must_use]
pub fn is_clear(name: &str) -> bool {
    has_word(name, &CLEAR_WORDS)
        || name
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| CLEAR_WHOLE.iter().any(|c| w.eq_ignore_ascii_case(c)))
}

/// Every part's material, written out so a converted model never depends on a viewer's defaults (glTF's default
/// is a white metal, which room light turns near-white): a CAD colour is a painted or printed surface (metal 0,
/// mid rough) unless the CAD said otherwise; no colour is bare aluminium; a see-through part is blended at
/// [`CLEAR_ALPHA`]. Returns the materials and, per source material (and `None` for none), which one to use, plain or
/// clear.
struct Finish {
    materials: Vec<Value>,
    plain: Vec<usize>,
    clear: Vec<Option<usize>>,
    bare: Option<usize>,
    bare_clear: Option<usize>,
}

impl Finish {
    fn new(source: &[Value]) -> Self {
        let materials: Vec<Value> = source
            .iter()
            .map(|m| {
                let mut m = m.clone();
                strip_textures(&mut m);
                let pbr = m
                    .as_object_mut()
                    .map(|o| o.entry("pbrMetallicRoughness").or_insert_with(|| json!({})));
                if let Some(Value::Object(pbr)) = pbr {
                    pbr.entry("metallicFactor").or_insert(json!(0.0));
                    pbr.entry("roughnessFactor").or_insert(json!(0.55));
                }
                m
            })
            .collect();
        let plain = (0..materials.len()).collect();
        Self {
            clear: vec![None; materials.len()],
            materials,
            plain,
            bare: None,
            bare_clear: None,
        }
    }

    fn pick(&mut self, source: Option<usize>, clear: bool) -> usize {
        let source = source.filter(|&s| s < self.plain.len());
        let push = |materials: &mut Vec<Value>, m: Value| {
            materials.push(m);
            materials.len() - 1
        };
        match (source, clear) {
            (Some(s), false) => self.plain[s],
            (Some(s), true) => {
                if let Some(c) = self.clear[s] {
                    return c;
                }
                let mut m = self.materials[s].clone();
                let rgb = m
                    .pointer("/pbrMetallicRoughness/baseColorFactor")
                    .and_then(Value::as_array)
                    .map_or(CLEAR_TINT.to_vec(), |c| c.iter().take(3).filter_map(Value::as_f64).collect());
                m["pbrMetallicRoughness"]["baseColorFactor"] = json!([rgb[0], rgb[1], rgb[2], CLEAR_ALPHA]);
                m["pbrMetallicRoughness"]["metallicFactor"] = json!(0.0);
                m["pbrMetallicRoughness"]["roughnessFactor"] = json!(0.1);
                m["alphaMode"] = json!("BLEND");
                m["doubleSided"] = json!(true);
                let c = push(&mut self.materials, m);
                self.clear[s] = Some(c);
                c
            }
            (None, false) => *self.bare.get_or_insert_with(|| {
                push(
                    &mut self.materials,
                    json!({ "name": "bare aluminium", "pbrMetallicRoughness": {
                        "baseColorFactor": ALUMINIUM, "metallicFactor": 1.0, "roughnessFactor": 0.4 } }),
                )
            }),
            (None, true) => *self.bare_clear.get_or_insert_with(|| {
                push(
                    &mut self.materials,
                    json!({ "name": "clear", "alphaMode": "BLEND", "doubleSided": true, "pbrMetallicRoughness": {
                        "baseColorFactor": [CLEAR_TINT[0], CLEAR_TINT[1], CLEAR_TINT[2], CLEAR_ALPHA],
                        "metallicFactor": 0.0, "roughnessFactor": 0.1 } }),
                )
            }),
        }
    }
}

/// Whether `name` has a word that starts with one of `words` ("Revision" does not start a word with "vision").
#[must_use]
pub fn has_word(name: &str, words: &[&str]) -> bool {
    let lower = name.to_ascii_lowercase();
    let (low, raw) = (lower.as_bytes(), name.as_bytes());
    words.iter().any(|word| {
        lower.match_indices(word).any(|(at, _)| {
            // At the start, after a non-letter, or where camel case starts a word ("HeliosCase").
            at == 0
                || !low[at - 1].is_ascii_alphabetic()
                || (raw[at].is_ascii_uppercase() && raw[at - 1].is_ascii_lowercase())
        })
    })
}

/// One part of the robot's tree, as a person picks from.
#[derive(Debug, Clone, Serialize)]
pub struct Part {
    /// The node's index in the light model.
    pub node: usize,
    pub name: String,
    pub parent: Option<usize>,
    /// Its box in the model's own axes, metres (all copies placed).
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// Its name, or a name above it, says camera.
    pub camera: bool,
}

/// What simplifying made.
#[derive(Debug, Clone, Serialize)]
pub struct Light {
    #[serde(skip)]
    pub glb: Vec<u8>,
    pub parts: Vec<Part>,
    /// Triangles drawn, every placed copy counted, before and after.
    pub triangles_in: usize,
    pub triangles: usize,
    /// Parts left out (too small, or fasteners).
    pub dropped: usize,
}

/// A box's eight corners through a transform, as a box again.
fn placed(m: &[f64; 16], lo: [f32; 3], hi: [f32; 3]) -> ([f64; 3], [f64; 3]) {
    let mut a = [f64::INFINITY; 3];
    let mut b = [f64::NEG_INFINITY; 3];
    for c in 0..8 {
        let p = [
            if c & 1 == 0 { lo[0] } else { hi[0] },
            if c & 2 == 0 { lo[1] } else { hi[1] },
            if c & 4 == 0 { lo[2] } else { hi[2] },
        ];
        let w = glb::apply(m, p);
        for k in 0..3 {
            a[k] = a[k].min(w[k]);
            b[k] = b[k].max(w[k]);
        }
    }
    (a, b)
}

fn bounds(prims: &[Prim]) -> Option<([f32; 3], [f32; 3])> {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for v in prims.iter().flat_map(|p| &p.positions) {
        for k in 0..3 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    }
    lo[0].is_finite().then_some((lo, hi))
}

struct Prim {
    positions: Vec<[f32; 3]>,
    indices: Vec<u32>,
    material: Option<Value>,
}

enum Kind {
    Keep,
    Drop,
    Cut,
}

fn welded(positions: Vec<[f32; 3]>, indices: Vec<u32>) -> Prim {
    let (count, remap) = meshopt::generate_vertex_remap(&positions, Some(&indices));
    let indices = meshopt::remap_index_buffer(Some(&indices), count, &remap);
    let positions = meshopt::remap_vertex_buffer(&positions, count, &remap);
    Prim {
        positions,
        indices,
        material: None,
    }
}

fn cut(prim: &Prim, keep: f64) -> Vec<u32> {
    let tris = prim.indices.len() / 3;
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let target = ((tris as f64 * keep).round() as usize).max(4) * 3;
    if target >= prim.indices.len() {
        return prim.indices.clone();
    }
    let bytes: Vec<u8> = prim
        .positions
        .iter()
        .flat_map(|p| p.iter().flat_map(|f| f.to_le_bytes()))
        .collect();
    let Ok(adapter) = meshopt::VertexDataAdapter::new(&bytes, 12, 0) else {
        return prim.indices.clone();
    };
    let out = meshopt::simplify(
        &prim.indices,
        &adapter,
        target,
        0.02,
        meshopt::SimplifyOptions::None,
        None,
    );
    if out.len() <= target * 2 {
        return out;
    }
    // A CAD part that won't fold down that far keeping its shape (thin walls, many separate faces).
    meshopt::simplify_sloppy(&prim.indices, &adapter, target, 0.05, None)
}

/// Simplifies a full GLB to at most `budget` triangles (every placed copy counted).
///
/// # Errors
/// When the GLB cannot be read.
#[allow(clippy::too_many_lines)]
pub fn simplify(
    full: &[u8],
    budget: usize,
    mut progress: impl FnMut(i32),
) -> Result<Light, String> {
    let src = glb::read(full)?;
    let nodes: Vec<Value> = src
        .json
        .get("nodes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let meshes: Vec<Value> = src
        .json
        .get("meshes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    // Each mesh's primitives, welded so the simplifier sees connected surfaces.
    let mut prims: Vec<Vec<Prim>> = Vec::with_capacity(meshes.len());
    for (at, mesh) in meshes.iter().enumerate() {
        let mut list = Vec::new();
        for p in mesh
            .get("primitives")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
        {
            if p.get("mode").and_then(Value::as_u64).unwrap_or(4) != 4 {
                continue;
            }
            let Some(pos) = p.pointer("/attributes/POSITION").and_then(Value::as_u64) else {
                continue;
            };
            #[allow(clippy::cast_possible_truncation)]
            let positions = src.vec3(pos as usize)?;
            #[allow(clippy::cast_possible_truncation)]
            let indices = match p.get("indices").and_then(Value::as_u64) {
                Some(i) => src.indices(i as usize)?,
                None => (0..u32::try_from(positions.len()).unwrap_or(0)).collect(),
            };
            let mut prim = welded(positions, indices);
            prim.material = p.get("material").cloned();
            list.push(prim);
        }
        prims.push(list);
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        progress((at * 40 / meshes.len().max(1)) as i32);
    }

    // The tree: parents, world transforms, and which placed copies each mesh has.
    let mut parent = vec![None; nodes.len()];
    for (at, node) in nodes.iter().enumerate() {
        for c in node
            .get("children")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
        {
            if let Some(c) = c
                .as_u64()
                .and_then(|c| usize::try_from(c).ok())
                .filter(|&c| c < nodes.len())
            {
                parent[c] = Some(at);
            }
        }
    }
    let roots: Vec<usize> = src
        .json
        .pointer("/scenes/0/nodes")
        .and_then(Value::as_array)
        .map(|r| {
            r.iter()
                .filter_map(Value::as_u64)
                .filter_map(|n| usize::try_from(n).ok())
                .collect()
        })
        .unwrap_or_else(|| (0..nodes.len()).filter(|&n| parent[n].is_none()).collect());
    let mut world = vec![glb::IDENTITY; nodes.len()];
    let mut order = Vec::new();
    let mut stack: Vec<(usize, [f64; 16])> = roots.iter().map(|&r| (r, glb::IDENTITY)).collect();
    while let Some((n, above)) = stack.pop() {
        if n >= nodes.len() || order.contains(&n) {
            continue;
        }
        world[n] = glb::mul(&above, &glb::local(&nodes[n]));
        order.push(n);
        for c in nodes[n]
            .get("children")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
        {
            if let Some(c) = c.as_u64().and_then(|c| usize::try_from(c).ok()) {
                stack.push((c, world[n]));
            }
        }
    }
    let name = |n: usize| {
        nodes[n]
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let camera_node = |mut n: usize| loop {
        if has_word(&name(n), &CAMERA_WORDS) {
            return true;
        }
        match parent[n] {
            Some(p) => n = p,
            None => return false,
        }
    };
    let fastener_node = |n: usize| has_word(&name(n), &FASTENER_WORDS);

    // Each mesh: keep it whole, leave it out, or cut it down.
    let mesh_of = |n: usize| {
        nodes[n]
            .get("mesh")
            .and_then(Value::as_u64)
            .and_then(|m| usize::try_from(m).ok())
            .filter(|&m| m < meshes.len())
    };
    let mesh_box: Vec<Option<([f32; 3], [f32; 3])>> = prims.iter().map(|p| bounds(p)).collect();
    let mut uses = vec![0usize; meshes.len()];
    let mut kind: Vec<Kind> = (0..meshes.len()).map(|_| Kind::Drop).collect();
    for &n in &order {
        let Some(m) = mesh_of(n) else { continue };
        uses[m] += 1;
        let Some((a, b)) = mesh_box[m] else { continue };
        let (lo, hi) = placed(&world[n], a, b);
        let across = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max);
        let this = if camera_node(n) {
            Kind::Keep
        } else if across < SMALLEST_M || fastener_node(n) {
            Kind::Drop
        } else {
            Kind::Cut
        };
        kind[m] = match (&kind[m], this) {
            (Kind::Keep, _) | (_, Kind::Keep) => Kind::Keep,
            (Kind::Cut, _) | (_, Kind::Cut) => Kind::Cut,
            _ => Kind::Drop,
        };
    }
    let tris = |m: usize| prims[m].iter().map(|p| p.indices.len() / 3).sum::<usize>();
    let triangles_in: usize = (0..meshes.len()).map(|m| tris(m) * uses[m]).sum();
    // A model already light enough is kept whole: nothing a person made light on purpose is taken away.
    if triangles_in <= budget {
        for (m, k) in kind.iter_mut().enumerate() {
            if uses[m] > 0 {
                *k = Kind::Keep;
            }
        }
    }
    let kept: usize = (0..meshes.len())
        .filter(|&m| matches!(kind[m], Kind::Keep))
        .map(|m| tris(m) * uses[m])
        .sum();
    let to_cut: usize = (0..meshes.len())
        .filter(|&m| matches!(kind[m], Kind::Cut))
        .map(|m| tris(m) * uses[m])
        .sum();
    let dropped = order
        .iter()
        .filter(|&&n| mesh_of(n).is_some_and(|m| matches!(kind[m], Kind::Drop)))
        .count();

    // Cut to the budget: one share for all, then again with what the first pass overshot.
    #[allow(clippy::cast_precision_loss)]
    let mut share = if to_cut == 0 {
        1.0
    } else {
        (budget.saturating_sub(kept) as f64 / to_cut as f64).clamp(0.0005, 1.0)
    };
    let mut cuts: Vec<Vec<Vec<u32>>> = Vec::new();
    for pass in 0..4 {
        cuts = (0..meshes.len())
            .map(|m| match kind[m] {
                Kind::Keep => prims[m].iter().map(|p| p.indices.clone()).collect(),
                Kind::Drop => Vec::new(),
                Kind::Cut => prims[m].iter().map(|p| cut(p, share)).collect(),
            })
            .collect();
        let total: usize = (0..meshes.len())
            .map(|m| cuts[m].iter().map(|i| i.len() / 3).sum::<usize>() * uses[m])
            .sum();
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        progress(40 + pass * 15);
        if total <= budget || share <= 0.0005 {
            break;
        }
        let cut_now = total.saturating_sub(kept).max(1);
        #[allow(clippy::cast_precision_loss)]
        let scale = budget.saturating_sub(kept) as f64 / cut_now as f64;
        share = (share * scale * 0.95).max(0.0005);
    }

    // A mesh is see-through when a part drawn with it, the mesh or its material is named so.
    let source_materials: Vec<Value> = src
        .json
        .get("materials")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut clear_mesh: Vec<bool> = meshes
        .iter()
        .map(|m| is_clear(m.get("name").and_then(Value::as_str).unwrap_or("")))
        .collect();
    for &n in &order {
        if let Some(m) = mesh_of(n) {
            clear_mesh[m] |= is_clear(&name(n));
        }
    }
    let material_clear = |i: Option<usize>| {
        i.and_then(|i| source_materials.get(i))
            .and_then(|m| m.get("name"))
            .and_then(Value::as_str)
            .is_some_and(is_clear)
    };
    let mut finish = Finish::new(&source_materials);

    // The light model: the same tree, new meshes from positions and triangles only, every part's material written.
    let mut out = Builder::default();
    let mut new_mesh = vec![None; meshes.len()];
    let mut new_meshes = Vec::new();
    for m in 0..meshes.len() {
        let mut primitives = Vec::new();
        for (p, indices) in prims[m].iter().zip(&cuts[m]) {
            if indices.is_empty() {
                continue;
            }
            let mut indices = indices.clone();
            let positions = meshopt::optimize_vertex_fetch(&mut indices, &p.positions);
            let pos = out.positions(&positions);
            let idx = out.indices(&indices, positions.len());
            let mut prim = json!({ "attributes": { "POSITION": pos }, "indices": idx, "mode": 4 });
            let source = p
                .material
                .as_ref()
                .and_then(Value::as_u64)
                .and_then(|i| usize::try_from(i).ok());
            prim["material"] = json!(finish.pick(source, clear_mesh[m] || material_clear(source)));
            primitives.push(prim);
        }
        if !primitives.is_empty() {
            new_mesh[m] = Some(new_meshes.len());
            let mut mesh = json!({ "primitives": primitives });
            if let Some(name) = meshes[m].get("name") {
                mesh["name"] = name.clone();
            }
            new_meshes.push(mesh);
        }
    }
    let mut json = src.json.clone();
    if let Some(list) = json.get_mut("nodes").and_then(Value::as_array_mut) {
        for node in list.iter_mut() {
            let Some(obj) = node.as_object_mut() else {
                continue;
            };
            if let Some(m) = obj
                .get("mesh")
                .and_then(Value::as_u64)
                .and_then(|m| usize::try_from(m).ok())
            {
                match new_mesh.get(m).copied().flatten() {
                    Some(new) => {
                        obj.insert("mesh".into(), json!(new));
                    }
                    None => {
                        obj.remove("mesh");
                    }
                }
            }
        }
    }
    // Colours stay; pictures do not (a CAD robot's look is its colours).
    let obj = json
        .as_object_mut()
        .ok_or("the GLB's JSON is not an object")?;
    for key in ["images", "textures", "samplers", "extensionsRequired"] {
        obj.remove(key);
    }
    obj.insert("materials".into(), json!(finish.materials));
    obj.insert("meshes".into(), json!(new_meshes));
    obj.insert("accessors".into(), json!(out.accessors));
    obj.insert("bufferViews".into(), json!(out.views));
    obj.insert("buffers".into(), json!([{ "byteLength": out.bin.len() }]));
    let light = Glb { json, bin: out.bin };
    progress(95);

    // The parts list: each node's box with every copy placed, assemblies holding their parts.
    let mut lo = vec![[f64::INFINITY; 3]; nodes.len()];
    let mut hi = vec![[f64::NEG_INFINITY; 3]; nodes.len()];
    let mut triangles = 0;
    for &n in &order {
        let Some(m) = mesh_of(n) else { continue };
        triangles += cuts[m].iter().map(|i| i.len() / 3).sum::<usize>();
        // A part left out still has its place: a camera case may be built of small parts.
        let Some((a, b)) = mesh_box[m] else { continue };
        let (w_lo, w_hi) = placed(&world[n], a, b);
        let mut up = Some(n);
        while let Some(at) = up {
            for k in 0..3 {
                lo[at][k] = lo[at][k].min(w_lo[k]);
                hi[at][k] = hi[at][k].max(w_hi[k]);
            }
            up = parent[at];
        }
    }
    let mut listed = order.clone();
    listed.sort_unstable();
    let parts = listed
        .iter()
        .filter(|&&n| lo[n][0].is_finite())
        .map(|&n| Part {
            node: n,
            name: name(n),
            parent: parent[n],
            min: lo[n],
            max: hi[n],
            camera: camera_node(n),
        })
        .collect();
    progress(100);
    Ok(Light {
        glb: glb::write(&light),
        parts,
        triangles_in,
        triangles,
        dropped,
    })
}

fn strip_textures(v: &mut Value) {
    if let Some(obj) = v.as_object_mut() {
        obj.retain(|key, _| !key.ends_with("Texture"));
        for value in obj.values_mut() {
            strip_textures(value);
        }
    }
}
