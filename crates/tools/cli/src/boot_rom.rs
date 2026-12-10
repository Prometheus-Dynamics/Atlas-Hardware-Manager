//! The first step of a first flash on a board in USB boot: its boot ROM is served the flasher's boot set, as the
//! storage gadget's is (atlas-rpiboot). The board then comes up as the Lemnos flasher, and every step after is a
//! call over Orion (`lemnos_flash`).

use std::path::Path;
use std::time::Duration;

use atlas_rpiboot::{BootEvent, BootFiles, BootSettings, boot_device};
use atlas_usb::{UsbBus, UsbId};

use crate::ids::Ids;
use crate::sysfs::{self, Host};

/// How long a boot ROM that left the bus after a round may take to come back before it is called gone.
const ROM_RETURN_WAIT: Duration = Duration::from_secs(20);
/// How often the bus is listed while waiting for it.
const ROM_RETURN_POLL: Duration = Duration::from_millis(500);

/// Opens a flasher boot set folder: either unpacked (`2712/bootcode5.bin`, `boot.img`, `config.txt`)
/// or with Raspberry Pi's packed `bootfiles.bin` tar alongside `boot.img` and `config.txt`.
fn open_boot_set(boot_set: &Path) -> Result<BootFiles, String> {
    if !boot_set.join("2712/bootcode5.bin").is_file() && boot_set.join("bootfiles.bin").is_file() {
        let mut files = std::collections::BTreeMap::new();
        for name in ["boot.img", "config.txt"] {
            let path = boot_set.join(name);
            let bytes = std::fs::read(&path)
                .map_err(|error| format!("reading {}: {error}", path.display()))?;
            files.insert(name.to_owned(), bytes);
        }
        let archive_path = boot_set.join("bootfiles.bin");
        let archive_bytes = std::fs::read(&archive_path)
            .map_err(|error| format!("reading {}: {error}", archive_path.display()))?;
        let mut archive = tar::Archive::new(std::io::Cursor::new(archive_bytes));
        let entries = archive
            .entries()
            .map_err(|error| format!("reading {}: {error}", archive_path.display()))?;
        for entry in entries {
            let mut entry =
                entry.map_err(|error| format!("reading {}: {error}", archive_path.display()))?;
            if !entry.header().entry_type().is_file() {
                continue;
            }
            let name = entry
                .path()
                .map_err(|error| format!("reading {}: {error}", archive_path.display()))?
                .to_string_lossy()
                .trim_start_matches("./")
                .to_owned();
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut entry, &mut bytes)
                .map_err(|error| format!("reading {} ({name}): {error}", archive_path.display()))?;
            files.insert(name, bytes);
        }
        return Ok(BootFiles::in_memory(files));
    }
    BootFiles::open(boot_set).map_err(|error| error.to_string())
}

/// Whether a USB device's serial names the board `want` (lower case): either ends with the other. A device that gives no
/// serial, or fewer than the boot ROM's 8 digits, names no board: an empty one ends every name.
fn names(serial: Option<&str>, want: &str) -> bool {
    let Some(serial) = serial.map(str::to_ascii_lowercase) else {
        return false;
    };
    serial.len() >= 8 && !want.is_empty() && (want.ends_with(&serial) || serial.ends_with(want))
}

/// Whether the board named `board` (its boot ROM's serial, or the SoC's that ends with it) is in its boot ROM on this
/// computer now.
///
/// # Errors
///
/// The USB bus cannot be listed.
pub async fn in_boot_rom(bus: &dyn UsbBus, ids: &Ids, board: &str) -> Result<bool, String> {
    let want = board.to_ascii_lowercase();
    let devices = bus.devices().await.map_err(|error| error.to_string())?;
    Ok(devices.iter().any(|device| {
        ids.rom_for(device.vendor, device.product).is_some()
            && names(device.serial.as_deref(), &want)
    }))
}

/// Waits up to `wait` for the board named `board` to show in its boot ROM (after it was asked to restart into it).
/// Returns whether it did.
///
/// # Errors
///
/// The USB bus cannot be listed.
pub async fn wait_boot_rom(
    bus: &dyn UsbBus,
    ids: &Ids,
    board: &str,
    wait: Duration,
) -> Result<bool, String> {
    let started = tokio::time::Instant::now();
    loop {
        if in_boot_rom(bus, ids, board).await? {
            return Ok(true);
        }
        if started.elapsed() >= wait {
            return Ok(false);
        }
        tokio::time::sleep(ROM_RETURN_POLL).await;
    }
}

/// Boots the board's boot ROM (serial `board`) with the flasher's boot set, when it is in its boot ROM. Returns
/// whether it booted one.
pub async fn boot_rom(
    host: &Host,
    bus: &dyn UsbBus,
    ids: &Ids,
    board: &str,
    boot_set: &Path,
    say: &mut dyn FnMut(String),
) -> Result<bool, String> {
    let want = board.to_ascii_lowercase();
    let devices = bus.devices().await.map_err(|error| error.to_string())?;
    let Some((device, rom)) = devices.iter().find_map(|device| {
        let rom = ids.rom_for(device.vendor, device.product)?;
        names(device.serial.as_deref(), &want).then_some((device, rom))
    }) else {
        return Ok(false);
    };
    say(format!(
        "boot: {} boot ROM on USB {} (serial {}): serving the flasher from {}",
        rom.2.label(),
        device.location,
        device.serial.as_deref().unwrap_or_default(),
        boot_set.display()
    ));
    let files = open_boot_set(boot_set)?;
    // Every event is logged: the boot ROM's two stages, each file it asked for.
    let events = std::sync::Mutex::new(Vec::<String>::new());
    let on_event = |event: BootEvent| {
        events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(format!("{event:?}"));
    };
    let mut location = device.location.clone();
    // A round can end with the ROM resetting between its two stages, before it asked for any file; the port then
    // holds the second stage, and the next round serves it its files.
    for round in 1..=3 {
        let outcome = boot_device(
            bus,
            &location,
            UsbId {
                vendor: rom.0,
                product: rom.1,
            },
            rom.2,
            &files,
            &BootSettings::default(),
            &on_event,
            &|| false,
        )
        .await;
        let sent: Vec<String> = events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain(..)
            .collect();
        let files_sent = sent.iter().any(|line| line.starts_with("FileSent"));
        for line in sent {
            say(format!("boot: round {round}: {line}"));
        }
        match &outcome {
            Ok(outcome) => say(format!("boot: round {round}: {outcome:?}")),
            Err(error) => say(format!("boot: round {round}: stopped: {error}")),
        }
        if files_sent {
            return outcome
                .map(|_| true)
                .map_err(|error| format!("the USB boot did not finish: {error}"));
        }
        // A board whose second stage died comes back to its boot ROM by itself: a CM5 did 8.5 s after the
        // disconnect (logs/flasher/r2-status4.log and the kernel's timeline, 2026-11-29). Wait for the same serial on
        // any port, up to ROM_RETURN_WAIT, before calling the ROM gone.
        let started = tokio::time::Instant::now();
        let mut told = false;
        let again = loop {
            tokio::time::sleep(ROM_RETURN_POLL).await;
            let devices = bus.devices().await.map_err(|error| error.to_string())?;
            if let Some(again) = devices.into_iter().find(|again| {
                ids.rom_for(again.vendor, again.product).is_some()
                    && again.serial.as_deref().is_some_and(|serial| {
                        let serial = serial.to_ascii_lowercase();
                        want.ends_with(&serial) || serial.ends_with(&want)
                    })
            }) {
                break Some(again);
            }
            if started.elapsed() >= ROM_RETURN_WAIT {
                break None;
            }
            if !told {
                told = true;
                say(format!(
                    "boot: round {round}: the boot ROM left USB {location}; waiting up to {} s for it to come back",
                    ROM_RETURN_WAIT.as_secs()
                ));
            }
        };
        let Some(again) = again else {
            // The ROM left the port without ever asking for any file: after an error or a disconnect,
            // it did not boot the flasher.
            return match outcome {
                Err(error) => Err(format!(
                    "the USB boot did not finish, and the boot ROM left the bus ({}): {error}",
                    sysfs::hub_chain(host, &location)
                )),
                Ok(atlas_rpiboot::FileServerOutcome::Disconnected) => Err(format!(
                    "the boot ROM disconnected after the second stage without requesting any boot files, and left the bus ({})",
                    sysfs::hub_chain(host, &location)
                )),
                Ok(_) => Ok(true),
            };
        };
        if round == 3
            && let Err(error) = outcome
        {
            return Err(format!("the USB boot did not finish: {error}"));
        }
        say(format!(
            "boot: round {round} sent no file and the boot ROM is still on USB {}: serving it again",
            again.location
        ));
        location = again.location.clone();
    }
    Err("the boot ROM took no file in 3 rounds".into())
}

#[cfg(test)]
mod tests {
    use super::names;

    #[test]
    fn a_device_without_a_whole_serial_is_not_the_board_named() {
        for serial in [None, Some(""), Some("7"), Some("5226d57")] {
            assert!(!names(serial, "a317bcbee5226d57"), "{serial:?}");
        }
        assert!(names(Some("E5226D57"), "a317bcbee5226d57"));
        assert!(names(Some("a317bcbee5226d57"), "e5226d57"));
        assert!(!names(Some("e5226d57"), ""));
    }
}
