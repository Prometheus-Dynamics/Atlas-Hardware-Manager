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
    /// When a controller is also seen as an Orion node under a separate key (e.g. a fingerprint
    /// or board serial), this holds that Orion record's id so the controller view can read its
    /// live telemetry while the Devices list shows one unified controller row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orion_id: Option<String>,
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
    // A microcontroller on a USB serial port has no network address: its address is the app's own local server.
    if record
        .identity
        .attributes
        .contains_key(atlas_board::hosted::RESOURCE)
    {
        return None;
    }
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
            orion_id: None,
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
        let raw_devices: Vec<DeviceView> = records
            .iter()
            .map(|record| {
                let health = inventory.health(&record.key, now_ms).unwrap_or(Health::Ok);
                DeviceView::of(record, health)
            })
            .collect();
        let devices = deduplicate_devices(raw_devices);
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

/// Returns the normalized last-8 hex suffix of a serial (when >= 8 chars) for matching duplicate
/// offline/online entries of the same physical silicon.
fn serial_tail8(serial: Option<&str>) -> Option<String> {
    let s = serial?.trim();
    if s.len() < 8 {
        return None;
    }
    Some(s[s.len() - 8..].to_ascii_lowercase())
}

/// Whether `other` represents the same controller node as `ctrl` (e.g. a controller seen once via
/// the robot driver and once as an Orion node under `family == SYSTEMCORE_FAMILY` or a `@sha256:`
/// key sharing the same IP or controller model/name).
fn matches_controller(ctrl: &DeviceView, other: &DeviceView) -> bool {
    if ctrl.id == other.id {
        return false;
    }
    let is_ctrl_family = other
        .key
        .family()
        .is_some_and(|f| f.as_str() == atlas_robot::SYSTEMCORE_FAMILY);
    let is_orion_node = other.identity.address.starts_with("orion")
        || other.identity.lemnos == atlas_types::LemnosState::Answering;
    if !is_ctrl_family && !is_orion_node {
        return false;
    }
    if ctrl.ip.is_some() && ctrl.ip == other.ip {
        return true;
    }
    if is_ctrl_family {
        // Two records of the controller family with the same IP or one missing an IP/serial.
        if ctrl.ip.is_none() || other.ip.is_none() || ctrl.serial == other.serial {
            return true;
        }
    }
    // Fingerprint-keyed Orion node whose identity model or hostname names the controller family.
    if other.key.family().is_none() {
        let model_matches = other
            .identity
            .model
            .as_deref()
            .is_some_and(|m| m.eq_ignore_ascii_case(atlas_robot::SYSTEMCORE_FAMILY));
        let name_matches = other.identity.name.as_deref().is_some_and(|n| {
            n.to_ascii_lowercase()
                .contains(atlas_robot::SYSTEMCORE_FAMILY)
        });
        if (model_matches || name_matches) && (ctrl.ip.is_none() || other.ip.is_none()) {
            return true;
        }
    }
    false
}

/// Merges duplicate controller+Orion sightings into one unified Controller row and suppresses
/// stale offline board duplicates whose serial (or last-8 hex tail) matches an online board.
fn deduplicate_devices(mut devices: Vec<DeviceView>) -> Vec<DeviceView> {
    let mut consumed = vec![false; devices.len()];

    // Pass 1: Choose primary controller rows (preferring the robot-driver controller record with
    // an IP/SSH reach, or online controller) and merge any matching Orion node / duplicate
    // controller sighting into it so a controller NEVER appears twice.
    let controller_indices: Vec<usize> = devices
        .iter()
        .enumerate()
        .filter(|(_, d)| d.role == Some("controller"))
        .map(|(i, _)| i)
        .collect();

    // If multiple records have `role == Some("controller")` and match each other (e.g.
    // `systemcore:172.27.0.1` from robot driver + `systemcore:e9957f8c880f3c99` from Orion),
    // keep the primary one (preferring one that is NOT an `orion+tcp://` board record if both exist,
    // so controller SSH/package calls stay bound to the controller key, while attaching `orion_id`!).
    let mut primary_controllers: Vec<usize> = Vec::new();
    for &idx in &controller_indices {
        if consumed[idx] {
            continue;
        }
        // Check if another controller record matches this one and is a better primary.
        let mut best = idx;
        for &other_idx in &controller_indices {
            if other_idx == idx || consumed[other_idx] {
                continue;
            }
            if matches_controller(&devices[best], &devices[other_idx]) {
                let best_is_orion = devices[best].identity.address.starts_with("orion");
                let other_is_orion = devices[other_idx].identity.address.starts_with("orion");
                if best_is_orion && !other_is_orion {
                    best = other_idx;
                }
            }
        }
        if !primary_controllers.contains(&best) {
            primary_controllers.push(best);
        }
    }

    for &ctrl_idx in &primary_controllers {
        if consumed[ctrl_idx] {
            continue;
        }
        for other_idx in 0..devices.len() {
            if other_idx == ctrl_idx || consumed[other_idx] {
                continue;
            }
            if !matches_controller(&devices[ctrl_idx], &devices[other_idx]) {
                continue;
            }
            let other = devices[other_idx].clone();
            consumed[other_idx] = true;
            let ctrl = &mut devices[ctrl_idx];
            let other_is_orion = other.identity.address.starts_with("orion")
                || other.identity.lemnos == atlas_types::LemnosState::Answering;
            if other_is_orion {
                ctrl.orion_id = Some(other.id.clone());
                if other.presence == Presence::Online {
                    ctrl.orion_ready = Some(true);
                    ctrl.presence = Presence::Online;
                    ctrl.last_seen_ms = ctrl.last_seen_ms.max(other.last_seen_ms);
                }
            } else if other.presence == Presence::Online {
                ctrl.presence = Presence::Online;
                ctrl.last_seen_ms = ctrl.last_seen_ms.max(other.last_seen_ms);
            }
            if (ctrl.serial.is_none() || ctrl.serial.as_deref() == ctrl.ip.as_deref())
                && let Some(s) = other
                    .serial
                    .filter(|s| Some(s.as_str()) != ctrl.ip.as_deref())
            {
                ctrl.serial = Some(s);
            }
            if ctrl.ip.is_none() {
                ctrl.ip = other.ip;
            }
            if ctrl.mdns_host.is_none() {
                ctrl.mdns_host = other.mdns_host;
            }
            if ctrl.app_url.is_none() {
                ctrl.app_url = other.app_url;
            }
            for (k, v) in other.identity.versions {
                ctrl.identity.versions.entry(k).or_insert(v);
            }
            for (k, v) in other.identity.attributes {
                ctrl.identity.attributes.entry(k).or_insert(v);
            }
            for link in other.links {
                if !ctrl
                    .links
                    .iter()
                    .any(|l| l.link == link.link && l.address == link.address)
                {
                    ctrl.links.push(link);
                }
            }
        }
    }

    // Pass 2: Suppress stale offline board duplicates AND phantom `@sha256:` fingerprint ghosts
    // when an online `family:serial` board shares the same serial, last-8 serial tail, IP, or mDNS
    // host (which happens transiently when a board reboots or reconnects over USB/mDNS).
    struct OnlineSig {
        family: Option<String>,
        serial: Option<String>,
        tail: Option<String>,
        ip: Option<String>,
        mdns: Option<String>,
    }
    let online_sigs: Vec<OnlineSig> = devices
        .iter()
        .enumerate()
        .filter(|(i, d)| !consumed[*i] && d.presence == Presence::Online)
        .map(|(_, d)| OnlineSig {
            family: d.key.family().map(|f| f.as_str().to_owned()),
            serial: d.serial.as_deref().map(str::to_ascii_lowercase),
            tail: serial_tail8(d.serial.as_deref()),
            ip: d.ip.clone(),
            mdns: d.mdns_host.as_deref().map(str::to_ascii_lowercase),
        })
        .collect();

    for (i, dev) in devices.iter().enumerate() {
        if consumed[i] {
            continue;
        }
        let fam = dev.key.family().map(|f| f.as_str().to_owned());
        let is_fingerprint_ghost = fam.is_none();
        let ser = dev.serial.as_deref().map(str::to_ascii_lowercase);
        let tail = serial_tail8(dev.serial.as_deref());
        let mdns = dev.mdns_host.as_deref().map(str::to_ascii_lowercase);

        // Online `@sha256:` fingerprint ghosts: suppress if ANY online named (`family:serial`)
        // board already holds the same IP or mDNS hostname.
        if dev.presence == Presence::Online {
            if is_fingerprint_ghost {
                let shadowed = online_sigs.iter().any(|sig| {
                    sig.family.is_some()
                        && ((dev.ip.is_some() && dev.ip == sig.ip)
                            || (mdns.is_some() && mdns == sig.mdns))
                });
                if shadowed {
                    consumed[i] = true;
                }
            }
            continue;
        }

        // Offline duplicates & offline `@sha256:` reboot ghosts: suppress a fingerprint-keyed
        // record ONLY when it matches an online named (`family:serial`) board by IP or mDNS, so a
        // legitimate offline Orion node without Lemnos stays visible.
        let dup = online_sigs.iter().any(|sig| {
            let same_fam = fam.is_some() && fam == sig.family;
            let ser_match = same_fam && ser.is_some() && ser == sig.serial;
            let tail_match = same_fam && tail.is_some() && tail == sig.tail;
            let ghost_ip_match = is_fingerprint_ghost
                && sig.family.is_some()
                && dev.ip.is_some()
                && dev.ip == sig.ip;
            let ghost_mdns_match =
                is_fingerprint_ghost && sig.family.is_some() && mdns.is_some() && mdns == sig.mdns;
            ser_match || tail_match || ghost_ip_match || ghost_mdns_match
        });
        if dup {
            consumed[i] = true;
        }
    }

    devices
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !consumed[*i])
        .map(|(_, d)| d)
        .collect()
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

    #[test]
    fn inventory_view_merges_controller_orion_node_and_dedups_offline_serial() {
        let mut inventory = Inventory::new();
        // Controller discovered via robot driver on 172.27.0.1
        let ctrl_key = DeviceKey::board(atlas_robot::SYSTEMCORE_FAMILY, "172.27.0.1").unwrap();
        inventory.observe(
            Identity {
                key: ctrl_key.clone(),
                model: Some(atlas_robot::SYSTEMCORE_FAMILY.into()),
                state: DeviceState::Running,
                lemnos: LemnosState::Absent,
                versions: BTreeMap::new(),
                name: Some("Controller".into()),
                link: LinkId::new("usb-network"),
                address: "172.27.0.1".into(),
                attributes: BTreeMap::new(),
            },
            LinkKind::UsbNetwork,
            CapabilitySet::default(),
            100,
        );
        // Same physical controller discovered as an Orion node with hardware serial
        let ctrl_orion =
            DeviceKey::board(atlas_robot::SYSTEMCORE_FAMILY, "e9957f8c880f3c99").unwrap();
        inventory.observe(
            Identity {
                key: ctrl_orion.clone(),
                model: Some(atlas_robot::SYSTEMCORE_FAMILY.into()),
                state: DeviceState::Running,
                lemnos: LemnosState::Answering,
                versions: BTreeMap::new(),
                name: Some("ctrl-orion".into()),
                link: LinkId::new("usb-network"),
                address: "orion+tcp://172.27.0.1:9200".into(),
                attributes: BTreeMap::new(),
            },
            LinkKind::UsbNetwork,
            CapabilitySet::default(),
            120,
        );
        // Online board + stale offline board sharing the same last-8 hex serial suffix
        let board_old = DeviceKey::board("test-family", "00000000e5226d57").unwrap();
        let board_now = DeviceKey::board("test-family", "a317bcbee5226d57").unwrap();
        inventory.observe(
            Identity {
                key: board_old.clone(),
                model: None,
                state: DeviceState::Running,
                lemnos: LemnosState::Answering,
                versions: BTreeMap::new(),
                name: None,
                link: LinkId::new("usb-network"),
                address: "orion+tcp://172.31.209.217:9200".into(),
                attributes: BTreeMap::new(),
            },
            LinkKind::UsbNetwork,
            CapabilitySet::default(),
            50,
        );
        inventory.observe(
            Identity {
                key: board_now.clone(),
                model: None,
                state: DeviceState::Running,
                lemnos: LemnosState::Answering,
                versions: BTreeMap::new(),
                name: None,
                link: LinkId::new("usb-network"),
                address: "orion+tcp://172.31.209.217:9200".into(),
                attributes: BTreeMap::new(),
            },
            LinkKind::UsbNetwork,
            CapabilitySet::default(),
            120,
        );
        let mut seen = std::collections::BTreeSet::new();
        seen.insert(ctrl_key);
        seen.insert(ctrl_orion);
        seen.insert(board_now.clone());
        inventory.mark_absent(&seen, 130);

        let view = InventoryView::of(&inventory, 140);
        assert_eq!(view.devices.len(), 2);
        let ctrl = view
            .devices
            .iter()
            .find(|d| d.role == Some("controller"))
            .expect("one merged controller");
        assert_eq!(ctrl.orion_ready, Some(true));
        assert_eq!(
            ctrl.orion_id.as_deref(),
            Some("systemcore:e9957f8c880f3c99")
        );
        assert_eq!(ctrl.serial.as_deref(), Some("e9957f8c880f3c99"));
        assert!(view.devices.iter().any(|d| d.id == board_now.to_string()));
        assert!(!view.devices.iter().any(|d| d.id == board_old.to_string()));
    }

    #[test]
    fn offline_orion_node_without_lemnos_stays_visible_while_matched_ghost_is_hidden() {
        let mut inventory = Inventory::new();
        // Legitimate Orion node without Lemnos (fingerprint key, no serial/product/name).
        let pc_key = DeviceKey::parse(
            "@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        )
        .unwrap();
        inventory.observe(
            Identity {
                key: pc_key.clone(),
                model: None,
                state: DeviceState::Running,
                lemnos: LemnosState::Absent,
                versions: BTreeMap::new(),
                name: None,
                link: LinkId::new("network"),
                address: "orion+tcp://10.0.0.42:9200".into(),
                attributes: BTreeMap::new(),
            },
            LinkKind::Ethernet,
            CapabilitySet::default(),
            100,
        );
        // Transient fingerprint ghost at the same IP as an online named board.
        let ghost_key = DeviceKey::parse(
            "@sha256:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210",
        )
        .unwrap();
        let named_key = DeviceKey::board("test-family", "a317bcbee5226d57").unwrap();
        inventory.observe(
            Identity {
                key: ghost_key.clone(),
                model: None,
                state: DeviceState::Running,
                lemnos: LemnosState::Absent,
                versions: BTreeMap::new(),
                name: None,
                link: LinkId::new("usb-network"),
                address: "orion+tcp://172.31.12.81:9200".into(),
                attributes: BTreeMap::new(),
            },
            LinkKind::UsbNetwork,
            CapabilitySet::default(),
            100,
        );
        inventory.observe(
            Identity {
                key: named_key.clone(),
                model: None,
                state: DeviceState::Running,
                lemnos: LemnosState::Answering,
                versions: BTreeMap::new(),
                name: Some("bench-a".into()),
                link: LinkId::new("usb-network"),
                address: "orion+tcp://172.31.12.81:9200".into(),
                attributes: BTreeMap::new(),
            },
            LinkKind::UsbNetwork,
            CapabilitySet::default(),
            120,
        );
        // Both fingerprint records go offline; only `named_key` remains online.
        let mut seen = std::collections::BTreeSet::new();
        seen.insert(named_key.clone());
        inventory.mark_absent(&seen, 130);

        let view = InventoryView::of(&inventory, 140);
        assert!(
            view.devices.iter().any(|d| d.id == pc_key.to_string()),
            "offline Lemnos-less Orion node must remain visible"
        );
        assert!(
            !view.devices.iter().any(|d| d.id == ghost_key.to_string()),
            "fingerprint ghost matching an online named board's IP must be hidden"
        );
        assert!(view.devices.iter().any(|d| d.id == named_key.to_string()));
    }
}
