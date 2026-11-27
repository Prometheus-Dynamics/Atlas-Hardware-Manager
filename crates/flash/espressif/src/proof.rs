//! Self-contained, fail-closed proof bundle generator and verifier over a `fleet-capture` dir.
//!
//! [`build_proof_bundle`] evaluates soak health, renders cross-board benchmark tables (strictly
//! omitting `min`), copies every capture log (and optional Gaia `flash-manifest.json`), and writes
//! a deterministic `proof-summary.json` (`atlas.esp-proof-bundle` v1) containing exact SHA-256
//! checksums and byte sizes for every included file.
//!
//! [`verify_proof_bundle`] validates `proof-summary.json` and recomputes every file's size and
//! SHA-256 fail-closed, rejecting symlinks, path traversal, missing files, or tampered bytes.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::bench::{
    BENCH_TABLE_FORMAT, BENCH_TABLE_VERSION, BenchTableFormat, BenchTableReport, build_bench_table,
    render_bench_table,
};
use crate::capture::CaptureRecord;
use crate::fleet_ops::{FLEET_CAPTURE_SUMMARY_FILE, FleetCaptureSummary};
use crate::manifest::{load_manifest, sha256_hex};
use crate::soak::{SoakGateConfig, SoakGateReport, default_fail_patterns, evaluate_soak_gate};

/// Schema identifier for [`ProofBundleSummary`].
pub const PROOF_BUNDLE_FORMAT: &str = "atlas.esp-proof-bundle";
/// Schema version for [`ProofBundleSummary`].
pub const PROOF_BUNDLE_VERSION: u32 = 1;

/// Filename of the proof bundle summary manifest inside the bundle directory.
pub const PROOF_SUMMARY_FILE: &str = "proof-summary.json";
/// Filename of the soak-gate JSON report inside the bundle directory.
pub const SOAK_GATE_FILE: &str = "soak-gate.json";
/// Filename of the Markdown bench table inside the bundle directory.
pub const BENCH_TABLE_MD_FILE: &str = "bench-table.md";
/// Filename of the JSON bench table inside the bundle directory.
pub const BENCH_TABLE_JSON_FILE: &str = "bench-table.json";
/// Filename of the optional copied Gaia flash manifest inside the bundle directory.
pub const PROOF_MANIFEST_FILE: &str = "flash-manifest.json";

/// Configuration for [`build_proof_bundle`].
#[derive(Clone, Debug, PartialEq)]
pub struct ProofBundleConfig {
    pub min_duration_secs: Option<u64>,
    pub max_gap_ms: Option<u64>,
    pub max_resets: Option<u32>,
    pub min_fps: Option<f64>,
    pub fail_patterns: Vec<String>,
    pub manifest_path: Option<PathBuf>,
}

impl Default for ProofBundleConfig {
    fn default() -> Self {
        Self {
            min_duration_secs: None,
            max_gap_ms: None,
            max_resets: None,
            min_fps: None,
            fail_patterns: default_fail_patterns(),
            manifest_path: None,
        }
    }
}

/// One checksummed file recorded in [`ProofBundleSummary`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofBundleFileEntry {
    pub path: String,
    pub role: String,
    pub size_bytes: u64,
    pub sha256: String,
}

/// Top-level `proof-summary.json` (`atlas.esp-proof-bundle` v1) written into a proof bundle dir.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProofBundleSummary {
    pub format: String,
    pub version: u32,
    pub pass: bool,
    pub board_count: usize,
    pub total_lines: u64,
    pub total_resets: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_resets_limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_fps_limit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<String>,
    pub files: Vec<ProofBundleFileEntry>,
}

fn validate_safe_out_dir(path: &Path) -> Result<(), EspError> {
    if path.as_os_str().is_empty() {
        return Err(EspError::InvalidArg(
            "proof-bundle out_dir must not be empty".into(),
        ));
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(EspError::InvalidArg(format!(
            "refusing proof-bundle out_dir {} containing parent traversal (`..`)",
            path.display()
        )));
    }
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(EspError::InvalidArg(format!(
                "refusing symlink proof-bundle out_dir {}",
                path.display()
            )));
        }
        if !meta.file_type().is_dir() {
            return Err(EspError::InvalidArg(format!(
                "proof-bundle out_dir {} exists and is not a directory",
                path.display()
            )));
        }
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && let Ok(meta) = std::fs::symlink_metadata(parent)
        && meta.file_type().is_symlink()
    {
        return Err(EspError::InvalidArg(format!(
            "refusing proof-bundle out_dir {} under symlink parent {}",
            path.display(),
            parent.display()
        )));
    }
    Ok(())
}

fn validate_clean_relative_path(rel: &str) -> Result<PathBuf, EspError> {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') || rel.contains('\0') {
        return Err(EspError::Manifest(format!(
            "proof bundle entry path {rel:?} must be a clean relative path"
        )));
    }
    let path = Path::new(rel);
    let mut count = 0usize;
    for comp in path.components() {
        match comp {
            Component::Normal(_) => count += 1,
            _ => {
                return Err(EspError::Manifest(format!(
                    "proof bundle entry path {rel:?} contains disallowed path component"
                )));
            }
        }
    }
    if count == 0 {
        return Err(EspError::Manifest(
            "proof bundle entry path must not be empty".into(),
        ));
    }
    Ok(path.to_path_buf())
}

fn check_no_symlinks_under(base: &Path, rel: &Path) -> Result<PathBuf, EspError> {
    let mut cur = base.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        let meta = std::fs::symlink_metadata(&cur)
            .map_err(|err| EspError::Manifest(format!("cannot stat {}: {err}", cur.display())))?;
        if meta.file_type().is_symlink() {
            return Err(EspError::Manifest(format!(
                "refusing symlink inside proof bundle: {}",
                cur.display()
            )));
        }
    }
    let meta = std::fs::symlink_metadata(&cur)
        .map_err(|err| EspError::Manifest(format!("cannot stat {}: {err}", cur.display())))?;
    if !meta.file_type().is_file() {
        return Err(EspError::Manifest(format!(
            "proof bundle entry {} is not a regular file",
            cur.display()
        )));
    }
    Ok(cur)
}

fn write_checked_file(
    out_dir: &Path,
    rel: &str,
    role: &str,
    bytes: &[u8],
) -> Result<ProofBundleFileEntry, EspError> {
    let rel_path = validate_clean_relative_path(rel)?;
    let dest = out_dir.join(&rel_path);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| EspError::Io(format!("creating {}: {err}", parent.display())))?;
    }
    if let Ok(meta) = std::fs::symlink_metadata(&dest)
        && meta.file_type().is_symlink()
    {
        return Err(EspError::InvalidArg(format!(
            "refusing to overwrite symlink {}",
            dest.display()
        )));
    }
    std::fs::write(&dest, bytes)
        .map_err(|err| EspError::Io(format!("writing {}: {err}", dest.display())))?;
    Ok(ProofBundleFileEntry {
        path: rel.to_owned(),
        role: role.to_owned(),
        size_bytes: bytes.len() as u64,
        sha256: sha256_hex(bytes),
    })
}

fn count_rom_reset_lines(raw_jsonl: &str) -> u64 {
    let mut resets = 0u64;
    for raw_line in raw_jsonl.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(rec) = serde_json::from_str::<CaptureRecord>(trimmed) {
            let lower = rec.line.to_ascii_lowercase();
            if lower.contains("rst:0x")
                || lower.contains("watchdog reset")
                || lower.contains("sw_cpu_reset")
                || lower.contains("tg0wdt_sys_reset")
                || lower.contains("tg1wdt_sys_reset")
                || lower.contains("rtc_wdt_reset")
            {
                resets += 1;
            }
        }
    }
    resets
}

/// Builds a self-contained verifiable proof bundle in `out_dir` from `capture_dir`.
///
/// Refuses symlinks and path traversal on `capture_dir`, `out_dir`, optional `manifest_path`, and
/// every captured `.jsonl` file. Writes `soak-gate.json`, `bench-table.md`, `bench-table.json`,
/// copied capture logs under `captures/`, optional `flash-manifest.json`, and `proof-summary.json`.
pub fn build_proof_bundle(
    capture_dir: &Path,
    out_dir: &Path,
    config: &ProofBundleConfig,
) -> Result<ProofBundleSummary, EspError> {
    if let Some(min_fps) = config.min_fps
        && (!min_fps.is_finite() || min_fps < 0.0)
    {
        return Err(EspError::InvalidArg(
            "min_fps must be a finite non-negative number".into(),
        ));
    }
    validate_safe_out_dir(out_dir)?;

    let soak_cfg = SoakGateConfig {
        min_duration_secs: config.min_duration_secs,
        max_gap_ms: config.max_gap_ms,
        fail_patterns: if config.fail_patterns.is_empty() {
            default_fail_patterns()
        } else {
            config.fail_patterns.clone()
        },
        ..SoakGateConfig::default()
    };
    let soak = evaluate_soak_gate(capture_dir, &soak_cfg)?;
    let bench = build_bench_table(capture_dir)?;
    let bench_md = render_bench_table(&bench, BenchTableFormat::Markdown)?;
    let bench_json = render_bench_table(&bench, BenchTableFormat::Json)?;
    let soak_json = serde_json::to_string_pretty(&soak)
        .map_err(|err| EspError::Io(format!("serializing soak-gate JSON: {err}")))?;

    // Read capture summary & verify every capture file before writing bundle.
    let cap_summary_path = capture_dir.join(FLEET_CAPTURE_SUMMARY_FILE);
    let cap_summary_bytes = std::fs::read(&cap_summary_path)
        .map_err(|err| EspError::Io(format!("reading {}: {err}", cap_summary_path.display())))?;
    let cap_summary: FleetCaptureSummary = serde_json::from_slice(&cap_summary_bytes)
        .map_err(|err| EspError::Manifest(format!("invalid capture summary JSON: {err}")))?;

    // Optional Gaia flash-manifest.json check & read.
    let manifest_bytes = if let Some(m_path) = &config.manifest_path {
        let meta = std::fs::symlink_metadata(m_path).map_err(|err| {
            EspError::Manifest(format!("cannot stat {}: {err}", m_path.display()))
        })?;
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            return Err(EspError::Manifest(format!(
                "manifest {} must be a regular non-symlink file",
                m_path.display()
            )));
        }
        // Validate gaia.flash-manifest v1 schema fail-closed.
        let _ = load_manifest(m_path)?;
        Some(
            std::fs::read(m_path)
                .map_err(|err| EspError::Io(format!("reading {}: {err}", m_path.display())))?,
        )
    } else {
        None
    };

    std::fs::create_dir_all(out_dir)
        .map_err(|err| EspError::Io(format!("creating {}: {err}", out_dir.display())))?;

    let mut files = Vec::new();
    files.push(write_checked_file(
        out_dir,
        SOAK_GATE_FILE,
        "soak-gate",
        format!("{soak_json}\n").as_bytes(),
    )?);
    files.push(write_checked_file(
        out_dir,
        BENCH_TABLE_MD_FILE,
        "bench-table-md",
        bench_md.as_bytes(),
    )?);
    files.push(write_checked_file(
        out_dir,
        BENCH_TABLE_JSON_FILE,
        "bench-table-json",
        format!("{bench_json}\n").as_bytes(),
    )?);
    files.push(write_checked_file(
        out_dir,
        &format!("captures/{FLEET_CAPTURE_SUMMARY_FILE}"),
        "capture-summary",
        &cap_summary_bytes,
    )?);

    let mut total_resets = 0u64;
    for board in &cap_summary.boards {
        let src_path = capture_dir.join(&board.path);
        let raw_bytes = std::fs::read(&src_path)
            .map_err(|err| EspError::Io(format!("reading {}: {err}", src_path.display())))?;
        let raw_text = String::from_utf8_lossy(&raw_bytes);
        let rom_resets = count_rom_reset_lines(&raw_text);
        let board_resets = u64::from(board.reconnects).max(rom_resets);
        total_resets = total_resets.saturating_add(board_resets);
        files.push(write_checked_file(
            out_dir,
            &format!("captures/{}", board.path),
            "capture-log",
            &raw_bytes,
        )?);
    }

    let manifest_sha256 = if let Some(bytes) = manifest_bytes {
        let entry = write_checked_file(out_dir, PROOF_MANIFEST_FILE, "flash-manifest", &bytes)?;
        let sha = entry.sha256.clone();
        files.push(entry);
        Some(sha)
    } else {
        None
    };

    files.sort_by(|a, b| a.path.cmp(&b.path));

    let mut failures = Vec::new();
    if !soak.pass {
        for msg in &soak.summary_failures {
            failures.push(format!("soak-gate summary: {msg}"));
        }
        for b in &soak.boards {
            for msg in &b.failures {
                failures.push(format!("soak-gate {}: {msg}", b.serial));
            }
        }
        if failures.is_empty() {
            failures.push("soak-gate failed".into());
        }
    }
    if let Some(max_r) = config.max_resets
        && total_resets > u64::from(max_r)
    {
        failures.push(format!(
            "total resets ({total_resets}) exceeds max_resets limit ({max_r})"
        ));
    }
    if let Some(min_fps) = config.min_fps {
        for row in &bench.rows {
            match row.fps_avg {
                Some(fps) if fps >= min_fps => {}
                Some(fps) => failures.push(format!(
                    "board {}: fps_avg ({fps:.2}) is below min_fps ({min_fps:.2})",
                    row.serial
                )),
                None => failures.push(format!(
                    "board {}: no FPS telemetry parsed (required min_fps {min_fps:.2})",
                    row.serial
                )),
            }
        }
    }

    let pass = soak.pass && failures.is_empty();
    let summary = ProofBundleSummary {
        format: PROOF_BUNDLE_FORMAT.into(),
        version: PROOF_BUNDLE_VERSION,
        pass,
        board_count: soak.board_count,
        total_lines: soak.total_lines,
        total_resets,
        max_resets_limit: config.max_resets,
        min_fps_limit: config.min_fps,
        manifest_sha256,
        failures,
        files,
    };

    let summary_json = serde_json::to_string_pretty(&summary)
        .map_err(|err| EspError::Io(format!("serializing proof-summary JSON: {err}")))?;
    let summary_dest = out_dir.join(PROOF_SUMMARY_FILE);
    if let Ok(meta) = std::fs::symlink_metadata(&summary_dest)
        && meta.file_type().is_symlink()
    {
        return Err(EspError::InvalidArg(format!(
            "refusing to overwrite symlink {}",
            summary_dest.display()
        )));
    }
    std::fs::write(&summary_dest, format!("{summary_json}\n"))
        .map_err(|err| EspError::Io(format!("writing {}: {err}", summary_dest.display())))?;

    Ok(summary)
}

/// Fail-closed verification of a proof bundle directory created by [`build_proof_bundle`].
///
/// Rejects symlinks, path traversal, schema/version mismatches, duplicate/missing required
/// artifacts, soak-verdict or manifest-hash inconsistencies, and any size or SHA-256 mismatch on
/// any file listed in `proof-summary.json`.
pub fn verify_proof_bundle(bundle_dir: &Path) -> Result<ProofBundleSummary, EspError> {
    if bundle_dir.as_os_str().is_empty()
        || bundle_dir
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(EspError::InvalidArg(format!(
            "refusing unsafe proof bundle dir {}",
            bundle_dir.display()
        )));
    }
    let dir_meta = std::fs::symlink_metadata(bundle_dir).map_err(|err| {
        EspError::Manifest(format!(
            "cannot stat proof bundle dir {}: {err}",
            bundle_dir.display()
        ))
    })?;
    if dir_meta.file_type().is_symlink() || !dir_meta.file_type().is_dir() {
        return Err(EspError::Manifest(format!(
            "proof bundle dir {} must be a real non-symlink directory",
            bundle_dir.display()
        )));
    }

    let summary_path = check_no_symlinks_under(bundle_dir, Path::new(PROOF_SUMMARY_FILE))?;
    let raw_summary = std::fs::read_to_string(&summary_path)
        .map_err(|err| EspError::Io(format!("reading {}: {err}", summary_path.display())))?;
    let summary: ProofBundleSummary = serde_json::from_str(&raw_summary)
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

    let mut seen_paths = BTreeSet::new();
    let mut soak_bytes: Option<Vec<u8>> = None;
    let mut bench_json_bytes: Option<Vec<u8>> = None;
    let mut manifest_entry_sha: Option<String> = None;

    for entry in &summary.files {
        let rel = validate_clean_relative_path(&entry.path)?;
        if !seen_paths.insert(entry.path.clone()) {
            return Err(EspError::Manifest(format!(
                "duplicate file entry {:?} in {PROOF_SUMMARY_FILE}",
                entry.path
            )));
        }
        let full = check_no_symlinks_under(bundle_dir, &rel)?;
        let bytes = std::fs::read(&full)
            .map_err(|err| EspError::Io(format!("reading {}: {err}", full.display())))?;
        if bytes.len() as u64 != entry.size_bytes {
            return Err(EspError::Manifest(format!(
                "proof bundle file {:?}: size mismatch (disk {}, summary {})",
                entry.path,
                bytes.len(),
                entry.size_bytes
            )));
        }
        let actual_sha = sha256_hex(&bytes);
        if actual_sha != entry.sha256 {
            return Err(EspError::Manifest(format!(
                "proof bundle file {:?}: sha256 mismatch (disk {actual_sha}, summary {})",
                entry.path, entry.sha256
            )));
        }
        if entry.path == SOAK_GATE_FILE {
            soak_bytes = Some(bytes);
        } else if entry.path == BENCH_TABLE_JSON_FILE {
            bench_json_bytes = Some(bytes);
        } else if entry.path == PROOF_MANIFEST_FILE {
            manifest_entry_sha = Some(actual_sha);
        }
    }

    for required in [SOAK_GATE_FILE, BENCH_TABLE_MD_FILE, BENCH_TABLE_JSON_FILE] {
        if !seen_paths.contains(required) {
            return Err(EspError::Manifest(format!(
                "{PROOF_SUMMARY_FILE} is missing required artifact {required:?}"
            )));
        }
    }

    if let Some(raw_soak) = soak_bytes {
        let soak: SoakGateReport = serde_json::from_slice(&raw_soak)
            .map_err(|err| EspError::Manifest(format!("invalid {SOAK_GATE_FILE} JSON: {err}")))?;
        if summary.pass && !soak.pass {
            return Err(EspError::Manifest(format!(
                "{PROOF_SUMMARY_FILE} claims pass=true while {SOAK_GATE_FILE} has pass=false"
            )));
        }
    }

    if let Some(raw_bench) = bench_json_bytes {
        let bench: BenchTableReport = serde_json::from_slice(&raw_bench).map_err(|err| {
            EspError::Manifest(format!("invalid {BENCH_TABLE_JSON_FILE} JSON: {err}"))
        })?;
        if bench.format != BENCH_TABLE_FORMAT || bench.version != BENCH_TABLE_VERSION {
            return Err(EspError::Manifest(format!(
                "{BENCH_TABLE_JSON_FILE} has unexpected schema {:?} v{}",
                bench.format, bench.version
            )));
        }
    }

    if let Some(expected_manifest_sha) = &summary.manifest_sha256 {
        match manifest_entry_sha.as_deref() {
            Some(actual) if actual == expected_manifest_sha => {}
            Some(actual) => {
                return Err(EspError::Manifest(format!(
                    "{PROOF_SUMMARY_FILE} manifest_sha256 ({expected_manifest_sha}) does not match {PROOF_MANIFEST_FILE} ({actual})"
                )));
            }
            None => {
                return Err(EspError::Manifest(format!(
                    "{PROOF_SUMMARY_FILE} declares manifest_sha256 without {PROOF_MANIFEST_FILE} in files"
                )));
            }
        }
    }

    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet_ops::FleetCaptureBoardSummary;
    use crate::image_check::synthetic_esp_merged;
    use crate::manifest::{FLASH_MANIFEST_FILE, crc32c};

    fn make_capture_and_manifest(
        lines: &[&str],
        reconnects: u32,
    ) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let cap_dir = dir.path().join("cap");
        std::fs::create_dir_all(&cap_dir).unwrap();
        let mut raw = String::new();
        for (idx, line) in lines.iter().enumerate() {
            let rec = CaptureRecord {
                ts_ms: 1_000 + (idx as u64) * 1_000,
                seq: (idx as u64) + 1,
                port: "/dev/ttyACM2".into(),
                serial: Some("AA:BB:CC:00:00:01".into()),
                line: (*line).into(),
            };
            raw.push_str(&serde_json::to_string(&rec).unwrap());
            raw.push('\n');
        }
        std::fs::write(cap_dir.join("aa-bb-cc-00-00-01.jsonl"), raw).unwrap();
        let summary = FleetCaptureSummary {
            out_dir: cap_dir.clone(),
            boards: vec![FleetCaptureBoardSummary {
                serial: "AA:BB:CC:00:00:01".into(),
                bound_image: Some("mcu-fw".into()),
                port: "/dev/ttyACM2".into(),
                path: "aa-bb-cc-00-00-01.jsonl".into(),
                lines: lines.len() as u64,
                reconnects,
                duration_ms: 10_000,
                ok: true,
                error: None,
            }],
            total_lines: lines.len() as u64,
            total_reconnects: reconnects,
            ok: true,
        };
        std::fs::write(
            cap_dir.join(FLEET_CAPTURE_SUMMARY_FILE),
            serde_json::to_string_pretty(&summary).unwrap(),
        )
        .unwrap();

        let rel_dir = dir.path().join("release");
        std::fs::create_dir_all(rel_dir.join("images")).unwrap();
        let bin = synthetic_esp_merged("esp32c3", b"proof");
        std::fs::write(rel_dir.join("images/fw.bin"), &bin).unwrap();
        let manifest = serde_json::json!({
            "format": "gaia.flash-manifest",
            "version": 1,
            "product": "test-proof-fleet",
            "image_count": 1,
            "images": [{
                "name": "mcu-fw",
                "chip": "esp32c3",
                "image_format": "esp-merged",
                "flash_offset_hex": "0x0",
                "image_path": "images/fw.bin",
                "size_bytes": bin.len(),
                "sha256": sha256_hex(&bin),
                "crc32c": format!("{:08x}", crc32c(&bin)),
            }]
        });
        let manifest_path = rel_dir.join(FLASH_MANIFEST_FILE);
        std::fs::write(
            &manifest_path,
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();
        (dir, cap_dir, manifest_path)
    }

    #[test]
    fn builds_and_verifies_self_contained_proof_bundle_omitting_min() {
        let (dir, cap_dir, manifest_path) = make_capture_and_manifest(
            &[
                "dash: f=60 fps=50.0 min=3.0ms avg=20000us p50=15000us p90=30000us p99=32000us max=35000us tags=2 heap=32768B underrun=false",
                "dash: f=120 fps=52.0 min=2.5ms avg=19000us p50=14000us p90=29000us p99=33000us max=34000us tags=2 heap=32768B underrun=false",
            ],
            0,
        );
        let out_dir = dir.path().join("bundle");
        let cfg = ProofBundleConfig {
            min_duration_secs: Some(10),
            max_gap_ms: Some(5_000),
            max_resets: Some(0),
            min_fps: Some(45.0),
            manifest_path: Some(manifest_path),
            ..ProofBundleConfig::default()
        };
        let built = build_proof_bundle(&cap_dir, &out_dir, &cfg).unwrap();
        assert!(built.pass, "{built:?}");
        assert_eq!(built.format, PROOF_BUNDLE_FORMAT);
        assert_eq!(built.version, PROOF_BUNDLE_VERSION);
        assert_eq!(built.total_resets, 0);
        assert!(built.manifest_sha256.is_some());
        assert_eq!(built.files.len(), 6);

        let verified = verify_proof_bundle(&out_dir).unwrap();
        assert_eq!(verified, built);

        // Strictly verify `min` never appears in generated bench/soak/summary artifacts.
        for artifact in [SOAK_GATE_FILE, BENCH_TABLE_JSON_FILE, PROOF_SUMMARY_FILE] {
            let content = std::fs::read_to_string(out_dir.join(artifact)).unwrap();
            assert!(!content.contains("\"min\""), "{artifact}: {content}");
            assert!(!content.contains("\"min_ms\""), "{artifact}: {content}");
        }
        let md = std::fs::read_to_string(out_dir.join(BENCH_TABLE_MD_FILE)).unwrap();
        assert!(!md.to_ascii_lowercase().contains("min"), "{md}");
    }

    #[test]
    fn enforces_max_resets_and_min_fps_gates() {
        let (dir, cap_dir, _) = make_capture_and_manifest(
            &[
                "rst:0x1 (POWERON),boot:0x8",
                "heartbeat: f=60 fps=18.0 avg=55.0ms p50=50.0ms p90=60.0ms p99=62.0ms max=65.0ms",
            ],
            1,
        );
        let out_dir = dir.path().join("bundle-fail");
        let cfg = ProofBundleConfig {
            max_resets: Some(0),
            min_fps: Some(24.0),
            ..ProofBundleConfig::default()
        };
        let built = build_proof_bundle(&cap_dir, &out_dir, &cfg).unwrap();
        assert!(!built.pass);
        assert_eq!(built.total_resets, 1);
        let joined = built.failures.join(" | ");
        assert!(joined.contains("max_resets"), "{joined}");
        assert!(joined.contains("min_fps"), "{joined}");
        // Even a failing proof bundle is cryptographically verifiable!
        assert_eq!(verify_proof_bundle(&out_dir).unwrap(), built);

        // Forging `pass: true` in proof-summary.json while soak-gate.json has `pass: false`
        // must be rejected fail-closed.
        let (dir2, cap_dir2, _) = make_capture_and_manifest(&["Guru Meditation Error: panic"], 0);
        let soak_fail_dir = dir2.path().join("soak-fail");
        let built_fail =
            build_proof_bundle(&cap_dir2, &soak_fail_dir, &ProofBundleConfig::default()).unwrap();
        assert!(!built_fail.pass);
        let summary_path = soak_fail_dir.join(PROOF_SUMMARY_FILE);
        let mut forged = built_fail;
        forged.pass = true;
        std::fs::write(
            &summary_path,
            serde_json::to_string_pretty(&forged).unwrap(),
        )
        .unwrap();
        let err = verify_proof_bundle(&soak_fail_dir).unwrap_err();
        assert!(err.to_string().contains("pass=true"), "{err}");
    }

    #[test]
    fn verify_proof_bundle_catches_tamper_traversal_and_symlinks() {
        let (dir, cap_dir, _) = make_capture_and_manifest(
            &["dash: f=60 fps=50.0 avg=20.0ms p50=15.0ms p90=25.0ms p99=28.0ms max=30.0ms"],
            0,
        );
        // Traversal in out_dir refused before writing.
        assert!(
            build_proof_bundle(
                &cap_dir,
                &dir.path().join("../escape"),
                &ProofBundleConfig::default()
            )
            .is_err()
        );

        let out_dir = dir.path().join("bundle");
        build_proof_bundle(&cap_dir, &out_dir, &ProofBundleConfig::default()).unwrap();
        assert!(verify_proof_bundle(&out_dir).is_ok());

        // Tamper one byte in bench-table.md -> verify fails closed.
        let md_path = out_dir.join(BENCH_TABLE_MD_FILE);
        let orig = std::fs::read_to_string(&md_path).unwrap();
        std::fs::write(&md_path, format!("{orig}tampered")).unwrap();
        assert!(verify_proof_bundle(&out_dir).is_err());
        std::fs::write(&md_path, orig).unwrap();
        assert!(verify_proof_bundle(&out_dir).is_ok());

        // Symlinked file inside bundle -> verify fails closed.
        #[cfg(unix)]
        {
            let target = dir.path().join("external.md");
            std::fs::write(&target, std::fs::read(&md_path).unwrap()).unwrap();
            std::fs::remove_file(&md_path).unwrap();
            std::os::unix::fs::symlink(&target, &md_path).unwrap();
            let err = verify_proof_bundle(&out_dir).unwrap_err();
            assert!(err.to_string().contains("symlink"), "{err}");
        }
    }
}
