//! `atlas gateway` and `atlas tunnel` subcommands, built on the shared [`atlas_usb_gateway`] crate.
//!
//! - `atlas gateway [--port <9210>] [--lan] [--bind <ip:port>] [--json]` hosts local USB-serial
//!   boards over Orion in-process (same engine as Atlas Desktop), writing
//!   `~/.local/state/atlas/gateway.json` and cleaning it up on exit.
//! - `atlas gateway status [--json]` reads the live local gateway discovery record.
//! - `atlas tunnel <remote-orion-addr> [--port <9210>] [--lan] [--listen <ip:port>] [--json]`
//!   forwards a remote Atlas gateway to a local port and publishes it in `gateway.json`.

use std::io::Write;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use atlas_usb_gateway::discovery::{default_discovery_path, discover_live};
use atlas_usb_gateway::tunnel::{Tunnel, TunnelConfig, default_listen_addr};
use atlas_usb_gateway::{DEFAULT_PORT, GatewayConfig, PORT_RANGE, UsbGateway};
use orion::local_server::{PortSource, PortState};
use serde_json::json;

const GATEWAY_USAGE: &str = "usage:
  atlas gateway [--port <9210>] [--lan] [--bind <ip:port>] [--json]
      Host USB-attached serial boards over Orion (default 127.0.0.1:9210; --lan binds 0.0.0.0).
  atlas gateway status [--json]
      Show the active local Atlas Orion/USB gateway (from ~/.local/state/atlas/gateway.json).";

const TUNNEL_USAGE: &str = "usage:
  atlas tunnel <remote-orion-addr> [--port <9210>] [--lan] [--listen <ip:port>] [--json]
      Tunnel a remote Atlas Orion/USB gateway (e.g. orion+tcp://host:9210) to a local port.";

/// Parsed `atlas gateway` invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GatewayCmd {
    Status {
        json: bool,
    },
    Serve {
        port: u16,
        lan: bool,
        bind_ip: Option<IpAddr>,
        json: bool,
    },
}

/// Parsed `atlas tunnel` invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TunnelCmd {
    pub remote: String,
    pub listen: SocketAddr,
    pub json: bool,
}

/// Parses arguments after `atlas gateway`.
///
/// # Errors
///
/// Empty error string requests help; non-empty error string names the usage error.
pub fn parse_gateway(args: &[String]) -> Result<GatewayCmd, String> {
    let mut it = args.iter().peekable();
    let is_status = matches!(it.peek().map(|s| s.as_str()), Some("status"));
    if is_status {
        it.next();
        let mut json_out = false;
        for arg in it {
            match arg.as_str() {
                "--json" => json_out = true,
                "-h" | "--help" => return Err(String::new()),
                other => {
                    return Err(format!(
                        "unknown option {other:?} for `atlas gateway status`"
                    ));
                }
            }
        }
        return Ok(GatewayCmd::Status { json: json_out });
    }
    if matches!(it.peek().map(|s| s.as_str()), Some("serve")) {
        it.next();
    }

    let mut port = DEFAULT_PORT;
    let mut lan = false;
    let mut bind_ip: Option<IpAddr> = None;
    let mut json_out = false;
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--port" => {
                let raw = it
                    .next()
                    .ok_or_else(|| "--port needs a port number".to_string())?;
                port = raw
                    .parse::<u16>()
                    .map_err(|_| format!("invalid --port `{raw}`"))?;
                if port != 0 && !PORT_RANGE.contains(&port) {
                    return Err(format!(
                        "--port {port} must be 0 or between {} and {}",
                        PORT_RANGE.start(),
                        PORT_RANGE.end()
                    ));
                }
            }
            "--lan" => lan = true,
            "--bind" => {
                let raw = it
                    .next()
                    .ok_or_else(|| "--bind needs an address (<ip:port>)".to_string())?;
                let sock: SocketAddr = raw
                    .parse()
                    .map_err(|_| format!("invalid --bind `{raw}`: expected <ip:port>"))?;
                bind_ip = Some(sock.ip());
                port = sock.port();
                lan = !sock.ip().is_loopback();
            }
            "--json" => json_out = true,
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown option {other:?} for `atlas gateway`")),
        }
    }
    Ok(GatewayCmd::Serve {
        port,
        lan,
        bind_ip,
        json: json_out,
    })
}

/// Parses arguments after `atlas tunnel`.
///
/// # Errors
///
/// Empty error string requests help; non-empty error string names the usage error.
pub fn parse_tunnel(args: &[String]) -> Result<TunnelCmd, String> {
    let mut remote: Option<String> = None;
    let mut port = DEFAULT_PORT;
    let mut lan = false;
    let mut listen_override: Option<SocketAddr> = None;
    let mut json_out = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--port" => {
                let raw = it
                    .next()
                    .ok_or_else(|| "--port needs a port number".to_string())?;
                port = raw
                    .parse::<u16>()
                    .map_err(|_| format!("invalid --port `{raw}`"))?;
            }
            "--lan" => lan = true,
            "--listen" => {
                let raw = it
                    .next()
                    .ok_or_else(|| "--listen needs an address (<ip:port>)".to_string())?;
                listen_override = Some(
                    raw.parse::<SocketAddr>()
                        .map_err(|_| format!("invalid --listen `{raw}`: expected <ip:port>"))?,
                );
            }
            "--json" => json_out = true,
            "-h" | "--help" => return Err(String::new()),
            other if other.starts_with('-') => {
                return Err(format!("unknown option {other:?} for `atlas tunnel`"));
            }
            other => {
                if remote.is_some() {
                    return Err(format!("unexpected extra argument {other:?}"));
                }
                remote = Some(other.to_owned());
            }
        }
    }
    let Some(remote) = remote else {
        return Err("missing remote gateway address (e.g. orion+tcp://host:9210)".into());
    };
    let listen = listen_override.unwrap_or_else(|| default_listen_addr(port, lan));
    Ok(TunnelCmd {
        remote,
        listen,
        json: json_out,
    })
}

/// Runs `atlas gateway ...`. Returns an OS exit code (`0` ok, `1` runtime error, `2` usage).
pub async fn run_gateway(args: &[String], out: &mut dyn Write) -> i32 {
    let cmd = match parse_gateway(args) {
        Ok(cmd) => cmd,
        Err(msg) if msg.is_empty() => {
            let _ = writeln!(out, "{GATEWAY_USAGE}");
            return 0;
        }
        Err(msg) => {
            eprintln!("atlas: {msg}\n{GATEWAY_USAGE}");
            return 2;
        }
    };

    match cmd {
        GatewayCmd::Status { json: json_out } => run_status(json_out, out),
        GatewayCmd::Serve {
            port,
            lan,
            bind_ip,
            json: json_out,
        } => run_serve(port, lan, bind_ip, json_out, out).await,
    }
}

fn run_status(json_out: bool, out: &mut dyn Write) -> i32 {
    let path = default_discovery_path();
    let live = path.as_deref().and_then(discover_live);
    if json_out {
        let payload = match &live {
            Some(rec) => json!({
                "ok": true,
                "running": true,
                "discovery_path": path.as_ref().map(|p| p.display().to_string()),
                "gateway": rec,
            }),
            None => json!({
                "ok": true,
                "running": false,
                "discovery_path": path.as_ref().map(|p| p.display().to_string()),
                "gateway": null,
            }),
        };
        let _ = writeln!(out, "{payload}");
        return 0;
    }

    match live {
        Some(rec) => {
            let _ = writeln!(
                out,
                "Atlas Orion/USB gateway is running (owner {}, pid {}).",
                rec.owner, rec.pid
            );
            let _ = writeln!(out, "  local:  {}", rec.url);
            let _ = writeln!(
                out,
                "  bind:   {} ({})",
                rec.bind,
                if rec.lan {
                    "LAN shared"
                } else {
                    "loopback only"
                }
            );
            for lan_url in &rec.lan_urls {
                let _ = writeln!(out, "  lan:    {lan_url}");
            }
            if let Some(upstream) = &rec.upstream {
                let _ = writeln!(out, "  remote: {upstream}");
            }
            let serving: Vec<_> = rec.ports.iter().filter(|p| p.state == "serving").collect();
            if serving.is_empty() {
                let _ = writeln!(out, "  boards: none attached on USB serial");
            } else {
                let _ = writeln!(out, "  boards ({}):", serving.len());
                for p in serving {
                    let dev = p.device.as_deref().unwrap_or("unknown");
                    let prod = p
                        .product
                        .as_deref()
                        .map(|s| format!(" ({s})"))
                        .unwrap_or_default();
                    let _ = writeln!(out, "    {}  {}{}", p.path, dev, prod);
                }
            }
        }
        None => {
            let _ = writeln!(
                out,
                "No active Atlas Orion/USB gateway found (checked {}).",
                path.as_ref()
                    .map_or_else(|| "none".into(), |p| p.display().to_string())
            );
            let _ = writeln!(
                out,
                "Start Atlas Desktop or run `atlas gateway` (or `atlas tunnel <remote>`) to host USB boards."
            );
        }
    }
    0
}

async fn run_serve(
    port: u16,
    lan: bool,
    bind_ip: Option<IpAddr>,
    json_out: bool,
    out: &mut dyn Write,
) -> i32 {
    let discovery_path = default_discovery_path();
    let gw = UsbGateway::start(
        PortSource::Usb,
        GatewayConfig {
            port,
            lan,
            bind_ip,
            fallback_ephemeral: false,
            discovery_path,
            baud: None,
            owner: "atlas-cli".into(),
        },
    );
    let status = gw.status();
    if !status.running {
        let err = status
            .last_error
            .unwrap_or_else(|| "could not start Orion/USB gateway".into());
        if json_out {
            let _ = writeln!(out, "{}", json!({ "ok": false, "error": err }));
        } else {
            eprintln!("atlas: {err}");
        }
        return 1;
    }

    if json_out {
        let _ = writeln!(
            out,
            "{}",
            json!({ "ok": true, "event": "started", "status": status })
        );
    } else {
        let _ = writeln!(
            out,
            "Atlas Orion/USB gateway listening on {} ({})",
            status.bind,
            if status.lan {
                "LAN shared"
            } else {
                "loopback only"
            }
        );
        if let Some(url) = &status.url {
            let _ = writeln!(out, "  local: {url}");
        }
        for lan_url in &status.lan_urls {
            let _ = writeln!(out, "  lan:   {lan_url}");
        }
        if let Some(disc) = &status.discovery_path {
            let _ = writeln!(out, "  state: {disc}");
        }
        let _ = writeln!(out, "Press Ctrl-C to stop.");
    }
    let _ = out.flush();

    let mut last_serving: Vec<(String, String)> = Vec::new();
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                break;
            }
            _ = tick.tick() => {
                // A port that served a board and was left alone is listened to again (atlas_usb_gateway::rejoin).
                for path in gw.tend() {
                    if !json_out {
                        let _ = writeln!(out, "{}: served a board and was left alone; listening again every 5 s", path.display());
                    }
                }
                let mut serving: Vec<(String, String)> = gw
                    .device_ports()
                    .into_iter()
                    .filter_map(|p| match p.state {
                        PortState::Serving { device } => Some((p.path.display().to_string(), device)),
                        _ => None,
                    })
                    .collect();
                serving.sort();
                if serving != last_serving {
                    gw.sync_discovery();
                    if json_out {
                        let _ = writeln!(
                            out,
                            "{}",
                            json!({
                                "event": "ports",
                                "boards": serving.iter().map(|(path, device)| json!({ "path": path, "device": device })).collect::<Vec<_>>(),
                            })
                        );
                    } else {
                        for (path, dev) in &serving {
                            if !last_serving.iter().any(|x| x.0 == *path && x.1 == *dev) {
                                let _ = writeln!(out, "  + serving {dev} on {path}");
                            }
                        }
                        for (path, dev) in &last_serving {
                            if !serving.iter().any(|x| x.0 == *path && x.1 == *dev) {
                                let _ = writeln!(out, "  - detached {dev} from {path}");
                            }
                        }
                    }
                    let _ = out.flush();
                    last_serving = serving;
                }
            }
        }
    }
    drop(gw);
    if !json_out {
        let _ = writeln!(out, "Atlas Orion/USB gateway stopped.");
    }
    0
}

/// Runs `atlas tunnel ...`. Returns an OS exit code (`0` ok, `1` runtime error, `2` usage).
pub async fn run_tunnel(args: &[String], out: &mut dyn Write) -> i32 {
    let cmd = match parse_tunnel(args) {
        Ok(cmd) => cmd,
        Err(msg) if msg.is_empty() => {
            let _ = writeln!(out, "{TUNNEL_USAGE}");
            return 0;
        }
        Err(msg) => {
            eprintln!("atlas: {msg}\n{TUNNEL_USAGE}");
            return 2;
        }
    };

    let tunnel = match Tunnel::start(TunnelConfig {
        listen: cmd.listen,
        remote: cmd.remote,
        discovery_path: default_discovery_path(),
    })
    .await
    {
        Ok(tunnel) => tunnel,
        Err(err) => {
            if cmd.json {
                let _ = writeln!(out, "{}", json!({ "ok": false, "error": err }));
            } else {
                eprintln!("atlas: {err}");
            }
            return 1;
        }
    };

    let st = tunnel.status();
    if cmd.json {
        let _ = writeln!(
            out,
            "{}",
            json!({ "ok": true, "event": "started", "tunnel": st })
        );
    } else {
        let _ = writeln!(
            out,
            "Atlas Orion tunnel listening on {} -> {}",
            st.bind, st.upstream
        );
        let _ = writeln!(out, "  local: {}", st.url);
        for lan_url in &st.lan_urls {
            let _ = writeln!(out, "  lan:   {lan_url}");
        }
        let _ = writeln!(out, "Press Ctrl-C to stop.");
    }
    let _ = out.flush();

    let _ = tokio::signal::ctrl_c().await;
    tunnel.stop().await;
    if !cmd.json {
        let _ = writeln!(out, "Atlas Orion tunnel stopped.");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strs(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn parse_gateway_defaults_lan_bind_and_status() {
        assert_eq!(
            parse_gateway(&[]).unwrap(),
            GatewayCmd::Serve {
                port: DEFAULT_PORT,
                lan: false,
                bind_ip: None,
                json: false,
            }
        );
        assert_eq!(
            parse_gateway(&strs(&["--lan", "--port", "9220", "--json"])).unwrap(),
            GatewayCmd::Serve {
                port: 9220,
                lan: true,
                bind_ip: None,
                json: true,
            }
        );
        assert_eq!(
            parse_gateway(&strs(&["--bind", "0.0.0.0:9230"])).unwrap(),
            GatewayCmd::Serve {
                port: 9230,
                lan: true,
                bind_ip: Some("0.0.0.0".parse().unwrap()),
                json: false,
            }
        );
        assert_eq!(
            parse_gateway(&strs(&["status", "--json"])).unwrap(),
            GatewayCmd::Status { json: true }
        );
        assert!(parse_gateway(&strs(&["--port", "80"])).is_err());
    }

    #[test]
    fn parse_tunnel_handles_target_and_listen_options() {
        let cmd = parse_tunnel(&strs(&["orion+tcp://192.168.1.50:9210", "--lan"])).unwrap();
        assert_eq!(cmd.remote, "orion+tcp://192.168.1.50:9210");
        assert_eq!(cmd.listen, "0.0.0.0:9210".parse().unwrap());
        assert!(!cmd.json);

        let custom = parse_tunnel(&strs(&[
            "workstation.local",
            "--listen",
            "127.0.0.1:9310",
            "--json",
        ]))
        .unwrap();
        assert_eq!(custom.listen, "127.0.0.1:9310".parse().unwrap());
        assert!(custom.json);

        assert!(parse_tunnel(&[]).is_err());
    }
}
