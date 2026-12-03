//! `atlas flash` on a fake host: a sysfs with the storage gadget a CM5's boot ROM became (the ids, port and serials
//! this PC's kernel logged on 2026-11-29: boot ROM 0a5c:2712 serial 3b10f9c1 on 1-4, then gadget 0a5c:0104 serial
//! da0d98773b10f9c1 on 1-4, its disk `sde`, removable), a `/dev` whose `sde` is a file, and a mount table.
//!
//! FLASH-NO-ROOT's fail-before: the node as the stock system leaves it to this user (root:disk 0660, which a user
//! outside `disk` cannot open; a file this user may only read stands in for it) refuses the write, names the udev
//! rule, and writes nothing. With the access the rule gives, the same run writes, reads back and matches.
#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use atlas_cli::flash::{self, Backup, Options};
use atlas_cli::ids::Ids;
use atlas_cli::sysfs::{self, Host};
use sha2::{Digest, Sha256};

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
        let _ = fs::set_permissions(self.host.dev.join("sde"), fs::Permissions::from_mode(0o600));
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-cli-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A USB device at `port` with `ids` and `serial`, carrying whole disk `disk` of `bytes`, and its console.
fn usb_disk(sys: &Path, port: &str, ids: (u16, u16), serial: &str, disk: &str, bytes: u64) {
    let device = sys.join(format!("devices/pci0000:00/0000:02:00.0/usb1/{port}"));
    let block = device.join(format!("{port}:1.0/host6/target6:0:0/6:0:0:0/block/{disk}"));
    fs::create_dir_all(&block).unwrap();
    fs::write(device.join("idVendor"), format!("{:04x}\n", ids.0)).unwrap();
    fs::write(device.join("idProduct"), format!("{:04x}\n", ids.1)).unwrap();
    fs::write(device.join("serial"), format!("{serial}\n")).unwrap();
    fs::write(block.join("size"), format!("{}\n", bytes / 512)).unwrap();
    fs::write(block.join("removable"), "1\n").unwrap();
    fs::create_dir_all(block.join(format!("{disk}1"))).unwrap();
    fs::create_dir_all(sys.join("block")).unwrap();
    std::os::unix::fs::symlink(&block, sys.join("block").join(disk)).unwrap();
}

fn fake(name: &str) -> Fake {
    let root = temp(name);
    let host = Host {
        sys: root.join("sys"),
        dev: root.join("dev"),
        mountinfo: root.join("mountinfo"),
    };
    usb_disk(&host.sys, "1-4", GADGET, GADGET_SERIAL, "sde", DISK_BYTES);
    fs::create_dir_all(host.dev.join("disk/by-id")).unwrap();
    let node = host.dev.join("sde");
    let file = fs::File::create(&node).unwrap();
    file.set_len(DISK_BYTES).unwrap();
    std::os::unix::fs::symlink(
        "../../sde",
        host.dev.join("disk/by-id").join(format!(
            "usb-mmcblk0_Raspberry_Pi_multi-function_USB_device_{GADGET_SERIAL}-0:0"
        )),
    )
    .unwrap();
    fs::write(
        &host.mountinfo,
        "22 1 259:3 / / rw,relatime - btrfs /dev/nvme0n1p3 rw\n",
    )
    .unwrap();
    Fake { root, host }
}

fn ids() -> Ids {
    Ids {
        roms: vec![(0x0a5c, 0x2712, atlas_rpiboot::Chip::Bcm2712)],
        gadgets: vec![GADGET],
    }
}

fn options(image: Option<PathBuf>, backup: Option<Backup>) -> Options {
    Options {
        image,
        board: ROM_SERIAL.into(),
        sha256: None,
        boot_files: atlas_cli::usbboot::Source::Folder(PathBuf::from("/nonexistent")),
        restart: false,
        wipe: false,
        backup,
        gadget_timeout: std::time::Duration::from_secs(1),
    }
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn image(root: &Path, len: usize) -> (PathBuf, Vec<u8>) {
    let data: Vec<u8> = (0..len).map(|i| (i * 7 % 251) as u8).collect();
    let path = root.join("board.img");
    fs::write(&path, &data).unwrap();
    (path, data)
}

fn mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// No real bus: a board already up as its storage gadget is found by its serial's tail, with no boot.
async fn found(fake: &Fake) -> sysfs::GadgetDisk {
    let bus = atlas_usb::sim::SimBus::new();
    let mut lines = Vec::new();
    let disk = flash::gadget(
        &fake.host,
        &bus,
        &ids(),
        &options(None, None),
        &mut |line| lines.push(line),
    )
    .await
    .unwrap();
    assert!(lines[0].contains("already up"), "{lines:?}");
    disk
}

#[tokio::test]
async fn the_boot_roms_serial_finds_its_gadget_by_the_serials_tail() {
    let fake = fake("serial");
    let disk = found(&fake).await;
    assert_eq!((disk.name.as_str(), disk.port.as_str()), ("sde", "1-4"));
    assert_eq!(disk.size_bytes, DISK_BYTES);
}

#[test]
fn fail_before_without_the_rules_access_the_write_is_refused_and_nothing_is_written() {
    let fake = fake("no-access");
    let disk = sysfs::for_board(&fake.host, &[GADGET], Some("1-4"), ROM_SERIAL)
        .unwrap()
        .unwrap();
    let (img, _) = image(&fake.root, 1 << 20);
    // The node as a stock system gives it to a user outside `disk`: no write.
    mode(&disk.node, 0o400);
    let mut lines = Vec::new();
    let error = flash::write(
        &fake.host,
        &ids(),
        &disk,
        &options(Some(img), None),
        &mut |line| lines.push(line),
    )
    .unwrap_err();
    assert!(error.contains("no permission to open"), "{error}");
    assert!(error.contains("61-atlas-flash.rules"), "{error}");
    mode(&disk.node, 0o600);
    assert!(
        fs::read(&disk.node).unwrap().iter().all(|b| *b == 0),
        "nothing was written"
    );
    assert!(
        lines.iter().all(|line| !line.starts_with("write: done")),
        "{lines:?}"
    );
}

#[test]
fn with_the_rules_access_the_write_is_read_back_whole_and_matches() {
    let fake = fake("write");
    let disk = sysfs::for_board(&fake.host, &[GADGET], Some("1-4"), ROM_SERIAL)
        .unwrap()
        .unwrap();
    let (img, data) = image(&fake.root, (3 << 20) + 512);
    mode(&disk.node, 0o600);
    let mut opts = options(Some(img), None);
    opts.sha256 = Some(sha256(&data));
    let mut lines = Vec::new();
    let outcome = flash::write(&fake.host, &ids(), &disk, &opts, &mut |line| {
        lines.push(line)
    })
    .unwrap();
    assert_eq!(outcome.bytes, data.len() as u64);
    assert_eq!(outcome.sha256, sha256(&data));
    assert_eq!(outcome.read_back_sha256, outcome.sha256);
    let written = fs::read(&disk.node).unwrap();
    assert_eq!(&written[..data.len()], &data[..]);
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("verify:") && line.ends_with("matches")),
        "{lines:?}"
    );
}

#[test]
fn an_image_that_is_not_the_one_named_fails_its_sha256() {
    let fake = fake("wrong-sha");
    let disk = sysfs::for_board(&fake.host, &[GADGET], Some("1-4"), ROM_SERIAL)
        .unwrap()
        .unwrap();
    let (img, _) = image(&fake.root, 1 << 20);
    let mut opts = options(Some(img), None);
    opts.sha256 = Some("00".repeat(32));
    let error = flash::write(&fake.host, &ids(), &disk, &opts, &mut |_| {}).unwrap_err();
    assert!(error.contains("not the image named"), "{error}");
}

#[test]
fn the_read_back_hashes_what_the_node_holds_now() {
    // The read-back reads the node again: a node that is a different file from the one written stands in for a
    // medium that did not keep what it was sent. Built directly on the read-back.
    let fake = fake("read-back");
    let disk = sysfs::for_board(&fake.host, &[GADGET], Some("1-4"), ROM_SERIAL)
        .unwrap()
        .unwrap();
    fs::write(&disk.node, vec![1u8; 4096]).unwrap();
    let back = flash::read_back(&disk, 4096).unwrap();
    assert_eq!(back, sha256(&[1u8; 4096]));
    assert_ne!(back, sha256(&[0u8; 4096]));
}

#[test]
fn only_the_gadget_on_the_boot_roms_port_with_its_serial_is_taken() {
    let fake = fake("refuse");
    // Another board's gadget on another port, and a USB stick: neither is this board's.
    usb_disk(
        &fake.host.sys,
        "1-5",
        GADGET,
        "11112222aaaabbbb",
        "sdf",
        DISK_BYTES,
    );
    usb_disk(
        &fake.host.sys,
        "3-1",
        (0x0781, 0x5581),
        "4C530001",
        "sdg",
        DISK_BYTES,
    );
    assert!(
        sysfs::for_board(&fake.host, &[GADGET], Some("1-5"), ROM_SERIAL)
            .unwrap()
            .is_none()
    );
    assert!(
        sysfs::for_board(&fake.host, &[GADGET], Some("1-4"), "aaaabbbb")
            .unwrap()
            .is_none()
    );
    assert_eq!(
        sysfs::for_board(&fake.host, &[GADGET], None, "aaaabbbb")
            .unwrap()
            .unwrap()
            .name,
        "sdf"
    );
    // A by-id link to the stick is refused: Atlas writes only a gadget it can tie to a board.
    fs::File::create(fake.host.dev.join("sdg")).unwrap();
    std::os::unix::fs::symlink(
        "../../sdg",
        fake.host
            .dev
            .join("disk/by-id/usb-SanDisk_Cruzer_4C530001-0:0"),
    )
    .unwrap();
    let error = sysfs::by_id(&fake.host, &[GADGET], "usb-SanDisk_Cruzer_4C530001-0:0").unwrap_err();
    assert!(error.contains("not a board's storage gadget"), "{error}");
    let ok = sysfs::by_id(
        &fake.host,
        &[GADGET],
        &format!("usb-mmcblk0_Raspberry_Pi_multi-function_USB_device_{GADGET_SERIAL}-0:0"),
    )
    .unwrap();
    assert_eq!(ok.name, "sde");
}

#[test]
fn a_mounted_gadget_is_not_written() {
    let fake = fake("mounted");
    let disk = sysfs::for_board(&fake.host, &[GADGET], Some("1-4"), ROM_SERIAL)
        .unwrap()
        .unwrap();
    fs::write(
        &fake.host.mountinfo,
        "22 1 259:3 / / rw - btrfs /dev/nvme0n1p3 rw\n90 22 8:65 / /run/media/u/boot rw - vfat /dev/sde1 rw\n",
    )
    .unwrap();
    let (img, _) = image(&fake.root, 1 << 20);
    let error = flash::write(
        &fake.host,
        &ids(),
        &disk,
        &options(Some(img), None),
        &mut |_| {},
    )
    .unwrap_err();
    assert!(error.contains("mounted at /run/media/u/boot"), "{error}");
    assert!(fs::read(&disk.node).unwrap().iter().all(|b| *b == 0));
}

/// An MBR disk: p1 FAT-typed holding [`p1_bytes`], an extended p2 holding logical p5 (ext4 "lemnos-data" with `app/stereo`).
fn data_disk(fake: &Fake) -> Vec<u8> {
    let src = fake.root.join("src");
    fs::create_dir_all(src.join("app/stereo/calib")).unwrap();
    fs::write(src.join("app/stereo/left.yaml"), "fx: 612.5\n").unwrap();
    fs::write(src.join("app/stereo/calib/pair.bin"), vec![9u8; 5000]).unwrap();
    fs::write(src.join("top.txt"), "top\n").unwrap();
    let fsimg = fake.root.join("data.ext4");
    let status = std::process::Command::new("mke2fs")
        .args(["-q", "-F", "-t", "ext4", "-L", "lemnos-data", "-d"])
        .arg(&src)
        .arg(&fsimg)
        .arg("4M")
        .status()
        .expect("mke2fs (e2fsprogs) runs");
    assert!(status.success());
    let fs_bytes = fs::read(&fsimg).unwrap();
    let mut disk = vec![0u8; DISK_BYTES as usize];
    let entry = |sector: &mut [u8], slot: usize, kind: u8, start: u32, count: u32| {
        let e = &mut sector[446 + slot * 16..446 + (slot + 1) * 16];
        e[4] = kind;
        e[8..12].copy_from_slice(&start.to_le_bytes());
        e[12..16].copy_from_slice(&count.to_le_bytes());
        sector[510] = 0x55;
        sector[511] = 0xaa;
    };
    entry(&mut disk[..512], 0, 0x0c, 2048, 2048);
    disk[2048 * 512..4096 * 512].copy_from_slice(&p1_bytes());
    // The extended partition from sector 4096; its first boot record there, its logical partition 2048 after it.
    entry(&mut disk[..512], 1, 0x05, 4096, 12288);
    entry(
        &mut disk[4096 * 512..4097 * 512],
        0,
        0x83,
        2048,
        (fs_bytes.len() / 512) as u32,
    );
    disk[6144 * 512..6144 * 512 + fs_bytes.len()].copy_from_slice(&fs_bytes);
    disk
}

/// p1's bytes in [`data_disk`]: a pattern no other region holds, so a copy of the wrong range is seen.
fn p1_bytes() -> Vec<u8> {
    (0..2048 * 512u32).map(|i| (i % 251) as u8 ^ 0x5a).collect()
}

#[test]
fn the_backup_mode_never_writes_and_copies_with_sha256s() {
    let fake = fake("backup");
    let disk = sysfs::for_board(&fake.host, &[GADGET], Some("1-4"), ROM_SERIAL)
        .unwrap()
        .unwrap();
    fs::write(&disk.node, data_disk(&fake)).unwrap();
    let before = sha256(&fs::read(&disk.node).unwrap());
    // Read-only to this user: any open for writing fails, so a write could not have happened unseen.
    mode(&disk.node, 0o400);
    let dest = fake.root.join("backup");
    let backup = Backup {
        dest: dest.clone(),
        path: "/data/app/stereo".into(),
        label: "lemnos-data".into(),
        part: None,
    };
    let mut lines = Vec::new();
    let outcome = flash::backup(&disk, &backup, &mut |line| lines.push(line)).unwrap();
    assert_eq!(outcome.backup_files, 2, "{lines:?}");
    assert!(
        !dest.join(flash::BOOT_RAW).exists(),
        "one directory takes no p1"
    );
    assert_eq!(
        fs::read_to_string(dest.join("stereo/left.yaml")).unwrap(),
        "fx: 612.5\n"
    );
    let sums = fs::read_to_string(dest.join("SHA256SUMS")).unwrap();
    assert!(
        sums.contains(&format!("{}  stereo/calib/pair.bin", sha256(&[9u8; 5000]))),
        "{sums}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("p5 (ext4 \"lemnos-data\"")),
        "{lines:?}"
    );
    mode(&disk.node, 0o600);
    assert_eq!(
        sha256(&fs::read(&disk.node).unwrap()),
        before,
        "the disk is unchanged"
    );

    // All of /data, by the partition's number.
    mode(&disk.node, 0o400);
    let all = Backup {
        dest: fake.root.join("all"),
        path: "/data".into(),
        label: String::new(),
        part: Some(5),
    };
    let outcome = flash::backup(&disk, &all, &mut |_| {}).unwrap();
    // The three files of /data and p1 raw, byte for byte, in the sha256s.
    assert_eq!(outcome.backup_files, 4);
    assert_eq!(
        fs::read(fake.root.join("all").join(flash::BOOT_RAW)).unwrap(),
        p1_bytes()
    );
    let sums = fs::read_to_string(fake.root.join("all/SHA256SUMS")).unwrap();
    assert!(
        sums.contains(&format!("{}  {}", sha256(&p1_bytes()), flash::BOOT_RAW)),
        "{sums}"
    );
    assert_eq!(
        fs::read_to_string(fake.root.join("all/top.txt")).unwrap(),
        "top\n"
    );
    // An existing destination is never written into.
    let error = flash::backup(&disk, &all, &mut |_| {}).unwrap_err();
    assert!(error.contains("exists already"), "{error}");
    mode(&disk.node, 0o600);
    assert_eq!(sha256(&fs::read(&disk.node).unwrap()), before);
}

/// The packaged rule, applied to the gadget's disk as udev would: the matches this rule uses (`==` with `|`
/// alternatives on SUBSYSTEM, ENV{}, ATTR{} of the device and ATTRS{} of it or a parent), then its TAG+= and ENV{}=.
fn rule_tags(
    rules: &str,
    subsystem: &str,
    devtype: &str,
    attrs: &[(&str, &str)],
) -> (Vec<String>, Vec<String>) {
    let (mut tags, mut env) = (Vec::new(), Vec::new());
    for line in rules
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let mut matched = true;
        for part in line.split(", ") {
            if let Some((key, value)) = part.split_once("==") {
                let value = value.trim_matches('"');
                let have: Option<String> = match key {
                    "SUBSYSTEM" => Some(subsystem.into()),
                    "ENV{DEVTYPE}" => Some(devtype.into()),
                    _ => key
                        .strip_prefix("ATTRS{")
                        .or_else(|| key.strip_prefix("ATTR{"))
                        .and_then(|k| k.strip_suffix('}'))
                        .and_then(|k| {
                            attrs
                                .iter()
                                .find(|(name, _)| *name == k)
                                .map(|(_, v)| v.to_string())
                        }),
                };
                if !have.is_some_and(|have| value.split('|').any(|alt| alt == have)) {
                    matched = false;
                }
            }
        }
        if matched {
            for part in line.split(", ") {
                if let Some(tag) = part.strip_prefix("TAG+=") {
                    tags.push(tag.trim_matches('"').to_string());
                } else if let Some(rest) = part.strip_prefix("ENV{")
                    && let Some((key, value)) = rest.split_once("}=")
                {
                    env.push(format!("{key}={}", value.trim_matches('"')));
                }
            }
        }
    }
    (tags, env)
}

fn rule_file() -> String {
    fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../apps/desktop/src-tauri/bundle/linux/61-atlas-flash.rules"
    ))
    .unwrap()
}

#[test]
fn fail_before_the_rules_this_host_had_give_the_gadgets_disk_to_no_user_and_the_packaged_rule_does()
{
    let gadget_attrs = [("idVendor", "0a5c"), ("idProduct", "0104")];
    // What this PC had before (Atlas dev's 60-atlas-usbboot.rules, copied from /usr/lib/udev/rules.d on
    // 2026-11-29): the boot ROM and the gadget's console, not its disk. Next shipped no rule at all.
    let before = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/dev-60-atlas-usbboot.rules"
    ))
    .unwrap();
    assert!(
        !rule_tags(&before, "block", "disk", &gadget_attrs)
            .0
            .contains(&"uaccess".to_string())
    );
    assert!(
        rule_tags(&before, "tty", "", &gadget_attrs)
            .0
            .contains(&"uaccess".to_string())
    );

    let rule = rule_file();
    let (tags, env) = rule_tags(&rule, "block", "disk", &gadget_attrs);
    assert!(
        tags.contains(&"uaccess".to_string()),
        "the gadget's disk: {tags:?}"
    );
    assert!(env.contains(&"UDISKS_IGNORE=1".to_string()), "{env:?}");
    // Its partitions are kept from udisks but not handed to the user; a USB stick gets nothing.
    let (tags, env) = rule_tags(&rule, "block", "partition", &gadget_attrs);
    assert!(!tags.contains(&"uaccess".to_string()) && env.contains(&"UDISKS_IGNORE=1".to_string()));
    let stick = [("idVendor", "0781"), ("idProduct", "5581")];
    assert_eq!(rule_tags(&rule, "block", "disk", &stick), (vec![], vec![]));
    assert!(
        rule_tags(
            &rule,
            "usb",
            "usb_device",
            &[("idVendor", "0a5c"), ("idProduct", "2712")]
        )
        .0
        .contains(&"uaccess".to_string())
    );
    assert!(
        rule_tags(&rule, "tty", "", &gadget_attrs)
            .0
            .contains(&"uaccess".to_string())
    );
}

#[test]
fn the_rule_names_exactly_the_catalogs_boot_roms_and_storage_gadgets() {
    let ids = Ids::embedded();
    assert!(!ids.roms.is_empty() && !ids.gadgets.is_empty(), "{ids:?}");
    let rule = rule_file();
    for (vendor, product, _) in &ids.roms {
        let line =
            format!("ATTR{{idVendor}}==\"{vendor:04x}\", ATTR{{idProduct}}==\"{product:04x}\"");
        assert!(
            rule.contains(&line),
            "the rule lacks boot ROM {vendor:04x}:{product:04x}"
        );
    }
    for (vendor, product) in &ids.gadgets {
        let line =
            format!("ATTRS{{idVendor}}==\"{vendor:04x}\", ATTRS{{idProduct}}==\"{product:04x}\"");
        assert!(
            rule.contains(&line),
            "the rule lacks gadget {vendor:04x}:{product:04x}"
        );
    }
    // The rule is rendered from the catalog's ids (atlas-catalog's udev module), held to it by atlas-catalog's
    // tests: it names more than this path's ids (every boot ROM Atlas flashes from), never fewer.
    if let Ok(output) = std::process::Command::new("udevadm")
        .args(["verify", "--no-style"])
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../apps/desktop/src-tauri/bundle/linux/61-atlas-flash.rules"
        ))
        .output()
    {
        assert!(
            output.status.success(),
            "udevadm verify: {}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
}

// ----- `atlas flash` through the flash flow (ruling A, 2026-11-30) ----------------------------------------------------

/// The flow's run on `fake`, as `atlas flash` makes it: its printed lines and its result.
async fn through_flow(
    fake: &Fake,
    opts: &Options,
) -> (Vec<String>, Result<flash::Outcome, String>) {
    let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let said = std::sync::Arc::clone(&lines);
    // A run that waits for a person instead of ending (a failure that did not end it) fails here, not hangs.
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        flash::flash_through_flow(
            &fake.host,
            std::sync::Arc::new(atlas_usb::sim::SimBus::new()),
            &ids(),
            opts,
            std::sync::Arc::new(move |line: String| said.lock().unwrap().push(line)),
        ),
    )
    .await
    .expect("atlas flash ends by itself");
    let lines = lines.lock().unwrap().clone();
    (lines, result)
}

/// A line with its timings taken out ("in 0 s", "after 1 s"), so two runs compare.
fn untimed(line: &str) -> String {
    let mut out = String::new();
    let mut digits = false;
    for c in line.chars() {
        if c.is_ascii_digit() {
            if !digits {
                out.push('#');
            }
            digits = true;
        } else {
            digits = false;
            out.push(c);
        }
    }
    out
}

#[tokio::test]
async fn through_the_flow_atlas_flash_prints_the_same_lines_and_reports_the_same_outcome_as_before()
{
    let (before_fake, flow_fake) = (fake("before-flow"), fake("through-flow"));
    let (img, data) = image(&before_fake.root, (3 << 20) + 512);
    let mut opts = options(Some(img), None);
    opts.sha256 = Some(sha256(&data));

    let mut before = Vec::new();
    let disk = flash::gadget(
        &before_fake.host,
        &atlas_usb::sim::SimBus::new(),
        &ids(),
        &opts,
        &mut |line| before.push(line),
    )
    .await
    .unwrap();
    let outcome_before = flash::write(&before_fake.host, &ids(), &disk, &opts, &mut |line| {
        before.push(line)
    })
    .unwrap();

    let (lines, outcome) = through_flow(&flow_fake, &opts).await;
    let outcome = outcome.unwrap();

    // Both runs write the one image (in the first fake's folder) to their own fake's disk.
    let strip = |lines: &[String]| -> Vec<String> {
        lines
            .iter()
            .map(|line| {
                let line = line
                    .replace(&before_fake.root.display().to_string(), "<root>")
                    .replace(&flow_fake.root.display().to_string(), "<root>");
                untimed(&line)
            })
            .collect()
    };
    assert_eq!(
        strip(&lines),
        strip(&before),
        "the same lines, in the same order"
    );
    assert_eq!(outcome.bytes, outcome_before.bytes);
    assert_eq!(outcome.sha256, outcome_before.sha256);
    assert_eq!(outcome.read_back_sha256, outcome_before.read_back_sha256);
    assert_eq!(outcome.port, outcome_before.port);
    assert_eq!(outcome.gadget_serial, outcome_before.gadget_serial);
    assert_eq!(outcome.restarted, None, "--no-restart");
    // The person acts on this line, so its words are pinned here, not only compared between the two paths.
    assert_eq!(
        lines.last().map(String::as_str),
        Some(
            "restart: not asked (--no-restart); power the board off and on without its boot button"
        ),
        "{lines:#?}"
    );
    let written = fs::read(flow_fake.host.dev.join("sde")).unwrap();
    assert_eq!(&written[..data.len()], &data[..]);
}

#[tokio::test]
async fn through_the_flow_the_first_failure_ends_atlas_flash_in_its_own_words_and_nothing_is_tried_again()
 {
    let fake = fake("flow-no-access");
    let (img, _) = image(&fake.root, 1 << 20);
    mode(&fake.host.dev.join("sde"), 0o400);
    let (lines, result) = through_flow(&fake, &options(Some(img.clone()), None)).await;
    let error = result.unwrap_err();
    assert!(error.contains("no permission to open"), "{error}");
    assert!(error.contains("61-atlas-flash.rules"), "{error}");
    assert!(
        lines
            .iter()
            .all(|line| !line.starts_with("try ") && !line.starts_with("write: done")),
        "{lines:?}"
    );
    mode(&fake.host.dev.join("sde"), 0o600);
    assert!(
        fs::read(fake.host.dev.join("sde"))
            .unwrap()
            .iter()
            .all(|b| *b == 0)
    );

    let fake = self::fake("flow-wrong-sha");
    let mut opts = options(Some(image(&fake.root, 1 << 20).0), None);
    opts.sha256 = Some("00".repeat(32));
    let (_, result) = through_flow(&fake, &opts).await;
    assert!(result.unwrap_err().contains("not the image named"));
}

#[tokio::test]
async fn through_the_flow_no_board_is_the_same_error_and_the_doctor_still_follows_it() {
    let fake = fake("flow-no-board");
    let mut opts = options(Some(image(&fake.root, 4096).0), None);
    opts.board = "deadbeef".into();
    let (_, result) = through_flow(&fake, &opts).await;
    let error = result.unwrap_err();
    assert!(error.starts_with("no board deadbeef: "), "{error}");
    assert!(atlas_cli::doctor::board_not_seen(&error));
}

#[tokio::test]
async fn through_the_flow_opt_in_wipe_zeroes_residual_tail_and_reports_wiped_bytes() {
    let fake = fake("flow-wipe");
    let dev = fake.host.dev.join("sde");
    fs::write(&dev, vec![0xE7u8; usize::try_from(DISK_BYTES).unwrap()]).unwrap();
    let (img, data) = image(&fake.root, 1 << 20);

    // Without --wipe (default): residual tail stays untouched, wiped_bytes == 0.
    let (lines_fast, outcome_fast) = through_flow(&fake, &options(Some(img.clone()), None)).await;
    let outcome_fast = outcome_fast.unwrap();
    assert_eq!(outcome_fast.bytes, data.len() as u64);
    assert_eq!(outcome_fast.wiped_bytes, 0);
    assert!(
        lines_fast.iter().all(|l| !l.starts_with("wipe:")),
        "{lines_fast:?}"
    );
    let disk_fast = fs::read(&dev).unwrap();
    assert_eq!(&disk_fast[..data.len()], &data[..]);
    assert!(disk_fast[data.len()..].iter().all(|&b| b == 0xE7));

    // With --wipe: residual tail is completely zeroed, read-back still matches, wiped_bytes reported.
    let mut opts_wipe = options(Some(img), None);
    opts_wipe.wipe = true;
    let (lines_wipe, outcome_wipe) = through_flow(&fake, &opts_wipe).await;
    let outcome_wipe = outcome_wipe.unwrap();
    assert_eq!(outcome_wipe.bytes, data.len() as u64);
    assert_eq!(outcome_wipe.wiped_bytes, DISK_BYTES - data.len() as u64);
    assert_eq!(outcome_wipe.sha256, sha256(&data));
    assert_eq!(outcome_wipe.read_back_sha256, sha256(&data));
    assert!(
        lines_wipe
            .iter()
            .any(|l| l.starts_with("wipe: done, zeroed")),
        "{lines_wipe:?}"
    );
    let disk_wipe = fs::read(&dev).unwrap();
    assert_eq!(&disk_wipe[..data.len()], &data[..]);
    assert!(disk_wipe[data.len()..].iter().all(|&b| b == 0));
}
