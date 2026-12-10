//! Listening again to a port that served a board and was then left alone.
//!
//! Orion's port watcher (Orion e51e6dcd `orion-serial-ports`) leaves a port alone when it opens but says nothing of
//! the wire within its listen window, silent or saying other bytes: "closed, and left alone until it is plugged in
//! again". A board that is rebooting, in its ROM loader, being flashed by another program or printing its boot log at
//! that moment is left alone for good, and it is not served again until it is unplugged (seen 2026-12-09: a C5 on
//! the app's gateway, unserved for a day while it said its hello on the port). The failure rule says never give up.
//!
//! So a port that has served a board is listened to again ([`orion::local_server::LocalServer::listen_again`])
//! every [`REJOIN_EVERY`] while it is left alone. A port that never served a board is not: opening a stranger's
//! serial port over and over can reset it (a board whose loader resets on DTR). Boards are known by their USB
//! device (vendor, product and serial number), kept in a file beside the gateway's discovery file so a board that is
//! rebooting as the gateway starts is still known; a port with no USB serial number is known by its path, for this
//! run only. A port let go for a flasher ([`PortState::Released`]) stays let go.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use orion::local_server::{PortState, PortStatus};
use serde::{Deserialize, Serialize};

/// How often a port that served a board and is left alone is listened to again: within the failure rule's 5 to
/// 10 s, and Orion's own `retry_every` (5 s) for a port it could not open.
pub const REJOIN_EVERY: Duration = Duration::from_secs(5);

/// The boards' ports, as the file keeps them.
#[derive(Debug, Default, Deserialize, Serialize)]
struct Known {
    version: u32,
    boards: BTreeSet<String>,
}

/// Which ports have served a board, and when each left-alone one was last listened to again.
#[derive(Debug, Default)]
pub struct Rejoin {
    known: BTreeSet<String>,
    tried: BTreeMap<PathBuf, Instant>,
    file: Option<PathBuf>,
}

/// Who a port is: its USB device where it says a serial number (kept across runs), else its path (this run only).
fn key(port: &PortStatus) -> (String, bool) {
    match &port.usb {
        Some(usb) if usb.serial.as_deref().is_some_and(|s| !s.is_empty()) => (
            format!(
                "usb:{:04x}:{:04x}:{}",
                usb.vid,
                usb.pid,
                usb.serial.as_deref().unwrap_or_default()
            ),
            true,
        ),
        _ => (format!("path:{}", port.path.display()), false),
    }
}

impl Rejoin {
    /// Knows the boards `file` lists (none when it is missing or unreadable), and writes there each new one.
    #[must_use]
    pub fn new(file: Option<PathBuf>) -> Self {
        let known = file
            .as_deref()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|bytes| serde_json::from_slice::<Known>(&bytes).ok())
            .map(|known| known.boards)
            .unwrap_or_default();
        Self {
            known,
            tried: BTreeMap::new(),
            file,
        }
    }

    /// The file beside the discovery file `discovery` (`gateway.json` → `gateway-boards.json`).
    #[must_use]
    pub fn file_beside(discovery: &Path) -> PathBuf {
        discovery.with_file_name("gateway-boards.json")
    }

    /// Notes the ports serving a board, and returns the ports to listen to again at `now`: each that served a
    /// board, is left alone, and was not listened to again in the last [`REJOIN_EVERY`]. Each comes with whether it
    /// is the first time since it last served (so a log says it once, not every 5 s).
    pub fn due(&mut self, ports: &[PortStatus], now: Instant) -> Vec<(PathBuf, bool)> {
        let mut learned = false;
        for port in ports {
            if matches!(port.state, PortState::Serving { .. }) {
                let (key, kept) = key(port);
                if self.known.insert(key) && kept {
                    learned = true;
                }
                self.tried.remove(&port.path);
            }
        }
        if learned {
            self.save();
        }
        let mut due = Vec::new();
        for port in ports {
            if !matches!(port.state, PortState::LeftAlone { .. })
                || !self.known.contains(&key(port).0)
            {
                continue;
            }
            let last = self.tried.get(&port.path).copied();
            if last.is_none_or(|at| now.saturating_duration_since(at) >= REJOIN_EVERY) {
                self.tried.insert(port.path.clone(), now);
                due.push((port.path.clone(), last.is_none()));
            }
        }
        // A port gone is forgotten here; its board stays known.
        self.tried
            .retain(|path, _| ports.iter().any(|port| &port.path == path));
        due
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        let boards = self
            .known
            .iter()
            .filter(|key| key.starts_with("usb:"))
            .cloned()
            .collect();
        let known = Known { version: 1, boards };
        if let Ok(bytes) = serde_json::to_vec_pretty(&known) {
            let tmp = file.with_extension("json.tmp");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(&tmp, file);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orion::local_server::UsbIds;

    fn port(path: &str, serial: Option<&str>, state: PortState) -> PortStatus {
        PortStatus {
            path: PathBuf::from(path),
            usb: Some(UsbIds {
                vid: 0x303a,
                pid: 0x1001,
                serial: serial.map(str::to_owned),
                product: None,
            }),
            state,
            last_fault: None,
        }
    }

    fn paths(due: Vec<(PathBuf, bool)>) -> Vec<PathBuf> {
        due.into_iter().map(|(path, _)| path).collect()
    }

    fn serving(path: &str, serial: Option<&str>) -> PortStatus {
        port(
            path,
            serial,
            PortState::Serving {
                device: "a-board".into(),
            },
        )
    }

    fn left(path: &str, serial: Option<&str>) -> PortStatus {
        port(
            path,
            serial,
            PortState::LeftAlone {
                why: "said nothing of the wire".into(),
            },
        )
    }

    #[test]
    fn a_port_that_served_a_board_is_listened_to_again_every_5_s_while_left_alone() {
        let mut rejoin = Rejoin::new(None);
        let t0 = Instant::now();
        assert!(
            rejoin
                .due(&[serving("/dev/ttyACM3", Some("CC:68"))], t0)
                .is_empty()
        );
        let gone = [left("/dev/ttyACM3", Some("CC:68"))];
        assert_eq!(
            rejoin.due(&gone, t0),
            vec![(PathBuf::from("/dev/ttyACM3"), true)]
        );
        assert!(rejoin.due(&gone, t0 + Duration::from_secs(4)).is_empty());
        assert_eq!(
            rejoin.due(&gone, t0 + REJOIN_EVERY),
            vec![(PathBuf::from("/dev/ttyACM3"), false)]
        );
        // Served again: the next time it is left alone, it is listened to again at once.
        let t1 = t0 + Duration::from_secs(6);
        assert!(
            rejoin
                .due(&[serving("/dev/ttyACM3", Some("CC:68"))], t1)
                .is_empty()
        );
        assert_eq!(
            rejoin.due(&gone, t1 + Duration::from_secs(1)),
            vec![(PathBuf::from("/dev/ttyACM3"), true)]
        );
    }

    #[test]
    fn a_port_that_never_served_a_board_or_was_let_go_for_a_flasher_is_left_as_it_is() {
        let mut rejoin = Rejoin::new(None);
        let t0 = Instant::now();
        assert!(
            rejoin
                .due(&[left("/dev/ttyACM0", Some("STRANGER"))], t0)
                .is_empty()
        );
        rejoin.due(&[serving("/dev/ttyACM3", Some("CC:68"))], t0);
        let released = port("/dev/ttyACM3", Some("CC:68"), PortState::Released);
        assert!(
            rejoin
                .due(&[released], t0 + Duration::from_secs(10))
                .is_empty()
        );
        let waiting = port(
            "/dev/ttyACM3",
            Some("CC:68"),
            PortState::Waiting { why: "busy".into() },
        );
        assert!(
            rejoin
                .due(&[waiting], t0 + Duration::from_secs(20))
                .is_empty()
        );
    }

    #[test]
    fn a_board_is_known_on_another_port_and_after_a_restart_by_its_usb_serial() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let file = Rejoin::file_beside(&dir.path().join("gateway.json"));
        let t0 = Instant::now();
        let mut first = Rejoin::new(Some(file.clone()));
        first.due(&[serving("/dev/ttyACM3", Some("CC:68"))], t0);
        // A new run: the board is rebooting as the gateway starts, on another port, and is listened to again.
        let mut next = Rejoin::new(Some(file));
        assert_eq!(
            paths(next.due(&[left("/dev/ttyACM7", Some("CC:68"))], t0)),
            vec![PathBuf::from("/dev/ttyACM7")]
        );
    }

    #[test]
    fn a_port_with_no_usb_serial_is_known_by_its_path_for_this_run_only() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let file = Rejoin::file_beside(&dir.path().join("gateway.json"));
        let t0 = Instant::now();
        let mut first = Rejoin::new(Some(file.clone()));
        first.due(&[serving("/dev/ttyUSB0", None)], t0);
        assert_eq!(
            paths(first.due(&[left("/dev/ttyUSB0", None)], t0)),
            vec![PathBuf::from("/dev/ttyUSB0")]
        );
        assert!(
            Rejoin::new(Some(file))
                .due(&[left("/dev/ttyUSB0", None)], t0)
                .is_empty()
        );
    }
}
