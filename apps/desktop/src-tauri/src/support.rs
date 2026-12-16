//! The app's own log, and the support bundle.
//!
//! The bundle is one text file on this computer, made when the person asks: the app's version
//! and settings, what it knows of each device (no key material: the inventory holds none), its
//! jobs, and the app's log files. It is plain text so the person can read all of it before
//! sending it anywhere; Atlas sends it nowhere.

use std::fmt::Write as _;
use std::path::PathBuf;

use serde::Serialize;
use serde_json::Value;

use crate::call::{CallError, CallResult};
use crate::core::{Core, now_ms};

/// One part of a bundle, and how much of the file it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Part {
    pub name: String,
    pub bytes: usize,
}

/// A bundle that was made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Bundle {
    pub path: String,
    pub bytes: usize,
    pub parts: Vec<Part>,
}

/// What the Settings page says about the log and about sizes.
#[derive(Serialize)]
struct Info {
    /// The current log file, when the app has one.
    log_path: Option<String>,
    /// The size of every log file together.
    log_bytes: u64,
    /// The size of this program's own file.
    app_bytes: Option<u64>,
}

fn info(core: &Core) -> Info {
    Info {
        log_path: core.log().path().map(|path| path.display().to_string()),
        log_bytes: core
            .log()
            .files()
            .iter()
            .filter_map(|file| std::fs::metadata(file).ok())
            .map(|meta| meta.len())
            .sum(),
        app_bytes: std::env::current_exe()
            .ok()
            .and_then(|exe| std::fs::metadata(exe).ok())
            .map(|meta| meta.len()),
    }
}

/// The bundle's text and its parts.
#[must_use]
pub fn compose(core: &Core) -> (String, Vec<Part>) {
    let mut text = String::new();
    let mut parts = Vec::new();
    let mut part = |text: &mut String, name: &str, body: String| {
        let _ = writeln!(text, "===== {name} =====");
        text.push_str(body.trim_end());
        text.push_str("\n\n");
        parts.push(Part {
            name: name.to_owned(),
            bytes: body.len(),
        });
    };
    part(
        &mut text,
        "Atlas",
        format!(
            "version {}\ndevices {}\nmade at {} (ms since 1970)\n",
            crate::VERSION,
            core.mode().word(),
            now_ms()
        ),
    );
    let pretty = |value: &Value| serde_json::to_string_pretty(value).unwrap_or_default();
    let topics = core.topics();
    for (name, topic) in [
        ("Settings", "settings"),
        ("Devices and recent events", "inventory"),
        ("Scan", "scan"),
        ("Jobs", "jobs"),
    ] {
        part(
            &mut text,
            name,
            topics.get(topic).map(pretty).unwrap_or_default(),
        );
    }
    core.log().flush();
    for file in core.log().files() {
        let name = file
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let body = std::fs::read(&file)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_else(|error| format!("could not be read: {error}\n"));
        part(&mut text, &format!("App log: {name}"), body);
    }
    (text, parts)
}

fn make(core: &Core) -> Result<Bundle, String> {
    let dir: PathBuf = core
        .dirs()
        .map(|dirs| dirs.state.join("support"))
        .ok_or("Atlas has nowhere to write a file on this computer.")?;
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let (text, parts) = compose(core);
    let path = dir.join(format!("atlas-support-{}.txt", now_ms()));
    std::fs::write(&path, &text)
        .map_err(|error| format!("the bundle could not be written: {error}"))?;
    Ok(Bundle {
        path: path.display().to_string(),
        bytes: text.len(),
        parts,
    })
}

/// One parsed line from Atlas's own log file.
#[derive(Serialize)]
struct LogEntry {
    ts_ms: Option<u64>,
    kind: String,
    text: String,
}

#[derive(Serialize)]
struct LogsAnswer {
    path: Option<String>,
    total_lines: usize,
    lines: Vec<LogEntry>,
}

fn read_logs(core: &Core, limit: usize) -> LogsAnswer {
    core.log().flush();
    let files = core.log().files();
    let path = core.log().path().map(|p| p.display().to_string());
    let mut raw_lines = Vec::new();
    for file in files.into_iter().rev() {
        if let Ok(bytes) = std::fs::read(&file) {
            let text = String::from_utf8_lossy(&bytes);
            for line in text.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    raw_lines.push(trimmed.to_owned());
                }
            }
        }
    }
    let total_lines = raw_lines.len();
    let cap = limit.clamp(20, 2000);
    let tail = raw_lines
        .into_iter()
        .rev()
        .take(cap)
        .map(|line| {
            let mut parts = line.splitn(3, ' ');
            let first = parts.next().unwrap_or("");
            if let Ok(ts) = first.parse::<u64>() {
                let kind = parts.next().unwrap_or("INFO").to_owned();
                let rest = parts.next().unwrap_or("").trim().to_owned();
                LogEntry {
                    ts_ms: Some(ts),
                    kind,
                    text: rest,
                }
            } else {
                LogEntry {
                    ts_ms: None,
                    kind: "INFO".to_owned(),
                    text: line,
                }
            }
        })
        .collect();
    LogsAnswer {
        path,
        total_lines,
        lines: tail,
    }
}

/// A diagnostics ZIP archive created on disk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiagnosticsArchive {
    pub path: String,
    pub bytes: usize,
    pub files: Vec<Part>,
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Builds a valid uncompressed (Method 0 / Stored) ZIP archive from `(name, data)` entries.
/// Zero external crate dependencies; readable by `unzip`, Finder, Explorer, and Python `zipfile`.
#[must_use]
pub fn build_stored_zip(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let name_len = u16::try_from(name_bytes.len()).unwrap_or(u16::MAX);
        let data_len = u32::try_from(data.len()).unwrap_or(u32::MAX);
        let local_offset = u32::try_from(out.len()).unwrap_or(u32::MAX);
        let crc = crc32_ieee(data);

        // Local file header (30 bytes + name + data)
        out.extend_from_slice(&0x0403_4B50_u32.to_le_bytes());
        out.extend_from_slice(&20_u16.to_le_bytes()); // version needed: 2.0
        out.extend_from_slice(&0x0800_u16.to_le_bytes()); // UTF-8 filename flag
        out.extend_from_slice(&0_u16.to_le_bytes()); // method 0: stored
        out.extend_from_slice(&0_u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0_u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&data_len.to_le_bytes());
        out.extend_from_slice(&data_len.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes()); // extra len
        out.extend_from_slice(&name_bytes[..usize::from(name_len)]);
        out.extend_from_slice(data);

        // Central directory header (46 bytes + name)
        central.extend_from_slice(&0x0201_4B50_u32.to_le_bytes());
        central.extend_from_slice(&20_u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20_u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0x0800_u16.to_le_bytes()); // UTF-8 filename flag
        central.extend_from_slice(&0_u16.to_le_bytes()); // method 0: stored
        central.extend_from_slice(&0_u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0_u16.to_le_bytes()); // mod date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&data_len.to_le_bytes());
        central.extend_from_slice(&data_len.to_le_bytes());
        central.extend_from_slice(&name_len.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0_u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0_u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0_u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0_u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(&name_bytes[..usize::from(name_len)]);
    }

    let central_offset = u32::try_from(out.len()).unwrap_or(u32::MAX);
    let central_size = u32::try_from(central.len()).unwrap_or(u32::MAX);
    let count = u16::try_from(entries.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&central);

    // End of central directory record (22 bytes)
    out.extend_from_slice(&0x0605_4B50_u32.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes()); // disk number
    out.extend_from_slice(&0_u16.to_le_bytes()); // central dir start disk
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes()); // zip comment len
    out
}

#[derive(Clone, Debug)]
struct DiagnosticsOptions {
    board_id: Option<String>,
    include_atlas_logs: bool,
    include_device_logs: bool,
    include_pipelines: bool,
    include_calibration: bool,
    include_orion_state: bool,
    include_hardware: bool,
    pipelines_json: Option<Value>,
    calibration_json: Option<Value>,
}

/// A board id as a file name's part: letters, digits and `-` kept, the rest `_`.
pub(crate) fn sanitize_name(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn export_diagnostics(
    core: &Core,
    opts: &DiagnosticsOptions,
) -> Result<DiagnosticsArchive, String> {
    let dir: PathBuf = core
        .dirs()
        .map(|dirs| dirs.state.join("support"))
        .ok_or("Atlas has nowhere to write a file on this computer.")?;
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;

    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let pretty = |value: &Value| {
        serde_json::to_string_pretty(value)
            .unwrap_or_else(|_| "{}".to_owned())
            .into_bytes()
    };
    let ts = now_ms();
    let summary = serde_json::json!({
        "atlas_version": crate::VERSION,
        "mode": core.mode().word(),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "created_at_ms": ts,
        "board_id": opts.board_id,
        "sections": {
            "atlas_logs": opts.include_atlas_logs,
            "device_logs": opts.include_device_logs,
            "pipelines": opts.include_pipelines,
            "calibration": opts.include_calibration,
            "orion_state": opts.include_orion_state,
            "hardware": opts.include_hardware,
        }
    });
    entries.push(("summary.json".to_owned(), pretty(&summary)));

    let topics = core.topics();
    if opts.include_orion_state {
        for (file, topic) in [
            ("orion/settings.json", "settings"),
            ("orion/inventory.json", "inventory"),
            ("orion/scan.json", "scan"),
            ("orion/jobs.json", "jobs"),
            ("orion/local-server.json", crate::local_server::TOPIC),
            ("orion/usb-gateway.json", crate::mcu::GATEWAY_TOPIC),
        ] {
            let payload = topics
                .get(topic)
                .map(pretty)
                .unwrap_or_else(|| b"null\n".to_vec());
            entries.push((file.to_owned(), payload));
        }
    }

    // Collect board snapshots for either the chosen board or all open boards.
    let board_topics: Vec<(String, &Value)> =
        if let Some(id) = opts.board_id.as_deref().filter(|s| !s.trim().is_empty()) {
            let key = crate::board::topic(id);
            topics
                .get(&key)
                .map(|v| vec![(id.to_owned(), v)])
                .unwrap_or_default()
        } else {
            topics
                .iter()
                .filter_map(|(k, v)| {
                    k.strip_prefix("board:")
                        .filter(|rest| !rest.starts_with("fast:"))
                        .map(|id| (id.to_owned(), v))
                })
                .collect()
        };

    for (id, view) in &board_topics {
        let safe = sanitize_name(id);
        if opts.include_hardware {
            let hw = serde_json::json!({
                "id": id,
                "connection": view.get("connection"),
                "health": view.get("health"),
                "hardware": view.get("hardware"),
                "cameras": view.get("cameras"),
                "ring": view.get("ring"),
                "slots": view.get("slots"),
                "units": view.get("units"),
            });
            entries.push((format!("hardware/{safe}-hardware.json"), pretty(&hw)));
        }
        if opts.include_orion_state {
            let orion_meta = serde_json::json!({
                "id": id,
                "reach": view.get("reach"),
                "actions": view.get("actions"),
                "said": view.get("said"),
            });
            entries.push((format!("orion/{safe}-actions.json"), pretty(&orion_meta)));
        }
        if opts.include_device_logs
            && let Some(lines) = view.get("logs").and_then(Value::as_array)
        {
            let mut log_text = String::new();
            for entry in lines {
                let text = entry.get("text").and_then(Value::as_str).unwrap_or("");
                if !text.is_empty() {
                    let _ = writeln!(log_text, "{text}");
                }
            }
            entries.push((
                format!("device-logs/{safe}-logs.txt"),
                log_text.into_bytes(),
            ));
        }
    }

    if opts.include_pipelines {
        let payload = opts
            .pipelines_json
            .as_ref()
            .map(pretty)
            .unwrap_or_else(|| {
                pretty(&serde_json::json!({
                    "note": "No active UI pipeline snapshot was supplied; attach from Pipelines tab or export from Atlas Desktop.",
                    "boards": board_topics.iter().map(|(id, _)| id).collect::<Vec<_>>(),
                }))
            });
        entries.push(("pipelines/pipelines.json".to_owned(), payload));
    }

    if opts.include_calibration {
        let payload = opts
            .calibration_json
            .as_ref()
            .map(pretty)
            .unwrap_or_else(|| {
                pretty(&serde_json::json!({
                    "note": "No active UI calibration snapshot was supplied.",
                    "boards": board_topics.iter().map(|(id, _)| id).collect::<Vec<_>>(),
                }))
            });
        entries.push(("calibration/calibration.json".to_owned(), payload));
    }

    if opts.include_atlas_logs {
        core.log().flush();
        for file in core.log().files() {
            let name = file.file_name().map_or_else(
                || "atlas.log".to_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
            let bytes = std::fs::read(&file)
                .unwrap_or_else(|error| format!("could not read {name}: {error}\n").into_bytes());
            entries.push((format!("atlas-logs/{name}"), bytes));
        }
    }

    let files: Vec<Part> = entries
        .iter()
        .map(|(name, bytes)| Part {
            name: name.clone(),
            bytes: bytes.len(),
        })
        .collect();
    let zip_bytes = build_stored_zip(&entries);
    let scope = opts
        .board_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|id| {
            id.chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>()
        })
        .unwrap_or_else(|| "atlas".to_owned());
    let path = dir.join(format!("atlas-diagnostics-{scope}-{ts}.zip"));
    std::fs::write(&path, &zip_bytes)
        .map_err(|error| format!("the diagnostics archive could not be written: {error}"))?;
    Ok(DiagnosticsArchive {
        path: path.display().to_string(),
        bytes: zip_bytes.len(),
        files,
    })
}

/// The `support.*` calls.
pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    match name {
        "support.info" => answer(&info(core)),
        "support.logs" => {
            let limit = arguments
                .get("limit")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(400);
            let work = core.clone();
            let logs = tokio::task::spawn_blocking(move || read_logs(&work, limit))
                .await
                .map_err(|error| CallError(error.to_string()))?;
            answer(&logs)
        }
        "support.make_bundle" => {
            core.log().breadcrumb("support bundle asked for");
            let work = core.clone();
            let bundle = tokio::task::spawn_blocking(move || make(&work))
                .await
                .map_err(|error| CallError(error.to_string()))?
                .map_err(CallError)?;
            answer(&bundle)
        }
        "support.export_diagnostics" => {
            let flag = |key: &str| arguments.get(key).and_then(Value::as_bool).unwrap_or(true);
            let opts = DiagnosticsOptions {
                board_id: arguments
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                include_atlas_logs: flag("include_atlas_logs"),
                include_device_logs: flag("include_device_logs"),
                include_pipelines: flag("include_pipelines"),
                include_calibration: flag("include_calibration"),
                include_orion_state: flag("include_orion_state"),
                include_hardware: flag("include_hardware"),
                pipelines_json: arguments
                    .get("pipelines_json")
                    .cloned()
                    .filter(|v| !v.is_null()),
                calibration_json: arguments
                    .get("calibration_json")
                    .cloned()
                    .filter(|v| !v.is_null()),
            };
            core.log().breadcrumb(&format!(
                "diagnostics zip exported (board={})",
                opts.board_id.as_deref().unwrap_or("all")
            ));
            let work = core.clone();
            let archive = tokio::task::spawn_blocking(move || export_diagnostics(&work, &opts))
                .await
                .map_err(|error| CallError(error.to_string()))?
                .map_err(CallError)?;
            answer(&archive)
        }
        "support.open_log_folder" => {
            let dir = core
                .log()
                .dir()
                .map(|dir| dir.display().to_string())
                .ok_or_else(|| CallError::from("This run of Atlas keeps no log."))?;
            core.opener().open(&dir).map_err(CallError)?;
            Ok(Value::Null)
        }
        // Opens the folder a bundle was written to.
        "support.open_bundle_folder" => {
            let dir = core
                .dirs()
                .map(|dirs| dirs.state.join("support").display().to_string())
                .ok_or_else(|| CallError::from("Atlas has nowhere it writes bundles."))?;
            core.opener().open(&dir).map_err(CallError)?;
            Ok(Value::Null)
        }
        _ => Err(CallError(format!("no call named `{name}` in this build"))),
    }
}

fn answer<T: Serialize>(value: &T) -> CallResult {
    serde_json::to_value(value).map_err(|error| CallError(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_ieee_check_value() {
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn stored_zip_contains_valid_headers_and_payload() {
        let zip = build_stored_zip(&[
            ("summary.json".to_owned(), b"{\"ok\":true}\n".to_vec()),
            ("logs/atlas.log".to_owned(), b"hello world\n".to_vec()),
        ]);
        assert!(zip.starts_with(b"PK\x03\x04"));
        assert!(zip.windows(4).any(|w| w == b"PK\x01\x02"));
        assert!(zip.windows(4).any(|w| w == b"PK\x05\x06"));
        assert!(zip.windows(11).any(|w| w == b"hello world"));
    }
}
