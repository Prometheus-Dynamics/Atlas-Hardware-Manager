//! Wire parser for Orion `files.list` responses (`orion-file-roots`).

use serde::{Deserialize, Serialize};

use crate::error::DataError;

/// One file root advertised by the board (`files.list` with no arguments).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootInfo {
    /// Root name (`roots/<name>/`).
    pub name: String,
    /// `true` for `rw`, `false` for `ro`.
    pub writable: bool,
}

/// Entry kind reported by `files.list`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    /// Regular file.
    File,
    /// Directory.
    Dir,
    /// Symbolic link.
    Link,
    /// Anything else (FIFO, socket, device node).
    Other,
}

/// One entry inside a board directory returned by `files.list`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Wire-escaped entry name (used when constructing child requests and pagination cursors).
    pub wire_name: String,
    /// Human-readable entry name (unescaped UTF-8 when valid, else lossy display form).
    pub name: String,
    /// Kind of filesystem entry.
    pub kind: EntryKind,
    /// Size in bytes (0 for non-files).
    pub size: u64,
    /// Modification time in Unix seconds.
    pub mtime: i64,
    /// True when the board flagged this entry `long` (its full wire path exceeds Orion's limit).
    pub too_long: bool,
}

/// One page returned by `files.list <dir> [<after>]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListPage {
    /// Entries on this page, in the board's sorted wire-name order.
    pub entries: Vec<Entry>,
    /// True when the board ended the page with `more` (ask again with `<after>` = last `wire_name`).
    pub more: bool,
}

/// Parses `files.list` root output (`root rw <name>` / `root ro <name>` per line).
pub fn parse_roots(text: &str) -> Result<Vec<RootInfo>, DataError> {
    let mut roots = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some("root"), Some(mode), Some(name), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(DataError::BadFormat(format!(
                "files.list roots line {}: unexpected `{line}`",
                idx + 1
            )));
        };
        let writable = match mode {
            "rw" => true,
            "ro" => false,
            other => {
                return Err(DataError::BadFormat(format!(
                    "files.list roots line {}: unknown mode `{other}`",
                    idx + 1
                )));
            }
        };
        roots.push(RootInfo {
            name: name.to_owned(),
            writable,
        });
    }
    Ok(roots)
}

/// Parses one page of `files.list <dir> [<after>]` output.
pub fn parse_list_page(text: &str) -> Result<ListPage, DataError> {
    let mut entries = Vec::new();
    let mut more = false;
    let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
    for (idx, &raw) in lines.iter().enumerate() {
        if raw == "more" && idx + 1 == lines.len() {
            more = true;
            break;
        }
        let (too_long, rest) = match raw.strip_prefix("long ") {
            Some(stripped) => (true, stripped),
            None => (false, raw),
        };
        let mut parts = rest.splitn(5, ' ');
        let (Some(kind_word), Some(size_word), Some(mtime_word), Some(wire_name)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(DataError::BadFormat(format!(
                "files.list line {}: expected `<kind> <size> <mtime> <name>`, got `{raw}`",
                idx + 1
            )));
        };
        let kind = match kind_word {
            "file" => EntryKind::File,
            "dir" => EntryKind::Dir,
            "link" => EntryKind::Link,
            "other" => EntryKind::Other,
            other => {
                return Err(DataError::BadFormat(format!(
                    "files.list line {}: unknown entry kind `{other}`",
                    idx + 1
                )));
            }
        };
        let size = size_word.parse::<u64>().map_err(|_| {
            DataError::BadFormat(format!(
                "files.list line {}: invalid size `{size_word}`",
                idx + 1
            ))
        })?;
        let mtime = mtime_word.parse::<i64>().map_err(|_| {
            DataError::BadFormat(format!(
                "files.list line {}: invalid mtime `{mtime_word}`",
                idx + 1
            ))
        })?;
        let unescaped_bytes: Vec<u8> = orion::types::unescape(wire_name).collect();
        let name = match parts.next() {
            Some(shown) => shown.to_owned(),
            None => String::from_utf8_lossy(&unescaped_bytes).into_owned(),
        };
        entries.push(Entry {
            wire_name: wire_name.to_owned(),
            name,
            kind,
            size,
            mtime,
            too_long,
        });
    }
    Ok(ListPage { entries, more })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_roots_and_paginated_entries() {
        let roots = parse_roots("root rw app\nroot rw calibrations\nroot ro logs\n").unwrap();
        assert_eq!(
            roots,
            vec![
                RootInfo {
                    name: "app".into(),
                    writable: true,
                },
                RootInfo {
                    name: "calibrations".into(),
                    writable: true,
                },
                RootInfo {
                    name: "logs".into(),
                    writable: false,
                },
            ]
        );

        let page = parse_list_page(
            "dir 0 1700000000 camera\nfile 42 1700000001 my%20note.txt my note.txt\nlong file 10 1700000002 huge_name\nmore\n",
        )
        .unwrap();
        assert!(page.more);
        assert_eq!(page.entries.len(), 3);
        assert_eq!(page.entries[0].kind, EntryKind::Dir);
        assert_eq!(page.entries[1].wire_name, "my%20note.txt");
        assert_eq!(page.entries[1].name, "my note.txt");
        assert!(page.entries[2].too_long);
    }
}
