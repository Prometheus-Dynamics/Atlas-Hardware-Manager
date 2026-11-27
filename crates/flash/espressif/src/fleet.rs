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
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::manifest::{VerifiedImage, VerifiedManifest};
use crate::port::SerialPortInfo;
use crate::runner::{FlashOptions, build_write_bin_args};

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

        let p_a = b"image-alpha-bytes";
        let p_b = b"image-beta-bytes-longer";
        let p_c = b"image-gamma-bridge";
        std::fs::write(img_dir.join("alpha.bin"), p_a).unwrap();
        std::fs::write(img_dir.join("beta.bin"), p_b).unwrap();
        std::fs::write(img_dir.join("gamma.bin"), p_c).unwrap();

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
                    sha256: sha(p_a),
                    crc32c: format!("{:08x}", crc32c(p_a)),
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
                    sha256: sha(p_b),
                    crc32c: format!("{:08x}", crc32c(p_b)),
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
                    sha256: sha(p_c),
                    crc32c: format!("{:08x}", crc32c(p_c)),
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
            sha(p_a),
            sha(p_b),
            sha(p_c),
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
}
