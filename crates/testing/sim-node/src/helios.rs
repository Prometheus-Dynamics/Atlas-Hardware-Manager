//! A simulated helios-api on the simulated node: its own Orion program beside the node logic, as
//! helios-api is beside lemnosd on a board. It offers the board API over Orion in the shape HeliOS
//! gives it (HeliOS `crates/helios-api/src/orion_api.rs`, `api/board.toml`), for the calls Atlas's
//! Logs and Restart use:
//!
//! - the board is the resource `helios-<family>-<serial>` ([`resource_name`]), with a record listing its
//!   actions by full name (`<resource>.<call>`);
//! - each call is an action of the same name on that resource, JSON in and out; a failed call fails
//!   with its error as the detail;
//! - `board.journal` (`unit`, `lines`, `after`): the newest lines of one unit or of all, oldest first,
//!   with the cursor of the last; with `after`, only the lines after it. One line is added every
//!   [`LINE_EVERY`], so following finds new lines;
//! - `board.journal.units`: the units with lines, sorted;
//! - `board.software.restart`: answers null and adds the line a restart leaves.
//!
//! The checks and their words are helios-api's (`journal.rs` `Ask::from_args`). It is a test aid for the
//! app's pages; nothing here stands for a board's behaviour beyond these shapes.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use orion::actions::{ActionDecl, Outcome, Registration, Request, Target};
use orion::provider::ResourceState;
use orion::records::{RecordClass, RecordEntry};
use orion::types::{HlcTimestamp, ResourceName};
use orion::{Address, Orion};
use orion_msg_records::{Offered, ResourceDescription, ResourceRecord};
use orion_wire::body::encode_fields;
use orion_wire::{Bytes, List};
use serde_json::{Value, json};

/// The program name it connects as (a board's is `helios-api`).
pub const PROGRAM: &str = "helios-api";
/// The calls it offers.
pub const CALLS: [&str; 3] = [
    "board.journal",
    "board.journal.units",
    "board.software.restart",
];
/// How often a new journal line comes.
pub const LINE_EVERY: Duration = Duration::from_secs(1);
/// helios-api's most lines in one answer (`journal.rs` `MAX_LINES`).
const MAX_LINES: u64 = 5000;
/// How often the loop wakes when nothing is asked.
const TICK: Duration = Duration::from_millis(20);

/// The board's resource: `helios-` and its board id (`<family>:<serial>`), every character a resource
/// name may not hold, and the `:`, made a `-`; at most 48 bytes (HeliOS `orion_api.rs`
/// `resource_name`).
#[must_use]
pub fn resource_name(board_id: &str) -> String {
    let mut name = String::from("helios-");
    name.extend(board_id.chars().map(|c| {
        if c.is_ascii_alphanumeric() || "._-".contains(c) {
            c
        } else {
            '-'
        }
    }));
    name.truncate(48);
    name
}

/// One journal line.
#[derive(Clone, Debug)]
struct Line {
    ts_ms: u64,
    unit: &'static str,
    level: &'static str,
    text: String,
}

/// The journal: the lines the board starts with, one more each [`LINE_EVERY`].
#[derive(Debug)]
struct Journal {
    lines: Vec<Line>,
    started: Instant,
    ticks: u64,
}

fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

impl Journal {
    fn new() -> Self {
        let at = wall_ms().saturating_sub(10_000);
        let line = |n: u64, unit, level, text: &str| Line {
            ts_ms: at + n * 100,
            unit,
            level,
            text: text.to_owned(),
        };
        Self {
            lines: vec![
                line(0, "kernel", "info", "Booting Linux on physical CPU 0x0"),
                line(1, "lemnosd.service", "info", "lemnosd: 6 devices ready"),
                line(
                    2,
                    "orion-comm.service",
                    "info",
                    "orion: listening on 0.0.0.0:9200",
                ),
                line(
                    3,
                    "styx-service.service",
                    "warn",
                    "styx: cam1 has no processed stream",
                ),
                line(
                    4,
                    "helios-api.service",
                    "info",
                    "helios-api: serving on :5800",
                ),
                line(
                    5,
                    "helios-api.service",
                    "error",
                    "helios-api: calibration: no session",
                ),
            ],
            started: Instant::now(),
            ticks: 0,
        }
    }

    /// Adds the lines that came since the last look.
    fn tick(&mut self) {
        let due = self.started.elapsed().as_millis() / LINE_EVERY.as_millis();
        while u128::from(self.ticks) < due {
            self.ticks += 1;
            self.lines.push(Line {
                ts_ms: wall_ms(),
                unit: "helios-api.service",
                level: "info",
                text: format!("helios-api: heartbeat {}", self.ticks),
            });
        }
    }

    /// A line's cursor: its place, as one printable word.
    fn cursor(index: usize) -> String {
        format!("s=sim;i={index:x}")
    }

    fn after(cursor: &str) -> Option<usize> {
        let hex = cursor.strip_prefix("s=sim;i=")?;
        usize::from_str_radix(hex, 16).ok()
    }

    /// `board.journal`, checked as helios-api checks it.
    fn read(&self, args: &Value) -> Result<Value, String> {
        let text = |key: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
        };
        let unit = text("unit");
        if let Some(unit) = unit
            && !unit
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"@._-:\\".contains(&b))
        {
            return Err(format!("`{unit}` is not a unit name"));
        }
        let after = match text("after") {
            Some(cursor) => Some(
                Self::after(cursor)
                    .ok_or_else(|| "the cursor is not one the journal gave".to_owned())?,
            ),
            None => None,
        };
        let lines = args
            .get("lines")
            .and_then(Value::as_u64)
            .unwrap_or(300)
            .clamp(1, MAX_LINES);
        let lines = usize::try_from(lines).unwrap_or(usize::MAX);
        let picked: Vec<(usize, &Line)> = self
            .lines
            .iter()
            .enumerate()
            .filter(|(index, line)| {
                after.is_none_or(|after| *index > after)
                    && unit.is_none_or(|unit| line.unit == unit)
            })
            .collect();
        let newest = &picked[picked.len().saturating_sub(lines)..];
        let cursor = newest
            .last()
            .map(|(index, _)| Self::cursor(*index))
            .or_else(|| text("after").map(str::to_owned));
        let entries: Vec<Value> = newest
            .iter()
            .map(|(_, line)| {
                json!({
                    "source": "journal",
                    "ts_ms": line.ts_ms,
                    "unit": line.unit,
                    "ident": Value::Null,
                    "level": line.level,
                    "text": line.text,
                })
            })
            .collect();
        Ok(json!({ "entries": entries, "cursor": cursor }))
    }

    fn units(&self) -> Value {
        let mut units: Vec<&str> = self.lines.iter().map(|line| line.unit).collect();
        units.sort_unstable();
        units.dedup();
        json!({ "units": units })
    }

    fn answer(&mut self, name: &str, args: &[u8]) -> Result<Value, String> {
        let args: Value = if args.is_empty() {
            json!({})
        } else {
            serde_json::from_slice(args).map_err(|e| format!("the arguments are not JSON: {e}"))?
        };
        self.tick();
        match name {
            "board.journal" => self.read(&args),
            "board.journal.units" => Ok(self.units()),
            "board.software.restart" => {
                self.lines.push(Line {
                    ts_ms: wall_ms(),
                    unit: "helios-api.service",
                    level: "info",
                    text: "helios-api: restart asked; the board's applications restart".to_owned(),
                });
                Ok(Value::Null)
            }
            other => Err(format!("no call named `{other}`")),
        }
    }
}

/// A running simulated helios-api. Dropping it stops it; its actions go with its session.
#[derive(Debug)]
pub struct SimHelios {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl SimHelios {
    /// Connects to the comm core at `socket` as the board `board_id` and serves until dropped.
    ///
    /// # Errors
    ///
    /// If it cannot connect, register its actions or write its record.
    pub fn start(socket: &std::path::Path, board_id: &str) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let socket = socket.to_path_buf();
        let resource = resource_name(board_id);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("sim-helios".into())
            .spawn(move || match Served::open(&socket, &resource) {
                Ok(mut served) => {
                    let _ = ready_tx.send(Ok(()));
                    served.run(&flag);
                }
                Err(error) => {
                    let _ = ready_tx.send(Err(error));
                }
            })
            .map_err(|error| error.to_string())?;
        ready_rx
            .recv_timeout(crate::DEADLINE)
            .map_err(|_| "the simulated helios-api did not start".to_owned())??;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for SimHelios {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Served {
    _orion: Orion,
    requests: Registration,
    journal: Journal,
}

impl Served {
    fn open(socket: &std::path::Path, name: &str) -> Result<Self, String> {
        let orion = Orion::connect(&Address::Local(socket.to_path_buf()), PROGRAM)
            .map_err(|e| e.to_string())?;
        let resource: ResourceName = name
            .parse()
            .map_err(|e| format!("{name:?} is not a resource name: {e}"))?;
        let mut requests = None;
        for call in CALLS {
            requests = Some(
                orion
                    .register_action(
                        &ActionDecl {
                            name: call,
                            target: Target::Resource(resource.clone()),
                            description: "simulated helios-api",
                        },
                        crate::bridge::policy(),
                    )
                    .map_err(|e| e.to_string())?,
            );
        }
        write_record(&orion, &resource)?;
        Ok(Self {
            _orion: orion,
            requests: requests.expect("CALLS is not empty"),
            journal: Journal::new(),
        })
    }

    fn run(&mut self, stop: &AtomicBool) {
        while !stop.load(Ordering::SeqCst) {
            match self.requests.wait(TICK) {
                Ok(Some(Request::Run {
                    call, name, args, ..
                })) => {
                    let (outcome, output, detail) = match self.journal.answer(&name, &args) {
                        Ok(value) => (Outcome::Succeeded, value.to_string(), String::new()),
                        Err(detail) => (Outcome::Failed, String::new(), detail),
                    };
                    if self
                        .requests
                        .finish_with_code(call, outcome, 0, output.as_bytes(), &detail)
                        .is_err()
                    {
                        return;
                    }
                }
                Ok(_) => {}
                Err(_) => return,
            }
        }
    }
}

/// The resource's record, as helios-api writes it: kind `device`, its actions by full name.
fn write_record(orion: &Orion, resource: &ResourceName) -> Result<(), String> {
    let name = resource.as_str();
    let actions: Vec<String> = CALLS.iter().map(|call| format!("{name}.{call}")).collect();
    let actions: Vec<Offered<'_>> = actions.iter().map(|name| Offered { name }).collect();
    let description = ResourceDescription {
        topics: List::default(),
        actions: List::new(&actions),
        labels: List::default(),
    };
    let too_long = |_| format!("{name}: too much for a record");
    let mut attributes = vec![0_u8; 4096];
    let len = encode_fields(&description, &mut attributes).map_err(too_long)?;
    let record = ResourceRecord {
        name: resource.clone(),
        kind: "device",
        node: orion.welcomed().node,
        state: ResourceState::Ready,
        attributes: Bytes(&attributes[..len]),
    };
    let mut value = vec![0_u8; len + 512];
    let len = encode_fields(&record, &mut value).map_err(too_long)?;
    orion
        .records()
        .put(&[RecordEntry {
            class: RecordClass::Resource,
            key: name,
            stamp: HlcTimestamp::ZERO,
            deleted: false,
            value: Bytes(&value[..len]),
        }])
        .map_err(|e| format!("record {name}: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_journal_reads_as_helios_api_gives_it() {
        let mut journal = Journal::new();
        let all = journal.answer("board.journal", b"").unwrap();
        assert_eq!(all["entries"].as_array().unwrap().len(), 6);
        let cursor = all["cursor"].as_str().unwrap().to_owned();
        let api = journal
            .answer(
                "board.journal",
                br#"{"unit":"helios-api.service","lines":1}"#,
            )
            .unwrap();
        assert_eq!(api["entries"][0]["level"], "error");
        let after = journal
            .answer(
                "board.journal",
                format!(r#"{{"after":"{cursor}"}}"#).as_bytes(),
            )
            .unwrap();
        assert_eq!(after["entries"].as_array().unwrap().len(), 0);
        assert_eq!(after["cursor"], cursor.as_str());
        journal.answer("board.software.restart", b"").unwrap();
        let after = journal
            .answer(
                "board.journal",
                format!(r#"{{"after":"{cursor}"}}"#).as_bytes(),
            )
            .unwrap();
        assert!(
            after["entries"][0]["text"]
                .as_str()
                .unwrap()
                .contains("restart asked")
        );
        assert_eq!(
            journal
                .answer("board.journal", br#"{"unit":"a b"}"#)
                .unwrap_err(),
            "`a b` is not a unit name"
        );
        assert_eq!(
            journal
                .answer("board.journal", br#"{"after":"x"}"#)
                .unwrap_err(),
            "the cursor is not one the journal gave"
        );
        assert_eq!(
            journal.answer("board.journal.units", b"").unwrap()["units"][0],
            "helios-api.service"
        );
    }

    #[test]
    fn the_resource_is_named_as_helios_api_names_it() {
        assert_eq!(
            resource_name("simulated:0123456789abcdef"),
            "helios-simulated-0123456789abcdef"
        );
        assert_eq!(resource_name(&"x".repeat(80)).len(), 48);
    }
}
