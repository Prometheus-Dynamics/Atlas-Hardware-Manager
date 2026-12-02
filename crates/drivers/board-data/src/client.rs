//! Explorer and editor operations on a board's Orion file roots.

use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use atlas_session::{CALL_WAIT, Handle};
use orion::Orion;
use orion::actions::{ActionCall, Outcome, Target};
use orion::files::Known;
use sha2::{Digest, Sha256};

use crate::error::DataError;
use crate::path::wire_path;
use crate::transfer::{self, FileTransfer, hex_digest};
use crate::wire::{Entry, RootInfo, parse_list_page, parse_roots};

const ACTION_LIST: &str = "files.list";
const ACTION_MKDIR: &str = "files.mkdir";
const ACTION_REMOVE: &str = "files.remove";
const ACTION_RENAME: &str = "files.rename";
const IO_BUF_BYTES: usize = 128 * 1024;

/// Default upper bound for in-memory editor reads (4 MiB).
pub const DEFAULT_READ_LIMIT: u64 = 4 * 1024 * 1024;

/// A board's data roots reached over its Orion session.
#[derive(Clone, Debug)]
pub struct BoardData {
    handle: Handle,
}

impl BoardData {
    /// Creates a board data client over an existing Orion session [`Handle`].
    #[must_use]
    pub const fn new(handle: Handle) -> Self {
        Self { handle }
    }

    /// Returns the underlying session handle.
    #[must_use]
    pub const fn handle(&self) -> &Handle {
        &self.handle
    }

    async fn run_action(&self, name: &str, args: &str) -> Result<String, DataError> {
        let action_name = name.to_owned();
        let arg_bytes = args.as_bytes().to_vec();
        let finished = self
            .handle
            .with_client(move |orion: &Orion| {
                let node: orion::types::NodeName = orion.node()?.name.parse().map_err(|_| {
                    orion::Error::from(orion::ClientError::Protocol("bad node name"))
                })?;
                let deadline_ms = u32::try_from(CALL_WAIT.as_millis()).unwrap_or(u32::MAX);
                let mut run = orion.run(&ActionCall {
                    name: &action_name,
                    target: Target::Node(node),
                    args: &arg_bytes,
                    deadline_ms: u64::from(deadline_ms),
                    detached: false,
                })?;
                Ok(run.finish(CALL_WAIT)?)
            })
            .await?;
        if finished.outcome != Outcome::Succeeded {
            let reason = if finished.detail.is_empty() {
                format!("{name} ended as {:?}", finished.outcome)
            } else {
                finished.detail
            };
            return Err(DataError::Refused(reason));
        }
        String::from_utf8(finished.output)
            .map_err(|_| DataError::BadFormat(format!("{name} returned non-UTF-8 output")))
    }

    /// Lists every file root the board exposes (`app`, `calibrations`, `logs`, ...).
    pub async fn roots(&self) -> Result<Vec<RootInfo>, DataError> {
        let output = self.run_action(ACTION_LIST, "").await?;
        parse_roots(&output)
    }

    /// Lists every entry inside `dir` of `root` (pass `""` for the root directory itself),
    /// automatically following `more` pagination pages.
    pub async fn list(&self, root: &str, dir: &str) -> Result<Vec<Entry>, DataError> {
        let target = wire_path(root, dir, true)?;
        let mut all = Vec::new();
        let mut after: Option<String> = None;
        loop {
            let args = match &after {
                Some(cursor) => format!("{target} {cursor}"),
                None => target.clone(),
            };
            let output = self.run_action(ACTION_LIST, &args).await?;
            let page = parse_list_page(&output)?;
            let last_wire = page.entries.last().map(|e| e.wire_name.clone());
            all.extend(page.entries);
            if !page.more {
                break;
            }
            let Some(cursor) = last_wire else {
                return Err(DataError::BadFormat(format!(
                    "files.list {target} returned `more` with an empty page"
                )));
            };
            if after.as_deref() == Some(cursor.as_str()) {
                return Err(DataError::BadFormat(format!(
                    "files.list {target} pagination cursor did not advance past `{cursor}`"
                )));
            }
            after = Some(cursor);
        }
        Ok(all)
    }

    /// Creates a directory at `path` inside `root` (its parent directory must already exist).
    pub async fn mkdir(&self, root: &str, path: &str) -> Result<(), DataError> {
        let target = wire_path(root, path, false)?;
        let _ = self.run_action(ACTION_MKDIR, &target).await?;
        Ok(())
    }

    /// Removes a file, symlink, or empty directory at `path` inside `root`.
    pub async fn remove(&self, root: &str, path: &str) -> Result<(), DataError> {
        let target = wire_path(root, path, false)?;
        let _ = self.run_action(ACTION_REMOVE, &target).await?;
        Ok(())
    }

    /// Renames `from` to `to` within `root`. Existing targets are overwritten only when `replace`
    /// is `true`.
    pub async fn rename(
        &self,
        root: &str,
        from: &str,
        to: &str,
        replace: bool,
    ) -> Result<(), DataError> {
        let src = wire_path(root, from, false)?;
        let dst = wire_path(root, to, false)?;
        let args = if replace {
            format!("{src} {dst} replace")
        } else {
            format!("{src} {dst}")
        };
        let _ = self.run_action(ACTION_RENAME, &args).await?;
        Ok(())
    }

    /// Reads a file from `root` into memory, refusing any file larger than `max_bytes`.
    pub async fn read_bytes(
        &self,
        root: &str,
        path: &str,
        max_bytes: u64,
    ) -> Result<Vec<u8>, DataError> {
        let target = wire_path(root, path, false)?;
        let buf = SharedCursor::new();
        let writer = buf.clone();
        let _transfer = transfer::fetch(&self.handle, target, writer, Some(max_bytes)).await?;
        Ok(buf.into_bytes())
    }

    /// Reads a UTF-8 text file from `root` into memory, bounded by `max_bytes`.
    pub async fn read_text(
        &self,
        root: &str,
        path: &str,
        max_bytes: u64,
    ) -> Result<String, DataError> {
        let target = wire_path(root, path, false)?;
        let bytes = self.read_bytes(root, path, max_bytes).await?;
        String::from_utf8(bytes).map_err(|_| DataError::NotUtf8 { path: target })
    }

    /// Atomically writes `bytes` to `path` inside `root` over Orion files.
    pub async fn write_bytes(
        &self,
        root: &str,
        path: &str,
        bytes: &[u8],
    ) -> Result<FileTransfer, DataError> {
        let target = wire_path(root, path, false)?;
        let digest: [u8; 32] = Sha256::digest(bytes).into();
        let known = Known {
            size: bytes.len() as u64,
            digest,
        };
        let transfer = transfer::push(
            &self.handle,
            target,
            Cursor::new(bytes.to_vec()),
            Some(known),
        )
        .await?;
        Ok(FileTransfer {
            bytes: transfer.received,
            sha256: hex_digest(&transfer.digest),
        })
    }

    /// Atomically writes UTF-8 `text` to `path` inside `root` over Orion files.
    pub async fn write_text(
        &self,
        root: &str,
        path: &str,
        text: &str,
    ) -> Result<FileTransfer, DataError> {
        self.write_bytes(root, path, text.as_bytes()).await
    }

    /// Streams a file from the board directly to `dest` on disk (temp file + atomic rename).
    pub async fn download_file(
        &self,
        root: &str,
        path: &str,
        dest: &Path,
    ) -> Result<FileTransfer, DataError> {
        self.download_file_hint(root, path, dest, None).await
    }

    /// Downloads a file to `dest`, using an in-memory buffer when `size_hint` is within
    /// [`DEFAULT_READ_LIMIT`] to avoid intermediate chunk writes, seeks, and read-back syscalls
    /// during Orion's digest verification.
    pub(crate) async fn download_file_hint(
        &self,
        root: &str,
        path: &str,
        dest: &Path,
        size_hint: Option<u64>,
    ) -> Result<FileTransfer, DataError> {
        let target = wire_path(root, path, false)?;
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let part = temp_part_path(dest);
        if let Some(hint) = size_hint
            && hint <= DEFAULT_READ_LIMIT
        {
            let cap = usize::try_from(hint).unwrap_or(0);
            let buf = SharedCursor::with_capacity(cap);
            let writer = buf.clone();
            let transfer = transfer::fetch(&self.handle, target, writer, None).await?;
            let bytes = buf.into_bytes();
            if let Err(err) =
                std::fs::write(&part, &bytes).and_then(|()| std::fs::rename(&part, dest))
            {
                let _ = std::fs::remove_file(&part);
                return Err(err.into());
            }
            return Ok(FileTransfer {
                bytes: transfer.received,
                sha256: hex_digest(&transfer.digest),
            });
        }
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&part)?;
        let result = transfer::fetch(&self.handle, target, file, None).await;
        match result {
            Ok(transfer) => {
                std::fs::rename(&part, dest)?;
                Ok(FileTransfer {
                    bytes: transfer.received,
                    sha256: hex_digest(&transfer.digest),
                })
            }
            Err(error) => {
                let _ = std::fs::remove_file(&part);
                Err(error)
            }
        }
    }

    /// Streams a local file `src` directly to `path` inside `root` without buffering it in memory.
    pub async fn upload_file(
        &self,
        root: &str,
        path: &str,
        src: &Path,
    ) -> Result<FileTransfer, DataError> {
        self.upload_file_known(root, path, src, None).await
    }

    /// Uploads `src` to `path` inside `root` with a buffered reader and optional pre-computed
    /// `Known` size + SHA-256 (skipping Orion's pre-push hash pass).
    pub(crate) async fn upload_file_known(
        &self,
        root: &str,
        path: &str,
        src: &Path,
        known: Option<Known>,
    ) -> Result<FileTransfer, DataError> {
        let target = wire_path(root, path, false)?;
        let file = std::fs::File::open(src)?;
        let reader = BufReader::with_capacity(IO_BUF_BYTES, file);
        let transfer = transfer::push(&self.handle, target, reader, known).await?;
        Ok(FileTransfer {
            bytes: transfer.received,
            sha256: hex_digest(&transfer.digest),
        })
    }
}

fn temp_part_path(dest: &Path) -> std::path::PathBuf {
    let mut name = dest
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".atlas-part");
    dest.with_file_name(name)
}

#[derive(Clone)]
struct SharedCursor(Arc<Mutex<Cursor<Vec<u8>>>>);

impl SharedCursor {
    fn new() -> Self {
        Self::with_capacity(0)
    }

    fn with_capacity(capacity: usize) -> Self {
        Self(Arc::new(Mutex::new(Cursor::new(Vec::with_capacity(
            capacity,
        )))))
    }

    fn into_bytes(self) -> Vec<u8> {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(guard.get_mut())
    }
}

impl Read for SharedCursor {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).read(buf)
    }
}

impl Write for SharedCursor {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).flush()
    }
}

impl Seek for SharedCursor {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).seek(pos)
    }
}
