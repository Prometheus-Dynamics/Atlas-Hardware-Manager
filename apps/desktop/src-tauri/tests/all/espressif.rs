//! End-to-end coverage proving Espressif `LinkKind::UsbSerial` devices surface cleanly through
//! `atlas-driver-espressif`, `DriverRegistry`, and `atlas-inventory` with `DeviceKey` unification
//! across links and host readiness health checks.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use atlas_app::call::call;
use atlas_app::core::Parts;
use atlas_app::drivers::{NETWORK_LINK, USB_SERIAL_LINK, espressif_filter_from};
use atlas_app::esp::{self, EspBackend};
use atlas_app::paths::Dirs;
use atlas_app::view::topic;
use atlas_app::{Core, Mode, Options};
use atlas_driver::{Driver, DriverRegistry, HealthStatus};
use atlas_driver_espressif::EspressifDriver;
use atlas_espressif::{
    CommandOutput, ESPRESSIF_VID, EspError, EspflashRunner, FLASH_MANIFEST_FILE, PortSource,
    SHA256SUMS_FILE, SerialPortInfo, crc32c, sha256_hex, synthetic_esp_merged,
};
use atlas_inventory::Inventory;
use atlas_jobs::ScanConfig;
use atlas_types::{
    CapabilityKind, CapabilitySet, DeviceKey, DeviceState, Identity, LemnosState, Link, LinkId,
    LinkKind,
};
use serde_json::{Value, json};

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

/// espflash as the jobs see it: answers each command as the tool would, and keeps what it was asked.
#[derive(Debug)]
struct RecordingRunner {
    calls: Arc<Mutex<Vec<Vec<String>>>>,
}

impl EspflashRunner for RecordingRunner {
    fn run(&self, args: &[String]) -> Result<CommandOutput, EspError> {
        self.calls.lock().unwrap().push(args.to_vec());
        let stdout = match args.first().map(String::as_str) {
            Some("--version") => "espflash 4.7.0\n".into(),
            Some("board-info") => concat!(
                "Chip type:         esp32c3 (revision v0.4)\n",
                "Crystal frequency: 40 MHz\n",
                "Flash size:        4MB\n",
                "Features:          WiFi, BLE\n",
                "MAC address:       aa:bb:cc:11:22:33\n"
            )
            .into(),
            Some("write-bin") => "Flashing has completed!\n".into(),
            Some("erase-flash") => "Flash has been erased!\n".into(),
            _ => String::new(),
        };
        Ok(CommandOutput {
            status_code: Some(0),
            stdout,
            stderr: String::new(),
        })
    }
}

fn write_test_manifest(dir: &std::path::Path) -> PathBuf {
    let images_dir = dir.join("images");
    std::fs::create_dir_all(&images_dir).unwrap();
    let bin_bytes = synthetic_esp_merged("esp32c3", b"test-mcu-fw");
    let bin_rel = "images/fw.bin";
    let bin_path = dir.join(bin_rel);
    std::fs::write(&bin_path, &bin_bytes).unwrap();
    let bin_sha = sha256_hex(&bin_bytes);
    let bin_crc = format!("{:08x}", crc32c(&bin_bytes));

    let manifest = json!({
        "format": "gaia.flash-manifest",
        "version": 1,
        "product": "test-mcu-fleet",
        "image_count": 1,
        "images": [{
            "name": "test-mcu-fw",
            "chip": "esp32c3",
            "image_format": "esp-merged",
            "image_path": bin_rel,
            "flash_offset_hex": "0x0",
            "baud": 460_800,
            "size_bytes": bin_bytes.len(),
            "sha256": bin_sha,
            "crc32c": bin_crc,
        }]
    });
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
    let manifest_path = dir.join(FLASH_MANIFEST_FILE);
    std::fs::write(&manifest_path, &manifest_bytes).unwrap();
    let manifest_sha = sha256_hex(&manifest_bytes);
    let sums = format!("{manifest_sha}  {FLASH_MANIFEST_FILE}\n{bin_sha}  {bin_rel}\n");
    std::fs::write(dir.join(SHA256SUMS_FILE), sums).unwrap();
    manifest_path
}

async fn wait_for_topic(core: &Core, topic_name: &str, pred: impl Fn(&Value) -> bool) -> Value {
    let mut updates = core.subscribe();
    let wait = async {
        if let Some(current) = core.topics().get(topic_name)
            && pred(current)
        {
            return current.clone();
        }
        loop {
            match updates.recv().await {
                Ok(update) if update.topic == topic_name && pred(&update.data) => {
                    return update.data;
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    if let Some(current) = core.topics().get(topic_name)
                        && pred(current)
                    {
                        return current.clone();
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                    panic!("core update channel closed while waiting for {topic_name}");
                }
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(15), wait)
        .await
        .unwrap_or_else(|_| {
            panic!(
                "timed out waiting for topic {topic_name}; latest: {}",
                core.topics()
                    .get(topic_name)
                    .cloned()
                    .unwrap_or(Value::Null)
            )
        })
}

/// The `esp.*` calls the Flash page runs: the ports the filter lets through, a refused port, a probe, a manifest
/// refused before the port is touched, then a manifest flash, a recover and a `.bin` flash, each a job under a
/// claim whose result is in the `esp` topic.
#[tokio::test(flavor = "multi_thread")]
async fn esp_calls_list_probe_flash_recover_and_flash_bin_under_a_device_claim() {
    let (filter, refused) = espressif_filter_from("1a86:55d3:BRIDGE01");
    assert!(refused.is_empty());
    let runner_calls = Arc::new(Mutex::new(Vec::new()));

    let dir = tempfile::tempdir().unwrap();
    let tty_ok = dir.path().join("ttyACM5");
    let tty_bridge = dir.path().join("ttyACM6");
    std::fs::write(&tty_ok, b"").unwrap();
    std::fs::write(&tty_bridge, b"").unwrap();
    let ports_src = Arc::new(FakePorts(vec![
        SerialPortInfo {
            path: tty_ok.clone(),
            vid: ESPRESSIF_VID,
            pid: 0x1001,
            serial: Some("AA:BB:CC:11:22:33".into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: Some("1-4.1".into()),
        },
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM9"),
            vid: 0x1a86,
            pid: 0x55d2,
            serial: Some("CONSOLE01".into()),
            product: Some("USB Dual_Serial".into()),
            usb_port: Some("1-4.2".into()),
        },
        SerialPortInfo {
            path: tty_bridge,
            vid: 0x1a86,
            pid: 0x55d3,
            serial: Some("BRIDGE01".into()),
            product: Some("USB Single Serial".into()),
            usb_port: Some("1-4.3".into()),
        },
    ]));
    let runner = Arc::new(RecordingRunner {
        calls: Arc::clone(&runner_calls),
    });

    let mut parts = Parts::default();
    parts.registry.register(Arc::new(EspressifDriver::new(
        ports_src.clone(),
        runner.clone(),
        filter.clone(),
    )));
    parts.links.push(Link {
        id: LinkId::new(USB_SERIAL_LINK),
        kind: LinkKind::UsbSerial,
        label: "USB serial".into(),
    });
    parts.esp = Some(EspBackend {
        ports: ports_src,
        runner,
        filter,
    });
    let core = Core::open_with_parts(
        Options {
            scan: ScanConfig {
                tick: Duration::from_millis(10),
                interval: Duration::from_millis(40),
                ..ScanConfig::default()
            },
            ..Options::new(Some(Dirs::under(dir.path())), Mode::Sim)
        },
        parts,
    )
    .await;
    let native_id = "espressif:aa:bb:cc:11:22:33";
    let done = |job: u64| {
        move |v: &Value| {
            let op = &v["devices"][native_id]["last_op"];
            op["job"] == job && op["status"] == "done"
        }
    };

    // The ports the filter lets through (not 1a86:55d2), each by its chip's key; the topic lists the same.
    let listed = call(&core, "esp.ports", json!({})).await.unwrap();
    let ports = listed["ports"].as_array().unwrap();
    assert_eq!(ports.len(), 2);
    assert_eq!(ports[0]["device"], native_id);
    assert_eq!(ports[0]["path"], tty_ok.display().to_string());
    assert!(ports[0].get("hosted").is_none());
    wait_for_topic(&core, esp::TOPIC, |v| {
        v["ports"].as_array().is_some_and(|p| p.len() == 2)
    })
    .await;

    // A port the filter does not let through is refused before anything runs.
    assert!(
        call(&core, "esp.probe", json!({ "port": "/dev/ttyACM9" }))
            .await
            .is_err()
    );
    assert!(runner_calls.lock().unwrap().is_empty());

    // The probe's board info.
    let probe = call(&core, "esp.probe", json!({ "device": native_id }))
        .await
        .unwrap();
    let topic = wait_for_topic(&core, esp::TOPIC, done(probe["job"].as_u64().unwrap())).await;
    assert_eq!(
        topic["devices"][native_id]["last_op"]["board"]["chip"],
        "esp32c3"
    );

    // A manifest whose image does not match is refused before the port is touched.
    let manifest_path = write_test_manifest(&dir.path().join("release"));
    let tampered_dir = dir.path().join("tampered");
    let tampered_manifest = write_test_manifest(&tampered_dir);
    std::fs::write(tampered_dir.join("images/fw.bin"), b"corrupted").unwrap();
    let calls_before = runner_calls.lock().unwrap().len();
    assert!(
        call(
            &core,
            "esp.flash",
            json!({ "device": native_id, "manifest": tampered_manifest, "require_sha256sums": true })
        )
        .await
        .is_err()
    );
    assert_eq!(runner_calls.lock().unwrap().len(), calls_before);

    // A verified manifest's image is written at its offset.
    let flash = call(
        &core,
        "esp.flash",
        json!({ "device": native_id, "manifest": manifest_path, "require_sha256sums": true }),
    )
    .await
    .unwrap();
    assert_eq!(flash["verified"]["chip"], "esp32c3");
    let topic = wait_for_topic(&core, esp::TOPIC, done(flash["job"].as_u64().unwrap())).await;
    let op = &topic["devices"][native_id]["last_op"];
    assert_eq!(op["flash"]["offset_hex"], "0x0");
    assert_eq!(op["image"], "test-mcu-fw");

    // Recover: the flash is erased, then written.
    let recover = call(
        &core,
        "esp.recover",
        json!({ "device": native_id, "manifest": manifest_path, "require_sha256sums": true }),
    )
    .await
    .unwrap();
    let topic = wait_for_topic(&core, esp::TOPIC, done(recover["job"].as_u64().unwrap())).await;
    let out = &topic["devices"][native_id]["last_op"]["recover"];
    assert_eq!(out["chip"], "esp32c3");
    assert!(
        out["erase_output"]
            .as_str()
            .is_some_and(|s| s.contains("erased"))
    );
    assert!(
        out["flash_output"]
            .as_str()
            .is_some_and(|s| s.contains("completed"))
    );

    // A `.bin` whose name says no chip: the chip is read from its ROM loader first, then the file is written.
    let bin = dir.path().join("firmware.bin");
    std::fs::write(&bin, synthetic_esp_merged("esp32c3", b"plain-bin")).unwrap();
    let calls_before = runner_calls.lock().unwrap().len();
    let by_port = call(
        &core,
        "esp.flash_bin",
        json!({ "port": tty_ok.display().to_string(), "path": bin }),
    )
    .await
    .unwrap();
    assert_eq!(by_port["device"], native_id);
    let topic = wait_for_topic(&core, esp::TOPIC, done(by_port["job"].as_u64().unwrap())).await;
    assert_eq!(
        topic["devices"][native_id]["last_op"]["flash"]["chip"],
        "esp32c3"
    );
    let ran: Vec<String> = runner_calls.lock().unwrap()[calls_before..]
        .iter()
        .map(|args| args[0].clone())
        .collect();
    assert_eq!(ran, ["board-info", "write-bin"]);

    // A Gaia `.image` with its `.manifest` beside it: checked, and written for the manifest's chip, no probe.
    let image = dir.path().join("helios-esp32-c3-board.image");
    let image_bytes = synthetic_esp_merged("esp32c3", b"gaia-image");
    std::fs::write(&image, &image_bytes).unwrap();
    let manifest = json!({
        "format": "gaia.firmware-manifest",
        "version": 1,
        "chip": "esp32c3",
        "image": { "kind": "bin", "size_bytes": image_bytes.len(), "sha256": sha256_hex(&image_bytes) },
    });
    std::fs::write(image.with_extension("manifest"), manifest.to_string()).unwrap();
    let calls_before = runner_calls.lock().unwrap().len();
    let checked = call(
        &core,
        "esp.flash_bin",
        json!({ "device": native_id, "path": image }),
    )
    .await
    .unwrap();
    assert_eq!(checked["verified"]["format"], "gaia.firmware-manifest");
    assert_eq!(checked["verified"]["chip"], "esp32c3");
    wait_for_topic(&core, esp::TOPIC, done(checked["job"].as_u64().unwrap())).await;
    let ran: Vec<String> = runner_calls.lock().unwrap()[calls_before..]
        .iter()
        .map(|args| args[0].clone())
        .collect();
    assert_eq!(ran, ["write-bin"]);

    // The image changed after its manifest was written, or asked for another chip: refused, the port untouched.
    let calls_before = runner_calls.lock().unwrap().len();
    let wrong_chip = call(
        &core,
        "esp.flash_bin",
        json!({ "device": native_id, "path": image, "chip": "esp32s3" }),
    )
    .await
    .unwrap_err();
    assert!(
        wrong_chip.0.contains("built for esp32c3"),
        "{}",
        wrong_chip.0
    );
    std::fs::write(&image, synthetic_esp_merged("esp32c3", b"gaia-changed")).unwrap();
    let changed = call(
        &core,
        "esp.flash_bin",
        json!({ "device": native_id, "path": image }),
    )
    .await
    .unwrap_err();
    assert!(
        changed.0.contains("sha256") || changed.0.contains("bytes"),
        "{}",
        changed.0
    );
    assert_eq!(runner_calls.lock().unwrap().len(), calls_before);
}
