//! Controller package, product, and gateway-board management (F6).
//!
//! Bridges `atlas-controller` (pure-Rust SSH `.ipk` install/remove), `atlas-controller-info`
//! (Orion `NodeFacts` and resources), `atlas-controller-products` (catalog `.ipk` offers), and
//! `atlas-controller-reach` (boards in USB boot behind a controller gateway) into async
//! `controller.*` calls for the desktop app.
//!
//! In `Mode::Sim`, an in-memory controller model backs every call deterministically so click tests
//! exercise the entire install -> products -> boards-behind -> remove flow without touching any
//! network or hardware.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use atlas_controller::{Installer, Offer, SshAuth, SshInstaller, SshTarget, package};
use atlas_topics::{Hardware, Scalar};
use atlas_types::{DeviceKey, LinkId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::call::{CallError, CallResult, args};
use crate::core::{Core, Mode};

/// Default package name for the base controller gateway bundle.
const DEFAULT_PACKAGE: &str = "controller-orion";

/// One product package row returned to the UI.
#[derive(Clone, Debug, Serialize)]
pub struct ProductRow {
    pub name: String,
    pub version: String,
    pub arch: String,
    pub size: u64,
    pub signed: bool,
    pub description: Option<String>,
    pub installed_version: Option<String>,
    pub offer: String,
}

/// One board in USB boot behind a controller gateway.
#[derive(Clone, Debug, Serialize)]
pub struct BehindRow {
    pub port: String,
    pub serial: Option<String>,
    pub models: Vec<String>,
}

/// One live Lemnos hardware reading exposed on a controller.
#[derive(Clone, Debug, Serialize)]
pub struct HardwareReadingRow {
    pub name: String,
    pub number: Option<f64>,
    pub text: Option<String>,
    pub unit: Option<String>,
}

/// One live Lemnos hardware device exposed on a controller (CPU, RAM, load, temp, storage, netdev, USB).
#[derive(Clone, Debug, Serialize)]
pub struct HardwareDeviceRow {
    pub name: String,
    pub shown: String,
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus: Option<String>,
    pub state: Option<String>,
    pub health: Option<String>,
    #[serde(default)]
    pub contracts: Vec<String>,
    pub readings: Vec<HardwareReadingRow>,
}

/// Snapshot of one controller's Orion/package/products/gateway state.
#[derive(Clone, Debug, Serialize)]
pub struct ControllerStatus {
    pub id: String,
    pub host: String,
    pub package_available: bool,
    pub orion_installed: bool,
    pub orion_version: Option<String>,
    pub orion_reachable: bool,
    pub gateway: bool,
    pub node: Option<NodeRow>,
    pub resources: Vec<ResourceRow>,
    pub products: Vec<ProductRow>,
    pub boards_behind: Vec<BehindRow>,
    pub hardware: Vec<HardwareDeviceRow>,
    /// Why `hardware` is empty when it could not be read: no session to the controller's node, or a read that did
    /// not get through (the session's own reason). `None` when the read was made, and when it was not asked.
    pub hardware_error: Option<String>,
    pub ssh_error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct NodeRow {
    pub name: String,
    pub state: Option<String>,
    pub clock: Option<String>,
    pub recovery_why: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ResourceRow {
    pub name: String,
    pub kind: String,
    pub state: String,
}

/// Simulated state per controller id (used only in `Mode::Sim`).
#[derive(Clone, Debug)]
struct SimState {
    orion_installed: bool,
    /// A hardware read made to fail (`sim.controller_hardware_problem`), with the reason the page shows.
    hardware_problem: Option<String>,
    orion_version: String,
    installed_products: BTreeMap<String, String>,
    flashed_ports: Vec<String>,
}

impl Default for SimState {
    fn default() -> Self {
        Self {
            orion_installed: false,
            hardware_problem: None,
            orion_version: "2026.1.0".into(),
            installed_products: BTreeMap::new(),
            flashed_ports: Vec::new(),
        }
    }
}

/// Shared controller state owned by [`Core`].
#[derive(Debug, Default)]
pub struct Controllers {
    sim: Mutex<BTreeMap<String, SimState>>,
    orion_ready: Mutex<BTreeMap<String, bool>>,
    probing: Mutex<BTreeSet<String>>,
    hardware: Mutex<BTreeMap<String, Arc<Hardware>>>,
}

impl Controllers {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Snapshot of known live Orion readiness per controller id.
    #[must_use]
    pub fn orion_ready_snapshot(&self) -> BTreeMap<String, bool> {
        self.orion_ready
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Simulated devices only: makes the hardware read of controller `id` fail with `reason` (`None` reads again).
    pub fn set_sim_hardware_problem(&self, id: &str, reason: Option<String>) {
        let mut map = self.sim.lock().unwrap_or_else(|e| e.into_inner());
        map.entry(id.to_owned()).or_default().hardware_problem = reason;
    }

    /// Updates cached Orion readiness and returns whether the value changed.
    pub fn set_orion_ready(&self, id: &str, ready: bool) -> bool {
        let mut map = self.orion_ready.lock().unwrap_or_else(|e| e.into_inner());
        let prev = map.insert(id.to_owned(), ready);
        prev != Some(ready)
    }

    fn claim_probe(&self, id: &str) -> bool {
        let map = self.orion_ready.lock().unwrap_or_else(|e| e.into_inner());
        if map.contains_key(id) {
            return false;
        }
        drop(map);
        let mut probing = self.probing.lock().unwrap_or_else(|e| e.into_inner());
        probing.insert(id.to_owned())
    }

    fn finish_probe(&self, id: &str) {
        let mut probing = self.probing.lock().unwrap_or_else(|e| e.into_inner());
        probing.remove(id);
    }

    /// The controller's Lemnos devices, read over its Orion node at `orion+tcp://<host>:9200`, and why there are
    /// none when there are none. Nothing here has a time limit of its own: each call the read makes is bounded by the
    /// session ([`atlas_session::CALL_WAIT`]), and a read that does not get through says why in its snapshot. A cut
    /// at 1400 ms used to end the first read while it was still describing the devices (16 on a SystemCore), and the
    /// page stayed empty with no reason (Lemnos read the board healthy, 2026-12-05).
    async fn read_hardware(
        &self,
        core: &Core,
        host: &str,
    ) -> (Vec<HardwareDeviceRow>, Option<String>) {
        let addr_str = format!("orion+tcp://{host}:9200");
        let Some(sessions) = core.sessions() else {
            return (
                Vec::new(),
                Some(format!(
                    "Atlas keeps no board sessions here, so {addr_str} is not read"
                )),
            );
        };
        let Ok(addr) = addr_str.parse::<orion::Address>() else {
            return (
                Vec::new(),
                Some(format!("{addr_str} is not an Orion address")),
            );
        };
        let reader = {
            let mut map = self.hardware.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = map.get(&addr_str) {
                Arc::clone(existing)
            } else {
                let Some(handle) = sessions.handle(&addr) else {
                    return (
                        Vec::new(),
                        Some(format!(
                            "no session to {addr_str}: the address is turned off in Atlas"
                        )),
                    );
                };
                let hw = Arc::new(Hardware::new(handle, LinkId::new("controller")));
                map.insert(addr_str.clone(), Arc::clone(&hw));
                hw
            }
        };
        let mut snap = reader.snapshot().await;
        if snap.first_samples_due
            || snap.devices.is_empty()
            || snap.devices.iter().all(|d| d.readings.is_empty())
        {
            tokio::time::sleep(Duration::from_millis(420)).await;
            snap = reader.snapshot().await;
        }
        let rows = Self::hardware_rows(&snap);
        let problem = hardware_problem(&addr_str, &snap.connection, rows.len());
        (rows, problem)
    }

    fn hardware_rows(snap: &atlas_topics::Snapshot) -> Vec<HardwareDeviceRow> {
        snap.devices
            .iter()
            .filter(|d| d.listed || !d.readings.is_empty())
            .map(|dev| HardwareDeviceRow {
                name: dev.name.clone(),
                shown: dev.shown_name().to_owned(),
                kind: dev.kind.get().cloned(),
                bus: dev.bus.get().cloned(),
                state: dev.state.get().map(|s| format!("{s:?}").to_lowercase()),
                health: dev.health.get().cloned(),
                contracts: dev
                    .contracts
                    .iter()
                    .filter_map(|c| c.tag.get().cloned())
                    .collect(),
                readings: dev
                    .readings
                    .iter()
                    .map(|r| {
                        let (number, text) = match &r.value {
                            Some(Scalar::Number(n)) => (Some(*n), None),
                            Some(Scalar::Switch(b)) => {
                                (None, Some(if *b { "on" } else { "off" }.to_owned()))
                            }
                            Some(Scalar::Text(t)) => (None, Some(t.clone())),
                            Some(Scalar::Numbers(ns)) => (
                                None,
                                Some(
                                    ns.iter()
                                        .map(|n| format!("{n:.2}"))
                                        .collect::<Vec<_>>()
                                        .join(", "),
                                ),
                            ),
                            None => (None, None),
                        };
                        HardwareReadingRow {
                            name: r.name.clone(),
                            number,
                            text,
                            unit: r.unit.get().cloned(),
                        }
                    })
                    .collect(),
            })
            .collect()
    }

    fn sim_status(&self, id: &str, host: &str) -> ControllerStatus {
        let map = self.sim.lock().unwrap_or_else(|e| e.into_inner());
        let state = map.get(id).cloned().unwrap_or_default();
        let catalog = [
            (
                "controller-vision-bridge",
                "1.2.0",
                "aarch64",
                1_482_240u64,
                true,
                "Routes camera telemetry and vision topics to the robot network.",
            ),
            (
                "controller-can-monitor",
                "0.9.4",
                "aarch64",
                642_048u64,
                true,
                "Publishes bus utilization and fault counters over Orion.",
            ),
            (
                "controller-diag-tools",
                "0.4.1",
                "all",
                128_512u64,
                false,
                "Optional field diagnostic utilities for bench testing.",
            ),
        ];
        let products = catalog
            .into_iter()
            .map(|(name, ver, arch, size, signed, desc)| {
                let installed_version = state.installed_products.get(name).cloned();
                let offer = match installed_version.as_deref() {
                    None => "install",
                    Some(cur) if cur == ver => "current",
                    Some(_) => "update",
                };
                ProductRow {
                    name: name.into(),
                    version: ver.into(),
                    arch: arch.into(),
                    size,
                    signed,
                    description: Some(desc.into()),
                    installed_version,
                    offer: offer.into(),
                }
            })
            .collect();
        let (node, resources, boards_behind, hardware) = if state.orion_installed {
            (
                Some(NodeRow {
                    name: format!("controller-{host}"),
                    state: Some("running".into()),
                    clock: Some("synced".into()),
                    recovery_why: None,
                }),
                vec![
                    ResourceRow {
                        name: "gateway".into(),
                        kind: "atlas.gateway".into(),
                        state: "ready".into(),
                    },
                    ResourceRow {
                        name: "usb-boot.1-1".into(),
                        kind: "atlas.usb-boot".into(),
                        state: "ready".into(),
                    },
                ],
                vec![BehindRow {
                    port: "1-1".into(),
                    serial: Some("sim-001".into()),
                    models: vec!["Compute board".into()],
                }],
                vec![
                    HardwareDeviceRow {
                        name: "lemnos.stats".into(),
                        shown: "System Stats".into(),
                        kind: Some("stats".into()),
                        bus: Some("soc".into()),
                        state: Some("running".into()),
                        health: Some("ok".into()),
                        contracts: vec!["system.stats/1".into()],
                        readings: vec![
                            HardwareReadingRow {
                                name: "cpu_busy".into(),
                                number: Some(21.4),
                                text: None,
                                unit: Some("%".into()),
                            },
                            HardwareReadingRow {
                                name: "load_1m".into(),
                                number: Some(0.42),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "load_5m".into(),
                                number: Some(0.38),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "load_15m".into(),
                                number: Some(0.31),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "mem_total_kib".into(),
                                number: Some(2_097_152.0),
                                text: None,
                                unit: Some("KiB".into()),
                            },
                            HardwareReadingRow {
                                name: "mem_available_kib".into(),
                                number: Some(1_441_792.0),
                                text: None,
                                unit: Some("KiB".into()),
                            },
                            HardwareReadingRow {
                                name: "mem_cached_kib".into(),
                                number: Some(290_816.0),
                                text: None,
                                unit: Some("KiB".into()),
                            },
                            HardwareReadingRow {
                                name: "uptime_s".into(),
                                number: Some(14_820.0),
                                text: None,
                                unit: Some("s".into()),
                            },
                        ],
                    },
                    HardwareDeviceRow {
                        name: "lemnos.cpu-thermal".into(),
                        shown: "CPU Thermal".into(),
                        kind: Some("thermal".into()),
                        bus: Some("thermal".into()),
                        state: Some("running".into()),
                        health: Some("ok".into()),
                        contracts: vec!["thermal/1".into()],
                        readings: vec![HardwareReadingRow {
                            name: "temperature".into(),
                            number: Some(46.2),
                            text: None,
                            unit: Some("°C".into()),
                        }],
                    },
                    HardwareDeviceRow {
                        name: "lemnos.storage-root".into(),
                        shown: "Storage /".into(),
                        kind: Some("storage".into()),
                        bus: Some("mmcblk0".into()),
                        state: Some("running".into()),
                        health: Some("ok".into()),
                        contracts: vec!["storage/1".into()],
                        readings: vec![
                            HardwareReadingRow {
                                name: "available_kib".into(),
                                number: Some(19_512_320.0),
                                text: None,
                                unit: Some("KiB".into()),
                            },
                            HardwareReadingRow {
                                name: "total_kib".into(),
                                number: Some(29_622_272.0),
                                text: None,
                                unit: Some("KiB".into()),
                            },
                            HardwareReadingRow {
                                name: "used_permille".into(),
                                number: Some(341.0),
                                text: None,
                                unit: Some("‰".into()),
                            },
                        ],
                    },
                    HardwareDeviceRow {
                        name: "lemnos.can-s0".into(),
                        shown: "CAN S0".into(),
                        kind: Some("can".into()),
                        bus: Some("spi0.0".into()),
                        state: Some("running".into()),
                        health: Some("ok".into()),
                        contracts: vec!["can/1".into()],
                        readings: vec![
                            HardwareReadingRow {
                                name: "interface".into(),
                                number: None,
                                text: Some("can_s0".into()),
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_state".into(),
                                number: None,
                                text: Some("error-active".into()),
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bitrate".into(),
                                number: Some(1_000_000.0),
                                text: None,
                                unit: Some("bit/s".into()),
                            },
                            HardwareReadingRow {
                                name: "rx_frames".into(),
                                number: Some(48_210.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "tx_frames".into(),
                                number: Some(31_404.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "rx_errors".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "tx_errors".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_off".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_load".into(),
                                number: Some(38.5),
                                text: None,
                                unit: Some("%".into()),
                            },
                        ],
                    },
                    HardwareDeviceRow {
                        name: "lemnos.can-s1".into(),
                        shown: "CAN S1".into(),
                        kind: Some("can".into()),
                        bus: Some("spi0.1".into()),
                        state: Some("running".into()),
                        health: Some("ok".into()),
                        contracts: vec!["can/1".into()],
                        readings: vec![
                            HardwareReadingRow {
                                name: "interface".into(),
                                number: None,
                                text: Some("can_s1".into()),
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_state".into(),
                                number: None,
                                text: Some("error-active".into()),
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bitrate".into(),
                                number: Some(1_000_000.0),
                                text: None,
                                unit: Some("bit/s".into()),
                            },
                            HardwareReadingRow {
                                name: "rx_frames".into(),
                                number: Some(29_840.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "tx_frames".into(),
                                number: Some(18_910.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "rx_errors".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "tx_errors".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_off".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_load".into(),
                                number: Some(24.2),
                                text: None,
                                unit: Some("%".into()),
                            },
                        ],
                    },
                    HardwareDeviceRow {
                        name: "lemnos.can-s2".into(),
                        shown: "CAN S2".into(),
                        kind: Some("can".into()),
                        bus: Some("spi1.0".into()),
                        state: Some("running".into()),
                        health: Some("ok".into()),
                        contracts: vec!["can/1".into()],
                        readings: vec![
                            HardwareReadingRow {
                                name: "interface".into(),
                                number: None,
                                text: Some("can_s2".into()),
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_state".into(),
                                number: None,
                                text: Some("error-active".into()),
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bitrate".into(),
                                number: Some(1_000_000.0),
                                text: None,
                                unit: Some("bit/s".into()),
                            },
                            HardwareReadingRow {
                                name: "rx_frames".into(),
                                number: Some(16_420.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "tx_frames".into(),
                                number: Some(11_205.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "rx_errors".into(),
                                number: Some(1.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "tx_errors".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_off".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_load".into(),
                                number: Some(15.8),
                                text: None,
                                unit: Some("%".into()),
                            },
                        ],
                    },
                    HardwareDeviceRow {
                        name: "lemnos.can-s3".into(),
                        shown: "CAN S3".into(),
                        kind: Some("can".into()),
                        bus: Some("spi1.1".into()),
                        state: Some("running".into()),
                        health: Some("ok".into()),
                        contracts: vec!["can/1".into()],
                        readings: vec![
                            HardwareReadingRow {
                                name: "interface".into(),
                                number: None,
                                text: Some("can_s3".into()),
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_state".into(),
                                number: None,
                                text: Some("error-active".into()),
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bitrate".into(),
                                number: Some(500_000.0),
                                text: None,
                                unit: Some("bit/s".into()),
                            },
                            HardwareReadingRow {
                                name: "rx_frames".into(),
                                number: Some(9_140.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "tx_frames".into(),
                                number: Some(6_480.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "rx_errors".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "tx_errors".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_off".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_load".into(),
                                number: Some(9.4),
                                text: None,
                                unit: Some("%".into()),
                            },
                        ],
                    },
                    HardwareDeviceRow {
                        name: "lemnos.can-s4".into(),
                        shown: "CAN S4".into(),
                        kind: Some("can".into()),
                        bus: Some("spi2.0".into()),
                        state: Some("running".into()),
                        health: Some("ok".into()),
                        contracts: vec!["can/1".into()],
                        readings: vec![
                            HardwareReadingRow {
                                name: "interface".into(),
                                number: None,
                                text: Some("can_s4".into()),
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_state".into(),
                                number: None,
                                text: Some("error-active".into()),
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bitrate".into(),
                                number: Some(1_000_000.0),
                                text: None,
                                unit: Some("bit/s".into()),
                            },
                            HardwareReadingRow {
                                name: "rx_frames".into(),
                                number: Some(3_820.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "tx_frames".into(),
                                number: Some(2_190.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "rx_errors".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "tx_errors".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_off".into(),
                                number: Some(0.0),
                                text: None,
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "bus_load".into(),
                                number: Some(4.1),
                                text: None,
                                unit: Some("%".into()),
                            },
                        ],
                    },
                    HardwareDeviceRow {
                        name: "lemnos.net".into(),
                        shown: "Network".into(),
                        kind: Some("network".into()),
                        bus: Some("netdev".into()),
                        state: Some("running".into()),
                        health: Some("ok".into()),
                        contracts: vec!["network/1".into()],
                        readings: vec![
                            HardwareReadingRow {
                                name: "eth0".into(),
                                number: None,
                                text: Some("up 1000Mb/s".into()),
                                unit: None,
                            },
                            HardwareReadingRow {
                                name: "usb0".into(),
                                number: None,
                                text: Some("up 172.27.0.1".into()),
                                unit: None,
                            },
                        ],
                    },
                    HardwareDeviceRow {
                        name: "lemnos.usb".into(),
                        shown: "USB Topology".into(),
                        kind: Some("usb".into()),
                        bus: Some("usb".into()),
                        state: Some("running".into()),
                        health: Some("ok".into()),
                        contracts: vec!["usb/1".into()],
                        readings: vec![HardwareReadingRow {
                            name: "devices".into(),
                            number: Some(2.0),
                            text: None,
                            unit: None,
                        }],
                    },
                ],
            )
        } else {
            (None, Vec::new(), Vec::new(), Vec::new())
        };
        ControllerStatus {
            id: id.into(),
            host: host.into(),
            package_available: true,
            orion_installed: state.orion_installed,
            orion_version: state.orion_installed.then_some(state.orion_version),
            orion_reachable: state.orion_installed,
            gateway: state.orion_installed,
            node,
            resources,
            products,
            boards_behind,
            hardware_error: state.hardware_problem.clone(),
            hardware: if state.hardware_problem.is_some() {
                Vec::new()
            } else {
                hardware
            },
            ssh_error: None,
        }
    }
}

/// Why a controller's hardware read shows nothing, when it shows nothing: the read did not get through (the
/// session's reason), or it did and the node lists no Lemnos device. `None` when there are rows.
fn hardware_problem(
    address: &str,
    connection: &atlas_topics::Connection,
    rows: usize,
) -> Option<String> {
    if rows > 0 {
        return None;
    }
    Some(match connection {
        atlas_topics::Connection::Stale { reason, .. } => {
            format!("{address} was not read: {reason}")
        }
        atlas_topics::Connection::Live => {
            format!("{address} answered, and its node lists no Lemnos devices")
        }
    })
}

#[derive(Deserialize)]
struct StatusArgs {
    id: String,
    #[serde(default)]
    user: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    catalog_dir: Option<String>,
}

#[derive(Deserialize)]
struct InstallArgs {
    id: String,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    user: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    key: Option<String>,
}

#[derive(Deserialize)]
struct RemoveArgs {
    id: String,
    #[serde(default)]
    package: Option<String>,
    #[serde(default)]
    user: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    key: Option<String>,
}

#[derive(Deserialize)]
struct ProductArgs {
    id: String,
    name: String,
    #[serde(default)]
    catalog_dir: Option<String>,
    #[serde(default)]
    user: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    key: Option<String>,
}

#[derive(Deserialize)]
struct FlashBehindArgs {
    id: String,
    port: String,
    #[serde(default)]
    path: Option<String>,
}

fn host_of(core: &Core, id: &str) -> Result<String, CallError> {
    let key = DeviceKey::parse(id)
        .ok_or_else(|| CallError(format!("`{id}` is not a valid device key")))?;
    let address = core
        .with_inventory(|inv| inv.get(&key).map(|rec| rec.identity.address.clone()))
        .ok_or_else(|| CallError(format!("unknown controller `{id}`")))?;
    let stripped = address
        .split_once("://")
        .map_or(address.as_str(), |(_, rest)| rest);
    let host = stripped.split(':').next().unwrap_or(stripped).trim();
    if host.is_empty() {
        return Err(CallError(format!(
            "controller `{id}` has no reachable address"
        )));
    }
    Ok(host.to_owned())
}

fn candidate_users(id: &str, explicit: Option<String>) -> Vec<String> {
    if let Some(u) = explicit.filter(|s| !s.trim().is_empty()) {
        return vec![u.trim().to_owned()];
    }
    let mut users = Vec::new();
    if let Some((family, _)) = id.split_once(':') {
        let fam = family.trim();
        if !fam.is_empty() {
            users.push(fam.to_owned());
        }
    }
    for fallback in ["admin", "root"] {
        if !users.iter().any(|u| u == fallback) {
            users.push(fallback.to_owned());
        }
    }
    users
}

/// Spawns a non-blocking TCP + Orion check for a newly discovered controller so `Devices`
/// and `Sidebar` reflect live Orion readiness immediately without showing a stale "Needs Orion" badge.
pub fn probe_orion_in_background(core: Core, id: String, address: String) {
    if !core.controllers().claim_probe(&id) {
        return;
    }
    let stripped = address
        .split_once("://")
        .map_or(address.as_str(), |(_, rest)| rest);
    let host = stripped
        .split(':')
        .next()
        .unwrap_or(stripped)
        .trim()
        .to_owned();
    if host.is_empty() {
        core.controllers().finish_probe(&id);
        return;
    }
    tokio::spawn(async move {
        let sock_addr = format!("{host}:9200");
        let tcp_open = tokio::time::timeout(
            std::time::Duration::from_millis(600),
            tokio::net::TcpStream::connect(&sock_addr),
        )
        .await
        .is_ok_and(|res| res.is_ok());
        let ready = if tcp_open {
            let orion_addr = format!("orion+tcp://{host}:9200");
            tokio::task::spawn_blocking(move || {
                let Ok(addr) = orion_addr.parse::<orion::Address>() else {
                    return false;
                };
                orion::Orion::connect_once(&addr, "atlas-probe", orion::Options::default()).is_ok()
            })
            .await
            .unwrap_or(false)
        } else {
            false
        };
        let changed = core.controllers().set_orion_ready(&id, ready);
        core.controllers().finish_probe(&id);
        if changed {
            core.refresh_inventory();
        }
    });
}

fn is_orion_package(name: &str) -> bool {
    name == DEFAULT_PACKAGE || name == "orion" || name == "systemcore-orion"
}

fn is_bundle_package(name: &str) -> bool {
    is_orion_package(name)
        || name.starts_with("systemcore-")
        || name.starts_with("controller-")
        || name.ends_with("-lemnos")
        || name.ends_with("-lemnosd")
        || name.ends_with("-lemnos-orion")
        || name.ends_with("-config")
        || name.contains("helios-ui")
        || name.contains("helios-api")
}

/// Resolves ALL bundle `.ipk` packages in the catalog directory ordered for 1-click unified
/// SystemCore install: orion -> lemnos -> lemnosd -> lemnos-orion -> config -> helios-ui -> helios-api -> extras.
fn resolve_bundle_ipks(catalog_dir: Option<&std::path::Path>) -> Vec<PathBuf> {
    let Some(dir) = catalog_dir else {
        return Vec::new();
    };
    let Ok(mut entries) = atlas_controller_products::scan_catalog(dir) else {
        return Vec::new();
    };
    let rank = |name: &str| -> u8 {
        if is_orion_package(name) {
            0
        } else if name.ends_with("-lemnos") || name == "lemnos" {
            1
        } else if name.contains("lemnosd") {
            2
        } else if name.contains("lemnos-orion") {
            3
        } else if name.contains("config") {
            4
        } else if name.contains("helios-ui") {
            5
        } else if name.contains("helios-api") {
            6
        } else {
            7
        }
    };
    entries.sort_by(|a, b| {
        rank(&a.package.name)
            .cmp(&rank(&b.package.name))
            .then_with(|| a.package.name.cmp(&b.package.name))
    });
    entries.into_iter().map(|e| e.path).collect()
}

fn build_ssh(
    host: &str,
    package_name: &str,
    user: Option<String>,
    password: Option<String>,
    key: Option<String>,
) -> SshInstaller {
    let login = user
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| "admin".into());
    let mut target = SshTarget::new(host, login, package_name);
    target.auth = if let Some(k) = key.filter(|k| !k.trim().is_empty()) {
        SshAuth::PublicKey(PathBuf::from(k))
    } else if let Some(p) = password {
        SshAuth::Password(p)
    } else {
        SshAuth::DefaultKeys {
            fallback_password: Some(String::new()),
        }
    };
    SshInstaller::new(target)
}

fn default_catalog_dir(explicit: Option<String>) -> Option<PathBuf> {
    if let Some(p) = explicit.filter(|s| !s.trim().is_empty()).map(PathBuf::from)
        && p.is_dir()
    {
        return Some(p);
    }
    if let Some(p) = std::env::var_os("ATLAS_CONTROLLER_CATALOG").map(PathBuf::from)
        && p.is_dir()
    {
        return Some(p);
    }
    // Check bundled directories beside the binary, in user data, and in the local Gaia work tree.
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("controller-packages"));
        candidates.push(dir.join("packages"));
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        candidates.push(home.join(".local/share/atlas/controller-packages"));
    }
    candidates.push(PathBuf::from(
        "/mnt/ssd-samsung/gaia/work/systemcore-package",
    ));
    candidates.into_iter().find(|p| p.is_dir())
}

/// Auto-resolves the primary Orion `.ipk` controller package from the catalog directory so
/// one-click "Install Orion" never forces a file picker dialog.
fn auto_resolve_orion_ipk(catalog_dir: Option<&std::path::Path>) -> Option<PathBuf> {
    let dir = catalog_dir?;
    let entries = atlas_controller_products::scan_catalog(dir).ok()?;
    // Prefer the Orion package matching `DEFAULT_PACKAGE` or containing "orion".
    entries
        .iter()
        .find(|e| e.package.name == DEFAULT_PACKAGE || e.package.name.contains("orion"))
        .or_else(|| entries.first())
        .map(|e| e.path.clone())
}

fn offer_word(offer: &Offer) -> &'static str {
    match offer {
        Offer::Install { .. } => "install",
        Offer::Update { .. } => "update",
        Offer::Current { .. } => "current",
    }
}

/// Routes `controller.*` calls.
pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    match name {
        "controller.hardware" => {
            #[derive(Deserialize)]
            struct HwArgs {
                id: String,
            }
            let a: HwArgs = args(name, arguments)?;
            let host = host_of(core, &a.id)?;
            let now_ms = crate::core::now_ms();
            if *core.mode() == Mode::Sim {
                let mut status = core.controllers().sim_status(&a.id, &host);
                // Add subtle realistic live oscillation in sim mode so sparklines animate smoothly.
                let phase = (now_ms as f64 / 1500.0).sin();
                let ticks = (crate::started().elapsed().as_millis() / 250) as f64;
                for (dev_idx, dev) in status.hardware.iter_mut().enumerate() {
                    let bus_phase = ((now_ms as f64 / 1100.0) + dev_idx as f64 * 0.9).sin();
                    let rate_scale = (5usize.saturating_sub(dev_idx.min(4))) as f64;
                    for r in &mut dev.readings {
                        if let Some(n) = r.number.as_mut() {
                            match r.name.as_str() {
                                "usage" | "cpu_busy" => {
                                    *n = ((*n + phase * 4.5).clamp(4.0, 96.0) * 10.0).round() / 10.0
                                }
                                "load_1m" => {
                                    *n = ((*n + phase * 0.12).max(0.05) * 100.0).round() / 100.0
                                }
                                "soc_temp" | "temperature" => {
                                    *n = ((*n + phase * 1.1) * 10.0).round() / 10.0
                                }
                                "mem_available_kib" => {
                                    *n = (*n - phase * 28_672.0)
                                        .clamp(262_144.0, 1_900_000.0)
                                        .round()
                                }
                                "used_mb" => *n = (*n + phase * 24.0).clamp(256.0, 1800.0).round(),
                                "rx_frames" => {
                                    *n += (ticks * (14.0 * rate_scale) + bus_phase.abs() * 18.0)
                                        .round()
                                }
                                "tx_frames" => {
                                    *n += (ticks * (9.0 * rate_scale) + bus_phase.abs() * 11.0)
                                        .round()
                                }
                                "bus_load" => {
                                    *n = ((*n + bus_phase * 4.2).clamp(1.0, 92.0) * 10.0).round()
                                        / 10.0
                                }
                                _ => {}
                            }
                        }
                    }
                }
                return Ok(json!({
                    "id": a.id,
                    "host": host,
                    "hardware": status.hardware,
                    "hardware_error": status.hardware_error,
                    "ts_ms": now_ms,
                }));
            }
            let (hardware, hardware_error) = core.controllers().read_hardware(core, &host).await;
            if let Some(why) = &hardware_error {
                core.log()
                    .breadcrumb(&format!("controller.hardware {}: {why}", a.id));
            }
            Ok(json!({
                "id": a.id,
                "host": host,
                "hardware": hardware,
                "hardware_error": hardware_error,
                "ts_ms": now_ms,
            }))
        }
        "controller.status" => {
            let a: StatusArgs = args(name, arguments)?;
            let host = host_of(core, &a.id)?;
            if *core.mode() == Mode::Sim {
                let status = core.controllers().sim_status(&a.id, &host);
                if core
                    .controllers()
                    .set_orion_ready(&a.id, status.orion_reachable || status.orion_installed)
                {
                    core.refresh_inventory();
                }
                return serde_json::to_value(status).map_err(|e| CallError(e.to_string()));
            }
            let mut status = real_status(
                &a.id,
                &host,
                a.user,
                a.password,
                a.key,
                default_catalog_dir(a.catalog_dir),
            )
            .await;
            if status.orion_reachable {
                (status.hardware, status.hardware_error) =
                    core.controllers().read_hardware(core, &host).await;
            }
            if core
                .controllers()
                .set_orion_ready(&a.id, status.orion_reachable || status.orion_installed)
            {
                core.refresh_inventory();
            }
            serde_json::to_value(status).map_err(|e| CallError(e.to_string()))
        }
        "controller.install" => {
            let a: InstallArgs = args(name, arguments)?;
            let host = host_of(core, &a.id)?;
            core.log()
                .breadcrumb(&format!("controller install on {} ({host})", a.id));
            if *core.mode() == Mode::Sim {
                let mut map = core
                    .controllers()
                    .sim
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let entry = map.entry(a.id.clone()).or_default();
                entry.orion_installed = true;
                drop(map);
                if core.controllers().set_orion_ready(&a.id, true) {
                    core.refresh_inventory();
                }
                let status = core.controllers().sim_status(&a.id, &host);
                return serde_json::to_value(status).map_err(|e| CallError(e.to_string()));
            }
            let catalog_dir = default_catalog_dir(None);
            let paths: Vec<PathBuf> = match a.path.filter(|p| !p.trim().is_empty()) {
                Some(p) => vec![PathBuf::from(p)],
                None => {
                    let bundle = resolve_bundle_ipks(catalog_dir.as_deref());
                    if bundle.is_empty() {
                        match auto_resolve_orion_ipk(catalog_dir.as_deref()) {
                            Some(found) => vec![found],
                            None => {
                                return Err(CallError(
                                    "No built-in controller bundle (.ipk) found in catalog; set ATLAS_CONTROLLER_CATALOG or place packages in ~/.local/share/atlas/controller-packages.".into(),
                                ));
                            }
                        }
                    } else {
                        bundle
                    }
                }
            };
            // Load every `.ipk` in the bundle upfront, then upload and install them in ONE
            // atomic `opkg install` command so dependencies resolve cleanly and all 5 systemd
            // units (`orion-comm`, `orion-node`, `lemnosd`, `lemnos-orion`, `atlas-gateway`)
            // start together after `systemd-sysusers`.
            let packages = tokio::task::spawn_blocking(move || {
                paths
                    .into_iter()
                    .map(|path| package::load_any(&path))
                    .collect::<Result<Vec<_>, _>>()
            })
            .await
            .map_err(|e| CallError(e.to_string()))?
            .map_err(|e| CallError(e.to_string()))?;

            let primary_name = packages
                .iter()
                .find(|p| is_orion_package(&p.name))
                .or_else(|| packages.first())
                .map_or(DEFAULT_PACKAGE, |p| p.name.as_str())
                .to_owned();

            let mut last_err = None;
            let mut installed_bundle = None;
            for login in candidate_users(&a.id, a.user) {
                let installer = build_ssh(
                    &host,
                    &primary_name,
                    Some(login),
                    a.password.clone(),
                    a.key.clone(),
                );
                match installer.install_bundle(&packages).await {
                    Ok(list) => {
                        installed_bundle = Some(list);
                        break;
                    }
                    Err(err) => {
                        last_err = Some(err.to_string());
                    }
                }
            }
            let installed_list = installed_bundle.ok_or_else(|| {
                CallError(last_err.unwrap_or_else(|| "controller SSH bundle install failed".into()))
            })?;
            let mut primary_version = String::new();
            let mut installed_names = Vec::with_capacity(installed_list.len());
            for inst in installed_list {
                if primary_version.is_empty() || is_orion_package(&inst.name) {
                    primary_version = inst.version.clone();
                }
                installed_names.push(format!("{} {}", inst.name, inst.version));
            }
            core.controllers().set_orion_ready(&a.id, true);
            core.refresh_inventory();
            Ok(json!({
                "installed": true,
                "name": installed_names.join(", "),
                "packages": installed_names,
                "version": primary_version,
                "host": host,
            }))
        }
        "controller.remove" => {
            let a: RemoveArgs = args(name, arguments)?;
            let host = host_of(core, &a.id)?;
            core.log()
                .breadcrumb(&format!("controller remove on {} ({host})", a.id));
            if *core.mode() == Mode::Sim {
                let mut map = core
                    .controllers()
                    .sim
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let entry = map.entry(a.id.clone()).or_default();
                entry.orion_installed = false;
                entry.installed_products.clear();
                drop(map);
                if core.controllers().set_orion_ready(&a.id, false) {
                    core.refresh_inventory();
                }
                let status = core.controllers().sim_status(&a.id, &host);
                return serde_json::to_value(status).map_err(|e| CallError(e.to_string()));
            }
            let mut last_err = None;
            let mut removed_all: Vec<String> = Vec::new();
            for login in candidate_users(&a.id, a.user) {
                let probe = build_ssh(
                    &host,
                    DEFAULT_PACKAGE,
                    Some(login.clone()),
                    a.password.clone(),
                    a.key.clone(),
                );
                let to_remove: Vec<String> = if let Some(explicit) = a.package.clone() {
                    vec![explicit]
                } else if let Ok(list) = probe.list_installed("").await {
                    let mut pkgs: Vec<String> = list
                        .into_iter()
                        .filter(|p| is_bundle_package(&p.name))
                        .map(|p| p.name)
                        .collect();
                    // Remove reverse-dependency order: helios-api/ui -> config -> lemnos -> extras -> orion
                    let rev_rank = |n: &str| -> u8 {
                        if n.contains("helios-api") || n.contains("helios-ui") {
                            0
                        } else if n.contains("config") {
                            1
                        } else if n.contains("lemnos") {
                            2
                        } else if is_orion_package(n) {
                            4
                        } else {
                            3
                        }
                    };
                    pkgs.sort_by_key(|n| rev_rank(n));
                    if pkgs.is_empty() {
                        vec![DEFAULT_PACKAGE.to_owned()]
                    } else {
                        pkgs
                    }
                } else {
                    vec![DEFAULT_PACKAGE.to_owned()]
                };
                let mut ok_any = false;
                for pkg_name in to_remove {
                    let installer = build_ssh(
                        &host,
                        &pkg_name,
                        Some(login.clone()),
                        a.password.clone(),
                        a.key.clone(),
                    );
                    match installer.remove().await {
                        Ok(()) => {
                            removed_all.push(pkg_name);
                            ok_any = true;
                        }
                        Err(err) => {
                            last_err = Some(err.to_string());
                        }
                    }
                }
                if ok_any {
                    break;
                }
            }
            if removed_all.is_empty() {
                return Err(CallError(
                    last_err.unwrap_or_else(|| "controller SSH remove failed".into()),
                ));
            }
            core.controllers().set_orion_ready(&a.id, false);
            core.refresh_inventory();
            Ok(json!({
                "removed": true,
                "package": removed_all.join(", "),
                "packages": removed_all,
            }))
        }
        "controller.install_product" => {
            let a: ProductArgs = args(name, arguments)?;
            let host = host_of(core, &a.id)?;
            core.log().breadcrumb(&format!(
                "controller install product {} on {}",
                a.name, a.id
            ));
            if *core.mode() == Mode::Sim {
                let mut map = core
                    .controllers()
                    .sim
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let entry = map.entry(a.id.clone()).or_default();
                if !entry.orion_installed {
                    return Err(CallError(
                        "Install Orion on this controller before installing product packages."
                            .into(),
                    ));
                }
                let ver = match a.name.as_str() {
                    "controller-vision-bridge" => "1.2.0",
                    "controller-can-monitor" => "0.9.4",
                    "controller-diag-tools" => "0.4.1",
                    _ => "1.0.0",
                };
                if core.settings().security && a.name == "controller-diag-tools" {
                    return Err(CallError(
                        "refusing unsigned package controller-diag-tools 0.4.1: security requires a signature"
                            .into(),
                    ));
                }
                entry
                    .installed_products
                    .insert(a.name.clone(), ver.to_owned());
                drop(map);
                let status = core.controllers().sim_status(&a.id, &host);
                return serde_json::to_value(status).map_err(|e| CallError(e.to_string()));
            }
            let dir = default_catalog_dir(a.catalog_dir).ok_or_else(|| {
                CallError("No controller product catalog directory is configured.".into())
            })?;
            let entries =
                tokio::task::spawn_blocking(move || atlas_controller_products::scan_catalog(&dir))
                    .await
                    .map_err(|e| CallError(e.to_string()))?
                    .map_err(|e| CallError(e.to_string()))?;
            let entry = entries
                .into_iter()
                .find(|e| e.package.name == a.name)
                .ok_or_else(|| CallError(format!("product `{}` not found in catalog", a.name)))?;
            let mut last_err = None;
            let mut installed_ok = None;
            for login in candidate_users(&a.id, a.user) {
                let installer = build_ssh(
                    &host,
                    &entry.package.name,
                    Some(login),
                    a.password.clone(),
                    a.key.clone(),
                );
                match atlas_controller_products::install(
                    &installer,
                    &entry,
                    core.settings().security,
                )
                .await
                {
                    Ok(inst) => {
                        installed_ok = Some(inst);
                        break;
                    }
                    Err(err) => {
                        last_err = Some(err.to_string());
                    }
                }
            }
            let installed = installed_ok.ok_or_else(|| {
                CallError(last_err.unwrap_or_else(|| "product install failed".into()))
            })?;
            Ok(json!({
                "installed": true,
                "name": installed.name,
                "version": installed.version,
            }))
        }
        "controller.remove_product" => {
            let a: ProductArgs = args(name, arguments)?;
            let host = host_of(core, &a.id)?;
            core.log()
                .breadcrumb(&format!("controller remove product {} on {}", a.name, a.id));
            if *core.mode() == Mode::Sim {
                let mut map = core
                    .controllers()
                    .sim
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let entry = map.entry(a.id.clone()).or_default();
                entry.installed_products.remove(&a.name);
                drop(map);
                let status = core.controllers().sim_status(&a.id, &host);
                return serde_json::to_value(status).map_err(|e| CallError(e.to_string()));
            }
            let mut last_err = None;
            let mut ok = false;
            for login in candidate_users(&a.id, a.user) {
                let installer = build_ssh(
                    &host,
                    &a.name,
                    Some(login),
                    a.password.clone(),
                    a.key.clone(),
                );
                match atlas_controller_products::remove(&installer).await {
                    Ok(()) => {
                        ok = true;
                        break;
                    }
                    Err(err) => {
                        last_err = Some(err.to_string());
                    }
                }
            }
            if !ok {
                return Err(CallError(
                    last_err.unwrap_or_else(|| "product remove failed".into()),
                ));
            }
            Ok(json!({ "removed": true, "name": a.name }))
        }
        "controller.flash_behind" => {
            let a: FlashBehindArgs = args(name, arguments)?;
            let host = host_of(core, &a.id)?;
            core.log()
                .breadcrumb(&format!("controller flash behind {} port {}", a.id, a.port));
            if *core.mode() == Mode::Sim {
                let mut map = core
                    .controllers()
                    .sim
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let entry = map.entry(a.id.clone()).or_default();
                if !entry.orion_installed {
                    return Err(CallError(
                        "Orion must be installed on the controller to flash boards behind it."
                            .into(),
                    ));
                }
                entry.flashed_ports.push(a.port.clone());
                return Ok(json!({
                    "ok": true,
                    "port": a.port,
                    "detail": format!("Flashed board on controller USB port {}", a.port),
                }));
            }
            let image_path = match a.path.filter(|p| !p.trim().is_empty()) {
                Some(p) => PathBuf::from(p),
                None => {
                    let picker = core.boards().picker().ok_or_else(|| {
                        CallError("this build has no file picker for board images".into())
                    })?;
                    let picked = tokio::task::spawn_blocking(move || {
                        picker.pick(
                            "Choose an image to flash behind this controller",
                            &["flash", "xz", "img"],
                        )
                    })
                    .await
                    .map_err(|e| CallError(e.to_string()))?;
                    let Some(p) = picked else {
                        return Ok(Value::Null);
                    };
                    p
                }
            };
            let orion_addr = format!("orion+tcp://{host}:9200");
            let port = a.port.clone();
            let result = tokio::task::spawn_blocking(move || {
                let addr: orion::Address = orion_addr
                    .parse()
                    .map_err(|e| format!("bad Orion address `{orion_addr}`: {e}"))?;
                let client =
                    orion::Orion::connect_once(&addr, "atlas-app", orion::Options::default())
                        .map_err(|e| format!("could not connect to controller Orion node: {e}"))?;
                let finished = atlas_controller_reach::flash_behind(
                    &client,
                    &port,
                    &image_path,
                    std::time::Duration::from_secs(300),
                    |_, _| {},
                    |_| {},
                )
                .map_err(|e| e.to_string())?;
                Ok::<_, String>(json!({
                    "ok": true,
                    "port": port,
                    "detail": if finished.detail.is_empty() {
                        format!("Flashed board on controller USB port {port}")
                    } else {
                        finished.detail
                    },
                }))
            })
            .await
            .map_err(|e| CallError(e.to_string()))?
            .map_err(CallError)?;
            Ok(result)
        }
        _ => Err(CallError(format!("no call named `{name}` in this build"))),
    }
}

async fn real_status(
    id: &str,
    host: &str,
    user: Option<String>,
    password: Option<String>,
    key: Option<String>,
    catalog_dir: Option<PathBuf>,
) -> ControllerStatus {
    // Run Orion live TCP check and SSH package/product inspection IN PARALLEL so controllers
    // already running Orion report live immediately instead of stalling behind SSH retries.
    let orion_addr = format!("orion+tcp://{host}:9200");
    let orion_fut = async move {
        tokio::task::spawn_blocking(move || {
            let addr: orion::Address = orion_addr.parse().ok()?;
            let client =
                orion::Orion::connect_once(&addr, "atlas-app", orion::Options::default()).ok()?;
            atlas_controller_info::read(&client).ok()
        })
        .await
        .ok()
        .flatten()
    };

    let ssh_fut = async {
        let mut installed_list = Vec::new();
        let mut ssh_error = None;
        for login in candidate_users(id, user) {
            let installer = build_ssh(
                host,
                DEFAULT_PACKAGE,
                Some(login),
                password.clone(),
                key.clone(),
            );
            match installer.list_installed("").await {
                Ok(list) => {
                    installed_list = list;
                    ssh_error = None;
                    break;
                }
                Err(err) => {
                    ssh_error = Some(err.to_string());
                }
            }
        }
        (installed_list, ssh_error)
    };

    let (orion_info, (installed_list, ssh_error)) = tokio::join!(orion_fut, ssh_fut);

    let orion_pkg = installed_list.iter().find(|p| is_orion_package(&p.name));
    let orion_installed = orion_pkg.is_some();
    let orion_version = orion_pkg.map(|p| p.version.clone());

    let mut products = Vec::new();
    if let Some(dir) = catalog_dir
        && let Ok(entries) =
            tokio::task::spawn_blocking(move || atlas_controller_products::scan_catalog(&dir))
                .await
                .unwrap_or(Ok(Vec::new()))
    {
        let offers = atlas_controller_products::offers(&entries, &installed_list);
        for offer in offers {
            products.push(ProductRow {
                name: offer.entry.package.name,
                version: offer.entry.package.version,
                arch: offer.entry.package.arch,
                size: offer.entry.size,
                signed: offer.entry.signed,
                description: offer.entry.description,
                installed_version: offer.installed.map(|i| i.version),
                offer: offer_word(&offer.offer).into(),
            });
        }
    }

    let (orion_reachable, gateway, node, resources, boards_behind) = match orion_info {
        Some(desc) => (
            true,
            desc.gateway,
            Some(NodeRow {
                name: desc.node.name,
                state: desc.node.state,
                clock: desc.node.clock,
                recovery_why: desc.node.recovery_why,
            }),
            desc.resources
                .into_iter()
                .map(|r| ResourceRow {
                    name: r.name,
                    kind: r.kind,
                    state: r.state.to_owned(),
                })
                .collect(),
            desc.boards
                .into_iter()
                .map(|b| BehindRow {
                    port: b.port,
                    serial: b.serial,
                    models: b.models,
                })
                .collect(),
        ),
        None => (false, false, None, Vec::new(), Vec::new()),
    };

    ControllerStatus {
        id: id.into(),
        host: host.into(),
        package_available: true,
        orion_installed: orion_installed || orion_reachable,
        orion_version,
        orion_reachable,
        gateway,
        node,
        resources,
        products,
        boards_behind,
        hardware: Vec::new(),
        hardware_error: None,
        ssh_error,
    }
}

#[cfg(test)]
mod hardware_problem_tests {
    use std::time::Instant;

    use super::hardware_problem;
    use atlas_topics::Connection;

    const AT: &str = "orion+tcp://10.99.99.2:9200";

    #[test]
    fn rows_need_no_reason() {
        assert_eq!(hardware_problem(AT, &Connection::Live, 3), None);
        let stale = Connection::Stale {
            since: Instant::now(),
            reason: "timed out".into(),
        };
        assert_eq!(hardware_problem(AT, &stale, 1), None);
    }

    #[test]
    fn an_empty_read_says_why() {
        let stale = Connection::Stale {
            since: Instant::now(),
            reason: "no session: searching".into(),
        };
        assert_eq!(
            hardware_problem(AT, &stale, 0).as_deref(),
            Some("orion+tcp://10.99.99.2:9200 was not read: no session: searching")
        );
        assert_eq!(
            hardware_problem(AT, &Connection::Live, 0).as_deref(),
            Some("orion+tcp://10.99.99.2:9200 answered, and its node lists no Lemnos devices")
        );
    }
}
