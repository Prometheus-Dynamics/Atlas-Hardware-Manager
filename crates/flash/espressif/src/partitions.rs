//! The ESP-IDF partition table: where a board keeps its settings (`nvs`), so a USB flash of a merged image can leave
//! them be.
//!
//! The table sits at [`PARTITION_TABLE_OFFSET`] (`0x8000`), [`TABLE_BYTES`] long: 32-byte entries, each the magic
//! `0xAA 0x50`, a type, a subtype, the partition's offset and size (little-endian `u32`), a 16-byte label and flags.
//! It ends at the MD5 entry (`0xEB 0xEB`) or erased flash (`0xFF 0xFF`). A data partition (type `0x01`) of subtype
//! `0x02` is the NVS store, where an ESP firmware keeps its settings.
//!
//! A merged image is written from `0x0` and so covers the board's nvs too, with erased bytes: written whole, every
//! USB flash wiped the board's settings (2026-12-06, five boards on the bench). [`settings_plan`] says what to write instead.

use crate::image_check::PARTITION_TABLE_OFFSET;

/// The bytes the partition table may take (ESP-IDF's `ESP_PARTITION_TABLE_MAX_LEN`).
pub const TABLE_BYTES: usize = 0xC00;
const ENTRY: usize = 32;
const MAGIC: [u8; 2] = [0xAA, 0x50];
const DATA: u8 = 0x01;
const NVS: u8 = 0x02;

/// A partition: its offset and size in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub offset: u32,
    pub size: u32,
}

impl Span {
    /// The first byte past the partition.
    #[must_use]
    pub const fn end(self) -> u32 {
        self.offset.saturating_add(self.size)
    }
}

impl std::fmt::Display for Span {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "0x{:x}+0x{:x}", self.offset, self.size)
    }
}

/// The table's entries read from `table` (its bytes from `0x8000`): `(type, subtype, span)` each. `None` when the
/// first entry is not one (no table: erased or another layout).
#[must_use]
pub fn entries(table: &[u8]) -> Option<Vec<(u8, u8, Span)>> {
    let mut out = Vec::new();
    for entry in table
        .as_chunks::<ENTRY>()
        .0
        .iter()
        .take(TABLE_BYTES / ENTRY)
    {
        if entry[..2] != MAGIC {
            break;
        }
        let word = |at: usize| {
            u32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]])
        };
        out.push((
            entry[2],
            entry[3],
            Span {
                offset: word(4),
                size: word(8),
            },
        ));
    }
    (!out.is_empty()).then_some(out)
}

/// The NVS partition in `table`, when the table has exactly one.
#[must_use]
pub fn nvs(table: &[u8]) -> Option<Span> {
    let mut found = entries(table)?
        .into_iter()
        .filter(|(kind, sub, _)| *kind == DATA && *sub == NVS);
    let first = found.next()?.2;
    found.next().is_none().then_some(first)
}

/// The table inside a merged image (bytes from `0x0`).
#[must_use]
pub fn image_table(image: &[u8]) -> &[u8] {
    let end = image.len().min(PARTITION_TABLE_OFFSET + TABLE_BYTES);
    image.get(PARTITION_TABLE_OFFSET..end).unwrap_or(&[])
}

/// What a USB flash of a merged image does to the board's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsPlan {
    /// The image is written in parts around `nvs`, which is not touched: the board's settings stay.
    Keep { nvs: Span },
    /// The image is written whole, so its erased bytes go over the board's settings; the reason says why.
    Erase { why: String },
}

impl SettingsPlan {
    /// The plan said in a sentence, for the flash's result.
    #[must_use]
    pub fn said(&self) -> String {
        match self {
            Self::Keep { nvs } => format!("settings kept: the board's nvs ({nvs}) was not written"),
            Self::Erase { why } => format!("settings erased: {why}"),
        }
    }
}

/// The plan for writing `image` (from `0x0`) over a board whose own table is `board` (its bytes from `0x8000`, `None`
/// when they could not be read). The settings stay only when both tables name the same one nvs partition and the
/// image reaches past it; anything else is written whole (the image's table may place other data where the board's
/// nvs was, and a board with no table has no settings to keep).
#[must_use]
pub fn settings_plan(image: &[u8], board: Option<&[u8]>) -> SettingsPlan {
    let Some(mine) = nvs(image_table(image)) else {
        return SettingsPlan::Erase {
            why: "the image's partition table names no single nvs partition".to_owned(),
        };
    };
    let Some(board) = board else {
        return SettingsPlan::Erase {
            why: "the board's partition table could not be read".to_owned(),
        };
    };
    let Some(theirs) = nvs(board) else {
        return SettingsPlan::Erase {
            why: "the board has no partition table with one nvs partition".to_owned(),
        };
    };
    if theirs != mine {
        return SettingsPlan::Erase {
            why: format!(
                "the board's nvs ({theirs}) is not the image's ({mine}): the new table moves it"
            ),
        };
    }
    if mine.size == 0 || mine.offset.checked_add(mine.size).is_none() {
        return SettingsPlan::Erase {
            why: format!("the image's nvs ({mine}) has an invalid span"),
        };
    }
    if mine.offset % 0x1000 != 0 || mine.size % 0x1000 != 0 {
        return SettingsPlan::Erase {
            why: format!("the image's nvs ({mine}) is not 4 KiB sector-aligned"),
        };
    }
    if (mine.offset as usize) <= PARTITION_TABLE_OFFSET + TABLE_BYTES
        || image.len() <= mine.offset as usize
    {
        return SettingsPlan::Erase {
            why: format!("the image's nvs ({mine}) is not past its table and inside the image"),
        };
    }
    SettingsPlan::Keep { nvs: mine }
}

/// The parts of `image` to write for `nvs` kept: `(offset, bytes)`, the bytes before it and those after it (none
/// after when the image ends inside it).
#[must_use]
pub fn parts_around(image: &[u8], nvs: Span) -> Vec<(u32, &[u8])> {
    let start = (nvs.offset as usize).min(image.len());
    let end = (nvs.end() as usize).min(image.len());
    let mut parts = vec![(0, &image[..start])];
    if end < image.len() {
        parts.push((nvs.end(), &image[end..]));
    }
    parts
}

#[cfg(test)]
pub(crate) fn table(rows: &[(u8, u8, u32, u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (kind, sub, offset, size) in rows {
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&[*kind, *sub]);
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&[0; 20]);
    }
    out.resize(TABLE_BYTES, 0xFF);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An A/B table (nvs, otadata, two app slots) as its bootloader prints it.
    pub(crate) fn ab() -> Vec<u8> {
        table(&[
            (1, 2, 0x9000, 0x6000),
            (1, 0, 0xf000, 0x2000),
            (0, 0x10, 0x20000, 0x1e0000),
            (0, 0x11, 0x200000, 0x1e0000),
        ])
    }

    fn image(table: &[u8], len: usize) -> Vec<u8> {
        let mut out = vec![0xFF; len];
        out[PARTITION_TABLE_OFFSET..PARTITION_TABLE_OFFSET + TABLE_BYTES].copy_from_slice(table);
        out
    }

    #[test]
    fn reads_the_ab_table() {
        assert_eq!(
            nvs(&ab()),
            Some(Span {
                offset: 0x9000,
                size: 0x6000
            })
        );
        assert_eq!(entries(&ab()).map(|e| e.len()), Some(4));
        assert_eq!(nvs(&[0xFF; TABLE_BYTES]), None);
    }

    #[test]
    fn same_nvs_is_kept_and_the_parts_skip_only_it() {
        let img = image(&ab(), 0x30000);
        let plan = settings_plan(&img, Some(&ab()));
        assert_eq!(
            plan,
            SettingsPlan::Keep {
                nvs: Span {
                    offset: 0x9000,
                    size: 0x6000
                }
            }
        );
        let parts = parts_around(
            &img,
            Span {
                offset: 0x9000,
                size: 0x6000,
            },
        );
        assert_eq!(
            parts
                .iter()
                .map(|(at, b)| (*at, b.len()))
                .collect::<Vec<_>>(),
            [(0, 0x9000), (0xf000, 0x21000)]
        );
    }

    #[test]
    fn a_moved_nvs_or_no_board_table_is_erased_and_says_why() {
        let img = image(&ab(), 0x30000);
        let other = table(&[(1, 2, 0x9000, 0x5000), (0, 0x10, 0x10000, 0x100000)]);
        match settings_plan(&img, Some(&other)) {
            SettingsPlan::Erase { why } => assert!(
                why.contains("0x9000+0x5000") && why.contains("0x9000+0x6000"),
                "{why}"
            ),
            keep => panic!("{keep:?}"),
        }
        assert!(matches!(
            settings_plan(&img, Some(&[0xFF; TABLE_BYTES])),
            SettingsPlan::Erase { .. }
        ));
        assert!(matches!(
            settings_plan(&img, None),
            SettingsPlan::Erase { .. }
        ));
    }

    #[test]
    fn unaligned_or_empty_nvs_is_erased_safely() {
        let unaligned = table(&[(1, 2, 0x9100, 0x6000), (0, 0x10, 0x20000, 0x10000)]);
        let img = image(&unaligned, 0x30000);
        match settings_plan(&img, Some(&unaligned)) {
            SettingsPlan::Erase { why } => assert!(why.contains("sector-aligned"), "{why}"),
            keep => panic!("{keep:?}"),
        }
        let empty = table(&[(1, 2, 0x9000, 0), (0, 0x10, 0x20000, 0x10000)]);
        let img = image(&empty, 0x30000);
        assert!(matches!(
            settings_plan(&img, Some(&empty)),
            SettingsPlan::Erase { .. }
        ));
    }
}
