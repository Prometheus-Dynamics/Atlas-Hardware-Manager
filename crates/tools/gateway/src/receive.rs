//! The file receiver: board images pushed to the gateway, written to the cache part by part, checked
//! against their digest, and kept only when they match.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};

use sha2::{Digest, Sha256};

use crate::cache::ImageCache;

/// An image that was kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Committed {
    /// Its digest, in hex: its name in the cache.
    pub digest: String,
    /// Its size.
    pub size: u64,
    /// The images the cache evicted to make room.
    pub evicted: Vec<String>,
}

/// The prefix the gateway receives images under.
pub const PREFIX: &str = "images/";

#[derive(Debug)]
struct Pending {
    digest: String,
    size: u64,
    received: u64,
    file: File,
}

/// Receives images. The destination of an image is `images/<digest>.img`; the digest is its name in the
/// cache, so a destination that does not name its digest is refused.
#[derive(Debug)]
pub struct Receiver {
    cache: ImageCache,
    pending: BTreeMap<u64, Pending>,
}

impl Receiver {
    /// A receiver keeping its images in `cache`.
    pub fn new(cache: ImageCache) -> Self {
        Self {
            cache,
            pending: BTreeMap::new(),
        }
    }

    /// The cache, for the flashes that read from it.
    pub fn cache(&mut self) -> &mut ImageCache {
        &mut self.cache
    }

    /// A transfer begins, or begins again: returns how many bytes of it are already here, from which the
    /// sender goes on.
    ///
    /// # Errors
    ///
    /// If the destination is not `images/<digest>.img` for the digest given, or the size is more than
    /// the cache holds, or the part cannot be opened.
    pub fn begin(
        &mut self,
        transfer: u64,
        destination: &str,
        size: u64,
        digest: [u8; 32],
    ) -> Result<u64, String> {
        let hex = hex::encode(digest);
        if destination != format!("{}{hex}.img", PREFIX) {
            return Err(format!(
                "{destination} is not the image's own name {PREFIX}{hex}.img"
            ));
        }
        if size > self.cache.max_bytes() {
            return Err(format!(
                "the image is {size} bytes, more than the cache holds"
            ));
        }
        let path = self.cache.part_path(transfer);
        let have = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let have = if have > size { 0 } else { have };
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .map_err(|error| format!("the part cannot be opened: {error}"))?;
        file.set_len(have)
            .and_then(|()| file.seek(SeekFrom::End(0)).map(|_| ()))
            .map_err(|error| format!("the part cannot be opened: {error}"))?;
        self.pending.insert(
            transfer,
            Pending {
                digest: hex,
                size,
                received: have,
                file,
            },
        );
        Ok(have)
    }

    /// Some bytes of a transfer, at `offset`, which must be where the last byte left off.
    ///
    /// # Errors
    ///
    /// If the transfer is not under way, the offset is not the next byte, or it would pass the size.
    pub fn chunk(&mut self, transfer: u64, offset: u64, data: &[u8]) -> Result<u64, String> {
        let pending = self
            .pending
            .get_mut(&transfer)
            .ok_or_else(|| format!("transfer {transfer} is not under way"))?;
        if offset != pending.received {
            return Err(format!(
                "chunk at {offset}, but the next byte is {}",
                pending.received
            ));
        }
        if pending.received + data.len() as u64 > pending.size {
            return Err("the chunk passes the image's size".into());
        }
        pending
            .file
            .write_all(data)
            .map_err(|error| format!("the part cannot be written: {error}"))?;
        pending.received += data.len() as u64;
        Ok(pending.received)
    }

    /// Every byte is here: checks the size and the digest, and keeps the image.
    ///
    /// # Errors
    ///
    /// If the transfer is not complete or its digest is not the one it began with (the part is removed),
    /// or the cache cannot keep it.
    pub fn commit(&mut self, transfer: u64) -> Result<Committed, String> {
        let pending = self
            .pending
            .remove(&transfer)
            .ok_or_else(|| format!("transfer {transfer} is not under way"))?;
        let part = self.cache.part_path(transfer);
        if pending.received != pending.size {
            return Err(format!(
                "{} of {} bytes are here",
                pending.received, pending.size
            ));
        }
        drop(pending.file);
        let got = digest_of(&part).map_err(|error| format!("the part cannot be read: {error}"))?;
        if got != pending.digest {
            let _ = fs::remove_file(&part);
            return Err(format!(
                "sha256 {got} is not the image's {}",
                pending.digest
            ));
        }
        let evicted = self
            .cache
            .insert(&pending.digest, pending.size, &part)
            .map_err(|error| error.to_string())?;
        Ok(Committed {
            digest: pending.digest,
            size: pending.size,
            evicted,
        })
    }

    /// Whether a transfer is under way.
    pub fn is_pending(&self, transfer: u64) -> bool {
        self.pending.contains_key(&transfer)
    }
}

/// The SHA-256 of the file at `path`, in lower-case hex, read in pieces.
fn digest_of(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}
