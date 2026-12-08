//! Jobs: a job survives an Atlas restart, a stuck job holds up no other, and
//! failing steps are retried until they succeed.
//!
//! These run on real time: the job list is written to disk, and a paused clock
//! would advance past the waits while the writes are in flight.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use atlas_driver::DriverError;
use atlas_jobs::{
    Backoff, DeviceClaim, DeviceHolds, Event, Events, JobError, JobId, JobKind, JobRecord,
    JobStatus, JobTiming, Jobs,
};
use atlas_types::DeviceKey;
use tokio::sync::broadcast::{Receiver, error::RecvError};
use tokio::time;

/// Records each step it runs. `hang` names a step that never finishes, and
/// `failures` makes the first calls fail.
struct Kind {
    name: &'static str,
    resumable: bool,
    hang: Option<&'static str>,
    failures: Mutex<u32>,
    log: Arc<Mutex<Vec<String>>>,
}

impl Kind {
    fn arc(
        name: &'static str,
        resumable: bool,
        hang: Option<&'static str>,
        failures: u32,
        log: &Arc<Mutex<Vec<String>>>,
    ) -> Arc<dyn JobKind> {
        Arc::new(Self {
            name,
            resumable,
            hang,
            failures: Mutex::new(failures),
            log: Arc::clone(log),
        })
    }
}

#[async_trait]
impl JobKind for Kind {
    fn name(&self) -> &str {
        self.name
    }

    fn resumable(&self) -> bool {
        self.resumable
    }

    async fn run_step(&self, _claim: &DeviceClaim, step: &str) -> Result<(), DriverError> {
        self.log.lock().unwrap().push(step.to_owned());
        if self.hang == Some(step) {
            std::future::pending::<()>().await;
        }
        let fail = {
            let mut left = self.failures.lock().unwrap();
            if *left > 0 {
                *left -= 1;
                true
            } else {
                false
            }
        };
        if fail {
            return Err(DriverError::Unreachable(
                "the device is not answering".into(),
            ));
        }
        Ok(())
    }
}

fn steps(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| (*s).to_owned()).collect()
}

fn log() -> Arc<Mutex<Vec<String>>> {
    Arc::new(Mutex::new(Vec::new()))
}

async fn open(path: &Path, kinds: Vec<Arc<dyn JobKind>>, events: &Events) -> Jobs {
    Jobs::open(
        path,
        kinds,
        events.clone(),
        JobTiming::default(),
        DeviceHolds::new(),
    )
    .await
    .expect("the job list opens")
}

/// Waits for a change to job `id` that `wanted` accepts, read from the events
/// (each one is sent after its save).
async fn wait_for_job(
    rx: &mut Receiver<Event>,
    id: JobId,
    wanted: impl Fn(&JobRecord) -> bool,
) -> JobRecord {
    time::timeout(Duration::from_secs(30), async {
        loop {
            match rx.recv().await {
                Ok(Event::Job { job }) if job.id == id && wanted(&job) => return job,
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => panic!("event stream closed"),
            }
        }
    })
    .await
    .expect("the job did not reach the expected state")
}

#[tokio::test]
async fn a_job_survives_a_restart_and_finished_steps_do_not_repeat() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jobs.json");
    let device = DeviceKey::from_static("sample-soc", "1000abcd");

    // First Atlas: step "a" finishes and is saved; step "b" hangs. Then Atlas stops.
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let first = log();
    let jobs = open(
        &path,
        vec![Kind::arc("resumable-kind", true, Some("b"), 0, &first)],
        &events,
    )
    .await;
    let id = jobs
        .submit(
            "resumable-kind",
            DeviceClaim::writes([device.clone()]),
            steps(&["a", "b", "c"]),
        )
        .await
        .unwrap();
    wait_for_job(&mut rx, id, |job| job.completed == 1).await;
    jobs.shutdown();

    // Second Atlas reads the same file and carries the job on from step "b".
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let second = log();
    let jobs = open(
        &path,
        vec![Kind::arc("resumable-kind", true, None, 0, &second)],
        &events,
    )
    .await;
    let job = wait_for_job(&mut rx, id, |job| job.status == JobStatus::Done).await;

    assert_eq!(job.completed, 3);
    assert_eq!(job.claim.devices, vec![device]);
    assert_eq!(*second.lock().unwrap(), vec!["b", "c"], "step a ran again");
    assert_eq!(jobs.get(id).unwrap().status, JobStatus::Done);
    jobs.shutdown();
}

#[tokio::test]
async fn a_job_that_cannot_resume_is_marked_interrupted_not_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jobs.json");

    let events = Events::new(256);
    let mut rx = events.subscribe();
    let first = log();
    let jobs = open(
        &path,
        vec![Kind::arc("one-shot-kind", false, Some("b"), 0, &first)],
        &events,
    )
    .await;
    let id = jobs
        .submit(
            "one-shot-kind",
            DeviceClaim::writes([DeviceKey::from_static("sample-soc", "1000abcd")]),
            steps(&["a", "b", "c"]),
        )
        .await
        .unwrap();
    wait_for_job(&mut rx, id, |job| job.completed == 1).await;
    jobs.shutdown();

    let events = Events::new(256);
    let second = log();
    let jobs = open(
        &path,
        vec![Kind::arc("one-shot-kind", false, None, 0, &second)],
        &events,
    )
    .await;
    let job = jobs.get(id).expect("the interrupted job is still listed");
    match &job.status {
        JobStatus::Interrupted { reason } => {
            assert!(reason.contains("cannot continue"), "{reason}")
        }
        other => panic!("expected interrupted, got {other:?}"),
    }
    assert!(
        second.lock().unwrap().is_empty(),
        "an interrupted job ran again"
    );

    // An interrupted job no longer holds its device.
    jobs.submit(
        "one-shot-kind",
        DeviceClaim::writes([DeviceKey::from_static("sample-soc", "1000abcd")]),
        steps(&["a"]),
    )
    .await
    .expect("an interrupted job still held its device");
}

#[tokio::test]
async fn a_stuck_job_holds_up_no_other_job() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let shared = log();
    let jobs = open(
        &dir.path().join("jobs.json"),
        vec![Kind::arc("mixed-kind", true, Some("stuck"), 0, &shared)],
        &events,
    )
    .await;

    let stuck = jobs
        .submit("mixed-kind", DeviceClaim::none(), steps(&["stuck"]))
        .await
        .unwrap();
    let quick = jobs
        .submit("mixed-kind", DeviceClaim::none(), steps(&["go"]))
        .await
        .unwrap();
    wait_for_job(&mut rx, quick, |job| job.status == JobStatus::Done).await;
    assert_eq!(jobs.get(stuck).unwrap().status, JobStatus::Running);

    assert!(jobs.cancel(stuck));
    wait_for_job(&mut rx, stuck, |job| job.status == JobStatus::Cancelled).await;
    jobs.shutdown();
}

#[tokio::test]
async fn a_failing_step_is_retried_until_it_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let calls = log();
    let timing = JobTiming {
        step_timeout: Duration::from_secs(60),
        backoff: Backoff {
            first: Duration::from_millis(1),
            cap: Duration::from_millis(5),
        },
    };
    let jobs = Jobs::open(
        dir.path().join("jobs.json"),
        vec![Kind::arc("flaky-kind", true, None, 3, &calls)],
        events.clone(),
        timing,
        DeviceHolds::new(),
    )
    .await
    .unwrap();

    let id = jobs
        .submit("flaky-kind", DeviceClaim::none(), steps(&["only"]))
        .await
        .unwrap();
    let job = wait_for_job(&mut rx, id, |job| job.status == JobStatus::Done).await;
    assert_eq!(job.completed, 1);
    assert_eq!(
        calls.lock().unwrap().len(),
        4,
        "three failures, then one success"
    );
    jobs.shutdown();
}

#[tokio::test]
async fn a_job_waiting_to_retry_runs_now_when_resumed_and_a_paused_one_waits_until_then() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let calls = log();
    // A wait no test would sit through: the job only goes on because it is told to.
    let timing = JobTiming {
        step_timeout: Duration::from_secs(60),
        backoff: Backoff {
            first: Duration::from_secs(3600),
            cap: Duration::from_secs(3600),
        },
    };
    let jobs = Jobs::open(
        dir.path().join("jobs.json"),
        vec![Kind::arc("flaky-kind", true, None, 2, &calls)],
        events.clone(),
        timing,
        DeviceHolds::new(),
    )
    .await
    .unwrap();
    let id = jobs
        .submit("flaky-kind", DeviceClaim::none(), steps(&["only"]))
        .await
        .unwrap();
    let retrying = |job: &JobRecord| matches!(job.status, JobStatus::Retrying { attempt: 1, .. });
    wait_for_job(&mut rx, id, retrying).await;

    // Retry now: the hour is not waited for. The second try fails too.
    assert!(jobs.resume(id));
    wait_for_job(&mut rx, id, |job| {
        matches!(job.status, JobStatus::Retrying { attempt: 2, .. })
    })
    .await;
    assert_eq!(calls.lock().unwrap().len(), 2);

    // The manual off, taken while it waits: nothing runs until it is resumed.
    assert!(jobs.pause(id));
    wait_for_job(&mut rx, id, |job| job.status == JobStatus::Paused).await;
    assert_eq!(calls.lock().unwrap().len(), 2);
    assert!(jobs.resume(id));
    wait_for_job(&mut rx, id, |job| job.status == JobStatus::Done).await;
    assert_eq!(calls.lock().unwrap().len(), 3);
    assert!(!jobs.resume(id), "a finished job has nothing to resume");
    jobs.shutdown();
}

#[tokio::test]
async fn submit_refuses_an_unknown_kind_and_an_empty_job() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::new(256);
    let jobs = open(
        &dir.path().join("jobs.json"),
        vec![Kind::arc("known-kind", true, None, 0, &log())],
        &events,
    )
    .await;
    assert_eq!(
        jobs.submit("missing-kind", DeviceClaim::none(), steps(&["a"]))
            .await,
        Err(JobError::UnknownKind("missing-kind".into()))
    );
    assert_eq!(
        jobs.submit("known-kind", DeviceClaim::none(), Vec::new())
            .await,
        Err(JobError::NoSteps)
    );
    assert!(jobs.list().is_empty());
}

/// A step that the device refuses: a settled answer, not a failure to retry.
struct Refuser;

#[async_trait]
impl JobKind for Refuser {
    fn name(&self) -> &str {
        "refusing-kind"
    }

    fn resumable(&self) -> bool {
        true
    }

    async fn run_step(&self, _claim: &DeviceClaim, step: &str) -> Result<(), DriverError> {
        if step == "refuse" {
            return Err(DriverError::Incompatible(
                "this board revision is not supported".into(),
            ));
        }
        Ok(())
    }
}

#[tokio::test]
async fn a_refused_step_ends_the_job_as_failed_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let jobs = open(
        &dir.path().join("jobs.json"),
        vec![Arc::new(Refuser)],
        &events,
    )
    .await;

    let id = jobs
        .submit(
            "refusing-kind",
            DeviceClaim::none(),
            steps(&["refuse", "never"]),
        )
        .await
        .unwrap();
    let job = wait_for_job(&mut rx, id, |job| {
        matches!(job.status, JobStatus::Failed { .. })
    })
    .await;
    match &job.status {
        JobStatus::Failed { reason } => assert!(reason.contains("not supported"), "{reason}"),
        other => panic!("expected failed, got {other:?}"),
    }
    assert_eq!(job.completed, 0, "a step after the refusal ran");
    jobs.shutdown();
}

#[tokio::test]
async fn a_second_job_for_a_held_device_is_refused_naming_the_holder() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let shared = log();
    let jobs = open(
        &dir.path().join("jobs.json"),
        vec![Kind::arc("update-kind", true, Some("hold"), 0, &shared)],
        &events,
    )
    .await;
    let device = DeviceKey::from_static("sample-soc", "1000abcd");

    let first = jobs
        .submit(
            "update-kind",
            DeviceClaim::writes([device.clone()]),
            steps(&["hold"]),
        )
        .await
        .unwrap();
    let refused = jobs
        .submit(
            "update-kind",
            DeviceClaim::writes([device.clone()]),
            steps(&["go"]),
        )
        .await;
    match refused {
        Err(JobError::DeviceHeld {
            device: d,
            job,
            kind,
        }) => {
            assert_eq!(d, device);
            assert_eq!(job, first);
            assert_eq!(kind, "update-kind");
        }
        other => panic!("expected the second job refused, got {other:?}"),
    }
    assert_eq!(jobs.list().len(), 1, "a refused job was queued");

    // Another device is not affected.
    let other = jobs
        .submit(
            "update-kind",
            DeviceClaim::writes([DeviceKey::from_static("sample-soc", "2000beef")]),
            steps(&["go"]),
        )
        .await
        .unwrap();
    wait_for_job(&mut rx, other, |job| job.status == JobStatus::Done).await;

    // Cancelling the holder releases the device for the next job.
    assert!(jobs.cancel(first));
    wait_for_job(&mut rx, first, |job| job.status == JobStatus::Cancelled).await;
    let next = jobs
        .submit("update-kind", DeviceClaim::writes([device]), steps(&["go"]))
        .await
        .expect("the device was not released by the cancel");
    wait_for_job(&mut rx, next, |job| job.status == JobStatus::Done).await;
    jobs.shutdown();
}

#[tokio::test]
async fn a_claim_is_restored_after_a_restart_while_the_job_is_active() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jobs.json");
    let device = DeviceKey::from_static("sample-soc", "1000abcd");

    let events = Events::new(256);
    let mut rx = events.subscribe();
    let first = log();
    let jobs = open(
        &path,
        vec![Kind::arc("flash-kind", true, Some("b"), 0, &first)],
        &events,
    )
    .await;
    let id = jobs
        .submit(
            "flash-kind",
            DeviceClaim::writes([device.clone()]),
            steps(&["a", "b", "c"]),
        )
        .await
        .unwrap();
    wait_for_job(&mut rx, id, |job| job.completed == 1).await;
    jobs.shutdown();

    // The restarted Atlas still has the job active, so it still holds the device.
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let second = log();
    let jobs = open(
        &path,
        vec![Kind::arc("flash-kind", true, Some("b"), 0, &second)],
        &events,
    )
    .await;
    let saved = jobs.get(id).expect("the active job survived the restart");
    assert!(
        matches!(saved.status, JobStatus::Queued | JobStatus::Running),
        "unexpected status {:?}",
        saved.status
    );
    let refused = jobs
        .submit(
            "flash-kind",
            DeviceClaim::writes([device.clone()]),
            steps(&["x"]),
        )
        .await;
    assert_eq!(
        refused,
        Err(JobError::DeviceHeld {
            device: device.clone(),
            job: id,
            kind: "flash-kind".into(),
        })
    );

    // Once that job is cancelled, the device is free.
    assert!(jobs.cancel(id));
    wait_for_job(&mut rx, id, |job| job.status == JobStatus::Cancelled).await;
    jobs.submit("flash-kind", DeviceClaim::writes([device]), steps(&["x"]))
        .await
        .expect("the device stayed held after the job ended");
    jobs.shutdown();
}

/// A step that checks its outcome while it waits: it reports the outcome as unknown, with what it
/// checks, and resolves it only when the gate is released.
struct Checker {
    jobs: std::sync::OnceLock<Jobs>,
    id: Mutex<Option<JobId>>,
    gate: Arc<tokio::sync::Notify>,
}

#[async_trait]
impl JobKind for Checker {
    fn name(&self) -> &str {
        "checking-kind"
    }

    fn resumable(&self) -> bool {
        false
    }

    async fn run_step(&self, _claim: &DeviceClaim, _step: &str) -> Result<(), DriverError> {
        let id = self.id.lock().unwrap().expect("the job id is known");
        let jobs = self.jobs.get().expect("the jobs are open");
        assert!(
            jobs.report_unknown(
                id,
                "the session was lost while this ran; checking the board".into(),
                "the board's slot list".into(),
            )
            .await,
            "the job is still known"
        );
        self.gate.notified().await;
        Ok(())
    }
}

#[tokio::test]
async fn a_step_that_is_checking_shows_unknown_with_what_it_checks_and_then_resolves() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let gate = Arc::new(tokio::sync::Notify::new());
    let kind = Arc::new(Checker {
        jobs: std::sync::OnceLock::new(),
        id: Mutex::new(None),
        gate: Arc::clone(&gate),
    });
    let jobs = open(&dir.path().join("jobs.json"), vec![kind.clone()], &events).await;
    assert!(kind.jobs.set(jobs.clone()).is_ok(), "the jobs are set once");
    let id = jobs
        .submit("checking-kind", DeviceClaim::none(), steps(&["check"]))
        .await
        .expect("the job is queued");
    *kind.id.lock().unwrap() = Some(id);

    // Visible, non-terminal, with the reason and what is checked.
    let unknown = wait_for_job(&mut rx, id, |job| {
        matches!(&job.status, JobStatus::Unknown { checking: Some(checking), .. } if checking == "the board's slot list")
    })
    .await;
    assert!(
        matches!(&unknown.status, JobStatus::Unknown { reason, .. } if reason.contains("checking the board")),
        "{:?}",
        unknown.status
    );

    // The step resolves it: the job is then done.
    gate.notify_one();
    wait_for_job(&mut rx, id, |job| job.status == JobStatus::Done).await;
}

/// A step that stops with a flash outcome: the stop is returned `failures` times, then
/// the step succeeds.
struct StopKind {
    stop: DriverError,
    failures: Mutex<u32>,
    log: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl JobKind for StopKind {
    fn name(&self) -> &str {
        "stop-kind"
    }

    fn resumable(&self) -> bool {
        true
    }

    async fn run_step(&self, _claim: &DeviceClaim, step: &str) -> Result<(), DriverError> {
        self.log.lock().unwrap().push(step.to_owned());
        let fail = {
            let mut left = self.failures.lock().unwrap();
            if *left > 0 {
                *left -= 1;
                true
            } else {
                false
            }
        };
        if fail { Err(self.stop.clone()) } else { Ok(()) }
    }
}

fn stop_job_timing() -> JobTiming {
    JobTiming {
        step_timeout: Duration::from_secs(60),
        backoff: Backoff {
            first: Duration::from_millis(1),
            cap: Duration::from_millis(5),
        },
    }
}

fn port(text: &str) -> atlas_flash_outcome::PortPath {
    text.parse().unwrap()
}

#[tokio::test]
async fn a_write_that_may_have_applied_ends_the_job_as_unknown_and_is_not_tried_again() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let calls = log();
    let stop = DriverError::Flash(atlas_flash_outcome::Outcome::Absent(
        atlas_flash_outcome::Absent {
            port: port("1-2"),
            looked_for: None,
            during: "writing the image".into(),
            waited: Duration::from_secs(5),
            may_have_applied: true,
        },
    ));
    let jobs = Jobs::open(
        dir.path().join("jobs.json"),
        vec![Arc::new(StopKind {
            stop,
            failures: Mutex::new(1000),
            log: Arc::clone(&calls),
        })],
        events.clone(),
        stop_job_timing(),
        DeviceHolds::new(),
    )
    .await
    .unwrap();
    let id = jobs
        .submit("stop-kind", DeviceClaim::none(), steps(&["write"]))
        .await
        .unwrap();
    let job = wait_for_job(&mut rx, id, |job| {
        matches!(job.status, JobStatus::Unknown { .. })
    })
    .await;
    match &job.status {
        JobStatus::Unknown { reason, checking } => {
            assert!(reason.contains("absent"), "{reason}");
            assert!(checking.is_none());
        }
        other => panic!("expected Unknown, got {other:?}"),
    }
    time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        calls.lock().unwrap().len(),
        1,
        "a write is never sent twice"
    );
    jobs.shutdown();
}

#[tokio::test]
async fn a_refusal_of_the_identity_on_the_port_is_settled_and_the_job_fails_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let calls = log();
    let stop = DriverError::Flash(atlas_flash_outcome::Outcome::Refused(
        atlas_flash_outcome::Refused {
            by: atlas_flash_outcome::Party::Host,
            reason: atlas_flash_outcome::Reason::WrongIdentity {
                location: port("1-2"),
                expected: atlas_flash_outcome::UsbId {
                    vendor: 0x1d6b,
                    product: 0x0100,
                },
                found: atlas_flash_outcome::UsbId {
                    vendor: 0x2e8a,
                    product: 0x000c,
                },
            },
        },
    ));
    let jobs = Jobs::open(
        dir.path().join("jobs.json"),
        vec![Arc::new(StopKind {
            stop,
            failures: Mutex::new(1000),
            log: Arc::clone(&calls),
        })],
        events.clone(),
        stop_job_timing(),
        DeviceHolds::new(),
    )
    .await
    .unwrap();
    let id = jobs
        .submit("stop-kind", DeviceClaim::none(), steps(&["flash"]))
        .await
        .unwrap();
    let job = wait_for_job(&mut rx, id, |job| {
        matches!(job.status, JobStatus::Failed { .. })
    })
    .await;
    match &job.status {
        JobStatus::Failed { reason } => {
            assert!(
                reason.contains("2e8a:000c") && reason.contains("nothing was opened"),
                "{reason}"
            );
        }
        other => panic!("expected Failed, got {other:?}"),
    }
    assert_eq!(calls.lock().unwrap().len(), 1);
    jobs.shutdown();
}

#[tokio::test]
async fn a_deaf_device_before_any_write_is_retried_like_any_transient_failure() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let calls = log();
    let stop = DriverError::Flash(atlas_flash_outcome::Outcome::Deaf(
        atlas_flash_outcome::Deaf {
            port: port("1-2"),
            expected: None,
            sent: "the hello".into(),
            waited: Duration::from_secs(5),
            may_have_applied: false,
        },
    ));
    let jobs = Jobs::open(
        dir.path().join("jobs.json"),
        vec![Arc::new(StopKind {
            stop,
            failures: Mutex::new(2),
            log: Arc::clone(&calls),
        })],
        events.clone(),
        stop_job_timing(),
        DeviceHolds::new(),
    )
    .await
    .unwrap();
    let id = jobs
        .submit("stop-kind", DeviceClaim::none(), steps(&["hello"]))
        .await
        .unwrap();
    let job = wait_for_job(&mut rx, id, |job| job.status == JobStatus::Done).await;
    assert_eq!(job.completed, 1);
    assert_eq!(
        calls.lock().unwrap().len(),
        3,
        "two deaf answers, then one success"
    );
    jobs.shutdown();
}

/// A step that never answers: the job's step limit drops it. Whether it writes is the
/// kind's answer, as a flash kind would give.
struct HangKind {
    writes: bool,
    calls: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl JobKind for HangKind {
    fn name(&self) -> &str {
        "hang-kind"
    }

    fn resumable(&self) -> bool {
        true
    }

    fn writes(&self, _step: &str) -> bool {
        self.writes
    }

    async fn run_step(&self, _claim: &DeviceClaim, step: &str) -> Result<(), DriverError> {
        self.calls.lock().unwrap().push(step.to_owned());
        std::future::pending::<()>().await;
        Ok(())
    }
}

fn short_limit() -> JobTiming {
    JobTiming {
        step_timeout: Duration::from_millis(10),
        backoff: Backoff {
            first: Duration::from_millis(1),
            cap: Duration::from_millis(5),
        },
    }
}

#[tokio::test]
async fn a_writing_step_dropped_by_the_step_limit_ends_unknown_and_is_not_tried_again() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let calls = log();
    let jobs = Jobs::open(
        dir.path().join("jobs.json"),
        vec![Arc::new(HangKind {
            writes: true,
            calls: Arc::clone(&calls),
        })],
        events.clone(),
        short_limit(),
        DeviceHolds::new(),
    )
    .await
    .unwrap();
    let id = jobs
        .submit("hang-kind", DeviceClaim::none(), steps(&["write-image"]))
        .await
        .unwrap();
    let job = wait_for_job(&mut rx, id, |job| {
        matches!(job.status, JobStatus::Unknown { .. })
    })
    .await;
    match &job.status {
        JobStatus::Unknown { reason, checking } => {
            assert!(reason.contains("may have written"), "{reason}");
            assert!(checking.is_none());
        }
        other => panic!("expected Unknown, got {other:?}"),
    }
    time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        calls.lock().unwrap().len(),
        1,
        "a write is never sent twice"
    );
    jobs.shutdown();
}

#[tokio::test]
async fn a_read_only_step_dropped_by_the_step_limit_is_still_retried() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let calls = log();
    let jobs = Jobs::open(
        dir.path().join("jobs.json"),
        vec![Arc::new(HangKind {
            writes: false,
            calls: Arc::clone(&calls),
        })],
        events.clone(),
        short_limit(),
        DeviceHolds::new(),
    )
    .await
    .unwrap();
    let id = jobs
        .submit("hang-kind", DeviceClaim::none(), steps(&["read-version"]))
        .await
        .unwrap();
    let job = wait_for_job(&mut rx, id, |job| {
        matches!(job.status, JobStatus::Retrying { .. })
    })
    .await;
    std::assert_matches!(job.status, JobStatus::Retrying { .. });
    jobs.shutdown();
}

/// A step that takes longer than the step limit and then succeeds. Whether the limit holds it is the kind's
/// answer, as a flash flow's kind would give.
struct SlowKind {
    limited: bool,
    calls: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl JobKind for SlowKind {
    fn name(&self) -> &str {
        "slow-kind"
    }

    fn resumable(&self) -> bool {
        false
    }

    fn writes(&self, _step: &str) -> bool {
        true
    }

    fn limited(&self, _step: &str) -> bool {
        self.limited
    }

    async fn run_step(&self, _claim: &DeviceClaim, step: &str) -> Result<(), DriverError> {
        self.calls.lock().unwrap().push(step.to_owned());
        time::sleep(Duration::from_millis(100)).await;
        Ok(())
    }
}

#[tokio::test]
async fn a_step_its_kind_does_not_limit_outlives_the_step_limit_and_runs_once() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::new(256);
    let mut rx = events.subscribe();
    let calls = log();
    let jobs = Jobs::open(
        dir.path().join("jobs.json"),
        vec![Arc::new(SlowKind {
            limited: false,
            calls: Arc::clone(&calls),
        })],
        events.clone(),
        short_limit(),
        DeviceHolds::new(),
    )
    .await
    .unwrap();
    let id = jobs
        .submit("slow-kind", DeviceClaim::none(), steps(&["flash-flow"]))
        .await
        .unwrap();
    let job = wait_for_job(&mut rx, id, |job| {
        matches!(
            job.status,
            JobStatus::Done | JobStatus::Unknown { .. } | JobStatus::Failed { .. }
        )
    })
    .await;
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.status);
    assert_eq!(calls.lock().unwrap().len(), 1);
    jobs.shutdown();
}

/// A job is announced queued before anything it does: a follower that takes the events in order
/// never sees "queued" after "running" (2026-11-30: the runner's first change could be sent before
/// the queued one, and the app's flash page was left at "queued").
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_jobs_queued_record_is_sent_before_any_change_it_makes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jobs.json");
    let events = Events::new(4096);
    let mut rx = events.subscribe();
    let ran = log();
    let jobs = open(
        &path,
        vec![Kind::arc("quick", false, None, 0, &ran)],
        &events,
    )
    .await;
    const JOBS: usize = 60;
    let mut ids = Vec::new();
    for n in 0..JOBS {
        let device = DeviceKey::parse(&format!("sample-soc:{n:08x}")).unwrap();
        ids.push(
            jobs.submit("quick", DeviceClaim::writes([device]), steps(&["a"]))
                .await
                .unwrap(),
        );
    }
    let mut seen: std::collections::BTreeMap<JobId, Vec<JobStatus>> = Default::default();
    time::timeout(Duration::from_secs(30), async {
        while ids.iter().any(|id| {
            !seen
                .get(id)
                .is_some_and(|statuses| statuses.contains(&JobStatus::Done))
        }) {
            match rx.recv().await {
                Ok(Event::Job { job }) => seen.entry(job.id).or_default().push(job.status),
                Ok(_) => {}
                Err(error) => panic!("the events were not all read: {error}"),
            }
        }
    })
    .await
    .expect("every job ends");
    for (id, statuses) in &seen {
        assert_eq!(
            statuses.first(),
            Some(&JobStatus::Queued),
            "{id:?}: {statuses:?}"
        );
        assert!(
            !statuses[1..].contains(&JobStatus::Queued),
            "{id:?} was sent queued after a change it made: {statuses:?}"
        );
    }
    jobs.shutdown();
}
