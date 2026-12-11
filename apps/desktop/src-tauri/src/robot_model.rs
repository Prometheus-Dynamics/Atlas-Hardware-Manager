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
//!
//! A team's CAD (STEP, or a GLB too heavy to draw) comes in through an import: `robot_model.import {path?}` (no
//! path: the person chooses the file) runs the converter (`atlas-step`, beside the app) as its own process, so the
//! app never waits on it; its progress is the topic `robot_import`, `robot_model.import_cancel` ends it, and
//! `robot_model.import_get` answers the light model and its parts. The person then says which way is up and
//! forward and which parts are cameras, and `robot_model.import_keep {name, matrix, cameras}` keeps it as the
//! robot model, the model placed in the robot's frame by `matrix`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine as _;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::call::{CallError, CallResult, args};
use crate::core::Core;

/// The topic the model's name and revision are published on.
pub const TOPIC: &str = "robot_model";

/// The largest model kept: a view model of a whole robot is a few megabytes; this bounds a wrong file.
const MAX_BYTES: u64 = 64 << 20;

/// The topic a CAD import's progress is published on.
pub const IMPORT_TOPIC: &str = "robot_import";

/// The import running now: its number and the way to stop it.
static IMPORT: Mutex<Option<(u64, tokio::sync::oneshot::Sender<()>)>> = Mutex::new(None);
static IMPORTS: AtomicU64 = AtomicU64::new(0);

/// A converter a test put in place of `atlas-step` for this process (`sim.converter`): one that stands still while it
/// works, so a cancel is tested on a conversion that is surely running.
static STAND_IN: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Puts `path` in place of the converter for this process; `None` puts the converter back.
#[cfg(feature = "sim")]
pub(crate) fn stand_in_converter(path: Option<PathBuf>) {
    *STAND_IN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = path;
}

/// The converter: a test's stand-in, else `ATLAS_STEP` when set, else `atlas-step` beside the app.
fn converter() -> Option<PathBuf> {
    let stand_in = STAND_IN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let named = std::env::var_os("ATLAS_STEP")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let beside = std::env::current_exe().ok().and_then(|exe| {
        Some(exe.parent()?.join(if cfg!(windows) {
            "atlas-step.exe"
        } else {
            "atlas-step"
        }))
    });
    stand_in.or(named).or(beside).filter(|p| p.is_file())
}

fn stop_import() {
    if let Some((_, stop)) = IMPORT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
    {
        let _ = stop.send(());
    }
}

/// Runs the converter on `path` into `dir`, publishing how far it is, until it ends or is stopped.
async fn run_import(
    core: Core,
    job: u64,
    path: PathBuf,
    dir: PathBuf,
    shown: String,
    mut stop: tokio::sync::oneshot::Receiver<()>,
    exe: PathBuf,
) {
    use tokio::io::AsyncBufReadExt as _;
    let say = |state: &str, more: Value| {
        let mut v = json!({ "job": job, "state": state, "name": shown });
        if let (Some(v), Some(more)) = (v.as_object_mut(), more.as_object()) {
            v.extend(more.clone());
        }
        core.publish(IMPORT_TOPIC, v);
    };
    let child = tokio::process::Command::new(&exe)
        .arg("convert")
        .arg(&path)
        .arg(&dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(e) => {
            return say(
                "failed",
                json!({ "error": format!("the converter did not start: {e}") }),
            );
        }
    };
    let Some(out) = child.stdout.take() else {
        return say("failed", json!({ "error": "the converter gave no output" }));
    };
    let mut lines = tokio::io::BufReader::new(out).lines();
    let mut ended: Option<Value> = None;
    loop {
        tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) => {
                    let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                    if let Some(done) = v.get("done") {
                        ended = Some(json!({ "state": "ready", "done": done }));
                    } else if let Some(error) = v.get("error") {
                        ended = Some(json!({ "state": "failed", "error": error }));
                    } else {
                        say("running", json!({ "step": v["step"], "percent": v["percent"] }));
                    }
                }
                _ => break,
            },
            _ = &mut stop => {
                let _ = child.kill().await;
                core.log().breadcrumb(&format!("robot CAD import stopped: {shown}"));
                return say("cancelled", json!({}));
            }
        }
    }
    let status = child.wait().await;
    let mine = IMPORT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .is_some_and(|(j, _)| *j == job);
    if mine {
        *IMPORT
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }
    match ended {
        Some(end) if end["state"] == "ready" => {
            core.log()
                .breadcrumb(&format!("robot CAD import ready: {shown} {}", end["done"]));
            say("ready", end["done"].clone());
        }
        Some(end) => {
            core.log()
                .failed_call("robot_model.import", &shown, &end["error"].to_string());
            say("failed", json!({ "error": end["error"] }));
        }
        None => say(
            "failed",
            json!({ "error": format!("the converter ended without a result ({})", status.map_or_else(|e| e.to_string(), |s| s.to_string())) }),
        ),
    }
}

/// A GLB with its scene placed by `matrix` (column-major): one new root node holding the scene's roots.
fn placed(glb: &[u8], matrix: &[f64; 16], name: &str) -> Result<Vec<u8>, CallError> {
    let bad = || CallError("the converted model is not a GLB".into());
    if !is_glb(glb) || glb.len() < 20 {
        return Err(bad());
    }
    let len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
    let text = glb.get(20..20 + len).ok_or_else(bad)?;
    let rest = &glb[20 + len..];
    let mut doc: Value = serde_json::from_slice(text).map_err(|_| bad())?;
    let nodes = doc["nodes"].as_array().map_or(0, Vec::len);
    let scene = doc["scene"].as_u64().unwrap_or(0) as usize;
    let roots = doc["scenes"][scene]["nodes"].clone();
    doc["nodes"]
        .as_array_mut()
        .ok_or_else(bad)?
        .push(json!({ "name": name, "matrix": matrix, "children": roots }));
    doc["scenes"][scene]["nodes"] = json!([nodes]);
    let mut text = serde_json::to_vec(&doc).map_err(|_| bad())?;
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }
    let total = 20 + text.len() + rest.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&u32::try_from(total).map_err(|_| bad())?.to_le_bytes());
    out.extend_from_slice(&u32::try_from(text.len()).map_err(|_| bad())?.to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(rest);
    Ok(out)
}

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
        "robot_model.import" => {
            #[derive(Deserialize)]
            struct Import {
                #[serde(default)]
                path: Option<PathBuf>,
            }
            let Import { path } = if arguments.is_null() {
                Import { path: None }
            } else {
                args(name, arguments)?
            };
            let path = match path {
                Some(path) => path,
                None => {
                    let Some(picker) = core.boards().picker() else {
                        return Err(CallError("no file picker in this build".into()));
                    };
                    let chosen = tokio::task::spawn_blocking(move || {
                        picker.pick("Choose your robot's CAD", &["step", "stp", "glb"])
                    })
                    .await
                    .map_err(|e| CallError(format!("file dialog task failed: {e}")))?;
                    let Some(path) = chosen else {
                        return Ok(json!({ "chosen": false }));
                    };
                    path
                }
            };
            let Some(exe) = converter() else {
                return Err(CallError(
                    "this build has no CAD converter (atlas-step) beside the app".into(),
                ));
            };
            let shown = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("robot")
                .to_owned();
            let dir = folder(core)?.join("import");
            stop_import();
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir)
                .map_err(|e| CallError(format!("{}: {e}", dir.display())))?;
            let job = IMPORTS.fetch_add(1, Ordering::Relaxed) + 1;
            let (tx, rx) = tokio::sync::oneshot::channel();
            *IMPORT
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((job, tx));
            core.log()
                .breadcrumb(&format!("robot CAD import: {}", path.display()));
            core.publish(IMPORT_TOPIC, json!({ "job": job, "state": "running", "name": shown, "step": "start", "percent": 0 }));
            tokio::spawn(run_import(
                core.clone(),
                job,
                path,
                dir,
                shown.clone(),
                rx,
                exe,
            ));
            Ok(json!({ "chosen": true, "job": job, "name": shown }))
        }
        "robot_model.import_cancel" => {
            stop_import();
            Ok(Value::Null)
        }
        "robot_model.import_get" => {
            let dir = folder(core)?.join("import");
            let glb = tokio::fs::read(dir.join("robot-view.glb"))
                .await
                .map_err(|_| CallError("no converted robot is waiting".into()))?;
            let parts = tokio::fs::read(dir.join("parts.json"))
                .await
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .unwrap_or_else(|| json!([]));
            Ok(
                json!({ "glb_b64": base64::engine::general_purpose::STANDARD.encode(glb), "parts": parts }),
            )
        }
        "robot_model.import_keep" => {
            #[derive(Deserialize)]
            struct Keep {
                name: String,
                matrix: [f64; 16],
                #[serde(default)]
                cameras: Vec<Value>,
            }
            let Keep {
                name: shown,
                matrix,
                cameras,
            } = args(name, arguments)?;
            if matrix.iter().any(|v| !v.is_finite()) {
                return Err(CallError(
                    "the robot frame has a number that is not finite".into(),
                ));
            }
            let dir = folder(core)?.join("import");
            let glb = tokio::fs::read(dir.join("robot-view.glb"))
                .await
                .map_err(|_| CallError("no converted robot is waiting".into()))?;
            let glb = placed(&glb, &matrix, &shown)?;
            let model = keep(
                core,
                &shown,
                &glb,
                Some(&json!({ "robot": shown, "cameras": cameras })),
            )?;
            let _ = std::fs::remove_dir_all(&dir);
            core.publish(IMPORT_TOPIC, Value::Null);
            Ok(model)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn glb(doc: &Value, bin: &[u8]) -> Vec<u8> {
        let mut text = serde_json::to_vec(doc).unwrap();
        while !text.len().is_multiple_of(4) {
            text.push(b' ');
        }
        let total = 20 + text.len() + 8 + bin.len();
        let mut out = b"glTF".to_vec();
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&u32::try_from(total).unwrap().to_le_bytes());
        out.extend_from_slice(&u32::try_from(text.len()).unwrap().to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&text);
        out.extend_from_slice(&u32::try_from(bin.len()).unwrap().to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(bin);
        out
    }

    #[test]
    fn a_converted_model_is_placed_in_the_robot_frame_under_one_new_root() {
        let doc = json!({ "asset": { "version": "2.0" }, "scene": 0, "scenes": [{ "nodes": [0, 1] }], "nodes": [{ "name": "a" }, { "name": "b" }] });
        let matrix = [
            1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.1, 0.0, 1.0,
        ];
        let out = placed(&glb(&doc, &[1, 2, 3, 4]), &matrix, "Test Robot").unwrap();
        assert!(is_glb(&out));
        let len = u32::from_le_bytes(out[12..16].try_into().unwrap()) as usize;
        let back: Value = serde_json::from_slice(&out[20..20 + len]).unwrap();
        assert_eq!(back["scenes"][0]["nodes"], json!([2]));
        assert_eq!(back["nodes"][2]["name"], "Test Robot");
        assert_eq!(back["nodes"][2]["children"], json!([0, 1]));
        assert_eq!(back["nodes"][2]["matrix"], json!(matrix));
        // The binary chunk is carried over as it was, and the file's length says so.
        assert_eq!(&out[out.len() - 4..], &[1, 2, 3, 4]);
        assert_eq!(
            u32::from_le_bytes(out[8..12].try_into().unwrap()) as usize,
            out.len()
        );
        assert!(placed(b"not a model", &matrix, "x").is_err());
    }
}
