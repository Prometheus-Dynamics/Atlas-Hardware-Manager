//! The devices on this computer's USB serial ports, through Orion's local server run in this process (the
//! coordinator's MCU ruling, 2026-12-05: in-process, loopback port 0, no mDNS, no NT4, security off on loopback
//! only; no separate server).
//!
//! - **Found by Orion.** Orion's `orion-serial-ports` lists the USB serial ports, listens to each for a hello,
//!   and serves a device that says one as a resource named after it (a HeliOS board's
//!   `helios-<board>-<chip id>`). Atlas reads what each port is doing and touches no port itself.
//! - **What a port is doing** ([`DevicePorts::ports`], the `device_ports` topic and call): listening, serving a
//!   device, left alone (not a device's), waiting (busy or not ours to open), or let go for a flasher. A port with
//!   no device stays a plain port that can be flashed.
//! - **Why a device's session ended**: Orion keeps the bytes that were not frames around a session that ended as
//!   the port's last fault (Orion 6f008639 `PortStatus::last_fault`): what a firmware prints as it panics. It is
//!   the device's text, shown as plain text and nothing else, and it stays until another session ends with one.
//! - **A flasher** takes a port with [`DevicePorts::release`] and gives it back with
//!   [`DevicePorts::listen_again`].
//!
//! The server's own address ([`DevicePorts::address`]) is how the app reaches the devices' resources: a session
//! to it like any node's.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, UNIX_EPOCH};

use orion::local_server::{
    CommSecurity, LocalServer, LocalServerConfig, PortSource, PortState, PortStatus, PortsConfig,
};
use serde::Serialize;
use serde_json::Value;

use crate::call::{CallError, CallResult, args};
use crate::core::Core;

/// The topic that says what each port is doing.
pub const TOPIC: &str = "device_ports";
/// How often the ports are read for the topic.
const READ_EVERY: Duration = Duration::from_millis(500);

/// One USB serial port, as the app shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PortView {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usb: Option<UsbView>,
    /// `listening`, `serving`, `left_alone`, `waiting` or `released`.
    pub state: &'static str,
    /// The device served on it: its resource's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// Why it is left alone or waiting, in Orion's words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_fault: Option<FaultView>,
}

/// A port's USB device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UsbView {
    pub vid: String,
    pub pid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
}

/// What a device said, outside any frame, as its last session ended. The device's own bytes: never trusted,
/// never read for meaning.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FaultView {
    pub text: String,
    pub at_ms: u64,
}

impl PortView {
    fn of(status: &PortStatus) -> Self {
        let (state, device, why) = match &status.state {
            PortState::Listening => ("listening", None, None),
            PortState::Serving { device } => ("serving", Some(device.clone()), None),
            PortState::LeftAlone { why } => ("left_alone", None, Some(why.clone())),
            PortState::Waiting { why } => ("waiting", None, Some(why.clone())),
            PortState::Released => ("released", None, None),
        };
        Self {
            path: status.path.display().to_string(),
            usb: status.usb.as_ref().map(|usb| UsbView {
                vid: format!("{:04x}", usb.vid),
                pid: format!("{:04x}", usb.pid),
                serial: usb.serial.clone(),
                product: usb.product.clone(),
            }),
            state,
            device,
            why,
            last_fault: status.last_fault.as_ref().map(|fault| FaultView {
                text: fault.text.clone(),
                at_ms: fault
                    .at
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)),
            }),
        }
    }
}

/// The local server and what it found, or why there is none.
pub struct DevicePorts {
    server: Option<LocalServer>,
    address: Option<String>,
    problem: Option<String>,
    last: Mutex<Vec<PortView>>,
}

impl std::fmt::Debug for DevicePorts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DevicePorts")
            .field("address", &self.address)
            .field("problem", &self.problem)
            .finish_non_exhaustive()
    }
}

impl DevicePorts {
    /// No local server: nothing is listened to (a test's core, or a build that finds no ports).
    #[must_use]
    pub fn none() -> Self {
        Self {
            server: None,
            address: None,
            problem: None,
            last: Mutex::new(Vec::new()),
        }
    }

    /// Starts the local server in this process, finding devices on the ports `source` gives.
    #[must_use]
    pub fn start(source: PortSource) -> Self {
        let config = LocalServerConfig {
            peer_listen: std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
            ws_listen: None,
            mdns: false,
            nt4: None,
            // On loopback only, so no one but this computer reaches it.
            security: CommSecurity::Off,
            devices: Some(PortsConfig {
                source,
                ..PortsConfig::default()
            }),
            ..LocalServerConfig::default()
        };
        match LocalServer::start(config) {
            Ok(server) => {
                let address = format!("orion+tcp://{}", server.peer_addr());
                Self {
                    server: Some(server),
                    address: Some(address),
                    problem: None,
                    last: Mutex::new(Vec::new()),
                }
            }
            Err(error) => Self {
                server: None,
                address: None,
                problem: Some(format!(
                    "the devices on USB serial ports are not listened to: {error}"
                )),
                last: Mutex::new(Vec::new()),
            },
        }
    }

    /// The local server's Orion address, when it runs.
    #[must_use]
    pub fn address(&self) -> Option<&str> {
        self.address.as_deref()
    }

    /// Why there is no local server, when it could not start.
    #[must_use]
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Every port and what it is doing, by path.
    #[must_use]
    pub fn ports(&self) -> Vec<PortView> {
        let Some(server) = &self.server else {
            return Vec::new();
        };
        let mut ports: Vec<PortView> = server.device_ports().iter().map(PortView::of).collect();
        ports.sort_by(|a, b| a.path.cmp(&b.path));
        ports
    }

    /// The port serving device `device` (a resource's name), if one is.
    #[must_use]
    pub fn port_of(&self, device: &str) -> Option<PortView> {
        self.ports()
            .into_iter()
            .find(|port| port.device.as_deref() == Some(device))
    }

    /// Lets the port at `path` go, ending a device's session on it, for a flasher. Whether it was known.
    pub fn release(&self, path: &str) -> bool {
        self.server
            .as_ref()
            .is_some_and(|server| server.release_port(PathBuf::from(path)))
    }

    /// Listens to the port at `path` again. Whether it was known.
    pub fn listen_again(&self, path: &str) -> bool {
        self.server
            .as_ref()
            .is_some_and(|server| server.listen_again(PathBuf::from(path)))
    }

    fn snapshot(&self) -> Value {
        serde_json::json!({
            "ports": self.ports(),
            "problem": self.problem,
        })
    }

    /// Keeps the [`TOPIC`] topic equal to what the ports are doing, publishing when it changes.
    pub async fn follow(self: Arc<Self>, core: Core) {
        core.publish(TOPIC, self.snapshot());
        if self.server.is_none() {
            return;
        }
        let mut tick = tokio::time::interval(READ_EVERY);
        loop {
            tick.tick().await;
            let now = self.ports();
            let changed = {
                let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
                let changed = *last != now;
                *last = now;
                changed
            };
            if changed {
                core.publish(TOPIC, self.snapshot());
            }
        }
    }
}

/// The `device_ports.*` calls.
///
/// # Errors
///
/// An unknown call, or arguments that are not its own.
pub fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    let ports = core.device_ports();
    match name {
        "device_ports.list" => Ok(ports.snapshot()),
        "device_ports.release" | "device_ports.listen_again" => {
            #[derive(serde::Deserialize)]
            struct Path {
                path: String,
            }
            let Path { path } = args(name, arguments)?;
            let known = if name.ends_with("release") {
                ports.release(&path)
            } else {
                ports.listen_again(&path)
            };
            if known {
                Ok(Value::Null)
            } else {
                Err(CallError(format!(
                    "{path} is not a USB serial port this computer lists"
                )))
            }
        }
        _ => Err(CallError(format!("unknown call {name}"))),
    }
}

#[cfg(all(test, feature = "sim"))]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use atlas_sim_node::mcu::{McuIdentity, SimMcu};
    use orion::local_server::{Candidate, PortSource};

    use super::{DevicePorts, PortView};

    fn until(
        what: &str,
        ports: &DevicePorts,
        check: impl Fn(&[PortView]) -> bool,
    ) -> Vec<PortView> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let now = ports.ports();
            if check(&now) {
                return now;
            }
            assert!(Instant::now() < deadline, "{what}: {now:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// A HeliOS board on a port is served as its resource; when it panics and starts again, what it printed
    /// is the port's last fault, and the board is served again with the fault still said. A port that says
    /// nothing of the wire is left alone, a plain port.
    #[test]
    fn a_board_is_served_and_its_panic_is_the_ports_last_fault() {
        let mcu = SimMcu::start(McuIdentity {
            board: "sim-board".into(),
            shown: "Simulated board".into(),
            chip: "esp32-sim".into(),
            chip_id: 0x0a1b_2c3d_4e5f,
        })
        .expect("the board's port");
        let plain = SimMcu::plain("ESP-ROM:esp32c5\r\n").expect("the plain port");
        let paths = [mcu.path().to_owned(), plain.path().to_owned()];
        let ports = DevicePorts::start(PortSource::Listed(Arc::new(move || {
            paths
                .iter()
                .map(|path| Candidate {
                    path: path.clone(),
                    usb: None,
                })
                .collect()
        })));
        assert!(ports.problem().is_none(), "{:?}", ports.problem());
        assert!(
            ports
                .address()
                .is_some_and(|a| a.starts_with("orion+tcp://127.0.0.1:"))
        );
        let board = mcu.path().display().to_string();
        let name = mcu.name().expect("a HeliOS board has a name").to_owned();
        assert_eq!(name, "helios-sim-board-0a1b2c3d4e5f");
        until("served, with no fault", &ports, |now| {
            now.iter().any(|port| {
                port.path == board
                    && port.state == "serving"
                    && port.device.as_deref() == Some(name.as_str())
                    && port.last_fault.is_none()
            })
        });
        let plain_path = plain.path().display().to_string();
        until("the plain port left alone", &ports, |now| {
            now.iter()
                .any(|port| port.path == plain_path && port.state == "left_alone")
        });

        mcu.panic("panicked at src/main.rs:12:5:\r\nsimulated fault\r\n");
        let now = until("the fault, and served again", &ports, |now| {
            now.iter().any(|port| {
                port.path == board
                    && port.state == "serving"
                    && port
                        .last_fault
                        .as_ref()
                        .is_some_and(|fault| fault.text.contains("simulated fault"))
            })
        });
        let fault = now
            .iter()
            .find(|port| port.path == board)
            .and_then(|port| port.last_fault.clone())
            .expect("fault");
        assert!(
            fault
                .text
                .contains("panicked at src/main.rs:12:5:\nsimulated fault"),
            "{fault:?}"
        );
        assert!(fault.at_ms > 0);
        assert_eq!(
            ports.port_of(&name).map(|port| port.path),
            Some(board.clone())
        );

        // A flasher takes the port, and gives it back: the board is served again.
        assert!(ports.release(&board));
        until("released", &ports, |now| {
            now.iter()
                .any(|port| port.path == board && port.state == "released")
        });
        assert!(ports.listen_again(&board));
        until("served after it was given back", &ports, |now| {
            now.iter()
                .any(|port| port.path == board && port.state == "serving")
        });
        assert!(!ports.release("/dev/not-a-port"));
    }
}
