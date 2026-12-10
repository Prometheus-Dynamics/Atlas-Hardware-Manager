//! One running app per set of files: a second start of the app on the same data directory brings the running
//! app's window to the front and exits, instead of opening a second window over the same settings and inventory.
//!
//! The first start claims a local socket named after its data directory and listens on it; a later start finds it
//! there, says `focus`, and ends. A start on other files (a test's own `ATLAS_DATA_DIR`) claims its own socket, so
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

/// Claims the files under `data` for this process, or asks the app that holds them to show its window.
#[must_use]
pub fn claim(data: &Path) -> Claim {
    claim_at(&socket_for(data))
}

#[cfg(unix)]
fn claim_at(path: &Path) -> Claim {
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
                        return match running.write_all(FOCUS) {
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
fn claim_at(_path: &Path) -> Claim {
    Claim::Unguarded("one-app guard is Unix only".into())
}

impl Listener {
    /// Calls `focus` on its own thread each time a later start asks, for as long as the process runs.
    pub fn serve(self, focus: impl Fn() + Send + 'static) {
        #[cfg(unix)]
        {
            let _ = std::thread::Builder::new()
                .name("atlas-instance".into())
                .spawn(move || {
                    for stream in self.socket.incoming() {
                        let Ok(mut stream) = stream else { continue };
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut word = [0u8; FOCUS.len()];
                        if stream.read_exact(&mut word).is_ok() && word == *FOCUS {
                            focus();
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
        let Claim::First(first) = claim_at(&path) else {
            panic!("the first start must claim the files");
        };
        let (told, heard) = mpsc::channel();
        first.serve(move || {
            let _ = told.send(());
        });
        assert!(matches!(claim_at(&path), Claim::Running));
        heard
            .recv_timeout(Duration::from_secs(5))
            .expect("the running app was asked to show its window");
        // A third start is the same.
        assert!(matches!(claim_at(&path), Claim::Running));
        heard.recv_timeout(Duration::from_secs(5)).unwrap();
    }

    #[test]
    fn a_socket_left_by_an_app_that_ended_is_taken_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("b.sock");
        // Bound and dropped: the file stays, nobody listens.
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        assert!(path.exists());
        assert!(matches!(claim_at(&path), Claim::First(_)));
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
