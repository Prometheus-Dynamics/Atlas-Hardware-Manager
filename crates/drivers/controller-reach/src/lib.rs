//! Reaching boards plugged into a gateway (`atlas-gateway` on a robot controller or another
//! board) through the gateway's Orion node (E3).
//!
//! - [`list_behind`]: lists every board in USB boot or maskrom behind a gateway, assigning each a
//!   stable gateway path (`<gateway>/<port>`).
//! - [`select_target`]: implements the "nobody touches a board" selection rule: with exactly one
//!   board anywhere and no selector, picks it; with several, refuses and lists every board with
//!   its gateway path; with a selector, matches by gateway path, serial, or unambiguous port.
//! - [`start_flash`] / [`attach_flash`] / [`flash_behind`]: pushes the image to the gateway's
//!   cache (`atlas-gateway/<sha256>`) and starts `gateway.flash` as a detached Orion action whose
//!   result survives client disconnects and can be attached to from a fresh Orion session.
//! - [`request_usb_boot`] / [`wait_for_board`]: restarts a running board into USB boot via its
//!   own Orion action and waits for it to appear behind the gateway.

use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

use orion::Orion;
use orion::actions::{ActionCall, Finished, Outcome, Run, RunHandle, Target, Update};
use orion::files::Known;
use sha2::{Digest, Sha256};

/// Gateway file intake prefix (`crates/tools/gateway/src/receive.rs`).
pub const GATEWAY_FILE_PREFIX: &str = "atlas-gateway/";
/// Gateway resource name (`crates/tools/gateway/src/service.rs`).
pub const GATEWAY_RESOURCE: &str = "gateway";
/// Gateway detached flash action name.
pub const GATEWAY_FLASH_ACTION: &str = "gateway.flash";

/// A board in USB boot or maskrom behind an Orion gateway.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GatewayBoard {
    /// Human-readable gateway identifier (e.g., Orion node name or `host:port`).
    pub gateway_id: String,
    /// Orion address of the gateway (`orion+tcp://host:port` or local path).
    pub gateway_addr: String,
    /// USB port path on the gateway.
    pub port: String,
    /// Board serial number reported by USB boot ROM, if present.
    pub serial: Option<String>,
    /// Candidate models matched from the device catalog.
    pub models: Vec<String>,
}

impl GatewayBoard {
    /// Stable gateway path (`<gateway>/<port>`) used by `atlas ls` and `atlas flash --device`.
    pub fn path(&self) -> String {
        format!("{}/{}", self.gateway_id, self.port)
    }

    /// Returns `true` if `selector` matches this board's gateway path, serial, or exact port.
    pub fn matches(&self, selector: &str) -> bool {
        self.path() == selector || self.serial.as_deref() == Some(selector) || self.port == selector
    }
}

/// Errors returned when selecting a target board across gateways.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SelectError {
    /// No board is in USB boot or maskrom behind any reachable gateway.
    #[error("no board in USB boot or maskrom behind any gateway")]
    NoneAvailable,
    /// Multiple boards are available and no `--device` selector was supplied.
    #[error("multiple boards in USB boot; pass --device with one of: {}", format_board_list(.0))]
    Ambiguous(Vec<GatewayBoard>),
    /// A selector matched no board (or matched more than one ambiguously).
    #[error("no board matched {selector:?}; available: {}", format_board_list(.available))]
    NotFound {
        selector: String,
        available: Vec<GatewayBoard>,
    },
}

fn format_board_list(boards: &[GatewayBoard]) -> String {
    boards
        .iter()
        .map(|b| match &b.serial {
            Some(serial) => format!("{} (serial {serial})", b.path()),
            None => b.path(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Errors returned by gateway flash and reboot operations.
#[derive(Debug, thiserror::Error)]
pub enum ReachError {
    /// Reading or hashing the local image file failed.
    #[error("image {path}: {why}")]
    Image { path: String, why: String },
    /// Pushing the image to the gateway's cache failed.
    #[error("pushing image to gateway: {0}")]
    Push(String),
    /// Starting or waiting on an Orion action failed.
    #[error("gateway action: {0}")]
    Action(String),
    /// The gateway refused or failed the flash.
    #[error("flash failed ({outcome}): {detail}")]
    FlashFailed { outcome: String, detail: String },
    /// Timed out waiting for a board to appear behind the gateway.
    #[error("timed out waiting for board behind gateway after {0:?}")]
    Timeout(Duration),
}

/// Handle to a detached flash running on a gateway. Can be used across reconnects via
/// [`attach_flash`].
#[derive(Clone, Debug)]
pub struct DetachedFlash {
    /// Orion detached run handle, used to reattach on a fresh session.
    pub handle: RunHandle,
    /// SHA-256 hex digest of the flashed image.
    pub digest: String,
    /// Target USB port on the gateway.
    pub port: String,
    /// The latest progress the gateway reported while the handle was awaited. A short flash can
    /// report all of its progress then, and [`wait_flash`] would see only its end: before, this
    /// progress was dropped.
    pub progress: Option<FlashProgress>,
}

/// Progress update emitted during a gateway flash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlashProgress {
    /// Percentage (0..=100) reported by the gateway loader.
    pub percent: u8,
    /// Human-readable step text.
    pub detail: String,
}

/// Lists every board currently in USB boot or maskrom behind `orion`.
///
/// # Errors
///
/// Returns an error string if the gateway's node facts or resources cannot be read.
pub fn list_behind(
    orion: &Orion,
    gateway_id: &str,
    gateway_addr: &str,
) -> Result<Vec<GatewayBoard>, String> {
    let desc = atlas_controller_info::read(orion)?;
    let gw_name = if gateway_id.is_empty() {
        desc.node.name.clone()
    } else {
        gateway_id.to_string()
    };
    Ok(desc
        .boards
        .into_iter()
        .map(|b| GatewayBoard {
            gateway_id: gw_name.clone(),
            gateway_addr: gateway_addr.to_string(),
            port: b.port,
            serial: b.serial,
            models: b.models,
        })
        .collect())
}

/// Selects a single target board from `boards` using an optional `selector` (gateway path
/// `<gateway>/<port>`, serial, or unambiguous port).
///
/// # Errors
///
/// - [`SelectError::NoneAvailable`] if `boards` is empty.
/// - [`SelectError::Ambiguous`] if `selector` is `None` and more than one board is present, or if
///   a port-only selector matches boards on multiple gateways.
/// - [`SelectError::NotFound`] if `selector` matches no board.
pub fn select_target<'a>(
    boards: &'a [GatewayBoard],
    selector: Option<&str>,
) -> Result<&'a GatewayBoard, SelectError> {
    if boards.is_empty() {
        return Err(SelectError::NoneAvailable);
    }
    let Some(sel) = selector else {
        return match boards {
            [only] => Ok(only),
            many => Err(SelectError::Ambiguous(many.to_vec())),
        };
    };
    let matches: Vec<&GatewayBoard> = boards.iter().filter(|b| b.matches(sel)).collect();
    match matches.as_slice() {
        [only] => Ok(*only),
        [] => Err(SelectError::NotFound {
            selector: sel.to_string(),
            available: boards.to_vec(),
        }),
        many => Err(SelectError::Ambiguous(
            many.iter().map(|b| (*b).clone()).collect(),
        )),
    }
}

/// Computes `(byte_size, sha256_bytes, sha256_hex)` for a local image file.
///
/// # Errors
///
/// Returns [`ReachError::Image`] if the file cannot be read.
pub fn hash_image(path: &Path) -> Result<(u64, [u8; 32], String), ReachError> {
    let mut file = std::fs::File::open(path).map_err(|e| ReachError::Image {
        path: path.display().to_string(),
        why: e.to_string(),
    })?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf).map_err(|e| ReachError::Image {
            path: path.display().to_string(),
            why: e.to_string(),
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    let digest: [u8; 32] = hasher.finalize().into();
    let hex = hex::encode(digest);
    Ok((total, digest, hex))
}

/// Pushes `image` to the gateway's file cache (`atlas-gateway/<sha256>`) and returns its hex
/// SHA-256 digest.
///
/// # Errors
///
/// Returns [`ReachError::Image`] if the image cannot be read or [`ReachError::Push`] if Orion
/// refuses the transfer.
pub fn push_image(
    orion: &Orion,
    image: &Path,
    mut on_bytes: impl FnMut(u64, u64),
) -> Result<String, ReachError> {
    let (size, digest, hex) = hash_image(image)?;
    let dest = format!("{GATEWAY_FILE_PREFIX}{hex}");
    let known = Known { size, digest };
    orion
        .files()
        .push_file(&dest, image, Some(known), |sent, total| {
            on_bytes(sent, total);
        })
        .map_err(|e| ReachError::Push(e.to_string()))?;
    Ok(hex)
}

/// Starts a detached `gateway.flash` action for `port` using an image already present in the
/// gateway's cache under `digest` (64-hex SHA-256).
///
/// Returns the running Orion [`Run`] and its [`DetachedFlash`] handle once the gateway accepts
/// the action. Dropping the [`Run`] or disconnecting the Orion session does NOT stop the flash;
/// call [`attach_flash`] from a new session with `detached.handle` to read progress and result.
///
/// # Errors
///
/// Returns [`ReachError::Action`] if the gateway refuses to start the flash.
pub fn start_flash_by_digest(
    orion: &Orion,
    port: &str,
    digest: &str,
    deadline: Duration,
) -> Result<(Run, DetachedFlash), ReachError> {
    let deadline_ms = u64::try_from(deadline.as_millis()).unwrap_or(u64::MAX);
    let args = serde_json::json!({
        "port": port,
        "digest": digest,
        "deadline_ms": deadline_ms,
    })
    .to_string();
    let target = GATEWAY_RESOURCE
        .parse()
        .map_err(|e| ReachError::Action(format!("invalid gateway resource name: {e}")))?;
    let mut run = orion
        .run(&ActionCall {
            name: GATEWAY_FLASH_ACTION,
            target: Target::Resource(target),
            args: args.as_bytes(),
            deadline_ms,
            detached: true,
        })
        .map_err(|e| ReachError::Action(e.to_string()))?;

    // Wait briefly for the gateway's first message carrying the detached RunHandle.
    let wait_start = Instant::now();
    let handle_timeout = Duration::from_secs(10);
    let mut progress = None;
    while run.handle().is_none() {
        match run.poll().map_err(|e| ReachError::Action(e.to_string()))? {
            Some(Update::Finished(done)) => {
                return Err(finished_to_err(done));
            }
            Some(Update::Doing(doing)) => {
                progress = Some(FlashProgress {
                    percent: doing.percent,
                    detail: doing.message,
                });
            }
            None => {
                if wait_start.elapsed() >= handle_timeout {
                    return Err(ReachError::Action(
                        "timed out waiting for gateway to assign a detached run handle".into(),
                    ));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
    let handle = run
        .handle()
        .ok_or_else(|| ReachError::Action("gateway did not assign a detached run handle".into()))?;
    let detached = DetachedFlash {
        handle,
        digest: digest.to_string(),
        port: port.to_string(),
        progress,
    };
    Ok((run, detached))
}

/// Pushes `image` to the gateway's cache and starts a detached `gateway.flash` action.
///
/// # Errors
///
/// Returns [`ReachError`] if hashing, pushing, or starting the action fails.
pub fn start_flash(
    orion: &Orion,
    port: &str,
    image: &Path,
    deadline: Duration,
    on_bytes: impl FnMut(u64, u64),
) -> Result<(Run, DetachedFlash), ReachError> {
    let digest = push_image(orion, image, on_bytes)?;
    start_flash_by_digest(orion, port, &digest, deadline)
}

/// Reattaches to an already-started detached flash on a (possibly new) Orion session.
///
/// # Errors
///
/// Returns [`ReachError::Action`] if the handle is unknown or the session cannot attach.
pub fn attach_flash(orion: &Orion, handle: RunHandle) -> Result<Run, ReachError> {
    orion
        .attach_handle(handle)
        .map_err(|e| ReachError::Action(e.to_string()))
}

/// Drives a running or reattached gateway flash [`Run`] to completion, invoking `on_progress`
/// for each progress update from the gateway.
///
/// # Errors
///
/// Returns [`ReachError::FlashFailed`] if the gateway reports a non-success outcome, or
/// [`ReachError::Action`] if polling fails or exceeds `timeout`.
pub fn wait_flash(
    mut run: Run,
    timeout: Duration,
    mut on_progress: impl FnMut(FlashProgress),
) -> Result<Finished, ReachError> {
    let start = Instant::now();
    loop {
        match run.poll().map_err(|e| ReachError::Action(e.to_string()))? {
            Some(Update::Doing(doing)) => {
                on_progress(FlashProgress {
                    percent: doing.percent,
                    detail: doing.message,
                });
            }
            Some(Update::Finished(finished)) => {
                if finished.outcome == Outcome::Succeeded {
                    return Ok(finished);
                }
                return Err(finished_to_err(finished));
            }
            None => {
                if start.elapsed() >= timeout {
                    return Err(ReachError::Timeout(timeout));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/// Convenience wrapper: pushes `image`, starts `gateway.flash`, and waits for completion.
///
/// # Errors
///
/// Returns [`ReachError`] if pushing, starting, or waiting fails.
pub fn flash_behind(
    orion: &Orion,
    port: &str,
    image: &Path,
    deadline: Duration,
    on_bytes: impl FnMut(u64, u64),
    on_progress: impl FnMut(FlashProgress),
) -> Result<Finished, ReachError> {
    let (run, _detached) = start_flash(orion, port, image, deadline, on_bytes)?;
    wait_flash(run, deadline, on_progress)
}

/// Sends a running board into USB boot by invoking its `usb-boot` action on `board_orion`
/// (resource `resource_name`, e.g., `"system"` or `"board"`).
///
/// # Errors
///
/// Returns [`ReachError::Action`] if the action call fails or is refused.
pub fn request_usb_boot(
    board_orion: &Orion,
    resource_name: &str,
    action_name: &str,
    timeout: Duration,
) -> Result<(), ReachError> {
    let target = resource_name
        .parse()
        .map_err(|e| ReachError::Action(format!("invalid resource name {resource_name:?}: {e}")))?;
    let deadline_ms = u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX);
    let mut run = board_orion
        .run(&ActionCall {
            name: action_name,
            target: Target::Resource(target),
            args: b"{}",
            deadline_ms,
            detached: false,
        })
        .map_err(|e| ReachError::Action(e.to_string()))?;
    let finished = run
        .finish(timeout)
        .map_err(|e| ReachError::Action(e.to_string()))?;
    if finished.outcome == Outcome::Succeeded {
        Ok(())
    } else {
        Err(finished_to_err(finished))
    }
}

/// Polls `gateway_orion` until a board matching `expected_serial` (or any board if `None`)
/// appears in USB boot behind the gateway.
///
/// # Errors
///
/// Returns [`ReachError::Timeout`] if no matching board appears within `timeout`.
pub fn wait_for_board(
    gateway_orion: &Orion,
    gateway_id: &str,
    gateway_addr: &str,
    expected_serial: Option<&str>,
    timeout: Duration,
) -> Result<GatewayBoard, ReachError> {
    let start = Instant::now();
    loop {
        if let Ok(boards) = list_behind(gateway_orion, gateway_id, gateway_addr) {
            if let Some(serial) = expected_serial {
                if let Some(found) = boards
                    .into_iter()
                    .find(|b| b.serial.as_deref() == Some(serial))
                {
                    return Ok(found);
                }
            } else if let Some(first) = boards.into_iter().next() {
                return Ok(first);
            }
        }
        if start.elapsed() >= timeout {
            return Err(ReachError::Timeout(timeout));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn finished_to_err(finished: Finished) -> ReachError {
    ReachError::FlashFailed {
        outcome: format!("{:?}", finished.outcome),
        detail: finished.detail,
    }
}
