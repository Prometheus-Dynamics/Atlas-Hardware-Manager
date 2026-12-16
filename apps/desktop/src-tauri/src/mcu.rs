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
//!   the port's last fault (Orion e51e6dcd `PortStatus::last_fault`): what a firmware prints as it panics. Atlas
//!   keeps every such text whole, as the port's last words, and logs each new one. It is the device's fault only
//!   when those words say a panic, a watchdog or a brownout ([`fault_kind`]); a reset the board was asked for is
//!   none, and its words are only last words. Shown as plain text, they stay until another session ends with some.
//! - **A flasher** takes a port with [`DevicePorts::release`] and gives it back with
//!   [`DevicePorts::listen_again`].
//!
//! The server's own address ([`DevicePorts::address`]) is how the app reaches the devices' resources: a session
//! to it like any node's.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, UNIX_EPOCH};

use atlas_usb_gateway::{GatewayConfig, GatewayStatus, UsbGateway};
use orion::local_server::{PortSource, PortState, PortStatus};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::call::{CallError, CallResult, args};
use crate::core::{Core, Mode, now_ms};

/// The topic that says what each port is doing.
pub const TOPIC: &str = "device_ports";
/// The topic publishing the built-in Orion/USB gateway's live state and attached ports.
pub const GATEWAY_TOPIC: &str = "usb_gateway";
/// How often the ports and gateway state are read for the topics.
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

/// What a device said, outside any frame, as its last session ended: Orion's text as it kept it, whatever it
/// says (the coordinator, 2026-12-05: a run must tell "Orion had nothing" from "Atlas did not class it"). The
/// device's own bytes: never trusted, shown as plain text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FaultView {
    pub text: String,
    /// `panic`, `watchdog` or `brownout` when the text says one ended the session ([`fault_kind`]); null when it
    /// says none: then the text is only the board's last words, not a fault.
    pub kind: Option<&'static str>,
    pub at_ms: u64,
    /// Whether the board has not come back since: its port is not serving it, or has not started serving it
    /// again since the fault. `false` once it is back: then it is the previous fault, still there to open.
    pub current: bool,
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
                kind: fault_kind(&fault.text),
                text: fault.text.clone(),
                at_ms: fault
                    .at
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)),
                current: true,
            }),
        }
    }
}

/// What ended a device's session, when its last words say it was a fault (the coordinator's ruling, 2026-12-05):
/// a panic (its backtrace), a watchdog or a brownout. Anything else is no fault: a reset the board was asked for
/// (`board.software.restart` ends in the chip's software reset, ROM line `rst:0x3 (RTC_SW_SYS_RST)`), a power-on,
/// or bytes torn from a frame.
///
/// - **A panic**: Rust's own words (`panicked at`); esp-backtrace's block (0.20 `lib.rs`: a `=== PANIC ===` rule,
///   the panic's own words, then `Backtrace:` and its addresses), so a text cut after the rule is still one; or
///   ESP-IDF's (`Guru Meditation Error`, `Backtrace:`, `abort() was called`).
/// - **A watchdog or a brownout**: the reset reason the Espressif ROM prints as it starts again, `rst:0x<n>
///   (<reason>)`, names it (`TG0WDT_SYS_RST`, `RTCWDT_RTC_RST`, `LP_WDT_SYS`, `SUPER_WDT_RST`; `RTCWDT_BROWN_OUT_RST`,
///   `BROWN_OUT_RST`), or ESP-IDF says it (`Task watchdog got triggered`, `Interrupt wdt timeout`, `Brownout
///   detector was triggered`). A brownout reason that also names the RTC watchdog is a brownout.
fn fault_kind(text: &str) -> Option<&'static str> {
    const PANIC: [&str; 5] = [
        "panicked at",
        "====================== PANIC ======================",
        "Guru Meditation Error",
        "Backtrace:",
        "abort() was called",
    ];
    if PANIC.iter().any(|said| text.contains(said)) {
        return Some("panic");
    }
    let reasons: Vec<&str> = text
        .match_indices("rst:0x")
        .filter_map(|(at, _)| {
            let rest = &text[at..];
            let open = rest.find('(')?;
            let close = rest.find(')')?;
            // The reason is the parenthesis right after the number, on the same line.
            (open < close && !rest[..open].contains('\n')).then(|| &rest[open + 1..close])
        })
        .collect();
    if text.contains("Brownout detector was triggered")
        || reasons.iter().any(|reason| reason.contains("BROWN"))
    {
        return Some("brownout");
    }
    if text.contains("Task watchdog got triggered")
        || text.contains("Interrupt wdt timeout")
        || reasons.iter().any(|reason| reason.contains("WDT"))
    {
        return Some("watchdog");
    }
    None
}

/// The built-in Orion/USB gateway and what it found, or why there is none.
pub struct DevicePorts {
    gateway: Mutex<UsbGateway>,
    last: Mutex<Vec<PortView>>,
    last_gateway: Mutex<Option<GatewayStatus>>,
    /// When each serving port was last seen to start serving its board (ms since the epoch), by path.
    serving_since: Mutex<std::collections::BTreeMap<String, u64>>,
}

impl std::fmt::Debug for DevicePorts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let status = self.gateway_status();
        f.debug_struct("DevicePorts")
            .field("url", &status.url)
            .field("bind", &status.bind)
            .field("last_error", &status.last_error)
            .finish_non_exhaustive()
    }
}

impl DevicePorts {
    /// No local server: nothing is listened to (a test's core, or a build that finds no ports).
    #[must_use]
    pub fn none() -> Self {
        Self {
            gateway: Mutex::new(UsbGateway::inactive(GatewayConfig {
                port: 0,
                lan: false,
                bind_ip: None,
                fallback_ephemeral: true,
                discovery_path: None,
                baud: None,
                owner: "atlas-app".into(),
            })),
            last: Mutex::new(Vec::new()),
            last_gateway: Mutex::new(None),
            serving_since: Mutex::default(),
        }
    }

    /// Starts the local server on an ephemeral loopback port (tests and isolated runs).
    #[must_use]
    pub fn start(source: PortSource) -> Self {
        Self::start_with_config(
            source,
            GatewayConfig {
                port: 0,
                lan: false,
                bind_ip: None,
                fallback_ephemeral: true,
                discovery_path: None,
                baud: None,
                owner: "atlas-app".into(),
            },
        )
    }

    /// Starts the built-in Orion/USB gateway with the given bind, LAN, and discovery settings.
    #[must_use]
    pub fn start_with_config(source: PortSource, config: GatewayConfig) -> Self {
        let gateway = UsbGateway::start(source, config);
        Self {
            gateway: Mutex::new(gateway),
            last: Mutex::new(Vec::new()),
            last_gateway: Mutex::new(None),
            serving_since: Mutex::default(),
        }
    }

    /// The local server's loopback Orion address (`orion+tcp://127.0.0.1:<port>`), when it runs.
    #[must_use]
    pub fn address(&self) -> Option<String> {
        self.gateway
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .local_connect_url()
    }

    /// Why there is no local server, when it could not start.
    #[must_use]
    pub fn problem(&self) -> Option<String> {
        self.gateway
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .problem()
            .map(ToOwned::to_owned)
    }

    /// Live status snapshot of the built-in Orion/USB gateway.
    #[must_use]
    pub fn gateway_status(&self) -> GatewayStatus {
        self.gateway
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .status()
    }

    /// Rebinds the built-in Orion/USB gateway to `port` and `lan`.
    ///
    /// # Errors
    ///
    /// Returns plain words when the new socket address cannot be bound.
    pub fn reconfigure(&self, port: u16, lan: bool) -> Result<GatewayStatus, String> {
        self.gateway
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .reconfigure(port, lan)
    }

    /// Every port and what it is doing, by path.
    #[must_use]
    pub fn ports(&self) -> Vec<PortView> {
        let raw = self
            .gateway
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .device_ports();
        let mut ports: Vec<PortView> = raw.iter().map(PortView::of).collect();
        ports.sort_by(|a, b| a.path.cmp(&b.path));
        self.mark_returns(&mut ports, now_ms());
        ports
    }

    /// Marks each fault the board has come back from as not current. A serving port started serving at the
    /// first read that saw it serving, or at the first read after a fault newer than that: a session ended
    /// after it, and as the port is serving again, a new one began. So a board that restarts between two reads
    /// is seen back too.
    fn mark_returns(&self, ports: &mut [PortView], now: u64) {
        let mut since = self
            .serving_since
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        since.retain(|path, _| {
            ports
                .iter()
                .any(|port| &port.path == path && port.state == "serving")
        });
        for port in ports.iter_mut() {
            if port.state != "serving" {
                continue;
            }
            let fault_at = port.last_fault.as_ref().map(|fault| fault.at_ms);
            let started = since.entry(port.path.clone()).or_insert(now);
            if fault_at.is_some_and(|at| at >= *started) {
                *started = now;
            }
            let started = *started;
            if let Some(fault) = &mut port.last_fault {
                fault.current = fault.at_ms >= started;
            }
        }
    }

    /// Listens again to each port that served a board and was left alone (`atlas_usb_gateway::rejoin`); [`follow`]
    /// calls it at each read. Returns the ports listened to again for the first time since each last served.
    ///
    /// [`follow`]: Self::follow
    pub fn tend(&self) -> Vec<PathBuf> {
        self.gateway
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .tend()
    }

    /// Whether the port at `path` is serving a device now.
    #[must_use]
    pub fn serving_a_device(&self, path: &std::path::Path) -> bool {
        let path = path.display().to_string();
        self.ports()
            .iter()
            .any(|port| port.path == path && port.state == "serving")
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
        self.gateway
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .release_port(PathBuf::from(path))
    }

    /// Listens to the port at `path` again. Whether it was known.
    pub fn listen_again(&self, path: &str) -> bool {
        self.gateway
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .listen_again(PathBuf::from(path))
    }

    fn snapshot(&self) -> Value {
        serde_json::json!({
            "ports": self.ports(),
            "problem": self.problem(),
        })
    }

    /// Combined gateway status and attached USB serial ports for the `usb_gateway` topic and calls.
    #[must_use]
    pub fn gateway_snapshot(&self) -> Value {
        let status = self.gateway_status();
        let ports = self.ports();
        serde_json::json!({
            "running": status.running,
            "bind": status.bind,
            "port": status.port,
            "requested_port": status.requested_port,
            "lan": status.lan,
            "url": status.url,
            "lan_urls": status.lan_urls,
            "clients": status.clients,
            "serving_devices": status.serving_devices,
            "started_at_ms": status.started_at_ms,
            "discovery_path": status.discovery_path,
            "note": status.note,
            "last_error": status.last_error,
            "ports": ports,
        })
    }

    /// Keeps [`TOPIC`] and [`GATEWAY_TOPIC`] equal to live gateway state, and refreshes `gateway.json`.
    pub async fn follow(self: Arc<Self>, core: Core) {
        core.publish(TOPIC, self.snapshot());
        core.publish(GATEWAY_TOPIC, self.gateway_snapshot());
        let mut tick = tokio::time::interval(READ_EVERY);
        loop {
            tick.tick().await;
            for path in self.tend() {
                core.log().breadcrumb(&format!(
                    "{}: served a board and was left alone; listening again every 5 s until it is served",
                    path.display()
                ));
            }
            let now = self.ports();
            let ports_changed = {
                let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
                for line in new_last_words(&last, &now) {
                    core.log().breadcrumb(&line);
                }
                let changed = *last != now;
                *last = now;
                changed
            };
            if ports_changed {
                self.gateway
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .sync_discovery();
                core.publish(TOPIC, self.snapshot());
            }
            let status_now = self.gateway_status();
            let gateway_changed = {
                let mut last = self
                    .last_gateway
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                let changed = last.as_ref() != Some(&status_now);
                *last = Some(status_now);
                changed
            };
            if ports_changed || gateway_changed {
                core.publish(GATEWAY_TOPIC, self.gateway_snapshot());
            }
        }
    }
}

/// The app log's line for each port whose last words are new since the previous read: the port, its device, the
/// kind when they say a fault, and Orion's text whole on one line (escaped).
fn new_last_words(before: &[PortView], now: &[PortView]) -> Vec<String> {
    now.iter()
        .filter_map(|port| {
            let fault = port.last_fault.as_ref()?;
            let seen = before.iter().any(|old| {
                old.path == port.path
                    && old
                        .last_fault
                        .as_ref()
                        .is_some_and(|old| old.at_ms == fault.at_ms && old.text == fault.text)
            });
            (!seen).then(|| {
                format!(
                    "port {} ({}): last words, {}: {:?}",
                    port.path,
                    port.device.as_deref().unwrap_or("no device"),
                    fault.kind.unwrap_or("no fault"),
                    fault.text
                )
            })
        })
        .collect()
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

/// The `usb_gateway.*` calls: inspect status or live-reconfigure the built-in Orion/USB gateway.
///
/// # Errors
///
/// An unknown call, invalid arguments, or a bind error on the requested socket.
pub async fn call_gateway(core: &Core, name: &str, arguments: Value) -> CallResult {
    let ports = core.device_ports();
    match name {
        "usb_gateway.status" => {
            let snap = ports.gateway_snapshot();
            core.publish(GATEWAY_TOPIC, snap.clone());
            Ok(snap)
        }
        "usb_gateway.configure" => {
            #[derive(Deserialize, Default)]
            struct ConfigureArgs {
                #[serde(default)]
                port: Option<u16>,
                #[serde(default)]
                lan: Option<bool>,
            }
            let opts: ConfigureArgs = if arguments.is_null() {
                ConfigureArgs::default()
            } else {
                args(name, arguments)?
            };
            let current = core.settings();
            let current_status = ports.gateway_status();
            let desired_lan = opts.lan.unwrap_or(current.gateway_lan);
            let desired_port = opts.port.unwrap_or(current.gateway_port);
            if !atlas_usb_gateway::PORT_RANGE.contains(&desired_port) {
                return Err(CallError(format!(
                    "port {desired_port} must be between {} and {}",
                    atlas_usb_gateway::PORT_RANGE.start(),
                    atlas_usb_gateway::PORT_RANGE.end()
                )));
            }

            // In simulated mode with no explicit port override, keep an ephemeral port (`0`) so
            // parallel UI-gate workers never collide on port 9210 when toggling LAN share.
            let bind_port = if *core.mode() == Mode::Sim
                && opts.port.is_none()
                && current_status.requested_port == 0
            {
                0
            } else {
                desired_port
            };

            let ports_clone = Arc::clone(ports);
            let status = tokio::task::spawn_blocking(move || {
                ports_clone.reconfigure(bind_port, desired_lan)
            })
            .await
            .map_err(|error| CallError(format!("gateway reconfigure task failed: {error}")))?
            .map_err(CallError)?;

            if let (Some(host), Some(address)) = (core.device_host(), ports.address())
                && let Ok(parsed) = address.parse()
            {
                host.set(parsed);
            }

            let mut updated = current;
            updated.gateway_port = desired_port;
            updated.gateway_lan = desired_lan;
            let _ = core.set_settings(updated).await;

            core.log().breadcrumb(&format!(
                "Orion/USB gateway configured: {} (lan={})",
                status.bind, status.lan
            ));
            let snap = ports.gateway_snapshot();
            core.publish(GATEWAY_TOPIC, snap.clone());
            Ok(snap)
        }
        _ => Err(CallError(format!("unknown call {name}"))),
    }
}

/// The local server's ports, for the drivers built before it starts: the core sets it once the server runs.
/// Until then no port is serving a device.
#[derive(Debug, Default)]
pub struct PortsSeen(std::sync::OnceLock<Arc<DevicePorts>>);

impl PortsSeen {
    /// The ports, now that the core has started the server.
    pub fn set(&self, ports: Arc<DevicePorts>) {
        let _ = self.0.set(ports);
    }

    /// Whether the port at `path` is serving a device: its board is that device, not a plain port.
    #[must_use]
    pub fn serving_a_device(&self, path: &std::path::Path) -> bool {
        self.0
            .get()
            .is_some_and(|ports| ports.serving_a_device(path))
    }
}

#[cfg(test)]
mod faults {
    use super::fault_kind;

    /// What ended a session is a fault only for a panic, a watchdog or a brownout. The texts are what the bench's
    /// boards printed on 2026-12-05 (the first HeliOS MCU run) and what ESP-IDF and the ROM print for each fault.
    #[test]
    fn only_a_panic_a_watchdog_or_a_brownout_is_a_fault() {
        // After board.software.restart: the ROM's software reset line, each chip's own words. No fault.
        for asked in [
            "ESP-ROM:esp32c5-eco3-20250704\nBuild:Jul  4 2025\nrst:0x3 (RTC_SW_HPSYS),boot:0x3c (SPI_FAST_FLASH_BOOT)\nentry 0x4084bbaa\n",
            "ESP-ROM:esp32s3-20210327\nBuild:Mar 27 2021\nrst:0x3 (RTC_SW_SYS_RST),boot:0x8 (SPI_FAST_FLASH_BOOT)\nSaved PC:0x40378893\n",
            "ESP-ROM:esp32c3-eco7-20230720\nrst:0x15 (USB_UART_HPSYS),boot:0xf (SPI_FAST_FLASH_BOOT)\n",
            "ESP-ROM:esp32p4\nrst:0x1 (POWERON),boot:0x30f (SPI_FAST_FLASH_BOOT)\n",
            // Bytes torn from a frame as the session ended.
            "E\u{fffd}\u{fffd}\u{fffd}{\"ts_ms\":58539,\"live\":true,\"scalars\":{\"fps\":63.6}}",
            // A reason with no parenthesis on its line names nothing.
            "rst:0x7\n(TG0WDT_SYS_RST)",
            "",
        ] {
            assert_eq!(fault_kind(asked), None, "{asked:?}");
        }
        for (text, kind) in [
            ("panicked at src/main.rs:12:5:\nsimulated fault\n", "panic"),
            // esp-backtrace 0.20's block (its lib.rs), whole and cut right after the rule. Its real bench-panic text
            // replaces these once the C3 re-test prints it.
            (
                "\n====================== PANIC ======================\npanicked at boards/helios-mcu/src/support.rs:41:9:\nsupport.panic: asked\n\nBacktrace:\n\n0x42001234\n0x42005678\n",
                "panic",
            ),
            (
                "\n====================== PANIC ======================\n",
                "panic",
            ),
            (
                "Guru Meditation Error: Core  0 panic'ed (LoadProhibited).\n",
                "panic",
            ),
            (
                "abort() was called at PC 0x42008d3a on core 0\n\nBacktrace: 0x40375f2a:0x3fc9a2d0\n",
                "panic",
            ),
            (
                "ESP-ROM:esp32s3-20210327\nrst:0x7 (TG0WDT_SYS_RST),boot:0x8 (SPI_FAST_FLASH_BOOT)\n",
                "watchdog",
            ),
            (
                "ESP-ROM:esp32c5\nrst:0x7 (TG0_WDT_HPSYS),boot:0x3c (SPI_FAST_FLASH_BOOT)\n",
                "watchdog",
            ),
            (
                "E (5310) task_wdt: Task watchdog got triggered.\n",
                "watchdog",
            ),
            (
                "ESP-ROM:esp32s3-20210327\nrst:0xf (RTCWDT_BROWN_OUT_RST),boot:0x8 (SPI_FAST_FLASH_BOOT)\n",
                "brownout",
            ),
            (
                "Brownout detector was triggered\n\nets Jul 29 2019 12:21:46\n",
                "brownout",
            ),
        ] {
            assert_eq!(fault_kind(text), Some(kind), "{text:?}");
        }
    }

    /// Every text Orion kept is the port's last words, kept whole and logged once, whether or not it says a fault.
    #[test]
    fn unclassed_words_are_kept_and_logged_once() {
        use super::{FaultView, PortView, new_last_words};
        let port = |text: &str, kind: Option<&'static str>, at_ms: u64| PortView {
            path: "/dev/ttyACM3".into(),
            usb: None,
            state: "serving",
            device: Some("helios-b-0a1b2c3d4e5f".into()),
            why: None,
            last_fault: Some(FaultView {
                text: text.into(),
                kind,
                at_ms,
                current: false,
            }),
        };
        let rom = "ESP-ROM:esp32c3\nrst:0x3 (RTC_SW_SYS_RST)\n";
        let first = [port(rom, None, 10)];
        assert_eq!(
            new_last_words(&[], &first),
            [format!(
                "port /dev/ttyACM3 (helios-b-0a1b2c3d4e5f): last words, no fault: {rom:?}"
            )]
        );
        assert!(new_last_words(&first, &first).is_empty());
        let panic = [port("panicked at x\n", Some("panic"), 20)];
        assert_eq!(
            new_last_words(&first, &panic),
            ["port /dev/ttyACM3 (helios-b-0a1b2c3d4e5f): last words, panic: \"panicked at x\\n\""]
        );
    }
}

#[cfg(test)]
mod returns {
    use super::{DevicePorts, FaultView, PortView};

    fn port(state: &'static str, fault_at: Option<u64>) -> PortView {
        PortView {
            path: "/dev/ttyACM0".into(),
            usb: None,
            state,
            device: (state == "serving").then(|| "helios-b-0a1b2c3d4e5f".to_owned()),
            why: None,
            last_fault: fault_at.map(|at_ms| FaultView {
                text: "panicked".into(),
                kind: Some("panic"),
                at_ms,
                current: true,
            }),
        }
    }

    fn current(ports: &DevicePorts, state: &'static str, fault_at: u64, now: u64) -> bool {
        let mut seen = [port(state, Some(fault_at))];
        ports.mark_returns(&mut seen, now);
        seen[0].last_fault.as_ref().expect("fault").current
    }

    /// A fault is current until the board is served again after it; then it is the previous one. A board that
    /// restarts between two reads (serving both times, a newer fault between) is back too.
    #[test]
    fn a_fault_is_current_until_the_board_is_served_again_after_it() {
        let ports = DevicePorts::none();
        // Not serving: the board has not come back.
        assert!(current(&ports, "listening", 50, 60));
        // First seen serving after the fault: back.
        assert!(!current(&ports, "serving", 50, 100));
        assert!(!current(&ports, "serving", 50, 110));
        // A newer fault while it was serving at both reads: a session ended and another began.
        assert!(!current(&ports, "serving", 150, 200));
        // A fault, not served yet: current; served again: previous.
        assert!(current(&ports, "listening", 250, 260));
        assert!(!current(&ports, "serving", 250, 300));
        let mut no_fault = [port("serving", None)];
        ports.mark_returns(&mut no_fault, 400);
        assert!(no_fault[0].last_fault.is_none());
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
            // As `follow` does at each read.
            ports.tend();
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
        // Back: the fault is the previous one, still said.
        let now = until("the fault, and served again", &ports, |now| {
            now.iter().any(|port| {
                port.path == board
                    && port.state == "serving"
                    && port.last_fault.as_ref().is_some_and(|fault| {
                        fault.text.contains("simulated fault") && !fault.current
                    })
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

    /// A board whose port comes back (a reset re-enumerates an ESP32's USB-JTAG port) while it says nothing for
    /// longer than Orion's listen (booting, in its ROM loader, or flashed by another program) is left alone by Orion
    /// for good, until it is unplugged; it is listened to again, and served when it says hello (HeliOS 2026-12-09:
    /// a C5 unserved by the app's gateway while it said its hello). The plain port beside it, which never served a
    /// board, stays left alone.
    #[test]
    fn a_board_whose_port_came_back_while_it_was_quiet_is_served_again() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let mcu = SimMcu::start(McuIdentity {
            board: "sim-board".into(),
            shown: "Simulated board".into(),
            chip: "esp32-sim".into(),
            chip_id: 0x0a1b_2c3d_4e5f,
        })
        .expect("the board's port");
        let plain = SimMcu::plain("ESP-ROM:esp32c5\r\n").expect("the plain port");
        let (board_path, plain_path) = (mcu.path().to_owned(), plain.path().to_owned());
        let unplugged = Arc::new(AtomicBool::new(false));
        let ports = DevicePorts::start(PortSource::Listed(Arc::new({
            let unplugged = Arc::clone(&unplugged);
            move || {
                let mut listed = vec![Candidate {
                    path: plain_path.clone(),
                    usb: None,
                }];
                if !unplugged.load(Ordering::Relaxed) {
                    listed.push(Candidate {
                        path: board_path.clone(),
                        usb: None,
                    });
                }
                listed
            }
        })));
        let board = mcu.path().display().to_string();
        let plain = plain.path().display().to_string();
        until("served", &ports, |now| {
            now.iter()
                .any(|port| port.path == board && port.state == "serving")
        });
        // A reset: the port goes, and comes back while the board boots without a word until it is seen left alone
        // (on a timed quiet spell a loaded computer missed that, and found it served again: gate, 2026-12-11).
        mcu.quiet(Duration::from_secs(600));
        unplugged.store(true, Ordering::Relaxed);
        until("its port gone", &ports, |now| {
            now.iter().all(|port| port.path != board)
        });
        unplugged.store(false, Ordering::Relaxed);
        // Left alone, or already asked to listen again (the read just before tended it).
        until("left alone while quiet", &ports, |now| {
            now.iter().any(|port| {
                port.path == board
                    && (port.state == "left_alone"
                        || port.why.as_deref() == Some("asked to listen again"))
            })
        });
        mcu.speak();
        until("served again once it says hello", &ports, |now| {
            now.iter()
                .any(|port| port.path == board && port.state == "serving")
        });
        assert!(
            ports
                .ports()
                .iter()
                .any(|port| port.path == plain && port.state == "left_alone"),
            "{:?}",
            ports.ports()
        );
    }
}
