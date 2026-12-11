//! `atlas-step convert <file> <folder>`: a robot's CAD (STEP, or a GLB too heavy to draw) made light. Writes
//! `<folder>/robot-view.glb` and `<folder>/parts.json`, and says how far it is, one JSON line at a time on stdout:
//! `{"step":"read","percent":40}`, then `{"done":{...}}`, or `{"error":"..."}` and exit status 1.
//! The app runs it as its own process: the app never waits on it, and cancelling is ending it.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::json;

fn say(line: &serde_json::Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn run(input: &Path, folder: &Path) -> Result<serde_json::Value, String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let is_glb = input
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("glb"));
    let full: Vec<u8> = if is_glb {
        std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?
    } else {
        let full = folder.join("full.glb.part");
        let mut last = (String::new(), -1);
        atlas_step::step_to_glb(input, &full, &mut |step, percent| {
            if (step.to_string(), percent) != last {
                last = (step.to_string(), percent);
                say(&json!({ "step": step, "percent": percent }));
            }
        })?;
        let bytes = std::fs::read(&full).map_err(|e| format!("{}: {e}", full.display()))?;
        let _ = std::fs::remove_file(&full);
        bytes
    };
    let mut last = -1;
    let light = atlas_step::simplify(&full, atlas_step::BUDGET, |percent| {
        if percent != last {
            last = percent;
            say(&json!({ "step": "simplify", "percent": percent }));
        }
    })?;
    let write = |name: &str, bytes: &[u8]| -> Result<(), String> {
        let part = folder.join(format!("{name}.part"));
        std::fs::write(&part, bytes).map_err(|e| format!("{}: {e}", part.display()))?;
        std::fs::rename(&part, folder.join(name)).map_err(|e| format!("{name}: {e}"))
    };
    write(
        "parts.json",
        &serde_json::to_vec(&light.parts).map_err(|e| e.to_string())?,
    )?;
    write("robot-view.glb", &light.glb)?;
    Ok(json!({
        "bytes": light.glb.len(),
        "triangles_in": light.triangles_in,
        "triangles": light.triangles,
        "parts": light.parts.len(),
        "dropped": light.dropped,
        "cameras": light.parts.iter().filter(|p| p.camera).count(),
    }))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("convert") if args.len() == 4 => {
            match run(Path::new(&args[2]), &PathBuf::from(&args[3])) {
                Ok(done) => say(&json!({ "done": done })),
                Err(error) => {
                    say(&json!({ "error": error }));
                    std::process::exit(1);
                }
            }
        }
        Some("reads-step") => say(&json!({ "reads_step": atlas_step::READS_STEP })),
        _ => {
            eprintln!(
                "usage: atlas-step convert <file.step|file.glb> <folder>\n       atlas-step reads-step"
            );
            std::process::exit(2);
        }
    }
}
