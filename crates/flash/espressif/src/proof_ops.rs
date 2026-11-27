//! Proof-bundle directory cataloging (`list_proof_bundles`) and Gaia hardware-proof export
//! (`export_gaia_hardware_proof`).
//!
//! Both operations are strictly fail-closed: they reject symlinks and path traversal (`..`),
//! cryptographically verify SHA-256 checksums via [`verify_proof_bundle`], and strictly omit
//! `min` latency everywhere (surfacing only FPS and AVG/P50/P90/P99/MAX latency, tags, and heap).

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::bench::{BenchTableReport, BenchTableRow};
use crate::manifest::sha256_hex;
use crate::proof::{
    BENCH_TABLE_JSON_FILE, PROOF_SUMMARY_FILE, SOAK_GATE_FILE, verify_proof_bundle,
};
use crate::soak::SoakGateReport;

/// Schema identifier for serialized [`ProofBundleListReport`].
pub const PROOF_LIST_FORMAT: &str = "atlas.esp-proof-list";
/// Schema version for [`ProofBundleListReport`].
pub const PROOF_LIST_VERSION: u32 = 1;

/// Schema identifier for [`GaiaHardwareProof`] exported for Gaia hardware-proof ingest.
pub const GAIA_HARDWARE_PROOF_FORMAT: &str = "gaia.hardware-proof";
/// Schema version for [`GaiaHardwareProof`].
pub const GAIA_HARDWARE_PROOF_VERSION: u32 = 1;

/// One proof bundle directory summarized by [`list_proof_bundles`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProofBundleListEntry {
    pub name: String,
    pub path: PathBuf,
    pub modified_ms: u64,
    pub verified: bool,
    pub pass: bool,
    pub device_count: usize,
    pub total_lines: u64,
    pub total_resets: u64,
    pub file_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aggregate_fps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Catalog of proof bundles under a directory, sorted newest-first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProofBundleListReport {
    pub format: String,
    pub version: u32,
    pub dir: PathBuf,
    pub count: usize,
    pub verified_pass_count: usize,
    pub bundles: Vec<ProofBundleListEntry>,
}

/// Per-device telemetry & soak verdict inside [`GaiaHardwareProof`] (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GaiaHardwareProofDevice {
    pub serial: String,
    pub port: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound_image: Option<String>,
    pub soak_pass: bool,
    pub lines: u64,
    pub reconnects: u32,
    pub duration_ms: u64,
    pub max_gap_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps_avg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps_latest: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p50_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p90_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p99_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags_latest: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heap_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<String>,
}

/// Gaia-ingestible hardware proof JSON exported from a verified proof bundle.
///
/// Strictly omits `min` latency everywhere.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GaiaHardwareProof {
    pub format: String,
    pub version: u32,
    pub pass: bool,
    pub verified: bool,
    pub bundle_dir: PathBuf,
    pub proof_summary_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_sha256: Option<String>,
    pub device_count: usize,
    pub passed_device_count: usize,
    pub total_lines: u64,
    pub total_resets: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aggregate_fps: Option<f64>,
    pub devices: Vec<GaiaHardwareProofDevice>,
    pub sha256_checksums: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<String>,
}

fn round2(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

fn validate_no_traversal(path: &Path, label: &str) -> Result<(), EspError> {
    if path.as_os_str().is_empty() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(EspError::InvalidArg(format!(
            "refusing unsafe {label} path {}",
            path.display()
        )));
    }
    Ok(())
}

fn validate_safe_out_file(path: &Path) -> Result<(), EspError> {
    validate_no_traversal(path, "gaia hardware proof output")?;
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(EspError::InvalidArg(format!(
                "refusing to write through symlink {}",
                path.display()
            )));
        }
        if meta.file_type().is_dir() {
            return Err(EspError::InvalidArg(format!(
                "output path {} is a directory",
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
            "refusing to write under symlink parent {}",
            parent.display()
        )));
    }
    Ok(())
}

fn modified_ms_for(path: &Path) -> u64 {
    std::fs::symlink_metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn aggregate_fps_from_rows(rows: &[BenchTableRow]) -> Option<f64> {
    let mut sum = 0.0;
    let mut count = 0usize;
    for row in rows {
        if let Some(fps) = row.fps_avg
            && fps.is_finite()
        {
            sum += fps;
            count += 1;
        }
    }
    if count == 0 {
        None
    } else {
        Some(round2(sum / count as f64))
    }
}

/// Fail-closed listing of proof bundle subdirectories under `dir`, sorted newest-first.
///
/// Refuses parent traversal (`..`), symlinked `dir`, or any symlink entry inside `dir`.
/// Each subdirectory containing `proof-summary.json` is verified via [`verify_proof_bundle`];
/// tampered bundles are surfaced with `verified = false, pass = false` and their exact error.
pub fn list_proof_bundles(dir: &Path) -> Result<ProofBundleListReport, EspError> {
    validate_no_traversal(dir, "proof bundles dir")?;
    let meta = std::fs::symlink_metadata(dir).map_err(|err| {
        EspError::Manifest(format!(
            "cannot stat proof bundles dir {}: {err}",
            dir.display()
        ))
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Err(EspError::Manifest(format!(
            "proof bundles dir {} must be a real non-symlink directory",
            dir.display()
        )));
    }

    let entries = std::fs::read_dir(dir)
        .map_err(|err| EspError::Io(format!("reading {}: {err}", dir.display())))?;
    let mut bundles = Vec::new();

    for entry_res in entries {
        let entry =
            entry_res.map_err(|err| EspError::Io(format!("iterating {}: {err}", dir.display())))?;
        let ft = entry
            .file_type()
            .map_err(|err| EspError::Io(format!("stat {}: {err}", entry.path().display())))?;
        if ft.is_symlink() {
            return Err(EspError::Manifest(format!(
                "refusing symlink inside proof bundles dir: {}",
                entry.path().display()
            )));
        }
        if !ft.is_dir() {
            continue;
        }
        let sub_path = entry.path();
        let summary_path = sub_path.join(PROOF_SUMMARY_FILE);
        match std::fs::symlink_metadata(&summary_path) {
            Ok(sm) if sm.file_type().is_symlink() => {
                return Err(EspError::Manifest(format!(
                    "refusing symlink proof summary {}",
                    summary_path.display()
                )));
            }
            Ok(sm) if sm.file_type().is_file() => {}
            _ => continue,
        }

        let name = entry.file_name().to_string_lossy().into_owned();
        let modified_ms = modified_ms_for(&summary_path).max(modified_ms_for(&sub_path));
        match verify_proof_bundle(&sub_path) {
            Ok(summary) => {
                let bench_path = sub_path.join(BENCH_TABLE_JSON_FILE);
                let aggregate_fps = std::fs::read_to_string(&bench_path)
                    .ok()
                    .and_then(|raw| serde_json::from_str::<BenchTableReport>(&raw).ok())
                    .and_then(|b| aggregate_fps_from_rows(&b.rows));
                bundles.push(ProofBundleListEntry {
                    name,
                    path: sub_path,
                    modified_ms,
                    verified: true,
                    pass: summary.pass,
                    device_count: summary.board_count,
                    total_lines: summary.total_lines,
                    total_resets: summary.total_resets,
                    file_count: summary.files.len(),
                    aggregate_fps,
                    manifest_sha256: summary.manifest_sha256,
                    error: if summary.pass {
                        None
                    } else {
                        summary.failures.first().cloned()
                    },
                });
            }
            Err(err) => {
                bundles.push(ProofBundleListEntry {
                    name,
                    path: sub_path,
                    modified_ms,
                    verified: false,
                    pass: false,
                    device_count: 0,
                    total_lines: 0,
                    total_resets: 0,
                    file_count: 0,
                    aggregate_fps: None,
                    manifest_sha256: None,
                    error: Some(err.to_string()),
                });
            }
        }
    }

    bundles.sort_by(|a, b| {
        b.modified_ms
            .cmp(&a.modified_ms)
            .then_with(|| b.name.cmp(&a.name))
    });
    let count = bundles.len();
    let verified_pass_count = bundles.iter().filter(|b| b.verified && b.pass).count();

    Ok(ProofBundleListReport {
        format: PROOF_LIST_FORMAT.into(),
        version: PROOF_LIST_VERSION,
        dir: dir.to_path_buf(),
        count,
        verified_pass_count,
        bundles,
    })
}

fn device_lookup_key(serial: &str, port: &str) -> String {
    let s = serial.trim();
    if !s.is_empty() && s != "-" {
        format!("serial:{}", s.to_ascii_lowercase())
    } else {
        format!("port:{}", port.trim())
    }
}

/// Fail-closed verifies `bundle_dir` via [`verify_proof_bundle`] and exports a Gaia-compatible
/// hardware-proof JSON summary (optionally writing it safely to `out_path`).
///
/// Strictly omits `min` latency everywhere.
pub fn export_gaia_hardware_proof(
    bundle_dir: &Path,
    out_path: Option<&Path>,
) -> Result<GaiaHardwareProof, EspError> {
    if let Some(out) = out_path {
        validate_safe_out_file(out)?;
    }

    // Fail-closed SHA-256 + symlink + traversal + soak-verdict verification first.
    let summary = verify_proof_bundle(bundle_dir)?;

    let summary_bytes = std::fs::read(bundle_dir.join(PROOF_SUMMARY_FILE)).map_err(|err| {
        EspError::Io(format!(
            "reading {}: {err}",
            bundle_dir.join(PROOF_SUMMARY_FILE).display()
        ))
    })?;
    let proof_summary_sha256 = sha256_hex(&summary_bytes);

    let soak_raw = std::fs::read_to_string(bundle_dir.join(SOAK_GATE_FILE)).map_err(|err| {
        EspError::Io(format!(
            "reading {}: {err}",
            bundle_dir.join(SOAK_GATE_FILE).display()
        ))
    })?;
    let soak: SoakGateReport = serde_json::from_str(&soak_raw)
        .map_err(|err| EspError::Manifest(format!("invalid {SOAK_GATE_FILE} JSON: {err}")))?;

    let bench_raw =
        std::fs::read_to_string(bundle_dir.join(BENCH_TABLE_JSON_FILE)).map_err(|err| {
            EspError::Io(format!(
                "reading {}: {err}",
                bundle_dir.join(BENCH_TABLE_JSON_FILE).display()
            ))
        })?;
    let bench: BenchTableReport = serde_json::from_str(&bench_raw).map_err(|err| {
        EspError::Manifest(format!("invalid {BENCH_TABLE_JSON_FILE} JSON: {err}"))
    })?;

    let bench_by_key: BTreeMap<String, &BenchTableRow> = bench
        .rows
        .iter()
        .map(|row| (device_lookup_key(&row.serial, &row.port), row))
        .collect();

    let mut devices = Vec::with_capacity(soak.boards.len());
    for board in &soak.boards {
        let key = device_lookup_key(&board.serial, &board.port);
        let row = bench_by_key.get(&key).copied();
        let tel = board.telemetry.as_ref();
        devices.push(GaiaHardwareProofDevice {
            serial: board.serial.clone(),
            port: board.port.clone(),
            bound_image: row.and_then(|r| r.bound_image.clone()),
            soak_pass: board.pass,
            lines: board.lines,
            reconnects: board.reconnects,
            duration_ms: board.duration_ms,
            max_gap_ms: board.max_gap_ms,
            fps_avg: row
                .and_then(|r| r.fps_avg)
                .or_else(|| tel.and_then(|t| t.fps_avg)),
            fps_latest: row
                .and_then(|r| r.fps_latest)
                .or_else(|| tel.and_then(|t| t.fps_latest)),
            avg_ms: row
                .and_then(|r| r.avg_ms)
                .or_else(|| tel.and_then(|t| t.avg_ms)),
            p50_ms: row
                .and_then(|r| r.p50_ms)
                .or_else(|| tel.and_then(|t| t.p50_ms)),
            p90_ms: row
                .and_then(|r| r.p90_ms)
                .or_else(|| tel.and_then(|t| t.p90_ms)),
            p99_ms: row
                .and_then(|r| r.p99_ms)
                .or_else(|| tel.and_then(|t| t.p99_ms)),
            max_ms: row
                .and_then(|r| r.max_ms)
                .or_else(|| tel.and_then(|t| t.max_ms)),
            tags_latest: row.and_then(|r| r.tags_latest.or(r.tags_max)),
            heap_bytes: row.and_then(|r| r.heap_bytes),
            failures: board.failures.clone(),
        });
    }

    let passed_device_count = devices.iter().filter(|d| d.soak_pass).count();
    let aggregate_fps = aggregate_fps_from_rows(&bench.rows);

    let mut sha256_checksums = BTreeMap::new();
    sha256_checksums.insert(PROOF_SUMMARY_FILE.to_owned(), proof_summary_sha256.clone());
    for file in &summary.files {
        sha256_checksums.insert(file.path.clone(), file.sha256.clone());
    }

    let proof = GaiaHardwareProof {
        format: GAIA_HARDWARE_PROOF_FORMAT.into(),
        version: GAIA_HARDWARE_PROOF_VERSION,
        pass: summary.pass,
        verified: true,
        bundle_dir: bundle_dir.to_path_buf(),
        proof_summary_sha256,
        manifest_sha256: summary.manifest_sha256,
        device_count: devices.len(),
        passed_device_count,
        total_lines: summary.total_lines,
        total_resets: summary.total_resets,
        aggregate_fps,
        devices,
        sha256_checksums,
        failures: summary.failures,
    };

    if let Some(out) = out_path {
        if let Some(parent) = out.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|err| EspError::Io(format!("creating {}: {err}", parent.display())))?;
        }
        let json = serde_json::to_string_pretty(&proof)
            .map_err(|err| EspError::Io(format!("serializing gaia hardware proof JSON: {err}")))?;
        std::fs::write(out, format!("{json}\n"))
            .map_err(|err| EspError::Io(format!("writing {}: {err}", out.display())))?;
    }

    Ok(proof)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::CaptureRecord;
    use crate::fleet_ops::{
        FLEET_CAPTURE_SUMMARY_FILE, FleetCaptureBoardSummary, FleetCaptureSummary,
        sanitize_serial_stem,
    };
    use crate::proof::{BENCH_TABLE_MD_FILE, ProofBundleConfig, build_proof_bundle};

    fn make_bundle(
        root: &Path,
        name: &str,
        boards: &[(&str, &str, &str)],
        cfg: &ProofBundleConfig,
    ) -> PathBuf {
        let cap_dir = root.join(format!("cap-{name}"));
        std::fs::create_dir_all(&cap_dir).unwrap();
        let mut board_summaries = Vec::new();
        let mut total_lines = 0u64;
        for (serial, port, line) in boards {
            let filename = format!("{}.jsonl", sanitize_serial_stem(serial));
            let rec = CaptureRecord {
                ts_ms: 1_000,
                seq: 1,
                port: (*port).into(),
                serial: Some((*serial).into()),
                line: (*line).into(),
            };
            std::fs::write(
                cap_dir.join(&filename),
                format!("{}\n", serde_json::to_string(&rec).unwrap()),
            )
            .unwrap();
            total_lines += 1;
            board_summaries.push(FleetCaptureBoardSummary {
                serial: (*serial).into(),
                bound_image: Some("mcu-fw".into()),
                port: (*port).into(),
                path: filename,
                lines: 1,
                reconnects: 0,
                duration_ms: 10_000,
                ok: true,
                error: None,
            });
        }
        let summary = FleetCaptureSummary {
            out_dir: cap_dir.clone(),
            boards: board_summaries,
            total_lines,
            total_reconnects: 0,
            ok: true,
        };
        std::fs::write(
            cap_dir.join(FLEET_CAPTURE_SUMMARY_FILE),
            serde_json::to_string_pretty(&summary).unwrap(),
        )
        .unwrap();
        let out_dir = root.join("bundles").join(name);
        build_proof_bundle(&cap_dir, &out_dir, cfg).unwrap();
        out_dir
    }

    #[test]
    fn lists_proof_bundles_newest_first_catches_tamper_and_refuses_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let _b1 = make_bundle(
            dir.path(),
            "proof-001",
            &[(
                "AA:BB:CC:00:00:01",
                "/dev/ttyACM2",
                "dash: f=60 fps=50.0 min=3.0ms avg=20.0ms p50=15.0ms p90=28.0ms p99=30.0ms max=32.0ms tags=2 heap=32768B",
            )],
            &ProofBundleConfig::default(),
        );
        let b2 = make_bundle(
            dir.path(),
            "proof-002",
            &[
                (
                    "AA:BB:CC:00:00:01",
                    "/dev/ttyACM2",
                    "dash: f=60 fps=60.0 avg=16.0ms p50=15.0ms p90=18.0ms p99=19.0ms max=20.0ms",
                ),
                (
                    "AA:BB:CC:00:00:02",
                    "/dev/ttyACM3",
                    "dash: f=60 fps=40.0 avg=25.0ms p50=24.0ms p90=27.0ms p99=28.0ms max=30.0ms",
                ),
            ],
            &ProofBundleConfig::default(),
        );
        let b3 = make_bundle(
            dir.path(),
            "proof-003",
            &[(
                "AA:BB:CC:00:00:01",
                "/dev/ttyACM2",
                "dash: f=60 fps=48.0 avg=21.0ms p50=18.0ms p90=25.0ms p99=26.0ms max=28.0ms",
            )],
            &ProofBundleConfig::default(),
        );

        // Tamper proof-003 so list reports verified=false, pass=false.
        let md_path = b3.join(BENCH_TABLE_MD_FILE);
        let orig = std::fs::read_to_string(&md_path).unwrap();
        std::fs::write(&md_path, format!("{orig}tamper")).unwrap();

        let bundles_root = dir.path().join("bundles");
        let report = list_proof_bundles(&bundles_root).unwrap();
        assert_eq!(report.format, PROOF_LIST_FORMAT);
        assert_eq!(report.version, PROOF_LIST_VERSION);
        assert_eq!(report.count, 3);
        assert_eq!(report.verified_pass_count, 2);

        // Newest-first (ties broken by reverse name -> proof-003, proof-002, proof-001).
        assert_eq!(report.bundles[0].name, "proof-003");
        assert!(!report.bundles[0].verified);
        assert!(!report.bundles[0].pass);
        assert!(report.bundles[0].error.is_some());

        assert_eq!(report.bundles[1].name, "proof-002");
        assert!(report.bundles[1].verified && report.bundles[1].pass);
        assert_eq!(report.bundles[1].device_count, 2);
        assert_eq!(report.bundles[1].aggregate_fps, Some(50.0));
        assert_eq!(report.bundles[1].path, b2);

        assert_eq!(report.bundles[2].name, "proof-001");
        assert!(report.bundles[2].verified && report.bundles[2].pass);
        assert_eq!(report.bundles[2].aggregate_fps, Some(50.0));

        // Parent traversal refused fail-closed.
        assert!(list_proof_bundles(&dir.path().join("../escape")).is_err());

        // Symlink inside bundles dir refused fail-closed.
        #[cfg(unix)]
        {
            let ext = dir.path().join("external");
            std::fs::create_dir_all(&ext).unwrap();
            std::os::unix::fs::symlink(&ext, bundles_root.join("proof-link")).unwrap();
            let err = list_proof_bundles(&bundles_root).unwrap_err();
            assert!(err.to_string().contains("symlink"), "{err}");
        }
    }

    #[test]
    fn exports_gaia_hardware_proof_omitting_min_and_refuses_tamper() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = make_bundle(
            dir.path(),
            "proof-gaia",
            &[(
                "AA:BB:CC:00:00:01",
                "/dev/ttyACM2",
                "dash: f=60 fps=52.0 min=2.5ms avg=19.2ms p50=16.0ms p90=24.0ms p99=26.5ms max=28.0ms tags=3 heap=32768B",
            )],
            &ProofBundleConfig::default(),
        );

        let gaia_out = dir.path().join("gaia-hardware-proof.json");
        let proof = export_gaia_hardware_proof(&bundle, Some(&gaia_out)).unwrap();
        assert_eq!(proof.format, GAIA_HARDWARE_PROOF_FORMAT);
        assert_eq!(proof.version, GAIA_HARDWARE_PROOF_VERSION);
        assert!(proof.pass && proof.verified);
        assert_eq!(proof.device_count, 1);
        assert_eq!(proof.passed_device_count, 1);
        assert_eq!(proof.aggregate_fps, Some(52.0));
        assert_eq!(proof.devices[0].fps_avg, Some(52.0));
        assert_eq!(proof.devices[0].avg_ms, Some(19.2));
        assert_eq!(proof.devices[0].p99_ms, Some(26.5));
        assert_eq!(proof.devices[0].max_ms, Some(28.0));
        assert_eq!(proof.devices[0].tags_latest, Some(3));
        assert_eq!(proof.devices[0].heap_bytes, Some(32768));
        assert!(proof.sha256_checksums.contains_key(PROOF_SUMMARY_FILE));
        assert!(proof.sha256_checksums.contains_key(SOAK_GATE_FILE));

        let raw_json = std::fs::read_to_string(&gaia_out).unwrap();
        assert!(!raw_json.contains("\"min"), "{raw_json}");

        // Unsafe output path refused.
        assert!(
            export_gaia_hardware_proof(&bundle, Some(&dir.path().join("../escape.json"))).is_err()
        );

        // Tampering bundle causes export_gaia_hardware_proof to fail closed!
        let md_path = bundle.join(BENCH_TABLE_MD_FILE);
        let orig = std::fs::read_to_string(&md_path).unwrap();
        std::fs::write(&md_path, format!("{orig}x")).unwrap();
        assert!(export_gaia_hardware_proof(&bundle, Some(&gaia_out)).is_err());
    }
}
