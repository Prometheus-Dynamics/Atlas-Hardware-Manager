//! A package on disk.

use std::path::{Path, PathBuf};

/// The manifest's schema.
pub const SCHEMA: &str = "urn:atlas:controller-package:1";

/// One payload file of a package.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct Component {
    /// Its name, as the package names it.
    pub name: String,
    /// Its path under the package's `payload/`.
    pub path: String,
    /// Its size in bytes.
    pub size: u64,
    /// Its SHA-256, in hex.
    pub sha256: String,
}

/// A package whose manifest and payload have all been checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    /// The package's name.
    pub name: String,
    /// Its version, as the manifest gives it.
    pub version: String,
    /// Its architecture.
    pub arch: String,
    /// Its payload files.
    pub components: Vec<Component>,
    /// The directory it was read from.
    pub root: PathBuf,
}

/// Why a package was not read.
#[derive(Debug, thiserror::Error)]
pub enum PackageError {
    /// A file could not be read.
    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// The manifest is not one this reader understands.
    #[error("manifest: {0}")]
    Manifest(String),
    /// A payload file is not what the manifest says.
    #[error("{path}: {why}")]
    Mismatch { path: String, why: String },
}

#[derive(serde::Deserialize)]
struct Manifest {
    schema: String,
    name: String,
    version: String,
    arch: String,
    components: Vec<Component>,
}

/// Reads the package in `dir`: `manifest.json`, and under `payload/` every component, each
/// checked for size and SHA-256 against the manifest.
///
/// # Errors
///
/// If the manifest is missing or not understood, or any payload file is missing, the wrong size,
/// or the wrong digest.
pub fn load(dir: &Path) -> Result<Package, PackageError> {
    let manifest_path = dir.join("manifest.json");
    let text = std::fs::read_to_string(&manifest_path).map_err(|source| PackageError::Read {
        path: manifest_path.clone(),
        source,
    })?;
    let manifest: Manifest =
        serde_json::from_str(&text).map_err(|error| PackageError::Manifest(error.to_string()))?;
    if manifest.schema != SCHEMA {
        return Err(PackageError::Manifest(format!(
            "schema {:?} is not {SCHEMA}",
            manifest.schema
        )));
    }
    for component in &manifest.components {
        verify(dir, component)?;
    }
    Ok(Package {
        name: manifest.name,
        version: manifest.version,
        arch: manifest.arch,
        components: manifest.components,
        root: dir.to_owned(),
    })
}

fn verify(dir: &Path, component: &Component) -> Result<(), PackageError> {
    use sha2::{Digest, Sha256};
    let path = dir.join("payload").join(&component.path);
    let bytes = std::fs::read(&path).map_err(|source| PackageError::Read {
        path: path.clone(),
        source,
    })?;
    let mismatch = |why: String| PackageError::Mismatch {
        path: component.path.clone(),
        why,
    };
    if bytes.len() as u64 != component.size {
        return Err(mismatch(format!(
            "{} bytes, the manifest says {}",
            bytes.len(),
            component.size
        )));
    }
    let digest = hex::encode(Sha256::digest(&bytes));
    if !digest.eq_ignore_ascii_case(&component.sha256) {
        return Err(mismatch(format!(
            "sha256 {digest}, the manifest says {}",
            component.sha256
        )));
    }
    Ok(())
}
