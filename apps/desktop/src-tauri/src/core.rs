//! The app's state and background work.
//!
//! [`Core::open`] reads what was saved (the inventory, the settings) and returns: the window can
//! then show the last known inventory at once. The scan starts in the background and reports by
//! events; [`Core`] folds those into the inventory and publishes the result as topics
//! ([`crate::view`]). No method here waits on a device.
//!
//! When a device goes away: the scan's `Discovered` event is the complete list of addresses one
//! driver found on one link. A record is marked absent only when every driver that serves each
//! link it was seen on has answered since the app opened and none of them lists it. Until then a
//! record from the last run is shown as it was last known, and one slow driver never makes
//! another driver's devices look gone.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use atlas_driver::DriverRegistry;
use atlas_inventory::{Inventory, JsonFileStore, LoadOutcome, Outcome, Presence};
use atlas_jobs::{
    Backoff, DeviceHolds, Event, Events, JobKind, JobTiming, Jobs, LinkSource, ScanConfig,
    ScanControl, start_scan,
};
use atlas_log::Logger;
use atlas_types::{DeviceKey, Family, Link, LinkId, LinkKind};
use serde_json::Value;
use tokio::sync::{Notify, broadcast};

use crate::drivers::TeamList;
use crate::paths::Dirs;
use crate::settings::Settings;
use crate::view::{InventoryView, ScanProblem, ScanView, Update, topic};

/// Which devices the app looks at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The computer's own links and the real drivers.
    Real,
    /// Simulated devices only (feature `sim`). Nothing on the computer is touched.
    Sim,
}

impl Mode {
    #[must_use]
    pub const fn word(&self) -> &'static str {
        match self {
            Self::Real => "real",
            Self::Sim => "sim",
        }
    }
}

/// What [`Core::open`] is given.
#[derive(Debug)]
pub struct Options {
    /// Where the app's files live. `None` runs without saving anything.
    pub dirs: Option<Dirs>,
    pub mode: Mode,
    pub scan: ScanConfig,
    /// Which simulated world the simulated mode builds: `demo` (one device in every state) or
    /// `empty` (nothing plugged in). Read only in the simulated mode.
    pub scene: String,
    /// Divides every wait between tries (the jobs' backoff and the update feed's), keeping its
    /// doubling and its cap in the same proportion. 1 in the app; only the UI bridge, which
    /// always runs the simulated world, sets more, so the click tests see a whole retry sequence
    /// in a fraction of the time.
    pub retry_scale: u32,
}

impl Options {
    #[must_use]
    pub fn new(dirs: Option<Dirs>, mode: Mode) -> Self {
        Self {
            dirs,
            mode,
            scan: ScanConfig::default(),
            scene: "demo".into(),
            retry_scale: 1,
        }
    }
}

/// The links the scan looks at. The host keeps the list current; the scan reads a snapshot.
#[derive(Debug, Default)]
pub struct Links {
    links: Mutex<Vec<Link>>,
}

impl Links {
    pub fn set(&self, links: Vec<Link>) {
        *lock(&self.links) = links;
    }

    #[must_use]
    pub fn get(&self) -> Vec<Link> {
        lock(&self.links).clone()
    }

    fn kind_of(&self, id: &LinkId) -> Option<LinkKind> {
        lock(&self.links)
            .iter()
            .find(|link| &link.id == id)
            .map(|link| link.kind.clone())
    }
}

impl LinkSource for Links {
    fn links(&self) -> Vec<Link> {
        self.get()
    }
}

/// What the app was built from before the scan starts: the drivers, the links they look at, and
/// the job kinds. A mode fills one in ([`crate::sim`], or the real drivers).
#[derive(Default)]
pub struct Parts {
    pub registry: DriverRegistry,
    pub links: Vec<Link>,
    pub job_kinds: Vec<Arc<dyn JobKind>>,
    /// The session registry the board driver keeps its nodes in. The board page reaches a node
    /// through it, so a node has one connection.
    pub sessions: Option<Arc<atlas_session::Sessions>>,
    /// The boot ROM loaders this build has, one per chip family (the flash flow).
    pub roms: Vec<Arc<dyn crate::flash::BootRom>>,
    /// What writes a removable disk. `None` leaves the choice to the core (the helper).
    pub disk_writer: Option<Arc<dyn crate::flash::DiskWriter>>,
    /// The network the app's own updates are read through. `None` is the real one.
    pub fetch: Option<Arc<dyn atlas_release::Fetch>>,
    /// The Espressif USB-serial management backend. `None` leaves it inert (touches nothing).
    pub esp: Option<crate::esp::EspBackend>,
    /// The boards the scan identifies, for a boot ROM whose host watches the first boot.
    pub seen_boards: Arc<crate::flash::SeenBoards>,
    /// Where the in-process Orion local server finds devices on USB serial ports ([`crate::mcu`]). `None`
    /// runs no local server and listens to no port.
    pub device_ports: Option<orion::local_server::PortSource>,
    /// The board driver's host for the local server's devices: told the server's address once it runs, so the
    /// microcontrollers it serves are found as devices ([`atlas_board::hosted`]).
    pub device_host: Option<Arc<atlas_board::DeviceHost>>,
    /// The local server's ports for the drivers that need to know which are serving a device (the Espressif
    /// driver leaves those out): the core sets it once the server runs.
    pub ports_seen: Arc<crate::mcu::PortsSeen>,
    /// Gaia-bundled virtual camera (`helios-sim`) process manager shared with `LocalVirtualDiscovery`.
    pub sim_cams: crate::sim_cam::SimCamManager,
}

impl std::fmt::Debug for Parts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Parts")
            .field("links", &self.links)
            .finish_non_exhaustive()
    }
}

/// What the scan has said since the app opened.
#[derive(Debug, Default)]
struct Seen {
    /// The addresses each driver last listed on each link.
    present: BTreeMap<(Family, LinkId), Vec<String>>,
    /// The previous successful USB-network result, per driver and link. A gadget
    /// renumbering can interrupt the host's interface list for a single scan.
    previous_usb: BTreeMap<(Family, LinkId), Vec<String>>,
    /// Who answered at each address.
    answered: BTreeMap<(LinkId, String), DeviceKey>,
    /// Discoveries failing now.
    problems: BTreeMap<(Family, LinkId), ScanProblem>,
    paused: bool,
}

impl Seen {
    fn discovered(
        &mut self,
        family: Family,
        link: LinkId,
        usb_network: bool,
        addresses: Vec<String>,
    ) {
        let key = (family, link);
        self.problems.remove(&key);
        let previous = self.present.insert(key.clone(), addresses);
        if usb_network && let Some(previous) = previous {
            self.previous_usb.insert(key, previous);
        } else {
            self.previous_usb.remove(&key);
        }
    }

    // Keep the raw scan intact for immediate re-identification. Only the
    // inventory's absence decision tolerates one missed USB-network scan.
    fn listed(&self, link: &LinkId, address: &str) -> bool {
        self.present
            .iter()
            .chain(&self.previous_usb)
            .any(|((_, on), addresses)| on == link && addresses.iter().any(|a| a == address))
    }
}

struct Inner {
    mode: Mode,
    dirs: Option<Dirs>,
    log: Logger,
    events: Events,
    updates: broadcast::Sender<Update>,
    latest: Mutex<BTreeMap<String, Value>>,
    dropped: Mutex<Option<PathBuf>>,
    inventory: Mutex<Inventory>,
    store: Option<JsonFileStore>,
    save_wanted: Notify,
    settings: Mutex<Settings>,
    links: Arc<Links>,
    /// The teams the robot drivers look for, kept equal to the inventory's robots.
    teams: TeamList,
    registry: DriverRegistry,
    seen: Mutex<Seen>,
    jobs: Jobs,
    /// The timing every job runs with ([`run_timing`]): the jobs list's and the board page's
    /// slot installs alike.
    timing: JobTiming,
    holds: DeviceHolds,
    scan: Mutex<Option<ScanControl>>,
    sessions: Option<Arc<atlas_session::Sessions>>,
    boards: crate::board::Boards,
    controllers: crate::controller::Controllers,
    esp: crate::esp::EspManager,
    device_ports: Arc<crate::mcu::DevicePorts>,
    device_host: Option<Arc<atlas_board::DeviceHost>>,
    flashes: crate::flash::Flashes,
    app_update: crate::update::Updates,
    trust: crate::trust::Trust,
    local_server: crate::local_server::LocalNt4Server,
    sim_cams: crate::sim_cam::SimCamManager,
    /// What nothing-opened-yet falls back to, and what a test reads.
    remembered: Arc<crate::open::Remembered>,
    opener: Mutex<Option<Arc<dyn crate::open::Opener>>>,
    window_launcher: Mutex<Option<Arc<dyn crate::open::WindowLauncher>>>,
    restarter: Mutex<Option<Arc<dyn crate::open::AppRestarter>>>,
    #[cfg(feature = "sim")]
    sim: Option<crate::sim::World>,
}

/// The app's core. Cheap to clone; clones share one state.
#[derive(Clone)]
pub struct Core {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Core {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Core")
            .field("mode", &self.inner.mode)
            .finish_non_exhaustive()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// Milliseconds since the Unix epoch.
#[must_use]
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

/// Whether a controller's Orion answers, from the two ways Atlas knows it: `merged`, set when the controller's own
/// Orion node is in the list and online (`view::deduplicate_devices`), and `probed`, the last connect to its :9200
/// (`controller::probe_orion`, or `controller.status`). The node answering is proof: a probe that has not run yet or
/// that timed out does not undo it. Before, the probe's value replaced the merge's, and a missing probe (`None`) wiped
/// a `true`, so a controller whose Orion was up read "Needs Orion".
fn controller_orion_ready(merged: Option<bool>, probed: Option<bool>) -> Option<bool> {
    match (merged, probed) {
        (Some(true), _) => Some(true),
        (_, Some(probed)) => Some(probed),
        (merged, None) => merged,
    }
}

struct BuiltParts {
    parts: Parts,
    #[cfg(feature = "sim")]
    sim: Option<crate::sim::World>,
    unused: Vec<String>,
}

impl Core {
    /// Reads what was saved, starts the background work and returns. Needs a running tokio
    /// runtime. It never fails: a file that cannot be used is put aside and said in the log, and
    /// the app opens without it.
    pub async fn open(options: Options) -> Self {
        Self::open_inner(options, |mode, scene, teams, retry_scale| {
            #[cfg(feature = "sim")]
            if *mode == Mode::Sim {
                let mut parts = Parts::default();
                let (world, unused) = crate::sim::World::install(
                    &mut parts,
                    crate::sim::Scene::named(scene),
                    teams,
                    retry_scale,
                );
                return BuiltParts {
                    parts,
                    sim: Some(world),
                    unused,
                };
            }
            #[cfg(not(feature = "sim"))]
            let _ = (mode, scene, retry_scale);
            let (parts, unused) = crate::drivers::real(teams);
            BuiltParts {
                parts,
                #[cfg(feature = "sim")]
                sim: None,
                unused,
            }
        })
        .await
    }

    /// Opens the core with caller-provided drivers and links, running the exact same scan,
    /// inventory, and whole-snapshot topic pipeline as [`Core::open`].
    pub async fn open_with_parts(options: Options, parts: Parts) -> Self {
        Self::open_inner(options, |_, _, _, _| BuiltParts {
            parts,
            #[cfg(feature = "sim")]
            sim: None,
            unused: Vec::new(),
        })
        .await
    }

    async fn open_inner(
        options: Options,
        build_parts: impl FnOnce(&Mode, &str, &TeamList, u32) -> BuiltParts,
    ) -> Self {
        let Options {
            dirs,
            mode,
            scan,
            scene,
            retry_scale,
        } = options;
        let timing = run_timing(retry_scale);
        let log = dirs
            .as_ref()
            .and_then(|dirs| Logger::open(dirs.logs(), atlas_log::Config::default()).ok())
            .unwrap_or_else(Logger::disabled);
        log.breadcrumb(&format!(
            "app opened, version {}, {} devices",
            crate::VERSION,
            mode.word()
        ));

        // What loading the saved files found that the person is told (topic `app.notices`), besides the log: another
        // build of Atlas shares these files (the installed release and a dev build), and nothing it wrote is read as
        // if this build had, unsaid.
        let mut notices: Vec<String> = Vec::new();
        let store = dirs
            .as_ref()
            .map(|dirs| JsonFileStore::new(dirs.inventory()));
        let inventory = match &store {
            Some(store) => {
                let newer = std::fs::read(store.path())
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
                    .and_then(|value| value.get("version")?.as_u64())
                    .filter(|version| *version > u64::from(atlas_inventory::FORMAT_VERSION));
                let (inventory, outcome) = store.load();
                let mut say = |line: String| {
                    log.notice(&line);
                    notices.push(line);
                };
                if let Some(version) = newer {
                    say(format!(
                        "The device list was saved by a newer Atlas (format {version}; this build reads {}). This build \
                         shows what it understands of it, and keeps that file as inventory.json.newer-{version} before \
                         it saves.",
                        atlas_inventory::FORMAT_VERSION
                    ));
                }
                match outcome {
                    LoadOutcome::Fresh => {}
                    LoadOutcome::Restored {
                        skipped_records,
                        dropped_values,
                    } => {
                        if skipped_records + dropped_values > 0 {
                            say(format!(
                                "The device list was restored without {skipped_records} devices and {dropped_values} \
                                 values this build does not know."
                            ));
                        }
                    }
                    LoadOutcome::Reset { reason, aside } => say(format!(
                        "The saved device list could not be used ({reason}), so it starts empty.{}",
                        aside.map_or_else(String::new, |aside| format!(
                            " The file was moved to {}.",
                            aside.display()
                        ))
                    )),
                }
                inventory
            }
            None => Inventory::new(),
        };
        let settings = match dirs.as_ref() {
            Some(dirs) => {
                let (settings, loaded) = Settings::load_from(&dirs.settings());
                if let Some(line) = loaded.notice() {
                    log.notice(&line);
                    notices.push(line);
                }
                settings
            }
            None => Settings::default(),
        };

        let teams = TeamList::default();
        teams.follow(&inventory);
        let BuiltParts {
            parts,
            #[cfg(feature = "sim")]
            sim,
            unused,
        } = build_parts(&mode, &scene, &teams, retry_scale);
        for line in unused {
            log.notice(&format!("left out at start: {line}"));
        }
        let Parts {
            registry,
            links: link_list,
            mut job_kinds,
            sessions,
            roms,
            disk_writer,
            fetch,
            esp: esp_backend,
            seen_boards,
            device_ports,
            device_host,
            ports_seen,
            sim_cams,
        } = parts;
        let gateway_config = match mode {
            Mode::Real => atlas_usb_gateway::GatewayConfig {
                port: settings.gateway_port,
                lan: settings.gateway_lan,
                bind_ip: None,
                fallback_ephemeral: true,
                discovery_path: dirs.as_ref().map(|d| d.state.join("gateway.json")),
                baud: None,
                owner: "atlas-app".into(),
            },
            Mode::Sim => atlas_usb_gateway::GatewayConfig {
                port: 0,
                lan: false,
                bind_ip: None,
                fallback_ephemeral: true,
                discovery_path: None,
                baud: None,
                owner: "atlas-app-sim".into(),
            },
        };
        let device_ports = Arc::new(
            device_ports.map_or_else(crate::mcu::DevicePorts::none, |source| {
                crate::mcu::DevicePorts::start_with_config(source, gateway_config)
            }),
        );
        if let Some(problem) = device_ports.problem() {
            log.notice(&problem);
        }
        ports_seen.set(Arc::clone(&device_ports));
        if let (Some(host), Some(address)) = (&device_host, device_ports.address()) {
            match address.parse() {
                Ok(address) => host.set(address),
                Err(error) => log.notice(&format!("the local server's address {address}: {error}")),
            }
        }
        // A real disk is written by the privileged helper, when it is beside the app.
        let disk_writer = disk_writer.or_else(|| {
            let work = dirs.as_ref()?.state.join("disk-writes");
            let helper = crate::flash::HelperWriter::find(&work)?;
            Some(Arc::new(helper) as Arc<dyn crate::flash::DiskWriter>)
        });
        let esp = crate::esp::EspManager::new(
            esp_backend.unwrap_or_else(crate::esp::EspBackend::disabled),
            Arc::clone(&device_ports),
        );
        job_kinds.push(esp.kind());
        let flashes = crate::flash::Flashes::new(
            roms,
            disk_writer,
            dirs.as_ref().map(|dirs| dirs.data.as_path()),
            timing.backoff,
            seen_boards,
        );
        job_kinds.push(flashes.kind());
        let push_kind = atlas_files::PushKind::new();
        job_kinds.push(push_kind.clone());
        let app_update = crate::update::Updates::new(
            fetch,
            dirs.as_ref().map(|dirs| dirs.data.as_path()),
            scaled(crate::update::RETRY, retry_scale),
        );
        job_kinds.push(app_update.kind());

        let events = Events::new(1024);
        let holds = DeviceHolds::new();
        let jobs = open_jobs(dirs.as_ref(), job_kinds, &events, &holds, timing, &log).await;
        flashes.attach_push(push_kind, jobs.clone());
        let links = Arc::new(Links::default());
        links.set(link_list);
        let (updates, _) = broadcast::channel(256);

        let boards = crate::board::Boards::new(dirs.as_ref().map(|dirs| dirs.data.as_path()));
        #[cfg(feature = "sim")]
        if let Some(world) = &sim {
            boards.set_picker(world.picker());
        }
        let trust = crate::trust::Trust::new(dirs.as_ref().map(|dirs| dirs.data.as_path()));
        let core = Self {
            inner: Arc::new(Inner {
                mode,
                dirs,
                log,
                events: events.clone(),
                updates,
                latest: Mutex::new(BTreeMap::new()),
                dropped: Mutex::new(None),
                inventory: Mutex::new(inventory),
                store,
                save_wanted: Notify::new(),
                settings: Mutex::new(settings),
                links: Arc::clone(&links),
                teams,
                registry: registry.clone(),
                seen: Mutex::new(Seen::default()),
                jobs,
                holds: holds.clone(),
                scan: Mutex::new(None),
                sessions,
                boards,
                controllers: crate::controller::Controllers::new(),
                esp,
                device_ports,
                device_host,
                flashes,
                app_update,
                trust,
                local_server: crate::local_server::LocalNt4Server::new(),
                sim_cams,
                remembered: Arc::new(crate::open::Remembered::default()),
                opener: Mutex::new(None),
                window_launcher: Mutex::new(None),
                restarter: Mutex::new(None),
                #[cfg(feature = "sim")]
                sim,
                timing,
            }),
        };
        core.publish_inventory();
        core.publish_scan();
        core.publish_jobs();
        core.publish_settings();
        core.publish("app.notices", Value::from(notices));
        crate::trust::publish(&core);
        crate::robot_model::publish(&core);
        crate::local_server::publish(&core);
        if *core.mode() == Mode::Real {
            let startup_controllers: Vec<(String, String)> = core.with_inventory(|inventory| {
                inventory
                    .all()
                    .iter()
                    .filter(|r| {
                        r.key
                            .family()
                            .is_some_and(|f| f.as_str() == atlas_robot::SYSTEMCORE_FAMILY)
                            && !r.identity.address.trim().is_empty()
                    })
                    .map(|r| (r.key.to_string(), r.identity.address.clone()))
                    .collect()
            });
            if !startup_controllers.is_empty() {
                let deferred_core = core.clone();
                tokio::spawn(async move {
                    // Defer non-critical background controller Orion probes until after window first paint.
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    for (id, address) in startup_controllers {
                        crate::controller::probe_orion_in_background(
                            deferred_core.clone(),
                            id,
                            address,
                        );
                    }
                });
            }
        }

        // Subscribe before the scan starts, so its first event is not missed.
        let receiver = events.subscribe();
        tokio::spawn(core.clone().follow(receiver));
        tokio::spawn(core.clone().save_when_wanted());
        tokio::spawn(core.esp().clone().follow(core.clone()));
        tokio::spawn(Arc::clone(core.device_ports()).follow(core.clone()));
        tokio::spawn(core.flashes().clone().follow(core.clone()));
        let update_core = core.clone();
        let is_real_mode = *core.mode() == Mode::Real;
        tokio::spawn(async move {
            if is_real_mode {
                // Keep cold-start network/update checks off the first-paint critical path.
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            update_core.app_update().clone().follow(update_core).await;
        });
        let control = start_scan(registry, links, events, scan, holds);
        *lock(&core.inner.scan) = Some(control);
        #[cfg(feature = "sim")]
        if let Some(world) = core.sim() {
            world.settle(&core);
        }
        core
    }

    /// The app's own update.
    #[must_use]
    pub fn app_update(&self) -> &crate::update::Updates {
        &self.inner.app_update
    }

    /// The flash screens' state.
    #[must_use]
    pub fn flashes(&self) -> &crate::flash::Flashes {
        &self.inner.flashes
    }

    /// Espressif USB-serial device management (probe, flash, recover, watch).
    #[must_use]
    pub fn esp(&self) -> &crate::esp::EspManager {
        &self.inner.esp
    }

    #[must_use]
    pub fn mode(&self) -> &Mode {
        &self.inner.mode
    }

    #[must_use]
    pub fn log(&self) -> &Logger {
        &self.inner.log
    }

    #[must_use]
    pub fn dirs(&self) -> Option<&Dirs> {
        self.inner.dirs.as_ref()
    }

    /// The bus the scan and the jobs report on. A page's own job kinds report here too.
    #[must_use]
    pub fn events(&self) -> &Events {
        &self.inner.events
    }

    #[must_use]
    pub fn jobs(&self) -> &Jobs {
        &self.inner.jobs
    }

    /// The timing jobs run with: the board files' step bound ([`atlas_files::job_timing`]) and
    /// the backoff scaled by [`Options::retry_scale`].
    #[must_use]
    pub fn job_timing(&self) -> JobTiming {
        self.inner.timing
    }

    /// The session registry the scan keeps Orion nodes in, when the board driver is registered.
    #[must_use]
    pub fn sessions(&self) -> Option<&Arc<atlas_session::Sessions>> {
        self.inner.sessions.as_ref()
    }

    /// The board pages' shared state.
    #[must_use]
    pub fn boards(&self) -> &crate::board::Boards {
        &self.inner.boards
    }

    /// The controller package and gateway state (F6).
    #[must_use]
    pub fn controllers(&self) -> &crate::controller::Controllers {
        &self.inner.controllers
    }

    /// What opens secondary native windows (e.g. popped-out terminal) when running inside Tauri.
    #[must_use]
    pub fn window_launcher(&self) -> Arc<dyn crate::open::WindowLauncher> {
        lock(&self.inner.window_launcher)
            .clone()
            .unwrap_or_else(|| Arc::new(crate::open::NoWindowLauncher))
    }

    pub fn set_window_launcher(&self, launcher: Arc<dyn crate::open::WindowLauncher>) {
        *lock(&self.inner.window_launcher) = Some(launcher);
    }

    /// Restarts the Tauri app after a self-update is applied.
    #[must_use]
    pub fn restarter(&self) -> Arc<dyn crate::open::AppRestarter> {
        lock(&self.inner.restarter)
            .clone()
            .unwrap_or_else(|| Arc::new(crate::open::NoRestarter))
    }

    /// Whether this host can restart the app process itself (true inside Tauri desktop).
    #[must_use]
    pub fn can_restart(&self) -> bool {
        lock(&self.inner.restarter).is_some()
    }

    pub fn set_restarter(&self, restarter: Arc<dyn crate::open::AppRestarter>) {
        *lock(&self.inner.restarter) = Some(restarter);
        self.app_update().notify_dirty();
    }

    /// The trusted keys and the record of signature checks.
    #[must_use]
    pub fn trust(&self) -> &crate::trust::Trust {
        &self.inner.trust
    }

    /// The devices on this computer's USB serial ports, through the in-process local server.
    #[must_use]
    pub fn device_ports(&self) -> &Arc<crate::mcu::DevicePorts> {
        &self.inner.device_ports
    }

    /// The board driver's host for the in-process local server, updated when the gateway rebinds.
    #[must_use]
    pub fn device_host(&self) -> Option<&Arc<atlas_board::DeviceHost>> {
        self.inner.device_host.as_ref()
    }

    /// The built-in local NT4 server for bench use.
    #[must_use]
    pub fn local_server(&self) -> &crate::local_server::LocalNt4Server {
        &self.inner.local_server
    }

    /// The Gaia-bundled virtual camera (`helios-sim`) process & bundle manager.
    #[must_use]
    pub fn sim_cams(&self) -> &crate::sim_cam::SimCamManager {
        &self.inner.sim_cams
    }

    /// Gracefully stops and reaps all Atlas-spawned `helios-sim` processes.
    pub async fn shutdown_sim_cams(&self) {
        self.inner.sim_cams.shutdown_all().await;
    }

    /// What opens a folder or a page outside the app: the window's, else one that only
    /// remembers what was asked.
    #[must_use]
    pub fn opener(&self) -> Arc<dyn crate::open::Opener> {
        lock(&self.inner.opener)
            .clone()
            .unwrap_or_else(|| self.inner.remembered.clone())
    }

    pub fn set_opener(&self, opener: Arc<dyn crate::open::Opener>) {
        *lock(&self.inner.opener) = Some(opener);
    }

    /// What was asked to be opened where there is no window.
    #[must_use]
    pub fn opened(&self) -> Vec<String> {
        self.inner.remembered.asked()
    }

    /// Publishes the inventory again: something beside the records changed (a board's default
    /// slot was read).
    pub fn republish_inventory(&self) {
        self.publish_inventory();
    }

    #[must_use]
    pub fn holds(&self) -> &DeviceHolds {
        &self.inner.holds
    }

    /// The drivers registered with this core.
    #[must_use]
    pub fn registry(&self) -> &DriverRegistry {
        &self.inner.registry
    }

    /// The simulated devices, in the simulated mode.
    #[cfg(feature = "sim")]
    #[must_use]
    pub fn sim(&self) -> Option<&crate::sim::World> {
        self.inner.sim.as_ref()
    }

    /// Reads the inventory under its lock. Keep the closure short.
    pub fn with_inventory<T>(&self, read: impl FnOnce(&Inventory) -> T) -> T {
        read(&lock(&self.inner.inventory))
    }

    /// Changes the inventory, then publishes and saves it.
    pub fn change_inventory<T>(&self, change: impl FnOnce(&mut Inventory, u64) -> T) -> T {
        let result = change(&mut lock(&self.inner.inventory), now_ms());
        self.inventory_changed();
        result
    }

    // ----- topics ---------------------------------------------------------------------------

    /// Follows every update from now on.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<Update> {
        self.inner.updates.subscribe()
    }

    /// File gestures are transient. Never replay a drop when a page opens or reconnects.
    /// Keep the path in the core so the page can only load a file the user just dropped.
    pub(crate) fn file_drag(&self, paths: Option<&[PathBuf]>, hovering: bool) {
        let event = if let Some(paths) = paths {
            *lock(&self.inner.dropped) = match paths {
                [path] => Some(path.clone()),
                _ => None,
            };
            "drop"
        } else if hovering {
            "enter"
        } else {
            "leave"
        };
        let _ = self.inner.updates.send(Update {
            topic: "file-drag".into(),
            data: Value::String(event.into()),
        });
    }

    pub(crate) fn take_drop(&self) -> Result<PathBuf, crate::call::CallError> {
        let path = lock(&self.inner.dropped)
            .take()
            .ok_or_else(|| crate::call::CallError::from("Drop one file at a time."))?;
        if !path.is_file() {
            return Err(crate::call::CallError::from("Drop a readable local file."));
        }
        Ok(path)
    }

    /// The latest value of every topic.
    #[must_use]
    pub fn topics(&self) -> BTreeMap<String, Value> {
        lock(&self.inner.latest).clone()
    }

    /// Sets a topic's value and tells every subscriber. A value equal to the current one is not
    /// sent again.
    pub fn publish(&self, topic: &str, data: Value) {
        {
            let mut latest = lock(&self.inner.latest);
            if latest.get(topic) == Some(&data) {
                return;
            }
            latest.insert(topic.to_owned(), data.clone());
        }
        let _ = self.inner.updates.send(Update {
            topic: topic.to_owned(),
            data,
        });
    }

    /// Drops a topic (a page that closed). Subscribers are told with a null value.
    pub fn retire(&self, topic: &str) {
        if lock(&self.inner.latest).remove(topic).is_some() {
            let _ = self.inner.updates.send(Update {
                topic: topic.to_owned(),
                data: Value::Null,
            });
        }
    }

    fn publish_as<T: serde::Serialize>(&self, topic: &str, value: &T) {
        match serde_json::to_value(value) {
            Ok(data) => self.publish(topic, data),
            Err(error) => self.inner.log.ui_error(
                "core",
                &format!("topic {topic} could not be written: {error}"),
            ),
        }
    }

    /// Re-publishes the inventory topic (e.g. after a controller's live Orion status changes).
    pub fn refresh_inventory(&self) {
        self.publish_inventory();
    }

    fn publish_inventory(&self) {
        let mut view = self.with_inventory(|inventory| InventoryView::of(inventory, now_ms()));
        if let Some((target_id, port, new_id)) = self.inner.flashes.active_target() {
            crate::view::apply_active_flash(&mut view, &target_id, &port, new_id.as_deref());
        }
        let defaults = self.inner.boards.defaults();
        let ready_map = self.inner.controllers.orion_ready_snapshot();
        for device in &mut view.devices {
            device.default_version = defaults.get(&device.id).cloned();
            if device.role == Some("controller") {
                // A simulated controller is not probed: it has no Orion until it is given one.
                let probed = ready_map
                    .get(&device.id)
                    .copied()
                    .or((*self.mode() == Mode::Sim).then_some(false));
                device.orion_ready = controller_orion_ready(device.orion_ready, probed);
            }
        }
        self.publish_as(topic::INVENTORY, &view);
    }

    fn publish_scan(&self) {
        let links = self.inner.links.get();
        let seen = lock(&self.inner.seen);
        let view = ScanView {
            paused: seen.paused,
            links: links.clone(),
            first_round_done: links
                .iter()
                .all(|link| self.link_reported(&seen, &link.id, &link.kind)),
            problems: seen.problems.values().cloned().collect(),
        };
        drop(seen);
        self.publish_as(topic::SCAN, &view);
    }

    fn publish_jobs(&self) {
        self.publish_as(topic::JOBS, &self.inner.jobs.list());
    }

    fn publish_settings(&self) {
        let settings = lock(&self.inner.settings).clone();
        self.publish_as(topic::SETTINGS, &settings);
    }

    fn inventory_changed(&self) {
        let controllers_to_probe: Vec<(String, String)> = self.with_inventory(|inventory| {
            self.inner.teams.follow(inventory);
            if *self.mode() != Mode::Real {
                return Vec::new();
            }
            inventory
                .all()
                .iter()
                .filter(|r| {
                    r.presence == Presence::Online
                        && r.key
                            .family()
                            .is_some_and(|f| f.as_str() == atlas_robot::SYSTEMCORE_FAMILY)
                })
                .map(|r| (r.key.to_string(), r.identity.address.clone()))
                .collect()
        });
        self.publish_inventory();
        for (id, address) in controllers_to_probe {
            crate::controller::probe_orion_in_background(self.clone(), id, address);
        }
        self.inner.save_wanted.notify_one();
    }

    // ----- settings -------------------------------------------------------------------------

    #[must_use]
    pub fn settings(&self) -> Settings {
        lock(&self.inner.settings).clone()
    }

    /// Replaces the settings, publishes them and saves them. A value the app does not offer goes
    /// back to its default.
    pub async fn set_settings(&self, settings: Settings) -> Result<Settings, String> {
        let settings = settings.checked();
        *lock(&self.inner.settings) = settings.clone();
        self.publish_settings();
        self.app_update().notify_dirty();
        if let Some(dirs) = self.inner.dirs.clone() {
            let saved = settings.clone();
            tokio::task::spawn_blocking(move || saved.save(&dirs.settings()))
                .await
                .map_err(|error| error.to_string())?
                .map_err(|error| format!("the settings could not be saved: {error}"))?;
        }
        Ok(settings)
    }

    // ----- the scan -------------------------------------------------------------------------

    /// The manual off: the scan starts no new calls until it is resumed.
    pub fn pause_scan(&self) {
        if let Some(control) = lock(&self.inner.scan).as_ref() {
            control.pause_all();
        }
    }

    pub fn resume_scan(&self) {
        if let Some(control) = lock(&self.inner.scan).as_ref() {
            control.resume_all();
        }
    }

    /// Triggers an immediate discovery pass across every registered driver family without leaving
    /// the scanner paused, and wakes open board readers so rebooted boards reconnect immediately.
    pub fn scan_now(&self) {
        if let Some(control) = lock(&self.inner.scan).as_ref() {
            control.resume_all();
            for family in self.inner.registry.families() {
                control.ask_again(family);
            }
        }
        self.inner.boards.wake_all();
    }

    /// Whether every driver that serves this link has answered on it since the app opened. A
    /// link that is not there any more has nothing left to wait for.
    fn link_reported(&self, seen: &Seen, link: &LinkId, kind: &LinkKind) -> bool {
        self.inner.registry.for_link(kind).iter().all(|driver| {
            seen.present
                .contains_key(&(driver.manifest().family.clone(), link.clone()))
        })
    }

    async fn follow(self, mut receiver: broadcast::Receiver<Event>) {
        loop {
            match receiver.recv().await {
                Ok(event) => self.take(event),
                // Fell behind: the next round says everything again, and the job list is read whole.
                Err(broadcast::error::RecvError::Lagged(_)) => self.publish_jobs(),
                Err(broadcast::error::RecvError::Closed) => return,
            }
        }
    }

    fn take(&self, event: Event) {
        match event {
            Event::Identified {
                identity,
                capabilities,
            } => {
                let kind = self
                    .inner
                    .links
                    .kind_of(&identity.link)
                    // The link went away between the answer and this event: a routed network is
                    // the kind that claims least.
                    .unwrap_or(LinkKind::Ethernet);
                lock(&self.inner.seen).answered.insert(
                    (identity.link.clone(), identity.address.clone()),
                    identity.key.clone(),
                );
                let key = identity.key.clone();
                let outcome = {
                    let mut inventory = lock(&self.inner.inventory);
                    let outcome = inventory.observe(identity, kind, capabilities, now_ms());
                    // A robot's own device joins the robot of its team.
                    let key = inventory.resolve(&key);
                    crate::robot::place(&mut inventory, &key, now_ms());
                    outcome
                };
                // An answer is rare (a device is asked who it is when it appears and then about
                // once a minute), and even one that changes nothing else moves when each link
                // last answered, which is what the list shows a record's links by.
                let _: Outcome = outcome;
                self.inventory_changed();
            }
            Event::Discovered {
                family,
                link,
                addresses,
            } => {
                let usb_network = self.inner.links.kind_of(&link) == Some(LinkKind::UsbNetwork);
                lock(&self.inner.seen).discovered(family, link, usb_network, addresses);
                self.mark_absent();
                self.publish_scan();
            }
            Event::ProbeFailed {
                family,
                link,
                error,
                timed_out,
                attempt,
                retry_in_ms,
            } => {
                lock(&self.inner.seen).problems.insert(
                    (family.clone(), link.clone()),
                    ScanProblem {
                        family: family.to_string(),
                        link: link.to_string(),
                        error,
                        timed_out,
                        attempt,
                        retry_in_ms,
                    },
                );
                self.publish_scan();
            }
            Event::ProbeRecovered { family, link } => {
                lock(&self.inner.seen).problems.remove(&(family, link));
                self.publish_scan();
            }
            Event::ScanPaused { family: None } => {
                lock(&self.inner.seen).paused = true;
                self.publish_scan();
            }
            Event::ScanResumed { family: None } => {
                lock(&self.inner.seen).paused = false;
                self.publish_scan();
            }
            Event::Job { .. } => self.publish_jobs(),
            Event::StoreFailed { message } => self.inner.log.failed_call("jobs.save", "", &message),
            Event::Unanswered { .. }
            | Event::Settled { .. }
            | Event::ScanPaused { .. }
            | Event::ScanResumed { .. } => {}
        }
    }

    /// Marks absent the online records that no driver lists any more. See the module text for
    /// the rule.
    ///
    /// A record is still there when a driver lists an address it was seen at and nobody else
    /// has answered at that address since; an address that is listed but has not been asked who
    /// it is yet still counts for the record last seen there.
    fn mark_absent(&self) {
        let links = self.inner.links.get();
        let still_there: BTreeSet<DeviceKey> = {
            let seen = lock(&self.inner.seen);
            self.with_inventory(|inventory| {
                inventory
                    .all()
                    .into_iter()
                    .filter(|record| record.presence == Presence::Online)
                    .filter(|record| {
                        record.links.iter().any(|sighting| {
                            let answered = seen
                                .answered
                                .get(&(sighting.link.clone(), sighting.address.clone()));
                            let here = seen.listed(&sighting.link, &sighting.address)
                                && answered.is_none_or(|key| inventory.resolve(key) == record.key);
                            // Or a driver that serves this link has not answered yet.
                            let waiting = links.iter().any(|link| link.id == sighting.link)
                                && !self.link_reported(&seen, &sighting.link, &sighting.kind);
                            here || waiting
                        })
                    })
                    .map(|record| record.key.clone())
                    .collect()
            })
        };
        let gone = lock(&self.inner.inventory).mark_absent(&still_there, now_ms());
        if !gone.is_empty() {
            self.inventory_changed();
        }
    }

    /// Saves the inventory when it changed, at most every two seconds, off the async threads.
    async fn save_when_wanted(self) {
        let Some(store) = self.inner.store.clone() else {
            return;
        };
        loop {
            self.inner.save_wanted.notified().await;
            let inventory = lock(&self.inner.inventory).clone();
            let store = store.clone();
            let saved = tokio::task::spawn_blocking(move || store.save(&inventory)).await;
            if let Ok(Err(error)) = saved {
                self.inner
                    .log
                    .failed_call("inventory.save", "", &error.to_string());
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    /// Saves the inventory now. Called when the window closes.
    pub async fn save_now(&self) {
        if let Some(store) = self.inner.store.clone() {
            let inventory = lock(&self.inner.inventory).clone();
            let _ = tokio::task::spawn_blocking(move || store.save(&inventory)).await;
        }
        self.inner.log.flush();
    }
}

/// Opens the job list. A list that cannot be read is put aside (nothing in it is lost) and the
/// app opens with an empty one.
/// The jobs' timing as the core runs them: the board files' bounds with the backoff divided by
/// `retry_scale` ([`Options::retry_scale`]). Its cap is the one cap ([`atlas_types::RETRY_CAP`]), scaled.
#[must_use]
pub fn run_timing(retry_scale: u32) -> JobTiming {
    let mut timing = atlas_files::job_timing();
    timing.backoff = scaled(timing.backoff, retry_scale);
    timing
}

/// `backoff` with its first wait and its cap divided by `scale` (see [`Options::retry_scale`]).
#[must_use]
pub fn scaled(backoff: Backoff, scale: u32) -> Backoff {
    let scale = scale.max(1);
    Backoff {
        first: backoff.first / scale,
        cap: backoff.cap / scale,
    }
}

async fn open_jobs(
    dirs: Option<&Dirs>,
    kinds: Vec<Arc<dyn JobKind>>,
    events: &Events,
    holds: &DeviceHolds,
    timing: JobTiming,
    log: &Logger,
) -> Jobs {
    let path = match dirs {
        Some(dirs) => dirs.jobs(),
        // Nowhere to save: a path that is never written unless a job is submitted.
        None => std::env::temp_dir().join(format!("atlas-jobs-{}.json", std::process::id())),
    };
    let open = |path: std::path::PathBuf| {
        Jobs::open(path, kinds.clone(), events.clone(), timing, holds.clone())
    };
    match open(path.clone()).await {
        Ok(jobs) => jobs,
        Err(error) => {
            let aside = path.with_extension(format!("unreadable-{}.json", now_ms()));
            let moved = std::fs::rename(&path, &aside).is_ok();
            log.notice(&format!(
                "the saved job list could not be read ({error}); starting empty, the file was {}",
                if moved {
                    format!("kept at {}", aside.display())
                } else {
                    "left in place".into()
                }
            ));
            let fresh = if moved { path } else { aside };
            match open(fresh).await {
                Ok(jobs) => jobs,
                Err(error) => {
                    log.notice(&format!("the job list cannot be opened at all: {error}"));
                    open(std::env::temp_dir().join(format!("atlas-jobs-{}.json", now_ms())))
                        .await
                        .expect("an empty job list at a new path always opens")
                }
            }
        }
    }
}

#[cfg(test)]
mod discovery_tests {
    use super::{Family, LinkId, Seen};

    #[test]
    fn usb_network_loss_needs_two_misses_on_that_driver_and_link() {
        let mut seen = Seen::default();
        let network = LinkId::new("network");
        let rom = LinkId::new("boot");
        let board = Family::new("board");
        let boot = Family::new("loader");
        let scan = |seen: &mut Seen, peers: &[&str]| {
            seen.discovered(
                board.clone(),
                network.clone(),
                true,
                peers.iter().map(|s| (*s).to_owned()).collect(),
            );
        };
        scan(&mut seen, &["left", "right"]);
        seen.discovered(boot.clone(), rom.clone(), false, vec!["port".into()]);
        scan(&mut seen, &["left"]);
        seen.discovered(boot, rom.clone(), false, vec![]);
        seen.discovered(Family::new("other"), network.clone(), true, vec![]);
        assert!(!seen.listed(&rom, "port"));
        assert!(seen.listed(&network, "right"));
        scan(&mut seen, &["left", "right"]);
        scan(&mut seen, &["left"]);
        assert!(seen.listed(&network, "right"));
        scan(&mut seen, &["left"]);
        assert!(!seen.listed(&network, "right"));
        assert!(seen.listed(&network, "left"));
    }
}

#[cfg(test)]
mod controller_orion_ready_tests {
    use super::controller_orion_ready;

    #[test]
    fn a_live_orion_node_is_not_undone_by_a_missing_or_failed_probe() {
        assert_eq!(controller_orion_ready(Some(true), None), Some(true));
        assert_eq!(controller_orion_ready(Some(true), Some(false)), Some(true));
        assert_eq!(controller_orion_ready(None, Some(true)), Some(true));
        assert_eq!(controller_orion_ready(None, Some(false)), Some(false));
        assert_eq!(controller_orion_ready(None, None), None);
    }
}
