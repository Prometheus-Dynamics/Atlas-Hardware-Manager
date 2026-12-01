//! End-to-end coverage proving Espressif `LinkKind::UsbSerial` devices surface cleanly through
//! `atlas-driver-espressif`, `DriverRegistry`, and `atlas-inventory` with `DeviceKey` unification
//! across links and host readiness health checks.

use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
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
    CaptureOpener, CommandOutput, ESPRESSIF_VID, EspError, EspflashRunner, FLASH_MANIFEST_FILE,
    PortSource, SHA256SUMS_FILE, SerialPortInfo, crc32c, sha256_hex, synthetic_esp_merged,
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

struct TrackedReader {
    data: Vec<u8>,
    pos: usize,
    active: Arc<AtomicUsize>,
}

impl Read for TrackedReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos < self.data.len() {
            let n = buf.len().min(self.data.len() - self.pos);
            buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
            self.pos += n;
            return Ok(n);
        }
        std::thread::sleep(Duration::from_millis(5));
        Err(io::Error::new(io::ErrorKind::WouldBlock, "idle"))
    }
}

impl Drop for TrackedReader {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Debug)]
struct TrackedOpener {
    active: Arc<AtomicUsize>,
    opens: Arc<AtomicUsize>,
    payload: Vec<u8>,
}

impl CaptureOpener for TrackedOpener {
    fn open(&self, _port: &SerialPortInfo, _baud: u32) -> Result<Box<dyn Read>, EspError> {
        self.active.fetch_add(1, Ordering::SeqCst);
        self.opens.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(TrackedReader {
            data: self.payload.clone(),
            pos: 0,
            active: Arc::clone(&self.active),
        }))
    }
}

#[derive(Debug)]
struct ClaimCheckingRunner {
    active_watchers: Arc<AtomicUsize>,
    calls: Arc<Mutex<Vec<Vec<String>>>>,
}

impl EspflashRunner for ClaimCheckingRunner {
    fn run(&self, args: &[String]) -> Result<CommandOutput, EspError> {
        // `--version` is passive health check; any port-touching command MUST run with 0 active
        // watch readers on the claimed device.
        if args.first().map(String::as_str) != Some("--version") {
            assert_eq!(
                self.active_watchers.load(Ordering::SeqCst),
                0,
                "active watch reader was NOT paused before running espflash {args:?}"
            );
        }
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

#[tokio::test(flavor = "multi_thread")]
async fn esp_rpc_manages_probe_manifest_flash_recover_and_watch_under_device_claim() {
    let (filter, refused) = espressif_filter_from("1a86:55d3:BRIDGE01");
    assert!(refused.is_empty());

    let active_watchers = Arc::new(AtomicUsize::new(0));
    let watch_opens = Arc::new(AtomicUsize::new(0));
    let runner_calls = Arc::new(Mutex::new(Vec::new()));

    let dir = tempfile::tempdir().unwrap();
    let tty_ok = dir.path().join("ttyACM5");
    let tty_bridge = dir.path().join("ttyACM6");
    std::fs::write(&tty_ok, b"").unwrap();
    std::fs::write(&tty_bridge, b"").unwrap();
    let ports_vec = vec![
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
    ];

    let ports_src = Arc::new(FakePorts(ports_vec));
    let runner = Arc::new(ClaimCheckingRunner {
        active_watchers: Arc::clone(&active_watchers),
        calls: Arc::clone(&runner_calls),
    });
    let opener = Arc::new(TrackedOpener {
        active: Arc::clone(&active_watchers),
        opens: Arc::clone(&watch_opens),
        payload: b"dash: f=60 fps=50.0 min=3.0ms avg=20000us p50=15000us p90=30000us p99=32000us max=35000us\n"
            .to_vec(),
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
        opener,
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

    // 1. Passive ports & health obey UsbFilter (excluding 1a86:55d2).
    let listed = call(&core, "esp.ports", json!({})).await.unwrap();
    assert_eq!(listed["ports"].as_array().unwrap().len(), 2);
    let health = call(&core, "esp.health", json!({})).await.unwrap();
    assert_eq!(health["espflash_ok"], true);
    assert_eq!(health["device_count"], 2);

    // 2. Unapproved port (/dev/ttyACM9, 1a86:55d2) is refused fail-closed.
    assert!(
        call(&core, "esp.probe", json!({ "port": "/dev/ttyACM9" }))
            .await
            .is_err()
    );
    assert!(
        call(&core, "esp.watch.start", json!({ "port": "/dev/ttyACM9" }))
            .await
            .is_err()
    );

    // 3. Start watch via call(), verify live esp-watch:<device> topic + telemetry scorecard (no min).
    let w_start = call(&core, "esp.watch.start", json!({ "device": native_id }))
        .await
        .unwrap();
    assert_eq!(w_start["topic"], esp::watch_topic(native_id));
    let w_snap = wait_for_topic(&core, &esp::watch_topic(native_id), |v| {
        v["lines"].as_array().is_some_and(|a| !a.is_empty())
    })
    .await;
    assert_eq!(w_snap["status"], "watching");
    assert_eq!(w_snap["telemetry"]["fps_avg"], 50.0);
    assert_eq!(w_snap["telemetry"]["avg_ms"], 20.0);
    assert_eq!(w_snap["telemetry"]["max_ms"], 35.0);
    assert!(w_snap["telemetry"].get("min_ms").is_none());
    assert_eq!(active_watchers.load(Ordering::SeqCst), 1);

    let tail = call(
        &core,
        "esp.watch.tail",
        json!({ "device": native_id, "limit": 5 }),
    )
    .await
    .unwrap();
    assert_eq!(tail["lines"].as_array().unwrap().len(), 1);

    // 4. Probe via call() under DeviceClaim: pauses active watch (asserted inside ClaimCheckingRunner),
    //    publishes BoardInfo in `esp` topic, and automatically resumes watch afterward.
    let opens_before_probe = watch_opens.load(Ordering::SeqCst);
    let probe_res = call(&core, "esp.probe", json!({ "device": native_id }))
        .await
        .unwrap();
    let probe_job = probe_res["job"].as_u64().unwrap();
    let esp_after_probe = wait_for_topic(&core, esp::TOPIC, |v| {
        let op = &v["devices"][native_id]["last_op"];
        op["job"] == probe_job && op["status"] == "done"
    })
    .await;
    assert_eq!(
        esp_after_probe["devices"][native_id]["last_op"]["board"]["chip"],
        "esp32c3"
    );
    // Watch automatically resumed (new open count > before).
    wait_for_topic(&core, &esp::watch_topic(native_id), |v| {
        v["status"] == "watching" && watch_opens.load(Ordering::SeqCst) > opens_before_probe
    })
    .await;

    // 5. Manifest-verified flash via call(): first refuse a tampered manifest BEFORE touching port.
    let manifest_dir = dir.path().join("release");
    let manifest_path = write_test_manifest(&manifest_dir);
    let tampered_dir = dir.path().join("tampered");
    let tampered_manifest = write_test_manifest(&tampered_dir);
    std::fs::write(tampered_dir.join("images/fw.bin"), b"corrupted").unwrap();
    let calls_before_tamper = runner_calls.lock().unwrap().len();
    assert!(
        call(
            &core,
            "esp.flash",
            json!({
                "device": native_id,
                "manifest": tampered_manifest,
                "require_sha256sums": true,
            })
        )
        .await
        .is_err()
    );
    assert_eq!(runner_calls.lock().unwrap().len(), calls_before_tamper);

    // 6. Valid manifest flash runs under DeviceClaim (pausing watch -> write-bin -> resuming watch).
    let opens_before_flash = watch_opens.load(Ordering::SeqCst);
    let flash_res = call(
        &core,
        "esp.flash",
        json!({
            "device": native_id,
            "manifest": manifest_path,
            "require_sha256sums": true,
        }),
    )
    .await
    .unwrap();
    let flash_job = flash_res["job"].as_u64().unwrap();
    assert_eq!(flash_res["verified"]["chip"], "esp32c3");
    let esp_after_flash = wait_for_topic(&core, esp::TOPIC, |v| {
        let op = &v["devices"][native_id]["last_op"];
        op["job"] == flash_job && op["status"] == "done"
    })
    .await;
    assert_eq!(
        esp_after_flash["devices"][native_id]["last_op"]["flash"]["offset_hex"],
        "0x0"
    );
    wait_for_topic(&core, &esp::watch_topic(native_id), |v| {
        v["status"] == "watching" && watch_opens.load(Ordering::SeqCst) > opens_before_flash
    })
    .await;

    // 7. Manifest-verified recover runs erase-flash + write-bin under DeviceClaim.
    let recover_res = call(
        &core,
        "esp.recover",
        json!({
            "device": native_id,
            "manifest": manifest_path,
            "require_sha256sums": true,
        }),
    )
    .await
    .unwrap();
    let recover_job = recover_res["job"].as_u64().unwrap();
    let esp_after_recover = wait_for_topic(&core, esp::TOPIC, |v| {
        let op = &v["devices"][native_id]["last_op"];
        op["job"] == recover_job && op["status"] == "done"
    })
    .await;
    let recover_out = &esp_after_recover["devices"][native_id]["last_op"]["recover"];
    assert_eq!(recover_out["chip"], "esp32c3");
    assert!(
        recover_out["erase_output"]
            .as_str()
            .is_some_and(|s| s.contains("erased"))
    );
    assert!(
        recover_out["flash_output"]
            .as_str()
            .is_some_and(|s| s.contains("completed"))
    );

    // 8. Stop watch cleanly and confirm zero active watch readers remain.
    let stopped = call(&core, "esp.watch.stop", json!({ "device": native_id }))
        .await
        .unwrap();
    assert_eq!(stopped["stopped"], true);
    assert_eq!(active_watchers.load(Ordering::SeqCst), 0);
}

fn write_two_board_fleet_manifest(dir: &std::path::Path) -> (PathBuf, PathBuf) {
    let images_dir = dir.join("images");
    std::fs::create_dir_all(&images_dir).unwrap();
    let bin_a = synthetic_esp_merged("esp32c3", b"fleet-a");
    let bin_b = synthetic_esp_merged("esp32s3", b"fleet-b");
    let rel_a = "images/fw-a.bin";
    let rel_b = "images/fw-b.bin";
    std::fs::write(dir.join(rel_a), &bin_a).unwrap();
    std::fs::write(dir.join(rel_b), &bin_b).unwrap();
    let sha_a = sha256_hex(&bin_a);
    let sha_b = sha256_hex(&bin_b);
    let crc_a = format!("{:08x}", crc32c(&bin_a));
    let crc_b = format!("{:08x}", crc32c(&bin_b));

    let manifest = json!({
        "format": "gaia.flash-manifest",
        "version": 1,
        "product": "test-two-board-fleet",
        "image_count": 2,
        "images": [
            {
                "name": "fw-a",
                "chip": "esp32c3",
                "image_format": "esp-merged",
                "image_path": rel_a,
                "flash_offset_hex": "0x0",
                "baud": 460_800,
                "size_bytes": bin_a.len(),
                "sha256": sha_a,
                "crc32c": crc_a,
            },
            {
                "name": "fw-b",
                "chip": "esp32s3",
                "image_format": "esp-merged",
                "image_path": rel_b,
                "flash_offset_hex": "0x0",
                "baud": 460_800,
                "size_bytes": bin_b.len(),
                "sha256": sha_b,
                "crc32c": crc_b,
            }
        ]
    });
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
    let manifest_path = dir.join(FLASH_MANIFEST_FILE);
    std::fs::write(&manifest_path, &manifest_bytes).unwrap();
    let manifest_sha = sha256_hex(&manifest_bytes);
    let sums =
        format!("{manifest_sha}  {FLASH_MANIFEST_FILE}\n{sha_a}  {rel_a}\n{sha_b}  {rel_b}\n");
    std::fs::write(dir.join(SHA256SUMS_FILE), sums).unwrap();

    let bindings = json!({
        "format": "atlas.esp-bindings",
        "version": 1,
        "allow_usb": [],
        "bindings": {
            "AA:BB:CC:00:00:01": "fw-a",
            "AA:BB:CC:00:00:02": "fw-b"
        }
    });
    let bindings_path = dir.join("bindings.json");
    std::fs::write(
        &bindings_path,
        serde_json::to_vec_pretty(&bindings).unwrap(),
    )
    .unwrap();
    (manifest_path, bindings_path)
}

#[tokio::test(flavor = "multi_thread")]
async fn esp_fleet_verify_and_fleet_flash_enforce_readiness_and_device_claim() {
    let dir = tempfile::tempdir().unwrap();
    let tty_a = dir.path().join("ttyACM2");
    let tty_b = dir.path().join("ttyACM3");
    std::fs::write(&tty_a, b"").unwrap();
    std::fs::write(&tty_b, b"").unwrap();

    let ports_src = Arc::new(FakePorts(vec![
        SerialPortInfo {
            path: tty_a,
            vid: ESPRESSIF_VID,
            pid: 0x1001,
            serial: Some("AA:BB:CC:00:00:01".into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: Some("1-1".into()),
        },
        SerialPortInfo {
            path: tty_b,
            vid: ESPRESSIF_VID,
            pid: 0x1001,
            serial: Some("AA:BB:CC:00:00:02".into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: Some("1-2".into()),
        },
        // Unapproved console must never be touched.
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM9"),
            vid: 0x1a86,
            pid: 0x55d2,
            serial: Some("CONSOLE01".into()),
            product: Some("USB Dual_Serial".into()),
            usb_port: Some("1-9".into()),
        },
    ]));

    let active_watchers = Arc::new(AtomicUsize::new(0));
    let watch_opens = Arc::new(AtomicUsize::new(0));
    let runner_calls = Arc::new(Mutex::new(Vec::new()));
    let runner = Arc::new(ClaimCheckingRunner {
        active_watchers: Arc::clone(&active_watchers),
        calls: Arc::clone(&runner_calls),
    });
    let opener = Arc::new(TrackedOpener {
        active: Arc::clone(&active_watchers),
        opens: Arc::clone(&watch_opens),
        payload: b"dash: f=60 fps=48.0 avg=20.0ms p50=15.0ms p90=30.0ms p99=32.0ms max=34.0ms\n"
            .to_vec(),
    });
    let (filter, _) = espressif_filter_from("");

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
        opener,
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

    let (manifest_path, bindings_path) = write_two_board_fleet_manifest(&dir.path().join("rel"));

    // 1. Without bindings, 2 identical 303a:1001 boards vs 2 images is NOT ready; fleet_flash refuses!
    let unready = call(
        &core,
        "esp.fleet_verify",
        json!({ "manifest": manifest_path, "require_sha256sums": true }),
    )
    .await
    .unwrap();
    assert_eq!(unready["ready"], false);
    assert!(
        call(
            &core,
            "esp.fleet_flash",
            json!({ "manifest": manifest_path, "require_sha256sums": true }),
        )
        .await
        .is_err()
    );
    assert!(runner_calls.lock().unwrap().is_empty());

    // 2. With bindings file, fleet_verify is ready=true for both boards.
    let ready = call(
        &core,
        "esp.fleet_verify",
        json!({
            "manifest": manifest_path,
            "bindings_file": bindings_path,
            "require_sha256sums": true,
        }),
    )
    .await
    .unwrap();
    assert_eq!(ready["ready"], true);
    assert_eq!(ready["plan"]["matched_count"], 2);

    // 3. Start a live watch on board A, then run esp.fleet_flash under multi-device DeviceClaim:
    //    must pause watch (asserted inside ClaimCheckingRunner), flash both boards, publish fleet
    //    report, and resume watch cleanly afterward.
    let dev_a = "espressif:aa:bb:cc:00:00:01";
    call(&core, "esp.watch.start", json!({ "device": dev_a }))
        .await
        .unwrap();
    wait_for_topic(&core, &esp::watch_topic(dev_a), |v| {
        v["lines"].as_array().is_some_and(|a| !a.is_empty())
    })
    .await;
    let opens_before = watch_opens.load(Ordering::SeqCst);

    let ff = call(
        &core,
        "esp.fleet_flash",
        json!({
            "manifest": manifest_path,
            "bindings_file": bindings_path,
            "require_sha256sums": true,
        }),
    )
    .await
    .unwrap();
    let ff_job = ff["job"].as_u64().unwrap();
    let esp_after = wait_for_topic(&core, esp::TOPIC, |v| {
        v["fleet"]["job"] == ff_job && v["fleet"]["status"] == "done"
    })
    .await;
    assert_eq!(esp_after["fleet"]["report"]["succeeded"], 2);
    assert_eq!(esp_after["fleet"]["report"]["failed"], 0);
    assert_eq!(runner_calls.lock().unwrap().len(), 2);

    // Watch automatically resumed on board A after fleet-flash completed.
    wait_for_topic(&core, &esp::watch_topic(dev_a), |v| {
        v["status"] == "watching" && watch_opens.load(Ordering::SeqCst) > opens_before
    })
    .await;
    call(&core, "esp.watch.stop", json!({ "device": dev_a }))
        .await
        .unwrap();
    assert_eq!(active_watchers.load(Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn sim_mcu_full_rpc_flow_ports_health_probe_watch_fleet_capture_and_soak_gate() {
    let dir = tempfile::tempdir().unwrap();
    let tty_a = dir.path().join("ttyACM2");
    let tty_b = dir.path().join("ttyACM3");
    std::fs::write(&tty_a, b"").unwrap();
    std::fs::write(&tty_b, b"").unwrap();

    let ports_src = Arc::new(FakePorts(vec![
        SerialPortInfo {
            path: tty_a,
            vid: ESPRESSIF_VID,
            pid: 0x1001,
            serial: Some("AA:BB:CC:00:00:01".into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: Some("1-1".into()),
        },
        SerialPortInfo {
            path: tty_b,
            vid: ESPRESSIF_VID,
            pid: 0x1001,
            serial: Some("AA:BB:CC:00:00:02".into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: Some("1-2".into()),
        },
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM9"),
            vid: 0x1a86,
            pid: 0x55d2,
            serial: Some("CONSOLE01".into()),
            product: Some("USB Dual_Serial".into()),
            usb_port: Some("1-9".into()),
        },
    ]));

    let active_watchers = Arc::new(AtomicUsize::new(0));
    let watch_opens = Arc::new(AtomicUsize::new(0));
    let runner_calls = Arc::new(Mutex::new(Vec::new()));
    let runner = Arc::new(ClaimCheckingRunner {
        active_watchers: Arc::clone(&active_watchers),
        calls: Arc::clone(&runner_calls),
    });
    let opener = Arc::new(TrackedOpener {
        active: Arc::clone(&active_watchers),
        opens: Arc::clone(&watch_opens),
        payload: concat!(
            "dash: f=60 fps=50.0 min=3.0ms avg=20000us p50=15000us p90=30000us p99=32000us max=35000us underrun=false\n",
            "dash: f=120 fps=52.0 min=2.5ms avg=19000us p50=14000us p90=29000us p99=33000us max=34000us underrun=false\n",
        )
        .as_bytes()
        .to_vec(),
    });
    let (filter, _) = espressif_filter_from("");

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
        opener,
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

    let dev_a = "espressif:aa:bb:cc:00:00:01";
    let (manifest_path, bindings_path) = write_two_board_fleet_manifest(&dir.path().join("rel"));

    // 1. esp.ports & esp.health
    let ports_out = call(&core, "esp.ports", json!({})).await.unwrap();
    assert_eq!(ports_out["ports"].as_array().unwrap().len(), 2);
    let health_out = call(&core, "esp.health", json!({})).await.unwrap();
    assert_eq!(health_out["espflash_ok"], true);
    assert_eq!(health_out["device_count"], 2);

    // 2. esp.watch.start + esp.watch.tail (live FPS & AVG/P50/P90/P99/MAX, strictly no min)
    call(&core, "esp.watch.start", json!({ "device": dev_a }))
        .await
        .unwrap();
    wait_for_topic(&core, &esp::watch_topic(dev_a), |v| {
        v["lines"].as_array().is_some_and(|a| a.len() >= 2)
    })
    .await;
    let tail = call(&core, "esp.watch.tail", json!({ "device": dev_a }))
        .await
        .unwrap();
    assert_eq!(tail["telemetry"]["fps_avg"], 51.0);
    assert_eq!(tail["telemetry"]["avg_ms"], 19.5);
    assert_eq!(tail["telemetry"]["max_ms"], 35.0);
    assert!(tail["telemetry"].get("min_ms").is_none());

    // 3. esp.probe under DeviceClaim (pauses watch -> probes -> resumes watch)
    let probe = call(&core, "esp.probe", json!({ "device": dev_a }))
        .await
        .unwrap();
    let probe_job = probe["job"].as_u64().unwrap();
    let esp_probe = wait_for_topic(&core, esp::TOPIC, |v| {
        v["devices"][dev_a]["last_op"]["job"] == probe_job
            && v["devices"][dev_a]["last_op"]["status"] == "done"
    })
    .await;
    assert_eq!(
        esp_probe["devices"][dev_a]["last_op"]["board"]["chip"],
        "esp32c3"
    );

    // 4. esp.fleet_verify & esp.fleet_flash under multi-device DeviceClaim
    let fv = call(
        &core,
        "esp.fleet_verify",
        json!({
            "manifest": manifest_path,
            "bindings_file": bindings_path,
            "require_sha256sums": true,
        }),
    )
    .await
    .unwrap();
    assert_eq!(fv["ready"], true);

    let ff = call(
        &core,
        "esp.fleet_flash",
        json!({
            "manifest": manifest_path,
            "bindings_file": bindings_path,
            "require_sha256sums": true,
        }),
    )
    .await
    .unwrap();
    let ff_job = ff["job"].as_u64().unwrap();
    let esp_ff = wait_for_topic(&core, esp::TOPIC, |v| {
        v["fleet"]["job"] == ff_job && v["fleet"]["status"] == "done"
    })
    .await;
    assert_eq!(esp_ff["fleet"]["report"]["succeeded"], 2);

    // 5. esp.fleet_capture refuses parent traversal fail-closed, then captures both boards under
    //    DeviceClaim (pausing active watch on dev_a and resuming afterward).
    assert!(
        call(
            &core,
            "esp.fleet_capture",
            json!({ "out_dir": "../escape", "lines": 2 }),
        )
        .await
        .is_err()
    );
    let cap_dir = dir.path().join("soak-capture");
    let opens_before_cap = watch_opens.load(Ordering::SeqCst);
    let fc = call(
        &core,
        "esp.fleet_capture",
        json!({
            "out_dir": cap_dir,
            "lines": 2,
            "timeout_secs": 5,
            "reattach": false,
        }),
    )
    .await
    .unwrap();
    let fc_job = fc["job"].as_u64().unwrap();
    let esp_fc = wait_for_topic(&core, esp::TOPIC, |v| {
        v["capture"]["job"] == fc_job && v["capture"]["status"] == "done"
    })
    .await;
    assert_eq!(esp_fc["capture"]["summary"]["ok"], true);
    assert_eq!(esp_fc["capture"]["summary"]["total_lines"], 4);

    // Watch automatically resumed on dev_a after fleet_capture finished.
    wait_for_topic(&core, &esp::watch_topic(dev_a), |v| {
        v["status"] == "watching" && watch_opens.load(Ordering::SeqCst) > opens_before_cap
    })
    .await;

    // 6. esp.soak_gate evaluates the captured directory -> PASS + FPS & AVG/P50/P90/P99/MAX
    //    scorecard (strictly omitting min) and publishes it into topic `esp`.
    let sg_ok = call(
        &core,
        "esp.soak_gate",
        json!({
            "capture_dir": cap_dir,
            "min_duration_secs": 0,
            "max_gap_ms": 5000,
        }),
    )
    .await
    .unwrap();
    assert_eq!(sg_ok["ok"], true);
    assert_eq!(sg_ok["report"]["pass"], true);
    assert_eq!(sg_ok["report"]["board_count"], 2);
    let b0_tel = &sg_ok["report"]["boards"][0]["telemetry"];
    assert_eq!(b0_tel["fps_avg"], 51.0);
    assert_eq!(b0_tel["avg_ms"], 19.5);
    assert_eq!(b0_tel["p99_ms"], 33.0);
    assert_eq!(b0_tel["max_ms"], 35.0);
    assert!(b0_tel.get("min_ms").is_none() && b0_tel.get("min").is_none());

    let esp_sg = wait_for_topic(&core, esp::TOPIC, |v| v["soak_gate"]["pass"] == true).await;
    assert_eq!(esp_sg["soak_gate"]["board_count"], 2);

    // 7. esp.soak_gate fails closed when a custom fail pattern matches.
    let sg_fail = call(
        &core,
        "esp.soak_gate",
        json!({
            "capture_dir": cap_dir,
            "fail_on_pattern": ["f=120"],
        }),
    )
    .await
    .unwrap();
    assert_eq!(sg_fail["ok"], false);
    assert_eq!(sg_fail["report"]["pass"], false);

    // 7b. esp.bench_table parses captured telemetry into Markdown & Gaia-compatible JSON (no min).
    let bt_md = call(
        &core,
        "esp.bench_table",
        json!({ "capture_dir": cap_dir, "format": "md" }),
    )
    .await
    .unwrap();
    assert_eq!(bt_md["ok"], true);
    assert_eq!(
        bt_md["table"]["format"],
        atlas_espressif::BENCH_TABLE_FORMAT
    );
    assert_eq!(bt_md["table"]["board_count"], 2);
    assert_eq!(bt_md["table"]["rows"][0]["fps_avg"], 51.0);
    assert_eq!(bt_md["table"]["rows"][0]["avg_ms"], 19.5);
    assert_eq!(bt_md["table"]["rows"][0]["max_ms"], 35.0);
    let rendered_md = bt_md["rendered"].as_str().unwrap();
    assert!(rendered_md.contains("| Board / Serial |"));
    assert!(!rendered_md.to_ascii_lowercase().contains("min"));
    assert!(
        !serde_json::to_string(&bt_md["table"])
            .unwrap()
            .contains("\"min")
    );

    // 7c. esp.bindings_init generates a passive starter template without guessing shared VID:PID.
    let gen_bindings = dir.path().join("generated-bindings.json");
    let bi = call(
        &core,
        "esp.bindings_init",
        json!({
            "manifest": manifest_path,
            "out_file": gen_bindings,
        }),
    )
    .await
    .unwrap();
    assert_eq!(bi["ok"], true);
    assert_eq!(bi["report"]["complete"], false);
    assert!(gen_bindings.is_file());
    assert!(
        call(
            &core,
            "esp.bindings_init",
            json!({ "manifest": manifest_path, "out_file": "../escape.json" }),
        )
        .await
        .is_err()
    );

    // 7d. esp.proof_bundle exports & SHA-256 verifies a self-contained bundle (and refuses `..`).
    assert!(
        call(
            &core,
            "esp.proof_bundle",
            json!({ "capture_dir": cap_dir, "out_dir": "../escape-proof" }),
        )
        .await
        .is_err()
    );
    let proof_dir = dir.path().join("proof-bundle");
    let pb = call(
        &core,
        "esp.proof_bundle",
        json!({
            "capture_dir": cap_dir,
            "out_dir": proof_dir,
            "manifest": manifest_path,
            "max_resets": 0,
            "min_fps": 45.0,
        }),
    )
    .await
    .unwrap();
    assert_eq!(pb["ok"], true);
    assert_eq!(pb["verified"], true);
    assert_eq!(
        pb["summary"]["format"],
        atlas_espressif::PROOF_BUNDLE_FORMAT
    );
    assert!(
        atlas_espressif::verify_proof_bundle(&proof_dir)
            .unwrap()
            .pass
    );
    let esp_pb = wait_for_topic(&core, esp::TOPIC, |v| {
        v["proof_bundle"]["verified"] == true && v["proof_bundle"]["summary"]["pass"] == true
    })
    .await;
    assert!(esp_pb["proof_bundle"]["summary"]["manifest_sha256"].is_string());

    // 7e. esp.proof_verify validates SHA-256s fail-closed and refuses traversal.
    let pv_ok = call(
        &core,
        "esp.proof_verify",
        json!({ "bundle_dir": proof_dir }),
    )
    .await
    .unwrap();
    assert_eq!(pv_ok["ok"], true);
    assert_eq!(pv_ok["verified"], true);
    assert_eq!(pv_ok["summary"]["pass"], true);
    assert!(
        call(
            &core,
            "esp.proof_verify",
            json!({ "bundle_dir": "../escape" })
        )
        .await
        .is_err()
    );

    // 7f. esp.proof_diff compares verified bundles, flags FPS/P99 regressions, and refuses tamper.
    let diff_out = dir.path().join("proof-diff.md");
    let pd_same = call(
        &core,
        "esp.proof_diff",
        json!({
            "baseline": proof_dir,
            "candidate": proof_dir,
            "format": "md",
            "max_fps_drop_pct": 5.0,
            "max_p99_growth_pct": 5.0,
            "out_file": diff_out,
        }),
    )
    .await
    .unwrap();
    assert_eq!(pd_same["ok"], true);
    assert_eq!(
        pd_same["diff"]["format"],
        atlas_espressif::PROOF_DIFF_FORMAT
    );
    assert_eq!(pd_same["diff"]["pass"], true);
    assert_eq!(pd_same["diff"]["matched_count"], 2);
    assert_eq!(pd_same["diff"]["rows"][0]["fps"]["delta"], 0.0);
    assert_eq!(pd_same["diff"]["rows"][0]["p99_ms"]["delta"], 0.0);
    let diff_md = pd_same["rendered"].as_str().unwrap();
    assert!(diff_md.contains("| Board / Serial |"));
    assert!(!diff_md.to_ascii_lowercase().contains("min"), "{diff_md}");
    assert!(
        !serde_json::to_string(&pd_same["diff"])
            .unwrap()
            .contains("\"min")
    );
    assert!(diff_out.is_file());
    assert!(
        call(
            &core,
            "esp.proof_diff",
            json!({
                "baseline": proof_dir,
                "candidate": proof_dir,
                "out_file": "../escape-diff.md",
            }),
        )
        .await
        .is_err()
    );

    // Build a degraded candidate proof bundle (lower FPS + higher P99) to verify regression flagging.
    let deg_cap_dir = dir.path().join("soak-degraded");
    std::fs::create_dir_all(&deg_cap_dir).unwrap();
    let deg_rec = atlas_espressif::CaptureRecord {
        ts_ms: 1_000,
        seq: 1,
        port: "/dev/ttyACM2".into(),
        serial: Some("AA:BB:CC:00:00:01".into()),
        line: "dash: f=60 fps=32.0 min=4.0ms avg=31.0ms p50=28.0ms p90=50.0ms p99=58.0ms max=60.0ms tags=1 heap=24576B underrun=false".into(),
    };
    std::fs::write(
        deg_cap_dir.join("aa-bb-cc-00-00-01.jsonl"),
        format!("{}\n", serde_json::to_string(&deg_rec).unwrap()),
    )
    .unwrap();
    let deg_summary = atlas_espressif::FleetCaptureSummary {
        out_dir: deg_cap_dir.clone(),
        boards: vec![atlas_espressif::FleetCaptureBoardSummary {
            serial: "AA:BB:CC:00:00:01".into(),
            bound_image: None,
            port: "/dev/ttyACM2".into(),
            path: "aa-bb-cc-00-00-01.jsonl".into(),
            lines: 1,
            reconnects: 0,
            duration_ms: 10_000,
            ok: true,
            error: None,
        }],
        total_lines: 1,
        total_reconnects: 0,
        ok: true,
    };
    std::fs::write(
        deg_cap_dir.join(atlas_espressif::FLEET_CAPTURE_SUMMARY_FILE),
        serde_json::to_string_pretty(&deg_summary).unwrap(),
    )
    .unwrap();
    let deg_proof_dir = dir.path().join("proof-degraded");
    let pb_deg = call(
        &core,
        "esp.proof_bundle",
        json!({
            "capture_dir": deg_cap_dir,
            "out_dir": deg_proof_dir,
            "max_resets": 0,
            "min_fps": 20.0,
        }),
    )
    .await
    .unwrap();
    assert_eq!(pb_deg["ok"], true);

    let pd_reg = call(
        &core,
        "esp.proof_diff",
        json!({
            "baseline": proof_dir,
            "candidate": deg_proof_dir,
            "max_fps_drop_pct": 10.0,
            "max_p99_growth_pct": 15.0,
        }),
    )
    .await
    .unwrap();
    assert_eq!(pd_reg["ok"], false);
    assert_eq!(pd_reg["diff"]["pass"], false);
    let r0_regs = pd_reg["diff"]["rows"][0]["regressions"].as_array().unwrap();
    assert_eq!(r0_regs.len(), 2);

    // Tamper one byte in candidate bundle -> BOTH esp.proof_verify and esp.proof_diff reject fail-closed!
    let tampered_md = deg_proof_dir.join(atlas_espressif::BENCH_TABLE_MD_FILE);
    let orig_md = std::fs::read_to_string(&tampered_md).unwrap();
    std::fs::write(&tampered_md, format!("{orig_md}x")).unwrap();
    assert!(
        call(
            &core,
            "esp.proof_verify",
            json!({ "bundle_dir": deg_proof_dir }),
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.proof_diff",
            json!({
                "baseline": proof_dir,
                "candidate": deg_proof_dir,
            }),
        )
        .await
        .is_err()
    );

    // 7g. esp.proof_list safely scans dirs.state/esp-proof-bundles/ (empty before first default
    //     export, populated newest-first after default esp.proof_bundle, refuses `..` traversal).
    let pl_empty = call(&core, "esp.proof_list", json!({})).await.unwrap();
    assert_eq!(pl_empty["ok"], true);
    assert_eq!(pl_empty["list"]["count"], 0);
    assert!(
        call(&core, "esp.proof_list", json!({ "dir": "../escape" }))
            .await
            .is_err()
    );

    let pb_default = call(
        &core,
        "esp.proof_bundle",
        json!({
            "capture_dir": cap_dir,
            "max_resets": 0,
            "min_fps": 45.0,
        }),
    )
    .await
    .unwrap();
    assert_eq!(pb_default["ok"], true);

    let pl_after = call(&core, "esp.proof_list", json!({})).await.unwrap();
    assert_eq!(pl_after["ok"], true);
    assert_eq!(
        pl_after["list"]["format"],
        atlas_espressif::PROOF_LIST_FORMAT
    );
    assert_eq!(pl_after["list"]["count"], 1);
    assert_eq!(pl_after["list"]["verified_pass_count"], 1);
    assert_eq!(pl_after["list"]["bundles"][0]["verified"], true);
    assert_eq!(pl_after["list"]["bundles"][0]["pass"], true);
    assert_eq!(pl_after["list"]["bundles"][0]["device_count"], 2);
    assert_eq!(pl_after["list"]["bundles"][0]["aggregate_fps"], 51.0);

    // 7h. esp.proof_export_gaia exports Gaia hardware-proof JSON safely under
    //     dirs.state/esp-proof-bundles/, omits `min`, and refuses traversal & tamper fail-closed.
    let gaia_exp = call(
        &core,
        "esp.proof_export_gaia",
        json!({ "bundle_dir": proof_dir }),
    )
    .await
    .unwrap();
    assert_eq!(gaia_exp["ok"], true);
    assert_eq!(
        gaia_exp["gaia_proof"]["format"],
        atlas_espressif::GAIA_HARDWARE_PROOF_FORMAT
    );
    assert_eq!(gaia_exp["gaia_proof"]["device_count"], 2);
    let gaia_out_path = PathBuf::from(gaia_exp["out_file"].as_str().unwrap());
    assert!(gaia_out_path.is_file());
    assert!(
        !std::fs::read_to_string(&gaia_out_path)
            .unwrap()
            .contains("\"min")
    );
    assert!(
        call(
            &core,
            "esp.proof_export_gaia",
            json!({ "bundle_dir": proof_dir, "out_file": "../escape-gaia.json" }),
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.proof_export_gaia",
            json!({ "bundle_dir": deg_proof_dir }),
        )
        .await
        .is_err()
    );

    // 7i. esp.diagnostics scans clean capture -> severity="ok" (published in topic `esp`),
    //     refuses `..` traversal, and detects reset + underrun/drop + thermal + heap leak + P99 spike.
    let diag_ok = call(
        &core,
        "esp.diagnostics",
        json!({ "capture_dir": cap_dir, "max_p99_ms": 40.0 }),
    )
    .await
    .unwrap();
    assert_eq!(diag_ok["ok"], true);
    assert_eq!(
        diag_ok["report"]["format"],
        atlas_espressif::DIAGNOSTICS_FORMAT
    );
    assert_eq!(diag_ok["report"]["severity"], "ok");
    assert!(
        !serde_json::to_string(&diag_ok["report"])
            .unwrap()
            .contains("\"min")
    );
    let esp_diag =
        wait_for_topic(&core, esp::TOPIC, |v| v["diagnostics"]["severity"] == "ok").await;
    assert_eq!(esp_diag["diagnostics"]["board_count"], 2);

    assert!(
        call(
            &core,
            "esp.diagnostics",
            json!({ "capture_dir": "../escape-diag" }),
        )
        .await
        .is_err()
    );

    let anom_cap_dir = dir.path().join("soak-anomalous");
    std::fs::create_dir_all(&anom_cap_dir).unwrap();
    let anom_lines = [
        "rst:0x3 (SW_RESET),boot:0x8",
        "dash: f=60 fps=24.0 avg=42.0ms p50=38.0ms p90=58.0ms p99=72.0ms max=85.0ms die=89.5C heap=65536B ur=2 drp=3",
        "dash: f=120 fps=23.0 avg=43.0ms p50=39.0ms p90=60.0ms p99=74.0ms max=86.0ms die=90.2C heap=49152B ur=0 drp=0",
        "dash: f=180 fps=22.0 avg=44.0ms p50=40.0ms p90=62.0ms p99=76.0ms max=88.0ms die=91.0C heap=32768B ur=0 drp=0",
    ];
    let mut anom_raw = String::new();
    for (idx, line) in anom_lines.iter().enumerate() {
        let rec = atlas_espressif::CaptureRecord {
            ts_ms: 1_000 + (idx as u64) * 1_000,
            seq: (idx as u64) + 1,
            port: "/dev/ttyACM2".into(),
            serial: Some("AA:BB:CC:00:00:01".into()),
            line: (*line).into(),
        };
        anom_raw.push_str(&serde_json::to_string(&rec).unwrap());
        anom_raw.push('\n');
    }
    std::fs::write(anom_cap_dir.join("aa-bb-cc-00-00-01.jsonl"), anom_raw).unwrap();
    let anom_summary = atlas_espressif::FleetCaptureSummary {
        out_dir: anom_cap_dir.clone(),
        boards: vec![atlas_espressif::FleetCaptureBoardSummary {
            serial: "AA:BB:CC:00:00:01".into(),
            bound_image: None,
            port: "/dev/ttyACM2".into(),
            path: "aa-bb-cc-00-00-01.jsonl".into(),
            lines: anom_lines.len() as u64,
            reconnects: 0,
            duration_ms: 10_000,
            ok: true,
            error: None,
        }],
        total_lines: anom_lines.len() as u64,
        total_reconnects: 0,
        ok: true,
    };
    std::fs::write(
        anom_cap_dir.join(atlas_espressif::FLEET_CAPTURE_SUMMARY_FILE),
        serde_json::to_string_pretty(&anom_summary).unwrap(),
    )
    .unwrap();

    let diag_bad = call(
        &core,
        "esp.diagnostics",
        json!({
            "capture_dir": anom_cap_dir,
            "max_die_c": 85.0,
            "max_heap_drop_bytes": 16_384,
            "max_p99_ms": 50.0,
        }),
    )
    .await
    .unwrap();
    assert_eq!(diag_bad["ok"], false);
    assert_eq!(diag_bad["report"]["severity"], "fail");
    let findings = diag_bad["report"]["boards"][0]["findings"]
        .as_array()
        .unwrap();
    let cats: Vec<&str> = findings
        .iter()
        .filter_map(|f| f["category"].as_str())
        .collect();
    for expected in [
        "reset",
        "underrun",
        "drop",
        "thermal",
        "heap_leak",
        "latency_spike",
    ] {
        assert!(cats.contains(&expected), "missing {expected} in {cats:?}");
    }

    // 7j. esp.proof_report writes a verified, zero-script, zero-URL dark HTML+SVG report
    //     under <bundle-dir>/proof-report.html and refuses traversal & tamper fail-closed.
    let rep_ok = call(
        &core,
        "esp.proof_report",
        json!({ "bundle_dir": proof_dir }),
    )
    .await
    .unwrap();
    assert_eq!(rep_ok["ok"], true);
    assert_eq!(rep_ok["report"]["verified"], true);
    assert_eq!(rep_ok["report"]["diagnostics_severity"], "ok");
    let rep_path = PathBuf::from(rep_ok["out_file"].as_str().unwrap());
    assert_eq!(
        rep_path,
        proof_dir.join(atlas_espressif::PROOF_REPORT_HTML_FILE)
    );
    assert!(rep_path.is_file());
    let rep_html = std::fs::read_to_string(&rep_path).unwrap();
    let rep_lower = rep_html.to_ascii_lowercase();
    assert!(!rep_lower.contains("<script"));
    assert!(!rep_lower.contains("http://") && !rep_lower.contains("https://"));
    assert!(rep_html.contains("<svg "));
    assert!(rep_html.contains("P99 (ms)"));
    assert!(!rep_lower.contains("min (ms)"));
    // Writing proof-report.html inside bundle_dir keeps verify_proof_bundle 100% green.
    assert!(
        atlas_espressif::verify_proof_bundle(&proof_dir)
            .unwrap()
            .pass
    );
    assert!(
        call(
            &core,
            "esp.proof_report",
            json!({ "bundle_dir": proof_dir, "out_file": "../escape-report.html" }),
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.proof_report",
            json!({ "bundle_dir": deg_proof_dir }),
        )
        .await
        .is_err()
    );

    // 7k. esp.proof_archive writes a 100% byte-reproducible POSIX ustar archive, self-verifies
    //     ustar checksums + embedded SHA-256s, and refuses traversal & tamper fail-closed.
    let tar_a = dir.path().join("repro-a.tar");
    let tar_b = dir.path().join("repro-b.tar");
    let ar_a = call(
        &core,
        "esp.proof_archive",
        json!({ "bundle_dir": proof_dir, "out_file": tar_a }),
    )
    .await
    .unwrap();
    let ar_b = call(
        &core,
        "esp.proof_archive",
        json!({ "bundle_dir": proof_dir, "out_file": tar_b }),
    )
    .await
    .unwrap();
    assert_eq!(ar_a["ok"], true);
    assert_eq!(ar_a["archive"]["verified"], true);
    assert_eq!(ar_a["archive"]["sha256"], ar_b["archive"]["sha256"]);
    assert_eq!(ar_a["archive"]["size_bytes"], ar_b["archive"]["size_bytes"]);
    assert_eq!(
        std::fs::read(&tar_a).unwrap(),
        std::fs::read(&tar_b).unwrap()
    );
    let ar_ver = atlas_espressif::verify_proof_archive(&tar_a).unwrap();
    assert!(ar_ver.verified && ar_ver.pass && ar_ver.has_report && ar_ver.has_gaia);

    // Default safe out_file lands under dirs.state/esp-proof-bundles/<stem>.tar.
    let ar_def = call(
        &core,
        "esp.proof_archive",
        json!({ "bundle_dir": proof_dir }),
    )
    .await
    .unwrap();
    assert_eq!(ar_def["ok"], true);
    assert_eq!(ar_def["archive"]["sha256"], ar_a["archive"]["sha256"]);
    assert!(PathBuf::from(ar_def["out_file"].as_str().unwrap()).is_file());

    // Tampering one byte in the archive fails verify_proof_archive fail-closed.
    let mut bad_tar = std::fs::read(&tar_b).unwrap();
    bad_tar[512] ^= 0x01;
    std::fs::write(&tar_b, bad_tar).unwrap();
    assert!(atlas_espressif::verify_proof_archive(&tar_b).is_err());

    // 7l. esp.proof_archive_verify passes on valid tar_a and refuses tampered tar_b & traversal.
    let pav_ok = call(
        &core,
        "esp.proof_archive_verify",
        json!({ "archive": tar_a }),
    )
    .await
    .unwrap();
    assert_eq!(pav_ok["ok"], true);
    assert_eq!(pav_ok["archive"]["verified"], true);
    assert_eq!(pav_ok["archive"]["has_report"], true);
    assert_eq!(pav_ok["archive"]["has_gaia"], true);
    assert!(
        call(
            &core,
            "esp.proof_archive_verify",
            json!({ "archive": tar_b }),
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.proof_archive_verify",
            json!({ "archive": "../escape.tar" }),
        )
        .await
        .is_err()
    );

    // 7m. esp.proof_extract extracts verified archive, confirms verify_proof_bundle PASS, and
    //     refuses non-empty collision, traversal, and tampered archive fail-closed.
    let ext_dir = dir.path().join("extracted-rpc");
    let pe_ok = call(
        &core,
        "esp.proof_extract",
        json!({ "archive": tar_a, "out_dir": ext_dir }),
    )
    .await
    .unwrap();
    assert_eq!(pe_ok["ok"], true);
    assert_eq!(pe_ok["extraction"]["verified"], true);
    assert_eq!(pe_ok["extraction"]["has_report"], true);
    assert_eq!(pe_ok["extraction"]["has_gaia"], true);
    assert!(atlas_espressif::verify_proof_bundle(&ext_dir).unwrap().pass);
    // Re-extracting into non-empty dir refused!
    assert!(
        call(
            &core,
            "esp.proof_extract",
            json!({ "archive": tar_a, "out_dir": ext_dir }),
        )
        .await
        .is_err()
    );
    // Traversal out_dir refused!
    assert!(
        call(
            &core,
            "esp.proof_extract",
            json!({ "archive": tar_a, "out_dir": "../escape-extract" }),
        )
        .await
        .is_err()
    );
    // Tampered archive refused!
    assert!(
        call(
            &core,
            "esp.proof_extract",
            json!({ "archive": tar_b, "out_dir": dir.path().join("never-rpc") }),
        )
        .await
        .is_err()
    );

    // Traversal out_file & tampered source bundle are refused fail-closed.
    assert!(
        call(
            &core,
            "esp.proof_archive",
            json!({ "bundle_dir": proof_dir, "out_file": "../escape.tar" }),
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.proof_archive",
            json!({ "bundle_dir": deg_proof_dir }),
        )
        .await
        .is_err()
    );

    // 8. Stop watch cleanly.
    call(&core, "esp.watch.stop", json!({ "device": dev_a }))
        .await
        .unwrap();
    assert_eq!(active_watchers.load(Ordering::SeqCst), 0);
}

#[cfg(unix)]
#[tokio::test]
async fn esp_ui_tunnel_rpcs_serve_http_and_enforce_safety() {
    use std::io::{Read, Write};
    use std::net::{Shutdown, TcpStream};
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use atlas_espressif::{
        DefaultCaptureOpener, FLAG_FIN, FrameDecoder, KIND_CLOSE, KIND_DATA, KIND_OPEN, KIND_PING,
        KIND_PONG, UsbFilter, encode_frame,
    };

    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("mcu-ui-rpc.sock");
    let listener = UnixListener::bind(&sock_path).unwrap();

    // Backend has a disallowed 1a86:55d2 device to verify strict UsbFilter refusal.
    let parts = Parts {
        esp: Some(EspBackend {
            ports: Arc::new(FakePorts(vec![SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM0"),
                vid: 0x1a86,
                pid: 0x55d2,
                serial: Some("5B7C000001".into()),
                product: Some("USB Dual_Serial".into()),
                usb_port: Some("1-3.2".into()),
            }])),
            runner: Arc::new(FakeRunner(Ok("espflash 4.7.0".into()))),
            opener: Arc::new(DefaultCaptureOpener),
            filter: UsbFilter::espressif_only(),
        }),
        ..Parts::default()
    };
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        parts,
    )
    .await;

    // 1. Refuse disallowed 1a86:55d2 serial port and `..` traversal unix socket path fail-closed.
    assert!(
        call(
            &core,
            "esp.ui_tunnel_start",
            json!({ "port": "/dev/ttyACM0" })
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_tunnel_start",
            json!({ "unix_socket": "../escape.sock" }),
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_tunnel_start",
            json!({ "unix_socket": sock_path, "port": "/dev/ttyACM0" }),
        )
        .await
        .is_err()
    );

    // 2. Spawn simulated HMCU v1 device on the Unix socket.
    let dev_stop = Arc::new(AtomicBool::new(false));
    let dev_stop_clone = Arc::clone(&dev_stop);
    let dev_thread = std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        let _ = conn.set_read_timeout(Some(Duration::from_millis(50)));
        let mut dec = FrameDecoder::new();
        let mut buf = [0u8; 2048];
        let mut reqs: std::collections::HashMap<u16, Vec<u8>> = std::collections::HashMap::new();
        while !dev_stop_clone.load(Ordering::Relaxed) {
            match conn.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    for &b in &buf[..n] {
                        let Some(frame) = dec.push_byte(b) else {
                            continue;
                        };
                        match frame.kind {
                            KIND_PING => {
                                let pong = encode_frame(KIND_PONG, 0, 0, &frame.payload).unwrap();
                                let _ = conn.write_all(&pong);
                            }
                            KIND_OPEN => {
                                reqs.insert(frame.stream_id, Vec::new());
                            }
                            KIND_DATA => {
                                let entry = reqs.entry(frame.stream_id).or_default();
                                entry.extend_from_slice(&frame.payload);
                                if entry.windows(4).any(|w| w == b"\r\n\r\n") {
                                    let body = "<html><body>Atlas Embedded UI OK</body></html>";
                                    let resp = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                        body.len(),
                                        body
                                    );
                                    let data = encode_frame(
                                        KIND_DATA,
                                        FLAG_FIN,
                                        frame.stream_id,
                                        resp.as_bytes(),
                                    )
                                    .unwrap();
                                    let close =
                                        encode_frame(KIND_CLOSE, 0, frame.stream_id, &[]).unwrap();
                                    let _ = conn.write_all(&data);
                                    let _ = conn.write_all(&close);
                                    reqs.remove(&frame.stream_id);
                                }
                            }
                            KIND_CLOSE => {
                                reqs.remove(&frame.stream_id);
                            }
                            _ => {}
                        }
                    }
                }
                Err(err)
                    if err.kind() == std::io::ErrorKind::WouldBlock
                        || err.kind() == std::io::ErrorKind::TimedOut =>
                {
                    continue;
                }
                Err(_) => break,
            }
        }
    });

    // 3. Start UI tunnel via RPC -> published inside topic `esp` (`tunnels`).
    let started = call(
        &core,
        "esp.ui_tunnel_start",
        json!({
            "id": "sim-ui",
            "unix_socket": format!("unix://{}", sock_path.display()),
            "bind_port": 0,
        }),
    )
    .await
    .unwrap();
    assert_eq!(started["ok"], true);
    assert_eq!(started["tunnel"]["id"], "sim-ui");
    assert_eq!(started["tunnel"]["running"], true);
    let listen_addr = started["tunnel"]["listen_addr"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(listen_addr.starts_with("127.0.0.1:"));

    let topic_live = wait_for_topic(&core, esp::TOPIC, |v| {
        v["tunnels"].as_array().is_some_and(|arr| {
            arr.iter()
                .any(|t| t["id"] == "sim-ui" && t["running"] == true)
        })
    })
    .await;
    assert_eq!(topic_live["tunnels"].as_array().unwrap().len(), 1);

    // 4. Perform real HTTP GET over the tunnel's loopback URL.
    let addr_req = listen_addr.clone();
    let resp_text = tokio::task::spawn_blocking(move || {
        let mut tcp = TcpStream::connect(&addr_req).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        tcp.write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .unwrap();
        tcp.shutdown(Shutdown::Write).unwrap();
        let mut resp = Vec::new();
        tcp.read_to_end(&mut resp).unwrap();
        String::from_utf8(resp).unwrap()
    })
    .await
    .unwrap();
    assert!(resp_text.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(resp_text.contains("Atlas Embedded UI OK"));

    // 5. Verify `esp.ui_tunnel_list` reports live frames_ok, total_streams, and RTT from PING/PONG.
    let deadline = Instant::now() + Duration::from_secs(2);
    let list_doc = loop {
        let doc = call(&core, "esp.ui_tunnel_list", json!({})).await.unwrap();
        let t = &doc["tunnels"][0];
        if t["pongs_received"].as_u64().unwrap_or(0) >= 1 && t["rtt_ms"].is_number() {
            break doc;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for tunnel RTT: {doc}"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    };
    assert_eq!(list_doc["ok"], true);
    assert!(list_doc["tunnels"][0]["frames_ok"].as_u64().unwrap() >= 2);
    assert!(list_doc["tunnels"][0]["total_streams"].as_u64().unwrap() >= 1);
    assert!(list_doc["tunnels"][0]["bytes_rx"].as_u64().unwrap() > 0);

    // 6. Stop tunnel via RPC -> removed from `esp.ui_tunnel_list` and topic `esp`.
    let stopped = call(&core, "esp.ui_tunnel_stop", json!({ "id": "sim-ui" }))
        .await
        .unwrap();
    assert_eq!(stopped["ok"], true);
    assert_eq!(stopped["stopped"], true);

    let list_after = call(&core, "esp.ui_tunnel_list", json!({})).await.unwrap();
    assert_eq!(list_after["tunnels"].as_array().unwrap().len(), 0);

    let _topic_cleared = wait_for_topic(&core, esp::TOPIC, |v| {
        v["tunnels"].as_array().is_some_and(Vec::is_empty)
    })
    .await;

    dev_stop.store(true, Ordering::Relaxed);
    let _ = dev_thread.join();
}

#[cfg(unix)]
#[tokio::test]
async fn esp_ui_probe_and_direct_targets_enforce_safety_and_busy_guards() {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    use atlas_espressif::{FrameDecoder, KIND_PING, KIND_PONG, UsbFilter, encode_frame};

    let dir = tempfile::tempdir().unwrap();
    let ok_sock = dir.path().join("hmcu-probe-ok.sock");
    let silent_sock = dir.path().join("hmcu-probe-silent.sock");
    let ok_listener = UnixListener::bind(&ok_sock).unwrap();
    let silent_listener = UnixListener::bind(&silent_sock).unwrap();

    // Fake USB ports: one allowed 303a:1001 device (we will start Watch on it to prove busy guard)
    // and one disallowed 1a86:55d2 device (must always be refused).
    let active_watchers = Arc::new(AtomicUsize::new(0));
    let watch_opens = Arc::new(AtomicUsize::new(0));
    let parts = Parts {
        esp: Some(EspBackend {
            ports: Arc::new(FakePorts(vec![
                SerialPortInfo {
                    path: PathBuf::from("/dev/ttyACM2"),
                    vid: ESPRESSIF_VID,
                    pid: 0x1001,
                    serial: Some("AA:BB:CC:11:22:33".into()),
                    product: Some("USB JTAG/serial debug unit".into()),
                    usb_port: Some("1-1".into()),
                },
                SerialPortInfo {
                    path: PathBuf::from("/dev/ttyACM0"),
                    vid: 0x1a86,
                    pid: 0x55d2,
                    serial: Some("5B7C000001".into()),
                    product: Some("USB Dual_Serial".into()),
                    usb_port: Some("1-3.2".into()),
                },
            ])),
            runner: Arc::new(FakeRunner(Ok("espflash 4.7.0".into()))),
            opener: Arc::new(TrackedOpener {
                active: Arc::clone(&active_watchers),
                opens: Arc::clone(&watch_opens),
                payload: b"boot ok\n".to_vec(),
            }),
            filter: UsbFilter::espressif_only(),
        }),
        ..Parts::default()
    };
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        parts,
    )
    .await;

    // 1. Refuse disallowed 1a86:55d2 port and `..` unix socket traversal.
    assert!(
        call(
            &core,
            "esp.ui_tunnel_probe",
            json!({ "port": "/dev/ttyACM0" })
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_tunnel_probe",
            json!({ "unix_socket": "../escape.sock" }),
        )
        .await
        .is_err()
    );

    // 2. Busy guard: start Watch on the allowed 303a device, then prove esp.ui_tunnel_probe
    //    refuses without touching or disrupting the active watch.
    let dev_key = "espressif:aa:bb:cc:11:22:33";
    call(&core, "esp.watch.start", json!({ "device": dev_key }))
        .await
        .unwrap();
    let _watching = wait_for_topic(&core, &esp::watch_topic(dev_key), |v| {
        v["status"] == "watching"
    })
    .await;
    let busy_err = call(&core, "esp.ui_tunnel_probe", json!({ "device": dev_key }))
        .await
        .unwrap_err();
    assert!(
        busy_err.0.contains("watched"),
        "expected busy watch refusal, got: {}",
        busy_err.0
    );
    call(&core, "esp.watch.stop", json!({ "device": dev_key }))
        .await
        .unwrap();

    // 3. Responsive Unix socket probe (with ASCII + BTC4 noise before PONG) -> responsive=true + rtt_ms.
    let ok_thread = std::thread::spawn(move || {
        let (mut conn, _) = ok_listener.accept().unwrap();
        let _ = conn.set_read_timeout(Some(Duration::from_millis(50)));
        let mut dec = FrameDecoder::new();
        let mut buf = [0u8; 256];
        for _ in 0..40 {
            if let Ok(n) = conn.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for &b in &buf[..n] {
                    if let Some(frame) = dec.push_byte(b)
                        && frame.kind == KIND_PING
                    {
                        let _ = conn.write_all(b"I (5) log: noisy\r\n");
                        let _ = conn.write_all(&[0xB7, 0xC4, 0x01, 0x02]);
                        let pong = encode_frame(KIND_PONG, 0, 0, &frame.payload).unwrap();
                        let _ = conn.write_all(&pong);
                        return;
                    }
                }
            }
        }
    });

    let probe_ok = call(
        &core,
        "esp.ui_tunnel_probe",
        json!({
            "id": "sim-ready",
            "unix_socket": ok_sock,
            "timeout_ms": 500,
        }),
    )
    .await
    .unwrap();
    assert_eq!(probe_ok["ok"], true);
    assert_eq!(probe_ok["responsive"], true);
    assert!(probe_ok["rtt_ms"].is_number());
    ok_thread.join().unwrap();

    let topic_probed = wait_for_topic(&core, esp::TOPIC, |v| {
        v["ui_probes"]["sim-ready"]["responsive"] == true
    })
    .await;
    assert!(topic_probed["ui_probes"]["sim-ready"]["rtt_ms"].is_number());

    // 4. Silent Unix socket probe -> responsive=false, rtt_ms=null (clean timeout).
    let silent_stop = Arc::new(AtomicBool::new(false));
    let silent_stop_bg = Arc::clone(&silent_stop);
    let silent_thread = std::thread::spawn(move || {
        let (_conn, _) = silent_listener.accept().unwrap();
        while !silent_stop_bg.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let probe_silent = call(
        &core,
        "esp.ui_tunnel_probe",
        json!({
            "id": "sim-silent",
            "unix_socket": silent_sock,
            "timeout_ms": 100,
        }),
    )
    .await
    .unwrap();
    assert_eq!(probe_silent["ok"], true);
    assert_eq!(probe_silent["responsive"], false);
    assert!(probe_silent["rtt_ms"].is_null());
    silent_stop.store(true, Ordering::Relaxed);
    silent_thread.join().unwrap();

    // 5. Direct on-device HTTP targets: allow RFC 1918 / link-local / loopback, refuse external/https/hostnames.
    for bad in [
        "http://8.8.8.8/",
        "http://example.com/",
        "https://10.42.0.2/",
        "javascript:alert(1)",
        "http://user:pass@10.42.0.2/",
        "http://10.42.0.2/../secret",
    ] {
        assert!(
            call(&core, "esp.ui_target_add", json!({ "url": bad }))
                .await
                .is_err(),
            "expected esp.ui_target_add refusal for {bad}"
        );
    }

    let added_ncm = call(
        &core,
        "esp.ui_target_add",
        json!({ "url": "10.42.0.2", "label": "USB-NCM Board" }),
    )
    .await
    .unwrap();
    assert_eq!(added_ncm["ok"], true);
    assert_eq!(added_ncm["target"]["url"], "http://10.42.0.2/");
    let ncm_id = added_ncm["target"]["id"].as_str().unwrap().to_owned();

    let added_lan = call(
        &core,
        "esp.ui_target_add",
        json!({ "url": "http://192.168.1.42:8080/" }),
    )
    .await
    .unwrap();
    assert_eq!(added_lan["target"]["url"], "http://192.168.1.42:8080/");

    let listed = call(&core, "esp.ui_target_list", json!({})).await.unwrap();
    assert_eq!(listed["targets"].as_array().unwrap().len(), 2);

    let _topic_targets = wait_for_topic(&core, esp::TOPIC, |v| {
        v["ui_targets"].as_array().is_some_and(|arr| arr.len() == 2)
    })
    .await;

    let removed = call(&core, "esp.ui_target_remove", json!({ "id": ncm_id }))
        .await
        .unwrap();
    assert_eq!(removed["ok"], true);
    assert_eq!(removed["removed"], true);

    let listed_after = call(&core, "esp.ui_target_list", json!({})).await.unwrap();
    assert_eq!(listed_after["targets"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn esp_ui_net_discover_and_probe_all_idle_enforce_safety() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use atlas_espressif::UsbFilter;

    let dir = tempfile::tempdir().unwrap();
    let active_watchers = Arc::new(AtomicUsize::new(0));
    let watch_opens = Arc::new(AtomicUsize::new(0));

    // Two allowed 303a ports (one will be watched/busy, one idle with nonexistent tty path so
    // probe_all records responsive=false safely) + one disallowed 1a86:55d2 port.
    let idle_missing = dir.path().join("no-such-tty");
    let parts = Parts {
        esp: Some(EspBackend {
            ports: Arc::new(FakePorts(vec![
                SerialPortInfo {
                    path: PathBuf::from("/dev/ttyACM2"),
                    vid: ESPRESSIF_VID,
                    pid: 0x1001,
                    serial: Some("AA:BB:CC:22:33:44".into()),
                    product: Some("USB JTAG/serial debug unit".into()),
                    usb_port: Some("1-1".into()),
                },
                SerialPortInfo {
                    path: idle_missing,
                    vid: ESPRESSIF_VID,
                    pid: 0x1001,
                    serial: Some("AA:BB:CC:55:66:77".into()),
                    product: Some("USB JTAG/serial debug unit".into()),
                    usb_port: Some("1-2".into()),
                },
                SerialPortInfo {
                    path: PathBuf::from("/dev/ttyACM0"),
                    vid: 0x1a86,
                    pid: 0x55d2,
                    serial: Some("5B7C000001".into()),
                    product: Some("USB Dual_Serial".into()),
                    usb_port: Some("1-3.2".into()),
                },
            ])),
            runner: Arc::new(FakeRunner(Ok("espflash 4.7.0".into()))),
            opener: Arc::new(TrackedOpener {
                active: Arc::clone(&active_watchers),
                opens: Arc::clone(&watch_opens),
                payload: b"boot ok\n".to_vec(),
            }),
            filter: UsbFilter::espressif_only(),
        }),
        ..Parts::default()
    };
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        parts,
    )
    .await;

    // 1. Refuse public IP and public CIDR fail-closed in esp.ui_net_discover.
    assert!(
        call(
            &core,
            "esp.ui_net_discover",
            json!({ "scan_host_interfaces": false, "ips": ["8.8.8.8"] }),
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_net_discover",
            json!({ "scan_host_interfaces": false, "cidrs": ["1.1.1.0/29"] }),
        )
        .await
        .is_err()
    );

    // 2. Discover a live loopback no_std MCU /v1/health endpoint and verify topic `esp` publication.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        let mut req = [0u8; 512];
        let _ = conn.read(&mut req);
        let body = r#"{"ok":true,"service":"helios-mcu","version":"0.2.2","runtime":"no_std-mcu"}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = conn.write_all(resp.as_bytes());
    });

    let disc = call(
        &core,
        "esp.ui_net_discover",
        json!({
            "scan_host_interfaces": false,
            "ips": [format!("http://{addr}/")],
            "timeout_ms": 400,
        }),
    )
    .await
    .unwrap();
    server.join().unwrap();

    assert_eq!(disc["ok"], true);
    assert_eq!(disc["report"]["endpoints"].as_array().unwrap().len(), 1);
    assert_eq!(disc["report"]["endpoints"][0]["service"], "helios-mcu");
    assert_eq!(disc["report"]["endpoints"][0]["runtime"], "no_std-mcu");
    assert_eq!(disc["report"]["endpoints"][0]["is_mcu_runtime"], true);

    let topic_disc = wait_for_topic(&core, esp::TOPIC, |v| {
        v["ui_net_discover"]["endpoints"]
            .as_array()
            .is_some_and(|arr| arr.len() == 1)
    })
    .await;
    assert_eq!(
        topic_disc["ui_net_discover"]["endpoints"][0]["service"],
        "helios-mcu"
    );

    // 3. esp.ui_tunnel_probe_all skips busy watched port cleanly, probes only idle allowlisted
    //    ports, and never touches 1a86:55d2.
    let dev_busy = "espressif:aa:bb:cc:22:33:44";
    call(&core, "esp.watch.start", json!({ "device": dev_busy }))
        .await
        .unwrap();
    let _watching = wait_for_topic(&core, &esp::watch_topic(dev_busy), |v| {
        v["status"] == "watching"
    })
    .await;

    let probe_all = call(
        &core,
        "esp.ui_tunnel_probe_all",
        json!({ "timeout_ms": 80 }),
    )
    .await
    .unwrap();
    assert_eq!(probe_all["ok"], true);
    assert_eq!(probe_all["skipped_busy"], 1);
    assert_eq!(probe_all["probed"], 1);
    assert_eq!(probe_all["results"][0]["id"], "espressif:aa:bb:cc:55:66:77");

    call(&core, "esp.watch.stop", json!({ "device": dev_busy }))
        .await
        .unwrap();
}

#[tokio::test]
async fn esp_ui_fleet_snapshot_polls_attached_targets_and_publishes_ui_metrics() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        for _ in 0..3 {
            let (mut conn, _) = listener.accept().unwrap();
            let mut req = [0u8; 512];
            let n = conn.read(&mut req).unwrap_or(0);
            let head = String::from_utf8_lossy(&req[..n]);
            let body = if head.starts_with("GET /v1/metrics ") {
                r#"{"cpu":0.44,"temperature_c":59.0,"vision":{"fps":36.0,"det_min_us":80,"det_avg_us":6200,"det_p50_us":6000,"det_p90_us":7100,"det_p99_us":8500,"det_max_us":9200}}"#
            } else if head.starts_with("GET /v1/outputs ") {
                r#"[{"pipeline":"p0","port":"detections","value":{"detections":[{"id":1},{"id":2},{"id":3},{"id":4},{"id":5}]}}]"#
            } else {
                r#"{"service":"helios-api","status":"ok","runtime":"no_std"}"#
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = conn.write_all(resp.as_bytes());
        }
    });

    let added = call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "sim-board-1", "url": format!("http://{addr}/"), "label": "Sim Board" }),
    )
    .await
    .unwrap();
    assert_eq!(added["ok"], true);

    let snap = call(&core, "esp.ui_fleet_snapshot", json!({ "timeout_ms": 500 }))
        .await
        .unwrap();
    server.join().unwrap();

    assert_eq!(snap["ok"], true);
    assert_eq!(snap["count"], 1);
    let key = "direct:sim-board-1";
    let m = &snap["metrics"][key];
    assert_eq!(m["ok"], true);
    assert_eq!(m["fps"], 36.0);
    assert_eq!(m["det_avg_us"], 6200);
    assert_eq!(m["det_p50_us"], 6000);
    assert_eq!(m["det_p90_us"], 7100);
    assert_eq!(m["det_p99_us"], 8500);
    assert_eq!(m["det_max_us"], 9200);
    assert_eq!(m["cpu_percent"], 44.0);
    assert_eq!(m["temp_c"], 59.0);
    assert_eq!(m["tags_detected"], 5);
    assert_eq!(m["runtime"], "no_std");
    assert_eq!(m["is_mcu_runtime"], true);
    let raw = serde_json::to_string(&snap).unwrap();
    assert!(
        !raw.contains("det_min_us") && !raw.contains("\"min"),
        "{raw}"
    );

    let topic_snap = wait_for_topic(&core, esp::TOPIC, |v| {
        v["ui_metrics"][key]["fps"] == 36.0 && v["ui_metrics"][key]["tags_detected"] == 5
    })
    .await;
    assert_eq!(topic_snap["ui_metrics"][key]["temp_c"], 59.0);

    // Removing the target prunes its cached metrics cleanly.
    call(
        &core,
        "esp.ui_target_remove",
        json!({ "id": "sim-board-1" }),
    )
    .await
    .unwrap();
    let _topic_pruned = wait_for_topic(&core, esp::TOPIC, |v| v["ui_metrics"][key].is_null()).await;
}

#[tokio::test]
async fn esp_surfaces_http_health_faults_and_serial_watch_fault_lines() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use atlas_espressif::UsbFilter;

    let dir = tempfile::tempdir().unwrap();
    let active_watchers = Arc::new(AtomicUsize::new(0));
    let watch_opens = Arc::new(AtomicUsize::new(0));
    let parts = Parts {
        esp: Some(EspBackend {
            ports: Arc::new(FakePorts(vec![SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM2"),
                vid: ESPRESSIF_VID,
                pid: 0x1001,
                serial: Some("AA:BB:CC:99:88:77".into()),
                product: Some("USB JTAG/serial debug unit".into()),
                usb_port: Some("1-1".into()),
            }])),
            runner: Arc::new(FakeRunner(Ok("espflash 4.7.0".into()))),
            opener: Arc::new(TrackedOpener {
                active: Arc::clone(&active_watchers),
                opens: Arc::clone(&watch_opens),
                payload: b"I (10) boot: ok\nFAULT: blank_frame luma_avg=0\n".to_vec(),
            }),
            filter: UsbFilter::espressif_only(),
        }),
        ..Parts::default()
    };
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        parts,
    )
    .await;

    // 1. Degraded `/v1/health` with `fault` + `fault_detail` surfaces through `esp.ui_fleet_snapshot`
    //    and topic `esp`.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        for _ in 0..3 {
            let (mut conn, _) = listener.accept().unwrap();
            let mut req = [0u8; 512];
            let n = conn.read(&mut req).unwrap_or(0);
            let head = String::from_utf8_lossy(&req[..n]);
            let body = if head.starts_with("GET /v1/metrics ") {
                r#"{"cpu":0.22,"temperature_c":54.0,"vision":{"fps":0.0,"det_avg_us":0,"det_p50_us":0,"det_p90_us":0,"det_p99_us":0,"det_max_us":0}}"#
            } else if head.starts_with("GET /v1/outputs ") {
                r#"[{"pipeline":"p0","port":"detections","value":{"detections":[]}}]"#
            } else {
                r#"{"service":"helios-api","status":"degraded","version":"0.2.0","runtime":"no_std","fault":"csi_timeout","fault_detail":"csi=250ms isp_int=0x10000006"}"#
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = conn.write_all(resp.as_bytes());
        }
    });

    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "fault-board", "url": format!("http://{addr}/") }),
    )
    .await
    .unwrap();
    let snap = call(&core, "esp.ui_fleet_snapshot", json!({ "timeout_ms": 500 }))
        .await
        .unwrap();
    server.join().unwrap();

    let m = &snap["metrics"]["direct:fault-board"];
    assert_eq!(m["ok"], true);
    assert_eq!(m["health_status"], "degraded");
    assert_eq!(m["fault"], "csi_timeout");
    assert_eq!(m["fault_detail"], "csi=250ms isp_int=0x10000006");

    let _topic_fault = wait_for_topic(&core, esp::TOPIC, |v| {
        v["ui_metrics"]["direct:fault-board"]["fault"] == "csi_timeout"
    })
    .await;

    // 2. Serial watch parses `FAULT: blank_frame luma_avg=0` into both `esp-watch:<dev>` and `esp`.
    let dev_key = "espressif:aa:bb:cc:99:88:77";
    call(&core, "esp.watch.start", json!({ "device": dev_key }))
        .await
        .unwrap();
    let watch_snap = wait_for_topic(&core, &esp::watch_topic(dev_key), |v| {
        v["fault_count"] == 1 && v["latest_fault"]["code"] == "blank_frame"
    })
    .await;
    assert_eq!(watch_snap["latest_fault"]["detail"], "luma_avg=0");

    let esp_watch_fault = wait_for_topic(&core, esp::TOPIC, |v| {
        v["devices"][dev_key]["watch"]["fault_count"] == 1
            && v["devices"][dev_key]["watch"]["latest_fault"]["code"] == "blank_frame"
    })
    .await;
    assert_eq!(
        esp_watch_fault["devices"][dev_key]["watch"]["latest_fault"]["detail"],
        "luma_avg=0"
    );

    call(&core, "esp.watch.stop", json!({ "device": dev_key }))
        .await
        .unwrap();
}

#[tokio::test]
async fn esp_ui_fleet_report_combines_http_metrics_faults_and_serial_watch_faults_omitting_min() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use atlas_espressif::{FLEET_UI_REPORT_FORMAT, UsbFilter};

    let dir = tempfile::tempdir().unwrap();
    let active_watchers = Arc::new(AtomicUsize::new(0));
    let watch_opens = Arc::new(AtomicUsize::new(0));
    let parts = Parts {
        esp: Some(EspBackend {
            ports: Arc::new(FakePorts(vec![SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM2"),
                vid: ESPRESSIF_VID,
                pid: 0x1001,
                serial: Some("AA:BB:CC:DE:AD:01".into()),
                product: Some("USB JTAG/serial debug unit".into()),
                usb_port: Some("1-1".into()),
            }])),
            runner: Arc::new(FakeRunner(Ok("espflash 4.7.0".into()))),
            opener: Arc::new(TrackedOpener {
                active: Arc::clone(&active_watchers),
                opens: Arc::clone(&watch_opens),
                payload: b"I (1) boot: ok\nFAULT: blank_frame luma_avg=0\n".to_vec(),
            }),
            filter: UsbFilter::espressif_only(),
        }),
        ..Parts::default()
    };
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        parts,
    )
    .await;

    // 1. Refuse `..` traversal in out_file fail-closed.
    assert!(
        call(
            &core,
            "esp.ui_fleet_report",
            json!({ "refresh": false, "out_file": "../escape.md" }),
        )
        .await
        .is_err()
    );

    // 2. Attach 1 healthy HTTP board + 1 degraded HTTP board + 1 serial-fault watched board.
    let ok_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ok_addr = ok_listener.local_addr().unwrap();
    let ok_server = std::thread::spawn(move || {
        for _ in 0..3 {
            let (mut conn, _) = ok_listener.accept().unwrap();
            let mut req = [0u8; 512];
            let n = conn.read(&mut req).unwrap_or(0);
            let head = String::from_utf8_lossy(&req[..n]);
            let body = if head.starts_with("GET /v1/metrics ") {
                r#"{"cpu":0.35,"temperature_c":58.0,"vision":{"fps":36.0,"det_min_us":50,"det_avg_us":6200,"det_p50_us":6000,"det_p90_us":7100,"det_p99_us":8400,"det_max_us":9000}}"#
            } else if head.starts_with("GET /v1/outputs ") {
                r#"[{"pipeline":"p0","port":"detections","value":{"detections":[{"id":1},{"id":2}]}}]"#
            } else {
                r#"{"service":"helios-api","status":"ok","runtime":"no_std"}"#
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = conn.write_all(resp.as_bytes());
        }
    });

    let fault_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let fault_addr = fault_listener.local_addr().unwrap();
    let fault_server = std::thread::spawn(move || {
        for _ in 0..3 {
            let (mut conn, _) = fault_listener.accept().unwrap();
            let mut req = [0u8; 512];
            let n = conn.read(&mut req).unwrap_or(0);
            let head = String::from_utf8_lossy(&req[..n]);
            let body = if head.starts_with("GET /v1/metrics ") {
                r#"{"cpu":0.20,"temperature_c":52.0,"vision":{"fps":0.0,"det_avg_us":0,"det_p50_us":0,"det_p90_us":0,"det_p99_us":0,"det_max_us":0}}"#
            } else if head.starts_with("GET /v1/outputs ") {
                r#"[{"pipeline":"p0","port":"detections","value":{"detections":[]}}]"#
            } else {
                r#"{"service":"helios-api","status":"degraded","runtime":"no_std","fault":"csi_timeout","fault_detail":"csi=250ms isp_int=0x10000006"}"#
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = conn.write_all(resp.as_bytes());
        }
    });

    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "ok-1", "url": format!("http://{ok_addr}/"), "label": "Healthy Board" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "fault-2", "url": format!("http://{fault_addr}/"), "label": "Fault Board" }),
    )
    .await
    .unwrap();

    let dev_key = "espressif:aa:bb:cc:de:ad:01";
    call(&core, "esp.watch.start", json!({ "device": dev_key }))
        .await
        .unwrap();
    let _watch_ready =
        wait_for_topic(&core, &esp::watch_topic(dev_key), |v| v["fault_count"] == 1).await;

    let out_md = dir.path().join("fleet-report.md");
    let res = call(
        &core,
        "esp.ui_fleet_report",
        json!({ "timeout_ms": 500, "refresh": true, "out_file": out_md }),
    )
    .await
    .unwrap();
    ok_server.join().unwrap();
    fault_server.join().unwrap();

    assert_eq!(res["ok"], true);
    assert_eq!(res["report"]["format"], FLEET_UI_REPORT_FORMAT);
    assert_eq!(res["report"]["board_count"], 3);
    assert_eq!(res["report"]["healthy_count"], 1);
    assert_eq!(res["report"]["faulted_count"], 2);
    assert_eq!(res["report"]["pass"], false);

    let raw_json = serde_json::to_string(&res).unwrap();
    assert!(!raw_json.contains("det_min_us") && !raw_json.contains("\"min"));
    let md = std::fs::read_to_string(&out_md).unwrap();
    assert!(md.contains("Healthy Board"));
    assert!(md.contains("FAULT: csi_timeout"));
    assert!(md.contains("FAULT: blank_frame"));
    assert!(!md.contains("| MIN |"));

    call(&core, "esp.watch.stop", json!({ "device": dev_key }))
        .await
        .unwrap();
}

#[tokio::test]
async fn esp_ui_fleet_control_broadcasts_to_all_attached_boards_and_supports_single_target() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Refuse empty control payload or empty fleet fail-closed.
    assert!(
        call(&core, "esp.ui_fleet_control", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(&core, "esp.ui_fleet_control", json!({ "ae": false }))
            .await
            .is_err()
    );

    let spawn_board = |expected_reqs: usize| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_bg = Arc::clone(&seen);
        let handle = std::thread::spawn(move || {
            let read_full_http = |conn: &mut std::net::TcpStream| -> String {
                let _ = conn.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                let mut raw = Vec::new();
                let mut chunk = [0u8; 1024];
                loop {
                    if let Some(sep) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = std::str::from_utf8(&raw[..sep]).unwrap_or("");
                        let expected_body = head
                            .lines()
                            .skip(1)
                            .find_map(|line| {
                                let (k, v) = line.split_once(':')?;
                                k.trim()
                                    .eq_ignore_ascii_case("content-length")
                                    .then(|| v.trim().parse::<usize>().ok())
                                    .flatten()
                            })
                            .unwrap_or(0);
                        if raw.len() >= sep + 4 + expected_body {
                            break;
                        }
                    }
                    match conn.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => raw.extend_from_slice(&chunk[..n]),
                    }
                }
                String::from_utf8_lossy(&raw).into_owned()
            };
            for _ in 0..expected_reqs {
                let (mut conn, _) = listener.accept().unwrap();
                let text = read_full_http(&mut conn);
                seen_bg.lock().unwrap().push(text.clone());
                let body = if text.starts_with("GET /v1/cameras ") {
                    r#"[{"id":"cam0"}]"#
                } else if text.starts_with("GET /v1/pipelines ") {
                    r#"[{"id":"pipe0"}]"#
                } else {
                    r#"{"ok":true}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });
        (addr, seen, handle)
    };

    // Board A receives 1 broadcast (4 reqs) + 1 single-target pipeline patch (2 reqs) = 6 reqs.
    // Board B receives 1 broadcast (4 reqs).
    let (addr_a, seen_a, srv_a) = spawn_board(6);
    let (addr_b, seen_b, srv_b) = spawn_board(4);

    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b1", "url": format!("http://{addr_a}/"), "label": "Board 1" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b2", "url": format!("http://{addr_b}/"), "label": "Board 2" }),
    )
    .await
    .unwrap();

    // 2. Broadcast to ALL attached boards concurrently.
    let all_res = call(
        &core,
        "esp.ui_fleet_control",
        json!({
            "ae": false,
            "exposure_us": 4000,
            "gain": 3.5,
            "dictionary": "apriltag_36h11",
            "tag_size_mm": 165,
            "enabled": true,
            "timeout_ms": 500,
        }),
    )
    .await
    .unwrap();
    assert_eq!(all_res["ok"], true);
    assert_eq!(all_res["total"], 2);
    assert_eq!(all_res["succeeded"], 2);
    assert_eq!(all_res["failed"], 0);

    // 3. Single-target patch targeting only `direct:b1` (and unknown key is refused).
    assert!(
        call(
            &core,
            "esp.ui_fleet_control",
            json!({ "target_keys": ["direct:missing"], "enabled": false }),
        )
        .await
        .is_err()
    );
    let one_res = call(
        &core,
        "esp.ui_fleet_control",
        json!({
            "target_keys": ["direct:b1"],
            "enabled": false,
            "timeout_ms": 500,
        }),
    )
    .await
    .unwrap();
    srv_a.join().unwrap();
    srv_b.join().unwrap();

    assert_eq!(one_res["ok"], true);
    assert_eq!(one_res["total"], 1);
    assert_eq!(one_res["succeeded"], 1);

    let log_a = seen_a.lock().unwrap().join("\n");
    let log_b = seen_b.lock().unwrap().join("\n");
    assert!(log_a.contains("\"exposure_time_us\":4000"));
    assert!(log_a.contains("\"enabled\":false"));
    assert!(log_b.contains("\"exposure_time_us\":4000"));
    assert!(!log_b.contains("\"enabled\":false"));
}

#[tokio::test]
async fn esp_ui_fleet_calibration_pushes_to_all_or_single_and_refuses_invalid() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on invalid intrinsics or empty fleet.
    assert!(
        call(
            &core,
            "esp.ui_fleet_calibration",
            json!({ "width": 640, "height": 480, "fx": 0.0, "fy": 550.0, "cx": 320.0, "cy": 240.0 }),
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_fleet_calibration",
            json!({ "width": 8, "height": 480, "fx": 550.0, "fy": 550.0, "cx": 320.0, "cy": 240.0 }),
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_fleet_calibration",
            json!({ "width": 640, "height": 480, "fx": 550.0, "fy": 550.0, "cx": 320.0, "cy": 240.0 }),
        )
        .await
        .is_err()
    );

    let spawn_board = |expected_reqs: usize| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_bg = Arc::clone(&seen);
        let handle = std::thread::spawn(move || {
            let read_full_http = |conn: &mut std::net::TcpStream| -> String {
                let _ = conn.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                let mut raw = Vec::new();
                let mut chunk = [0u8; 1024];
                loop {
                    if let Some(sep) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = std::str::from_utf8(&raw[..sep]).unwrap_or("");
                        let expected_body = head
                            .lines()
                            .skip(1)
                            .find_map(|line| {
                                let (k, v) = line.split_once(':')?;
                                k.trim()
                                    .eq_ignore_ascii_case("content-length")
                                    .then(|| v.trim().parse::<usize>().ok())
                                    .flatten()
                            })
                            .unwrap_or(0);
                        if raw.len() >= sep + 4 + expected_body {
                            break;
                        }
                    }
                    match conn.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => raw.extend_from_slice(&chunk[..n]),
                    }
                }
                String::from_utf8_lossy(&raw).into_owned()
            };
            for _ in 0..expected_reqs {
                let (mut conn, _) = listener.accept().unwrap();
                let text = read_full_http(&mut conn);
                seen_bg.lock().unwrap().push(text.clone());
                let body = if text.starts_with("GET /v1/cameras ") {
                    r#"[{"id":"cam0"}]"#
                } else {
                    r#"{"calibrations":[{"width":640,"height":480,"fx":552.5,"fy":551.0,"cx":321.5,"cy":239.5}]}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });
        (addr, seen, handle)
    };

    // Board A receives broadcast (2 reqs) + single-target push (2 reqs) = 4 reqs.
    // Board B receives broadcast (2 reqs).
    let (addr_a, seen_a, srv_a) = spawn_board(4);
    let (addr_b, seen_b, srv_b) = spawn_board(2);

    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b1", "url": format!("http://{addr_a}/"), "label": "Board 1" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b2", "url": format!("http://{addr_b}/"), "label": "Board 2" }),
    )
    .await
    .unwrap();

    // 2. Broadcast calibration to all attached boards concurrently.
    let all_res = call(
        &core,
        "esp.ui_fleet_calibration",
        json!({
            "width": 640,
            "height": 480,
            "fx": 552.5,
            "fy": 551.0,
            "cx": 321.5,
            "cy": 239.5,
            "timeout_ms": 500,
        }),
    )
    .await
    .unwrap();
    assert_eq!(all_res["ok"], true);
    assert_eq!(all_res["total"], 2);
    assert_eq!(all_res["succeeded"], 2);
    assert_eq!(all_res["failed"], 0);

    // 3. Unknown target key refused; single-target push hits only `direct:b1`.
    assert!(
        call(
            &core,
            "esp.ui_fleet_calibration",
            json!({
                "target_keys": ["direct:missing"],
                "width": 800,
                "height": 600,
                "fx": 610.0,
                "fy": 610.0,
                "cx": 400.0,
                "cy": 300.0,
            }),
        )
        .await
        .is_err()
    );
    let one_res = call(
        &core,
        "esp.ui_fleet_calibration",
        json!({
            "target_keys": ["direct:b1"],
            "width": 800,
            "height": 600,
            "fx": 610.0,
            "fy": 610.0,
            "cx": 400.0,
            "cy": 300.0,
            "timeout_ms": 500,
        }),
    )
    .await
    .unwrap();
    srv_a.join().unwrap();
    srv_b.join().unwrap();

    assert_eq!(one_res["ok"], true);
    assert_eq!(one_res["total"], 1);
    assert_eq!(one_res["succeeded"], 1);

    let log_a = seen_a.lock().unwrap().join("\n");
    let log_b = seen_b.lock().unwrap().join("\n");
    assert!(log_a.contains("PUT /v1/cameras/cam0/calibration"));
    assert!(log_a.contains("\"fx\":552.5"));
    assert!(log_a.contains("\"fx\":610.0"));
    assert!(log_b.contains("\"fx\":552.5"));
    assert!(!log_b.contains("\"fx\":610.0"));
}

#[tokio::test]
async fn esp_ui_fleet_bench_samples_boards_concurrently_and_enforces_max_ceiling() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on invalid config or empty fleet.
    assert!(
        call(&core, "esp.ui_fleet_bench", json!({ "samples": 0 }))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_fleet_bench",
            json!({ "samples": 2, "max_frame_ms": -1.0 })
        )
        .await
        .is_err()
    );
    assert!(
        call(&core, "esp.ui_fleet_bench", json!({ "samples": 2 }))
            .await
            .is_err()
    );

    let spawn_board = |max_us: u64, total_samples: usize| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for _ in 0..(total_samples * 3) {
                let (mut conn, _) = listener.accept().unwrap();
                let mut req = [0u8; 1024];
                let n = conn.read(&mut req).unwrap_or(0);
                let text = String::from_utf8_lossy(&req[..n]);
                let body = if text.starts_with("GET /v1/metrics ") {
                    format!(
                        r#"{{"runtime":"no_std","temperature_c":41.0,"vision":{{"fps":36.0,"det_avg_us":8000,"det_p50_us":8000,"det_p90_us":11000,"det_p99_us":14000,"det_max_us":{max_us}}}}}"#
                    )
                } else if text.starts_with("GET /v1/outputs ") {
                    r#"[{"port":"detections","value":{"detections":[{"id":1},{"id":2}]}}]"#.into()
                } else {
                    r#"{"service":"helios-api","status":"ok","runtime":"no_std"}"#.into()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });
        (addr, handle)
    };

    // Board A (16ms MAX): 3 samples in fleet run + 2 samples in single-target run = 5 samples.
    // Board B (40ms MAX): 3 samples in fleet run (breaches 33.3ms ceiling).
    let (addr_a, srv_a) = spawn_board(16_000, 5);
    let (addr_b, srv_b) = spawn_board(40_000, 3);

    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b1", "url": format!("http://{addr_a}/"), "label": "Board 1" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b2", "url": format!("http://{addr_b}/"), "label": "Board 2" }),
    )
    .await
    .unwrap();

    // 2. Fleet bench across both boards -> Board A passes, Board B fails ceiling.
    let fleet_res = call(
        &core,
        "esp.ui_fleet_bench",
        json!({
            "samples": 3,
            "interval_ms": 0,
            "timeout_ms": 500,
            "max_frame_ms": 33.3,
        }),
    )
    .await
    .unwrap();
    srv_b.join().unwrap();

    assert_eq!(fleet_res["ok"], false);
    assert_eq!(fleet_res["total"], 2);
    assert_eq!(fleet_res["passed"], 1);
    assert_eq!(fleet_res["failed"], 1);
    assert_eq!(fleet_res["results"]["direct:b1"]["passed"], true);
    assert_eq!(fleet_res["results"]["direct:b2"]["passed"], false);

    let raw = serde_json::to_string(&fleet_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));

    // 3. Single-target bench on Board A passes cleanly.
    let one_res = call(
        &core,
        "esp.ui_fleet_bench",
        json!({
            "target_keys": ["direct:b1"],
            "samples": 2,
            "interval_ms": 0,
            "timeout_ms": 500,
            "max_frame_ms": 33.3,
        }),
    )
    .await
    .unwrap();
    srv_a.join().unwrap();

    assert_eq!(one_res["ok"], true);
    assert_eq!(one_res["total"], 1);
    assert_eq!(one_res["passed"], 1);
    assert_eq!(one_res["results"]["direct:b1"]["det_max_ms"], 16.0);
    assert_eq!(one_res["results"]["direct:b1"]["floor_fps"], 62.5);
    assert_eq!(one_res["results"]["direct:b1"]["spike_ratio"], 2.0);
}

#[tokio::test]
async fn esp_ui_fleet_capture_snapshot_returns_data_urls_and_exports_bundles() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty fleet or traversal out_dir.
    assert!(
        call(&core, "esp.ui_fleet_capture_snapshot", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_fleet_capture_snapshot",
            json!({ "out_dir": "../escape" })
        )
        .await
        .is_err()
    );

    let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0x42, 0x43, 0xFF, 0xD9];

    let spawn_board = |multipart: bool, faulted: bool, rounds: usize, jpeg: Vec<u8>| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for _ in 0..(rounds * 7) {
                let (mut conn, _) = listener.accept().unwrap();
                let mut req = [0u8; 1024];
                let n = conn.read(&mut req).unwrap_or(0);
                let text = String::from_utf8_lossy(&req[..n]);
                if text.starts_with("GET /v1/cameras/cam0/preview ") {
                    let mut wire = Vec::new();
                    if multipart {
                        wire.extend_from_slice(
                            b"HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=frame\r\n\r\n",
                        );
                        wire.extend_from_slice(
                            format!(
                                "--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n",
                                jpeg.len()
                            )
                            .as_bytes(),
                        );
                        wire.extend_from_slice(&jpeg);
                        wire.extend_from_slice(b"\r\n");
                    } else {
                        wire.extend_from_slice(
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                jpeg.len()
                            )
                            .as_bytes(),
                        );
                        wire.extend_from_slice(&jpeg);
                    }
                    let _ = conn.write_all(&wire);
                    continue;
                }
                let body = if text.starts_with("GET /v1/cameras ") {
                    r#"[{"id":"cam0"}]"#
                } else if text.starts_with("GET /v1/metrics ") {
                    r#"{"runtime":"no_std","vision":{"fps":36.0,"det_avg_us":8000,"det_p50_us":9000,"det_p90_us":11000,"det_p99_us":13000,"det_max_us":16000}}"#
                } else if text.starts_with("GET /v1/outputs ") {
                    r#"[{"port":"detections","value":{"detections":[{"id":1},{"id":2}]}}]"#
                } else if faulted {
                    r#"{"service":"helios-api","status":"degraded","runtime":"no_std","fault":"csi_timeout","fault_detail":"csi=250ms"}"#
                } else {
                    r#"{"service":"helios-api","status":"ok","runtime":"no_std"}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });
        (addr, handle)
    };

    let (addr_a, srv_a) = spawn_board(true, false, 2, sample_jpeg.clone());
    let (addr_b, srv_b) = spawn_board(false, true, 1, sample_jpeg.clone());

    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b1", "url": format!("http://{addr_a}/"), "label": "Board 1" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b2", "url": format!("http://{addr_b}/"), "label": "Board 2" }),
    )
    .await
    .unwrap();

    let out_dir = dir.path().join("fleet-snaps");
    let fleet_res = call(
        &core,
        "esp.ui_fleet_capture_snapshot",
        json!({
            "timeout_ms": 1000,
            "out_dir": out_dir,
        }),
    )
    .await
    .unwrap();
    srv_b.join().unwrap();

    assert_eq!(fleet_res["ok"], true);
    assert_eq!(fleet_res["total"], 2);
    assert_eq!(fleet_res["succeeded"], 2);
    assert!(
        fleet_res["results"]["direct:b1"]["jpeg_data_url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/jpeg;base64,")
    );
    assert_eq!(fleet_res["results"]["direct:b1"]["tags_detected"], 2);
    assert_eq!(fleet_res["results"]["direct:b1"]["det_max_ms"], 16.0);
    assert_eq!(fleet_res["results"]["direct:b2"]["fault"], "csi_timeout");

    let jpg_a = fleet_res["results"]["direct:b1"]["jpg_path"]
        .as_str()
        .unwrap();
    assert_eq!(std::fs::read(jpg_a).unwrap(), sample_jpeg);
    let raw = serde_json::to_string(&fleet_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));

    // Single-target capture without disk export.
    let one_res = call(
        &core,
        "esp.ui_fleet_capture_snapshot",
        json!({
            "target_keys": ["direct:b1"],
            "timeout_ms": 1000,
        }),
    )
    .await
    .unwrap();
    srv_a.join().unwrap();

    assert_eq!(one_res["ok"], true);
    assert_eq!(one_res["total"], 1);
    assert!(one_res["results"]["direct:b1"]["jpg_path"].is_null());
}

#[tokio::test]
async fn esp_ui_fleet_smoke_checks_boards_concurrently_and_catches_header_truncation() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty fleet or invalid timeout.
    assert!(call(&core, "esp.ui_fleet_smoke", json!({})).await.is_err());
    assert!(
        call(&core, "esp.ui_fleet_smoke", json!({ "timeout_ms": 10 }))
            .await
            .is_err()
    );

    let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0x99, 0xAA, 0xFF, 0xD9];

    let spawn_board = |reject_large_headers: bool, rounds: usize, jpeg: Vec<u8>| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let mut workers = Vec::new();
            for _ in 0..(rounds * 11) {
                let (mut conn, _) = listener.accept().unwrap();
                let jpg = jpeg.clone();
                workers.push(std::thread::spawn(move || {
                    let mut buf = [0u8; 2048];
                    let n = conn.read(&mut buf).unwrap_or(0);
                    if reject_large_headers && n > 200 {
                        let _ = conn.write_all(
                            b"HTTP/1.1 431 Request Header Fields Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                        return;
                    }
                    let text = String::from_utf8_lossy(&buf[..n]);
                    if text.starts_with("GET / ") {
                        let html = "<!doctype html><html><body><div id='app'></div></body></html>";
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            html.len(),
                            html
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    } else if text.starts_with("GET /v1/cameras/cam0/preview ") {
                        let mut wire = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            jpg.len()
                        )
                        .into_bytes();
                        wire.extend_from_slice(&jpg);
                        let _ = conn.write_all(&wire);
                    } else {
                        let body = if text.starts_with("GET /v1/cameras ") {
                            r#"[{"id":"cam0"}]"#
                        } else if text.starts_with("GET /v1/pipelines ") {
                            r#"[{"id":"pipe0","enabled":true}]"#
                        } else if text.starts_with("GET /v1/outputs ") {
                            r#"[]"#
                        } else if text.starts_with("GET /v1/metrics ") {
                            r#"{"runtime":"no_std","vision":{"fps":36.0,"det_max_us":15000}}"#
                        } else {
                            r#"{"service":"helios-api","status":"ok","runtime":"no_std"}"#
                        };
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                }));
            }
            for w in workers {
                w.join().unwrap();
            }
        });
        (addr, handle)
    };

    let (addr_a, srv_a) = spawn_board(false, 2, sample_jpeg.clone());
    let (addr_b, srv_b) = spawn_board(true, 1, sample_jpeg);

    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b1", "url": format!("http://{addr_a}/"), "label": "Board 1" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b2", "url": format!("http://{addr_b}/"), "label": "Board 2" }),
    )
    .await
    .unwrap();

    // 2. Fleet smoke catches Board B header overflow while Board A passes.
    let fleet_res = call(&core, "esp.ui_fleet_smoke", json!({ "timeout_ms": 1500 }))
        .await
        .unwrap();
    srv_b.join().unwrap();

    assert_eq!(fleet_res["ok"], false);
    assert_eq!(fleet_res["total"], 2);
    assert_eq!(fleet_res["passed"], 1);
    assert_eq!(fleet_res["failed"], 1);
    assert_eq!(fleet_res["results"]["direct:b1"]["passed"], true);
    assert_eq!(fleet_res["results"]["direct:b1"]["concurrent_4_ok"], true);
    assert_eq!(fleet_res["results"]["direct:b2"]["passed"], false);

    let raw = serde_json::to_string(&fleet_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));

    // 3. Single-target smoke on Board A passes cleanly.
    let one_res = call(
        &core,
        "esp.ui_fleet_smoke",
        json!({ "target_keys": ["direct:b1"], "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    srv_a.join().unwrap();
    assert_eq!(one_res["ok"], true);
    assert_eq!(one_res["passed"], 1);
}

#[tokio::test]
async fn esp_ui_fleet_watch_tick_tracks_tag_ids_max_breaches_and_faults() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty fleet or invalid max_frame_ms.
    assert!(
        call(&core, "esp.ui_fleet_watch_tick", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_fleet_watch_tick",
            json!({ "max_frame_ms": -5.0 })
        )
        .await
        .is_err()
    );

    let spawn_board = |det_max_us: u64, faulted: bool, rounds: usize| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for _ in 0..(rounds * 3) {
                let (mut conn, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let n = conn.read(&mut buf).unwrap_or(0);
                let text = String::from_utf8_lossy(&buf[..n]);
                let body = if text.starts_with("GET /v1/metrics ") {
                    format!(
                        r#"{{"temperature_c":42.5,"vision":{{"fps":36.0,"det_p50_us":9000,"det_max_us":{det_max_us}}}}}"#
                    )
                } else if text.starts_with("GET /v1/outputs ") {
                    r#"[{"port":"detections","value":{"detections":[{"id":9},{"id":3}]}}]"#.into()
                } else if faulted {
                    r#"{"node_id":"node-b","status":"degraded","fault":"csi_timeout"}"#.into()
                } else {
                    r#"{"node_id":"node-a","status":"ok"}"#.into()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });
        (addr, handle)
    };

    let (addr_a, srv_a) = spawn_board(14_000, false, 2);
    let (addr_b, srv_b) = spawn_board(41_000, true, 1);

    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b1", "url": format!("http://{addr_a}/"), "label": "Board 1" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b2", "url": format!("http://{addr_b}/"), "label": "Board 2" }),
    )
    .await
    .unwrap();

    // 2. Fleet watch tick reports Board A healthy + tag_ids [3, 9], Board B max_breached + faulted.
    let res = call(
        &core,
        "esp.ui_fleet_watch_tick",
        json!({ "timeout_ms": 1000, "max_frame_ms": 33.3 }),
    )
    .await
    .unwrap();
    srv_b.join().unwrap();

    assert_eq!(res["ok"], false);
    assert_eq!(res["total"], 2);
    assert_eq!(res["fault_count"], 1);
    assert_eq!(res["max_breach_count"], 1);
    assert_eq!(res["ticks"]["direct:b1"]["tag_ids"], json!([3, 9]));
    assert_eq!(res["ticks"]["direct:b1"]["max_breached"], false);
    assert_eq!(res["ticks"]["direct:b2"]["max_breached"], true);
    assert_eq!(res["ticks"]["direct:b2"]["fault"], "csi_timeout");

    let raw = serde_json::to_string(&res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));

    // 3. Single-target tick on healthy Board A -> ok: true!
    let one = call(
        &core,
        "esp.ui_fleet_watch_tick",
        json!({ "target_keys": ["direct:b1"], "timeout_ms": 1000, "max_frame_ms": 33.3 }),
    )
    .await
    .unwrap();
    srv_a.join().unwrap();
    assert_eq!(one["ok"], true);
    assert_eq!(one["max_breach_count"], 0);
    assert_eq!(one["fault_count"], 0);
}

#[tokio::test]
async fn esp_ui_fleet_calibration_read_returns_intrinsics_and_hfov() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // Fail-closed on empty fleet or invalid timeout.
    assert!(
        call(&core, "esp.ui_fleet_calibration_read", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_fleet_calibration_read",
            json!({ "timeout_ms": 10 })
        )
        .await
        .is_err()
    );

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = std::thread::spawn(move || {
        for _ in 0..2 {
            let (mut conn, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let n = conn.read(&mut buf).unwrap_or(0);
            let text = String::from_utf8_lossy(&buf[..n]);
            let body = if text.starts_with("GET /v1/cameras ") {
                r#"[{"id":"csi0"}]"#
            } else {
                r#"{"calibrations":[{"width":640,"height":480,"fx":554.3,"fy":554.3,"cx":320.0,"cy":240.0}]}"#
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = conn.write_all(resp.as_bytes());
        }
    });

    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b1", "url": format!("http://{addr}/"), "label": "Board 1" }),
    )
    .await
    .unwrap();

    let res = call(
        &core,
        "esp.ui_fleet_calibration_read",
        json!({ "target_keys": ["direct:b1"], "timeout_ms": 1000 }),
    )
    .await
    .unwrap();
    srv.join().unwrap();

    assert_eq!(res["ok"], true);
    assert_eq!(res["total"], 1);
    assert_eq!(res["succeeded"], 1);
    assert_eq!(res["results"]["direct:b1"]["camera_id"], "csi0");
    assert_eq!(res["results"]["direct:b1"]["width"], 640);
    assert_eq!(res["results"]["direct:b1"]["height"], 480);
    assert_eq!(res["results"]["direct:b1"]["fx"], 554.3);
    let hfov = res["results"]["direct:b1"]["hfov_deg"].as_f64().unwrap();
    assert!((hfov - 60.0).abs() < 0.2, "unexpected hfov={hfov}");

    let raw = serde_json::to_string(&res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));
}

#[tokio::test]
async fn esp_ui_fleet_record_audits_quad_jitter_skew_and_pose_flips_concurrently() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on invalid frames=0 or empty fleet.
    assert!(
        call(&core, "esp.ui_fleet_record", json!({ "frames": 0 }))
            .await
            .is_err()
    );
    assert!(
        call(&core, "esp.ui_fleet_record", json!({ "frames": 3 }))
            .await
            .is_err()
    );

    let stable_frame = r#"[{"port":"detections","value":{"detections":[{"id":4,"corners":[{"x":100.0,"y":100.0},{"x":200.0,"y":100.0},{"x":200.0,"y":200.0},{"x":100.0,"y":200.0}]}]}},{"port":"poses","value":{"poses":[{"id":4,"translation":{"x":0.0,"y":0.0,"z":1.0},"rotation":{"w":1.0,"x":0.0,"y":0.0,"z":0.0}}]}}]"#;
    let drifted_frame = r#"[{"port":"detections","value":{"detections":[{"id":4,"corners":[{"x":100.0,"y":100.0},{"x":200.0,"y":100.0},{"x":225.0,"y":200.0},{"x":75.0,"y":200.0}]}]}},{"port":"poses","value":{"poses":[{"id":4,"translation":{"x":0.0,"y":0.0,"z":1.0},"rotation":{"w":0.6,"x":0.8,"y":0.0,"z":0.0}}]}}]"#;
    let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0x33, 0x44, 0xFF, 0xD9];

    let spawn_board = |alternate_drift: bool,
                       rounds: usize,
                       frames_per_round: usize,
                       jpeg: Vec<u8>| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let mut out_idx = 0usize;
            for _ in 0..(rounds * (2 + frames_per_round)) {
                let (mut conn, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let n = conn.read(&mut buf).unwrap_or(0);
                let text = String::from_utf8_lossy(&buf[..n]);
                if text.starts_with("GET /v1/cameras/cam0/preview ") {
                    let mut wire = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        jpeg.len()
                    )
                    .into_bytes();
                    wire.extend_from_slice(&jpeg);
                    let _ = conn.write_all(&wire);
                    continue;
                }
                let body = if text.starts_with("GET /v1/cameras ") {
                    r#"[{"id":"cam0"}]"#
                } else {
                    let use_drift = alternate_drift && (out_idx % 2 == 1);
                    out_idx += 1;
                    if use_drift {
                        drifted_frame
                    } else {
                        stable_frame
                    }
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });
        (addr, handle)
    };

    let (addr_a, srv_a) = spawn_board(false, 2, 3, sample_jpeg.clone());
    let (addr_b, srv_b) = spawn_board(true, 1, 3, sample_jpeg);

    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b1", "url": format!("http://{addr_a}/"), "label": "Board 1" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b2", "url": format!("http://{addr_b}/"), "label": "Board 2" }),
    )
    .await
    .unwrap();

    // 2. Fleet audit catches Board B drift & flip while Board A passes.
    let res = call(
        &core,
        "esp.ui_fleet_record",
        json!({
            "frames": 3,
            "interval_ms": 0,
            "timeout_ms": 1000,
            "max_skew_pct": 15.0,
            "max_jitter_px": 8.0,
            "max_pose_flips": 0,
        }),
    )
    .await
    .unwrap();
    srv_b.join().unwrap();

    assert_eq!(res["ok"], false);
    assert_eq!(res["total"], 2);
    assert_eq!(res["passed"], 1);
    assert_eq!(res["failed"], 1);
    assert_eq!(res["results"]["direct:b1"]["passed"], true);
    assert_eq!(res["results"]["direct:b2"]["passed"], false);
    assert!(
        res["results"]["direct:b2"]["pose_flip_count"]
            .as_u64()
            .unwrap()
            >= 1
    );

    let raw = serde_json::to_string(&res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));

    // 3. Single-target audit on stable Board A passes and exports bundle files.
    let out_dir = dir.path().join("audit-b1");
    let one = call(
        &core,
        "esp.ui_fleet_record",
        json!({
            "target_keys": ["direct:b1"],
            "frames": 3,
            "interval_ms": 0,
            "timeout_ms": 1000,
            "max_skew_pct": 15.0,
            "max_jitter_px": 8.0,
            "max_pose_flips": 0,
            "out_dir": out_dir,
        }),
    )
    .await
    .unwrap();
    srv_a.join().unwrap();

    assert_eq!(one["ok"], true);
    assert_eq!(one["passed"], 1);
    assert!(out_dir.join("summary.json").is_file());
    assert!(out_dir.join("frame0.jpg").is_file());
}

#[tokio::test]
async fn esp_release_verify_bundle_verifies_valid_seal_and_rejects_tamper() {
    use atlas_espressif::build_release_merkle_seal;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    let bundle_dir = dir.path().join("factory-release");
    std::fs::create_dir_all(bundle_dir.join("firmware")).unwrap();

    let manifest_bytes = br#"{"format":"gaia.flash-manifest","version":1}"#;
    let image_bytes = [0xE9u8, 0x03, 0x00, 0x20, 0x11, 0x22, 0x33, 0x44];
    let report_bytes =
        br#"{"vision":{"fps":38.5,"det_p50_us":8400,"det_p99_us":12900,"det_max_us":14100}}"#;

    let manifest_path = bundle_dir.join("flash-manifest.json");
    let image_path = bundle_dir.join("firmware/mcu-slot.bin");
    let report_path = bundle_dir.join("bench-report.json");
    std::fs::write(&manifest_path, manifest_bytes).unwrap();
    std::fs::write(&image_path, image_bytes).unwrap();
    std::fs::write(&report_path, report_bytes).unwrap();

    let seal = build_release_merkle_seal(
        "2026.1.0-factory",
        "2e3e9e6a",
        &[
            ("flash-manifest.json", manifest_bytes.as_slice()),
            ("firmware/mcu-slot.bin", image_bytes.as_slice()),
            ("bench-report.json", report_bytes.as_slice()),
        ],
    )
    .unwrap();
    let seal_path = bundle_dir.join("release-merkle-seal.json");
    std::fs::write(&seal_path, serde_json::to_string_pretty(&seal).unwrap()).unwrap();

    // 1. Valid bundle verifies cleanly with expected_root and zero min keys.
    let res = call(
        &core,
        "esp.release_verify_bundle",
        json!({
            "seal": seal_path,
            "expected_root": seal.merkle_root_sha256,
        }),
    )
    .await
    .unwrap();
    assert_eq!(res["ok"], true);
    assert_eq!(res["verification"]["verified"], true);
    assert_eq!(res["verification"]["all_proofs_verified"], true);
    assert_eq!(res["verification"]["leaf_count"], 3);
    assert_eq!(
        res["verification"]["merkle_root_sha256"],
        seal.merkle_root_sha256
    );
    let table = res["table"].as_str().unwrap();
    assert!(table.contains("release-verify: PASS"));
    assert!(table.contains("firmware/mcu-slot.bin"));
    let raw = serde_json::to_string(&res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));

    // 2. Wrong expected_root fails closed.
    assert!(
        call(
            &core,
            "esp.release_verify_bundle",
            json!({
                "seal": seal_path,
                "expected_root": "a".repeat(64),
            }),
        )
        .await
        .is_err()
    );

    // 3. Path traversal in seal or bundle_dir fails closed.
    assert!(
        call(
            &core,
            "esp.release_verify_bundle",
            json!({ "seal": "../escape-seal.json" }),
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.release_verify_bundle",
            json!({ "seal": seal_path, "bundle_dir": "../escape-dir" }),
        )
        .await
        .is_err()
    );

    // 4. 1-bit flip in firmware image fails closed.
    let mut tampered = std::fs::read(&image_path).unwrap();
    tampered[2] ^= 0x01;
    std::fs::write(&image_path, &tampered).unwrap();
    assert!(
        call(
            &core,
            "esp.release_verify_bundle",
            json!({
                "seal": seal_path,
                "bundle_dir": bundle_dir,
            }),
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn esp_release_preflight_validates_sealed_artifacts_and_rejects_corrupt_blobs() {
    use atlas_espressif::{
        CameraCalibrationPayload, build_release_merkle_seal, encode_dmbh_boot_health_blob,
        encode_dmca_calibration_blob, encode_gspd_delta_patch,
    };

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    let bundle_dir = dir.path().join("factory-preflight");
    std::fs::create_dir_all(&bundle_dir).unwrap();

    let dmca_bytes = encode_dmca_calibration_blob(&CameraCalibrationPayload {
        width: 640,
        height: 480,
        fx: 554.256,
        fy: 554.256,
        cx: 320.0,
        cy: 240.0,
    })
    .unwrap();
    let dmbh_bytes = encode_dmbh_boot_health_blob(
        0,
        "B",
        "confirmed",
        0,
        3,
        "ota_switch",
        0,
        0xDEAD_BEEF,
        0,
        150,
    )
    .unwrap();
    let mut base_img = vec![0x33u8; 4096 * 2];
    base_img[0] = 0xE9;
    let mut target_img = base_img.clone();
    target_img[4096] = 0x77;
    let gspd_bytes = encode_gspd_delta_patch(&base_img, &target_img, 4096).unwrap();
    let manifest_bytes = br#"{"format":"gaia.flash-manifest","version":1}"#;

    std::fs::write(bundle_dir.join("flash-manifest.json"), manifest_bytes).unwrap();
    std::fs::write(bundle_dir.join("calib.dmca.bin"), dmca_bytes).unwrap();
    std::fs::write(bundle_dir.join("boot.dmbh.bin"), dmbh_bytes).unwrap();
    std::fs::write(bundle_dir.join("ota-delta.gspd"), &gspd_bytes).unwrap();

    let seal = build_release_merkle_seal(
        "2026.1.0-factory",
        "54a95f1f",
        &[
            ("flash-manifest.json", manifest_bytes.as_slice()),
            ("calib.dmca.bin", dmca_bytes.as_slice()),
            ("boot.dmbh.bin", dmbh_bytes.as_slice()),
            ("ota-delta.gspd", gspd_bytes.as_slice()),
        ],
    )
    .unwrap();
    let seal_path = bundle_dir.join("release-merkle-seal.json");
    std::fs::write(&seal_path, serde_json::to_string_pretty(&seal).unwrap()).unwrap();

    // 1. Valid bundle verifies Merkle seal + DMCA + DMBH + GSPD cleanly (zero min).
    let res = call(
        &core,
        "esp.release_preflight",
        json!({
            "seal": seal_path,
            "expected_root": seal.merkle_root_sha256,
        }),
    )
    .await
    .unwrap();
    assert_eq!(res["ok"], true);
    assert_eq!(res["preflight"]["pass"], true);
    assert_eq!(res["preflight"]["seal"]["leaf_count"], 4);
    assert_eq!(res["preflight"]["dmca"]["width"], 640);
    assert_eq!(res["preflight"]["dmca"]["height"], 480);
    assert_eq!(res["preflight"]["dmbh"]["active_slot"], "B");
    assert_eq!(res["preflight"]["dmbh"]["state"], "confirmed");
    assert_eq!(res["preflight"]["gspd"]["total_sectors"], 2);
    assert_eq!(res["preflight"]["gspd"]["modified_sectors"], 1);
    let table = res["table"].as_str().unwrap();
    assert!(table.contains("release-preflight: PASS"));
    assert!(table.contains("| DMCA (`calib.dmca.bin`) | PASS |"));
    assert!(table.contains("| DMBH (`boot.dmbh.bin`) | PASS |"));
    assert!(table.contains("| GSPD (`ota-delta.gspd`) | PASS |"));
    let raw = serde_json::to_string(&res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));

    // 2. Wrong expected_root and path traversal fail closed.
    assert!(
        call(
            &core,
            "esp.release_preflight",
            json!({ "seal": seal_path, "expected_root": "0".repeat(64) }),
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.release_preflight",
            json!({ "seal": "../escape.json" }),
        )
        .await
        .is_err()
    );

    // 3. Even when freshly re-sealed, a corrupted GSPD payload CRC-32C fails closed.
    let bad_dir = dir.path().join("bad-gspd");
    std::fs::create_dir_all(&bad_dir).unwrap();
    let mut bad_gspd = gspd_bytes.clone();
    let tail = bad_gspd.len() - 1;
    bad_gspd[tail] ^= 0x01;
    std::fs::write(bad_dir.join("ota-delta.gspd"), &bad_gspd).unwrap();
    let bad_seal = build_release_merkle_seal(
        "2026.1.0-factory",
        "54a95f1f",
        &[("ota-delta.gspd", bad_gspd.as_slice())],
    )
    .unwrap();
    let bad_seal_path = bad_dir.join("release-merkle-seal.json");
    std::fs::write(
        &bad_seal_path,
        serde_json::to_string_pretty(&bad_seal).unwrap(),
    )
    .unwrap();
    assert!(
        call(
            &core,
            "esp.release_preflight",
            json!({ "seal": bad_seal_path }),
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn esp_ui_doctor_audits_attached_boards_and_reports_per_check_failures() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty fleet or public URL.
    assert!(call(&core, "esp.ui_doctor", json!({})).await.is_err());
    assert!(
        call(
            &core,
            "esp.ui_doctor",
            json!({ "urls": ["http://8.8.8.8/"] }),
        )
        .await
        .is_err()
    );

    let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0x55, 0x66, 0xFF, 0xD9];
    let stable_frame = r#"[{"port":"detections","value":{"detections":[{"id":3,"corners":[{"x":100.0,"y":100.0},{"x":200.0,"y":100.0},{"x":200.0,"y":200.0},{"x":100.0,"y":200.0}]}]}},{"port":"poses","value":{"poses":[{"id":3,"translation":{"x":0.0,"y":0.0,"z":1.0},"rotation":{"w":1.0,"x":0.0,"y":0.0,"z":0.0}}]}}]"#;

    let spawn_board = |missing_calib: bool, jpeg: Vec<u8>| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            let mut workers = Vec::new();
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let jpg = jpeg.clone();
                        workers.push(std::thread::spawn(move || {
                            let _ = conn.set_nonblocking(false);
                            let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                            let mut buf = [0u8; 2048];
                            let n = conn.read(&mut buf).unwrap_or(0);
                            let text = String::from_utf8_lossy(&buf[..n]);
                            if text.starts_with("GET / ") {
                                let html = "<!doctype html><html><body><div id='app'></div></body></html>";
                                let resp = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                    html.len(),
                                    html
                                );
                                let _ = conn.write_all(resp.as_bytes());
                            } else if text.starts_with("GET /v1/cameras/cam0/preview ") {
                                let mut wire = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    jpg.len()
                                )
                                .into_bytes();
                                wire.extend_from_slice(&jpg);
                                let _ = conn.write_all(&wire);
                            } else if text.starts_with("GET /v1/cameras/cam0/calibration ") {
                                if missing_calib {
                                    let _ = conn.write_all(
                                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                                    );
                                } else {
                                    let body = r#"{"width":640,"height":480,"fx":554.3,"fy":554.3,"cx":320.0,"cy":240.0,"k1":-0.05,"k2":0.01}"#;
                                    let resp = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                        body.len(),
                                        body
                                    );
                                    let _ = conn.write_all(resp.as_bytes());
                                }
                            } else {
                                let body = if text.starts_with("GET /v1/cameras ") {
                                    r#"[{"id":"cam0"}]"#
                                } else if text.starts_with("GET /v1/pipelines ") {
                                    r#"[{"id":"pipe0","enabled":true}]"#
                                } else if text.starts_with("GET /v1/outputs ") {
                                    stable_frame
                                } else if text.starts_with("GET /v1/metrics ") {
                                    r#"{"temperature_c":41.0,"runtime":"no_std","vision":{"fps":38.0,"det_avg_us":8900,"det_p50_us":8600,"det_p90_us":11500,"det_p99_us":13200,"det_max_us":14300}}"#
                                } else {
                                    r#"{"service":"helios-api","status":"ok","runtime":"no_std"}"#
                                };
                                let resp = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                    body.len(),
                                    body
                                );
                                let _ = conn.write_all(resp.as_bytes());
                            }
                        }));
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
            for w in workers {
                let _ = w.join();
            }
        });
        (addr, stop, handle)
    };

    let (addr_a, stop_a, srv_a) = spawn_board(false, sample_jpeg.clone());
    let (addr_b, stop_b, srv_b) = spawn_board(true, sample_jpeg);

    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b1", "url": format!("http://{addr_a}/"), "label": "Board 1" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b2", "url": format!("http://{addr_b}/"), "label": "Board 2" }),
    )
    .await
    .unwrap();

    // 2. Fleet doctor catches uncalibrated Board 2 while Board 1 passes (zero min).
    let res = call(
        &core,
        "esp.ui_doctor",
        json!({ "frames": 3, "interval_ms": 0, "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    stop_b.store(true, Ordering::Relaxed);
    srv_b.join().unwrap();

    assert_eq!(res["ok"], false);
    assert_eq!(res["total"], 2);
    assert_eq!(res["passed"], 1);
    assert_eq!(res["failed"], 1);
    assert_eq!(res["results"]["direct:b1"]["passed"], true);
    assert_eq!(res["results"]["direct:b2"]["passed"], false);
    assert!(
        res["results"]["direct:b2"]["failures"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str().unwrap_or("").contains("ui-calib"))
    );
    let raw = serde_json::to_string(&res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));

    // 3. Single-target doctor on healthy Board 1 passes cleanly.
    let ok_res = call(
        &core,
        "esp.ui_doctor",
        json!({
            "target_keys": ["direct:b1"],
            "frames": 3,
            "interval_ms": 0,
            "timeout_ms": 1500,
        }),
    )
    .await
    .unwrap();
    stop_a.store(true, Ordering::Relaxed);
    srv_a.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["passed"], 1);
    let md = ok_res["markdown"].as_str().unwrap();
    assert!(md.contains("| `direct:b1` | PASS | PASS | PASS | PASS |"));
    assert!(!md.contains("| MIN |"));
}

#[tokio::test]
async fn esp_ui_export_gates_writes_gaia_gate_inputs_and_rejects_traversal() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Traversal out_dir and invalid transport fail closed.
    assert!(
        call(
            &core,
            "esp.ui_export_gates",
            json!({ "out_dir": "../escape-gates" }),
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_export_gates",
            json!({
                "out_dir": dir.path().join("bad-tr"),
                "transport": "invalid_bus",
            }),
        )
        .await
        .is_err()
    );

    let real_calib = r#"{"calibrations":[{"width":1280,"height":960,"model":"pinhole","fx":1177.4,"fy":1177.4,"cx":640.0,"cy":480.0,"distortion":{"k1":0.0,"k2":0.0,"k3":0.0,"k4":0.0,"k5":0.0,"k6":0.0,"p1":0.0,"p2":0.0},"source":"mcu-flash","saved_at_ms":0}]}"#;
    let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0x44, 0x55, 0xFF, 0xD9];
    let stable_frame = r#"[{"port":"detections","value":{"detections":[{"id":8,"corners":[{"x":100.0,"y":100.0},{"x":200.0,"y":100.0},{"x":200.0,"y":200.0},{"x":100.0,"y":200.0}]}]}},{"port":"poses","value":{"poses":[{"id":8,"translation":{"x":0.0,"y":0.0,"z":1.0},"rotation":{"w":1.0,"x":0.0,"y":0.0,"z":0.0}}]}}]"#;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    let jpg_bg = sample_jpeg.clone();
    let srv = std::thread::spawn(move || {
        let mut workers = Vec::new();
        while !stop_bg.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut conn, _)) => {
                    let jpg = jpg_bg.clone();
                    workers.push(std::thread::spawn(move || {
                        let _ = conn.set_nonblocking(false);
                        let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buf = [0u8; 2048];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let text = String::from_utf8_lossy(&buf[..n]);
                        if text.starts_with("GET / ") {
                            let html = "<!doctype html><html><body><div id='app'></div></body></html>";
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                html.len(),
                                html
                            );
                            let _ = conn.write_all(resp.as_bytes());
                        } else if text.starts_with("GET /v1/cameras/cam0/preview ") {
                            let mut wire = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                jpg.len()
                            )
                            .into_bytes();
                            wire.extend_from_slice(&jpg);
                            let _ = conn.write_all(&wire);
                        } else {
                            let body = if text.starts_with("GET /v1/cameras/cam0/calibration ") {
                                real_calib
                            } else if text.starts_with("GET /v1/cameras ") {
                                r#"[{"id":"cam0","fps_configured":30,"exposure_us":3600,"analogue_gain":1.25,"ae_enable":true,"anti_flicker_hz":60}]"#
                            } else if text.starts_with("GET /v1/pipelines ") {
                                r#"[{"id":"pipe0","enabled":true}]"#
                            } else if text.starts_with("GET /v1/outputs ") {
                                stable_frame
                            } else if text.starts_with("GET /v1/metrics ") {
                                r#"{"temperature_c":41.0,"runtime":"no_std","vision":{"fps":38.0,"frames_total":100,"det_avg_us":8900,"det_p50_us":8600,"det_p90_us":11500,"det_p99_us":13200,"det_max_us":14300,"loop_avg_us":11500,"loop_p50_us":11000,"loop_p90_us":14200,"loop_p99_us":16400,"loop_max_us":17600,"total_avg_us":11800,"total_p50_us":11200,"total_p90_us":14500,"total_p99_us":16900,"total_max_us":18000},"camera_fault":{"state":"healthy","active_faults":0}}"#
                            } else {
                                r#"{"service":"helios-api","status":"ok","runtime":"no_std"}"#
                            };
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                body.len(),
                                body
                            );
                            let _ = conn.write_all(resp.as_bytes());
                        }
                    }));
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
        for w in workers {
            let _ = w.join();
        }
    });

    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b1", "url": format!("http://{addr}/"), "label": "Board 1" }),
    )
    .await
    .unwrap();

    let out_dir = dir.path().join("sim-gates");
    let res = call(
        &core,
        "esp.ui_export_gates",
        json!({
            "out_dir": out_dir,
            "transport": "usb_ncm",
            "frames": 3,
            "interval_ms": 0,
            "timeout_ms": 1500,
        }),
    )
    .await
    .unwrap();
    stop.store(true, Ordering::Relaxed);
    srv.join().unwrap();

    assert_eq!(res["ok"], true);
    assert_eq!(res["total"], 1);
    assert_eq!(res["passed"], 1);
    assert_eq!(res["transport"], "usb_ncm");
    let raw = serde_json::to_string(&res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    let link_txt = std::fs::read_to_string(out_dir.join("link-health.json")).unwrap();
    let quad_txt = std::fs::read_to_string(out_dir.join("quad-stability.json")).unwrap();
    assert!(!link_txt.contains("\"min") && !link_txt.contains("_min"));
    assert!(!quad_txt.contains("\"min") && !quad_txt.contains("_min"));
    let link_doc: serde_json::Value = serde_json::from_str(&link_txt).unwrap();
    assert_eq!(link_doc["targets"][0]["transport"], "usb_ncm");
    assert_eq!(link_doc["targets"][0]["concurrent_burst_ok"], true);
    let quad_doc: serde_json::Value = serde_json::from_str(&quad_txt).unwrap();
    assert_eq!(quad_doc["targets"][0]["frames_ok"], 3);
    assert_eq!(quad_doc["targets"][0]["pose_flip_count"], 0);

    assert_eq!(res["boards"][0]["telemetry"]["loop_p50_ms"], 11.0);
    assert_eq!(res["boards"][0]["telemetry"]["loop_p99_ms"], 16.4);
    assert_eq!(res["boards"][0]["telemetry"]["loop_max_ms"], 17.6);
    assert_eq!(res["exported_files"].as_array().unwrap().len(), 38);
    let budget_txt = std::fs::read_to_string(out_dir.join("frame-budget.json")).unwrap();
    let optics_txt = std::fs::read_to_string(out_dir.join("optics.json")).unwrap();
    let clock_txt = std::fs::read_to_string(out_dir.join("clock-sync.json")).unwrap();
    let ota_txt = std::fs::read_to_string(out_dir.join("ota-rollout.json")).unwrap();
    let wdt_txt = std::fs::read_to_string(out_dir.join("watchdog.json")).unwrap();
    let thermal_txt = std::fs::read_to_string(out_dir.join("thermal-power.json")).unwrap();
    let nvram_txt = std::fs::read_to_string(out_dir.join("nvram-health.json")).unwrap();
    let alert_txt = std::fs::read_to_string(out_dir.join("alert-gate.json")).unwrap();
    let calib_txt = std::fs::read_to_string(out_dir.join("calib-session.json")).unwrap();
    let power_txt = std::fs::read_to_string(out_dir.join("power-rails.json")).unwrap();
    let fleet_peers_txt = std::fs::read_to_string(out_dir.join("fleet-peers.json")).unwrap();
    let stage_profiler_txt = std::fs::read_to_string(out_dir.join("stage-profiler.json")).unwrap();
    let frame_pacer_txt = std::fs::read_to_string(out_dir.join("frame-pacer.json")).unwrap();
    let memory_headroom_txt =
        std::fs::read_to_string(out_dir.join("memory-headroom.json")).unwrap();
    let exposure_txt = std::fs::read_to_string(out_dir.join("exposure.json")).unwrap();
    let sla_txt = std::fs::read_to_string(out_dir.join("max-latency-sla.json")).unwrap();
    let core_balance_txt = std::fs::read_to_string(out_dir.join("core-balance.json")).unwrap();
    let health_rollup_txt = std::fs::read_to_string(out_dir.join("health-rollup.json")).unwrap();
    let dma_contention_txt = std::fs::read_to_string(out_dir.join("dma-contention.json")).unwrap();
    let work_scheduler_txt = std::fs::read_to_string(out_dir.join("work-scheduler.json")).unwrap();
    let fleet_beacons_txt = std::fs::read_to_string(out_dir.join("fleet-beacons.json")).unwrap();
    let vision_compliance_txt =
        std::fs::read_to_string(out_dir.join("vision-compliance.json")).unwrap();
    let vision_budget_txt = std::fs::read_to_string(out_dir.join("vision-budget.json")).unwrap();
    let camera_integrity_txt =
        std::fs::read_to_string(out_dir.join("camera-integrity.json")).unwrap();
    let relay_link_txt = std::fs::read_to_string(out_dir.join("relay-link.json")).unwrap();
    let display_health_txt = std::fs::read_to_string(out_dir.join("display-health.json")).unwrap();
    let media_receipt_txt = std::fs::read_to_string(out_dir.join("media-receipt.json")).unwrap();
    let node_executive_txt = std::fs::read_to_string(out_dir.join("node-executive.json")).unwrap();
    let fleet_executive_txt =
        std::fs::read_to_string(out_dir.join("fleet-executive.json")).unwrap();
    let ops_health_txt = std::fs::read_to_string(out_dir.join("ops-health.json")).unwrap();
    let reliability_txt = std::fs::read_to_string(out_dir.join("reliability.json")).unwrap();
    let peripherals_health_txt =
        std::fs::read_to_string(out_dir.join("peripherals-health.json")).unwrap();
    let full_node_health_txt =
        std::fs::read_to_string(out_dir.join("full-node-health.json")).unwrap();
    let full_fleet_health_txt =
        std::fs::read_to_string(out_dir.join("full-fleet-health.json")).unwrap();
    let vision_pacing_txt = std::fs::read_to_string(out_dir.join("vision-pacing.json")).unwrap();
    let compute_efficiency_txt =
        std::fs::read_to_string(out_dir.join("compute-efficiency.json")).unwrap();
    assert!(!budget_txt.contains("\"min") && !budget_txt.contains("_min"));
    assert!(!optics_txt.contains("\"min") && !optics_txt.contains("_min"));
    assert!(!clock_txt.contains("\"min") && !clock_txt.contains("_min"));
    assert!(!ota_txt.contains("\"min") && !ota_txt.contains("_min"));
    assert!(!wdt_txt.contains("\"min") && !wdt_txt.contains("_min"));
    assert!(!thermal_txt.contains("\"min") && !thermal_txt.contains("_min"));
    assert!(!nvram_txt.contains("\"min") && !nvram_txt.contains("_min"));
    assert!(!alert_txt.contains("\"min") && !alert_txt.contains("_min"));
    assert!(!calib_txt.contains("\"min") && !calib_txt.contains("_min"));
    assert!(!power_txt.contains("\"min") && !power_txt.contains("_min"));
    assert!(!fleet_peers_txt.contains("\"min") && !fleet_peers_txt.contains("_min"));
    assert!(!stage_profiler_txt.contains("\"min") && !stage_profiler_txt.contains("_min"));
    assert!(!frame_pacer_txt.contains("\"min") && !frame_pacer_txt.contains("_min"));
    assert!(!memory_headroom_txt.contains("\"min") && !memory_headroom_txt.contains("_min"));
    assert!(!exposure_txt.contains("\"min") && !exposure_txt.contains("_min"));
    assert!(!sla_txt.contains("\"min") && !sla_txt.contains("_min"));
    assert!(!core_balance_txt.contains("\"min") && !core_balance_txt.contains("_min"));
    assert!(!health_rollup_txt.contains("\"min") && !health_rollup_txt.contains("_min"));
    assert!(!dma_contention_txt.contains("\"min") && !dma_contention_txt.contains("_min"));
    assert!(!work_scheduler_txt.contains("\"min") && !work_scheduler_txt.contains("_min"));
    assert!(!fleet_beacons_txt.contains("\"min") && !fleet_beacons_txt.contains("_min"));
    assert!(!vision_compliance_txt.contains("\"min") && !vision_compliance_txt.contains("_min"));
    assert!(!vision_budget_txt.contains("\"min") && !vision_budget_txt.contains("_min"));
    assert!(!camera_integrity_txt.contains("\"min") && !camera_integrity_txt.contains("_min"));
    assert!(!relay_link_txt.contains("\"min") && !relay_link_txt.contains("_min"));
    assert!(!display_health_txt.contains("\"min") && !display_health_txt.contains("_min"));
    assert!(!media_receipt_txt.contains("\"min") && !media_receipt_txt.contains("_min"));
    assert!(!node_executive_txt.contains("\"min") && !node_executive_txt.contains("_min"));
    assert!(!fleet_executive_txt.contains("\"min") && !fleet_executive_txt.contains("_min"));
    assert!(!ops_health_txt.contains("\"min") && !ops_health_txt.contains("_min"));
    assert!(!reliability_txt.contains("\"min") && !reliability_txt.contains("_min"));
    assert!(!peripherals_health_txt.contains("\"min") && !peripherals_health_txt.contains("_min"));
    assert!(!full_node_health_txt.contains("\"min") && !full_node_health_txt.contains("_min"));
    assert!(!full_fleet_health_txt.contains("\"min") && !full_fleet_health_txt.contains("_min"));
    assert!(!vision_pacing_txt.contains("\"min") && !vision_pacing_txt.contains("_min"));
    assert!(!compute_efficiency_txt.contains("\"min") && !compute_efficiency_txt.contains("_min"));
    let budget_doc: serde_json::Value = serde_json::from_str(&budget_txt).unwrap();
    assert_eq!(budget_doc["targets"][0]["target_period_us"], 33_333);
    assert_eq!(budget_doc["targets"][0]["frames_total"], 100);
    assert_eq!(budget_doc["targets"][0]["camera_fault_state"], "healthy");
    let optics_doc: serde_json::Value = serde_json::from_str(&optics_txt).unwrap();
    assert_eq!(optics_doc["targets"][0]["exposure_us"], 3600);
    assert_eq!(optics_doc["targets"][0]["gain_q8"], 320);
    assert_eq!(optics_doc["targets"][0]["anti_flicker_hz"], 60);
    let clock_doc: serde_json::Value = serde_json::from_str(&clock_txt).unwrap();
    assert_eq!(clock_doc["targets"][0]["lock_state"], "locked");
    assert!(
        clock_doc["targets"][0]["rtt_us"]["max_us"]
            .as_u64()
            .unwrap()
            >= 1
    );
    let ota_doc: serde_json::Value = serde_json::from_str(&ota_txt).unwrap();
    assert_eq!(ota_doc["targets"][0]["phase"], "commit");
    assert_eq!(ota_doc["targets"][0]["slot_state"], "confirmed");
    assert_eq!(ota_doc["targets"][0]["rollback_reason"], "none");
    assert!(
        res["clock_sync_path"]
            .as_str()
            .unwrap()
            .ends_with("clock-sync.json")
    );
    assert!(
        res["ota_rollout_path"]
            .as_str()
            .unwrap()
            .ends_with("ota-rollout.json")
    );
    assert!(
        res["watchdog_path"]
            .as_str()
            .unwrap()
            .ends_with("watchdog.json")
    );
    let wdt_doc: serde_json::Value = serde_json::from_str(&wdt_txt).unwrap();
    assert_eq!(wdt_doc["targets"][0]["hung_critical_mask"], 0);
    assert_eq!(wdt_doc["targets"][0]["wdt_starvation_events"], 0);
    assert!(
        !wdt_doc["targets"][0]["tasks"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        res["thermal_power_path"]
            .as_str()
            .unwrap()
            .ends_with("thermal-power.json")
    );
    let thermal_doc: serde_json::Value = serde_json::from_str(&thermal_txt).unwrap();
    assert_eq!(thermal_doc["targets"][0]["zone"], "nominal");
    assert_eq!(thermal_doc["targets"][0]["ambient_c_x10"], 250);
    assert_eq!(thermal_doc["targets"][0]["time_in_throttle_ms"], 0);
    assert_eq!(thermal_doc["targets"][0]["critical_entries"], 0);

    assert!(
        res["nvram_health_path"]
            .as_str()
            .unwrap()
            .ends_with("nvram-health.json")
    );
    let nvram_doc: serde_json::Value = serde_json::from_str(&nvram_txt).unwrap();
    assert!(nvram_doc["targets"][0]["slot_capacity"].as_u64().unwrap() >= 1);
    assert!(
        nvram_doc["targets"][0]["valid_records"].as_u64().unwrap()
            <= nvram_doc["targets"][0]["slot_capacity"].as_u64().unwrap()
    );
    assert_eq!(nvram_doc["targets"][0]["corrupt_discarded"], 0);

    assert!(
        res["alert_gate_path"]
            .as_str()
            .unwrap()
            .ends_with("alert-gate.json")
    );
    let alert_doc: serde_json::Value = serde_json::from_str(&alert_txt).unwrap();
    assert_eq!(alert_doc["targets"][0]["highest_severity"], "none");
    assert_eq!(alert_doc["targets"][0]["alert_bitmask"], 0);
    assert_eq!(alert_doc["targets"][0]["fatal_count"], 0);
    assert_eq!(alert_doc["targets"][0]["critical_count"], 0);
    assert_eq!(alert_doc["targets"][0]["healthy_for_production"], true);

    assert!(
        res["calib_session_path"]
            .as_str()
            .unwrap()
            .ends_with("calib-session.json")
    );
    let calib_doc: serde_json::Value = serde_json::from_str(&calib_txt).unwrap();
    let cs0 = &calib_doc["targets"][0];
    let grid_mask = cs0["grid_mask"].as_u64().unwrap();
    assert!(grid_mask <= 0x0000_FFFF_FFFF_FFFFu64);
    assert_eq!(
        cs0["cells_covered"].as_u64().unwrap(),
        u64::from(grid_mask.count_ones())
    );
    assert!(cs0["scale_mask"].as_u64().unwrap() <= 0x7);
    assert!(cs0["tilt_mask"].as_u64().unwrap() <= 0xF);
    assert!(
        cs0["reprojection_rms_mpx"].as_u64().unwrap()
            <= cs0["reprojection_max_mpx"].as_u64().unwrap()
    );
    assert!(cs0["fx_x10"].as_u64().unwrap() > 0);
    assert!(cs0["fy_x10"].as_u64().unwrap() > 0);

    assert!(
        res["power_rails_path"]
            .as_str()
            .unwrap()
            .ends_with("power-rails.json")
    );
    let power_doc: serde_json::Value = serde_json::from_str(&power_txt).unwrap();
    let pr0 = &power_doc["targets"][0];
    assert!(pr0["poe_class_budget_mw"].as_u64().unwrap() >= 1);
    assert_eq!(pr0["faulted_rail_mask"], 0);
    assert_eq!(pr0["brownout_events"], 0);
    let rails = pr0["rails"].as_array().unwrap();
    assert!(!rails.is_empty());
    assert!(rails[0]["nominal_mv"].as_u64().unwrap() >= 1);
    assert!(rails[0]["lowest_mv"].as_u64().unwrap() <= rails[0]["peak_mv"].as_u64().unwrap());
    assert_eq!(rails[0]["health"], "nominal");

    assert!(
        res["fleet_peers_path"]
            .as_str()
            .unwrap()
            .ends_with("fleet-peers.json")
    );
    let fleet_peers_doc: serde_json::Value = serde_json::from_str(&fleet_peers_txt).unwrap();
    let fp0 = &fleet_peers_doc["targets"][0];
    assert_eq!(fp0["label"], "fleet");
    assert_eq!(fp0["online_peers"], 1);
    assert_eq!(fp0["degraded_peers"], 0);
    assert_eq!(fp0["stale_evicted"], 0);
    assert_eq!(fp0["coordinator_id"], 1);
    assert!(fp0["rtt_us"]["p50"].as_u64().unwrap() <= fp0["rtt_us"]["max"].as_u64().unwrap());
    assert!(
        fp0["temp_c_x10"]["p50"].as_i64().unwrap() <= fp0["temp_c_x10"]["max"].as_i64().unwrap()
    );
    let peers = fp0["peers"].as_array().unwrap();
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0]["peer_id"], 1);
    assert_eq!(peers[0]["ipv4"], "127.0.0.1");
    assert_eq!(peers[0]["transport"], "usb_ncm");
    assert_eq!(peers[0]["role"], "coordinator");
    assert_eq!(peers[0]["alert_bitmask"], 0);
    assert_eq!(peers[0]["highest_severity"], "none");
    assert_eq!(peers[0]["stale"], false);

    assert!(
        res["stage_profiler_path"]
            .as_str()
            .unwrap()
            .ends_with("stage-profiler.json")
    );
    let stage_profiler_doc: serde_json::Value = serde_json::from_str(&stage_profiler_txt).unwrap();
    let sp0 = &stage_profiler_doc["targets"][0];
    assert!(sp0["total"]["p50_us"].as_u64().unwrap() <= sp0["total"]["max_us"].as_u64().unwrap());
    assert!(
        sp0["total"]["max_us"].as_u64().unwrap()
            <= sp0["total"]["lifetime_max_us"].as_u64().unwrap()
    );
    assert_eq!(sp0["spike_count"], 0);
    assert_eq!(sp0["worst_frame"]["dominant_stage"], "det");
    assert_eq!(sp0["worst_frame"]["unaccounted_us"], 0);

    assert!(
        res["frame_pacer_path"]
            .as_str()
            .unwrap()
            .ends_with("frame-pacer.json")
    );
    let frame_pacer_doc: serde_json::Value = serde_json::from_str(&frame_pacer_txt).unwrap();
    let pacer0 = &frame_pacer_doc["targets"][0];
    assert!(pacer0["nominal_period_us"].as_u64().unwrap() >= 1);
    let pacer_frames = pacer0["frames"].as_u64().unwrap();
    assert!(pacer_frames >= 1);
    assert_eq!(
        pacer_frames,
        pacer0["on_time_frames"].as_u64().unwrap()
            + pacer0["jitter_frames"].as_u64().unwrap()
            + pacer0["single_slip_frames"].as_u64().unwrap()
            + pacer0["double_slip_frames"].as_u64().unwrap()
            + pacer0["severe_slip_frames"].as_u64().unwrap()
    );
    assert_eq!(pacer0["on_time_permille"], 1000);
    assert_eq!(pacer0["pacing_verdict"], "locked");
    assert_eq!(pacer0["severe_slip_frames"], 0);
    assert_eq!(pacer0["vsync_timeout_count"], 0);
    assert_eq!(pacer0["underrun_count"], 0);
    for key in ["frame_period_us", "capture_wait_us", "display_vsync_us"] {
        let s = &pacer0[key];
        let p50 = s["p50_us"].as_u64().unwrap();
        let p90 = s["p90_us"].as_u64().unwrap();
        let p99 = s["p99_us"].as_u64().unwrap();
        let max = s["max_us"].as_u64().unwrap();
        let lmax = s["lifetime_max_us"].as_u64().unwrap();
        assert!(p50 <= p90 && p90 <= p99 && p99 <= max && max <= lmax);
    }

    assert!(
        res["memory_headroom_path"]
            .as_str()
            .unwrap()
            .ends_with("memory-headroom.json")
    );
    let memory_headroom_doc: serde_json::Value =
        serde_json::from_str(&memory_headroom_txt).unwrap();
    let mh0 = &memory_headroom_doc["targets"][0];
    assert_eq!(mh0["health"], "nominal");
    assert!(mh0["samples"].as_u64().unwrap() >= 1);
    assert_eq!(mh0["oom_events"], 0);
    assert_eq!(mh0["lifetime_oom_events"], 0);
    assert_eq!(mh0["sram"]["present"], true);
    let sram_total = mh0["sram"]["total_bytes"].as_u64().unwrap();
    let sram_used = mh0["sram"]["used_bytes"].as_u64().unwrap();
    let sram_free = mh0["sram"]["free_bytes"].as_u64().unwrap();
    assert!(sram_total > 0);
    assert_eq!(sram_used + sram_free, sram_total);
    assert_eq!(mh0["psram"]["present"], false);
    assert_eq!(mh0["psram"]["total_bytes"], 0);
    assert!(!mh0["stack"]["cores"].as_array().unwrap().is_empty());

    assert!(
        res["exposure_path"]
            .as_str()
            .unwrap()
            .ends_with("exposure.json")
    );
    let exposure_doc: serde_json::Value = serde_json::from_str(&exposure_txt).unwrap();
    let ex0 = &exposure_doc["targets"][0];
    assert_eq!(ex0["health"], "nominal");
    assert_eq!(ex0["driver_fault"], false);
    assert!(ex0["window"]["frames"].as_u64().unwrap() >= 1);
    assert_eq!(ex0["last"]["exposure_us"], 3600);
    assert_eq!(ex0["last"]["gain_q8"], 320);
    assert_eq!(ex0["last"]["frame_budget_us"], 33_333);
    assert_eq!(ex0["window"]["budget_exceeded_frames"], 0);
    assert_eq!(ex0["window"]["fault_frames"], 0);
    for key in ["exposure_us", "gain_q8", "mean_luma"] {
        let s = &ex0[key];
        let avg = s["avg"].as_u64().unwrap();
        let p50 = s["p50"].as_u64().unwrap();
        let p90 = s["p90"].as_u64().unwrap();
        let p99 = s["p99"].as_u64().unwrap();
        let max = s["max"].as_u64().unwrap();
        let lmax = s["lifetime_max"].as_u64().unwrap();
        assert!(avg <= max && p50 <= p90 && p90 <= p99 && p99 <= max && max <= lmax);
    }

    assert!(
        res["max_latency_sla_path"]
            .as_str()
            .unwrap()
            .ends_with("max-latency-sla.json")
    );
    let sla_doc: serde_json::Value = serde_json::from_str(&sla_txt).unwrap();
    let sla0 = &sla_doc["targets"][0];
    assert_eq!(sla0["verdict"], "compliant");
    assert_eq!(sla0["recommended_action"], "none");
    assert_eq!(sla0["loop_max_budget_us"], 40_000);
    assert_eq!(sla0["compliance_permille"], 1000);
    assert_eq!(sla0["lifetime_compliance_permille"], 1000);
    assert!(sla0["frames"].as_u64().unwrap() >= 1);
    assert_eq!(sla0["breach_frames"], 0);
    assert_eq!(sla0["loop_worst_excess_us"], 0);
    assert!(!sla0["stages"].as_array().unwrap().is_empty());

    assert!(
        res["core_balance_path"]
            .as_str()
            .unwrap()
            .ends_with("core-balance.json")
    );
    let core_balance_doc: serde_json::Value = serde_json::from_str(&core_balance_txt).unwrap();
    let cb0 = &core_balance_doc["targets"][0];
    assert_eq!(cb0["health"], "balanced");
    assert!(cb0["window"]["frames"].as_u64().unwrap() >= 1);
    assert!(cb0["parallel_efficiency_permille"].as_u64().unwrap() <= 1000);
    assert!(
        cb0["lifetime_parallel_efficiency_permille"]
            .as_u64()
            .unwrap()
            <= 1000
    );
    assert_eq!(cb0["window"]["saturated_core0_frames"], 0);
    assert_eq!(cb0["window"]["saturated_core1_frames"], 0);
    assert_eq!(cb0["window"]["starved_peer_frames"], 0);
    assert_eq!(cb0["window"]["skewed_frames"], 0);
    for key in ["core0_permille", "core1_permille", "imbalance_permille"] {
        let s = &cb0[key];
        let avg = s["avg"].as_u64().unwrap();
        let p50 = s["p50"].as_u64().unwrap();
        let p90 = s["p90"].as_u64().unwrap();
        let p99 = s["p99"].as_u64().unwrap();
        let max = s["max"].as_u64().unwrap();
        let lmax = s["lifetime_max"].as_u64().unwrap();
        assert!(
            avg <= max && p50 <= p90 && p90 <= p99 && p99 <= max && max <= lmax && lmax <= 1000
        );
    }

    assert!(
        res["health_rollup_path"]
            .as_str()
            .unwrap()
            .ends_with("health-rollup.json")
    );
    let health_rollup_doc: serde_json::Value = serde_json::from_str(&health_rollup_txt).unwrap();
    let hr0 = &health_rollup_doc["targets"][0];
    assert_eq!(hr0["overall"], "ok");
    assert_eq!(hr0["health_score_permille"], 1000);
    assert_eq!(hr0["worst_subsystem"], "");
    assert_eq!(hr0["worst_subsystem_tag"], "");
    let hr_active = hr0["active_count"].as_u64().unwrap();
    let hr_mask = hr0["active_subsystem_mask"].as_u64().unwrap() as u16;
    assert!(hr_active >= 4);
    assert_eq!(u64::from(hr_mask.count_ones()), hr_active);
    assert_eq!(hr0["ok_count"].as_u64().unwrap(), hr_active);
    assert_eq!(hr0["warn_count"], 0);
    assert_eq!(hr0["degraded_count"], 0);
    assert_eq!(hr0["critical_count"], 0);
    assert_eq!(
        hr0["subsystems"].as_array().unwrap().len() as u64,
        hr_active
    );

    assert!(
        res["dma_contention_path"]
            .as_str()
            .unwrap()
            .ends_with("dma-contention.json")
    );
    let dma_doc: serde_json::Value = serde_json::from_str(&dma_contention_txt).unwrap();
    let dma0 = &dma_doc["targets"][0];
    assert!(matches!(
        dma0["health"].as_str(),
        Some("clear" | "contended")
    ));
    let dma_frames = dma0["frames"].as_u64().unwrap();
    assert!(dma_frames >= 1);
    assert!(dma0["bus_budget_kib_per_s"].as_u64().unwrap() >= 1);
    assert_eq!(dma0["underruns"], 0);
    assert_eq!(dma0["timeouts"], 0);
    let dma_channels = dma0["channels"].as_array().unwrap();
    assert!(!dma_channels.is_empty());
    let dom_idx = dma0["dominant_channel_idx"].as_u64().unwrap() as usize;
    assert_eq!(dma0["dominant_channel"], dma_channels[dom_idx]["name"]);
    for (key, cap) in [("stall_us", u64::MAX), ("bus_util_permille", 1000)] {
        let d = &dma0[key];
        assert_eq!(d["samples"].as_u64().unwrap(), dma_frames);
        let avg = d["avg"].as_u64().unwrap();
        let p50 = d["p50"].as_u64().unwrap();
        let p90 = d["p90"].as_u64().unwrap();
        let p99 = d["p99"].as_u64().unwrap();
        let max = d["max"].as_u64().unwrap();
        let lmax = d["lifetime_max"].as_u64().unwrap();
        assert!(avg <= max && p50 <= p90 && p90 <= p99 && p99 <= max && max <= lmax && lmax <= cap);
    }

    assert!(
        res["work_scheduler_path"]
            .as_str()
            .unwrap()
            .ends_with("work-scheduler.json")
    );
    let ws_doc: serde_json::Value = serde_json::from_str(&work_scheduler_txt).unwrap();
    let ws0 = &ws_doc["targets"][0];
    assert!(matches!(
        ws0["health"].as_str(),
        Some("balanced" | "deferred")
    ));
    let ws_frames = ws0["frames_planned"].as_u64().unwrap();
    assert!(ws_frames >= 1);
    assert_eq!(ws0["total_deadline_overrides"], 0);
    let ws_jobs = ws0["jobs"].as_array().unwrap();
    assert!(!ws_jobs.is_empty());
    assert_eq!(ws0["job_count"].as_u64().unwrap(), ws_jobs.len() as u64);
    let hr = &ws0["headroom_us"];
    let hr_samples = hr["samples"].as_u64().unwrap();
    assert!(hr_samples >= 1 && hr_samples <= ws_frames);
    let avg = hr["avg"].as_u64().unwrap();
    let p50 = hr["p50"].as_u64().unwrap();
    let p90 = hr["p90"].as_u64().unwrap();
    let p99 = hr["p99"].as_u64().unwrap();
    let max = hr["max"].as_u64().unwrap();
    let lmax = hr["lifetime_max"].as_u64().unwrap();
    assert!(avg <= max && p50 <= p90 && p90 <= p99 && p99 <= max && max <= lmax);

    assert!(
        res["fleet_beacons_path"]
            .as_str()
            .unwrap()
            .ends_with("fleet-beacons.json")
    );
    let fb_doc: serde_json::Value = serde_json::from_str(&fleet_beacons_txt).unwrap();
    let fb0 = &fb_doc["targets"][0];
    assert!(fb0["online_nodes"].as_u64().unwrap() >= 1);
    assert_eq!(fb0["critical_nodes"], 0);
    assert!(fb0["fleet_health_score_permille"].as_u64().unwrap() <= 1000);
    assert!(matches!(
        fb0["worst_overall"].as_str(),
        Some("ok" | "warn" | "degraded")
    ));
    let fb_nodes = fb0["nodes"].as_array().unwrap();
    assert!(!fb_nodes.is_empty());
    let fb_lm = &fb0["loop_max_us"];
    assert_eq!(
        fb_lm["samples"].as_u64().unwrap(),
        fb0["online_nodes"].as_u64().unwrap()
    );
    assert_eq!(
        fb_lm["max"].as_u64().unwrap(),
        fb0["worst_loop_max_us"].as_u64().unwrap()
    );
    let fb_avg = fb_lm["avg"].as_u64().unwrap();
    let fb_p50 = fb_lm["p50"].as_u64().unwrap();
    let fb_p90 = fb_lm["p90"].as_u64().unwrap();
    let fb_p99 = fb_lm["p99"].as_u64().unwrap();
    let fb_max = fb_lm["max"].as_u64().unwrap();
    assert!(fb_avg <= fb_max && fb_p50 <= fb_p90 && fb_p90 <= fb_p99 && fb_p99 <= fb_max);

    assert!(
        res["vision_compliance_path"]
            .as_str()
            .unwrap()
            .ends_with("vision-compliance.json")
    );
    let vc_doc: serde_json::Value = serde_json::from_str(&vision_compliance_txt).unwrap();
    let vc0 = &vc_doc["targets"][0];
    assert_eq!(vc0["overall"], "pass");
    assert_eq!(vc0["active_check_mask"], 0x3F);
    assert_eq!(vc0["active_check_mask_hex"], "0x3f");
    assert_eq!(vc0["active_count"], 6);
    assert_eq!(vc0["pass_count"], 6);
    assert_eq!(vc0["warn_count"], 0);
    assert_eq!(vc0["fail_count"], 0);
    assert_eq!(vc0["vision_score_permille"], 1000);
    assert_eq!(vc0["worst_check"], "");
    assert_eq!(vc0["checks"].as_array().unwrap().len(), 6);

    assert!(
        res["vision_budget_path"]
            .as_str()
            .unwrap()
            .ends_with("vision-budget.json")
    );
    let vb_doc: serde_json::Value = serde_json::from_str(&vision_budget_txt).unwrap();
    let vb0 = &vb_doc["targets"][0];
    assert!(vb0["target_period_us"].as_u64().unwrap() > 0);
    assert!(vb0["window_samples"].as_u64().unwrap() > 0);
    assert_eq!(
        vb0["total_us"]["samples"].as_u64().unwrap(),
        vb0["window"]["frames"].as_u64().unwrap()
    );
    for st in ["detect", "pose", "overlay", "encode", "comms"] {
        let s = &vb0["stages"][st];
        let avg = s["avg"].as_u64().unwrap();
        let p50 = s["p50"].as_u64().unwrap();
        let p90 = s["p90"].as_u64().unwrap();
        let p99 = s["p99"].as_u64().unwrap();
        let max = s["max"].as_u64().unwrap();
        let lmax = s["lifetime_max"].as_u64().unwrap();
        assert!(avg <= max && p50 <= p90 && p90 <= p99 && p99 <= max && max <= lmax);
    }

    assert!(
        res["camera_integrity_path"]
            .as_str()
            .unwrap()
            .ends_with("camera-integrity.json")
    );
    let ci_doc: serde_json::Value = serde_json::from_str(&camera_integrity_txt).unwrap();
    let ci0 = &ci_doc["targets"][0];
    assert!(ci0["target"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(ci0["verdict"], "clean");
    assert!(ci0["target_period_us"].as_u64().unwrap() > 0);
    assert!(ci0["window_samples"].as_u64().unwrap() > 0);
    assert_eq!(ci0["total_frames"], ci0["window"]["total_frames"]);
    let j = &ci0["jitter_us"];
    let j_avg = j["avg"].as_u64().unwrap();
    let j_p50 = j["p50"].as_u64().unwrap();
    let j_p90 = j["p90"].as_u64().unwrap();
    let j_p99 = j["p99"].as_u64().unwrap();
    let j_max = j["max"].as_u64().unwrap();
    let j_lmax = j["lifetime_max"].as_u64().unwrap();
    assert!(
        j_avg <= j_max && j_p50 <= j_p90 && j_p90 <= j_p99 && j_p99 <= j_max && j_max <= j_lmax
    );

    assert!(
        res["relay_link_path"]
            .as_str()
            .unwrap()
            .ends_with("relay-link.json")
    );
    let rl_doc: serde_json::Value = serde_json::from_str(&relay_link_txt).unwrap();
    let rl0 = &rl_doc["targets"][0];
    assert!(rl0["target"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(rl0["verdict"], "healthy");
    assert!(rl0["window_samples"].as_u64().unwrap() > 0);
    assert!(rl0["stale_timeout_ms"].as_u64().unwrap() > 0);
    assert_eq!(rl0["stale_sinks"], 0);
    let rl_lat = &rl0["latency_us"];
    assert_eq!(rl_lat["samples"], rl0["total_frames"]);
    let r_avg = rl_lat["avg"].as_u64().unwrap();
    let r_p50 = rl_lat["p50"].as_u64().unwrap();
    let r_p90 = rl_lat["p90"].as_u64().unwrap();
    let r_p99 = rl_lat["p99"].as_u64().unwrap();
    let r_max = rl_lat["max"].as_u64().unwrap();
    let r_lmax = rl_lat["lifetime_max"].as_u64().unwrap();
    assert!(
        r_avg <= r_max
            && r_p50 <= r_p90
            && r_p90 <= r_p99
            && r_p99 <= r_max
            && r_max <= r_lmax
            && r_p99 <= 5_000
    );

    assert!(
        res["display_health_path"]
            .as_str()
            .unwrap()
            .ends_with("display-health.json")
    );
    let dh_doc: serde_json::Value = serde_json::from_str(&display_health_txt).unwrap();
    let dh0 = &dh_doc["targets"][0];
    assert!(dh0["label"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(dh0["verdict"], "smooth");
    assert!(dh0["target_period_us"].as_u64().unwrap() >= 1);
    assert!(dh0["fb_pixels"].as_u64().unwrap() >= 1);
    assert!(dh0["window_samples"].as_u64().unwrap() >= 1);
    assert_eq!(dh0["underrun_count"], 0);
    assert_eq!(dh0["vsync_timeout_count"], 0);
    assert!(dh0["refresh_fps_x10"].as_u64().unwrap() >= 450);
    let dh_events = dh0["window"]["events"].as_u64().unwrap();
    for (dist_key, ceiling) in [("vsync_wait_us", 5_000u64), ("redraw_us", 14_000u64)] {
        let d = &dh0[dist_key];
        assert_eq!(d["samples"].as_u64().unwrap(), dh_events);
        let d_avg = d["avg"].as_u64().unwrap();
        let d_p50 = d["p50"].as_u64().unwrap();
        let d_p90 = d["p90"].as_u64().unwrap();
        let d_p99 = d["p99"].as_u64().unwrap();
        let d_max = d["max"].as_u64().unwrap();
        let d_lmax = d["lifetime_max"].as_u64().unwrap();
        assert!(
            d_avg <= d_max
                && d_p50 <= d_p90
                && d_p90 <= d_p99
                && d_p99 <= d_max
                && d_max <= d_lmax
                && d_p99 <= ceiling
        );
    }

    assert!(
        res["media_receipt_path"]
            .as_str()
            .unwrap()
            .ends_with("media-receipt.json")
    );
    let mr_doc: serde_json::Value = serde_json::from_str(&media_receipt_txt).unwrap();
    let mr0 = &mr_doc["targets"][0];
    assert!(mr0["label"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(mr0["overall"], "nominal");
    assert_eq!(mr0["worst_stage"], "none");
    assert_eq!(mr0["active_stage_mask"], 15);
    assert_eq!(mr0["nominal_count"], 4);
    assert_eq!(mr0["degraded_count"], 0);
    assert_eq!(mr0["critical_count"], 0);
    assert_eq!(mr0["media_score_permille"], 1000);
    assert!(mr0["worst_total_max_us"].as_u64().unwrap() <= 20_000);
    assert_eq!(mr0["total_crc_errors"], 0);
    assert_eq!(mr0["total_underruns"], 0);
    for stage in ["vision", "camera", "relay", "display"] {
        assert_eq!(mr0["stages"][stage]["present"], true);
        assert_eq!(mr0["stages"][stage]["verdict"], "nominal");
    }

    assert!(
        res["node_executive_path"]
            .as_str()
            .unwrap()
            .ends_with("node-executive.json")
    );
    let ne_doc: serde_json::Value = serde_json::from_str(&node_executive_txt).unwrap();
    let ne0 = &ne_doc["targets"][0];
    assert!(ne0["label"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(ne0["overall"], "ready");
    assert_eq!(ne0["worst_domain"], "none");
    assert_eq!(ne0["worst_sub"], "none");
    assert_eq!(ne0["active_domain_mask"], 15);
    assert_eq!(ne0["ready_count"], 4);
    assert_eq!(ne0["degraded_count"], 0);
    assert_eq!(ne0["blocked_count"], 0);
    assert_eq!(ne0["executive_score_permille"], 1000);
    assert!(ne0["worst_latency_us"].as_u64().unwrap() <= 20_000);
    assert_eq!(ne0["total_fault_events"], 0);
    for domain in ["vision", "media", "runtime", "platform"] {
        assert_eq!(ne0["domains"][domain]["present"], true);
        assert_eq!(ne0["domains"][domain]["verdict"], "ready");
        assert_eq!(ne0["domains"][domain]["score_permille"], 1000);
    }

    assert!(
        res["fleet_executive_path"]
            .as_str()
            .unwrap()
            .ends_with("fleet-executive.json")
    );
    let fe_doc: serde_json::Value = serde_json::from_str(&fleet_executive_txt).unwrap();
    let fe0 = &fe_doc["targets"][0];
    assert!(fe0["label"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(fe0["verdict"], "ready");
    assert_eq!(fe0["worst_node_id"], "none");
    assert_eq!(fe0["active_nodes"], 1);
    assert_eq!(fe0["ready_nodes"], 1);
    assert_eq!(fe0["degraded_nodes"], 0);
    assert_eq!(fe0["blocked_nodes"], 0);
    assert_eq!(fe0["stale_nodes"], 0);
    assert_eq!(fe0["fleet_score_permille"], 1000);
    assert!(fe0["worst_latency_us"].as_u64().unwrap() <= 20_000);
    assert_eq!(fe0["total_fault_events"], 0);
    let fe_lat = &fe0["latency_us"];
    let fe_avg = fe_lat["avg"].as_u64().unwrap();
    let fe_p50 = fe_lat["p50"].as_u64().unwrap();
    let fe_p90 = fe_lat["p90"].as_u64().unwrap();
    let fe_p99 = fe_lat["p99"].as_u64().unwrap();
    let fe_max = fe_lat["max"].as_u64().unwrap();
    let fe_lmax = fe_lat["lifetime_max"].as_u64().unwrap();
    assert!(
        fe_avg <= fe_max
            && fe_p50 <= fe_p90
            && fe_p90 <= fe_p99
            && fe_p99 <= fe_max
            && fe_max <= fe_lmax
    );
    assert_eq!(fe0["nodes"].as_array().unwrap().len(), 1);

    assert!(
        res["ops_health_path"]
            .as_str()
            .unwrap()
            .ends_with("ops-health.json")
    );
    let oh_doc: serde_json::Value = serde_json::from_str(&ops_health_txt).unwrap();
    let oh0 = &oh_doc["targets"][0];
    assert!(oh0["label"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(oh0["overall"], "ready");
    assert_eq!(oh0["worst_monitor"], "none");
    assert_eq!(oh0["active_monitor_mask"], 15);
    assert_eq!(oh0["ready_count"], 4);
    assert_eq!(oh0["degraded_count"], 0);
    assert_eq!(oh0["critical_count"], 0);
    assert_eq!(oh0["ops_score_permille"], 1000);
    assert_eq!(oh0["max_throttle_level"], 0);
    assert_eq!(oh0["total_brownouts"], 0);
    assert_eq!(oh0["total_net_conflicts"], 0);
    let oh_monitors = oh0["monitors"].as_array().unwrap();
    assert_eq!(oh_monitors.len(), 4);
    for (idx, expected_name) in ["calib", "timesync", "netstack", "pwrtherm"]
        .iter()
        .enumerate()
    {
        assert_eq!(oh_monitors[idx]["name"], *expected_name);
        assert_eq!(oh_monitors[idx]["present"], true);
        assert_eq!(oh_monitors[idx]["verdict"], "ready");
    }

    assert!(
        res["reliability_path"]
            .as_str()
            .unwrap()
            .ends_with("reliability.json")
    );
    let rel_doc: serde_json::Value = serde_json::from_str(&reliability_txt).unwrap();
    let rel0 = &rel_doc["targets"][0];
    assert!(rel0["label"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(rel0["overall"], "healthy");
    assert_eq!(rel0["worst_monitor"], "none");
    assert_eq!(rel0["active_monitor_mask"], 7);
    assert_eq!(rel0["healthy_count"], 3);
    assert_eq!(rel0["degraded_count"], 0);
    assert_eq!(rel0["faulted_count"], 0);
    assert_eq!(rel0["reliability_score_permille"], 1000);
    assert_eq!(rel0["total_rollbacks"], 0);
    assert_eq!(rel0["total_unexpected_resets"], 0);
    let rel_monitors = rel0["monitors"].as_array().unwrap();
    assert_eq!(rel_monitors.len(), 3);
    for (idx, expected_name) in ["storage", "ota", "watchdog"].iter().enumerate() {
        assert_eq!(rel_monitors[idx]["name"], *expected_name);
        assert_eq!(rel_monitors[idx]["present"], true);
        assert_eq!(rel_monitors[idx]["verdict"], "healthy");
    }
    assert_eq!(rel_monitors[0]["detail"], rel0["max_wear_permille"]);

    assert!(
        res["peripherals_health_path"]
            .as_str()
            .unwrap()
            .ends_with("peripherals-health.json")
    );
    let ph_doc: serde_json::Value = serde_json::from_str(&peripherals_health_txt).unwrap();
    let ph0 = &ph_doc["targets"][0];
    assert!(ph0["label"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(ph0["overall"], "nominal");
    assert_eq!(ph0["worst_monitor"], "none");
    assert_eq!(ph0["active_monitor_mask"], 7);
    assert_eq!(ph0["nominal_count"], 3);
    assert_eq!(ph0["degraded_count"], 0);
    assert_eq!(ph0["faulted_count"], 0);
    assert_eq!(ph0["peripherals_score_permille"], 1000);
    assert_eq!(ph0["total_i2c_errors"], 0);
    let ph_monitors = ph0["monitors"].as_array().unwrap();
    assert_eq!(ph_monitors.len(), 3);
    for (idx, expected_name) in ["imu", "touch", "i2c"].iter().enumerate() {
        assert_eq!(ph_monitors[idx]["name"], *expected_name);
        assert_eq!(ph_monitors[idx]["present"], true);
        assert_eq!(ph_monitors[idx]["verdict"], "nominal");
    }
    assert_eq!(ph_monitors[0]["detail"], ph0["motion_blur_risk_permille"]);
    assert_eq!(ph_monitors[1]["detail"], ph0["worst_touch_p99_us"]);

    assert!(
        res["full_node_health_path"]
            .as_str()
            .unwrap()
            .ends_with("full-node-health.json")
    );
    let fn_doc: serde_json::Value = serde_json::from_str(&full_node_health_txt).unwrap();
    let fn0 = &fn_doc["targets"][0];
    assert!(fn0["label"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(fn0["overall"], "nominal");
    assert_eq!(fn0["worst_domain"], "none");
    assert_eq!(fn0["active_domain_mask"], 127);
    assert_eq!(fn0["nominal_count"], 7);
    assert_eq!(fn0["degraded_count"], 0);
    assert_eq!(fn0["faulted_count"], 0);
    assert_eq!(fn0["full_score_permille"], 1000);
    assert_eq!(fn0["total_faults"], 0);
    let fn_domains = fn0["domains"].as_array().unwrap();
    assert_eq!(fn_domains.len(), 7);
    for (idx, expected_name) in [
        "vision",
        "media",
        "runtime",
        "platform",
        "ops",
        "reliability",
        "peripherals",
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(fn_domains[idx]["name"], *expected_name);
        assert_eq!(fn_domains[idx]["present"], true);
        assert_eq!(fn_domains[idx]["verdict"], "nominal");
        assert_eq!(fn_domains[idx]["score_permille"], 1000);
    }

    assert!(
        res["full_fleet_health_path"]
            .as_str()
            .unwrap()
            .ends_with("full-fleet-health.json")
    );
    let ff_doc: serde_json::Value = serde_json::from_str(&full_fleet_health_txt).unwrap();
    let ff0 = &ff_doc["targets"][0];
    assert!(ff0["target"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(ff0["overall"], "nominal");
    assert_eq!(ff0["worst_node_id"], "none");
    assert_eq!(ff0["worst_domain"], "none");
    assert_eq!(ff0["total_nodes"], 1);
    assert_eq!(ff0["nominal_nodes"], 1);
    assert_eq!(ff0["degraded_nodes"], 0);
    assert_eq!(ff0["faulted_nodes"], 0);
    assert_eq!(ff0["stale_nodes"], 0);
    assert_eq!(ff0["fleet_full_score_permille"], 1000);
    assert_eq!(ff0["total_fleet_faults"], 0);
    assert_eq!(ff0["union_active_domain_mask"], 127);
    assert_eq!(ff0["domain_capacity"], 7);

    assert!(
        res["vision_pacing_path"]
            .as_str()
            .unwrap()
            .ends_with("vision-pacing.json")
    );
    let vp_doc: serde_json::Value = serde_json::from_str(&vision_pacing_txt).unwrap();
    let vp0 = &vp_doc["targets"][0];
    assert!(vp0["target"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(vp0["overall"], "locked");
    assert_eq!(vp0["active_mask"], 3);
    assert_eq!(vp0["recommended_action"], "hold");
    assert_eq!(vp0["recommended_vts"], vp0["current_vts"]);
    let vp_period = vp0["current_period_us"].as_u64().unwrap() as i64;
    let vp_loop_p99 = vp0["loop_p99_us"].as_u64().unwrap() as i64;
    let vp_loop_max = vp0["loop_max_us"].as_u64().unwrap() as i64;
    assert_eq!(
        vp0["headroom_us"].as_i64().unwrap(),
        vp_period - vp_loop_p99
    );
    assert!(vp_loop_p99 <= vp_loop_max);
    assert_eq!(vp0["spike_frame_count"], 0);

    assert!(
        res["compute_efficiency_path"]
            .as_str()
            .unwrap()
            .ends_with("compute-efficiency.json")
    );
    let ce_doc: serde_json::Value = serde_json::from_str(&compute_efficiency_txt).unwrap();
    let ce0 = &ce_doc["targets"][0];
    assert!(ce0["target"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(ce0["overall"], "optimal");
    assert_eq!(ce0["active_mask"], 3);
    assert_eq!(ce0["compute_efficiency_score_permille"], 1000);
    assert_eq!(ce0["actual_bus_mode"], "quad");
    assert_eq!(ce0["actual_flash_mhz"], 80);
    assert!(ce0["xip_stall_p99_us"].as_u64().unwrap() <= ce0["xip_stall_max_us"].as_u64().unwrap());
    assert_eq!(ce0["primary_bottleneck_tag"], "none");
}

#[tokio::test]
async fn esp_ui_bench_diff_detects_speedup_regression_and_rejects_traversal() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Path traversal and malformed JSON fail closed.
    assert!(
        call(
            &core,
            "esp.ui_bench_diff",
            json!({ "before": "../escape.json", "after": dir.path().join("a.json") }),
        )
        .await
        .is_err()
    );
    let bad_json = dir.path().join("malformed.json");
    std::fs::write(&bad_json, b"{not valid json").unwrap();
    assert!(
        call(
            &core,
            "esp.ui_bench_diff",
            json!({ "before": bad_json, "after": bad_json }),
        )
        .await
        .is_err()
    );

    let make_doc = |fps: f64, det_max_ms: f64, flips: usize| {
        json!({
            "ok": true,
            "format": "atlas.esp-ui-doctor",
            "version": 1,
            "boards": [{
                "format": "atlas.esp-ui-doctor",
                "version": 1,
                "url": "http://127.0.0.1:5810/",
                "passed": true,
                "checks": [
                    { "name": "ui-smoke", "passed": true, "summary": "ok" },
                    { "name": "ui-calib", "passed": true, "summary": "ok" },
                    { "name": "ui-record", "passed": true, "summary": "ok" }
                ],
                "telemetry": {
                    "fps": fps,
                    "det_avg_ms": det_max_ms * 0.6,
                    "det_p50_ms": det_max_ms * 0.55,
                    "det_p90_ms": det_max_ms * 0.8,
                    "det_p99_ms": det_max_ms * 0.92,
                    "det_max_ms": det_max_ms
                },
                "smoke": {
                    "url": "http://127.0.0.1:5810/",
                    "passed": true,
                    "index_ok": true,
                    "index_bytes": 1024,
                    "index_gzip": true,
                    "browser_hdr_bytes": 520,
                    "browser_hdr_rtt_ms": 10.0,
                    "api_ok_count": 5,
                    "api_total": 5,
                    "preview_ok": true,
                    "preview_jpeg_bytes": 4096,
                    "concurrent_4_ok": true
                },
                "calibration": {
                    "url": "http://127.0.0.1:5810/",
                    "camera_id": "cam0",
                    "width": 1280,
                    "height": 960,
                    "fx": 1177.4,
                    "fy": 1177.4,
                    "cx": 640.0,
                    "cy": 480.0,
                    "hfov_deg": 57.0,
                    "ok": true
                },
                "record": {
                    "format": "atlas.esp-ui-record",
                    "version": 1,
                    "url": "http://127.0.0.1:5810/",
                    "frames_requested": 10,
                    "frames_ok": 10,
                    "unique_tag_ids": [1, 2],
                    "total_detections": 20,
                    "corner_jitter_px": {
                        "samples": 10,
                        "avg_px": 1.0,
                        "p50_px": 0.9,
                        "p90_px": 1.5,
                        "p99_px": 1.8,
                        "max_px": 2.0
                    },
                    "opp_side_skew_pct": {
                        "samples": 10,
                        "avg_pct": 2.0,
                        "p90_pct": 3.5,
                        "max_pct": 4.0
                    },
                    "pose_flip_count": flips,
                    "pose_pairs_checked": 9,
                    "passed": true
                }
            }]
        })
    };

    let before_p = dir.path().join("before.json");
    let fast_p = dir.path().join("after-fast.json");
    let reg_p = dir.path().join("after-reg.json");
    std::fs::write(
        &before_p,
        serde_json::to_string_pretty(&make_doc(34.0, 20.0, 0)).unwrap(),
    )
    .unwrap();
    std::fs::write(
        &fast_p,
        serde_json::to_string_pretty(&make_doc(39.0, 15.0, 0)).unwrap(),
    )
    .unwrap();
    std::fs::write(
        &reg_p,
        serde_json::to_string_pretty(&make_doc(33.0, 23.0, 2)).unwrap(),
    )
    .unwrap();

    // 2. Clean speedup -> PASS + zero min.
    let ok_res = call(
        &core,
        "esp.ui_bench_diff",
        json!({ "before": before_p, "after": fast_p }),
    )
    .await
    .unwrap();
    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["rows"][0]["det_max_ms"]["delta"], -5.0);
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Injected MAX-latency + pose-flip regression -> REGRESSION.
    let reg_res = call(
        &core,
        "esp.ui_bench_diff",
        json!({
            "before": before_p,
            "after": reg_p,
            "max_latency_regression_pct": 5.0,
            "max_fps_drop_pct": 5.0,
        }),
    )
    .await
    .unwrap();
    assert_eq!(reg_res["ok"], false);
    assert_eq!(reg_res["verdict"], "REGRESSION");
    assert!(
        reg_res["report"]["regressions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str().unwrap_or("").contains("det MAX"))
    );

    // 4. In-memory `{ before_json, after_json }` mode (matching #/mcu Pin Baseline -> Compare vs Baseline)
    //    and fail-closed on missing or mixed arguments.
    assert!(call(&core, "esp.ui_bench_diff", json!({})).await.is_err());
    let make_rpc_doctor = |fps: f64, det_max_ms: f64, flips: usize| {
        let board = make_doc(fps, det_max_ms, flips)["boards"][0].clone();
        json!({
            "ok": true,
            "format": "atlas.esp-ui-doctor",
            "version": 1,
            "total": 1,
            "passed": 1,
            "failed": 0,
            "results": { "direct:b1": board }
        })
    };
    let mem_pass = call(
        &core,
        "esp.ui_bench_diff",
        json!({
            "before_json": make_rpc_doctor(34.0, 20.0, 0),
            "after_json": make_rpc_doctor(39.0, 15.0, 0),
        }),
    )
    .await
    .unwrap();
    assert_eq!(mem_pass["ok"], true);
    assert_eq!(mem_pass["verdict"], "PASS");
    assert_eq!(mem_pass["report"]["rows"][0]["board"], "direct:b1");
    assert_eq!(mem_pass["report"]["rows"][0]["det_max_ms"]["delta"], -5.0);
    let mem_raw = serde_json::to_string(&mem_pass).unwrap();
    assert!(!mem_raw.contains("\"min") && !mem_raw.contains("_min"));

    let mem_reg = call(
        &core,
        "esp.ui_bench_diff",
        json!({
            "before_json": make_rpc_doctor(34.0, 20.0, 0),
            "after_json": make_rpc_doctor(31.0, 23.0, 1),
        }),
    )
    .await
    .unwrap();
    assert_eq!(mem_reg["ok"], false);
    assert_eq!(mem_reg["verdict"], "REGRESSION");
    assert!(
        mem_reg["report"]["regressions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str().unwrap_or("").contains("pose flips"))
    );
}

#[tokio::test]
async fn esp_ui_soak_passes_healthy_board_and_fails_on_injected_regressions() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty fleet or invalid duration_s.
    assert!(
        call(&core, "esp.ui_soak", json!({ "duration_s": 0.1 }))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_soak",
            json!({ "duration_s": 0.0, "urls": ["http://127.0.0.1:80/"] }),
        )
        .await
        .is_err()
    );

    let spawn_mock = |fail_mode: bool| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let tick = Arc::new(AtomicUsize::new(0));
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_nonblocking(false);
                        let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buf = [0u8; 1024];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req.split_whitespace().nth(1).unwrap_or("/");
                        let t = if path == "/v1/metrics" {
                            tick.fetch_add(1, Ordering::Relaxed)
                        } else {
                            tick.load(Ordering::Relaxed)
                        };
                        let body = if path == "/v1/metrics" {
                            if fail_mode {
                                let psram = 16_777_216u64.saturating_sub((t as u64) * 300 * 1024);
                                let det_max = if t >= 1 { 42_000 } else { 15_000 };
                                let temp = if t >= 1 { 84.0 } else { 49.0 };
                                format!(
                                    r#"{{"temperature_c":{temp},"memory":{{"free_sram_bytes":262144,"free_psram_bytes":{psram}}},"vision":{{"fps":30.0,"det_avg_us":15000,"det_p99_us":24000,"det_max_us":{det_max}}},"camera_fault":{{"state":"healthy","active_faults":0}}}}"#
                                )
                            } else {
                                r#"{"temperature_c":43.5,"memory":{"free_sram_bytes":262144,"free_psram_bytes":16777216},"vision":{"fps":38.0,"det_avg_us":10000,"det_p50_us":9800,"det_p90_us":12000,"det_p99_us":13200,"det_max_us":14500},"camera_fault":{"state":"healthy","active_faults":0}}"#.into()
                            }
                        } else if fail_mode && t >= 1 {
                            r#"{"status":"degraded","fault":"csi_timeout"}"#.into()
                        } else {
                            r#"{"status":"ok"}"#.into()
                        };
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, handle)
    };

    // 2. Healthy board soak -> PASS + strictly zero min.
    let (ok_addr, ok_stop, ok_srv) = spawn_mock(false);
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b1", "url": format!("http://{ok_addr}/"), "label": "Board 1" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_soak",
        json!({
            "target_keys": ["direct:b1"],
            "duration_s": 0.12,
            "interval_ms": 25,
            "timeout_ms": 1000,
            "max_det_ms": 25.0,
            "max_temp_c": 75.0,
            "max_mem_drop_kb": 256,
            "max_faults": 0,
        }),
    )
    .await
    .unwrap();
    ok_stop.store(true, Ordering::Relaxed);
    ok_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["boards"][0]["fault_ticks"], 0);
    assert_eq!(ok_res["report"]["boards"][0]["mem_drop_kb"], 0);
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Injected thermal + memory-leak + det MAX + fault -> FAIL.
    let (bad_addr, bad_stop, bad_srv) = spawn_mock(true);
    let bad_res = call(
        &core,
        "esp.ui_soak",
        json!({
            "urls": [format!("http://{bad_addr}/")],
            "duration_s": 0.12,
            "interval_ms": 25,
            "timeout_ms": 1000,
            "max_det_ms": 25.0,
            "max_temp_c": 75.0,
            "max_mem_drop_kb": 256,
            "max_faults": 0,
        }),
    )
    .await
    .unwrap();
    bad_stop.store(true, Ordering::Relaxed);
    bad_srv.join().unwrap();

    assert_eq!(bad_res["ok"], false);
    assert_eq!(bad_res["verdict"], "FAIL");
    let failures = bad_res["report"]["failures"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect::<Vec<_>>()
        .join(" | ");
    assert!(failures.contains("det MAX"), "{failures}");
    assert!(failures.contains("temp MAX"), "{failures}");
    assert!(failures.contains("memory dropped"), "{failures}");
    assert!(failures.contains("fault_ticks"), "{failures}");
}

#[tokio::test]
async fn esp_ui_alerts_prioritizes_severities_and_passes_clean_boards() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Empty fleet and invalid timeout fail closed.
    assert!(call(&core, "esp.ui_alerts", json!({})).await.is_err());
    assert!(
        call(
            &core,
            "esp.ui_alerts",
            json!({ "urls": ["http://127.0.0.1:80/"], "timeout_ms": 10 }),
        )
        .await
        .is_err()
    );

    let spawn_mock = |critical_mode: bool| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_nonblocking(false);
                        let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buf = [0u8; 1024];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req.split_whitespace().nth(1).unwrap_or("/");
                        let (code, body) = match path {
                            "/v1/health" if critical_mode => (
                                200,
                                r#"{"status":"degraded","fault":"csi_timeout","nvram_ring":{"corrupt_discarded":1}}"#,
                            ),
                            "/v1/health" => (200, r#"{"status":"ok"}"#),
                            "/v1/metrics" if critical_mode => (
                                200,
                                r#"{"temperature_c":87.0,"memory":{"free_sram_bytes":16384},"vision":{"fps":22.0,"det_max_us":45000},"camera_fault":{"state":"latched","active_faults":1}}"#,
                            ),
                            "/v1/metrics" => (
                                200,
                                r#"{"temperature_c":44.0,"memory":{"free_sram_bytes":262144},"vision":{"fps":38.0,"det_max_us":14000},"camera_fault":{"state":"healthy","active_faults":0}}"#,
                            ),
                            "/v1/cameras" => (200, r#"[{"id":"cam0","fps_configured":30}]"#),
                            _ => (404, "{}"),
                        };
                        let reason = if code == 200 { "OK" } else { "Not Found" };
                        let resp = format!(
                            "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, handle)
    };

    // 2. Clean target -> OK (zero min).
    let (ok_addr, ok_stop, ok_srv) = spawn_mock(false);
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "b1", "url": format!("http://{ok_addr}/"), "label": "Board 1" }),
    )
    .await
    .unwrap();
    let ok_res = call(
        &core,
        "esp.ui_alerts",
        json!({ "target_keys": ["direct:b1"], "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    ok_stop.store(true, Ordering::Relaxed);
    ok_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "OK");
    assert_eq!(ok_res["report"]["fatal_count"], 0);
    assert_eq!(ok_res["report"]["critical_count"], 0);
    let ok_raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));

    // 3. Fatal + Critical board -> FAIL with Fatal sorted first.
    let (bad_addr, bad_stop, bad_srv) = spawn_mock(true);
    let bad_res = call(
        &core,
        "esp.ui_alerts",
        json!({ "urls": [format!("http://{bad_addr}/")], "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    bad_stop.store(true, Ordering::Relaxed);
    bad_srv.join().unwrap();

    assert_eq!(bad_res["ok"], false);
    assert_eq!(bad_res["verdict"], "FAIL");
    assert_eq!(bad_res["report"]["alerts"][0]["severity"], "fatal");
    assert!(bad_res["report"]["critical_count"].as_u64().unwrap() >= 2);
}

#[tokio::test]
async fn esp_ui_calib_session_returns_8x6_grid_and_handles_fallback() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on missing url/target_key, invalid action, and public IP.
    assert!(
        call(&core, "esp.ui_calib_session", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_calib_session",
            json!({ "url": "http://127.0.0.1:9/", "action": "bogus" })
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_calib_session",
            json!({ "url": "http://8.8.8.8/" })
        )
        .await
        .is_err()
    );

    let spawn_mock = |support_session: bool| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let mut parts = req.lines().next().unwrap_or("").split_whitespace();
                        let method = parts.next().unwrap_or("GET");
                        let path = parts.next().unwrap_or("/");
                        let (status, body) = match (method, path) {
                            ("GET", "/v1/cameras") => {
                                ("200 OK", r#"[{"id":"cam0","width":1280,"height":720}]"#)
                            }
                            ("GET", "/v1/cameras/cam0/calibration") => (
                                "200 OK",
                                r#"{"camera_id":"cam0","width":1280,"height":720,"fx":915.0,"fy":916.0,"cx":640.0,"cy":360.0,"distortion":{"k1":-0.17,"k2":0.03,"p1":0.0,"p2":0.0,"k3":0.0},"reprojection_rms_px":0.21}"#,
                            ),
                            ("GET", "/v1/cameras/cam0/calibration/session") if support_session => (
                                "200 OK",
                                r#"{"state":"collecting","grid_mask":255,"accepted_shots":10,"target_shots":20,"rejected_shots":1,"scale_diversity_ok":true,"tilt_diversity_ok":true,"ready_to_solve":false}"#,
                            ),
                            ("POST", "/v1/cameras/cam0/calibration/session") if support_session => {
                                (
                                    "200 OK",
                                    r#"{"state":"collecting","grid_mask":15,"accepted_shots":2,"target_shots":20,"rejected_shots":0,"scale_diversity_ok":false,"tilt_diversity_ok":false,"ready_to_solve":false}"#,
                                )
                            }
                            ("POST", "/v1/cameras/cam0/calibration/session/reset")
                                if support_session =>
                            {
                                (
                                    "200 OK",
                                    r#"{"state":"idle","grid_mask":0,"accepted_shots":0,"target_shots":20,"rejected_shots":0,"scale_diversity_ok":false,"tilt_diversity_ok":false,"ready_to_solve":false}"#,
                                )
                            }
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Live session status / start / reset via direct target_key (strictly zero min).
    let (addr, stop, srv) = spawn_mock(true);
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "cam_board", "url": format!("http://{addr}/"), "label": "Board" }),
    )
    .await
    .unwrap();
    let st = call(
        &core,
        "esp.ui_calib_session",
        json!({ "target_key": "direct:cam_board", "action": "status", "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    assert_eq!(st["ok"], true);
    assert_eq!(st["report"]["session_supported"], true);
    assert_eq!(st["report"]["cells_covered"], 8);
    assert_eq!(st["report"]["cells_total"], 48);
    assert_eq!(st["report"]["solved"]["fx"], 915.0);
    assert!(
        st["markdown"]
            .as_str()
            .unwrap()
            .contains("Spatial Coverage Grid (8x6):")
    );
    let raw = serde_json::to_string(&st).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    let started = call(
        &core,
        "esp.ui_calib_session",
        json!({ "target_key": "direct:cam_board", "camera_id": "cam0", "action": "start" }),
    )
    .await
    .unwrap();
    assert_eq!(started["report"]["cells_covered"], 4);

    let reset = call(
        &core,
        "esp.ui_calib_session",
        json!({ "target_key": "direct:cam_board", "action": "reset" }),
    )
    .await
    .unwrap();
    assert_eq!(reset["report"]["state"], "idle");
    assert_eq!(reset["report"]["grid_mask"], 0);

    stop.store(true, Ordering::Relaxed);
    srv.join().unwrap();

    // 3. Fallback when firmware lacks /calibration/session (404).
    let (fb_addr, fb_stop, fb_srv) = spawn_mock(false);
    let fb = call(
        &core,
        "esp.ui_calib_session",
        json!({ "url": format!("http://{fb_addr}/"), "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    fb_stop.store(true, Ordering::Relaxed);
    fb_srv.join().unwrap();
    assert_eq!(fb["ok"], true);
    assert_eq!(fb["report"]["session_supported"], false);
    assert_eq!(fb["report"]["state"], "unsupported");
    assert_eq!(fb["report"]["solved"]["fx"], 915.0);
}

#[tokio::test]
async fn esp_ui_power_rails_inspects_measured_and_synthesized_boards() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(call(&core, "esp.ui_power_rails", json!({})).await.is_err());
    assert!(
        call(
            &core,
            "esp.ui_power_rails",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured", "/v1/power") => (
                                "200 OK",
                                r#"{"total_power_mw":4000,"poe_class_budget_mw":15400,"faulted_rail_mask":0,"brownout_events":0,"rails":[{"name":"vdd_3v3","critical":true,"nominal_mv":3300,"lowest_mv":3260,"peak_mv":3310,"undervolt_floor_mv":3050,"overvolt_ceiling_mv":3550,"power_mw":{"avg":2400,"p50":2390,"p90":2450,"p99":2500,"max":2550},"health":"nominal"}]}"#,
                            ),
                            ("synthesized", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vdd_mv":3295,"thermal_power":{"power_mw":{"avg":1900,"p50":1880,"p90":1950,"p99":2000,"max":2050}}}"#,
                            ),
                            ("fault", "/v1/power") => (
                                "200 OK",
                                r#"{"total_power_mw":5300,"poe_class_budget_mw":15400,"faulted_rail_mask":"0x1","brownout_events":2,"brownout_imminent":true,"rails":[{"name":"vdd_3v3","critical":true,"nominal_mv":3300,"lowest_mv":2810,"peak_mv":3300,"undervolt_floor_mv":3050,"overvolt_ceiling_mv":3550,"power_mw":{"avg":3100,"p50":3050,"p90":3200,"p99":3300,"max":3400},"health":"brownout"}]}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured + synthesized targets via target_key (zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured");
    let (s_addr, s_stop, s_srv) = spawn_mock("synthesized");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "p_meas", "url": format!("http://{m_addr}/"), "label": "Measured" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "p_syn", "url": format!("http://{s_addr}/"), "label": "Synth" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_power_rails",
        json!({ "target_keys": ["direct:p_meas", "direct:p_syn"], "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    s_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    s_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "OK");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["synthesized_boards"], 1);
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Brownout fault -> FAIL.
    let (f_addr, f_stop, f_srv) = spawn_mock("fault");
    let f_res = call(
        &core,
        "esp.ui_power_rails",
        json!({ "urls": [format!("http://{f_addr}/")], "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "FAIL");
    assert_eq!(f_res["report"]["total_brownout_events"], 2);
}

#[tokio::test]
async fn esp_ui_stage_profiler_parses_loop_spikes_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(
        call(&core, "esp.ui_stage_profiler", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_stage_profiler",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured", "/v1/profiler") => (
                                "200 OK",
                                r#"{"total":{"avg_us":14100,"p50_us":13700,"p90_us":16100,"p99_us":18300,"max_us":19600,"lifetime_max_us":20400},"spike_threshold_us":33333,"spike_count":0,"stages":[{"tag":"det","avg_us":9100,"p50_us":8900,"p90_us":10400,"p99_us":11800,"max_us":12500,"lifetime_max_us":13000},{"tag":"isp","avg_us":3200,"p50_us":3000,"p90_us":3700,"p99_us":4200,"max_us":4600,"lifetime_max_us":4800},{"tag":"jpeg","avg_us":1800,"p50_us":1800,"p90_us":2000,"p99_us":2300,"max_us":2500,"lifetime_max_us":2600}],"worst_frame":{"frame_idx":72,"total_us":19600,"dominant_stage":"det","dominant_stage_us":12500,"dominant_share_permille":637,"unaccounted_us":0,"stage_us":[{"tag":"det","us":12500},{"tag":"isp","us":4600},{"tag":"jpeg","us":2500}]}}"#,
                            ),
                            ("synthesized", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":38.0,"frames_total":120,"det_avg_us":9000,"det_p50_us":8800,"det_p90_us":10800,"det_p99_us":12400,"det_max_us":13200,"loop_avg_us":12000,"loop_p50_us":11700,"loop_p90_us":14400,"loop_p99_us":16500,"loop_max_us":17800}}"#,
                            ),
                            ("spike_logs", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":28.5,"det_avg_us":12000,"det_p50_us":11500,"det_p90_us":14000,"det_p99_us":16000,"det_max_us":17000,"loop_avg_us":18000,"loop_p50_us":17500,"loop_p90_us":24000,"loop_p99_us":31000,"loop_max_us":44200}}"#,
                            ),
                            ("spike_logs", "/v1/logs") => (
                                "200 OK",
                                r#"["WARN loop_spike f=982 t=44200 d=16800 ip=3100 jp=18400 b4=1200 ae=450 dr=900 p=1100 c=600 v=400 e=350"]"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured + synthesized targets via target_keys (zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured");
    let (s_addr, s_stop, s_srv) = spawn_mock("synthesized");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "sp_meas", "url": format!("http://{m_addr}/"), "label": "Measured" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "sp_syn", "url": format!("http://{s_addr}/"), "label": "Synth" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_stage_profiler",
        json!({ "target_keys": ["direct:sp_meas", "direct:sp_syn"], "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    s_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    s_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["synthesized_boards"], 1);
    assert_eq!(ok_res["report"]["total_spike_count"], 0);
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Spike logs -> FAIL with dominant stage `jpeg`.
    let (sp_addr, sp_stop, sp_srv) = spawn_mock("spike_logs");
    let sp_res = call(
        &core,
        "esp.ui_stage_profiler",
        json!({ "urls": [format!("http://{sp_addr}/")], "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    sp_stop.store(true, Ordering::Relaxed);
    sp_srv.join().unwrap();

    assert_eq!(sp_res["ok"], false);
    assert_eq!(sp_res["verdict"], "FAIL");
    assert_eq!(sp_res["report"]["spike_log_boards"], 1);
    assert_eq!(sp_res["report"]["worst_dominant_stage"], "jpeg");
    assert_eq!(sp_res["report"]["worst_dominant_stage_us"], 18_400);
}

#[tokio::test]
async fn esp_ui_frame_pacer_inspects_measured_derived_and_slipping_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(call(&core, "esp.ui_frame_pacer", json!({})).await.is_err());
    assert!(
        call(
            &core,
            "esp.ui_frame_pacer",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured", "/v1/pacer") => (
                                "200 OK",
                                r#"{"nominal_period_us":33333,"frames":120,"on_time_frames":120,"jitter_frames":0,"single_slip_frames":0,"double_slip_frames":0,"severe_slip_frames":0,"vsync_timeout_count":0,"underrun_count":0,"on_time_permille":1000,"pacing_verdict":"locked","frame_period_us":{"avg_us":33300,"p50_us":33320,"p90_us":33380,"p99_us":33450,"max_us":33500,"lifetime_max_us":33600},"capture_wait_us":{"avg_us":1500,"p50_us":1480,"p90_us":1650,"p99_us":1800,"max_us":1900,"lifetime_max_us":2000},"display_vsync_us":{"avg_us":400,"p50_us":390,"p90_us":450,"p99_us":500,"max_us":540,"lifetime_max_us":600}}"#,
                            ),
                            ("derived", "/v1/cameras") => {
                                ("200 OK", r#"[{"id":"cam0","fps_configured":30}]"#)
                            }
                            ("derived", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":30.0,"frames_total":90,"det_avg_us":9100,"det_p50_us":8900,"det_p90_us":10800,"det_p99_us":12400,"det_max_us":13200,"loop_avg_us":12000,"loop_p50_us":11700,"loop_p90_us":14400,"loop_p99_us":16500,"loop_max_us":17800}}"#,
                            ),
                            ("slipping", "/v1/cameras") => {
                                ("200 OK", r#"[{"id":"cam0","fps_configured":30}]"#)
                            }
                            ("slipping", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":25.0,"frames_total":60,"det_avg_us":14000,"det_p50_us":13500,"det_p90_us":18000,"det_p99_us":22000,"det_max_us":24000,"loop_avg_us":22000,"loop_p50_us":21000,"loop_p90_us":34000,"loop_p99_us":68000,"loop_max_us":115000}}"#,
                            ),
                            ("slipping", "/v1/logs") => (
                                "200 OK",
                                r#"["WARN loop_spike f=410 t=115000 d=24000 ip=4000 jp=78000 b4=1000 ae=400 dr=900 p=1100 c=600 v=400 e=300"]"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured + derived targets via target_keys (zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "fp_meas", "url": format!("http://{m_addr}/"), "label": "Measured" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "fp_der", "url": format!("http://{d_addr}/"), "label": "Derived" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_frame_pacer",
        json!({ "target_keys": ["direct:fp_meas", "direct:fp_der"], "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["derived_boards"], 1);
    assert_eq!(ok_res["report"]["passed_boards"], 2);
    assert_eq!(ok_res["report"]["worst_pacing_verdict"], "locked");
    assert_eq!(ok_res["report"]["floor_on_time_permille"], 1000);
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Severe-slipping board -> FAIL.
    let (sl_addr, sl_stop, sl_srv) = spawn_mock("slipping");
    let sl_res = call(
        &core,
        "esp.ui_frame_pacer",
        json!({ "urls": [format!("http://{sl_addr}/")], "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    sl_stop.store(true, Ordering::Relaxed);
    sl_srv.join().unwrap();

    assert_eq!(sl_res["ok"], false);
    assert_eq!(sl_res["verdict"], "FAIL");
    assert_eq!(sl_res["report"]["derived_boards"], 1);
    assert!(
        sl_res["report"]["total_severe_slip_frames"]
            .as_u64()
            .unwrap()
            >= 1
    );
    let sl_raw = serde_json::to_string(&sl_res).unwrap();
    assert!(!sl_raw.contains("\"min") && !sl_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_memory_headroom_inspects_measured_derived_zero_psram_and_oom_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(
        call(&core, "esp.ui_memory_headroom", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_memory_headroom",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_psram", "/v1/memory") => (
                                "200 OK",
                                r#"{"health":"nominal","samples":120,"oom_events":0,"lifetime_oom_events":0,"sram":{"present":true,"total_bytes":524288,"used_bytes":262144,"free_bytes":262144,"largest_free_bytes":229376,"util_permille":500,"window_max_util_permille":540,"frag_permille":125,"window_max_frag_permille":150,"used_kb":{"avg":240,"p50":238,"p90":256,"p99":264,"max":272,"lifetime_max":280}},"psram":{"present":true,"total_bytes":8388608,"used_bytes":2097152,"free_bytes":6291456,"largest_free_bytes":5767168,"util_permille":250,"window_max_util_permille":270,"frag_permille":83,"window_max_frag_permille":100,"used_kb":{"avg":1980,"p50":1960,"p90":2048,"p99":2100,"max":2160,"lifetime_max":2240}},"stack":{"util_permille":375,"window_max_util_permille":400,"cores":[{"core":0,"total_bytes":32768,"used_bytes":12288,"util_permille":375,"lifetime_peak_bytes":13312}],"peak_bytes":{"avg":11264,"p50":11000,"p90":12000,"p99":12288,"max":12800,"lifetime_max":13312}}}"#,
                            ),
                            ("derived_zero_psram", "/v1/metrics") => (
                                "200 OK",
                                r#"{"memory_total_bytes":327680,"memory_available_bytes":196608,"vision":{"frames_total":80}}"#,
                            ),
                            ("derived_zero_psram", "/v1/device") => {
                                ("200 OK", r#"{"psram_present":false,"cpu_cores":1}"#)
                            }
                            ("exhausted_oom", "/v1/memory") => (
                                "200 OK",
                                r#"{"health":"exhausted","samples":64,"oom_events":2,"lifetime_oom_events":3,"sram":{"present":true,"total_bytes":524288,"used_bytes":516096,"free_bytes":8192,"largest_free_bytes":2048,"util_permille":984,"window_max_util_permille":990,"frag_permille":750,"window_max_frag_permille":780,"used_kb":{"avg":490,"p50":492,"p90":500,"p99":504,"max":508,"lifetime_max":510}},"psram":{"present":false,"total_bytes":0,"used_bytes":0,"free_bytes":0,"largest_free_bytes":0,"util_permille":0,"window_max_util_permille":0,"frag_permille":0,"window_max_frag_permille":0,"used_kb":{"avg":0,"p50":0,"p90":0,"p99":0,"max":0,"lifetime_max":0}},"stack":{"util_permille":875,"window_max_util_permille":900,"cores":[{"core":0,"total_bytes":32768,"used_bytes":28672,"util_permille":875,"lifetime_peak_bytes":29696}],"peak_bytes":{"avg":26000,"p50":26500,"p90":28000,"p99":28672,"max":29000,"lifetime_max":29696}}}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured PSRAM + derived 0-PSRAM targets via target_keys (zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_psram");
    let (z_addr, z_stop, z_srv) = spawn_mock("derived_zero_psram");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "mh_psram", "url": format!("http://{m_addr}/"), "label": "Measured PSRAM" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "mh_zero", "url": format!("http://{z_addr}/"), "label": "Derived Zero PSRAM" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_memory_headroom",
        json!({ "target_keys": ["direct:mh_psram", "direct:mh_zero"], "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    z_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    z_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["derived_boards"], 1);
    assert_eq!(ok_res["report"]["psram_present_boards"], 1);
    assert_eq!(ok_res["report"]["zero_psram_boards"], 1);
    assert_eq!(ok_res["report"]["worst_health"], "nominal");
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Exhausted OOM board -> FAIL.
    let (e_addr, e_stop, e_srv) = spawn_mock("exhausted_oom");
    let e_res = call(
        &core,
        "esp.ui_memory_headroom",
        json!({ "urls": [format!("http://{e_addr}/")], "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    e_stop.store(true, Ordering::Relaxed);
    e_srv.join().unwrap();

    assert_eq!(e_res["ok"], false);
    assert_eq!(e_res["verdict"], "FAIL");
    assert_eq!(e_res["report"]["worst_health"], "exhausted");
    assert_eq!(e_res["report"]["total_oom_events"], 2);
    let e_raw = serde_json::to_string(&e_res).unwrap();
    assert!(!e_raw.contains("\"min") && !e_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_exposure_inspects_measured_derived_budget_limited_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(call(&core, "esp.ui_exposure", json!({})).await.is_err());
    assert!(
        call(
            &core,
            "esp.ui_exposure",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_nominal", "/v1/exposure") => (
                                "200 OK",
                                r#"{"camera_id":"cam0","ae_mode":"auto","ae_enable":true,"anti_flicker_hz":60,"health":"nominal","driver_fault":false,"window_samples":120,"windows_completed":4,"last":{"exposure_us":4200,"gain_q8":320,"mean_luma":126,"dark_permille":10,"bright_permille":14,"frame_budget_us":33333},"window":{"frames":120,"budget_exceeded_frames":0,"clipped_frames":0,"saturated_gain_frames":0,"underexposed_frames":0,"fault_frames":0,"budget_exceeded_permille":0,"clipped_permille":0,"saturated_gain_permille":0,"underexposed_permille":0,"fault_permille":0},"lifetime":{"frames":480,"budget_exceeded_frames":0,"clipped_frames":0,"saturated_gain_frames":0,"underexposed_frames":0,"fault_frames":0,"budget_exceeded_permille":0,"clipped_permille":0,"saturated_gain_permille":0,"underexposed_permille":0,"fault_permille":0},"exposure_us":{"samples":120,"avg":4100,"p50":4050,"p90":4250,"p99":4400,"max":4500,"lifetime_max":4600},"gain_q8":{"samples":120,"avg":320,"p50":320,"p90":336,"p99":352,"max":360,"lifetime_max":384},"mean_luma":{"samples":120,"avg":126,"p50":126,"p90":130,"p99":134,"max":138,"lifetime_max":142}}"#,
                            ),
                            ("derived_nominal", "/v1/cameras") => (
                                "200 OK",
                                r#"[{"id":"cam0","fps_configured":30,"exposure_us":3600,"analogue_gain":1.25,"ae_enable":true,"anti_flicker_hz":60}]"#,
                            ),
                            ("derived_nominal", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":30.0,"frames_total":90},"camera_fault":{"state":"healthy","active_faults":0}}"#,
                            ),
                            ("budget_limited", "/v1/cameras") => (
                                "200 OK",
                                r#"[{"id":"cam0","fps_configured":30,"exposure_us":36000,"analogue_gain":2.0,"ae_enable":true}]"#,
                            ),
                            ("budget_limited", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":27.0,"frames_total":60},"camera_fault":{"state":"healthy","active_faults":0}}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured + derived nominal targets via target_keys (zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_nominal");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_nominal");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "ex_meas", "url": format!("http://{m_addr}/"), "label": "Measured Exposure" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "ex_der", "url": format!("http://{d_addr}/"), "label": "Derived Exposure" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_exposure",
        json!({ "target_keys": ["direct:ex_meas", "direct:ex_der"], "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["derived_boards"], 1);
    assert_eq!(ok_res["report"]["worst_health"], "nominal");
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Budget-limited board -> FAIL.
    let (b_addr, b_stop, b_srv) = spawn_mock("budget_limited");
    let b_res = call(
        &core,
        "esp.ui_exposure",
        json!({ "urls": [format!("http://{b_addr}/")], "timeout_ms": 1500 }),
    )
    .await
    .unwrap();
    b_stop.store(true, Ordering::Relaxed);
    b_srv.join().unwrap();

    assert_eq!(b_res["ok"], false);
    assert_eq!(b_res["verdict"], "FAIL");
    assert_eq!(b_res["report"]["worst_health"], "budget_limited");
    assert!(
        b_res["report"]["total_budget_exceeded_frames"]
            .as_u64()
            .unwrap()
            >= 1
    );
    let b_raw = serde_json::to_string(&b_res).unwrap();
    assert!(!b_raw.contains("\"min") && !b_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_max_latency_sla_inspects_measured_derived_breached_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets, public IP, and zero budget.
    assert!(
        call(&core, "esp.ui_max_latency_sla", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_max_latency_sla",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_max_latency_sla",
            json!({ "urls": ["http://127.0.0.1:80/"], "loop_max_budget_us": 0 })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_compliant", "/v1/sla") => (
                                "200 OK",
                                r#"{"verdict":"compliant","action":"none","loop_max_budget_us":40000,"window_samples":120,"windows_completed":4,"compliance_permille":1000,"lifetime_compliance_permille":1000,"frames":120,"breach_frames":0,"lifetime_frames":480,"lifetime_breach_frames":0,"loop_window_max_us":18000,"loop_lifetime_max_us":19500,"loop_worst_excess_us":0,"max_breach_streak":0,"clean_streak":120,"worst_offender_idx":null,"worst_offender_stage":"","stages":[{"idx":0,"name":"det","max_budget_us":30000,"window_max_us":14000,"lifetime_max_us":14800,"breach_count":0,"lifetime_breach_count":0,"consecutive_breach_streak":0,"worst_breach_excess_us":0}]}"#,
                            ),
                            ("derived_margin_tight", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"frames_total":90,"loop_max_us":36000,"det_max_us":28500}}"#,
                            ),
                            ("chronic_breach", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"frames_total":100,"loop_max_us":50000,"det_max_us":39000}}"#,
                            ),
                            ("chronic_breach", "/v1/logs") => (
                                "200 OK",
                                concat!(
                                    "loop_spike cap_us=8000 det_us=36000 pose_us=2000 total_us=46000\n",
                                    "loop_spike cap_us=8500 det_us=37500 pose_us=2000 total_us=48000\n",
                                    "loop_spike cap_us=9000 det_us=39000 pose_us=2000 total_us=50000\n"
                                ),
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured compliant + derived margin-tight via target_keys (zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_compliant");
    let (t_addr, t_stop, t_srv) = spawn_mock("derived_margin_tight");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "sla_meas", "url": format!("http://{m_addr}/"), "label": "Measured SLA" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "sla_tight", "url": format!("http://{t_addr}/"), "label": "Derived MarginTight" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_max_latency_sla",
        json!({
            "target_keys": ["direct:sla_meas", "direct:sla_tight"],
            "loop_max_budget_us": 40_000,
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    t_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    t_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["derived_boards"], 1);
    assert_eq!(ok_res["report"]["worst_sla_verdict"], "margin_tight");
    assert_eq!(ok_res["report"]["floor_compliance_permille"], 1000);
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Chronic breach board -> FAIL.
    let (c_addr, c_stop, c_srv) = spawn_mock("chronic_breach");
    let c_res = call(
        &core,
        "esp.ui_max_latency_sla",
        json!({
            "urls": [format!("http://{c_addr}/")],
            "loop_max_budget_us": 40_000,
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    c_stop.store(true, Ordering::Relaxed);
    c_srv.join().unwrap();

    assert_eq!(c_res["ok"], false);
    assert_eq!(c_res["verdict"], "FAIL");
    assert_eq!(c_res["report"]["worst_sla_verdict"], "chronic_breach");
    assert_eq!(c_res["report"]["total_breach_frames"], 3);
    assert_eq!(c_res["report"]["boards"][0]["worst_offender_stage"], "det");
    let c_raw = serde_json::to_string(&c_res).unwrap();
    assert!(!c_raw.contains("\"min") && !c_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_core_balance_inspects_measured_single_core_starved_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(call(&core, "esp.ui_core_balance", json!({})).await.is_err());
    assert!(
        call(
            &core,
            "esp.ui_core_balance",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_balanced", "/v1/cores") => (
                                "200 OK",
                                r#"{"health":"balanced","dual_core":true,"core_count":2,"parallel_efficiency_permille":952,"lifetime_parallel_efficiency_permille":948,"last_core0_permille":520,"last_core1_permille":470,"last_imbalance_permille":96,"last_parallel_efficiency_permille":952,"window":{"frames":120,"saturated_core0_frames":0,"saturated_core1_frames":0,"starved_peer_frames":0,"skewed_frames":0},"lifetime":{"frames":480,"saturated_core0_frames":0,"saturated_core1_frames":0,"starved_peer_frames":0,"skewed_frames":0},"core0_permille":{"samples":120,"avg":510,"p50":510,"p90":530,"p99":545,"max":560,"lifetime_max":590},"core1_permille":{"samples":120,"avg":465,"p50":465,"p90":485,"p99":495,"max":510,"lifetime_max":540},"imbalance_permille":{"samples":120,"avg":88,"p50":88,"p90":105,"p99":120,"max":140,"lifetime_max":160}}"#,
                            ),
                            ("derived_single_core", "/v1/metrics") => (
                                "200 OK",
                                r#"{"cpu_cores":[45.0],"vision":{"frames_total":80}}"#,
                            ),
                            ("derived_starved", "/v1/metrics") => (
                                "200 OK",
                                r#"{"cpu_cores":[84.0,16.0],"vision":{"frames_total":100}}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured dual-core + derived single-core via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_balanced");
    let (s_addr, s_stop, s_srv) = spawn_mock("derived_single_core");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "cb_meas", "url": format!("http://{m_addr}/"), "label": "Measured Dual Core" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "cb_single", "url": format!("http://{s_addr}/"), "label": "Derived Single Core" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_core_balance",
        json!({
            "target_keys": ["direct:cb_meas", "direct:cb_single"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    s_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    s_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["derived_boards"], 1);
    assert_eq!(ok_res["report"]["dual_core_boards"], 1);
    assert_eq!(ok_res["report"]["single_core_boards"], 1);
    assert_eq!(ok_res["report"]["worst_health"], "balanced");
    assert_eq!(ok_res["report"]["floor_parallel_efficiency_permille"], 952);
    assert_eq!(ok_res["report"]["boards"][1]["dual_core"], false);
    assert_eq!(ok_res["report"]["boards"][1]["core_count"], 1);
    assert_eq!(
        ok_res["report"]["boards"][1]["parallel_efficiency_permille"],
        1000
    );
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Derived starved dual-core board -> FAIL.
    let (st_addr, st_stop, st_srv) = spawn_mock("derived_starved");
    let st_res = call(
        &core,
        "esp.ui_core_balance",
        json!({
            "urls": [format!("http://{st_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    st_stop.store(true, Ordering::Relaxed);
    st_srv.join().unwrap();

    assert_eq!(st_res["ok"], false);
    assert_eq!(st_res["verdict"], "FAIL");
    assert_eq!(st_res["report"]["worst_health"], "starved");
    assert_eq!(st_res["report"]["total_starved_peer_frames"], 100);
    assert_eq!(st_res["report"]["boards"][0]["last_core0_permille"], 840);
    assert_eq!(st_res["report"]["boards"][0]["last_core1_permille"], 160);
    let st_raw = serde_json::to_string(&st_res).unwrap();
    assert!(!st_raw.contains("\"min") && !st_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_health_rollup_inspects_measured_16_derived_sparse_critical_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(
        call(&core, "esp.ui_health_rollup", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_health_rollup",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_16", "/v1/health/rollup") => (
                                "200 OK",
                                r#"{"overall":"ok","health_score_permille":1000,"active_count":16,"ok_count":16,"warn_count":0,"degraded_count":0,"critical_count":0,"active_subsystem_mask":65535,"worst_subsystem":"","subsystems":[{"id":0,"name":"power","verdict":"ok","detail":320},{"id":1,"name":"peers","verdict":"ok","detail":0},{"id":2,"name":"stages","verdict":"ok","detail":0},{"id":3,"name":"net","verdict":"ok","detail":0},{"id":4,"name":"pacer","verdict":"ok","detail":1000},{"id":5,"name":"memory","verdict":"ok","detail":420},{"id":6,"name":"exposure","verdict":"ok","detail":0},{"id":7,"name":"calib","verdict":"ok","detail":0},{"id":8,"name":"serial","verdict":"ok","detail":0},{"id":9,"name":"vision","verdict":"ok","detail":1000},{"id":10,"name":"latency","verdict":"ok","detail":1000},{"id":11,"name":"cores","verdict":"ok","detail":960},{"id":12,"name":"dma","verdict":"ok","detail":280},{"id":13,"name":"boot","verdict":"ok","detail":0},{"id":14,"name":"optics","verdict":"ok","detail":12},{"id":15,"name":"mode","verdict":"ok","detail":0}]}"#,
                            ),
                            ("derived_sparse", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":30.0,"frames_total":120,"loop_max_us":18000},"cpu_cores":[50.0,48.0]}"#,
                            ),
                            ("derived_critical", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":30.0,"frames_total":100,"loop_max_us":45000},"heap_free_bytes":4000,"heap_total_bytes":320000,"cpu_cores":[94.0,15.0]}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured 16/16 + derived sparse via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_16");
    let (s_addr, s_stop, s_srv) = spawn_mock("derived_sparse");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "hr_meas", "url": format!("http://{m_addr}/"), "label": "Measured 16-Sub" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "hr_sparse", "url": format!("http://{s_addr}/"), "label": "Derived Sparse" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_health_rollup",
        json!({
            "target_keys": ["direct:hr_meas", "direct:hr_sparse"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    s_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    s_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["derived_boards"], 1);
    assert_eq!(ok_res["report"]["worst_overall"], "ok");
    assert_eq!(ok_res["report"]["floor_health_score_permille"], 1000);
    assert_eq!(
        ok_res["report"]["boards"][0]["active_subsystem_mask"],
        0xFFFF
    );
    assert_eq!(ok_res["report"]["boards"][1]["active_count"], 5);
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Derived critical board -> FAIL.
    let (c_addr, c_stop, c_srv) = spawn_mock("derived_critical");
    let c_res = call(
        &core,
        "esp.ui_health_rollup",
        json!({
            "urls": [format!("http://{c_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    c_stop.store(true, Ordering::Relaxed);
    c_srv.join().unwrap();

    assert_eq!(c_res["ok"], false);
    assert_eq!(c_res["verdict"], "FAIL");
    assert_eq!(c_res["report"]["worst_overall"], "critical");
    assert_eq!(c_res["report"]["total_critical_count"], 2);
    assert_eq!(c_res["report"]["worst_subsystem_tag"], "memory");
    let c_raw = serde_json::to_string(&c_res).unwrap();
    assert!(!c_raw.contains("\"min") && !c_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_dma_contention_inspects_measured_derived_logs_underrun_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(
        call(&core, "esp.ui_dma_contention", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_dma_contention",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_clear", "/v1/dma") => (
                                "200 OK",
                                r#"{"health":"clear","frames":64,"bus_budget_kib_per_s":204800,"last_kib_per_s":51200,"peak_kib_per_s":76800,"lifetime_peak_kib_per_s":92160,"last_util_permille":250,"peak_util_permille":375,"dominant_channel_idx":0,"dominant_channel":"csi_rx","underruns":0,"timeouts":0,"lifetime_underruns":0,"lifetime_timeouts":0,"stall_us":{"samples":64,"avg":210,"p50":200,"p90":340,"p99":490,"max":580,"lifetime_max":640},"bus_util_permille":{"samples":64,"avg":240,"p50":230,"p90":320,"p99":370,"max":375,"lifetime_max":450},"channels":[{"idx":0,"name":"csi_rx","bytes":6291456,"window_kib":6144,"stall_us":580,"window_peak_stall_us":580,"lifetime_peak_stall_us":640,"underruns":0,"timeouts":0,"lifetime_underruns":0,"lifetime_timeouts":0},{"idx":1,"name":"isp_out","bytes":3145728,"window_kib":3072,"stall_us":220,"window_peak_stall_us":220,"lifetime_peak_stall_us":300,"underruns":0,"timeouts":0,"lifetime_underruns":0,"lifetime_timeouts":0}]}"#,
                            ),
                            ("derived_logs", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":30.0,"frames_total":90,"isp_us":1450,"loop_max_us":18000},"resolution":{"width":640,"height":480}}"#,
                            ),
                            ("derived_logs", "/v1/logs") => (
                                "200 OK",
                                r#"{"lines":["loop_spike total=22000 p=1900 c=2600 v=400 e=1200","loop_spike total=24000 p=2100 c=3100 v=500 e=1400"]}"#,
                            ),
                            ("measured_underrun", "/v1/dma") => (
                                "200 OK",
                                r#"{"health":"underrun","frames":40,"bus_budget_kib_per_s":204800,"last_kib_per_s":184000,"peak_kib_per_s":200000,"lifetime_peak_kib_per_s":204800,"last_util_permille":898,"peak_util_permille":976,"dominant_channel_idx":0,"dominant_channel":"csi_rx","underruns":3,"timeouts":1,"lifetime_underruns":5,"lifetime_timeouts":2,"stall_us":{"samples":40,"avg":1800,"p50":1600,"p90":3400,"p99":5200,"max":6100,"lifetime_max":6500},"bus_util_permille":{"samples":40,"avg":820,"p50":810,"p90":940,"p99":970,"max":976,"lifetime_max":1000},"channels":[{"idx":0,"name":"csi_rx","bytes":12582912,"window_kib":12288,"stall_us":6100,"window_peak_stall_us":6100,"lifetime_peak_stall_us":6500,"underruns":3,"timeouts":1,"lifetime_underruns":5,"lifetime_timeouts":2}]}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured clear + derived logs via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_clear");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_logs");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "dma_meas", "url": format!("http://{m_addr}/"), "label": "Measured DMA" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "dma_logs", "url": format!("http://{d_addr}/"), "label": "Derived Logs" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_dma_contention",
        json!({
            "target_keys": ["direct:dma_meas", "direct:dma_logs"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["derived_boards"], 1);
    assert_eq!(ok_res["report"]["boards"][0]["health"], "clear");
    assert_eq!(ok_res["report"]["boards"][1]["health"], "contended");
    assert_eq!(ok_res["report"]["boards"][1]["dominant_channel"], "csi");
    assert_eq!(ok_res["report"]["boards"][1]["stall_us"]["max"], 7100);
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Measured underrun board -> FAIL.
    let (u_addr, u_stop, u_srv) = spawn_mock("measured_underrun");
    let u_res = call(
        &core,
        "esp.ui_dma_contention",
        json!({
            "urls": [format!("http://{u_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    u_stop.store(true, Ordering::Relaxed);
    u_srv.join().unwrap();

    assert_eq!(u_res["ok"], false);
    assert_eq!(u_res["verdict"], "FAIL");
    assert_eq!(u_res["report"]["worst_health"], "underrun");
    assert_eq!(u_res["report"]["total_underruns"], 3);
    assert_eq!(u_res["report"]["total_timeouts"], 1);
    let u_raw = serde_json::to_string(&u_res).unwrap();
    assert!(!u_raw.contains("\"min") && !u_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_work_scheduler_inspects_measured_derived_logs_override_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(
        call(&core, "esp.ui_work_scheduler", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_work_scheduler",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_balanced", "/v1/scheduler") => (
                                "200 OK",
                                r#"{"health":"balanced","job_count":3,"frames_planned":120,"windows_completed":1,"last_grant_mask":5,"last_remaining_headroom_us":14200,"total_grants":110,"total_deferrals":2,"total_deadline_overrides":0,"heavy_collisions_avoided":2,"window_deferrals":2,"window_deadline_overrides":0,"headroom_us":{"samples":120,"avg":14100,"p50":14200,"p90":15800,"p99":16900,"max":17500,"lifetime_max":18000},"defer_age_frames":{"samples":2,"avg":1,"p50":1,"p90":2,"p99":2,"max":2,"lifetime_max":2},"jobs":[{"id":0,"tag":"jpg","cadence_frames":2,"max_defer_frames":4,"priority":3,"ewma_cost_us":1850,"last_actual_us":1820,"max_actual_us":2100,"grants":60,"deferrals":0,"deadline_overrides":0,"max_defer_age":0},{"id":1,"tag":"b4","cadence_frames":4,"max_defer_frames":6,"priority":2,"ewma_cost_us":1620,"last_actual_us":1600,"max_actual_us":1740,"grants":30,"deferrals":2,"deadline_overrides":0,"max_defer_age":2},{"id":2,"tag":"ae","cadence_frames":6,"max_defer_frames":8,"priority":1,"ewma_cost_us":380,"last_actual_us":360,"max_actual_us":420,"grants":20,"deferrals":0,"deadline_overrides":0,"max_defer_age":0}]}"#,
                            ),
                            ("derived_logs", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":30.0,"frames_total":96,"loop_avg_us":15000,"loop_p50_us":14800,"loop_p90_us":17200,"loop_p99_us":18900,"loop_max_us":19800}}"#,
                            ),
                            ("derived_logs", "/v1/logs") => (
                                "200 OK",
                                r#"{"lines":["loop_spike t=19200 sl=280 b4=1750 dr=1620 jpg=2100 ae=310","loop_spike t=18600 sl=240 b4=1680 dr=900 jpg=1950"]}"#,
                            ),
                            ("measured_override", "/v1/scheduler") => (
                                "200 OK",
                                r#"{"health":"starvation_override","job_count":2,"frames_planned":60,"windows_completed":0,"last_grant_mask":3,"last_remaining_headroom_us":0,"total_grants":45,"total_deferrals":8,"total_deadline_overrides":2,"heavy_collisions_avoided":5,"window_deferrals":8,"window_deadline_overrides":2,"headroom_us":{"samples":60,"avg":1200,"p50":900,"p90":2400,"p99":3800,"max":4200,"lifetime_max":4200},"defer_age_frames":{"samples":8,"avg":3,"p50":3,"p90":5,"p99":6,"max":6,"lifetime_max":6},"jobs":[{"id":0,"tag":"jpg","cadence_frames":2,"max_defer_frames":4,"priority":3,"ewma_cost_us":3200,"last_actual_us":3400,"max_actual_us":3800,"grants":30,"deferrals":2,"deadline_overrides":1,"max_defer_age":4},{"id":1,"tag":"b4","cadence_frames":4,"max_defer_frames":6,"priority":2,"ewma_cost_us":2400,"last_actual_us":2500,"max_actual_us":2900,"grants":15,"deferrals":6,"deadline_overrides":1,"max_defer_age":6}]}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured balanced + derived collision logs via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_balanced");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_logs");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "ws_meas", "url": format!("http://{m_addr}/"), "label": "Measured Sched" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "ws_logs", "url": format!("http://{d_addr}/"), "label": "Derived Logs" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_work_scheduler",
        json!({
            "target_keys": ["direct:ws_meas", "direct:ws_logs"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["derived_boards"], 1);
    assert_eq!(ok_res["report"]["boards"][0]["health"], "balanced");
    assert_eq!(ok_res["report"]["boards"][1]["health"], "deferred");
    assert_eq!(ok_res["report"]["boards"][1]["heavy_collisions_avoided"], 2);
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Measured starvation_override board -> FAIL.
    let (o_addr, o_stop, o_srv) = spawn_mock("measured_override");
    let o_res = call(
        &core,
        "esp.ui_work_scheduler",
        json!({
            "urls": [format!("http://{o_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    o_stop.store(true, Ordering::Relaxed);
    o_srv.join().unwrap();

    assert_eq!(o_res["ok"], false);
    assert_eq!(o_res["verdict"], "FAIL");
    assert_eq!(o_res["report"]["worst_health"], "starvation_override");
    assert_eq!(o_res["report"]["total_deadline_overrides"], 2);
    let o_raw = serde_json::to_string(&o_res).unwrap();
    assert!(!o_raw.contains("\"min") && !o_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_fleet_beacons_inspects_measured_derived_na_temp_critical_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(
        call(&core, "esp.ui_fleet_beacons", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_fleet_beacons",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_ok", "/v1/fleet/beacons") => (
                                "200 OK",
                                r#"{"online_nodes":2,"stale_nodes":0,"ok_nodes":1,"warn_nodes":1,"degraded_nodes":0,"critical_nodes":0,"worst_overall":"warn","worst_node_hash":287454020,"worst_node_hash_hex":"0x11223344","worst_loop_max_us":18500,"worst_det_max_us":9400,"fleet_health_score_permille":930,"total_beacons_ingested":120,"total_seq_gaps":0,"total_out_of_order":0,"loop_max_us":{"samples":2,"avg":16500,"p50":14500,"p90":18500,"p99":18500,"max":18500},"temp_c_x10":{"samples":2,"avg":500,"p50":480,"p90":520,"p99":520,"max":520},"nodes":[{"node_id_hash":287454020,"node_id_hash_hex":"0x11223344","stale":false,"age_ms":120,"beacons_received":60,"seq_gaps":0,"out_of_order":0,"last_seq":60,"overall":"warn","health_score_permille":860,"active_subsystem_mask":15,"active_subsystem_mask_hex":"0x000f","active_subsystem_count":4,"fps_x10":300,"det_p50_us":8000,"det_max_us":9400,"loop_p50_us":14000,"loop_p99_us":17200,"loop_max_us":18500,"temp_c_x10":520,"sram_util_permille":440,"power_mw":2400,"alert_mask":1,"fault_count":0,"uptime_s":900},{"node_id_hash":287454021,"node_id_hash_hex":"0x11223345","stale":false,"age_ms":110,"beacons_received":60,"seq_gaps":0,"out_of_order":0,"last_seq":60,"overall":"ok","health_score_permille":1000,"active_subsystem_mask":15,"active_subsystem_mask_hex":"0x000f","active_subsystem_count":4,"fps_x10":300,"det_p50_us":7500,"det_max_us":8900,"loop_p50_us":13000,"loop_p99_us":14100,"loop_max_us":14500,"temp_c_x10":480,"sram_util_permille":380,"power_mw":2100,"alert_mask":0,"fault_count":0,"uptime_s":905}]}"#,
                            ),
                            ("derived_na_temp", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":25.0,"frames_total":80,"det_p50_us":11000,"det_max_us":14200,"loop_p50_us":16000,"loop_p99_us":19500,"loop_max_us":22000},"uptime_s":120}"#,
                            ),
                            ("derived_na_temp", "/v1/health") => (
                                "200 OK",
                                r#"{"service":"helios-api","status":"ok","mac":"aa:bb:cc:dd:ee:01"}"#,
                            ),
                            ("measured_critical", "/v1/fleet/beacons") => (
                                "200 OK",
                                r#"{"online_nodes":1,"stale_nodes":0,"ok_nodes":0,"warn_nodes":0,"degraded_nodes":0,"critical_nodes":1,"worst_overall":"critical","worst_node_hash":305419896,"worst_node_hash_hex":"0x12345678","worst_loop_max_us":72000,"worst_det_max_us":45000,"fleet_health_score_permille":250,"total_beacons_ingested":10,"total_seq_gaps":4,"total_out_of_order":1,"loop_max_us":{"samples":1,"avg":72000,"p50":72000,"p90":72000,"p99":72000,"max":72000},"temp_c_x10":{"samples":1,"avg":920,"p50":920,"p90":920,"p99":920,"max":920},"nodes":[{"node_id_hash":305419896,"node_id_hash_hex":"0x12345678","stale":false,"age_ms":50,"beacons_received":10,"seq_gaps":4,"out_of_order":1,"last_seq":14,"overall":"critical","health_score_permille":250,"active_subsystem_mask":15,"active_subsystem_mask_hex":"0x000f","active_subsystem_count":4,"fps_x10":120,"det_p50_us":30000,"det_max_us":45000,"loop_p50_us":52000,"loop_p99_us":68000,"loop_max_us":72000,"temp_c_x10":920,"sram_util_permille":940,"power_mw":4800,"alert_mask":15,"fault_count":3,"uptime_s":45}]}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured fleet + derived board with N/A temp (-32768) via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_ok");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_na_temp");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "fb_meas", "url": format!("http://{m_addr}/"), "label": "Measured Fleet" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "fb_der", "url": format!("http://{d_addr}/"), "label": "Derived Node" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_fleet_beacons",
        json!({
            "target_keys": ["direct:fb_meas", "direct:fb_der"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["derived_boards"], 1);
    assert_eq!(ok_res["report"]["total_online_nodes"], 3);
    assert_eq!(ok_res["report"]["total_critical_nodes"], 0);
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][0]["online_nodes"], 2);
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert_eq!(ok_res["report"]["boards"][1]["temp_c_x10"]["samples"], 0);
    assert_eq!(ok_res["report"]["boards"][1]["temp_c_x10"]["max"], -32768);
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Measured critical node board -> FAIL.
    let (c_addr, c_stop, c_srv) = spawn_mock("measured_critical");
    let c_res = call(
        &core,
        "esp.ui_fleet_beacons",
        json!({
            "urls": [format!("http://{c_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    c_stop.store(true, Ordering::Relaxed);
    c_srv.join().unwrap();

    assert_eq!(c_res["ok"], false);
    assert_eq!(c_res["verdict"], "FAIL");
    assert_eq!(c_res["report"]["worst_overall"], "critical");
    assert_eq!(c_res["report"]["total_critical_nodes"], 1);
    let c_raw = serde_json::to_string(&c_res).unwrap();
    assert!(!c_raw.contains("\"min") && !c_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_vision_compliance_inspects_measured_derived_warn_fail_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(
        call(&core, "esp.ui_vision_compliance", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_vision_compliance",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_pass", "/v1/vision/compliance") => (
                                "200 OK",
                                r#"{"overall":"pass","vision_score_permille":1000,"active_count":6,"pass_count":6,"warn_count":0,"fail_count":0,"active_check_mask":63,"worst_check":"","checks":[{"id":0,"name":"pose","verdict":"pass","detail":120},{"id":1,"name":"coplanar","verdict":"pass","detail":1000},{"id":2,"name":"latency","verdict":"pass","detail":1000},{"id":3,"name":"pacer","verdict":"pass","detail":1000},{"id":4,"name":"ae","verdict":"pass","detail":4200},{"id":5,"name":"sync","verdict":"pass","detail":1000}]}"#,
                            ),
                            ("derived_warn", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":30.0,"frames_total":100,"loop_max_us":36000,"det_max_us":22000},"camera":{"exposure_us":4500}}"#,
                            ),
                            ("derived_warn", "/v1/health") => {
                                ("200 OK", r#"{"service":"helios-api","status":"ok"}"#)
                            }
                            ("measured_fail", "/v1/vision/compliance") => (
                                "200 OK",
                                r#"{"overall":"fail","vision_score_permille":525,"active_count":6,"pass_count":4,"warn_count":1,"fail_count":1,"active_check_mask":63,"worst_check":"pose","checks":[{"id":0,"name":"pose","verdict":"fail","detail":3},{"id":1,"name":"coplanar","verdict":"pass","detail":980},{"id":2,"name":"latency","verdict":"warn","detail":940},{"id":3,"name":"pacer","verdict":"pass","detail":1000},{"id":4,"name":"ae","verdict":"pass","detail":5000},{"id":5,"name":"sync","verdict":"pass","detail":1000}]}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured pass + derived warn via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_pass");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_warn");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "vc_meas", "url": format!("http://{m_addr}/"), "label": "Measured Compliance" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "vc_der", "url": format!("http://{d_addr}/"), "label": "Derived Compliance" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_vision_compliance",
        json!({
            "target_keys": ["direct:vc_meas", "direct:vc_der"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["derived_boards"], 1);
    assert_eq!(ok_res["report"]["common_active_mask_hex"], "0x3f");
    assert_eq!(ok_res["report"]["worst_overall"], "warn");
    assert_eq!(ok_res["report"]["worst_check"], "latency");
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert_eq!(ok_res["report"]["boards"][1]["vision_score_permille"], 875);
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Measured fail board -> FAIL.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_fail");
    let f_res = call(
        &core,
        "esp.ui_vision_compliance",
        json!({
            "urls": [format!("http://{f_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();

    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "FAIL");
    assert_eq!(f_res["report"]["worst_overall"], "fail");
    assert_eq!(f_res["report"]["worst_check"], "pose");
    assert_eq!(f_res["report"]["total_fail_count"], 1);
    let f_raw = serde_json::to_string(&f_res).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_vision_budget_inspects_measured_derived_tight_overrun_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(
        call(&core, "esp.ui_vision_budget", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_vision_budget",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_ok", "/v1/vision/budget") => (
                                "200 OK",
                                r#"{"verdict":"on_budget","dominant_stage":"detect","target_period_us":20000,"window_samples":120,"windows_completed":3,"overrun_frames":0,"overrun_rate_permille":0,"last":{"detect_us":5200,"pose_us":2300,"overlay_us":1100,"encode_us":1700,"comms_us":700,"total_us":11000,"headroom_us":9000,"overrun_us":0,"utilization_permille":550,"headroom_signed_us":9000,"overrun":false,"dominant_stage":"detect"},"window":{"frames":120,"overrun_frames":0,"overrun_rate_permille":0,"max_overrun_us":0},"lifetime":{"frames":360,"overrun_frames":0,"overrun_rate_permille":0,"max_overrun_us":0},"total_us":{"samples":120,"avg":11000,"p50":10800,"p90":12500,"p99":14200,"max":15000,"lifetime_max":15000},"headroom_us":{"samples":120,"avg":9000,"p50":7500,"p90":9200,"p99":9200,"max":9200,"lifetime_max":9200},"stages":{"detect":{"samples":120,"avg":5200,"p50":5100,"p90":5800,"p99":6200,"max":6500,"lifetime_max":6500},"pose":{"samples":120,"avg":2300,"p50":2250,"p90":2600,"p99":2900,"max":3100,"lifetime_max":3100},"overlay":{"samples":120,"avg":1100,"p50":1050,"p90":1250,"p99":1400,"max":1500,"lifetime_max":1500},"encode":{"samples":120,"avg":1700,"p50":1650,"p90":1950,"p99":2150,"max":2300,"lifetime_max":2300},"comms":{"samples":120,"avg":700,"p50":680,"p90":800,"p99":900,"max":1000,"lifetime_max":1000}}}"#,
                            ),
                            ("derived_tight", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"target_period_us":20000,"frames_total":240,"loop_avg_us":13500,"loop_p50_us":13200,"loop_p90_us":15800,"loop_p99_us":17400,"loop_max_us":18900,"det_avg_us":6800,"det_p50_us":6600,"det_p90_us":7400,"det_p99_us":8100,"det_max_us":8900}}"#,
                            ),
                            ("derived_tight", "/v1/logs") => (
                                "200 OK",
                                r#"{"lines":["loop_spike t=18900 d=8900 p=3200 dr=1800 jp=3600 c=1400"]}"#,
                            ),
                            ("measured_overrun", "/v1/vision/budget") => (
                                "200 OK",
                                r#"{"verdict":"overrun","dominant_stage":"detect","target_period_us":20000,"window_samples":120,"windows_completed":3,"overrun_frames":12,"overrun_rate_permille":100,"last":{"detect_us":11000,"pose_us":4500,"overlay_us":2000,"encode_us":3500,"comms_us":1200,"total_us":22200,"headroom_us":0,"overrun_us":2200,"utilization_permille":1110,"headroom_signed_us":-2200,"overrun":true,"dominant_stage":"detect"},"window":{"frames":120,"overrun_frames":12,"overrun_rate_permille":100,"max_overrun_us":2200},"lifetime":{"frames":360,"overrun_frames":12,"overrun_rate_permille":33,"max_overrun_us":2200},"total_us":{"samples":120,"avg":16000,"p50":15500,"p90":19500,"p99":21500,"max":22200,"lifetime_max":22200},"headroom_us":{"samples":120,"avg":4000,"p50":4500,"p90":6000,"p99":6500,"max":7000,"lifetime_max":7000},"stages":{"detect":{"samples":120,"avg":8200,"p50":8000,"p90":9500,"p99":10500,"max":11000,"lifetime_max":11000},"pose":{"samples":120,"avg":3200,"p50":3100,"p90":3800,"p99":4200,"max":4500,"lifetime_max":4500},"overlay":{"samples":120,"avg":1500,"p50":1450,"p90":1750,"p99":1900,"max":2000,"lifetime_max":2000},"encode":{"samples":120,"avg":2300,"p50":2200,"p90":2900,"p99":3300,"max":3500,"lifetime_max":3500},"comms":{"samples":120,"avg":800,"p50":780,"p90":1000,"p99":1150,"max":1200,"lifetime_max":1200}}}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured on_budget + derived tight via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_ok");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_tight");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "vb_meas", "url": format!("http://{m_addr}/"), "label": "Measured Budget" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "vb_der", "url": format!("http://{d_addr}/"), "label": "Derived Budget" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_vision_budget",
        json!({
            "target_keys": ["direct:vb_meas", "direct:vb_der"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["derived_boards"], 1);
    assert_eq!(ok_res["report"]["worst_verdict"], "tight");
    assert_eq!(ok_res["report"]["dominant_stage"], "detect");
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert_eq!(ok_res["report"]["boards"][1]["budget_verdict"], "tight");
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Measured overrun board -> FAIL.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_overrun");
    let f_res = call(
        &core,
        "esp.ui_vision_budget",
        json!({
            "urls": [format!("http://{f_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();

    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "FAIL");
    assert_eq!(f_res["report"]["worst_verdict"], "overrun");
    assert_eq!(f_res["report"]["total_overrun_frames"], 12);
    let f_raw = serde_json::to_string(&f_res).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_camera_integrity_inspects_measured_derived_degraded_faulted_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(
        call(&core, "esp.ui_camera_integrity", json!({}))
            .await
            .is_err()
    );
    assert!(
        call(
            &core,
            "esp.ui_camera_integrity",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_clean", "/v1/camera/integrity") => (
                                "200 OK",
                                r#"{"verdict":"clean","target_period_us":20000,"window_samples":120,"windows_completed":3,"total_frames":120,"sof_skip_count":0,"frame_drop_count":0,"crc_err_count":0,"dma_underrun_count":0,"stale_frame_count":0,"drop_rate_permille":0,"crc_err_rate_permille":0,"clean_streak":360,"max_clean_streak":360,"last":{"period_us":20120,"jitter_us":120,"sof_skip":false,"frame_drop":false,"crc_err":false,"dma_underrun":false,"stale_frame":false,"clean":true},"window":{"total_frames":120,"sof_skip_count":0,"frame_drop_count":0,"crc_err_count":0,"dma_underrun_count":0,"stale_frame_count":0,"drop_rate_permille":0,"crc_err_rate_permille":0},"lifetime":{"total_frames":360,"sof_skip_count":0,"frame_drop_count":0,"crc_err_count":0,"dma_underrun_count":0,"stale_frame_count":0,"drop_rate_permille":0,"crc_err_rate_permille":0},"jitter_us":{"samples":120,"avg":110,"p50":100,"p90":180,"p99":240,"max":300,"lifetime_max":320}}"#,
                            ),
                            ("derived_degraded", "/v1/metrics") => (
                                "200 OK",
                                r#"{"camera":{"target_period_us":20000,"total_frames":120,"frame_drop_count":2,"sof_skip_count":1,"jitter_avg_us":450,"jitter_p50_us":400,"jitter_p90_us":850,"jitter_p99_us":1200,"jitter_max_us":1600}}"#,
                            ),
                            ("derived_degraded", "/v1/logs") => {
                                ("200 OK", r#"{"lines":["cam sof_skip detected"]}"#)
                            }
                            ("measured_faulted", "/v1/camera/integrity") => (
                                "200 OK",
                                r#"{"verdict":"faulted","target_period_us":20000,"window_samples":120,"windows_completed":2,"total_frames":120,"sof_skip_count":4,"frame_drop_count":15,"crc_err_count":3,"dma_underrun_count":2,"stale_frame_count":1,"drop_rate_permille":125,"crc_err_rate_permille":25,"clean_streak":0,"max_clean_streak":90,"last":{"period_us":29500,"jitter_us":9500,"sof_skip":false,"frame_drop":true,"crc_err":true,"dma_underrun":false,"stale_frame":false,"clean":false},"window":{"total_frames":120,"sof_skip_count":4,"frame_drop_count":15,"crc_err_count":3,"dma_underrun_count":2,"stale_frame_count":1,"drop_rate_permille":125,"crc_err_rate_permille":25},"lifetime":{"total_frames":240,"sof_skip_count":4,"frame_drop_count":15,"crc_err_count":3,"dma_underrun_count":2,"stale_frame_count":1,"drop_rate_permille":62,"crc_err_rate_permille":12},"jitter_us":{"samples":120,"avg":3200,"p50":2800,"p90":6400,"p99":8900,"max":9500,"lifetime_max":9500}}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured clean + derived degraded via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_clean");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_degraded");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "ci_meas", "url": format!("http://{m_addr}/"), "label": "Measured Integrity" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "ci_der", "url": format!("http://{d_addr}/"), "label": "Derived Integrity" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_camera_integrity",
        json!({
            "target_keys": ["direct:ci_meas", "direct:ci_der"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["derived_boards"], 1);
    assert_eq!(ok_res["report"]["worst_verdict"], "degraded");
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][0]["integrity_verdict"], "clean");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert_eq!(
        ok_res["report"]["boards"][1]["integrity_verdict"],
        "degraded"
    );
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Measured faulted board -> FAIL.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_faulted");
    let f_res = call(
        &core,
        "esp.ui_camera_integrity",
        json!({
            "urls": [format!("http://{f_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();

    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "FAIL");
    assert_eq!(f_res["report"]["worst_verdict"], "faulted");
    assert_eq!(f_res["report"]["worst_drop_rate_permille"], 125);
    assert_eq!(f_res["report"]["worst_crc_err_rate_permille"], 25);
    assert_eq!(f_res["report"]["boards"][0]["frame_drop_count"], 15);
    assert_eq!(f_res["report"]["boards"][0]["crc_err_count"], 3);
    let f_raw = serde_json::to_string(&f_res).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_relay_link_inspects_measured_derived_lossy_stalled_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(call(&core, "esp.ui_relay_link", json!({})).await.is_err());
    assert!(
        call(
            &core,
            "esp.ui_relay_link",
            json!({ "urls": ["http://8.8.8.8/"] })
        )
        .await
        .is_err()
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_healthy", "/v1/relay/health") => (
                                "200 OK",
                                r#"{"verdict":"healthy","window_samples":120,"windows_completed":3,"now_ms":6000,"stale_timeout_ms":1500,"enabled_sinks":2,"stale_sinks":0,"total_frames":120,"total_acked":120,"total_crc_errors":0,"total_drops":0,"total_bytes_sent":245760,"crc_err_rate_permille":0,"drop_rate_permille":0,"tx_throughput_kbps":819,"lifetime":{"total_frames":360,"total_acked":360,"total_crc_errors":0,"total_drops":0,"total_bytes_sent":737280,"crc_err_rate_permille":0,"drop_rate_permille":0},"latency_us":{"samples":120,"avg":950,"p50":900,"p90":1400,"p99":1850,"max":2200,"lifetime_max":2400},"sinks":[{"index":0,"tag":"udp_main","frames_sent":80,"frames_acked":80,"crc_err_count":0,"drop_count":0,"bytes_sent":163840,"crc_err_rate_permille":0,"drop_rate_permille":0,"last_seen_ms":5980,"stale":false},{"index":1,"tag":"usb_ncm","frames_sent":40,"frames_acked":40,"crc_err_count":0,"drop_count":0,"bytes_sent":81920,"crc_err_rate_permille":0,"drop_rate_permille":0,"last_seen_ms":5990,"stale":false}]}"#,
                            ),
                            ("derived_lossy", "/v1/metrics") => (
                                "200 OK",
                                r#"{"relay":{"total_frames":120,"total_acked":115,"total_crc_errors":2,"total_drops":5,"total_bytes_sent":240000,"tx_throughput_kbps":640,"latency_avg_us":2200,"latency_p50_us":2100,"latency_p90_us":3900,"latency_p99_us":6200,"latency_max_us":7100}}"#,
                            ),
                            ("derived_lossy", "/v1/logs") => (
                                "200 OK",
                                r#"{"lines":["relay_crc sink=0 err=2","relay_drop sink=0 drops=5"]}"#,
                            ),
                            ("measured_stalled", "/v1/relay/health") => (
                                "200 OK",
                                r#"{"verdict":"stalled","window_samples":120,"windows_completed":2,"now_ms":9000,"stale_timeout_ms":1500,"enabled_sinks":2,"stale_sinks":2,"total_frames":120,"total_acked":80,"total_crc_errors":18,"total_drops":40,"total_bytes_sent":163840,"crc_err_rate_permille":150,"drop_rate_permille":333,"tx_throughput_kbps":210,"lifetime":{"total_frames":240,"total_acked":200,"total_crc_errors":18,"total_drops":40,"total_bytes_sent":409600,"crc_err_rate_permille":75,"drop_rate_permille":166},"latency_us":{"samples":120,"avg":11200,"p50":9800,"p90":18400,"p99":23500,"max":26000,"lifetime_max":26000},"sinks":[{"index":0,"tag":"udp_main","frames_sent":60,"frames_acked":40,"crc_err_count":10,"drop_count":20,"bytes_sent":81920,"crc_err_rate_permille":166,"drop_rate_permille":333,"last_seen_ms":6000,"stale":true},{"index":1,"tag":"usb_ncm","frames_sent":60,"frames_acked":40,"crc_err_count":8,"drop_count":20,"bytes_sent":81920,"crc_err_rate_permille":133,"drop_rate_permille":333,"last_seen_ms":6200,"stale":true}]}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured healthy + derived lossy via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_healthy");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_lossy");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "rl_meas", "url": format!("http://{m_addr}/"), "label": "Measured Relay" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "rl_der", "url": format!("http://{d_addr}/"), "label": "Derived Relay" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_relay_link",
        json!({
            "target_keys": ["direct:rl_meas", "direct:rl_der"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "PASS");
    assert_eq!(ok_res["report"]["measured_boards"], 1);
    assert_eq!(ok_res["report"]["derived_boards"], 1);
    assert_eq!(ok_res["report"]["worst_verdict"], "lossy");
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][0]["relay_verdict"], "healthy");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert_eq!(ok_res["report"]["boards"][1]["relay_verdict"], "lossy");
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Measured stalled board -> FAIL.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_stalled");
    let f_res = call(
        &core,
        "esp.ui_relay_link",
        json!({
            "urls": [format!("http://{f_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();

    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "FAIL");
    assert_eq!(f_res["report"]["worst_verdict"], "stalled");
    assert_eq!(f_res["report"]["worst_stale_sinks"], 2);
    assert_eq!(f_res["report"]["worst_crc_err_rate_permille"], 150);
    assert_eq!(f_res["report"]["worst_drop_rate_permille"], 333);
    let f_raw = serde_json::to_string(&f_res).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_display_health_inspects_measured_derived_tearing_underrun_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(
        call(&core, "esp.ui_display_health", json!({}))
            .await
            .is_err()
    );
    let err = call(
        &core,
        "esp.ui_display_health",
        json!({ "urls": ["http://8.8.8.8/"] }),
    )
    .await
    .unwrap_err();
    assert!(err.0.contains("refused non-local"), "unexpected: {}", err.0);

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_nonblocking(false);
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(250)));
                        let mut buf = [0u8; 2048];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let first = std::str::from_utf8(&buf[..n])
                            .unwrap_or("")
                            .lines()
                            .next()
                            .unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_smooth", "/v1/display/health") => (
                                "200 OK",
                                r#"{"label":"disp-a","verdict":"smooth","target_period_us":16667,"fb_pixels":384000,"window_samples":120,"windows_completed":2,"frames_committed":120,"underrun_count":0,"vsync_timeout_count":0,"skipped_commits":0,"refresh_fps_x10":600,"dirty_area_permille":240,"last":{"vsync_wait_us":1100,"redraw_us":6100,"dirty_area_permille":240,"committed":true,"underrun":false,"vsync_timeout":false,"skipped":false},"window":{"events":120,"frames_committed":120,"underrun_count":0,"vsync_timeout_count":0,"skipped_commits":0,"dirty_area_permille":240},"lifetime":{"events":240,"frames_committed":240,"underrun_count":0,"vsync_timeout_count":0,"skipped_commits":0,"dirty_area_permille":250},"vsync_wait_us":{"samples":120,"avg":1150,"p50":1100,"p90":1600,"p99":2200,"max":2600,"lifetime_max":2900},"redraw_us":{"samples":120,"avg":6200,"p50":6000,"p90":7600,"p99":9200,"max":10100,"lifetime_max":10900}}"#,
                            ),
                            ("derived_smooth", "/v1/metrics") => (
                                "200 OK",
                                r#"{"device":"disp-b","vision":{"loop_avg_ms":10.5,"loop_p99_ms":14.2}}"#,
                            ),
                            ("derived_smooth", "/v1/logs") => {
                                ("200 OK", r#"{"lines":["INFO display commit smooth"]}"#)
                            }
                            ("measured_underrun", "/v1/display/health") => (
                                "200 OK",
                                r#"{"label":"disp-bad","verdict":"underrun","target_period_us":16667,"fb_pixels":384000,"window_samples":120,"windows_completed":1,"frames_committed":100,"underrun_count":3,"vsync_timeout_count":2,"skipped_commits":20,"refresh_fps_x10":380,"dirty_area_permille":800,"last":{"vsync_wait_us":6200,"redraw_us":18400,"dirty_area_permille":800,"committed":false,"underrun":true,"vsync_timeout":true,"skipped":true},"window":{"events":120,"frames_committed":100,"underrun_count":3,"vsync_timeout_count":2,"skipped_commits":20,"dirty_area_permille":800},"lifetime":{"events":120,"frames_committed":100,"underrun_count":3,"vsync_timeout_count":2,"skipped_commits":20,"dirty_area_permille":800},"vsync_wait_us":{"samples":120,"avg":3800,"p50":3500,"p90":5400,"p99":6800,"max":7200,"lifetime_max":7200},"redraw_us":{"samples":120,"avg":14200,"p50":13800,"p90":16900,"p99":18400,"max":19100,"lifetime_max":19100}}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured smooth + derived smooth via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_smooth");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_smooth");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "dh_meas", "url": format!("http://{m_addr}/"), "label": "Measured Display" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "dh_der", "url": format!("http://{d_addr}/"), "label": "Derived Display" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_display_health",
        json!({
            "target_keys": ["direct:dh_meas", "direct:dh_der"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "smooth");
    assert_eq!(ok_res["report"]["board_count"], 2);
    assert_eq!(ok_res["report"]["passing_boards"], 2);
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Measured underrun board -> FAIL.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_underrun");
    let f_res = call(
        &core,
        "esp.ui_display_health",
        json!({
            "urls": [format!("http://{f_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();

    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "underrun");
    assert_eq!(f_res["report"]["worst_underrun_count"], 3);
    assert_eq!(f_res["report"]["worst_vsync_timeout_count"], 2);
    assert_eq!(f_res["report"]["worst_redraw_p99_us"], 18_400);
    let f_raw = serde_json::to_string(&f_res).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_media_receipt_inspects_measured_derived_degraded_critical_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(
        call(&core, "esp.ui_media_receipt", json!({}))
            .await
            .is_err()
    );
    let err = call(
        &core,
        "esp.ui_media_receipt",
        json!({ "urls": ["http://8.8.8.8/"] }),
    )
    .await
    .unwrap_err();
    assert!(err.0.contains("refused non-local"), "unexpected: {}", err.0);

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_nonblocking(false);
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(250)));
                        let mut buf = [0u8; 2048];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let first = std::str::from_utf8(&buf[..n])
                            .unwrap_or("")
                            .lines()
                            .next()
                            .unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_nominal", "/v1/media/receipt") => (
                                "200 OK",
                                r#"{"label":"media-a","overall":"nominal","worst_stage":"none","active_stage_mask":15,"nominal_count":4,"degraded_count":0,"critical_count":0,"media_score_permille":1000,"worst_total_max_us":14800,"total_crc_errors":0,"total_underruns":0,"stages":{"vision":{"present":true,"verdict":"nominal","detail":14800},"camera":{"present":true,"verdict":"nominal","detail":0},"relay":{"present":true,"verdict":"nominal","detail":0},"display":{"present":true,"verdict":"nominal","detail":9100}}}"#,
                            ),
                            ("derived_nominal", "/v1/metrics") => (
                                "200 OK",
                                r#"{"device":"media-b","vision":{"loop_avg_ms":10.5,"loop_max_ms":15.2}}"#,
                            ),
                            ("derived_nominal", "/v1/logs") => {
                                ("200 OK", r#"{"lines":["INFO media pipeline clean"]}"#)
                            }
                            ("measured_critical", "/v1/media/receipt") => (
                                "200 OK",
                                r#"{"label":"media-bad","overall":"critical","worst_stage":"display","active_stage_mask":15,"nominal_count":2,"degraded_count":1,"critical_count":1,"media_score_permille":450,"worst_total_max_us":24600,"total_crc_errors":2,"total_underruns":3,"stages":{"vision":{"present":true,"verdict":"nominal","detail":16000},"camera":{"present":true,"verdict":"nominal","detail":0},"relay":{"present":true,"verdict":"degraded","detail":35},"display":{"present":true,"verdict":"critical","detail":24600}}}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured nominal + derived nominal via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_nominal");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_nominal");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "mr_meas", "url": format!("http://{m_addr}/"), "label": "Measured Media" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "mr_der", "url": format!("http://{d_addr}/"), "label": "Derived Media" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_media_receipt",
        json!({
            "target_keys": ["direct:mr_meas", "direct:mr_der"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "nominal");
    assert_eq!(ok_res["report"]["board_count"], 2);
    assert_eq!(ok_res["report"]["passing_boards"], 2);
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert_eq!(ok_res["report"]["boards"][0]["active_stage_mask"], 15);
    assert_eq!(ok_res["report"]["boards"][1]["active_stage_mask"], 15);
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Measured critical board -> FAIL, zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_critical");
    let f_res = call(
        &core,
        "esp.ui_media_receipt",
        json!({
            "urls": [format!("http://{f_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();

    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "critical");
    assert_eq!(f_res["report"]["floor_media_score_permille"], 450);
    assert_eq!(f_res["report"]["worst_total_max_us"], 24_600);
    assert_eq!(f_res["report"]["total_crc_errors"], 2);
    assert_eq!(f_res["report"]["total_underruns"], 3);
    let f_raw = serde_json::to_string(&f_res).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_node_executive_inspects_measured_derived_degraded_blocked_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(
        call(&core, "esp.ui_node_executive", json!({}))
            .await
            .is_err()
    );
    let err = call(
        &core,
        "esp.ui_node_executive",
        json!({ "urls": ["http://8.8.8.8/"] }),
    )
    .await
    .unwrap_err();
    assert!(err.0.contains("refused non-local"), "unexpected: {}", err.0);

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_nonblocking(false);
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(250)));
                        let mut buf = [0u8; 2048];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let first = std::str::from_utf8(&buf[..n])
                            .unwrap_or("")
                            .lines()
                            .next()
                            .unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_ready", "/v1/node/executive") => (
                                "200 OK",
                                r#"{"label":"exec-a","overall":"ready","worst_domain":"none","worst_sub":"none","active_domain_mask":15,"ready_count":4,"degraded_count":0,"blocked_count":0,"executive_score_permille":1000,"worst_latency_us":14800,"total_fault_events":0,"domains":{"vision":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"media":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"runtime":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"platform":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"}}}"#,
                            ),
                            ("derived_ready", "/v1/metrics") => (
                                "200 OK",
                                r#"{"device":"exec-b","vision":{"loop_avg_ms":10.5,"loop_max_ms":15.2}}"#,
                            ),
                            ("derived_ready", "/v1/health") => {
                                ("200 OK", r#"{"ok":true,"uptime_s":120}"#)
                            }
                            ("derived_ready", "/v1/logs") => {
                                ("200 OK", r#"{"lines":["INFO executive node nominal"]}"#)
                            }
                            ("measured_degraded", "/v1/node/executive") => (
                                "200 OK",
                                r#"{"label":"exec-deg","overall":"degraded","worst_domain":"media","worst_sub":"relay","active_domain_mask":15,"ready_count":3,"degraded_count":1,"blocked_count":0,"executive_score_permille":850,"worst_latency_us":18400,"total_fault_events":1,"domains":{"vision":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"media":{"present":true,"verdict":"degraded","score_permille":850,"worst_sub":"relay"},"runtime":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"platform":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"}}}"#,
                            ),
                            ("measured_blocked", "/v1/node/executive") => (
                                "200 OK",
                                r#"{"label":"exec-bad","overall":"blocked","worst_domain":"platform","worst_sub":"power_rails","active_domain_mask":15,"ready_count":2,"degraded_count":1,"blocked_count":1,"executive_score_permille":450,"worst_latency_us":24600,"total_fault_events":5,"domains":{"vision":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"media":{"present":true,"verdict":"degraded","score_permille":850,"worst_sub":"display"},"runtime":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"platform":{"present":true,"verdict":"blocked","score_permille":450,"worst_sub":"power_rails"}}}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured ready + derived ready via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_ready");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_ready");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "ne_meas", "url": format!("http://{m_addr}/"), "label": "Measured Exec" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "ne_der", "url": format!("http://{d_addr}/"), "label": "Derived Exec" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_node_executive",
        json!({
            "target_keys": ["direct:ne_meas", "direct:ne_der"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "ready");
    assert_eq!(ok_res["report"]["board_count"], 2);
    assert_eq!(ok_res["report"]["passing_boards"], 2);
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert_eq!(ok_res["report"]["boards"][0]["active_domain_mask"], 15);
    assert_eq!(ok_res["report"]["boards"][1]["active_domain_mask"], 15);
    assert!(
        ok_res["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU 4-Domain Node Executive Receipt")
    );
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Measured degraded board -> FAIL (degraded verdict, zero min).
    let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
    let deg_res = call(
        &core,
        "esp.ui_node_executive",
        json!({
            "urls": [format!("http://{deg_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    deg_stop.store(true, Ordering::Relaxed);
    deg_srv.join().unwrap();

    assert_eq!(deg_res["ok"], false);
    assert_eq!(deg_res["verdict"], "degraded");
    assert_eq!(deg_res["report"]["floor_executive_score_permille"], 850);
    assert_eq!(deg_res["report"]["worst_domain"], "media");
    assert_eq!(deg_res["report"]["worst_sub"], "relay");
    assert_eq!(deg_res["report"]["total_fault_events"], 1);
    let deg_raw = serde_json::to_string(&deg_res).unwrap();
    assert!(!deg_raw.contains("\"min") && !deg_raw.contains("_min"));

    // 4. Measured blocked board -> FAIL, zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_blocked");
    let f_res = call(
        &core,
        "esp.ui_node_executive",
        json!({
            "urls": [format!("http://{f_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();

    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "blocked");
    assert_eq!(f_res["report"]["floor_executive_score_permille"], 450);
    assert_eq!(f_res["report"]["worst_domain"], "platform");
    assert_eq!(f_res["report"]["worst_sub"], "power_rails");
    assert_eq!(f_res["report"]["worst_latency_us"], 24_600);
    assert_eq!(f_res["report"]["total_fault_events"], 5);
    let f_raw = serde_json::to_string(&f_res).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_fleet_executive_inspects_measured_derived_degraded_blocked_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(
        call(&core, "esp.ui_fleet_executive", json!({}))
            .await
            .is_err()
    );
    let err = call(
        &core,
        "esp.ui_fleet_executive",
        json!({ "urls": ["http://8.8.8.8/"] }),
    )
    .await
    .unwrap_err();
    assert!(err.0.contains("refused non-local"), "unexpected: {}", err.0);

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_nonblocking(false);
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(250)));
                        let mut buf = [0u8; 2048];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let first = std::str::from_utf8(&buf[..n])
                            .unwrap_or("")
                            .lines()
                            .next()
                            .unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_ready", "/v1/fleet/executive") => (
                                "200 OK",
                                r#"{"label":"fleet-a","verdict":"ready","worst_node_id":"none","now_ms":12000,"stale_timeout_ms":5000,"active_nodes":2,"ready_nodes":2,"degraded_nodes":0,"blocked_nodes":0,"stale_nodes":0,"fleet_score_permille":1000,"worst_latency_us":14800,"total_fault_events":0,"ingested_beacons":16,"rejected_out_of_order":0,"rejected_bad_beacons":0,"rejected_table_full":0,"latency_us":{"samples":16,"avg":11200,"p50":11000,"p90":13500,"p99":14600,"max":14800,"lifetime_max":15000},"nodes":[{"node_id":"node-a","overall":"ready","worst_domain":"none","worst_sub":"none","stale":false,"seq":8,"uptime_ms":12000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":12000,"total_fault_events":0,"rx_count":8},{"node_id":"node-b","overall":"ready","worst_domain":"none","worst_sub":"none","stale":false,"seq":8,"uptime_ms":12000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":14800,"total_fault_events":0,"rx_count":8}]}"#,
                            ),
                            ("derived_ready", "/v1/metrics") => (
                                "200 OK",
                                r#"{"device":"node-c","vision":{"frames_total":30,"loop_avg_ms":10.5,"loop_p50_ms":10.2,"loop_p90_ms":13.0,"loop_p99_ms":14.5,"loop_max_ms":15.2}}"#,
                            ),
                            ("derived_ready", "/v1/health") => {
                                ("200 OK", r#"{"ok":true,"uptime_s":120}"#)
                            }
                            ("derived_ready", "/v1/logs") => {
                                ("200 OK", r#"{"lines":["INFO fleet executive nominal"]}"#)
                            }
                            ("measured_degraded", "/v1/fleet/executive") => (
                                "200 OK",
                                r#"{"label":"fleet-deg","verdict":"degraded","worst_node_id":"node-s","now_ms":20000,"stale_timeout_ms":5000,"active_nodes":2,"ready_nodes":1,"degraded_nodes":0,"blocked_nodes":0,"stale_nodes":1,"fleet_score_permille":500,"worst_latency_us":14000,"total_fault_events":0,"ingested_beacons":10,"rejected_out_of_order":1,"rejected_bad_beacons":0,"rejected_table_full":0,"latency_us":{"samples":10,"avg":11000,"p50":10800,"p90":13000,"p99":13900,"max":14000,"lifetime_max":14500},"nodes":[{"node_id":"node-a","overall":"ready","worst_domain":"none","worst_sub":"none","stale":false,"seq":8,"uptime_ms":20000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":14000,"total_fault_events":0,"rx_count":8},{"node_id":"node-s","overall":"ready","worst_domain":"none","worst_sub":"none","stale":true,"seq":2,"uptime_ms":8000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":12000,"total_fault_events":0,"rx_count":2}]}"#,
                            ),
                            ("measured_blocked", "/v1/fleet/executive") => (
                                "200 OK",
                                r#"{"label":"fleet-bad","verdict":"blocked","worst_node_id":"node-x","now_ms":25000,"stale_timeout_ms":5000,"active_nodes":2,"ready_nodes":1,"degraded_nodes":0,"blocked_nodes":1,"stale_nodes":0,"fleet_score_permille":725,"worst_latency_us":24600,"total_fault_events":5,"ingested_beacons":12,"rejected_out_of_order":0,"rejected_bad_beacons":2,"rejected_table_full":0,"latency_us":{"samples":12,"avg":15500,"p50":14000,"p90":21000,"p99":24000,"max":24600,"lifetime_max":25000},"nodes":[{"node_id":"node-a","overall":"ready","worst_domain":"none","worst_sub":"none","stale":false,"seq":6,"uptime_ms":25000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":13000,"total_fault_events":0,"rx_count":6},{"node_id":"node-x","overall":"blocked","worst_domain":"platform","worst_sub":"power","stale":false,"seq":6,"uptime_ms":25000,"score_permille":450,"active_domain_mask":15,"worst_latency_us":24600,"total_fault_events":5,"rx_count":6}]}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured ready + derived ready via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_ready");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_ready");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "fe_meas", "url": format!("http://{m_addr}/"), "label": "Measured Fleet" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "fe_der", "url": format!("http://{d_addr}/"), "label": "Derived Fleet" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_fleet_executive",
        json!({
            "target_keys": ["direct:fe_meas", "direct:fe_der"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "ready");
    assert_eq!(ok_res["report"]["board_count"], 2);
    assert_eq!(ok_res["report"]["passing_boards"], 2);
    assert_eq!(ok_res["report"]["total_active_nodes"], 3);
    assert_eq!(ok_res["report"]["total_ready_nodes"], 3);
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_res["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU Fleet Executive Rollup")
    );
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Measured degraded (stale node) -> FAIL, zero min.
    let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
    let deg_res = call(
        &core,
        "esp.ui_fleet_executive",
        json!({
            "urls": [format!("http://{deg_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    deg_stop.store(true, Ordering::Relaxed);
    deg_srv.join().unwrap();

    assert_eq!(deg_res["ok"], false);
    assert_eq!(deg_res["verdict"], "degraded");
    assert_eq!(deg_res["report"]["worst_node_id"], "node-s");
    assert_eq!(deg_res["report"]["total_stale_nodes"], 1);
    let deg_raw = serde_json::to_string(&deg_res).unwrap();
    assert!(!deg_raw.contains("\"min") && !deg_raw.contains("_min"));

    // 4. Measured blocked board -> FAIL, zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_blocked");
    let f_res = call(
        &core,
        "esp.ui_fleet_executive",
        json!({
            "urls": [format!("http://{f_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();

    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "blocked");
    assert_eq!(f_res["report"]["worst_node_id"], "node-x");
    assert_eq!(f_res["report"]["floor_fleet_score_permille"], 725);
    assert_eq!(f_res["report"]["worst_latency_us"], 24_600);
    assert_eq!(f_res["report"]["total_fault_events"], 5);
    let f_raw = serde_json::to_string(&f_res).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_ops_health_inspects_measured_derived_degraded_critical_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Fail-closed on empty targets and public IP.
    assert!(call(&core, "esp.ui_ops_health", json!({})).await.is_err());
    let err = call(
        &core,
        "esp.ui_ops_health",
        json!({ "urls": ["http://8.8.8.8/"] }),
    )
    .await
    .unwrap_err();
    assert!(err.0.contains("refusing") || err.0.contains("local"));

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_ready", "/v1/ops/health") => (
                                "200 OK",
                                r#"{"overall":"ready","worst_monitor":"none","active_monitor_mask":15,"ready_count":4,"degraded_count":0,"critical_count":0,"ops_score_permille":1000,"max_throttle_level":0,"total_brownouts":0,"total_net_conflicts":0,"monitors":[{"name":"calib","present":true,"verdict":"ready","detail":42},{"name":"timesync","present":true,"verdict":"ready","detail":18},{"name":"netstack","present":true,"verdict":"ready","detail":0},{"name":"pwrtherm","present":true,"verdict":"ready","detail":0}]}"#,
                            ),
                            ("derived_ready", "/v1/ops/health") => {
                                ("404 Not Found", r#"{"error":"not found"}"#)
                            }
                            ("derived_ready", "/v1/metrics") => (
                                "200 OK",
                                r#"{"fps":45.0,"temp_c":46.0,"clock_sync":{"lock_state":"locked","residual_us":{"max_us":80}},"netstack":{"conflicts":0},"calib":{"reprojection_rms_mpx":120,"converged":true}}"#,
                            ),
                            ("derived_ready", "/v1/health") => ("200 OK", r#"{"status":"ok"}"#),
                            ("derived_ready", "/v1/logs") => ("200 OK", r#"{"lines":[]}"#),
                            ("measured_degraded", "/v1/ops/health") => (
                                "200 OK",
                                r#"{"overall":"degraded","worst_monitor":"netstack","active_monitor_mask":15,"ready_count":3,"degraded_count":1,"critical_count":0,"ops_score_permille":800,"max_throttle_level":0,"total_brownouts":0,"total_net_conflicts":2,"monitors":[{"name":"calib","present":true,"verdict":"ready","detail":42},{"name":"timesync","present":true,"verdict":"ready","detail":18},{"name":"netstack","present":true,"verdict":"degraded","detail":2},{"name":"pwrtherm","present":true,"verdict":"ready","detail":0}]}"#,
                            ),
                            ("measured_critical", "/v1/ops/health") => (
                                "200 OK",
                                r#"{"overall":"critical","worst_monitor":"pwrtherm","active_monitor_mask":15,"ready_count":3,"degraded_count":0,"critical_count":1,"ops_score_permille":550,"max_throttle_level":3,"total_brownouts":2,"total_net_conflicts":0,"monitors":[{"name":"calib","present":true,"verdict":"ready","detail":42},{"name":"timesync","present":true,"verdict":"ready","detail":18},{"name":"netstack","present":true,"verdict":"ready","detail":0},{"name":"pwrtherm","present":true,"verdict":"critical","detail":3}]}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, srv)
    };

    // 2. Measured ready + derived ready via target_keys (PASS, zero min).
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_ready");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_ready");
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "oh_meas", "url": format!("http://{m_addr}/"), "label": "Measured Ops" }),
    )
    .await
    .unwrap();
    call(
        &core,
        "esp.ui_target_add",
        json!({ "id": "oh_der", "url": format!("http://{d_addr}/"), "label": "Derived Ops" }),
    )
    .await
    .unwrap();

    let ok_res = call(
        &core,
        "esp.ui_ops_health",
        json!({
            "target_keys": ["direct:oh_meas", "direct:oh_der"],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "ready");
    assert_eq!(ok_res["report"]["board_count"], 2);
    assert_eq!(ok_res["report"]["passing_boards"], 2);
    assert_eq!(ok_res["report"]["total_active_monitors"], 8);
    assert_eq!(ok_res["report"]["total_ready_monitors"], 8);
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_res["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU 4-Monitor Operations Health")
    );
    let raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));

    // 3. Measured degraded -> FAIL, zero min.
    let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
    let deg_res = call(
        &core,
        "esp.ui_ops_health",
        json!({
            "urls": [format!("http://{deg_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    deg_stop.store(true, Ordering::Relaxed);
    deg_srv.join().unwrap();

    assert_eq!(deg_res["ok"], false);
    assert_eq!(deg_res["verdict"], "degraded");
    assert_eq!(deg_res["report"]["worst_monitor"], "netstack");
    assert_eq!(deg_res["report"]["total_net_conflicts"], 2);
    let deg_raw = serde_json::to_string(&deg_res).unwrap();
    assert!(!deg_raw.contains("\"min") && !deg_raw.contains("_min"));

    // 4. Measured critical -> FAIL, zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_critical");
    let f_res = call(
        &core,
        "esp.ui_ops_health",
        json!({
            "urls": [format!("http://{f_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();

    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "critical");
    assert_eq!(f_res["report"]["worst_monitor"], "pwrtherm");
    assert_eq!(f_res["report"]["floor_ops_score_permille"], 550);
    assert_eq!(f_res["report"]["worst_throttle_level"], 3);
    assert_eq!(f_res["report"]["total_brownouts"], 2);
    let f_raw = serde_json::to_string(&f_res).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_reliability_inspects_measured_derived_degraded_faulted_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Public IP must be rejected fail-closed.
    let err = call(
        &core,
        "esp.ui_reliability",
        json!({ "urls": ["http://8.8.8.8/"] }),
    )
    .await
    .unwrap_err();
    assert!(
        err.0.contains("non-local") || err.0.contains("public") || err.0.contains("local"),
        "unexpected error: {}",
        err.0
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_read_timeout(Some(Duration::from_millis(200)));
                        let mut buf = [0u8; 4096];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_healthy", "/v1/reliability/health") => (
                                200,
                                r#"{"overall":"healthy","worst_monitor":"none","active_monitor_mask":7,"healthy_count":3,"degraded_count":0,"faulted_count":0,"reliability_score_permille":1000,"max_wear_permille":180,"total_rollbacks":0,"total_unexpected_resets":0,"monitors":[{"name":"storage","present":true,"verdict":"healthy","detail":180},{"name":"ota","present":true,"verdict":"healthy","detail":0},{"name":"watchdog","present":true,"verdict":"healthy","detail":0}]}"#,
                            ),
                            ("derived_healthy", "/v1/reliability/health") => {
                                (404, r#"{"error":"not_found"}"#)
                            }
                            ("derived_healthy", "/v1/metrics") => (
                                200,
                                r#"{"fps":45.0,"frames_ok":300,"frames_err":0,"loop_p99_ms":16.5,"loop_max_ms":18.0,"heap_free_bytes":220000,"uptime_s":120,"cpu_temp_c":46.0}"#,
                            ),
                            ("derived_healthy", "/v1/health") => {
                                (200, r#"{"status":"ok","uptime_s":120}"#)
                            }
                            ("derived_healthy", "/v1/logs") => (
                                200,
                                r#"{"lines":["I storage: wear=12%","I ota: slot A verified"]}"#,
                            ),
                            ("measured_degraded", "/v1/reliability/health") => (
                                200,
                                r#"{"overall":"degraded","worst_monitor":"storage","active_monitor_mask":7,"healthy_count":2,"degraded_count":1,"faulted_count":0,"reliability_score_permille":800,"max_wear_permille":860,"total_rollbacks":0,"total_unexpected_resets":0,"monitors":[{"name":"storage","present":true,"verdict":"degraded","detail":860},{"name":"ota","present":true,"verdict":"healthy","detail":0},{"name":"watchdog","present":true,"verdict":"healthy","detail":0}]}"#,
                            ),
                            ("measured_faulted", "/v1/reliability/health") => (
                                200,
                                r#"{"overall":"faulted","worst_monitor":"watchdog","active_monitor_mask":7,"healthy_count":2,"degraded_count":0,"faulted_count":1,"reliability_score_permille":550,"max_wear_permille":210,"total_rollbacks":1,"total_unexpected_resets":2,"monitors":[{"name":"storage","present":true,"verdict":"healthy","detail":210},{"name":"ota","present":true,"verdict":"healthy","detail":1},{"name":"watchdog","present":true,"verdict":"faulted","detail":2}]}"#,
                            ),
                            _ => (404, r#"{"error":"not_found"}"#),
                        };
                        let reason = if status == 200 { "OK" } else { "Not Found" };
                        let resp = format!(
                            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = s.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, handle)
    };

    // 2. Measured healthy + derived healthy -> PASS, zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_healthy");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_healthy");
    let ok_res = call(
        &core,
        "esp.ui_reliability",
        json!({
            "urls": [format!("http://{m_addr}/"), format!("http://{d_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "healthy");
    assert_eq!(ok_res["report"]["board_count"], 2);
    assert_eq!(ok_res["report"]["passing_boards"], 2);
    assert_eq!(ok_res["report"]["total_active_monitors"], 6);
    assert_eq!(ok_res["report"]["total_healthy_monitors"], 6);
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_res["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU 3-Monitor Persistence & Reliability Health")
    );
    let ok_raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));

    // 3. Measured degraded -> FAIL, zero min.
    let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
    let deg_res = call(
        &core,
        "esp.ui_reliability",
        json!({
            "urls": [format!("http://{deg_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    deg_stop.store(true, Ordering::Relaxed);
    deg_srv.join().unwrap();

    assert_eq!(deg_res["ok"], false);
    assert_eq!(deg_res["verdict"], "degraded");
    assert_eq!(deg_res["report"]["worst_monitor"], "storage");
    assert_eq!(deg_res["report"]["worst_wear_permille"], 860);
    let deg_raw = serde_json::to_string(&deg_res).unwrap();
    assert!(!deg_raw.contains("\"min") && !deg_raw.contains("_min"));

    // 4. Measured faulted -> FAIL, zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_faulted");
    let f_res = call(
        &core,
        "esp.ui_reliability",
        json!({
            "urls": [format!("http://{f_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();

    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "faulted");
    assert_eq!(f_res["report"]["worst_monitor"], "watchdog");
    assert_eq!(f_res["report"]["floor_reliability_score_permille"], 550);
    assert_eq!(f_res["report"]["total_rollbacks"], 1);
    assert_eq!(f_res["report"]["total_unexpected_resets"], 2);
    let f_raw = serde_json::to_string(&f_res).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_peripherals_health_inspects_measured_derived_degraded_faulted_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Public IP must be rejected fail-closed.
    let err = call(
        &core,
        "esp.ui_peripherals_health",
        json!({ "urls": ["http://8.8.8.8/"] }),
    )
    .await
    .unwrap_err();
    assert!(
        err.0.contains("non-local") || err.0.contains("public") || err.0.contains("local"),
        "unexpected error: {}",
        err.0
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_read_timeout(Some(Duration::from_millis(200)));
                        let mut buf = [0u8; 4096];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_nominal", "/v1/peripherals/health") => (
                                200,
                                r#"{"overall":"nominal","worst_monitor":"none","active_monitor_mask":7,"nominal_count":3,"degraded_count":0,"faulted_count":0,"peripherals_score_permille":1000,"motion_blur_risk_permille":45,"total_i2c_errors":0,"worst_touch_p99_us":3200,"monitors":[{"name":"imu","present":true,"verdict":"nominal","detail":45},{"name":"touch","present":true,"verdict":"nominal","detail":3200},{"name":"i2c","present":true,"verdict":"nominal","detail":0}]}"#,
                            ),
                            ("derived_nominal", "/v1/peripherals/health") => {
                                (404, r#"{"error":"not_found"}"#)
                            }
                            ("derived_nominal", "/v1/metrics") => (
                                200,
                                r#"{"fps":45.0,"frames_ok":300,"frames_err":0,"loop_p99_ms":16.5,"loop_max_ms":18.0,"heap_free_bytes":220000,"uptime_s":120,"cpu_temp_c":46.0}"#,
                            ),
                            ("derived_nominal", "/v1/health") => {
                                (200, r#"{"status":"ok","uptime_s":120}"#)
                            }
                            ("derived_nominal", "/v1/logs") => (
                                200,
                                r#"{"lines":["I imu: calibrated ok","I touch: ready"]}"#,
                            ),
                            ("measured_degraded", "/v1/peripherals/health") => (
                                200,
                                r#"{"overall":"degraded","worst_monitor":"imu","active_monitor_mask":7,"nominal_count":2,"degraded_count":1,"faulted_count":0,"peripherals_score_permille":800,"motion_blur_risk_permille":340,"total_i2c_errors":0,"worst_touch_p99_us":4200,"monitors":[{"name":"imu","present":true,"verdict":"degraded","detail":340},{"name":"touch","present":true,"verdict":"nominal","detail":4200},{"name":"i2c","present":true,"verdict":"nominal","detail":0}]}"#,
                            ),
                            ("measured_faulted", "/v1/peripherals/health") => (
                                200,
                                r#"{"overall":"faulted","worst_monitor":"i2c","active_monitor_mask":7,"nominal_count":2,"degraded_count":0,"faulted_count":1,"peripherals_score_permille":550,"motion_blur_risk_permille":60,"total_i2c_errors":4,"worst_touch_p99_us":6100,"monitors":[{"name":"imu","present":true,"verdict":"nominal","detail":60},{"name":"touch","present":true,"verdict":"nominal","detail":6100},{"name":"i2c","present":true,"verdict":"faulted","detail":4}]}"#,
                            ),
                            _ => (404, r#"{"error":"not_found"}"#),
                        };
                        let reason = if status == 200 { "OK" } else { "Not Found" };
                        let resp = format!(
                            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = s.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, handle)
    };

    // 2. Measured nominal + derived nominal -> PASS, zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_nominal");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_nominal");
    let ok_res = call(
        &core,
        "esp.ui_peripherals_health",
        json!({
            "urls": [format!("http://{m_addr}/"), format!("http://{d_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "nominal");
    assert_eq!(ok_res["report"]["board_count"], 2);
    assert_eq!(ok_res["report"]["passing_boards"], 2);
    assert_eq!(ok_res["report"]["total_active_monitors"], 6);
    assert_eq!(ok_res["report"]["total_nominal_monitors"], 6);
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_res["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU 3-Monitor Peripherals Health")
    );
    let ok_raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));

    // 3. Measured degraded -> FAIL, zero min.
    let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
    let deg_res = call(
        &core,
        "esp.ui_peripherals_health",
        json!({
            "urls": [format!("http://{deg_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    deg_stop.store(true, Ordering::Relaxed);
    deg_srv.join().unwrap();

    assert_eq!(deg_res["ok"], false);
    assert_eq!(deg_res["verdict"], "degraded");
    assert_eq!(deg_res["report"]["worst_monitor"], "imu");
    assert_eq!(deg_res["report"]["worst_motion_blur_risk_permille"], 340);
    let deg_raw = serde_json::to_string(&deg_res).unwrap();
    assert!(!deg_raw.contains("\"min") && !deg_raw.contains("_min"));

    // 4. Measured faulted -> FAIL, zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_faulted");
    let f_res = call(
        &core,
        "esp.ui_peripherals_health",
        json!({
            "urls": [format!("http://{f_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();

    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "faulted");
    assert_eq!(f_res["report"]["worst_monitor"], "i2c");
    assert_eq!(f_res["report"]["floor_peripherals_score_permille"], 550);
    assert_eq!(f_res["report"]["total_i2c_errors"], 4);
    assert_eq!(f_res["report"]["worst_touch_p99_us"], 6100);
    let f_raw = serde_json::to_string(&f_res).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_full_node_health_inspects_measured_derived_degraded_faulted_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Public IP must be rejected fail-closed.
    let err = call(
        &core,
        "esp.ui_full_node_health",
        json!({ "urls": ["http://8.8.8.8/"] }),
    )
    .await
    .unwrap_err();
    assert!(
        err.0.contains("non-local") || err.0.contains("public") || err.0.contains("local"),
        "unexpected error: {}",
        err.0
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_read_timeout(Some(Duration::from_millis(200)));
                        let mut buf = [0u8; 4096];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_nominal", "/v1/node/full-health") => (
                                200,
                                r#"{"overall":"nominal","worst_domain":"none","active_domain_mask":127,"nominal_count":7,"degraded_count":0,"faulted_count":0,"full_score_permille":1000,"total_faults":0,"domains":[{"name":"vision","present":true,"verdict":"nominal","score_permille":1000},{"name":"media","present":true,"verdict":"nominal","score_permille":1000},{"name":"runtime","present":true,"verdict":"nominal","score_permille":1000},{"name":"platform","present":true,"verdict":"nominal","score_permille":1000},{"name":"ops","present":true,"verdict":"nominal","score_permille":1000},{"name":"reliability","present":true,"verdict":"nominal","score_permille":1000},{"name":"peripherals","present":true,"verdict":"nominal","score_permille":1000}]}"#,
                            ),
                            ("derived_nominal", "/v1/node/full-health") => {
                                (404, r#"{"error":"not_found"}"#)
                            }
                            ("derived_nominal", "/v1/metrics") => (
                                200,
                                r#"{"fps":45.0,"frames_ok":300,"frames_err":0,"loop_p99_ms":16.5,"loop_max_ms":18.0,"heap_free_bytes":220000,"uptime_s":120,"cpu_temp_c":46.0}"#,
                            ),
                            ("derived_nominal", "/v1/health") => {
                                (200, r#"{"status":"ok","uptime_s":120}"#)
                            }
                            ("derived_nominal", "/v1/logs") => {
                                (200, r#"{"lines":["I node: 7 domains healthy"]}"#)
                            }
                            ("measured_degraded", "/v1/node/full-health") => (
                                200,
                                r#"{"overall":"degraded","worst_domain":"ops","active_domain_mask":127,"nominal_count":5,"degraded_count":2,"faulted_count":0,"full_score_permille":760,"total_faults":0,"domains":[{"name":"vision","present":true,"verdict":"degraded","score_permille":860},{"name":"media","present":true,"verdict":"nominal","score_permille":1000},{"name":"runtime","present":true,"verdict":"nominal","score_permille":1000},{"name":"platform","present":true,"verdict":"nominal","score_permille":1000},{"name":"ops","present":true,"verdict":"degraded","score_permille":810},{"name":"reliability","present":true,"verdict":"nominal","score_permille":1000},{"name":"peripherals","present":true,"verdict":"nominal","score_permille":1000}]}"#,
                            ),
                            ("measured_faulted", "/v1/node/full-health") => (
                                200,
                                r#"{"overall":"faulted","worst_domain":"platform","active_domain_mask":127,"nominal_count":6,"degraded_count":0,"faulted_count":1,"full_score_permille":650,"total_faults":3,"domains":[{"name":"vision","present":true,"verdict":"nominal","score_permille":1000},{"name":"media","present":true,"verdict":"nominal","score_permille":1000},{"name":"runtime","present":true,"verdict":"nominal","score_permille":1000},{"name":"platform","present":true,"verdict":"faulted","score_permille":520},{"name":"ops","present":true,"verdict":"nominal","score_permille":1000},{"name":"reliability","present":true,"verdict":"nominal","score_permille":1000},{"name":"peripherals","present":true,"verdict":"nominal","score_permille":1000}]}"#,
                            ),
                            _ => (404, r#"{"error":"not_found"}"#),
                        };
                        let reason = if status == 200 { "OK" } else { "Not Found" };
                        let resp = format!(
                            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = s.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, handle)
    };

    // 2. Measured nominal + derived nominal -> PASS, zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_nominal");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_nominal");
    let ok_res = call(
        &core,
        "esp.ui_full_node_health",
        json!({
            "urls": [format!("http://{m_addr}/"), format!("http://{d_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "nominal");
    assert_eq!(ok_res["report"]["board_count"], 2);
    assert_eq!(ok_res["report"]["passing_boards"], 2);
    assert_eq!(ok_res["report"]["total_active_domains"], 14);
    assert_eq!(ok_res["report"]["total_nominal_domains"], 14);
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_res["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU 7-Domain Full-Node Health")
    );
    let ok_raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));

    // 3. Measured degraded -> FAIL, zero min.
    let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
    let deg_res = call(
        &core,
        "esp.ui_full_node_health",
        json!({
            "urls": [format!("http://{deg_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    deg_stop.store(true, Ordering::Relaxed);
    deg_srv.join().unwrap();

    assert_eq!(deg_res["ok"], false);
    assert_eq!(deg_res["verdict"], "degraded");
    assert_eq!(deg_res["report"]["worst_domain"], "ops");
    assert_eq!(deg_res["report"]["floor_full_score_permille"], 760);
    let deg_raw = serde_json::to_string(&deg_res).unwrap();
    assert!(!deg_raw.contains("\"min") && !deg_raw.contains("_min"));

    // 4. Measured faulted -> FAIL, zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_faulted");
    let f_res = call(
        &core,
        "esp.ui_full_node_health",
        json!({
            "urls": [format!("http://{f_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();

    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "faulted");
    assert_eq!(f_res["report"]["worst_domain"], "platform");
    assert_eq!(f_res["report"]["floor_full_score_permille"], 650);
    assert_eq!(f_res["report"]["floor_domain_score_permille"], 520);
    assert_eq!(f_res["report"]["total_faults"], 3);
    let f_raw = serde_json::to_string(&f_res).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_full_fleet_health_inspects_measured_derived_degraded_faulted_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Public IP must be rejected fail-closed.
    let err = call(
        &core,
        "esp.ui_full_fleet_health",
        json!({ "urls": ["http://8.8.8.8/"] }),
    )
    .await
    .unwrap_err();
    assert!(
        err.0.contains("non-local") || err.0.contains("public") || err.0.contains("local"),
        "unexpected error: {}",
        err.0
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_read_timeout(Some(Duration::from_millis(200)));
                        let mut buf = [0u8; 4096];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_nominal", "/v1/fleet/full-health") => (
                                200,
                                r#"{"overall":"nominal","worst_node_id":"none","worst_domain":"none","now_ms":42000,"total_nodes":3,"nominal_nodes":3,"degraded_nodes":0,"faulted_nodes":0,"stale_nodes":0,"fleet_full_score_permille":1000,"total_fleet_faults":0,"union_active_domain_mask":127,"domain_capacity":7}"#,
                            ),
                            ("derived_nominal", "/v1/fleet/full-health") => {
                                (404, r#"{"error":"not_found"}"#)
                            }
                            ("derived_nominal", "/v1/metrics") => (
                                200,
                                r#"{"fps":45.0,"frames_ok":300,"frames_err":0,"loop_p99_ms":16.5,"loop_max_ms":18.0,"heap_free_bytes":220000,"uptime_s":120,"cpu_temp_c":46.0}"#,
                            ),
                            ("derived_nominal", "/v1/health") => {
                                (200, r#"{"status":"ok","uptime_s":120}"#)
                            }
                            ("derived_nominal", "/v1/logs") => {
                                (200, r#"{"lines":["I node: 7 domains healthy"]}"#)
                            }
                            ("measured_degraded", "/v1/fleet/full-health") => (
                                200,
                                r#"{"overall":"degraded","worst_node_id":"cam_02","worst_domain":"ops","now_ms":51000,"total_nodes":2,"nominal_nodes":1,"degraded_nodes":1,"faulted_nodes":0,"stale_nodes":0,"fleet_full_score_permille":880,"total_fleet_faults":0,"union_active_domain_mask":127,"domain_capacity":7}"#,
                            ),
                            ("measured_faulted", "/v1/fleet/full-health") => (
                                200,
                                r#"{"overall":"faulted","worst_node_id":"cam_03","worst_domain":"platform","now_ms":55000,"total_nodes":2,"nominal_nodes":1,"degraded_nodes":0,"faulted_nodes":1,"stale_nodes":0,"fleet_full_score_permille":650,"total_fleet_faults":3,"union_active_domain_mask":127,"domain_capacity":7}"#,
                            ),
                            _ => (404, r#"{"error":"not_found"}"#),
                        };
                        let reason = if status == 200 { "OK" } else { "Not Found" };
                        let resp = format!(
                            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = s.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, handle)
    };

    // 2. Measured nominal + derived nominal -> PASS, zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_nominal");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_nominal");
    let ok_res = call(
        &core,
        "esp.ui_full_fleet_health",
        json!({
            "urls": [format!("http://{m_addr}/"), format!("http://{d_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "nominal");
    assert_eq!(ok_res["report"]["board_count"], 2);
    assert_eq!(ok_res["report"]["passing_boards"], 2);
    assert_eq!(ok_res["report"]["total_nodes"], 4);
    assert_eq!(ok_res["report"]["total_nominal_nodes"], 4);
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_res["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU 7-Domain Full-Fleet Health")
    );
    let ok_raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));

    // 3. Measured degraded -> FAIL, zero min.
    let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
    let deg_res = call(
        &core,
        "esp.ui_full_fleet_health",
        json!({
            "urls": [format!("http://{deg_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    deg_stop.store(true, Ordering::Relaxed);
    deg_srv.join().unwrap();

    assert_eq!(deg_res["ok"], false);
    assert_eq!(deg_res["verdict"], "degraded");
    assert_eq!(deg_res["report"]["worst_node_id"], "cam_02");
    assert_eq!(deg_res["report"]["worst_domain"], "ops");
    assert_eq!(deg_res["report"]["floor_fleet_full_score_permille"], 880);
    let deg_raw = serde_json::to_string(&deg_res).unwrap();
    assert!(!deg_raw.contains("\"min") && !deg_raw.contains("_min"));

    // 4. Measured faulted -> FAIL, zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_faulted");
    let f_res = call(
        &core,
        "esp.ui_full_fleet_health",
        json!({
            "urls": [format!("http://{f_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();

    assert_eq!(f_res["ok"], false);
    assert_eq!(f_res["verdict"], "faulted");
    assert_eq!(f_res["report"]["worst_node_id"], "cam_03");
    assert_eq!(f_res["report"]["worst_domain"], "platform");
    assert_eq!(f_res["report"]["floor_fleet_full_score_permille"], 650);
    assert_eq!(f_res["report"]["total_fleet_faults"], 3);
    let f_raw = serde_json::to_string(&f_res).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_vision_pacing_inspects_measured_derived_tight_slipping_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Public IP must be rejected fail-closed.
    let err = call(
        &core,
        "esp.ui_vision_pacing",
        json!({ "urls": ["http://8.8.8.8/"], "timeout_ms": 1000 }),
    )
    .await
    .unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("non-local") || msg.contains("public") || msg.contains("local"),
        "unexpected error: {msg}"
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_locked", "/v1/vision/pacing-receipt") => (
                                200,
                                r#"{"endpoint":"/v1/vision/pacing-receipt","overall":"locked","active_mask":3,"current_vts":1200,"current_period_us":33333,"recommended_action":"hold","recommended_vts":1200,"dominant_stage_tag":"det","worst_spike_stage_tag":"","loop_p99_us":18000,"loop_max_us":19500,"det_p99_us":8500,"det_max_us":9800,"headroom_us":15333,"spike_frame_count":0}"#,
                            ),
                            ("derived_locked", "/v1/metrics") => (
                                200,
                                r#"{"vision":{"fps":45.0,"loop_p99_us":14000,"loop_max_us":15500,"det_p99_us":7200,"det_max_us":8400}}"#,
                            ),
                            ("derived_locked", "/v1/health") => {
                                (200, r#"{"ok":true,"uptime_ms":123456}"#)
                            }
                            ("derived_locked", "/v1/logs") => {
                                (200, r#"{"lines":["vision: nominal"]}"#)
                            }
                            ("measured_tight", "/v1/vision/pacing-receipt") => (
                                200,
                                r#"{"endpoint":"/v1/vision/pacing-receipt","overall":"headroom_tight","active_mask":3,"current_vts":1200,"current_period_us":33333,"recommended_action":"hold","recommended_vts":1200,"dominant_stage_tag":"quad","worst_spike_stage_tag":"det","loop_p99_us":32000,"loop_max_us":33000,"det_p99_us":11000,"det_max_us":11500,"headroom_us":1333,"spike_frame_count":0}"#,
                            ),
                            ("measured_slipping", "/v1/vision/pacing-receipt") => (
                                200,
                                r#"{"endpoint":"/v1/vision/pacing-receipt","overall":"slipping","active_mask":3,"current_vts":1200,"current_period_us":33333,"recommended_action":"back_off","recommended_vts":1344,"dominant_stage_tag":"det","worst_spike_stage_tag":"det","loop_p99_us":38000,"loop_max_us":42000,"det_p99_us":15000,"det_max_us":18500,"headroom_us":-4667,"spike_frame_count":4}"#,
                            ),
                            _ => (404, r#"{"error":"not_found"}"#),
                        };
                        let reason = if status == 200 { "OK" } else { "Not Found" };
                        let resp = format!(
                            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = s.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, handle)
    };

    // 2. Measured locked + derived locked -> PASS, zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_locked");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_locked");
    let ok_res = call(
        &core,
        "esp.ui_vision_pacing",
        json!({
            "urls": [format!("http://{m_addr}/"), format!("http://{d_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "locked");
    assert_eq!(ok_res["report"]["board_count"], 2);
    assert_eq!(ok_res["report"]["passing_boards"], 2);
    assert_eq!(ok_res["report"]["worst_action"], "hold");
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_res["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU Vision Pacing Receipt")
    );
    let ok_raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));

    // 3. Measured headroom_tight -> FAIL, zero min.
    let (t_addr, t_stop, t_srv) = spawn_mock("measured_tight");
    let t_res = call(
        &core,
        "esp.ui_vision_pacing",
        json!({
            "urls": [format!("http://{t_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    t_stop.store(true, Ordering::Relaxed);
    t_srv.join().unwrap();

    assert_eq!(t_res["ok"], false);
    assert_eq!(t_res["verdict"], "headroom_tight");
    assert_eq!(t_res["report"]["floor_headroom_us"], 1333);
    let t_raw = serde_json::to_string(&t_res).unwrap();
    assert!(!t_raw.contains("\"min") && !t_raw.contains("_min"));

    // 4. Measured slipping + back_off -> FAIL, zero min.
    let (s_addr, s_stop, s_srv) = spawn_mock("measured_slipping");
    let s_res = call(
        &core,
        "esp.ui_vision_pacing",
        json!({
            "urls": [format!("http://{s_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    s_stop.store(true, Ordering::Relaxed);
    s_srv.join().unwrap();

    assert_eq!(s_res["ok"], false);
    assert_eq!(s_res["verdict"], "slipping");
    assert_eq!(s_res["report"]["worst_action"], "back_off");
    assert_eq!(s_res["report"]["floor_headroom_us"], -4667);
    assert_eq!(s_res["report"]["total_spike_frames"], 4);
    let s_raw = serde_json::to_string(&s_res).unwrap();
    assert!(!s_raw.contains("\"min") && !s_raw.contains("_min"));
}

#[tokio::test]
async fn esp_ui_compute_efficiency_inspects_measured_derived_bottlenecked_saturated_and_rejects_public()
 {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let core = Core::open_with_parts(
        Options::new(Some(Dirs::under(dir.path())), Mode::Sim),
        Parts::default(),
    )
    .await;

    // 1. Public IP must be rejected fail-closed.
    let err = call(
        &core,
        "esp.ui_compute_efficiency",
        json!({ "urls": ["http://8.8.8.8/"], "timeout_ms": 1000 }),
    )
    .await
    .unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("non-local") || msg.contains("public") || msg.contains("local"),
        "unexpected error: {msg}"
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_optimal", "/v1/runtime/compute-efficiency") => (
                                200,
                                r#"{"endpoint":"/v1/runtime/compute-efficiency","overall":"optimal","active_mask":3,"compute_efficiency_score_permille":1000,"actual_bus_mode":"quad","actual_flash_mhz":80,"xip_stall_p99_us":120,"xip_stall_max_us":180,"core0_util_p99_permille":520,"core1_util_p99_permille":490,"imbalance_max_permille":70,"barrier_wait_p99_us":220,"primary_bottleneck_tag":"none"}"#,
                            ),
                            ("derived_optimal", "/v1/metrics") => (
                                200,
                                r#"{"runtime":{"flash_bus_mode":"quad","flash_mhz":80,"xip_stall_p99_us":95,"xip_stall_max_us":140,"core0_util_p99_permille":480,"core1_util_p99_permille":460,"barrier_wait_p99_us":190}}"#,
                            ),
                            ("derived_optimal", "/v1/health") => {
                                (200, r#"{"ok":true,"uptime_ms":123456}"#)
                            }
                            ("derived_optimal", "/v1/logs") => {
                                (200, r#"{"lines":["runtime: nominal"]}"#)
                            }
                            ("measured_bottlenecked", "/v1/runtime/compute-efficiency") => (
                                200,
                                r#"{"endpoint":"/v1/runtime/compute-efficiency","overall":"bottlenecked","active_mask":3,"compute_efficiency_score_permille":750,"actual_bus_mode":"dual","actual_flash_mhz":40,"xip_stall_p99_us":320,"xip_stall_max_us":450,"core0_util_p99_permille":600,"core1_util_p99_permille":540,"imbalance_max_permille":110,"barrier_wait_p99_us":300,"primary_bottleneck_tag":"xip_bus"}"#,
                            ),
                            ("measured_saturated", "/v1/runtime/compute-efficiency") => (
                                200,
                                r#"{"endpoint":"/v1/runtime/compute-efficiency","overall":"saturated","active_mask":3,"compute_efficiency_score_permille":600,"actual_bus_mode":"quad","actual_flash_mhz":80,"xip_stall_p99_us":210,"xip_stall_max_us":310,"core0_util_p99_permille":950,"core1_util_p99_permille":620,"imbalance_max_permille":330,"barrier_wait_p99_us":1450,"primary_bottleneck_tag":"core_sat"}"#,
                            ),
                            _ => (404, r#"{"error":"not_found"}"#),
                        };
                        let reason = if status == 200 { "OK" } else { "Not Found" };
                        let resp = format!(
                            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = s.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, handle)
    };

    // 2. Measured optimal + derived optimal -> PASS, zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_optimal");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_optimal");
    let ok_res = call(
        &core,
        "esp.ui_compute_efficiency",
        json!({
            "urls": [format!("http://{m_addr}/"), format!("http://{d_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(ok_res["ok"], true);
    assert_eq!(ok_res["verdict"], "optimal");
    assert_eq!(ok_res["report"]["board_count"], 2);
    assert_eq!(ok_res["report"]["passing_boards"], 2);
    assert_eq!(ok_res["report"]["floor_score_permille"], 1000);
    assert_eq!(ok_res["report"]["floor_bus_mode"], "quad");
    assert_eq!(ok_res["report"]["floor_flash_mhz"], 80);
    assert_eq!(ok_res["report"]["primary_bottleneck_tag"], "none");
    assert_eq!(ok_res["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_res["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_res["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU Compute Efficiency")
    );
    let ok_raw = serde_json::to_string(&ok_res).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));

    // 3. Measured bottlenecked (dual @ 40 MHz / xip_bus) -> FAIL, zero min.
    let (b_addr, b_stop, b_srv) = spawn_mock("measured_bottlenecked");
    let b_res = call(
        &core,
        "esp.ui_compute_efficiency",
        json!({
            "urls": [format!("http://{b_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    b_stop.store(true, Ordering::Relaxed);
    b_srv.join().unwrap();

    assert_eq!(b_res["ok"], false);
    assert_eq!(b_res["verdict"], "bottlenecked");
    assert_eq!(b_res["report"]["floor_bus_mode"], "dual");
    assert_eq!(b_res["report"]["floor_flash_mhz"], 40);
    assert_eq!(b_res["report"]["primary_bottleneck_tag"], "xip_bus");
    let b_raw = serde_json::to_string(&b_res).unwrap();
    assert!(!b_raw.contains("\"min") && !b_raw.contains("_min"));

    // 4. Measured saturated (core_sat) -> FAIL, zero min.
    let (s_addr, s_stop, s_srv) = spawn_mock("measured_saturated");
    let s_res = call(
        &core,
        "esp.ui_compute_efficiency",
        json!({
            "urls": [format!("http://{s_addr}/")],
            "timeout_ms": 1500
        }),
    )
    .await
    .unwrap();
    s_stop.store(true, Ordering::Relaxed);
    s_srv.join().unwrap();

    assert_eq!(s_res["ok"], false);
    assert_eq!(s_res["verdict"], "saturated");
    assert_eq!(s_res["report"]["primary_bottleneck_tag"], "core_sat");
    assert_eq!(s_res["report"]["worst_core_util_p99_permille"], 950);
    assert_eq!(s_res["report"]["worst_barrier_wait_p99_us"], 1450);
    let s_raw = serde_json::to_string(&s_res).unwrap();
    assert!(!s_raw.contains("\"min") && !s_raw.contains("_min"));
}
