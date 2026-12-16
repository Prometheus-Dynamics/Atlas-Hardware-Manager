//! Devices an Orion node hosts: the microcontrollers the app's own local server serves on the computer's USB
//! serial ports. The host is a node in this process, so it is never offered itself; each of its HeliOS device
//! resources is.
//!
//! - **Which resources.** Those of kind `device` named `helios-<board>-<chip id>` (HeliOS's MCU form, as
//!   `crate::hosted::key_of` reads it), and Ready. A port with no HeliOS device on it is not a device here: it
//!   stays a plain, flashable port.
//! - **The key** is `<board>:<chip id>`, from the resource's name. Who the board says it is (its shown name, chip,
//!   firmware version and modules) is the `board` entry of its `snapshot` call.
//! - **The address** is the host's with `#<resource>` added ([`candidate_address`]), the candidate's and the
//!   identity's alike: each device is seen at an address of its own, so a scan that lists it keeps it, and one that
//!   does not lets it go. A page reaches the board through the host's session ([`host_of`] the address) and the
//!   resource's actions, as it reaches a Linux board's `helios-*` resource (`board` and `helios` in the app).

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use atlas_types::{
    CapabilityKind, CapabilitySet, DeviceKey, DeviceState, Identity, LemnosState, LinkId,
};
use orion::Address;
use orion::Orion;
use orion::actions::{ActionCall, Outcome, Target};
use orion::provider::ResourceState;
use serde_json::Value;

/// The start of every HeliOS device resource's name.
pub const PREFIX: &str = "helios-";
/// The kind a hosted device's record has (Orion's device gateway's word).
pub const KIND: &str = "device";
/// Between a candidate's host address and its resource's name.
pub const SEPARATOR: char = '#';
/// The attribute that names a hosted device's resource. Its presence is what marks a hosted device.
pub const RESOURCE: &str = "hosted.resource";
/// The attribute with the board's modules, space-separated, as it lists them (`core board`).
pub const MODULES: &str = "hosted.modules";
/// The attribute with the board's chip (`esp32c5`).
pub const CHIP: &str = "hosted.chip";
/// The attribute with the board API version the board speaks.
pub const API: &str = "hosted.api";
/// How many lowercase hex digits a chip id has in a resource name.
const CHIP_DIGITS: usize = 12;
/// How long the identity's `snapshot` call may take.
const SNAPSHOT_WAIT: Duration = Duration::from_secs(3);
/// What a hosted device offers: its journal (`logs`), its live topics (`telemetry`) and its calls (`actions`).
/// Orion's files and shell are the host's, the computer's, never the board's.
const KINDS: [CapabilityKind; 3] = [
    CapabilityKind::Logs,
    CapabilityKind::Telemetry,
    CapabilityKind::Actions,
];

/// A node in this process that hosts devices, and the link they sit on. Its address is known once it runs: the
/// caller says it with [`DeviceHost::set`]. Until then it hosts nothing.
#[derive(Debug)]
pub struct DeviceHost {
    link: LinkId,
    address: Mutex<Option<Address>>,
}

impl DeviceHost {
    /// A host whose devices sit on `link`, not running yet.
    #[must_use]
    pub fn new(link: LinkId) -> Self {
        Self {
            link,
            address: Mutex::new(None),
        }
    }

    /// The link its devices sit on.
    #[must_use]
    pub fn link(&self) -> &LinkId {
        &self.link
    }

    /// Says where the host answers, now that it runs.
    pub fn set(&self, address: Address) {
        *self.address.lock().unwrap_or_else(PoisonError::into_inner) = Some(address);
    }

    /// Where the host answers, once it runs.
    #[must_use]
    pub fn address(&self) -> Option<Address> {
        self.address
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The key of resource `name`: `<board>:<chip id>` for a name `helios-<board>-<chip id>` whose chip id is
/// [`CHIP_DIGITS`] lowercase hex digits. `None` for any other name.
#[must_use]
pub fn key_of(name: &str) -> Option<DeviceKey> {
    let rest = name.strip_prefix(PREFIX)?;
    let (board, chip) = rest.rsplit_once('-')?;
    let hex = chip.len() == CHIP_DIGITS
        && chip
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if !hex || board.is_empty() {
        return None;
    }
    DeviceKey::board(board, chip).ok()
}

/// A candidate's address for resource `resource` on the host at `host`.
#[must_use]
pub fn candidate_address(host: &Address, resource: &str) -> String {
    format!("{host}{SEPARATOR}{resource}")
}

/// The host's address and the resource's name, from a candidate's address; `None` for a node's own.
#[must_use]
pub fn split_candidate(address: &str) -> Option<(&str, &str)> {
    let (host, resource) = address.rsplit_once(SEPARATOR)?;
    resource.starts_with(PREFIX).then_some((host, resource))
}

/// The address a session is opened to for a device at `address`: the host's for a hosted device, else `address`.
#[must_use]
pub fn host_of(address: &str) -> &str {
    split_candidate(address).map_or(address, |(host, _)| host)
}

/// The HeliOS device resources the host has Ready now, by name.
///
/// # Errors
///
/// When the host's records could not be read.
pub fn ready_devices(orion: &Orion) -> Result<Vec<String>, orion::Error> {
    Ok(orion
        .resources(PREFIX)?
        .into_iter()
        .filter(|found| {
            found.kind == KIND
                && found.state == ResourceState::Ready
                && key_of(&found.name).is_some()
        })
        .map(|found| found.name)
        .collect())
}

/// Who the board on resource `resource` says it is: the `board:<resource>` entry of its `snapshot` answer.
///
/// # Errors
///
/// `Ok(Err(..))` with the reason when the board did not answer it or the answer has no board entry; `Err` when
/// the host's session is gone.
pub fn board_entry(orion: &Orion, resource: &str) -> Result<Result<Value, String>, orion::Error> {
    let Ok(target) = resource.parse() else {
        return Ok(Err(format!("{resource:?} is not a resource name")));
    };
    let answered = orion
        .run(&ActionCall {
            name: "snapshot",
            target: Target::Resource(target),
            args: b"",
            deadline_ms: 0,
            detached: false,
        })
        .and_then(|mut run| Ok(run.finish(SNAPSHOT_WAIT)?));
    let finished = match answered {
        Ok(finished) => finished,
        Err(error) if error.is_lost() => return Err(error),
        Err(error) => return Ok(Err(error.to_string())),
    };
    if finished.outcome != Outcome::Succeeded {
        return Ok(Err(format!(
            "snapshot: {:?}: {}",
            finished.outcome, finished.detail
        )));
    }
    let snapshot: Value = match serde_json::from_slice(&finished.output) {
        Ok(value) => value,
        Err(error) => return Ok(Err(format!("snapshot is not JSON: {error}"))),
    };
    Ok(snapshot
        .get("topics")
        .and_then(|topics| topics.get(format!("board:{resource}")))
        .cloned()
        .ok_or_else(|| format!("snapshot has no board:{resource} entry")))
}

/// The identity of the hosted device on resource `resource`, at candidate address `address` on `link`, from its
/// board entry.
///
/// # Errors
///
/// When the resource's name is not a HeliOS device's.
pub fn identity(
    resource: &str,
    board: &Value,
    link: &LinkId,
    address: &str,
) -> Result<Identity, String> {
    let key =
        key_of(resource).ok_or_else(|| format!("{resource:?} is not a HeliOS device's name"))?;
    let text = |field: &str| {
        board
            .get(field)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let mut attributes = BTreeMap::from([(RESOURCE.to_owned(), resource.to_owned())]);
    if let Some(modules) = board.get("modules").and_then(Value::as_array) {
        let modules: Vec<&str> = modules.iter().filter_map(Value::as_str).collect();
        attributes.insert(MODULES.to_owned(), modules.join(" "));
    }
    if let Some(chip) = text("chip") {
        attributes.insert(CHIP.to_owned(), chip);
    }
    if let Some(api) = board.get("api").and_then(Value::as_u64) {
        attributes.insert(API.to_owned(), api.to_string());
    }
    let versions = text("version")
        .map(|version| BTreeMap::from([("firmware".to_owned(), version)]))
        .unwrap_or_default();
    Ok(Identity {
        key,
        model: text("chip"),
        state: DeviceState::Running,
        lemnos: LemnosState::Absent,
        versions,
        name: text("shown").or_else(|| Some(resource.to_owned())),
        link: link.clone(),
        address: address.to_owned(),
        attributes,
    })
}

/// Whether `identity` is a hosted device's.
#[must_use]
pub fn is_hosted(identity: &Identity) -> bool {
    identity.attributes.contains_key(RESOURCE)
}

/// What a hosted device grants: [`KINDS`].
#[must_use]
pub fn capabilities() -> CapabilitySet {
    CapabilitySet::from_kinds(KINDS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_helios_device_name_is_its_board_and_chip_id() {
        let key = key_of("helios-esp32-c5-147-0a1b2c3d4e5f").unwrap();
        assert_eq!(key.to_string(), "esp32-c5-147:0a1b2c3d4e5f");
    }

    #[test]
    fn other_names_are_not_hosted_devices() {
        for name in [
            "helios-raze-a317bcbee5226d57", // a Linux board's: a 16-digit serial
            "helios-esp32-0A1B2C3D4E5F",    // not lowercase
            "helios--0a1b2c3d4e5f",         // no board
            "lemnos.imu",
            "helios-0a1b2c3d4e5f",
        ] {
            assert!(key_of(name).is_none(), "{name}");
        }
    }

    #[test]
    fn the_identity_is_read_from_the_board_entry() {
        let board = json!({"id": "helios-esp32-c5-147-0a1b2c3d4e5f", "board": "esp32-c5-147", "shown": "Bench C5",
            "chip": "esp32c5", "version": "0.4.1", "api": 1, "modules": ["core", "board"]});
        let link = LinkId::new("usb-serial");
        let address = "orion+tcp://127.0.0.1:4100#helios-esp32-c5-147-0a1b2c3d4e5f";
        let id = identity("helios-esp32-c5-147-0a1b2c3d4e5f", &board, &link, address).unwrap();
        assert_eq!(id.key.to_string(), "esp32-c5-147:0a1b2c3d4e5f");
        assert_eq!(id.name.as_deref(), Some("Bench C5"));
        assert_eq!(id.address, address);
        assert_eq!(host_of(&id.address), "orion+tcp://127.0.0.1:4100");
        assert_eq!(
            id.versions.get("firmware").map(String::as_str),
            Some("0.4.1")
        );
        assert_eq!(
            id.attributes.get(MODULES).map(String::as_str),
            Some("core board")
        );
        assert!(is_hosted(&id));
        assert_eq!(id.lemnos, LemnosState::Absent);
    }

    #[test]
    fn a_candidate_address_names_the_host_and_the_resource() {
        let host: Address = "orion+tcp://127.0.0.1:4100".parse().unwrap();
        let address = candidate_address(&host, "helios-esp32-0a1b2c3d4e5f");
        assert_eq!(
            split_candidate(&address),
            Some((host.to_string().as_str(), "helios-esp32-0a1b2c3d4e5f"))
        );
        assert_eq!(split_candidate("orion+tcp://10.0.0.2:9200"), None);
        let pinned = format!("orion+tcp://10.0.0.2:9200/cam#{}", "af".repeat(32));
        assert_eq!(split_candidate(&pinned), None);
        assert_eq!(host_of(&pinned), pinned);
        assert_eq!(
            host_of("orion+tcp://10.0.0.2:9200"),
            "orion+tcp://10.0.0.2:9200"
        );
    }
}
