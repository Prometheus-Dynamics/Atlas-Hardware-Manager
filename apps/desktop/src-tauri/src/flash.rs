//! The flash flow (F5): a first-flash image onto a board in its boot ROM, or onto a removable disk.
//!
//! What runs here is what the libraries do today, and nothing is shown as done that did not run:
//!
//! - **The image.** The person chooses a first-flash image ([`crate::board::Picker`]); it is read
//!   in one pass by `atlas-image` ([`atlas_image::flash_manifest`]), which names the board it was
//!   built for, its raw size and digest, and whether it carries a signing record. An image that
//!   names no board is refused with the library's own words.
//! - **The board.** A board in its boot ROM is flashed by the flash flow (`atlas-flash-flow`), the
//!   one engine `atlas flash` runs too, as one job of `atlas-jobs` (kind [`KIND`]) that holds the
//!   board for the whole run. The board's family gives the flow its seams ([`BootRom::seams`]): the
//!   loader, the flasher and the first-boot watch. The flow never gives up on a failure that can
//!   change on its own, caps the wait between tries, and waits for the person after a refusal or a
//!   stop; the page's Retry now, Stop retrying and Cancel are its [`Control`].
//! - **Rockchip** has its loader ([`RockchipRom`]: DDR init, the usbplug, the readiness check and
//!   the board's own report) and no storage gadget or flasher image in this build: the flow is
//!   refused at step 4 in words ([`NoGadget`]). Nothing is written to a Rockchip board here.
//! - **A Lemnos flasher family** ([`LemnosRom`]) starts the Lemnos flasher in the board's RAM, which checks the image
//!   is for its board, writes it and verifies it; the first boot is then watched for the slot just written. With no
//!   flasher on this computer the flash is refused before anything is sent ([`NoFlasherRom`]).
//! - **A removable disk** is written by a [`DiskWriter`]: `atlas-disk`'s verified, resumable write
//!   through its `Platform` seam ([`PlatformWriter`]), or, on a real computer, the privileged
//!   helper ([`HelperWriter`], `atlas-helper`), which checks the disk again itself.
//!
//! The page reads one topic, [`TOPIC`]. Every change is published whole.

use std::collections::VecDeque;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use atlas_disk::{
    Acknowledgement, Disk, Platform, ResumePolicy, WriteOptions, WriteProgress, WriteReport,
    WriteRequest,
};
use atlas_driver::DriverError;
use atlas_files::PushKind;
use atlas_first_flash::{FLASHER_STATE, OrionFlasher, Reach, SERIAL_FACT, Scheme};
use atlas_flash_flow::{
    self as flow, Control, Flow, FlowEnd, FlowEndView, FlowView, ImagePlan, Loaded, StepError,
    StepKey, StepState, Stream, Target,
};
use atlas_gadget_flash::NoGadget;
use atlas_image::SignatureState;
use atlas_jobs::{Backoff, DeviceClaim, Event, JobId, JobKind, JobRecord, JobStatus, Jobs};
use atlas_rockchip::loader::{EntryKind, Loader};
use atlas_session::{Presence, RealPause, Sessions};
use atlas_types::{DeviceKey, DeviceState, Identity};
use atlas_usb::{OpenOptions, PortPath, UsbBus, UsbId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::call::{CallError, CallResult, args};
use crate::core::{Core, now_ms};

pub(crate) mod usb_start;

/// The topic the flash screens read.
pub const TOPIC: &str = "flash";
/// The job kind of a board's flash: the whole flow, in one step.
pub const KIND: &str = "flash-flow";
/// The one step of a board's flash.
const STEP: &str = "flow";
/// What the Rockchip boot ROM is called on the page: the link driver's own name (`atlas_driver_rockchip::LINK_NAME`,
/// which this crate links only with the simulation), so the page names no vendor term.
const ROCKCHIP_LABEL: &str = "USB boot ROM 2";
/// Log lines kept for one flash.
const LOG_LINES: usize = 200;
/// Flashes remembered under "Recent flashes here".
const RECENT: usize = 12;

// ----- the boot ROM seam ---------------------------------------------------------------------

/// The flow's seams for one flash of one board.
pub struct Seams {
    pub loader: Arc<dyn flow::Loader>,
    pub flasher: Arc<dyn flow::Flasher>,
    pub watch: Arc<dyn flow::SlotWatch>,
}

impl std::fmt::Debug for Seams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Seams")
            .field("family", &self.loader.family())
            .finish_non_exhaustive()
    }
}

/// Shared core services handed to a boot ROM when building a flash flow's seams.
#[derive(Clone)]
pub struct FlashContext {
    pub push_kind: Arc<PushKind>,
    pub jobs: Jobs,
}

impl std::fmt::Debug for FlashContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FlashContext").finish_non_exhaustive()
    }
}

/// One chip family's way of flashing a board in its boot ROM. A family joins the flash flow by
/// having one.
pub trait BootRom: Send + Sync {
    /// The driver family whose devices this flashes (the family of the device's key).
    fn family(&self) -> &str;
    /// What the family's boot ROM is called on the page.
    fn label(&self) -> &str;
    /// One line about what the loader sends, shown before anything is.
    fn loader(&self) -> String;
    /// One line about what writes the image, or `None` when this build has nothing for the
    /// family: the flow is then refused at step 4, after the loader, and says so.
    fn flasher(&self) -> Option<String>;
    /// Optional summary note for the Board panel describing what this flash path does.
    fn note(&self) -> Option<String> {
        None
    }
    /// The flow's seams for one flash of `device`.
    fn seams(self: Arc<Self>, device: &Identity, ctx: &FlashContext) -> Seams;
}

/// The Rockchip boot ROM: the maskrom download of a loader file's DDR init and usbplug, then the
/// usbplug's readiness and its report (`atlas-rockchip`).
pub struct RockchipRom {
    family: String,
    bus: Arc<dyn UsbBus>,
    file: Vec<u8>,
    loader: Loader,
    options: OpenOptions,
    reenumerate: Duration,
}

impl std::fmt::Debug for RockchipRom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RockchipRom")
            .field("family", &self.family)
            .finish_non_exhaustive()
    }
}

impl RockchipRom {
    /// A loader for the devices of `family` on `bus`, sending the loader file `file`. Fails when
    /// the file is not a loader.
    pub fn new(family: &str, bus: Arc<dyn UsbBus>, file: Vec<u8>) -> Result<Self, String> {
        let loader = Loader::parse(&file).map_err(|error| error.0)?;
        Ok(Self {
            family: family.to_owned(),
            bus,
            file,
            loader,
            options: OpenOptions::default(),
            reenumerate: Duration::from_secs(10),
        })
    }

    /// The transfer limits and how long the board may take to come back in loader mode.
    #[must_use]
    pub fn with_limits(mut self, options: OpenOptions, reenumerate: Duration) -> Self {
        self.options = options;
        self.reenumerate = reenumerate;
        self
    }

    fn stage_bytes(&self, kind: EntryKind) -> usize {
        self.loader
            .entries(kind)
            .map(|entry| entry.data(&self.file).len())
            .sum()
    }
}

fn usb_id(text: &str) -> Option<UsbId> {
    let (vendor, product) = text.split_once(':')?;
    Some(UsbId {
        vendor: u16::from_str_radix(vendor, 16).ok()?,
        product: u16::from_str_radix(product, 16).ok()?,
    })
}

impl BootRom for RockchipRom {
    fn family(&self) -> &str {
        &self.family
    }

    fn label(&self) -> &str {
        ROCKCHIP_LABEL
    }

    fn loader(&self) -> String {
        format!(
            "Atlas Rust loader, no vendor tool · DDR init {} and usbplug {}",
            bytes_words(self.stage_bytes(EntryKind::Ddr) as u64),
            bytes_words(self.stage_bytes(EntryKind::Usbplug) as u64),
        )
    }

    fn flasher(&self) -> Option<String> {
        None
    }

    fn seams(self: Arc<Self>, device: &Identity, _ctx: &FlashContext) -> Seams {
        let none = Arc::new(NoGadget {
            label: ROCKCHIP_LABEL.to_owned(),
        });
        Seams {
            loader: Arc::new(RomLoader {
                rom: self,
                device: device.clone(),
            }),
            flasher: none.clone(),
            watch: none,
        }
    }
}

/// The Rockchip loader as the flow's step 3, on the board the flash was started for.
struct RomLoader {
    rom: Arc<RockchipRom>,
    device: Identity,
}

#[async_trait]
impl flow::Loader for RomLoader {
    fn family(&self) -> &str {
        &self.rom.family
    }

    fn label(&self) -> &str {
        ROCKCHIP_LABEL
    }

    async fn load(&self, _target: &Target, say: &flow::Say<'_>) -> Result<Loaded, StepError> {
        self.rom.load(&self.device, say).await.map_err(step_error)
    }
}

/// A driver's answer as the flow's: a refusal, or a device that is not supported or not
/// compatible as it is, waits for the person; anything else is tried again.
fn step_error(error: DriverError) -> StepError {
    match error {
        DriverError::Cancelled => StepError::Cancelled,
        DriverError::Incompatible(words) | DriverError::Unsupported(words) => {
            StepError::Refused(words)
        }
        DriverError::Flash(stop) if stop.is_refusal() => StepError::Refused(stop.to_string()),
        other => StepError::Again(other.to_string()),
    }
}

/// A family whose boards are flashed through the Lemnos flasher, on a computer that has none: the flash is refused at
/// step 3, before anything is sent to the board, in the words that say where to get one. Nothing else writes the
/// board's disk instead, because nothing else checks that the image is for the board.
#[derive(Debug)]
pub struct NoFlasherRom {
    family: String,
    label: String,
    why: String,
}

impl NoFlasherRom {
    #[must_use]
    pub fn new(family: &str, label: &str, why: String) -> Self {
        Self {
            family: family.to_owned(),
            label: label.to_owned(),
            why,
        }
    }

    fn refused<T>(&self) -> Result<T, StepError> {
        Err(StepError::Refused(self.why.clone()))
    }
}

impl BootRom for NoFlasherRom {
    fn family(&self) -> &str {
        &self.family
    }

    fn label(&self) -> &str {
        &self.label
    }

    fn loader(&self) -> String {
        self.why.clone()
    }

    fn flasher(&self) -> Option<String> {
        None
    }

    fn note(&self) -> Option<String> {
        Some(self.why.clone())
    }

    fn seams(self: Arc<Self>, _device: &Identity, _ctx: &FlashContext) -> Seams {
        Seams {
            loader: self.clone(),
            flasher: self.clone(),
            watch: self,
        }
    }
}

#[async_trait]
impl flow::Loader for NoFlasherRom {
    fn family(&self) -> &str {
        &self.family
    }

    fn label(&self) -> &str {
        &self.label
    }

    async fn load(&self, _target: &Target, _say: &flow::Say<'_>) -> Result<Loaded, StepError> {
        self.refused()
    }
}

#[async_trait]
impl flow::Flasher for NoFlasherRom {
    async fn find(
        &self,
        _target: &Target,
        _say: &flow::Say<'_>,
    ) -> Result<Arc<dyn flow::FirstFlash>, StepError> {
        self.refused()
    }
}

#[async_trait]
impl flow::SlotWatch for NoFlasherRom {
    async fn booted(
        &self,
        _target: &Target,
        _slot: &str,
        _say: &flow::Say<'_>,
    ) -> Result<String, StepError> {
        self.refused()
    }
}

fn target_serial(target: &Target) -> &str {
    target
        .key
        .split_once(':')
        .map_or(target.key.as_str(), |(_, serial)| serial)
}

fn serial_matches_target(reported: &str, wanted: &str) -> bool {
    if reported.eq_ignore_ascii_case(wanted) {
        return true;
    }
    wanted.len() == 8
        && reported.len() > 8
        && wanted.bytes().all(|byte| byte.is_ascii_hexdigit())
        && reported.bytes().all(|byte| byte.is_ascii_hexdigit())
        && reported[reported.len() - 8..].eq_ignore_ascii_case(wanted)
}

/// Watches a flashed board come back running its new slot after `system.reboot.reboot` (D6 step 6):
/// checks [`SeenBoards`] (any board discovered by the app's scan) and optionally polls a fresh
/// Orion session on the board's `serial-hash-v1` USB network address (so the new node's own key is
/// never pinned to the RAM flasher's key).
pub struct LemnosSlotWatch {
    seen: Arc<SeenBoards>,
    scheme: Option<Scheme>,
    wait: Duration,
    look: Duration,
    restarted_at: OnceLock<Instant>,
    // Only the installed system's key can survive a fresh hello. The temporary
    // flasher can still be answering immediately after it accepted the reboot.
    installed_key: OnceLock<[u8; 32]>,
}

impl std::fmt::Debug for LemnosSlotWatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LemnosSlotWatch")
            .field("wait", &self.wait)
            .finish_non_exhaustive()
    }
}

impl LemnosSlotWatch {
    #[must_use]
    pub fn new(
        seen: Arc<SeenBoards>,
        scheme: Option<Scheme>,
        wait: Duration,
        look: Duration,
    ) -> Self {
        Self {
            seen,
            scheme,
            wait,
            look,
            restarted_at: OnceLock::new(),
            installed_key: OnceLock::new(),
        }
    }

    fn inspect_peer(&self, node: &orion::node::Node, serial: &str, slot: &str) -> BootReply {
        let Some(reported) = node.fact(SERIAL_FACT) else {
            return BootReply::Refresh("Waiting for the board to report its serial number".into());
        };
        if !serial_matches_target(reported, serial) {
            return BootReply::Wait(format!(
                "Another board answered ({reported}). Waiting for {serial}"
            ));
        }
        if node.state() == Some(FLASHER_STATE) {
            return BootReply::Refresh(
                "The temporary flasher is still online. Waiting for the installed system".into(),
            );
        }
        if self.installed_key.get_or_init(|| node.public_key) != &node.public_key {
            return BootReply::Wait("The installed system's identity changed during boot".into());
        }
        if let Some(state) = node.state()
            && state != "running"
        {
            return BootReply::Refresh(format!(
                "The board reports {state}. Waiting for the running system"
            ));
        }
        let Some(running) = node.fact("version.slot").filter(|s| !s.is_empty()) else {
            return BootReply::Refresh(format!(
                "Board {reported} is online. Waiting for its running slot"
            ));
        };
        if !slot.is_empty() && running != slot {
            return BootReply::Refresh(format!(
                "Board {reported} is running {running}. Expected {slot}"
            ));
        }
        BootReply::Confirmed(format!("{} is running {running}", node.name))
    }
}

/// Hello facts are snapshots. A healthy connection does not imply fresh slot facts.
#[derive(Debug, PartialEq, Eq)]
enum BootReply {
    Confirmed(String),
    Refresh(String),
    Wait(String),
}

#[async_trait]
impl flow::SlotWatch for LemnosSlotWatch {
    async fn booted(
        &self,
        target: &Target,
        slot: &str,
        say: &flow::Say<'_>,
    ) -> Result<String, StepError> {
        let since = *self.restarted_at.get_or_init(Instant::now);
        let serial = target_serial(target);
        let try_deadline = Instant::now() + self.wait;
        let peer = self.scheme.and_then(|scheme| scheme.peer(serial).ok());
        let mut probe = None;
        let mut next_probe = Instant::now();
        let mut last = String::new();
        say(format!(
            "Waiting for {serial} to report slot {slot} after restart"
        ));
        loop {
            if let Some(words) = self.seen.running(serial, slot, since) {
                return Ok(words);
            }
            if let Some(scheme) = self.scheme
                && Instant::now() >= next_probe
                && let Err(reason) = usb_start::check_link(scheme, target)
            {
                if let Some(old) = probe.take() {
                    let _ = tokio::task::spawn_blocking(move || drop(old)).await;
                }
                if last != reason {
                    say(reason.clone());
                    last = reason;
                }
                next_probe = Instant::now() + atlas_session::LEMNOS_CALL_DEADLINE;
            }
            if let Some(address) = &peer
                && Instant::now() >= next_probe
            {
                // This private observer only reads signed hello facts. Never replace the
                // inventory's session or accept a changed key on an existing connection.
                let sessions = probe.get_or_insert_with(|| Sessions::new(Arc::new(RealPause)));
                let handle = match self.installed_key.get() {
                    Some(key) => sessions.handle_pinned(address, *key),
                    None => sessions.handle(address),
                };
                let reply = match handle.map(|h| h.presence()) {
                    Some(Presence::Found(node)) => {
                        let result = self.inspect_peer(&node, serial, slot);
                        if matches!(result, BootReply::Confirmed(_)) {
                            self.seen
                                .remember_installation(target, slot, address, &node);
                        }
                        Some(result)
                    }
                    Some(Presence::Lost(why)) => {
                        Some(BootReply::Wait(format!("Waiting for {address} · {why}")))
                    }
                    Some(Presence::Replaced { .. }) => Some(BootReply::Wait(
                        "The USB address answered with a different device key".into(),
                    )),
                    _ => None,
                };
                if let Some(reply) = reply {
                    let message = match reply {
                        BootReply::Confirmed(words) => return Ok(format!("{words} on {address}")),
                        BootReply::Refresh(words) => {
                            // A flasher or incomplete hello is not the final observation.
                            // Drop only this temporary monitor, off the async worker.
                            let old = probe.take();
                            let _ = tokio::task::spawn_blocking(move || drop(old)).await;
                            next_probe = Instant::now() + atlas_session::LEMNOS_CALL_DEADLINE;
                            words
                        }
                        BootReply::Wait(words) => words,
                    };
                    if message != last {
                        say(message.clone());
                        last = message;
                    }
                }
            }
            if Instant::now() >= try_deadline {
                return Err(StepError::Again(format!(
                    "the board has not come back running {slot}: {} s since its restart",
                    since.elapsed().as_secs()
                )));
            }
            tokio::time::sleep(self.look).await;
        }
    }
}

/// Factory returning a fresh [`flow::SlotWatch`] for each flash run.
type WatchFactory = Arc<dyn Fn() -> Arc<dyn flow::SlotWatch> + Send + Sync>;

/// A family that flashes through the Lemnos RAM flasher over Orion (D6: `atlas-first-flash`):
/// its loader boots the board into the RAM flasher, [`OrionFlasher`] finds the flasher node
/// (`hello.state = flasher`) matching the board's serial and drives `system.flash/1`
/// (`BridgeFlash`), and the first boot is watched for the slot just written.
pub struct LemnosRom<R> {
    family: String,
    label: String,
    loader_words: String,
    flasher_words: String,
    note_words: String,
    loader: Arc<dyn Fn() -> Arc<dyn flow::Loader> + Send + Sync>,
    reach: Arc<dyn Fn() -> R + Send + Sync>,
    watch: WatchFactory,
}

impl<R> std::fmt::Debug for LemnosRom<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LemnosRom")
            .field("family", &self.family)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl<R: Reach + 'static> LemnosRom<R> {
    /// Registers a D6 Lemnos first-flash family using `loader`, `reach` (for [`OrionFlasher`]),
    /// and a per-run `watch` factory. Each loader gets its own USB recovery budget.
    #[must_use]
    pub fn new(
        loader: impl Fn() -> Arc<dyn flow::Loader> + Send + Sync + 'static,
        reach: impl Fn() -> R + Send + Sync + 'static,
        loader_words: String,
        flasher_words: String,
        note_words: String,
        watch: impl Fn() -> Arc<dyn flow::SlotWatch> + Send + Sync + 'static,
    ) -> Self {
        let template = loader();
        Self {
            family: template.family().to_owned(),
            label: template.label().to_owned(),
            loader_words,
            flasher_words,
            note_words,
            loader: Arc::new(loader),
            reach: Arc::new(reach),
            watch: Arc::new(watch),
        }
    }
}

impl<R: Reach + 'static> BootRom for LemnosRom<R> {
    fn family(&self) -> &str {
        &self.family
    }

    fn label(&self) -> &str {
        &self.label
    }

    fn loader(&self) -> String {
        self.loader_words.clone()
    }

    fn flasher(&self) -> Option<String> {
        Some(self.flasher_words.clone())
    }

    fn note(&self) -> Option<String> {
        Some(self.note_words.clone())
    }

    fn seams(self: Arc<Self>, _device: &Identity, ctx: &FlashContext) -> Seams {
        Seams {
            loader: (self.loader)(),
            flasher: Arc::new(OrionFlasher::new(
                (self.reach)(),
                Arc::clone(&ctx.push_kind),
                ctx.jobs.clone(),
            )),
            watch: (self.watch)(),
        }
    }
}

impl RockchipRom {
    /// Runs the loader on the device. `say` takes a line for the flash's own log. Nothing is
    /// written to the board's storage. Safe to run again after any failure.
    async fn load(
        &self,
        device: &Identity,
        say: &(dyn Fn(String) + Send + Sync),
    ) -> Result<Loaded, DriverError> {
        let port: PortPath = device.address.parse().map_err(|_| {
            DriverError::Incompatible(format!("`{}` is not a USB port", device.address))
        })?;
        let id = device
            .attributes
            .get("usb-id")
            .and_then(|text| usb_id(text))
            .ok_or_else(|| DriverError::Incompatible("the device reports no USB id".into()))?;
        // The mode is read from the bus now, not from the last scan: a try that got as far as
        // the usbplug leaves the board in loader mode, and the next one must not send it again.
        let now = self
            .bus
            .devices()
            .await
            .map_err(|error| DriverError::Unreachable(error.to_string()))?
            .into_iter()
            .find(|found| found.location == device.address)
            .ok_or_else(|| {
                DriverError::Unreachable(format!("no device on USB {}", device.address))
            })?;
        let started = tokio::time::Instant::now();
        let mut opened = if atlas_rockchip::Mode::of(&now) == atlas_rockchip::Mode::Loader {
            say("loader: the board is already in loader mode, nothing is sent".into());
            atlas_usb::open_expected(
                self.bus.as_ref(),
                &port,
                atlas_usb::Expect::AnyIdentity,
                &self.options,
                Duration::ZERO,
            )
            .await
            .into_result()
            .map_err(repeatable)?
        } else {
            say(format!(
                "loader: sending DDR init and the usbplug to USB {}",
                device.address
            ));
            atlas_rockchip::run_usbplug(
                self.bus.as_ref(),
                &port,
                id,
                &self.loader,
                &self.file,
                &self.options,
                self.reenumerate,
            )
            .await
            .into_result()
            .map_err(repeatable)?
        };
        let sent = started.elapsed();
        say("loader: the board came back in loader mode".into());
        atlas_rockchip::ready(opened.io.as_mut())
            .await
            .map_err(|error| {
                DriverError::Unreachable(format!("the usbplug is not ready: {error}"))
            })?;
        let report = atlas_rockchip::report(opened.io.as_mut())
            .await
            .map_err(|error| DriverError::Unreachable(format!("the usbplug's report: {error}")))?;
        let mut facts = Vec::new();
        if let Some(chip) = &report.chip {
            facts.push(("Chip".to_owned(), chip.clone()));
            if atlas_rockchip::chip_agrees(&self.loader, &report) == Some(false) {
                say(format!(
                    "warn: loader: the loader file is for another chip than the board's ({chip})"
                ));
            }
        }
        facts.push((
            "Storage".to_owned(),
            format!("{} seen by the loader", bytes_words(report.flash.bytes())),
        ));
        say(format!(
            "loader: the usbplug answers{}",
            report
                .chip
                .as_ref()
                .map(|chip| format!(", chip {chip}"))
                .unwrap_or_default()
        ));
        Ok(Loaded {
            words: format!(
                "sent in {:.1} s, the board answers in loader mode",
                sent.as_secs_f64()
            ),
            facts,
        })
    }
}

/// How a stopped loader step is reported to the flow. A refusal (the wrong device on the port, a
/// stage the boot ROM rejects) will not change on its own and ends the run. Anything else is
/// tried again: a loader lives in the board's memory and writes nothing, and [`BootRom::load`]
/// reads the board's mode before it sends anything, so a try whose end was not seen is safe to
/// repeat. (Read as a flash stop alone, such a stop would be "unknown" and end for good, which
/// is right for a write to storage and wrong here.)
fn repeatable(stop: atlas_usb::Stop) -> DriverError {
    if stop.is_refusal() {
        DriverError::Flash(stop)
    } else {
        // The stop's own sentence, without the one-word tag it starts with.
        let text = stop.to_string();
        let words = match text.split_once(": ") {
            Some((tag, rest)) if tag.chars().all(|c| c.is_ascii_lowercase() || c == ' ') => rest,
            _ => &text,
        };
        DriverError::Other(words.to_owned())
    }
}

/// `412 MB`: decimal units, as the page writes sizes.
fn bytes_words(bytes: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let (mut value, mut unit) = (bytes as f64, 0);
    while value >= 1000.0 && unit < units.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if value >= 100.0 || unit == 0 {
        format!("{value:.0} {}", units[unit])
    } else {
        format!("{value:.1} {}", units[unit]).replace(".0 ", " ")
    }
}

// ----- the disk seam -------------------------------------------------------------------------

/// Writes an image to a removable disk and reads it back.
pub trait DiskWriter: Send + Sync {
    /// Blocks until the write ends. `device` is the disk's record as the disk driver made it.
    fn write(
        &self,
        device: &Identity,
        image: &Path,
        progress: &mut dyn FnMut(WriteProgress),
        cancel: &AtomicBool,
    ) -> Result<WriteReport, String>;
}

/// The size the disk driver recorded for a disk.
fn disk_size(device: &Identity) -> Option<u64> {
    device.attributes.get("size-bytes")?.parse().ok()
}

/// `atlas-disk`'s write on a [`Platform`], in this process. For a platform that needs no extra
/// rights (the simulated one); a real disk is written by the helper ([`HelperWriter`]).
pub struct PlatformWriter {
    platform: Arc<dyn Platform>,
    policy: ResumePolicy,
}

impl std::fmt::Debug for PlatformWriter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlatformWriter").finish_non_exhaustive()
    }
}

impl PlatformWriter {
    #[must_use]
    pub fn new(platform: Arc<dyn Platform>, policy: ResumePolicy) -> Self {
        Self { platform, policy }
    }
}

impl DiskWriter for PlatformWriter {
    fn write(
        &self,
        device: &Identity,
        image: &Path,
        progress: &mut dyn FnMut(WriteProgress),
        cancel: &AtomicBool,
    ) -> Result<WriteReport, String> {
        let chosen: Disk = self
            .platform
            .disks()
            .map_err(|error| error.to_string())?
            .into_iter()
            .find(|disk| disk.path.display().to_string() == device.address)
            .filter(|disk| disk_size(device) == Some(disk.size_bytes))
            .ok_or_else(|| format!("{} is not there any more; choose it again", device.address))?;
        atlas_disk::write_disk(
            Arc::clone(&self.platform),
            &chosen,
            Acknowledgement::Given,
            &WriteRequest {
                image,
                options: &WriteOptions {
                    verify: true,
                    image_sha256: None,
                },
                policy: &self.policy,
                journal: None,
                allow_large: false,
            },
            progress,
            cancel,
        )
        .map_err(|error| error.to_string())
    }
}

/// The privileged helper (`atlas-helper write`), started through the system's own elevation
/// prompt. The helper trusts nothing from the app: it lists the disks again and refuses a system
/// disk, a disk that is not removable, and a disk whose size changed.
///
/// Never run by the item that wrote it (it would ask for rights and write a real disk): the
/// arguments and the reading of the helper's lines are unit-tested.
#[derive(Debug)]
pub struct HelperWriter {
    helper: PathBuf,
    work: PathBuf,
}

/// One line the helper writes to its progress file.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "type")]
enum HelperLine {
    Progress { progress: WriteProgress },
    Done { report: WriteReport },
    Error { message: String },
}

impl HelperWriter {
    /// The helper beside this program (or the one `ATLAS_HELPER` names), keeping its progress
    /// files under `work`. `None` when there is no helper to run.
    #[must_use]
    pub fn find(work: &Path) -> Option<Self> {
        let named = std::env::var_os("ATLAS_HELPER")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        let beside = std::env::current_exe().ok().and_then(|exe| {
            let name = if cfg!(windows) {
                "atlas-helper.exe"
            } else {
                "atlas-helper"
            };
            Some(exe.parent()?.join(name))
        });
        let helper = named.or(beside).filter(|path| path.is_file())?;
        Some(Self {
            helper,
            work: work.to_path_buf(),
        })
    }

    fn arguments(
        device: &Identity,
        image: &Path,
        progress: &Path,
        cancel: &Path,
    ) -> Result<Vec<String>, String> {
        let size = disk_size(device).ok_or("the disk's size is not known; choose it again")?;
        let text = |path: &Path| path.display().to_string();
        Ok(vec![
            "write".into(),
            "--device".into(),
            device.address.clone(),
            "--image".into(),
            text(image),
            "--expected-size".into(),
            size.to_string(),
            "--progress".into(),
            text(progress),
            "--cancel-file".into(),
            text(cancel),
        ])
    }
}

impl DiskWriter for HelperWriter {
    fn write(
        &self,
        device: &Identity,
        image: &Path,
        progress: &mut dyn FnMut(WriteProgress),
        cancel: &AtomicBool,
    ) -> Result<WriteReport, String> {
        if !cfg!(target_os = "linux") {
            return Err("writing a disk from the app is set up on Linux only so far; use `atlas-helper write` from an elevated terminal".into());
        }
        std::fs::create_dir_all(&self.work).map_err(|error| error.to_string())?;
        let stamp = now_ms();
        let progress_file = self.work.join(format!("write-{stamp}.jsonl"));
        let cancel_file = self.work.join(format!("write-{stamp}.cancel"));
        let arguments = Self::arguments(device, image, &progress_file, &cancel_file)?;
        let mut child = std::process::Command::new("pkexec")
            .arg(&self.helper)
            .args(arguments)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|error| {
                format!("the helper could not be started with elevated rights: {error}")
            })?;
        let mut read = 0usize;
        let mut result = None;
        let outcome = loop {
            if cancel.load(Ordering::Relaxed) && !cancel_file.exists() {
                let _ = std::fs::write(&cancel_file, b"");
            }
            let text = std::fs::read_to_string(&progress_file).unwrap_or_default();
            // Only whole lines: the helper may be in the middle of one.
            let whole = text.rfind('\n').map_or(0, |end| end + 1);
            for line in text[read.min(whole)..whole].lines() {
                match serde_json::from_str::<HelperLine>(line) {
                    Ok(HelperLine::Progress { progress: step }) => progress(step),
                    Ok(HelperLine::Done { report }) => result = Some(Ok(report)),
                    Ok(HelperLine::Error { message }) => result = Some(Err(message)),
                    Err(_) => {}
                }
            }
            read = whole;
            match child.try_wait() {
                Ok(Some(status)) if read == whole => {
                    break result.unwrap_or_else(|| {
                        Err(format!("the helper ended without a result ({status}); nothing is known to be written"))
                    });
                }
                Ok(_) => std::thread::sleep(Duration::from_millis(200)),
                Err(error) => break Err(error.to_string()),
            }
        };
        let _ = std::fs::remove_file(&progress_file);
        let _ = std::fs::remove_file(&cancel_file);
        outcome
    }
}

// ----- state ---------------------------------------------------------------------------------

/// The chosen image, as far as it has been read.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "kebab-case", tag = "state")]
enum Image {
    Reading {
        path: String,
        file: String,
        bytes: u64,
    },
    Ready {
        path: String,
        file: String,
        bytes: u64,
        raw_bytes: u64,
        /// The board the image was built for, from its slots.
        board: String,
        /// The slots the image holds, read out of it in the same pass.
        slots: Vec<String>,
        sha256: String,
        /// The signing record's key, when the file carries one. Atlas does not check it.
        signed_by: Option<String>,
        /// How the file carries the image (detected from magic bytes, not extension).
        #[serde(skip)]
        stream: Stream,
        /// The 108-byte `LMNSSIG1` record as 216 lowercase hex digits, when signed.
        #[serde(skip)]
        signature: Option<String>,
    },
    Refused {
        path: String,
        file: String,
        bytes: u64,
        words: String,
    },
}

#[derive(Clone, Debug, Serialize)]
struct LogLine {
    at_ms: u64,
    level: &'static str,
    text: String,
}

fn log_line(text: &str) -> LogLine {
    let (level, text) = match text.split_once(": ") {
        Some(("warn", rest)) => ("warn", rest),
        Some(("err", rest)) => ("err", rest),
        _ => ("info", text),
    };
    LogLine {
        at_ms: now_ms(),
        level,
        text: text.to_owned(),
    }
}

/// One flash of a board, as the page shows it: the flow's own view, and what the app adds
/// around it.
#[derive(Clone, Debug, Serialize)]
struct Run {
    job: u64,
    device: String,
    name: String,
    family: String,
    port: String,
    /// `queued`, `running`, `booted`, `refused`, `failed`, `cancelled`, `interrupted` or
    /// `unknown`. Where a running flash is, is the flow's: its steps.
    status: &'static str,
    /// Why the flash ended, when it ended without booting.
    error: String,
    started_ms: u64,
    /// When the flow started, wall clock: the flow's own times count from here.
    flow_started_ms: u64,
    /// Actual flow activity, independent of the UI clock and retry countdown.
    changed_ms: u64,
    /// Only offered for a changed key that the first-boot probe verified.
    new_identity: Option<String>,
    /// Online USB boards at the start of this job, for reporting a separate link loss.
    usb_peers: Vec<String>,
    /// Discovery still lists USB addresses during a quiet claim. This is a hint only.
    bootloader_on_port: bool,
    /// Show power-cycle help only after normal USB startup has had its full window.
    usb_recovery_after_ms: Option<u64>,
    /// When Retry now last cut a wait between tries short.
    cut_short_ms: Option<u64>,
    ended_ms: Option<u64>,
    /// Whether a step took more than one try.
    retried: bool,
    /// The flow's whole view, once it started.
    flow: Option<FlowView>,
    /// The lines the app adds beside the flow's: the start, Retry now, an end outside the flow.
    log: VecDeque<LogLine>,
    #[serde(skip)]
    identity: Identity,
    #[serde(skip)]
    plan: Option<ImagePlan>,
    #[serde(skip)]
    control: Control,
}

impl Run {
    fn say(&mut self, text: &str) {
        self.log.push_back(log_line(text));
        while self.log.len() > LOG_LINES {
            self.log.pop_front();
        }
    }

    fn finished(&self) -> bool {
        !matches!(self.status, "queued" | "running")
    }

    // A USB incident can outlive the result page. Record stage changes beside
    // the app breadcrumbs without logging image paths, keys or every chunk.
    fn marker(&self) -> String {
        let stage = self.flow.as_ref().and_then(|flow| {
            flow.steps.iter().find_map(|step| {
                let state = match step.state {
                    StepState::Running { .. } => "running",
                    StepState::Retrying { .. } => "retrying",
                    StepState::Stopped { .. } => "paused",
                    StepState::Refused { .. } => "refused",
                    _ => return None,
                };
                Some(format!("{} {state}", step_word(step.key)))
            })
        });
        format!(
            "flash {} on USB {} · {}",
            self.device,
            self.port,
            stage.as_deref().unwrap_or(self.status)
        )
    }

    /// Takes the flow's view as it is now.
    fn follow(&mut self, view: &FlowView) {
        self.retried |= view.steps.iter().any(|step| match &step.state {
            StepState::Retrying { .. } => true,
            StepState::Running { attempt, .. }
            | StepState::Refused { attempt, .. }
            | StepState::Stopped { attempt, .. } => *attempt > 1,
            _ => false,
        });
        if self.flow.as_ref() != Some(view) {
            self.changed_ms = now_ms();
        }
        for step in &view.steps {
            if let StepState::Done { detail } = &step.state
                && !self
                    .flow
                    .as_ref()
                    .is_some_and(|old| matches!(old.step(step.key), StepState::Done { .. }))
            {
                self.say(&format!("{} complete · {detail}", step_word(step.key)));
            }
        }
        if matches!(view.step(StepKey::Flasher), StepState::Pending)
            || matches!(view.step(StepKey::Write), StepState::Running { .. })
        {
            self.bootloader_on_port = false;
        }
        self.flow = Some(view.clone());
    }

    /// The job was cancelled: the step the flow was on is marked cancelled, if the flow did not
    /// see the press itself before its job was ended.
    fn cancelled(&mut self) {
        let Some(flow) = self.flow.as_mut().filter(|flow| flow.end.is_none()) else {
            return;
        };
        let at = flow
            .steps
            .iter_mut()
            .rev()
            .find(|step| !matches!(step.state, StepState::Pending))
            .filter(|step| !matches!(step.state, StepState::Done { .. }));
        let step = at.map_or(StepKey::Image, |step| {
            step.state = StepState::Cancelled;
            step.key
        });
        flow.end = Some(FlowEndView::Cancelled { step });
    }
}

/// A step's name in the log, as the page names it.
fn step_word(key: StepKey) -> &'static str {
    match key {
        StepKey::Image => "file check",
        StepKey::Board => "USB device check",
        StepKey::Loader => "startup",
        StepKey::Flasher => "flasher connection",
        StepKey::Write => "write",
        StepKey::Boot => "boot",
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Recent {
    name: String,
    at_ms: u64,
    /// `loaded`, `failed`, `cancelled`, `written` and so on: the run's last status.
    result: String,
    /// Whether it took more than one try.
    retried: bool,
}

/// One disk write, as the page shows it.
#[derive(Clone, Debug, Serialize)]
struct DiskRun {
    device: String,
    name: String,
    file: String,
    /// `writing`, `done`, `failed` or `cancelled`.
    status: &'static str,
    /// `checking`, `preparing`, `writing`, `dropped`, `reattaching` or `resuming`.
    phase: &'static str,
    input_done: u64,
    input_total: u64,
    written: u64,
    drops: u32,
    words: String,
    report: Option<WriteReport>,
    started_ms: u64,
    #[serde(skip)]
    cancel: Arc<AtomicBool>,
}

#[derive(Debug, Default)]
struct State {
    image: Option<Image>,
    run: Option<Run>,
    recent: VecDeque<Recent>,
    disk: Option<DiskRun>,
}

struct Shared {
    state: Mutex<State>,
    dirty: Notify,
    roms: Vec<Arc<dyn BootRom>>,
    writer: Option<Arc<dyn DiskWriter>>,
    recent_file: Option<PathBuf>,
    scratch: PathBuf,
    /// The first wait and the cap between a flow's tries: the jobs' as the core runs them (the one
    /// cap, scaled like the runs in a test build). The page says the cap.
    backoff: Backoff,
    /// The boards the scan identified, for a gadget host that watches the first boot.
    seen: Arc<SeenBoards>,
    /// The core's file-push kind and job engine, attached once `Core` opens its jobs.
    push_context: OnceLock<FlashContext>,
}

// A fresh install can generate a new Orion identity at the same USB address.
// Keep the signed first-boot observation only for this flash. It can justify
// offering the person a choice, never automatically replacing an existing pin.
#[derive(Debug, Clone)]
struct Installed {
    address: String,
    key: [u8; 32],
    fingerprint: String,
    serial: String,
    port: String,
    slot: String,
}

impl Installed {
    // Replaced can outlive a disconnect. Check the selected port and a fresh
    // signed hello under the exact key shown, without sending any device calls.
    fn live(&self, scheme: Scheme, target: &Target) -> bool {
        use orion::{
            Address, Identity as ClientIdentity, Options as ConnectOptions, Orion, Patience,
        };

        let Ok(mut peer) = scheme.peer(target_serial(target)) else {
            return false;
        };
        if peer.to_string() != self.address || usb_start::check_link(scheme, target).is_err() {
            return false;
        }
        let Address::Network { key, .. } = &mut peer else {
            return false;
        };
        *key = Some(self.key);
        let options = ConnectOptions {
            timeout: atlas_session::LEMNOS_CALL_DEADLINE,
            identity: Some(ClientIdentity::generate()),
            patience: Patience::Once,
            ..ConnectOptions::default()
        };
        Orion::connect_with(&peer, "atlas-installation", options)
            .and_then(|client| client.node())
            .is_ok_and(|node| {
                node.public_key == self.key
                    && node.state() == Some("running")
                    && node.fact(SERIAL_FACT) == Some(self.serial.as_str())
                    && node.fact("version.slot") == Some(self.slot.as_str())
                    && usb_start::check_link(scheme, target).is_ok()
            })
    }

    fn matches(&self, target: &Target, slot: &str, presence: &Presence) -> bool {
        self.port == target.port
            && self.slot == slot
            && serial_matches_target(&self.serial, target_serial(target))
            && matches!(presence, Presence::Replaced { expected, found: Some(key) }
                if *expected != self.key && *key == self.key)
    }
}

/// The boards the scan identified, each one's latest sighting: how a flashed board's first boot is
/// seen (it answers on a link, as a board running its slot, after its restart).
#[derive(Debug, Default)]
pub struct SeenBoards {
    installed: Mutex<Option<Installed>>,
    boards: Mutex<std::collections::BTreeMap<DeviceKey, (Identity, std::time::Instant)>>,
}

impl SeenBoards {
    fn remember_installation(
        &self,
        target: &Target,
        slot: &str,
        address: &orion::Address,
        node: &orion::node::Node,
    ) {
        let Some(serial) = node.fact(SERIAL_FACT) else {
            return;
        };
        if node.state() != Some("running")
            || !serial_matches_target(serial, target_serial(target))
            || slot.is_empty()
            || node.fact("version.slot") != Some(slot)
        {
            return;
        }
        lock(&self.installed).get_or_insert_with(|| Installed {
            address: address.to_string(),
            key: node.public_key,
            fingerprint: node.fingerprint.clone(),
            serial: serial.to_owned(),
            port: target.port.clone(),
            slot: slot.to_owned(),
        });
    }

    fn replacement(&self, core: &Core, run: &Run) -> Option<Installed> {
        let flow = run.flow.as_ref()?;
        if run.status != "booted"
            || flow.written.is_none()
            || !matches!(flow.end, Some(FlowEndView::Booted { .. }))
        {
            return None;
        }
        let installed = lock(&self.installed).clone()?;
        let handle = core.sessions()?.existing(&installed.address)?;
        installed
            .matches(&flow.target, &flow.image.slot, &handle.presence())
            .then_some(installed)
    }

    /// Notes a board the scan identified, now.
    pub fn saw(&self, identity: &Identity) {
        if matches!(identity.key, DeviceKey::Board { .. }) {
            lock(&self.boards).insert(
                identity.key.clone(),
                (identity.clone(), std::time::Instant::now()),
            );
        }
    }

    /// The words for the page when a board whose serial ends with `serial` (a boot ROM's serial is
    /// the tail of the board's) was identified running `slot` at or after `since`.
    #[must_use]
    pub fn running(&self, serial: &str, slot: &str, since: std::time::Instant) -> Option<String> {
        let serial = serial.to_ascii_lowercase();
        if serial.is_empty() {
            return None;
        }
        lock(&self.boards).values().find_map(|(identity, at)| {
            let DeviceKey::Board { serial: board, .. } = &identity.key else {
                return None;
            };
            (*at >= since
                && identity.state == DeviceState::Running
                && serial_matches_target(board.as_str(), &serial)
                && identity.versions.get("slot").map(String::as_str) == Some(slot))
            .then(|| {
                format!(
                    "{} answers on {} running {slot}",
                    identity.key, identity.address
                )
            })
        })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// The flash screens' state. Held by the core.
#[derive(Clone)]
pub struct Flashes {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Flashes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Flashes").finish_non_exhaustive()
    }
}

struct FlowKind(Arc<Shared>);

#[async_trait]
impl JobKind for FlowKind {
    fn name(&self) -> &str {
        KIND
    }

    /// After an Atlas restart a flash is started again by the person, not continued: a loader
    /// lives in the board's memory, and a write starts again from its first byte.
    fn resumable(&self) -> bool {
        false
    }

    fn needs_board_identity(&self) -> bool {
        true
    }

    /// The flow writes the board's storage.
    fn writes(&self, _step: &str) -> bool {
        true
    }

    /// The flow bounds each of its own tries and never gives up on its own: after a refusal or a
    /// stop it waits for the person as long as that takes, which no step limit may cut short.
    fn limited(&self, _step: &str) -> bool {
        false
    }

    async fn run_step(&self, claim: &DeviceClaim, _step: &str) -> Result<(), DriverError> {
        let shared = &self.0;
        let key = claim.devices.first().map(ToString::to_string);
        let (identity, plan, control) = {
            let state = lock(&shared.state);
            state
                .run
                .as_ref()
                .filter(|run| Some(&run.device) == key.as_ref())
                .and_then(|run| {
                    Some((run.identity.clone(), run.plan.clone()?, run.control.clone()))
                })
        }
        .ok_or_else(|| {
            DriverError::Incompatible("this flash is not on the page any more".into())
        })?;
        let family = identity
            .key
            .family()
            .map(|family| family.as_str().to_owned())
            .unwrap_or_default();
        let rom = shared
            .roms
            .iter()
            .find(|rom| rom.family() == family)
            .cloned()
            .ok_or_else(|| {
                DriverError::Unsupported(format!("this build has no loader for {family}"))
            })?;
        let ctx = shared.push_context.get().ok_or_else(|| {
            DriverError::Incompatible("the flash engine is not ready for file pushes yet".into())
        })?;
        *lock(&shared.seen.installed) = None;
        let seams = rom.seams(&identity, ctx);
        // The boot ROM cannot say which board it is on, so the image's board is the one flashed;
        // the person chose both.
        let target = Target {
            key: identity.key.to_string(),
            board: plan.board.clone(),
            family,
            port: identity.address.clone(),
        };
        let watcher = Arc::clone(shared);
        let device = key.clone();
        let observer = move |view: &FlowView| {
            if let Some(run) = lock(&watcher.state)
                .run
                .as_mut()
                .filter(|run| Some(&run.device) == device.as_ref())
            {
                run.follow(view);
            }
            watcher.dirty.notify_one();
        };
        if let Some(run) = lock(&shared.state).run.as_mut() {
            run.flow_started_ms = now_ms();
        }
        let flow = Flow::new(
            target,
            plan,
            seams.loader,
            seams.flasher,
            seams.watch,
            Arc::new(observer),
        )
        .with_backoff(shared.backoff.first, shared.backoff.cap);
        if let Some(run) = lock(&shared.state).run.as_mut() {
            run.follow(&flow.view());
        }
        shared.dirty.notify_one();
        match flow.run(&control).await {
            FlowEnd::Booted { .. } => Ok(()),
            FlowEnd::Refused { words, .. } => Err(DriverError::Incompatible(words)),
            // Cancel presses the flow's control and cancels the job alike; the job's cancel ends
            // this step, so the job ends cancelled, not done.
            FlowEnd::Cancelled { .. } => std::future::pending().await,
        }
    }
}

impl Flashes {
    /// The flash state with the boot ROMs and the disk writer this build has. `backoff` is the
    /// first wait and the cap between a flow's tries, as the core runs the jobs
    /// ([`crate::core::run_timing`]).
    #[must_use]
    pub fn new(
        roms: Vec<Arc<dyn BootRom>>,
        writer: Option<Arc<dyn DiskWriter>>,
        data_dir: Option<&Path>,
        backoff: Backoff,
        seen: Arc<SeenBoards>,
    ) -> Self {
        let recent_file = data_dir.map(|dir| dir.join("flash-recent.json"));
        let recent = recent_file
            .as_ref()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<VecDeque<Recent>>(&bytes).ok())
            .unwrap_or_default();
        let scratch = data_dir.map_or_else(
            || std::env::temp_dir().join(format!("atlas-flash-{}", std::process::id())),
            |dir| dir.join("flash-scratch"),
        );
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    recent,
                    ..State::default()
                }),
                dirty: Notify::new(),
                roms,
                writer,
                recent_file,
                scratch,
                backoff,
                seen,
                push_context: OnceLock::new(),
            }),
        }
    }

    /// Attaches the core's registered [`PushKind`] and [`Jobs`] so D6 Lemnos first flash can
    /// stream images through [`atlas_first_flash::OrionFlasher`].
    pub fn attach_push(&self, push_kind: Arc<PushKind>, jobs: Jobs) {
        let _ = self
            .shared
            .push_context
            .set(FlashContext { push_kind, jobs });
    }

    /// Republishes the `flash` topic (for example when a boot ROM's state changes in sim mode).
    pub fn notify_changed(&self) {
        self.shared.dirty.notify_one();
    }

    /// Returns `(device_id, usb_port, new_identity)` when a flash job is actively running or queued.
    #[must_use]
    pub fn active_target(&self) -> Option<(String, String, Option<String>)> {
        let state = lock(&self.shared.state);
        let run = state.run.as_ref()?;
        if run.finished() {
            return None;
        }
        Some((
            run.device.clone(),
            run.port.clone(),
            run.new_identity.clone(),
        ))
    }

    /// The job kind the core registers, so a board's flash is a job like any other.
    #[must_use]
    pub fn kind(&self) -> Arc<dyn JobKind> {
        Arc::new(FlowKind(Arc::clone(&self.shared)))
    }

    fn view(&self) -> Value {
        let state = lock(&self.shared.state);
        json!({
            "image": state.image,
            "run": state.run,
            "recent": state.recent,
            "disk": state.disk,
            "roms": self.shared.roms.iter().map(|rom| json!({
                "family": rom.family(),
                "label": rom.label(),
                "loader": rom.loader(),
                "flasher": rom.flasher(),
                "note": rom.note(),
            })).collect::<Vec<_>>(),
            "can_write_disks": self.shared.writer.is_some(),
            // The longest wait between two tries (the failure rule's cap), for the page's words: the
            // cap the runs wait by, the one cap (atlas_types::RETRY_CAP, the flash flow's MAX_BACKOFF),
            // scaled as the runs are (user rulings 2026-11-28).
            "backoff_cap_ms": u64::try_from(self.shared.backoff.cap.as_millis()).unwrap_or(u64::MAX),
        })
    }

    fn remember(&self, name: &str, result: &str, retried: bool) {
        let saved = {
            let mut state = lock(&self.shared.state);
            state.recent.push_front(Recent {
                name: name.to_owned(),
                at_ms: now_ms(),
                result: result.to_owned(),
                retried,
            });
            state.recent.truncate(RECENT);
            serde_json::to_vec_pretty(&state.recent).ok()
        };
        if let (Some(path), Some(bytes)) = (&self.shared.recent_file, saved) {
            let _ = std::fs::write(path, bytes);
        }
    }

    /// Takes a change of a job: the page's run follows its own job's status. Where a running
    /// flash is, is the flow's; the job says when it started and how it ended.
    fn job_changed(&self, job: &JobRecord) {
        let ended = {
            let mut state = lock(&self.shared.state);
            let Some(run) = state.run.as_mut().filter(|run| run.job == job.id.0) else {
                return;
            };
            match &job.status {
                JobStatus::Queued => run.status = "queued",
                // The flow tries again by itself; the job is tried again only when the flow could
                // not start, and is running either way.
                JobStatus::Running | JobStatus::Paused => run.status = "running",
                JobStatus::Retrying { error, .. } => {
                    if run.error != *error {
                        run.say(&format!("err: flash: {error}"));
                    }
                    run.status = "running";
                    run.error = error.clone();
                }
                JobStatus::Done => run.status = "booted",
                JobStatus::Failed { reason } => {
                    let refused = run
                        .flow
                        .as_ref()
                        .is_some_and(|flow| matches!(flow.end, Some(FlowEndView::Refused { .. })));
                    run.status = if refused { "refused" } else { "failed" };
                    run.error = reason.clone();
                    if !refused {
                        run.say(&format!("err: flash: {reason}"));
                    }
                }
                JobStatus::Unknown { reason, .. } => {
                    run.status = "unknown";
                    run.error = reason.clone();
                    run.say(&format!("err: flash: {reason}"));
                }
                JobStatus::Cancelled => {
                    run.status = "cancelled";
                    run.cancelled();
                }
                JobStatus::Interrupted { reason } => {
                    run.status = "interrupted";
                    run.error = reason.clone();
                }
            }
            if run.finished() && run.ended_ms.is_none() {
                run.ended_ms = Some(now_ms());
                Some((run.name.clone(), run.status, run.retried))
            } else {
                None
            }
        };
        if let Some((name, status, retried)) = ended {
            self.remember(&name, status, retried);
        }
        self.shared.dirty.notify_one();
    }

    // Inventory may hear the new key a few scans after the private boot check.
    fn refresh_identity(&self, core: &Core) -> bool {
        let mut state = lock(&self.shared.state);
        let Some(run) = state.run.as_mut().filter(|r| r.status == "booted") else {
            return false;
        };
        let identity = self
            .shared
            .seen
            .replacement(core, run)
            .map(|i| i.fingerprint);
        if run.new_identity == identity {
            return false;
        }
        run.new_identity = identity;
        true
    }

    /// Publishes the topic now and after every change, and follows the jobs. Runs for the app's
    /// life.
    pub async fn follow(self, core: Core) {
        let mut events = core.events().subscribe();
        let mut last_marker = None;
        core.publish(TOPIC, self.view());
        loop {
            tokio::select! {
                () = self.shared.dirty.notified() => {}
                event = events.recv() => match event {
                    Ok(Event::Job { job }) if job.kind == KIND => self.job_changed(&job),
                    Ok(Event::Discovered { .. }) if self.refresh_identity(&core) => {}
                    Ok(Event::Discovered { family, link, addresses }) => {
                        // The quiet claim prevents identification. A boot ROM at the same port
                        // can explain a wait, but never identifies the board or confirms a boot.
                        let mut state = lock(&self.shared.state);
                        let Some(run) = state.run.as_mut().filter(|run| {
                            !run.finished()
                                && run.identity.key.family() == Some(&family)
                                && run.identity.link == link
                                && run.flow.as_ref().is_some_and(|flow| {
                                    matches!(flow.step(StepKey::Flasher), StepState::Running { .. } | StepState::Retrying { .. } | StepState::Stopped { .. } | StepState::Refused { .. })
                                        || (flow.written.is_some() && !matches!(flow.step(StepKey::Boot), StepState::Pending))
                                })
                        }) else { continue };
                        let present = addresses.contains(&run.port);
                        if present == run.bootloader_on_port {
                            continue;
                        }
                        run.bootloader_on_port = present;
                        run.changed_ms = now_ms();
                        let event = if present { "detected" } else { "disconnected" };
                        run.say(&format!("USB bootloader {event} on {}", run.port));
                    }
                    Ok(Event::Identified { identity, .. }) => {
                        // A board seen on another route can win the race against
                        // the private USB probe. Retain its signed identity too.
                        if identity.state == DeviceState::Running
                            && let Some(handle) = core.sessions().and_then(|s| s.existing(&identity.address))
                            && let Presence::Found(node) = handle.presence()
                            && let Some(flow) = lock(&self.shared.state).run.as_ref().and_then(|r| r.flow.as_ref())
                            && flow.written.is_some() && flow.target.family == atlas_rpi::FAMILY
                            && let Ok(peer) = Scheme::built_in().and_then(|s| s.peer(target_serial(&flow.target)))
                        {
                            self.shared.seen.remember_installation(&flow.target, &flow.image.slot, &peer, &node);
                        }
                        self.shared.seen.saw(&identity);
                        continue;
                    }
                    Ok(_) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        let job = lock(&self.shared.state).run.as_ref().map(|run| JobId(run.job));
                        if let Some(job) = job.and_then(|id| core.jobs().get(id)) {
                            self.job_changed(&job);
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                },
            }
            let marker = lock(&self.shared.state).run.as_ref().map(Run::marker);
            if marker != last_marker {
                if let Some(line) = &marker {
                    core.log().breadcrumb(line);
                }
                last_marker = marker;
            }
            core.publish(TOPIC, self.view());
        }
    }
}

// ----- calls ---------------------------------------------------------------------------------

#[derive(Deserialize)]
struct OnDevice {
    id: String,
}

fn record(core: &Core, id: &str, state: DeviceState) -> Result<(Identity, String), CallError> {
    let key =
        DeviceKey::parse(id).ok_or_else(|| CallError(format!("`{id}` is not a device key")))?;
    core.with_inventory(|inventory| {
        let record = inventory
            .get(&key)
            .ok_or_else(|| CallError(format!("no device {id}")))?;
        if record.presence != atlas_inventory::Presence::Online || record.identity.state != state {
            return Err(CallError(format!(
                "{} is not there in that state any more",
                record.display_name()
            )));
        }
        let name = record
            .label
            .clone()
            .or_else(|| record.identity.name.clone())
            .or_else(|| record.identity.model.clone())
            .unwrap_or_else(|| id.to_owned());
        Ok((record.identity.clone(), name))
    })
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Standard 6-byte xz stream header magic (`\xFD7zXZ\x00`).
const XZ_MAGIC: [u8; 6] = [0xfd, b'7', b'z', b'X', b'Z', 0x00];

fn hex_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Detects xz vs raw stream from leading magic bytes, independent of filename extension.
fn detect_stream(path: &Path) -> Result<Stream, String> {
    let mut file =
        std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut header = [0u8; 6];
    let mut read = 0;
    while read < header.len() {
        let count = file
            .read(&mut header[read..])
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if count == 0 {
            break;
        }
        read += count;
    }
    Ok(if read == XZ_MAGIC.len() && header == XZ_MAGIC {
        Stream::Xz
    } else {
        Stream::Raw
    })
}

async fn pick_image(core: &Core) -> CallResult {
    let picker = core.boards().picker();
    let picked = tokio::task::spawn_blocking(move || {
        picker.and_then(|picker| picker.pick("Choose a first-flash image", &["flash", "xz", "img"]))
    })
    .await
    .map_err(|error| CallError(error.to_string()))?;
    let Some(path) = picked else {
        return Ok(Value::Bool(false));
    };
    load_image_path(core, path).await
}

async fn load_image_path(core: &Core, path: PathBuf) -> CallResult {
    let flashes = core.flashes().clone();
    let file = file_name(&path);
    let bytes = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
    let shown = path.display().to_string();
    core.log()
        .breadcrumb(&format!("flash image chosen: {file}"));
    lock(&flashes.shared.state).image = Some(Image::Reading {
        path: shown.clone(),
        file: file.clone(),
        bytes,
    });
    flashes.shared.dirty.notify_one();
    let scratch = flashes.shared.scratch.clone();
    let core = core.clone();
    tokio::spawn(async move {
        let read_from = path.clone();
        let read = tokio::task::spawn_blocking(move || {
            let stream = detect_stream(&read_from)?;
            std::fs::create_dir_all(&scratch).map_err(|error| error.to_string())?;
            let image = atlas_image::flash_manifest(&read_from, &scratch, None)
                .map_err(|error| error.to_string())?;
            Ok::<_, String>((image, stream))
        })
        .await
        .unwrap_or_else(|error| Err(error.to_string()));
        // The file's own signature (`<file>.minisig`) against the trusted keys: with security
        // on, a file without a good one is refused here, before anything is sent to a board.
        let read = match read {
            Ok((image, stream)) => {
                let (work, checked) = (core.clone(), path.clone());
                let security = core.settings().security;
                let judged = tokio::task::spawn_blocking(move || {
                    work.trust().judge(&checked, "image to flash", security)
                })
                .await
                .unwrap_or_else(|error| Err(error.to_string()));
                crate::trust::publish(&core);
                judged.map(|_| (image, stream))
            }
            Err(words) => Err(words),
        };
        let image = match read {
            Ok((image, stream)) => {
                let (signed_by, signature) = match &image.signature {
                    SignatureState::Unsigned => (None, None),
                    signed @ SignatureState::Signed { record, .. } => {
                        (signed.key_id_hex(), Some(hex_bytes(&record.to_bytes())))
                    }
                };
                Image::Ready {
                    path: shown.clone(),
                    file,
                    bytes,
                    raw_bytes: image.manifest.image_size(),
                    board: image.manifest.board().to_owned(),
                    slots: image.slots.clone(),
                    sha256: image.manifest.image_sha256().to_owned(),
                    signed_by,
                    stream,
                    signature,
                }
            }
            Err(words) => {
                core.log().failed_call("flash.read_image", &shown, &words);
                Image::Refused {
                    path: shown.clone(),
                    file,
                    bytes,
                    words,
                }
            }
        };
        let mut state = lock(&flashes.shared.state);
        // Only when this is still the image on the page: a second choice may have replaced it.
        if matches!(&state.image, Some(Image::Reading { path, .. }) if *path == shown) {
            state.image = Some(image);
        }
        drop(state);
        flashes.shared.dirty.notify_one();
    });
    Ok(Value::Bool(true))
}

async fn start(core: &Core, id: &str) -> CallResult {
    let flashes = core.flashes();
    let (identity, name) = record(core, id, DeviceState::BootRom)?;
    let family = identity
        .key
        .family()
        .map(|family| family.as_str().to_owned())
        .unwrap_or_default();
    let rom = flashes
        .shared
        .roms
        .iter()
        .find(|rom| rom.family() == family)
        .ok_or_else(|| CallError(format!("this build has no loader for {family}")))?;
    let plan = {
        let state = lock(&flashes.shared.state);
        if state.run.as_ref().is_some_and(|run| !run.finished()) {
            return Err(CallError(
                "a flash is already running; cancel it first".into(),
            ));
        }
        let Some(Image::Ready {
            path,
            raw_bytes,
            board,
            slots,
            sha256,
            stream,
            signature,
            ..
        }) = &state.image
        else {
            return Err(CallError("choose an image first".into()));
        };
        ImagePlan {
            file: path.clone(),
            board: board.clone(),
            slot: slots.first().cloned().unwrap_or_default(),
            raw_size: *raw_bytes,
            sha256: sha256.clone(),
            stream: *stream,
            signature: signature.clone(),
        }
    };
    let claim = DeviceClaim::writes([identity.key.clone()])
        .quiet()
        .at(identity.address.clone());
    let mut run = Run {
        job: 0,
        device: id.to_owned(),
        name,
        family: rom.label().to_owned(),
        port: identity.address.clone(),
        status: "queued",
        error: String::new(),
        started_ms: now_ms(),
        flow_started_ms: now_ms(),
        changed_ms: now_ms(),
        new_identity: None,
        usb_peers: core.with_inventory(|inventory| {
            inventory
                .all()
                .into_iter()
                .filter(|record| {
                    record.presence == atlas_inventory::Presence::Online
                        && matches!(
                            record.identity.state,
                            DeviceState::Running | DeviceState::Recovery
                        )
                        && record
                            .links
                            .iter()
                            .any(|s| s.kind == atlas_types::LinkKind::UsbNetwork)
                })
                .map(|record| record.key.to_string())
                .collect()
        }),
        bootloader_on_port: false,
        usb_recovery_after_ms: (rom.family() == atlas_rpi::FAMILY).then(|| {
            atlas_rpiboot::BootSettings::default()
                .appear_timeout
                .as_millis() as u64
        }),
        cut_short_ms: None,
        ended_ms: None,
        retried: false,
        flow: None,
        log: VecDeque::new(),
        identity,
        plan: Some(plan),
        control: Control::new(),
    };
    run.say(&format!("usb: {} on USB {}", run.family, run.port));
    lock(&flashes.shared.state).run = Some(run);
    match core.jobs().submit(KIND, claim, vec![STEP.to_owned()]).await {
        Ok(job) => {
            if let Some(run) = lock(&flashes.shared.state).run.as_mut() {
                run.job = job.0;
            }
            if let Some(job) = core.jobs().get(job) {
                flashes.job_changed(&job);
            }
            flashes.shared.dirty.notify_one();
            Ok(json!(job.0))
        }
        Err(error) => {
            lock(&flashes.shared.state).run = None;
            flashes.shared.dirty.notify_one();
            Err(CallError(error.to_string()))
        }
    }
}

/// Does `act` to the running flash's control.
fn on_control(core: &Core, act: impl FnOnce(&mut Run)) -> Result<(), CallError> {
    let flashes = core.flashes();
    {
        let mut state = lock(&flashes.shared.state);
        let run = state
            .run
            .as_mut()
            .filter(|run| !run.finished())
            .ok_or_else(|| CallError("no flash is running".into()))?;
        act(run);
    }
    flashes.shared.dirty.notify_one();
    Ok(())
}

fn run_job(core: &Core) -> Result<JobId, CallError> {
    lock(&core.flashes().shared.state)
        .run
        .as_ref()
        .map(|run| JobId(run.job))
        .ok_or_else(|| CallError("no flash is on the page".into()))
}

fn write_disk(core: &Core, id: &str) -> CallResult {
    let flashes = core.flashes().clone();
    let writer = flashes.shared.writer.clone().ok_or_else(|| {
        CallError(
            "this build cannot write a disk: the helper (atlas-helper) is not beside the app"
                .into(),
        )
    })?;
    let (identity, name) = record(core, id, DeviceState::RemovableDisk)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let (image, file) = {
        let mut state = lock(&flashes.shared.state);
        if state
            .disk
            .as_ref()
            .is_some_and(|disk| disk.status == "writing")
        {
            return Err(CallError("a disk is already being written".into()));
        }
        let Some(Image::Ready {
            path, file, bytes, ..
        }) = &state.image
        else {
            return Err(CallError("choose an image first".into()));
        };
        let (image, file, bytes) = (PathBuf::from(path), file.clone(), *bytes);
        state.disk = Some(DiskRun {
            device: id.to_owned(),
            name: name.clone(),
            file: file.clone(),
            status: "writing",
            phase: "checking",
            input_done: 0,
            input_total: bytes,
            written: 0,
            drops: 0,
            words: String::new(),
            report: None,
            started_ms: now_ms(),
            cancel: Arc::clone(&cancel),
        });
        (image, file)
    };
    flashes.shared.dirty.notify_one();
    core.log().breadcrumb(&format!("writing {file} to {name}"));
    let core = core.clone();
    tokio::task::spawn_blocking(move || {
        let shared = Arc::clone(&flashes.shared);
        let mut progress = |step: WriteProgress| {
            if let Some(disk) = lock(&shared.state).disk.as_mut() {
                match step {
                    WriteProgress::CheckingImage { .. } => disk.phase = "checking",
                    WriteProgress::Preparing => disk.phase = "preparing",
                    WriteProgress::Writing {
                        input_done,
                        input_total,
                        written,
                    } => {
                        disk.phase = "writing";
                        (disk.input_done, disk.input_total, disk.written) =
                            (input_done, input_total, written);
                    }
                    WriteProgress::LinkDropped {
                        written,
                        drops,
                        reason,
                        ..
                    } => {
                        disk.phase = "dropped";
                        (disk.written, disk.drops, disk.words) = (written, drops, reason);
                    }
                    WriteProgress::Reattaching { reason, .. } => {
                        disk.phase = "reattaching";
                        disk.words = reason;
                    }
                    WriteProgress::Resuming { written, .. } => {
                        disk.phase = "resuming";
                        disk.written = written;
                        disk.words.clear();
                    }
                }
            }
            shared.dirty.notify_one();
        };
        let result = writer.write(&identity, &image, &mut progress, &cancel);
        let status = match &result {
            Ok(_) => "written",
            Err(_) if cancel.load(Ordering::Relaxed) => "cancelled",
            Err(_) => "failed",
        };
        if let Err(words) = &result
            && status == "failed"
        {
            core.log()
                .failed_call("disk.write", &format!("{file} to {name}"), words);
        }
        if let Some(disk) = lock(&flashes.shared.state).disk.as_mut() {
            disk.status = match status {
                "written" => "done",
                other => other,
            };
            match result {
                Ok(report) => disk.report = Some(report),
                Err(words) => disk.words = words,
            }
        }
        flashes.remember(&name, status, false);
        flashes.shared.dirty.notify_one();
    });
    Ok(Value::Null)
}

/// The `flash.*` and `disk.*` calls.
pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    let flashes = core.flashes();
    match name {
        "flash.pick_image" => pick_image(core).await,
        "flash.drop_image" => {
            #[derive(Deserialize)]
            struct DropImage {
                ota: bool,
            }
            let DropImage { ota } = args(name, arguments)?;
            let path = core.take_drop()?;
            let file = file_name(&path);
            if !is_local_image(&file) {
                return Err(CallError::from("Drop a .flash, .img.xz or .img OS image."));
            }
            if ota {
                // Selection only. The user's Install click goes through board.slots.install.
                Ok(json!({ "path": path, "name": file }))
            } else {
                load_image_path(core, path).await
            }
        }
        "flash.releases" => fetch_releases(core, arguments).await,
        "flash.download_release" => download_release(core, arguments).await,
        "flash.clear_image" => {
            lock(&flashes.shared.state).image = None;
            flashes.shared.dirty.notify_one();
            Ok(Value::Null)
        }
        "flash.connect_installation" => {
            #[derive(Deserialize)]
            struct Connect {
                job: u64,
                fingerprint: String,
            }
            let Connect { job, fingerprint } = args(name, arguments)?;
            let changed = || {
                CallError(
                    "The installed board changed or disconnected. Check the USB connection.".into(),
                )
            };
            let selected = |run: &Run| {
                run.job == job && run.new_identity.as_deref() == Some(fingerprint.as_str())
            };
            let (installed, target) = {
                let state = lock(&flashes.shared.state);
                let run = state
                    .run
                    .as_ref()
                    .filter(|run| selected(run))
                    .ok_or_else(changed)?;
                let proof = flashes
                    .shared
                    .seen
                    .replacement(core, run)
                    .ok_or_else(changed)?;
                (proof, run.flow.as_ref().ok_or_else(changed)?.target.clone())
            };
            let scheme = Scheme::built_in().map_err(CallError)?;
            if !tokio::task::spawn_blocking(move || installed.live(scheme, &target))
                .await
                .unwrap_or(false)
            {
                return Err(changed());
            }
            {
                let mut state = lock(&flashes.shared.state);
                let run = state
                    .run
                    .as_mut()
                    .filter(|run| selected(run))
                    .ok_or_else(changed)?;
                let installed = flashes
                    .shared
                    .seen
                    .replacement(core, run)
                    .filter(|i| i.fingerprint == fingerprint)
                    .ok_or_else(changed)?;
                if !core
                    .sessions()
                    .is_some_and(|sessions| sessions.accept_key(&installed.address, installed.key))
                {
                    return Err(changed());
                }
                *lock(&flashes.shared.seen.installed) = None;
                run.new_identity = None;
                run.say("Connecting to the new installation with the confirmed key.");
            }
            flashes.shared.dirty.notify_one();
            core.scan_now();
            Ok(Value::Null)
        }
        "flash.start" => {
            let OnDevice { id } = args(name, arguments)?;
            core.log().breadcrumb(&format!("flash started on {id}"));
            start(core, &id).await
        }
        // Retry now: the wait before the next try is cut short, a stopped flash goes on, a refused
        // step is asked once more.
        "flash.retry" => {
            on_control(core, |run| {
                let waiting = run.flow.as_ref().and_then(|flow| {
                    flow.steps.iter().find_map(|step| match &step.state {
                        StepState::Retrying {
                            attempt,
                            retry_at_ms,
                            ..
                        } => Some((step.key, *attempt, *retry_at_ms)),
                        _ => None,
                    })
                });
                if let Some((key, attempt, at)) = waiting {
                    let now = now_ms();
                    let left = (run.flow_started_ms + at).saturating_sub(now);
                    run.cut_short_ms = Some(now);
                    run.say(&format!(
                        "{}: Retry now: attempt {} starts now, {left} ms before its wait was over",
                        step_word(key),
                        attempt + 1
                    ));
                }
                if arguments.get("restart_loader").and_then(Value::as_bool) == Some(true) {
                    if run.bootloader_on_port
                        && run.flow.as_ref().is_some_and(|flow| {
                            matches!(
                                flow.step(StepKey::Flasher),
                                StepState::Retrying { .. }
                                    | StepState::Stopped { .. }
                                    | StepState::Refused { .. }
                            ) && matches!(flow.step(StepKey::Write), StepState::Pending)
                        })
                    {
                        run.control.retry_startup();
                    }
                } else {
                    run.control.retry_now();
                }
            })?;
            Ok(Value::Bool(true))
        }
        // The manual off: nothing is tried again until Retry.
        "flash.stop" => {
            on_control(core, |run| run.control.stop())?;
            Ok(Value::Bool(true))
        }
        // The flow sees the press, and its job is cancelled with it.
        "flash.cancel" => {
            on_control(core, |run| run.control.cancel())?;
            Ok(Value::Bool(core.jobs().cancel(run_job(core)?)))
        }
        // Takes a finished run off the page.
        "flash.dismiss" => {
            let mut state = lock(&flashes.shared.state);
            if state.run.as_ref().is_some_and(Run::finished) {
                state.run = None;
            }
            drop(state);
            flashes.shared.dirty.notify_one();
            Ok(Value::Null)
        }
        "disk.write" => {
            let OnDevice { id } = args(name, arguments)?;
            write_disk(core, &id)
        }
        "disk.cancel" => {
            if let Some(disk) = lock(&flashes.shared.state).disk.as_ref() {
                disk.cancel.store(true, Ordering::Relaxed);
            }
            Ok(Value::Null)
        }
        "disk.dismiss" => {
            let mut state = lock(&flashes.shared.state);
            if state
                .disk
                .as_ref()
                .is_some_and(|disk| disk.status != "writing")
            {
                state.disk = None;
            }
            drop(state);
            flashes.shared.dirty.notify_one();
            Ok(Value::Null)
        }
        _ => Err(CallError(format!("no call named `{name}` in this build"))),
    }
}

/// Default GitHub releases repository for OS images (overrideable via `ATLAS_RELEASE_REPO` or call arg).
const DEFAULT_RELEASE_REPO: &str = "Prometheus-Dynamics/HeliOS";

#[derive(Deserialize)]
struct ReleasesArgs {
    #[serde(default)]
    repo: Option<String>,
    #[serde(default)]
    channel: Option<String>,
}

#[derive(Deserialize)]
struct DownloadReleaseArgs {
    url: String,
    name: String,
    #[serde(default)]
    board_id: Option<String>,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

fn is_local_image(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".flash") || lower.ends_with(".img.xz") || lower.ends_with(".img")
}

fn is_image_asset(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".flash")
        || lower.ends_with(".img.xz")
        || lower.ends_with(".bundle")
        || lower.ends_with(".tar")
}

fn filter_release_entries(raw: Vec<GhRelease>, channel: &str) -> Vec<Value> {
    raw.into_iter()
        .filter(|rel| channel != "stable" || !rel.prerelease)
        .filter_map(|rel| {
            let assets: Vec<Value> = rel
                .assets
                .into_iter()
                .filter(|a| is_image_asset(&a.name))
                .map(|a| {
                    json!({
                        "name": a.name,
                        "size": a.size,
                        "url": a.browser_download_url,
                    })
                })
                .collect();
            if assets.is_empty() {
                return None;
            }
            Some(json!({
                "tag": rel.tag_name,
                "name": rel.name.unwrap_or_else(|| rel.tag_name.clone()),
                "prerelease": rel.prerelease,
                "published_at": rel.published_at,
                "notes": rel.body.unwrap_or_default(),
                "html_url": rel.html_url,
                "assets": assets,
            }))
        })
        .collect()
}

async fn fetch_releases(core: &Core, arguments: Value) -> CallResult {
    let parsed: ReleasesArgs = if arguments.is_null() {
        ReleasesArgs {
            repo: None,
            channel: None,
        }
    } else {
        args("flash.releases", arguments)?
    };
    let channel = parsed
        .channel
        .filter(|c| !c.trim().is_empty())
        .unwrap_or_else(|| core.settings().channel);
    let repo = parsed
        .repo
        .filter(|r| !r.trim().is_empty())
        .or_else(|| std::env::var("ATLAS_RELEASE_REPO").ok())
        .unwrap_or_else(|| DEFAULT_RELEASE_REPO.to_owned());

    if *core.mode() == crate::core::Mode::Sim {
        return Ok(json!({
            "repo": repo,
            "channel": channel,
            "releases": [
                {
                    "tag": "v2027.0.0-beta.1",
                    "name": "HeliOS 2027.0.0-beta.1",
                    "prerelease": channel != "stable",
                    "published_at": "2026-12-16T00:00:00Z",
                    "notes": "HeliOS 2027.0.0-beta.1 OS release with signed A/B slot bundle, live telemetry, and updated runtime services.",
                    "html_url": format!("https://github.com/{repo}/releases/tag/v2027.0.0-beta.1"),
                    "assets": [
                        {
                            "name": "helios-raze-2027.0.0-beta.1.flash",
                            "size": 36_938_320u64,
                            "url": "sim://release/helios-raze-2027.0.0-beta.1.flash",
                        }
                    ]
                }
            ]
        }));
    }

    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=10");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(format!("atlas-app/{}", crate::VERSION))
        .build()
        .map_err(|e| CallError(format!("HTTP client error: {e}")))?;
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| CallError(format!("Could not reach GitHub Releases ({repo}): {e}")))?;
    if !resp.status().is_success() {
        return Err(CallError(format!(
            "GitHub Releases ({repo}) returned HTTP {}",
            resp.status()
        )));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| CallError(format!("Failed reading release list: {e}")))?;
    let raw: Vec<GhRelease> = serde_json::from_str(&body)
        .map_err(|e| CallError(format!("Could not parse GitHub Releases JSON: {e}")))?;

    let releases = filter_release_entries(raw, &channel);

    Ok(json!({
        "repo": repo,
        "channel": channel,
        "releases": releases,
    }))
}

async fn download_release(core: &Core, arguments: Value) -> CallResult {
    let parsed: DownloadReleaseArgs = args("flash.download_release", arguments)?;
    let safe_name: String = parsed
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe_name.is_empty() {
        return Err(CallError("release asset name is empty".into()));
    }
    core.log()
        .breadcrumb(&format!("download release asset {safe_name}"));

    if *core.mode() == crate::core::Mode::Sim {
        if let Some(board_id) = parsed.board_id.filter(|s| !s.trim().is_empty()) {
            return Ok(json!({
                "ok": true,
                "simulated": true,
                "name": safe_name,
                "board_id": board_id,
                "detail": format!("Downloaded {safe_name} (simulated release) ready to install."),
            }));
        }
        return Ok(json!({
            "ok": true,
            "simulated": true,
            "name": safe_name,
            "detail": format!("Downloaded {safe_name} (simulated release)."),
        }));
    }

    if !(parsed.url.starts_with("https://") || parsed.url.starts_with("http://")) {
        return Err(CallError("release URL must be http(s)".into()));
    }
    let dir = core
        .dirs()
        .map(|d| d.state.join("releases"))
        .unwrap_or_else(|| std::env::temp_dir().join("atlas-releases"));
    std::fs::create_dir_all(&dir)
        .map_err(|e| CallError(format!("could not create release cache dir: {e}")))?;
    let dest = dir.join(&safe_name);
    let tmp = dir.join(format!("{safe_name}.part"));

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .user_agent(format!("atlas-app/{}", crate::VERSION))
        .build()
        .map_err(|e| CallError(format!("HTTP client error: {e}")))?;
    let resp = client
        .get(&parsed.url)
        .send()
        .await
        .map_err(|e| CallError(format!("Download failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(CallError(format!(
            "Download returned HTTP {}",
            resp.status()
        )));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| CallError(format!("Download read failed: {e}")))?;
    let len = bytes.len() as u64;
    std::fs::write(&tmp, &bytes).map_err(|e| CallError(format!("Failed writing release: {e}")))?;
    std::fs::rename(&tmp, &dest)
        .map_err(|e| CallError(format!("Failed finalizing release file: {e}")))?;

    if parsed.board_id.as_deref().unwrap_or("").is_empty() {
        let _ = load_image_path(core, dest.clone()).await?;
    }
    Ok(json!({
        "ok": true,
        "path": dest.display().to_string(),
        "name": safe_name,
        "bytes": len,
    }))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn local_image_names_match_the_os_image_formats() {
        for file in ["camera.flash", "cam 1.IMG.XZ", "board.img"] {
            assert!(is_local_image(file));
        }
        for file in [
            "notes.txt",
            "board.flash.minisig",
            "archive.tar.xz",
            "no-extension",
        ] {
            assert!(!is_local_image(file));
        }
    }

    /// The flash page names the Rockchip boot ROM as its link driver does.
    #[cfg(feature = "sim")]
    #[test]
    fn the_rockchip_label_is_the_link_drivers_name() {
        assert_eq!(ROCKCHIP_LABEL, atlas_driver_rockchip::LINK_NAME);
    }

    fn disk_identity() -> Identity {
        Identity {
            key: DeviceKey::from_static("removable-disk", "CARD-1"),
            model: Some("SD card".into()),
            state: DeviceState::RemovableDisk,
            lemnos: atlas_types::LemnosState::Absent,
            versions: BTreeMap::new(),
            name: None,
            link: atlas_types::LinkId::new("disks"),
            address: "/dev/sim-card".into(),
            attributes: BTreeMap::from([("size-bytes".to_string(), "64000000000".to_string())]),
        }
    }

    /// One cap: the runs' (the jobs' timing as the core runs them), the flash flow's MAX_BACKOFF and
    /// the page's "capped at" are one value, 5 s in the product, and a test build's scale divides
    /// them alike.
    #[test]
    fn the_runs_the_flash_flow_and_the_page_share_one_cap_between_tries() {
        assert_eq!(
            atlas_flash_flow::MAX_BACKOFF,
            Duration::from_secs(5),
            "the product's cap stays 5 s"
        );
        for scale in [1, 50] {
            let runs = crate::core::run_timing(scale).backoff.cap;
            assert_eq!(
                runs,
                atlas_flash_flow::MAX_BACKOFF / scale,
                "the jobs' cap at scale {scale} must be the flash flow's MAX_BACKOFF scaled alike"
            );
            let view = Flashes::new(
                Vec::new(),
                None,
                None,
                crate::core::run_timing(scale).backoff,
                Arc::default(),
            )
            .view();
            assert_eq!(
                view["backoff_cap_ms"].as_u64(),
                Some(u64::try_from(runs.as_millis()).unwrap()),
                "the flash page's \"capped at\" at scale {scale} must be the runs' cap: {view}"
            );
        }
    }

    #[test]
    fn the_helper_is_asked_for_one_disk_one_image_and_the_size_that_was_chosen() {
        let arguments = HelperWriter::arguments(
            &disk_identity(),
            Path::new("/images/a.img.xz"),
            Path::new("/work/p.jsonl"),
            Path::new("/work/p.cancel"),
        )
        .unwrap();
        assert_eq!(
            arguments,
            [
                "write",
                "--device",
                "/dev/sim-card",
                "--image",
                "/images/a.img.xz",
                "--expected-size",
                "64000000000",
                "--progress",
                "/work/p.jsonl",
                "--cancel-file",
                "/work/p.cancel",
            ]
        );
        let mut unsized_disk = disk_identity();
        unsized_disk.attributes.clear();
        assert!(
            HelperWriter::arguments(
                &unsized_disk,
                Path::new("/a"),
                Path::new("/p"),
                Path::new("/c")
            )
            .is_err()
        );
    }

    #[test]
    fn the_helpers_lines_are_read_as_progress_a_result_or_its_error() {
        let progress = r#"{"type":"progress","progress":{"phase":"writing","input_done":5,"input_total":10,"written":4096}}"#;
        std::assert_matches!(
            serde_json::from_str::<HelperLine>(progress).unwrap(),
            HelperLine::Progress {
                progress: WriteProgress::Writing { written: 4096, .. }
            }
        );
        let done = r#"{"type":"done","report":{"bytes_written":10,"sha256":"ab","verified":true,"seconds":1}}"#;
        std::assert_matches!(
            serde_json::from_str::<HelperLine>(done).unwrap(),
            HelperLine::Done { report } if report.verified && report.bytes_written == 10
        );
        let error = r#"{"type":"error","message":"sda holds the running system"}"#;
        std::assert_matches!(
            serde_json::from_str::<HelperLine>(error).unwrap(),
            HelperLine::Error { message } if message.contains("running system")
        );
    }

    #[test]
    fn sizes_and_log_levels_are_written_the_way_the_page_shows_them() {
        assert_eq!(bytes_words(999), "999 B");
        assert_eq!(bytes_words(1_500_000), "1.5 MB");
        assert_eq!(bytes_words(64_000_000_000), "64 GB");
        assert_eq!(log_line("warn: loader: odd").level, "warn");
        assert_eq!(log_line("warn: loader: odd").text, "loader: odd");
        assert_eq!(log_line("usb: 1-3").level, "info");
        assert_eq!(
            usb_id("2207:350b"),
            Some(UsbId {
                vendor: 0x2207,
                product: 0x350b
            })
        );
        assert_eq!(usb_id("nope"), None);
    }

    fn board(serial: &str, slot: Option<&str>) -> Identity {
        Identity {
            key: DeviceKey::board("test-family", serial).unwrap(),
            model: None,
            state: DeviceState::Running,
            lemnos: atlas_types::LemnosState::Absent,
            versions: slot
                .map(|slot| BTreeMap::from([("slot".to_string(), slot.to_string())]))
                .unwrap_or_default(),
            name: None,
            link: atlas_types::LinkId::new("network"),
            address: "orion+tcp://10.0.0.2:9200".into(),
            attributes: BTreeMap::new(),
        }
    }

    /// The first boot of a flashed board: the scan identified a board whose serial ends with the
    /// boot ROM's, running the slot written, after the restart. Anything else is not it.
    #[test]
    fn a_first_boot_is_the_boot_roms_board_seen_running_the_slot_after_its_restart() {
        let seen = SeenBoards::default();
        let before = std::time::Instant::now();
        // Seen running the slot before the restart: not this boot.
        seen.saw(&board("00000000da0d98773b10f9c1", Some("slot-a")));
        std::thread::sleep(Duration::from_millis(5));
        let restart = std::time::Instant::now();
        assert_eq!(seen.running("3b10f9c1", "slot-a", restart), None);
        assert!(seen.running("3b10f9c1", "slot-a", before).is_some());
        // After it: another slot, another board, and a node with no hardware facts are not it.
        seen.saw(&board("00000000da0d98773b10f9c1", Some("slot-b")));
        seen.saw(&board("1111111111111111", Some("slot-a")));
        let mut node = board("ffffffff3b10f9c1", Some("slot-a"));
        node.key = DeviceKey::node("ab:cd").unwrap();
        seen.saw(&node);
        assert_eq!(seen.running("3b10f9c1", "slot-a", restart), None);
        assert_eq!(seen.running("", "slot-b", restart), None);
        // The board answers running the slot written, its serial in any case.
        seen.saw(&board("00000000DA0D98773B10F9C1", Some("slot-a")));
        let words = seen.running("3B10F9C1", "slot-a", restart).unwrap();
        assert!(
            words.contains("running slot-a") && words.contains("10.0.0.2"),
            "{words}"
        );
    }

    #[test]
    fn detect_stream_checks_xz_magic_regardless_of_extension() {
        let dir = tempfile::tempdir().expect("tempdir");
        let xz_no_ext = dir.path().join("image-no-ext");
        std::fs::write(&xz_no_ext, [0xfd, b'7', b'z', b'X', b'Z', 0x00, 0x01]).unwrap();
        assert_eq!(detect_stream(&xz_no_ext).unwrap(), Stream::Xz);

        let raw_named_xz = dir.path().join("raw.img.xz");
        std::fs::write(&raw_named_xz, b"plain raw disk bytes").unwrap();
        assert_eq!(detect_stream(&raw_named_xz).unwrap(), Stream::Raw);
    }

    #[test]
    fn boot_checks_refresh_the_temporary_hello_and_keep_the_installed_key() {
        use orion::node::{Fact, Node};
        let watch = LemnosSlotWatch::new(Arc::default(), None, Duration::ZERO, Duration::ZERO);
        let observe = |key, state: &str, serial: &str, slot: &str| {
            let node = Node {
                name: "board".into(),
                cluster: String::new(),
                public_key: [key; 32],
                fingerprint: String::new(),
                revision: 1,
                time_ms: 0,
                facts: [("state", state), ("serial", serial), ("version.slot", slot)]
                    .into_iter()
                    .filter(|(_, value)| !value.is_empty())
                    .map(|(name, value)| Fact {
                        name: name.into(),
                        ty: 4,
                        value: value.as_bytes().to_vec(),
                    })
                    .collect(),
            };
            watch.inspect_peer(&node, "0123abcd", "slot-a")
        };
        let id = "000000000123abcd";
        assert!(matches!(
            observe(1, "flasher", id, "slot-a"),
            BootReply::Refresh(_)
        ));
        assert!(matches!(
            observe(2, "running", "aaaaaaaa", "slot-a"),
            BootReply::Wait(_)
        ));
        assert!(watch.installed_key.get().is_none());
        assert!(matches!(
            observe(3, "running", id, ""),
            BootReply::Refresh(_)
        ));
        assert!(matches!(
            observe(3, "recovery", id, "slot-a"),
            BootReply::Refresh(_)
        ));
        assert!(matches!(
            observe(3, "running", id, "slot-b"),
            BootReply::Refresh(_)
        ));
        assert!(matches!(
            observe(4, "running", id, "slot-a"),
            BootReply::Wait(_)
        ));
        assert!(matches!(
            observe(3, "running", id, "slot-a"),
            BootReply::Confirmed(_)
        ));
    }

    #[cfg(feature = "sim")]
    #[tokio::test]
    async fn boot_watch_reads_a_fresh_signed_hello_when_the_slot_appears_late() {
        use atlas_flash_flow::SlotWatch;
        use atlas_sim_node::{Hello, Kind, SimNode};

        let dir = atlas_sim_node::socket::node_dir("app-late-boot-slot").unwrap();
        let hello = Hello {
            slot: String::new(),
            ..Hello::default()
        };
        let node = SimNode::start_owned(dir, &Kind::WithLemnos(hello), None).unwrap();
        // A single loopback subnet resolves to the simulator's listener.
        let scheme = Scheme::parse(&format!(
            "scheme=serial-hash-v1\nbase=127.0.0.0/30\nprefix=30\npeer_port={}",
            node.network().port()
        ))
        .unwrap();
        let watch = LemnosSlotWatch::new(
            Arc::default(),
            Some(scheme),
            atlas_sim_node::DEADLINE,
            Duration::from_millis(20),
        );
        let target = Target {
            key: "rpi:89abcdef".into(),
            board: "example-board".into(),
            family: "rpi".into(),
            port: "1-4".into(),
        };
        let ready = Notify::new();
        let on_wait = |words: String| {
            if words.contains("Waiting for its running slot") {
                ready.notify_one();
            }
        };
        let (result, changed) = tokio::join!(
            watch.booted(&target, "slot-b", &on_wait),
            tokio::time::timeout(atlas_sim_node::DEADLINE, async {
                ready.notified().await;
                node.change_hello(|hello| hello.slot = "slot-b".into());
            })
        );
        changed.expect("the watcher first saw a board without a slot");
        assert!(result.unwrap().contains("running slot-b"));

        let installed = lock(&watch.seen.installed)
            .clone()
            .expect("signed first boot");
        // The inventory is still pinned to the old OS. Reproduce an actual
        // signed mismatch at exactly the address that passed the slot check.
        let sessions = Sessions::new(Arc::new(RealPause));
        let handle = sessions
            .handle_pinned(&scheme.peer(target_serial(&target)).unwrap(), [5; 32])
            .unwrap();
        let mut changes = handle.watch();
        let replacement = tokio::time::timeout(
            atlas_sim_node::DEADLINE,
            changes.wait_for(|p| matches!(p, Presence::Replaced { .. })),
        )
        .await
        .unwrap()
        .unwrap()
        .clone();
        assert!(installed.matches(&target, "slot-b", &replacement));
        assert!(installed.live(scheme, &target));
        let mut wrong_key = installed.clone();
        wrong_key.key = [5; 32];
        assert!(!wrong_key.live(scheme, &target));
        assert!(!installed.matches(&target, "slot-a", &replacement));
        assert!(!installed.matches(&target, "slot-b", &Presence::Searching));
        assert!(!installed.matches(
            &target,
            "slot-b",
            &Presence::Replaced {
                expected: [5; 32],
                found: Some([6; 32]),
            }
        ));
        let mut other = target.clone();
        other.port = "1-5".into();
        assert!(!installed.matches(&other, "slot-b", &replacement));
        other.port.clone_from(&target.port);
        other.key = "rpi:88888888".into();
        assert!(!installed.matches(&other, "slot-b", &replacement));
        assert!(handle.node_key().is_none());
        assert!(sessions.accept_key(&installed.address, installed.key));
        let _ = tokio::time::timeout(
            atlas_sim_node::DEADLINE,
            changes.wait_for(|p| matches!(p, Presence::Found(_))),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(handle.node_key(), Some(installed.key));
    }

    #[tokio::test]
    async fn lemnos_slot_watch_waits_until_seen_boards_reports_slot_after_restart() {
        use atlas_flash_flow::SlotWatch;

        let seen = Arc::new(SeenBoards::default());
        let watch = LemnosSlotWatch::new(
            Arc::clone(&seen),
            None,
            Duration::from_millis(30),
            Duration::from_millis(5),
        );
        let target = Target {
            key: "rpi:3b10f9c1".into(),
            board: "example-board".into(),
            family: "rpi".into(),
            port: "1-4".into(),
        };
        // Seen before the watch starts: does not count as the post-restart first boot.
        seen.saw(&board("00000000da0d98773b10f9c1", Some("slot-a")));
        std::thread::sleep(Duration::from_millis(5));

        match watch.booted(&target, "slot-a", &|_| {}).await {
            Err(StepError::Again(words)) => {
                assert!(words.contains("not come back running slot-a"), "{words}");
            }
            other => panic!("expected Again before first boot, got {other:?}"),
        }

        // Once the scan sees the board running slot-a after restart, booted succeeds.
        seen.saw(&board("00000000da0d98773b10f9c1", Some("slot-a")));
        let words = watch
            .booted(&target, "slot-a", &|_| {})
            .await
            .expect("slot watch succeeds once board is seen running slot-a");
        assert!(words.contains("running slot-a"), "{words}");
    }

    /// `LemnosRom` wires `atlas_first_flash::OrionFlasher` against the core's `PushKind` and
    /// `Jobs`, enforcing `is_flasher_of` on the real Orion session (waiting on a running node,
    /// refusing another board's serial).
    #[cfg(feature = "sim")]
    #[tokio::test]
    async fn lemnos_rom_seams_run_orion_flasher_against_core_push_kind() {
        use std::str::FromStr;

        #[derive(Clone)]
        struct FixedReach(atlas_session::Handle);

        #[async_trait]
        impl Reach for FixedReach {
            async fn reach(
                &self,
                _target: &Target,
                _say: &flow::Say<'_>,
            ) -> Result<atlas_session::Handle, StepError> {
                Ok(self.0.clone())
            }
        }

        struct DummyLoader;

        #[async_trait]
        impl flow::Loader for DummyLoader {
            fn family(&self) -> &str {
                "rpi"
            }

            fn label(&self) -> &str {
                "USB boot ROM"
            }

            async fn load(
                &self,
                _target: &Target,
                _say: &flow::Say<'_>,
            ) -> Result<Loaded, StepError> {
                Ok(Loaded::default())
            }
        }

        let dir = atlas_sim_node::socket::node_dir("app-lemnos-rom").expect("node dir");
        let _ = std::fs::remove_dir_all(&dir);
        let node = atlas_sim_node::SimNode::start(&dir).expect("sim node starts");
        let sessions = Sessions::new(Arc::new(RealPause));
        let address = orion::Address::from_str(&format!("orion+tcp://{}", node.network())).unwrap();
        let handle = sessions.handle(&address).expect("session handle");
        tokio::time::timeout(
            Duration::from_secs(30),
            handle
                .watch()
                .wait_for(|presence| matches!(presence, Presence::Found(_))),
        )
        .await
        .expect("connected")
        .expect("watch open");

        let scratch = tempfile::tempdir().expect("scratch");
        let push_kind = PushKind::new();
        let jobs = atlas_jobs::Jobs::open(
            scratch.path().join("jobs.json"),
            vec![push_kind.clone()],
            atlas_jobs::Events::new(64),
            atlas_files::job_timing(),
            atlas_jobs::DeviceHolds::new(),
        )
        .await
        .expect("jobs open");

        let seen = Arc::new(SeenBoards::default());
        let rom = Arc::new(LemnosRom::new(
            || Arc::new(DummyLoader),
            move || FixedReach(handle.clone()),
            "Lemnos RAM flasher boot set".into(),
            "Lemnos system.flash/1 over Orion".into(),
            "Streams image via system.flash/1".into(),
            move || {
                Arc::new(LemnosSlotWatch::new(
                    Arc::clone(&seen),
                    None,
                    Duration::from_millis(50),
                    Duration::from_millis(10),
                ))
            },
        ));
        let ctx = FlashContext { push_kind, jobs };
        let seams = rom.seams(&board("0123456789abcdef", Some("slot-a")), &ctx);

        let same_board = Target {
            key: "rpi:0123456789abcdef".into(),
            board: "simulated".into(),
            family: "rpi".into(),
            port: "1-4".into(),
        };
        match seams.flasher.find(&same_board, &|_| {}).await {
            Err(StepError::Again(words)) => assert!(words.contains("running"), "{words}"),
            Err(other) => panic!("expected Again for running node, got Err({other:?})"),
            Ok(_) => panic!("expected Again for running node, got Ok"),
        }

        let other_board = Target {
            key: "rpi:fedcba9876543210".into(),
            board: "simulated".into(),
            family: "rpi".into(),
            port: "1-4".into(),
        };
        match seams.flasher.find(&other_board, &|_| {}).await {
            Err(StepError::Refused(words)) => {
                assert!(words.contains("0123456789abcdef"), "{words}");
            }
            Err(other) => panic!("expected Refused for another board, got Err({other:?})"),
            Ok(_) => panic!("expected Refused for another board, got Ok"),
        }
    }

    #[test]
    fn release_sourcing_targets_helios_and_drops_empty_asset_releases() {
        assert_eq!(DEFAULT_RELEASE_REPO, "Prometheus-Dynamics/HeliOS");
        let raw = vec![
            GhRelease {
                tag_name: "v2027.0.0-beta.1".into(),
                name: Some("HeliOS 2027.0.0-beta.1".into()),
                body: None,
                prerelease: true,
                published_at: None,
                html_url: None,
                assets: vec![
                    GhAsset {
                        name: "SHA256SUMS.txt".into(),
                        size: 128,
                        browser_download_url: "https://example.invalid/SHA256SUMS.txt".into(),
                    },
                    GhAsset {
                        name: "helios-raze-2027.0.0-beta.1.flash".into(),
                        size: 1024,
                        browser_download_url: "https://example.invalid/helios.flash".into(),
                    },
                ],
            },
            GhRelease {
                tag_name: "v2027.0.0-notes-only".into(),
                name: None,
                body: None,
                prerelease: false,
                published_at: None,
                html_url: None,
                assets: vec![GhAsset {
                    name: "SHA256SUMS.txt".into(),
                    size: 64,
                    browser_download_url: "https://example.invalid/SHA256SUMS.txt".into(),
                }],
            },
        ];

        let beta = filter_release_entries(
            serde_json::from_value(serde_json::json!([
                {
                    "tag_name": "v2027.0.0-beta.1",
                    "name": "HeliOS 2027.0.0-beta.1",
                    "prerelease": true,
                    "assets": [
                        { "name": "SHA256SUMS.txt", "size": 128, "browser_download_url": "https://example.invalid/SHA256SUMS.txt" },
                        { "name": "helios-raze-2027.0.0-beta.1.flash", "size": 1024, "browser_download_url": "https://example.invalid/helios.flash" }
                    ]
                },
                {
                    "tag_name": "v2027.0.0-notes-only",
                    "prerelease": false,
                    "assets": [
                        { "name": "SHA256SUMS.txt", "size": 64, "browser_download_url": "https://example.invalid/SHA256SUMS.txt" }
                    ]
                }
            ]))
            .unwrap(),
            "beta",
        );
        assert_eq!(beta.len(), 1);
        assert_eq!(beta[0]["tag"], "v2027.0.0-beta.1");
        assert_eq!(beta[0]["assets"].as_array().unwrap().len(), 1);

        let stable = filter_release_entries(raw, "stable");
        assert!(stable.is_empty());
    }
}
