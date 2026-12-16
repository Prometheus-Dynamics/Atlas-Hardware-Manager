//! The board page's terminal (F4): a shell on one board, opened through its Orion node.
//!
//! A person opens a terminal (`board.terminal.open`), types into it (`board.terminal.send`), resizes
//! it, and reads what the shell printed (`board.terminal.read`, from the byte the page last had). The
//! shell is `atlas-access`'s terminal: it is the only thing here that runs on a board, and it is for
//! a person. Each open terminal has one task that owns it: input goes in, output is kept for the page
//! (the last [`KEPT`] bytes), and its end is kept in words. Nothing reopens a shell by itself.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use atlas_access::{AccessError, Event, OpenRequest, OrionCarrier, Terminal, open as open_shell};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::board::{connected, target};
use crate::call::{CallError, CallResult, args};
use crate::core::Core;

/// Output bytes kept per terminal for the page. Older output is dropped, and the page is told how far.
const KEPT: usize = 256 * 1024;

/// What the page is told is the terminal's end: its words, once it has ended.
#[derive(Default)]
struct Kept {
    /// The output bytes still kept, from the byte `dropped` on.
    bytes: Vec<u8>,
    /// How many bytes were dropped from the front of all the output.
    dropped: u64,
    /// Why the terminal ended, in words, once it has.
    ended: Option<String>,
}

/// What a page sends to a terminal's task.
enum Input {
    Send(Vec<u8>),
    Resize(u16, u16),
    Close,
}

/// An open terminal as the calls see it.
struct Live {
    input: mpsc::UnboundedSender<Input>,
    kept: Arc<Mutex<Kept>>,
}

static NEXT: AtomicU64 = AtomicU64::new(1);

fn live() -> &'static Mutex<BTreeMap<u64, Live>> {
    static LIVE: OnceLock<Mutex<BTreeMap<u64, Live>>> = OnceLock::new();
    LIVE.get_or_init(|| Mutex::new(BTreeMap::new()))
}

#[derive(Deserialize)]
struct Open {
    id: String,
    cols: u16,
    rows: u16,
}

#[derive(Deserialize)]
struct Tid {
    tid: u64,
}

#[derive(Deserialize)]
struct Read {
    tid: u64,
    /// The byte offset (in all output) the page has already shown.
    from: u64,
}

#[derive(Deserialize)]
struct SendText {
    tid: u64,
    text: String,
}

#[derive(Deserialize)]
struct Resize {
    tid: u64,
    cols: u16,
    rows: u16,
}

/// Routes the `board.terminal.*` calls.
pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    match name {
        "board.terminal.open" => {
            let Open { id, cols, rows } = args(name, arguments)?;
            let target = target(core, &id)?;
            let handle = connected(core, &target)?;
            let carrier = Arc::new(OrionCarrier::new(
                handle.clone(),
                tokio::runtime::Handle::current(),
            ));
            let term = open_shell(&handle, carrier, OpenRequest::new(cols, rows))
                .await
                .map_err(|error| CallError(words(&error)))?;
            Ok(json!({ "tid": start(term) }))
        }
        "board.terminal.read" => {
            let Read { tid, from } = args(name, arguments)?;
            with(tid, |live| {
                let kept = live.kept.lock().unwrap_or_else(PoisonError::into_inner);
                let end = kept.dropped + kept.bytes.len() as u64;
                // The page asked from a byte that was dropped: it gets what is kept, and is told where.
                let from = from.clamp(kept.dropped, end);
                let skip = usize::try_from(from - kept.dropped).unwrap_or(0);
                Ok(json!({
                    "data": String::from_utf8_lossy(&kept.bytes[skip..]),
                    "next": end,
                    "dropped": kept.dropped,
                    "ended": kept.ended,
                }))
            })
        }
        "board.terminal.send" => {
            let SendText { tid, text } = args(name, arguments)?;
            with(tid, |live| {
                live.input
                    .send(Input::Send(text.into_bytes()))
                    .map_err(|_| CallError("the terminal has ended".into()))?;
                Ok(Value::Null)
            })
        }
        "board.terminal.resize" => {
            let Resize { tid, cols, rows } = args(name, arguments)?;
            with(tid, |live| {
                live.input
                    .send(Input::Resize(cols, rows))
                    .map_err(|_| CallError("the terminal has ended".into()))?;
                Ok(Value::Null)
            })
        }
        "board.terminal.close" => {
            let Tid { tid } = args(name, arguments)?;
            let removed = live()
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&tid);
            if let Some(live) = removed {
                let _ = live.input.send(Input::Close);
            }
            Ok(Value::Null)
        }
        _ => Err(CallError(format!("no call named `{name}` in this build"))),
    }
}

/// Runs `f` on a terminal that is open, or says it is not.
fn with<T>(tid: u64, f: impl FnOnce(&Live) -> Result<T, CallError>) -> Result<T, CallError> {
    let map = live().lock().unwrap_or_else(PoisonError::into_inner);
    let live = map
        .get(&tid)
        .ok_or_else(|| CallError("this terminal is closed".into()))?;
    f(live)
}

/// Keeps a freshly opened terminal and starts the task that owns it. Returns its number.
fn start(term: Terminal) -> u64 {
    let tid = NEXT.fetch_add(1, Ordering::SeqCst);
    let (input, inputs) = mpsc::unbounded_channel();
    let kept = Arc::new(Mutex::new(Kept::default()));
    live()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(
            tid,
            Live {
                input,
                kept: kept.clone(),
            },
        );
    tokio::spawn(run(term, inputs, kept));
    tid
}

/// The task that owns one terminal: it reads the shell's output into what the page keeps, and passes
/// the page's input on. It ends when the terminal ends, and then nothing reopens it.
async fn run(
    mut term: Terminal,
    mut inputs: mpsc::UnboundedReceiver<Input>,
    kept: Arc<Mutex<Kept>>,
) {
    loop {
        tokio::select! {
            event = term.recv() => match event {
                Some(Event::Output(bytes)) => {
                    let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
                    kept.bytes.extend_from_slice(&bytes);
                    if kept.bytes.len() > KEPT {
                        let over = kept.bytes.len() - KEPT;
                        kept.bytes.drain(..over);
                        kept.dropped += over as u64;
                    }
                }
                Some(Event::Ended(end)) => {
                    kept.lock().unwrap_or_else(PoisonError::into_inner).ended =
                        Some(ended_words(&end));
                    return;
                }
                None => return,
            },
            input = inputs.recv() => match input {
                Some(Input::Send(bytes)) => {
                    if let Err(error) = term.send(&bytes).await {
                        kept.lock().unwrap_or_else(PoisonError::into_inner).ended =
                            Some(words(&error));
                        return;
                    }
                }
                Some(Input::Resize(cols, rows)) => {
                    // A size the terminal refuses is not the end of the shell: it is kept as it was.
                    let _ = term.resize(cols, rows).await;
                }
                Some(Input::Close) | None => term.close(),
            },
        }
    }
}

/// The words a refusal or a failure is shown in. A refusal is the board's own words, unchanged.
fn words(error: &AccessError) -> String {
    match error {
        AccessError::Refused(words) | AccessError::Stream(words) => words.clone(),
        other => other.to_string(),
    }
}

/// How a terminal's end reads on the page.
fn ended_words(end: &atlas_access::End) -> String {
    use atlas_access::End;
    match end {
        End::Exited(code) => format!("The shell exited with status {code}."),
        End::Lost(words) => format!("The session to the board was lost: {words}"),
        End::Replaced(words) | End::Broke(words) | End::HoldLapsed(words) => words.clone(),
        End::Closed => "The terminal was closed.".into(),
    }
}
