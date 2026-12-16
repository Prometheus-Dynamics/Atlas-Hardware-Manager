//! The app's last line: `atlas: exit: <why>`, said once on its way out, so a log says why the app ended instead of
//! leaving it to be worked out from the journal (2026-12-05: an app that ended with no line was taken for the "one
//! Atlas ends another" fault until the window's close was found).
//!
//! The first reason noted is the one said: the window's close, an exit asked with a code, a signal, a panic; the
//! event loop's end is the reason only when nothing came first.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static REASON: Mutex<Option<String>> = Mutex::new(None);
static SAID: AtomicBool = AtomicBool::new(false);

/// Notes why the app is ending, unless a reason is already noted.
pub fn note(why: impl Into<String>) {
    let mut reason = REASON
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if reason.is_none() {
        *reason = Some(why.into());
    }
}

/// The line said for `why`, `up` after the app started.
#[must_use]
pub fn line(why: &str, up: Duration, pid: u32) -> String {
    format!("atlas: exit: {why} (pid {pid}, up {} s)", up.as_secs())
}

/// Says the line once, with the reason noted first (`fallback` when none was).
pub fn say(fallback: &str) {
    if SAID.swap(true, Ordering::SeqCst) {
        return;
    }
    let why = REASON
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
        .unwrap_or_else(|| fallback.to_owned());
    eprintln!(
        "{}",
        line(&why, crate::started().elapsed(), std::process::id())
    );
}

/// A panic says the line (`panic: <where and what>`) before the default hook prints it and the process aborts.
pub fn on_panic() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        note(format!("panic: {info}"));
        say("panic");
        default(info);
    }));
}

/// The signal a process is ended with, as the line names it; `128 + n` is the exit code it would have had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Hangup,
    Interrupt,
    Terminate,
}

impl Signal {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hangup => "SIGHUP",
            Self::Interrupt => "SIGINT",
            Self::Terminate => "SIGTERM",
        }
    }

    #[must_use]
    pub const fn code(self) -> i32 {
        128 + match self {
            Self::Hangup => 1,
            Self::Interrupt => 2,
            Self::Terminate => 15,
        }
    }
}

/// On SIGHUP, SIGINT or SIGTERM: notes the signal and calls `end(code)`, which closes the app as its window's close
/// does (its state saved, the line said). A close that has not ended the process 5 s later ends it there, so a
/// signal always ends the app.
#[cfg(unix)]
pub fn on_signals(end: impl Fn(i32) + Send + Sync + 'static) {
    use tokio::signal::unix::{SignalKind, signal};
    tauri::async_runtime::spawn(async move {
        let (Ok(mut hup), Ok(mut int), Ok(mut term)) = (
            signal(SignalKind::hangup()),
            signal(SignalKind::interrupt()),
            signal(SignalKind::terminate()),
        ) else {
            eprintln!(
                "atlas: the signal handlers could not be set; a signal ends the app with no exit line"
            );
            return;
        };
        let got = tokio::select! {
            _ = hup.recv() => Signal::Hangup,
            _ = int.recv() => Signal::Interrupt,
            _ = term.recv() => Signal::Terminate,
        };
        note(format!("signal {}", got.name()));
        let code = got.code();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(5));
            say("signal");
            std::process::exit(code);
        });
        end(code);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_says_why_the_pid_and_the_uptime() {
        assert_eq!(
            line("the window was closed", Duration::from_millis(61_900), 4242),
            "atlas: exit: the window was closed (pid 4242, up 61 s)"
        );
    }

    #[test]
    fn a_signal_is_named_and_ends_with_its_shell_code() {
        assert_eq!(Signal::Terminate.name(), "SIGTERM");
        assert_eq!(Signal::Terminate.code(), 143);
        assert_eq!(Signal::Interrupt.code(), 130);
        assert_eq!(Signal::Hangup.code(), 129);
    }

    #[test]
    fn the_first_reason_noted_is_the_one_kept() {
        note("the window was closed");
        note("the event loop ended");
        assert_eq!(
            REASON.lock().unwrap().as_deref(),
            Some("the window was closed")
        );
    }
}
