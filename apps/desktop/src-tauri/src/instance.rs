//! One running app per set of files: a second start of the app on the same data directory brings the running
//! app's window to the front and exits, instead of opening a second window over the same settings and inventory.
//!
//! The first start claims a local socket named after its data directory and listens on it; a later start finds it
//! there, says `focus` (and `open <page>` when started with `--open <page>`, so the running app shows that page), and
//! ends. An app from before `open` reads `focus` alone and still comes to the front. A start on other files (a test's own `ATLAS_DATA_DIR`) claims its own socket, so
//! it never reaches the person's running app. A socket left by an app that did not end cleanly answers nothing and
//! is taken over.
//!
//! GTK's app id (`enableGTKAppId`, see `window.rs`) also merges starts, but per session bus and whatever their files:
//! on one bus a start on other files is forwarded to the running app and ends without a word (seen 2026-12-09 in a
//! headless run). A test instance therefore runs on its own bus (`dbus-run-session`), where this claim is what keeps
//! one app per set of files. Unix only: elsewhere every start opens its own window (untested there).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// What a second start sends.
const FOCUS: &[u8] = b"focus\n";
/// What a second start sends after `focus` to show a page: `open <page>`.
const OPEN: &str = "open ";
/// The longest page a start may ask for (a route is short; this keeps a read bounded).
const PAGE_MOST: usize = 512;

/// The page `--open <page>` (or `--open=<page>`) asks for among a start's arguments: a route of the app's own, as
/// its hash (`#/board/<id>?tab=results`). Anything else is not a page and is ignored.
#[must_use]
pub fn page_arg<I: IntoIterator<Item = String>>(args: I) -> Option<String> {
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let page = if arg == "--open" {
            args.next()
        } else {
            arg.strip_prefix("--open=").map(str::to_string)
        };
        if let Some(page) = page {
            return is_page(&page).then_some(page);
        }
    }
    None
}

/// Whether `page` is one of the app's routes as a hash: `#/`, then printable text, bounded.
#[must_use]
pub fn is_page(page: &str) -> bool {
    page.starts_with("#/") && page.len() <= PAGE_MOST && !page.chars().any(char::is_control)
}

/// What a start found.
#[derive(Debug)]
pub enum Claim {
    /// This is the first start on these files: it listens for later ones.
    First(Listener),
    /// An app runs on these files and was asked to show its window.
    Running,
    /// No claim could be made (no runtime directory, a socket error): the app runs as before, unguarded.
    Unguarded(String),
}

/// The running app's end of the claim.
#[derive(Debug)]
pub struct Listener {
    #[cfg(unix)]
    socket: std::os::unix::net::UnixListener,
    path: PathBuf,
}

/// The socket for the files under `data`: in the runtime directory (`$XDG_RUNTIME_DIR`, else the temp directory),
/// named by a stable hash of the data directory's path, so the name stays short whatever the path.
#[must_use]
pub fn socket_for(data: &Path) -> PathBuf {
    // FNV-1a: stable across builds and Rust versions, so a newer build finds an older one's socket too.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in data.as_os_str().as_encoded_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .map_or_else(std::env::temp_dir, PathBuf::from);
    dir.join(format!("atlas-{hash:016x}.sock"))
}

/// Claims the files under `data` for this process, or asks the app that holds them to show its window (on `page`,
/// when one is given).
#[must_use]
pub fn claim(data: &Path, page: Option<&str>) -> Claim {
    claim_at(&socket_for(data), page)
}

#[cfg(unix)]
fn claim_at(path: &Path, page: Option<&str>) -> Claim {
    use std::os::unix::net::{UnixListener, UnixStream};
    for _ in 0..2 {
        match UnixListener::bind(path) {
            Ok(socket) => {
                return Claim::First(Listener {
                    socket,
                    path: path.to_path_buf(),
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
                match UnixStream::connect(path) {
                    Ok(mut running) => {
                        let _ = running.set_write_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut said = FOCUS.to_vec();
                        if let Some(page) = page.filter(|page| is_page(page)) {
                            said.extend_from_slice(format!("{OPEN}{page}\n").as_bytes());
                        }
                        return match running.write_all(&said) {
                            Ok(()) => Claim::Running,
                            Err(error) => Claim::Unguarded(format!(
                                "the running app did not take `focus`: {error}"
                            )),
                        };
                    }
                    // Nobody listens: an app that ended without removing it. Take it over.
                    Err(_) => {
                        let _ = std::fs::remove_file(path);
                    }
                }
            }
            Err(error) => return Claim::Unguarded(format!("{}: {error}", path.display())),
        }
    }
    Claim::Unguarded(format!(
        "{}: still in use after it was taken over",
        path.display()
    ))
}

#[cfg(not(unix))]
fn claim_at(_path: &Path, _page: Option<&str>) -> Claim {
    Claim::Unguarded("one-app guard is Unix only".into())
}

impl Listener {
    /// Calls `focus` on its own thread each time a later start asks, with the page it asked for if any, for as long
    /// as the process runs.
    pub fn serve(self, focus: impl Fn(Option<String>) + Send + 'static) {
        #[cfg(unix)]
        {
            let _ = std::thread::Builder::new()
                .name("atlas-instance".into())
                .spawn(move || {
                    for stream in self.socket.incoming() {
                        let Ok(mut stream) = stream else { continue };
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut said = Vec::new();
                        let limit = (FOCUS.len() + OPEN.len() + PAGE_MOST + 1) as u64;
                        let _ = (&mut stream).take(limit).read_to_end(&mut said);
                        if said.starts_with(FOCUS) {
                            let page = String::from_utf8_lossy(&said[FOCUS.len()..])
                                .lines()
                                .find_map(|line| line.strip_prefix(OPEN).map(str::to_string))
                                .filter(|page| is_page(page));
                            focus(page);
                        }
                    }
                    let _ = std::fs::remove_file(&self.path);
                });
        }
        #[cfg(not(unix))]
        let _ = focus;
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn a_second_start_on_the_same_files_asks_the_first_to_show_its_window() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.sock");
        let Claim::First(first) = claim_at(&path, None) else {
            panic!("the first start must claim the files");
        };
        let (told, heard) = mpsc::channel();
        first.serve(move |page| {
            let _ = told.send(page);
        });
        assert!(matches!(claim_at(&path, None), Claim::Running));
        let page = heard
            .recv_timeout(Duration::from_secs(5))
            .expect("the running app was asked to show its window");
        assert_eq!(page, None);
        // A third start asks for a page: the running app is told which.
        assert!(matches!(
            claim_at(&path, Some("#/board/raze%3Aa1?tab=results")),
            Claim::Running
        ));
        assert_eq!(
            heard
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .as_deref(),
            Some("#/board/raze%3Aa1?tab=results")
        );
        // What is not a page of the app is not passed on: the window still comes to the front.
        assert!(matches!(
            claim_at(&path, Some("javascript:alert(1)")),
            Claim::Running
        ));
        assert_eq!(heard.recv_timeout(Duration::from_secs(5)).unwrap(), None);
    }

    #[test]
    fn an_app_from_before_open_still_comes_to_the_front() {
        // The app as it was: reads exactly `focus\n` and nothing else.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.sock");
        let old = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let reader = std::thread::spawn(move || {
            let (mut stream, _) = old.accept().unwrap();
            let mut word = [0u8; FOCUS.len()];
            stream.read_exact(&mut word).unwrap();
            word == *FOCUS
        });
        assert!(matches!(
            claim_at(&path, Some("#/settings")),
            Claim::Running
        ));
        assert!(reader.join().unwrap());
    }

    #[test]
    fn the_page_is_read_from_the_start_arguments() {
        let args = |a: &[&str]| page_arg(a.iter().map(|s| (*s).to_string()));
        assert_eq!(
            args(&["--open", "#/board/x?tab=results"]).as_deref(),
            Some("#/board/x?tab=results")
        );
        assert_eq!(args(&["--open=#/settings"]).as_deref(), Some("#/settings"));
        assert_eq!(args(&[]), None);
        assert_eq!(args(&["--open"]), None);
        assert_eq!(args(&["--open", "https://example.com"]), None);
        assert_eq!(args(&["--open", "#/x\u{1}"]), None);
    }

    #[test]
    fn a_socket_left_by_an_app_that_ended_is_taken_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("b.sock");
        // Bound and dropped: the file stays, nobody listens.
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        assert!(path.exists());
        assert!(matches!(claim_at(&path, None), Claim::First(_)));
    }

    #[test]
    fn other_files_are_another_claim() {
        let one = socket_for(Path::new("/home/a/.local/share/atlas"));
        let two = socket_for(Path::new("/tmp/atlas-e2e-x/data"));
        assert_ne!(one, two);
        assert_eq!(one, socket_for(Path::new("/home/a/.local/share/atlas")));
        assert!(one.file_name().unwrap().len() < 40);
    }
}
