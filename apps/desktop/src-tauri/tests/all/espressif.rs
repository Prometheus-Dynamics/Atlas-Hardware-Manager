//! End-to-end coverage proving Espressif `LinkKind::UsbSerial` devices surface cleanly through
//! `atlas-driver-espressif`, `DriverRegistry`, and `atlas-inventory` with `DeviceKey` unification
//! across links and host readiness health checks.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use atlas_app::core::Parts;
use atlas_app::drivers::{NETWORK_LINK, USB_SERIAL_LINK, espressif_filter_from};
use atlas_app::paths::Dirs;
use atlas_app::view::topic;
use atlas_app::{Core, Mode, Options};
use atlas_driver::{Driver, DriverRegistry, HealthStatus};
use atlas_driver_espressif::EspressifDriver;
use atlas_espressif::{
    CommandOutput, ESPRESSIF_VID, EspError, EspflashRunner, PortSource, SerialPortInfo,
};
use atlas_inventory::Inventory;
use atlas_jobs::ScanConfig;
use atlas_types::{
    CapabilityKind, CapabilitySet, DeviceKey, DeviceState, Identity, LemnosState, Link, LinkId,
    LinkKind,
};
use serde_json::Value;

#[derive(Debug)]
struct FakePorts(Vec<SerialPortInfo>);

impl PortSource for FakePorts {
    fn list_usb_serial_ports(&self) -> Result<Vec<SerialPortInfo>, EspError> {
        Ok(self.0.clone())
    }
}

#[derive(Debug)]
struct SwappablePorts(Arc<Mutex<Vec<SerialPortInfo>>>);

impl PortSource for SwappablePorts {
    fn list_usb_serial_ports(&self) -> Result<Vec<SerialPortInfo>, EspError> {
        Ok(self.0.lock().unwrap().clone())
    }
}

#[derive(Debug)]
struct FakeRunner(Result<String, String>);

impl EspflashRunner for FakeRunner {
    fn run(&self, _args: &[String]) -> Result<CommandOutput, EspError> {
        match &self.0 {
            Ok(version) => Ok(CommandOutput {
                status_code: Some(0),
                stdout: version.clone(),
                stderr: String::new(),
            }),
            Err(msg) => Err(EspError::ToolMissing {
                program: "espflash".into(),
                detail: msg.clone(),
            }),
        }
    }
}

fn sample_ports() -> Vec<SerialPortInfo> {
    vec![
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM5"),
            vid: ESPRESSIF_VID,
            pid: 0x1001,
            serial: Some("AA:BB:CC:11:22:33".into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: Some("1-4.1".into()),
        },
        // Unrelated bench dual-serial console: must never be discovered.
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM9"),
            vid: 0x1a86,
            pid: 0x55d2,
            serial: Some("CONSOLE01".into()),
            product: Some("USB Dual_Serial".into()),
            usb_port: Some("1-4.2".into()),
        },
        // Opted-in USB-UART bridge via ATLAS_ESP_ALLOW_USB exact vid:pid:serial.
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM6"),
            vid: 0x1a86,
            pid: 0x55d3,
            serial: Some("BRIDGE01".into()),
            product: Some("USB Single Serial".into()),
            usb_port: Some("1-4.3".into()),
        },
    ]
}

#[tokio::test]
async fn usb_serial_espressif_devices_surface_and_unify_with_network_sightings_in_inventory() {
    let (filter, refused) = espressif_filter_from("1a86:55d3:BRIDGE01");
    assert!(refused.is_empty());

    let driver = Arc::new(EspressifDriver::new(
        Arc::new(FakePorts(sample_ports())),
        Arc::new(FakeRunner(Ok("espflash 4.7.0".into()))),
        filter,
    ));
    let mut registry = DriverRegistry::new();
    registry.register(driver);

    let usb_link = Link {
        id: LinkId::new(USB_SERIAL_LINK),
        kind: LinkKind::UsbSerial,
        label: "USB serial".into(),
    };
    let drivers = registry.for_link(&usb_link.kind);
    assert_eq!(drivers.len(), 1);
    let drv = &drivers[0];

    let candidates = drv.discover(&usb_link).await.unwrap();
    assert_eq!(candidates.len(), 2);
    assert!(candidates.iter().all(|c| c.address != "/dev/ttyACM9"));

    let mut inventory = Inventory::new();
    for candidate in &candidates {
        let id = drv.identify(candidate).await.unwrap();
        let caps = drv.capabilities(&id);
        inventory.observe(id, LinkKind::UsbSerial, caps, 1_000);
    }
    assert_eq!(inventory.all().len(), 2);

    // Now the same native board (matching DeviceKey `espressif:aa:bb:cc:11:22:33`) is also
    // reached over Ethernet/Orion: Inventory must unify both sightings onto ONE DeviceRecord.
    let unified_key = DeviceKey::from_static("espressif", "aa:bb:cc:11:22:33");
    let net_identity = Identity {
        key: unified_key.clone(),
        model: Some("MCU node".into()),
        state: DeviceState::Running,
        lemnos: LemnosState::Absent,
        versions: BTreeMap::from([("firmware".into(), "0.1.0".into())]),
        name: Some("lab-node".into()),
        link: LinkId::new(NETWORK_LINK),
        address: "orion+tcp://192.168.1.50:9200".into(),
        attributes: BTreeMap::new(),
    };
    inventory.observe(
        net_identity,
        LinkKind::Ethernet,
        CapabilitySet::from_kinds([CapabilityKind::Telemetry, CapabilityKind::Logs]),
        2_000,
    );

    assert_eq!(inventory.all().len(), 2);
    let record = inventory.get(&unified_key).expect("unified record present");
    assert_eq!(record.links.len(), 2);
    assert!(
        record
            .links
            .iter()
            .any(|l| l.kind == LinkKind::UsbSerial && l.address == "/dev/ttyACM5")
    );
    assert!(
        record
            .links
            .iter()
            .any(|l| l.kind == LinkKind::Ethernet && l.address == "orion+tcp://192.168.1.50:9200")
    );
}

#[tokio::test]
async fn espressif_driver_health_reports_ok_and_missing_espflash_warning() {
    let (filter, _) = espressif_filter_from("");
    let ok_driver = EspressifDriver::new(
        Arc::new(FakePorts(sample_ports())),
        Arc::new(FakeRunner(Ok("espflash 4.7.0".into()))),
        filter.clone(),
    );
    let ok_checks = ok_driver.health().await;
    assert_eq!(ok_checks.len(), 2);
    assert!(ok_checks.iter().all(|c| c.status == HealthStatus::Ok));

    let warn_driver = EspressifDriver::new(
        Arc::new(FakePorts(sample_ports())),
        Arc::new(FakeRunner(Err("No such file or directory".into()))),
        filter,
    );
    let warn_checks = warn_driver.health().await;
    assert_eq!(warn_checks[0].status, HealthStatus::Warning);
    assert!(
        warn_checks[0]
            .fix
            .as_deref()
            .is_some_and(|f| f.contains("espflash"))
    );
    assert_eq!(warn_checks[1].status, HealthStatus::Ok);
}

fn devices_from_snapshot(data: &Value) -> Vec<Value> {
    data["devices"].as_array().cloned().unwrap_or_default()
}

fn find_device<'a>(devices: &'a [Value], id: &str) -> Option<&'a Value> {
    devices.iter().find(|d| d["id"] == id)
}

async fn wait_for_inventory_snapshot(
    core: &Core,
    mut updates: tokio::sync::broadcast::Receiver<atlas_app::view::Update>,
    pred: impl Fn(&[Value]) -> bool,
) -> Vec<Value> {
    let wait = async {
        if let Some(current) = core.topics().get(topic::INVENTORY) {
            let devs = devices_from_snapshot(current);
            if pred(&devs) {
                return devs;
            }
        }
        loop {
            match updates.recv().await {
                Ok(update) if update.topic == topic::INVENTORY => {
                    let devs = devices_from_snapshot(&update.data);
                    if pred(&devs) {
                        return devs;
                    }
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    if let Some(current) = core.topics().get(topic::INVENTORY) {
                        let devs = devices_from_snapshot(current);
                        if pred(&devs) {
                            return devs;
                        }
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                    panic!("core update channel closed unexpectedly");
                }
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(15), wait)
        .await
        .unwrap_or_else(|_| {
            panic!(
                "timed out waiting for inventory snapshot; latest inventory: {}",
                core.topics()
                    .get(topic::INVENTORY)
                    .cloned()
                    .unwrap_or_default()
            )
        })
}

#[tokio::test(flavor = "multi_thread")]
async fn espressif_usb_serial_flows_through_core_scan_inventory_and_snapshot_updates() {
    let (filter, refused) = espressif_filter_from("1a86:55d3:BRIDGE01");
    assert!(refused.is_empty());

    let shared_ports = Arc::new(Mutex::new(sample_ports()));
    let driver = Arc::new(EspressifDriver::new(
        Arc::new(SwappablePorts(Arc::clone(&shared_ports))),
        Arc::new(FakeRunner(Ok("espflash 4.7.0".into()))),
        filter,
    ));

    let mut parts = Parts::default();
    parts.registry.register(driver);
    parts.links.push(Link {
        id: LinkId::new(USB_SERIAL_LINK),
        kind: LinkKind::UsbSerial,
        label: "USB serial".into(),
    });

    let dir = tempfile::tempdir().unwrap();
    let options = Options {
        scan: ScanConfig {
            tick: Duration::from_millis(10),
            interval: Duration::from_millis(40),
            ..ScanConfig::default()
        },
        ..Options::new(Some(Dirs::under(dir.path())), Mode::Sim)
    };
    let core = Core::open_with_parts(options, parts).await;

    // 1. Wait for whole-snapshot `inventory` Update with both approved USB-serial devices online.
    let native_id = "espressif:aa:bb:cc:11:22:33";
    let bridge_id = "espressif:bridge01";
    let devs = wait_for_inventory_snapshot(&core, core.subscribe(), |devs| {
        devs.len() == 2
            && find_device(devs, native_id).is_some_and(|d| d["presence"] == "online")
            && find_device(devs, bridge_id).is_some_and(|d| d["presence"] == "online")
    })
    .await;

    // Unapproved bench console (1a86:55d2 on /dev/ttyACM9) must never appear.
    assert!(
        devs.iter()
            .all(|d| d["identity"]["address"] != "/dev/ttyACM9")
    );
    let native = find_device(&devs, native_id).unwrap();
    assert_eq!(native["identity"]["link"], USB_SERIAL_LINK);
    assert_eq!(native["identity"]["address"], "/dev/ttyACM5");
    assert_eq!(native["links"][0]["kind"]["kind"], "usb-serial");
    assert_eq!(native["links"][0]["address"], "/dev/ttyACM5");

    // 2. Verify driver health via Core's registry.
    let usb_drivers = core.registry().for_link(&LinkKind::UsbSerial);
    assert_eq!(usb_drivers.len(), 1);
    let checks = usb_drivers[0].health().await;
    assert_eq!(checks.len(), 2);
    assert!(checks.iter().all(|c| c.status == HealthStatus::Ok));

    // 3. Unplug native 303a board: Core's scan marks it offline and broadcasts a new snapshot.
    let sub_unplug = core.subscribe();
    {
        let mut guard = shared_ports.lock().unwrap();
        guard.retain(|p| p.path != std::path::Path::new("/dev/ttyACM5"));
    }
    let after_unplug = wait_for_inventory_snapshot(&core, sub_unplug, |devs| {
        find_device(devs, native_id).is_some_and(|d| d["presence"] == "offline")
            && find_device(devs, bridge_id).is_some_and(|d| d["presence"] == "online")
    })
    .await;
    assert_eq!(after_unplug.len(), 2);

    // 4. Replug native 303a board: Core's scan brings it back online in a whole-snapshot Update.
    let sub_replug = core.subscribe();
    *shared_ports.lock().unwrap() = sample_ports();
    let after_replug = wait_for_inventory_snapshot(&core, sub_replug, |devs| {
        find_device(devs, native_id).is_some_and(|d| d["presence"] == "online")
            && find_device(devs, bridge_id).is_some_and(|d| d["presence"] == "online")
    })
    .await;
    assert_eq!(after_replug.len(), 2);
}
