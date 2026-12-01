//! Atlas's client against the real daemon session, over socket pairs in place of the USB bulk endpoints, with a file
//! in place of the eMMC (carried from dev 675bd03's crates/atlas-flasher/tests/session.rs, for protocol 2).

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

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

/// The board's ends of the link: a session serving over socket pairs, with a file for its eMMC.
struct Board {
    host_out: UnixStream,
    host_in: UnixStream,
    board: thread::JoinHandle<Outcome>,
    disk: PathBuf,
    emmc: Arc<Mutex<Emmc>>,
    looks: Arc<Mutex<Vec<Look>>>,
    dir: tempfile::TempDir,
}

fn board(disk_bytes: Vec<u8>, arm_usb_boot: fn() -> std::io::Result<()>) -> Board {
    let dir = tempfile::tempdir().unwrap();
    let disk = dir.path().join("mmcblk0");
    std::fs::write(&disk, disk_bytes).unwrap();
    let (host_out, board_in) = UnixStream::pair().unwrap();
    let (board_out, host_in) = UnixStream::pair().unwrap();
    let looks = Arc::new(Mutex::new(Vec::new()));
    let emmc = Arc::new(Mutex::new(Emmc::Untouched));
    let context = Context {
        disk: disk.clone(),
        board: atlas_flasher::board::Board {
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
    Board {
        host_out,
        host_in,
        board,
        disk,
        emmc,
        looks,
        dir,
    }
}

/// Atlas's client on the host ends of a link.
fn client(host_out: UnixStream, host_in: UnixStream) -> Flasher {
    host_out.set_nonblocking(true).unwrap();
    host_in.set_nonblocking(true).unwrap();
    let to_board = tokio::net::UnixStream::from_std(host_out).unwrap();
    let from_board = tokio::net::UnixStream::from_std(host_in).unwrap();
    Flasher::new(StreamTransport(to_board), from_board)
}

fn rig(disk_bytes: Vec<u8>, arm_usb_boot: fn() -> std::io::Result<()>) -> Rig {
    let Board {
        host_out,
        host_in,
        board,
        disk,
        emmc,
        looks,
        dir,
    } = board(disk_bytes, arm_usb_boot);
    Rig {
        flasher: client(host_out, host_in),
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

/// The IN-write knob (2026-11-30: a link behind a hub wedged on the daemon's 1 MiB IN writes): with the frames cut
/// into 16 KiB and 64 KiB writes, a read carries the same bytes, and so does a write's replies.
#[tokio::test(flavor = "multi_thread")]
async fn small_in_writes_carry_the_same_bytes() {
    let fixture = pattern(EMMC as usize);
    for piece in [16 << 10, 64 << 10, 1000] {
        let mut rig = rig(fixture.clone(), armed);
        rig.flasher.set_in_write(Some(piece));
        rig.flasher.hello("atlas-test", None).await.unwrap();
        let mut got = Vec::new();
        let sha = rig
            .flasher
            .read(0, EMMC, &mut |bytes| {
                got.extend_from_slice(bytes);
                Ok(())
            })
            .await
            .unwrap();
        assert!(got == fixture, "{piece}-byte writes: the bytes differ");
        assert_eq!(sha, hex(&Sha256::digest(&fixture)), "{piece}");
        let raw = pattern(1 << 20);
        let (bytes, _) = rig
            .flasher
            .write(&raw[..], raw.len() as u64, None, &mut |_| {})
            .await
            .unwrap();
        assert_eq!(bytes, raw.len() as u64, "{piece}");
    }
}

/// What the host has read off the link.
struct Counted<R> {
    inner: R,
    bytes: Arc<std::sync::atomic::AtomicU64>,
}

impl<R: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for Counted<R> {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let poll = std::pin::Pin::new(&mut self.inner).poll_read(cx, buf);
        let read = (buf.filled().len() - before) as u64;
        self.bytes
            .fetch_add(read, std::sync::atomic::Ordering::SeqCst);
        poll
    }
}

/// A read Atlas stopped taking (its process gone, the link wedged) is dropped when the next session says hello: the
/// hello is answered after only what was already on its way (not the rest of the read), and the link reads again.
/// 2026-11-30: the daemon sat on the abandoned stream and every later session read its bytes ("unknown frame kind
/// 0x00").
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn an_abandoned_read_is_dropped_and_the_next_hello_answers() {
    use std::io::{Read, Write};
    const DISK: u64 = 64 << 20;
    let fixture = pattern(DISK as usize);
    let Board {
        mut host_out,
        mut host_in,
        board: _board,
        dir: _dir,
        ..
    } = board(fixture.clone(), armed);
    // Session one asks for the whole disk, takes a few bytes and stops reading.
    host_out
        .write_all(&atlas_flasher_proto::json_frame(
            &atlas_flasher_proto::Request::Read {
                offset: 0,
                length: DISK,
            },
        ))
        .unwrap();
    let mut some = [0u8; 3000];
    host_in.read_exact(&mut some).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));

    host_out.set_nonblocking(true).unwrap();
    host_in.set_nonblocking(true).unwrap();
    let read = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let mut flasher = Flasher::new(
        StreamTransport(tokio::net::UnixStream::from_std(host_out).unwrap()),
        Counted {
            inner: tokio::net::UnixStream::from_std(host_in).unwrap(),
            bytes: read.clone(),
        },
    );
    flasher.set_quiet(std::time::Duration::from_secs(10));
    let hello = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        flasher.hello("atlas-test", Some("b00a37bc")),
    )
    .await
    .expect("the hello was not answered behind the abandoned read")
    .unwrap();
    assert_eq!(hello.serial, "0708c973b00a37bc");
    let stale = read.load(std::sync::atomic::Ordering::SeqCst);
    assert!(
        stale < 8 << 20,
        "{stale} bytes of the abandoned read came before the hello: the stream was not dropped"
    );
    let mut got = Vec::new();
    flasher
        .read(1 << 20, 4096, &mut |bytes| {
            got.extend_from_slice(bytes);
            Ok(())
        })
        .await
        .unwrap();
    assert!(got == fixture[1 << 20..(1 << 20) + 4096], "the read after");
}

/// A read whose data stops coming says how much came, for how long nothing did, and where the board is.
#[tokio::test(flavor = "multi_thread")]
async fn a_stalled_read_names_what_came_and_where_the_board_is() {
    use std::io::{Read, Write};
    let (host_out, mut board_in) = UnixStream::pair().unwrap();
    let (mut board_out, host_in) = UnixStream::pair().unwrap();
    // A board that answers the read with one frame of 4096 bytes, then nothing.
    let fake = thread::spawn(move || {
        let mut request = [0u8; 64];
        let _ = board_in.read(&mut request).unwrap();
        board_out
            .write_all(&atlas_flasher_proto::data_frame(&[7u8; 4096]))
            .unwrap();
        thread::sleep(std::time::Duration::from_secs(3));
    });
    let mut flasher = client(host_out, host_in);
    flasher.set_quiet(std::time::Duration::from_secs(1));
    flasher.set_place("port 1-4.2, behind 1 hub: 1-4 05e3:0610".into());
    let error = flasher.read(0, 1 << 20, &mut |_| Ok(())).await.unwrap_err();
    let words = error.to_string();
    assert!(
        matches!(error, FlasherError::Stalled { got: 4096, .. }),
        "{words}"
    );
    assert!(words.contains("4096 of 1048576 bytes"), "{words}");
    assert!(words.contains("1-4 05e3:0610"), "{words}");
    fake.join().unwrap();
}
