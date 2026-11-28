//! Read-only, DTR/RTS-safe serial log watcher for plain UTF-8 firmware logs.
//!
//! Opening a serial port for log watching must never toggle DTR/RTS (which would reset a running
//! MCU or drop it into download mode). On Linux, [`LinuxSerialPort`] opens with
//! `O_RDONLY | O_NOCTTY | O_NONBLOCK`, clears `HUPCL` in raw termios so closing does not drop
//! modem lines, and polls with a short timeout so cancellation exits promptly.

use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::port::SerialPortInfo;

/// Structured hardware/pipeline fault parsed from a firmware serial log line (`FAULT:` / `FAULT `).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerialFault {
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub raw_line: String,
}

/// Summary of structured `FAULT:` / `FAULT ` lines observed across a serial watch stream.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerialFaultSummary {
    pub count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest: Option<SerialFault>,
}

/// Parses a structured `FAULT:` or `FAULT ` marker from a firmware serial log line.
///
/// Recognizes lines such as:
/// - `FAULT: csi_timeout csi=250ms isp_int=0x10000006`
/// - `FAULT: isp_error: reg=0x10000006`
/// - `FAULT blank_frame luma_avg=0`
/// - `E (450) cam: FAULT: dma_underrun`
///
/// Ignores benign status fields such as `fault=none`, `fault=ok`, `faults=0`, or `default`.
#[must_use]
pub fn parse_serial_fault_line(line: &str) -> Option<SerialFault> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let mut i = 0usize;
    let mut after_marker: Option<&str> = None;
    while i + 5 <= bytes.len() {
        let boundary_before =
            i == 0 || !bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_';
        if boundary_before && &bytes[i..i + 5] == b"FAULT" {
            let next = bytes.get(i + 5).copied();
            if matches!(next, Some(b':' | b' ' | b'\t')) {
                after_marker = Some(trimmed[i + 6..].trim());
                break;
            }
        }
        i += 1;
    }
    let rest = after_marker?;
    if rest.is_empty() {
        return None;
    }

    let mut parts = rest.splitn(2, |c: char| c.is_whitespace());
    let raw_code = parts.next()?.trim_end_matches([':', ',', ';']);
    if raw_code.is_empty()
        || raw_code.eq_ignore_ascii_case("none")
        || raw_code.eq_ignore_ascii_case("ok")
        || raw_code.eq_ignore_ascii_case("cleared")
        || raw_code == "0"
    {
        return None;
    }
    let detail = parts
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    Some(SerialFault {
        code: raw_code.to_owned(),
        detail,
        raw_line: trimmed.to_owned(),
    })
}

/// Aggregates structured `FAULT:` / `FAULT ` lines across a serial log slice, tracking total
/// fault count and the most recent fault.
#[must_use]
pub fn summarize_serial_faults<'a, I>(lines: I) -> SerialFaultSummary
where
    I: IntoIterator<Item = &'a str>,
{
    let mut summary = SerialFaultSummary::default();
    for line in lines {
        if let Some(fault) = parse_serial_fault_line(line) {
            summary.count = summary.count.saturating_add(1);
            summary.latest = Some(fault);
        }
    }
    summary
}

/// Default serial baud rate for UART and USB-Serial-JTAG log watching.
pub const DEFAULT_BAUD: u32 = 115_200;

/// Configuration for [`watch_port`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchConfig {
    /// Serial baud rate (default [`DEFAULT_BAUD`]).
    pub baud: u32,
    /// Optional line limit before stopping automatically (`None` = run until `stop` or EOF).
    pub max_lines: Option<usize>,
    /// Optional wall-clock timeout before stopping cleanly (`None` = no timeout).
    pub timeout: Option<Duration>,
}

impl Default for WatchConfig {
    fn default() -> Self {
        Self {
            baud: DEFAULT_BAUD,
            max_lines: None,
            timeout: None,
        }
    }
}

/// Streams plain UTF-8 lines from `reader` into `on_line`, stopping cleanly when `stop` becomes
/// `true`, when `max_lines` have been emitted, or on EOF.
///
/// Returns the number of lines emitted.
pub fn watch_reader<R, F>(
    reader: &mut R,
    max_lines: Option<usize>,
    stop: &AtomicBool,
    on_line: F,
) -> Result<usize, EspError>
where
    R: Read,
    F: FnMut(&str),
{
    watch_reader_with_timeout(reader, max_lines, None, stop, on_line)
}

/// Like [`watch_reader`], with an optional wall-clock timeout checked between reads.
pub fn watch_reader_with_timeout<R, F>(
    reader: &mut R,
    max_lines: Option<usize>,
    timeout: Option<Duration>,
    stop: &AtomicBool,
    mut on_line: F,
) -> Result<usize, EspError>
where
    R: Read,
    F: FnMut(&str),
{
    let mut emitted = 0usize;
    let mut pending = Vec::<u8>::with_capacity(256);
    let mut buf = [0u8; 1024];
    let deadline = timeout.map(|d| Instant::now() + d);

    if max_lines == Some(0) {
        return Ok(0);
    }

    while !stop.load(Ordering::Relaxed) {
        if deadline.is_some_and(|end| Instant::now() >= end) {
            break;
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                for &byte in &buf[..n] {
                    if byte == b'\n' {
                        if pending.last() == Some(&b'\r') {
                            pending.pop();
                        }
                        let line = String::from_utf8_lossy(&pending);
                        on_line(&line);
                        pending.clear();
                        emitted += 1;
                        if max_lines.is_some_and(|limit| emitted >= limit) {
                            return Ok(emitted);
                        }
                    } else {
                        pending.push(byte);
                    }
                }
            }
            Err(err)
                if err.kind() == io::ErrorKind::WouldBlock
                    || err.kind() == io::ErrorKind::Interrupted
                    || err.kind() == io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(err) => {
                return Err(EspError::Io(format!("reading serial log: {err}")));
            }
        }
    }

    if !pending.is_empty() && max_lines.is_none_or(|limit| emitted < limit) {
        if pending.last() == Some(&b'\r') {
            pending.pop();
        }
        let line = String::from_utf8_lossy(&pending);
        on_line(&line);
        emitted += 1;
    }

    Ok(emitted)
}

/// Opens a serial port read-only (DTR/RTS-safe) as a boxed [`Read`] stream.
pub(crate) fn open_serial_reader(
    path: &std::path::Path,
    baud: u32,
) -> Result<Box<dyn Read>, EspError> {
    #[cfg(target_os = "linux")]
    {
        Ok(Box::new(linux::LinuxSerialPort::open_ro(path, baud)?))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (path, baud);
        Err(EspError::Unsupported(
            "direct serial log watching is implemented on Linux only".into(),
        ))
    }
}

/// Independent reader and writer stream pair for full-duplex serial transports.
pub(crate) type SerialRwPair = (Box<dyn Read + Send>, Box<dyn Write + Send>);

/// Opens a serial port read-write (DTR/RTS-safe) as an independent reader and writer pair for
/// full-duplex transports such as the `HMCU` v1 USB-UART tunnel.
pub(crate) fn open_serial_rw(path: &std::path::Path, baud: u32) -> Result<SerialRwPair, EspError> {
    #[cfg(target_os = "linux")]
    {
        let (rx, tx) = linux::LinuxSerialPort::open_rw_pair(path, baud)?;
        Ok((Box::new(rx), Box::new(tx)))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (path, baud);
        Err(EspError::Unsupported(
            "direct bidirectional serial I/O is implemented on Linux only".into(),
        ))
    }
}

/// Opens an already-allowlisted serial port read-only (without toggling DTR/RTS) and streams
/// plain UTF-8 lines to `on_line` until `stop` is set, `config.max_lines` is reached, or EOF.
pub fn watch_port<F>(
    port: &SerialPortInfo,
    config: &WatchConfig,
    stop: &AtomicBool,
    on_line: F,
) -> Result<usize, EspError>
where
    F: FnMut(&str),
{
    let mut serial = open_serial_reader(&port.path, config.baud)?;
    watch_reader_with_timeout(&mut serial, config.max_lines, config.timeout, stop, on_line)
}

#[cfg(target_os = "linux")]
mod linux {
    use std::ffi::CString;
    use std::io::{self, Read, Write};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    use crate::EspError;

    const POLL_TIMEOUT_MS: libc::c_int = 50;
    const WRITE_POLL_TIMEOUT_MS: libc::c_int = 100;

    pub(super) struct LinuxSerialPort {
        fd: libc::c_int,
    }

    impl LinuxSerialPort {
        pub(super) fn open_ro(path: &Path, baud: u32) -> Result<Self, EspError> {
            Self::open_with_flags(
                path,
                baud,
                libc::O_RDONLY | libc::O_NOCTTY | libc::O_NONBLOCK,
            )
        }

        pub(super) fn open_rw_pair(path: &Path, baud: u32) -> Result<(Self, Self), EspError> {
            let rx = Self::open_with_flags(
                path,
                baud,
                libc::O_RDWR | libc::O_NOCTTY | libc::O_NONBLOCK,
            )?;
            // SAFETY: `rx.fd` is a valid open file descriptor; `dup` returns an independent fd
            // referencing the same open file description so RX and TX threads never contend.
            let dup_fd = unsafe { libc::dup(rx.fd) };
            if dup_fd < 0 {
                let err = io::Error::last_os_error();
                return Err(EspError::Io(format!(
                    "duplicating serial fd for {}: {err}",
                    path.display()
                )));
            }
            Ok((rx, Self { fd: dup_fd }))
        }

        fn open_with_flags(path: &Path, baud: u32, flags: libc::c_int) -> Result<Self, EspError> {
            let c_path = CString::new(path.as_os_str().as_bytes()).map_err(|_| {
                EspError::InvalidArg(format!("path contains NUL byte: {}", path.display()))
            })?;
            // SAFETY: `c_path` is a valid NUL-terminated C string; `open` is called with
            // non-controlling, non-blocking flags so opening does not acquire a controlling tty.
            let fd = unsafe { libc::open(c_path.as_ptr(), flags) };
            if fd < 0 {
                let err = io::Error::last_os_error();
                return Err(EspError::Io(format!("opening {}: {err}", path.display())));
            }
            let port = Self { fd };
            port.configure_raw(baud, path)?;
            Ok(port)
        }

        fn configure_raw(&self, baud: u32, path: &Path) -> Result<(), EspError> {
            let speed = baud_to_speed(baud).ok_or_else(|| {
                EspError::InvalidArg(format!(
                    "unsupported baud rate {baud} (use standard rates 9600..=4000000)"
                ))
            })?;
            let mut termios = std::mem::MaybeUninit::<libc::termios>::zeroed();
            // SAFETY: `self.fd` is an open file descriptor and `termios.as_mut_ptr()` is valid.
            if unsafe { libc::tcgetattr(self.fd, termios.as_mut_ptr()) } != 0 {
                let err = io::Error::last_os_error();
                return Err(EspError::Io(format!(
                    "tcgetattr on {}: {err}",
                    path.display()
                )));
            }
            // SAFETY: `tcgetattr` succeeded and initialized `termios`.
            let mut tio = unsafe { termios.assume_init() };
            // SAFETY: `tio` is an initialized `libc::termios` struct.
            unsafe { libc::cfmakeraw(&mut tio) };
            // Keep receiver enabled, ignore modem status lines, and clear HUPCL so closing the
            // serial stream never drops DTR and resets the running board.
            tio.c_cflag |= libc::CREAD | libc::CLOCAL;
            tio.c_cflag &= !libc::HUPCL;
            // SAFETY: `tio` is valid and `speed` is a valid `libc::speed_t` constant.
            if unsafe { libc::cfsetspeed(&mut tio, speed) } != 0 {
                let err = io::Error::last_os_error();
                return Err(EspError::Io(format!(
                    "cfsetspeed({baud}) on {}: {err}",
                    path.display()
                )));
            }
            // SAFETY: `self.fd` is open and `tio` is valid.
            if unsafe { libc::tcsetattr(self.fd, libc::TCSANOW, &tio) } != 0 {
                let err = io::Error::last_os_error();
                return Err(EspError::Io(format!(
                    "tcsetattr on {}: {err}",
                    path.display()
                )));
            }
            Ok(())
        }
    }

    impl Drop for LinuxSerialPort {
        fn drop(&mut self) {
            // SAFETY: `self.fd` is owned exclusively by `Self` and closed once on drop.
            let _ = unsafe { libc::close(self.fd) };
        }
    }

    impl Read for LinuxSerialPort {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut pfd = libc::pollfd {
                fd: self.fd,
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: `pfd` points to one valid `pollfd` struct with an open fd.
            let ready = unsafe { libc::poll(&mut pfd, 1, POLL_TIMEOUT_MS) };
            if ready < 0 {
                return Err(io::Error::last_os_error());
            }
            if ready == 0 {
                return Err(io::Error::new(io::ErrorKind::WouldBlock, "poll timeout"));
            }
            if (pfd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0
                && (pfd.revents & libc::POLLIN) == 0
            {
                return Ok(0);
            }
            // SAFETY: `buf` is a valid writable byte slice and `self.fd` is open.
            let n = unsafe { libc::read(self.fd, buf.as_mut_ptr().cast(), buf.len()) };
            if n < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(n as usize)
            }
        }
    }

    impl Write for LinuxSerialPort {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if buf.is_empty() {
                return Ok(0);
            }
            let mut pfd = libc::pollfd {
                fd: self.fd,
                events: libc::POLLOUT,
                revents: 0,
            };
            // SAFETY: `pfd` points to one valid `pollfd` struct with an open fd.
            let ready = unsafe { libc::poll(&mut pfd, 1, WRITE_POLL_TIMEOUT_MS) };
            if ready < 0 {
                return Err(io::Error::last_os_error());
            }
            if ready == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "serial write poll timeout",
                ));
            }
            if (pfd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0
                && (pfd.revents & libc::POLLOUT) == 0
            {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "serial port disconnected",
                ));
            }
            // SAFETY: `buf` is a valid readable byte slice and `self.fd` is open.
            let n = unsafe { libc::write(self.fd, buf.as_ptr().cast(), buf.len()) };
            if n < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(n as usize)
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    pub(super) fn baud_to_speed(baud: u32) -> Option<libc::speed_t> {
        Some(match baud {
            9_600 => libc::B9600,
            19_200 => libc::B19200,
            38_400 => libc::B38400,
            57_600 => libc::B57600,
            115_200 => libc::B115200,
            230_400 => libc::B230400,
            460_800 => libc::B460800,
            921_600 => libc::B921600,
            1_000_000 => libc::B1000000,
            1_500_000 => libc::B1500000,
            2_000_000 => libc::B2000000,
            2_500_000 => libc::B2500000,
            3_000_000 => libc::B3000000,
            4_000_000 => libc::B4000000,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn watch_reader_splits_crlf_and_lf_and_handles_lossy_utf8() {
        let mut input = Cursor::new(b"boot ok\r\nframe 1\ninvalid \xff byte\ntrailing".to_vec());
        let stop = AtomicBool::new(false);
        let mut lines = Vec::new();
        let count = watch_reader(&mut input, None, &stop, |line| {
            lines.push(line.to_owned());
        })
        .unwrap();
        assert_eq!(count, 4);
        assert_eq!(lines[0], "boot ok");
        assert_eq!(lines[1], "frame 1");
        assert!(lines[2].starts_with("invalid "));
        assert_eq!(lines[3], "trailing");
    }

    #[test]
    fn watch_reader_respects_max_lines_and_stop() {
        let mut input = Cursor::new(b"one\ntwo\nthree\n".to_vec());
        let stop = AtomicBool::new(false);
        let mut lines = Vec::new();
        let count = watch_reader(&mut input, Some(2), &stop, |line| {
            lines.push(line.to_owned());
        })
        .unwrap();
        assert_eq!(count, 2);
        assert_eq!(lines, vec!["one", "two"]);

        let mut input2 = Cursor::new(b"never\n".to_vec());
        let stopped = AtomicBool::new(true);
        let mut lines2 = Vec::new();
        let count2 = watch_reader(&mut input2, None, &stopped, |line| {
            lines2.push(line.to_owned());
        })
        .unwrap();
        assert_eq!(count2, 0);
        assert!(lines2.is_empty());
    }

    #[test]
    fn parse_serial_fault_line_recognizes_structured_faults_and_ignores_benign_lines() {
        let a = parse_serial_fault_line("FAULT: csi_timeout csi=250ms isp_int=0x10000006").unwrap();
        assert_eq!(a.code, "csi_timeout");
        assert_eq!(a.detail.as_deref(), Some("csi=250ms isp_int=0x10000006"));

        let b = parse_serial_fault_line("E (450) cam: FAULT: isp_error: reg=0x10000006").unwrap();
        assert_eq!(b.code, "isp_error");
        assert_eq!(b.detail.as_deref(), Some("reg=0x10000006"));

        let c = parse_serial_fault_line("FAULT blank_frame luma_avg=0").unwrap();
        assert_eq!(c.code, "blank_frame");
        assert_eq!(c.detail.as_deref(), Some("luma_avg=0"));

        let d = parse_serial_fault_line("FAULT: sensor_error").unwrap();
        assert_eq!(d.code, "sensor_error");
        assert_eq!(d.detail, None);

        for benign in [
            "I (100) boot: default config loaded",
            "dash: fps=36.0 fault=none faults=0",
            "FAULT: none",
            "FAULT: ok",
            "FAULT: cleared",
            "non_fault: ok",
        ] {
            assert!(
                parse_serial_fault_line(benign).is_none(),
                "unexpected fault parsed from {benign:?}"
            );
        }

        let summary = summarize_serial_faults([
            "I (10) boot: ready",
            "FAULT: dma_underrun ch=0",
            "dash: fps=20.0",
            "FAULT: csi_timeout csi=250ms",
        ]);
        assert_eq!(summary.count, 2);
        assert_eq!(summary.latest.as_ref().unwrap().code, "csi_timeout");
    }
}
