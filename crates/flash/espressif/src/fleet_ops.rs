//! Concurrent multi-board serial capture (`fleet_capture`) and passive non-resetting fleet
//! health reporting (`check_fleet_health`).
//!
//! - `fleet_capture` captures every matched allowed Espressif board simultaneously into
//!   deterministic per-serial JSONL files (`<sanitized-serial>.jsonl`) plus a
//!   `fleet-capture-summary.json` inside `out_dir`, rejecting symlinks and path traversal.
//! - `check_fleet_health` checks `espflash` availability, passive USB-serial discovery, per-port
//!   read/write permissions (via `access(2)` on Unix without ever calling `open(2)` on a tty),
//!   and serial-to-image binding presence.

use std::collections::BTreeSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::capture::{CaptureConfig, CaptureOpener, capture_serial};
use crate::fleet::SerialImageBinding;
use crate::port::{PortSelector, PortSource, SerialPortInfo, UsbFilter, discover_ports};
use crate::runner::{EspflashRunner, check_espflash_version};

/// Standard summary file written inside the `fleet-capture` output directory.
pub const FLEET_CAPTURE_SUMMARY_FILE: &str = "fleet-capture-summary.json";

/// Converts a USB serial / MAC string into a safe, lowercase, deterministic filename stem
/// containing only `[a-z0-9_-]` (never containing `/`, `\`, or `..`).
#[must_use]
pub fn sanitize_serial_stem(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() || lower == '_' {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "unknown".to_owned()
    } else {
        out
    }
}

fn norm_serial(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|&c| c != ':' && c != '-')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Per-board record in [`FleetCaptureSummary`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetCaptureBoardSummary {
    pub serial: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound_image: Option<String>,
    pub port: String,
    pub path: String,
    pub lines: u64,
    pub reconnects: u32,
    pub duration_ms: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Deterministic summary written to `fleet-capture-summary.json` by [`fleet_capture`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetCaptureSummary {
    pub out_dir: PathBuf,
    pub boards: Vec<FleetCaptureBoardSummary>,
    pub total_lines: u64,
    pub total_reconnects: u32,
    pub ok: bool,
}

fn ensure_safe_dir(dir: &Path) -> Result<(), EspError> {
    if dir.as_os_str().is_empty() {
        return Err(EspError::InvalidArg(
            "output directory path is empty".into(),
        ));
    }
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                return Err(EspError::InvalidArg(format!(
                    "output directory {} must be a real non-symlink directory",
                    dir.display()
                )));
            }
            Ok(())
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir_all(dir)
                .map_err(|e| EspError::Io(format!("creating {}: {e}", dir.display())))?;
            let meta = std::fs::symlink_metadata(dir)
                .map_err(|e| EspError::Io(format!("stat {}: {e}", dir.display())))?;
            if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                return Err(EspError::InvalidArg(format!(
                    "output directory {} must be a real non-symlink directory",
                    dir.display()
                )));
            }
            Ok(())
        }
        Err(err) => Err(EspError::Io(format!("stat {}: {err}", dir.display()))),
    }
}

fn create_non_symlink_file(path: &Path) -> Result<File, EspError> {
    if let Ok(meta) = std::fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(EspError::InvalidArg(format!(
            "refusing to write through symlink {}",
            path.display()
        )));
    }
    File::create(path).map_err(|err| EspError::Io(format!("creating {}: {err}", path.display())))
}

/// Captures serial logs concurrently from all matched allowed boards into deterministic per-serial
/// JSONL files inside `out_dir`, plus `fleet-capture-summary.json`.
#[allow(clippy::too_many_arguments)]
pub fn fleet_capture(
    source: &dyn PortSource,
    opener: &dyn CaptureOpener,
    filter: &UsbFilter,
    target_serials: &[String],
    bindings: &[SerialImageBinding],
    out_dir: &Path,
    config: &CaptureConfig,
    stop: &AtomicBool,
) -> Result<FleetCaptureSummary, EspError> {
    ensure_safe_dir(out_dir)?;

    let discovered = discover_ports(source, filter)?;
    let selected: Vec<SerialPortInfo> = if target_serials.is_empty() {
        discovered
    } else {
        let mut matched = Vec::new();
        let mut seen_paths = BTreeSet::new();
        for wanted in target_serials {
            let needle = norm_serial(wanted);
            if needle.is_empty() {
                return Err(EspError::InvalidArg("serial selector is blank".into()));
            }
            let hits: Vec<SerialPortInfo> = discovered
                .iter()
                .filter(|p| {
                    p.serial
                        .as_deref()
                        .is_some_and(|s| norm_serial(s) == needle)
                })
                .cloned()
                .collect();
            match hits.as_slice() {
                [] => {
                    return Err(EspError::NoPort(format!(
                        "requested serial {wanted:?} is not connected or not allowed"
                    )));
                }
                [only] => {
                    if seen_paths.insert(only.path.clone()) {
                        matched.push(only.clone());
                    }
                }
                many => {
                    let list = many
                        .iter()
                        .map(|p| p.path.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(EspError::AmbiguousPort(list));
                }
            }
        }
        matched.sort_by(|a, b| a.path.cmp(&b.path));
        matched
    };

    if selected.is_empty() {
        return Err(EspError::NoPort(
            "no allowed USB-serial devices connected for fleet capture".into(),
        ));
    }

    // Assign deterministic sanitized filenames before spawning threads.
    let mut used_stems = BTreeSet::<String>::new();
    let mut plan: Vec<(SerialPortInfo, String, String, Option<String>, PathBuf)> =
        Vec::with_capacity(selected.len());
    for port in selected {
        let serial_label = port.serial.clone().unwrap_or_else(|| port.stable_serial());
        let base_stem = sanitize_serial_stem(&serial_label);
        let mut stem = base_stem.clone();
        let mut suffix = 2usize;
        while !used_stems.insert(stem.clone()) {
            stem = format!("{base_stem}-{suffix}");
            suffix += 1;
        }
        let rel_name = format!("{stem}.jsonl");
        let full_path = out_dir.join(&rel_name);
        let bound_image = port.serial.as_deref().and_then(|s| {
            let n = norm_serial(s);
            bindings
                .iter()
                .find(|b| norm_serial(&b.serial) == n)
                .map(|b| b.image.clone())
        });
        plan.push((port, serial_label, rel_name, bound_image, full_path));
    }

    let mut boards: Vec<FleetCaptureBoardSummary> = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(plan.len());
        for (port, serial_label, rel_name, bound_image, full_path) in plan {
            handles.push(scope.spawn(move || {
                let started = Instant::now();
                let selector = if let Some(s) = &port.serial {
                    PortSelector::Serial(s.clone())
                } else {
                    PortSelector::Path(port.path.clone())
                };
                match create_non_symlink_file(&full_path) {
                    Ok(mut file) => {
                        match capture_serial(
                            source, opener, filter, &selector, config, stop, &mut file,
                        ) {
                            Ok(rep) => FleetCaptureBoardSummary {
                                serial: serial_label,
                                bound_image,
                                port: rep.last_port.unwrap_or(port.path).display().to_string(),
                                path: rel_name,
                                lines: rep.lines_captured,
                                reconnects: rep.reconnects,
                                duration_ms: u64::try_from(started.elapsed().as_millis())
                                    .unwrap_or(u64::MAX),
                                ok: true,
                                error: None,
                            },
                            Err(err) => FleetCaptureBoardSummary {
                                serial: serial_label,
                                bound_image,
                                port: port.path.display().to_string(),
                                path: rel_name,
                                lines: 0,
                                reconnects: 0,
                                duration_ms: u64::try_from(started.elapsed().as_millis())
                                    .unwrap_or(u64::MAX),
                                ok: false,
                                error: Some(err.to_string()),
                            },
                        }
                    }
                    Err(err) => FleetCaptureBoardSummary {
                        serial: serial_label,
                        bound_image,
                        port: port.path.display().to_string(),
                        path: rel_name,
                        lines: 0,
                        reconnects: 0,
                        duration_ms: u64::try_from(started.elapsed().as_millis())
                            .unwrap_or(u64::MAX),
                        ok: false,
                        error: Some(err.to_string()),
                    },
                }
            }));
        }
        handles
            .into_iter()
            .map(|h| h.join().expect("fleet capture worker thread panicked"))
            .collect()
    });

    boards.sort_by(|a, b| a.port.cmp(&b.port).then_with(|| a.serial.cmp(&b.serial)));
    let total_lines: u64 = boards.iter().map(|b| b.lines).sum();
    let total_reconnects: u32 = boards.iter().map(|b| b.reconnects).sum();
    let ok = boards.iter().all(|b| b.ok);

    let summary = FleetCaptureSummary {
        out_dir: out_dir.to_path_buf(),
        boards,
        total_lines,
        total_reconnects,
        ok,
    };

    let summary_path = out_dir.join(FLEET_CAPTURE_SUMMARY_FILE);
    let mut summary_file = create_non_symlink_file(&summary_path)?;
    serde_json::to_writer_pretty(&mut summary_file, &summary)
        .map_err(|err| EspError::Io(format!("writing {}: {err}", summary_path.display())))?;

    Ok(summary)
}

/// Passive read/write permission snapshot for one device node (checked without opening the tty).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortPermissions {
    pub readable: bool,
    pub writable: bool,
}

/// Passively checks whether the current user has read and write permissions on `path` without
/// ever calling `open(2)` on the device node.
#[must_use]
pub fn check_port_permissions(path: &Path) -> PortPermissions {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
            return PortPermissions {
                readable: false,
                writable: false,
            };
        };
        // SAFETY: `c_path` is a valid NUL-terminated C string; `access(2)` only checks file mode
        // permissions and never opens the device node or toggles serial lines.
        let readable = unsafe { libc::access(c_path.as_ptr(), libc::R_OK) } == 0;
        // SAFETY: same as above.
        let writable = unsafe { libc::access(c_path.as_ptr(), libc::W_OK) } == 0;
        PortPermissions { readable, writable }
    }
    #[cfg(not(unix))]
    {
        let exists = std::fs::metadata(path).is_ok();
        PortPermissions {
            readable: exists,
            writable: exists,
        }
    }
}

/// Per-board status inside [`FleetHealthReport`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetHealthBoard {
    pub port: PathBuf,
    pub usb_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb_port: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
    pub readable: bool,
    pub writable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound_image: Option<String>,
    pub status: String,
}

/// Passive non-resetting fleet health report returned by [`check_fleet_health`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetHealthReport {
    pub espflash_ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub espflash_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub espflash_error: Option<String>,
    pub device_count: usize,
    pub all_accessible: bool,
    pub boards: Vec<FleetHealthBoard>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_bindings: Vec<SerialImageBinding>,
}

/// Performs a completely passive, non-resetting fleet health check across all allowed USB-serial
/// boards without opening any serial port.
pub fn check_fleet_health(
    source: &dyn PortSource,
    runner: &dyn EspflashRunner,
    filter: &UsbFilter,
    bindings: &[SerialImageBinding],
) -> Result<FleetHealthReport, EspError> {
    let (espflash_ok, espflash_version, espflash_error) = match check_espflash_version(runner) {
        Ok(ver) => (true, Some(ver), None),
        Err(err) => (false, None, Some(err.to_string())),
    };

    let ports = discover_ports(source, filter)?;
    let mut matched_binding_serials = BTreeSet::<String>::new();
    let mut boards = Vec::with_capacity(ports.len());
    for port in ports {
        let perms = check_port_permissions(&port.path);
        let bound_image = port.serial.as_deref().and_then(|s| {
            let n = norm_serial(s);
            let found = bindings
                .iter()
                .find(|b| norm_serial(&b.serial) == n)
                .map(|b| b.image.clone());
            if found.is_some() {
                matched_binding_serials.insert(n);
            }
            found
        });
        let status = if perms.readable && perms.writable {
            "ok".to_owned()
        } else if perms.readable {
            "read-only".to_owned()
        } else {
            "permission-denied".to_owned()
        };
        boards.push(FleetHealthBoard {
            usb_id: port.usb_id(),
            port: port.path,
            serial: port.serial,
            usb_port: port.usb_port,
            product: port.product,
            readable: perms.readable,
            writable: perms.writable,
            bound_image,
            status,
        });
    }

    let missing_bindings: Vec<SerialImageBinding> = bindings
        .iter()
        .filter(|b| !matched_binding_serials.contains(&norm_serial(&b.serial)))
        .cloned()
        .collect();
    let all_accessible = boards.iter().all(|b| b.readable && b.writable);

    Ok(FleetHealthReport {
        espflash_ok,
        espflash_version,
        espflash_error,
        device_count: boards.len(),
        all_accessible,
        boards,
        missing_bindings,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::io::{Cursor, Read};
    use std::time::Duration;

    use super::*;
    use crate::capture::CaptureRecord;
    use crate::port::ESPRESSIF_VID;
    use crate::runner::CommandOutput;

    #[derive(Debug)]
    struct StaticPorts(Vec<SerialPortInfo>);
    impl PortSource for StaticPorts {
        fn list_usb_serial_ports(&self) -> Result<Vec<SerialPortInfo>, EspError> {
            Ok(self.0.clone())
        }
    }

    #[derive(Debug)]
    struct MapOpener(BTreeMap<PathBuf, Vec<u8>>);
    impl CaptureOpener for MapOpener {
        fn open(&self, port: &SerialPortInfo, _baud: u32) -> Result<Box<dyn Read>, EspError> {
            let bytes = self.0.get(&port.path).cloned().unwrap_or_default();
            Ok(Box::new(Cursor::new(bytes)))
        }
    }

    #[derive(Debug)]
    struct OkRunner;
    impl EspflashRunner for OkRunner {
        fn run(&self, _args: &[String]) -> Result<CommandOutput, EspError> {
            Ok(CommandOutput {
                status_code: Some(0),
                stdout: "espflash 4.7.0".into(),
                stderr: String::new(),
            })
        }
    }

    #[test]
    fn sanitize_serial_stem_prevents_traversal_and_normalizes_mac() {
        assert_eq!(
            sanitize_serial_stem("9C:CC:01:D7:D8:B4"),
            "9c-cc-01-d7-d8-b4"
        );
        assert_eq!(sanitize_serial_stem("../../etc/passwd"), "etc-passwd");
        assert_eq!(sanitize_serial_stem(":::"), "unknown");
    }

    #[test]
    fn fleet_capture_records_all_boards_concurrently_and_writes_summary() {
        let dir = tempfile::tempdir().unwrap();
        let out_dir = dir.path().join("soak-out");
        let ports = StaticPorts(vec![
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM2"),
                vid: ESPRESSIF_VID,
                pid: 0x1001,
                serial: Some("AA:BB:CC:00:00:01".into()),
                product: Some("USB JTAG/serial debug unit".into()),
                usb_port: Some("1-1".into()),
            },
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM3"),
                vid: ESPRESSIF_VID,
                pid: 0x1001,
                serial: Some("AA:BB:CC:00:00:02".into()),
                product: Some("USB JTAG/serial debug unit".into()),
                usb_port: Some("1-2".into()),
            },
        ]);
        let opener = MapOpener(BTreeMap::from([
            (PathBuf::from("/dev/ttyACM2"), b"a1\na2\n".to_vec()),
            (PathBuf::from("/dev/ttyACM3"), b"b1\nb2\nb3\n".to_vec()),
        ]));
        let bindings = vec![SerialImageBinding::parse("aa:bb:cc:00:00:01=node-a").unwrap()];
        let cfg = CaptureConfig {
            timeout: Some(Duration::from_secs(5)),
            reattach: false,
            ..CaptureConfig::default()
        };
        let stop = AtomicBool::new(false);

        let summary = fleet_capture(
            &ports,
            &opener,
            &UsbFilter::espressif_only(),
            &[],
            &bindings,
            &out_dir,
            &cfg,
            &stop,
        )
        .unwrap();

        assert!(summary.ok);
        assert_eq!(summary.boards.len(), 2);
        assert_eq!(summary.total_lines, 5);
        assert_eq!(summary.boards[0].path, "aa-bb-cc-00-00-01.jsonl");
        assert_eq!(summary.boards[0].bound_image.as_deref(), Some("node-a"));
        assert_eq!(summary.boards[0].lines, 2);
        assert_eq!(summary.boards[1].path, "aa-bb-cc-00-00-02.jsonl");
        assert_eq!(summary.boards[1].lines, 3);

        let file1 = std::fs::read_to_string(out_dir.join("aa-bb-cc-00-00-01.jsonl")).unwrap();
        let recs: Vec<CaptureRecord> = file1
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].line, "a1");
        assert_eq!(recs[1].seq, 2);

        let on_disk: FleetCaptureSummary = serde_json::from_str(
            &std::fs::read_to_string(out_dir.join(FLEET_CAPTURE_SUMMARY_FILE)).unwrap(),
        )
        .unwrap();
        assert_eq!(on_disk.total_lines, 5);
    }

    #[test]
    fn fleet_health_reports_espflash_bindings_and_missing_bindings() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let ports = StaticPorts(vec![SerialPortInfo {
            path: tmp.path().to_path_buf(),
            vid: ESPRESSIF_VID,
            pid: 0x1001,
            serial: Some("AA:BB:CC:00:00:01".into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: Some("1-1".into()),
        }]);
        let bindings = vec![
            SerialImageBinding::parse("aa:bb:cc:00:00:01=node-a").unwrap(),
            SerialImageBinding::parse("aa:bb:cc:00:00:99=node-missing").unwrap(),
        ];
        let report =
            check_fleet_health(&ports, &OkRunner, &UsbFilter::espressif_only(), &bindings).unwrap();
        assert!(report.espflash_ok);
        assert_eq!(report.espflash_version.as_deref(), Some("espflash 4.7.0"));
        assert_eq!(report.device_count, 1);
        assert!(report.all_accessible);
        assert_eq!(report.boards[0].bound_image.as_deref(), Some("node-a"));
        assert_eq!(report.missing_bindings.len(), 1);
        assert_eq!(report.missing_bindings[0].image, "node-missing");
    }
}
