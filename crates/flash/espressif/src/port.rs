//! Safe USB-serial discovery and strict allowlist filtering.
//!
//! By default only Espressif's USB vendor ID (`0x303a`) is matched. Additional USB-UART bridges
//! may be opted in only via explicit data-only [`AllowUsbEntry`] records naming exact
//! `vid:pid:serial` tuples (non-empty serial required), so unrelated bench serial ports can
//! never be opened.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::EspError;

/// Espressif Systems USB vendor ID (native USB-Serial-JTAG and USB-OTG/CDC).
pub const ESPRESSIF_VID: u16 = 0x303a;

/// One explicit non-vendor-wide USB allowlist entry requiring an exact `vid:pid:serial` match.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct AllowUsbEntry {
    pub vid: u16,
    pub pid: u16,
    pub serial: String,
}

impl AllowUsbEntry {
    /// Parses `<vid>:<pid>:<serial>`, where `<vid>` and `<pid>` are 1..=4 hex digits (optional
    /// `0x` prefix) and `<serial>` is a non-empty serial string (which may itself contain `:`,
    /// such as a MAC address).
    pub fn parse(spec: &str) -> Result<Self, EspError> {
        let mut parts = spec.trim().splitn(3, ':');
        let vid_str = parts.next().unwrap_or_default();
        let pid_str = parts.next().ok_or_else(|| {
            EspError::InvalidArg(format!(
                "allowlist entry {spec:?} must be <vid>:<pid>:<serial>"
            ))
        })?;
        let serial_str = parts
            .next()
            .ok_or_else(|| {
                EspError::InvalidArg(format!(
                    "allowlist entry {spec:?} must include an exact non-empty serial (<vid>:<pid>:<serial>)"
                ))
            })?
            .trim();
        if serial_str.is_empty() || serial_str == "*" || serial_str == "-" {
            return Err(EspError::InvalidArg(format!(
                "allowlist entry {spec:?} must specify an exact serial, never a wildcard or blank"
            )));
        }
        let vid = parse_hex_u16(vid_str, "vendor id")?;
        let pid = parse_hex_u16(pid_str, "product id")?;
        Ok(Self {
            vid,
            pid,
            serial: serial_str.to_owned(),
        })
    }

    /// Whether `port` matches this exact `vid:pid:serial` tuple (ASCII case-insensitive serial).
    #[must_use]
    pub fn matches(&self, port: &SerialPortInfo) -> bool {
        port.vid == self.vid
            && port.pid == self.pid
            && port
                .serial
                .as_deref()
                .is_some_and(|s| s.trim().eq_ignore_ascii_case(&self.serial))
    }
}

impl fmt::Display for AllowUsbEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04x}:{:04x}:{}", self.vid, self.pid, self.serial)
    }
}

fn parse_hex_u16(raw: &str, label: &str) -> Result<u16, EspError> {
    let hex = raw
        .trim()
        .strip_prefix("0x")
        .or_else(|| raw.trim().strip_prefix("0X"))
        .unwrap_or(raw.trim());
    if hex.is_empty() || hex.len() > 4 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(EspError::InvalidArg(format!(
            "invalid {label} {raw:?}: expected 1..=4 hex digits"
        )));
    }
    u16::from_str_radix(hex, 16)
        .map_err(|_| EspError::InvalidArg(format!("invalid {label} {raw:?}")))
}

/// Filter governing which USB-serial ports Atlas is allowed to discover and open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsbFilter {
    /// USB vendor IDs allowed unconditionally (defaults to `[ESPRESSIF_VID]`).
    pub vendors: Vec<u16>,
    /// Explicit exact `vid:pid:serial` allowlist entries for opted-in USB-UART bridges.
    pub exact: Vec<AllowUsbEntry>,
}

impl Default for UsbFilter {
    fn default() -> Self {
        Self {
            vendors: vec![ESPRESSIF_VID],
            exact: Vec::new(),
        }
    }
}

/// The environment variable the app and `atlas mcu flash` both read for USB-UART bridges to allow beside the
/// chip's own USB: comma-separated exact `vid:pid:serial` entries.
pub const ALLOW_USB_ENV: &str = "ATLAS_ESP_ALLOW_USB";

/// The bridge allowed by default: the bench's CH343 bridge. Carried from the app's own default so the CLI sees the
/// same ports the app does (2026-12-09: the CLI refused a bridged chip the app flashes).
pub const DEFAULT_ALLOW_USB: &str = "1a86:55d3:5CF7193675";

/// What a refusal adds when the port may be a chip behind a bridge nobody allowed.
const BRIDGE_HINT: &str = "a chip behind a USB-UART bridge needs the bridge allowed: its vid:pid:serial in ATLAS_ESP_ALLOW_USB, or `atlas mcu flash --allow-usb`";

/// The allow list the app and the CLI share: [`DEFAULT_ALLOW_USB`], then [`ALLOW_USB_ENV`]'s entries.
#[must_use]
pub fn allow_list() -> String {
    let env = std::env::var(ALLOW_USB_ENV).unwrap_or_default();
    if env.trim().is_empty() {
        DEFAULT_ALLOW_USB.to_owned()
    } else {
        format!("{DEFAULT_ALLOW_USB},{env}")
    }
}

impl UsbFilter {
    /// The chip's own USB plus `list`'s exact `vid:pid:serial` entries (comma-separated), and the entries refused
    /// (blank or wildcard serials are never allowed), each said with its reason.
    #[must_use]
    pub fn from_allow_list(list: &str) -> (Self, Vec<String>) {
        let mut filter = Self::espressif_only();
        let mut refused = Vec::new();
        for entry in list
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
        {
            match AllowUsbEntry::parse(entry) {
                Ok(parsed) => {
                    filter.allow_exact(parsed);
                }
                Err(error) => refused.push(format!("{ALLOW_USB_ENV} {entry}: {error}")),
            }
        }
        (filter, refused)
    }

    /// Default strict Espressif filter (`VID 0x303a` only).
    #[must_use]
    pub fn espressif_only() -> Self {
        Self::default()
    }

    /// Adds an exact `vid:pid:serial` allowlist entry.
    pub fn allow_exact(&mut self, entry: AllowUsbEntry) -> &mut Self {
        if !self.exact.contains(&entry) {
            self.exact.push(entry);
        }
        self
    }

    /// Builds a filter with `ESPRESSIF_VID` plus the parsed `vid:pid:serial` entries.
    pub fn with_allow_specs<I, S>(specs: I) -> Result<Self, EspError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut filter = Self::espressif_only();
        for spec in specs {
            filter.allow_exact(AllowUsbEntry::parse(spec.as_ref())?);
        }
        Ok(filter)
    }

    /// Whether `port` is permitted by this filter.
    #[must_use]
    pub fn matches(&self, port: &SerialPortInfo) -> bool {
        self.vendors.contains(&port.vid) || self.exact.iter().any(|entry| entry.matches(port))
    }
}

/// Metadata for one discovered USB-serial port (gathered passively without opening the tty).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerialPortInfo {
    /// Device node path (for example `/dev/ttyACM2`).
    pub path: PathBuf,
    /// USB vendor ID.
    pub vid: u16,
    /// USB product ID.
    pub pid: u16,
    /// USB `iSerial` descriptor string, if reported (on native USB-Serial-JTAG this is the MAC).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    /// USB `iProduct` descriptor string, if reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
    /// Host USB topology port path (for example `1-4.2`), if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb_port: Option<String>,
}

impl SerialPortInfo {
    /// Canonical `vvvv:pppp` lowercase hex USB ID.
    #[must_use]
    pub fn usb_id(&self) -> String {
        format!("{:04x}:{:04x}", self.vid, self.pid)
    }

    /// Trimmed lowercase USB serial string, if present and non-empty.
    #[must_use]
    pub fn normalized_serial(&self) -> Option<String> {
        self.serial
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase)
    }

    /// Stable board-key serial fragment: USB serial when reported, else `usb-<port>`, else tty name.
    #[must_use]
    pub fn stable_serial(&self) -> String {
        if let Some(serial) = self.normalized_serial() {
            return serial;
        }
        if let Some(port) = self
            .usb_port
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return format!("usb-{port}");
        }
        let name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.display().to_string());
        format!("port-{name}")
    }
}

/// How the caller chooses one port among discovered devices.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PortSelector {
    /// Auto-select if and only if exactly one allowed device is present.
    #[default]
    Auto,
    /// Select a specific tty device path (still strictly verified against [`UsbFilter`]).
    Path(PathBuf),
    /// Select by USB serial / MAC (case-insensitive, colons optional).
    Serial(String),
}

/// Source of host USB-serial ports (passive enumeration; must never open tty devices).
pub trait PortSource: Send + Sync + fmt::Debug {
    /// Lists all USB-backed serial ports currently visible to the host.
    fn list_usb_serial_ports(&self) -> Result<Vec<SerialPortInfo>, EspError>;
}

/// Linux sysfs implementation reading `/sys/class/tty/ttyACM*` and `/sys/class/tty/ttyUSB*`.
///
/// On non-Linux hosts this returns an empty list (tests inject a fake [`PortSource`]).
#[derive(Clone, Debug)]
pub struct SysfsPortSource {
    sysfs_tty: PathBuf,
    dev_root: PathBuf,
}

impl Default for SysfsPortSource {
    fn default() -> Self {
        Self::new()
    }
}

impl SysfsPortSource {
    /// Default Linux sysfs paths (`/sys/class/tty` and `/dev`).
    #[must_use]
    pub fn new() -> Self {
        Self {
            sysfs_tty: PathBuf::from("/sys/class/tty"),
            dev_root: PathBuf::from("/dev"),
        }
    }

    /// Custom root paths for testing the sysfs walker against synthetic directory trees.
    #[must_use]
    pub fn with_roots(sysfs_tty: PathBuf, dev_root: PathBuf) -> Self {
        Self {
            sysfs_tty,
            dev_root,
        }
    }

    /// Scans `self.sysfs_tty` for USB-backed `ttyACM*` / `ttyUSB*` entries.
    fn scan_sysfs(&self) -> Result<Vec<SerialPortInfo>, EspError> {
        let entries = match std::fs::read_dir(&self.sysfs_tty) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => {
                return Err(EspError::Io(format!(
                    "reading {}: {err}",
                    self.sysfs_tty.display()
                )));
            }
        };

        let mut found = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            if !name_str.starts_with("ttyACM") && !name_str.starts_with("ttyUSB") {
                continue;
            }
            let dev_link = entry.path().join("device");
            let Ok(real_dev) = std::fs::canonicalize(&dev_link) else {
                continue;
            };
            let Some(usb_dir) = find_usb_parent(&real_dev) else {
                continue;
            };
            let Some(vid) = read_hex_u16(&usb_dir.join("idVendor")) else {
                continue;
            };
            let Some(pid) = read_hex_u16(&usb_dir.join("idProduct")) else {
                continue;
            };
            let serial = read_trimmed(&usb_dir.join("serial"));
            let product = read_trimmed(&usb_dir.join("product"));
            let usb_port = usb_dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty());
            found.push(SerialPortInfo {
                path: self.dev_root.join(name_str),
                vid,
                pid,
                serial,
                product,
                usb_port,
            });
        }
        found.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(found)
    }
}

impl PortSource for SysfsPortSource {
    fn list_usb_serial_ports(&self) -> Result<Vec<SerialPortInfo>, EspError> {
        if cfg!(target_os = "linux") {
            self.scan_sysfs()
        } else {
            Ok(Vec::new())
        }
    }
}

fn find_usb_parent(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        if dir.join("idVendor").is_file() && dir.join("idProduct").is_file() {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

fn read_trimmed(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn read_hex_u16(path: &Path) -> Option<u16> {
    let text = read_trimmed(path)?;
    u16::from_str_radix(&text, 16).ok()
}

/// Discovers all USB-serial ports that pass `filter`, sorted deterministically by device path.
pub fn discover_ports(
    source: &dyn PortSource,
    filter: &UsbFilter,
) -> Result<Vec<SerialPortInfo>, EspError> {
    let mut ports: Vec<SerialPortInfo> = source
        .list_usb_serial_ports()?
        .into_iter()
        .filter(|port| filter.matches(port))
        .collect();
    ports.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(ports)
}

fn strip_colons_lower(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|&c| c != ':' && c != '-')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Resolves one allowed serial port according to `selector`.
///
/// Strictly refuses any port not matching `filter`, even when passed explicitly via
/// [`PortSelector::Path`].
pub fn select_port(
    source: &dyn PortSource,
    filter: &UsbFilter,
    selector: &PortSelector,
) -> Result<SerialPortInfo, EspError> {
    let all = source.list_usb_serial_ports()?;
    let allowed: Vec<SerialPortInfo> = all
        .iter()
        .filter(|port| filter.matches(port))
        .cloned()
        .collect();

    match selector {
        PortSelector::Auto => match allowed.as_slice() {
            [] => Err(EspError::NoPort(
                "no USB-serial device matching the active filter is connected".into(),
            )),
            [only] => Ok(only.clone()),
            many => {
                let list = many
                    .iter()
                    .map(|p| {
                        format!(
                            "{} ({}{})",
                            p.path.display(),
                            p.usb_id(),
                            p.serial
                                .as_deref()
                                .map(|s| format!(" {s}"))
                                .unwrap_or_default()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                Err(EspError::AmbiguousPort(list))
            }
        },
        PortSelector::Path(wanted) => {
            if let Some(port) = allowed.into_iter().find(|p| p.path == *wanted) {
                return Ok(port);
            }
            if let Some(blocked) = all.into_iter().find(|p| p.path == *wanted) {
                return Err(EspError::PortNotAllowed {
                    port: wanted.display().to_string(),
                    reason: format!(
                        "USB {} (serial {}) is not allowed by the active filter (default: vendor {:04x}; opt in with --allow-usb vid:pid:serial)",
                        blocked.usb_id(),
                        blocked.serial.as_deref().unwrap_or("<none>"),
                        ESPRESSIF_VID,
                    ),
                });
            }
            Err(EspError::PortNotAllowed {
                port: wanted.display().to_string(),
                reason: format!("not a recognised allowed USB-serial device; {BRIDGE_HINT}"),
            })
        }
        PortSelector::Serial(wanted) => {
            let needle = strip_colons_lower(wanted);
            if needle.is_empty() {
                return Err(EspError::InvalidArg("serial selector is blank".into()));
            }
            let matches: Vec<SerialPortInfo> = allowed
                .into_iter()
                .filter(|p| {
                    p.serial
                        .as_deref()
                        .is_some_and(|s| strip_colons_lower(s) == needle)
                })
                .collect();
            match matches.as_slice() {
                [] => Err(EspError::NoPort(format!(
                    "no allowed USB-serial device with serial {wanted:?}; {BRIDGE_HINT}"
                ))),
                [only] => Ok(only.clone()),
                many => {
                    let list = many
                        .iter()
                        .map(|p| p.path.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    Err(EspError::AmbiguousPort(list))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct FakePorts(Vec<SerialPortInfo>);

    impl PortSource for FakePorts {
        fn list_usb_serial_ports(&self) -> Result<Vec<SerialPortInfo>, EspError> {
            Ok(self.0.clone())
        }
    }

    fn sample_ports() -> FakePorts {
        FakePorts(vec![
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM2"),
                vid: ESPRESSIF_VID,
                pid: 0x1001,
                serial: Some("AA:BB:CC:DD:EE:01".into()),
                product: Some("USB JTAG/serial debug unit".into()),
                usb_port: Some("1-2.1".into()),
            },
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM9"),
                vid: 0x1a86,
                pid: 0x55d2,
                serial: Some("BENCHCONSOLE1".into()),
                product: Some("USB Dual_Serial".into()),
                usb_port: Some("1-2.2".into()),
            },
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM6"),
                vid: 0x1a86,
                pid: 0x55d3,
                serial: Some("BRIDGE0001".into()),
                product: Some("USB Single Serial".into()),
                usb_port: Some("1-2.3".into()),
            },
        ])
    }

    #[test]
    fn default_filter_allows_only_espressif_vendor() {
        let source = sample_ports();
        let filter = UsbFilter::espressif_only();
        let ports = discover_ports(&source, &filter).unwrap();
        assert_eq!(ports.len(), 1);
        assert_eq!(ports[0].path, PathBuf::from("/dev/ttyACM2"));
        assert_eq!(ports[0].stable_serial(), "aa:bb:cc:dd:ee:01");
    }

    #[test]
    fn explicit_allowlist_requires_exact_serial_and_never_matches_dual_serial() {
        let source = sample_ports();
        let filter = UsbFilter::with_allow_specs(["1a86:55d3:BRIDGE0001"]).unwrap();
        let ports = discover_ports(&source, &filter).unwrap();
        assert_eq!(ports.len(), 2);
        assert!(ports.iter().any(|p| p.path == Path::new("/dev/ttyACM2")));
        assert!(ports.iter().any(|p| p.path == Path::new("/dev/ttyACM6")));
        assert!(!ports.iter().any(|p| p.path == Path::new("/dev/ttyACM9")));

        // Wrong serial does not match the bridge.
        let wrong = UsbFilter::with_allow_specs(["1a86:55d3:OTHER"]).unwrap();
        let ports = discover_ports(&source, &wrong).unwrap();
        assert_eq!(ports.len(), 1);
        assert_eq!(ports[0].path, PathBuf::from("/dev/ttyACM2"));
    }

    #[test]
    fn allowlist_parser_refuses_blank_or_wildcard_serials() {
        assert!(AllowUsbEntry::parse("1a86:55d3").is_err());
        assert!(AllowUsbEntry::parse("1a86:55d3:").is_err());
        assert!(AllowUsbEntry::parse("1a86:55d3:*").is_err());
        assert!(AllowUsbEntry::parse("1a86:55d3:-").is_err());
        assert!(AllowUsbEntry::parse("zzzz:55d3:ABC").is_err());

        // Serial containing colons (MAC address) parses intact.
        let mac = AllowUsbEntry::parse("0x303a:0x1001:aa:bb:cc:dd:ee:ff").unwrap();
        assert_eq!(mac.vid, 0x303a);
        assert_eq!(mac.pid, 0x1001);
        assert_eq!(mac.serial, "aa:bb:cc:dd:ee:ff");
    }

    #[test]
    fn select_port_refuses_unapproved_explicit_path() {
        let source = sample_ports();
        let filter = UsbFilter::espressif_only();
        let err = select_port(
            &source,
            &filter,
            &PortSelector::Path(PathBuf::from("/dev/ttyACM9")),
        )
        .unwrap_err();
        std::assert_matches!(err, EspError::PortNotAllowed { .. }, "{err:?}");
    }

    #[test]
    fn select_port_matches_serial_with_or_without_colons() {
        let source = sample_ports();
        let filter = UsbFilter::espressif_only();
        let found = select_port(
            &source,
            &filter,
            &PortSelector::Serial("aabbccddeE01".into()),
        )
        .unwrap();
        assert_eq!(found.path, PathBuf::from("/dev/ttyACM2"));
    }

    #[cfg(unix)]
    #[cfg(unix)]
    #[test]
    fn sysfs_walker_reads_synthetic_usb_tree_and_ignores_non_usb() {
        let dir = tempfile::tempdir().unwrap();
        let usb_dev = dir.path().join("sys/devices/usb1/1-4.2");
        let iface = usb_dev.join("1-4.2:1.0");
        std::fs::create_dir_all(&iface).unwrap();
        std::fs::write(usb_dev.join("idVendor"), "303a\n").unwrap();
        std::fs::write(usb_dev.join("idProduct"), "1001\n").unwrap();
        std::fs::write(usb_dev.join("serial"), "11:22:33:44:55:66\n").unwrap();
        std::fs::write(usb_dev.join("product"), "USB JTAG/serial debug unit\n").unwrap();

        let tty_root = dir.path().join("sys/class/tty");
        std::fs::create_dir_all(tty_root.join("ttyACM0")).unwrap();
        std::os::unix::fs::symlink(&iface, tty_root.join("ttyACM0/device")).unwrap();
        // Plain ttyS0 must be ignored.
        std::fs::create_dir_all(tty_root.join("ttyS0")).unwrap();

        let src = SysfsPortSource::with_roots(tty_root, PathBuf::from("/dev"));
        let list = src.scan_sysfs().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].path, PathBuf::from("/dev/ttyACM0"));
        assert_eq!(list[0].vid, 0x303a);
        assert_eq!(list[0].pid, 0x1001);
        assert_eq!(list[0].serial.as_deref(), Some("11:22:33:44:55:66"));
        assert_eq!(list[0].usb_port.as_deref(), Some("1-4.2"));
    }

    #[test]
    fn the_shared_allow_list_starts_from_the_default_bridge_and_refuses_wildcards() {
        assert!(allow_list().starts_with(DEFAULT_ALLOW_USB));
        let (filter, refused) =
            UsbFilter::from_allow_list(" 1a86:55d3:BRIDGE1 , 1a86:55d3:* , bogus ");
        assert_eq!(filter.exact.len(), 1);
        assert_eq!(filter.exact[0].serial, "BRIDGE1");
        assert_eq!(refused.len(), 2);
        assert!(
            refused.iter().all(|r| r.starts_with(ALLOW_USB_ENV)),
            "{refused:?}"
        );
    }
}
