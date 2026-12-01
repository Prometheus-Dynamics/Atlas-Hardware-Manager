//! The gateway's image cache: bounded, keyed by digest, least recently used goes first, and an image a
//! running flash is using is never evicted.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Why an image was not kept.
#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    /// The image alone is larger than the whole cache.
    #[error("the image is {size} bytes, more than the cache holds ({max} bytes)")]
    TooLarge { size: u64, max: u64 },
    /// Everything left in the cache is in use by a flash, so the image does not fit now.
    #[error("the cache is full of images in use ({used} bytes): the image needs {size} more")]
    Full { used: u64, size: u64 },
    /// A file could not be written or moved.
    #[error("cache: {0}")]
    Io(#[from] io::Error),
}

#[derive(Clone, Debug)]
struct Entry {
    size: u64,
    /// The cache's clock when it was last used: the smallest goes first.
    used: u64,
}

/// The image cache, in one directory: `<digest>.img` files, and `.parts/` for transfers under way.
#[derive(Debug)]
pub struct ImageCache {
    dir: PathBuf,
    max_bytes: u64,
    entries: BTreeMap<String, Entry>,
    pinned: BTreeSet<String>,
    clock: u64,
}

impl ImageCache {
    /// Opens the cache in `dir`, keeping the images already there (named by their digest) and
    /// bounded to `max_bytes`. Files that are not images are left alone.
    ///
    /// # Errors
    ///
    /// If the directory cannot be made or read.
    pub fn open(dir: &Path, max_bytes: u64) -> io::Result<Self> {
        fs::create_dir_all(dir.join(".parts"))?;
        let mut entries = BTreeMap::new();
        for item in fs::read_dir(dir)? {
            let item = item?;
            let name = item.file_name();
            let Some(digest) = name.to_str().and_then(|n| n.strip_suffix(".img")) else {
                continue;
            };
            if !is_digest(digest) {
                continue;
            }
            entries.insert(
                digest.to_string(),
                Entry {
                    size: item.metadata()?.len(),
                    used: 0,
                },
            );
        }
        let mut cache = Self {
            dir: dir.to_owned(),
            max_bytes,
            entries,
            pinned: BTreeSet::new(),
            clock: 0,
        };
        cache.evict_to(max_bytes)?;
        Ok(cache)
    }

    /// Where the part file of transfer `transfer` goes.
    pub fn part_path(&self, transfer: u64) -> PathBuf {
        self.dir.join(".parts").join(transfer.to_string())
    }

    /// The bound, in bytes.
    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    /// The bytes held now.
    pub fn total(&self) -> u64 {
        self.entries.values().map(|e| e.size).sum()
    }

    /// Whether an image with this digest is held.
    pub fn contains(&self, digest: &str) -> bool {
        self.entries.contains_key(digest)
    }

    /// The path of the image with this digest, marking it used. `None` when it is not held.
    pub fn get(&mut self, digest: &str) -> Option<PathBuf> {
        self.clock += 1;
        let clock = self.clock;
        let entry = self.entries.get_mut(digest)?;
        entry.used = clock;
        Some(self.dir.join(format!("{digest}.img")))
    }

    /// Keeps `part` (a finished, verified transfer) as the image with this digest, evicting the least
    /// recently used images not in use until it fits. Returns the digests evicted.
    ///
    /// # Errors
    ///
    /// [`CacheError::TooLarge`] if the image alone exceeds the bound; [`CacheError::Full`] if what is
    /// left after eviction is all in use; or an I/O error. The part is left where it was on error.
    pub fn insert(
        &mut self,
        digest: &str,
        size: u64,
        part: &Path,
    ) -> Result<Vec<String>, CacheError> {
        if size > self.max_bytes {
            return Err(CacheError::TooLarge {
                size,
                max: self.max_bytes,
            });
        }
        if self.entries.contains_key(digest) {
            fs::remove_file(part)?;
            return Ok(Vec::new());
        }
        let evicted = self.evict_for(size)?;
        fs::rename(part, self.dir.join(format!("{digest}.img")))?;
        self.clock += 1;
        self.entries.insert(
            digest.to_string(),
            Entry {
                size,
                used: self.clock,
            },
        );
        Ok(evicted)
    }

    /// Holds the image with this digest for a flash: it is not evicted until [`Self::unpin`].
    pub fn pin(&mut self, digest: &str) {
        self.pinned.insert(digest.to_string());
    }

    /// Lets the image with this digest be evicted again.
    pub fn unpin(&mut self, digest: &str) {
        self.pinned.remove(digest);
    }

    fn evict_for(&mut self, size: u64) -> Result<Vec<String>, CacheError> {
        let room = self.max_bytes - size;
        let evicted = self.evict_to(room)?;
        if self.total() > room {
            return Err(CacheError::Full {
                used: self.total(),
                size,
            });
        }
        Ok(evicted)
    }

    fn evict_to(&mut self, bound: u64) -> io::Result<Vec<String>> {
        let mut evicted = Vec::new();
        while self.total() > bound {
            let victim = self
                .entries
                .iter()
                .filter(|(digest, _)| !self.pinned.contains(*digest))
                .min_by_key(|(_, entry)| entry.used)
                .map(|(digest, _)| digest.clone());
            let Some(victim) = victim else { break };
            fs::remove_file(self.dir.join(format!("{victim}.img")))?;
            self.entries.remove(&victim);
            evicted.push(victim);
        }
        Ok(evicted)
    }
}

/// A SHA-256 in lower-case hex: 64 digits.
pub fn is_digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
