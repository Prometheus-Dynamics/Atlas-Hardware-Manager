//! Reading the made-up robot's STEP (apps/desktop/e2e/fixtures/test-robot/make-step.py) where this build reads
//! STEP: every part named as the CAD named it, at its place in metres, the camera cases found by name and the
//! screws left out.
#![cfg(occt)]

use std::path::Path;

#[test]
fn the_test_robots_step_is_read_with_its_parts_in_place() {
    let step = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../apps/desktop/e2e/fixtures/test-robot/test-robot.step");
    let dir = std::env::temp_dir().join(format!("atlas-step-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let full = dir.join("full.glb");
    let mut steps = Vec::new();
    atlas_step::step_to_glb(&step, &full, &mut |s, _| {
        if steps.last().is_none_or(|l: &String| l != s) {
            steps.push(s.to_string());
        }
    })
    .unwrap();
    assert_eq!(steps.first().map(String::as_str), Some("read"));
    let light =
        atlas_step::simplify(&std::fs::read(&full).unwrap(), atlas_step::BUDGET, |_| {}).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let names: Vec<&str> = light.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Test Robot",
            "Chassis",
            "Helios Case",
            "Case Shell",
            "Helios Case",
            "Case Shell",
            "SHCS 10-32",
            "SHCS 10-32"
        ]
    );
    let close = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
    assert!(
        close(light.parts[0].min, [-0.4, 0.0, -0.35])
            && close(light.parts[0].max, [0.4, 0.245, 0.35])
    );
    assert!(
        close(light.parts[2].min, [0.369, 0.2, -0.03])
            && close(light.parts[2].max, [0.4, 0.245, 0.03])
    );
    assert!(
        close(light.parts[4].min, [-0.03, 0.08, -0.35])
            && close(light.parts[4].max, [0.03, 0.125, -0.319])
    );
    assert!(light.parts[2].camera && light.parts[4].camera && !light.parts[1].camera);
    // A light robot: everything kept whole.
    assert_eq!(light.dropped, 0);
}
