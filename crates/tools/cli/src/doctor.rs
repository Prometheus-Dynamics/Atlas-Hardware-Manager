//! `atlas doctor usb`: why a board in its boot ROM does not show up, from what this user can read without root.
//!
//! - sysfs (`/sys/bus/usb`): every controller, its root ports and the ports of its hubs, each port's `state`,
//!   `connect_type` and `over_current_count`, and the device on it. Watched for a few seconds, a port that a device
//!   keeps trying (into `default`/`addressed` and back) without ever reaching `configured`, or that drops from
//!   `configured` to `not attached`, shows there.
//! - the kernel log, where it is readable as this user (`journalctl -k`, else `/dev/kmsg`; said plainly when neither
//!   is): a port the kernel saw a device on ("new high-speed USB device number 78") that never got as far as its
//!   descriptor ("New USB device found"), descriptor-read and address errors, over-current, a controller that died.
//!
//! Advice is plain text for the person at the computer: another port (on another controller when there is one), a
//! data cable, a power cycle with the cable in, and which controller the port is on and what else it carries. It
//! never prints a command to run as root.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::sysfs::Host;

/// A port of a root hub or of a hub, as `1-4` or `1-4.4.1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    pub location: String,
    pub state: String,
    pub connect_type: String,
    pub over_current: u64,
}

/// A USB device, as `1-4.4` with its ids and name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub location: String,
    pub id: String,
    pub name: String,
    pub speed: String,
    pub hub: bool,
}

/// A USB controller (a PCI function) and what is on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Controller {
    /// The PCI address, `0000:02:00.0`, or the root hub's parent's name when it is not on PCI.
    pub name: String,
    /// `vendor:device`, `1022:43f7`.
    pub id: String,
    pub driver: String,
    pub buses: Vec<u32>,
    pub ports: Vec<Port>,
    pub devices: Vec<Device>,
}

/// The USB tree as sysfs shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Usb {
    pub controllers: Vec<Controller>,
}

impl Usb {
    /// The controller a port or device location (`1-4.4.1`) is on.
    #[must_use]
    pub fn controller_of(&self, location: &str) -> Option<&Controller> {
        let bus: u32 = location.split('-').next()?.parse().ok()?;
        self.controllers.iter().find(|c| c.buses.contains(&bus))
    }

    fn port(&self, location: &str) -> Option<&Port> {
        self.controllers
            .iter()
            .flat_map(|c| &c.ports)
            .find(|p| p.location == location)
    }

    fn device(&self, location: &str) -> Option<&Device> {
        self.controllers
            .iter()
            .flat_map(|c| &c.devices)
            .find(|d| d.location == location)
    }
}

fn attr(dir: &Path, name: &str) -> String {
    fs::read_to_string(dir.join(name))
        .map(|text| text.trim().to_string())
        .unwrap_or_default()
}

/// `usb1-port4` -> `1-4`, `1-4.4-port1` -> `1-4.4.1`, `1-4-port2` -> `1-4.2`.
fn port_location(dir_name: &str) -> Option<String> {
    let (owner, number) = dir_name.rsplit_once("-port")?;
    number.parse::<u32>().ok()?;
    Some(match owner.strip_prefix("usb") {
        Some(bus) => format!("{bus}-{number}"),
        None => format!("{owner}.{number}"),
    })
}

/// Reads the USB tree under `host.sys`.
#[must_use]
pub fn read(host: &Host) -> Usb {
    let links = host.sys.join("bus/usb/devices");
    let mut names: Vec<String> = fs::read_dir(&links)
        .map(|dir| {
            dir.filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| !name.contains(':'))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    let mut controllers: BTreeMap<String, Controller> = BTreeMap::new();
    let mut bus_owner: BTreeMap<u32, String> = BTreeMap::new();
    // Root hubs first: they name the controllers.
    for name in names.iter().filter(|name| name.starts_with("usb")) {
        let Ok(bus) = name[3..].parse::<u32>() else {
            continue;
        };
        let Ok(real) = fs::canonicalize(links.join(name)) else {
            continue;
        };
        let parent = real.parent().unwrap_or(&real);
        let pci = parent
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let entry = controllers
            .entry(pci.clone())
            .or_insert_with(|| Controller {
                name: pci.clone(),
                id: format!(
                    "{}:{}",
                    attr(parent, "vendor").trim_start_matches("0x"),
                    attr(parent, "device").trim_start_matches("0x")
                ),
                driver: fs::read_link(parent.join("driver"))
                    .ok()
                    .and_then(|link| link.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .unwrap_or_default(),
                buses: Vec::new(),
                ports: Vec::new(),
                devices: Vec::new(),
            });
        entry.buses.push(bus);
        bus_owner.insert(bus, pci);
    }
    for name in &names {
        let Ok(dir) = fs::canonicalize(links.join(name)) else {
            continue;
        };
        let bus: Option<u32> = if let Some(bus) = name.strip_prefix("usb") {
            bus.parse().ok()
        } else {
            name.split('-').next().and_then(|bus| bus.parse().ok())
        };
        let Some(controller) = bus
            .and_then(|bus| bus_owner.get(&bus))
            .and_then(|pci| controllers.get_mut(pci))
        else {
            continue;
        };
        if !name.starts_with("usb") {
            let product = attr(&dir, "product");
            let maker = attr(&dir, "manufacturer");
            controller.devices.push(Device {
                location: name.clone(),
                id: format!("{}:{}", attr(&dir, "idVendor"), attr(&dir, "idProduct")),
                name: [maker, product]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" "),
                speed: attr(&dir, "speed"),
                hub: attr(&dir, "maxchild").parse::<u32>().unwrap_or(0) > 0,
            });
        }
        // The ports: in the root hub's `N-0:1.0`, or in a hub's interface.
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for iface in entries.filter_map(Result::ok) {
            if !iface.file_name().to_string_lossy().contains(':') {
                continue;
            }
            let Ok(ports) = fs::read_dir(iface.path()) else {
                continue;
            };
            for port in ports.filter_map(Result::ok) {
                let Some(location) = port_location(&port.file_name().to_string_lossy()) else {
                    continue;
                };
                let path = port.path();
                controller.ports.push(Port {
                    location,
                    state: attr(&path, "state"),
                    connect_type: attr(&path, "connect_type"),
                    over_current: attr(&path, "over_current_count").parse().unwrap_or(0),
                });
            }
        }
    }
    let mut controllers: Vec<Controller> = controllers.into_values().collect();
    for controller in &mut controllers {
        controller.buses.sort_unstable();
        controller.ports.sort_by_key(|x| natural(&x.location));
        controller.devices.sort_by_key(|x| natural(&x.location));
    }
    Usb { controllers }
}

fn natural(location: &str) -> Vec<u32> {
    location
        .split(['-', '.'])
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

/// Where the kernel log came from, or why it could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KernelLog {
    Lines { source: String, lines: Vec<String> },
    Unreadable(String),
}

/// The kernel log of the last `minutes`, as this user can read it.
#[must_use]
pub fn kernel_log(minutes: u32) -> KernelLog {
    let journal = std::process::Command::new("journalctl")
        .args(["-k", "-o", "short-iso", "--no-pager", "-q", "--since"])
        .arg(format!("-{minutes}min"))
        .output();
    let journal_said = match journal {
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if out.status.success() && !err.contains("insufficient permissions") {
                return KernelLog::Lines {
                    source: format!("journalctl -k (last {minutes} min)"),
                    lines: String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .map(str::to_string)
                        .collect(),
                };
            }
            if err.is_empty() {
                format!("journalctl exited with {}", out.status)
            } else {
                format!("journalctl: {err}")
            }
        }
        Err(error) => format!("journalctl: {error}"),
    };
    match read_kmsg() {
        Ok(lines) => KernelLog::Lines {
            source: "/dev/kmsg".into(),
            lines,
        },
        Err(kmsg) => KernelLog::Unreadable(format!(
            "the kernel log is not readable as this user ({journal_said}; /dev/kmsg: {kmsg}). It holds what the \
             kernel saw on each port; on most systems a user in the systemd-journal group can read it"
        )),
    }
}

fn read_kmsg() -> Result<Vec<String>, String> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::fcntl::OFlag::O_NONBLOCK.bits())
        .open("/dev/kmsg")
        .map_err(|error| error.to_string())?;
    let mut lines = Vec::new();
    let mut record = vec![0u8; 8192];
    loop {
        match file.read(&mut record) {
            Ok(0) => break,
            Ok(n) => {
                let text = String::from_utf8_lossy(&record[..n]);
                let message = text.split_once(';').map_or(&*text, |(_, m)| m);
                lines.push(message.lines().next().unwrap_or_default().to_string());
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(error) if error.raw_os_error() == Some(32) => continue, // EPIPE: records were overwritten
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(lines)
}

/// What one port went through in the kernel log.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PortLog {
    /// Tries that never reached "New USB device found", after the last one that did.
    pub failed_tries: u32,
    /// The kernel's own errors on the port after its last good try, each with how often it was seen.
    pub errors: BTreeMap<String, u32>,
    /// When the last failed try or error was logged (the line's own time stamp, when it has one).
    pub last: String,
    pub over_current: u32,
}

/// Kernel log lines about the port `location` of a `usb <location>: …` line.
fn usb_line(line: &str) -> Option<(&str, &str, &str)> {
    let at = line
        .find(" usb ")
        .map(|i| i + 5)
        .or_else(|| line.starts_with("usb ").then_some(4))?;
    let rest = &line[at..];
    let (location, message) = rest.split_once(": ")?;
    if !location.contains('-')
        || !location
            .chars()
            .all(|c| c.is_ascii_digit() || c == '-' || c == '.')
    {
        return None;
    }
    let stamp = line.split_whitespace().next().unwrap_or_default();
    Some((location, message, stamp))
}

/// Per port, the tries and errors after its last good enumeration; and the controllers' own trouble.
#[must_use]
pub fn analyze_log(lines: &[String]) -> (BTreeMap<String, PortLog>, Vec<String>) {
    // A try still open: the port's last "new … device number" with no "New USB device found" after it yet. A try
    // that is still open at the end of the log, or that the next try on the port replaced, never finished (a
    // disconnect of the port or of a hub before it changes neither).
    let mut open: BTreeMap<String, String> = BTreeMap::new();
    let mut ports: BTreeMap<String, PortLog> = BTreeMap::new();
    let mut controllers = Vec::new();
    for line in lines {
        if line.contains("HC died") || line.contains("not responding, assume dead") {
            controllers.push(line.clone());
            continue;
        }
        let Some((location, message, stamp)) = usb_line(line) else {
            continue;
        };
        let close_failed = |ports: &mut BTreeMap<String, PortLog>,
                            open: &mut BTreeMap<String, String>,
                            loc: &str| {
            if let Some(when) = open.remove(loc) {
                let entry = ports.entry(loc.to_string()).or_default();
                entry.failed_tries += 1;
                entry.last = when;
            }
        };
        if message.starts_with("new ") && message.contains("USB device number") {
            close_failed(&mut ports, &mut open, location);
            open.insert(location.to_string(), stamp.to_string());
        } else if message.starts_with("New USB device found") {
            open.remove(location);
            ports.remove(location);
        } else if let Some(kind) = error_kind(message) {
            let entry = ports.entry(location.to_string()).or_default();
            if kind == "over-current" {
                entry.over_current += 1;
            }
            *entry.errors.entry(kind.to_string()).or_default() += 1;
            entry.last = stamp.to_string();
        }
    }
    for (loc, when) in open {
        let entry = ports.entry(loc).or_default();
        entry.failed_tries += 1;
        entry.last = when;
    }
    ports.retain(|_, log| log.failed_tries > 0 || !log.errors.is_empty());
    (ports, controllers)
}

fn error_kind(message: &str) -> Option<&'static str> {
    if message.contains("device descriptor read") && message.contains("error") {
        Some("device descriptor read failed")
    } else if message.contains("not accepting address") {
        Some("device not accepting an address")
    } else if message.contains("unable to enumerate") {
        Some("unable to enumerate")
    } else if message.contains("Cannot enable") {
        Some("port cannot be enabled (the kernel suspects the cable)")
    } else if message.contains("over-current") {
        Some("over-current")
    } else if message.contains("cannot reset") || message.contains("Cannot reset") {
        Some("port cannot be reset")
    } else {
        None
    }
}

/// What a port did while watched: the states it went through, in order, repeats dropped.
#[must_use]
pub fn analyze_watch(samples: &[Usb]) -> BTreeMap<String, Vec<String>> {
    let mut seen: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for usb in samples {
        for port in usb.controllers.iter().flat_map(|c| &c.ports) {
            let states = seen.entry(port.location.clone()).or_default();
            if states.last() != Some(&port.state) {
                states.push(port.state.clone());
            }
        }
    }
    seen.retain(|_, states| {
        let tried = states
            .iter()
            .filter(|s| matches!(s.as_str(), "default" | "addressed" | "attached" | "powered"))
            .count();
        let dropped = states
            .windows(2)
            .any(|w| w[0] == "configured" && w[1] == "not attached");
        (tried >= 2 && !states.iter().any(|s| s == "configured")) || dropped
    });
    seen
}

/// Watches the tree for `length`, sampling every `every`.
pub async fn watch(host: &Host, length: Duration, every: Duration) -> Vec<Usb> {
    let mut samples = vec![read(host)];
    let started = tokio::time::Instant::now();
    while started.elapsed() < length {
        tokio::time::sleep(every).await;
        samples.push(read(host));
    }
    samples
}

/// Whether a failed run's message says the board was not on USB at all (no boot ROM, no gadget, no flasher):
/// the case the report is for.
#[must_use]
pub fn board_not_seen(message: &str) -> bool {
    message.starts_with("no board ") || message.starts_with("no flasher for board ")
}

/// The report: what is wrong, where, and what to do.
#[must_use]
pub fn report(samples: &[Usb], log: &KernelLog) -> String {
    let usb = samples.last().cloned().unwrap_or_default();
    let mut out = Vec::new();
    out.push("USB on this computer:".to_string());
    for c in &usb.controllers {
        let buses: Vec<String> = c.buses.iter().map(|b| format!("usb{b}")).collect();
        out.push(format!(
            "  controller {} ({}, {}): buses {}, {} ports, {} devices",
            c.name,
            c.id,
            if c.driver.is_empty() {
                "no driver"
            } else {
                &c.driver
            },
            buses.join(" "),
            c.ports.len(),
            c.devices.len()
        ));
    }
    let mut flagged: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for c in &usb.controllers {
        for p in &c.ports {
            if p.over_current > 0 {
                flagged.entry(p.location.clone()).or_default().push(format!(
                    "the port cut its power {} time(s) for over-current: what is plugged in draws more than it can give",
                    p.over_current
                ));
            }
            if matches!(
                p.state.as_str(),
                "default" | "addressed" | "attached" | "powered" | "error"
            ) && usb.device(&p.location).is_none()
            {
                flagged.entry(p.location.clone()).or_default().push(format!(
                    "a device is on the port but has not finished connecting (port state \"{}\")",
                    p.state
                ));
            }
        }
    }
    for (location, states) in analyze_watch(samples) {
        flagged
            .entry(location)
            .or_default()
            .push(format!("while watched it went {}", states.join(" -> ")));
    }
    let mut died = Vec::new();
    match log {
        KernelLog::Lines { source, lines } => {
            out.push(format!(
                "kernel log: read from {source}, {} lines",
                lines.len()
            ));
            let (ports, controllers) = analyze_log(lines);
            for (location, plog) in ports {
                let mut what = Vec::new();
                if plog.failed_tries > 0 {
                    what.push(format!(
                        "the kernel saw a device on it {} time(s) and never read its descriptor",
                        plog.failed_tries
                    ));
                }
                for (kind, count) in &plog.errors {
                    what.push(format!("{kind} ({count} time(s))"));
                }
                let when = if plog.last.is_empty() {
                    String::new()
                } else {
                    format!(", last at {}", plog.last)
                };
                flagged
                    .entry(location)
                    .or_default()
                    .push(format!("kernel log: {}{when}", what.join("; ")));
            }
            died = controllers;
        }
        KernelLog::Unreadable(why) => out.push(format!("kernel log: {why}")),
    }
    for line in &died {
        out.push(format!("controller trouble in the kernel log: {line}"));
    }
    if flagged.is_empty() {
        out.push(
            "Nothing on this computer's USB looks wrong. If the board should be in its boot ROM: hold its boot \
             button while plugging its USB-C in, use a data cable (a charge-only cable has no data lines), and \
             plug it straight into the computer."
                .to_string(),
        );
        return out.join("\n");
    }
    for (location, what) in &flagged {
        out.push(String::new());
        let on = usb.port(location).map_or(String::new(), |p| {
            format!(" (state {}, {})", p.state, p.connect_type)
        });
        out.push(format!("Port {location}{on}:"));
        for line in what {
            out.push(format!("  - {line}"));
        }
        out.extend(advice(&usb, location));
    }
    out.join("\n")
}

fn advice(usb: &Usb, location: &str) -> Vec<String> {
    let mut out = vec!["  What to do:".to_string()];
    let here = usb.controller_of(location);
    let other: Vec<String> = usb
        .controllers
        .iter()
        .filter(|c| Some(c.name.as_str()) != here.map(|h| h.name.as_str()))
        .map(|c| {
            let buses: Vec<String> = c.buses.iter().map(|b| format!("{b}-*")).collect();
            format!("controller {} (ports {})", c.name, buses.join(", "))
        })
        .collect();
    out.push(if other.is_empty() {
        "  1. Plug the board into another port, straight into the computer, not through a hub.".to_string()
    } else {
        format!(
            "  1. Plug the board into another port, straight into the computer, best on another controller: {}.",
            other.join(", ")
        )
    });
    out.push("  2. Use a cable known to carry data; a charge-only cable powers the board but nothing shows up.".into());
    out.push(
        "  3. Power the board off and on with the cable already in, holding its boot button, so its boot ROM starts \
         talking to a port that is ready."
            .into(),
    );
    if let Some(c) = here {
        let hubs = location.split('.').count() - 1;
        if hubs > 0 {
            out.push(format!(
                "  The port is behind {hubs} hub(s); each one is a place the connection can fail."
            ));
        }
        let others: Vec<String> = c
            .devices
            .iter()
            .filter(|d| {
                d.location != location && !location.starts_with(&format!("{}.", d.location))
            })
            .map(|d| {
                let name = if d.name.is_empty() {
                    d.id.clone()
                } else {
                    format!("{} ({})", d.name, d.id)
                };
                format!("{} {name}", d.location)
            })
            .collect();
        let buses: Vec<String> = c.buses.iter().map(|b| format!("usb{b}")).collect();
        out.push(format!(
            "  Port {location} is on controller {} ({}, driver {}, buses {}). It also carries: {}.",
            c.name,
            c.id,
            if c.driver.is_empty() {
                "none"
            } else {
                &c.driver
            },
            buses.join(" "),
            if others.is_empty() {
                "nothing else".to_string()
            } else {
                others.join("; ")
            }
        ));
        out.push(format!(
            "  If the port stays stuck after all that, the controller itself can be recovered by unbinding {} from \
             the {} driver and binding it again (an administrator's action, or a reboot). Every device on it \
             disconnects for a moment while that happens.",
            c.name,
            if c.driver.is_empty() { "its" } else { &c.driver }
        ));
    }
    out
}
