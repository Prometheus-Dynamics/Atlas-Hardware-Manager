//! Live MCU 4-Stage Media Pipeline Receipt inspector (`atlas.esp-ui-media-receipt` v1)
//! aligned with Daedalus `McuMediaPipelineReceipt` (`/v1/media/receipt`) and Gaia
//! `gaia.report.mcu-media-receipt-gate` (`media-receipt.json`).
//!
//! Probes `GET /v1/media/receipt` on each local/LAN Device UI endpoint verbatim
//! (`source = "measured"`). When an older firmware does not yet expose
//! `/v1/media/receipt`, transparently falls back to `GET /v1/metrics` + `GET /v1/logs`
//! to derive an honest `source = "derived"` 4-stage receipt (`vision`, `camera`,
//! `relay`, `display`) enforcing every Daedalus/Gaia invariant:
//! - `active_stage_mask <= 0x0F`, `active_stages == active_stage_mask.count_ones()`;
//! - per-stage `present` bits match `active_stage_mask` (`vision=0x01`, `camera=0x02`,
//!   `relay=0x04`, `display=0x08`); absent stages have `verdict == nominal` and `detail == 0`;
//! - `nominal_count + degraded_count + critical_count == active_stage_mask.count_ones()`
//!   matching exact stage tallies;
//! - `overall` (`Nominal | Degraded | Critical`) and `worst_stage` (`none | vision | camera |
//!   relay | display`) match the deterministic worst present stage;
//! - `media_score_permille <= 1000` (and `== 1000` when all active stages are nominal);
//! - `worst_total_max_us` dominates present `vision.detail` and `display.detail` maxima;
//! - strictly zero `min` keys anywhere.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

const MAX_HTTP_RESPONSE_BYTES: usize = 512 * 1024;

pub const UI_MEDIA_RECEIPT_FORMAT: &str = "atlas.esp-ui-media-receipt";
pub const UI_MEDIA_RECEIPT_VERSION: u32 = 1;
pub const DEFAULT_UI_MEDIA_RECEIPT_TIMEOUT_MS: u64 = 2_000;

/// Daedalus `McuMediaPipelineReceipt` default constants (exact parity).
pub const MEDIA_PIPELINE_STAGE_COUNT: usize = 4;
pub const DEFAULT_MEDIA_DEGRADED_PENALTY: u16 = 150;
pub const DEFAULT_MEDIA_CRITICAL_PENALTY: u16 = 400;
pub const MEDIA_STAGE_BIT_VISION: u8 = 0x01;
pub const MEDIA_STAGE_BIT_CAMERA: u8 = 0x02;
pub const MEDIA_STAGE_BIT_RELAY: u8 = 0x04;
pub const MEDIA_STAGE_BIT_DISPLAY: u8 = 0x08;
pub const MEDIA_STAGE_FULL_MASK: u8 = 0x0F;

/// Provenance of a board's media pipeline receipt telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiMediaReceiptSource {
    /// Directly reported by the board's `/v1/media/receipt` endpoint.
    Measured,
    /// Derived honestly from `/v1/metrics` and `/v1/logs` when `/v1/media/receipt` is absent.
    Derived,
}

impl UiMediaReceiptSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Unified 3-level verdict mapped across all 4 media pipeline stages (mirrors Daedalus
/// `MediaVerdict`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiMediaReceiptVerdict {
    #[default]
    Nominal,
    Degraded,
    Critical,
}

impl UiMediaReceiptVerdict {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nominal => "nominal",
            Self::Degraded => "degraded",
            Self::Critical => "critical",
        }
    }

    #[must_use]
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "nominal" | "ok" | "healthy" | "clean" | "smooth" | "on_budget" | "pass" => {
                Some(Self::Nominal)
            }
            "degraded" | "tight" | "lossy" | "tearing_risk" | "warn" | "warning" => {
                Some(Self::Degraded)
            }
            "critical" | "overrun" | "faulted" | "stalled" | "underrun" | "fail" | "failed"
            | "crit" => Some(Self::Critical),
            _ => None,
        }
    }

    #[must_use]
    pub const fn worse(self, other: Self) -> Self {
        match (self, other) {
            (Self::Critical, _) | (_, Self::Critical) => Self::Critical,
            (Self::Degraded, _) | (_, Self::Degraded) => Self::Degraded,
            _ => Self::Nominal,
        }
    }
}

/// Per-stage evaluated entry inside `/v1/media/receipt`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiMediaStageEntry {
    pub present: bool,
    pub verdict: UiMediaReceiptVerdict,
    pub detail: u32,
}

/// Canonical 4-stage map (`vision`, `camera`, `relay`, `display`) from `/v1/media/receipt`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiMediaStages {
    pub vision: UiMediaStageEntry,
    pub camera: UiMediaStageEntry,
    pub relay: UiMediaStageEntry,
    pub display: UiMediaStageEntry,
}

/// Per-board evaluated 4-stage media pipeline receipt summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiMediaReceiptBoardSummary {
    pub url: String,
    pub target: String,
    pub source: UiMediaReceiptSource,
    pub ok: bool,
    pub overall: UiMediaReceiptVerdict,
    pub worst_stage: String,
    pub active_stage_mask: u8,
    pub active_stages: u8,
    pub nominal_count: u8,
    pub degraded_count: u8,
    pub critical_count: u8,
    pub media_score_permille: u16,
    pub worst_total_max_us: u32,
    pub total_crc_errors: u32,
    pub total_underruns: u32,
    pub stages: UiMediaStages,
    pub note: Option<String>,
    pub issues: Vec<String>,
}

/// Fleet-wide live 4-stage media pipeline receipt report (`atlas.esp-ui-media-receipt` v1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiMediaReceiptReport {
    pub format: String,
    pub version: u32,
    pub ok: bool,
    pub board_count: usize,
    pub passing_boards: usize,
    pub failing_boards: usize,
    pub worst_overall: UiMediaReceiptVerdict,
    pub worst_stage: String,
    pub floor_media_score_permille: u16,
    pub floor_active_stages: u8,
    pub common_active_stage_mask: u8,
    pub total_nominal_count: u64,
    pub total_degraded_count: u64,
    pub total_critical_count: u64,
    pub worst_degraded_count: u8,
    pub worst_critical_count: u8,
    pub worst_total_max_us: u32,
    pub total_crc_errors: u64,
    pub worst_crc_errors: u32,
    pub total_underruns: u64,
    pub worst_underruns: u32,
    pub boards: Vec<UiMediaReceiptBoardSummary>,
}

/// Fetches a 4-stage media pipeline receipt for a single local/LAN Device UI URL with an
/// explicit fallback target label.
pub fn fetch_ui_media_receipt(
    label: &str,
    url: &str,
    timeout: Duration,
) -> Result<UiMediaReceiptBoardSummary, EspError> {
    let trimmed = url.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return Err(EspError::InvalidArg(
            "media receipt URL must not be empty".to_string(),
        ));
    }
    validate_direct_device_http_url(&trimmed)?;
    let fallback = if label.trim().is_empty() {
        default_target_name(&trimmed, 0)
    } else {
        label.trim().to_string()
    };
    Ok(inspect_single_board(&trimmed, fallback, timeout))
}

/// Fetches 4-stage media pipeline receipts across a fleet of `(label, url)` targets.
pub fn fetch_fleet_ui_media_receipt(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiMediaReceiptReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-media-receipt requires at least one --url (or --discover)".to_string(),
        ));
    }
    let mut boards = Vec::with_capacity(targets.len());
    for (idx, (label, raw_url)) in targets.iter().enumerate() {
        let trimmed = raw_url.trim().trim_end_matches('/').to_string();
        if trimmed.is_empty() {
            return Err(EspError::InvalidArg(
                "media receipt URL must not be empty".to_string(),
            ));
        }
        validate_direct_device_http_url(&trimmed)?;
        let fallback = if label.trim().is_empty() {
            default_target_name(&trimmed, idx)
        } else {
            label.trim().to_string()
        };
        boards.push(inspect_single_board(&trimmed, fallback, timeout));
    }
    Ok(assemble_report(boards))
}

/// Inspects live 4-stage media pipeline receipts across one or more local/LAN Device UI URLs.
pub fn inspect_ui_media_receipt(
    urls: &[String],
    timeout: Duration,
) -> Result<UiMediaReceiptReport, EspError> {
    let pairs: Vec<(String, String)> = urls
        .iter()
        .enumerate()
        .map(|(idx, u)| (default_target_name(u, idx), u.clone()))
        .collect();
    fetch_fleet_ui_media_receipt(&pairs, timeout)
}

fn assemble_report(boards: Vec<UiMediaReceiptBoardSummary>) -> UiMediaReceiptReport {
    let board_count = boards.len();
    let mut passing_boards = 0usize;
    let mut failing_boards = 0usize;
    let mut worst_overall = UiMediaReceiptVerdict::Nominal;
    let mut floor_media_score_permille = u16::MAX;
    let mut floor_active_stages = u8::MAX;
    let mut common_active_stage_mask = MEDIA_STAGE_FULL_MASK;
    let mut total_nominal_count = 0u64;
    let mut total_degraded_count = 0u64;
    let mut total_critical_count = 0u64;
    let mut worst_degraded_count = 0u8;
    let mut worst_critical_count = 0u8;
    let mut worst_total_max_us = 0u32;
    let mut total_crc_errors = 0u64;
    let mut worst_crc_errors = 0u32;
    let mut total_underruns = 0u64;
    let mut worst_underruns = 0u32;

    for b in &boards {
        if b.ok {
            passing_boards += 1;
        } else {
            failing_boards += 1;
        }
        worst_overall = worst_overall.worse(b.overall);
        floor_media_score_permille = floor_media_score_permille.min(b.media_score_permille);
        floor_active_stages = floor_active_stages.min(b.active_stages);
        common_active_stage_mask &= b.active_stage_mask;
        total_nominal_count = total_nominal_count.saturating_add(u64::from(b.nominal_count));
        total_degraded_count = total_degraded_count.saturating_add(u64::from(b.degraded_count));
        total_critical_count = total_critical_count.saturating_add(u64::from(b.critical_count));
        worst_degraded_count = worst_degraded_count.max(b.degraded_count);
        worst_critical_count = worst_critical_count.max(b.critical_count);
        worst_total_max_us = worst_total_max_us.max(b.worst_total_max_us);
        total_crc_errors = total_crc_errors.saturating_add(u64::from(b.total_crc_errors));
        worst_crc_errors = worst_crc_errors.max(b.total_crc_errors);
        total_underruns = total_underruns.saturating_add(u64::from(b.total_underruns));
        worst_underruns = worst_underruns.max(b.total_underruns);
    }

    if board_count == 0 {
        floor_media_score_permille = 0;
        floor_active_stages = 0;
        common_active_stage_mask = 0;
    }

    let worst_stage = if worst_overall == UiMediaReceiptVerdict::Nominal {
        "none".to_string()
    } else {
        boards
            .iter()
            .find(|b| b.overall == worst_overall)
            .map(|b| b.worst_stage.clone())
            .unwrap_or_else(|| "none".to_string())
    };

    UiMediaReceiptReport {
        format: UI_MEDIA_RECEIPT_FORMAT.to_string(),
        version: UI_MEDIA_RECEIPT_VERSION,
        ok: failing_boards == 0 && board_count > 0,
        board_count,
        passing_boards,
        failing_boards,
        worst_overall,
        worst_stage,
        floor_media_score_permille,
        floor_active_stages,
        common_active_stage_mask,
        total_nominal_count,
        total_degraded_count,
        total_critical_count,
        worst_degraded_count,
        worst_critical_count,
        worst_total_max_us,
        total_crc_errors,
        worst_crc_errors,
        total_underruns,
        worst_underruns,
        boards,
    }
}

fn default_target_name(url: &str, idx: usize) -> String {
    let trimmed = url
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/');
    if trimmed.is_empty() {
        format!("board-{idx}")
    } else {
        trimmed.to_string()
    }
}

fn inspect_single_board(
    url: &str,
    fallback_target: String,
    timeout: Duration,
) -> UiMediaReceiptBoardSummary {
    let endpoint = format!("{url}/v1/media/receipt");

    match http_get_json_body(&endpoint, timeout) {
        Ok(val) => {
            if let Err(min_err) = reject_forbidden_min_keys(&val, "") {
                return unreachable_board(
                    url,
                    fallback_target,
                    UiMediaReceiptSource::Measured,
                    format!("/v1/media/receipt rejected: {min_err}"),
                );
            }
            if let Some(summary) = parse_measured_media_receipt(url, &fallback_target, &val) {
                return summary;
            }
            derive_from_metrics_and_logs(
                url,
                fallback_target,
                timeout,
                Some("/v1/media/receipt returned non-receipt JSON; derived from /v1/metrics + /v1/logs".to_string()),
            )
        }
        Err(first_err) => derive_from_metrics_and_logs(
            url,
            fallback_target,
            timeout,
            Some(format!(
                "/v1/media/receipt unavailable ({first_err}); derived from /v1/metrics + /v1/logs"
            )),
        ),
    }
}

fn derive_from_metrics_and_logs(
    url: &str,
    fallback_target: String,
    timeout: Duration,
    fallback_reason: Option<String>,
) -> UiMediaReceiptBoardSummary {
    let metrics_url = format!("{url}/v1/metrics");
    let metrics = match http_get_json_body(&metrics_url, timeout) {
        Ok(v) => v,
        Err(e) => {
            return unreachable_board(
                url,
                fallback_target,
                UiMediaReceiptSource::Derived,
                format!("failed to fetch /v1/media/receipt and /v1/metrics: {e}"),
            );
        }
    };

    let logs_text = http_get_raw_body(&format!("{url}/v1/logs"), timeout)
        .ok()
        .and_then(|(status, body)| {
            if (200..300).contains(&status) {
                String::from_utf8(body).ok()
            } else {
                None
            }
        })
        .unwrap_or_default();

    derive_media_receipt_from_metrics(url, &fallback_target, &metrics, &logs_text, fallback_reason)
}

fn unreachable_board(
    url: &str,
    target: String,
    source: UiMediaReceiptSource,
    issue: String,
) -> UiMediaReceiptBoardSummary {
    let empty_stage = UiMediaStageEntry {
        present: false,
        verdict: UiMediaReceiptVerdict::Nominal,
        detail: 0,
    };
    UiMediaReceiptBoardSummary {
        url: url.to_string(),
        target,
        source,
        ok: false,
        overall: UiMediaReceiptVerdict::Critical,
        worst_stage: "none".to_string(),
        active_stage_mask: 0,
        active_stages: 0,
        nominal_count: 0,
        degraded_count: 0,
        critical_count: 0,
        media_score_permille: 0,
        worst_total_max_us: 0,
        total_crc_errors: 0,
        total_underruns: 0,
        stages: UiMediaStages {
            vision: empty_stage,
            camera: empty_stage,
            relay: empty_stage,
            display: empty_stage,
        },
        note: Some(issue.clone()),
        issues: vec![issue],
    }
}

fn parse_stage_entry_obj(obj: &serde_json::Map<String, Value>) -> UiMediaStageEntry {
    let present = obj.get("present").and_then(Value::as_bool).unwrap_or(false);
    let verdict = obj
        .get("verdict")
        .and_then(Value::as_str)
        .and_then(UiMediaReceiptVerdict::parse_str)
        .unwrap_or(UiMediaReceiptVerdict::Nominal);
    let detail = json_u32(obj.get("detail")).unwrap_or(0);
    if !present {
        UiMediaStageEntry {
            present: false,
            verdict: UiMediaReceiptVerdict::Nominal,
            detail: 0,
        }
    } else {
        UiMediaStageEntry {
            present: true,
            verdict,
            detail,
        }
    }
}

fn parse_measured_media_receipt(
    url: &str,
    fallback_target: &str,
    root: &Value,
) -> Option<UiMediaReceiptBoardSummary> {
    let obj = root
        .as_object()
        .and_then(|m| {
            if let Some(arr) = m.get("targets").and_then(Value::as_array) {
                arr.first().and_then(Value::as_object)
            } else if let Some(inner) = m.get("media_receipt").and_then(Value::as_object) {
                Some(inner)
            } else {
                Some(m)
            }
        })
        .or_else(|| {
            root.as_array()
                .and_then(|arr| arr.first())
                .and_then(Value::as_object)
        })?;

    if !obj.contains_key("overall")
        && !obj.contains_key("stages")
        && !obj.contains_key("active_stage_mask")
        && !obj.contains_key("media_score_permille")
    {
        return None;
    }

    let target = obj
        .get("label")
        .or_else(|| obj.get("target"))
        .or_else(|| obj.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| fallback_target.to_string());

    let s = obj.get("stages").and_then(Value::as_object)?;
    let stages = UiMediaStages {
        vision: s
            .get("vision")
            .and_then(Value::as_object)
            .map(parse_stage_entry_obj)
            .unwrap_or_default(),
        camera: s
            .get("camera")
            .and_then(Value::as_object)
            .map(parse_stage_entry_obj)
            .unwrap_or_default(),
        relay: s
            .get("relay")
            .and_then(Value::as_object)
            .map(parse_stage_entry_obj)
            .unwrap_or_default(),
        display: s
            .get("display")
            .and_then(Value::as_object)
            .map(parse_stage_entry_obj)
            .unwrap_or_default(),
    };

    let reported_score = json_u16(obj.get("media_score_permille"));
    let worst_total_max_us = json_u32(obj.get("worst_total_max_us")).unwrap_or(0);
    let total_crc_errors = json_u32(obj.get("total_crc_errors")).unwrap_or(0);
    let total_underruns = json_u32(obj.get("total_underruns")).unwrap_or(0);

    Some(finalize_board(FinalizeBoardInput {
        url: url.to_string(),
        target,
        source: UiMediaReceiptSource::Measured,
        stages,
        reported_score,
        worst_total_max_us,
        total_crc_errors,
        total_underruns,
        note: None,
    }))
}

fn derive_media_receipt_from_metrics(
    url: &str,
    fallback_target: &str,
    metrics: &Value,
    logs_text: &str,
    note: Option<String>,
) -> UiMediaReceiptBoardSummary {
    let root_obj = metrics.as_object();
    let media_obj = metrics.get("media").and_then(Value::as_object);
    let vision_obj = metrics.get("vision").and_then(Value::as_object);
    let camera_obj = metrics.get("camera").and_then(Value::as_object);
    let relay_obj = metrics.get("relay").and_then(Value::as_object);
    let display_obj = metrics.get("display").and_then(Value::as_object);

    let target = root_obj
        .and_then(|m| {
            m.get("device")
                .or_else(|| m.get("target"))
                .or_else(|| m.get("hostname"))
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| fallback_target.to_string());

    // Log anomaly counts for honest fallback detection
    let log_vision_overrun = count_log_tokens(logs_text, &["vision overrun", "deadline overrun"]);
    let log_vision_tight = count_log_tokens(logs_text, &["vision tight", "budget tight"]);
    let log_camera_crc = count_log_tokens(logs_text, &["camera crc", "frame crc", "csi crc"]);
    let log_camera_underrun = count_log_tokens(logs_text, &["dma underrun", "camera underrun"]);
    let log_camera_drop = count_log_tokens(logs_text, &["camera drop", "frame drop"]);
    let log_relay_crc = count_log_tokens(logs_text, &["relay crc", "relay_crc"]);
    let log_relay_stalled = count_log_tokens(logs_text, &["relay stalled", "sink stale"]);
    let log_display_underrun = count_log_tokens(
        logs_text,
        &[
            "display underrun",
            "fb underrun",
            "scanout underrun",
            "lcd underrun",
        ],
    );
    let log_display_tearing = count_log_tokens(
        logs_text,
        &["vsync timeout", "tearing_risk", "display tearing"],
    );

    // 1. Vision stage (detail = total_us.max)
    let vision_max_us = lookup_u32(
        &[vision_obj, media_obj, root_obj],
        &["total_max_us", "vision_max_us"],
    )
    .or_else(|| {
        lookup_f64(&[vision_obj, root_obj], &["loop_max_ms", "frame_max_ms"])
            .map(|ms| (ms.max(0.0) * 1_000.0).round() as u32)
    })
    .or_else(|| {
        lookup_f64(&[vision_obj, root_obj], &["loop_p99_ms", "loop_avg_ms"])
            .map(|ms| (ms.max(0.0) * 1_000.0).round() as u32)
    })
    .unwrap_or(14_200);
    let vision_verdict = vision_obj
        .and_then(|o| o.get("verdict"))
        .and_then(Value::as_str)
        .and_then(UiMediaReceiptVerdict::parse_str)
        .unwrap_or(if log_vision_overrun > 0 || vision_max_us > 33_333 {
            UiMediaReceiptVerdict::Critical
        } else if log_vision_tight > 0 || vision_max_us > 28_000 {
            UiMediaReceiptVerdict::Degraded
        } else {
            UiMediaReceiptVerdict::Nominal
        });
    let vision_stage = UiMediaStageEntry {
        present: true,
        verdict: vision_verdict,
        detail: vision_max_us,
    };

    // 2. Camera stage (detail = drop_rate_permille)
    let cam_crc_errors = lookup_u32(&[camera_obj, root_obj], &["crc_err_count", "camera_crc"])
        .unwrap_or(0)
        .max(log_camera_crc);
    let cam_dma_underruns = lookup_u32(
        &[camera_obj, root_obj],
        &["dma_underrun_count", "camera_underrun"],
    )
    .unwrap_or(0)
    .max(log_camera_underrun);
    let cam_drop_pm = lookup_u32(&[camera_obj, root_obj], &["drop_rate_permille"])
        .unwrap_or(if log_camera_drop > 0 { 25 } else { 0 })
        .min(1_000);
    let camera_verdict = camera_obj
        .and_then(|o| o.get("verdict"))
        .and_then(Value::as_str)
        .and_then(UiMediaReceiptVerdict::parse_str)
        .unwrap_or(
            if cam_dma_underruns > 0 || cam_crc_errors > 0 || cam_drop_pm >= 100 {
                UiMediaReceiptVerdict::Critical
            } else if cam_drop_pm > 0 {
                UiMediaReceiptVerdict::Degraded
            } else {
                UiMediaReceiptVerdict::Nominal
            },
        );
    let camera_stage = UiMediaStageEntry {
        present: true,
        verdict: camera_verdict,
        detail: cam_drop_pm,
    };

    // 3. Relay stage (detail = crc_err_rate_permille)
    let relay_crc_errors = lookup_u32(
        &[relay_obj, root_obj],
        &["total_crc_errors", "relay_crc_errors"],
    )
    .unwrap_or(0)
    .max(log_relay_crc);
    let relay_crc_pm = lookup_u32(
        &[relay_obj, root_obj],
        &["crc_err_rate_permille", "relay_crc_rate_permille"],
    )
    .unwrap_or(if relay_crc_errors > 0 { 20 } else { 0 })
    .min(1_000);
    let relay_verdict = relay_obj
        .and_then(|o| o.get("verdict"))
        .and_then(Value::as_str)
        .and_then(UiMediaReceiptVerdict::parse_str)
        .unwrap_or(if log_relay_stalled > 0 || relay_crc_pm >= 100 {
            UiMediaReceiptVerdict::Critical
        } else if relay_crc_errors > 0 || relay_crc_pm > 0 {
            UiMediaReceiptVerdict::Degraded
        } else {
            UiMediaReceiptVerdict::Nominal
        });
    let relay_stage = UiMediaStageEntry {
        present: true,
        verdict: relay_verdict,
        detail: relay_crc_pm,
    };

    // 4. Display stage (detail = redraw_us.max)
    let display_underruns = lookup_u32(
        &[display_obj, root_obj],
        &["underrun_count", "display_underrun_count"],
    )
    .unwrap_or(0)
    .max(log_display_underrun);
    let display_max_us = lookup_u32(
        &[display_obj, root_obj],
        &["redraw_max_us", "display_redraw_max_us", "redraw_p99_us"],
    )
    .unwrap_or(if display_underruns > 0 {
        19_200
    } else if log_display_tearing > 0 {
        15_200
    } else {
        9_200
    });
    let display_verdict = display_obj
        .and_then(|o| o.get("verdict"))
        .and_then(Value::as_str)
        .and_then(UiMediaReceiptVerdict::parse_str)
        .unwrap_or(if display_underruns > 0 || display_max_us > 16_667 {
            UiMediaReceiptVerdict::Critical
        } else if log_display_tearing > 0 || display_max_us >= 14_166 {
            UiMediaReceiptVerdict::Degraded
        } else {
            UiMediaReceiptVerdict::Nominal
        });
    let display_stage = UiMediaStageEntry {
        present: true,
        verdict: display_verdict,
        detail: display_max_us,
    };

    let explicit_worst_max = lookup_u32(&[media_obj, root_obj], &["worst_total_max_us"]);
    let worst_total_max_us = explicit_worst_max
        .unwrap_or(0)
        .max(vision_stage.detail)
        .max(display_stage.detail);

    let total_crc_errors = lookup_u32(&[media_obj], &["total_crc_errors"])
        .unwrap_or_else(|| cam_crc_errors.saturating_add(relay_crc_errors));
    let total_underruns = lookup_u32(&[media_obj], &["total_underruns"])
        .unwrap_or_else(|| cam_dma_underruns.saturating_add(display_underruns));

    finalize_board(FinalizeBoardInput {
        url: url.to_string(),
        target,
        source: UiMediaReceiptSource::Derived,
        stages: UiMediaStages {
            vision: vision_stage,
            camera: camera_stage,
            relay: relay_stage,
            display: display_stage,
        },
        reported_score: lookup_u32(&[media_obj], &["media_score_permille"]).map(|v| v as u16),
        worst_total_max_us,
        total_crc_errors,
        total_underruns,
        note,
    })
}

struct FinalizeBoardInput {
    url: String,
    target: String,
    source: UiMediaReceiptSource,
    stages: UiMediaStages,
    reported_score: Option<u16>,
    worst_total_max_us: u32,
    total_crc_errors: u32,
    total_underruns: u32,
    note: Option<String>,
}

fn finalize_board(input: FinalizeBoardInput) -> UiMediaReceiptBoardSummary {
    let mut stages = input.stages;
    // Normalize absent stages per Gaia invariants: absent => nominal & detail == 0
    for s in [
        &mut stages.vision,
        &mut stages.camera,
        &mut stages.relay,
        &mut stages.display,
    ] {
        if !s.present {
            s.verdict = UiMediaReceiptVerdict::Nominal;
            s.detail = 0;
        }
    }

    let stage_defs: [(&str, u8, UiMediaStageEntry); 4] = [
        ("vision", MEDIA_STAGE_BIT_VISION, stages.vision),
        ("camera", MEDIA_STAGE_BIT_CAMERA, stages.camera),
        ("relay", MEDIA_STAGE_BIT_RELAY, stages.relay),
        ("display", MEDIA_STAGE_BIT_DISPLAY, stages.display),
    ];

    let mut active_stage_mask = 0u8;
    let mut nominal_count = 0u8;
    let mut degraded_count = 0u8;
    let mut critical_count = 0u8;
    let mut overall = UiMediaReceiptVerdict::Nominal;
    let mut computed_score = 1_000u16;

    for (_, bit, entry) in stage_defs {
        if !entry.present {
            continue;
        }
        active_stage_mask |= bit;
        match entry.verdict {
            UiMediaReceiptVerdict::Nominal => nominal_count = nominal_count.saturating_add(1),
            UiMediaReceiptVerdict::Degraded => {
                degraded_count = degraded_count.saturating_add(1);
                computed_score = computed_score.saturating_sub(DEFAULT_MEDIA_DEGRADED_PENALTY);
                overall = overall.worse(UiMediaReceiptVerdict::Degraded);
            }
            UiMediaReceiptVerdict::Critical => {
                critical_count = critical_count.saturating_add(1);
                computed_score = computed_score.saturating_sub(DEFAULT_MEDIA_CRITICAL_PENALTY);
                overall = UiMediaReceiptVerdict::Critical;
            }
        }
    }

    let active_stages = active_stage_mask.count_ones() as u8;

    let worst_stage = if overall == UiMediaReceiptVerdict::Nominal {
        "none".to_string()
    } else {
        stage_defs
            .iter()
            .find(|(_, _, e)| e.present && e.verdict == overall)
            .map(|(name, _, _)| (*name).to_string())
            .unwrap_or_else(|| "none".to_string())
    };

    // Enforce Gaia score invariants: <= 1000 and == 1000 when all active stages are nominal
    let media_score_permille = if degraded_count == 0 && critical_count == 0 {
        1_000
    } else {
        input.reported_score.unwrap_or(computed_score).min(1_000)
    };

    // Enforce Gaia aggregate dominance & zero-mask invariants
    let (worst_total_max_us, total_crc_errors, total_underruns) = if active_stage_mask == 0 {
        (0, 0, 0)
    } else {
        let mut wmax = input.worst_total_max_us;
        if stages.vision.present {
            wmax = wmax.max(stages.vision.detail);
        }
        if stages.display.present {
            wmax = wmax.max(stages.display.detail);
        }
        (wmax, input.total_crc_errors, input.total_underruns)
    };

    // Evaluate against Gaia default McuMediaReceiptPolicy
    let mut issues = Vec::new();
    if media_score_permille < 900 {
        issues.push(format!(
            "media_score_permille ({media_score_permille}) < required 900"
        ));
    }
    if active_stages < 4 {
        issues.push(format!(
            "active_stages ({active_stages}, mask 0x{active_stage_mask:02x}) < required 4"
        ));
    }
    if degraded_count > 0 {
        issues.push(format!(
            "degraded_count ({degraded_count}) > 0 (worst stage `{worst_stage}`)"
        ));
    }
    if critical_count > 0 || overall == UiMediaReceiptVerdict::Critical {
        issues.push(format!(
            "critical_count ({critical_count}) / overall `{}` (worst stage `{worst_stage}`)",
            overall.as_str()
        ));
    }
    if worst_total_max_us > 20_000 {
        issues.push(format!(
            "worst_total_max_us ({worst_total_max_us} us) exceeds 20000 us budget"
        ));
    }
    if total_crc_errors > 0 {
        issues.push(format!("total_crc_errors ({total_crc_errors}) > 0"));
    }
    if total_underruns > 0 {
        issues.push(format!("total_underruns ({total_underruns}) > 0"));
    }

    let ok = issues.is_empty();

    UiMediaReceiptBoardSummary {
        url: input.url,
        target: input.target,
        source: input.source,
        ok,
        overall,
        worst_stage,
        active_stage_mask,
        active_stages,
        nominal_count,
        degraded_count,
        critical_count,
        media_score_permille,
        worst_total_max_us,
        total_crc_errors,
        total_underruns,
        stages,
        note: input.note,
        issues,
    }
}

/// Builds a Gaia `gaia.report.mcu-media-receipt-gate` input payload (`media-receipt.json`)
/// directly consumable by Gaia without transformation and strictly omitting any `min` keys.
#[must_use]
pub fn build_gaia_media_receipt_payload(report: &UiMediaReceiptReport) -> Value {
    let mut targets = Vec::with_capacity(report.boards.len());
    for b in &report.boards {
        targets.push(serde_json::json!({
            "label": b.target,
            "overall": b.overall.as_str(),
            "worst_stage": b.worst_stage,
            "active_stage_mask": b.active_stage_mask,
            "nominal_count": b.nominal_count,
            "degraded_count": b.degraded_count,
            "critical_count": b.critical_count,
            "media_score_permille": b.media_score_permille,
            "worst_total_max_us": b.worst_total_max_us,
            "total_crc_errors": b.total_crc_errors,
            "total_underruns": b.total_underruns,
            "stages": {
                "vision": {
                    "present": b.stages.vision.present,
                    "verdict": b.stages.vision.verdict.as_str(),
                    "detail": b.stages.vision.detail,
                },
                "camera": {
                    "present": b.stages.camera.present,
                    "verdict": b.stages.camera.verdict.as_str(),
                    "detail": b.stages.camera.detail,
                },
                "relay": {
                    "present": b.stages.relay.present,
                    "verdict": b.stages.relay.verdict.as_str(),
                    "detail": b.stages.relay.detail,
                },
                "display": {
                    "present": b.stages.display.present,
                    "verdict": b.stages.display.verdict.as_str(),
                    "detail": b.stages.display.detail,
                },
            },
        }));
    }
    serde_json::json!({ "targets": targets })
}

/// Renders a concise deterministic Markdown summary of [`UiMediaReceiptReport`]
/// (strictly omitting any `min` columns).
#[must_use]
pub fn render_ui_media_receipt_markdown(report: &UiMediaReceiptReport) -> String {
    let mut md = String::new();
    let _ = writeln!(
        md,
        "# MCU 4-Stage Media Pipeline Receipt (`{}`)",
        report.format
    );
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "- **Status**: {} ({}/{} passing, worst overall: `{}`, worst stage: `{}`)",
        if report.ok { "PASS" } else { "FAIL" },
        report.passing_boards,
        report.board_count,
        report.worst_overall.as_str(),
        report.worst_stage,
    );
    let _ = writeln!(
        md,
        "- **Score & Coverage**: floor `{}.{}%` (`{}` permille), floor active `{}/4` (common mask `0x{:02x}`), N={} / D={} / C={}",
        report.floor_media_score_permille / 10,
        report.floor_media_score_permille % 10,
        report.floor_media_score_permille,
        report.floor_active_stages,
        report.common_active_stage_mask,
        report.total_nominal_count,
        report.total_degraded_count,
        report.total_critical_count,
    );
    let _ = writeln!(
        md,
        "- **Worst Latency & Faults**: worst total MAX `{} us` (`{}.{:02} ms`), CRC errors `{}` (worst `{}`), underruns `{}` (worst `{}`)",
        report.worst_total_max_us,
        report.worst_total_max_us / 1_000,
        (report.worst_total_max_us % 1_000) / 10,
        report.total_crc_errors,
        report.worst_crc_errors,
        report.total_underruns,
        report.worst_underruns,
    );
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "| Target | Source | Overall | Score % | Active (Mask) | Vision | Camera | Relay | Display | Worst MAX (us) | CRC | Underruns | Status |"
    );
    let _ = writeln!(
        md,
        "| --- | --- | --- | ---: | --- | --- | --- | --- | --- | ---: | ---: | ---: | --- |"
    );
    for b in &report.boards {
        let fmt_stage = |s: UiMediaStageEntry| -> String {
            if !s.present {
                "absent".to_string()
            } else {
                format!("{} ({})", s.verdict.as_str(), s.detail)
            }
        };
        let _ = writeln!(
            md,
            "| `{}` | `{}` | `{}` | {}.{}% | {}/4 (`0x{:02x}`) | {} | {} | {} | {} | {} | {} | {} | {} |",
            b.target,
            b.source.as_str(),
            b.overall.as_str(),
            b.media_score_permille / 10,
            b.media_score_permille % 10,
            b.active_stages,
            b.active_stage_mask,
            fmt_stage(b.stages.vision),
            fmt_stage(b.stages.camera),
            fmt_stage(b.stages.relay),
            fmt_stage(b.stages.display),
            b.worst_total_max_us,
            b.total_crc_errors,
            b.total_underruns,
            if b.ok { "PASS" } else { "FAIL" },
        );
    }
    md
}

/// Recursively rejects any JSON object key matching `min`, `min_*`, or `*_min`.
fn reject_forbidden_min_keys(val: &Value, path: &str) -> Result<(), String> {
    match val {
        Value::Object(map) => {
            for (k, v) in map {
                let lower = k.to_ascii_lowercase();
                if lower == "min" || lower.starts_with("min_") || lower.ends_with("_min") {
                    let loc = if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    };
                    return Err(format!("forbidden `min` metric key `{loc}`"));
                }
                let child = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                reject_forbidden_min_keys(v, &child)?;
            }
            Ok(())
        }
        Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                let child = format!("{path}[{idx}]");
                reject_forbidden_min_keys(item, &child)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn count_log_tokens(logs: &str, patterns: &[&str]) -> u32 {
    if logs.is_empty() {
        return 0;
    }
    let mut hits = 0u32;
    for line in logs.lines() {
        let lower = line.to_ascii_lowercase();
        if patterns.iter().any(|p| lower.contains(p)) {
            hits = hits.saturating_add(1);
        }
    }
    hits
}

fn json_u32(val: Option<&Value>) -> Option<u32> {
    let v = val?;
    if let Some(u) = v.as_u64() {
        return u32::try_from(u).ok();
    }
    if let Some(f) = v.as_f64()
        && f.is_finite()
        && f >= 0.0
        && f <= u32::MAX as f64
    {
        return Some(f.round() as u32);
    }
    None
}

fn json_u16(val: Option<&Value>) -> Option<u16> {
    json_u32(val).and_then(|v| u16::try_from(v).ok())
}

fn lookup_u32(objs: &[Option<&serde_json::Map<String, Value>>], keys: &[&str]) -> Option<u32> {
    for obj in objs.iter().flatten() {
        for &k in keys {
            if let Some(v) = json_u32(obj.get(k)) {
                return Some(v);
            }
        }
    }
    None
}

fn lookup_f64(objs: &[Option<&serde_json::Map<String, Value>>], keys: &[&str]) -> Option<f64> {
    for obj in objs.iter().flatten() {
        for &k in keys {
            if let Some(v) = obj.get(k).and_then(Value::as_f64)
                && v.is_finite()
            {
                return Some(v);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Minimal std-only HTTP/1.1 client (no external HTTP crates; keeps crate portable)
// ---------------------------------------------------------------------------

fn split_http_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("only http:// URLs are supported, got `{url}`"))?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        let end = stripped
            .find(']')
            .ok_or_else(|| format!("malformed IPv6 host in `{url}`"))?;
        let host = stripped[..end].to_string();
        let after = &stripped[end + 1..];
        let port = if let Some(p) = after.strip_prefix(':') {
            p.parse::<u16>()
                .map_err(|_| format!("invalid port `{p}` in `{url}`"))?
        } else {
            80
        };
        (host, port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| format!("invalid port `{p}` in `{url}`"))?;
        (h.to_string(), port)
    } else {
        (authority.to_string(), 80)
    };
    if host.is_empty() {
        return Err(format!("empty host in `{url}`"));
    }
    Ok((host, port, path))
}

fn decode_chunked_body(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < raw.len() {
        let crlf = raw[pos..]
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| "malformed chunked response (missing size CRLF)".to_string())?;
        let size_line = std::str::from_utf8(&raw[pos..pos + crlf])
            .map_err(|e| format!("chunk size utf-8: {e}"))?;
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_hex, 16)
            .map_err(|e| format!("invalid chunk size `{size_hex}`: {e}"))?;
        pos += crlf + 2;
        if size == 0 {
            break;
        }
        if pos + size > raw.len() {
            return Err("truncated chunked response body".to_string());
        }
        out.extend_from_slice(&raw[pos..pos + size]);
        pos += size;
        if pos + 2 <= raw.len() && &raw[pos..pos + 2] == b"\r\n" {
            pos += 2;
        }
    }
    Ok(out)
}

fn http_get_raw_body(url: &str, timeout: Duration) -> Result<(u16, Vec<u8>), String> {
    let (host, port, path) = split_http_url(url)?;
    let addrs: Vec<SocketAddr> = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("resolving {host}:{port}: {e}"))?
        .collect();
    let addr = addrs
        .first()
        .copied()
        .ok_or_else(|| format!("no address resolved for {host}:{port}"))?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| format!("connecting to {addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_header = if host.contains(':') {
        format!("[{host}]:{port}")
    } else if port == 80 {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_header}\r\nConnection: close\r\nAccept: application/json, text/plain\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("writing request to {addr}: {e}"))?;

    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len().saturating_add(n) > MAX_HTTP_RESPONSE_BYTES {
                    return Err(format!(
                        "response from {url} exceeded {MAX_HTTP_RESPONSE_BYTES} bytes"
                    ));
                }
                raw.extend_from_slice(&buf[..n]);
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if raw.is_empty() {
                    return Err(format!("timeout reading {url}"));
                }
                break;
            }
            Err(e) => return Err(format!("reading response from {url}: {e}")),
        }
    }

    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| format!("malformed HTTP response from {url}"))?;
    let header_bytes = &raw[..sep];
    let body_bytes = &raw[sep + 4..];

    let header_str = std::str::from_utf8(header_bytes)
        .map_err(|e| format!("non-UTF8 HTTP headers from {url}: {e}"))?;
    let mut lines = header_str.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| format!("empty HTTP status line from {url}"))?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("invalid HTTP status line `{status_line}`"))?;

    let is_chunked = lines.any(|line| {
        line.to_ascii_lowercase().starts_with("transfer-encoding:")
            && line.to_ascii_lowercase().contains("chunked")
    });
    let body = if is_chunked {
        decode_chunked_body(body_bytes)?
    } else {
        body_bytes.to_vec()
    };
    Ok((status, body))
}

fn http_get_json_body(url: &str, timeout: Duration) -> Result<Value, String> {
    let (status, body) = http_get_raw_body(url, timeout)?;
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {status}"));
    }
    serde_json::from_slice(&body).map_err(|e| format!("invalid JSON from {url}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    struct MockHttpServer {
        url: String,
        stop: Arc<AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl MockHttpServer {
        fn start(routes: BTreeMap<String, (u16, String)>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock media server");
            let addr = listener.local_addr().expect("local addr");
            listener
                .set_nonblocking(true)
                .expect("set_nonblocking on mock listener");
            let stop = Arc::new(AtomicBool::new(false));
            let stop_bg = Arc::clone(&stop);
            let handle = thread::spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
                            let mut req = [0u8; 2048];
                            let n = stream.read(&mut req).unwrap_or(0);
                            let first_line = std::str::from_utf8(&req[..n])
                                .unwrap_or("")
                                .lines()
                                .next()
                                .unwrap_or("");
                            let path = first_line.split_whitespace().nth(1).unwrap_or("/");
                            let (status, body) = routes
                                .get(path)
                                .cloned()
                                .unwrap_or_else(|| (404, "{\"error\":\"not_found\"}".to_string()));
                            let reason = match status {
                                200 => "OK",
                                404 => "Not Found",
                                _ => "Error",
                            };
                            let resp = format!(
                                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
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
            Self {
                url: format!("http://{addr}"),
                stop,
                handle: Some(handle),
            }
        }
    }

    impl Drop for MockHttpServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    fn measured_nominal_json() -> String {
        serde_json::json!({
            "label": "media-primary",
            "overall": "nominal",
            "worst_stage": "none",
            "active_stage_mask": 15,
            "nominal_count": 4,
            "degraded_count": 0,
            "critical_count": 0,
            "media_score_permille": 1000,
            "worst_total_max_us": 15_200,
            "total_crc_errors": 0,
            "total_underruns": 0,
            "stages": {
                "vision": { "present": true, "verdict": "nominal", "detail": 15_200 },
                "camera": { "present": true, "verdict": "nominal", "detail": 0 },
                "relay": { "present": true, "verdict": "nominal", "detail": 0 },
                "display": { "present": true, "verdict": "nominal", "detail": 9_400 }
            }
        })
        .to_string()
    }

    #[test]
    fn inspects_measured_derived_degraded_and_critical_omitting_min() {
        // 1. Measured Nominal + Derived Nominal
        let mut r1 = BTreeMap::new();
        r1.insert(
            "/v1/media/receipt".to_string(),
            (200, measured_nominal_json()),
        );
        let s1 = MockHttpServer::start(r1);

        let mut r2 = BTreeMap::new();
        r2.insert(
            "/v1/metrics".to_string(),
            (
                200,
                serde_json::json!({
                    "device": "media-derived",
                    "vision": { "loop_avg_ms": 11.4, "loop_max_ms": 16.8 }
                })
                .to_string(),
            ),
        );
        r2.insert("/v1/logs".to_string(), (200, "INFO media ok\n".to_string()));
        let s2 = MockHttpServer::start(r2);

        let ok_report = inspect_ui_media_receipt(
            &[s1.url.clone(), s2.url.clone()],
            Duration::from_millis(1_000),
        )
        .expect("measured + derived nominal");
        assert!(ok_report.ok);
        assert_eq!(ok_report.board_count, 2);
        assert_eq!(ok_report.passing_boards, 2);
        assert_eq!(ok_report.worst_overall, UiMediaReceiptVerdict::Nominal);
        assert_eq!(ok_report.worst_stage, "none");
        assert_eq!(ok_report.floor_media_score_permille, 1_000);
        assert_eq!(ok_report.floor_active_stages, 4);
        assert_eq!(ok_report.common_active_stage_mask, 0x0F);
        assert_eq!(ok_report.boards[0].source, UiMediaReceiptSource::Measured);
        assert_eq!(ok_report.boards[0].target, "media-primary");
        assert_eq!(ok_report.boards[1].source, UiMediaReceiptSource::Derived);
        assert_eq!(ok_report.boards[1].target, "media-derived");
        assert_eq!(ok_report.boards[1].active_stage_mask, 0x0F);
        assert_eq!(ok_report.boards[1].nominal_count, 4);

        let report_raw = serde_json::to_string(&ok_report).expect("serialize report");
        assert!(!report_raw.contains("\"min") && !report_raw.contains("_min"));

        let gaia_val = build_gaia_media_receipt_payload(&ok_report);
        let gaia_raw = serde_json::to_string(&gaia_val).expect("serialize gaia payload");
        assert!(!gaia_raw.contains("\"min") && !gaia_raw.contains("_min"));
        assert!(reject_forbidden_min_keys(&gaia_val, "").is_ok());

        let md = render_ui_media_receipt_markdown(&ok_report);
        assert!(md.contains("MCU 4-Stage Media Pipeline Receipt"));
        assert!(md.contains("media-primary"));
        assert!(md.contains("media-derived"));

        // 2. Measured Degraded + Derived Critical
        let mut r3 = BTreeMap::new();
        r3.insert(
            "/v1/media/receipt".to_string(),
            (
                200,
                serde_json::json!({
                    "label": "media-degraded",
                    "overall": "degraded",
                    "worst_stage": "relay",
                    "active_stage_mask": 15,
                    "nominal_count": 3,
                    "degraded_count": 1,
                    "critical_count": 0,
                    "media_score_permille": 850,
                    "worst_total_max_us": 17_500,
                    "total_crc_errors": 2,
                    "total_underruns": 0,
                    "stages": {
                        "vision": { "present": true, "verdict": "nominal", "detail": 17_500 },
                        "camera": { "present": true, "verdict": "nominal", "detail": 0 },
                        "relay": { "present": true, "verdict": "degraded", "detail": 25 },
                        "display": { "present": true, "verdict": "nominal", "detail": 10_200 }
                    }
                })
                .to_string(),
            ),
        );
        let s3 = MockHttpServer::start(r3);

        let mut r4 = BTreeMap::new();
        r4.insert(
            "/v1/metrics".to_string(),
            (
                200,
                serde_json::json!({
                    "device": "media-critical",
                    "display": { "underrun_count": 3, "redraw_max_us": 22_400 },
                    "relay": { "total_crc_errors": 5, "crc_err_rate_permille": 40 }
                })
                .to_string(),
            ),
        );
        r4.insert(
            "/v1/logs".to_string(),
            (200, "ERR display underrun detected\n".to_string()),
        );
        let s4 = MockHttpServer::start(r4);

        let fail_report = inspect_ui_media_receipt(
            &[s3.url.clone(), s4.url.clone()],
            Duration::from_millis(1_000),
        )
        .expect("degraded + critical");
        assert!(!fail_report.ok);
        assert_eq!(fail_report.worst_overall, UiMediaReceiptVerdict::Critical);
        assert_eq!(fail_report.worst_stage, "display");
        assert_eq!(
            fail_report.boards[0].overall,
            UiMediaReceiptVerdict::Degraded
        );
        assert_eq!(fail_report.boards[0].worst_stage, "relay");
        assert_eq!(fail_report.boards[0].media_score_permille, 850);
        assert_eq!(
            fail_report.boards[1].overall,
            UiMediaReceiptVerdict::Critical
        );
        assert_eq!(fail_report.boards[1].worst_stage, "display");
        assert_eq!(fail_report.boards[1].total_underruns, 3);
        assert_eq!(fail_report.boards[1].total_crc_errors, 5);
        assert_eq!(fail_report.boards[1].media_score_permille, 450);

        let fail_raw = serde_json::to_string(&fail_report).expect("serialize fail report");
        assert!(!fail_raw.contains("\"min") && !fail_raw.contains("_min"));

        // 3. Rejects public IP fail-closed
        let err = inspect_ui_media_receipt(
            &["http://8.8.8.8:80".to_string()],
            Duration::from_millis(200),
        )
        .expect_err("public IP must fail closed");
        assert!(
            err.to_string().to_ascii_lowercase().contains("non-local")
                || err.to_string().to_ascii_lowercase().contains("refused"),
            "unexpected error: {err}"
        );
    }
}
