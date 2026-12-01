//! Integration tests for `atlas-next esp ls|info|flash|watch|recover` using injected fakes.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use atlas_espressif::{
    CommandOutput, ESPRESSIF_VID, EspError, EspflashRunner, FLASH_MANIFEST_FILE,
    FLASH_MANIFEST_FORMAT, FLASH_MANIFEST_VERSION, FlashImageEntry, FlashManifest, PortSource,
    SerialPortInfo, UsbMatch, crc32c,
};
use atlas_next::{Env, execute};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Debug)]
struct FakePorts(Vec<SerialPortInfo>);

impl PortSource for FakePorts {
    fn list_usb_serial_ports(&self) -> Result<Vec<SerialPortInfo>, EspError> {
        Ok(self.0.clone())
    }
}

#[derive(Debug)]
struct FakeRunner {
    calls: Mutex<Vec<Vec<String>>>,
    responses: Mutex<Vec<Result<CommandOutput, EspError>>>,
}

impl FakeRunner {
    fn new(responses: Vec<Result<CommandOutput, EspError>>) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            responses: Mutex::new(responses),
        }
    }

    fn calls(&self) -> Vec<Vec<String>> {
        self.calls.lock().unwrap().clone()
    }
}

impl EspflashRunner for FakeRunner {
    fn run(&self, args: &[String]) -> Result<CommandOutput, EspError> {
        self.calls.lock().unwrap().push(args.to_vec());
        self.responses.lock().unwrap().remove(0)
    }
}

fn sample_ports() -> Arc<FakePorts> {
    Arc::new(FakePorts(vec![
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM2"),
            vid: ESPRESSIF_VID,
            pid: 0x1001,
            serial: Some("CC:68:C7:15:57:30".into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: Some("1-3.1".into()),
        },
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM9"),
            vid: 0x1a86,
            pid: 0x55d2,
            serial: Some("BENCH0001".into()),
            product: Some("USB Dual_Serial".into()),
            usb_port: Some("1-3.2".into()),
        },
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM6"),
            vid: 0x1a86,
            pid: 0x55d3,
            serial: Some("BRIDGE777".into()),
            product: Some("USB Single Serial".into()),
            usb_port: Some("1-3.3".into()),
        },
    ]))
}

fn make_manifest_tree(tag: &[u8], chip: &str) -> (tempfile::TempDir, PathBuf) {
    let payload = atlas_espressif::synthetic_esp_merged(chip, tag);
    let dir = tempfile::tempdir().unwrap();
    let img_dir = dir.path().join("images");
    std::fs::create_dir_all(&img_dir).unwrap();
    std::fs::write(img_dir.join("app.bin"), &payload).unwrap();

    let sha: String = Sha256::digest(&payload)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let manifest = FlashManifest {
        format: FLASH_MANIFEST_FORMAT.into(),
        version: FLASH_MANIFEST_VERSION,
        product: "sample-fleet".into(),
        image_count: 1,
        images: vec![FlashImageEntry {
            name: "sample-node".into(),
            chip: Some(chip.into()),
            target_triple: Some("riscv32imac-unknown-none-elf".into()),
            image_format: "esp-merged".into(),
            flash_offset_hex: "0x0".into(),
            image_path: "images/app.bin".into(),
            size_bytes: payload.len() as u64,
            sha256: sha,
            crc32c: format!("{:08x}", crc32c(&payload)),
            flash_size: Some("4mb".into()),
            flash_mode: Some("dio".into()),
            flash_freq: Some("40mhz".into()),
            baud: Some(460_800),
            usb_match: vec![UsbMatch {
                vid: "0x303a".into(),
                pid: "0x1001".into(),
            }],
        }],
    };
    let path = dir.path().join(FLASH_MANIFEST_FILE);
    std::fs::write(&path, serde_json::to_string_pretty(&manifest).unwrap()).unwrap();
    (dir, path)
}

fn words(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_owned).collect()
}

#[tokio::test]
async fn esp_ls_lists_only_303a_by_default_and_honors_exact_allow_usb() {
    let mut env = Env::new(None);
    env.esp_ports = Some(sample_ports());

    let mut out = Vec::new();
    let code = execute(&words("esp ls --json"), &env, &mut out).await;
    assert_eq!(code, 0);
    let doc: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(doc["count"], 1);
    assert_eq!(doc["devices"][0]["path"], "/dev/ttyACM2");

    let mut out2 = Vec::new();
    let code2 = execute(
        &words("esp ls --allow-usb 1a86:55d3:BRIDGE777 --json"),
        &env,
        &mut out2,
    )
    .await;
    assert_eq!(code2, 0);
    let doc2: Value = serde_json::from_slice(&out2).unwrap();
    assert_eq!(doc2["count"], 2);
}

#[tokio::test]
async fn esp_info_refuses_unapproved_port_and_probes_allowed_port() {
    let runner = Arc::new(FakeRunner::new(vec![Ok(CommandOutput {
        status_code: Some(0),
        stdout: "Chip type: esp32c5 (revision v1.2)\nCrystal frequency: 48 MHz\nFlash size: 4MB\nMAC address: cc:68:c7:15:57:30\n".into(),
        stderr: String::new(),
    })]));
    let mut env = Env::new(None);
    env.esp_ports = Some(sample_ports());
    env.esp_runner = Some(runner.clone());

    // Refuses 1a86:55d2 without ever invoking espflash.
    let mut blocked = Vec::new();
    let code = execute(
        &words("esp info --port /dev/ttyACM9 --json"),
        &env,
        &mut blocked,
    )
    .await;
    assert_eq!(code, 1);
    assert!(runner.calls().is_empty());
    let err_doc: Value = serde_json::from_slice(&blocked).unwrap();
    assert_eq!(err_doc["ok"], false);

    // Succeeds on 303a:1001.
    let mut ok = Vec::new();
    let code = execute(&words("esp info --json"), &env, &mut ok).await;
    assert_eq!(code, 0);
    let doc: Value = serde_json::from_slice(&ok).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["board_info"]["chip"], "esp32c5");
    assert_eq!(runner.calls().len(), 1);
}

#[tokio::test]
async fn esp_flash_manifest_verifies_dry_run_and_executes_and_rejects_tamper() {
    let (dir, manifest_path) = make_manifest_tree(b"verified-merged-image", "esp32c5");
    let runner = Arc::new(FakeRunner::new(vec![Ok(CommandOutput {
        status_code: Some(0),
        stdout: "Flashing has completed!".into(),
        stderr: String::new(),
    })]));
    let mut env = Env::new(None);
    env.esp_ports = Some(sample_ports());
    env.esp_runner = Some(runner.clone());

    // Dry-run verifies the manifest and invokes zero espflash commands.
    let mut dry = Vec::new();
    let args = vec![
        "esp".into(),
        "flash".into(),
        "--manifest".into(),
        manifest_path.display().to_string(),
        "--dry-run".into(),
        "--json".into(),
    ];
    let code = execute(&args, &env, &mut dry).await;
    assert_eq!(code, 0);
    assert!(runner.calls().is_empty());
    let dry_doc: Value = serde_json::from_slice(&dry).unwrap();
    assert_eq!(dry_doc["dry_run"], true);
    assert_eq!(dry_doc["chip"], "esp32c5");
    assert_eq!(dry_doc["offset"], "0x0");

    // Live flash (against fake runner) invokes espflash write-bin with manifest baud & offset.
    let mut live = Vec::new();
    let live_args = vec![
        "esp".into(),
        "flash".into(),
        "--manifest".into(),
        manifest_path.display().to_string(),
        "--image".into(),
        "sample-node".into(),
        "--json".into(),
    ];
    let code = execute(&live_args, &env, &mut live).await;
    assert_eq!(code, 0);
    let calls = runner.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0][0], "write-bin");
    assert!(calls[0].windows(2).any(|w| w == ["--baud", "460800"]));

    // Tampering with the binary fails closed BEFORE touching espflash.
    std::fs::write(dir.path().join("images/app.bin"), b"tampered-merged-image").unwrap();
    let mut bad = Vec::new();
    let code = execute(&live_args, &env, &mut bad).await;
    assert_eq!(code, 1);
    assert_eq!(runner.calls().len(), 1);
}

#[tokio::test]
async fn esp_recover_runs_erase_then_write_and_surfaces_manual_boot_on_sync_fail() {
    let (_dir, manifest_path) = make_manifest_tree(b"recovery-image", "esp32c5");
    let runner = Arc::new(FakeRunner::new(vec![
        Ok(CommandOutput {
            status_code: Some(0),
            stdout: "Erased".into(),
            stderr: String::new(),
        }),
        Ok(CommandOutput {
            status_code: Some(0),
            stdout: "Flashed".into(),
            stderr: String::new(),
        }),
        Ok(CommandOutput {
            status_code: Some(1),
            stdout: String::new(),
            stderr: "Error: Failed to connect: timed out waiting for packet header".into(),
        }),
    ]));
    let mut env = Env::new(None);
    env.esp_ports = Some(sample_ports());
    env.esp_runner = Some(runner.clone());

    let args = vec![
        "esp".into(),
        "recover".into(),
        "--manifest".into(),
        manifest_path.display().to_string(),
        "--json".into(),
    ];
    let mut ok = Vec::new();
    assert_eq!(execute(&args, &env, &mut ok).await, 0);
    assert_eq!(runner.calls().len(), 2);
    assert_eq!(runner.calls()[0][0], "erase-flash");
    assert_eq!(runner.calls()[1][0], "write-bin");

    // Next attempt hits a simulated sync timeout -> JSON marks retryable + needs_manual_boot.
    let mut sync_fail = Vec::new();
    assert_eq!(execute(&args, &env, &mut sync_fail).await, 1);
    let doc: Value = serde_json::from_slice(&sync_fail).unwrap();
    assert_eq!(doc["retryable"], true);
    assert_eq!(doc["needs_manual_boot"], true);
}

#[tokio::test]
async fn esp_verify_checks_multi_image_manifest_sha256sums_and_plans_deterministically() {
    let dir = tempfile::tempdir().unwrap();
    let img_dir = dir.path().join("images");
    std::fs::create_dir_all(&img_dir).unwrap();
    let p1 = atlas_espressif::synthetic_esp_merged("esp32c5", b"native-node-image");
    let p2 = atlas_espressif::synthetic_esp_merged("esp32p4", b"bridge-node-image");
    std::fs::write(img_dir.join("native.bin"), &p1).unwrap();
    std::fs::write(img_dir.join("bridge.bin"), &p2).unwrap();

    let sha = |b: &[u8]| -> String {
        Sha256::digest(b)
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect()
    };
    let manifest = FlashManifest {
        format: FLASH_MANIFEST_FORMAT.into(),
        version: FLASH_MANIFEST_VERSION,
        product: "sample-fleet".into(),
        image_count: 2,
        images: vec![
            FlashImageEntry {
                name: "native-node".into(),
                chip: Some("esp32c5".into()),
                target_triple: Some("riscv32imac-unknown-none-elf".into()),
                image_format: "esp-merged".into(),
                flash_offset_hex: "0x0".into(),
                image_path: "images/native.bin".into(),
                size_bytes: p1.len() as u64,
                sha256: sha(&p1),
                crc32c: format!("{:08x}", crc32c(&p1)),
                flash_size: Some("4mb".into()),
                flash_mode: Some("dio".into()),
                flash_freq: Some("40mhz".into()),
                baud: None,
                usb_match: vec![UsbMatch {
                    vid: "0x303a".into(),
                    pid: "0x1001".into(),
                }],
            },
            FlashImageEntry {
                name: "bridge-node".into(),
                chip: Some("esp32p4".into()),
                target_triple: Some("riscv32imafc-unknown-none-elf".into()),
                image_format: "esp-merged".into(),
                flash_offset_hex: "0x0".into(),
                image_path: "images/bridge.bin".into(),
                size_bytes: p2.len() as u64,
                sha256: sha(&p2),
                crc32c: format!("{:08x}", crc32c(&p2)),
                flash_size: Some("32mb".into()),
                flash_mode: Some("dio".into()),
                flash_freq: Some("40mhz".into()),
                baud: Some(460_800),
                usb_match: vec![UsbMatch {
                    vid: "0x1a86".into(),
                    pid: "0x55d3".into(),
                }],
            },
        ],
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
    let manifest_path = dir.path().join(FLASH_MANIFEST_FILE);
    std::fs::write(&manifest_path, &manifest_bytes).unwrap();
    let sums = format!(
        "{}  {}\n{}  images/native.bin\n{}  images/bridge.bin\n",
        sha(&manifest_bytes),
        FLASH_MANIFEST_FILE,
        sha(&p1),
        sha(&p2),
    );
    std::fs::write(dir.path().join(atlas_espressif::SHA256SUMS_FILE), sums).unwrap();

    let mut env = Env::new(None);
    env.esp_ports = Some(sample_ports());

    // Without --allow-usb: native matches 1-to-1, bridge is unmatched.
    let mut out1 = Vec::new();
    let code1 = execute(
        &[
            "esp".into(),
            "verify".into(),
            "--manifest".into(),
            manifest_path.display().to_string(),
            "--require-sha256sums".into(),
            "--json".into(),
        ],
        &env,
        &mut out1,
    )
    .await;
    assert_eq!(code1, 0);
    let doc1: Value = serde_json::from_slice(&out1).unwrap();
    assert_eq!(doc1["ok"], true);
    assert_eq!(doc1["plan"]["sha256sums_verified"], true);
    assert_eq!(doc1["plan"]["matched_count"], 1);
    assert_eq!(doc1["plan"]["unmatched_count"], 1);
    assert_eq!(doc1["plan"]["ready"], false);

    // With exact --allow-usb for bridge: both match uniquely, ready == true.
    let mut out2 = Vec::new();
    let code2 = execute(
        &[
            "esp".into(),
            "verify".into(),
            "--manifest".into(),
            manifest_path.display().to_string(),
            "--require-sha256sums".into(),
            "--allow-usb".into(),
            "1a86:55d3:BRIDGE777".into(),
            "--json".into(),
        ],
        &env,
        &mut out2,
    )
    .await;
    assert_eq!(code2, 0);
    let doc2: Value = serde_json::from_slice(&out2).unwrap();
    assert_eq!(doc2["plan"]["ready"], true);
    assert_eq!(doc2["plan"]["matched_count"], 2);

    // Tampering with SHA256SUMS fails closed.
    std::fs::write(
        dir.path().join(atlas_espressif::SHA256SUMS_FILE),
        "0000000000000000000000000000000000000000000000000000000000000000  flash-manifest.json\n",
    )
    .unwrap();
    let mut out3 = Vec::new();
    let code3 = execute(
        &[
            "esp".into(),
            "verify".into(),
            "--manifest".into(),
            manifest_path.display().to_string(),
            "--require-sha256sums".into(),
            "--json".into(),
        ],
        &env,
        &mut out3,
    )
    .await;
    assert_eq!(code3, 1);
}

#[tokio::test]
async fn esp_fleet_flash_loads_bindings_json_refuses_unready_and_flashes_ready() {
    let dir = tempfile::tempdir().unwrap();
    let img_dir = dir.path().join("images");
    std::fs::create_dir_all(&img_dir).unwrap();
    let p1 = atlas_espressif::synthetic_esp_merged("esp32c5", b"native-node-image");
    let p2 = atlas_espressif::synthetic_esp_merged("esp32p4", b"bridge-node-image");
    std::fs::write(img_dir.join("native.bin"), &p1).unwrap();
    std::fs::write(img_dir.join("bridge.bin"), &p2).unwrap();

    let sha = |b: &[u8]| -> String {
        Sha256::digest(b)
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect()
    };
    let manifest = FlashManifest {
        format: FLASH_MANIFEST_FORMAT.into(),
        version: FLASH_MANIFEST_VERSION,
        product: "sample-fleet".into(),
        image_count: 2,
        images: vec![
            FlashImageEntry {
                name: "native-node".into(),
                chip: Some("esp32c5".into()),
                target_triple: Some("riscv32imac-unknown-none-elf".into()),
                image_format: "esp-merged".into(),
                flash_offset_hex: "0x0".into(),
                image_path: "images/native.bin".into(),
                size_bytes: p1.len() as u64,
                sha256: sha(&p1),
                crc32c: format!("{:08x}", crc32c(&p1)),
                flash_size: Some("4mb".into()),
                flash_mode: Some("dio".into()),
                flash_freq: Some("40mhz".into()),
                baud: None,
                usb_match: vec![UsbMatch {
                    vid: "0x303a".into(),
                    pid: "0x1001".into(),
                }],
            },
            FlashImageEntry {
                name: "bridge-node".into(),
                chip: Some("esp32p4".into()),
                target_triple: Some("riscv32imafc-unknown-none-elf".into()),
                image_format: "esp-merged".into(),
                flash_offset_hex: "0x0".into(),
                image_path: "images/bridge.bin".into(),
                size_bytes: p2.len() as u64,
                sha256: sha(&p2),
                crc32c: format!("{:08x}", crc32c(&p2)),
                flash_size: Some("32mb".into()),
                flash_mode: Some("dio".into()),
                flash_freq: Some("40mhz".into()),
                baud: Some(460_800),
                usb_match: vec![UsbMatch {
                    vid: "0x1a86".into(),
                    pid: "0x55d3".into(),
                }],
            },
        ],
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
    let manifest_path = dir.path().join(FLASH_MANIFEST_FILE);
    std::fs::write(&manifest_path, &manifest_bytes).unwrap();
    let sums = format!(
        "{}  {}\n{}  images/native.bin\n{}  images/bridge.bin\n",
        sha(&manifest_bytes),
        FLASH_MANIFEST_FILE,
        sha(&p1),
        sha(&p2),
    );
    std::fs::write(dir.path().join(atlas_espressif::SHA256SUMS_FILE), sums).unwrap();

    let bindings_path = dir.path().join("bindings.json");
    std::fs::write(
        &bindings_path,
        r#"{
            "format": "atlas.esp-bindings",
            "version": 1,
            "allow_usb": ["1a86:55d3:BRIDGE777"],
            "bindings": {
                "CC:68:C7:15:57:30": "native-node"
            }
        }"#,
    )
    .unwrap();

    let runner = Arc::new(FakeRunner::new(vec![
        Ok(CommandOutput {
            status_code: Some(0),
            stdout: "flashed native".into(),
            stderr: String::new(),
        }),
        Ok(CommandOutput {
            status_code: Some(0),
            stdout: "flashed bridge".into(),
            stderr: String::new(),
        }),
    ]));
    let mut env = Env::new(None);
    env.esp_ports = Some(sample_ports());
    env.esp_runner = Some(runner.clone());

    // Without --bindings: bridge-node is unmatched -> fleet-flash refuses with zero espflash calls!
    let mut refused = Vec::new();
    let rc_refused = execute(
        &[
            "esp".into(),
            "fleet-flash".into(),
            "--manifest".into(),
            manifest_path.display().to_string(),
            "--require-sha256sums".into(),
            "--json".into(),
        ],
        &env,
        &mut refused,
    )
    .await;
    assert_eq!(rc_refused, 1);
    assert!(runner.calls().is_empty());

    // With --bindings + --dry-run: ready == true, zero espflash calls.
    let mut dry = Vec::new();
    let rc_dry = execute(
        &[
            "esp".into(),
            "fleet-flash".into(),
            "--manifest".into(),
            manifest_path.display().to_string(),
            "--bindings".into(),
            bindings_path.display().to_string(),
            "--require-sha256sums".into(),
            "--dry-run".into(),
            "--json".into(),
        ],
        &env,
        &mut dry,
    )
    .await;
    assert_eq!(rc_dry, 0);
    assert!(runner.calls().is_empty());
    let dry_doc: Value = serde_json::from_slice(&dry).unwrap();
    assert_eq!(dry_doc["plan"]["ready"], true);

    // Live fleet-flash (against fake runner): invokes write-bin twice in deterministic order.
    let mut live = Vec::new();
    let rc_live = execute(
        &[
            "esp".into(),
            "fleet-flash".into(),
            "--manifest".into(),
            manifest_path.display().to_string(),
            "--bindings".into(),
            bindings_path.display().to_string(),
            "--require-sha256sums".into(),
            "--json".into(),
        ],
        &env,
        &mut live,
    )
    .await;
    assert_eq!(rc_live, 0);
    let live_doc: Value = serde_json::from_slice(&live).unwrap();
    assert_eq!(live_doc["ok"], true);
    assert_eq!(live_doc["report"]["succeeded"], 2);
    assert_eq!(live_doc["report"]["failed"], 0);
    assert_eq!(runner.calls().len(), 2);
}

#[tokio::test]
async fn esp_capture_writes_reattached_jsonl_and_flash_refuses_corrupt_esp_merged() {
    use std::collections::VecDeque;
    use std::io::{Cursor, Read};

    use atlas_espressif::{CaptureOpener, CaptureRecord};

    #[derive(Debug)]
    struct ScriptedPorts(Mutex<VecDeque<Vec<SerialPortInfo>>>);
    impl PortSource for ScriptedPorts {
        fn list_usb_serial_ports(&self) -> Result<Vec<SerialPortInfo>, EspError> {
            let mut q = self.0.lock().unwrap();
            if q.len() > 1 {
                Ok(q.pop_front().unwrap())
            } else {
                Ok(q.front().cloned().unwrap_or_default())
            }
        }
    }

    #[derive(Debug)]
    struct ScriptedOpener(Mutex<VecDeque<Vec<u8>>>);
    impl CaptureOpener for ScriptedOpener {
        fn open(&self, _port: &SerialPortInfo, _baud: u32) -> Result<Box<dyn Read>, EspError> {
            let bytes = self.0.lock().unwrap().pop_front().unwrap_or_default();
            Ok(Box::new(Cursor::new(bytes)))
        }
    }

    let p_a = SerialPortInfo {
        path: PathBuf::from("/dev/ttyACM5"),
        vid: ESPRESSIF_VID,
        pid: 0x1001,
        serial: Some("CC:68:C7:15:57:30".into()),
        product: Some("USB JTAG/serial debug unit".into()),
        usb_port: Some("1-3.1".into()),
    };
    let p_b = SerialPortInfo {
        path: PathBuf::from("/dev/ttyACM8"),
        ..p_a.clone()
    };

    let dir = tempfile::tempdir().unwrap();
    let jsonl_path = dir.path().join("soak.jsonl");

    let mut env = Env::new(None);
    env.esp_ports = Some(Arc::new(ScriptedPorts(Mutex::new(VecDeque::from([
        vec![p_a],
        vec![],
        vec![p_b],
    ])))));
    env.esp_opener = Some(Arc::new(ScriptedOpener(Mutex::new(VecDeque::from([
        b"boot 1\n".to_vec(),
        b"boot 2\n".to_vec(),
    ])))));

    let mut out = Vec::new();
    let rc = execute(
        &[
            "esp".into(),
            "capture".into(),
            "--serial".into(),
            "CC:68:C7:15:57:30".into(),
            "--out".into(),
            jsonl_path.display().to_string(),
            "--lines".into(),
            "2".into(),
            "--timeout".into(),
            "5".into(),
            "--reattach".into(),
            "--json".into(),
        ],
        &env,
        &mut out,
    )
    .await;
    assert_eq!(rc, 0);
    let summary: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(summary["ok"], true);
    assert_eq!(summary["report"]["lines_captured"], 2);
    assert_eq!(summary["report"]["reconnects"], 1);

    let raw_jsonl = std::fs::read_to_string(&jsonl_path).unwrap();
    let recs: Vec<CaptureRecord> = raw_jsonl
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(recs.len(), 2);
    assert_eq!(recs[0].seq, 1);
    assert_eq!(recs[0].port, "/dev/ttyACM5");
    assert_eq!(recs[1].seq, 2);
    assert_eq!(recs[1].port, "/dev/ttyACM8");

    // Pre-flash defense-in-depth refuses a raw --bin lacking 0xE9 / 0xAA 0x50 before espflash.
    let bad_bin = dir.path().join("corrupt.bin");
    std::fs::write(&bad_bin, vec![0x00u8; 40_000]).unwrap();
    let runner = Arc::new(FakeRunner::new(vec![]));
    let mut env2 = Env::new(None);
    env2.esp_ports = Some(sample_ports());
    env2.esp_runner = Some(runner.clone());
    let mut err_out = Vec::new();
    let rc_bad = execute(
        &[
            "esp".into(),
            "flash".into(),
            "--bin".into(),
            bad_bin.display().to_string(),
            "--chip".into(),
            "esp32c5".into(),
            "--json".into(),
        ],
        &env2,
        &mut err_out,
    )
    .await;
    assert_eq!(rc_bad, 1);
    assert!(runner.calls().is_empty());
}

#[tokio::test]
async fn esp_fleet_health_and_fleet_capture_work_concurrently_without_touching_unapproved_ports() {
    use std::collections::BTreeMap;
    use std::io::{Cursor, Read};

    use atlas_espressif::{CaptureOpener, FLEET_CAPTURE_SUMMARY_FILE, FleetCaptureSummary};

    #[derive(Debug)]
    struct MapOpener(BTreeMap<PathBuf, Vec<u8>>);
    impl CaptureOpener for MapOpener {
        fn open(&self, port: &SerialPortInfo, _baud: u32) -> Result<Box<dyn Read>, EspError> {
            Ok(Box::new(Cursor::new(
                self.0.get(&port.path).cloned().unwrap_or_default(),
            )))
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let tty_a = dir.path().join("ttyACM2");
    let tty_b = dir.path().join("ttyACM3");
    std::fs::write(&tty_a, b"").unwrap();
    std::fs::write(&tty_b, b"").unwrap();

    let ports = Arc::new(FakePorts(vec![
        SerialPortInfo {
            path: tty_a.clone(),
            vid: ESPRESSIF_VID,
            pid: 0x1001,
            serial: Some("AA:BB:CC:00:00:01".into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: Some("1-1".into()),
        },
        SerialPortInfo {
            path: tty_b.clone(),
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
            serial: Some("CONSOLE".into()),
            product: Some("USB Dual_Serial".into()),
            usb_port: Some("1-9".into()),
        },
    ]));
    let runner = Arc::new(FakeRunner::new(vec![Ok(CommandOutput {
        status_code: Some(0),
        stdout: "espflash 4.7.0".into(),
        stderr: String::new(),
    })]));
    let opener = Arc::new(MapOpener(BTreeMap::from([
        (
            tty_a,
            b"dash: f=60 fps=50.0 min=3.0ms avg=20000us p50=15000us p90=30000us p99=32000us max=35000us\n\
              dash: f=120 fps=52.0 avg=19000us p50=14000us p90=29000us p99=33000us max=34000us\n"
                .to_vec(),
        ),
        (
            tty_b,
            b"LIVE f=60 44.5FPS AVG=22.4ms P50=17.4ms P90=34.8ms P99=41.5ms MAX=41.5ms\n".to_vec(),
        ),
    ])));

    let mut env = Env::new(None);
    env.esp_ports = Some(ports);
    env.esp_runner = Some(runner);
    env.esp_opener = Some(opener);

    // 1. Passive fleet-health reports both 303a boards (never 1a86:55d2) + espflash 4.7.0.
    let mut health_out = Vec::new();
    let rc_h = execute(&words("esp fleet-health --json"), &env, &mut health_out).await;
    assert_eq!(rc_h, 0);
    let h_doc: Value = serde_json::from_slice(&health_out).unwrap();
    assert_eq!(h_doc["ok"], true);
    assert_eq!(h_doc["health"]["device_count"], 2);
    assert_eq!(h_doc["health"]["espflash_ok"], true);

    // 2. Concurrent fleet-capture writes 2 per-serial JSONL files + fleet-capture-summary.json.
    let out_dir = dir.path().join("cap");
    let mut cap_out = Vec::new();
    let rc_c = execute(
        &[
            "esp".into(),
            "fleet-capture".into(),
            "--out-dir".into(),
            out_dir.display().to_string(),
            "--timeout".into(),
            "5".into(),
            "--json".into(),
        ],
        &env,
        &mut cap_out,
    )
    .await;
    assert_eq!(rc_c, 0);
    let c_doc: Value = serde_json::from_slice(&cap_out).unwrap();
    assert_eq!(c_doc["ok"], true);
    assert_eq!(c_doc["summary"]["total_lines"], 3);

    let summary: FleetCaptureSummary = serde_json::from_str(
        &std::fs::read_to_string(out_dir.join(FLEET_CAPTURE_SUMMARY_FILE)).unwrap(),
    )
    .unwrap();
    assert_eq!(summary.boards.len(), 2);
    assert_eq!(summary.total_lines, 3);
    assert!(out_dir.join("aa-bb-cc-00-00-01.jsonl").is_file());
    assert!(out_dir.join("aa-bb-cc-00-00-02.jsonl").is_file());

    // Passing soak-gate over the captured directory (0s min duration, generous gap).
    let mut sg_ok = Vec::new();
    let rc_sg = execute(
        &[
            "esp".into(),
            "soak-gate".into(),
            "--capture-dir".into(),
            out_dir.display().to_string(),
            "--min-duration-secs".into(),
            "0".into(),
            "--max-gap-ms".into(),
            "5000".into(),
            "--json".into(),
        ],
        &env,
        &mut sg_ok,
    )
    .await;
    assert_eq!(rc_sg, 0, "{}", String::from_utf8_lossy(&sg_ok));
    let sg_doc: Value = serde_json::from_slice(&sg_ok).unwrap();
    assert_eq!(sg_doc["ok"], true);
    assert_eq!(sg_doc["action"], "soak-gate");
    assert_eq!(sg_doc["report"]["pass"], true);
    assert_eq!(sg_doc["report"]["board_count"], 2);
    // Verify per-board FPS & AVG/P50/P90/P99/MAX telemetry scorecard (strictly omitting min).
    let b0 = &sg_doc["report"]["boards"][0]["telemetry"];
    assert_eq!(b0["samples"], 2);
    assert_eq!(b0["fps_avg"], 51.0);
    assert_eq!(b0["avg_ms"], 19.5);
    assert_eq!(b0["p99_ms"], 33.0);
    assert_eq!(b0["max_ms"], 35.0);
    assert!(b0.get("min_ms").is_none() && b0.get("min").is_none());
    let b1 = &sg_doc["report"]["boards"][1]["telemetry"];
    assert_eq!(b1["samples"], 1);
    assert_eq!(b1["fps_avg"], 44.5);
    assert_eq!(b1["max_ms"], 41.5);
}

#[tokio::test]
async fn esp_soak_gate_fails_closed_on_pattern_and_duration() {
    let dir = tempfile::tempdir().unwrap();
    let cap_dir = dir.path().join("soak");
    std::fs::create_dir_all(&cap_dir).unwrap();

    let lines = [
        atlas_espressif::CaptureRecord {
            ts_ms: 1_000,
            seq: 1,
            port: "/dev/ttyACM2".into(),
            serial: Some("AA:BB:CC:00:00:01".into()),
            line: "heartbeat: fps=24.6 underrun=false".into(),
        },
        atlas_espressif::CaptureRecord {
            ts_ms: 2_000,
            seq: 2,
            port: "/dev/ttyACM2".into(),
            serial: Some("AA:BB:CC:00:00:01".into()),
            line: "sensor_watchdog_reset triggered".into(),
        },
    ];
    let raw = lines
        .iter()
        .map(|r| serde_json::to_string(r).unwrap())
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::write(cap_dir.join("aa-bb-cc-00-00-01.jsonl"), raw).unwrap();
    let summary = atlas_espressif::FleetCaptureSummary {
        out_dir: cap_dir.clone(),
        boards: vec![atlas_espressif::FleetCaptureBoardSummary {
            serial: "AA:BB:CC:00:00:01".into(),
            bound_image: None,
            port: "/dev/ttyACM2".into(),
            path: "aa-bb-cc-00-00-01.jsonl".into(),
            lines: 2,
            reconnects: 0,
            duration_ms: 3_000,
            ok: true,
            error: None,
        }],
        total_lines: 2,
        total_reconnects: 0,
        ok: true,
    };
    std::fs::write(
        cap_dir.join(atlas_espressif::FLEET_CAPTURE_SUMMARY_FILE),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .unwrap();

    let env = Env::new(None);
    let mut out = Vec::new();
    let rc = execute(
        &[
            "esp".into(),
            "soak-gate".into(),
            "--capture-dir".into(),
            cap_dir.display().to_string(),
            "--min-duration-secs".into(),
            "10".into(),
            "--fail-on-pattern".into(),
            "sensor_watchdog_reset".into(),
            "--json".into(),
        ],
        &env,
        &mut out,
    )
    .await;
    assert_eq!(rc, 1, "{}", String::from_utf8_lossy(&out));
    let doc: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(doc["ok"], false);
    assert_eq!(doc["report"]["pass"], false);
    let failures = doc["report"]["boards"][0]["failures"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect::<Vec<_>>()
        .join(" | ");
    assert!(failures.contains("duration"), "{failures}");
    assert!(failures.contains("sensor_watchdog_reset"), "{failures}");
}

#[tokio::test]
async fn esp_bench_table_renders_md_ascii_and_json_omitting_min() {
    let dir = tempfile::tempdir().unwrap();
    let cap_dir = dir.path().join("cap");
    std::fs::create_dir_all(&cap_dir).unwrap();

    let rec_a = atlas_espressif::CaptureRecord {
        ts_ms: 1_000,
        seq: 1,
        port: "/dev/ttyACM2".into(),
        serial: Some("AA:BB:CC:00:00:01".into()),
        line: "BENCH: fps=60.0 min=3.0ms avg=16500us p50=16000us p90=17200us p99=18100us max=19000us tags=2 heap=32768B".into(),
    };
    let rec_b = atlas_espressif::CaptureRecord {
        ts_ms: 1_500,
        seq: 1,
        port: "/dev/ttyACM5".into(),
        serial: Some("AA:BB:CC:00:00:02".into()),
        line: "LIVE f=120 45.0FPS MIN=4.0ms AVG=22.0ms P50=17.0ms P90=34.0ms P99=40.0ms MAX=41.5ms tags=3 heap=24188B".into(),
    };
    std::fs::write(
        cap_dir.join("aa-bb-cc-00-00-01.jsonl"),
        format!("{}\n", serde_json::to_string(&rec_a).unwrap()),
    )
    .unwrap();
    std::fs::write(
        cap_dir.join("aa-bb-cc-00-00-02.jsonl"),
        format!("{}\n", serde_json::to_string(&rec_b).unwrap()),
    )
    .unwrap();
    let summary = atlas_espressif::FleetCaptureSummary {
        out_dir: cap_dir.clone(),
        boards: vec![
            atlas_espressif::FleetCaptureBoardSummary {
                serial: "AA:BB:CC:00:00:01".into(),
                bound_image: Some("img-a".into()),
                port: "/dev/ttyACM2".into(),
                path: "aa-bb-cc-00-00-01.jsonl".into(),
                lines: 1,
                reconnects: 0,
                duration_ms: 5_000,
                ok: true,
                error: None,
            },
            atlas_espressif::FleetCaptureBoardSummary {
                serial: "AA:BB:CC:00:00:02".into(),
                bound_image: None,
                port: "/dev/ttyACM5".into(),
                path: "aa-bb-cc-00-00-02.jsonl".into(),
                lines: 1,
                reconnects: 0,
                duration_ms: 5_000,
                ok: true,
                error: None,
            },
        ],
        total_lines: 2,
        total_reconnects: 0,
        ok: true,
    };
    std::fs::write(
        cap_dir.join(atlas_espressif::FLEET_CAPTURE_SUMMARY_FILE),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .unwrap();

    let env = Env::new(None);
    let md_file = dir.path().join("table.md");
    let mut out_md = Vec::new();
    let rc_md = execute(
        &[
            "esp".into(),
            "bench-table".into(),
            "--capture-dir".into(),
            cap_dir.display().to_string(),
            "--format".into(),
            "md".into(),
            "--out".into(),
            md_file.display().to_string(),
        ],
        &env,
        &mut out_md,
    )
    .await;
    assert_eq!(rc_md, 0, "{}", String::from_utf8_lossy(&out_md));
    let md = std::fs::read_to_string(&md_file).unwrap();
    assert!(md.contains("| Board / Serial |"));
    assert!(md.contains("img-a (AA:BB:CC:00:00:01)"));
    assert!(!md.to_ascii_lowercase().contains("min"));

    let mut out_ascii = Vec::new();
    let rc_ascii = execute(
        &[
            "esp".into(),
            "bench-table".into(),
            "--capture-dir".into(),
            cap_dir.display().to_string(),
            "--format".into(),
            "ascii".into(),
        ],
        &env,
        &mut out_ascii,
    )
    .await;
    assert_eq!(rc_ascii, 0);
    let ascii = String::from_utf8(out_ascii).unwrap();
    assert!(ascii.contains("+---"));
    assert!(!ascii.to_ascii_lowercase().contains("min"));

    let mut out_json = Vec::new();
    let rc_json = execute(
        &[
            "esp".into(),
            "bench-table".into(),
            "--capture-dir".into(),
            cap_dir.display().to_string(),
            "--format".into(),
            "json".into(),
        ],
        &env,
        &mut out_json,
    )
    .await;
    assert_eq!(rc_json, 0);
    let json_text = String::from_utf8(out_json).unwrap();
    assert!(!json_text.contains("\"min"));
    let doc: Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(doc["format"], atlas_espressif::BENCH_TABLE_FORMAT);
    assert_eq!(doc["board_count"], 2);
    assert_eq!(doc["rows"][0]["fps_avg"], 60.0);
    assert_eq!(doc["rows"][0]["tags_latest"], 2);
    assert_eq!(doc["rows"][0]["heap_bytes"], 32768);
    assert_eq!(doc["rows"][1]["fps_avg"], 45.0);
    assert_eq!(doc["rows"][1]["tags_latest"], 3);
    assert_eq!(doc["rows"][1]["heap_bytes"], 24188);
}

#[tokio::test]
async fn esp_bindings_init_generates_passive_template_without_guessing_shared_vid_pid() {
    let dir = tempfile::tempdir().unwrap();
    let rel_dir = dir.path().join("release");
    std::fs::create_dir_all(rel_dir.join("images")).unwrap();

    let bin_a = atlas_espressif::synthetic_esp_merged("esp32c3", b"a");
    let bin_b = atlas_espressif::synthetic_esp_merged("esp32s3", b"b");
    let bin_c = atlas_espressif::synthetic_esp_merged("esp32p4", b"c");
    std::fs::write(rel_dir.join("images/a.bin"), &bin_a).unwrap();
    std::fs::write(rel_dir.join("images/b.bin"), &bin_b).unwrap();
    std::fs::write(rel_dir.join("images/c.bin"), &bin_c).unwrap();
    let manifest = serde_json::json!({
        "format": "gaia.flash-manifest",
        "version": 1,
        "product": "test-fleet",
        "image_count": 3,
        "images": [
            {
                "name": "img-a",
                "chip": "esp32c3",
                "image_format": "esp-merged",
                "flash_offset_hex": "0x0",
                "image_path": "images/a.bin",
                "size_bytes": bin_a.len(),
                "sha256": atlas_espressif::sha256_hex(&bin_a),
                "crc32c": format!("{:08x}", atlas_espressif::crc32c(&bin_a)),
                "usb_match": [{ "vid": "0x303a", "pid": "0x1001" }],
            },
            {
                "name": "img-b",
                "chip": "esp32s3",
                "image_format": "esp-merged",
                "flash_offset_hex": "0x0",
                "image_path": "images/b.bin",
                "size_bytes": bin_b.len(),
                "sha256": atlas_espressif::sha256_hex(&bin_b),
                "crc32c": format!("{:08x}", atlas_espressif::crc32c(&bin_b)),
                "usb_match": [{ "vid": "0x303a", "pid": "0x1001" }],
            },
            {
                "name": "img-c",
                "chip": "esp32p4",
                "image_format": "esp-merged",
                "flash_offset_hex": "0x0",
                "image_path": "images/c.bin",
                "size_bytes": bin_c.len(),
                "sha256": atlas_espressif::sha256_hex(&bin_c),
                "crc32c": format!("{:08x}", atlas_espressif::crc32c(&bin_c)),
                "usb_match": [{ "vid": "0x1a86", "pid": "0x55d3" }],
            }
        ]
    });
    let manifest_path = rel_dir.join("flash-manifest.json");
    std::fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();

    let ports = Arc::new(FakePorts(vec![
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM2"),
            vid: ESPRESSIF_VID,
            pid: 0x1001,
            serial: Some("AA:BB:CC:00:00:01".into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: Some("1-1".into()),
        },
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM3"),
            vid: ESPRESSIF_VID,
            pid: 0x1001,
            serial: Some("AA:BB:CC:00:00:02".into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: Some("1-2".into()),
        },
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM6"),
            vid: 0x1a86,
            pid: 0x55d3,
            serial: Some("BRIDGE77".into()),
            product: Some("USB Single Serial".into()),
            usb_port: Some("1-6".into()),
        },
        // Unapproved dual-serial console must never appear in the generated template.
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM9"),
            vid: 0x1a86,
            pid: 0x55d2,
            serial: Some("CONSOLE01".into()),
            product: Some("USB Dual_Serial".into()),
            usb_port: Some("1-9".into()),
        },
    ]));
    let mut env = Env::new(None);
    env.esp_ports = Some(ports);

    let out_bindings = dir.path().join("bindings.json");
    let mut out = Vec::new();
    let rc = execute(
        &[
            "esp".into(),
            "bindings-init".into(),
            "--manifest".into(),
            manifest_path.display().to_string(),
            "--allow-usb".into(),
            "1a86:55d3:BRIDGE77".into(),
            "--out".into(),
            out_bindings.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut out,
    )
    .await;
    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&out));
    let doc: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["report"]["auto_bound_count"], 1);
    assert_eq!(doc["report"]["ambiguous_count"], 2);
    assert_eq!(doc["report"]["complete"], false);

    let written: Value =
        serde_json::from_str(&std::fs::read_to_string(&out_bindings).unwrap()).unwrap();
    assert_eq!(written["format"], atlas_espressif::BINDINGS_FORMAT);
    assert_eq!(written["bindings"]["BRIDGE77"], "img-c");
    assert!(
        written["bindings"]["AA:BB:CC:00:00:01"]
            .as_str()
            .unwrap()
            .starts_with(atlas_espressif::UNRESOLVED_BINDING_PREFIX)
    );
    assert!(written["bindings"].get("CONSOLE01").is_none());
}

#[tokio::test]
async fn esp_proof_bundle_exports_verifiable_bundle_and_enforces_min_fps_and_max_resets() {
    let dir = tempfile::tempdir().unwrap();
    let cap_dir = dir.path().join("cap");
    std::fs::create_dir_all(&cap_dir).unwrap();
    let rec = atlas_espressif::CaptureRecord {
        ts_ms: 1_000,
        seq: 1,
        port: "/dev/ttyACM2".into(),
        serial: Some("AA:BB:CC:00:00:01".into()),
        line: "dash: f=60 fps=48.0 min=3.0ms avg=20000us p50=15000us p90=28000us p99=30000us max=31000us tags=2 heap=32768B underrun=false".into(),
    };
    std::fs::write(
        cap_dir.join("aa-bb-cc-00-00-01.jsonl"),
        format!("{}\n", serde_json::to_string(&rec).unwrap()),
    )
    .unwrap();
    let summary = atlas_espressif::FleetCaptureSummary {
        out_dir: cap_dir.clone(),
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
        cap_dir.join(atlas_espressif::FLEET_CAPTURE_SUMMARY_FILE),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .unwrap();

    let env = Env::new(None);
    let out_pass = dir.path().join("bundle-pass");
    let mut stdout_ok = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "proof-bundle".into(),
            "--capture-dir".into(),
            cap_dir.display().to_string(),
            "--out-dir".into(),
            out_pass.display().to_string(),
            "--max-resets".into(),
            "0".into(),
            "--min-fps".into(),
            "40.0".into(),
            "--json".into(),
        ],
        &env,
        &mut stdout_ok,
    )
    .await;
    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&stdout_ok));
    let doc: Value = serde_json::from_slice(&stdout_ok).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["verified"], true);
    assert_eq!(
        doc["summary"]["format"],
        atlas_espressif::PROOF_BUNDLE_FORMAT
    );
    let verified = atlas_espressif::verify_proof_bundle(&out_pass).unwrap();
    assert!(verified.pass);
    assert!(out_pass.join(atlas_espressif::SOAK_GATE_FILE).is_file());
    assert!(
        out_pass
            .join(atlas_espressif::BENCH_TABLE_MD_FILE)
            .is_file()
    );
    assert!(
        out_pass
            .join(atlas_espressif::BENCH_TABLE_JSON_FILE)
            .is_file()
    );
    assert!(out_pass.join(atlas_espressif::PROOF_SUMMARY_FILE).is_file());

    let out_fail = dir.path().join("bundle-fail");
    let mut stdout_fail = Vec::new();
    let rc_fail = execute(
        &[
            "esp".into(),
            "proof-bundle".into(),
            "--capture-dir".into(),
            cap_dir.display().to_string(),
            "--out-dir".into(),
            out_fail.display().to_string(),
            "--min-fps".into(),
            "60.0".into(),
            "--json".into(),
        ],
        &env,
        &mut stdout_fail,
    )
    .await;
    assert_eq!(rc_fail, 1, "{}", String::from_utf8_lossy(&stdout_fail));
    let fail_doc: Value = serde_json::from_slice(&stdout_fail).unwrap();
    assert_eq!(fail_doc["ok"], false);
    assert_eq!(fail_doc["verified"], true);
    assert!(
        !atlas_espressif::verify_proof_bundle(&out_fail)
            .unwrap()
            .pass
    );
}

#[tokio::test]
async fn esp_proof_verify_and_proof_diff_cli_enforce_sha256_and_regression_caps() {
    let dir = tempfile::tempdir().unwrap();
    let make_cap = |name: &str, port: &str, line: &str| {
        let cap_dir = dir.path().join(name);
        std::fs::create_dir_all(&cap_dir).unwrap();
        let rec = atlas_espressif::CaptureRecord {
            ts_ms: 1_000,
            seq: 1,
            port: port.into(),
            serial: Some("AA:BB:CC:00:00:01".into()),
            line: line.into(),
        };
        std::fs::write(
            cap_dir.join("aa-bb-cc-00-00-01.jsonl"),
            format!("{}\n", serde_json::to_string(&rec).unwrap()),
        )
        .unwrap();
        let summary = atlas_espressif::FleetCaptureSummary {
            out_dir: cap_dir.clone(),
            boards: vec![atlas_espressif::FleetCaptureBoardSummary {
                serial: "AA:BB:CC:00:00:01".into(),
                bound_image: Some("mcu-fw".into()),
                port: port.into(),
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
            cap_dir.join(atlas_espressif::FLEET_CAPTURE_SUMMARY_FILE),
            serde_json::to_string_pretty(&summary).unwrap(),
        )
        .unwrap();
        cap_dir
    };

    let cap_base = make_cap(
        "cap-base",
        "/dev/ttyACM2",
        "dash: f=60 fps=50.0 min=3.0ms avg=20.0ms p50=15.0ms p90=28.0ms p99=30.0ms max=32.0ms tags=2 heap=32768B",
    );
    let cap_good = make_cap(
        "cap-good",
        "/dev/ttyACM4",
        "dash: f=60 fps=51.0 min=2.5ms avg=19.5ms p50=14.5ms p90=27.5ms p99=30.5ms max=31.5ms tags=3 heap=34816B",
    );
    let cap_bad = make_cap(
        "cap-bad",
        "/dev/ttyACM2",
        "dash: f=60 fps=35.0 avg=28.0ms p50=24.0ms p90=40.0ms p99=48.0ms max=50.0ms tags=2 heap=28672B",
    );

    let env = Env::new(None);
    let b_base = dir.path().join("bundle-base");
    let b_good = dir.path().join("bundle-good");
    let b_bad = dir.path().join("bundle-bad");
    let b_soak_fail = dir.path().join("bundle-soak-fail");

    for (cap, out_dir, min_fps) in [
        (&cap_base, &b_base, "40.0"),
        (&cap_good, &b_good, "40.0"),
        (&cap_bad, &b_bad, "30.0"),
        (&cap_bad, &b_soak_fail, "60.0"),
    ] {
        let mut buf = Vec::new();
        let rc = execute(
            &[
                "esp".into(),
                "proof-bundle".into(),
                "--capture-dir".into(),
                cap.display().to_string(),
                "--out-dir".into(),
                out_dir.display().to_string(),
                "--min-fps".into(),
                min_fps.into(),
                "--json".into(),
            ],
            &env,
            &mut buf,
        )
        .await;
        if out_dir == &b_soak_fail {
            assert_eq!(rc, 1);
        } else {
            assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&buf));
        }
    }

    // 1. esp proof-verify on passing bundle -> exit 0, verified=true, ok=true.
    let mut v_ok = Vec::new();
    let rc_v_ok = execute(
        &[
            "esp".into(),
            "proof-verify".into(),
            "--bundle-dir".into(),
            b_base.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut v_ok,
    )
    .await;
    assert_eq!(rc_v_ok, 0, "{}", String::from_utf8_lossy(&v_ok));
    let v_ok_doc: Value = serde_json::from_slice(&v_ok).unwrap();
    assert_eq!(v_ok_doc["ok"], true);
    assert_eq!(v_ok_doc["verified"], true);

    // 2. esp proof-verify on failing-verdict bundle -> exit 1, verified=true, ok=false.
    let mut v_fail = Vec::new();
    let rc_v_fail = execute(
        &[
            "esp".into(),
            "proof-verify".into(),
            "--bundle-dir".into(),
            b_soak_fail.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut v_fail,
    )
    .await;
    assert_eq!(rc_v_fail, 1);
    let v_fail_doc: Value = serde_json::from_slice(&v_fail).unwrap();
    assert_eq!(v_fail_doc["ok"], false);
    assert_eq!(v_fail_doc["verified"], true);

    // 3. esp proof-diff (base vs good) -> exit 0, writes Markdown --out strictly omitting `min`.
    let diff_md_path = dir.path().join("diff.md");
    let mut d_ok = Vec::new();
    let rc_d_ok = execute(
        &[
            "esp".into(),
            "proof-diff".into(),
            "--baseline".into(),
            b_base.display().to_string(),
            "--candidate".into(),
            b_good.display().to_string(),
            "--format".into(),
            "md".into(),
            "--max-fps-drop-pct".into(),
            "5.0".into(),
            "--max-p99-growth-pct".into(),
            "5.0".into(),
            "--out".into(),
            diff_md_path.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut d_ok,
    )
    .await;
    assert_eq!(rc_d_ok, 0, "{}", String::from_utf8_lossy(&d_ok));
    let d_ok_doc: Value = serde_json::from_slice(&d_ok).unwrap();
    assert_eq!(d_ok_doc["ok"], true);
    assert_eq!(
        d_ok_doc["diff"]["format"],
        atlas_espressif::PROOF_DIFF_FORMAT
    );
    assert_eq!(d_ok_doc["diff"]["rows"][0]["fps"]["delta"], 1.0);
    assert_eq!(d_ok_doc["diff"]["rows"][0]["tags"]["delta"], 1);
    assert_eq!(d_ok_doc["diff"]["rows"][0]["heap_bytes"]["delta"], 2048);
    assert!(
        !serde_json::to_string(&d_ok_doc["diff"])
            .unwrap()
            .contains("\"min")
    );
    let md_text = std::fs::read_to_string(&diff_md_path).unwrap();
    assert!(md_text.contains("| Board / Serial |"));
    assert!(md_text.contains("/dev/ttyACM2 -> /dev/ttyACM4"));
    assert!(!md_text.to_ascii_lowercase().contains("min"), "{md_text}");

    // 4. esp proof-diff (base vs bad) -> exit 1 with FPS drop & P99 growth regressions.
    let mut d_reg = Vec::new();
    let rc_d_reg = execute(
        &[
            "esp".into(),
            "proof-diff".into(),
            "--baseline".into(),
            b_base.display().to_string(),
            "--candidate".into(),
            b_bad.display().to_string(),
            "--max-fps-drop-pct".into(),
            "5.0".into(),
            "--max-p99-growth-pct".into(),
            "10.0".into(),
            "--json".into(),
        ],
        &env,
        &mut d_reg,
    )
    .await;
    assert_eq!(rc_d_reg, 1, "{}", String::from_utf8_lossy(&d_reg));
    let d_reg_doc: Value = serde_json::from_slice(&d_reg).unwrap();
    assert_eq!(d_reg_doc["ok"], false);
    assert_eq!(d_reg_doc["diff"]["pass"], false);
    assert_eq!(
        d_reg_doc["diff"]["rows"][0]["regressions"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // 5. Tamper candidate bundle -> BOTH proof-verify and proof-diff fail closed (exit 1).
    let tampered_md = b_good.join(atlas_espressif::BENCH_TABLE_MD_FILE);
    let orig = std::fs::read_to_string(&tampered_md).unwrap();
    std::fs::write(&tampered_md, format!("{orig}tampered")).unwrap();

    let mut v_tamp = Vec::new();
    let rc_v_tamp = execute(
        &[
            "esp".into(),
            "proof-verify".into(),
            "--bundle-dir".into(),
            b_good.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut v_tamp,
    )
    .await;
    assert_eq!(rc_v_tamp, 1);
    let v_tamp_doc: Value = serde_json::from_slice(&v_tamp).unwrap();
    assert_eq!(v_tamp_doc["ok"], false);

    let mut d_tamp = Vec::new();
    let rc_d_tamp = execute(
        &[
            "esp".into(),
            "proof-diff".into(),
            "--baseline".into(),
            b_base.display().to_string(),
            "--candidate".into(),
            b_good.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut d_tamp,
    )
    .await;
    assert_eq!(rc_d_tamp, 1);
    let d_tamp_doc: Value = serde_json::from_slice(&d_tamp).unwrap();
    assert_eq!(d_tamp_doc["ok"], false);
}

#[tokio::test]
async fn esp_proof_list_and_gaia_hardware_proof_export_verify_and_omit_min() {
    let dir = tempfile::tempdir().unwrap();
    let cap_dir = dir.path().join("cap");
    std::fs::create_dir_all(&cap_dir).unwrap();
    let rec = atlas_espressif::CaptureRecord {
        ts_ms: 1_000,
        seq: 1,
        port: "/dev/ttyACM2".into(),
        serial: Some("AA:BB:CC:00:00:01".into()),
        line: "dash: f=60 fps=54.0 min=2.0ms avg=18.5ms p50=15.0ms p90=22.0ms p99=24.0ms max=26.0ms tags=2 heap=32768B".into(),
    };
    std::fs::write(
        cap_dir.join("aa-bb-cc-00-00-01.jsonl"),
        format!("{}\n", serde_json::to_string(&rec).unwrap()),
    )
    .unwrap();
    let summary = atlas_espressif::FleetCaptureSummary {
        out_dir: cap_dir.clone(),
        boards: vec![atlas_espressif::FleetCaptureBoardSummary {
            serial: "AA:BB:CC:00:00:01".into(),
            bound_image: Some("mcu-fw".into()),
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
        cap_dir.join(atlas_espressif::FLEET_CAPTURE_SUMMARY_FILE),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .unwrap();

    let env = Env::new(None);
    let bundles_root = dir.path().join("proofs");
    let b1 = bundles_root.join("proof-100");
    let b2 = bundles_root.join("proof-200");
    let gaia_inline = dir.path().join("gaia-inline.json");

    // 1. esp proof-bundle with --gaia-out exports both the bundle and Gaia hardware-proof JSON.
    let mut out1 = Vec::new();
    let rc1 = execute(
        &[
            "esp".into(),
            "proof-bundle".into(),
            "--capture-dir".into(),
            cap_dir.display().to_string(),
            "--out-dir".into(),
            b1.display().to_string(),
            "--gaia-out".into(),
            gaia_inline.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut out1,
    )
    .await;
    assert_eq!(rc1, 0, "{}", String::from_utf8_lossy(&out1));
    let doc1: Value = serde_json::from_slice(&out1).unwrap();
    assert_eq!(doc1["ok"], true);
    assert_eq!(
        doc1["gaia_proof"]["format"],
        atlas_espressif::GAIA_HARDWARE_PROOF_FORMAT
    );
    let raw_gaia = std::fs::read_to_string(&gaia_inline).unwrap();
    assert!(!raw_gaia.contains("\"min"), "{raw_gaia}");

    // Second bundle for newest-first listing + standalone proof-export-gaia.
    let mut out2 = Vec::new();
    let rc2 = execute(
        &[
            "esp".into(),
            "proof-bundle".into(),
            "--capture-dir".into(),
            cap_dir.display().to_string(),
            "--out-dir".into(),
            b2.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut out2,
    )
    .await;
    assert_eq!(rc2, 0);

    // 2. esp proof-list lists both newest-first with aggregate FPS and verified pass status.
    let mut list_out = Vec::new();
    let rc_list = execute(
        &[
            "esp".into(),
            "proof-list".into(),
            "--dir".into(),
            bundles_root.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut list_out,
    )
    .await;
    assert_eq!(rc_list, 0, "{}", String::from_utf8_lossy(&list_out));
    let list_doc: Value = serde_json::from_slice(&list_out).unwrap();
    assert_eq!(list_doc["ok"], true);
    assert_eq!(list_doc["list"]["count"], 2);
    assert_eq!(list_doc["list"]["verified_pass_count"], 2);
    assert_eq!(list_doc["list"]["bundles"][0]["name"], "proof-200");
    assert_eq!(list_doc["list"]["bundles"][0]["aggregate_fps"], 54.0);
    assert_eq!(list_doc["list"]["bundles"][1]["name"], "proof-100");

    // 3. Standalone esp proof-export-gaia succeeds on verified bundle and refuses tampered bundle.
    let gaia_standalone = dir.path().join("gaia-standalone.json");
    let mut exp_ok = Vec::new();
    let rc_exp_ok = execute(
        &[
            "esp".into(),
            "proof-export-gaia".into(),
            "--bundle-dir".into(),
            b2.display().to_string(),
            "--out".into(),
            gaia_standalone.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut exp_ok,
    )
    .await;
    assert_eq!(rc_exp_ok, 0, "{}", String::from_utf8_lossy(&exp_ok));
    let exp_doc: Value = serde_json::from_slice(&exp_ok).unwrap();
    assert_eq!(exp_doc["ok"], true);
    assert_eq!(exp_doc["gaia_proof"]["device_count"], 1);
    assert_eq!(exp_doc["gaia_proof"]["devices"][0]["p99_ms"], 24.0);
    assert!(
        !std::fs::read_to_string(&gaia_standalone)
            .unwrap()
            .contains("\"min")
    );

    // Tamper b2 -> proof-export-gaia fails closed (exit 1)!
    let md_path = b2.join(atlas_espressif::BENCH_TABLE_MD_FILE);
    let orig = std::fs::read_to_string(&md_path).unwrap();
    std::fs::write(&md_path, format!("{orig}x")).unwrap();
    let mut exp_bad = Vec::new();
    let rc_exp_bad = execute(
        &[
            "esp".into(),
            "proof-export-gaia".into(),
            "--bundle-dir".into(),
            b2.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut exp_bad,
    )
    .await;
    assert_eq!(rc_exp_bad, 1);
}

#[tokio::test]
async fn esp_diagnostics_cli_reports_ok_and_detects_anomalies_omitting_min() {
    let dir = tempfile::tempdir().unwrap();
    let write_cap = |name: &str, lines: &[&str]| {
        let cap_dir = dir.path().join(name);
        std::fs::create_dir_all(&cap_dir).unwrap();
        let mut raw = String::new();
        for (idx, line) in lines.iter().enumerate() {
            let rec = atlas_espressif::CaptureRecord {
                ts_ms: 1_000 + (idx as u64) * 1_000,
                seq: (idx as u64) + 1,
                port: "/dev/ttyACM2".into(),
                serial: Some("AA:BB:CC:00:00:01".into()),
                line: (*line).into(),
            };
            raw.push_str(&serde_json::to_string(&rec).unwrap());
            raw.push('\n');
        }
        std::fs::write(cap_dir.join("aa-bb-cc-00-00-01.jsonl"), raw).unwrap();
        let summary = atlas_espressif::FleetCaptureSummary {
            out_dir: cap_dir.clone(),
            boards: vec![atlas_espressif::FleetCaptureBoardSummary {
                serial: "AA:BB:CC:00:00:01".into(),
                bound_image: Some("mcu-fw".into()),
                port: "/dev/ttyACM2".into(),
                path: "aa-bb-cc-00-00-01.jsonl".into(),
                lines: lines.len() as u64,
                reconnects: 0,
                duration_ms: 10_000,
                ok: true,
                error: None,
            }],
            total_lines: lines.len() as u64,
            total_reconnects: 0,
            ok: true,
        };
        std::fs::write(
            cap_dir.join(atlas_espressif::FLEET_CAPTURE_SUMMARY_FILE),
            serde_json::to_string_pretty(&summary).unwrap(),
        )
        .unwrap();
        cap_dir
    };

    let clean_dir = write_cap(
        "clean",
        &[
            "dash: f=60 fps=50.0 min=3.0ms avg=20.0ms p50=15.0ms p90=25.0ms p99=28.0ms max=30.0ms die=48.0C heap=32768B ur=0 drp=0",
            "dash: f=120 fps=50.5 avg=19.8ms p50=15.0ms p90=25.0ms p99=28.5ms max=30.5ms die=48.5C heap=32768B ur=0 drp=0",
        ],
    );
    let bad_dir = write_cap(
        "anomalous",
        &[
            "rst:0x3 (SW_RESET),boot:0x8",
            "dash: f=60 fps=22.0 avg=45.0ms p50=40.0ms p90=60.0ms p99=72.0ms max=80.0ms die=90.0C heap=65536B ur=2 drp=1",
            "dash: f=120 fps=21.0 avg=46.0ms p50=41.0ms p90=62.0ms p99=74.0ms max=82.0ms die=91.0C heap=40960B ur=0 drp=0",
        ],
    );

    let env = Env::new(None);
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "diagnostics".into(),
            "--capture-dir".into(),
            clean_dir.display().to_string(),
            "--max-die-c".into(),
            "85.0".into(),
            "--max-heap-drop-bytes".into(),
            "16384".into(),
            "--max-p99-ms".into(),
            "40.0".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_doc: Value = serde_json::from_slice(&ok_out).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(
        ok_doc["report"]["format"],
        atlas_espressif::DIAGNOSTICS_FORMAT
    );
    assert_eq!(ok_doc["report"]["severity"], "ok");
    assert!(
        !serde_json::to_string(&ok_doc["report"])
            .unwrap()
            .contains("\"min")
    );

    let mut bad_out = Vec::new();
    let rc_bad = execute(
        &[
            "esp".into(),
            "diagnostics".into(),
            "--capture-dir".into(),
            bad_dir.display().to_string(),
            "--max-die-c".into(),
            "85.0".into(),
            "--max-heap-drop-bytes".into(),
            "16384".into(),
            "--max-p99-ms".into(),
            "50.0".into(),
            "--json".into(),
        ],
        &env,
        &mut bad_out,
    )
    .await;
    assert_eq!(rc_bad, 1, "{}", String::from_utf8_lossy(&bad_out));
    let bad_doc: Value = serde_json::from_slice(&bad_out).unwrap();
    assert_eq!(bad_doc["ok"], false);
    assert_eq!(bad_doc["report"]["severity"], "fail");
    assert_eq!(bad_doc["report"]["boards"][0]["reset_count"], 1);
    assert_eq!(bad_doc["report"]["boards"][0]["heap_sustained_drop"], true);
    assert!(
        bad_doc["report"]["boards"][0]["findings"]
            .as_array()
            .unwrap()
            .len()
            >= 6
    );
}

#[tokio::test]
async fn esp_proof_report_cli_writes_verified_dark_html_svg_and_refuses_tamper() {
    let dir = tempfile::tempdir().unwrap();
    let cap_dir = dir.path().join("cap");
    std::fs::create_dir_all(&cap_dir).unwrap();
    let rec = atlas_espressif::CaptureRecord {
        ts_ms: 1_000,
        seq: 1,
        port: "/dev/ttyACM2".into(),
        serial: Some("AA:BB:CC:00:00:01".into()),
        line: "dash: f=60 fps=53.5 min=2.5ms avg=18.7ms p50=15.0ms p90=24.0ms p99=26.0ms max=28.0ms die=47.0C tags=2 heap=32768B ur=0 drp=0".into(),
    };
    std::fs::write(
        cap_dir.join("aa-bb-cc-00-00-01.jsonl"),
        format!("{}\n", serde_json::to_string(&rec).unwrap()),
    )
    .unwrap();
    let summary = atlas_espressif::FleetCaptureSummary {
        out_dir: cap_dir.clone(),
        boards: vec![atlas_espressif::FleetCaptureBoardSummary {
            serial: "AA:BB:CC:00:00:01".into(),
            bound_image: Some("mcu-fw".into()),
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
        cap_dir.join(atlas_espressif::FLEET_CAPTURE_SUMMARY_FILE),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .unwrap();

    let env = Env::new(None);
    let bundle_dir = dir.path().join("bundle");
    let mut b_out = Vec::new();
    let rc_b = execute(
        &[
            "esp".into(),
            "proof-bundle".into(),
            "--capture-dir".into(),
            cap_dir.display().to_string(),
            "--out-dir".into(),
            bundle_dir.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut b_out,
    )
    .await;
    assert_eq!(rc_b, 0);

    let report_html = dir.path().join("custom-report.html");
    let mut r_out = Vec::new();
    let rc_r = execute(
        &[
            "esp".into(),
            "proof-report".into(),
            "--bundle-dir".into(),
            bundle_dir.display().to_string(),
            "--out".into(),
            report_html.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut r_out,
    )
    .await;
    assert_eq!(rc_r, 0, "{}", String::from_utf8_lossy(&r_out));
    let doc: Value = serde_json::from_slice(&r_out).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["report"]["verified"], true);
    assert_eq!(doc["report"]["diagnostics_severity"], "ok");
    let html = std::fs::read_to_string(&report_html).unwrap();
    let lower = html.to_ascii_lowercase();
    assert!(!lower.contains("<script"));
    assert!(!lower.contains("http://") && !lower.contains("https://"));
    assert!(html.contains("<svg "));
    assert!(html.contains("53.50 fps"));
    assert!(html.contains("P99 (ms)"));
    assert!(!lower.contains("min (ms)"));

    // Tamper bundle -> proof-report fails closed (exit 1)!
    let md_path = bundle_dir.join(atlas_espressif::BENCH_TABLE_MD_FILE);
    let orig = std::fs::read_to_string(&md_path).unwrap();
    std::fs::write(&md_path, format!("{orig}x")).unwrap();
    let mut r_bad = Vec::new();
    let rc_bad = execute(
        &[
            "esp".into(),
            "proof-report".into(),
            "--bundle-dir".into(),
            bundle_dir.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut r_bad,
    )
    .await;
    assert_eq!(rc_bad, 1);
}

#[tokio::test]
async fn esp_proof_archive_cli_is_byte_reproducible_verifies_ustar_and_refuses_tamper() {
    let dir = tempfile::tempdir().unwrap();
    let cap_dir = dir.path().join("cap");
    std::fs::create_dir_all(&cap_dir).unwrap();
    let rec = atlas_espressif::CaptureRecord {
        ts_ms: 1_000,
        seq: 1,
        port: "/dev/ttyACM2".into(),
        serial: Some("AA:BB:CC:00:00:01".into()),
        line: "dash: f=60 fps=53.5 min=2.5ms avg=18.7ms p50=15.0ms p90=24.0ms p99=26.0ms max=28.0ms die=47.0C tags=2 heap=32768B ur=0 drp=0".into(),
    };
    std::fs::write(
        cap_dir.join("aa-bb-cc-00-00-01.jsonl"),
        format!("{}\n", serde_json::to_string(&rec).unwrap()),
    )
    .unwrap();
    let summary = atlas_espressif::FleetCaptureSummary {
        out_dir: cap_dir.clone(),
        boards: vec![atlas_espressif::FleetCaptureBoardSummary {
            serial: "AA:BB:CC:00:00:01".into(),
            bound_image: Some("mcu-fw".into()),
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
        cap_dir.join(atlas_espressif::FLEET_CAPTURE_SUMMARY_FILE),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .unwrap();

    let env = Env::new(None);
    let bundle_dir = dir.path().join("bundle");
    let mut b_out = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "proof-bundle".into(),
                "--capture-dir".into(),
                cap_dir.display().to_string(),
                "--out-dir".into(),
                bundle_dir.display().to_string(),
                "--json".into(),
            ],
            &env,
            &mut b_out,
        )
        .await,
        0
    );

    let tar_a = dir.path().join("a.tar");
    let tar_b = dir.path().join("b.tar");
    let mut out_a = Vec::new();
    let mut out_b = Vec::new();
    for (tar, buf) in [(&tar_a, &mut out_a), (&tar_b, &mut out_b)] {
        let rc = execute(
            &[
                "esp".into(),
                "proof-archive".into(),
                "--bundle-dir".into(),
                bundle_dir.display().to_string(),
                "--out".into(),
                tar.display().to_string(),
                "--include-report".into(),
                "--include-gaia".into(),
                "--json".into(),
            ],
            &env,
            buf,
        )
        .await;
        assert_eq!(rc, 0, "{}", String::from_utf8_lossy(buf));
    }

    let doc_a: Value = serde_json::from_slice(&out_a).unwrap();
    let doc_b: Value = serde_json::from_slice(&out_b).unwrap();
    assert_eq!(doc_a["ok"], true);
    assert_eq!(doc_a["archive"]["sha256"], doc_b["archive"]["sha256"]);
    assert_eq!(
        doc_a["archive"]["size_bytes"],
        doc_b["archive"]["size_bytes"]
    );
    assert_eq!(
        std::fs::read(&tar_a).unwrap(),
        std::fs::read(&tar_b).unwrap()
    );

    let verified = atlas_espressif::verify_proof_archive(&tar_a).unwrap();
    assert!(verified.verified && verified.pass);
    assert!(verified.has_report && verified.has_gaia);

    // Standalone esp proof-archive-verify succeeds (exit 0) and fails closed on tampered tar.
    let mut v_out = Vec::new();
    let rc_v = execute(
        &[
            "esp".into(),
            "proof-archive-verify".into(),
            "--archive".into(),
            tar_a.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut v_out,
    )
    .await;
    assert_eq!(rc_v, 0, "{}", String::from_utf8_lossy(&v_out));
    let v_doc: Value = serde_json::from_slice(&v_out).unwrap();
    assert_eq!(v_doc["ok"], true);
    assert_eq!(v_doc["archive"]["verified"], true);

    // Standalone esp proof-extract extracts verified files, confirms verify_proof_bundle PASS,
    // and refuses non-empty target collision on second attempt!
    let extracted_dir = dir.path().join("extracted-cli");
    let mut ext_out = Vec::new();
    let rc_ext = execute(
        &[
            "esp".into(),
            "proof-extract".into(),
            "--archive".into(),
            tar_a.display().to_string(),
            "--out-dir".into(),
            extracted_dir.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut ext_out,
    )
    .await;
    assert_eq!(rc_ext, 0, "{}", String::from_utf8_lossy(&ext_out));
    let ext_doc: Value = serde_json::from_slice(&ext_out).unwrap();
    assert_eq!(ext_doc["ok"], true);
    assert_eq!(ext_doc["extraction"]["verified"], true);
    assert!(
        atlas_espressif::verify_proof_bundle(&extracted_dir)
            .unwrap()
            .pass
    );

    // Standalone esp proof-summary-md emits PR-ready Markdown omitting `min` and verifies SHA-256.
    let summary_md_path = dir.path().join("PR-SUMMARY.md");
    let mut sum_out = Vec::new();
    let rc_sum = execute(
        &[
            "esp".into(),
            "proof-summary-md".into(),
            "--archive".into(),
            tar_a.display().to_string(),
            "--out".into(),
            summary_md_path.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut sum_out,
    )
    .await;
    assert_eq!(rc_sum, 0, "{}", String::from_utf8_lossy(&sum_out));
    let sum_doc: Value = serde_json::from_slice(&sum_out).unwrap();
    assert_eq!(sum_doc["ok"], true);
    assert_eq!(sum_doc["summary"]["verified"], true);
    assert_eq!(sum_doc["summary"]["diagnostics_severity"], "ok");
    let md_written = std::fs::read_to_string(&summary_md_path).unwrap();
    assert!(md_written.contains("## Hardware Proof Summary — PASS"));
    assert!(md_written.contains("| Board / Serial |"));
    assert!(
        !md_written.to_ascii_lowercase().contains("min"),
        "{md_written}"
    );

    let mut ext_collide = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "proof-extract".into(),
                "--archive".into(),
                tar_a.display().to_string(),
                "--out-dir".into(),
                extracted_dir.display().to_string(),
                "--json".into(),
            ],
            &env,
            &mut ext_collide,
        )
        .await,
        1
    );

    // Tamper tar_b -> BOTH proof-archive-verify and proof-extract exit 1 fail-closed!
    let mut bad_tar = std::fs::read(&tar_b).unwrap();
    bad_tar[512] ^= 0x01;
    std::fs::write(&tar_b, bad_tar).unwrap();
    let mut v_bad = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "proof-archive-verify".into(),
                "--archive".into(),
                tar_b.display().to_string(),
                "--json".into(),
            ],
            &env,
            &mut v_bad,
        )
        .await,
        1
    );
    let mut ext_bad = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "proof-extract".into(),
                "--archive".into(),
                tar_b.display().to_string(),
                "--out-dir".into(),
                dir.path().join("never-extracted").display().to_string(),
                "--json".into(),
            ],
            &env,
            &mut ext_bad,
        )
        .await,
        1
    );

    // Tamper bundle -> proof-archive fails closed (exit 1)!
    let md_path = bundle_dir.join(atlas_espressif::BENCH_TABLE_MD_FILE);
    let orig = std::fs::read_to_string(&md_path).unwrap();
    std::fs::write(&md_path, format!("{orig}x")).unwrap();
    let mut bad_out = Vec::new();
    let rc_bad = execute(
        &[
            "esp".into(),
            "proof-archive".into(),
            "--bundle-dir".into(),
            bundle_dir.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut bad_out,
    )
    .await;
    assert_eq!(rc_bad, 1);
}

#[cfg(unix)]
#[tokio::test]
async fn esp_ui_proxy_serves_http_and_refuses_non_loopback_and_unallowlisted_usb() {
    use std::io::{Read, Write};
    use std::net::{Shutdown, TcpStream};
    use std::os::unix::net::UnixListener;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use atlas_espressif::{
        FLAG_FIN, FrameDecoder, KIND_CLOSE, KIND_DATA, KIND_OPEN, KIND_PING, KIND_PONG,
        encode_frame,
    };

    #[derive(Clone, Default)]
    struct SharedBuf(Arc<Mutex<Vec<u8>>>);
    impl Write for SharedBuf {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("hmcu-sim.sock");
    let listener = UnixListener::bind(&sock_path).unwrap();

    // 1. Refuse non-loopback bind, traversal in --unix, and disallowed serial port (1a86:55d2).
    let mut env_refuse = Env::new(None);
    env_refuse.esp_ports = Some(Arc::new(FakePorts(vec![SerialPortInfo {
        path: PathBuf::from("/dev/ttyACM0"),
        vid: 0x1a86,
        pid: 0x55d2,
        serial: Some("5B7C000001".into()),
        product: Some("USB Dual_Serial".into()),
        usb_port: Some("1-3.2".into()),
    }])));
    let mut out_err = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-proxy".into(),
                "--unix".into(),
                sock_path.display().to_string(),
                "--bind".into(),
                "0.0.0.0:5810".into(),
                "--json".into(),
            ],
            &env_refuse,
            &mut out_err,
        )
        .await,
        1
    );
    out_err.clear();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-proxy".into(),
                "--unix".into(),
                "../escape.sock".into(),
                "--json".into(),
            ],
            &env_refuse,
            &mut out_err,
        )
        .await,
        1
    );
    out_err.clear();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-proxy".into(),
                "--port".into(),
                "/dev/ttyACM0".into(),
                "--json".into(),
            ],
            &env_refuse,
            &mut out_err,
        )
        .await,
        1
    );

    // 2. Spawn simulated HMCU v1 device on the Unix socket.
    let dev_stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let dev_stop_clone = Arc::clone(&dev_stop);
    let dev_thread = std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        let _ = conn.set_read_timeout(Some(Duration::from_millis(50)));
        let mut dec = FrameDecoder::new();
        let mut buf = [0u8; 2048];
        let mut reqs: std::collections::HashMap<u16, Vec<u8>> = std::collections::HashMap::new();
        while !dev_stop_clone.load(std::sync::atomic::Ordering::Relaxed) {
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
                                    let body = "<html><body><h1>MCU UI OK</h1></body></html>";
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

    // 3. Launch `atlas-next esp ui-proxy --unix <sock> --bind 127.0.0.1:0 --json`.
    let stop_notify = Arc::new(tokio::sync::Notify::new());
    let mut env = Env::new(None);
    env.stop = Some(Arc::clone(&stop_notify));
    let shared_out = SharedBuf::default();
    let shared_out_reader = shared_out.clone();
    let sock_arg = sock_path.display().to_string();
    let stop_for_client = Arc::clone(&stop_notify);

    let client_task = async move {
        // Wait for the JSON "ready" line to get the ephemeral loopback address.
        let deadline = Instant::now() + Duration::from_secs(3);
        let ready_doc: Value = loop {
            let snapshot = String::from_utf8(shared_out_reader.0.lock().unwrap().clone()).unwrap();
            if let Some(first_line) = snapshot.lines().next()
                && !first_line.is_empty()
            {
                break serde_json::from_str(first_line).unwrap();
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for ui-proxy ready line"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        assert_eq!(ready_doc["ok"], true);
        assert_eq!(ready_doc["event"], "ready");
        let listen_addr = ready_doc["tunnel"]["listen_addr"]
            .as_str()
            .unwrap()
            .to_owned();

        // Perform a real HTTP GET through the loopback reverse-proxy.
        let http_text = tokio::task::spawn_blocking(move || {
            let mut tcp = TcpStream::connect(&listen_addr).unwrap();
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
        assert!(http_text.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(http_text.contains("<h1>MCU UI OK</h1>"));

        // Allow initial PING/PONG RTT to settle, then stop cleanly.
        tokio::time::sleep(Duration::from_millis(120)).await;
        stop_for_client.notify_one();
    };

    let mut out_run = shared_out.clone();
    let cli_args = [
        "esp".into(),
        "ui-proxy".into(),
        "--unix".into(),
        sock_arg,
        "--bind".into(),
        "127.0.0.1:0".into(),
        "--json".into(),
    ];
    let (rc, ()) = tokio::join!(execute(&cli_args, &env, &mut out_run), client_task);
    assert_eq!(rc, 0);

    let full_out = String::from_utf8(shared_out.0.lock().unwrap().clone()).unwrap();
    let lines: Vec<&str> = full_out.lines().collect();
    assert_eq!(
        lines.len(),
        2,
        "expected ready + stopped JSON lines: {full_out}"
    );
    let stopped_doc: Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(stopped_doc["ok"], true);
    assert_eq!(stopped_doc["event"], "stopped");
    assert!(stopped_doc["tunnel"]["frames_ok"].as_u64().unwrap() >= 2);
    assert!(stopped_doc["tunnel"]["total_streams"].as_u64().unwrap() >= 1);
    assert!(stopped_doc["tunnel"]["pongs_received"].as_u64().unwrap() >= 1);
    assert!(stopped_doc["tunnel"]["rtt_ms"].is_number());

    dev_stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = dev_thread.join();
}

#[cfg(unix)]
#[tokio::test]
async fn esp_ui_probe_reports_rtt_timeout_and_refuses_unallowlisted_usb() {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;
    use std::time::Duration;

    use atlas_espressif::{FrameDecoder, KIND_PING, KIND_PONG, encode_frame};

    let dir = tempfile::tempdir().unwrap();
    let ok_sock = dir.path().join("cli-probe-ok.sock");
    let silent_sock = dir.path().join("cli-probe-silent.sock");
    let ok_listener = UnixListener::bind(&ok_sock).unwrap();
    let silent_listener = UnixListener::bind(&silent_sock).unwrap();

    // 1. Disallowed 1a86:55d2 port is refused fail-closed.
    let mut env_refuse = Env::new(None);
    env_refuse.esp_ports = Some(Arc::new(FakePorts(vec![SerialPortInfo {
        path: PathBuf::from("/dev/ttyACM0"),
        vid: 0x1a86,
        pid: 0x55d2,
        serial: Some("5B7C000001".into()),
        product: Some("USB Dual_Serial".into()),
        usb_port: Some("1-3.2".into()),
    }])));
    let mut err_out = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-probe".into(),
                "--port".into(),
                "/dev/ttyACM0".into(),
                "--json".into(),
            ],
            &env_refuse,
            &mut err_out,
        )
        .await,
        1
    );

    // 2. Responsive Unix socket -> exit 0 + rtt_ms populated.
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
                        let pong = encode_frame(KIND_PONG, 0, 0, &frame.payload).unwrap();
                        let _ = conn.write_all(&pong);
                        return;
                    }
                }
            }
        }
    });

    let env = Env::new(None);
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-probe".into(),
            "--unix".into(),
            ok_sock.display().to_string(),
            "--timeout-ms".into(),
            "500".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_doc: Value = serde_json::from_slice(&ok_out).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["probe"]["responsive"], true);
    assert!(ok_doc["probe"]["rtt_ms"].is_number());
    ok_thread.join().unwrap();

    // 3. Silent Unix socket -> exit 1 + responsive=false.
    let silent_stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let silent_stop_bg = Arc::clone(&silent_stop);
    let silent_thread = std::thread::spawn(move || {
        let (_conn, _) = silent_listener.accept().unwrap();
        while !silent_stop_bg.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let mut silent_out = Vec::new();
    let rc_silent = execute(
        &[
            "esp".into(),
            "ui-probe".into(),
            "--unix".into(),
            silent_sock.display().to_string(),
            "--timeout-ms".into(),
            "80".into(),
            "--json".into(),
        ],
        &env,
        &mut silent_out,
    )
    .await;
    assert_eq!(rc_silent, 1, "{}", String::from_utf8_lossy(&silent_out));
    let silent_doc: Value = serde_json::from_slice(&silent_out).unwrap();
    assert_eq!(silent_doc["ok"], false);
    assert_eq!(silent_doc["probe"]["responsive"], false);
    silent_stop.store(true, std::sync::atomic::Ordering::Relaxed);
    silent_thread.join().unwrap();
}

#[tokio::test]
async fn esp_ui_discover_probes_local_health_and_refuses_public_targets() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        let mut req = [0u8; 512];
        let _ = conn.read(&mut req);
        let body = r#"{"ok":true,"service":"helios-mcu","version":"0.2.1","runtime":"no_std-mcu"}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = conn.write_all(resp.as_bytes());
    });

    let env = Env::new(None);

    // 1. Public IP and CIDR are refused fail-closed.
    let mut bad_out = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-discover".into(),
                "--no-host-scan".into(),
                "--ip".into(),
                "8.8.8.8".into(),
                "--json".into(),
            ],
            &env,
            &mut bad_out,
        )
        .await,
        1
    );
    bad_out.clear();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-discover".into(),
                "--no-host-scan".into(),
                "--cidr".into(),
                "1.1.1.0/29".into(),
                "--json".into(),
            ],
            &env,
            &mut bad_out,
        )
        .await,
        1
    );

    // 2. Local loopback health endpoint is discovered with runtime/service/version metadata.
    let mut ok_out = Vec::new();
    let rc = execute(
        &[
            "esp".into(),
            "ui-discover".into(),
            "--no-host-scan".into(),
            "--ip".into(),
            format!("http://{addr}/"),
            "--timeout-ms".into(),
            "400".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    server.join().unwrap();
    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&ok_out));
    let doc: Value = serde_json::from_slice(&ok_out).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["action"], "ui-discover");
    assert_eq!(doc["report"]["endpoints"].as_array().unwrap().len(), 1);
    assert_eq!(doc["report"]["endpoints"][0]["service"], "helios-mcu");
    assert_eq!(doc["report"]["endpoints"][0]["version"], "0.2.1");
    assert_eq!(doc["report"]["endpoints"][0]["runtime"], "no_std-mcu");
    assert_eq!(doc["report"]["endpoints"][0]["is_mcu_runtime"], true);
}

#[tokio::test]
async fn esp_ui_metrics_fetches_loopback_metrics_omits_min_and_refuses_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let env = Env::new(None);

    // 1. Refuse public IP fail-closed.
    let mut bad_out = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-metrics".into(),
                "--url".into(),
                "http://8.8.8.8/".into(),
                "--json".into(),
            ],
            &env,
            &mut bad_out,
        )
        .await,
        1
    );

    // 2. Fetch live loopback /v1/metrics + /v1/outputs + /v1/health.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        for _ in 0..3 {
            let (mut conn, _) = listener.accept().unwrap();
            let mut req = [0u8; 512];
            let n = conn.read(&mut req).unwrap_or(0);
            let head = String::from_utf8_lossy(&req[..n]);
            let body = if head.starts_with("GET /v1/metrics ") {
                r#"{"cpu":0.38,"temperature_c":57.5,"vision":{"fps":36.0,"det_min_us":50,"det_avg_us":6200,"det_p50_us":6000,"det_p90_us":7000,"det_p99_us":8200,"det_max_us":9100}}"#
            } else if head.starts_with("GET /v1/outputs ") {
                r#"[{"pipeline":"p0","port":"detections","value":{"detections":[{"id":3},{"id":5}]}}]"#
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

    let mut ok_out = Vec::new();
    let rc = execute(
        &[
            "esp".into(),
            "ui-metrics".into(),
            "--url".into(),
            format!("http://{addr}/"),
            "--timeout-ms".into(),
            "400".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    server.join().unwrap();
    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&ok_out));
    let raw = String::from_utf8(ok_out).unwrap();
    assert!(
        !raw.contains("\"min") && !raw.contains("det_min_us"),
        "{raw}"
    );
    let doc: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["metrics"]["fps"], 36.0);
    assert_eq!(doc["metrics"]["det_avg_us"], 6200);
    assert_eq!(doc["metrics"]["tags_detected"], 2);
    assert_eq!(doc["metrics"]["temp_c"], 57.5);
    assert_eq!(doc["metrics"]["runtime"], "no_std");
    assert_eq!(doc["metrics"]["is_mcu_runtime"], true);
    assert_eq!(doc["faulted"], false);

    // 3. Degraded / faulted `/v1/health` surfaces `fault` and `fault_detail` fail-loudly in both
    //    `esp ui-discover` and `esp ui-metrics`.
    let fault_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let fault_addr = fault_listener.local_addr().unwrap();
    let fault_server = std::thread::spawn(move || {
        for _ in 0..4 {
            let (mut conn, _) = fault_listener.accept().unwrap();
            let mut req = [0u8; 512];
            let n = conn.read(&mut req).unwrap_or(0);
            let head = String::from_utf8_lossy(&req[..n]);
            let body = if head.starts_with("GET /v1/metrics ") {
                r#"{"cpu":0.20,"temperature_c":51.0,"vision":{"fps":0.0,"det_avg_us":0,"det_p50_us":0,"det_p90_us":0,"det_p99_us":0,"det_max_us":0}}"#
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

    let mut disc_fault_out = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-discover".into(),
                "--no-host-scan".into(),
                "--ip".into(),
                format!("http://{fault_addr}/"),
                "--timeout-ms".into(),
                "400".into(),
                "--json".into(),
            ],
            &env,
            &mut disc_fault_out,
        )
        .await,
        0
    );
    let df_doc: Value = serde_json::from_slice(&disc_fault_out).unwrap();
    assert_eq!(
        df_doc["report"]["endpoints"][0]["health_status"],
        "degraded"
    );
    assert_eq!(df_doc["report"]["endpoints"][0]["fault"], "csi_timeout");
    assert_eq!(
        df_doc["report"]["endpoints"][0]["fault_detail"],
        "csi=250ms isp_int=0x10000006"
    );

    let mut met_fault_out = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-metrics".into(),
                "--url".into(),
                format!("http://{fault_addr}/"),
                "--timeout-ms".into(),
                "400".into(),
                "--json".into(),
            ],
            &env,
            &mut met_fault_out,
        )
        .await,
        0
    );
    fault_server.join().unwrap();
    let mf_doc: Value = serde_json::from_slice(&met_fault_out).unwrap();
    assert_eq!(mf_doc["faulted"], true);
    assert_eq!(mf_doc["metrics"]["health_status"], "degraded");
    assert_eq!(mf_doc["metrics"]["fault"], "csi_timeout");
    assert_eq!(
        mf_doc["metrics"]["fault_detail"],
        "csi=250ms isp_int=0x10000006"
    );
}

#[tokio::test]
async fn esp_ui_report_exports_healthy_and_faulted_multi_board_report_omitting_min() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let env = Env::new(None);
    let dir = tempfile::tempdir().unwrap();

    // 1. Refuse public IP and `..` --out traversal fail-closed.
    let mut err_out = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-report".into(),
                "--url".into(),
                "http://8.8.8.8/".into(),
                "--json".into(),
            ],
            &env,
            &mut err_out,
        )
        .await,
        1
    );

    // 2. Two loopback boards: one healthy (36.0 FPS), one faulted (csi_timeout).
    let ok_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ok_addr = ok_listener.local_addr().unwrap();
    let ok_server = std::thread::spawn(move || {
        // Serve 2 rounds (one 2-board report + one 1-board healthy report) = 6 requests.
        for _ in 0..6 {
            let (mut conn, _) = ok_listener.accept().unwrap();
            let mut req = [0u8; 512];
            let n = conn.read(&mut req).unwrap_or(0);
            let head = String::from_utf8_lossy(&req[..n]);
            let body = if head.starts_with("GET /v1/metrics ") {
                r#"{"cpu":0.40,"temperature_c":58.0,"vision":{"fps":36.0,"det_min_us":50,"det_avg_us":6200,"det_p50_us":6000,"det_p90_us":7000,"det_p99_us":8200,"det_max_us":9100}}"#
            } else if head.starts_with("GET /v1/outputs ") {
                r#"[{"pipeline":"p0","port":"detections","value":{"detections":[{"id":1},{"id":2},{"id":3}]}}]"#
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
                r#"{"cpu":0.20,"temperature_c":51.0,"vision":{"fps":0.0,"det_avg_us":0,"det_p50_us":0,"det_p90_us":0,"det_p99_us":0,"det_max_us":0}}"#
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

    // Multi-board report with 1 faulted board -> exit 1 (fail-loud), writes Markdown, omits min.
    let report_path = dir.path().join("fleet-incident.md");
    let mut mix_out = Vec::new();
    let rc_mix = execute(
        &[
            "esp".into(),
            "ui-report".into(),
            "--url".into(),
            format!("http://{ok_addr}/"),
            "--url".into(),
            format!("http://{fault_addr}/"),
            "--out".into(),
            report_path.display().to_string(),
            "--timeout-ms".into(),
            "400".into(),
            "--json".into(),
        ],
        &env,
        &mut mix_out,
    )
    .await;
    fault_server.join().unwrap();
    assert_eq!(rc_mix, 1, "{}", String::from_utf8_lossy(&mix_out));
    let raw_mix = String::from_utf8(mix_out).unwrap();
    assert!(!raw_mix.contains("\"min") && !raw_mix.contains("det_min_us"));
    let doc_mix: Value = serde_json::from_str(&raw_mix).unwrap();
    assert_eq!(doc_mix["ok"], false);
    assert_eq!(doc_mix["report"]["board_count"], 2);
    assert_eq!(doc_mix["report"]["healthy_count"], 1);
    assert_eq!(doc_mix["report"]["faulted_count"], 1);
    let md_disk = std::fs::read_to_string(&report_path).unwrap();
    assert!(md_disk.contains("FAULT: csi_timeout"));
    assert!(md_disk.contains("csi=250ms isp_int=0x10000006"));
    assert!(!md_disk.contains("| MIN |"));

    // Healthy-only 1-board report -> exit 0!
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-report".into(),
            "--url".into(),
            format!("http://{ok_addr}/"),
            "--timeout-ms".into(),
            "400".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    ok_server.join().unwrap();
    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let doc_ok: Value = serde_json::from_slice(&ok_out).unwrap();
    assert_eq!(doc_ok["ok"], true);
    assert_eq!(doc_ok["report"]["pass"], true);
}

#[tokio::test]
async fn esp_ui_control_broadcasts_camera_and_pipeline_patches_and_refuses_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let env = Env::new(None);

    // 1. Refuse public IP fail-closed.
    let mut bad_out = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-control".into(),
                "--url".into(),
                "http://8.8.8.8/".into(),
                "--ae".into(),
                "false".into(),
                "--json".into(),
            ],
            &env,
            &mut bad_out,
        )
        .await,
        1
    );

    // 2. Broadcast camera + pipeline patch to 2 loopback boards.
    let spawn_board = || {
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
            for _ in 0..4 {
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

    let (addr_a, seen_a, srv_a) = spawn_board();
    let (addr_b, seen_b, srv_b) = spawn_board();

    let mut ok_out = Vec::new();
    let rc = execute(
        &[
            "esp".into(),
            "ui-control".into(),
            "--url".into(),
            format!("http://{addr_a}/"),
            "--url".into(),
            format!("http://{addr_b}/"),
            "--ae".into(),
            "false".into(),
            "--exposure-us".into(),
            "3500".into(),
            "--gain".into(),
            "2.5".into(),
            "--dictionary".into(),
            "apriltag_16h5".into(),
            "--tag-size-mm".into(),
            "150".into(),
            "--enabled".into(),
            "true".into(),
            "--timeout-ms".into(),
            "500".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    srv_a.join().unwrap();
    srv_b.join().unwrap();

    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&ok_out));
    let doc: Value = serde_json::from_slice(&ok_out).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["total"], 2);
    assert_eq!(doc["succeeded"], 2);
    assert_eq!(doc["failed"], 0);

    for seen in [seen_a, seen_b] {
        let log = seen.lock().unwrap().join("\n");
        assert!(log.contains("PATCH /v1/cameras/cam0/settings"));
        assert!(log.contains("\"exposure_time_us\":3500"));
        assert!(log.contains("PATCH /v1/pipelines/pipe0"));
        assert!(log.contains("\"dictionary\":\"apriltag_16h5\""));
        assert!(log.contains("\"tag_size_mm\":150"));
    }
}

#[tokio::test]
async fn esp_ui_calib_broadcasts_and_refuses_invalid_or_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let env = Env::new(None);

    // 1. Refuse public IP and zero/negative focal length fail-closed.
    for bad_args in [
        vec![
            "esp",
            "ui-calib",
            "--url",
            "http://8.8.8.8/",
            "--width",
            "640",
            "--height",
            "480",
            "--fx",
            "550.0",
            "--fy",
            "550.0",
            "--cx",
            "320.0",
            "--cy",
            "240.0",
            "--json",
        ],
        vec![
            "esp",
            "ui-calib",
            "--url",
            "http://127.0.0.1:5810/",
            "--width",
            "640",
            "--height",
            "480",
            "--fx",
            "0.0",
            "--fy",
            "550.0",
            "--cx",
            "320.0",
            "--cy",
            "240.0",
            "--json",
        ],
        vec![
            "esp",
            "ui-calib",
            "--url",
            "http://127.0.0.1:5810/",
            "--width",
            "8",
            "--height",
            "480",
            "--fx",
            "550.0",
            "--fy",
            "550.0",
            "--cx",
            "320.0",
            "--cy",
            "240.0",
            "--json",
        ],
    ] {
        let mut err_out = Vec::new();
        let argv: Vec<String> = bad_args.into_iter().map(str::to_owned).collect();
        assert_eq!(execute(&argv, &env, &mut err_out).await, 1);
    }

    // 2. Push calibration concurrently to 2 loopback boards.
    let spawn_board = || {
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
            for _ in 0..2 {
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

    let (addr_a, seen_a, srv_a) = spawn_board();
    let (addr_b, seen_b, srv_b) = spawn_board();

    let mut ok_out = Vec::new();
    let rc = execute(
        &[
            "esp".into(),
            "ui-calib".into(),
            "--url".into(),
            format!("http://{addr_a}/"),
            "--url".into(),
            format!("http://{addr_b}/"),
            "--width".into(),
            "640".into(),
            "--height".into(),
            "480".into(),
            "--fx".into(),
            "552.5".into(),
            "--fy".into(),
            "551.0".into(),
            "--cx".into(),
            "321.5".into(),
            "--cy".into(),
            "239.5".into(),
            "--timeout-ms".into(),
            "500".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    srv_a.join().unwrap();
    srv_b.join().unwrap();

    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&ok_out));
    let doc: Value = serde_json::from_slice(&ok_out).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["total"], 2);
    assert_eq!(doc["succeeded"], 2);
    assert_eq!(doc["failed"], 0);

    for seen in [seen_a, seen_b] {
        let log = seen.lock().unwrap().join("\n");
        assert!(log.contains("PUT /v1/cameras/cam0/calibration"));
        assert!(log.contains("\"width\":640"));
        assert!(log.contains("\"height\":480"));
        assert!(log.contains("\"fx\":552.5"));
        assert!(log.contains("\"fy\":551.0"));
        assert!(log.contains("\"cx\":321.5"));
        assert!(log.contains("\"cy\":239.5"));
    }
}

#[tokio::test]
async fn esp_ui_bench_samples_concurrently_enforces_max_ms_ceiling_and_writes_json() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let env = Env::new(None);
    let dir = tempfile::tempdir().unwrap();

    // 1. Fail-closed on public IP or invalid --samples 0.
    for bad_args in [
        vec![
            "esp",
            "ui-bench",
            "--url",
            "http://8.8.8.8/",
            "--samples",
            "2",
            "--json",
        ],
        vec![
            "esp",
            "ui-bench",
            "--url",
            "http://127.0.0.1:5810/",
            "--samples",
            "0",
            "--json",
        ],
    ] {
        let mut err_out = Vec::new();
        let argv: Vec<String> = bad_args.into_iter().map(str::to_owned).collect();
        assert_eq!(execute(&argv, &env, &mut err_out).await, 1);
    }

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
                        r#"{{"runtime":"no_std","temperature_c":42.0,"vision":{{"fps":36.0,"det_avg_us":8000,"det_p50_us":9000,"det_p90_us":12000,"det_p99_us":15000,"det_max_us":{max_us}}}}}"#
                    )
                } else if text.starts_with("GET /v1/outputs ") {
                    r#"[{"port":"detections","value":{"detections":[{"id":7}]}}]"#.into()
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

    // Board A (18ms MAX) serves 3 samples in mixed run + 2 samples in passing run = 5 samples.
    // Board B (42ms MAX) breaches --max-ms 33.3 in mixed run (3 samples).
    let (addr_a, srv_a) = spawn_board(18_000, 5);
    let (addr_b, srv_b) = spawn_board(42_000, 3);

    let out_json = dir.path().join("bench-out.json");
    let mut mixed_out = Vec::new();
    let rc_mix = execute(
        &[
            "esp".into(),
            "ui-bench".into(),
            "--url".into(),
            format!("http://{addr_a}/"),
            "--url".into(),
            format!("http://{addr_b}/"),
            "--samples".into(),
            "3".into(),
            "--interval-ms".into(),
            "0".into(),
            "--max-ms".into(),
            "33.3".into(),
            "--timeout-ms".into(),
            "500".into(),
            "--out".into(),
            out_json.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut mixed_out,
    )
    .await;
    srv_b.join().unwrap();

    assert_eq!(rc_mix, 1, "{}", String::from_utf8_lossy(&mixed_out));
    let raw_mix = String::from_utf8(mixed_out).unwrap();
    assert!(!raw_mix.contains("\"min") && !raw_mix.contains("det_min_us"));
    let doc_mix: Value = serde_json::from_str(&raw_mix).unwrap();
    assert_eq!(doc_mix["ok"], false);
    assert_eq!(doc_mix["total"], 2);
    assert_eq!(doc_mix["passed"], 1);
    assert_eq!(doc_mix["failed"], 1);

    let disk_json = std::fs::read_to_string(&out_json).unwrap();
    assert!(!disk_json.contains("\"min") && !disk_json.contains("det_min_us"));
    assert!(disk_json.contains("atlas.esp-ui-bench"));

    // Passing board alone -> exit 0 and concise human table omitting MIN.
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-bench".into(),
            "--url".into(),
            format!("http://{addr_a}/"),
            "--samples".into(),
            "2".into(),
            "--interval-ms".into(),
            "0".into(),
            "--max-ms".into(),
            "33.3".into(),
            "--timeout-ms".into(),
            "500".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    srv_a.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let table = String::from_utf8(ok_out).unwrap();
    assert!(table.contains("| AVG | P50 | P90 | P99 | MAX | Spike | Floor FPS |"));
    assert!(table.contains("18.00ms"));
    assert!(table.contains("2.00x"));
    assert!(!table.contains("| MIN |"));
}

#[tokio::test]
async fn esp_ui_snapshot_captures_mjpeg_and_jpeg_bundles_concurrently_and_refuses_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let env = Env::new(None);
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path().join("snaps");

    // 1. Fail-closed on public IP or unsafe out-dir traversal.
    for bad_args in [
        vec![
            "esp",
            "ui-snapshot",
            "--url",
            "http://8.8.8.8/",
            "--out-dir",
            "/tmp/nope",
            "--json",
        ],
        vec![
            "esp",
            "ui-snapshot",
            "--url",
            "http://127.0.0.1:5810/",
            "--out-dir",
            "../escape",
            "--json",
        ],
    ] {
        let mut err_out = Vec::new();
        let argv: Vec<String> = bad_args.into_iter().map(str::to_owned).collect();
        assert_eq!(execute(&argv, &env, &mut err_out).await, 1);
    }

    let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0x11, 0x22, 0xFF, 0xD9];

    let spawn_board = |multipart: bool, jpeg: Vec<u8>| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for _ in 0..7 {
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

    let (addr_a, srv_a) = spawn_board(true, sample_jpeg.clone());
    let (addr_b, srv_b) = spawn_board(false, sample_jpeg.clone());

    let mut ok_out = Vec::new();
    let rc = execute(
        &[
            "esp".into(),
            "ui-snapshot".into(),
            "--url".into(),
            format!("http://{addr_a}/"),
            "--url".into(),
            format!("http://{addr_b}/"),
            "--out-dir".into(),
            out_dir.display().to_string(),
            "--timeout-ms".into(),
            "1000".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    srv_a.join().unwrap();
    srv_b.join().unwrap();

    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&ok_out));
    let raw = String::from_utf8(ok_out).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));
    let doc: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["total"], 2);
    assert_eq!(doc["succeeded"], 2);
    for snap in doc["snapshots"].as_array().unwrap() {
        assert_eq!(snap["ok"], true);
        assert_eq!(snap["jpeg_bytes"], sample_jpeg.len() as u64);
        assert_eq!(snap["tags_detected"], 2);
        let jpg_path = snap["jpg_path"].as_str().unwrap();
        let json_path = snap["json_path"].as_str().unwrap();
        assert_eq!(std::fs::read(jpg_path).unwrap(), sample_jpeg);
        let meta = std::fs::read_to_string(json_path).unwrap();
        assert!(!meta.contains("\"min") && !meta.contains("det_min_us"));
        assert!(meta.contains("atlas.esp-ui-snapshot"));
    }
}

#[tokio::test]
async fn esp_ui_smoke_verifies_concurrent_boards_and_fails_on_fifo_truncation_or_public_ip() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let env = Env::new(None);

    // 1. Fail-closed on public IP.
    let mut bad_out = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-smoke".into(),
                "--url".into(),
                "http://8.8.8.8/".into(),
                "--json".into(),
            ],
            &env,
            &mut bad_out,
        )
        .await,
        1
    );

    let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0x77, 0x88, 0xFF, 0xD9];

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

    // Board A passes (2 rounds); Board B rejects > 200B headers (1 round).
    let (addr_a, srv_a) = spawn_board(false, 2, sample_jpeg.clone());
    let (addr_b, srv_b) = spawn_board(true, 1, sample_jpeg);

    let mut mix_out = Vec::new();
    let rc_mix = execute(
        &[
            "esp".into(),
            "ui-smoke".into(),
            "--url".into(),
            format!("http://{addr_a}/"),
            "--url".into(),
            format!("http://{addr_b}/"),
            "--timeout-ms".into(),
            "1500".into(),
            "--json".into(),
        ],
        &env,
        &mut mix_out,
    )
    .await;
    srv_b.join().unwrap();

    assert_eq!(rc_mix, 1, "{}", String::from_utf8_lossy(&mix_out));
    let raw_mix = String::from_utf8(mix_out).unwrap();
    assert!(!raw_mix.contains("\"min") && !raw_mix.contains("det_min_us"));
    let doc: Value = serde_json::from_str(&raw_mix).unwrap();
    assert_eq!(doc["ok"], false);
    assert_eq!(doc["total"], 2);
    assert_eq!(doc["passed"], 1);
    assert_eq!(doc["failed"], 1);

    // Passing board alone -> exit 0 and crisp table.
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-smoke".into(),
            "--url".into(),
            format!("http://{addr_a}/"),
            "--timeout-ms".into(),
            "1500".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    srv_a.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let table = String::from_utf8(ok_out).unwrap();
    assert!(
        table.contains("| Board | Status | Index | Hdr RTT | API | Preview | 4x Burst | Fault |")
    );
    assert!(table.contains("| PASS |"));
    assert!(table.contains("5/5"));
    assert!(table.contains("4/4"));
    assert!(!table.contains("| MIN |"));
}

#[tokio::test]
async fn esp_ui_watch_streams_ndjson_lines_and_honors_fail_on_max_and_fail_on_fault() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let env = Env::new(None);

    // 1. Fail-closed on public IP.
    let mut bad_out = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-watch".into(),
                "--url".into(),
                "http://8.8.8.8/".into(),
                "--ticks".into(),
                "1".into(),
                "--json".into(),
            ],
            &env,
            &mut bad_out,
        )
        .await,
        1
    );

    let spawn_board = |det_max_us: u64, faulted: bool, ticks: usize| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for _ in 0..(ticks * 3) {
                let (mut conn, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let n = conn.read(&mut buf).unwrap_or(0);
                let text = String::from_utf8_lossy(&buf[..n]);
                let body = if text.starts_with("GET /v1/metrics ") {
                    format!(
                        r#"{{"temperature_c":42.0,"vision":{{"fps":36.0,"det_p50_us":9000,"det_max_us":{det_max_us}}}}}"#
                    )
                } else if text.starts_with("GET /v1/outputs ") {
                    r#"[{"port":"detections","value":{"detections":[{"id":2},{"id":7}]}}]"#.into()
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

    // Board A (15ms MAX, healthy): 2 ticks NDJSON + 2 ticks human = 4 ticks.
    // Board B (40ms MAX, faulted): 2 ticks NDJSON.
    let (addr_a, srv_a) = spawn_board(15_000, false, 4);
    let (addr_b, srv_b) = spawn_board(40_000, true, 2);

    // 2. NDJSON multi-board watch with --fail-on-max --fail-on-fault -> exit 1!
    let mut ndjson_out = Vec::new();
    let rc_fail = execute(
        &[
            "esp".into(),
            "ui-watch".into(),
            "--url".into(),
            format!("http://{addr_a}/"),
            "--url".into(),
            format!("http://{addr_b}/"),
            "--interval-ms".into(),
            "0".into(),
            "--ticks".into(),
            "2".into(),
            "--max-ms".into(),
            "33.3".into(),
            "--fail-on-max".into(),
            "--fail-on-fault".into(),
            "--timeout-ms".into(),
            "1000".into(),
            "--json".into(),
        ],
        &env,
        &mut ndjson_out,
    )
    .await;
    srv_b.join().unwrap();

    assert_eq!(rc_fail, 1, "{}", String::from_utf8_lossy(&ndjson_out));
    let raw = String::from_utf8(ndjson_out).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));
    let lines: Vec<&str> = raw.lines().collect();
    assert_eq!(lines.len(), 4, "2 ticks * 2 boards = 4 NDJSON lines: {raw}");
    let first: Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(first["tick"], 1);
    assert_eq!(first["board"]["tag_ids"], serde_json::json!([2, 7]));

    // 3. Human ticker on healthy Board A with --fail-on-max --fail-on-fault -> exit 0!
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-watch".into(),
            "--url".into(),
            format!("http://{addr_a}/"),
            "--interval-ms".into(),
            "0".into(),
            "--ticks".into(),
            "2".into(),
            "--max-ms".into(),
            "33.3".into(),
            "--fail-on-max".into(),
            "--fail-on-fault".into(),
            "--timeout-ms".into(),
            "1000".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    srv_a.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let text = String::from_utf8(ok_out).unwrap();
    assert!(text.contains("tick=1 [OK] node-a"));
    assert!(text.contains("tags=2[2,7]"));
    assert!(!text.to_ascii_lowercase().contains("min"));
}

#[tokio::test]
async fn esp_ui_calib_read_audits_hfov_and_from_dmca_verifies_crc_before_push() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let env = Env::new(None);
    let dir = tempfile::tempdir().unwrap();

    let orig = atlas_espressif::CameraCalibrationPayload {
        width: 640,
        height: 480,
        fx: 554.25,
        fy: 554.0,
        cx: 320.0,
        cy: 240.0,
    };
    let good_blob = atlas_espressif::encode_dmca_calibration_blob(&orig).unwrap();
    let good_path = dir.path().join("calib.dmca.bin");
    std::fs::write(&good_path, good_blob).unwrap();

    let mut bad_blob = good_blob;
    bad_blob[127] ^= 0xFF;
    let bad_path = dir.path().join("corrupt.dmca.bin");
    std::fs::write(&bad_path, bad_blob).unwrap();

    // 1. Corrupt DMCA CRC fails closed before opening any socket.
    let mut bad_out = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-calib".into(),
                "--url".into(),
                "http://127.0.0.1:5810/".into(),
                "--from-dmca".into(),
                bad_path.display().to_string(),
                "--json".into(),
            ],
            &env,
            &mut bad_out,
        )
        .await,
        1
    );

    // 2. Live loopback board handling:
    //    - 2 reqs for --from-dmca push (GET /v1/cameras + PUT /v1/cameras/cam0/calibration)
    //    - 2 reqs for --read JSON (GET /v1/cameras + GET /v1/cameras/cam0/calibration)
    //    - 2 reqs for --read table (GET /v1/cameras + GET /v1/cameras/cam0/calibration)
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen_bg = Arc::clone(&seen);
    let srv = std::thread::spawn(move || {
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
        for _ in 0..6 {
            let (mut conn, _) = listener.accept().unwrap();
            let text = read_full_http(&mut conn);
            seen_bg.lock().unwrap().push(text.clone());
            let body = if text.starts_with("GET /v1/cameras ") {
                r#"[{"id":"cam0"}]"#
            } else {
                r#"{"calibrations":[{"width":640,"height":480,"fx":554.25,"fy":554.0,"cx":320.0,"cy":240.0}]}"#
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = conn.write_all(resp.as_bytes());
        }
    });

    let mut push_out = Vec::new();
    let rc_push = execute(
        &[
            "esp".into(),
            "ui-calib".into(),
            "--url".into(),
            format!("http://{addr}/"),
            "--from-dmca".into(),
            good_path.display().to_string(),
            "--timeout-ms".into(),
            "1000".into(),
            "--json".into(),
        ],
        &env,
        &mut push_out,
    )
    .await;
    assert_eq!(rc_push, 0, "{}", String::from_utf8_lossy(&push_out));
    let push_doc: Value = serde_json::from_slice(&push_out).unwrap();
    assert_eq!(push_doc["ok"], true);
    assert_eq!(push_doc["succeeded"], 1);

    let mut read_json_out = Vec::new();
    let rc_rj = execute(
        &[
            "esp".into(),
            "ui-calib".into(),
            "--url".into(),
            format!("http://{addr}/"),
            "--read".into(),
            "--timeout-ms".into(),
            "1000".into(),
            "--json".into(),
        ],
        &env,
        &mut read_json_out,
    )
    .await;
    assert_eq!(rc_rj, 0, "{}", String::from_utf8_lossy(&read_json_out));
    let rj_str = String::from_utf8(read_json_out).unwrap();
    assert!(!rj_str.contains("\"min") && !rj_str.contains("det_min_us"));
    let rj_doc: Value = serde_json::from_str(&rj_str).unwrap();
    assert_eq!(rj_doc["ok"], true);
    assert_eq!(rj_doc["boards"][0]["width"], 640);
    assert_eq!(rj_doc["boards"][0]["fx"], 554.25);

    let mut read_tbl_out = Vec::new();
    let rc_rt = execute(
        &[
            "esp".into(),
            "ui-calib".into(),
            "--url".into(),
            format!("http://{addr}/"),
            "--read".into(),
            "--timeout-ms".into(),
            "1000".into(),
        ],
        &env,
        &mut read_tbl_out,
    )
    .await;
    srv.join().unwrap();

    assert_eq!(rc_rt, 0, "{}", String::from_utf8_lossy(&read_tbl_out));
    let tbl = String::from_utf8(read_tbl_out).unwrap();
    assert!(tbl.contains("| Board | Status | Camera | Res | fx | fy | cx | cy | H-FoV |"));
    assert!(tbl.contains("640x480"));
    assert!(tbl.contains("60.0°"));
    assert!(!tbl.contains("| MIN |"));

    let log = seen.lock().unwrap().join("\n");
    assert!(log.contains("PUT /v1/cameras/cam0/calibration"));
    assert!(log.contains("\"fx\":554.25"));
}

#[tokio::test]
async fn esp_ui_record_audits_concurrent_boards_exports_bundle_and_fails_on_drift_or_flip() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let env = Env::new(None);
    let dir = tempfile::tempdir().unwrap();

    // 1. Fail-closed on public IP or frames=0.
    for bad in [
        vec![
            "esp",
            "ui-record",
            "--url",
            "http://8.8.8.8/",
            "--frames",
            "2",
            "--json",
        ],
        vec![
            "esp",
            "ui-record",
            "--url",
            "http://127.0.0.1:5810/",
            "--frames",
            "0",
            "--json",
        ],
    ] {
        let mut err_out = Vec::new();
        let argv: Vec<String> = bad.into_iter().map(str::to_owned).collect();
        assert_eq!(execute(&argv, &env, &mut err_out).await, 1);
    }

    let stable_frame = r#"[{"port":"detections","value":{"detections":[{"id":4,"corners":[{"x":100.0,"y":100.0},{"x":200.0,"y":100.0},{"x":200.0,"y":200.0},{"x":100.0,"y":200.0}]}]}},{"port":"poses","value":{"poses":[{"id":4,"translation":{"x":0.0,"y":0.0,"z":1.0},"rotation":{"w":1.0,"x":0.0,"y":0.0,"z":0.0}}]}}]"#;
    let drifted_frame = r#"[{"port":"detections","value":{"detections":[{"id":4,"corners":[{"x":100.0,"y":100.0},{"x":200.0,"y":100.0},{"x":230.0,"y":200.0},{"x":70.0,"y":200.0}]}]}},{"port":"poses","value":{"poses":[{"id":4,"translation":{"x":0.0,"y":0.0,"z":1.0},"rotation":{"w":0.6,"x":0.8,"y":0.0,"z":0.0}}]}}]"#;
    let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0xAB, 0xCD, 0xFF, 0xD9];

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

    // Board A stable (2 rounds * 3 frames); Board B drifts + flips (1 round * 3 frames).
    let (addr_a, srv_a) = spawn_board(false, 2, 3, sample_jpeg.clone());
    let (addr_b, srv_b) = spawn_board(true, 1, 3, sample_jpeg.clone());

    let out_mix = dir.path().join("rec-mix");
    let mut mix_buf = Vec::new();
    let rc_mix = execute(
        &[
            "esp".into(),
            "ui-record".into(),
            "--url".into(),
            format!("http://{addr_a}/"),
            "--url".into(),
            format!("http://{addr_b}/"),
            "--frames".into(),
            "3".into(),
            "--interval-ms".into(),
            "0".into(),
            "--out-dir".into(),
            out_mix.display().to_string(),
            "--max-skew-pct".into(),
            "15.0".into(),
            "--max-jitter-px".into(),
            "8.0".into(),
            "--max-pose-flips".into(),
            "0".into(),
            "--timeout-ms".into(),
            "1000".into(),
            "--json".into(),
        ],
        &env,
        &mut mix_buf,
    )
    .await;
    srv_b.join().unwrap();

    assert_eq!(rc_mix, 1, "{}", String::from_utf8_lossy(&mix_buf));
    let raw_mix = String::from_utf8(mix_buf).unwrap();
    assert!(!raw_mix.contains("\"min") && !raw_mix.contains("det_min_us"));
    let doc: Value = serde_json::from_str(&raw_mix).unwrap();
    assert_eq!(doc["ok"], false);
    assert_eq!(doc["total"], 2);
    assert_eq!(doc["passed"], 1);
    assert_eq!(doc["failed"], 1);

    // Passing Board A alone -> exit 0, exports summary.json + frame0.jpg, crisp table.
    let out_ok = dir.path().join("rec-ok");
    let mut ok_buf = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-record".into(),
            "--url".into(),
            format!("http://{addr_a}/"),
            "--frames".into(),
            "3".into(),
            "--interval-ms".into(),
            "0".into(),
            "--out-dir".into(),
            out_ok.display().to_string(),
            "--max-skew-pct".into(),
            "15.0".into(),
            "--max-jitter-px".into(),
            "8.0".into(),
            "--max-pose-flips".into(),
            "0".into(),
            "--timeout-ms".into(),
            "1000".into(),
        ],
        &env,
        &mut ok_buf,
    )
    .await;
    srv_a.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_buf));
    let table = String::from_utf8(ok_buf).unwrap();
    assert!(table.contains(
        "| Board | Status | Frames | Tags | Jitter P50 | Jitter MAX | Skew MAX% | Pose Flips |"
    ));
    assert!(table.contains("| PASS | 3/3 |"));
    assert!(!table.contains("| MIN |"));
    assert_eq!(
        std::fs::read(out_ok.join("frame0.jpg")).unwrap(),
        sample_jpeg
    );
    let summary_txt = std::fs::read_to_string(out_ok.join("summary.json")).unwrap();
    assert!(!summary_txt.contains("\"min") && !summary_txt.contains("det_min_us"));
}

#[tokio::test]
async fn esp_release_verify_checks_merkle_bundle_and_fails_on_tamper() {
    use atlas_espressif::build_release_merkle_seal;

    let env = Env::new(None);
    let dir = tempfile::tempdir().unwrap();
    let bundle_dir = dir.path().join("release-bundle");
    std::fs::create_dir_all(bundle_dir.join("boards")).unwrap();

    // 1. Missing --seal fails closed.
    let mut missing_out = Vec::new();
    assert_eq!(
        execute(
            &["esp".into(), "release-verify".into(), "--json".into()],
            &env,
            &mut missing_out,
        )
        .await,
        1
    );

    // 2. Write a 3-leaf offline factory release bundle (odd leaf count, zero board names, zero min).
    let leaf_a_bytes = br#"{"format":"gaia.flash-manifest","version":1}"#;
    let leaf_b_bytes = [0xE9u8, 0x02, 0x00, 0x20, 0xAB, 0xCD, 0xEF, 0x01];
    let leaf_c_bytes =
        br#"{"vision":{"fps":36.0,"det_p50_us":9100,"det_p99_us":13900,"det_max_us":15200}}"#;
    let leaf_a = bundle_dir.join("flash-manifest.json");
    let leaf_b = bundle_dir.join("boards/mcu-a.bin");
    let leaf_c = bundle_dir.join("telemetry-summary.json");
    std::fs::write(&leaf_a, leaf_a_bytes).unwrap();
    std::fs::write(&leaf_b, leaf_b_bytes).unwrap();
    std::fs::write(&leaf_c, leaf_c_bytes).unwrap();

    let seal = build_release_merkle_seal(
        "2026.1.0-factory",
        "2e3e9e6a",
        &[
            ("flash-manifest.json", leaf_a_bytes.as_slice()),
            ("boards/mcu-a.bin", leaf_b_bytes.as_slice()),
            ("telemetry-summary.json", leaf_c_bytes.as_slice()),
        ],
    )
    .unwrap();
    let seal_path = bundle_dir.join("release-merkle-seal.json");
    std::fs::write(&seal_path, serde_json::to_string_pretty(&seal).unwrap()).unwrap();

    // 3. Valid PASS in human table mode (defaults bundle_dir to seal parent).
    let mut tbl_out = Vec::new();
    let rc_tbl = execute(
        &[
            "esp".into(),
            "release-verify".into(),
            "--seal".into(),
            seal_path.display().to_string(),
            "--expected-root".into(),
            seal.merkle_root_sha256.clone(),
        ],
        &env,
        &mut tbl_out,
    )
    .await;
    assert_eq!(rc_tbl, 0, "{}", String::from_utf8_lossy(&tbl_out));
    let table = String::from_utf8(tbl_out).unwrap();
    assert!(table.contains("release-verify: PASS"));
    assert!(table.contains(&seal.merkle_root_sha256));
    assert!(table.contains("| Idx | Artifact | Bytes | SHA-256 | Proof | Status |"));
    assert!(table.contains("boards/mcu-a.bin"));
    assert!(table.contains("flash-manifest.json"));
    assert!(table.contains("telemetry-summary.json"));
    assert!(!table.contains("| MIN |"));

    // 4. Valid PASS in JSON mode with explicit --bundle-dir.
    let mut json_out = Vec::new();
    let rc_json = execute(
        &[
            "esp".into(),
            "release-verify".into(),
            "--seal".into(),
            seal_path.display().to_string(),
            "--bundle-dir".into(),
            bundle_dir.display().to_string(),
            "--expected-root".into(),
            seal.merkle_root_sha256.clone(),
            "--json".into(),
        ],
        &env,
        &mut json_out,
    )
    .await;
    assert_eq!(rc_json, 0, "{}", String::from_utf8_lossy(&json_out));
    let raw_json = String::from_utf8(json_out).unwrap();
    assert!(!raw_json.contains("\"min") && !raw_json.contains("det_min_us"));
    let doc: Value = serde_json::from_str(&raw_json).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["action"], "release-verify");
    assert_eq!(doc["verification"]["verified"], true);
    assert_eq!(doc["verification"]["all_proofs_verified"], true);
    assert_eq!(doc["verification"]["leaf_count"], 3);
    assert_eq!(
        doc["verification"]["merkle_root_sha256"],
        seal.merkle_root_sha256
    );

    // 5. Wrong --expected-root fails closed (exit 1).
    let wrong_root = "f".repeat(64);
    let mut bad_root_out = Vec::new();
    let rc_bad_root = execute(
        &[
            "esp".into(),
            "release-verify".into(),
            "--seal".into(),
            seal_path.display().to_string(),
            "--expected-root".into(),
            wrong_root,
            "--json".into(),
        ],
        &env,
        &mut bad_root_out,
    )
    .await;
    assert_eq!(rc_bad_root, 1);
    let bad_root_doc: Value = serde_json::from_slice(&bad_root_out).unwrap();
    assert_eq!(bad_root_doc["ok"], false);

    // 6. 1-bit flip in firmware artifact fails closed (exit 1).
    let mut flipped = std::fs::read(&leaf_b).unwrap();
    flipped[3] ^= 0x01;
    std::fs::write(&leaf_b, &flipped).unwrap();

    let mut tamper_out = Vec::new();
    let rc_tamper = execute(
        &[
            "esp".into(),
            "release-verify".into(),
            "--seal".into(),
            seal_path.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut tamper_out,
    )
    .await;
    assert_eq!(rc_tamper, 1);
    let tamper_doc: Value = serde_json::from_slice(&tamper_out).unwrap();
    assert_eq!(tamper_doc["ok"], false);
}

#[tokio::test]
async fn esp_release_preflight_validates_merkle_and_binary_artifacts_and_fails_closed() {
    use atlas_espressif::{
        CameraCalibrationPayload, build_release_merkle_seal, encode_dmbh_boot_health_blob,
        encode_dmca_calibration_blob, encode_gspd_delta_patch,
    };

    let env = Env::new(None);
    let dir = tempfile::tempdir().unwrap();
    let bundle_dir = dir.path().join("preflight-bundle");
    std::fs::create_dir_all(&bundle_dir).unwrap();

    // 1. Missing --seal fails closed.
    let mut missing_out = Vec::new();
    assert_eq!(
        execute(
            &["esp".into(), "release-preflight".into(), "--json".into()],
            &env,
            &mut missing_out,
        )
        .await,
        1
    );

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
        "A",
        "confirmed",
        0,
        3,
        "power_on",
        0,
        0xCAFE_BABE,
        0,
        150,
    )
    .unwrap();
    let mut base_img = vec![0x22u8; 4096 * 2];
    base_img[0] = 0xE9;
    let mut target_img = base_img.clone();
    target_img[4096] = 0x99;
    let gspd_bytes = encode_gspd_delta_patch(&base_img, &target_img, 4096).unwrap();
    let manifest_bytes = br#"{"format":"gaia.flash-manifest","version":1,"det_max_us":14500}"#;

    std::fs::write(bundle_dir.join("flash-manifest.json"), manifest_bytes).unwrap();
    std::fs::write(bundle_dir.join("calib.dmca.bin"), dmca_bytes).unwrap();
    std::fs::write(bundle_dir.join("boot.dmbh.bin"), dmbh_bytes).unwrap();
    std::fs::write(bundle_dir.join("ota-delta.gspd"), &gspd_bytes).unwrap();

    let seal = build_release_merkle_seal(
        "2026.1.0-factory",
        "c915d3b4",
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

    // 2. Human Markdown table PASS.
    let mut tbl_out = Vec::new();
    let rc_tbl = execute(
        &[
            "esp".into(),
            "release-preflight".into(),
            "--seal".into(),
            seal_path.display().to_string(),
            "--expected-root".into(),
            seal.merkle_root_sha256.clone(),
        ],
        &env,
        &mut tbl_out,
    )
    .await;
    assert_eq!(rc_tbl, 0, "{}", String::from_utf8_lossy(&tbl_out));
    let table = String::from_utf8(tbl_out).unwrap();
    assert!(table.contains("release-preflight: PASS"));
    assert!(table.contains("| DMCA (`calib.dmca.bin`) | PASS |"));
    assert!(table.contains("| DMBH (`boot.dmbh.bin`) | PASS |"));
    assert!(table.contains("| GSPD (`ota-delta.gspd`) | PASS |"));
    assert!(!table.contains("| MIN |"));

    // 3. JSON output PASS with DMCA/DMBH/GSPD fields and zero `min`.
    let mut json_out = Vec::new();
    let rc_json = execute(
        &[
            "esp".into(),
            "release-preflight".into(),
            "--seal".into(),
            seal_path.display().to_string(),
            "--bundle-dir".into(),
            bundle_dir.display().to_string(),
            "--expected-root".into(),
            seal.merkle_root_sha256.clone(),
            "--json".into(),
        ],
        &env,
        &mut json_out,
    )
    .await;
    assert_eq!(rc_json, 0, "{}", String::from_utf8_lossy(&json_out));
    let raw = String::from_utf8(json_out).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("det_min_us"));
    let doc: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["action"], "release-preflight");
    assert_eq!(doc["preflight"]["dmca"]["width"], 640);
    assert_eq!(doc["preflight"]["dmbh"]["active_slot"], "A");
    assert_eq!(doc["preflight"]["dmbh"]["state"], "confirmed");
    assert_eq!(doc["preflight"]["gspd"]["total_sectors"], 2);
    assert_eq!(doc["preflight"]["gspd"]["modified_sectors"], 1);

    // 4. Freshly re-sealed corrupted boot.dmbh.bin still fails closed (exit 1).
    let bad_dir = dir.path().join("bad-dmbh");
    std::fs::create_dir_all(&bad_dir).unwrap();
    let mut bad_dmbh = dmbh_bytes;
    bad_dmbh[63] ^= 0x01;
    std::fs::write(bad_dir.join("boot.dmbh.bin"), bad_dmbh).unwrap();
    let bad_seal = build_release_merkle_seal(
        "2026.1.0-factory",
        "c915d3b4",
        &[("boot.dmbh.bin", bad_dmbh.as_slice())],
    )
    .unwrap();
    let bad_seal_path = bad_dir.join("release-merkle-seal.json");
    std::fs::write(
        &bad_seal_path,
        serde_json::to_string_pretty(&bad_seal).unwrap(),
    )
    .unwrap();

    let mut bad_out = Vec::new();
    let rc_bad = execute(
        &[
            "esp".into(),
            "release-preflight".into(),
            "--seal".into(),
            bad_seal_path.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut bad_out,
    )
    .await;
    assert_eq!(rc_bad, 1);
    let bad_doc: Value = serde_json::from_slice(&bad_out).unwrap();
    assert_eq!(bad_doc["ok"], false);
}

#[tokio::test]
async fn esp_ui_doctor_runs_combined_readiness_audit_and_fails_loud_on_broken_board() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Fail-closed on missing --url/--discover or public IP.
    let mut missing_out = Vec::new();
    assert_eq!(
        execute(
            &["esp".into(), "ui-doctor".into(), "--json".into()],
            &env,
            &mut missing_out
        )
        .await,
        1
    );
    let mut pub_out = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-doctor".into(),
                "--url".into(),
                "http://8.8.8.8/".into(),
                "--json".into(),
            ],
            &env,
            &mut pub_out,
        )
        .await,
        1
    );

    let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0x12, 0x34, 0xFF, 0xD9];
    let stable_frame = r#"[{"port":"detections","value":{"detections":[{"id":7,"corners":[{"x":100.0,"y":100.0},{"x":200.0,"y":100.0},{"x":200.0,"y":200.0},{"x":100.0,"y":200.0}]}]}},{"port":"poses","value":{"poses":[{"id":7,"translation":{"x":0.0,"y":0.0,"z":1.0},"rotation":{"w":1.0,"x":0.0,"y":0.0,"z":0.0}}]}}]"#;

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
                                    let body = r#"{"width":640,"height":480,"fx":554.3,"fy":554.3,"cx":320.0,"cy":240.0,"k1":-0.08,"k2":0.01}"#;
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
                                    r#"{"temperature_c":40.0,"runtime":"no_std","vision":{"fps":37.5,"det_avg_us":9100,"det_p50_us":8800,"det_p90_us":11800,"det_p99_us":13500,"det_max_us":14700}}"#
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

    // 2. Concurrent audit of healthy Board A + uncalibrated Board B -> exit 1 + JSON (zero min).
    let mut mix_out = Vec::new();
    let rc_mix = execute(
        &[
            "esp".into(),
            "ui-doctor".into(),
            "--url".into(),
            format!("http://{addr_a}/"),
            "--url".into(),
            format!("http://{addr_b}/"),
            "--frames".into(),
            "3".into(),
            "--interval-ms".into(),
            "0".into(),
            "--timeout-ms".into(),
            "1500".into(),
            "--json".into(),
        ],
        &env,
        &mut mix_out,
    )
    .await;
    stop_b.store(true, Ordering::Relaxed);
    srv_b.join().unwrap();

    assert_eq!(rc_mix, 1, "{}", String::from_utf8_lossy(&mix_out));
    let raw_mix = String::from_utf8(mix_out).unwrap();
    assert!(!raw_mix.contains("\"min") && !raw_mix.contains("det_min_us"));
    let doc: Value = serde_json::from_str(&raw_mix).unwrap();
    assert_eq!(doc["ok"], false);
    assert_eq!(doc["action"], "ui-doctor");
    assert_eq!(doc["total"], 2);
    assert_eq!(doc["passed"], 1);
    assert_eq!(doc["failed"], 1);
    assert_eq!(doc["boards"][0]["passed"], true);
    assert_eq!(doc["boards"][1]["passed"], false);

    // 3. Healthy Board A alone with --markdown -> exit 0 + crisp matrix table (zero min).
    let mut md_out = Vec::new();
    let rc_md = execute(
        &[
            "esp".into(),
            "ui-doctor".into(),
            "--url".into(),
            format!("http://{addr_a}/"),
            "--frames".into(),
            "3".into(),
            "--interval-ms".into(),
            "0".into(),
            "--timeout-ms".into(),
            "1500".into(),
            "--markdown".into(),
        ],
        &env,
        &mut md_out,
    )
    .await;
    stop_a.store(true, Ordering::Relaxed);
    srv_a.join().unwrap();

    assert_eq!(rc_md, 0, "{}", String::from_utf8_lossy(&md_out));
    let md = String::from_utf8(md_out).unwrap();
    assert!(md.contains(
        "| Board | Verdict | Smoke | Calib | Record | FPS | Det P50 / P99 / MAX | Loop P50 / P99 / MAX | Jitter MAX | Skew MAX% | Flips |"
    ));
    assert!(md.contains("| PASS | PASS | PASS | PASS |"));
    assert!(!md.contains("| MIN |"));
}

#[tokio::test]
async fn esp_ui_export_gates_writes_gaia_json_and_verifies_real_object_distortion() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path().join("exported-gates");

    // 1. Missing --out-dir or invalid --transport fails closed.
    let mut no_dir = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-export-gates".into(),
                "--url".into(),
                "http://127.0.0.1:9999/".into(),
                "--json".into(),
            ],
            &env,
            &mut no_dir,
        )
        .await,
        1
    );
    let mut bad_tr = Vec::new();
    assert_eq!(
        execute(
            &[
                "esp".into(),
                "ui-export-gates".into(),
                "--url".into(),
                "http://127.0.0.1:9999/".into(),
                "--out-dir".into(),
                out_dir.display().to_string(),
                "--transport".into(),
                "bluetooth".into(),
                "--json".into(),
            ],
            &env,
            &mut bad_tr,
        )
        .await,
        1
    );

    // Real helios-mcu calibration response with object-form distortion.
    let real_calib = r#"{"calibrations":[{"width":1280,"height":960,"model":"pinhole","fx":1177.4,"fy":1177.4,"cx":640.0,"cy":480.0,"distortion":{"k1":0.0,"k2":0.0,"k3":0.0,"k4":0.0,"k5":0.0,"k6":0.0,"p1":0.0,"p2":0.0},"source":"mcu-flash","saved_at_ms":0}]}"#;
    let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0x99, 0x88, 0xFF, 0xD9];
    let stable_frame = r#"[{"port":"detections","value":{"detections":[{"id":2,"corners":[{"x":100.0,"y":100.0},{"x":200.0,"y":100.0},{"x":200.0,"y":200.0},{"x":100.0,"y":200.0}]}]}},{"port":"poses","value":{"poses":[{"id":2,"translation":{"x":0.0,"y":0.0,"z":1.0},"rotation":{"w":1.0,"x":0.0,"y":0.0,"z":0.0}}]}}]"#;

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
                                r#"[{"id":"cam0","fps_configured":30,"exposure_us":4200,"analogue_gain":1.5,"ae_enable":true,"anti_flicker_hz":60}]"#
                            } else if text.starts_with("GET /v1/pipelines ") {
                                r#"[{"id":"pipe0","enabled":true}]"#
                            } else if text.starts_with("GET /v1/outputs ") {
                                stable_frame
                            } else if text.starts_with("GET /v1/metrics ") {
                                r#"{"temperature_c":40.0,"runtime":"no_std","vision":{"fps":37.0,"frames_total":90,"det_avg_us":9100,"det_p50_us":8900,"det_p90_us":11900,"det_p99_us":13600,"det_max_us":14500,"loop_avg_us":11700,"loop_p50_us":11300,"loop_p90_us":14700,"loop_p99_us":16900,"loop_max_us":18100,"total_avg_us":12000,"total_p50_us":11500,"total_p90_us":15000,"total_p99_us":17200,"total_max_us":18400},"camera_fault":{"state":"healthy","active_faults":0}}"#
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

    let mut out = Vec::new();
    let rc = execute(
        &[
            "esp".into(),
            "ui-export-gates".into(),
            "--url".into(),
            format!("http://{addr}/"),
            "--out-dir".into(),
            out_dir.display().to_string(),
            "--frames".into(),
            "3".into(),
            "--interval-ms".into(),
            "0".into(),
            "--transport".into(),
            "ethernet".into(),
            "--timeout-ms".into(),
            "1500".into(),
            "--json".into(),
        ],
        &env,
        &mut out,
    )
    .await;
    stop.store(true, Ordering::Relaxed);
    srv.join().unwrap();

    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&out));
    let raw = String::from_utf8(out).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));
    let doc: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["action"], "ui-export-gates");
    assert_eq!(doc["export"]["passed"], 1);
    assert_eq!(doc["export"]["transport"], "ethernet");

    let link_txt = std::fs::read_to_string(out_dir.join("link-health.json")).unwrap();
    let quad_txt = std::fs::read_to_string(out_dir.join("quad-stability.json")).unwrap();
    assert!(!link_txt.contains("\"min") && !link_txt.contains("_min"));
    assert!(!quad_txt.contains("\"min") && !quad_txt.contains("_min"));
    let link_doc: Value = serde_json::from_str(&link_txt).unwrap();
    assert_eq!(link_doc["targets"][0]["transport"], "ethernet");
    assert_eq!(link_doc["targets"][0]["concurrent_burst_ok"], true);
    let quad_doc: Value = serde_json::from_str(&quad_txt).unwrap();
    assert_eq!(quad_doc["targets"][0]["frames_ok"], 3);
    assert_eq!(quad_doc["targets"][0]["pose_flip_count"], 0);

    let budget_txt = std::fs::read_to_string(out_dir.join("frame-budget.json")).unwrap();
    let optics_txt = std::fs::read_to_string(out_dir.join("optics.json")).unwrap();
    assert!(!budget_txt.contains("\"min") && !budget_txt.contains("_min"));
    assert!(!optics_txt.contains("\"min") && !optics_txt.contains("_min"));
    let budget_doc: Value = serde_json::from_str(&budget_txt).unwrap();
    assert_eq!(budget_doc["targets"][0]["target_period_us"], 33_333);
    assert_eq!(budget_doc["targets"][0]["frames_total"], 90);
    assert_eq!(budget_doc["targets"][0]["deadline_overruns"], 0);
    assert_eq!(budget_doc["targets"][0]["camera_fault_state"], "healthy");
    assert_eq!(budget_doc["targets"][0]["active_fault_mask"], 0);
    let optics_doc: Value = serde_json::from_str(&optics_txt).unwrap();
    assert_eq!(optics_doc["targets"][0]["exposure_us"], 4200);
    assert_eq!(optics_doc["targets"][0]["gain_q8"], 384);
    assert_eq!(optics_doc["targets"][0]["ae_state"], "auto");
    assert_eq!(optics_doc["targets"][0]["anti_flicker_hz"], 60);

    // Also verify all 30 Gaia gate files (Gaia-schema-valid defaults, strictly zero min)
    // and full-loop latency telemetry propagation.
    assert_eq!(doc["export"]["boards"][0]["telemetry"]["loop_p50_ms"], 11.3);
    assert_eq!(doc["export"]["boards"][0]["telemetry"]["loop_p99_ms"], 16.9);
    assert_eq!(doc["export"]["boards"][0]["telemetry"]["loop_max_ms"], 18.1);
    assert_eq!(
        doc["export"]["exported_files"].as_array().unwrap().len(),
        38
    );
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
    let clock_doc: Value = serde_json::from_str(&clock_txt).unwrap();
    assert_eq!(clock_doc["targets"][0]["lock_state"], "locked");
    assert_eq!(clock_doc["targets"][0]["residual_us"]["max_us"], 0);
    assert!(
        clock_doc["targets"][0]["rtt_us"]["max_us"]
            .as_u64()
            .unwrap()
            >= 1
    );
    assert_eq!(clock_doc["targets"][0]["triggers_missed"], 0);
    let ota_doc: Value = serde_json::from_str(&ota_txt).unwrap();
    assert_eq!(ota_doc["targets"][0]["phase"], "commit");
    assert_eq!(ota_doc["targets"][0]["slot_state"], "confirmed");
    assert!(ota_doc["targets"][0]["boot_attempt"].as_u64().unwrap() >= 1);
    assert!(ota_doc["targets"][0]["max_trial_boots"].as_u64().unwrap() >= 1);
    assert!(
        ota_doc["targets"][0]["required_uptime_ms"]
            .as_u64()
            .unwrap()
            >= 1
    );
    assert!(
        ota_doc["targets"][0]["required_healthy_ticks"]
            .as_u64()
            .unwrap()
            >= 1
    );
    assert_eq!(ota_doc["targets"][0]["rollback_reason"], "none");
    assert_eq!(ota_doc["targets"][0]["staged_image_crc32c"], "00000000");

    let wdt_doc: Value = serde_json::from_str(&wdt_txt).unwrap();
    assert_eq!(wdt_doc["targets"][0]["hung_critical_mask"], 0);
    assert_eq!(wdt_doc["targets"][0]["wdt_starvation_events"], 0);
    assert!(
        !wdt_doc["targets"][0]["tasks"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        wdt_doc["targets"][0]["tasks"][0]["timeout_ms"]
            .as_u64()
            .unwrap()
            >= 1
    );

    let thermal_doc: Value = serde_json::from_str(&thermal_txt).unwrap();
    assert_eq!(thermal_doc["targets"][0]["zone"], "nominal");
    assert_eq!(thermal_doc["targets"][0]["ambient_c_x10"], 250);
    assert_eq!(thermal_doc["targets"][0]["time_in_throttle_ms"], 0);
    assert_eq!(thermal_doc["targets"][0]["critical_entries"], 0);
    assert!(
        thermal_doc["targets"][0]["temp_c_x10"]["p50"]
            .as_i64()
            .unwrap()
            <= thermal_doc["targets"][0]["temp_c_x10"]["max"]
                .as_i64()
                .unwrap()
    );

    let nvram_doc: Value = serde_json::from_str(&nvram_txt).unwrap();
    assert!(nvram_doc["targets"][0]["slot_capacity"].as_u64().unwrap() >= 1);
    assert!(
        nvram_doc["targets"][0]["valid_records"].as_u64().unwrap()
            <= nvram_doc["targets"][0]["slot_capacity"].as_u64().unwrap()
    );
    assert_eq!(nvram_doc["targets"][0]["corrupt_discarded"], 0);

    let alert_doc: Value = serde_json::from_str(&alert_txt).unwrap();
    assert_eq!(alert_doc["targets"][0]["highest_severity"], "none");
    assert_eq!(alert_doc["targets"][0]["alert_bitmask"], 0);
    assert_eq!(alert_doc["targets"][0]["fatal_count"], 0);
    assert_eq!(alert_doc["targets"][0]["critical_count"], 0);
    assert_eq!(alert_doc["targets"][0]["healthy_for_production"], true);

    let calib_doc: Value = serde_json::from_str(&calib_txt).unwrap();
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

    let power_doc: Value = serde_json::from_str(&power_txt).unwrap();
    let pr0 = &power_doc["targets"][0];
    assert!(pr0["poe_class_budget_mw"].as_u64().unwrap() >= 1);
    assert_eq!(pr0["faulted_rail_mask"], 0);
    assert_eq!(pr0["brownout_events"], 0);
    let rails = pr0["rails"].as_array().unwrap();
    assert!(!rails.is_empty());
    assert!(rails[0]["nominal_mv"].as_u64().unwrap() >= 1);
    assert!(rails[0]["lowest_mv"].as_u64().unwrap() <= rails[0]["peak_mv"].as_u64().unwrap());
    assert_eq!(rails[0]["health"], "nominal");

    let fleet_peers_doc: Value = serde_json::from_str(&fleet_peers_txt).unwrap();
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
    assert_eq!(peers[0]["transport"], "ethernet");
    assert_eq!(peers[0]["role"], "coordinator");
    assert_eq!(peers[0]["alert_bitmask"], 0);
    assert_eq!(peers[0]["highest_severity"], "none");
    assert_eq!(peers[0]["stale"], false);

    let stage_profiler_doc: Value = serde_json::from_str(&stage_profiler_txt).unwrap();
    let sp0 = &stage_profiler_doc["targets"][0];
    assert!(sp0["total"]["p50_us"].as_u64().unwrap() <= sp0["total"]["max_us"].as_u64().unwrap());
    assert!(
        sp0["total"]["max_us"].as_u64().unwrap()
            <= sp0["total"]["lifetime_max_us"].as_u64().unwrap()
    );
    assert_eq!(sp0["spike_count"], 0);
    assert_eq!(sp0["worst_frame"]["dominant_stage"], "det");
    assert_eq!(sp0["worst_frame"]["unaccounted_us"], 0);

    let frame_pacer_doc: Value = serde_json::from_str(&frame_pacer_txt).unwrap();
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

    let memory_headroom_doc: Value = serde_json::from_str(&memory_headroom_txt).unwrap();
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

    let exposure_doc: Value = serde_json::from_str(&exposure_txt).unwrap();
    let e0 = &exposure_doc["targets"][0];
    assert_eq!(e0["health"], "nominal");
    assert_eq!(e0["driver_fault"], false);
    let win_frames = e0["window"]["frames"].as_u64().unwrap();
    assert!(win_frames >= 1);
    assert_eq!(e0["window"]["budget_exceeded_frames"], 0);
    assert_eq!(e0["window"]["clipped_frames"], 0);
    assert_eq!(e0["window"]["fault_frames"], 0);
    assert!(e0["lifetime"]["frames"].as_u64().unwrap() >= win_frames);
    for key in ["exposure_us", "gain_q8", "mean_luma"] {
        let d = &e0[key];
        assert_eq!(d["samples"].as_u64().unwrap(), win_frames);
        let p50 = d["p50"].as_u64().unwrap();
        let p90 = d["p90"].as_u64().unwrap();
        let p99 = d["p99"].as_u64().unwrap();
        let max = d["max"].as_u64().unwrap();
        let lmax = d["lifetime_max"].as_u64().unwrap();
        assert!(p50 <= p90 && p90 <= p99 && p99 <= max && max <= lmax);
    }

    let sla_doc: Value = serde_json::from_str(&sla_txt).unwrap();
    let s0 = &sla_doc["targets"][0];
    assert_eq!(s0["verdict"], "compliant");
    assert_eq!(s0["recommended_action"], "none");
    assert_eq!(s0["loop_max_budget_us"], 40_000);
    assert_eq!(s0["compliance_permille"], 1000);
    assert_eq!(s0["lifetime_compliance_permille"], 1000);
    assert!(s0["frames"].as_u64().unwrap() >= 1);
    assert_eq!(s0["breach_frames"], 0);
    assert_eq!(s0["loop_worst_excess_us"], 0);
    assert!(!s0["stages"].as_array().unwrap().is_empty());

    let cb_doc: Value = serde_json::from_str(&core_balance_txt).unwrap();
    let cb0 = &cb_doc["targets"][0];
    assert_eq!(cb0["health"], "balanced");
    assert_eq!(cb0["parallel_efficiency_permille"], 1000);
    let cb_frames = cb0["window"]["frames"].as_u64().unwrap();
    assert!(cb_frames >= 1);
    assert_eq!(cb0["window"]["saturated_core0_frames"], 0);
    assert_eq!(cb0["window"]["saturated_core1_frames"], 0);
    assert_eq!(cb0["window"]["starved_peer_frames"], 0);
    assert_eq!(cb0["window"]["skewed_frames"], 0);
    for key in ["core0_permille", "core1_permille", "imbalance_permille"] {
        let d = &cb0[key];
        assert_eq!(d["samples"].as_u64().unwrap(), cb_frames);
        let p50 = d["p50"].as_u64().unwrap();
        let p90 = d["p90"].as_u64().unwrap();
        let p99 = d["p99"].as_u64().unwrap();
        let max = d["max"].as_u64().unwrap();
        let lmax = d["lifetime_max"].as_u64().unwrap();
        assert!(p50 <= p90 && p90 <= p99 && p99 <= max && max <= lmax && lmax <= 1000);
    }

    let hr_doc: Value = serde_json::from_str(&health_rollup_txt).unwrap();
    let hr0 = &hr_doc["targets"][0];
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

    let dma_doc: Value = serde_json::from_str(&dma_contention_txt).unwrap();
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

    let ws_doc: Value = serde_json::from_str(&work_scheduler_txt).unwrap();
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

    let fb_doc: Value = serde_json::from_str(&fleet_beacons_txt).unwrap();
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

    let vc_doc: Value = serde_json::from_str(&vision_compliance_txt).unwrap();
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

    let vb_doc: Value = serde_json::from_str(&vision_budget_txt).unwrap();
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

    let ci_doc: Value = serde_json::from_str(&camera_integrity_txt).unwrap();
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

    let rl_doc: Value = serde_json::from_str(&relay_link_txt).unwrap();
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

    let dh_doc: Value = serde_json::from_str(&display_health_txt).unwrap();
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

    let mr_doc: Value = serde_json::from_str(&media_receipt_txt).unwrap();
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

    let ne_doc: Value = serde_json::from_str(&node_executive_txt).unwrap();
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
        assert_eq!(ne0["domains"][domain]["worst_sub"], "none");
    }

    let fe_doc: Value = serde_json::from_str(&fleet_executive_txt).unwrap();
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

    let oh_doc: Value = serde_json::from_str(&ops_health_txt).unwrap();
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

    let rel_doc: Value = serde_json::from_str(&reliability_txt).unwrap();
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

    let ph_doc: Value = serde_json::from_str(&peripherals_health_txt).unwrap();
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

    let fn_doc: Value = serde_json::from_str(&full_node_health_txt).unwrap();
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

    let ff_doc: Value = serde_json::from_str(&full_fleet_health_txt).unwrap();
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

    let vp_doc: Value = serde_json::from_str(&vision_pacing_txt).unwrap();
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

    let ce_doc: Value = serde_json::from_str(&compute_efficiency_txt).unwrap();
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
async fn esp_ui_bench_diff_passes_speedup_and_fails_on_max_latency_or_pose_flip_regression() {
    let env = Env::new(None);
    let dir = tempfile::tempdir().unwrap();

    // 1. Missing --before/--after or traversal fails closed.
    let mut missing = Vec::new();
    assert_eq!(
        execute(
            &["esp".into(), "ui-bench-diff".into(), "--json".into()],
            &env,
            &mut missing,
        )
        .await,
        1
    );

    let make_doc = |fps: f64, det_max_ms: f64, jitter_max: f64, flips: usize| {
        serde_json::json!({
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
                    "browser_hdr_rtt_ms": 10.5,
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
                        "avg_px": jitter_max * 0.5,
                        "p50_px": jitter_max * 0.45,
                        "p90_px": jitter_max * 0.8,
                        "p99_px": jitter_max * 0.95,
                        "max_px": jitter_max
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
        serde_json::to_string_pretty(&make_doc(34.0, 20.0, 2.2, 0)).unwrap(),
    )
    .unwrap();
    std::fs::write(
        &fast_p,
        serde_json::to_string_pretty(&make_doc(38.0, 15.5, 1.8, 0)).unwrap(),
    )
    .unwrap();
    std::fs::write(
        &reg_p,
        serde_json::to_string_pretty(&make_doc(33.0, 23.0, 2.2, 1)).unwrap(),
    )
    .unwrap();

    // 2. Clean speedup -> exit 0 in Markdown & JSON modes (strictly zero min).
    let mut md_out = Vec::new();
    let rc_md = execute(
        &[
            "esp".into(),
            "ui-bench-diff".into(),
            "--before".into(),
            before_p.display().to_string(),
            "--after".into(),
            fast_p.display().to_string(),
            "--markdown".into(),
        ],
        &env,
        &mut md_out,
    )
    .await;
    assert_eq!(rc_md, 0, "{}", String::from_utf8_lossy(&md_out));
    let md = String::from_utf8(md_out).unwrap();
    assert!(md.contains("ui-bench-diff: PASS"));
    assert!(
        md.contains("| Board | Verdict | FPS | det AVG | det P50 | det P90 | det P99 | det MAX |")
    );
    assert!(!md.contains("| MIN |"));

    let mut json_out = Vec::new();
    let rc_json = execute(
        &[
            "esp".into(),
            "ui-bench-diff".into(),
            "--before".into(),
            before_p.display().to_string(),
            "--after".into(),
            fast_p.display().to_string(),
            "--max-latency-regression-pct".into(),
            "5.0".into(),
            "--max-fps-drop-pct".into(),
            "5.0".into(),
            "--json".into(),
        ],
        &env,
        &mut json_out,
    )
    .await;
    assert_eq!(rc_json, 0, "{}", String::from_utf8_lossy(&json_out));
    let raw = String::from_utf8(json_out).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));
    let doc: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["verdict"], "PASS");
    assert_eq!(doc["report"]["rows"][0]["det_max_ms"]["delta"], -4.5);

    // 3. Injected MAX-latency + pose-flip regression -> exit 1 (`REGRESSION`).
    let mut reg_out = Vec::new();
    let rc_reg = execute(
        &[
            "esp".into(),
            "ui-bench-diff".into(),
            "--before".into(),
            before_p.display().to_string(),
            "--after".into(),
            reg_p.display().to_string(),
            "--json".into(),
        ],
        &env,
        &mut reg_out,
    )
    .await;
    assert_eq!(rc_reg, 1, "{}", String::from_utf8_lossy(&reg_out));
    let reg_doc: Value = serde_json::from_slice(&reg_out).unwrap();
    assert_eq!(reg_doc["ok"], false);
    assert_eq!(reg_doc["verdict"], "REGRESSION");
    assert!(
        reg_doc["report"]["regressions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str().unwrap_or("").contains("det MAX"))
    );
}

#[tokio::test]
async fn esp_ui_soak_passes_healthy_board_and_exits_nonzero_on_injected_failures() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Missing --url / --discover fails closed.
    let mut missing = Vec::new();
    assert_eq!(
        execute(
            &["esp".into(), "ui-soak".into(), "--json".into()],
            &env,
            &mut missing,
        )
        .await,
        1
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
                                let det_max = if t >= 1 { 40_000 } else { 14_000 };
                                let temp = if t >= 1 { 85.0 } else { 50.0 };
                                format!(
                                    r#"{{"temperature_c":{temp},"memory":{{"free_sram_bytes":262144,"free_psram_bytes":{psram}}},"vision":{{"fps":29.5,"det_avg_us":15000,"det_p99_us":24000,"det_max_us":{det_max}}},"camera_fault":{{"state":"healthy","active_faults":0}}}}"#
                                )
                            } else {
                                r#"{"temperature_c":44.0,"memory":{"free_sram_bytes":262144,"free_psram_bytes":16777216},"vision":{"fps":37.5,"det_avg_us":10500,"det_p50_us":10100,"det_p90_us":12000,"det_p99_us":13500,"det_max_us":15000},"camera_fault":{"state":"healthy","active_faults":0}}"#.into()
                            }
                        } else if fail_mode && t >= 1 {
                            r#"{"status":"degraded","fault":"sensor_watchdog_reset"}"#.into()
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

    // 2. Healthy board -> exit 0 (JSON + Markdown, strictly zero min).
    let (ok_addr, ok_stop, ok_srv) = spawn_mock(false);
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-soak".into(),
            "--url".into(),
            format!("http://{ok_addr}/"),
            "--duration-s".into(),
            "0.12".into(),
            "--interval-ms".into(),
            "25".into(),
            "--max-det-ms".into(),
            "25.0".into(),
            "--max-temp-c".into(),
            "75.0".into(),
            "--max-mem-drop-kb".into(),
            "256".into(),
            "--max-faults".into(),
            "0".into(),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    ok_stop.store(true, Ordering::Relaxed);
    ok_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-soak");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["boards"][0]["fault_ticks"], 0);
    assert_eq!(ok_doc["report"]["boards"][0]["mem_drop_kb"], 0);
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("ui-soak: PASS")
    );

    // 3. Injected thermal + memory-leak + MAX-latency + fault -> exit 1 (`FAIL`).
    let (bad_addr, bad_stop, bad_srv) = spawn_mock(true);
    let mut bad_out = Vec::new();
    let rc_bad = execute(
        &[
            "esp".into(),
            "ui-soak".into(),
            "--url".into(),
            format!("http://{bad_addr}/"),
            "--duration-s".into(),
            "0.12".into(),
            "--interval-ms".into(),
            "25".into(),
            "--max-det-ms".into(),
            "25.0".into(),
            "--max-temp-c".into(),
            "75.0".into(),
            "--max-mem-drop-kb".into(),
            "256".into(),
            "--max-faults".into(),
            "0".into(),
            "--json".into(),
        ],
        &env,
        &mut bad_out,
    )
    .await;
    bad_stop.store(true, Ordering::Relaxed);
    bad_srv.join().unwrap();

    assert_eq!(rc_bad, 1, "{}", String::from_utf8_lossy(&bad_out));
    let bad_doc: Value = serde_json::from_slice(&bad_out).unwrap();
    assert_eq!(bad_doc["ok"], false);
    assert_eq!(bad_doc["verdict"], "FAIL");
    let failures = bad_doc["report"]["failures"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(" | ");
    assert!(failures.contains("det MAX"), "{failures}");
    assert!(failures.contains("temp MAX"), "{failures}");
    assert!(failures.contains("memory dropped"), "{failures}");
    assert!(failures.contains("fault_ticks"), "{failures}");
}

#[tokio::test]
async fn esp_ui_alerts_exits_zero_when_clean_and_nonzero_on_fatal_or_critical() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Missing --url / --discover fails closed.
    let mut missing = Vec::new();
    assert_eq!(
        execute(
            &["esp".into(), "ui-alerts".into(), "--json".into()],
            &env,
            &mut missing,
        )
        .await,
        1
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
                                r#"{"temperature_c":86.0,"memory":{"free_sram_bytes":16384},"vision":{"fps":20.0,"det_max_us":45000},"camera_fault":{"state":"latched","active_faults":1}}"#,
                            ),
                            "/v1/metrics" => (
                                200,
                                r#"{"temperature_c":46.0,"memory":{"free_sram_bytes":262144},"vision":{"fps":38.0,"det_max_us":14000},"camera_fault":{"state":"healthy","active_faults":0}}"#,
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

    // 2. Clean board -> exit 0, OK verdict, strictly zero min.
    let (ok_addr, ok_stop, ok_srv) = spawn_mock(false);
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-alerts".into(),
            "--url".into(),
            format!("http://{ok_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    ok_stop.store(true, Ordering::Relaxed);
    ok_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-alerts");
    assert_eq!(ok_doc["verdict"], "OK");
    assert_eq!(ok_doc["report"]["fatal_count"], 0);
    assert_eq!(ok_doc["report"]["critical_count"], 0);

    // 3. Fatal + Critical board -> exit 1 (`FAIL`), Fatal sorted first.
    let (bad_addr, bad_stop, bad_srv) = spawn_mock(true);
    let mut bad_out = Vec::new();
    let rc_bad = execute(
        &[
            "esp".into(),
            "ui-alerts".into(),
            "--url".into(),
            format!("http://{bad_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut bad_out,
    )
    .await;
    bad_stop.store(true, Ordering::Relaxed);
    bad_srv.join().unwrap();

    assert_eq!(rc_bad, 1, "{}", String::from_utf8_lossy(&bad_out));
    let bad_doc: Value = serde_json::from_slice(&bad_out).unwrap();
    assert_eq!(bad_doc["ok"], false);
    assert_eq!(bad_doc["verdict"], "FAIL");
    assert_eq!(bad_doc["report"]["alerts"][0]["severity"], "fatal");
    assert!(bad_doc["markdown"].as_str().unwrap().contains("| FATAL |"));
}

#[tokio::test]
async fn esp_ui_calib_session_controls_session_renders_8x6_grid_and_handles_fallback() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Missing --url fails closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &["esp".into(), "ui-calib-session".into(), "--json".into()],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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
                                r#"{"camera_id":"cam0","width":1280,"height":720,"fx":910.0,"fy":911.0,"cx":640.0,"cy":360.0,"distortion":{"k1":-0.18,"k2":0.04,"p1":0.0,"p2":0.0,"k3":0.0},"reprojection_rms_px":0.22}"#,
                            ),
                            ("GET", "/v1/cameras/cam0/calibration/session") if support_session => (
                                "200 OK",
                                r#"{"state":"collecting","grid_mask":255,"accepted_shots":6,"target_shots":20,"rejected_shots":1,"scale_diversity_ok":true,"tilt_diversity_ok":false,"ready_to_solve":false}"#,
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

    // 2. Live session status + start + reset + 8x6 markdown grid (zero min).
    let (addr, stop, srv) = spawn_mock(true);
    let url = format!("http://{addr}/");

    let mut out = Vec::new();
    let rc = execute(
        &[
            "esp".into(),
            "ui-calib-session".into(),
            "--url".into(),
            url.clone(),
            "--action".into(),
            "status".into(),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut out,
    )
    .await;
    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&out));
    let raw = String::from_utf8(out).unwrap();
    assert!(!raw.contains("\"min") && !raw.contains("_min"));
    let doc: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["action"], "ui-calib-session");
    assert_eq!(doc["report"]["session_supported"], true);
    assert_eq!(doc["report"]["cells_covered"], 8);
    assert_eq!(doc["report"]["cells_total"], 48);
    assert_eq!(doc["report"]["scale_diversity_ok"], true);
    assert_eq!(doc["report"]["tilt_diversity_ok"], false);
    assert!(
        doc["markdown"]
            .as_str()
            .unwrap()
            .contains("Spatial Coverage Grid (8x6):")
    );
    assert!(
        doc["markdown"]
            .as_str()
            .unwrap()
            .contains("r0 # # # # # # # #")
    );

    let mut start_out = Vec::new();
    let rc_start = execute(
        &[
            "esp".into(),
            "ui-calib-session".into(),
            "--url".into(),
            url.clone(),
            "--camera-id".into(),
            "cam0".into(),
            "--action".into(),
            "start".into(),
            "--json".into(),
        ],
        &env,
        &mut start_out,
    )
    .await;
    assert_eq!(rc_start, 0, "{}", String::from_utf8_lossy(&start_out));
    let start_doc: Value = serde_json::from_slice(&start_out).unwrap();
    assert_eq!(start_doc["report"]["cells_covered"], 4);

    let mut reset_out = Vec::new();
    let rc_reset = execute(
        &[
            "esp".into(),
            "ui-calib-session".into(),
            "--url".into(),
            url,
            "--action".into(),
            "reset".into(),
            "--json".into(),
        ],
        &env,
        &mut reset_out,
    )
    .await;
    assert_eq!(rc_reset, 0, "{}", String::from_utf8_lossy(&reset_out));
    let reset_doc: Value = serde_json::from_slice(&reset_out).unwrap();
    assert_eq!(reset_doc["report"]["state"], "idle");
    assert_eq!(reset_doc["report"]["grid_mask"], 0);

    stop.store(true, Ordering::Relaxed);
    srv.join().unwrap();

    // 3. Fallback board (session 404, calibration 200).
    let (fb_addr, fb_stop, fb_srv) = spawn_mock(false);
    let mut fb_out = Vec::new();
    let rc_fb = execute(
        &[
            "esp".into(),
            "ui-calib-session".into(),
            "--url".into(),
            format!("http://{fb_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut fb_out,
    )
    .await;
    fb_stop.store(true, Ordering::Relaxed);
    fb_srv.join().unwrap();
    assert_eq!(rc_fb, 0, "{}", String::from_utf8_lossy(&fb_out));
    let fb_doc: Value = serde_json::from_slice(&fb_out).unwrap();
    assert_eq!(fb_doc["report"]["session_supported"], false);
    assert_eq!(fb_doc["report"]["state"], "unsupported");
    assert_eq!(fb_doc["report"]["solved"]["fx"], 910.0);
}

#[tokio::test]
async fn esp_ui_power_rails_measures_rails_synthesizes_fallback_and_flags_faults() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Missing --url / --discover fails closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &["esp".into(), "ui-power-rails".into(), "--json".into()],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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
                            ("measured_ok", "/v1/power") => (
                                "200 OK",
                                r#"{"total_power_mw":3900,"poe_class_budget_mw":15400,"faulted_rail_mask":0,"brownout_events":0,"rails":[{"name":"vdd_3v3","critical":true,"nominal_mv":3300,"lowest_mv":3270,"peak_mv":3320,"undervolt_floor_mv":3050,"overvolt_ceiling_mv":3550,"power_mw":{"avg":2300,"p50":2280,"p90":2410,"p99":2500,"max":2600},"health":"nominal"}]}"#,
                            ),
                            ("synthesized", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vdd_mv":3300,"thermal_power":{"power_mw":{"avg":1800,"p50":1790,"p90":1900,"p99":1950,"max":2000}}}"#,
                            ),
                            ("fault", "/v1/power") => (
                                "200 OK",
                                r#"{"total_power_mw":5100,"poe_class_budget_mw":15400,"faulted_rail_mask":"0x1","brownout_events":1,"brownout_imminent":true,"rails":[{"name":"vdd_3v3","critical":true,"nominal_mv":3300,"lowest_mv":2800,"peak_mv":3300,"undervolt_floor_mv":3050,"overvolt_ceiling_mv":3550,"power_mw":{"avg":3100,"p50":3050,"p90":3200,"p99":3300,"max":3400},"health":"brownout"}]}"#,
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

    // 2. Clean measured + synthesized fleet -> exit 0, strictly zero min.
    let (ok_addr, ok_stop, ok_srv) = spawn_mock("measured_ok");
    let (syn_addr, syn_stop, syn_srv) = spawn_mock("synthesized");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-power-rails".into(),
            "--url".into(),
            format!("http://{ok_addr}/"),
            "--url".into(),
            format!("http://{syn_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    ok_stop.store(true, Ordering::Relaxed);
    syn_stop.store(true, Ordering::Relaxed);
    ok_srv.join().unwrap();
    syn_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-power-rails");
    assert_eq!(ok_doc["verdict"], "OK");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["synthesized_boards"], 1);
    assert!(ok_doc["markdown"].as_str().unwrap().contains("`measured`"));
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("`synthesized`")
    );

    // 3. Brownout board -> exit 1 (`FAIL`).
    let (bad_addr, bad_stop, bad_srv) = spawn_mock("fault");
    let mut bad_out = Vec::new();
    let rc_bad = execute(
        &[
            "esp".into(),
            "ui-power-rails".into(),
            "--url".into(),
            format!("http://{bad_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut bad_out,
    )
    .await;
    bad_stop.store(true, Ordering::Relaxed);
    bad_srv.join().unwrap();
    assert_eq!(rc_bad, 1, "{}", String::from_utf8_lossy(&bad_out));
    let bad_doc: Value = serde_json::from_slice(&bad_out).unwrap();
    assert_eq!(bad_doc["ok"], false);
    assert_eq!(bad_doc["verdict"], "FAIL");
    assert_eq!(bad_doc["report"]["total_brownout_events"], 1);
}

#[tokio::test]
async fn esp_ui_stage_profiler_parses_loop_spikes_and_fallback_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-stage-profiler".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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
                            ("measured_ok", "/v1/profiler") => (
                                "200 OK",
                                r#"{"total":{"avg_us":14000,"p50_us":13600,"p90_us":16000,"p99_us":18200,"max_us":19400,"lifetime_max_us":20100},"spike_threshold_us":33333,"spike_count":0,"stages":[{"tag":"det","avg_us":9200,"p50_us":9000,"p90_us":10500,"p99_us":11900,"max_us":12500,"lifetime_max_us":13000},{"tag":"isp","avg_us":3000,"p50_us":2900,"p90_us":3500,"p99_us":4000,"max_us":4400,"lifetime_max_us":4600},{"tag":"jpeg","avg_us":1800,"p50_us":1700,"p90_us":2000,"p99_us":2300,"max_us":2500,"lifetime_max_us":2500}],"worst_frame":{"frame_idx":64,"total_us":19400,"dominant_stage":"det","dominant_stage_us":12500,"dominant_share_permille":644,"unaccounted_us":0,"stage_us":[{"tag":"det","us":12500},{"tag":"isp","us":4400},{"tag":"jpeg","us":2500}]}}"#,
                            ),
                            ("synthesized", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":38.0,"frames_total":120,"det_avg_us":9000,"det_p50_us":8800,"det_p90_us":10800,"det_p99_us":12400,"det_max_us":13200,"loop_avg_us":12000,"loop_p50_us":11700,"loop_p90_us":14400,"loop_p99_us":16500,"loop_max_us":17800}}"#,
                            ),
                            ("spike_logs", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":29.0,"det_avg_us":12000,"det_p50_us":11500,"det_p90_us":14000,"det_p99_us":16000,"det_max_us":17000,"loop_avg_us":18000,"loop_p50_us":17500,"loop_p90_us":24000,"loop_p99_us":31000,"loop_max_us":44200}}"#,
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

    // 2. Clean measured + synthesized fleet -> exit 0, strictly zero min.
    let (ok_addr, ok_stop, ok_srv) = spawn_mock("measured_ok");
    let (syn_addr, syn_stop, syn_srv) = spawn_mock("synthesized");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-stage-profiler".into(),
            "--url".into(),
            format!("http://{ok_addr}/"),
            "--url".into(),
            format!("http://{syn_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    ok_stop.store(true, Ordering::Relaxed);
    syn_stop.store(true, Ordering::Relaxed);
    ok_srv.join().unwrap();
    syn_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-stage-profiler");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["synthesized_boards"], 1);
    assert_eq!(ok_doc["report"]["total_spike_count"], 0);
    assert!(ok_doc["markdown"].as_str().unwrap().contains("measured"));
    assert!(ok_doc["markdown"].as_str().unwrap().contains("synthesized"));

    // 3. Spike-log board -> exit 1 (`FAIL`), dominant stage = `jpeg`.
    let (sp_addr, sp_stop, sp_srv) = spawn_mock("spike_logs");
    let mut sp_out = Vec::new();
    let rc_sp = execute(
        &[
            "esp".into(),
            "ui-stage-profiler".into(),
            "--url".into(),
            format!("http://{sp_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut sp_out,
    )
    .await;
    sp_stop.store(true, Ordering::Relaxed);
    sp_srv.join().unwrap();
    assert_eq!(rc_sp, 1, "{}", String::from_utf8_lossy(&sp_out));
    let sp_raw = String::from_utf8(sp_out).unwrap();
    assert!(!sp_raw.contains("\"min") && !sp_raw.contains("_min"));
    let sp_doc: Value = serde_json::from_str(&sp_raw).unwrap();
    assert_eq!(sp_doc["ok"], false);
    assert_eq!(sp_doc["verdict"], "FAIL");
    assert_eq!(sp_doc["report"]["spike_log_boards"], 1);
    assert_eq!(sp_doc["report"]["total_spike_count"], 1);
    assert_eq!(sp_doc["report"]["worst_dominant_stage"], "jpeg");
    assert_eq!(sp_doc["report"]["worst_dominant_stage_us"], 18_400);
}

#[tokio::test]
async fn esp_ui_frame_pacer_inspects_measured_derived_and_slipping_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-frame-pacer".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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
                            ("measured_ok", "/v1/pacer") => (
                                "200 OK",
                                r#"{"nominal_period_us":33333,"frames":120,"on_time_frames":120,"jitter_frames":0,"single_slip_frames":0,"double_slip_frames":0,"severe_slip_frames":0,"vsync_timeout_count":0,"underrun_count":0,"on_time_permille":1000,"pacing_verdict":"locked","frame_period_us":{"avg_us":33300,"p50_us":33320,"p90_us":33380,"p99_us":33450,"max_us":33500,"lifetime_max_us":33600},"capture_wait_us":{"avg_us":1500,"p50_us":1480,"p90_us":1650,"p99_us":1800,"max_us":1900,"lifetime_max_us":2000},"display_vsync_us":{"avg_us":400,"p50_us":390,"p90_us":450,"p99_us":500,"max_us":540,"lifetime_max_us":600}}"#,
                            ),
                            ("derived_ok", "/v1/cameras") => {
                                ("200 OK", r#"[{"id":"cam0","fps_configured":30}]"#)
                            }
                            ("derived_ok", "/v1/metrics") => (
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

    // 2. Clean measured + derived locked fleet -> exit 0, strictly zero min.
    let (ok_addr, ok_stop, ok_srv) = spawn_mock("measured_ok");
    let (der_addr, der_stop, der_srv) = spawn_mock("derived_ok");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-frame-pacer".into(),
            "--url".into(),
            format!("http://{ok_addr}/"),
            "--url".into(),
            format!("http://{der_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    ok_stop.store(true, Ordering::Relaxed);
    der_stop.store(true, Ordering::Relaxed);
    ok_srv.join().unwrap();
    der_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-frame-pacer");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["derived_boards"], 1);
    assert_eq!(ok_doc["report"]["passed_boards"], 2);
    assert_eq!(ok_doc["report"]["worst_pacing_verdict"], "locked");
    assert_eq!(ok_doc["report"]["floor_on_time_permille"], 1000);
    assert!(ok_doc["markdown"].as_str().unwrap().contains("measured"));
    assert!(ok_doc["markdown"].as_str().unwrap().contains("derived"));

    // 3. Severe-slipping board -> exit 1 (`FAIL`).
    let (sl_addr, sl_stop, sl_srv) = spawn_mock("slipping");
    let mut sl_out = Vec::new();
    let rc_sl = execute(
        &[
            "esp".into(),
            "ui-frame-pacer".into(),
            "--url".into(),
            format!("http://{sl_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut sl_out,
    )
    .await;
    sl_stop.store(true, Ordering::Relaxed);
    sl_srv.join().unwrap();
    assert_eq!(rc_sl, 1, "{}", String::from_utf8_lossy(&sl_out));
    let sl_raw = String::from_utf8(sl_out).unwrap();
    assert!(!sl_raw.contains("\"min") && !sl_raw.contains("_min"));
    let sl_doc: Value = serde_json::from_str(&sl_raw).unwrap();
    assert_eq!(sl_doc["ok"], false);
    assert_eq!(sl_doc["verdict"], "FAIL");
    assert_eq!(sl_doc["report"]["derived_boards"], 1);
    assert!(
        sl_doc["report"]["total_severe_slip_frames"]
            .as_u64()
            .unwrap()
            >= 1
    );
}

#[tokio::test]
async fn esp_ui_memory_headroom_inspects_measured_derived_zero_psram_and_oom_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-memory-headroom".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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

    // 2. Clean measured PSRAM + derived 0-PSRAM fleet -> exit 0, strictly zero min.
    let (ok_addr, ok_stop, ok_srv) = spawn_mock("measured_psram");
    let (zp_addr, zp_stop, zp_srv) = spawn_mock("derived_zero_psram");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-memory-headroom".into(),
            "--url".into(),
            format!("http://{ok_addr}/"),
            "--url".into(),
            format!("http://{zp_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    ok_stop.store(true, Ordering::Relaxed);
    zp_stop.store(true, Ordering::Relaxed);
    ok_srv.join().unwrap();
    zp_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-memory-headroom");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["derived_boards"], 1);
    assert_eq!(ok_doc["report"]["psram_present_boards"], 1);
    assert_eq!(ok_doc["report"]["zero_psram_boards"], 1);
    assert_eq!(ok_doc["report"]["worst_health"], "nominal");
    assert!(ok_doc["markdown"].as_str().unwrap().contains("0-PSRAM"));
    assert!(ok_doc["markdown"].as_str().unwrap().contains("measured"));
    assert!(ok_doc["markdown"].as_str().unwrap().contains("derived"));

    // 3. Exhausted OOM board -> exit 1 (`FAIL`).
    let (ex_addr, ex_stop, ex_srv) = spawn_mock("exhausted_oom");
    let mut ex_out = Vec::new();
    let rc_ex = execute(
        &[
            "esp".into(),
            "ui-memory-headroom".into(),
            "--url".into(),
            format!("http://{ex_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut ex_out,
    )
    .await;
    ex_stop.store(true, Ordering::Relaxed);
    ex_srv.join().unwrap();
    assert_eq!(rc_ex, 1, "{}", String::from_utf8_lossy(&ex_out));
    let ex_raw = String::from_utf8(ex_out).unwrap();
    assert!(!ex_raw.contains("\"min") && !ex_raw.contains("_min"));
    let ex_doc: Value = serde_json::from_str(&ex_raw).unwrap();
    assert_eq!(ex_doc["ok"], false);
    assert_eq!(ex_doc["verdict"], "FAIL");
    assert_eq!(ex_doc["report"]["worst_health"], "exhausted");
    assert_eq!(ex_doc["report"]["total_oom_events"], 2);
}

#[tokio::test]
async fn esp_ui_exposure_inspects_measured_derived_budget_limited_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-exposure".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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
                            ("measured_ok", "/v1/exposure") => (
                                "200 OK",
                                r#"{"camera_id":"cam0","ae_state":"auto","health":"nominal","driver_fault":false,"window_samples":120,"windows_completed":2,"last":{"exposure_us":4200,"gain_q8":384,"mean_luma":124,"dark_permille":10,"bright_permille":15,"frame_budget_us":33333},"window":{"frames":120,"budget_exceeded_frames":0,"clipped_frames":0,"saturated_gain_frames":0,"underexposed_frames":0,"fault_frames":0,"budget_exceeded_permille":0,"clipped_permille":0,"saturated_gain_permille":0},"lifetime":{"frames":240,"budget_exceeded_frames":0,"clipped_frames":0,"saturated_gain_frames":0,"underexposed_frames":0,"fault_frames":0,"budget_exceeded_permille":0,"clipped_permille":0,"saturated_gain_permille":0},"exposure_us":{"samples":120,"avg":4100,"p50":4050,"p90":4300,"p99":4500,"max":4600,"lifetime_max":4800},"gain_q8":{"samples":120,"avg":380,"p50":384,"p90":400,"p99":420,"max":440,"lifetime_max":460},"mean_luma":{"samples":120,"avg":122,"p50":124,"p90":130,"p99":136,"max":140,"lifetime_max":145}}"#,
                            ),
                            ("derived_ok", "/v1/cameras") => (
                                "200 OK",
                                r#"[{"id":"cam0","fps_configured":30,"ae_enable":true}]"#,
                            ),
                            ("derived_ok", "/v1/cameras/cam0/controls") => (
                                "200 OK",
                                r#"{"exposure_us":3800,"analogue_gain":1.5,"ae_enable":true,"mean_luma":118}"#,
                            ),
                            ("derived_ok", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"frames_total":90},"camera_fault":{"state":"healthy","active_faults":0}}"#,
                            ),
                            ("budget_limited", "/v1/cameras") => (
                                "200 OK",
                                r#"[{"id":"cam0","fps_configured":30,"ae_enable":true}]"#,
                            ),
                            ("budget_limited", "/v1/cameras/cam0/controls") => (
                                "200 OK",
                                r#"{"exposure_us":36000,"analogue_gain":2.0,"ae_enable":true,"mean_luma":110}"#,
                            ),
                            ("budget_limited", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"frames_total":60},"camera_fault":{"state":"healthy","active_faults":0}}"#,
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

    // 2. Clean measured + derived nominal fleet -> exit 0, strictly zero min.
    let (ok_addr, ok_stop, ok_srv) = spawn_mock("measured_ok");
    let (der_addr, der_stop, der_srv) = spawn_mock("derived_ok");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-exposure".into(),
            "--url".into(),
            format!("http://{ok_addr}/"),
            "--url".into(),
            format!("http://{der_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    ok_stop.store(true, Ordering::Relaxed);
    der_stop.store(true, Ordering::Relaxed);
    ok_srv.join().unwrap();
    der_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-exposure");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["derived_boards"], 1);
    assert_eq!(ok_doc["report"]["worst_health"], "nominal");
    assert!(ok_doc["markdown"].as_str().unwrap().contains("measured"));
    assert!(ok_doc["markdown"].as_str().unwrap().contains("derived"));

    // 3. Budget-limited board (exposure_us >= frame_budget_us) -> exit 1 (`FAIL`).
    let (bl_addr, bl_stop, bl_srv) = spawn_mock("budget_limited");
    let mut bl_out = Vec::new();
    let rc_bl = execute(
        &[
            "esp".into(),
            "ui-exposure".into(),
            "--url".into(),
            format!("http://{bl_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut bl_out,
    )
    .await;
    bl_stop.store(true, Ordering::Relaxed);
    bl_srv.join().unwrap();
    assert_eq!(rc_bl, 1, "{}", String::from_utf8_lossy(&bl_out));
    let bl_raw = String::from_utf8(bl_out).unwrap();
    assert!(!bl_raw.contains("\"min") && !bl_raw.contains("_min"));
    let bl_doc: Value = serde_json::from_str(&bl_raw).unwrap();
    assert_eq!(bl_doc["ok"], false);
    assert_eq!(bl_doc["verdict"], "FAIL");
    assert_eq!(bl_doc["report"]["worst_health"], "budget_limited");
    assert!(
        bl_doc["report"]["total_budget_exceeded_frames"]
            .as_u64()
            .unwrap()
            >= 1
    );
}

#[tokio::test]
async fn esp_ui_max_latency_sla_inspects_measured_derived_breached_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-max-latency-sla".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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
                            ("measured_ok", "/v1/sla") => (
                                "200 OK",
                                r#"{"verdict":"compliant","action":"none","loop_max_budget_us":40000,"window_samples":120,"windows_completed":2,"compliance_permille":1000,"lifetime_compliance_permille":1000,"frames":120,"breach_frames":0,"lifetime_frames":240,"lifetime_breach_frames":0,"loop_window_max_us":18200,"loop_lifetime_max_us":19000,"loop_worst_excess_us":0,"max_breach_streak":0,"clean_streak":120,"worst_offender_idx":null,"worst_offender_stage":"","stages":[{"idx":0,"name":"det","max_budget_us":30000,"window_max_us":14500,"lifetime_max_us":15000,"breach_count":0,"lifetime_breach_count":0,"consecutive_breach_streak":0,"worst_breach_excess_us":0}]}"#,
                            ),
                            ("derived_tight", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"frames_total":90,"loop_max_us":35500,"det_max_us":28000}}"#,
                            ),
                            ("chronic_breach", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"frames_total":100,"loop_max_us":49000,"det_max_us":38500}}"#,
                            ),
                            ("chronic_breach", "/v1/logs") => (
                                "200 OK",
                                concat!(
                                    "loop_spike cap_us=7000 det_us=36000 pose_us=2000 total_us=45000\n",
                                    "loop_spike cap_us=7500 det_us=37500 pose_us=2000 total_us=47000\n",
                                    "loop_spike cap_us=8000 det_us=38500 pose_us=2500 total_us=49000\n"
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

    // 2. Clean measured + derived margin-tight fleet -> exit 0, strictly zero min.
    let (ok_addr, ok_stop, ok_srv) = spawn_mock("measured_ok");
    let (tight_addr, tight_stop, tight_srv) = spawn_mock("derived_tight");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-max-latency-sla".into(),
            "--url".into(),
            format!("http://{ok_addr}/"),
            "--url".into(),
            format!("http://{tight_addr}/"),
            "--budget-us".into(),
            "40000".into(),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    ok_stop.store(true, Ordering::Relaxed);
    tight_stop.store(true, Ordering::Relaxed);
    ok_srv.join().unwrap();
    tight_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-max-latency-sla");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["derived_boards"], 1);
    assert_eq!(ok_doc["report"]["worst_sla_verdict"], "margin_tight");
    assert_eq!(ok_doc["report"]["floor_compliance_permille"], 1000);
    assert!(ok_doc["markdown"].as_str().unwrap().contains("measured"));
    assert!(ok_doc["markdown"].as_str().unwrap().contains("derived"));

    // 3. Chronic breach board -> exit 1 (`FAIL`).
    let (cb_addr, cb_stop, cb_srv) = spawn_mock("chronic_breach");
    let mut cb_out = Vec::new();
    let rc_cb = execute(
        &[
            "esp".into(),
            "ui-max-latency-sla".into(),
            "--url".into(),
            format!("http://{cb_addr}/"),
            "--budget-us".into(),
            "40000".into(),
            "--json".into(),
        ],
        &env,
        &mut cb_out,
    )
    .await;
    cb_stop.store(true, Ordering::Relaxed);
    cb_srv.join().unwrap();
    assert_eq!(rc_cb, 1, "{}", String::from_utf8_lossy(&cb_out));
    let cb_raw = String::from_utf8(cb_out).unwrap();
    assert!(!cb_raw.contains("\"min") && !cb_raw.contains("_min"));
    let cb_doc: Value = serde_json::from_str(&cb_raw).unwrap();
    assert_eq!(cb_doc["ok"], false);
    assert_eq!(cb_doc["verdict"], "FAIL");
    assert_eq!(cb_doc["report"]["worst_sla_verdict"], "chronic_breach");
    assert_eq!(cb_doc["report"]["boards"][0]["worst_offender_stage"], "det");
    assert_eq!(cb_doc["report"]["total_breach_frames"], 3);
}

#[tokio::test]
async fn esp_ui_core_balance_inspects_measured_single_core_starved_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-core-balance".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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
                                r#"{"health":"balanced","window_samples":120,"windows_completed":2,"parallel_efficiency_permille":955,"lifetime_parallel_efficiency_permille":950,"last_core0_permille":510,"last_core1_permille":470,"last_imbalance_permille":78,"last_parallel_efficiency_permille":960,"window":{"frames":120,"saturated_core0_frames":0,"saturated_core1_frames":0,"starved_peer_frames":0,"skewed_frames":0},"lifetime":{"frames":240,"saturated_core0_frames":0,"saturated_core1_frames":0,"starved_peer_frames":0,"skewed_frames":0},"core0_permille":{"samples":120,"avg":505,"p50":510,"p90":530,"p99":550,"max":570,"lifetime_max":590},"core1_permille":{"samples":120,"avg":465,"p50":470,"p90":495,"p99":515,"max":530,"lifetime_max":550},"imbalance_permille":{"samples":120,"avg":75,"p50":78,"p90":95,"p99":110,"max":120,"lifetime_max":130}}"#,
                            ),
                            ("derived_single", "/v1/metrics") => (
                                "200 OK",
                                r#"{"cpu_cores":[45.0],"vision":{"frames_total":90}}"#,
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

    // 2. Measured balanced + derived single-core fleet -> exit 0, strictly zero min.
    let (ok_addr, ok_stop, ok_srv) = spawn_mock("measured_balanced");
    let (s_addr, s_stop, s_srv) = spawn_mock("derived_single");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-core-balance".into(),
            "--url".into(),
            format!("http://{ok_addr}/"),
            "--url".into(),
            format!("http://{s_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    ok_stop.store(true, Ordering::Relaxed);
    s_stop.store(true, Ordering::Relaxed);
    ok_srv.join().unwrap();
    s_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-core-balance");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["derived_boards"], 1);
    assert_eq!(ok_doc["report"]["dual_core_boards"], 1);
    assert_eq!(ok_doc["report"]["single_core_boards"], 1);
    assert_eq!(ok_doc["report"]["worst_health"], "balanced");
    assert!(ok_doc["markdown"].as_str().unwrap().contains("measured"));
    assert!(ok_doc["markdown"].as_str().unwrap().contains("derived"));

    // 3. Starved peer board -> exit 1 (`FAIL`).
    let (st_addr, st_stop, st_srv) = spawn_mock("derived_starved");
    let mut st_out = Vec::new();
    let rc_st = execute(
        &[
            "esp".into(),
            "ui-core-balance".into(),
            "--url".into(),
            format!("http://{st_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut st_out,
    )
    .await;
    st_stop.store(true, Ordering::Relaxed);
    st_srv.join().unwrap();
    assert_eq!(rc_st, 1, "{}", String::from_utf8_lossy(&st_out));
    let st_raw = String::from_utf8(st_out).unwrap();
    assert!(!st_raw.contains("\"min") && !st_raw.contains("_min"));
    let st_doc: Value = serde_json::from_str(&st_raw).unwrap();
    assert_eq!(st_doc["ok"], false);
    assert_eq!(st_doc["verdict"], "FAIL");
    assert_eq!(st_doc["report"]["worst_health"], "starved");
    assert_eq!(st_doc["report"]["total_starved_peer_frames"], 100);
}

#[tokio::test]
async fn esp_ui_health_rollup_inspects_measured_16_derived_sparse_critical_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-health-rollup".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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

    // 2. Measured 16/16 (0xFFFF) + derived sparse fleet -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_16");
    let (s_addr, s_stop, s_srv) = spawn_mock("derived_sparse");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-health-rollup".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{s_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    s_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    s_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-health-rollup");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["derived_boards"], 1);
    assert_eq!(
        ok_doc["report"]["boards"][0]["active_subsystem_mask"],
        0xFFFF
    );
    assert_eq!(ok_doc["report"]["boards"][1]["active_count"], 5);
    assert!(ok_doc["markdown"].as_str().unwrap().contains("0xffff"));

    // 3. Critical board -> exit 1 (`FAIL`).
    let (c_addr, c_stop, c_srv) = spawn_mock("derived_critical");
    let mut c_out = Vec::new();
    let rc_c = execute(
        &[
            "esp".into(),
            "ui-health-rollup".into(),
            "--url".into(),
            format!("http://{c_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut c_out,
    )
    .await;
    c_stop.store(true, Ordering::Relaxed);
    c_srv.join().unwrap();
    assert_eq!(rc_c, 1, "{}", String::from_utf8_lossy(&c_out));
    let c_raw = String::from_utf8(c_out).unwrap();
    assert!(!c_raw.contains("\"min") && !c_raw.contains("_min"));
    let c_doc: Value = serde_json::from_str(&c_raw).unwrap();
    assert_eq!(c_doc["ok"], false);
    assert_eq!(c_doc["verdict"], "FAIL");
    assert_eq!(c_doc["report"]["worst_overall"], "critical");
    assert_eq!(c_doc["report"]["total_critical_count"], 2);
    assert_eq!(c_doc["report"]["worst_subsystem_tag"], "memory");
}

#[tokio::test]
async fn esp_ui_dma_contention_inspects_measured_derived_logs_underrun_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-dma-contention".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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

    // 2. Measured clear + derived logs fleet -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_clear");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_logs");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-dma-contention".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-dma-contention");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["derived_boards"], 1);
    assert_eq!(ok_doc["report"]["boards"][0]["health"], "clear");
    assert_eq!(ok_doc["report"]["boards"][1]["health"], "contended");
    assert_eq!(ok_doc["report"]["boards"][1]["dominant_channel"], "csi");
    assert_eq!(ok_doc["report"]["boards"][1]["stall_us"]["max"], 7100);
    assert!(ok_doc["markdown"].as_str().unwrap().contains("csi_rx"));

    // 3. Underrun board -> exit 1 (`FAIL`).
    let (u_addr, u_stop, u_srv) = spawn_mock("measured_underrun");
    let mut u_out = Vec::new();
    let rc_u = execute(
        &[
            "esp".into(),
            "ui-dma-contention".into(),
            "--url".into(),
            format!("http://{u_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut u_out,
    )
    .await;
    u_stop.store(true, Ordering::Relaxed);
    u_srv.join().unwrap();
    assert_eq!(rc_u, 1, "{}", String::from_utf8_lossy(&u_out));
    let u_raw = String::from_utf8(u_out).unwrap();
    assert!(!u_raw.contains("\"min") && !u_raw.contains("_min"));
    let u_doc: Value = serde_json::from_str(&u_raw).unwrap();
    assert_eq!(u_doc["ok"], false);
    assert_eq!(u_doc["verdict"], "FAIL");
    assert_eq!(u_doc["report"]["worst_health"], "underrun");
    assert_eq!(u_doc["report"]["total_underruns"], 3);
    assert_eq!(u_doc["report"]["total_timeouts"], 1);
}

#[tokio::test]
async fn esp_ui_work_scheduler_inspects_measured_derived_logs_override_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-work-scheduler".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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

    // 2. Measured balanced + derived logs fleet -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_balanced");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_logs");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-work-scheduler".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-work-scheduler");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["derived_boards"], 1);
    assert_eq!(ok_doc["report"]["boards"][0]["health"], "balanced");
    assert_eq!(ok_doc["report"]["boards"][1]["health"], "deferred");
    assert_eq!(ok_doc["report"]["boards"][1]["heavy_collisions_avoided"], 2);
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("Anti-Collision Work Scheduler")
    );

    // 3. Starvation override board -> exit 1 (`FAIL`).
    let (o_addr, o_stop, o_srv) = spawn_mock("measured_override");
    let mut o_out = Vec::new();
    let rc_o = execute(
        &[
            "esp".into(),
            "ui-work-scheduler".into(),
            "--url".into(),
            format!("http://{o_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut o_out,
    )
    .await;
    o_stop.store(true, Ordering::Relaxed);
    o_srv.join().unwrap();
    assert_eq!(rc_o, 1, "{}", String::from_utf8_lossy(&o_out));
    let o_raw = String::from_utf8(o_out).unwrap();
    assert!(!o_raw.contains("\"min") && !o_raw.contains("_min"));
    let o_doc: Value = serde_json::from_str(&o_raw).unwrap();
    assert_eq!(o_doc["ok"], false);
    assert_eq!(o_doc["verdict"], "FAIL");
    assert_eq!(o_doc["report"]["worst_health"], "starvation_override");
    assert_eq!(o_doc["report"]["total_deadline_overrides"], 2);
}

#[tokio::test]
async fn esp_ui_fleet_beacons_inspects_measured_derived_na_temp_critical_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-fleet-beacons".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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

    // 2. Measured fleet + derived board with N/A temp (-32768) -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_ok");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_na_temp");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-fleet-beacons".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-fleet-beacons");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["derived_boards"], 1);
    assert_eq!(ok_doc["report"]["total_online_nodes"], 3);
    assert_eq!(ok_doc["report"]["total_critical_nodes"], 0);
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][0]["online_nodes"], 2);
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert_eq!(ok_doc["report"]["boards"][1]["temp_c_x10"]["samples"], 0);
    assert_eq!(ok_doc["report"]["boards"][1]["temp_c_x10"]["max"], -32768);
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("Fleet Health Beacons")
    );

    // 3. Critical node board -> exit 1 (`FAIL`).
    let (c_addr, c_stop, c_srv) = spawn_mock("measured_critical");
    let mut c_out = Vec::new();
    let rc_c = execute(
        &[
            "esp".into(),
            "ui-fleet-beacons".into(),
            "--url".into(),
            format!("http://{c_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut c_out,
    )
    .await;
    c_stop.store(true, Ordering::Relaxed);
    c_srv.join().unwrap();
    assert_eq!(rc_c, 1, "{}", String::from_utf8_lossy(&c_out));
    let c_raw = String::from_utf8(c_out).unwrap();
    assert!(!c_raw.contains("\"min") && !c_raw.contains("_min"));
    let c_doc: Value = serde_json::from_str(&c_raw).unwrap();
    assert_eq!(c_doc["ok"], false);
    assert_eq!(c_doc["verdict"], "FAIL");
    assert_eq!(c_doc["report"]["worst_overall"], "critical");
    assert_eq!(c_doc["report"]["total_critical_nodes"], 1);
}

#[tokio::test]
async fn esp_ui_vision_compliance_inspects_measured_derived_warn_fail_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-vision-compliance".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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

    // 2. Measured pass + derived warn -> exit 0 (`PASS`), strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_pass");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_warn");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-vision-compliance".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-vision-compliance");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["derived_boards"], 1);
    assert_eq!(ok_doc["report"]["common_active_mask_hex"], "0x3f");
    assert_eq!(ok_doc["report"]["worst_overall"], "warn");
    assert_eq!(ok_doc["report"]["worst_check"], "latency");
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert_eq!(ok_doc["report"]["boards"][1]["vision_score_permille"], 875);
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU Vision Compliance")
    );

    // 3. Measured fail board -> exit 1 (`FAIL`).
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_fail");
    let mut f_out = Vec::new();
    let rc_f = execute(
        &[
            "esp".into(),
            "ui-vision-compliance".into(),
            "--url".into(),
            format!("http://{f_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut f_out,
    )
    .await;
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(rc_f, 1, "{}", String::from_utf8_lossy(&f_out));
    let f_raw = String::from_utf8(f_out).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
    let f_doc: Value = serde_json::from_str(&f_raw).unwrap();
    assert_eq!(f_doc["ok"], false);
    assert_eq!(f_doc["verdict"], "FAIL");
    assert_eq!(f_doc["report"]["worst_overall"], "fail");
    assert_eq!(f_doc["report"]["worst_check"], "pose");
    assert_eq!(f_doc["report"]["total_fail_count"], 1);
}

#[tokio::test]
async fn esp_ui_vision_budget_inspects_measured_derived_tight_overrun_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-vision-budget".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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

    // 2. Measured on_budget + derived tight -> exit 0 (`PASS`), strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_ok");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_tight");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-vision-budget".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-vision-budget");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["derived_boards"], 1);
    assert_eq!(ok_doc["report"]["worst_verdict"], "tight");
    assert_eq!(ok_doc["report"]["dominant_stage"], "detect");
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert_eq!(ok_doc["report"]["boards"][1]["budget_verdict"], "tight");
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU Vision Pipeline Budget")
    );

    // 3. Measured overrun board -> exit 1 (`FAIL`).
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_overrun");
    let mut f_out = Vec::new();
    let rc_f = execute(
        &[
            "esp".into(),
            "ui-vision-budget".into(),
            "--url".into(),
            format!("http://{f_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut f_out,
    )
    .await;
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(rc_f, 1, "{}", String::from_utf8_lossy(&f_out));
    let f_raw = String::from_utf8(f_out).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
    let f_doc: Value = serde_json::from_str(&f_raw).unwrap();
    assert_eq!(f_doc["ok"], false);
    assert_eq!(f_doc["verdict"], "FAIL");
    assert_eq!(f_doc["report"]["worst_verdict"], "overrun");
    assert_eq!(f_doc["report"]["total_overrun_frames"], 12);
}

#[tokio::test]
async fn esp_ui_camera_integrity_inspects_measured_derived_degraded_faulted_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-camera-integrity".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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

    // 2. Measured clean + derived degraded -> exit 0 (`PASS`), strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_clean");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_degraded");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-camera-integrity".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-camera-integrity");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["derived_boards"], 1);
    assert_eq!(ok_doc["report"]["worst_verdict"], "degraded");
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][0]["integrity_verdict"], "clean");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert_eq!(
        ok_doc["report"]["boards"][1]["integrity_verdict"],
        "degraded"
    );
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU Camera Frame Integrity")
    );

    // 3. Measured faulted board -> exit 1 (`FAIL`).
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_faulted");
    let mut f_out = Vec::new();
    let rc_f = execute(
        &[
            "esp".into(),
            "ui-camera-integrity".into(),
            "--url".into(),
            format!("http://{f_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut f_out,
    )
    .await;
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(rc_f, 1, "{}", String::from_utf8_lossy(&f_out));
    let f_raw = String::from_utf8(f_out).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
    let f_doc: Value = serde_json::from_str(&f_raw).unwrap();
    assert_eq!(f_doc["ok"], false);
    assert_eq!(f_doc["verdict"], "FAIL");
    assert_eq!(f_doc["report"]["worst_verdict"], "faulted");
    assert_eq!(f_doc["report"]["worst_drop_rate_permille"], 125);
    assert_eq!(f_doc["report"]["worst_crc_err_rate_permille"], 25);
    assert_eq!(f_doc["report"]["boards"][0]["frame_drop_count"], 15);
    assert_eq!(f_doc["report"]["boards"][0]["crc_err_count"], 3);
}

#[tokio::test]
async fn esp_ui_relay_link_inspects_measured_derived_lossy_stalled_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP rejected fail-closed.
    let mut err_out = Vec::new();
    let rc_err = execute(
        &[
            "esp".into(),
            "ui-relay-link".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut err_out,
    )
    .await;
    assert_ne!(rc_err, 0);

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

    // 2. Measured healthy + derived lossy -> exit 0 (`PASS`), strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_healthy");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_lossy");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-relay-link".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-relay-link");
    assert_eq!(ok_doc["verdict"], "PASS");
    assert_eq!(ok_doc["report"]["measured_boards"], 1);
    assert_eq!(ok_doc["report"]["derived_boards"], 1);
    assert_eq!(ok_doc["report"]["worst_verdict"], "lossy");
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][0]["relay_verdict"], "healthy");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert_eq!(ok_doc["report"]["boards"][1]["relay_verdict"], "lossy");
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU Multi-Sink Relay Link Health")
    );

    // 3. Measured stalled board -> exit 1 (`FAIL`).
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_stalled");
    let mut f_out = Vec::new();
    let rc_f = execute(
        &[
            "esp".into(),
            "ui-relay-link".into(),
            "--url".into(),
            format!("http://{f_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut f_out,
    )
    .await;
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(rc_f, 1, "{}", String::from_utf8_lossy(&f_out));
    let f_raw = String::from_utf8(f_out).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
    let f_doc: Value = serde_json::from_str(&f_raw).unwrap();
    assert_eq!(f_doc["ok"], false);
    assert_eq!(f_doc["verdict"], "FAIL");
    assert_eq!(f_doc["report"]["worst_verdict"], "stalled");
    assert_eq!(f_doc["report"]["worst_stale_sinks"], 2);
    assert_eq!(f_doc["report"]["worst_crc_err_rate_permille"], 150);
    assert_eq!(f_doc["report"]["worst_drop_rate_permille"], 333);
}

#[tokio::test]
async fn esp_ui_display_health_inspects_measured_derived_tearing_underrun_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP fails closed with exit 1.
    let mut pub_out = Vec::new();
    let rc_pub = execute(
        &[
            "esp".into(),
            "ui-display-health".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut pub_out,
    )
    .await;
    assert_eq!(rc_pub, 1, "{}", String::from_utf8_lossy(&pub_out));
    let pub_doc: Value = serde_json::from_slice(&pub_out).unwrap();
    assert_eq!(pub_doc["ok"], false);
    assert!(
        pub_doc["error"]
            .as_str()
            .unwrap()
            .contains("refused non-local")
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_nonblocking(false);
                        let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
                        let mut buf = [0u8; 2048];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let first = std::str::from_utf8(&buf[..n])
                            .unwrap_or("")
                            .lines()
                            .next()
                            .unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_smooth", "/v1/display/health") => (
                                200,
                                r#"{"label":"disp-a","verdict":"smooth","target_period_us":16667,"fb_pixels":384000,"window_samples":120,"windows_completed":2,"frames_committed":120,"underrun_count":0,"vsync_timeout_count":0,"skipped_commits":0,"refresh_fps_x10":600,"dirty_area_permille":240,"last":{"vsync_wait_us":1100,"redraw_us":6100,"dirty_area_permille":240,"committed":true,"underrun":false,"vsync_timeout":false,"skipped":false},"window":{"events":120,"frames_committed":120,"underrun_count":0,"vsync_timeout_count":0,"skipped_commits":0,"dirty_area_permille":240},"lifetime":{"events":240,"frames_committed":240,"underrun_count":0,"vsync_timeout_count":0,"skipped_commits":0,"dirty_area_permille":250},"vsync_wait_us":{"samples":120,"avg":1150,"p50":1100,"p90":1600,"p99":2200,"max":2600,"lifetime_max":2900},"redraw_us":{"samples":120,"avg":6200,"p50":6000,"p90":7600,"p99":9200,"max":10100,"lifetime_max":10900}}"#,
                            ),
                            ("derived_smooth", "/v1/metrics") => (
                                200,
                                r#"{"device":"disp-b","vision":{"loop_avg_ms":10.5,"loop_p99_ms":14.2}}"#,
                            ),
                            ("derived_smooth", "/v1/logs") => (200, "INFO display commit smooth\n"),
                            ("measured_underrun", "/v1/display/health") => (
                                200,
                                r#"{"label":"disp-bad","verdict":"underrun","target_period_us":16667,"fb_pixels":384000,"window_samples":120,"windows_completed":1,"frames_committed":100,"underrun_count":3,"vsync_timeout_count":2,"skipped_commits":20,"refresh_fps_x10":380,"dirty_area_permille":800,"last":{"vsync_wait_us":6200,"redraw_us":18400,"dirty_area_permille":800,"committed":false,"underrun":true,"vsync_timeout":true,"skipped":true},"window":{"events":120,"frames_committed":100,"underrun_count":3,"vsync_timeout_count":2,"skipped_commits":20,"dirty_area_permille":800},"lifetime":{"events":120,"frames_committed":100,"underrun_count":3,"vsync_timeout_count":2,"skipped_commits":20,"dirty_area_permille":800},"vsync_wait_us":{"samples":120,"avg":3800,"p50":3500,"p90":5400,"p99":6800,"max":7200,"lifetime_max":7200},"redraw_us":{"samples":120,"avg":14200,"p50":13800,"p90":16900,"p99":18400,"max":19100,"lifetime_max":19100}}"#,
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

    // 2. Measured smooth + derived smooth -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_smooth");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_smooth");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-display-health".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-display-health");
    assert_eq!(ok_doc["verdict"], "smooth");
    assert_eq!(ok_doc["report"]["board_count"], 2);
    assert_eq!(ok_doc["report"]["passing_boards"], 2);
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU Display Pipeline Health")
    );

    // 3. Measured underrun board -> exit 1.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_underrun");
    let mut f_out = Vec::new();
    let rc_f = execute(
        &[
            "esp".into(),
            "ui-display-health".into(),
            "--url".into(),
            format!("http://{f_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut f_out,
    )
    .await;
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(rc_f, 1, "{}", String::from_utf8_lossy(&f_out));
    let f_raw = String::from_utf8(f_out).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
    let f_doc: Value = serde_json::from_str(&f_raw).unwrap();
    assert_eq!(f_doc["ok"], false);
    assert_eq!(f_doc["verdict"], "underrun");
    assert_eq!(f_doc["report"]["worst_underrun_count"], 3);
    assert_eq!(f_doc["report"]["worst_vsync_timeout_count"], 2);
    assert_eq!(f_doc["report"]["worst_redraw_p99_us"], 18_400);
}

#[tokio::test]
async fn esp_ui_media_receipt_inspects_measured_derived_degraded_critical_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP fails closed with exit 1.
    let mut pub_out = Vec::new();
    let rc_pub = execute(
        &[
            "esp".into(),
            "ui-media-receipt".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut pub_out,
    )
    .await;
    assert_eq!(rc_pub, 1, "{}", String::from_utf8_lossy(&pub_out));
    let pub_doc: Value = serde_json::from_slice(&pub_out).unwrap();
    assert_eq!(pub_doc["ok"], false);
    assert!(
        pub_doc["error"]
            .as_str()
            .unwrap()
            .contains("refused non-local")
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_nonblocking(false);
                        let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
                        let mut buf = [0u8; 2048];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let first = std::str::from_utf8(&buf[..n])
                            .unwrap_or("")
                            .lines()
                            .next()
                            .unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_nominal", "/v1/media/receipt") => (
                                200,
                                r#"{"label":"media-a","overall":"nominal","worst_stage":"none","active_stage_mask":15,"nominal_count":4,"degraded_count":0,"critical_count":0,"media_score_permille":1000,"worst_total_max_us":14800,"total_crc_errors":0,"total_underruns":0,"stages":{"vision":{"present":true,"verdict":"nominal","detail":14800},"camera":{"present":true,"verdict":"nominal","detail":0},"relay":{"present":true,"verdict":"nominal","detail":0},"display":{"present":true,"verdict":"nominal","detail":9100}}}"#,
                            ),
                            ("derived_nominal", "/v1/metrics") => (
                                200,
                                r#"{"device":"media-b","vision":{"loop_avg_ms":10.5,"loop_max_ms":15.2}}"#,
                            ),
                            ("derived_nominal", "/v1/logs") => (200, "INFO media pipeline clean\n"),
                            ("measured_critical", "/v1/media/receipt") => (
                                200,
                                r#"{"label":"media-bad","overall":"critical","worst_stage":"display","active_stage_mask":15,"nominal_count":2,"degraded_count":1,"critical_count":1,"media_score_permille":450,"worst_total_max_us":24600,"total_crc_errors":2,"total_underruns":3,"stages":{"vision":{"present":true,"verdict":"nominal","detail":16000},"camera":{"present":true,"verdict":"nominal","detail":0},"relay":{"present":true,"verdict":"degraded","detail":35},"display":{"present":true,"verdict":"critical","detail":24600}}}"#,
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

    // 2. Measured nominal + derived nominal -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_nominal");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_nominal");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-media-receipt".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-media-receipt");
    assert_eq!(ok_doc["verdict"], "nominal");
    assert_eq!(ok_doc["report"]["board_count"], 2);
    assert_eq!(ok_doc["report"]["passing_boards"], 2);
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert_eq!(ok_doc["report"]["boards"][0]["active_stage_mask"], 15);
    assert_eq!(ok_doc["report"]["boards"][1]["active_stage_mask"], 15);
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU 4-Stage Media Pipeline Receipt")
    );

    // 3. Measured critical board -> exit 1, strictly zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_critical");
    let mut f_out = Vec::new();
    let rc_f = execute(
        &[
            "esp".into(),
            "ui-media-receipt".into(),
            "--url".into(),
            format!("http://{f_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut f_out,
    )
    .await;
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(rc_f, 1, "{}", String::from_utf8_lossy(&f_out));
    let f_raw = String::from_utf8(f_out).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
    let f_doc: Value = serde_json::from_str(&f_raw).unwrap();
    assert_eq!(f_doc["ok"], false);
    assert_eq!(f_doc["verdict"], "critical");
    assert_eq!(f_doc["report"]["floor_media_score_permille"], 450);
    assert_eq!(f_doc["report"]["worst_total_max_us"], 24_600);
    assert_eq!(f_doc["report"]["total_crc_errors"], 2);
    assert_eq!(f_doc["report"]["total_underruns"], 3);
}

#[tokio::test]
async fn esp_ui_node_executive_inspects_measured_derived_degraded_blocked_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP fails closed with exit 1.
    let mut pub_out = Vec::new();
    let rc_pub = execute(
        &[
            "esp".into(),
            "ui-node-executive".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut pub_out,
    )
    .await;
    assert_eq!(rc_pub, 1, "{}", String::from_utf8_lossy(&pub_out));
    let pub_doc: Value = serde_json::from_slice(&pub_out).unwrap();
    assert_eq!(pub_doc["ok"], false);
    assert!(
        pub_doc["error"]
            .as_str()
            .unwrap()
            .contains("refused non-local")
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_nonblocking(false);
                        let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
                        let mut buf = [0u8; 2048];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let first = std::str::from_utf8(&buf[..n])
                            .unwrap_or("")
                            .lines()
                            .next()
                            .unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_ready", "/v1/node/executive") => (
                                200,
                                r#"{"label":"exec-a","overall":"ready","worst_domain":"none","worst_sub":"none","active_domain_mask":15,"ready_count":4,"degraded_count":0,"blocked_count":0,"executive_score_permille":1000,"worst_latency_us":14800,"total_fault_events":0,"domains":{"vision":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"media":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"runtime":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"platform":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"}}}"#,
                            ),
                            ("derived_ready", "/v1/metrics") => (
                                200,
                                r#"{"device":"exec-b","vision":{"loop_avg_ms":10.2,"loop_max_ms":15.4}}"#,
                            ),
                            ("derived_ready", "/v1/health") => {
                                (200, r#"{"ok":true,"device":"exec-b","uptime_ms":60000}"#)
                            }
                            ("derived_ready", "/v1/logs") => (200, "INFO executive clean\n"),
                            ("measured_blocked", "/v1/node/executive") => (
                                200,
                                r#"{"label":"exec-bad","overall":"blocked","worst_domain":"platform","worst_sub":"memory","active_domain_mask":15,"ready_count":2,"degraded_count":1,"blocked_count":1,"executive_score_permille":450,"worst_latency_us":24600,"total_fault_events":3,"domains":{"vision":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"media":{"present":true,"verdict":"degraded","score_permille":850,"worst_sub":"display"},"runtime":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"platform":{"present":true,"verdict":"blocked","score_permille":400,"worst_sub":"memory"}}}"#,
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

    // 2. Measured ready + derived ready -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_ready");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_ready");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-node-executive".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-node-executive");
    assert_eq!(ok_doc["verdict"], "ready");
    assert_eq!(ok_doc["report"]["board_count"], 2);
    assert_eq!(ok_doc["report"]["passing_boards"], 2);
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert_eq!(ok_doc["report"]["boards"][0]["active_domain_mask"], 15);
    assert_eq!(ok_doc["report"]["boards"][1]["active_domain_mask"], 15);
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU 4-Domain Node Executive Receipt")
    );

    // 3. Measured blocked board -> exit 1, strictly zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_blocked");
    let mut f_out = Vec::new();
    let rc_f = execute(
        &[
            "esp".into(),
            "ui-node-executive".into(),
            "--url".into(),
            format!("http://{f_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut f_out,
    )
    .await;
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(rc_f, 1, "{}", String::from_utf8_lossy(&f_out));
    let f_raw = String::from_utf8(f_out).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
    let f_doc: Value = serde_json::from_str(&f_raw).unwrap();
    assert_eq!(f_doc["ok"], false);
    assert_eq!(f_doc["verdict"], "blocked");
    assert_eq!(f_doc["report"]["worst_domain"], "platform");
    assert_eq!(f_doc["report"]["worst_sub"], "memory");
    assert_eq!(f_doc["report"]["floor_executive_score_permille"], 450);
    assert_eq!(f_doc["report"]["worst_latency_us"], 24_600);
    assert_eq!(f_doc["report"]["total_fault_events"], 3);
}

#[tokio::test]
async fn esp_ui_fleet_executive_inspects_measured_derived_degraded_blocked_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP fails closed with exit 1.
    let mut pub_out = Vec::new();
    let rc_pub = execute(
        &[
            "esp".into(),
            "ui-fleet-executive".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut pub_out,
    )
    .await;
    assert_eq!(rc_pub, 1, "{}", String::from_utf8_lossy(&pub_out));
    let pub_doc: Value = serde_json::from_slice(&pub_out).unwrap();
    assert_eq!(pub_doc["ok"], false);
    assert!(
        pub_doc["error"]
            .as_str()
            .unwrap()
            .contains("refused non-local")
    );

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_nonblocking(false);
                        let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
                        let mut buf = [0u8; 2048];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let first = std::str::from_utf8(&buf[..n])
                            .unwrap_or("")
                            .lines()
                            .next()
                            .unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_ready", "/v1/fleet/executive") => (
                                200,
                                r#"{"label":"fleet-a","verdict":"ready","worst_node_id":"none","now_ms":12000,"stale_timeout_ms":5000,"active_nodes":2,"ready_nodes":2,"degraded_nodes":0,"blocked_nodes":0,"stale_nodes":0,"fleet_score_permille":1000,"worst_latency_us":14800,"total_fault_events":0,"ingested_beacons":16,"rejected_out_of_order":0,"rejected_bad_beacons":0,"rejected_table_full":0,"latency_us":{"samples":16,"avg":11200,"p50":11000,"p90":13500,"p99":14600,"max":14800,"lifetime_max":15000},"nodes":[{"node_id":"node-a","overall":"ready","worst_domain":"none","worst_sub":"none","stale":false,"seq":8,"uptime_ms":12000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":12000,"total_fault_events":0,"rx_count":8},{"node_id":"node-b","overall":"ready","worst_domain":"none","worst_sub":"none","stale":false,"seq":8,"uptime_ms":12000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":14800,"total_fault_events":0,"rx_count":8}]}"#,
                            ),
                            ("derived_ready", "/v1/metrics") => (
                                200,
                                r#"{"device":"node-c","vision":{"frames_total":30,"loop_avg_ms":10.2,"loop_p50_ms":10.0,"loop_p90_ms":13.0,"loop_p99_ms":14.5,"loop_max_ms":15.4}}"#,
                            ),
                            ("derived_ready", "/v1/health") => {
                                (200, r#"{"ok":true,"device":"node-c","uptime_ms":60000}"#)
                            }
                            ("derived_ready", "/v1/logs") => {
                                (200, r#"{"lines":["INFO executive fleet clean"]}"#)
                            }
                            ("measured_degraded", "/v1/fleet/executive") => (
                                200,
                                r#"{"label":"fleet-deg","verdict":"degraded","worst_node_id":"node-s","now_ms":20000,"stale_timeout_ms":5000,"active_nodes":2,"ready_nodes":1,"degraded_nodes":0,"blocked_nodes":0,"stale_nodes":1,"fleet_score_permille":500,"worst_latency_us":14000,"total_fault_events":0,"ingested_beacons":10,"rejected_out_of_order":1,"rejected_bad_beacons":0,"rejected_table_full":0,"latency_us":{"samples":10,"avg":11000,"p50":10800,"p90":13000,"p99":13900,"max":14000,"lifetime_max":14500},"nodes":[{"node_id":"node-a","overall":"ready","worst_domain":"none","worst_sub":"none","stale":false,"seq":8,"uptime_ms":20000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":14000,"total_fault_events":0,"rx_count":8},{"node_id":"node-s","overall":"ready","worst_domain":"none","worst_sub":"none","stale":true,"seq":2,"uptime_ms":8000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":12000,"total_fault_events":0,"rx_count":2}]}"#,
                            ),
                            ("measured_blocked", "/v1/fleet/executive") => (
                                200,
                                r#"{"label":"fleet-bad","verdict":"blocked","worst_node_id":"node-x","now_ms":25000,"stale_timeout_ms":5000,"active_nodes":2,"ready_nodes":1,"degraded_nodes":0,"blocked_nodes":1,"stale_nodes":0,"fleet_score_permille":725,"worst_latency_us":24600,"total_fault_events":5,"ingested_beacons":12,"rejected_out_of_order":0,"rejected_bad_beacons":2,"rejected_table_full":0,"latency_us":{"samples":12,"avg":15500,"p50":14000,"p90":21000,"p99":24000,"max":24600,"lifetime_max":25000},"nodes":[{"node_id":"node-a","overall":"ready","worst_domain":"none","worst_sub":"none","stale":false,"seq":6,"uptime_ms":25000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":13000,"total_fault_events":0,"rx_count":6},{"node_id":"node-x","overall":"blocked","worst_domain":"platform","worst_sub":"power","stale":false,"seq":6,"uptime_ms":25000,"score_permille":450,"active_domain_mask":15,"worst_latency_us":24600,"total_fault_events":5,"rx_count":6}]}"#,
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

    // 2. Measured ready + derived ready -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_ready");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_ready");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-fleet-executive".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-fleet-executive");
    assert_eq!(ok_doc["verdict"], "ready");
    assert_eq!(ok_doc["report"]["board_count"], 2);
    assert_eq!(ok_doc["report"]["passing_boards"], 2);
    assert_eq!(ok_doc["report"]["total_active_nodes"], 3);
    assert_eq!(ok_doc["report"]["total_ready_nodes"], 3);
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU Fleet Executive Rollup")
    );

    // 3. Measured degraded (stale node) -> exit 1, strictly zero min.
    let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
    let mut deg_out = Vec::new();
    let rc_deg = execute(
        &[
            "esp".into(),
            "ui-fleet-executive".into(),
            "--url".into(),
            format!("http://{deg_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut deg_out,
    )
    .await;
    deg_stop.store(true, Ordering::Relaxed);
    deg_srv.join().unwrap();
    assert_eq!(rc_deg, 1, "{}", String::from_utf8_lossy(&deg_out));
    let deg_raw = String::from_utf8(deg_out).unwrap();
    assert!(!deg_raw.contains("\"min") && !deg_raw.contains("_min"));
    let deg_doc: Value = serde_json::from_str(&deg_raw).unwrap();
    assert_eq!(deg_doc["ok"], false);
    assert_eq!(deg_doc["verdict"], "degraded");
    assert_eq!(deg_doc["report"]["worst_node_id"], "node-s");
    assert_eq!(deg_doc["report"]["total_stale_nodes"], 1);

    // 4. Measured blocked board -> exit 1, strictly zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_blocked");
    let mut f_out = Vec::new();
    let rc_f = execute(
        &[
            "esp".into(),
            "ui-fleet-executive".into(),
            "--url".into(),
            format!("http://{f_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut f_out,
    )
    .await;
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(rc_f, 1, "{}", String::from_utf8_lossy(&f_out));
    let f_raw = String::from_utf8(f_out).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
    let f_doc: Value = serde_json::from_str(&f_raw).unwrap();
    assert_eq!(f_doc["ok"], false);
    assert_eq!(f_doc["verdict"], "blocked");
    assert_eq!(f_doc["report"]["worst_node_id"], "node-x");
    assert_eq!(f_doc["report"]["floor_fleet_score_permille"], 725);
    assert_eq!(f_doc["report"]["worst_latency_us"], 24_600);
    assert_eq!(f_doc["report"]["total_fault_events"], 5);
}

#[tokio::test]
async fn esp_ui_ops_health_inspects_measured_derived_degraded_critical_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP must be rejected fail-closed.
    let mut pub_out = Vec::new();
    let rc_pub = execute(
        &[
            "esp".into(),
            "ui-ops-health".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut pub_out,
    )
    .await;
    assert_ne!(rc_pub, 0);
    let pub_doc: Value = serde_json::from_slice(&pub_out).unwrap();
    assert_eq!(pub_doc["ok"], false);

    let spawn_mock = |mode: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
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
                            ("measured_ready", "/v1/ops/health") => (
                                200,
                                r#"{"overall":"ready","worst_monitor":"none","active_monitor_mask":15,"ready_count":4,"degraded_count":0,"critical_count":0,"ops_score_permille":1000,"max_throttle_level":0,"total_brownouts":0,"total_net_conflicts":0,"monitors":[{"name":"calib","present":true,"verdict":"ready","detail":42},{"name":"timesync","present":true,"verdict":"ready","detail":18},{"name":"netstack","present":true,"verdict":"ready","detail":0},{"name":"pwrtherm","present":true,"verdict":"ready","detail":0}]}"#,
                            ),
                            ("derived_ready", "/v1/ops/health") => {
                                (404, r#"{"error":"not_found"}"#)
                            }
                            ("derived_ready", "/v1/metrics") => (
                                200,
                                r#"{"fps":45.0,"temp_c":46.0,"clock_sync":{"lock_state":"locked","residual_us":{"max_us":80}},"netstack":{"conflicts":0},"calib":{"reprojection_rms_mpx":120,"converged":true}}"#,
                            ),
                            ("derived_ready", "/v1/health") => (200, r#"{"status":"ok"}"#),
                            ("derived_ready", "/v1/logs") => (200, r#"{"lines":[]}"#),
                            ("measured_degraded", "/v1/ops/health") => (
                                200,
                                r#"{"overall":"degraded","worst_monitor":"netstack","active_monitor_mask":15,"ready_count":3,"degraded_count":1,"critical_count":0,"ops_score_permille":800,"max_throttle_level":0,"total_brownouts":0,"total_net_conflicts":2,"monitors":[{"name":"calib","present":true,"verdict":"ready","detail":42},{"name":"timesync","present":true,"verdict":"ready","detail":18},{"name":"netstack","present":true,"verdict":"degraded","detail":2},{"name":"pwrtherm","present":true,"verdict":"ready","detail":0}]}"#,
                            ),
                            ("measured_critical", "/v1/ops/health") => (
                                200,
                                r#"{"overall":"critical","worst_monitor":"pwrtherm","active_monitor_mask":15,"ready_count":3,"degraded_count":0,"critical_count":1,"ops_score_permille":550,"max_throttle_level":3,"total_brownouts":2,"total_net_conflicts":0,"monitors":[{"name":"calib","present":true,"verdict":"ready","detail":42},{"name":"timesync","present":true,"verdict":"ready","detail":18},{"name":"netstack","present":true,"verdict":"ready","detail":0},{"name":"pwrtherm","present":true,"verdict":"critical","detail":3}]}"#,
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

    // 2. Measured ready + derived ready -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_ready");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_ready");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-ops-health".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-ops-health");
    assert_eq!(ok_doc["verdict"], "ready");
    assert_eq!(ok_doc["report"]["board_count"], 2);
    assert_eq!(ok_doc["report"]["passing_boards"], 2);
    assert_eq!(ok_doc["report"]["total_active_monitors"], 8);
    assert_eq!(ok_doc["report"]["total_ready_monitors"], 8);
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU 4-Monitor Operations Health")
    );

    // 3. Measured degraded -> exit 1, strictly zero min.
    let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
    let mut deg_out = Vec::new();
    let rc_deg = execute(
        &[
            "esp".into(),
            "ui-ops-health".into(),
            "--url".into(),
            format!("http://{deg_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut deg_out,
    )
    .await;
    deg_stop.store(true, Ordering::Relaxed);
    deg_srv.join().unwrap();
    assert_eq!(rc_deg, 1, "{}", String::from_utf8_lossy(&deg_out));
    let deg_raw = String::from_utf8(deg_out).unwrap();
    assert!(!deg_raw.contains("\"min") && !deg_raw.contains("_min"));
    let deg_doc: Value = serde_json::from_str(&deg_raw).unwrap();
    assert_eq!(deg_doc["ok"], false);
    assert_eq!(deg_doc["verdict"], "degraded");
    assert_eq!(deg_doc["report"]["worst_monitor"], "netstack");
    assert_eq!(deg_doc["report"]["total_net_conflicts"], 2);

    // 4. Measured critical -> exit 1, strictly zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_critical");
    let mut f_out = Vec::new();
    let rc_f = execute(
        &[
            "esp".into(),
            "ui-ops-health".into(),
            "--url".into(),
            format!("http://{f_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut f_out,
    )
    .await;
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(rc_f, 1, "{}", String::from_utf8_lossy(&f_out));
    let f_raw = String::from_utf8(f_out).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
    let f_doc: Value = serde_json::from_str(&f_raw).unwrap();
    assert_eq!(f_doc["ok"], false);
    assert_eq!(f_doc["verdict"], "critical");
    assert_eq!(f_doc["report"]["worst_monitor"], "pwrtherm");
    assert_eq!(f_doc["report"]["floor_ops_score_permille"], 550);
    assert_eq!(f_doc["report"]["worst_throttle_level"], 3);
    assert_eq!(f_doc["report"]["total_brownouts"], 2);
}

#[tokio::test]
async fn esp_ui_reliability_inspects_measured_derived_degraded_faulted_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP must be rejected fail-closed.
    let mut pub_out = Vec::new();
    let rc_pub = execute(
        &[
            "esp".into(),
            "ui-reliability".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut pub_out,
    )
    .await;
    assert_ne!(rc_pub, 0);
    let pub_raw = String::from_utf8(pub_out).unwrap();
    assert!(
        pub_raw.contains("non-local") || pub_raw.contains("public") || pub_raw.contains("local"),
        "unexpected error: {pub_raw}"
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

    // 2. Measured healthy + derived healthy -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_healthy");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_healthy");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-reliability".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-reliability");
    assert_eq!(ok_doc["verdict"], "healthy");
    assert_eq!(ok_doc["report"]["board_count"], 2);
    assert_eq!(ok_doc["report"]["passing_boards"], 2);
    assert_eq!(ok_doc["report"]["total_active_monitors"], 6);
    assert_eq!(ok_doc["report"]["total_healthy_monitors"], 6);
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU 3-Monitor Persistence & Reliability Health")
    );

    // 3. Measured degraded -> exit 1, strictly zero min.
    let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
    let mut deg_out = Vec::new();
    let rc_deg = execute(
        &[
            "esp".into(),
            "ui-reliability".into(),
            "--url".into(),
            format!("http://{deg_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut deg_out,
    )
    .await;
    deg_stop.store(true, Ordering::Relaxed);
    deg_srv.join().unwrap();
    assert_eq!(rc_deg, 1, "{}", String::from_utf8_lossy(&deg_out));
    let deg_raw = String::from_utf8(deg_out).unwrap();
    assert!(!deg_raw.contains("\"min") && !deg_raw.contains("_min"));
    let deg_doc: Value = serde_json::from_str(&deg_raw).unwrap();
    assert_eq!(deg_doc["ok"], false);
    assert_eq!(deg_doc["verdict"], "degraded");
    assert_eq!(deg_doc["report"]["worst_monitor"], "storage");
    assert_eq!(deg_doc["report"]["worst_wear_permille"], 860);

    // 4. Measured faulted -> exit 1, strictly zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_faulted");
    let mut f_out = Vec::new();
    let rc_f = execute(
        &[
            "esp".into(),
            "ui-reliability".into(),
            "--url".into(),
            format!("http://{f_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut f_out,
    )
    .await;
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(rc_f, 1, "{}", String::from_utf8_lossy(&f_out));
    let f_raw = String::from_utf8(f_out).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
    let f_doc: Value = serde_json::from_str(&f_raw).unwrap();
    assert_eq!(f_doc["ok"], false);
    assert_eq!(f_doc["verdict"], "faulted");
    assert_eq!(f_doc["report"]["worst_monitor"], "watchdog");
    assert_eq!(f_doc["report"]["floor_reliability_score_permille"], 550);
    assert_eq!(f_doc["report"]["total_rollbacks"], 1);
    assert_eq!(f_doc["report"]["total_unexpected_resets"], 2);
}

#[tokio::test]
async fn esp_ui_peripherals_health_inspects_measured_derived_degraded_faulted_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP must be rejected fail-closed.
    let mut pub_out = Vec::new();
    let rc_pub = execute(
        &[
            "esp".into(),
            "ui-peripherals-health".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut pub_out,
    )
    .await;
    assert_ne!(rc_pub, 0);
    let pub_raw = String::from_utf8(pub_out).unwrap();
    assert!(
        pub_raw.contains("non-local") || pub_raw.contains("public") || pub_raw.contains("local"),
        "unexpected error: {pub_raw}"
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
                                r#"{"overall":"nominal","worst_monitor":"none","active_monitor_mask":7,"nominal_count":3,"degraded_count":0,"faulted_count":0,"peripherals_score_permille":1000,"motion_blur_risk_permille":85,"total_i2c_errors":0,"worst_touch_p99_us":4200,"monitors":[{"name":"imu","present":true,"verdict":"nominal","detail":85},{"name":"touch","present":true,"verdict":"nominal","detail":4200},{"name":"i2c","present":true,"verdict":"nominal","detail":0}]}"#,
                            ),
                            ("derived_nominal", "/v1/peripherals/health") => {
                                (404, r#"{"error":"not_found"}"#)
                            }
                            ("derived_nominal", "/v1/metrics") => (
                                200,
                                r#"{"fps":45.0,"frames_ok":300,"frames_err":0,"loop_p99_ms":16.5,"loop_max_ms":18.0,"heap_free_bytes":220000,"uptime_s":120}"#,
                            ),
                            ("derived_nominal", "/v1/health") => {
                                (200, r#"{"status":"ok","uptime_s":120}"#)
                            }
                            ("derived_nominal", "/v1/logs") => (
                                200,
                                r#"{"lines":["I imu: steady","I touch: responsive","I i2c: clean"]}"#,
                            ),
                            ("measured_degraded", "/v1/peripherals/health") => (
                                200,
                                r#"{"overall":"degraded","worst_monitor":"imu","active_monitor_mask":7,"nominal_count":2,"degraded_count":1,"faulted_count":0,"peripherals_score_permille":800,"motion_blur_risk_permille":340,"total_i2c_errors":0,"worst_touch_p99_us":5100,"monitors":[{"name":"imu","present":true,"verdict":"degraded","detail":340},{"name":"touch","present":true,"verdict":"nominal","detail":5100},{"name":"i2c","present":true,"verdict":"nominal","detail":0}]}"#,
                            ),
                            ("measured_faulted", "/v1/peripherals/health") => (
                                200,
                                r#"{"overall":"faulted","worst_monitor":"i2c","active_monitor_mask":7,"nominal_count":2,"degraded_count":0,"faulted_count":1,"peripherals_score_permille":550,"motion_blur_risk_permille":90,"total_i2c_errors":4,"worst_touch_p99_us":6100,"monitors":[{"name":"imu","present":true,"verdict":"nominal","detail":90},{"name":"touch","present":true,"verdict":"nominal","detail":6100},{"name":"i2c","present":true,"verdict":"faulted","detail":400}]}"#,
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

    // 2. Measured nominal + derived nominal -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_nominal");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_nominal");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-peripherals-health".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-peripherals-health");
    assert_eq!(ok_doc["verdict"], "nominal");
    assert_eq!(ok_doc["report"]["board_count"], 2);
    assert_eq!(ok_doc["report"]["passing_boards"], 2);
    assert_eq!(ok_doc["report"]["total_active_monitors"], 6);
    assert_eq!(ok_doc["report"]["total_nominal_monitors"], 6);
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU 3-Monitor Peripherals Health")
    );

    // 3. Measured degraded -> exit 1, strictly zero min.
    let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
    let mut deg_out = Vec::new();
    let rc_deg = execute(
        &[
            "esp".into(),
            "ui-peripherals-health".into(),
            "--url".into(),
            format!("http://{deg_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut deg_out,
    )
    .await;
    deg_stop.store(true, Ordering::Relaxed);
    deg_srv.join().unwrap();
    assert_eq!(rc_deg, 1, "{}", String::from_utf8_lossy(&deg_out));
    let deg_raw = String::from_utf8(deg_out).unwrap();
    assert!(!deg_raw.contains("\"min") && !deg_raw.contains("_min"));
    let deg_doc: Value = serde_json::from_str(&deg_raw).unwrap();
    assert_eq!(deg_doc["ok"], false);
    assert_eq!(deg_doc["verdict"], "degraded");
    assert_eq!(deg_doc["report"]["worst_monitor"], "imu");
    assert_eq!(deg_doc["report"]["worst_motion_blur_risk_permille"], 340);

    // 4. Measured faulted -> exit 1, strictly zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_faulted");
    let mut f_out = Vec::new();
    let rc_f = execute(
        &[
            "esp".into(),
            "ui-peripherals-health".into(),
            "--url".into(),
            format!("http://{f_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut f_out,
    )
    .await;
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(rc_f, 1, "{}", String::from_utf8_lossy(&f_out));
    let f_raw = String::from_utf8(f_out).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
    let f_doc: Value = serde_json::from_str(&f_raw).unwrap();
    assert_eq!(f_doc["ok"], false);
    assert_eq!(f_doc["verdict"], "faulted");
    assert_eq!(f_doc["report"]["worst_monitor"], "i2c");
    assert_eq!(f_doc["report"]["floor_peripherals_score_permille"], 550);
    assert_eq!(f_doc["report"]["total_i2c_errors"], 4);
    assert_eq!(f_doc["report"]["worst_touch_p99_us"], 6100);
}

#[tokio::test]
async fn esp_ui_full_node_health_inspects_measured_derived_degraded_faulted_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP must be rejected fail-closed.
    let mut pub_out = Vec::new();
    let rc_pub = execute(
        &[
            "esp".into(),
            "ui-full-node-health".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut pub_out,
    )
    .await;
    assert_ne!(rc_pub, 0);
    let pub_raw = String::from_utf8(pub_out).unwrap();
    assert!(
        pub_raw.contains("non-local") || pub_raw.contains("public") || pub_raw.contains("local"),
        "unexpected error: {pub_raw}"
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

    // 2. Measured nominal + derived nominal -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_nominal");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_nominal");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-full-node-health".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-full-node-health");
    assert_eq!(ok_doc["verdict"], "nominal");
    assert_eq!(ok_doc["report"]["board_count"], 2);
    assert_eq!(ok_doc["report"]["passing_boards"], 2);
    assert_eq!(ok_doc["report"]["total_active_domains"], 14);
    assert_eq!(ok_doc["report"]["total_nominal_domains"], 14);
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU 7-Domain Full-Node Health")
    );

    // 3. Measured degraded -> exit 1, strictly zero min.
    let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
    let mut deg_out = Vec::new();
    let rc_deg = execute(
        &[
            "esp".into(),
            "ui-full-node-health".into(),
            "--url".into(),
            format!("http://{deg_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut deg_out,
    )
    .await;
    deg_stop.store(true, Ordering::Relaxed);
    deg_srv.join().unwrap();
    assert_eq!(rc_deg, 1, "{}", String::from_utf8_lossy(&deg_out));
    let deg_raw = String::from_utf8(deg_out).unwrap();
    assert!(!deg_raw.contains("\"min") && !deg_raw.contains("_min"));
    let deg_doc: Value = serde_json::from_str(&deg_raw).unwrap();
    assert_eq!(deg_doc["ok"], false);
    assert_eq!(deg_doc["verdict"], "degraded");
    assert_eq!(deg_doc["report"]["worst_domain"], "ops");
    assert_eq!(deg_doc["report"]["floor_full_score_permille"], 760);

    // 4. Measured faulted -> exit 1, strictly zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_faulted");
    let mut f_out = Vec::new();
    let rc_f = execute(
        &[
            "esp".into(),
            "ui-full-node-health".into(),
            "--url".into(),
            format!("http://{f_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut f_out,
    )
    .await;
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(rc_f, 1, "{}", String::from_utf8_lossy(&f_out));
    let f_raw = String::from_utf8(f_out).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
    let f_doc: Value = serde_json::from_str(&f_raw).unwrap();
    assert_eq!(f_doc["ok"], false);
    assert_eq!(f_doc["verdict"], "faulted");
    assert_eq!(f_doc["report"]["worst_domain"], "platform");
    assert_eq!(f_doc["report"]["floor_full_score_permille"], 650);
    assert_eq!(f_doc["report"]["floor_domain_score_permille"], 520);
    assert_eq!(f_doc["report"]["total_faults"], 3);
}

#[tokio::test]
async fn esp_ui_full_fleet_health_inspects_measured_derived_degraded_faulted_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP must be rejected fail-closed.
    let mut pub_out = Vec::new();
    let rc_pub = execute(
        &[
            "esp".into(),
            "ui-full-fleet-health".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut pub_out,
    )
    .await;
    assert_ne!(rc_pub, 0);
    let pub_raw = String::from_utf8(pub_out).unwrap();
    assert!(
        pub_raw.contains("non-local") || pub_raw.contains("public") || pub_raw.contains("local"),
        "unexpected error: {pub_raw}"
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

    // 2. Measured nominal + derived nominal -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_nominal");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_nominal");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-full-fleet-health".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-full-fleet-health");
    assert_eq!(ok_doc["verdict"], "nominal");
    assert_eq!(ok_doc["report"]["board_count"], 2);
    assert_eq!(ok_doc["report"]["passing_boards"], 2);
    assert_eq!(ok_doc["report"]["total_nodes"], 4);
    assert_eq!(ok_doc["report"]["total_nominal_nodes"], 4);
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU 7-Domain Full-Fleet Health")
    );

    // 3. Measured degraded -> exit 1, strictly zero min.
    let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
    let mut deg_out = Vec::new();
    let rc_deg = execute(
        &[
            "esp".into(),
            "ui-full-fleet-health".into(),
            "--url".into(),
            format!("http://{deg_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut deg_out,
    )
    .await;
    deg_stop.store(true, Ordering::Relaxed);
    deg_srv.join().unwrap();
    assert_eq!(rc_deg, 1, "{}", String::from_utf8_lossy(&deg_out));
    let deg_raw = String::from_utf8(deg_out).unwrap();
    assert!(!deg_raw.contains("\"min") && !deg_raw.contains("_min"));
    let deg_doc: Value = serde_json::from_str(&deg_raw).unwrap();
    assert_eq!(deg_doc["ok"], false);
    assert_eq!(deg_doc["verdict"], "degraded");
    assert_eq!(deg_doc["report"]["worst_node_id"], "cam_02");
    assert_eq!(deg_doc["report"]["worst_domain"], "ops");
    assert_eq!(deg_doc["report"]["floor_fleet_full_score_permille"], 880);

    // 4. Measured faulted -> exit 1, strictly zero min.
    let (f_addr, f_stop, f_srv) = spawn_mock("measured_faulted");
    let mut f_out = Vec::new();
    let rc_f = execute(
        &[
            "esp".into(),
            "ui-full-fleet-health".into(),
            "--url".into(),
            format!("http://{f_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut f_out,
    )
    .await;
    f_stop.store(true, Ordering::Relaxed);
    f_srv.join().unwrap();
    assert_eq!(rc_f, 1, "{}", String::from_utf8_lossy(&f_out));
    let f_raw = String::from_utf8(f_out).unwrap();
    assert!(!f_raw.contains("\"min") && !f_raw.contains("_min"));
    let f_doc: Value = serde_json::from_str(&f_raw).unwrap();
    assert_eq!(f_doc["ok"], false);
    assert_eq!(f_doc["verdict"], "faulted");
    assert_eq!(f_doc["report"]["worst_node_id"], "cam_03");
    assert_eq!(f_doc["report"]["worst_domain"], "platform");
    assert_eq!(f_doc["report"]["floor_fleet_full_score_permille"], 650);
    assert_eq!(f_doc["report"]["total_fleet_faults"], 3);
}

#[tokio::test]
async fn esp_ui_vision_pacing_inspects_measured_derived_tight_slipping_and_rejects_public() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP must be rejected fail-closed.
    let mut pub_out = Vec::new();
    let rc_pub = execute(
        &[
            "esp".into(),
            "ui-vision-pacing".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut pub_out,
    )
    .await;
    assert_ne!(rc_pub, 0);
    let pub_raw = String::from_utf8(pub_out).unwrap();
    assert!(
        pub_raw.contains("non-local") || pub_raw.contains("public") || pub_raw.contains("local"),
        "unexpected error: {pub_raw}"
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

    // 2. Measured locked + derived locked -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_locked");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_locked");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-vision-pacing".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-vision-pacing");
    assert_eq!(ok_doc["verdict"], "locked");
    assert_eq!(ok_doc["report"]["board_count"], 2);
    assert_eq!(ok_doc["report"]["passing_boards"], 2);
    assert_eq!(ok_doc["report"]["worst_action"], "hold");
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU Vision Pacing Receipt")
    );

    // 3. Measured headroom_tight -> exit 1, strictly zero min.
    let (t_addr, t_stop, t_srv) = spawn_mock("measured_tight");
    let mut t_out = Vec::new();
    let rc_t = execute(
        &[
            "esp".into(),
            "ui-vision-pacing".into(),
            "--url".into(),
            format!("http://{t_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut t_out,
    )
    .await;
    t_stop.store(true, Ordering::Relaxed);
    t_srv.join().unwrap();
    assert_eq!(rc_t, 1, "{}", String::from_utf8_lossy(&t_out));
    let t_raw = String::from_utf8(t_out).unwrap();
    assert!(!t_raw.contains("\"min") && !t_raw.contains("_min"));
    let t_doc: Value = serde_json::from_str(&t_raw).unwrap();
    assert_eq!(t_doc["ok"], false);
    assert_eq!(t_doc["verdict"], "headroom_tight");
    assert_eq!(t_doc["report"]["floor_headroom_us"], 1333);

    // 4. Measured slipping + back_off -> exit 1, strictly zero min.
    let (s_addr, s_stop, s_srv) = spawn_mock("measured_slipping");
    let mut s_out = Vec::new();
    let rc_s = execute(
        &[
            "esp".into(),
            "ui-vision-pacing".into(),
            "--url".into(),
            format!("http://{s_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut s_out,
    )
    .await;
    s_stop.store(true, Ordering::Relaxed);
    s_srv.join().unwrap();
    assert_eq!(rc_s, 1, "{}", String::from_utf8_lossy(&s_out));
    let s_raw = String::from_utf8(s_out).unwrap();
    assert!(!s_raw.contains("\"min") && !s_raw.contains("_min"));
    let s_doc: Value = serde_json::from_str(&s_raw).unwrap();
    assert_eq!(s_doc["ok"], false);
    assert_eq!(s_doc["verdict"], "slipping");
    assert_eq!(s_doc["report"]["worst_action"], "back_off");
    assert_eq!(s_doc["report"]["floor_headroom_us"], -4667);
    assert_eq!(s_doc["report"]["total_spike_frames"], 4);
}

#[tokio::test]
async fn esp_ui_compute_efficiency_inspects_measured_derived_bottlenecked_saturated_and_rejects_public()
 {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let env = Env::new(None);

    // 1. Public IP must be rejected fail-closed.
    let mut pub_out = Vec::new();
    let rc_pub = execute(
        &[
            "esp".into(),
            "ui-compute-efficiency".into(),
            "--url".into(),
            "http://8.8.8.8/".into(),
            "--json".into(),
        ],
        &env,
        &mut pub_out,
    )
    .await;
    assert_ne!(rc_pub, 0);
    let pub_raw = String::from_utf8(pub_out).unwrap();
    assert!(
        pub_raw.contains("non-local") || pub_raw.contains("public") || pub_raw.contains("local"),
        "unexpected error: {pub_raw}"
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

    // 2. Measured optimal + derived optimal -> exit 0, strictly zero min.
    let (m_addr, m_stop, m_srv) = spawn_mock("measured_optimal");
    let (d_addr, d_stop, d_srv) = spawn_mock("derived_optimal");
    let mut ok_out = Vec::new();
    let rc_ok = execute(
        &[
            "esp".into(),
            "ui-compute-efficiency".into(),
            "--url".into(),
            format!("http://{m_addr}/"),
            "--url".into(),
            format!("http://{d_addr}/"),
            "--markdown".into(),
            "--json".into(),
        ],
        &env,
        &mut ok_out,
    )
    .await;
    m_stop.store(true, Ordering::Relaxed);
    d_stop.store(true, Ordering::Relaxed);
    m_srv.join().unwrap();
    d_srv.join().unwrap();

    assert_eq!(rc_ok, 0, "{}", String::from_utf8_lossy(&ok_out));
    let ok_raw = String::from_utf8(ok_out).unwrap();
    assert!(!ok_raw.contains("\"min") && !ok_raw.contains("_min"));
    let ok_doc: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_doc["ok"], true);
    assert_eq!(ok_doc["action"], "ui-compute-efficiency");
    assert_eq!(ok_doc["verdict"], "optimal");
    assert_eq!(ok_doc["report"]["board_count"], 2);
    assert_eq!(ok_doc["report"]["passing_boards"], 2);
    assert_eq!(ok_doc["report"]["floor_score_permille"], 1000);
    assert_eq!(ok_doc["report"]["floor_bus_mode"], "quad");
    assert_eq!(ok_doc["report"]["floor_flash_mhz"], 80);
    assert_eq!(ok_doc["report"]["primary_bottleneck_tag"], "none");
    assert_eq!(ok_doc["report"]["boards"][0]["source"], "measured");
    assert_eq!(ok_doc["report"]["boards"][1]["source"], "derived");
    assert!(
        ok_doc["markdown"]
            .as_str()
            .unwrap()
            .contains("MCU Compute Efficiency")
    );

    // 3. Measured bottlenecked (dual @ 40 MHz / xip_bus) -> exit 1, strictly zero min.
    let (b_addr, b_stop, b_srv) = spawn_mock("measured_bottlenecked");
    let mut b_out = Vec::new();
    let rc_b = execute(
        &[
            "esp".into(),
            "ui-compute-efficiency".into(),
            "--url".into(),
            format!("http://{b_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut b_out,
    )
    .await;
    b_stop.store(true, Ordering::Relaxed);
    b_srv.join().unwrap();
    assert_eq!(rc_b, 1, "{}", String::from_utf8_lossy(&b_out));
    let b_raw = String::from_utf8(b_out).unwrap();
    assert!(!b_raw.contains("\"min") && !b_raw.contains("_min"));
    let b_doc: Value = serde_json::from_str(&b_raw).unwrap();
    assert_eq!(b_doc["ok"], false);
    assert_eq!(b_doc["verdict"], "bottlenecked");
    assert_eq!(b_doc["report"]["floor_bus_mode"], "dual");
    assert_eq!(b_doc["report"]["floor_flash_mhz"], 40);
    assert_eq!(b_doc["report"]["primary_bottleneck_tag"], "xip_bus");

    // 4. Measured saturated (core_sat) -> exit 1, strictly zero min.
    let (s_addr, s_stop, s_srv) = spawn_mock("measured_saturated");
    let mut s_out = Vec::new();
    let rc_s = execute(
        &[
            "esp".into(),
            "ui-compute-efficiency".into(),
            "--url".into(),
            format!("http://{s_addr}/"),
            "--json".into(),
        ],
        &env,
        &mut s_out,
    )
    .await;
    s_stop.store(true, Ordering::Relaxed);
    s_srv.join().unwrap();
    assert_eq!(rc_s, 1, "{}", String::from_utf8_lossy(&s_out));
    let s_raw = String::from_utf8(s_out).unwrap();
    assert!(!s_raw.contains("\"min") && !s_raw.contains("_min"));
    let s_doc: Value = serde_json::from_str(&s_raw).unwrap();
    assert_eq!(s_doc["ok"], false);
    assert_eq!(s_doc["verdict"], "saturated");
    assert_eq!(s_doc["report"]["primary_bottleneck_tag"], "core_sat");
    assert_eq!(s_doc["report"]["worst_core_util_p99_permille"], 950);
    assert_eq!(s_doc["report"]["worst_barrier_wait_p99_us"], 1450);
}
