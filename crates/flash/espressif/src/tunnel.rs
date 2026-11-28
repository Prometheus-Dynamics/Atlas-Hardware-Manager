//! Host-side `HMCU` v1 USB-UART / Unix-socket HTTP & WebSocket reverse-proxy tunnel.
//!
//! Bridges a local loopback TCP server (`127.0.0.1:<port>`) over an `HMCU` v1 framed byte
//! transport (DTR/RTS-safe USB-UART serial port or Unix domain socket) so any browser tab or
//! embedded Atlas panel can reach a device's on-chip HTTP and WebSocket UI without Wi-Fi,
//! extra cables, or elevated privileges.
//!
//! # Wire Frame Format (`HMCU` v1)
//!
//! | Offset | Size | Field |
//! |---|---|---|
//! | `0` | 4 | Magic `b"HMCU"` (`[0x48, 0x4D, 0x43, 0x55]`) |
//! | `4` | 1 | `kind`: `1=OPEN`, `2=DATA`, `3=CLOSE`, `4=PING`, `5=PONG` |
//! | `5` | 1 | `flags`: bit 0 = `FLAG_FIN` (`0x01`) |
//! | `6` | 2 | `stream_id`: `u16` LE (`0` = control, `1..=65535` = client streams) |
//! | `8` | 2 | `payload_len`: `u16` LE (`0..=MAX_FRAME_PAYLOAD`) |
//! | `10` | `payload_len` | Raw payload bytes (HTTP/1.1 or RFC 6455 WebSocket bytes) |
//! | `10+len` | 2 | `crc16`: `u16` LE (CRC-16/CCITT-FALSE over bytes `4..10+len`) |

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::port::SerialPortInfo;
use crate::watch::{SerialRwPair, open_serial_rw};

/// 4-byte sync magic prefix for every `HMCU` v1 tunnel frame.
pub const FRAME_MAGIC: [u8; 4] = *b"HMCU";
/// Header length in bytes (`magic[4] + kind[1] + flags[1] + stream_id[2] + len[2]`).
pub const FRAME_HEADER_LEN: usize = 10;
/// Trailer length in bytes (`crc16[2]`).
pub const FRAME_TRAILER_LEN: usize = 2;
/// Maximum payload bytes per single `HMCU` frame.
pub const MAX_FRAME_PAYLOAD: usize = 1024;
/// Maximum encoded wire bytes for one `HMCU` frame.
pub const MAX_WIRE_FRAME_LEN: usize = FRAME_HEADER_LEN + MAX_FRAME_PAYLOAD + FRAME_TRAILER_LEN;

/// Frame kind: host opens a new logical TCP/HTTP/WS stream.
pub const KIND_OPEN: u8 = 1;
/// Frame kind: raw stream data bytes (bidirectional).
pub const KIND_DATA: u8 = 2;
/// Frame kind: close logical stream (bidirectional).
pub const KIND_CLOSE: u8 = 3;
/// Frame kind: health / RTT ping (`stream_id = 0`).
pub const KIND_PING: u8 = 4;
/// Frame kind: health / RTT pong (`stream_id = 0`, payload echoed verbatim).
pub const KIND_PONG: u8 = 5;

/// Optional flag on [`KIND_DATA`] indicating the final chunk before stream close.
pub const FLAG_FIN: u8 = 0x01;

/// Default local loopback bind port for `atlas-next esp ui-proxy`.
pub const DEFAULT_TUNNEL_PORT: u16 = 5810;

/// Default interval between keepalive `PING` frames.
pub const DEFAULT_PING_INTERVAL: Duration = Duration::from_secs(2);

/// Default timeout for a single-`PING` non-intrusive `HMCU` v1 probe.
pub const DEFAULT_PROBE_TIMEOUT: Duration = Duration::from_millis(300);

const TX_QUEUE_CAPACITY: usize = 512;
const MAX_PENDING_PINGS: usize = 16;

/// CRC-16/CCITT-FALSE (poly `0x1021`, init `0xFFFF`, no reflection, xorout `0x0000`).
///
/// Canonical check value: `crc16_ccitt(b"123456789") == 0x29B1`.
#[must_use]
pub fn crc16_ccitt(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in bytes {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// Encodes one `HMCU` v1 frame into `out` and returns the total wire length.
pub fn encode_frame_into(
    kind: u8,
    flags: u8,
    stream_id: u16,
    payload: &[u8],
    out: &mut [u8],
) -> Result<usize, EspError> {
    if !(KIND_OPEN..=KIND_PONG).contains(&kind) {
        return Err(EspError::InvalidArg(format!(
            "invalid HMCU frame kind {kind}"
        )));
    }
    if payload.len() > MAX_FRAME_PAYLOAD {
        return Err(EspError::InvalidArg(format!(
            "HMCU payload length {} exceeds max {MAX_FRAME_PAYLOAD}",
            payload.len()
        )));
    }
    let total = FRAME_HEADER_LEN + payload.len() + FRAME_TRAILER_LEN;
    if out.len() < total {
        return Err(EspError::InvalidArg(format!(
            "HMCU output buffer too small ({} < {total})",
            out.len()
        )));
    }
    out[0..4].copy_from_slice(&FRAME_MAGIC);
    out[4] = kind;
    out[5] = flags;
    out[6..8].copy_from_slice(&stream_id.to_le_bytes());
    out[8..10].copy_from_slice(&(payload.len() as u16).to_le_bytes());
    let payload_end = FRAME_HEADER_LEN + payload.len();
    out[FRAME_HEADER_LEN..payload_end].copy_from_slice(payload);
    let crc = crc16_ccitt(&out[4..payload_end]);
    out[payload_end..total].copy_from_slice(&crc.to_le_bytes());
    Ok(total)
}

/// Encodes one `HMCU` v1 frame into a newly allocated `Vec<u8>`.
pub fn encode_frame(
    kind: u8,
    flags: u8,
    stream_id: u16,
    payload: &[u8],
) -> Result<Vec<u8>, EspError> {
    if payload.len() > MAX_FRAME_PAYLOAD {
        return Err(EspError::InvalidArg(format!(
            "HMCU payload length {} exceeds max {MAX_FRAME_PAYLOAD}",
            payload.len()
        )));
    }
    let total = FRAME_HEADER_LEN + payload.len() + FRAME_TRAILER_LEN;
    let mut buf = vec![0u8; total];
    encode_frame_into(kind, flags, stream_id, payload, &mut buf)?;
    Ok(buf)
}

/// Decoded, CRC-verified `HMCU` v1 frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub kind: u8,
    pub flags: u8,
    pub stream_id: u16,
    pub payload: Vec<u8>,
}

/// Streaming `HMCU` v1 frame decoder that resynchronizes across interleaved ASCII logs and
/// binary camera frames (`BTC4` / `0xB7 0xC4`) on the same transport.
#[derive(Debug)]
pub struct FrameDecoder {
    buf: [u8; MAX_WIRE_FRAME_LEN],
    len: usize,
    expected: usize,
    pub frames_ok: u64,
    pub crc_errors: u64,
}

impl FrameDecoder {
    /// Creates an empty decoder synced to search for [`FRAME_MAGIC`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buf: [0u8; MAX_WIRE_FRAME_LEN],
            len: 0,
            expected: 0,
            frames_ok: 0,
            crc_errors: 0,
        }
    }

    /// Feeds one incoming wire byte, returning `Some(Frame)` when a CRC-verified frame completes.
    pub fn push_byte(&mut self, byte: u8) -> Option<Frame> {
        if self.len < 4 {
            if byte == FRAME_MAGIC[self.len] {
                self.buf[self.len] = byte;
                self.len += 1;
            } else if byte == FRAME_MAGIC[0] {
                self.buf[0] = byte;
                self.len = 1;
            } else {
                self.len = 0;
            }
            return None;
        }

        self.buf[self.len] = byte;
        self.len += 1;

        if self.len == FRAME_HEADER_LEN {
            let kind = self.buf[4];
            let payload_len = usize::from(u16::from_le_bytes([self.buf[8], self.buf[9]]));
            if !(KIND_OPEN..=KIND_PONG).contains(&kind) || payload_len > MAX_FRAME_PAYLOAD {
                self.resync_after_bad_header();
                return None;
            }
            self.expected = FRAME_HEADER_LEN + payload_len + FRAME_TRAILER_LEN;
            return None;
        }

        if self.expected > 0 && self.len == self.expected {
            let total = self.expected;
            let payload_end = total - FRAME_TRAILER_LEN;
            let got_crc = u16::from_le_bytes([self.buf[payload_end], self.buf[payload_end + 1]]);
            let want_crc = crc16_ccitt(&self.buf[4..payload_end]);
            if got_crc == want_crc {
                let kind = self.buf[4];
                let flags = self.buf[5];
                let stream_id = u16::from_le_bytes([self.buf[6], self.buf[7]]);
                let payload = self.buf[FRAME_HEADER_LEN..payload_end].to_vec();
                self.len = 0;
                self.expected = 0;
                self.frames_ok = self.frames_ok.wrapping_add(1);
                return Some(Frame {
                    kind,
                    flags,
                    stream_id,
                    payload,
                });
            }
            self.crc_errors = self.crc_errors.wrapping_add(1);
            self.resync_after_bad_header();
        }
        None
    }

    fn resync_after_bad_header(&mut self) {
        let filled = self.len;
        self.len = 0;
        self.expected = 0;
        let mut start = 1usize;
        while start < filled {
            if self.buf[start] == FRAME_MAGIC[0] {
                let rem = filled - start;
                let check = rem.min(4);
                let matched = self.buf[start..start + check] == FRAME_MAGIC[..check];
                if matched {
                    self.buf.copy_within(start..filled, 0);
                    self.len = rem;
                    if self.len >= FRAME_HEADER_LEN {
                        let kind = self.buf[4];
                        let payload_len =
                            usize::from(u16::from_le_bytes([self.buf[8], self.buf[9]]));
                        if (KIND_OPEN..=KIND_PONG).contains(&kind)
                            && payload_len <= MAX_FRAME_PAYLOAD
                        {
                            let exp = FRAME_HEADER_LEN + payload_len + FRAME_TRAILER_LEN;
                            if self.len < exp {
                                self.expected = exp;
                                return;
                            }
                        }
                        self.len = 0;
                        start += 1;
                        continue;
                    }
                    return;
                }
            }
            start += 1;
        }
    }
}

impl Default for FrameDecoder {
    fn default() -> Self {
        Self::new()
    }
}

/// Transport endpoint backing an active `HMCU` v1 tunnel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TunnelTransport {
    /// DTR/RTS-safe USB-UART serial port already vetted by [`crate::UsbFilter`].
    Serial {
        path: PathBuf,
        baud: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        serial: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        vid_pid: Option<String>,
    },
    /// Unix domain stream socket (used by virtual targets, emulators, or serial bridges).
    UnixSocket { path: PathBuf },
}

impl TunnelTransport {
    /// Builds a [`TunnelTransport::Serial`] descriptor from an allowlisted [`SerialPortInfo`].
    #[must_use]
    pub fn from_serial_port(port: &SerialPortInfo, baud: u32) -> Self {
        Self::Serial {
            path: port.path.clone(),
            baud,
            serial: port.serial.clone(),
            vid_pid: Some(format!("{:04x}:{:04x}", port.vid, port.pid)),
        }
    }
}

/// Validates and normalizes a Unix domain socket path (`unix:///path` or `/path`), rejecting
/// empty paths, NUL bytes, and parent directory (`..`) traversal components.
pub fn validate_unix_socket_path(raw: &str) -> Result<PathBuf, EspError> {
    let trimmed = raw.trim();
    let stripped = trimmed.strip_prefix("unix://").unwrap_or(trimmed);
    if stripped.is_empty() {
        return Err(EspError::InvalidArg("unix socket path is empty".into()));
    }
    if stripped.bytes().any(|b| b == 0) {
        return Err(EspError::InvalidArg(
            "unix socket path contains NUL byte".into(),
        ));
    }
    let path = PathBuf::from(stripped);
    for component in path.components() {
        if matches!(component, Component::ParentDir) {
            return Err(EspError::InvalidArg(format!(
                "unix socket path must not contain '..': {stripped}"
            )));
        }
    }
    Ok(path)
}

/// Configuration for starting a host-side `HMCU` v1 HTTP/WS reverse-proxy tunnel.
#[derive(Clone, Debug)]
pub struct TunnelConfig {
    /// Stable caller-assigned tunnel identifier.
    pub id: String,
    /// Human-readable label shown in CLI/UI status.
    pub label: String,
    /// Local loopback bind address (non-loopback addresses are refused fail-closed).
    pub bind_addr: SocketAddr,
    /// Interval between keepalive `PING` frames.
    pub ping_interval: Duration,
    /// Transport metadata reported in [`TunnelStatus`].
    pub transport: TunnelTransport,
}

impl TunnelConfig {
    /// Creates a loopback config bound to `127.0.0.1:<port>` (use `0` for an ephemeral port).
    #[must_use]
    pub fn loopback(
        id: impl Into<String>,
        label: impl Into<String>,
        port: u16,
        transport: TunnelTransport,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
            ping_interval: DEFAULT_PING_INTERVAL,
            transport,
        }
    }
}

/// Live status and telemetry snapshot for an active `HMCU` v1 tunnel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TunnelStatus {
    pub id: String,
    pub label: String,
    pub transport: TunnelTransport,
    pub listen_addr: String,
    pub url: String,
    pub running: bool,
    pub frames_ok: u64,
    pub crc_errors: u64,
    pub bytes_tx: u64,
    pub bytes_rx: u64,
    pub active_streams: usize,
    pub total_streams: u64,
    pub rtt_ms: Option<f64>,
    pub pings_sent: u64,
    pub pongs_received: u64,
    pub last_error: Option<String>,
}

struct TunnelShared {
    id: String,
    label: String,
    transport: TunnelTransport,
    listen_addr: SocketAddr,
    stop: AtomicBool,
    running: AtomicBool,
    streams: Mutex<HashMap<u16, Arc<Mutex<TcpStream>>>>,
    next_stream_id: AtomicU16,
    pending_pings: Mutex<HashMap<u64, Instant>>,
    has_rtt: AtomicBool,
    rtt_ms_bits: AtomicU64,
    frames_ok: AtomicU64,
    crc_errors: AtomicU64,
    bytes_tx: AtomicU64,
    bytes_rx: AtomicU64,
    total_streams: AtomicU64,
    pings_sent: AtomicU64,
    pongs_received: AtomicU64,
    last_error: Mutex<Option<String>>,
}

impl TunnelShared {
    fn snapshot(&self) -> TunnelStatus {
        let active_streams = self
            .streams
            .lock()
            .map(|guard| guard.len())
            .unwrap_or_default();
        let last_error = self.last_error.lock().ok().and_then(|guard| guard.clone());
        let rtt_ms = if self.has_rtt.load(Ordering::Acquire) {
            Some(f64::from_bits(self.rtt_ms_bits.load(Ordering::Relaxed)))
        } else {
            None
        };
        let listen_addr = self.listen_addr.to_string();
        let url = format!("http://{listen_addr}/");
        TunnelStatus {
            id: self.id.clone(),
            label: self.label.clone(),
            transport: self.transport.clone(),
            listen_addr,
            url,
            running: self.running.load(Ordering::Acquire) && !self.stop.load(Ordering::Acquire),
            frames_ok: self.frames_ok.load(Ordering::Relaxed),
            crc_errors: self.crc_errors.load(Ordering::Relaxed),
            bytes_tx: self.bytes_tx.load(Ordering::Relaxed),
            bytes_rx: self.bytes_rx.load(Ordering::Relaxed),
            active_streams,
            total_streams: self.total_streams.load(Ordering::Relaxed),
            rtt_ms,
            pings_sent: self.pings_sent.load(Ordering::Relaxed),
            pongs_received: self.pongs_received.load(Ordering::Relaxed),
            last_error,
        }
    }

    fn set_error(&self, message: String) {
        if let Ok(mut guard) = self.last_error.lock() {
            *guard = Some(message);
        }
    }

    fn record_rtt(&self, elapsed: Duration) {
        let rounded = (elapsed.as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
        self.rtt_ms_bits.store(rounded.to_bits(), Ordering::Relaxed);
        self.has_rtt.store(true, Ordering::Release);
    }

    fn allocate_stream_id(&self, streams: &HashMap<u16, Arc<Mutex<TcpStream>>>) -> Option<u16> {
        for _ in 0..u16::MAX {
            let candidate = self.next_stream_id.fetch_add(1, Ordering::Relaxed);
            if candidate == 0 {
                continue;
            }
            if !streams.contains_key(&candidate) {
                return Some(candidate);
            }
        }
        None
    }

    fn close_all_streams(&self) {
        if let Ok(mut guard) = self.streams.lock() {
            for (_, stream) in guard.drain() {
                if let Ok(tcp) = stream.lock() {
                    let _ = tcp.shutdown(Shutdown::Both);
                }
            }
        }
    }
}

/// Running handle to a host-side `HMCU` v1 HTTP/WS loopback reverse-proxy tunnel.
///
/// Stopping or dropping the handle cleanly shuts down the TCP listener, closes active streams,
/// and joins the background transport threads.
pub struct TunnelHandle {
    shared: Arc<TunnelShared>,
    tx_queue: Option<mpsc::SyncSender<Vec<u8>>>,
    threads: Vec<JoinHandle<()>>,
}

impl std::fmt::Debug for TunnelHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TunnelHandle")
            .field("id", &self.shared.id)
            .field("listen_addr", &self.shared.listen_addr)
            .field("running", &self.shared.running.load(Ordering::Relaxed))
            .finish()
    }
}

impl TunnelHandle {
    /// Returns the bound local loopback address (`127.0.0.1:<port>`).
    #[must_use]
    pub fn listen_addr(&self) -> SocketAddr {
        self.shared.listen_addr
    }

    /// Returns the loopback HTTP URL (`http://127.0.0.1:<port>/`).
    #[must_use]
    pub fn url(&self) -> String {
        format!("http://{}/", self.shared.listen_addr)
    }

    /// Returns a live status and telemetry snapshot for this tunnel.
    #[must_use]
    pub fn status(&self) -> TunnelStatus {
        self.shared.snapshot()
    }

    /// Signals the tunnel to stop and joins its worker threads.
    pub fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        self.shared.running.store(false, Ordering::Release);
        self.tx_queue.take();
        self.shared.close_all_streams();
        // Wake blocking `TcpListener::accept()` promptly.
        let _ = TcpStream::connect_timeout(&self.shared.listen_addr, Duration::from_millis(100));
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }
}

impl Drop for TunnelHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Starts an `HMCU` v1 reverse-proxy tunnel over an allowlisted serial port or Unix domain socket.
pub fn start_tunnel(config: TunnelConfig) -> Result<TunnelHandle, EspError> {
    if !config.bind_addr.ip().is_loopback() {
        return Err(EspError::InvalidArg(format!(
            "refused non-loopback bind address {}; only loopback (127.0.0.1 / ::1) is allowed",
            config.bind_addr
        )));
    }

    let (reader, writer): SerialRwPair = match &config.transport {
        TunnelTransport::Serial { path, baud, .. } => open_serial_rw(path, *baud)?,
        TunnelTransport::UnixSocket { path } => open_unix_rw(path)?,
    };

    start_tunnel_over_streams(reader, writer, config)
}

/// Result of a single-`PING` non-intrusive `HMCU` v1 transport probe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TunnelProbeResult {
    pub responsive: bool,
    pub rtt_ms: Option<f64>,
    pub frames_ok: u64,
    pub crc_errors: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Non-intrusively sends a single `HMCU` v1 `PING` over an allowlisted serial port or Unix domain
/// socket and waits up to `timeout` for the matching `PONG` echo (ignoring interleaved ASCII logs
/// and binary `BTC4` noise).
pub fn probe_tunnel(
    transport: &TunnelTransport,
    timeout: Duration,
) -> Result<TunnelProbeResult, EspError> {
    let (reader, writer): SerialRwPair = match transport {
        TunnelTransport::Serial { path, baud, .. } => open_serial_rw(path, *baud)?,
        TunnelTransport::UnixSocket { path } => open_unix_rw(path)?,
    };
    probe_tunnel_over_streams(reader, writer, timeout)
}

/// Non-intrusively probes an `HMCU` v1 peer over arbitrary `Read` and `Write` streams.
pub fn probe_tunnel_over_streams<R, W>(
    mut reader: R,
    mut writer: W,
    timeout: Duration,
) -> Result<TunnelProbeResult, EspError>
where
    R: Read,
    W: Write,
{
    let effective_timeout = if timeout.is_zero() {
        DEFAULT_PROBE_TIMEOUT
    } else {
        timeout
    };
    let nonce: u64 = 0x484D_4355_0000_0001;
    let nonce_bytes = nonce.to_le_bytes();
    let ping = encode_frame(KIND_PING, 0, 0, &nonce_bytes)?;

    let stop = AtomicBool::new(false);
    let sent_at = Instant::now();
    write_all_retrying(&mut writer, &ping, &stop)
        .map_err(|err| EspError::Io(format!("sending HMCU probe ping: {err}")))?;

    let deadline = sent_at + effective_timeout;
    let mut decoder = FrameDecoder::new();
    let mut buf = [0u8; 1024];

    while Instant::now() < deadline {
        match reader.read(&mut buf) {
            Ok(0) => {
                return Ok(TunnelProbeResult {
                    responsive: false,
                    rtt_ms: None,
                    frames_ok: decoder.frames_ok,
                    crc_errors: decoder.crc_errors,
                    detail: Some("transport closed before HMCU PONG".into()),
                });
            }
            Ok(n) => {
                for &byte in &buf[..n] {
                    if let Some(frame) = decoder.push_byte(byte)
                        && frame.kind == KIND_PONG
                        && frame.stream_id == 0
                        && frame.payload == nonce_bytes
                    {
                        let rtt_ms =
                            (sent_at.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
                        return Ok(TunnelProbeResult {
                            responsive: true,
                            rtt_ms: Some(rtt_ms),
                            frames_ok: decoder.frames_ok,
                            crc_errors: decoder.crc_errors,
                            detail: None,
                        });
                    }
                }
            }
            Err(err)
                if err.kind() == io::ErrorKind::WouldBlock
                    || err.kind() == io::ErrorKind::TimedOut
                    || err.kind() == io::ErrorKind::Interrupted =>
            {
                continue;
            }
            Err(err) => {
                return Err(EspError::Io(format!("reading HMCU probe response: {err}")));
            }
        }
    }

    Ok(TunnelProbeResult {
        responsive: false,
        rtt_ms: None,
        frames_ok: decoder.frames_ok,
        crc_errors: decoder.crc_errors,
        detail: Some(format!(
            "no HMCU PONG within {} ms",
            effective_timeout.as_millis()
        )),
    })
}

/// Validated, normalized direct on-device LAN / USB-NCM / loopback HTTP endpoint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectDeviceUrl {
    pub normalized_url: String,
    pub host: String,
    pub port: u16,
}

/// Returns `true` iff `ip` is an RFC 1918 private, link-local, unique-local, or loopback address
/// permitted for direct on-device LAN / USB-NCM Web UI embedding.
#[must_use]
pub fn is_allowed_local_device_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || v4.is_loopback(),
        IpAddr::V6(v6) => {
            let first = v6.segments()[0];
            let is_link_local = (first & 0xffc0) == 0xfe80;
            let is_ula = (first & 0xfe00) == 0xfc00;
            v6.is_loopback() || is_link_local || is_ula
        }
    }
}

/// Validates and normalizes a direct on-device HTTP URL (`http://<rfc1918-or-link-local-ip>[:port]/`),
/// strictly refusing external/public IPs, arbitrary hostnames, non-HTTP schemes (`https:`, `file:`,
/// `javascript:`, etc.), embedded credentials, query/fragment injection, and `..` path traversal.
pub fn validate_direct_device_http_url(raw: &str) -> Result<DirectDeviceUrl, EspError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(EspError::InvalidArg("device HTTP URL is empty".into()));
    }
    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '?' | '#' | '\\' | '@'))
    {
        return Err(EspError::InvalidArg(format!(
            "refused device URL {trimmed:?}: contains disallowed characters"
        )));
    }

    let rest = if let Some(idx) = trimmed.find("://") {
        let scheme = &trimmed[..idx];
        if !scheme.eq_ignore_ascii_case("http") {
            return Err(EspError::InvalidArg(format!(
                "refused scheme {scheme:?}; only plain http:// on-device LAN/USB-NCM endpoints are allowed"
            )));
        }
        &trimmed[idx + 3..]
    } else {
        trimmed
    };

    let (authority, path) = match rest.find('/') {
        Some(slash) => (&rest[..slash], &rest[slash..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err(EspError::InvalidArg("device HTTP URL missing host".into()));
    }
    if path.split('/').any(|seg| seg == "..") {
        return Err(EspError::InvalidArg(format!(
            "refused device URL path traversal: {path:?}"
        )));
    }

    let (ip, port): (IpAddr, u16) = if let Some(after_open) = authority.strip_prefix('[') {
        let close = after_open
            .find(']')
            .ok_or_else(|| EspError::InvalidArg(format!("malformed IPv6 host in {authority:?}")))?;
        let ipv6_str = &after_open[..close];
        let ipv6: Ipv6Addr = ipv6_str.parse().map_err(|_| {
            EspError::InvalidArg(format!(
                "refused host {ipv6_str:?}; only literal RFC1918/link-local/loopback IP addresses are allowed"
            ))
        })?;
        let remainder = &after_open[close + 1..];
        let port = if remainder.is_empty() {
            80
        } else if let Some(p_str) = remainder.strip_prefix(':') {
            parse_nonzero_port(p_str)?
        } else {
            return Err(EspError::InvalidArg(format!(
                "malformed port suffix in {authority:?}"
            )));
        };
        (IpAddr::V6(ipv6), port)
    } else {
        let (host_str, port) = match authority.rsplit_once(':') {
            Some((h, p)) => (h, parse_nonzero_port(p)?),
            None => (authority, 80),
        };
        let ipv4: Ipv4Addr = host_str.parse().map_err(|_| {
            EspError::InvalidArg(format!(
                "refused host {host_str:?}; only literal RFC1918/link-local/loopback IP addresses are allowed"
            ))
        })?;
        (IpAddr::V4(ipv4), port)
    };

    if !is_allowed_local_device_ip(ip) {
        return Err(EspError::InvalidArg(format!(
            "refused non-local IP address {ip}; only RFC 1918 (10/8, 172.16/12, 192.168/16), link-local (169.254/16, fe80::/10), ULA (fc00::/7), or loopback are allowed"
        )));
    }

    let host = ip.to_string();
    let normalized_url = match (ip, port) {
        (IpAddr::V4(_), 80) => format!("http://{host}{path}"),
        (IpAddr::V4(_), p) => format!("http://{host}:{p}{path}"),
        (IpAddr::V6(_), 80) => format!("http://[{host}]{path}"),
        (IpAddr::V6(_), p) => format!("http://[{host}]:{p}{path}"),
    };

    Ok(DirectDeviceUrl {
        normalized_url,
        host,
        port,
    })
}

fn parse_nonzero_port(raw: &str) -> Result<u16, EspError> {
    match raw.parse::<u16>() {
        Ok(p) if p > 0 => Ok(p),
        _ => Err(EspError::InvalidArg(format!(
            "invalid HTTP port {raw:?} (expected 1..=65535)"
        ))),
    }
}

/// Starts an `HMCU` v1 reverse-proxy tunnel over arbitrary `Read + Send` and `Write + Send`
/// transport streams (useful for deterministic in-memory or socket-pair tests without hardware).
pub fn start_tunnel_over_streams<R, W>(
    reader: R,
    writer: W,
    config: TunnelConfig,
) -> Result<TunnelHandle, EspError>
where
    R: Read + Send + 'static,
    W: Write + Send + 'static,
{
    if !config.bind_addr.ip().is_loopback() {
        return Err(EspError::InvalidArg(format!(
            "refused non-loopback bind address {}; only loopback (127.0.0.1 / ::1) is allowed",
            config.bind_addr
        )));
    }

    let listener = TcpListener::bind(config.bind_addr).map_err(|err| {
        EspError::Io(format!(
            "binding local tunnel listener on {}: {err}",
            config.bind_addr
        ))
    })?;
    let listen_addr = listener
        .local_addr()
        .map_err(|err| EspError::Io(format!("reading tunnel listener address: {err}")))?;

    let shared = Arc::new(TunnelShared {
        id: config.id,
        label: config.label,
        transport: config.transport,
        listen_addr,
        stop: AtomicBool::new(false),
        running: AtomicBool::new(true),
        streams: Mutex::new(HashMap::new()),
        next_stream_id: AtomicU16::new(1),
        pending_pings: Mutex::new(HashMap::new()),
        has_rtt: AtomicBool::new(false),
        rtt_ms_bits: AtomicU64::new(0),
        frames_ok: AtomicU64::new(0),
        crc_errors: AtomicU64::new(0),
        bytes_tx: AtomicU64::new(0),
        bytes_rx: AtomicU64::new(0),
        total_streams: AtomicU64::new(0),
        pings_sent: AtomicU64::new(0),
        pongs_received: AtomicU64::new(0),
        last_error: Mutex::new(None),
    });

    let (tx_queue, rx_queue) = mpsc::sync_channel::<Vec<u8>>(TX_QUEUE_CAPACITY);
    let ping_interval = if config.ping_interval.is_zero() {
        DEFAULT_PING_INTERVAL
    } else {
        config.ping_interval
    };

    let tx_thread = spawn_tx_thread(Arc::clone(&shared), writer, rx_queue, ping_interval)?;
    let rx_thread = spawn_rx_thread(Arc::clone(&shared), reader, tx_queue.clone())?;
    let accept_thread = spawn_accept_thread(Arc::clone(&shared), listener, tx_queue.clone())?;

    Ok(TunnelHandle {
        shared,
        tx_queue: Some(tx_queue),
        threads: vec![accept_thread, tx_thread, rx_thread],
    })
}

fn open_unix_rw(path: &Path) -> Result<SerialRwPair, EspError> {
    #[cfg(unix)]
    {
        use std::os::unix::net::UnixStream;

        let stream = UnixStream::connect(path).map_err(|err| {
            EspError::Io(format!(
                "connecting to unix socket {}: {err}",
                path.display()
            ))
        })?;
        let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let writer = stream.try_clone().map_err(|err| {
            EspError::Io(format!("cloning unix socket {}: {err}", path.display()))
        })?;
        Ok((Box::new(stream), Box::new(writer)))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Err(EspError::Unsupported(
            "Unix domain socket tunnels are supported on Unix platforms only".into(),
        ))
    }
}

fn spawn_tx_thread<W: Write + Send + 'static>(
    shared: Arc<TunnelShared>,
    mut writer: W,
    rx_queue: mpsc::Receiver<Vec<u8>>,
    ping_interval: Duration,
) -> Result<JoinHandle<()>, EspError> {
    thread::Builder::new()
        .name(format!("hmcu-tx-{}", shared.id))
        .spawn(move || {
            let mut next_ping_at = Instant::now();
            let mut ping_seq: u64 = 1;

            while !shared.stop.load(Ordering::Acquire) && shared.running.load(Ordering::Acquire) {
                if Instant::now() >= next_ping_at {
                    let nonce = ping_seq;
                    ping_seq = ping_seq.wrapping_add(1);
                    if let Ok(frame) = encode_frame(KIND_PING, 0, 0, &nonce.to_le_bytes()) {
                        if let Ok(mut pending) = shared.pending_pings.lock() {
                            if pending.len() >= MAX_PENDING_PINGS
                                && let Some(&oldest) = pending.keys().min()
                            {
                                pending.remove(&oldest);
                            }
                            pending.insert(nonce, Instant::now());
                        }
                        if let Err(err) = write_all_retrying(&mut writer, &frame, &shared.stop) {
                            if !shared.stop.load(Ordering::Acquire) {
                                shared.set_error(format!("tunnel TX ping write failed: {err}"));
                                shared.running.store(false, Ordering::Release);
                            }
                            break;
                        }
                        shared
                            .bytes_tx
                            .fetch_add(frame.len() as u64, Ordering::Relaxed);
                        shared.pings_sent.fetch_add(1, Ordering::Relaxed);
                    }
                    next_ping_at = Instant::now() + ping_interval;
                }

                match rx_queue.recv_timeout(Duration::from_millis(50)) {
                    Ok(frame) => {
                        if let Err(err) = write_all_retrying(&mut writer, &frame, &shared.stop) {
                            if !shared.stop.load(Ordering::Acquire) {
                                shared.set_error(format!("tunnel TX write failed: {err}"));
                                shared.running.store(false, Ordering::Release);
                            }
                            break;
                        }
                        shared
                            .bytes_tx
                            .fetch_add(frame.len() as u64, Ordering::Relaxed);
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .map_err(|err| EspError::Io(format!("spawning tunnel TX thread: {err}")))
}

fn write_all_retrying<W: Write>(
    writer: &mut W,
    mut data: &[u8],
    stop: &AtomicBool,
) -> io::Result<()> {
    while !data.is_empty() {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        match writer.write(data) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "transport write returned 0 bytes",
                ));
            }
            Ok(n) => data = &data[n..],
            Err(err)
                if err.kind() == io::ErrorKind::Interrupted
                    || err.kind() == io::ErrorKind::WouldBlock
                    || err.kind() == io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(err) => return Err(err),
        }
    }
    let _ = writer.flush();
    Ok(())
}

fn spawn_rx_thread<R: Read + Send + 'static>(
    shared: Arc<TunnelShared>,
    mut reader: R,
    tx_queue: mpsc::SyncSender<Vec<u8>>,
) -> Result<JoinHandle<()>, EspError> {
    thread::Builder::new()
        .name(format!("hmcu-rx-{}", shared.id))
        .spawn(move || {
            let mut decoder = FrameDecoder::new();
            let mut buf = [0u8; 4096];

            while !shared.stop.load(Ordering::Acquire) && shared.running.load(Ordering::Acquire) {
                match reader.read(&mut buf) {
                    Ok(0) => {
                        if !shared.stop.load(Ordering::Acquire) {
                            shared.set_error("tunnel transport closed (EOF)".into());
                            shared.running.store(false, Ordering::Release);
                        }
                        break;
                    }
                    Ok(n) => {
                        for &byte in &buf[..n] {
                            if let Some(frame) = decoder.push_byte(byte) {
                                shared.frames_ok.store(decoder.frames_ok, Ordering::Relaxed);
                                shared
                                    .crc_errors
                                    .store(decoder.crc_errors, Ordering::Relaxed);
                                handle_device_frame(&shared, &tx_queue, frame);
                            } else {
                                shared
                                    .crc_errors
                                    .store(decoder.crc_errors, Ordering::Relaxed);
                            }
                        }
                    }
                    Err(err)
                        if err.kind() == io::ErrorKind::WouldBlock
                            || err.kind() == io::ErrorKind::TimedOut
                            || err.kind() == io::ErrorKind::Interrupted =>
                    {
                        continue;
                    }
                    Err(err) => {
                        if !shared.stop.load(Ordering::Acquire) {
                            shared.set_error(format!("tunnel RX read failed: {err}"));
                            shared.running.store(false, Ordering::Release);
                        }
                        break;
                    }
                }
            }

            shared.close_all_streams();
        })
        .map_err(|err| EspError::Io(format!("spawning tunnel RX thread: {err}")))
}

fn handle_device_frame(shared: &TunnelShared, tx_queue: &mpsc::SyncSender<Vec<u8>>, frame: Frame) {
    match frame.kind {
        KIND_PONG => {
            shared.pongs_received.fetch_add(1, Ordering::Relaxed);
            if frame.payload.len() == 8 {
                let mut raw = [0u8; 8];
                raw.copy_from_slice(&frame.payload);
                let nonce = u64::from_le_bytes(raw);
                let sent_at = shared
                    .pending_pings
                    .lock()
                    .ok()
                    .and_then(|mut pending| pending.remove(&nonce));
                if let Some(sent_at) = sent_at {
                    shared.record_rtt(sent_at.elapsed());
                }
            }
        }
        KIND_PING => {
            if let Ok(pong) = encode_frame(KIND_PONG, 0, 0, &frame.payload) {
                let _ = tx_queue.try_send(pong);
            }
        }
        KIND_DATA if frame.stream_id != 0 => {
            let target = shared
                .streams
                .lock()
                .ok()
                .and_then(|guard| guard.get(&frame.stream_id).cloned());
            if let Some(stream) = target {
                let write_failed = if let Ok(mut tcp) = stream.lock() {
                    let res = if frame.payload.is_empty() {
                        Ok(())
                    } else {
                        tcp.write_all(&frame.payload).and_then(|()| tcp.flush())
                    };
                    if res.is_ok() {
                        shared
                            .bytes_rx
                            .fetch_add(frame.payload.len() as u64, Ordering::Relaxed);
                        if (frame.flags & FLAG_FIN) != 0 {
                            let _ = tcp.shutdown(Shutdown::Write);
                        }
                        false
                    } else {
                        true
                    }
                } else {
                    true
                };

                if write_failed {
                    if let Ok(mut guard) = shared.streams.lock() {
                        guard.remove(&frame.stream_id);
                    }
                    if let Ok(close) = encode_frame(KIND_CLOSE, 0, frame.stream_id, &[]) {
                        let _ = tx_queue.try_send(close);
                    }
                }
            }
        }
        KIND_CLOSE if frame.stream_id != 0 => {
            let removed = shared
                .streams
                .lock()
                .ok()
                .and_then(|mut guard| guard.remove(&frame.stream_id));
            if let Some(stream) = removed
                && let Ok(tcp) = stream.lock()
            {
                let _ = tcp.shutdown(Shutdown::Both);
            }
        }
        _ => {}
    }
}

fn spawn_accept_thread(
    shared: Arc<TunnelShared>,
    listener: TcpListener,
    tx_queue: mpsc::SyncSender<Vec<u8>>,
) -> Result<JoinHandle<()>, EspError> {
    thread::Builder::new()
        .name(format!("hmcu-accept-{}", shared.id))
        .spawn(move || {
            for incoming in listener.incoming() {
                if shared.stop.load(Ordering::Acquire) || !shared.running.load(Ordering::Acquire) {
                    break;
                }
                let Ok(stream) = incoming else {
                    continue;
                };
                if shared.stop.load(Ordering::Acquire) || !shared.running.load(Ordering::Acquire) {
                    let _ = stream.shutdown(Shutdown::Both);
                    break;
                }
                let _ = stream.set_nodelay(true);
                let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

                let Ok(writer_clone) = stream.try_clone() else {
                    let _ = stream.shutdown(Shutdown::Both);
                    continue;
                };

                let sid = {
                    let Ok(mut guard) = shared.streams.lock() else {
                        let _ = stream.shutdown(Shutdown::Both);
                        continue;
                    };
                    let Some(sid) = shared.allocate_stream_id(&guard) else {
                        let _ = stream.shutdown(Shutdown::Both);
                        continue;
                    };
                    guard.insert(sid, Arc::new(Mutex::new(writer_clone)));
                    sid
                };
                shared.total_streams.fetch_add(1, Ordering::Relaxed);

                if let Ok(open_frame) = encode_frame(KIND_OPEN, 0, sid, &[])
                    && tx_queue.send(open_frame).is_err()
                {
                    if let Ok(mut guard) = shared.streams.lock() {
                        guard.remove(&sid);
                    }
                    let _ = stream.shutdown(Shutdown::Both);
                    break;
                }

                let shared_client = Arc::clone(&shared);
                let tx_client = tx_queue.clone();
                let _ = thread::Builder::new()
                    .name(format!("hmcu-cli-{}-{sid}", shared.id))
                    .spawn(move || {
                        pump_client_to_device(shared_client, sid, stream, tx_client);
                    });
            }
        })
        .map_err(|err| EspError::Io(format!("spawning tunnel accept thread: {err}")))
}

fn pump_client_to_device(
    shared: Arc<TunnelShared>,
    sid: u16,
    mut stream: TcpStream,
    tx_queue: mpsc::SyncSender<Vec<u8>>,
) {
    let mut buf = [0u8; MAX_FRAME_PAYLOAD];
    let mut hard_close = false;

    while !shared.stop.load(Ordering::Acquire) && shared.running.load(Ordering::Acquire) {
        let still_registered = shared
            .streams
            .lock()
            .map(|guard| guard.contains_key(&sid))
            .unwrap_or(false);
        if !still_registered {
            break;
        }

        match stream.read(&mut buf) {
            Ok(0) => {
                // Client half-closed its write side (or closed after receiving our shutdown).
                // Leave the device->client write half registered so in-flight HTTP responses finish.
                break;
            }
            Ok(n) => {
                if let Ok(data_frame) = encode_frame(KIND_DATA, 0, sid, &buf[..n])
                    && tx_queue.send(data_frame).is_err()
                {
                    hard_close = true;
                    break;
                }
            }
            Err(err)
                if err.kind() == io::ErrorKind::WouldBlock
                    || err.kind() == io::ErrorKind::TimedOut
                    || err.kind() == io::ErrorKind::Interrupted =>
            {
                continue;
            }
            Err(_) => {
                hard_close = true;
                break;
            }
        }
    }

    if hard_close {
        let removed = shared
            .streams
            .lock()
            .ok()
            .and_then(|mut guard| guard.remove(&sid));
        if removed.is_some()
            && let Ok(close_frame) = encode_frame(KIND_CLOSE, 0, sid, &[])
        {
            let _ = tx_queue.try_send(close_frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc16_ccitt_matches_canonical_check_value() {
        assert_eq!(crc16_ccitt(b"123456789"), 0x29B1);
    }

    #[test]
    fn frame_decoder_resyncs_across_ascii_logs_btc4_and_bad_crc() {
        let mut decoder = FrameDecoder::new();
        let mut wire = Vec::new();
        // Interleaved ASCII log and BTC4 binary noise plus partial magic prefix.
        wire.extend_from_slice(b"I (120) app: boot ok\r\n");
        wire.extend_from_slice(&[0xB7, 0xC4, 0x00, 0x10, 0xAA, 0xBB, b'H', b'M']);
        // Corrupted HMCU frame (flipped payload byte -> bad CRC).
        let mut bad = encode_frame(KIND_DATA, 0, 7, b"corrupt").unwrap();
        bad[FRAME_HEADER_LEN] ^= 0xFF;
        wire.extend_from_slice(&bad);
        // Valid frame immediately after bad frame.
        let good1 = encode_frame(KIND_DATA, FLAG_FIN, 7, b"hello").unwrap();
        let good2 = encode_frame(KIND_PONG, 0, 0, &42u64.to_le_bytes()).unwrap();
        wire.extend_from_slice(&good1);
        wire.extend_from_slice(b"debug tail\n");
        wire.extend_from_slice(&good2);

        let mut decoded = Vec::new();
        for b in wire {
            if let Some(frame) = decoder.push_byte(b) {
                decoded.push(frame);
            }
        }

        assert_eq!(decoder.crc_errors, 1);
        assert_eq!(decoder.frames_ok, 2);
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].kind, KIND_DATA);
        assert_eq!(decoded[0].flags, FLAG_FIN);
        assert_eq!(decoded[0].stream_id, 7);
        assert_eq!(decoded[0].payload, b"hello");
        assert_eq!(decoded[1].kind, KIND_PONG);
        assert_eq!(decoded[1].stream_id, 0);
        assert_eq!(decoded[1].payload, 42u64.to_le_bytes());
    }

    #[test]
    fn rejects_non_loopback_bind_and_parent_dir_unix_path() {
        let non_loopback = TunnelConfig {
            id: "bad".into(),
            label: "bad".into(),
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0),
            ping_interval: DEFAULT_PING_INTERVAL,
            transport: TunnelTransport::UnixSocket {
                path: PathBuf::from("/tmp/none.sock"),
            },
        };
        let err = start_tunnel(non_loopback).err().unwrap();
        assert!(matches!(err, EspError::InvalidArg(_)));

        assert!(validate_unix_socket_path("../escape.sock").is_err());
        assert!(validate_unix_socket_path("").is_err());
        assert_eq!(
            validate_unix_socket_path("unix:///tmp/device-hmcu.sock").unwrap(),
            PathBuf::from("/tmp/device-hmcu.sock")
        );
    }

    #[cfg(unix)]
    #[test]
    fn end_to_end_http_multichunk_ws_noise_and_ping_rtt_over_unix_pair() {
        use std::os::unix::net::UnixStream;

        let (host_end, mut dev_end) = UnixStream::pair().unwrap();
        host_end
            .set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        dev_end
            .set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        let host_writer = host_end.try_clone().unwrap();

        let dev_stop = Arc::new(AtomicBool::new(false));
        let dev_stop_clone = Arc::clone(&dev_stop);

        // Simulated embedded HMCU v1 device server running on the far end of the Unix pair.
        let large_body: String = (0..2600)
            .map(|i| char::from(b'A' + (i % 26) as u8))
            .collect();
        let large_body_dev = large_body.clone();

        let dev_thread = thread::spawn(move || {
            let mut dec = FrameDecoder::new();
            let mut buf = [0u8; 2048];
            let mut req_bufs: HashMap<u16, Vec<u8>> = HashMap::new();
            let mut ws_streams: HashMap<u16, bool> = HashMap::new();
            let mut injected_noise = false;

            while !dev_stop_clone.load(Ordering::Relaxed) {
                match dev_end.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        for &b in &buf[..n] {
                            let Some(frame) = dec.push_byte(b) else {
                                continue;
                            };
                            match frame.kind {
                                KIND_PING => {
                                    // Inject interleaved ASCII logs, BTC4 bytes, and 1 corrupted
                                    // CRC frame before replying PONG to test host resync.
                                    if !injected_noise {
                                        injected_noise = true;
                                        let _ = dev_end.write_all(b"I (42) sensor: ok\r\n");
                                        let _ = dev_end.write_all(&[0xB7, 0xC4, 0x01, 0x02, 0x03]);
                                        let mut bad =
                                            encode_frame(KIND_DATA, 0, 99, b"badcrc").unwrap();
                                        bad[FRAME_HEADER_LEN] ^= 0x55;
                                        let _ = dev_end.write_all(&bad);
                                    }
                                    let pong =
                                        encode_frame(KIND_PONG, 0, 0, &frame.payload).unwrap();
                                    let _ = dev_end.write_all(&pong);
                                }
                                KIND_OPEN => {
                                    req_bufs.insert(frame.stream_id, Vec::new());
                                }
                                KIND_CLOSE => {
                                    req_bufs.remove(&frame.stream_id);
                                    ws_streams.remove(&frame.stream_id);
                                }
                                KIND_DATA => {
                                    if ws_streams.contains_key(&frame.stream_id) {
                                        // Echo raw WebSocket bytes back unchanged.
                                        let echo = encode_frame(
                                            KIND_DATA,
                                            0,
                                            frame.stream_id,
                                            &frame.payload,
                                        )
                                        .unwrap();
                                        let _ = dev_end.write_all(&echo);
                                        if frame.payload.first() == Some(&0x88) {
                                            let close =
                                                encode_frame(KIND_CLOSE, 0, frame.stream_id, &[])
                                                    .unwrap();
                                            let _ = dev_end.write_all(&close);
                                            ws_streams.remove(&frame.stream_id);
                                        }
                                        continue;
                                    }
                                    let entry = req_bufs.entry(frame.stream_id).or_default();
                                    entry.extend_from_slice(&frame.payload);
                                    if entry.windows(4).any(|w| w == b"\r\n\r\n") {
                                        let req = String::from_utf8_lossy(entry).into_owned();
                                        if req.starts_with("GET /v1/live/ws ") {
                                            let resp = b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n";
                                            let f =
                                                encode_frame(KIND_DATA, 0, frame.stream_id, resp)
                                                    .unwrap();
                                            let _ = dev_end.write_all(&f);
                                            ws_streams.insert(frame.stream_id, true);
                                        } else {
                                            let resp = format!(
                                                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                                large_body_dev.len(),
                                                large_body_dev
                                            );
                                            let bytes = resp.as_bytes();
                                            let mut offset = 0usize;
                                            while offset < bytes.len() {
                                                let end =
                                                    (offset + MAX_FRAME_PAYLOAD).min(bytes.len());
                                                let flags =
                                                    if end == bytes.len() { FLAG_FIN } else { 0 };
                                                let chunk = encode_frame(
                                                    KIND_DATA,
                                                    flags,
                                                    frame.stream_id,
                                                    &bytes[offset..end],
                                                )
                                                .unwrap();
                                                let _ = dev_end.write_all(&chunk);
                                                offset = end;
                                            }
                                            let close =
                                                encode_frame(KIND_CLOSE, 0, frame.stream_id, &[])
                                                    .unwrap();
                                            let _ = dev_end.write_all(&close);
                                            req_bufs.remove(&frame.stream_id);
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    Err(err)
                        if err.kind() == io::ErrorKind::WouldBlock
                            || err.kind() == io::ErrorKind::TimedOut =>
                    {
                        continue;
                    }
                    Err(_) => break,
                }
            }
        });

        let mut config = TunnelConfig::loopback(
            "test-tunnel",
            "Test Tunnel",
            0,
            TunnelTransport::UnixSocket {
                path: PathBuf::from("/tmp/test-pair.sock"),
            },
        );
        config.ping_interval = Duration::from_millis(100);
        let mut handle = start_tunnel_over_streams(host_end, host_writer, config).unwrap();
        let addr = handle.listen_addr();

        // 1. HTTP GET with multi-chunk (> 2500 B, > 2 HMCU frames) body + client half-close.
        let mut http_client = TcpStream::connect(addr).unwrap();
        http_client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        http_client
            .write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .unwrap();
        http_client.shutdown(Shutdown::Write).unwrap();
        let mut http_resp = Vec::new();
        http_client.read_to_end(&mut http_resp).unwrap();
        let http_text = String::from_utf8(http_resp).unwrap();
        assert!(http_text.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(http_text.ends_with(&large_body));

        // 2. WebSocket upgrade + bidirectional raw WS frame passthrough + close frame.
        let mut ws_client = TcpStream::connect(addr).unwrap();
        ws_client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        ws_client
            .write_all(b"GET /v1/live/ws HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n")
            .unwrap();
        let mut ws_hdr = [0u8; 256];
        let n = ws_client.read(&mut ws_hdr).unwrap();
        assert!(
            String::from_utf8_lossy(&ws_hdr[..n]).starts_with("HTTP/1.1 101 Switching Protocols")
        );

        // Raw RFC 6455 text frame (FIN=1, opcode=1, len=4, payload="ping")
        let raw_ws_frame = [0x81u8, 0x04, b'p', b'i', b'n', b'g'];
        ws_client.write_all(&raw_ws_frame).unwrap();
        let mut echo_buf = [0u8; 6];
        ws_client.read_exact(&mut echo_buf).unwrap();
        assert_eq!(echo_buf, raw_ws_frame);

        // Raw RFC 6455 close frame (FIN=1, opcode=8, len=0)
        let ws_close = [0x88u8, 0x00];
        ws_client.write_all(&ws_close).unwrap();
        let mut close_echo = [0u8; 2];
        ws_client.read_exact(&mut close_echo).unwrap();
        assert_eq!(close_echo, ws_close);

        // 3. Verify PING/PONG RTT, noise resync, and CRC error tracking.
        let deadline = Instant::now() + Duration::from_secs(2);
        let status = loop {
            let st = handle.status();
            if st.pongs_received >= 1 && st.rtt_ms.is_some() && st.crc_errors >= 1 {
                break st;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for tunnel telemetry: {st:?}"
            );
            thread::sleep(Duration::from_millis(20));
        };

        assert!(status.running);
        assert!(status.frames_ok >= 5);
        assert!(status.crc_errors >= 1);
        assert!(status.bytes_tx > 0);
        assert!(status.bytes_rx > 2600);
        assert!(status.total_streams >= 2);
        assert!(status.rtt_ms.is_some());

        handle.stop();
        dev_stop.store(true, Ordering::Relaxed);
        let _ = dev_thread.join();
    }

    #[cfg(unix)]
    #[test]
    fn probe_tunnel_detects_responsive_peer_across_noise_and_times_out_when_silent() {
        use std::os::unix::net::UnixStream;

        // 1. Responsive peer with interleaved ASCII log + BTC4 noise before PONG.
        let (host_a, mut dev_a) = UnixStream::pair().unwrap();
        host_a
            .set_read_timeout(Some(Duration::from_millis(30)))
            .unwrap();
        dev_a
            .set_read_timeout(Some(Duration::from_millis(30)))
            .unwrap();
        let host_a_w = host_a.try_clone().unwrap();

        let responder = thread::spawn(move || {
            let mut dec = FrameDecoder::new();
            let mut buf = [0u8; 256];
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline {
                if let Ok(n) = dev_a.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    for &b in &buf[..n] {
                        if let Some(frame) = dec.push_byte(b)
                            && frame.kind == KIND_PING
                        {
                            let _ = dev_a.write_all(b"I (10) boot: ready\r\n");
                            let _ = dev_a.write_all(&[0xB7, 0xC4, 0x00, 0x04, 0xAA]);
                            let pong = encode_frame(KIND_PONG, 0, 0, &frame.payload).unwrap();
                            let _ = dev_a.write_all(&pong);
                            return;
                        }
                    }
                }
            }
        });

        let ok = probe_tunnel_over_streams(host_a, host_a_w, Duration::from_millis(500)).unwrap();
        assert!(ok.responsive);
        assert!(ok.rtt_ms.is_some());
        assert_eq!(ok.frames_ok, 1);
        responder.join().unwrap();

        // 2. Silent peer -> clean timeout, responsive == false.
        let (host_b, _dev_b) = UnixStream::pair().unwrap();
        host_b
            .set_read_timeout(Some(Duration::from_millis(25)))
            .unwrap();
        let host_b_w = host_b.try_clone().unwrap();
        let timed_out =
            probe_tunnel_over_streams(host_b, host_b_w, Duration::from_millis(80)).unwrap();
        assert!(!timed_out.responsive);
        assert!(timed_out.rtt_ms.is_none());
        assert!(timed_out.detail.is_some());
    }

    #[test]
    fn direct_device_http_url_allows_only_rfc1918_link_local_ula_and_loopback() {
        let a = validate_direct_device_http_url("10.42.0.2").unwrap();
        assert_eq!(a.normalized_url, "http://10.42.0.2/");
        assert_eq!(a.host, "10.42.0.2");
        assert_eq!(a.port, 80);

        let b = validate_direct_device_http_url("http://192.168.1.50:8080/status").unwrap();
        assert_eq!(b.normalized_url, "http://192.168.1.50:8080/status");
        assert_eq!(b.port, 8080);

        let c = validate_direct_device_http_url("http://172.16.4.9/").unwrap();
        assert_eq!(c.normalized_url, "http://172.16.4.9/");

        let d = validate_direct_device_http_url("169.254.12.34:80").unwrap();
        assert_eq!(d.normalized_url, "http://169.254.12.34/");

        let e = validate_direct_device_http_url("http://127.0.0.1:5810/").unwrap();
        assert_eq!(e.normalized_url, "http://127.0.0.1:5810/");

        let f = validate_direct_device_http_url("http://[fe80::1]:8080/").unwrap();
        assert_eq!(f.normalized_url, "http://[fe80::1]:8080/");

        let g = validate_direct_device_http_url("http://[fd00::42]/").unwrap();
        assert_eq!(g.normalized_url, "http://[fd00::42]/");

        for bad in [
            "",
            "https://10.42.0.2/",
            "http://8.8.8.8/",
            "http://1.1.1.1:80/",
            "http://example.com/",
            "http://0.0.0.0/",
            "http://224.0.0.1/",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "http://user:pass@10.42.0.2/",
            "http://10.42.0.2/../secret",
            "http://10.42.0.2/?q=1",
            "http://10.42.0.2:0/",
        ] {
            assert!(
                validate_direct_device_http_url(bad).is_err(),
                "expected refusal for {bad:?}"
            );
        }
    }
}
