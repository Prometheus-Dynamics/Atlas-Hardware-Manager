//! Board data over Orion files (PR C7): file explorer, bounded file editor, and verified
//! pre-reflash backup and restore.
//!
//! Speaks Orion's `file-roots` surface (`files.list`, `files.mkdir`, `files.remove`,
//! `files.rename`, plus chunked SHA-256-verified fetch and push under `roots/<root>/...`),
//! running transfers as stepped operations on [`atlas_session::Handle::long`] so short calls
//! interleave without blocking the board session.

mod backup;
mod client;
mod error;
mod path;
mod transfer;
mod wire;

pub use backup::{
    BackedUpDir, BackedUpFile, BackupManifest, BackupOptions, BackupReport, MANIFEST_FILE,
    MANIFEST_VERSION, RestoreOptions, RestoreReport, SkippedEntry,
};
pub use client::{BoardData, DEFAULT_READ_LIMIT};
pub use error::DataError;
pub use path::{ROOTS_PREFIX, normalize_rel, validate_root, wire_path};
pub use transfer::FileTransfer;
pub use wire::{Entry, EntryKind, ListPage, RootInfo};
