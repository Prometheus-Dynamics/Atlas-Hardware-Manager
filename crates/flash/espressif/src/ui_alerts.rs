//! Live prioritized diagnostic alert collector for on-device MCU HTTP endpoints
//! (`atlas-next esp ui-alerts` / `esp.ui_alerts`).
//!
//! Inspects `/v1/health`, `/v1/metrics`, `/v1/cameras`, and optional `/v1/mcu/diagnostics` /
//! `alerts` blocks on strictly validated local device HTTP endpoints, synthesizing a deterministic
//! severity-prioritized alert table (`Fatal > Critical > Warning > Info`, aligned with Daedalus
//! `McuDiagnosticAlertEngine`) while strictly omitting `min` everywhere.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;
use crate::ui_net::slug_for_device_url;

/// Schema identifier for [`UiAlertsReport`].
pub const UI_ALERTS_FORMAT: &str = "atlas.esp-ui-alerts";

/// Schema version for [`UI_ALERTS_FORMAT`].
pub const UI_ALERTS_VERSION: u32 = 1;

/// Default per-endpoint HTTP timeout for [`fetch_ui_alerts`] (`2_000 ms`).
pub const DEFAULT_UI_ALERTS_TIMEOUT_MS: u64 = 2_000;

const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;

/// Prioritized alert severity aligned with Daedalus `McuDiagnosticAlertEngine`
/// (`Fatal > Critical > Warning > Info`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiAlertSeverity {
    Fatal,
    Critical,
    Warning,
    Info,
}

impl UiAlertSeverity {
    /// Numeric priority rank (higher is more severe: `Fatal=4 > Critical=3 > Warning=2 > Info=1`).
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Fatal => 4,
            Self::Critical => 3,
            Self::Warning => 2,
            Self::Info => 1,
        }
    }

    /// Uppercase badge string for Markdown/CLI tables.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Fatal => "FATAL",
            Self::Critical => "CRITICAL",
            Self::Warning => "WARNING",
            Self::Info => "INFO",
        }
    }

    /// Parses a severity string case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "fatal" | "emergency" | "panic" => Self::Fatal,
            "critical" | "crit" | "error" | "err" => Self::Critical,
            "warning" | "warn" => Self::Warning,
            _ => Self::Info,
        }
    }
}

/// One prioritized active diagnostic alert (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiAlertItem {
    pub board: String,
    pub url: String,
    pub severity: UiAlertSeverity,
    pub subsystem: String,
    pub code: String,
    pub message: String,
}

/// Per-board alert inspection summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiAlertsBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub passed: bool,
    pub verdict: String,
    pub fatal_count: usize,
    pub critical_count: usize,
    pub warning_count: usize,
    pub info_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alerts: Vec<UiAlertItem>,
}

/// Fleet-wide prioritized active alerts report (`atlas.esp-ui-alerts` v1, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiAlertsReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub fatal_count: usize,
    pub critical_count: usize,
    pub warning_count: usize,
    pub info_count: usize,
    pub boards: Vec<UiAlertsBoardSummary>,
    pub alerts: Vec<UiAlertItem>,
}

fn http_get_json_opt(
    ip: IpAddr,
    host: &str,
    port: u16,
    path: &str,
    timeout: Duration,
) -> Option<(u16, Value)> {
    let addr = SocketAddr::new(ip, port);
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).ok()?;

    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() + n > MAX_HTTP_BODY_BYTES {
                    return None;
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
            Err(_) => return None,
        }
    }

    let split = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&buf[..split]).ok()?;
    let status = head
        .lines()
        .next()?
        .split_whitespace()
        .nth(1)?
        .parse::<u16>()
        .ok()?;
    if !(200..=299).contains(&status) {
        return None;
    }
    let val: Value = serde_json::from_slice(&buf[split + 4..]).ok()?;
    Some((status, val))
}

fn read_f64(obj: &Value, key: &str) -> Option<f64> {
    obj.get(key)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
}

fn read_u64(obj: &Value, key: &str) -> Option<u64> {
    if let Some(u) = obj.get(key).and_then(Value::as_u64) {
        return Some(u);
    }
    let f = obj.get(key).and_then(Value::as_f64)?;
    if f.is_finite() && f >= 0.0 {
        Some(f.round() as u64)
    } else {
        None
    }
}

struct AlertSink<'a> {
    board: &'a str,
    url: &'a str,
    alerts: Vec<UiAlertItem>,
    seen_codes: BTreeSet<String>,
}

impl<'a> AlertSink<'a> {
    fn new(board: &'a str, url: &'a str) -> Self {
        Self {
            board,
            url,
            alerts: Vec::new(),
            seen_codes: BTreeSet::new(),
        }
    }

    fn push(&mut self, severity: UiAlertSeverity, subsystem: &str, code: &str, message: String) {
        let norm_code = code.trim().to_ascii_uppercase();
        if norm_code.is_empty() || !self.seen_codes.insert(norm_code.clone()) {
            return;
        }
        self.alerts.push(UiAlertItem {
            board: self.board.to_owned(),
            url: self.url.to_owned(),
            severity,
            subsystem: subsystem.trim().to_ascii_lowercase(),
            code: norm_code,
            message,
        });
    }
}

fn collect_explicit_alerts(root: &Value, sink: &mut AlertSink<'_>) {
    let candidate_arrays = [
        root.get("alerts").and_then(Value::as_array),
        root.get("active_alerts").and_then(Value::as_array),
        root.get("diagnostics")
            .and_then(|d| d.get("alerts"))
            .and_then(Value::as_array),
    ];
    for arr in candidate_arrays.into_iter().flatten() {
        for (idx, item) in arr.iter().enumerate() {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let sev_raw = obj
                .get("severity")
                .or_else(|| obj.get("level"))
                .and_then(Value::as_str)
                .unwrap_or("warning");
            let severity = UiAlertSeverity::parse(sev_raw);
            let subsystem = obj
                .get("subsystem")
                .or_else(|| obj.get("source"))
                .or_else(|| obj.get("category"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("device");
            let code_owned = obj
                .get("code")
                .or_else(|| obj.get("id"))
                .or_else(|| obj.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("DEVICE_ALERT_{idx}"));
            let message = obj
                .get("message")
                .or_else(|| obj.get("detail"))
                .or_else(|| obj.get("summary"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(code_owned.as_str())
                .to_owned();
            sink.push(severity, subsystem, &code_owned, message);
        }
    }
}

fn sort_alerts(alerts: &mut [UiAlertItem]) {
    alerts.sort_by(|a, b| {
        b.severity
            .rank()
            .cmp(&a.severity.rank())
            .then_with(|| a.board.cmp(&b.board))
            .then_with(|| a.subsystem.cmp(&b.subsystem))
            .then_with(|| a.code.cmp(&b.code))
    });
}

/// Inspects live `/v1/health`, `/v1/metrics`, `/v1/cameras`, and optional `/v1/mcu/diagnostics`
/// endpoints on one strictly validated local MCU HTTP endpoint and synthesizes a deterministic,
/// severity-prioritized alert list (`Fatal > Critical > Warning > Info`, strictly omitting `min`).
pub fn fetch_ui_alerts(
    label: Option<&str>,
    base_url: &str,
    timeout_ms: u64,
) -> Result<UiAlertsBoardSummary, EspError> {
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
    let board = label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| slug_for_device_url(&valid.normalized_url));

    let timeout = Duration::from_millis(timeout_ms);
    let health =
        http_get_json_opt(ip, &valid.host, valid.port, "/v1/health", timeout).map(|(_, v)| v);
    let metrics =
        http_get_json_opt(ip, &valid.host, valid.port, "/v1/metrics", timeout).map(|(_, v)| v);
    let cameras =
        http_get_json_opt(ip, &valid.host, valid.port, "/v1/cameras", timeout).map(|(_, v)| v);
    let diagnostics =
        http_get_json_opt(ip, &valid.host, valid.port, "/v1/mcu/diagnostics", timeout)
            .map(|(_, v)| v);

    let mut sink = AlertSink::new(&board, &valid.normalized_url);

    let reachable = health.is_some() || metrics.is_some();
    if !reachable {
        sink.push(
            UiAlertSeverity::Fatal,
            "link",
            "ENDPOINT_UNREACHABLE",
            "neither /v1/health nor /v1/metrics answered".into(),
        );
    }

    // 1. Explicit firmware alerts from /v1/mcu/diagnostics, /v1/health, and /v1/metrics.
    for doc in [diagnostics.as_ref(), health.as_ref(), metrics.as_ref()]
        .into_iter()
        .flatten()
    {
        collect_explicit_alerts(doc, &mut sink);
    }

    // 2. Health endpoint status & active latched faults.
    if let Some(h) = health.as_ref() {
        let status = h
            .get("status")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase());
        let fault = h
            .get("fault")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let detail = h
            .get("fault_detail")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(f) = fault {
            let sev = if status.as_deref() == Some("fatal") {
                UiAlertSeverity::Fatal
            } else {
                UiAlertSeverity::Critical
            };
            let msg = match detail {
                Some(d) => format!("active fault `{f}` ({d})"),
                None => format!("active fault `{f}`"),
            };
            sink.push(sev, "health", "HEALTH_FAULT", msg);
        } else if let Some(st) = status
            && !matches!(st.as_str(), "ok" | "healthy")
        {
            sink.push(
                UiAlertSeverity::Warning,
                "health",
                "HEALTH_DEGRADED",
                format!("/v1/health reported status `{st}`"),
            );
        }
    }

    // 3. Camera faults from /v1/metrics (`camera_fault`) and /v1/cameras.
    if let Some(m) = metrics.as_ref()
        && let Some(cf) = m.get("camera_fault").or_else(|| m.get("fault_detector"))
    {
        let active_faults = read_u64(cf, "active_faults").unwrap_or(0);
        let state = cf
            .get("state")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase());
        if active_faults > 0
            || matches!(
                state.as_deref(),
                Some("faulted" | "latched" | "critical" | "fatal")
            )
        {
            sink.push(
                UiAlertSeverity::Critical,
                "camera",
                "CAMERA_FAULT",
                format!(
                    "camera fault state={} active_faults={active_faults}",
                    state.as_deref().unwrap_or("faulted")
                ),
            );
        } else if let Some(st) = state
            && !matches!(st.as_str(), "healthy" | "ok")
        {
            sink.push(
                UiAlertSeverity::Warning,
                "camera",
                "CAMERA_DEGRADED",
                format!("camera state={st}"),
            );
        }
    }

    if let Some(cams) = cameras.as_ref().and_then(Value::as_array) {
        for cam in cams {
            let cid = cam.get("id").and_then(Value::as_str).unwrap_or("cam0");
            if let Some(f) = cam
                .get("fault")
                .or_else(|| cam.get("error"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                sink.push(
                    UiAlertSeverity::Critical,
                    "camera",
                    "CAMERA_ENDPOINT_FAULT",
                    format!("{cid}: {f}"),
                );
            }
        }
    }

    // 4. Thermal / power envelope alerts (`thermal_power` or `temperature_c`).
    let tp_blk = metrics
        .as_ref()
        .and_then(|m| m.get("thermal_power"))
        .or_else(|| health.as_ref().and_then(|h| h.get("thermal_power")));
    let tp_zone = tp_blk
        .and_then(|b| b.get("zone").and_then(Value::as_str))
        .map(|s| s.trim().to_ascii_lowercase());
    let tp_crit = tp_blk
        .and_then(|b| read_u64(b, "critical_entries"))
        .unwrap_or(0);
    let temp_c = tp_blk
        .and_then(|b| b.get("temp_c_x10"))
        .and_then(|t| {
            t.get("max")
                .or_else(|| t.get("max_c_x10"))
                .and_then(Value::as_i64)
        })
        .map(|x10| x10 as f64 / 10.0)
        .or_else(|| {
            metrics.as_ref().and_then(|m| {
                read_f64(m, "temperature_c")
                    .or_else(|| read_f64(m, "temp_c"))
                    .or_else(|| {
                        m.get("thermal").and_then(|t| {
                            read_f64(t, "die_c").or_else(|| read_f64(t, "temperature_c"))
                        })
                    })
            })
        })
        .or_else(|| {
            health
                .as_ref()
                .and_then(|h| read_f64(h, "temperature_c").or_else(|| read_f64(h, "temp_c")))
        });

    if tp_zone.as_deref() == Some("critical") || tp_crit > 0 || temp_c.is_some_and(|t| t >= 85.0) {
        let t_str = temp_c.map_or_else(|| "critical".into(), |t| format!("{t:.1}°C"));
        sink.push(
            UiAlertSeverity::Fatal,
            "thermal",
            "THERMAL_CRITICAL",
            format!("SoC thermal zone critical ({t_str}, critical_entries={tp_crit})"),
        );
    } else if tp_zone.as_deref() == Some("hot") || temp_c.is_some_and(|t| t >= 75.0) {
        let t_str = temp_c.map_or_else(|| "hot".into(), |t| format!("{t:.1}°C"));
        sink.push(
            UiAlertSeverity::Critical,
            "thermal",
            "THERMAL_HOT",
            format!("SoC thermal zone hot ({t_str})"),
        );
    } else if tp_zone.as_deref() == Some("warm") || temp_c.is_some_and(|t| t >= 65.0) {
        let t_str = temp_c.map_or_else(|| "warm".into(), |t| format!("{t:.1}°C"));
        sink.push(
            UiAlertSeverity::Warning,
            "thermal",
            "THERMAL_WARM",
            format!("SoC thermal zone warm ({t_str})"),
        );
    }

    // 5. Frame-budget overruns.
    if let Some(m) = metrics.as_ref() {
        let vision = m.get("vision");
        let budget = m.get("frame_budget").or_else(|| m.get("budget"));
        let overruns = budget
            .and_then(|b| read_u64(b, "deadline_overruns"))
            .or_else(|| vision.and_then(|v| read_u64(v, "deadline_overruns")))
            .or_else(|| read_u64(m, "deadline_overruns"))
            .unwrap_or(0);
        let target_period_us = budget
            .and_then(|b| read_u64(b, "target_period_us"))
            .filter(|&v| v > 0)
            .or_else(|| {
                cameras
                    .as_ref()
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.first())
                    .and_then(|c| read_f64(c, "fps_configured"))
                    .filter(|&fps| fps > 0.0)
                    .map(|fps| ((1_000_000.0 / fps).round() as u64).max(1))
            });
        let det_max_us = vision
            .and_then(|v| read_u64(v, "det_max_us"))
            .or_else(|| read_u64(m, "det_max_us"));
        if overruns > 0 {
            sink.push(
                UiAlertSeverity::Warning,
                "frame_budget",
                "FRAME_BUDGET_OVERRUN",
                format!("{overruns} frame-budget deadline overrun(s)"),
            );
        } else if let (Some(period_us), Some(det_us)) = (target_period_us, det_max_us)
            && det_us > period_us
        {
            let sev = if det_us > period_us.saturating_mul(2) {
                UiAlertSeverity::Critical
            } else {
                UiAlertSeverity::Warning
            };
            sink.push(
                sev,
                "frame_budget",
                "FRAME_BUDGET_OVERRUN",
                format!(
                    "det MAX {:.1}ms exceeds target frame period {:.1}ms",
                    det_us as f64 / 1000.0,
                    period_us as f64 / 1000.0
                ),
            );
        }

        // 6. Memory pressure (SRAM / free heap).
        let mem = m.get("memory").or_else(|| m.get("heap"));
        let free_sram_kb = mem
            .and_then(|o| read_u64(o, "free_sram_bytes").or_else(|| read_u64(o, "sram_free_bytes")))
            .or_else(|| read_u64(m, "free_sram_bytes"))
            .map(|b| b / 1024);
        let free_heap_kb = mem
            .and_then(|o| read_u64(o, "free_heap_bytes").or_else(|| read_u64(o, "heap_free_bytes")))
            .or_else(|| read_u64(m, "free_heap_bytes"))
            .or_else(|| read_u64(m, "heap_free_bytes"))
            .map(|b| b / 1024);
        if let Some(sram_kb) = free_sram_kb {
            if sram_kb < 32 {
                sink.push(
                    UiAlertSeverity::Critical,
                    "memory",
                    "MEMORY_CRITICAL",
                    format!("free SRAM critically low ({sram_kb} KB < 32 KB)"),
                );
            } else if sram_kb < 64 {
                sink.push(
                    UiAlertSeverity::Warning,
                    "memory",
                    "MEMORY_LOW",
                    format!("free SRAM low ({sram_kb} KB < 64 KB)"),
                );
            }
        } else if let Some(heap_kb) = free_heap_kb {
            if heap_kb < 64 {
                sink.push(
                    UiAlertSeverity::Critical,
                    "memory",
                    "MEMORY_CRITICAL",
                    format!("free heap critically low ({heap_kb} KB < 64 KB)"),
                );
            } else if heap_kb < 128 {
                sink.push(
                    UiAlertSeverity::Warning,
                    "memory",
                    "MEMORY_LOW",
                    format!("free heap low ({heap_kb} KB < 128 KB)"),
                );
            }
        }
    }

    // 7. Cooperative watchdog alerts (`watchdog`).
    let wdt = metrics
        .as_ref()
        .and_then(|m| m.get("watchdog"))
        .or_else(|| health.as_ref().and_then(|h| h.get("watchdog")));
    if let Some(w) = wdt {
        let starves = read_u64(w, "wdt_starvation_events").unwrap_or(0);
        if starves > 0 {
            sink.push(
                UiAlertSeverity::Fatal,
                "watchdog",
                "WDT_STARVATION",
                format!("{starves} hardware WDT starvation event(s)"),
            );
        }
        let hung = read_u64(w, "hung_critical_mask").unwrap_or(0);
        if hung != 0 {
            sink.push(
                UiAlertSeverity::Critical,
                "watchdog",
                "WDT_HUNG_CRITICAL",
                format!("hung_critical_mask=0x{hung:08x}"),
            );
        }
    }

    // 8. Retention-RAM / NVRAM ring alerts (`nvram_ring`).
    let nvram = health
        .as_ref()
        .and_then(|h| h.get("nvram_ring").or_else(|| h.get("nvram")))
        .or_else(|| {
            metrics
                .as_ref()
                .and_then(|m| m.get("nvram_ring").or_else(|| m.get("nvram")))
        })
        .or_else(|| {
            diagnostics
                .as_ref()
                .and_then(|d| d.get("nvram_ring").or_else(|| d.get("nvram")))
        });
    if let Some(n) = nvram {
        let corrupt = read_u64(n, "corrupt_discarded").unwrap_or(0);
        if corrupt > 0 {
            sink.push(
                UiAlertSeverity::Critical,
                "nvram",
                "NVRAM_CORRUPT",
                format!("{corrupt} corrupt NVRAM ring record(s) discarded"),
            );
        }
        let wdt_hist = read_u64(n, "wdt_starve_events").unwrap_or(0);
        if wdt_hist > 0 {
            sink.push(
                UiAlertSeverity::Critical,
                "nvram",
                "NVRAM_WDT_STARVE_HISTORY",
                format!("{wdt_hist} WDT starvation event(s) logged in NVRAM ring"),
            );
        }
        let therm_hist = read_u64(n, "thermal_critical_events").unwrap_or(0);
        if therm_hist > 0 {
            sink.push(
                UiAlertSeverity::Warning,
                "nvram",
                "NVRAM_THERMAL_HISTORY",
                format!("{therm_hist} thermal-critical event(s) logged in NVRAM ring"),
            );
        }
        let ota_hist = read_u64(n, "ota_rollback_events").unwrap_or(0);
        if ota_hist > 0 {
            sink.push(
                UiAlertSeverity::Warning,
                "nvram",
                "NVRAM_OTA_ROLLBACK_HISTORY",
                format!("{ota_hist} OTA rollback event(s) logged in NVRAM ring"),
            );
        }
    }

    let mut alerts = sink.alerts;
    sort_alerts(&mut alerts);
    let fatal_count = alerts
        .iter()
        .filter(|a| a.severity == UiAlertSeverity::Fatal)
        .count();
    let critical_count = alerts
        .iter()
        .filter(|a| a.severity == UiAlertSeverity::Critical)
        .count();
    let warning_count = alerts
        .iter()
        .filter(|a| a.severity == UiAlertSeverity::Warning)
        .count();
    let info_count = alerts
        .iter()
        .filter(|a| a.severity == UiAlertSeverity::Info)
        .count();
    let passed = fatal_count == 0 && critical_count == 0;
    let verdict = if !passed {
        "FAIL"
    } else if warning_count > 0 {
        "WARN"
    } else {
        "OK"
    };

    Ok(UiAlertsBoardSummary {
        board,
        url: valid.normalized_url,
        reachable,
        passed,
        verdict: verdict.into(),
        fatal_count,
        critical_count,
        warning_count,
        info_count,
        alerts,
    })
}

/// Runs [`fetch_ui_alerts`] concurrently across a fleet of strictly validated local MCU endpoints.
pub fn fetch_fleet_ui_alerts(
    targets: &[(String, String)],
    timeout_ms: u64,
) -> Result<UiAlertsReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-alerts requires at least one target board".into(),
        ));
    }
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(EspError::InvalidArg(format!(
            "invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    for (_, url) in targets {
        let _ = validate_direct_device_http_url(url)?;
    }

    let mut boards: Vec<UiAlertsBoardSummary> = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(targets.len());
        for (label, url) in targets {
            handles
                .push(scope.spawn(move || fetch_ui_alerts(Some(label.as_str()), url, timeout_ms)));
        }
        let mut out = Vec::with_capacity(handles.len());
        for h in handles {
            let res = h
                .join()
                .map_err(|_| EspError::Io("ui-alerts worker thread panicked".into()))?;
            out.push(res?);
        }
        Ok::<_, EspError>(out)
    })?;

    boards.sort_by(|a, b| a.board.cmp(&b.board));
    let mut alerts = Vec::new();
    let mut fatal_count = 0usize;
    let mut critical_count = 0usize;
    let mut warning_count = 0usize;
    let mut info_count = 0usize;
    for b in &boards {
        fatal_count += b.fatal_count;
        critical_count += b.critical_count;
        warning_count += b.warning_count;
        info_count += b.info_count;
        alerts.extend(b.alerts.iter().cloned());
    }
    sort_alerts(&mut alerts);

    let total_boards = boards.len();
    let passed_boards = boards.iter().filter(|b| b.passed).count();
    let failed_boards = total_boards - passed_boards;
    let passed = fatal_count == 0 && critical_count == 0 && total_boards > 0;
    let verdict = if !passed {
        "FAIL"
    } else if warning_count > 0 {
        "WARN"
    } else {
        "OK"
    };

    Ok(UiAlertsReport {
        format: UI_ALERTS_FORMAT.into(),
        version: UI_ALERTS_VERSION,
        passed,
        verdict: verdict.into(),
        total_boards,
        passed_boards,
        failed_boards,
        fatal_count,
        critical_count,
        warning_count,
        info_count,
        boards,
        alerts,
    })
}

/// Renders a deterministic severity-prioritized Markdown table for [`UiAlertsReport`]
/// (strictly omitting `min`).
#[must_use]
pub fn render_ui_alerts_table(report: &UiAlertsReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "ui-alerts: {} ({}/{} boards ok | fatal={} critical={} warning={} info={})\n",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.fatal_count,
        report.critical_count,
        report.warning_count,
        report.info_count,
    );
    if report.alerts.is_empty() {
        let _ = writeln!(out, "No active alerts.");
        return out;
    }
    let _ = writeln!(out, "| Severity | Board | Subsystem | Code | Message |");
    let _ = writeln!(out, "|---|---|---|---|---|");
    for a in &report.alerts {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} |",
            a.severity.label(),
            a.board,
            a.subsystem,
            a.code,
            a.message.replace('|', "/")
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn spawn_alerts_server<F>(
        responder: F,
    ) -> (SocketAddr, Arc<AtomicBool>, std::thread::JoinHandle<()>)
    where
        F: Fn(&str) -> (u16, String) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let responder = Arc::new(responder);

        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_nonblocking(false);
                        let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buf = [0u8; 1024];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req.split_whitespace().nth(1).unwrap_or("/");
                        let (code, body) = responder(path);
                        let reason = if code == 200 { "OK" } else { "Not Found" };
                        let resp = format!(
                            "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, handle)
    }

    #[test]
    fn ui_alerts_prioritizes_fatal_critical_warning_info_and_passes_clean_boards() {
        // 1. Fail-closed on public URL and invalid timeout.
        assert!(fetch_ui_alerts(Some("pub"), "http://8.8.8.8/", 1000).is_err());
        assert!(fetch_ui_alerts(Some("loc"), "http://127.0.0.1:1/", 10).is_err());

        // 2. Clean healthy board -> OK (passed = true, 0 alerts, zero min).
        let (ok_addr, ok_stop, ok_srv) = spawn_alerts_server(|path| {
            match path {
            "/v1/health" => (200, r#"{"status":"ok"}"#.into()),
            "/v1/metrics" => (
                200,
                r#"{"temperature_c":46.0,"memory":{"free_sram_bytes":262144},"vision":{"fps":38.0,"det_max_us":14000},"camera_fault":{"state":"healthy","active_faults":0}}"#.into(),
            ),
            "/v1/cameras" => (200, r#"[{"id":"cam0","fps_configured":30}]"#.into()),
            _ => (404, r#"{"error":"not found"}"#.into()),
        }
        });

        let ok_rep =
            fetch_fleet_ui_alerts(&[("mcu-ok".into(), format!("http://{ok_addr}/"))], 1500)
                .unwrap();
        ok_stop.store(true, Ordering::Relaxed);
        ok_srv.join().unwrap();

        assert!(ok_rep.passed);
        assert_eq!(ok_rep.verdict, "OK");
        assert!(ok_rep.alerts.is_empty());
        let ok_json = serde_json::to_string(&ok_rep).unwrap();
        assert!(!ok_json.contains("\"min") && !ok_json.contains("_min"));

        // 3. Multi-fault board -> FAIL with strict Fatal > Critical > Warning > Info ordering.
        let (bad_addr, bad_stop, bad_srv) = spawn_alerts_server(|path| {
            match path {
            "/v1/health" => (
                200,
                r#"{"status":"degraded","fault":"csi_timeout","nvram_ring":{"corrupt_discarded":1,"ota_rollback_events":1}}"#.into(),
            ),
            "/v1/metrics" => (
                200,
                r#"{"temperature_c":86.5,"memory":{"free_sram_bytes":16384},"vision":{"fps":12.0,"det_max_us":45000,"deadline_overruns":4},"camera_fault":{"state":"latched","active_faults":1},"watchdog":{"wdt_starvation_events":1,"hung_critical_mask":2}}"#.into(),
            ),
            "/v1/cameras" => (200, r#"[{"id":"cam0","fps_configured":30}]"#.into()),
            "/v1/mcu/diagnostics" => (
                200,
                r#"{"alerts":[{"severity":"info","subsystem":"ota","code":"TRIAL_SLOT_ACTIVE","message":"trial slot active"}]}"#.into(),
            ),
            _ => (404, "{}".into()),
        }
        });

        let bad_rep =
            fetch_fleet_ui_alerts(&[("mcu-bad".into(), format!("http://{bad_addr}/"))], 1500)
                .unwrap();
        bad_stop.store(true, Ordering::Relaxed);
        bad_srv.join().unwrap();

        assert!(!bad_rep.passed);
        assert_eq!(bad_rep.verdict, "FAIL");
        assert!(bad_rep.fatal_count >= 2);
        assert!(bad_rep.critical_count >= 3);
        assert!(bad_rep.warning_count >= 2);
        assert_eq!(bad_rep.info_count, 1);

        // Verify strict monotonic priority ordering: Fatal >= Critical >= Warning >= Info.
        for pair in bad_rep.alerts.windows(2) {
            assert!(
                pair[0].severity.rank() >= pair[1].severity.rank(),
                "out-of-order severities: {:?} before {:?}",
                pair[0],
                pair[1]
            );
        }
        assert_eq!(bad_rep.alerts[0].severity, UiAlertSeverity::Fatal);
        assert_eq!(
            bad_rep.alerts.last().unwrap().severity,
            UiAlertSeverity::Info
        );

        let bad_json = serde_json::to_string(&bad_rep).unwrap();
        assert!(!bad_json.contains("\"min") && !bad_json.contains("_min"));
        let md = render_ui_alerts_table(&bad_rep);
        assert!(md.contains("ui-alerts: FAIL"));
        assert!(md.contains("| FATAL |"));
        assert!(md.contains("| CRITICAL |"));
        assert!(md.contains("| WARNING |"));
        assert!(md.contains("| INFO |"));
    }
}
