//! Built-in Orion/USB gateway shared by Atlas Desktop (`atlas-app`) and the unified `atlas` CLI.
//!
//! Runs Orion's in-process [`orion::local_server::LocalServer`] with serial-port device hosting
//! on a stable, configurable TCP port (default `127.0.0.1:9210`, with opt-in LAN sharing on
//! `0.0.0.0:<port>`). Writes a PID-owned discovery file (`~/.local/state/atlas/gateway.json`) so
//! local CLI tools and remote hosts can reach USB-attached boards without a separate daemon.

pub mod discovery;
pub mod rejoin;
pub mod tunnel;

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use orion::local_server::{
    CommSecurity, LocalServer, LocalServerConfig, PortSource, PortState, PortStatus, PortsConfig,
};
use serde::Serialize;

use crate::discovery::{
    DISCOVERY_VERSION, DiscoveryPort, DiscoveryRecord, remove_if_owned, write_discovery,
};

/// Stable default TCP port for Atlas's built-in Orion/USB gateway.
pub const DEFAULT_PORT: u16 = 9210;

/// Valid non-privileged port range offered in configuration.
pub const PORT_RANGE: std::ops::RangeInclusive<u16> = 1024..=65535;

/// Configuration for [`UsbGateway::start`] and [`UsbGateway::reconfigure`].
#[derive(Clone, Debug)]
pub struct GatewayConfig {
    /// Requested port (`DEFAULT_PORT` = `9210`; `0` picks an ephemeral port).
    pub port: u16,
    /// When `false` (default), binds strictly to `127.0.0.1`. When `true`, binds `0.0.0.0` so
    /// other machines on the LAN can connect via `orion+tcp://<host>:<port>`.
    pub lan: bool,
    /// Optional explicit IP override (when set, overrides `lan` bind IP).
    pub bind_ip: Option<IpAddr>,
    /// When `true` and the requested port is busy, falls back to an ephemeral port on the same IP
    /// instead of failing to host local USB devices.
    pub fallback_ephemeral: bool,
    /// Optional discovery file path (`~/.local/state/atlas/gateway.json`).
    pub discovery_path: Option<PathBuf>,
    /// Optional serial baud rate override for USB-to-UART bridges (CDC-ACM ignores baud).
    /// When `None`, reads `ATLAS_SERIAL_BAUD` from the environment or uses Orion's default.
    pub baud: Option<u32>,
    /// Owner label written to `gateway.json` (`atlas-app` or `atlas-cli`).
    pub owner: String,
}

impl Default for GatewayConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            lan: false,
            bind_ip: None,
            fallback_ephemeral: false,
            discovery_path: None,
            baud: None,
            owner: "atlas".into(),
        }
    }
}

impl GatewayConfig {
    /// Target bind socket address derived from `bind_ip`, `lan`, and `port`.
    #[must_use]
    pub fn socket_addr(&self) -> SocketAddr {
        let ip = self.bind_ip.unwrap_or(if self.lan {
            IpAddr::V4(Ipv4Addr::UNSPECIFIED)
        } else {
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        });
        SocketAddr::new(ip, self.port)
    }
}

/// Live status snapshot of the built-in Orion/USB gateway.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GatewayStatus {
    pub running: bool,
    pub bind: String,
    pub port: u16,
    pub requested_port: u16,
    pub lan: bool,
    /// Loopback Orion URL (`orion+tcp://127.0.0.1:<port>`) for local clients.
    pub url: Option<String>,
    /// Reachable LAN `orion+tcp://<ip>:<port>` URLs when `lan` is enabled.
    pub lan_urls: Vec<String>,
    pub clients: usize,
    pub serving_devices: usize,
    pub started_at_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discovery_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

/// Milliseconds since the Unix epoch.
#[must_use]
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Best-effort non-loopback local IPv4 addresses formatted as `orion+tcp://<ip>:<port>`.
///
/// Uses kernel route lookups on UDP sockets (no packets transmitted) so it requires zero extra
/// crates and works across Linux, macOS, and Windows.
#[must_use]
pub fn lan_urls_for_port(port: u16) -> Vec<String> {
    let mut ips = BTreeSet::new();
    for probe in [
        "10.255.255.255:80",
        "172.16.0.1:80",
        "192.168.1.1:80",
        "192.0.2.1:80",
    ] {
        let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else {
            continue;
        };
        if sock.connect(probe).is_ok()
            && let Ok(addr) = sock.local_addr()
            && let IpAddr::V4(v4) = addr.ip()
            && !v4.is_loopback()
            && !v4.is_unspecified()
        {
            ips.insert(v4);
        }
    }
    if ips.is_empty() {
        vec![format!("orion+tcp://0.0.0.0:{port}")]
    } else {
        ips.into_iter()
            .map(|ip| format!("orion+tcp://{ip}:{port}"))
            .collect()
    }
}

/// Built-in Orion/USB gateway owning an in-process [`LocalServer`] and its `gateway.json` record.
pub struct UsbGateway {
    server: Option<LocalServer>,
    source: Option<PortSource>,
    config: GatewayConfig,
    bound: Option<SocketAddr>,
    started_at_ms: Option<u64>,
    note: Option<String>,
    last_error: Option<String>,
    pid: u32,
    /// The ports that served a board, listened to again while left alone ([`rejoin`]).
    rejoin: std::sync::Mutex<rejoin::Rejoin>,
}

impl std::fmt::Debug for UsbGateway {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UsbGateway")
            .field("bound", &self.bound)
            .field("lan", &self.config.lan)
            .field("last_error", &self.last_error)
            .finish_non_exhaustive()
    }
}

impl UsbGateway {
    /// Inert gateway that opens no socket and touches no USB serial port.
    #[must_use]
    pub fn inactive(config: GatewayConfig) -> Self {
        Self {
            server: None,
            source: None,
            config,
            bound: None,
            started_at_ms: None,
            note: None,
            last_error: None,
            pid: std::process::id(),
            rejoin: std::sync::Mutex::default(),
        }
    }

    /// Starts the in-process Orion/USB gateway on `config.socket_addr()`.
    #[must_use]
    pub fn start(source: PortSource, config: GatewayConfig) -> Self {
        let rejoin = rejoin::Rejoin::new(
            config
                .discovery_path
                .as_deref()
                .map(rejoin::Rejoin::file_beside),
        );
        let mut gw = Self {
            server: None,
            source: Some(source),
            config,
            bound: None,
            started_at_ms: None,
            note: None,
            last_error: None,
            pid: std::process::id(),
            rejoin: std::sync::Mutex::new(rejoin),
        };
        gw.start_current();
        gw
    }

    fn start_current(&mut self) {
        let Some(source) = self.source.clone() else {
            return;
        };
        let requested = self.config.socket_addr();
        let configured_baud = self.config.baud.or_else(|| {
            std::env::var("ATLAS_SERIAL_BAUD")
                .ok()
                .and_then(|v| v.trim().parse::<u32>().ok())
                .filter(|&b| b >= 9_600)
        });
        let make_cfg = |peer_listen: SocketAddr, src: PortSource| {
            let mut ports = PortsConfig {
                source: src,
                ..PortsConfig::default()
            };
            if let Some(baud) = configured_baud {
                ports.baud = baud;
            }
            LocalServerConfig {
                peer_listen,
                ws_listen: None,
                mdns: false,
                nt4: None,
                // Bench/local workstation USB gateway: loopback by default, opt-in LAN share.
                security: CommSecurity::Off,
                devices: Some(ports),
                ..LocalServerConfig::default()
            }
        };

        match LocalServer::start(make_cfg(requested, source.clone())) {
            Ok(server) => {
                let bound = server.peer_addr();
                self.server = Some(server);
                self.bound = Some(bound);
                self.started_at_ms = Some(now_ms());
                self.note = None;
                self.last_error = None;
                self.sync_discovery();
            }
            Err(first_error) if self.config.fallback_ephemeral && requested.port() != 0 => {
                let fallback_addr = SocketAddr::new(requested.ip(), 0);
                match LocalServer::start(make_cfg(fallback_addr, source)) {
                    Ok(server) => {
                        let bound = server.peer_addr();
                        self.server = Some(server);
                        self.bound = Some(bound);
                        self.started_at_ms = Some(now_ms());
                        self.note = Some(format!(
                            "Port {} was already in use ({first_error}); listening on {} instead.",
                            requested.port(),
                            bound
                        ));
                        self.last_error = None;
                        self.sync_discovery();
                    }
                    Err(error) => {
                        self.server = None;
                        self.bound = None;
                        self.started_at_ms = None;
                        self.note = None;
                        self.last_error = Some(format!(
                            "the devices on USB serial ports are not listened to: {error}"
                        ));
                    }
                }
            }
            Err(error) => {
                self.server = None;
                self.bound = None;
                self.started_at_ms = None;
                self.note = None;
                self.last_error = Some(format!(
                    "could not start Orion/USB gateway on {requested}: {error}"
                ));
            }
        }
    }

    /// Rebinds the gateway to a new port and/or LAN setting.
    ///
    /// If binding the new address fails while an earlier server was running, returns an error and
    /// restarts the previous configuration so attached USB boards are never left orphaned.
    ///
    /// # Errors
    ///
    /// Returns plain words if the new socket address cannot be bound.
    pub fn reconfigure(&mut self, port: u16, lan: bool) -> Result<GatewayStatus, String> {
        if port != 0 && !PORT_RANGE.contains(&port) {
            return Err(format!(
                "port {port} is outside the allowed range {}–{}",
                PORT_RANGE.start(),
                PORT_RANGE.end()
            ));
        }
        let prev_cfg = self.config.clone();
        let was_running = self.server.is_some();

        // Drop the current listener first so rebinding the same port (127.0.0.1 <-> 0.0.0.0) succeeds.
        self.server = None;
        self.bound = None;

        self.config.port = port;
        self.config.lan = lan;
        self.config.bind_ip = None;
        // Explicit user reconfiguration never silently falls back to a random port.
        self.config.fallback_ephemeral = false;

        if self.source.is_none() {
            // Inactive/sim mode: record desired config cleanly without binding a real socket.
            self.last_error = None;
            return Ok(self.status());
        }

        self.start_current();
        if self.server.is_some() {
            self.config.fallback_ephemeral = prev_cfg.fallback_ephemeral;
            Ok(self.status())
        } else {
            let err = self
                .last_error
                .clone()
                .unwrap_or_else(|| "could not start Orion/USB gateway".into());
            // Restore previous working listener if we had one.
            self.config = prev_cfg;
            if was_running {
                self.start_current();
                self.last_error = Some(err.clone());
            }
            Err(err)
        }
    }

    /// Loopback Orion address (`orion+tcp://127.0.0.1:<port>`) for local clients, when running.
    #[must_use]
    pub fn local_connect_url(&self) -> Option<String> {
        self.bound
            .map(|addr| format!("orion+tcp://127.0.0.1:{}", addr.port()))
    }

    /// Actual bound socket address, when running.
    #[must_use]
    pub fn bound_addr(&self) -> Option<SocketAddr> {
        self.bound
    }

    /// Current port statuses reported by Orion's serial-port manager.
    #[must_use]
    pub fn device_ports(&self) -> Vec<PortStatus> {
        self.server
            .as_ref()
            .map_or_else(Vec::new, LocalServer::device_ports)
    }

    /// Releases `path` so a flasher can open the serial port exclusively.
    pub fn release_port(&self, path: PathBuf) -> bool {
        self.server
            .as_ref()
            .is_some_and(|server| server.release_port(path))
    }

    /// Resumes listening on `path` after a flash completes.
    pub fn listen_again(&self, path: PathBuf) -> bool {
        self.server
            .as_ref()
            .is_some_and(|server| server.listen_again(path))
    }

    /// Listens again to each port that served a board and is left alone ([`rejoin`]); call it as the ports are
    /// read (each half second). Returns the ports it listened to again for the first time since each last served
    /// a board (to log once, not each retry).
    pub fn tend(&self) -> Vec<PathBuf> {
        let Some(server) = &self.server else {
            return Vec::new();
        };
        let ports = server.device_ports();
        let due = self
            .rejoin
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .due(&ports, std::time::Instant::now());
        let mut first = Vec::new();
        for (path, new) in due {
            server.listen_again(path.clone());
            if new {
                first.push(path);
            }
        }
        first
    }

    /// Writes the latest gateway endpoint and attached port list to `discovery_path` if configured.
    pub fn sync_discovery(&self) {
        let Some(path) = &self.config.discovery_path else {
            return;
        };
        let Some(bound) = self.bound else {
            return;
        };
        let lan = !bound.ip().is_loopback();
        let url = format!("orion+tcp://127.0.0.1:{}", bound.port());
        let lan_urls = if lan {
            lan_urls_for_port(bound.port())
        } else {
            Vec::new()
        };
        let ports: Vec<DiscoveryPort> = self
            .device_ports()
            .into_iter()
            .map(|p| {
                let (state, device) = match p.state {
                    PortState::Listening => ("listening", None),
                    PortState::Serving { device } => ("serving", Some(device)),
                    PortState::LeftAlone { .. } => ("left_alone", None),
                    PortState::Waiting { .. } => ("waiting", None),
                    PortState::Released => ("released", None),
                };
                DiscoveryPort {
                    path: p.path.display().to_string(),
                    state: state.into(),
                    device,
                    product: p.usb.as_ref().and_then(|u| u.product.clone()),
                    serial: p.usb.as_ref().and_then(|u| u.serial.clone()),
                }
            })
            .collect();
        let record = DiscoveryRecord {
            version: DISCOVERY_VERSION,
            url,
            bind: bound.to_string(),
            port: bound.port(),
            lan,
            lan_urls,
            pid: self.pid,
            owner: self.config.owner.clone(),
            started_at_ms: self.started_at_ms.unwrap_or_else(now_ms),
            upstream: None,
            ports,
        };
        let _ = write_discovery(path, &record);
    }

    /// Current live status snapshot for UI / CLI display.
    #[must_use]
    pub fn status(&self) -> GatewayStatus {
        let ports = self.device_ports();
        let serving_devices = ports
            .iter()
            .filter(|p| matches!(p.state, PortState::Serving { .. }))
            .count();
        let discovery_path = self
            .config
            .discovery_path
            .as_ref()
            .map(|p| p.display().to_string());
        if let (Some(server), Some(bound)) = (&self.server, self.bound) {
            let lan = !bound.ip().is_loopback();
            GatewayStatus {
                running: true,
                bind: bound.to_string(),
                port: bound.port(),
                requested_port: self.config.port,
                lan,
                url: Some(format!("orion+tcp://127.0.0.1:{}", bound.port())),
                lan_urls: if lan {
                    lan_urls_for_port(bound.port())
                } else {
                    Vec::new()
                },
                clients: server.orion_clients().len(),
                serving_devices,
                started_at_ms: self.started_at_ms,
                discovery_path,
                note: self.note.clone(),
                last_error: self.last_error.clone(),
            }
        } else {
            let desired = self.config.socket_addr();
            GatewayStatus {
                running: false,
                bind: desired.to_string(),
                port: desired.port(),
                requested_port: self.config.port,
                lan: self.config.lan,
                url: None,
                lan_urls: Vec::new(),
                clients: 0,
                serving_devices: 0,
                started_at_ms: None,
                discovery_path,
                note: self.note.clone(),
                last_error: self.last_error.clone(),
            }
        }
    }

    /// Last startup or reconfiguration error, if any.
    #[must_use]
    pub fn problem(&self) -> Option<&str> {
        self.last_error.as_deref()
    }
}

impl Drop for UsbGateway {
    fn drop(&mut self) {
        self.server = None;
        if let Some(path) = &self.config.discovery_path {
            remove_if_owned(path, self.pid);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::discovery::discover_live;

    #[test]
    fn start_reconfigure_lan_and_cleanup_discovery() {
        let dir = tempfile::tempdir().unwrap();
        let disc = dir.path().join("gateway.json");
        let source = PortSource::Listed(Arc::new(Vec::new));
        let mut gw = UsbGateway::start(
            source,
            GatewayConfig {
                port: 0,
                lan: false,
                bind_ip: None,
                fallback_ephemeral: true,
                discovery_path: Some(disc.clone()),
                baud: None,
                owner: "atlas-app".into(),
            },
        );
        let st = gw.status();
        assert!(st.running, "{st:?}");
        assert!(!st.lan);
        assert!(st.bind.starts_with("127.0.0.1:"));
        assert!(
            st.url
                .as_deref()
                .unwrap()
                .starts_with("orion+tcp://127.0.0.1:")
        );

        let live = discover_live(&disc).expect("discovery file live");
        assert_eq!(live.port, st.port);
        assert!(!live.lan);

        // Toggle LAN share on an ephemeral port (0 picks an open port on 0.0.0.0).
        let lan_st = gw.reconfigure(0, true).expect("reconfigure to LAN");
        assert!(lan_st.running);
        assert!(lan_st.lan);
        assert!(lan_st.bind.starts_with("0.0.0.0:"));
        assert!(!lan_st.lan_urls.is_empty());

        let live_lan = discover_live(&disc).expect("LAN discovery file live");
        assert!(live_lan.lan);
        assert_eq!(live_lan.port, lan_st.port);

        // Dropping removes the owned discovery file.
        drop(gw);
        assert!(!disc.exists());
    }
}
