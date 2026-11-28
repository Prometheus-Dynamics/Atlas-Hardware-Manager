//! Live multi-rail power, brownout & PoE budget inspector for on-device MCU HTTP endpoints
//! (`atlas-next esp ui-power-rails` / `esp.ui_power_rails`).
//!
//! Probes `/v1/power`, `/v1/metrics`, and `/v1/device` on strictly validated local device HTTP
//! endpoints. When a board exposes raw multi-rail telemetry (Daedalus `McuPowerRailMonitor` /
//! INA219 rails), reports `source = "measured"` faithfully; when a board does not yet expose
//! raw rails, synthesizes a clearly labeled `source = "synthesized"` rail summary from live
//! telemetry power/voltage/PoE budget. Strictly omits `min` everywhere.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;
use crate::ui_net::slug_for_device_url;

/// Schema identifier for [`UiPowerRailsReport`].
pub const UI_POWER_RAILS_FORMAT: &str = "atlas.esp-ui-power-rails";

/// Schema version for [`UI_POWER_RAILS_FORMAT`].
pub const UI_POWER_RAILS_VERSION: u32 = 1;

/// Default per-endpoint HTTP timeout for [`fetch_ui_power_rails`] (`2_000 ms`).
pub const DEFAULT_UI_POWER_RAILS_TIMEOUT_MS: u64 = 2_000;

/// Default IEEE 802.3af Class 0/3 PoE budget in milliwatts (`15_400 mW`) when firmware does not
/// publish an explicit `poe_class_budget_mw`.
pub const DEFAULT_POE_CLASS_BUDGET_MW: u64 = 15_400;

const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;

/// Electrical health state for one supervised power rail, matching Gaia `PowerRailHealth` and
/// Daedalus `RailHealthState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiPowerRailHealth {
    Nominal,
    UndervoltWarn,
    Overcurrent,
    Overvolt,
    Brownout,
}

impl UiPowerRailHealth {
    /// Parses a rail health state case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "nominal" | "ok" | "healthy" => Self::Nominal,
            "undervolt_warn" | "undervolt" | "uv_warn" => Self::UndervoltWarn,
            "overcurrent" | "oc" => Self::Overcurrent,
            "overvolt" | "ov" => Self::Overvolt,
            "brownout" | "bo" => Self::Brownout,
            _ => Self::UndervoltWarn,
        }
    }

    /// Canonical lowercase wire string matching Gaia `mcu-power-rails-gate`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nominal => "nominal",
            Self::UndervoltWarn => "undervolt_warn",
            Self::Overcurrent => "overcurrent",
            Self::Overvolt => "overvolt",
            Self::Brownout => "brownout",
        }
    }

    /// Returns `true` when the rail is in any non-`nominal` electrical state.
    #[must_use]
    pub const fn is_faulted(self) -> bool {
        !matches!(self, Self::Nominal)
    }
}

/// Honest provenance indicator for power-rail readings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiPowerRailsSource {
    /// Directly measured from `/v1/power` or an explicit `power_rails` block on the board.
    Measured,
    /// Synthesized from live board telemetry (`power_mw` / voltage / thermal / default PoE class)
    /// because the board does not yet expose raw per-rail sensors.
    Synthesized,
}

impl UiPowerRailsSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Synthesized => "synthesized",
        }
    }
}

/// Rolling rail power quantiles in milliwatts (`AVG / P50 / P90 / P99 / MAX` only — never `min`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiPowerRailWindowMw {
    pub avg: u64,
    pub p50: u64,
    pub p90: u64,
    pub p99: u64,
    pub max: u64,
}

impl UiPowerRailWindowMw {
    /// Normalizes power quantiles so `p50 <= p90 <= p99 <= max` and `avg <= max`.
    #[must_use]
    pub fn normalized(avg: u64, p50: u64, p90: u64, p99: u64, max: u64) -> Self {
        let p90 = p90.max(p50);
        let p99 = p99.max(p90);
        let max = max.max(p99).max(avg);
        Self {
            avg: avg.min(max),
            p50,
            p90,
            p99,
            max,
        }
    }

    /// Flat monotonic quantile window from a single milliwatt reading.
    #[must_use]
    pub const fn flat(mw: u64) -> Self {
        Self {
            avg: mw,
            p50: mw,
            p90: mw,
            p99: mw,
            max: mw,
        }
    }
}

/// One supervised power rail reading aligned with Gaia `mcu-power-rails-gate`
/// (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiPowerRailEntry {
    pub name: String,
    pub critical: bool,
    pub nominal_mv: u64,
    pub lowest_mv: u64,
    pub peak_mv: u64,
    pub undervolt_floor_mv: u64,
    pub overvolt_ceiling_mv: u64,
    pub power_mw: UiPowerRailWindowMw,
    pub health: UiPowerRailHealth,
}

/// Per-board multi-rail power, brownout & PoE budget summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiPowerRailsBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiPowerRailsSource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub total_power_mw: u64,
    pub poe_class_budget_mw: u64,
    pub poe_utilization_permille: u64,
    pub poe_utilization_pct: f64,
    pub faulted_rail_mask: u64,
    pub brownout_imminent: bool,
    pub brownout_events: u64,
    pub worst_health: UiPowerRailHealth,
    pub rail_count: usize,
    pub faulted_rail_count: usize,
    pub rails: Vec<UiPowerRailEntry>,
}

/// Fleet-wide multi-rail power, brownout & PoE budget report (`atlas.esp-ui-power-rails` v1,
/// strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiPowerRailsReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub synthesized_boards: usize,
    pub total_rails: usize,
    pub total_faulted_rails: usize,
    pub total_brownout_events: u64,
    pub worst_poe_utilization_permille: u64,
    pub worst_poe_utilization_pct: f64,
    pub worst_health: UiPowerRailHealth,
    pub boards: Vec<UiPowerRailsBoardSummary>,
}

fn http_get_json_opt(
    ip: IpAddr,
    port: u16,
    host_hdr: &str,
    path: &str,
    timeout: Duration,
) -> Option<Value> {
    let addr = SocketAddr::new(ip, port);
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_hdr}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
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
    let is_chunked = head.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });
    let raw_body = &buf[split + 4..];
    let body = if is_chunked {
        decode_chunked_body(raw_body)?
    } else {
        raw_body.to_vec()
    };
    serde_json::from_slice::<Value>(&body).ok()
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

fn read_u64_or_hex(obj: &Value, keys: &[&str]) -> Option<u64> {
    for &k in keys {
        if let Some(v) = obj.get(k) {
            if let Some(n) = v.as_u64() {
                return Some(n);
            }
            if let Some(f) = v.as_f64()
                && f.is_finite()
                && f >= 0.0
            {
                return Some(f.round() as u64);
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

fn read_bool_any(obj: &Value, keys: &[&str]) -> Option<bool> {
    for &k in keys {
        if let Some(b) = obj.get(k).and_then(Value::as_bool) {
            return Some(b);
        }
    }
    None
}

fn parse_power_window(val: Option<&Value>, fallback_mw: u64) -> UiPowerRailWindowMw {
    let Some(v) = val else {
        return UiPowerRailWindowMw::flat(fallback_mw);
    };
    if let Some(n) = v.as_u64() {
        return UiPowerRailWindowMw::flat(n);
    }
    if let Some(f) = v.as_f64()
        && f.is_finite()
        && f >= 0.0
    {
        return UiPowerRailWindowMw::flat(f.round() as u64);
    }
    if v.is_object() {
        let avg = read_u64_or_hex(v, &["avg", "avg_mw"]).unwrap_or(fallback_mw);
        let p50 = read_u64_or_hex(v, &["p50", "p50_mw"]).unwrap_or(avg);
        let p90 = read_u64_or_hex(v, &["p90", "p90_mw"]).unwrap_or(p50);
        let p99 = read_u64_or_hex(v, &["p99", "p99_mw"]).unwrap_or(p90);
        let max = read_u64_or_hex(v, &["max", "max_mw"]).unwrap_or(p99.max(avg));
        return UiPowerRailWindowMw::normalized(avg, p50, p90, p99, max);
    }
    UiPowerRailWindowMw::flat(fallback_mw)
}

fn parse_rail_entry(val: &Value, idx: usize) -> Option<UiPowerRailEntry> {
    let obj = val.as_object()?;
    let name = obj
        .get("name")
        .or_else(|| obj.get("rail"))
        .or_else(|| obj.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("rail_{idx}"));
    let critical = read_bool_any(val, &["critical"]).unwrap_or(false);
    let nominal_mv = read_u64_or_hex(val, &["nominal_mv", "target_mv", "voltage_mv"])
        .filter(|&v| v > 0)
        .unwrap_or(3_300);
    let current_mv = read_u64_or_hex(val, &["voltage_mv", "mv", "bus_mv"]).unwrap_or(nominal_mv);
    let raw_lowest = read_u64_or_hex(val, &["lowest_mv", "low_mv"]).unwrap_or(current_mv);
    let raw_peak = read_u64_or_hex(val, &["peak_mv", "max_mv", "high_mv"]).unwrap_or(current_mv);
    let lowest_mv = raw_lowest.min(raw_peak);
    let peak_mv = raw_peak.max(lowest_mv);

    let undervolt_floor_mv = read_u64_or_hex(val, &["undervolt_floor_mv", "uv_floor_mv"])
        .unwrap_or(0)
        .min(nominal_mv);
    let overvolt_ceiling_mv = match read_u64_or_hex(val, &["overvolt_ceiling_mv", "ov_ceiling_mv"])
    {
        Some(v) if v > 0 => v.max(nominal_mv),
        _ => 0,
    };

    let fallback_mw = read_u64_or_hex(val, &["mw", "current_mw"]).unwrap_or(0);
    let power_mw = parse_power_window(val.get("power_mw"), fallback_mw);
    let health = obj
        .get("health")
        .or_else(|| obj.get("state"))
        .and_then(Value::as_str)
        .map(UiPowerRailHealth::parse)
        .unwrap_or_else(|| {
            if undervolt_floor_mv > 0 && lowest_mv < undervolt_floor_mv {
                UiPowerRailHealth::UndervoltWarn
            } else if overvolt_ceiling_mv > 0 && peak_mv > overvolt_ceiling_mv {
                UiPowerRailHealth::Overvolt
            } else {
                UiPowerRailHealth::Nominal
            }
        });

    Some(UiPowerRailEntry {
        name,
        critical,
        nominal_mv,
        lowest_mv,
        peak_mv,
        undervolt_floor_mv,
        overvolt_ceiling_mv,
        power_mw,
        health,
    })
}

fn find_explicit_power_block<'a>(
    power: Option<&'a Value>,
    metrics: Option<&'a Value>,
    device: Option<&'a Value>,
) -> Option<&'a Value> {
    if let Some(p) = power {
        if let Some(inner) = p.get("power_rails").filter(|v| v.is_object()) {
            return Some(inner);
        }
        if p.get("rails").and_then(Value::as_array).is_some() {
            return Some(p);
        }
    }
    if let Some(m) = metrics
        && let Some(pr) = m
            .get("power_rails")
            .or_else(|| m.get("power"))
            .filter(|v| v.get("rails").and_then(Value::as_array).is_some())
    {
        return Some(pr);
    }
    if let Some(d) = device
        && let Some(pr) = d
            .get("power_rails")
            .or_else(|| d.get("power"))
            .filter(|v| v.get("rails").and_then(Value::as_array).is_some())
    {
        return Some(pr);
    }
    None
}

fn compute_poe_permille(total_power_mw: u64, poe_class_budget_mw: u64) -> u64 {
    if poe_class_budget_mw == 0 {
        return 0;
    }
    let num = (total_power_mw as u128).saturating_mul(1000);
    let den = poe_class_budget_mw as u128;
    u64::try_from(num / den).unwrap_or(u64::MAX)
}

/// Inspects live `/v1/power`, `/v1/metrics`, and `/v1/device` endpoints on one strictly validated
/// local MCU HTTP endpoint and returns a deterministic multi-rail power, brownout & PoE budget
/// summary (`measured` when raw rails are exposed, `synthesized` when derived from telemetry,
/// strictly omitting `min`).
pub fn fetch_ui_power_rails(
    label: Option<&str>,
    base_url: &str,
    timeout_ms: u64,
) -> Result<UiPowerRailsBoardSummary, EspError> {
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
    let host_hdr = if valid.port == 80 {
        valid.host.clone()
    } else {
        format!("{}:{}", valid.host, valid.port)
    };
    let timeout = Duration::from_millis(timeout_ms);

    let power = http_get_json_opt(ip, valid.port, &host_hdr, "/v1/power", timeout);
    let metrics = http_get_json_opt(ip, valid.port, &host_hdr, "/v1/metrics", timeout);
    let device = http_get_json_opt(ip, valid.port, &host_hdr, "/v1/device", timeout);
    let health = if power.is_none() && metrics.is_none() && device.is_none() {
        http_get_json_opt(ip, valid.port, &host_hdr, "/v1/health", timeout)
    } else {
        None
    };

    let reachable = power.is_some() || metrics.is_some() || device.is_some() || health.is_some();

    let (
        source,
        total_power_mw,
        poe_class_budget_mw,
        faulted_rail_mask,
        brownout_imminent,
        brownout_events,
        mut rails,
    ) = if let Some(block) =
        find_explicit_power_block(power.as_ref(), metrics.as_ref(), device.as_ref())
        && let Some(raw_rails) = block.get("rails").and_then(Value::as_array)
        && !raw_rails.is_empty()
    {
        let mut parsed_rails: Vec<UiPowerRailEntry> = raw_rails
            .iter()
            .enumerate()
            .filter_map(|(i, item)| parse_rail_entry(item, i))
            .collect();
        if parsed_rails.is_empty() {
            parsed_rails.push(UiPowerRailEntry {
                name: "vdd_3v3".into(),
                critical: true,
                nominal_mv: 3_300,
                lowest_mv: 3_300,
                peak_mv: 3_300,
                undervolt_floor_mv: 3_000,
                overvolt_ceiling_mv: 3_600,
                power_mw: UiPowerRailWindowMw::flat(0),
                health: UiPowerRailHealth::Nominal,
            });
        }
        let sum_rail_avg: u64 = parsed_rails.iter().map(|r| r.power_mw.avg).sum();
        let total_mw =
            read_u64_or_hex(block, &["total_power_mw", "total_mw"]).unwrap_or(sum_rail_avg);
        let poe_budget = read_u64_or_hex(block, &["poe_class_budget_mw", "poe_budget_mw"])
            .filter(|&v| v > 0)
            .unwrap_or(DEFAULT_POE_CLASS_BUDGET_MW);
        let mut mask = read_u64_or_hex(block, &["faulted_rail_mask"]).unwrap_or(0);
        for (idx, r) in parsed_rails.iter().enumerate() {
            if r.health.is_faulted() && idx < 64 {
                mask |= 1u64 << idx;
            }
        }
        let bo_events = read_u64_or_hex(block, &["brownout_events"]).unwrap_or(0);
        let bo_imm = read_bool_any(block, &["brownout_imminent"]).unwrap_or_else(|| {
            parsed_rails
                .iter()
                .any(|r| r.health == UiPowerRailHealth::Brownout)
        });
        (
            UiPowerRailsSource::Measured,
            total_mw,
            poe_budget,
            mask,
            bo_imm,
            bo_events,
            parsed_rails,
        )
    } else {
        // Honestly synthesize a nominal single-rail summary from live board telemetry.
        let tp = metrics
            .as_ref()
            .and_then(|m| m.get("thermal_power").or_else(|| m.get("power")));
        let power_win = tp
            .and_then(|o| o.get("power_mw"))
            .map(|v| parse_power_window(Some(v), 0))
            .or_else(|| {
                metrics
                    .as_ref()
                    .and_then(|m| read_u64_or_hex(m, &["power_mw"]))
                    .map(UiPowerRailWindowMw::flat)
            })
            .or_else(|| {
                power
                    .as_ref()
                    .and_then(|p| read_u64_or_hex(p, &["total_power_mw", "power_mw"]))
                    .map(UiPowerRailWindowMw::flat)
            })
            .unwrap_or_else(|| UiPowerRailWindowMw::flat(0));

        let poe_budget = power
            .as_ref()
            .and_then(|p| read_u64_or_hex(p, &["poe_class_budget_mw", "poe_budget_mw"]))
            .or_else(|| {
                device
                    .as_ref()
                    .and_then(|d| read_u64_or_hex(d, &["poe_class_budget_mw", "poe_budget_mw"]))
            })
            .or_else(|| {
                metrics
                    .as_ref()
                    .and_then(|m| read_u64_or_hex(m, &["poe_class_budget_mw", "poe_budget_mw"]))
            })
            .filter(|&v| v > 0)
            .unwrap_or(DEFAULT_POE_CLASS_BUDGET_MW);

        let vdd_mv = power
            .as_ref()
            .and_then(|p| read_u64_or_hex(p, &["vdd_mv", "voltage_mv", "vbus_mv"]))
            .or_else(|| {
                metrics
                    .as_ref()
                    .and_then(|m| read_u64_or_hex(m, &["vdd_mv", "voltage_mv", "vbus_mv"]))
            })
            .or_else(|| {
                device
                    .as_ref()
                    .and_then(|d| read_u64_or_hex(d, &["vdd_mv", "voltage_mv", "vbus_mv"]))
            })
            .filter(|&v| v > 0)
            .unwrap_or(3_300);

        let nominal_mv = if vdd_mv >= 4_500 { 5_000 } else { 3_300 };
        let undervolt_floor_mv = if nominal_mv == 5_000 { 4_650 } else { 3_000 };
        let overvolt_ceiling_mv = if nominal_mv == 5_000 { 5_350 } else { 3_600 };
        let rail_name = if nominal_mv == 5_000 {
            "vbus_5v0"
        } else {
            "vdd_3v3"
        };
        let bo_events = power
            .as_ref()
            .and_then(|p| read_u64_or_hex(p, &["brownout_events"]))
            .or_else(|| {
                metrics
                    .as_ref()
                    .and_then(|m| read_u64_or_hex(m, &["brownout_events"]))
            })
            .unwrap_or(0);
        let rail_health = if vdd_mv < undervolt_floor_mv {
            if bo_events > 0 {
                UiPowerRailHealth::Brownout
            } else {
                UiPowerRailHealth::UndervoltWarn
            }
        } else if vdd_mv > overvolt_ceiling_mv {
            UiPowerRailHealth::Overvolt
        } else {
            UiPowerRailHealth::Nominal
        };
        let mask = if rail_health.is_faulted() { 1 } else { 0 };
        let bo_imm = rail_health == UiPowerRailHealth::Brownout;
        let rail = UiPowerRailEntry {
            name: rail_name.into(),
            critical: true,
            nominal_mv,
            lowest_mv: vdd_mv,
            peak_mv: vdd_mv,
            undervolt_floor_mv,
            overvolt_ceiling_mv,
            power_mw: power_win,
            health: rail_health,
        };
        (
            UiPowerRailsSource::Synthesized,
            power_win.max.max(power_win.avg),
            poe_budget,
            mask,
            bo_imm,
            bo_events,
            vec![rail],
        )
    };

    rails.sort_by(|a, b| a.name.cmp(&b.name));
    let rail_count = rails.len();
    let faulted_rail_count = rails.iter().filter(|r| r.health.is_faulted()).count();
    let worst_health = rails
        .iter()
        .map(|r| r.health)
        .max()
        .unwrap_or(UiPowerRailHealth::Nominal);
    let poe_utilization_permille = compute_poe_permille(total_power_mw, poe_class_budget_mw);
    let poe_utilization_pct = (poe_utilization_permille as f64) / 10.0;

    let passed = reachable
        && faulted_rail_mask == 0
        && faulted_rail_count == 0
        && brownout_events == 0
        && !brownout_imminent
        && poe_utilization_permille <= 850;
    let verdict = if !reachable
        || brownout_events > 0
        || brownout_imminent
        || matches!(
            worst_health,
            UiPowerRailHealth::Brownout
                | UiPowerRailHealth::Overvolt
                | UiPowerRailHealth::Overcurrent
        )
        || poe_utilization_permille > 950
    {
        "FAIL"
    } else if !passed || poe_utilization_permille > 750 {
        "WARN"
    } else {
        "OK"
    };

    Ok(UiPowerRailsBoardSummary {
        board,
        url: valid.normalized_url,
        reachable,
        source,
        measured: source == UiPowerRailsSource::Measured,
        passed,
        verdict: verdict.into(),
        total_power_mw,
        poe_class_budget_mw,
        poe_utilization_permille,
        poe_utilization_pct,
        faulted_rail_mask,
        brownout_imminent,
        brownout_events,
        worst_health,
        rail_count,
        faulted_rail_count,
        rails,
    })
}

/// Inspects live multi-rail power, brownout & PoE budget concurrently across one or more target
/// MCUs and produces a deterministic [`UiPowerRailsReport`] (strictly omitting `min`).
pub fn fetch_fleet_ui_power_rails(
    targets: &[(String, String)],
    timeout_ms: u64,
) -> Result<UiPowerRailsReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "fetch_fleet_ui_power_rails requires at least one target board".into(),
        ));
    }
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(EspError::InvalidArg(format!(
            "invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    for (_, url) in targets {
        validate_direct_device_http_url(url)?;
    }

    let mut boards: Vec<UiPowerRailsBoardSummary> = std::thread::scope(|s| {
        let handles: Vec<_> = targets
            .iter()
            .map(|(label, url)| {
                let lbl = label.clone();
                let u = url.clone();
                s.spawn(move || fetch_ui_power_rails(Some(&lbl), &u, timeout_ms))
            })
            .collect();
        let mut out = Vec::with_capacity(handles.len());
        for h in handles {
            let item = h
                .join()
                .map_err(|_| EspError::Io("ui-power-rails worker thread panicked".into()))??;
            out.push(item);
        }
        Ok::<_, EspError>(out)
    })?;
    boards.sort_by(|a, b| a.board.cmp(&b.board).then_with(|| a.url.cmp(&b.url)));

    let total_boards = boards.len();
    let passed_boards = boards.iter().filter(|b| b.passed).count();
    let failed_boards = total_boards - passed_boards;
    let measured_boards = boards.iter().filter(|b| b.measured).count();
    let synthesized_boards = total_boards - measured_boards;
    let total_rails: usize = boards.iter().map(|b| b.rail_count).sum();
    let total_faulted_rails: usize = boards.iter().map(|b| b.faulted_rail_count).sum();
    let total_brownout_events: u64 = boards.iter().map(|b| b.brownout_events).sum();
    let worst_poe_utilization_permille = boards
        .iter()
        .map(|b| b.poe_utilization_permille)
        .max()
        .unwrap_or(0);
    let worst_poe_utilization_pct = (worst_poe_utilization_permille as f64) / 10.0;
    let worst_health = boards
        .iter()
        .map(|b| b.worst_health)
        .max()
        .unwrap_or(UiPowerRailHealth::Nominal);
    let passed = failed_boards == 0 && total_boards > 0;
    let verdict = if boards.iter().any(|b| b.verdict == "FAIL") {
        "FAIL"
    } else if !passed || boards.iter().any(|b| b.verdict == "WARN") {
        "WARN"
    } else {
        "OK"
    };

    Ok(UiPowerRailsReport {
        format: UI_POWER_RAILS_FORMAT.into(),
        version: UI_POWER_RAILS_VERSION,
        passed,
        verdict: verdict.into(),
        total_boards,
        passed_boards,
        failed_boards,
        measured_boards,
        synthesized_boards,
        total_rails,
        total_faulted_rails,
        total_brownout_events,
        worst_poe_utilization_permille,
        worst_poe_utilization_pct,
        worst_health,
        boards,
    })
}

/// Renders a fleet power-rails report as Markdown (strictly omitting `min`).
#[must_use]
pub fn render_ui_power_rails_table(report: &UiPowerRailsReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "### MCU Power Rails & PoE Budget (`{}` — {}/{} boards PASS, {} measured / {} synthesized)",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.measured_boards,
        report.synthesized_boards
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Board | Source | Verdict | Total / PoE Budget | PoE Util | Worst Health | Fault Mask | Brownouts |"
    );
    let _ = writeln!(out, "| --- | --- | --- | ---: | ---: | --- | --- | ---: |");
    for b in &report.boards {
        let _ = writeln!(
            out,
            "| `{}` | `{}` | {} | {} / {} mW | {:.1}% | `{}` | `0x{:08x}` | {} |",
            b.board,
            b.source.as_str(),
            b.verdict,
            b.total_power_mw,
            b.poe_class_budget_mw,
            b.poe_utilization_pct,
            b.worst_health.as_str(),
            b.faulted_rail_mask,
            b.brownout_events
        );
    }
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Board | Rail | Health | Nominal | Lowest..Peak | Power AVG/P50/P99/MAX |"
    );
    let _ = writeln!(out, "| --- | --- | --- | ---: | ---: | ---: |");
    for b in &report.boards {
        for r in &b.rails {
            let _ = writeln!(
                out,
                "| `{}` | `{}` | `{}` | {} mV | {}..{} mV | {}/{}/{}/{} mW |",
                b.board,
                r.name,
                r.health.as_str(),
                r.nominal_mv,
                r.lowest_mv,
                r.peak_mv,
                r.power_mw.avg,
                r.power_mw.p50,
                r.power_mw.p99,
                r.power_mw.max
            );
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
        atomic::{AtomicBool, Ordering},
    };
    use std::thread;

    fn assert_no_min_keys(val: &Value) {
        match val {
            Value::Object(map) => {
                for (k, v) in map {
                    assert!(
                        k != "min" && !k.starts_with("min_") && !k.ends_with("_min"),
                        "forbidden min key in power-rails JSON: {k}"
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

    fn spawn_power_mock(mode: &'static str) -> (String, Arc<AtomicBool>, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);

        let handle = thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_ok", "/v1/power") => (
                                "200 OK",
                                r#"{"total_power_mw":4100,"poe_class_budget_mw":15400,"faulted_rail_mask":0,"brownout_events":0,"brownout_imminent":false,"rails":[{"name":"vdd_3v3","critical":true,"nominal_mv":3300,"lowest_mv":3260,"peak_mv":3320,"undervolt_floor_mv":3050,"overvolt_ceiling_mv":3550,"power_mw":{"avg":2400,"p50":2380,"p90":2520,"p99":2610,"max":2700},"health":"nominal"},{"name":"vbus_5v0","critical":true,"nominal_mv":5000,"lowest_mv":4940,"peak_mv":5040,"undervolt_floor_mv":4650,"overvolt_ceiling_mv":5350,"power_mw":{"avg":1700,"p50":1680,"p90":1790,"p99":1850,"max":1920},"health":"nominal"}]}"#,
                            ),
                            ("measured_fault", "/v1/power") => (
                                "200 OK",
                                r#"{"total_power_mw":5200,"poe_class_budget_mw":15400,"faulted_rail_mask":"0x1","brownout_events":2,"brownout_imminent":true,"rails":[{"name":"vdd_3v3","critical":true,"nominal_mv":3300,"lowest_mv":2820,"peak_mv":3310,"undervolt_floor_mv":3050,"overvolt_ceiling_mv":3550,"power_mw":{"avg":3100,"p50":3050,"p90":3300,"p99":3500,"max":3700},"health":"brownout"}]}"#,
                            ),
                            ("synthesized", "/v1/metrics") => (
                                "200 OK",
                                r#"{"temperature_c":41.5,"vdd_mv":3290,"thermal_power":{"power_mw":{"avg":1850,"p50":1820,"p90":1950,"p99":2050,"max":2100}}}"#,
                            ),
                            ("synthesized", "/v1/device") => {
                                ("200 OK", r#"{"poe_class_budget_mw":15400}"#)
                            }
                            (_, "/v1/health") => ("200 OK", r#"{"status":"ok"}"#),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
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
        (format!("http://127.0.0.1:{port}"), stop, handle)
    }

    #[test]
    fn power_rails_reads_measured_rails_synthesizes_fallback_and_detects_brownout() {
        let (ok_url, ok_stop, ok_h) = spawn_power_mock("measured_ok");
        let (syn_url, syn_stop, syn_h) = spawn_power_mock("synthesized");
        let (bad_url, bad_stop, bad_h) = spawn_power_mock("measured_fault");

        let ok_b = fetch_ui_power_rails(Some("b-measured"), &ok_url, 2_000).unwrap();
        assert!(ok_b.reachable);
        assert!(ok_b.measured);
        assert_eq!(ok_b.source, UiPowerRailsSource::Measured);
        assert!(ok_b.passed);
        assert_eq!(ok_b.verdict, "OK");
        assert_eq!(ok_b.total_power_mw, 4100);
        assert_eq!(ok_b.poe_class_budget_mw, 15400);
        assert_eq!(ok_b.poe_utilization_permille, 266);
        assert_eq!(ok_b.rail_count, 2);
        assert_eq!(ok_b.rails[0].name, "vbus_5v0");
        assert_eq!(ok_b.rails[1].name, "vdd_3v3");
        assert_no_min_keys(&serde_json::to_value(&ok_b).unwrap());

        let syn_b = fetch_ui_power_rails(Some("b-synth"), &syn_url, 2_000).unwrap();
        assert!(syn_b.reachable);
        assert!(!syn_b.measured);
        assert_eq!(syn_b.source, UiPowerRailsSource::Synthesized);
        assert!(syn_b.passed);
        assert_eq!(syn_b.rails.len(), 1);
        assert_eq!(syn_b.rails[0].name, "vdd_3v3");
        assert_eq!(syn_b.rails[0].lowest_mv, 3290);
        assert_eq!(syn_b.rails[0].power_mw.max, 2100);
        assert_no_min_keys(&serde_json::to_value(&syn_b).unwrap());

        let fleet = fetch_fleet_ui_power_rails(
            &[
                ("b-measured".into(), ok_url),
                ("b-fault".into(), bad_url),
                ("b-synth".into(), syn_url),
            ],
            2_000,
        )
        .unwrap();
        assert!(!fleet.passed);
        assert_eq!(fleet.verdict, "FAIL");
        assert_eq!(fleet.measured_boards, 2);
        assert_eq!(fleet.synthesized_boards, 1);
        assert_eq!(fleet.total_brownout_events, 2);
        assert_eq!(fleet.total_faulted_rails, 1);
        assert_eq!(fleet.worst_health, UiPowerRailHealth::Brownout);
        assert_no_min_keys(&serde_json::to_value(&fleet).unwrap());

        let md = render_ui_power_rails_table(&fleet);
        assert!(md.contains("`measured`") && md.contains("`synthesized`"));
        assert!(md.contains("`brownout`"));
        assert!(!md.to_ascii_lowercase().contains("min_"));

        ok_stop.store(true, Ordering::Relaxed);
        syn_stop.store(true, Ordering::Relaxed);
        bad_stop.store(true, Ordering::Relaxed);
        let _ = ok_h.join();
        let _ = syn_h.join();
        let _ = bad_h.join();
    }

    #[test]
    fn power_rails_rejects_public_urls_and_empty_fleet() {
        assert!(fetch_ui_power_rails(None, "http://8.8.8.8", 1_000).is_err());
        assert!(fetch_fleet_ui_power_rails(&[], 1_000).is_err());
    }
}
