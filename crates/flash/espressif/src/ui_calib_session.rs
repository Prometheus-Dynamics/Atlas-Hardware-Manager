//! Guided camera calibration session client & 8x6 spatial coverage renderer
//! (`atlas-next esp ui-calib-session` / `esp.ui_calib_session`).
//!
//! Queries `/v1/cameras/{id}/calibration` and optional `/v1/cameras/{id}/calibration/session`
//! (`GET` for `status`, `POST` for `start`, `POST .../reset` with `DELETE` fallback for `reset`)
//! on a strictly validated local device HTTP endpoint. Gracefully falls back when firmware does
//! not yet expose a live calibration session endpoint, while still reporting active solved
//! intrinsics `(fx, fy, cx, cy, k1, k2)` and reprojection RMS. Strictly omits `min` everywhere.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Schema identifier for [`UiCalibSessionReport`].
pub const UI_CALIB_SESSION_FORMAT: &str = "atlas.esp-ui-calib-session";

/// Schema version for [`UI_CALIB_SESSION_FORMAT`].
pub const UI_CALIB_SESSION_VERSION: u32 = 1;

/// Default per-endpoint HTTP timeout for [`fetch_or_control_calib_session`] (`2_000 ms`).
pub const DEFAULT_UI_CALIB_SESSION_TIMEOUT_MS: u64 = 2_000;

/// Canonical guided calibration grid width (`8` columns).
pub const CALIB_GRID_COLS: u8 = 8;

/// Canonical guided calibration grid height (`6` rows).
pub const CALIB_GRID_ROWS: u8 = 6;

/// Total cells in the canonical `8x6` guided calibration coverage grid (`48`).
pub const CALIB_GRID_TOTAL: u8 = CALIB_GRID_COLS * CALIB_GRID_ROWS;

const GRID_MASK_48: u64 = (1u64 << 48) - 1;
const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;

/// Action supported by [`fetch_or_control_calib_session`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiCalibSessionAction {
    #[default]
    Status,
    Start,
    Reset,
}

impl UiCalibSessionAction {
    /// Parses `status`, `start`, or `reset` (case-insensitive).
    pub fn parse(raw: &str) -> Result<Self, EspError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "status" => Ok(Self::Status),
            "start" => Ok(Self::Start),
            "reset" => Ok(Self::Reset),
            other => Err(EspError::InvalidArg(format!(
                "unsupported calibration session action {other:?} (expected status, start or reset)"
            ))),
        }
    }

    /// Canonical wire/CLI label (`status`, `start`, or `reset`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Start => "start",
            Self::Reset => "reset",
        }
    }
}

/// Active solved camera intrinsics, radial/tangential distortion, and reprojection RMS.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiCalibSolvedSummary {
    pub width: u16,
    pub height: u16,
    pub fx: f64,
    pub fy: f64,
    pub cx: f64,
    pub cy: f64,
    pub k1: f64,
    pub k2: f64,
    pub p1: f64,
    pub p2: f64,
    pub k3: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reprojection_rms_px: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reprojection_max_px: Option<f64>,
}

/// Guided calibration session status & active solved intrinsics report
/// (`atlas.esp-ui-calib-session` v1, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiCalibSessionReport {
    pub format: String,
    pub version: u32,
    pub url: String,
    pub camera_id: String,
    pub action: UiCalibSessionAction,
    pub session_supported: bool,
    pub state: String,
    pub grid_cols: u8,
    pub grid_rows: u8,
    pub grid_mask: u64,
    pub cells_covered: u8,
    pub cells_total: u8,
    pub accepted_shots: u32,
    pub target_shots: u32,
    pub rejected_shots: u32,
    pub progress_pct: f64,
    pub scale_mask: u8,
    pub tilt_mask: u8,
    pub scale_diversity_ok: bool,
    pub tilt_diversity_ok: bool,
    pub ready_to_solve: bool,
    pub converged: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solved: Option<UiCalibSolvedSummary>,
}

fn validate_camera_id_segment(raw: &str) -> Result<String, EspError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || trimmed.contains("..")
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return Err(EspError::InvalidArg(format!(
            "invalid camera_id {raw:?} (expected 1..=64 ASCII alphanumeric/._- characters)"
        )));
    }
    Ok(trimmed.to_owned())
}

struct RawHttpReply {
    status: u16,
    body: String,
}

fn http_request_raw(
    ip: IpAddr,
    port: u16,
    host_hdr: &str,
    method: &str,
    path: &str,
    body: Option<&str>,
    timeout: Duration,
) -> Result<RawHttpReply, EspError> {
    let addr = SocketAddr::new(ip, port);
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| EspError::Io(format!("connect {addr} for {method} {path}: {e}")))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = match body {
        Some(payload) => format!(
            "{method} {path} HTTP/1.1\r\nHost: {host_hdr}\r\nAccept: application/json\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        ),
        None => format!(
            "{method} {path} HTTP/1.1\r\nHost: {host_hdr}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
        ),
    };
    stream
        .write_all(req.as_bytes())
        .map_err(|e| EspError::Io(format!("write {method} {path} to {addr}: {e}")))?;

    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() + n > MAX_HTTP_BODY_BYTES {
                    return Err(EspError::Io(format!(
                        "HTTP response for {method} {path} exceeded {MAX_HTTP_BODY_BYTES} bytes"
                    )));
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) && !buf.is_empty() =>
            {
                break;
            }
            Err(err) => {
                return Err(EspError::Io(format!(
                    "read {method} {path} from {addr}: {err}"
                )));
            }
        }
    }

    let split = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| EspError::Io(format!("malformed HTTP response from {addr} on {path}")))?;
    let head = std::str::from_utf8(&buf[..split])
        .map_err(|_| EspError::Io(format!("non-UTF-8 HTTP header from {addr} on {path}")))?;
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| EspError::Io(format!("missing HTTP status from {addr} on {path}")))?;
    let is_chunked = head.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });
    let raw_body = &buf[split + 4..];
    let decoded = if is_chunked {
        decode_chunked_body(raw_body).unwrap_or_else(|| raw_body.to_vec())
    } else {
        raw_body.to_vec()
    };
    let text = String::from_utf8_lossy(&decoded).into_owned();
    Ok(RawHttpReply { status, body: text })
}

fn decode_chunked_body(mut data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let crlf = data.windows(2).position(|w| w == b"\r\n")?;
        let size_line = std::str::from_utf8(&data[..crlf]).ok()?.trim();
        let hex = size_line.split(';').next()?.trim();
        let len = usize::from_str_radix(hex, 16).ok()?;
        data = &data[crlf + 2..];
        if len == 0 {
            return Some(out);
        }
        if data.len() < len + 2 || out.len() + len > MAX_HTTP_BODY_BYTES {
            return None;
        }
        out.extend_from_slice(&data[..len]);
        data = &data[len + 2..];
    }
}

fn read_u64_any(obj: &Value, keys: &[&str]) -> Option<u64> {
    for &k in keys {
        if let Some(v) = obj.get(k) {
            if let Some(n) = v.as_u64() {
                return Some(n);
            }
            if let Some(s) = v.as_str() {
                let t = s.trim();
                if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X"))
                    && let Ok(n) = u64::from_str_radix(hex, 16)
                {
                    return Some(n);
                }
                if let Ok(n) = t.parse::<u64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn read_f64_any(obj: &Value, keys: &[&str]) -> Option<f64> {
    for &k in keys {
        if let Some(v) = obj.get(k).and_then(Value::as_f64)
            && v.is_finite()
        {
            return Some(v);
        }
    }
    None
}

fn read_bool_any(obj: &Value, keys: &[&str]) -> Option<bool> {
    for &k in keys {
        if let Some(v) = obj.get(k).and_then(Value::as_bool) {
            return Some(v);
        }
    }
    None
}

fn parse_grid_mask(obj: &Value) -> u64 {
    if let Some(mask) = read_u64_any(obj, &["grid_mask", "coverage_mask", "cell_mask", "mask"]) {
        return mask & GRID_MASK_48;
    }
    if let Some(lo) = read_u64_any(obj, &["grid_mask_lo", "mask_lo"]) {
        let hi = read_u64_any(obj, &["grid_mask_hi", "mask_hi"]).unwrap_or(0);
        return (lo | (hi << 32)) & GRID_MASK_48;
    }
    for key in ["grid_cells", "coverage_grid", "cells"] {
        if let Some(arr) = obj.get(key).and_then(Value::as_array) {
            let mut mask = 0u64;
            for (idx, item) in arr.iter().take(usize::from(CALIB_GRID_TOTAL)).enumerate() {
                let filled = item
                    .as_bool()
                    .unwrap_or_else(|| item.as_u64().is_some_and(|n| n > 0));
                if filled {
                    mask |= 1u64 << idx;
                }
            }
            return mask & GRID_MASK_48;
        }
    }
    0
}

fn parse_distortion(obj: &Value) -> (f64, f64, f64, f64, f64) {
    if let Some(dist) = obj.get("distortion").or_else(|| obj.get("dist_coeffs")) {
        match dist {
            Value::Array(arr) => {
                let get = |i: usize| {
                    arr.get(i)
                        .and_then(Value::as_f64)
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.0)
                };
                return (get(0), get(1), get(2), get(3), get(4));
            }
            Value::Object(_) => {
                return (
                    read_f64_any(dist, &["k1"]).unwrap_or(0.0),
                    read_f64_any(dist, &["k2"]).unwrap_or(0.0),
                    read_f64_any(dist, &["p1"]).unwrap_or(0.0),
                    read_f64_any(dist, &["p2"]).unwrap_or(0.0),
                    read_f64_any(dist, &["k3"]).unwrap_or(0.0),
                );
            }
            _ => {}
        }
    }
    (
        read_f64_any(obj, &["k1"]).unwrap_or(0.0),
        read_f64_any(obj, &["k2"]).unwrap_or(0.0),
        read_f64_any(obj, &["p1"]).unwrap_or(0.0),
        read_f64_any(obj, &["p2"]).unwrap_or(0.0),
        read_f64_any(obj, &["k3"]).unwrap_or(0.0),
    )
}

fn parse_solved_calibration(val: &Value) -> Option<UiCalibSolvedSummary> {
    let candidate = val
        .get("calibrations")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .or_else(|| val.get("solved"))
        .or_else(|| val.get("calibration"))
        .unwrap_or(val);
    let intr = candidate.get("intrinsics").unwrap_or(candidate);

    let fx = read_f64_any(intr, &["fx"]).or_else(|| read_f64_any(candidate, &["fx"]))?;
    let fy = read_f64_any(intr, &["fy"]).or_else(|| read_f64_any(candidate, &["fy"]))?;
    let cx = read_f64_any(intr, &["cx"]).or_else(|| read_f64_any(candidate, &["cx"]))?;
    let cy = read_f64_any(intr, &["cy"]).or_else(|| read_f64_any(candidate, &["cy"]))?;
    if fx <= 0.0 || fy <= 0.0 {
        return None;
    }

    let width = read_u64_any(candidate, &["width", "image_width"])
        .or_else(|| read_u64_any(intr, &["width"]))
        .and_then(|n| u16::try_from(n).ok())
        .unwrap_or(0);
    let height = read_u64_any(candidate, &["height", "image_height"])
        .or_else(|| read_u64_any(intr, &["height"]))
        .and_then(|n| u16::try_from(n).ok())
        .unwrap_or(0);
    let (k1, k2, p1, p2, k3) = parse_distortion(candidate);
    let reprojection_rms_px = read_f64_any(
        candidate,
        &[
            "reprojection_rms_px",
            "reproj_rms_px",
            "reprojection_error_px",
            "rms_px",
            "rms",
        ],
    )
    .or_else(|| read_f64_any(val, &["reprojection_rms_px", "reproj_rms_px", "rms_px"]))
    .or_else(|| {
        read_u64_any(candidate, &["reprojection_rms_mpx", "reproj_rms_mpx"])
            .or_else(|| read_u64_any(val, &["reprojection_rms_mpx", "reproj_rms_mpx"]))
            .map(|mpx| mpx as f64 / 1000.0)
    })
    .filter(|&v| v >= 0.0);
    let reprojection_max_px = read_f64_any(
        candidate,
        &[
            "reprojection_max_px",
            "reproj_max_px",
            "max_reprojection_px",
            "max_px",
        ],
    )
    .or_else(|| read_f64_any(val, &["reprojection_max_px", "reproj_max_px"]))
    .or_else(|| {
        read_u64_any(candidate, &["reprojection_max_mpx", "reproj_max_mpx"])
            .or_else(|| read_u64_any(val, &["reprojection_max_mpx", "reproj_max_mpx"]))
            .map(|mpx| mpx as f64 / 1000.0)
    })
    .filter(|&v| v >= 0.0)
    .map(|v| reprojection_rms_px.map_or(v, |rms| v.max(rms)));

    Some(UiCalibSolvedSummary {
        width,
        height,
        fx,
        fy,
        cx,
        cy,
        k1,
        k2,
        p1,
        p2,
        k3,
        reprojection_rms_px,
        reprojection_max_px,
    })
}

fn resolve_camera_id(
    ip: IpAddr,
    port: u16,
    host_hdr: &str,
    explicit: Option<&str>,
    timeout: Duration,
) -> Result<String, EspError> {
    if let Some(id) = explicit {
        return validate_camera_id_segment(id);
    }
    if let Ok(rep) = http_request_raw(ip, port, host_hdr, "GET", "/v1/cameras", None, timeout)
        && (200..=299).contains(&rep.status)
        && let Ok(val) = serde_json::from_str::<Value>(&rep.body)
    {
        let first = val.as_array().and_then(|arr| arr.first()).or_else(|| {
            val.get("cameras")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
        });
        if let Some(cam) = first
            && let Some(raw_id) = cam.get("id").and_then(Value::as_str)
            && let Ok(clean) = validate_camera_id_segment(raw_id)
        {
            return Ok(clean);
        }
    }
    Ok("cam0".to_owned())
}

fn is_endpoint_unsupported(status: u16) -> bool {
    matches!(status, 404 | 405 | 501)
}

/// Queries or controls the live guided calibration session on a strictly validated local MCU
/// HTTP endpoint and fetches its active solved calibration.
///
/// Falls back gracefully (`session_supported = false`, `state = "unsupported"`) when the board
/// does not yet expose `/v1/cameras/{id}/calibration/session`, while still populating `solved`
/// from `/v1/cameras/{id}/calibration`.
pub fn fetch_or_control_calib_session(
    base_url: &str,
    camera_id: Option<&str>,
    action: UiCalibSessionAction,
    timeout_ms: u64,
) -> Result<UiCalibSessionReport, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(EspError::InvalidArg(format!(
            "invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;
    let host_hdr = if valid.port == 80 {
        valid.host.clone()
    } else {
        format!("{}:{}", valid.host, valid.port)
    };
    let timeout = Duration::from_millis(timeout_ms);
    let cid = resolve_camera_id(ip, valid.port, &host_hdr, camera_id, timeout)?;

    let session_path = format!("/v1/cameras/{cid}/calibration/session");
    let reset_path = format!("/v1/cameras/{cid}/calibration/session/reset");
    let calib_path = format!("/v1/cameras/{cid}/calibration");

    let session_reply = match action {
        UiCalibSessionAction::Status => http_request_raw(
            ip,
            valid.port,
            &host_hdr,
            "GET",
            &session_path,
            None,
            timeout,
        ),
        UiCalibSessionAction::Start => http_request_raw(
            ip,
            valid.port,
            &host_hdr,
            "POST",
            &session_path,
            Some("{}"),
            timeout,
        ),
        UiCalibSessionAction::Reset => {
            let primary = http_request_raw(
                ip,
                valid.port,
                &host_hdr,
                "POST",
                &reset_path,
                Some("{}"),
                timeout,
            );
            match primary {
                Ok(rep) if is_endpoint_unsupported(rep.status) => http_request_raw(
                    ip,
                    valid.port,
                    &host_hdr,
                    "DELETE",
                    &session_path,
                    None,
                    timeout,
                ),
                other => other,
            }
        }
    };

    let calib_reply =
        http_request_raw(ip, valid.port, &host_hdr, "GET", &calib_path, None, timeout);

    // If neither endpoint could be contacted at the TCP level, fail closed.
    let session_rep = match (session_reply, &calib_reply) {
        (Ok(rep), _) => Some(rep),
        (Err(err), Err(_)) => return Err(err),
        (Err(_), Ok(_)) => None,
    };

    let mut solved = calib_reply
        .ok()
        .filter(|rep| (200..=299).contains(&rep.status))
        .and_then(|rep| serde_json::from_str::<Value>(&rep.body).ok())
        .and_then(|val| parse_solved_calibration(&val));

    let mut session_supported = false;
    let mut state = "unsupported".to_owned();
    let mut grid_mask: u64 = 0;
    let mut accepted_shots: u32 = 0;
    let mut target_shots: u32 = 0;
    let mut rejected_shots: u32 = 0;
    let mut explicit_progress: Option<f64> = None;
    let mut scale_mask: u8 = 0;
    let mut tilt_mask: u8 = 0;
    let mut scale_diversity_ok = false;
    let mut tilt_diversity_ok = false;
    let mut ready_to_solve = false;
    let mut explicit_converged: Option<bool> = None;

    if let Some(rep) = session_rep {
        if (200..=299).contains(&rep.status) {
            session_supported = true;
            let parsed = serde_json::from_str::<Value>(&rep.body).unwrap_or(Value::Null);
            let obj = parsed.get("session").unwrap_or(&parsed);
            state = obj
                .get("state")
                .or_else(|| obj.get("status"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_ascii_lowercase)
                .unwrap_or_else(|| match action {
                    UiCalibSessionAction::Start => "collecting".into(),
                    UiCalibSessionAction::Reset => "idle".into(),
                    UiCalibSessionAction::Status => "active".into(),
                });
            grid_mask = parse_grid_mask(obj);
            accepted_shots = read_u64_any(
                obj,
                &[
                    "accepted_shots",
                    "shots_accepted",
                    "accepted",
                    "samples_accepted",
                ],
            )
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0);
            target_shots = read_u64_any(
                obj,
                &["target_shots", "shots_target", "required_shots", "target"],
            )
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0);
            rejected_shots = read_u64_any(
                obj,
                &[
                    "rejected_shots",
                    "shots_rejected",
                    "rejected",
                    "samples_rejected",
                ],
            )
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0);
            explicit_progress = read_f64_any(obj, &["progress_pct", "progress"]);
            let parsed_scale_mask = read_u64_any(obj, &["scale_mask"]).map(|v| (v & 0x7) as u8);
            let parsed_tilt_mask = read_u64_any(obj, &["tilt_mask"]).map(|v| (v & 0xF) as u8);
            scale_diversity_ok = read_bool_any(obj, &["scale_diversity_ok", "scale_ok"])
                .unwrap_or_else(|| parsed_scale_mask == Some(0x7));
            tilt_diversity_ok = read_bool_any(obj, &["tilt_diversity_ok", "tilt_ok"])
                .unwrap_or_else(|| parsed_tilt_mask == Some(0xF));
            scale_mask = parsed_scale_mask.unwrap_or(if scale_diversity_ok { 0x7 } else { 0 });
            tilt_mask = parsed_tilt_mask.unwrap_or(if tilt_diversity_ok { 0xF } else { 0 });
            ready_to_solve = read_bool_any(obj, &["ready_to_solve", "ready"])
                .unwrap_or(state == "ready" || state == "solved");
            explicit_converged = read_bool_any(obj, &["converged", "solve_converged"]);
            if solved.is_none() {
                solved = parse_solved_calibration(&parsed);
            }
        } else if !is_endpoint_unsupported(rep.status) {
            return Err(EspError::Io(format!(
                "calibration session {action:?} returned HTTP {}",
                rep.status
            )));
        }
    }

    let cells_covered = (grid_mask & GRID_MASK_48).count_ones() as u8;
    let progress_pct = if let Some(p) = explicit_progress {
        let pct = if p <= 1.0 && accepted_shots > 0 && p > 0.0 && !p.is_nan() {
            // Normalize fractional 0..=1 progress only if clearly fractional when explicit key was `progress`.
            if p <= 1.0 { p * 100.0 } else { p }
        } else {
            p
        };
        (pct.clamp(0.0, 100.0) * 10.0).round() / 10.0
    } else if target_shots > 0 {
        (((f64::from(accepted_shots) / f64::from(target_shots)) * 100.0).clamp(0.0, 100.0) * 10.0)
            .round()
            / 10.0
    } else if session_supported && cells_covered > 0 {
        (((f64::from(cells_covered) / f64::from(CALIB_GRID_TOTAL)) * 100.0).clamp(0.0, 100.0)
            * 10.0)
            .round()
            / 10.0
    } else {
        0.0
    };

    let converged = explicit_converged.unwrap_or_else(|| {
        if session_supported {
            state == "solved" || (ready_to_solve && solved.is_some())
        } else {
            solved.is_some()
        }
    });

    Ok(UiCalibSessionReport {
        format: UI_CALIB_SESSION_FORMAT.into(),
        version: UI_CALIB_SESSION_VERSION,
        url: valid.normalized_url,
        camera_id: cid,
        action,
        session_supported,
        state,
        grid_cols: CALIB_GRID_COLS,
        grid_rows: CALIB_GRID_ROWS,
        grid_mask: grid_mask & GRID_MASK_48,
        cells_covered,
        cells_total: CALIB_GRID_TOTAL,
        accepted_shots,
        target_shots,
        rejected_shots,
        progress_pct,
        scale_mask,
        tilt_mask,
        scale_diversity_ok,
        tilt_diversity_ok,
        ready_to_solve,
        converged,
        solved,
    })
}

/// Renders a guided calibration session report as clean Markdown with an `8x6` spatial coverage
/// grid (`#` covered / `.` uncovered), diversity badges, and active solved intrinsics
/// `(fx, fy, cx, cy, k1, k2)` + reprojection RMS (strictly omitting `min`).
#[must_use]
pub fn render_ui_calib_session_markdown(report: &UiCalibSessionReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "### Guided Calibration Session (`{}` / `{}`)",
        report.url, report.camera_id
    );
    let _ = writeln!(
        out,
        "- Action: `{}` | Supported: `{}` | State: `{}`",
        report.action.as_str(),
        if report.session_supported {
            "yes"
        } else {
            "no (fallback)"
        },
        report.state
    );
    let shots_str = if report.target_shots > 0 {
        format!("{}/{}", report.accepted_shots, report.target_shots)
    } else {
        report.accepted_shots.to_string()
    };
    let _ = writeln!(
        out,
        "- Progress: **{:.1}%** | Shots: `{}` accepted (`{}` rejected) | Grid: `{}/{}` (`0x{:012x}`)",
        report.progress_pct,
        shots_str,
        report.rejected_shots,
        report.cells_covered,
        report.cells_total,
        report.grid_mask
    );
    let _ = writeln!(
        out,
        "- Badges: scale=`{}` | tilt=`{}` | ready=`{}`",
        if report.scale_diversity_ok {
            "OK"
        } else {
            "NEED"
        },
        if report.tilt_diversity_ok {
            "OK"
        } else {
            "NEED"
        },
        if report.ready_to_solve { "YES" } else { "NO" }
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "```text");
    let _ = writeln!(
        out,
        "Spatial Coverage Grid ({}x{}):",
        report.grid_cols, report.grid_rows
    );
    for row in 0..report.grid_rows {
        let mut line = String::with_capacity(usize::from(report.grid_cols) * 2 + 8);
        let _ = write!(line, "r{row} ");
        for col in 0..report.grid_cols {
            let bit = u32::from(row) * u32::from(report.grid_cols) + u32::from(col);
            let ch = if (report.grid_mask >> bit) & 1 == 1 {
                '#'
            } else {
                '.'
            };
            line.push(ch);
            if col + 1 < report.grid_cols {
                line.push(' ');
            }
        }
        let _ = writeln!(out, "{line}");
    }
    let _ = writeln!(out, "```");
    let _ = writeln!(out);

    match &report.solved {
        Some(s) => {
            let rms_str = s
                .reprojection_rms_px
                .map_or_else(|| "n/a".into(), |v| format!("{v:.3} px"));
            let _ = writeln!(out, "| Resolution | fx | fy | cx | cy | k1 | k2 | RMS |");
            let _ = writeln!(
                out,
                "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
            );
            let _ = writeln!(
                out,
                "| {}x{} | {:.2} | {:.2} | {:.2} | {:.2} | {:.5} | {:.5} | {} |",
                s.width, s.height, s.fx, s.fy, s.cx, s.cy, s.k1, s.k2, rms_str
            );
        }
        None => {
            let _ = writeln!(out, "_No active solved calibration reported by board._");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    use std::thread;

    fn assert_no_min_keys(val: &Value) {
        match val {
            Value::Object(map) => {
                for (k, v) in map {
                    assert!(
                        k != "min" && !k.starts_with("min_") && !k.ends_with("_min"),
                        "forbidden min key in calibration session JSON: {k}"
                    );
                    assert_no_min_keys(v);
                }
            }
            Value::Array(arr) => {
                for item in arr {
                    assert_no_min_keys(item);
                }
            }
            _ => {}
        }
    }

    fn spawn_calib_mock(
        support_session: bool,
    ) -> (
        String,
        Arc<AtomicBool>,
        Arc<AtomicUsize>,
        thread::JoinHandle<()>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let reset_hits = Arc::new(AtomicUsize::new(0));
        let reset_bg = Arc::clone(&reset_hits);

        let handle = thread::spawn(move || {
            let mut active = false;
            let mut mask: u64 = 0x0000_FFFF_00FF;
            let mut accepted: u32 = 14;
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let mut parts = req.lines().next().unwrap_or("").split_whitespace();
                        let method = parts.next().unwrap_or("GET");
                        let path = parts.next().unwrap_or("/");

                        let (status, body) = match (method, path) {
                            ("GET", "/v1/cameras") => (
                                "200 OK",
                                r#"[{"id":"cam0","width":1280,"height":720}]"#.to_owned(),
                            ),
                            ("GET", "/v1/cameras/cam0/calibration") => (
                                "200 OK",
                                r#"{"camera_id":"cam0","width":1280,"height":720,"fx":912.5,"fy":913.25,"cx":641.0,"cy":358.5,"distortion":{"k1":-0.182,"k2":0.041,"p1":0.001,"p2":-0.002,"k3":0.003},"reprojection_rms_px":0.245}"#
                                    .to_owned(),
                            ),
                            ("GET", "/v1/cameras/cam0/calibration/session") if support_session => {
                                let state = if active { "collecting" } else { "ready" };
                                (
                                    "200 OK",
                                    format!(
                                        r#"{{"state":"{state}","grid_mask":{mask},"accepted_shots":{accepted},"target_shots":20,"rejected_shots":2,"scale_diversity_ok":true,"tilt_diversity_ok":true,"ready_to_solve":{}}}"#,
                                        if accepted >= 14 { "true" } else { "false" }
                                    ),
                                )
                            }
                            ("POST", "/v1/cameras/cam0/calibration/session") if support_session => {
                                active = true;
                                mask = 0x0000_0000_00FF;
                                accepted = 4;
                                (
                                    "200 OK",
                                    format!(
                                        r#"{{"state":"collecting","grid_mask":{mask},"accepted_shots":{accepted},"target_shots":20,"rejected_shots":0,"scale_diversity_ok":false,"tilt_diversity_ok":false,"ready_to_solve":false}}"#
                                    ),
                                )
                            }
                            ("POST", "/v1/cameras/cam0/calibration/session/reset")
                                if support_session =>
                            {
                                reset_bg.fetch_add(1, Ordering::Relaxed);
                                active = false;
                                mask = 0;
                                accepted = 0;
                                (
                                    "200 OK",
                                    r#"{"state":"idle","grid_mask":0,"accepted_shots":0,"target_shots":20,"rejected_shots":0,"scale_diversity_ok":false,"tilt_diversity_ok":false,"ready_to_solve":false}"#
                                        .to_owned(),
                                )
                            }
                            _ => ("404 Not Found", r#"{"error":"not found"}"#.to_owned()),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (format!("http://127.0.0.1:{port}"), stop, reset_hits, handle)
    }

    #[test]
    fn calib_session_controls_status_start_reset_and_renders_8x6_grid() {
        let (url, stop, reset_hits, handle) = spawn_calib_mock(true);

        let status =
            fetch_or_control_calib_session(&url, None, UiCalibSessionAction::Status, 2_000)
                .expect("status");
        assert!(status.session_supported);
        assert_eq!(status.camera_id, "cam0");
        assert_eq!(status.state, "ready");
        assert_eq!(status.grid_cols, 8);
        assert_eq!(status.grid_rows, 6);
        assert_eq!(status.cells_total, 48);
        assert_eq!(status.cells_covered, 24);
        assert_eq!(status.accepted_shots, 14);
        assert_eq!(status.target_shots, 20);
        assert_eq!(status.rejected_shots, 2);
        assert!((status.progress_pct - 70.0).abs() < 0.01);
        assert!(status.scale_diversity_ok);
        assert!(status.tilt_diversity_ok);
        assert!(status.ready_to_solve);
        let solved = status.solved.as_ref().expect("solved calibration");
        assert_eq!((solved.width, solved.height), (1280, 720));
        assert!((solved.fx - 912.5).abs() < 1e-6);
        assert!((solved.k1 - (-0.182)).abs() < 1e-6);
        assert!((solved.reprojection_rms_px.unwrap() - 0.245).abs() < 1e-6);
        assert_no_min_keys(&serde_json::to_value(&status).unwrap());

        let md = render_ui_calib_session_markdown(&status);
        assert!(md.contains("Spatial Coverage Grid (8x6):"));
        assert!(md.contains("r0 # # # # # # # #"));
        assert!(md.contains("r1 . . . . . . . ."));
        assert!(md.contains("r2 # # # # # # # #"));
        assert!(md.contains("r5 . . . . . . . ."));
        assert!(md.contains("scale=`OK` | tilt=`OK` | ready=`YES`"));
        assert!(md.contains("912.50") && md.contains("-0.18200") && md.contains("0.245 px"));

        let started =
            fetch_or_control_calib_session(&url, Some("cam0"), UiCalibSessionAction::Start, 2_000)
                .expect("start");
        assert_eq!(started.state, "collecting");
        assert_eq!(started.cells_covered, 8);
        assert_eq!(started.accepted_shots, 4);
        assert!(!started.ready_to_solve);

        let reset =
            fetch_or_control_calib_session(&url, Some("cam0"), UiCalibSessionAction::Reset, 2_000)
                .expect("reset");
        assert_eq!(reset_hits.load(Ordering::Relaxed), 1);
        assert_eq!(reset.state, "idle");
        assert_eq!(reset.grid_mask, 0);
        assert_eq!(reset.cells_covered, 0);
        assert_eq!(reset.accepted_shots, 0);

        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();
    }

    #[test]
    fn calib_session_falls_back_gracefully_when_session_endpoint_missing() {
        let (url, stop, _, handle) = spawn_calib_mock(false);

        let report =
            fetch_or_control_calib_session(&url, None, UiCalibSessionAction::Status, 2_000)
                .expect("fallback should succeed when calibration exists");
        assert!(!report.session_supported);
        assert_eq!(report.state, "unsupported");
        assert_eq!(report.grid_mask, 0);
        assert_eq!(report.cells_covered, 0);
        assert!(report.solved.is_some());
        assert_no_min_keys(&serde_json::to_value(&report).unwrap());

        let md = render_ui_calib_session_markdown(&report);
        assert!(md.contains("no (fallback)"));
        assert!(md.contains("912.50"));

        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();
    }

    #[test]
    fn calib_session_rejects_public_urls_and_bad_actions() {
        assert!(UiCalibSessionAction::parse("drop-table").is_err());
        assert!(
            fetch_or_control_calib_session(
                "http://8.8.8.8",
                None,
                UiCalibSessionAction::Status,
                1_000
            )
            .is_err()
        );
        assert!(
            fetch_or_control_calib_session(
                "http://127.0.0.1:9",
                Some("../etc"),
                UiCalibSessionAction::Status,
                1_000
            )
            .is_err()
        );
    }
}
