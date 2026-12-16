//! Where a scan looks for Orion nodes.
//!
//! Static seeds (`Seed`) and dynamic [`AddressSource`]s (such as USB-NCM `serial-hash-v1`
//! interface detection or mDNS `_orion._tcp.local.` browsing) feed the direct scan. A
//! fresh heard-board list can add one hop through a direct node. Discovery proves nothing:
//! every candidate must answer Identify itself (see [`crate::BoardDriver`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use atlas_session::{Handle, Presence, Seed, Sessions};
use atlas_types::Link;
use orion::Address;
use orion::heard::{HeardBoard, HeardBoards, Trust};
use orion::types::NodeName;

/// A dynamic source of candidate Orion node addresses on a link (for example USB-NCM
/// `serial-hash-v1` subnets on the host or mDNS `_orion._tcp.local.` peers).
pub trait AddressSource: Send + Sync + std::fmt::Debug {
    /// Candidate Orion addresses currently seen on `link`.
    fn addresses_on(&self, link: &Link) -> Vec<Address>;
}

/// One scan's answers, by controller address and signed identity. Never reuse an earlier
/// list on a timeout, a withdrawal, a controller reconnect or an older board.
#[derive(Default)]
pub(super) struct HeardSource(BTreeMap<(String, String), HeardBoards>);

impl HeardSource {
    pub(super) async fn read(direct: &[Address], sessions: &Sessions) -> Self {
        let mut reads = tokio::task::JoinSet::new();
        for address in direct {
            let Address::Network { .. } = address else {
                continue;
            };
            let at = address.to_string();
            let Some(handle) = sessions.existing(&at) else {
                continue;
            };
            let serial = handle.session();
            if serial == 0 {
                continue;
            }
            reads.spawn(async move {
                let boards = handle.with_client(orion::Orion::boards).await.ok()?;
                Some((at, serial, boards))
            });
        }
        // A busy or old peer must not hold the direct scan. All reads share one
        // first-retry interval. Dropping the set cancels any still queued calls.
        let mut answers = Vec::new();
        let _ = tokio::time::timeout(atlas_session::backoff::FIRST, async {
            while let Some(read) = reads.join_next().await {
                if let Ok(Some(answer)) = read {
                    answers.push(answer);
                }
            }
        })
        .await;
        let mut lists = Self::default();
        for (at, serial, boards) in answers {
            // Session numbers are unique across monitors, even after a manual restart.
            if let Some(current) = sessions.existing(&at)
                && current.session() == serial
                && let Some(key) = fingerprint(current)
            {
                lists.0.insert((at, key), boards);
            }
        }
        lists
    }
}

/// The Orion addresses that a scan of `link` should try, from the caller's static seeds.
pub fn addresses_on(seeds: &[Seed], link: &Link) -> Vec<Address> {
    addresses_with_sources(seeds, &[], link)
}

/// The Orion addresses that a scan of `link` should try, combining static seeds and dynamic
/// sources without duplicates (keeping discovery order).
pub fn addresses_with_sources(
    seeds: &[Seed],
    sources: &[Arc<dyn AddressSource>],
    link: &Link,
) -> Vec<Address> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for address in seeds
        .iter()
        .filter(|seed| seed.is_on(link))
        .map(|seed| seed.address.clone())
        .chain(sources.iter().flat_map(|source| source.addresses_on(link)))
    {
        if seen.insert(address.to_string()) {
            out.push(address);
        }
    }
    out
}

pub(super) fn fingerprint(handle: Handle) -> Option<String> {
    match &*handle.watch().borrow() {
        Presence::Found(node) => Some(node.fingerprint.clone()),
        Presence::Searching | Presence::Lost(_) | Presence::Replaced { .. } => None,
    }
}

/// Gather every direct answer before consulting any list. Keying by the session's signed
/// fingerprint keeps the first working address even if discovery reports several names.
pub(super) fn found_on(
    direct: Vec<Address>,
    mut heard: HeardSource,
    elsewhere: BTreeSet<String>,
    mut fingerprint: impl FnMut(&Address) -> Option<String>,
) -> Vec<Address> {
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    let mut via = Vec::new();
    for address in direct {
        let Some(key) = fingerprint(&address) else {
            continue;
        };
        if seen.insert(key.clone()) {
            if matches!(address, Address::Network { .. }) {
                via.push((address.clone(), key));
            }
            found.push(address);
        }
    }
    seen.extend(elsewhere);
    // Only the original direct nodes can relay. A listing can include the node itself,
    // another controller, or an alias of a board already seen through a different node.
    let mut tried = BTreeSet::new();
    for (controller, key) in via {
        let Some(list) = heard.0.remove(&(controller.to_string(), key)) else {
            continue;
        };
        for board in list.boards.into_iter().take(orion_mdns::MOST) {
            let Some(expected) = advertised_key(&board) else {
                continue;
            };
            if seen.contains(expected) {
                continue;
            }
            let Some(route) = board.through(&controller) else {
                continue;
            };
            // A failed or mismatched route must not reserve the announced fingerprint.
            if tried.insert(route.to_string()) && fingerprint(&route).as_deref() == Some(expected) {
                seen.insert(expected.to_owned());
                found.push(route);
            }
        }
    }
    found
}

/// Reject unusable announcements before starting a monitor. An advertised fingerprint
/// is a comparison value only. It is never a session pin or proof of identity.
fn advertised_key(board: &HeardBoard) -> Option<&str> {
    let key = board.key.as_deref()?;
    let hex = key.strip_prefix("sha256:")?;
    (matches!(board.trust, Trust::Open | Trust::Enrolled)
        && u128::from(board.heard_ms_ago) < orion_mdns::KEEP.as_millis()
        && hex.len() == 32
        && hex
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && NodeName::new(&board.name).is_ok())
    .then_some(key)
}

#[cfg(test)]
mod tests;
