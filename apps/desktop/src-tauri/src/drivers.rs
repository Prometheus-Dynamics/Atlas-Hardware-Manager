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

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use atlas_board::BoardDriver;
use atlas_driver_disk::DiskDriver;
use atlas_driver_espressif::EspressifDriver;
use atlas_espressif::{AllowUsbEntry, UsbFilter};
use atlas_inventory::Inventory;
use atlas_robot::{HttpReach, Teams};
use atlas_session::{RealPause, Seed, Sessions};
use atlas_types::{Link, LinkId, LinkKind};

use crate::core::Parts;

/// The one network link of the real mode.
pub const NETWORK_LINK: &str = "network";
/// The one removable-disk link of the real mode.
pub const DISK_LINK: &str = "disks";
/// The one USB-serial link of the real mode.
pub const USB_SERIAL_LINK: &str = "usb-serial";
/// The one USB boot link of the real mode.
pub const USB_BOOT_LINK: &str = "usb-boot";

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
    let mut parts = Parts::default();
    let network = LinkId::new(NETWORK_LINK);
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
    let allow_list = std::env::var("ATLAS_ESP_ALLOW_USB").unwrap_or_default();
    let (esp_filter, mut refused) = espressif_filter_from(&allow_list);
    parts
        .registry
        .register(Arc::new(EspressifDriver::sysfs(esp_filter.clone())));
    parts.esp = Some(crate::esp::EspBackend::real(esp_filter));
    for driver in atlas_robot::drivers(Arc::new(HttpReach::new()), Arc::new(teams.clone())) {
        parts.registry.register(driver);
    }
    let list = std::env::var("ATLAS_ORION_ADDRESSES").unwrap_or_default();
    let (seeds, orion_refused) = seeds_from(&list, &network);
    refused.extend(orion_refused);
    let sessions = Arc::new(Sessions::new(Arc::new(RealPause)));
    parts.registry.register(Arc::new(BoardDriver::with_sessions(
        seeds,
        sessions.clone(),
    )));
    parts.sessions = Some(sessions);
    let mut unused = refused;
    #[cfg(target_os = "linux")]
    if let Err(reason) = gadget_boards(&mut parts) {
        unused.push(reason);
    }
    (parts, unused)
}

/// The Raspberry Pi boot ROMs on USB, flashed the storage-gadget way by `atlas flash`'s host.
///
/// # Errors
///
/// Why they are left out: no cache for the boot files, or no HTTP client to fetch them.
#[cfg(target_os = "linux")]
fn gadget_boards(parts: &mut Parts) -> Result<(), String> {
    use atlas_gadget_linux::host::{Config, LinuxGadgets};
    use atlas_gadget_linux::ids::Ids;
    use atlas_gadget_linux::sysfs::Host;
    use atlas_gadget_linux::usbboot::Source;

    let left_out = |why: String| format!("Raspberry Pi USB boot: {why}");
    let boot_files = Source::pinned_in_user_cache().map_err(left_out)?;
    let fetch = atlas_release::HttpFetcher::new().map_err(left_out)?;
    let catalog = atlas_catalog::embedded();
    let ids = Ids::from_catalog(catalog);
    let boot_roms = ids
        .roms
        .iter()
        .map(|&(vendor, product, chip)| atlas_rpi::BootRom {
            usb: atlas_usb::UsbId { vendor, product },
            chip,
            model: rom_model(catalog, vendor, product, chip),
        })
        .collect();
    let bus: Arc<dyn atlas_usb::UsbBus> = Arc::new(atlas_usb::NusbBus::new());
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

/// What a boot ROM is shown as: the one catalog board with its id, or its SoC's boot ROM when
/// several boards share it.
#[cfg(target_os = "linux")]
fn rom_model(
    catalog: &atlas_catalog::Catalog,
    vendor: u16,
    product: u16,
    chip: atlas_rpiboot::Chip,
) -> String {
    let boards: Vec<&str> = catalog
        .boards
        .iter()
        .filter(|board| {
            board.usb.iter().any(|usb| {
                usb.state == atlas_catalog::UsbState::Download
                    && usb.vid == vendor
                    && usb.pid == Some(product)
            })
        })
        .map(|board| board.display_name.as_str())
        .collect();
    match boards.as_slice() {
        [one] => (*one).to_owned(),
        _ => format!("{} board", chip.label()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_inventory::Robot;

    /// The product build flashes a Raspberry Pi board the storage-gadget way: its boot ROM driver
    /// looks on a USB boot link, and the flash flow has its boot ROM, which writes the image.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_real_mode_has_the_raspberry_pi_boot_rom_and_its_gadget_flash() {
        let (parts, unused) = real(&TeamList::default());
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
