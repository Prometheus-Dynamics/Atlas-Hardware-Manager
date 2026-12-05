//! The HeliOS board API Atlas speaks: HeliOS's `api/board.toml` at the pinned `helios` submodule (build.rs writes
//! its calls and shapes into this module). It is the one source for what a board's helios-api takes and answers:
//!
//! - **What Atlas sends.** [`check`] is run on every call [`crate::helios::call`] sends: the call must be in the API,
//!   every argument must be one of its arguments with a value of its type, and every required argument must be
//!   there. A call that fails it is not sent; the app shows why. So a click test that reaches a call with an
//!   argument the API does not have is red here, not on a board.
//! - **What Atlas reads.** [`READS`] names the answer fields Atlas's code reads from each call, the Rust side's and
//!   the UI's. Its test checks each against the call's answer shape. Fields Atlas still reads that the API does not
//!   have are named in [`OUTSIDE`] with why; its test keeps that list true (each is still read nowhere in the API),
//!   so it can only shrink.
//!
//! A pin move that changes the API changes this module's tables at build, and these tests and the click tests
//! say what no longer fits.

include!(concat!(env!("OUT_DIR"), "/helios_contract.in"));

use serde_json::Value;

/// One call of the API.
#[derive(Debug)]
pub struct Call {
    pub name: &'static str,
    /// The answer's type: a shape's name, or one of the API's plain types.
    pub ok: &'static str,
    pub args: &'static [Arg],
}

/// One argument of a call.
#[derive(Debug)]
pub struct Arg {
    pub name: &'static str,
    pub ty: &'static str,
    /// No default in the API: a call without it is refused by the board.
    pub required: bool,
}

/// A named object of the API: its fields and their types (`?T` may be null or absent).
#[derive(Debug)]
pub struct Shape {
    pub name: &'static str,
    pub fields: &'static [(&'static str, &'static str)],
}

/// The argument every call may carry that picks the board in the app; [`crate::helios::call`] takes it out.
const BOARD_ID: &str = "id";

/// Call `name` of the API.
#[must_use]
pub fn call(name: &str) -> Option<&'static Call> {
    CALLS.iter().find(|call| call.name == name)
}

/// Shape `name` of the API.
#[must_use]
pub fn shape(name: &str) -> Option<&'static Shape> {
    SHAPES.iter().find(|shape| shape.name == name)
}

/// Whether `args` (a JSON object, or nothing) are what call `name` takes.
///
/// # Errors
///
/// With what does not fit: a call the API does not have, an argument it does not take or of another type, or a
/// required argument left out.
pub fn check(name: &str, args: &Value) -> Result<(), String> {
    let call = call(name)
        .ok_or_else(|| format!("{name} is not a call of the HeliOS board API ({SOURCE})"))?;
    let empty = serde_json::Map::new();
    let given = match args {
        Value::Null => &empty,
        Value::Object(object) => object,
        _ => return Err(format!("{name}: its arguments are not a JSON object")),
    };
    for (key, value) in given {
        if key == BOARD_ID {
            continue;
        }
        let arg = call
            .args
            .iter()
            .find(|arg| arg.name == key)
            .ok_or_else(|| format!("{name}: `{key}` is not one of its arguments ({SOURCE})"))?;
        // board.toml says an argument left out takes its default; the UI sends null for that too (the hostname
        // form's "default"), so a null is taken as left out where there is a default.
        if value.is_null() && !arg.required {
            continue;
        }
        if !fits(arg.ty, value) {
            return Err(format!(
                "{name}: `{key}` is {}, not {} ({SOURCE})",
                kind(value),
                arg.ty
            ));
        }
    }
    if let Some(missing) = call
        .args
        .iter()
        .find(|arg| arg.required && !given.contains_key(arg.name))
    {
        return Err(format!(
            "{name}: its argument `{}` is required ({SOURCE})",
            missing.name
        ));
    }
    Ok(())
}

/// Where the API is written, for the words of a refusal.
const SOURCE: &str = "helios/api/board.toml";

/// Whether `value` is of the API's type `ty`.
fn fits(ty: &str, value: &Value) -> bool {
    if let Some(inner) = ty.strip_prefix('?') {
        return value.is_null() || fits(inner, value);
    }
    if let Some(inner) = ty.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        return value
            .as_array()
            .is_some_and(|items| items.iter().all(|item| fits(inner, item)));
    }
    if ty.contains('|') {
        return ty.split('|').any(|one| fits(one, value));
    }
    match ty {
        "json" => true,
        "null" => value.is_null(),
        "string" => value.is_string(),
        "bool" => value.is_boolean(),
        "f64" => value.is_number(),
        "u8" | "u32" | "u64" => value.is_u64(),
        // A shape: an object (its fields are the board's to check).
        _ => value.is_object(),
    }
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a bool",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

/// The answer fields Atlas reads from a call: `(call, fields)`. A field `a.b` is field `b` of the shape field `a`
/// has (through a list). Empty: the answer is not read beyond its type.
///
/// Where they are read: the journal and units by `Board.svelte` (Logs); NetworkTables and the hostname by
/// `lib/board/nt4.ts` and its forms; the pipeline calls by `PipelinesWorkspace.svelte`; `board.locate` by
/// `board.rs` (its string is the toast); `snapshot` by atlas-board `hosted::board_entry` (its `topics`).
pub const READS: &[(&str, &[&str])] = &[
    ("snapshot", &["topics"]),
    ("board.locate", &[]),
    ("board.software.restart", &[]),
    (
        "board.journal",
        &[
            "entries",
            "cursor",
            "entries.ts_ms",
            "entries.unit",
            "entries.level",
            "entries.text",
        ],
    ),
    ("board.journal.units", &["units"]),
    (
        "board.nt4.get",
        &[
            "supported",
            "mode",
            "server",
            "name",
            "period_ms",
            "max_payload",
            "publish",
            "accept",
            "connected",
            "status",
        ],
    ),
    (
        "board.nt4.set",
        &[
            "supported",
            "mode",
            "server",
            "name",
            "period_ms",
            "max_payload",
            "publish",
            "accept",
            "connected",
            "status",
        ],
    ),
    (
        "board.nt4.reset",
        &[
            "supported",
            "mode",
            "server",
            "name",
            "period_ms",
            "max_payload",
            "publish",
            "accept",
            "connected",
            "status",
        ],
    ),
    (
        "board.hostname.get",
        &["supported", "hostname", "default_hostname", "said"],
    ),
    (
        "board.hostname.set",
        &["supported", "hostname", "default_hostname", "said"],
    ),
    (
        "board.pipeline.list",
        &["available", "active", "active.graph"],
    ),
    ("board.pipeline.catalog", &["nodes", "next"]),
    ("board.pipeline.activate", &[]),
    ("board.pipeline.stop", &[]),
    ("board.pipeline.patch", &[]),
    ("board.pipeline.delete", &[]),
    ("board.pipeline.heatmap", &["heatmap", "run", "telemetry"]),
    (
        "board.pipeline.detections",
        &[
            "detections",
            "poses",
            "family",
            "frame_width",
            "frame_height",
        ],
    ),
];

/// Answer fields `PipelinesWorkspace.svelte` still reads that the API does not have: `(call, field, why)`. Against a
/// board that follows the API they are never there, so each is dead code, kept until the UI's reading of that answer
/// is reworked on a board that runs daedalusd (round 6). [`READS`] holds what it reads that the API has.
pub const OUTSIDE: &[(&str, &str, &str)] = &[
    (
        "board.pipeline.list",
        "pipelines",
        "the stored pipelines; the API lists them as `graphs` (Daedalus's own JSON), not yet read",
    ),
    (
        "board.pipeline.list",
        "items",
        "an older guess at the stored pipelines",
    ),
    (
        "board.pipeline.list",
        "running",
        "an older guess at the active pipeline; the API gives `active.graph`",
    ),
    (
        "board.pipeline.heatmap",
        "total_us",
        "a frame's total; the API has it only inside `run` or `telemetry`",
    ),
    ("board.pipeline.heatmap", "frame_us", "as total_us"),
    ("board.pipeline.heatmap", "total_avg_us", "as total_us"),
    (
        "board.pipeline.heatmap",
        "nodes",
        "an older guess at the rows; the API gives `heatmap`",
    ),
    ("board.pipeline.heatmap", "stages", "as nodes"),
    ("board.pipeline.heatmap", "timings", "as nodes"),
    (
        "board.pipeline.detections",
        "tags",
        "an older guess at the detections; the API gives `detections`",
    ),
    ("board.pipeline.detections", "targets", "as tags"),
    (
        "board.pipeline.detections",
        "width",
        "an older guess at the frame size; the API gives `frame_width`",
    ),
    (
        "board.pipeline.detections",
        "height",
        "as width (`frame_height`)",
    ),
];

/// The type field `path` (`a` or `a.b`, through lists and `?`) has in the answer of a call whose answer type is
/// `ok`; `None` when the API has no such field.
#[must_use]
pub fn field_type(ok: &str, path: &str) -> Option<&'static str> {
    let mut ty: &str = ok;
    let mut found: Option<&'static str> = None;
    for part in path.split('.') {
        let bare = ty
            .trim_start_matches('?')
            .trim_start_matches('[')
            .trim_end_matches(']')
            .trim_start_matches('?');
        let field = shape(bare)?.fields.iter().find(|(name, _)| *name == part)?;
        found = Some(field.1);
        ty = field.1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Every answer field Atlas reads is a field of the call's answer in the API.
    #[test]
    fn every_field_atlas_reads_is_in_the_api() {
        let mut wrong = Vec::new();
        for (name, fields) in READS {
            let Some(call) = call(name) else {
                wrong.push(format!("{name}: not a call of the API"));
                continue;
            };
            for field in *fields {
                if field_type(call.ok, field).is_none() {
                    wrong.push(format!(
                        "{name}: `{field}` is not in its answer ({})",
                        call.ok
                    ));
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "{SOURCE} does not have:\n{}",
            wrong.join("\n")
        );
    }

    /// The fields named as read outside the API are still outside it: one the API gains, or a call it drops, is
    /// taken off the list (and read through [`READS`]).
    #[test]
    fn the_fields_read_outside_the_api_are_still_outside_it() {
        for (name, field, _) in OUTSIDE {
            let call = call(name).unwrap_or_else(|| panic!("{name}: not a call of the API"));
            assert!(
                field_type(call.ok, field).is_none(),
                "{name}: `{field}` is in the API now: read it through READS"
            );
        }
    }

    /// The calls the app sends are refused when they do not fit: a call, an argument or a type the API does not
    /// have, or a required argument left out. The UI's own calls fit.
    #[test]
    fn a_call_is_checked_against_the_api() {
        assert!(
            check(
                "board.pipeline.catalog",
                &json!({ "id": "a:b", "after": "" })
            )
            .is_ok()
        );
        assert!(
            check(
                "board.journal",
                &json!({ "unit": "", "lines": 300, "after": "c" })
            )
            .is_ok()
        );
        assert!(
            check(
                "board.nt4.set",
                &json!({ "off": true, "name": "", "period_ms": 0, "publish": [], "accept": [] })
            )
            .is_ok()
        );
        assert!(check("board.hostname.set", &json!({ "id": "a:b", "name": null })).is_ok());
        assert!(check("board.locate", &Value::Null).is_ok());

        let refused = |name: &str, args: Value| check(name, &args).unwrap_err();
        assert!(refused("board.pipeline.nothing", json!({})).contains("not a call"));
        assert!(
            refused("board.pipeline.activate", json!({ "pipeline": "x" }))
                .contains("`pipeline` is not one of its arguments")
        );
        assert!(
            refused("board.journal", json!({ "lines": "300" }))
                .contains("`lines` is a string, not u64")
        );
        assert!(refused("board.pipeline.delete", json!({})).contains("`name` is required"));
    }
}
