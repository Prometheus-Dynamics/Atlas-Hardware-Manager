//! Gaia's `gaia.firmware-manifest` v1: the `<name>.manifest` written beside a microcontroller's
//! `<name>.image` (a merged image: bootloader, partition table and app, written at 0x0).
//!
//! Checked before a port is touched, fail-closed: `format` and `version`, `image.kind == "bin"`, the
//! image's exact `size_bytes` and `sha256`, and the merged layout for the manifest's `chip` (the
//! bootloader at that chip's offset, its header naming that chip, the partition table at 0x8000).
//! An image with no manifest beside it is not this module's: [`firmware_beside`] answers `None`.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::EspError;
use crate::image_check::validate_esp_merged_file;
use crate::manifest::sha256_file_hex;

/// The `format` Gaia writes in a firmware manifest.
pub const FIRMWARE_MANIFEST_FORMAT: &str = "gaia.firmware-manifest";
/// The only firmware manifest version read.
pub const FIRMWARE_MANIFEST_VERSION: u32 = 1;
/// The extension of a firmware manifest beside its image.
pub const FIRMWARE_MANIFEST_EXTENSION: &str = "manifest";

#[derive(Debug, Deserialize)]
struct Manifest {
    format: String,
    version: u32,
    chip: String,
    image: ImageEntry,
}

#[derive(Debug, Deserialize)]
struct ImageEntry {
    kind: String,
    size_bytes: u64,
    sha256: String,
}

/// An image its firmware manifest vouches for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedFirmware {
    pub manifest_path: PathBuf,
    /// The chip the image is built for (`esp32c5`).
    pub chip: String,
    pub size_bytes: u64,
    pub sha256: String,
}

/// The manifest beside `image` (`x.image` -> `x.manifest`), checked against it; `None` when there is none.
///
/// # Errors
/// [`EspError::Manifest`] when the manifest is not a v1 firmware manifest or the image is not the one it
/// names (size, digest, merged layout for its chip); [`EspError::Io`] when either file cannot be read.
pub fn firmware_beside(image: &Path) -> Result<Option<CheckedFirmware>, EspError> {
    let manifest_path = image.with_extension(FIRMWARE_MANIFEST_EXTENSION);
    if manifest_path == image || !manifest_path.is_file() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&manifest_path)
        .map_err(|err| EspError::Io(format!("reading {}: {err}", manifest_path.display())))?;
    let manifest: Manifest = serde_json::from_str(&raw)
        .map_err(|err| EspError::Manifest(format!("{}: {err}", manifest_path.display())))?;
    let named = manifest_path.display();
    if manifest.format != FIRMWARE_MANIFEST_FORMAT || manifest.version != FIRMWARE_MANIFEST_VERSION
    {
        return Err(EspError::Manifest(format!(
            "{named} is {} v{}, not {FIRMWARE_MANIFEST_FORMAT} v{FIRMWARE_MANIFEST_VERSION}",
            manifest.format, manifest.version
        )));
    }
    if manifest.image.kind != "bin" {
        return Err(EspError::Manifest(format!(
            "{named} names a {:?} image; only a merged \"bin\" is written",
            manifest.image.kind
        )));
    }
    let size = std::fs::metadata(image)
        .map_err(|err| EspError::Io(format!("reading {}: {err}", image.display())))?
        .len();
    if size != manifest.image.size_bytes {
        return Err(EspError::Manifest(format!(
            "{} is {size} bytes; {named} says {}",
            image.display(),
            manifest.image.size_bytes
        )));
    }
    let sha256 = sha256_file_hex(image)?;
    if !sha256.eq_ignore_ascii_case(&manifest.image.sha256) {
        return Err(EspError::Manifest(format!(
            "{} has sha256 {sha256}; {named} says {}",
            image.display(),
            manifest.image.sha256
        )));
    }
    let chip = manifest.chip.trim().to_ascii_lowercase();
    validate_esp_merged_file(image, Some(&chip))?;
    Ok(Some(CheckedFirmware {
        manifest_path,
        chip,
        size_bytes: size,
        sha256,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_check::synthetic_esp_merged;
    use crate::manifest::sha256_hex;

    fn write_pair(dir: &Path, image: &[u8], edit: impl FnOnce(&mut serde_json::Value)) -> PathBuf {
        let path = dir.join("fw-esp32-c5.image");
        std::fs::write(&path, image).unwrap();
        let mut manifest = serde_json::json!({
            "format": FIRMWARE_MANIFEST_FORMAT,
            "version": 1,
            "chip": "esp32c5",
            "image": { "kind": "bin", "size_bytes": image.len(), "sha256": sha256_hex(image) },
        });
        edit(&mut manifest);
        std::fs::write(path.with_extension("manifest"), manifest.to_string()).unwrap();
        path
    }

    #[test]
    fn an_image_its_manifest_vouches_for_says_its_chip() {
        let dir = tempfile::tempdir().unwrap();
        let image = synthetic_esp_merged("esp32c5", b"fw");
        let path = write_pair(dir.path(), &image, |_| {});
        let checked = firmware_beside(&path).unwrap().unwrap();
        assert_eq!(checked.chip, "esp32c5");
        assert_eq!(checked.size_bytes, image.len() as u64);
    }

    #[test]
    fn no_manifest_beside_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fw.bin");
        std::fs::write(&path, b"x").unwrap();
        assert_eq!(firmware_beside(&path).unwrap(), None);
    }

    #[test]
    fn a_changed_image_another_chip_or_another_format_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let image = synthetic_esp_merged("esp32c5", b"fw");

        let path = write_pair(dir.path(), &image, |m| {
            m["image"]["sha256"] = "00".repeat(32).into()
        });
        let err = firmware_beside(&path).unwrap_err();
        assert!(
            matches!(err, EspError::Manifest(ref m) if m.contains("sha256")),
            "{err:?}"
        );

        let path = write_pair(dir.path(), &image, |m| m["image"]["size_bytes"] = 1.into());
        let err = firmware_beside(&path).unwrap_err();
        assert!(
            matches!(err, EspError::Manifest(ref m) if m.contains("bytes")),
            "{err:?}"
        );

        // The layout is a C5's: a manifest naming the S3 is refused.
        let path = write_pair(dir.path(), &image, |m| m["chip"] = "esp32s3".into());
        std::assert_matches!(firmware_beside(&path), Err(EspError::Manifest(_)));

        let path = write_pair(dir.path(), &image, |m| {
            m["format"] = "gaia.flash-manifest".into()
        });
        let err = firmware_beside(&path).unwrap_err();
        assert!(
            matches!(err, EspError::Manifest(ref m) if m.contains("not gaia.firmware-manifest")),
            "{err:?}"
        );
    }
}
