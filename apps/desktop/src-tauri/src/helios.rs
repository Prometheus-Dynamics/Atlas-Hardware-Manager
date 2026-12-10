//! The board API over Orion: helios-api's calls as actions of the board's resource (HeliOS 4ca583c2,
//! `crates/helios-api/src/orion_api.rs`), the one way the desktop core reaches them. An MCU board gives
//! the same shape (HeliOS 0ea08aca), so one path serves both.
//!
//! - The board is the resource `helios-<family>-<serial>` ([`resource_name`] of its board id), of kind
//!   `device`, whose record lists its actions by full name (`<resource>.<call>`).
//! - Each call is an action of the call's own name aimed at that resource. Its arguments are a JSON
//!   object and its output the call's result as JSON. A call that fails ends `Failed` with the board's
//!   words as its detail, and those words are what the app shows: the board decides, not this module.

use orion::actions::Target;
use orion::types::ResourceName;
use serde_json::Value;

use atlas_session::{Handle, SessionError};

/// The longest resource name, as HeliOS gives it.
const NAME_MAX: usize = 48;

/// The board's resource for board id `board_id` (`<family>:<serial>`): `helios-`, then the id with every
/// character a resource name may not hold, and the `:`, made a `-`, at most [`NAME_MAX`] bytes. The
/// same rule as helios-api's `resource_name`, so both name the same resource.
#[must_use]
pub fn resource_name(board_id: &str) -> String {
    let mut name = String::from("helios-");
    name.extend(board_id.chars().map(|c| {
        if c.is_ascii_alphanumeric() || "._-".contains(c) {
            c
        } else {
            '-'
        }
    }));
    name.truncate(NAME_MAX);
    name
}

/// The calls board `board_id` offers over Orion, by their names: what its resource's record lists.
/// Empty when it has no such resource (a board without helios-api, or one older than its Orion actions).
///
/// # Errors
///
/// When the board's records could not be read.
pub async fn offers(handle: &Handle, board_id: &str) -> Result<Vec<String>, String> {
    let name = resource_name(board_id);
    let found = handle
        .with_client({
            let name = name.clone();
            move |orion| orion.resources(&name)
        })
        .await
        .map_err(words)?;
    let prefix = format!("{name}.");
    Ok(found
        .into_iter()
        .filter(|resource| resource.name == name)
        .flat_map(|resource| resource.actions)
        .filter_map(|action| action.strip_prefix(&prefix).map(str::to_owned))
        .collect())
}

/// Runs call `call` of board `board_id` with `args` (a JSON object; `id`, which picks the board here, is
/// taken out) and gives its JSON result, or the board's words when it fails. A call the board does not
/// offer is refused by Orion with its own words. A call or argument the HeliOS board API does not have is not
/// sent ([`crate::contract::check`]).
///
/// # Errors
///
/// The board's words, why the call does not fit the API, or why it did not reach the board or come back.
pub async fn call(
    handle: &Handle,
    board_id: &str,
    call: &str,
    args: &Value,
) -> Result<Value, String> {
    call_for(handle, board_id, call, args, None).await
}

/// As [`call`], for a call whose bound on the board is `run_wait`, longer than a short call's (a diagnostics capture:
/// HeliOS `helios_diagnostics::CAPTURE_LIMIT`).
///
/// # Errors
///
/// As [`call`].
pub async fn call_waiting(
    handle: &Handle,
    board_id: &str,
    call: &str,
    args: &Value,
    run_wait: std::time::Duration,
) -> Result<Value, String> {
    call_for(handle, board_id, call, args, Some(run_wait)).await
}

async fn call_for(
    handle: &Handle,
    board_id: &str,
    call: &str,
    args: &Value,
    run_wait: Option<std::time::Duration>,
) -> Result<Value, String> {
    let name = resource_name(board_id);
    let resource: ResourceName = name
        .parse()
        .map_err(|e| format!("{name:?} is not a resource name: {e}"))?;
    // What the API does not take is not sent: the refusal says what does not fit (crate::contract).
    crate::contract::check(call, args)?;
    let mut args = args.clone();
    if let Some(object) = args.as_object_mut() {
        object.remove("id");
    }
    let bytes = match &args {
        Value::Null => Vec::new(),
        Value::Object(object) if object.is_empty() => Vec::new(),
        other => serde_json::to_vec(other).map_err(|e| e.to_string())?,
    };
    // Orion's word for a call no program registered on the resource is only "not found": say what it means.
    let output =
        crate::board::run_action_for(handle, call, Target::Resource(resource), bytes, run_wait)
            .await
            .map_err(|why| {
                if why == "not found" {
                    format!("{call} is not on this board: no helios-api answers it over Orion")
                } else {
                    why
                }
            })?;
    if output.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&output)
        .map_err(|e| format!("{call}: the board's answer is not JSON: {e}"))
}

fn words(error: SessionError) -> String {
    match error {
        SessionError::Gone(reason) => reason,
        SessionError::Failed(failure) => failure.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::resource_name;

    /// The resource is named as helios-api names it (HeliOS `orion_api.rs`
    /// `resource_names_follow_the_mcu_form`).
    #[test]
    fn resource_names_follow_helios_api() {
        assert_eq!(resource_name("raze:0123abcd"), "helios-raze-0123abcd");
        assert_eq!(resource_name("a b/c"), "helios-a-b-c");
        assert_eq!(resource_name(&"x".repeat(80)).len(), 48);
    }
}
