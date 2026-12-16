//! Defense-in-depth pure-Rust pre-flash sanity checks for Espressif binary images.
//!
//! Before invoking `espflash write-bin`, Atlas verifies:
//! - For `esp-merged` images written at `0x0`:
//!   - File length covers at least the partition table entry at `0x8000` (`>= 0x8020` bytes).
//!   - Espressif image magic byte `0xE9` is present at the chip's 2nd-stage bootloader offset
//!     (`0x0`, `0x1000`, or `0x2000`).
//!   - When the chip is known and the extended header `chip_id` (u16 LE at `boot_offset + 12`)
//!     is present, it agrees with the expected chip ID (catching accidental cross-chip flashes).
//!   - Partition table entry magic bytes `0xAA 0x50` are present at `0x8000`.
//! - For standalone `esp-app` images:
//!   - Espressif image magic byte `0xE9` is present at offset `0x0`.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::EspError;

/// Espressif ROM image header magic byte (`ESP_IMAGE_HEADER_MAGIC`).
pub const ESP_IMAGE_MAGIC: u8 = 0xE9;
/// Default Espressif partition table offset inside a merged flash image.
pub const PARTITION_TABLE_OFFSET: usize = 0x8000;
/// Espressif partition table entry magic bytes (`0x50AA` little-endian = `[0xAA, 0x50]`).
pub const PARTITION_TABLE_MAGIC: [u8; 2] = [0xAA, 0x50];
/// Minimum length required to inspect bootloader + first partition table entry at `0x8000`.
pub const MIN_MERGED_IMAGE_BYTES: usize = PARTITION_TABLE_OFFSET + 32;

/// Returns the standard 2nd-stage bootloader flash offset (`0x0`, `0x1000`, or `0x2000`) for a
/// known Espressif chip identifier.
#[must_use]
pub fn bootloader_offset_for_chip(chip: &str) -> Option<usize> {
    match chip.trim().to_ascii_lowercase().as_str() {
        "esp32" | "esp32s2" => Some(0x1000),
        "esp32c2" | "esp32c3" | "esp32c6" | "esp32c61" | "esp32h2" | "esp32s3" => Some(0x0),
        "esp32c5" | "esp32h4" | "esp32p4" => Some(0x2000),
        _ => None,
    }
}

/// Returns the Espressif extended-header `chip_id` (`u16` LE at `boot_offset + 12`) for known
/// chips, per ESP-IDF `esp_chip_id_t`.
#[must_use]
pub fn chip_id_for_chip(chip: &str) -> Option<u16> {
    match chip.trim().to_ascii_lowercase().as_str() {
        "esp32" => Some(0),
        "esp32s2" => Some(2),
        "esp32c3" => Some(5),
        "esp32s3" => Some(9),
        "esp32c2" => Some(12),
        "esp32c6" => Some(13),
        "esp32h2" => Some(16),
        "esp32p4" => Some(18),
        "esp32c61" => Some(20),
        "esp32c5" => Some(23),
        "esp32h4" => Some(28),
        _ => None,
    }
}

/// Summary extracted by [`validate_esp_merged_bytes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EspMergedSummary {
    pub bootloader_offset: usize,
    pub header_chip_id: u16,
}

/// Pure-Rust sanity check on the prefix bytes (`>= 0x8020` bytes) of an `esp-merged` image.
pub fn validate_esp_merged_bytes(
    bytes: &[u8],
    chip: Option<&str>,
) -> Result<EspMergedSummary, EspError> {
    if bytes.len() < MIN_MERGED_IMAGE_BYTES {
        return Err(EspError::Manifest(format!(
            "esp-merged image is too small ({} bytes; expected at least {} bytes to cover bootloader and partition table at 0x{:x})",
            bytes.len(),
            MIN_MERGED_IMAGE_BYTES,
            PARTITION_TABLE_OFFSET
        )));
    }

    let boot_offset = match chip {
        Some(c) => match bootloader_offset_for_chip(c) {
            Some(off) => {
                if bytes[off] != ESP_IMAGE_MAGIC {
                    return Err(EspError::Manifest(format!(
                        "esp-merged image for {c} missing bootloader magic 0x{ESP_IMAGE_MAGIC:02x} at 0x{off:x} (found 0x{:02x})",
                        bytes[off]
                    )));
                }
                off
            }
            None => [0x0usize, 0x1000, 0x2000]
                .into_iter()
                .find(|&off| bytes[off] == ESP_IMAGE_MAGIC)
                .ok_or_else(|| {
                    EspError::Manifest(format!(
                        "esp-merged image missing bootloader magic 0x{ESP_IMAGE_MAGIC:02x} at 0x0, 0x1000, or 0x2000"
                    ))
                })?,
        },
        None => [0x0usize, 0x1000, 0x2000]
            .into_iter()
            .find(|&off| bytes[off] == ESP_IMAGE_MAGIC)
            .ok_or_else(|| {
                EspError::Manifest(format!(
                    "esp-merged image missing bootloader magic 0x{ESP_IMAGE_MAGIC:02x} at 0x0, 0x1000, or 0x2000"
                ))
            })?,
    };

    let header_chip_id = u16::from_le_bytes([bytes[boot_offset + 12], bytes[boot_offset + 13]]);
    if let Some(c) = chip
        && let Some(expected_id) = chip_id_for_chip(c)
        && header_chip_id != expected_id
    {
        return Err(EspError::ChipMismatch {
            image_chip: format!("chip_id={header_chip_id}"),
            target_chip: format!("{c} (expected chip_id={expected_id})"),
        });
    }

    let pt = &bytes[PARTITION_TABLE_OFFSET..PARTITION_TABLE_OFFSET + 2];
    if pt != PARTITION_TABLE_MAGIC {
        return Err(EspError::Manifest(format!(
            "esp-merged image missing partition table magic 0xAA 0x50 at 0x{PARTITION_TABLE_OFFSET:x} (found 0x{:02x} 0x{:02x})",
            pt[0], pt[1]
        )));
    }

    Ok(EspMergedSummary {
        bootloader_offset: boot_offset,
        header_chip_id,
    })
}

/// Reads the first `0x8020` bytes of `path` and runs [`validate_esp_merged_bytes`].
pub fn validate_esp_merged_file(
    path: &Path,
    chip: Option<&str>,
) -> Result<EspMergedSummary, EspError> {
    let mut file = File::open(path)
        .map_err(|err| EspError::Io(format!("opening {}: {err}", path.display())))?;
    let mut prefix = vec![0u8; MIN_MERGED_IMAGE_BYTES];
    let mut filled = 0usize;
    while filled < prefix.len() {
        let n = file
            .read(&mut prefix[filled..])
            .map_err(|err| EspError::Io(format!("reading {}: {err}", path.display())))?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    prefix.truncate(filled);
    validate_esp_merged_bytes(&prefix, chip)
}

/// Sanity check for a standalone `esp-app` image file (magic `0xE9` at offset `0x0`).
pub fn validate_esp_app_file(path: &Path) -> Result<(), EspError> {
    let mut file = File::open(path)
        .map_err(|err| EspError::Io(format!("opening {}: {err}", path.display())))?;
    let mut head = [0u8; 24];
    let n = file
        .read(&mut head)
        .map_err(|err| EspError::Io(format!("reading {}: {err}", path.display())))?;
    if n < 24 {
        return Err(EspError::Manifest(format!(
            "esp-app image {} is too small ({n} bytes; expected >= 24 bytes)",
            path.display()
        )));
    }
    if head[0] != ESP_IMAGE_MAGIC {
        return Err(EspError::Manifest(format!(
            "esp-app image {} missing magic 0x{ESP_IMAGE_MAGIC:02x} at 0x0 (found 0x{:02x})",
            path.display(),
            head[0]
        )));
    }
    Ok(())
}

/// Builds a minimal valid synthetic `esp-merged` byte vector for unit/integration tests.
#[must_use]
pub fn synthetic_esp_merged(chip: &str, tag: &[u8]) -> Vec<u8> {
    let mut buf = vec![0xFFu8; MIN_MERGED_IMAGE_BYTES + tag.len()];
    let boot_off = bootloader_offset_for_chip(chip).unwrap_or(0x0);
    buf[boot_off] = ESP_IMAGE_MAGIC;
    if let Some(cid) = chip_id_for_chip(chip) {
        let cid_bytes = cid.to_le_bytes();
        buf[boot_off + 12] = cid_bytes[0];
        buf[boot_off + 13] = cid_bytes[1];
    }
    buf[PARTITION_TABLE_OFFSET] = PARTITION_TABLE_MAGIC[0];
    buf[PARTITION_TABLE_OFFSET + 1] = PARTITION_TABLE_MAGIC[1];
    buf[MIN_MERGED_IMAGE_BYTES..].copy_from_slice(tag);
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_chip_bootloader_offsets_and_partition_table_magic() {
        for (chip, expected_off, expected_id) in [
            ("esp32", 0x1000, 0),
            ("esp32s2", 0x1000, 2),
            ("esp32c3", 0x0, 5),
            ("esp32s3", 0x0, 9),
            ("esp32c5", 0x2000, 23),
            ("esp32p4", 0x2000, 18),
        ] {
            let bytes = synthetic_esp_merged(chip, b"test");
            let summary = validate_esp_merged_bytes(&bytes, Some(chip)).unwrap();
            assert_eq!(summary.bootloader_offset, expected_off, "{chip}");
            assert_eq!(summary.header_chip_id, expected_id, "{chip}");
        }
    }

    #[test]
    fn refuses_wrong_chip_offset_wrong_chip_id_and_missing_partition_table() {
        // C5 image checked as C3 must fail (0xE9 is at 0x2000, not 0x0).
        let c5 = synthetic_esp_merged("esp32c5", b"c5");
        std::assert_matches!(
            validate_esp_merged_bytes(&c5, Some("esp32c3")),
            Err(EspError::Manifest(_))
        );

        // C3 image checked as S3 shares offset 0x0 but disagrees on chip_id (5 vs 9).
        let c3 = synthetic_esp_merged("esp32c3", b"c3");
        std::assert_matches!(
            validate_esp_merged_bytes(&c3, Some("esp32s3")),
            Err(EspError::ChipMismatch { .. })
        );

        // Missing 0xAA 0x50 partition table magic fails closed.
        let mut no_pt = synthetic_esp_merged("esp32c3", b"c3");
        no_pt[PARTITION_TABLE_OFFSET] = 0x00;
        std::assert_matches!(
            validate_esp_merged_bytes(&no_pt, Some("esp32c3")),
            Err(EspError::Manifest(msg)) if msg.contains("partition table")
        );

        // Truncated image fails closed.
        std::assert_matches!(
            validate_esp_merged_bytes(&[0xE9; 64], Some("esp32c3")),
            Err(EspError::Manifest(msg)) if msg.contains("too small")
        );
    }
}
