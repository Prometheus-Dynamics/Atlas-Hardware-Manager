//! A robot controller's own description, read through its Orion node once its package is installed (E4).
//!
//! [`read`] asks the controller's node for its facts and lists its resources. It says which boards in
//! USB boot are behind it (the gateway's `usb-boot.<port>` resources) and whether its gateway is there.
//! Nothing here writes to the controller.
//!
//! Without the package there is no Orion node to read, and the controller is described by the read-only
//! probe of `atlas-robot` (E1) instead. The choice between the two is the caller's: a controller that
//! answers Orion is read here, and one that does not is probed there.

use orion::Orion;
use orion::provider::{Found, ResourceState};

/// The resource kind a board in USB boot behind a gateway is published as (the gateway's own word).
pub const BOARD_KIND: &str = "atlas.usb-boot";
/// The resource kind of the gateway itself.
pub const GATEWAY_KIND: &str = "atlas.gateway";

/// The controller's node, as its own facts say it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeFacts {
    /// Its name.
    pub name: String,
    /// Its state, as it reports it (`None` if it does not say).
    pub state: Option<String>,
    /// Its clock, as it reports it.
    pub clock: Option<String>,
    /// Why it is in recovery, when it is.
    pub recovery_why: Option<String>,
}

/// A board in USB boot behind the controller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardBehind {
    /// Its port path on the gateway's USB.
    pub port: String,
    /// Its serial number, if it reported one.
    pub serial: Option<String>,
    /// The catalog's candidate boards for it.
    pub models: Vec<String>,
}

/// One resource on the controller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    /// Its name.
    pub name: String,
    /// Its kind, in its provider's words.
    pub kind: String,
    /// Whether it can be used now: `ready`, `pending`, `failed`, `lost`, or `restoring`.
    pub state: &'static str,
}

/// What the controller says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Description {
    pub node: NodeFacts,
    /// Every resource on the controller, by name.
    pub resources: Vec<Thing>,
    /// The boards in USB boot behind its gateway, by port.
    pub boards: Vec<BoardBehind>,
    /// Whether the controller's gateway is on it.
    pub gateway: bool,
}

/// Reads the controller's description through `orion`, which is connected to its node.
///
/// # Errors
///
/// If the node's facts or its resources cannot be read.
pub fn read(orion: &Orion) -> Result<Description, String> {
    let node = orion
        .node()
        .map_err(|error| format!("the node's facts: {error}"))?;
    let found = orion
        .resources("")
        .map_err(|error| format!("the resources: {error}"))?;
    let node = NodeFacts {
        name: node.name.clone(),
        state: node.state().map(str::to_string),
        clock: node.clock().map(str::to_string),
        recovery_why: node.recovery_why().map(str::to_string),
    };
    let mut boards: Vec<BoardBehind> = found
        .iter()
        .filter(|f| f.kind == BOARD_KIND)
        .map(board_behind)
        .collect();
    boards.sort_by(|a, b| a.port.cmp(&b.port));
    let gateway = found.iter().any(|f| f.kind == GATEWAY_KIND);
    let mut resources: Vec<Thing> = found
        .iter()
        .map(|f| Thing {
            name: f.name.clone(),
            kind: f.kind.clone(),
            state: word(f.state),
        })
        .collect();
    resources.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Description {
        node,
        resources,
        boards,
        gateway,
    })
}

fn board_behind(found: &Found) -> BoardBehind {
    let label = |key: &str| {
        found
            .labels
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    };
    BoardBehind {
        port: label("port").unwrap_or_else(|| found.name.clone()),
        serial: label("serial"),
        models: label("models")
            .map(|m| {
                m.split(',')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn word(state: ResourceState) -> &'static str {
    match state {
        ResourceState::Pending => "pending",
        ResourceState::Ready => "ready",
        ResourceState::Failed => "failed",
        ResourceState::Lost => "lost",
        _ => "restoring",
    }
}
