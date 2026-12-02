//! Errors returned by board data operations.

use atlas_session::SessionError;
use thiserror::Error;

/// Why a board data operation did not succeed.
#[derive(Debug, Error)]
pub enum DataError {
    /// The Orion session could not complete the request (node gone or transport failure).
    #[error("{0}")]
    Session(#[from] SessionError),
    /// The board refused the operation, carrying the board's own words.
    #[error("board refused: {0}")]
    Refused(String),
    /// A root name or relative path was invalid or attempted traversal.
    #[error("invalid path: {0}")]
    BadPath(String),
    /// The board's listing output or a local backup manifest was malformed.
    #[error("malformed data: {0}")]
    BadFormat(String),
    /// A file exceeded the caller's read bound.
    #[error("{path} is {size} bytes, exceeding the {limit}-byte limit")]
    TooLarge {
        /// Wire path requested on the board.
        path: String,
        /// Actual or reported size in bytes.
        size: u64,
        /// Caller's maximum allowed size.
        limit: u64,
    },
    /// A file read as text was not valid UTF-8.
    #[error("{path} is not valid UTF-8 text")]
    NotUtf8 {
        /// Wire path requested on the board.
        path: String,
    },
    /// A backed-up file's SHA-256 did not match its manifest during restore.
    #[error("backup digest mismatch for {path}: expected {expected}, got {actual}")]
    DigestMismatch {
        /// Relative path inside the backup.
        path: String,
        /// Expected hex SHA-256 from the backup manifest.
        expected: String,
        /// Actual hex SHA-256 read from disk.
        actual: String,
    },
    /// The local filesystem failed while reading or writing a backup or file.
    #[error("local I/O error: {0}")]
    Io(#[from] std::io::Error),
}
