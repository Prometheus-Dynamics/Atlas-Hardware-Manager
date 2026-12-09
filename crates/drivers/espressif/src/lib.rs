//! The Espressif USB-serial driver.
//!
//! It passively discovers USB-serial devices matching its configured [`UsbFilter`] (defaulting
//! to Espressif vendor `0x303a`, plus optional explicit data-only `vid:pid:serial` allowlist
//! entries) on [`LinkKind::UsbSerial`] links. Background scans never open serial ports and never
//! reset running firmware: on native USB-Serial-JTAG the MAC address is already in the USB
//! `iSerial` descriptor, giving each board a stable `espressif:<mac>` key.
//!
//! Active ROM-loader probing (`probe`), flashing, recovery, and serial log watching live in
//! `atlas-espressif` and run only on explicit user/job requests.
//!
//! This crate depends on no other driver and names no board or product.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use atlas_driver::{Driver, DriverError, DriverManifest, HealthCheck};
use atlas_espressif::{
    BoardInfo, EspError, EspflashRunner, FlashOptions, PortSelector, PortSource, SerialPortInfo,
    SubprocessRunner, SysfsPortSource, UsbFilter, check_espflash_version, discover_ports,
    probe_board, select_port,
};
use atlas_types::{
    Candidate, CapabilityKind, CapabilitySet, DeviceKey, DeviceState, Family, Identity,
    LemnosState, Link, LinkKind,
};

/// The family every Espressif USB-serial board belongs to.
pub const FAMILY: &str = "espressif";

/// Says whether another part of the app serves a device on a port: that port's board is that device, so it is
/// not offered here (see [`EspressifDriver::skipping`]).
pub type Served = Arc<dyn Fn(&Path) -> bool + Send + Sync>;

/// Driver for Espressif USB-serial boards.
pub struct EspressifDriver {
    manifest: DriverManifest,
    source: Arc<dyn PortSource>,
    runner: Arc<dyn EspflashRunner>,
    filter: UsbFilter,
    served: Option<Served>,
}

impl fmt::Debug for EspressifDriver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EspressifDriver")
            .field("manifest", &self.manifest)
            .field("filter", &self.filter)
            .finish_non_exhaustive()
    }
}

impl EspressifDriver {
    /// Creates a driver with injected port discovery and `espflash` runner (for tests and custom
    /// host backends).
    #[must_use]
    pub fn new(
        source: Arc<dyn PortSource>,
        runner: Arc<dyn EspflashRunner>,
        filter: UsbFilter,
    ) -> Self {
        Self {
            manifest: DriverManifest {
                family: Family::new(FAMILY),
                name: "Microcontroller USB serial".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                link_kinds: vec![LinkKind::UsbSerial],
                priority: 0,
            },
            source,
            runner,
            filter,
            served: None,
        }
    }

    /// Leaves out the ports `served` says another part of the app serves a device on: a board that says hello
    /// over Orion on its port is that device (the app's local server's), and is found as it. A port with no
    /// such board is offered as before, and stays flashable.
    #[must_use]
    pub fn skipping(mut self, served: Served) -> Self {
        self.served = Some(served);
        self
    }

    /// Creates a driver using Linux sysfs passive discovery and the system `espflash` binary.
    #[must_use]
    pub fn sysfs(filter: UsbFilter) -> Self {
        Self::new(
            Arc::new(SysfsPortSource::new()),
            Arc::new(SubprocessRunner::new()),
            filter,
        )
    }

    /// The active USB filter governing which serial ports may be seen or opened.
    #[must_use]
    pub fn filter(&self) -> &UsbFilter {
        &self.filter
    }

    /// Runs an explicit ROM-loader probe (`espflash board-info`) on `device` after re-verifying
    /// that its port passes the active [`UsbFilter`].
    ///
    /// Note: probing resets the chip into download mode and back; never call this from background
    /// scans.
    pub fn probe(
        &self,
        device: &Identity,
        chip_hint: Option<&str>,
        opts: &FlashOptions,
    ) -> Result<BoardInfo, DriverError> {
        let port = select_port(
            self.source.as_ref(),
            &self.filter,
            &PortSelector::Path(PathBuf::from(&device.address)),
        )
        .map_err(driver_error)?;
        probe_board(self.runner.as_ref(), &port, chip_hint, opts).map_err(driver_error)
    }
}

fn driver_error(error: EspError) -> DriverError {
    match error {
        EspError::PortNotAllowed { .. }
        | EspError::InvalidArg(_)
        | EspError::Manifest(_)
        | EspError::ChipMismatch { .. }
        | EspError::ToolMissing { .. } => DriverError::Incompatible(error.to_string()),
        EspError::Unsupported(reason) => DriverError::Unsupported(reason),
        EspError::NoPort(_)
        | EspError::AmbiguousPort(_)
        | EspError::SyncFailed { .. }
        | EspError::Io(_) => DriverError::Unreachable(error.to_string()),
        EspError::CommandFailed { .. } | EspError::ParseOutput(_) => {
            DriverError::Other(error.to_string())
        }
    }
}

fn key_for(port: &SerialPortInfo) -> Result<DeviceKey, atlas_types::KeyError> {
    DeviceKey::board(FAMILY, port.stable_serial())
}

fn attributes_for(port: &SerialPortInfo) -> BTreeMap<String, String> {
    let mut attrs = BTreeMap::from([
        ("device".to_owned(), port.path.display().to_string()),
        ("usb-id".to_owned(), port.usb_id()),
    ]);
    if let Some(usb_port) = &port.usb_port {
        attrs.insert("usb-port".to_owned(), usb_port.clone());
    }
    if let Some(serial) = port.normalized_serial() {
        attrs.insert("usb-serial".to_owned(), serial);
    }
    if let Some(product) = &port.product {
        attrs.insert("product".to_owned(), product.clone());
    }
    attrs
}

#[async_trait]
impl Driver for EspressifDriver {
    fn manifest(&self) -> &DriverManifest {
        &self.manifest
    }

    async fn discover(&self, link: &Link) -> Result<Vec<Candidate>, DriverError> {
        if !link.kind.same_kind(&LinkKind::UsbSerial) {
            return Ok(Vec::new());
        }
        let ports = discover_ports(self.source.as_ref(), &self.filter).map_err(driver_error)?;
        Ok(ports
            .into_iter()
            .filter(|port| {
                !self
                    .served
                    .as_ref()
                    .is_some_and(|served| served(&port.path))
            })
            .map(|port| Candidate {
                link: link.id.clone(),
                family: self.manifest.family.clone(),
                address: port.path.display().to_string(),
            })
            .collect())
    }

    async fn identify(&self, candidate: &Candidate) -> Result<Identity, DriverError> {
        let ports = discover_ports(self.source.as_ref(), &self.filter).map_err(driver_error)?;
        let port = ports
            .into_iter()
            .find(|p| p.path.display().to_string() == candidate.address)
            .ok_or_else(|| {
                DriverError::Unreachable(format!(
                    "no allowed microcontroller on USB serial at {}; it may have been unplugged",
                    candidate.address
                ))
            })?;
        let model = port
            .product
            .clone()
            .unwrap_or_else(|| format!("Microcontroller ({})", port.usb_id()));
        Ok(Identity {
            key: key_for(&port).map_err(|error| DriverError::Incompatible(error.reason))?,
            model: Some(model),
            state: DeviceState::Running,
            lemnos: LemnosState::Absent,
            versions: BTreeMap::new(),
            name: None,
            link: candidate.link.clone(),
            address: candidate.address.clone(),
            attributes: attributes_for(&port),
        })
    }

    fn capabilities(&self, _device: &Identity) -> CapabilitySet {
        CapabilitySet::from_kinds([
            CapabilityKind::Logs,
            CapabilityKind::Update,
            CapabilityKind::Recover,
            CapabilityKind::Flash,
        ])
    }

    async fn health(&self) -> Vec<HealthCheck> {
        let mut checks = Vec::new();
        match check_espflash_version(self.runner.as_ref()) {
            Ok(version) => checks.push(HealthCheck::ok(
                "espressif-espflash",
                "espflash CLI",
                format!("{version} is available"),
            )),
            Err(error) => checks.push(HealthCheck::warning(
                "espressif-espflash",
                "espflash CLI",
                format!("espflash is not ready: {error}"),
                "Install espflash (for example `cargo install espflash --locked`) and ensure it is on PATH.",
            )),
        }
        match discover_ports(self.source.as_ref(), &self.filter) {
            Ok(ports) => checks.push(HealthCheck::ok(
                "espressif-ports",
                "USB-serial discovery",
                format!("{} allowed USB-serial device(s) visible", ports.len()),
            )),
            Err(error) => checks.push(HealthCheck::error(
                "espressif-ports",
                "USB-serial discovery",
                format!("could not enumerate USB-serial ports: {error}"),
                "Check host sysfs/USB permissions.",
            )),
        }
        checks
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use atlas_driver::{DriverRegistry, HealthStatus};
    use atlas_espressif::{CommandOutput, ESPRESSIF_VID};
    use atlas_types::LinkId;

    use super::*;

    #[derive(Debug)]
    struct FakePorts(Vec<SerialPortInfo>);

    impl PortSource for FakePorts {
        fn list_usb_serial_ports(&self) -> Result<Vec<SerialPortInfo>, EspError> {
            Ok(self.0.clone())
        }
    }

    #[derive(Debug)]
    struct FakeRunner(Result<CommandOutput, String>);

    impl EspflashRunner for FakeRunner {
        fn run(&self, _args: &[String]) -> Result<CommandOutput, EspError> {
            match &self.0 {
                Ok(out) => Ok(out.clone()),
                Err(msg) => Err(EspError::ToolMissing {
                    program: "espflash".into(),
                    detail: msg.clone(),
                }),
            }
        }
    }

    fn usb_serial_link() -> Link {
        Link {
            id: LinkId::new("usb-serial"),
            kind: LinkKind::UsbSerial,
            label: "USB serial".into(),
        }
    }

    fn bench_ports() -> Vec<SerialPortInfo> {
        vec![
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM2"),
                vid: ESPRESSIF_VID,
                pid: 0x1001,
                serial: Some("CC:68:C7:15:57:30".into()),
                product: Some("USB JTAG/serial debug unit".into()),
                usb_port: Some("1-4.1".into()),
            },
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM9"),
                vid: 0x1a86,
                pid: 0x55d2,
                serial: Some("BENCHCONSOLE".into()),
                product: Some("USB Dual_Serial".into()),
                usb_port: Some("1-4.2".into()),
            },
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM6"),
                vid: 0x1a86,
                pid: 0x55d3,
                serial: Some("ALLOWME01".into()),
                product: Some("USB Single Serial".into()),
                usb_port: Some("1-4.3".into()),
            },
        ]
    }

    #[tokio::test]
    async fn discovers_and_identifies_only_allowed_usb_serial_devices() {
        let driver = EspressifDriver::new(
            Arc::new(FakePorts(bench_ports())),
            Arc::new(FakeRunner(Ok(CommandOutput {
                status_code: Some(0),
                stdout: "espflash 4.7.0".into(),
                stderr: String::new(),
            }))),
            UsbFilter::espressif_only(),
        );

        let ethernet = Link {
            id: LinkId::new("net"),
            kind: LinkKind::Ethernet,
            label: "Ethernet".into(),
        };
        assert!(driver.discover(&ethernet).await.unwrap().is_empty());

        let candidates = driver.discover(&usb_serial_link()).await.unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].address, "/dev/ttyACM2");

        let id = driver.identify(&candidates[0]).await.unwrap();
        assert_eq!(
            id.key,
            DeviceKey::from_static("espressif", "cc:68:c7:15:57:30")
        );
        assert_eq!(id.state, DeviceState::Running);
        assert_eq!(
            id.attributes.get("usb-id").map(String::as_str),
            Some("303a:1001")
        );
        assert_eq!(
            driver.capabilities(&id).shown(DeviceState::Running),
            vec![
                CapabilityKind::Info,
                CapabilityKind::Update,
                CapabilityKind::Logs,
            ]
        );
        assert_eq!(
            driver.capabilities(&id).shown(DeviceState::BootRom),
            vec![CapabilityKind::Info, CapabilityKind::Flash]
        );
    }

    /// What a customer reads (the link's name, a gone port's refusal) says "microcontroller", never a chip or
    /// vendor name.
    #[tokio::test]
    async fn what_a_customer_reads_names_no_chip_or_vendor() {
        let driver = EspressifDriver::new(
            Arc::new(FakePorts(bench_ports())),
            Arc::new(FakeRunner(Ok(CommandOutput {
                status_code: Some(0),
                stdout: "espflash 4.7.0".into(),
                stderr: String::new(),
            }))),
            UsbFilter::espressif_only(),
        );
        let mut gone = driver.discover(&usb_serial_link()).await.unwrap()[0].clone();
        gone.address = "/dev/ttyACM9".into();
        let refused = driver.identify(&gone).await.unwrap_err().to_string();
        assert!(
            refused.contains("no allowed microcontroller on USB serial at /dev/ttyACM9"),
            "{refused}"
        );
        assert_eq!(driver.manifest().name, "Microcontroller USB serial");
        for said in [&driver.manifest().name, &refused] {
            assert!(
                !said.contains("Espressif") && !said.contains("ESP32"),
                "{said}"
            );
        }
    }

    /// A port another part of the app serves a device on is not offered: its board is that device. The others
    /// are, as before.
    #[tokio::test]
    async fn a_port_serving_a_device_elsewhere_is_left_out() {
        let ports = || Arc::new(FakePorts(bench_ports()));
        let runner = || {
            Arc::new(FakeRunner(Ok(CommandOutput {
                status_code: Some(0),
                stdout: "espflash 4.7.0".into(),
                stderr: String::new(),
            })))
        };
        let filter = || UsbFilter::with_allow_specs(["1a86:55d3:ALLOWME01"]).unwrap();
        let all = EspressifDriver::new(ports(), runner(), filter());
        let addresses = |candidates: Vec<Candidate>| -> Vec<String> {
            candidates
                .into_iter()
                .map(|candidate| candidate.address)
                .collect()
        };
        assert_eq!(
            addresses(all.discover(&usb_serial_link()).await.unwrap()),
            ["/dev/ttyACM2", "/dev/ttyACM6"]
        );
        let skipping = EspressifDriver::new(ports(), runner(), filter())
            .skipping(Arc::new(|path: &Path| path == Path::new("/dev/ttyACM2")));
        assert_eq!(
            addresses(skipping.discover(&usb_serial_link()).await.unwrap()),
            ["/dev/ttyACM6"]
        );
    }

    #[tokio::test]
    async fn health_reports_missing_espflash_as_warning_and_registers_cleanly() {
        let driver = Arc::new(EspressifDriver::new(
            Arc::new(FakePorts(bench_ports())),
            Arc::new(FakeRunner(Err("not found".into()))),
            UsbFilter::with_allow_specs(["1a86:55d3:ALLOWME01"]).unwrap(),
        ));

        let mut registry = DriverRegistry::new();
        registry.register(driver.clone());
        assert_eq!(registry.for_link(&LinkKind::UsbSerial).len(), 1);

        let checks = driver.health().await;
        assert_eq!(checks.len(), 2);
        assert_eq!(checks[0].status, HealthStatus::Warning);
        assert_eq!(checks[1].status, HealthStatus::Ok);
        assert!(checks[1].detail.contains("2 allowed"));
    }
}
