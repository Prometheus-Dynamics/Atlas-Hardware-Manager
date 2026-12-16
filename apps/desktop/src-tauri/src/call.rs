//! The one way the UI asks for anything.
//!
//! A call has a name and JSON arguments and answers with JSON. Every call is async and none
//! waits on a device: a call that starts work on a device starts a job or a background read and
//! returns, and the result arrives as a topic ([`crate::view`]). Every failed call is written to
//! the app's log with what was asked (see [`redacted`]).
//!
//! The shell's calls are here. Each page adds its own in its module and its arm in [`route`].

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::core::Core;
use crate::settings::Settings;

/// Why a call failed, in words a person can read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallError(pub String);

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CallError {}

impl From<String> for CallError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<&str> for CallError {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

pub type CallResult = Result<Value, CallError>;

/// Reads a call's arguments into a type, naming the call when they do not fit.
pub fn args<T: DeserializeOwned>(name: &str, args: Value) -> Result<T, CallError> {
    serde_json::from_value(args).map_err(|error| CallError(format!("{name}: {error}")))
}

/// Runs one call and logs it when it fails.
pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    let asked = if name == "sim_cam.push_frame" {
        "[frame payload]".to_owned()
    } else if arguments.is_null() {
        String::new()
    } else if arguments.as_object().is_some_and(|m| m.is_empty()) {
        "{}".to_owned()
    } else {
        redacted(&arguments)
    };
    let result = route(core, name, arguments).await;
    if let Err(error) = &result {
        core.log().failed_call(name, &asked, &error.0);
    }
    result
}

async fn route(core: &Core, name: &str, arguments: Value) -> CallResult {
    match name {
        "snapshot" => Ok(json!({
            "version": crate::VERSION,
            "mode": core.mode().word(),
            "topics": core.topics(),
        })),
        "scan.pause" => {
            core.log().breadcrumb("scan paused");
            core.pause_scan();
            Ok(Value::Null)
        }
        "scan.resume" => {
            core.log().breadcrumb("scan resumed");
            core.resume_scan();
            Ok(Value::Null)
        }
        "scan.now" => {
            core.log().breadcrumb("scan requested now");
            core.scan_now();
            Ok(Value::Null)
        }
        "window.open_terminal" => {
            #[derive(serde::Deserialize)]
            struct OpenTerm {
                id: String,
                #[serde(default)]
                title: Option<String>,
            }
            let OpenTerm { id, title } = args(name, arguments)?;
            let safe: String = id
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect();
            let label = format!("term-{safe}");
            let title = title.unwrap_or_else(|| format!("Atlas Terminal — {id}"));
            let encoded = id
                .replace('%', "%25")
                .replace(':', "%3A")
                .replace('/', "%2F")
                .replace(' ', "%20");
            let hash = format!("#/terminal/{encoded}");
            let opened = core
                .window_launcher()
                .open_window(&label, &title, &hash)
                .map_err(CallError)?;
            Ok(json!({ "opened": opened, "fallback": !opened, "hash": hash }))
        }
        "window.open_stream" => {
            #[derive(serde::Deserialize)]
            struct OpenStream {
                id: String,
                #[serde(default)]
                cam: Option<String>,
                #[serde(default)]
                title: Option<String>,
            }
            let OpenStream { id, cam, title } = args(name, arguments)?;
            let safe: String = format!("{}-{}", id, cam.as_deref().unwrap_or("cam0"))
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect();
            let label = format!("stream-{safe}");
            let title = title.unwrap_or_else(|| format!("Atlas Live Stream — {id}"));
            let enc = |s: &str| {
                s.replace('%', "%25")
                    .replace(':', "%3A")
                    .replace('/', "%2F")
                    .replace(' ', "%20")
                    .replace('?', "%3F")
                    .replace('&', "%26")
                    .replace('=', "%3D")
            };
            let hash = match cam.filter(|c| !c.is_empty()) {
                Some(c) => format!("#/stream/{}/{}", enc(&id), enc(&c)),
                None => format!("#/stream/{}", enc(&id)),
            };
            let opened = core
                .window_launcher()
                .open_window(&label, &title, &hash)
                .map_err(CallError)?;
            Ok(json!({ "opened": opened, "fallback": !opened, "hash": hash }))
        }
        "window.open_dashboard" => {
            #[derive(serde::Deserialize, Default)]
            struct OpenDash {
                #[serde(default)]
                page: Option<String>,
                #[serde(default)]
                title: Option<String>,
            }
            let OpenDash { page, title } = if arguments.is_null() {
                OpenDash::default()
            } else {
                args(name, arguments)?
            };
            let title = title.unwrap_or_else(|| "Atlas Telemetry Grid".to_owned());
            let hash = match page.filter(|p| !p.trim().is_empty()) {
                Some(p) => {
                    let enc = p
                        .replace('%', "%25")
                        .replace(' ', "%20")
                        .replace('#', "%23")
                        .replace('&', "%26");
                    format!("#/dashboard-win?page={enc}")
                }
                None => "#/dashboard-win".to_owned(),
            };
            let opened = core
                .window_launcher()
                .open_window("dashboard-popout", &title, &hash)
                .map_err(CallError)?;
            Ok(json!({ "opened": opened, "fallback": !opened, "hash": hash }))
        }
        "settings.set" => {
            let settings: Settings = args(name, arguments)?;
            core.log().breadcrumb("settings changed");
            let saved = core.set_settings(settings).await?;
            serde_json::to_value(saved).map_err(|error| CallError(error.to_string()))
        }
        "log.ui_error" => {
            #[derive(serde::Deserialize)]
            struct UiError {
                place: String,
                message: String,
            }
            let UiError { place, message } = args(name, arguments)?;
            core.log().ui_error(&place, &message);
            Ok(Value::Null)
        }
        // The UI says its first frame is drawn. Written once, as a number to compare builds by.
        "log.first_paint" => {
            core.log().breadcrumb(&format!(
                "first paint {} ms after the process started",
                crate::started().elapsed().as_millis()
            ));
            Ok(Value::Null)
        }
        "log.breadcrumb" => {
            #[derive(serde::Deserialize)]
            struct Breadcrumb {
                message: String,
            }
            let Breadcrumb { message } = args(name, arguments)?;
            core.log().breadcrumb(&message);
            Ok(Value::Null)
        }
        "device.forget" => {
            #[derive(serde::Deserialize)]
            struct ForgetArgs {
                id: String,
            }
            let ForgetArgs { id } = args(name, arguments)?;
            let key = atlas_types::DeviceKey::parse(&id)
                .ok_or_else(|| CallError(format!("`{id}` is not a device key")))?;
            let removed = core.change_inventory(|inventory, _| {
                if let Some(record) = inventory.get(&key)
                    && record.presence == atlas_inventory::Presence::Online
                {
                    return Err(CallError("only offline devices can be forgotten".into()));
                }
                Ok(inventory.forget(&key).is_some())
            })?;
            core.log().breadcrumb(&format!("forgot device {id}"));
            Ok(json!({ "id": id, "forgotten": removed }))
        }
        // Every offline record goes, the ones the list folds away as well (an unplugged boot
        // ROM, a second record of one board): those have no row and so no Forget of their own.
        // A record placed in a robot stays: it belongs to the robot's page. A board that is
        // really there comes back at its next sighting.
        "device.forget_offline" => {
            let forgotten = core.change_inventory(|inventory, _| {
                let keys: Vec<atlas_types::DeviceKey> = inventory
                    .all()
                    .into_iter()
                    .filter(|record| {
                        record.presence != atlas_inventory::Presence::Online
                            && record.robot.is_none()
                    })
                    .map(|record| record.key.clone())
                    .collect();
                for key in &keys {
                    inventory.forget(key);
                }
                keys.into_iter()
                    .map(|key| key.to_string())
                    .collect::<Vec<_>>()
            });
            core.log()
                .breadcrumb(&format!("forgot {} offline devices", forgotten.len()));
            Ok(json!({ "forgotten": forgotten }))
        }
        "camera.snapshot.save" => crate::board::save_snapshot(core, arguments).await,
        "file.save_text" => {
            #[derive(serde::Deserialize)]
            struct SaveTextArgs {
                #[serde(default)]
                title: Option<String>,
                suggested_name: String,
                #[serde(default)]
                extensions: Vec<String>,
                content: String,
            }
            let req: SaveTextArgs = args(name, arguments)?;
            let Some(picker) = core.boards().picker().filter(|p| p.has_native_dialog()) else {
                return Err(CallError(
                    "native file dialog is unavailable in this environment".into(),
                ));
            };
            let title = req
                .title
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| "Save File".into());
            let suggested = req.suggested_name;
            let exts = req.extensions;
            let chosen = tokio::task::spawn_blocking(move || {
                let ext_refs: Vec<&str> = exts
                    .iter()
                    .map(|s| s.trim().trim_start_matches('.'))
                    .filter(|s| !s.is_empty())
                    .collect();
                picker.pick_save(&title, &suggested, &ext_refs)
            })
            .await
            .map_err(|e| CallError(format!("file dialog task failed: {e}")))?;
            let Some(path) = chosen else {
                return Ok(json!({ "saved": false }));
            };
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                let _ = tokio::fs::create_dir_all(parent).await;
            }
            tokio::fs::write(&path, req.content.as_bytes())
                .await
                .map_err(|e| CallError(format!("could not write {}: {e}", path.display())))?;
            let full = path.display().to_string();
            let display_path = std::env::var("HOME")
                .ok()
                .and_then(|h| full.strip_prefix(&h).map(|rest| format!("~{rest}")))
                .unwrap_or_else(|| full.clone());
            core.log().breadcrumb(&format!("saved file {display_path}"));
            Ok(json!({
                "saved": true,
                "path": full,
                "display_path": display_path,
                "bytes": req.content.len(),
            }))
        }
        "file.open_text" => {
            #[derive(serde::Deserialize, Default)]
            struct OpenTextArgs {
                #[serde(default)]
                title: Option<String>,
                #[serde(default)]
                extensions: Vec<String>,
            }
            let req: OpenTextArgs = if arguments.is_null() {
                OpenTextArgs::default()
            } else {
                args(name, arguments)?
            };
            // Any picker opens: the window's is the system dialog, the UI bridge's answers with the file the
            // simulated world queued (`sim.pick_calibration`), or with none.
            let Some(picker) = core.boards().picker() else {
                return Err(CallError("no file picker in this build".into()));
            };
            let title = req
                .title
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| "Open File".into());
            let exts = req.extensions;
            let chosen = tokio::task::spawn_blocking(move || {
                let ext_refs: Vec<&str> = exts
                    .iter()
                    .map(|s| s.trim().trim_start_matches('.'))
                    .filter(|s| !s.is_empty())
                    .collect();
                picker.pick(&title, &ext_refs)
            })
            .await
            .map_err(|e| CallError(format!("file dialog task failed: {e}")))?;
            let Some(path) = chosen else {
                return Ok(json!({ "opened": false }));
            };
            let content = tokio::fs::read_to_string(&path)
                .await
                .map_err(|e| CallError(format!("could not read {}: {e}", path.display())))?;
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_owned();
            Ok(json!({
                "opened": true,
                "name": file_name,
                "path": path.display().to_string(),
                "content": content,
            }))
        }
        _ if name.starts_with("local_server.") => {
            crate::local_server::call(core, name, arguments).await
        }
        _ if name.starts_with("trust.") => crate::trust::call(core, name, arguments).await,
        _ if name.starts_with("update.") => crate::update::call(core, name, arguments).await,
        _ if name.starts_with("support.") => crate::support::call(core, name, arguments).await,
        _ if name.starts_with("robot.") => crate::robot::call(core, name, arguments).await,
        _ if name.starts_with("robot_model.") => {
            crate::robot_model::call(core, name, arguments).await
        }
        _ if name.starts_with("controller.") => {
            crate::controller::call(core, name, arguments).await
        }
        _ if name.starts_with("board.addon.") => crate::addons::call(core, name, arguments).await,
        "board.diagnostics.capture" => crate::diagnostics::capture(core, arguments).await,
        _ if name.starts_with("board.") => crate::board::call(core, name, arguments).await,
        _ if name.starts_with("esp.") => crate::esp::call(core, name, arguments).await,
        _ if name.starts_with("device_ports.") => crate::mcu::call(core, name, arguments),
        _ if name.starts_with("usb_gateway.") => {
            crate::mcu::call_gateway(core, name, arguments).await
        }
        _ if name.starts_with("flash.") || name.starts_with("disk.") => {
            crate::flash::call(core, name, arguments).await
        }
        _ if name.starts_with("sim_cam.") => crate::sim_cam::call(core, name, arguments).await,
        #[cfg(feature = "sim")]
        _ if name.starts_with("sim.") => crate::sim::call(core, name, arguments).await,
        _ => Err(CallError(format!("no call named `{name}` in this build"))),
    }
}

/// The arguments as they are written to the log: a value under a key that names a secret is
/// replaced, at any depth. Calls never take a secret under another name.
#[must_use]
pub fn redacted(arguments: &Value) -> String {
    fn strip(value: &Value) -> Value {
        match value {
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, value)| {
                        let lower = key.to_ascii_lowercase();
                        let secret = ["password", "secret", "token", "private", "passphrase"]
                            .iter()
                            .any(|word| lower.contains(word));
                        (
                            key.clone(),
                            if secret {
                                Value::String("[redacted]".into())
                            } else {
                                strip(value)
                            },
                        )
                    })
                    .collect(),
            ),
            Value::Array(items) => Value::Array(items.iter().map(strip).collect()),
            Value::String(s) if s.len() > 4096 => Value::String(format!("[{} bytes]", s.len())),
            other => other.clone(),
        }
    }
    match arguments {
        Value::Null => String::new(),
        Value::Object(map) if map.is_empty() => "{}".to_owned(),
        other => strip(other).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_never_written_to_the_log_at_any_depth() {
        let asked = redacted(&json!({
            "device": "a:b",
            "password": "hunter2",
            "nested": [{ "apiToken": "abc", "name": "x" }],
        }));
        assert!(
            !asked.contains("hunter2") && !asked.contains("abc"),
            "{asked}"
        );
        assert!(
            asked.contains("a:b") && asked.contains("\"name\":\"x\""),
            "{asked}"
        );
        assert_eq!(redacted(&Value::Null), "");
    }
}
