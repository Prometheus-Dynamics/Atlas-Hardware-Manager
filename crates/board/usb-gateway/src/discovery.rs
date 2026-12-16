//! Discovery file (`~/.local/state/atlas/gateway.json`) for the active local Orion/USB gateway.
//!
//! Lets the unified `atlas` CLI, `orion` CLI, and local tooling discover whichever Atlas process
//! (Desktop app, `atlas gateway`, or `atlas tunnel`) currently hosts USB-attached devices on this
//! workstation without requiring a separate background daemon.

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// One attached USB serial port recorded in the gateway discovery snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveryPort {
    pub path: String,
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
}

/// On-disk record written to `gateway.json` while a gateway or tunnel is running.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveryRecord {
    pub version: u32,
    /// Loopback `orion+tcp://127.0.0.1:<port>` URL reachable from local processes.
    pub url: String,
    /// Socket address the listener actually bound to (`127.0.0.1:<port>` or `0.0.0.0:<port>`).
    pub bind: String,
    pub port: u16,
    pub lan: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lan_urls: Vec<String>,
    /// Process ID that owns this record.
    pub pid: u32,
    /// Short owner tag: `atlas-app`, `atlas-cli`, or `atlas-tunnel`.
    pub owner: String,
    pub started_at_ms: u64,
    /// Remote upstream address when `owner == "atlas-tunnel"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<DiscoveryPort>,
}

/// Current schema version for `gateway.json`.
pub const DISCOVERY_VERSION: u32 = 1;

/// Default discovery path: `$XDG_STATE_HOME/atlas/gateway.json` or `$HOME/.local/state/atlas/gateway.json`.
#[must_use]
pub fn default_discovery_path() -> Option<PathBuf> {
    if let Some(root) = std::env::var_os("ATLAS_STATE_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(root).join("gateway.json"));
    }
    if let Some(xdg) = std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("atlas").join("gateway.json"));
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())?;
    Some(
        PathBuf::from(home)
            .join(".local")
            .join("state")
            .join("atlas")
            .join("gateway.json"),
    )
}

/// Atomically writes `record` to `path` via a per-PID temporary file and rename.
pub fn write_discovery(path: &Path, record: &DiscoveryRecord) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("gateway.json");
    let tmp = path.with_file_name(format!(".{file_name}.{}.tmp", std::process::id()));
    let bytes = serde_json::to_vec_pretty(record).map_err(io::Error::other)?;
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// Removes `path` only if it still belongs to `owner_pid`, avoiding races with a newer host.
pub fn remove_if_owned(path: &Path, owner_pid: u32) {
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let Ok(record) = serde_json::from_slice::<DiscoveryRecord>(&bytes) else {
        return;
    };
    if record.pid == owner_pid {
        let _ = std::fs::remove_file(path);
    }
}

/// Reads a discovery record from `path` without checking whether the host is still alive.
#[must_use]
pub fn read_discovery(path: &Path) -> Option<DiscoveryRecord> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Reads `path` and verifies that the owning process is still alive and its local port answers.
/// Returns `None` if the file is missing, unreadable, or stale.
#[must_use]
pub fn discover_live(path: &Path) -> Option<DiscoveryRecord> {
    let record = read_discovery(path)?;
    if !pid_alive(record.pid) {
        return None;
    }
    let probe = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), record.port);
    if TcpStream::connect_timeout(&probe, Duration::from_millis(250)).is_err() {
        return None;
    }
    Some(record)
}

fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    if pid == std::process::id() {
        return true;
    }
    #[cfg(target_os = "linux")]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }
    #[cfg(not(target_os = "linux"))]
    {
        // On non-Linux hosts, fall through to the TCP liveness probe in `discover_live`.
        true
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    fn sample(port: u16, pid: u32) -> DiscoveryRecord {
        DiscoveryRecord {
            version: DISCOVERY_VERSION,
            url: format!("orion+tcp://127.0.0.1:{port}"),
            bind: format!("127.0.0.1:{port}"),
            port,
            lan: false,
            lan_urls: Vec::new(),
            pid,
            owner: "atlas-app".into(),
            started_at_ms: 1234,
            upstream: None,
            ports: Vec::new(),
        }
    }

    #[test]
    fn write_discover_live_and_owned_cleanup_work() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gateway.json");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let me = std::process::id();
        let record = sample(port, me);
        write_discovery(&path, &record).unwrap();

        let live = discover_live(&path).expect("live record");
        assert_eq!(live, record);

        // Removing with another PID leaves the file intact.
        remove_if_owned(&path, me.wrapping_add(1));
        assert!(path.exists());

        // Removing with our PID deletes it cleanly.
        remove_if_owned(&path, me);
        assert!(!path.exists());
    }

    #[test]
    fn stale_port_or_dead_pid_is_not_reported_live() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gateway.json");
        // Bind and immediately drop so the port refuses connections.
        let port = {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        write_discovery(&path, &sample(port, std::process::id())).unwrap();
        assert!(discover_live(&path).is_none());

        // Dead PID with a live port is also rejected on Linux.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let live_port = listener.local_addr().unwrap().port();
        write_discovery(&path, &sample(live_port, u32::MAX)).unwrap();
        #[cfg(target_os = "linux")]
        assert!(discover_live(&path).is_none());
    }
}
