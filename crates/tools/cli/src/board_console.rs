//! `atlas console`: reads a running board's state on its USB gadget's ACM serial console, read-only.
//!
//! Only three fixed queries exist ([`Query`]): the slot report, lemnosd's watchdog lines from this boot's journal,
//! and `uptime`. Nothing typed is ever taken from the command line, so the reader can't write or change anything on
//! the board. Reason (coordinator ruling B, 2026-11-29): the first eMMC boot of a new image must show its slot
//! report and lemnosd's watchdog feed, and the PC has no network to the board's gadget.
//!
//! Safety rules, each with a test:
//! - The port is the ACM tty of the one USB device whose serial ends with `--board`, never this host's own console.
//! - The host side is put in raw mode first. A tty's default echo would send everything the board prints back to the
//!   board's shell as input.
//! - A console that asks for a login is refused before any query is typed: Atlas never logs in.
//! - The shell's answer is framed by markers it works out itself (`$((40+2))`), so the echo of the typed line can
//!   never pass for an answer.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long the console may take to answer the first Enter (a prompt or a login request).
const PROMPT_WAIT: Duration = Duration::from_millis(1500);
/// How long a query may take to finish.
const ANSWER_WAIT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(50);
/// What the answer may hold at most; the rest is cut.
const ANSWER_LIMIT: usize = 64 << 10;

const BEGIN: &str = "ATLAS-42-BEGIN";
const END: &str = "ATLAS-42-END";

/// The only things `atlas console` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Query {
    /// `lemnos slots info`.
    Slots,
    /// lemnosd's lines from this boot's journal that name the watchdog or its feed.
    Watchdog,
    /// `uptime`.
    Uptime,
}

impl Query {
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "slots" => Some(Self::Slots),
            "watchdog" => Some(Self::Watchdog),
            "uptime" => Some(Self::Uptime),
            _ => None,
        }
    }

    /// The board-side command. Each one only reads.
    #[must_use]
    pub fn command(self) -> &'static str {
        match self {
            Self::Slots => "lemnos slots info",
            Self::Watchdog => {
                "journalctl -b -u lemnosd -o short-monotonic --no-pager | grep -iE 'watchdog|feed'"
            }
            Self::Uptime => "uptime",
        }
    }
}

/// The line typed for `query`: the command between two markers the shell prints itself, then its exit status.
fn framed(query: Query) -> String {
    format!(
        "echo ATLAS-$((40+2))-BEGIN; {}; echo ATLAS-$((40+2))-END $?\r",
        query.command()
    )
}

/// The answer between the markers and the command's exit status, once the shell has printed the end marker.
fn answer(seen: &[u8]) -> Option<(String, i32)> {
    let text = String::from_utf8_lossy(seen);
    let begin = text.find(BEGIN)? + BEGIN.len();
    let rest = &text[begin..];
    let end = rest.find(END)?;
    let after = &rest[end + END.len()..];
    let line_end = after.find(['\r', '\n'])?;
    let status = after[..line_end].trim().parse().ok()?;
    Some((rest[..end].trim_matches(['\r', '\n']).to_string(), status))
}

/// Whether the console asks for a login or a password.
fn asks_login(seen: &[u8]) -> bool {
    let text = String::from_utf8_lossy(seen).to_ascii_lowercase();
    text.contains("login:") || text.contains("password")
}

fn usb_device_dir(node: &Path) -> Option<PathBuf> {
    let path = std::fs::canonicalize(node).ok()?;
    path.ancestors()
        .find(|dir| dir.join("idVendor").is_file())
        .map(Path::to_path_buf)
}

/// The ACM tty (such as `ttyACM0`) of the one USB device whose serial ends with `board`, with sysfs at `sys`.
///
/// # Errors
///
/// No such device, more than one, a device with no ACM port, or this host's own console.
pub fn find_tty(sys: &Path, board: &str) -> Result<String, String> {
    let board = board.trim().to_ascii_lowercase();
    if board.len() < 8 {
        return Err(format!(
            "--board {board:?} is too short to name one board (give at least the boot ROM's 8-digit serial)"
        ));
    }
    let class = sys.join("class").join("tty");
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(&class)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("ttyACM"))
        .filter_map(|name| {
            let device = usb_device_dir(&class.join(&name))?;
            let serial = std::fs::read_to_string(device.join("serial"))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            (!serial.is_empty() && serial.ends_with(&board)).then_some((name, device))
        })
        .collect();
    found.sort();
    let mut devices: Vec<&PathBuf> = found.iter().map(|(_, device)| device).collect();
    devices.dedup();
    let tty = match (found.first(), devices.len()) {
        (None, _) => {
            return Err(format!(
                "no serial console on USB for board {board} (is it running its OS, with the gadget up?)"
            ));
        }
        (Some(_), 2..) => {
            return Err(format!(
                "more than one USB device has a serial ending with {board}: give the whole serial"
            ));
        }
        (Some((name, _)), _) => name.clone(),
    };
    let own = std::fs::read_to_string(class.join("console/active")).unwrap_or_default();
    if own.split_whitespace().any(|name| name == tty) {
        return Err(format!("{tty} is this host's own console"));
    }
    Ok(tty)
}

/// Asks the shell on the tty at `path` one query and returns its answer and exit status.
///
/// # Errors
///
/// The port can't be opened or put in raw mode, the console asks for a login (nothing is typed after the first
/// Enter), or no answer comes in time.
#[cfg(unix)]
pub fn read_tty(path: &Path, query: Query) -> Result<(String, i32), String> {
    use std::io::{Read, Write};
    use std::os::unix::fs::OpenOptionsExt;

    use nix::fcntl::OFlag;
    use nix::sys::termios::{SetArg, cfmakeraw, tcgetattr, tcsetattr};

    let shown = path.display();
    let meta = std::fs::metadata(path).map_err(|error| format!("{shown}: {error}"))?;
    if !std::os::unix::fs::FileTypeExt::is_char_device(&meta.file_type()) {
        return Err(format!("{shown} isn't a serial device"));
    }
    let mut port = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags((OFlag::O_NOCTTY | OFlag::O_NONBLOCK).bits())
        .open(path)
        .map_err(|error| format!("{shown}: {error}"))?;
    // Raw before anything is read: no echo of the board's output back into its shell, no line editing.
    let mut mode = tcgetattr(&port).map_err(|error| format!("{shown}: {error}"))?;
    cfmakeraw(&mut mode);
    tcsetattr(&port, SetArg::TCSANOW, &mode).map_err(|error| format!("{shown}: {error}"))?;

    let mut seen: Vec<u8> = Vec::new();
    let pump = |seen: &mut Vec<u8>,
                port: &mut std::fs::File,
                wait: Duration,
                done: &dyn Fn(&[u8]) -> bool| {
        let deadline = Instant::now() + wait;
        let mut buffer = [0u8; 4096];
        loop {
            match port.read(&mut buffer) {
                Ok(0) => {}
                Ok(read) => {
                    seen.extend_from_slice(&buffer[..read]);
                    if seen.len() > ANSWER_LIMIT {
                        seen.drain(..seen.len() - ANSWER_LIMIT);
                    }
                    continue;
                }
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        || error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) => return Err(format!("{shown}: {error}")),
            }
            if done(seen) || Instant::now() >= deadline {
                return Ok(());
            }
            std::thread::sleep(POLL);
        }
    };
    let typed = |port: &mut std::fs::File, line: &str| {
        port.write_all(line.as_bytes())
            .and_then(|()| port.flush())
            .map_err(|error| format!("{shown}: {error}"))
    };

    // One Enter: the shell shows its prompt, or the console asks for a login.
    typed(&mut port, "\r")?;
    pump(&mut seen, &mut port, PROMPT_WAIT, &|seen| asks_login(seen))?;
    if asks_login(&seen) {
        return Err(format!(
            "{shown} asks for a login: Atlas never logs in, and nothing else was typed"
        ));
    }
    seen.clear();
    typed(&mut port, &framed(query))?;
    pump(&mut seen, &mut port, ANSWER_WAIT, &|seen| {
        answer(seen).is_some()
    })?;
    answer(&seen).ok_or_else(|| {
        if asks_login(&seen) {
            format!("{shown} asks for a login: Atlas never logs in")
        } else {
            format!(
                "{shown}: no answer to {:?} within {} s",
                query.command(),
                ANSWER_WAIT.as_secs()
            )
        }
    })
}

#[cfg(all(test, unix))]
mod tests {
    use std::io::{Read, Write};
    use std::os::fd::{AsRawFd, OwnedFd};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A fake board on a pty: a shell that answers the framed query, or a console that asks for a login.
    struct Board {
        slave: PathBuf,
        _slave_fd: OwnedFd,
        received: Arc<Mutex<Vec<u8>>>,
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    const OUTPUT: &str = "slot os-x running default, BOARD-OUTPUT-7f3";

    impl Board {
        fn start(login: bool) -> Self {
            let pty = nix::pty::openpty(None, None).expect("pty");
            let slave = std::fs::read_link(format!("/proc/self/fd/{}", pty.slave.as_raw_fd()))
                .expect("pty name");
            let mut master = std::fs::File::from(pty.master);
            nix::fcntl::fcntl(
                &master,
                nix::fcntl::FcntlArg::F_SETFL(nix::fcntl::OFlag::O_NONBLOCK),
            )
            .expect("nonblock");
            let received = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let (got, halt) = (received.clone(), stop.clone());
            let thread = std::thread::spawn(move || {
                let mut answered = false;
                let mut prompted = false;
                let mut buffer = [0u8; 4096];
                while !halt.load(Ordering::Relaxed) {
                    if let Ok(read) = master.read(&mut buffer) {
                        got.lock().unwrap().extend_from_slice(&buffer[..read]);
                    }
                    let text = String::from_utf8_lossy(&got.lock().unwrap()).into_owned();
                    if !prompted && text.contains('\r') {
                        prompted = true;
                        let _ = master.write_all(if login {
                            b"\r\nboard login: "
                        } else {
                            b"\r\n# "
                        });
                    }
                    if !login && !answered && text.contains("-END $?\r") {
                        answered = true;
                        // The echo of the typed line first, as a shell does, then the answer.
                        let reply = format!(
                            "echo ATLAS-$((40+2))-BEGIN; ...\r\n{BEGIN}\r\n{OUTPUT}\r\n{END} 0\r\n# "
                        );
                        let _ = master.write_all(reply.as_bytes());
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
            Self {
                slave,
                _slave_fd: pty.slave,
                received,
                stop,
                thread: Some(thread),
            }
        }

        fn received(&self) -> String {
            String::from_utf8_lossy(&self.received.lock().unwrap()).into_owned()
        }
    }

    impl Drop for Board {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    #[test]
    fn reads_the_answer_and_never_echoes_the_boards_output_back() {
        let board = Board::start(false);
        let (text, status) = read_tty(&board.slave, Query::Slots).expect("an answer");
        assert_eq!(text, OUTPUT);
        assert_eq!(status, 0);
        // Give a cooked tty's echo time to arrive, then: the board received only what Atlas typed.
        std::thread::sleep(Duration::from_millis(200));
        let received = board.received();
        assert!(
            !received.contains("BOARD-OUTPUT"),
            "the board's output came back to it as input: {received:?}"
        );
        assert_eq!(received, format!("\r{}", framed(Query::Slots)));
    }

    #[test]
    fn a_login_prompt_stops_before_any_query_is_typed() {
        let board = Board::start(true);
        let error = read_tty(&board.slave, Query::Slots).unwrap_err();
        assert!(error.contains("asks for a login"), "{error}");
        std::thread::sleep(Duration::from_millis(200));
        let received = board.received();
        assert_eq!(
            received, "\r",
            "only the first Enter was typed: {received:?}"
        );
    }

    #[test]
    fn the_echo_of_the_typed_line_is_never_an_answer() {
        let line = framed(Query::Watchdog);
        assert!(answer(line.as_bytes()).is_none());
        assert!(answer(format!("# {line}\n").as_bytes()).is_none());
        assert_eq!(
            answer(format!("# {line}\n{BEGIN}\r\na\r\nb\r\n{END} 1\r\n").as_bytes()),
            Some(("a\r\nb".to_string(), 1))
        );
    }

    #[test]
    fn only_three_fixed_queries() {
        assert_eq!(Query::parse("slots"), Some(Query::Slots));
        assert_eq!(Query::parse("watchdog"), Some(Query::Watchdog));
        assert_eq!(Query::parse("uptime"), Some(Query::Uptime));
        assert_eq!(Query::parse("reboot"), None);
        assert_eq!(Query::parse("lemnos slots info"), None);
    }

    fn sysfs(root: &Path, serials: &[(&str, &str)]) -> PathBuf {
        let sys = root.join("sys");
        std::fs::create_dir_all(sys.join("class/tty")).unwrap();
        for (index, (serial, tty)) in serials.iter().enumerate() {
            let device = sys.join(format!("devices/usb1/1-{index}"));
            std::fs::create_dir_all(device.join(format!("1-{index}:1.2/tty/{tty}"))).unwrap();
            std::fs::write(device.join("idVendor"), "1d6b\n").unwrap();
            std::fs::write(device.join("serial"), format!("{serial}\n")).unwrap();
            std::os::unix::fs::symlink(
                device.join(format!("1-{index}:1.2/tty/{tty}")),
                sys.join(format!("class/tty/{tty}")),
            )
            .unwrap();
        }
        sys
    }

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("atlas-board-console-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_port_of_the_one_board_with_that_serial() {
        let root = temp("find");
        let sys = sysfs(
            &root,
            &[
                ("0708c973b00a37bc", "ttyACM1"),
                ("a317bcbee5226d57", "ttyACM0"),
            ],
        );
        assert_eq!(find_tty(&sys, "b00a37bc").unwrap(), "ttyACM1");
        assert_eq!(find_tty(&sys, "0708C973B00A37BC").unwrap(), "ttyACM1");
        assert!(
            find_tty(&sys, "deadbeef")
                .unwrap_err()
                .contains("no serial console")
        );
        assert!(find_tty(&sys, "37bc").unwrap_err().contains("too short"));
        std::fs::create_dir_all(sys.join("class/tty/console")).unwrap();
        std::fs::write(sys.join("class/tty/console/active"), "tty1 ttyACM1\n").unwrap();
        assert!(
            find_tty(&sys, "b00a37bc")
                .unwrap_err()
                .contains("own console")
        );
        let _ = std::fs::remove_dir_all(&root);

        let root = temp("two");
        let sys = sysfs(
            &root,
            &[
                ("11111111b00a37bc", "ttyACM0"),
                ("22222222b00a37bc", "ttyACM1"),
            ],
        );
        assert!(
            find_tty(&sys, "b00a37bc")
                .unwrap_err()
                .contains("more than one")
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
