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
//!   [`atlas_gadget_linux::ids`]). A board found there is flashed the storage-gadget way, by the
//!   host `atlas flash` runs on ([`atlas_gadget_linux::host::LinuxGadgets`]): its boot files are
//!   fetched once into the user's cache, its disk is written as the logged-in user (Atlas's udev
//!   rule), its console restarts it, and its first boot is the scan seeing it run the slot
//!   ([`crate::flash::SeenBoards`]).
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
use atlas_espressif::{AllowUsbEntry, UsbFilter};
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
                            // Prefer IPv4 addresses for direct TCP reachability.
                            let ip = info
                                .get_addresses()
                                .iter()
                                .find_map(|addr| match addr.to_ip_addr() {
                                    IpAddr::V4(v4) if !v4.is_loopback() => Some(IpAddr::V4(v4)),
                                    _ => None,
                                })
                                .or_else(|| {
                                    info.get_addresses().iter().find_map(|addr| {
                                        let ip = addr.to_ip_addr();
                                        (!ip.is_loopback()).then_some(ip)
                                    })
                                });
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
/// entries, and any entries that were refused (never allows blank or wildcard serials).
#[must_use]
pub fn espressif_filter_from(list: &str) -> (UsbFilter, Vec<String>) {
    let mut filter = UsbFilter::espressif_only();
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
            Err(error) => refused.push(format!("ATLAS_ESP_ALLOW_USB {entry}: {error}")),
        }
    }
    (filter, refused)
}

/// The app's parts for the real mode, and what could not be used (for the log).
#[must_use]
pub fn real(teams: &TeamList) -> (Parts, Vec<String>) {
    #[cfg(target_os = "linux")]
    let lemnos_dir = lemnos_flasher_dir();
    #[cfg(not(target_os = "linux"))]
    let lemnos_dir: Option<std::path::PathBuf> = None;
    real_with_lemnos_flasher(teams, lemnos_dir.as_deref())
}

/// The app's parts for the real mode, optionally pointing Raspberry Pi USB boot flashing at a
/// Lemnos RAM flasher boot set directory (`system.flash/1` over Orion, D6).
#[must_use]
pub fn real_with_lemnos_flasher(
    teams: &TeamList,
    lemnos_flasher: Option<&std::path::Path>,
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
    let default_allow = "1a86:55d3:5CF7193675";
    let env_allow = std::env::var("ATLAS_ESP_ALLOW_USB").unwrap_or_default();
    let allow_list = if env_allow.trim().is_empty() {
        default_allow.to_owned()
    } else {
        format!("{default_allow},{env_allow}")
    };
    let (esp_filter, mut refused) = espressif_filter_from(&allow_list);
    // A port whose board says hello over Orion is that board's device (src/mcu.rs), not a plain port here.
    let seen = Arc::clone(&parts.ports_seen);
    parts.registry.register(Arc::new(
        EspressifDriver::sysfs(esp_filter.clone())
            .skipping(Arc::new(move |path| seen.serving_a_device(path))),
    ));
    parts.esp = Some(crate::esp::EspBackend::real(esp_filter));
    // The microcontrollers on the USB serial ports, found by their hello (src/mcu.rs). Orion opens no port
    // another program has open.
    parts.device_ports = Some(orion::local_server::PortSource::Usb);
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
    if std::env::var_os("ATLAS_DISABLE_MDNS").is_none() {
        match MdnsDiscovery::start() {
            Ok(mdns) => sources.push(Arc::new(mdns)),
            Err(reason) => refused.push(format!("mDNS discovery: {reason}")),
        }
    }
    let sessions = Arc::new(Sessions::new(Arc::new(RealPause)));
    // The local server's microcontrollers are devices on the USB serial link (src/mcu.rs).
    let host = Arc::new(atlas_board::DeviceHost::new(LinkId::new(USB_SERIAL_LINK)));
    parts.registry.register(Arc::new(
        BoardDriver::with_sources(seeds, sources, sessions.clone()).hosting(Arc::clone(&host)),
    ));
    parts.device_host = Some(host);
    parts.sessions = Some(sessions);
    let mut unused = refused;
    #[cfg(target_os = "linux")]
    if let Err(reason) = rpi_boards(&mut parts, lemnos_flasher) {
        unused.push(reason);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = lemnos_flasher;
    (parts, unused)
}

/// Default packaged path for the Lemnos RAM flasher boot set on Linux.
#[cfg(target_os = "linux")]
const DEFAULT_LEMNOS_FLASHER_DIR: &str = "/usr/lib/atlas-hardware-manager/usbboot/lemnos-flasher";

/// Locates a Lemnos RAM flasher boot set directory when configured via `ATLAS_LEMNOS_FLASHER_DIR`
/// or installed at [`DEFAULT_LEMNOS_FLASHER_DIR`].
#[cfg(target_os = "linux")]
fn lemnos_flasher_dir() -> Option<std::path::PathBuf> {
    if let Some(env_dir) = std::env::var_os("ATLAS_LEMNOS_FLASHER_DIR").filter(|v| !v.is_empty()) {
        return Some(std::path::PathBuf::from(env_dir));
    }
    let default = std::path::PathBuf::from(DEFAULT_LEMNOS_FLASHER_DIR);
    default.is_dir().then_some(default)
}

/// Opens a Lemnos RAM flasher boot set folder: either unpacked (`2712/bootcode5.bin`, `boot.img`,
/// `config.txt`) or with Raspberry Pi's packed `bootfiles.bin` tar alongside `boot.img` and
/// `config.txt`.
#[cfg(target_os = "linux")]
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
/// (`atlas-first-flash`, D6) when a flasher boot set is configured, otherwise through the
/// storage-gadget host (`atlas-gadget-linux`, shared with `atlas flash`).
///
/// # Errors
///
/// Why they are left out: unreadable Lemnos flasher boot set, no cache for the storage gadget's
/// boot files, or no HTTP client to fetch them.
#[cfg(target_os = "linux")]
fn rpi_boards(parts: &mut Parts, lemnos_flasher: Option<&std::path::Path>) -> Result<(), String> {
    use atlas_gadget_linux::host::{Config, LinuxGadgets};
    use atlas_gadget_linux::ids::Ids;
    use atlas_gadget_linux::sysfs::Host;
    use atlas_gadget_linux::usbboot::Source;

    let left_out = |why: String| format!("Raspberry Pi USB boot: {why}");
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

    if let Some(dir) = lemnos_flasher {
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
        // Dedicated session registry for the RAM flasher: its ephemeral Orion node key never
        // collides with the running board's pinned session in `parts.sessions`.
        let flasher_sessions = Arc::new(Sessions::new(Arc::new(RealPause)));
        let reach = atlas_first_flash::SerialReach::new(scheme, flasher_sessions);
        let seen = Arc::clone(&parts.seen_boards);
        parts.roms.push(Arc::new(crate::flash::LemnosRom::new(
            Arc::new(atlas_rpi::RpiLoader::new(driver)),
            reach,
            format!(
                "the Lemnos RAM flasher boot set ({}), over the Raspberry Pi USB boot protocol",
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

    let boot_files = Source::pinned_in_user_cache().map_err(left_out)?;
    let fetch = atlas_release::HttpFetcher::new().map_err(left_out)?;
    parts.links.push(Link {
        id: LinkId::new(USB_BOOT_LINK),
        kind: LinkKind::UsbBoot,
        label: "USB".into(),
    });
    parts.registry.register(Arc::new(atlas_rpi::RpiDriver::new(
        Arc::clone(&bus),
        atlas_rpi::RpiConfig {
            boot_roms,
            settings: atlas_rpiboot::BootSettings::default(),
            // The files a flash sends are the storage gadget's, which the host fetches on first
            // use; the driver's own boot (into a flasher image) is not used.
            flasher: Some(Arc::new(atlas_rpiboot::BootFiles::in_memory(Vec::<(
                String,
                Vec<u8>,
            )>::new(
            )))),
        },
    )));
    let host = LinuxGadgets::new(
        Host::system(),
        ids,
        Config {
            family: atlas_rpi::FAMILY.to_owned(),
            label: "Raspberry Pi USB boot".to_owned(),
            boot_files,
            fetch: Arc::new(fetch),
            restart: true,
            wipe: false,
            first_boot: Some(Arc::clone(&parts.seen_boards) as _),
        },
        Some(bus),
    );
    parts.roms.push(Arc::new(crate::flash::GadgetRom::new(
        Arc::new(host),
        "the storage gadget's boot files (Raspberry Pi usbboot, fetched once and checked), over the Raspberry Pi USB boot protocol".into(),
        "the storage gadget: the image is written to the board's disk over USB and read back whole".into(),
        atlas_gadget_flash::GADGET_WAIT,
        std::time::Duration::from_millis(500),
    )));
    Ok(())
}

/// Generic silicon boot-ROM USB IDs (such as Broadcom `0a5c:2712`) are shared across many
/// distinct products (e.g., controllers, cameras, and dev boards). Never guess a specific board
/// name from a boot-ROM USB ID; always label it by chip family so the user selects the right
/// target image explicitly.
#[cfg(target_os = "linux")]
fn rom_model(chip: atlas_rpiboot::Chip) -> String {
    format!("Bootloader Device ({})", chip.label())
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_inventory::Robot;

    /// The product build flashes a Raspberry Pi board the storage-gadget way when no Lemnos
    /// flasher boot set is configured: its boot ROM driver looks on a USB boot link, and the flash
    /// flow has its boot ROM, which writes the image.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_real_mode_has_the_raspberry_pi_boot_rom_and_its_gadget_flash() {
        let (parts, unused) = real_with_lemnos_flasher(&TeamList::default(), None);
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
        assert!(rom.flasher().is_some(), "its flash writes the image");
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
    #[cfg(target_os = "linux")]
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
    #[cfg(target_os = "linux")]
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
            let (parts, unused) = real_with_lemnos_flasher(&TeamList::default(), Some(set));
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
        let (parts, unused) = real_with_lemnos_flasher(&TeamList::default(), Some(&missing));
        assert!(
            unused
                .iter()
                .any(|line| line.contains("Raspberry Pi USB boot")),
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
}
