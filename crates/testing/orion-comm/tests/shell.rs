//! The production carrier on Orion's own comm core: a terminal is opened through Orion's shell
//! service, bytes go in and come out, a resize and an exit status are carried, and a refusal is
//! said in words.

#![cfg(target_os = "linux")]

use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use atlas_access::{End, Event, OpenRequest, OrionCarrier, Terminal, open};
use atlas_session::{Presence, RealPause, Sessions};
use orion::Address;

const DEADLINE: Duration = Duration::from_secs(20);

/// The comm core child, killed when the test ends.
struct Comm {
    child: Child,
    _dir: tempfile::TempDir,
}

impl Drop for Comm {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A free localhost port: bound, read, and let go.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a localhost port is free")
        .port()
}

/// Writes a settings file for the comm core: TCP on `port`, the shell on, security off (no record).
fn settings(dir: &Path, port: u16) -> PathBuf {
    let text = format!(
        "socket = {socket}\nstate.dir = {state}\npeer.listen = 127.0.0.1:{port}\nhello.state = running\nmdns = false\nshell = on\naudit.file = off\n",
        socket = dir.join("o.sock").display(),
        state = dir.join("state").display(),
    );
    let path = dir.join("orion.conf");
    std::fs::create_dir_all(dir.join("state")).expect("the state dir is made");
    std::fs::File::create(&path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .expect("the settings are written");
    path
}

fn start_comm() -> (Comm, u16) {
    // A unix socket path is at most 107 bytes: a short directory, not the scratch one.
    let dir = tempfile::Builder::new()
        .prefix("af4")
        .tempdir_in("/tmp")
        .expect("a short directory");
    let port = free_port();
    let conf = settings(dir.path(), port);
    let child = Command::new(env!("CARGO_BIN_EXE_atlas-orion-comm"))
        .arg("comm")
        .arg(&conf)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the comm core starts");
    (Comm { child, _dir: dir }, port)
}

/// Waits until the node answers with its state, as the terminal needs it.
async fn ready(handle: &atlas_session::Handle) {
    let deadline = Instant::now() + DEADLINE;
    let mut presence = handle.watch();
    tokio::time::timeout(
        DEADLINE,
        presence.wait_for(|presence| matches!(presence, Presence::Found(_))),
    )
    .await
    .expect("the comm core is found")
    .expect("the monitor runs");
    loop {
        if let Ok(node) = handle.with_client(|orion| orion.node()).await
            && node.facts.iter().any(|fact| fact.name == "state")
        {
            return;
        }
        assert!(Instant::now() < deadline, "the node never said its state");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn output_until(term: &mut Terminal, wanted: &str) -> String {
    let mut seen = String::new();
    loop {
        match tokio::time::timeout(DEADLINE, term.recv())
            .await
            .expect("output arrives")
            .expect("the terminal has not ended")
        {
            Event::Output(bytes) => {
                seen.push_str(&String::from_utf8_lossy(&bytes));
                if seen.contains(wanted) {
                    return seen;
                }
            }
            Event::Ended(end) => panic!("the terminal ended before {wanted:?}: {end:?}"),
        }
    }
}

async fn end_of(term: &mut Terminal) -> End {
    loop {
        match tokio::time::timeout(DEADLINE, term.recv())
            .await
            .expect("the end arrives")
            .expect("the terminal reports its end before it stops")
        {
            Event::Ended(end) => return end,
            Event::Output(_) => {}
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_on_orions_own_comm_core_carries_bytes_and_an_exit_status() {
    let (_comm, port) = start_comm();
    let sessions = Sessions::new(Arc::new(RealPause));
    let address = Address::from_str(&format!("orion+tcp://127.0.0.1:{port}")).expect("address");
    let handle = sessions.handle(&address).expect("the node is on");
    ready(&handle).await;

    // The comm core is this user's, so it can become this user and no other account.
    let user = std::env::var("USER").expect("the login name is set");
    let carrier = Arc::new(
        OrionCarrier::new(handle.clone(), tokio::runtime::Handle::current()).as_account(&user),
    );
    let mut term = open(&handle, carrier, OpenRequest::new(80, 24))
        .await
        .expect("the shell opens on the comm core");

    term.send(b"echo atlas-says-$((6*7))\n")
        .await
        .expect("bytes are sent");
    output_until(&mut term, "atlas-says-42").await;

    term.send(b"exit 3\n").await.expect("bytes are sent");
    assert_eq!(end_of(&mut term).await, End::Exited(3));
    assert!(term.recv().await.is_none(), "nothing follows the end");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_account_is_said_in_words_and_nothing_is_opened() {
    let (_comm, port) = start_comm();
    let sessions = Sessions::new(Arc::new(RealPause));
    let address = Address::from_str(&format!("orion+tcp://127.0.0.1:{port}")).expect("address");
    let handle = sessions.handle(&address).expect("the node is on");
    ready(&handle).await;

    // No such account on the board: the comm core turns the request away.
    let carrier = Arc::new(
        OrionCarrier::new(handle.clone(), tokio::runtime::Handle::current())
            .as_account("atlas-no-such-account"),
    );
    let refused = open(&handle, carrier, OpenRequest::new(80, 24))
        .await
        .expect_err("the shell is refused");
    let words = refused.to_string();
    assert!(
        words.contains("refused the terminal"),
        "the refusal is said in words: {words}"
    );
    assert!(
        !words.contains("Denied") && !words.contains("Refused {"),
        "no internal kind is shown: {words}"
    );
}
