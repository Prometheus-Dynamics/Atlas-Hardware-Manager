//! The real drivers and the computer's own links: what the app looks at outside the simulated
//! mode.
//!
//! What is wired, and how each driver is given its links:
//!
//! - Removable disks ([`atlas_driver_disk::DiskDriver`], reading the kernel's list) on one
//!   `LocalDisk` link.
//! - Espressif USB-serial boards ([`atlas_driver_espressif::EspressifDriver`], passive sysfs
//!   enumeration, never opening or resetting serial ports during scans) on one `UsbSerial` link.
//!   Strict vendor `303a` by default, with optional exact `vid:pid:serial` opt-ins via
//!   `ATLAS_ESP_ALLOW_USB` (comma separated).
//! - The robot's own devices ([`atlas_robot::drivers`]: controller, radio, SystemCore) on one
//!   `Ethernet` link. They look only at the robot networks of the teams the inventory's robots
//!   name ([`TeamList`]), so with no robot nothing is probed.
//! - Orion nodes ([`atlas_board::BoardDriver`]) on the same `Ethernet` link, at the addresses in
//!   `ATLAS_ORION_ADDRESSES` (comma separated, `orion+tcp://host:port`). The driver takes its
//!   addresses from its caller: Orion's discovery is in its pinned tree but Atlas does not read it
//!   yet, so there is nothing to find a running board by; an address that is not an Orion address
//!   is left out and said in the log.
//!
//! - On Linux, Raspberry Pi boot ROMs ([`atlas_rpi::RpiDriver`]) on one `UsbBoot` link, with the
//!   boot ROM ids `atlas flash` uses (the catalog's `download` ids of the Broadcom SoCs,
//!   [`atlas_gadget_linux::ids`]). A board found there is flashed through the Lemnos flasher, as
//!   `atlas flash` does ([`crate::flash::LemnosRom`]); with no flasher on this computer the flash
//!   is refused, saying where to get one ([`crate::flash::NoFlasherRom`]).
//!
//! What is not wired, and why: the other boot ROM drivers (maskrom, burn, FEL). Each is built
//! from the USB ids it serves, and the embedded catalog lists a board's USB ids without saying
//! which loader family serves each one. That mapping is data the catalog has to carry; writing
//! vendor numbers here would put chip knowledge in the app. They join when it does.
//!
//! This mode has never been run by the item that wrote it (it would look at the bench's own
//! disks and network): it is compiled, and [`TeamList`] and the address list are unit-tested.

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use atlas_board::BoardDriver;
use atlas_board::discovery::AddressSource;
use atlas_driver_disk::DiskDriver;
use atlas_driver_espressif::EspressifDriver;
use atlas_espressif::UsbFilter;
use atlas_inventory::Inventory;
use atlas_robot::{HttpReach, Teams};
use atlas_session::{RealPause, Seed, Sessions};
use atlas_types::{Link, LinkId, LinkKind};
use orion::Address;

use crate::core::Parts;

/// The one network link of the real mode.
pub const NETWORK_LINK: &str = "network";
/// The one USB-NCM network link of the real mode (`serial-hash-v1` boards).
pub const USB_NETWORK_LINK: &str = "usb-network";
/// The one removable-disk link of the real mode.
pub const DISK_LINK: &str = "disks";
/// The one USB-serial link of the real mode.
pub const USB_SERIAL_LINK: &str = "usb-serial";
/// The one USB boot link of the real mode.
pub const USB_BOOT_LINK: &str = "usb-boot";

/// Orion's mDNS service type (`crates/comm/discovery/src/advert.rs`).
const ORION_MDNS_SERVICE: &str = "_orion._tcp.local.";

/// Automatically discovers USB-NCM boards using the host's local IPv4 interfaces and the built-in
/// `serial-hash-v1` addressing scheme (`172.31.0.0/16` `/29`, board at `.1`, peer port `9200`).
/// Works identically on Linux, macOS, and Windows with zero manual IP math.
#[derive(Debug)]
struct UsbNetDiscovery {
    scheme: atlas_first_flash::Scheme,
}

impl UsbNetDiscovery {
    fn built_in() -> Option<Self> {
        atlas_first_flash::Scheme::built_in()
            .ok()
            .map(|scheme| Self { scheme })
    }
}

impl AddressSource for UsbNetDiscovery {
    fn addresses_on(&self, link: &Link) -> Vec<Address> {
        if link.kind != LinkKind::UsbNetwork {
            return Vec::new();
        }
        let Ok(interfaces) = if_addrs::get_if_addrs() else {
            return Vec::new();
        };
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        let mut push_peer = |peer: Address| {
            let key = peer.to_string();
            if seen.insert(key) {
                out.push(peer);
            }
        };
        for iface in interfaces {
            let if_addrs::IfAddr::V4(v4) = iface.addr else {
                continue;
            };
            if let Some(peer) = self.scheme.board_peer_for_host_ip(v4.ip, v4.netmask) {
                push_peer(peer);
                continue;
            }
            // SystemCore USB gadget uses 172.27.0.1/24 (Linux/macOS) or 172.26.0.1/24 (Windows).
            let octets = v4.ip.octets();
            if (octets[0] == 172 && (octets[1] == 27 || octets[1] == 26) && octets[2] == 0)
                && let Ok(peer) =
                    format!("orion+tcp://172.{}.0.1:9200", octets[1]).parse::<Address>()
            {
                push_peer(peer);
                continue;
            }
            // Point-to-point /30 USB gadget subnet (e.g. 10.42.x.2/30 -> board at 10.42.x.1:9200).
            if octets[0] == 10
                && octets[1] == 42
                && v4.netmask.octets() == [255, 255, 255, 252]
                && octets[3] % 4 == 2
                && let Ok(peer) = format!(
                    "orion+tcp://{}.{}.{}.{}:9200",
                    octets[0],
                    octets[1],
                    octets[2],
                    octets[3] - 1
                )
                .parse::<Address>()
            {
                push_peer(peer);
            }
        }
        out
    }
}

/// Automatically discovers Orion nodes announced over mDNS (`_orion._tcp.local.`) on the local
/// network. Keeps a background browse thread and serves currently-resolved addresses on
/// `LinkKind::Ethernet`.
struct MdnsDiscovery {
    peers: Arc<Mutex<BTreeMap<String, Address>>>,
    _daemon: mdns_sd::ServiceDaemon,
}

impl std::fmt::Debug for MdnsDiscovery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MdnsDiscovery").finish_non_exhaustive()
    }
}

impl MdnsDiscovery {
    fn start() -> Result<Self, String> {
        let daemon = mdns_sd::ServiceDaemon::new().map_err(|e| format!("mDNS daemon: {e}"))?;
        let receiver = daemon
            .browse(ORION_MDNS_SERVICE)
            .map_err(|e| format!("mDNS browse {ORION_MDNS_SERVICE}: {e}"))?;
        let peers: Arc<Mutex<BTreeMap<String, Address>>> = Arc::new(Mutex::new(BTreeMap::new()));
        let store = Arc::clone(&peers);
        std::thread::Builder::new()
            .name("atlas-mdns-browse".into())
            .spawn(move || {
                while let Ok(event) = receiver.recv() {
                    match event {
                        mdns_sd::ServiceEvent::ServiceResolved(info) => {
                            let port = info.get_port();
                            if port == 0 {
                                continue;
                            }
                            // Prefer non-loopback IPv4, then non-loopback IPv6, and fall back to
                            // loopback 127.0.0.1 so local `helios-sim` peers announced over mDNS
                            // are auto-discovered as real Orion devices.
                            let ip = pick_mdns_ip(
                                info.get_addresses().iter().map(|addr| addr.to_ip_addr()),
                            );
                            if let Some(ip) = ip {
                                let formatted = match ip {
                                    IpAddr::V4(v4) => format!("orion+tcp://{v4}:{port}"),
                                    IpAddr::V6(v6) => format!("orion+tcp://[{v6}]:{port}"),
                                };
                                if let Ok(address) = formatted.parse::<Address>() {
                                    store
                                        .lock()
                                        .unwrap_or_else(|e| e.into_inner())
                                        .insert(info.get_fullname().to_owned(), address);
                                }
                            }
                        }
                        mdns_sd::ServiceEvent::ServiceRemoved(_, fullname) => {
                            store
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .remove(&fullname);
                        }
                        _ => {}
                    }
                }
            })
            .map_err(|e| format!("mDNS browse thread: {e}"))?;
        Ok(Self {
            peers,
            _daemon: daemon,
        })
    }
}

impl AddressSource for MdnsDiscovery {
    fn addresses_on(&self, link: &Link) -> Vec<Address> {
        if link.kind != LinkKind::Ethernet {
            return Vec::new();
        }
        self.peers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect()
    }
}

/// Selects the best IP address from an mDNS `_orion._tcp.local.` service record:
/// non-loopback IPv4 first, then non-loopback IPv6, falling back to loopback IPv4 (`127.0.0.1`)
/// when only loopback addresses exist (e.g., locally launched `helios-sim` instances).
fn pick_mdns_ip(addrs: impl IntoIterator<Item = IpAddr>) -> Option<IpAddr> {
    let list: Vec<IpAddr> = addrs.into_iter().collect();
    list.iter()
        .copied()
        .find(|ip| matches!(ip, IpAddr::V4(v4) if !v4.is_loopback()))
        .or_else(|| list.iter().copied().find(|ip| !ip.is_loopback()))
        .or_else(|| {
            list.iter()
                .copied()
                .find(|ip| matches!(ip, IpAddr::V4(v4) if v4.is_loopback()))
        })
}

/// Discovers local `helios-sim` virtual camera Orion nodes from both Atlas-spawned instances
/// and `${XDG_RUNTIME_DIR:-/tmp}/helios-sim/*.json` (ignoring dead PIDs).
#[derive(Debug)]
struct LocalVirtualDiscovery {
    sim_cams: crate::sim_cam::SimCamManager,
    runtime_dir: Option<std::path::PathBuf>,
}

impl LocalVirtualDiscovery {
    fn new(sim_cams: crate::sim_cam::SimCamManager) -> Self {
        Self {
            sim_cams,
            runtime_dir: None,
        }
    }

    #[cfg(test)]
    fn with_dir(sim_cams: crate::sim_cam::SimCamManager, dir: std::path::PathBuf) -> Self {
        Self {
            sim_cams,
            runtime_dir: Some(dir),
        }
    }
}

impl AddressSource for LocalVirtualDiscovery {
    fn addresses_on(&self, link: &Link) -> Vec<Address> {
        if link.kind != LinkKind::Ethernet {
            return Vec::new();
        }
        if let Some(dir) = &self.runtime_dir {
            let mut seen = BTreeSet::new();
            let mut out = Vec::new();
            for addr in self.sim_cams.owned_orion_addresses() {
                if seen.insert(addr.to_string()) {
                    out.push(addr);
                }
            }
            for entry in crate::sim_cam::scan_discovery_dir(dir) {
                if let Ok(addr) = entry.orion_addr.parse::<Address>()
                    && seen.insert(addr.to_string())
                {
                    out.push(addr);
                }
            }
            return out;
        }
        crate::sim_cam::discover_orion_addresses(Some(&self.sim_cams))
    }
}

/// The team numbers the robot drivers look for. The core keeps it equal to the teams of the
/// inventory's robots; the drivers read it on every round.
#[derive(Clone, Debug, Default)]
pub struct TeamList {
    teams: Arc<Mutex<BTreeSet<u16>>>,
}

impl TeamList {
    /// Takes the teams of the inventory's robots. A team that is not a number is not a robot
    /// network to look at, and is left out.
    pub fn follow(&self, inventory: &Inventory) {
        let teams = inventory
            .robots()
            .iter()
            .filter_map(|robot| robot.team.as_deref()?.trim().parse::<u16>().ok())
            .filter(|team| (1..=atlas_robot::MAX_TEAM).contains(team))
            .collect();
        *self.teams.lock().unwrap_or_else(|error| error.into_inner()) = teams;
    }
}

impl Teams for TeamList {
    fn teams(&self) -> BTreeSet<u16> {
        self.teams
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }
}

/// The seeds in a comma-separated list of Orion addresses, and the entries that are not one.
#[must_use]
pub fn seeds_from(list: &str, link: &LinkId) -> (Vec<Seed>, Vec<String>) {
    let mut seeds = Vec::new();
    let mut refused = Vec::new();
    for entry in list
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
    {
        match Seed::new(link.clone(), entry) {
            Ok(seed) => seeds.push(seed),
            Err(reason) => refused.push(format!("{entry}: {reason}")),
        }
    }
    (seeds, refused)
}

/// The Espressif USB-serial filter from a comma-separated list of exact `vid:pid:serial` allowlist
/// entries, and any entries that were refused (never allows blank or wildcard serials). The CLI builds the
/// same ([`UsbFilter::from_allow_list`]).
#[must_use]
pub fn espressif_filter_from(list: &str) -> (UsbFilter, Vec<String>) {
    UsbFilter::from_allow_list(list)
}

/// The app's parts for the real mode, and what could not be used (for the log).
#[must_use]
pub fn real(teams: &TeamList) -> (Parts, Vec<String>) {
    let flasher = lemnos_flasher_dir();
    real_with_lemnos_flasher(teams, flasher.as_deref().map_err(String::as_str))
}

/// The app's parts for the real mode. Raspberry Pi USB boot flashing goes through the Lemnos RAM flasher in the boot
/// set folder `lemnos_flasher` (`system.flash/1` over Orion, D6), or is refused in its words that say why there is none.
#[must_use]
pub fn real_with_lemnos_flasher(
    teams: &TeamList,
    lemnos_flasher: Result<&std::path::Path, &str>,
) -> (Parts, Vec<String>) {
    let mut parts = Parts::default();
    let network = LinkId::new(NETWORK_LINK);
    parts.links.push(Link {
        id: LinkId::new(USB_NETWORK_LINK),
        kind: LinkKind::UsbNetwork,
        label: "USB network".into(),
    });
    parts.links.push(Link {
        id: network.clone(),
        kind: LinkKind::Ethernet,
        label: "Network".into(),
    });
    parts.links.push(Link {
        id: LinkId::new(DISK_LINK),
        kind: LinkKind::LocalDisk,
        label: "card reader".into(),
    });
    parts.links.push(Link {
        id: LinkId::new(USB_SERIAL_LINK),
        kind: LinkKind::UsbSerial,
        label: "USB serial".into(),
    });
    parts.registry.register(Arc::new(DiskDriver::sysfs()));
    let (esp_filter, mut refused) = espressif_filter_from(&atlas_espressif::port::allow_list());
    // A port whose board says hello over Orion is that board's device (src/mcu.rs), not a plain port here.
    let seen = Arc::clone(&parts.ports_seen);
    parts.registry.register(Arc::new(
        EspressifDriver::sysfs(esp_filter.clone())
            .skipping(Arc::new(move |path| seen.serving_a_device(path))),
    ));
    parts.esp = Some(crate::esp::EspBackend::real(esp_filter));
    // The microcontrollers on the USB serial ports, found by their hello (src/mcu.rs). Orion opens no port
    // another program has open.
    parts.device_ports = Some(microcontroller_ports());
    for driver in atlas_robot::drivers(Arc::new(HttpReach::new()), Arc::new(teams.clone())) {
        parts.registry.register(driver);
    }
    let list = std::env::var("ATLAS_ORION_ADDRESSES").unwrap_or_default();
    let (seeds, orion_refused) = seeds_from(&list, &network);
    refused.extend(orion_refused);
    let mut sources: Vec<Arc<dyn AddressSource>> = Vec::new();
    if let Some(usb_net) = UsbNetDiscovery::built_in() {
        sources.push(Arc::new(usb_net));
    }
    sources.push(Arc::new(LocalVirtualDiscovery::new(parts.sim_cams.clone())));
    if std::env::var_os("ATLAS_DISABLE_MDNS").is_none() {
        match MdnsDiscovery::start() {
            Ok(mdns) => sources.push(Arc::new(mdns)),
            Err(reason) => refused.push(format!("mDNS discovery: {reason}")),
        }
    }
    // Only the flash run should keep a session with a RAM flasher. Its key
    // would otherwise pin the installed board's address for the life of the app.
    let sessions = Arc::new(inventory_sessions());
    // The local server's microcontrollers are devices on the USB serial link (src/mcu.rs).
    let host = Arc::new(atlas_board::DeviceHost::new(LinkId::new(USB_SERIAL_LINK)));
    parts.registry.register(Arc::new(
        BoardDriver::with_sources(seeds, sources, sessions.clone()).hosting(Arc::clone(&host)),
    ));
    parts.device_host = Some(host);
    parts.sessions = Some(sessions);
    let mut unused = refused;
    if let Err(reason) = rpi_boards(&mut parts, lemnos_flasher) {
        unused.push(reason);
    }
    (parts, unused)
}

#[cfg(not(target_os = "linux"))]
fn microcontroller_ports() -> orion::local_server::PortSource {
    orion::local_server::PortSource::Usb
}

// A board with USB networking can also export its console as ttyACM. Even opening
// that port for a passive listen sends USB control requests to the board. Leave
// these consoles alone, including while a different device is being flashed.
#[cfg(target_os = "linux")]
fn microcontroller_ports() -> orion::local_server::PortSource {
    orion::local_server::PortSource::Listed(Arc::new(|| {
        orion_serial_ports::list::usb_ports()
            .into_iter()
            .filter(|port| {
                port.path.file_name().is_some_and(|name| {
                    let tty = std::path::Path::new("/sys/class/tty")
                        .join(name)
                        .join("device");
                    tty.canonicalize()
                        .is_ok_and(|interface| !network_console(&interface))
                })
            })
            .collect()
    }))
}

#[cfg(target_os = "linux")]
fn network_console(interface: &std::path::Path) -> bool {
    // Only inspect sibling interfaces on the very same composite device.
    let Some(device) = interface.parent() else {
        return false;
    };
    std::fs::read_dir(device)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            if !entry.file_name().as_encoded_bytes().contains(&b':') {
                return false;
            }
            let path = entry.path();
            // ECM and NCM descriptors are visible before a driver creates net/.
            let class = |field: &str| {
                std::fs::read_to_string(path.join(field))
                    .ok()
                    .and_then(|s| u8::from_str_radix(s.trim(), 16).ok())
            };
            path.join("net").is_dir()
                || (class("bInterfaceClass") == Some(0x02)
                    && matches!(class("bInterfaceSubClass"), Some(0x06 | 0x0d)))
        })
}

#[cfg(all(target_os = "linux", test))]
#[test]
fn a_network_boards_console_is_not_a_microcontroller_on_the_next_port() {
    let hub = tempfile::tempdir().unwrap();
    let console = hub.path().join("1-4.2/1-4.2:1.3");
    let mcu = hub.path().join("1-4.1/1-4.1:1.0");
    std::fs::create_dir_all(&console).unwrap();
    std::fs::create_dir_all(&mcu).unwrap();
    let net = hub.path().join("1-4.2/1-4.2:1.1");
    std::fs::create_dir_all(&net).unwrap();
    std::fs::write(net.join("bInterfaceClass"), "02").unwrap();
    std::fs::write(net.join("bInterfaceSubClass"), "0d").unwrap();
    assert!(network_console(&console));
    std::fs::write(net.join("bInterfaceSubClass"), "02").unwrap();
    assert!(!network_console(&console));
    std::fs::create_dir(net.join("net")).unwrap();
    assert!(network_console(&console));
    assert!(!network_console(&mcu));
}

fn inventory_sessions() -> Sessions {
    Sessions::new(Arc::new(RealPause)).with_hello_filter(inventory_peer)
}

fn inventory_peer(node: &orion::node::Node) -> bool {
    node.state() != Some(atlas_first_flash::FLASHER_STATE)
}

/// The Lemnos flasher's folder: the one `ATLAS_LEMNOS_FLASHER_DIR` names, else the one the app came with
/// ([`atlas_first_flash::find_flasher`]).
fn lemnos_flasher_dir() -> Result<std::path::PathBuf, String> {
    if let Some(named) =
        std::env::var_os(atlas_first_flash::FLASHER_DIR_VAR).filter(|v| !v.is_empty())
    {
        return Ok(std::path::PathBuf::from(named));
    }
    atlas_first_flash::find_flasher(None, &atlas_first_flash::flasher_places())
}

/// Opens a Lemnos RAM flasher boot set folder: either unpacked (`2712/bootcode5.bin`, `boot.img`,
/// `config.txt`) or with Raspberry Pi's packed `bootfiles.bin` tar alongside `boot.img` and
/// `config.txt`.
fn open_lemnos_boot_set(dir: &std::path::Path) -> Result<atlas_rpiboot::BootFiles, String> {
    if !dir.join("2712/bootcode5.bin").is_file() && dir.join("bootfiles.bin").is_file() {
        let mut files = std::collections::BTreeMap::new();
        for name in ["boot.img", "config.txt"] {
            let path = dir.join(name);
            let bytes = std::fs::read(&path)
                .map_err(|error| format!("reading {}: {error}", path.display()))?;
            files.insert(name.to_owned(), bytes);
        }
        let archive_path = dir.join("bootfiles.bin");
        let archive_bytes = std::fs::read(&archive_path)
            .map_err(|error| format!("reading {}: {error}", archive_path.display()))?;
        for (name, bytes) in atlas_gadget_linux::usbboot::unpack(&archive_bytes)? {
            files.insert(name, bytes);
        }
        return Ok(atlas_rpiboot::BootFiles::in_memory(files));
    }
    atlas_rpiboot::BootFiles::open(dir).map_err(|error| error.to_string())
}

/// The Raspberry Pi boot ROMs on USB: flashed through the Lemnos RAM flasher over Orion
/// (`atlas-first-flash`, D6), or refused when this computer has no flasher
/// ([`crate::flash::NoFlasherRom`]).
///
/// # Errors
///
/// Why they are left out: the Lemnos flasher's boot set cannot be read.
fn rpi_boards(
    parts: &mut Parts,
    lemnos_flasher: Result<&std::path::Path, &str>,
) -> Result<(), String> {
    use atlas_gadget_linux::ids::Ids;

    let left_out = |why: String| format!("USB boot ROM: {why}");
    let catalog = atlas_catalog::embedded();
    let ids = Ids::from_catalog(catalog);
    let boot_roms = ids
        .roms
        .iter()
        .map(|&(vendor, product, chip)| atlas_rpi::BootRom {
            usb: atlas_usb::UsbId { vendor, product },
            chip,
            model: rom_model(chip),
        })
        .collect();
    let bus: Arc<dyn atlas_usb::UsbBus> = Arc::new(atlas_usb::NusbBus::new());

    let why = match lemnos_flasher {
        Ok(dir) => {
            let boot_files = Arc::new(open_lemnos_boot_set(dir).map_err(left_out)?);
            let scheme = atlas_first_flash::Scheme::built_in().map_err(left_out)?;
            let driver = Arc::new(atlas_rpi::RpiDriver::new(
                Arc::clone(&bus),
                atlas_rpi::RpiConfig {
                    boot_roms,
                    settings: atlas_rpiboot::BootSettings::default(),
                    flasher: Some(boot_files),
                },
            ));
            parts.links.push(Link {
                id: LinkId::new(USB_BOOT_LINK),
                kind: LinkKind::UsbBoot,
                label: "USB".into(),
            });
            parts
                .registry
                .register(Arc::clone(&driver) as Arc<dyn atlas_driver::Driver>);
            // A RAM flasher has a temporary key. Never share its monitor between flash runs.
            let seen = Arc::clone(&parts.seen_boards);
            parts.roms.push(Arc::new(crate::flash::LemnosRom::new(
            move || Arc::new(crate::flash::usb_start::UsbLoader::new(Arc::clone(&driver), scheme)),
            move || crate::flash::usb_start::UsbReach::new(scheme),
            format!(
                "the Lemnos RAM flasher boot set ({}), over the board's USB boot ROM",
                dir.display()
            ),
            "Lemnos system.flash/1 over Orion: the image is streamed, written and verified on the board".into(),
            "The flash starts the Lemnos RAM flasher, streams the image to system.flash/1 over Orion and verifies it on the board, then restarts the board and waits for it to run the new slot.".into(),
            move || {
                Arc::new(crate::flash::LemnosSlotWatch::new(
                    Arc::clone(&seen),
                    Some(scheme),
                    atlas_gadget_flash::GADGET_WAIT,
                    std::time::Duration::from_millis(500),
                ))
            },
        )));
            return Ok(());
        }
        Err(why) => why,
    };

    parts.links.push(Link {
        id: LinkId::new(USB_BOOT_LINK),
        kind: LinkKind::UsbBoot,
        label: "USB".into(),
    });
    // A board in its boot ROM still shows; a flash of it is refused before anything is sent.
    parts.registry.register(Arc::new(atlas_rpi::RpiDriver::new(
        bus,
        atlas_rpi::RpiConfig {
            boot_roms,
            settings: atlas_rpiboot::BootSettings::default(),
            flasher: None,
        },
    )));
    parts.roms.push(Arc::new(crate::flash::NoFlasherRom::new(
        atlas_rpi::FAMILY,
        "USB boot ROM",
        format!("{why}, then start Atlas again"),
    )));
    Ok(())
}

/// Generic silicon boot-ROM USB IDs (such as Broadcom `0a5c:2712`) are shared across many
/// distinct products (e.g., controllers, cameras, and dev boards). Never guess a specific board
/// name from a boot-ROM USB ID; always label it by chip family so the user selects the right
/// target image explicitly.
fn rom_model(chip: atlas_rpiboot::Chip) -> String {
    format!("Bootloader Device ({})", chip.label())
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_inventory::Robot;

    #[test]
    fn discovery_uses_the_signed_state_instead_of_the_name() {
        use orion::node::{Fact, Node};
        for state in ["flasher", "recovery", "running", ""] {
            let node = Node {
                name: if state == "flasher" {
                    "temporary"
                } else {
                    "flasher"
                }
                .into(),
                cluster: String::new(),
                public_key: [1; 32],
                fingerprint: String::new(),
                revision: 1,
                time_ms: 0,
                facts: if state.is_empty() {
                    vec![]
                } else {
                    vec![Fact {
                        name: "state".into(),
                        ty: 4,
                        value: state.as_bytes().to_vec(),
                    }]
                },
            };
            assert_eq!(inventory_peer(&node), state != "flasher");
        }
    }

    /// With no Lemnos flasher on the computer, a Raspberry Pi board in its boot ROM still shows, and a
    /// flash of it is refused at its first step: nothing else writes the disk instead.
    #[test]
    fn with_no_lemnos_flasher_the_boot_rom_shows_and_its_flash_is_refused() {
        let (parts, unused) =
            real_with_lemnos_flasher(&TeamList::default(), Err("no Lemnos flasher here"));
        assert!(unused.is_empty(), "{unused:?}");
        let family = atlas_types::Family::new(atlas_rpi::FAMILY);
        assert!(
            parts
                .registry
                .resolve(&family, &LinkKind::UsbBoot)
                .is_some()
        );
        assert!(
            parts
                .links
                .iter()
                .any(|link| link.id == LinkId::new(USB_BOOT_LINK) && link.kind == LinkKind::UsbBoot)
        );
        let rom = parts
            .roms
            .iter()
            .find(|rom| rom.family() == atlas_rpi::FAMILY)
            .expect("a boot ROM for the Raspberry Pi family");
        assert!(rom.flasher().is_none(), "nothing writes the image");
        let words = rom.note().expect("its refusal");
        assert!(words.contains("no Lemnos flasher here"), "{words}");
        // Every Broadcom boot ROM the catalog names is recognised.
        let catalog = atlas_catalog::embedded();
        assert!(
            !atlas_gadget_linux::ids::Ids::from_catalog(catalog)
                .roms
                .is_empty()
        );
        // Generic silicon boot-ROM USB IDs must never guess a specific board/product name.
        assert_eq!(
            rom_model(atlas_rpiboot::Chip::Bcm2712),
            "Bootloader Device (BCM2712)"
        );
    }

    /// Minimal valid POSIX ustar archive with one regular file entry (for testing packed
    /// `bootfiles.bin` boot sets without adding a dev-dependency on `tar`).
    fn single_file_tar(name: &str, data: &[u8]) -> Vec<u8> {
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..108].copy_from_slice(b"0000644\0");
        header[108..116].copy_from_slice(b"0000000\0");
        header[116..124].copy_from_slice(b"0000000\0");
        let size = format!("{:011o}\0", data.len());
        header[124..136].copy_from_slice(size.as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0");
        header[148..156].copy_from_slice(b"        ");
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        let checksum: u32 = header.iter().map(|&b| u32::from(b)).sum();
        let sum = format!("{checksum:06o}\0 ");
        header[148..156].copy_from_slice(sum.as_bytes());

        let mut out = Vec::new();
        out.extend_from_slice(&header);
        out.extend_from_slice(data);
        let rem = data.len() % 512;
        if rem != 0 {
            out.resize(out.len() + (512 - rem), 0);
        }
        out.resize(out.len() + 1024, 0);
        out
    }

    /// When a Lemnos RAM flasher boot set is configured (either unpacked or packed with
    /// `bootfiles.bin`), the real mode registers `LemnosRom` (`atlas-first-flash`, D6
    /// `system.flash/1`) on the Raspberry Pi USB boot family.
    #[test]
    fn real_mode_with_lemnos_flasher_dir_registers_d6_first_flash() {
        let dir = tempfile::tempdir().expect("tempdir");

        // Unpacked boot set (`2712/bootcode5.bin`, `boot.img`, `config.txt`).
        let unpacked = dir.path().join("unpacked");
        std::fs::create_dir_all(unpacked.join("2712")).unwrap();
        std::fs::write(unpacked.join("2712/bootcode5.bin"), b"stage2").unwrap();
        std::fs::write(unpacked.join("boot.img"), b"bootimg").unwrap();
        std::fs::write(unpacked.join("config.txt"), b"boot_ramdisk=1\n").unwrap();

        // Packed boot set (`bootfiles.bin` tar + `boot.img` + `config.txt`).
        let packed = dir.path().join("packed");
        std::fs::create_dir_all(&packed).unwrap();
        std::fs::write(
            packed.join("bootfiles.bin"),
            single_file_tar("2712/bootcode5.bin", b"stage2"),
        )
        .unwrap();
        std::fs::write(packed.join("boot.img"), b"bootimg").unwrap();
        std::fs::write(packed.join("config.txt"), b"boot_ramdisk=1\n").unwrap();

        for set in [&unpacked, &packed] {
            let (parts, unused) = real_with_lemnos_flasher(&TeamList::default(), Ok(set));
            assert!(unused.is_empty(), "{set:?}: {unused:?}");
            let family = atlas_types::Family::new(atlas_rpi::FAMILY);
            assert!(
                parts
                    .registry
                    .resolve(&family, &LinkKind::UsbBoot)
                    .is_some()
            );
            let rom = parts
                .roms
                .iter()
                .find(|rom| rom.family() == atlas_rpi::FAMILY)
                .expect("a Lemnos D6 boot ROM for the Raspberry Pi family");
            assert!(
                rom.flasher()
                    .as_deref()
                    .is_some_and(|text| text.contains("system.flash/1")),
                "unexpected flasher words: {:?}",
                rom.flasher()
            );
            assert!(
                rom.note()
                    .as_deref()
                    .is_some_and(|text| text.contains("Lemnos RAM flasher")),
                "unexpected note: {:?}",
                rom.note()
            );
        }

        // A missing boot set directory is reported cleanly in `unused`.
        let missing = dir.path().join("does-not-exist");
        let (parts, unused) = real_with_lemnos_flasher(&TeamList::default(), Ok(&missing));
        assert!(
            unused.iter().any(|line| line.contains("USB boot ROM")),
            "{unused:?}"
        );
        assert!(
            parts
                .roms
                .iter()
                .all(|rom| rom.family() != atlas_rpi::FAMILY)
        );
    }

    #[test]
    fn the_team_list_is_the_numbered_teams_of_the_inventorys_robots() {
        let mut inventory = Inventory::new();
        for (name, team) in [
            ("a", Some("9999")),
            ("b", Some("no number")),
            ("c", None),
            ("d", Some("0")),
        ] {
            inventory.put_robot(Robot {
                name: name.into(),
                team: team.map(str::to_string),
                notes: None,
            });
        }
        let teams = TeamList::default();
        assert!(teams.teams().is_empty());
        teams.follow(&inventory);
        assert_eq!(teams.teams(), BTreeSet::from([9999]));
        inventory.remove_robot("a");
        teams.follow(&inventory);
        assert!(teams.teams().is_empty());
    }

    #[test]
    fn an_address_list_gives_its_orion_addresses_and_names_what_is_not_one() {
        let link = LinkId::new(NETWORK_LINK);
        let (seeds, refused) = seeds_from(" orion+tcp://10.0.0.2:9200, ,nonsense ", &link);
        assert_eq!(seeds.len(), 1);
        assert_eq!(seeds[0].link, link);
        assert_eq!(refused.len(), 1);
        assert!(refused[0].starts_with("nonsense: "), "{refused:?}");
        assert_eq!(seeds_from("", &link), (Vec::new(), Vec::new()));
    }

    #[test]
    fn espressif_allow_list_accepts_exact_entries_and_refuses_wildcards() {
        let (empty_filter, empty_refused) = espressif_filter_from("");
        assert_eq!(empty_filter, UsbFilter::espressif_only());
        assert!(empty_refused.is_empty());

        let (filter, refused) = espressif_filter_from(" 1a86:55d3:BRIDGE1 , 1a86:55d3:* , bogus ");
        assert_eq!(filter.exact.len(), 1);
        assert_eq!(filter.exact[0].serial, "BRIDGE1");
        assert_eq!(refused.len(), 2);
    }

    #[test]
    fn real_mode_registers_espressif_driver_on_usb_serial_link() {
        let teams = TeamList::default();
        let (parts, _) = real(&teams);
        assert!(
            parts
                .links
                .iter()
                .any(|link| link.kind == LinkKind::UsbSerial && link.id.as_str() == USB_SERIAL_LINK)
        );
        let usb_serial_drivers = parts.registry.for_link(&LinkKind::UsbSerial);
        assert!(
            usb_serial_drivers
                .iter()
                .any(|driver| driver.manifest().family.as_str() == atlas_driver_espressif::FAMILY)
        );
    }

    #[test]
    fn mdns_ip_picker_prefers_non_loopback_and_falls_back_to_loopback_v4() {
        use std::net::{Ipv4Addr, Ipv6Addr};
        let lo4 = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let lan4 = IpAddr::V4(Ipv4Addr::new(10, 12, 34, 11));
        let lo6 = IpAddr::V6(Ipv6Addr::LOCALHOST);
        assert_eq!(pick_mdns_ip([lo4, lan4]), Some(lan4));
        assert_eq!(pick_mdns_ip([lo6, lo4]), Some(lo4));
        assert_eq!(pick_mdns_ip([lo6]), None);
    }

    #[test]
    fn local_virtual_discovery_returns_live_sim_addresses_on_ethernet_only() {
        let dir = tempfile::tempdir().unwrap();
        let entry = serde_json::json!({
            "name": "sim-1",
            "serial": "s1",
            "pid": std::process::id(),
            "orion_addr": "orion+tcp://127.0.0.1:19210",
            "http_url": "http://127.0.0.1:15810",
            "sim_url": "http://127.0.0.1:15811",
            "config": {}
        });
        std::fs::write(dir.path().join("sim-1.json"), entry.to_string()).unwrap();

        let src = LocalVirtualDiscovery::with_dir(
            crate::sim_cam::SimCamManager::new(),
            dir.path().to_path_buf(),
        );
        let eth = Link {
            id: LinkId::new(NETWORK_LINK),
            kind: LinkKind::Ethernet,
            label: "Network".into(),
        };
        let usb = Link {
            id: LinkId::new(USB_NETWORK_LINK),
            kind: LinkKind::UsbNetwork,
            label: "USB".into(),
        };
        let found = src.addresses_on(&eth);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].to_string(), "orion+tcp://127.0.0.1:19210");
        assert!(src.addresses_on(&usb).is_empty());
    }
}
