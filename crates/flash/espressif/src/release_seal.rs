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

/// Schema identifier for [`ReleasePreflightReport`].
pub const RELEASE_PREFLIGHT_FORMAT: &str = "atlas.esp-release-preflight";
/// Schema version for [`ReleasePreflightReport`].
pub const RELEASE_PREFLIGHT_VERSION: u32 = 1;

/// 4-byte magic prefix for `DMBH` v1 A/B boot-health blobs (`boot.dmbh.bin`).
pub const DMBH_BLOB_MAGIC: [u8; 4] = *b"DMBH";
/// Wire version for `DMBH` v1 blobs.
pub const DMBH_BLOB_VERSION: u16 = 1;
/// Payload byte length covered by the trailing Castagnoli CRC-32C (`0..60`).
pub const DMBH_BLOB_PAYLOAD_LEN: usize = 60;
/// Exact fixed binary size of a `DMBH` v1 boot-health blob (`64 B` LE).
pub const DMBH_BLOB_LEN: usize = 64;

/// 4-byte magic prefix for `GSPD` v1 sector delta patches (`ota-delta.gspd`).
pub const GSPD_PATCH_MAGIC: [u8; 4] = *b"GSPD";
/// Wire version for `GSPD` v1 delta patches.
pub const GSPD_PATCH_VERSION: u32 = 1;
/// Exact fixed binary header size of a `GSPD` v1 delta patch (`128 B` LE).
pub const GSPD_PATCH_HEADER_LEN: usize = 128;

/// Validated `128 B` `DMCA` v1 camera calibration artifact summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DmcaPreflightInfo {
    pub artifact: String,
    pub width: u16,
    pub height: u16,
    pub fx: f64,
    pub fy: f64,
    pub cx: f64,
    pub cy: f64,
    pub hfov_deg: f64,
    pub crc32c: String,
}

/// Validated `64 B` `DMBH` v1 A/B boot-health artifact summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmbhPreflightInfo {
    pub artifact: String,
    pub seq: u32,
    pub active_slot: String,
    pub state: String,
    pub boot_attempts: u8,
    pub max_boot_attempts: u8,
    pub last_reset_reason: String,
    pub rollback_count: u32,
    pub confirmed_image_crc32c: String,
    pub pending_image_crc32c: String,
    pub stable_frames_required: u32,
    pub blob_crc32c: String,
}

/// Validated `GSPD` v1 OTA sector delta patch artifact summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GspdPreflightInfo {
    pub artifact: String,
    pub wire_version: u32,
    pub sector_size: u32,
    pub total_sectors: u32,
    pub base_size_bytes: u64,
    pub target_size_bytes: u64,
    pub base_sha256: String,
    pub target_sha256: String,
    pub base_crc32c: String,
    pub target_crc32c: String,
    pub modified_sectors: u32,
    pub unchanged_sectors: u32,
    pub erased_sectors: u32,
    pub header_crc32c: String,
    pub payload_crc32c: String,
    pub patch_size_bytes: u64,
}

/// Combined verified pre-flash release bundle preflight report (strictly omitting `min`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReleasePreflightReport {
    pub format: String,
    pub version: u32,
    pub pass: bool,
    pub verified: bool,
    pub seal: ReleaseSealVerification,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dmca: Option<DmcaPreflightInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dmbh: Option<DmbhPreflightInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gspd: Option<GspdPreflightInfo>,
}

/// The pinhole intrinsics a sealed bundle's `calib.dmca.bin` carries (`DMCA` v1, 128 bytes, little-endian,
/// a CRC-32C at the end). The preflight reads it to show what a release would calibrate a board to. Moved here
/// from the deleted `ui_net` module, the only reader left.
#[derive(Clone, Debug, PartialEq)]
pub struct DmcaCalibration {
    pub width: u16,
    pub height: u16,
    pub fx: f64,
    pub fy: f64,
    pub cx: f64,
    pub cy: f64,
}

const DMCA_LEN: usize = 128;
const DMCA_MAGIC: [u8; 4] = *b"DMCA";
const DMCA_VERSION: u16 = 1;
/// The frame sizes and intrinsics a calibration may have, in pixels.
const DMCA_DIM: std::ops::RangeInclusive<u16> = 16..=16_384;

/// Parses and checks a `DMCA` v1 blob: length, not erased, CRC-32C, magic, version, source code, sizes in
/// [`DMCA_DIM`], intrinsics finite, positive and within the largest size, the principal point in the frame.
fn parse_dmca(bytes: &[u8]) -> Result<DmcaCalibration, String> {
    if bytes.len() != DMCA_LEN {
        return Err(format!(
            "invalid DMCA calibration blob length {} (expected {DMCA_LEN} bytes)",
            bytes.len()
        ));
    }
    if bytes.iter().all(|&b| b == 0xFF) || bytes.iter().all(|&b| b == 0x00) {
        return Err("DMCA calibration blob is erased (all 0xFF or 0x00)".into());
    }
    let expected_crc = crate::manifest::crc32c(&bytes[..DMCA_LEN - 4]);
    let actual_crc = u32::from_le_bytes([bytes[124], bytes[125], bytes[126], bytes[127]]);
    if expected_crc != actual_crc {
        return Err(format!(
            "DMCA calibration blob CRC-32C mismatch: expected 0x{expected_crc:08x}, got 0x{actual_crc:08x}"
        ));
    }
    if bytes[0..4] != DMCA_MAGIC {
        return Err(format!(
            "invalid DMCA calibration magic {:?} (expected {DMCA_MAGIC:?})",
            &bytes[0..4]
        ));
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version != DMCA_VERSION {
        return Err(format!(
            "unsupported DMCA calibration version {version} (expected {DMCA_VERSION})"
        ));
    }
    if bytes[6] > 3 {
        return Err(format!(
            "invalid DMCA calibration source code {} (expected 0..=3)",
            bytes[6]
        ));
    }
    let f32_at = |at: usize| {
        f64::from(f32::from_le_bytes([
            bytes[at],
            bytes[at + 1],
            bytes[at + 2],
            bytes[at + 3],
        ]))
    };
    let calib = DmcaCalibration {
        width: u16::from_le_bytes([bytes[12], bytes[13]]),
        height: u16::from_le_bytes([bytes[14], bytes[15]]),
        fx: f32_at(16),
        fy: f32_at(20),
        cx: f32_at(24),
        cy: f32_at(28),
    };
    for (name, size) in [("width", calib.width), ("height", calib.height)] {
        if !DMCA_DIM.contains(&size) {
            return Err(format!(
                "invalid calibration {name} {size} (expected {}..={})",
                DMCA_DIM.start(),
                DMCA_DIM.end()
            ));
        }
    }
    let max_f = f64::from(*DMCA_DIM.end());
    for (name, val) in [
        ("fx", calib.fx),
        ("fy", calib.fy),
        ("cx", calib.cx),
        ("cy", calib.cy),
    ] {
        if !val.is_finite() || val <= 0.0 || val > max_f {
            return Err(format!(
                "invalid calibration {name}={val} (expected finite value in (0.0, {max_f}])"
            ));
        }
    }
    if calib.cx > f64::from(calib.width) || calib.cy > f64::from(calib.height) {
        return Err(format!(
            "DMCA principal point ({:.1}, {:.1}) out of bounds for {}x{}",
            calib.cx, calib.cy, calib.width, calib.height
        ));
    }
    Ok(calib)
}

/// A `DMCA` v1 blob of `calib`, for the tests' sealed bundles (here and the app's `esp.release_preflight`).
///
/// # Errors
///
/// When `calib` would not parse back.
pub fn encode_dmca(calib: &DmcaCalibration) -> Result<[u8; DMCA_LEN], String> {
    let mut out = [0u8; DMCA_LEN];
    out[0..4].copy_from_slice(&DMCA_MAGIC);
    out[4..6].copy_from_slice(&DMCA_VERSION.to_le_bytes());
    out[6] = 1;
    out[8..12].copy_from_slice(&1u32.to_le_bytes());
    out[12..14].copy_from_slice(&calib.width.to_le_bytes());
    out[14..16].copy_from_slice(&calib.height.to_le_bytes());
    out[16..20].copy_from_slice(&(calib.fx as f32).to_le_bytes());
    out[20..24].copy_from_slice(&(calib.fy as f32).to_le_bytes());
    out[24..28].copy_from_slice(&(calib.cx as f32).to_le_bytes());
    out[28..32].copy_from_slice(&(calib.cy as f32).to_le_bytes());
    out[74..76].copy_from_slice(&i16::MAX.to_le_bytes());
    let crc = crate::manifest::crc32c(&out[..124]);
    out[124..128].copy_from_slice(&crc.to_le_bytes());
    parse_dmca(&out)?;
    Ok(out)
}

/// Encodes a valid `64 B` LE `DMBH` v1 boot-health blob with trailing Castagnoli CRC-32C
/// (byte-for-byte compatible with Gaia's `gaia.firmware.boot-health-pack` v1).
#[allow(clippy::too_many_arguments)]
pub fn encode_dmbh_boot_health_blob(
    seq: u32,
    active_slot: &str,
    state: &str,
    boot_attempts: u8,
    max_boot_attempts: u8,
    last_reset_reason: &str,
    rollback_count: u32,
    confirmed_image_crc32c: u32,
    pending_image_crc32c: u32,
    stable_frames_required: u32,
) -> Result<[u8; DMBH_BLOB_LEN], String> {
    let slot_byte = match active_slot.trim().to_ascii_uppercase().as_str() {
        "A" => 0u8,
        "B" => 1u8,
        other => {
            return Err(format!(
                "invalid DMBH active_slot `{other}` (expected A or B)"
            ));
        }
    };
    let state_byte = match state.trim().to_ascii_lowercase().as_str() {
        "confirmed" => 0u8,
        "pending_verify" => 1u8,
        "rolled_back" => 2u8,
        other => {
            return Err(format!(
                "invalid DMBH state `{other}` (expected confirmed, pending_verify or rolled_back)"
            ));
        }
    };
    let reset_byte = match last_reset_reason.trim().to_ascii_lowercase().as_str() {
        "power_on" => 0u8,
        "software" => 1u8,
        "watchdog" => 2u8,
        "panic" => 3u8,
        "brownout" => 4u8,
        "ota_switch" => 5u8,
        other => {
            return Err(format!("invalid DMBH last_reset_reason `{other}`"));
        }
    };
    if max_boot_attempts == 0 {
        return Err("DMBH max_boot_attempts must be >= 1".into());
    }
    if stable_frames_required == 0 {
        return Err("DMBH stable_frames_required must be >= 1".into());
    }

    let mut out = [0u8; DMBH_BLOB_LEN];
    out[0..4].copy_from_slice(&DMBH_BLOB_MAGIC);
    out[4..6].copy_from_slice(&DMBH_BLOB_VERSION.to_le_bytes());
    out[6..8].copy_from_slice(&0u16.to_le_bytes());
    out[8..12].copy_from_slice(&seq.to_le_bytes());
    out[12] = slot_byte;
    out[13] = state_byte;
    out[14] = boot_attempts;
    out[15] = max_boot_attempts;
    out[16] = reset_byte;
    out[17..20].copy_from_slice(&[0u8; 3]);
    out[20..24].copy_from_slice(&rollback_count.to_le_bytes());
    out[24..28].copy_from_slice(&confirmed_image_crc32c.to_le_bytes());
    out[28..32].copy_from_slice(&pending_image_crc32c.to_le_bytes());
    out[32..36].copy_from_slice(&stable_frames_required.to_le_bytes());
    out[36..DMBH_BLOB_PAYLOAD_LEN].fill(0);

    let crc = crate::manifest::crc32c(&out[..DMBH_BLOB_PAYLOAD_LEN]);
    out[DMBH_BLOB_PAYLOAD_LEN..DMBH_BLOB_LEN].copy_from_slice(&crc.to_le_bytes());
    Ok(out)
}

/// Fail-closed parser and Castagnoli CRC-32C validator for a `64 B` LE `DMBH` v1 boot-health blob.
pub fn parse_dmbh_boot_health_blob(
    artifact: &str,
    frame: &[u8],
) -> Result<DmbhPreflightInfo, String> {
    if frame.len() != DMBH_BLOB_LEN {
        return Err(format!(
            "`{artifact}` length ({} B) must be exactly {DMBH_BLOB_LEN} B",
            frame.len()
        ));
    }
    if frame.iter().all(|&b| b == 0xFF) {
        return Err(format!("`{artifact}` contains all 0xFF (erased slot)"));
    }
    let expected_crc = crate::manifest::crc32c(&frame[..DMBH_BLOB_PAYLOAD_LEN]);
    let stored_crc = u32::from_le_bytes([frame[60], frame[61], frame[62], frame[63]]);
    if expected_crc != stored_crc {
        return Err(format!(
            "`{artifact}` Castagnoli CRC-32C mismatch (stored {stored_crc:08x}, computed {expected_crc:08x})"
        ));
    }
    if frame[0..4] != DMBH_BLOB_MAGIC {
        return Err(format!(
            "`{artifact}` invalid magic {:?} (expected `DMBH`)",
            &frame[0..4]
        ));
    }
    let version = u16::from_le_bytes([frame[4], frame[5]]);
    if version != DMBH_BLOB_VERSION {
        return Err(format!(
            "`{artifact}` unsupported DMBH wire version {version} (expected {DMBH_BLOB_VERSION})"
        ));
    }
    if frame[6..8] != [0, 0] {
        return Err(format!("`{artifact}` reserved header flags must be zero"));
    }
    let seq = u32::from_le_bytes([frame[8], frame[9], frame[10], frame[11]]);
    let active_slot = match frame[12] {
        0 => "A",
        1 => "B",
        other => {
            return Err(format!(
                "`{artifact}` invalid active_slot discriminant {other}"
            ));
        }
    };
    let state = match frame[13] {
        0 => "confirmed",
        1 => "pending_verify",
        2 => "rolled_back",
        other => {
            return Err(format!("`{artifact}` invalid state discriminant {other}"));
        }
    };
    let boot_attempts = frame[14];
    let max_boot_attempts = frame[15];
    let last_reset_reason = match frame[16] {
        0 => "power_on",
        1 => "software",
        2 => "watchdog",
        3 => "panic",
        4 => "brownout",
        5 => "ota_switch",
        other => {
            return Err(format!(
                "`{artifact}` invalid last_reset_reason discriminant {other}"
            ));
        }
    };
    if frame[17..20] != [0, 0, 0] {
        return Err(format!("`{artifact}` non-zero padding bytes at 17..20"));
    }
    let rollback_count = u32::from_le_bytes([frame[20], frame[21], frame[22], frame[23]]);
    let confirmed_crc = u32::from_le_bytes([frame[24], frame[25], frame[26], frame[27]]);
    let pending_crc = u32::from_le_bytes([frame[28], frame[29], frame[30], frame[31]]);
    let stable_frames_required = u32::from_le_bytes([frame[32], frame[33], frame[34], frame[35]]);
    if frame[36..60].iter().any(|&b| b != 0) {
        return Err(format!("`{artifact}` non-zero reserved tail at 36..60"));
    }
    if max_boot_attempts == 0 {
        return Err(format!("`{artifact}` max_boot_attempts must be >= 1"));
    }
    if stable_frames_required == 0 {
        return Err(format!("`{artifact}` stable_frames_required must be >= 1"));
    }

    Ok(DmbhPreflightInfo {
        artifact: artifact.to_owned(),
        seq,
        active_slot: active_slot.to_owned(),
        state: state.to_owned(),
        boot_attempts,
        max_boot_attempts,
        last_reset_reason: last_reset_reason.to_owned(),
        rollback_count,
        confirmed_image_crc32c: format!("{confirmed_crc:08x}"),
        pending_image_crc32c: format!("{pending_crc:08x}"),
        stable_frames_required,
        blob_crc32c: format!("{stored_crc:08x}"),
    })
}

fn read_u32_le(buf: &[u8], off: usize) -> Result<u32, String> {
    let slice: [u8; 4] = buf
        .get(off..off + 4)
        .ok_or_else(|| format!("unexpected EOF reading u32 at offset {off}"))?
        .try_into()
        .map_err(|_| "u32 slice".to_owned())?;
    Ok(u32::from_le_bytes(slice))
}

fn read_u64_le(buf: &[u8], off: usize) -> Result<u64, String> {
    let slice: [u8; 8] = buf
        .get(off..off + 8)
        .ok_or_else(|| format!("unexpected EOF reading u64 at offset {off}"))?
        .try_into()
        .map_err(|_| "u64 slice".to_owned())?;
    Ok(u64::from_le_bytes(slice))
}

/// Fail-closed parser and header/payload Castagnoli CRC-32C validator for a `GSPD` v1
/// sector delta patch (`ota-delta.gspd`, matching Gaia's `gaia.firmware.ota-sector-diff` v1).
pub fn parse_gspd_delta_patch(artifact: &str, patch: &[u8]) -> Result<GspdPreflightInfo, String> {
    if patch.len() < GSPD_PATCH_HEADER_LEN {
        return Err(format!(
            "`{artifact}` length ({} B) is shorter than {GSPD_PATCH_HEADER_LEN}-byte GSPD header",
            patch.len()
        ));
    }
    if patch[0..4] != GSPD_PATCH_MAGIC {
        return Err(format!(
            "`{artifact}` invalid magic {:?} (expected `GSPD`)",
            &patch[0..4]
        ));
    }
    let stored_hdr_crc = read_u32_le(patch, 124)?;
    let calc_hdr_crc = crate::manifest::crc32c(&patch[0..124]);
    if stored_hdr_crc != calc_hdr_crc {
        return Err(format!(
            "`{artifact}` header CRC-32C mismatch (stored {stored_hdr_crc:08x}, computed {calc_hdr_crc:08x})"
        ));
    }

    let wire_version = read_u32_le(patch, 4)?;
    if wire_version != GSPD_PATCH_VERSION {
        return Err(format!(
            "`{artifact}` unsupported GSPD wire version {wire_version} (expected {GSPD_PATCH_VERSION})"
        ));
    }
    let sector_size = read_u32_le(patch, 8)?;
    if !(256..=65536).contains(&sector_size) || !sector_size.is_power_of_two() {
        return Err(format!(
            "`{artifact}` invalid sector_size {sector_size} (expected power of two in 256..=65536)"
        ));
    }
    let total_sectors = read_u32_le(patch, 12)?;
    let base_size_bytes = read_u64_le(patch, 16)?;
    let target_size_bytes = read_u64_le(patch, 24)?;
    if target_size_bytes == 0 {
        return Err(format!("`{artifact}` declares target_size_bytes=0"));
    }
    let base_sha_raw: [u8; 32] = patch[32..64]
        .try_into()
        .map_err(|_| "base_sha256 slice".to_owned())?;
    let target_sha_raw: [u8; 32] = patch[64..96]
        .try_into()
        .map_err(|_| "target_sha256 slice".to_owned())?;
    let base_crc = read_u32_le(patch, 96)?;
    let target_crc = read_u32_le(patch, 100)?;
    let hdr_mod = read_u32_le(patch, 104)?;
    let hdr_unch = read_u32_le(patch, 108)?;
    let hdr_erased = read_u32_le(patch, 112)?;
    let reserved = read_u32_le(patch, 116)?;
    if reserved != 0 {
        return Err(format!(
            "`{artifact}` non-zero reserved header field {reserved:#x}"
        ));
    }
    let stored_payload_crc = read_u32_le(patch, 120)?;

    let payload = &patch[GSPD_PATCH_HEADER_LEN..];
    let calc_payload_crc = crate::manifest::crc32c(payload);
    if stored_payload_crc != calc_payload_crc {
        return Err(format!(
            "`{artifact}` payload CRC-32C mismatch (stored {stored_payload_crc:08x}, computed {calc_payload_crc:08x})"
        ));
    }

    let expected_sectors = target_size_bytes.div_ceil(u64::from(sector_size));
    if u64::from(total_sectors) != expected_sectors {
        return Err(format!(
            "`{artifact}` total_sectors={total_sectors} does not match target_size_bytes={target_size_bytes} / sector_size={sector_size} (expected {expected_sectors})"
        ));
    }

    // Walk every 12-byte sector descriptor (plus inline modified sector bytes) to guarantee
    // structural framing integrity and per-sector CRC-32C for modified/erased sectors.
    let mut pos = 0usize;
    let mut count_unch = 0u32;
    let mut count_erased = 0u32;
    let mut count_mod = 0u32;
    let sec_sz_u64 = u64::from(sector_size);

    for idx in 0..total_sectors {
        let desc = payload.get(pos..pos + 12).ok_or_else(|| {
            format!("`{artifact}` truncated at sector {idx} descriptor (offset {pos:#x})")
        })?;
        let op = desc[0];
        if desc[1..4] != [0, 0, 0] {
            return Err(format!(
                "`{artifact}` sector {idx} has non-zero reserved descriptor bytes"
            ));
        }
        let write_len = u32::from_le_bytes([desc[4], desc[5], desc[6], desc[7]]);
        let expected_sec_crc = u32::from_le_bytes([desc[8], desc[9], desc[10], desc[11]]);
        pos += 12;

        let start = u64::from(idx) * sec_sz_u64;
        let expected_len = (target_size_bytes - start).min(sec_sz_u64) as u32;
        if write_len != expected_len {
            return Err(format!(
                "`{artifact}` sector {idx} length {write_len} != expected {expected_len}"
            ));
        }
        let wlen = write_len as usize;
        match op {
            0 => {
                count_unch = count_unch.saturating_add(1);
            }
            1 => {
                count_erased = count_erased.saturating_add(1);
                let erased = vec![0xFFu8; wlen];
                let got_crc = crate::manifest::crc32c(&erased);
                if got_crc != expected_sec_crc {
                    return Err(format!(
                        "`{artifact}` sector {idx} (erased) CRC-32C mismatch (expected {expected_sec_crc:08x}, got {got_crc:08x})"
                    ));
                }
            }
            2 => {
                count_mod = count_mod.saturating_add(1);
                let data = payload.get(pos..pos + wlen).ok_or_else(|| {
                    format!(
                        "`{artifact}` truncated reading {wlen} B payload for modified sector {idx}"
                    )
                })?;
                pos += wlen;
                let got_crc = crate::manifest::crc32c(data);
                if got_crc != expected_sec_crc {
                    return Err(format!(
                        "`{artifact}` sector {idx} (modified) CRC-32C mismatch (expected {expected_sec_crc:08x}, got {got_crc:08x})"
                    ));
                }
            }
            other => {
                return Err(format!(
                    "`{artifact}` sector {idx} has unknown op code {other}"
                ));
            }
        }
    }

    if pos != payload.len() {
        return Err(format!(
            "`{artifact}` trailing bytes after sector table ({pos} consumed vs {} payload bytes)",
            payload.len()
        ));
    }
    if count_mod != hdr_mod || count_unch != hdr_unch || count_erased != hdr_erased {
        return Err(format!(
            "`{artifact}` sector count mismatch (header mod={hdr_mod} unch={hdr_unch} erased={hdr_erased}, table mod={count_mod} unch={count_unch} erased={count_erased})"
        ));
    }

    Ok(GspdPreflightInfo {
        artifact: artifact.to_owned(),
        wire_version,
        sector_size,
        total_sectors,
        base_size_bytes,
        target_size_bytes,
        base_sha256: hex_of_32(&base_sha_raw),
        target_sha256: hex_of_32(&target_sha_raw),
        base_crc32c: format!("{base_crc:08x}"),
        target_crc32c: format!("{target_crc:08x}"),
        modified_sectors: count_mod,
        unchanged_sectors: count_unch,
        erased_sectors: count_erased,
        header_crc32c: format!("{stored_hdr_crc:08x}"),
        payload_crc32c: format!("{stored_payload_crc:08x}"),
        patch_size_bytes: patch.len() as u64,
    })
}

/// Pure-Rust encoder for a valid `GSPD` v1 sector delta patch between `base` and `target`
/// (byte-for-byte compatible with Gaia's `gaia.firmware.ota-sector-diff` v1).
pub fn encode_gspd_delta_patch(
    base: &[u8],
    target: &[u8],
    sector_size: u32,
) -> Result<Vec<u8>, String> {
    if !(256..=65536).contains(&sector_size) || !sector_size.is_power_of_two() {
        return Err(format!(
            "invalid sector_size {sector_size} (expected power of two in 256..=65536)"
        ));
    }
    if target.is_empty() {
        return Err("target image must be non-empty".into());
    }
    let sec_sz = sector_size as usize;
    let total_sectors = target.len().div_ceil(sec_sz);
    let total_sectors_u32 =
        u32::try_from(total_sectors).map_err(|_| "total_sectors exceeds u32".to_owned())?;

    let mut payload = Vec::new();
    let mut mod_cnt = 0u32;
    let mut unch_cnt = 0u32;
    let mut erased_cnt = 0u32;

    for idx in 0..total_sectors {
        let start = idx * sec_sz;
        let end = (start + sec_sz).min(target.len());
        let slice = &target[start..end];
        let crc = crate::manifest::crc32c(slice);
        let len_u32 = slice.len() as u32;

        let is_unchanged = base.get(start..end) == Some(slice);
        let is_erased = !is_unchanged && slice.iter().all(|&b| b == 0xFF);
        let op = if is_unchanged {
            unch_cnt += 1;
            0u8
        } else if is_erased {
            erased_cnt += 1;
            1u8
        } else {
            mod_cnt += 1;
            2u8
        };

        payload.push(op);
        payload.extend_from_slice(&[0u8; 3]);
        payload.extend_from_slice(&len_u32.to_le_bytes());
        payload.extend_from_slice(&crc.to_le_bytes());
        if op == 2 {
            payload.extend_from_slice(slice);
        }
    }

    let base_sha = sha256_32(base);
    let target_sha = sha256_32(target);
    let base_crc = crate::manifest::crc32c(base);
    let target_crc = crate::manifest::crc32c(target);
    let payload_crc = crate::manifest::crc32c(&payload);

    let mut hdr = [0u8; GSPD_PATCH_HEADER_LEN];
    hdr[0..4].copy_from_slice(&GSPD_PATCH_MAGIC);
    hdr[4..8].copy_from_slice(&GSPD_PATCH_VERSION.to_le_bytes());
    hdr[8..12].copy_from_slice(&sector_size.to_le_bytes());
    hdr[12..16].copy_from_slice(&total_sectors_u32.to_le_bytes());
    hdr[16..24].copy_from_slice(&(base.len() as u64).to_le_bytes());
    hdr[24..32].copy_from_slice(&(target.len() as u64).to_le_bytes());
    hdr[32..64].copy_from_slice(&base_sha);
    hdr[64..96].copy_from_slice(&target_sha);
    hdr[96..100].copy_from_slice(&base_crc.to_le_bytes());
    hdr[100..104].copy_from_slice(&target_crc.to_le_bytes());
    hdr[104..108].copy_from_slice(&mod_cnt.to_le_bytes());
    hdr[108..112].copy_from_slice(&unch_cnt.to_le_bytes());
    hdr[112..116].copy_from_slice(&erased_cnt.to_le_bytes());
    hdr[116..120].copy_from_slice(&0u32.to_le_bytes());
    hdr[120..124].copy_from_slice(&payload_crc.to_le_bytes());
    let hdr_crc = crate::manifest::crc32c(&hdr[0..124]);
    hdr[124..128].copy_from_slice(&hdr_crc.to_le_bytes());

    let mut out = Vec::with_capacity(GSPD_PATCH_HEADER_LEN + payload.len());
    out.extend_from_slice(&hdr);
    out.extend_from_slice(&payload);
    Ok(out)
}

fn leaf_basename(logical_name: &str) -> &str {
    logical_name.rsplit('/').next().unwrap_or(logical_name)
}

fn read_verified_leaf_bytes(
    bundle_dir: &Path,
    leaf: &ReleaseSealLeafStatus,
) -> Result<Vec<u8>, String> {
    let mut artifact_path = bundle_dir.to_path_buf();
    for seg in leaf.logical_name.split('/') {
        artifact_path.push(seg);
        let meta = std::fs::symlink_metadata(&artifact_path)
            .map_err(|err| format!("stat artifact `{}`: {err}", leaf.logical_name))?;
        if meta.file_type().is_symlink() {
            return Err(format!("refusing symlink artifact `{}`", leaf.logical_name));
        }
    }
    let bytes = std::fs::read(&artifact_path)
        .map_err(|err| format!("reading artifact `{}`: {err}", leaf.logical_name))?;
    let actual_sha = hex_of_32(&sha256_32(&bytes));
    if actual_sha != leaf.sha256 {
        return Err(format!(
            "artifact `{}` changed during preflight (expected {}, got {actual_sha})",
            leaf.logical_name, leaf.sha256
        ));
    }
    Ok(bytes)
}

/// Verified pre-flash release bundle preflight combining Step 34's fail-closed Gaia SHA-256
/// Merkle seal verification with deep binary validation of sealed `calib.dmca.bin` (`DMCA` v1),
/// `boot.dmbh.bin` (`DMBH` v1), and `ota-delta.gspd` (`GSPD` v1) artifacts.
pub fn preflight_release_bundle(
    seal_path: &Path,
    bundle_dir: &Path,
    expected_root: Option<&str>,
) -> Result<ReleasePreflightReport, String> {
    let seal = verify_release_merkle_seal(seal_path, bundle_dir, expected_root)?;

    let mut dmca: Option<DmcaPreflightInfo> = None;
    let mut dmbh: Option<DmbhPreflightInfo> = None;
    let mut gspd: Option<GspdPreflightInfo> = None;

    for leaf in &seal.leaves {
        match leaf_basename(&leaf.logical_name) {
            "calib.dmca.bin" => {
                if dmca.is_some() {
                    return Err(format!(
                        "multiple `calib.dmca.bin` artifacts in sealed bundle (second: `{}`)",
                        leaf.logical_name
                    ));
                }
                let bytes = read_verified_leaf_bytes(bundle_dir, leaf)?;
                let calib = parse_dmca(&bytes)?;
                let stored_crc =
                    u32::from_le_bytes([bytes[124], bytes[125], bytes[126], bytes[127]]);
                let hfov_deg = 2.0
                    * (f64::from(calib.width) / (2.0 * calib.fx))
                        .atan()
                        .to_degrees();
                dmca = Some(DmcaPreflightInfo {
                    artifact: leaf.logical_name.clone(),
                    width: calib.width,
                    height: calib.height,
                    fx: calib.fx,
                    fy: calib.fy,
                    cx: calib.cx,
                    cy: calib.cy,
                    hfov_deg,
                    crc32c: format!("{stored_crc:08x}"),
                });
            }
            "boot.dmbh.bin" => {
                if dmbh.is_some() {
                    return Err(format!(
                        "multiple `boot.dmbh.bin` artifacts in sealed bundle (second: `{}`)",
                        leaf.logical_name
                    ));
                }
                let bytes = read_verified_leaf_bytes(bundle_dir, leaf)?;
                dmbh = Some(parse_dmbh_boot_health_blob(&leaf.logical_name, &bytes)?);
            }
            "ota-delta.gspd" => {
                if gspd.is_some() {
                    return Err(format!(
                        "multiple `ota-delta.gspd` artifacts in sealed bundle (second: `{}`)",
                        leaf.logical_name
                    ));
                }
                let bytes = read_verified_leaf_bytes(bundle_dir, leaf)?;
                gspd = Some(parse_gspd_delta_patch(&leaf.logical_name, &bytes)?);
            }
            _ => {}
        }
    }

    Ok(ReleasePreflightReport {
        format: RELEASE_PREFLIGHT_FORMAT.into(),
        version: RELEASE_PREFLIGHT_VERSION,
        pass: true,
        verified: true,
        seal,
        dmca,
        dmbh,
        gspd,
    })
}

/// Renders a crisp pre-flash release preflight Markdown summary table (strictly omitting `min`).
#[must_use]
pub fn render_release_preflight_table(report: &ReleasePreflightReport) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let verdict = if report.pass && report.verified {
        "PASS"
    } else {
        "FAIL"
    };
    let _ = writeln!(
        out,
        "release-preflight: {verdict} (version={} rev={} leaves={} depth={} bytes={})",
        report.seal.release_version,
        report.seal.git_rev,
        report.seal.leaf_count,
        report.seal.tree_depth,
        report.seal.total_bytes
    );
    let _ = writeln!(
        out,
        "merkle_root_sha256: {}",
        report.seal.merkle_root_sha256
    );
    let _ = writeln!(out, "seal_sha256:        {}", report.seal.seal_sha256);
    let _ = writeln!(out, "| Check | Status | Details |");
    let _ = writeln!(out, "|---|---|---|");
    let _ = writeln!(
        out,
        "| Merkle Seal | PASS | {} leaves, depth {}, all proofs verified |",
        report.seal.leaf_count, report.seal.tree_depth
    );
    match &report.dmca {
        Some(d) => {
            let _ = writeln!(
                out,
                "| DMCA (`{}`) | PASS | {}x{} fx={:.1} fy={:.1} hfov={:.1}deg crc={} |",
                d.artifact, d.width, d.height, d.fx, d.fy, d.hfov_deg, d.crc32c
            );
        }
        None => {
            let _ = writeln!(
                out,
                "| DMCA (`calib.dmca.bin`) | ABSENT | not present in seal |"
            );
        }
    }
    match &report.dmbh {
        Some(b) => {
            let _ = writeln!(
                out,
                "| DMBH (`{}`) | PASS | slot {} state={} seq={} attempts={}/{} crc={} |",
                b.artifact,
                b.active_slot,
                b.state,
                b.seq,
                b.boot_attempts,
                b.max_boot_attempts,
                b.blob_crc32c
            );
        }
        None => {
            let _ = writeln!(
                out,
                "| DMBH (`boot.dmbh.bin`) | ABSENT | not present in seal |"
            );
        }
    }
    match &report.gspd {
        Some(g) => {
            let _ = writeln!(
                out,
                "| GSPD (`{}`) | PASS | {} sectors ({}M/{}U/{}E) {}B hdr_crc={} pay_crc={} |",
                g.artifact,
                g.total_sectors,
                g.modified_sectors,
                g.unchanged_sectors,
                g.erased_sectors,
                g.patch_size_bytes,
                g.header_crc32c,
                g.payload_crc32c
            );
        }
        None => {
            let _ = writeln!(
                out,
                "| GSPD (`ota-delta.gspd`) | ABSENT | not present in seal |"
            );
        }
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "| Idx | Artifact | Bytes | SHA-256 | Proof | Status |");
    let _ = writeln!(out, "|---:|---|---:|---|---:|---|");
    for leaf in &report.seal.leaves {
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

    #[test]
    fn preflight_validates_merkle_plus_dmca_dmbh_gspd_and_rejects_corrupt_blobs() {
        let dmca_bytes = encode_dmca(&DmcaCalibration {
            width: 640,
            height: 480,
            fx: 554.256,
            fy: 554.256,
            cx: 320.0,
            cy: 240.0,
        })
        .unwrap();

        let dmbh_bytes = encode_dmbh_boot_health_blob(
            0,
            "A",
            "confirmed",
            0,
            3,
            "power_on",
            0,
            0x1234_5678,
            0,
            150,
        )
        .unwrap();

        let mut base_img = vec![0x11u8; 4096 * 3];
        base_img[0] = 0xE9;
        let mut target_img = base_img.clone();
        // Sector 0 unchanged, Sector 1 modified, Sector 2 erased (all 0xFF).
        target_img[4096] = 0x42;
        target_img[4096 * 2..4096 * 3].fill(0xFF);
        let gspd_bytes = encode_gspd_delta_patch(&base_img, &target_img, 4096).unwrap();

        let manifest_json = br#"{"format":"gaia.flash-manifest","version":1,"det_max_us":14800}"#;

        // 1. Full sealed factory release bundle passes preflight cleanly.
        let dir = tempfile::tempdir().unwrap();
        let (seal_path, seal) = write_bundle(
            dir.path(),
            &[
                ("flash-manifest.json", manifest_json),
                ("calib.dmca.bin", &dmca_bytes),
                ("boot.dmbh.bin", &dmbh_bytes),
                ("ota-delta.gspd", &gspd_bytes),
            ],
        );

        let report =
            preflight_release_bundle(&seal_path, dir.path(), Some(&seal.merkle_root_sha256))
                .unwrap();
        assert!(report.pass && report.verified);
        assert_eq!(report.seal.leaf_count, 4);

        let dmca = report.dmca.as_ref().unwrap();
        assert_eq!(dmca.width, 640);
        assert_eq!(dmca.height, 480);
        assert!((dmca.hfov_deg - 60.0).abs() < 0.2);

        let dmbh = report.dmbh.as_ref().unwrap();
        assert_eq!(dmbh.active_slot, "A");
        assert_eq!(dmbh.state, "confirmed");
        assert_eq!(dmbh.max_boot_attempts, 3);
        assert_eq!(dmbh.confirmed_image_crc32c, "12345678");

        let gspd = report.gspd.as_ref().unwrap();
        assert_eq!(gspd.wire_version, 1);
        assert_eq!(gspd.sector_size, 4096);
        assert_eq!(gspd.total_sectors, 3);
        assert_eq!(gspd.unchanged_sectors, 1);
        assert_eq!(gspd.modified_sectors, 1);
        assert_eq!(gspd.erased_sectors, 1);

        let raw = serde_json::to_string(&report).unwrap();
        assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));

        let table = render_release_preflight_table(&report);
        assert!(table.contains("release-preflight: PASS"));
        assert!(table.contains("| DMCA (`calib.dmca.bin`) | PASS |"));
        assert!(table.contains("| DMBH (`boot.dmbh.bin`) | PASS |"));
        assert!(table.contains("| GSPD (`ota-delta.gspd`) | PASS |"));
        assert!(!table.contains("| MIN |"));

        // 2. Seal-only bundle (no binary artifacts) passes with all optional sections absent.
        let dir_only = tempfile::tempdir().unwrap();
        let (seal_only, _) =
            write_bundle(dir_only.path(), &[("flash-manifest.json", manifest_json)]);
        let rep_only = preflight_release_bundle(&seal_only, dir_only.path(), None).unwrap();
        assert!(
            rep_only.pass
                && rep_only.dmca.is_none()
                && rep_only.dmbh.is_none()
                && rep_only.gspd.is_none()
        );

        // 3. Even when freshly sealed, corrupted DMCA CRC-32C fails closed.
        let dir_bad_dmca = tempfile::tempdir().unwrap();
        let mut bad_dmca = dmca_bytes;
        bad_dmca[127] ^= 0x01;
        let (s_bad_dmca, _) = write_bundle(dir_bad_dmca.path(), &[("calib.dmca.bin", &bad_dmca)]);
        assert!(preflight_release_bundle(&s_bad_dmca, dir_bad_dmca.path(), None).is_err());

        // 4. Freshly sealed corrupted DMBH CRC-32C and bad length fail closed.
        let dir_bad_dmbh = tempfile::tempdir().unwrap();
        let mut bad_dmbh = dmbh_bytes;
        bad_dmbh[63] ^= 0x01;
        let (s_bad_dmbh, _) = write_bundle(dir_bad_dmbh.path(), &[("boot.dmbh.bin", &bad_dmbh)]);
        assert!(preflight_release_bundle(&s_bad_dmbh, dir_bad_dmbh.path(), None).is_err());
        assert!(parse_dmbh_boot_health_blob("boot.dmbh.bin", &dmbh_bytes[..63]).is_err());

        // 5. Freshly sealed corrupted GSPD header CRC-32C and payload CRC-32C fail closed.
        let dir_bad_gspd_hdr = tempfile::tempdir().unwrap();
        let mut bad_gspd_hdr = gspd_bytes.clone();
        bad_gspd_hdr[127] ^= 0x01;
        let (s_bad_hdr, _) = write_bundle(
            dir_bad_gspd_hdr.path(),
            &[("ota-delta.gspd", &bad_gspd_hdr)],
        );
        assert!(preflight_release_bundle(&s_bad_hdr, dir_bad_gspd_hdr.path(), None).is_err());

        let dir_bad_gspd_pay = tempfile::tempdir().unwrap();
        let mut bad_gspd_pay = gspd_bytes.clone();
        let last = bad_gspd_pay.len() - 1;
        bad_gspd_pay[last] ^= 0x01;
        let (s_bad_pay, _) = write_bundle(
            dir_bad_gspd_pay.path(),
            &[("ota-delta.gspd", &bad_gspd_pay)],
        );
        assert!(preflight_release_bundle(&s_bad_pay, dir_bad_gspd_pay.path(), None).is_err());

        // 6. Wrong expected_root fails closed even with valid binary artifacts.
        let wrong_root = "e".repeat(64);
        assert!(preflight_release_bundle(&seal_path, dir.path(), Some(&wrong_root)).is_err());
    }
}
