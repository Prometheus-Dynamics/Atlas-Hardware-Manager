//! The gateway's logic without Orion: the boards it sees, the image cache, the receiver and the flash job.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use atlas_gateway::boards::{self, Board, Changes};
use atlas_gateway::cache::{CacheError, ImageCache};
use atlas_gateway::job::{Event, Flasher, Job, JobOutcome};
use atlas_gateway::receive::Receiver;
use atlas_usb::DeviceSummary;
use atlas_usb::sim::SimBus;
use sha2::{Digest, Sha256};

/// A fresh scratch directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-gateway-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A board's USB id in download state, from the embedded catalog: a Raspberry Pi board in USB boot.
const BOOT_VID: u16 = 0x0a5c;
const BOOT_PID: u16 = 0x2712;

fn image(bytes: &[u8]) -> (String, [u8; 32]) {
    let digest: [u8; 32] = Sha256::digest(bytes).into();
    (hex::encode(digest), digest)
}

fn board(port: &str, serial: Option<&str>) -> Board {
    Board {
        port: port.into(),
        vendor: BOOT_VID,
        product: BOOT_PID,
        serial: serial.map(str::to_string),
        models: vec!["model".into()],
    }
}

#[test]
fn a_board_in_usb_boot_is_recognised_and_other_devices_are_not() {
    let catalog = atlas_catalog::embedded();
    let devices = vec![
        DeviceSummary::new("1-2", BOOT_VID, BOOT_PID).with_serial("ab12"),
        DeviceSummary::new("1-3", 0x1234, 0x5678),
    ];
    let found = boards::scan(&devices, catalog);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].port, "1-2");
    assert_eq!(found[0].serial.as_deref(), Some("ab12"));
    assert_eq!(found[0].resource_name(), "usb-boot.1-2");
}

#[test]
fn a_board_that_appears_and_goes_is_a_change_by_port() {
    let mut known = BTreeMap::new();
    let first = board("1-2", Some("a"));
    known.insert(first.port.clone(), first.clone());

    // Unchanged: nothing to do.
    assert_eq!(
        boards::changes(&known, std::slice::from_ref(&first)),
        Changes::default()
    );

    // Gone: its port is withdrawn.
    assert_eq!(
        boards::changes(&known, &[]),
        Changes {
            appeared: vec![],
            gone: vec!["1-2".into()]
        }
    );

    // A different board in the same port: the old one goes, the new one appears.
    let other = board("1-2", Some("b"));
    assert_eq!(
        boards::changes(&known, std::slice::from_ref(&other)),
        Changes {
            appeared: vec![other],
            gone: vec!["1-2".into()]
        }
    );
}

#[test]
fn the_simulated_bus_plugs_and_unplugs_a_board() {
    let bus = SimBus::new();
    let catalog = atlas_catalog::embedded();
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let before = rt.block_on(atlas_usb::UsbBus::devices(&bus)).unwrap();
    assert!(boards::scan(&before, catalog).is_empty());
    bus.attach(DeviceSummary::new("1-2", BOOT_VID, BOOT_PID));
    let after = rt.block_on(atlas_usb::UsbBus::devices(&bus)).unwrap();
    assert_eq!(boards::scan(&after, catalog).len(), 1);
    bus.detach("1-2");
    let gone = rt.block_on(atlas_usb::UsbBus::devices(&bus)).unwrap();
    assert!(boards::scan(&gone, catalog).is_empty());
}

/// Puts `bytes` into `cache` as a finished transfer, and returns its digest in hex.
fn put(cache: &mut ImageCache, transfer: u64, bytes: &[u8]) -> Vec<String> {
    let (hex, _) = image(bytes);
    let part = cache.part_path(transfer);
    std::fs::write(&part, bytes).unwrap();
    cache.insert(&hex, bytes.len() as u64, &part).unwrap()
}

#[test]
fn the_cache_keeps_images_by_digest_and_evicts_least_recently_used_first() {
    let dir = scratch("cache-lru");
    let mut cache = ImageCache::open(&dir, 100).unwrap();
    let a = image(&[1; 40]).0;
    let b = image(&[2; 40]).0;
    let c = image(&[3; 40]).0;
    assert!(put(&mut cache, 1, &[1; 40]).is_empty());
    assert!(put(&mut cache, 2, &[2; 40]).is_empty());
    // Using `a` makes `b` the least recently used.
    assert!(cache.get(&a).is_some());
    let evicted = put(&mut cache, 3, &[3; 40]);
    assert_eq!(evicted, vec![b.clone()], "b was the least recently used");
    assert!(cache.contains(&a) && cache.contains(&c) && !cache.contains(&b));
    assert!(cache.total() <= 100);
}

#[test]
fn an_image_in_use_by_a_flash_is_never_evicted_and_a_full_cache_refuses_the_next() {
    let dir = scratch("cache-pinned");
    let mut cache = ImageCache::open(&dir, 100).unwrap();
    let a = image(&[7; 60]);
    let part = cache.part_path(1);
    std::fs::write(&part, [7_u8; 60]).unwrap();
    cache.insert(&a.0, 60, &part).unwrap();
    cache.pin(&a.0);

    let b = image(&[8; 60]);
    let part = cache.part_path(2);
    std::fs::write(&part, [8_u8; 60]).unwrap();
    let error = cache.insert(&b.0, 60, &part).unwrap_err();
    std::assert_matches!(error, CacheError::Full { .. }, "{error:?}");
    assert!(cache.contains(&a.0), "the pinned image stayed");
    assert!(part.exists(), "a refused part is left where it was");

    cache.unpin(&a.0);
    cache.insert(&b.0, 60, &part).unwrap();
    assert!(!cache.contains(&a.0) && cache.contains(&b.0));
}

#[test]
fn an_image_larger_than_the_whole_cache_is_refused() {
    let dir = scratch("cache-large");
    let mut cache = ImageCache::open(&dir, 10).unwrap();
    let part = cache.part_path(1);
    std::fs::write(&part, [0_u8; 11]).unwrap();
    std::assert_matches!(
        cache.insert(&image(&[0; 11]).0, 11, &part),
        Err(CacheError::TooLarge { size: 11, max: 10 })
    );
}

#[test]
fn a_cache_reopened_keeps_its_images_and_ignores_other_files() {
    let dir = scratch("cache-reopen");
    let a = image(b"kept");
    {
        let mut cache = ImageCache::open(&dir, 100).unwrap();
        let part = cache.part_path(1);
        std::fs::write(&part, b"kept").unwrap();
        cache.insert(&a.0, 4, &part).unwrap();
    }
    std::fs::write(dir.join("notes.txt"), b"not an image").unwrap();
    let mut cache = ImageCache::open(&dir, 100).unwrap();
    assert!(cache.contains(&a.0));
    assert_eq!(cache.total(), 4);
    assert!(cache.get("notes").is_none());
}

#[test]
fn a_pushed_image_is_kept_only_when_its_digest_matches_and_a_transfer_resumes() {
    let dir = scratch("receive");
    let cache = ImageCache::open(&dir, 1000).unwrap();
    let mut receiver = Receiver::new(cache);
    let bytes = b"the first half, then the second half".to_vec();
    let (hex, digest) = image(&bytes);
    let destination = format!("images/{hex}.img");

    // The first part arrives, then the connection breaks.
    assert_eq!(
        receiver.begin(5, &destination, bytes.len() as u64, digest),
        Ok(0)
    );
    assert_eq!(receiver.chunk(5, 0, &bytes[..18]), Ok(18));

    // The sender begins again: the receiver says how much it has, and the rest is sent from there.
    assert_eq!(
        receiver.begin(5, &destination, bytes.len() as u64, digest),
        Ok(18)
    );
    assert_eq!(receiver.chunk(5, 18, &bytes[18..]), Ok(bytes.len() as u64));
    let committed = receiver.commit(5).unwrap();
    assert_eq!(committed.digest, hex);
    assert!(receiver.cache().contains(&hex));

    // A destination that does not name the digest is refused before anything is written.
    assert!(receiver.begin(6, "images/other.img", 3, digest).is_err());

    // A transfer whose bytes do not match the digest it began with is refused, and its part removed.
    let claimed = image(b"the bytes the sender named");
    let sent = b"other bytes, same length....";
    let len = sent.len() as u64;
    assert!(
        receiver
            .begin(7, &format!("images/{}.img", claimed.0), len, claimed.1)
            .is_ok()
    );
    receiver.chunk(7, 0, sent).unwrap();
    let why = receiver.commit(7).unwrap_err();
    assert!(why.contains("is not the image's"), "{why}");
    assert!(!receiver.cache().contains(&image(sent).0));
    assert!(!receiver.cache().part_path(7).exists());
}

#[test]
fn a_chunk_out_of_order_or_past_the_size_is_refused() {
    let dir = scratch("receive-order");
    let mut receiver = Receiver::new(ImageCache::open(&dir, 1000).unwrap());
    let (hex, digest) = image(b"abcd");
    receiver
        .begin(1, &format!("images/{hex}.img"), 4, digest)
        .unwrap();
    assert!(
        receiver.chunk(1, 2, b"cd").is_err(),
        "offset 2 before byte 0 is written"
    );
    assert!(
        receiver.chunk(1, 0, b"abcdef").is_err(),
        "more than the size"
    );
    assert!(receiver.commit(1).is_err(), "nothing of it complete");
}

/// A flasher that reports `steps` progress points, then succeeds, fails, or waits forever (checking the
/// stop request at each point).
struct Scripted {
    steps: usize,
    fail: Option<String>,
    stalls: bool,
    calls: AtomicUsize,
}

impl Flasher for Scripted {
    fn flash(
        &self,
        _port: &str,
        _image: &Path,
        progress: &mut dyn FnMut(u8, &str) -> bool,
    ) -> Result<(), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        for step in 0..self.steps {
            if !progress((step * 10) as u8, "writing") {
                return Err("stopped".into());
            }
            if self.stalls {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        match &self.fail {
            Some(why) => Err(why.clone()),
            None => Ok(()),
        }
    }
}

fn wait_for_done(job: &mut Job) -> (Vec<Event>, JobOutcome) {
    let mut seen = Vec::new();
    loop {
        match job.poll() {
            Some(Event::Done(outcome)) => return (seen, outcome),
            Some(progress) => seen.push(progress),
            None => std::thread::sleep(Duration::from_millis(1)),
        }
    }
}

#[test]
fn a_flash_reports_progress_and_succeeds() {
    let flasher = Arc::new(Scripted {
        steps: 3,
        fail: None,
        stalls: false,
        calls: AtomicUsize::new(0),
    });
    let mut job = Job::start(flasher.clone(), "1-2", PathBuf::from("/x"), None);
    let (seen, outcome) = wait_for_done(&mut job);
    assert_eq!(outcome, JobOutcome::Succeeded);
    assert_eq!(seen.len(), 3);
    assert!(job.is_done());
    assert_eq!(job.poll(), None, "nothing follows the end");
}

#[test]
fn a_flash_that_fails_says_why() {
    let flasher = Arc::new(Scripted {
        steps: 1,
        fail: Some("loader refused".into()),
        stalls: false,
        calls: AtomicUsize::new(0),
    });
    let mut job = Job::start(flasher, "1-2", PathBuf::from("/x"), None);
    assert_eq!(
        wait_for_done(&mut job).1,
        JobOutcome::Failed("loader refused".into())
    );
}

#[test]
fn a_flash_past_its_deadline_is_timed_out_at_once_and_stopped() {
    let flasher = Arc::new(Scripted {
        steps: 100_000,
        fail: None,
        stalls: true,
        calls: AtomicUsize::new(0),
    });
    let mut job = Job::start(
        flasher,
        "1-2",
        PathBuf::from("/x"),
        Some(Duration::from_millis(30)),
    );
    let (_, outcome) = wait_for_done(&mut job);
    assert_eq!(outcome, JobOutcome::TimedOut);
}

#[test]
fn a_cancelled_flash_ends_cancelled() {
    let flasher = Arc::new(Scripted {
        steps: 100_000,
        fail: None,
        stalls: true,
        calls: AtomicUsize::new(0),
    });
    let mut job = Job::start(flasher, "1-2", PathBuf::from("/x"), None);
    std::thread::sleep(Duration::from_millis(20));
    job.cancel();
    assert_eq!(wait_for_done(&mut job).1, JobOutcome::Cancelled);
}
