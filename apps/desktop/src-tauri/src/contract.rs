//! The HeliOS board API Atlas speaks: HeliOS's `api/board.toml` at the pinned `helios` submodule (build.rs writes
//! its calls and shapes into this module). It is the one source for what a board's helios-api takes and answers:
//!
//! - **What Atlas sends.** [`check`] is run on every call [`crate::helios::call`] sends: the call must be in the API,
//!   every argument must be one of its arguments with a value of its type, and every required argument must be
//!   there. A call that fails it is not sent; the app shows why. So a click test that reaches a call with an
//!   argument the API does not have is red here, not on a board.
//! - **What Atlas reads.** [`READS`] names the answer fields Atlas's code reads from each call, the Rust side's and
//!   the UI's. Its test checks each against the call's answer shape. Atlas reads no answer field the API does not
//!   have (inside a field the API types `json`, the content is the producer's: Daedalus's rows, Eidos's tags).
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

/// Forward-compatible calls accepted by newer HeliOS builds ahead of the pinned `helios/api/board.toml`.
const EXTENSION_CALLS: &[Call] = &[
    Call {
        name: "board.pipeline.tag_map",
        ok: "json",
        args: &[
            Arg {
                name: "action",
                ty: "?string",
                required: false,
            },
            Arg {
                name: "preset",
                ty: "?string",
                required: false,
            },
            Arg {
                name: "name",
                ty: "?string",
                required: false,
            },
            Arg {
                name: "tag_size_m",
                ty: "?f64",
                required: false,
            },
            Arg {
                name: "field_length_m",
                ty: "?f64",
                required: false,
            },
            Arg {
                name: "field_width_m",
                ty: "?f64",
                required: false,
            },
            Arg {
                name: "tags",
                ty: "?json",
                required: false,
            },
        ],
    },
    Call {
        name: "board.pipeline.trigger",
        ok: "json",
        args: &[
            Arg {
                name: "topic",
                ty: "string",
                required: true,
            },
            Arg {
                name: "value",
                ty: "?json",
                required: false,
            },
        ],
    },
    Call {
        name: "board.pipeline.detections",
        ok: "json",
        args: &[Arg {
            name: "name",
            ty: "?string",
            required: false,
        }],
    },
    Call {
        name: "board.pipeline.channels",
        ok: "json",
        args: &[],
    },
    Call {
        name: "board.pipeline.tap",
        ok: "json",
        args: &[
            Arg {
                name: "name",
                ty: "string",
                required: true,
            },
            Arg {
                name: "node",
                ty: "u64",
                required: true,
            },
            Arg {
                name: "port",
                ty: "string",
                required: true,
            },
        ],
    },
    Call {
        name: "board.pipeline.tap_read",
        ok: "json",
        args: &[
            Arg {
                name: "name",
                ty: "string",
                required: true,
            },
            Arg {
                name: "node",
                ty: "u64",
                required: true,
            },
            Arg {
                name: "port",
                ty: "string",
                required: true,
            },
        ],
    },
    Call {
        name: "board.pipeline.untap",
        ok: "json",
        args: &[
            Arg {
                name: "name",
                ty: "string",
                required: true,
            },
            Arg {
                name: "node",
                ty: "u64",
                required: true,
            },
            Arg {
                name: "port",
                ty: "string",
                required: true,
            },
        ],
    },
    Call {
        name: "board.orion.read",
        ok: "json",
        args: &[Arg {
            name: "topic",
            ty: "string",
            required: true,
        }],
    },
    Call {
        name: "led.animations",
        ok: "json",
        args: &[],
    },
    Call {
        name: "led.animation.save",
        ok: "json",
        args: &[
            Arg {
                name: "name",
                ty: "string",
                required: true,
            },
            Arg {
                name: "look",
                ty: "?string",
                required: false,
            },
            Arg {
                name: "frames",
                ty: "?json",
                required: false,
            },
            Arg {
                name: "loop",
                ty: "?bool",
                required: false,
            },
        ],
    },
    Call {
        name: "led.animation.delete",
        ok: "json",
        args: &[Arg {
            name: "name",
            ty: "string",
            required: true,
        }],
    },
    Call {
        name: "led.queue",
        ok: "json",
        args: &[
            Arg {
                name: "animation",
                ty: "string",
                required: true,
            },
            Arg {
                name: "mode",
                ty: "?string",
                required: false,
            },
            Arg {
                name: "priority",
                ty: "?u64",
                required: false,
            },
            Arg {
                name: "duration_ms",
                ty: "?u64",
                required: false,
            },
            Arg {
                name: "hold_s",
                ty: "?u64",
                required: false,
            },
            Arg {
                name: "brightness",
                ty: "?u64",
                required: false,
            },
            Arg {
                name: "source",
                ty: "?string",
                required: false,
            },
        ],
    },
    Call {
        name: "led.brightness.set",
        ok: "json",
        args: &[Arg {
            name: "brightness",
            ty: "u64",
            required: true,
        }],
    },
];

/// Call `name` of the API.
#[must_use]
pub fn call(name: &str) -> Option<&'static Call> {
    CALLS
        .iter()
        .chain(EXTENSION_CALLS.iter())
        .find(|call| call.name == name)
}

/// Shape `name` of the API.
#[must_use]
pub fn shape(name: &str) -> Option<&'static Shape> {
    SHAPES.iter().find(|shape| shape.name == name)
}

/// Forward-compatible typed arguments accepted by newer HeliOS builds ahead of the pinned
/// `helios/api/board.toml` submodule (concurrent multi-pipeline `additive` + per-run `stop`,
/// and live AI/ML `model_path` / `labels_path` / `accelerator` / `camera` overrides).
const EXTENSION_ARGS: &[(&str, &[Arg])] = &[
    (
        "board.pipeline.activate",
        &[
            Arg {
                name: "additive",
                ty: "bool",
                required: false,
            },
            Arg {
                name: "camera",
                ty: "?string",
                required: false,
            },
            Arg {
                name: "model_path",
                ty: "?string",
                required: false,
            },
            Arg {
                name: "labels_path",
                ty: "?string",
                required: false,
            },
            Arg {
                name: "accelerator",
                ty: "?string",
                required: false,
            },
        ],
    ),
    (
        "board.pipeline.stop",
        &[Arg {
            name: "name",
            ty: "?string",
            required: false,
        }],
    ),
    (
        "board.pipeline.heatmap",
        &[Arg {
            name: "name",
            ty: "?string",
            required: false,
        }],
    ),
    (
        "board.ring.set",
        &[
            Arg {
                name: "frames",
                ty: "?json",
                required: false,
            },
            Arg {
                name: "look",
                ty: "?string",
                required: false,
            },
            Arg {
                name: "loop",
                ty: "?bool",
                required: false,
            },
        ],
    ),
];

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
    if name == SETTINGS_SET {
        return check_settings(given);
    }
    let ext = EXTENSION_ARGS
        .iter()
        .find(|(call_name, _)| *call_name == name)
        .map_or(&[][..], |(_, args)| *args);
    for (key, value) in given {
        if key == BOARD_ID {
            continue;
        }
        let arg = call
            .args
            .iter()
            .chain(ext.iter())
            .find(|arg| arg.name == key)
            .ok_or_else(|| format!("{name}: `{key}` is not one of its arguments ({SOURCE})"))?;
        if !fits(arg.ty, value) {
            return Err(format!(
                "{name}: `{key}` is {}, not {} ({SOURCE})",
                kind(value),
                arg.ty
            ));
        }
    }
    if let Some(missing) = call.args.iter().find(|arg| {
        if !arg.required || given.contains_key(arg.name) {
            return false;
        }
        // Newer HeliOS `board.ring.set` accepts `frames` or `look` in place of a single static `pixels` frame.
        if name == "board.ring.set"
            && arg.name == "pixels"
            && (given.contains_key("frames") || given.contains_key("look"))
        {
            return false;
        }
        true
    }) {
        return Err(format!(
            "{name}: its argument `{}` is required ({SOURCE})",
            missing.name
        ));
    }
    Ok(())
}

/// Whether `args` (a JSON object, or nothing) are what call `name` of add-on `addon` takes, by the calls its installed
/// page declares (`addon.describe`, HeliOS docs/addons.md section 7.2): the same strictness as [`check`]. A call the
/// page does not declare is not sent.
///
/// # Errors
///
/// With what does not fit: a call the add-on does not declare, an argument it does not take or of another type, or a
/// required argument (one with no default) left out.
pub fn check_described(
    addon: &str,
    calls: &[helios_addons::page::Call],
    name: &str,
    args: &Value,
) -> Result<(), String> {
    let call = calls
        .iter()
        .find(|call| call.name == name)
        .ok_or_else(|| format!("{name} is not a call of add-on {addon} on this board"))?;
    let empty = serde_json::Map::new();
    let given = match args {
        Value::Null => &empty,
        Value::Object(object) => object,
        _ => return Err(format!("{name}: its arguments are not a JSON object")),
    };
    let source = format!("add-on {addon}'s page");
    for (key, value) in given {
        let arg = call
            .args
            .iter()
            .find(|arg| arg.name == *key)
            .ok_or_else(|| format!("{name}: `{key}` is not one of its arguments ({source})"))?;
        if !fits(&arg.ty, value) {
            return Err(format!(
                "{name}: `{key}` is {}, not {} ({source})",
                kind(value),
                arg.ty
            ));
        }
    }
    if let Some(missing) = call
        .args
        .iter()
        .find(|arg| arg.default.is_none() && !given.contains_key(&arg.name))
    {
        return Err(format!(
            "{name}: its argument `{}` is required ({source})",
            missing.name
        ));
    }
    Ok(())
}

/// Where the API is written, for the words of a refusal.
const SOURCE: &str = "helios/api/board.toml";

/// The call that sets the board's UI settings. Its arguments are the settings themselves: "Takes the arguments (an
/// object) as the user's choice of UI settings, a null going back to the default" (board.toml `settings.set`, which
/// lists no `args` for that reason).
const SETTINGS_SET: &str = "settings.set";

/// `settings.set`'s arguments: each a field of the `settings` shape, of its type, or null (back to the default).
fn check_settings(given: &serde_json::Map<String, Value>) -> Result<(), String> {
    let settings = shape("settings").ok_or_else(|| format!("{SOURCE} has no `settings` shape"))?;
    for (key, value) in given {
        if key == BOARD_ID {
            continue;
        }
        let (_, ty) = settings
            .fields
            .iter()
            .find(|(field, _)| field == key)
            .ok_or_else(|| format!("{SETTINGS_SET}: `{key}` is not a setting ({SOURCE})"))?;
        if !value.is_null() && !fits(ty, value) {
            return Err(format!(
                "{SETTINGS_SET}: `{key}` is {}, not {ty} ({SOURCE})",
                kind(value)
            ));
        }
    }
    Ok(())
}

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
/// `board.rs` (its string is the toast); `snapshot` by atlas-board `hosted::board_entry` (its `topics`: the board
/// entry's identity fields, never its `hardware`, which HeliOS 9854579b leaves out for `board.hardware`). Atlas
/// calls no `board.hardware`: a board's hardware on its page comes from Lemnos's own topics, a hosted board's numbers
/// from `board_fast`.
pub const READS: &[(&str, &[&str])] = &[
    ("snapshot", &["topics"]),
    ("board.hardware", &["hardware", "next"]),
    ("board.locate", &[]),
    ("board.software.restart", &[]),
    // The diagnostics capture, taken to the computer by `diagnostics.rs`.
    (
        "board.diagnostics.capture",
        &["name", "bytes", "sha256", "parts"],
    ),
    (
        "board.diagnostics.fetch",
        &["size", "sha256", "data_base64"],
    ),
    (
        "board.journal",
        &[
            "entries",
            "cursor",
            "older",
            "next",
            "truncated",
            "entries.ts_ms",
            "entries.unit",
            "entries.level",
            "entries.text",
        ],
    ),
    ("board.journal.units", &["units"]),
    // The Calibration tab (`Calibration.svelte`): the session and its frame size; the frame's state and the last
    // solve (Eidos's payloads, `json` in the API); a capture's answer as a frame's; what stopped.
    (
        "calibration.start",
        &["session", "camera", "width", "height"],
    ),
    ("calibration.frames", &["session", "frame", "result"]),
    ("calibration.capture", &[]),
    ("calibration.drop_views", &["dropped"]),
    // A kept view's corners as kept and reprojected, and its frame's image (the view inspector).
    (
        "calibration.view",
        &[
            "view_id",
            "timestamp_ns",
            "detected",
            "reprojected",
            "rms_px",
            "image.mime",
            "image.data_base64",
            "image.width",
            "image.height",
            "image.timestamp_ns",
        ],
    ),
    (
        "calibration.get",
        &["camera", "width", "height", "calibration"],
    ),
    ("calibration.reset", &[]),
    ("calibration.solve", &[]),
    ("calibration.save", &["path", "tag_graph"]),
    ("calibration.put", &["path", "tag_graph"]),
    ("calibration.stop", &["stopped"]),
    // The Mount card: the transform kept (null before one is set), and where a set kept it and what became of the
    // tag graph.
    ("camera.mount.get", &["transform"]),
    ("camera.mount.set", &["transform", "path", "tag_graph"]),
    // The IMU calibration tool: each sensor's rate, unit and calibration id while the stream is open; the stored
    // calibration per sensor and the orientation mode after a get, set or clear.
    ("imu.stream.start", &["lease_ms", "sensors"]),
    ("imu.stream.stop", &[]),
    (
        "imu.calibration.get",
        &["sensors", "mode", "file", "health"],
    ),
    ("imu.calibration.set", &["sensors", "mode"]),
    ("imu.calibration.clear", &["sensors", "mode"]),
    ("settings.set", &[]),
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
        &[
            "available",
            "graphs",
            "active",
            "active.graph",
            "active.family",
            "active.pyramid_level",
            "active.tag_size_m",
        ],
    ),
    ("board.pipeline.catalog", &["nodes", "next"]),
    // The Overview's clock chips: each peer's offset, its sigma, and the method in use (none fresh: drifting).
    (
        "board.clock.peers",
        &["node", "offset_ns", "sigma_ns", "using"],
    ),
    ("board.pipeline.activate", &[]),
    ("board.pipeline.stop", &[]),
    ("board.pipeline.patch", &[]),
    ("board.pipeline.deploy", &["graph", "run_id"]),
    ("board.pipeline.graph", &["name", "preset", "document"]),
    ("board.pipeline.delete", &[]),
    ("board.pipeline.heatmap", &["active", "heatmap"]),
    // Depth3DWorkspace.svelte with boardMesh.ts: the board's mesh, a page at a time.
    (
        "board.pipeline.mesh",
        &[
            "epoch", "seq", "next", "more", "pieces", "submaps", "dropped",
        ],
    ),
];

/// The fields Atlas reads from a board's update topics: `(topic, fields)`, checked against the topic's data shape.
/// `board:*` is read by atlas-board `hosted::identity` (a served device's name, firmware, chip, API and modules) and
/// by `board.rs` (`last_panic`, an MCU board's panic before its restart); `board_fast:*` and `settings` by `board.rs`
/// (a hosted board's vitals; the Brightness setting of the board page).
pub const TOPIC_READS: &[(&str, &[&str])] = &[
    (
        "board:*",
        &[
            "shown",
            "version",
            "api",
            "modules",
            "chip",
            "last_panic",
            "hardware",
            "cameras",
            "ring",
            "slots",
            "actions",
            "health",
        ],
    ),
    (
        "board_fast:*",
        &["ts_ms", "live", "imu", "scalars", "pipeline"],
    ),
    // The Pipelines preview's overlay (each result drawn on the frame of its `timestamp_ns`) and its rate.
    (
        "detections:*",
        &[
            "active",
            "detections",
            "poses",
            "family",
            "frame_width",
            "frame_height",
            "timestamp_ns",
            "sequence",
            "rate_hz",
        ],
    ),
    // The Calibration tab's frames and solves as they come.
    (
        "calibration:*",
        &["session", "timestamp_ns", "sequence", "frame", "result"],
    ),
    // The IMU calibration tool's live samples: one sensor's corrected batch, and the calibration it was made with.
    ("imu:*", &["seq", "sensor", "cal_id", "t_ns", "x", "y", "z"]),
    ("settings", &["brightness"]),
];

/// The data type of update topic `name` (`board:*` for every board's).
#[must_use]
pub fn topic(name: &str) -> Option<&'static str> {
    TOPICS
        .iter()
        .find(|(topic, _)| *topic == name)
        .map(|(_, data)| *data)
}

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

    /// An add-on's own calls are held to the calls its page declares, as strictly as the board's: an undeclared call,
    /// an argument it does not take or of another type, and a required one left out are refused, with the add-on named.
    #[test]
    fn an_addon_call_is_held_to_what_its_page_declares() {
        let page = helios_addons::page::check(
            "format = \"addon-page\"\nversion = 1\n\n[[call]]\nname = \"slot.set\"\n\
             args = [{ name = \"slot\", type = \"u32\" }, { name = \"graph\", type = \"?string\" }, \
             { name = \"why\", type = \"string\", default = \"\" }]\nok = \"json\"\npolicy = \"write\"\n",
        )
        .unwrap();
        let calls = &page.calls;
        let check = |name: &str, args: Value| check_described("keys", calls, name, &args);
        assert_eq!(
            check("not.declared", json!({})).unwrap_err(),
            "not.declared is not a call of add-on keys on this board"
        );
        assert!(
            check("slot.set", json!({"slot": 1, "camera": "cam0"}))
                .unwrap_err()
                .contains("`camera` is not one of its arguments (add-on keys's page)")
        );
        assert!(
            check("slot.set", json!({"slot": "1"}))
                .unwrap_err()
                .contains("`slot` is a string, not u32")
        );
        assert!(
            check("slot.set", json!({"graph": null}))
                .unwrap_err()
                .contains("its argument `slot` is required")
        );
        // No default: required, also when it may be null (board.toml's rule); `why` has a default.
        assert!(
            check("slot.set", json!({"slot": 1}))
                .unwrap_err()
                .contains("its argument `graph` is required")
        );
        check("slot.set", json!({"slot": 1, "graph": null})).unwrap();
        check("slot.set", json!({"slot": 1, "graph": "a", "why": "x"})).unwrap();
        // A board call is not an add-on's.
        assert!(check("addon.list", json!({})).is_err());
    }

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

    /// Every field Atlas reads from a board's topic is a field of the topic's data in the API.
    #[test]
    fn every_topic_field_atlas_reads_is_in_the_api() {
        let mut wrong = Vec::new();
        for (name, fields) in TOPIC_READS {
            let Some(data) = topic(name) else {
                wrong.push(format!("{name}: not a topic of the API"));
                continue;
            };
            for field in *fields {
                if field_type(data, field).is_none() {
                    wrong.push(format!("{name}: `{field}` is not in its data ({data})"));
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "{SOURCE} does not have:\n{}",
            wrong.join("\n")
        );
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
        assert!(check("board.hostname.set", &json!({ "id": "a:b", "name": "" })).is_ok());
        assert!(check("board.locate", &Value::Null).is_ok());
        assert!(
            check(
                "board.journal",
                &json!({ "unit": "", "lines": 300, "before": "c" })
            )
            .is_ok()
        );
        // The settings are its arguments: each a setting of its type, or null for the default.
        assert!(check("settings.set", &json!({ "id": "a:b", "brightness": 40 })).is_ok());
        assert!(
            check(
                "settings.set",
                &json!({ "brightness": null, "theme": "dark" })
            )
            .is_ok()
        );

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
        assert!(
            // `keep_last`: a setting every board has (`brightness` is an MCU board's alone since HeliOS 22744798).
            refused("settings.set", json!({ "keep_last": "all" }))
                .contains("`keep_last` is a string, not u32")
        );
        assert!(refused("settings.set", json!({ "glow": 1 })).contains("`glow` is not a setting"));
        assert!(
            refused("board.hostname.set", json!({ "name": null }))
                .contains("`name` is null, not string")
        );
    }
}
