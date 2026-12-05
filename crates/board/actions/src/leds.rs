//! The LED ring dark during board work (coordinator ruling, 2026-12-05, the user's: on the bench the LED ring pulls
//! a board's supply down, so every Atlas board session darkens it at its start and puts back what was there at its
//! end, also when the run fails).
//!
//! The way is Lemnos's own (`indicator/1` with `pixels/1` on one device): the ring's application layer takes one
//! owner's frames, and "one that only pauses shows a dark frame and stays the owner" (Lemnos 553b481c
//! contracts/indicator/src/lib.rs:85-88). So Atlas draws an all-dark frame and holds the layer while its session
//! lasts. At the end it gives the layer up (`indicator/1` `release`) and what was under it shows again. A session
//! that ends without that (the program killed, the link gone) is released by the board itself: the bridge drops
//! that session's holds at once, or after its lease (Lemnos 553b481c service/orion/src/calls.rs:33-36). So the
//! ring is put back on every way out.
//!
//! What cannot be darkened this way, and is said, not hidden:
//! - another caller owns the application layer (an app drawing on the ring): the board answers BUSY;
//! - the layers above it (a state the board shows, its lamp, a locate): Lemnos has no dim over those.
//!
//! The device is found by its description (the one that carries both contracts); no board name is read.

use std::time::Duration;

use atlas_session::{Handle, SessionError, lemnos};
use orion::Orion;
use orion::actions::{ActionCall, Outcome};

/// The contracts the ring device carries: the indicator (layers, release, readbacks) and its frames.
pub const INDICATOR: &str = "indicator/1";
pub const PIXELS: &str = "pixels/1";

/// The most LEDs one `pixels/1` `set` carries from a local caller (the bridge is one).
// board: Lemnos 553b481c contracts/pixels/src/lib.rs:15 (MAX_LOCAL_LEDS, (64 - 2 - 4) / 4).
pub const MAX_SET_LEDS: usize = 14;

/// Lemnos's BUSY status as the bridge ends a run with it: `Rejected`, code 16.
// board: Lemnos 553b481c engine/abi/src/status.rs:27 (BUSY = -16) and service/orion/src/calls.rs:276-302 (REFUSED).
pub const BUSY_STATUS: u32 = 16;

/// How often the holder looks whether its session is still the one that drew the dark frame. A board that restarted
/// (a slot's trial, the check's settings item) comes back on a new session with its ring as the board left it, and
/// is darkened again on the next look.
pub const LOOK_EVERY: Duration = Duration::from_secs(2);

/// What the ring showed, from its readbacks (`layer`, `pattern`, `brightness`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Looks {
    pub layer: String,
    pub pattern: String,
    pub brightness: String,
}

impl std::fmt::Display for Looks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "layer {}, pattern {:?}, brightness {}",
            self.layer, self.pattern, self.brightness
        )
    }
}

/// How one try to darken the ring ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dim {
    /// The ring is dark: Atlas owns its application layer on device `resource`. `before` is what it showed.
    Dark { resource: String, before: Looks },
    /// Another caller owns the application layer: nothing was changed.
    Owned { before: Looks, why: String },
    /// The board has no device that carries both contracts: there is no ring to darken.
    NoRing(String),
    /// Not done now (the session is not up, a call failed): asked again on the next look.
    NotNow(String),
}

/// The `set` words that make `count` LEDs dark: the first LED of each call and the call's colours as one hex word,
/// four zero bytes (r, g, b, w) per LED, at most [`MAX_SET_LEDS`] LEDs a call.
#[must_use]
pub fn dark_frame(count: u16) -> Vec<String> {
    let count = usize::from(count);
    (0..count)
        .step_by(MAX_SET_LEDS)
        .map(|first| {
            let leds = MAX_SET_LEDS.min(count - first);
            format!("{first} {}", "00000000".repeat(leds))
        })
        .collect()
}

/// Whether a describe text carries both ring contracts.
#[must_use]
pub fn is_ring(described: &str) -> bool {
    let tags = lemnos::tags(described);
    [INDICATOR, PIXELS]
        .iter()
        .all(|contract| tags.iter().any(|tag| tag == contract))
}

/// How one call ended, as the holder reads it.
#[derive(Debug)]
enum Said {
    /// It succeeded: its output, as text.
    Done(String),
    /// The board answered BUSY.
    Busy(String),
    /// Any other ending: the board's words.
    No(String),
}

/// One call on the ring device, on the session's bridge connection.
fn call(
    orion: &Orion,
    resource: &str,
    contract: &str,
    method: &str,
    words: &str,
) -> Result<Said, orion::Error> {
    let Ok(call) = lemnos::method_call(resource, contract, method, words.as_bytes()) else {
        return Ok(Said::No(format!("{resource:?} is not a device resource")));
    };
    let mut run = orion.run(&ActionCall {
        name: &call.name,
        target: call.target,
        args: &call.args,
        deadline_ms: 0,
        detached: false,
    })?;
    match run.finish(lemnos::DESCRIBE_WAIT) {
        Ok(finished) if finished.outcome == Outcome::Succeeded => Ok(Said::Done(
            String::from_utf8_lossy(&finished.output).trim().to_owned(),
        )),
        Ok(finished) if finished.outcome == Outcome::Rejected && finished.code == BUSY_STATUS => {
            Ok(Said::Busy(finished.detail))
        }
        Ok(finished) => Ok(Said::No(format!(
            "{:?}: {}",
            finished.outcome, finished.detail
        ))),
        Err(error) if error.is_busy() => Err(orion::Error::Client(error)),
        Err(error) => Ok(Said::No(error.to_string())),
    }
}

/// The ring's readbacks. A readback the board does not answer reads as `?`.
fn looks(orion: &Orion, resource: &str) -> Result<Looks, orion::Error> {
    let read = |method: &str| -> Result<String, orion::Error> {
        Ok(match call(orion, resource, INDICATOR, method, "")? {
            Said::Done(text) => text,
            Said::Busy(_) | Said::No(_) => "?".to_owned(),
        })
    };
    Ok(Looks {
        layer: read("layer")?,
        pattern: read("pattern")?,
        brightness: read("brightness")?,
    })
}

/// The ring device on the board, from the resources it lists and their descriptions.
fn find_ring(orion: &Orion, session: u64) -> Result<Result<String, String>, orion::Error> {
    let listed = orion.resources(lemnos::RESOURCE_PREFIX)?;
    let mut devices = 0;
    for resource in listed {
        if resource.kind != lemnos::RESOURCE_KIND
            || !resource
                .actions
                .contains(&format!("{}.call", resource.name))
        {
            continue;
        }
        devices += 1;
        if let Ok(text) = lemnos::described(orion, session, &resource.name)?
            && is_ring(&String::from_utf8_lossy(&text))
        {
            return Ok(Ok(resource.name));
        }
    }
    Ok(Err(format!(
        "none of the board's {devices} Lemnos device(s) carries {INDICATOR} with {PIXELS}"
    )))
}

/// One try to darken the ring on the session `handle` keeps now.
pub async fn dim(handle: &Handle) -> Dim {
    let session = handle.session();
    if session == 0 {
        return Dim::NotNow("the board is not connected".to_owned());
    }
    let answered = handle
        .with_bridge(move |orion| {
            let resource = match find_ring(orion, session)? {
                Ok(resource) => resource,
                Err(why) => return Ok(Dim::NoRing(why)),
            };
            let before = looks(orion, &resource)?;
            let count = match call(orion, &resource, PIXELS, "pixel_count", "")? {
                Said::Done(text) => match text.parse::<u16>() {
                    Ok(count) => count,
                    Err(_) => return Ok(Dim::NotNow(format!("pixel_count said {text:?}"))),
                },
                Said::Busy(why) | Said::No(why) => {
                    return Ok(Dim::NotNow(format!("pixel_count: {why}")));
                }
            };
            for words in dark_frame(count)
                .iter()
                .map(String::as_str)
                .chain(std::iter::once(""))
            {
                let method = if words.is_empty() { "show" } else { "set" };
                match call(orion, &resource, PIXELS, method, words)? {
                    Said::Done(_) => {}
                    Said::Busy(why) => return Ok(Dim::Owned { before, why }),
                    Said::No(why) => return Ok(Dim::NotNow(format!("{method}: {why}"))),
                }
            }
            Ok(Dim::Dark { resource, before })
        })
        .await;
    match answered {
        Ok(dim) => dim,
        Err(SessionError::Gone(why)) => Dim::NotNow(why),
        Err(SessionError::Failed(failure)) => Dim::NotNow(failure.to_string()),
    }
}

/// Gives the application layer up on `resource` and reads what the ring shows after.
///
/// # Errors
///
/// The board's words when it did not take the release, or the session's when it is gone.
pub async fn put_back(handle: &Handle, resource: &str) -> Result<Looks, String> {
    let resource = resource.to_owned();
    let answered = handle
        .with_bridge(move |orion| {
            Ok(match call(orion, &resource, INDICATOR, "release", "")? {
                Said::Done(_) => Ok(looks(orion, &resource)?),
                Said::Busy(why) | Said::No(why) => Err(why),
            })
        })
        .await;
    match answered {
        Ok(result) => result,
        Err(SessionError::Gone(why)) => Err(why),
        Err(SessionError::Failed(failure)) => Err(failure.to_string()),
    }
}

/// Keeps the ring dark on `handle`'s board until `stop` turns true, then puts it back. Each thing it does is said
/// through `say`, one line each. A board that restarts is darkened again once it is back. While it holds the frame
/// the session keeps the board's lease ([`Handle::hold`]), so a quiet run does not lose it.
pub async fn hold_dark(
    handle: Handle,
    mut stop: tokio::sync::watch::Receiver<bool>,
    say: impl Fn(String) + Send + Sync,
) {
    let hold = handle.hold();
    // The session the ring was last settled on (dark, owned by another or absent) and the device when Atlas owns it.
    let mut settled: Option<(u64, Option<String>)> = None;
    let mut waiting_said = false;
    loop {
        let session = handle.session();
        if session != 0 && settled.as_ref().map(|(on, _)| *on) != Some(session) {
            match dim(&handle).await {
                Dim::Dark { resource, before } => {
                    say(format!("LEDs dark ({resource}); before: {before}"));
                    settled = Some((session, Some(resource)));
                    waiting_said = false;
                }
                Dim::Owned { before, why } => {
                    say(format!(
                        "LEDs not darkened: another caller owns the ring's application layer ({why}); it shows {before}"
                    ));
                    settled = Some((session, None));
                }
                Dim::NoRing(why) => {
                    say(format!("LEDs: no ring to darken ({why})"));
                    settled = Some((session, None));
                }
                Dim::NotNow(why) if !waiting_said => {
                    say(format!("LEDs: not darkened yet ({why}); trying again"));
                    waiting_said = true;
                }
                Dim::NotNow(_) => {}
            }
        }
        if *stop.borrow() {
            break;
        }
        tokio::select! {
            _ = stop.changed() => {}
            () = tokio::time::sleep(LOOK_EVERY) => {}
        }
    }
    match settled {
        Some((on, Some(resource))) if handle.session() == on => {
            match put_back(&handle, &resource).await {
                Ok(after) => say(format!("LEDs put back; now: {after}")),
                Err(why) => say(format!(
                    "LEDs: the release was not taken ({why}); the board puts the ring back when this session ends"
                )),
            }
        }
        Some((_, Some(_))) => say(
            "LEDs: the session that drew the dark frame ended; the board put the ring back with it"
                .to_owned(),
        ),
        _ => {}
    }
    drop(hold);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dark_frame_is_split_at_fourteen_leds() {
        assert_eq!(dark_frame(0), Vec::<String>::new());
        assert_eq!(dark_frame(1), ["0 00000000"]);
        let frame = dark_frame(16);
        assert_eq!(frame.len(), 2);
        assert_eq!(frame[0], format!("0 {}", "0".repeat(8 * 14)));
        assert_eq!(frame[1], format!("14 {}", "0".repeat(8 * 2)));
        assert_eq!(dark_frame(28).len(), 2);
        assert_eq!(dark_frame(29).last().unwrap(), "28 00000000");
    }

    #[test]
    fn the_ring_is_the_device_with_both_contracts() {
        let lights = "describe 1\ncontract index=0 tag=\"indicator/1\" methods=11\ncontract index=1 tag=\"self-test/1\" methods=1\ncontract index=2 tag=\"pixels/1\" methods=3\n";
        let strip = "describe 1\ncontract index=0 tag=\"pixels/1\" methods=3\n";
        assert!(is_ring(lights));
        assert!(!is_ring(strip));
    }
}
