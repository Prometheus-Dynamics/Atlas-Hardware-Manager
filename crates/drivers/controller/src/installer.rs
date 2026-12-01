//! The seam to the controller's own package installer.

use async_trait::async_trait;

use crate::package::Package;

/// What a controller says it has installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    /// The package's name.
    pub name: String,
    /// Its version.
    pub version: String,
}

/// Why an install, update, remove or query did not complete.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum InstallError {
    /// The controller's installer refused, and said why.
    #[error("the controller refused: {0}")]
    Refused(String),
    /// The controller could not be reached, or its answer was not understood.
    #[error("the controller could not be asked: {0}")]
    Transport(String),
}

/// The controller's own package installer, as Atlas asks it. Installing over an installed
/// package is an update; the answer is what the controller now has.
#[async_trait]
pub trait Installer: Send + Sync {
    /// What the controller has installed, `None` for nothing.
    async fn installed(&self) -> Result<Option<Installed>, InstallError>;

    /// Installs `package`, or updates what is installed to it.
    async fn install(&self, package: &Package) -> Result<Installed, InstallError>;

    /// Removes what is installed. Removing nothing is not an error.
    async fn remove(&self) -> Result<(), InstallError>;
}
