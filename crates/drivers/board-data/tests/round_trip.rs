//! Round-trip integration tests for `atlas-board-data` against a real simulated Orion node
//! (`atlas-sim-node`) with a real Orion `file-roots` provider attached to its socket.

use std::fmt::Write as _;
use std::io::Cursor;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use atlas_board_data::{
    BackupOptions, BoardData, DataError, EntryKind, MANIFEST_FILE, RestoreOptions, RootInfo,
};
use atlas_session::{Handle, Presence, RealPause, Sessions};
use atlas_sim_node::socket::{NodeDir, node_dir};
use atlas_sim_node::{Hello, Kind, Mode, SimNode};
use orion::Address;
use orion::actions::{ActionDecl, Admits, Outcome, Policy, Request, Target};
use orion::types::{Escaped, unescape};
use tempfile::TempDir;
use tokio::time;

const DEADLINE: Duration = Duration::from_secs(15);

#[derive(Clone)]
struct SimRoot {
    name: String,
    dir: PathBuf,
    writable: bool,
}

/// Runs a real Orion provider on `SimNode`'s socket serving `files.list`, `files.mkdir`,
/// `files.remove`, `files.rename`, and `files.offer("roots/")`, and materializing pushes
/// committed to `SimNode`'s built-in file receiver (`node.shelf()`) into the writable root
/// directories — matching `orion-file-roots` on a board (`orion-stubs` routes incoming pushes to
/// `Shelf` rather than a `FileSink` service).
struct SimFileRoots {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl SimFileRoots {
    fn start(socket: PathBuf, node: Arc<SimNode>, roots: Vec<SimRoot>, page_size: usize) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();

        let thread = std::thread::spawn(move || {
            let orion = orion::Orion::connect(&Address::Local(socket), "file-roots")
                .expect("provider connects to simulated node");
            let node_name: orion::types::NodeName = orion
                .node()
                .expect("node info")
                .name
                .parse()
                .expect("node name");
            let policy = Policy::new(Admits::LOCAL.and(Admits::OPERATOR));
            let mut regs = Vec::new();
            for name in ["files.list", "files.mkdir", "files.remove", "files.rename"] {
                let reg = orion
                    .register_action(
                        &ActionDecl {
                            name,
                            target: Target::Node(node_name.clone()),
                            description: "simulated file roots",
                        },
                        policy,
                    )
                    .expect("register action");
                regs.push(reg);
            }
            let mut offer = orion.files().offer("roots/").expect("offer roots/");
            let _ = ready_tx.send(());

            let _keep_orion = orion;
            while !stop_flag.load(Ordering::Relaxed) {
                sync_shelf(&node, &roots);
                // Service action requests (files.list / mkdir / remove / rename).
                for reg in &mut regs {
                    while let Ok(Some(req)) = reg.wait(Duration::from_millis(2)) {
                        sync_shelf(&node, &roots);
                        if let Request::Run {
                            call, name, args, ..
                        } = req
                        {
                            let arg_str = String::from_utf8_lossy(&args);
                            let result = handle_action(&roots, page_size, &name, &arg_str);
                            let _ = match result {
                                Ok(out) => reg.finish(call, Outcome::Succeeded, out.as_bytes(), ""),
                                Err(why) => reg.finish(call, Outcome::Rejected, b"", &why),
                            };
                        }
                    }
                }
                // Service fetches under roots/.
                while let Ok(Some(asked)) = offer.next(Duration::from_millis(2)) {
                    sync_shelf(&node, &roots);
                    let wire = asked.name().to_owned();
                    match resolve_existing(&roots, &wire) {
                        Ok(path) => match std::fs::read(&path) {
                            Ok(bytes) => {
                                if let Ok(gift) = asked.give(Cursor::new(bytes)) {
                                    let _ = gift.finish();
                                }
                            }
                            Err(err) => {
                                let _ = asked.refuse(&err.to_string());
                            }
                        },
                        Err(why) => {
                            let _ = asked.refuse(&why);
                        }
                    }
                }
            }
        });

        ready_rx.recv().expect("provider registered");

        Self {
            stop,
            thread: Some(thread),
        }
    }
}

fn sync_shelf(node: &SimNode, roots: &[SimRoot]) {
    let mut committed = node.shelf().committed.lock().expect("shelf lock");
    let keys: Vec<String> = committed
        .keys()
        .filter(|k| k.starts_with("roots/"))
        .cloned()
        .collect();
    for key in keys {
        let Some(bytes) = committed.remove(&key) else {
            continue;
        };
        if let Ok((root, rel)) = parse_wire(roots, &key)
            && root.writable
            && !rel.is_empty()
        {
            let dest = root.dir.join(rel);
            if let Some(parent) = dest.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&dest, bytes);
        }
    }
}

impl Drop for SimFileRoots {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn parse_wire<'a>(roots: &'a [SimRoot], wire: &str) -> Result<(&'a SimRoot, String), String> {
    let rest = wire
        .strip_prefix("roots/")
        .ok_or_else(|| format!("`{wire}` is not under roots/"))?;
    let (root_name, tail) = match rest.split_once('/') {
        Some((r, t)) => (r, t),
        None => (rest, ""),
    };
    let root = roots
        .iter()
        .find(|r| r.name == root_name)
        .ok_or_else(|| format!("unknown root `{root_name}`"))?;
    let mut parts = Vec::new();
    if !tail.is_empty() {
        for seg in tail.split('/') {
            let decoded = String::from_utf8(unescape(seg).collect())
                .map_err(|_| format!("non-utf8 segment `{seg}`"))?;
            if decoded.is_empty() || decoded == "." || decoded == ".." {
                return Err(format!("invalid segment `{decoded}`"));
            }
            parts.push(decoded);
        }
    }
    Ok((root, parts.join("/")))
}

fn resolve_existing(roots: &[SimRoot], wire: &str) -> Result<PathBuf, String> {
    let (root, rel) = parse_wire(roots, wire)?;
    let path = if rel.is_empty() {
        root.dir.clone()
    } else {
        root.dir.join(rel)
    };
    if !path.exists() {
        return Err(format!("not found: {wire}"));
    }
    Ok(path)
}

fn handle_action(
    roots: &[SimRoot],
    page_size: usize,
    action: &str,
    args: &str,
) -> Result<String, String> {
    let words: Vec<&str> = args.split_whitespace().collect();
    match action {
        "files.list" => match words.as_slice() {
            [] => {
                let mut out = String::new();
                for r in roots {
                    let mode = if r.writable { "rw" } else { "ro" };
                    let _ = writeln!(out, "root {mode} {}", r.name);
                }
                Ok(out)
            }
            [dir] | [dir, _] => {
                let after = words.get(1).copied();
                let path = resolve_existing(roots, dir)?;
                let mut entries: Vec<(String, String)> = Vec::new();
                for item in std::fs::read_dir(&path).map_err(|e| e.to_string())? {
                    let item = item.map_err(|e| e.to_string())?;
                    let raw_name = item.file_name();
                    let raw_bytes = raw_name.as_encoded_bytes();
                    let wire_name = Escaped(raw_bytes).to_string();
                    if after.is_some_and(|cursor| wire_name.as_str() <= cursor) {
                        continue;
                    }
                    let meta = std::fs::symlink_metadata(item.path()).map_err(|e| e.to_string())?;
                    let kind = if meta.is_file() {
                        "file"
                    } else if meta.is_dir() {
                        "dir"
                    } else if meta.is_symlink() {
                        "link"
                    } else {
                        "other"
                    };
                    let size = if meta.is_file() { meta.len() } else { 0 };
                    let mtime = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_secs() as i64);
                    let mut line = format!("{kind} {size} {mtime} {wire_name}");
                    if wire_name.as_bytes() != raw_bytes {
                        line.push(' ');
                        line.push_str(&raw_name.to_string_lossy());
                    }
                    line.push('\n');
                    entries.push((wire_name, line));
                }
                entries.sort_by(|a, b| a.0.cmp(&b.0));
                let more = entries.len() > page_size;
                let mut out = String::new();
                for (_, line) in entries.into_iter().take(page_size) {
                    out.push_str(&line);
                }
                if more {
                    out.push_str("more\n");
                }
                Ok(out)
            }
            _ => Err("bad arguments for files.list".to_owned()),
        },
        "files.mkdir" => {
            let [target] = words.as_slice() else {
                return Err("files.mkdir takes one path".to_owned());
            };
            let (root, rel) = parse_wire(roots, target)?;
            if !root.writable {
                return Err(format!("root `{}` is read-only", root.name));
            }
            let path = root.dir.join(rel);
            std::fs::create_dir(&path).map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    "there already".to_owned()
                } else {
                    e.to_string()
                }
            })?;
            Ok(String::new())
        }
        "files.remove" => {
            let [target] = words.as_slice() else {
                return Err("files.remove takes one path".to_owned());
            };
            let (root, rel) = parse_wire(roots, target)?;
            if !root.writable {
                return Err(format!("root `{}` is read-only", root.name));
            }
            let path = root.dir.join(rel);
            if path.is_dir() {
                std::fs::remove_dir(&path).map_err(|e| e.to_string())?;
            } else {
                std::fs::remove_file(&path).map_err(|e| e.to_string())?;
            }
            Ok(String::new())
        }
        "files.rename" => {
            let (from, to, replace) = match words.as_slice() {
                [f, t] => (*f, *t, false),
                [f, t, "replace"] => (*f, *t, true),
                _ => return Err("files.rename takes from to [replace]".to_owned()),
            };
            let (from_root, from_rel) = parse_wire(roots, from)?;
            let (to_root, to_rel) = parse_wire(roots, to)?;
            if from_root.name != to_root.name {
                return Err("cannot rename across roots".to_owned());
            }
            if !from_root.writable {
                return Err(format!("root `{}` is read-only", from_root.name));
            }
            let src = from_root.dir.join(from_rel);
            let dst = to_root.dir.join(to_rel);
            if dst.exists() && !replace {
                return Err("destination already exists".to_owned());
            }
            std::fs::rename(&src, &dst).map_err(|e| e.to_string())?;
            Ok(String::new())
        }
        _ => Err(format!("unknown action `{action}`")),
    }
}

async fn setup(
    page_size: usize,
) -> (
    NodeDir,
    Arc<SimNode>,
    SimFileRoots,
    TempDir,
    Sessions,
    Handle,
) {
    let node_dir = node_dir("board-data").expect("short node socket dir");
    let kind = Kind::WithLemnos(Hello {
        family: "test-family".into(),
        serial: "0011223344556677".into(),
        mode: Mode::Running,
        model: "test-model".into(),
        ..Hello::default()
    });
    let node = Arc::new(SimNode::start_with(&node_dir, &kind, None).expect("sim node starts"));
    let storage = TempDir::new().expect("temp storage");
    let app_dir = storage.path().join("app");
    let cal_dir = storage.path().join("calibrations");
    let log_dir = storage.path().join("logs");
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::create_dir_all(&cal_dir).unwrap();
    std::fs::create_dir_all(&log_dir).unwrap();

    let provider = SimFileRoots::start(
        node_dir.join("orion.sock"),
        Arc::clone(&node),
        vec![
            SimRoot {
                name: "app".into(),
                dir: app_dir,
                writable: true,
            },
            SimRoot {
                name: "calibrations".into(),
                dir: cal_dir,
                writable: true,
            },
            SimRoot {
                name: "logs".into(),
                dir: log_dir,
                writable: false,
            },
        ],
        page_size,
    );

    let sessions = Sessions::new(Arc::new(RealPause));
    let addr = Address::from_str(&format!("orion+tcp://127.0.0.1:{}", node.network().port()))
        .expect("valid address");
    let handle = sessions.handle(&addr).expect("session handle");
    let mut watch = handle.watch();
    time::timeout(
        DEADLINE,
        watch.wait_for(|p| matches!(p, Presence::Found(_))),
    )
    .await
    .expect("connected before deadline")
    .expect("watch open");

    (node_dir, node, provider, storage, sessions, handle)
}

#[tokio::test]
async fn explorer_and_editor_round_trip_on_sim_node() {
    // Small page size (2) forces multi-page `more` pagination in `list`.
    let (_nd, _node, _prov, storage, _sessions, handle) = setup(2).await;
    std::fs::write(storage.path().join("logs/boot.log"), "booted ok\n").unwrap();

    let data = BoardData::new(handle);

    let roots = data.roots().await.expect("list roots");
    assert_eq!(
        roots,
        vec![
            RootInfo {
                name: "app".into(),
                writable: true,
            },
            RootInfo {
                name: "calibrations".into(),
                writable: true,
            },
            RootInfo {
                name: "logs".into(),
                writable: false,
            },
        ]
    );

    // Create directories and write files (including a filename with spaces).
    data.mkdir("app", "configs").await.expect("mkdir configs");
    data.write_text("app", "configs/a.toml", "rate = 100\n")
        .await
        .expect("write a.toml");
    data.write_text("app", "configs/b note.txt", "hello world\n")
        .await
        .expect("write b note.txt");
    data.write_bytes("app", "configs/c.bin", &[0x00, 0xFF, 0xFE, 0x10])
        .await
        .expect("write c.bin");

    // Listing across multiple pages returns all 3 entries in sorted order.
    let entries = data.list("app", "configs").await.expect("list configs");
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["a.toml", "b note.txt", "c.bin"]);
    assert!(entries.iter().all(|e| e.kind == EntryKind::File));

    // Read text and binary back.
    assert_eq!(
        data.read_text("app", "configs/b note.txt", 1024)
            .await
            .unwrap(),
        "hello world\n"
    );
    assert_eq!(
        data.read_bytes("app", "configs/c.bin", 1024).await.unwrap(),
        vec![0x00, 0xFF, 0xFE, 0x10]
    );

    // Bounded editor read refuses files above limit.
    let err = data
        .read_bytes("app", "configs/b note.txt", 4)
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            DataError::TooLarge {
                size: 12,
                limit: 4,
                ..
            }
        ),
        "got {err:?}"
    );

    // Text read refuses invalid UTF-8.
    let err = data
        .read_text("app", "configs/c.bin", 1024)
        .await
        .unwrap_err();
    assert!(matches!(err, DataError::NotUtf8 { .. }), "got {err:?}");

    // Rename without replace fails when target exists; with replace succeeds.
    assert!(matches!(
        data.rename("app", "configs/a.toml", "configs/c.bin", false)
            .await,
        Err(DataError::Refused(_))
    ));
    data.rename("app", "configs/a.toml", "configs/c.bin", true)
        .await
        .expect("rename replace");
    assert_eq!(
        data.read_text("app", "configs/c.bin", 1024).await.unwrap(),
        "rate = 100\n"
    );

    // Remove files and empty directory.
    data.remove("app", "configs/b note.txt").await.unwrap();
    data.remove("app", "configs/c.bin").await.unwrap();
    data.remove("app", "configs").await.unwrap();
    assert!(data.list("app", "").await.unwrap().is_empty());

    // Read-only root allows reading, refuses mkdir/remove/rename.
    assert_eq!(
        data.read_text("logs", "boot.log", 1024).await.unwrap(),
        "booted ok\n"
    );
    assert!(matches!(
        data.mkdir("logs", "sub").await,
        Err(DataError::Refused(_))
    ));
    assert!(matches!(
        data.remove("logs", "boot.log").await,
        Err(DataError::Refused(_))
    ));
    assert!(matches!(
        data.rename("logs", "boot.log", "moved.log", false).await,
        Err(DataError::Refused(_))
    ));
}

#[tokio::test]
async fn backup_and_restore_round_trip_across_wipe_on_sim_node() {
    let (_nd, _node, _prov, storage, _sessions, handle) = setup(16).await;
    let data = BoardData::new(handle);

    // Populate writable roots (`app`, `calibrations`) and read-only `logs`.
    data.mkdir("app", "pipelines").await.unwrap();
    data.mkdir("app", "empty-dir").await.unwrap();
    data.write_text("app", "pipelines/main.json", r#"{"fps":120}"#)
        .await
        .unwrap();
    // Multi-chunk (>100 KiB) binary calibration payload to exercise chunked streaming.
    let big_blob: Vec<u8> = (0..110_000_u32)
        .map(|i| ((i.wrapping_mul(31) ^ (i >> 7)) & 0xFF) as u8)
        .collect();
    data.mkdir("calibrations", "cam0").await.unwrap();
    data.write_bytes("calibrations", "cam0/lens.bin", &big_blob)
        .await
        .unwrap();
    std::fs::write(storage.path().join("logs/system.log"), "read-only log").unwrap();

    // 1. Back up writable roots (default skips read-only `logs`).
    let backup_dir = TempDir::new().unwrap();
    let report = data
        .backup(backup_dir.path(), &BackupOptions::default())
        .await
        .expect("backup succeeds");
    assert!(backup_dir.path().join(MANIFEST_FILE).is_file());
    let root_names: Vec<&str> = report
        .manifest
        .roots
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(root_names, vec!["app", "calibrations"]);
    assert_eq!(report.manifest.files.len(), 2);
    assert_eq!(report.manifest.directories.len(), 3);
    assert_eq!(
        report.total_bytes,
        (big_blob.len() + r#"{"fps":120}"#.len()) as u64
    );

    // 2. Wipe the board's writable roots completely (simulating a reflash).
    for root in ["app", "calibrations"] {
        let dir = storage.path().join(root);
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
    }
    assert!(data.list("app", "").await.unwrap().is_empty());
    assert!(data.list("calibrations", "").await.unwrap().is_empty());

    // 3. Restore from the backup directory.
    let restored = data
        .restore(backup_dir.path(), &RestoreOptions::default())
        .await
        .expect("restore succeeds");
    assert_eq!(restored.files, 2);
    assert_eq!(restored.directories, 3);
    assert_eq!(restored.total_bytes, report.total_bytes);

    // 4. Verify every file and empty directory came back byte-for-byte.
    assert_eq!(
        data.read_text("app", "pipelines/main.json", 4096)
            .await
            .unwrap(),
        r#"{"fps":120}"#
    );
    assert_eq!(
        data.read_bytes("calibrations", "cam0/lens.bin", 256 * 1024)
            .await
            .unwrap(),
        big_blob
    );
    let app_top = data.list("app", "").await.unwrap();
    assert!(
        app_top
            .iter()
            .any(|e| e.name == "empty-dir" && e.kind == EntryKind::Dir),
        "empty directory should be preserved across backup/restore"
    );

    // 5. Restoring again in-place (when directories already exist and Orion replies
    //    `there already`) must also succeed cleanly.
    let restored_again = data
        .restore(backup_dir.path(), &RestoreOptions::default())
        .await
        .expect("in-place restore succeeds");
    assert_eq!(restored_again.files, 2);
    assert_eq!(restored_again.directories, 3);
}

#[tokio::test]
async fn restore_refuses_corrupt_backup_before_touching_board() {
    let (_nd, _node, _prov, storage, _sessions, handle) = setup(16).await;
    let data = BoardData::new(handle);

    data.write_text("app", "state.toml", "version = 1\n")
        .await
        .unwrap();
    let backup_dir = TempDir::new().unwrap();
    data.backup(backup_dir.path(), &BackupOptions::default())
        .await
        .unwrap();

    // Wipe board root, then corrupt 1 byte in the local backup.
    let app_dir = storage.path().join("app");
    std::fs::remove_dir_all(&app_dir).unwrap();
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::write(backup_dir.path().join("app/state.toml"), "version = 9\n").unwrap();

    let err = data
        .restore(backup_dir.path(), &RestoreOptions::default())
        .await
        .unwrap_err();
    assert!(
        matches!(err, DataError::DigestMismatch { .. }),
        "got {err:?}"
    );
    // Nothing was written to the board because digest verification ran first.
    assert!(data.list("app", "").await.unwrap().is_empty());
}

#[tokio::test]
async fn restore_refuses_read_only_root_up_front() {
    let (_nd, _node, _prov, storage, _sessions, handle) = setup(16).await;
    std::fs::write(storage.path().join("logs/boot.log"), "ok\n").unwrap();
    let data = BoardData::new(handle);

    let backup_dir = TempDir::new().unwrap();
    data.backup(
        backup_dir.path(),
        &BackupOptions {
            roots: Some(vec!["logs".into()]),
            include_read_only: true,
        },
    )
    .await
    .unwrap();

    let err = data
        .restore(backup_dir.path(), &RestoreOptions::default())
        .await
        .unwrap_err();
    assert!(
        matches!(err, DataError::Refused(ref msg) if msg.contains("read-only")),
        "got {err:?}"
    );
}

#[allow(dead_code)]
fn _check_send_sync<T: Send + Sync>() {}
#[test]
fn board_data_is_send_and_sync() {
    _check_send_sync::<BoardData>();
}
