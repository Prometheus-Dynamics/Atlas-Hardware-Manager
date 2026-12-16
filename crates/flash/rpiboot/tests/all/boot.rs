//! Both boot rounds on the simulated bus: a reset between the rounds, a
//! stalled request, a missing file, cancelling, and a device that never comes.
//! The device's answers are the protocol's own: the script is what a boot ROM
//! and its file server would answer, in order.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use atlas_rpiboot::{
    BootEvent, BootFiles, BootSettings, Chip, FileServerOutcome, RpiBootError, boot_device,
};
use atlas_usb::sim::{Answer, SimBus};
use atlas_usb::{DeviceSummary, OpenOptions, Outcome, Timeouts, UsbBus, UsbId};

const LOCATION: &str = "1-2";
/// The boot ROM's id for the BCM2712 the tests use.
const ROM: UsbId = UsbId {
    vendor: 0x0a5c,
    product: 0x2712,
};

fn device() -> DeviceSummary {
    DeviceSummary::new(LOCATION, 0x0a5c, 0x2712)
}

fn request(command: i32, name: &str) -> Answer {
    let mut message = command.to_le_bytes().to_vec();
    message.extend_from_slice(name.as_bytes());
    message.resize(260, 0);
    Answer::Data(message)
}

/// The round one answers: the second stage's six writes, then the reset.
fn first_round() -> Vec<Answer> {
    let mut answers = vec![Answer::Ok; 6];
    answers.push(Answer::Disconnect);
    answers
}

fn flasher() -> BootFiles {
    BootFiles::in_memory([
        ("2712/bootcode5.bin", vec![9u8; 40_000]),
        ("config.txt", b"boot_ramdisk=1".to_vec()),
        ("boot.img", vec![3u8; 100]),
    ])
}

fn settings() -> BootSettings {
    BootSettings {
        open: OpenOptions {
            interface: None,
            timeouts: Timeouts::default(),
        },
        appear_timeout: Duration::from_secs(30),
    }
}

fn never_cancelled() -> bool {
    false
}

/// Attaches the device again, as the reset brings it back at the same
/// location, with the round two answers queued.
fn re_enumerate(bus: &SimBus, answers: Vec<Answer>) {
    bus.attach(device());
    bus.set_serial_index(LOCATION, 4);
    bus.script(LOCATION, answers);
}

#[tokio::test(start_paused = true)]
async fn both_rounds_boot_through_a_reset_and_serve_the_files() {
    let events = Mutex::new(Vec::new());
    let files = flasher();
    let cfg = settings();
    let never = never_cancelled;
    let record = |event: BootEvent| events.lock().unwrap().push(event);
    let bus = SimBus::new();
    bus.attach(device());
    bus.script(LOCATION, first_round());
    let started = tokio::time::Instant::now();

    let (outcome, ()) = tokio::join!(
        boot_device(
            &bus,
            LOCATION,
            ROM,
            Chip::Bcm2712,
            &files,
            &cfg,
            &record,
            &never,
        ),
        async {
            // The device is gone for two seconds, then comes back.
            tokio::time::sleep(Duration::from_secs(2)).await;
            re_enumerate(
                &bus,
                vec![
                    request(0, "config.txt"),
                    Answer::Ok,
                    request(1, "config.txt"),
                    Answer::Ok,
                    Answer::Ok,
                    request(0, "boot.img"),
                    Answer::Ok,
                    request(1, "boot.img"),
                    Answer::Ok,
                    Answer::Ok,
                    request(2, ""),
                    Answer::Ok,
                ],
            );
        }
    );

    assert_eq!(outcome, Ok(FileServerOutcome::Done));
    // Round two could only start once the device was back: the second round
    // waited out the reset, so the boot took at least the two seconds away.
    let waited = started.elapsed();
    assert!(waited >= Duration::from_secs(2), "waited {waited:?}");
    let events = events.into_inner().unwrap();
    assert_eq!(events[0], BootEvent::WaitingForDevice);
    assert!(events.contains(&BootEvent::SecondStage {
        chip: Chip::Bcm2712,
        bytes: 40_000
    }));
    assert!(events.contains(&BootEvent::FileSent {
        name: "boot.img".into(),
        bytes: 100
    }));
    assert_eq!(events.last(), Some(&BootEvent::FileServerDone));
}

#[tokio::test(start_paused = true)]
async fn a_stalled_request_is_asked_again_and_the_boot_finishes() {
    let events = Mutex::new(Vec::new());
    let files = flasher();
    let cfg = settings();
    let never = never_cancelled;
    let record = |event: BootEvent| events.lock().unwrap().push(event);
    let bus = SimBus::new();
    bus.attach(device());
    bus.script(LOCATION, first_round());

    let (outcome, ()) = tokio::join!(
        boot_device(
            &bus,
            LOCATION,
            ROM,
            Chip::Bcm2712,
            &files,
            &cfg,
            &record,
            &never,
        ),
        async {
            tokio::time::sleep(Duration::from_secs(2)).await;
            re_enumerate(
                &bus,
                vec![
                    Answer::Stall,
                    Answer::Stall,
                    request(0, "config.txt"),
                    Answer::Ok,
                    request(1, "config.txt"),
                    Answer::Ok,
                    Answer::Ok,
                    request(2, ""),
                    Answer::Ok,
                ],
            );
        }
    );

    assert_eq!(outcome, Ok(FileServerOutcome::Done));
    let events = events.into_inner().unwrap();
    let retries = events
        .iter()
        .filter(|event| matches!(event, BootEvent::Retried { .. }))
        .count();
    assert_eq!(retries, 2);
    assert!(events.contains(&BootEvent::FileSent {
        name: "config.txt".into(),
        bytes: 14
    }));
}

/// 2026-11-30, a CM5 behind a GenesysLogic 05e3:0610 hub: the first request to the second stage failed on the wire
/// (EPROTO) and the same request asked again went through.
#[tokio::test(start_paused = true)]
async fn a_request_that_fails_on_the_wire_is_asked_again_and_the_boot_finishes() {
    let events = Mutex::new(Vec::new());
    let files = flasher();
    let cfg = settings();
    let never = never_cancelled;
    let record = |event: BootEvent| events.lock().unwrap().push(event);
    let bus = SimBus::new();
    bus.attach(device());
    bus.script(LOCATION, first_round());

    let (outcome, ()) = tokio::join!(
        boot_device(
            &bus,
            LOCATION,
            ROM,
            Chip::Bcm2712,
            &files,
            &cfg,
            &record,
            &never,
        ),
        async {
            tokio::time::sleep(Duration::from_secs(2)).await;
            re_enumerate(
                &bus,
                vec![
                    Answer::Fault,
                    request(0, "config.txt"),
                    Answer::Ok,
                    request(1, "config.txt"),
                    Answer::Ok,
                    Answer::Ok,
                    request(2, ""),
                    Answer::Ok,
                ],
            );
        }
    );

    assert_eq!(outcome, Ok(FileServerOutcome::Done));
    let events = events.into_inner().unwrap();
    let retried: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            BootEvent::Retried { what } => Some(what.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(retried.len(), 1, "{events:?}");
    assert!(retried[0].contains("failed on the wire"), "{retried:?}");
    assert_eq!(events.last(), Some(&BootEvent::FileServerDone));
}

#[tokio::test(start_paused = true)]
async fn a_file_the_boot_files_lack_is_reported_and_the_boot_goes_on() {
    let events = Mutex::new(Vec::new());
    let files = flasher();
    let cfg = settings();
    let never = never_cancelled;
    let record = |event: BootEvent| events.lock().unwrap().push(event);
    let bus = SimBus::new();
    bus.attach(device());
    bus.script(LOCATION, first_round());

    let (outcome, ()) = tokio::join!(
        boot_device(
            &bus,
            LOCATION,
            ROM,
            Chip::Bcm2712,
            &files,
            &cfg,
            &record,
            &never,
        ),
        async {
            tokio::time::sleep(Duration::from_secs(2)).await;
            re_enumerate(
                &bus,
                vec![
                    request(0, "cmdline.txt"),
                    Answer::Ok,
                    request(2, ""),
                    Answer::Ok,
                ],
            );
        }
    );

    assert_eq!(outcome, Ok(FileServerOutcome::Done));
    assert!(
        events
            .into_inner()
            .unwrap()
            .contains(&BootEvent::FileMissing {
                name: "cmdline.txt".into()
            })
    );
}

#[tokio::test(start_paused = true)]
async fn a_device_that_resets_again_ends_the_boot_as_booted() {
    let files = flasher();
    let cfg = settings();
    let never = never_cancelled;
    let ignore = |_: BootEvent| {};
    let bus = SimBus::new();
    bus.attach(device());
    bus.script(LOCATION, first_round());

    let (outcome, ()) = tokio::join!(
        boot_device(
            &bus,
            LOCATION,
            ROM,
            Chip::Bcm2712,
            &files,
            &cfg,
            &ignore,
            &never,
        ),
        async {
            tokio::time::sleep(Duration::from_secs(2)).await;
            re_enumerate(&bus, vec![request(0, "config.txt"), Answer::Disconnect]);
        }
    );

    assert_eq!(outcome, Ok(FileServerOutcome::Disconnected));
}

#[tokio::test(start_paused = true)]
async fn cancelling_between_the_rounds_touches_nothing_more() {
    let files = flasher();
    let cfg = settings();
    let ignore = |_: BootEvent| {};
    let bus = SimBus::new();
    bus.attach(device());
    bus.script(LOCATION, first_round());
    let checks = AtomicUsize::new(0);
    // Not cancelled before the first round, cancelled before the second.
    let cancelled = || checks.fetch_add(1, Ordering::SeqCst) >= 1;

    let outcome = boot_device(
        &bus,
        LOCATION,
        ROM,
        Chip::Bcm2712,
        &files,
        &cfg,
        &ignore,
        &cancelled,
    )
    .await;

    assert_eq!(outcome, Err(RpiBootError::Cancelled));
    assert_eq!(bus.devices().await.unwrap(), Vec::new());
}

#[tokio::test(start_paused = true)]
async fn a_second_stage_that_is_missing_is_refused_before_the_device_is_touched() {
    let cfg = settings();
    let never = never_cancelled;
    let ignore = |_: BootEvent| {};
    let bus = SimBus::new();
    bus.attach(device());
    let files = BootFiles::in_memory([("config.txt", b"x".to_vec())]);

    let outcome = boot_device(
        &bus,
        LOCATION,
        ROM,
        Chip::Bcm2711,
        &files,
        &cfg,
        &ignore,
        &never,
    )
    .await;

    std::assert_matches!(outcome, Err(RpiBootError::MissingFile { .. }));
    assert!(bus.records(LOCATION).is_empty());
}

#[tokio::test(start_paused = true)]
async fn no_device_within_the_appear_timeout_is_a_timeout() {
    let files = flasher();
    let never = never_cancelled;
    let ignore = |_: BootEvent| {};
    let bus = SimBus::new();
    let mut quick = settings();
    quick.appear_timeout = Duration::from_secs(3);

    let outcome = boot_device(
        &bus,
        LOCATION,
        ROM,
        Chip::Bcm2712,
        &files,
        &quick,
        &ignore,
        &never,
    )
    .await;

    // Nothing came back on the port in the appear timeout: absent.
    assert!(
        matches!(outcome, Err(RpiBootError::Stop(Outcome::Absent(_)))),
        "{outcome:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_board_with_another_identity_on_the_port_gets_no_second_stage() {
    let files = flasher();
    let never = never_cancelled;
    let ignore = |_: BootEvent| {};
    let bus = SimBus::new();
    bus.attach(DeviceSummary::new(LOCATION, 0x1d6b, 0x0002));
    let outcome = boot_device(
        &bus,
        LOCATION,
        ROM,
        Chip::Bcm2712,
        &files,
        &settings(),
        &ignore,
        &never,
    )
    .await;
    assert!(
        matches!(outcome, Err(RpiBootError::Stop(Outcome::Refused(_)))),
        "{outcome:?}"
    );
    assert!(bus.records(LOCATION).is_empty(), "nothing was sent");
}

/// Regression test: after `second_stage()` receives `Ok([0, 0, 0, 0])`, the Stage-1 boot ROM
/// (`iSerialNumber = 3`) can linger on the port for ~300 ms before disconnecting and letting
/// Stage 2 (`iSerialNumber = 4`) enumerate. `boot_device` must not re-open the dying Stage-1 ROM
/// or emit a bogus `Retried` / `Disconnected`.
#[tokio::test(start_paused = true)]
async fn lingering_stage_one_rom_is_not_reopened_before_stage_two_enumerates() {
    let events = Mutex::new(Vec::new());
    let files = flasher();
    let cfg = settings();
    let never = never_cancelled;
    let record = |event: BootEvent| events.lock().unwrap().push(event);
    let bus = SimBus::new();
    bus.attach(device());
    bus.set_serial_index(LOCATION, 3);
    // Six writes of the second stage, then Ok([0, 0, 0, 0]) — Stage 1 stays attached!
    // If round 2 mistakenly opened this dying Stage-1 ROM and sent FILE_MESSAGE_LEN, it would
    // consume the trailing Fault + Disconnect answers and abort before Stage 2 ever arrived.
    let mut stage1 = vec![Answer::Ok; 6];
    stage1.push(Answer::Data(0i32.to_le_bytes().to_vec()));
    stage1.push(Answer::Fault);
    stage1.push(Answer::Disconnect);
    bus.script(LOCATION, stage1);

    let (outcome, ()) = tokio::join!(
        boot_device(
            &bus,
            LOCATION,
            ROM,
            Chip::Bcm2712,
            &files,
            &cfg,
            &record,
            &never,
        ),
        async {
            // second_stage sleeps 1 s before reading the 4-byte status reply. Keep Stage 1
            // lingering on the port for 300 ms after that reply, then disconnect it, then bring
            // Stage 2 back with serial_index = 4.
            tokio::time::sleep(Duration::from_millis(1300)).await;
            bus.detach(LOCATION);
            tokio::time::sleep(Duration::from_millis(500)).await;
            bus.attach(device());
            bus.set_serial_index(LOCATION, 4);
            bus.script(
                LOCATION,
                vec![
                    request(0, "config.txt"),
                    Answer::Ok,
                    request(1, "config.txt"),
                    Answer::Ok,
                    Answer::Ok,
                    request(0, "boot.img"),
                    Answer::Ok,
                    request(1, "boot.img"),
                    Answer::Ok,
                    Answer::Ok,
                    request(2, ""),
                    Answer::Ok,
                ],
            );
        }
    );

    assert_eq!(outcome, Ok(FileServerOutcome::Done));
    let events = events.into_inner().unwrap();
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, BootEvent::Retried { .. })),
        "lingering Stage-1 ROM must not trigger a bogus Retried: {events:?}"
    );
    assert!(
        events.contains(&BootEvent::FileSent {
            name: "boot.img".into(),
            bytes: 100
        }),
        "{events:?}"
    );
    assert_eq!(events.last(), Some(&BootEvent::FileServerDone));
}
