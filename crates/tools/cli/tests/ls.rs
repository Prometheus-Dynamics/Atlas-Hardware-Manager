//! `atlas ls` and the board `atlas flash --image` picks when no `--device` is given, on a simulated USB bus (boot ROMs
//! attached) and a fake sysfs with a storage gadget's disk. Nothing here touches a board.
#![cfg(target_os = "linux")]

use std::fs;
use std::path::{Path, PathBuf};

use atlas_cli::ids::Ids;
use atlas_cli::ls::{self, Mode, PickError, Row};
use atlas_cli::sysfs::Host;
use atlas_usb::DeviceSummary;
use atlas_usb::sim::SimBus;

const ROM: (u16, u16) = (0x0a5c, 0x2712);
const GADGET: (u16, u16) = (0x0a5c, 0x0104);
const ROM_A: &str = "3b10f9c1";
const ROM_B: &str = "b00a37bc";
const GADGET_SERIAL: &str = "da0d98773b10f9c1";

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-cli-ls-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn host(root: &Path) -> Host {
    let host = Host {
        sys: root.join("sys"),
        dev: root.join("dev"),
        mountinfo: root.join("mountinfo"),
    };
    fs::create_dir_all(host.sys.join("block")).unwrap();
    fs::create_dir_all(&host.dev).unwrap();
    fs::write(&host.mountinfo, "").unwrap();
    host
}

/// A storage gadget on `port` with whole disk `sde`, as the kernel shows it.
fn gadget_on_sysfs(host: &Host, port: &str) {
    let device = host
        .sys
        .join(format!("devices/pci0000:00/0000:02:00.0/usb1/{port}"));
    let block = device.join(format!("{port}:1.0/host6/target6:0:0/6:0:0:0/block/sde"));
    fs::create_dir_all(&block).unwrap();
    fs::write(device.join("idVendor"), format!("{:04x}\n", GADGET.0)).unwrap();
    fs::write(device.join("idProduct"), format!("{:04x}\n", GADGET.1)).unwrap();
    fs::write(device.join("serial"), format!("{GADGET_SERIAL}\n")).unwrap();
    fs::write(block.join("size"), "16384\n").unwrap();
    fs::write(block.join("removable"), "1\n").unwrap();
    fs::create_dir_all(block.join("sde1")).unwrap();
    std::os::unix::fs::symlink(&block, host.sys.join("block/sde")).unwrap();
}

fn rom(port: &str, serial: &str) -> DeviceSummary {
    DeviceSummary::new(port, ROM.0, ROM.1).with_serial(serial)
}

async fn rows_of(host: &Host, bus: &SimBus) -> Vec<Row> {
    ls::discover(host, bus, &Ids::embedded())
        .await
        .expect("the bus lists")
}

#[tokio::test]
async fn one_board_in_usb_boot_is_the_pick_when_no_device_is_given() {
    let root = temp("one");
    let host = host(&root);
    let bus = SimBus::new();
    bus.attach(rom("1-4", ROM_A));
    let rows = rows_of(&host, &bus).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(ls::pick(&rows, None).expect("one board is picked"), ROM_A);
    fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn several_boards_refuse_the_pick_and_name_each_serial() {
    let root = temp("several");
    let host = host(&root);
    let bus = SimBus::new();
    bus.attach(rom("1-4", ROM_A));
    bus.attach(rom("1-5", ROM_B));
    let rows = rows_of(&host, &bus).await;
    let error = ls::pick(&rows, None).expect_err("two boards are not picked by chance");
    std::assert_matches!(error, PickError::Several(_), "{error:?}");
    let words = error.to_string();
    assert!(words.contains(ROM_A) && words.contains(ROM_B), "{words}");
    assert!(words.contains("--device"), "{words}");
    fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn device_picks_one_of_several() {
    let root = temp("device");
    let host = host(&root);
    let bus = SimBus::new();
    bus.attach(rom("1-4", ROM_A));
    bus.attach(rom("1-5", ROM_B));
    let rows = rows_of(&host, &bus).await;
    assert_eq!(ls::pick(&rows, Some(ROM_B)).expect("picked"), ROM_B);
    // A name is matched without regard to case, as the serial is printed in lower case.
    assert_eq!(
        ls::pick(&rows, Some(&ROM_A.to_uppercase())).expect("picked"),
        ROM_A
    );
    fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn an_unknown_device_is_refused_with_the_boards_seen() {
    let root = temp("unknown");
    let host = host(&root);
    let bus = SimBus::new();
    bus.attach(rom("1-4", ROM_A));
    let rows = rows_of(&host, &bus).await;
    let error = ls::pick(&rows, Some("ffff0000")).expect_err("no such board");
    std::assert_matches!(error, PickError::NotFound { .. }, "{error:?}");
    assert!(error.to_string().contains(ROM_A), "{error}");
    fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn no_board_says_how_to_put_one_in_usb_boot() {
    let root = temp("none");
    let host = host(&root);
    let bus = SimBus::new();
    let rows = rows_of(&host, &bus).await;
    assert!(rows.is_empty(), "{rows:?}");
    let error = ls::pick(&rows, None).expect_err("no board");
    std::assert_matches!(error, PickError::NoBoard, "{error:?}");
    assert!(error.to_string().contains("boot button"), "{error}");
    fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn a_storage_gadget_is_listed_and_can_be_picked() {
    let root = temp("gadget");
    let host = host(&root);
    gadget_on_sysfs(&host, "1-4");
    let bus = SimBus::new();
    let rows = rows_of(&host, &bus).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(
        matches!(&rows[0].mode, Mode::Gadget { disk } if disk == "sde"),
        "{rows:?}"
    );
    assert_eq!(rows[0].serial, GADGET_SERIAL);
    assert_eq!(ls::pick(&rows, None).expect("picked"), GADGET_SERIAL);
    fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn ls_says_each_board_in_plain_words_and_as_json() {
    let root = temp("text");
    let host = host(&root);
    let bus = SimBus::new();
    bus.attach(rom("1-4", ROM_A));
    let rows = rows_of(&host, &bus).await;
    let text = ls::text(&rows);
    assert!(text.contains(&format!("serial {ROM_A}")), "{text}");
    assert!(text.contains("port 1-4"), "{text}");
    assert!(text.contains("BCM2712"), "{text}");
    assert!(text.contains("atlas flash --image"), "{text}");
    let json = ls::json(&rows);
    assert_eq!(json["ok"], true);
    assert_eq!(json["boards"][0]["mode"], "boot_rom");
    assert_eq!(json["boards"][0]["serial"], ROM_A);
    assert_eq!(json["boards"][0]["port"], "1-4");
    assert!(json["boards"][0]["via"].is_null(), "{json}");
    let empty = ls::text(&[]);
    assert!(empty.contains("boot button"), "{empty}");
    fs::remove_dir_all(&root).ok();
}
