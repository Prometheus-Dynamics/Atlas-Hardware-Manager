//! Opening something outside the app: a folder in the file manager, a page in the browser.
//!
//! The window sets the system's opener. A build without a window (the UI bridge) keeps what was
//! asked for, so a test can read it; nothing is opened there.

use std::sync::Mutex;

/// Opens a path or an address with the system's own program for it.
pub trait Opener: Send + Sync {
    fn open(&self, target: &str) -> Result<(), String>;
}

/// Opens a secondary native app window (for example a popped-out terminal) when running inside
/// Tauri. Headless/browser builds return `Ok(false)` so the UI falls back to `window.open`.
pub trait WindowLauncher: Send + Sync {
    fn open_window(&self, label: &str, title: &str, hash: &str) -> Result<bool, String>;
}

/// Default launcher when no native window host is attached (UI bridge / tests).
#[derive(Debug, Default)]
pub struct NoWindowLauncher;

impl WindowLauncher for NoWindowLauncher {
    fn open_window(&self, _label: &str, _title: &str, _hash: &str) -> Result<bool, String> {
        Ok(false)
    }
}

/// Restarts the desktop application after an in-place self-update is applied.
pub trait AppRestarter: Send + Sync {
    fn restart(&self) -> Result<(), String>;
}

/// Default restarter when running without a Tauri host (UI bridge / tests).
#[derive(Debug, Default)]
pub struct NoRestarter;

impl AppRestarter for NoRestarter {
    fn restart(&self) -> Result<(), String> {
        Err("Please close and reopen Atlas to finish applying the update.".to_owned())
    }
}

/// The opener of a build with no window: it opens nothing and remembers what was asked.
#[derive(Debug, Default)]
pub struct Remembered {
    asked: Mutex<Vec<String>>,
}

impl Remembered {
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Opener for Remembered {
    fn open(&self, target: &str) -> Result<(), String> {
        self.asked
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(target.to_owned());
        Ok(())
    }
}
