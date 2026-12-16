//! A simulated controller's installer: it keeps what is installed, and can be told to refuse.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use crate::installer::{InstallError, Installed, Installer};
use crate::package::Package;

/// The simulated controller. Clones share its state.
#[derive(Clone, Debug, Default)]
pub struct SimController {
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    installed: Option<Installed>,
    /// The components of what is installed, by name, as the install put them down.
    components: Vec<String>,
    refuse: Option<String>,
    installs: usize,
}

impl SimController {
    /// A controller with nothing installed.
    pub fn new() -> Self {
        Self::default()
    }

    /// A controller that already has `installed`.
    pub fn with_installed(installed: Installed) -> Self {
        let sim = Self::new();
        sim.lock().installed = Some(installed);
        sim
    }

    /// The next install, update or remove is refused with `why`, until [`Self::accept`].
    pub fn refuse(&self, why: &str) {
        self.lock().refuse = Some(why.to_string());
    }

    /// Accepts installs again.
    pub fn accept(&self) {
        self.lock().refuse = None;
    }

    /// The components the controller put down with its last install.
    pub fn components(&self) -> Vec<String> {
        self.lock().components.clone()
    }

    /// How many installs the controller has taken (refused ones not counted).
    pub fn installs(&self) -> usize {
        self.lock().installs
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[async_trait]
impl Installer for SimController {
    async fn installed(&self) -> Result<Option<Installed>, InstallError> {
        Ok(self.lock().installed.clone())
    }

    async fn install(&self, package: &Package) -> Result<Installed, InstallError> {
        let mut state = self.lock();
        if let Some(why) = state.refuse.clone() {
            return Err(InstallError::Refused(why));
        }
        let installed = Installed {
            name: package.name.clone(),
            version: package.version.clone(),
        };
        state.components = package.components.iter().map(|c| c.name.clone()).collect();
        state.installed = Some(installed.clone());
        state.installs += 1;
        Ok(installed)
    }

    async fn remove(&self) -> Result<(), InstallError> {
        let mut state = self.lock();
        if let Some(why) = state.refuse.clone() {
            return Err(InstallError::Refused(why));
        }
        state.installed = None;
        state.components.clear();
        Ok(())
    }
}
