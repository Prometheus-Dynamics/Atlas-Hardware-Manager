//! Read-only local USB-NCM / LAN interface auto-discovery for on-device HTTP Web UIs.
//!
//! Enumerates host USB-Ethernet / point-to-point network interfaces (strictly read-only, zero
//! `sudo`, zero external commands), computes candidate local peer/gateway IPs, and probes
//! `GET http://<candidate>/v1/health` with a short bounded timeout to identify on-chip `no_std`
//! MCU and Linux HTTP services. Every candidate IP is strictly checked against
//! [`is_allowed_local_device_ip`] and [`validate_direct_device_http_url`] so external/public
//! internet addresses are never contacted.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::{is_allowed_local_device_ip, validate_direct_device_http_url};

/// Default per-endpoint TCP connect/read timeout for `/v1/health` probing.
pub const DEFAULT_HTTP_DISCOVER_TIMEOUT: Duration = Duration::from_millis(250);

/// Hard upper bound on candidate endpoints probed per discovery call.
pub const MAX_DISCOVER_CANDIDATES: usize = 64;

/// Hard upper bound on host addresses expanded from one explicit CIDR block (`/28` = 16).
const MAX_CIDR_HOSTS: usize = 16;

/// Maximum concurrent HTTP health probe worker threads.
const MAX_PROBE_WORKERS: usize = 8;

/// Maximum HTTP response bytes read from `/v1/health`.
const MAX_HEALTH_RESPONSE_BYTES: usize = 8 * 1024;

/// A local host network interface discovered passively without elevated privileges.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalNetInterface {
    pub name: String,
    pub ipv4: String,
    pub prefix_len: u8,
    pub is_usb: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usb_vid_pid: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gateways: Vec<String>,
}

/// Candidate local on-device HTTP endpoint queued for `/v1/health` probing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateTarget {
    pub url: String,
    pub host: String,
    pub port: u16,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interface: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
}

/// Responsive on-device HTTP service discovered via `GET /v1/health`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiscoveredUiEndpoint {
    pub url: String,
    pub host: String,
    pub port: u16,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interface: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
    pub rtt_ms: f64,
    pub http_status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    pub is_mcu_runtime: bool,
}

/// Summary of one read-only USB-NCM / LAN HTTP Web UI auto-discovery scan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiNetDiscoverReport {
    pub interfaces_scanned: usize,
    pub candidates_probed: usize,
    pub endpoints: Vec<DiscoveredUiEndpoint>,
}

/// Configuration for [`discover_ui_net_endpoints`].
#[derive(Clone, Debug)]
pub struct UiNetDiscoverConfig {
    /// Whether to inspect host USB-Ethernet / link-local / `10.42.x.x` interfaces.
    pub scan_host_interfaces: bool,
    /// Optional explicit local IP/URL entries (e.g. `10.42.0.1`, `http://127.0.0.1:8080/`).
    pub explicit_ips: Vec<String>,
    /// Optional explicit local IPv4 CIDRs (e.g. `10.42.0.0/29`, max 16 hosts per CIDR).
    pub explicit_cidrs: Vec<String>,
    /// Per-endpoint connect + read timeout.
    pub timeout: Duration,
}

impl Default for UiNetDiscoverConfig {
    fn default() -> Self {
        Self {
            scan_host_interfaces: true,
            explicit_ips: Vec::new(),
            explicit_cidrs: Vec::new(),
            timeout: DEFAULT_HTTP_DISCOVER_TIMEOUT,
        }
    }
}

/// Passive source of host network interfaces (injectable for deterministic offline tests).
pub trait NetInterfaceSource: Send + Sync + std::fmt::Debug {
    /// Lists UP, non-loopback IPv4 host interfaces with USB/driver metadata when available.
    fn list_interfaces(&self) -> Result<Vec<LocalNetInterface>, EspError>;
}

/// Production passive interface enumerator (Linux `getifaddrs` + `/sys/class/net` + `/proc/net/route`;
/// empty list on non-Linux hosts so the crate remains portable).
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemNetInterfaceSource;

impl NetInterfaceSource for SystemNetInterfaceSource {
    fn list_interfaces(&self) -> Result<Vec<LocalNetInterface>, EspError> {
        #[cfg(target_os = "linux")]
        {
            linux::enumerate_interfaces()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(Vec::new())
        }
    }
}

/// Derives bounded, strictly local peer/gateway HTTP candidates from host interfaces.
#[must_use]
pub fn candidates_from_interfaces(interfaces: &[LocalNetInterface]) -> Vec<CandidateTarget> {
    let mut out = Vec::new();
    let mut seen: BTreeSet<(String, u16)> = BTreeSet::new();

    for iface in interfaces {
        let Ok(own_ip) = iface.ipv4.parse::<Ipv4Addr>() else {
            continue;
        };
        if !is_allowed_local_device_ip(IpAddr::V4(own_ip)) {
            continue;
        }
        let octets = own_ip.octets();
        let is_shared_10_42 = octets[0] == 10 && octets[1] == 42;
        let is_usb_driver = iface.driver.as_deref().is_some_and(|d| {
            matches!(
                d,
                "cdc_ncm" | "cdc_ether" | "rndis_host" | "usbnet" | "cdc_eem" | "ipheth"
            )
        });
        let is_usb_link = iface.is_usb || is_usb_driver;
        let is_link_local = own_ip.is_link_local();

        if !is_usb_link && !is_shared_10_42 && !is_link_local {
            continue;
        }

        let source = if is_usb_link {
            format!("usb-ncm:{}", iface.name)
        } else if is_shared_10_42 {
            format!("shared-net:{}", iface.name)
        } else {
            format!("link-local:{}", iface.name)
        };

        let mut peer_ips: Vec<Ipv4Addr> = Vec::new();

        // Include any kernel route gateways on this interface first.
        for gw_str in &iface.gateways {
            if let Ok(gw_ip) = gw_str.parse::<Ipv4Addr>()
                && gw_ip != own_ip
                && is_allowed_local_device_ip(IpAddr::V4(gw_ip))
            {
                peer_ips.push(gw_ip);
            }
        }

        if iface.prefix_len == 31 {
            let peer = Ipv4Addr::from(u32::from(own_ip) ^ 1);
            if peer != own_ip {
                peer_ips.push(peer);
            }
        } else if iface.prefix_len == 30 {
            let net = u32::from(own_ip) & !3u32;
            for offset in [1u32, 2u32] {
                let candidate = Ipv4Addr::from(net | offset);
                if candidate != own_ip {
                    peer_ips.push(candidate);
                }
            }
        } else if is_shared_10_42 || is_usb_link {
            // Typical USB-NCM / point-to-point gadget layout: host holds .2 or .1, device holds .1 or .2.
            for host_byte in [1u8, 2u8] {
                let candidate = Ipv4Addr::new(octets[0], octets[1], octets[2], host_byte);
                if candidate != own_ip {
                    peer_ips.push(candidate);
                }
            }
        } else if is_link_local {
            for candidate in [
                Ipv4Addr::new(octets[0], octets[1], octets[2], 1),
                Ipv4Addr::new(169, 254, 1, 1),
            ] {
                if candidate != own_ip {
                    peer_ips.push(candidate);
                }
            }
        }

        for peer in peer_ips {
            if out.len() >= MAX_DISCOVER_CANDIDATES {
                return out;
            }
            let host = peer.to_string();
            if !seen.insert((host.clone(), 80)) {
                continue;
            }
            if let Ok(valid) = validate_direct_device_http_url(&host) {
                out.push(CandidateTarget {
                    url: valid.normalized_url,
                    host: valid.host,
                    port: valid.port,
                    source: source.clone(),
                    interface: Some(iface.name.clone()),
                    driver: iface.driver.clone(),
                });
            }
        }
    }

    out
}

/// Expands an explicit local IPv4 CIDR block (e.g. `10.42.0.0/29`) into validated candidate URLs,
/// refusing non-local/public blocks and blocks larger than `/28` (16 addresses).
pub fn expand_local_cidr(raw: &str) -> Result<Vec<CandidateTarget>, EspError> {
    let trimmed = raw.trim();
    let (ip_part, prefix_part) = trimmed.split_once('/').ok_or_else(|| {
        EspError::InvalidArg(format!(
            "invalid CIDR {trimmed:?} (expected <ipv4>/<prefix>, e.g. 10.42.0.0/29)"
        ))
    })?;
    let base: Ipv4Addr = ip_part
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid IPv4 address in CIDR {trimmed:?}")))?;
    let prefix: u8 = prefix_part
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid prefix length in CIDR {trimmed:?}")))?;
    if !(28..=32).contains(&prefix) {
        return Err(EspError::InvalidArg(format!(
            "refused CIDR {trimmed:?}: prefix /{prefix} exceeds safe local scan limit (/28..=/32, max {MAX_CIDR_HOSTS} hosts)"
        )));
    }
    if !is_allowed_local_device_ip(IpAddr::V4(base)) {
        return Err(EspError::InvalidArg(format!(
            "refused non-local CIDR {trimmed:?}; only RFC 1918, link-local, or loopback ranges are allowed"
        )));
    }

    let host_bits = 32 - u32::from(prefix);
    let count = 1u32 << host_bits;
    let mask = if host_bits == 32 {
        0
    } else {
        !((1u32 << host_bits) - 1)
    };
    let network = u32::from(base) & mask;

    let mut out = Vec::new();
    for offset in 0..count {
        // For /28../30 skip network (0) and broadcast (count - 1).
        if prefix <= 30 && (offset == 0 || offset == count - 1) {
            continue;
        }
        let ip = Ipv4Addr::from(network | offset);
        if !is_allowed_local_device_ip(IpAddr::V4(ip)) {
            continue;
        }
        let valid = validate_direct_device_http_url(&ip.to_string())?;
        out.push(CandidateTarget {
            url: valid.normalized_url,
            host: valid.host,
            port: valid.port,
            source: format!("cidr:{trimmed}"),
            interface: None,
            driver: None,
        });
    }
    Ok(out)
}

/// Runs passive USB-NCM / local-interface candidate derivation + explicit IP/CIDR validation and
/// probes `GET /v1/health` concurrently across all unique local candidates.
pub fn discover_ui_net_endpoints(
    source: &dyn NetInterfaceSource,
    config: &UiNetDiscoverConfig,
) -> Result<UiNetDiscoverReport, EspError> {
    let timeout = if config.timeout.is_zero() {
        DEFAULT_HTTP_DISCOVER_TIMEOUT
    } else {
        config.timeout
    };

    let mut candidates = Vec::new();
    let mut seen: BTreeSet<(String, u16)> = BTreeSet::new();

    // 1. Validate explicit IPs/URLs fail-closed first.
    for raw in &config.explicit_ips {
        let valid = validate_direct_device_http_url(raw)?;
        if seen.insert((valid.host.clone(), valid.port))
            && candidates.len() < MAX_DISCOVER_CANDIDATES
        {
            candidates.push(CandidateTarget {
                url: valid.normalized_url,
                host: valid.host,
                port: valid.port,
                source: "explicit".into(),
                interface: None,
                driver: None,
            });
        }
    }

    // 2. Validate explicit CIDRs fail-closed.
    for raw in &config.explicit_cidrs {
        for cand in expand_local_cidr(raw)? {
            if seen.insert((cand.host.clone(), cand.port))
                && candidates.len() < MAX_DISCOVER_CANDIDATES
            {
                candidates.push(cand);
            }
        }
    }

    // 3. Scan local USB-NCM / shared / link-local interfaces if enabled.
    let interfaces = if config.scan_host_interfaces {
        source.list_interfaces()?
    } else {
        Vec::new()
    };
    let interfaces_scanned = interfaces.len();
    for cand in candidates_from_interfaces(&interfaces) {
        if seen.insert((cand.host.clone(), cand.port)) && candidates.len() < MAX_DISCOVER_CANDIDATES
        {
            candidates.push(cand);
        }
    }

    let candidates_probed = candidates.len();
    let endpoints = probe_candidates_concurrently(candidates, timeout);

    Ok(UiNetDiscoverReport {
        interfaces_scanned,
        candidates_probed,
        endpoints,
    })
}

fn probe_candidates_concurrently(
    candidates: Vec<CandidateTarget>,
    timeout: Duration,
) -> Vec<DiscoveredUiEndpoint> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let worker_count = candidates.len().min(MAX_PROBE_WORKERS);
    let queue = Arc::new(Mutex::new(candidates.into_iter()));
    let results = Arc::new(Mutex::new(Vec::<DiscoveredUiEndpoint>::new()));

    let mut handles = Vec::with_capacity(worker_count);
    for idx in 0..worker_count {
        let q = Arc::clone(&queue);
        let r = Arc::clone(&results);
        if let Ok(handle) = thread::Builder::new()
            .name(format!("ui-net-probe-{idx}"))
            .spawn(move || {
                loop {
                    let next = q.lock().ok().and_then(|mut it| it.next());
                    let Some(candidate) = next else {
                        break;
                    };
                    if let Some(found) = probe_health_endpoint(&candidate, timeout)
                        && let Ok(mut guard) = r.lock()
                    {
                        guard.push(found);
                    }
                }
            })
        {
            handles.push(handle);
        }
    }
    for h in handles {
        let _ = h.join();
    }

    let mut endpoints = results
        .lock()
        .map(|mut guard| std::mem::take(&mut *guard))
        .unwrap_or_default();
    endpoints.sort_by(|a, b| {
        b.is_mcu_runtime
            .cmp(&a.is_mcu_runtime)
            .then_with(|| a.url.cmp(&b.url))
    });
    endpoints
}

/// Probes a single validated local HTTP candidate via `GET /v1/health`.
#[must_use]
pub fn probe_health_endpoint(
    candidate: &CandidateTarget,
    timeout: Duration,
) -> Option<DiscoveredUiEndpoint> {
    let ip: IpAddr = candidate.host.parse().ok()?;
    if !is_allowed_local_device_ip(ip) {
        return None;
    }
    let addr = SocketAddr::new(ip, candidate.port);
    let started = Instant::now();
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_header = match (ip, candidate.port) {
        (IpAddr::V4(_), 80) => candidate.host.clone(),
        (IpAddr::V4(_), p) => format!("{}:{p}", candidate.host),
        (IpAddr::V6(_), 80) => format!("[{}]", candidate.host),
        (IpAddr::V6(_), p) => format!("[{}]:{p}", candidate.host),
    };
    let request = format!(
        "GET /v1/health HTTP/1.1\r\nHost: {host_header}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).ok()?;
    let _ = stream.flush();

    let mut raw = Vec::with_capacity(512);
    let mut buf = [0u8; 1024];
    loop {
        if raw.len() >= MAX_HEALTH_RESPONSE_BYTES {
            break;
        }
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let take = n.min(MAX_HEALTH_RESPONSE_BYTES - raw.len());
                raw.extend_from_slice(&buf[..take]);
            }
            Err(_) => break,
        }
    }
    let rtt_ms = (started.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;

    let (http_status, headers, body_raw) = parse_http_response(&raw)?;
    if !(200..=299).contains(&http_status) {
        return None;
    }
    let body = if is_chunked_encoding(headers) {
        decode_chunked_body(body_raw)?
    } else {
        body_raw.to_vec()
    };
    let json_val: Value = serde_json::from_slice(&body).ok()?;
    let obj = json_val.as_object()?;

    let service = obj
        .get("service")
        .or_else(|| obj.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let version = obj
        .get("version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let runtime = obj
        .get("runtime")
        .or_else(|| obj.get("target"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let health_ok = obj.get("ok").and_then(Value::as_bool) == Some(true)
        || obj.get("healthy").and_then(Value::as_bool) == Some(true)
        || obj
            .get("status")
            .and_then(Value::as_str)
            .is_some_and(|s| s.eq_ignore_ascii_case("ok") || s.eq_ignore_ascii_case("healthy"));

    if service.is_none() && runtime.is_none() && !health_ok {
        return None;
    }

    let is_mcu_runtime = detect_mcu_runtime(service.as_deref(), runtime.as_deref());

    Some(DiscoveredUiEndpoint {
        url: candidate.url.clone(),
        host: candidate.host.clone(),
        port: candidate.port,
        source: candidate.source.clone(),
        interface: candidate.interface.clone(),
        driver: candidate.driver.clone(),
        rtt_ms,
        http_status,
        service,
        version,
        runtime,
        is_mcu_runtime,
    })
}

fn detect_mcu_runtime(service: Option<&str>, runtime: Option<&str>) -> bool {
    let check = |s: &str| {
        let lower = s.to_ascii_lowercase();
        lower.contains("no_std")
            || lower.contains("nostd")
            || lower.contains("mcu")
            || lower.contains("embassy")
            || lower.contains("freertos")
            || lower.contains("baremetal")
    };
    runtime.is_some_and(check) || service.is_some_and(check)
}

fn parse_http_response(raw: &[u8]) -> Option<(u16, &str, &[u8])> {
    let sep = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&raw[..sep]).ok()?;
    let body = &raw[sep + 4..];
    let status_line = head.lines().next()?;
    let mut parts = status_line.split_whitespace();
    let proto = parts.next()?;
    if !proto.starts_with("HTTP/") {
        return None;
    }
    let code: u16 = parts.next()?.parse().ok()?;
    Some((code, head, body))
}

fn is_chunked_encoding(headers: &str) -> bool {
    headers.lines().skip(1).any(|line| {
        line.split_once(':').is_some_and(|(k, v)| {
            k.trim().eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
        })
    })
}

fn decode_chunked_body(mut raw: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    while !raw.is_empty() {
        let crlf = raw.windows(2).position(|w| w == b"\r\n")?;
        let size_line = std::str::from_utf8(&raw[..crlf]).ok()?.trim();
        let hex_size = size_line.split(';').next()?.trim();
        let size = usize::from_str_radix(hex_size, 16).ok()?;
        raw = &raw[crlf + 2..];
        if size == 0 {
            break;
        }
        if raw.len() < size {
            return None;
        }
        out.extend_from_slice(&raw[..size]);
        raw = &raw[size..];
        if raw.starts_with(b"\r\n") {
            raw = &raw[2..];
        }
    }
    Some(out)
}

/// Parses Linux `/proc/net/route` table contents into a map of `interface -> Vec<gateway_ipv4>`.
#[must_use]
pub fn parse_proc_net_route(contents: &str) -> BTreeMap<String, Vec<String>> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in contents.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        let iface = cols[0];
        let Ok(gw_raw) = u32::from_str_radix(cols[2], 16) else {
            continue;
        };
        if gw_raw == 0 {
            continue;
        }
        // `/proc/net/route` encodes IPv4 addresses in host byte order of the 32-bit in_addr (LE on x86/ARM).
        let bytes = gw_raw.to_ne_bytes();
        let gw_ip = Ipv4Addr::from(bytes);
        if is_allowed_local_device_ip(IpAddr::V4(gw_ip)) {
            let entry = map.entry(iface.to_owned()).or_default();
            let s = gw_ip.to_string();
            if !entry.contains(&s) {
                entry.push(s);
            }
        }
    }
    map
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::BTreeMap;
    use std::ffi::CStr;
    use std::fs;
    use std::net::Ipv4Addr;
    use std::path::Path;

    use crate::EspError;

    use super::{LocalNetInterface, parse_proc_net_route};

    pub(super) fn enumerate_interfaces() -> Result<Vec<LocalNetInterface>, EspError> {
        let route_gateways = fs::read_to_string("/proc/net/route")
            .map(|text| parse_proc_net_route(&text))
            .unwrap_or_default();

        let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
        // SAFETY: `head` is a valid out-pointer for `getifaddrs`.
        if unsafe { libc::getifaddrs(&mut head) } != 0 {
            return Err(EspError::Io(format!(
                "getifaddrs failed: {}",
                std::io::Error::last_os_error()
            )));
        }

        let mut results = Vec::new();
        let mut sysfs_cache: BTreeMap<String, (bool, Option<String>, Option<String>)> =
            BTreeMap::new();

        let mut cur = head;
        while !cur.is_null() {
            // SAFETY: `cur` is a non-null element of the linked list returned by `getifaddrs`.
            let ifa = unsafe { &*cur };
            cur = ifa.ifa_next;

            let flags = ifa.ifa_flags as i32;
            if (flags & libc::IFF_UP) == 0 || (flags & libc::IFF_LOOPBACK) != 0 {
                continue;
            }
            if ifa.ifa_name.is_null() || ifa.ifa_addr.is_null() {
                continue;
            }
            // SAFETY: `ifa_addr` is non-null and aligned to `sockaddr`.
            let family = i32::from(unsafe { (*ifa.ifa_addr).sa_family });
            if family != libc::AF_INET {
                continue;
            }
            // SAFETY: `ifa_name` is a valid NUL-terminated interface name string.
            let Ok(name) = unsafe { CStr::from_ptr(ifa.ifa_name) }.to_str() else {
                continue;
            };
            // SAFETY: `sa_family == AF_INET`, so `ifa_addr` points to a `sockaddr_in`.
            let sin = unsafe { &*(ifa.ifa_addr.cast::<libc::sockaddr_in>()) };
            let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));

            let prefix_len = if !ifa.ifa_netmask.is_null() {
                // SAFETY: `ifa_netmask` is a `sockaddr_in` for an `AF_INET` interface entry.
                let mask_in = unsafe { &*(ifa.ifa_netmask.cast::<libc::sockaddr_in>()) };
                u32::from_be(mask_in.sin_addr.s_addr).count_ones() as u8
            } else {
                24
            };

            let (is_usb, driver, usb_vid_pid) = sysfs_cache
                .entry(name.to_owned())
                .or_insert_with(|| inspect_sysfs_net_device(name))
                .clone();

            let gateways = route_gateways.get(name).cloned().unwrap_or_default();
            results.push(LocalNetInterface {
                name: name.to_owned(),
                ipv4: ip.to_string(),
                prefix_len,
                is_usb,
                driver,
                usb_vid_pid,
                gateways,
            });
        }

        // SAFETY: `head` was returned by `getifaddrs` and is freed exactly once.
        unsafe { libc::freeifaddrs(head) };
        Ok(results)
    }

    fn inspect_sysfs_net_device(ifname: &str) -> (bool, Option<String>, Option<String>) {
        let dev_path = Path::new("/sys/class/net").join(ifname).join("device");
        let Ok(canon) = fs::canonicalize(&dev_path) else {
            return (false, None, None);
        };
        let driver = fs::read_link(canon.join("driver"))
            .ok()
            .and_then(|p| p.file_name().and_then(|s| s.to_str()).map(str::to_owned));

        let mut cur = Some(canon.as_path());
        for _ in 0..6 {
            let Some(dir) = cur else {
                break;
            };
            let vid = fs::read_to_string(dir.join("idVendor")).ok();
            let pid = fs::read_to_string(dir.join("idProduct")).ok();
            if let (Some(v), Some(p)) = (vid, pid) {
                let v = v.trim();
                let p = p.trim();
                if !v.is_empty() && !p.is_empty() {
                    return (true, driver, Some(format!("{v}:{p}")));
                }
            }
            cur = dir.parent();
        }

        let is_usb_driver = driver.as_deref().is_some_and(|d| {
            matches!(
                d,
                "cdc_ncm" | "cdc_ether" | "rndis_host" | "usbnet" | "cdc_eem"
            )
        });
        (is_usb_driver, driver, None)
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[derive(Debug)]
    struct FakeNetSource(Vec<LocalNetInterface>);

    impl NetInterfaceSource for FakeNetSource {
        fn list_interfaces(&self) -> Result<Vec<LocalNetInterface>, EspError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn candidates_from_interfaces_derives_usb_ncm_and_skips_public_or_regular_lan() {
        let ifaces = vec![
            LocalNetInterface {
                name: "enx001122334455".into(),
                ipv4: "10.42.0.2".into(),
                prefix_len: 24,
                is_usb: true,
                driver: Some("cdc_ncm".into()),
                usb_vid_pid: Some("303a:4002".into()),
                gateways: vec![],
            },
            LocalNetInterface {
                name: "usb0".into(),
                ipv4: "169.254.10.2".into(),
                prefix_len: 30,
                is_usb: true,
                driver: Some("rndis_host".into()),
                usb_vid_pid: None,
                gateways: vec![],
            },
            // Non-USB regular LAN interface outside 10.42/16 and 169.254/16 -> skipped.
            LocalNetInterface {
                name: "enp5s0".into(),
                ipv4: "192.168.1.100".into(),
                prefix_len: 24,
                is_usb: false,
                driver: Some("r8169".into()),
                usb_vid_pid: None,
                gateways: vec![],
            },
            // Public IP even if marked USB -> strictly skipped.
            LocalNetInterface {
                name: "wwan0".into(),
                ipv4: "8.8.8.2".into(),
                prefix_len: 24,
                is_usb: true,
                driver: Some("cdc_ncm".into()),
                usb_vid_pid: None,
                gateways: vec![],
            },
        ];

        let cands = candidates_from_interfaces(&ifaces);
        let urls: Vec<&str> = cands.iter().map(|c| c.url.as_str()).collect();
        assert!(urls.contains(&"http://10.42.0.1/"), "{urls:?}");
        assert!(urls.contains(&"http://169.254.10.1/"), "{urls:?}");
        assert!(!urls.iter().any(|u| u.contains("192.168.1.")));
        assert!(!urls.iter().any(|u| u.contains("8.8.8.")));
    }

    #[test]
    fn expand_local_cidr_enforces_local_only_and_prefix_bound() {
        let ok = expand_local_cidr("10.42.0.0/30").unwrap();
        assert_eq!(ok.len(), 2);
        assert_eq!(ok[0].host, "10.42.0.1");
        assert_eq!(ok[1].host, "10.42.0.2");

        // Refuses overly broad subnet (/24) and public ranges.
        assert!(expand_local_cidr("10.42.0.0/24").is_err());
        assert!(expand_local_cidr("8.8.8.0/29").is_err());
        assert!(expand_local_cidr("not-a-cidr").is_err());
    }

    #[test]
    fn discovers_live_loopback_mcu_and_linux_health_endpoints_and_refuses_public_ips() {
        let mcu_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mcu_addr = mcu_listener.local_addr().unwrap();
        let mcu_thread = thread::spawn(move || {
            let (mut conn, _) = mcu_listener.accept().unwrap();
            let mut req = [0u8; 512];
            let _ = conn.read(&mut req);
            let body =
                r#"{"ok":true,"service":"helios-mcu","version":"0.2.0","runtime":"no_std-mcu"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = conn.write_all(resp.as_bytes());
        });

        let host_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let host_addr = host_listener.local_addr().unwrap();
        let host_thread = thread::spawn(move || {
            let (mut conn, _) = host_listener.accept().unwrap();
            let mut req = [0u8; 512];
            let _ = conn.read(&mut req);
            let body = r#"{"status":"ok","service":"helios-engine","version":"1.4.0","runtime":"linux-aarch64"}"#;
            let chunked = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
                body.len(),
                body
            );
            let _ = conn.write_all(chunked.as_bytes());
        });

        let src = FakeNetSource(Vec::new());
        let report = discover_ui_net_endpoints(
            &src,
            &UiNetDiscoverConfig {
                scan_host_interfaces: false,
                explicit_ips: vec![
                    format!("http://{host_addr}/"),
                    format!("http://{mcu_addr}/"),
                ],
                explicit_cidrs: Vec::new(),
                timeout: Duration::from_millis(500),
            },
        )
        .unwrap();

        mcu_thread.join().unwrap();
        host_thread.join().unwrap();

        assert_eq!(report.candidates_probed, 2);
        assert_eq!(report.endpoints.len(), 2);
        // MCU runtime sorts first.
        assert_eq!(report.endpoints[0].service.as_deref(), Some("helios-mcu"));
        assert_eq!(report.endpoints[0].runtime.as_deref(), Some("no_std-mcu"));
        assert!(report.endpoints[0].is_mcu_runtime);
        assert_eq!(
            report.endpoints[1].service.as_deref(),
            Some("helios-engine")
        );
        assert!(!report.endpoints[1].is_mcu_runtime);

        // Public IP is refused fail-closed before any socket is opened.
        let refused = discover_ui_net_endpoints(
            &src,
            &UiNetDiscoverConfig {
                scan_host_interfaces: false,
                explicit_ips: vec!["http://8.8.8.8/".into()],
                explicit_cidrs: Vec::new(),
                timeout: Duration::from_millis(100),
            },
        );
        assert!(refused.is_err());
    }
}
