//! The board page's Files and backup tab (F4 / C7): root browsing, bounded text viewing and
//! editing, downloads, and verified backup/restore over Orion file roots (`atlas-board-data`).

use std::path::{Path, PathBuf};

use atlas_board_data::{BackupOptions, BoardData, DataError, EntryKind, RestoreOptions};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::board::{connected, target};
use crate::call::{CallError, CallResult, args};
use crate::core::{Core, now_ms};

/// Maximum file size opened directly in the inline text viewer/editor (256 KiB).
const MAX_EDITOR_BYTES: u64 = 256 * 1024;

#[derive(Deserialize)]
struct OnBoard {
    id: String,
}

#[derive(Deserialize)]
struct ListArgs {
    id: String,
    root: String,
    #[serde(default)]
    path: String,
}

#[derive(Deserialize)]
struct PathArgs {
    id: String,
    root: String,
    path: String,
}

#[derive(Deserialize)]
struct WriteArgs {
    id: String,
    root: String,
    path: String,
    text: String,
}

#[derive(Deserialize)]
struct RenameArgs {
    id: String,
    root: String,
    from: String,
    to: String,
    #[serde(default)]
    replace: bool,
}

#[derive(Deserialize)]
struct RestoreArgs {
    id: String,
    path: String,
}

#[derive(Deserialize)]
struct OpenFolderArgs {
    path: String,
}

#[derive(Deserialize)]
struct UploadArgs {
    id: String,
    root: String,
    #[serde(default)]
    dir: String,
    #[serde(default)]
    local_path: Option<String>,
}

/// Routes the `board.files.*` calls.
pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    match name {
        "board.files.roots" => {
            let OnBoard { id } = args(name, arguments)?;
            let data = data_of(core, &id)?;
            match data.roots().await {
                Ok(roots) => Ok(json!({
                    "offered": true,
                    "roots": roots.into_iter().map(|r| json!({
                        "name": r.name,
                        "writable": r.writable,
                    })).collect::<Vec<_>>(),
                })),
                Err(err) if is_not_offered(&words(&err)) => Ok(json!({
                    "offered": false,
                    "roots": [],
                })),
                Err(err) => Err(CallError(words(&err))),
            }
        }
        "board.files.list" => {
            let ListArgs { id, root, path } = args(name, arguments)?;
            let data = data_of(core, &id)?;
            let mut entries = data
                .list(&root, &path)
                .await
                .map_err(|err| CallError(words(&err)))?;
            // Directories first, then alphabetical by display name.
            entries.sort_by(|a, b| {
                let a_dir = a.kind == EntryKind::Dir;
                let b_dir = b.kind == EntryKind::Dir;
                b_dir.cmp(&a_dir).then_with(|| a.name.cmp(&b.name))
            });
            Ok(json!({
                "root": root,
                "path": path,
                "entries": entries.into_iter().map(|e| json!({
                    "name": e.name,
                    "kind": kind_word(e.kind),
                    "size": e.size,
                    "mtime": e.mtime,
                    "too_long": e.too_long,
                })).collect::<Vec<_>>(),
            }))
        }
        "board.files.read" => {
            let PathArgs { id, root, path } = args(name, arguments)?;
            let data = data_of(core, &id)?;
            let text = data
                .read_text(&root, &path, MAX_EDITOR_BYTES)
                .await
                .map_err(|err| CallError(words(&err)))?;
            Ok(json!({
                "root": root,
                "path": path,
                "text": text,
            }))
        }
        "board.files.write" => {
            let WriteArgs {
                id,
                root,
                path,
                text,
            } = args(name, arguments)?;
            let data = data_of(core, &id)?;
            let bytes = text.len();
            data.write_text(&root, &path, &text)
                .await
                .map_err(|err| CallError(words(&err)))?;
            Ok(json!({
                "root": root,
                "path": path,
                "bytes": bytes,
            }))
        }
        "board.files.mkdir" => {
            let PathArgs { id, root, path } = args(name, arguments)?;
            let data = data_of(core, &id)?;
            data.mkdir(&root, &path)
                .await
                .map_err(|err| CallError(words(&err)))?;
            Ok(Value::Null)
        }
        "board.files.remove" => {
            let PathArgs { id, root, path } = args(name, arguments)?;
            let data = data_of(core, &id)?;
            data.remove(&root, &path)
                .await
                .map_err(|err| CallError(words(&err)))?;
            Ok(Value::Null)
        }
        "board.files.rename" => {
            let RenameArgs {
                id,
                root,
                from,
                to,
                replace,
            } = args(name, arguments)?;
            let data = data_of(core, &id)?;
            data.rename(&root, &from, &to, replace)
                .await
                .map_err(|err| CallError(words(&err)))?;
            Ok(Value::Null)
        }
        "board.files.download" => {
            let PathArgs { id, root, path } = args(name, arguments)?;
            let data = data_of(core, &id)?;
            let dest = download_dest(core, &id, &root, &path)?;
            let xfer = data
                .download_file(&root, &path, &dest)
                .await
                .map_err(|err| CallError(words(&err)))?;
            Ok(json!({
                "path": dest.display().to_string(),
                "display_path": display_home_path(&dest),
                "bytes": xfer.bytes,
                "sha256": xfer.sha256,
            }))
        }
        "board.files.download_zip" => {
            #[derive(Deserialize)]
            struct ZipArgs {
                id: String,
                root: String,
                #[serde(default)]
                path: String,
            }
            let ZipArgs { id, root, path } = args(name, arguments)?;
            let data = data_of(core, &id)?;
            let clean_prefix = path.trim_matches('/');
            let mut queue: Vec<String> = vec![clean_prefix.to_owned()];
            let mut file_paths: Vec<String> = Vec::new();
            const MAX_FILES: usize = 400;
            const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;
            while let Some(dir) = queue.pop() {
                if file_paths.len() >= MAX_FILES {
                    break;
                }
                let entries = data
                    .list(&root, &dir)
                    .await
                    .map_err(|err| CallError(words(&err)))?;
                for e in entries {
                    let full = if dir.is_empty() {
                        e.name.clone()
                    } else {
                        format!("{dir}/{}", e.name)
                    };
                    match e.kind {
                        EntryKind::Dir => {
                            if queue.len() + file_paths.len() < MAX_FILES {
                                queue.push(full);
                            }
                        }
                        EntryKind::File => {
                            file_paths.push(full);
                            if file_paths.len() >= MAX_FILES {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
            }
            let tmp_dir =
                std::env::temp_dir().join(format!("atlas-zip-{}-{}", safe_segment(&id), now_ms()));
            let _ = std::fs::create_dir_all(&tmp_dir);
            let mut zip_entries: Vec<(String, Vec<u8>)> = Vec::new();
            let mut total_bytes: u64 = 0;
            for remote_path in &file_paths {
                let tmp_file = tmp_dir.join(format!("f-{}.bin", zip_entries.len()));
                if let Ok(xfer) = data.download_file(&root, remote_path, &tmp_file).await {
                    if total_bytes.saturating_add(xfer.bytes) > MAX_TOTAL_BYTES {
                        let _ = std::fs::remove_file(&tmp_file);
                        break;
                    }
                    if let Ok(bytes) = std::fs::read(&tmp_file) {
                        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
                        let rel = if clean_prefix.is_empty() {
                            remote_path.clone()
                        } else {
                            remote_path
                                .strip_prefix(clean_prefix)
                                .map(|s| s.trim_start_matches('/').to_owned())
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| remote_path.clone())
                        };
                        zip_entries.push((rel, bytes));
                    }
                    let _ = std::fs::remove_file(&tmp_file);
                }
            }
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let folder_label = clean_prefix
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(&root);
            let zip_name = format!(
                "{}-{}-{}.zip",
                safe_segment(&id),
                safe_segment(folder_label),
                now_ms()
            );
            let dest = download_dir(core, &id)?.join(&zip_name);
            let zip_bytes = crate::support::build_stored_zip(&zip_entries);
            let bytes_len = zip_bytes.len();
            let dest_bg = dest.clone();
            tokio::task::spawn_blocking(move || -> std::io::Result<()> {
                if let Some(p) = dest_bg.parent() {
                    std::fs::create_dir_all(p)?;
                }
                std::fs::write(&dest_bg, &zip_bytes)
            })
            .await
            .map_err(|e| CallError(e.to_string()))?
            .map_err(|e| CallError(format!("could not write zip {}: {e}", dest.display())))?;
            let display_path = display_home_path(&dest);
            core.log().breadcrumb(&format!(
                "downloaded folder zip {display_path} ({} files, {bytes_len} B)",
                zip_entries.len()
            ));
            Ok(json!({
                "path": dest.display().to_string(),
                "display_path": display_path,
                "files": zip_entries.len(),
                "bytes": bytes_len,
            }))
        }
        "board.files.upload" => {
            let UploadArgs {
                id,
                root,
                dir,
                local_path,
            } = args(name, arguments)?;
            let data = data_of(core, &id)?;
            let src = match local_path.filter(|p| !p.trim().is_empty()) {
                Some(p) => PathBuf::from(p),
                None => {
                    let picker = core.boards().picker().ok_or_else(|| {
                        CallError("this build has no file picker to choose a file to upload".into())
                    })?;
                    let picked = tokio::task::spawn_blocking(move || {
                        picker.pick("Upload file to board", &[])
                    })
                    .await
                    .map_err(|err| CallError(err.to_string()))?;
                    let Some(chosen) = picked else {
                        return Ok(Value::Null);
                    };
                    chosen
                }
            };
            let fname = src
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|n| !n.is_empty())
                .ok_or_else(|| CallError("chosen file has no filename".into()))?;
            let remote = if dir.trim().is_empty() {
                fname.clone()
            } else {
                format!("{}/{}", dir.trim_end_matches('/'), fname)
            };
            let xfer = data
                .upload_file(&root, &remote, &src)
                .await
                .map_err(|err| CallError(words(&err)))?;
            Ok(json!({
                "root": root,
                "path": remote,
                "name": fname,
                "bytes": xfer.bytes,
                "sha256": xfer.sha256,
            }))
        }
        "board.files.backup" => {
            let OnBoard { id } = args(name, arguments)?;
            let data = data_of(core, &id)?;
            let dest = backup_dest(core, &id)?;
            let report = data
                .backup(&dest, &BackupOptions::default())
                .await
                .map_err(|err| CallError(words(&err)))?;
            Ok(json!({
                "path": dest.display().to_string(),
                "roots": report.manifest.roots.iter().map(|r| &r.name).collect::<Vec<_>>(),
                "files": report.manifest.files.len(),
                "directories": report.manifest.directories.len(),
                "total_bytes": report.total_bytes,
            }))
        }
        "board.files.restore" => {
            let RestoreArgs { id, path } = args(name, arguments)?;
            let data = data_of(core, &id)?;
            let report = data
                .restore(Path::new(&path), &RestoreOptions::default())
                .await
                .map_err(|err| CallError(words(&err)))?;
            Ok(json!({
                "roots": report.roots,
                "files": report.files,
                "directories": report.directories,
                "total_bytes": report.total_bytes,
            }))
        }
        "board.files.open_folder" => {
            let OpenFolderArgs { path } = args(name, arguments)?;
            let target = Path::new(&path);
            let folder = if target.is_file() {
                target.parent().unwrap_or(target)
            } else {
                target
            };
            core.opener()
                .open(&folder.display().to_string())
                .map_err(CallError)?;
            Ok(Value::Null)
        }
        _ => Err(CallError(format!("no call named `{name}` in this build"))),
    }
}

fn data_of(core: &Core, id: &str) -> Result<BoardData, CallError> {
    let target = target(core, id)?;
    let handle = connected(core, &target)?;
    Ok(BoardData::new(handle))
}

fn kind_word(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::File => "file",
        EntryKind::Dir => "dir",
        EntryKind::Link => "link",
        EntryKind::Other => "other",
    }
}

fn is_not_offered(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("not found")
        || lower.contains("no such action")
        || lower.contains("unknown action")
        || lower.contains("no action")
        || lower.contains("not supported")
}

fn safe_segment(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() || clean == "." || clean == ".." {
        "board".to_owned()
    } else {
        clean
    }
}

fn download_dir(core: &Core, id: &str) -> Result<PathBuf, CallError> {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let dl = home.join("Downloads");
        if dl.is_dir() || std::fs::create_dir_all(&dl).is_ok() {
            return Ok(dl.join("Atlas"));
        }
    }
    core.dirs()
        .map(|dirs| dirs.state.join("downloads").join(safe_segment(id)))
        .ok_or_else(|| CallError::from("Atlas has nowhere to write a file on this computer."))
}

fn display_home_path(path: &Path) -> String {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|h| {
            path.strip_prefix(&h)
                .ok()
                .map(|r| format!("~/{}", r.display()))
        })
        .unwrap_or_else(|| path.display().to_string())
}

fn download_dest(core: &Core, id: &str, root: &str, path: &str) -> Result<PathBuf, CallError> {
    let base = core
        .dirs()
        .map(|dirs| dirs.state.join("downloads").join(safe_segment(id)))
        .ok_or_else(|| CallError::from("Atlas has nowhere to write a file on this computer."))?;
    let name = path
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .ok_or_else(|| CallError::from("choose a file to download"))?;
    Ok(base.join(safe_segment(root)).join(name))
}

fn backup_dest(core: &Core, id: &str) -> Result<PathBuf, CallError> {
    let base = core
        .dirs()
        .map(|dirs| dirs.state.join("backups"))
        .ok_or_else(|| CallError::from("Atlas has nowhere to write a backup on this computer."))?;
    Ok(base.join(format!("{}-{}", safe_segment(id), now_ms())))
}

fn words(error: &DataError) -> String {
    match error {
        DataError::Refused(msg) => msg.clone(),
        other => other.to_string(),
    }
}
