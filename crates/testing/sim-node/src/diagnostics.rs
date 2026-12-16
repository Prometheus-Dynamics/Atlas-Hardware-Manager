//! The simulated board's diagnostics capture (`board.diagnostics.capture` and `.fetch`, HeliOS `docs/diagnostics.md`):
//! HeliOS's own code, the `helios-diagnostics` crate helios-api serves (HeliOS d964c40b), pointed at the simulated
//! board's folders. What a capture reads is the simulated board's: a `/proc` of its own services, the programs'
//! outputs from files, a Styx control socket that answers `list`, and a root helper that answers with HeliOS's
//! `root_answer`. Never the PC's own journal or processes.
//!
//! What a test can make happen ([`Faults`]): the board's security switch on (the caller is Orion's name for who
//! asked, so the app's local session is refused by HeliOS's own rule), Styx's control socket taking the ask and never
//! answering (the `styx` part times out and the others are kept), and the pieces fetched carrying one wrong byte
//! (the archive's hash, which the answer still gives right, does not match what arrives).

use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use helios_diagnostics::{Ask, Places};
use serde_json::{Value, json};

/// What a test makes the simulated capture do; each is off at start.
#[derive(Debug, Default)]
pub struct Faults {
    /// The board's security switch is on: only an operator or root may capture or fetch.
    pub security_on: AtomicBool,
    /// Styx's control socket takes the ask and never answers.
    pub styx_silent: AtomicBool,
    /// Each piece fetched has one byte changed on the way.
    pub corrupt: AtomicBool,
    /// The caller as the board sees it, in place of the one Orion names: a run another node forwarded is
    /// `peer:<node>` (Orion `Request::Run::caller`), which the switch refuses. The simulated board is reached
    /// directly, as an enrolled operator, so this stands in for a board reached through another node.
    pub caller: std::sync::Mutex<Option<String>>,
}

/// The simulated board's capture: its folders, the Styx control socket and root helper that answer it, and the
/// captures running on their own threads.
#[derive(Debug)]
pub struct SimDiagnostics {
    places: Places,
    board: String,
    faults: Arc<Faults>,
    stop: Arc<AtomicBool>,
    helper: Option<JoinHandle<()>>,
    done_tx: Sender<(u64, Result<Value, String>)>,
    done_rx: Receiver<(u64, Result<Value, String>)>,
}

/// The services a simulated `/proc` runs, with a thread each beside the main one.
const PROCESSES: [(u32, &str); 3] = [(101, "helios-api"), (102, "styx-service"), (103, "lemnosd")];

impl SimDiagnostics {
    /// The capture of board `board`, its folders under `root` (made fresh), the faults `faults`.
    ///
    /// # Errors
    ///
    /// If its folders, files or socket cannot be made.
    pub fn start(root: &Path, board: &str, faults: Arc<Faults>) -> Result<Self, String> {
        let _ = fs::remove_dir_all(root);
        let at = |p: &str| root.join(p);
        let places = Places {
            captures: at("captures"),
            collect: at("collect"),
            security_view: at("security"),
            root_helper: at("root-helper"),
            styx_control: at("styx-control.sock"),
            proc: at("proc"),
            os_release: at("os-release"),
            programs: Some(at("programs")),
        };
        seed(&places).map_err(|e| format!("the simulated capture's files: {e}"))?;
        let listener = UnixListener::bind(&places.styx_control)
            .map_err(|e| format!("the simulated Styx control socket: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let helper = {
            let (stop, faults, places) = (Arc::clone(&stop), Arc::clone(&faults), places.clone());
            std::thread::Builder::new()
                .name("sim-diagnostics".into())
                .spawn(move || serve(&listener, &places, &faults, &stop))
                .map_err(|e| e.to_string())?
        };
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        Ok(Self {
            places,
            board: board.to_owned(),
            faults,
            stop,
            helper: Some(helper),
            done_tx,
            done_rx,
        })
    }

    /// Takes call `name` of run `call` asked by `caller`: a fetch is answered now, a capture on its own thread
    /// (its answer comes from [`SimDiagnostics::done`]). `None` when the answer comes later.
    pub fn call(
        &self,
        call: u64,
        name: &str,
        args: &Value,
        caller: &str,
    ) -> Option<Result<Value, String>> {
        self.say_switch();
        let forwarded = self
            .faults
            .caller
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let caller = forwarded.as_deref().unwrap_or(caller);
        match name {
            "board.diagnostics.capture" => {
                let (places, board, caller, done) = (
                    self.places.clone(),
                    self.board.clone(),
                    caller.to_owned(),
                    self.done_tx.clone(),
                );
                let ask = Ask {
                    journal_seconds: args["journal_seconds"].as_u64().unwrap_or(600),
                    helios: json!({ "simulated": true, "faults": [] }),
                };
                let spawned = std::thread::Builder::new()
                    .name("sim-capture".into())
                    .spawn(move || {
                        let answer = helios_diagnostics::capture(
                            &places,
                            &board,
                            env!("CARGO_PKG_VERSION"),
                            &caller,
                            &ask,
                        );
                        let _ = done.send((call, answer));
                    });
                match spawned {
                    Ok(_) => None,
                    Err(e) => Some(Err(e.to_string())),
                }
            }
            "board.diagnostics.fetch" => Some(self.fetch(args, caller)),
            other => Some(Err(format!("{other} is not a diagnostics call"))),
        }
    }

    /// The captures that finished since the last look: each run's answer.
    pub fn done(&self) -> Vec<(u64, Result<Value, String>)> {
        self.done_rx.try_iter().collect()
    }

    fn fetch(&self, args: &Value, caller: &str) -> Result<Value, String> {
        let mut piece = helios_diagnostics::fetch(
            &self.places,
            caller,
            args["name"].as_str().unwrap_or_default(),
            args["offset"].as_u64().unwrap_or(0),
            args["length"]
                .as_u64()
                .unwrap_or(helios_diagnostics::PIECE_MAX),
        )?;
        if self.faults.corrupt.load(Ordering::SeqCst) {
            use base64::Engine as _;
            let engine = base64::engine::general_purpose::STANDARD;
            let mut data = engine
                .decode(piece["data_base64"].as_str().unwrap_or_default())
                .map_err(|e| e.to_string())?;
            if let Some(byte) = data.first_mut() {
                *byte ^= 0x5a;
            }
            piece["data_base64"] = json!(engine.encode(&data));
        }
        Ok(piece)
    }

    /// The security view as Lemnos renders it: absent is off, `on` is on.
    fn say_switch(&self) {
        if self.faults.security_on.load(Ordering::SeqCst) {
            let _ = fs::write(&self.places.security_view, "on\n");
        } else {
            let _ = fs::remove_file(&self.places.security_view);
        }
    }
}

impl Drop for SimDiagnostics {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(helper) = self.helper.take() {
            let _ = helper.join();
        }
    }
}

/// Styx's control socket and the root helper, until `stop`: `list` is answered with the simulated camera's line
/// (never while Styx is made silent: the connection is held, unanswered), and an ask in the root helper's folder with
/// HeliOS's own answer.
fn serve(listener: &UnixListener, places: &Places, faults: &Faults, stop: &AtomicBool) {
    let mut held: Vec<UnixStream> = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        while let Ok((mut conn, _)) = listener.accept() {
            if faults.styx_silent.load(Ordering::SeqCst) {
                held.push(conn);
                continue;
            }
            let _ = conn.set_nonblocking(false);
            let _ = conn.set_read_timeout(Some(Duration::from_secs(1)));
            let mut line = [0u8; 5];
            if conn.read_exact(&mut line).is_ok() && &line == b"list\n" {
                let _ = conn.write_all(b"camera cam0 state=streaming isp active=1 reason=-\nok\n");
            }
        }
        // The ask goes once it is answered: read while its asker was still writing it, it was empty and refused,
        // and taking it away then left the capture waiting its 9 s for nothing (gate, 2026-12-11).
        if places.root_helper.join("ask").exists()
            && helios_diagnostics::root_answer(&places.root_helper, &places.proc).is_ok()
        {
            let _ = fs::remove_file(places.root_helper.join("ask"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The simulated board's files a capture reads.
fn seed(places: &Places) -> std::io::Result<()> {
    for dir in [
        &places.captures,
        &places.root_helper,
        &places.proc.join("pressure"),
        &places.collect.join("styx"),
    ] {
        fs::create_dir_all(dir)?;
    }
    let proc = |name: &str, text: &str| fs::write(places.proc.join(name), text);
    proc("version", "Linux version 6.12.0-sim (simulated board)\n")?;
    proc("uptime", "1234.50 4321.00\n")?;
    proc("loadavg", "0.20 0.15 0.10 1/120 4242\n")?;
    proc(
        "meminfo",
        "MemTotal:        4045312 kB\nMemAvailable:    3145728 kB\n",
    )?;
    for kind in ["cpu", "memory", "io"] {
        proc(
            &format!("pressure/{kind}"),
            "some avg10=0.00 avg60=0.00 avg300=0.00 total=0\n",
        )?;
    }
    for (pid, comm) in PROCESSES {
        let process = places.proc.join(pid.to_string());
        fs::create_dir_all(process.join("fd"))?;
        fs::write(process.join("comm"), format!("{comm}\n"))?;
        for (tid, thread) in [(pid, comm), (pid + 1000, "worker")] {
            let task = process.join(format!("task/{tid}"));
            fs::create_dir_all(&task)?;
            fs::write(task.join("comm"), format!("{thread}\n"))?;
            fs::write(task.join("stat"), format!("{tid} ({thread}) S 1 2 3\n"))?;
            fs::write(task.join("wchan"), "do_epoll_wait\n")?;
            fs::write(task.join("stack"), "[<0>] do_epoll_wait+0x0/0x0\n")?;
        }
    }
    fs::write(
        &places.os_release,
        "NAME=\"Simulated board\"\nID=sim\nVERSION_ID=sim\n",
    )?;
    fs::write(
        places.collect.join("styx/cameras.txt"),
        "cam0 streaming 640x480 30 fps\n",
    )?;
    let programs = places.programs.as_deref().unwrap_or(Path::new("programs"));
    fs::create_dir_all(programs)?;
    fs::write(
        programs.join("journalctl.txt"),
        "Dec 10 09:00:00 sim helios-api[101]: helios-api: serving\n\
         Dec 10 09:00:01 sim styx-service[102]: cam0: streaming 640x480\n",
    )?;
    fs::write(
        programs.join("systemctl.txt"),
        "helios-api.service loaded active running HeliOS board API\n",
    )?;
    fs::write(
        programs.join("df.txt"),
        "Filesystem 1K-blocks Used Available Use% Mounted on\n/dev/root 2097152 1048576 1048576 50% /\n",
    )?;
    Ok(())
}

/// Where a board's capture keeps its folders: beside its comm core's socket, as its add-ons are.
#[must_use]
pub fn root_beside(socket: &Path) -> PathBuf {
    socket
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("helios-diagnostics")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(diagnostics: &SimDiagnostics) -> Result<Value, String> {
        for _ in 0..400 {
            if let Some((_, answer)) = diagnostics.done().pop() {
                return answer;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("the capture did not finish");
    }

    /// A capture reads only the simulated board's files, every part is kept, and fetched whole its hash is the
    /// answer's; a silent Styx times out its own part only; a corrupted piece arrives changed; the switch on
    /// refuses a local caller with HeliOS's words.
    #[test]
    fn the_simulated_capture_is_helios_code_on_the_simulated_board() {
        let dir = tempfile::tempdir().unwrap();
        let faults = Arc::new(Faults::default());
        let diagnostics =
            SimDiagnostics::start(&dir.path().join("d"), "sim-board", Arc::clone(&faults)).unwrap();
        assert!(
            diagnostics
                .call(1, "board.diagnostics.capture", &json!({}), "local:1000")
                .is_none()
        );
        let answer = wait(&diagnostics).unwrap();
        let parts = answer["parts"].as_array().unwrap();
        assert_eq!(parts.len(), 8);
        assert!(
            parts.iter().all(|p| p["ok"] == json!(true)),
            "every part is kept: {parts:?}"
        );
        let name = answer["name"].as_str().unwrap();
        let size = answer["bytes"].as_u64().unwrap();
        let mut whole = Vec::new();
        while (whole.len() as u64) < size {
            let piece = diagnostics
                .call(
                    2,
                    "board.diagnostics.fetch",
                    &json!({"name": name, "offset": whole.len()}),
                    "local:1000",
                )
                .unwrap()
                .unwrap();
            use base64::Engine as _;
            whole.extend(
                base64::engine::general_purpose::STANDARD
                    .decode(piece["data_base64"].as_str().unwrap())
                    .unwrap(),
            );
        }
        use sha2::Digest as _;
        let digest: String = sha2::Sha256::digest(&whole)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(digest, answer["sha256"].as_str().unwrap());
        let journal = String::from_utf8_lossy(&whole);
        assert!(
            journal.contains("helios-api: serving"),
            "the simulated journal is in it"
        );

        faults.styx_silent.store(true, Ordering::SeqCst);
        diagnostics.call(3, "board.diagnostics.capture", &json!({}), "local:1000");
        let answer = wait(&diagnostics).unwrap();
        let styx = answer["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "styx")
            .unwrap()
            .clone();
        assert_eq!(styx["ok"], json!(false));
        assert!(
            styx["error"]
                .as_str()
                .unwrap()
                .contains("did not answer within"),
            "{styx}"
        );
        assert!(
            answer["parts"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p["ok"] == json!(true))
                .count()
                == 7
        );

        faults.corrupt.store(true, Ordering::SeqCst);
        let piece = diagnostics
            .call(
                4,
                "board.diagnostics.fetch",
                &json!({"name": answer["name"]}),
                "local:1000",
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            piece["sha256"], answer["sha256"],
            "the archive's hash is still given right"
        );

        faults.security_on.store(true, Ordering::SeqCst);
        diagnostics.call(5, "board.diagnostics.capture", &json!({}), "local:1000");
        assert_eq!(
            wait(&diagnostics).unwrap_err(),
            helios_diagnostics::refusal("local:1000")
        );
        assert!(
            diagnostics
                .call(6, "board.diagnostics.capture", &json!({}), "operator:abc")
                .is_none()
        );
        assert!(
            wait(&diagnostics).is_ok(),
            "an operator is admitted with the switch on"
        );
        *faults.caller.lock().unwrap() = Some("peer:gateway".into());
        diagnostics.call(7, "board.diagnostics.capture", &json!({}), "operator:abc");
        assert_eq!(
            wait(&diagnostics).unwrap_err(),
            helios_diagnostics::refusal("peer:gateway"),
            "a forwarded caller is the board's caller"
        );
    }
}
