//! The storage gadget's boot files: Raspberry Pi's `mass-storage-gadget64` (its `boot.img` and `config.txt`) and the
//! second stage it boots through (`firmware/bootfiles.bin`), from Raspberry Pi's usbboot at one pinned commit.
//!
//! The package does not carry them (29 MiB of the 30 are Raspberry Pi's boot.img). The first `atlas flash` that boots
//! a boot ROM fetches them into the user's cache, each checked against its pinned SHA-256, and every later run reads
//! them from there, checked again. A file that does not have its pinned SHA-256 is never used: a cached one is
//! fetched again, a fetched one is an error.
//!
//! `--boot-files <folder>` (or `ATLAS_USBBOOT_DIR`) fetches nothing. The folder holds either the three pinned files as
//! downloaded (`boot.img`, `config.txt`, `bootfiles.bin`; each checked against its pin, for a computer with no
//! network), or the files already laid out the way atlas-rpiboot reads them (`2712/bootcode5.bin`, …).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use atlas_release::{Body, Fetch, Reply};
use atlas_rpiboot::BootFiles;
use sha2::{Digest, Sha256};

/// Raspberry Pi's usbboot commit the files come from: the set that booted a CM5's eMMC into the gadget on the bench
/// on 2026-11-29 (the same three files, by SHA-256, as that run's).
pub const COMMIT: &str = "49e9068f7150490825a7d9f72de348ae3c4dbe6d";

/// Where the files are fetched from: `<BASE>/<COMMIT>/<path>`.
pub const BASE: &str = "https://raw.githubusercontent.com/raspberrypi/usbboot";

/// No file of the set is near this; a server sending more is refused before the disk fills.
const MAX_BYTES: u64 = 64 << 20;

/// One pinned file: its path in usbboot, the name it is cached and served under, its SHA-256.
#[derive(Clone, Copy, Debug)]
pub struct Pinned {
    pub path: &'static str,
    pub name: &'static str,
    pub sha256: &'static str,
}

/// The set. `bootfiles.bin` is a tar of the second stages, one folder per chip (`2712/bootcode5.bin`, …).
pub const FILES: [Pinned; 3] = [
    Pinned {
        path: "mass-storage-gadget64/boot.img",
        name: "boot.img",
        sha256: "ba98c962eb41270379681f78c97907890a791f281ff84bd0b98ea0fcf7fc441e",
    },
    Pinned {
        path: "mass-storage-gadget64/config.txt",
        name: "config.txt",
        sha256: "f74a9db07cd32f418e25754134840b138486e39cda2a4e536042b86c5c67b687",
    },
    Pinned {
        path: "firmware/bootfiles.bin",
        name: "bootfiles.bin",
        sha256: "344c6a2c6a9109e0d041f58bd1a65f839c4f30d8bbe6a73eabd8e894772805ad",
    },
];

/// Where the boot files come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A folder laid out the way atlas-rpiboot reads it (`--boot-files`, `ATLAS_USBBOOT_DIR`).
    Folder(PathBuf),
    /// The pinned set, fetched on first use into this cache folder.
    Pinned { cache: PathBuf },
}

impl Source {
    /// The pinned set in the user's cache: `$XDG_CACHE_HOME/atlas/usbboot/<commit>`, else `~/.cache/…`.
    pub fn pinned_in_user_cache() -> Result<Self, String> {
        let base = std::env::var_os("XDG_CACHE_HOME")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|dir| !dir.is_empty())
                    .map(|home| PathBuf::from(home).join(".cache"))
            })
            .ok_or("neither XDG_CACHE_HOME nor HOME is set, so the storage gadget's boot files have no cache; pass --boot-files <folder>")?;
        Ok(Self::Pinned {
            cache: base.join("atlas/usbboot").join(COMMIT),
        })
    }

    /// What the progress line names.
    pub fn describe(&self) -> String {
        match self {
            Self::Folder(folder) => folder.display().to_string(),
            Self::Pinned { cache } => format!(
                "Raspberry Pi usbboot {} (cached in {})",
                &COMMIT[..7],
                cache.display()
            ),
        }
    }

    /// The boot files, fetching the pinned set first when it is not cached whole.
    pub async fn open(
        &self,
        fetch: &dyn Fetch,
        say: &mut (dyn FnMut(String) + Send),
    ) -> Result<BootFiles, String> {
        match self {
            Self::Folder(folder) if folder.join("bootfiles.bin").is_file() => {
                open_set(folder, &FILES, None, say).await
            }
            Self::Folder(folder) => BootFiles::open(folder).map_err(|error| error.to_string()),
            Self::Pinned { cache } => open_set(cache, &FILES, Some(fetch), say).await,
        }
    }
}

/// The network for the boot files: ureq over rustls (ring, Mozilla's roots built in), run off the async runtime.
/// Lighter in the `atlas` binary than the app's reqwest fetcher, and the files are small enough to read whole.
#[derive(Clone, Copy, Debug, Default)]
pub struct Https;

#[async_trait]
impl Fetch for Https {
    async fn get(&self, url: &str, _offset: u64) -> Result<Reply, String> {
        let url = url.to_string();
        tokio::task::spawn_blocking(move || {
            let config = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .timeout_connect(Some(Duration::from_secs(15)))
                .timeout_global(Some(Duration::from_secs(300)))
                .user_agent(concat!("atlas/", env!("CARGO_PKG_VERSION")))
                .build();
            let mut response = ureq::Agent::new_with_config(config)
                .get(&url)
                .call()
                .map_err(|error| error.to_string())?;
            let status = response.status().as_u16();
            let bytes = response
                .body_mut()
                .with_config()
                .limit(MAX_BYTES + 1)
                .read_to_vec()
                .map_err(|error| error.to_string())?;
            Ok(Reply {
                status,
                body: Box::new(Whole(Some(bytes))),
            })
        })
        .await
        .map_err(|error| error.to_string())?
    }
}

/// A body already read whole.
struct Whole(Option<Vec<u8>>);

#[async_trait]
impl Body for Whole {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.take())
    }
}

/// The boot files of `set` (named `boot.img`, `config.txt` and `bootfiles.bin`, as [`FILES`]), each from `cache`
/// when it has its pinned SHA-256 there, else fetched from `<BASE>/<COMMIT>/<path>` and cached. With no `fetch`
/// (a `--boot-files` folder), a file missing or changed there is an error.
pub async fn open_set(
    cache: &Path,
    set: &[Pinned],
    fetch: Option<&dyn Fetch>,
    say: &mut (dyn FnMut(String) + Send),
) -> Result<BootFiles, String> {
    let mut contents = BTreeMap::new();
    for &file in set {
        let path = cache.join(file.name);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) if hex(&Sha256::digest(&bytes)) == file.sha256 => bytes,
            cached => {
                let Some(fetch) = fetch else {
                    let state = if cached.is_ok() {
                        "does not have its pinned SHA-256"
                    } else {
                        "is missing"
                    };
                    return Err(format!(
                        "the storage gadget's {} {state} in {}. {}",
                        file.name,
                        cache.display(),
                        how_to_get(set)
                    ));
                };
                if cached.is_ok() {
                    say(format!(
                        "boot files: the cached {} does not have its pinned SHA-256; fetching it again",
                        path.display()
                    ));
                }
                download(cache, set, file, fetch, say).await?
            }
        };
        contents.insert(file.name, bytes);
    }
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for name in ["boot.img", "config.txt"] {
        files.insert(name.to_string(), contents.remove(name).unwrap_or_default());
    }
    for (name, bytes) in unpack(contents.get("bootfiles.bin").map_or(&[][..], Vec::as_slice))? {
        files.insert(name, bytes);
    }
    if !files.contains_key("2712/bootcode5.bin") {
        return Err("the storage gadget's bootfiles.bin holds no 2712/bootcode5.bin".into());
    }
    Ok(BootFiles::in_memory(files))
}

/// Fetches `file` into `cache` (through `<name>.part`, renamed once its SHA-256 is the pinned one) and returns it.
async fn download(
    cache: &Path,
    set: &[Pinned],
    file: Pinned,
    fetch: &dyn Fetch,
    say: &mut (dyn FnMut(String) + Send),
) -> Result<Vec<u8>, String> {
    let url = format!("{BASE}/{COMMIT}/{}", file.path);
    let failed = |why: String| {
        format!(
            "the storage gadget's {} could not be fetched from {url}: {why}. {}",
            file.name,
            how_to_get(set)
        )
    };
    say(format!("boot files: fetching {url}"));
    let reply = fetch.get(&url, 0).await.map_err(failed)?;
    if !(200..300).contains(&reply.status) {
        return Err(failed(format!("the server answered {}", reply.status)));
    }
    let mut body = reply.body;
    let mut bytes = Vec::new();
    while let Some(piece) = body.next_chunk().await.map_err(failed)? {
        if (bytes.len() + piece.len()) as u64 > MAX_BYTES {
            return Err(failed(format!("larger than {MAX_BYTES} bytes")));
        }
        bytes.extend_from_slice(&piece);
    }
    let got = hex(&Sha256::digest(&bytes));
    if got != file.sha256 {
        return Err(format!(
            "the storage gadget's {} from {url} does not have its pinned SHA-256 (got {got}, pinned {}); it was not \
             used or kept",
            file.name, file.sha256
        ));
    }
    let keep = || -> std::io::Result<()> {
        std::fs::create_dir_all(cache)?;
        let part = cache.join(format!("{}.part", file.name));
        let mut out = std::fs::File::create(&part)?;
        out.write_all(&bytes)?;
        out.sync_all()?;
        std::fs::rename(&part, cache.join(file.name))
    };
    // A cache that cannot be written costs a fetch next time, not this run.
    if let Err(error) = keep() {
        say(format!(
            "boot files: {} not cached ({error}); it will be fetched again next time",
            file.name
        ));
    }
    Ok(bytes)
}

/// What to do when the files cannot be fetched: both ways, with each file's URL and SHA-256.
fn how_to_get(set: &[Pinned]) -> String {
    let mut text = String::from(
        "The storage gadget's boot files are fetched once, on the first flash, and kept in ~/.cache/atlas/usbboot. \
         Either connect this computer to the internet once and run again, or download these files on another \
         computer, put them in one folder, and pass it with --boot-files <folder> (or ATLAS_USBBOOT_DIR=<folder>):",
    );
    for file in set {
        text.push_str(&format!(
            "\n  {}  {BASE}/{COMMIT}/{}  sha256 {}",
            file.name, file.path, file.sha256
        ));
    }
    text
}

/// The second stages in `bootfiles.bin`: regular files at `<4 digits>/<name>` only (folders skipped). Anything else
/// in the tar refuses the whole set.
pub fn unpack(tar: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let bad = |why: String| format!("the storage gadget's bootfiles.bin {why}");
    let mut archive = tar::Archive::new(tar);
    let mut out = Vec::new();
    for entry in archive.entries().map_err(|error| bad(error.to_string()))? {
        let mut entry = entry.map_err(|error| bad(error.to_string()))?;
        let raw = entry.path_bytes().into_owned();
        let name =
            String::from_utf8(raw).map_err(|_| bad("holds a path that is not UTF-8".into()))?;
        let Some((chip, file)) = name.split_once('/') else {
            return Err(bad(format!("holds an unexpected path {name:?}")));
        };
        let chip_ok = chip.len() == 4 && chip.bytes().all(|byte| byte.is_ascii_digit());
        let file_ok = file
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
            && file != "."
            && file != "..";
        if !chip_ok || !file_ok {
            return Err(bad(format!("holds an unexpected path {name:?}")));
        }
        let kind = entry.header().entry_type();
        if file.is_empty() && kind.is_dir() {
            continue;
        }
        if !kind.is_file() || file.is_empty() {
            return Err(bad(format!("holds {name:?}, which is not a plain file")));
        }
        let mut bytes = Vec::new();
        entry
            .by_ref()
            .take(MAX_BYTES)
            .read_to_end(&mut bytes)
            .map_err(|error| bad(error.to_string()))?;
        out.push((name, bytes));
    }
    Ok(out)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
