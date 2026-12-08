//! The devices of a simulated node, as Lemnos's bridge at f84a02fc offers them (`service/orion/src/calls.rs`,
//! `publish.rs`). This is what the default sim answers; a name or target the bridge does not offer is
//! refused by Orion itself with "not found", as on a board.
//!
//! The bridge publishes, for every device, `lemnos.<device>.set`, `.call` and `.power`, each registered
//! on `Target::Resource("lemnos.<device>")`. Orion runs a call only when its name and target both match a
//! registration, so a run against any other target never reaches the bridge: it answers "not found".
//!
//! A `call` takes its words as `TAG:METHOD ARG...` (the contract's full tag with its version, split at
//! the last `:`), or `NAME ARG...`, and the bare word `describe`. The refusals below are the bridge's
//! words.
//!
//! `set` and `power` are no-ops here: a set or a power switch is taken and not kept, because the sim has
//! no control or power state to move. Only the words are checked.

use orion::actions::Target;
use orion::types::ResourceName;

use crate::describe::ItemKind;
use crate::names::{self, Method};
use crate::readings::{self, MethodSpec, Spec};

/// The most reply an out-buffer method takes: the bridge's `ORION_REPLY_MAX` (60 KiB).
pub const OUT_LIMIT: u32 = 60 * 1024;

/// The verb of a device action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Set,
    Call,
    Power,
}

/// What a device action's run becomes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Routed {
    /// Run the simulated action `name` (one of [`names::SURFACE`]'s actions) with these words.
    Action { name: &'static str, args: Vec<u8> },
    /// `describe`: the device's description.
    Describe { device: &'static str },
    /// Answered without a board action: the reply's bytes (empty for `set` and `power`).
    Reply(Vec<u8>),
    /// A `power-switch/1` `set`: the node turns the switch on or off, and answers with nothing.
    Switch { device: &'static str, on: bool },
}

/// The device id and verb of a device action name `lemnos.<device>.<verb>`, for a device the node has.
#[must_use]
pub fn split(name: &str) -> Option<(&'static str, Verb)> {
    let (device, verb) = name.strip_prefix("lemnos.")?.rsplit_once('.')?;
    let verb = match verb {
        "set" => Verb::Set,
        "call" => Verb::Call,
        "power" => Verb::Power,
        _ => return None,
    };
    let spec = device_spec(device)?;
    Some((spec.id, verb))
}

/// A device of this node by id: one listed by default, or an opt-in one (a test enables it; an opt-in
/// device that is not enabled is not listed, so Orion refuses its actions before they come here).
fn device_spec(device: &str) -> Option<&'static Spec> {
    readings::DEVICES
        .iter()
        .chain(readings::OPTIONAL_DEVICES)
        .find(|spec| spec.id == device)
}

/// Routes a device action's run. `None` when `name` is not a device action of this node; `Some(Err)`
/// is the bridge's refusal, in its words.
#[must_use]
pub fn route(name: &str, args: &[u8]) -> Option<Result<Routed, String>> {
    let (device, verb) = split(name)?;
    let spec = device_spec(device)?;
    let text = match std::str::from_utf8(args) {
        Ok(text) => text,
        Err(_) => return Some(Err("the arguments are not text".to_owned())),
    };
    let words: Vec<&str> = text.split_whitespace().collect();
    Some(match verb {
        Verb::Call => call(spec, &words),
        Verb::Set => set(spec, &words),
        Verb::Power => match words.as_slice() {
            ["on"] | ["off"] => Ok(Routed::Reply(Vec::new())),
            _ => Err("power takes on or off".to_owned()),
        },
    })
}

fn call(spec: &'static Spec, words: &[&str]) -> Result<Routed, String> {
    let Some((wanted, values)) = words.split_first() else {
        return Err("call needs a method".to_owned());
    };
    if *wanted == "describe" {
        return if values.is_empty() {
            Ok(Routed::Describe { device: spec.id })
        } else {
            Err("describe takes no arguments".to_owned())
        };
    }
    let method = find_method(spec, wanted)?;
    if contract_of(spec) == Some(PIXELS) {
        return pixels(method, values).map(Routed::Reply);
    }
    if contract_of(spec) == Some(SWITCH) {
        return switch(spec, method, values);
    }
    let surface = names::SURFACE
        .iter()
        .find(|entry| Some(entry.contract) == contract_of(spec) && entry.lemnos == method.name)
        .ok_or_else(|| format!("{wanted} is not answered by the simulated node"))?;
    let params = method.params.len();
    let (args, size) = if method.out_buffer && values.len() == params + 1 {
        (&values[..params], Some(values[params]))
    } else if values.len() > params {
        return Err(if method.out_buffer {
            "too many values: the buffer's size is the last one".to_owned()
        } else {
            "too many values".to_owned()
        });
    } else {
        (values, None)
    };
    if let Some(size) = size {
        match size.parse::<u32>() {
            Ok(bytes) if bytes <= OUT_LIMIT => {}
            _ => {
                return Err(format!(
                    "{size:?} isn't a buffer size: a number of bytes, at most {OUT_LIMIT}"
                ));
            }
        }
    }
    Ok(Routed::Action {
        name: surface.action,
        args: args.join(" ").into_bytes(),
    })
}

/// A USB port power switch's contract.
const SWITCH: &str = "power-switch/1";

/// A `power-switch/1` method: `set true|false` turns it on or off, `is_on` is answered from the readings.
fn switch(spec: &'static Spec, method: &MethodSpec, values: &[&str]) -> Result<Routed, String> {
    match (method.name, values) {
        ("set", ["true"]) => Ok(Routed::Switch {
            device: spec.id,
            on: true,
        }),
        ("set", ["false"]) => Ok(Routed::Switch {
            device: spec.id,
            on: false,
        }),
        ("set", _) => Err("set takes true or false".to_owned()),
        (other, _) => Err(format!("{other} is not answered by the simulated node")),
    }
}

/// The LED ring's contract.
const PIXELS: &str = "pixels/1";

/// The most LEDs one `set` takes from a local caller: Lemnos 6716ee04 contracts/pixels/src/lib.rs:15
/// (`MAX_LOCAL_LEDS`, (64 - 2 - 4) / 4).
const MAX_LOCAL_LEDS: usize = 14;

/// A `pixels/1` method of the ring, answered here: its words are checked as the driver checks them, and
/// nothing is kept (the frame is the caller's; the sim has no strip to light).
fn pixels(method: &MethodSpec, values: &[&str]) -> Result<Vec<u8>, String> {
    match (method.name, values) {
        ("pixel_count", []) => Ok(readings::RING_LEDS.to_string().into_bytes()),
        ("set", [offset, bytes]) => {
            let offset: usize = offset
                .parse()
                .map_err(|_| format!("{offset:?} isn't an LED offset"))?;
            if bytes.len() % 8 != 0 || !bytes.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("pixels are 4 bytes each, as hex".to_owned());
            }
            let leds = bytes.len() / 8;
            if leds == 0 || leds > MAX_LOCAL_LEDS {
                return Err(format!(
                    "{leds} LEDs in one set: 1 to {MAX_LOCAL_LEDS} from a local caller"
                ));
            }
            if offset + leds > usize::from(readings::RING_LEDS) {
                return Err(format!(
                    "LEDs {offset}..{} are past the ring's {}",
                    offset + leds,
                    readings::RING_LEDS
                ));
            }
            Ok(Vec::new())
        }
        ("show", []) => Ok(Vec::new()),
        (name, _) => Err(format!("{name} takes other values")),
    }
}

/// A method by `NAME`, or by `TAG:NAME`: the tag is split at the last `:` and compared exactly, as the
/// bridge's `find_method` does.
fn find_method(spec: &'static Spec, wanted: &str) -> Result<&'static MethodSpec, String> {
    let (tag, name) = wanted
        .rsplit_once(':')
        .map_or((None, wanted), |(tag, name)| (Some(tag), name));
    let no_method = || format!("no method {wanted:?}");
    let contract = contract_of(spec).ok_or_else(no_method)?;
    if tag.is_some_and(|tag| tag != contract) {
        return Err(no_method());
    }
    spec.methods
        .iter()
        .find(|method| method.name == name)
        .ok_or_else(no_method)
}

fn set(spec: &'static Spec, words: &[&str]) -> Result<Routed, String> {
    let Some((item, _)) = words.split_first() else {
        return Err("set needs an item".to_owned());
    };
    let found = spec
        .items
        .iter()
        .find(|found| found.name == *item)
        .ok_or_else(|| format!("no item {item:?}"))?;
    if found.item_kind == ItemKind::Value {
        return Err(format!("{item} is read-only"));
    }
    Ok(Routed::Reply(Vec::new()))
}

fn contract_of(spec: &Spec) -> Option<&'static str> {
    spec.contract.map(|(tag, _, _)| tag)
}

/// The bridge's form of a simulated action's call, for the test helper: the device's `call` on its
/// resource, with `TAG:METHOD` and the words. `None` when the action is not a Lemnos method of this node.
#[must_use]
pub fn request(action: &str, args: &[u8]) -> Option<(String, Target, Vec<u8>)> {
    let entry: &Method = names::SURFACE.iter().find(|entry| entry.action == action)?;
    let spec = readings::DEVICES
        .iter()
        .find(|spec| contract_of(spec) == Some(entry.contract))?;
    let mut bytes = format!("{}:{}", entry.contract, entry.lemnos).into_bytes();
    if !args.is_empty() {
        bytes.push(b' ');
        bytes.extend_from_slice(args);
    }
    let resource: ResourceName = format!("lemnos.{}", spec.id).parse().ok()?;
    Some((
        format!("lemnos.{}.call", spec.id),
        Target::Resource(resource),
        bytes,
    ))
}

/// The actions a device of this node has, with what they are for: `set`, `call` and `power`, as the bridge
/// declares them on every device's resource.
pub const VERBS: [(&str, &str); 3] = [
    (
        "set",
        "Drives a control or action item. Arguments: ITEM VALUE..., as lemnos-ctl set takes them",
    ),
    (
        "call",
        "Calls any method of the device. Arguments: METHOD ARG..., the method as NAME or TAG:NAME. The output is the reply as text. `describe` with no arguments gives the device description as text",
    ),
    ("power", "Switches the device. Arguments: on or off"),
];

/// The policy every device action is registered with: root on the board, and an operator the board grants.
#[must_use]
pub fn policy() -> orion::actions::Policy {
    orion::actions::Policy::new(orion::actions::Admits::ROOT.and(orion::actions::Admits::OPERATOR))
}

/// Starts a simulated action as a test does: a Lemnos method in the bridge's form (see [`request`]), any
/// other action on the node. The run is the same either way; only the name and target differ.
///
/// # Errors
///
/// [`orion::Error`] when the session is gone or the run could not be sent.
pub fn run(
    orion: &orion::Orion,
    action: &str,
    args: &[u8],
    deadline_ms: u64,
    detached: bool,
) -> Result<orion::actions::Run, orion::Error> {
    let (name, target, bytes) = request(action, args)
        .unwrap_or_else(|| (action.to_owned(), crate::node::target(), args.to_vec()));
    orion.run(&orion::actions::ActionCall {
        name: &name,
        target,
        args: &bytes,
        deadline_ms,
        detached,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(words: &str) -> Option<Result<Routed, String>> {
        route("lemnos.ring.call", words.as_bytes())
    }

    /// The opt-in ring takes a frame as Atlas sends it (an offset and up to 14 LEDs a set, then show),
    /// and refuses what the driver would.
    #[test]
    fn the_ring_takes_a_frame_in_sets_of_fourteen() {
        let fourteen = "11223344".repeat(14);
        assert_eq!(
            ring(&format!("pixels/1:set 0 {fourteen}")),
            Some(Ok(Routed::Reply(Vec::new())))
        );
        assert_eq!(
            ring("pixels/1:set 14 aabbccdd00000000"),
            Some(Ok(Routed::Reply(Vec::new())))
        );
        assert_eq!(ring("pixels/1:show"), Some(Ok(Routed::Reply(Vec::new()))));
        assert_eq!(ring("pixel_count"), Some(Ok(Routed::Reply(b"16".to_vec()))));
        assert_eq!(
            ring("describe"),
            Some(Ok(Routed::Describe { device: "ring" }))
        );
        let fifteen = "11223344".repeat(15);
        assert!(
            matches!(ring(&format!("pixels/1:set 0 {fifteen}")), Some(Err(why)) if why.contains("1 to 14"))
        );
        assert!(
            matches!(ring("pixels/1:set 15 1122334455667788"), Some(Err(why)) if why.contains("past"))
        );
        std::assert_matches!(ring("pixels/1:set 0 112233"), Some(Err(why)) if why.contains("4 bytes"));
    }
}
