//! Read-only, DTR/RTS-safe serial log watcher for plain UTF-8 firmware logs.
//!
//! Opening a serial port for log watching must never toggle DTR/RTS (which would reset a running
//! MCU or drop it into download mode). On Linux, [`LinuxSerialPort`] opens with
//! `O_RDONLY | O_NOCTTY | O_NONBLOCK`, clears `HUPCL` in raw termios so closing does not drop
//! modem lines, and polls with a short timeout so cancellation exits promptly.

use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::EspError;
use crate::port::SerialPortInfo;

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
        Ok(Box::new(linux::LinuxSerialPort::open(path, baud)?))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (path, baud);
        Err(EspError::Unsupported(
            "direct serial log watching is implemented on Linux only".into(),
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
    use std::io::{self, Read};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    use crate::EspError;

    const POLL_TIMEOUT_MS: libc::c_int = 50;

    pub(super) struct LinuxSerialPort {
        fd: libc::c_int,
    }

    impl LinuxSerialPort {
        pub(super) fn open(path: &Path, baud: u32) -> Result<Self, EspError> {
            let c_path = CString::new(path.as_os_str().as_bytes()).map_err(|_| {
                EspError::InvalidArg(format!("path contains NUL byte: {}", path.display()))
            })?;
            // SAFETY: `c_path` is a valid NUL-terminated C string; `open` is called with standard
            // read-only non-controlling flags so opening does not acquire a controlling tty.
            let fd = unsafe {
                libc::open(
                    c_path.as_ptr(),
                    libc::O_RDONLY | libc::O_NOCTTY | libc::O_NONBLOCK,
                )
            };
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
                    "unsupported baud rate {baud} (use standard rates 9600..=921600)"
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
            // read-only log stream never drops DTR and resets the running board.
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

    fn baud_to_speed(baud: u32) -> Option<libc::speed_t> {
        Some(match baud {
            9_600 => libc::B9600,
            19_200 => libc::B19200,
            38_400 => libc::B38400,
            57_600 => libc::B57600,
            115_200 => libc::B115200,
            230_400 => libc::B230400,
            460_800 => libc::B460800,
            921_600 => libc::B921600,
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
}
