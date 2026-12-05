//! FLASHER-BOOT-RETRY's fail-before, from the logs of 2026-11-29 (logs/flasher/r1-status4.log and r2-status1.log):
//! a CM5's boot ROM (0a5c:2712, serial b00a37bc, on 1-4.1 behind one 05e3:0610 hub) takes the second stage and
//! resets, comes back as the second stage, and the first open of it fails ("refused by this host: hardware fault or
//! protocol violation"). The ROM is still on its port, so the boot is served again and finishes; before the fix the
//! boot stopped at that error. When the ROM has left the bus after an error, the error names the port and the hub
//! chain.
#![cfg(target_os = "linux")]

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use atlas_cli::boot_rom::boot_rom;
use atlas_cli::ids::Ids;
use atlas_cli::sysfs::{Host, hub_chain};
use atlas_usb::sim::{Answer, SimBus};
use atlas_usb::{DeviceSummary, UsbError};

const PORT: &str = "1-4.1";
const ROM_SERIAL: &str = "b00a37bc";

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn dir(name: &str) -> Dir {
    let path = std::env::temp_dir().join(format!("atlas-boot-rom-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    Dir(path)
}

/// A boot set as `atlas flash --lemnos-flasher` serves it: the second stage, config.txt and boot.img.
fn boot_set(root: &Dir) -> PathBuf {
    let set = root.0.join("set");
    fs::create_dir_all(set.join("2712")).unwrap();
    fs::write(set.join("2712/bootcode5.bin"), vec![9u8; 40_000]).unwrap();
    fs::write(set.join("config.txt"), b"boot_ramdisk=1").unwrap();
    fs::write(set.join("boot.img"), vec![3u8; 100]).unwrap();
    set
}

/// The sysfs of 1-4.1's chain: one Genesys hub on the computer's port 1-4.
fn host(root: &Dir) -> Host {
    let hub = root.0.join("sys/bus/usb/devices/1-4");
    fs::create_dir_all(&hub).unwrap();
    fs::write(hub.join("idVendor"), "05e3\n").unwrap();
    fs::write(hub.join("idProduct"), "0610\n").unwrap();
    Host {
        sys: root.0.join("sys"),
        dev: root.0.join("dev"),
        mountinfo: root.0.join("mountinfo"),
    }
}

fn rom() -> DeviceSummary {
    DeviceSummary::new(PORT, 0x0a5c, 0x2712).with_serial(ROM_SERIAL)
}

fn request(command: i32, name: &str) -> Answer {
    let mut message = command.to_le_bytes().to_vec();
    message.extend_from_slice(name.as_bytes());
    message.resize(260, 0);
    Answer::Data(message)
}

/// The second stage's six writes, then the ROM's reset.
fn second_stage_then_reset() -> Vec<Answer> {
    let mut answers = vec![Answer::Ok; 6];
    answers.push(Answer::Disconnect);
    answers
}

/// The second stage asks for its files and says it has everything.
fn file_server() -> Vec<Answer> {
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
    ]
}

fn refused() -> UsbError {
    UsbError::Access {
        message: "hardware fault or protocol violation".into(),
        fix: String::new(),
    }
}

#[tokio::test(start_paused = true)]
async fn the_second_stage_is_served_again_after_its_open_fails() {
    let root = dir("retry");
    let (set, host) = (boot_set(&root), host(&root));
    let bus = SimBus::new();
    bus.attach(rom());
    bus.script(PORT, second_stage_then_reset());
    let ids = Ids::embedded();
    let mut log = Vec::new();
    let mut say = |line| log.push(line);
    let (booted, ()) = tokio::join!(
        boot_rom(&host, &bus, &ids, ROM_SERIAL, &set, &mut say),
        async {
            // The ROM is back as the second stage (serial index 4, as the kernel logged), and its first open fails.
            tokio::time::sleep(Duration::from_secs(2)).await;
            bus.attach(rom());
            bus.set_serial_index(PORT, 4);
            bus.fail_opens(PORT, 1, refused());
            bus.script(PORT, file_server());
        }
    );
    drop(say);
    let log = log.join("\n");
    assert_eq!(booted, Ok(true), "{log}");
    assert!(log.contains("round 1: stopped"), "{log}");
    assert!(log.contains("serving it again"), "{log}");
    assert!(
        log.contains("round 2: FileSent { name: \"boot.img\""),
        "{log}"
    );
    assert!(log.contains("round 2: FileServerDone"), "{log}");
}

#[tokio::test(start_paused = true)]
async fn a_rom_gone_after_an_error_is_named_with_its_hub_chain() {
    let root = dir("gone");
    let (set, host) = (boot_set(&root), host(&root));
    let bus = SimBus::new();
    bus.attach(rom());
    bus.script(PORT, second_stage_then_reset());
    let ids = Ids::embedded();
    let mut log = Vec::new();
    let mut say = |line| log.push(line);
    let (booted, ()) = tokio::join!(
        boot_rom(&host, &bus, &ids, ROM_SERIAL, &set, &mut say),
        async {
            // The second stage's open fails, then the board leaves the bus (as Raze #2's port read "not attached").
            tokio::time::sleep(Duration::from_secs(2)).await;
            bus.attach(rom());
            bus.set_serial_index(PORT, 4);
            bus.fail_opens(PORT, 1, refused());
            tokio::time::sleep(Duration::from_millis(500)).await;
            bus.detach(PORT);
        }
    );
    let error = booted.unwrap_err();
    assert!(error.contains("the boot ROM left the bus"), "{error}");
    assert!(
        error.contains("port 1-4.1, behind 1 hub: 1-4 05e3:0610"),
        "{error}"
    );
}

/// logs/flasher/r2-status4.log and the kernel's timeline (2026-11-29, Raze #2 on 1-4.4.4.1): the second stage was
/// sent and the ROM reset (15:59:05.04), the next device never enumerated, and the board was back in its boot ROM,
/// same serial and port, at 15:59:13.52, 8.5 s later. Atlas had already said "left the bus" at 15:59:08. Now it waits
/// for the same serial, serves the returned ROM again, and the boot finishes.
#[tokio::test(start_paused = true)]
async fn a_rom_that_comes_back_within_20_s_is_served_again() {
    let root = dir("back");
    let (set, host) = (boot_set(&root), host(&root));
    let bus = SimBus::new();
    bus.attach(rom());
    bus.script(PORT, second_stage_then_reset());
    let ids = Ids::embedded();
    let mut log = Vec::new();
    let mut say = |line| log.push(line);
    let (booted, ()) = tokio::join!(
        boot_rom(&host, &bus, &ids, ROM_SERIAL, &set, &mut say),
        async {
            // The second stage comes up and its open fails, then it drops off the bus (device 61 never finished).
            tokio::time::sleep(Duration::from_millis(1300)).await;
            bus.attach(rom());
            bus.set_serial_index(PORT, 4);
            bus.fail_opens(PORT, 1, refused());
            tokio::time::sleep(Duration::from_millis(500)).await;
            bus.detach(PORT);
            // 8.5 s after the reset: the boot ROM again, serial index 3.
            tokio::time::sleep(Duration::from_millis(6700)).await;
            bus.attach(rom());
            bus.script(PORT, second_stage_then_reset());
            // This time the second stage comes up and serves.
            tokio::time::sleep(Duration::from_secs(2)).await;
            bus.attach(rom());
            bus.set_serial_index(PORT, 4);
            bus.script(PORT, file_server());
        }
    );
    drop(say);
    let log = log.join("\n");
    assert_eq!(booted, Ok(true), "{log}");
    assert!(
        log.contains("waiting up to 20 s for it to come back"),
        "{log}"
    );
    assert!(log.contains("FileServerDone"), "{log}");
}

#[test]
fn the_hub_chain_names_every_tier() {
    let root = dir("chain");
    let host = host(&root);
    for hub in ["3-4", "3-4.2", "3-4.2.1", "3-4.2.1.4", "3-4.2.1.4.4"] {
        let path = root.0.join("sys/bus/usb/devices").join(hub);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("idVendor"), "05e3\n").unwrap();
        fs::write(path.join("idProduct"), "0610\n").unwrap();
    }
    assert_eq!(
        hub_chain(&host, "3-4.2.1.4.4.1"),
        "port 3-4.2.1.4.4.1, behind 5 hubs: 3-4 05e3:0610, 3-4.2 05e3:0610, 3-4.2.1 05e3:0610, \
         3-4.2.1.4 05e3:0610, 3-4.2.1.4.4 05e3:0610"
    );
    assert_eq!(
        hub_chain(&host, "1-4"),
        "port 1-4, on the computer's own port"
    );
}
