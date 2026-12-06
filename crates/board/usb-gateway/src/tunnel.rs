//! Async bidirectional TCP tunnel to a remote Orion/USB gateway.
//!
//! Lets `atlas tunnel <remote-orion-addr>` expose a remote workstation's built-in gateway on a
//! local port (default `127.0.0.1:9210`) and publish it via `~/.local/state/atlas/gateway.json`
//! so local `atlas` CLI and `orion` CLI sessions connect transparently.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::Serialize;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

use crate::discovery::{DISCOVERY_VERSION, DiscoveryRecord, remove_if_owned, write_discovery};
use crate::{DEFAULT_PORT, lan_urls_for_port, now_ms};

/// Configuration for [`Tunnel::start`].
#[derive(Clone, Debug)]
pub struct TunnelConfig {
    /// Local address to listen on (default `127.0.0.1:9210`).
    pub listen: SocketAddr,
    /// Remote Orion gateway endpoint (`host:port`, parsed from `orion+tcp://host:port` or `host[:port]`).
    pub remote: String,
    /// Optional discovery file path (`gateway.json`) updated while the tunnel runs.
    pub discovery_path: Option<PathBuf>,
}

/// Snapshot of a running [`Tunnel`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TunnelStatus {
    pub bind: String,
    pub port: u16,
    pub lan: bool,
    pub url: String,
    pub lan_urls: Vec<String>,
    pub upstream: String,
    pub active_connections: usize,
    pub total_connections: usize,
    pub started_at_ms: u64,
}

/// Parses an Orion gateway address (`orion+tcp://host:port`, `host:port`, or bare `host`)
/// into a `(host_port, canonical_url)` pair, defaulting bare hosts to [`DEFAULT_PORT`].
///
/// # Errors
///
/// Returns plain words if the address is empty, carries an unsupported scheme, or has an invalid port.
pub fn parse_remote_target(raw: &str) -> Result<(String, String), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("remote gateway address cannot be empty".into());
    }
    let body = if let Some(rest) = trimmed.strip_prefix("orion+tcp://") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("tcp://") {
        rest
    } else if trimmed.contains("://") {
        return Err(format!(
            "unsupported scheme in `{trimmed}`: expected `orion+tcp://host:port` or `host:port`"
        ));
    } else {
        trimmed
    };
    let body = body.trim_end_matches('/');
    if body.is_empty() {
        return Err(format!("missing host in `{trimmed}`"));
    }

    // Handle bracketed IPv6 `[::1]:9210` or `[::1]`.
    if let Some(rest) = body.strip_prefix('[') {
        let Some((host, after)) = rest.split_once(']') else {
            return Err(format!("unclosed IPv6 bracket in `{trimmed}`"));
        };
        let port = if after.is_empty() {
            DEFAULT_PORT
        } else if let Some(p) = after.strip_prefix(':') {
            p.parse::<u16>()
                .map_err(|_| format!("invalid port `{p}` in `{trimmed}`"))?
        } else {
            return Err(format!("unexpected trailing text `{after}` in `{trimmed}`"));
        };
        let host_port = format!("[{host}]:{port}");
        return Ok((host_port.clone(), format!("orion+tcp://{host_port}")));
    }

    let (host, port) = match body.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => {
            let port = p
                .parse::<u16>()
                .map_err(|_| format!("invalid port `{p}` in `{trimmed}`"))?;
            (h, port)
        }
        _ => (body, DEFAULT_PORT),
    };
    if host.is_empty() {
        return Err(format!("missing host in `{trimmed}`"));
    }
    if port == 0 {
        return Err(format!("port in `{trimmed}` must be between 1 and 65535"));
    }
    let host_port = format!("{host}:{port}");
    Ok((host_port.clone(), format!("orion+tcp://{host_port}")))
}

/// Running local-to-remote TCP tunnel for an Orion/USB gateway.
pub struct Tunnel {
    local_addr: SocketAddr,
    upstream_url: String,
    started_at_ms: u64,
    active: Arc<AtomicUsize>,
    total: Arc<AtomicUsize>,
    discovery_path: Option<PathBuf>,
    pid: u32,
    stop_tx: watch::Sender<bool>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl std::fmt::Debug for Tunnel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tunnel")
            .field("local_addr", &self.local_addr)
            .field("upstream_url", &self.upstream_url)
            .finish_non_exhaustive()
    }
}

impl Tunnel {
    /// Binds the local listener and spawns the async forwarding accept loop.
    ///
    /// # Errors
    ///
    /// Returns plain words if the remote target is invalid or the local port cannot be bound.
    pub async fn start(config: TunnelConfig) -> Result<Self, String> {
        let (remote_host_port, upstream_url) = parse_remote_target(&config.remote)?;
        let listener = TcpListener::bind(config.listen).await.map_err(|error| {
            format!(
                "could not bind tunnel listener on {}: {error}",
                config.listen
            )
        })?;
        let local_addr = listener
            .local_addr()
            .map_err(|error| format!("could not read tunnel listener address: {error}"))?;
        let started_at_ms = now_ms();
        let pid = std::process::id();
        let lan = !local_addr.ip().is_loopback();
        let url = format!("orion+tcp://127.0.0.1:{}", local_addr.port());
        let lan_urls = if lan {
            lan_urls_for_port(local_addr.port())
        } else {
            Vec::new()
        };

        if let Some(path) = &config.discovery_path {
            let record = DiscoveryRecord {
                version: DISCOVERY_VERSION,
                url: url.clone(),
                bind: local_addr.to_string(),
                port: local_addr.port(),
                lan,
                lan_urls,
                pid,
                owner: "atlas-tunnel".into(),
                started_at_ms,
                upstream: Some(upstream_url.clone()),
                ports: Vec::new(),
            };
            let _ = write_discovery(path, &record);
        }

        let active = Arc::new(AtomicUsize::new(0));
        let total = Arc::new(AtomicUsize::new(0));
        let (stop_tx, mut stop_rx) = watch::channel(false);
        let active_bg = Arc::clone(&active);
        let total_bg = Arc::clone(&total);

        let task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    changed = stop_rx.changed() => {
                        if changed.is_err() || *stop_rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        let Ok((mut inbound, _peer)) = accepted else {
                            continue;
                        };
                        let _ = inbound.set_nodelay(true);
                        let target = remote_host_port.clone();
                        let active_conn = Arc::clone(&active_bg);
                        total_bg.fetch_add(1, Ordering::Relaxed);
                        active_conn.fetch_add(1, Ordering::Relaxed);
                        tokio::spawn(async move {
                            if let Ok(mut outbound) = TcpStream::connect(&target).await {
                                let _ = outbound.set_nodelay(true);
                                let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
                            }
                            active_conn.fetch_sub(1, Ordering::Relaxed);
                        });
                    }
                }
            }
        });

        Ok(Self {
            local_addr,
            upstream_url,
            started_at_ms,
            active,
            total,
            discovery_path: config.discovery_path,
            pid,
            stop_tx,
            task: Some(task),
        })
    }

    /// Current live tunnel status snapshot.
    #[must_use]
    pub fn status(&self) -> TunnelStatus {
        let lan = !self.local_addr.ip().is_loopback();
        TunnelStatus {
            bind: self.local_addr.to_string(),
            port: self.local_addr.port(),
            lan,
            url: format!("orion+tcp://127.0.0.1:{}", self.local_addr.port()),
            lan_urls: if lan {
                lan_urls_for_port(self.local_addr.port())
            } else {
                Vec::new()
            },
            upstream: self.upstream_url.clone(),
            active_connections: self.active.load(Ordering::Relaxed),
            total_connections: self.total.load(Ordering::Relaxed),
            started_at_ms: self.started_at_ms,
        }
    }

    /// The bound local socket address.
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Stops the tunnel accept loop and removes its discovery file if still owned.
    pub async fn stop(mut self) {
        let _ = self.stop_tx.send(true);
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
        if let Some(path) = self.discovery_path.take() {
            remove_if_owned(&path, self.pid);
        }
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(true);
        if let Some(task) = self.task.take() {
            task.abort();
        }
        if let Some(path) = self.discovery_path.take() {
            remove_if_owned(&path, self.pid);
        }
    }
}

/// Default local listen socket for a tunnel (`127.0.0.1:port` or `0.0.0.0:port`).
#[must_use]
pub const fn default_listen_addr(port: u16, lan: bool) -> SocketAddr {
    if lan {
        SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port)
    } else {
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port)
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;
    use crate::discovery::discover_live;

    #[test]
    fn parse_remote_target_handles_schemes_ports_and_errors() {
        assert_eq!(
            parse_remote_target("orion+tcp://192.168.1.50:9210").unwrap(),
            (
                "192.168.1.50:9210".into(),
                "orion+tcp://192.168.1.50:9210".into()
            )
        );
        assert_eq!(
            parse_remote_target("workstation.local").unwrap(),
            (
                "workstation.local:9210".into(),
                "orion+tcp://workstation.local:9210".into()
            )
        );
        assert_eq!(
            parse_remote_target("10.0.0.5:9222").unwrap(),
            ("10.0.0.5:9222".into(), "orion+tcp://10.0.0.5:9222".into())
        );
        assert_eq!(
            parse_remote_target("[::1]:9215").unwrap(),
            ("[::1]:9215".into(), "orion+tcp://[::1]:9215".into())
        );
        assert!(parse_remote_target("").is_err());
        assert!(parse_remote_target("http://10.0.0.5:9210").is_err());
        assert!(parse_remote_target("10.0.0.5:0").is_err());
    }

    #[tokio::test]
    async fn tunnel_forwards_bytes_bidirectionally_and_publishes_discovery() {
        let echo = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let echo_addr = echo.local_addr().unwrap();
        let echo_task = tokio::spawn(async move {
            while let Ok((mut sock, _)) = echo.accept().await {
                let mut buf = [0u8; 32];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                if n > 0 {
                    let _ = sock.write_all(&buf[..n]).await;
                    break;
                }
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let disc = dir.path().join("gateway.json");
        let tunnel = Tunnel::start(TunnelConfig {
            listen: default_listen_addr(0, false),
            remote: format!("orion+tcp://{echo_addr}"),
            discovery_path: Some(disc.clone()),
        })
        .await
        .expect("tunnel started");

        let live = discover_live(&disc).expect("tunnel discovery live");
        assert_eq!(live.owner, "atlas-tunnel");
        assert_eq!(live.port, tunnel.local_addr().port());
        assert_eq!(
            live.upstream.as_deref(),
            Some(format!("orion+tcp://{echo_addr}").as_str())
        );

        let mut client = TcpStream::connect(tunnel.local_addr()).await.unwrap();
        client.write_all(b"hello-orion").await.unwrap();
        let mut reply = [0u8; 11];
        client.read_exact(&mut reply).await.unwrap();
        assert_eq!(&reply, b"hello-orion");

        tunnel.stop().await;
        let _ = echo_task.await;
        assert!(!disc.exists());
    }
}
