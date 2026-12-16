//! Stepped Orion file fetch and push adapters running through [`atlas_session::Handle::long`].

use std::fmt::Write as _;
use std::io::{Read, Seek, Write};
use std::time::Duration;

use atlas_session::{Cancel, Handle, Outcome, Step, StepError, SteppedTransfer};
use orion::files::{Fetching, FileState, Known, Pushing, Step as FileStep, Transfer};
use orion::{ClientError, Orion};

use crate::error::DataError;

/// Summary of a completed file upload or download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileTransfer {
    /// Bytes transferred and verified.
    pub bytes: u64,
    /// Lowercase hex SHA-256 of the file.
    pub sha256: String,
}

/// Formats a 32-byte SHA-256 digest as 64 lowercase hex characters.
#[must_use]
pub fn hex_digest(digest: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn classify(error: orion::Error) -> StepError {
    if error.is_lost() {
        StepError::Lost(error.to_string())
    } else {
        StepError::Failed(atlas_session::Failure::of(&error))
    }
}

struct SteppedFetch<W: Read + Write + Seek + Send + 'static> {
    fetching: Option<Fetching<W>>,
}

impl<W: Read + Write + Seek + Send + 'static> SteppedTransfer<Transfer> for SteppedFetch<W> {
    fn step(&mut self, wait: Duration) -> Result<Step<Transfer>, StepError> {
        let Some(fetching) = self.fetching.as_mut() else {
            return Err(StepError::Failed("the fetch already ended".into()));
        };
        match fetching.step(wait) {
            Ok(FileStep::Waiting | FileStep::Progress { .. } | FileStep::Stalled { .. }) => {
                Ok(Step::Progress)
            }
            Ok(FileStep::Done(transfer)) => {
                self.fetching = None;
                Ok(Step::Done(transfer))
            }
            Err(error) => {
                self.fetching = None;
                Err(classify(orion::Error::from(error)))
            }
        }
    }

    fn cancel(&mut self) {
        self.fetching = None;
    }
}

struct SteppedPush<R: Read + Seek + Send + 'static> {
    pushing: Option<Pushing<R>>,
}

impl<R: Read + Seek + Send + 'static> SteppedTransfer<Transfer> for SteppedPush<R> {
    fn step(&mut self, wait: Duration) -> Result<Step<Transfer>, StepError> {
        let Some(pushing) = self.pushing.as_mut() else {
            return Err(StepError::Failed("the push already ended".into()));
        };
        match pushing.step(wait) {
            Ok(FileStep::Waiting | FileStep::Progress { .. } | FileStep::Stalled { .. }) => {
                Ok(Step::Progress)
            }
            Ok(FileStep::Done(transfer)) => {
                self.pushing = None;
                Ok(Step::Done(transfer))
            }
            Err(ClientError::Io(error)) if error.kind() == std::io::ErrorKind::TimedOut => {
                self.pushing = None;
                Err(StepError::Failed(atlas_session::Failure::other(format!(
                    "push timed out: {error}"
                ))))
            }
            Err(error) => {
                self.pushing = None;
                Err(classify(orion::Error::from(error)))
            }
        }
    }

    fn cancel(&mut self) {
        self.pushing = None;
    }
}

/// Fetches `wire_name` from the board into `target` as a stepped long operation.
pub(crate) async fn fetch<W>(
    handle: &Handle,
    wire_name: String,
    target: W,
    bound: Option<u64>,
) -> Result<Transfer, DataError>
where
    W: Read + Write + Seek + Send + 'static,
{
    let name_for_err = wire_name.clone();
    let cancel = Cancel::new();
    let outcome = handle
        .long(&cancel, move |orion: &Orion| {
            let mut fetching = orion
                .files()
                .start_fetch(&wire_name, target, 0)
                .map_err(orion::Error::from)?;
            if let Some(limit) = bound {
                fetching = fetching.within(limit);
            }
            Ok(Box::new(SteppedFetch {
                fetching: Some(fetching),
            }) as Box<dyn SteppedTransfer<Transfer>>)
        })
        .await?;
    let transfer = match outcome {
        Outcome::Done(transfer) => transfer,
        Outcome::Cancelled => return Err(DataError::Refused("fetch cancelled".to_owned())),
    };
    if transfer.state != FileState::Committed {
        if let Some(limit) = bound
            && let Some(size) = parse_over_bound(&transfer.detail)
        {
            return Err(DataError::TooLarge {
                path: name_for_err,
                size,
                limit,
            });
        }
        let reason = if transfer.detail.is_empty() {
            format!("fetch ended in state {:?}", transfer.state)
        } else {
            transfer.detail
        };
        return Err(DataError::Refused(reason));
    }
    Ok(transfer)
}

/// Parses a 64-character lowercase/uppercase hex SHA-256 string into 32 raw bytes.
pub(crate) fn parse_hex_digest(hex: &str) -> Option<[u8; 32]> {
    let bytes = hex.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let nibble = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    };
    let mut out = [0_u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        let hi = nibble(bytes[i * 2])?;
        let lo = nibble(bytes[i * 2 + 1])?;
        *slot = (hi << 4) | lo;
    }
    Some(out)
}

/// Pushes `source` to `wire_name` on the board as a stepped long operation.
/// When `known` is provided, Orion skips its pre-push full-file hash pass.
pub(crate) async fn push<R>(
    handle: &Handle,
    wire_name: String,
    source: R,
    known: Option<Known>,
) -> Result<Transfer, DataError>
where
    R: Read + Seek + Send + 'static,
{
    let cancel = Cancel::new();
    let outcome = handle
        .long(&cancel, move |orion: &Orion| {
            let pushing = orion
                .files()
                .start_push(&wire_name, source, known)
                .map_err(orion::Error::from)?;
            Ok(Box::new(SteppedPush {
                pushing: Some(pushing),
            }) as Box<dyn SteppedTransfer<Transfer>>)
        })
        .await?;
    let transfer = match outcome {
        Outcome::Done(transfer) => transfer,
        Outcome::Cancelled => return Err(DataError::Refused("push cancelled".to_owned())),
    };
    if transfer.state != FileState::Committed {
        let reason = if transfer.detail.is_empty() {
            format!("push ended in state {:?}", transfer.state)
        } else {
            transfer.detail
        };
        return Err(DataError::Refused(reason));
    }
    Ok(transfer)
}

/// Extracts `N` from Orion's `"the file is N bytes, more than its bound of M"` refusal.
fn parse_over_bound(detail: &str) -> Option<u64> {
    let rest = detail.strip_prefix("the file is ")?;
    let bytes = rest.split_once(" bytes, more than its bound of ")?.0;
    bytes.parse().ok()
}
