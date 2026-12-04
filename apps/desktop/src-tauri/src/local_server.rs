//! Built-in local NetworkTables 4 (NT4) server powered by `atlas-nt` (`orion-nt4`).
//!
//! Lets Atlas Desktop act as a bench NT4 server (`0.0.0.0:5810` by default) when no physical
//! RoboRIO or SystemCore is hosting NT4 on the network. Dropping or stopping the server cleanly
//! closes the listener and all client sockets.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Mutex;

use atlas_nt::{DEFAULT_PORT, LocalServer, LocalServerConfig};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::call::{CallError, CallResult, args};
use crate::core::{Core, now_ms};

/// The topic publishing the local server's live state.
pub const TOPIC: &str = "local_server";

#[derive(Clone, Debug, Serialize)]
pub struct LocalServerStatus {
    pub running: bool,
    pub bind: String,
    pub port: u16,
    pub clients: usize,
    pub topics: usize,
    pub started_at_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

struct Running {
    server: LocalServer,
    started_at_ms: u64,
}

#[derive(Default)]
struct State {
    active: Option<Running>,
    desired_port: u16,
    last_error: Option<String>,
}

/// Shared handle to Atlas's built-in local NT4 server.
pub struct LocalNt4Server {
    state: Mutex<State>,
}

impl std::fmt::Debug for LocalNt4Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalNt4Server").finish_non_exhaustive()
    }
}

impl Default for LocalNt4Server {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                active: None,
                desired_port: DEFAULT_PORT,
                last_error: None,
            }),
        }
    }
}

impl LocalNt4Server {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn status(&self) -> LocalServerStatus {
        let guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(running) = &guard.active {
            let addr = running.server.local_addr();
            LocalServerStatus {
                running: true,
                bind: addr.to_string(),
                port: addr.port(),
                clients: running.server.clients().len(),
                topics: running.server.topics().len(),
                started_at_ms: Some(running.started_at_ms),
                last_error: None,
            }
        } else {
            let port = if guard.desired_port == 0 {
                DEFAULT_PORT
            } else {
                guard.desired_port
            };
            LocalServerStatus {
                running: false,
                bind: format!("0.0.0.0:{port}"),
                port,
                clients: 0,
                topics: 0,
                started_at_ms: None,
                last_error: guard.last_error.clone(),
            }
        }
    }
}

pub fn publish(core: &Core) {
    let status = core.local_server().status();
    if let Ok(value) = serde_json::to_value(&status) {
        core.publish(TOPIC, value);
    }
}

pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    match name {
        "local_server.status" => {
            let status = core.local_server().status();
            publish(core);
            serde_json::to_value(&status).map_err(|e| CallError(e.to_string()))
        }
        "local_server.start" => {
            #[derive(Deserialize, Default)]
            struct StartArgs {
                #[serde(default)]
                port: Option<u16>,
                #[serde(default)]
                bind_ip: Option<String>,
                #[serde(default)]
                persist: Option<bool>,
            }
            let opts: StartArgs = if arguments.is_null() {
                StartArgs::default()
            } else {
                args(name, arguments)?
            };
            let port = opts.port.unwrap_or(DEFAULT_PORT);
            let ip: IpAddr = opts
                .bind_ip
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| {
                    s.parse::<IpAddr>()
                        .map_err(|_| CallError(format!("invalid bind IP `{s}`")))
                })
                .transpose()?
                .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));

            // Stop any previous instance cleanly before rebinding.
            {
                let mut guard = core
                    .local_server()
                    .state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.active = None;
                guard.desired_port = port;
                guard.last_error = None;
            }

            let persist_path = if opts.persist.unwrap_or(false) {
                core.dirs().map(|d| d.state.join("local-nt4.json"))
            } else {
                None
            };
            let cfg = LocalServerConfig {
                bind: SocketAddr::new(ip, port),
                persist_path,
            };
            match LocalServer::start(cfg).await {
                Ok(server) => {
                    let bound = server.local_addr();
                    core.log()
                        .breadcrumb(&format!("local NT4 server started on {bound}"));
                    {
                        let mut guard = core
                            .local_server()
                            .state
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        guard.desired_port = bound.port();
                        guard.last_error = None;
                        guard.active = Some(Running {
                            server,
                            started_at_ms: now_ms(),
                        });
                    }
                    publish(core);
                    let status = core.local_server().status();
                    serde_json::to_value(&status).map_err(|e| CallError(e.to_string()))
                }
                Err(error) => {
                    let msg = format!("could not start local NT4 server on {ip}:{port}: {error}");
                    {
                        let mut guard = core
                            .local_server()
                            .state
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        guard.last_error = Some(msg.clone());
                    }
                    publish(core);
                    Err(CallError(msg))
                }
            }
        }
        "local_server.stop" => {
            {
                let mut guard = core
                    .local_server()
                    .state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.active = None;
                guard.last_error = None;
            }
            core.log().breadcrumb("local NT4 server stopped");
            publish(core);
            let status = core.local_server().status();
            serde_json::to_value(&status).map_err(|e| CallError(e.to_string()))
        }
        _ => Err(CallError(format!("no call named `{name}` in this build"))),
    }
}
