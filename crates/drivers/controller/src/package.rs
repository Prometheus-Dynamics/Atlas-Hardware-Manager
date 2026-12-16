//! A package on disk: either a checked manifest directory (`manifest.json` + `payload/`)
//! or a standard opkg `.ipk` archive (`ar` containing `debian-binary`, `control.tar.gz`,
//! and `data.tar.gz`).

use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};

/// The manifest's schema.
pub const SCHEMA: &str = "urn:atlas:controller-package:1";

/// Standard Unix `ar` archive magic header.
const AR_MAGIC: &[u8] = b"!<arch>\n";

/// One payload file of a package.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct Component {
    /// Its name, as the package names it.
    pub name: String,
    /// Its path under the package's `payload/` (or the `.ipk` filename when loaded directly).
    pub path: String,
    /// Its size in bytes.
    pub size: u64,
    /// Its SHA-256, in hex.
    pub sha256: String,
}

/// Control metadata parsed from an opkg `.ipk` `control` file.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct IpkControl {
    pub package: String,
    pub version: String,
    pub architecture: String,
    pub maintainer: Option<String>,
    pub description: Option<String>,
    pub depends: Vec<String>,
}

/// A package whose manifest and payload have all been checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    /// The package's name.
    pub name: String,
    /// Its version, as the manifest or `.ipk` control gives it.
    pub version: String,
    /// Its architecture.
    pub arch: String,
    /// Its payload files.
    pub components: Vec<Component>,
    /// The directory it was read from (manifest directory, or parent dir for a standalone `.ipk`).
    pub root: PathBuf,
}

impl Package {
    /// Resolves the on-disk path of one component payload file.
    pub fn component_path(&self, component: &Component) -> PathBuf {
        let under_payload = self.root.join("payload").join(&component.path);
        if under_payload.is_file() {
            under_payload
        } else {
            self.root.join(&component.path)
        }
    }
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
    /// The manifest or `.ipk` control metadata is not understood.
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

/// Reads either a manifest directory (containing `manifest.json`) or a standalone `.ipk` file.
///
/// # Errors
///
/// Returns [`PackageError`] if the path cannot be read or fails validation.
pub fn load_any(path: &Path) -> Result<Package, PackageError> {
    if path.is_dir() {
        load(path)
    } else {
        load_ipk(path)
    }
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

/// Reads a standalone opkg `.ipk` archive (`ar` archive containing `control.tar.gz` and
/// `data.tar.gz`), parses its Debian/opkg `control` file, and computes its SHA-256 digest.
///
/// # Errors
///
/// If the file cannot be read, is not a valid opkg `.ipk`, or lacks `Package`/`Version`/
/// `Architecture` control fields.
pub fn load_ipk(path: &Path) -> Result<Package, PackageError> {
    let bytes = std::fs::read(path).map_err(|source| PackageError::Read {
        path: path.to_owned(),
        source,
    })?;
    let control = read_ipk_control(&bytes)?;
    let digest = hex::encode(Sha256::digest(&bytes));
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| PackageError::Manifest(format!("invalid filename for {}", path.display())))?
        .to_string();
    let root = path
        .parent()
        .map(Path::to_owned)
        .unwrap_or_else(|| PathBuf::from("."));
    Ok(Package {
        name: control.package.clone(),
        version: control.version,
        arch: control.architecture,
        components: vec![Component {
            name: control.package,
            path: filename,
            size: bytes.len() as u64,
            sha256: digest,
        }],
        root,
    })
}

/// Extracts and parses the `control` file from raw `.ipk` (`ar`) bytes.
///
/// # Errors
///
/// If the archive is malformed or lacks required control fields.
pub fn read_ipk_control(bytes: &[u8]) -> Result<IpkControl, PackageError> {
    if !bytes.starts_with(AR_MAGIC) {
        return Err(PackageError::Manifest(
            "not an opkg .ipk archive (missing ar header)".into(),
        ));
    }
    let mut offset = AR_MAGIC.len();
    let mut control_gz: Option<&[u8]> = None;
    let mut saw_data = false;

    while offset + 60 <= bytes.len() {
        let header = &bytes[offset..offset + 60];
        if &header[58..60] != b"`\n" {
            return Err(PackageError::Manifest(format!(
                "corrupt ar member header at byte {offset}"
            )));
        }
        let raw_name = std::str::from_utf8(&header[0..16])
            .map_err(|_| PackageError::Manifest("non-UTF-8 ar member name".into()))?
            .trim_end_matches([' ', '/']);
        let size_str = std::str::from_utf8(&header[48..58])
            .map_err(|_| PackageError::Manifest("non-UTF-8 ar member size".into()))?
            .trim();
        let size: usize = size_str
            .parse()
            .map_err(|_| PackageError::Manifest(format!("invalid ar member size {size_str:?}")))?;
        offset += 60;
        let end = offset
            .checked_add(size)
            .ok_or_else(|| PackageError::Manifest("ar member size overflow".into()))?;
        if end > bytes.len() {
            return Err(PackageError::Manifest(format!(
                "truncated ar member {raw_name:?} ({size} bytes)"
            )));
        }
        let payload = &bytes[offset..end];
        if raw_name == "control.tar.gz" {
            control_gz = Some(payload);
        } else if raw_name == "data.tar.gz" || raw_name == "data.tar.xz" {
            saw_data = true;
        }
        offset = end + (size % 2);
    }

    if !saw_data {
        return Err(PackageError::Manifest(
            "ipk archive is missing data.tar.gz".into(),
        ));
    }
    let control_gz = control_gz
        .ok_or_else(|| PackageError::Manifest("ipk archive is missing control.tar.gz".into()))?;

    let mut archive = tar::Archive::new(GzDecoder::new(Cursor::new(control_gz)));
    let entries = archive
        .entries()
        .map_err(|e| PackageError::Manifest(format!("control.tar.gz: {e}")))?;
    for entry in entries {
        let mut entry =
            entry.map_err(|e| PackageError::Manifest(format!("control.tar.gz entry: {e}")))?;
        let path = entry
            .path()
            .map_err(|e| PackageError::Manifest(format!("control.tar.gz path: {e}")))?;
        let name = path.to_string_lossy();
        if name == "control" || name == "./control" {
            let mut text = String::new();
            entry
                .read_to_string(&mut text)
                .map_err(|e| PackageError::Manifest(format!("reading control file: {e}")))?;
            return parse_control(&text);
        }
    }
    Err(PackageError::Manifest(
        "control.tar.gz does not contain a control file".into(),
    ))
}

/// Parses Debian/opkg RFC-822 style `control` metadata.
///
/// # Errors
///
/// If `Package`, `Version`, or `Architecture` is missing or empty.
pub fn parse_control(text: &str) -> Result<IpkControl, PackageError> {
    let mut out = IpkControl::default();
    let mut current_key: Option<String> = None;

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if current_key.as_deref() == Some("description") {
                let extra = line.trim();
                if let Some(desc) = out.description.as_mut() {
                    desc.push('\n');
                    desc.push_str(extra);
                }
            }
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match key.as_str() {
            "package" => out.package = val.to_string(),
            "version" => out.version = val.to_string(),
            "architecture" => out.architecture = val.to_string(),
            "maintainer" => out.maintainer = Some(val.to_string()),
            "description" => out.description = Some(val.to_string()),
            "depends" => {
                out.depends = val
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            _ => {}
        }
        current_key = Some(key);
    }

    if out.package.is_empty() {
        return Err(PackageError::Manifest("control missing Package".into()));
    }
    if out.version.is_empty() {
        return Err(PackageError::Manifest("control missing Version".into()));
    }
    if out.architecture.is_empty() {
        return Err(PackageError::Manifest(
            "control missing Architecture".into(),
        ));
    }
    Ok(out)
}

/// Builds a valid, deterministic opkg `.ipk` archive in memory from control metadata and payload
/// files (`(archive_path, bytes)`). Useful for unit/integration tests and simulated catalogs.
///
/// # Errors
///
/// Returns an I/O error if archive assembly fails.
pub fn build_ipk(
    package: &str,
    version: &str,
    architecture: &str,
    description: &str,
    files: &[(&str, &[u8])],
) -> std::io::Result<Vec<u8>> {
    let control_text = format!(
        "Package: {package}\nVersion: {version}\nArchitecture: {architecture}\nMaintainer: Atlas Test <test@invalid>\nDescription: {description}\n"
    );

    let mut control_gz = Vec::new();
    {
        let enc = GzEncoder::new(&mut control_gz, Compression::default());
        let mut tar = tar::Builder::new(enc);
        let mut header = tar::Header::new_gnu();
        header.set_size(control_text.len() as u64);
        header.set_mode(0o644);
        header.set_mtime(0);
        header.set_cksum();
        tar.append_data(&mut header, "./control", control_text.as_bytes())?;
        tar.into_inner()?.finish()?;
    }

    let mut data_gz = Vec::new();
    {
        let enc = GzEncoder::new(&mut data_gz, Compression::default());
        let mut tar = tar::Builder::new(enc);
        for (path, content) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(0o755);
            header.set_mtime(0);
            header.set_cksum();
            tar.append_data(&mut header, path, *content)?;
        }
        tar.into_inner()?.finish()?;
    }

    let mut ar = Vec::new();
    ar.extend_from_slice(AR_MAGIC);
    for (name, content) in [
        ("debian-binary", b"2.0\n".as_slice()),
        ("control.tar.gz", control_gz.as_slice()),
        ("data.tar.gz", data_gz.as_slice()),
    ] {
        writeln!(
            &mut ar,
            "{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`",
            0,
            0,
            0,
            100644,
            content.len()
        )?;
        ar.extend_from_slice(content);
        if content.len() % 2 == 1 {
            ar.push(b'\n');
        }
    }
    Ok(ar)
}

fn verify(dir: &Path, component: &Component) -> Result<(), PackageError> {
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
