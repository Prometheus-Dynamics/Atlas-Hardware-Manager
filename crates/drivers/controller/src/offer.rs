//! What Atlas offers for a controller, and the calls that carry it out.

use crate::installer::{InstallError, Installed, Installer};
use crate::package::Package;

/// The offer for one controller and one package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    /// Nothing is installed: install `to`.
    Install { to: String },
    /// Something else is installed: update it from `from` to `to`.
    Update { from: String, to: String },
    /// The package is installed at this version: nothing to offer.
    Current { version: String },
}

/// The offer for `package` given what the controller has installed.
pub fn offer(installed: Option<&Installed>, package: &Package) -> Offer {
    match installed {
        None => Offer::Install {
            to: package.version.clone(),
        },
        Some(installed)
            if installed.name == package.name && installed.version == package.version =>
        {
            Offer::Current {
                version: installed.version.clone(),
            }
        }
        Some(installed) => Offer::Update {
            from: installed.version.clone(),
            to: package.version.clone(),
        },
    }
}

/// A controller, reached through its installer.
#[derive(Debug)]
pub struct Controller<I> {
    installer: I,
}

impl<I: Installer> Controller<I> {
    /// A controller reached through `installer`.
    pub fn new(installer: I) -> Self {
        Self { installer }
    }

    /// What the controller has installed.
    ///
    /// # Errors
    ///
    /// As [`Installer::installed`].
    pub async fn installed(&self) -> Result<Option<Installed>, InstallError> {
        self.installer.installed().await
    }

    /// The offer for `package`, asked of the controller now.
    ///
    /// # Errors
    ///
    /// As [`Installer::installed`].
    pub async fn offer(&self, package: &Package) -> Result<Offer, InstallError> {
        let installed = self.installer.installed().await?;
        Ok(offer(installed.as_ref(), package))
    }

    /// Installs or updates to `package`, then says what the controller has.
    ///
    /// # Errors
    ///
    /// As [`Installer::install`].
    pub async fn install(&self, package: &Package) -> Result<Installed, InstallError> {
        self.installer.install(package).await
    }

    /// Removes what is installed.
    ///
    /// # Errors
    ///
    /// As [`Installer::remove`].
    pub async fn remove(&self) -> Result<(), InstallError> {
        self.installer.remove().await
    }
}
