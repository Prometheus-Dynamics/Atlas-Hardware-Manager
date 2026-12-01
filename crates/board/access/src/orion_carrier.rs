//! The production carrier: a terminal over Orion's shell service, reached through the node's
//! session.
//!
//! Orion's shell lives on the session's own thread (its client is not `Send`), so it is started as a
//! long operation ([`Handle::long`]) and advanced in steps between the session's calls. A step
//! takes the input a person typed, writes it to the shell, and hands the shell's output on. The
//! carrier's blocking calls ([`Carrier::open_shell`], the output's `next`) only wait on channels.
//!
//! Account: a person's terminal is the node's `root` shell. With security on, the board says
//! `denied` unless this computer holds a grant for it; that is said in words, not as the code.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Duration;

use atlas_session::{Cancel, Handle, SessionError, Step, StepError, SteppedTransfer};
use orion::shell::{Event, Shell, Terminal as ShellTerminal};
use orion::{ClientError, Orion};

use crate::carrier::{
    Carrier, Channel, Control, Output as CarrierOutput, OutputEvent, ShellRequest,
};
use crate::key::PublicKey;

/// The account a terminal is opened as.
pub const ACCOUNT: &str = "root";

/// How long the shell's own long operation may run: a terminal lasts as long as the person keeps
/// it, and ends with the session. The answer to the open is sent on its own channel, not waited for.
const SHELL_WAIT: Duration = Duration::from_secs(60 * 60 * 24 * 365);

/// The carrier over one node's session. The runtime is where the long operation is spawned.
#[derive(Debug)]
pub struct OrionCarrier {
    handle: Handle,
    runtime: tokio::runtime::Handle,
    account: String,
}

impl OrionCarrier {
    /// A carrier over the node `handle` keeps, spawning on `runtime`.
    #[must_use]
    pub fn new(handle: Handle, runtime: tokio::runtime::Handle) -> Self {
        Self {
            handle,
            runtime,
            account: ACCOUNT.to_owned(),
        }
    }

    /// The same carrier, opening its terminals as `account` instead of [`ACCOUNT`]. The board's comm
    /// core can only let in the account it can become: a comm core that is not root refuses `root`.
    #[must_use]
    pub fn as_account(mut self, account: &str) -> Self {
        self.account = account.to_owned();
        self
    }
}

/// What the terminal sends to its shell.
#[derive(Debug)]
enum Input {
    Data(Vec<u8>),
    Resize(u16, u16),
}

impl Carrier for OrionCarrier {
    fn open_shell(&self, request: &ShellRequest) -> Result<Channel, String> {
        let (input, inputs) = mpsc::channel::<Input>();
        let (outputs, output) = mpsc::channel::<OutputEvent>();
        let (opened, answer) = mpsc::channel::<Result<(), String>>();
        let cancel = Cancel::new();
        let terminal = ShellTerminal {
            term: request.term.clone(),
            cols: u32::from(request.cols),
            rows: u32::from(request.rows),
        };
        let handle = self.handle.waiting(SHELL_WAIT);
        let late = opened.clone();
        let job_cancel = cancel.clone();
        let account = self.account.clone();
        self.runtime.spawn(async move {
            let ended = handle
                .long(&job_cancel, move |orion: &Orion| {
                    match orion.shell(&account, None, Some(&terminal)) {
                        Ok(shell) => {
                            let _ = opened.send(Ok(()));
                            let pump: Box<dyn SteppedTransfer<()>> = Box::new(Pump {
                                shell: Some(shell),
                                inputs,
                                outputs,
                            });
                            Ok(pump)
                        }
                        Err(error) => {
                            let _ = opened.send(Err(refusal(&error)));
                            Err(error)
                        }
                    }
                })
                .await;
            // Only when the operation never started its shell: the session said why instead.
            if let Err(error) = ended {
                let _ = late.send(Err(session_words(&error)));
            }
        });
        // The first thing sent is the answer to the open: the shell's, or why there is none.
        match answer.recv() {
            Ok(Ok(())) => {}
            Ok(Err(words)) => return Err(words),
            Err(_) => return Err("the board's shell could not be started".into()),
        }
        Ok(Channel {
            control: Arc::new(ShellControl { input, cancel }),
            output: Box::new(ShellOutput { events: output }),
        })
    }

    fn install_key(&self, _key: &PublicKey) -> Result<(), String> {
        Err("installing a key is not carried yet".into())
    }
}

/// The shell's input and resize, sent to the session's thread, and its end.
#[derive(Debug)]
struct ShellControl {
    input: Sender<Input>,
    cancel: Cancel,
}

impl Control for ShellControl {
    fn send(&self, bytes: &[u8]) -> Result<(), String> {
        self.input
            .send(Input::Data(bytes.to_vec()))
            .map_err(|_| "the shell has ended".to_owned())
    }

    fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
        self.input
            .send(Input::Resize(cols, rows))
            .map_err(|_| "the shell has ended".to_owned())
    }

    fn hang_up(&self) {
        self.cancel.cancel();
    }
}

/// The shell's output, read on the terminal's reader thread.
#[derive(Debug)]
struct ShellOutput {
    events: Receiver<OutputEvent>,
}

impl CarrierOutput for ShellOutput {
    fn next(&mut self) -> OutputEvent {
        self.events
            .recv()
            .unwrap_or_else(|_| OutputEvent::Broke("the shell's link is gone".into()))
    }
}

/// The shell, advanced on the session's thread: input in, output out, one step at a time.
struct Pump {
    /// Dropped (and so ended on the board) when the operation is cancelled.
    shell: Option<Shell>,
    inputs: Receiver<Input>,
    outputs: Sender<OutputEvent>,
}

impl SteppedTransfer<()> for Pump {
    fn step(&mut self, wait: Duration) -> Result<Step<()>, StepError> {
        match self.advance(wait) {
            Ok(step) => Ok(step),
            Err(words) => {
                self.shell.take();
                let _ = self.outputs.send(OutputEvent::Broke(words.clone()));
                Err(StepError::Lost(words))
            }
        }
    }

    fn cancel(&mut self) {
        self.shell.take();
    }
}

impl Pump {
    /// One step: everything typed so far goes to the shell, then one wait for its next output.
    fn advance(&mut self, wait: Duration) -> Result<Step<()>, String> {
        let shell = self.shell.as_mut().ok_or("the shell has ended")?;
        loop {
            match self.inputs.try_recv() {
                Ok(Input::Data(bytes)) => shell.write(&bytes).map_err(|e| client_words(&e))?,
                Ok(Input::Resize(cols, rows)) => {
                    shell
                        .resize(u32::from(cols), u32::from(rows))
                        .map_err(|e| client_words(&e))?;
                }
                Err(TryRecvError::Empty) => break,
                // The terminal is gone: nobody will type again, so the shell is ended.
                Err(TryRecvError::Disconnected) => return Ok(Step::Done(())),
            }
        }
        match shell.next(wait).map_err(|e| client_words(&e))? {
            Some(Event::Output(bytes) | Event::Errors(bytes)) => {
                let _ = self.outputs.send(OutputEvent::Data(bytes));
                Ok(Step::Progress)
            }
            Some(Event::Exit(code)) => {
                // 255 is what the board sends for no status.
                let status = i32::try_from(code).unwrap_or(255);
                let _ = self.outputs.send(OutputEvent::Exit(status));
                Ok(Step::Done(()))
            }
            None => Ok(Step::Progress),
        }
    }
}

/// The words for a refusal, in plain terms. `denied` is the board's security switch with no grant.
fn refusal(error: &orion::Error) -> String {
    match error {
        orion::Error::Client(ClientError::Denied(_)) => denied_words(),
        orion::Error::Client(ClientError::Refused { error: kind, .. }) => match kind {
            orion::types::Error::Denied => denied_words(),
            orion::types::Error::Unsupported => {
                "this board has no shell service: its comm core does not offer one".into()
            }
            _ => client_words_of(error),
        },
        _ => client_words_of(error),
    }
}

fn client_words_of(error: &orion::Error) -> String {
    match error {
        orion::Error::Client(client) => client_words(client),
        #[allow(unreachable_patterns)]
        other => other.to_string(),
    }
}

/// Orion says only `denied`. It is either the board's security switch with no grant for this
/// computer, or an account the board does not have (or that its comm core cannot become). Both are said.
fn denied_words() -> String {
    "The board refused the terminal. With its security on, this computer needs a shell grant on the board: the owner grants `login` or `shell:root`. The board also refuses an account it does not have.".into()
}

fn client_words(error: &ClientError) -> String {
    if error.is_lost() {
        "the session to the board broke".into()
    } else {
        error.to_string()
    }
}

fn session_words(error: &SessionError) -> String {
    match error {
        SessionError::Gone(reason) => reason.clone(),
        SessionError::Failed(reason) => reason.to_string(),
    }
}
