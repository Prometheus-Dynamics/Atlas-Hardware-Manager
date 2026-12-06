//! The LED ring dark during board work (coordinator ruling, 2026-12-05, the user's: on the bench the LED ring pulls
//! a board's supply down, so every Atlas board session darkens it at its start and puts back what was there at its
//! end, also when the run fails).
//!
//! Two ways, both Lemnos's own, chosen by what the ring device describes:
//! - The ceiling (`indicator/1` `hold_ceiling`, method 12, Lemnos d4208d91 contracts/indicator/src/lib.rs:31-38 and
//!   :133-155). Atlas holds ceiling 0: no LED is sent any light, whatever layer is on top (an app's frames, a state
//!   the board shows, a locate), and the layers keep what their owners set. At the end it calls `release_ceiling`.
//!   The lowest ceiling held wins, each caller holds one, at most 8 callers (`BUSY` past that).
//! - Where the ring's Lemnos is older than method 12, the dark frame: the ring's application layer takes one owner's
//!   frames, and "one that only pauses shows a dark frame and stays the owner" (Lemnos d4208d91
//!   contracts/indicator/src/lib.rs:97-100). Atlas draws an all-dark frame and holds the layer; at the end it gives the
//!   layer up (`indicator/1` `release`). It cannot dim the layers above, and another caller's layer answers BUSY:
//!   both are said, not hidden.
//!
//! Either hold is the caller's: a session that ends without the release (the program killed, the link gone) is
//! released by the board itself, at once or after the bridge's lease (Lemnos d4208d91 service/orion/src/calls.rs:33-36).
//! The lease runs on silence only; the session's [`Handle::hold`] keeps it renewed. So the ring is put back on every
//! way out.
//!
//! The device is found by its description (the one that carries `indicator/1`); no board name is read.

use std::time::Duration;

use atlas_session::{Handle, SessionError, lemnos};
use orion::Orion;
use orion::actions::{ActionCall, Outcome};
use tokio::sync::watch;

/// The contracts the ring device carries: the indicator (layers, release, readbacks) and its frames.
pub const INDICATOR: &str = "indicator/1";
pub const PIXELS: &str = "pixels/1";

/// The most LEDs one `pixels/1` `set` carries from a local caller (the bridge is one).
// board: Lemnos d4208d91 contracts/pixels/src/lib.rs:15 (MAX_LOCAL_LEDS, (64 - 2 - 4) / 4).
pub const MAX_SET_LEDS: usize = 14;

/// Lemnos's BUSY status as the bridge ends a run with it: `Rejected`, code 16.
// board: Lemnos d4208d91 engine/abi/src/status.rs:27 (BUSY = -16) and service/orion/src/calls.rs:276-302 (REFUSED).
pub const BUSY_STATUS: u32 = 16;

/// How often the holder looks whether its session is still the one that drew the dark frame. A board that restarted
/// (a slot's trial, the check's settings item) comes back on a new session with its ring as the board left it, and
/// is darkened again on the next look.
pub const LOOK_EVERY: Duration = Duration::from_secs(2);

/// The ceiling Atlas holds: dark.
pub const DARK_CEILING: u8 = 0;

/// The method that tells a ring with the ceiling from an older one.
// board: Lemnos d4208d91 contracts/indicator/src/lib.rs:133-139 (hold_ceiling, method 12, `#[added]`).
pub const HOLD_CEILING: &str = "hold_ceiling";

/// What the ring showed, from its readbacks (`layer`, `pattern`, `brightness`, and on a ring with the ceiling
/// `ceiling` and `ceiling_holder`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Looks {
    pub layer: String,
    pub pattern: String,
    pub brightness: String,
    /// `None` on a ring older than the ceiling.
    pub ceiling: Option<(String, String)>,
}

impl std::fmt::Display for Looks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "layer {}, pattern {:?}, brightness {}",
            self.layer, self.pattern, self.brightness
        )?;
        if let Some((level, holder)) = &self.ceiling {
            write!(f, ", ceiling {level} (holder {holder})")?;
        }
        Ok(())
    }
}

/// How Atlas keeps the ring dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Ceiling 0 held over every layer.
    Ceiling,
    /// A dark frame on the application layer (a ring older than the ceiling).
    Frame,
}

/// How one try to darken the ring ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dim {
    /// The ring is dark on device `resource`, held the `way` said; `before` is what it showed, `now` its readbacks
    /// with the hold in force.
    Dark {
        resource: String,
        way: Way,
        before: Looks,
        now: Looks,
    },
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

/// Whether a describe text carries both ring contracts (what the dark frame needs).
#[must_use]
pub fn is_ring(described: &str) -> bool {
    let tags = lemnos::tags(described);
    [INDICATOR, PIXELS]
        .iter()
        .all(|contract| tags.iter().any(|tag| tag == contract))
}

/// Whether a describe text carries the indicator (what the ceiling needs).
#[must_use]
pub fn is_indicator(described: &str) -> bool {
    lemnos::tags(described).iter().any(|tag| tag == INDICATOR)
}

/// Whether the indicator a describe text gives offers the ceiling ([`HOLD_CEILING`]).
#[must_use]
pub fn has_ceiling(resource: &str, described: &str) -> bool {
    lemnos::described_methods(resource, described)
        .iter()
        .any(|offered| offered.contract == INDICATOR && offered.method == HOLD_CEILING)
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

/// The ring's readbacks, `ceiling` and `ceiling_holder` too when `way` is the ceiling. A readback the board does not
/// answer reads as `?`.
fn looks(orion: &Orion, resource: &str, way: Way) -> Result<Looks, orion::Error> {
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
        ceiling: match way {
            Way::Ceiling => Some((read("ceiling")?, read("ceiling_holder")?)),
            Way::Frame => None,
        },
    })
}

/// Whether readbacks show Atlas's ceiling in force: level 0, held by a caller (not the board's own).
#[must_use]
pub fn ceiling_in_force(now: &Looks) -> bool {
    now.ceiling.as_ref().is_some_and(|(level, holder)| {
        level.parse::<u8>() == Ok(DARK_CEILING) && holder.starts_with("caller ")
    })
}

/// The ring device on the board and the way it is kept dark: the first device whose description carries
/// `indicator/1` with the ceiling, else the first that carries `indicator/1` with `pixels/1`.
fn find_ring(orion: &Orion, session: u64) -> Result<Result<(String, Way), String>, orion::Error> {
    let listed = orion.resources(lemnos::RESOURCE_PREFIX)?;
    let mut devices = 0;
    let mut frame = None;
    for resource in listed {
        if resource.kind != lemnos::RESOURCE_KIND
            || !resource
                .actions
                .contains(&format!("{}.call", resource.name))
        {
            continue;
        }
        devices += 1;
        let Ok(text) = lemnos::described(orion, session, &resource.name)? else {
            continue;
        };
        let text = String::from_utf8_lossy(&text);
        if is_indicator(&text) && has_ceiling(&resource.name, &text) {
            return Ok(Ok((resource.name, Way::Ceiling)));
        }
        if frame.is_none() && is_ring(&text) {
            frame = Some(resource.name);
        }
    }
    Ok(frame.map(|resource| (resource, Way::Frame)).ok_or_else(|| {
        format!(
            "none of the board's {devices} Lemnos device(s) carries {INDICATOR} with {HOLD_CEILING} or with {PIXELS}"
        )
    }))
}

/// One try to darken the ring on the session `handle` keeps now.
pub async fn dim(handle: &Handle) -> Dim {
    let session = handle.session();
    if session == 0 {
        return Dim::NotNow("the board is not connected".to_owned());
    }
    let answered = handle
        .with_bridge(move |orion| {
            let (resource, way) = match find_ring(orion, session)? {
                Ok(found) => found,
                Err(why) => return Ok(Dim::NoRing(why)),
            };
            let before = looks(orion, &resource, way)?;
            if way == Way::Ceiling {
                let level = DARK_CEILING.to_string();
                return Ok(
                    match call(orion, &resource, INDICATOR, HOLD_CEILING, &level)? {
                        Said::Done(_) => {
                            let now = looks(orion, &resource, way)?;
                            if ceiling_in_force(&now) {
                                Dim::Dark {
                                    resource,
                                    way,
                                    before,
                                    now,
                                }
                            } else {
                                Dim::NotNow(format!(
                                    "held ceiling {level}, but the ring reads {now}"
                                ))
                            }
                        }
                        Said::Busy(why) => Dim::Owned {
                            before,
                            why: format!("{HOLD_CEILING}: every caller place is taken ({why})"),
                        },
                        Said::No(why) => Dim::NotNow(format!("{HOLD_CEILING}: {why}")),
                    },
                );
            }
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
            let now = looks(orion, &resource, way)?;
            Ok(Dim::Dark {
                resource,
                way,
                before,
                now,
            })
        })
        .await;
    match answered {
        Ok(dim) => dim,
        Err(SessionError::Gone(why)) => Dim::NotNow(why),
        Err(SessionError::Failed(failure)) => Dim::NotNow(failure.to_string()),
    }
}

/// Gives Atlas's hold up on `resource` (`release_ceiling`, or `release` of the application layer) and reads what the
/// ring shows after.
///
/// # Errors
///
/// The board's words when it did not take the release, or the session's when it is gone.
pub async fn put_back(handle: &Handle, resource: &str, way: Way) -> Result<Looks, String> {
    let resource = resource.to_owned();
    let method = match way {
        Way::Ceiling => "release_ceiling",
        Way::Frame => "release",
    };
    let answered = handle
        .with_bridge(move |orion| {
            Ok(match call(orion, &resource, INDICATOR, method, "")? {
                Said::Done(_) => Ok(looks(orion, &resource, way)?),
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
/// through `say`, one line each. `settled` turns true once the first try ended (dark, or said why not), so a caller
/// holds first and then sends. A board that restarts is darkened again once it is back. While it holds, the session
/// keeps the board's lease ([`Handle::hold`]), so a quiet run does not lose the hold.
pub async fn hold_dark(
    handle: Handle,
    mut stop: watch::Receiver<bool>,
    settled_tx: watch::Sender<bool>,
    say: impl Fn(String) + Send + Sync,
) {
    let hold = handle.hold();
    // The session the ring was last settled on (dark, owned by another or absent) and the device and way when Atlas
    // holds it.
    let mut settled: Option<(u64, Option<(String, Way)>)> = None;
    let mut waiting_said = false;
    loop {
        let session = handle.session();
        if session != 0 && settled.as_ref().map(|(on, _)| *on) != Some(session) {
            match dim(&handle).await {
                Dim::Dark {
                    resource,
                    way,
                    before,
                    now,
                } => {
                    let how = match way {
                        Way::Ceiling => format!("ceiling {DARK_CEILING} held on {resource}"),
                        Way::Frame => {
                            format!("dark frame on {resource}: its Lemnos has no {HOLD_CEILING}")
                        }
                    };
                    say(format!("LEDs dark ({how}); now: {now}; before: {before}"));
                    settled = Some((session, Some((resource, way))));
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
            if settled.is_some() {
                settled_tx.send_replace(true);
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
        Some((on, Some((resource, way)))) if handle.session() == on => {
            match put_back(&handle, &resource, way).await {
                Ok(after) => say(format!("LEDs put back; now: {after}")),
                Err(why) => say(format!(
                    "LEDs: the release was not taken ({why}); the board puts the ring back when this session ends"
                )),
            }
        }
        Some((_, Some(_))) => say(
            "LEDs: the session that held the ring dark ended; the board put the ring back with it"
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

    // The describe records as Lemnos d4208d91 engine/core/src/describe.rs:247-307 writes them.
    const OLD_RING: &str = "describe 1\ncontract index=0 tag=\"indicator/1\" kind=\"output\" hash=0x1 methods=11\nmethod contract=0 id=1 name=\"set\" params=\"state:u8\" returns=\"\" out_buffer=0 job=0\nmethod contract=0 id=5 name=\"release\" params=\"\" returns=\"\" out_buffer=0 job=0\ncontract index=1 tag=\"pixels/1\" kind=\"output\" hash=0x2 methods=3\n";
    const CEILING_RING: &str = "describe 1\ncontract index=0 tag=\"indicator/1\" kind=\"output\" hash=0x3 methods=15\nmethod contract=0 id=12 name=\"hold_ceiling\" params=\"level:u8\" returns=\"\" out_buffer=0 job=0\nmethod contract=0 id=13 name=\"release_ceiling\" params=\"\" returns=\"\" out_buffer=0 job=0\n";

    #[test]
    fn the_ceiling_is_chosen_only_where_the_indicator_offers_it() {
        assert!(has_ceiling("lemnos.lights", CEILING_RING));
        assert!(is_indicator(CEILING_RING));
        assert!(!has_ceiling("lemnos.lights", OLD_RING));
        assert!(is_ring(OLD_RING));
        // A `hold_ceiling` of another contract is not the indicator's.
        let other = "describe 1\ncontract index=0 tag=\"pixels/1\" kind=\"output\" hash=0x2 methods=4\nmethod contract=0 id=12 name=\"hold_ceiling\" params=\"level:u8\" returns=\"\" out_buffer=0 job=0\n";
        assert!(!has_ceiling("lemnos.strip", other));
    }

    #[test]
    fn the_ceiling_is_in_force_at_zero_held_by_a_caller() {
        let reads = |level: &str, holder: &str| Looks {
            ceiling: Some((level.to_owned(), holder.to_owned())),
            ..Looks::default()
        };
        assert!(ceiling_in_force(&reads("0", "caller 3")));
        assert!(!ceiling_in_force(&reads("32", "board")));
        assert!(!ceiling_in_force(&reads("0", "board")));
        assert!(!ceiling_in_force(&reads("?", "?")));
        assert!(!ceiling_in_force(&Looks::default()));
        assert_eq!(
            reads("0", "caller 3").to_string(),
            "layer , pattern \"\", brightness , ceiling 0 (holder caller 3)"
        );
    }
}
