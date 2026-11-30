//! `atlas doctor usb` on this PC's recorded USB tree (tests/fixtures/usb/sys-2026-11-30.txt, recorded with
//! scripts/record-usb-sysfs.py; no serials; rebuilt into a temporary sysfs per test) and its real kernel log:
//! - healthy.log: controller 0000:02:00.0 coming back at 08:23:26 on 2026-11-30, every device found;
//! - failed.log: the same morning, Raze #1 in its boot ROM on 1-4. The kernel saw a device there twice
//!   ("new high-speed USB device number 78", "… 79") and never read its descriptor, and sysfs showed only
//!   "not attached". Before ATLAS-DOCTOR-USB nothing on the host said so outside dmesg;
//! - descriptor-errors.log: 2026-11-29 11:23-11:26, Raze #1 on 1-4 with "device descriptor read/64, error -110";
//! - recovered.log: the same window up to the board's gadget being found at 11:26:26.
#![cfg(target_os = "linux")]

use std::fs;
use std::path::{Path, PathBuf};

use atlas_cli::doctor::{self, KernelLog, Port, Usb};
use atlas_cli::sysfs::Host;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/usb")
}

fn host(sys: &Path) -> Host {
    Host {
        sys: sys.to_path_buf(),
        dev: PathBuf::from("/nonexistent"),
        mountinfo: PathBuf::from("/nonexistent"),
    }
}

/// The recorded tree, rebuilt under a new temporary directory: `f <path> <contents>` and `l <path> <target>`.
/// Each call gets its own directory: the tests run in parallel and several rebuild the same tree.
fn rebuild(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("atlas-doctor-{name}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let manifest = fs::read_to_string(fixtures().join("sys-2026-11-30.txt")).unwrap();
    for line in manifest.lines() {
        let (kind, rest) = line.split_once(' ').unwrap();
        let (path, value) = rest.split_once(' ').unwrap_or((rest, ""));
        let at = dir.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        match kind {
            "f" => fs::write(&at, format!("{value}\n")).unwrap(),
            "l" => std::os::unix::fs::symlink(value, &at).unwrap(),
            other => panic!("{other}: not f or l"),
        }
    }
    dir
}

fn recorded() -> Usb {
    let dir = rebuild("recorded");
    let usb = doctor::read(&host(&dir));
    let _ = fs::remove_dir_all(dir);
    usb
}

fn log(name: &str) -> KernelLog {
    KernelLog::Lines {
        source: name.into(),
        lines: fs::read_to_string(fixtures().join(name))
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect(),
    }
}

#[test]
fn the_recorded_tree_names_each_controller_its_ports_and_devices() {
    let usb = recorded();
    let names: Vec<(&str, &str, &str, &[u32])> = usb
        .controllers
        .iter()
        .map(|c| {
            (
                c.name.as_str(),
                c.id.as_str(),
                c.driver.as_str(),
                c.buses.as_slice(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            ("0000:02:00.0", "1022:43ee", "xhci_hcd", &[1, 2][..]),
            ("0000:0c:00.3", "1022:149c", "xhci_hcd", &[3, 4][..]),
        ]
    );
    let first = &usb.controllers[0];
    assert!(first.ports.contains(&Port {
        location: "1-4".into(),
        state: "not attached".into(),
        connect_type: "hotplug".into(),
        over_current: 0,
    }));
    assert_eq!(usb.controller_of("1-4.4.4.1").unwrap().name, "0000:02:00.0");
    assert_eq!(usb.controller_of("3-4.2.3").unwrap().name, "0000:0c:00.3");
    let devices: Vec<&str> = first.devices.iter().map(|d| d.location.as_str()).collect();
    assert_eq!(devices, ["1-5", "1-6", "1-7"]);
    // A hub's own ports are read too.
    let second = &usb.controllers[1];
    assert!(
        second
            .ports
            .iter()
            .any(|p| p.location == "3-4.2.3" && p.state == "configured")
    );
    assert!(second.devices.iter().any(|d| d.location == "3-4" && d.hub));
}

#[test]
fn a_healthy_log_says_nothing_looks_wrong() {
    let text = doctor::report(&[recorded()], &log("healthy.log"));
    assert!(
        text.contains("Nothing on this computer's USB looks wrong"),
        "{text}"
    );
    assert!(!text.contains("Port "), "{text}");
}

#[test]
fn the_boot_rom_the_kernel_saw_twice_and_never_read_is_named_with_its_controller() {
    let text = doctor::report(&[recorded()], &log("failed.log"));
    assert!(
        text.contains("Port 1-4 (state not attached, hotplug):"),
        "{text}"
    );
    assert!(
        text.contains("kernel log: the kernel saw a device on it 2 time(s) and never read its descriptor, last at 2026-11-30T08:21:04-07:00"),
        "{text}"
    );
    // The try on the hub chain the user then unplugged (1-4.4.4.1, device 74) never finished either.
    assert!(text.contains("Port 1-4.4.4.1"), "{text}");
    // Where the port is, what else is on that controller, and where else to plug in.
    assert!(
        text.contains(
            "Port 1-4 is on controller 0000:02:00.0 (1022:43ee, driver xhci_hcd, buses usb1 usb2)"
        ),
        "{text}"
    );
    assert!(
        text.contains("1-5 MediaTek Inc. Wireless_Device (0489:e0e2)"),
        "{text}"
    );
    assert!(
        text.contains("best on another controller: controller 0000:0c:00.3 (ports 3-*, 4-*)"),
        "{text}"
    );
    assert!(text.contains("a cable known to carry data"), "{text}");
    assert!(
        text.contains("Power the board off and on with the cable already in"),
        "{text}"
    );
    assert!(
        text.contains("unbinding 0000:02:00.0 from the xhci_hcd driver"),
        "{text}"
    );
    for word in ["sudo", "echo ", "> /sys", "pkexec"] {
        assert!(
            !text.contains(word),
            "no command to run as root: {word} in {text}"
        );
    }
}

#[test]
fn descriptor_read_errors_are_counted_and_a_later_good_enumeration_clears_them() {
    let text = doctor::report(&[recorded()], &log("descriptor-errors.log"));
    assert!(text.contains("device descriptor read failed ("), "{text}");
    assert!(text.contains("Port 1-4 "), "{text}");
    let recovered = doctor::report(&[recorded()], &log("recovered.log"));
    assert!(
        recovered.contains("Nothing on this computer's USB looks wrong"),
        "{recovered}"
    );
}

#[test]
fn an_unreadable_kernel_log_is_said_plainly_and_sysfs_still_reports() {
    let text = doctor::report(
        &[recorded()],
        &KernelLog::Unreadable(
            "the kernel log is not readable as this user (journalctl: denied)".into(),
        ),
    );
    assert!(
        text.contains("kernel log: the kernel log is not readable as this user"),
        "{text}"
    );
    assert!(text.contains("controller 0000:02:00.0"), "{text}");
}

/// The recorded tree with port 1-4's files set as given.
fn with_port(name: &str, state: &str, over_current: u32) -> (PathBuf, Usb) {
    let dir = rebuild(name);
    let port = dir.join("devices/pci0000:00/0000:00:01.2/0000:02:00.0/usb1/1-0:1.0/usb1-port4");
    fs::write(port.join("state"), format!("{state}\n")).unwrap();
    fs::write(port.join("over_current_count"), format!("{over_current}\n")).unwrap();
    let usb = doctor::read(&host(&dir));
    (dir, usb)
}

#[test]
fn sysfs_alone_shows_over_current_and_a_device_stuck_half_connected() {
    let (dir, usb) = with_port("stuck", "default", 3);
    let text = doctor::report(&[usb], &KernelLog::Unreadable("not readable".into()));
    assert!(
        text.contains("Port 1-4 (state default, hotplug):"),
        "{text}"
    );
    assert!(
        text.contains("cut its power 3 time(s) for over-current"),
        "{text}"
    );
    assert!(
        text.contains("has not finished connecting (port state \"default\")"),
        "{text}"
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn watching_shows_a_port_a_device_keeps_trying_and_one_that_dropped() {
    let trying: Vec<Usb> = [
        "not attached",
        "default",
        "not attached",
        "default",
        "not attached",
    ]
    .iter()
    .enumerate()
    .map(|(i, state)| with_port(&format!("try{i}"), state, 0))
    .map(|(dir, usb)| {
        let _ = fs::remove_dir_all(dir);
        usb
    })
    .collect();
    let seen = doctor::analyze_watch(&trying);
    assert_eq!(
        seen.get("1-4").map(Vec::as_slice),
        Some(
            &[
                "not attached",
                "default",
                "not attached",
                "default",
                "not attached"
            ]
            .map(String::from)[..]
        )
    );
    assert_eq!(seen.len(), 1, "{seen:?}");
    let text = doctor::report(&trying, &KernelLog::Unreadable("not readable".into()));
    assert!(
        text.contains("while watched it went not attached -> default -> not attached -> default"),
        "{text}"
    );

    let dropped: Vec<Usb> = ["configured", "not attached"]
        .iter()
        .enumerate()
        .map(|(i, state)| with_port(&format!("drop{i}"), state, 0))
        .map(|(dir, usb)| {
            let _ = fs::remove_dir_all(dir);
            usb
        })
        .collect();
    assert!(doctor::analyze_watch(&dropped).contains_key("1-4"));

    let steady = vec![recorded(), recorded()];
    assert!(doctor::analyze_watch(&steady).is_empty());
}

#[test]
fn the_report_follows_the_failures_that_mean_the_board_was_not_seen() {
    assert!(doctor::board_not_seen(
        "no board 0708c973b00a37bc: no boot ROM with that serial and no storage gadget whose serial ends with it"
    ));
    assert!(doctor::board_not_seen(
        "no flasher for board 0708c973b00a37bc within 90 s (none on USB with its serial)"
    ));
    assert!(!doctor::board_not_seen("the read-back does not match"));
}
