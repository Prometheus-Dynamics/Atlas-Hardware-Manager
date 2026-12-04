//! What the UI is sent.
//!
//! State reaches the UI as [`Update`]s: a topic name and the whole current value of that topic.
//! The core keeps the latest value of every topic, so a window that opens (or a subscriber that
//! fell behind) reads them all in one `snapshot` call and then follows the updates. Nothing is
//! replayed.
//!
//! The values here are facts: a device's state, its links, when it was seen. The words and
//! colours a person sees for them are the UI's (`apps/desktop/src/lib`), from the mockups.

use atlas_inventory::{
    DeviceRecord, Health, HistoryKind, Inventory, LinkSighting, Presence, Robot,
};
use atlas_types::{CapabilityKind, CapabilitySet, DeviceKey, Identity, Link, Offers};
use serde::Serialize;
use serde_json::Value;

/// The topics the shell publishes. Pages add their own (see each page's module).
pub mod topic {
    pub const INVENTORY: &str = "inventory";
    pub const SCAN: &str = "scan";
    pub const JOBS: &str = "jobs";
    pub const SETTINGS: &str = "settings";
}

/// One change of state: the topic and its whole new value.
#[derive(Clone, Debug, Serialize)]
pub struct Update {
    pub topic: String,
    pub data: Value,
}

/// One device record, as the UI lists it.
#[derive(Clone, Debug, Serialize)]
pub struct DeviceView {
    /// The record's key as text. It is what a route and a call name the device by.
    pub id: String,
    pub key: DeviceKey,
    /// The user's label, then the device's own name, then its key.
    pub name: String,
    pub identity: Identity,
    pub presence: Presence,
    pub health: Health,
    /// Every link the device was seen through, oldest first.
    pub links: Vec<LinkSighting>,
    pub first_seen_ms: u64,
    pub last_seen_ms: u64,
    pub label: Option<String>,
    pub robot: Option<String>,
    /// The capability kinds that apply in the device's state now, in display order.
    pub shown: Vec<CapabilityKind>,
    /// Whether the device's offers were read. When not, a kind that is not shown may still be
    /// offered, and the UI says so instead of hiding it.
    pub offers_reported: bool,
    /// What the catalog calls the device's model, when its model is a board the catalog knows.
    pub model_name: Option<String>,
    /// `controller` for a robot's controller that does not run Orion yet (the robot drivers'
    /// SystemCore): the one robot device Atlas offers something for.
    pub role: Option<&'static str>,
    /// Live Orion readiness for a controller (`Some(true)` once Orion answers or is installed,
    /// `Some(false)` when verified absent, `None` while still probing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orion_ready: Option<bool>,
    /// The version of the board's default slot, when a slot list has been read for it. The
    /// device list has none of its own: the board page's slot work fills it (F4).
    pub default_version: Option<String>,
    /// The board's serial (from its `family:serial` board key), when known.
    pub serial: Option<String>,
    /// The board's resolved IP address (from its live Orion/network sighting), when known.
    pub ip: Option<String>,
    /// The board's mDNS hostname (`<name>.local`), derived from its node name or catalog
    /// `hostname_prefix` + serial8 when applicable.
    pub mdns_host: Option<String>,
    /// Clickable web app URL on the board (e.g. `http://<ip>:5800`), for running Orion boards
    /// with a resolved IP (or an explicit `app.url` / `web.url` attribute).
    pub app_url: Option<String>,
}

/// Default web app port served on running boards when no explicit `app.url` or `app.port` is reported.
const DEFAULT_APP_PORT: u16 = 5800;

/// Extracts the host/IP from an Orion address (`orion+tcp://172.31.12.81:9200` -> `172.31.12.81`)
/// or bare `host:port` / IPv4 string.
fn extract_ip(address: &str) -> Option<String> {
    let rest = address
        .split_once("://")
        .map_or(address, |(_, after)| after);
    let host = if let Some(after_bracket) = rest.strip_prefix('[') {
        after_bracket.split_once(']')?.0
    } else {
        rest.split(':').next()?
    };
    let host = host.trim();
    if host.is_empty() {
        return None;
    }
    host.parse::<std::net::IpAddr>()
        .ok()
        .map(|ip| ip.to_string())
}

fn resolved_ip(record: &DeviceRecord) -> Option<String> {
    // Prefer the record's current address, then the most recently seen network/usb-network sighting.
    if let Some(ip) = extract_ip(&record.identity.address) {
        return Some(ip);
    }
    record
        .links
        .iter()
        .rev()
        .find_map(|sighting| extract_ip(&sighting.address))
}

fn valid_dns_label(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn mdns_host_of(
    record: &DeviceRecord,
    catalog_board: Option<&atlas_catalog::Board>,
) -> Option<String> {
    if let Some(host) = record.identity.attributes.get("mdns.host")
        && !host.is_empty()
    {
        return Some(host.clone());
    }
    if let Some(name) = record.identity.name.as_deref()
        && valid_dns_label(name)
    {
        return Some(format!("{}.local", name.to_ascii_lowercase()));
    }
    if let (Some(prefix), Some(serial)) = (
        catalog_board.and_then(|board| board.hostname_prefix.as_deref()),
        record.key.serial().map(atlas_types::Serial::as_str),
    ) && serial.len() >= 8
    {
        let tail = &serial[serial.len() - 8..];
        let label = format!("{prefix}{}", tail.to_ascii_lowercase());
        if valid_dns_label(&label) {
            return Some(format!("{label}.local"));
        }
    }
    None
}

fn app_url_of(record: &DeviceRecord, ip: Option<&str>) -> Option<String> {
    for key in ["app.url", "web.url"] {
        if let Some(url) = record.identity.attributes.get(key)
            && (url.starts_with("http://") || url.starts_with("https://"))
        {
            return Some(url.clone());
        }
    }
    if record.identity.state != atlas_types::DeviceState::Running {
        return None;
    }
    let ip = ip?;
    let port: u16 = record
        .identity
        .attributes
        .get("app.port")
        .or_else(|| record.identity.attributes.get("http.port"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_APP_PORT);
    let formatted = if ip.contains(':') {
        format!("http://[{ip}]:{port}")
    } else {
        format!("http://{ip}:{port}")
    };
    Some(formatted)
}

impl DeviceView {
    #[must_use]
    pub fn of(record: &DeviceRecord, health: Health) -> Self {
        // Never guess a specific product name for a generic silicon boot-ROM device.
        let catalog_board = if record.identity.state == atlas_types::DeviceState::BootRom {
            None
        } else {
            record.identity.model.as_deref().and_then(|model| {
                atlas_catalog::embedded()
                    .boards
                    .iter()
                    .find(|board| board.model == model)
            })
        };
        let ip = resolved_ip(record);
        let mdns_host = mdns_host_of(record, catalog_board);
        let app_url = app_url_of(record, ip.as_deref());
        Self {
            id: record.key.to_string(),
            key: record.key.clone(),
            name: record.display_name(),
            identity: record.identity.clone(),
            presence: record.presence,
            health,
            links: record.links.clone(),
            first_seen_ms: record.first_seen_ms,
            last_seen_ms: record.last_seen_ms,
            label: record.label.clone(),
            robot: record.robot.clone(),
            shown: shown(&record.capabilities, record),
            offers_reported: record.capabilities.offers() == Offers::Reported,
            model_name: catalog_board.map(|board| board.display_name.clone()),
            role: record
                .key
                .family()
                .is_some_and(|family| family.as_str() == atlas_robot::SYSTEMCORE_FAMILY)
                .then_some("controller"),
            orion_ready: None,
            default_version: None,
            serial: record.key.serial().map(|s| s.as_str().to_owned()),
            ip,
            mdns_host,
            app_url,
        }
    }
}

fn shown(capabilities: &CapabilitySet, record: &DeviceRecord) -> Vec<CapabilityKind> {
    capabilities.shown(record.identity.state)
}

/// One line of the recent events: something that happened to a device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ActivityLine {
    pub at_ms: u64,
    /// `info`, `warn`, or `err` for something asked that did not happen.
    pub level: &'static str,
    /// What happened, so a page can pick its own lines (such as the results of what was asked).
    pub kind: HistoryKind,
    /// The device's key as text.
    pub device: String,
    pub name: String,
    pub message: String,
}

/// How many recent events the UI is sent.
pub const ACTIVITY_LIMIT: usize = 60;

/// The inventory topic: every record, the robots, and the recent events (newest first).
#[derive(Clone, Debug, Serialize)]
pub struct InventoryView {
    pub devices: Vec<DeviceView>,
    pub robots: Vec<Robot>,
    pub activity: Vec<ActivityLine>,
}

impl InventoryView {
    #[must_use]
    pub fn of(inventory: &Inventory, now_ms: u64) -> Self {
        let records = inventory.all();
        let devices = records
            .iter()
            .map(|record| {
                let health = inventory.health(&record.key, now_ms).unwrap_or(Health::Ok);
                DeviceView::of(record, health)
            })
            .collect();
        let mut activity: Vec<ActivityLine> = records
            .iter()
            .flat_map(|record| {
                let name = record.display_name();
                let device = record.key.to_string();
                record.history.iter().map(move |entry| ActivityLine {
                    at_ms: entry.at_ms,
                    level: match entry.kind {
                        HistoryKind::Absent => "warn",
                        HistoryKind::ActionFailed => "err",
                        _ => "info",
                    },
                    kind: entry.kind,
                    device: device.clone(),
                    name: name.clone(),
                    message: entry.message.clone(),
                })
            })
            .collect();
        // Newest first; lines of one moment keep the record order, so the list never reorders
        // between two snapshots of the same history.
        activity.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then_with(|| a.device.cmp(&b.device)));
        activity.truncate(ACTIVITY_LIMIT);
        Self {
            devices,
            robots: inventory.robots().into_iter().cloned().collect(),
            activity,
        }
    }
}

/// One discovery that is failing now, and when it is tried again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScanProblem {
    pub family: String,
    pub link: String,
    pub error: String,
    pub timed_out: bool,
    pub attempt: u32,
    pub retry_in_ms: u64,
}

/// The scan topic.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ScanView {
    /// The manual off: no new calls start while it is set.
    pub paused: bool,
    /// The links the scan looks at now. A record's link sightings name these by id.
    pub links: Vec<Link>,
    /// Whether every driver has answered once on every link since the app opened. Until then a
    /// record from the last run is shown as it was last known.
    pub first_round_done: bool,
    pub problems: Vec<ScanProblem>,
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use atlas_inventory::Inventory;
    use atlas_types::{
        CapabilitySet, DeviceKey, DeviceState, Identity, LemnosState, LinkId, LinkKind,
    };

    use super::*;

    #[test]
    fn device_view_derives_serial_ip_mdns_and_app_url_without_manual_math() {
        let board = atlas_catalog::embedded()
            .boards
            .iter()
            .find(|b| b.hostname_prefix.is_some())
            .expect("catalog has at least one board with a hostname prefix");
        let prefix = board.hostname_prefix.as_deref().unwrap();
        let mut inventory = Inventory::new();
        let key = DeviceKey::board("test-family", "0708c973b00a37bc").unwrap();
        let identity = Identity {
            key: key.clone(),
            model: Some(board.model.clone()),
            state: DeviceState::Running,
            lemnos: LemnosState::Answering,
            versions: BTreeMap::new(),
            name: None,
            link: LinkId::new("usb-network"),
            address: "orion+tcp://172.31.12.81:9200".into(),
            attributes: BTreeMap::new(),
        };
        inventory.observe(
            identity,
            LinkKind::UsbNetwork,
            CapabilitySet::default(),
            100,
        );
        let record = inventory.get(&key).unwrap();
        let view = DeviceView::of(record, Health::Ok);
        assert_eq!(view.serial.as_deref(), Some("0708c973b00a37bc"));
        assert_eq!(view.ip.as_deref(), Some("172.31.12.81"));
        assert_eq!(
            view.mdns_host.as_deref(),
            Some(format!("{prefix}b00a37bc.local").as_str())
        );
        assert_eq!(view.app_url.as_deref(), Some("http://172.31.12.81:5800"));
    }

    #[test]
    fn device_view_prefers_node_name_and_explicit_app_url_when_published() {
        let mut inventory = Inventory::new();
        let key = DeviceKey::board("test-family", "0708c973b00a37bc").unwrap();
        let mut attributes = BTreeMap::new();
        attributes.insert("app.url".into(), "http://172.31.12.81:5801/ui".into());
        let identity = Identity {
            key: key.clone(),
            model: None,
            state: DeviceState::Running,
            lemnos: LemnosState::Answering,
            versions: BTreeMap::new(),
            name: Some("bench-node".into()),
            link: LinkId::new("network"),
            address: "orion+tcp://172.31.12.81:9200".into(),
            attributes,
        };
        inventory.observe(identity, LinkKind::Ethernet, CapabilitySet::default(), 100);
        let record = inventory.get(&key).unwrap();
        let view = DeviceView::of(record, Health::Ok);
        assert_eq!(view.mdns_host.as_deref(), Some("bench-node.local"));
        assert_eq!(view.app_url.as_deref(), Some("http://172.31.12.81:5801/ui"));
    }
}
