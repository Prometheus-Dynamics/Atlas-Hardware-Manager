//! Auto-reattaching timestamped JSONL serial capture for hardware soak runs.
//!
//! Records every UTF-8 serial line as one deterministic JSONL object:
//! `{"ts_ms":<unix_ms>,"seq":<1..>,"port":"<path>","serial":"<usb_serial>","line":"<text>"}`.
//!
//! When `reattach` is enabled, a USB disconnect/re-enumeration (for example after a board reboot)
//! triggers bounded-backoff re-discovery through [`select_port`] (respecting [`UsbFilter`] at
//! every attempt, never opening an unapproved port) and resumes capture seamlessly with monotonic
//! `seq` numbers.

use std::fmt;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::port::{PortSelector, PortSource, SerialPortInfo, UsbFilter, select_port};
use crate::watch::{DEFAULT_BAUD, open_serial_reader, watch_reader_with_timeout};

/// Default initial poll interval while waiting for a disconnected board to re-enumerate.
pub const DEFAULT_REATTACH_POLL: Duration = Duration::from_millis(100);
/// Default backoff cap during re-attach (follows Atlas's 5–10 s failure-rule cap).
pub const DEFAULT_REATTACH_CAP: Duration = Duration::from_secs(5);

/// One captured JSONL record emitted by [`capture_serial`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureRecord {
    pub ts_ms: u64,
    pub seq: u64,
    pub port: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    pub line: String,
}

/// Configuration for [`capture_serial`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptureConfig {
    pub baud: u32,
    pub max_lines: Option<u64>,
    pub timeout: Option<Duration>,
    pub reattach: bool,
    pub poll_interval: Duration,
    pub max_backoff: Duration,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            baud: DEFAULT_BAUD,
            max_lines: None,
            timeout: None,
            reattach: false,
            poll_interval: DEFAULT_REATTACH_POLL,
            max_backoff: DEFAULT_REATTACH_CAP,
        }
    }
}

/// Summary returned when [`capture_serial`] finishes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureReport {
    pub lines_captured: u64,
    pub reconnects: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_port: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_path: Option<PathBuf>,
}

/// Opens a verified allowed serial port as a read-only byte stream (injectable for tests).
pub trait CaptureOpener: Send + Sync + fmt::Debug {
    fn open(&self, port: &SerialPortInfo, baud: u32) -> Result<Box<dyn Read>, EspError>;
}

/// Default production opener using the DTR/RTS-safe read-only serial implementation.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultCaptureOpener;

impl CaptureOpener for DefaultCaptureOpener {
    fn open(&self, port: &SerialPortInfo, baud: u32) -> Result<Box<dyn Read>, EspError> {
        open_serial_reader(&port.path, baud)
    }
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Captures UTF-8 lines from an allowed serial port as deterministic JSONL records into `writer`.
///
/// Re-validates the port against `filter` on initial connect and on every re-attach attempt.
pub fn capture_serial<W: Write>(
    source: &dyn PortSource,
    opener: &dyn CaptureOpener,
    filter: &UsbFilter,
    selector: &PortSelector,
    config: &CaptureConfig,
    stop: &AtomicBool,
    writer: &mut W,
) -> Result<CaptureReport, EspError> {
    let deadline = config.timeout.map(|d| Instant::now() + d);
    let mut seq = 0u64;
    let mut reconnects = 0u32;
    let mut last_port: Option<PathBuf> = None;
    let mut last_serial: Option<String> = None;
    let mut connected_once = false;
    let mut backoff = config.poll_interval.max(Duration::from_millis(1));
    let cap = config.max_backoff.max(backoff);

    while !stop.load(Ordering::Relaxed) {
        if config.max_lines.is_some_and(|limit| seq >= limit) {
            break;
        }
        let remaining = match deadline {
            Some(end) => {
                let now = Instant::now();
                if now >= end {
                    break;
                }
                Some(end.saturating_duration_since(now))
            }
            None => None,
        };

        let port = match select_port(source, filter, selector) {
            Ok(port) => {
                backoff = config.poll_interval.max(Duration::from_millis(1));
                port
            }
            Err(err @ EspError::PortNotAllowed { .. })
            | Err(err @ EspError::InvalidArg(_))
            | Err(err @ EspError::AmbiguousPort(_)) => return Err(err),
            Err(err) => {
                if !config.reattach {
                    return if connected_once {
                        Ok(CaptureReport {
                            lines_captured: seq,
                            reconnects,
                            last_port,
                            serial: last_serial,
                            out_path: None,
                        })
                    } else {
                        Err(err)
                    };
                }
                let sleep_for = remaining.map_or(backoff, |rem| rem.min(backoff));
                if !sleep_for.is_zero() {
                    std::thread::sleep(sleep_for);
                }
                backoff = (backoff.saturating_mul(2)).min(cap);
                continue;
            }
        };

        let mut reader = match opener.open(&port, config.baud) {
            Ok(r) => r,
            Err(err) => {
                if !config.reattach {
                    return if connected_once {
                        Ok(CaptureReport {
                            lines_captured: seq,
                            reconnects,
                            last_port,
                            serial: last_serial,
                            out_path: None,
                        })
                    } else {
                        Err(err)
                    };
                }
                let sleep_for = remaining.map_or(backoff, |rem| rem.min(backoff));
                if !sleep_for.is_zero() {
                    std::thread::sleep(sleep_for);
                }
                backoff = (backoff.saturating_mul(2)).min(cap);
                continue;
            }
        };

        if connected_once {
            reconnects += 1;
        }
        connected_once = true;
        last_port = Some(port.path.clone());
        last_serial = port.serial.clone();

        let lines_left = config
            .max_lines
            .map(|limit| usize::try_from(limit.saturating_sub(seq)).unwrap_or(usize::MAX));
        let port_str = port.path.display().to_string();
        let serial_opt = port.serial.clone();
        let mut write_err: Option<io::Error> = None;

        let read_res =
            watch_reader_with_timeout(&mut reader, lines_left, remaining, stop, |line| {
                if write_err.is_some() {
                    return;
                }
                seq += 1;
                let rec = CaptureRecord {
                    ts_ms: now_unix_ms(),
                    seq,
                    port: port_str.clone(),
                    serial: serial_opt.clone(),
                    line: line.to_owned(),
                };
                if let Ok(json_line) = serde_json::to_string(&rec)
                    && let Err(err) = writeln!(writer, "{json_line}").and_then(|()| writer.flush())
                {
                    write_err = Some(err);
                }
            });

        if let Some(err) = write_err {
            return Err(EspError::Io(format!("writing capture JSONL: {err}")));
        }

        if config.max_lines.is_some_and(|limit| seq >= limit)
            || stop.load(Ordering::Relaxed)
            || deadline.is_some_and(|end| Instant::now() >= end)
        {
            break;
        }

        match read_res {
            Ok(_) | Err(EspError::Io(_)) if config.reattach => {
                // USB disconnect / reboot EOF: wait briefly and try to re-attach.
                let sleep_for = deadline.map_or(backoff, |end| {
                    end.saturating_duration_since(Instant::now()).min(backoff)
                });
                if !sleep_for.is_zero() {
                    std::thread::sleep(sleep_for);
                }
                backoff = (backoff.saturating_mul(2)).min(cap);
            }
            Ok(_) => break,
            Err(err) => return Err(err),
        }
    }

    Ok(CaptureReport {
        lines_captured: seq,
        reconnects,
        last_port,
        serial: last_serial,
        out_path: None,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::io::Cursor;
    use std::sync::Mutex;

    use super::*;
    use crate::port::ESPRESSIF_VID;

    #[derive(Debug)]
    struct ScriptedPorts(Mutex<VecDeque<Vec<SerialPortInfo>>>);

    impl PortSource for ScriptedPorts {
        fn list_usb_serial_ports(&self) -> Result<Vec<SerialPortInfo>, EspError> {
            let mut q = self.0.lock().unwrap();
            if q.len() > 1 {
                Ok(q.pop_front().unwrap())
            } else {
                Ok(q.front().cloned().unwrap_or_default())
            }
        }
    }

    #[derive(Debug)]
    struct ScriptedOpener(Mutex<VecDeque<Vec<u8>>>);

    impl CaptureOpener for ScriptedOpener {
        fn open(&self, _port: &SerialPortInfo, _baud: u32) -> Result<Box<dyn Read>, EspError> {
            let bytes = self.0.lock().unwrap().pop_front().unwrap_or_default();
            Ok(Box::new(Cursor::new(bytes)))
        }
    }

    fn port_at(path: &str) -> SerialPortInfo {
        SerialPortInfo {
            path: PathBuf::from(path),
            vid: ESPRESSIF_VID,
            pid: 0x1001,
            serial: Some("9C:CC:01:D7:D8:B4".into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: Some("1-4.1".into()),
        }
    }

    #[test]
    fn reattaches_across_disconnect_and_port_renumbering_with_monotonic_seq() {
        let ports = ScriptedPorts(Mutex::new(VecDeque::from([
            vec![port_at("/dev/ttyACM5")],
            vec![],
            vec![],
            vec![port_at("/dev/ttyACM7")],
        ])));
        let opener = ScriptedOpener(Mutex::new(VecDeque::from([
            b"before reboot 1\nbefore reboot 2\n".to_vec(),
            b"after reboot 3\nafter reboot 4\n".to_vec(),
        ])));

        let config = CaptureConfig {
            baud: DEFAULT_BAUD,
            max_lines: Some(4),
            timeout: Some(Duration::from_secs(5)),
            reattach: true,
            poll_interval: Duration::from_millis(5),
            max_backoff: Duration::from_millis(20),
        };
        let stop = AtomicBool::new(false);
        let mut out = Vec::new();
        let report = capture_serial(
            &ports,
            &opener,
            &UsbFilter::espressif_only(),
            &PortSelector::Serial("9C:CC:01:D7:D8:B4".into()),
            &config,
            &stop,
            &mut out,
        )
        .unwrap();

        assert_eq!(report.lines_captured, 4);
        assert_eq!(report.reconnects, 1);
        assert_eq!(report.last_port, Some(PathBuf::from("/dev/ttyACM7")));

        let text = String::from_utf8(out).unwrap();
        let records: Vec<CaptureRecord> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(records.len(), 4);
        assert_eq!(records[0].seq, 1);
        assert_eq!(records[0].port, "/dev/ttyACM5");
        assert_eq!(records[0].line, "before reboot 1");
        assert_eq!(records[2].seq, 3);
        assert_eq!(records[2].port, "/dev/ttyACM7");
        assert_eq!(records[2].line, "after reboot 3");
        assert_eq!(records[3].seq, 4);
        assert!(records[0].ts_ms > 0);
    }

    #[test]
    fn without_reattach_stops_on_first_eof() {
        let ports = ScriptedPorts(Mutex::new(VecDeque::from([vec![port_at("/dev/ttyACM5")]])));
        let opener = ScriptedOpener(Mutex::new(VecDeque::from([b"only one\n".to_vec()])));
        let config = CaptureConfig {
            reattach: false,
            ..CaptureConfig::default()
        };
        let stop = AtomicBool::new(false);
        let mut out = Vec::new();
        let report = capture_serial(
            &ports,
            &opener,
            &UsbFilter::espressif_only(),
            &PortSelector::Auto,
            &config,
            &stop,
            &mut out,
        )
        .unwrap();
        assert_eq!(report.lines_captured, 1);
        assert_eq!(report.reconnects, 0);
    }
}
