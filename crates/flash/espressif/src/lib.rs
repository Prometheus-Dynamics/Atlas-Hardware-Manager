//! Espressif MCU flashing through the plain `espflash` path, without Atlas core types.
//!
//! This crate keeps every board and product name out of code:
//! - [`port`] discovers USB-serial devices strictly matching a configured [`UsbFilter`]
//!   (defaulting to Espressif vendor `0x303a`, plus optional explicit data-only
//!   `vid:pid:serial` allowlist entries) without ever opening non-matching ports.
//! - [`manifest`] parses and fail-closed verifies Gaia's `gaia.flash-manifest` v1
//!   (`flash-manifest.json`), checking format, version, path safety (no traversal or
//!   symlinks), exact size, SHA-256, Castagnoli CRC-32C, and optional chip match.
//! - [`runner`] drives the external `espflash` CLI behind [`EspflashRunner`] so unit
//!   tests run deterministically with fakes while production runs use pinned `espflash`.
//!   It probes a board, flashes a verified image, and recovers a board into download mode.
//! - [`firmware`] checks Gaia's `gaia.firmware-manifest` v1 beside a `.image` (size, SHA-256, chip,
//!   merged layout) before that image is written.
//! - [`image_check`] validates the merged ESP image layout that [`manifest`] and [`runner`]
//!   check before writing.
//! - [`partitions`] parses ESP-IDF partition tables so a merged USB flash keeps the board's NVS
//!   settings when both tables place `nvs` at the same sector-aligned span.

pub mod error;
pub mod firmware;
pub mod image_check;
pub mod manifest;
pub mod partitions;
pub mod port;
pub mod runner;

pub use error::EspError;
pub use firmware::{
    CheckedFirmware, FIRMWARE_MANIFEST_EXTENSION, FIRMWARE_MANIFEST_FORMAT,
    FIRMWARE_MANIFEST_VERSION, firmware_beside,
};
pub use image_check::{
    ESP_IMAGE_MAGIC, EspMergedSummary, MIN_MERGED_IMAGE_BYTES, PARTITION_TABLE_MAGIC,
    PARTITION_TABLE_OFFSET, bootloader_offset_for_chip, chip_id_for_chip, synthetic_esp_merged,
    validate_esp_app_file, validate_esp_merged_bytes, validate_esp_merged_file,
};
pub use manifest::{
    ALLOWED_IMAGE_FORMATS, FLASH_MANIFEST_FILE, FLASH_MANIFEST_FORMAT, FLASH_MANIFEST_VERSION,
    FlashImageEntry, FlashManifest, SHA256SUMS_FILE, Sha256SumsReport, UsbMatch, VerifiedImage,
    VerifiedManifest, crc32c, load_manifest, parse_flash_offset_hex, sha256_hex,
    verify_image_entry, verify_manifest, verify_sha256sums,
};
pub use partitions::{
    SettingsPlan, Span, TABLE_BYTES, entries as partition_entries, image_table, nvs, parts_around,
    settings_plan,
};
pub use port::{
    AllowUsbEntry, ESPRESSIF_VID, PortSelector, PortSource, SerialPortInfo, SysfsPortSource,
    UsbFilter, discover_ports, select_port,
};
pub use runner::{
    BRIDGE_BAUD, BoardInfo, CommandOutput, DEFAULT_BAUD, EspflashRunner, FlashOptions,
    FlashOutcome, RecoverOutcome, ResetAfter, ResetBefore, SubprocessRunner, build_read_flash_args,
    check_espflash_version, detect_manual_boot_needed, flash_bin, parse_board_info, probe_board,
    recover_board,
};
