//! `atlas mcu flash` (`atlas esp flash`, its earlier name, still answers): write a Gaia MCU `.image` to a chip on
//! this computer's USB, headless, through the same `flash_bin` the app's `esp.flash_bin` call runs (so the board's
//! nvs settings are kept the same way, or erased with the reason said).
//!
//! The image is checked against the manifest beside it before any port is touched; the port is resolved through
//! the same allowlist the app uses (Espressif's vendor id, plus exact `--allow-usb vid:pid:serial` entries); a port
//! a live Atlas gateway is serving is refused in words (Orion holds a served port exclusively, and only the process
//! that owns the gateway can let it go). A `gateway.json` whose owner is gone is no gateway.

use std::io::Write;
use std::path::{Path, PathBuf};

use atlas_espressif::{
    AllowUsbEntry, EspflashRunner, FlashOptions, FlashOutcome, PortSelector, PortSource,
    ResetAfter, ResetBefore, SerialPortInfo, UsbFilter, firmware_beside, flash_bin, select_port,
};
use atlas_usb_gateway::discovery::DiscoveryRecord;
use serde_json::json;

/// `atlas mcu flash`'s usage, also in the CLI's own usage text. No chip or vendor names in what a customer reads.
pub const USAGE: &str = "usage: atlas mcu flash --image <helios-mcu-*.image> [--port <path | by-id | usb serial>] [--chip <chip>] [--baud <n>] [--allow-usb <vid:pid:serial>]... [--json]";

/// What `atlas mcu flash` was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlashArgs {
    pub image: PathBuf,
    /// A tty path, a `/dev/serial/by-id/…` link, or the chip's USB serial (its MAC on native USB); none: the one
    /// allowed port there is.
    pub port: Option<String>,
    /// The chip, when the image has no manifest beside it; with one it must agree.
    pub chip: Option<String>,
    pub baud: Option<u32>,
    pub allow_usb: Vec<String>,
    pub json: bool,
}

/// Parses the arguments after `atlas mcu` (or `atlas esp`).
///
/// # Errors
/// Words for the person: what was missing or not understood, with the usage.
pub fn parse(args: &[String]) -> Result<FlashArgs, String> {
    let mut it = args.iter();
    match it.next().map(String::as_str) {
        Some("flash") => {}
        Some(other) => return Err(format!("atlas mcu has no {other:?} command\n{USAGE}")),
        None => return Err(USAGE.to_owned()),
    }
    let (mut image, mut port, mut chip, mut baud, mut allow_usb, mut json) =
        (None, None, None, None, Vec::new(), false);
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{arg} needs a value\n{USAGE}"))
        };
        match arg.as_str() {
            "--image" => image = Some(PathBuf::from(value()?)),
            "--port" => port = Some(value()?),
            "--chip" => chip = Some(value()?),
            "--baud" => {
                let raw = value()?;
                baud = Some(
                    raw.parse::<u32>()
                        .map_err(|_| format!("--baud {raw:?} is not a number\n{USAGE}"))?,
                );
            }
            "--allow-usb" => allow_usb.push(value()?),
            "--json" => json = true,
            other => {
                return Err(format!(
                    "atlas mcu flash: unknown option {other:?}\n{USAGE}"
                ));
            }
        }
    }
    let image = image.ok_or_else(|| format!("atlas mcu flash needs --image\n{USAGE}"))?;
    Ok(FlashArgs {
        image,
        port,
        chip,
        baud,
        allow_usb,
        json,
    })
}

/// The selector `--port` names: a path (a `/dev/serial/by-id` link resolved to its tty, so it matches the tty the
/// allowlist lists), else a USB serial; none: the one allowed port.
fn selector(port: Option<&str>) -> PortSelector {
    match port.map(str::trim).filter(|p| !p.is_empty()) {
        None => PortSelector::Auto,
        Some(p) if p.starts_with('/') => {
            let path = Path::new(p);
            PortSelector::Path(std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()))
        }
        Some(serial) => PortSelector::Serial(serial.to_owned()),
    }
}

/// The live gateway serving `port`, said in words; `None` when no live gateway serves it.
fn served_by(port: &SerialPortInfo, gateway: Option<&DiscoveryRecord>) -> Option<String> {
    let record = gateway?;
    let path = port.path.display().to_string();
    record
        .ports
        .iter()
        .find(|p| p.path == path && p.state == "serving")
        .map(|p| {
            format!(
                "{path} is served by {}'s Orion gateway (pid {}, {}){}: Orion holds a served port for itself, and only \
                 that program can let it go. Flash it from that program, or close it first.",
                record.owner,
                record.pid,
                record.url,
                p.device
                    .as_deref()
                    .map(|d| format!(" as {d}"))
                    .unwrap_or_default()
            )
        })
}

/// Runs `atlas mcu flash`, reading ports from `ports` and running espflash through `runner`; `gateway` is the live
/// gateway record (`None` when there is none or its owner is gone). Prints the outcome (or the refusal) to `out`;
/// answers the exit code.
pub fn run(
    args: &FlashArgs,
    ports: &dyn PortSource,
    runner: &dyn EspflashRunner,
    gateway: Option<&DiscoveryRecord>,
    out: &mut dyn Write,
) -> i32 {
    match flash(args, ports, runner, gateway) {
        Ok((port, outcome, checked_sha)) => {
            let settings = outcome.settings.clone();
            if args.json {
                let _ = writeln!(
                    out,
                    "{}",
                    json!({
                        "ok": true,
                        "port": port.path,
                        "usb_serial": port.serial,
                        "chip": outcome.chip,
                        "image": outcome.image,
                        "sha256": checked_sha,
                        "offset": outcome.offset_hex,
                        "settings": settings,
                        "outcome": outcome,
                    })
                );
            } else {
                let _ = writeln!(
                    out,
                    "flashed {} ({}) to {} at {}",
                    outcome.image.display(),
                    outcome.chip,
                    port.path.display(),
                    outcome.offset_hex
                );
                let _ = writeln!(
                    out,
                    "{}",
                    settings
                        .as_deref()
                        .unwrap_or("settings: the image has no nvs partition, written whole")
                );
            }
            0
        }
        Err(why) => {
            if args.json {
                let _ = writeln!(out, "{}", json!({ "ok": false, "error": why }));
            } else {
                let _ = writeln!(out, "atlas mcu flash: {why}");
            }
            1
        }
    }
}

fn flash(
    args: &FlashArgs,
    ports: &dyn PortSource,
    runner: &dyn EspflashRunner,
    gateway: Option<&DiscoveryRecord>,
) -> Result<(SerialPortInfo, FlashOutcome, Option<String>), String> {
    if !args.image.is_file() {
        return Err(format!("{} is not a file", args.image.display()));
    }
    // The image against the manifest beside it, before any port is touched.
    let checked = firmware_beside(&args.image).map_err(|err| err.to_string())?;
    let asked = args
        .chip
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty());
    let chip = match (asked, &checked) {
        (Some(asked), Some(c)) if !asked.eq_ignore_ascii_case(&c.chip) => {
            return Err(format!(
                "{} is built for {}, not {asked}",
                args.image.display(),
                c.chip
            ));
        }
        (_, Some(c)) => c.chip.clone(),
        (Some(asked), None) => asked.to_owned(),
        (None, None) => {
            return Err(format!(
                "{} has no manifest beside it to say its chip: give --chip",
                args.image.display()
            ));
        }
    };
    // The app's allow list (its default bridge and ATLAS_ESP_ALLOW_USB), so the CLI sees the ports the app does;
    // an entry it refuses is no port of the CLI's either, so it is left out here as there.
    let (mut filter, _refused) = UsbFilter::from_allow_list(&atlas_espressif::port::allow_list());
    for spec in &args.allow_usb {
        filter.allow_exact(AllowUsbEntry::parse(spec).map_err(|err| err.to_string())?);
    }
    let port = select_port(ports, &filter, &selector(args.port.as_deref()))
        .map_err(|err| err.to_string())?;
    if let Some(why) = served_by(&port, gateway) {
        return Err(why);
    }
    let opts = FlashOptions {
        baud: args.baud,
        before: ResetBefore::DefaultReset,
        after: ResetAfter::HardReset,
    }
    .for_port(&port);
    let outcome =
        flash_bin(runner, &port, &args.image, &chip, 0, &opts).map_err(|err| err.to_string())?;
    Ok((port, outcome, checked.map(|c| c.sha256)))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use atlas_espressif::{CommandOutput, EspError, synthetic_esp_merged};
    use atlas_usb_gateway::discovery::DiscoveryPort;

    use super::*;

    fn strs(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[derive(Debug)]
    struct Ports(Vec<SerialPortInfo>);
    impl PortSource for Ports {
        fn list_usb_serial_ports(&self) -> Result<Vec<SerialPortInfo>, EspError> {
            Ok(self.0.clone())
        }
    }

    #[derive(Debug, Default)]
    struct Runner {
        calls: Mutex<Vec<Vec<String>>>,
    }
    impl EspflashRunner for Runner {
        fn run(&self, args: &[String]) -> Result<CommandOutput, EspError> {
            self.calls.lock().unwrap().push(args.to_vec());
            Ok(CommandOutput {
                status_code: Some(0),
                stdout: "Flashing has completed!".into(),
                stderr: String::new(),
            })
        }
    }

    fn chip_port(path: &str, serial: &str) -> SerialPortInfo {
        SerialPortInfo {
            path: PathBuf::from(path),
            vid: 0x303a,
            pid: 0x1001,
            serial: Some(serial.into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: None,
        }
    }

    fn gateway_serving(path: &str, pid: u32) -> DiscoveryRecord {
        DiscoveryRecord {
            version: 1,
            url: "orion+tcp://127.0.0.1:9210".into(),
            bind: "127.0.0.1:9210".into(),
            port: 9210,
            lan: false,
            lan_urls: Vec::new(),
            pid,
            owner: "atlas-app".into(),
            started_at_ms: 0,
            upstream: None,
            ports: vec![DiscoveryPort {
                path: path.into(),
                state: "serving".into(),
                device: Some("helios-esp32-c5-147".into()),
                product: None,
                serial: None,
            }],
        }
    }

    #[test]
    fn parse_reads_flash_and_its_options() {
        let parsed = parse(&strs(&[
            "flash",
            "--image",
            "/x/helios-esp32-c5.image",
            "--port",
            "/dev/ttyACM2",
            "--json",
        ]))
        .unwrap();
        assert_eq!(parsed.image, PathBuf::from("/x/helios-esp32-c5.image"));
        assert_eq!(parsed.port.as_deref(), Some("/dev/ttyACM2"));
        assert!(parsed.json);
        assert!(
            parse(&strs(&["flash"]))
                .unwrap_err()
                .contains("needs --image")
        );
        assert!(
            parse(&strs(&["erase"]))
                .unwrap_err()
                .contains("no \"erase\" command")
        );
        assert!(
            parse(&strs(&["flash", "--baud", "fast"]))
                .unwrap_err()
                .contains("not a number")
        );
    }

    #[test]
    fn a_serial_selects_by_usb_serial_and_a_path_by_path() {
        assert_eq!(selector(None), PortSelector::Auto);
        assert_eq!(
            selector(Some("CC:68:C7:15:57:30")),
            PortSelector::Serial("CC:68:C7:15:57:30".into())
        );
        assert_eq!(
            selector(Some("/dev/no-such-tty")),
            PortSelector::Path("/dev/no-such-tty".into())
        );
    }

    #[test]
    fn an_image_with_no_manifest_needs_its_chip_named() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("fw.image");
        std::fs::write(&image, synthetic_esp_merged("esp32c5", b"app")).unwrap();
        let runner = Runner::default();
        let ports = Ports(vec![chip_port("/dev/ttyACM2", "CC:68:C7:15:57:30")]);
        let args = parse(&strs(&["flash", "--image", image.to_str().unwrap()])).unwrap();
        let mut out = Vec::new();
        assert_eq!(run(&args, &ports, &runner, None, &mut out), 1);
        assert!(String::from_utf8(out).unwrap().contains("give --chip"));
        assert!(runner.calls.lock().unwrap().is_empty(), "no port touched");
    }

    #[test]
    fn a_port_a_live_gateway_serves_is_refused_in_words_and_never_touched() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("fw.image");
        std::fs::write(&image, synthetic_esp_merged("esp32c5", b"app")).unwrap();
        let runner = Runner::default();
        let ports = Ports(vec![chip_port("/dev/ttyACM2", "CC:68:C7:15:57:30")]);
        let args = parse(&strs(&[
            "flash",
            "--image",
            image.to_str().unwrap(),
            "--chip",
            "esp32c5",
            "--port",
            "CC:68:C7:15:57:30",
        ]))
        .unwrap();
        let gateway = gateway_serving("/dev/ttyACM2", 4242);
        let mut out = Vec::new();
        assert_eq!(run(&args, &ports, &runner, Some(&gateway), &mut out), 1);
        let said = String::from_utf8(out).unwrap();
        assert!(
            said.contains("served by atlas-app's Orion gateway (pid 4242"),
            "{said}"
        );
        assert!(runner.calls.lock().unwrap().is_empty(), "no port touched");
    }

    #[test]
    fn an_image_flashes_at_zero_through_flash_bin_and_says_its_settings() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("fw.image");
        std::fs::write(&image, synthetic_esp_merged("esp32c5", b"app")).unwrap();
        let runner = Runner::default();
        let ports = Ports(vec![chip_port("/dev/ttyACM2", "CC:68:C7:15:57:30")]);
        let args = parse(&strs(&[
            "flash",
            "--image",
            image.to_str().unwrap(),
            "--chip",
            "esp32c5",
            "--json",
        ]))
        .unwrap();
        // A gateway serving another port does not stand in the way.
        let gateway = gateway_serving("/dev/ttyACM1", 4242);
        let mut out = Vec::new();
        assert_eq!(run(&args, &ports, &runner, Some(&gateway), &mut out), 0);
        let said: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(said["ok"], true);
        assert_eq!(said["offset"], "0x0");
        assert_eq!(said["port"], "/dev/ttyACM2");
        let calls = runner.calls.lock().unwrap();
        let write = calls
            .iter()
            .find(|c| c[0] == "write-bin")
            .expect("a write-bin ran");
        assert!(write.iter().any(|a| a == "/dev/ttyACM2"));
        assert!(write.iter().any(|a| a == "0x0"));
    }

    #[test]
    fn what_a_customer_reads_names_no_chip_or_vendor() {
        let lower = USAGE.to_ascii_lowercase();
        for name in ["esp", "espressif"] {
            assert!(!lower.contains(name), "{name:?} in {USAGE:?}");
        }
        assert!(USAGE.starts_with("usage: atlas mcu flash --image <helios-mcu-*.image>"));
        let why = parse(&["flash".to_owned()]).unwrap_err();
        assert!(why.starts_with("atlas mcu flash needs --image"), "{why}");
    }

    /// The app's allow list is the CLI's: the bench P4 behind its CH343 is found by its bare serial, no
    /// `--allow-usb` (HeliOS, 2026-12-09), and a bridge nobody allowed is refused with how to allow it.
    #[test]
    fn a_bridge_the_app_allows_is_found_by_its_serial_and_an_unknown_one_says_how() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("fw.image");
        std::fs::write(&image, synthetic_esp_merged("esp32p4", b"app")).unwrap();
        let bridge = |serial: &str| SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM5"),
            vid: 0x1a86,
            pid: 0x55d3,
            serial: Some(serial.into()),
            product: Some("USB Single Serial".into()),
            usb_port: None,
        };
        let flash = |serial: &str| {
            parse(&strs(&[
                "flash",
                "--image",
                image.to_str().unwrap(),
                "--chip",
                "esp32p4",
                "--port",
                serial,
            ]))
            .unwrap()
        };

        let runner = Runner::default();
        let mut out = Vec::new();
        let ports = Ports(vec![bridge("5CF7193675")]);
        assert_eq!(
            run(&flash("5CF7193675"), &ports, &runner, None, &mut out),
            0,
            "{}",
            String::from_utf8_lossy(&out)
        );
        let calls = runner.calls.lock().unwrap();
        assert!(
            calls
                .iter()
                .all(|c| !c.windows(2).any(|w| w == ["--before", "no-reset"])),
            "{calls:?}"
        );

        let mut out = Vec::new();
        let ports = Ports(vec![bridge("0000UNKNOWN")]);
        assert_ne!(
            run(
                &flash("0000UNKNOWN"),
                &ports,
                &Runner::default(),
                None,
                &mut out
            ),
            0
        );
        let said = String::from_utf8_lossy(&out);
        assert!(said.contains("needs the bridge allowed"), "{said}");
        assert!(said.contains("--allow-usb"), "{said}");
    }
}
