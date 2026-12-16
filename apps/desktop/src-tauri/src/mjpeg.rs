//! Local loopback zero-base64 MJPEG streaming proxy (`127.0.0.1:<ephemeral>`).
//!
//! Feeds native browser `<img src>` `multipart/x-mixed-replace` directly from a board's Orion
//! preview topic subscription without base64 encoding, JSON serialization, or Tauri IPC round-trips.
//! Bound strictly to `127.0.0.1` so it is never exposed to the LAN, and drops the Orion reader as
//! soon as the browser closes the image stream.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::board;
use crate::core::Core;

/// Process-wide monotonically increasing frame sequence so reconnects never reset `frame_seq` backwards.
static NEXT_FRAME_SEQ: AtomicU64 = AtomicU64::new(1);
/// Process-wide monotonically increasing connection ID so an old closing connection never clears a newer one's stats.
static NEXT_CONN_ID: AtomicU64 = AtomicU64::new(1);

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
    pub frame_seq: u64,
}

#[derive(Default)]
pub(crate) struct StreamStatsMap {
    entries: Mutex<BTreeMap<String, (u64, StreamStats)>>,
    active_slots: Mutex<BTreeMap<String, (u64, Arc<AtomicBool>)>>,
}

impl StreamStatsMap {
    pub(crate) fn update(&self, key: String, conn_id: u64, stats: StreamStats) {
        if let Ok(mut map) = self.entries.lock() {
            if map.get(&key).is_some_and(|(cur_id, _)| *cur_id > conn_id) {
                return;
            }
            map.insert(key, (conn_id, stats));
        }
    }

    pub(crate) fn clear_if(&self, key: &str, conn_id: u64) {
        if let Ok(mut map) = self.entries.lock()
            && map.get(key).is_some_and(|(cur_id, _)| *cur_id == conn_id)
        {
            map.remove(key);
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<StreamStats> {
        self.entries
            .lock()
            .ok()?
            .get(key)
            .map(|(_, stats)| stats.clone())
    }

    /// Registers a new connection for `(id|topic|field|view)` and immediately cancels any prior
    /// connection on the same slot so its TCP socket closes within milliseconds (preventing
    /// WebKitGTK/libsoup3 from exhausting its 6-connection-per-origin HTTP/1.1 pool).
    pub(crate) fn register_slot(&self, slot_key: String, conn_id: u64) -> Arc<AtomicBool> {
        let cancel = Arc::new(AtomicBool::new(false));
        if let Ok(mut slots) = self.active_slots.lock()
            && let Some((_, prev_cancel)) = slots.insert(slot_key, (conn_id, Arc::clone(&cancel)))
        {
            prev_cancel.store(true, Ordering::Relaxed);
        }
        cancel
    }

    pub(crate) fn clear_slot_if(&self, slot_key: &str, conn_id: u64) {
        if let Ok(mut slots) = self.active_slots.lock()
            && slots
                .get(slot_key)
                .is_some_and(|(cur_id, _)| *cur_id == conn_id)
        {
            slots.remove(slot_key);
        }
    }
}

pub(crate) fn stats_key(id: &str, topic: &str, field: &str) -> String {
    format!("{id}|{topic}|{field}")
}

const BOUNDARY: &str = "atlasframe";
/// Adaptive poll cadence while waiting for the next newly captured frame on the Orion preview topic:
/// 4 ms active cadence keeps CPU light while staying responsive, backing off to 15 ms when idle.
const FAST_POLL: Duration = Duration::from_millis(4);
const IDLE_POLL: Duration = Duration::from_millis(15);
/// Smooth display-rate cap (~60 FPS max to the browser `<img>`) so WebKitGTK never chokes CPU-decoding
/// 120 FPS JPEGs while always forwarding the newest available frame immediately once the slot opens.
const MIN_FRAME_GAP: Duration = Duration::from_millis(16);
/// Maximum time to wait for an initial or subsequent frame before closing an inactive stream.
const STALL_LIMIT: Duration = Duration::from_secs(8);
/// After this much silence (or an Orion read error), re-acquire the board's hardware reader
/// and reset frame deduplication state so a reboot or resolution switch resumes immediately.
const REACQUIRE_AFTER: Duration = Duration::from_secs(2);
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
    let mut view = String::new();
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let val = percent_decode(v);
            match k {
                "id" => id = val,
                "topic" => topic = val,
                "field" if !val.is_empty() => field = val,
                "view" => view = val,
                _ => {}
            }
        }
    }
    if id.is_empty() || topic.is_empty() {
        return write_status(&mut stream, "400 Bad Request", "missing id or topic").await;
    }

    let Ok(mut reader) = board::camera_hardware(&core, &id) else {
        return write_status(&mut stream, "404 Not Found", "camera stream unavailable").await;
    };

    let header = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: multipart/x-mixed-replace; boundary={BOUNDARY}\r\n\
         Cache-Control: no-store, no-cache, must-revalidate, max-age=0\r\n\
         Pragma: no-cache\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Expose-Headers: X-Timestamp-Ns, X-Capture-Ns, X-Frame-Seq\r\n\
         Connection: close\r\n\r\n"
    );
    stream.write_all(header.as_bytes()).await?;
    stream.flush().await?;
    if method == "HEAD" {
        return Ok(());
    }

    struct StatsGuard {
        core: Core,
        key: String,
        slot_key: String,
        conn_id: u64,
    }
    impl Drop for StatsGuard {
        fn drop(&mut self) {
            let map = self.core.boards().mjpeg_stats();
            map.clear_if(&self.key, self.conn_id);
            map.clear_slot_if(&self.slot_key, self.conn_id);
        }
    }

    let mut last_ts: Option<u64> = None;
    let mut last_sig: Option<(usize, u64, u64)> = None;
    let mut last_sent = tokio::time::Instant::now();
    let mut has_sent_any = false;
    let mut last_reacquire = Instant::now();
    let mut last_frame_at: Option<Instant> = None;
    let mut smooth_bps: f64 = 0.0;
    let mut recent: VecDeque<(Instant, Option<u64>)> = VecDeque::with_capacity(128);
    // Reusable single-write frame buffer: coalesces multipart header + JPEG + CRLF into ONE TCP write.
    let mut wire_buf: Vec<u8> = Vec::with_capacity(64 * 1024);
    let mut len_buf = std::fmt::NumBuffer::new();
    let mut last_clock_refresh: Option<Instant> = None;
    let mut clock_smoother = board::ClockOffsetSmoother::default();
    let mut latency_smoother = board::LatencySmoother::default();
    let mut last_stats_push: Option<Instant> = None;
    let mut idle_misses: u32 = 0;
    let conn_id = NEXT_CONN_ID.fetch_add(1, Ordering::Relaxed);
    let key = stats_key(&id, &topic, &field);
    let slot_key = format!("{key}|{view}");
    let cancel = core
        .boards()
        .mjpeg_stats()
        .register_slot(slot_key.clone(), conn_id);
    let _stats_guard = StatsGuard {
        core: core.clone(),
        key: key.clone(),
        slot_key,
        conn_id,
    };

    while !stop.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed) {
        // Respect 60 FPS display cap before reading so we always grab the freshest frame once the 16 ms slot opens.
        if has_sent_any {
            let since_send = last_sent.elapsed();
            if since_send < MIN_FRAME_GAP {
                let mut peek = [0u8; 1];
                if matches!(stream.try_read(&mut peek), Ok(0)) {
                    break;
                }
                tokio::time::sleep(MIN_FRAME_GAP - since_send).await;
                continue;
            }
        }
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
                        let frame_seq = NEXT_FRAME_SEQ.fetch_add(1, Ordering::Relaxed);
                        wire_buf.clear();
                        let len_str = img.len().format_into(&mut len_buf);
                        wire_buf.reserve(160 + mime.len() + len_str.len() + img.len() + 2);
                        wire_buf.extend_from_slice(b"--");
                        wire_buf.extend_from_slice(BOUNDARY.as_bytes());
                        wire_buf.extend_from_slice(b"\r\nContent-Type: ");
                        wire_buf.extend_from_slice(mime.as_bytes());
                        wire_buf.extend_from_slice(b"\r\nContent-Length: ");
                        wire_buf.extend_from_slice(len_str.as_bytes());
                        wire_buf.extend_from_slice(b"\r\nX-Frame-Seq: ");
                        wire_buf.extend_from_slice(frame_seq.to_string().as_bytes());
                        if let Some(ref hdr) = preview_hdr {
                            if hdr.timestamp_ns > 0 {
                                wire_buf.extend_from_slice(b"\r\nX-Timestamp-Ns: ");
                                wire_buf.extend_from_slice(hdr.timestamp_ns.to_string().as_bytes());
                            }
                            if let Some(cap) = hdr.capture_wall_ns {
                                wire_buf.extend_from_slice(b"\r\nX-Capture-Ns: ");
                                wire_buf.extend_from_slice(cap.to_string().as_bytes());
                            }
                        }
                        wire_buf.extend_from_slice(b"\r\n\r\n");
                        wire_buf.extend_from_slice(img);
                        wire_buf.extend_from_slice(b"\r\n");
                        // Single write_all over TCP_NODELAY with a bounded write timeout so paused/slow tabs drop cleanly.
                        let write_ok = matches!(
                            tokio::time::timeout(
                                Duration::from_secs(2),
                                stream.write_all(&wire_buf)
                            )
                            .await,
                            Ok(Ok(()))
                        );
                        if !write_ok {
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
                                        let need_refresh = last_clock_refresh.is_none_or(|at| {
                                            now.duration_since(at) >= CLOCK_REFRESH
                                        });
                                        if need_refresh
                                            && let Ok(offset) = reader.clock_offset_ns().await
                                        {
                                            last_clock_refresh = Some(now);
                                            clock_smoother.push(offset);
                                        }
                                        clock_smoother.current().and_then(|offset| {
                                            let raw =
                                                board::compute_preview_latency_ms(capture, offset);
                                            latency_smoother.push(raw)
                                        })
                                    }
                                    None => None,
                                };
                            let (width, height) =
                                preview_hdr.as_ref().map_or((0, 0), |h| (h.width, h.height));
                            core.boards().mjpeg_stats().update(
                                key.clone(),
                                conn_id,
                                StreamStats {
                                    fps,
                                    bytes: img.len(),
                                    bytes_per_sec: smooth_bps,
                                    width,
                                    height,
                                    latency_ms,
                                    active: true,
                                    frame_seq,
                                },
                            );
                        }
                        last_sent = tokio::time::Instant::now();
                        has_sent_any = true;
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
                if last_reacquire.elapsed() >= REACQUIRE_AFTER {
                    last_reacquire = Instant::now();
                    if let Ok(fresh) = board::camera_hardware(&core, &id) {
                        reader = fresh;
                    }
                    last_ts = None;
                    last_sig = None;
                    last_clock_refresh = None;
                    clock_smoother.reset();
                    latency_smoother.reset();
                }
                let mut peek = [0u8; 1];
                if matches!(stream.try_read(&mut peek), Ok(0)) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        }

        // Detect peer TCP close promptly even while waiting for new frames.
        let mut peek = [0u8; 1];
        if matches!(stream.try_read(&mut peek), Ok(0)) {
            break;
        }

        if last_sent.elapsed() > STALL_LIMIT {
            break;
        }
        if last_sent.elapsed() >= REACQUIRE_AFTER && last_reacquire.elapsed() >= REACQUIRE_AFTER {
            last_reacquire = Instant::now();
            if let Ok(fresh) = board::camera_hardware(&core, &id) {
                reader = fresh;
            }
            // Clear dedup state so post-reboot CLOCK_MONOTONIC timestamps (starting back near 0) are never skipped.
            last_ts = None;
            last_sig = None;
            last_clock_refresh = None;
            clock_smoother.reset();
            latency_smoother.reset();
        }
        idle_misses = idle_misses.saturating_add(1);
        let wait = if idle_misses < 4 {
            FAST_POLL
        } else {
            IDLE_POLL
        };
        tokio::time::sleep(wait).await;
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_conn_drop_does_not_clear_newer_conn_stats() {
        let map = StreamStatsMap::default();
        let key = stats_key("raze-1", "styx.cam0.preview", "frame");
        map.update(
            key.clone(),
            1,
            StreamStats {
                active: true,
                frame_seq: 10,
                ..StreamStats::default()
            },
        );
        map.update(
            key.clone(),
            2,
            StreamStats {
                active: true,
                frame_seq: 11,
                ..StreamStats::default()
            },
        );
        // Old connection #1 closing must NOT wipe newer connection #2's active stats.
        map.clear_if(&key, 1);
        let cur = map.get(&key).expect("conn 2 stats must remain");
        assert!(cur.active);
        assert_eq!(cur.frame_seq, 11);

        // Stale update from conn #1 must also be ignored.
        map.update(
            key.clone(),
            1,
            StreamStats {
                active: false,
                frame_seq: 10,
                ..StreamStats::default()
            },
        );
        assert_eq!(map.get(&key).unwrap().frame_seq, 11);

        // Closing conn #2 clears the entry cleanly.
        map.clear_if(&key, 2);
        assert!(map.get(&key).is_none());
    }

    #[test]
    fn new_slot_connection_cancels_prior_connection() {
        let map = StreamStatsMap::default();
        let slot = "raze-1|styx.cam0.preview|frame|calibration".to_string();
        let cancel1 = map.register_slot(slot.clone(), 1);
        assert!(!cancel1.load(Ordering::Relaxed));

        // Opening a second connection on the same viewer slot immediately cancels the first.
        let cancel2 = map.register_slot(slot.clone(), 2);
        assert!(cancel1.load(Ordering::Relaxed));
        assert!(!cancel2.load(Ordering::Relaxed));

        // Old connection #1 dropping must not remove conn #2's slot registration.
        map.clear_slot_if(&slot, 1);
        let cancel3 = map.register_slot(slot.clone(), 3);
        assert!(cancel2.load(Ordering::Relaxed));
        assert!(!cancel3.load(Ordering::Relaxed));
    }

    #[test]
    fn clock_offset_smoother_rejects_single_rtt_spike_and_accepts_persistent_step() {
        let mut s = board::ClockOffsetSmoother::default();
        assert_eq!(s.push(10_000_000), 10_000_000);
        // Single 80 ms RTT spike must be rejected.
        assert_eq!(s.push(90_000_000), 10_000_000);
        // Normal jitter within 25 ms clears pending jump and smooths gently.
        let v = s.push(12_000_000);
        assert!((v - 10_000_000).abs() <= 2_000_000);
        // A real 200 ms clock step persisting across 3 consecutive reads is accepted on read 3.
        assert_eq!(s.push(210_000_000), v);
        assert_eq!(s.push(211_000_000), v);
        assert_eq!(s.push(212_000_000), 212_000_000);
    }

    #[test]
    fn latency_smoother_clamps_small_negative_and_drops_glitches() {
        let mut s = board::LatencySmoother::default();
        assert_eq!(s.push(-2.5), Some(0.0));
        let next = s.push(20.0).unwrap();
        assert!(next > 0.0 && next < 20.0);
        // Bogus negative or >2000 ms clock-step glitches are ignored without poisoning EMA.
        assert_eq!(s.push(-300.0), Some(next));
        assert_eq!(s.push(5000.0), Some(next));
    }
}
