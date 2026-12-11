//! Reads a node's devices, descriptions, readings and logs on its live session.
//!
//! This runs only inside [`atlas_session::Handle::with_client`], on the node's monitor thread,
//! which is the one place Orion's client may be used. A subscription is made once for each
//! session and kept: a topic's subscriber is not Send, so it lives on that thread, in a slot
//! keyed by the node's address. The slot names the connection it belongs to (the node's identity
//! as its monitor saw it on connect); a slot from an earlier connection is dropped, and its
//! subscriptions are made again on the new one. The comm core's session number is not used: a
//! restarted node numbers its sessions again from the start. Nothing is subscribed twice in one
//! session, and nothing is subscribed that a session does not need, so the slots are bounded by
//! the topics the node lists. A camera preview is the exception to "kept": it is subscribed by a
//! frame read and dropped once the reads stop (see [`FRAME_IDLE`]).
//!
//! A device's description is asked for once when this connection first sees the device, and again
//! only when its description generation moves (see [`crate::describe`]). The device's topics are
//! subscribed before the ask, so a change made while asking is seen by the next read.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use atlas_board::{identity, lemnos};
use atlas_session::Backoff;
use atlas_session::lemnos as session_lemnos;
use atlas_types::{Identity, LemnosState, LinkId};
use orion::Orion;
use orion::provider::ResourceState;
use orion::topics::{FieldId, FieldType, Next, Status, Subscriber};
use orion::types::NodeName;
use orion_msg_topics::Declare;
use orion_wire::Decode;

use crate::describe::{Asked, Refresh, fetch, is_due};
use crate::description::DescriptionState;
use crate::device::{
    LIVE_FIELD, RESOURCE_KIND, RESOURCE_PREFIX, RawDevice, RawField, RawTopic, TopicLive,
    generation_of,
};
use crate::logs::{BoardClock, CLOCK_TOPIC, LOG_CAPACITY, LOG_TOPIC};
use crate::value::{Scalar, decode};

/// The refresh in progress for a hardware reader: its answers are kept here, not on the
/// connection, so they outlive a session that fails. Only the refresh whose number a read was
/// given is written to.
pub(crate) type RefreshCell = Mutex<Option<Refresh>>;

thread_local! {
    /// The live state of each node this thread serves, by the node's address.
    static LIVE: RefCell<BTreeMap<String, Live>> = const { RefCell::new(BTreeMap::new()) };
}

/// How long after its subscription a topic with no sample yet makes a read say that its first samples
/// are due ([`Read::first_samples_due`]). The sim node's and a board's topics publish at least once a
/// second; a topic quiet for longer is read at the app's usual pace.
pub(crate) const FIRST_SAMPLE_WAIT: Duration = Duration::from_secs(1);

/// Maximum camera preview frame payload read from an Orion topic (1 MiB).
pub(crate) const MAX_FRAME_BYTES: usize = 1024 * 1024;

/// How long a preview topic subscribed for frame reads is kept after its last read. A shown preview
/// is read back to back, so a pause this long means nothing shows it, and the subscription goes:
/// the board sends a subscribed preview whether or not anyone reads it (measured on a board
/// 2026-12-05: about 2 MB/s on its USB link while the preview was never read again).
pub(crate) const FRAME_IDLE: Duration = Duration::from_secs(3);

/// The one field of a Styx preview topic. board: Styx 89fea20d crates/tools/preview/src/topic.rs:104
/// (`fields![preview: Bytes]`), unchanged at 1889a3cf. Named here so a snapshot lists a camera's
/// preview without subscribing to it.
pub(crate) const STYX_PREVIEW_FIELD: &str = "preview";

/// A camera preview topic discovered on the node (a topic carrying a `FieldType::Bytes` frame
/// field, e.g. JPEG/PNG/WebP preview frames from a camera device or vision app).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CameraTopic {
    /// The Orion topic name (e.g. `lemnos.cam0.preview` or `camera.front.preview`).
    pub topic: String,
    /// The `Bytes` field name within the topic (e.g. `frame` or `jpeg`).
    pub field: String,
    /// The owning resource name (e.g. `lemnos.cam0` or `camera.front`).
    pub resource: String,
    /// Whether the publisher is currently live.
    pub live: bool,
    /// The Styx camera whose preview this is, as Styx lists it; `None` for a device's own frames.
    pub styx: Option<StyxCamera>,
}

/// Styx's camera listing topic. board: Styx 89fea20d crates/out/orion/src/control/wire.rs:21
/// (`TOPIC_CAMERAS`); its field `cameras_json` is the cameras as `styx.list` gives them
/// (`bridge.rs:440`).
pub const STYX_CAMERAS: &str = "styx.cameras";

/// A camera as Styx lists it (Styx 89fea20d `CameraSummary`), the fields Atlas reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyxCamera {
    /// The camera's id in Styx (`styx.set_control`'s `camera`).
    pub id: String,
    /// Its Orion resource (`styx.<camera>`).
    pub resource: String,
    /// The topic its previews are published on, when it has a preview.
    pub preview_topic: Option<String>,
    /// Whether it has a processed stream (an ISP): only then does it take `rotation` and `colour`.
    pub processed: bool,
    /// Its state (`streaming`, `stopped`, ...), as Styx says it.
    pub state: Option<String>,
    /// What it is, in Styx's own words (its config's `label`, Styx 5a353b93): a replay camera says so here.
    pub label: Option<String>,
    /// Whether it plays back recorded frames rather than a sensor's: Styx lists `replay_frames` only for a
    /// replay (Styx 5a353b93).
    pub replay: bool,
}

impl StyxCamera {
    /// The cameras of a `cameras_json` text; nothing from a text that is not the listing.
    #[must_use]
    pub fn listing(text: &str) -> Vec<Self> {
        let Ok(serde_json::Value::Array(cameras)) = serde_json::from_str(text) else {
            return Vec::new();
        };
        let text = |camera: &serde_json::Value, key: &str| {
            camera
                .get(key)
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        };
        cameras
            .iter()
            .filter_map(|camera| {
                Some(Self {
                    id: text(camera, "id")?,
                    resource: text(camera, "resource").unwrap_or_default(),
                    preview_topic: text(camera, "preview_topic"),
                    processed: camera.get("isp").is_some_and(|isp| !isp.is_null()),
                    state: text(camera, "state"),
                    label: text(camera, "label").filter(|label| !label.is_empty()),
                    replay: camera
                        .get("replay_frames")
                        .is_some_and(|frames| !frames.is_null()),
                })
            })
            .collect()
    }
}

/// What one read of a node found, as plain data the caller takes off the thread.
#[derive(Debug)]
pub(crate) struct Read {
    /// Who the node is.
    pub identity: Identity,
    /// The device resources it lists, with their topics read and their descriptions.
    pub devices: Vec<RawDevice>,
    /// Camera preview topics carrying `Bytes` frame fields discovered on the node.
    pub camera_topics: Vec<CameraTopic>,
    /// The log lines since the last read, oldest first, with their times.
    pub logs: Vec<(u64, String)>,
    /// How many log lines were lost to the subscriber since the last read.
    pub logs_missed: u64,
    /// Whether a topic subscribed less than [`FIRST_SAMPLE_WAIT`] ago has no sample yet: its first
    /// one is on its way, and the caller reads again soon instead of a whole read interval later.
    pub first_samples_due: bool,
    /// How the board's clock stands, for the lines' wall times.
    pub clock: BoardClock,
}

/// The subscriptions, identity and descriptions one session holds.
#[derive(Default)]
struct Live {
    /// Which connection this state belongs to: see [`read`].
    session: Option<String>,
    /// The monitor's number for that connection: the key of its describe answers (see
    /// `atlas_session::lemnos`). Zero when none.
    number: u64,
    identity: Option<Identity>,
    /// Each topic's subscriber, with when it was subscribed.
    topics: BTreeMap<String, (Subscriber, Instant)>,
    /// The preview topics subscribed for frame reads only, with when each was last read. One not
    /// read for [`FRAME_IDLE`] is dropped ([`expire_frames`]).
    frames: BTreeMap<String, (Subscriber, Instant)>,
    logs: Option<Subscriber>,
    /// The board's `orion.time`, for its clock (see [`BoardClock`]). A board that does not
    /// publish it is waited for, as Orion's subscribe does.
    clock: Option<Subscriber>,
    /// The descriptions asked for on this connection, by device resource name. Only a complete description
    /// or a device that is off is kept here; a refusal of a device that is on is in `retry`.
    asked: BTreeMap<String, Asked>,
    /// The devices whose description was refused while on, with the backoff for the next ask.
    retry: BTreeMap<String, Retry>,
    /// Whether the Lemnos probe's answer is final for this connection (see `lemnos::Probe`). Until it is,
    /// the probe is asked again, on `probe_after`.
    lemnos_settled: bool,
    /// The backoff between probes while the answer is not final; restarted by a final answer.
    probe_backoff: Backoff,
    /// When the next probe may be asked, while the answer is not final.
    probe_after: Option<Instant>,
}

/// A refused description of a device that is on: when it may be asked again, the backoff for that ask, the
/// start of the stretch of refusals, and the board's words for the last one.
#[derive(Clone, Debug)]
struct Retry {
    after: Instant,
    backoff: Backoff,
    since: Instant,
    reason: String,
}

/// Reads the node at `address` on `orion`'s connection, which is the connection `session` names.
///
/// The state kept for the node is for one connection. `session` is the node's identity as the
/// monitor saw it on connect (its key fingerprint and clock at that connect): every connection
/// has its own, where the comm core's session number is reused by a restarted node and cannot
/// tell two connections apart. A state from another connection is dropped, and its
/// subscriptions and descriptions are made again on this one. `refresh`, when a refresh is in
/// progress, is its cell and its number: a device that has answered that refresh is held, and
/// every other device is asked.
///
/// The outer `Err` is the session (the caller applies the failure rule); the inner `Err` is a
/// reading this crate cannot make from what the node said (the session is up).
pub(crate) fn read(
    orion: &Orion,
    address: &str,
    session: &str,
    number: u64,
    link: &LinkId,
    refresh: Option<(&RefreshCell, u64)>,
) -> Result<Result<Read, String>, orion::Error> {
    LIVE.with(|cell| {
        let mut slots = cell.borrow_mut();
        let live = slots.entry(address.to_owned()).or_default();
        if live.session.as_deref() != Some(session) {
            // The connection this state belonged to is gone: its describe answers go with it.
            session_lemnos::forget_session(live.number);
            *live = Live {
                session: Some(session.to_owned()),
                number,
                ..Live::default()
            };
        }
        live.read(orion, link, address, number, refresh)
    })
}

impl Live {
    fn read(
        &mut self,
        orion: &Orion,
        link: &LinkId,
        address: &str,
        number: u64,
        refresh: Option<(&RefreshCell, u64)>,
    ) -> Result<Result<Read, String>, orion::Error> {
        orion.pump(Duration::ZERO)?;
        // The probe is asked until its answer is final: a transient one (the device is not answering yet)
        // is not kept, and the next read asks again, on the backoff.
        let due = self.probe_after.is_none_or(|after| Instant::now() >= after);
        if self.identity.is_none() || (!self.lemnos_settled && due) {
            let node = orion.node()?;
            let probe = if lemnos::published_by(&node) {
                lemnos::probe(orion, number)?
            } else {
                lemnos::Probe {
                    state: LemnosState::Absent,
                    settled: true,
                }
            };
            match identity::identity(&node, &probe.state, link, address) {
                Ok(identity) => self.identity = Some(identity),
                Err(error) => return Ok(Err(format!("the node's identity: {error}"))),
            }
            self.lemnos_settled = probe.settled;
            if probe.settled {
                self.probe_backoff.reset();
                self.probe_after = None;
            } else {
                let delay = self.probe_backoff.next_delay();
                self.probe_after = Some(Instant::now() + delay);
            }
        }
        let Some(identity) = self.identity.clone() else {
            return Ok(Err("the node's identity is not known".into()));
        };

        let mut devices = Vec::new();
        let mut camera_topics = Vec::new();
        let mut listed = BTreeSet::new();
        let mut first_samples_due = false;
        for resource in orion.resources(RESOURCE_PREFIX)? {
            if resource.kind != RESOURCE_KIND {
                continue;
            }
            let mut topics = Vec::new();
            // A topic subscribed in this pass is read in the same pass, before its first sample has
            // arrived, so a board just opened showed "This board reports no readings" until the
            // app's next read (measured 2026-11-27: tiles at 1.4-1.5 s after open, the first read
            // at 0.3 s showed none). The read says so (`first_samples_due`), and the app reads again
            // soon while it holds (user approval 2026-11-27).
            for name in &resource.topics {
                if !self.topics.contains_key(name) {
                    let subscriber = orion.subscribe(name)?;
                    self.topics
                        .insert(name.clone(), (subscriber, Instant::now()));
                }
                if let Some((subscriber, since)) = self.topics.get_mut(name) {
                    let (topic, bytes_fields) = read_topic(name, subscriber);
                    let res_lo = resource.name.to_ascii_lowercase();
                    let is_indicator = res_lo.contains("ring")
                        || res_lo.contains("light")
                        || res_lo.contains("led")
                        || res_lo.contains("indicator");
                    if !is_indicator {
                        for field in bytes_fields {
                            camera_topics.push(CameraTopic {
                                topic: name.clone(),
                                field,
                                resource: resource.name.clone(),
                                live: topic.live == TopicLive::Live,
                                styx: None,
                            });
                        }
                    }
                    first_samples_due |= since.elapsed() < FIRST_SAMPLE_WAIT && !has_sample(&topic);
                    topics.push(topic);
                }
            }
            // The topics are subscribed before the description is asked for, so a change made
            // during the ask is seen by the next read.
            // LOCK: Lemnos 6716ee04 publishes the per-device generation topic (`lemnos.<device>.description`, field
            // `generation`: publish.rs:208 and :250), and it is followed here. The device-set topic (`lemnos.devices`) is not
            // subscribed: the resource list is read on every snapshot, so an appearing or leaving
            // device is seen there, and its description is asked once when it first shows.
            let description = self.description_of(
                orion,
                number,
                &resource.name,
                generation_of(&topics),
                resource.state == ResourceState::Pending,
                refresh,
            )?;
            listed.insert(resource.name.clone());
            devices.push(RawDevice {
                resource: resource.name,
                state: resource.state,
                topics,
                description,
            });
        }
        // Styx's cameras, as Styx lists them: each camera's preview topic is named in its listing
        // (`preview_topic`). A topic is never taken for a camera by its name. The preview is not
        // subscribed here: a subscribed preview is sent whether or not it is shown, so it is
        // subscribed only by a frame read, and dropped when the reads stop (`read_bytes`).
        let mut seen_cam_topics: BTreeSet<(String, String)> = camera_topics
            .iter()
            .map(|c| (c.topic.clone(), c.field.clone()))
            .collect();
        for camera in self.styx_cameras(orion)? {
            let Some(name) = camera.preview_topic.clone() else {
                continue;
            };
            if seen_cam_topics.insert((name.clone(), STYX_PREVIEW_FIELD.to_owned())) {
                camera_topics.push(CameraTopic {
                    topic: name,
                    field: STYX_PREVIEW_FIELD.to_owned(),
                    resource: camera.resource.clone(),
                    live: camera.state.as_deref() == Some("streaming"),
                    styx: Some(camera.clone()),
                });
            }
        }
        expire_idle(&mut self.frames);
        self.asked.retain(|name, _| listed.contains(name));
        self.retry.retain(|name, _| listed.contains(name));
        session_lemnos::retain_described(number, &listed.iter().cloned().collect::<Vec<_>>());
        if let Some((cell, id)) = refresh
            && let Some(current) = lock(cell).as_mut().filter(|current| current.id == id)
        {
            current.answered.retain(|name, _| listed.contains(name));
        }

        if self.logs.is_none() {
            self.logs = Some(orion.subscribe(LOG_TOPIC)?);
        }
        let (logs, logs_missed) = match self.logs.as_mut() {
            Some(subscriber) => read_logs(subscriber),
            None => (Vec::new(), 0),
        };
        if self.clock.is_none() {
            self.clock = Some(orion.subscribe(CLOCK_TOPIC)?);
        }
        let clock = self
            .clock
            .as_mut()
            .map_or_else(BoardClock::default, read_clock);
        Ok(Ok(Read {
            identity,
            devices,
            camera_topics,
            logs,
            logs_missed,
            first_samples_due,
            clock,
        }))
    }

    /// The description of one device now: held when it is not due, else asked for. During a
    /// refresh the held answer is the refresh's own, so an answer it has received is not asked
    /// again, whatever the connection did since. A device this session has already been described
    /// for (by the Lemnos resolver, at connect) is held as that answer, not asked again. A node with
    /// no name yet is not asked (its state stays pending until it has one).
    fn description_of(
        &mut self,
        orion: &Orion,
        number: u64,
        device: &str,
        generation: Option<u64>,
        off: bool,
        refresh: Option<(&RefreshCell, u64)>,
    ) -> Result<DescriptionState, orion::Error> {
        // A refused description of a device that is on is asked again by the reader, on its backoff (a
        // refresh asks now). Until then it is shown as not answering yet.
        if refresh.is_none()
            && let Some(retry) = self.retry.get(device)
            && Instant::now() < retry.after
        {
            return Ok(DescriptionState::NotYet {
                since: retry.since,
                reason: retry.reason.clone(),
            });
        }
        let mut held = match refresh {
            Some((cell, id)) => {
                // The refresh's answer is also this connection's: once the refresh is over, the
                // connection follows it, and does not ask again.
                let answer = refreshed(cell, id, device);
                if let Some(asked) = &answer {
                    self.asked.insert(device.to_owned(), asked.clone());
                }
                answer
            }
            None => self.asked.get(device).cloned(),
        };
        // Outside a refresh, a device this session has already been described for is held as that
        // answer. A refresh asks every device that has not answered it, so its answer is not shared.
        if held.is_none()
            && refresh.is_none()
            && let Some(answer) = session_lemnos::held_description(number, device)
        {
            // A description carries its own generation. A refusal does not: it was asked at a generation
            // this reader never saw, so it is not taken as current. It is due at the next sample.
            let mut adopted = asked_from(&answer, generation);
            if !matches!(adopted.state, DescriptionState::Described(_)) {
                adopted.generation = None;
            }
            held = Some(adopted);
        }
        if !is_due(held.as_ref(), generation) {
            return Ok(held.map_or(DescriptionState::Pending, |asked| asked.state));
        }
        // A node with no name yet is not asked: its state stays pending until it has one.
        if orion.node()?.name.parse::<NodeName>().is_err() {
            return Ok(DescriptionState::Pending);
        }
        // A held answer that is due has a generation that moved (or an answer that is not the
        // current one), and a refresh asks each device it has not heard from: either way the device
        // is asked again, once, and the session keeps the new answer.
        if held.is_some() || refresh.is_some() {
            session_lemnos::forget_description(number, device);
        }
        let answer = fetch(orion, number, device)?;
        let asked = match &answer {
            // A device that is off is not "not yet": its refusal is its answer, held as before.
            Err(_) if off => asked_from(&answer, generation),
            Err(reason) => {
                let (since, mut backoff) = match self.retry.remove(device) {
                    Some(retry) => (retry.since, retry.backoff),
                    None => (Instant::now(), Backoff::default()),
                };
                let after = Instant::now() + backoff.next_delay();
                self.retry.insert(
                    device.to_owned(),
                    Retry {
                        after,
                        backoff,
                        since,
                        reason: reason.to_string(),
                    },
                );
                self.asked.remove(device);
                Asked {
                    state: DescriptionState::NotYet {
                        since,
                        reason: reason.to_string(),
                    },
                    generation: None,
                }
            }
            Ok(_) => {
                self.retry.remove(device);
                asked_from(&answer, generation)
            }
        };
        if let Some((cell, id)) = refresh {
            answer_refresh(cell, id, device, &asked);
        }
        let state = asked.state.clone();
        if !matches!(state, DescriptionState::NotYet { .. }) {
            self.asked.insert(device.to_owned(), asked);
        }
        Ok(state)
    }
}

/// What a describe answer means as a held state: the description it carries, or its refusal, and the
/// generation it answers (the description's own, or for a refusal, the topic's generation now).
fn asked_from(answer: &session_lemnos::Answer, generation: Option<u64>) -> Asked {
    let (state, answers) = match answer {
        Ok(bytes) => match crate::description::parse_bytes(bytes) {
            Ok(description) => {
                let answers = description.device.generation;
                (DescriptionState::Described(Box::new(description)), answers)
            }
            Err(refusal) => (DescriptionState::Unreadable(refusal), generation),
        },
        Err(reason) => (
            DescriptionState::NotAvailable(reason.to_string()),
            generation,
        ),
    };
    Asked {
        state,
        generation: answers,
    }
}

fn lock(cell: &RefreshCell) -> std::sync::MutexGuard<'_, Option<Refresh>> {
    cell.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The answer a device has given refresh `id`, if it has given one.
fn refreshed(cell: &RefreshCell, id: u64, device: &str) -> Option<Asked> {
    lock(cell)
        .as_ref()
        .filter(|current| current.id == id)
        .and_then(|current| current.answered.get(device).cloned())
}

/// Keeps device `device`'s answer for refresh `id`, if that refresh is still the one in progress.
fn answer_refresh(cell: &RefreshCell, id: u64, device: &str, asked: &Asked) {
    if let Some(current) = lock(cell).as_mut().filter(|current| current.id == id) {
        current.answered.insert(device.to_owned(), asked.clone());
    }
}

/// The newest sample number among the topics of `resources` (a topic `<resource>.<name>`) that the
/// reads of `address` have subscribed on session `number`, or `None` when none of them has a sample
/// or the reads hold another session. A memory read of the subscribers' rings: no call to the node.
/// What [`crate::Hardware::watch_samples`] compares after each pump of the session.
pub(crate) fn newest_sample(address: &str, number: u64, resources: &[String]) -> Option<u64> {
    LIVE.with(|cell| {
        let mut slots = cell.borrow_mut();
        let live = slots.get_mut(address)?;
        if live.number != number {
            return None;
        }
        let mut newest = None;
        for (name, (subscriber, _)) in &mut live.topics {
            let ours = resources.iter().any(|resource| {
                name.strip_prefix(resource.as_str())
                    .is_some_and(|rest| rest.starts_with('.'))
            });
            if !ours {
                continue;
            }
            let fields = subscriber.with_declaration(|declaration| {
                declaration
                    .and_then(|bytes| Declare::decode(bytes).ok())
                    .map_or(0, |declare| declare.fields.iter().flatten().count())
            });
            for index in 0..fields {
                if let Some(sample) = subscriber.latest(FieldId(index as u16)) {
                    newest = newest.max(Some(sample.seq));
                }
            }
        }
        newest
    })
}

/// The newest sample's time (the board's own clock, `SampleTime` in nanoseconds) among the fields of the topics
/// `topics` (whole names, `<resource>.values`) that the reads of `address` have subscribed on session `number`, or
/// `None` when none of them has a sample or the reads hold another session. A sample carries the time the board
/// took it, so a reading sent again keeps its old time: what tells a new sample from a repeat. A memory read of the
/// subscribers' rings, as [`newest_sample`].
pub(crate) fn newest_sample_time(address: &str, number: u64, topics: &[String]) -> Option<u64> {
    LIVE.with(|cell| {
        let mut slots = cell.borrow_mut();
        let live = slots.get_mut(address)?;
        if live.number != number {
            return None;
        }
        let mut newest = None;
        for (name, (subscriber, _)) in &mut live.topics {
            if !topics.iter().any(|topic| topic == name) {
                continue;
            }
            let fields = subscriber.with_declaration(|declaration| {
                declaration
                    .and_then(|bytes| Declare::decode(bytes).ok())
                    .map_or(0, |declare| declare.fields.iter().flatten().count())
            });
            for index in 0..fields {
                if let Some(sample) = subscriber.latest(FieldId(index as u16)) {
                    newest = newest.max(Some(sample.time.as_nanos()));
                }
            }
        }
        newest
    })
}

/// Drops the frame subscriptions not read for [`FRAME_IDLE`].
fn expire_idle(frames: &mut BTreeMap<String, (Subscriber, Instant)>) {
    frames.retain(|_, (_, read)| read.elapsed() < FRAME_IDLE);
}

/// Drops `address`'s frame subscriptions on session `number` that have not been read for
/// [`FRAME_IDLE`], and says whether any is left. Run after each pump of the session (see
/// [`crate::Hardware::read_frame`]), so a preview nothing reads any more stops coming even when no
/// snapshot runs. `false` once the reads hold another session.
pub(crate) fn expire_frames(address: &str, number: u64) -> bool {
    LIVE.with(|cell| {
        let mut slots = cell.borrow_mut();
        let Some(live) = slots.get_mut(address).filter(|live| live.number == number) else {
            return false;
        };
        expire_idle(&mut live.frames);
        !live.frames.is_empty()
    })
}

/// A frame read: the payload, if there is one yet, and whether this read subscribed its topic.
pub(crate) type FrameRead = (Option<Vec<u8>>, bool);

/// Reads the latest raw `FieldType::Bytes` payload from `topic` / `field` on `address`'s live
/// session (for on-demand camera preview frames without bloating the 1 Hz snapshot). A topic the
/// snapshots hold is read there; any other is subscribed by the first read and kept while the reads
/// go on, until [`FRAME_IDLE`] passes without one.
pub(crate) fn read_bytes(
    orion: &Orion,
    address: &str,
    session: &str,
    number: u64,
    topic: &str,
    field: &str,
) -> Result<Result<FrameRead, String>, orion::Error> {
    LIVE.with(|cell| {
        let mut slots = cell.borrow_mut();
        let live = slots.entry(address.to_owned()).or_default();
        if live.session.as_deref() != Some(session) {
            session_lemnos::forget_session(live.number);
            *live = Live {
                session: Some(session.to_owned()),
                number,
                ..Live::default()
            };
        }
        orion.pump(Duration::ZERO)?;
        expire_idle(&mut live.frames);
        let mut subscribed = false;
        let subscriber = if let Some((subscriber, _)) = live.topics.get_mut(topic) {
            subscriber
        } else {
            if !live.frames.contains_key(topic) {
                let subscriber = orion.subscribe(topic)?;
                live.frames
                    .insert(topic.to_owned(), (subscriber, Instant::now()));
                subscribed = true;
            }
            let Some((subscriber, read)) = live.frames.get_mut(topic) else {
                return Ok(Ok((None, subscribed)));
            };
            *read = Instant::now();
            subscriber
        };
        let declared: Vec<(String, FieldType)> = subscriber.with_declaration(|declaration| {
            declaration
                .and_then(|bytes| Declare::decode(bytes).ok())
                .map(|declare| {
                    declare
                        .fields
                        .iter()
                        .flatten()
                        .map(|f| (f.name.to_owned(), f.ty))
                        .collect()
                })
                .unwrap_or_default()
        });
        let found = declared
            .iter()
            .enumerate()
            .find(|(_, (name, ty))| *ty == FieldType::Bytes && (field.is_empty() || name == field));
        let Some((index, _)) = found else {
            return Ok(Ok((None, subscribed)));
        };
        let Some(sample) = subscriber.latest(FieldId(index as u16)) else {
            return Ok(Ok((None, subscribed)));
        };
        if sample.payload.len() > MAX_FRAME_BYTES {
            return Ok(Err(format!(
                "frame on {topic} is {} bytes, over the {MAX_FRAME_BYTES}-byte preview cap",
                sample.payload.len()
            )));
        }
        Ok(Ok((Some(sample.payload.to_vec()), subscribed)))
    })
}

/// One topic as it is now: its publisher's state, each scalar field's newest value, and the names
/// of any `FieldType::Bytes` fields (for on-demand camera preview).
impl Live {
    /// Styx's cameras as its listing (`styx.cameras`) last said; none from a node without Styx,
    /// whose topic is waited for as Orion's subscribe does.
    fn styx_cameras(&mut self, orion: &Orion) -> Result<Vec<StyxCamera>, orion::Error> {
        if !self.topics.contains_key(STYX_CAMERAS) {
            let subscriber = orion.subscribe(STYX_CAMERAS)?;
            self.topics
                .insert(STYX_CAMERAS.to_owned(), (subscriber, Instant::now()));
        }
        let Some((subscriber, _)) = self.topics.get_mut(STYX_CAMERAS) else {
            return Ok(Vec::new());
        };
        let (topic, _) = read_topic(STYX_CAMERAS, subscriber);
        Ok(topic
            .fields
            .iter()
            .find(|field| field.name == "cameras_json")
            .and_then(|field| match &field.value {
                Some(Scalar::Text(text)) => Some(StyxCamera::listing(text)),
                _ => None,
            })
            .unwrap_or_default())
    }
}

fn read_topic(name: &str, subscriber: &mut Subscriber) -> (RawTopic, Vec<String>) {
    let live = match subscriber.status() {
        Status::Waiting => TopicLive::Waiting,
        Status::Live => TopicLive::Live,
        // A topic its publisher withdrew reads as gone too: the topic is not there, which is not a
        // fault of the node.
        Status::PublisherGone => TopicLive::Gone,
    };
    // The declaration gives each field's name and type. It is there once the topic is.
    let declared: Vec<(String, FieldType)> = subscriber.with_declaration(|declaration| {
        declaration
            .and_then(|bytes| Declare::decode(bytes).ok())
            .map(|declare| {
                declare
                    .fields
                    .iter()
                    .flatten()
                    .map(|field| (field.name.to_owned(), field.ty))
                    .collect()
            })
            .unwrap_or_default()
    });
    let mut bytes_fields = Vec::new();
    let fields = declared
        .into_iter()
        .enumerate()
        .map(|(index, (name, ty))| {
            if ty == FieldType::Bytes {
                bytes_fields.push(name.clone());
            }
            let value = subscriber
                .latest(FieldId(index as u16))
                .and_then(|sample| decode(&ty, sample.payload));
            RawField { name, value }
        })
        .collect();
    (
        RawTopic {
            name: name.to_owned(),
            live,
            fields,
        },
        bytes_fields,
    )
}

/// Whether a topic read has had a sample: it is not waiting for its publisher, and a field has a value.
/// A values topic whose `live` field is false holds only placeholders (READINGS-AGREE): no sample yet.
fn has_sample(topic: &RawTopic) -> bool {
    let not_live = topic
        .fields
        .iter()
        .any(|field| field.name == LIVE_FIELD && field.value == Some(Scalar::Switch(false)));
    topic.live != TopicLive::Waiting
        && !not_live
        && topic.fields.iter().any(|field| field.value.is_some())
}

/// The board's clock as its `orion.time` last said: the newest `synced` and
/// `monotonic_to_wall_ns`, found by their declared names. The offset is read as the integer it
/// is, not through a float, so it keeps its nanoseconds.
fn read_clock(subscriber: &mut Subscriber) -> BoardClock {
    let declared: Vec<(String, FieldType)> = subscriber.with_declaration(|declaration| {
        declaration
            .and_then(|bytes| Declare::decode(bytes).ok())
            .map(|declare| {
                declare
                    .fields
                    .iter()
                    .flatten()
                    .map(|field| (field.name.to_owned(), field.ty))
                    .collect()
            })
            .unwrap_or_default()
    });
    let mut clock = BoardClock::default();
    for (index, (name, ty)) in declared.into_iter().enumerate() {
        let Some(sample) = subscriber.latest(FieldId(index as u16)) else {
            continue;
        };
        match (name.as_str(), ty) {
            ("synced", FieldType::Bool) => {
                clock.synced = sample.payload.first().map(|byte| *byte != 0)
            }
            ("monotonic_to_wall_ns", FieldType::Int) => {
                clock.monotonic_to_wall_ns = sample.payload.try_into().ok().map(i64::from_le_bytes);
            }
            _ => {}
        }
    }
    clock
}

/// The log lines the subscriber has not returned yet, at most one ring's worth per read.
fn read_logs(subscriber: &mut Subscriber) -> (Vec<(u64, String)>, u64) {
    let mut lines = Vec::new();
    let mut missed = 0_u64;
    for _ in 0..LOG_CAPACITY {
        match subscriber.next() {
            Next::Sample(sample) => {
                if sample.field == FieldId(0)
                    && let Some(Scalar::Text(text)) = decode(&FieldType::Text, sample.payload)
                {
                    lines.push((sample.time.as_nanos(), text));
                }
            }
            Next::Skipped(lost) => missed = missed.saturating_add(lost),
            Next::Empty => break,
        }
    }
    (lines, missed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Styx's listing names each camera's preview topic and says whether it has a processed stream (`isp`); an
    /// entry without an id, or a text that is not a list, gives nothing.
    #[test]
    fn styx_listing_gives_each_camera_its_preview_topic() {
        let text = r#"[
            {"id":"lemnos:cam0","resource":"styx.lemnos:cam0","state":"streaming","isp":"rotation=0","preview_topic":"styx.cam0.preview"},
            {"id":"lemnos:cam1","resource":"styx.lemnos:cam1","state":"stopped","isp":null,"label":"replay: simulated field drive, half speed","replay_frames":720},
            {"resource":"no id"}
        ]"#;
        let cameras = StyxCamera::listing(text);
        assert_eq!(
            cameras,
            [
                StyxCamera {
                    id: "lemnos:cam0".into(),
                    resource: "styx.lemnos:cam0".into(),
                    preview_topic: Some("styx.cam0.preview".into()),
                    processed: true,
                    state: Some("streaming".into()),
                    label: None,
                    replay: false,
                },
                StyxCamera {
                    id: "lemnos:cam1".into(),
                    resource: "styx.lemnos:cam1".into(),
                    preview_topic: None,
                    processed: false,
                    state: Some("stopped".into()),
                    label: Some("replay: simulated field drive, half speed".into()),
                    replay: true,
                },
            ]
        );
        assert!(StyxCamera::listing("{\"cameras\":[]}").is_empty());
        assert!(StyxCamera::listing("not json").is_empty());
    }

    /// The listing as a real board published it, read over Orion on 2026-12-05 (`orion-run --topic
    /// styx.cameras 2`; which board and image is in the commit that added it). Its camera is named by
    /// Styx (`lemnos:cam0-sensor`), its preview topic is `styx.<camera id>.preview`, and its ISP is a
    /// name (`pisp`).
    #[test]
    fn a_real_boards_styx_listing_reads() {
        let text = include_str!("../fixtures/styx-cameras-real-board.json");
        assert_eq!(
            StyxCamera::listing(text),
            [StyxCamera {
                id: "lemnos:cam0-sensor".into(),
                resource: "styx.lemnos:cam0-sensor".into(),
                preview_topic: Some("styx.lemnos:cam0-sensor.preview".into()),
                processed: true,
                state: Some("streaming".into()),
                label: None,
                replay: false,
            }]
        );
    }

    fn topic(live: TopicLive, fields: &[(&str, Option<Scalar>)]) -> RawTopic {
        RawTopic {
            name: "values".into(),
            live,
            fields: fields
                .iter()
                .map(|(name, value)| RawField {
                    name: (*name).into(),
                    value: value.clone(),
                })
                .collect(),
        }
    }

    #[test]
    fn a_values_topic_holding_placeholders_has_no_sample_yet() {
        let reading = Some(Scalar::Number(0.0));
        let placeholders = topic(
            TopicLive::Live,
            &[
                ("temp", reading.clone()),
                (LIVE_FIELD, Some(Scalar::Switch(false))),
            ],
        );
        assert!(
            !has_sample(&placeholders),
            "a topic that is not live holds no reading yet"
        );
        let real = topic(
            TopicLive::Live,
            &[
                ("temp", reading.clone()),
                (LIVE_FIELD, Some(Scalar::Switch(true))),
            ],
        );
        assert!(has_sample(&real));
        let without_flag = topic(TopicLive::Live, &[("temp", reading.clone())]);
        assert!(
            has_sample(&without_flag),
            "a topic without the flag reads as before"
        );
        assert!(!has_sample(&topic(
            TopicLive::Waiting,
            &[("temp", reading)]
        )));
    }
}
