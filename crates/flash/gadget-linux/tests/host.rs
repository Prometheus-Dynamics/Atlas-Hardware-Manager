//! The Linux gadget host as the app runs it: the flow brings the board as its target (`family:serial` on a USB port),
//! and the host finds the board's boot ROM or its gadget there by itself, then watches the first boot through the
//! app's look at its scan. On a fake host: a sysfs with a storage gadget on 1-4 (the ids and serials a CM5 gave this
//! PC on 2026-11-29), a `/dev` whose `sde` is a file this user may write, and a simulated USB bus.
#![cfg(target_os = "linux")]

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atlas_flash_flow::{Control, Flow, FlowEnd, FlowView, ImagePlan, StepError, Stream, Target};
use atlas_gadget_flash::{GadgetFlash, GadgetHost};
use atlas_gadget_linux::host::{Config, FirstBoot, LinuxGadgets};
use atlas_gadget_linux::ids::Ids;
use atlas_gadget_linux::sysfs::Host;
use atlas_gadget_linux::usbboot::Source;
use atlas_release::{Fetch, Reply};
use atlas_usb::DeviceSummary;
use atlas_usb::sim::SimBus;

const ROM: (u16, u16) = (0x0a5c, 0x2712);
const GADGET: (u16, u16) = (0x0a5c, 0x0104);
const ROM_SERIAL: &str = "3b10f9c1";
const GADGET_SERIAL: &str = "da0d98773b10f9c1";
const DISK_BYTES: u64 = 8 << 20;

struct Fake {
    root: PathBuf,
    host: Host,
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A host with no gadget yet; [`gadget_up`] brings it.
fn fake(name: &str) -> Fake {
    let root =
        std::env::temp_dir().join(format!("atlas-gadget-linux-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let host = Host {
        sys: root.join("sys"),
        dev: root.join("dev"),
        mountinfo: root.join("mountinfo"),
    };
    fs::create_dir_all(host.sys.join("block")).unwrap();
    fs::create_dir_all(&host.dev).unwrap();
    fs::write(
        &host.mountinfo,
        "22 1 259:3 / / rw,relatime - btrfs /dev/nvme0n1p3 rw\n",
    )
    .unwrap();
    Fake { root, host }
}

/// The board's storage gadget up on `port`: its USB device, its whole disk `sde` and the node.
fn gadget_up(fake: &Fake, port: &str) {
    let sys = &fake.host.sys;
    let device = sys.join(format!("devices/pci0000:00/0000:02:00.0/usb1/{port}"));
    let block = device.join(format!("{port}:1.0/host6/target6:0:0/6:0:0:0/block/sde"));
    fs::create_dir_all(&block).unwrap();
    fs::write(device.join("idVendor"), format!("{:04x}\n", GADGET.0)).unwrap();
    fs::write(device.join("idProduct"), format!("{:04x}\n", GADGET.1)).unwrap();
    fs::write(device.join("serial"), format!("{GADGET_SERIAL}\n")).unwrap();
    fs::write(block.join("size"), format!("{}\n", DISK_BYTES / 512)).unwrap();
    fs::write(block.join("removable"), "1\n").unwrap();
    std::os::unix::fs::symlink(&block, sys.join("block/sde")).unwrap();
    let node = fs::File::create(fake.host.dev.join("sde")).unwrap();
    node.set_len(DISK_BYTES).unwrap();
}

fn ids() -> Ids {
    Ids {
        roms: vec![(ROM.0, ROM.1, atlas_rpiboot::Chip::Bcm2712)],
        gadgets: vec![GADGET],
    }
}

/// A network that is never there: the boot files come from a folder.
struct NoNetwork;

#[async_trait::async_trait]
impl Fetch for NoNetwork {
    async fn get(&self, url: &str, _offset: u64) -> Result<Reply, String> {
        Err(format!("no network in this test ({url})"))
    }
}

/// The app's look at its scan, scripted: the board answers running `slot` from `seen` on, and every `since` it was
/// asked with is kept.
#[derive(Default)]
struct Scan {
    seen: Mutex<Option<(String, Instant)>>,
    asked: Mutex<Vec<Instant>>,
}

impl Scan {
    fn answers(&self, slot: &str) {
        *self.seen.lock().unwrap() = Some((slot.to_owned(), Instant::now()));
    }
}

impl FirstBoot for Scan {
    fn running(&self, _target: &Target, slot: &str, since: Instant) -> Option<String> {
        self.asked.lock().unwrap().push(since);
        let seen = self.seen.lock().unwrap().clone()?;
        (seen.0 == slot && seen.1 >= since).then(|| format!("the board answers running {slot}"))
    }
}

fn host_with_wipe(fake: &Fake, bus: Arc<SimBus>, scan: Arc<Scan>, wipe: bool) -> Arc<LinuxGadgets> {
    Arc::new(LinuxGadgets::new(
        fake.host.clone(),
        ids(),
        Config {
            family: "rpi".into(),
            label: "Raspberry Pi USB boot".into(),
            boot_files: Source::Folder(fake.root.join("no-boot-files")),
            fetch: Arc::new(NoNetwork),
            // The console restart is the CLI's tested path; here the restart is not typed.
            restart: false,
            wipe,
            first_boot: Some(scan),
        },
        Some(bus),
    ))
}

fn host(fake: &Fake, bus: Arc<SimBus>, scan: Arc<Scan>) -> Arc<LinuxGadgets> {
    host_with_wipe(fake, bus, scan, false)
}

fn target(port: &str) -> Target {
    Target {
        key: format!("rpi:{ROM_SERIAL}"),
        board: String::new(),
        family: "rpi".into(),
        port: port.into(),
    }
}

fn rom_on(bus: &SimBus, port: &str, serial: &str) {
    bus.attach(DeviceSummary::new(port, ROM.0, ROM.1).with_serial(serial));
}

fn quiet() -> impl Fn(String) + Send + Sync {
    |_| {}
}

#[tokio::test]
async fn a_gadget_already_up_on_the_targets_port_is_used_and_nothing_is_sent() {
    let fake = fake("up");
    gadget_up(&fake, "1-4");
    let gadgets = host(&fake, Arc::new(SimBus::new()), Arc::default());
    let say = quiet();
    assert!(gadgets.boot(&target("1-4"), &say).await.unwrap().is_none());
    let found = gadgets.gadget(&target("1-4")).await.unwrap().unwrap();
    assert_eq!((found.name.as_str(), found.port.as_str()), ("sde", "1-4"));
    // On another port it is not this board's.
    assert_eq!(gadgets.gadget(&target("1-5")).await.unwrap(), None);
}

#[tokio::test]
async fn with_no_boot_rom_and_no_gadget_step_3_tries_again_saying_how_to_put_the_board_in_usb_boot()
{
    let fake = fake("none");
    let bus = Arc::new(SimBus::new());
    // A boot ROM on the port with another board's serial, and this board's serial on another port: neither is it.
    rom_on(&bus, "1-4", "0badc0de");
    rom_on(&bus, "1-5", ROM_SERIAL);
    let gadgets = host(&fake, bus, Arc::default());
    let say = quiet();
    match gadgets.boot(&target("1-4"), &say).await {
        Err(StepError::Again(words)) => {
            assert!(
                words.contains(&format!("no boot ROM with serial {ROM_SERIAL} on USB 1-4"))
                    && words.contains("boot button"),
                "{words}"
            );
        }
        other => panic!("expected a try again, got {other:?}"),
    }
}

#[tokio::test]
async fn the_targets_boot_rom_is_booted_with_the_storage_gadgets_boot_files() {
    let fake = fake("rom");
    let bus = Arc::new(SimBus::new());
    rom_on(&bus, "1-4", ROM_SERIAL);
    let gadgets = host(&fake, bus, Arc::default());
    let lines = Mutex::new(Vec::new());
    let say = |line: String| lines.lock().unwrap().push(line);
    // The folder has no boot files, so the boot stops there: waiting for the person, naming the folder.
    match gadgets.boot(&target("1-4"), &say).await {
        Err(StepError::Refused(words)) => assert!(words.contains("no-boot-files"), "{words}"),
        other => panic!("expected the boot files refused, got {other:?}"),
    }
    let lines = lines.into_inner().unwrap();
    assert!(
        lines[0].starts_with(&format!(
            "board: BCM2712 boot ROM on USB 1-4 (serial {ROM_SERIAL}): booting the storage gadget from"
        )),
        "{lines:?}"
    );
}

#[tokio::test]
async fn through_the_flow_the_board_is_written_read_back_and_booted_only_once_seen_after_its_restart()
 {
    let fake = fake("flow");
    gadget_up(&fake, "1-4");
    let scan = Arc::new(Scan::default());
    // The board was seen running the slot before this flash: that is not its first boot.
    scan.answers("slot-a");
    let started = Instant::now();
    let gadgets = host(&fake, Arc::new(SimBus::new()), Arc::clone(&scan));
    let data: Vec<u8> = (0..(1usize << 20)).map(|i| (i * 7 % 251) as u8).collect();
    let image = fake.root.join("board.img");
    fs::write(&image, &data).unwrap();
    let plan = ImagePlan {
        file: image.display().to_string(),
        board: String::new(),
        slot: "slot-a".into(),
        raw_size: 0,
        sha256: String::new(),
        stream: Stream::Raw,
        signature: None,
    };
    let flash = GadgetFlash::with_wait(
        gadgets,
        Duration::from_millis(200),
        Duration::from_millis(20),
    );
    let observer = |_: &FlowView| {};
    let flow = Flow::new(
        target("1-4"),
        plan,
        flash.clone(),
        flash.clone(),
        flash,
        Arc::new(observer),
    )
    .with_backoff(Duration::from_millis(20), Duration::from_millis(50));
    let control = Control::new();
    let run = tokio::spawn(async move { flow.run(&control).await });
    // The watch asks, and is not answered by the old sighting.
    let asked = loop {
        if let Some(&since) = scan.asked.lock().unwrap().first() {
            break since;
        }
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the first boot was never asked about"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    assert!(
        asked > started,
        "the first boot is counted from the restart, not before the flash"
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        !run.is_finished(),
        "a sighting from before the restart ended the flash"
    );
    // Now the board answers running the slot.
    scan.answers("slot-a");
    let end = tokio::time::timeout(Duration::from_secs(20), run)
        .await
        .expect("the flow ends once the board answers")
        .unwrap();
    match end {
        FlowEnd::Booted { slot, words } => {
            assert_eq!(slot, "slot-a");
            assert!(words.contains("answers running slot-a"), "{words}");
        }
        other => panic!("expected booted, got {other:?}"),
    }
    let written = fs::read(fake.host.dev.join("sde")).unwrap();
    assert_eq!(&written[..data.len()], data.as_slice());
}

#[tokio::test]
async fn opt_in_wipe_zeroes_residual_storage_on_linux_gadget_host() {
    let fake = fake("flow-wipe");
    gadget_up(&fake, "1-4");
    // Pre-fill the fake eMMC with non-zero residual data (including end-of-disk bytes).
    let dev_path = fake.host.dev.join("sde");
    let disk_len = fs::metadata(&dev_path).unwrap().len();
    fs::write(&dev_path, vec![0x5Au8; usize::try_from(disk_len).unwrap()]).unwrap();

    let scan = Arc::new(Scan::default());
    let gadgets = host_with_wipe(&fake, Arc::new(SimBus::new()), Arc::clone(&scan), true);
    let data: Vec<u8> = (0..(1usize << 20)).map(|i| (i * 11 % 251) as u8).collect();
    let image = fake.root.join("compact.img");
    fs::write(&image, &data).unwrap();
    let plan = ImagePlan {
        file: image.display().to_string(),
        board: String::new(),
        slot: "slot-a".into(),
        raw_size: 0,
        sha256: String::new(),
        stream: Stream::Raw,
        signature: None,
    };
    let flash = GadgetFlash::with_wait(
        Arc::clone(&gadgets),
        Duration::from_millis(200),
        Duration::from_millis(20),
    );
    let flow = Flow::new(
        target("1-4"),
        plan,
        flash.clone(),
        flash.clone(),
        flash,
        Arc::new(|_: &FlowView| {}),
    )
    .with_backoff(Duration::from_millis(20), Duration::from_millis(50));
    let control = Control::new();
    let run = tokio::spawn(async move { flow.run(&control).await });
    loop {
        if !scan.asked.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    scan.answers("slot-a");
    let end = tokio::time::timeout(Duration::from_secs(20), run)
        .await
        .expect("wipe flow completes")
        .unwrap();
    std::assert_matches!(end, FlowEnd::Booted { .. }, "{end:?}");

    let written = fs::read(&dev_path).unwrap();
    assert_eq!(&written[..data.len()], data.as_slice());
    assert!(
        written[data.len()..].iter().all(|&b| b == 0),
        "residual eMMC bytes past compact image were not zeroed"
    );
    assert_eq!(
        gadgets.learnt().written.as_ref().unwrap().wiped_bytes,
        disk_len - data.len() as u64
    );
}

#[test]
fn wipe_tail_file_honors_cancellation() {
    let dir = std::env::temp_dir().join(format!("atlas-wipe-cancel-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("disk.img");
    fs::write(&path, vec![0xCCu8; 65_536]).unwrap();
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(true);
    let res = atlas_gadget_linux::host::wipe_tail_file(
        &file,
        &path,
        4096,
        65_536,
        &|_| {},
        &|_| {},
        &cancel,
    );
    std::assert_matches!(res, Err(StepError::Cancelled));
    assert!(fs::read(&path).unwrap()[4096..].iter().all(|&b| b == 0xCC));
    let _ = fs::remove_dir_all(&dir);
}
