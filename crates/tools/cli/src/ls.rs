//! `atlas ls`, and the board `atlas flash --image` picks when no `--device` is given: every board this computer can see
//! that is in USB boot (a boot ROM or maskrom on the bus) or running its storage gadget. The rows, the text, the JSON
//! and the pick all come from one list. Boards behind a gateway (a SystemCore) join the same list when workstream sc-e
//! lands: [`Row::via`] is the seam, and nothing sets it yet.

use std::fmt;

use atlas_usb::{DeviceSummary, UsbBus};
use serde_json::{Value, json};

use crate::ids::Ids;
use crate::sysfs::{self, GadgetDisk, Host};

/// What a board is doing on the bus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// In USB boot: its boot ROM (or maskrom) answers on the bus. `chip` is the ROM's family, lower case.
    BootRom { chip: String },
    /// Running its storage gadget (the flasher or a restart in USB boot made it a disk). `disk` is the kernel's name.
    Gadget { disk: String },
}

/// One board this computer can see.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub mode: Mode,
    /// The board's USB serial, lower case as the kernel shows it. Empty when the device reports none.
    pub serial: String,
    /// The USB port the board is on, `1-4`.
    pub port: String,
    /// The gateway path when the board is behind one. `None` for this computer's own USB.
    pub via: Option<String>,
}

/// The rows for the devices on the bus and the gadget disks in sysfs, boot ROMs first, in bus order.
#[must_use]
pub fn rows(devices: &[DeviceSummary], gadgets: &[GadgetDisk], ids: &Ids) -> Vec<Row> {
    let roms = devices.iter().filter_map(|device| {
        let (_, _, chip) = ids.rom_for(device.vendor, device.product)?;
        Some(Row {
            mode: Mode::BootRom {
                chip: format!("{chip:?}").to_lowercase(),
            },
            serial: device
                .serial
                .as_deref()
                .unwrap_or_default()
                .to_ascii_lowercase(),
            port: device.location.clone(),
            via: None,
        })
    });
    let disks = gadgets.iter().map(|disk| Row {
        mode: Mode::Gadget {
            disk: disk.name.clone(),
        },
        serial: disk.serial.to_ascii_lowercase(),
        port: disk.port.clone(),
        via: None,
    });
    roms.chain(disks).collect()
}

/// Every board this computer sees now: the bus's devices and the storage gadgets in sysfs.
///
/// # Errors
///
/// The bus's own words when it cannot list its devices.
pub async fn discover(host: &Host, bus: &dyn UsbBus, ids: &Ids) -> Result<Vec<Row>, String> {
    let devices = bus.devices().await.map_err(|error| error.to_string())?;
    let gadgets = sysfs::gadget_disks(host, &ids.gadgets);
    Ok(rows(&devices, &gadgets, ids))
}

/// Why no single board was picked.
#[derive(Debug, PartialEq, Eq)]
pub enum PickError {
    /// No board in USB boot or running its gadget.
    NoBoard,
    /// Several boards, and none named: each as `serial on port`.
    Several(Vec<String>),
    /// The named board is not one of the boards seen: the boards seen, as `serial on port`.
    NotFound { device: String, seen: Vec<String> },
}

impl fmt::Display for PickError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoBoard => write!(f, "{NO_BOARD}"),
            Self::Several(seen) => write!(
                f,
                "several boards are in USB boot or running their gadget: {}. Name the one to flash with --device <serial>",
                seen.join(", ")
            ),
            Self::NotFound { device, seen } => write!(
                f,
                "no board {device} is in USB boot or running its gadget here. Boards seen: {}",
                if seen.is_empty() {
                    "none".to_string()
                } else {
                    seen.join(", ")
                }
            ),
        }
    }
}

const NO_BOARD: &str = "no board is in USB boot or maskrom on this computer, and none is running its storage gadget. \
To put one in USB boot: hold its boot button while plugging its USB-C into this computer, then release it. \
`atlas doctor` says why a board does not show";

/// The board `atlas flash` works on. With `device`, the board of that serial (case does not matter); without it, the
/// one board there is. Returns the serial, as the flash command takes it.
///
/// # Errors
///
/// [`PickError::NoBoard`] with none, [`PickError::Several`] with more than one and no `device`, and
/// [`PickError::NotFound`] when `device` is none of the boards.
pub fn pick(rows: &[Row], device: Option<&str>) -> Result<String, PickError> {
    let seen = || rows.iter().map(describe).collect::<Vec<_>>();
    match device {
        Some(device) => rows
            .iter()
            .find(|row| row.serial.eq_ignore_ascii_case(device))
            .map(|row| row.serial.clone())
            .ok_or_else(|| PickError::NotFound {
                device: device.to_owned(),
                seen: seen(),
            }),
        None => match rows {
            [] => Err(PickError::NoBoard),
            [only] => Ok(only.serial.clone()),
            _ => Err(PickError::Several(seen())),
        },
    }
}

fn describe(row: &Row) -> String {
    format!("serial {} on port {}", row.serial, row.port)
}

/// The list for a person: one line per board, in plain words, and what to do next.
#[must_use]
pub fn text(rows: &[Row]) -> String {
    if rows.is_empty() {
        return format!("{NO_BOARD}.");
    }
    let mut lines = vec!["boards on this computer:".to_string()];
    for row in rows {
        let what = match &row.mode {
            Mode::BootRom { chip } => format!("in USB boot ({} boot ROM)", chip.to_uppercase()),
            Mode::Gadget { disk } => format!("running its storage gadget (disk {disk})"),
        };
        let mut line = format!("  {what}: serial {}, port {}", row.serial, row.port);
        if let Some(via) = &row.via {
            line.push_str(&format!(", behind gateway {via}"));
        }
        lines.push(line);
    }
    lines.push(match rows {
        [_] => "one board: atlas flash --image <file> flashes it.".into(),
        _ => {
            "several boards: atlas flash --image <file> --device <serial> flashes the one you name."
                .into()
        }
    });
    lines.join("\n")
}

/// The same list as JSON: `{"ok": true, "boards": [...]}`. `via` is null for this computer's own USB.
#[must_use]
pub fn json(rows: &[Row]) -> Value {
    let boards: Vec<Value> = rows
        .iter()
        .map(|row| {
            let (mode, detail) = match &row.mode {
                Mode::BootRom { chip } => ("boot_rom", json!({ "chip": chip })),
                Mode::Gadget { disk } => ("gadget", json!({ "disk": disk })),
            };
            let mut board = json!({
                "mode": mode,
                "serial": row.serial,
                "port": row.port,
                "via": row.via,
            });
            if let (Value::Object(board), Value::Object(detail)) = (&mut board, detail) {
                board.extend(detail);
            }
            board
        })
        .collect();
    json!({ "ok": true, "boards": boards })
}
