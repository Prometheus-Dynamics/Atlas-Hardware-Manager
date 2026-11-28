//! Live MCU unified vision compliance inspector (`atlas.esp-ui-vision-compliance` v1) aligned with
//! Daedalus `McuVisionComplianceReceipt` (`/v1/vision/compliance`, 6-monitor `0x3F` bitmask) and
//! Gaia `gaia.report.mcu-vision-compliance-gate` (`vision-compliance.json`, strictly omitting any
//! `min` keys).
//!
//! For each target board:
//! 1. Validates the URL fail-closed via [`crate::tunnel::validate_direct_device_http_url`].
//! 2. Probes `GET /v1/vision/compliance` first (`source = "measured"`), preserving the board's
//!    6-check compliance receipt (`0:pose`, `1:coplanar`, `2:latency`, `3:pacer`, `4:ae`, `5:sync`)
//!    verbatim while enforcing Gaia invariants (`active_check_mask`, `pass/warn/fail` counts,
//!    `vision_score_permille`, `overall`, `worst_check`).
//! 3. Falls back (`source = "derived"`) to `GET /v1/metrics` + `GET /v1/health` when
//!    `/v1/vision/compliance` is not served, synthesizing an honest 6-check `0x3F` receipt.

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Format identifier for [`UiVisionComplianceReport`].
pub const UI_VISION_COMPLIANCE_FORMAT: &str = "atlas.esp-ui-vision-compliance";
/// Schema version for [`UiVisionComplianceReport`].
pub const UI_VISION_COMPLIANCE_VERSION: u32 = 1;
/// Default per-board HTTP timeout in milliseconds.
pub const DEFAULT_UI_VISION_COMPLIANCE_TIMEOUT_MS: u64 = 2_000;
/// Total canonical vision compliance monitors in the 6-bit `0x3F` bitmask.
pub const VISION_COMPLIANCE_CHECK_COUNT: usize = 6;
/// Full 6-check active bitmask (`0x3F`).
pub const VISION_COMPLIANCE_FULL_MASK: u8 = 0x3F;
/// Default permille penalty per `warn` check (matches Daedalus `DEFAULT_COMPLIANCE_WARN_PENALTY`).
pub const DEFAULT_COMPLIANCE_WARN_PENALTY: u64 = 125;
/// Default permille penalty per `fail` check (matches Daedalus `DEFAULT_COMPLIANCE_FAIL_PENALTY`).
pub const DEFAULT_COMPLIANCE_FAIL_PENALTY: u64 = 350;

/// Canonical 6 vision compliance monitor names ordered by bit position (`0..6`), matching Daedalus
/// `ComplianceCheck` and Gaia `CANONICAL_VISION_CHECK_NAMES`.
pub const CANONICAL_VISION_CHECK_NAMES: [&str; VISION_COMPLIANCE_CHECK_COUNT] = [
    "pose",     // bit 0
    "coplanar", // bit 1
    "latency",  // bit 2
    "pacer",    // bit 3
    "ae",       // bit 4
    "sync",     // bit 5
];

const MAX_HTTP_RESPONSE_BYTES: usize = 256 * 1024;
const DEFAULT_DERIVED_LOOP_BUDGET_US: u64 = 40_000;
const DEFAULT_DERIVED_EXPOSURE_CEILING_US: u64 = 33_333;

/// Provenance of a board's vision compliance telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiVisionComplianceSource {
    /// Read directly from `/v1/vision/compliance` (`McuVisionComplianceReceipt`).
    Measured,
    /// Derived honestly from `/v1/metrics` + `/v1/health` when `/v1/vision/compliance` is absent.
    Derived,
}

impl UiVisionComplianceSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Unified three-level compliance verdict matching Daedalus `ComplianceVerdict` and Gaia
/// `VisionComplianceVerdict`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiVisionComplianceVerdict {
    #[default]
    Pass,
    Warn,
    Fail,
}

impl UiVisionComplianceVerdict {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Warn => "warn",
            Self::Fail => "fail",
        }
    }
}

/// One validated vision compliance check row matching Daedalus `write_vision_compliance_json` and
/// Gaia `VisionComplianceCheckRow`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiVisionComplianceCheckEntry {
    pub id: u8,
    pub name: String,
    pub verdict: UiVisionComplianceVerdict,
    pub detail: u64,
}

/// Per-board vision compliance summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiVisionComplianceBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiVisionComplianceSource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub overall: UiVisionComplianceVerdict,
    pub vision_score_permille: u64,
    pub active_count: u64,
    pub pass_count: u64,
    pub warn_count: u64,
    pub fail_count: u64,
    pub active_check_mask: u8,
    pub active_check_mask_hex: String,
    pub worst_check: String,
    pub checks: Vec<UiVisionComplianceCheckEntry>,
}

/// Multi-board vision compliance report (`atlas.esp-ui-vision-compliance` v1, strictly omitting
/// `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiVisionComplianceReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub derived_boards: usize,
    pub worst_overall: UiVisionComplianceVerdict,
    pub floor_vision_score_permille: u64,
    pub floor_active_count: u64,
    pub common_active_mask: u8,
    pub common_active_mask_hex: String,
    pub total_pass_count: u64,
    pub total_warn_count: u64,
    pub total_fail_count: u64,
    pub worst_check: String,
    pub boards: Vec<UiVisionComplianceBoardSummary>,
}

/// Formats a 6-bit `active_check_mask` as canonical lowercase `"0x3f"`.
#[must_use]
pub fn fmt_vision_mask_hex(mask: u8) -> String {
    format!("0x{mask:02x}")
}

/// Formats a `0..=1000` permille score as `"98.5%"` without floating-point rounding drift.
#[must_use]
pub fn fmt_vision_permille_pct(permille: u64) -> String {
    format!("{}.{}%", permille / 10, permille % 10)
}

fn canonical_check_id(name: &str) -> Option<u8> {
    let norm = name.trim().to_ascii_lowercase();
    CANONICAL_VISION_CHECK_NAMES
        .iter()
        .position(|&c| c == norm)
        .map(|i| i as u8)
}

fn canonical_check_name(id: u8) -> Option<&'static str> {
    CANONICAL_VISION_CHECK_NAMES.get(usize::from(id)).copied()
}

fn parse_verdict_str(raw: &str) -> Option<UiVisionComplianceVerdict> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pass" | "ok" | "locked" | "compliant" | "healthy" => Some(UiVisionComplianceVerdict::Pass),
        "warn" | "warning" | "jittery" | "partial" | "margin_tight" | "drifting" => {
            Some(UiVisionComplianceVerdict::Warn)
        }
        "fail" | "failed" | "critical" | "error" | "breached" | "stalled" | "unstable" => {
            Some(UiVisionComplianceVerdict::Fail)
        }
        _ => None,
    }
}

fn json_u64(val: Option<&Value>) -> Option<u64> {
    let v = val?;
    if let Some(u) = v.as_u64() {
        Some(u)
    } else if let Some(i) = v.as_i64() {
        u64::try_from(i).ok()
    } else if let Some(f) = v.as_f64() {
        if f.is_finite() && f >= 0.0 {
            Some(f.round() as u64)
        } else {
            None
        }
    } else {
        None
    }
}

fn json_f64(val: Option<&Value>) -> Option<f64> {
    val?.as_f64().filter(|f| f.is_finite())
}

fn split_http_url(url: &str) -> Result<(String, u16, String), EspError> {
    let valid = validate_direct_device_http_url(url)?;
    let rest = valid
        .normalized_url
        .strip_prefix("http://")
        .ok_or_else(|| EspError::InvalidArg("direct device URL must start with http://".into()))?;
    let (host_port, path_part) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = if let Some(stripped) = host_port.strip_prefix('[') {
        let end = stripped
            .find(']')
            .ok_or_else(|| EspError::InvalidArg("malformed IPv6 host in URL".into()))?;
        let h = stripped[..end].to_string();
        let after = &stripped[end + 1..];
        let p = if let Some(ps) = after.strip_prefix(':') {
            ps.parse::<u16>()
                .map_err(|_| EspError::InvalidArg("invalid port in URL".into()))?
        } else {
            80
        };
        (h, p)
    } else if let Some((h, ps)) = host_port.rsplit_once(':') {
        let p = ps
            .parse::<u16>()
            .map_err(|_| EspError::InvalidArg("invalid port in URL".into()))?;
        (h.to_string(), p)
    } else {
        (host_port.to_string(), 80)
    };
    Ok((host, port, path_part.to_string()))
}

fn http_get_json_body(
    base_url: &str,
    rel_path: &str,
    timeout: Duration,
) -> Result<(u16, Value), EspError> {
    let (host, port, base_path) = split_http_url(base_url)?;
    let prefix = base_path.trim_end_matches('/');
    let req_path = format!("{prefix}{rel_path}");
    let addr: SocketAddr = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| EspError::InvalidArg(format!("resolve {host}:{port}: {e}")))?
        .next()
        .ok_or_else(|| EspError::InvalidArg(format!("no socket address for {host}:{port}")))?;

    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| EspError::Io(format!("connect {host}:{port}{req_path}: {e}")))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_header = if port == 80 {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "GET {req_path} HTTP/1.1\r\nHost: {host_header}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| EspError::Io(format!("write {req_path}: {e}")))?;

    let mut raw = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len().saturating_add(n) > MAX_HTTP_RESPONSE_BYTES {
                    return Err(EspError::Io(format!(
                        "response from {req_path} exceeded {MAX_HTTP_RESPONSE_BYTES} bytes"
                    )));
                }
                raw.extend_from_slice(&chunk[..n]);
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if raw.is_empty() {
                    return Err(EspError::Io(format!("read timeout on {req_path}: {e}")));
                }
                break;
            }
            Err(e) => return Err(EspError::Io(format!("read {req_path}: {e}"))),
        }
    }

    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| EspError::Io(format!("malformed HTTP response from {req_path}")))?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| EspError::Io(format!("missing HTTP status line from {req_path}")))?;
    let body_bytes = &raw[split + 4..];
    let val: Value = serde_json::from_slice(body_bytes)
        .map_err(|e| EspError::Io(format!("invalid JSON from {req_path}: {e}")))?;
    Ok((status, val))
}

fn finalize_board(
    b: &mut UiVisionComplianceBoardSummary,
    reported_score: Option<u64>,
    reported_worst_check: Option<&str>,
) {
    // Deduplicate and sort checks by canonical id (0..6).
    let mut seen = BTreeSet::new();
    let mut dedup = Vec::with_capacity(b.checks.len());
    for mut c in b.checks.drain(..) {
        if let Some(canon_name) = canonical_check_name(c.id)
            && seen.insert(c.id)
        {
            c.name = canon_name.to_string();
            dedup.push(c);
        }
    }
    dedup.sort_by_key(|c| c.id);

    let mut mask = 0u8;
    let mut pass_count = 0u64;
    let mut warn_count = 0u64;
    let mut fail_count = 0u64;
    let mut overall = UiVisionComplianceVerdict::Pass;
    let mut first_worst_for_overall: Option<String> = None;

    for c in &dedup {
        mask |= 1u8 << c.id;
        match c.verdict {
            UiVisionComplianceVerdict::Pass => pass_count += 1,
            UiVisionComplianceVerdict::Warn => warn_count += 1,
            UiVisionComplianceVerdict::Fail => fail_count += 1,
        }
        if c.verdict > overall {
            overall = c.verdict;
            first_worst_for_overall = Some(c.name.clone());
        }
    }

    let active_count = u64::from(mask.count_ones());
    let computed_penalty = warn_count
        .saturating_mul(DEFAULT_COMPLIANCE_WARN_PENALTY)
        .saturating_add(fail_count.saturating_mul(DEFAULT_COMPLIANCE_FAIL_PENALTY));
    let default_score = if !b.reachable {
        0
    } else {
        1_000u64.saturating_sub(computed_penalty)
    };
    let vision_score_permille = reported_score.map_or(default_score, |s| s.min(1_000));

    let worst_check = if overall == UiVisionComplianceVerdict::Pass {
        String::new()
    } else if let Some(raw) = reported_worst_check {
        let norm = raw.trim().to_ascii_lowercase();
        if dedup.iter().any(|c| c.name == norm && c.verdict == overall) {
            norm
        } else {
            first_worst_for_overall.unwrap_or_default()
        }
    } else {
        first_worst_for_overall.unwrap_or_default()
    };

    b.checks = dedup;
    b.active_check_mask = mask;
    b.active_check_mask_hex = fmt_vision_mask_hex(mask);
    b.active_count = active_count;
    b.pass_count = pass_count;
    b.warn_count = warn_count;
    b.fail_count = fail_count;
    b.overall = if b.reachable {
        overall
    } else {
        UiVisionComplianceVerdict::Fail
    };
    b.vision_score_permille = vision_score_permille;
    b.worst_check = worst_check;

    b.passed = b.reachable
        && b.active_count > 0
        && b.fail_count == 0
        && b.overall != UiVisionComplianceVerdict::Fail;
    b.verdict = if b.passed {
        "PASS".into()
    } else {
        "FAIL".into()
    };
}

fn parse_measured_vision_compliance(
    board: &str,
    url: &str,
    val: &Value,
) -> Option<UiVisionComplianceBoardSummary> {
    let obj = val.as_object()?;
    let checks_arr = obj.get("checks")?.as_array()?;
    let has_sig = obj.get("vision_score_permille").is_some()
        || obj.get("active_check_mask").is_some()
        || obj
            .get("overall")
            .and_then(Value::as_str)
            .and_then(parse_verdict_str)
            .is_some();
    if !has_sig {
        return None;
    }

    let mut checks = Vec::with_capacity(checks_arr.len());
    for item in checks_arr {
        let cobj = item.as_object()?;
        let raw_id = json_u64(cobj.get("id")).and_then(|v| u8::try_from(v).ok());
        let raw_name = cobj
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let (id, name) = match (raw_id, raw_name) {
            (Some(id), _) => {
                let canon = canonical_check_name(id)?;
                (id, canon.to_string())
            }
            (None, Some(nm)) => {
                let id = canonical_check_id(nm)?;
                let canon = canonical_check_name(id)?;
                (id, canon.to_string())
            }
            (None, None) => return None,
        };
        let verdict = cobj
            .get("verdict")
            .and_then(Value::as_str)
            .and_then(parse_verdict_str)?;
        let detail = json_u64(cobj.get("detail")).unwrap_or(0);
        checks.push(UiVisionComplianceCheckEntry {
            id,
            name,
            verdict,
            detail,
        });
    }

    let reported_score = json_u64(obj.get("vision_score_permille"));
    let reported_worst = obj
        .get("worst_check")
        .or_else(|| obj.get("worst_check_tag"))
        .and_then(Value::as_str);

    let mut summary = UiVisionComplianceBoardSummary {
        board: board.to_string(),
        url: url.to_string(),
        reachable: true,
        source: UiVisionComplianceSource::Measured,
        measured: true,
        passed: false,
        verdict: "FAIL".into(),
        overall: UiVisionComplianceVerdict::Pass,
        vision_score_permille: 1_000,
        active_count: 0,
        pass_count: 0,
        warn_count: 0,
        fail_count: 0,
        active_check_mask: 0,
        active_check_mask_hex: fmt_vision_mask_hex(0),
        worst_check: String::new(),
        checks,
    };
    finalize_board(&mut summary, reported_score, reported_worst);
    Some(summary)
}

fn derive_vision_compliance(
    board: &str,
    url: &str,
    metrics: Option<&Value>,
    health: Option<&Value>,
) -> UiVisionComplianceBoardSummary {
    let reachable = metrics.is_some() || health.is_some();
    let mut summary = UiVisionComplianceBoardSummary {
        board: board.to_string(),
        url: url.to_string(),
        reachable,
        source: UiVisionComplianceSource::Derived,
        measured: false,
        passed: false,
        verdict: "FAIL".into(),
        overall: UiVisionComplianceVerdict::Fail,
        vision_score_permille: 0,
        active_count: 0,
        pass_count: 0,
        warn_count: 0,
        fail_count: 0,
        active_check_mask: 0,
        active_check_mask_hex: fmt_vision_mask_hex(0),
        worst_check: String::new(),
        checks: Vec::new(),
    };
    if !reachable {
        finalize_board(&mut summary, Some(0), None);
        return summary;
    }

    let m_obj = metrics.and_then(Value::as_object);
    let v_obj = m_obj
        .and_then(|o| o.get("vision"))
        .and_then(Value::as_object);
    let cam_obj = m_obj
        .and_then(|o| o.get("camera").or_else(|| o.get("optics")))
        .and_then(Value::as_object);
    let h_obj = health.and_then(Value::as_object);

    // 0: pose — flip/jump count if non-zero else jitter_mpx
    let pose_flips = json_u64(
        v_obj
            .and_then(|v| v.get("pose_flips").or_else(|| v.get("pose_flip_count")))
            .or_else(|| m_obj.and_then(|m| m.get("pose_flips"))),
    )
    .unwrap_or(0);
    let jitter_mpx = json_u64(v_obj.and_then(|v| v.get("jitter_mpx"))).unwrap_or_else(|| {
        json_f64(v_obj.and_then(|v| v.get("jitter_px")))
            .map_or(0, |px| (px.max(0.0) * 1000.0).round() as u64)
    });
    let pose_verdict = if pose_flips > 0 {
        UiVisionComplianceVerdict::Fail
    } else if jitter_mpx > 1_500 {
        UiVisionComplianceVerdict::Warn
    } else {
        UiVisionComplianceVerdict::Pass
    };
    let pose_detail = if pose_flips > 0 {
        pose_flips
    } else {
        jitter_mpx
    };

    // 1: coplanar — consensus permille
    let consensus_permille = json_u64(v_obj.and_then(|v| {
        v.get("coplanar_consensus_permille")
            .or_else(|| v.get("consensus_permille"))
    }))
    .unwrap_or(1_000)
    .min(1_000);
    let coplanar_verdict = if consensus_permille < 600 {
        UiVisionComplianceVerdict::Fail
    } else if consensus_permille < 850 {
        UiVisionComplianceVerdict::Warn
    } else {
        UiVisionComplianceVerdict::Pass
    };

    // 2: latency — full-loop max latency vs 40ms SLA budget
    let loop_max_us = json_u64(v_obj.and_then(|v| v.get("loop_max_us")))
        .or_else(|| json_u64(v_obj.and_then(|v| v.get("det_max_us"))))
        .unwrap_or(0);
    let budget_us = json_u64(v_obj.and_then(|v| v.get("loop_max_budget_us")))
        .filter(|&b| b > 0)
        .unwrap_or(DEFAULT_DERIVED_LOOP_BUDGET_US);
    let (latency_verdict, latency_detail) = if loop_max_us > budget_us {
        let ratio = budget_us.saturating_mul(1_000) / loop_max_us.max(1);
        (UiVisionComplianceVerdict::Fail, ratio.min(999))
    } else if loop_max_us.saturating_mul(100) > budget_us.saturating_mul(85) {
        (UiVisionComplianceVerdict::Warn, 950)
    } else {
        (UiVisionComplianceVerdict::Pass, 1_000)
    };

    // 3: pacer — frame pacing health from fps & deadline overruns
    let fps = json_f64(v_obj.and_then(|v| v.get("fps"))).unwrap_or(30.0);
    let frames_total = json_u64(v_obj.and_then(|v| v.get("frames_total"))).unwrap_or(0);
    let overruns = json_u64(v_obj.and_then(|v| {
        v.get("deadline_overruns")
            .or_else(|| v.get("dropped_frames"))
    }))
    .unwrap_or(0);
    let (pacer_verdict, pacer_detail) = if (frames_total > 0 && fps <= 0.1) || overruns > 5 {
        (UiVisionComplianceVerdict::Fail, 500)
    } else if overruns > 0 || (frames_total > 0 && fps < 15.0) {
        let on_time = frames_total
            .saturating_sub(overruns)
            .saturating_mul(1_000)
            .checked_div(frames_total)
            .map_or(900, |v| v.min(999));
        (UiVisionComplianceVerdict::Warn, on_time)
    } else {
        (UiVisionComplianceVerdict::Pass, 1_000)
    };

    // 4: ae — auto-exposure budget & camera driver fault
    let exposure_us = json_u64(
        cam_obj
            .and_then(|c| c.get("exposure_us"))
            .or_else(|| m_obj.and_then(|m| m.get("exposure_us"))),
    )
    .unwrap_or(4_000);
    let camera_fault = cam_obj
        .and_then(|c| c.get("driver_fault"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || v_obj
            .and_then(|v| v.get("camera_fault_state"))
            .and_then(Value::as_str)
            .is_some_and(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "fault" | "error"))
        || h_obj
            .and_then(|h| h.get("status"))
            .and_then(Value::as_str)
            .is_some_and(|s| {
                matches!(
                    s.trim().to_ascii_lowercase().as_str(),
                    "fault" | "error" | "critical"
                )
            });
    let ae_verdict = if camera_fault {
        UiVisionComplianceVerdict::Fail
    } else if exposure_us > DEFAULT_DERIVED_EXPOSURE_CEILING_US {
        UiVisionComplianceVerdict::Warn
    } else {
        UiVisionComplianceVerdict::Pass
    };

    // 5: sync — multi-cam / clock sync permille
    let sync_permille = json_u64(
        m_obj
            .and_then(|m| m.get("sync_permille"))
            .or_else(|| v_obj.and_then(|v| v.get("sync_permille"))),
    )
    .unwrap_or(1_000)
    .min(1_000);
    let sync_verdict = if sync_permille < 700 {
        UiVisionComplianceVerdict::Fail
    } else if sync_permille < 950 {
        UiVisionComplianceVerdict::Warn
    } else {
        UiVisionComplianceVerdict::Pass
    };

    summary.checks = vec![
        UiVisionComplianceCheckEntry {
            id: 0,
            name: "pose".into(),
            verdict: pose_verdict,
            detail: pose_detail,
        },
        UiVisionComplianceCheckEntry {
            id: 1,
            name: "coplanar".into(),
            verdict: coplanar_verdict,
            detail: consensus_permille,
        },
        UiVisionComplianceCheckEntry {
            id: 2,
            name: "latency".into(),
            verdict: latency_verdict,
            detail: latency_detail,
        },
        UiVisionComplianceCheckEntry {
            id: 3,
            name: "pacer".into(),
            verdict: pacer_verdict,
            detail: pacer_detail,
        },
        UiVisionComplianceCheckEntry {
            id: 4,
            name: "ae".into(),
            verdict: ae_verdict,
            detail: exposure_us,
        },
        UiVisionComplianceCheckEntry {
            id: 5,
            name: "sync".into(),
            verdict: sync_verdict,
            detail: sync_permille,
        },
    ];
    finalize_board(&mut summary, None, None);
    summary
}

/// Fetches a single board's vision compliance receipt (`measured` from `/v1/vision/compliance`,
/// else `derived` from `/v1/metrics` + `/v1/health`). Rejects non-local URLs fail-closed.
pub fn fetch_ui_vision_compliance(
    board: &str,
    url: &str,
    timeout: Duration,
) -> Result<UiVisionComplianceBoardSummary, EspError> {
    let valid = validate_direct_device_http_url(url)?;
    let norm_url = valid.normalized_url;

    if let Ok((200, val)) = http_get_json_body(&norm_url, "/v1/vision/compliance", timeout)
        && let Some(measured) = parse_measured_vision_compliance(board, &norm_url, &val)
    {
        return Ok(measured);
    }

    let metrics = http_get_json_body(&norm_url, "/v1/metrics", timeout)
        .ok()
        .filter(|(s, _)| *s == 200)
        .map(|(_, v)| v);
    let health = http_get_json_body(&norm_url, "/v1/health", timeout)
        .ok()
        .filter(|(s, _)| *s == 200)
        .map(|(_, v)| v);

    Ok(derive_vision_compliance(
        board,
        &norm_url,
        metrics.as_ref(),
        health.as_ref(),
    ))
}

/// Inspects a fleet of local Device UI targets into a deterministic [`UiVisionComplianceReport`].
pub fn fetch_fleet_ui_vision_compliance(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiVisionComplianceReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "vision compliance check requires at least one target board".into(),
        ));
    }

    let mut boards = Vec::with_capacity(targets.len());
    for (label, url) in targets {
        boards.push(fetch_ui_vision_compliance(label, url, timeout)?);
    }

    let mut passed_boards = 0usize;
    let mut failed_boards = 0usize;
    let mut measured_boards = 0usize;
    let mut derived_boards = 0usize;
    let mut worst_overall = UiVisionComplianceVerdict::Pass;
    let mut floor_vision_score_permille = u64::MAX;
    let mut floor_active_count = u64::MAX;
    let mut common_active_mask = VISION_COMPLIANCE_FULL_MASK;
    let mut total_pass_count = 0u64;
    let mut total_warn_count = 0u64;
    let mut total_fail_count = 0u64;
    let mut worst_check = String::new();

    for b in &boards {
        if b.passed {
            passed_boards += 1;
        } else {
            failed_boards += 1;
        }
        if b.measured {
            measured_boards += 1;
        } else {
            derived_boards += 1;
        }
        if b.overall > worst_overall {
            worst_overall = b.overall;
            worst_check = b.worst_check.clone();
        } else if b.overall == worst_overall && worst_check.is_empty() && !b.worst_check.is_empty()
        {
            worst_check = b.worst_check.clone();
        }
        floor_vision_score_permille = floor_vision_score_permille.min(b.vision_score_permille);
        floor_active_count = floor_active_count.min(b.active_count);
        common_active_mask &= b.active_check_mask;
        total_pass_count = total_pass_count.saturating_add(b.pass_count);
        total_warn_count = total_warn_count.saturating_add(b.warn_count);
        total_fail_count = total_fail_count.saturating_add(b.fail_count);
    }

    if floor_vision_score_permille == u64::MAX {
        floor_vision_score_permille = 0;
    }
    if floor_active_count == u64::MAX {
        floor_active_count = 0;
    }

    let passed = failed_boards == 0;
    Ok(UiVisionComplianceReport {
        format: UI_VISION_COMPLIANCE_FORMAT.into(),
        version: UI_VISION_COMPLIANCE_VERSION,
        passed,
        verdict: if passed { "PASS".into() } else { "FAIL".into() },
        total_boards: boards.len(),
        passed_boards,
        failed_boards,
        measured_boards,
        derived_boards,
        worst_overall,
        floor_vision_score_permille,
        floor_active_count,
        common_active_mask,
        common_active_mask_hex: fmt_vision_mask_hex(common_active_mask),
        total_pass_count,
        total_warn_count,
        total_fail_count,
        worst_check,
        boards,
    })
}

/// Renders a Markdown summary table for [`UiVisionComplianceReport`] (strictly omitting `min`).
#[must_use]
pub fn render_ui_vision_compliance_table(report: &UiVisionComplianceReport) -> String {
    let mut out = String::new();
    out.push_str("# MCU Vision Compliance\n\n");
    out.push_str(&format!(
        "- Verdict: **{}** ({}/{} PASS · {} measured / {} derived · worst `{}`)\n",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.measured_boards,
        report.derived_boards,
        report.worst_overall.as_str(),
    ));
    out.push_str(&format!(
        "- Score floor: {} · Active floor: {}/6 (common mask `{}`) · Pass/Warn/Fail: {}/{}/{} · Worst check: `{}`\n\n",
        fmt_vision_permille_pct(report.floor_vision_score_permille),
        report.floor_active_count,
        report.common_active_mask_hex,
        report.total_pass_count,
        report.total_warn_count,
        report.total_fail_count,
        if report.worst_check.is_empty() {
            "none"
        } else {
            &report.worst_check
        },
    ));
    out.push_str(
        "| Board | Source | Verdict | Overall | Score | Active Mask | P/W/F | Worst Check |\n",
    );
    out.push_str("| --- | --- | --- | --- | ---: | --- | --- | --- |\n");
    for b in &report.boards {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {}/6 ({}) | {}/{}/{} | {} |\n",
            b.board,
            b.source.as_str(),
            b.verdict,
            b.overall.as_str(),
            fmt_vision_permille_pct(b.vision_score_permille),
            b.active_count,
            b.active_check_mask_hex,
            b.pass_count,
            b.warn_count,
            b.fail_count,
            if b.worst_check.is_empty() {
                "-"
            } else {
                &b.worst_check
            },
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn spawn_mock(
        mode: &'static str,
    ) -> (SocketAddr, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_pass", "/v1/vision/compliance") => (
                                "200 OK",
                                r#"{"overall":"pass","vision_score_permille":1000,"active_count":6,"pass_count":6,"warn_count":0,"fail_count":0,"active_check_mask":63,"worst_check":"","checks":[{"id":0,"name":"pose","verdict":"pass","detail":120},{"id":1,"name":"coplanar","verdict":"pass","detail":1000},{"id":2,"name":"latency","verdict":"pass","detail":1000},{"id":3,"name":"pacer","verdict":"pass","detail":1000},{"id":4,"name":"ae","verdict":"pass","detail":4200},{"id":5,"name":"sync","verdict":"pass","detail":1000}]}"#,
                            ),
                            ("derived_warn", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":30.0,"frames_total":100,"loop_max_us":36000,"det_max_us":22000},"camera":{"exposure_us":4500}}"#,
                            ),
                            ("derived_warn", "/v1/health") => {
                                ("200 OK", r#"{"service":"helios-api","status":"ok"}"#)
                            }
                            ("measured_fail", "/v1/vision/compliance") => (
                                "200 OK",
                                r#"{"overall":"fail","vision_score_permille":525,"active_count":6,"pass_count":4,"warn_count":1,"fail_count":1,"active_check_mask":63,"worst_check":"pose","checks":[{"id":0,"name":"pose","verdict":"fail","detail":3},{"id":1,"name":"coplanar","verdict":"pass","detail":980},{"id":2,"name":"latency","verdict":"warn","detail":940},{"id":3,"name":"pacer","verdict":"pass","detail":1000},{"id":4,"name":"ae","verdict":"pass","detail":5000},{"id":5,"name":"sync","verdict":"pass","detail":1000}]}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    }

    #[test]
    fn inspects_measured_derived_warn_and_fail_omitting_min() {
        // Public IP rejected fail-closed.
        assert!(
            fetch_ui_vision_compliance("pub", "http://8.8.8.8/", Duration::from_millis(500))
                .is_err()
        );

        let (m_addr, m_stop, m_srv) = spawn_mock("measured_pass");
        let (d_addr, d_stop, d_srv) = spawn_mock("derived_warn");
        let rep = fetch_fleet_ui_vision_compliance(
            &[
                ("cam-a".into(), format!("http://{m_addr}/")),
                ("cam-b".into(), format!("http://{d_addr}/")),
            ],
            Duration::from_millis(1500),
        )
        .unwrap();
        m_stop.store(true, Ordering::Relaxed);
        d_stop.store(true, Ordering::Relaxed);
        m_srv.join().unwrap();
        d_srv.join().unwrap();

        assert!(rep.passed);
        assert_eq!(rep.verdict, "PASS");
        assert_eq!(rep.measured_boards, 1);
        assert_eq!(rep.derived_boards, 1);
        assert_eq!(rep.common_active_mask, 0x3F);
        assert_eq!(rep.common_active_mask_hex, "0x3f");
        assert_eq!(rep.worst_overall, UiVisionComplianceVerdict::Warn);
        assert_eq!(rep.worst_check, "latency");
        assert_eq!(rep.boards[0].source, UiVisionComplianceSource::Measured);
        assert_eq!(rep.boards[0].vision_score_permille, 1_000);
        assert_eq!(rep.boards[1].source, UiVisionComplianceSource::Derived);
        assert_eq!(rep.boards[1].overall, UiVisionComplianceVerdict::Warn);
        assert_eq!(rep.boards[1].warn_count, 1);
        assert_eq!(rep.boards[1].vision_score_permille, 875);
        assert_eq!(rep.boards[1].worst_check, "latency");

        let json_txt = serde_json::to_string(&rep).unwrap();
        assert!(!json_txt.contains("\"min") && !json_txt.contains("_min"));
        let md = render_ui_vision_compliance_table(&rep);
        assert!(md.contains("MCU Vision Compliance"));
        assert!(md.contains("0x3f"));

        // Fail board -> FAIL.
        let (f_addr, f_stop, f_srv) = spawn_mock("measured_fail");
        let f_rep = fetch_fleet_ui_vision_compliance(
            &[("cam-f".into(), format!("http://{f_addr}/"))],
            Duration::from_millis(1500),
        )
        .unwrap();
        f_stop.store(true, Ordering::Relaxed);
        f_srv.join().unwrap();

        assert!(!f_rep.passed);
        assert_eq!(f_rep.verdict, "FAIL");
        assert_eq!(f_rep.worst_overall, UiVisionComplianceVerdict::Fail);
        assert_eq!(f_rep.worst_check, "pose");
        assert_eq!(f_rep.total_fail_count, 1);
        assert_eq!(f_rep.floor_vision_score_permille, 525);
    }
}
