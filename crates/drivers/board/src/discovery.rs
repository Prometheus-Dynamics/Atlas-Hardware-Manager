//! Where a scan looks for Orion nodes.
//!
//! Static seeds (`Seed`) and dynamic [`AddressSource`]s (such as USB-NCM `serial-hash-v1`
//! interface detection or mDNS `_orion._tcp.local.` browsing) both feed `addresses_on`. Discovery
//! proves nothing: a node found here is only offered after it answers Identify (see
//! [`crate::BoardDriver`]).

use std::collections::BTreeSet;
use std::sync::Arc;

use atlas_types::Link;
use orion::Address;

use atlas_session::Seed;

/// A dynamic source of candidate Orion node addresses on a link (for example USB-NCM
/// `serial-hash-v1` subnets on the host or mDNS `_orion._tcp.local.` peers).
pub trait AddressSource: Send + Sync + std::fmt::Debug {
    /// Candidate Orion addresses currently seen on `link`.
    fn addresses_on(&self, link: &Link) -> Vec<Address>;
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
