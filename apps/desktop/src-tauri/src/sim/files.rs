//! Simulated Orion `file-roots` provider attached to `SimNode`'s local socket (feature `sim`).
//!
//! Serves `files.list`, `files.mkdir`, `files.remove`, `files.rename`, and `files.offer("roots/")`
//! over the real Orion socket, and materializes incoming file pushes committed onto `SimNode`'s
//! receiver (`node.shelf()`) into the writable root directories.

use std::fmt::Write as _;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use atlas_sim_node::SimNode;
use orion::Address;
use orion::actions::{ActionDecl, Admits, Outcome, Policy, Request, Target};
use orion::types::{Escaped, unescape};

#[derive(Clone)]
struct SimRoot {
    name: String,
    dir: PathBuf,
    writable: bool,
}

/// Running Orion `file-roots` provider for the simulated board. Dropping stops its thread.
pub struct SimFileRoots {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl std::fmt::Debug for SimFileRoots {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SimFileRoots").finish_non_exhaustive()
    }
}

impl SimFileRoots {
    /// Seeds realistic writable (`app`, `calibrations`) and read-only (`logs`) roots under
    /// `storage_dir` and attaches the Orion provider to `socket`.
    pub fn start(socket: PathBuf, node: Arc<SimNode>, storage_dir: &Path) -> Result<Self, String> {
        let app_dir = storage_dir.join("app");
        let cal_dir = storage_dir.join("calibrations");
        let log_dir = storage_dir.join("logs");
        if storage_dir.exists() {
            let _ = std::fs::remove_dir_all(storage_dir);
        }
        std::fs::create_dir_all(app_dir.join("pipelines")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&cal_dir).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&log_dir).map_err(|e| e.to_string())?;

        std::fs::write(app_dir.join("config.toml"), "rate = 60\nmode = \"auto\"\n")
            .map_err(|e| e.to_string())?;
        std::fs::write(
            app_dir.join("pipelines/main.json"),
            "{\"fps\": 60, \"exposure\": 12}\n",
        )
        .map_err(|e| e.to_string())?;
        std::fs::write(cal_dir.join("camera.toml"), "fov = 72.5\n").map_err(|e| e.to_string())?;
        std::fs::write(
            log_dir.join("boot.log"),
            "boot: slot-4 mounted ok\norion: file roots ready\n",
        )
        .map_err(|e| e.to_string())?;

        let roots = vec![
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
        ];

        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();

        let thread = std::thread::spawn(move || {
            let orion = match orion::Orion::connect(&Address::Local(socket), "file-roots") {
                Ok(client) => client,
                Err(err) => {
                    let _ = ready_tx.send(Err(format!("file-roots connect failed: {err}")));
                    return;
                }
            };
            let node_name: orion::types::NodeName = match orion
                .node()
                .map_err(|e| e.to_string())
                .and_then(|info| info.name.parse().map_err(|e| format!("{e}")))
            {
                Ok(name) => name,
                Err(err) => {
                    let _ = ready_tx.send(Err(err));
                    return;
                }
            };
            let policy = Policy::new(Admits::LOCAL.and(Admits::OPERATOR));
            let mut regs = Vec::new();
            for name in ["files.list", "files.mkdir", "files.remove", "files.rename"] {
                match orion.register_action(
                    &ActionDecl {
                        name,
                        target: Target::Node(node_name.clone()),
                        description: "simulated file roots",
                    },
                    policy,
                ) {
                    Ok(reg) => regs.push(reg),
                    Err(err) => {
                        let _ = ready_tx.send(Err(format!("register {name}: {err}")));
                        return;
                    }
                }
            }
            let mut offer = match orion.files().offer("roots/") {
                Ok(offer) => offer,
                Err(err) => {
                    let _ = ready_tx.send(Err(format!("offer roots/: {err}")));
                    return;
                }
            };
            let _ = ready_tx.send(Ok(()));

            let _keep_orion = orion;
            while !stop_flag.load(Ordering::Relaxed) {
                sync_shelf(&node, &roots);
                for reg in &mut regs {
                    while let Ok(Some(req)) = reg.wait(Duration::from_millis(5)) {
                        sync_shelf(&node, &roots);
                        if let Request::Run {
                            call, name, args, ..
                        } = req
                        {
                            let arg_str = String::from_utf8_lossy(&args);
                            let result = handle_action(&roots, &name, &arg_str);
                            let _ = match result {
                                Ok(out) => reg.finish(call, Outcome::Succeeded, out.as_bytes(), ""),
                                Err(why) => reg.finish(call, Outcome::Rejected, b"", &why),
                            };
                        }
                    }
                }
                while let Ok(Some(asked)) = offer.next(Duration::from_millis(5)) {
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

        ready_rx
            .recv()
            .map_err(|_| "file-roots provider exited before starting".to_owned())??;

        Ok(Self {
            stop,
            thread: Some(thread),
        })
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

fn sync_shelf(node: &SimNode, roots: &[SimRoot]) {
    let mut committed = node
        .shelf()
        .committed
        .lock()
        .unwrap_or_else(|e| e.into_inner());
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

fn handle_action(roots: &[SimRoot], action: &str, args: &str) -> Result<String, String> {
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
                let mut out = String::new();
                for (_, line) in entries {
                    out.push_str(&line);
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
                return Err("the root is read-only".to_owned());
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
                return Err("the root is read-only".to_owned());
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
                return Err("the root is read-only".to_owned());
            }
            let src = from_root.dir.join(from_rel);
            let dst = to_root.dir.join(to_rel);
            if dst.exists() && !replace {
                return Err("there already".to_owned());
            }
            std::fs::rename(&src, &dst).map_err(|e| e.to_string())?;
            Ok(String::new())
        }
        _ => Err(format!("unknown action `{action}`")),
    }
}
