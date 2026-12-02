//! Verified backup and restore of a board's data roots over Orion files.

use std::collections::{BTreeSet, VecDeque};
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::client::BoardData;
use crate::error::DataError;
use crate::path::{join_rel, local_path, normalize_rel, validate_root};
use crate::transfer::hex_digest;
use crate::wire::{EntryKind, RootInfo};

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
        let mut files = Vec::new();
        let mut skipped = Vec::new();
        let mut total_bytes = 0_u64;

        for root in &selected {
            let root_local = local_path(dest_dir, &root.name, "")?;
            std::fs::create_dir_all(&root_local)?;

            let mut queue = VecDeque::new();
            queue.push_back(String::new());

            while let Some(dir) = queue.pop_front() {
                let entries = self.list(&root.name, &dir).await?;
                for entry in entries {
                    let rel = join_rel(&dir, &entry.name);
                    if entry.too_long {
                        skipped.push(SkippedEntry {
                            root: root.name.clone(),
                            path: rel,
                            reason: "path exceeds Orion wire name limit".to_owned(),
                        });
                        continue;
                    }
                    match entry.kind {
                        EntryKind::Dir => {
                            let dest = local_path(dest_dir, &root.name, &rel)?;
                            std::fs::create_dir_all(&dest)?;
                            directories.push(BackedUpDir {
                                root: root.name.clone(),
                                path: rel.clone(),
                            });
                            queue.push_back(rel);
                        }
                        EntryKind::File => {
                            let dest = local_path(dest_dir, &root.name, &rel)?;
                            let xfer = self.download_file(&root.name, &rel, &dest).await?;
                            total_bytes = total_bytes.saturating_add(xfer.bytes);
                            files.push(BackedUpFile {
                                root: root.name.clone(),
                                path: rel,
                                size: xfer.bytes,
                                mtime: entry.mtime,
                                sha256: xfer.sha256,
                            });
                        }
                        EntryKind::Link => {
                            skipped.push(SkippedEntry {
                                root: root.name.clone(),
                                path: rel,
                                reason: "symbolic links are not backed up".to_owned(),
                            });
                        }
                        EntryKind::Other => {
                            skipped.push(SkippedEntry {
                                root: root.name.clone(),
                                path: rel,
                                reason: "special filesystem entries are not backed up".to_owned(),
                            });
                        }
                    }
                }
            }
        }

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

        let mut files_to_push: Vec<(String, String, std::path::PathBuf)> = Vec::new();
        for file in &manifest.files {
            if !target_root_names.contains(&file.root) {
                continue;
            }
            let clean = normalize_rel(&file.path, false)?;
            let local = local_path(src_dir, &file.root, &clean)?;
            if options.verify_digests {
                let actual = sha256_file(&local)?;
                if actual != file.sha256 {
                    return Err(DataError::DigestMismatch {
                        path: format!("{}/{clean}", file.root),
                        expected: file.sha256.clone(),
                        actual,
                    });
                }
            }
            if let Some((parent, _)) = clean.rsplit_once('/') {
                add_ancestor_dirs(&file.root, parent, &mut dirs_to_make);
            }
            files_to_push.push((file.root.clone(), clean, local));
        }

        // Create directories shallowest-first so parent directories always exist before children.
        let mut ordered_dirs: Vec<(String, String)> = dirs_to_make.into_iter().collect();
        ordered_dirs.sort_by(|a, b| {
            a.1.matches('/')
                .count()
                .cmp(&b.1.matches('/').count())
                .then_with(|| a.cmp(b))
        });

        let mut dir_count = 0_usize;
        for (root, dir) in &ordered_dirs {
            match self.mkdir(root, dir).await {
                Ok(()) => dir_count += 1,
                Err(DataError::Refused(msg)) if is_already_exists(&msg) => {
                    dir_count += 1;
                }
                Err(other) => return Err(other),
            }
        }

        let mut total_bytes = 0_u64;
        for (root, rel, local) in &files_to_push {
            let xfer = self.upload_file(root, rel, local).await?;
            total_bytes = total_bytes.saturating_add(xfer.bytes);
        }

        Ok(RestoreReport {
            roots: target_root_names.into_iter().collect(),
            directories: dir_count,
            files: files_to_push.len(),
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

fn sha256_file(path: &Path) -> Result<String, DataError> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0_u8; 32 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest: [u8; 32] = hasher.finalize().into();
    Ok(hex_digest(&digest))
}
