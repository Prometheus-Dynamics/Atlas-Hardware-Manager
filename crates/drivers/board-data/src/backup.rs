//! Verified backup and restore of a board's data roots over Orion files.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::task::Poll;

use atlas_session::MAX_LONG_OPERATIONS;
use orion::files::Known;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::client::BoardData;
use crate::error::DataError;
use crate::path::{join_rel, local_path, normalize_rel, validate_root};
use crate::transfer::{hex_digest, parse_hex_digest};
use crate::wire::{EntryKind, RootInfo};

/// Maximum concurrent transfers / directory operations in flight during backup and restore,
/// matching `atlas-session`'s [`MAX_LONG_OPERATIONS`] so the session stays saturated without
/// stalling short interactive calls.
const PIPELINE: usize = MAX_LONG_OPERATIONS;
const HASH_BUF_BYTES: usize = 128 * 1024;

/// Filename of the backup manifest written inside every backup directory.
pub const MANIFEST_FILE: &str = "backup-manifest.json";

/// Current backup manifest schema version.
pub const MANIFEST_VERSION: u32 = 1;

/// Options controlling [`BoardData::backup`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackupOptions {
    /// Specific root names to back up. When `None`, every writable root is backed up (or every
    /// root when `include_read_only` is `true`).
    pub roots: Option<Vec<String>>,
    /// Include read-only roots when `roots` is `None`. Defaults to `false` so pre-reflash
    /// backups capture only writable board data that can be restored.
    pub include_read_only: bool,
}

/// Options controlling [`BoardData::restore`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreOptions {
    /// Specific root names to restore from the backup. When `None`, every root in the backup is
    /// restored.
    pub roots: Option<Vec<String>>,
    /// Verify every backed-up file's SHA-256 against the manifest before pushing anything to the
    /// board. Defaults to `true`.
    pub verify_digests: bool,
}

impl Default for RestoreOptions {
    fn default() -> Self {
        Self {
            roots: None,
            verify_digests: true,
        }
    }
}

/// Record of one regular file stored in a backup.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackedUpFile {
    /// Board root name (e.g. `app`, `calibrations`).
    pub root: String,
    /// Relative POSIX path inside `root`.
    pub path: String,
    /// Verified file size in bytes.
    pub size: u64,
    /// Modification time in Unix seconds as reported by the board.
    pub mtime: i64,
    /// Lowercase hex SHA-256 digest verified during fetch.
    pub sha256: String,
}

/// Record of one directory stored in a backup (preserving empty directories across a reflash).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackedUpDir {
    /// Board root name.
    pub root: String,
    /// Relative POSIX path inside `root`.
    pub path: String,
}

/// Record of an entry skipped during backup (e.g. symlink, special node, or overlong path).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedEntry {
    /// Board root name.
    pub root: String,
    /// Relative path inside `root`.
    pub path: String,
    /// Plain-language reason the entry was skipped.
    pub reason: String,
}

/// Manifest written as `backup-manifest.json` inside a backup directory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupManifest {
    /// Manifest format version ([`MANIFEST_VERSION`]).
    pub version: u32,
    /// Roots included in this backup.
    pub roots: Vec<RootInfo>,
    /// Directories captured inside those roots.
    pub directories: Vec<BackedUpDir>,
    /// Regular files captured inside those roots, with verified SHA-256 digests.
    pub files: Vec<BackedUpFile>,
    /// Entries skipped with explicit reasons.
    pub skipped: Vec<SkippedEntry>,
}

/// Summary returned by [`BoardData::backup`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupReport {
    /// Full manifest written to `dest_dir/backup-manifest.json`.
    pub manifest: BackupManifest,
    /// Total file bytes written to disk.
    pub total_bytes: u64,
}

/// Summary returned by [`BoardData::restore`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreReport {
    /// Roots restored onto the board.
    pub roots: Vec<String>,
    /// Number of directories ensured on the board.
    pub directories: usize,
    /// Number of files pushed and verified on the board.
    pub files: usize,
    /// Total file bytes pushed to the board.
    pub total_bytes: u64,
}

impl BoardData {
    /// Backs up the selected board roots into `dest_dir`, writing `backup-manifest.json` with
    /// verified SHA-256 digests for every file.
    pub async fn backup(
        &self,
        dest_dir: &Path,
        options: &BackupOptions,
    ) -> Result<BackupReport, DataError> {
        let board_roots = self.roots().await?;
        let selected = select_backup_roots(&board_roots, options)?;
        std::fs::create_dir_all(dest_dir)?;

        let mut directories = Vec::new();
        let mut skipped = Vec::new();
        let mut pending_files: Vec<(String, String, PathBuf, u64, i64)> = Vec::new();

        // Walk each selected root level-by-level, listing sibling directories concurrently.
        let mut frontier: Vec<(String, String)> = Vec::new();
        for root in &selected {
            let root_local = local_path(dest_dir, &root.name, "")?;
            std::fs::create_dir_all(&root_local)?;
            frontier.push((root.name.clone(), String::new()));
        }

        while !frontier.is_empty() {
            let wave = std::mem::take(&mut frontier);
            let listed = run_bounded(wave, PIPELINE, |(root, dir)| async move {
                let entries = self.list(&root, &dir).await?;
                Ok((root, dir, entries))
            })
            .await?;

            for (root_name, dir, entries) in listed {
                for entry in entries {
                    let rel = join_rel(&dir, &entry.name);
                    if entry.too_long {
                        skipped.push(SkippedEntry {
                            root: root_name.clone(),
                            path: rel,
                            reason: "path exceeds Orion wire name limit".to_owned(),
                        });
                        continue;
                    }
                    match entry.kind {
                        EntryKind::Dir => {
                            let dest = local_path(dest_dir, &root_name, &rel)?;
                            std::fs::create_dir_all(&dest)?;
                            directories.push(BackedUpDir {
                                root: root_name.clone(),
                                path: rel.clone(),
                            });
                            frontier.push((root_name.clone(), rel));
                        }
                        EntryKind::File => {
                            let dest = local_path(dest_dir, &root_name, &rel)?;
                            pending_files.push((
                                root_name.clone(),
                                rel,
                                dest,
                                entry.size,
                                entry.mtime,
                            ));
                        }
                        EntryKind::Link => {
                            skipped.push(SkippedEntry {
                                root: root_name.clone(),
                                path: rel,
                                reason: "symbolic links are not backed up".to_owned(),
                            });
                        }
                        EntryKind::Other => {
                            skipped.push(SkippedEntry {
                                root: root_name.clone(),
                                path: rel,
                                reason: "special filesystem entries are not backed up".to_owned(),
                            });
                        }
                    }
                }
            }
        }

        // Fetch files concurrently up to PIPELINE (keeping atlas-session's long-op slots filled).
        let files = run_bounded(
            pending_files,
            PIPELINE,
            |(root_name, rel, dest, size, mtime)| async move {
                let xfer = self
                    .download_file_hint(&root_name, &rel, &dest, Some(size))
                    .await?;
                Ok(BackedUpFile {
                    root: root_name,
                    path: rel,
                    size: xfer.bytes,
                    mtime,
                    sha256: xfer.sha256,
                })
            },
        )
        .await?;
        let total_bytes: u64 = files.iter().map(|f| f.size).sum();

        let manifest = BackupManifest {
            version: MANIFEST_VERSION,
            roots: selected,
            directories,
            files,
            skipped,
        };
        let json = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| DataError::BadFormat(format!("failed to encode backup manifest: {e}")))?;
        std::fs::write(dest_dir.join(MANIFEST_FILE), json)?;

        Ok(BackupReport {
            manifest,
            total_bytes,
        })
    }

    /// Restores backed-up board roots from `src_dir` onto the board over Orion files.
    ///
    /// Checks target root existence/writability and verifies every local file's SHA-256 digest
    /// against `backup-manifest.json` before mutating anything on the board.
    pub async fn restore(
        &self,
        src_dir: &Path,
        options: &RestoreOptions,
    ) -> Result<RestoreReport, DataError> {
        let manifest_path = src_dir.join(MANIFEST_FILE);
        let manifest_bytes = std::fs::read(&manifest_path)?;
        let manifest: BackupManifest = serde_json::from_slice(&manifest_bytes).map_err(|e| {
            DataError::BadFormat(format!(
                "{}: invalid backup manifest: {e}",
                manifest_path.display()
            ))
        })?;
        if manifest.version != MANIFEST_VERSION {
            return Err(DataError::BadFormat(format!(
                "unsupported backup manifest version {} (expected {MANIFEST_VERSION})",
                manifest.version
            )));
        }

        let target_root_names: BTreeSet<String> = match &options.roots {
            Some(requested) => {
                for name in requested {
                    validate_root(name)?;
                    if !manifest.roots.iter().any(|r| &r.name == name) {
                        return Err(DataError::Refused(format!(
                            "backup does not contain root `{name}`"
                        )));
                    }
                }
                requested.iter().cloned().collect()
            }
            None => manifest.roots.iter().map(|r| r.name.clone()).collect(),
        };

        // Check board roots up front before touching anything on the board.
        let board_roots = self.roots().await?;
        for root_name in &target_root_names {
            let Some(board_root) = board_roots.iter().find(|r| &r.name == root_name) else {
                return Err(DataError::Refused(format!(
                    "board does not expose root `{root_name}`"
                )));
            };
            if !board_root.writable {
                return Err(DataError::Refused(format!(
                    "board root `{root_name}` is read-only and cannot be restored"
                )));
            }
        }

        // Gather files and directories to restore, validating every path and local digest first.
        let mut dirs_to_make: BTreeSet<(String, String)> = BTreeSet::new();
        for dir in &manifest.directories {
            if !target_root_names.contains(&dir.root) {
                continue;
            }
            let clean = normalize_rel(&dir.path, false)?;
            add_ancestor_dirs(&dir.root, &clean, &mut dirs_to_make);
        }

        let mut files_to_push: Vec<(String, String, PathBuf, Option<Known>)> = Vec::new();
        for file in &manifest.files {
            if !target_root_names.contains(&file.root) {
                continue;
            }
            let clean = normalize_rel(&file.path, false)?;
            let local = local_path(src_dir, &file.root, &clean)?;
            let known = if options.verify_digests {
                let (size, digest) = sha256_file(&local)?;
                let actual = hex_digest(&digest);
                if actual != file.sha256 {
                    return Err(DataError::DigestMismatch {
                        path: format!("{}/{clean}", file.root),
                        expected: file.sha256.clone(),
                        actual,
                    });
                }
                Some(Known { size, digest })
            } else {
                parse_hex_digest(&file.sha256).map(|digest| Known {
                    size: file.size,
                    digest,
                })
            };
            if let Some((parent, _)) = clean.rsplit_once('/') {
                add_ancestor_dirs(&file.root, parent, &mut dirs_to_make);
            }
            files_to_push.push((file.root.clone(), clean, local, known));
        }

        // Create directories level-by-level (parents always finish before children), pipelining
        // sibling mkdir calls at each depth.
        let mut by_depth: BTreeMap<usize, Vec<(String, String)>> = BTreeMap::new();
        for (root, dir) in dirs_to_make {
            let depth = dir.matches('/').count();
            by_depth.entry(depth).or_default().push((root, dir));
        }

        let mut dir_count = 0_usize;
        for (_, level_dirs) in by_depth {
            let made = run_bounded(level_dirs, PIPELINE, |(root, dir)| async move {
                match self.mkdir(&root, &dir).await {
                    Ok(()) => Ok(()),
                    Err(DataError::Refused(msg)) if is_already_exists(&msg) => Ok(()),
                    Err(other) => Err(other),
                }
            })
            .await?;
            dir_count += made.len();
        }

        // Push files concurrently up to PIPELINE with pre-computed Known (size + SHA-256) so
        // Orion skips its redundant full-file hashing pass.
        let file_count = files_to_push.len();
        let pushed = run_bounded(
            files_to_push,
            PIPELINE,
            |(root, rel, local, known)| async move {
                let xfer = self.upload_file_known(&root, &rel, &local, known).await?;
                Ok(xfer.bytes)
            },
        )
        .await?;
        let total_bytes: u64 = pushed.into_iter().sum();

        Ok(RestoreReport {
            roots: target_root_names.into_iter().collect(),
            directories: dir_count,
            files: file_count,
            total_bytes,
        })
    }
}

fn select_backup_roots(
    board_roots: &[RootInfo],
    options: &BackupOptions,
) -> Result<Vec<RootInfo>, DataError> {
    match &options.roots {
        Some(requested) => {
            let mut out = Vec::with_capacity(requested.len());
            for name in requested {
                validate_root(name)?;
                let Some(found) = board_roots.iter().find(|r| &r.name == name) else {
                    return Err(DataError::Refused(format!(
                        "board does not expose root `{name}`"
                    )));
                };
                out.push(found.clone());
            }
            Ok(out)
        }
        None => Ok(board_roots
            .iter()
            .filter(|r| options.include_read_only || r.writable)
            .cloned()
            .collect()),
    }
}

fn add_ancestor_dirs(root: &str, rel: &str, out: &mut BTreeSet<(String, String)>) {
    let mut prefix = String::new();
    for seg in rel.split('/') {
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(seg);
        out.insert((root.to_owned(), prefix.clone()));
    }
}

fn is_already_exists(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("there already")
        || lower.contains("already exists")
        || lower.contains("file exists")
        || lower.contains("eexist")
}

fn sha256_file(path: &Path) -> Result<(u64, [u8; 32]), DataError> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; HASH_BUF_BYTES];
    let mut size = 0_u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        size = size.saturating_add(n as u64);
        hasher.update(&buf[..n]);
    }
    let digest: [u8; 32] = hasher.finalize().into();
    Ok((size, digest))
}

/// Runs `make` over `items` with at most `limit` futures in flight at once, preserving input order
/// and cancelling remaining futures on the first error.
async fn run_bounded<T, R, F, Fut>(
    items: Vec<T>,
    limit: usize,
    mut make: F,
) -> Result<Vec<R>, DataError>
where
    F: FnMut(T) -> Fut,
    Fut: Future<Output = Result<R, DataError>>,
{
    let cap = limit.max(1);
    let total = items.len();
    let mut iter = items.into_iter().enumerate();
    let mut results: Vec<Option<R>> = (0..total).map(|_| None).collect();
    let mut in_flight: Vec<(usize, Pin<Box<Fut>>)> = Vec::with_capacity(cap);

    std::future::poll_fn(|cx| {
        loop {
            while in_flight.len() < cap {
                let Some((idx, item)) = iter.next() else {
                    break;
                };
                in_flight.push((idx, Box::pin(make(item))));
            }
            if in_flight.is_empty() {
                return Poll::Ready(Ok(()));
            }
            let mut progressed = false;
            let mut i = 0;
            while i < in_flight.len() {
                match in_flight[i].1.as_mut().poll(cx) {
                    Poll::Ready(Ok(val)) => {
                        let (idx, _) = in_flight.swap_remove(i);
                        results[idx] = Some(val);
                        progressed = true;
                    }
                    Poll::Ready(Err(err)) => {
                        in_flight.clear();
                        return Poll::Ready(Err(err));
                    }
                    Poll::Pending => i += 1,
                }
            }
            if !progressed {
                return Poll::Pending;
            }
        }
    })
    .await?;

    Ok(results.into_iter().flatten().collect())
}
