//! The connection to one board, behind the pin rule. Every board command goes through
//! [`pinned`]; `fingerprint`, `pin` and `repin` read the board with [`probe`] (a session that
//! trusts nothing, which only reads the key).

use std::sync::Arc;
use std::time::Duration;

use atlas_session::{Handle, Lease, PROGRAM, Presence, Sessions};
use orion::node::Enrollment;
use orion::node::Node;
use orion::{Address, Identity, Options, Orion, Patience};

use crate::Env;
use crate::commands::Refusal;
use crate::pins::{Pin, Pins};

/// How long a probe or an enrolment waits for the node to answer.
const ANSWER_WAIT: Duration = Duration::from_secs(10);

/// A session with a board that the pin rule has let through.
pub struct Link {
    pub address: Address,
    pub handle: Handle,
    pub node: Node,
    /// Keeps the session's monitor running for the command.
    pub sessions: Arc<Sessions>,
}

/// What the board's hello says that the slot commands need.
pub struct BoardInfo {
    pub family: Option<String>,
    pub serial: Option<String>,
    /// The product it runs (`version.product`), when it says one.
    pub product: Option<String>,
    pub offered: bool,
    pub reported: bool,
}

/// The key the board at `address` proves it holds, as the transport says it (Orion J9): from the
/// signed handshake when the session is signed, else asked once with a nonce, checked and kept.
/// Pin on this key, not on the hello document's. The session signs with the PC's identity `key`.
pub async fn transport_key(address: &Address, key: &[u8; 32]) -> Result<[u8; 32], String> {
    atlas_session::check_address(address).map_err(|error| error.to_string())?;
    let address = address.clone();
    let key = *key;
    tokio::task::spawn_blocking(move || {
        let orion = Orion::connect_with(
            &address,
            PROGRAM,
            Options {
                identity: Some(Identity::from_secret(&key)),
                timeout: ANSWER_WAIT,
                // One try: a tool that tells a person (Orion's default tries until welcomed).
                patience: Patience::Once,
                ..Options::default()
            },
        )
        .map_err(|error| error.to_string())?;
        orion.node_key().map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Asks the board at `address` to enrol `secret`'s key as an operator called `name`, on a signed
/// session that expects the pinned key `pin`. A session the board turns away (a revoked key) and a
/// board that is another node come back as Orion's own errors, typed.
pub async fn enrol(
    address: &Address,
    pin: [u8; 32],
    secret: [u8; 32],
    name: &'static str,
) -> Result<Result<Enrollment, orion::Error>, String> {
    atlas_session::check_address(address).map_err(|error| error.to_string())?;
    let address = match address {
        Address::Network { host, .. } => Address::Network {
            host: host.clone(),
            key: Some(pin),
        },
        other => other.clone(),
    };
    let public = Identity::from_secret(&secret).public();
    tokio::task::spawn_blocking(move || {
        let orion = Orion::connect_with(
            &address,
            PROGRAM,
            Options {
                identity: Some(Identity::from_secret(&secret)),
                timeout: ANSWER_WAIT,
                // One try: a tool that tells a person (Orion's default tries until welcomed).
                patience: Patience::Once,
                ..Options::default()
            },
        )?;
        orion.enroll(public, name, None)
    })
    .await
    .map_err(|error| error.to_string())
}

/// The board's key and fingerprint as it answers now, with no pin. Trusts nothing. The session
/// signs with the PC's identity `key`.
pub async fn probe(env: &Env, address: &Address, key: &[u8; 32]) -> Result<Node, String> {
    atlas_session::check_address(address).map_err(|error| error.to_string())?;
    let sessions = Sessions::with_identity(env.pause.clone(), *key);
    let handle = sessions
        .handle(address)
        .ok_or_else(|| "this address is turned off in Atlas".to_owned())?;
    let mut presence = handle.watch();
    let found = tokio::time::timeout(
        env.wait,
        presence.wait_for(|presence| matches!(presence, Presence::Found(_))),
    )
    .await;
    match found {
        Ok(Ok(presence)) => match &*presence {
            Presence::Found(node) => Ok(node.clone()),
            _ => Err("it did not answer as a node".to_owned()),
        },
        Ok(Err(_)) => Err("the session stopped".to_owned()),
        Err(_) => Err(not_answering(&handle.presence())),
    }
}

/// The board's address as its pin says it: the pin rule in front of a board command. The session
/// signs with the PC's identity `key`.
pub async fn pinned(
    env: &Env,
    pins: &Pins,
    text: &str,
    address: &Address,
    key: &[u8; 32],
) -> Result<Link, Refusal> {
    pinned_with(env, pins, text, address, key, Lease::DEFAULT).await
}

/// As [`pinned`], with the lease the session keeps for its holds. Only the bench's `hold` gives another
/// lease (see `hold`); every other command keeps [`Lease::DEFAULT`].
pub async fn pinned_with(
    env: &Env,
    pins: &Pins,
    text: &str,
    address: &Address,
    key: &[u8; 32],
    lease: Lease,
) -> Result<Link, Refusal> {
    let Some(pin) = pins.get(text) else {
        let node = probe(env, address, key)
            .await
            .map_err(|why| Refusal::new(1, format!("the board at {text} did not answer: {why}")))?;
        return Err(Refusal::new(
            3,
            format!(
                "{text} has never been seen. Its key fingerprint is {}. Nothing is trusted yet: check the fingerprint, then run `atlas-next slots {text} pin`.",
                node.fingerprint
            ),
        ));
    };
    let sessions = Arc::new(Sessions::with_identity(env.pause.clone(), *key).with_lease(lease));
    let handle = sessions
        .handle_pinned(address, pin.key)
        .ok_or_else(|| Refusal::new(1, format!("the address {text} is turned off in Atlas")))?;
    let mut presence = handle.watch();
    let settled = tokio::time::timeout(
        env.wait,
        presence.wait_for(|presence| {
            matches!(presence, Presence::Found(_) | Presence::Replaced { .. })
        }),
    )
    .await;
    let settled = match settled {
        Ok(Ok(presence)) => presence.clone(),
        Ok(Err(_)) => return Err(Refusal::new(1, format!("the session for {text} stopped"))),
        Err(_) => {
            return Err(Refusal::new(
                1,
                format!(
                    "the board at {text} did not answer: {}. It is pinned as {}.",
                    not_answering(&handle.presence()),
                    pin.fingerprint
                ),
            ));
        }
    };
    match settled {
        Presence::Found(node) if node.public_key == pin.key => Ok(Link {
            address: address.clone(),
            handle,
            node,
            sessions,
        }),
        Presence::Found(node) => Err(replaced(text, pin, Some(node.fingerprint))),
        _ => {
            let found = probe(env, address, key)
                .await
                .ok()
                .map(|node| node.fingerprint);
            Err(replaced(text, pin, found))
        }
    }
}

/// The words for a board that answers with another key. `found` is its fingerprint, when it could
/// be read.
pub fn replaced(text: &str, pin: &Pin, found: Option<String>) -> Refusal {
    let found = found.unwrap_or_else(|| "not readable".to_owned());
    Refusal::new(
        3,
        format!(
            "the board at {text} answers with another key. Pinned: {}. Answering now: {found}. Nothing was sent to it. A reflash is the one legitimate cause: after a reflash run `atlas-next slots {text} repin --reflashed`.",
            pin.fingerprint
        ),
    )
}

/// What a board's hello says about its slots.
pub fn board_info(node: &Node) -> BoardInfo {
    let text = |name: &str| {
        node.facts
            .iter()
            .find(|fact| fact.name == name)
            .map(|fact| String::from_utf8_lossy(&fact.value).trim().to_owned())
            .filter(|value| !value.is_empty())
    };
    let lemnos = atlas_types::LEMNOS_FACTS
        .iter()
        .any(|name| node.facts.iter().any(|fact| fact.name == *name));
    let (offered, reported) = match text("offers") {
        Some(offers) => (atlas_slots::offers_slots(&offers), true),
        None => (false, !lemnos),
    };
    BoardInfo {
        family: text("family"),
        serial: text("serial"),
        product: text("version.product"),
        offered,
        reported,
    }
}

fn not_answering(presence: &Presence) -> String {
    match presence {
        Presence::Lost(reason) => format!("it did not answer: {reason}"),
        Presence::Replaced { .. } => "another node answers at this address".to_owned(),
        Presence::Searching => "it has not answered yet".to_owned(),
        Presence::Found(_) => "it answered".to_owned(),
    }
}
