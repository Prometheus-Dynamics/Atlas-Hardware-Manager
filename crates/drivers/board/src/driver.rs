//! The board driver: the one `Driver` that finds Orion nodes and identifies them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use atlas_driver::{Driver, DriverError, DriverManifest, Serves};
use atlas_session::{Handle, Pause, Presence, RealPause, Seed, Sessions};
use atlas_types::{
    Candidate, CapabilitySet, Family, Identity, LemnosState, Link, LinkId, LinkKind,
};
use orion::Address;
use orion::node::Node;
use tokio::sync::watch;

use crate::discovery::{self, AddressSource, HeardSource, fingerprint};
use crate::hosted::{self, DeviceHost};
use crate::identity;
use crate::lemnos;

/// The label this driver is listed under. It serves every family, so the label is only the
/// scan's name for it. No device's key carries it: a node's key is its own kind (see
/// [`atlas_types::DeviceKey`]).
pub const FAMILY: &str = "orion";
/// How long `identify` waits for a node that was seen but has just dropped out.
const IDENTIFY_WAIT: Duration = Duration::from_secs(2);
/// How long a node's identity is held through a republish of its hello facts: a board key that
/// goes missing is kept for this long after the last read that had it. A bridge that republishes
/// its session (a fact came or went) says every fact again well within this.
pub const BLIP_HOLD: Duration = Duration::from_secs(5);
/// The link kinds this driver discovers nodes on.
pub const LINK_KINDS: [LinkKind; 3] = [
    LinkKind::UsbNetwork,
    LinkKind::Ethernet,
    LinkKind::UsbSerial,
];

/// Finds and identifies Orion nodes at the addresses it was given, on the links they sit on.
///
/// It serves [`Serves::Any`]: a node's family comes from its identity. The connection to each
/// node is a session from [`atlas_session`]: the first scan that names a node starts its
/// monitor. A node that is up is offered by `discover`; one that is gone is not, until its
/// monitor finds it again.
#[derive(Debug)]
pub struct BoardDriver {
    manifest: DriverManifest,
    seeds: Vec<Seed>,
    sources: Vec<Arc<dyn AddressSource>>,
    /// Last direct addresses per link. Liveness and identity always come from the sessions.
    direct: Mutex<BTreeMap<LinkId, Vec<String>>>,
    sessions: Arc<Sessions>,
    /// Nodes that have published Lemnos facts or offers. Once one has, it is expected to answer
    /// for Lemnos from then on, even while its facts are gone (after its own restart).
    expects_lemnos: Mutex<BTreeSet<String>>,
    /// Node keys the caller already knows, by address. A node whose monitor starts with a key
    /// is pinned to it from its first connect.
    known_keys: Mutex<BTreeMap<String, [u8; 32]>>,
    /// The identity each node was last read with, by address, and when it was last read with a
    /// board key (see [`BoardDriver::settle`]).
    known: Mutex<BTreeMap<String, Known>>,
    /// Nodes in this process that host devices ([`hosted`]): their devices are offered, never they.
    hosts: Vec<Arc<DeviceHost>>,
}

/// The identity a node was last held to, and when it was last read with its board key.
#[derive(Debug)]
struct Known {
    identity: Identity,
    seen: Instant,
}

/// What a node answers for its identity: its hello document, what its Lemnos is doing, and
/// whether the node is expected to run Lemnos.
struct Answer {
    node: Node,
    lemnos: LemnosState,
    expected: bool,
}

impl BoardDriver {
    /// A driver for the nodes at `seeds`, waiting between tries for real.
    pub fn new(seeds: Vec<Seed>) -> Self {
        Self::with_pause(seeds, Arc::new(RealPause))
    }

    /// As [`BoardDriver::new`], with the wait between tries chosen by the caller.
    pub fn with_pause(seeds: Vec<Seed>, pause: Arc<dyn Pause>) -> Self {
        Self::with_sessions(seeds, Arc::new(Sessions::new(pause)))
    }

    /// A driver that keeps its nodes' sessions in `sessions`, which the caller shares. Readings,
    /// actions, slots and files reach a node through the same registry, so a node has one
    /// connection whoever asks: the scan here, a page there.
    pub fn with_sessions(seeds: Vec<Seed>, sessions: Arc<Sessions>) -> Self {
        Self::with_sources(seeds, Vec::new(), sessions)
    }

    /// As [`BoardDriver::with_sessions`], also querying dynamic [`AddressSource`]s on each scan
    /// (for example USB-NCM `serial-hash-v1` interface detection or mDNS browsing).
    pub fn with_sources(
        seeds: Vec<Seed>,
        sources: Vec<Arc<dyn AddressSource>>,
        sessions: Arc<Sessions>,
    ) -> Self {
        Self {
            manifest: DriverManifest {
                family: Family::new(FAMILY),
                name: "Orion node".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                link_kinds: LINK_KINDS.to_vec(),
                priority: 0,
            },
            seeds,
            sources,
            direct: Mutex::default(),
            sessions,
            expects_lemnos: Mutex::new(BTreeSet::new()),
            known_keys: Mutex::new(BTreeMap::new()),
            known: Mutex::new(BTreeMap::new()),
            hosts: Vec::new(),
        }
    }

    /// Also offers the devices `host` hosts, on its link ([`hosted`]).
    #[must_use]
    pub fn hosting(mut self, host: Arc<DeviceHost>) -> Self {
        self.hosts.push(host);
        self
    }

    /// The session registry this driver keeps its nodes in.
    #[must_use]
    pub fn sessions(&self) -> &Arc<Sessions> {
        &self.sessions
    }

    /// Says which key the node at `address` is known by. Its session is pinned to that key from
    /// its first connect, so a different node at the address is refused. It takes effect when
    /// the node's session starts: a session that is already running keeps the key it has.
    pub fn know_key(&self, address: &Address, key: [u8; 32]) {
        lock(&self.known_keys).insert(address.to_string(), key);
    }

    /// Stops watching the node at `address` until [`BoardDriver::turn_on`]. This is the manual
    /// off: nothing turns a node off by itself, and a scan does not start it again.
    pub fn turn_off(&self, address: &str) {
        lock(&self.expects_lemnos).remove(address);
        lock(&self.known).remove(address);
        self.sessions.turn_off(address);
    }

    /// Watches the node at `address` again after [`BoardDriver::turn_off`].
    pub fn turn_on(&self, address: &str) {
        self.sessions.turn_on(address);
    }

    fn expects_lemnos(&self, address: &str) -> bool {
        lock(&self.expects_lemnos).contains(address)
    }

    /// USB and Ethernet are scanned separately. Keep direct sightings on both, but avoid
    /// a trip through a controller if another link already reaches the board directly.
    fn direct_elsewhere(&self, link: &LinkId, direct: &[Address]) -> BTreeSet<String> {
        let mut links = lock(&self.direct);
        links.insert(
            link.clone(),
            direct
                .iter()
                .filter(|a| !matches!(a, Address::Through { .. }))
                .map(ToString::to_string)
                .collect(),
        );
        links
            .iter()
            .filter(|(id, _)| *id != link)
            .flat_map(|(_, addresses)| addresses)
            .filter_map(|address| self.sessions.existing(address))
            .filter_map(fingerprint)
            .collect()
    }

    /// Both paths use the same manual off and pin checks.
    fn probe(&self, address: &Address) -> Option<String> {
        let known = lock(&self.known_keys).get(&address.to_string()).copied();
        let handle = match known {
            Some(key) => self.sessions.handle_pinned(address, key),
            None => self.sessions.handle(address),
        }?;
        fingerprint(handle)
    }

    /// Keeps a node's identity from changing across a republish.
    ///
    /// When a fact comes or goes, the bridge publishes its session again: the node's facts and
    /// its Lemnos actions are said again, and for a moment a read finds neither. A read in that
    /// window that lacks the board key the node had keeps the identity it had, for up to
    /// [`BLIP_HOLD`] after the last read that had the key. In that window a failed Lemnos probe
    /// is the blip, not a fault, so the held Lemnos state stays answering. After the hold a missing
    /// board key is the node's identity: a fact that is really gone is reported once the hold runs out.
    fn settle(&self, address: &str, fresh: Identity, now: Instant) -> Identity {
        let mut known = lock(&self.known);
        let held = match known.get(address) {
            Some(last)
                if last.identity.key.is_board()
                    && (!fresh.key.is_board()
                        || (fresh.key == last.identity.key
                            && fresh.model.is_none()
                            && last.identity.model.is_some()))
                    && now.duration_since(last.seen) < BLIP_HOLD =>
            {
                let mut held = last.identity.clone();
                held.lemnos = match (&fresh.lemnos, &last.identity.lemnos) {
                    (LemnosState::NotAnswering { .. }, LemnosState::Answering) => {
                        LemnosState::Answering
                    }
                    _ => fresh.lemnos.clone(),
                };
                Some((held, last.seen))
            }
            _ => None,
        };
        match held {
            Some((held, seen)) => {
                known.insert(
                    address.to_owned(),
                    Known {
                        identity: held.clone(),
                        seen,
                    },
                );
                held
            }
            None => {
                known.insert(
                    address.to_owned(),
                    Known {
                        identity: fresh.clone(),
                        seen: now,
                    },
                );
                fresh
            }
        }
    }
}

impl BoardDriver {
    /// The devices `host` has Ready now, as candidates on `link`. A host that is not running yet, or not
    /// answering, has none.
    async fn hosted_on(&self, host: &DeviceHost, link: &Link) -> Vec<Candidate> {
        let Some(address) = host.address() else {
            return Vec::new();
        };
        let Some(handle) = self.sessions.handle(&address) else {
            return Vec::new();
        };
        if !matches!(handle.presence(), Presence::Found(_)) {
            return Vec::new();
        }
        let Ok(names) = handle.with_client(hosted::ready_devices).await else {
            return Vec::new();
        };
        names
            .iter()
            .map(|name| Candidate {
                link: link.id.clone(),
                family: self.manifest.family.clone(),
                address: hosted::candidate_address(&address, name),
            })
            .collect()
    }

    /// The identity of the device on `resource` that the host at `host` hosts.
    async fn identify_hosted(
        &self,
        candidate: &Candidate,
        host: &str,
        resource: &str,
    ) -> Result<Identity, DriverError> {
        let handle = self.sessions.existing(host).ok_or_else(|| {
            DriverError::Unsupported(format!("{host} is not a host this driver was told about"))
        })?;
        let name = resource.to_owned();
        let board = handle
            .with_client(move |orion| hosted::board_entry(orion, &name))
            .await
            .map_err(|error| unreachable(&candidate.address, &error.to_string()))?
            .map_err(|reason| unreachable(&candidate.address, &reason))?;
        hosted::identity(resource, &board, &candidate.link, &candidate.address)
            .map_err(DriverError::Incompatible)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[async_trait]
impl Driver for BoardDriver {
    fn manifest(&self) -> &DriverManifest {
        &self.manifest
    }

    fn serves(&self) -> Serves {
        Serves::Any
    }

    async fn discover(&self, link: &Link) -> Result<Vec<Candidate>, DriverError> {
        let mut direct = discovery::addresses_with_sources(&self.seeds, &self.sources, link);
        // Explicit pass-through seeds are usable too, but cannot relay or beat a direct peer.
        direct.sort_by_key(|address| matches!(address, Address::Through { .. }));
        let heard = HeardSource::read(&direct, &self.sessions).await;
        let elsewhere = self.direct_elsewhere(&link.id, &direct);
        let addresses =
            discovery::found_on(direct, heard, elsewhere, |address| self.probe(address));
        let mut found: Vec<_> = addresses
            .into_iter()
            .map(|address| Candidate {
                link: link.id.clone(),
                family: self.manifest.family.clone(),
                address: address.to_string(),
            })
            .collect();
        for host in self.hosts.iter().filter(|host| host.link() == &link.id) {
            found.extend(self.hosted_on(host, link).await);
        }
        Ok(found)
    }

    async fn identify(&self, candidate: &Candidate) -> Result<Identity, DriverError> {
        if let Some((host, resource)) = hosted::split_candidate(&candidate.address) {
            return self.identify_hosted(candidate, host, resource).await;
        }
        let handle: Handle = self.sessions.existing(&candidate.address).ok_or_else(|| {
            DriverError::Unsupported(format!(
                "{} is not a node this driver was told about",
                candidate.address
            ))
        })?;
        let mut presence = handle.watch();
        if !wait_found(&mut presence).await {
            let reason = match &*presence.borrow() {
                Presence::Lost(reason) => reason.clone(),
                Presence::Replaced { .. } => {
                    "the address answers with another node key: the board was replaced".into()
                }
                Presence::Searching | Presence::Found(_) => "not answering yet".into(),
            };
            return Err(unreachable(&candidate.address, &reason));
        }
        let was_expected = self.expects_lemnos(&candidate.address);
        let number = handle.session();
        let answer = handle
            .with_client(move |orion| {
                let mut node = orion.node()?;
                let expected = was_expected || lemnos::published_by(&node);
                let lemnos = if expected {
                    let first = lemnos::probe(orion, number)?;
                    if !first.settled && matches!(first.state, LemnosState::NotAnswering { .. }) {
                        // The bridge may have dropped and republished its session between
                        // `orion.node()` and `lemnos::probe()`. Re-read `orion.node()` so a torn
                        // read never pairs pre-drop facts with a mid-drop probe; if the hello
                        // revision moved (the bridge already republished), probe once more.
                        let after = orion.node()?;
                        let moved = after.revision != node.revision;
                        node = after;
                        if moved && lemnos::published_by(&node) {
                            lemnos::probe(orion, number)?.state
                        } else {
                            first.state
                        }
                    } else {
                        first.state
                    }
                } else {
                    LemnosState::Absent
                };
                Ok(Answer {
                    node,
                    lemnos,
                    expected,
                })
            })
            .await
            .map_err(|error| unreachable(&candidate.address, &error.to_string()))?;
        if answer.expected {
            lock(&self.expects_lemnos).insert(candidate.address.clone());
        }
        let fresh = identity::identity(
            &answer.node,
            &answer.lemnos,
            &candidate.link,
            &candidate.address,
        )?;
        Ok(self.settle(&candidate.address, fresh, Instant::now()))
    }

    fn capabilities(&self, device: &Identity) -> CapabilitySet {
        if hosted::is_hosted(device) {
            return hosted::capabilities();
        }
        identity::capabilities(device)
    }
}

fn unreachable(address: &str, reason: &str) -> DriverError {
    DriverError::Unreachable(format!("{address}: {reason}"))
}

/// Whether the monitor has found the node within the identify wait.
async fn wait_found(presence: &mut watch::Receiver<Presence>) -> bool {
    let waited = tokio::time::timeout(
        IDENTIFY_WAIT,
        presence.wait_for(|presence| matches!(presence, Presence::Found(_))),
    )
    .await;
    matches!(waited, Ok(Ok(_)))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use atlas_types::{DeviceKey, DeviceState, LinkId};

    use super::*;

    fn read(key: DeviceKey, lemnos: LemnosState) -> Identity {
        Identity {
            key,
            model: Some("test-model".into()),
            state: DeviceState::Running,
            lemnos,
            versions: BTreeMap::from([("os".to_owned(), "1.0.0".to_owned())]),
            name: None,
            link: LinkId::new("usbnet:a"),
            address: "x".into(),
            attributes: BTreeMap::new(),
        }
    }

    fn board_read(lemnos: LemnosState) -> Identity {
        read(
            DeviceKey::board("test-family", "0123456789abcdef").unwrap(),
            lemnos,
        )
    }

    fn node_read(lemnos: LemnosState) -> Identity {
        read(DeviceKey::node("ab:cd").unwrap(), lemnos)
    }

    fn driver() -> BoardDriver {
        BoardDriver::with_pause(Vec::new(), Arc::new(atlas_session::RealPause))
    }

    fn not_answering() -> LemnosState {
        LemnosState::NotAnswering {
            reason: "-4: not answering".into(),
        }
    }

    #[test]
    fn a_board_key_is_kept_through_a_republish_and_then_reported_gone() {
        let driver = driver();
        let t0 = Instant::now();
        let first = driver.settle("a", board_read(LemnosState::Answering), t0);
        assert!(first.key.is_board());
        // Inside the hold, a read that lacks the facts is the identity the node had.
        let held = driver.settle(
            "a",
            node_read(LemnosState::Answering),
            t0 + Duration::from_secs(1),
        );
        assert_eq!(held.key, first.key);
        assert_eq!(held.versions, first.versions);
        // Past the hold, the missing key is the node's own.
        let gone = driver.settle("a", node_read(LemnosState::Answering), t0 + BLIP_HOLD);
        assert!(!gone.key.is_board(), "{gone:?}");
    }

    #[test]
    fn a_failed_lemnos_probe_in_the_blip_is_not_a_fault_and_outside_it_is() {
        let driver = driver();
        let t0 = Instant::now();
        driver.settle("a", board_read(LemnosState::Answering), t0);
        // The blip: the facts and the probe are both missing.
        let during = driver.settle("a", node_read(not_answering()), t0 + Duration::from_secs(1));
        assert_eq!(during.lemnos, LemnosState::Answering, "not a fault");
        // The facts are back and the probe answers: the read is the node's own again.
        let after = driver.settle(
            "a",
            board_read(LemnosState::Answering),
            t0 + Duration::from_secs(2),
        );
        assert!(after.key.is_board());
        // Past the hold, the same failed probe is a fault.
        let fault = driver.settle("a", node_read(not_answering()), t0 + BLIP_HOLD * 2);
        assert_eq!(fault.lemnos, not_answering());
    }

    #[test]
    fn a_board_key_whose_probe_fails_with_its_facts_present_is_reported_as_a_fault() {
        let driver = driver();
        let t0 = Instant::now();
        driver.settle("a", board_read(LemnosState::Answering), t0);
        let fault = driver.settle(
            "a",
            board_read(not_answering()),
            t0 + Duration::from_secs(1),
        );
        assert_eq!(fault.lemnos, not_answering());
        assert!(fault.key.is_board());
    }

    #[test]
    fn a_node_that_never_had_a_board_key_is_not_held() {
        let driver = driver();
        let t0 = Instant::now();
        let plain = driver.settle("a", node_read(LemnosState::Absent), t0);
        assert_eq!(plain.lemnos, LemnosState::Absent);
        assert!(!plain.key.is_board());
    }
}
