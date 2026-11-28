//! Offline Gaia `gaia.release-merkle-seal` v1 verifier (pure Rust, zero external tools, zero
//! `unsafe`, zero new dependencies).
//!
//! Independently verifies factory release artifacts sealed by Gaia's
//! `gaia.firmware.release-merkle-seal`:
//! - Domain-separated leaf hash: `SHA256(0x00 || logical_name_utf8 || 0x00 || raw_bytes)`
//! - Domain-separated internal node hash: `SHA256(0x01 || left_32b || right_32b)`
//! - Odd-leaf duplication when a tree level has an odd number of nodes
//! - Canonical leaf ordering strictly by `(logical_name, sha256)` with unique names
//! - Fail-closed rejection of symlinks, path traversal, 1-bit artifact flips, tampered proofs,
//!   bad digests, mismatched roots, and forbidden `min` keys inside JSON leaves or the seal.

use std::collections::BTreeSet;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Schema identifier of Gaia's `release-merkle-seal.json`.
pub const RELEASE_MERKLE_SEAL_FORMAT: &str = "gaia.release-merkle-seal";

/// Schema version of [`RELEASE_MERKLE_SEAL_FORMAT`].
pub const RELEASE_MERKLE_SEAL_VERSION: u32 = 1;

/// Schema identifier of Atlas's offline verification summary.
pub const RELEASE_SEAL_VERIFY_FORMAT: &str = "atlas.esp-release-seal-verify";

/// Schema version of [`RELEASE_SEAL_VERIFY_FORMAT`].
pub const RELEASE_SEAL_VERIFY_VERSION: u32 = 1;

/// Domain-separation prefix byte for Merkle tree leaves (`0x00`).
pub const MERKLE_LEAF_DOMAIN: u8 = 0x00;

/// Domain-separation prefix byte for Merkle tree internal nodes (`0x01`).
pub const MERKLE_NODE_DOMAIN: u8 = 0x01;

/// One canonically sorted release artifact leaf and its Merkle inclusion proof inside
/// `release-merkle-seal.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseMerkleLeaf {
    pub leaf_index: usize,
    pub logical_name: String,
    pub byte_len: u64,
    pub sha256: String,
    pub leaf_hash_sha256: String,
    pub merkle_proof: Vec<String>,
}

/// Deterministic Gaia SHA-256 Merkle release seal manifest (`release-merkle-seal.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseMerkleSeal {
    pub format: String,
    pub version: u32,
    pub pass: bool,
    pub verified: bool,
    pub hash_algorithm: String,
    pub leaf_domain_byte: u8,
    pub node_domain_byte: u8,
    pub release_version: String,
    pub git_rev: String,
    pub leaf_count: usize,
    pub tree_depth: usize,
    pub total_bytes: u64,
    pub merkle_root_sha256: String,
    pub leaves: Vec<ReleaseMerkleLeaf>,
}

/// Verified per-leaf summary produced by [`verify_release_merkle_seal`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseSealLeafStatus {
    pub leaf_index: usize,
    pub logical_name: String,
    pub byte_len: u64,
    pub sha256: String,
    pub leaf_hash_sha256: String,
    pub proof_depth: usize,
    pub ok: bool,
}

/// Offline verification result returned by [`verify_release_merkle_seal`] (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseSealVerification {
    pub format: String,
    pub version: u32,
    pub pass: bool,
    pub verified: bool,
    pub all_proofs_verified: bool,
    pub release_version: String,
    pub git_rev: String,
    pub leaf_count: usize,
    pub tree_depth: usize,
    pub total_bytes: u64,
    pub merkle_root_sha256: String,
    pub seal_sha256: String,
    pub leaves: Vec<ReleaseSealLeafStatus>,
}

fn sha256_32(bytes: &[u8]) -> [u8; 32] {
    let digest = Sha256::digest(bytes);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

fn hex_of_32(bytes: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn parse_hex32(label: &str, hex: &str) -> Result<[u8; 32], String> {
    if hex.len() != 64
        || !hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(format!(
            "{label} `{hex}` is not a valid 64-char lowercase SHA-256 hex digest"
        ));
    }
    let mut out = [0u8; 32];
    let bytes = hex.as_bytes();
    for i in 0..32 {
        let hi = hex_nibble(bytes[2 * i])?;
        let lo = hex_nibble(bytes[2 * i + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> Result<u8, String> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(10 + (b - b'a')),
        _ => Err(format!("invalid lowercase hex byte 0x{b:02x}")),
    }
}

fn validate_clean_token(field: &str, raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(format!("`{field}` must not be empty"));
    }
    if s.chars().any(char::is_control) || s.contains('/') || s.contains('\\') || s.contains("..") {
        return Err(format!(
            "`{field}` `{s}` contains forbidden control or path characters"
        ));
    }
    Ok(s.to_owned())
}

fn validate_logical_name(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("logical artifact name must not be empty".into());
    }
    if s.bytes().any(|b| b == 0 || b.is_ascii_control())
        || s.starts_with('/')
        || s.ends_with('/')
        || s.contains('\\')
        || s.split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(format!(
            "logical artifact name `{s}` contains forbidden path or control characters"
        ));
    }
    Ok(s.to_owned())
}

fn reject_forbidden_min_keys(val: &Value, path: &str) -> Result<(), String> {
    match val {
        Value::Object(map) => {
            for (k, v) in map {
                let lower = k.to_ascii_lowercase();
                if lower == "min"
                    || lower == "min_us"
                    || lower == "min_ms"
                    || lower.starts_with("min_")
                    || lower.ends_with("_min_us")
                    || lower.ends_with("_min_ms")
                {
                    let loc = if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    };
                    return Err(format!(
                        "forbidden `min` latency metric key `{loc}` is prohibited"
                    ));
                }
                let child = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                reject_forbidden_min_keys(v, &child)?;
            }
        }
        Value::Array(arr) => {
            for (i, item) in arr.iter().enumerate() {
                reject_forbidden_min_keys(item, &format!("{path}[{i}]"))?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Computes the domain-separated Merkle leaf digest:
/// `SHA256(0x00 || logical_name || 0x00 || raw_bytes)`.
#[must_use]
pub fn merkle_leaf_hash(logical_name: &str, raw_bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update([MERKLE_LEAF_DOMAIN]);
    hasher.update(logical_name.as_bytes());
    hasher.update([0x00]);
    hasher.update(raw_bytes);
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// Computes the domain-separated Merkle internal node digest:
/// `SHA256(0x01 || left || right)`.
#[must_use]
pub fn merkle_node_hash(left: &[u8; 32], right: &[u8; 32]) -> [u8; 32] {
    let mut buf = [0u8; 65];
    buf[0] = MERKLE_NODE_DOMAIN;
    buf[1..33].copy_from_slice(left);
    buf[33..65].copy_from_slice(right);
    sha256_32(&buf)
}

/// Exact number of sibling hashes in a Merkle inclusion proof for `leaf_count` leaves
/// (`ceil(log2(leaf_count))`, `0` when `leaf_count <= 1`).
#[must_use]
pub fn merkle_proof_depth(leaf_count: usize) -> usize {
    if leaf_count <= 1 {
        return 0;
    }
    let mut depth = 0usize;
    let mut width = leaf_count;
    while width > 1 {
        width = width.div_ceil(2);
        depth += 1;
    }
    depth
}

fn compute_merkle_levels(leaf_hashes: &[[u8; 32]]) -> Vec<Vec<[u8; 32]>> {
    let mut levels = Vec::new();
    let mut cur = leaf_hashes.to_vec();
    levels.push(cur.clone());
    while cur.len() > 1 {
        let mut next = Vec::with_capacity(cur.len().div_ceil(2));
        let mut i = 0usize;
        while i < cur.len() {
            let left = cur[i];
            let right = if i + 1 < cur.len() {
                cur[i + 1]
            } else {
                cur[i]
            };
            next.push(merkle_node_hash(&left, &right));
            i += 2;
        }
        levels.push(next.clone());
        cur = next;
    }
    levels
}

/// Verifies one leaf's Merkle inclusion proof against `expected_root`.
pub fn verify_merkle_inclusion_proof(
    leaf_index: usize,
    leaf_count: usize,
    leaf_hash: &[u8; 32],
    merkle_proof: &[String],
    expected_root: &[u8; 32],
) -> Result<(), String> {
    if leaf_count == 0 || leaf_index >= leaf_count {
        return Err(format!(
            "leaf_index {leaf_index} out of bounds for leaf_count {leaf_count}"
        ));
    }
    let expected_depth = merkle_proof_depth(leaf_count);
    if merkle_proof.len() != expected_depth {
        return Err(format!(
            "leaf[{leaf_index}] merkle_proof has {} siblings, expected {expected_depth}",
            merkle_proof.len()
        ));
    }

    let mut cur = *leaf_hash;
    let mut idx = leaf_index;
    for (level, sib_hex) in merkle_proof.iter().enumerate() {
        let sib = parse_hex32(
            &format!("leaf[{leaf_index}].merkle_proof[{level}]"),
            sib_hex,
        )?;
        cur = if idx.is_multiple_of(2) {
            merkle_node_hash(&cur, &sib)
        } else {
            merkle_node_hash(&sib, &cur)
        };
        idx /= 2;
    }

    if &cur != expected_root {
        return Err(format!(
            "leaf[{leaf_index}] Merkle inclusion proof root mismatch: computed {} != expected {}",
            hex_of_32(&cur),
            hex_of_32(expected_root)
        ));
    }
    Ok(())
}

/// Pure-Rust builder for a deterministic domain-separated SHA-256 [`ReleaseMerkleSeal`] over
/// `(logical_name, raw_bytes)` release artifacts (matching Gaia's `gaia.release-merkle-seal` v1).
pub fn build_release_merkle_seal(
    release_version: &str,
    git_rev: &str,
    entries: &[(&str, &[u8])],
) -> Result<ReleaseMerkleSeal, String> {
    let release_version = validate_clean_token("release_version", release_version)?;
    let git_rev = validate_clean_token("git_rev", git_rev)?;
    if entries.is_empty() {
        return Err("at least one release artifact is required to compute a Merkle seal".into());
    }

    struct Prepared {
        logical_name: String,
        byte_len: u64,
        sha256: String,
        leaf_hash: [u8; 32],
    }

    let mut seen = BTreeSet::new();
    let mut prepared = Vec::with_capacity(entries.len());
    for &(raw_name, bytes) in entries {
        let name = validate_logical_name(raw_name)?;
        if !seen.insert(name.clone()) {
            return Err(format!("duplicate logical artifact name `{name}`"));
        }
        if name.ends_with(".json") {
            let val: Value = serde_json::from_slice(bytes)
                .map_err(|e| format!("parsing JSON artifact `{name}`: {e}"))?;
            reject_forbidden_min_keys(&val, &name)?;
        }
        let sha256 = hex_of_32(&sha256_32(bytes));
        let leaf_hash = merkle_leaf_hash(&name, bytes);
        prepared.push(Prepared {
            logical_name: name,
            byte_len: bytes.len() as u64,
            sha256,
            leaf_hash,
        });
    }

    prepared.sort_by(|a, b| {
        a.logical_name
            .cmp(&b.logical_name)
            .then_with(|| a.sha256.cmp(&b.sha256))
    });

    let leaf_hashes: Vec<[u8; 32]> = prepared.iter().map(|p| p.leaf_hash).collect();
    let levels = compute_merkle_levels(&leaf_hashes);
    let root = levels
        .last()
        .and_then(|top| top.first())
        .copied()
        .ok_or_else(|| "empty Merkle tree".to_owned())?;
    let tree_depth = merkle_proof_depth(prepared.len());

    let mut leaves = Vec::with_capacity(prepared.len());
    let mut total_bytes = 0u64;
    for (leaf_index, item) in prepared.iter().enumerate() {
        total_bytes = total_bytes.saturating_add(item.byte_len);
        let mut proof = Vec::with_capacity(tree_depth);
        let mut idx = leaf_index;
        for level in &levels[..tree_depth] {
            let sib_idx = if idx.is_multiple_of(2) {
                (idx + 1).min(level.len() - 1)
            } else {
                idx - 1
            };
            proof.push(hex_of_32(&level[sib_idx]));
            idx /= 2;
        }
        leaves.push(ReleaseMerkleLeaf {
            leaf_index,
            logical_name: item.logical_name.clone(),
            byte_len: item.byte_len,
            sha256: item.sha256.clone(),
            leaf_hash_sha256: hex_of_32(&item.leaf_hash),
            merkle_proof: proof,
        });
    }

    Ok(ReleaseMerkleSeal {
        format: RELEASE_MERKLE_SEAL_FORMAT.into(),
        version: RELEASE_MERKLE_SEAL_VERSION,
        pass: true,
        verified: true,
        hash_algorithm: "sha256".into(),
        leaf_domain_byte: MERKLE_LEAF_DOMAIN,
        node_domain_byte: MERKLE_NODE_DOMAIN,
        release_version,
        git_rev,
        leaf_count: leaves.len(),
        tree_depth,
        total_bytes,
        merkle_root_sha256: hex_of_32(&root),
        leaves,
    })
}

fn check_no_traversal_or_symlink(path: &Path, label: &str) -> Result<(), String> {
    if path.as_os_str().is_empty() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(format!("refusing unsafe {label} path `{}`", path.display()));
    }
    let meta = std::fs::symlink_metadata(path)
        .map_err(|err| format!("stat {label} `{}`: {err}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("refusing symlink {label} `{}`", path.display()));
    }
    Ok(())
}

/// Offline fail-closed verifier for a Gaia `gaia.release-merkle-seal` v1 release bundle.
///
/// Recomputes every artifact's SHA-256, domain-separated leaf hash, per-leaf Merkle inclusion
/// proof, and full canonical binary Merkle tree root inside `bundle_dir`, rejecting symlinks,
/// path traversal, 1-bit flips, tampered proofs, bad digests, mismatched roots, and forbidden
/// `min` keys.
pub fn verify_release_merkle_seal(
    seal_path: &Path,
    bundle_dir: &Path,
    expected_root: Option<&str>,
) -> Result<ReleaseSealVerification, String> {
    check_no_traversal_or_symlink(seal_path, "seal")?;
    check_no_traversal_or_symlink(bundle_dir, "bundle_dir")?;
    if !bundle_dir.is_dir() {
        return Err(format!(
            "bundle_dir `{}` is not a directory",
            bundle_dir.display()
        ));
    }

    let seal_bytes = std::fs::read(seal_path)
        .map_err(|err| format!("reading seal `{}`: {err}", seal_path.display()))?;
    let seal_sha256 = hex_of_32(&sha256_32(&seal_bytes));

    let seal_val: Value = serde_json::from_slice(&seal_bytes)
        .map_err(|err| format!("parsing seal JSON `{}`: {err}", seal_path.display()))?;
    reject_forbidden_min_keys(&seal_val, "seal")?;

    let seal: ReleaseMerkleSeal = serde_json::from_value(seal_val)
        .map_err(|err| format!("decoding release-merkle-seal schema: {err}"))?;

    if seal.format != RELEASE_MERKLE_SEAL_FORMAT {
        return Err(format!(
            "unexpected seal format {:?}, expected {:?}",
            seal.format, RELEASE_MERKLE_SEAL_FORMAT
        ));
    }
    if seal.version != RELEASE_MERKLE_SEAL_VERSION {
        return Err(format!(
            "unsupported seal version {}, expected {}",
            seal.version, RELEASE_MERKLE_SEAL_VERSION
        ));
    }
    if !seal.pass || !seal.verified {
        return Err("seal manifest is not marked pass=true and verified=true".into());
    }
    if seal.hash_algorithm != "sha256" {
        return Err(format!(
            "unsupported hash_algorithm {:?}, expected \"sha256\"",
            seal.hash_algorithm
        ));
    }
    if seal.leaf_domain_byte != MERKLE_LEAF_DOMAIN || seal.node_domain_byte != MERKLE_NODE_DOMAIN {
        return Err(format!(
            "unexpected Merkle domain bytes ({:#04x}, {:#04x}), expected (0x00, 0x01)",
            seal.leaf_domain_byte, seal.node_domain_byte
        ));
    }
    let release_version = validate_clean_token("release_version", &seal.release_version)?;
    let git_rev = validate_clean_token("git_rev", &seal.git_rev)?;

    if seal.leaves.is_empty() {
        return Err("seal manifest contains zero leaves".into());
    }
    if seal.leaves.len() != seal.leaf_count {
        return Err(format!(
            "seal leaf_count {} does not match leaves.len() {}",
            seal.leaf_count,
            seal.leaves.len()
        ));
    }
    let expected_depth = merkle_proof_depth(seal.leaf_count);
    if seal.tree_depth != expected_depth {
        return Err(format!(
            "seal tree_depth {} does not match expected depth {expected_depth} for {} leaves",
            seal.tree_depth, seal.leaf_count
        ));
    }

    let seal_root = parse_hex32("merkle_root_sha256", &seal.merkle_root_sha256)?;
    if let Some(raw_expected) = expected_root {
        let exp = parse_hex32("expected_root", raw_expected.trim())?;
        if exp != seal_root {
            return Err(format!(
                "merkle_root_sha256 mismatch: seal has {}, expected {}",
                seal.merkle_root_sha256,
                raw_expected.trim()
            ));
        }
    }

    let mut seen_names = BTreeSet::new();
    let mut prev_order: Option<(&str, &str)> = None;
    let mut recomputed_leaf_hashes = Vec::with_capacity(seal.leaves.len());
    let mut verified_leaves = Vec::with_capacity(seal.leaves.len());
    let mut sum_bytes = 0u64;

    for (idx, leaf) in seal.leaves.iter().enumerate() {
        if leaf.leaf_index != idx {
            return Err(format!(
                "leaf[{idx}] has non-sequential leaf_index {}",
                leaf.leaf_index
            ));
        }
        let clean_name = validate_logical_name(&leaf.logical_name)?;
        if clean_name != leaf.logical_name {
            return Err(format!(
                "leaf[{idx}] logical_name {:?} has leading/trailing whitespace",
                leaf.logical_name
            ));
        }
        if !seen_names.insert(clean_name.clone()) {
            return Err(format!("duplicate logical_name `{clean_name}` in seal"));
        }
        let _ = parse_hex32(&format!("leaf[{idx}].sha256"), &leaf.sha256)?;
        let declared_leaf_hash = parse_hex32(
            &format!("leaf[{idx}].leaf_hash_sha256"),
            &leaf.leaf_hash_sha256,
        )?;
        if let Some((prev_name, prev_sha)) = prev_order
            && (prev_name, prev_sha) >= (leaf.logical_name.as_str(), leaf.sha256.as_str())
        {
            return Err(format!(
                "leaves are not canonically sorted: `{prev_name}` precedes `{}`",
                leaf.logical_name
            ));
        }
        prev_order = Some((leaf.logical_name.as_str(), leaf.sha256.as_str()));

        // Walk each path segment from bundle_dir checking that NO segment is a symlink.
        let mut cursor = bundle_dir.to_path_buf();
        for seg in clean_name.split('/') {
            cursor.push(seg);
            let meta = std::fs::symlink_metadata(&cursor)
                .map_err(|err| format!("missing or unreadable artifact `{clean_name}`: {err}"))?;
            if meta.file_type().is_symlink() {
                return Err(format!("refusing symlink in artifact path `{clean_name}`"));
            }
        }
        if !cursor.is_file() {
            return Err(format!("artifact `{clean_name}` is not a regular file"));
        }

        let raw = std::fs::read(&cursor)
            .map_err(|err| format!("reading artifact `{clean_name}`: {err}"))?;
        if raw.len() as u64 != leaf.byte_len {
            return Err(format!(
                "artifact `{clean_name}` byte_len mismatch: disk has {}, seal has {}",
                raw.len(),
                leaf.byte_len
            ));
        }
        let actual_sha = hex_of_32(&sha256_32(&raw));
        if actual_sha != leaf.sha256 {
            return Err(format!(
                "artifact `{clean_name}` SHA-256 mismatch: disk has {actual_sha}, seal has {}",
                leaf.sha256
            ));
        }
        if clean_name.ends_with(".json") {
            let val: Value = serde_json::from_slice(&raw)
                .map_err(|err| format!("parsing JSON artifact `{clean_name}`: {err}"))?;
            reject_forbidden_min_keys(&val, &clean_name)?;
        }

        let actual_leaf_hash = merkle_leaf_hash(&clean_name, &raw);
        if actual_leaf_hash != declared_leaf_hash {
            return Err(format!(
                "artifact `{clean_name}` domain-separated leaf hash mismatch: computed {}, seal has {}",
                hex_of_32(&actual_leaf_hash),
                leaf.leaf_hash_sha256
            ));
        }
        verify_merkle_inclusion_proof(
            idx,
            seal.leaf_count,
            &actual_leaf_hash,
            &leaf.merkle_proof,
            &seal_root,
        )?;

        sum_bytes = sum_bytes.saturating_add(leaf.byte_len);
        recomputed_leaf_hashes.push(actual_leaf_hash);
        verified_leaves.push(ReleaseSealLeafStatus {
            leaf_index: idx,
            logical_name: clean_name,
            byte_len: leaf.byte_len,
            sha256: actual_sha,
            leaf_hash_sha256: hex_of_32(&actual_leaf_hash),
            proof_depth: leaf.merkle_proof.len(),
            ok: true,
        });
    }

    if sum_bytes != seal.total_bytes {
        return Err(format!(
            "seal total_bytes mismatch: sum of leaves is {sum_bytes}, seal has {}",
            seal.total_bytes
        ));
    }

    let levels = compute_merkle_levels(&recomputed_leaf_hashes);
    let computed_root = levels
        .last()
        .and_then(|top| top.first())
        .copied()
        .ok_or_else(|| "failed to compute Merkle root".to_owned())?;
    if computed_root != seal_root {
        return Err(format!(
            "full Merkle tree root mismatch: computed {}, seal has {}",
            hex_of_32(&computed_root),
            seal.merkle_root_sha256
        ));
    }

    Ok(ReleaseSealVerification {
        format: RELEASE_SEAL_VERIFY_FORMAT.into(),
        version: RELEASE_SEAL_VERIFY_VERSION,
        pass: true,
        verified: true,
        all_proofs_verified: true,
        release_version,
        git_rev,
        leaf_count: verified_leaves.len(),
        tree_depth: expected_depth,
        total_bytes: sum_bytes,
        merkle_root_sha256: seal.merkle_root_sha256,
        seal_sha256,
        leaves: verified_leaves,
    })
}

/// Renders a crisp leaf-by-leaf verification table + Merkle root summary (strictly omitting `min`).
#[must_use]
pub fn render_release_seal_table(v: &ReleaseSealVerification) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let verdict = if v.pass && v.verified { "PASS" } else { "FAIL" };
    let _ = writeln!(
        out,
        "release-verify: {verdict} (version={} rev={} leaves={} depth={} bytes={})",
        v.release_version, v.git_rev, v.leaf_count, v.tree_depth, v.total_bytes
    );
    let _ = writeln!(out, "merkle_root_sha256: {}", v.merkle_root_sha256);
    let _ = writeln!(out, "seal_sha256:        {}", v.seal_sha256);
    let _ = writeln!(out, "| Idx | Artifact | Bytes | SHA-256 | Proof | Status |");
    let _ = writeln!(out, "|---:|---|---:|---|---:|---|");
    for leaf in &v.leaves {
        let short_sha = &leaf.sha256[..16.min(leaf.sha256.len())];
        let st = if leaf.ok { "OK" } else { "FAIL" };
        let _ = writeln!(
            out,
            "| {} | `{}` | {} | `{short_sha}…` | {} | {st} |",
            leaf.leaf_index, leaf.logical_name, leaf.byte_len, leaf.proof_depth
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_bundle(
        dir: &Path,
        files: &[(&str, &[u8])],
    ) -> (std::path::PathBuf, ReleaseMerkleSeal) {
        for &(name, data) in files {
            let p = dir.join(name);
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(&p, data).unwrap();
        }
        let seal = build_release_merkle_seal("2026.1.0", "2e3e9e6a", files).unwrap();
        let seal_path = dir.join("release-merkle-seal.json");
        std::fs::write(&seal_path, serde_json::to_string_pretty(&seal).unwrap()).unwrap();
        (seal_path, seal)
    }

    #[test]
    fn verifies_odd_leaf_merkle_bundle_and_rejects_tamper_symlink_and_min_keys() {
        let dir = tempfile::tempdir().unwrap();
        let manifest_json = br#"{"format":"gaia.flash-manifest","version":1,"det_max_us":15000}"#;
        let files: Vec<(&str, &[u8])> = vec![
            ("fleet-manifest.json", manifest_json),
            ("flash-image.bin", &[0xAAu8; 256]),
            ("calib.dmca.bin", &[0x55u8; 128]),
        ];
        let (seal_path, seal) = write_bundle(dir.path(), &files);
        assert_eq!(seal.leaf_count, 3);
        assert_eq!(seal.tree_depth, 2);

        // 1. Valid verification with exact expected_root passes.
        let v = verify_release_merkle_seal(&seal_path, dir.path(), Some(&seal.merkle_root_sha256))
            .unwrap();
        assert!(v.pass && v.verified && v.all_proofs_verified);
        assert_eq!(v.leaf_count, 3);
        let raw = serde_json::to_string(&v).unwrap();
        assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));
        let tbl = render_release_seal_table(&v);
        assert!(tbl.contains("release-verify: PASS"));
        assert!(tbl.contains(&seal.merkle_root_sha256));
        assert!(!tbl.contains("| MIN |"));

        // 2. Wrong expected_root fails closed.
        let wrong_root = "0".repeat(64);
        assert!(verify_release_merkle_seal(&seal_path, dir.path(), Some(&wrong_root)).is_err());

        // 3. 1-bit flip in flash-image.bin fails closed.
        let mut flipped = std::fs::read(dir.path().join("flash-image.bin")).unwrap();
        flipped[42] ^= 0x01;
        std::fs::write(dir.path().join("flash-image.bin"), &flipped).unwrap();
        assert!(verify_release_merkle_seal(&seal_path, dir.path(), None).is_err());
        flipped[42] ^= 0x01;
        std::fs::write(dir.path().join("flash-image.bin"), &flipped).unwrap();
        assert!(verify_release_merkle_seal(&seal_path, dir.path(), None).is_ok());

        // 4. Tampered Merkle proof sibling fails closed.
        let mut tampered_seal = seal.clone();
        tampered_seal.leaves[0].merkle_proof[0] = "f".repeat(64);
        let bad_seal_path = dir.path().join("bad-proof.json");
        std::fs::write(
            &bad_seal_path,
            serde_json::to_string_pretty(&tampered_seal).unwrap(),
        )
        .unwrap();
        assert!(verify_release_merkle_seal(&bad_seal_path, dir.path(), None).is_err());

        // 5. Missing leaf artifact fails closed.
        std::fs::remove_file(dir.path().join("calib.dmca.bin")).unwrap();
        assert!(verify_release_merkle_seal(&seal_path, dir.path(), None).is_err());

        // 6. Forbidden `min` key inside a JSON leaf fails closed.
        let dir_min = tempfile::tempdir().unwrap();
        let bad_json = br#"{"det_min_us":1000}"#;
        assert!(
            build_release_merkle_seal("2026.1.0", "deadbeef", &[("bad.json", bad_json)]).is_err()
        );

        // Even if an externally built seal contains a JSON leaf with `min`, verifier rejects it.
        std::fs::write(dir_min.path().join("bad.json"), bad_json).unwrap();
        let leaf_h = merkle_leaf_hash("bad.json", bad_json);
        let forged = ReleaseMerkleSeal {
            format: RELEASE_MERKLE_SEAL_FORMAT.into(),
            version: RELEASE_MERKLE_SEAL_VERSION,
            pass: true,
            verified: true,
            hash_algorithm: "sha256".into(),
            leaf_domain_byte: MERKLE_LEAF_DOMAIN,
            node_domain_byte: MERKLE_NODE_DOMAIN,
            release_version: "2026.1.0".into(),
            git_rev: "deadbeef".into(),
            leaf_count: 1,
            tree_depth: 0,
            total_bytes: bad_json.len() as u64,
            merkle_root_sha256: hex_of_32(&leaf_h),
            leaves: vec![ReleaseMerkleLeaf {
                leaf_index: 0,
                logical_name: "bad.json".into(),
                byte_len: bad_json.len() as u64,
                sha256: hex_of_32(&sha256_32(bad_json)),
                leaf_hash_sha256: hex_of_32(&leaf_h),
                merkle_proof: Vec::new(),
            }],
        };
        let forged_path = dir_min.path().join("release-merkle-seal.json");
        std::fs::write(&forged_path, serde_json::to_string_pretty(&forged).unwrap()).unwrap();
        assert!(verify_release_merkle_seal(&forged_path, dir_min.path(), None).is_err());

        // 7. Path traversal & symlink refusal.
        assert!(verify_release_merkle_seal(Path::new("../escape.json"), dir.path(), None).is_err());
        #[cfg(unix)]
        {
            let sym_dir = tempfile::tempdir().unwrap();
            let real = sym_dir.path().join("real.bin");
            std::fs::write(&real, b"hello").unwrap();
            let link = sym_dir.path().join("link.bin");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            let sym_seal =
                build_release_merkle_seal("2026.1.0", "abcd1234", &[("link.bin", b"hello")])
                    .unwrap();
            let sym_seal_path = sym_dir.path().join("seal.json");
            std::fs::write(
                &sym_seal_path,
                serde_json::to_string_pretty(&sym_seal).unwrap(),
            )
            .unwrap();
            assert!(verify_release_merkle_seal(&sym_seal_path, sym_dir.path(), None).is_err());
        }
    }
}
