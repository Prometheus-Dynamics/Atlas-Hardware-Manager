//! Deterministic multi-board fleet flash planning from a verified `gaia.flash-manifest` v1.
//!
//! Matches each verified image against discovered allowed USB-serial ports without ever guessing
//! when multiple images or ports share the same USB VID:PID:
//! - Explicit `--bind <serial>=<image>` bindings take priority and resolve uniquely by serial/MAC.
//! - Otherwise, an image matches a port via `usb_match` if and only if the pairing is 1-to-1
//!   unambiguous (exactly one unreserved port matches AND no other unbound image competes for
//!   that same port). Shared VID:PID pairings are reported as [`FleetMatchStatus::Ambiguous`]
//!   with all candidate ports so the caller can bind explicitly.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::manifest::{
    FlashImageEntry, VerifiedImage, VerifiedManifest, load_manifest, parse_flash_offset_hex,
};
use crate::port::{AllowUsbEntry, SerialPortInfo};
use crate::runner::{EspflashRunner, FlashOptions, build_write_bin_args, flash_bin};

/// Schema identifier for a data-driven serial-to-image bindings file.
pub const BINDINGS_FORMAT: &str = "atlas.esp-bindings";
/// Schema version for [`BindingsFile`].
pub const BINDINGS_VERSION: u32 = 1;

/// Data-driven JSON file mapping hardware USB serials/MACs to manifest image names (plus optional
/// explicit exact `vid:pid:serial` allowlist entries).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BindingsFile {
    pub format: String,
    pub version: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow_usb: Vec<String>,
    #[serde(default)]
    pub bindings: BTreeMap<String, String>,
}

/// Validated entries parsed from a [`BindingsFile`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadedBindings {
    pub allow_usb: Vec<AllowUsbEntry>,
    pub bindings: Vec<SerialImageBinding>,
}

/// Reads and validates a data-driven `atlas.esp-bindings` v1 JSON file fail-closed (rejecting
/// symlinks, unknown fields, bad versions, blank serials/images, and wildcard `allow_usb`).
pub fn load_bindings_file(path: &Path) -> Result<LoadedBindings, EspError> {
    let meta = std::fs::symlink_metadata(path).map_err(|err| {
        EspError::Io(format!(
            "cannot stat bindings file {}: {err}",
            path.display()
        ))
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(EspError::InvalidArg(format!(
            "bindings file {} must be a regular non-symlink file",
            path.display()
        )));
    }
    let raw = std::fs::read_to_string(path)
        .map_err(|err| EspError::Io(format!("reading {}: {err}", path.display())))?;
    let parsed: BindingsFile = serde_json::from_str(&raw)
        .map_err(|err| EspError::InvalidArg(format!("invalid bindings JSON: {err}")))?;
    if parsed.format != BINDINGS_FORMAT {
        return Err(EspError::InvalidArg(format!(
            "bindings file has format {:?}, expected {:?}",
            parsed.format, BINDINGS_FORMAT
        )));
    }
    if parsed.version != BINDINGS_VERSION {
        return Err(EspError::InvalidArg(format!(
            "bindings file has version {}, expected {}",
            parsed.version, BINDINGS_VERSION
        )));
    }
    let mut allow_usb = Vec::with_capacity(parsed.allow_usb.len());
    for spec in &parsed.allow_usb {
        allow_usb.push(AllowUsbEntry::parse(spec)?);
    }
    let mut bindings = Vec::with_capacity(parsed.bindings.len());
    for (serial, image) in &parsed.bindings {
        let serial = serial.trim();
        let image = image.trim();
        if serial.is_empty() || image.is_empty() {
            return Err(EspError::InvalidArg(
                "bindings file contains a blank serial or image name".into(),
            ));
        }
        bindings.push(SerialImageBinding {
            serial: serial.to_owned(),
            image: image.to_owned(),
        });
    }
    Ok(LoadedBindings {
        allow_usb,
        bindings,
    })
}

/// Per-board outcome of one entry inside [`FleetFlashReport`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetFlashEntryResult {
    pub image: String,
    pub chip: String,
    pub port: PathBuf,
    pub offset_hex: String,
    pub sha256: String,
    pub crc32c: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub retryable: bool,
    pub needs_manual_boot: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub output: String,
}

/// Summary report returned by [`execute_fleet_flash`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetFlashReport {
    pub product: String,
    pub manifest_path: PathBuf,
    pub manifest_sha256: String,
    pub sha256sums_verified: bool,
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub results: Vec<FleetFlashEntryResult>,
}

/// Executes a ready [`FleetPlan`] sequentially across every matched board.
///
/// Fails closed BEFORE sending a single byte to any board if `!plan.ready` or if any entry is
/// unmatched, ambiguous, or missing chip/port metadata.
pub fn execute_fleet_flash(
    runner: &dyn EspflashRunner,
    plan: &FleetPlan,
    base_opts: &FlashOptions,
) -> Result<FleetFlashReport, EspError> {
    if !plan.ready || plan.entries.is_empty() {
        return Err(EspError::Manifest(format!(
            "refusing fleet-flash: plan is not ready (matched={}/{}, ambiguous={}, unmatched={})",
            plan.matched_count, plan.image_count, plan.ambiguous_count, plan.unmatched_count
        )));
    }
    // Pre-validate every entry before touching any hardware.
    let mut jobs = Vec::with_capacity(plan.entries.len());
    for entry in &plan.entries {
        if entry.status != FleetMatchStatus::Matched {
            return Err(EspError::Manifest(format!(
                "refusing fleet-flash: image {:?} is not matched ({})",
                entry.image, entry.reason
            )));
        }
        let port = entry.port.as_ref().ok_or_else(|| {
            EspError::Manifest(format!(
                "refusing fleet-flash: image {:?} has no resolved port",
                entry.image
            ))
        })?;
        let chip = entry.chip.as_deref().ok_or_else(|| {
            EspError::Manifest(format!(
                "refusing fleet-flash: image {:?} declares no chip",
                entry.image
            ))
        })?;
        let offset = parse_flash_offset_hex(&entry.flash_offset_hex)?;
        jobs.push((entry, port, chip, offset));
    }

    let mut results = Vec::with_capacity(jobs.len());
    let mut succeeded = 0usize;
    let mut failed = 0usize;
    for (entry, port, chip, offset) in jobs {
        let opts = FlashOptions {
            baud: base_opts.baud.or(entry.baud),
            before: base_opts.before,
            after: base_opts.after,
        };
        match flash_bin(runner, port, &entry.image_path, chip, offset, &opts) {
            Ok(outcome) => {
                succeeded += 1;
                results.push(FleetFlashEntryResult {
                    image: entry.image.clone(),
                    chip: outcome.chip,
                    port: outcome.port,
                    offset_hex: outcome.offset_hex,
                    sha256: entry.sha256.clone(),
                    crc32c: entry.crc32c.clone(),
                    ok: true,
                    error: None,
                    retryable: false,
                    needs_manual_boot: false,
                    output: outcome.output,
                });
            }
            Err(err) => {
                failed += 1;
                results.push(FleetFlashEntryResult {
                    image: entry.image.clone(),
                    chip: chip.to_owned(),
                    port: port.path.clone(),
                    offset_hex: entry.flash_offset_hex.clone(),
                    sha256: entry.sha256.clone(),
                    crc32c: entry.crc32c.clone(),
                    ok: false,
                    error: Some(err.to_string()),
                    retryable: err.is_retryable(),
                    needs_manual_boot: err.needs_manual_boot(),
                    output: String::new(),
                });
            }
        }
    }

    Ok(FleetFlashReport {
        product: plan.product.clone(),
        manifest_path: plan.manifest_path.clone(),
        manifest_sha256: plan.manifest_sha256.clone(),
        sha256sums_verified: plan.sha256sums_verified,
        total: results.len(),
        succeeded,
        failed,
        results,
    })
}

/// One explicit serial-to-image binding (`<serial>=<image>`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerialImageBinding {
    pub serial: String,
    pub image: String,
}

impl SerialImageBinding {
    /// Parses `<serial>=<image>` where neither side is blank.
    pub fn parse(spec: &str) -> Result<Self, EspError> {
        let Some((serial, image)) = spec.trim().split_once('=') else {
            return Err(EspError::InvalidArg(format!(
                "binding {spec:?} must be <serial>=<image>"
            )));
        };
        let serial = serial.trim();
        let image = image.trim();
        if serial.is_empty() || image.is_empty() {
            return Err(EspError::InvalidArg(format!(
                "binding {spec:?} must have non-empty <serial> and <image>"
            )));
        }
        Ok(Self {
            serial: serial.to_owned(),
            image: image.to_owned(),
        })
    }
}

/// Resolution status of one image in a [`FleetPlan`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FleetMatchStatus {
    /// Uniquely matched to one allowed USB-serial port (via `--bind` or 1-to-1 `usb_match`).
    Matched,
    /// Multiple ports or multiple images share the same USB VID:PID; explicit `--bind` required.
    Ambiguous,
    /// No currently connected allowed port matches this image's binding or `usb_match`.
    Unmatched,
    /// Image has neither an explicit binding nor `usb_match` hints in the manifest.
    NoUsbMatch,
}

/// One deterministic image entry in a [`FleetPlan`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetPlanEntry {
    pub image: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_triple: Option<String>,
    pub image_format: String,
    pub flash_offset_hex: String,
    pub image_path: PathBuf,
    pub size_bytes: u64,
    pub sha256: String,
    pub crc32c: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baud: Option<u32>,
    pub status: FleetMatchStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<SerialPortInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<SerialPortInfo>,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub espflash_args: Option<Vec<String>>,
}

/// Deterministic multi-board flash plan over a verified manifest and discovered ports.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetPlan {
    pub product: String,
    pub manifest_path: PathBuf,
    pub manifest_sha256: String,
    pub sha256sums_verified: bool,
    pub image_count: usize,
    pub total_bytes: u64,
    pub ready: bool,
    pub matched_count: usize,
    pub ambiguous_count: usize,
    pub unmatched_count: usize,
    pub entries: Vec<FleetPlanEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unassigned_ports: Vec<SerialPortInfo>,
}

fn norm_serial(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|&c| c != ':' && c != '-')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn image_matches_port_usb(img: &VerifiedImage, port: &SerialPortInfo) -> bool {
    img.usb_match.iter().any(|m| {
        m.parsed()
            .is_ok_and(|(vid, pid)| vid == port.vid && pid == port.pid)
    })
}

fn build_args_for(
    img: &VerifiedImage,
    port: &SerialPortInfo,
    base_opts: &FlashOptions,
) -> Option<Vec<String>> {
    let chip = img.chip.as_deref()?;
    let opts = FlashOptions {
        baud: base_opts.baud.or(img.baud),
        before: base_opts.before,
        after: base_opts.after,
    };
    build_write_bin_args(port, &img.path, chip, img.flash_offset, &opts).ok()
}

/// Produces a deterministic multi-board flash plan matching `verified` against `ports`.
pub fn plan_fleet_flash(
    verified: &VerifiedManifest,
    ports: &[SerialPortInfo],
    bindings: &[SerialImageBinding],
    opts: &FlashOptions,
) -> Result<FleetPlan, EspError> {
    let mut sorted_ports = ports.to_vec();
    sorted_ports.sort_by(|a, b| a.path.cmp(&b.path));

    let known_images: BTreeSet<&str> = verified.images.iter().map(|i| i.name.as_str()).collect();
    let mut bind_by_image = BTreeMap::<String, String>::new();
    let mut seen_serials = BTreeSet::<String>::new();
    for binding in bindings {
        if !known_images.contains(binding.image.as_str()) {
            return Err(EspError::InvalidArg(format!(
                "binding references unknown image {:?} (not in manifest)",
                binding.image
            )));
        }
        let norm = norm_serial(&binding.serial);
        if !seen_serials.insert(norm) {
            return Err(EspError::InvalidArg(format!(
                "duplicate binding for serial {:?}",
                binding.serial
            )));
        }
        if bind_by_image
            .insert(binding.image.clone(), binding.serial.clone())
            .is_some()
        {
            return Err(EspError::InvalidArg(format!(
                "duplicate binding for image {:?}",
                binding.image
            )));
        }
    }

    let mut reserved_ports = BTreeSet::<PathBuf>::new();
    let mut explicit_resolved = BTreeMap::<
        String,
        (
            FleetMatchStatus,
            Option<SerialPortInfo>,
            Vec<SerialPortInfo>,
            String,
        ),
    >::new();

    // Pass 1: resolve explicit `--bind <serial>=<image>` bindings.
    for img in &verified.images {
        let Some(wanted_serial) = bind_by_image.get(&img.name) else {
            continue;
        };
        let needle = norm_serial(wanted_serial);
        let hits: Vec<SerialPortInfo> = sorted_ports
            .iter()
            .filter(|p| {
                p.serial
                    .as_deref()
                    .is_some_and(|s| norm_serial(s) == needle)
            })
            .cloned()
            .collect();
        match hits.as_slice() {
            [only] => {
                reserved_ports.insert(only.path.clone());
                explicit_resolved.insert(
                    img.name.clone(),
                    (
                        FleetMatchStatus::Matched,
                        Some(only.clone()),
                        Vec::new(),
                        format!("explicit binding {wanted_serial}"),
                    ),
                );
            }
            [] => {
                explicit_resolved.insert(
                    img.name.clone(),
                    (
                        FleetMatchStatus::Unmatched,
                        None,
                        Vec::new(),
                        format!("bound serial {wanted_serial:?} is not connected or not allowed"),
                    ),
                );
            }
            many => {
                explicit_resolved.insert(
                    img.name.clone(),
                    (
                        FleetMatchStatus::Ambiguous,
                        None,
                        many.to_vec(),
                        format!("multiple ports share bound serial {wanted_serial:?}"),
                    ),
                );
            }
        }
    }

    // Remaining ports and remaining unbound images for USB VID:PID matching.
    let free_ports: Vec<SerialPortInfo> = sorted_ports
        .iter()
        .filter(|p| !reserved_ports.contains(&p.path))
        .cloned()
        .collect();
    let unbound_images: Vec<&VerifiedImage> = verified
        .images
        .iter()
        .filter(|img| !explicit_resolved.contains_key(&img.name))
        .collect();

    let mut entries = Vec::with_capacity(verified.images.len());
    let mut matched_count = 0usize;
    let mut ambiguous_count = 0usize;
    let mut unmatched_count = 0usize;

    for img in &verified.images {
        let (status, port, candidates, reason) = if let Some(resolved) =
            explicit_resolved.remove(&img.name)
        {
            resolved
        } else if img.usb_match.is_empty() {
            (
                FleetMatchStatus::NoUsbMatch,
                None,
                Vec::new(),
                "manifest entry has no usb_match; pass --bind <serial>=<image>".into(),
            )
        } else {
            let matching_ports: Vec<SerialPortInfo> = free_ports
                .iter()
                .filter(|p| image_matches_port_usb(img, p))
                .cloned()
                .collect();
            match matching_ports.as_slice() {
                [] => (
                    FleetMatchStatus::Unmatched,
                    None,
                    Vec::new(),
                    "no connected allowed port matches usb_match".into(),
                ),
                [only] => {
                    let competing = unbound_images
                        .iter()
                        .filter(|other| image_matches_port_usb(other, only))
                        .count();
                    if competing == 1 {
                        reserved_ports.insert(only.path.clone());
                        (
                            FleetMatchStatus::Matched,
                            Some(only.clone()),
                            Vec::new(),
                            format!("unique usb_match {}", only.usb_id()),
                        )
                    } else {
                        (
                            FleetMatchStatus::Ambiguous,
                            None,
                            vec![only.clone()],
                            format!(
                                "{competing} images share usb_match {}; pass --bind <serial>=<image>",
                                only.usb_id()
                            ),
                        )
                    }
                }
                many => (
                    FleetMatchStatus::Ambiguous,
                    None,
                    many.to_vec(),
                    format!(
                        "{} ports match usb_match; pass --bind <serial>=<image>",
                        many.len()
                    ),
                ),
            }
        };

        match status {
            FleetMatchStatus::Matched => matched_count += 1,
            FleetMatchStatus::Ambiguous => ambiguous_count += 1,
            FleetMatchStatus::Unmatched | FleetMatchStatus::NoUsbMatch => unmatched_count += 1,
        }

        let espflash_args = port.as_ref().and_then(|p| build_args_for(img, p, opts));

        entries.push(FleetPlanEntry {
            image: img.name.clone(),
            chip: img.chip.clone(),
            target_triple: img.target_triple.clone(),
            image_format: img.image_format.clone(),
            flash_offset_hex: img.flash_offset_hex.clone(),
            image_path: img.path.clone(),
            size_bytes: img.size_bytes,
            sha256: img.sha256.clone(),
            crc32c: img.crc32c.clone(),
            baud: opts.baud.or(img.baud),
            status,
            port,
            candidates,
            reason,
            espflash_args,
        });
    }

    let unassigned_ports: Vec<SerialPortInfo> = sorted_ports
        .into_iter()
        .filter(|p| !reserved_ports.contains(&p.path))
        .collect();
    let ready = verified.image_count > 0
        && matched_count == verified.image_count
        && ambiguous_count == 0
        && unmatched_count == 0;

    Ok(FleetPlan {
        product: verified.product.clone(),
        manifest_path: verified.manifest_path.clone(),
        manifest_sha256: verified.manifest_sha256.clone(),
        sha256sums_verified: verified.sha256sums.is_some(),
        image_count: verified.image_count,
        total_bytes: verified.total_bytes,
        ready,
        matched_count,
        ambiguous_count,
        unmatched_count,
        entries,
        unassigned_ports,
    })
}

/// Prefix used for unresolved ambiguous placeholder values in a generated [`BindingsFile`].
///
/// Because no real manifest image has this name, `plan_fleet_flash` refuses an unedited template
/// fail-closed until the operator replaces each placeholder with an exact image name.
pub const UNRESOLVED_BINDING_PREFIX: &str = "UNRESOLVED:";

/// One discovered port whose manifest image match is ambiguous (never guessed).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindingsInitAmbiguous {
    pub serial: String,
    pub port: PathBuf,
    pub usb_id: String,
    pub candidate_images: Vec<String>,
    pub reason: String,
}

/// Passive starter template report returned by [`init_bindings_template`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindingsInitReport {
    pub product: String,
    pub manifest_path: PathBuf,
    pub complete: bool,
    pub auto_bound_count: usize,
    pub ambiguous_count: usize,
    pub template: BindingsFile,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ambiguous: Vec<BindingsInitAmbiguous>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmatched_images: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmatched_ports: Vec<SerialPortInfo>,
}

fn entry_matches_port(entry: &FlashImageEntry, port: &SerialPortInfo) -> Result<bool, EspError> {
    for m in &entry.usb_match {
        let (vid, pid) = m.parsed()?;
        if port.vid == vid && port.pid == pid {
            return Ok(true);
        }
    }
    Ok(false)
}

fn display_serial(port: &SerialPortInfo) -> Option<String> {
    port.serial
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Generates a starter `atlas.esp-bindings` v1 JSON template passively from a `gaia.flash-manifest`
/// v1 and already-discovered allowed USB-serial ports (zero serial opens, zero resets).
///
/// Auto-binds strictly 1-to-1 unique `(port, image)` USB matches; marks shared-VID:PID or
/// multi-candidate boards explicitly with [`UNRESOLVED_BINDING_PREFIX`] placeholders without ever
/// guessing.
pub fn init_bindings_template(
    manifest_path: &Path,
    ports: &[SerialPortInfo],
    allow_usb: &[AllowUsbEntry],
) -> Result<BindingsInitReport, EspError> {
    let manifest = load_manifest(manifest_path)?;
    let mut sorted_ports = ports.to_vec();
    sorted_ports.sort_by(|a, b| a.path.cmp(&b.path));

    // Build candidate lists in both directions (image -> matching ports, port -> matching images).
    let mut image_to_ports: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut port_to_images: Vec<Vec<String>> = vec![Vec::new(); sorted_ports.len()];
    for img in &manifest.images {
        let mut matched_idx = Vec::new();
        for (p_idx, port) in sorted_ports.iter().enumerate() {
            if entry_matches_port(img, port)? {
                matched_idx.push(p_idx);
                port_to_images[p_idx].push(img.name.clone());
            }
        }
        image_to_ports.insert(img.name.clone(), matched_idx);
    }

    let mut bindings = BTreeMap::new();
    let mut auto_bound_images = BTreeSet::new();
    let mut handled_ports = BTreeSet::new();
    let mut ambiguous = Vec::new();

    // Pass 1: strictly 1-to-1 unique auto-bindings (image matches 1 port AND port matches 1 image).
    for img in &manifest.images {
        let Some(matched_ports) = image_to_ports.get(&img.name) else {
            continue;
        };
        if matched_ports.len() != 1 {
            continue;
        }
        let p_idx = matched_ports[0];
        if port_to_images[p_idx].len() != 1 {
            continue;
        }
        let port = &sorted_ports[p_idx];
        if let Some(serial) = display_serial(port) {
            bindings.insert(serial, img.name.clone());
            auto_bound_images.insert(img.name.clone());
            handled_ports.insert(p_idx);
        }
    }

    // Pass 2: every remaining port that matches >=1 remaining image (or shares a VID:PID with
    // another port) gets an explicit UNRESOLVED placeholder without guessing.
    let mut unmatched_ports = Vec::new();
    for (p_idx, port) in sorted_ports.iter().enumerate() {
        if handled_ports.contains(&p_idx) {
            continue;
        }
        let remaining_candidates: Vec<String> = port_to_images[p_idx]
            .iter()
            .filter(|name| !auto_bound_images.contains(name.as_str()))
            .cloned()
            .collect();
        if remaining_candidates.is_empty() {
            // Also check if manifest has images with no usb_match at all: if so, surface them as
            // candidates so the operator can still bind explicitly.
            let no_usb_images: Vec<String> = manifest
                .images
                .iter()
                .filter(|img| img.usb_match.is_empty() && !auto_bound_images.contains(&img.name))
                .map(|img| img.name.clone())
                .collect();
            if no_usb_images.is_empty() {
                unmatched_ports.push(port.clone());
                continue;
            }
            if let Some(serial) = display_serial(port) {
                let placeholder = format!(
                    "{UNRESOLVED_BINDING_PREFIX} choose one of [{}]",
                    no_usb_images.join(", ")
                );
                bindings.insert(serial.clone(), placeholder);
                ambiguous.push(BindingsInitAmbiguous {
                    serial,
                    port: port.path.clone(),
                    usb_id: port.usb_id(),
                    candidate_images: no_usb_images,
                    reason: "manifest images lack usb_match; bind serial explicitly".into(),
                });
            } else {
                unmatched_ports.push(port.clone());
            }
            continue;
        }

        if let Some(serial) = display_serial(port) {
            let placeholder = format!(
                "{UNRESOLVED_BINDING_PREFIX} choose one of [{}]",
                remaining_candidates.join(", ")
            );
            bindings.insert(serial.clone(), placeholder);
            ambiguous.push(BindingsInitAmbiguous {
                serial,
                port: port.path.clone(),
                usb_id: port.usb_id(),
                candidate_images: remaining_candidates,
                reason: format!(
                    "shared USB VID:PID {}; bind this serial explicitly",
                    port.usb_id()
                ),
            });
        } else {
            unmatched_ports.push(port.clone());
        }
    }

    let ambiguous_candidate_images: BTreeSet<&str> = ambiguous
        .iter()
        .flat_map(|a| a.candidate_images.iter().map(String::as_str))
        .collect();
    let unmatched_images: Vec<String> = manifest
        .images
        .iter()
        .filter(|img| {
            !auto_bound_images.contains(&img.name)
                && !ambiguous_candidate_images.contains(img.name.as_str())
        })
        .map(|img| img.name.clone())
        .collect();

    let mut allow_specs: Vec<String> = allow_usb
        .iter()
        .map(|e| format!("{:04x}:{:04x}:{}", e.vid, e.pid, e.serial))
        .collect();
    allow_specs.sort();
    allow_specs.dedup();

    let auto_bound_count = auto_bound_images.len();
    let ambiguous_count = ambiguous.len();
    let complete = ambiguous_count == 0
        && unmatched_images.is_empty()
        && auto_bound_count == manifest.images.len();

    Ok(BindingsInitReport {
        product: manifest.product,
        manifest_path: manifest_path.to_path_buf(),
        complete,
        auto_bound_count,
        ambiguous_count,
        template: BindingsFile {
            format: BINDINGS_FORMAT.into(),
            version: BINDINGS_VERSION,
            allow_usb: allow_specs,
            bindings,
        },
        ambiguous,
        unmatched_images,
        unmatched_ports,
    })
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::manifest::{
        FLASH_MANIFEST_FILE, FLASH_MANIFEST_FORMAT, FLASH_MANIFEST_VERSION, FlashImageEntry,
        FlashManifest, SHA256SUMS_FILE, UsbMatch, crc32c, verify_manifest,
    };
    use crate::port::ESPRESSIF_VID;

    fn sha(data: &[u8]) -> String {
        Sha256::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn make_fleet_dir() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let img_dir = dir.path().join("images");
        std::fs::create_dir_all(&img_dir).unwrap();

        let p_a = crate::image_check::synthetic_esp_merged("esp32c3", b"image-alpha-bytes");
        let p_b = crate::image_check::synthetic_esp_merged("esp32c5", b"image-beta-bytes-longer");
        let p_c = crate::image_check::synthetic_esp_merged("esp32p4", b"image-gamma-bridge");
        std::fs::write(img_dir.join("alpha.bin"), &p_a).unwrap();
        std::fs::write(img_dir.join("beta.bin"), &p_b).unwrap();
        std::fs::write(img_dir.join("gamma.bin"), &p_c).unwrap();

        let manifest = FlashManifest {
            format: FLASH_MANIFEST_FORMAT.into(),
            version: FLASH_MANIFEST_VERSION,
            product: "demo-fleet".into(),
            image_count: 3,
            images: vec![
                FlashImageEntry {
                    name: "node-a".into(),
                    chip: Some("esp32c3".into()),
                    target_triple: Some("riscv32imc-unknown-none-elf".into()),
                    image_format: "esp-merged".into(),
                    flash_offset_hex: "0x0".into(),
                    image_path: "images/alpha.bin".into(),
                    size_bytes: p_a.len() as u64,
                    sha256: sha(&p_a),
                    crc32c: format!("{:08x}", crc32c(&p_a)),
                    flash_size: Some("4mb".into()),
                    flash_mode: Some("dio".into()),
                    flash_freq: Some("40mhz".into()),
                    baud: None,
                    usb_match: vec![UsbMatch {
                        vid: "0x303a".into(),
                        pid: "0x1001".into(),
                    }],
                },
                FlashImageEntry {
                    name: "node-b".into(),
                    chip: Some("esp32c5".into()),
                    target_triple: Some("riscv32imac-unknown-none-elf".into()),
                    image_format: "esp-merged".into(),
                    flash_offset_hex: "0x0".into(),
                    image_path: "images/beta.bin".into(),
                    size_bytes: p_b.len() as u64,
                    sha256: sha(&p_b),
                    crc32c: format!("{:08x}", crc32c(&p_b)),
                    flash_size: Some("4mb".into()),
                    flash_mode: Some("dio".into()),
                    flash_freq: Some("40mhz".into()),
                    baud: None,
                    usb_match: vec![UsbMatch {
                        vid: "0x303a".into(),
                        pid: "0x1001".into(),
                    }],
                },
                FlashImageEntry {
                    name: "node-c".into(),
                    chip: Some("esp32p4".into()),
                    target_triple: Some("riscv32imafc-unknown-none-elf".into()),
                    image_format: "esp-merged".into(),
                    flash_offset_hex: "0x0".into(),
                    image_path: "images/gamma.bin".into(),
                    size_bytes: p_c.len() as u64,
                    sha256: sha(&p_c),
                    crc32c: format!("{:08x}", crc32c(&p_c)),
                    flash_size: Some("32mb".into()),
                    flash_mode: Some("dio".into()),
                    flash_freq: Some("40mhz".into()),
                    baud: Some(460_800),
                    usb_match: vec![UsbMatch {
                        vid: "0x1a86".into(),
                        pid: "0x55d3".into(),
                    }],
                },
            ],
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
        let manifest_path = dir.path().join(FLASH_MANIFEST_FILE);
        std::fs::write(&manifest_path, &manifest_bytes).unwrap();

        let sums = format!(
            "{}  {}\n{}  images/alpha.bin\n{}  images/beta.bin\n{}  images/gamma.bin\n",
            sha(&manifest_bytes),
            FLASH_MANIFEST_FILE,
            sha(&p_a),
            sha(&p_b),
            sha(&p_c),
        );
        std::fs::write(dir.path().join(SHA256SUMS_FILE), sums).unwrap();
        (dir, manifest_path)
    }

    fn fleet_ports() -> Vec<SerialPortInfo> {
        vec![
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM2"),
                vid: ESPRESSIF_VID,
                pid: 0x1001,
                serial: Some("AA:BB:CC:00:00:01".into()),
                product: Some("USB JTAG/serial debug unit".into()),
                usb_port: Some("1-1.1".into()),
            },
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM3"),
                vid: ESPRESSIF_VID,
                pid: 0x1001,
                serial: Some("AA:BB:CC:00:00:02".into()),
                product: Some("USB JTAG/serial debug unit".into()),
                usb_port: Some("1-1.2".into()),
            },
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM6"),
                vid: 0x1a86,
                pid: 0x55d3,
                serial: Some("BRIDGE99".into()),
                product: Some("USB Single Serial".into()),
                usb_port: Some("1-1.3".into()),
            },
        ]
    }

    #[test]
    fn verify_manifest_checks_all_images_and_sha256sums_fail_closed() {
        let (dir, manifest_path) = make_fleet_dir();
        let verified = verify_manifest(&manifest_path, true).unwrap();
        assert_eq!(verified.image_count, 3);
        assert!(verified.sha256sums.is_some());
        assert_eq!(verified.sha256sums.as_ref().unwrap().file_count, 4);

        // Tampering with SHA256SUMS fails closed.
        let bad = std::fs::read_to_string(dir.path().join(SHA256SUMS_FILE))
            .unwrap()
            .replace("images/alpha.bin", "images/missing.bin");
        std::fs::write(dir.path().join(SHA256SUMS_FILE), bad).unwrap();
        assert!(verify_manifest(&manifest_path, true).is_err());
    }

    #[test]
    fn fleet_plan_matches_unique_bridge_and_flags_shared_vid_pid_ambiguous_until_bound() {
        let (_dir, manifest_path) = make_fleet_dir();
        let verified = verify_manifest(&manifest_path, true).unwrap();
        let ports = fleet_ports();

        // Without explicit bindings: node-c matches uniquely, node-a/node-b are ambiguous.
        let plan = plan_fleet_flash(&verified, &ports, &[], &FlashOptions::default()).unwrap();
        assert!(!plan.ready);
        assert_eq!(plan.matched_count, 1);
        assert_eq!(plan.ambiguous_count, 2);
        assert_eq!(plan.entries[2].status, FleetMatchStatus::Matched);
        assert_eq!(
            plan.entries[2].port.as_ref().unwrap().path,
            PathBuf::from("/dev/ttyACM6")
        );
        assert!(plan.entries[2].espflash_args.is_some());

        // Even with only ONE 303a:1001 port connected, node-a and node-b still compete -> ambiguous!
        let one_native = vec![ports[0].clone()];
        let plan_one =
            plan_fleet_flash(&verified, &one_native, &[], &FlashOptions::default()).unwrap();
        assert_eq!(plan_one.entries[0].status, FleetMatchStatus::Ambiguous);
        assert_eq!(plan_one.entries[1].status, FleetMatchStatus::Ambiguous);
        assert_eq!(plan_one.entries[2].status, FleetMatchStatus::Unmatched);

        // With explicit bindings for the two shared 303a:1001 boards -> all 3 match, ready == true!
        let bindings = vec![
            SerialImageBinding::parse("aa:bb:cc:00:00:01=node-a").unwrap(),
            SerialImageBinding::parse("aabbcc000002=node-b").unwrap(),
        ];
        let full =
            plan_fleet_flash(&verified, &ports, &bindings, &FlashOptions::default()).unwrap();
        assert!(full.ready);
        assert_eq!(full.matched_count, 3);
        assert_eq!(full.ambiguous_count, 0);
        assert!(full.unassigned_ports.is_empty());
        assert_eq!(
            full.entries[0].port.as_ref().unwrap().path,
            PathBuf::from("/dev/ttyACM2")
        );
        assert_eq!(
            full.entries[1].port.as_ref().unwrap().path,
            PathBuf::from("/dev/ttyACM3")
        );
    }

    #[test]
    fn bindings_file_loads_valid_and_refuses_wildcards_or_bad_format() {
        let dir = tempfile::tempdir().unwrap();
        let good_path = dir.path().join("bindings.json");
        std::fs::write(
            &good_path,
            r#"{
                "format": "atlas.esp-bindings",
                "version": 1,
                "allow_usb": ["1a86:55d3:BRIDGE99"],
                "bindings": {
                    "AA:BB:CC:00:00:01": "node-a",
                    "AA:BB:CC:00:00:02": "node-b"
                }
            }"#,
        )
        .unwrap();
        let loaded = load_bindings_file(&good_path).unwrap();
        assert_eq!(loaded.allow_usb.len(), 1);
        assert_eq!(loaded.bindings.len(), 2);

        let bad_wild = dir.path().join("bad.json");
        std::fs::write(
            &bad_wild,
            r#"{"format":"atlas.esp-bindings","version":1,"allow_usb":["1a86:55d3:*"],"bindings":{}}"#,
        )
        .unwrap();
        assert!(load_bindings_file(&bad_wild).is_err());
    }

    #[test]
    fn execute_fleet_flash_refuses_unready_plan_and_flashes_ready_plan() {
        use std::sync::Mutex;

        use crate::runner::CommandOutput;

        #[derive(Debug)]
        struct SeqRunner {
            calls: Mutex<Vec<Vec<String>>>,
            responses: Mutex<Vec<CommandOutput>>,
        }
        impl EspflashRunner for SeqRunner {
            fn run(&self, args: &[String]) -> Result<CommandOutput, EspError> {
                self.calls.lock().unwrap().push(args.to_vec());
                Ok(self.responses.lock().unwrap().remove(0))
            }
        }

        let (_dir, manifest_path) = make_fleet_dir();
        let verified = verify_manifest(&manifest_path, true).unwrap();
        let ports = fleet_ports();

        // Unready plan must refuse BEFORE invoking espflash.
        let unready = plan_fleet_flash(&verified, &ports, &[], &FlashOptions::default()).unwrap();
        let runner = SeqRunner {
            calls: Mutex::new(Vec::new()),
            responses: Mutex::new(Vec::new()),
        };
        assert!(execute_fleet_flash(&runner, &unready, &FlashOptions::default()).is_err());
        assert!(runner.calls.lock().unwrap().is_empty());

        // Ready plan flashes all 3 boards in deterministic order and reports partial failure cleanly.
        let bindings = vec![
            SerialImageBinding::parse("aa:bb:cc:00:00:01=node-a").unwrap(),
            SerialImageBinding::parse("aa:bb:cc:00:00:02=node-b").unwrap(),
        ];
        let ready =
            plan_fleet_flash(&verified, &ports, &bindings, &FlashOptions::default()).unwrap();
        let runner2 = SeqRunner {
            calls: Mutex::new(Vec::new()),
            responses: Mutex::new(vec![
                CommandOutput {
                    status_code: Some(0),
                    stdout: "ok a".into(),
                    stderr: String::new(),
                },
                CommandOutput {
                    status_code: Some(1),
                    stdout: String::new(),
                    stderr: "Failed to connect: timed out waiting for packet header".into(),
                },
                CommandOutput {
                    status_code: Some(0),
                    stdout: "ok c".into(),
                    stderr: String::new(),
                },
            ]),
        };
        let report = execute_fleet_flash(&runner2, &ready, &FlashOptions::default()).unwrap();
        assert_eq!(report.total, 3);
        assert_eq!(report.succeeded, 2);
        assert_eq!(report.failed, 1);
        assert!(report.results[0].ok);
        assert!(!report.results[1].ok);
        assert!(report.results[1].needs_manual_boot);
        assert!(report.results[2].ok);
        assert_eq!(runner2.calls.lock().unwrap().len(), 3);
    }

    #[test]
    fn bindings_init_auto_binds_unique_and_marks_shared_vid_pid_unresolved_without_guessing() {
        let (_dir, manifest_path) = make_fleet_dir();
        let ports = vec![
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM2"),
                vid: ESPRESSIF_VID,
                pid: 0x1001,
                serial: Some("AA:BB:CC:00:00:01".into()),
                product: Some("USB JTAG/serial debug unit".into()),
                usb_port: Some("1-1".into()),
            },
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM3"),
                vid: ESPRESSIF_VID,
                pid: 0x1001,
                serial: Some("AA:BB:CC:00:00:02".into()),
                product: Some("USB JTAG/serial debug unit".into()),
                usb_port: Some("1-2".into()),
            },
            SerialPortInfo {
                path: PathBuf::from("/dev/ttyACM6"),
                vid: 0x1a86,
                pid: 0x55d3,
                serial: Some("BRIDGE99".into()),
                product: Some("USB Single Serial".into()),
                usb_port: Some("1-6".into()),
            },
        ];
        let allow = vec![AllowUsbEntry::parse("1a86:55d3:BRIDGE99").unwrap()];
        let report = init_bindings_template(&manifest_path, &ports, &allow).unwrap();
        assert!(!report.complete);
        assert_eq!(report.auto_bound_count, 1);
        assert_eq!(report.ambiguous_count, 2);
        assert_eq!(report.template.format, BINDINGS_FORMAT);
        assert_eq!(report.template.version, BINDINGS_VERSION);
        assert_eq!(report.template.allow_usb, vec!["1a86:55d3:BRIDGE99"]);
        // Unique bridge auto-bound cleanly.
        assert_eq!(
            report.template.bindings.get("BRIDGE99").map(String::as_str),
            Some("node-c")
        );
        // Shared 303a:1001 boards explicitly marked UNRESOLVED without guessing.
        assert!(
            report
                .template
                .bindings
                .get("AA:BB:CC:00:00:01")
                .is_some_and(|v| v.starts_with(UNRESOLVED_BINDING_PREFIX))
        );
        assert!(
            report
                .template
                .bindings
                .get("AA:BB:CC:00:00:02")
                .is_some_and(|v| v.starts_with(UNRESOLVED_BINDING_PREFIX))
        );

        // Unedited template parses as valid schema JSON, AND plan_fleet_flash refuses it fail-closed!
        let tmp = tempfile::tempdir().unwrap();
        let out_file = tmp.path().join("bindings.json");
        std::fs::write(
            &out_file,
            serde_json::to_string_pretty(&report.template).unwrap(),
        )
        .unwrap();
        let loaded = load_bindings_file(&out_file).unwrap();
        let verified = verify_manifest(&manifest_path, true).unwrap();
        assert!(
            plan_fleet_flash(
                &verified,
                &ports,
                &loaded.bindings,
                &FlashOptions::default()
            )
            .is_err()
        );
    }
}
