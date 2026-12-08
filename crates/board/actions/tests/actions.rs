//! The board's actions against the simulated node: listed from the board, run directly and as
//! jobs, refused with the board's reason, cancelled and confirmed, followed after a lost session,
//! and never started twice.
//!
//! The waits are on conditions with one generous deadline; no test asserts a fixed delay.

#![cfg(target_os = "linux")]

use std::path::Path;
use std::str::FromStr;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use atlas_actions::{
    Action, ActionError, ActionJobs, ArgKind, BoardActions, CancelState, Catalog,
    LEASE_ENDED_PREFIX, Progress, Reported, Route,
};
use atlas_jobs::{Backoff, DeviceHolds, Events, JobId, JobStatus, JobTiming};
use atlas_session::{Clock, Handle, Lease, Pause, Presence, Sessions};
use atlas_sim_node::names::{REBOOT, SLOTS_INFO, SLOTS_PIN, SLOTS_SET_KEEP};
use atlas_sim_node::script::Behaviour;
use atlas_sim_node::{DEADLINE, Hello, Kind, Mode, SimNode};
use atlas_types::DeviceKey;
use orion::Address;
use tokio::sync::oneshot;
use tokio::time;

const FAMILY: &str = "test-family";
const SERIAL: &str = "0123abcd";

/// The method the long-run tests start detached and follow: `system.slots/1`'s `info`. It takes no
/// words and changes nothing, so a test can stall it, cancel it and run it again. (Atlas's name for a
/// method and the sim's are the same text.)
const FOLLOWED: &str = SLOTS_INFO;
/// The method the short-call tests run: `system.slots/1`'s `pin`, which the board describes with two
/// typed arguments (`id:text pinned:bool`).
const TYPED: &str = SLOTS_PIN;
/// Words that fit [`TYPED`] on the node's first slot.
const TYPED_WORDS: &str = "slot-1 true";

/// The monitor's wait between tries: 10 ms, not the real delay (the failure rule's delays are
/// tested on their own). Only yielding spun the monitor while the node was gone.
#[derive(Debug)]
struct NoPause;

impl Pause for NoPause {
    fn pause(&self, _delay: Duration, _stop: &AtomicBool) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// A node's directory, short whatever the name: its Unix socket must fit `SUN_LEN`.
fn scratch(name: &str) -> atlas_sim_node::socket::NodeDir {
    atlas_sim_node::socket::node_dir(name).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn lemnos_kind() -> Kind {
    Kind::WithLemnos(Hello {
        family: FAMILY.into(),
        serial: SERIAL.into(),
        mode: Mode::Running,
        model: "test-model".into(),
        ..Hello::default()
    })
}

fn start(dir: &Path, kind: &Kind) -> SimNode {
    let _ = std::fs::remove_dir_all(dir);
    SimNode::start_with(dir, kind, None).expect("the simulated node starts")
}

fn address(node: &SimNode) -> Address {
    Address::from_str(&format!("orion+tcp://127.0.0.1:{}", node.network().port())).unwrap()
}

fn device() -> DeviceKey {
    DeviceKey::board(FAMILY, SERIAL).expect("a board key")
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// Runs `check` until it holds. The deadline is the sim's own, and it only matters when a run is
/// truly stuck.
async fn until(what: &str, mut check: impl FnMut() -> bool) {
    time::timeout(DEADLINE, async {
        while !check() {
            time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
}

/// Waits until the handle's monitor reports the node connected.
async fn connected(handle: &Handle) {
    let mut presence = handle.watch();
    time::timeout(
        DEADLINE,
        presence.wait_for(|presence| matches!(presence, Presence::Found(_))),
    )
    .await
    .expect("the node is connected")
    .expect("the monitor is running");
}

/// Waits until the handle's monitor reports the node lost.
async fn lost(handle: &Handle) {
    let mut presence = handle.watch();
    time::timeout(
        DEADLINE,
        presence.wait_for(|presence| matches!(presence, Presence::Lost(_))),
    )
    .await
    .expect("the node is reported lost")
    .expect("the monitor is running");
}

/// A test's board: a simulated node, the session registry, and the board's actions through it.
struct Rig {
    node: SimNode,
    sessions: Arc<Sessions>,
    address: Address,
    board: BoardActions,
    /// The node's directory: kept as long as the rig, removed after the node.
    _dir: atlas_sim_node::socket::NodeDir,
}

impl Rig {
    async fn start(name: &str, kind: &Kind) -> Self {
        let dir = scratch(name);
        let node = start(&dir.join("node"), kind);
        let sessions = Arc::new(Sessions::new(Arc::new(NoPause)));
        let address = address(&node);
        let handle = sessions.handle(&address).expect("the node is on");
        connected(&handle).await;
        Self {
            node,
            sessions,
            address,
            board: BoardActions::new(handle),
            _dir: dir,
        }
    }

    async fn catalog(&self) -> Catalog {
        self.board
            .catalog()
            .await
            .expect("the board lists its actions")
    }
}

/// The job store for `name`, in a directory the caller keeps for as long as the store is used.
async fn jobs(
    name: &str,
    sessions: Arc<Sessions>,
) -> (ActionJobs, atlas_sim_node::socket::NodeDir) {
    let dir = scratch(name);
    let jobs_dir = dir.join("jobs");
    let _ = std::fs::remove_dir_all(&jobs_dir);
    let jobs = ActionJobs::open(
        jobs_dir.join("jobs.json"),
        sessions,
        Events::new(64),
        JobTiming {
            step_timeout: DEADLINE,
            backoff: Backoff {
                first: Duration::from_millis(10),
                cap: Duration::from_millis(50),
            },
        },
        DeviceHolds::new(),
    )
    .await
    .expect("the job list opens");
    (jobs, dir)
}

fn status(jobs: &ActionJobs, id: JobId) -> JobStatus {
    jobs.jobs()
        .get(id)
        .expect("the job is listed")
        .status
        .clone()
}

async fn wait_status(jobs: &ActionJobs, id: JobId, what: &str, ready: impl Fn(&JobStatus) -> bool) {
    until(what, || ready(&status(jobs, id))).await;
}

/// Words for an action built from its description alone: one sample per declared argument.
fn sample_words(action: &Action) -> Vec<String> {
    match &action.args {
        Reported::NotReported => Vec::new(),
        Reported::Known(args) => args
            .iter()
            .map(|arg| match arg.kind {
                ArgKind::Int => "3".to_owned(),
                ArgKind::Float => "1.5".to_owned(),
                ArgKind::Bool => "on".to_owned(),
                ArgKind::Text | ArgKind::Other(_) => "label".to_owned(),
            })
            .collect(),
    }
}

fn named<'a>(catalog: &'a Catalog, name: &str) -> &'a Action {
    catalog
        .get(name)
        .unwrap_or_else(|| panic!("the board lists {name}"))
}

/// The list is what the board says it offers: the methods its devices describe, under the devices
/// whose resource lists a `call`. It is read with no action of the board's own.
#[tokio::test]
async fn the_catalog_is_what_the_devices_describe_and_marks_the_rest_not_reported() {
    let rig = Rig::start("catalog", &lemnos_kind()).await;
    let catalog = rig.catalog().await;

    let names: Vec<&str> = catalog
        .actions()
        .iter()
        .map(|action| action.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "system.reboot.reboot",
            // The way back into USB boot, method 2 of system.reboot (Lemnos c2950b2a), published by the simulated
            // node since the usb-boot command (f1043ba9).
            "system.reboot.reboot_to",
            "system.slots.list",
            "system.slots.set_default",
            "system.slots.trial",
            "system.slots.confirm",
            "system.slots.remove",
            "system.slots.pin",
            "system.slots.set_keep",
            "system.slots.accept",
            "system.slots.install_file",
            "system.slots.boots",
            "system.slots.info",
        ],
        "every method of the restart and slot devices, in the resource list's order, and nothing a board does not publish"
    );
    // No list was asked of the node: nothing named `actions.list` was run.
    assert_eq!(rig.node.runs_started("actions.list"), 0);

    // The restart is a short call with no arguments. The device names no action for it, so its label
    // is not reported: the gap is shown, not filled in.
    let reboot = named(&catalog, REBOOT);
    assert_eq!(reboot.label, Reported::NotReported);
    assert_eq!(reboot.args, Reported::Known(Vec::new()));
    assert_eq!(reboot.long_running, Reported::Known(false));
    assert_eq!(reboot.route(), Route::Direct);

    // Typed arguments come from the method's parameters and their shapes.
    let pin = named(&catalog, TYPED);
    let args = pin.args.known().expect("pin gives its arguments");
    assert_eq!(
        args.iter()
            .map(|arg| (arg.name.as_str(), arg.kind.clone()))
            .collect::<Vec<_>>(),
        [("id", ArgKind::Text), ("pinned", ArgKind::Bool)]
    );
    assert_eq!(pin.route(), Route::Direct);

    // The board says the install is a long job.
    let install = named(&catalog, "system.slots.install_file");
    assert_eq!(install.long_running, Reported::Known(true));
    assert_eq!(install.route(), Route::Job);
}

/// The list costs one describe per device per session: a second read asks no device again.
#[tokio::test]
async fn a_second_read_of_the_catalog_asks_no_device_again() {
    let rig = Rig::start("catalog-cached", &lemnos_kind()).await;
    let first = rig.catalog().await;
    let before = rig.node.bridge_calls_started();
    let second = rig.catalog().await;
    assert_eq!(first, second);
    assert_eq!(
        rig.node.bridge_calls_started(),
        before,
        "the descriptions are the session's kept ones"
    );
}

/// A board whose only off device is off, and whose slots are gone, says the contract is not there: the
/// off device is an answer ("it offers nothing now"), so the answer is complete.
#[tokio::test]
async fn a_board_with_an_off_device_and_no_slots_says_there_is_no_such_contract() {
    let rig = Rig::start("off-no-slots", &lemnos_kind()).await;
    assert!(rig.catalog().await.get("system.slots.list").is_some());
    rig.node.remove_device("slots");
    let mut catalog = rig.catalog().await;
    let until_gone = Instant::now() + DEADLINE;
    while catalog.get("system.slots.list").is_some() {
        assert!(Instant::now() < until_gone, "the slots stayed listed");
        time::sleep(Duration::from_millis(20)).await;
        catalog = rig.catalog().await;
    }
    let error = rig
        .board
        .run(&lemnos_action("system.slots.list"), &[])
        .await
        .expect_err("no slots, nothing sent");
    assert_eq!(error.to_string(), "this board has no system.slots/1");
    assert_eq!(
        rig.node.runs_started("system.slots.list"),
        0,
        "nothing was sent"
    );
}

/// A board with no restart device does not list the restart, and a run of it sends nothing.
#[tokio::test]
async fn a_board_without_a_restart_device_does_not_offer_the_restart() {
    let rig = Rig::start("no-reboot", &lemnos_kind()).await;
    assert!(rig.catalog().await.get(REBOOT).is_some());
    rig.node.remove_device("reboot");
    let mut catalog = rig.catalog().await;
    let until_gone = Instant::now() + DEADLINE;
    while catalog.get(REBOOT).is_some() {
        assert!(Instant::now() < until_gone, "the restart stayed listed");
        time::sleep(Duration::from_millis(20)).await;
        catalog = rig.catalog().await;
    }
    assert!(
        catalog.get("system.slots.list").is_some(),
        "the other devices' methods stay"
    );
    let error = rig
        .board
        .run(&lemnos_action(REBOOT), &[])
        .await
        .expect_err("no device carries the restart");
    assert_eq!(error.to_string(), "this board has no system.reboot/1");
}

#[tokio::test]
async fn an_action_the_code_has_never_heard_of_runs_from_its_description() {
    let rig = Rig::start("described", &lemnos_kind()).await;
    let catalog = rig.catalog().await;

    // Pick by what the board says, not by name: no label, and one whole-number argument.
    let described = catalog
        .actions()
        .iter()
        .find(|action| {
            action.label == Reported::NotReported
                && action
                    .args
                    .known()
                    .is_some_and(|args| args.len() == 1 && args[0].kind == ArgKind::Int)
                && action.route() == Route::Direct
                && action.name != "system.slots.accept"
        })
        .expect("the board describes an action from its arguments alone");
    assert_eq!(described.name, SLOTS_SET_KEEP);
    let argv = sample_words(described);
    assert_eq!(argv, ["3"], "the words follow the declared types");

    rig.board
        .run(described, &argv)
        .await
        .expect("the action runs");
    assert_eq!(rig.node.model().slots.keep, 3, "the board took the word");
}

#[tokio::test]
async fn a_refusal_comes_back_with_the_boards_reason_for_a_call_and_for_a_job() {
    let rig = Rig::start("refusal", &lemnos_kind()).await;
    let catalog = rig.catalog().await;
    let (jobs, _jobs_dir) = jobs("refusal", rig.sessions.clone()).await;

    let reason = "no pins while the board is in maintenance";
    rig.node
        .script()
        .push_action(TYPED, Behaviour::Refuse(reason.into()));
    let direct = rig
        .board
        .run(named(&catalog, TYPED), &words(TYPED_WORDS))
        .await
        .unwrap_err();
    assert_eq!(direct, ActionError::Refused(reason.into()));
    assert_eq!(
        direct.board_reason(),
        Some(reason),
        "the words are the board's"
    );

    let refused = "the slots cannot be read while a trial is settling";
    rig.node
        .script()
        .push_action(FOLLOWED, Behaviour::Refuse(refused.into()));
    let id = jobs
        .submit(device(), &rig.address, named(&catalog, FOLLOWED), &[])
        .await
        .expect("the job is queued");
    wait_status(
        &jobs,
        id,
        "the refused job to end",
        |status| matches!(status, JobStatus::Failed { reason } if reason == refused),
    )
    .await;
}

#[tokio::test]
async fn bad_arguments_are_refused_before_anything_is_sent() {
    let rig = Rig::start("badargs", &lemnos_kind()).await;
    let catalog = rig.catalog().await;
    let (jobs, _jobs_dir) = jobs("badargs", rig.sessions.clone()).await;
    let dry = named(&catalog, TYPED);

    // A queued refusal stands in front of the next real send. If a bad call reached the node it
    // would take it, and the next good call would then succeed.
    rig.node
        .script()
        .push_action(TYPED, Behaviour::Refuse("the first real send".into()));
    let not_a_flag = rig
        .board
        .run(dry, &words("slot-1 maybe"))
        .await
        .unwrap_err();
    assert!(
        matches!(&not_a_flag, ActionError::BadArguments(text) if text.contains("pinned")),
        "{not_a_flag}"
    );
    let missing = rig.board.run(dry, &words("slot-1")).await.unwrap_err();
    std::assert_matches!(missing, ActionError::BadArguments(_), "{missing}");
    let bad_job = jobs
        .submit(device(), &rig.address, dry, &words("slot-1 maybe"))
        .await
        .unwrap_err();
    std::assert_matches!(bad_job, ActionError::BadArguments(_), "{bad_job}");
    assert!(
        jobs.jobs().list().is_empty(),
        "a refused submit queues nothing"
    );

    let next = rig.board.run(dry, &words(TYPED_WORDS)).await.unwrap_err();
    assert_eq!(next, ActionError::Refused("the first real send".into()));
}

#[tokio::test]
async fn a_cancel_stops_the_run_on_the_board_and_the_board_confirms_it() {
    let rig = Rig::start("cancel", &lemnos_kind()).await;
    let catalog = rig.catalog().await;
    let (jobs, _jobs_dir) = jobs("cancel", rig.sessions.clone()).await;
    let long = named(&catalog, FOLLOWED);

    rig.node.script().push_action(FOLLOWED, Behaviour::Stall);
    let id = jobs
        .submit(device(), &rig.address, long, &[])
        .await
        .expect("the job is queued");
    until("the run to start and stall on the board", || {
        rig.node.stalled_runs() == 1
    })
    .await;

    assert!(jobs.cancel(id).await, "the active job is cancelled");
    wait_status(&jobs, id, "the job to end cancelled", |status| {
        matches!(status, JobStatus::Cancelled)
    })
    .await;
    assert_eq!(
        jobs.cancel_state(id),
        Some(CancelState::Confirmed),
        "the board ended the run cancelled"
    );

    // The board is free: the same action now runs to its end.
    let again = jobs
        .submit(device(), &rig.address, long, &[])
        .await
        .expect("a second job is queued");
    wait_status(&jobs, again, "the second run to finish", |status| {
        matches!(status, JobStatus::Done)
    })
    .await;
}

#[tokio::test]
async fn a_session_lost_during_a_long_action_is_followed_and_never_started_again() {
    let rig = Rig::start("lost", &lemnos_kind()).await;
    let catalog = rig.catalog().await;
    let (jobs, _jobs_dir) = jobs("lost", rig.sessions.clone()).await;
    let long = named(&catalog, FOLLOWED);

    // Two stalls queued: a second start would take the second one, so the count shows it.
    rig.node.script().push_action(FOLLOWED, Behaviour::Stall);
    rig.node.script().push_action(FOLLOWED, Behaviour::Stall);
    let id = jobs
        .submit(device(), &rig.address, long, &[])
        .await
        .expect("the job is queued");
    until("the run to start and stall", || {
        rig.node.stalled_runs() == 1
    })
    .await;

    // The session goes: the monitor is stopped, so the job cannot reach the node.
    let text = rig.address.to_string();
    rig.sessions.turn_off(&text);
    wait_status(&jobs, id, "the job to wait for the node", |status| {
        matches!(status, JobStatus::Retrying { .. })
    })
    .await;

    // The node comes back. The job re-attaches to the run the board kept (it was detached).
    rig.sessions.turn_on(&text);
    let handle = rig
        .sessions
        .handle(&rig.address)
        .expect("the node is on again");
    connected(&handle).await;

    // The run ends (the service restarts). The run was started on an earlier session, so its end is
    // not trusted as this job's outcome: the job ends as unknown, never as done or failed.
    rig.node.restart_daemon();
    wait_status(
        &jobs,
        id,
        "the job's outcome to be unknown after the reconnect",
        |status| matches!(status, JobStatus::Unknown { reason, checking: None } if reason.contains("reconnect")),
    )
    .await;
    assert_eq!(
        rig.node.stalled_runs(),
        1,
        "the run was followed; the action was not started a second time"
    );
}

#[tokio::test]
async fn a_run_started_on_an_earlier_session_is_not_cancelled_blind() {
    // The run's number is from the session it was started on. After the session goes and comes
    // back, that number may belong to another run on the board, so the cancel is not sent.
    let rig = Rig::start("cancel-guard", &lemnos_kind()).await;
    let catalog = rig.catalog().await;
    let long = named(&catalog, FOLLOWED);
    // Two stalls: the first run, and the one started on the later session.
    rig.node.script().push_action(FOLLOWED, Behaviour::Stall);
    rig.node.script().push_action(FOLLOWED, Behaviour::Stall);
    let handle = rig.sessions.handle(&rig.address).expect("the node is on");
    connected(&handle).await;
    let issued = BoardActions::new(handle)
        .start(long, &[])
        .await
        .expect("the run starts");
    until("the run to start and stall", || {
        rig.node.stalled_runs() == 1
    })
    .await;

    let text = rig.address.to_string();
    rig.sessions.turn_off(&text);
    rig.sessions.turn_on(&text);
    let handle = rig
        .sessions
        .handle(&rig.address)
        .expect("the node is on again");
    connected(&handle).await;

    let refused = BoardActions::new(handle.clone()).cancel(&issued).await;
    assert!(
        matches!(refused, Err(ActionError::Unconfirmed { .. })),
        "a cancel by a number from an earlier session is refused: {refused:?}"
    );

    // A run started on this session is cancelled: its own follow reports the cancel.
    let fresh = BoardActions::new(handle.clone())
        .start(named(&catalog, FOLLOWED), &[])
        .await
        .expect("a run starts on this session");
    until("the second run to stall", || rig.node.stalled_runs() == 2).await;
    BoardActions::new(handle.clone())
        .cancel(&fresh)
        .await
        .expect("a run started on this session is cancelled");
    let ended = BoardActions::new(handle)
        .follow(&fresh, atlas_actions::any_answer, |_| {})
        .await;
    assert!(
        matches!(ended, Err(ActionError::Cancelled(_))),
        "the run ends cancelled: {ended:?}"
    );
}

#[tokio::test]
async fn a_cancel_read_on_a_later_session_is_not_a_confirmed_cancel() {
    // The cancel is sent on the session the run was started on. The session then goes and comes
    // back before the run's end is read: the end the node gives for that number is not trusted as
    // this run's cancel, so the follow reports the outcome as unknown, never as Cancelled.
    let rig = Rig::start("cancel-confirm", &lemnos_kind()).await;
    let catalog = rig.catalog().await;
    let long = named(&catalog, FOLLOWED);
    rig.node.script().push_action(FOLLOWED, Behaviour::Stall);
    let handle = rig.sessions.handle(&rig.address).expect("the node is on");
    connected(&handle).await;
    let board = BoardActions::new(handle);
    let issued = board.start(long, &[]).await.expect("the run starts");
    until("the run to stall", || rig.node.stalled_runs() == 1).await;
    board
        .cancel(&issued)
        .await
        .expect("the cancel is sent on the session it started on");

    let text = rig.address.to_string();
    rig.sessions.turn_off(&text);
    rig.sessions.turn_on(&text);
    let handle = rig
        .sessions
        .handle(&rig.address)
        .expect("the node is on again");
    connected(&handle).await;

    let read = BoardActions::new(handle)
        .follow(&issued, atlas_actions::any_answer, |_| {})
        .await;
    assert!(
        matches!(read, Err(ActionError::Unconfirmed { .. })),
        "a cancel read on a later session is unknown, not confirmed: {read:?}"
    );
}

/// Session 1 starts run A and nobody follows it; session 2 starts run B with the same run number and
/// stalls it. Following B waits for B: Atlas follows by B's run handle (Orion C53b, in the pin since
/// d4010a45), so A's answer under the same number never comes back in B's place. (Until the pin
/// carried run handles, this test asserted the hazard: the follow returned A's answer at once.)
#[tokio::test]
async fn a_same_session_follow_never_returns_an_older_runs_answer() {
    let rig = Rig::start("attach-characterize", &lemnos_kind()).await;
    let catalog = rig.catalog().await;
    let long = named(&catalog, FOLLOWED);
    rig.node.script().push_action(FOLLOWED, Behaviour::Answer);
    let ended = rig.node.ended_runs();
    let a = rig
        .board
        .start(long, &[])
        .await
        .expect("A starts on session 1");
    // A has finished on the board and nobody has read its answer: that is the state the hazard needs.
    until("A to end on session 1", || rig.node.ended_runs() > ended).await;
    let a_call = a.call();

    let text = rig.address.to_string();
    rig.sessions.turn_off(&text);
    rig.sessions.turn_on(&text);
    let handle = rig.sessions.handle(&rig.address).expect("on again");
    connected(&handle).await;
    let board = BoardActions::new(handle);
    let catalog2 = board.catalog().await.expect("catalog on session 2");
    let long2 = named(&catalog2, FOLLOWED);
    rig.node.script().push_action(FOLLOWED, Behaviour::Stall);
    let b = board
        .start(long2, &[])
        .await
        .expect("B starts on session 2");
    until("B to stall on session 2", || rig.node.stalled_runs() == 1).await;
    assert_eq!(
        a_call,
        b.call(),
        "the two runs carry the same number, which is the hazard"
    );

    let followed = tokio::spawn({
        let board = board.clone();
        async move {
            board
                .follow(&b, atlas_actions::any_answer, |_| {})
                .await
                .map(|followed| followed.into_done().output)
        }
    });
    // B is stalled: its follow does not end, and no answer of A's ends it.
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    assert!(
        !followed.is_finished(),
        "B's follow ended while B is stalled: {:?}",
        followed.await
    );
    followed.abort();
}

#[tokio::test]
async fn a_start_whose_caller_gave_up_before_it_was_sent_is_never_sent() {
    // A queued call's wait counts from when the monitor sends it (coordinator's ruling 2026-11-29), so a
    // start queued behind a blocked monitor is not timed out in the queue: its caller gives up on it
    // (drops it), and it must not be sent later. Before that ruling the queue's time ran the call wait
    // out ("did not answer in time"); the start's fate after it is the same.
    let inflight_dir = scratch("inflight");
    let node = start(&inflight_dir.join("node"), &lemnos_kind());
    let sessions = Arc::new(Sessions::with_call_wait(
        Arc::new(NoPause),
        Duration::from_secs(1),
    ));
    let handle = sessions.handle(&address(&node)).expect("the node is on");
    connected(&handle).await;
    let board = BoardActions::new(handle.clone());
    let catalog = board.catalog().await.expect("the board lists its actions");
    let dry = named(&catalog, TYPED);

    // Hold the monitor on a call of its own, so the start queued behind it is not answered in time.
    let (release, held) = mpsc::channel::<()>();
    let (holding, is_holding) = oneshot::channel::<()>();
    let mut holding = Some(holding);
    let blocker = {
        let handle = handle.clone();
        tokio::spawn(async move {
            handle
                .with_client(move |_| -> Result<(), orion::Error> {
                    if let Some(holding) = holding.take() {
                        let _ = holding.send(());
                    }
                    let _ = held.recv();
                    Ok(())
                })
                .await
        })
    };
    is_holding
        .await
        .expect("the blocking call is on the monitor");

    // The start the node does not answer must not be sent again, and must not run later.
    node.script().push_action(
        TYPED,
        Behaviour::Refuse("the abandoned start must not run".into()),
    );
    let given_up = time::timeout(Duration::from_secs(1), board.run(dry, &words(TYPED_WORDS))).await;
    assert!(
        given_up.is_err(),
        "the caller gave up on the queued start: {given_up:?}"
    );

    release.send(()).expect("the blocking call is still there");
    let _ = blocker.await;

    // The abandoned start was never run: the queued refusal is still the next answer.
    let next = board.run(dry, &words(TYPED_WORDS)).await.unwrap_err();
    assert_eq!(
        next,
        ActionError::Refused("the abandoned start must not run".into()),
        "the timed-out start did not run later"
    );
}

#[tokio::test]
async fn a_short_action_that_runs_past_its_wait_is_asked_to_stop() {
    let rig = Rig::start("late", &lemnos_kind()).await;
    let catalog = rig.catalog().await;
    let dry = named(&catalog, TYPED);

    // A stalled run never finishes on its own: the direct call's wait runs out first.
    rig.node.script().push_action(TYPED, Behaviour::Stall);
    let late = rig.board.run(dry, &words(TYPED_WORDS)).await.unwrap_err();
    assert!(
        matches!(&late, ActionError::NotFinished { name, .. } if name == TYPED),
        "{late:?}"
    );
    assert_eq!(
        rig.node.stalled_runs(),
        1,
        "the run did stall, and was not started twice"
    );

    // The board is not wedged: the next short call runs to its end.
    let next = rig
        .board
        .run(dry, &words(TYPED_WORDS))
        .await
        .expect("the next short action runs");
    assert!(next.output.is_empty(), "a pin returns nothing");
    assert!(
        rig.node
            .model()
            .slots
            .entries
            .iter()
            .any(|slot| slot.pinned)
    );
}

#[tokio::test]
async fn a_starved_board_that_ends_a_call_timed_out_is_heard_in_its_own_words() {
    // lemnosd judges a starved call for up to 8 times its deadline (16 s at the 2 s default) and
    // ends it TIMED_OUT itself. This board takes 6 s to do so: Atlas waits for its words, with the
    // production waits (the rig's sessions are `Sessions::new`), and does not say "no answer" first.
    let rig = Rig::start("starved", &lemnos_kind()).await;
    let catalog = rig.catalog().await;
    let pin = named(&catalog, TYPED);
    let starved = Duration::from_secs(6);
    rig.node
        .script()
        .push_action(TYPED, Behaviour::Starved(starved));
    let began = Instant::now();
    let answer = rig.board.run(pin, &words(TYPED_WORDS)).await.unwrap_err();
    let waited = began.elapsed();
    match &answer {
        ActionError::Failed(failure) => {
            assert_eq!(failure.code(), Some(110), "lemnosd's TIMED_OUT: {answer:?}");
            assert!(
                failure
                    .text()
                    .contains(atlas_sim_node::script::STARVED_WORDS),
                "the board's own words: {answer:?}"
            );
        }
        other => panic!("the board's TIMED_OUT, not Atlas's own wait: {other:?}"),
    }
    assert!(
        waited >= starved,
        "the answer is the board's, at its time: {waited:?}"
    );
    assert!(
        !rig.node
            .model()
            .slots
            .entries
            .iter()
            .any(|slot| slot.pinned),
        "a call lemnosd ended TIMED_OUT did nothing"
    );
}

#[tokio::test]
async fn a_call_queued_behind_a_starved_renewal_still_hears_the_board() {
    // Production waits and lease (the rig's sessions are `Sessions::new`). A hold makes the session
    // renew the board's lease at once; this board answers that renewal past its whole wait (18 s), so
    // the monitor is busy with it. A call made meanwhile is queued behind it, then sent, and the board
    // ends it TIMED_OUT 6 s later: the caller hears the board's words, not Atlas's ceiling (20 s, which
    // counted from the queue would have run out first).
    let rig = Rig::start("queued", &lemnos_kind()).await;
    let catalog = rig.catalog().await;
    let pin = named(&catalog, TYPED);
    let handle = rig.sessions.handle(&rig.address).expect("the node is on");
    let before = rig.node.bridge_calls_started();
    rig.node
        .script()
        .push_describe(atlas_session::RENEW_WAIT + Duration::from_secs(5));
    let starved = Duration::from_secs(6);
    rig.node
        .script()
        .push_action(TYPED, Behaviour::Starved(starved));
    let hold = handle.hold();
    until("the renewal is sent", || {
        rig.node.bridge_calls_started() > before
    })
    .await;

    let began = Instant::now();
    let answer = rig.board.run(pin, &words(TYPED_WORDS)).await.unwrap_err();
    let waited = began.elapsed();
    match &answer {
        ActionError::Failed(failure) => {
            assert_eq!(failure.code(), Some(110), "lemnosd's TIMED_OUT: {answer:?}");
            assert!(
                failure
                    .text()
                    .contains(atlas_sim_node::script::STARVED_WORDS),
                "the board's own words: {answer:?}"
            );
        }
        other => panic!("the board's TIMED_OUT, not Atlas's own wait: {other:?}"),
    }
    assert!(
        waited >= starved,
        "the answer came after the board's time: {waited:?}"
    );
    drop(hold);
}

#[tokio::test]
async fn a_start_with_no_connection_sends_nothing() {
    let noconn_dir = scratch("noconn");
    let node = start(&noconn_dir.join("node"), &lemnos_kind());
    let sessions = Arc::new(Sessions::new(Arc::new(NoPause)));
    let handle = sessions.handle(&address(&node)).expect("the node is on");
    connected(&handle).await;
    let board = BoardActions::new(handle.clone());
    let catalog = board.catalog().await.expect("the board lists its actions");

    drop(node);
    lost(&handle).await;
    let error = board
        .run(named(&catalog, TYPED), &words(TYPED_WORDS))
        .await
        .unwrap_err();
    assert!(
        matches!(error, ActionError::NotConnected(_)),
        "nothing was sent, so the caller may try again: {error:?}"
    );
}

#[tokio::test]
async fn a_plain_orion_node_offers_nothing() {
    let plain_dir = scratch("plain");
    let node = start(&plain_dir.join("node"), &Kind::Plain);
    let sessions = Arc::new(Sessions::new(Arc::new(NoPause)));
    let handle = sessions.handle(&address(&node)).expect("the node is on");
    connected(&handle).await;
    let catalog = BoardActions::new(handle)
        .catalog()
        .await
        .expect("a plain node is a normal node: its list is read, and is empty");
    assert!(catalog.actions().is_empty(), "{catalog:?}");
}

/// Every device refuses its description (Lemnos is stopped on the node): the list is not read as
/// "nothing offered", it says the board did not answer, in the board's words.
#[tokio::test]
async fn a_board_whose_devices_do_not_answer_is_not_read_as_offering_nothing() {
    let rig = Rig::start("catalog-refused", &lemnos_kind()).await;
    rig.node.refuse_describe(true);
    let error = rig.board.catalog().await.unwrap_err();
    assert!(
        matches!(&error, ActionError::NotAnswering(reason) if reason.contains("does not answer describe")),
        "{error:?}"
    );
}

#[tokio::test]
async fn progress_is_reported_while_a_run_goes_and_ends_with_its_result() {
    let rig = Rig::start("progress", &lemnos_kind()).await;
    let catalog = rig.catalog().await;
    let followed = named(&catalog, FOLLOWED);

    // A hundred ticks is two seconds at the node's tick: far longer than one poll. The test asks the
    // node to take that long over this one run; no board action is slow by name.
    rig.node
        .script()
        .push_action(FOLLOWED, Behaviour::Slow(100));
    let call = rig
        .board
        .start(followed, &[])
        .await
        .expect("the run starts");
    let mut seen: Vec<Progress> = Vec::new();
    let done = rig
        .board
        .follow(&call, atlas_actions::any_answer, |progress| {
            seen.push(progress.clone());
        })
        .await
        .expect("the run ends")
        .into_done();
    assert!(String::from_utf8_lossy(&done.output).contains("last_attempt"));
    assert!(!seen.is_empty(), "the board reported progress");
    assert!(
        seen.windows(2)
            .all(|pair| pair[0].percent <= pair[1].percent),
        "progress does not go backwards: {seen:?}"
    );
    assert!(seen.iter().any(|progress| progress.percent.is_some()));
}

/// A long action whose session goes silent while its hold exists: the job reports the lapse, and the
/// board keeps the run, since a caller with a run in flight is never dropped by the lease (Lemnos
/// M39).
#[tokio::test]
async fn a_board_keeps_the_run_of_a_silent_caller_after_the_session_reports_a_lapse() {
    let lapse_dir = scratch("lapse");
    let node = start(&lapse_dir.join("node"), &lemnos_kind());
    // The session's lease is on a manual clock: the lapse is an advance of that clock, not a wait. The
    // renew is far away, so nothing renews the lease but the job's own requests.
    let clock = Clock::manual();
    let sessions = Arc::new(
        Sessions::new(Arc::new(NoPause))
            .with_lease(Lease {
                period: Duration::from_secs(60),
                renew: atlas_session::Renew::Every(Duration::from_secs(3600)),
                renew_wait: atlas_session::RENEW_WAIT,
                in_force: true,
                keep_renewing: true,
            })
            .with_clock(clock.clone()),
    );
    let address = address(&node);
    let handle = sessions.handle(&address).expect("the node is on");
    connected(&handle).await;
    let catalog = BoardActions::new(handle.clone())
        .catalog()
        .await
        .expect("the board lists its actions");
    let (jobs, _jobs_dir) = jobs("lapse", sessions.clone()).await;
    let long = named(&catalog, FOLLOWED);

    node.script().push_action(FOLLOWED, Behaviour::Stall);
    let id = jobs
        .submit(device(), &address, long, &[])
        .await
        .expect("the job is queued");
    until("the run to start and stall", || node.stalled_runs() == 1).await;

    // The session is silent past the lease with the hold on the board: the job learns of the lapse.
    clock.advance(Duration::from_secs(61));
    wait_status(&jobs, id, "the job to report the lapse", |status| {
        matches!(status, JobStatus::Retrying { error, .. } if error.contains("may have dropped the hold") && error.contains("for more than 60 seconds"))
    })
    .await;

    // The board's lease runs out, but the caller has a run in flight: the lease is not dropped, and
    // the run survives the caller's silence.
    node.lease_advance(61);
    time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        node.lease_drops(),
        0,
        "a caller with a run in flight is not dropped"
    );
    assert_eq!(
        node.stalled_runs(),
        1,
        "the run survives the caller's silence"
    );
}

#[tokio::test]
async fn the_run_survives_the_callers_silence() {
    let rig = Rig::start("lease-survives", &lemnos_kind()).await;
    let catalog = rig.catalog().await;
    let long = named(&catalog, FOLLOWED);

    // The run stalls on the board, and the caller asks for nothing more: its lease is not dropped.
    rig.node.script().push_action(FOLLOWED, Behaviour::Stall);
    let call = rig
        .board
        .start(long, &[])
        .await
        .expect("the run is started");
    until("the run to stall", || rig.node.stalled_runs() == 1).await;
    let board = rig.board.clone();
    let follow_call = call.clone();
    let following = tokio::spawn(async move {
        board
            .follow(&follow_call, atlas_actions::any_answer, |_| {})
            .await
            .map(atlas_actions::Followed::into_done)
    });

    rig.node.lease_advance(61);
    time::sleep(Duration::from_millis(100)).await;
    assert_eq!(rig.node.lease_drops(), 0, "the board kept the caller");
    assert_eq!(rig.node.stalled_runs(), 1, "the run is still on the board");

    // The caller then cancels it, and the run ends as asked.
    rig.board.cancel(&call).await.expect("the cancel is sent");
    let ended = following.await.expect("the follow finishes");
    let error = ended.expect_err("a cancelled run does not succeed");
    std::assert_matches!(error, ActionError::Cancelled(_), "{error:?}");
}

#[tokio::test]
async fn a_caller_whose_lease_lapsed_with_nothing_in_flight_is_told_its_holds_were_released() {
    let rig = Rig::start("lease-note", &lemnos_kind()).await;
    let catalog = rig.catalog().await;
    let long = named(&catalog, FOLLOWED);

    // The caller is idle past its lease: nothing of its is in flight, so the board releases its holds.
    rig.node.lease_advance(61);
    until("the board to drop the idle caller", || {
        rig.node.lease_drops() == 1
    })
    .await;

    // Its next run's reply begins with the note, and Atlas reads the note as a lapsed hold.
    rig.node.script().push_action(FOLLOWED, Behaviour::Stall);
    let call = rig
        .board
        .start(long, &[])
        .await
        .expect("the run is started");
    until("the run to stall", || rig.node.stalled_runs() == 1).await;
    let board = rig.board.clone();
    let follow_call = call.clone();
    let following = tokio::spawn(async move {
        board
            .follow(&follow_call, atlas_actions::any_answer, |_| {})
            .await
            .map(atlas_actions::Followed::into_done)
    });
    rig.board.cancel(&call).await.expect("the cancel is sent");
    let error = following
        .await
        .expect("the follow finishes")
        .expect_err("a cancelled run does not succeed");
    match error {
        ActionError::HoldLapsed { reason, .. } => {
            assert!(
                reason.contains(&format!("The board said: {LEASE_ENDED_PREFIX}")),
                "the plain sentence is followed by the board's note: {reason}"
            );
        }
        other => panic!("the lapse is reported as a lapse, not {other:?}"),
    }
}

/// A Lemnos method as Atlas names it (`system.<contract>.<method>`), with no declared arguments.
fn lemnos_action(name: &str) -> Action {
    Action {
        name: name.to_owned(),
        label: Reported::NotReported,
        description: Reported::NotReported,
        args: Reported::NotReported,
        long_running: Reported::Known(false),
    }
}

/// The Lemnos call goes to the device that carries the contract, as the bridge takes it: `lemnos.slots`
/// with `system.slots/1:list`. On the old code the node name `system.slots.list` answered "not found".
#[tokio::test]
async fn a_lemnos_method_answers_through_the_device_that_carries_its_contract() {
    let rig = Rig::start("lemnos-answers", &lemnos_kind()).await;
    let done = rig
        .board
        .run(&lemnos_action("system.slots.list"), &[])
        .await
        .unwrap_or_else(|error| panic!("list: {error}"));
    assert!(String::from_utf8_lossy(&done.output).contains("\"slots\""));
    // The second call finds the device in the session's cache: its description is not asked again, so
    // the only new device call is the list itself.
    let before = rig.node.runs_started("lemnos.slots.call");
    rig.board
        .run(&lemnos_action("system.slots.list"), &[])
        .await
        .unwrap_or_else(|error| panic!("list again: {error}"));
    assert_eq!(
        rig.node.runs_started("lemnos.slots.call"),
        before + 1,
        "no describe for a known device"
    );
    assert_eq!(rig.node.runs_started("system.slots.list"), 2);
}

/// No device on the node can say it carries `system.slots/1`: its describe is refused, so the call is not
/// sent, and the board's own words say why. ("this board has no system.slots/1" is the answer when the
/// devices answer their descriptions and none carries the contract; the sim does not model that case.)
#[tokio::test]
async fn a_board_without_the_contract_says_so_and_sends_nothing() {
    let rig = Rig::start("lemnos-no-contract", &lemnos_kind()).await;
    rig.node.refuse_describe(true);
    // Every device refused its description: the search did not finish, so it is not yet, and nothing is sent.
    let error = rig
        .board
        .run(&lemnos_action("system.slots.list"), &[])
        .await
        .expect_err("no contract, nothing sent");
    assert!(
        error
            .to_string()
            .starts_with("couldn't finish asking the board what it offers yet, for "),
        "{error}"
    );
    assert!(error.is_not_yet(), "{error:?}");
    assert_eq!(
        rig.node.runs_started("system.slots.list"),
        0,
        "nothing was sent"
    );
    rig.node.refuse_describe(false);
}

/// A word the bridge cannot take (one with whitespace) is refused before anything is sent, and the
/// reason names the argument.
#[tokio::test]
async fn a_word_with_whitespace_is_refused_before_it_is_sent() {
    let rig = Rig::start("lemnos-whitespace", &lemnos_kind()).await;
    let error = rig
        .board
        .run(
            &lemnos_action("system.slots.set_default"),
            &["slot 2".to_owned(), "false".to_owned()],
        )
        .await
        .expect_err("refused");
    std::assert_matches!(error, ActionError::BadArguments(_), "{error:?}");
    assert!(error.to_string().contains("argument 1"), "{error}");
    let empty = rig
        .board
        .run(&lemnos_action("system.slots.set_default"), &[String::new()])
        .await
        .expect_err("refused");
    assert!(empty.to_string().contains("argument 1 is empty"), "{empty}");
    assert_eq!(
        rig.node.runs_started("system.slots.set_default"),
        0,
        "nothing was sent"
    );
}
