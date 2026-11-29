//! Atlas's client against the real daemon session, over socket pairs in place of the USB bulk endpoints, with a file
//! in place of the eMMC (carried from dev 675bd03's crates/atlas-flasher/tests/session.rs, for protocol 2).

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

use atlas_flasher::board::Board;
use atlas_flasher::ring::{Emmc, Look, Show};
use atlas_flasher::session::{self, Context, Outcome};
use atlas_flasher_client::{Flasher, FlasherError, Progress, StreamTransport};
use atlas_flasher_proto::{Phase, RebootInto};
use sha2::{Digest, Sha256};

const EMMC: u64 = 8 << 20;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Bytes no other region repeats, so a read of the wrong range is seen.
fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| ((i * 31) ^ (i >> 9)) as u8).collect()
}

struct Rig {
    flasher: Flasher,
    board: thread::JoinHandle<Outcome>,
    disk: PathBuf,
    emmc: Arc<Mutex<Emmc>>,
    looks: Arc<Mutex<Vec<Look>>>,
    _dir: tempfile::TempDir,
}

/// A ring that remembers what it showed.
struct Recorded(Arc<Mutex<Vec<Look>>>);

impl Show for Recorded {
    fn show(&self, look: Look) {
        self.0.lock().unwrap().push(look);
    }
}

fn armed() -> std::io::Result<()> {
    Ok(())
}

fn no_mailbox() -> std::io::Result<()> {
    Err(std::io::Error::other("no /dev/vcio"))
}

fn rig(disk_bytes: Vec<u8>, arm_usb_boot: fn() -> std::io::Result<()>) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let disk = dir.path().join("mmcblk0");
    std::fs::write(&disk, disk_bytes).unwrap();
    let (host_out, board_in) = UnixStream::pair().unwrap();
    let (board_out, host_in) = UnixStream::pair().unwrap();
    let looks = Arc::new(Mutex::new(Vec::new()));
    let emmc = Arc::new(Mutex::new(Emmc::Untouched));
    let context = Context {
        disk: disk.clone(),
        board: Board {
            serial: "0708c973b00a37bc".into(),
            model: "test board".into(),
            revision: Some("d04180".into()),
        },
        version: "test".into(),
        drop_caches: false,
        ring: Arc::new(Recorded(looks.clone())),
        emmc: emmc.clone(),
        arm_usb_boot,
    };
    let board = thread::spawn(move || session::serve(board_in, board_out, &context));
    host_out.set_nonblocking(true).unwrap();
    host_in.set_nonblocking(true).unwrap();
    let to_board = tokio::net::UnixStream::from_std(host_out).unwrap();
    let from_board = tokio::net::UnixStream::from_std(host_in).unwrap();
    Rig {
        flasher: Flasher::new(StreamTransport(to_board), from_board),
        board,
        disk,
        emmc,
        looks,
        _dir: dir,
    }
}

fn mode(path: &PathBuf, bits: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(bits)).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_raw_image_is_written_verified_and_the_board_reboots() {
    let mut rig = rig(vec![0xee; EMMC as usize], armed);
    let hello = rig
        .flasher
        .hello("atlas-test", Some("b00a37bc"))
        .await
        .unwrap();
    assert_eq!(hello.serial, "0708c973b00a37bc");
    rig.flasher
        .hello("atlas-test", Some("0708c973b00a37bc"))
        .await
        .unwrap();
    assert_eq!(rig.flasher.info().await.unwrap().size, EMMC);

    let raw = pattern(5 << 20);
    let sha = hex(&Sha256::digest(&raw));
    let mut seen: Vec<Progress> = Vec::new();
    let (bytes, written_sha) = rig
        .flasher
        .write(&raw[..], raw.len() as u64, Some(sha.clone()), &mut |p| {
            seen.push(p)
        })
        .await
        .unwrap();
    assert_eq!(bytes, raw.len() as u64);
    assert_eq!(written_sha, sha);
    assert!(seen.iter().any(|p| p.phase == Phase::Writing));
    let on_disk = std::fs::read(&rig.disk).unwrap();
    assert_eq!(&on_disk[..raw.len()], &raw[..]);
    assert_eq!(on_disk[raw.len()], 0xee, "past the image is left alone");

    rig.flasher.verify(&mut |_| {}).await.unwrap();
    assert_eq!(*rig.emmc.lock().unwrap(), Emmc::Verified);
    assert_eq!(rig.looks.lock().unwrap().last(), Some(&Look::Done));
    rig.flasher.reboot(RebootInto::Emmc).await.unwrap();
    assert_eq!(rig.board.join().unwrap(), Outcome::Reboot(RebootInto::Emmc));
}

/// The backup's guarantee: the disk is read-only to the daemon (0400), so no write can happen unseen; every range
/// reads back byte for byte with the SHA-256 the board reports; the disk is unchanged after.
#[tokio::test(flavor = "multi_thread")]
async fn a_read_opens_the_disk_read_only_and_returns_its_bytes() {
    let fixture = pattern(EMMC as usize);
    let mut rig = rig(fixture.clone(), armed);
    mode(&rig.disk, 0o400);
    let before = hex(&Sha256::digest(std::fs::read(&rig.disk).unwrap()));
    for (offset, length) in [
        (0u64, 512u64),
        (1 << 20, 3 << 20),
        (EMMC - 4096, 4096),
        (7, 0),
    ] {
        let mut got = Vec::new();
        let sha = rig
            .flasher
            .read(offset, length, &mut |bytes| {
                got.extend_from_slice(bytes);
                Ok(())
            })
            .await
            .unwrap();
        let want = &fixture[offset as usize..(offset + length) as usize];
        assert_eq!(got, want, "{length} bytes at {offset}");
        assert_eq!(sha, hex(&Sha256::digest(want)));
    }
    // Past the end: refused before anything is sent, and the session goes on.
    let error = rig
        .flasher
        .read(EMMC - 1, 2, &mut |_| Ok(()))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("runs past"), "{error}");
    // A write cannot open the 0400 disk: refused, nothing written.
    let error = rig
        .flasher
        .write(&[1u8; 4096][..], 4096, None, &mut |_| {})
        .await
        .unwrap_err();
    assert!(error.to_string().contains("can't open"), "{error}");
    assert_eq!(
        *rig.emmc.lock().unwrap(),
        Emmc::Untouched,
        "nothing written"
    );
    mode(&rig.disk, 0o600);
    assert_eq!(
        hex(&Sha256::digest(std::fs::read(&rig.disk).unwrap())),
        before,
        "the disk is unchanged"
    );
    rig.flasher.hello("atlas-test", None).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn usb_boot_is_armed_before_the_reboot() {
    let mut rig = rig(vec![0; 4096], armed);
    rig.flasher.reboot(RebootInto::UsbBoot).await.unwrap();
    assert_eq!(
        rig.board.join().unwrap(),
        Outcome::Reboot(RebootInto::UsbBoot)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_mailbox_nothing_reboots() {
    let mut rig = rig(vec![0; 4096], no_mailbox);
    let error = rig.flasher.reboot(RebootInto::UsbBoot).await.unwrap_err();
    assert!(error.to_string().contains("nothing rebooted"), "{error}");
    rig.flasher.hello("atlas-test", None).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn another_board_is_refused() {
    let mut rig = rig(vec![0; 4096], armed);
    let error = rig
        .flasher
        .hello("atlas-test", Some("deadbeef"))
        .await
        .unwrap_err();
    assert!(matches!(error, FlasherError::WrongBoard { .. }), "{error}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_corrupted_image_is_caught_and_the_link_stays_usable() {
    let mut rig = rig(vec![0xee; EMMC as usize], armed);
    let raw = pattern(1 << 20);
    let error = rig
        .flasher
        .write(
            &raw[..],
            raw.len() as u64,
            Some("00".repeat(32)),
            &mut |_| {},
        )
        .await
        .unwrap_err();
    assert!(error.to_string().contains("SHA-256"), "{error}");
    assert_eq!(*rig.emmc.lock().unwrap(), Emmc::Partial);
    assert!(rig.flasher.verify(&mut |_| {}).await.is_err());
    rig.flasher.hello("atlas-test", None).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_image_bigger_than_the_emmc_is_refused_up_front() {
    let mut rig = rig(vec![0; EMMC as usize], armed);
    let raw = pattern((EMMC + 1) as usize);
    let error = rig
        .flasher
        .write(&raw[..], raw.len() as u64, None, &mut |_| {})
        .await
        .unwrap_err();
    assert!(error.to_string().contains("eMMC"), "{error}");
}
