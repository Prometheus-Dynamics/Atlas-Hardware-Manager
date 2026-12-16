//! The gateway on Orion: its resources, its flash action and its file receiver, turned by one thread.
//!
//! Orion's session is single-threaded, so [`Gateway::turn`] does everything in order: it rescans the
//! USB, publishes and withdraws boards, takes the files pushed to it, starts the flashes asked for and
//! reports what the running ones have done. A flash runs on its own thread ([`crate::job`]) and is not
//! tied to the session that asked for it.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use atlas_catalog::Catalog;
use atlas_usb::DeviceSummary;
use orion::Orion;
use orion::actions::{Admits, Outcome, Policy, Registration, Request};
use orion::files::{FileState, Handed, Sink};
use orion::provider::{Resource, ResourceState};

use crate::boards::{self, BOARD_KIND, Board};
use crate::cache::{ImageCache, is_digest};
use crate::job::{Event, Flasher, Job, JobOutcome};
use crate::receive::{PREFIX, Receiver};

/// The resource the gateway itself is published as.
pub const GATEWAY_RESOURCE: &str = "gateway";
/// Its kind, in the provider's words.
pub const GATEWAY_KIND: &str = "atlas.gateway";
/// Its flash action: `gateway.flash`.
pub const FLASH: &str = "flash";
/// How long the gateway keeps a flash's detached run for a session that is between connections.
pub const KEEP: Duration = Duration::from_secs(60);

/// Lists the USB devices on this gateway, now.
pub type ScanFn = Box<dyn FnMut() -> Vec<DeviceSummary>>;

/// What the gateway is told at start.
#[derive(Clone, Debug)]
pub struct Config {
    /// The image cache's directory.
    pub cache_dir: PathBuf,
    /// The cache's bound, in bytes.
    pub cache_max: u64,
    /// The catalog that recognises boards by their USB ids.
    pub catalog: Catalog,
}

struct Running {
    job: Job,
    digest: String,
}

/// The gateway, on one Orion session.
pub struct Gateway {
    orion: Orion,
    scan: ScanFn,
    catalog: Catalog,
    flasher: Arc<dyn Flasher>,
    gateway: Resource,
    boards: BTreeMap<String, (Board, Resource)>,
    /// The file intake. `None` when the node refuses a file receiver (see [`Gateway::intake_refusal`]).
    intake: Option<Sink>,
    intake_refusal: Option<String>,
    receiver: Receiver,
    running: BTreeMap<u64, Running>,
}

impl std::fmt::Debug for Gateway {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gateway")
            .field("boards", &self.boards.keys().collect::<Vec<_>>())
            .field("running", &self.running.len())
            .finish_non_exhaustive()
    }
}

/// Tells the sender where its transfer is.
fn answer(
    sink: &Sink,
    transfer: u64,
    received: u64,
    state: FileState,
    detail: &str,
) -> Result<(), String> {
    sink.status(transfer, received, state, detail)
        .map_err(|error| error.to_string())
}

/// Who may start a flash: the operator and the root, as the board's own actions are.
pub fn flash_policy() -> Policy {
    Policy::new(Admits::ROOT.and(Admits::OPERATOR))
}

impl Gateway {
    /// Starts the gateway on `orion`: opens the cache, publishes the gateway resource with its flash
    /// action, and starts receiving images.
    ///
    /// # Errors
    ///
    /// If the cache cannot be opened, or Orion refuses the resource, the action or the file receiver.
    pub fn start(
        orion: Orion,
        config: Config,
        scan: ScanFn,
        flasher: Arc<dyn Flasher>,
    ) -> Result<Self, String> {
        let cache = ImageCache::open(&config.cache_dir, config.cache_max)
            .map_err(|error| format!("the image cache: {error}"))?;
        let mut describing = orion
            .provider()
            .resource(GATEWAY_RESOURCE, GATEWAY_KIND)
            .map_err(|error| error.to_string())?;
        describing = describing.label("role", "usb gateway");
        describing
            .action_kept(
                FLASH,
                "Flash a board in USB boot behind this gateway from an image in its cache.",
                flash_policy(),
                KEEP,
            )
            .map_err(|error| error.to_string())?;
        let gateway = describing
            .publish(ResourceState::Ready)
            .map_err(|error| error.to_string())?;
        // A node that refuses a file receiver still serves its boards and flashes: the images are then
        // the ones already in the cache, and the refusal is said, not hidden.
        let (intake, intake_refusal) = match orion.files().sink(PREFIX) {
            Ok(sink) => (Some(sink), None),
            Err(error) => (None, Some(format!("the file receiver: {error}"))),
        };
        Ok(Self {
            orion,
            scan,
            catalog: config.catalog,
            flasher,
            gateway,
            boards: BTreeMap::new(),
            intake,
            intake_refusal,
            receiver: Receiver::new(cache),
            running: BTreeMap::new(),
        })
    }

    /// Why the node gave the gateway no file intake, if it did.
    pub fn intake_refusal(&self) -> Option<&str> {
        self.intake_refusal.as_deref()
    }

    /// The boards published now, by port.
    pub fn board_ports(&self) -> Vec<String> {
        self.boards.keys().cloned().collect()
    }

    /// The image cache, for the caller to inspect.
    pub fn cache(&mut self) -> &mut ImageCache {
        self.receiver.cache()
    }

    /// One turn: lets Orion's frames in for up to `wait`, then rescans the boards, takes pushed files,
    /// starts the flashes asked for, and reports the running ones.
    ///
    /// # Errors
    ///
    /// If Orion's session is lost or refuses a publish or a withdraw.
    pub fn turn(&mut self, wait: Duration) -> Result<(), String> {
        self.orion.pump(wait).map_err(|error| error.to_string())?;
        self.rescan()?;
        self.take_files()?;
        self.take_requests()?;
        self.report_jobs()
    }

    fn rescan(&mut self) -> Result<(), String> {
        let devices = (self.scan)();
        let now = boards::scan(&devices, &self.catalog);
        let known: BTreeMap<String, Board> = self
            .boards
            .iter()
            .map(|(port, (board, _))| (port.clone(), board.clone()))
            .collect();
        let change = boards::changes(&known, &now);
        for port in change.gone {
            if let Some((_, resource)) = self.boards.remove(&port) {
                resource.withdraw().map_err(|error| error.to_string())?;
            }
        }
        for board in change.appeared {
            let resource = self.publish_board(&board)?;
            self.boards.insert(board.port.clone(), (board, resource));
        }
        Ok(())
    }

    fn publish_board(&self, board: &Board) -> Result<Resource, String> {
        let mut describing = self
            .orion
            .provider()
            .resource(&board.resource_name(), BOARD_KIND)
            .map_err(|error| error.to_string())?
            .label("port", &board.port)
            .label(
                "usb",
                &format!("{:04x}:{:04x}", board.vendor, board.product),
            )
            .label("models", &board.models.join(","));
        if let Some(serial) = &board.serial {
            describing = describing.label("serial", serial);
        }
        describing
            .publish(ResourceState::Ready)
            .map_err(|error| error.to_string())
    }

    fn take_files(&mut self) -> Result<(), String> {
        let Some(sink) = self.intake.as_mut() else {
            return Ok(());
        };
        while let Some(handed) = sink
            .next(Duration::ZERO)
            .map_err(|error| error.to_string())?
        {
            match handed {
                Handed::Begin {
                    transfer,
                    destination,
                    size,
                    digest,
                } => match self.receiver.begin(transfer, &destination, size, digest) {
                    Ok(have) => answer(sink, transfer, have, FileState::Receiving, "")?,
                    Err(why) => answer(sink, transfer, 0, FileState::Rejected, &why)?,
                },
                Handed::Chunk {
                    transfer,
                    offset,
                    data,
                } => match self.receiver.chunk(transfer, offset, &data) {
                    Ok(have) => answer(sink, transfer, have, FileState::Receiving, "")?,
                    Err(why) => answer(sink, transfer, 0, FileState::Rejected, &why)?,
                },
                Handed::Commit { transfer } => match self.receiver.commit(transfer) {
                    Ok(committed) => {
                        answer(sink, transfer, committed.size, FileState::Committed, "")?
                    }
                    Err(why) => answer(sink, transfer, 0, FileState::Rejected, &why)?,
                },
            }
        }
        Ok(())
    }

    fn take_requests(&mut self) -> Result<(), String> {
        loop {
            let Some(registration) = self.gateway.requests() else {
                return Ok(());
            };
            let request = registration.poll().map_err(|error| error.to_string())?;
            let Some(request) = request else {
                return Ok(());
            };
            match request {
                Request::Run {
                    call, args, kept, ..
                } => self.start_flash(call, &args, kept)?,
                Request::Cancel { call, .. } => {
                    if let Some(running) = self.running.get(&call) {
                        running.job.cancel();
                    }
                }
                Request::CallerGone { .. } => {}
            }
        }
    }

    fn registration(&mut self) -> Result<&mut Registration, String> {
        self.gateway
            .requests()
            .ok_or_else(|| "the gateway has no flash action registered".to_string())
    }

    fn reject(&mut self, call: u64, why: &str) -> Result<(), String> {
        self.registration()?
            .finish(call, Outcome::Rejected, &[], why)
            .map_err(|error| error.to_string())
    }

    fn start_flash(&mut self, call: u64, args: &[u8], kept: bool) -> Result<(), String> {
        if kept {
            // A flash this process did not start: its job is gone with the process that ran it.
            return self
                .registration()?
                .finish(
                    call,
                    Outcome::Failed,
                    &[],
                    "the gateway restarted during the flash: the board may need it again",
                )
                .map_err(|error| error.to_string());
        }
        let parsed: serde_json::Value = match serde_json::from_slice(args) {
            Ok(value) => value,
            Err(error) => {
                return self.reject(call, &format!("the arguments are not JSON: {error}"));
            }
        };
        let port = parsed["port"].as_str().unwrap_or_default().to_string();
        let digest = parsed["digest"].as_str().unwrap_or_default().to_string();
        let deadline_ms = parsed["deadline_ms"].as_u64().unwrap_or(0);
        if !self.boards.contains_key(&port) {
            return self.reject(call, &format!("no board in USB boot at port {port:?}"));
        }
        if !is_digest(&digest) || !self.receiver.cache().contains(&digest) {
            return self.reject(
                call,
                "the image is not in the gateway's cache: push it first",
            );
        }
        let image = self
            .receiver
            .cache()
            .get(&digest)
            .ok_or_else(|| "the image left the cache".to_string())?;
        self.receiver.cache().pin(&digest);
        let deadline = (deadline_ms > 0).then(|| Duration::from_millis(deadline_ms));
        let job = Job::start(Arc::clone(&self.flasher), &port, image, deadline);
        self.registration()?
            .progress(call, 0, "started", &[])
            .map_err(|error| error.to_string())?;
        self.running.insert(call, Running { job, digest });
        Ok(())
    }

    fn report_jobs(&mut self) -> Result<(), String> {
        let calls: Vec<u64> = self.running.keys().copied().collect();
        for call in calls {
            while let Some(event) = self.running.get_mut(&call).and_then(|r| r.job.poll()) {
                match event {
                    Event::Progress(percent, message) => {
                        self.registration()?
                            .progress(call, percent, &message, &[])
                            .map_err(|error| error.to_string())?;
                    }
                    Event::Done(outcome) => {
                        if let Some(done) = self.running.remove(&call) {
                            self.receiver.cache().unpin(&done.digest);
                        }
                        let (code, detail) = match &outcome {
                            JobOutcome::Succeeded => (Outcome::Succeeded, String::new()),
                            JobOutcome::Failed(why) => (Outcome::Failed, why.clone()),
                            JobOutcome::TimedOut => {
                                (Outcome::TimedOut, "the flash passed its deadline".into())
                            }
                            JobOutcome::Cancelled => (Outcome::Cancelled, String::new()),
                        };
                        self.registration()?
                            .finish(call, code, &[], &detail)
                            .map_err(|error| error.to_string())?;
                        break;
                    }
                }
            }
        }
        Ok(())
    }
}
