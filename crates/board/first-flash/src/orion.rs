//! The Orion side: a flasher node's session as a [`FlasherBoard`], and the [`Flasher`] that finds the node.

use std::sync::Arc;

use async_trait::async_trait;
use atlas_actions::{Action, ActionError, BoardActions, Reported, any_answer};
use atlas_files::{PushError, PushKind, PushSource, Stage};
use atlas_flash_flow::{FirstFlash, Flasher, Say, StepError, Target};
use atlas_jobs::Jobs;
use atlas_session::{Backoff, Handle, Presence};
use orion::node::Node;

use crate::bridge::{BridgeFlash, Bytes, CallError, FlasherBoard};

/// Orion's word in `hello.state` for a board in its flasher image.
pub const FLASHER_STATE: &str = "flasher";
/// The hello fact that names the board (Lemnos's identity, `system.identity/1`).
pub const SERIAL_FACT: &str = "serial";
/// The hello fact that says which kind of board it is: the board file's `[board] id`, which an image names too
/// (Lemnos `docs/identity.md`).
pub const FAMILY_FACT: &str = "family";
/// Orion's field type number for text.
const TEXT: u8 = 4;

/// A flasher node through its Orion session: file pushes as `atlas-files` jobs, calls through the bridge.
#[derive(Clone, Debug)]
pub struct OrionBoard {
    handle: Handle,
    kind: Arc<PushKind>,
    jobs: Jobs,
}

impl OrionBoard {
    /// The node `handle` keeps a session with. `kind` is the push kind registered with `jobs`.
    #[must_use]
    pub const fn new(handle: Handle, kind: Arc<PushKind>, jobs: Jobs) -> Self {
        Self { handle, kind, jobs }
    }
}

/// Cancels a push that is dropped before it ended: a flow cancelled mid-write leaves nothing running.
struct Running(Option<atlas_files::Push>);

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(push) = self.0.take() {
            push.cancel();
        }
    }
}

fn action(name: String, job: bool) -> Action {
    Action {
        name,
        label: Reported::NotReported,
        description: Reported::NotReported,
        args: Reported::NotReported,
        long_running: Reported::Known(job),
    }
}

/// Sorts an action error into what the write does next.
fn sort(error: ActionError) -> CallError {
    let words = error.to_string();
    match error {
        ActionError::NotConnected(_) | ActionError::NotYet(_) => CallError::NotSent(words),
        ActionError::StartInDoubt { .. }
        | ActionError::Lost { .. }
        | ActionError::NotAnswering(_)
        | ActionError::HoldLapsed { .. }
        | ActionError::Unknown { .. }
        | ActionError::NotFinished { .. }
        | ActionError::Unconfirmed { .. } => CallError::Lost(words),
        ActionError::Failed(_) => CallError::Ended(words),
        _ => CallError::Refused(words),
    }
}

/// Reads the bridge's progress message for a job, `"<done> of <total>"`.
fn bytes_of(message: &str) -> Option<(u64, u64)> {
    let (done, total) = message.split_once(" of ")?;
    Some((done.trim().parse().ok()?, total.trim().parse().ok()?))
}

#[async_trait]
impl FlasherBoard for OrionBoard {
    async fn push(
        &self,
        destination: &str,
        source: Box<dyn PushSource>,
        progress: &Bytes<'_>,
        say: &Say<'_>,
    ) -> Result<String, StepError> {
        let push = atlas_files::submit(&self.kind, &self.jobs, &self.handle, destination, source)
            .await
            .map_err(|error| match error {
                PushError::Destination(_) | PushError::Source(_) | PushError::Job(_) => {
                    StepError::Refused(error.to_string())
                }
            })?;
        let mut changes = push.watch();
        let mut running = Running(Some(push));
        // The log gets a line when the board goes quiet and when it has the whole file, not one every 5 s.
        let mut told = None;
        loop {
            let now = changes.borrow_and_update().clone();
            progress(now.sent, now.total);
            let quiet = now.stalled.map(|_| now.sent >= now.total);
            if quiet != told {
                if let Some(line) = now.stall_line() {
                    say(line);
                }
                told = quiet;
            }
            match now.stage {
                Stage::Committed => {
                    // Taken out, so the guard does not cancel a push that ended.
                    let answer = running.0.take().and_then(|push| push.answer());
                    return Ok(answer.unwrap_or_default());
                }
                // A push waits through a lost session by itself; it fails only for good.
                Stage::Failed { reason } => return Err(StepError::Refused(reason)),
                Stage::Cancelled => return Err(StepError::Cancelled),
                Stage::Queued
                | Stage::Sending
                | Stage::Resending { .. }
                | Stage::WaitingForBoard { .. } => {}
            }
            if changes.changed().await.is_err() {
                return Err(StepError::Again(
                    "the push's progress ended without an outcome".to_owned(),
                ));
            }
        }
    }

    async fn call(
        &self,
        name: &str,
        words: &[&str],
        job: bool,
        progress: &Bytes<'_>,
    ) -> Result<Vec<u8>, CallError> {
        let actions = BoardActions::new(self.handle.clone());
        let call = action(name.to_owned(), job);
        let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        if !job {
            return actions
                .run(&call, &words)
                .await
                .map(|done| done.output)
                .map_err(sort);
        }
        let issued = actions.start(&call, &words).await.map_err(sort)?;
        // A lost session leaves the job running on the board: follow it again, never giving up, with the capped
        // backoff.
        let mut backoff = Backoff::default();
        loop {
            match actions
                .follow(&issued, any_answer, |seen| {
                    if let Some((done, total)) = bytes_of(&seen.message) {
                        progress(done, total);
                    }
                })
                .await
            {
                Ok(followed) => return Ok(followed.into_done().output),
                Err(ActionError::Lost { .. }) => tokio::time::sleep(backoff.next_delay()).await,
                Err(error) => return Err(sort(error)),
            }
        }
    }
}

/// Where the node that may be the target's flasher is reached. The way to a node on a board's USB gadget is
/// Orion's, so this is a seam: the caller gives the session.
#[async_trait]
pub trait Reach: Send + Sync {
    /// The session to the node that may be `target`'s flasher. `Err(Again)` while there is none to try.
    async fn reach(&self, target: &Target, say: &Say<'_>) -> Result<Handle, StepError>;
}

/// Finds the flasher over Orion: the node [`Reach`] gives, once its hello says it is the flasher of the target.
#[derive(Debug)]
pub struct OrionFlasher<R> {
    reach: R,
    kind: Arc<PushKind>,
    jobs: Jobs,
}

impl<R: Reach> OrionFlasher<R> {
    /// The flasher reached through `reach`. `kind` is the push kind registered with `jobs`.
    pub const fn new(reach: R, kind: Arc<PushKind>, jobs: Jobs) -> Self {
        Self { reach, kind, jobs }
    }
}

fn fact_text<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    let fact = node.facts.iter().find(|fact| fact.name == name)?;
    (fact.ty == TEXT)
        .then(|| std::str::from_utf8(&fact.value).ok())
        .flatten()
}

/// Whether a node's reported serial matches the target's wanted serial.
///
/// Exact case-insensitive equality always matches. When the target came from a boot ROM that
/// publishes only the lower 8 hex digits of the full SoC serial (e.g. `b00a37bc`), the running
/// flasher's full device-tree serial (e.g. `0708c973b00a37bc`) matches if it is hex and ends with
/// those 8 digits — the same 8 digits `serial-hash-v1` hashes for the address.
fn serial_matches(reported: &str, wanted: &str) -> bool {
    if reported.eq_ignore_ascii_case(wanted) {
        return true;
    }
    wanted.len() == 8
        && reported.len() > 8
        && wanted.bytes().all(|b| b.is_ascii_hexdigit())
        && reported.bytes().all(|b| b.is_ascii_hexdigit())
        && reported[reported.len() - 8..].eq_ignore_ascii_case(wanted)
}

/// Whether a node's hello makes it `target`'s flasher. Another board, or a flasher for another kind of board than the
/// image's, is refused (it does not change by waiting); a node not yet in the flasher state, or one that has not said
/// its kind, is waited for. So nothing is sent to a flasher that has not said the image is for it.
///
/// # Errors
///
/// [`StepError::Refused`] for another board, [`StepError::Again`] for one not yet the flasher.
pub fn is_flasher_of(
    state: Option<&str>,
    serial: Option<&str>,
    family: Option<&str>,
    target: &Target,
) -> Result<(), StepError> {
    let wanted = target
        .key
        .split_once(':')
        .map_or(target.key.as_str(), |(_, serial)| serial);
    match serial {
        Some(serial) if !serial_matches(serial, wanted) => {
            return Err(StepError::Refused(format!(
                "the flasher that answers is board {serial}, not {wanted}"
            )));
        }
        Some(_) => {}
        None => {
            return Err(StepError::Again(
                "the node has not said which board it is yet".to_owned(),
            ));
        }
    }
    match state {
        Some(FLASHER_STATE) => {}
        Some(other) => {
            return Err(StepError::Again(format!(
                "board {wanted}'s node is {other}, not the flasher yet"
            )));
        }
        None => {
            return Err(StepError::Again(format!(
                "board {wanted}'s node does not say its state; a flasher says {FLASHER_STATE}"
            )));
        }
    }
    match family.map(str::trim).filter(|family| !family.is_empty()) {
        Some(family) if family == target.board => Ok(()),
        Some(family) => Err(StepError::Refused(format!(
            "the image is for {}; the flasher is a {family}'s: nothing was sent",
            target.board
        ))),
        None => Err(StepError::Again(
            "the flasher has not said which kind of board it is yet".to_owned(),
        )),
    }
}

/// `system.flash/1`'s `info`: what the flasher can write, as JSON.
// board: Lemnos b32cff0d contracts/system-flash/src/lib.rs:41 (info)
const FLASH_INFO: &str = "system.flash.info";
/// The flasher's own words, in `info`'s `reason`, while no chip of its board has answered: until one does it refuses
/// the manifest (Lemnos `docs/slots.md`, `proof`). They change by waiting; its other reasons do not.
const UNPROVEN: &str = "this hardware is not proven to be board";

/// Whether the flasher knows the hardware it runs on for its board's, from its `info`.
fn proven(info: &[u8]) -> Result<(), StepError> {
    let info: serde_json::Value = serde_json::from_slice(info).unwrap_or_default();
    match info["reason"].as_str() {
        Some(why) if why.starts_with(UNPROVEN) => Err(StepError::Again(format!(
            "the flasher waits for the board's own chips: {why}"
        ))),
        _ => Ok(()),
    }
}

#[async_trait]
impl<R: Reach> Flasher for OrionFlasher<R> {
    async fn find(&self, target: &Target, say: &Say<'_>) -> Result<Arc<dyn FirstFlash>, StepError> {
        let handle = self.reach.reach(target, say).await?;
        let node = match handle.presence() {
            Presence::Found(node) => node,
            Presence::Lost(reason) => {
                return Err(StepError::Again(format!(
                    "no flasher answers yet: {reason}"
                )));
            }
            other => {
                return Err(StepError::Again(format!(
                    "no flasher answers yet: {other:?}"
                )));
            }
        };
        is_flasher_of(
            node.state(),
            fact_text(&node, SERIAL_FACT),
            fact_text(&node, FAMILY_FACT),
            target,
        )?;
        say(format!(
            "the flasher of board {} answers as {}",
            target.key, node.name
        ));
        let board = OrionBoard::new(handle, Arc::clone(&self.kind), self.jobs.clone());
        say("Checking that the flasher recognizes the board hardware".into());
        let info = board.call(FLASH_INFO, &[], false, &|_, _| {}).await;
        match info {
            Ok(info) => proven(&info)?,
            // A flasher that cannot be asked says so itself when it is sent the image.
            Err(CallError::Refused(_) | CallError::Ended(_)) => {}
            Err(CallError::NotSent(words) | CallError::Lost(words)) => {
                return Err(StepError::Again(words));
            }
        }
        Ok(Arc::new(BridgeFlash::new(board)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> Target {
        Target {
            key: "rpi:a317bcbee5226d57".into(),
            board: "reference".into(),
            family: "rpi".into(),
            port: "3-4.2.1.4.4.2".into(),
        }
    }

    #[test]
    fn hardware_the_flasher_has_not_proven_is_waited_for() {
        let unproven = br#"{"kind":"block","size":0,"writable":false,"reason":"this hardware is not proven to be board x: none of the devices that would prove it has answered (power, imu)","state":"idle"}"#;
        std::assert_matches!(proven(unproven), Err(StepError::Again(words)) if words.contains("power, imu"));
        // Its other reasons are the write's to tell, and a flasher with nothing to prove has none.
        for info in [
            &br#"{"writable":false,"reason":"allow_first_flash is not set"}"#[..],
            br#"{"writable":true,"reason":""}"#,
            b"not JSON",
        ] {
            assert_eq!(proven(info), Ok(()));
        }
    }

    #[test]
    fn only_the_target_s_node_in_the_flasher_state_is_taken() {
        assert_eq!(
            is_flasher_of(
                Some("flasher"),
                Some("a317bcbee5226d57"),
                Some("reference"),
                &target()
            ),
            Ok(())
        );
        assert_eq!(
            is_flasher_of(
                Some("flasher"),
                Some("A317BCBEE5226D57"),
                Some("reference"),
                &target()
            ),
            Ok(())
        );
        std::assert_matches!(
            is_flasher_of(
                Some("flasher"),
                Some("0123456789abcdef"),
                Some("reference"),
                &target()
            ),
            Err(StepError::Refused(_))
        );
        for state in [Some("running"), Some("recovery"), None] {
            std::assert_matches!(
                is_flasher_of(
                    state,
                    Some("a317bcbee5226d57"),
                    Some("reference"),
                    &target()
                ),
                Err(StepError::Again(_))
            );
        }
        std::assert_matches!(
            is_flasher_of(Some("flasher"), None, Some("reference"), &target()),
            Err(StepError::Again(_))
        );
    }

    #[test]
    fn a_flasher_of_another_kind_of_board_is_refused_and_one_that_does_not_say_is_waited_for() {
        let of =
            |family| is_flasher_of(Some("flasher"), Some("a317bcbee5226d57"), family, &target());
        assert_eq!(of(Some("reference")), Ok(()));
        match of(Some("another")) {
            Err(StepError::Refused(words)) => assert!(
                words.contains("the image is for reference")
                    && words.contains("another")
                    && words.contains("nothing was sent"),
                "{words}"
            ),
            other => panic!("{other:?}"),
        }
        for missing in [None, Some(""), Some(" ")] {
            std::assert_matches!(of(missing), Err(StepError::Again(_)), "{missing:?}");
        }
    }

    #[test]
    fn boot_rom_eight_hex_serial_matches_full_soc_serial_and_refuses_others() {
        let rom_target = Target {
            key: "rpi:b00a37bc".into(),
            board: "reference".into(),
            family: "rpi".into(),
            port: "1-4.2".into(),
        };
        assert_eq!(
            is_flasher_of(
                Some("flasher"),
                Some("0708c973b00a37bc"),
                Some("reference"),
                &rom_target
            ),
            Ok(())
        );
        assert_eq!(
            is_flasher_of(
                Some("flasher"),
                Some("0708C973B00A37BC"),
                Some("reference"),
                &rom_target
            ),
            Ok(())
        );
        std::assert_matches!(
            is_flasher_of(
                Some("flasher"),
                Some("0708c973deadbeef"),
                Some("reference"),
                &rom_target
            ),
            Err(StepError::Refused(_))
        );
        // Full 16-hex target still refuses a board with a different upper half or shorter serial.
        std::assert_matches!(
            is_flasher_of(
                Some("flasher"),
                Some("00000000e5226d57"),
                Some("reference"),
                &target()
            ),
            Err(StepError::Refused(_))
        );
        std::assert_matches!(
            is_flasher_of(
                Some("flasher"),
                Some("e5226d57"),
                Some("reference"),
                &target()
            ),
            Err(StepError::Refused(_))
        );
    }

    #[test]
    fn a_job_s_bytes_are_read_from_the_bridge_s_message() {
        assert_eq!(bytes_of("4096 of 8388608"), Some((4096, 8_388_608)));
        assert_eq!(bytes_of("verifying"), None);
    }

    #[test]
    fn a_lost_answer_is_told_apart_from_one_never_sent() {
        std::assert_matches!(
            sort(ActionError::NotConnected("x".into())),
            CallError::NotSent(_)
        );
        std::assert_matches!(
            sort(ActionError::NotAnswering("x".into())),
            CallError::Lost(_)
        );
        std::assert_matches!(
            sort(ActionError::StartInDoubt {
                name: "n".into(),
                reason: "r".into()
            }),
            CallError::Lost(_)
        );
        std::assert_matches!(
            sort(ActionError::BadArguments("x".into())),
            CallError::Refused(_)
        );
    }

    #[test]
    fn a_run_that_ended_as_failed_is_told_apart_from_a_refusal() {
        use atlas_session::{Failure, FailureKind};
        let gone = Failure::new(
            FailureKind::Lemnos,
            Some(0),
            "the program that runs it went away",
        );
        std::assert_matches!(sort(ActionError::Failed(gone.clone())), CallError::Ended(_));
        std::assert_matches!(sort(ActionError::Refused(gone)), CallError::Refused(_));
    }
}
