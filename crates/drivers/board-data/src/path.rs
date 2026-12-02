//! Root and relative path validation for Orion file roots (`roots/<root>/<path>`).

use std::path::{Component, Path, PathBuf};

use orion::types::Escaped;

use crate::error::DataError;

/// The Orion file-roots namespace prefix.
pub const ROOTS_PREFIX: &str = "roots";

/// Validates a root name against Orion's root naming rule (`1..=32` of `a-z`, `0-9`, `-`, `_`).
pub fn validate_root(root: &str) -> Result<(), DataError> {
    if root.is_empty()
        || root.len() > 32
        || !root
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return Err(DataError::BadPath(format!(
            "`{root}` is not a valid root name (1..=32 of a-z, 0-9, -, _)"
        )));
    }
    Ok(())
}

/// Validates and normalizes a relative path inside a root.
///
/// An empty string or `"/"` means the root directory itself (returns `""`). Any traversal (`..`,
/// `.`), NUL byte, or empty interior segment is refused.
pub fn normalize_rel(rel: &str, allow_empty: bool) -> Result<String, DataError> {
    let trimmed = rel.trim_matches('/');
    if trimmed.is_empty() {
        if allow_empty {
            return Ok(String::new());
        }
        return Err(DataError::BadPath("path must not be empty".to_owned()));
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(DataError::BadPath(format!(
                "`{rel}` contains an invalid path segment `{seg}`"
            )));
        }
        if seg.contains('\0') {
            return Err(DataError::BadPath(format!("`{rel}` contains a NUL byte")));
        }
        parts.push(seg);
    }
    Ok(parts.join("/"))
}

/// Builds the Orion wire path `roots/<root>` or `roots/<root>/<escaped-segments>`.
pub fn wire_path(root: &str, rel: &str, allow_empty: bool) -> Result<String, DataError> {
    validate_root(root)?;
    let clean = normalize_rel(rel, allow_empty)?;
    if clean.is_empty() {
        return Ok(format!("{ROOTS_PREFIX}/{root}"));
    }
    let mut out = format!("{ROOTS_PREFIX}/{root}");
    for seg in clean.split('/') {
        out.push('/');
        out.push_str(&Escaped(seg.as_bytes()).to_string());
    }
    Ok(out)
}

/// Converts a clean relative path (`a/b/c`) into a safe local [`PathBuf`] underneath `base`.
pub fn local_path(base: &Path, root: &str, rel: &str) -> Result<PathBuf, DataError> {
    validate_root(root)?;
    let clean = normalize_rel(rel, true)?;
    let mut path = base.join(root);
    if !clean.is_empty() {
        for seg in clean.split('/') {
            let candidate = Path::new(seg);
            match candidate.components().next() {
                Some(Component::Normal(_)) if candidate.components().count() == 1 => {
                    path.push(seg);
                }
                _ => {
                    return Err(DataError::BadPath(format!(
                        "`{rel}` cannot be mapped to a local path safely"
                    )));
                }
            }
        }
    }
    Ok(path)
}

/// Joins a relative directory (`""` or `"a/b"`) with a single child entry name.
#[must_use]
pub fn join_rel(dir: &str, child: &str) -> String {
    if dir.is_empty() {
        child.to_owned()
    } else {
        format!("{dir}/{child}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_validation_matches_orion_rules() {
        assert!(validate_root("app").is_ok());
        assert!(validate_root("calibrations_2-a").is_ok());
        assert!(validate_root("").is_err());
        assert!(validate_root("App").is_err());
        assert!(validate_root("a/b").is_err());
        assert!(validate_root(&"a".repeat(33)).is_err());
    }

    #[test]
    fn traversal_and_empty_segments_are_refused() {
        assert_eq!(normalize_rel("", true).unwrap(), "");
        assert!(normalize_rel("", false).is_err());
        assert!(normalize_rel("../etc/passwd", false).is_err());
        assert!(normalize_rel("a/../b", false).is_err());
        assert!(normalize_rel("a/./b", false).is_err());
        assert!(normalize_rel("a//b", false).is_err());
        assert_eq!(
            wire_path("app", "dir/my file.toml", false).unwrap(),
            "roots/app/dir/my%20file.toml"
        );
    }
}
