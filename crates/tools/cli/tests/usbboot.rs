//! The storage gadget's boot files, fetched on first use (atlas_cli::usbboot): a fake server stands in for
//! raw.githubusercontent.com, with a small set pinned the way the real one is (path, name, SHA-256).
#![cfg(target_os = "linux")]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use async_trait::async_trait;
use atlas_cli::usbboot::{self, BASE, COMMIT, Pinned};
use atlas_release::{Body, Fetch, Reply};
use atlas_rpiboot::Chip;
use sha2::{Digest, Sha256};

/// Serves `files` by URL and counts every request.
#[derive(Default)]
struct Server {
    files: BTreeMap<String, (u16, Vec<u8>)>,
    asked: Mutex<Vec<String>>,
}

struct Whole(Option<Vec<u8>>);

#[async_trait]
impl Body for Whole {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.take())
    }
}

#[async_trait]
impl Fetch for Server {
    async fn get(&self, url: &str, _offset: u64) -> Result<Reply, String> {
        self.asked.lock().unwrap().push(url.to_string());
        let (status, bytes) = self
            .files
            .get(url)
            .cloned()
            .ok_or_else(|| "connection refused".to_string())?;
        Ok(Reply {
            status,
            body: Box::new(Whole(Some(bytes))),
        })
    }
}

impl Server {
    fn asked(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-cli-usbboot-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn sha(bytes: &[u8]) -> &'static str {
    let hex: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Box::leak(hex.into_boxed_str())
}

/// A tar of `(path, bytes)` regular files, each path written into the header as is (no checks, so a test can put
/// in what a real archive should never hold).
fn tar(entries: &[(&str, &[u8], tar::EntryType)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (path, bytes, kind) in entries {
        let mut header = tar::Header::new_ustar();
        header.as_old_mut().name[..path.len()].copy_from_slice(path.as_bytes());
        header.set_entry_type(*kind);
        header.set_mode(0o644);
        header.set_size(bytes.len() as u64);
        header.set_cksum();
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(bytes);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
    out.resize(out.len() + 1024, 0);
    out
}

struct Set {
    server: Server,
    pins: Vec<Pinned>,
}

/// A gadget set (boot.img, config.txt, bootfiles.bin with 2711 and 2712 folders), served and pinned.
fn set() -> Set {
    let bootfiles = tar(&[
        ("2711/", b"", tar::EntryType::Directory),
        (
            "2711/bootcode4.bin",
            b"second stage 2711",
            tar::EntryType::Regular,
        ),
        ("2712/", b"", tar::EntryType::Directory),
        (
            "2712/bootcode5.bin",
            b"second stage 2712",
            tar::EntryType::Regular,
        ),
        ("2712/memsys00.bin", b"memsys", tar::EntryType::Regular),
    ]);
    let files = [
        (
            "mass-storage-gadget64/boot.img",
            "boot.img",
            b"a gadget ramdisk".to_vec(),
        ),
        (
            "mass-storage-gadget64/config.txt",
            "config.txt",
            b"boot_ramdisk=1\n".to_vec(),
        ),
        ("firmware/bootfiles.bin", "bootfiles.bin", bootfiles),
    ];
    let mut server = Server::default();
    let mut pins = Vec::new();
    for (path, name, bytes) in files {
        pins.push(Pinned {
            path,
            name,
            sha256: sha(&bytes),
        });
        server
            .files
            .insert(format!("{BASE}/{COMMIT}/{path}"), (200, bytes));
    }
    Set { server, pins }
}

fn quiet() -> impl FnMut(String) {
    |_| {}
}

#[tokio::test]
async fn the_first_use_fetches_the_set_and_later_uses_read_the_cache() {
    let Set { server, pins } = set();
    let cache = temp("first");
    let files = usbboot::open_set(&cache, &pins, Some(&server), &mut quiet())
        .await
        .unwrap();
    assert_eq!(server.asked(), 3, "the first use fetches the three files");
    assert_eq!(
        files.second_stage(Chip::Bcm2712).unwrap(),
        b"second stage 2712"
    );
    assert_eq!(
        files.read(Chip::Bcm2712, "memsys00.bin").unwrap().unwrap(),
        b"memsys"
    );
    assert_eq!(
        files.read(Chip::Bcm2712, "boot.img").unwrap().unwrap(),
        b"a gadget ramdisk"
    );
    assert_eq!(
        files.read(Chip::Bcm2712, "config.txt").unwrap().unwrap(),
        b"boot_ramdisk=1\n"
    );
    for pin in &pins {
        assert!(cache.join(pin.name).is_file(), "{} is cached", pin.name);
        assert!(!cache.join(format!("{}.part", pin.name)).exists());
    }

    let offline = Server::default();
    let again = usbboot::open_set(&cache, &pins, Some(&offline), &mut quiet())
        .await
        .unwrap();
    assert_eq!(offline.asked(), 0, "a whole cache needs no network");
    assert_eq!(
        again.second_stage(Chip::Bcm2712).unwrap(),
        b"second stage 2712"
    );
    let _ = fs::remove_dir_all(&cache);
}

#[tokio::test]
async fn a_fetched_file_without_its_pinned_sha256_is_refused_and_not_kept() {
    let Set { mut server, pins } = set();
    let url = format!("{BASE}/{COMMIT}/mass-storage-gadget64/boot.img");
    server
        .files
        .insert(url.clone(), (200, b"someone else's ramdisk".to_vec()));
    let cache = temp("badsha");
    let error = usbboot::open_set(&cache, &pins, Some(&server), &mut quiet())
        .await
        .expect_err("a file that is not the pinned one is refused");
    assert!(
        error.contains("does not have its pinned SHA-256"),
        "{error}"
    );
    assert!(error.contains(&url), "{error}");
    assert!(
        !cache.join("boot.img").exists(),
        "the wrong file is not cached"
    );
    assert!(!cache.join("boot.img.part").exists());
    let _ = fs::remove_dir_all(&cache);
}

#[tokio::test]
async fn a_cached_file_that_changed_is_fetched_again() {
    let Set { server, pins } = set();
    let cache = temp("tamper");
    usbboot::open_set(&cache, &pins, Some(&server), &mut quiet())
        .await
        .unwrap();
    fs::write(cache.join("bootfiles.bin"), b"not the pinned tar").unwrap();
    let mut said = Vec::new();
    let files = usbboot::open_set(&cache, &pins, Some(&server), &mut |line| said.push(line))
        .await
        .unwrap();
    assert_eq!(server.asked(), 4, "only the changed file is fetched again");
    assert!(
        said.iter()
            .any(|line| line.contains("does not have its pinned SHA-256")),
        "{said:?}"
    );
    assert_eq!(
        files.second_stage(Chip::Bcm2712).unwrap(),
        b"second stage 2712"
    );
    assert_eq!(
        fs::read(cache.join("bootfiles.bin")).unwrap(),
        server.files[&format!("{BASE}/{COMMIT}/firmware/bootfiles.bin")].1
    );
    let _ = fs::remove_dir_all(&cache);
}

#[tokio::test]
async fn no_network_on_first_use_says_how_to_go_on() {
    let Set { pins, .. } = set();
    let cache = temp("offline");
    let mut server = Server::default();
    server.files.insert(
        format!("{BASE}/{COMMIT}/mass-storage-gadget64/boot.img"),
        (404, b"Not Found".to_vec()),
    );
    let error = usbboot::open_set(&cache, &pins, Some(&server), &mut quiet())
        .await
        .expect_err("nothing to serve");
    assert!(error.contains("the server answered 404"), "{error}");
    // What is missing and both ways on: connect once, or a folder of the three files, each with its URL and pin.
    assert!(error.contains("boot.img could not be fetched"), "{error}");
    assert!(
        error.contains("connect this computer to the internet once"),
        "{error}"
    );
    assert!(error.contains("--boot-files <folder>"), "{error}");
    assert!(error.contains("ATLAS_USBBOOT_DIR=<folder>"), "{error}");
    for pin in &pins {
        let line = format!(
            "{}  {BASE}/{COMMIT}/{}  sha256 {}",
            pin.name, pin.path, pin.sha256
        );
        assert!(error.contains(&line), "{line} in {error}");
    }
    assert!(!cache.join("boot.img").exists());
    let _ = fs::remove_dir_all(&cache);
}

#[tokio::test]
async fn a_folder_of_the_three_downloaded_files_needs_no_network() {
    let Set { server, pins } = set();
    let folder = temp("folder");
    fs::create_dir_all(&folder).unwrap();
    for pin in &pins {
        let url = format!("{BASE}/{COMMIT}/{}", pin.path);
        fs::write(folder.join(pin.name), &server.files[&url].1).unwrap();
    }
    let files = usbboot::open_set(&folder, &pins, None, &mut quiet())
        .await
        .unwrap();
    assert_eq!(
        files.second_stage(Chip::Bcm2712).unwrap(),
        b"second stage 2712"
    );

    fs::write(folder.join("config.txt"), b"boot_ramdisk=0\n").unwrap();
    let error = usbboot::open_set(&folder, &pins, None, &mut quiet())
        .await
        .expect_err("a changed file in the folder is refused");
    assert!(
        error.contains("config.txt does not have its pinned SHA-256"),
        "{error}"
    );
    fs::remove_file(folder.join("boot.img")).unwrap();
    let error = usbboot::open_set(&folder, &pins, None, &mut quiet())
        .await
        .expect_err("a missing file in the folder is refused");
    assert!(error.contains("boot.img is missing"), "{error}");
    assert!(error.contains("--boot-files <folder>"), "{error}");
    assert!(
        !folder.join("boot.img").exists(),
        "nothing is fetched or written"
    );
    let _ = fs::remove_dir_all(&folder);
}

#[test]
fn bootfiles_bin_holding_anything_but_chip_folders_of_plain_files_is_refused() {
    let file = tar::EntryType::Regular;
    for (path, kind) in [
        ("../escape.bin", file),
        ("2712/../../escape.bin", file),
        ("/2712/bootcode5.bin", file),
        ("bootcode5.bin", file),
        ("27120/bootcode5.bin", file),
        ("2712/sub/bootcode5.bin", file),
        ("2712/bootcode5.bin", tar::EntryType::Symlink),
        ("2712/bootcode5.bin", tar::EntryType::Link),
    ] {
        let archive = tar(&[("2712/memsys00.bin", b"memsys", file), (path, b"x", kind)]);
        let error = usbboot::unpack(&archive)
            .err()
            .unwrap_or_else(|| panic!("{path:?} ({kind:?}) is refused"));
        assert!(error.contains("bootfiles.bin holds"), "{error}");
    }
    let good = tar(&[
        ("2712/", b"", tar::EntryType::Directory),
        ("2712/bootcode5.bin", b"s", file),
    ]);
    assert_eq!(
        usbboot::unpack(&good).unwrap(),
        vec![("2712/bootcode5.bin".to_string(), b"s".to_vec())]
    );
}

#[test]
fn the_pinned_set_is_the_gadget_and_its_second_stages() {
    let names: Vec<&str> = usbboot::FILES.iter().map(|pin| pin.name).collect();
    assert_eq!(names, ["boot.img", "config.txt", "bootfiles.bin"]);
    for pin in usbboot::FILES {
        assert_eq!(pin.sha256.len(), 64, "{}", pin.name);
        assert!(
            pin.sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
    }
    assert_eq!(COMMIT.len(), 40);
}

/// The real pinned set from raw.githubusercontent.com into an empty cache, as a first flash fetches it. Needs the
/// network, so it runs only when asked (`cargo test -p atlas-cli --test usbboot -- --ignored`), e.g. on a re-pin.
#[tokio::test]
#[ignore = "fetches 30 MiB from GitHub"]
async fn the_real_pinned_set_fetches_and_boots_a_2712() {
    let cache = temp("real");
    let fetcher = usbboot::Https;
    let mut said = Vec::new();
    let files = usbboot::open_set(&cache, &usbboot::FILES, Some(&fetcher), &mut |line| {
        said.push(line)
    })
    .await
    .unwrap();
    assert_eq!(said.len(), 3, "{said:?}");
    assert!(files.second_stage(Chip::Bcm2712).unwrap().len() > 1000);
    for name in [
        "mcb.bin",
        "memsys00.bin",
        "bootmain",
        "boot.img",
        "config.txt",
    ] {
        assert!(files.read(Chip::Bcm2712, name).unwrap().is_some(), "{name}");
    }
    let _ = fs::remove_dir_all(&cache);
}
