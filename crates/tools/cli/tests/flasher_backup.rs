//! `atlas flasher backup` against the real daemon session (socket pairs in place of USB, a file in place of the
//! eMMC): without `--whole-disk` only the partition table, the partitions' heads, p1 and the data partition are read,
//! never the rest of the disk (2026-11-30 user rule: no backup unless asked, and then the data partition, not the
//! whole disk).

#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use atlas_cli::flasher;
use atlas_flasher::board::Board;
use atlas_flasher::ring::{Emmc, NoRing};
use atlas_flasher::session::{self, Context};
use atlas_flasher_client::{Flasher, StreamTransport};

const DISK: u64 = 64 << 20;

fn root(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("flasher-backup-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// An MBR disk: p1 (2048..4096) a pattern, p2 (from sector 8192) ext4 "lemnos-data" holding `app/left.yaml`, and the
/// rest of the disk 0xee, which a data backup must never read.
fn disk(root: &Path) -> Vec<u8> {
    let src = root.join("src");
    fs::create_dir_all(src.join("app")).unwrap();
    fs::write(src.join("app/left.yaml"), "fx: 612.5\n").unwrap();
    let fsimg = root.join("data.ext4");
    let status = std::process::Command::new("mke2fs")
        .args(["-q", "-F", "-t", "ext4", "-L", "lemnos-data", "-d"])
        .arg(&src)
        .arg(&fsimg)
        .arg("8M")
        .status()
        .expect("mke2fs (e2fsprogs) runs");
    assert!(status.success());
    let fs_bytes = fs::read(&fsimg).unwrap();
    let mut disk = vec![0xeeu8; DISK as usize];
    disk[..512].fill(0);
    let mut entry = |slot: usize, kind: u8, start: u32, count: u32| {
        let e = &mut disk[446 + slot * 16..446 + (slot + 1) * 16];
        e[4] = kind;
        e[8..12].copy_from_slice(&start.to_le_bytes());
        e[12..16].copy_from_slice(&count.to_le_bytes());
    };
    entry(0, 0x0c, 2048, 2048);
    entry(1, 0x83, 8192, (fs_bytes.len() / 512) as u32);
    disk[510] = 0x55;
    disk[511] = 0xaa;
    for (i, byte) in disk[2048 * 512..4096 * 512].iter_mut().enumerate() {
        *byte = (i % 251) as u8 ^ 0x5a;
    }
    disk[8192 * 512..8192 * 512 + fs_bytes.len()].copy_from_slice(&fs_bytes);
    disk
}

fn board(disk_path: PathBuf) -> Flasher {
    let (host_out, board_in) = UnixStream::pair().unwrap();
    let (board_out, host_in) = UnixStream::pair().unwrap();
    let context = Context {
        disk: disk_path,
        board: Board {
            serial: "0708c973b00a37bc".into(),
            model: "test board".into(),
            revision: None,
        },
        version: "test".into(),
        drop_caches: false,
        ring: Arc::new(NoRing),
        emmc: Arc::new(Mutex::new(Emmc::Untouched)),
        arm_usb_boot: || Ok(()),
    };
    thread::spawn(move || session::serve(board_in, board_out, &context));
    host_out.set_nonblocking(true).unwrap();
    host_in.set_nonblocking(true).unwrap();
    Flasher::new(
        StreamTransport(tokio::net::UnixStream::from_std(host_out).unwrap()),
        tokio::net::UnixStream::from_std(host_in).unwrap(),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_backup_reads_the_data_partition_and_not_the_whole_disk() {
    let root = root("data-only");
    let bytes = disk(&root);
    let disk_path = root.join("mmcblk0");
    fs::write(&disk_path, &bytes).unwrap();
    let mut link = board(disk_path);
    link.hello("atlas-test", None).await.unwrap();
    let dest = root.join("backup");
    let mut lines = Vec::new();
    let outcome = flasher::backup(
        &mut link,
        DISK,
        &dest,
        "lemnos-data",
        None,
        false,
        &mut |line| lines.push(line),
    )
    .await
    .unwrap();
    // The table, the heads, p1 (1 MiB) and p2 (8 MiB): nothing near the 64 MiB disk.
    assert!(
        outcome.bytes < 10 << 20,
        "{} bytes read for a data backup: {lines:?}",
        outcome.bytes
    );
    assert!(
        !dest.join("emmc.img").exists(),
        "no disk image unless asked"
    );
    assert!(
        !dest.join(".disk-ranges.img").exists(),
        "the ranges file is removed"
    );
    assert_eq!(
        fs::read_to_string(dest.join("data/app/left.yaml")).unwrap(),
        "fx: 612.5\n"
    );
    assert_eq!(
        fs::read(dest.join("data/p1.img")).unwrap(),
        bytes[2048 * 512..4096 * 512],
        "p1 raw"
    );
}
