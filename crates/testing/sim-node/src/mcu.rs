//! A simulated microcontroller on a USB serial port: a pseudo-terminal whose far end speaks Orion's device
//! side of the wire, as a HeliOS MCU board does (HeliOS `boards/helios-mcu/src/orion.rs`).
//!
//! - **Its port.** The terminal's path is what a computer opens. Orion's `orion-serial-ports` finds the device by
//!   its hello and serves it as a resource named after it, `helios-<board>-<chip id as 12 hex digits>`.
//! - **Its calls.** Each is an action of that resource, of the call's name: arguments a JSON object, output JSON,
//!   a failure the board's words. It answers `snapshot`, `board.locate`, `board.journal`, `board.journal.units`,
//!   `board.software.restart` and `settings.set` (its one setting `brightness`), calls of the modules it states
//!   (`core`, `board`).
//! - **Its topics.** `<name>.board` (who it is and its modules), `<name>.board_fast` (each second: the API's
//!   `board_fast` shape, `ts_ms` its milliseconds since it started and `scalars` its numbers, as HeliOS's MCU board
//!   writes them) and `<name>.settings`, each one text field `json`.
//! - **Its journal** stamps each line with the milliseconds since the board started (it has no clock of its own)
//!   and answers a page as HeliOS's MCU board does (`log.rs` `page_of`): `after` or `before` a cursor, cut to
//!   fit its answer room, with `older`, `next` and `truncated`.
//! - **A restart** (`board.software.restart`) prints the ROM's software reset line as the chip starts again,
//!   outside any frame, as a real board does: Orion keeps it as the port's last words, and they are no fault.
//! - **A panic** ([`SimMcu::panic`]) prints its text on the port, outside any frame, and the board starts again
//!   at once, as a firmware that panics and resets does: its hello comes inside the session it had, and Orion
//!   keeps the text as the port's last fault. The next boot's journal says "previous boot panicked: …" and every
//!   `board` sample of that boot carries the text as `last_panic`; a clean restart drops it (HeliOS 3663b9e1).
//! - **A plain port** ([`SimMcu::plain`]) prints a boot line and says nothing of the wire: a board with no
//!   HeliOS firmware, which stays a port that can be flashed.
//!
//! The words are the simulation's own; the shape (names, calls, topics, JSON members) is HeliOS's.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use orion_device_actions::{ActionSpec, Actions, Heard as ActionHeard, Outcome, SendError};
use orion_device_core::{DeviceConfig, Event, NAME_MAX, StreamDevice};
use orion_device_topics::{Field, FieldType, Heard as TopicHeard, PublishError, TopicSpec, Topics};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use serde_json::{Value, json};

/// The longest frame the device takes and sends, as HeliOS's MCU board.
const RX: usize = 4608;
const TX: usize = 4608;
/// The journal's one unit, as HeliOS's MCU board names it.
pub const UNIT: &str = "helios-mcu";
/// The modules the simulated board states.
pub const MODULES: [&str; 2] = ["core", "board"];
/// The calls it answers, in the order it registers them.
pub const CALLS: [&str; 7] = [
    "snapshot",
    "board.locate",
    "board.journal",
    "board.journal.units",
    "board.software.restart",
    "settings.set",
    "board.hardware",
];
/// The longest answer it gives, as HeliOS's MCU board (`orion.rs` `ANSWER_OVERHEAD`): TX less a frame's room.
const ANSWER_MAX: usize = TX - 256;
/// The room a journal page's other members take beside its entries (`orion.rs` `PAGE_MEMBERS`).
const PAGE_MEMBERS: usize = 256;
/// How often the device loop runs.
const PASS: Duration = Duration::from_millis(2);
/// How often `board_fast` carries a new count.
const FAST_EVERY: Duration = Duration::from_secs(1);

static TOPIC_FIELDS: [Field; 1] = [Field::new("json", FieldType::Text, "")];
const TOPIC_BOARD_FAST: usize = 0;
const TOPIC_BOARD: usize = 1;
const TOPIC_SETTINGS: usize = 2;

/// Who the simulated board is.
#[derive(Clone, Debug)]
pub struct McuIdentity {
    /// The board's id.
    pub board: String,
    /// Its name on its dashboard.
    pub shown: String,
    /// Its chip.
    pub chip: String,
    /// The chip's unique id (a factory MAC address).
    pub chip_id: u64,
}

impl McuIdentity {
    /// The device's name, as HeliOS forms it: `helios-<board>-<chip id as 12 hex digits>`, at most
    /// [`NAME_MAX`] bytes.
    #[must_use]
    pub fn device_name(&self) -> String {
        let mut name = String::from("helios-");
        name.extend(self.board.chars().map(|c| {
            if c.is_ascii_alphanumeric() || "._:-".contains(c) {
                c
            } else {
                '-'
            }
        }));
        name.push_str(&format!("-{:012x}", self.chip_id & 0xFFFF_FFFF_FFFF));
        name.truncate(NAME_MAX);
        name
    }
}

/// What the test asks of the running board.
#[derive(Default)]
struct Control {
    stop: AtomicBool,
    /// Text to print as a panic, then start again.
    panic: Mutex<Option<String>>,
    /// How long to say nothing, then start again.
    quiet: Mutex<Option<Duration>>,
    /// Ends a quiet spell now.
    speak: AtomicBool,
    /// How many times `board.locate` was asked.
    located: AtomicU32,
    /// The most lines one `board.journal` read asked for; `u64::MAX` once a read named no `lines` (the whole
    /// journal).
    journal_lines: AtomicU64,
    /// The brightness setting, in percent, as the board last took it.
    brightness: AtomicU32,
    /// The longest answer, when a test shrinks it; 0 is [`ANSWER_MAX`].
    answer_max: AtomicUsize,
}

impl Control {
    /// The bytes a journal page's entries may take.
    fn budget(&self) -> usize {
        match self.answer_max.load(Ordering::Relaxed) {
            0 => ANSWER_MAX,
            n => n,
        }
        .saturating_sub(PAGE_MEMBERS)
    }
}

/// One simulated board on its pseudo-terminal. Dropped, it stops and its port goes with it.
pub struct SimMcu {
    path: PathBuf,
    name: Option<String>,
    control: Arc<Control>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for SimMcu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SimMcu")
            .field("path", &self.path)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl SimMcu {
    /// A HeliOS board `identity` on a new pseudo-terminal, saying hello.
    ///
    /// # Errors
    ///
    /// When the terminal could not be made.
    pub fn start(identity: McuIdentity) -> io::Result<Self> {
        let (master, path) = pty()?;
        let control = Arc::new(Control::default());
        control.brightness.store(100, Ordering::Relaxed);
        let name = identity.device_name();
        let thread = std::thread::Builder::new().name("sim-mcu".into()).spawn({
            let control = Arc::clone(&control);
            move || Board::new(identity).run(master, &control)
        })?;
        Ok(Self {
            path,
            name: Some(name),
            control,
            thread: Some(thread),
        })
    }

    /// A port with no HeliOS firmware: it prints `boot` once and then says nothing.
    ///
    /// # Errors
    ///
    /// When the terminal could not be made.
    pub fn plain(boot: &str) -> io::Result<Self> {
        let (mut master, path) = pty()?;
        let control = Arc::new(Control::default());
        let boot = boot.to_owned();
        let thread = std::thread::Builder::new()
            .name("sim-mcu-plain".into())
            .spawn({
                let control = Arc::clone(&control);
                move || {
                    let _ = master.write_all(boot.as_bytes());
                    let mut sink = [0_u8; 256];
                    while !control.stop.load(Ordering::Relaxed) {
                        let _ = master.read(&mut sink);
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
            })?;
        Ok(Self {
            path,
            name: None,
            control,
            thread: Some(thread),
        })
    }

    /// The port a computer opens.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The device's name, its resource's: `None` for a plain port.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Prints `text` on the port as a panicking firmware does, and starts the board again.
    pub fn panic(&self, text: &str) {
        *self
            .control
            .panic
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(text.to_owned());
    }

    /// Says nothing for `time`, reading and dropping what comes, then starts again and says hello: a board in a
    /// long reboot, in its ROM loader, or whose port another program held.
    pub fn quiet(&self, time: Duration) {
        *self
            .control
            .quiet
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(time);
    }

    /// Ends a quiet spell now: the board starts again and says hello.
    pub fn speak(&self) {
        self.control.speak.store(true, Ordering::Relaxed);
    }

    /// How many times the board was asked to show where it is.
    #[must_use]
    pub fn located(&self) -> u32 {
        self.control.located.load(Ordering::Relaxed)
    }

    /// The most lines one journal read asked for: `u64::MAX` once a read named no `lines`, 0 before any read.
    #[must_use]
    pub fn journal_lines(&self) -> u64 {
        self.control.journal_lines.load(Ordering::Relaxed)
    }

    /// The brightness setting the board holds, in percent.
    #[must_use]
    pub fn brightness(&self) -> u32 {
        self.control.brightness.load(Ordering::Relaxed)
    }

    /// Makes the board's answers at most `bytes` long, as a board with a smaller TX buffer: a journal page is then
    /// cut sooner and says `truncated`. 0 goes back to the board's own room.
    pub fn set_answer_max(&self, bytes: usize) {
        self.control.answer_max.store(bytes, Ordering::Relaxed);
    }
}

impl Drop for SimMcu {
    fn drop(&mut self) {
        self.control.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A pseudo-terminal: its master, non-blocking, and the path of the end a computer opens.
fn pty() -> io::Result<(File, PathBuf)> {
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
    grantpt(&master)?;
    unlockpt(&master)?;
    let path = ptsname(&master, Vec::new())?;
    rustix::io::ioctl_fionbio(&master, true)?;
    let path = path
        .into_string()
        .map_err(|_| io::Error::other("the terminal's path is not UTF-8"))?;
    Ok((File::from(master), PathBuf::from(path)))
}

/// One line of the board's journal.
struct Line {
    seq: u64,
    ts_ms: u64,
    text: String,
}

/// A journal page: its entries, and where the pages beside it start.
struct Page {
    entries: Vec<Value>,
    older: Option<u64>,
    next: u64,
    truncated: bool,
}

/// A call the link has not taken yet.
struct Answer {
    call: u64,
    outcome: Outcome,
    output: Vec<u8>,
    detail: String,
    restart_after: bool,
}

/// The board's firmware: its session, its actions and topics, and its journal.
struct Board {
    identity: McuIdentity,
    name: &'static str,
    specs: &'static [ActionSpec; CALLS.len()],
    topic_specs: &'static [TopicSpec; 3],
    device: Box<StreamDevice<RX, TX>>,
    actions: Actions<{ CALLS.len() }>,
    topics: Topics<3>,
    journal: Vec<Line>,
    seq: u64,
    boots: u32,
    answers: Vec<Answer>,
    tx: Box<[u8; TX]>,
    tx_len: usize,
    tx_pos: usize,
    board_dirty: bool,
    /// The text of the panic before this boot, the `board` entry's `last_panic` in every sample of the boot
    /// (HeliOS 3663b9e1 api/board.toml: "so a subscriber that comes late still sees it; a clean boot drops it").
    last_panic: Option<String>,
    settings_dirty: bool,
    brightness: u8,
    fast_due: Instant,
    started: Instant,
}

impl Board {
    fn new(identity: McuIdentity) -> Self {
        let name: &'static str = Box::leak(identity.device_name().into_boxed_str());
        let specs: &'static [ActionSpec; CALLS.len()] =
            Box::leak(Box::new(CALLS.map(|call| {
                ActionSpec::on_resource(call, name, "a simulated HeliOS MCU call")
            })));
        let topic = |suffix: &str, max_payload: u32| TopicSpec {
            name: Box::leak(format!("{name}.{suffix}").into_boxed_str()),
            fields: &TOPIC_FIELDS,
            history: 2,
            expiry_ms: 0,
            max_payload,
        };
        let topic_specs: &'static [TopicSpec; 3] = Box::leak(Box::new([
            topic("board_fast", 2048),
            topic("board", 1024),
            topic("settings", 512),
        ]));
        let mut board = Self {
            identity,
            name,
            specs,
            topic_specs,
            device: Box::new(StreamDevice::new(DeviceConfig::new(name))),
            actions: Actions::new(specs),
            topics: Topics::new(topic_specs),
            journal: Vec::new(),
            seq: 0,
            boots: 0,
            answers: Vec::new(),
            tx: Box::new([0; TX]),
            tx_len: 0,
            tx_pos: 0,
            board_dirty: false,
            last_panic: None,
            settings_dirty: false,
            brightness: 100,
            fast_due: Instant::now(),
            started: Instant::now(),
        };
        board.boot();
        board
    }

    /// Starts the firmware (again): a new session, and the boot lines in the journal.
    fn boot(&mut self) {
        self.boots += 1;
        // A boot starts clean; a panic's boot sets the text again after this.
        self.last_panic = None;
        *self.device = StreamDevice::new(DeviceConfig::new(self.name));
        self.actions = Actions::new(self.specs);
        self.topics = Topics::new(self.topic_specs);
        self.answers.clear();
        self.tx_len = 0;
        self.tx_pos = 0;
        self.started = Instant::now();
        let boot = format!(
            "boot {}: {} on {}, chip id {:012x}",
            self.boots, self.identity.shown, self.identity.chip, self.identity.chip_id
        );
        self.log(boot);
        self.log(format!(
            "orion: device {}, {} calls, 3 topics",
            self.name,
            CALLS.len()
        ));
    }

    fn log(&mut self, text: String) {
        self.seq += 1;
        let ts_ms = self.uptime_ms();
        self.journal.push(Line {
            seq: self.seq,
            ts_ms,
            text,
        });
        if self.journal.len() > 500 {
            self.journal.remove(0);
        }
    }

    /// Milliseconds since the firmware started.
    fn uptime_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// The `board_fast` sample: HeliOS api/board.toml `shape.board_fast`, with numbers named as HeliOS's MCU board
    /// names them (`boards/helios-mcu/src/lib.rs` `board_fast_json`).
    fn board_fast_json(&self) -> String {
        let ts_ms = self.uptime_ms();
        json!({
            "ts_ms": ts_ms,
            "live": true,
            "imu": { "quat": null, "accel": null, "gyro": null, "mag": null, "euler": null, "euler_fused": false, "rate_hz": null },
            "scalars": {
                "fps": 60.0,
                "avg_ms": 16.1,
                "p99_ms": 16.9,
                "heap_free_kb": 212,
                "temp_c": 41.5,
                "uptime_s": ts_ms / 1000,
                "seq": ts_ms / 1000,
            },
            "pipeline": { "camera": "" },
        })
        .to_string()
    }

    fn run(mut self, mut port: File, control: &Control) {
        let epoch = Instant::now();
        let mut rx = [0_u8; 512];
        while !control.stop.load(Ordering::Relaxed) {
            let panic = control
                .panic
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            let quiet = control
                .quiet
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            if let Some(time) = quiet {
                let until = Instant::now() + time;
                control.speak.store(false, Ordering::Relaxed);
                while Instant::now() < until
                    && !control.stop.load(Ordering::Relaxed)
                    && !control.speak.swap(false, Ordering::Relaxed)
                {
                    let _ = port.read(&mut rx);
                    std::thread::sleep(Duration::from_millis(20));
                }
                self.boot();
            }
            if let Some(text) = panic {
                self.flush(&mut port);
                let _ = port.write_all(text.as_bytes());
                self.log(format!("panic: {}", text.lines().next().unwrap_or("")));
                self.boot();
                let text = text.trim().to_owned();
                self.log(format!("previous boot panicked: {text}"));
                self.last_panic = Some(text);
            }
            let now_ms =
                u32::try_from(epoch.elapsed().as_millis() & u128::from(u32::MAX)).unwrap_or(0);
            let mut runs: Vec<(usize, u64, Vec<u8>)> = Vec::new();
            loop {
                let n = match port.read(&mut rx) {
                    Ok(n) => n,
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => 0,
                    // The computer closed its end (a pty reads EIO then): nothing came.
                    Err(_) => 0,
                };
                if n == 0 {
                    break;
                }
                let (actions, topics) = (&mut self.actions, &mut self.topics);
                let (mut board_open, mut settings_open) = (false, false);
                self.device.receive(&rx[..n], |_, frame| {
                    if let TopicHeard::Open { topic, .. } | TopicHeard::Demand { topic, .. } =
                        topics.handle(frame)
                    {
                        board_open |= topic == TOPIC_BOARD;
                        settings_open |= topic == TOPIC_SETTINGS;
                    }
                    if let ActionHeard::Run {
                        action, call, args, ..
                    } = actions.handle(frame)
                    {
                        runs.push((action, call, args.to_vec()));
                    }
                });
                self.board_dirty |= board_open;
                self.settings_dirty |= settings_open;
            }
            for (action, call, args) in runs {
                let Some(name) = CALLS.get(action) else {
                    continue;
                };
                let args: Value = if args.is_empty() {
                    json!({})
                } else {
                    serde_json::from_slice(&args).unwrap_or_else(|_| json!({}))
                };
                let result = self.answer(name, &args, control);
                let restart_after = *name == "board.software.restart" && result.is_ok();
                let (outcome, output, detail) = match result {
                    Ok(value) => (
                        Outcome::Succeeded,
                        value.to_string().into_bytes(),
                        String::new(),
                    ),
                    Err(words) => (Outcome::Failed, Vec::new(), words),
                };
                self.answers.push(Answer {
                    call,
                    outcome,
                    output,
                    detail,
                    restart_after,
                });
            }
            self.device.link.poll(now_ms);
            while let Some(event) = self.device.link.next_event() {
                match event {
                    Event::Connected { .. } => {
                        self.board_dirty = true;
                        self.settings_dirty = true;
                        let line = format!("orion: connected as {}", self.name);
                        self.log(line);
                    }
                    Event::Disconnected => {
                        self.answers.clear();
                        self.log("orion: disconnected".into());
                    }
                    Event::Rejected(reason) => self.log(format!("orion: rejected: {reason:?}")),
                }
            }
            self.flush(&mut port);
            self.topics.poll(&mut self.device.link, now_ms);
            self.flush(&mut port);
            self.actions.poll(&mut self.device.link, now_ms);
            self.flush(&mut port);
            let mut restart = false;
            while let Some(answer) = self.answers.first() {
                let sent = self.actions.finish(
                    &mut self.device.link,
                    answer.call,
                    answer.outcome,
                    &answer.output,
                    &answer.detail,
                );
                if matches!(sent, Err(SendError::Busy)) {
                    break;
                }
                let answer = self.answers.remove(0);
                restart |= answer.restart_after;
                self.flush(&mut port);
            }
            let time_ns = u64::from(now_ms) * 1_000_000;
            if self.board_dirty && self.publish(TOPIC_BOARD, time_ns, &self.board_json(), &mut port)
            {
                self.board_dirty = false;
            }
            let settings = self.settings_json().to_string();
            if self.settings_dirty && self.publish(TOPIC_SETTINGS, time_ns, &settings, &mut port) {
                self.settings_dirty = false;
            }
            if Instant::now() >= self.fast_due {
                let fast = self.board_fast_json();
                if self.publish(TOPIC_BOARD_FAST, time_ns, &fast, &mut port) {
                    self.fast_due = Instant::now() + FAST_EVERY;
                }
            }
            if restart && self.tx_pos == self.tx_len {
                self.log("restart asked".into());
                let rom = format!(
                    "ESP-ROM:{}\r\nrst:0x3 (RTC_SW_SYS_RST),boot:0x8 (SPI_FAST_FLASH_BOOT)\r\n",
                    self.identity.chip
                );
                let _ = port.write_all(rom.as_bytes());
                self.boot();
            }
            std::thread::sleep(PASS);
        }
    }

    /// The `board` topic's data: who the board is and what it serves.
    fn board_json(&self) -> String {
        let mut board = json!({
            "id": self.name,
            "board": self.identity.board,
            "shown": self.identity.shown,
            "chip": self.identity.chip,
            "version": "sim",
            "api": 1,
            "modules": MODULES,
        });
        if let Some(text) = &self.last_panic {
            board["last_panic"] = json!(text);
        }
        board.to_string()
    }

    fn answer(&mut self, name: &str, args: &Value, control: &Control) -> Result<Value, String> {
        let text = |key: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        match name {
            "snapshot" => Ok(json!({
                "version": "sim",
                "mode": "sim",
                "topics": {
                    "settings": self.settings_json(),
                    format!("board:{}", self.name): serde_json::from_str::<Value>(&self.board_json()).unwrap_or(Value::Null),
                },
            })),
            "board.locate" => {
                control.located.fetch_add(1, Ordering::Relaxed);
                self.log("locate: flashing the lights".into());
                Ok(json!("flashing the lights"))
            }
            "board.journal" => {
                let unit = text("unit");
                if !unit.is_empty() && unit != UNIT {
                    return Ok(
                        json!({ "entries": [], "cursor": null, "older": null, "next": null, "truncated": false }),
                    );
                }
                let asked = args.get("lines").and_then(Value::as_u64);
                control
                    .journal_lines
                    .fetch_max(asked.unwrap_or(u64::MAX), Ordering::Relaxed);
                let lines = asked.and_then(|n| usize::try_from(n).ok()).unwrap_or(300);
                let cursor = |key: &str| {
                    let given = text(key);
                    if given.is_empty() {
                        return Ok(None);
                    }
                    given.parse::<u64>().map(Some).map_err(|_| {
                        format!("board.journal: `{key}` {given:?} is not a cursor of this board")
                    })
                };
                let (after, before) = (cursor("after")?, cursor("before")?);
                if after.is_some() && before.is_some() {
                    return Err(
                        "board.journal: ask for the lines `after` a cursor or `before` one, not both"
                            .into(),
                    );
                }
                let page = self.page(after, before, lines, control.budget());
                Ok(json!({
                    "entries": page.entries,
                    "cursor": page.next.to_string(),
                    "older": page.older.map(|seq| seq.to_string()),
                    "next": page.next.to_string(),
                    "truncated": page.truncated,
                }))
            }
            "board.journal.units" => Ok(json!({ "units": [UNIT] })),
            // The board's entry lists no hardware entries: an MCU board's readings are on `board_fast` (HeliOS
            // 9854579b `orion.rs`).
            "board.hardware" => Ok(json!({ "hardware": [], "next": null })),
            "settings.set" => {
                let Some(given) = args.as_object() else {
                    return Err("settings.set takes an object".into());
                };
                for (key, value) in given {
                    match (key.as_str(), value) {
                        ("brightness", Value::Null) => self.brightness = 100,
                        ("brightness", value) => {
                            self.brightness = value
                                .as_u64()
                                .filter(|v| *v <= 100)
                                .and_then(|v| u8::try_from(v).ok())
                                .ok_or("settings.set: `brightness` is a percent, 0 to 100")?;
                        }
                        (other, _) => {
                            return Err(format!("settings.set: `{other}` is not a setting"));
                        }
                    }
                }
                control
                    .brightness
                    .store(self.brightness.into(), Ordering::Relaxed);
                self.settings_dirty = true;
                Ok(Value::Null)
            }
            "board.software.restart" => Ok(Value::Null),
            other => Err(format!("{other} is not on this board")),
        }
    }

    /// The `settings` topic's data: the one setting this board keeps.
    fn settings_json(&self) -> Value {
        json!({ "brightness": self.brightness })
    }

    /// A journal page, as HeliOS's MCU board cuts one (`log.rs` `page_of`): with `after` alone the oldest `lines`
    /// after it, else the newest `lines` before `before` (or the newest of all); then as many as fit `budget`
    /// bytes, keeping the oldest going forward and the newest going back. `older` is the page's first line when an
    /// older one is kept, `next` its last (or the line before where an empty page starts), `truncated` that the
    /// budget cut it.
    fn page(&self, after: Option<u64>, before: Option<u64>, lines: usize, budget: usize) -> Page {
        let window: Vec<&Line> = self
            .journal
            .iter()
            .filter(|line| after.is_none_or(|a| line.seq > a))
            .filter(|line| before.is_none_or(|b| line.seq < b))
            .collect();
        let forward = after.is_some() && before.is_none();
        let take = lines.min(window.len());
        let chosen = if forward {
            &window[..take]
        } else {
            &window[window.len() - take..]
        };
        let render = |line: &Line| {
            json!({
                "source": "memory",
                "ts_ms": line.ts_ms,
                "unit": UNIT,
                "ident": null,
                "level": "info",
                "text": line.text,
            })
        };
        let mut used = 0;
        let mut fits = |line: &&Line| {
            let len = render(line).to_string().len() + 1;
            let fit = used + len <= budget;
            if fit {
                used += len;
            }
            fit
        };
        let n = if forward {
            chosen.iter().take_while(|line| fits(line)).count()
        } else {
            chosen.iter().rev().take_while(|line| fits(line)).count()
        };
        let kept = if forward {
            &chosen[..n]
        } else {
            &chosen[chosen.len() - n..]
        };
        let last = self.journal.last().map_or(self.seq, |line| line.seq);
        let start = kept.first().map_or_else(
            || before.or(after.map(|a| a + 1)).unwrap_or(last + 1),
            |line| line.seq,
        );
        Page {
            entries: kept.iter().map(|line| render(line)).collect(),
            older: self
                .journal
                .iter()
                .any(|line| line.seq < start)
                .then_some(start),
            next: kept.last().map_or(start.saturating_sub(1), |line| line.seq),
            truncated: n < chosen.len(),
        }
    }

    /// Publishes `data` on `topic`; `true` once it went, or when it never can.
    fn publish(&mut self, topic: usize, time_ns: u64, data: &str, port: &mut File) -> bool {
        match self
            .topics
            .publish(&mut self.device.link, topic, 0, time_ns, data.as_bytes())
        {
            Ok(_) => {
                self.flush(port);
                true
            }
            Err(
                PublishError::NotOpen
                | PublishError::Link(SendError::Busy | SendError::NotConnected),
            ) => false,
            Err(_) => true,
        }
    }

    /// Writes what the session hands out, as much as the port takes now.
    fn flush(&mut self, port: &mut File) {
        loop {
            if self.tx_pos == self.tx_len {
                self.tx_len = self.device.transmit(&mut self.tx[..]);
                self.tx_pos = 0;
                if self.tx_len == 0 {
                    return;
                }
            }
            match port.write(&self.tx[self.tx_pos..self.tx_len]) {
                Ok(0) | Err(_) => return,
                Ok(n) => self.tx_pos += n,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Board, McuIdentity};

    /// A board whose journal holds its 2 boot lines and lines 3..=12 "line <n>".
    fn board() -> Board {
        let mut board = Board::new(McuIdentity {
            board: "esp32-c3-147".into(),
            shown: "ESP32-C3 1.47".into(),
            chip: "esp32c3".into(),
            chip_id: 1,
        });
        for n in 3..=12 {
            board.log(format!("line {n}"));
        }
        board
    }

    fn texts(page: &super::Page) -> Vec<&str> {
        page.entries
            .iter()
            .map(|entry| entry["text"].as_str().unwrap_or(""))
            .collect()
    }

    /// Paged as HeliOS's MCU board pages (`log.rs` `page_of`): the newest first, back with `before`, forward with
    /// `after`, and a page cut to its room says so and keeps the lines nearest where it started.
    #[test]
    fn the_journal_pages_as_the_board_pages() {
        let board = board();
        let newest = board.page(None, None, 4, usize::MAX);
        assert_eq!(texts(&newest), ["line 9", "line 10", "line 11", "line 12"]);
        assert_eq!(
            (newest.older, newest.next, newest.truncated),
            (Some(9), 12, false)
        );

        let back = board.page(None, newest.older, 100, usize::MAX);
        assert_eq!(back.entries.len(), 8);
        assert_eq!(
            (back.older, back.next),
            (None, 8),
            "the oldest page has no older one"
        );

        let forward = board.page(Some(2), None, 3, usize::MAX);
        assert_eq!(texts(&forward), ["line 3", "line 4", "line 5"]);
        assert_eq!((forward.older, forward.next), (Some(3), 5));

        // Room for two lines and not three, whatever their stamps (each well under 100 s).
        let one = super::json!({
            "source": "memory", "ts_ms": 99_999, "unit": super::UNIT, "ident": null, "level": "info", "text": "line 12",
        })
        .to_string()
        .len();
        let room = 2 * (one + 1);
        let cut = board.page(None, None, 4, room);
        assert_eq!(
            texts(&cut),
            ["line 11", "line 12"],
            "going back keeps the newest"
        );
        assert!(cut.truncated);
        let cut = board.page(Some(2), None, 4, room);
        assert_eq!(
            texts(&cut),
            ["line 3", "line 4"],
            "going forward keeps the oldest"
        );
        assert!(cut.truncated);

        let nothing = board.page(Some(12), None, 4, usize::MAX);
        assert!(nothing.entries.is_empty());
        assert_eq!((nothing.next, nothing.truncated), (12, false));
    }

    /// The device is named as HeliOS names it (`Identity::device_name`).
    #[test]
    fn the_device_is_named_as_helios_names_it() {
        let identity = McuIdentity {
            board: "esp32-c5-147".into(),
            shown: "ESP32-C5 1.47".into(),
            chip: "esp32c5".into(),
            chip_id: 0x0a1b_2c3d_4e5f,
        };
        assert_eq!(identity.device_name(), "helios-esp32-c5-147-0a1b2c3d4e5f");
    }
}
