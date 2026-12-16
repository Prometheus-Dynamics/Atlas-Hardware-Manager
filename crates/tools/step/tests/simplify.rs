//! Simplifying a made-up robot: a finely cut chassis (two copies), a camera case, a screw and a part whose name
//! only contains a camera word inside another word.

use atlas_step::glb::{self, Builder, Glb};
use serde_json::json;

/// A flat grid `n` x `n` cells, `size` metres square, in x-z (y up), as positions and triangles.
fn grid(n: u32, size: f32) -> (Vec<[f32; 3]>, Vec<u32>) {
    let mut p = Vec::new();
    let mut t = Vec::new();
    for i in 0..=n {
        for j in 0..=n {
            #[allow(clippy::cast_precision_loss)]
            p.push([size * i as f32 / n as f32, 0.0, size * j as f32 / n as f32]);
        }
    }
    for i in 0..n {
        for j in 0..n {
            let a = i * (n + 1) + j;
            t.extend_from_slice(&[a, a + 1, a + n + 1, a + 1, a + n + 2, a + n + 1]);
        }
    }
    (p, t)
}

fn boxed(s: [f32; 3]) -> (Vec<[f32; 3]>, Vec<u32>) {
    let mut p = Vec::new();
    for c in 0..8u32 {
        p.push([
            if c & 1 == 0 { 0.0 } else { s[0] },
            if c & 2 == 0 { 0.0 } else { s[1] },
            if c & 4 == 0 { 0.0 } else { s[2] },
        ]);
    }
    let t = vec![
        0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6,
        1, 3, 5, 3, 7, 5,
    ];
    (p, t)
}

fn model() -> Vec<u8> {
    let mut b = Builder::default();
    let mut meshes = Vec::new();
    for (name, (p, t)) in [
        ("Chassis plate", grid(100, 0.8)),
        ("Helios Case", boxed([0.06, 0.045, 0.031])),
        ("SHCS 10-32", boxed([0.005, 0.005, 0.02])),
        ("Revision plate", grid(10, 0.3)),
    ] {
        let pos = b.positions(&p);
        let idx = b.indices(&t, p.len());
        meshes.push(json!({ "name": name, "primitives": [{ "attributes": { "POSITION": pos }, "indices": idx }] }));
    }
    let doc = json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [
            { "name": "Test Robot", "children": [1, 2, 3, 4, 5] },
            { "name": "Chassis plate", "mesh": 0 },
            { "name": "Chassis plate", "mesh": 0, "translation": [0.0, 0.2, 0.0] },
            { "name": "Helios Case", "mesh": 1, "translation": [0.4, 0.3, 0.1] },
            { "name": "SHCS 10-32", "mesh": 2 },
            { "name": "Revision plate", "mesh": 3, "translation": [0.0, 0.5, 0.0] },
        ],
        "meshes": meshes,
        "accessors": b.accessors,
        "bufferViews": b.views,
        "buffers": [{ "byteLength": b.bin.len() }],
    });
    glb::write(&Glb {
        json: doc,
        bin: b.bin,
    })
}

fn triangles_of(light: &Glb, mesh_name: &str) -> usize {
    let meshes = light.json["meshes"].as_array().unwrap();
    meshes
        .iter()
        .filter(|m| m["name"] == mesh_name)
        .flat_map(|m| m["primitives"].as_array().unwrap())
        .map(|p| usize::try_from(light.json["accessors"][usize::try_from(p["indices"].as_u64().unwrap()).unwrap()]["count"].as_u64().unwrap()).unwrap() / 3)
        .sum()
}

#[test]
fn a_robot_is_cut_to_its_budget_keeping_its_camera_parts_whole() {
    let full = model();
    let mut seen = Vec::new();
    let light = atlas_step::simplify(&full, 2_000, |p| seen.push(p)).unwrap();
    // Two chassis copies of 20,000, a 12-triangle case, a screw and a 200-triangle plate.
    assert_eq!(light.triangles_in, 2 * 20_000 + 12 + 12 + 200);
    assert!(light.triangles <= 2_000, "{} triangles", light.triangles);
    assert!(
        light.triangles > 200,
        "cut far below the budget: {}",
        light.triangles
    );
    assert_eq!(light.dropped, 1, "the screw is left out");
    assert_eq!(seen.last(), Some(&100));

    let out = glb::read(&light.glb).unwrap();
    assert_eq!(
        triangles_of(&out, "Helios Case"),
        12,
        "a camera part is kept whole"
    );
    assert_eq!(triangles_of(&out, "SHCS 10-32"), 0);
    // Positions and triangles only: no normals, no pictures.
    for m in out.json["meshes"].as_array().unwrap() {
        for p in m["primitives"].as_array().unwrap() {
            assert_eq!(
                p["attributes"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .collect::<Vec<_>>(),
                ["POSITION"]
            );
        }
    }
    assert!(
        out.json["nodes"][4].get("mesh").is_none(),
        "the screw's node has nothing drawn"
    );

    let part = |name: &str| light.parts.iter().find(|p| p.name == name).unwrap();
    let case = part("Helios Case");
    assert!(case.camera);
    for (got, want) in case.min.iter().zip([0.4, 0.3, 0.1]) {
        assert!((got - want).abs() < 1e-6, "{:?}", case.min);
    }
    for (got, want) in case.max.iter().zip([0.46, 0.345, 0.131]) {
        assert!((got - want).abs() < 1e-6, "{:?}", case.max);
    }
    assert!(
        !part("Revision plate").camera,
        "'vision' inside 'Revision' is not a camera"
    );
    let robot = part("Test Robot");
    assert!(
        (robot.max[0] - 0.8).abs() < 1e-6 && (robot.max[1] - 0.5).abs() < 1e-6,
        "{:?}",
        robot.max
    );
    assert_eq!(case.parent, Some(0));
}

#[test]
fn camera_words_start_a_word() {
    for name in [
        "Helios Case",
        "HeliosCase v2",
        "camera mount",
        "Limelight 3",
        "front_cam",
        "PhotonVision bracket",
    ] {
        assert!(
            atlas_step::has_word(name, &atlas_step::CAMERA_WORDS),
            "{name}"
        );
    }
    for name in ["Revision B", "Scam plate", "Chassis", "Ramp"] {
        assert!(
            !atlas_step::has_word(name, &atlas_step::CAMERA_WORDS),
            "{name}"
        );
    }
}

#[test]
fn what_is_not_a_glb_is_refused() {
    assert!(atlas_step::simplify(b"solid nothing", 1_000, |_| {}).is_err());
}

/// Every part gets a material written out: a CAD colour as paint (not glTF's default metal), no colour as bare
/// aluminium, and a part named for a clear plastic as see-through, keeping its tint.
#[test]
fn every_part_has_its_material_written_and_clear_parts_are_see_through() {
    let mut b = Builder::default();
    let mut meshes = Vec::new();
    for (material, (p, t)) in [
        (Some(0), boxed([0.2, 0.2, 0.2])),
        (None, boxed([0.2, 0.2, 0.2])),
        (Some(0), boxed([0.3, 0.3, 0.01])),
        (None, boxed([0.3, 0.3, 0.01])),
    ] {
        let pos = b.positions(&p);
        let idx = b.indices(&t, p.len());
        let mut prim = json!({ "attributes": { "POSITION": pos }, "indices": idx });
        if let Some(m) = material {
            prim["material"] = json!(m);
        }
        meshes.push(json!({ "primitives": [prim] }));
    }
    let doc = json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [
            { "name": "Robot", "children": [1, 2, 3, 4] },
            { "name": "Green Block", "mesh": 0 },
            { "name": "Bracket", "mesh": 1 },
            { "name": "Lexan Hopper Side", "mesh": 2 },
            { "name": "Clear Panel", "mesh": 3 }
        ],
        "materials": [{ "name": "mat_0", "doubleSided": true, "pbrMetallicRoughness": { "baseColorFactor": [0.1, 0.6, 0.2, 1.0] } }],
        "meshes": meshes,
        "accessors": b.accessors,
        "bufferViews": b.views,
        "buffers": [{ "byteLength": b.bin.len() }],
    });
    let light = atlas_step::simplify::simplify(
        &glb::write(&Glb {
            json: doc,
            bin: b.bin,
        }),
        300_000,
        |_| {},
    )
    .unwrap();
    let out = glb::read(&light.glb).unwrap();
    let material = |node: usize| {
        let mesh = out.json["nodes"][node]["mesh"].as_u64().unwrap() as usize;
        let m = out.json["meshes"][mesh]["primitives"][0]["material"]
            .as_u64()
            .expect("a material written") as usize;
        out.json["materials"][m].clone()
    };
    let painted = material(1);
    assert_eq!(
        painted["pbrMetallicRoughness"]["baseColorFactor"],
        json!([0.1, 0.6, 0.2, 1.0])
    );
    assert_eq!(
        painted["pbrMetallicRoughness"]["metallicFactor"],
        json!(0.0)
    );
    assert!(painted.get("alphaMode").is_none());
    let bare = material(2);
    assert_eq!(bare["name"], "bare aluminium");
    assert_eq!(bare["pbrMetallicRoughness"]["metallicFactor"], json!(1.0));
    assert_eq!(bare["pbrMetallicRoughness"]["roughnessFactor"], json!(0.4));
    let lexan = material(3);
    assert_eq!(lexan["alphaMode"], "BLEND");
    assert_eq!(
        lexan["pbrMetallicRoughness"]["baseColorFactor"],
        json!([0.1, 0.6, 0.2, 0.25])
    );
    let clear = material(4);
    assert_eq!(clear["alphaMode"], "BLEND");
    assert_eq!(
        clear["pbrMetallicRoughness"]["baseColorFactor"][3],
        json!(0.25)
    );
    assert!(!atlas_step::simplify::is_clear("Clearance Hole"));
    assert!(atlas_step::simplify::is_clear("Polycarbonate_Top"));
}
