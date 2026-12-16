//! Additional product packages (`.ipk`) offered for a robot controller (E5).
//!
//! A controller can carry optional product packages alongside its base Orion + gateway stack.
//! Every package is read as data from a catalog directory (or explicit list of `.ipk` files /
//! manifest directories); this crate names no product in code.
//!
//! - [`scan_catalog`]: discovers controller-compatible packages (`aarch64`, `all`, `noarch`)
//!   in a directory and checks whether each has a detached signature sidecar (`.sig`).
//! - [`offers`]: computes install / update / current offers against what is already installed
//!   on the controller.
//! - [`install`] / [`remove`]: installs or removes a product package through any
//!   [`atlas_controller::Installer`], enforcing the security policy (refusing unsigned packages
//!   when `require_signed` is enabled).

use std::path::{Path, PathBuf};

use atlas_controller::{InstallError, Installed, Installer, Offer, Package, PackageError, package};

/// Architectures accepted for a controller package.
const CONTROLLER_ARCHES: &[&str] = &["aarch64", "arm64", "all", "noarch"];

/// One checked product package found in a catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogEntry {
    /// Parsed & digest-checked package metadata.
    pub package: Package,
    /// Path on disk to the `.ipk` file or manifest directory.
    pub path: PathBuf,
    /// Primary SHA-256 digest (hex) of the package file (or first component).
    pub sha256: String,
    /// Total payload size in bytes.
    pub size: u64,
    /// Optional human-readable description from `.ipk` control metadata.
    pub description: Option<String>,
    /// Whether a detached signature sidecar (`<file>.sig`) is present.
    pub signed: bool,
}

/// An offer for one catalog product against a controller's installed packages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProductOffer {
    /// The catalog entry being offered.
    pub entry: CatalogEntry,
    /// What is currently installed for this package name, if any.
    pub installed: Option<Installed>,
    /// Computed install / update / current offer.
    pub offer: Offer,
}

/// Why a product catalog or install operation failed.
#[derive(Debug, thiserror::Error)]
pub enum ProductError {
    /// Failed to read the catalog directory.
    #[error("cannot read catalog {path}: {source}")]
    ReadDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// A package file failed to parse or verify.
    #[error(transparent)]
    Package(#[from] PackageError),
    /// The package is incompatible with the controller's architecture.
    #[error("package {name} has architecture {arch}, which is not compatible with this controller")]
    WrongArch { name: String, arch: String },
    /// Security policy refused an unsigned package.
    #[error("refusing unsigned package {name} {version}: security requires a signature")]
    Unsigned { name: String, version: String },
    /// The controller installer returned an error.
    #[error(transparent)]
    Install(#[from] InstallError),
}

/// Returns `true` if `arch` can be installed on a controller.
pub fn is_controller_arch(arch: &str) -> bool {
    CONTROLLER_ARCHES
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(arch.trim()))
}

/// Loads one `.ipk` file or manifest directory as a [`CatalogEntry`].
///
/// # Errors
///
/// Returns [`ProductError::Package`] if the package is unreadable or invalid, or
/// [`ProductError::WrongArch`] if its architecture is incompatible with the controller.
pub fn load_entry(path: &Path) -> Result<CatalogEntry, ProductError> {
    let pkg = package::load_any(path)?;
    if !is_controller_arch(&pkg.arch) {
        return Err(ProductError::WrongArch {
            name: pkg.name,
            arch: pkg.arch,
        });
    }
    let description = if path.is_file() {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| package::read_ipk_control(&bytes).ok())
            .and_then(|ctrl| ctrl.description)
    } else {
        None
    };
    let size: u64 = pkg.components.iter().map(|c| c.size).sum();
    let sha256 = pkg
        .components
        .first()
        .map(|c| c.sha256.clone())
        .unwrap_or_default();
    let signed = signature_path(path).is_file();
    Ok(CatalogEntry {
        package: pkg,
        path: path.to_owned(),
        sha256,
        size,
        description,
        signed,
    })
}

/// Scans `dir` for `.ipk` files and manifest package subdirectories, returning all valid
/// controller-compatible [`CatalogEntry`] items sorted by package name and version.
///
/// Non-package files (e.g., `.sig`, `README.md`, `SHA256SUMS`) and packages for other
/// architectures are skipped cleanly.
///
/// # Errors
///
/// Returns [`ProductError::ReadDir`] if `dir` cannot be read.
pub fn scan_catalog(dir: &Path) -> Result<Vec<CatalogEntry>, ProductError> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let read = std::fs::read_dir(dir).map_err(|source| ProductError::ReadDir {
        path: dir.to_owned(),
        source,
    })?;
    let mut entries = Vec::new();
    for item in read.flatten() {
        let path = item.path();
        let is_ipk = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("ipk"));
        let is_manifest_dir = path.is_dir() && path.join("manifest.json").is_file();
        if !is_ipk && !is_manifest_dir {
            continue;
        }
        if let Ok(entry) = load_entry(&path) {
            entries.push(entry);
        }
    }
    entries.sort_by(|a, b| {
        a.package
            .name
            .cmp(&b.package.name)
            .then_with(|| a.package.version.cmp(&b.package.version))
    });
    Ok(entries)
}

/// Computes an offer for every entry in `catalog` against the controller's `installed` packages.
pub fn offers(catalog: &[CatalogEntry], installed: &[Installed]) -> Vec<ProductOffer> {
    catalog
        .iter()
        .map(|entry| {
            let current = installed
                .iter()
                .find(|inst| inst.name == entry.package.name)
                .cloned();
            let offer = atlas_controller::offer(current.as_ref(), &entry.package);
            ProductOffer {
                entry: entry.clone(),
                installed: current,
                offer,
            }
        })
        .collect()
}

/// Installs or updates `entry` through `installer`.
///
/// When `require_signed` is `true`, an unsigned package (`!entry.signed`) is refused before
/// touching the controller.
///
/// # Errors
///
/// Returns [`ProductError::Unsigned`] if signature verification is required and the package is
/// unsigned, or [`ProductError::Install`] if the controller refuses or cannot be reached.
pub async fn install<I: Installer>(
    installer: &I,
    entry: &CatalogEntry,
    require_signed: bool,
) -> Result<Installed, ProductError> {
    if require_signed && !entry.signed {
        return Err(ProductError::Unsigned {
            name: entry.package.name.clone(),
            version: entry.package.version.clone(),
        });
    }
    installer.install(&entry.package).await.map_err(Into::into)
}

/// Removes the product managed by `installer`.
///
/// # Errors
///
/// Returns [`ProductError::Install`] if the controller refuses or cannot be reached.
pub async fn remove<I: Installer>(installer: &I) -> Result<(), ProductError> {
    installer.remove().await.map_err(Into::into)
}

/// Expected detached signature sidecar path for a package (`<path>.sig`).
pub fn signature_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".sig");
    PathBuf::from(os)
}
