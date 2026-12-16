//! The simulated devices (feature `sim`): what the app shows with no hardware.
//!
//! [`World::install`] fills in the app's parts with simulated devices behind the real drivers
//! wherever a driver has a seam for it, so the list shows what those drivers really report:
//!
//! - a running board: the simulated Orion node (`atlas-sim-node`) behind the real board driver,
//!   seeded on a USB network link and on the network link, so it is one record with two links;
//! - a board in its boot ROM: a device on the simulated USB bus (`atlas_usb::sim`) behind the
//!   real boot ROM driver;
//! - a removable disk: a made-up disk list behind the real disk driver;
//! - a robot's controller that does not run Orion yet: a made-up robot network ([`SimNet`])
//!   behind the real robot drivers, for the team of the simulated robot;
//! - a board in recovery, and a board that was seen and is gone: the mock fleet (`atlas-mock`),
//!   each on a USB port of its own and the old one on the network too ([`bench`]). The simulated
//!   node cannot be put in recovery (see its `Mode`), so the mock stands in.
//!
//! Nothing on the computer is looked at: no USB, no disks, no network beyond the node's own
//! port on 127.0.0.1. The `sim.*` calls change the simulated world the way the world changes
//! real devices (a board is unplugged, comes back), so the click tests can show every state.
//! They exist only in a build with this feature.

use std::collections::{BTreeSet, VecDeque};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use atlas_board::BoardDriver;
use atlas_disk::{Disk, DiskError, DiskSource, Guard, Platform, Proof, RawDisk, ResumePolicy};
use atlas_driver_disk::DiskDriver;
use atlas_driver_rockchip::RockchipDriver;
use atlas_inventory::Robot;
use atlas_mock::{MockFleet, SIM_FAMILY};
use atlas_robot::{Answer, RADIO_FAMILY, Reach, SYSTEMCORE_FAMILY};
use atlas_rockchip::sim::{Fault, SimRockchip};
use atlas_session::{RealPause, Seed, Sessions};
use atlas_sim_node::socket::NodeDir;
use atlas_sim_node::{Behaviour, Hello, Kind, SimNode};
use atlas_types::{DeviceKey, Link, LinkId, LinkKind};
use atlas_usb::{DeviceSummary, OpenOptions, Timeouts, UsbBus, UsbError, UsbId, UsbIo};
use serde::Deserialize;
use serde_json::Value;

pub mod bench;
pub mod feed;
pub mod files;
pub mod gadget;

use crate::call::{CallError, CallResult, args};
use crate::core::{Core, Parts};
use crate::drivers::TeamList;

/// The simulated robot, its team, and where its controller answers.
pub const ROBOT: &str = "Practice field";
const TEAM: u16 = 9999;
/// How long the simulated robot network keeps an answer (the real one keeps
/// [`atlas_robot::CACHE_FOR`]). The drivers see a device leave or come back
/// within this plus one scan.
const SIM_ROBOT_CACHE_FOR: std::time::Duration = std::time::Duration::from_secs(1);
const CONTROLLER: Ipv4Addr = Ipv4Addr::new(10, 99, 99, 2);
/// What a test names the controller's own Orion node by (`sim.set_online`): the node says no family or serial, so its
/// record is keyed by its Orion key fingerprint, which changes with each test's data directory.
const CONTROLLER_NODE: &str = "sim:controller-node";
/// The controller's own API port and path (what a controller without Orion answers on).
const CONTROLLER_API: (u16, &str) = (4800, "/api/team");

/// The simulated boot ROM device: where it is plugged in and what it shows.
const ROM_PORT: &str = "1-3";
const ROM_ID: UsbId = UsbId {
    vendor: 0x2207,
    product: 0x350b,
};

const USB_LINK: &str = "usb-1-2";
const NETWORK_LINK: &str = "lan";
const BOOT_LINK: &str = "usb";
const DISK_LINK: &str = "disks";
/// The USB serial link the simulated microcontrollers are on ([`McuBench`]).
const SERIAL_LINK: &str = "usb-serial";

/// Which simulated world to build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// One device in every state the device list shows.
    Demo,
    /// The same drivers and links with nothing plugged in.
    Empty,
    /// The demo, with the running board a plain Orion node: no Lemnos, so no slots, readings
    /// or actions of a board.
    Plain,
    /// The demo as the showcase video shows it: the running board and the controller, every device of the
    /// board healthy, and none of the demo's boards in other states (recovery, boot ROM, offline, a card).
    Showcase,
    /// The showcase with the running board not plugged in yet: it arrives on `sim.set_online` (the video
    /// shows a board arriving in the list, not already listed).
    Arrive,
}

impl Scene {
    /// The scene a word names: `empty`, or anything else for the demo.
    #[must_use]
    pub fn named(word: &str) -> Self {
        match word {
            "empty" => Self::Empty,
            "plain" => Self::Plain,
            "showcase" => Self::Showcase,
            "arrive" => Self::Arrive,
            _ => Self::Demo,
        }
    }

    /// Whether the world shows only healthy devices (the showcase video's).
    fn clean(self) -> bool {
        matches!(self, Self::Showcase | Self::Arrive)
    }
}

/// A made-up robot network: one controller that answers its own API and does not run Orion.
#[derive(Debug)]
pub struct SimNet {
    controller_up: AtomicBool,
    radio_up: AtomicBool,
}

/// Where the simulated robot's radio answers, and what its status page says.
const RADIO: Ipv4Addr = Ipv4Addr::new(10, 99, 99, 1);
const RADIO_WEB: (u16, &str) = (80, "/status");

fn radio_status() -> String {
    serde_json::json!({
        "mode": "ROBOT_RADIO",
        "channel": "53",
        "teamNumber": TEAM,
        "status": "ACTIVE",
        "version": "SIM-RADIO_1.2.0",
        "networkStatus6": {
            "ssid": TEAM.to_string(), "isEnabled": true, "isLinked": true,
            "signalDbm": -58, "connectionQuality": "good"
        },
        "networkStatus24": { "ssid": TEAM.to_string(), "isEnabled": false }
    })
    .to_string()
}

#[async_trait]
impl Reach for SimNet {
    async fn get(&self, ip: Ipv4Addr, port: u16, path: &str) -> Option<Answer> {
        if !self.open(ip, port).await {
            return None;
        }
        let body = if ip == CONTROLLER && path == CONTROLLER_API.1 {
            format!(r#"{{"team":"{TEAM}","team_number":{TEAM}}}"#)
        } else if ip == RADIO && path == RADIO_WEB.1 {
            radio_status()
        } else {
            return None;
        };
        Some(Answer {
            status: 200,
            server: None,
            body,
        })
    }

    async fn open(&self, ip: Ipv4Addr, port: u16) -> bool {
        (self.controller_up.load(Ordering::Relaxed) && ip == CONTROLLER && port == CONTROLLER_API.0)
            || (self.radio_up.load(Ordering::Relaxed) && ip == RADIO && port == RADIO_WEB.0)
    }

    async fn resolve(&self, _name: &str) -> Vec<Ipv4Addr> {
        Vec::new()
    }
}

/// A made-up disk list, and what a write to one of its disks lands in: a file under the app's
/// own data directory. Nothing here opens a disk of this computer.
#[derive(Debug, Default)]
pub struct SimDisks {
    disks: Mutex<Vec<Disk>>,
    /// While set, a write to the card waits: how a test looks at a write in progress.
    hold: Arc<AtomicBool>,
    /// Set while a write is waiting on `hold`: the write has opened the card and is at a write.
    held: AtomicBool,
    /// Where the card's bytes are kept.
    backing: Mutex<Option<PathBuf>>,
    /// While set, the disks cannot be listed: how a link that does not answer is shown.
    broken: AtomicBool,
}

impl SimDisks {
    fn present(&self, disk: &Disk) -> bool {
        self.disks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|listed| listed.path == disk.path)
    }
}

fn disk_io(path: &std::path::Path, error: &std::io::Error) -> DiskError {
    DiskError::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    }
}

/// The simulated card, opened: a file, and a card that can be pulled while it is written.
struct SimCard {
    file: std::fs::File,
    disk: Disk,
    disks: Arc<SimDisks>,
}

impl SimCard {
    fn check(&self) -> std::io::Result<()> {
        if self.disks.present(&self.disk) {
            Ok(())
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::NotConnected,
                "the card was removed",
            ))
        }
    }
}

impl RawDisk for SimCard {
    fn write_at(&mut self, offset: u64, data: &[u8]) -> std::io::Result<()> {
        while self.disks.hold.load(Ordering::Relaxed) && self.disks.present(&self.disk) {
            self.disks.held.store(true, Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        self.disks.held.store(false, Ordering::Relaxed);
        self.check()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileExt;
            self.file.write_all_at(data, offset)
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileExt;
            let mut written = 0usize;
            while written < data.len() {
                let n = self
                    .file
                    .seek_write(&data[written..], offset + written as u64)?;
                if n == 0 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::WriteZero,
                        "short write",
                    ));
                }
                written += n;
            }
            Ok(())
        }
    }

    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
        self.check()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileExt;
            self.file.read_exact_at(buf, offset)
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileExt;
            let mut read = 0usize;
            while read < buf.len() {
                let n = self
                    .file
                    .seek_read(&mut buf[read..], offset + read as u64)?;
                if n == 0 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "unexpected eof",
                    ));
                }
                read += n;
            }
            Ok(())
        }
    }

    fn sync(&mut self) -> std::io::Result<()> {
        self.check()?;
        self.file.sync_data()
    }
}

/// Where a simulated disk keeps its bytes: the card in the card's file, any other disk (the stick,
/// a storage gadget) in a file of its own beside it.
fn backing_of(disks: &SimDisks, disk: &Disk) -> Option<PathBuf> {
    let file = disks
        .backing
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()?;
    if disk.name == card().name {
        Some(file)
    } else {
        Some(file.with_file_name(format!("sim-{}.bin", disk.name)))
    }
}

/// The simulated disks as a platform for `atlas-disk`'s write: the real pipeline (the fresh
/// listing, the checks, the segments, the read-back, the reattach after a drop) on a file.
#[derive(Debug)]
struct SimPlatform(Arc<SimDisks>);

impl DiskSource for SimPlatform {
    fn disks(&self) -> Result<Vec<Disk>, DiskError> {
        self.0.disks()
    }
}

impl Platform for SimPlatform {
    fn name(&self) -> &'static str {
        "the simulated computer"
    }

    fn proof(&self) -> Proof {
        Proof::Proven
    }

    fn prepare(&self, _disk: &Disk) -> Result<Guard, DiskError> {
        Ok(Box::new(()))
    }

    fn open(&self, disk: &Disk) -> Result<Box<dyn RawDisk>, DiskError> {
        if !self.0.present(disk) {
            return Err(DiskError::NotFound(disk.path.display().to_string()));
        }
        let backing = backing_of(&self.0, disk).ok_or_else(|| {
            DiskError::NotFound("the simulated card has nowhere to keep its bytes".into())
        })?;
        if let Some(dir) = backing.parent() {
            std::fs::create_dir_all(dir).map_err(|error| disk_io(&backing, &error))?;
        }
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&backing)
            .map_err(|error| disk_io(&backing, &error))?;
        Ok(Box::new(SimCard {
            file,
            disk: disk.clone(),
            disks: Arc::clone(&self.0),
        }))
    }

    fn finish(&self, _disk: &Disk, mut raw: Box<dyn RawDisk>) -> Result<(), DiskError> {
        raw.sync()
            .map_err(|error| disk_io(std::path::Path::new("the simulated card"), &error))
    }
}

/// The simulated USB bus of the boot ROM driver: one simulated board in its boot ROM
/// (`atlas_rockchip::sim`), which can be unplugged and plugged in again as a fresh board.
#[derive(Debug, Default)]
pub struct SimRom {
    board: Mutex<Option<SimRockchip>>,
}

impl SimRom {
    fn board(&self) -> Option<SimRockchip> {
        self.board.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Plugs a board in, in its boot ROM, in place of whatever was there.
    fn plug(&self) {
        *self.board.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(SimRockchip::maskrom(ROM_PORT, ROM_ID, "3588", 122_142_720));
    }

    fn unplug(&self) {
        *self.board.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

#[async_trait]
impl UsbBus for SimRom {
    async fn devices(&self) -> Result<Vec<DeviceSummary>, UsbError> {
        match self.board() {
            Some(board) => board.devices().await,
            None => Ok(Vec::new()),
        }
    }

    async fn open(
        &self,
        location: &str,
        options: &OpenOptions,
    ) -> Result<Box<dyn UsbIo>, UsbError> {
        match self.board() {
            Some(board) => board.open(location, options).await,
            None => Err(UsbError::NotFound(location.to_string())),
        }
    }
}

/// A loader file for the simulated board, laid out as the chip vendor's tool lays one out. Its
/// stages are filler: the simulated boot ROM checks their framing, not what they would run.
fn sample_loader() -> Vec<u8> {
    use atlas_rockchip::loader::{EntryKind, build_loader};
    let ddr = vec![0x11u8; 5000];
    let usbplug = vec![0x22u8; 4094];
    build_loader(
        b"8853",
        &[
            (EntryKind::Ddr, "ddr", &ddr, 0),
            (EntryKind::Usbplug, "usbplug", &usbplug, 0),
        ],
        atlas_rockchip::crc::LOADER_POLYNOMIALS[0],
    )
}

/// A first-flash image for the simulated world: a GPT disk whose one partition, `data`, is the
/// image reader's own fixture (two slots built for one board), so `atlas-image` reads it as it
/// reads a real image.
fn sample_image() -> Vec<u8> {
    const DATA: &[u8] = include_bytes!("../../../../crates/flash/image/tests/fixtures/data.ext4");
    const FIRST_LBA: u64 = 2048;
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
            }
        }
        !crc
    }
    let start = (FIRST_LBA * 512) as usize;
    let end = start + DATA.len();
    let mut disk = vec![0u8; end];
    disk[510] = 0x55;
    disk[511] = 0xAA;
    let mut entries = vec![0u8; 128 * 128];
    entries[0..16].copy_from_slice(&[0x11; 16]);
    entries[16..32].copy_from_slice(&[1; 16]);
    let last = FIRST_LBA + (DATA.len() as u64).div_ceil(512) - 1;
    entries[32..40].copy_from_slice(&FIRST_LBA.to_le_bytes());
    entries[40..48].copy_from_slice(&last.to_le_bytes());
    for (index, unit) in "data".encode_utf16().enumerate() {
        entries[56 + index * 2..58 + index * 2].copy_from_slice(&unit.to_le_bytes());
    }
    let mut header = vec![0u8; 92];
    header[0..8].copy_from_slice(b"EFI PART");
    header[8..12].copy_from_slice(&0x0001_0000u32.to_le_bytes());
    header[12..16].copy_from_slice(&92u32.to_le_bytes());
    header[24..32].copy_from_slice(&1u64.to_le_bytes());
    header[40..48].copy_from_slice(&34u64.to_le_bytes());
    header[48..56].copy_from_slice(&(end as u64 / 512 - 34).to_le_bytes());
    header[56..72].copy_from_slice(&[0x22; 16]);
    header[72..80].copy_from_slice(&2u64.to_le_bytes());
    header[80..84].copy_from_slice(&128u32.to_le_bytes());
    header[84..88].copy_from_slice(&128u32.to_le_bytes());
    header[88..92].copy_from_slice(&crc32(&entries).to_le_bytes());
    let header_crc = crc32(&header);
    header[16..20].copy_from_slice(&header_crc.to_le_bytes());
    disk[512..512 + 92].copy_from_slice(&header);
    disk[1024..1024 + entries.len()].copy_from_slice(&entries);
    disk[start..end].copy_from_slice(DATA);
    disk
}

impl DiskSource for SimDisks {
    fn disks(&self) -> Result<Vec<Disk>, DiskError> {
        if self.broken.load(Ordering::Relaxed) {
            return Err(DiskError::List("the card reader did not answer".into()));
        }
        Ok(self.disks.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }
}

fn card() -> Disk {
    Disk {
        // The kernel's name for it, as a card in a reader has one. Nothing opens this path: the
        // simulated platform keeps the card's bytes in a file of its own.
        path: "/dev/sdb".into(),
        name: "sdb".into(),
        size_bytes: 64_000_000_000,
        vendor: None,
        model: Some("SD card".into()),
        serial: Some("SIM-CARD-1".into()),
        removable: true,
        usb: true,
        usb_port: Some("1-5".into()),
        bus: Some("card reader".into()),
        system: false,
        mount_points: Vec::new(),
    }
}

/// The simulated Orion node, and what is needed to start it again where it was.
struct Node {
    dir: NodeDir,
    kind: Kind,
    port: u16,
    /// Started with only its healthy devices (`readings::healthy_devices`), each time it is plugged in.
    healthy: bool,
    /// Declared before `running` so the file-roots provider drops before `SimNode` shuts down.
    files: Mutex<Option<files::SimFileRoots>>,
    running: Mutex<Option<Arc<SimNode>>>,
}

impl Node {
    /// Starts the node, with only its healthy devices when `healthy`.
    fn start(dir: &Path, kind: &Kind, port: Option<u16>, healthy: bool) -> Result<SimNode, String> {
        if healthy {
            SimNode::start_with_devices(
                dir,
                kind,
                port,
                &atlas_sim_node::readings::healthy_devices(),
            )
        } else {
            SimNode::start_with(dir, kind, port)
        }
    }
}

/// The controller's own Orion node with its Lemnos: an IMU only (`lemnos.imu`, a sample every 20 ms tick). Its
/// hello names the model (`systemcore`) and no family or serial, so it is keyed by its Orion key, and the board
/// driver reports it: a `systemcore` family belongs to the robot driver on these links (`scan.rs` `serves`). It is
/// reached by name (`localhost`), as a controller found by its host name is, so its record has no address of its
/// own and joins the controller's row by its model (`view.rs` `matches_controller`, the fingerprint-keyed case). It is off at first, so the controller reads "Needs Orion" as before; a
/// test brings it up with `sim.set_online` to see the controller's live readings over Orion (its Overview's IMU).
struct ControllerNode {
    dir: NodeDir,
    port: u16,
    running: Mutex<Option<SimNode>>,
}

impl std::fmt::Debug for ControllerNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ControllerNode")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

impl ControllerNode {
    const DEVICES: &[&str] = &["imu"];

    fn new() -> Result<Self, String> {
        let dir = atlas_sim_node::socket::node_dir("atlas-app-sim-sc").map_err(|error| {
            format!("the controller's node has no place for its socket: {error}")
        })?;
        Ok(Self {
            dir,
            port: atlas_sim_node::ports::node_port(),
            running: Mutex::new(None),
        })
    }

    fn address(&self) -> String {
        format!("orion+tcp://localhost:{}", self.port)
    }

    fn set_online(&self, online: bool) -> Result<(), CallError> {
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        match (online, running.is_some()) {
            (false, _) => *running = None,
            (true, true) => {}
            (true, false) => {
                let hello = Hello {
                    family: String::new(),
                    serial: String::new(),
                    model: SYSTEMCORE_FAMILY.into(),
                    offers: vec!["accelerometer/1".into()],
                    ..Hello::default()
                };
                let started = SimNode::start_with_devices(
                    &self.dir,
                    &Kind::WithLemnos(hello),
                    Some(self.port),
                    Self::DEVICES,
                )
                .map_err(|error| CallError(format!("the controller's node: {error}")))?;
                *running = Some(started);
            }
        }
        Ok(())
    }
}

impl ControllerNode {
    /// Makes its IMU roll steadily, read `hz` times a second (`None`: sway again). Refused while it is off.
    fn imu_sweep(&self, sweep: Option<(f64, f64, f64)>) -> Result<(), CallError> {
        let running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        let node = running
            .as_ref()
            .ok_or_else(|| CallError::from("the controller's node is off: sim.set_online first"))?;
        node.imu_sweep(sweep.map(|(hz, deg_per_s, amplitude_deg)| {
            atlas_sim_node::readings::ImuSweep {
                hz,
                deg_per_s,
                amplitude_deg,
                from: std::time::Instant::now(),
            }
        }));
        Ok(())
    }
}

impl std::fmt::Debug for Node {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Node")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

/// A name the simulated world gives a record once it is found, and the robot it belongs to.
/// These are the user's own label and robot, set through the inventory as a person would.
struct Tag {
    id: String,
    label: Option<&'static str>,
    robot: Option<&'static str>,
}

/// The simulated devices of one app. Cheap to clone; clones share one world.
#[derive(Clone, Debug)]
pub struct World {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    scene: Scene,
    fleet: MockFleet,
    rom: Arc<SimRom>,
    disks: Arc<SimDisks>,
    gadgets: Arc<gadget::SimGadgets>,
    net: Arc<SimNet>,
    node: Option<Node>,
    /// The key of the simulated node's board, as the board driver reports it.
    node_id: String,
    /// The controller's own Orion node, off until a test brings it up (`sim.set_online`).
    controller_node: Option<ControllerNode>,
    picks: Arc<Picks>,
    feed: Arc<feed::SimFeed>,
    /// The simulated boards on this computer's USB serial ports (atlas-sim-node `mcu`).
    mcus: Arc<McuBench>,
}

/// The simulated USB serial ports: the boards plugged in, by the order they were. The local server lists
/// their ports as it would a computer's.
#[derive(Debug, Default)]
pub struct McuBench {
    plugged: Mutex<Vec<atlas_sim_node::mcu::SimMcu>>,
}

impl McuBench {
    /// The ports the local server listens to: each plugged board's, with a USB device that says its serial.
    fn candidates(&self) -> Vec<orion::local_server::Candidate> {
        lock(&self.plugged)
            .iter()
            .enumerate()
            .map(|(n, mcu)| orion::local_server::Candidate {
                path: mcu.path().to_owned(),
                usb: Some(orion::local_server::UsbIds {
                    vid: SIM_MCU_VID,
                    pid: SIM_MCU_PID,
                    serial: Some(format!("SIM-MCU-{n}")),
                    product: Some("simulated USB serial".into()),
                }),
            })
            .collect()
    }
}

/// The Espressif backend lists the same ports, as sysfs would: the Flash page's Espressif rows.
impl atlas_espressif::PortSource for McuBench {
    fn list_usb_serial_ports(
        &self,
    ) -> Result<Vec<atlas_espressif::SerialPortInfo>, atlas_espressif::EspError> {
        Ok(self
            .candidates()
            .into_iter()
            .map(|candidate| {
                let usb = candidate.usb.unwrap_or(orion::local_server::UsbIds {
                    vid: SIM_MCU_VID,
                    pid: SIM_MCU_PID,
                    serial: None,
                    product: None,
                });
                atlas_espressif::SerialPortInfo {
                    path: candidate.path,
                    vid: usb.vid,
                    pid: usb.pid,
                    serial: usb.serial,
                    product: usb.product,
                    usb_port: None,
                }
            })
            .collect())
    }
}

/// `espflash` for the simulated ports: a ROM loader that reports an ESP32-C5, and a write that takes a moment, so
/// the Flash page shows it running. It opens no port.
#[derive(Debug)]
pub struct SimEspflash;

/// How long a simulated write takes.
const SIM_WRITE: std::time::Duration = std::time::Duration::from_millis(1500);

impl atlas_espressif::EspflashRunner for SimEspflash {
    fn run(
        &self,
        args: &[String],
    ) -> Result<atlas_espressif::CommandOutput, atlas_espressif::EspError> {
        let stdout = match args.first().map(String::as_str) {
            Some("--version") => "espflash 4.7.0\n".to_owned(),
            Some("board-info") => concat!(
                "Chip type:         esp32c5 (revision v0.1)\n",
                "Crystal frequency: 48 MHz\n",
                "Flash size:        4MB\n",
                "Features:          WiFi 6, BLE\n",
                "MAC address:       0a:1b:2c:3d:4e:00\n"
            )
            .to_owned(),
            Some("write-bin") => {
                std::thread::sleep(SIM_WRITE);
                "Flashing has completed!\n".to_owned()
            }
            Some("erase-flash") => "Flash has been erased!\n".to_owned(),
            _ => String::new(),
        };
        Ok(atlas_espressif::CommandOutput {
            status_code: Some(0),
            stdout,
            stderr: String::new(),
        })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The USB ids the simulated ports report: an ESP32 built-in USB serial port's, as a computer lists it.
const SIM_MCU_VID: u16 = 0x303a;
const SIM_MCU_PID: u16 = 0x1001;

/// The files the simulated person will choose, in order: what stands in for the file dialog
/// where there is no window. A test queues one with `sim.pick_os_image`; with none queued the
/// person chose nothing.
#[derive(Debug, Default)]
pub struct Picks {
    queued: Mutex<VecDeque<PathBuf>>,
    /// Where the simulated person saves next, in a save dialog (`sim.save_to`); none queued: they chose nothing.
    saves: Mutex<VecDeque<PathBuf>>,
}

impl crate::board::Picker for Picks {
    fn pick(&self, _title: &str, _extensions: &[&str]) -> Option<PathBuf> {
        self.queued
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front()
    }

    fn pick_save(&self, _title: &str, _suggested: &str, _extensions: &[&str]) -> Option<PathBuf> {
        self.saves
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front()
    }
}

/// The slots the simulated board starts with: the running default, the one before it, an older
/// starred one and an older plain one. A board that was just started holds only its first slot.
fn seed_slots(node: &SimNode) {
    use atlas_sim_node::slots::{Entry, Good, Signed};
    let entry = |id: &str, version: &str, seq: u64, pinned: bool| Entry {
        id: id.into(),
        product: "demo-os".into(),
        board: SIM_FAMILY.into(),
        version: version.into(),
        variant: String::new(),
        kernel: String::new(),
        display_name: format!("demo-os {version}"),
        size: 2_100_000_000,
        verity: true,
        signed: Signed::Unsigned,
        good: Good::Yes,
        failed: false,
        failures: 0,
        fail_reason: String::new(),
        pinned,
        seq,
    };
    let mut model = node.model();
    model.slots.entries = vec![
        entry("slot-1", "2026.9.12", 1, false),
        entry("slot-2", "2026.9.30", 2, true),
        entry("slot-3", "2026.10.20", 3, false),
        entry("slot-4", "2026.11.2", 4, false),
    ];
    model.slots.active = Some("slot-4".into());
    model.slots.default = Some("slot-4".into());
    model.slots.previous = Some("slot-3".into());
    model.slots.keep = 3;
}

impl World {
    /// Adds the simulated drivers and links to the app's parts. What cannot be started (the
    /// simulated node's port or socket) is left out and returned as a line for the log.
    /// `retry_scale` shortens the simulated board's transfer limits as it shortens the waits
    /// between tries (`Options::retry_scale`): a try that goes unanswered fails that much sooner.
    pub fn install(
        parts: &mut Parts,
        scene: Scene,
        teams: &TeamList,
        retry_scale: u32,
    ) -> (Self, Vec<String>) {
        let mut problems = Vec::new();
        let demo = scene != Scene::Empty;
        for (id, kind, label) in [
            (USB_LINK, LinkKind::UsbNetwork, "USB 1-2"),
            (NETWORK_LINK, LinkKind::Ethernet, "Network"),
            (BOOT_LINK, LinkKind::UsbBoot, "USB"),
            (DISK_LINK, LinkKind::LocalDisk, "card reader"),
            (SERIAL_LINK, LinkKind::UsbSerial, "USB serial"),
            (
                bench::USB_LINKS[0].0,
                LinkKind::UsbNetwork,
                bench::USB_LINKS[0].1,
            ),
            (
                bench::USB_LINKS[1].0,
                LinkKind::UsbNetwork,
                bench::USB_LINKS[1].1,
            ),
        ] {
            parts.links.push(Link {
                id: LinkId::new(id),
                kind,
                label: label.into(),
            });
        }

        // The bench boards: one in recovery, and one that will be unplugged once it was seen.
        let fleet = if scene.clean() {
            bench::controller_node_only()
        } else if demo {
            bench::boards()
        } else {
            MockFleet::of([])
        };
        parts
            .registry
            .register(Arc::new(bench::BenchDriver::new(fleet.clone())));

        // The boot ROM driver on a simulated bus.
        let rom = Arc::new(SimRom::default());
        if demo && !scene.clean() {
            rom.plug();
        }
        parts
            .registry
            .register(Arc::new(RockchipDriver::new(rom.clone(), vec![ROM_ID])));
        // Its loader: the real one, with transfer limits short enough for a failed try to be
        // seen and tried again while a person watches.
        let limit = std::time::Duration::from_millis(400) / retry_scale.max(1);
        let limits = OpenOptions {
            interface: None,
            timeouts: Timeouts {
                control: limit,
                bulk: limit,
            },
        };
        match crate::flash::RockchipRom::new(
            atlas_driver_rockchip::FAMILY,
            rom.clone(),
            sample_loader(),
        ) {
            Ok(loader) => parts.roms.push(Arc::new(
                loader.with_limits(limits, std::time::Duration::from_secs(3)),
            )),
            Err(error) => problems.push(format!("the simulated loader file: {error}")),
        }

        // The disk driver on a made-up disk list.
        let disks = Arc::new(SimDisks::default());
        if demo && !scene.clean() {
            disks
                .disks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(card());
        }
        parts
            .registry
            .register(Arc::new(DiskDriver::new(disks.clone())));
        // Its writer: the real write pipeline on the simulated platform, in segments small
        // enough for the sample image to take several.
        parts.disk_writer = Some(Arc::new(crate::flash::PlatformWriter::new(
            Arc::new(SimPlatform(disks.clone())),
            ResumePolicy {
                segment_bytes: 256 << 10,
                max_backoff: std::time::Duration::from_millis(500),
            },
        )));

        // The board that flashes over USB boot: either the storage-gadget path (default) or the
        // D6 Lemnos RAM flasher path (`atlas-first-flash` / `system.flash/1`), selected by
        // `sim.gadget`. It is plugged in only when a test asks.
        let gadgets = gadget::SimGadgets::new(disks.clone());
        parts.registry.register(Arc::new(gadgets.driver()));
        parts.roms.push(Arc::new(gadget::SimRpiRom::new(
            gadgets.clone(),
            // Short enough for a board that never comes back to be seen trying again.
            std::time::Duration::from_secs(2),
            std::time::Duration::from_millis(50),
        )));

        // The robot drivers on a made-up robot network.
        let net = Arc::new(SimNet {
            controller_up: AtomicBool::new(demo),
            radio_up: AtomicBool::new(demo),
        });
        // Its answers cost nothing to ask, so they are kept for a second, not the
        // real network's twenty: a device that leaves is seen within seconds.
        let robot_net = atlas_robot::RobotNet::keeping_for(
            net.clone(),
            Arc::new(teams.clone()),
            SIM_ROBOT_CACHE_FOR,
        );
        for driver in atlas_robot::drivers_on(robot_net) {
            parts.registry.register(driver);
        }

        // The board driver against the simulated Orion node, on two links.
        let hello = Hello {
            product: "demo-os".into(),
            os_version: "2026.11.2".into(),
            slot: "slot-4".into(),
            ..Hello::default()
        };
        let node_id = format!("{}:{}", hello.family, hello.serial);
        let mut seeds = Vec::new();
        let kind = if scene == Scene::Plain {
            Kind::Plain
        } else {
            Kind::WithLemnos(hello)
        };
        let node = demo
            .then(|| start_node(kind, scene.clean()))
            .and_then(|started| started.map_err(|error| problems.push(error)).ok());
        if let Some(node) = &node {
            let address = format!("orion+tcp://127.0.0.1:{}", node.port);
            for link in [USB_LINK, NETWORK_LINK] {
                match Seed::new(LinkId::new(link), &address) {
                    Ok(seed) => seeds.push(seed),
                    Err(error) => problems.push(format!("simulated node on {link}: {error}")),
                }
            }
        }
        let controller_node = demo
            .then(ControllerNode::new)
            .and_then(|made| made.map_err(|error| problems.push(error)).ok());
        if let Some(controller_node) = &controller_node {
            match Seed::new(LinkId::new(NETWORK_LINK), &controller_node.address()) {
                Ok(seed) => seeds.push(seed),
                Err(error) => problems.push(format!("the controller's node: {error}")),
            }
        }
        let sessions = Arc::new(Sessions::new(Arc::new(RealPause)));
        let host = Arc::new(atlas_board::DeviceHost::new(LinkId::new(SERIAL_LINK)));
        parts.registry.register(Arc::new(
            BoardDriver::with_sessions(seeds, sessions.clone()).hosting(Arc::clone(&host)),
        ));
        parts.sessions = Some(sessions);
        parts.device_host = Some(host);

        let sim_feed = Arc::new(feed::SimFeed::default());
        parts.fetch = Some(sim_feed.clone());
        let mcus = Arc::new(McuBench::default());
        parts.device_ports = Some(orion::local_server::PortSource::Listed(Arc::new({
            let mcus = Arc::clone(&mcus);
            move || mcus.candidates()
        })));
        parts.esp = Some(crate::esp::EspBackend {
            ports: Arc::clone(&mcus) as Arc<dyn atlas_espressif::PortSource>,
            runner: Arc::new(SimEspflash),
            filter: atlas_espressif::UsbFilter::espressif_only(),
        });
        let world = Self {
            inner: Arc::new(Inner {
                scene,
                fleet,
                rom,
                disks,
                gadgets,
                net,
                node,
                node_id,
                controller_node,
                picks: Arc::new(Picks::default()),
                feed: Arc::clone(&sim_feed),
                mcus,
            }),
        };
        // The showcase's controller runs Orion, as a set-up robot's does.
        if scene.clean()
            && let Err(error) = world.set_online(CONTROLLER_NODE, true)
        {
            problems.push(format!("the controller's node: {error}"));
        }
        // Unplugged before anything has scanned it: it is never listed until it is plugged in.
        if scene == Scene::Arrive {
            let node_id = world.inner.node_id.clone();
            if let Err(error) = world.set_online(&node_id, false) {
                problems.push(format!("the simulated node: {error}"));
            }
        }
        (world, problems)
    }

    /// The names and the robot the simulated world gives its records.
    fn tags(&self) -> Vec<Tag> {
        let tag = |id: String, label, robot| Tag { id, label, robot };
        vec![
            tag(self.inner.node_id.clone(), Some("bench-a"), None),
            tag(
                format!("{}:usb-{ROM_PORT}", atlas_driver_rockchip::FAMILY),
                Some("bench-b"),
                None,
            ),
            tag(
                format!("{SYSTEMCORE_FAMILY}:{TEAM}"),
                Some("sc-practice"),
                Some(ROBOT),
            ),
            tag(
                format!("{RADIO_FAMILY}:{TEAM}"),
                Some("field-radio"),
                Some(ROBOT),
            ),
        ]
    }

    /// Follows the app and does what a person would have done before the picture: names the
    /// boards, puts the controller in its robot, and unplugs the old board once it was seen on
    /// each of its links, so the list holds an offline record. Called once, when the core is open.
    pub fn settle(&self, core: &Core) {
        *self
            .inner
            .disks
            .backing
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = core
            .dirs()
            .map(|dirs| dirs.data.join("sim-files").join("sim-card.bin"));
        if self.inner.scene == Scene::Empty {
            return;
        }
        core.change_inventory(|inventory, _| {
            inventory.put_robot(Robot {
                name: ROBOT.into(),
                team: Some(TEAM.to_string()),
                notes: None,
            });
        });
        let (world, core) = (self.clone(), core.clone());
        tokio::spawn(async move {
            let mut updates = core.subscribe();
            let mut unplugged = false;
            loop {
                for tag in world.tags() {
                    let Some(key) = DeviceKey::parse(&tag.id) else {
                        continue;
                    };
                    let wanted = tag.label.map(str::to_string);
                    let (known, labelled, placed) = core.with_inventory(|inventory| {
                        let record = inventory.get(&key);
                        (
                            record.is_some(),
                            record.is_some_and(|record| record.label == wanted),
                            record.is_some_and(|record| record.robot.as_deref() == tag.robot),
                        )
                    });
                    if known && !(labelled && placed) {
                        core.change_inventory(|inventory, now| {
                            if !labelled {
                                inventory.set_label(&key, wanted.clone(), now);
                            }
                            if !placed {
                                inventory.set_device_robot(
                                    &key,
                                    tag.robot.map(str::to_string),
                                    now,
                                );
                            }
                        });
                    }
                }
                // Unplugged once its record holds every link it is placed on. Each link is found
                // on its own, so the record can exist with one link only; unplugged then, the
                // other is never seen (docs/flakes.md, devices-old-links).
                let old = bench::key(bench::OLD_BOARD);
                let seen_everywhere = || {
                    core.with_inventory(|inventory| {
                        inventory.get(&old).is_some_and(|record| {
                            bench::links_of(bench::OLD_BOARD).all(|link| {
                                record.links.iter().any(|sighting| sighting.link == link)
                            })
                        })
                    })
                };
                if !unplugged && seen_everywhere() {
                    world.inner.fleet.set_online(&old, false);
                    unplugged = true;
                }
                match updates.recv().await {
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                }
            }
        });
    }

    /// Takes a simulated device off its link, or puts it back, whichever driver finds it.
    fn set_online(&self, id: &str, online: bool) -> Result<(), CallError> {
        let inner = &self.inner;
        if id == inner.node_id {
            let node = inner
                .node
                .as_ref()
                .ok_or_else(|| CallError::from("the simulated node did not start"))?;
            let mut files = node.files.lock().unwrap_or_else(|e| e.into_inner());
            let mut running = node.running.lock().unwrap_or_else(|e| e.into_inner());
            match (online, running.is_some()) {
                (false, _) => {
                    *files = None;
                    *running = None;
                }
                (true, true) => {}
                (true, false) => {
                    let started = Node::start(&node.dir, &node.kind, Some(node.port), node.healthy)
                        .map_err(|error| CallError(format!("the simulated node: {error}")))?;
                    if node.kind != Kind::Plain {
                        seed_slots(&started);
                    }
                    *running = Some(Arc::new(started));
                }
            }
            return Ok(());
        }
        if id == format!("{}:usb-{ROM_PORT}", atlas_driver_rockchip::FAMILY) {
            if online {
                inner.rom.plug();
            } else {
                inner.rom.unplug();
            }
            return Ok(());
        }
        if id == format!("{SYSTEMCORE_FAMILY}:{TEAM}") {
            inner.net.controller_up.store(online, Ordering::Relaxed);
            return Ok(());
        }
        if id == CONTROLLER_NODE {
            return inner
                .controller_node
                .as_ref()
                .ok_or_else(|| CallError::from("the controller's node has no place"))?
                .set_online(online);
        }
        if id == format!("{RADIO_FAMILY}:{TEAM}") {
            inner.net.radio_up.store(online, Ordering::Relaxed);
            return Ok(());
        }
        if id == format!("{}:SIM-CARD-1", atlas_driver_disk::FAMILY) {
            let mut disks = inner.disks.disks.lock().unwrap_or_else(|e| e.into_inner());
            disks.clear();
            if online {
                disks.push(card());
            }
            return Ok(());
        }
        let key =
            DeviceKey::parse(id).ok_or_else(|| CallError(format!("`{id}` is not a device key")))?;
        if inner.fleet.set_online(&key, online) {
            Ok(())
        } else {
            Err(CallError(format!("no simulated device {id}")))
        }
    }

    /// Queues a file as the next one the simulated person chooses.
    pub fn queue_pick(&self, path: PathBuf) {
        self.inner
            .picks
            .queued
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back(path);
    }

    /// The simulated release feed.
    #[must_use]
    pub fn feed(&self) -> &Arc<feed::SimFeed> {
        &self.inner.feed
    }

    /// What stands in for the file dialog.
    #[must_use]
    pub fn picker(&self) -> Arc<dyn crate::board::Picker> {
        self.inner.picks.clone()
    }

    /// Runs `with` on the simulated Orion node, when it is running.
    pub fn with_node<T>(&self, with: impl FnOnce(&SimNode) -> T) -> Option<T> {
        let node = self.inner.node.as_ref()?;
        let running = node.running.lock().unwrap_or_else(|e| e.into_inner());
        running.as_deref().map(with)
    }

    /// Attaches (or restarts) a simulated Orion `file-roots` provider on the running simulated node.
    pub fn enable_file_roots(&self) -> Result<(), CallError> {
        let node = self
            .inner
            .node
            .as_ref()
            .ok_or_else(|| CallError::from("the simulated node did not start"))?;
        let mut files = node.files.lock().unwrap_or_else(|e| e.into_inner());
        *files = None;
        let running = node.running.lock().unwrap_or_else(|e| e.into_inner());
        let sim_node = running
            .as_ref()
            .cloned()
            .ok_or_else(|| CallError::from("the simulated node is offline"))?;
        let storage = node.dir.join("sim-roots");
        let provider = files::SimFileRoots::start(node.dir.join("orion.sock"), sim_node, &storage)
            .map_err(CallError)?;
        *files = Some(provider);
        Ok(())
    }

    /// The simulated USB bus the boot ROM driver and its loader look at.
    #[must_use]
    pub fn rom(&self) -> &Arc<SimRom> {
        &self.inner.rom
    }

    /// Writes the sample first-flash image under `dir` and queues it as the next file the
    /// person chooses.
    fn pick_image(&self, dir: &std::path::Path, name: &str) -> Result<PathBuf, String> {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
        let path = dir.join(name);
        std::fs::write(&path, sample_image()).map_err(|error| error.to_string())?;
        self.inner
            .picks
            .queued
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back(path.clone());
        Ok(path)
    }

    /// The id of the simulated node's board.
    #[must_use]
    pub fn node_id(&self) -> &str {
        &self.inner.node_id
    }

    /// Writes an OS image holding one slot for the simulated board under `dir` and queues it as the
    /// next file the person chooses. `board` overrides the board the slot says it is for. The image
    /// is made as a test's is (`atlas_sim_node::image`), which needs `mke2fs` on this computer.
    fn pick_os_image(
        &self,
        dir: &std::path::Path,
        id: &str,
        version: &str,
        board: Option<&str>,
        product: Option<&str>,
    ) -> Result<PathBuf, String> {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
        let scratch = dir.join(format!("make-{id}"));
        std::fs::create_dir_all(&scratch).map_err(|error| error.to_string())?;
        let product = product.unwrap_or("demo-os");
        let display_name = format!("{product} {version}");
        let bytes = atlas_sim_node::image::build(
            &atlas_sim_node::image::Slot {
                id,
                product,
                version,
                board: board.unwrap_or("simulated"),
                display_name: Some(&display_name),
                signer: None,
            },
            &scratch,
        );
        let _ = std::fs::remove_dir_all(&scratch);
        let path = dir.join(format!("{product}-{version}.img"));
        std::fs::write(&path, bytes?).map_err(|error| error.to_string())?;
        self.inner
            .picks
            .queued
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back(path.clone());
        Ok(path)
    }

    /// The ids of every simulated device, for a test that wants to know what there is.
    #[must_use]
    pub fn ids(&self) -> BTreeSet<String> {
        if self.inner.scene == Scene::Empty {
            return BTreeSet::new();
        }
        let mut ids: BTreeSet<String> = self.tags().into_iter().map(|tag| tag.id).collect();
        ids.insert(format!("{}:SIM-CARD-1", atlas_driver_disk::FAMILY));
        ids.extend(
            self.inner
                .fleet
                .devices()
                .into_iter()
                .map(|device| device.key.to_string()),
        );
        if self.inner.node.is_none() {
            ids.remove(&self.inner.node_id);
        }
        ids
    }
}

fn start_node(kind: Kind, healthy: bool) -> Result<Node, String> {
    let dir = atlas_sim_node::socket::node_dir("atlas-app-sim")
        .map_err(|error| format!("the simulated node has no place for its socket: {error}"))?;
    let node = Node::start(&dir, &kind, None, healthy)
        .map_err(|error| format!("the simulated node did not start: {error}"))?;
    if kind != Kind::Plain {
        seed_slots(&node);
    }
    Ok(Node {
        port: node.network().port(),
        dir,
        kind,
        healthy,
        files: Mutex::new(None),
        running: Mutex::new(Some(Arc::new(node))),
    })
}

/// The `sim.*` calls.
pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    let world = core
        .sim()
        .ok_or_else(|| CallError::from("the app is not running the simulated devices"))?
        .clone();
    match name {
        // Drop the queued files in the main window, without opening a picker.
        "sim.drop_files" => {
            let paths: Vec<_> = lock(&world.inner.picks.queued).drain(..).collect();
            core.file_drag(Some(&paths), false);
            Ok(Value::Null)
        }
        // Takes a simulated device off its link, or puts it back.
        "sim.set_online" => {
            #[derive(Deserialize)]
            struct SetOnline {
                id: String,
                online: bool,
            }
            let SetOnline { id, online } = args(name, arguments)?;
            // Stopping and starting the simulated node joins its threads: off the async threads.
            tokio::task::spawn_blocking(move || world.set_online(&id, online))
                .await
                .map_err(|error| CallError(error.to_string()))??;
            Ok(Value::Null)
        }
        // Makes the controller's own IMU roll steadily about x at `deg_per_s`, a new sample `hz` times a second, each
        // held until the next, turning back at ±`amplitude_deg` when one is given (no `hz`: it sways again): a view
        // that follows it must move smoothly at 4 Hz and 50 Hz.
        "sim.imu_sweep" => {
            #[derive(Deserialize)]
            struct Sweep {
                hz: Option<f64>,
                #[serde(default)]
                deg_per_s: f64,
                #[serde(default)]
                amplitude_deg: f64,
            }
            let Sweep {
                hz,
                deg_per_s,
                amplitude_deg,
            } = args(name, arguments)?;
            if hz.is_some_and(|hz| !(hz > 0.0 && hz <= 1000.0)) {
                return Err(CallError::from("sim.imu_sweep: hz is from above 0 to 1000"));
            }
            world
                .inner
                .controller_node
                .as_ref()
                .ok_or_else(|| CallError::from("the controller's node has no place"))?
                .imu_sweep(hz.map(|hz| (hz, deg_per_s, amplitude_deg)))?;
            Ok(Value::Null)
        }
        // Makes a controller's hardware read fail with a reason (`null` reads again): the page must say why it is
        // empty, as a real read that gets no session or does not get through does.
        "sim.controller_hardware_problem" => {
            #[derive(Deserialize)]
            struct Problem {
                id: String,
                reason: Option<String>,
            }
            let Problem { id, reason } = args(name, arguments)?;
            core.controllers().set_sim_hardware_problem(&id, reason);
            Ok(Value::Null)
        }
        // Queues an OS image holding one slot as the next file the person chooses in a file dialog.
        // The firmware the simulated person chooses next in the file dialog: a merged `.bin` named `name`.
        // Where the simulated person saves next in a save dialog: `name` in the app's sim-files folder (answered).
        "sim.save_to" => {
            #[derive(Deserialize)]
            struct Save {
                name: String,
            }
            let Save { name: file } = args(name, arguments)?;
            let dir = core
                .dirs()
                .map(|dirs| dirs.data.join("sim-files"))
                .ok_or_else(|| CallError::from("the app has no data directory"))?;
            std::fs::create_dir_all(&dir).map_err(|error| CallError(error.to_string()))?;
            let path = dir.join(&file);
            let _ = std::fs::remove_file(&path);
            lock(&world.inner.picks.saves).push_back(path.clone());
            Ok(serde_json::json!({ "path": path }))
        }
        // Any file the simulated person chooses next, by its path (a robot's CAD, say).
        // A converter in place of `atlas-step` for this bridge (a script a test wrote); null puts it back.
        "sim.converter" => {
            #[derive(Deserialize)]
            struct Converter {
                path: Option<PathBuf>,
            }
            let Converter { path } = args(name, arguments)?;
            crate::robot_model::stand_in_converter(path.clone());
            Ok(serde_json::json!({ "path": path }))
        }
        "sim.pick_file" => {
            #[derive(Deserialize)]
            struct File {
                path: PathBuf,
            }
            let File { path } = args(name, arguments)?;
            lock(&world.inner.picks.queued).push_back(path.clone());
            Ok(serde_json::json!({ "path": path }))
        }
        "sim.pick_firmware" => {
            #[derive(Deserialize)]
            struct Firmware {
                name: String,
            }
            let Firmware { name: file } = args(name, arguments)?;
            let dir = core
                .dirs()
                .map(|dirs| dirs.data.join("sim-files"))
                .ok_or_else(|| CallError::from("the app has no data directory"))?;
            std::fs::create_dir_all(&dir).map_err(|error| CallError(error.to_string()))?;
            let path = dir.join(&file);
            std::fs::write(
                &path,
                atlas_espressif::synthetic_esp_merged("esp32c5", file.as_bytes()),
            )
            .map_err(|error| CallError(error.to_string()))?;
            lock(&world.inner.picks.queued).push_back(path.clone());
            Ok(serde_json::json!({ "path": path }))
        }
        // An add-on package the simulated person chooses next: one of the test ones by `kind`
        // (atlas_sim_node::addons::package_file: `new`, `update`, `older`, `tampered`, `untrusted`, `not-a-package`),
        // or any file by `path`.
        "sim.pick_addon" => {
            #[derive(Deserialize)]
            struct Package {
                #[serde(default)]
                kind: String,
                path: Option<PathBuf>,
            }
            let Package { kind, path } = args(name, arguments)?;
            let path = match path {
                Some(path) => path,
                None => {
                    let dir = core
                        .dirs()
                        .map(|dirs| dirs.data.join("sim-files"))
                        .ok_or_else(|| CallError::from("the app has no data directory"))?;
                    atlas_sim_node::addons::package_file(&kind, &dir).map_err(CallError)?
                }
            };
            lock(&world.inner.picks.queued).push_back(path.clone());
            Ok(serde_json::json!({ "path": path }))
        }
        "sim.pick_os_image" => {
            #[derive(Deserialize)]
            struct Bundle {
                slot: String,
                version: String,
                board: Option<String>,
                /// The image's product (`demo-os`, the demo boards' own, when not given).
                product: Option<String>,
            }
            let Bundle {
                slot,
                version,
                board,
                product,
            } = args(name, arguments)?;
            let dir = core
                .dirs()
                .map(|dirs| dirs.data.join("sim-files"))
                .ok_or_else(|| CallError::from("the app has no data directory"))?;
            let path = tokio::task::spawn_blocking(move || {
                world.pick_os_image(&dir, &slot, &version, board.as_deref(), product.as_deref())
            })
            .await
            .map_err(|error| CallError(error.to_string()))?
            .map_err(CallError)?;
            Ok(Value::String(path.display().to_string()))
        }
        // Reads an open board again and answers once that read is published: its topic and the
        // read's number (`board::read_after`). The UI bridge's `/ready` waits on it.
        "sim.board_read" => {
            #[derive(Deserialize)]
            struct Board {
                id: String,
            }
            let Board { id } = args(name, arguments)?;
            let read = crate::board::read_after(core, &id).await?;
            Ok(serde_json::json!({ "topic": crate::board::topic(&id), "read": read }))
        }
        // The simulated USB serial ports: plug in a HeliOS board (`plug`, its board id), or a plain port with
        // no HeliOS firmware (`plain`, the boot line it prints); make the newest board panic with this text
        // and start again (`panic`); unplug every port (`unplug`). Answers the plugged ports and names.
        "sim.mcu" => {
            #[derive(Deserialize)]
            struct Hook {
                plug: Option<String>,
                plain: Option<String>,
                panic: Option<String>,
                /// The newest HeliOS board's longest answer, in bytes (0: its own room): a smaller one cuts a
                /// journal page sooner.
                answer_max: Option<usize>,
                #[serde(default)]
                unplug: bool,
            }
            let hook: Hook = args(name, arguments)?;
            let bench = Arc::clone(&world.inner.mcus);
            let mut plugged = lock(&bench.plugged);
            if hook.unplug {
                plugged.clear();
            }
            if let Some(board) = hook.plug {
                let chip_id = 0x0a1b_2c3d_4e00 + u64::try_from(plugged.len()).unwrap_or(0);
                let mcu = atlas_sim_node::mcu::SimMcu::start(atlas_sim_node::mcu::McuIdentity {
                    shown: format!("Simulated {board}"),
                    board,
                    chip: "esp32-sim".into(),
                    chip_id,
                })
                .map_err(|error| CallError(format!("the simulated board's port: {error}")))?;
                plugged.push(mcu);
            }
            if let Some(boot) = hook.plain {
                let mcu = atlas_sim_node::mcu::SimMcu::plain(&boot)
                    .map_err(|error| CallError(format!("the simulated port: {error}")))?;
                plugged.push(mcu);
            }
            if let Some(text) = hook.panic {
                let mcu = plugged
                    .iter()
                    .rev()
                    .find(|mcu| mcu.name().is_some())
                    .ok_or_else(|| CallError::from("no simulated HeliOS board is plugged in"))?;
                mcu.panic(&text);
            }
            if let Some(bytes) = hook.answer_max {
                let mcu = plugged
                    .iter()
                    .rev()
                    .find(|mcu| mcu.name().is_some())
                    .ok_or_else(|| CallError::from("no simulated HeliOS board is plugged in"))?;
                mcu.set_answer_max(bytes);
            }
            let ports: Vec<Value> = plugged
                .iter()
                .map(|mcu| {
                    serde_json::json!({
                        "path": mcu.path().display().to_string(),
                        "device": mcu.name(),
                        "located": mcu.located(),
                        "journal_lines": mcu.journal_lines(),
                        "brightness": mcu.brightness(),
                    })
                })
                .collect();
            Ok(Value::Array(ports))
        }
        // The simulated node's test hooks: each changes the board's state at once.
        "sim.node" => {
            /// A catalog's size: all of it, or its first nodes.
            #[derive(Deserialize)]
            #[serde(untagged)]
            enum CatalogSize {
                All(bool),
                Nodes(usize),
            }
            #[derive(Deserialize)]
            struct StyxLabel {
                camera: String,
                label: String,
                #[serde(default)]
                replay_frames: Option<u64>,
            }
            #[derive(Deserialize)]
            struct RunFault {
                graph: String,
                fault: Option<serde_json::Value>,
            }
            #[derive(Deserialize)]
            struct DeviceHealth {
                device: String,
                health: String,
                #[serde(default)]
                reason: String,
            }
            /// A tag where it is from the camera (atlas-sim-node `helios::PlacedTag`).
            #[derive(Deserialize)]
            struct CameraTag {
                id: u64,
                translation: [f64; 3],
                /// Facing the camera unless it says otherwise.
                #[serde(default = "facing")]
                quat: [f64; 4],
            }
            fn facing() -> [f64; 4] {
                [1.0, 0.0, 0.0, 0.0]
            }
            #[derive(Deserialize)]
            struct CameraTags {
                camera: String,
                tags: Option<Vec<CameraTag>>,
            }
            #[derive(Deserialize)]
            struct Hook {
                /// Seconds to move the board's slot clock on.
                clock: Option<u64>,
                healthy: Option<bool>,
                hold_installs: Option<bool>,
                /// Whether the board's clock is synced (its `orion.time`); off shows a board with no clock set.
                clock_set: Option<bool>,
                log: Option<String>,
                /// Answers how many runs of this action the node took.
                runs: Option<String>,
                lemnos: Option<bool>,
                /// The next run of this action is refused, in these words: `[action, words]`.
                refuse: Option<(String, String)>,
                /// The board's own security switch: on, it refuses to make an unsigned slot the
                /// default or to try it.
                security: Option<bool>,
                /// Takes this device (its id, for example `reboot`) off the board for good, as on a
                /// board whose file has no such device.
                remove_device: Option<String>,
                /// Enables an opt-in simulated device (for example `stats` or `cam0`).
                /// A device's health and reason on its status topic, as Lemnos says them (`{device, health,
                /// reason}`, e.g. `held` for a stream whose consumer holds every buffer).
                device_health: Option<DeviceHealth>,
                enable_device: Option<String>,
                /// Starts (`true`) or stops a simulated Styx on the board: its `styx.*` actions, the
                /// `styx.cameras` listing and two cameras' previews (atlas-sim-node `styx`).
                styx: Option<bool>,
                /// Makes the simulated Styx fail: `none`, `refuse` (every control set refused), `slow:<ms>`
                /// (every run that late), `silent` (a set waits 2 s and fails "the camera did not answer", and
                /// frames stop, as Raze #2's cam0 on 2026-12-09) or `stream_stop` (frames stop).
                styx_fault: Option<String>,
                /// Gives a simulated Styx camera a label (`{camera, label, replay_frames?}`), as Styx's config
                /// `label = "..."` does (a board's replay camera: "replay: simulated field drive, half speed");
                /// `replay_frames` makes it a replay, as Styx lists one.
                styx_label: Option<StyxLabel>,
                /// Starts (`true`) or stops a simulated helios-api on the board: the board API's journal
                /// and restart calls as actions of its `helios-*` resource (atlas-sim-node `helios`).
                helios: Option<bool>,
                /// Starts the simulated helios-api again with daedalusd and a pipeline catalog: `true` the whole
                /// catalog HeliOS recorded, served page for page as it was; a number its first that many nodes,
                /// paged as helios-api pages them (atlas-sim-node `helios` `start_with_catalog`).
                helios_catalog: Option<CatalogSize>,
                /// Puts a calibration target in view of the simulated helios-api's camera (`true`) or takes it
                /// away (atlas-sim-node `calibration`).
                calibration_target: Option<bool>,
                /// How many tags the simulated pipeline finds per frame: a number (`3`), or `cycle:<max>` for 0 to
                /// max and again, one step a second (atlas-sim-node `helios::Tags`).
                tags: Option<String>,
                /// The first tag's id and how far ahead of the camera it is, in metres: `[20, 2.3]`.
                tag_at: Option<(u64, f64)>,
                /// Stops the board's motion samples (`true`: its `imu` and motion unit), as a motion stream that pauses,
                /// or starts them again
                /// (atlas-sim-node `readings::Control::imu_quiet`).
                imu_quiet: Option<bool>,
                /// Holds the board's motion values while its samples go on coming, each at its own new time
                /// (atlas-sim-node `readings::Control::imu_hold`).
                imu_hold: Option<bool>,
                /// What one camera sees: `{camera, tags: [{id, translation, quat}]}`, or `tags` null for a camera that
                /// gives no results.
                camera_tags: Option<CameraTags>,
                /// The robot pose the tag pipeline gives, as the tag graph solves it (`{valid, ambiguity,
                /// translation, quat, ...}`); HeliOS's ambiguity floor applies (atlas-sim-node `helios::refuse_ambiguous`).
                robot_pose: Option<serde_json::Value>,
                /// The boards the board's clock hears, as `board.clock.peers` answers them (`[{node, at_ns, offset_ns,
                /// sigma_ns, drift_ppb, drift_sigma_ppb, using, methods}]`); none by default.
                clock_peers: Option<Vec<serde_json::Value>>,
                /// A run's latest daedalusd fault, `{graph, fault}` (`fault` `{node, reason, consecutive}`, or null to
                /// clear it), on that run's `runs[]` entry (HeliOS f3849c86).
                run_fault: Option<RunFault>,
                /// Mono depth as an AI model's (true): relative depth, source `ml`, no points; false: the mapper's.
                ml_depth: Option<bool>,
                /// How the simulated board takes a pipeline start or stop: `none`, `refuse` (refused with a reason)
                /// or `silent` (never answered) (atlas-sim-node `helios::PipelineFault`).
                pipeline_fault: Option<String>,
                /// An add-on of the simulated helios-api to make fail by itself (atlas-sim-node `addons`): only the
                /// board's `addons` topic says so.
                addon_fail: Option<String>,
                /// Puts the showcase's add-ons (the app's videos) in place of the test ones.
                addons_showcase: Option<bool>,
                /// Makes the board take real add-on packages: `[family, keys]`, the board family they are made for and
                /// the file of the keys they are signed with, as a board's slot key list has them.
                addons_accept: Option<(String, PathBuf)>,
                /// The board's diagnostics capture: its security switch on, Styx's control socket silent (the `styx`
                /// part times out), each fetched piece with one byte changed.
                diagnostics_security: Option<bool>,
                diagnostics_styx_silent: Option<bool>,
                diagnostics_corrupt: Option<bool>,
                /// The caller the board's capture sees, for a run another node forwarded (`peer:<node>`); empty: Orion's.
                diagnostics_caller: Option<String>,
                /// What the board is doing for the simulated helios-api's IMU: `still`, `face:+x` … `face:-z`,
                /// `turn`, `turn-half` or `moving` (atlas-sim-node `imu_cal`).
                imu_motion: Option<String>,
                /// Whether the simulated IMU has a magnetometer (it has one unless told otherwise).
                imu_mag: Option<bool>,
                /// How many of the next trial boots do not reach the daemon: the board then runs its
                /// default with the trial pending, its restart still to come.
                boots_without_daemon: Option<u32>,
            }
            let hook: Hook = args(name, arguments)?;
            let motion = match hook.imu_motion.as_deref() {
                Some(words) => Some(
                    atlas_sim_node::imu_cal::Motion::parse(words)
                        .ok_or_else(|| CallError(format!("no IMU motion named `{words}`")))?,
                ),
                None => None,
            };
            let tags = match hook.tags.as_deref() {
                Some(words) => {
                    Some(atlas_sim_node::helios::Tags::parse(words).ok_or_else(|| {
                        CallError(format!(
                            "no tag count `{words}` (a number up to 16, or cycle:<max>)"
                        ))
                    })?)
                }
                None => None,
            };
            let pipeline_fault = match hook.pipeline_fault.as_deref() {
                Some(words) => Some(
                    atlas_sim_node::helios::PipelineFault::parse(words)
                        .ok_or_else(|| CallError(format!("no pipeline fault named `{words}`")))?,
                ),
                None => None,
            };
            let styx_fault = match hook.styx_fault.as_deref() {
                Some(words) => Some(
                    atlas_sim_node::styx::Fault::parse(words)
                        .ok_or_else(|| CallError(format!("no Styx fault named `{words}`")))?,
                ),
                None => None,
            };
            let answer = tokio::task::spawn_blocking(move || {
                world.with_node(|node| {
                    if let Some(healthy) = hook.healthy {
                        node.slot_set_healthy(healthy);
                    }
                    if let Some(hold) = hook.hold_installs {
                        node.hold_installs(hold);
                    }
                    if let Some(set) = hook.clock_set {
                        node.set_clock_synced(set);
                    }
                    if let Some(secs) = hook.clock {
                        node.slot_clock_advance(secs);
                    }
                    if let Some(line) = &hook.log {
                        node.model().log(line);
                    }
                    if let Some((action, words)) = &hook.refuse {
                        node.script()
                            .push_action(action, Behaviour::Refuse(words.clone()));
                    }
                    if let Some(on) = hook.security {
                        node.model().slots.board_security = on;
                    }
                    if let Some(device) = &hook.remove_device {
                        node.remove_device(device);
                    }
                    if let Some(given) = &hook.device_health {
                        node.change_device(
                            &given.device,
                            atlas_sim_node::readings::Change::Health {
                                health: given.health.clone(),
                                reason: given.reason.clone(),
                            },
                        );
                    }
                    if let Some(device) = &hook.enable_device {
                        node.enable_device(device);
                    }
                    if let Some(count) = hook.boots_without_daemon {
                        node.slot_boots_without_daemon(count);
                    }
                    let styx = match hook.styx {
                        Some(true) => node.start_styx(),
                        Some(false) => {
                            node.stop_styx();
                            Ok(())
                        }
                        None => Ok(()),
                    };
                    let styx = styx.and_then(|()| {
                        styx_fault.map_or(Ok(()), |fault| node.set_styx_fault(fault))
                    });
                    let styx = styx.and_then(|()| {
                        hook.styx_label.as_ref().map_or(Ok(()), |named| {
                            node.set_styx_label(&named.camera, &named.label, named.replay_frames)
                        })
                    });
                    let helios = match (hook.helios_catalog, hook.helios) {
                        (Some(size), _) => {
                            node.stop_helios();
                            node.start_helios_with_catalog(match size {
                                CatalogSize::All(true) => usize::MAX,
                                CatalogSize::All(false) => 0,
                                CatalogSize::Nodes(nodes) => nodes,
                            })
                        }
                        (None, Some(true)) => node.start_helios(),
                        (None, Some(false)) => {
                            node.stop_helios();
                            Ok(())
                        }
                        (None, None) => Ok(()),
                    };
                    let helios = helios.and_then(|()| {
                        hook.calibration_target
                            .map_or(Ok(()), |on| node.set_calibration_target(on))
                    });
                    let helios =
                        helios.and_then(|()| tags.map_or(Ok(()), |tags| node.set_tags(tags)));
                    let helios = helios.and_then(|()| {
                        hook.tag_at
                            .map_or(Ok(()), |(id, ahead)| node.set_tag_at(id, ahead))
                    });
                    if let Some(quiet) = hook.imu_quiet {
                        node.imu_quiet(quiet);
                    }
                    if let Some(hold) = hook.imu_hold {
                        node.imu_hold(hold);
                    }
                    let helios = helios.and_then(|()| {
                        hook.camera_tags.map_or(Ok(()), |seen| {
                            let tags = seen.tags.map(|tags| {
                                tags.into_iter()
                                    .map(|tag| atlas_sim_node::helios::PlacedTag {
                                        id: tag.id,
                                        translation: tag.translation,
                                        quat: tag.quat,
                                    })
                                    .collect()
                            });
                            node.set_camera_tags(&seen.camera, tags)
                        })
                    });
                    let helios = helios.and_then(|()| {
                        hook.clock_peers
                            .map_or(Ok(()), |peers| node.set_clock_peers(peers))
                    });
                    let helios = helios
                        .and_then(|()| hook.ml_depth.map_or(Ok(()), |on| node.set_ml_depth(on)));
                    let helios = helios.and_then(|()| {
                        hook.run_fault.map_or(Ok(()), |given| {
                            node.set_run_fault(&given.graph, given.fault)
                        })
                    });
                    let helios = helios.and_then(|()| {
                        hook.robot_pose
                            .map_or(Ok(()), |pose| node.set_robot_pose(Some(pose)))
                    });
                    let helios = helios.and_then(|()| {
                        pipeline_fault.map_or(Ok(()), |fault| node.set_pipeline_fault(fault))
                    });
                    let helios = helios.and_then(|()| {
                        if hook.diagnostics_security.is_some()
                            || hook.diagnostics_styx_silent.is_some()
                            || hook.diagnostics_corrupt.is_some()
                            || hook.diagnostics_caller.is_some()
                        {
                            node.set_diagnostics(
                                hook.diagnostics_security,
                                hook.diagnostics_styx_silent,
                                hook.diagnostics_corrupt,
                                hook.diagnostics_caller.clone(),
                            )
                        } else {
                            Ok(())
                        }
                    });
                    let helios = helios.and_then(|()| {
                        hook.addon_fail
                            .as_deref()
                            .map_or(Ok(()), |name| node.fail_addon(name))
                    });
                    let helios = helios.and_then(|()| {
                        let Some((family, file)) = hook.addons_accept.clone() else {
                            return Ok(());
                        };
                        let keys = std::fs::read_to_string(&file)
                            .map_err(|e| format!("{}: {e}", file.display()))?;
                        node.accept_addons(Some(family), keys)
                    });
                    let helios = helios.and_then(|()| {
                        if hook.addons_showcase == Some(true) {
                            node.showcase_addons()
                        } else {
                            Ok(())
                        }
                    });
                    let helios = helios.and_then(|()| {
                        if motion.is_some() || hook.imu_mag.is_some() {
                            node.set_imu(motion, hook.imu_mag)
                        } else {
                            Ok(())
                        }
                    });
                    match hook.lemnos {
                        Some(true) => node.resume_lemnos(),
                        Some(false) => node.stop_lemnos(),
                        None => {}
                    }
                    styx.and(helios).map(|()| {
                        hook.runs
                            .as_deref()
                            .map_or(Value::Null, |action| Value::from(node.runs_started(action)))
                    })
                })
            })
            .await
            .map_err(|error| CallError(error.to_string()))?
            .ok_or_else(|| CallError::from("the simulated node is not running"))
            .and_then(|answer| answer.map_err(CallError));
            // The board's page reads the change now, not at its next tick (up to a second on).
            crate::board::wake_readers(core);
            answer
        }
        // Queues a first-flash image as the next file the person chooses. `broken` queues a
        // file that is not an image.
        "sim.pick_image" => {
            #[derive(Deserialize)]
            struct Pick {
                name: Option<String>,
                #[serde(default)]
                broken: bool,
            }
            let Pick { name, broken } = args(name, arguments)?;
            let dir = core
                .dirs()
                .map(|dirs| dirs.data.join("sim-files"))
                .ok_or_else(|| CallError::from("the app has no data directory"))?;
            let name = name.unwrap_or_else(|| "demo-os-2026.11.2.img".into());
            let path = tokio::task::spawn_blocking(move || {
                let path = world.pick_image(&dir, &name)?;
                if broken {
                    std::fs::write(&path, b"this is not a disk image\n".repeat(64))
                        .map_err(|error| error.to_string())?;
                }
                Ok::<_, String>(path)
            })
            .await
            .map_err(|error| CallError(error.to_string()))?
            .map_err(CallError)?;
            Ok(Value::String(path.display().to_string()))
        }
        // The open board's session's last calls (queue and answer times, busy retries), for a test
        // that failed to say why it waited.
        "sim.session_calls" => {
            #[derive(Deserialize)]
            struct Of {
                id: String,
            }
            let Of { id } = args(name, arguments)?;
            crate::board::recent_calls(core, &id)
        }
        // The simulated board in its boot ROM: `silent` makes its next transfers go unanswered
        // (each try then fails and is tried again); `fresh` plugs in a board that answers.
        "sim.rom" => {
            #[derive(Deserialize)]
            struct Rom {
                silent: Option<u32>,
                #[serde(default)]
                fresh: bool,
            }
            let Rom { silent, fresh } = args(name, arguments)?;
            if fresh {
                world.rom().plug();
            }
            if let (Some(count), Some(board)) = (silent, world.rom().board()) {
                for _ in 0..count {
                    board.inject(Fault::Timeout);
                }
            }
            Ok(Value::Null)
        }
        // The simulated Raspberry Pi boot ROM board: `plug` plugs it in (or takes it out),
        // `mode` chooses `"gadget"` (default) or `"lemnos"` (D6 `system.flash/1`), `spoil` makes
        // that many read-backs / verifies come out wrong, `stays_down` keeps it from coming back
        // after its restart, and `wrong_serial` makes the Lemnos flasher advertise another board.
        "sim.gadget" => {
            #[derive(Deserialize)]
            struct Board {
                plug: Option<bool>,
                mode: Option<String>,
                spoil: Option<u32>,
                stays_down: Option<bool>,
                hold_phase: Option<String>,
                sibling: Option<bool>,
                wrong_serial: Option<String>,
            }
            let Board {
                plug,
                mode,
                spoil,
                stays_down,
                hold_phase,
                sibling,
                wrong_serial,
            } = args(name, arguments)?;
            let gadgets = &world.inner.gadgets;
            if let Some(present) = sibling {
                gadgets.sibling(present);
            }
            if let Some(plugged) = plug {
                gadgets.plug(plugged);
            }
            if let Some(mode) = mode.as_deref() {
                match mode {
                    "gadget" => gadgets.set_lemnos(false),
                    "lemnos" => gadgets.set_lemnos(true),
                    other => {
                        return Err(CallError(format!(
                            "unknown sim.gadget mode `{other}` (expected `gadget` or `lemnos`)"
                        )));
                    }
                }
            }
            if let Some(count) = spoil {
                gadgets.spoil(count);
            }
            if let Some(phase) = hold_phase {
                gadgets.hold_phase(phase);
            }
            if let Some(down) = stays_down {
                gadgets.stay_down(down);
            }
            if let Some(serial) = wrong_serial {
                gadgets.set_wrong_serial((!serial.is_empty()).then_some(serial));
            }
            core.flashes().notify_changed();
            Ok(Value::Null)
        }
        // The simulated disks: `hold` makes a write wait until it is let go; `stick` plugs a second
        // disk in or takes it out.
        "sim.disk" => {
            #[derive(Deserialize)]
            struct Card {
                hold: Option<bool>,
                /// The reader stops answering (the list of disks cannot be read), or answers again.
                broken: Option<bool>,
                /// Plugs a second removable disk in (a USB stick), or takes it out.
                stick: Option<bool>,
                /// Answers once a write is waiting on the hold: the card is open and being
                /// written, so pulling it now is pulling it mid-write.
                #[serde(default)]
                wait_held: bool,
            }
            let Card {
                hold,
                broken,
                stick,
                wait_held,
            } = args(name, arguments)?;
            if wait_held {
                let waiting = async {
                    while !world.inner.disks.held.load(Ordering::Relaxed) {
                        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                    }
                };
                tokio::time::timeout(std::time::Duration::from_secs(20), waiting)
                    .await
                    .map_err(|_| CallError::from("no write reached the held card"))?;
            }
            if let Some(broken) = broken {
                world.inner.disks.broken.store(broken, Ordering::Relaxed);
            }
            if let Some(hold) = hold {
                world.inner.disks.hold.store(hold, Ordering::Relaxed);
            }
            if let Some(plugged) = stick {
                let mut disks = world
                    .inner
                    .disks
                    .disks
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                disks.retain(|disk| disk.name != "sdc");
                if plugged {
                    disks.push(Disk {
                        path: "/dev/sdc".into(),
                        name: "sdc".into(),
                        size_bytes: 16_000_000_000,
                        model: Some("USB stick".into()),
                        serial: Some("SIM-STICK-1".into()),
                        usb_port: Some("2-1".into()),
                        bus: Some("USB 3".into()),
                        ..card()
                    });
                }
            }
            Ok(Value::Null)
        }
        // Queues a trusted-key file as the next file the person chooses: a sample key made for
        // this (the Ed25519 base point; nothing is signed with it), or a file that is not one.
        "sim.pick_key" => {
            #[derive(Deserialize)]
            struct Pick {
                #[serde(default)]
                broken: bool,
            }
            let Pick { broken } = args(name, arguments)?;
            let dir = core
                .dirs()
                .map(|dirs| dirs.data.join("sim-files"))
                .ok_or_else(|| CallError::from("the app has no data directory"))?;
            let text = if broken {
                "{ this is not a key file".to_string()
            } else {
                serde_json::json!({ "keys": [{
                    "name": "Lab bench (local)",
                    "kind": "minisign",
                    "key_id": "0807060504030201",
                    "public_key": "RWQBAgMEBQYHCFhmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZm",
                    "owner": "This computer's operator",
                    "contact": "bench@example.invalid",
                    "purpose": "dev",
                    "created": "2026-11-01",
                    "expires": null,
                    "note": "Lab test images only."
                }]})
                .to_string()
            };
            let path = dir.join(if broken {
                "notes.json"
            } else {
                "lab-bench-key.json"
            });
            std::fs::create_dir_all(&dir)
                .and_then(|()| std::fs::write(&path, text))
                .map_err(|error| CallError(error.to_string()))?;
            world.queue_pick(path.clone());
            Ok(Value::String(path.display().to_string()))
        }
        // Queues a camera calibration file as the next file the person chooses, for the Calibration tab's import: one
        // 1280x800 pinhole calibration written as each tool writes it (`eidos`, `opencv`, `photonvision`, the forms
        // the tab exports), one whose principal point is outside the image (`off-image`, which the board refuses), or a
        // file that is not one (`broken`).
        "sim.pick_calibration" => {
            #[derive(Deserialize)]
            struct Pick {
                format: String,
            }
            let Pick { format } = args(name, arguments)?;
            let (fx, fy, cx, cy) = (905.2, 904.8, 641.3, 398.7);
            let k = [-0.0512, 0.1123, 0.00031, -0.00022, -0.0418];
            let camera = [fx, 0.0, cx, 0.0, fy, cy, 0.0, 0.0, 1.0];
            let eidos = |cx: f64| {
                serde_json::json!({
                    "lens": "pinhole", "width": 1280, "height": 800, "fx": fx, "fy": fy, "cx": cx, "cy": cy,
                    "skew": 0.0, "k1": k[0], "k2": k[1], "p1": k[2], "p2": k[3], "k3": k[4],
                })
                .to_string()
            };
            let (file, text) = match format.as_str() {
                "eidos" => ("bench-cam-1280x800.eidos.json", eidos(cx)),
                "off-image" => ("bench-cam-off-image.eidos.json", eidos(1400.5)),
                "opencv" => (
                    "bench-cam-1280x800.opencv.json",
                    serde_json::json!({
                        "image_width": 1280, "image_height": 800, "distortion_model": "plumb_bob",
                        "camera_matrix": { "type_id": "opencv-matrix", "rows": 3, "cols": 3, "dt": "d", "data": camera },
                        "distortion_coefficients": { "type_id": "opencv-matrix", "rows": 1, "cols": 5, "dt": "d", "data": k },
                    })
                    .to_string(),
                ),
                "photonvision" => (
                    "bench-cam-1280x800.photonvision.json",
                    serde_json::json!({
                        "resolution": { "width": 1280, "height": 800 },
                        "cameraIntrinsics": { "rows": 3, "cols": 3, "type": 6, "data": camera },
                        "distCoeffs": { "rows": 1, "cols": 5, "type": 6, "data": k },
                        "calobjectWarp": [],
                    })
                    .to_string(),
                ),
                "broken" => ("notes.json", "{ this is not a calibration".to_string()),
                other => {
                    return Err(CallError(format!(
                        "no calibration file `{other}`: eidos, opencv, photonvision, off-image or broken"
                    )));
                }
            };
            let dir = core
                .dirs()
                .map(|dirs| dirs.data.join("sim-files"))
                .ok_or_else(|| CallError::from("the app has no data directory"))?;
            let path = dir.join(file);
            std::fs::create_dir_all(&dir)
                .and_then(|()| std::fs::write(&path, text))
                .map_err(|error| CallError(error.to_string()))?;
            world.queue_pick(path.clone());
            Ok(Value::String(path.display().to_string()))
        }
        // Sets what the simulated release feed holds (`nothing`, `newer`, `stranger`, `down`),
        // or takes the feed away (`off`); how this copy says it was installed; and whether an
        // installer download is held after its first pieces. The feed's key joins this
        // world's own trusted list the first time a feed is set.
        "sim.feed" => {
            #[derive(Deserialize)]
            struct Feed {
                #[serde(default)]
                state: Option<String>,
                #[serde(default)]
                hold: Option<bool>,
                #[serde(default)]
                kind: Option<String>,
            }
            let Feed { state, hold, kind } = args(name, arguments)?;
            let dir = core
                .dirs()
                .map(|dirs| dirs.data.join("sim-files"))
                .ok_or_else(|| CallError::from("the app has no data directory"))?;
            std::fs::create_dir_all(&dir).map_err(|error| CallError(error.to_string()))?;
            if let Some(hold) = hold {
                world.feed().set_hold(hold);
            }
            if let Some(kind) = kind {
                let app_image = dir.join("Atlas.AppImage");
                let install = match kind.as_str() {
                    "deb" => (atlas_release::InstallKind::Deb, None),
                    "rpm" => (atlas_release::InstallKind::Rpm, None),
                    "source" => (atlas_release::InstallKind::Source, None),
                    "app-image" => {
                        std::fs::write(&app_image, b"the old program")
                            .map_err(|error| CallError(error.to_string()))?;
                        (atlas_release::InstallKind::AppImage, Some(app_image))
                    }
                    other => return Err(CallError(format!("no install kind `{other}`"))),
                };
                core.app_update().set_install(crate::update::Install {
                    kind: install.0,
                    app_image: install.1,
                });
            }
            if let Some(state) = state {
                let holds = match state.as_str() {
                    "off" => None,
                    "nothing" => Some(feed::Holds::NothingNewer),
                    "newer" => Some(feed::Holds::Newer),
                    "stranger" => Some(feed::Holds::NewerByAStranger),
                    "down" => Some(feed::Holds::Down),
                    other => return Err(CallError(format!("no feed state `{other}`"))),
                };
                if let Some(holds) = holds {
                    world.feed().set(holds);
                    let key = dir.join("sim-release-key.json");
                    std::fs::write(&key, feed::SimFeed::key_file())
                        .map_err(|error| CallError(error.to_string()))?;
                    // Already trusted from an earlier call: nothing to add.
                    if core.trust().add_file(&key).is_ok() {
                        crate::trust::publish(core);
                    }
                }
                core.app_update()
                    .set_feed(holds.map(|_| feed::FEED_URL.to_owned()));
            }
            Ok(Value::Null)
        }
        // Attaches a simulated Orion file-roots provider (app, calibrations, logs) to the board.
        "sim.enable_file_roots" => {
            tokio::task::spawn_blocking(move || world.enable_file_roots())
                .await
                .map_err(|error| CallError(error.to_string()))??;
            Ok(Value::Null)
        }
        // What the app was asked to open outside itself (a folder, a page), where there is no
        // window to open it.
        "sim.opened" => Ok(serde_json::json!(core.opened())),
        "sim.ids" => {
            serde_json::to_value(world.ids()).map_err(|error| CallError(error.to_string()))
        }
        _ => Err(CallError(format!("no call named `{name}` in this build"))),
    }
}
