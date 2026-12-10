//! The storage gadget's disk, found in sysfs: the whole disk whose USB device is the gadget a boot ROM became. A
//! disk is the gadget's only when its USB device has a storage-gadget id from the catalog; it is the gadget of a
//! given board only when that device is on the boot ROM's USB port and its serial ends with the boot ROM's serial
//! (the gadget's serial is the board's longer serial, whose tail is the boot ROM's).
//!
//! Every path is under a [`Host`], so the tests run on a fake sysfs and a fake `/dev`.

use std::fs;
use std::path::{Path, PathBuf};

/// Where this computer's sysfs, device nodes and mount table are. [`Host::system`] is the real one.
#[derive(Clone, Debug)]
pub struct Host {
    pub sys: PathBuf,
    pub dev: PathBuf,
    pub mountinfo: PathBuf,
}

impl Host {
    #[must_use]
    pub fn system() -> Self {
        Self {
            sys: PathBuf::from("/sys"),
            dev: PathBuf::from("/dev"),
            mountinfo: PathBuf::from("/proc/self/mountinfo"),
        }
    }
}

/// A USB id as `(vendor, product)`.
pub type Id = (u16, u16);

/// The storage gadget's whole disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GadgetDisk {
    /// The kernel's name, `sde`.
    pub name: String,
    /// Its node, `/dev/sde`.
    pub node: PathBuf,
    pub size_bytes: u64,
    pub removable: bool,
    /// The gadget's USB port, `1-4`.
    pub port: String,
    pub id: Id,
    /// The gadget's USB serial.
    pub serial: String,
    /// The disk's partitions, `sde1` …
    pub partitions: Vec<String>,
}

fn attr(dir: &Path, name: &str) -> Option<String> {
    fs::read_to_string(dir.join(name))
        .ok()
        .map(|text| text.trim().to_string())
}

fn hex(dir: &Path, name: &str) -> Option<u16> {
    u16::from_str_radix(&attr(dir, name)?, 16).ok()
}

/// The USB device directory a sysfs node hangs off: the nearest ancestor with an `idVendor` file.
fn usb_device_dir(node: &Path) -> Option<PathBuf> {
    let path = fs::canonicalize(node).ok()?;
    path.ancestors()
        .find(|dir| dir.join("idVendor").is_file())
        .map(Path::to_path_buf)
}

/// The disk `name` (`sde`) as a gadget disk, or `None` when it hangs off no USB device. Its USB id is not
/// checked here; [`gadget_disks`] and [`for_board`] check it.
#[must_use]
pub fn read_disk(host: &Host, name: &str) -> Option<GadgetDisk> {
    let block = host.sys.join("block").join(name);
    let usb = usb_device_dir(&block)?;
    let id = (hex(&usb, "idVendor")?, hex(&usb, "idProduct")?);
    let sectors: u64 = attr(&block, "size")?.parse().ok()?;
    let mut partitions: Vec<String> = fs::read_dir(&block)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|child| child.starts_with(name) && child.len() > name.len())
        .collect();
    partitions.sort();
    Some(GadgetDisk {
        name: name.to_string(),
        node: host.dev.join(name),
        size_bytes: sectors * 512,
        removable: attr(&block, "removable").as_deref() == Some("1"),
        port: usb.file_name()?.to_string_lossy().into_owned(),
        id,
        serial: attr(&usb, "serial").unwrap_or_default(),
        partitions,
    })
}

/// Every whole disk on a USB device with one of the storage-gadget ids `gadget`.
#[must_use]
pub fn gadget_disks(host: &Host, gadget: &[Id]) -> Vec<GadgetDisk> {
    let mut found: Vec<GadgetDisk> = fs::read_dir(host.sys.join("block"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| read_disk(host, &entry.file_name().to_string_lossy()))
        .filter(|disk| gadget.contains(&disk.id))
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// The gadget disk of the board whose boot ROM was on `port` with serial `rom_serial`: on the same port, and its
/// serial ends with the boot ROM's. Only one may match.
pub fn for_board(
    host: &Host,
    gadget: &[Id],
    port: Option<&str>,
    rom_serial: &str,
) -> Result<Option<GadgetDisk>, String> {
    let matching: Vec<GadgetDisk> = gadget_disks(host, gadget)
        .into_iter()
        .filter(|disk| port.is_none_or(|port| disk.port == port))
        .filter(|disk| {
            !rom_serial.is_empty()
                && disk
                    .serial
                    .to_ascii_lowercase()
                    .ends_with(&rom_serial.to_ascii_lowercase())
        })
        .collect();
    match matching.len() {
        0 => Ok(None),
        1 => Ok(matching.into_iter().next()),
        _ => Err(format!(
            "{} storage gadgets match serial {rom_serial}: {}; unplug the others",
            matching.len(),
            matching
                .iter()
                .map(|disk| format!("{} on {}", disk.name, disk.port))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// The gadget disk a `/dev/disk/by-id/…` link (or a bare by-id name) points at. Refused when it is not a whole
/// disk of a storage gadget.
pub fn by_id(host: &Host, gadget: &[Id], link: &str) -> Result<GadgetDisk, String> {
    let path = if link.contains('/') {
        PathBuf::from(link)
    } else {
        host.dev.join("disk/by-id").join(link)
    };
    let target = fs::canonicalize(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{} names no device", path.display()))?;
    let disk = read_disk(host, &name).ok_or_else(|| {
        format!(
            "{} is {name}, which is not a whole disk on a USB device",
            path.display()
        )
    })?;
    if !gadget.contains(&disk.id) {
        return Err(format!(
            "{} is {name} on a {:04x}:{:04x} USB device, not a board's storage gadget; Atlas writes only a gadget it can tie to a board",
            path.display(),
            disk.id.0,
            disk.id.1
        ));
    }
    Ok(disk)
}

/// The mount points of the disk's nodes (its own and its partitions'), from the mount table.
///
/// # Errors
///
/// The table cannot be read: a mounted disk would look like one that is not.
pub fn mounts(host: &Host, disk: &GadgetDisk) -> Result<Vec<String>, String> {
    let mut nodes = vec![format!("/dev/{}", disk.name)];
    nodes.extend(disk.partitions.iter().map(|part| format!("/dev/{part}")));
    let table = fs::read_to_string(&host.mountinfo)
        .map_err(|error| format!("{}: {error}", host.mountinfo.display()))?;
    let mut points: Vec<String> = table
        .lines()
        .filter_map(|line| {
            let (left, right) = line.split_once(" - ")?;
            let point = left.split_whitespace().nth(4)?;
            let source = right.split_whitespace().nth(1)?;
            nodes
                .iter()
                .any(|node| node == source)
                .then(|| point.to_string())
        })
        .collect();
    points.sort();
    points.dedup();
    Ok(points)
}

/// The hubs between the computer and the USB device at `location` (sysfs's `<bus>-<port>.<port>…`), one per tier,
/// as `<location> <vid>:<pid>`: a board lost behind a deep chain is told apart from one that never came back.
#[must_use]
pub fn hub_chain(host: &Host, location: &str) -> String {
    let Some((bus, ports)) = location.split_once('-') else {
        return format!("port {location}");
    };
    let ports: Vec<&str> = ports.split('.').collect();
    let mut hubs = Vec::new();
    for tier in 1..ports.len() {
        let hub = format!("{bus}-{}", ports[..tier].join("."));
        let dir = host.sys.join("bus/usb/devices").join(&hub);
        let id = |name: &str| {
            fs::read_to_string(dir.join(name))
                .map_or_else(|_| "?".to_string(), |text| text.trim().to_string())
        };
        hubs.push(format!("{hub} {}:{}", id("idVendor"), id("idProduct")));
    }
    match hubs.len() {
        0 => format!("port {location}, on the computer's own port"),
        count => format!(
            "port {location}, behind {count} hub{}: {}",
            if count == 1 { "" } else { "s" },
            hubs.join(", ")
        ),
    }
}
