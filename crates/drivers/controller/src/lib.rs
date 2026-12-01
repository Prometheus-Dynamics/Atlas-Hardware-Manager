//! A robot controller's package, as Atlas sees it: the package a build made, what the controller
//! says it has installed, and the offer to install, update or remove it.
//!
//! - [`package`]: a package on disk: its manifest, and every payload file checked against the
//!   digest and size the manifest gives. Nothing from a package is used unless it checks.
//! - [`installer`]: the seam to the controller's own package installer. The first install goes
//!   through the controller's own installer; every later one through Orion (see E2). This crate
//!   says what is asked and reads what comes back; the transport is the caller's.
//! - [`offer`]: what Atlas offers for a controller: install, update, or nothing to do.
//! - [`sim`]: a simulated controller installer, with scripted refusals, for tests of this crate
//!   and of the gateway.
//!
//! This crate names no product. A package is data; its name and components come from its manifest.

pub mod installer;
pub mod offer;
pub mod package;
pub mod sim;

pub use installer::{InstallError, Installed, Installer};
pub use offer::{Controller, Offer, offer};
pub use package::{Component, Package, PackageError};
