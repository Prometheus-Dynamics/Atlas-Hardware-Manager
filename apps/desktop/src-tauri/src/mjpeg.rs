//! Local loopback zero-base64 MJPEG streaming proxy (`127.0.0.1:<ephemeral>`).
//!
//! Feeds native browser `<img src>` `multipart/x-mixed-replace` directly from a board's Orion
//! preview topic subscription without base64 encoding, JSON serialization, or Tauri IPC round-trips.
//! Bound strictly to `127.0.0.1` so it is never exposed to the LAN, and drops the Orion reader as
//! soon as the browser closes the image stream.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::board;
use crate::core::Core;

/// Live per-stream telemetry updated by the loopback MJPEG streamer on every frame sent.
#[derive(Clone, Debug, Default, Serialize)]
pub struct StreamStats {
    pub fps: f64,
    pub bytes: usize,
    pub bytes_per_sec: f64,
    pub width: u32,
    pub height: u32,
    pub latency_ms: Option<f64>,
    pub active: bool,
}

#[derive(Default)]
pub(crate) struct StreamStatsMap {
    entries: Mutex<BTreeMap<String, StreamStats>>,
}

impl StreamStatsMap {
    pub(crate) fn update(&self, key: String, stats: StreamStats) {
        if let Ok(mut map) = self.entries.lock() {
            map.insert(key, stats);
        }
    }

    pub(crate) fn clear(&self, key: &str) {
        if let Ok(mut map) = self.entries.lock() {
            map.remove(key);
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<StreamStats> {
        self.entries.lock().ok()?.get(key).cloned()
    }
}

pub(crate) fn stats_key(id: &str, topic: &str, field: &str) -> String {
    format!("{id}|{topic}|{field}")
}

const BOUNDARY: &str = "atlasframe";
/// Adaptive poll cadence while waiting for the next newly captured frame on the Orion preview topic:
/// 1 ms tight cadence keeps frame dispatch jitter well under 1 ms at 60–120 FPS, backing off to 4 ms when idle.
const FAST_POLL: Duration = Duration::from_millis(1);
const IDLE_POLL: Duration = Duration::from_millis(4);
/// Maximum time to wait for an initial or subsequent frame before closing an inactive stream.
const STALL_LIMIT: Duration = Duration::from_secs(15);
/// How often to refresh the cached board clock offset (avoiding an async lock/RPC on every frame).
const CLOCK_REFRESH: Duration = Duration::from_secs(2);
/// How often to publish loopback stream stats into the shared Mutex map (10 Hz vs 120 Hz).
const STATS_INTERVAL: Duration = Duration::from_millis(100);

/// Starts (once per [`Core`]) the local loopback MJPEG server and returns its bound TCP port.
///
/// # Errors
///
/// When `127.0.0.1:0` cannot be bound.
pub async fn ensure_port(core: &Core) -> Result<u16, String> {
    core.boards().ensure_mjpeg_port(core).await
}

/// Spawns the accept loop on `127.0.0.1:0` and returns the bound port.
pub(crate) async fn spawn_listener(core: Core, stop: Arc<AtomicBool>) -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("bind loopback MJPEG server: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("read loopback MJPEG port: {e}"))?
        .port();

    tokio::spawn(async move {
        while !stop.load(Ordering::Relaxed) {
            let accepted = tokio::select! {
                res = listener.accept() => res,
                () = tokio::time::sleep(Duration::from_millis(250)) => continue,
            };
            let Ok((stream, _peer)) = accepted else {
                continue;
            };
            let core_clone = core.clone();
            let stop_clone = Arc::clone(&stop);
            tokio::spawn(async move {
                let _ = handle_client(core_clone, stop_clone, stream).await;
            });
        }
    });

    Ok(port)
}

async fn handle_client(
    core: Core,
    stop: Arc<AtomicBool>,
    mut stream: TcpStream,
) -> Result<(), std::io::Error> {
    let _ = stream.set_nodelay(true);
    let mut buf = [0u8; 4096];
    let n = tokio::time::timeout(Duration::from_secs(3), stream.read(&mut buf))
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or(0);
    if n == 0 {
        return Ok(());
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let first_line = req.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    if method != "GET" && method != "HEAD" {
        return write_status(&mut stream, "405 Method Not Allowed", "method not allowed").await;
    }

    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/mjpeg" {
        return write_status(&mut stream, "404 Not Found", "not found").await;
    }

    let mut id = String::new();
    let mut topic = String::new();
    let mut field = String::from("frame");
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let val = percent_decode(v);
            match k {
                "id" => id = val,
                "topic" => topic = val,
                "field" if !val.is_empty() => field = val,
                _ => {}
            }
        }
    }
    if id.is_empty() || topic.is_empty() {
        return write_status(&mut stream, "400 Bad Request", "missing id or topic").await;
    }

    let Ok(reader) = board::camera_hardware(&core, &id) else {
        return write_status(&mut stream, "404 Not Found", "camera stream unavailable").await;
    };

    let header = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: multipart/x-mixed-replace; boundary={BOUNDARY}\r\n\
         Cache-Control: no-store, no-cache, must-revalidate, max-age=0\r\n\
         Pragma: no-cache\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Connection: close\r\n\r\n"
    );
    stream.write_all(header.as_bytes()).await?;
    stream.flush().await?;
    if method == "HEAD" {
        return Ok(());
    }

    let mut last_ts: Option<u64> = None;
    let mut last_sig: Option<(usize, u64, u64)> = None;
    let mut last_sent = tokio::time::Instant::now();
    let mut last_frame_at: Option<Instant> = None;
    let mut smooth_bps: f64 = 0.0;
    let mut recent: VecDeque<(Instant, Option<u64>)> = VecDeque::with_capacity(128);
    // Reusable single-write frame buffer: coalesces multipart header + JPEG + CRLF into ONE TCP write.
    let mut wire_buf: Vec<u8> = Vec::with_capacity(64 * 1024);
    let mut len_buf = std::fmt::NumBuffer::new();
    let mut cached_clock_offset: Option<(Instant, i64)> = None;
    let mut last_stats_push: Option<Instant> = None;
    let mut idle_misses: u32 = 0;
    let key = stats_key(&id, &topic, &field);

    while !stop.load(Ordering::Relaxed) {
        match reader.read_frame(&topic, &field).await {
            Ok(Some(data)) => {
                if let Some((mime, img, preview_hdr)) = board::extract_image_payload(&data) {
                    let is_new = match preview_hdr {
                        Some(ref hdr) if hdr.timestamp_ns > 0 => {
                            if last_ts == Some(hdr.timestamp_ns) {
                                false
                            } else {
                                last_ts = Some(hdr.timestamp_ns);
                                true
                            }
                        }
                        _ => {
                            let sig = frame_signature(img);
                            if last_sig == Some(sig) {
                                false
                            } else {
                                last_sig = Some(sig);
                                true
                            }
                        }
                    };
                    if is_new {
                        idle_misses = 0;
                        wire_buf.clear();
                        let len_str = img.len().format_into(&mut len_buf);
                        wire_buf.reserve(64 + mime.len() + len_str.len() + img.len() + 2);
                        wire_buf.extend_from_slice(b"--");
                        wire_buf.extend_from_slice(BOUNDARY.as_bytes());
                        wire_buf.extend_from_slice(b"\r\nContent-Type: ");
                        wire_buf.extend_from_slice(mime.as_bytes());
                        wire_buf.extend_from_slice(b"\r\nContent-Length: ");
                        wire_buf.extend_from_slice(len_str.as_bytes());
                        wire_buf.extend_from_slice(b"\r\n\r\n");
                        wire_buf.extend_from_slice(img);
                        wire_buf.extend_from_slice(b"\r\n");
                        // Single write_all over TCP_NODELAY (no 3-syscall split or extra flush overhead).
                        if stream.write_all(&wire_buf).await.is_err() {
                            break;
                        }
                        let now = Instant::now();
                        if let Some(prev) = last_frame_at {
                            let dt = now.duration_since(prev).as_secs_f64();
                            if dt > 0.002 {
                                #[allow(clippy::cast_precision_loss)]
                                let inst_bps = img.len() as f64 / dt;
                                smooth_bps = if smooth_bps == 0.0 {
                                    inst_bps
                                } else {
                                    smooth_bps * 0.65 + inst_bps * 0.35
                                };
                            }
                        }
                        last_frame_at = Some(now);
                        let cap_ns = preview_hdr
                            .as_ref()
                            .and_then(|h| (h.timestamp_ns > 0).then_some(h.timestamp_ns));
                        recent.push_back((now, cap_ns));
                        while recent.len() > 2
                            && now.duration_since(recent.front().map_or(now, |f| f.0))
                                > Duration::from_secs(1)
                        {
                            recent.pop_front();
                        }
                        let should_push_stats = last_stats_push
                            .is_none_or(|prev| now.duration_since(prev) >= STATS_INTERVAL);
                        if should_push_stats {
                            last_stats_push = Some(now);
                            let fps = if recent.len() >= 2 {
                                let first = recent.front().copied().unwrap_or((now, cap_ns));
                                let span_s = match (first.1, cap_ns) {
                                    (Some(a), Some(b)) if b > a => {
                                        #[allow(clippy::cast_precision_loss)]
                                        let s = (b - a) as f64 / 1e9;
                                        s
                                    }
                                    _ => now.duration_since(first.0).as_secs_f64(),
                                };
                                if span_s > 0.02 {
                                    #[allow(clippy::cast_precision_loss)]
                                    let rate = (recent.len() - 1) as f64 / span_s;
                                    rate
                                } else {
                                    0.0
                                }
                            } else {
                                0.0
                            };
                            let latency_ms =
                                match preview_hdr.as_ref().and_then(|h| h.capture_wall_ns) {
                                    Some(capture) => {
                                        let need_refresh =
                                            cached_clock_offset.is_none_or(|(at, _)| {
                                                now.duration_since(at) >= CLOCK_REFRESH
                                            });
                                        if need_refresh
                                            && let Ok(offset) = reader.clock_offset_ns().await
                                        {
                                            cached_clock_offset = Some((now, offset));
                                        }
                                        cached_clock_offset.map(|(_, offset)| {
                                            board::compute_preview_latency_ms(capture, offset)
                                        })
                                    }
                                    None => None,
                                };
                            let (width, height) =
                                preview_hdr.as_ref().map_or((0, 0), |h| (h.width, h.height));
                            core.boards().mjpeg_stats().update(
                                key.clone(),
                                StreamStats {
                                    fps,
                                    bytes: img.len(),
                                    bytes_per_sec: smooth_bps,
                                    width,
                                    height,
                                    latency_ms,
                                    active: true,
                                },
                            );
                        }
                        last_sent = tokio::time::Instant::now();
                        tokio::time::sleep(FAST_POLL).await;
                        continue;
                    }
                }
            }
            Ok(None) => {}
            Err(_) => {
                if last_sent.elapsed() > STALL_LIMIT {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        }

        if last_sent.elapsed() > STALL_LIMIT {
            break;
        }
        idle_misses = idle_misses.saturating_add(1);
        let wait = if idle_misses < 4 {
            FAST_POLL
        } else {
            IDLE_POLL
        };
        tokio::time::sleep(wait).await;
    }

    core.boards().mjpeg_stats().clear(&key);
    Ok(())
}

async fn write_status(
    stream: &mut TcpStream,
    status: &str,
    body: &str,
) -> Result<(), std::io::Error> {
    let resp = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: text/plain\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Connection: close\r\n\r\n\
         {body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await
}

fn frame_signature(bytes: &[u8]) -> (usize, u64, u64) {
    let head = bytes.iter().take(16).fold(0u64, |acc, &b| {
        acc.wrapping_mul(131).wrapping_add(u64::from(b))
    });
    let tail = bytes.iter().rev().take(16).fold(0u64, |acc, &b| {
        acc.wrapping_mul(131).wrapping_add(u64::from(b))
    });
    (bytes.len(), head, tail)
}

#[must_use]
pub(crate) fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
