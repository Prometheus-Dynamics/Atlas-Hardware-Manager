//! The robot's own model: a team's robot CAD (a GLB view model), shown wherever Atlas draws the robot in place of
//! its built-in chassis, and the cameras the CAD has (the `cameras.json` a conversion writes beside it).
//!
//! - Kept in the app's data folder (`<data>/robot-model/`): `robot.glb`, `cameras.json` when there is one, and
//!   `model.json` with its name, size and revision. One model at a time; setting another replaces it.
//! - `robot_model.set {path}` takes a GLB from a file (and a `cameras.json` beside it); `robot_model.put
//!   {name, glb_b64, cameras?}` takes one the UI read; `robot_model.get` answers it, the bytes in base64;
//!   `robot_model.clear` goes back to the built-in robot.
//! - The topic `robot_model` says the model's name, size and revision (no bytes): a view that draws the robot
//!   asks again when the revision moves.
//! - Its frame is the robot's: glTF's own axes, +x forward, +y up, -z left, metres, the floor at y = 0 and the
//!   robot's centre over the origin (as Atlas's own robot is drawn).

use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::call::{CallError, CallResult, args};
use crate::core::Core;

/// The topic the model's name and revision are published on.
pub const TOPIC: &str = "robot_model";

/// The largest model kept: a view model of a whole robot is a few megabytes; this bounds a wrong file.
const MAX_BYTES: u64 = 64 << 20;

fn folder(core: &Core) -> Result<PathBuf, CallError> {
    core.dirs()
        .map(|dirs| dirs.data.join("robot-model"))
        .ok_or_else(|| {
            CallError("this build keeps no data folder, so it keeps no robot model".into())
        })
}

/// Whether bytes are a binary glTF (`glTF` and version 2).
fn is_glb(bytes: &[u8]) -> bool {
    bytes.len() >= 12
        && &bytes[..4] == b"glTF"
        && u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) == 2
}

/// What the topic says of the model in `dir`, or null when there is none.
fn summary(dir: &Path) -> Value {
    std::fs::read(dir.join("model.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(|_| dir.join("robot.glb").is_file())
        .unwrap_or(Value::Null)
}

/// Publishes the model kept (at start, and after each change).
pub fn publish(core: &Core) {
    let value = folder(core).map_or(Value::Null, |dir| summary(&dir));
    core.publish(TOPIC, value);
}

fn keep(core: &Core, name: &str, glb: &[u8], cameras: Option<&Value>) -> CallResult {
    if !is_glb(glb) {
        return Err(CallError(format!(
            "`{name}` is not a GLB (a binary glTF 2.0 file)"
        )));
    }
    if glb.len() as u64 > MAX_BYTES {
        return Err(CallError(format!(
            "`{name}` is {} MB; a robot model is kept up to {} MB (simplify it first)",
            glb.len() >> 20,
            MAX_BYTES >> 20
        )));
    }
    let dir = folder(core)?;
    std::fs::create_dir_all(&dir).map_err(|e| CallError(format!("{}: {e}", dir.display())))?;
    let write = |file: &str, bytes: &[u8]| {
        let path = dir.join(file);
        let part = dir.join(format!("{file}.part"));
        std::fs::write(&part, bytes)
            .and_then(|()| std::fs::rename(&part, &path))
            .map_err(|e| CallError(format!("{}: {e}", path.display())))
    };
    let previous = summary(&dir)["revision"].as_u64().unwrap_or(0);
    write("robot.glb", glb)?;
    match cameras {
        Some(cameras) => write("cameras.json", cameras.to_string().as_bytes())?,
        None => {
            let _ = std::fs::remove_file(dir.join("cameras.json"));
        }
    }
    let model = json!({
        "name": name,
        "bytes": glb.len(),
        "cameras": cameras.and_then(|c| c["cameras"].as_array()).map_or(0, Vec::len),
        "revision": previous + 1,
    });
    write("model.json", model.to_string().as_bytes())?;
    core.log()
        .breadcrumb(&format!("robot model set: {name} ({} bytes)", glb.len()));
    publish(core);
    Ok(model)
}

/// Runs a `robot_model.*` call.
///
/// # Errors
///
/// A file that is not a GLB, too large or unreadable, or no data folder.
pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    match name {
        "robot_model.get" => {
            let dir = folder(core)?;
            let model = summary(&dir);
            if model.is_null() {
                return Ok(Value::Null);
            }
            let glb = tokio::fs::read(dir.join("robot.glb"))
                .await
                .map_err(|e| CallError(format!("the robot model: {e}")))?;
            let cameras = tokio::fs::read(dir.join("cameras.json"))
                .await
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .unwrap_or(Value::Null);
            Ok(json!({
                "name": model["name"],
                "revision": model["revision"],
                "glb_b64": base64::engine::general_purpose::STANDARD.encode(glb),
                "cameras": cameras,
            }))
        }
        "robot_model.set" => {
            #[derive(Deserialize)]
            struct Set {
                path: PathBuf,
            }
            let Set { path } = args(name, arguments)?;
            let glb = tokio::fs::read(&path)
                .await
                .map_err(|e| CallError(format!("{}: {e}", path.display())))?;
            let beside = path.with_file_name("cameras.json");
            let cameras = tokio::fs::read(&beside)
                .await
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
            let shown = path
                .parent()
                .and_then(Path::file_name)
                .filter(|_| path.file_stem().is_some_and(|s| s == "robot-view"))
                .or_else(|| path.file_stem())
                .and_then(|s| s.to_str())
                .unwrap_or("robot")
                .to_owned();
            keep(core, &shown, &glb, cameras.as_ref())
        }
        "robot_model.put" => {
            #[derive(Deserialize)]
            struct Put {
                name: String,
                glb_b64: String,
                #[serde(default)]
                cameras: Option<Value>,
            }
            let Put {
                name: shown,
                glb_b64,
                cameras,
            } = args(name, arguments)?;
            let glb = base64::engine::general_purpose::STANDARD
                .decode(glb_b64.as_bytes())
                .map_err(|e| CallError(format!("`{shown}`: {e}")))?;
            keep(core, &shown, &glb, cameras.as_ref())
        }
        "robot_model.clear" => {
            let dir = folder(core)?;
            for file in ["robot.glb", "cameras.json", "model.json"] {
                let _ = std::fs::remove_file(dir.join(file));
            }
            core.log()
                .breadcrumb("robot model cleared: the built-in robot is drawn");
            publish(core);
            Ok(Value::Null)
        }
        _ => Err(CallError(format!("no call named `{name}` in this build"))),
    }
}
