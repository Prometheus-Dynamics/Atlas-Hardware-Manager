//! Fail-closed reader and verifier for Gaia's `gaia.flash-manifest` v1 (`flash-manifest.json`).
//!
//! Verifies every contract invariant before a byte is sent to a device:
//! - `format == "gaia.flash-manifest"` and `version == 1`
//! - `image_count == images.len()` and unique non-empty entry names
//! - `image_format` in [`ALLOWED_IMAGE_FORMATS`]
//! - canonical lowercase `flash_offset_hex` (`0x...`) fitting in `u32`
//! - relative `image_path` with zero traversal (`..`, absolute, prefix) and zero symlinks
//!   along any path component
//! - regular file with exact `size_bytes`, exact `sha256`, and exact Castagnoli `crc32c`
//! - optional target `chip` match when checked against a probed or requested chip

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::EspError;

/// Standard filename inside a Gaia release tree.
pub const FLASH_MANIFEST_FILE: &str = "flash-manifest.json";
/// Standard checksum list filename inside a Gaia release tree.
pub const SHA256SUMS_FILE: &str = "SHA256SUMS";
/// Schema identifier of [`FlashManifest`].
pub const FLASH_MANIFEST_FORMAT: &str = "gaia.flash-manifest";
/// Schema version of [`FlashManifest`].
pub const FLASH_MANIFEST_VERSION: u32 = 1;

/// Allowed canonical values of [`FlashImageEntry::image_format`].
pub const ALLOWED_IMAGE_FORMATS: &[&str] =
    &["esp-merged", "esp-app", "uf2", "ihex", "srec", "raw-bin"];

const CRC32C_POLY_REFLECTED: u32 = 0x82F6_3B78;
const CRC32C_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0usize;
        while bit < 8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ CRC32C_POLY_REFLECTED;
            } else {
                crc >>= 1;
            }
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

/// Castagnoli CRC-32C (RFC 3720, reflected polynomial `0x82F63B78`).
#[must_use]
pub fn crc32c(bytes: &[u8]) -> u32 {
    crc32c_update(0xFFFF_FFFF, bytes) ^ 0xFFFF_FFFF
}

fn crc32c_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        let idx = ((crc ^ u32::from(b)) & 0xFF) as usize;
        crc = (crc >> 8) ^ CRC32C_TABLE[idx];
    }
    crc
}

/// USB VID/PID match pair from `flash-manifest.json` (canonical lowercase `0xXXXX`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UsbMatch {
    pub vid: String,
    pub pid: String,
}

impl UsbMatch {
    /// Parses `vid` and `pid` as canonical `0xXXXX` values.
    pub fn parsed(&self) -> Result<(u16, u16), EspError> {
        Ok((
            parse_canonical_usb_hex(&self.vid, "usb_match.vid")?,
            parse_canonical_usb_hex(&self.pid, "usb_match.pid")?,
        ))
    }
}

/// One flashable image entry inside [`FlashManifest`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlashImageEntry {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_triple: Option<String>,
    pub image_format: String,
    pub flash_offset_hex: String,
    pub image_path: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub crc32c: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flash_size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flash_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flash_freq: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baud: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub usb_match: Vec<UsbMatch>,
}

/// Deterministic hardware-flasher manifest (`flash-manifest.json`, `gaia.flash-manifest` v1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlashManifest {
    pub format: String,
    pub version: u32,
    pub product: String,
    pub image_count: usize,
    pub images: Vec<FlashImageEntry>,
}

impl FlashManifest {
    /// Looks up one image entry by exact name.
    #[must_use]
    pub fn image(&self, name: &str) -> Option<&FlashImageEntry> {
        self.images.iter().find(|entry| entry.name == name)
    }

    /// Selects an image entry: by `name` if given, or the sole image if the manifest has only one.
    pub fn select_image(&self, name: Option<&str>) -> Result<&FlashImageEntry, EspError> {
        match name {
            Some(wanted) => self.image(wanted).ok_or_else(|| {
                let available = self
                    .images
                    .iter()
                    .map(|e| e.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                EspError::Manifest(format!(
                    "manifest has no image named {wanted:?} (available: {available})"
                ))
            }),
            None => match self.images.as_slice() {
                [only] => Ok(only),
                [] => Err(EspError::Manifest("manifest lists no images".into())),
                many => {
                    let available = many
                        .iter()
                        .map(|e| e.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    Err(EspError::Manifest(format!(
                        "manifest has {} images ({available}); pass --image <name>",
                        many.len()
                    )))
                }
            },
        }
    }
}

/// An image entry from [`FlashManifest`] whose on-disk bytes have been verified fail-closed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedImage {
    pub name: String,
    pub chip: Option<String>,
    pub target_triple: Option<String>,
    pub image_format: String,
    pub flash_offset: u32,
    pub flash_offset_hex: String,
    pub image_path: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub sha256: String,
    pub crc32c: String,
    pub baud: Option<u32>,
    pub flash_size: Option<String>,
    pub flash_mode: Option<String>,
    pub flash_freq: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub usb_match: Vec<UsbMatch>,
}

/// Summary of a fail-closed `SHA256SUMS` verification beside `flash-manifest.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sha256SumsReport {
    pub path: PathBuf,
    pub file_count: usize,
    pub manifest_sha256: String,
}

/// A whole verified `gaia.flash-manifest` v1 release (all image entries + optional `SHA256SUMS`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedManifest {
    pub product: String,
    pub manifest_path: PathBuf,
    pub manifest_sha256: String,
    pub image_count: usize,
    pub total_bytes: u64,
    pub images: Vec<VerifiedImage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256sums: Option<Sha256SumsReport>,
}

/// Parses a canonical lowercase hex flash offset (`0x0`, `0x10000`, etc.) into a `u32`.
pub fn parse_flash_offset_hex(text: &str) -> Result<u32, EspError> {
    let hex = text.strip_prefix("0x").ok_or_else(|| {
        EspError::Manifest(format!(
            "flash_offset_hex {text:?} must start with lowercase `0x`"
        ))
    })?;
    if hex.is_empty()
        || hex.len() > 8
        || !hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(EspError::Manifest(format!(
            "flash_offset_hex {text:?} must be canonical lowercase hex fitting in u32"
        )));
    }
    u32::from_str_radix(hex, 16)
        .map_err(|_| EspError::Manifest(format!("flash_offset_hex {text:?} is out of u32 range")))
}

fn parse_canonical_usb_hex(text: &str, field: &str) -> Result<u16, EspError> {
    let hex = text.strip_prefix("0x").ok_or_else(|| {
        EspError::Manifest(format!("{field} {text:?} must be canonical `0xXXXX`"))
    })?;
    if hex.len() != 4
        || !hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(EspError::Manifest(format!(
            "{field} {text:?} must be 4 lowercase hex digits after `0x`"
        )));
    }
    u16::from_str_radix(hex, 16)
        .map_err(|_| EspError::Manifest(format!("invalid {field} {text:?}")))
}

fn validate_hex_digest(text: &str, expected_len: usize, field: &str) -> Result<(), EspError> {
    if text.len() != expected_len
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(EspError::Manifest(format!(
            "{field} {text:?} must be {expected_len} lowercase hex digits"
        )));
    }
    Ok(())
}

fn validate_relative_path(raw: &str) -> Result<PathBuf, EspError> {
    if raw.is_empty() || raw.contains('\0') || raw.contains('\\') {
        return Err(EspError::Manifest(format!(
            "image_path {raw:?} is not a clean relative POSIX path"
        )));
    }
    let path = Path::new(raw);
    let mut out = PathBuf::new();
    let mut count = 0usize;
    for comp in path.components() {
        match comp {
            Component::Normal(part) => {
                out.push(part);
                count += 1;
            }
            _ => {
                return Err(EspError::Manifest(format!(
                    "image_path {raw:?} must be a clean relative path without traversal or root"
                )));
            }
        }
    }
    if count == 0 {
        return Err(EspError::Manifest("image_path is empty".into()));
    }
    Ok(out)
}

/// Reads and validates the structure of a `flash-manifest.json` file (without yet hashing images).
pub fn load_manifest(path: &Path) -> Result<FlashManifest, EspError> {
    let raw = std::fs::read_to_string(path)
        .map_err(|err| EspError::Io(format!("reading {}: {err}", path.display())))?;
    parse_manifest_str(&raw)
}

/// Parses and validates a `gaia.flash-manifest` v1 JSON document.
pub fn parse_manifest_str(raw: &str) -> Result<FlashManifest, EspError> {
    let manifest: FlashManifest = serde_json::from_str(raw)
        .map_err(|err| EspError::Manifest(format!("JSON parse error: {err}")))?;
    if manifest.format != FLASH_MANIFEST_FORMAT {
        return Err(EspError::Manifest(format!(
            "unexpected format {:?}, expected {:?}",
            manifest.format, FLASH_MANIFEST_FORMAT
        )));
    }
    if manifest.version != FLASH_MANIFEST_VERSION {
        return Err(EspError::Manifest(format!(
            "unsupported manifest version {}, expected {}",
            manifest.version, FLASH_MANIFEST_VERSION
        )));
    }
    if manifest.image_count != manifest.images.len() {
        return Err(EspError::Manifest(format!(
            "image_count is {} but images array has {} entries",
            manifest.image_count,
            manifest.images.len()
        )));
    }
    let mut seen = BTreeSet::new();
    for entry in &manifest.images {
        if entry.name.trim().is_empty() {
            return Err(EspError::Manifest("image entry has blank name".into()));
        }
        if !seen.insert(entry.name.as_str()) {
            return Err(EspError::Manifest(format!(
                "duplicate image name {:?}",
                entry.name
            )));
        }
        if !ALLOWED_IMAGE_FORMATS.contains(&entry.image_format.as_str()) {
            return Err(EspError::Manifest(format!(
                "image {:?} has unsupported image_format {:?}",
                entry.name, entry.image_format
            )));
        }
        let _ = parse_flash_offset_hex(&entry.flash_offset_hex)?;
        let _ = validate_relative_path(&entry.image_path)?;
        validate_hex_digest(&entry.sha256, 64, "sha256")?;
        validate_hex_digest(&entry.crc32c, 8, "crc32c")?;
        for pair in &entry.usb_match {
            let _ = pair.parsed()?;
        }
    }
    Ok(manifest)
}

/// Verifies one [`FlashImageEntry`] on disk relative to `root` (the directory holding
/// `flash-manifest.json`), failing closed on symlinks, path traversal, size/hash/CRC mismatch,
/// or chip mismatch.
pub fn verify_image_entry(
    root: &Path,
    entry: &FlashImageEntry,
    expected_chip: Option<&str>,
) -> Result<VerifiedImage, EspError> {
    if let Some(target_chip) = expected_chip {
        let image_chip = entry.chip.as_deref().ok_or_else(|| {
            EspError::Manifest(format!(
                "image {:?} declares no chip, cannot verify against target chip {target_chip:?}",
                entry.name
            ))
        })?;
        if !image_chip.eq_ignore_ascii_case(target_chip) {
            return Err(EspError::ChipMismatch {
                image_chip: image_chip.to_owned(),
                target_chip: target_chip.to_owned(),
            });
        }
    }

    let offset = parse_flash_offset_hex(&entry.flash_offset_hex)?;
    let rel = validate_relative_path(&entry.image_path)?;

    // Reject symlinks along every relative path component under `root`.
    let mut cur = root.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        let meta = std::fs::symlink_metadata(&cur).map_err(|err| {
            EspError::Manifest(format!(
                "image {:?}: cannot stat {}: {err}",
                entry.name,
                cur.display()
            ))
        })?;
        if meta.file_type().is_symlink() {
            return Err(EspError::Manifest(format!(
                "image {:?}: refusing symlink component {}",
                entry.name,
                cur.display()
            )));
        }
    }
    let meta = std::fs::symlink_metadata(&cur).map_err(|err| {
        EspError::Manifest(format!(
            "image {:?}: cannot stat {}: {err}",
            entry.name,
            cur.display()
        ))
    })?;
    if !meta.file_type().is_file() {
        return Err(EspError::Manifest(format!(
            "image {:?}: {} is not a regular file",
            entry.name,
            cur.display()
        )));
    }
    if meta.len() != entry.size_bytes {
        return Err(EspError::Manifest(format!(
            "image {:?}: size mismatch (disk {} bytes, manifest {} bytes)",
            entry.name,
            meta.len(),
            entry.size_bytes
        )));
    }

    let mut file = File::open(&cur)
        .map_err(|err| EspError::Io(format!("opening {}: {err}", cur.display())))?;
    let mut sha = Sha256::new();
    let mut crc = 0xFFFF_FFFFu32;
    let mut total = 0u64;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|err| EspError::Io(format!("reading {}: {err}", cur.display())))?;
        if n == 0 {
            break;
        }
        let chunk = &buf[..n];
        sha.update(chunk);
        crc = crc32c_update(crc, chunk);
        total += n as u64;
    }
    if total != entry.size_bytes {
        return Err(EspError::Manifest(format!(
            "image {:?}: read {} bytes, manifest expects {}",
            entry.name, total, entry.size_bytes
        )));
    }
    let actual_sha: String = sha.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if actual_sha != entry.sha256 {
        return Err(EspError::Manifest(format!(
            "image {:?}: sha256 mismatch (disk {actual_sha}, manifest {})",
            entry.name, entry.sha256
        )));
    }
    let actual_crc = format!("{:08x}", crc ^ 0xFFFF_FFFF);
    if actual_crc != entry.crc32c {
        return Err(EspError::Manifest(format!(
            "image {:?}: crc32c mismatch (disk {actual_crc}, manifest {})",
            entry.name, entry.crc32c
        )));
    }

    // Defense-in-depth binary structure check before any bytes ever reach `espflash`.
    if entry.image_format == "esp-merged" && offset == 0 {
        crate::image_check::validate_esp_merged_file(&cur, entry.chip.as_deref())?;
    } else if entry.image_format == "esp-app" {
        crate::image_check::validate_esp_app_file(&cur)?;
    }

    Ok(VerifiedImage {
        name: entry.name.clone(),
        chip: entry.chip.clone(),
        target_triple: entry.target_triple.clone(),
        image_format: entry.image_format.clone(),
        flash_offset: offset,
        flash_offset_hex: entry.flash_offset_hex.clone(),
        image_path: entry.image_path.clone(),
        path: cur,
        size_bytes: total,
        sha256: actual_sha,
        crc32c: actual_crc,
        baud: entry.baud,
        flash_size: entry.flash_size.clone(),
        flash_mode: entry.flash_mode.clone(),
        flash_freq: entry.flash_freq.clone(),
        usb_match: entry.usb_match.clone(),
    })
}

fn check_no_symlinks_regular_file(
    root: &Path,
    rel: &Path,
    label: &str,
) -> Result<PathBuf, EspError> {
    let mut cur = root.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        let meta = std::fs::symlink_metadata(&cur).map_err(|err| {
            EspError::Manifest(format!("{label}: cannot stat {}: {err}", cur.display()))
        })?;
        if meta.file_type().is_symlink() {
            return Err(EspError::Manifest(format!(
                "{label}: refusing symlink component {}",
                cur.display()
            )));
        }
    }
    let meta = std::fs::symlink_metadata(&cur).map_err(|err| {
        EspError::Manifest(format!("{label}: cannot stat {}: {err}", cur.display()))
    })?;
    if !meta.file_type().is_file() {
        return Err(EspError::Manifest(format!(
            "{label}: {} is not a regular file",
            cur.display()
        )));
    }
    Ok(cur)
}

/// Lowercase hex SHA-256 digest of `data`.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn sha256_file_hex(path: &Path) -> Result<String, EspError> {
    let mut file = File::open(path)
        .map_err(|err| EspError::Io(format!("opening {}: {err}", path.display())))?;
    let mut sha = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|err| EspError::Io(format!("reading {}: {err}", path.display())))?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok(sha.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Fail-closed verification of a sibling `SHA256SUMS` file against every file it lists, the
/// manifest file itself, and every verified image entry.
pub fn verify_sha256sums(
    root: &Path,
    manifest_file: &str,
    manifest_sha256: &str,
    verified_images: &[VerifiedImage],
) -> Result<Sha256SumsReport, EspError> {
    let sums_path =
        check_no_symlinks_regular_file(root, Path::new(SHA256SUMS_FILE), SHA256SUMS_FILE)?;
    let raw = std::fs::read_to_string(&sums_path)
        .map_err(|err| EspError::Io(format!("reading {}: {err}", sums_path.display())))?;

    let mut entries = BTreeMap::<String, String>::new();
    for (idx, line) in raw.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let Some((digest, rel_str)) = line.split_once("  ") else {
            return Err(EspError::Manifest(format!(
                "{SHA256SUMS_FILE} line {}: expected `<sha256>  <path>`",
                idx + 1
            )));
        };
        validate_hex_digest(digest, 64, "SHA256SUMS digest")?;
        let rel = validate_relative_path(rel_str)?;
        if entries
            .insert(rel_str.to_owned(), digest.to_owned())
            .is_some()
        {
            return Err(EspError::Manifest(format!(
                "{SHA256SUMS_FILE}: duplicate entry for {rel_str:?}"
            )));
        }
        let target = check_no_symlinks_regular_file(root, &rel, SHA256SUMS_FILE)?;
        let actual = sha256_file_hex(&target)?;
        if actual != digest {
            return Err(EspError::Manifest(format!(
                "{SHA256SUMS_FILE}: sha256 mismatch for {rel_str:?} (disk {actual}, listed {digest})"
            )));
        }
    }
    if entries.is_empty() {
        return Err(EspError::Manifest(format!("{SHA256SUMS_FILE} is empty")));
    }

    match entries.get(manifest_file) {
        Some(listed) if listed == manifest_sha256 => {}
        Some(listed) => {
            return Err(EspError::Manifest(format!(
                "{SHA256SUMS_FILE}: digest for {manifest_file:?} ({listed}) does not match manifest ({manifest_sha256})"
            )));
        }
        None => {
            return Err(EspError::Manifest(format!(
                "{SHA256SUMS_FILE}: missing entry for {manifest_file:?}"
            )));
        }
    }

    for img in verified_images {
        match entries.get(&img.image_path) {
            Some(listed) if listed == &img.sha256 => {}
            Some(listed) => {
                return Err(EspError::Manifest(format!(
                    "{SHA256SUMS_FILE}: digest for {:?} ({listed}) does not match manifest ({})",
                    img.image_path, img.sha256
                )));
            }
            None => {
                return Err(EspError::Manifest(format!(
                    "{SHA256SUMS_FILE}: missing entry for image {:?}",
                    img.image_path
                )));
            }
        }
    }

    Ok(Sha256SumsReport {
        path: sums_path,
        file_count: entries.len(),
        manifest_sha256: manifest_sha256.to_owned(),
    })
}

/// Verifies every image in `manifest_path` (`flash-manifest.json`), plus the sibling
/// `SHA256SUMS` file if present (or always when `require_sha256sums` is `true`).
pub fn verify_manifest(
    manifest_path: &Path,
    require_sha256sums: bool,
) -> Result<VerifiedManifest, EspError> {
    let manifest_meta = std::fs::symlink_metadata(manifest_path).map_err(|err| {
        EspError::Manifest(format!("cannot stat {}: {err}", manifest_path.display()))
    })?;
    if manifest_meta.file_type().is_symlink() || !manifest_meta.file_type().is_file() {
        return Err(EspError::Manifest(format!(
            "manifest {} must be a regular non-symlink file",
            manifest_path.display()
        )));
    }
    let manifest_sha256 = sha256_file_hex(manifest_path)?;
    let manifest = load_manifest(manifest_path)?;
    let root = manifest_path.parent().unwrap_or_else(|| Path::new("."));

    let mut verified_images = Vec::with_capacity(manifest.images.len());
    let mut total_bytes = 0u64;
    for entry in &manifest.images {
        let verified = verify_image_entry(root, entry, None)?;
        total_bytes = total_bytes.saturating_add(verified.size_bytes);
        verified_images.push(verified);
    }

    let manifest_file_name = manifest_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(FLASH_MANIFEST_FILE);
    let sums_candidate = root.join(SHA256SUMS_FILE);
    let sha256sums = if require_sha256sums || sums_candidate.exists() {
        Some(verify_sha256sums(
            root,
            manifest_file_name,
            &manifest_sha256,
            &verified_images,
        )?)
    } else {
        None
    };

    Ok(VerifiedManifest {
        product: manifest.product,
        manifest_path: manifest_path.to_path_buf(),
        manifest_sha256,
        image_count: verified_images.len(),
        total_bytes,
        images: verified_images,
        sha256sums,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha256_hex(data: &[u8]) -> String {
        Sha256::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn make_manifest_dir(payload: &[u8], chip: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let img_dir = dir.path().join("images");
        std::fs::create_dir_all(&img_dir).unwrap();
        std::fs::write(img_dir.join("demo.bin"), payload).unwrap();

        let manifest = FlashManifest {
            format: FLASH_MANIFEST_FORMAT.into(),
            version: FLASH_MANIFEST_VERSION,
            product: "test-product".into(),
            image_count: 1,
            images: vec![FlashImageEntry {
                name: "demo".into(),
                chip: Some(chip.into()),
                target_triple: Some("riscv32imac-unknown-none-elf".into()),
                image_format: "esp-merged".into(),
                flash_offset_hex: "0x0".into(),
                image_path: "images/demo.bin".into(),
                size_bytes: payload.len() as u64,
                sha256: sha256_hex(payload),
                crc32c: format!("{:08x}", crc32c(payload)),
                flash_size: Some("4mb".into()),
                flash_mode: Some("dio".into()),
                flash_freq: Some("40mhz".into()),
                baud: Some(460_800),
                usb_match: vec![UsbMatch {
                    vid: "0x303a".into(),
                    pid: "0x1001".into(),
                }],
            }],
        };
        let manifest_path = dir.path().join(FLASH_MANIFEST_FILE);
        std::fs::write(
            &manifest_path,
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();
        (dir, manifest_path)
    }

    #[test]
    fn crc32c_matches_rfc3720_check_value() {
        assert_eq!(crc32c(b"123456789"), 0xE306_9283);
    }

    #[test]
    fn valid_manifest_verifies_end_to_end() {
        let payload = crate::image_check::synthetic_esp_merged("esp32c5", b"demo-c5");
        let (dir, manifest_path) = make_manifest_dir(&payload, "esp32c5");
        let manifest = load_manifest(&manifest_path).unwrap();
        let entry = manifest.select_image(None).unwrap();
        let verified = verify_image_entry(dir.path(), entry, Some("esp32c5")).unwrap();
        assert_eq!(verified.flash_offset, 0);
        assert_eq!(verified.size_bytes, payload.len() as u64);
        assert_eq!(verified.chip.as_deref(), Some("esp32c5"));
    }

    #[test]
    fn chip_mismatch_is_refused() {
        let (dir, manifest_path) = make_manifest_dir(b"hello", "esp32c5");
        let manifest = load_manifest(&manifest_path).unwrap();
        let entry = manifest.select_image(Some("demo")).unwrap();
        let err = verify_image_entry(dir.path(), entry, Some("esp32s3")).unwrap_err();
        std::assert_matches!(err, EspError::ChipMismatch { .. }, "{err:?}");
    }

    #[test]
    fn tampered_payload_fails_closed() {
        let (dir, manifest_path) = make_manifest_dir(b"good-bytes", "esp32c3");
        std::fs::write(dir.path().join("images/demo.bin"), b"evil-bytes").unwrap();
        let manifest = load_manifest(&manifest_path).unwrap();
        let entry = manifest.select_image(None).unwrap();
        let err = verify_image_entry(dir.path(), entry, Some("esp32c3")).unwrap_err();
        assert!(
            matches!(err, EspError::Manifest(ref msg) if msg.contains("sha256 mismatch")),
            "{err:?}"
        );
    }

    #[test]
    fn traversal_path_is_refused_at_parse() {
        let (_dir, manifest_path) = make_manifest_dir(b"abc", "esp32c5");
        let raw = std::fs::read_to_string(&manifest_path)
            .unwrap()
            .replace("images/demo.bin", "../etc/passwd");
        let err = parse_manifest_str(&raw).unwrap_err();
        std::assert_matches!(err, EspError::Manifest(_), "{err:?}");
    }

    #[cfg(unix)]
    #[test]
    fn symlink_image_is_refused_fail_closed() {
        let (dir, manifest_path) = make_manifest_dir(b"payload", "esp32c5");
        let outside = dir.path().join("outside.bin");
        std::fs::write(&outside, b"payload").unwrap();
        let img = dir.path().join("images/demo.bin");
        std::fs::remove_file(&img).unwrap();
        std::os::unix::fs::symlink(&outside, &img).unwrap();

        let manifest = load_manifest(&manifest_path).unwrap();
        let entry = manifest.select_image(None).unwrap();
        let err = verify_image_entry(dir.path(), entry, Some("esp32c5")).unwrap_err();
        assert!(
            matches!(err, EspError::Manifest(ref msg) if msg.contains("symlink")),
            "{err:?}"
        );
    }
}
