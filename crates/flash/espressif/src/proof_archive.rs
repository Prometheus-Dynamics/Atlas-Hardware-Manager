//! Zero-dependency deterministic POSIX ustar proof-bundle archiver and fail-closed verifier.
//!
//! [`archive_proof_bundle`] verifies EVERY SHA-256 via [`verify_proof_bundle`] first, optionally
//! embeds the self-contained HTML+SVG report (`proof-report.html`) and Gaia hardware proof
//! (`gaia-hardware-proof.json`), and emits a 100% byte-reproducible POSIX ustar `.tar` archive
//! (sorted paths, `mtime = 0`, `uid = 0`, `gid = 0`, `mode = 0644`, empty `uname`/`gname`).
//!
//! [`verify_proof_archive`] validates ustar magic/version and 512-byte header checksums, rejects
//! path traversal, symlinks, hardlinks, device nodes, and unexpected entries, and verifies every
//! embedded file's exact size and SHA-256 against the embedded `proof-summary.json`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::bench::{
    BENCH_TABLE_FORMAT, BENCH_TABLE_VERSION, BenchTableFormat, BenchTableReport, render_bench_table,
};
use crate::diagnostics::{
    DiagnosticsConfig, DiagnosticsSeverity, analyze_capture_diagnostics_from_memory,
};
use crate::fleet_ops::{FLEET_CAPTURE_SUMMARY_FILE, FleetCaptureSummary};
use crate::manifest::sha256_hex;
use crate::proof::{
    BENCH_TABLE_JSON_FILE, BENCH_TABLE_MD_FILE, PROOF_BUNDLE_FORMAT, PROOF_BUNDLE_VERSION,
    PROOF_MANIFEST_FILE, PROOF_SUMMARY_FILE, ProofBundleSummary, SOAK_GATE_FILE,
    verify_proof_bundle,
};
use crate::proof_ops::export_gaia_hardware_proof;
use crate::proof_report::{PROOF_REPORT_HTML_FILE, render_proof_bundle_html};
use crate::soak::SoakGateReport;

/// Embedded filename for optional Gaia hardware proof JSON inside a proof archive.
pub const ARCHIVE_GAIA_PROOF_FILE: &str = "gaia-hardware-proof.json";

const TAR_BLOCK: usize = 512;
const MAX_USTAR_SIZE: u64 = 0o777_7777_7777; // 8 GiB - 1

/// Options controlling optional derived artifacts embedded by [`archive_proof_bundle`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProofArchiveConfig {
    /// Embed deterministic `proof-report.html` generated via [`render_proof_bundle_html`].
    pub include_report: bool,
    /// Embed deterministic `gaia-hardware-proof.json` generated via [`export_gaia_hardware_proof`].
    pub include_gaia: bool,
}

/// Summary returned by [`archive_proof_bundle`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofArchiveReport {
    pub bundle_dir: PathBuf,
    pub out_file: PathBuf,
    pub pass: bool,
    pub verified: bool,
    pub include_report: bool,
    pub include_gaia: bool,
    pub entry_count: usize,
    pub size_bytes: u64,
    pub sha256: String,
    pub entries: Vec<String>,
}

/// Verification result returned by [`verify_proof_archive`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProofArchiveVerification {
    pub archive_path: PathBuf,
    pub verified: bool,
    pub pass: bool,
    pub entry_count: usize,
    pub size_bytes: u64,
    pub sha256: String,
    pub has_report: bool,
    pub has_gaia: bool,
    pub summary: ProofBundleSummary,
}

/// Extraction result returned by [`extract_proof_archive`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProofArchiveExtraction {
    pub archive_path: PathBuf,
    pub out_dir: PathBuf,
    pub verified: bool,
    pub pass: bool,
    pub extracted_count: usize,
    pub archive_sha256: String,
    pub has_report: bool,
    pub has_gaia: bool,
    pub summary: ProofBundleSummary,
}

/// PR/release-ready Markdown executive summary rendered from a verified proof archive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProofArchiveSummaryMd {
    pub archive_path: PathBuf,
    pub archive_sha256: String,
    pub archive_size_bytes: u64,
    pub verified: bool,
    pub pass: bool,
    pub soak_pass: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostics_severity: Option<DiagnosticsSeverity>,
    pub board_count: usize,
    pub total_lines: u64,
    pub total_resets: u64,
    pub has_report: bool,
    pub has_gaia: bool,
    pub markdown: String,
}

fn validate_safe_file_path(path: &Path, label: &str, must_exist: bool) -> Result<(), EspError> {
    if path.as_os_str().is_empty() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(EspError::InvalidArg(format!(
            "refusing unsafe {label} path {}",
            path.display()
        )));
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(EspError::InvalidArg(format!(
                    "refusing symlink {label} path {}",
                    path.display()
                )));
            }
            if !meta.file_type().is_file() {
                return Err(EspError::InvalidArg(format!(
                    "{label} path {} is not a regular file",
                    path.display()
                )));
            }
        }
        Err(err) if must_exist => {
            return Err(EspError::Manifest(format!(
                "cannot stat {label} {}: {err}",
                path.display()
            )));
        }
        Err(_) => {}
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && let Ok(meta) = std::fs::symlink_metadata(parent)
        && meta.file_type().is_symlink()
    {
        return Err(EspError::InvalidArg(format!(
            "refusing {label} path {} under symlink parent {}",
            path.display(),
            parent.display()
        )));
    }
    Ok(())
}

fn validate_clean_archive_rel_path(rel: &str) -> Result<(), EspError> {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') || rel.contains('\0') {
        return Err(EspError::Manifest(format!(
            "archive entry path {rel:?} must be a clean relative path"
        )));
    }
    let path = Path::new(rel);
    let mut normal_count = 0usize;
    for comp in path.components() {
        match comp {
            Component::Normal(_) => normal_count += 1,
            _ => {
                return Err(EspError::Manifest(format!(
                    "archive entry path {rel:?} contains disallowed component"
                )));
            }
        }
    }
    if normal_count == 0 {
        return Err(EspError::Manifest(
            "archive entry path must not be empty".into(),
        ));
    }
    Ok(())
}

fn split_ustar_name(rel: &str) -> Result<(&[u8], &[u8]), EspError> {
    let bytes = rel.as_bytes();
    if bytes.len() <= 100 {
        return Ok((&[], bytes));
    }
    // Split on '/' so prefix <= 155 bytes and name <= 100 bytes.
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'/' {
            let prefix = &bytes[..idx];
            let name = &bytes[idx + 1..];
            if !prefix.is_empty() && !name.is_empty() && prefix.len() <= 155 && name.len() <= 100 {
                return Ok((prefix, name));
            }
        }
    }
    Err(EspError::Manifest(format!(
        "archive entry path {rel:?} exceeds POSIX ustar 255-byte limit"
    )))
}

fn write_ustar_entry(buf: &mut Vec<u8>, rel: &str, payload: &[u8]) -> Result<(), EspError> {
    validate_clean_archive_rel_path(rel)?;
    let size = payload.len() as u64;
    if size > MAX_USTAR_SIZE {
        return Err(EspError::Manifest(format!(
            "archive entry {rel:?} size {size} exceeds POSIX ustar limit"
        )));
    }
    let (prefix, name) = split_ustar_name(rel)?;

    let mut header = [0u8; TAR_BLOCK];
    header[..name.len()].copy_from_slice(name);
    header[100..108].copy_from_slice(b"0000644\0");
    header[108..116].copy_from_slice(b"0000000\0");
    header[116..124].copy_from_slice(b"0000000\0");
    let size_field = format!("{size:011o}\0");
    header[124..136].copy_from_slice(size_field.as_bytes());
    header[136..148].copy_from_slice(b"00000000000\0"); // mtime = 0
    header[148..156].fill(b' ');
    header[156] = b'0'; // regular file
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");
    header[329..337].copy_from_slice(b"0000000\0");
    header[337..345].copy_from_slice(b"0000000\0");
    if !prefix.is_empty() {
        header[345..345 + prefix.len()].copy_from_slice(prefix);
    }

    let chksum: u32 = header.iter().map(|&b| u32::from(b)).sum();
    let chksum_field = format!("{chksum:06o}\0 ");
    header[148..156].copy_from_slice(chksum_field.as_bytes());

    buf.extend_from_slice(&header);
    buf.extend_from_slice(payload);
    let rem = payload.len() % TAR_BLOCK;
    if rem != 0 {
        buf.resize(buf.len() + (TAR_BLOCK - rem), 0);
    }
    Ok(())
}

fn parse_c_str(slice: &[u8]) -> Result<&str, EspError> {
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    std::str::from_utf8(&slice[..end])
        .map_err(|err| EspError::Manifest(format!("invalid UTF-8 in ustar header: {err}")))
}

fn parse_octal_field(slice: &[u8], field: &str) -> Result<u64, EspError> {
    let s = parse_c_str(slice)?.trim_matches(|c: char| c == ' ' || c == '\0');
    if s.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(s, 8).map_err(|err| {
        EspError::Manifest(format!("invalid octal ustar {field} field {s:?}: {err}"))
    })
}

fn is_zero_block(block: &[u8]) -> bool {
    block.iter().all(|&b| b == 0)
}

/// Fail-closed verifies `bundle_dir` via [`verify_proof_bundle`] and writes a 100% deterministic,
/// byte-reproducible POSIX ustar `.tar` archive to `out_file`.
pub fn archive_proof_bundle(
    bundle_dir: &Path,
    out_file: &Path,
    config: &ProofArchiveConfig,
) -> Result<ProofArchiveReport, EspError> {
    validate_safe_file_path(out_file, "proof-archive output", false)?;
    let summary = verify_proof_bundle(bundle_dir)?;

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let summary_bytes = std::fs::read(bundle_dir.join(PROOF_SUMMARY_FILE)).map_err(|err| {
        EspError::Io(format!(
            "reading {}: {err}",
            bundle_dir.join(PROOF_SUMMARY_FILE).display()
        ))
    })?;
    files.insert(PROOF_SUMMARY_FILE.to_owned(), summary_bytes);

    for entry in &summary.files {
        let full = bundle_dir.join(&entry.path);
        let bytes = std::fs::read(&full)
            .map_err(|err| EspError::Io(format!("reading {}: {err}", full.display())))?;
        files.insert(entry.path.clone(), bytes);
    }

    if config.include_report {
        let rendered = render_proof_bundle_html(bundle_dir)?;
        files.insert(
            PROOF_REPORT_HTML_FILE.to_owned(),
            rendered.html.into_bytes(),
        );
    }
    if config.include_gaia {
        let proof = export_gaia_hardware_proof(bundle_dir, None)?;
        let json = serde_json::to_string_pretty(&proof)
            .map_err(|err| EspError::Io(format!("serializing gaia hardware proof JSON: {err}")))?;
        files.insert(
            ARCHIVE_GAIA_PROOF_FILE.to_owned(),
            format!("{json}\n").into_bytes(),
        );
    }

    let mut archive = Vec::new();
    let mut entry_names = Vec::with_capacity(files.len());
    for (rel, payload) in &files {
        write_ustar_entry(&mut archive, rel, payload)?;
        entry_names.push(rel.clone());
    }
    // POSIX ustar end-of-archive marker: two 512-byte zero blocks.
    archive.resize(archive.len() + TAR_BLOCK * 2, 0);

    if let Some(parent) = out_file.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|err| EspError::Io(format!("creating {}: {err}", parent.display())))?;
    }
    std::fs::write(out_file, &archive)
        .map_err(|err| EspError::Io(format!("writing {}: {err}", out_file.display())))?;

    Ok(ProofArchiveReport {
        bundle_dir: bundle_dir.to_path_buf(),
        out_file: out_file.to_path_buf(),
        pass: summary.pass,
        verified: true,
        include_report: config.include_report,
        include_gaia: config.include_gaia,
        entry_count: entry_names.len(),
        size_bytes: archive.len() as u64,
        sha256: sha256_hex(&archive),
        entries: entry_names,
    })
}

/// Fail-closed verification of a POSIX ustar proof archive created by [`archive_proof_bundle`].
///
/// Validates ustar magic/version and 512-byte header checksums, rejects symlinks/hardlinks/device
/// nodes/path traversal/duplicates/unexpected entries, and checks every internal file's exact size
/// and SHA-256 against the embedded `proof-summary.json`.
pub fn verify_proof_archive(archive_path: &Path) -> Result<ProofArchiveVerification, EspError> {
    let (verification, _) = parse_and_verify_archive(archive_path)?;
    Ok(verification)
}

fn parse_and_verify_archive(
    archive_path: &Path,
) -> Result<(ProofArchiveVerification, BTreeMap<String, Vec<u8>>), EspError> {
    validate_safe_file_path(archive_path, "proof archive", true)?;
    let raw = std::fs::read(archive_path)
        .map_err(|err| EspError::Io(format!("reading {}: {err}", archive_path.display())))?;
    if raw.len() < TAR_BLOCK * 2 || !raw.len().is_multiple_of(TAR_BLOCK) {
        return Err(EspError::Manifest(format!(
            "proof archive {} has invalid size {} (must be a multiple of 512 bytes >= 1024)",
            archive_path.display(),
            raw.len()
        )));
    }

    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut offset = 0usize;
    let mut saw_eof = false;

    while offset < raw.len() {
        let header = &raw[offset..offset + TAR_BLOCK];
        if is_zero_block(header) {
            if offset + TAR_BLOCK >= raw.len()
                || !is_zero_block(&raw[offset + TAR_BLOCK..offset + TAR_BLOCK * 2])
            {
                return Err(EspError::Manifest(
                    "proof archive truncated before second EOF zero block".into(),
                ));
            }
            let tail = &raw[offset + TAR_BLOCK * 2..];
            if !tail.iter().all(|&b| b == 0) {
                return Err(EspError::Manifest(
                    "proof archive contains non-zero trailing data after EOF marker".into(),
                ));
            }
            saw_eof = true;
            break;
        }

        if &header[257..263] != b"ustar\0" || &header[263..265] != b"00" {
            return Err(EspError::Manifest(
                "proof archive header is not POSIX ustar v00".into(),
            ));
        }

        let declared_sum = parse_octal_field(&header[148..156], "chksum")?;
        let mut computed_sum: u64 = 0;
        for (i, &b) in header.iter().enumerate() {
            if (148..156).contains(&i) {
                computed_sum += u64::from(b' ');
            } else {
                computed_sum += u64::from(b);
            }
        }
        if computed_sum != declared_sum {
            return Err(EspError::Manifest(format!(
                "ustar header checksum mismatch (computed {computed_sum:06o}, header {declared_sum:06o})"
            )));
        }

        let typeflag = header[156];
        if typeflag != b'0' {
            return Err(EspError::Manifest(format!(
                "refusing non-regular-file ustar entry with typeflag 0x{typeflag:02x}"
            )));
        }

        let name = parse_c_str(&header[..100])?;
        let prefix = parse_c_str(&header[345..500])?;
        let rel = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}/{name}")
        };
        validate_clean_archive_rel_path(&rel)?;

        let size = parse_octal_field(&header[124..136], "size")? as usize;
        let data_start = offset + TAR_BLOCK;
        let padded_size = size.div_ceil(TAR_BLOCK) * TAR_BLOCK;
        let next_offset = data_start
            .checked_add(padded_size)
            .ok_or_else(|| EspError::Manifest("ustar entry size overflow".into()))?;
        if next_offset > raw.len() {
            return Err(EspError::Manifest(format!(
                "ustar entry {rel:?} payload truncated past end of archive"
            )));
        }
        let payload = raw[data_start..data_start + size].to_vec();
        if entries.insert(rel.clone(), payload).is_some() {
            return Err(EspError::Manifest(format!(
                "duplicate ustar archive entry {rel:?}"
            )));
        }
        offset = next_offset;
    }

    if !saw_eof {
        return Err(EspError::Manifest(
            "proof archive missing POSIX ustar EOF zero blocks".into(),
        ));
    }

    let summary_bytes = entries.get(PROOF_SUMMARY_FILE).ok_or_else(|| {
        EspError::Manifest(format!(
            "proof archive is missing required {PROOF_SUMMARY_FILE}"
        ))
    })?;
    let summary: ProofBundleSummary = serde_json::from_slice(summary_bytes)
        .map_err(|err| EspError::Manifest(format!("invalid {PROOF_SUMMARY_FILE} JSON: {err}")))?;
    if summary.format != PROOF_BUNDLE_FORMAT {
        return Err(EspError::Manifest(format!(
            "{PROOF_SUMMARY_FILE} has format {:?}, expected {:?}",
            summary.format, PROOF_BUNDLE_FORMAT
        )));
    }
    if summary.version != PROOF_BUNDLE_VERSION {
        return Err(EspError::Manifest(format!(
            "{PROOF_SUMMARY_FILE} has version {}, expected {}",
            summary.version, PROOF_BUNDLE_VERSION
        )));
    }
    if summary.files.is_empty() {
        return Err(EspError::Manifest(format!(
            "{PROOF_SUMMARY_FILE} lists 0 files"
        )));
    }

    let mut allowed_paths = BTreeSet::new();
    allowed_paths.insert(PROOF_SUMMARY_FILE.to_owned());
    allowed_paths.insert(PROOF_REPORT_HTML_FILE.to_owned());
    allowed_paths.insert(ARCHIVE_GAIA_PROOF_FILE.to_owned());

    let mut seen_summary_files = BTreeSet::new();
    let mut manifest_entry_sha: Option<String> = None;

    for entry in &summary.files {
        validate_clean_archive_rel_path(&entry.path)?;
        if !seen_summary_files.insert(entry.path.clone()) {
            return Err(EspError::Manifest(format!(
                "duplicate file entry {:?} in embedded {PROOF_SUMMARY_FILE}",
                entry.path
            )));
        }
        allowed_paths.insert(entry.path.clone());
        let bytes = entries.get(&entry.path).ok_or_else(|| {
            EspError::Manifest(format!(
                "proof archive missing checksummed file {:?}",
                entry.path
            ))
        })?;
        if bytes.len() as u64 != entry.size_bytes {
            return Err(EspError::Manifest(format!(
                "proof archive file {:?}: size mismatch (archive {}, summary {})",
                entry.path,
                bytes.len(),
                entry.size_bytes
            )));
        }
        let actual_sha = sha256_hex(bytes);
        if actual_sha != entry.sha256 {
            return Err(EspError::Manifest(format!(
                "proof archive file {:?}: sha256 mismatch (archive {actual_sha}, summary {})",
                entry.path, entry.sha256
            )));
        }
        if entry.path == PROOF_MANIFEST_FILE {
            manifest_entry_sha = Some(actual_sha);
        }
    }

    for required in [SOAK_GATE_FILE, BENCH_TABLE_MD_FILE, BENCH_TABLE_JSON_FILE] {
        if !seen_summary_files.contains(required) {
            return Err(EspError::Manifest(format!(
                "embedded {PROOF_SUMMARY_FILE} is missing required artifact {required:?}"
            )));
        }
    }

    for path in entries.keys() {
        if !allowed_paths.contains(path) {
            return Err(EspError::Manifest(format!(
                "proof archive contains unexpected unverified entry {path:?}"
            )));
        }
    }

    let soak: SoakGateReport = serde_json::from_slice(&entries[SOAK_GATE_FILE])
        .map_err(|err| EspError::Manifest(format!("invalid embedded {SOAK_GATE_FILE}: {err}")))?;
    if summary.pass && !soak.pass {
        return Err(EspError::Manifest(format!(
            "embedded {PROOF_SUMMARY_FILE} claims pass=true while {SOAK_GATE_FILE} has pass=false"
        )));
    }
    let bench: BenchTableReport =
        serde_json::from_slice(&entries[BENCH_TABLE_JSON_FILE]).map_err(|err| {
            EspError::Manifest(format!("invalid embedded {BENCH_TABLE_JSON_FILE}: {err}"))
        })?;
    if bench.format != BENCH_TABLE_FORMAT || bench.version != BENCH_TABLE_VERSION {
        return Err(EspError::Manifest(format!(
            "embedded {BENCH_TABLE_JSON_FILE} has unexpected schema {:?} v{}",
            bench.format, bench.version
        )));
    }
    if let Some(expected_manifest_sha) = &summary.manifest_sha256 {
        match manifest_entry_sha.as_deref() {
            Some(actual) if actual == expected_manifest_sha => {}
            Some(actual) => {
                return Err(EspError::Manifest(format!(
                    "embedded manifest_sha256 ({expected_manifest_sha}) does not match {PROOF_MANIFEST_FILE} ({actual})"
                )));
            }
            None => {
                return Err(EspError::Manifest(format!(
                    "embedded {PROOF_SUMMARY_FILE} declares manifest_sha256 without {PROOF_MANIFEST_FILE}"
                )));
            }
        }
    }

    let verification = ProofArchiveVerification {
        archive_path: archive_path.to_path_buf(),
        verified: true,
        pass: summary.pass,
        entry_count: entries.len(),
        size_bytes: raw.len() as u64,
        sha256: sha256_hex(&raw),
        has_report: entries.contains_key(PROOF_REPORT_HTML_FILE),
        has_gaia: entries.contains_key(ARCHIVE_GAIA_PROOF_FILE),
        summary,
    };
    Ok((verification, entries))
}

fn validate_empty_extract_dir(out_dir: &Path) -> Result<(), EspError> {
    if out_dir.as_os_str().is_empty()
        || out_dir
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(EspError::InvalidArg(format!(
            "refusing unsafe proof-extract out_dir {}",
            out_dir.display()
        )));
    }
    if let Some(parent) = out_dir.parent()
        && !parent.as_os_str().is_empty()
        && let Ok(meta) = std::fs::symlink_metadata(parent)
        && meta.file_type().is_symlink()
    {
        return Err(EspError::InvalidArg(format!(
            "refusing proof-extract out_dir {} under symlink parent {}",
            out_dir.display(),
            parent.display()
        )));
    }
    if let Ok(meta) = std::fs::symlink_metadata(out_dir) {
        if meta.file_type().is_symlink() {
            return Err(EspError::InvalidArg(format!(
                "refusing symlink proof-extract out_dir {}",
                out_dir.display()
            )));
        }
        if !meta.file_type().is_dir() {
            return Err(EspError::InvalidArg(format!(
                "proof-extract out_dir {} exists and is not a directory",
                out_dir.display()
            )));
        }
        let mut iter = std::fs::read_dir(out_dir)
            .map_err(|err| EspError::Io(format!("reading {}: {err}", out_dir.display())))?;
        if iter.next().is_some() {
            return Err(EspError::InvalidArg(format!(
                "refusing proof-extract into non-empty directory {}",
                out_dir.display()
            )));
        }
    }
    Ok(())
}

/// Fail-closed verifies `archive_path` via [`verify_proof_archive`], refuses symlinked, traversal,
/// or non-empty target collisions on `out_dir`, extracts every verified regular file cleanly, and
/// confirms [`verify_proof_bundle`] passes on `out_dir` before returning.
pub fn extract_proof_archive(
    archive_path: &Path,
    out_dir: &Path,
) -> Result<ProofArchiveExtraction, EspError> {
    validate_empty_extract_dir(out_dir)?;
    let (verification, entries) = parse_and_verify_archive(archive_path)?;

    std::fs::create_dir_all(out_dir)
        .map_err(|err| EspError::Io(format!("creating {}: {err}", out_dir.display())))?;

    for (rel, payload) in &entries {
        validate_clean_archive_rel_path(rel)?;
        let dest = out_dir.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| EspError::Io(format!("creating {}: {err}", parent.display())))?;
        }
        if std::fs::symlink_metadata(&dest).is_ok() {
            return Err(EspError::InvalidArg(format!(
                "refusing proof-extract collision at {}",
                dest.display()
            )));
        }
        std::fs::write(&dest, payload)
            .map_err(|err| EspError::Io(format!("writing {}: {err}", dest.display())))?;
    }

    // Confirm full extracted bundle passes verify_proof_bundle fail-closed!
    let verified_dir = verify_proof_bundle(out_dir)?;

    Ok(ProofArchiveExtraction {
        archive_path: archive_path.to_path_buf(),
        out_dir: out_dir.to_path_buf(),
        verified: true,
        pass: verified_dir.pass,
        extracted_count: entries.len(),
        archive_sha256: verification.sha256,
        has_report: verification.has_report,
        has_gaia: verification.has_gaia,
        summary: verified_dir,
    })
}

/// Fail-closed verifies `archive_path` via [`verify_proof_archive`] and renders a PR/release-ready
/// Markdown executive card summarizing archive SHA-256, soak verdict, diagnostics severity, and
/// the per-board FPS / AVG / P50 / P90 / P99 / MAX scorecard (strictly omitting `min`).
pub fn render_proof_archive_summary_md(
    archive_path: &Path,
) -> Result<ProofArchiveSummaryMd, EspError> {
    let (verification, entries) = parse_and_verify_archive(archive_path)?;

    let soak: SoakGateReport = serde_json::from_slice(&entries[SOAK_GATE_FILE])
        .map_err(|err| EspError::Manifest(format!("invalid embedded {SOAK_GATE_FILE}: {err}")))?;
    let bench: BenchTableReport =
        serde_json::from_slice(&entries[BENCH_TABLE_JSON_FILE]).map_err(|err| {
            EspError::Manifest(format!("invalid embedded {BENCH_TABLE_JSON_FILE}: {err}"))
        })?;
    let bench_md = render_bench_table(&bench, BenchTableFormat::Markdown)?;

    let cap_summary_key = format!("captures/{FLEET_CAPTURE_SUMMARY_FILE}");
    let diagnostics = if let Some(cap_bytes) = entries.get(&cap_summary_key) {
        let cap_summary: FleetCaptureSummary =
            serde_json::from_slice(cap_bytes).map_err(|err| {
                EspError::Manifest(format!("invalid embedded {cap_summary_key}: {err}"))
            })?;
        let mut logs = BTreeMap::new();
        for board in &cap_summary.boards {
            let log_key = format!("captures/{}", board.path);
            let raw = entries.get(&log_key).ok_or_else(|| {
                EspError::Manifest(format!("archive missing embedded capture log {log_key:?}"))
            })?;
            let text = String::from_utf8(raw.clone()).map_err(|err| {
                EspError::Manifest(format!("invalid UTF-8 in embedded {log_key:?}: {err}"))
            })?;
            logs.insert(board.path.clone(), text);
        }
        Some(analyze_capture_diagnostics_from_memory(
            Path::new("captures"),
            &cap_summary,
            &logs,
            &DiagnosticsConfig::default(),
        )?)
    } else {
        None
    };

    let archive_name = archive_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("proof-archive.tar");
    let passed_soak = soak.boards.iter().filter(|b| b.pass).count();
    let diag_text = match &diagnostics {
        Some(d) => format!(
            "{} ({} warn, {} fail)",
            d.severity.as_str().to_ascii_uppercase(),
            d.warn_count,
            d.fail_count
        ),
        None => "N/A".into(),
    };

    let mut md = String::new();
    let _ = writeln!(
        md,
        "## Hardware Proof Summary — {}\n",
        if verification.pass { "PASS" } else { "FAIL" }
    );
    let _ = writeln!(
        md,
        "- **Archive**: `{archive_name}` ({} bytes, {} entries)",
        verification.size_bytes, verification.entry_count
    );
    let _ = writeln!(md, "- **Archive SHA-256**: `{}`", verification.sha256);
    let _ = writeln!(
        md,
        "- **Soak Verdict**: **{}** ({passed_soak}/{} boards, {} lines, {} resets)",
        if soak.pass { "PASS" } else { "FAIL" },
        soak.board_count,
        verification.summary.total_lines,
        verification.summary.total_resets
    );
    let _ = writeln!(md, "- **Diagnostics**: **{diag_text}**");
    if let Some(m_sha) = &verification.summary.manifest_sha256 {
        let _ = writeln!(md, "- **Flash Manifest SHA-256**: `{m_sha}`");
    }
    let _ = writeln!(
        md,
        "- **Embedded Artifacts**: `{PROOF_REPORT_HTML_FILE}` ({}), `{ARCHIVE_GAIA_PROOF_FILE}` ({})\n",
        if verification.has_report {
            "present"
        } else {
            "absent"
        },
        if verification.has_gaia {
            "present"
        } else {
            "absent"
        }
    );
    md.push_str(&bench_md);

    if !verification.summary.failures.is_empty() {
        md.push_str("\n### Gate Failures\n");
        for msg in &verification.summary.failures {
            let _ = writeln!(md, "- {msg}");
        }
    }
    if let Some(d) = &diagnostics {
        let findings: Vec<String> = d
            .boards
            .iter()
            .flat_map(|b| {
                b.findings.iter().map(|f| {
                    format!(
                        "- `{}` [{}] {}: {}",
                        b.serial,
                        f.severity.as_str().to_ascii_uppercase(),
                        f.category,
                        f.message
                    )
                })
            })
            .collect();
        if !findings.is_empty() {
            md.push_str("\n### Diagnostics Findings\n");
            for line in findings {
                let _ = writeln!(md, "{line}");
            }
        }
    }

    Ok(ProofArchiveSummaryMd {
        archive_path: archive_path.to_path_buf(),
        archive_sha256: verification.sha256,
        archive_size_bytes: verification.size_bytes,
        verified: true,
        pass: verification.pass,
        soak_pass: soak.pass,
        diagnostics_severity: diagnostics.map(|d| d.severity),
        board_count: verification.summary.board_count,
        total_lines: verification.summary.total_lines,
        total_resets: verification.summary.total_resets,
        has_report: verification.has_report,
        has_gaia: verification.has_gaia,
        markdown: md,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::CaptureRecord;
    use crate::fleet_ops::{
        FLEET_CAPTURE_SUMMARY_FILE, FleetCaptureBoardSummary, FleetCaptureSummary,
    };
    use crate::proof::{ProofBundleConfig, build_proof_bundle};

    fn make_bundle(root: &Path) -> PathBuf {
        let cap_dir = root.join("cap");
        std::fs::create_dir_all(&cap_dir).unwrap();
        let rec = CaptureRecord {
            ts_ms: 1_000,
            seq: 1,
            port: "/dev/ttyACM2".into(),
            serial: Some("AA:BB:CC:00:00:01".into()),
            line: "dash: f=60 fps=52.0 min=2.5ms avg=19.2ms p50=15.0ms p90=25.0ms p99=27.0ms max=29.0ms die=48.0C tags=2 heap=32768B ur=0 drp=0".into(),
        };
        std::fs::write(
            cap_dir.join("aa-bb-cc-00-00-01.jsonl"),
            format!("{}\n", serde_json::to_string(&rec).unwrap()),
        )
        .unwrap();
        let summary = FleetCaptureSummary {
            out_dir: cap_dir.clone(),
            boards: vec![FleetCaptureBoardSummary {
                serial: "AA:BB:CC:00:00:01".into(),
                bound_image: Some("mcu-fw".into()),
                port: "/dev/ttyACM2".into(),
                path: "aa-bb-cc-00-00-01.jsonl".into(),
                lines: 1,
                reconnects: 0,
                duration_ms: 10_000,
                ok: true,
                error: None,
            }],
            total_lines: 1,
            total_reconnects: 0,
            ok: true,
        };
        std::fs::write(
            cap_dir.join(FLEET_CAPTURE_SUMMARY_FILE),
            serde_json::to_string_pretty(&summary).unwrap(),
        )
        .unwrap();
        let out_dir = root.join("bundle");
        build_proof_bundle(&cap_dir, &out_dir, &ProofBundleConfig::default()).unwrap();
        out_dir
    }

    #[test]
    fn archives_byte_reproducibly_and_verifies_ustar_archive() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = make_bundle(dir.path());
        let cfg = ProofArchiveConfig {
            include_report: true,
            include_gaia: true,
        };
        let tar_a = dir.path().join("proof-a.tar");
        let tar_b = dir.path().join("proof-b.tar");

        let rep_a = archive_proof_bundle(&bundle, &tar_a, &cfg).unwrap();
        let rep_b = archive_proof_bundle(&bundle, &tar_b, &cfg).unwrap();
        assert!(rep_a.pass && rep_a.verified);
        assert_eq!(rep_a.sha256, rep_b.sha256);
        assert_eq!(rep_a.size_bytes, rep_b.size_bytes);
        assert_eq!(
            std::fs::read(&tar_a).unwrap(),
            std::fs::read(&tar_b).unwrap()
        );
        assert!(rep_a.entries.contains(&PROOF_REPORT_HTML_FILE.to_owned()));
        assert!(rep_a.entries.contains(&ARCHIVE_GAIA_PROOF_FILE.to_owned()));

        let verified = verify_proof_archive(&tar_a).unwrap();
        assert!(verified.verified && verified.pass);
        assert!(verified.has_report && verified.has_gaia);
        assert_eq!(verified.sha256, rep_a.sha256);
        assert_eq!(verified.entry_count, rep_a.entry_count);

        // Extract archive into fresh dir -> verify_proof_bundle passes and collisions are refused.
        let extracted_dir = dir.path().join("extracted");
        let ext = extract_proof_archive(&tar_a, &extracted_dir).unwrap();
        assert!(ext.verified && ext.pass && ext.has_report && ext.has_gaia);
        assert_eq!(ext.extracted_count, rep_a.entry_count);
        assert_eq!(ext.archive_sha256, rep_a.sha256);
        assert!(extracted_dir.join(PROOF_REPORT_HTML_FILE).is_file());
        assert!(extracted_dir.join(ARCHIVE_GAIA_PROOF_FILE).is_file());
        assert!(verify_proof_bundle(&extracted_dir).unwrap().pass);

        // Re-extracting into the now non-empty dir must be refused fail-closed!
        assert!(extract_proof_archive(&tar_a, &extracted_dir).is_err());
        // Traversal out_dir must be refused fail-closed!
        assert!(extract_proof_archive(&tar_a, &dir.path().join("../escape-dir")).is_err());

        // PR/release-ready Markdown executive summary strictly omits `min` and verifies SHA-256.
        let card = render_proof_archive_summary_md(&tar_a).unwrap();
        assert!(card.verified && card.pass && card.soak_pass);
        assert_eq!(card.diagnostics_severity, Some(DiagnosticsSeverity::Ok));
        assert_eq!(card.archive_sha256, rep_a.sha256);
        assert!(card.markdown.contains("## Hardware Proof Summary — PASS"));
        assert!(card.markdown.contains(&rep_a.sha256));
        assert!(card.markdown.contains("| Board / Serial |"));
        assert!(
            !card.markdown.to_ascii_lowercase().contains("min"),
            "{}",
            card.markdown
        );
    }

    #[test]
    fn verify_proof_archive_rejects_tamper_traversal_and_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = make_bundle(dir.path());
        let tar_path = dir.path().join("proof.tar");
        archive_proof_bundle(&bundle, &tar_path, &ProofArchiveConfig::default()).unwrap();

        // 1. Flip one byte in payload -> checksum/SHA-256 verification fails closed!
        let mut tampered = std::fs::read(&tar_path).unwrap();
        // Flip a byte inside the first file's data block (offset 512).
        tampered[512] ^= 0x01;
        let bad_payload = dir.path().join("tampered-payload.tar");
        std::fs::write(&bad_payload, &tampered).unwrap();
        assert!(verify_proof_archive(&bad_payload).is_err());

        // 2. Hand-craft a ustar archive containing a symlink entry (typeflag = '2') -> rejected!
        let mut sym_tar = Vec::new();
        let mut hdr = [0u8; TAR_BLOCK];
        hdr[..8].copy_from_slice(b"evil-lnk");
        hdr[100..108].copy_from_slice(b"0000777\0");
        hdr[108..116].copy_from_slice(b"0000000\0");
        hdr[116..124].copy_from_slice(b"0000000\0");
        hdr[124..136].copy_from_slice(b"00000000000\0");
        hdr[136..148].copy_from_slice(b"00000000000\0");
        hdr[148..156].fill(b' ');
        hdr[156] = b'2'; // symlink!
        hdr[257..263].copy_from_slice(b"ustar\0");
        hdr[263..265].copy_from_slice(b"00");
        let sum: u32 = hdr.iter().map(|&b| u32::from(b)).sum();
        hdr[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        sym_tar.extend_from_slice(&hdr);
        sym_tar.resize(sym_tar.len() + TAR_BLOCK * 2, 0);
        let sym_path = dir.path().join("symlink-entry.tar");
        std::fs::write(&sym_path, &sym_tar).unwrap();
        let err = verify_proof_archive(&sym_path).unwrap_err();
        assert!(err.to_string().contains("non-regular-file"), "{err}");

        // 3. Hand-craft a ustar archive containing `../escape` -> rejected!
        let mut trav_tar = Vec::new();
        let mut hdr2 = [0u8; TAR_BLOCK];
        hdr2[..9].copy_from_slice(b"../escape");
        hdr2[100..108].copy_from_slice(b"0000644\0");
        hdr2[108..116].copy_from_slice(b"0000000\0");
        hdr2[116..124].copy_from_slice(b"0000000\0");
        hdr2[124..136].copy_from_slice(b"00000000000\0");
        hdr2[136..148].copy_from_slice(b"00000000000\0");
        hdr2[148..156].fill(b' ');
        hdr2[156] = b'0';
        hdr2[257..263].copy_from_slice(b"ustar\0");
        hdr2[263..265].copy_from_slice(b"00");
        let sum2: u32 = hdr2.iter().map(|&b| u32::from(b)).sum();
        hdr2[148..156].copy_from_slice(format!("{sum2:06o}\0 ").as_bytes());
        trav_tar.extend_from_slice(&hdr2);
        trav_tar.resize(trav_tar.len() + TAR_BLOCK * 2, 0);
        let trav_path = dir.path().join("trav.tar");
        std::fs::write(&trav_path, &trav_tar).unwrap();
        let err2 = verify_proof_archive(&trav_path).unwrap_err();
        assert!(err2.to_string().contains("disallowed"), "{err2}");

        // 4. Traversal on out_file refused before writing.
        assert!(
            archive_proof_bundle(
                &bundle,
                &dir.path().join("../escape.tar"),
                &ProofArchiveConfig::default()
            )
            .is_err()
        );
    }
}
